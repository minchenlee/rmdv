//! Where each file was last read, newest first: the store behind "open a
//! file where you left it" and the file finder's recent files.
//!
//! Tabs keep the position of every open document (`crate::tabs`). This log
//! outlives them, so a file whose tab was closed or replaced still opens at
//! its place. It is `reading.json` in the config folder, holds paths and
//! scroll fractions only, and never leaves the machine.

use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

const FILE_NAME: &str = "reading.json";
/// Files kept; the one read longest ago drops off first.
pub const MAX: usize = 500;
/// Scrolled less than this: the file is as good as unread.
const STARTED: f32 = 0.01;
/// Scrolled past this: the file is finished, and opens at its top again.
const FINISHED: f32 = 0.985;

/// A place in a document, by its content: it stays the same line when the
/// window, the font, or text elsewhere in the file changes.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Place {
    /// The block at the reader's top line: the hash of its content.
    pub block: u64,
    /// The source line it started on: tells equal blocks apart, and stands
    /// in for a block that was edited since.
    pub line: u32,
    /// The row at the top, inside a long list, table, or listing.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub row: Option<u32>,
    /// How far into that block or row the top line is, as a share of its
    /// height.
    pub within: f32,
}

/// Where the reader is in a document.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Position {
    /// Share of the scrollable range, 0 to 1. It shifts with every height
    /// that turns out different, so it only stands in for a missing place.
    pub fraction: f32,
    pub place: Option<Place>,
}

impl From<f32> for Position {
    fn from(fraction: f32) -> Self {
        Self {
            fraction,
            place: None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Entry {
    pub path: PathBuf,
    /// Reader position as a [0, 1] fraction of the scrollable range.
    #[serde(default)]
    pub position: f32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub place: Option<Place>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct ReadingLog {
    #[serde(default)]
    entries: Vec<Entry>,
    /// Counts changes of the order, for views that cache it.
    #[serde(skip)]
    revision: u64,
    #[serde(skip)]
    unsaved: bool,
}

impl ReadingLog {
    /// `path` was opened now: it becomes the newest entry and keeps its
    /// position.
    pub fn touch(&mut self, path: &Path) {
        let entry = match self.index_of(path) {
            Some(0) => return,
            Some(index) => self.entries.remove(index),
            None => Entry {
                path: path.to_path_buf(),
                position: 0.0,
                place: None,
            },
        };
        self.entries.insert(0, entry);
        self.entries.truncate(MAX);
        self.changed_order();
    }

    /// The reader of `path` is scrolled to `position`. Files the log does
    /// not hold are left out.
    pub fn set_position(&mut self, path: &Path, position: impl Into<Position>) {
        let Position { fraction, place } = position.into();
        let fraction = crate::tabs::normalize_position(fraction);
        if let Some(index) = self.index_of(path) {
            let entry = &mut self.entries[index];
            if (entry.position, entry.place) != (fraction, place) {
                (entry.position, entry.place) = (fraction, place);
                self.unsaved = true;
            }
        }
    }

    /// Where to reopen `path`: `None` for a file not started, or read to
    /// its end.
    pub fn resume(&self, path: &Path) -> Option<f32> {
        let position = self.entries.get(self.index_of(path)?)?.position;
        (STARTED..FINISHED).contains(&position).then_some(position)
    }

    /// [`ReadingLog::resume`] with the place, when the log holds one.
    pub fn resume_at(&self, path: &Path) -> Option<Position> {
        Some(Position {
            fraction: self.resume(path)?,
            place: self.entries.get(self.index_of(path)?)?.place,
        })
    }

    /// The files, newest first.
    pub fn paths(&self) -> impl Iterator<Item = &Path> {
        self.entries.iter().map(|entry| entry.path.as_path())
    }

    pub fn revision(&self) -> u64 {
        self.revision
    }

    /// A file or folder moved from `old` to `new`: its entries follow.
    pub fn rewire(&mut self, old: &Path, new: &Path) {
        let mut changed = false;
        for entry in &mut self.entries {
            if let Ok(rest) = entry.path.strip_prefix(old) {
                entry.path = if rest.as_os_str().is_empty() {
                    new.to_path_buf()
                } else {
                    new.join(rest)
                };
                changed = true;
            }
        }
        if changed {
            self.changed_order();
        }
    }

    /// The log stored at `store`; empty when it is missing or unreadable.
    pub fn load(store: &Path) -> Self {
        let mut log: ReadingLog = std::fs::read_to_string(store)
            .ok()
            .and_then(|text| serde_json::from_str(&text).ok())
            .unwrap_or_default();
        log.entries.retain(|entry| entry.path.is_absolute());
        log.entries.truncate(MAX);
        for entry in &mut log.entries {
            entry.position = crate::tabs::normalize_position(entry.position);
        }
        log
    }

    /// Write the log to `store` if it changed since the last write.
    pub fn save(&mut self, store: &Path) {
        if !self.unsaved {
            return;
        }
        self.unsaved = false;
        let result = serde_json::to_string(self)
            .map_err(std::io::Error::other)
            .and_then(|json| crate::fs_atomic::write_atomic(store, json.as_bytes()));
        if let Err(error) = result {
            eprintln!("rmdv: could not save {}: {error}", store.display());
        }
    }

    fn index_of(&self, path: &Path) -> Option<usize> {
        self.entries.iter().position(|entry| entry.path == path)
    }

    fn changed_order(&mut self) {
        self.revision = self.revision.wrapping_add(1);
        self.unsaved = true;
    }
}

pub fn store_path() -> Option<PathBuf> {
    dirs::config_dir().map(|dir| dir.join("rmdv").join(FILE_NAME))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn paths(log: &ReadingLog) -> Vec<&str> {
        log.paths().filter_map(Path::to_str).collect()
    }

    #[test]
    fn the_file_opened_last_comes_first_and_keeps_its_position() {
        let mut log = ReadingLog::default();
        log.touch(Path::new("/a.md"));
        log.set_position(Path::new("/a.md"), 0.4);
        log.touch(Path::new("/b.md"));
        assert_eq!(paths(&log), ["/b.md", "/a.md"]);
        log.touch(Path::new("/a.md"));
        assert_eq!(paths(&log), ["/a.md", "/b.md"]);
        assert_eq!(log.resume(Path::new("/a.md")), Some(0.4));
    }

    #[test]
    fn an_unread_or_finished_file_opens_at_the_top() {
        let mut log = ReadingLog::default();
        let path = Path::new("/a.md");
        assert_eq!(log.resume(path), None, "never opened");
        log.touch(path);
        assert_eq!(log.resume(path), None, "not scrolled");
        log.set_position(path, 1.0);
        assert_eq!(log.resume(path), None, "read to the end");
        log.set_position(path, f32::NAN);
        assert_eq!(log.resume(path), None);
    }

    #[test]
    fn the_oldest_files_drop_off() {
        let mut log = ReadingLog::default();
        for i in 0..MAX + 3 {
            log.touch(&PathBuf::from(format!("/{i}.md")));
        }
        assert_eq!(log.paths().count(), MAX);
        assert_eq!(
            log.paths().next(),
            Some(Path::new(&format!("/{}.md", MAX + 2)))
        );
        assert_eq!(log.paths().last(), Some(Path::new("/3.md")));
    }

    #[test]
    fn a_renamed_folder_keeps_its_positions() {
        let mut log = ReadingLog::default();
        log.touch(Path::new("/w/old/a.md"));
        log.set_position(Path::new("/w/old/a.md"), 0.5);
        log.rewire(Path::new("/w/old"), Path::new("/w/new"));
        assert_eq!(log.resume(Path::new("/w/new/a.md")), Some(0.5));
        assert_eq!(log.resume(Path::new("/w/old/a.md")), None);
    }

    #[test]
    fn saves_only_changes_and_survives_a_broken_file() {
        let dir = std::env::temp_dir().join(format!("rmdv-reading-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let store = dir.join("reading.json");

        let mut log = ReadingLog::default();
        log.save(&store);
        assert!(!store.exists(), "nothing to save");
        log.touch(Path::new("/a.md"));
        log.set_position(Path::new("/a.md"), 0.25);
        log.save(&store);
        assert_eq!(
            ReadingLog::load(&store).resume(Path::new("/a.md")),
            Some(0.25)
        );

        std::fs::write(&store, "{ not json").unwrap();
        assert_eq!(ReadingLog::load(&store).paths().count(), 0);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
