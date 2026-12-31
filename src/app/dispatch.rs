//! The App::update message dispatcher.

use super::*;

impl App {
    pub fn update(&mut self, msg: Message) -> Task<Message> {
        self.updates = self.updates.wrapping_add(1);
        if self.updates.is_multiple_of(SHAPED_RUNS_TRIM_EVERY) {
            crate::fonts::trim_shaped_runs();
        }
        let before = (self.workspace_epoch, self.expanded.len());
        if self.settings_open && msg.leaves_settings() {
            self.settings_open = false;
        }
        // Only while a link pill shows: the snapshot clones the path.
        let link_page = self.hovered_link.is_some().then(|| self.link_page());
        // Only while a context menu is open.
        let menu_scope = self.context_menu.is_some().then(|| self.menu_scope());
        let outline_was_shown = self.outline_shown();
        let tabs_before = (self.tabs.active, self.tabs.len(), self.tab_list_shown());
        let menu_inert = msg.leaves_menu_unchanged();
        let folder_unread = self.folder_unread();
        let mut task = self.dispatch_message(msg);
        if folder_unread && !self.folder_unread() {
            task = Task::batch([task, self.folder_read()]);
        }
        self.rich_after_update();
        // A menu closes when what is under it changes: an overlay, a view,
        // a modal, the sidebar.
        if menu_scope.is_some_and(|scope| scope != self.menu_scope()) {
            self.context_menu = None;
            self.rich_clear_pending_menu();
        }
        // An inline rename ends with the file tree that shows it; a tree
        // shown again has the keys again.
        if !self.file_tree_shown() {
            self.tree_rename = None;
        }
        if !self.sidebar_open {
            self.reader_keys = false;
        }
        // A confirmation card owns the keyboard; its Esc and Enter must not
        // reach a rename field still focused underneath.
        if self.close_confirm.is_some() {
            self.tree_rename = None;
        }
        // Every way out of the viewer (Esc, a click beside the image, an
        // open from Finder or the CLI, the source view) frees what it holds: the sharper
        // raster alone can be 64 MB.
        if self.overlay != Overlay::ImageZoom {
            self.drop_image_zoom();
        }
        // Any dismissal or switch away from the live theme picker reverts an
        // uncommitted preview back to the theme active when it opened.
        if self.overlay != Overlay::ThemePicker && self.theme_preview_origin.is_some() {
            task = Task::batch([task, self.revert_theme_preview()]);
        }
        // Every way off the search page stops its search and frees the texts.
        if !self.vault_open && !self.vault_corpus.is_idle() {
            self.vault_corpus.begin(u64::MAX);
            self.vault_corpus = Default::default();
            // What the stopped search still sends is not a result.
            self.vault_seq += 1;
            if matches!(self.pending_ipc_search, Some((_, _, Some(_)))) {
                self.cancel_pending_ipc_search();
            }
        }
        if link_page.is_some_and(|page| page != self.link_page()) {
            self.hovered_link = None;
        }
        // ⌘Q reads this from AppKit, outside the update loop.
        crate::macos_quit::set_unsaved(self.dirty);
        if let Some(draft) = self.sync_draft() {
            task = Task::batch([task, draft]);
        }
        if let Some(changes) = self.changes_after_update() {
            task = Task::batch([task, changes]);
        }
        // The two-finger swipe bridge reads its state from AppKit too.
        crate::native_swipe::set_armed(self.swipe_directions());
        self.sync_toolbar_band();
        self.sync_sidebar_peek();
        // So does the menu bar, after the state above settled. It is pushed
        // only when it changed; pointer and scroll reports cannot change it
        // and skip the computation.
        if !menu_inert || !self.menu_pushed.synced() {
            self.sync_native_menu();
        }
        if let Some(scroll) = self.sync_outline_shown(outline_was_shown) {
            task = Task::batch([task, scroll]);
        }
        // The scrollbar strip goes with the document view; a strip removed
        // under the pointer reports no exit.
        if !self.reader_shows_document() {
            self.reader_scroller
                .set_hovered(false, std::time::Instant::now());
        }
        // A folder click's double-click ends with the picker (Esc, an open,
        // another overlay). `Closed` stays for the one press it swallows.
        if self.overlay != Overlay::FolderPicker
            && matches!(self.picker_click, PickerClick::Descended(_))
        {
            self.picker_click = PickerClick::Idle;
        }
        if let Some(glass) = self.sync_glass() {
            task = Task::batch([task, glass]);
        }
        if let Some(titlebar) = self.sync_titlebar() {
            task = Task::batch([task, titlebar]);
        }
        if let Some(edited) = self.sync_document_edited() {
            task = Task::batch([task, edited]);
        }
        // The document mind map's panel shows a slice the reader band may
        // not cover; whatever changed what it shows, its diagrams render
        // (MDV-034).
        let panel = self.diagram_panel_target();
        if panel.is_some() && panel != self.diagram_panel_primed {
            self.diagram_panel_primed = panel;
            task = Task::batch([task, self.prime_diagram_cache()]);
        } else if panel.is_none() {
            self.diagram_panel_primed = None;
        }
        // A tab from another workspace activates once that workspace is
        // open (#90).
        if self.pending_tab_switch.is_some() {
            task = Task::batch([task, self.resume_tab_switch()]);
        }
        // However a tab became active (⌘⇧[ ⌘⇧], ⌘1–9, a new tab, a
        // close), or the tab list came into view (⌘\, ⌘B, the left-edge
        // peek), the list scrolls to show the active row.
        let shown = self.tab_list_shown();
        if shown != tabs_before.2 {
            // A list built again starts at the top; the old offset is gone.
            self.tab_list_viewport = None;
        }
        if shown && (self.tabs.active, self.tabs.len(), shown) != tabs_before {
            task = Task::batch([task, self.scroll_tab_list_to_active()]);
        }
        if (self.workspace_epoch, self.expanded.len()) == before {
            return task;
        }
        Task::batch([task, self.load_incomplete_expanded_folders()])
    }

    /// Search the folder for the query as it stands; `debounce` waits for a
    /// pause in typing first. The results on the page stay until the new ones
    /// arrive.
    pub(super) fn start_vault_search(&mut self, debounce: bool) -> Task<Message> {
        // An `rmdv search` waits for the first run after it; a later run
        // supersedes the one it was waiting for.
        if matches!(self.pending_ipc_search, Some((_, _, Some(_)))) {
            self.cancel_pending_ipc_search();
        }
        self.vault_seq += 1;
        if self.folder_unread() {
            // No files to search yet; `folder_read` starts it again.
            self.vault_waits = true;
            self.vault_corpus.begin(self.vault_seq);
            return Task::none();
        }
        if let Some((_, _, bound @ None)) = &mut self.pending_ipc_search {
            *bound = Some(self.vault_seq);
        }
        self.vault_corpus.begin(self.vault_seq);
        if self.vault_query.is_empty() && self.pending_ipc_search.is_none() {
            self.clear_vault_results();
            return Task::none();
        }
        Task::perform(
            crate::vault_search::run(crate::vault_search::Request {
                corpus: self.vault_corpus.clone(),
                files: self.workspace_files.clone(),
                root: self.workspace.clone(),
                query: self.vault_query.clone(),
                seq: self.vault_seq,
                debounce,
            }),
            Message::VaultSearchDone,
        )
    }

    /// Take the results off the search page. Folded files stay folded.
    fn clear_vault_results(&mut self) {
        self.vault_searched_query = None;
        self.vault_results.clear();
        self.vault_file_count = 0;
        self.vault_match_count = 0;
        self.vault_truncated = false;
        self.vault_corrected = None;
        self.vault_cursor = 0;
        self.vault_expanded.clear();
        self.vault_viewport = None;
    }

    /// Open a vault hit's file at its line and leave the vault page.
    fn open_vault_hit(&mut self, path: PathBuf, line: u32) -> Task<Message> {
        if let Some(blocked) = self.block_file_open_if_dirty(&path) {
            return blocked;
        }
        self.vault_open = false;
        self.pending_nav = Some(PendingNav {
            line: Some(line),
            ..Default::default()
        });
        Task::done(Message::Open(path))
    }

    /// Forget the viewer's image and rasters.
    fn drop_image_zoom(&mut self) {
        self.zoom_url = None;
        self.zoom_diagram = None;
        self.image_zoom_raster = None;
    }

    fn dispatch_message(&mut self, msg: Message) -> Task<Message> {
        // The source editor can keep focus under the replace confirmation
        // or a context menu; its Enter must not type into the buffer. The
        // menu's items run after it closes.
        if (self.close_confirm.is_some() || self.context_menu.is_some())
            && matches!(msg, Message::EditorAction(_))
        {
            return Task::none();
        }
        // So can the finder's, the vault page's, and the find bar's query
        // fields, and a rename field: while a context menu is open, typing
        // and Enter belong to the menu. The menu layer stops the keys; this
        // drops what a field would still send.
        if self.context_menu.is_some()
            && matches!(
                msg,
                Message::OverlayQueryChanged(_)
                    | Message::OverlayQueryClear
                    | Message::OverlayConfirm
                    | Message::VaultQueryChanged(_)
                    | Message::VaultQueryClear
                    | Message::VaultEnter
                    | Message::QueryChanged(_)
                    | Message::TreeRenameInput(_)
                    | Message::TreeRenameCommit
            )
        {
            return Task::none();
        }
        if let Some(task) = self.context_menu_message(&msg) {
            return task;
        }
        if let Some(task) = self.rich_dispatch(&msg) {
            return task;
        }
        match msg {
            Message::Open(p) => self.load_file_unless_dirty(p),
            Message::NewFile => self.create_scratch_tab(),
            Message::SaveScratchPicked(scratch_path, Some(target)) => {
                self.save_scratch_to_disk(scratch_path, target)
            }
            Message::SaveScratchPicked(_, None) => Task::none(),
            Message::Refresh => self.refresh_status(),
            Message::DismissError => {
                self.error = None;
                self.error_path = None;
                Task::none()
            }
            Message::RevealPath(path) => match crate::platform::reveal(&reveal_target(&path)) {
                Ok(()) => self.show_toast(crate::platform::REVEALED.into()),
                Err(error) => self.show_error_toast(error),
            },
            Message::RevealFileInFinder => {
                let Some(path) = self.focused_file_path() else {
                    return self.show_toast("No file open".into());
                };
                if is_scratch_path(&path) {
                    return self.show_toast("Save the file first".into());
                }
                match crate::platform::reveal(&path) {
                    Ok(()) => self.show_toast(crate::platform::REVEALED.into()),
                    Err(error) => self.show_error_toast(error),
                }
            }
            Message::ExportHtml => {
                let Some(path) = self.file.clone() else {
                    return self.show_toast("No file open".into());
                };
                if is_scratch_path(&path) {
                    return self.show_toast("Save the file first".into());
                }
                if !matches!(
                    document_kind(Some(path.as_path())),
                    crate::prepare::Kind::Markdown | crate::prepare::Kind::Tex
                ) {
                    return self.show_toast("Only Markdown documents export to HTML".into());
                }
                // The source view holds the newest text in its editor.
                self.sync_editor_to_source();
                let src = self.source.clone();
                let style = crate::export_html::ExportStyle {
                    palette: self.palette,
                    typography: self.typography,
                    max_width: self.reading_max_width(),
                };
                let offline = crate::net::is_offline();
                let toast = self.show_toast("Exporting HTML…".into());
                let work = Task::perform(
                    async move {
                        tokio::task::spawn_blocking(move || {
                            crate::export_html::export_document(&path, &src, style, offline)
                        })
                        .await
                        .map_err(|e| e.to_string())?
                    },
                    Message::ExportHtmlDone,
                );
                Task::batch([toast, work])
            }
            Message::ExportPdf if self.is_scratch_open() => {
                self.show_toast("Save the file first".into())
            }
            Message::ExportPdf => self.export_pdf(),
            Message::PrintDocument => self.print_document(),
            Message::PrintDone(result) => self.print_done(result),
            Message::ExportHtmlDone(result) => match result {
                Ok(path) => {
                    let name = path
                        .file_name()
                        .map(|n| n.to_string_lossy().into_owned())
                        .unwrap_or_default();
                    self.show_toast_with_action(
                        format!("Exported {name}"),
                        Some(ToastAction {
                            label: "Open".to_string(),
                            message: Message::OpenWithDefaultApp(path),
                        }),
                    )
                }
                Err(error) => self.show_error_toast(format!("Export failed: {error}")),
            },
            Message::OpenFileInDefaultApp => {
                let Some(path) = self.file.as_ref() else {
                    return self.show_toast("No file open".into());
                };
                if is_scratch_path(path) {
                    return self.show_toast("Save the file first".into());
                }
                self.open_externally(path.to_string_lossy().into_owned(), false);
                Task::none()
            }
            Message::OpenWithDefaultApp(path) => {
                if let Err(error) = open::that_detached(&path) {
                    return self
                        .show_error_toast(format!("couldn't open {}: {error}", path.display()));
                }
                Task::none()
            }
            Message::ToggleOffline => {
                if crate::net::is_offline() {
                    crate::net::set_online();
                    // Remote images blocked in any document load again; the
                    // open one's now, others' when they are shown.
                    self.image_cache.forget_failures(is_remote_url);
                    let fetches = self.prime_document_images();
                    let toast =
                        self.show_toast("Offline mode off: remote images load again".into());
                    Task::batch(fetches.into_iter().chain([toast]))
                } else {
                    crate::net::set_offline();
                    self.show_toast(
                        "Offline mode on: rmdv won't connect to the network until you turn it off"
                            .into(),
                    )
                }
            }
            Message::CopyFilePath => {
                let Some(path) = self.focused_file_path() else {
                    return self.show_toast("No file open".into());
                };
                if is_scratch_path(&path) {
                    return self.show_toast("Save the file first".into());
                }
                let Some(expected) = path.to_str().map(str::to_owned) else {
                    return self.show_error_toast("File path cannot be copied as text".into());
                };
                self.pending_clipboard_copy = Some(expected.clone());
                let toast = self.show_toast("Copying file path…".into());
                let verify_expected = expected.clone();
                let verify = Task::perform(
                    async {
                        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
                    },
                    move |_| Message::CheckClipboardCopy(verify_expected),
                );
                Task::batch([
                    iced::clipboard::write::<Message>(expected.clone()),
                    verify,
                    toast,
                ])
            }
            Message::CheckClipboardCopy(expected) => {
                if self.pending_clipboard_copy.as_deref() != Some(expected.as_str()) {
                    return Task::none();
                }
                iced::clipboard::read().map(move |actual| Message::ClipboardCopyChecked {
                    expected: expected.clone(),
                    actual,
                })
            }
            Message::ClipboardCopyChecked { expected, actual } => {
                if self.pending_clipboard_copy.as_deref() != Some(expected.as_str()) {
                    return Task::none();
                }
                self.pending_clipboard_copy = None;
                if actual.as_deref() == Some(expected.as_str()) {
                    self.show_toast("File path copied".into())
                } else {
                    self.show_error_toast("Couldn't copy file path".into())
                }
            }
            Message::OpenFileFinderPath(p) => {
                self.overlay = Overlay::None;
                // AppKit forwards argv paths as open-file events, so a bare
                // directory launch arrives here too; it is a workspace.
                if p.is_dir() {
                    // The launch argument was already opened by `App::new`;
                    // reopening would rescan and collapse the tree.
                    if self.workspace.as_ref() == Some(&canonicalize_existing_path(p.clone())) {
                        return Task::none();
                    }
                    return self.update(Message::OpenWorkspace(p));
                }
                self.open_in_new_tab(p)
            }
            Message::OpenExternalPath(p) => {
                if p.is_dir() || self.tabs.is_empty() {
                    return self.update(Message::OpenFileFinderPath(p));
                }
                self.overlay = Overlay::None;
                self.open_in_new_tab(p)
            }
            Message::OpenWorkspace(p) => self.open_workspace(p, true),
            Message::OpenFolderPicker => {
                self.open_overlay(Overlay::FolderPicker);
                Task::none()
            }
            Message::OpenFileFinder => {
                if self.workspace.is_some() {
                    self.open_overlay(Overlay::FileFinder);
                } else {
                    self.open_overlay(Overlay::FolderPicker);
                }
                iced::widget::operation::focus(Self::overlay_input_id())
            }
            Message::OpenCommandPalette => {
                self.rich_capture_palette_markdown();
                self.open_overlay(Overlay::Command);
                iced::widget::operation::focus(Self::overlay_input_id())
            }
            Message::OpenThemePicker => self.open_theme_picker(),
            Message::ToggleThemePicker => self.toggle_theme_picker(),
            Message::OpenVaultSearch => {
                if self.workspace.is_none() {
                    // No folder open: pick one first.
                    self.open_overlay(Overlay::FolderPicker);
                    return iced::widget::operation::focus(Self::overlay_input_id());
                }
                self.vault_open = true;
                self.vault_query.clear();
                self.clear_vault_results();
                self.vault_collapsed.clear();
                self.list_pointer = ListPointer::default();
                // Bump seq so any in-flight `run` from a prior open is dropped
                // by the `VaultSearchDone` seq guard instead of repopulating
                // the freshly-blank page. An `rmdv search` waiting on that
                // run will never get it, so answer it now.
                if matches!(self.pending_ipc_search, Some((_, _, Some(_)))) {
                    self.cancel_pending_ipc_search();
                }
                self.vault_seq += 1;
                iced::widget::operation::focus(Self::vault_input_id())
            }
            Message::VaultQueryChanged(q) => {
                self.vault_query = q;
                // `rmdv search` sets the query and then runs it itself.
                if matches!(self.pending_ipc_search, Some((_, _, None))) {
                    return Task::none();
                }
                self.start_vault_search(true)
            }
            Message::VaultEnter => {
                if self.vault_searched_query.as_deref() == Some(self.vault_query.as_str()) {
                    Task::done(Message::VaultOpenSelected)
                } else {
                    Task::done(Message::VaultRunSearch)
                }
            }
            Message::VaultRunSearch => self.start_vault_search(false),
            Message::VaultSearchDone(r) => {
                // Drop stale results whose query was superseded mid-scan.
                if r.seq == self.vault_seq {
                    let (matches, files, truncated) = (r.matches, r.files, r.truncated);
                    self.clear_vault_results();
                    // Every edit of the query takes a new seq, so these are
                    // the results for the query as it stands.
                    self.vault_searched_query = Some(self.vault_query.clone());
                    self.vault_results = r.hits;
                    self.vault_file_count = files;
                    self.vault_match_count = matches;
                    self.vault_truncated = truncated;
                    self.vault_corrected = r.corrected;
                    if let Some((id, tx, _)) = self
                        .pending_ipc_search
                        .take_if(|(_, _, seq)| *seq == Some(r.seq))
                    {
                        Self::reply(
                            &tx,
                            crate::ipc::Response::ok_with(
                                id,
                                serde_json::json!({
                                    "matches": matches,
                                    "files": files,
                                    "truncated": truncated,
                                    "corrected": self.vault_corrected,
                                }),
                            ),
                        );
                    }
                    self.list_pointer.settle();
                    // New result set: scroll the list back to the top.
                    return iced::widget::operation::scroll_to(
                        Self::vault_scroll_id(),
                        iced::widget::scrollable::AbsoluteOffset { x: 0.0, y: 0.0 },
                    );
                }
                Task::none()
            }
            Message::VaultMove(d) => {
                let visible = self.vault_visible_matches();
                if visible.is_empty() {
                    return Task::none();
                }
                let next = (self.vault_cursor as isize + d).clamp(0, visible.len() as isize - 1);
                self.vault_cursor = next as usize;
                self.list_pointer.settle();
                self.scroll_vault_to_cursor()
            }
            Message::VaultHover(index) => {
                if self.list_pointer.take_motion() {
                    let visible = self.vault_visible_matches().len();
                    if index < visible {
                        self.vault_cursor = index;
                    }
                }
                Task::none()
            }
            Message::ListPointerMoved(at) => {
                self.list_pointer.moved(at);
                Task::none()
            }
            Message::VaultToggleFile(path) => {
                // Remember which hit the cursor pointed at so it tracks that
                // match across the visible-list shift (collapsing a group above
                // the cursor otherwise silently re-targets it).
                let anchor = self.vault_visible_matches().get(self.vault_cursor).copied();
                if !self.vault_collapsed.remove(&path) {
                    self.vault_collapsed.insert(path);
                }
                let visible = self.vault_visible_matches();
                self.vault_cursor = anchor
                    .and_then(|hi| visible.iter().position(|&v| v == hi))
                    .unwrap_or_else(|| {
                        // Anchored hit is now hidden: clamp to the last visible.
                        self.vault_cursor.min(visible.len().saturating_sub(1))
                    });
                // Rows shift under the pointer; that is not motion.
                self.list_pointer.settle();
                Task::none()
            }
            Message::VaultToggleMore(path) => {
                let at = self.vault_visible_matches().get(self.vault_cursor).copied();
                if !self.vault_expanded.remove(&path) {
                    self.vault_expanded.insert(path);
                }
                // Stay on the same hit; one that went back behind "more"
                // leaves the cursor on the hit above it.
                let visible = self.vault_visible_matches();
                self.vault_cursor = at.map_or(0, |at| {
                    visible.partition_point(|&hit| hit <= at).saturating_sub(1)
                });
                self.list_pointer.settle();
                self.scroll_vault_to_cursor()
            }
            Message::VaultToggleMoreSelected => {
                let selected = self.vault_visible_matches().get(self.vault_cursor).copied();
                match selected.map(|hit| self.vault_results[hit].path.clone()) {
                    Some(path)
                        if self
                            .vault_results
                            .iter()
                            .any(|hit| hit.more && hit.path == path) =>
                    {
                        self.update(Message::VaultToggleMore(path))
                    }
                    _ => Task::none(),
                }
            }
            Message::VaultOpenSelected => {
                // Resolve the cursor to a hit index and share VaultOpenHit's path.
                match self.vault_visible_matches().get(self.vault_cursor).copied() {
                    Some(hi) => Task::done(Message::VaultOpenHit(hi)),
                    None => Task::none(),
                }
            }
            Message::VaultOpenHit(idx) => match self.vault_results.get(idx) {
                Some(hit) => {
                    let (path, line) = (hit.path.clone(), hit.line);
                    self.open_vault_hit(path, line)
                }
                None => Task::none(),
            },
            Message::VaultOpenHitAt { path, line } => {
                if !self.vault_open {
                    return Task::none();
                }
                self.open_vault_hit(path, line)
            }
            Message::OpenSettings => self.open_settings(),
            Message::CloseSettings => {
                self.settings_open = false;
                Task::none()
            }
            Message::ToggleSettings => {
                if self.settings_open {
                    self.settings_open = false;
                    Task::none()
                } else {
                    self.open_settings()
                }
            }
            Message::SettingsMove(delta) => self.settings_move(delta),
            Message::SettingsCursor(index) => {
                self.settings_cursor = index.min(SettingsRow::visible().len() - 1);
                Task::none()
            }
            Message::SettingsActivate => self.settings_activate(),
            Message::SettingsStep(dir) => self.settings_step(dir),
            Message::SettingsScrollTo(y) => iced::widget::operation::scroll_to(
                Self::settings_scroll_id(),
                iced::widget::scrollable::AbsoluteOffset { x: 0.0, y },
            ),
            Message::SetGlass(glass) => self.set_glass(glass),
            Message::SetGlassOpacity(opacity) => self.set_glass_opacity(opacity),
            Message::RestartApp => self.restart_app(),
            Message::RevealPrefsFile => self.reveal_prefs_file(),
            Message::VaultClose => {
                self.vault_open = false;
                Task::none()
            }
            Message::VaultScrollTo(y) => iced::widget::operation::scroll_to(
                Self::vault_scroll_id(),
                iced::widget::scrollable::AbsoluteOffset { x: 0.0, y },
            ),
            Message::ToggleShortcuts => {
                if self.overlay == Overlay::Shortcuts {
                    self.overlay = Overlay::None;
                } else {
                    self.open_overlay(Overlay::Shortcuts);
                }
                Task::none()
            }
            Message::ShortcutSheetRun(action) => {
                // As a palette pick: close the sheet, then run the action.
                if self.overlay == Overlay::Shortcuts {
                    self.overlay = Overlay::None;
                }
                Task::done(*action)
            }
            Message::FooterCycleStat => {
                self.prefs.footer_stat = self.prefs.footer_stat.next();
                self.save_prefs();
                Task::none()
            }
            Message::OverlayQueryClear => {
                let to_top = self.update(Message::OverlayQueryChanged(String::new()));
                Task::batch([
                    to_top,
                    iced::widget::operation::focus(Self::overlay_input_id()),
                ])
            }
            Message::VaultQueryClear => {
                let _ = self.update(Message::VaultQueryChanged(String::new()));
                iced::widget::operation::focus(Self::vault_input_id())
            }
            Message::PrimaryModifier(held) => {
                self.primary_modifier_held = held;
                Task::none()
            }
            Message::TabActivate(index) => self.activate_tab(index),
            Message::TabClose(index) => self.close_tab(index),
            Message::TabCloseActive => self.close_active_tab(),
            Message::CloseWindowFromKeys => self.close_window_from_keys(),
            Message::TabCycle(delta) => self.cycle_tab(delta),
            Message::TabMove(delta) => self.move_active_tab(delta),
            Message::TabPress(index) => self.tab_pressed(index),
            Message::TabEnter(index) => self.tab_entered(index),
            Message::TabExit(index) => {
                if self.tab_hovered == Some(index) {
                    self.tab_hovered = None;
                }
                Task::none()
            }
            Message::TabRelease => self.tab_released(),
            Message::TabSplitHover(over) => {
                self.tab_split_hovered = over;
                if !over && self.tab_split_drag.is_none() {
                    self.tab_split_pointer_y = None;
                }
                Task::none()
            }
            Message::TabSplitPointer(y) => {
                self.tab_split_pointer_y = Some(y);
                Task::none()
            }
            Message::TabSplitDragStart => {
                // Heights follow the pointer's distance from the press; the
                // first move sets the anchor only if the press's y is unknown.
                self.tab_split_drag = Some(TabSplitDrag {
                    start: self.tab_list_shown_height(),
                    anchor: self.tab_split_pointer_y,
                });
                Task::none()
            }
            Message::TabSplitDragMove(y) => {
                let Some(drag) = self.tab_split_drag.as_mut() else {
                    return Task::none();
                };
                let anchor = *drag.anchor.get_or_insert(y);
                let height = drag.start + (y - anchor);
                self.tab_list_height = Some(self.clamp_tab_list_height(height));
                Task::none()
            }
            Message::TabSplitDragEnd => {
                if self.tab_split_drag.take().is_some()
                    && self.prefs.tab_list_height != self.tab_list_height
                {
                    self.prefs.tab_list_height = self.tab_list_height;
                    self.save_prefs();
                }
                Task::none()
            }
            Message::TabSplitReset => {
                self.tab_split_drag = None;
                self.tab_list_height = None;
                if self.prefs.tab_list_height.is_some() {
                    self.prefs.tab_list_height = None;
                    self.save_prefs();
                }
                Task::none()
            }
            Message::TabPressCancel => {
                self.tab_press = None;
                Task::none()
            }
            Message::OpenInNewTab(path) => self.open_in_new_tab(path),
            Message::DropHover(hovered) => {
                self.drop_hover = hovered;
                Task::none()
            }
            Message::FileDropped(path) => {
                self.drop_hover = false;
                self.update(Message::OpenExternalPath(path))
            }
            Message::WindowCloseRequested(id) => self.request_window_close(Some(id)),
            Message::QuitRequested => self.request_window_close(None),
            Message::CloseConfirmSave => self.close_confirm_save(),
            Message::CloseConfirmDiscard => self.close_confirm_discard(),
            Message::CloseConfirmCancel => {
                self.close_confirm = None;
                Task::none()
            }
            Message::TabsPersist(generation) => self.tabs_persist_settled(generation),
            Message::TabRestorePending => self.apply_pending_tab_restore(),
            Message::HistoryGo(dir) => self.history_go(dir),
            Message::NativeSwipe(dir) => self.native_swipe(dir),
            Message::NativeSwipeMoved(dir, amount, held) => {
                self.swipe_moved(dir, amount, held, std::time::Instant::now());
                Task::none()
            }
            Message::SwipeHintFrame(now) => {
                self.swipe_hint_frame(now);
                Task::none()
            }
            Message::TabFileLoaded {
                generation,
                index,
                result,
            } => self.tab_file_loaded(generation, index, result),
            Message::CloseOverlay => {
                let was_zoom = self.overlay == Overlay::ImageZoom;
                self.overlay = Overlay::None;
                self.picker = None;
                self.drop_image_zoom();
                if was_zoom {
                    self.restore_body_scroll()
                } else {
                    Task::none()
                }
            }
            Message::FullMindmapPreviewImageFetched {
                identity,
                range,
                wave,
                url,
                result,
            } => {
                let asset_identity = FullMindmapPreviewAssetIdentity {
                    preview: identity.clone(),
                    range,
                    wave,
                };
                let valid = self.full_mindmap.as_ref().is_some_and(|full| {
                    full.preview_namespace == identity.namespace
                        && full.preview_identity.as_ref() == Some(&identity.request)
                        && full.preview_window.range == range
                        && full.preview_asset_wave_id == wave
                        && full.selected.as_ref().is_some_and(|selected| {
                            matches!(selected, WorkspaceNodeId::File(path) if path == &identity.request.path)
                        })
                });
                let owns_loading = self
                    .full_mindmap
                    .as_ref()
                    .and_then(|full| full.preview_loading_images.get(&url))
                    .is_some_and(|owner| owner == &asset_identity);
                if owns_loading {
                    if let Some(full) = self.full_mindmap.as_mut() {
                        full.preview_loading_images.remove(&url);
                    }
                }
                if !valid {
                    // Only the operation that inserted this Loading sentinel
                    // may remove it. A stale A completion must not delete B's
                    // same-URL request after B has taken ownership.
                    if owns_loading
                        && matches!(self.image_cache.get(&url), Some(ImageState::Loading))
                    {
                        self.image_cache.remove(&url);
                    }
                    return Task::none();
                }
                // A duplicate/current-identity completion that no longer
                // owns the Loading sentinel cannot claim the shared cache or
                // alter the terminal-failure set.
                if !owns_loading {
                    return Task::none();
                }
                match result {
                    Ok(bytes) => {
                        let state = if is_svg_bytes(&bytes)
                            || url.to_ascii_lowercase().ends_with(".svg")
                        {
                            let arc = std::sync::Arc::new(bytes);
                            let svg = iced::widget::svg::Handle::from_memory(arc.as_ref().clone());
                            ImageState::LoadedSvg {
                                svg,
                                bytes: arc,
                                raster: None,
                            }
                        } else {
                            ImageState::Loaded(iced::widget::image::Handle::from_bytes(bytes))
                        };
                        self.image_cache.insert(url, state);
                        self.trim_image_cache();
                        let assets = self.prime_full_mindmap_preview_assets();
                        Task::batch([
                            assets,
                            self.measure_full_mindmap_preview_heights(),
                            self.measure_window_heights(),
                        ])
                    }
                    Err(_) => {
                        if owns_loading {
                            if let Some(full) = self.full_mindmap.as_mut() {
                                full.preview_failed_images.insert(url.clone());
                            }
                        }
                        self.image_cache.insert(url, ImageState::Failed);
                        self.prime_full_mindmap_preview_assets()
                    }
                }
            }
            Message::FullMindmapPreviewAssetWave {
                identity,
                range,
                wave,
            } => {
                let valid = self.full_mindmap.as_ref().is_some_and(|full| {
                    full.preview_namespace == identity.namespace
                        && full.preview_identity.as_ref() == Some(&identity.request)
                        && matches!(&full.preview, FullMindmapPreview::Document { .. })
                        && full.preview_window.range == range
                        && full.preview_asset_wave_id == wave
                });
                if valid {
                    self.prime_full_mindmap_preview_assets()
                } else {
                    Task::none()
                }
            }
            Message::LocalImageRead {
                key,
                generation,
                result,
            } => {
                if self.pending_image_reads.get(&key) != Some(&generation) {
                    return Task::none();
                }
                self.pending_image_reads.remove(&key);
                self.update(Message::ImageFetched(key, result))
            }
            Message::ImageFetched(url, Ok(bytes)) => {
                // The legacy document fetch message has no request identity.
                // If a Full Mindmap preview owns this URL's pending load,
                // terminal failure, or retained result, let the preview lane
                // remain authoritative; otherwise an old document fetch can
                // overwrite a newer preview operation in the shared cache.
                let preview_pending = self
                    .full_mindmap
                    .as_ref()
                    .is_some_and(|full| full.preview_loading_images.contains_key(&url));
                let preview_failed = self
                    .full_mindmap
                    .as_ref()
                    .is_some_and(|full| full.preview_failed_images.contains(&url));
                let preview_has_result = self.full_mindmap.as_ref().is_some_and(|full| {
                    full.preview_asset_images.contains(&url)
                        && self.image_cache.get(&url).is_some_and(|state| {
                            matches!(state, ImageState::Loaded(_) | ImageState::LoadedSvg { .. })
                        })
                });
                if preview_pending || preview_failed || preview_has_result {
                    return Task::none();
                }
                let state = if is_svg_bytes(&bytes) || url.to_ascii_lowercase().ends_with(".svg") {
                    let arc = std::sync::Arc::new(bytes);
                    let svg = iced::widget::svg::Handle::from_memory(arc.as_ref().clone());
                    ImageState::LoadedSvg {
                        svg,
                        bytes: arc,
                        raster: None,
                    }
                } else {
                    let handle = iced::widget::image::Handle::from_bytes(bytes);
                    ImageState::Loaded(handle)
                };
                self.image_cache.insert(url, state);
                self.trim_image_cache();
                // Loaded image replaces a one-line placeholder — re-measure.
                self.measure_window_heights()
            }
            Message::SvgRasterized(key, Ok(rgba_bytes_w_h)) => {
                let (rgba, w, h) = rgba_bytes_w_h;
                let handle = iced::widget::image::Handle::from_rgba(w, h, rgba);
                if let Some(entry) = self.image_cache.get_mut(&key) {
                    if let ImageState::LoadedSvg { raster, .. } = entry {
                        *raster = Some(handle);
                    }
                    self.image_cache.resync_cost();
                } else {
                    self.image_cache.insert(key, ImageState::Loaded(handle));
                }
                self.trim_image_cache();
                Task::none()
            }
            Message::SvgRasterized(key, Err(_)) => {
                self.image_cache.insert(key, ImageState::Failed);
                Task::none()
            }
            Message::ImageFetched(url, Err(_)) => {
                let preview_pending = self
                    .full_mindmap
                    .as_ref()
                    .is_some_and(|full| full.preview_loading_images.contains_key(&url));
                let preview_failed = self
                    .full_mindmap
                    .as_ref()
                    .is_some_and(|full| full.preview_failed_images.contains(&url));
                let preview_has_result = self.full_mindmap.as_ref().is_some_and(|full| {
                    full.preview_asset_images.contains(&url)
                        && self.image_cache.get(&url).is_some_and(|state| {
                            matches!(state, ImageState::Loaded(_) | ImageState::LoadedSvg { .. })
                        })
                });
                if preview_pending || preview_failed || preview_has_result {
                    return Task::none();
                }
                self.image_cache.insert(url, ImageState::Failed);
                Task::none()
            }
            Message::HintSelection => {
                return self.show_toast("Drag over text to select it, then press ⌘C".into());
            }
            Message::SelectAllDocument => {
                self.reader_select_all = self.reader_shows_document() && !self.ast.is_empty();
                Task::none()
            }
            Message::CopyDocument => match self.select_all_text() {
                Some(text) => Task::batch([
                    iced::clipboard::write::<Message>(text),
                    self.show_toast("Copied the whole document".into()),
                ]),
                None => Task::none(),
            },
            Message::ClearSelectAll => {
                self.reader_select_all = false;
                Task::none()
            }
            Message::ReaderTarget(target) => {
                self.note_reader_target(target);
                Task::none()
            }
            Message::ReaderContextMenu(hit) => self.open_reader_context_menu(hit),
            Message::WelcomeNeedsFile => self.show_toast("Open a file first".into()),
            Message::FoldChordStart => {
                self.fold_chord_pending = true;
                return self.show_toast("Fold: press 0-6 …".into());
            }
            Message::FoldChordCancel => {
                self.fold_chord_pending = false;
                Task::none()
            }
            Message::FoldToLevel(n) => {
                self.fold_chord_pending = false;
                // Node-depth folding belongs to the open document, including
                // structured-data Mindmaps. Full Mindmap has independent
                // workspace expansion state and must never mutate the hidden
                // document.
                if self.full_mindmap.is_some() {
                    return Task::none();
                }
                if self.view_mode == ViewMode::Mindmap {
                    let nodes = if self.has_data_map() {
                        let lang = data_lang_for(self.file.as_deref()).unwrap_or("json");
                        let (nodes, size, paths, collapsed) =
                            crate::data_mindmap::build_layout_for_depth(
                                &self.source,
                                lang,
                                self.file.as_deref(),
                                n,
                            );
                        self.mindmap_collapsed = collapsed;
                        self.replace_mindmap_layout(nodes, size, paths)
                    } else {
                        self.mindmap_collapsed = crate::mindmap::collapsed_for_depth(&self.ast, n);
                        self.invalidate_mindmap_layout();
                        self.mindmap_layout().0
                    };
                    let selected_is_visible = self
                        .mindmap_selected
                        .is_some_and(|selected| nodes.iter().any(|node| node.id == Some(selected)));
                    if !selected_is_visible {
                        let next = nodes
                            .first()
                            .and_then(|root| root.children.first())
                            .and_then(|index| nodes.get(*index))
                            .and_then(|node| node.id);
                        self.mindmap_selected = next;
                        self.mindmap_panel_shown =
                            self.mindmap_panel_open.then_some(next).flatten();
                    }
                    return Task::none();
                }
                if self.is_data_doc {
                    return self.show_toast("Fold levels are available in Mindmap mode".into());
                }
                self.folded.clear();
                if n > 0 {
                    for (id, b) in &self.ast {
                        if let Block::Heading { level, .. } = b {
                            if *level as u8 >= n {
                                self.folded.insert(*id);
                            }
                        }
                    }
                }
                self.rebuild_virt_here();
                self.measure_window_heights()
            }
            Message::ToggleCallout(key) => {
                if !self.folded.remove(&key) {
                    self.folded.insert(key);
                }
                // The top-level block holding the callout changes height.
                let holder = self
                    .ast
                    .iter()
                    .find(|(_, b)| {
                        let mut keys = Vec::new();
                        crate::render::collect_callout_keys(b, &mut keys);
                        crate::render::collect_code_keys(b, &mut keys);
                        keys.contains(&key)
                    })
                    .map(|(id, _)| *id);
                if let Some(id) = holder {
                    self.height_cache.remove(id);
                }
                if self.rich_shown() {
                    self.rich.virt_stale = true;
                    return Task::none();
                }
                self.rebuild_virt_here();
                self.measure_window_heights()
            }
            Message::ToggleFold(id) => self.toggle_fold_id(id),
            Message::HeadingHoverEnter(id) => {
                self.hovered_heading = Some(id);
                Task::none()
            }
            Message::HeadingHoverExit(id) => {
                if self.hovered_heading == Some(id) {
                    self.hovered_heading = None;
                }
                Task::none()
            }
            Message::FontSizeUp => {
                let size = self.adjust_font_scale(1.1);
                self.font_size_changed(format!("Font {:.0} px", size))
            }
            Message::FontSizeDown => {
                let size = self.adjust_font_scale(1.0 / 1.1);
                self.font_size_changed(format!("Font {:.0} px", size))
            }
            Message::ReaderZoomBy(steps) => self.reader_zoom_by(steps),
            Message::ReaderZoomFlush => self.reader_zoom_flush(),
            Message::ReaderZoomSave(seq) => self.reader_zoom_save(seq),
            Message::FontSizeReset => {
                self.font_scale = 1.0;
                self.rebuild_typography();
                self.prefs.font_scale = self.font_scale;
                self.save_prefs();
                self.font_size_changed("Font reset".to_string())
            }
            Message::SetReadingWidth(width) => self.set_reading_width(width),
            Message::ReadingWidthStep(dir) => {
                let width = self.prefs.reading_width.step(dir);
                Task::batch([
                    self.set_reading_width(width),
                    self.show_toast(format!("Reading width: {}", width.label())),
                ])
            }
            Message::SetLineSpacing(spacing) => self.set_line_spacing(spacing),
            Message::SetToolbarMode(mode) => self.set_toolbar_mode(mode),
            Message::ToolbarHover(entered) => self.toolbar_hover(entered),
            Message::ToolbarHideAfter(generation) => {
                if generation == self.toolbar_hover_generation && !self.toolbar_hovered {
                    self.toolbar_revealed = false;
                }
                Task::none()
            }
            Message::SidebarPeek(entered) => self.sidebar_peek_hover(entered),
            Message::SidebarPeekHideAfter(generation) => self.sidebar_peek_hide_after(generation),
            Message::SidebarPeekRetracted(generation) => {
                if generation == self.sidebar_peek_generation {
                    self.sidebar_peek_retracting = false;
                }
                Task::none()
            }
            Message::ToolbarView(target) => self.toolbar_view(target),
            Message::NativeMenu(tag) => self.native_menu_click(tag),
            // A fullscreen window neither moves nor zooms, as on macOS.
            Message::WindowDrag if !self.window_fullscreen => {
                iced::window::latest().and_then(iced::window::drag)
            }
            Message::WindowTitlebarDoubleClick if !self.window_fullscreen => {
                self.titlebar_double_click(crate::system_look::titlebar_double_click())
            }
            Message::WindowDrag | Message::WindowTitlebarDoubleClick => Task::none(),
            Message::MindmapNativePinch(delta) => {
                // The native monitor runs for the whole app. Only forward a
                // finite magnification delta while a graph, the image
                // viewer, or the reader owns the visible surface; search
                // and the other overlays retain their normal input.
                if delta.is_finite() && self.overlay == Overlay::ImageZoom {
                    self.image_zoom_pinch_log += f64::from(delta);
                } else if delta.is_finite() && self.overlay == Overlay::None {
                    if self.full_mindmap.is_some() {
                        self.full_mindmap_native_pinch_log += f64::from(delta);
                    } else if self.view_mode == ViewMode::Mindmap && !self.search_open {
                        self.mindmap_native_pinch_log += f64::from(delta);
                    } else if self.reader_shows_document() {
                        // The reader's font, by the ⌘+ and ⌘− steps.
                        return self.reader_zoom_by(super::gestures::pinch_zoom_steps(delta));
                    }
                }
                Task::none()
            }
            Message::ToggleFooter => {
                self.show_footer = !self.show_footer;
                self.prefs.show_footer = self.show_footer;
                self.save_prefs();
                self.show_toast(
                    if self.show_footer {
                        "Footer shown"
                    } else {
                        "Footer hidden"
                    }
                    .to_string(),
                )
            }
            Message::ToggleSoftSyntax => {
                self.prefs.soft_syntax = !self.prefs.soft_syntax;
                self.save_prefs();
                self.apply_palette(self.theme_palette());
                self.show_toast(
                    if self.prefs.soft_syntax {
                        "Soft syntax colors on"
                    } else {
                        "Soft syntax colors off"
                    }
                    .to_string(),
                )
            }
            Message::CycleGlass => self.set_glass(self.prefs.glass.next()),
            Message::CycleGlassOpacity => {
                self.prefs.glass_opacity =
                    crate::macos_vibrancy::next_opacity(self.glass_opacity());
                self.save_prefs();
                self.show_toast(format!(
                    "Glass opacity: {:.0}%",
                    self.glass_opacity() * 100.0
                ))
            }
            Message::ToggleViewMode => {
                self.reader_select_all = false;
                if self.file.is_none() {
                    return Task::none();
                }
                let checkpoint = self.checkpoint_active_tab();
                match self.view_mode {
                    ViewMode::Raw => Task::batch([checkpoint, self.exit_source_view()]),
                    ViewMode::Rendered | ViewMode::Mindmap => {
                        Task::batch([checkpoint, self.enter_source_view()])
                    }
                }
            }
            Message::ToggleMindmap => {
                self.reader_select_all = false;
                if self.full_mindmap.is_some() {
                    return self.update(Message::ExitFullMindmap);
                }
                if self.file.is_none() {
                    // No document to map: show the open folder.
                    return if self.workspace.is_some() {
                        self.update(Message::ToggleFullMindmap)
                    } else {
                        Task::none()
                    };
                }
                let restore = self.restore_body_scroll();
                if self.view_mode == ViewMode::Mindmap {
                    self.mindmap_panel_drag = None;
                    self.view_mode = ViewMode::Rendered;
                } else {
                    self.set_document_mindmap();
                }
                let checkpoint = self.checkpoint_active_tab();
                Task::batch([checkpoint, restore])
            }
            Message::ToggleFullMindmap => {
                self.reader_select_all = false;
                // Manual Full Mindmap navigation supersedes a slot activation
                // that has not completed yet; stale file/preview results must
                // not mutate the newly chosen surface.
                let checkpoint = self.checkpoint_active_tab();
                self.invalidate_pending_tab_restore();
                if self.full_mindmap.is_some() {
                    Task::batch([checkpoint, self.exit_full_mindmap(false)])
                } else {
                    Task::batch([checkpoint, self.enter_full_mindmap()])
                }
            }
            Message::MindmapShowFolder => {
                if self.full_mindmap.is_some() || self.view_mode != ViewMode::Mindmap {
                    return Task::none();
                }
                self.enter_full_mindmap_for_current_file()
            }
            Message::MindmapShowDocument => self.show_document_mindmap(),
            Message::ExitFullMindmap => {
                let checkpoint = self.checkpoint_active_tab();
                self.invalidate_pending_tab_restore();
                // The folder and the document are two levels of one Mindmap:
                // leaving either one goes back to reading.
                if self.view_mode == ViewMode::Mindmap {
                    self.view_mode = ViewMode::Rendered;
                }
                Task::batch([checkpoint, self.exit_full_mindmap(false)])
            }
            Message::FullMindmapToggleNode(id) => {
                let checkpoint = self.checkpoint_active_tab();
                self.invalidate_pending_tab_restore();
                let workspace_path = self.full_mindmap_graph().and_then(|graph| {
                    graph.node(&id).and_then(|node| {
                        matches!(
                            node.kind,
                            WorkspaceNodeKind::Root | WorkspaceNodeKind::Folder
                        )
                        .then(|| node.path.clone())
                        .flatten()
                    })
                });
                let mut load = None;
                let mut collapse = None;
                self.reset_full_mindmap_preview_window();
                if let Some(full) = self.full_mindmap.as_mut() {
                    full.deferred_file_selection = None;
                    full.selected = Some(id.clone());
                    full.focus_request = Some(id.clone());
                    full.pending_preview_settle = None;
                    full.pending_preview = None;
                    full.preview = FullMindmapPreview::None;
                    full.load_error = None;
                    if full
                        .pending_workspace_load
                        .as_ref()
                        .is_some_and(|request| !request.preserve_navigation)
                    {
                        full.pending_workspace_load = None;
                    }
                    if let Some(path) = workspace_path.clone() {
                        if full.expanded.contains(&path) {
                            collapse = Some(path);
                        } else {
                            full.expanded.insert(path.clone());
                            load = Some(path);
                        }
                    }
                }
                if workspace_path.is_some() {
                    self.cancel_full_mindmap_verification();
                    if load.is_some() {
                        self.bump_full_mindmap_expansion_generation();
                    }
                }
                self.invalidate_full_mindmap_layout();
                if let Some(path) = collapse {
                    self.evict_full_mindmap_folder(&path);
                    // Cancellation clears the old hidden set. Re-snapshot the
                    // remaining expanded frontier now, otherwise unresolved
                    // shells under unrelated expanded parents flash visible
                    // after this branch collapses.
                    Task::batch([checkpoint, self.begin_full_mindmap_verification_wave()])
                } else {
                    let navigation = load.map_or_else(Task::none, |path| {
                        let verification = self.begin_full_mindmap_verification_wave();
                        let branch = self.begin_full_mindmap_folder_load(path);
                        Task::batch([verification, branch])
                    });
                    Task::batch([checkpoint, navigation])
                }
            }
            Message::FullMindmapSelectNode(id) => self.select_full_mindmap_node(id),
            Message::FullMindmapPointerSelect(id) => {
                // "More… (N left)" is a button: one click shows the next page.
                let more = self
                    .full_mindmap_graph()
                    .and_then(|graph| graph.node(&id).map(|node| node.kind.clone()))
                    == Some(WorkspaceNodeKind::More);
                if more {
                    return self.update(Message::FullMindmapShowMore(id.path().to_path_buf()));
                }
                // A click shows what it selected, as a document mind map
                // click does. Keyboard selection leaves the panel as it is.
                self.mindmap_panel_open = true;
                self.select_full_mindmap_node(id)
            }
            Message::FullMindmapActivateNode(id) => {
                // The first click of the pair normally selected the node
                // already; select it here if it did not, so Enter's action
                // runs on the node under the pointer.
                let selected = self
                    .full_mindmap
                    .as_ref()
                    .is_some_and(|full| full.selected.as_ref() == Some(&id));
                let select = if selected {
                    Task::none()
                } else {
                    self.select_full_mindmap_node(id)
                };
                Task::batch([select, self.update(Message::FullMindmapActivate)])
            }
            Message::FullMindmapPreviewLink { base, url } => {
                // A link in the preview goes where it would from the
                // previewed file: in-app files open as Enter on a file
                // node does, the rest as reader links do.
                let (target, fragment) = match url.split_once('#') {
                    Some((t, f)) => (t, Some(f)),
                    None => (url.as_str(), None),
                };
                if !target.is_empty() && is_external_link(target) {
                    let background = cfg!(target_os = "macos") && self.primary_modifier_held;
                    self.open_externally(url, background);
                    return Task::none();
                }
                let path = if target.is_empty() {
                    Some(base.clone())
                } else {
                    resolve_image_path(target, Some(base.as_path()))
                };
                let Some(path) = path else {
                    return Task::none();
                };
                if !path.exists() {
                    let name = path
                        .file_name()
                        .map(|n| n.to_string_lossy().into_owned())
                        .unwrap_or_else(|| target.to_string());
                    return self.show_toast(format!("File not found: {name}"));
                }
                if link_opens_in_app(&path) && path.is_file() {
                    let path = canonicalize_existing_path(path);
                    let has_tab = self.tabs.position_of(&path).is_some();
                    let open = self.update(Message::OpenFileFinderPath(path.clone()));
                    let Some(fragment) = fragment else {
                        return open;
                    };
                    let nav = PendingNav {
                        fragment: Some(fragment.to_string()),
                        ..Default::default()
                    };
                    // The heading waits with this open until it is accepted:
                    // on the switch to the file's tab, else on the navigator.
                    // So a blocked, failed, or superseded open cannot move a
                    // later document.
                    if has_tab {
                        self.go_there_in_tab(&path, nav);
                    } else if let Some(full) = self.full_mindmap.as_mut() {
                        full.link_nav = Some((path, nav));
                    }
                    return open;
                }
                self.open_externally(path.to_string_lossy().into_owned(), false);
                Task::none()
            }
            Message::FullMindmapDeselect => {
                let checkpoint = self.checkpoint_active_tab();
                self.invalidate_pending_tab_restore();
                self.reset_full_mindmap_preview_window();
                self.mindmap_panel_drag = None;
                if let Some(full) = self.full_mindmap.as_mut() {
                    full.selected = None;
                    full.focus_request = None;
                    full.deferred_file_selection = None;
                    full.pending_preview_settle = None;
                    full.pending_preview = None;
                    full.preview = FullMindmapPreview::None;
                    if full
                        .pending_workspace_load
                        .as_ref()
                        .is_some_and(|request| !request.preserve_navigation)
                    {
                        full.pending_workspace_load = None;
                    }
                }
                self.invalidate_full_mindmap_layout();
                checkpoint
            }
            Message::FullMindmapNavigate(dir) => {
                enum Navigation {
                    Select(WorkspaceNodeId),
                    Dive(WorkspaceNodeId),
                    WorkspaceParent,
                    OpenFile,
                    None,
                }

                let navigation = (|| {
                    let full = self.full_mindmap.as_ref()?;
                    let graph = self.full_mindmap_graph()?;
                    let current = full.selected.clone().unwrap_or_else(|| graph.root_id());
                    let nav = match dir {
                        MindmapDir::Up => graph
                            .sibling(&current, -1)
                            .map(Navigation::Select)
                            .unwrap_or(Navigation::None),
                        MindmapDir::Down => graph
                            .sibling(&current, 1)
                            .map(Navigation::Select)
                            .unwrap_or(Navigation::None),
                        MindmapDir::Left => graph
                            .parent(&current)
                            .map_or_else(|| Navigation::WorkspaceParent, Navigation::Select),
                        MindmapDir::Right => {
                            if graph
                                .node(&current)
                                .is_some_and(|node| node.has_hidden_children)
                            {
                                Navigation::Dive(current)
                            } else if matches!(current, WorkspaceNodeId::File(_)) {
                                // Right goes on into the file's headings.
                                Navigation::OpenFile
                            } else {
                                graph
                                    .first_child(&current)
                                    .map(Navigation::Select)
                                    .unwrap_or(Navigation::None)
                            }
                        }
                    };
                    Some(nav)
                })()
                .unwrap_or(Navigation::None);

                match navigation {
                    Navigation::Select(id) => self.update(Message::FullMindmapSelectNode(id)),
                    Navigation::Dive(id) => self.update(Message::FullMindmapDiveWorkspace(id)),
                    Navigation::WorkspaceParent => self.update(Message::FullMindmapWorkspaceParent),
                    Navigation::OpenFile => self.update(Message::FullMindmapActivate),
                    Navigation::None => Task::none(),
                }
            }
            Message::FullMindmapDiveWorkspace(id) => {
                let Some(graph) = self.full_mindmap_graph() else {
                    return Task::none();
                };
                let Some(node) = graph.node(&id) else {
                    return Task::none();
                };
                if !matches!(
                    node.kind,
                    WorkspaceNodeKind::Root | WorkspaceNodeKind::Folder
                ) {
                    return Task::none();
                }
                self.invalidate_pending_tab_restore();
                let child = if node.has_hidden_children {
                    if let Some(path) = node.path.clone() {
                        self.cancel_full_mindmap_verification();
                        if let Some(full) = self.full_mindmap.as_mut() {
                            full.expanded.insert(path.clone());
                            full.expansion_generation = full.expansion_generation.wrapping_add(1);
                        }
                        self.invalidate_full_mindmap_layout();
                        let verification = self.begin_full_mindmap_verification_wave();
                        let load = self.begin_full_mindmap_folder_load(path);
                        let select = self
                            .full_mindmap_graph()
                            .and_then(|expanded| expanded.first_child(&id))
                            .map_or_else(Task::none, |child| {
                                self.update(Message::FullMindmapSelectNode(child))
                            });
                        return Task::batch([verification, load, select]);
                    } else {
                        None
                    }
                } else {
                    graph.first_child(&id)
                };
                child.map_or_else(Task::none, |child| {
                    self.update(Message::FullMindmapSelectNode(child))
                })
            }
            Message::FullMindmapActivate => {
                if self.full_mindmap_selects_open_file() {
                    return self.show_document_mindmap();
                }
                let action = (|| {
                    let full = self.full_mindmap.as_ref()?;
                    let graph = self.full_mindmap_graph()?;
                    let selected = full.selected.clone().unwrap_or_else(|| graph.root_id());
                    if let WorkspaceNodeId::File(path) = &selected {
                        if full.deferred_file_selection.as_ref() == Some(path) {
                            return Some(Message::OpenFileFinderPath(path.clone()));
                        }
                    }
                    let node = graph.node(&selected)?;
                    if node.kind == WorkspaceNodeKind::More {
                        return Some(Message::FullMindmapShowMore(selected.path().to_path_buf()));
                    }
                    match node.kind {
                        WorkspaceNodeKind::Root | WorkspaceNodeKind::Folder => {
                            node.path.clone().map(Message::FullMindmapSetRoot)
                        }
                        WorkspaceNodeKind::File => {
                            node.path.clone().map(Message::OpenFileFinderPath)
                        }
                        WorkspaceNodeKind::Empty
                        | WorkspaceNodeKind::Error
                        | WorkspaceNodeKind::Truncated
                        | WorkspaceNodeKind::More
                        | WorkspaceNodeKind::Loading => None,
                    }
                })();
                action.map_or_else(Task::none, |message| self.update(message))
            }
            Message::FullMindmapToggleSelected => {
                let id = self
                    .full_mindmap
                    .as_ref()
                    .and_then(|full| full.selected.clone());
                if let Some(id) = id.as_ref().filter(|id| {
                    self.full_mindmap_graph()
                        .and_then(|graph| graph.node(id).map(|node| node.kind.clone()))
                        == Some(WorkspaceNodeKind::More)
                }) {
                    return self.update(Message::FullMindmapShowMore(id.path().to_path_buf()));
                }
                let can_toggle = self.full_mindmap_graph().is_some_and(|graph| {
                    id.as_ref().is_some_and(|id| {
                        graph.node(id).is_some_and(|node| {
                            matches!(
                                node.kind,
                                WorkspaceNodeKind::Root | WorkspaceNodeKind::Folder
                            )
                        })
                    })
                });
                if can_toggle {
                    if let Some(id) = id {
                        return self.update(Message::FullMindmapToggleNode(id));
                    }
                }
                Task::none()
            }
            Message::FullMindmapShowMore(folder) => self.full_mindmap_show_more(folder),
            Message::FullMindmapSelectRoot => {
                if let Some(graph) = self.full_mindmap_graph() {
                    return self.update(Message::FullMindmapSelectNode(graph.root_id()));
                }
                Task::none()
            }
            Message::FullMindmapSetRoot(path) => {
                if self.workspace.as_ref() == Some(&path) {
                    return Task::none();
                }
                let exit_after_refresh = self.pending_ipc_file_open.is_some();
                self.begin_full_mindmap_workspace_load(
                    path,
                    true,
                    None,
                    false,
                    false,
                    exit_after_refresh,
                )
            }
            Message::FullMindmapWorkspaceParent => {
                let root = self
                    .workspace
                    .clone()
                    .filter(|_| self.full_mindmap.is_some());
                let Some(root) = root else {
                    return Task::none();
                };
                let Some(parent) = root.parent().map(PathBuf::from) else {
                    return Task::none();
                };
                self.invalidate_pending_tab_restore();
                let exit_after_refresh = self.pending_ipc_file_open.is_some();
                self.begin_full_mindmap_workspace_load(
                    parent,
                    true,
                    None,
                    false,
                    false,
                    exit_after_refresh,
                )
            }
            Message::FullMindmapReturnToFiles => {
                // Files is app-owned navigation away from the active preview;
                // persist its outgoing Full Mindmap context before the exit or
                // hidden-filter refresh takes ownership of the state.
                let checkpoint = self.checkpoint_active_tab();
                self.invalidate_pending_tab_restore();
                Task::batch([checkpoint, self.exit_full_mindmap(true)])
            }
            Message::FullMindmapFileLoaded { request, result } => {
                let current = self.full_mindmap.as_ref().is_some_and(|full| {
                    full.pending_open
                        .as_ref()
                        .is_some_and(|pending| pending == &request)
                });
                if !current {
                    // A newer request replaced this one, or the user left Full
                    // Mindmap Mode while it was in flight.
                    return Task::none();
                }
                if self.dirty_after_autosave() {
                    if let Some(full) = self.full_mindmap.as_mut() {
                        if full.pending_open.as_ref() == Some(&request) {
                            full.pending_open = None;
                        }
                    }
                    self.pending_nav = None;
                    self.invalidate_pending_tab_restore();
                    return self.show_unsaved_edits_toast(self.unsaved_edits_open_message());
                }
                match result {
                    Err(error) => {
                        if let Some(full) = self.full_mindmap.as_mut() {
                            if full.pending_open.as_ref() == Some(&request) {
                                full.pending_open = None;
                                full.load_error = Some(error);
                            }
                        }
                        Task::none()
                    }
                    Ok((path, source)) if path == request.path => {
                        // Delegate synchronously to the established load path:
                        // the dirty recheck above and this call are one update,
                        // so a late completion cannot discard an intervening
                        // editor change. Clearing the navigator only after the
                        // request was accepted preserves its dirty safety.
                        self.cancel_full_mindmap_verification();
                        self.pending_ipc_file_open = None;
                        if let Some((_, nav)) = self
                            .full_mindmap
                            .as_mut()
                            .and_then(|full| full.link_nav.take())
                            .filter(|(target, _)| *target == request.path)
                        {
                            self.pending_nav = Some(nav);
                        }
                        self.full_mindmap = None;
                        // Full Mindmap file activation always hands the file
                        // back to the document mindmap, whose normal load path
                        // then focuses the first content child. Let that path
                        // clean up an open source view first; that
                        // restores Rendered, so the
                        // bridge reapplies Mindmap only after delegation.
                        let task = self.update(Message::FileLoaded(Ok((path, source))));
                        self.view_mode = ViewMode::Mindmap;
                        self.mindmap_focus_first_child();
                        task
                    }
                    Ok((path, _)) => {
                        if let Some(full) = self.full_mindmap.as_mut() {
                            if full.pending_open.as_ref() == Some(&request) {
                                full.pending_open = None;
                                full.load_error =
                                    Some(format!("Loaded unexpected file: {}", path.display()));
                            }
                        }
                        Task::none()
                    }
                }
            }
            Message::FullMindmapPreviewSettle { request } => {
                let current = self.full_mindmap.as_ref().is_some_and(|full| {
                    full.pending_preview_settle.as_ref() == Some(&request)
                        && matches!(
                            full.selected.as_ref(),
                            Some(WorkspaceNodeId::File(path)) if path == &request.path
                        )
                });
                if !current {
                    // A newer selection, folder/root/filter change, or mode
                    // exit superseded this timer. No read may begin here.
                    return self.start_full_mindmap_preview_settle_worker();
                }
                if let Some(full) = self.full_mindmap.as_mut() {
                    full.pending_preview_settle = None;
                }
                self.begin_full_mindmap_preview(Some(request.path))
            }
            Message::FullMindmapPreviewLoaded { request, result } => {
                let current = self.full_mindmap.as_ref().is_some_and(|full| {
                    full.pending_preview
                        .as_ref()
                        .is_some_and(|pending| pending == &request)
                });
                if !current {
                    // Selection, folder, workspace, or mode changed while the
                    // read was running. A preview result must never affect the
                    // current document or a newer selection.
                    return Task::none();
                }
                match result {
                    Ok((path, source)) if path == request.path => {
                        // Every Markdown parse/highlight runs away from the
                        // update thread. A short file can still contain
                        // hundreds of blocks; byte size is not a safe proxy
                        // for parser cost or widget-tree size.
                        let Some((epoch, cancel, parse_gate)) =
                            self.full_mindmap.as_ref().map(|full| {
                                (
                                    full.preview_work_epoch.load(Ordering::Acquire),
                                    Arc::clone(&full.preview_work_epoch),
                                    Arc::clone(&full.preview_parse_gate),
                                )
                            })
                        else {
                            return Task::none();
                        };
                        return Task::perform(
                            parse_full_mindmap_preview_guarded(
                                path,
                                Arc::from(source),
                                cancel,
                                epoch,
                                parse_gate,
                            ),
                            move |result| Message::FullMindmapPreviewParsed { request, result },
                        );
                    }
                    Ok((path, _)) => {
                        if let Some(full) = self.full_mindmap.as_mut() {
                            if full.pending_preview.as_ref() == Some(&request) {
                                full.pending_preview = None;
                                full.preview = FullMindmapPreview::Error {
                                    path: request.path,
                                    error: format!(
                                        "Preview loaded unexpected file: {}",
                                        path.display()
                                    ),
                                };
                            }
                        }
                    }
                    Err(error) => {
                        if error == FULL_MINDMAP_PREVIEW_CANCELLED {
                            // A newer selection already invalidated the
                            // request in normal operation. Keep this guard so
                            // a cooperative worker cancellation can never
                            // replace a current loading state with an error.
                            return Task::none();
                        }
                        if let Some(full) = self.full_mindmap.as_mut() {
                            if full.pending_preview.as_ref() == Some(&request) {
                                full.pending_preview = None;
                                full.preview = FullMindmapPreview::Error {
                                    path: request.path,
                                    error,
                                };
                            }
                        }
                    }
                }
                Task::none()
            }
            Message::FullMindmapPreviewParsed { request, result } => {
                let current = self
                    .full_mindmap
                    .as_ref()
                    .is_some_and(|full| full.pending_preview.as_ref() == Some(&request));
                if !current {
                    return Task::none();
                }
                match result {
                    Ok(preview) => {
                        if let Some(full) = self.full_mindmap.as_mut() {
                            if full.pending_preview.as_ref() == Some(&request) {
                                full.pending_preview = None;
                                full.preview_shape_ready = false;
                                full.preview = preview;
                            }
                        }
                        // The accepted parse is the first point at which the
                        // full block list exists. Build its own shared
                        // virtual window and measure only that window after
                        // the next layout pass.
                        self.rebuild_full_mindmap_preview_here();
                        let assets = self.prime_full_mindmap_preview_assets();
                        Task::batch([assets, self.measure_full_mindmap_preview_heights()])
                    }
                    Err(error) => {
                        if error == FULL_MINDMAP_PREVIEW_CANCELLED {
                            return Task::none();
                        }
                        if let Some(full) = self.full_mindmap.as_mut() {
                            if full.pending_preview.as_ref() == Some(&request) {
                                full.pending_preview = None;
                                full.preview = FullMindmapPreview::Error {
                                    path: request.path,
                                    error,
                                };
                            }
                        }
                        Task::none()
                    }
                }
            }
            Message::FullMindmapFolderLoaded { request, result } => {
                let current = self.workspace.as_ref() == Some(&request.workspace_root)
                    && self.show_hidden == request.show_hidden
                    && self.workspace_snapshot_show_hidden == request.show_hidden
                    && self.full_mindmap.as_ref().is_some_and(|full| {
                        full.expanded.contains(&request.folder)
                            && full
                                .pending_folder_loads
                                .get(&request.folder)
                                .is_some_and(|pending| pending == &request)
                    });
                if !current {
                    return Task::none();
                }

                let mut accepted_exact_empty = false;
                let accepted_files = match result {
                    Ok((path, snapshot)) if path == request.folder => {
                        accepted_exact_empty = matches!(
                            snapshot.recursive_supported_file_count,
                            tree::RecursiveFileCount::Exact(0)
                        );
                        // A deferred file selection (refresh/re-entry) must land
                        // inside the shown page; widen it in whole pages.
                        let mut shown = tree::DIRECT_PAGE;
                        if let Some(index) = self
                            .full_mindmap
                            .as_ref()
                            .and_then(|full| full.deferred_file_selection.as_ref())
                            .and_then(|path| snapshot.files.iter().position(|f| f == path))
                        {
                            let position = snapshot.folders.len() + index + 1;
                            shown = position.div_ceil(tree::DIRECT_PAGE) * tree::DIRECT_PAGE;
                        }
                        let folders = std::sync::Arc::new(snapshot.folders);
                        let files = std::sync::Arc::new(snapshot.files);
                        if let Some(full) = self.full_mindmap.as_mut() {
                            full.pending_folder_loads.remove(&request.folder);
                            full.materialized_folders.insert(
                                request.folder.clone(),
                                workspace_mindmap::MaterializedFolder::Loaded {
                                    folders,
                                    files: std::sync::Arc::clone(&files),
                                    recursive_supported_file_count: snapshot
                                        .recursive_supported_file_count,
                                    truncated: snapshot.listing_truncated,
                                    shown,
                                },
                            );
                        }
                        Some(files)
                    }
                    Ok((path, _)) => {
                        if let Some(full) = self.full_mindmap.as_mut() {
                            full.pending_folder_loads.remove(&request.folder);
                            full.materialized_folders.insert(
                                request.folder.clone(),
                                workspace_mindmap::MaterializedFolder::Error(format!(
                                    "Loaded unexpected folder: {}",
                                    path.display()
                                )),
                            );
                        }
                        None
                    }
                    Err(error) => {
                        if let Some(full) = self.full_mindmap.as_mut() {
                            full.pending_folder_loads.remove(&request.folder);
                            full.materialized_folders.insert(
                                request.folder.clone(),
                                workspace_mindmap::MaterializedFolder::Error(error),
                            );
                        }
                        None
                    }
                };
                self.invalidate_full_mindmap_layout();
                if accepted_exact_empty {
                    // A formerly unknown shell is no longer a valid visible
                    // selection once its bounded retry proves it exact-empty.
                    self.normalize_full_mindmap_workspace();
                }
                // The branch snapshot may have introduced a new expanded
                // frontier of LowerBound(0) child shells after the current
                // verification wave froze its denominator. Keep those shells
                // hidden and either queue a follow-up behind the active wave
                // or start a fresh fixed wave immediately when idle.
                let followup = self.schedule_full_mindmap_verification_followup();

                let deferred = self.full_mindmap.as_ref().and_then(|full| {
                    full.deferred_file_selection
                        .as_ref()
                        .filter(|path| path.parent() == Some(request.folder.as_path()))
                        .cloned()
                });
                if let (Some(files), Some(path)) = (accepted_files.as_ref(), deferred) {
                    if files.contains(&path) {
                        if let Some(full) = self.full_mindmap.as_mut() {
                            full.deferred_file_selection = None;
                            let file_id = WorkspaceNodeId::File(path.clone());
                            full.selected = Some(file_id.clone());
                            full.focus_request = Some(file_id);
                        }
                        if self.file.as_ref() == Some(&path) {
                            let source = self.source_snapshot_for_preview();
                            let preview =
                                self.begin_full_mindmap_preview_source(path.clone(), source);
                            return Task::batch([followup, preview]);
                        }
                        return Task::batch([
                            followup,
                            self.begin_full_mindmap_preview(Some(path)),
                        ]);
                    }
                    if let Some(full) = self.full_mindmap.as_mut() {
                        full.deferred_file_selection = None;
                    }
                    self.normalize_full_mindmap_workspace();
                }

                let loading_id = WorkspaceNodeId::Status(
                    request.folder.clone(),
                    workspace_mindmap::WorkspaceStatus::LoadingFiles,
                );
                let selected_loading = self
                    .full_mindmap
                    .as_ref()
                    .is_some_and(|full| full.selected.as_ref() == Some(&loading_id));
                if selected_loading {
                    let parent_id = if self.workspace.as_ref() == Some(&request.folder) {
                        WorkspaceNodeId::Root(request.folder)
                    } else {
                        WorkspaceNodeId::Folder(request.folder)
                    };
                    if let Some(child) = self
                        .full_mindmap_graph()
                        .and_then(|graph| graph.first_child(&parent_id))
                    {
                        return Task::batch([followup, self.select_full_mindmap_node(child)]);
                    }
                    return Task::batch([followup, self.select_full_mindmap_node(parent_id)]);
                }
                followup
            }
            Message::FullMindmapVerificationLoaded { request, result } => {
                self.handle_full_mindmap_verification_loaded(request, result)
            }
            Message::FolderScanned { request, result } => {
                self.opened_folder_scanned(request, result)
            }
            Message::RefreshWorkspaceLoaded { request, result } => {
                self.handle_refresh_workspace_loaded(request, result)
            }
            Message::SidebarFolderScanned {
                epoch,
                folder,
                result,
            } => self.handle_sidebar_folder_scanned(epoch, folder, result),
            Message::FullMindmapWorkspaceLoaded { request, result } => {
                let current = self.full_mindmap.as_ref().is_some_and(|full| {
                    full.pending_workspace_load
                        .as_ref()
                        .is_some_and(|pending| pending == &request)
                });
                if !current {
                    // The navigator exited or a newer folder choice superseded
                    // this bounded index while it was running.
                    return Task::none();
                }
                let refresh_id = self
                    .pending_refresh_full_mindmap_workspace
                    .as_ref()
                    .filter(|pending| *pending == &request)
                    .and_then(|_| self.pending_refresh.as_ref().map(|refresh| refresh.id));
                let mut refresh_error = None;
                let open_after = request.open_after.clone();
                let mut followup = Task::none();
                match result {
                    Ok((path, snapshot)) if path == request.path => {
                        if request.preserve_navigation {
                            // Same-workspace refreshes replace only snapshot
                            // data. File preview/open requests and the latest
                            // Full Mindmap navigation remain independently
                            // owned and valid across this completion.
                            self.replace_workspace_snapshot(path.clone(), snapshot);
                            if let Some(full) = self.full_mindmap.as_mut() {
                                full.pending_workspace_load = None;
                            }
                            self.invalidate_full_mindmap_layout();
                            self.normalize_full_mindmap_workspace();
                        } else {
                            self.apply_workspace_snapshot(path.clone(), snapshot, false);
                        }
                        if request.exit_after_refresh {
                            self.cancel_full_mindmap_verification();
                            self.reset_full_mindmap_preview_window();
                            self.full_mindmap = None;
                            if request.return_to_files_after {
                                self.sidebar_open = true;
                                self.sidebar_tab = SidebarTab::Files;
                                self.reveal_current_file();
                            }
                            followup = if self.pending_tab_restore.is_some() {
                                Task::done(Message::TabRestorePending)
                            } else {
                                self.start_pending_ipc_file_open(self.restore_body_scroll())
                            };
                        } else if !request.preserve_navigation && request.select_root {
                            self.reset_full_mindmap_preview_window();
                            if let Some(full) = self.full_mindmap.as_mut() {
                                let root_id = WorkspaceNodeId::Root(path.clone());
                                full.selected = Some(root_id.clone());
                                full.focus_request = Some(root_id);
                                full.expanded.clear();
                                full.expanded.insert(path);
                                full.pending_open = None;
                                full.pending_preview_settle = None;
                                full.pending_preview = None;
                                full.preview = FullMindmapPreview::None;
                            }
                            self.invalidate_full_mindmap_layout();
                        }
                        if !request.exit_after_refresh {
                            if let Some(file) = open_after.clone() {
                                followup = self.begin_full_mindmap_open(file);
                            }
                        }
                        if !request.exit_after_refresh {
                            let verification = self.begin_full_mindmap_verification_wave();
                            followup = if open_after.is_none() {
                                Task::batch([
                                    followup,
                                    verification,
                                    self.begin_full_mindmap_expanded_folder_loads(),
                                ])
                            } else {
                                Task::batch([followup, verification])
                            };
                        }
                    }
                    Ok((path, _)) => {
                        let message = format!("Indexed unexpected folder: {}", path.display());
                        refresh_error = Some(message.clone());
                        if request.preserve_navigation {
                            self.show_hidden = self.workspace_snapshot_show_hidden;
                        }
                        if request.exit_after_refresh {
                            self.error = Some(message);
                            let cleanup =
                                self.finish_full_mindmap_exit(request.return_to_files_after);
                            followup = self.start_pending_ipc_file_open(cleanup);
                        } else if let Some(full) = self.full_mindmap.as_mut() {
                            full.pending_workspace_load = None;
                            full.load_error = Some(message);
                        }
                        if request.preserve_navigation && !request.exit_after_refresh {
                            followup = self.begin_full_mindmap_expanded_folder_loads();
                        }
                    }
                    Err(error) => {
                        let message = format!("Couldn't index {}: {error}", request.path.display());
                        refresh_error = Some(message.clone());
                        // The existing workspace snapshot is still filtered
                        // under the previous value. Revert the UI preference so
                        // every accepted failure leaves those two facts aligned.
                        if request.preserve_navigation {
                            self.show_hidden = self.workspace_snapshot_show_hidden;
                        }
                        if request.exit_after_refresh {
                            // Exit is terminal user intent. Do not trap the user
                            // in Full Mindmap merely because reconciliation
                            // failed; promote the error before removing its
                            // navigator-local error surface.
                            self.error = Some(message);
                            let cleanup =
                                self.finish_full_mindmap_exit(request.return_to_files_after);
                            followup = self.start_pending_ipc_file_open(cleanup);
                        } else if let Some(full) = self.full_mindmap.as_mut() {
                            full.pending_workspace_load = None;
                            full.load_error = Some(message);
                        }
                        if request.preserve_navigation && !request.exit_after_refresh {
                            followup = self.begin_full_mindmap_expanded_folder_loads();
                        }
                    }
                }
                let refresh_toast = if let Some(refresh_id) = refresh_id {
                    self.pending_refresh_full_mindmap_workspace = None;
                    if let Some(refresh) = self.pending_refresh.as_mut() {
                        if refresh.id == refresh_id {
                            refresh.workspace_done = true;
                            refresh.workspace_error = refresh_error;
                        }
                    }
                    self.finish_refresh()
                } else {
                    Task::none()
                };
                self.invalidate_full_mindmap_layout();
                Task::batch([followup, refresh_toast])
            }
            Message::MindmapToggleNode(id) => {
                self.mindmap_selected = Some(id);
                if self.mindmap_panel_open {
                    self.mindmap_panel_shown = Some(id);
                }
                if self.mindmap_collapsed.contains(&id) {
                    self.mindmap_collapsed.remove(&id);
                } else {
                    self.mindmap_collapsed.insert(id);
                }
                self.invalidate_mindmap_layout();
                Task::none()
            }
            Message::MindmapSelectLeaf(id) => {
                self.mindmap_selected = Some(id);
                self.mindmap_panel_shown = Some(id);
                self.mindmap_panel_open = true;
                Task::none()
            }
            Message::MindmapActivateNode(id) => {
                // A double click on a heading reads it in the Reader, the
                // way an outline row jumps to it; the root reads the
                // document from its top.
                if self.view_mode != ViewMode::Mindmap || self.is_data_doc {
                    return Task::none();
                }
                // Resolve the heading block itself. A line lookup could land
                // on another block that starts on the same line.
                let heading = if id == crate::mindmap::DOC_ROOT {
                    None
                } else {
                    let Some(idx) = self.ast.iter().position(|(block, node)| {
                        *block == id && matches!(node, Block::Heading { .. })
                    }) else {
                        return Task::none();
                    };
                    Some(idx)
                };
                self.reader_select_all = false;
                self.mindmap_panel_drag = None;
                // Leaving the mind map is a stop: Back returns to it, as
                // after a jump to a #fragment.
                self.record_history();
                // The jump replaces any scroll restore still waiting for the
                // Reader's first viewport report (a tab switch or a Back
                // stop); otherwise that report would scroll away from it.
                self.body_restore = None;
                self.history.arriving = None;
                let jump = match heading {
                    Some(idx) => self.scroll_to_block_top(idx),
                    None => {
                        self.view_mode = ViewMode::Rendered;
                        Task::done(Message::ScrollToTop)
                    }
                };
                let checkpoint = self.checkpoint_active_tab();
                Task::batch([checkpoint, jump])
            }
            Message::MindmapZoom(command) => {
                // The canvas applies the request on the redraw this
                // message causes; see `crate::mindmap::ZoomRequest`.
                if self.full_mindmap.is_some() {
                    self.full_mindmap_zoom_request = self.full_mindmap_zoom_request.next(command);
                } else {
                    self.mindmap_zoom_request = self.mindmap_zoom_request.next(command);
                }
                Task::none()
            }
            Message::ImageZoomCommand(command) => {
                // The viewer applies the request on the redraw this message
                // causes, as the mind map canvas does.
                if self.overlay == Overlay::ImageZoom {
                    self.image_zoom_request = self.image_zoom_request.next(command);
                }
                Task::none()
            }
            Message::ImageZoomDetail(tier) => {
                let budget = crate::diagram::DEFAULT_CACHE_BYTE_BUDGET
                    .saturating_sub(self.diagram_cache.cost_bytes())
                    .min(crate::diagram::ZOOM_RASTER_MAX_BYTES);
                let next = self.image_zoom_raster_seq.wrapping_add(1);
                let requested = match self.image_zoom_raster.as_mut() {
                    Some(raster) if self.overlay == Overlay::ImageZoom => {
                        raster.want(tier, budget, next)
                    }
                    _ => None,
                };
                match requested {
                    Some(id) => {
                        self.image_zoom_raster_seq = id;
                        Task::perform(
                            async move { tokio::time::sleep(ZOOM_RASTER_DEBOUNCE).await },
                            move |()| Message::ImageZoomRasterDue(id),
                        )
                    }
                    None => Task::none(),
                }
            }
            Message::ImageZoomRasterDue(id) => {
                let Some(raster) = self.image_zoom_raster.as_mut() else {
                    return Task::none();
                };
                let Some((width, _)) = raster.due(id) else {
                    return Task::none();
                };
                let svg = match self.diagram_cache.peek(&raster.key) {
                    Some(crate::diagram::DiagramState::Ready { source_bytes, .. }) => {
                        source_bytes.clone()
                    }
                    _ => {
                        // The diagram left the cache (a theme change or an
                        // eviction); keep the raster on screen.
                        raster.pending = None;
                        return Task::none();
                    }
                };
                Task::perform(crate::diagram::rasterize_zoom(svg, width), move |result| {
                    Message::ImageZoomRasterReady(id, result)
                })
            }
            Message::ImageZoomRasterReady(id, result) => {
                if let Some(raster) = self.image_zoom_raster.as_mut() {
                    raster.ready(id, result);
                }
                Task::none()
            }
            Message::MindmapDeselect => {
                // A click on empty canvas clears the selection; the panel
                // stays open until its X or ⌘⌥B hides it.
                self.mindmap_selected = None;
                self.mindmap_panel_shown = None;
                Task::none()
            }
            Message::MindmapNavigate(dir) => {
                let (nodes, _, _) = self.mindmap_layout();
                // Build parent index.
                let mut parents: Vec<Option<usize>> = vec![None; nodes.len()];
                for (i, n) in nodes.iter().enumerate() {
                    for &c in &n.children {
                        parents[c] = Some(i);
                    }
                }
                // Current index: selected blockid, else first heading.
                let cur = self
                    .mindmap_selected
                    .and_then(|id| nodes.iter().position(|n| n.id == Some(id)))
                    .or_else(|| {
                        // No selection: pick root's first child if any.
                        nodes
                            .first()
                            .and_then(|root| root.children.first().copied())
                    });
                let Some(cur_idx) = cur else {
                    if dir == MindmapDir::Left {
                        return self.enter_full_mindmap_for_current_file();
                    }
                    return Task::none();
                };
                // The document root (`DOC_ROOT`) is the boundary. Left from
                // it, or from a top heading (including the no-selection
                // semantic above), hands navigation to the current file's
                // Full Mindmap workspace; Left never selects the root. A
                // pointer click is the only way to select the root.
                let is_doc_root = |idx: usize| {
                    nodes[idx]
                        .id
                        .map_or(true, |id| id == crate::mindmap::DOC_ROOT)
                };
                if dir == MindmapDir::Left && parents[cur_idx].map_or(true, is_doc_root) {
                    return self.enter_full_mindmap_for_current_file();
                }
                let next_idx: Option<usize> = match dir {
                    MindmapDir::Down | MindmapDir::Up => (|| -> Option<usize> {
                        let parent = parents[cur_idx]?;
                        let kids = &nodes[parent].children;
                        let pos = kids.iter().position(|&i| i == cur_idx)?;
                        match dir {
                            MindmapDir::Down => kids.get(pos + 1).copied(),
                            MindmapDir::Up => {
                                if pos == 0 {
                                    None
                                } else {
                                    Some(kids[pos - 1])
                                }
                            }
                            _ => unreachable!(),
                        }
                    })(),
                    MindmapDir::Left => parents[cur_idx].filter(|&p| !is_doc_root(p)),
                    MindmapDir::Right => {
                        let n = &nodes[cur_idx];
                        if !n.children.is_empty() {
                            n.children.first().copied()
                        } else if n.has_hidden_children {
                            // First Right on a collapsed node expands it (and
                            // invalidates the layout cache); we keep using the
                            // pre-expand `nodes` for the rest of this handler
                            // and return None, so the SECOND Right press sees
                            // the rebuilt layout's children and descends.
                            if let Some(id) = n.id {
                                self.mindmap_collapsed.remove(&id);
                                self.invalidate_mindmap_layout();
                            }
                            None
                        } else {
                            None
                        }
                    }
                };
                if let Some(idx) = next_idx {
                    if let Some(id) = nodes[idx].id {
                        self.mindmap_selected = Some(id);
                        // Debounce the panel rebuild: the selection ring moves
                        // immediately, but the rendered slice only updates once
                        // navigation pauses, so key-repeat doesn't re-shape the
                        // panel content on every press.
                        self.mindmap_panel_settle_gen =
                            self.mindmap_panel_settle_gen.wrapping_add(1);
                        let settle_gen = self.mindmap_panel_settle_gen;
                        return Task::perform(
                            tokio::time::sleep(std::time::Duration::from_millis(
                                MINDMAP_PANEL_SETTLE_MS,
                            )),
                            move |_| Message::MindmapPanelSettle(settle_gen),
                        );
                    }
                }
                Task::none()
            }
            Message::MindmapPanelSettle(settle_gen) => {
                if settle_gen == self.mindmap_panel_settle_gen {
                    self.mindmap_panel_shown = self.mindmap_selected;
                }
                Task::none()
            }
            Message::ToggleMindmapPanel => {
                self.mindmap_panel_open = !self.mindmap_panel_open;
                if !self.mindmap_panel_open {
                    self.mindmap_panel_drag = None;
                } else {
                    // Re-opening shows the current selection without waiting
                    // for a (possibly never-firing) settle timer.
                    self.mindmap_panel_shown = self.mindmap_selected;
                }
                Task::none()
            }
            Message::WindowResized(id, size) => {
                self.window_size = Some(size);
                self.context_menu = None;
                self.rich_clear_pending_menu();
                // The preview viewport height can change without a scroll
                // event (for example when a window is tiled). Re-window and
                // remeasure its retained layout deterministically.
                let preview_geometry = self.refresh_full_mindmap_preview_heights();
                Task::batch([
                    self.refresh_window_mode_after_native_transition(id),
                    preview_geometry,
                    self.note_window_frame_change(id),
                ])
            }
            Message::WindowMoved(id, position) => {
                self.window_position = Some(position);
                // A move can precede a full screen transition, as before.
                // The outer `update` runs the epilogue once, after this.
                let mode = self.dispatch_message(Message::RefreshWindowMode(id));
                Task::batch([mode, self.note_window_frame_change(id)])
            }
            Message::WindowFrameSettled(id) => self.window_frame_settle_fired(id),
            Message::WindowFrameSampled {
                fullscreen,
                maximized,
            } => {
                self.save_window_frame(fullscreen, maximized);
                Task::none()
            }
            Message::WindowMonitorSize(id, monitor) => self.fit_window_on_monitor(id, monitor),
            Message::WindowFocused(id) => {
                self.window_active = true;
                // Not every folder says when it changes.
                self.look_at_folder();
                self.dispatch_message(Message::RefreshWindowMode(id))
            }
            Message::SystemLookChanged => self.set_system_look(crate::system_look::current()),
            Message::ToggleMatchSystem => self.toggle_match_system(),
            Message::SetSystemTheme(slug) => self.set_system_theme(slug),
            Message::WindowUnfocused(id) => {
                self.window_active = false;
                self.context_menu = None;
                self.rich_clear_pending_menu();
                self.rich_dismiss_popups();
                // A selection drag's release can go to another app; the
                // reader must not go on scrolling in the background.
                self.reader_autoscroll = None;
                self.primary_modifier_held = false;
                // Autosave when the window loses focus (M5, D3).
                let autosave = self.rich_autosave_now();
                Task::batch([
                    autosave,
                    self.window_left(),
                    self.refresh_window_mode_after_native_transition(id),
                ])
            }
            Message::RefreshWindowMode(id) => {
                // AppKit local monitors must be registered after Iced has
                // created the first NSWindow. Registering during `App::new`
                // leaves the macOS event loop alive without ever creating a
                // visible window on current macOS releases.
                crate::native_pinch::install();
                crate::native_swipe::install();
                // The menu bar replaces winit's app menu once the app has
                // finished launching.
                self.install_native_menu();
                if self.glass_capable && self.glass_window.is_none() {
                    // `update` pushes the glass state to this window next.
                    self.glass_window = Some(id);
                }
                self.titlebar_window.get_or_insert(id);
                self.refresh_window_mode_after_native_transition(id)
            }
            Message::WindowOpened(id, size, position) => {
                // A resize or move may already have reported a newer frame.
                // Opening is not a change: nothing is saved.
                self.window_size.get_or_insert(size);
                if let Some(position) = position {
                    self.window_position.get_or_insert(position);
                }
                let mode = self.dispatch_message(Message::RefreshWindowMode(id));
                // macOS fitted the frame to a screen before the window
                // opened; elsewhere the monitor is known only now.
                if cfg!(target_os = "macos") {
                    return mode;
                }
                let monitor = iced::window::monitor_size(id)
                    .map(move |monitor| Message::WindowMonitorSize(id, monitor));
                Task::batch([mode, monitor])
            }
            Message::RefreshWindowModeSettled(id) => self.window_mode_settle_fired(id),
            Message::WindowModeChanged(mode) => {
                self.window_fullscreen = matches!(mode, iced::window::Mode::Fullscreen);
                Task::none()
            }
            Message::TakeScreenshot => {
                self.overlay = Overlay::None;
                let dir = dirs::desktop_dir()
                    .or_else(dirs::home_dir)
                    .unwrap_or_else(|| std::path::PathBuf::from("."));
                let stamp = std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map(|d| d.as_secs())
                    .unwrap_or(0);
                let path = dir.join(format!("rmdv-screenshot-{stamp}.png"));
                self.pending_screenshot = Some((path, None));
                iced::window::latest()
                    .and_then(iced::window::screenshot)
                    .map(Message::ScreenshotCaptured)
            }
            Message::ScreenshotCaptured(shot) => {
                if let Some((path, tx)) = self.pending_screenshot.take() {
                    let saved = image::RgbaImage::from_raw(
                        shot.size.width,
                        shot.size.height,
                        shot.rgba.to_vec(),
                    )
                    .ok_or_else(|| "screenshot buffer size mismatch".to_string())
                    .and_then(|img| {
                        img.save(&path)
                            .map_err(|e| format!("write {}: {e}", path.display()))
                    });
                    match tx {
                        // IPC capture: reply over the socket, no toast.
                        Some(tx) => {
                            let resp = match &saved {
                                Ok(()) => crate::ipc::Response::ok_with(
                                    1,
                                    serde_json::json!({
                                        "path": path.to_string_lossy(),
                                        "width": shot.size.width,
                                        "height": shot.size.height,
                                    }),
                                ),
                                Err(e) => crate::ipc::Response::err(1, e.clone()),
                            };
                            Self::reply(&tx, resp);
                            Task::none()
                        }
                        // Palette capture: surface the result as a toast.
                        None => {
                            let msg = match &saved {
                                Ok(()) => format!(
                                    "Saved screenshot to {}",
                                    path.file_name()
                                        .map(|n| n.to_string_lossy().into_owned())
                                        .unwrap_or_else(|| path.to_string_lossy().into_owned())
                                ),
                                Err(e) => format!("Screenshot failed: {e}"),
                            };
                            if saved.is_ok() {
                                self.show_toast(msg)
                            } else {
                                self.show_error_toast(msg)
                            }
                        }
                    }
                } else {
                    Task::none()
                }
            }
            Message::MindmapCyclePanelWidth => {
                // Open the panel if it was closed so the size change is visible.
                self.mindmap_panel_open = true;
                self.mindmap_panel_drag = None;
                self.mindmap_panel_step = (self.mindmap_panel_step + 1) % MIND_PANEL_FRACS.len();
                self.mindmap_panel_width =
                    mindmap_panel_width_for_step(self.mindmap_panel_step, self.window_size);
                self.refresh_full_mindmap_preview_heights()
            }
            Message::MindmapActivateSelected => match self.mindmap_selected {
                Some(id) => self.update(Message::MindmapActivateNode(id)),
                None => Task::none(),
            },
            Message::MindmapToggleSelected => {
                if let Some(id) = self.mindmap_selected {
                    if self.mindmap_collapsed.contains(&id) {
                        self.mindmap_collapsed.remove(&id);
                    } else {
                        self.mindmap_collapsed.insert(id);
                    }
                    self.invalidate_mindmap_layout();
                }
                Task::none()
            }
            Message::MindmapPanelDragStart(_) => {
                self.mindmap_panel_drag = Some((self.mindmap_panel_width, None));
                Task::none()
            }
            Message::MindmapPanelDragMove(cursor_x) => {
                if let Some((orig_w, anchor)) = self.mindmap_panel_drag {
                    match anchor {
                        None => {
                            self.mindmap_panel_drag = Some((orig_w, Some(cursor_x)));
                        }
                        Some(ax) => {
                            self.mindmap_panel_width = mindmap_panel_width_for_drag(
                                orig_w,
                                ax,
                                cursor_x,
                                self.window_size,
                            );
                        }
                    }
                }
                self.refresh_full_mindmap_preview_heights()
            }
            Message::MindmapPanelResetWidth => {
                self.mindmap_panel_width = MIND_PANEL_DEFAULT;
                self.mindmap_panel_step = 0;
                // The double click's own press started a drag; the button is
                // still down, so end it before jitter drags the width back.
                self.mindmap_panel_drag = None;
                self.refresh_full_mindmap_preview_heights()
            }
            Message::MindmapPanelDragEnd => {
                self.mindmap_panel_drag = None;
                Task::none()
            }
            Message::ToggleMindmapAutocenter => {
                self.mindmap_autocenter = !self.mindmap_autocenter;
                self.prefs.mindmap_autocenter = self.mindmap_autocenter;
                self.save_prefs();
                let label = if self.mindmap_autocenter {
                    "Mindmap auto-center: on"
                } else {
                    "Mindmap auto-center: off"
                };
                self.show_toast(label.into())
            }
            Message::ToggleMindmapScrollPans => {
                self.prefs.mindmap_scroll_pans = !self.prefs.mindmap_scroll_pans;
                self.save_prefs();
                let label = if self.prefs.mindmap_scroll_pans {
                    "Mindmap scroll: pans (pinch or ⌘+scroll zooms)"
                } else {
                    "Mindmap scroll: zooms"
                };
                self.show_toast(label.into())
            }
            Message::EditorAction(action) => self.source_action(action),
            Message::SourceParsed { generation, result } => self.source_parsed(generation, result),
            Message::ConflictKeepMine => self.conflict_keep_mine(),
            Message::ConflictUseDisk => self.conflict_use_disk(),
            Message::DraftDue => self.draft_due(),
            Message::DraftKept(result) => self.draft_kept(result),
            Message::DraftRestore => self.draft_restore(),
            Message::DraftDiscard => self.draft_discard(),
            Message::RevealLocalHistory => self.reveal_local_history(),
            Message::LocalHistoryFailed(e) => {
                self.show_error_toast(format!("Couldn't keep local history: {e}"))
            }
            Message::LinkCompleteMove(by) => self.link_complete_move(by),
            Message::LinkCompleteAccept => self.link_complete_accept(None),
            Message::LinkCompletePick(i) => self.link_complete_accept(Some(i)),
            Message::LinkCompleteDismiss => {
                self.link_complete = None;
                Task::none()
            }
            Message::FocusEditor => iced::widget::operation::focus(Self::editor_id()),
            Message::EditorContextMenu => self.open_editor_context_menu(),
            Message::KeyContextMenu => self.open_key_context_menu(),
            Message::MindmapContextMenu(target) => self.open_mindmap_context_menu(target),
            Message::MindmapCollapseBelow(id) => self.mindmap_collapse_below(id),
            Message::MindmapExpandBelow(id) => self.mindmap_expand_below(id),
            Message::MindmapCopyDataValue(id) => match self.mindmap_data_value(id) {
                Some(value) => self.update(Message::CopyCode(value)),
                None => self.show_toast("No value to copy".into()),
            },
            Message::FullMindmapContextMenu(target) => self.open_full_mindmap_context_menu(target),
            Message::OutlineContextMenu(index) => self.open_outline_context_menu(index),
            Message::VaultHitContextMenu(index) => self.open_vault_hit_context_menu(index),
            Message::FileFinderContextMenu(path) => self.open_file_finder_context_menu(path),
            Message::EditorMenuCut => self.editor_menu_cut(),
            Message::EditorMenuCopy => self.editor_menu_copy(),
            Message::EditorMenuPaste => iced::clipboard::read().map(Message::EditorPasted),
            Message::EditorPasted(text) => self.editor_pasted(text),
            Message::EditorUndo => self.source_undo(false),
            Message::EditorRedo => self.source_undo(true),
            Message::SaveFile => {
                let Some(path) = self.file.clone() else {
                    return Task::none();
                };
                if is_scratch_path(&path) {
                    return self.pick_save_scratch_file(path);
                }
                // The text is not the file's own: never write it back.
                if let Some(view_only) = self.view_only {
                    return self.show_error_toast(view_only.reason().into());
                }
                // WYSIWYG edits still in the debounce belong in this write.
                self.rich_settle_now();
                // A write can race a refresh read even when the visible text
                // is unchanged. Advance ownership before dispatching it so a
                // pre-save read cannot be accepted after this save settles.
                self.bump_file_refresh_generation();
                let text = match self.editor.as_ref() {
                    Some(ed) => ed.text(),
                    None => self.source.clone(),
                };
                let settle = if self.editor.is_some() {
                    self.source_settled(text.clone())
                } else {
                    self.reparse_source();
                    Task::none()
                };
                self.dirty = text != self.saved_source;
                let saved_source = text.clone();
                let prime = self.prime_diagram_cache();
                // A save settles any conflict: the disk text it replaces
                // goes to local history first.
                self.external_conflict = None;
                let history_root = self.history_root.clone();
                self.widen_encoding(&path, &text);
                // The answer is matched to its file; the write knows its
                // place in the order of saves.
                let save = self.rich_begin_save(path.clone());
                self.rich.last_written = Some(saved_source.clone());
                let ticket = crate::doc_save::ticket(&path);
                Task::batch([
                    settle,
                    Task::perform(
                        async move {
                            if let Some(root) = history_root {
                                crate::local_history::keep_replaced(&root, &path, &text)
                                    .map_err(|e| format!("local history: {e}"))?;
                            }
                            // `None`: a newer save is on disk already.
                            ticket
                                .run(|path| crate::doc_save::write(path, &text))
                                .map(|_| ())
                                .map_err(|e| e.to_string())
                        },
                        move |result| Message::FileSaved {
                            result,
                            saved_source,
                            save,
                        },
                    ),
                    prime,
                ])
            }
            Message::FileSaved {
                result: Ok(()),
                saved_source,
                save,
            } if !self.save_answer_is_current(save) => {
                // A save of a file that is no longer open: it wrote, and a
                // newer save (before the switch) wrote after it.
                let _ = self.rich_take_autosave(&saved_source);
                Task::none()
            }
            Message::FileSaved {
                result: Ok(()),
                saved_source,
                ..
            } => {
                let quiet = self.rich_take_autosave(&saved_source);
                let newest = self.save_is_newest(&saved_source);
                // A save the text has moved past (more typing, a newer save,
                // a switch whose open is still loading) leaves the reads and
                // loads begun since alone: the newer save owns them (M5).
                if newest {
                    self.bump_file_refresh_generation();
                    // The file now holds a text of ours: a disk version the
                    // bar offered is gone (D9).
                    self.rich_wrote();
                }
                // An older write may finish after a newer save was queued. Only
                // advance the persisted baseline when this is still the text
                // saved last; otherwise the newer write owns the state.
                // A close confirmed with Save waits on this write.
                let close_waits = self
                    .close_after_save
                    .as_ref()
                    .is_some_and(|pending| pending.text == saved_source);
                if newest {
                    self.saved_source = saved_source;
                    let current = self
                        .editor
                        .as_ref()
                        .map(|ed| ed.text())
                        .unwrap_or_else(|| self.source.clone());
                    self.dirty = current != self.saved_source;
                    self.rich_saved();
                }
                let close = if close_waits {
                    self.close_after_save_settled()
                } else {
                    Task::none()
                };
                if let Some(widened) = self.widened.take() {
                    return Task::batch([self.show_toast(widened), close]);
                }
                // An autosave says nothing; the title's dot goes.
                if quiet {
                    return close;
                }
                Task::batch([self.show_toast("✓ Saved".into()), close])
            }
            Message::FileSaved {
                result: Err(e),
                saved_source,
                save,
            } => {
                let _ = self.rich_take_autosave(&saved_source);
                if !self.save_answer_is_current(save) {
                    // The file is no longer open, and the switch away from
                    // it saved after this write was dispatched.
                    return Task::none();
                }
                self.bump_file_refresh_generation();
                // Keep the guard armed if the failed write is still the active
                // document state. A later save may already have superseded it.
                if self.save_is_newest(&saved_source) {
                    self.dirty = true;
                }
                // The close waiting on a save does not happen.
                self.close_after_save = None;
                let message = format!("save failed: {e}");
                match self.file.clone() {
                    Some(path) => self.set_error_for(message, path),
                    None => self.error = Some(message),
                }
                Task::none()
            }
            Message::OpenImageZoom(url) => {
                let raster_task = match self.image_cache.get(&url) {
                    Some(ImageState::LoadedSvg {
                        bytes,
                        raster: None,
                        ..
                    }) => {
                        let key = url.clone();
                        let bytes = bytes.clone();
                        Some(Task::perform(
                            async move { rasterize_svg(&bytes) },
                            move |res| Message::SvgRasterized(key.clone(), res),
                        ))
                    }
                    None if url.to_ascii_lowercase().ends_with(".svg") => {
                        // Local svg path not yet in cache; load+raster.
                        let key = url.clone();
                        let path = std::path::PathBuf::from(&url);
                        self.image_cache.insert(url.clone(), ImageState::Loading);
                        Some(Task::perform(
                            async move {
                                let bytes =
                                    tokio::fs::read(&path).await.map_err(|e| e.to_string())?;
                                rasterize_svg(&bytes)
                            },
                            move |res| Message::SvgRasterized(key.clone(), res),
                        ))
                    }
                    _ => None,
                };
                self.zoom_url = Some(url);
                self.zoom_diagram = None;
                self.image_zoom_raster = None;
                self.overlay = Overlay::ImageZoom;
                let restore = self.restore_body_scroll();
                match raster_task {
                    Some(t) => Task::batch([restore, t]),
                    None => restore,
                }
            }
            Message::PickerNavigate(p) => {
                if let Some(pk) = self.picker.as_mut() {
                    if p.is_dir() {
                        pk.navigate_to(p.clone());
                        self.overlay_selected = 0;
                        self.list_pointer.settle();
                        // Leaf folder (no subfolders, readable): treat the
                        // navigation as a workspace pick. Saves the user an
                        // extra Space/Enter on dead-end folders.
                        if pk.entries.is_empty() && pk.error.is_none() {
                            let cwd = pk.cwd.clone();
                            self.overlay = Overlay::None;
                            self.picker = None;
                            self.picker_click = PickerClick::Closed;
                            return Task::done(Message::OpenWorkspace(cwd));
                        }
                        self.picker_click = PickerClick::Descended(p);
                    }
                }
                Task::none()
            }
            Message::PickerParent => {
                if let Some(pk) = self.picker.as_mut() {
                    pk.parent();
                    self.overlay_selected = 0;
                    self.list_pointer.settle();
                }
                Task::none()
            }
            Message::PickerHome => {
                if let Some(home) = Picker::home() {
                    if let Some(pk) = self.picker.as_mut() {
                        pk.navigate_to(home);
                    }
                }
                Task::none()
            }
            Message::PickerPointerPress { double } => {
                // Any press consumes the last row click. Only the press that
                // completes a double-click on the folder that click
                // descended into opens it; the rows under the pointer have
                // changed since.
                let click = std::mem::take(&mut self.picker_click);
                if let (true, PickerClick::Descended(folder)) = (double, click) {
                    let still_there = self.overlay == Overlay::FolderPicker
                        && self.picker.as_ref().is_some_and(|pk| pk.cwd == folder);
                    if still_there {
                        // Same close-then-open order as Enter on a folder row.
                        self.overlay = Overlay::None;
                        self.picker = None;
                        return Task::done(Message::OpenWorkspace(folder));
                    }
                }
                Task::none()
            }
            Message::PickerOpenFile(path) => {
                if self.picker.is_some() {
                    self.picker_click = PickerClick::Closed;
                }
                self.overlay = Overlay::None;
                self.picker = None;
                self.cancel_refresh_tracking();
                if let Some(blocked) = self.block_file_open_if_dirty(&path) {
                    return blocked;
                }
                self.invalidate_pending_watcher_reload();
                let parent = path.parent().map(|p| p.to_path_buf());
                if self.full_mindmap.is_some() {
                    // Deliberate picker activation supersedes an IPC open that
                    // was waiting for Full Mindmap to exit.
                    self.pending_ipc_file_open = None;
                    // Preserve the picker contract without synchronously
                    // indexing the file's parent on the UI thread. The file
                    // read starts only after that bounded index is ready. The
                    // workspace helper owns the single outgoing Full
                    // Mindmap checkpoint at this transition boundary.
                    if let Some(parent) = parent {
                        return self.begin_full_mindmap_workspace_load(
                            parent,
                            false,
                            Some(path),
                            false,
                            false,
                            false,
                        );
                    }
                    // With no parent directory to index, this wrapper owns
                    // the single checkpoint before its guarded file read.
                    return self.begin_full_mindmap_open(path);
                }
                // The picker owns this file load rather than routing through
                // `load_file_unless_dirty`; checkpoint the outgoing slot
                // before the generic load can replace it.
                let checkpoint = self.checkpoint_active_tab();
                let load = self.begin_generic_file_load(path);
                if let Some(parent) = parent {
                    Task::batch([checkpoint, Task::done(Message::OpenWorkspace(parent)), load])
                } else {
                    Task::batch([checkpoint, load])
                }
            }
            Message::OverlayQueryChanged(q) => {
                self.overlay_query = q;
                self.overlay_selected = 0;
                // A new list under a still pointer is not motion.
                self.list_pointer.settle();
                if self.overlay == Overlay::ThemePicker {
                    if self.overlay_query.is_empty() {
                        return self.reset_theme_preview_to_origin();
                    }
                    let preview = self.preview_selected_theme();
                    let scroll = iced::widget::operation::scroll_to(
                        Self::overlay_scroll_id(),
                        iced::widget::scrollable::AbsoluteOffset { x: 0.0, y: 0.0 },
                    );
                    return Task::batch([preview, scroll]);
                }
                // The first row is selected, so a scrolled list shows it.
                iced::widget::operation::scroll_to(
                    Self::overlay_scroll_id(),
                    iced::widget::scrollable::AbsoluteOffset { x: 0.0, y: 0.0 },
                )
            }
            Message::OverlayMove(d) => {
                let len = match self.overlay {
                    // Only the rendered rows are reachable.
                    Overlay::FileFinder => self.filtered_files().len().min(FILE_FINDER_ROW_CAP),
                    Overlay::Command => self.filtered_commands().len(),
                    Overlay::ThemePicker => self.filtered_themes().len(),
                    Overlay::FolderPicker => {
                        self.picker.as_ref().map(|p| p.entries.len()).unwrap_or(0)
                    }
                    Overlay::Headings | Overlay::Links => self.filtered_jumps().len(),
                    Overlay::None | Overlay::ImageZoom | Overlay::Shortcuts => 0,
                };
                if len == 0 {
                    return Task::none();
                }
                let next = (self.overlay_selected as isize + d).clamp(0, len as isize - 1);
                self.overlay_selected = next as usize;
                self.list_pointer.settle();
                let scroll = self.scroll_overlay_to_cursor_with_len(len);
                if self.overlay == Overlay::ThemePicker {
                    return Task::batch([self.preview_selected_theme(), scroll]);
                }
                scroll
            }
            Message::OverlayPick(index) => {
                // A row click is Enter on that row.
                self.overlay_selected = index;
                self.update(Message::OverlayConfirm)
            }
            Message::OverlayHover(index) => {
                if self.list_pointer.take_motion() {
                    self.overlay_selected = index;
                    if self.overlay == Overlay::ThemePicker {
                        return self.preview_selected_theme();
                    }
                }
                Task::none()
            }
            Message::OverlayConfirm => match self.overlay {
                Overlay::FileFinder => {
                    let files = self.filtered_files();
                    if let Some((p, _, _)) = files.get(self.overlay_selected).cloned() {
                        self.overlay = Overlay::None;
                        // A pasted folder path opens as the workspace.
                        if p.is_dir() {
                            return self.update(Message::OpenFileFinderPath(p));
                        }
                        return self.open_in_new_tab(p);
                    }
                    Task::none()
                }
                Overlay::Command => {
                    let cmds = self.filtered_commands();
                    if let Some((_, msg, _)) = cmds.get(self.overlay_selected).cloned() {
                        self.overlay = Overlay::None;
                        return Task::done(msg);
                    }
                    Task::none()
                }
                Overlay::ThemePicker => {
                    let themes = self.filtered_themes();
                    if let Some(t) = themes.get(self.overlay_selected).cloned() {
                        self.theme_preview_origin = None;
                        self.overlay = Overlay::None;
                        return Task::done(t.message());
                    }
                    Task::none()
                }
                Overlay::FolderPicker => {
                    if let Some(pk) = self.picker.as_ref() {
                        if let Some(e) = pk.entries.get(self.overlay_selected).cloned() {
                            if e.is_dir {
                                self.overlay = Overlay::None;
                                self.picker = None;
                                return Task::done(Message::OpenWorkspace(e.path));
                            } else if e.is_md {
                                return Task::done(Message::PickerOpenFile(e.path));
                            }
                        }
                    }
                    Task::none()
                }
                Overlay::Headings | Overlay::Links => self.confirm_jump(),
                Overlay::None | Overlay::ImageZoom | Overlay::Shortcuts => Task::none(),
            },
            Message::OverlayDescend => {
                if self.overlay == Overlay::FolderPicker {
                    if let Some(pk) = self.picker.as_mut() {
                        if let Some(e) = pk.entries.get(self.overlay_selected).cloned() {
                            if e.is_dir {
                                pk.navigate_to(e.path);
                                self.overlay_selected = 0;
                                self.list_pointer.settle();
                                // Leaf folder: auto-open as workspace.
                                if pk.entries.is_empty() && pk.error.is_none() {
                                    let cwd = pk.cwd.clone();
                                    self.overlay = Overlay::None;
                                    self.picker = None;
                                    return Task::done(Message::OpenWorkspace(cwd));
                                }
                                return self.scroll_overlay_to_cursor();
                            } else if e.is_md {
                                return Task::done(Message::PickerOpenFile(e.path));
                            }
                        } else if pk.entries.is_empty() && pk.error.is_none() {
                            let cwd = pk.cwd.clone();
                            self.overlay = Overlay::None;
                            self.picker = None;
                            return Task::done(Message::OpenWorkspace(cwd));
                        }
                    }
                }
                Task::none()
            }
            Message::FileLoadCompleted { generation, result } => {
                if generation != self.file_refresh_generation {
                    // Refresh, save, edit, or a newer generic load superseded
                    // this read before it reached the update loop.
                    return Task::none();
                }
                let failed_path = self
                    .generic_load
                    .take()
                    .filter(|(load, _)| *load == generation)
                    .map(|(_, path)| path);
                let failure = result.as_ref().err().cloned();
                let task = self.update(Message::FileLoaded(result));
                if let (Some(error), Some(path)) = (failure, failed_path) {
                    if self.error.as_ref() == Some(&error) {
                        self.set_error_for(error, path);
                    }
                }
                task
            }
            Message::RefreshFileLoaded { request, result } => {
                let current = self.pending_refresh_file.as_ref() == Some(&request)
                    && self
                        .pending_refresh
                        .as_ref()
                        .is_some_and(|refresh| refresh.id == request.id)
                    && self.file.as_deref() == Some(request.path.as_path());
                if !current {
                    // A newer navigation or refresh owns the current file.
                    // This completion must not overwrite it.
                    return Task::none();
                }
                self.pending_refresh_file = None;
                // A draft made while the file was read (review r3 #1).
                let (commit, held) = match self.rich_resolve_src(false) {
                    Err(held) => (held, true),
                    Ok(commit) => (commit, false),
                };
                let skip_reason = if self.dirty || held {
                    Some(FileRefreshSkipReason::UnsavedEdits)
                } else if request.generation != self.file_refresh_generation {
                    Some(FileRefreshSkipReason::DocumentChanged)
                } else {
                    None
                };
                if let Some(reason) = skip_reason {
                    if let Some(refresh) = self.pending_refresh.as_mut() {
                        refresh.file_done = true;
                        refresh.file_skip_reason = Some(reason);
                    }
                    return Task::batch([commit, self.finish_refresh()]);
                }
                match result {
                    Ok((path, source)) if path == request.path => {
                        let load = self.apply_loaded_file(path, source);
                        if let Some(refresh) = self.pending_refresh.as_mut() {
                            refresh.file_done = true;
                        }
                        let toast = self.finish_refresh();
                        Task::batch([load, toast])
                    }
                    Ok((path, _)) => {
                        let error = format!("Loaded unexpected file: {}", path.display());
                        self.error = Some(error.clone());
                        if let Some(refresh) = self.pending_refresh.as_mut() {
                            refresh.file_done = true;
                            refresh.file_error = Some(error);
                        }
                        self.finish_refresh()
                    }
                    Err(error) => {
                        self.error = Some(error.clone());
                        if let Some(refresh) = self.pending_refresh.as_mut() {
                            refresh.file_done = true;
                            refresh.file_error = Some(error);
                        }
                        self.finish_refresh()
                    }
                }
            }
            Message::FileLoaded(Ok((path, src))) => {
                // A draft made while the file was read (review r3 #1).
                let commit = match self.rich_resolve_src(false) {
                    Err(held) => {
                        self.pending_nav = None;
                        self.invalidate_pending_tab_restore();
                        let toast =
                            self.show_unsaved_edits_toast(self.unsaved_edits_open_message());
                        return Task::batch([held, toast]);
                    }
                    Ok(commit) => commit,
                };
                if self.dirty_after_autosave() {
                    // An IPC/link/vault open can queue navigation before its
                    // asynchronous read returns. Do not let that stale target
                    // affect the next successful open after this one is blocked.
                    self.pending_nav = None;
                    self.invalidate_pending_tab_restore();
                    let toast = self.show_unsaved_edits_toast(self.unsaved_edits_open_message());
                    return Task::batch([commit, toast]);
                }
                // Non-refresh loads supersede a refresh transaction. The
                // refresh-owned path calls `apply_loaded_file` directly after
                // validating its own request and therefore keeps its workspace
                // leg alive.
                self.cancel_refresh_tracking();
                Task::batch([commit, self.apply_loaded_file(path, src)])
            }
            Message::DocumentPrepared { generation, result } => {
                self.accept_prepared_document(generation, result)
            }
            Message::CodeColored { generation, spans } => {
                if generation == self.prepare_generation {
                    // A code file's colors are kept from its first drawing.
                    *self.data_colors.borrow_mut() = None;
                    for (index, colors) in spans {
                        if let Some((_, Block::CodeBlock { spans, .. })) = self.ast.get_mut(index) {
                            *spans = colors;
                        }
                    }
                }
                Task::none()
            }
            Message::FileChanged(p) => {
                self.cancel_refresh_tracking();
                self.bump_file_refresh_generation();
                // Not the user's action: a rejected draft stays (review r3
                // new 2).
                let commit = match self.rich_resolve_src(false) {
                    Err(held) => {
                        return Task::batch([
                            held,
                            self.show_toast("External change ignored (unsaved edits)".into()),
                        ]);
                    }
                    Ok(commit) => commit,
                };
                if self.dirty && self.rich_shown() {
                    // WYSIWYG: offer the conflict bar instead (D9).
                    if let Some(task) = self.rich_external_change(&p) {
                        return Task::batch([commit, task]);
                    }
                }
                let p = canonicalize_existing_path(p);
                let Some(request) = self.begin_watcher_reload(p.clone()) else {
                    return commit;
                };
                let reload = Task::perform(load_file(p), move |result| {
                    Message::FileChangedLoaded { request, result }
                });
                Task::batch([commit, reload])
            }
            Message::FileChangedLoaded { request, result } => {
                if !self.watcher_reload_is_current(&request) {
                    return Task::none();
                }
                self.pending_watcher_reload = None;
                // An image was written again: its document reads the same. The
                // old picture stays until the new one is read.
                if let Ok((path, _)) = &result {
                    if is_image_path(Some(path)) && self.file.as_ref() == Some(path) {
                        let key = path.to_string_lossy().into_owned();
                        return self.read_image(key);
                    }
                }
                // Our own save coming back (M5 autosaves often): the text is
                // the one shown; reloading would only reset the view.
                if let Ok((path, source)) = &result {
                    let same_file = *path == request.path && self.file.as_ref() == Some(path);
                    if !self.dirty && same_file && *source == self.saved_source {
                        let shown = match self.editor.as_ref() {
                            Some(ed) => !self.edit_history.differs(ed, source),
                            None => *source == self.source,
                        };
                        if shown {
                            crate::encoding::accept(path, source);
                            return Task::none();
                        }
                    }
                    // Another program's change shows in the source view, unless
                    // the text may not be the file's own: opening it finds out.
                    if !self.dirty
                        && same_file
                        && self.editor.is_some()
                        && !ViewOnly::possible(path, source)
                    {
                        crate::encoding::accept(path, source);
                        return self.source_reload(source.clone());
                    }
                }
                let commit = match self.rich_resolve_src(false) {
                    Err(held) => {
                        return Task::batch([
                            held,
                            self.show_toast("External change ignored (unsaved edits)".into()),
                        ]);
                    }
                    Ok(commit) => commit,
                };
                if self.dirty {
                    // Edits began while the file was read: WYSIWYG uses its
                    // conflict bar (D9); the source view uses the local-history
                    // conflict banner.
                    let task = match result {
                        Ok((path, source)) if path == request.path && self.rich_shown() => {
                            self.update(Message::RichDiskLoaded(Ok((path, source))))
                        }
                        Ok((path, source)) if path == request.path => {
                            self.external_change_while_dirty(path, source)
                        }
                        _ => Task::none(),
                    };
                    return Task::batch([commit, task]);
                }
                match result {
                    Ok((path, source)) if path == request.path => {
                        self.update(Message::FileLoaded(Ok((path, source))))
                    }
                    Ok(_) => Task::none(),
                    Err(error) => self.update(Message::FileLoaded(Err(error))),
                }
            }
            Message::OpenLink(url) => {
                // Split off a `#fragment` suffix (heading anchor).
                let (target, fragment) = match url.split_once('#') {
                    Some((t, f)) => (t, Some(f)),
                    None => (url.as_str(), None),
                };
                // Bare `#fragment`: navigate within the current document.
                if target.is_empty() {
                    if let Some(line) = fragment.and_then(|f| self.fragment_line(f)) {
                        // A jump in the document is a stop, as in a browser.
                        self.record_history();
                        return Task::done(goto_line_message(line));
                    }
                    return Task::none();
                }
                // ⌘-click opens a web link behind rmdv (macOS `open -g`).
                if is_external_link(target) {
                    let background = cfg!(target_os = "macos") && self.primary_modifier_held;
                    self.open_externally(url, background);
                    return Task::none();
                }
                let Some(path) = resolve_image_path(target, self.file.as_deref()) else {
                    // A relative link with no open file to resolve it from.
                    self.open_externally(url, false);
                    return Task::none();
                };
                if !path.exists() {
                    let name = path
                        .file_name()
                        .map(|n| n.to_string_lossy().into_owned())
                        .unwrap_or_else(|| target.to_string());
                    return self.show_toast(format!("File not found: {name}"));
                }
                // A file the sidebar would open: open it in-app, then
                // navigate to the fragment (if any) once it has loaded.
                if link_opens_in_app(&path) && path.is_file() {
                    // `this.md#part` from inside this.md jumps in place,
                    // like a bare `#part`.
                    let same_file = self.file.as_ref().is_some_and(|current| {
                        canonicalize_existing_path(current.clone())
                            == canonicalize_existing_path(path.clone())
                    });
                    if same_file {
                        if let Some(line) = fragment.and_then(|f| self.fragment_line(f)) {
                            self.record_history();
                            return Task::done(goto_line_message(line));
                        }
                    }
                    // ⌘-click opens the file in a new tab (or shows its tab),
                    // as a browser does; a plain click opens it here.
                    if self.primary_modifier_held {
                        let canonical = canonicalize_existing_path(path.clone());
                        let has_tab = self.tabs.position_of(&canonical).is_some();
                        let nav = fragment.map(|f| PendingNav {
                            fragment: Some(f.to_string()),
                            ..Default::default()
                        });
                        if !has_tab {
                            if nav.is_some() {
                                self.pending_nav = nav;
                            }
                            return self.open_in_new_tab(path);
                        }
                        let open = self.open_in_new_tab(path);
                        if let Some(nav) = nav {
                            self.go_there_in_tab(&canonical, nav);
                        }
                        return open;
                    }
                    if let Some(blocked) = self.block_file_open_if_dirty(&path) {
                        return blocked;
                    }
                    if let Some(f) = fragment {
                        self.pending_nav = Some(PendingNav {
                            fragment: Some(f.to_string()),
                            ..Default::default()
                        });
                    }
                    return Task::done(Message::Open(path));
                }
                // A local file rmdv cannot show (a video, a folder): its
                // default app opens it by the resolved path.
                self.open_externally(path.to_string_lossy().into_owned(), false);
                Task::none()
            }
            Message::FileLoaded(Err(e)) => {
                self.cancel_refresh_tracking();
                self.pending_nav = None;
                self.history.pending = None;
                // A failed ⌘-click open leaves no new tab waiting.
                self.pending_new_tab = None;
                self.error = Some(e);
                Task::none()
            }
            Message::ToggleTheme => {
                let next = self.next_theme();
                self.pick_theme(next)
            }
            Message::SetTheme(t) => self.pick_theme(theme::ThemeId::Preset(t)),
            Message::SetCustomTheme(slug) => {
                if self.custom_themes.iter().any(|t| t.slug == slug) {
                    self.pick_theme(theme::ThemeId::Custom(slug))
                } else {
                    Task::none()
                }
            }
            Message::ReloadThemes => {
                let mut errs = Vec::new();
                let mut combined = crate::theme_load::bundled().clone();
                combined.extend(crate::theme_load::discover(&mut errs));
                combined.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
                self.custom_themes = combined;
                if let theme::ThemeId::Custom(slug) = self.theme_id.clone() {
                    if let Some(t) = self.custom_themes.iter().find(|t| t.slug == slug) {
                        let (palette, typography) = (t.palette, t.typography);
                        self.apply_palette(palette);
                        self.set_typography_base(typography);
                    }
                }
                let n = self.custom_themes.len();
                if !errs.is_empty() {
                    self.error = Some(format!("theme load: {}", errs.join("; ")));
                }
                let changed = self.refresh_diagram_theme_id();
                let preview_geometry = self.refresh_full_mindmap_preview_heights();
                let toast =
                    self.show_toast(format!("{n} custom theme{}", if n == 1 { "" } else { "s" }));
                if changed {
                    let preview_assets = self.refresh_full_mindmap_preview_assets_for_theme();
                    Task::batch([
                        toast,
                        preview_geometry,
                        self.prime_diagram_cache(),
                        preview_assets,
                    ])
                } else {
                    Task::batch([toast, preview_geometry])
                }
            }
            Message::ThemeFilesChanged => {
                let mut errs = Vec::new();
                let before = self.custom_themes.len();
                let mut combined = crate::theme_load::bundled().clone();
                combined.extend(crate::theme_load::discover(&mut errs));
                combined.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
                self.custom_themes = combined;
                let after = self.custom_themes.len();
                let active_changed = if let theme::ThemeId::Custom(slug) = self.theme_id.clone() {
                    if let Some(t) = self.custom_themes.iter().find(|t| t.slug == slug) {
                        let (palette, typography) = (t.palette, t.typography);
                        self.apply_palette(palette);
                        self.set_typography_base(typography);
                        true
                    } else {
                        false
                    }
                } else {
                    false
                };
                if !errs.is_empty() {
                    self.error = Some(format!("theme load: {}", errs.join("; ")));
                }
                let toast = if active_changed {
                    self.show_toast("theme reloaded".to_string())
                } else if before != after {
                    self.show_toast(format!(
                        "{after} custom theme{}",
                        if after == 1 { "" } else { "s" }
                    ))
                } else {
                    Task::none()
                };
                let preview_geometry = active_changed
                    .then(|| self.refresh_full_mindmap_preview_heights())
                    .unwrap_or_else(Task::none);
                if active_changed && self.refresh_diagram_theme_id() {
                    let preview_assets = self.refresh_full_mindmap_preview_assets_for_theme();
                    Task::batch([
                        toast,
                        preview_geometry,
                        self.prime_diagram_cache(),
                        preview_assets,
                    ])
                } else {
                    Task::batch([toast, preview_geometry])
                }
            }
            Message::OpenThemesDir => match crate::theme_load::ensure_themes_dir() {
                Ok(dir) => match open::that_detached(&dir) {
                    Ok(()) => self.show_toast("opened themes folder".to_string()),
                    Err(e) => {
                        self.error = Some(format!("open themes folder: {e}"));
                        Task::none()
                    }
                },
                Err(e) => {
                    self.error = Some(format!("themes folder: {e}"));
                    Task::none()
                }
            },
            Message::ToastExpire(id) => {
                if let Some(t) = &self.toast {
                    if t.id == id {
                        self.toast = None;
                    }
                }
                Task::none()
            }
            Message::InstallCli => {
                let install =
                    Task::perform(crate::cli_install::install(), Message::CliInstallFinished);
                Task::batch([self.show_toast("Installing rmdv CLI…".to_string()), install])
            }
            Message::CliInstallFinished(result) => match result {
                Ok(()) => {
                    let location = crate::cli_install::install_path()
                        .map(|path| path.display().to_string())
                        .unwrap_or_else(|| "the user CLI directory".to_string());
                    self.show_toast(format!("rmdv CLI installed in {location}"))
                }
                Err(error) => self.show_toast_with_action(
                    format!("Could not install rmdv CLI: {error}"),
                    Some(ToastAction {
                        label: "Try Again".to_string(),
                        message: Message::InstallCli,
                    }),
                ),
            },
            Message::CheckForUpdate { manual } => self.check_for_update(manual),
            Message::UpdateChecked { manual, result } => self.update_checked(manual, result),
            Message::DismissUpdate => {
                self.update_later = self.pending_update.take().map(|update| update.version);
                Task::none()
            }
            Message::InstallUpdate => {
                // Installing relaunches rmdv, which would drop unsaved edits.
                if self.pending_update.is_some() && self.dirty_after_autosave() {
                    return self.show_unsaved_edits_toast(format!(
                        "unsaved edits in {}; save or discard before installing the update",
                        self.file
                            .as_ref()
                            .map(|p| p.display().to_string())
                            .unwrap_or_default()
                    ));
                }
                if let Some(ready) = &self.pending_update {
                    // apply() relaunches + exits on success; only returns on error.
                    if let Err(e) = crate::update::apply(ready) {
                        self.pending_update = None;
                        return self.show_error_toast(format!("Update failed: {e}"));
                    }
                }
                Task::none()
            }
            Message::ToggleSidebar => {
                self.sidebar_open = !self.sidebar_open;
                self.restore_body_scroll()
            }
            Message::SetSidebarTab(tab) => {
                self.sidebar_tab = tab;
                // ← and → give the arrow keys back to the sidebar.
                self.reader_keys = false;
                Task::none()
            }
            Message::ToggleHidden => {
                let full_active = self.full_mindmap.is_some();
                if !full_active {
                    self.cancel_refresh_tracking();
                }
                self.show_hidden = !self.show_hidden;
                self.prefs.show_hidden = self.show_hidden;
                self.save_prefs();
                let workspace = self.workspace.clone();
                let pending_workspace = self
                    .full_mindmap
                    .as_ref()
                    .and_then(|full| full.pending_workspace_load.clone());
                // Outside Full Mindmap, preserve the existing sidebar behavior.
                // Full Mindmap refreshes its potentially large workspace only
                // through the stale-safe background loader below.
                let folder = if full_active {
                    Task::none()
                } else {
                    self.rescan_folder()
                };
                // If a picker is open, rebuild its view too.
                if let Some(p) = self.picker.as_mut() {
                    p.show_hidden = self.show_hidden;
                    p.refresh();
                }
                if let Some(full) = self.full_mindmap.as_mut() {
                    full.pending_workspace_load = None;
                }
                self.invalidate_full_mindmap_layout();
                let label = if self.show_hidden {
                    "Hidden files: shown".to_string()
                } else {
                    "Hidden files: hidden".to_string()
                };
                let workspace_refresh = if full_active {
                    if let Some(request) = pending_workspace {
                        self.begin_full_mindmap_workspace_load(
                            request.path,
                            request.select_root,
                            request.open_after,
                            request.preserve_navigation,
                            request.return_to_files_after,
                            request.exit_after_refresh,
                        )
                    } else {
                        workspace.map_or_else(Task::none, |path| {
                            self.begin_full_mindmap_workspace_load(
                                path, false, None, true, false, false,
                            )
                        })
                    }
                } else {
                    Task::none()
                };
                Task::batch([folder, workspace_refresh, self.show_toast(label)])
            }
            Message::TreeToggle(p) => {
                if !self.expanded.remove(&p) {
                    self.expanded.insert(p);
                }
                Task::none()
            }
            Message::TreeMove(d) => {
                let Some(root) = &self.workspace_tree else {
                    return Task::none();
                };
                let len =
                    tree::flatten_with_files(root, &self.workspace_sidebar_files, &self.expanded)
                        .len();
                if len == 0 {
                    return Task::none();
                }
                let len_i = len as isize;
                self.tree_cursor = ((self.tree_cursor as isize + d).rem_euclid(len_i)) as usize;
                self.tree_cursor_shown = true;
                self.scroll_tree_to_cursor_with_len(len)
            }
            Message::TreeRowClicked { path, is_dir } => {
                // The second click of a double click: the first already
                // opened the file or toggled the folder. A file's double
                // click also gives the arrow keys to the reader.
                let now = std::time::Instant::now();
                let double = self.tree_last_click.as_ref().is_some_and(|(last, at)| {
                    *last == path && now.duration_since(*at) <= double_click_interval()
                });
                self.tree_last_click = (!double).then(|| (path.clone(), now));
                if double {
                    if !is_dir {
                        self.reader_keys = true;
                        self.tree_opening = None;
                    }
                    return Task::none();
                }
                self.reader_keys = false;
                self.tree_opening =
                    (!is_dir && self.file.as_ref() != Some(&path)).then(|| path.clone());
                if let Some(root) = &self.workspace_tree {
                    let rows = tree::flatten_with_files(
                        root,
                        &self.workspace_sidebar_files,
                        &self.expanded,
                    );
                    if let Some(index) = rows.iter().position(|row| row.node.path() == path) {
                        self.tree_cursor = index;
                    }
                }
                self.tree_cursor_shown = false;
                // Then the row's own action, as before the cursor moved. A
                // file opens in its own tab, or shows the tab it already has
                // (#90).
                self.dispatch_message(if is_dir {
                    Message::TreeToggle(path)
                } else {
                    Message::OpenInNewTab(path)
                })
            }
            Message::TreeActivate => {
                self.tree_cursor_shown = true;
                let Some(root) = &self.workspace_tree else {
                    return Task::none();
                };
                let rows =
                    tree::flatten_with_files(root, &self.workspace_sidebar_files, &self.expanded);
                let Some(r) = rows.get(self.tree_cursor) else {
                    return Task::none();
                };
                if r.node.is_dir() {
                    let p = r.node.path().to_path_buf();
                    if !self.expanded.remove(&p) {
                        self.expanded.insert(p);
                    }
                    Task::none()
                } else {
                    let p = r.node.path().to_path_buf();
                    // Enter opens the file to read it, as a double click.
                    self.reader_keys = true;
                    self.open_in_new_tab(p)
                }
            }
            Message::TreeSpace(dir) => {
                let on_open_file = self.workspace_tree.as_ref().is_some_and(|root| {
                    tree::flatten_with_files(root, &self.workspace_sidebar_files, &self.expanded)
                        .get(self.tree_cursor)
                        .is_some_and(|row| Some(row.node.path()) == self.file.as_deref())
                });
                if on_open_file && self.reader_shows_document() {
                    self.update(Message::ScrollPage(dir))
                } else {
                    self.update(Message::TreeActivate)
                }
            }
            Message::ReaderPressed => {
                self.reader_keys = true;
                Task::none()
            }
            Message::TabReopenClosed => self.reopen_closed_tab(),
            Message::OpenHeadingList => self.open_heading_list(),
            Message::OpenLinkList => self.open_link_list(),
            Message::HeadingStep(dir) => self.step_heading(dir),
            Message::FileStep(dir) => self.step_file(dir),
            Message::OutlineMove(d) => {
                let len = self.outline_sections.len();
                if len == 0 {
                    return Task::none();
                }
                let len_i = len as isize;
                self.outline_cursor =
                    ((self.outline_cursor as isize + d).rem_euclid(len_i)) as usize;
                self.scroll_outline_to_cursor()
            }
            Message::OutlineRowClicked { index, line } => {
                if index < self.outline_sections.len() {
                    self.outline_cursor = index;
                    self.outline_hold = Some(index);
                }
                self.scroll_to_line_top(line)
            }
            Message::OutlineActivate => {
                let Some(s) = self.outline_sections.get(self.outline_cursor) else {
                    return Task::none();
                };
                self.outline_hold = Some(self.outline_cursor);
                self.scroll_to_line_top(s.line)
            }
            Message::OutlineHovered(hovered) => {
                self.outline_hovered = hovered;
                Task::none()
            }
            Message::ScrollToLine(line) => self.scroll_to_line_top(line),
            Message::TreeToggleAtCursor => {
                self.tree_cursor_shown = true;
                let Some(root) = &self.workspace_tree else {
                    return Task::none();
                };
                let rows =
                    tree::flatten_with_files(root, &self.workspace_sidebar_files, &self.expanded);
                let Some(r) = rows.get(self.tree_cursor) else {
                    return Task::none();
                };
                if r.node.is_dir() {
                    let p = r.node.path().to_path_buf();
                    if !self.expanded.remove(&p) {
                        self.expanded.insert(p);
                    }
                }
                Task::none()
            }
            Message::CopyTreePath => {
                self.tree_cursor_shown = true;
                let Some(root) = &self.workspace_tree else {
                    return Task::none();
                };
                let rows =
                    tree::flatten_with_files(root, &self.workspace_sidebar_files, &self.expanded);
                let Some(r) = rows.get(self.tree_cursor) else {
                    return Task::none();
                };
                let path = r.node.path().display().to_string();
                let toast = self.show_toast("Path copied".into());
                Task::batch([iced::clipboard::write::<Message>(path), toast])
            }
            Message::TreeContextMenu(target) => self.open_tree_context_menu(target),
            Message::TreeNewFile(folder) => self.create_tree_item(folder, false),
            Message::TreeNewFolder(folder) => self.create_tree_item(folder, true),
            Message::TreeRenameStart(path) => self.begin_tree_rename(path),
            Message::TreeRenameInput(value) => {
                if let Some(rename) = self.tree_rename.as_mut() {
                    rename.value = value;
                }
                Task::none()
            }
            Message::TreeRenameCommit => self.commit_tree_rename(),
            Message::TreeRenameCancel => {
                self.tree_rename = None;
                Task::none()
            }
            Message::TreeTrash(path) => self.trash_tree_item(path),
            Message::CopyPath(path) => {
                let toast = self.show_toast("Path copied".into());
                Task::batch([iced::clipboard::write::<Message>(path), toast])
            }
            // Only the reader's own column scrolls this way; a mind map
            // panel or a Full Mindmap preview never moves the document.
            Message::ReaderAutoScroll(speed) => {
                self.reader_autoscroll = speed.filter(|_| self.reader_shows_document());
                Task::none()
            }
            Message::ReaderAutoScrollTick => match self.reader_autoscroll {
                Some(dy) if self.reader_shows_document() => iced::widget::operation::scroll_by(
                    Self::scroll_id(),
                    iced::widget::scrollable::AbsoluteOffset { x: 0.0, y: dy },
                ),
                _ => {
                    self.reader_autoscroll = None;
                    Task::none()
                }
            },
            Message::ScrollBy(dy) => self.scroll_body_by(dy),
            Message::ScrollPage(direction) => {
                let height = match self.rich_extent().filter(|_| self.rich_shown()) {
                    Some((_, _, height)) => height,
                    None => self.body_viewport_h(),
                };
                let page = smooth_scroll::page_distance(height);
                self.scroll_body_by(page * direction.signum())
            }
            Message::GlideBodyTo(y, jump) => self.glide_body_to(y, jump),
            Message::JumpAimed(jump, remaining) => {
                let left = self.smooth_scroll.aim(jump, remaining);
                if left == 0.0 {
                    return Task::none();
                }
                self.reader_scroll_expected = true;
                iced::widget::operation::scroll_by(
                    Self::scroll_id(),
                    iced::widget::scrollable::AbsoluteOffset { x: 0.0, y: left },
                )
            }
            Message::SmoothScrollFrame(now) => {
                if !self.reader_shows_document() {
                    self.end_slide();
                    return Task::none();
                }
                if let Some(jump) = self.smooth_scroll.jump().filter(|_| self.rich_shown()) {
                    return self.rich_slide_frame(jump, now);
                }
                if let Some((y, max, _)) = self.rich_extent().filter(|_| self.rich_shown()) {
                    self.smooth_scroll.stop_at_edge(y, max);
                } else if let Some(v) = self.body_viewport.as_ref() {
                    let max = (v.content_bounds().height - v.bounds().height).max(0.0);
                    self.smooth_scroll.stop_at_edge(v.absolute_offset().y, max);
                }
                let jump = self.smooth_scroll.jump();
                let dy = self.smooth_scroll.step(now);
                if dy == 0.0 {
                    return Task::none();
                }
                let step = self.shift_reader(dy);
                match jump {
                    Some(jump) => step.chain(aim_jump(jump)),
                    None => step,
                }
            }
            Message::SmoothScrollStop => {
                self.smooth_scroll.stop();
                if let Some(rd) = self.rich.doc.as_ref() {
                    rd.view.stop_slide();
                }
                Task::none()
            }
            Message::ToggleSmoothScroll => {
                self.prefs.smooth_scroll = !self.prefs.smooth_scroll;
                self.end_slide();
                self.save_prefs();
                self.show_toast(
                    if self.prefs.smooth_scroll {
                        "Smooth scrolling on"
                    } else {
                        "Smooth scrolling off"
                    }
                    .to_string(),
                )
            }
            Message::ScrollToTop => {
                self.smooth_scroll.stop();
                crate::native_swipe::cut_momentum();
                // Pre-position the window so the jump never lands on a spacer.
                // No measure pass: it would anchor against the pre-jump offset.
                let vh = self.body_viewport_h();
                self.virt_window
                    .rebuild(&self.ast, &self.folded, &self.height_cache, 0.0, vh);
                iced::widget::operation::scroll_to(
                    Self::scroll_id(),
                    iced::widget::scrollable::AbsoluteOffset { x: 0.0, y: 0.0 },
                )
            }
            Message::ScrollToBottom => {
                self.smooth_scroll.stop();
                crate::native_swipe::cut_momentum();
                let vh = self.body_viewport_h();
                self.virt_window
                    .rebuild(&self.ast, &self.folded, &self.height_cache, f32::MAX, vh);
                iced::widget::operation::scroll_to(
                    Self::scroll_id(),
                    iced::widget::scrollable::AbsoluteOffset {
                        x: 0.0,
                        y: f32::MAX,
                    },
                )
            }
            Message::ToggleSearch => {
                self.search_open = !self.search_open;
                if !self.search_open {
                    self.close_find();
                    if self.editor.is_some() {
                        // The match stays selected in the source.
                        return iced::widget::operation::focus(Self::editor_id());
                    }
                    self.restore_body_scroll()
                } else {
                    self.search_from_here();
                    Task::batch([
                        iced::widget::operation::focus(Self::search_input_id()),
                        self.restore_body_scroll(),
                    ])
                }
            }
            Message::QueryChanged(q) => {
                self.query = q;
                self.release_match();
                if self.query.is_empty() || self.source.len() < SEARCH_DEBOUNCE_MIN_BYTES {
                    self.rebuild_matches();
                    return self.scroll_to_current_match();
                }
                // Searching a large document takes long enough to stall
                // typing, so wait for a pause in keystrokes.
                self.search_pending = true;
                self.search_generation = self.search_generation.wrapping_add(1);
                let generation = self.search_generation;
                Task::perform(
                    async move {
                        tokio::time::sleep(std::time::Duration::from_millis(SEARCH_DEBOUNCE_MS))
                            .await;
                        generation
                    },
                    Message::SearchDebounced,
                )
            }
            Message::SearchDebounced(generation) => {
                if generation != self.search_generation || !self.search_pending {
                    return Task::none();
                }
                self.rebuild_matches();
                // The bar closed meanwhile: leave the scroll alone.
                if !self.search_open {
                    return Task::none();
                }
                self.scroll_to_current_match()
            }
            Message::NextMatch => {
                self.flush_pending_search();
                if !self.matches.is_empty() {
                    self.match_idx = (self.match_idx + 1) % self.matches.len();
                }
                self.scroll_to_current_match()
            }
            Message::PrevMatch => {
                self.flush_pending_search();
                if !self.matches.is_empty() {
                    self.match_idx = (self.match_idx + self.matches.len() - 1) % self.matches.len();
                }
                self.scroll_to_current_match()
            }
            Message::FindStepClicked(next) => {
                let step = self.update(if next {
                    Message::NextMatch
                } else {
                    Message::PrevMatch
                });
                // The click moved focus to the chevron; typing and Enter
                // belong to the query field.
                Task::batch([
                    step,
                    iced::widget::operation::focus(Self::search_input_id()),
                ])
            }
            Message::TreeScrolled(v) => {
                self.tree_viewport = Some(v);
                self.last_scroll_at = Some(std::time::Instant::now());
                Task::none()
            }
            Message::TabListScrolled(v) => {
                self.tab_list_viewport = Some(v);
                Task::none()
            }
            Message::OutlineScrolled(v) => {
                self.outline_viewport = Some(v);
                self.last_scroll_at = Some(std::time::Instant::now());
                Task::none()
            }
            Message::OverlayScrolled(v) => {
                self.overlay_viewport = Some(v);
                self.last_scroll_at = Some(std::time::Instant::now());
                Task::none()
            }
            Message::VaultScrolled(v) => {
                self.vault_viewport = Some(v);
                self.last_scroll_at = Some(std::time::Instant::now());
                Task::none()
            }
            Message::FullMindmapPreviewScrolled {
                namespace,
                path,
                identity,
                viewport: v,
            } => {
                let valid_identity = self.full_mindmap.as_ref().is_some_and(|full| {
                    let (expected_namespace, expected_path, expected_id) =
                        full_mindmap_preview_scroll_tag(full);
                    expected_namespace == namespace
                        && expected_id == identity
                        && expected_path == path
                });
                if !valid_identity {
                    // A late scroll event from the previous file/Full Mindmap
                    // instance must not seed this preview's viewport offset.
                    return Task::none();
                }
                let bounds_changed = self.full_mindmap.as_ref().is_some_and(|full| {
                    full.preview_viewport
                        .as_ref()
                        .is_some_and(|previous| previous.bounds().size() != v.bounds().size())
                });
                if bounds_changed {
                    if let Some(full) = self.full_mindmap.as_mut() {
                        full.preview_generation = full.preview_generation.wrapping_add(1);
                        full.preview_height_cache.forget_measured();
                        // A viewport-bounds event is itself a geometry
                        // invalidation; do not let sparse corrections from
                        // the old width/height distort the new prefix.
                        full.preview_window.clear_height_adjustments();
                        full.preview_measurement_pending = false;
                        full.preview_measurement_range = None;
                        full.preview_measurement_generation = None;
                    }
                }
                if let Some(full) = self.full_mindmap.as_mut() {
                    full.preview_viewport = Some(v);
                }
                self.last_scroll_at = Some(std::time::Instant::now());
                let needs_rebuild = self.full_mindmap.as_ref().is_some_and(|full| {
                    matches!(full.preview, FullMindmapPreview::Document { .. })
                        && (bounds_changed
                            || full
                                .preview_window
                                .needs_rebuild(Self::full_mindmap_preview_body_offset(full)))
                });
                if !needs_rebuild {
                    return Task::none();
                }
                self.rebuild_full_mindmap_preview_here();
                Task::batch([
                    self.prime_full_mindmap_preview_assets(),
                    self.measure_full_mindmap_preview_heights(),
                ])
            }
            Message::ReaderLaidOut(layout) => {
                let unreported = self
                    .last_file_viewport
                    .filter(|_| self.body_viewport.is_none())
                    .filter(|viewport| layout.matches(viewport));
                match unreported {
                    Some(viewport) => self.update(Message::BodyScrolled(viewport)),
                    None => Task::none(),
                }
            }
            Message::BodyScrolled(v) => {
                // A width change reflows text, invalidating measured heights;
                // any change alters the window padding. Either way the
                // window must be rebuilt around the (possibly new) offset.
                let bounds_changed = self
                    .body_viewport
                    .as_ref()
                    .is_some_and(|p| p.bounds().size() != v.bounds().size());
                let same_content = self
                    .body_viewport
                    .as_ref()
                    .is_some_and(|p| p.content_bounds().size() == v.content_bounds().size());
                // Another width reflows the text: the line being read stays
                // at the top, unless a jump already holds its target.
                let reflowed = self
                    .body_viewport
                    .as_ref()
                    .is_some_and(|p| p.bounds().width != v.bounds().width);
                let kept = if reflowed
                    && self.body_restore.is_none()
                    && self.smooth_scroll.jump().is_none()
                {
                    self.place_now()
                } else {
                    None
                };
                // A wide window can change without the reading column in it.
                let column = |v: &iced::widget::scrollable::Viewport| {
                    self.reading_column_width(v.bounds().width)
                };
                if self
                    .body_viewport
                    .as_ref()
                    .is_some_and(|p| column(p) != column(&v))
                {
                    self.height_cache.forget_measured();
                }
                self.body_viewport = Some(v);
                let expected = std::mem::take(&mut self.reader_scroll_expected);
                let held = self
                    .smooth_scroll
                    .jump()
                    .filter(|_| !self.smooth_scroll.is_active());
                let hold = match (held, kept) {
                    (None, Some(place)) => self.go_to_place(place),
                    (None, None) => Task::none(),
                    // Nothing but the offset changed, and not by the app:
                    // the reader moved on.
                    (Some(_), _) if same_content && !bounds_changed && !expected => {
                        self.smooth_scroll.stop();
                        Task::none()
                    }
                    (Some(jump), _) => aim_jump(jump),
                };
                let content_h = self
                    .body_viewport
                    .as_ref()
                    .map_or(0.0, |v| v.content_bounds().height);
                let unmeasured = self.measured_content_h.is_some_and(|h| h != content_h);
                self.measured_content_h = Some(content_h);
                let now = std::time::Instant::now();
                self.last_scroll_at = Some(now);
                self.reader_scroller.poke(now);
                if self.body_restore.is_none() {
                    // No restore waits on this report: the viewport is
                    // where the reader is.
                    self.history.arriving = None;
                }
                let checkpoint = if self.body_restore.is_some() {
                    Task::none()
                } else {
                    self.checkpoint_active_tab()
                };
                let restore = self.body_restore.and_then(|position| {
                    let max = self
                        .body_viewport
                        .as_ref()
                        .map(|viewport| {
                            (viewport.content_bounds().height - viewport.bounds().height).max(0.0)
                        })
                        .unwrap_or(0.0);
                    if max > 0.0 {
                        self.body_restore = None;
                        Some(match position.place {
                            Some(place) => self.go_to_place(place),
                            None => self.restore_body_position(position.fraction),
                        })
                    } else {
                        None
                    }
                });
                let offset = self.body_offset();
                // A jump can unmount the hovered link's block, and a widget
                // that is gone reports no leave.
                if self
                    .hovered_link
                    .as_ref()
                    .is_some_and(|h| (offset - h.at_offset).abs() > self.body_viewport_h())
                {
                    self.hovered_link = None;
                    self.link_preview = None;
                }
                let anchor = self.nav_anchor.take();
                if bounds_changed || self.virt_window.needs_rebuild(offset) {
                    // A scroll event during an in-flight nav jump comes from
                    // the estimate snap; keep the target materialized for the
                    // precise scroll op instead of windowing the raw offset.
                    match anchor {
                        Some(idx) => self.rebuild_virt_around_block(idx),
                        None => self.rebuild_virt_here(),
                    }
                    // A jump's slide is still the jump: the clicked section stays marked
                    // while the page travels to it.
                    let jumping = anchor.is_some() || self.smooth_scroll.is_sliding();
                    let spy = self.update_outline_spy(jumping);
                    let diagrams = self.prime_diagram_cache();
                    if self.virt_window.active {
                        self.measured_content_h = None;
                    }
                    return Task::batch([
                        checkpoint,
                        hold,
                        restore.unwrap_or_else(Task::none),
                        self.measure_window_heights(),
                        spy,
                        diagrams,
                    ]);
                }
                // A jump's slide is still the jump: the clicked section stays marked
                // while the page travels to it.
                let jumping = anchor.is_some() || self.smooth_scroll.is_sliding();
                let spy = self.update_outline_spy(jumping);
                let diagrams = self.prime_diagram_cache();
                // The page's height changed: some block's did.
                let measure = if unmeasured {
                    self.measure_window_heights()
                } else {
                    Task::none()
                };
                Task::batch([
                    checkpoint,
                    hold,
                    restore.unwrap_or_else(Task::none),
                    measure,
                    spy,
                    diagrams,
                ])
            }
            Message::TableScrolled => {
                self.last_scroll_at = Some(std::time::Instant::now());
                Task::none()
            }
            Message::CopyCode(s) => {
                let toast = self.show_toast("Copied".into());
                Task::batch([iced::clipboard::write::<Message>(s), toast])
            }
            Message::DiagramZoom(hash) => {
                // Only zoom Ready diagrams. We have to scan all theme_id keys
                // because cache may hold a stale entry under an old theme_id;
                // we want the one matching the current palette.
                let key = (hash, self.diagram_theme_id);
                let handle = match self.diagram_cache.peek(&key) {
                    Some(crate::diagram::DiagramState::Ready { inline, .. }) => {
                        Some(inline.clone())
                    }
                    _ => None,
                };
                if let Some(h) = handle {
                    self.image_zoom_raster = rgba_size(&h).map(|base| ZoomRaster::new(key, base));
                    self.zoom_diagram = Some(h);
                    self.zoom_url = None;
                    self.overlay = Overlay::ImageZoom;
                    self.restore_body_scroll()
                } else {
                    Task::none()
                }
            }
            Message::CopyDiagramSource(hash) => {
                let src = self.ast.iter().find_map(|(_, b)| match b {
                    Block::Diagram {
                        hash: h, source, ..
                    } if *h == hash => Some(source.clone()),
                    _ => None,
                });
                match src {
                    Some(s) => {
                        let toast = self.show_toast("Copied".into());
                        Task::batch([iced::clipboard::write::<Message>(s), toast])
                    }
                    None => Task::none(),
                }
            }
            Message::DiagramRendered {
                hash,
                theme_id,
                result,
            } => {
                let key = (hash, theme_id);
                // A slot is free whatever happens to this result; fill it
                // with the next diagram near the viewport (MDV-034).
                let freed = self.diagrams_in_flight.remove(&key);
                // Legacy document diagram completions have no request
                // identity. Keep a Full Mindmap preview's Pending/Ready
                // ownership authoritative for a shared cache key; the
                // preview completion will also refresh its own measurements.
                let preview_pending = self
                    .full_mindmap
                    .as_ref()
                    .is_some_and(|full| full.preview_pending_diagrams.contains_key(&key));
                let preview_has_result = self.full_mindmap.as_ref().is_some_and(|full| {
                    full.preview_asset_diagrams.contains(&key)
                        && self.diagram_cache.peek(&key).is_some_and(|state| {
                            !matches!(state, crate::diagram::DiagramState::Pending)
                        })
                });
                if preview_pending || preview_has_result {
                    return if freed {
                        self.prime_diagram_cache()
                    } else {
                        Task::none()
                    };
                }
                // Drop stale results — theme changed mid-render, or AST
                // re-parsed away the source block.
                if theme_id != self.diagram_theme_id {
                    return if freed {
                        self.prime_diagram_cache()
                    } else {
                        Task::none()
                    };
                }
                let still_present = diagram_hash_present(&self.ast, hash);
                if !still_present {
                    return if freed {
                        self.prime_diagram_cache()
                    } else {
                        Task::none()
                    };
                }
                let state = match result {
                    Ok(out) => {
                        let crate::diagram::RenderOutput { svg, rgba, w, h } = out;
                        let inline = iced::widget::image::Handle::from_rgba(w, h, rgba);
                        crate::diagram::DiagramState::Ready {
                            inline,
                            source_bytes: std::sync::Arc::new(svg),
                            device_w: w,
                        }
                    }
                    Err(msg) => crate::diagram::DiagramState::Err(msg),
                };
                self.diagram_cache.put(key, state);
                let next = if freed {
                    self.prime_diagram_cache()
                } else {
                    Task::none()
                };
                // A Ready diagram replaces its faded-source placeholder with
                // an image of a different height — refresh measured heights.
                Task::batch([self.measure_window_heights(), next])
            }
            Message::FullMindmapPreviewDiagramRendered {
                identity,
                range,
                wave,
                hash,
                theme_id,
                result,
            } => {
                let asset_identity = FullMindmapPreviewAssetIdentity {
                    preview: identity.clone(),
                    range,
                    wave,
                };
                let valid = self.full_mindmap.as_ref().is_some_and(|full| {
                    full.preview_namespace == identity.namespace
                        && full.preview_identity.as_ref() == Some(&identity.request)
                        && matches!(
                            &full.preview,
                            FullMindmapPreview::Document { path, .. }
                                if path == &identity.request.path
                        )
                        && full.preview_window.range == range
                        && full.preview_asset_wave_id == wave
                        && self.diagram_theme_id == theme_id
                });
                let key = (hash, theme_id);
                let owns_pending = self
                    .full_mindmap
                    .as_ref()
                    .and_then(|full| full.preview_pending_diagrams.get(&key))
                    .is_some_and(|owner| owner == &asset_identity);
                if owns_pending {
                    if let Some(full) = self.full_mindmap.as_mut() {
                        full.preview_pending_diagrams.remove(&key);
                    }
                }
                if !valid {
                    if owns_pending
                        && matches!(
                            self.diagram_cache.peek(&key),
                            Some(crate::diagram::DiagramState::Pending)
                        )
                    {
                        self.diagram_cache.remove(&key);
                    }
                    return Task::none();
                }
                // A duplicate/current-identity completion that no longer
                // owns the Pending sentinel cannot overwrite a newer Ready
                // or Err result in the shared cache.
                if !owns_pending {
                    return Task::none();
                }
                let state = match result {
                    Ok(out) => {
                        let crate::diagram::RenderOutput { svg, rgba, w, h } = out;
                        crate::diagram::DiagramState::Ready {
                            inline: iced::widget::image::Handle::from_rgba(w, h, rgba),
                            source_bytes: std::sync::Arc::new(svg),
                            device_w: w,
                        }
                    }
                    Err(msg) => crate::diagram::DiagramState::Err(msg),
                };
                self.diagram_cache.put(key, state);
                // A shared cache result can affect both panels. Keep the
                // preview lane's identity check above, then refresh whichever
                // document layout is currently visible as well.
                let assets = self.prime_full_mindmap_preview_assets();
                Task::batch([
                    assets,
                    self.measure_full_mindmap_preview_heights(),
                    self.measure_window_heights(),
                ])
            }
            Message::SidebarDragStart => {
                self.sidebar_drag = Some(self.sidebar_width);
                Task::none()
            }
            Message::SidebarDragMove(x) => {
                let Some(start) = self.sidebar_drag else {
                    return Task::none();
                };
                if x < SIDEBAR_COLLAPSE_X {
                    // Past the minimum: the sidebar collapses and keeps the
                    // width it had before the drag for the next opening.
                    if !self.sidebar_open {
                        return Task::none();
                    }
                    self.sidebar_open = false;
                    self.sidebar_width = start;
                    return self.restore_body_scroll();
                }
                self.sidebar_width = x.clamp(SIDEBAR_MIN, SIDEBAR_MAX);
                if self.sidebar_open {
                    return Task::none();
                }
                // Dragged back out during the same drag.
                self.sidebar_open = true;
                self.restore_body_scroll()
            }
            Message::SidebarDragEnd => {
                if self.sidebar_drag.take().is_some() {
                    self.save_sidebar_width();
                }
                Task::none()
            }
            Message::SidebarResetWidth => {
                self.sidebar_width = SIDEBAR_WIDTH;
                // The double click's own press started a drag; end it before
                // jitter drags the width back.
                self.sidebar_drag = None;
                self.save_sidebar_width();
                Task::none()
            }
            Message::ReaderScrollbarHover(hovered) => {
                self.reader_scroller
                    .set_hovered(hovered, std::time::Instant::now());
                Task::none()
            }
            Message::CopyBlockSource(source, key) => {
                self.copy_flash_seq = self.copy_flash_seq.wrapping_add(1);
                let seq = self.copy_flash_seq;
                self.copy_flash = Some((seq, key));
                // One timer per copy; nothing ticks while the check shows.
                Task::batch([
                    iced::clipboard::write::<Message>(source),
                    Task::perform(async { tokio::time::sleep(COPY_FLASH).await }, move |_| {
                        Message::CopyFlashEnd(seq)
                    }),
                ])
            }
            Message::CopyFlashEnd(seq) => {
                if self.copy_flash.as_ref().is_some_and(|(s, _)| *s == seq) {
                    self.copy_flash = None;
                }
                Task::none()
            }
            Message::ScrollerTick => {
                self.reader_scroller.tick(std::time::Instant::now());
                if let Some(t) = self.last_scroll_at {
                    if t.elapsed() >= std::time::Duration::from_millis(SCROLLER_FADE_MS) {
                        self.last_scroll_at = None;
                    }
                }
                Task::none()
            }
            Message::RestoreBodyScroll(y) => {
                self.smooth_scroll.stop();
                iced::widget::operation::scroll_to(
                    Self::scroll_id(),
                    iced::widget::scrollable::AbsoluteOffset { x: 0.0, y },
                )
            }
            Message::BlockHeightsMeasured(measured, at_offset) => {
                let body_off = self.body_offset();
                // Compensation is anchored to the offset the measurement was
                // dispatched at; if the viewport moved since (nav jump, user
                // scroll), a scroll_by would fight that movement — skip it.
                let offset_stable = (body_off - at_offset).abs() <= 1.0;
                let (s, e) = self.virt_window.range;
                let mut by_id: HashMap<crate::ast::BlockId, usize> = HashMap::new();
                for (k, &i) in self.virt_window.display
                    [s.min(self.virt_window.display.len())..e.min(self.virt_window.display.len())]
                    .iter()
                    .enumerate()
                {
                    if let Some((bid, _)) = self.ast.get(i) {
                        by_id.insert(*bid, s + k);
                    }
                }
                let mut delta_above = 0.0f32;
                let mut any = false;
                // Where every block is laid out, an estimate never held a
                // place on the page: only a block that changed moves it.
                let spaced = self.virt_window.active;
                for (bid, h) in measured {
                    let Some(&dpos) = by_id.get(&bid) else {
                        continue;
                    };
                    let old = self.virt_window.block_height(dpos);
                    if (h - old).abs() <= 0.5 {
                        continue;
                    }
                    any = true;
                    // Estimate error in blocks fully above the viewport shifts
                    // everything on screen once corrected; track it so the
                    // offset can be compensated (scroll anchoring).
                    if (spaced || self.height_cache.is_measured(bid))
                        && self.virt_window.block_top(dpos) + old <= body_off
                    {
                        delta_above += h - old;
                    }
                    self.height_cache.set_measured(bid, h);
                }
                if !any {
                    return Task::none();
                }
                self.rebuild_virt_here();
                // The place and the section at the top are known only now.
                let settled = if self.body_restore.is_none() {
                    let jumping = self.smooth_scroll.is_sliding();
                    Task::batch([
                        self.checkpoint_active_tab(),
                        self.update_outline_spy(jumping),
                    ])
                } else {
                    Task::none()
                };
                // A jump holds its own target in place.
                let held = self.smooth_scroll.jump().is_some();
                if offset_stable && !held && delta_above.abs() > 0.5 {
                    let shift = iced::widget::operation::scroll_by(
                        Self::scroll_id(),
                        iced::widget::scrollable::AbsoluteOffset {
                            x: 0.0,
                            y: delta_above,
                        },
                    );
                    return Task::batch([settled, shift]);
                }
                settled
            }
            Message::ReaderRowsShifted(dy) => {
                self.reader_scroll_expected = true;
                iced::widget::operation::scroll_by(
                    Self::scroll_id(),
                    iced::widget::scrollable::AbsoluteOffset { x: 0.0, y: dy },
                )
            }
            Message::ReaderTopLine(top) => {
                self.top_line = top;
                self.checkpoint_active_tab()
            }
            Message::IpcCurrentRead(id, tx, top) => {
                self.answer_current(id, &tx, top);
                Task::none()
            }
            Message::FullMindmapPreviewBlockHeightsMeasured {
                path,
                namespace,
                identity,
                generation,
                measured,
                at_offset,
            } => {
                let valid = self.full_mindmap.as_ref().is_some_and(|full| {
                    full.preview_namespace == namespace
                        && full
                            .preview_identity
                            .as_ref()
                            .is_some_and(|request| request.id == identity && request.path == path)
                        && full.preview_generation == generation
                        && matches!(
                            full.selected.as_ref(),
                            Some(WorkspaceNodeId::File(selected)) if selected == &path
                        )
                        && matches!(
                            &full.preview,
                            FullMindmapPreview::Document { path: preview_path, .. }
                                if preview_path == &path
                        )
                });
                if !valid {
                    // Geometry/theme changes invalidate an operation without
                    // invalidating the preview identity. Only the exact
                    // request+generation that owns the coalescing slot may
                    // release it. In particular, an old g1 result cannot
                    // clear a newer g2 operation that has already replaced
                    // the slot.
                    let owns_slot = self.full_mindmap.as_ref().is_some_and(|full| {
                        full.preview_measurement_pending
                            && full.preview_measurement_generation == Some(generation)
                            && full.preview_namespace == namespace
                            && full.preview_identity.as_ref().is_some_and(|request| {
                                request.id == identity && request.path == path
                            })
                    });
                    if owns_slot {
                        if let Some(full) = self.full_mindmap.as_mut() {
                            full.preview_measurement_pending = false;
                            full.preview_measurement_range = None;
                            full.preview_measurement_generation = None;
                        }
                        self.rebuild_full_mindmap_preview_here();
                        return Task::batch([
                            self.prime_full_mindmap_preview_assets(),
                            self.measure_full_mindmap_preview_heights(),
                        ]);
                    }
                    // The panel was reset or a newer file owns the viewport;
                    // this result must not touch either preview state.
                    return Task::none();
                }
                if let Some(full) = self.full_mindmap.as_mut() {
                    full.preview_measurement_pending = false;
                    full.preview_measurement_generation = None;
                }
                let body_off = self
                    .full_mindmap
                    .as_ref()
                    .map(Self::full_mindmap_preview_body_offset)
                    .unwrap_or(0.0);
                let offset_stable = (body_off - at_offset).abs() <= 1.0;
                let mut delta_above = 0.0f32;
                let mut any = false;
                let mut range_changed = false;
                if let Some(full) = self.full_mindmap.as_mut() {
                    range_changed =
                        full.preview_measurement_range.take() != Some(full.preview_window.range);
                    let (start, end) = full.preview_window.range;
                    let display = full.preview_window.display.clone();
                    let blocks = match &full.preview {
                        FullMindmapPreview::Document { blocks, .. } => blocks,
                        _ => return Task::none(),
                    };
                    let mut by_id: HashMap<crate::ast::BlockId, usize> = HashMap::new();
                    for (offset, &idx) in display[start.min(display.len())..end.min(display.len())]
                        .iter()
                        .enumerate()
                    {
                        if let Some((id, _)) = blocks.get(idx) {
                            by_id.insert(*id, start + offset);
                        }
                    }
                    for (id, height) in measured {
                        let Some(&dpos) = by_id.get(&id) else {
                            continue;
                        };
                        if !height.is_finite() || height <= 0.0 {
                            continue;
                        }
                        let old = full.preview_window.block_height(dpos);
                        // Record every finite layout result even when it is
                        // already close to the estimate; otherwise an
                        // accurate estimate is repeatedly redispatched after
                        // each window rebuild.
                        full.preview_height_cache.set_measured(id, height);
                        if (height - old).abs() <= 0.5 {
                            continue;
                        }
                        any = true;
                        if full.preview_window.block_top(dpos) + old <= body_off {
                            delta_above += height - old;
                        }
                        full.preview_window.apply_height_delta(dpos, height - old);
                    }
                }
                if !any {
                    return if range_changed {
                        // The operation completed for an older materialized
                        // range while the viewport moved. Re-measure the
                        // current range once; the pending guard prevents a
                        // completion loop when the widget tree has no IDs.
                        Task::batch([
                            self.prime_full_mindmap_preview_assets(),
                            self.measure_full_mindmap_preview_heights(),
                        ])
                    } else {
                        Task::none()
                    };
                }
                self.rebuild_full_mindmap_preview_here();
                let assets = self.prime_full_mindmap_preview_assets();
                let followup = if range_changed {
                    self.measure_full_mindmap_preview_heights()
                } else {
                    Task::none()
                };
                if offset_stable && delta_above.abs() > 0.5 {
                    let scroll = iced::widget::operation::scroll_by(
                        Self::full_mindmap_preview_scroll_id(),
                        iced::widget::scrollable::AbsoluteOffset {
                            x: 0.0,
                            y: delta_above,
                        },
                    );
                    return Task::batch([assets, scroll, followup]);
                }
                Task::batch([assets, followup])
            }
            Message::LinkHovered(url, source) => {
                let mut label =
                    link_destination_label(&url, self.file.as_deref(), self.workspace.as_deref());
                if self.broken_links.contains(&url) {
                    label = format!("Not found: {label}");
                }
                let preview = self.begin_link_preview(&url);
                self.hovered_link = Some(HoveredLink {
                    url,
                    label,
                    source,
                    at_offset: self.body_offset(),
                });
                preview
            }
            Message::LinkPreviewDue(token) => self.load_link_preview(token),
            Message::LinkPreviewReady(token, url, preview) => {
                self.finish_link_preview(token, url, preview);
                Task::none()
            }
            Message::ToggleLinkPreviews => {
                self.prefs.link_previews = !self.prefs.link_previews;
                self.link_preview = None;
                self.save_prefs();
                self.show_toast(
                    if self.prefs.link_previews {
                        "Link previews on"
                    } else {
                        "Link previews off"
                    }
                    .to_string(),
                )
            }
            Message::LinkLeft(url, source) => {
                // Moving straight from one link to another can report the
                // new link's enter before the old one's leave, even when
                // both links go to the same place.
                if self
                    .hovered_link
                    .as_ref()
                    .is_some_and(|h| h.url == url && h.source == source)
                {
                    self.hovered_link = None;
                }
                Task::none()
            }
            Message::Noop
            | Message::Rich(_)
            | Message::RichLinkInput(_)
            | Message::RichLinkSubmit
            | Message::RichLinkCancel
            | Message::RichLinkOpen
            | Message::RichLinkRemove
            | Message::RichCodeCopy
            | Message::RichLangOpen
            | Message::RichLangInput(_)
            | Message::RichLangMove(_)
            | Message::RichLangHover(_)
            | Message::RichLangPick(_)
            | Message::RichLangSubmit
            | Message::RichLangCancel
            | Message::RichSrcAction(_)
            | Message::RichSrcFlush(_)
            | Message::RichSrcClose
            | Message::RichSrcOpen(_)
            | Message::RichSrcUndo(_)
            | Message::RichSettle(_)
            | Message::RichAutosave(_)
            | Message::RichEnter
            | Message::RichKeepMine
            | Message::RichLoadDisk
            | Message::RichDiskLoaded(_)
            | Message::RichDiskRead(..)
            | Message::RichCopyAsMarkdown
            | Message::RichBlockOp(_)
            | Message::RichContextCopy
            | Message::RichContextCut
            | Message::RichContextPaste
            | Message::RichMenuPaste
            | Message::RichDropGathered
            | Message::RichContextInsert(_)
            | Message::RichMenuInsert(_)
            | Message::RichFilesPicked(..)
            | Message::RichFilesPlaced(_)
            | Message::RichPasteText(..)
            | Message::RichContextSelectAll
            | Message::RichSlashSelect(_)
            | Message::RichSlashHover(_)
            | Message::RichSelectionToolbarShow(_)
            | Message::RichSelectionOp(_) => Task::none(),
            // Handled by `context_menu_message` above.
            Message::PointerRightPress(_)
            | Message::ContextMenuHover(..)
            | Message::ContextMenuSubOpen
            | Message::ContextMenuSubClose
            | Message::ContextMenuSubHover(..)
            | Message::ContextMenuSubChoose(_)
            | Message::ContextMenuMove(_)
            | Message::ContextMenuActivate
            | Message::ContextMenuChoose(_)
            | Message::ContextMenuClose => Task::none(),
            Message::Changes(message) => self.changes_message(message),
            Message::ToggleAutoFocusOnNav => {
                self.prefs.auto_focus_on_nav = !self.prefs.auto_focus_on_nav;
                self.save_prefs();
                let state = if self.prefs.auto_focus_on_nav {
                    "on"
                } else {
                    "off"
                };
                return self.show_toast(format!("Auto-focus on agent nav: {state}"));
            }
            Message::Ipc(req, tx) => self.handle_ipc(req, tx),
        }
    }
}
