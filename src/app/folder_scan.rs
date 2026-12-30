//! Reading a folder that was opened, off the interface thread.
//!
//! Most folders are read within [`SCAN_GRACE`] and show at once, with their
//! files. A larger or slower one (a network drive, a cold disk) shows with
//! an empty tree while its scan goes on, and [`App::opened_folder_scanned`] fills it
//! in. Until then [`App::folder_unread`] holds, and whatever needs the list
//! of files waits for [`App::folder_read`].

#[cfg(test)]
mod tests;

use super::*;
use std::time::Duration;

/// How long the interface waits for a scan before it goes on without it:
/// about two frames. A small folder then never flashes an empty tree.
pub(super) const SCAN_GRACE: Duration = Duration::from_millis(30);

/// A scan of the open folder whose answer has not come yet. Any other
/// snapshot shown first makes it stale.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PendingFolderScan {
    id: u64,
    path: PathBuf,
    show_hidden: bool,
    /// Nothing of the folder is known yet: its tree is still empty.
    unread: bool,
}

type ScanResult = Result<tree::WorkspaceSnapshot, String>;

type Running = futures::channel::oneshot::Receiver<ScanResult>;

/// Scan `path` on a thread of its own, waiting up to `grace` for the answer.
/// `Err` is the scan still running.
fn scan(path: &Path, show_hidden: bool, grace: Duration) -> Result<ScanResult, Running> {
    let (answer, mut result) = futures::channel::oneshot::channel();
    let (done, finished) = std::sync::mpsc::channel();
    let root = path.to_path_buf();
    let started = std::thread::Builder::new()
        .name("folder-scan".into())
        .spawn(move || {
            let _ = answer.send(tree::build_workspace(&root, show_hidden));
            let _ = done.send(());
        });
    if let Err(error) = started {
        return Ok(Err(error.to_string()));
    }
    // Zero, in tests, never sees the answer, however fast it is.
    if !grace.is_zero() {
        let _ = finished.recv_timeout(grace);
        match result.try_recv() {
            Ok(Some(result)) => return Ok(result),
            Ok(None) => {}
            Err(_) => return Ok(Err(SCAN_STOPPED.into())),
        }
    }
    Err(result)
}

const SCAN_STOPPED: &str = "the scan stopped";

impl App {
    /// Show `path` as the workspace. A folder opened on purpose (`remember`,
    /// not a file's implied parent) joins the recent folders. One that turns
    /// out at once to be unreadable leaves the workspace as it is.
    pub(super) fn show_folder(
        &mut self,
        path: PathBuf,
        remember: bool,
        open_sidebar: bool,
    ) -> Task<Message> {
        let path = canonicalize_existing_path(path);
        match scan(&path, self.show_hidden, self.scan_grace) {
            Ok(Ok(snapshot)) => {
                if remember {
                    self.remember_recent_folder(&path);
                }
                self.apply_workspace_snapshot(path, snapshot, open_sidebar);
                Task::none()
            }
            Ok(Err(error)) => {
                self.folder_scan_failed(&path, &error);
                Task::none()
            }
            Err(running) => {
                if remember {
                    self.remember_recent_folder(&path);
                }
                // The folder that is open already keeps its tree meanwhile.
                let unread = self.workspace.as_ref() != Some(&path) || self.folder_unread();
                if unread {
                    let empty = tree::WorkspaceSnapshot::unread(&path);
                    self.apply_workspace_snapshot(path.clone(), empty, open_sidebar);
                } else {
                    self.settle_opened_workspace(open_sidebar);
                }
                self.wait_for_scan(path, unread, running)
            }
        }
    }

    /// Scan the open folder again under the hidden-file filter as it is now.
    /// The tree shown stays until the answer is there.
    pub(super) fn rescan_folder(&mut self) -> Task<Message> {
        let Some(path) = self.workspace.clone() else {
            return Task::none();
        };
        match scan(&path, self.show_hidden, self.scan_grace) {
            Ok(Ok(snapshot)) => {
                self.replace_workspace_snapshot(path, snapshot);
                Task::none()
            }
            Ok(Err(error)) => {
                self.pending_folder_scan = None;
                self.error = Some(format!("Couldn't refresh {}: {error}", path.display()));
                Task::none()
            }
            Err(running) => {
                let unread = self.folder_unread();
                self.wait_for_scan(path, unread, running)
            }
        }
    }

    fn wait_for_scan(&mut self, path: PathBuf, unread: bool, running: Running) -> Task<Message> {
        self.folder_scan_seq = self.folder_scan_seq.wrapping_add(1);
        let request = PendingFolderScan {
            id: self.folder_scan_seq,
            path,
            show_hidden: self.show_hidden,
            unread,
        };
        self.pending_folder_scan = Some(request.clone());
        Task::perform(
            async move { running.await.unwrap_or_else(|_| Err(SCAN_STOPPED.into())) },
            move |result| Message::FolderScanned { request, result },
        )
    }

    /// The answer to a scan that took longer than the interface waited.
    pub(super) fn opened_folder_scanned(
        &mut self,
        request: PendingFolderScan,
        result: ScanResult,
    ) -> Task<Message> {
        if self.pending_folder_scan.as_ref() != Some(&request) {
            return Task::none();
        }
        if request.show_hidden != self.show_hidden {
            // The filter changed in the mind map, which scans by itself but
            // may be left before its answer comes.
            return self.rescan_folder();
        }
        self.pending_folder_scan = None;
        match result {
            Ok(snapshot) => {
                self.replace_workspace_snapshot(request.path, snapshot);
                if self.full_mindmap.is_some() {
                    self.invalidate_full_mindmap_layout();
                    self.normalize_full_mindmap_workspace();
                }
            }
            Err(error) => self.folder_scan_failed(&request.path, &error),
        }
        Task::none()
    }

    fn folder_scan_failed(&mut self, path: &Path, error: &str) {
        let message = format!("Couldn't index {}: {error}", path.display());
        if let Some(full) = self.full_mindmap.as_mut() {
            full.load_error = Some(message);
        } else {
            self.set_error_for(message, path.to_path_buf());
        }
    }

    /// The open folder is still being read for the first time: its tree and
    /// its list of files are empty, which does not mean that it is.
    pub(super) fn folder_unread(&self) -> bool {
        self.pending_folder_scan
            .as_ref()
            .is_some_and(|scan| scan.unread)
    }

    /// Runs once the open folder is no longer unread, whichever scan brought
    /// its files: does what had to wait for them.
    pub(super) fn folder_read(&mut self) -> Task<Message> {
        // `[[wikilinks]]` of a document that was there before the files.
        let mut blocks = std::mem::take(&mut self.ast);
        self.resolve_wiki_urls(&mut blocks);
        self.ast = blocks;
        self.check_links();
        let waited = std::mem::take(&mut self.vault_waits);
        if waited && (self.vault_open || self.pending_ipc_search.is_some()) {
            return self.start_vault_search(false);
        }
        Task::none()
    }

    /// [`App::show_folder`] for tests that go on without its task.
    #[cfg(test)]
    pub(super) fn set_workspace(&mut self, path: PathBuf, open_sidebar: bool) {
        let _ = self.show_folder(path, open_sidebar, open_sidebar);
    }
}
