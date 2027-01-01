//! The application message enum.

use super::*;

#[derive(Debug, Clone)]
pub enum Message {
    Open(PathBuf),
    /// File-finder activation. Full Mindmap Mode intercepts this narrow path
    /// so fallback opens retain its async dirty-file safety contract.
    OpenFileFinderPath(PathBuf),
    /// A file or folder from outside rmdv: Finder, a drop on the window. A
    /// file opens in a new tab once tabs exist (#90).
    OpenExternalPath(PathBuf),
    OpenWorkspace(PathBuf),
    OpenFolderPicker,
    OpenFileFinder,
    OpenCommandPalette,
    OpenThemePicker,
    OpenVaultSearch,
    Refresh,
    RevealFileInFinder,
    /// Export the open document as a self-contained HTML file beside it,
    /// in the current theme.
    ExportHtml,
    /// The export worker finished: the written file, or why it failed.
    ExportHtmlDone(Result<PathBuf, String>),
    /// Save the open document as a PDF beside it, or show the print dialog
    /// where no installed browser can make one.
    ExportPdf,
    /// Open the print dialog for the open document, in the browser.
    PrintDocument,
    /// The PDF or print worker finished.
    PrintDone(Result<Printed, String>),
    /// Open a file in its default app (an exported page in the browser).
    OpenWithDefaultApp(PathBuf),
    /// The open file, in the app the system opens such files with.
    OpenFileInDefaultApp,
    /// Turn offline mode on or off (no remote images, no update check).
    ToggleOffline,
    /// Reveal this path (or its nearest existing folder) in Finder.
    RevealPath(PathBuf),
    /// Close the error card and show what is beneath it.
    DismissError,
    /// A welcome-page row whose command acts on an open document: say why it
    /// does nothing yet.
    WelcomeNeedsFile,
    CopyFilePath,
    VaultQueryChanged(String),
    /// The vault page's clear button: empty the query and focus the field.
    VaultQueryClear,
    /// Search for the current query now, without waiting for a typing pause.
    VaultRunSearch,
    /// Enter in the vault page: open the hit, or search now if the results
    /// shown are not for the current query yet.
    VaultEnter,
    VaultSearchDone(crate::vault_search::VaultResults),
    VaultMove(isize),
    /// Pointer motion over a vault hit (visible-match index); gated like
    /// [`Message::OverlayHover`].
    VaultHover(usize),
    /// Pointer position over an overlay list or the vault results. A changed
    /// position is real motion; row hovers caused by scrolling under a still
    /// pointer arrive without one.
    ListPointerMoved(iced::Point),
    VaultOpenSelected,
    VaultOpenHit(usize),
    /// Open a vault hit by its file and line: a context menu's Open, which
    /// must not follow a result list that a newer search replaced.
    VaultOpenHitAt {
        path: PathBuf,
        line: u32,
    },
    VaultToggleFile(PathBuf),
    /// Show a file's further hits, or only its best ones again.
    VaultToggleMore(PathBuf),
    /// [`Message::VaultToggleMore`] for the file the cursor is in (Tab).
    VaultToggleMoreSelected,
    VaultClose,
    /// Apply a measured absolute scroll offset to the vault results page.
    VaultScrollTo(f32),
    ToggleShortcuts,
    /// A shortcut-sheet row click: close the sheet, then run the row's
    /// action.
    ShortcutSheetRun(Box<Message>),
    /// Switch to tab `index` (a tab row click, ⌘1–9).
    TabActivate(usize),
    /// Close tab `index` (its × button, a middle click).
    TabClose(usize),
    /// ⌘W: close the active tab; with one tab, close the window.
    TabCloseActive,
    /// ⌘⇧T: open the tab closed last again.
    TabReopenClosed,
    /// ⌘⇧O: pick a heading of the open document.
    OpenHeadingList,
    /// `f`: pick a link of the open document.
    OpenLinkList,
    /// `]` / `[`: the next (1) or previous (-1) heading.
    HeadingStep(i8),
    /// `}` / `{`: the next (1) or previous (-1) file of the folder.
    FileStep(i8),
    /// A press in the reader: it takes the keys the sidebar had.
    ReaderPressed,
    /// ⌘⇧W: close the window.
    CloseWindowFromKeys,
    /// ⌘⇧[ / ⌘⇧]: the previous or next tab, wrapping around.
    TabCycle(i8),
    /// A file from the tree or ⌘P: open it in a new tab, or show its tab.
    OpenInNewTab(PathBuf),
    /// The primary modifier (⌘ on macOS, Ctrl elsewhere) was pressed or
    /// released.
    PrimaryModifier(bool),
    /// Debounced persistence generation for tab position checkpoints.
    TabsPersist(u64),
    /// Go Back or Forward in navigation history (⌘[ ⌘], the mouse side
    /// buttons, the toolbar chevrons, the palette).
    HistoryGo(HistoryDir),
    /// Internal handoff after a Full Mindmap exit that a tab switch waited
    /// for.
    TabRestorePending,
    /// Identity-bearing file read for a tab switch.
    TabFileLoaded {
        generation: u64,
        index: usize,
        result: Result<(PathBuf, String), String>,
    },
    CloseOverlay,
    /// A right press anywhere in the window, in window coordinates. A
    /// context menu that a widget opens on the same press appears here.
    PointerRightPress(iced::Point),
    /// Pointer motion over a context menu item, with the pointer's position
    /// in the menu; it highlights the item only after real pointer motion
    /// (a changed position, see [`Message::ListPointerMoved`]).
    ContextMenuHover(usize, iced::Point),
    /// Move into an open submenu on the highlighted item (`ArrowRight`).
    ContextMenuSubOpen,
    /// Close an open submenu (`ArrowLeft`).
    ContextMenuSubClose,
    /// Pointer motion over a submenu item.
    ContextMenuSubHover(usize, iced::Point),
    /// A click on a submenu item: close the menu, then run the item.
    ContextMenuSubChoose(usize),
    /// Up or Down in the open context menu: the next enabled item.
    ContextMenuMove(isize),
    /// Enter in the open context menu: choose the highlighted item.
    ContextMenuActivate,
    /// A click on a context menu item: close the menu, then run the item.
    ContextMenuChoose(usize),
    /// Close the context menu without choosing (Esc, a press outside it).
    ContextMenuClose,
    PickerNavigate(PathBuf),
    PickerParent,
    PickerHome,
    /// A left press while the folder picker watches presses (it is open, or
    /// a row click just closed it); `double` when the press completes a
    /// double-click.
    PickerPointerPress {
        double: bool,
    },
    /// Picker chose a file: open it AND select its parent as workspace.
    PickerOpenFile(PathBuf),
    OverlayQueryChanged(String),
    /// An overlay query field's clear button: empty the query and focus
    /// the field.
    OverlayQueryClear,
    OverlayMove(isize),
    OverlayConfirm,
    /// Pointer click on a palette or theme row: select it, then confirm
    /// exactly as Enter does.
    OverlayPick(usize),
    /// Pointer motion over an overlay list row. Moves the keyboard selection
    /// only after real pointer motion (see [`Message::ListPointerMoved`]).
    OverlayHover(usize),
    OverlayDescend,
    FileLoaded(Result<(PathBuf, String), String>),
    /// A large file parsed and highlighted on a worker (MDV-032); applied
    /// only while `generation` is still the latest.
    DocumentPrepared {
        generation: u64,
        result: PreparedDocument,
    },
    /// Colors of the open document's long code blocks, by block index, worked
    /// out after its text was shown.
    CodeColored {
        generation: u64,
        spans: Vec<(usize, Vec<crate::ast::HlSpan>)>,
    },
    FileLoadCompleted {
        generation: u64,
        result: Result<(PathBuf, String), String>,
    },
    RefreshFileLoaded {
        request: PendingRefreshFile,
        result: Result<(PathBuf, String), String>,
    },
    /// The scan of the opened folder took longer than the interface waits.
    FolderScanned {
        request: PendingFolderScan,
        result: Result<tree::WorkspaceSnapshot, String>,
    },
    RefreshWorkspaceLoaded {
        request: PendingRefreshWorkspace,
        result: Result<(PathBuf, tree::WorkspaceSnapshot), String>,
    },
    /// Dedicated scan of an expanded sidebar folder the workspace-wide budget
    /// stopped at. `epoch` drops results from a replaced workspace snapshot.
    SidebarFolderScanned {
        epoch: u64,
        folder: PathBuf,
        result: Result<(PathBuf, tree::WorkspaceSnapshot), String>,
    },
    FileChanged(PathBuf),
    /// Identity-bearing completion for a file watcher reload. A watcher read
    /// must not share the generic navigation completion path: an explicit
    /// tab/manual open may own the reader by the time it finishes.
    FileChangedLoaded {
        request: PendingWatcherReload,
        result: Result<(PathBuf, String), String>,
    },
    CheckClipboardCopy(String),
    ClipboardCopyChecked {
        expected: String,
        actual: Option<String>,
    },
    OpenLink(String),
    /// The pointer entered a link: its destination, and the widget that
    /// holds it (two widgets can hold the same destination). Sent once
    /// per link.
    LinkHovered(String, u64),
    /// The pointer left that link of that widget.
    LinkLeft(String, u64),
    /// The pointer rested on a link long enough: load its preview if this
    /// hover (by token) is still the current one.
    LinkPreviewDue(u64),
    /// A link preview loaded (or could not be): token, URL, preview.
    LinkPreviewReady(u64, String, Option<crate::link_preview::LinkPreview>),
    /// Settings → Link previews.
    ToggleLinkPreviews,
    ToggleTheme,
    SetTheme(ThemePreset),
    SetCustomTheme(String),
    /// Settings → Match system appearance.
    ToggleMatchSystem,
    /// The theme (by slug) for the system mode that is not on now.
    SetSystemTheme(String),
    /// The system's appearance, accent, or Accessibility display options
    /// changed.
    SystemLookChanged,
    ReloadThemes,
    ThemeFilesChanged,
    OpenThemesDir,
    ToggleSidebar,
    SetSidebarTab(SidebarTab),
    /// Toggle visibility of dot-prefixed entries in tree + picker.
    ToggleHidden,
    TreeToggle(PathBuf),
    /// A pointer click on a file-tree row: moves the tree cursor there, then
    /// opens the file or toggles the folder.
    TreeRowClicked {
        path: PathBuf,
        is_dir: bool,
    },
    /// A pointer click on an outline row: moves the outline cursor there,
    /// then scrolls to the heading's line.
    OutlineRowClicked {
        index: usize,
        line: u32,
    },
    TreeMove(isize),
    TreeActivate,
    /// Space (1) or Shift-Space (-1) while the tree has the keys: a page of
    /// the reader when the tree cursor is on the open file, else as Enter.
    TreeSpace(f32),
    OutlineMove(isize),
    OutlineActivate,
    /// The pointer entered (true) or left (false) the outline list.
    OutlineHovered(bool),
    ScrollToLine(u32),
    TreeToggleAtCursor,
    CopyTreePath,
    /// The file tree's context menu: a right press on a row (`Some((path,
    /// is_dir))`) or on the empty tree space, the workspace root (`None`).
    TreeContextMenu(Option<(PathBuf, bool)>),
    /// Copy this text (a path) to the clipboard.
    CopyPath(String),
    /// Create "Untitled.md" (or the next free "Untitled N.md") in this
    /// folder, then rename it in place.
    TreeNewFile(PathBuf),
    /// Create "Untitled Folder" (or the next free one) in this folder, then
    /// rename it in place.
    TreeNewFolder(PathBuf),
    /// Start renaming this file tree row in place.
    TreeRenameStart(PathBuf),
    /// The name typed in the rename field.
    TreeRenameInput(String),
    /// Enter in the rename field: rename the file or folder.
    TreeRenameCommit,
    /// Esc, or a press outside the rename field: keep the old name.
    TreeRenameCancel,
    /// Move this file or folder to the system Trash.
    TreeTrash(PathBuf),
    /// Scroll the reader by this many pixels; eased when smooth scrolling
    /// is on.
    ScrollBy(f32),
    /// Space / Page Down (1) or Shift-Space / Page Up (-1): a page of the
    /// reader's height.
    ScrollPage(f32),
    /// Scroll the reader to this absolute offset; eased when smooth
    /// scrolling is on. Jumps (outline, goto, find) land with this.
    GlideBodyTo(f32, super::scroll_tasks::Jump),
    /// How far a sliding jump still has to go, measured from the laid-out
    /// page.
    JumpAimed(super::scroll_tasks::Jump, f32),
    /// The reader's top line, read off the page after a scroll came to rest.
    ReaderTopLine(Option<super::scroll_tasks::TopLine>),
    /// The same for a waiting `rmdv current`: its request id and reply.
    IpcCurrentRead(
        u64,
        std::sync::Arc<
            std::sync::Mutex<Option<iced::futures::channel::oneshot::Sender<crate::ipc::Response>>>,
        >,
        Option<super::scroll_tasks::TopLine>,
    ),
    /// A frame of an eased scroll.
    SmoothScrollFrame(std::time::Instant),
    /// The pointer took over (a wheel or a press): end the eased scroll.
    SmoothScrollStop,
    /// Settings → Smooth scrolling.
    ToggleSmoothScroll,
    /// A reader selection drag is past the top (negative) or bottom edge
    /// of the viewport by this many pixels per tick, or back inside.
    ReaderAutoScroll(Option<f32>),
    /// One step of [`Message::ReaderAutoScroll`].
    ReaderAutoScrollTick,
    ScrollToTop,
    ScrollToBottom,
    ToggleSearch,
    QueryChanged(String),
    /// Debounce timer for in-document search; carries the keystroke generation.
    SearchDebounced(u64),
    NextMatch,
    PrevMatch,
    /// A find-bar chevron click: step to the next (`true`) or previous
    /// match, then give the search input its focus back.
    FindStepClicked(bool),
    TreeScrolled(iced::widget::scrollable::Viewport),
    OutlineScrolled(iced::widget::scrollable::Viewport),
    /// ⌘⌥↑ / ⌘⌥↓: move the active tab one place up or down the list.
    TabMove(i8),
    /// A left press on tab row N: a click shows it, a drag moves it.
    TabPress(usize),
    /// The pointer entered tab row N; a tab being dragged moves there.
    TabEnter(usize),
    /// The pointer left tab row N.
    TabExit(usize),
    /// The left button went up (anywhere) after a [`Message::TabPress`].
    TabRelease,
    /// The window lost focus during a tab press: it ends, showing nothing.
    TabPressCancel,
    /// The pointer entered or left the line between the tab list and the
    /// file tree.
    TabSplitHover(bool),
    /// The pointer's window y while it is over that line, so a drag can
    /// start from where it was pressed.
    TabSplitPointer(f32),
    /// A press on the line between the tab list and the file tree.
    TabSplitDragStart,
    /// The pointer's window y during that drag.
    TabSplitDragMove(f32),
    TabSplitDragEnd,
    /// A double click on that line: the tab list's default height.
    TabSplitReset,
    /// The tab list in the left panel scrolled (#90).
    TabListScrolled(iced::widget::scrollable::Viewport),
    OverlayScrolled(iced::widget::scrollable::Viewport),
    VaultScrolled(iced::widget::scrollable::Viewport),
    BodyScrolled(iced::widget::scrollable::Viewport),
    /// The reader's layout right after another file was installed. The
    /// scrollable reports a viewport only when it changes, so a file as tall
    /// as the last one would otherwise leave the app without one.
    ReaderLaidOut(ReaderLayout),
    TableScrolled,
    ScrollerTick,
    /// The pointer entered (`true`) or left the reader scrollbar's strip
    /// at the right edge; the scrollbar widens while it is there.
    ReaderScrollbarHover(bool),
    CopyCode(String),
    /// A block's copy button: copy its source, then show a check on the
    /// button for a moment instead of a toast. The key
    /// ([`crate::render::copy_key`]) tells the check which block it is on,
    /// so blocks with the same source do not all show it.
    CopyBlockSource(String, usize),
    /// The copy button's check timer, by copy number; a later copy keeps
    /// its own check.
    CopyFlashEnd(u64),
    SidebarDragStart,
    SidebarDragMove(f32),
    SidebarDragEnd,
    /// A double click on the sidebar divider: back to the default width.
    SidebarResetWidth,
    /// Deferred body scroll restore. Emitted after a toggle that reinitialises
    /// the body scrollable, with its offset in px.
    RestoreBodyScroll(f32),
    /// Real laid-out heights for windowed blocks, harvested by a widget
    /// operation after a virt-window rebuild. Feeds `HeightCache` so prefix
    /// estimates converge to real geometry. The `f32` is the body offset at
    /// dispatch time: scroll-anchoring compensation is only valid if the
    /// viewport hasn't moved since (a nav jump in between would make the
    /// compensation fight the landing).
    BlockHeightsMeasured(Vec<(crate::ast::BlockId, f32)>, f32),
    /// Rows of a long block above the reader's viewport turned out this much
    /// taller than estimated: scroll along, so the text in view stays put.
    ReaderRowsShifted(f32),
    ToastExpire(u64),
    /// Install the CLI symlink from the packaged app.
    InstallCli,
    /// Result of the asynchronous CLI installation attempt.
    CliInstallFinished(Result<(), String>),
    /// An update was downloaded + verified and is ready to install.
    /// Look for a new version. A check the person asked for reports what it
    /// found; one the app makes by itself speaks up only for an update.
    CheckForUpdate {
        manual: bool,
    },
    UpdateChecked {
        manual: bool,
        result: Result<Option<crate::update::Outcome>, String>,
    },
    /// User confirmed install: self-replace + relaunch.
    InstallUpdate,
    /// User dismissed the update banner.
    DismissUpdate,
    ImageFetched(String, Result<Vec<u8>, String>),
    /// A local image was read. Dropped when a newer read of it has started.
    LocalImageRead {
        key: String,
        generation: u64,
        result: Result<Vec<u8>, String>,
    },
    SvgRasterized(String, Result<(Vec<u8>, u32, u32), String>),
    OpenImageZoom(String),
    ToggleViewMode,
    FontSizeUp,
    FontSizeDown,
    FontSizeReset,
    /// Pinch over the reader: this many font steps (a fraction
    /// of a step adds up). The font changes on the next
    /// [`Message::ReaderZoomFlush`].
    ReaderZoomBy(f32),
    /// Apply the whole font steps the reader zoom gesture collected.
    ReaderZoomFlush,
    /// The reader zoom gesture paused after flush `seq`: write the font
    /// size to prefs once, unless a later flush came since.
    ReaderZoomSave(u64),
    /// Settings → Line spacing.
    SetLineSpacing(crate::theme::LineSpacing),
    /// Settings → Chinese characters.
    SetHanziShapes(crate::fonts::HanziShapes),
    /// Settings → Text font or Chinese font: open the list of fonts.
    OpenFontPicker(crate::fonts::FontSlot),
    /// The system's fonts, read for that list.
    FontsListed(Vec<crate::fonts::Family>),
    /// A family of the system, or `None` for the bundled one.
    SetFont(crate::fonts::FontSlot, Option<String>),
    /// Settings → Reading width.
    SetReadingWidth(crate::theme::ReadingWidth),
    /// ⌘⌥[ / ⌘⌥]: one Reading width step narrower (-1) or wider (1).
    ReadingWidthStep(i32),
    /// Settings → Toolbar: shown on hover or always.
    SetToolbarMode(crate::prefs::ToolbarMode),
    ToggleFooter,
    /// A click on the status footer pill shows the next statistic.
    FooterCycleStat,
    ToggleSoftSyntax,
    /// Window glass: off → sidebar → whole window (macOS).
    CycleGlass,
    /// Window glass tint: 60 → 70 → 80 → 90 %.
    CycleGlassOpacity,
    /// Set the window glass mode directly (Settings page).
    SetGlass(crate::macos_vibrancy::Glass),
    /// Set the window glass tint directly (Settings page slider).
    SetGlassOpacity(f32),
    /// Settings page (⌘,): open, close, or toggle it.
    OpenSettings,
    CloseSettings,
    ToggleSettings,
    /// Move the Settings row cursor by ±1.
    SettingsMove(i32),
    /// Put the Settings row cursor on a row (pointer hover).
    SettingsCursor(usize),
    /// Space / Enter on the Settings cursor row.
    SettingsActivate,
    /// ← / → on the Settings cursor row.
    SettingsStep(i32),
    SettingsScrollTo(f32),
    /// Relaunch rmdv so a launch-time setting (window glass) takes effect.
    RestartApp,
    /// Show `prefs.json` in Finder.
    RevealPrefsFile,
    ToggleMindmap,
    /// A macOS magnification delta from the native event bridge. The shared
    /// canvas consumes the cumulative stream on its next redraw.
    MindmapNativePinch(f32),
    /// A completed two-finger swipe from the macOS bridge: Back or Forward.
    NativeSwipe(HistoryDir),
    /// A two-finger swipe under way: how much of a page it has moved, and
    /// whether the fingers are still down.
    NativeSwipeMoved(HistoryDir, f32, bool),
    /// A frame while the swipe's pill leaves.
    SwipeHintFrame(std::time::Instant),
    /// A mind map zoom button (Fit, −, +) or the `0` key (Actual Size). It drives the canvas on
    /// screen (the document mind map or Full Mindmap).
    MindmapZoom(crate::mindmap::ZoomCommand),
    /// An image viewer zoom button (Fit, −, +) or key (`0` is Actual Size).
    ImageZoomCommand(crate::mindmap::ZoomCommand),
    /// The viewer wants this many raster pixels per inline-raster pixel
    /// for the diagram it shows.
    ImageZoomDetail(u32),
    /// The debounce of sharper-raster request `id` ended.
    ImageZoomRasterDue(u64),
    /// Sharper raster request `id` finished.
    ImageZoomRasterReady(u64, Result<iced::widget::image::Handle, String>),
    MindmapToggleNode(crate::ast::BlockId),
    MindmapSelectLeaf(crate::ast::BlockId),
    /// A double click on a document mind map node: read that heading in
    /// the Reader, or the document from its top for the root.
    MindmapActivateNode(crate::ast::BlockId),
    MindmapDeselect,
    MindmapNavigate(MindmapDir),
    MindmapPanelSettle(u64),
    MindmapToggleSelected,
    MindmapPanelDragStart(f32),
    MindmapPanelDragMove(f32),
    MindmapPanelDragEnd,
    /// A double click on the panel divider: back to the default width.
    MindmapPanelResetWidth,
    ToggleMindmapAutocenter,
    /// Settings → Scroll pans the mind map: scroll pans instead of zooming.
    ToggleMindmapScrollPans,
    ToggleMindmapPanel,
    MindmapCyclePanelWidth,
    ToggleFullMindmap,
    /// The pointer entered (true) or left (false) the toolbar's top band.
    ToolbarHover(bool),
    /// The hide delay after the pointer left the toolbar band ran out; the
    /// number is the hover generation that started it.
    ToolbarHideAfter(u64),
    /// The pointer entered (true) or left (false) the sidebar peek: the band
    /// at the left window edge, or the peeking sidebar itself.
    SidebarPeek(bool),
    /// The hide delay after the pointer left the sidebar peek ran out; the
    /// number is the peek generation that started it.
    SidebarPeekHideAfter(u64),
    /// The peek's slide back out finished (for that peek generation).
    SidebarPeekRetracted(u64),
    /// A toolbar segment: show this view.
    ToolbarView(ToolbarView),
    /// A click on a native menu bar item, by its tag (MDV-048 P8).
    NativeMenu(u32),
    /// A press on the toolbar's blank space or the sidebar header: move the
    /// window, as a press on a titlebar does.
    WindowDrag,
    /// A double click there: zoom the window, as on a titlebar.
    WindowTitlebarDoubleClick,
    ExitFullMindmap,
    /// Go out from a document's headings to the folder that holds it.
    MindmapShowFolder,
    /// Go in from the folder to the open document's headings.
    MindmapShowDocument,
    /// Enter on the selected heading: read it, as a double click does.
    MindmapActivateSelected,
    FullMindmapToggleNode(WorkspaceNodeId),
    FullMindmapSelectNode(WorkspaceNodeId),
    /// A pointer click on a node: select it and show the panel.
    FullMindmapPointerSelect(WorkspaceNodeId),
    /// A double click on a node: select it, then do what Enter does.
    FullMindmapActivateNode(WorkspaceNodeId),
    FullMindmapDeselect,
    FullMindmapNavigate(MindmapDir),
    FullMindmapDiveWorkspace(WorkspaceNodeId),
    FullMindmapActivate,
    FullMindmapToggleSelected,
    /// Reveal the next page of direct children for a folder's "More…" node.
    FullMindmapShowMore(PathBuf),
    FullMindmapSelectRoot,
    FullMindmapSetRoot(PathBuf),
    FullMindmapWorkspaceParent,
    FullMindmapReturnToFiles,
    FullMindmapFileLoaded {
        request: PendingFullMindmapOpen,
        result: Result<(PathBuf, String), String>,
    },
    /// A link clicked in the Full Mindmap preview. `base` is the previewed
    /// file, which a relative link resolves from.
    FullMindmapPreviewLink {
        base: std::path::PathBuf,
        url: String,
    },
    FullMindmapPreviewSettle {
        request: PendingFullMindmapPreviewSettle,
    },
    FullMindmapPreviewLoaded {
        request: PendingFullMindmapPreview,
        result: Result<(PathBuf, String), String>,
    },
    FullMindmapPreviewParsed {
        request: PendingFullMindmapPreview,
        result: Result<FullMindmapPreview, String>,
    },
    /// Scroll and measured-height feedback for the Full Mindmap preview panel.
    /// These messages are deliberately not `BodyScrolled`/
    /// `BlockHeightsMeasured`: the panel owns a different viewport and cache.
    FullMindmapPreviewScrolled {
        namespace: u64,
        path: Option<PathBuf>,
        identity: u64,
        viewport: iced::widget::scrollable::Viewport,
    },
    FullMindmapPreviewBlockHeightsMeasured {
        path: PathBuf,
        namespace: u64,
        identity: u64,
        generation: u64,
        measured: Vec<(crate::ast::BlockId, f32)>,
        at_offset: f32,
    },
    FullMindmapPreviewImageFetched {
        identity: FullMindmapPreviewIdentity,
        range: (usize, usize),
        wave: u64,
        url: String,
        result: Result<Vec<u8>, String>,
    },
    FullMindmapPreviewAssetWave {
        identity: FullMindmapPreviewIdentity,
        range: (usize, usize),
        wave: u64,
    },
    FullMindmapWorkspaceLoaded {
        request: PendingFullMindmapWorkspaceLoad,
        result: Result<(PathBuf, tree::WorkspaceSnapshot), String>,
    },
    FullMindmapFolderLoaded {
        request: PendingFullMindmapFolderLoad,
        result: Result<(PathBuf, tree::ExpandedFolderSnapshot), String>,
    },
    FullMindmapVerificationLoaded {
        request: PendingFullMindmapVerification,
        result: Result<(PathBuf, tree::ExpandedFolderSnapshot), String>,
    },
    WindowResized(iced::window::Id, iced::Size),
    /// The window moved; the point is its frame's top-left corner.
    WindowMoved(iced::window::Id, iced::Point),
    /// The window frame's settle timer fired (see `WINDOW_FRAME_SETTLE`).
    WindowFrameSettled(iced::window::Id),
    /// The window's state once its frame settled: full screen keeps the
    /// saved frame; maximized keeps the normal frame under the zoom.
    WindowFrameSampled {
        fullscreen: bool,
        maximized: bool,
    },
    /// The logical size of the monitor the window opened on (asked off
    /// macOS only, where no screen list exists before the window opens).
    WindowMonitorSize(iced::window::Id, Option<iced::Size>),
    /// Files are dragged over the window (true) or left it (false).
    DropHover(bool),
    /// A file or folder was dropped on the window.
    FileDropped(PathBuf),
    /// The red close button (or the platform's close) asked to close.
    WindowCloseRequested(iced::window::Id),
    /// ⌘Q (the app menu's Quit) asked to quit; macOS only.
    QuitRequested,
    /// Close confirmation: save, then close if the save succeeds.
    CloseConfirmSave,
    /// Close confirmation: close without saving.
    CloseConfirmDiscard,
    /// Close confirmation: keep the window open.
    CloseConfirmCancel,
    WindowUnfocused(iced::window::Id),
    WindowFocused(iced::window::Id),
    RefreshWindowMode(iced::window::Id),
    /// The window opened at this inner size (the toolbar centers the file
    /// name on it before any resize).
    WindowOpened(iced::window::Id, iced::Size, Option<iced::Point>),
    RefreshWindowModeSettled(iced::window::Id),
    WindowModeChanged(iced::window::Mode),
    /// Palette command: capture the window to a timestamped PNG on the Desktop.
    TakeScreenshot,
    /// Async result of a `Cmd::Screenshot` / `TakeScreenshot` capture. Encodes
    /// to PNG, writes the file at `pending_screenshot.0`, and either replies via
    /// the stashed IPC sender or shows a toast.
    ScreenshotCaptured(iced::window::Screenshot),
    HintSelection,
    /// ⌘A in the reader: mark the whole document selected.
    SelectAllDocument,
    /// ⌘C while the whole document is selected: copy its plain text.
    CopyDocument,
    /// Esc, a click, or a new drag ends the whole-document selection.
    ClearSelectAll,
    /// A reader element under a right press (a heading, a code block, an
    /// image, a diagram); the [`Message::ReaderContextMenu`] of the same
    /// press uses it.
    ReaderTarget(ReaderTarget),
    /// A right press in the reader: open the reader's context menu.
    ReaderContextMenu(ReaderHit),
    FoldChordStart,
    FoldChordCancel,
    FoldToLevel(u8),
    ToggleFold(crate::ast::BlockId),
    /// Fold or unfold a foldable callout or `<details>` block (its
    /// [`crate::render::callout_key`]).
    ToggleCallout(crate::ast::BlockId),
    HeadingHoverEnter(crate::ast::BlockId),
    HeadingHoverExit(crate::ast::BlockId),
    EditorAction(iced::widget::text_editor::Action),
    /// A worker parsed the source view's text (`App::source_settled`).
    SourceParsed {
        generation: u64,
        result: std::sync::Arc<Result<(String, crate::prepare::Prepared), String>>,
    },
    /// The file changed on disk under unsaved edits: keep the edits.
    ConflictKeepMine,
    /// The file changed on disk under unsaved edits: take the disk text.
    ConflictUseDisk,
    /// Unsaved edits have waited long enough for a draft.
    DraftDue,
    /// A draft was written, or could not be.
    DraftKept(Result<(), String>),
    /// Put back the edits an earlier run left unsaved.
    DraftRestore,
    /// Leave the edits an earlier run left unsaved.
    DraftDiscard,
    /// Reveal the open file's local history snapshots.
    RevealLocalHistory,
    /// A local history snapshot could not be written.
    LocalHistoryFailed(String),
    /// Link completion: move the highlight by this many rows.
    LinkCompleteMove(i32),
    /// Link completion: insert the highlighted suggestion.
    LinkCompleteAccept,
    /// Link completion: insert suggestion `n` (a click).
    LinkCompletePick(usize),
    /// Link completion: close the popup, leaving the text as typed.
    LinkCompleteDismiss,
    /// Focus the source editor (a click in the margin beside it).
    FocusEditor,
    /// A right press in the source editor: open its context menu.
    EditorContextMenu,
    /// ⌃↩, ⇧F10 or the Menu key: the menu of what the keyboard is on.
    KeyContextMenu,
    /// The editor menu's Cut: copy the selection, then delete it.
    EditorMenuCut,
    /// The editor menu's Copy: copy the selection.
    EditorMenuCopy,
    /// The editor menu's Paste: read the clipboard.
    EditorMenuPaste,
    /// The clipboard text for the editor menu's Paste.
    EditorPasted(Option<String>),
    /// A right press on the document or data mind map: on a node (`Some`)
    /// or on empty canvas (`None`). Opens its context menu.
    MindmapContextMenu(Option<crate::ast::BlockId>),
    /// Show the node's children, each branch below it folded.
    MindmapCollapseBelow(crate::ast::BlockId),
    /// Unfold the node and every branch below it.
    MindmapExpandBelow(crate::ast::BlockId),
    /// Copy a data map node's value as JSON, YAML, or TOML text.
    MindmapCopyDataValue(crate::ast::BlockId),
    /// A right press on Full Mindmap: on a node (`Some`) or on empty canvas
    /// (`None`). Opens its context menu.
    FullMindmapContextMenu(Option<WorkspaceNodeId>),
    /// A right press on outline row `index`: open its context menu.
    OutlineContextMenu(usize),
    /// A right press on vault search hit `index` (into `vault_results`).
    VaultHitContextMenu(usize),
    /// A right press on a file finder row.
    FileFinderContextMenu(PathBuf),
    SaveFile,
    FileSaved {
        result: Result<(), String>,
        saved_source: String,
        /// Which save this answers (`Rich::saves_in_flight`).
        save: u64,
    },
    EditorUndo,
    EditorRedo,
    /// Zoom a rendered diagram into the image-viewer overlay. Looks up the
    /// `Ready` SVG bytes by content-hash and opens [`Overlay::ImageZoom`].
    DiagramZoom(u64),
    /// Copy a diagram's raw source to the system clipboard.
    CopyDiagramSource(u64),
    /// Result of an async diagram render dispatched by `prime_diagram_cache`.
    /// `theme_id` is the snapshot at dispatch time — stale results are dropped.
    DiagramRendered {
        hash: u64,
        theme_id: u32,
        result: Result<crate::diagram::RenderOutput, String>,
    },
    FullMindmapPreviewDiagramRendered {
        identity: FullMindmapPreviewIdentity,
        range: (usize, usize),
        wave: u64,
        hash: u64,
        theme_id: u32,
        result: Result<crate::diagram::RenderOutput, String>,
    },
    Noop,
    /// An action of the WYSIWYG surface (MDV-051).
    Rich(crate::edit::Action),
    /// The ⌘K link field's text changed.
    RichLinkInput(String),
    /// Enter in the ⌘K link field: apply the URL (empty removes the link).
    RichLinkSubmit,
    /// Esc in the ⌘K link field: close it, nothing changes.
    RichLinkCancel,
    /// Open the URL currently shown in the ⌘K link field.
    RichLinkOpen,
    /// Remove the link edited by the ⌘K link field.
    RichLinkRemove,
    /// Copy the text of the code block holding the caret.
    RichCodeCopy,
    /// The language button of the code block with the caret: open its menu.
    RichLangOpen,
    /// The language menu's filter text changed.
    RichLangInput(String),
    /// ↑ (-1) or ↓ (+1) in the language menu.
    RichLangMove(i32),
    /// The pointer is over item `n` of the language menu.
    RichLangHover(usize),
    /// Item `n` of the language menu was clicked.
    RichLangPick(usize),
    /// Enter in the language menu: pick the highlighted item.
    RichLangSubmit,
    /// Esc in the language menu: close it, nothing changes.
    RichLangCancel,
    /// The source editor of a diagram, math or opaque block (decision
    /// row 114): an edit, the 200 ms preview timer, close (and commit),
    /// undo or redo (`true`).
    RichSrcAction(iced::widget::text_editor::Action),
    RichSrcFlush(u64),
    RichSrcClose,
    /// A click on the drawn diagram of embedded row `key` in the surface
    /// (the reader's zoom click): edits that row's block.
    RichSrcOpen(u64),
    RichSrcUndo(bool),
    /// The debounce after a WYSIWYG edit of this generation ended.
    RichSettle(u64),
    /// The autosave delay after the WYSIWYG edit of this generation ended
    /// (M5, D3).
    RichAutosave(u64),
    /// Enter in the WYSIWYG reading state: place a caret.
    RichEnter,
    /// The conflict bar: keep the unsaved WYSIWYG edits.
    RichKeepMine,
    /// The conflict bar: load the version on disk.
    RichLoadDisk,
    /// The file on disk after an external change, read for the WYSIWYG
    /// conflict check.
    RichDiskLoaded(Result<(PathBuf, String), String>),
    /// [`Message::RichDiskLoaded`] from a read started at disk-read
    /// generation `.0`; a write of ours since then makes it stale.
    RichDiskRead(u64, Result<(PathBuf, String), String>),
    /// Copy current WYSIWYG selection, caret unit, or document as Markdown.
    RichCopyAsMarkdown,
    /// Gutter block menu action for row key `.0`.
    RichBlockOp(RichBlockOp),
    /// WYSIWYG right-click menu: Copy.
    RichContextCopy,
    /// WYSIWYG right-click menu: Cut.
    RichContextCut,
    /// WYSIWYG right-click menu: Paste (reads system clipboard asynchronously).
    RichContextPaste,
    /// Edit › Paste on the WYSIWYG surface.
    RichMenuPaste,
    /// The files of a drop on the WYSIWYG surface have all arrived.
    RichDropGathered,
    /// WYSIWYG right-click menu: Insert Image… or Insert File….
    RichContextInsert(crate::app::rich::InsertKind),
    /// Edit › Insert Image… or Insert File… on the WYSIWYG surface.
    RichMenuInsert(crate::app::rich::InsertKind),
    /// The files picked in the system's dialog, and where they go.
    RichFilesPicked(Box<crate::app::rich::AddFiles>, Vec<PathBuf>),
    /// Files pasted, dropped or picked are copied and ready to link.
    RichFilesPlaced(Result<Box<crate::app::rich::AddFiles>, String>),
    /// Clipboard text arrived for WYSIWYG context-menu paste, and the place
    /// the paste was asked for.
    RichPasteText(crate::app::rich::PastePlace, String),
    /// WYSIWYG right-click menu: Select All.
    RichContextSelectAll,
    /// `/` slash menu clicked on an item.
    RichSlashSelect(crate::edit::BlockKind),
    /// `/` slash menu hovered on an item.
    RichSlashHover(usize),
    /// 300 ms debounce expired for keyboard-selection toolbar display.
    RichSelectionToolbarShow(u64),
    /// Floating selection toolbar button or "Turn into" choice.
    RichSelectionOp(RichSelectionOp),
    /// What changed since the reader last looked (MDV-077).
    Changes(ChangesMessage),
    /// Toggle the `auto_focus_on_nav` preference and persist it.
    ToggleAutoFocusOnNav,
    /// IPC request from the listener subscription. The sender is wrapped in
    /// `Arc<Mutex<Option<…>>>` so the variant is `Clone` (Iced 0.14 requires
    /// `Message: Clone`). The handler takes the sender out of the mutex once
    /// to reply.
    Ipc(
        crate::ipc::Request,
        std::sync::Arc<
            std::sync::Mutex<Option<futures::channel::oneshot::Sender<crate::ipc::Response>>>,
        >,
    ),
}

/// Operations triggered from the WYSIWYG gutter block menu.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RichBlockOp {
    Convert(crate::edit::RowKey, crate::edit::BlockKind),
    Duplicate(crate::edit::RowKey),
    CopyMarkdown(crate::edit::RowKey),
    Delete(crate::edit::RowKey),
    /// A table item of the right-click menu, on cell (row, column) of a
    /// table (row 0 is the header).
    Table(crate::edit::RowKey, (usize, usize), TableOp),
    /// Delete table rows `lo..=hi` (a multi-row selection).
    DeleteRows(crate::edit::RowKey, usize, usize),
}

/// The table items of the right-click and row/column grip menus.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TableOp {
    RowAbove,
    RowBelow,
    DuplicateRow,
    ClearRow,
    ColumnLeft,
    ColumnRight,
    DuplicateColumn,
    ClearColumn,
    AlignLeft,
    AlignCenter,
    AlignRight,
    CopyTsv,
    DeleteRow,
    DeleteColumn,
    DeleteTable,
}

impl TableOp {
    pub const ALL: [TableOp; 7] = [
        TableOp::RowAbove,
        TableOp::RowBelow,
        TableOp::ColumnLeft,
        TableOp::ColumnRight,
        TableOp::DeleteRow,
        TableOp::DeleteColumn,
        TableOp::DeleteTable,
    ];

    pub const fn label(self) -> &'static str {
        match self {
            TableOp::RowAbove => "Insert row above",
            TableOp::RowBelow => "Insert row below",
            TableOp::DuplicateRow => "Duplicate row",
            TableOp::ClearRow => "Clear row",
            TableOp::ColumnLeft => "Insert column left",
            TableOp::ColumnRight => "Insert column right",
            TableOp::DuplicateColumn => "Duplicate column",
            TableOp::ClearColumn => "Clear column",
            TableOp::AlignLeft => "Align left",
            TableOp::AlignCenter => "Align center",
            TableOp::AlignRight => "Align right",
            TableOp::CopyTsv => "Copy table as TSV",
            TableOp::DeleteRow => "Delete row",
            TableOp::DeleteColumn => "Delete column",
            TableOp::DeleteTable => "Delete table",
        }
    }
}

/// Operations triggered from the WYSIWYG floating selection toolbar.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RichSelectionOp {
    Bold,
    Italic,
    Strike,
    Code,
    Link,
    ToggleTurnInto,
    TurnInto(crate::edit::BlockKind),
}
