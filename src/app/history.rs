//! Navigation history: Back and Forward between files and `#fragment` jumps,
//! like a browser. Every file open records the stop it leaves, whatever
//! opened it (tree, finder, link, mind map, Full Mindmap, a tab, recent
//! rows, IPC). A stop keeps its scroll position and reading surface, and
//! comes back through the tab scroll restore (`body_restore`), so it lands right
//! under the virtual scroll window.

use super::*;

impl App {
    /// The stop on screen now: the open file, its reader's scroll position,
    /// and its reading surface (the source view counts as Read).
    fn history_here(&self) -> Option<HistoryEntry> {
        let path = self.file.clone()?;
        let mode = if self.view_mode == ViewMode::Mindmap {
            ViewMode::Mindmap
        } else {
            ViewMode::Rendered
        };
        // A restore still on its way (a quick second Back, before the
        // reader reports the new file's viewport) is where the reader is.
        let position = self
            .body_restore
            .or(self.history.arriving)
            .unwrap_or_else(|| self.position_now());
        Some(HistoryEntry {
            path,
            position,
            mode,
        })
    }

    /// A new navigation leaves the current stop: it goes on Back, and
    /// Forward no longer applies.
    pub(super) fn record_history(&mut self) {
        let here = self.history_here();
        self.record_stop(here);
    }

    fn record_stop(&mut self, here: Option<HistoryEntry>) {
        if let Some(here) = here {
            NavHistory::push(&mut self.history.back, here);
        }
        self.history.forward.clear();
    }

    /// `apply_loaded_file` is about to replace the open file with `path`.
    /// A pending Back or Forward to `path` moves the stacks and returns the
    /// stop to restore; any other open records an ordinary navigation.
    pub(super) fn history_on_file_switch(&mut self, path: &Path) -> Option<HistoryEntry> {
        let here = self.history_here();
        // The new file starts without a restore of its own.
        self.history.arriving = None;
        if let Some((dir, target)) = self.history.pending.take() {
            let same = |entry: &HistoryEntry| {
                entry.path == path
                    || canonicalize_existing_path(entry.path.clone())
                        == canonicalize_existing_path(path.to_path_buf())
            };
            let (from, to) = self.history.stacks_mut(dir);
            let lands = from.last().is_some_and(|e| e.path == target && same(e));
            if lands {
                let entry = from.pop();
                if let Some(here) = here {
                    NavHistory::push(to, here);
                }
                return entry;
            }
        }
        self.record_stop(here);
        None
    }

    /// A Back or Forward stop has loaded: show its surface and scroll the
    /// reader back to where it was once the new content reports its size
    /// (`BodyScrolled` applies `body_restore`).
    pub(super) fn restore_history_after_file(&mut self, entry: HistoryEntry) -> Task<Message> {
        self.view_mode = entry.mode;
        if entry.mode == ViewMode::Mindmap {
            self.mindmap_focus_first_child();
            return Task::none();
        }
        // The body scrollable keeps its offset across files, so a stop saved
        // at the top still needs the scroll to the top.
        if entry.position.fraction > 0.0 {
            self.body_restore = Some(entry.position);
        }
        self.history.arriving = Some(entry.position);
        // It also reports a viewport only when it changes. Coming back past
        // a file too short to scroll, the old viewport repeats exactly and
        // no report would come, so start from the top: that change always
        // reports, and then the restore applies.
        iced::widget::operation::scroll_to(
            Self::scroll_id(),
            iced::widget::scrollable::AbsoluteOffset { x: 0.0, y: 0.0 },
        )
    }

    /// A stop in the open file (a `#fragment` jump): no reload, only the
    /// surface and the scroll position change.
    fn restore_history_here(&mut self, entry: HistoryEntry) -> Task<Message> {
        if self.view_mode == ViewMode::Raw || self.editor.is_some() {
            self.leave_source_view();
        }
        self.view_mode = entry.mode;
        if entry.mode == ViewMode::Mindmap {
            return Task::none();
        }
        self.history.arriving = Some(entry.position);
        let max = self.body_viewport.as_ref().map_or(0.0, |viewport| {
            (viewport.content_bounds().height - viewport.bounds().height).max(0.0)
        });
        if max > 0.0 {
            self.body_restore = None;
            return match entry.position.place {
                Some(place) => self.go_to_place(place),
                None => self.restore_body_position(entry.position.fraction),
            };
        }
        self.body_restore = Some(entry.position);
        Task::none()
    }

    /// A modal (an overlay, the close confirmation, a context
    /// menu) owns the pointer and keyboard; Back and Forward wait until it
    /// closes.
    pub(super) fn history_blocked(&self) -> bool {
        self.overlay != Overlay::None || self.close_confirm.is_some() || self.context_menu.is_some()
    }

    /// The ways a two-finger swipe may go now, as
    /// `crate::native_swipe::{BACK, FORWARD}` bits: only on the reader, with
    /// no modal over it, toward a stop history has.
    pub(super) fn swipe_directions(&self) -> u8 {
        if self.history_blocked() || !self.reader_shows_document() {
            return 0;
        }
        let mut directions = 0;
        if self.can_go(HistoryDir::Back) {
            directions |= crate::native_swipe::BACK;
        }
        if self.can_go(HistoryDir::Forward) {
            directions |= crate::native_swipe::FORWARD;
        }
        directions
    }

    /// The reader's wheel gate looks for a swipe start under the pointer
    /// only where a swipe can start: on macOS, while one is armed.
    pub(super) fn reader_swipe_probe(&self) -> bool {
        crate::native_swipe::SUPPORTED && self.swipe_directions() != 0
    }

    /// A completed swipe from the macOS bridge goes Back or Forward, as the
    /// mouse side buttons do, while the reader still allows it.
    pub(super) fn native_swipe(&mut self, dir: HistoryDir) -> Task<Message> {
        let bit = match dir {
            HistoryDir::Back => crate::native_swipe::BACK,
            HistoryDir::Forward => crate::native_swipe::FORWARD,
        };
        if self.swipe_directions() & bit == 0 {
            self.swipe_hint = None;
            return Task::none();
        }
        self.swipe_counted(dir, std::time::Instant::now());
        self.history_go(dir)
    }

    pub(super) fn can_go(&self, dir: HistoryDir) -> bool {
        !self.history.stack(dir).is_empty()
    }

    /// Back or Forward. Unsaved edits block it with the Save toast;
    /// deleted files on the way are skipped with a toast.
    pub(super) fn history_go(&mut self, dir: HistoryDir) -> Task<Message> {
        if self.history_blocked() || !self.can_go(dir) {
            return Task::none();
        }
        // An editor's draft first (review r3 #1).
        let commit = match self.rich_resolve_src(true) {
            Err(held) => return held,
            Ok(commit) => commit,
        };
        if self.dirty_after_autosave() {
            let toast = self.show_unsaved_edits_toast(self.unsaved_edits_open_message());
            return Task::batch([commit, toast]);
        }
        let current = self.file.clone();
        let mut skipped: Vec<String> = Vec::new();
        let target = loop {
            let (from, _) = self.history.stacks_mut(dir);
            let Some(top) = from.last() else {
                break None;
            };
            if current.as_ref() == Some(&top.path) || top.path.is_file() {
                break Some(top.clone());
            }
            let missing = from.pop().map(|e| e.path).unwrap_or_default();
            skipped.push(
                missing
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_else(|| missing.display().to_string()),
            );
        };
        let mut tasks = Vec::new();
        if !skipped.is_empty() {
            let verb = if skipped.len() == 1 { "file" } else { "files" };
            tasks.push(self.show_toast(format!("Skipped missing {verb}: {}", skipped.join(", "))));
        }
        let Some(target) = target else {
            return Task::batch(tasks);
        };
        // Like a toolbar view switch: pages over the reader close first.
        self.settings_open = false;
        if self.vault_open {
            tasks.push(self.update(Message::VaultClose));
        }
        if self.full_mindmap.is_some() {
            tasks.push(self.exit_full_mindmap(false));
            if self.full_mindmap.is_some() {
                // The exit waits for a workspace refresh; the reader shows
                // first, and Back applies from there.
                return Task::batch(tasks);
            }
        }
        if current.as_ref() == Some(&target.path) {
            let here = self.history_here();
            let (from, to) = self.history.stacks_mut(dir);
            let entry = from.pop().unwrap_or(target);
            if let Some(here) = here {
                NavHistory::push(to, here);
            }
            tasks.push(self.restore_history_here(entry));
            return Task::batch(tasks);
        }
        let checkpoint = self.checkpoint_active_tab();
        self.invalidate_pending_tab_restore();
        self.history.pending = Some((dir, target.path.clone()));
        tasks.push(checkpoint);
        tasks.push(self.begin_generic_file_load(target.path));
        Task::batch(tasks)
    }

    /// Opening another workspace starts a new history.
    pub(super) fn clear_history(&mut self) {
        self.history = NavHistory::default();
    }
}
