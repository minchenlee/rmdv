//! Says when something in the open folder changed.
//!
//! An event from the system is only a hint: the scan that follows finds out
//! what is different. So events may be lost, doubled or late without harm, and
//! a burst of them (an agent writing, a branch checked out) is one hint.
//!
//! Folders on the network send no events. The app also looks when its window
//! gets the focus, which covers them.

use crate::picker::is_markdown_path;
use notify::event::ModifyKind;
use notify::{Config, Event, EventKind, EventKindMask, RecommendedWatcher, RecursiveMode, Watcher};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::Notify;
use tokio::time::Instant;

/// No event for this long: whoever writes is done for now.
const QUIET: Duration = Duration::from_millis(250);
/// A writer that never pauses is followed at this pace.
const LATEST: Duration = Duration::from_secs(1);

/// The folder to watch, as the sidebar lists it.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Watched {
    pub root: PathBuf,
    /// Dot files are listed too.
    pub hidden: bool,
}

/// One message after each burst of changes in `folder`, and one at the start:
/// something may have changed before the watch was in place.
pub fn subscription(folder: Option<Watched>) -> iced::Subscription<()> {
    use iced::futures::stream;
    let Some(folder) = folder else {
        return iced::Subscription::none();
    };
    iced::Subscription::run_with(folder, |folder| {
        stream::unfold(Ok(folder.clone()), |state: Result<Watched, Watch>| async {
            let watch = match state {
                Ok(folder) => Watch::start(folder).await?,
                Err(mut watch) => {
                    watch.next().await;
                    watch
                }
            };
            Some(((), Err(watch)))
        })
    })
}

struct Watch {
    folder: Watched,
    hints: Arc<Hints>,
    /// Out of its place only while new folders are added to it.
    watcher: Option<RecommendedWatcher>,
}

#[derive(Default)]
struct Hints {
    some: Notify,
    /// A folder came or went.
    folders: AtomicBool,
}

impl Watch {
    /// `None` where the system has no watch to give.
    async fn start(folder: Watched) -> Option<Self> {
        let hints = Arc::new(Hints::default());
        let (to, of) = (hints.clone(), folder.clone());
        let handler = move |event: notify::Result<Event>| {
            let Some(hint) = event.ok().and_then(|event| of.hint(&event)) else {
                return;
            };
            if hint == Hint::Folders {
                to.folders.store(true, Ordering::Release);
            }
            to.some.notify_one();
        };
        let at = folder.clone();
        let watcher = tokio::task::spawn_blocking(move || {
            // Opening and reading a file are no changes.
            let config = Config::default().with_event_kinds(EventKindMask::CORE);
            let mut watcher = RecommendedWatcher::new(handler, config).ok()?;
            follow(&mut watcher, &at).then_some(watcher)
        })
        .await
        .ok()??;
        Some(Self {
            folder,
            hints,
            watcher: Some(watcher),
        })
    }

    /// Waits for the next burst to be over.
    async fn next(&mut self) {
        self.hints.some.notified().await;
        let latest = Instant::now() + LATEST;
        loop {
            let until = latest.min(Instant::now() + QUIET);
            let more = tokio::time::timeout_at(until, self.hints.some.notified()).await;
            if more.is_err() || Instant::now() >= latest {
                break;
            }
        }
        // A new folder needs its own watch on Linux. It is in place before
        // the scan that this hint starts, so nothing falls in between.
        if cfg!(target_os = "linux") && self.hints.folders.swap(false, Ordering::AcqRel) {
            if let Some(mut watcher) = self.watcher.take() {
                let folder = self.folder.clone();
                self.watcher = tokio::task::spawn_blocking(move || {
                    follow(&mut watcher, &folder);
                    watcher
                })
                .await
                .ok();
            }
        }
    }
}

/// Puts the watch on `folder`. Returns whether there is one.
fn follow(watcher: &mut RecommendedWatcher, folder: &Watched) -> bool {
    if !cfg!(target_os = "linux") {
        return watcher
            .watch(&folder.root, RecursiveMode::Recursive)
            .is_ok();
    }
    // Every folder counts against the user's limit of watches, and a
    // recursive one would count all of `node_modules`. So: the folders the
    // sidebar scans, one by one.
    let mut any = false;
    for dir in crate::tree::scanned_folders(&folder.root, folder.hidden) {
        match watcher.watch(&dir, RecursiveMode::NonRecursive) {
            Ok(()) => any = true,
            Err(error) if matches!(error.kind, notify::ErrorKind::MaxFilesWatch) => break,
            // Gone since it was listed, or not readable.
            Err(_) => {}
        }
    }
    any
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Hint {
    /// A document came, went, or was written.
    Documents,
    Folders,
}

impl Watched {
    /// What `event` says about the sidebar and the documents in it.
    fn hint(&self, event: &Event) -> Option<Hint> {
        if event.need_rescan() {
            return Some(Hint::Folders);
        }
        let moved = match event.kind {
            EventKind::Create(_)
            | EventKind::Remove(_)
            | EventKind::Modify(ModifyKind::Name(_)) => true,
            EventKind::Modify(ModifyKind::Data(_) | ModifyKind::Any) => false,
            _ => return None,
        };
        let listed = event.paths.iter().filter(|path| self.lists(path));
        let mut hint = None;
        for path in listed {
            if moved && may_be_folder(path, event.kind) {
                return Some(Hint::Folders);
            }
            if is_markdown_path(path) {
                hint = Some(Hint::Documents);
            }
        }
        hint
    }

    /// Whether the scan looks at `path`: builds and caches write all the time.
    fn lists(&self, path: &Path) -> bool {
        let Ok(inside) = path.strip_prefix(&self.root) else {
            // Another spelling of the folder's path.
            return true;
        };
        inside.components().all(|part| {
            let name = part.as_os_str().to_string_lossy();
            !crate::tree::is_skipped(&name) && (self.hidden || !name.starts_with('.'))
        })
    }
}

fn may_be_folder(path: &Path, kind: EventKind) -> bool {
    use notify::event::{CreateKind, RemoveKind};
    match kind {
        EventKind::Create(CreateKind::Folder) | EventKind::Remove(RemoveKind::Folder) => true,
        EventKind::Create(CreateKind::File) | EventKind::Remove(RemoveKind::File) => false,
        // Not every system says what is gone.
        _ => path.is_dir() || (path.extension().is_none() && !path.exists()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use notify::event::{CreateKind, DataChange, MetadataKind, RemoveKind, RenameMode};

    fn hint(kind: EventKind, path: &str) -> Option<Hint> {
        let folder = Watched {
            root: PathBuf::from("/w"),
            hidden: false,
        };
        folder.hint(&Event::new(kind).add_path(PathBuf::from(path)))
    }

    const WRITTEN: EventKind = EventKind::Modify(ModifyKind::Data(DataChange::Any));
    const CREATED: EventKind = EventKind::Create(CreateKind::File);

    #[test]
    fn documents_and_folders_count() {
        assert_eq!(hint(CREATED, "/w/a.md"), Some(Hint::Documents));
        assert_eq!(hint(WRITTEN, "/w/sub/a.md"), Some(Hint::Documents));
        let renamed = EventKind::Modify(ModifyKind::Name(RenameMode::To));
        assert_eq!(hint(renamed, "/w/a.md"), Some(Hint::Documents));
        let folder = EventKind::Create(CreateKind::Folder);
        assert_eq!(hint(folder, "/w/sub.d"), Some(Hint::Folders));
        let gone = EventKind::Remove(RemoveKind::Any);
        assert_eq!(hint(gone, "/w/sub"), Some(Hint::Folders));
        assert_eq!(hint(gone, "/w/a.md"), Some(Hint::Documents));
    }

    #[test]
    fn builds_other_files_and_reading_do_not() {
        assert_eq!(hint(WRITTEN, "/w/target/debug/a.md"), None);
        assert_eq!(hint(CREATED, "/w/sub/node_modules/x/README.md"), None);
        assert_eq!(hint(CREATED, "/w/.git/index.lock"), None);
        assert_eq!(hint(CREATED, "/w/.a.md.tmp-1"), None);
        assert_eq!(hint(WRITTEN, "/w/src/main.rs"), None);
        let touched = EventKind::Modify(ModifyKind::Metadata(MetadataKind::Any));
        assert_eq!(hint(touched, "/w/a.md"), None);
        // A folder "written" is an entry in it, which has its own event.
        assert_eq!(hint(WRITTEN, "/w/sub"), None);
    }

    #[test]
    fn hidden_files_count_where_they_are_listed() {
        let folder = Watched {
            root: PathBuf::from("/w/.notes"),
            hidden: false,
        };
        let event = |path: &str| Event::new(CREATED).add_path(PathBuf::from(path));
        assert!(folder.hint(&event("/w/.notes/a.md")).is_some());
        assert!(folder.hint(&event("/w/.notes/.b/a.md")).is_none());
        let folder = Watched {
            hidden: true,
            ..folder
        };
        assert!(folder.hint(&event("/w/.notes/.b/a.md")).is_some());
        assert!(folder.hint(&event("/w/.notes/.git/a.md")).is_none());
    }

    /// The real watcher of the system the tests run on.
    #[test]
    fn a_file_written_by_someone_else_is_a_hint() {
        let dir = std::env::temp_dir().join(format!("rmdv-folder-watch-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("target")).unwrap();
        // The app watches the canonical path.
        let dir = std::fs::canonicalize(dir).unwrap();
        let soon = Duration::from_secs(10);
        tokio::runtime::Runtime::new().unwrap().block_on(async {
            let mut watch = Watch::start(Watched {
                root: dir.clone(),
                hidden: false,
            })
            .await
            .expect("a watcher on a local folder");
            let mut hinted =
                async |within: Duration| tokio::time::timeout(within, watch.next()).await.is_ok();
            // Events of the folder's own creation may still be on their way.
            while hinted(Duration::from_secs(1)).await {}

            std::fs::write(dir.join("a.md"), "one").unwrap();
            assert!(hinted(soon).await, "a new file");
            std::fs::write(dir.join("a.md"), "two").unwrap();
            assert!(hinted(soon).await, "a written file");
            std::fs::create_dir(dir.join("sub")).unwrap();
            assert!(hinted(soon).await, "a new folder");
            std::fs::write(dir.join("sub").join("b.md"), "three").unwrap();
            assert!(hinted(soon).await, "a file in the new folder");
            std::fs::rename(dir.join("a.md"), dir.join("c.md")).unwrap();
            assert!(hinted(soon).await, "a renamed file");
            while hinted(Duration::from_secs(1)).await {}

            std::fs::write(dir.join("target").join("d.md"), "built").unwrap();
            std::fs::write(dir.join("main.rs"), "fn main() {}").unwrap();
            assert!(!hinted(Duration::from_secs(1)).await, "a build");
        });
        let _ = std::fs::remove_dir_all(&dir);
    }
}
