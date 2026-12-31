//! Tabs (#90): one list of open documents for every workspace, shown down
//! the left panel. The active tab follows navigation: opening a file
//! anywhere (the file tree, a link, the finder, Back) shows it in the
//! active tab. A file opened from the tree or ⌘P gets a new tab.
//! Switching tabs saves the outgoing tab's reading position and restores the
//! incoming one's; a tab from another workspace opens that workspace first.
//! The list and each tab's position persist across launches.

use super::*;
use crate::tabs::{Tab, TabContext, TabMode};

impl App {
    pub(super) fn persist_tabs_now(&mut self) {
        self.tabs_persist_pending = false;
        self.tabs_persist_generation = self.tabs_persist_generation.wrapping_add(1);
        // Nothing changed: no write (a close in full screen writes nothing).
        if self.prefs.tabs == self.tabs {
            return;
        }
        self.prefs.tabs = self.tabs.clone();
        self.save_prefs();
    }

    /// Debounce position checkpoints so rapid scrolling owns at most one
    /// sleeping task and one follow-up write. The in-memory tab always holds
    /// the latest position even while the write waits.
    pub(super) fn schedule_tabs_persist(&mut self) -> Task<Message> {
        self.tabs_persist_generation = self.tabs_persist_generation.wrapping_add(1);
        if self.tabs_persist_pending {
            return Task::none();
        }
        self.tabs_persist_pending = true;
        let generation = self.tabs_persist_generation;
        Task::perform(
            async move {
                tokio::time::sleep(std::time::Duration::from_millis(220)).await;
                generation
            },
            Message::TabsPersist,
        )
    }

    pub(super) fn tabs_persist_settled(&mut self, generation: u64) -> Task<Message> {
        if !self.tabs_persist_pending {
            return Task::none();
        }
        if generation != self.tabs_persist_generation {
            self.tabs_persist_pending = false;
            return self.schedule_tabs_persist();
        }
        self.persist_tabs_now();
        self.read_row_at_rest()
    }

    pub(super) fn invalidate_pending_tab_restore(&mut self) {
        self.tab_activation_generation = self.tab_activation_generation.wrapping_add(1);
        self.invalidate_pending_watcher_reload();
        self.pending_tab_restore = None;
        self.body_restore = None;
    }

    fn begin_pending_tab_restore(&mut self, index: usize, tab: Tab) -> PendingTabRestore {
        // A ⌘-click open this switch supersedes adds no tab later.
        self.pending_new_tab = None;
        self.tab_activation_generation = self.tab_activation_generation.wrapping_add(1);
        self.invalidate_pending_watcher_reload();
        self.body_restore = None;
        let pending = PendingTabRestore {
            generation: self.tab_activation_generation,
            index,
            tab,
            nav: None,
        };
        self.pending_tab_restore = Some(pending.clone());
        pending
    }

    pub(super) fn tab_restore_is_current(&self, pending: &PendingTabRestore) -> bool {
        self.tab_activation_generation == pending.generation
            && self.tabs.active == pending.index
            && self
                .tabs
                .get(pending.index)
                .is_some_and(|tab| tab.path == pending.tab.path)
    }

    /// The scrolled fraction of `viewport`'s range, 0 at the top.
    pub(super) fn scroll_fraction(viewport: Option<&iced::widget::scrollable::Viewport>) -> f32 {
        let Some(viewport) = viewport else {
            return 0.0;
        };
        let max = (viewport.content_bounds().height - viewport.bounds().height).max(0.0);
        if max <= 0.0 {
            return 0.0;
        }
        crate::tabs::normalize_position(viewport.absolute_offset().y / max)
    }

    /// The reading context of the open document. The source view maps to the
    /// rendered reader, never to unsaved editor text.
    fn current_tab_context(&self) -> TabContext {
        TabContext {
            mode: if self.view_mode == ViewMode::Mindmap {
                TabMode::DocumentMindmap
            } else {
                TabMode::Rendered
            },
            body_position: self.reader_fraction(),
            place: self.place_now(),
            mindmap_selection: self.mindmap_selected.map(|id| id.0),
            mindmap_panel_open: self.mindmap_panel_open,
        }
    }

    /// Save the reader's position into the active tab when it shows the
    /// open document. Full Mindmap covers the reader and saves nothing.
    pub(super) fn checkpoint_active_tab(&mut self) -> Task<Message> {
        if self.full_mindmap.is_some() || self.pending_tab_restore.is_some() {
            return Task::none();
        }
        let Some(file) = self.file.as_deref() else {
            return Task::none();
        };
        if self.tabs.active_tab().map(|tab| tab.path.as_path()) != Some(file) {
            return Task::none();
        }
        let mut context = self.current_tab_context().normalized();
        // No reader report yet (a load just cleared it, a restore still
        // waits, or the mind map shows): keep the saved position.
        let unknown = (self.body_viewport.is_none() && !self.rich_shown())
            || self.body_restore.is_some()
            || self.view_mode == ViewMode::Mindmap;
        let Some(tab) = self.tabs.active_tab_mut() else {
            return Task::none();
        };
        if unknown {
            context.body_position = tab.context.body_position;
            context.place = tab.context.place;
        } else if !is_scratch_path(&tab.path) {
            self.reading_log.set_position(&tab.path, context.position());
        }
        if tab.context == context {
            return Task::none();
        }
        tab.context = context;
        self.schedule_tabs_persist()
    }

    /// A file opened by ordinary navigation: it shows in the active tab, or
    /// in a new tab when ⌘-click asked for one. The first file makes the
    /// first tab.
    pub(super) fn show_file_in_tab(&mut self, path: &Path) {
        let new_tab = self.pending_new_tab.take().is_some_and(|wanted| {
            canonicalize_existing_path(wanted) == canonicalize_existing_path(path.to_path_buf())
        });
        let root = if is_scratch_path(path) {
            None
        } else {
            self.workspace.clone()
        };
        if self.tabs.active_tab().map(|tab| tab.path.as_path()) == Some(path) {
            return;
        }
        if let Some(index) = self.tabs.position_of(path) {
            // The file has a tab already (Back to a file another tab shows,
            // a link, a second ⌘-click): that tab becomes active, and the
            // active tab keeps its own file.
            self.tabs.active = index;
        } else if new_tab {
            let tab = Tab::new(path.to_path_buf(), root.as_deref());
            if self.tabs.open_after_active(tab).is_none() {
                self.tabs
                    .replace_active(path.to_path_buf(), root.as_deref());
            }
        } else {
            self.tabs
                .replace_active(path.to_path_buf(), root.as_deref());
        }
        self.persist_tabs_now();
    }

    /// Restore `tab`'s reading context once its file is the open document.
    pub(super) fn apply_tab_restore_after_file(&mut self, path: &Path, tab: Tab) -> Task<Message> {
        self.view_mode = match tab.context.mode {
            TabMode::DocumentMindmap => ViewMode::Mindmap,
            TabMode::Rendered => ViewMode::Rendered,
        };
        self.editor = None;
        self.edit_history.clear();
        self.mindmap_selected = tab
            .context
            .mindmap_selection
            .map(crate::ast::BlockId)
            .filter(|id| {
                *id == crate::mindmap::DOC_ROOT
                    || self.ast.iter().any(|(block_id, _)| block_id == id)
            });
        self.mindmap_panel_shown = self.mindmap_selected;
        // The panel's state is only meaningful for a tab left in the Mindmap.
        if self.view_mode == ViewMode::Mindmap {
            self.mindmap_panel_open = tab.context.mindmap_panel_open;
            // The saved heading can be gone: its id is of an earlier parse.
            self.mindmap_focus_first_child();
        }
        let nav = self.pending_tab_restore.take().and_then(|tab| tab.nav);
        self.history.arriving = None;
        // A link to a heading; without that heading the tab keeps its place.
        if let Some(line) = nav.and_then(|nav| self.nav_line(&nav)) {
            self.body_restore = None;
            return Task::done(goto_line_message(line));
        }
        let position = tab.context.position();
        if position.fraction <= 0.0 {
            // The top needs no wait for the new content's size.
            self.body_restore = None;
            return iced::widget::operation::scroll_to(
                Self::scroll_id(),
                iced::widget::scrollable::AbsoluteOffset { x: 0.0, y: 0.0 },
            );
        }
        self.body_restore = Some(position);
        if self.file.as_deref() == Some(path) {
            let max = self
                .body_viewport
                .as_ref()
                .map(|viewport| {
                    (viewport.content_bounds().height - viewport.bounds().height).max(0.0)
                })
                .unwrap_or(0.0);
            if max > 0.0 {
                self.body_restore = None;
                return match position.place {
                    Some(place) => self.go_to_place(place),
                    None => self.restore_body_position(position.fraction),
                };
            }
        }
        Task::none()
    }

    pub(super) fn restore_body_position(&self, position: f32) -> Task<Message> {
        let Some(viewport) = self.body_viewport.as_ref() else {
            return Task::none();
        };
        let max = (viewport.content_bounds().height - viewport.bounds().height).max(0.0);
        if max <= 0.0 {
            return Task::none();
        }
        iced::widget::operation::scroll_to(
            Self::scroll_id(),
            iced::widget::scrollable::AbsoluteOffset {
                x: 0.0,
                y: (crate::tabs::normalize_position(position) * max).max(0.0),
            },
        )
    }

    /// Whether tab `index` is already what the reader shows.
    fn tab_is_shown(&self, index: usize, tab: &Tab) -> bool {
        self.tabs.active == index
            && self.full_mindmap.is_none()
            && self.editor.is_none()
            && self.view_mode != ViewMode::Raw
            && self.file.as_deref() == Some(tab.path.as_path())
    }

    /// Switch to tab `index`: save the outgoing tab's position, open the
    /// tab's workspace when it is another one, then load its file and
    /// restore its position.
    /// No new tab fits: rmdv keeps at most [`crate::tabs::MAX_TABS`].
    pub(super) fn tabs_full(&self) -> bool {
        self.tabs.len() >= crate::tabs::MAX_TABS
    }

    /// Why a file that needs a new tab did not open: an existing tab is
    /// never overwritten for it.
    pub(super) fn tabs_full_toast(&mut self) -> Task<Message> {
        self.show_toast(self.tabs_full_message())
    }

    pub(super) fn tabs_full_message(&self) -> String {
        format!(
            "Close a tab first: rmdv keeps up to {} tabs",
            crate::tabs::MAX_TABS
        )
    }

    pub(super) fn activate_tab(&mut self, index: usize) -> Task<Message> {
        // The newest switch wins over one still waiting for its workspace.
        self.pending_tab_switch = None;
        let Some(tab) = self.tabs.get(index).cloned() else {
            return Task::none();
        };
        if self.tab_is_shown(index, &tab) {
            // Its document is under the vault search page: the page closes.
            self.vault_open = false;
            return Task::none();
        }
        if self.dirty_after_autosave() {
            return self.show_unsaved_edits_toast(self.unsaved_edits_open_message());
        }
        let is_scratch = is_scratch_path(&tab.path);
        if !is_scratch && !tab.path.is_file() {
            return self.show_toast(format!("File not found: {}", tab.title()));
        }
        // The tab shows in place of the vault search page, as a search hit
        // does.
        self.vault_open = false;
        let checkpoint = if index == self.tabs.active {
            Task::none()
        } else {
            self.checkpoint_active_tab()
        };
        self.sync_active_scratch();
        self.tabs.active = index;
        self.persist_tabs_now();
        if !is_scratch {
            if let Some(root) = tab.root.clone() {
                let elsewhere = self
                    .workspace
                    .as_deref()
                    .map_or(true, |current| !tab.in_workspace(current));
                if elsewhere && root.is_dir() {
                    self.invalidate_pending_tab_restore();
                    self.pending_tab_switch = Some(PendingTabSwitch {
                        index,
                        path: tab.path.clone(),
                        nav: None,
                    });
                    // The switch keeps the sidebar as it is. A plain workspace
                    // loads at once, so the file follows here; Full Mindmap
                    // loads it later and resumes the switch then.
                    let open = self.open_workspace(root, false);
                    let resume = self.resume_tab_switch();
                    return Task::batch([checkpoint, open, resume]);
                }
            }
        }
        if self.view_mode == ViewMode::Raw || self.editor.is_some() {
            self.leave_source_view();
        }
        let pending = self.begin_pending_tab_restore(index, tab);
        if is_scratch {
            let src = self
                .scratch_notes
                .get(&pending.tab.path)
                .cloned()
                .unwrap_or_default();
            if self.full_mindmap.is_some() {
                let exit = self.exit_full_mindmap(false);
                if self.full_mindmap.is_none() {
                    self.supersede_file_loads();
                    let load = self.apply_loaded_file_now(pending.tab.path, src, None, None);
                    return Task::batch([checkpoint, exit, load]);
                }
                return Task::batch([checkpoint, exit]);
            }
            self.supersede_file_loads();
            let load = self.apply_loaded_file_now(pending.tab.path, src, None, None);
            return Task::batch([checkpoint, load]);
        }
        let generation = pending.generation;
        let load = Task::perform(load_file(pending.tab.path.clone()), move |result| {
            Message::TabFileLoaded {
                generation,
                index,
                result,
            }
        });
        if self.full_mindmap.is_some() {
            let exit = self.exit_full_mindmap(false);
            if self.full_mindmap.is_none() {
                self.supersede_file_loads();
                Task::batch([checkpoint, exit, load])
            } else {
                // The exit waits for a refresh; `TabRestorePending` loads
                // the file after it.
                Task::batch([checkpoint, exit])
            }
        } else {
            self.supersede_file_loads();
            Task::batch([checkpoint, load])
        }
    }

    /// A tab's file read finished. Only the newest switch may land.
    pub(super) fn tab_file_loaded(
        &mut self,
        generation: u64,
        index: usize,
        result: Result<(PathBuf, String), String>,
    ) -> Task<Message> {
        // The tab may have moved since the load began (a tab above it
        // closed); the pending restore carries its index now.
        let _ = index;
        let index = self
            .pending_tab_restore
            .as_ref()
            .map(|pending| pending.index);
        let current = self.pending_tab_restore.as_ref().is_some_and(|pending| {
            pending.generation == generation && self.tab_restore_is_current(pending)
        });
        if !current {
            // The newest switch whose tab moved (a tab above it closed):
            // nothing waits for it any more.
            if self
                .pending_tab_restore
                .as_ref()
                .is_some_and(|pending| pending.generation == generation)
            {
                self.invalidate_pending_tab_restore();
                self.realign_active_tab();
            }
            return Task::none();
        }
        match result {
            Ok((path, source)) => {
                let expected =
                    index.and_then(|index| self.tabs.get(index).map(|tab| tab.path.clone()));
                if expected.as_ref() != Some(&path) {
                    self.invalidate_pending_tab_restore();
                    return Task::none();
                }
                if self.dirty_after_autosave() {
                    self.invalidate_pending_tab_restore();
                    return self.show_unsaved_edits_toast(self.unsaved_edits_open_message());
                }
                self.update(Message::FileLoaded(Ok((path, source))))
            }
            Err(error) => {
                self.invalidate_pending_tab_restore();
                self.realign_active_tab();
                self.error = Some(error);
                Task::none()
            }
        }
    }

    /// A switch that did not land: the active tab goes back to the tab of
    /// the open document, so a later reload cannot overwrite another tab.
    fn realign_active_tab(&mut self) {
        let Some(file) = self.file.clone() else {
            return;
        };
        if let Some(index) = self.tabs.position_of(&file) {
            if index != self.tabs.active {
                self.tabs.active = index;
                self.persist_tabs_now();
            }
        }
    }

    /// After a Full Mindmap exit that had to wait: load the pending tab.
    pub(super) fn apply_pending_tab_restore(&mut self) -> Task<Message> {
        let Some(pending) = self.pending_tab_restore.clone() else {
            return Task::none();
        };
        if !self.tab_restore_is_current(&pending) || self.full_mindmap.is_some() {
            self.invalidate_pending_tab_restore();
            return Task::none();
        }
        let path = pending.tab.path.clone();
        if self.file.as_ref() == Some(&path) {
            return self.apply_tab_restore_after_file(&path, pending.tab);
        }
        if is_scratch_path(&path) {
            let src = self.scratch_notes.get(&path).cloned().unwrap_or_default();
            return self.apply_loaded_file_now(path, src, None, None);
        }
        let (generation, index) = (pending.generation, pending.index);
        Task::perform(load_file(path), move |result| Message::TabFileLoaded {
            generation,
            index,
            result,
        })
    }

    /// After every update: a tab waiting for its workspace activates once
    /// that workspace is open. It is dropped when another workspace opened
    /// instead or the tab changed meanwhile; it keeps waiting while Full
    /// Mindmap still indexes its workspace.
    pub(super) fn resume_tab_switch(&mut self) -> Task<Message> {
        let Some(pending) = self.pending_tab_switch.as_ref() else {
            return Task::none();
        };
        let Some(tab) = self.tabs.get(pending.index) else {
            self.pending_tab_switch = None;
            return Task::none();
        };
        if tab.path != pending.path {
            self.pending_tab_switch = None;
            return Task::none();
        }
        let arrived = self
            .workspace
            .as_deref()
            .is_some_and(|current| tab.in_workspace(current));
        if !arrived {
            let loading = self
                .full_mindmap
                .as_ref()
                .and_then(|full| full.pending_workspace_load.as_ref())
                .is_some_and(|load| tab.in_workspace(&load.path));
            if !loading {
                self.pending_tab_switch = None;
                self.realign_active_tab();
            }
            return Task::none();
        }
        let Some(pending) = self.pending_tab_switch.take() else {
            return Task::none();
        };
        let switch = self.activate_tab(pending.index);
        if let Some(nav) = pending.nav {
            self.go_there_in_tab(&pending.path, nav);
        }
        switch
    }

    /// The switch just begun to the tab of `path` goes to `nav` once the file
    /// is there. A blocked switch has nothing waiting, so nothing moves.
    pub(super) fn go_there_in_tab(&mut self, path: &Path, nav: PendingNav) {
        if let Some(switch) = self.pending_tab_switch.as_mut() {
            if switch.path == path {
                switch.nav = Some(nav);
            }
        } else if let Some(restore) = self.pending_tab_restore.as_mut() {
            if restore.tab.path == path {
                restore.nav = Some(nav);
            }
        }
    }

    /// A file opened from the tree or ⌘P: open `path` in a new tab after the
    /// active one. A file that already has a tab switches to that tab instead.
    pub(super) fn open_in_new_tab(&mut self, path: PathBuf) -> Task<Message> {
        let canonical = canonicalize_existing_path(path.clone());
        if let Some(index) = self.tabs.position_of(&canonical) {
            if self.full_mindmap.is_some() && canonical.is_file() && !self.dirty_after_autosave() {
                self.aim_tab_at_mindmap(index);
            }
            return self.activate_tab(index);
        }
        if self.tabs_full() {
            return self.tabs_full_toast();
        }
        if let Some(blocked) = self.block_file_open_if_dirty(&path) {
            return blocked;
        }
        // No tab yet: the first file makes the first tab anyway.
        if !self.tabs.is_empty() {
            self.pending_new_tab = Some(path.clone());
        }
        if self.full_mindmap.is_some() {
            // Full Mindmap closes and the file shows in its new tab.
            return self.begin_full_mindmap_open(path);
        }
        self.load_file_unless_dirty(path)
    }

    /// A file opened from the Mindmap's folder level shows its headings,
    /// also when it has a tab that was left in the reader.
    fn aim_tab_at_mindmap(&mut self, index: usize) {
        let panel_open = self.mindmap_panel_open;
        if let Some(tab) = self.tabs.tabs.get_mut(index) {
            tab.context.mode = TabMode::DocumentMindmap;
            tab.context.mindmap_panel_open = panel_open;
            self.reader_keys = true;
        }
    }

    /// Close tab `index`. Closing the active tab shows the tab that takes
    /// its place; closing the last real tab leaves the reader as it is, while
    /// closing the last scratch tab returns to the welcome screen.
    pub(super) fn close_tab(&mut self, index: usize) -> Task<Message> {
        // A press on a row ends with any close; its index may be stale.
        self.tab_press = None;
        if index >= self.tabs.len() {
            return Task::none();
        }
        let closing_active = index == self.tabs.active;
        let closing_scratch = self
            .tabs
            .get(index)
            .is_some_and(|tab| is_scratch_path(&tab.path));
        if closing_active && !closing_scratch && self.dirty_after_autosave() {
            return self.show_unsaved_edits_toast(self.unsaved_edits_open_message());
        }
        if closing_active && closing_scratch {
            self.sync_active_scratch();
        }
        // Waiting switches follow their tab; one for the closed tab ends.
        if let Some(pending) = self.pending_tab_switch.as_mut() {
            if pending.index == index {
                self.pending_tab_switch = None;
            } else if pending.index > index {
                pending.index -= 1;
            }
        }
        let restore_ends = self
            .pending_tab_restore
            .as_ref()
            .is_some_and(|pending| closing_active || pending.index == index);
        if restore_ends {
            self.invalidate_pending_tab_restore();
        } else if let Some(pending) = self.pending_tab_restore.as_mut() {
            if pending.index > index {
                pending.index -= 1;
            }
        }
        if let Some(tab) = self.tabs.close(index) {
            self.remember_closed_tab(index, tab);
        }
        self.persist_tabs_now();
        if !closing_active {
            return Task::none();
        }
        if self.tabs.is_empty() {
            if closing_scratch {
                self.close_document();
            }
            return Task::none();
        }
        self.activate_tab(self.tabs.active)
    }

    /// ⌘W: close the active tab. With one tab or none, close the window,
    /// as a browser does; that last tab is kept for the next launch.
    pub(super) fn close_active_tab(&mut self) -> Task<Message> {
        if self.tabs.len() > 1 {
            return self.close_tab(self.tabs.active);
        }
        self.close_window_from_keys()
    }

    pub(super) fn close_window_from_keys(&mut self) -> Task<Message> {
        if self.dirty_after_autosave() {
            return self.show_unsaved_edits_toast(self.unsaved_edits_open_message());
        }
        self.close_window_now(None)
    }

    /// ⌘⌥↑ / ⌘⌥↓: the active tab moves one place, stopping at either end.
    pub(super) fn move_active_tab(&mut self, delta: i8) -> Task<Message> {
        let from = self.tabs.active;
        let Some(to) = from.checked_add_signed(isize::from(delta)) else {
            return Task::none();
        };
        if self.move_tab(from, to) {
            self.persist_tabs_now();
        }
        Task::none()
    }

    /// Move a tab and keep the rest of the tab state pointing at the same
    /// tabs: a pending switch or restore follows its tab.
    fn move_tab(&mut self, from: usize, to: usize) -> bool {
        if !self.tabs.move_tab(from, to) {
            return false;
        }
        let follow = |index: &mut usize| {
            *index = if *index == from {
                to
            } else if from < *index && *index <= to {
                *index - 1
            } else if to <= *index && *index < from {
                *index + 1
            } else {
                *index
            };
        };
        if let Some(pending) = self.pending_tab_switch.as_mut() {
            follow(&mut pending.index);
        }
        if let Some(pending) = self.pending_tab_restore.as_mut() {
            follow(&mut pending.index);
        }
        true
    }

    pub(super) fn tab_pressed(&mut self, index: usize) -> Task<Message> {
        if index < self.tabs.len() {
            self.tab_press = Some(TabPress {
                index,
                moved: false,
            });
            self.tab_hovered = Some(index);
        }
        Task::none()
    }

    /// The pointer entered a tab row. During a press, the pressed tab
    /// moves to that row, so the list reorders under the pointer.
    pub(super) fn tab_entered(&mut self, index: usize) -> Task<Message> {
        self.tab_hovered = Some(index);
        let Some(press) = self.tab_press else {
            return Task::none();
        };
        if press.index != index && self.move_tab(press.index, index) {
            self.tab_press = Some(TabPress { index, moved: true });
        }
        Task::none()
    }

    /// The press ends. Without a drag, a release over the pressed row
    /// shows its tab, as a click does; after a drag, the new order is kept.
    pub(super) fn tab_released(&mut self) -> Task<Message> {
        let Some(press) = self.tab_press.take() else {
            return Task::none();
        };
        if press.moved {
            self.persist_tabs_now();
            return Task::none();
        }
        if self.tab_hovered == Some(press.index) {
            return self.activate_tab(press.index);
        }
        Task::none()
    }

    pub(super) fn cycle_tab(&mut self, delta: i8) -> Task<Message> {
        match self.tabs.cycled(isize::from(delta)) {
            Some(index) => self.activate_tab(index),
            None => Task::none(),
        }
    }

    /// Launch: the saved tabs come back. With no file or folder to open,
    /// the active tab's workspace and file open with its saved position.
    /// A file given on the command line opens in a new tab (or its own
    /// tab); a folder opens with the active tab's file beside it.
    pub(super) fn restore_tabs_on_launch(&mut self, initial: Option<PathBuf>) -> Task<Message> {
        self.tabs = self.prefs.tabs.clone().normalized();
        match initial {
            Some(path) if path.is_dir() => {
                let open = Task::done(Message::OpenWorkspace(path));
                open.chain(self.load_active_tab_file())
            }
            Some(path) => {
                let canonical = canonicalize_existing_path(path.clone());
                if let Some(index) = self.tabs.position_of(&canonical) {
                    self.tabs.active = index;
                    return self.activate_tab(index);
                }
                if !self.tabs.is_empty() {
                    // No room: the saved tabs come back as they were, and
                    // the file does not take the place of one of them.
                    if self.tabs_full() {
                        let toast = self.tabs_full_toast();
                        return Task::batch([toast, self.restore_tabs_on_launch(None)]);
                    }
                    // `show_file_in_tab` inserts it after the active tab.
                    self.pending_new_tab = Some(path.clone());
                    self.sidebar_open = true;
                }
                self.begin_generic_file_load(path)
            }
            None => {
                if self.tabs.is_empty() {
                    return Task::none();
                }
                // The restored tabs show in the left panel.
                self.sidebar_open = true;
                // The last file may be gone: the nearest tab whose file is
                // still there shows instead, so the other tabs show too.
                // A file that brought the last launch down stays closed.
                let culprit = self.take_launch_culprit();
                let active = self.tabs.active;
                let order = (active..self.tabs.len()).chain((0..active).rev());
                let shown = order.clone().find(|&index| {
                    self.tabs.get(index).is_some_and(|tab| {
                        (tab.path.is_file() || self.scratch_notes.contains_key(&tab.path))
                            && Some(&tab.path) != culprit.as_ref()
                    })
                });
                let notice = match &culprit {
                    Some(path) => self.show_error_toast(format!(
                        "rmdv closed while reopening “{}”, so it was left closed",
                        conflict::shown_name(path)
                    )),
                    None => Task::none(),
                };
                let open = match shown {
                    Some(index) => self.reopen_tab_guarded(index),
                    None => {
                        // No file is left: open a tab's folder, if one is.
                        let root = order
                            .filter_map(|index| self.tabs.get(index)?.root.clone())
                            .find(|root| root.is_dir());
                        match root {
                            Some(root) => self.open_workspace(root, true),
                            None => Task::none(),
                        }
                    }
                };
                Task::batch([open, notice])
            }
        }
    }

    /// The active tab's file with its saved position, in the open workspace.
    fn load_active_tab_file(&mut self) -> Task<Message> {
        let Some(tab) = self.tabs.active_tab().cloned() else {
            return Task::none();
        };
        let index = self.tabs.active;
        if is_scratch_path(&tab.path) {
            let src = self
                .scratch_notes
                .get(&tab.path)
                .cloned()
                .unwrap_or_default();
            let _ = self.begin_pending_tab_restore(index, tab.clone());
            return self.apply_loaded_file_now(tab.path, src, None, None);
        }
        if !tab.path.is_file() {
            return Task::none();
        }
        let pending = self.begin_pending_tab_restore(index, tab);
        let generation = pending.generation;
        Task::perform(load_file(pending.tab.path), move |result| {
            Message::TabFileLoaded {
                generation,
                index,
                result,
            }
        })
    }
}
