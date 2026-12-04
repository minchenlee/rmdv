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
//! It does not save while Zen mode edits the source (Zen keeps ⌘S), while the
//! conflict bar waits for a choice (decision 9), or for a file the surface
//! does not edit (`.tex`, PDF, data files). Every save writes through a
//! temporary file and a rename ([`write_atomic`]).

use super::*;
use std::io::Write as _;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

/// Time from the last edit to the autosave.
pub(crate) const AUTOSAVE_DELAY: Duration = Duration::from_millis(1000);

impl App {
    /// Whether the document may be saved without asking: the WYSIWYG
    /// document of the open file has unsaved edits, Zen is closed, and no
    /// external change waits for the user's choice.
    pub(super) fn rich_autosave_ready(&self) -> bool {
        self.rich.enabled
            && self.dirty
            && self.editor.is_none()
            && !self.window_closing
            && self.rich.doc.as_ref().is_some_and(|rd| {
                rd.disk.is_none() && self.file.as_deref() == Some(rd.path.as_path())
            })
    }

    /// Restarts the autosave timer (after an edit, or "Keep mine").
    pub(super) fn rich_schedule_autosave(&mut self) -> Task<Message> {
        if !self.rich.enabled {
            return Task::none();
        }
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

    /// Saves now, in the background, if [`Self::rich_autosave_ready`].
    pub(super) fn rich_autosave_now(&mut self) -> Task<Message> {
        // An edit still in the settle debounce is part of the document.
        self.rich_settle_now();
        if !self.rich_autosave_ready() {
            return Task::none();
        }
        // A pending timer has nothing left to do.
        self.rich.autosave_gen = self.rich.autosave_gen.wrapping_add(1);
        let task = self.update(Message::SaveFile);
        self.rich.autosave_text = Some(self.source.clone());
        task
    }

    /// Saves now and waits for the write, before the document goes away
    /// (another file opens, the window closes). `Ok(true)`: it saved;
    /// `Ok(false)`: nothing to do or not allowed; `Err`: the write failed and
    /// the document keeps its edits.
    pub(super) fn rich_autosave_blocking(&mut self) -> Result<bool, String> {
        self.rich_settle_now();
        if !self.rich_autosave_ready() {
            return Ok(false);
        }
        let Some(path) = self.file.clone() else {
            return Ok(false);
        };
        let text = self.source.clone();
        // A read or a write started before this one must not land after it.
        self.bump_file_refresh_generation();
        if let Err(e) = write_atomic(&path, &text) {
            let message = format!("save failed: {e}");
            self.set_error_for(message.clone(), path);
            return Err(message);
        }
        self.rich.autosave_gen = self.rich.autosave_gen.wrapping_add(1);
        self.rich_wrote();
        self.saved_source = text;
        self.dirty = false;
        self.rich_saved();
        Ok(true)
    }

    /// For a guard before the document goes away: saves first when
    /// autosave may. True while edits stay unsaved (Zen, the conflict bar,
    /// a failed write), so the guard blocks as before.
    pub(super) fn dirty_after_autosave(&mut self) -> bool {
        if self.dirty {
            let _ = self.rich_autosave_blocking();
        }
        self.dirty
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

/// Writes `text` to `path` through a temporary file in the same folder and
/// a rename, so a crash or a full disk never leaves half a file. The file
/// keeps its permissions. A symbolic link stays a link: the file it points
/// to is replaced. A file with more than one hard link, or in a folder where
/// no temporary file can be made, is written in place.
pub(crate) fn write_atomic(path: &Path, text: &str) -> std::io::Result<()> {
    let target = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    let meta = std::fs::metadata(&target).ok();
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt as _;
        if meta.as_ref().is_some_and(|m| m.nlink() > 1) {
            return std::fs::write(&target, text);
        }
    }
    let (Some(dir), Some(name)) = (target.parent(), target.file_name()) else {
        return std::fs::write(&target, text);
    };
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let mut file = None;
    for _ in 0..8 {
        let tmp = dir.join(format!(
            ".{}.rmdv-save-{}-{}",
            name.to_string_lossy(),
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        match std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&tmp)
        {
            Ok(f) => {
                file = Some((f, tmp));
                break;
            }
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(_) => break,
        }
    }
    let Some((mut f, tmp)) = file else {
        return std::fs::write(&target, text);
    };
    let result = (|| {
        if let Some(m) = &meta {
            f.set_permissions(m.permissions())?;
        }
        f.write_all(text.as_bytes())?;
        f.sync_all()?;
        drop(f);
        std::fs::rename(&tmp, &target)
    })();
    if result.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    result
}
