//! Local history: before rmdv overwrites a file (a save) or drops edits
//! (taking the disk version in a conflict), the text that goes away is kept
//! as a snapshot. Snapshots stay on this computer, under the app's data
//! folder, one folder per file, newest [`MAX_PER_FILE`] kept.

use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

/// Snapshots kept per file; older ones are deleted.
pub const MAX_PER_FILE: usize = 50;

/// Texts larger than this are not kept.
pub const MAX_SNAPSHOT_BYTES: usize = 8 * 1024 * 1024;

/// The history folder for this user: `<data dir>/rmdv/history`.
pub fn default_root() -> Option<PathBuf> {
    dirs::data_local_dir().map(|d| d.join("rmdv").join("history"))
}

/// The folder that holds `file`'s snapshots: its name plus a hash of its
/// full path, so two `README.md`s never share one.
pub fn folder_for(root: &Path, file: &Path) -> PathBuf {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    file.to_string_lossy().hash(&mut h);
    let name: String = file
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default()
        .chars()
        .map(|c| {
            if c.is_alphanumeric() || matches!(c, '.' | '-' | '_') {
                c
            } else {
                '_'
            }
        })
        .take(60)
        .collect();
    root.join(format!("{name}-{:016x}", h.finish()))
}

/// Keep `text` as a snapshot of `file`. Nothing is written for an empty
/// or oversized text, or one equal to the newest snapshot. Returns the
/// snapshot written, if any.
pub fn snapshot(
    root: &Path,
    file: &Path,
    text: impl AsRef<[u8]>,
) -> std::io::Result<Option<PathBuf>> {
    let text = text.as_ref();
    if text.is_empty() || text.len() > MAX_SNAPSHOT_BYTES {
        return Ok(None);
    }
    let dir = folder_for(root, file);
    std::fs::create_dir_all(&dir)?;
    // Which file these snapshots are of, for a person browsing the folder.
    let origin = dir.join("ORIGIN.txt");
    if !origin.exists() {
        let _ = std::fs::write(&origin, file.to_string_lossy().as_bytes());
    }
    let existing = list(root, file);
    if let Some(newest) = existing.last() {
        if std::fs::read(newest).is_ok_and(|t| t == text) {
            return Ok(None);
        }
    }
    let ext = file
        .extension()
        .map(|e| e.to_string_lossy().into_owned())
        .unwrap_or_else(|| "md".into());
    let millis = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0);
    let mut path = dir.join(format!("{} {millis}.{ext}", stamp(millis)));
    let mut n = 1;
    while path.exists() {
        path = dir.join(format!("{} {millis}-{n}.{ext}", stamp(millis)));
        n += 1;
    }
    crate::fs_atomic::write_private(&path, text)?;
    let mut all = existing;
    all.push(path.clone());
    if all.len() > MAX_PER_FILE {
        for old in &all[..all.len() - MAX_PER_FILE] {
            let _ = std::fs::remove_file(old);
        }
    }
    Ok(Some(path))
}

/// Before `text` replaces what `file` holds: keep that, if it differs, byte
/// for byte, in its own encoding.
/// A file that cannot be read has nothing to keep.
pub fn keep_replaced(root: &Path, file: &Path, text: &str) -> std::io::Result<()> {
    match std::fs::read(file) {
        Ok(before) if before != crate::encoding::document_bytes(file, text) => {
            snapshot(root, file, before).map(|_| ())
        }
        _ => Ok(()),
    }
}

/// `file`'s snapshots, oldest first.
pub fn list(root: &Path, file: &Path) -> Vec<PathBuf> {
    let dir = folder_for(root, file);
    let Ok(entries) = std::fs::read_dir(&dir) else {
        return Vec::new();
    };
    let mut out: Vec<(u128, u32, PathBuf)> = entries
        .flatten()
        .map(|e| e.path())
        .filter_map(|p| {
            let stem = p.file_stem()?.to_string_lossy().into_owned();
            let key = stem.rsplit(' ').next()?;
            let (millis, n) = key.split_once('-').unwrap_or((key, "0"));
            Some((millis.parse().ok()?, n.parse().ok()?, p))
        })
        .collect();
    out.sort();
    out.into_iter().map(|(_, _, p)| p).collect()
}

/// `2026-12-10_14-03-09` (UTC) for milliseconds since the epoch.
fn stamp(millis: u128) -> String {
    let secs = (millis / 1000) as i64;
    let days = secs.div_euclid(86_400);
    let rem = secs.rem_euclid(86_400);
    let (y, m, d) = civil_from_days(days);
    format!(
        "{y:04}-{m:02}-{d:02}_{:02}-{:02}-{:02}",
        rem / 3600,
        rem % 3600 / 60,
        rem % 60
    )
}

/// Howard Hinnant's days-to-civil-date conversion.
fn civil_from_days(z: i64) -> (i64, u32, u32) {
    let z = z + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (if m <= 2 { y + 1 } else { y }, m, d)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn root(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("rmdv-history-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        d
    }

    #[test]
    fn snapshots_are_kept_newest_last_without_repeats() {
        let r = root("keep");
        let f = Path::new("/notes/a.md");
        assert!(snapshot(&r, f, "one").unwrap().is_some());
        assert!(snapshot(&r, f, "one").unwrap().is_none(), "same text twice");
        std::thread::sleep(std::time::Duration::from_millis(3));
        assert!(snapshot(&r, f, "two").unwrap().is_some());
        assert!(snapshot(&r, f, "").unwrap().is_none());
        let all = list(&r, f);
        assert_eq!(all.len(), 2);
        assert_eq!(std::fs::read_to_string(&all[1]).unwrap(), "two");
        // Another file of the same name keeps its own folder.
        assert!(list(&r, Path::new("/other/a.md")).is_empty());
        let _ = std::fs::remove_dir_all(&r);
    }

    #[test]
    fn only_the_newest_are_kept() {
        let r = root("prune");
        let f = Path::new("/notes/b.md");
        for i in 0..(MAX_PER_FILE + 3) {
            snapshot(&r, f, &format!("v{i}")).unwrap();
        }
        let all = list(&r, f);
        assert_eq!(all.len(), MAX_PER_FILE);
        let newest = std::fs::read_to_string(all.last().unwrap()).unwrap();
        assert_eq!(newest, format!("v{}", MAX_PER_FILE + 2));
        let _ = std::fs::remove_dir_all(&r);
    }

    #[test]
    fn a_replaced_file_that_is_not_text_is_kept_byte_for_byte() {
        let r = root("bytes");
        std::fs::create_dir_all(&r).unwrap();
        let f = r.join("note.md");
        let big5 = b"# \xa4\xa4\xa4\xe5\n";
        std::fs::write(&f, big5).unwrap();
        keep_replaced(&r, &f, "# new\n").unwrap();
        keep_replaced(&r, &f, "# newer\n").unwrap();
        let all = list(&r, &f);
        assert_eq!(all.len(), 1, "the same bytes twice");
        assert_eq!(std::fs::read(&all[0]).unwrap(), big5);
        let _ = std::fs::remove_dir_all(&r);
    }

    #[test]
    fn stamps_read_as_utc_dates() {
        assert_eq!(stamp(0), "1970-01-01_00-00-00");
        assert_eq!(stamp(1_796_000_000_000), "2026-11-30_00-53-20");
    }
}
