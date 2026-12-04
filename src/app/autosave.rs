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

    /// Saves now, in the background, if [`Self::rich_autosave_ready`]
    /// (the timer and focus loss). Not while a diagram, math or HTML source
    /// editor is open: its close commits the draft and starts the timer.
    pub(super) fn rich_autosave_now(&mut self) -> Task<Message> {
        // An edit still in the settle debounce is part of the document.
        self.rich_settle_now();
        if !self.rich_autosave_ready() || self.rich.src.is_some() || self.rich_disk_moved() {
            return Task::none();
        }
        // A pending timer has nothing left to do.
        self.rich.autosave_gen = self.rich.autosave_gen.wrapping_add(1);
        let task = self.update(Message::SaveFile);
        self.rich.autosave_text = Some(self.source.clone());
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
        // Not UTF-8: the document holds a lossy copy (U+FFFD for each bad
        // byte). Only ⌘S may write it over the original (review r2 d).
        let Ok(disk) = String::from_utf8(bytes) else {
            return true;
        };
        if disk == self.saved_source
            || disk == self.source
            || self.rich.last_written.as_deref() == Some(disk.as_str())
        {
            return false;
        }
        if let Some(rd) = self.rich.doc.as_mut() {
            rd.disk = Some(disk);
        }
        true
    }

    /// Saves now and waits for the write, before the document goes away
    /// (another file opens, the window closes). `Ok(true)`: it saved;
    /// `Ok(false)`: nothing to do or not allowed (Zen, the conflict bar, a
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
        let text = self.source.clone();
        // A read or a write started before this one must not land after it.
        self.bump_file_refresh_generation();
        if let Err(e) = write_saved(&path, &text, save_ticket()) {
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
    /// autosave may. True while edits stay unsaved (Zen, the conflict bar,
    /// a failed write), so the guard blocks as before.
    pub(super) fn dirty_after_autosave(&mut self) -> bool {
        // An open source editor's draft goes into the document first
        // (restart, install update, Quick Slots); a draft the document
        // will not take keeps the guard shut.
        if self.rich_resolve_src(true).is_err() {
            return true;
        }
        if self.dirty {
            let _ = self.rich_autosave_blocking();
        }
        self.dirty
    }

    /// Whether a save's answer belongs to the open file. Forgets the save.
    /// A save without a record (tests send answers directly) counts.
    pub(super) fn save_answer_is_current(&mut self, saved_source: &str) -> bool {
        let Some(k) = self
            .rich
            .saves_in_flight
            .iter()
            .position(|(_, text)| text == saved_source)
        else {
            return true;
        };
        let (path, _) = self.rich.saves_in_flight.remove(k);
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

/// A save's place in the order the user made the saves; taken when a save
/// is dispatched, on the update thread.
pub(crate) fn save_ticket() -> u64 {
    static NEXT: AtomicU64 = AtomicU64::new(1);
    NEXT.fetch_add(1, Ordering::Relaxed)
}

/// [`write_atomic`], unless a newer save of the same file already wrote:
/// a background save that runs late never replaces a newer text. Saves of
/// one file are written one at a time.
pub(crate) fn write_saved(path: &Path, text: &str, ticket: u64) -> std::io::Result<()> {
    use std::collections::HashMap;
    use std::sync::Mutex;
    static DONE: Mutex<Option<HashMap<PathBuf, u64>>> = Mutex::new(None);
    let mut done = DONE.lock().unwrap_or_else(|e| e.into_inner());
    let done = done.get_or_insert_with(HashMap::new);
    let key = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    if done.get(&key).is_some_and(|&newest| newest > ticket) {
        return Ok(());
    }
    write_atomic(path, text)?;
    done.insert(key, ticket);
    Ok(())
}

/// Writes `text` to `path` through a temporary file in the same folder and
/// a rename, so a crash or a full disk never leaves half a file. The file
/// keeps its permissions. A symbolic link stays a link: the file it points
/// to is replaced. A read-only file is not written, as before. A file with
/// more than one hard link or another owner, a folder where no temporary
/// file can be made, or a rename that fails (Windows, while another program
/// holds the file) is written in place.
pub(crate) fn write_atomic(path: &Path, text: &str) -> std::io::Result<()> {
    let target = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    let meta = std::fs::metadata(&target).ok();
    if meta.as_ref().is_some_and(|m| m.permissions().readonly()) {
        return Err(std::io::Error::new(
            std::io::ErrorKind::PermissionDenied,
            "the file is read-only",
        ));
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt as _;
        // SAFETY: getuid has no preconditions.
        let me = unsafe { libc::getuid() };
        if meta
            .as_ref()
            .is_some_and(|m| m.nlink() > 1 || m.uid() != me)
        {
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
    let staged = (|| {
        if let Some(m) = &meta {
            f.set_permissions(m.permissions())?;
        }
        f.write_all(text.as_bytes())?;
        f.sync_all()
    })();
    drop(f);
    if let Err(e) = staged {
        let _ = std::fs::remove_file(&tmp);
        return Err(e);
    }
    if std::fs::rename(&tmp, &target).is_err() {
        let _ = std::fs::remove_file(&tmp);
        return std::fs::write(&target, text);
    }
    Ok(())
}
