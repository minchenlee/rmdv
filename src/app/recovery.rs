//! Getting work back after a crash. Unsaved edits are kept as a draft
//! ([`crate::drafts`]) a moment after they are typed; when a document opens
//! and an earlier run left a draft for it, a banner offers the edits. A file
//! that brought the previous launch down is not reopened
//! ([`crate::launch_guard`]).

use super::*;

/// How long typing may go on before the draft is written again.
const DRAFT_EVERY: std::time::Duration = std::time::Duration::from_secs(1);

/// What the app knows about drafts.
#[derive(Debug, Default)]
pub(super) struct Drafts {
    /// Where drafts are kept (`None`: nowhere).
    pub(super) root: Option<PathBuf>,
    /// The document whose draft this run wrote and has not removed.
    kept: Option<PathBuf>,
    /// The file generation the newest draft holds.
    generation: Option<u64>,
    /// The timer for the next draft runs.
    armed: bool,
    /// A failed write was already reported.
    failed: bool,
    /// The edits an earlier run left, waiting for an answer.
    pub(super) recovered: Option<crate::drafts::Draft>,
}

impl App {
    /// After every message: write a draft soon when there are new unsaved
    /// edits, and remove the draft once there are none. Scratch tabs are
    /// persisted through `scratch_notes` without triggering a recovery banner.
    pub(super) fn sync_draft(&mut self) -> Option<Task<Message>> {
        if self.drafts.root.is_none() || self.window_closing {
            return None;
        }
        let open = if self.dirty && !self.is_scratch_open() {
            self.file.as_ref()
        } else {
            None
        };
        let mut remove = None;
        if self.drafts.kept.is_some() && self.drafts.kept.as_ref() != open {
            if let Some(file) = self.drafts.kept.take() {
                self.drafts.generation = None;
                remove = Some(self.remove_draft_task(file));
            }
        }
        let stale = self.drafts.generation != Some(self.file_refresh_generation);
        if !(self.dirty && !self.is_scratch_open() && self.file.is_some() && stale)
            || self.drafts.armed
        {
            return remove;
        }
        self.drafts.armed = true;
        let timer = Task::perform(async move { tokio::time::sleep(DRAFT_EVERY).await }, |()| {
            Message::DraftDue
        });
        Some(match remove {
            Some(remove) => Task::batch([remove, timer]),
            None => timer,
        })
    }

    /// The draft timer fired: write the text as it is now.
    pub(super) fn draft_due(&mut self) -> Task<Message> {
        self.drafts.armed = false;
        if self.is_scratch_open() {
            return Task::none();
        }
        // Taking the text can find that it matches the file again.
        let text = self.current_text();
        let (true, Some(path), Some(root)) =
            (self.dirty, self.file.clone(), self.drafts.root.clone())
        else {
            return Task::none();
        };
        self.drafts.generation = Some(self.file_refresh_generation);
        self.drafts.kept = Some(path.clone());
        let ticket = crate::doc_save::ticket(&crate::drafts::store_for(&root, &path));
        Task::perform(
            async move {
                crate::drafts::keep(ticket, &crate::drafts::Draft { path, text })
                    .map_err(|e| e.to_string())
            },
            Message::DraftKept,
        )
    }

    pub(super) fn draft_kept(&mut self, result: Result<(), String>) -> Task<Message> {
        match result {
            Err(e) if !self.drafts.failed => {
                self.drafts.failed = true;
                self.show_error_toast(format!("Unsaved edits have no backup: {e}"))
            }
            _ => Task::none(),
        }
    }

    /// The document's text, with edits the reader has not taken yet.
    fn current_text(&mut self) -> String {
        if let Some(editor) = &self.editor {
            return editor.text();
        }
        self.rich_settle_now();
        self.source.clone()
    }

    fn remove_draft_task(&self, file: PathBuf) -> Task<Message> {
        let Some(root) = self.drafts.root.clone() else {
            return Task::none();
        };
        let ticket = crate::doc_save::ticket(&crate::drafts::store_for(&root, &file));
        Task::perform(async move { crate::drafts::remove(ticket) }, |_| {
            Message::Noop
        })
    }

    /// The window closes after the edits were saved or discarded, and no
    /// task runs any more: remove the draft now.
    pub(super) fn drop_draft_now(&mut self) {
        if let (Some(root), Some(file)) = (self.drafts.root.as_ref(), self.drafts.kept.take()) {
            let ticket = crate::doc_save::ticket(&crate::drafts::store_for(root, &file));
            let _ = crate::drafts::remove(ticket);
        }
    }

    /// `path` was just opened: offer the edits an earlier run left for it.
    /// They also go to local history, so no answer can lose them.
    pub(super) fn offer_draft(&mut self, path: &Path) -> Task<Message> {
        self.drafts.recovered = None;
        // Edits put back into a view-only document could not be saved. The
        // draft stays for when the file can be edited.
        if self.view_only.is_some() {
            return Task::none();
        }
        let Some(root) = self.drafts.root.as_ref() else {
            return Task::none();
        };
        let Some(draft) = crate::drafts::load(root, path) else {
            return Task::none();
        };
        if draft.text == self.source {
            return self.remove_draft_task(path.to_path_buf());
        }
        let keep = self.snapshot_task(path.to_path_buf(), draft.text.clone());
        self.drafts.recovered = Some(draft);
        keep
    }

    /// Put the recovered edits back, unsaved.
    pub(super) fn draft_restore(&mut self) -> Task<Message> {
        let Some(draft) = self.drafts.recovered.take() else {
            return Task::none();
        };
        if self.file.as_deref() != Some(draft.path.as_path()) {
            return Task::none();
        }
        let current = self.current_text();
        let mut tasks = Vec::new();
        if self.dirty {
            tasks.push(self.snapshot_task(draft.path, current.clone()));
        }
        self.bump_file_refresh_generation();
        if let Some(editor) = self.editor.as_mut() {
            crate::history::replace_text(editor, &draft.text);
            self.edit_history.replaced(editor, current);
        }
        self.source = draft.text;
        self.dirty = self.source != self.saved_source;
        self.reparse_source();
        tasks.extend(self.prime_document_images());
        tasks.push(self.prime_diagram_cache());
        tasks.push(self.show_toast("Edits restored. ⌘S saves them.".into()));
        Task::batch(tasks)
    }

    /// Keep the file as it is; the edits stay in local history.
    pub(super) fn draft_discard(&mut self) -> Task<Message> {
        let Some(draft) = self.drafts.recovered.take() else {
            return Task::none();
        };
        // Edits typed since then have their own draft in the same place.
        let remove = if self.drafts.kept.as_ref() == Some(&draft.path) {
            Task::none()
        } else {
            self.remove_draft_task(draft.path)
        };
        Task::batch([
            remove,
            self.show_toast("Discarded. A copy is in Local History.".into()),
        ])
    }

    /// The banner over the document while recovered edits wait.
    pub(super) fn recovery_layer(&self, pal: Palette) -> Element<'_, Message> {
        let waiting = self.drafts.recovered.as_ref().filter(|draft| {
            self.external_conflict.is_none() && self.file.as_ref() == Some(&draft.path)
        });
        let Some(draft) = waiting else {
            return Space::new().into();
        };
        conflict::question_banner(
            format!(
                "“{}” has edits that were not saved when rmdv last closed.",
                conflict::shown_name(&draft.path)
            ),
            ("Restore Edits", Message::DraftRestore),
            ("Discard", Message::DraftDiscard),
            pal,
        )
    }
}

impl App {
    /// The file the previous launch did not survive reopening.
    pub(super) fn take_launch_culprit(&self) -> Option<PathBuf> {
        crate::launch_guard::take_culprit(self.launch_store.as_deref()?)
    }

    /// Reopen the tab at `index` on launch, on trial until the window has
    /// lived with it for a moment.
    pub(super) fn reopen_tab_guarded(&mut self, index: usize) -> Task<Message> {
        let store = self.launch_store.clone();
        let file = self.tabs.get(index).map(|tab| tab.path.clone());
        let trial = match (store, file) {
            (Some(store), Some(file)) => {
                crate::launch_guard::begin(&store, &file);
                Task::perform(
                    async move { tokio::time::sleep(crate::launch_guard::SETTLE).await },
                    |()| {
                        crate::launch_guard::finish();
                        Message::Noop
                    },
                )
            }
            _ => Task::none(),
        };
        Task::batch([self.activate_tab(index), trial])
    }
}
