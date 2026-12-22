//! Writes panics to `<data dir>/rmdv/crash.log`, so a crash report has more
//! to say than "it closed". The log stays on this computer.

use std::io::Write;
use std::path::{Path, PathBuf};

/// The log starts over once it is larger than this.
const MAX_BYTES: u64 = 256 * 1024;

/// The log for this user.
pub fn default_path() -> Option<PathBuf> {
    dirs::data_local_dir().map(|d| d.join("rmdv").join("crash.log"))
}

/// Log every panic of this process, then report it as before.
pub fn install() {
    let Some(path) = default_path() else {
        return;
    };
    let previous = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let seconds = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_secs());
        let thread = std::thread::current();
        let entry = format!(
            "rmdv {} {}-{} at {seconds} (Unix time), thread {}\n{info}\n{}\n\n",
            env!("CARGO_PKG_VERSION"),
            std::env::consts::OS,
            std::env::consts::ARCH,
            thread.name().unwrap_or("unnamed"),
            std::backtrace::Backtrace::force_capture(),
        );
        let _ = append(&path, &entry);
        previous(info);
    }));
}

fn append(path: &Path, entry: &str) -> std::io::Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let start_over = std::fs::metadata(path).is_ok_and(|m| m.len() > MAX_BYTES);
    let mut file = std::fs::OpenOptions::new()
        .create(true)
        .write(true)
        .append(!start_over)
        .truncate(start_over)
        .open(path)?;
    file.write_all(entry.as_bytes())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn entries_add_up_until_the_log_is_too_large() {
        let dir = std::env::temp_dir().join(format!("rmdv-crash-log-{}", std::process::id()));
        let path = dir.join("crash.log");
        append(&path, "one\n").unwrap();
        append(&path, "two\n").unwrap();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "one\ntwo\n");
        std::fs::write(&path, vec![b'x'; MAX_BYTES as usize + 1]).unwrap();
        append(&path, "fresh\n").unwrap();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "fresh\n");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
