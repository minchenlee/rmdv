//! Writing the open document to disk without ever leaving a damaged file.
//!
//! `std::fs::write` empties the file before writing, so a crash, a power cut
//! or a full disk in the middle leaves a truncated note. A save here writes a
//! sibling temp file and renames it over the note, so the disk holds either
//! the old text or the new one. What belongs to the note rather than to its
//! text stays: a symlink still points to it, and its permissions, creation
//! date and extended attributes (Finder tags) are carried over.
//!
//! Saves run as background tasks, so two quick ones can finish out of order.
//! Each save takes a [`Ticket`] when it is asked for; one that comes up after
//! a newer save of the same file has been written does nothing.

use std::collections::HashMap;
use std::io::{ErrorKind, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, PoisonError};

/// The place of one write among all writes of `path`.
#[derive(Debug)]
pub struct Ticket {
    path: PathBuf,
    seq: u64,
}

/// Take the next place in line for a write of `path`. Call it when the write
/// is asked for, not when it runs.
pub fn ticket(path: &Path) -> Ticket {
    static NEXT: AtomicU64 = AtomicU64::new(1);
    Ticket {
        path: path.to_path_buf(),
        seq: NEXT.fetch_add(1, Ordering::Relaxed),
    }
}

impl Ticket {
    /// Run `write` unless a newer ticket of the same path already ran.
    /// Writes never overlap. Returns `None` for a write that was skipped.
    pub fn run<T>(
        self,
        write: impl FnOnce(&Path) -> std::io::Result<T>,
    ) -> std::io::Result<Option<T>> {
        static DONE: Mutex<Option<HashMap<PathBuf, u64>>> = Mutex::new(None);
        let mut done = DONE.lock().unwrap_or_else(PoisonError::into_inner);
        let done = done.get_or_insert_with(HashMap::new);
        if done
            .get(&self.path)
            .is_some_and(|&newest| newest > self.seq)
        {
            return Ok(None);
        }
        let value = write(&self.path)?;
        done.insert(self.path, self.seq);
        Ok(Some(value))
    }
}

/// Replace the text of the document at `path`, in the encoding its file was
/// read in ([`crate::encoding`]).
pub fn write(path: &Path, text: &str) -> std::io::Result<()> {
    let bytes = crate::encoding::document_bytes(path, text);
    // The note itself, not a symlink to it, is replaced.
    let target = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    let old = match std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .open(&target)
    {
        Ok(file) => file,
        Err(e) if e.kind() == ErrorKind::NotFound => {
            return crate::fs_atomic::write_atomic(&target, &bytes);
        }
        // A rename would replace a read-only file; the save must fail.
        Err(e) => return Err(e),
    };
    let meta = old.metadata()?;
    if !replaceable(&meta) {
        return write_in_place(old, &bytes);
    }
    let tmp = temp_beside(&target);
    let file = match create_private(&tmp) {
        Ok(file) => file,
        // The file is writable but its folder is not.
        Err(_) => return write_in_place(old, &bytes),
    };
    let staged = stage(file, &old, &meta, &bytes);
    drop(old);
    let result = staged.and_then(|()| std::fs::rename(&tmp, &target));
    if result.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    result
}

/// Write the new text and what the old file carried besides its text.
fn stage(
    mut file: std::fs::File,
    old: &std::fs::File,
    meta: &std::fs::Metadata,
    bytes: &[u8],
) -> std::io::Result<()> {
    file.write_all(bytes)?;
    carry_attributes(old, &file, meta);
    file.set_permissions(meta.permissions())?;
    file.sync_all()
}

/// Finder tags and other extended attributes, access lists and the creation
/// date. Best effort: a volume without them must not stop a save.
#[cfg(target_os = "macos")]
fn carry_attributes(old: &std::fs::File, new: &std::fs::File, meta: &std::fs::Metadata) {
    use std::os::fd::AsRawFd;
    use std::os::macos::fs::FileTimesExt;
    // SAFETY: both descriptors are open for the whole call, and a null state
    // is what `fcopyfile` documents for a plain copy.
    unsafe {
        libc::fcopyfile(
            old.as_raw_fd(),
            new.as_raw_fd(),
            std::ptr::null_mut(),
            libc::COPYFILE_ACL | libc::COPYFILE_XATTR,
        );
    }
    if let Ok(created) = meta.created() {
        let _ = new.set_times(std::fs::FileTimes::new().set_created(created));
    }
}

#[cfg(not(target_os = "macos"))]
fn carry_attributes(_old: &std::fs::File, _new: &std::fs::File, _meta: &std::fs::Metadata) {}

/// Whether a new file may take this one's place. A second hard link would
/// keep the old text, and a file of another user would change its owner.
#[cfg(unix)]
fn replaceable(meta: &std::fs::Metadata) -> bool {
    use std::os::unix::fs::MetadataExt;
    // SAFETY: `geteuid` has no preconditions and cannot fail.
    let me = unsafe { libc::geteuid() };
    meta.is_file() && meta.nlink() == 1 && meta.uid() == me
}

#[cfg(not(unix))]
fn replaceable(meta: &std::fs::Metadata) -> bool {
    meta.is_file()
}

/// The fallback for files a rename cannot replace.
fn write_in_place(mut file: std::fs::File, bytes: &[u8]) -> std::io::Result<()> {
    file.set_len(0)?;
    file.write_all(bytes)?;
    file.sync_all()
}

/// A new file that only its owner can read: the text is in it before it has
/// the note's own permissions.
fn create_private(path: &Path) -> std::io::Result<std::fs::File> {
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    options.open(path)
}

/// Hidden and without a Markdown extension, so neither the file tree nor
/// another notes app lists it.
fn temp_beside(target: &Path) -> PathBuf {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    target.with_file_name(format!(
        ".rmdv-save-{}-{}.tmp",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("rmdv-doc-save-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn names(dir: &Path) -> Vec<String> {
        let mut names: Vec<_> = std::fs::read_dir(dir)
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        names.sort();
        names
    }

    #[test]
    fn a_save_replaces_the_text_and_leaves_nothing_behind() {
        let dir = scratch("replace");
        let note = dir.join("note.md");
        write(&note, "new file").unwrap();
        write(&note, "second").unwrap();
        assert_eq!(std::fs::read_to_string(&note).unwrap(), "second");
        assert_eq!(names(&dir), ["note.md"]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn an_older_save_never_lands_over_a_newer_one() {
        let dir = scratch("order");
        let note = dir.join("note.md");
        let first = ticket(&note);
        let second = ticket(&note);
        assert!(second.run(|p| write(p, "newer")).unwrap().is_some());
        assert!(first.run(|p| write(p, "older")).unwrap().is_none());
        assert_eq!(std::fs::read_to_string(&note).unwrap(), "newer");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_failed_newer_save_does_not_block_an_older_one() {
        let dir = scratch("failed");
        let note = dir.join("note.md");
        let first = ticket(&note);
        let second = ticket(&note);
        let failed: std::io::Result<Option<()>> =
            second.run(|_| Err(std::io::Error::other("disk full")));
        assert!(failed.is_err());
        assert!(first.run(|p| write(p, "older")).unwrap().is_some());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[cfg(unix)]
    #[test]
    fn permissions_symlinks_and_hard_links_survive() {
        use std::os::unix::fs::{symlink, MetadataExt, PermissionsExt};
        let dir = scratch("unix");
        let note = dir.join("note.md");
        std::fs::write(&note, "old").unwrap();
        std::fs::set_permissions(&note, std::fs::Permissions::from_mode(0o640)).unwrap();
        let link = dir.join("link.md");
        symlink("note.md", &link).unwrap();

        write(&link, "through the link").unwrap();
        assert!(link.symlink_metadata().unwrap().file_type().is_symlink());
        assert_eq!(std::fs::read_to_string(&note).unwrap(), "through the link");
        assert_eq!(note.metadata().unwrap().mode() & 0o777, 0o640);

        let twin = dir.join("twin.md");
        std::fs::hard_link(&note, &twin).unwrap();
        write(&note, "both names").unwrap();
        assert_eq!(std::fs::read_to_string(&twin).unwrap(), "both names");
        assert_eq!(names(&dir), ["link.md", "note.md", "twin.md"]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[cfg(unix)]
    #[test]
    fn a_read_only_file_refuses_the_save() {
        use std::os::unix::fs::PermissionsExt;
        // Root ignores permission bits, so there is nothing to refuse.
        // SAFETY: `geteuid` has no preconditions and cannot fail.
        if unsafe { libc::geteuid() } == 0 {
            return;
        }
        let dir = scratch("read-only");
        let note = dir.join("note.md");
        std::fs::write(&note, "locked").unwrap();
        std::fs::set_permissions(&note, std::fs::Permissions::from_mode(0o444)).unwrap();
        assert!(write(&note, "changed").is_err());
        assert_eq!(std::fs::read_to_string(&note).unwrap(), "locked");
        assert_eq!(names(&dir), ["note.md"]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[cfg(unix)]
    #[test]
    fn the_text_is_private_until_the_note_s_permissions_are_set() {
        use std::os::unix::fs::PermissionsExt;
        let dir = scratch("private");
        let file = create_private(&dir.join("tmp")).unwrap();
        let mode = file.metadata().unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o600);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn finder_tags_and_the_creation_date_survive() {
        let dir = scratch("tags");
        let note = dir.join("note.md");
        std::fs::write(&note, "old").unwrap();
        let xattr = |args: &[&str]| {
            std::process::Command::new("xattr")
                .args(args)
                .arg(&note)
                .output()
                .unwrap()
        };
        assert!(xattr(&["-w", "com.example.tag", "red"]).status.success());
        let created = note.metadata().unwrap().created().unwrap();
        std::thread::sleep(std::time::Duration::from_millis(20));
        write(&note, "new").unwrap();
        let tag = xattr(&["-p", "com.example.tag"]);
        assert_eq!(String::from_utf8_lossy(&tag.stdout).trim(), "red");
        assert_eq!(note.metadata().unwrap().created().unwrap(), created);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
