//! `rmdv -`: read a document from standard input.
//!
//! The GUI opens files by path (tabs, reload, the running instance over IPC),
//! so piped text is first written to a private temporary file and that file
//! is opened like any other. Each read gets its own directory, so the tab is
//! named `stdin.md` and two pipes never overwrite each other. Directories
//! older than a day are removed on the next read.

use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::LazyLock;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// The path argument that means "read standard input".
pub const STDIN_ARG: &str = "-";

/// Piped input larger than this is refused instead of buffered whole.
pub const MAX_STDIN_BYTES: u64 = 64 * 1024 * 1024;

const KEEP_FOR: Duration = Duration::from_secs(24 * 60 * 60);

/// Whether a CLI path argument names standard input.
pub fn is_stdin_arg(path: &str) -> bool {
    path == STDIN_ARG
}

/// The parent directory every spooled document lives under.
pub fn spool_root() -> PathBuf {
    spool_in(std::env::temp_dir())
}

fn spool_in(temp: PathBuf) -> PathBuf {
    temp.join("rmdv-stdin")
}

/// Whether `path` is a spooled document, or a directory for them. Those are
/// gone after a day, so nothing of their text may be kept anywhere else.
pub fn is_spooled(path: &Path) -> bool {
    // The app opens a document by its real path, and the temporary directory
    // can be behind a link, as on macOS.
    static ROOTS: LazyLock<[PathBuf; 2]> = LazyLock::new(|| {
        let temp = std::env::temp_dir();
        let real = std::fs::canonicalize(&temp).unwrap_or_else(|_| temp.clone());
        [temp, real].map(spool_in)
    });
    ROOTS.iter().any(|root| path.starts_with(root))
}

/// Read all of `reader` (at most [`MAX_STDIN_BYTES`]) as UTF-8 text.
pub fn read_text(reader: impl Read) -> Result<String, String> {
    let mut buf = Vec::new();
    reader
        .take(MAX_STDIN_BYTES + 1)
        .read_to_end(&mut buf)
        .map_err(|e| format!("read stdin: {e}"))?;
    if buf.len() as u64 > MAX_STDIN_BYTES {
        return Err(format!("stdin is larger than {} MB", MAX_STDIN_BYTES >> 20));
    }
    Ok(String::from_utf8_lossy(&buf).into_owned())
}

/// Write `text` to a fresh `stdin.md` under `root` and return its path.
pub fn spool_into(root: &Path, text: &str) -> Result<PathBuf, String> {
    prune_old(root);
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let dir = root.join(format!("{stamp}-{}", std::process::id()));
    create_private_dir(&dir).map_err(|e| format!("create {}: {e}", dir.display()))?;
    let file = dir.join("stdin.md");
    std::fs::write(&file, text).map_err(|e| format!("write {}: {e}", file.display()))?;
    Ok(file)
}

/// Read standard input and spool it to a temporary `stdin.md`.
pub fn spool_stdin() -> Result<PathBuf, String> {
    use std::io::IsTerminal;
    let stdin = std::io::stdin();
    if stdin.is_terminal() {
        eprintln!("rmdv: reading Markdown from the terminal; end it with Ctrl-D");
    }
    let text = read_text(stdin.lock())?;
    spool_into(&spool_root(), &text)
}

fn create_private_dir(dir: &Path) -> std::io::Result<()> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        std::fs::DirBuilder::new()
            .recursive(true)
            .mode(0o700)
            .create(dir)
    }
    #[cfg(not(unix))]
    {
        std::fs::create_dir_all(dir)
    }
}

/// Remove spooled documents older than a day. Errors are ignored: a stale
/// temporary file is harmless.
fn prune_old(root: &Path) {
    let Ok(entries) = std::fs::read_dir(root) else {
        return;
    };
    let now = SystemTime::now();
    for entry in entries.flatten() {
        let old = entry
            .metadata()
            .and_then(|m| m.modified())
            .ok()
            .and_then(|t| now.duration_since(t).ok())
            .is_some_and(|age| age > KEEP_FOR);
        if old && entry.path().is_dir() {
            let _ = std::fs::remove_dir_all(entry.path());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_lone_dash_means_stdin() {
        assert!(is_stdin_arg("-"));
        assert!(!is_stdin_arg("--"));
        assert!(!is_stdin_arg("-.md"));
        assert!(!is_stdin_arg("notes.md"));
    }

    #[test]
    fn spooled_text_lands_in_its_own_stdin_md() {
        let root = std::env::temp_dir().join(format!("rmdv-stdin-test-{}", std::process::id()));
        let a = spool_into(&root, "# One\n").unwrap();
        let b = spool_into(&root, "# Two\n").unwrap();
        assert_ne!(a, b);
        assert_eq!(a.file_name().unwrap(), "stdin.md");
        assert_eq!(std::fs::read_to_string(&a).unwrap(), "# One\n");
        assert_eq!(std::fs::read_to_string(&b).unwrap(), "# Two\n");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn spooled_documents_are_told_by_their_path() {
        let temp = std::env::temp_dir();
        assert!(is_spooled(&spool_root().join("1-2").join("stdin.md")));
        assert!(is_spooled(&spool_root()));
        let real = std::fs::canonicalize(&temp).unwrap();
        assert!(is_spooled(&real.join("rmdv-stdin").join("1-2")));
        assert!(!is_spooled(&temp.join("stdin.md")));
        assert!(!is_spooled(&temp.join("rmdv-stdin-notes").join("a.md")));
    }

    #[test]
    fn oversized_input_is_refused() {
        let big = std::io::repeat(b'a').take(MAX_STDIN_BYTES + 10);
        assert!(read_text(big).is_err());
    }

    #[test]
    fn invalid_utf8_is_kept_lossily() {
        let text = read_text(&b"ok \xff end"[..]).unwrap();
        assert!(text.starts_with("ok "));
        assert!(text.ends_with(" end"));
    }
}
