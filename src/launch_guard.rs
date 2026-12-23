//! Remembers which file is being reopened at launch until the window has
//! survived it. rmdv reopens the last tabs by itself, so a file that brings
//! it down would do so at every launch; when the note is still there at the
//! next one, that file is left closed.

use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};

/// How long the window must live with the file before it counts as safe.
pub const SETTLE: std::time::Duration = std::time::Duration::from_secs(3);

/// Where the note is kept while a reopened file is on trial.
static ON_TRIAL: Mutex<Option<PathBuf>> = Mutex::new(None);

/// The note's place for this user: `<data dir>/rmdv/reopening`.
pub fn default_store() -> Option<PathBuf> {
    dirs::data_local_dir().map(|d| d.join("rmdv").join("reopening"))
}

/// The file the previous launch did not survive reopening, if any. Taking it
/// clears the note, so the file gets another chance when it is opened by hand.
pub fn take_culprit(store: &Path) -> Option<PathBuf> {
    let text = std::fs::read_to_string(store).ok()?;
    let _ = std::fs::remove_file(store);
    (!text.is_empty()).then(|| PathBuf::from(text))
}

/// Note that `file` is about to be reopened.
pub fn begin(store: &Path, file: &Path) {
    if crate::fs_atomic::write_atomic(store, file.to_string_lossy().as_bytes()).is_ok() {
        *ON_TRIAL.lock().unwrap_or_else(PoisonError::into_inner) = Some(store.to_path_buf());
    }
}

/// The file proved safe, or the app is quitting on purpose.
pub fn finish() {
    let store = ON_TRIAL
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .take();
    if let Some(store) = store {
        let _ = std::fs::remove_file(store);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_launch_that_never_finished_names_its_file_once() {
        let dir = std::env::temp_dir().join(format!("rmdv-launch-guard-{}", std::process::id()));
        let store = dir.join("reopening");
        let file = Path::new("/notes/a.md");
        assert_eq!(take_culprit(&store), None);

        begin(&store, file);
        finish();
        assert_eq!(take_culprit(&store), None, "a launch that went well");

        begin(&store, file);
        assert_eq!(take_culprit(&store), Some(file.to_path_buf()));
        assert_eq!(take_culprit(&store), None);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
