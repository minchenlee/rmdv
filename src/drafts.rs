//! Unsaved edits kept on disk while they are typed, so a crash, a force quit
//! or a power cut loses at most the last moments.
//!
//! One draft per document, in the app's data folder. It is removed once the
//! edits are saved or discarded; one that is still there when the document
//! opens again belongs to a run that never got that far.

use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// The unsaved text of one document.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Draft {
    pub path: PathBuf,
    pub text: String,
}

/// The drafts folder for this user: `<data dir>/rmdv/drafts`.
pub fn default_root() -> Option<PathBuf> {
    dirs::data_local_dir().map(|d| d.join("rmdv").join("drafts"))
}

/// Where the draft of `file` is kept.
pub fn store_for(root: &Path, file: &Path) -> PathBuf {
    let mut name = crate::local_history::folder_for(root, file).into_os_string();
    name.push(".json");
    PathBuf::from(name)
}

/// Keep `draft`. Pass a ticket taken when the text was read.
pub fn keep(ticket: crate::doc_save::Ticket, draft: &Draft) -> std::io::Result<()> {
    let json = serde_json::to_vec(draft).map_err(std::io::Error::other)?;
    ticket
        .run(|store| crate::fs_atomic::write_private(store, &json))
        .map(|_| ())
}

/// Remove the draft behind `ticket`, and any older write of it still on its
/// way. Take the ticket when the removal is asked for: a draft kept since
/// then stays.
pub fn remove(ticket: crate::doc_save::Ticket) -> std::io::Result<()> {
    ticket
        .run(|store| match std::fs::remove_file(store) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e),
            _ => Ok(()),
        })
        .map(|_| ())
}

/// The draft an earlier run left for `file`. An unreadable one counts as
/// none.
pub fn load(root: &Path, file: &Path) -> Option<Draft> {
    let json = std::fs::read(store_for(root, file)).ok()?;
    let draft: Draft = serde_json::from_slice(&json).ok()?;
    (draft.path == file).then_some(draft)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_draft_is_kept_until_removed_and_late_writes_stay_away() {
        let root = std::env::temp_dir().join(format!("rmdv-drafts-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let file = Path::new("/notes/筆記.md");
        let draft = Draft {
            path: file.to_path_buf(),
            text: "未存的字\n".into(),
        };
        let ticket = || crate::doc_save::ticket(&store_for(&root, file));

        assert_eq!(load(&root, file), None);
        keep(ticket(), &draft).unwrap();
        assert_eq!(load(&root, file), Some(draft.clone()));
        assert_eq!(load(&root, Path::new("/other/筆記.md")), None);

        // Asked for before the removal, run after it.
        let late = ticket();
        remove(ticket()).unwrap();
        keep(late, &draft).unwrap();
        assert_eq!(load(&root, file), None);
        // Removing what is not there is not an error.
        remove(ticket()).unwrap();

        // A removal that comes up late leaves the newer draft alone.
        let late = ticket();
        keep(ticket(), &draft).unwrap();
        remove(late).unwrap();
        assert_eq!(load(&root, file), Some(draft));
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn a_damaged_draft_counts_as_none() {
        let root = std::env::temp_dir().join(format!("rmdv-drafts-bad-{}", std::process::id()));
        std::fs::create_dir_all(&root).unwrap();
        let file = Path::new("/notes/a.md");
        std::fs::write(store_for(&root, file), b"{\"path\":").unwrap();
        assert_eq!(load(&root, file), None);
        let _ = std::fs::remove_dir_all(&root);
    }
}
