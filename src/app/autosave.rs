//! Autosave of the WYSIWYG document (MDV-051 M5, decision 3, spec §7).
//!
//! When it saves, if the document has unsaved edits:
//!
//! - [`AUTOSAVE_DELAY`] after the last edit (each edit restarts the timer);
//! - when the window loses focus;
//! - before another file opens in the window (sidebar, picker, links, Back
//!   and Forward, Quick Slots, Full Mindmap), synchronously: the open goes
//!   on only when the write succeeded;
//! - when the window closes or the app quits, synchronously: the close asks
//!   first only when the write failed.
//!
//! The source view of the document saves the same way. Nothing is saved to
//! user disk for an in-memory scratch tab (it syncs to app-data scratch
//! storage instead), while a conflict bar waits for a choice (decision 9),
//! or for a file the surface does not edit (`.tex`, data files, [`ViewOnly`]).
//! Every save writes through a temporary file and a rename ([`crate::doc_save`]).

use super::conflict::ExternalConflict;
use super::*;
use std::time::Duration;

/// Time from the last edit to the autosave.
pub(crate) const AUTOSAVE_DELAY: Duration = Duration::from_millis(1000);

impl App {
    /// Whether the document may be saved without asking: the WYSIWYG
    /// document of the open file has unsaved edits, in it or in its source
    /// view, it is backed by a real file on disk, and no external change
    /// waits for the user's choice.
    pub(super) fn rich_autosave_ready(&self) -> bool {
        self.dirty
            && !self.is_scratch_open()
            && self.external_conflict.is_none()
            && !self.window_closing
            && self.rich.doc.as_ref().is_some_and(|rd| {
                rd.disk.is_none() && self.file.as_deref() == Some(rd.path.as_path())
            })
    }

    /// Restarts the autosave timer (after an edit, or "Keep mine").
    pub(super) fn rich_schedule_autosave(&mut self) -> Task<Message> {
        self.rich.autosave_gen = self.rich.autosave_gen.wrapping_add(1);
        let generation = self.rich.autosave_gen;
        Task::perform(
            async { tokio::time::sleep(AUTOSAVE_DELAY).await },
            move |_| Message::RichAutosave(generation),
        )
    }

    /// The timer of edit `generation` ended: save if no edit came since.
    pub(super) fn rich_autosave_fired(&mut self, generation: u64) -> Task<Message> {
        if generation != self.rich.autosave_gen {
            return Task::none();
        }
        self.rich_autosave_now()
    }

    /// Saves now, in the background, if [`Self::rich_autosave_ready`]
    /// (the timer and focus loss). For an in-memory scratch tab, syncs its
    /// contents into app-data scratch storage without touching user disk.
    pub(super) fn rich_autosave_now(&mut self) -> Task<Message> {
        if self.is_scratch_open() {
            if self.rich.src.is_some() {
                return Task::none();
            }
            self.rich_settle_now();
            self.sync_active_scratch();
            self.rich.autosave_gen = self.rich.autosave_gen.wrapping_add(1);
            return Task::none();
        }
        // An edit still in the settle debounce is part of the document.
        self.rich_settle_now();
        if !self.rich_autosave_ready() || self.rich.src.is_some() || self.rich_disk_moved() {
            return Task::none();
        }
        // A pending timer has nothing left to do.
        self.rich.autosave_gen = self.rich.autosave_gen.wrapping_add(1);
        let task = self.update(Message::SaveFile);
        self.rich.autosave_text = self.rich.last_written.clone();
        task
    }

    /// Before an autosave writes: whether another program changed the file
    /// since we last read or wrote it (decision 9). Then the conflict bar
    /// takes the disk text and nothing is written: the user chooses. A file
    /// that cannot be read (deleted, moved) does not stop the save.
    fn rich_disk_moved(&mut self) -> bool {
        let Some(path) = self.file.clone() else {
            return false;
        };
        let Ok(bytes) = std::fs::read(&path) else {
            return false;
        };
        let disk = crate::encoding::read_document(&path, bytes);
        // Not text any more, though it was when it was opened (such a file
        // opens as `ViewOnly`). Only ⌘S may write over it (review r2 d);
        // local history keeps its bytes.
        if !crate::encoding::is_exact(&path, &disk) {
            return true;
        }
        if disk == self.saved_source
            || (self.editor.is_none() && disk == self.source)
            || (self.editor.as_ref()).is_some_and(|ed| !self.edit_history.differs(ed, &disk))
            || self.rich.last_written.as_deref() == Some(disk.as_str())
        {
            // The same text, perhaps in another encoding now.
            crate::encoding::accept(&path, &disk);
            return false;
        }
        if self.editor.is_some() {
            self.external_conflict = Some(ExternalConflict { path, disk });
        } else if let Some(rd) = self.rich.doc.as_mut() {
            rd.disk = Some(disk);
        }
        true
    }

    /// Saves now and waits for the write, before the document goes away
    /// (another file opens, the window closes). `Ok(true)`: it saved;
    /// `Ok(false)`: nothing to do or not allowed (a conflict bar, a
    /// change on disk that the bar now offers); `Err`: the write failed and
    /// the document keeps its edits.
    pub(super) fn rich_autosave_blocking(&mut self) -> Result<bool, String> {
        self.rich_settle_now();
        if !self.rich_autosave_ready() || self.rich_disk_moved() {
            return Ok(false);
        }
        let Some(path) = self.file.clone() else {
            return Ok(false);
        };
        self.sync_editor_to_source();
        let text = self.source.clone();
        self.widen_encoding(&path, &text);
        // As ⌘S does: the text this write replaces goes to local history.
        if let Some(root) = self.history_root.as_ref() {
            if let Err(e) = crate::local_history::keep_replaced(root, &path, &text) {
                let message = format!("save failed: local history: {e}");
                self.set_error_for(message.clone(), path);
                return Err(message);
            }
        }
        // A read or a write started before this one must not land after it.
        self.bump_file_refresh_generation();
        let saved = crate::doc_save::ticket(&path).run(|path| crate::doc_save::write(path, &text));
        if let Err(e) = saved {
            let message = format!("save failed: {e}");
            self.set_error_for(message.clone(), path);
            return Err(message);
        }
        self.rich.autosave_gen = self.rich.autosave_gen.wrapping_add(1);
        self.rich.last_written = Some(text.clone());
        self.rich_wrote();
        self.saved_source = text;
        self.dirty = false;
        self.rich_saved();
        Ok(true)
    }

    /// For a guard before the document goes away: saves first when
    /// autosave may. True while edits stay unsaved (a conflict bar,
    /// a failed write), so the guard blocks as before. Scratch tabs sync
    /// to memory/app-data and never block navigation or closing.
    pub(super) fn dirty_after_autosave(&mut self) -> bool {
        // An open source editor's draft goes into the document first
        // (restart, install update, Quick Slots); a draft the document
        // will not take keeps the guard shut.
        if self.rich_resolve_src(true).is_err() {
            return true;
        }
        if self.is_scratch_open() {
            self.sync_active_scratch();
            return false;
        }
        if self.dirty {
            let _ = self.rich_autosave_blocking();
        }
        self.dirty
    }

    /// Records a save of `path` that is about to run; its answer carries the
    /// number. Two files can hold the same text, so the text cannot tell
    /// their saves apart.
    pub(super) fn rich_begin_save(&mut self, path: PathBuf) -> u64 {
        self.rich.saves_begun += 1;
        let save = self.rich.saves_begun;
        self.rich.saves_in_flight.push((save, path));
        save
    }

    /// Whether a save's answer belongs to the open file. Forgets the save.
    /// A save without a record (tests send answers directly) counts.
    pub(super) fn save_answer_is_current(&mut self, save: u64) -> bool {
        let Some(k) = self
            .rich
            .saves_in_flight
            .iter()
            .position(|(id, _)| *id == save)
        else {
            return true;
        };
        let (_, path) = self.rich.saves_in_flight.remove(k);
        self.file.as_ref() == Some(&path)
    }

    /// Whether the save that wrote `saved_source` was an autosave (no
    /// toast). Clears the record.
    pub(super) fn rich_take_autosave(&mut self, saved_source: &str) -> bool {
        if self.rich.autosave_text.as_deref() == Some(saved_source) {
            self.rich.autosave_text = None;
            return true;
        }
        false
    }
}
