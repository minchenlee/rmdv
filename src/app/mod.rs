use crate::ast::{Block, BlockId, Inline};
use crate::icon::{self, ic};
use crate::macos_vibrancy::Glass;
use crate::parser;
use crate::picker::{self, Picker, PickerMode};
use crate::render::Highlight;
use crate::search::{self, Matches};
use crate::seen::Listing;
use crate::theme::{self, Palette, ThemeMode, ThemePreset, Typography};
use crate::tree::{self, Node};
use crate::workspace_mindmap::{self, WorkspaceGraph, WorkspaceNodeId, WorkspaceNodeKind};
use iced::widget::{
    button, column, container, mouse_area, row as irow, scrollable, stack, text, text_input,
    Column, Space,
};
use iced::{Background, Border, Color, Element, Length, Padding, Task, Theme};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{
    atomic::{AtomicU64, Ordering},
    Arc, OnceLock,
};

mod image_cache;
mod key_menu;
use image_cache::IMAGE_CACHE_BYTE_BUDGET;
pub use image_cache::{ImageCache, ImageState};

/// Messages between two trims of the shaped-run cache: a few screens of
/// scrolling.
const SHAPED_RUNS_TRIM_EVERY: u32 = 256;

/// A replaced document with more blocks than this is freed on another thread.
const FREE_ON_WORKER_BLOCKS: usize = 512;

const SIDEBAR_WIDTH: f32 = crate::prefs::SIDEBAR_WIDTH_DEFAULT;
/// Viewports below the reader viewport whose diagrams are rendered ahead;
/// one viewport above is always included (MDV-034).
const DIAGRAM_LOOKAHEAD_SCREENS: f32 = 2.0;
/// Document diagram renders running at once (MDV-034).
const MAX_DIAGRAM_RENDERS_IN_FLIGHT: usize = 4;
/// In-document search runs on every keystroke below this source size and is
/// debounced above it, where one search no longer fits inside a frame.
const SEARCH_DEBOUNCE_MIN_BYTES: usize = 1024 * 1024;
const SEARCH_DEBOUNCE_MS: u64 = 80;
/// Results the file finder keeps after fuzzy ranking.
const FILE_FINDER_RESULT_CAP: usize = 200;
/// Rows the file finder renders; keyboard selection stays within them.
const FILE_FINDER_ROW_CAP: usize = 80;
/// The source editor's line height, relative to its font size.
const EDITOR_LINE_HEIGHT: f32 = 1.55;
/// Radius of the reader panel's top-left corner next to the sidebar.
const READER_CORNER_RADIUS: f32 = 24.0;
/// Space above the first line of the reader.
const READER_TOP_PAD: f32 = 56.0;
const KEYBOARD_BUTTON_HEIGHT: f32 = 26.0; // 14px text at 1.3 line-height + 4px vertical padding on each side.
const KEYBOARD_BUTTON_BOTTOM_PAD: f32 = 12.0;
const KEYBOARD_BUTTON_FOOTER_BOTTOM_PAD: f32 = 44.0;
const SOURCE_VIEW_OVERLAY_CLEARANCE: f32 = 2.0;
/// Bottom padding of the body scrollable's content. Its top padding is
/// `App::body_top_pad`.
const BODY_BOTTOM_PAD: f32 = 56.0;
/// Space on either side of the reading column.
const BODY_SIDE_PAD: f32 = 32.0;
const TREE_INDENT: f32 = 14.0;
const SCROLLER_FADE_MS: u64 = 1200;
/// How long a block's copy button shows its check after a copy.
const COPY_FLASH: std::time::Duration = std::time::Duration::from_millis(1500);
const SIDEBAR_MIN: f32 = crate::prefs::SIDEBAR_WIDTH_MIN;
/// Scroll-spy: a heading this close below the reader's top line already
/// counts as the current section (a jump lands it a few pixels low).
const OUTLINE_SPY_SLACK: f32 = 4.0;
const SIDEBAR_MAX: f32 = crate::prefs::SIDEBAR_WIDTH_MAX;
/// A divider drag left of this x collapses the sidebar.
const SIDEBAR_COLLAPSE_X: f32 = SIDEBAR_MIN / 2.0;
const MIND_PANEL_DEFAULT: f32 = 380.0;
/// Container id of the document mind map panel's text area.
const MINDMAP_PANEL_TEXT_ID: &str = "mindmap-panel-text";
const MIND_PANEL_MIN: f32 = 240.0;
/// A dragged mind map panel stops at this fraction of the window width, so
/// the canvas keeps room.
const MIND_PANEL_MAX_FRAC: f32 = 0.8;
/// Window-width fractions cycled by ⌘⌥W: 1/3, 1/2, 2/3.
const MIND_PANEL_FRACS: [f32; 3] = [1.0 / 3.0, 0.5, 2.0 / 3.0];
const MIND_PANEL_MAX_BLOCKS: usize = 80;
const MIND_PANEL_MAX_TEXT_BYTES: usize = 24 * 1024;
/// The document Mindmap panel keeps its existing rendered-content debounce
/// cadence, while Full Mindmap previews use a longer quiet window so rapid
/// workspace navigation does not start unnecessary reads.
const MINDMAP_PANEL_SETTLE_MS: u64 = 75;
/// Keep the raw editor's final line above the floating keyboard shortcut
/// button. Its footer-aware bottom offset is also the clearance needed for
/// the status footer beneath it.
fn source_view_bottom_inset(footer_visible: bool) -> f32 {
    let shortcut_bottom_pad = if footer_visible {
        KEYBOARD_BUTTON_FOOTER_BOTTOM_PAD
    } else {
        KEYBOARD_BUTTON_BOTTOM_PAD
    };
    shortcut_bottom_pad + KEYBOARD_BUTTON_HEIGHT + SOURCE_VIEW_OVERLAY_CLEARANCE
}

/// Space above the raw editor's first line: it clears the hover toolbar's
/// band, so reaching for the first line does not reveal the toolbar over it.
/// Always mode lays the editor out below the toolbar, so the line stays put
/// when the mode changes.
fn source_view_top_inset(mode: crate::prefs::ToolbarMode) -> f32 {
    match mode {
        crate::prefs::ToolbarMode::OnHover => TOOLBAR_BAND_H,
        crate::prefs::ToolbarMode::Always => TOOLBAR_BAND_H - TOOLBAR_H,
    }
}

fn mindmap_panel_width_for_step(step: usize, window_size: Option<iced::Size>) -> f32 {
    window_size
        .map(|size| size.width * MIND_PANEL_FRACS[step % MIND_PANEL_FRACS.len()])
        .unwrap_or(MIND_PANEL_DEFAULT)
        .max(MIND_PANEL_MIN)
}

fn mindmap_panel_width_for_drag(
    origin: f32,
    anchor: f32,
    cursor_x: f32,
    window_size: Option<iced::Size>,
) -> f32 {
    let max = window_size
        .map(|size| size.width * MIND_PANEL_MAX_FRAC)
        .unwrap_or(f32::INFINITY)
        .max(MIND_PANEL_MIN);
    (origin + anchor - cursor_x).clamp(MIND_PANEL_MIN, max)
}

/// Inter semibold, for titles in the chrome.
fn semibold() -> iced::Font {
    iced::Font {
        weight: iced::font::Weight::Semibold,
        ..iced::Font::with_name("Inter")
    }
}

fn editor_font() -> iced::Font {
    iced::Font {
        family: iced::font::Family::Name("JetBrains Mono"),
        weight: iced::font::Weight::Normal,
        stretch: iced::font::Stretch::Normal,
        style: iced::font::Style::Normal,
    }
}

mod appearance;
mod autosave;
mod changes;
mod conflict;
mod context_menu;
mod dispatch;
mod editor_menu;
mod folder_scan;
mod full_mindmap;
mod full_mindmap_state;
mod full_mindmap_view;
mod gestures;
mod history;
mod ipc_handler;
mod lifecycle;
mod link_check;
mod link_complete;
mod link_hover;
pub use lifecycle::{launch_window_settings, window_settings};
pub(crate) mod keys;
mod landing;
mod list_menus;
mod loading;
mod menu_bar;
mod message;
mod mindmap_menu;
mod paths;
mod preview_worker;
mod printing;
mod reader_menu;
mod reading;
mod recovery;
mod rich;
mod scroll_tasks;
mod settings;
mod sidebar_peek;
mod smooth_scroll;
mod source_view;
mod swipe_hint;
mod tabs;
mod toolbar;
mod tree_menu;
mod tree_ops;
mod types;
mod updates;
mod view;
mod wiki;
mod zoom_raster;
use changes::ChangesMessage;
use context_menu::*;
use folder_scan::PendingFolderScan;
use full_mindmap_state::*;

pub use full_mindmap_state::{
    FullMindmapPreview, FullMindmapPreviewAssetIdentity, FullMindmapPreviewAssetIndex,
    FullMindmapPreviewIdentity, FullMindmapProgress, FullMindmapState, FullMindmapVerificationWave,
    PendingFullMindmapFolderLoad, PendingFullMindmapOpen, PendingFullMindmapPreview,
    PendingFullMindmapPreviewSettle, PendingFullMindmapVerification,
    PendingFullMindmapWorkspaceLoad,
};
use ipc_handler::*;
use keys::*;
use loading::*;
pub use loading::{is_svg_bytes, rasterize_svg};
pub use message::Message;
use paths::*;
pub use paths::{is_external_link, is_remote_url, line_for_fragment, resolve_image_path, slugify};
use preview_worker::*;
pub use printing::Printed;
use scroll_tasks::*;
use settings::*;
pub(crate) use tree_ops::is_scratch_path;
use tree_ops::scratch_store_path;
#[cfg(test)]
use tree_ops::take_trashed_for_tests;
use types::*;
pub use types::{
    HistoryDir, MindmapDir, Overlay, PendingNav, PendingRefreshFile, PendingRefreshWorkspace,
    PendingWatcherReload, ReaderHit, ReaderTarget, ScrollerFade, SidebarTab, ThemeEntry, Toast,
    ToastAction, ToolbarView, ViewMode,
};
use view::*;
pub(crate) use view::{reader_tip, sleek_scrollable_style};
use zoom_raster::*;

/// Where an IPC handler leaves its reply sender until the reply is ready.
pub type IpcReplySlot = std::sync::Arc<
    std::sync::Mutex<Option<futures::channel::oneshot::Sender<crate::ipc::Response>>>,
>;

pub struct App {
    pub file: Option<PathBuf>,
    pub source: String,
    /// Whitespace-separated word count of `source`, refreshed on every parse
    /// so the footer never scans the whole document inside `view()`.
    source_words: crate::word_count::Words,
    /// Characters in `source`, for the footer pill.
    source_chars: usize,
    pub ast: Vec<(BlockId, Block)>,
    pub theme_mode: ThemeMode,
    pub theme_preset: ThemePreset,
    pub palette: Palette,
    pub typography: Typography,
    /// Theme-provided typography before the user's font-zoom factor is applied.
    /// `typography` = `typography_base.scaled(font_scale)
    /// .with_line_spacing(line_spacing)`.
    pub typography_base: Typography,
    pub font_scale: f32,
    pub line_spacing: theme::LineSpacing,
    pub show_footer: bool,
    pub error: Option<String>,
    /// The file or folder the error card's Reveal in Finder shows, with the
    /// error text it belongs to; a different error hides the button.
    error_path: Option<(String, PathBuf)>,
    /// The path of the newest generic file load and its refresh generation,
    /// so a failed read can name the file it tried to open.
    generic_load: Option<(u64, PathBuf)>,
    pub query: String,
    pub matches: Matches,
    pub match_idx: usize,
    /// Bumped per keystroke on large documents; a debounced search only runs
    /// if no newer keystroke arrived (see [`SEARCH_DEBOUNCE_MIN_BYTES`]).
    search_generation: u64,
    /// The query changed but `matches` has not been rebuilt for it yet.
    search_pending: bool,
    pub search_open: bool,
    pub workspace: Option<PathBuf>,
    /// Replace only together with a `workspace_files_rev` bump, so cached
    /// file-finder results are not reused for a different list.
    pub workspace_files: Vec<PathBuf>,
    /// Bounded lightweight path index used only to reconstruct ordinary Files
    /// sidebar rows across the full retained tree depth. Cmd+P and vault search
    /// continue to use `workspace_files` and its historical shallower depth.
    pub workspace_sidebar_files: tree::SidebarFileIndex,
    pub workspace_tree: Option<Node>,
    /// Filter used to produce the stored workspace snapshot. Full Mindmap may
    /// change `show_hidden` while the Files sidebar remains obscured.
    pub workspace_snapshot_show_hidden: bool,
    /// True when the bounded workspace index stopped at its entry/file budget.
    pub workspace_truncated: bool,
    /// `![[image]]` embeds found by walking a workspace, by (root, target).
    wiki_image_cache: HashMap<(PathBuf, String), Option<PathBuf>>,
    /// Link urls in the document whose target is missing
    /// ([`App::check_links`]).
    broken_links: HashSet<String>,
    /// The editor's open link completion popup ([`link_complete`]).
    link_complete: Option<link_complete::LinkComplete>,
    /// The disk text that changed under unsaved edits ([`conflict`]).
    external_conflict: Option<conflict::ExternalConflict>,
    /// Unsaved edits kept on disk, and those an earlier run left
    /// ([`recovery`]).
    drafts: recovery::Drafts,
    /// Where the file being reopened at launch is noted (`None`: nowhere).
    launch_store: Option<PathBuf>,
    /// Where local history snapshots go (`None`: kept nowhere).
    history_root: Option<PathBuf>,
    /// Whether dot-prefixed dirs/files appear in the tree, picker, and
    /// workspace_files walk. Toggled by `Message::ToggleHidden` (⌘⇧.).
    /// `.git`/node_modules/target are always filtered regardless.
    pub show_hidden: bool,
    pub expanded: HashSet<PathBuf>,
    pub sidebar_open: bool,
    pub sidebar_tab: SidebarTab,
    pub tree_cursor: usize,
    /// The tree cursor's background shows only while the arrow keys move it;
    /// a row click hides it, so hover and cursor never look like two rows.
    pub tree_cursor_shown: bool,
    pub outline_cursor: usize,
    /// Heading outline, rebuilt in `load_ast_from_source` when the document
    /// changes. Cached so the Outline sidebar (rendered every frame) and arrow
    /// nav don't re-parse the whole source per event.
    pub outline_sections: Vec<crate::ipc::sections::Section>,
    /// Scroll-spy: the reader block at the top line when the outline mark
    /// was last computed. The mark is recomputed only when this changes, so
    /// a scroll inside one block costs one binary search.
    pub outline_spy_block: Option<usize>,
    /// An outline row the user chose (click or Enter). It keeps the mark
    /// while its heading is on screen below the top line, as at the end of
    /// a document where a short last section cannot reach the top.
    pub outline_hold: Option<usize>,
    /// The pointer is over the outline list: the scroll-spy then leaves the
    /// list where the user put it.
    pub outline_hovered: bool,
    pub overlay: Overlay,
    pub overlay_query: String,
    pub overlay_selected: usize,
    /// Pointer motion over the overlay lists and vault results; gates hover
    /// selection on real motion.
    list_pointer: ListPointer,
    /// The open context menu; at most one at a time.
    context_menu: Option<ContextMenu>,
    /// The file tree row being renamed in place (MDV-048 P6).
    tree_rename: Option<TreeRename>,
    /// Folders made with New Folder. They stay in the tree while empty,
    /// though the scan leaves empty folders out.
    tree_new_folders: Vec<PathBuf>,
    /// The last file tree row click, for telling a double click.
    tree_last_click: Option<(PathBuf, std::time::Instant)>,
    /// The reader has the arrow keys, Space, and Enter instead of the open
    /// sidebar, until the sidebar is used again. Opening a file gives them
    /// to the reader, and so does a press in it; a single click on a file
    /// row leaves them in the tree, to go on from there. The document
    /// Mindmap counts as the reader, and takes them when it opens.
    reader_keys: bool,
    /// The file a single click in the tree is opening, if it is not the
    /// open one.
    tree_opening: Option<PathBuf>,
    /// Where the latest right press was, in window coordinates.
    right_press_at: Option<iced::Point>,
    /// The reader element under the latest right press, for the reader's
    /// context menu of the same press.
    reader_menu_target: Option<ReaderTarget>,
    /// Vault search results page (Zed-style) — full reader-area, not an overlay.
    /// Shown when `vault_open`; workspace-level, so it renders even with no file.
    pub vault_open: bool,
    pub vault_query: String,
    /// The query the currently-displayed results are for. `None` until the
    /// first ones arrive. It trails `vault_query` while a search runs; Enter
    /// opens the selected hit only when the two agree.
    pub vault_searched_query: Option<String>,
    /// A search was asked for while the folder was still unread.
    vault_waits: bool,
    pub vault_results: Vec<crate::vault_search::VaultHit>,
    /// Matching files and matches in them, including those past the cap on
    /// `vault_results`.
    pub vault_file_count: usize,
    pub vault_match_count: usize,
    pub vault_truncated: bool,
    /// The query the results are really for, when a word had to be corrected.
    pub vault_corrected: Option<String>,
    /// File texts the search scans. Dropped when the page closes.
    vault_corpus: std::sync::Arc<crate::vault_search::Corpus>,
    /// Monotonic request counter; a `VaultSearchDone` whose seq != this is stale.
    pub vault_seq: u64,
    /// Cursor over the *visible* (non-collapsed) flattened match list.
    pub vault_cursor: usize,
    /// Files whose result group the user has folded.
    pub vault_collapsed: HashSet<PathBuf>,
    /// Files showing all their hits, not only the best ones.
    pub vault_expanded: HashSet<PathBuf>,
    pub vault_viewport: Option<iced::widget::scrollable::Viewport>,
    /// Settings page (⌘,): a full reader-area page like the vault page. It
    /// draws over the current view without changing it, so closing it shows
    /// that view again unchanged.
    pub settings_open: bool,
    /// Keyboard cursor over `SettingsRow::visible()`.
    pub settings_cursor: usize,
    pub picker: Option<Picker>,
    /// What the picker's last row click did; see `PickerClick`.
    picker_click: PickerClick,
    /// Opt-in workspace navigator. Kept separate from the document's
    /// `ViewMode::Mindmap` state so entering/exiting it cannot disturb an open
    /// document mindmap or source view.
    pub full_mindmap: Option<FullMindmapState>,
    /// Monotonic across Full Mindmap sessions so a result from a mode that was
    /// exited cannot collide with a new same-path request after re-entry.
    pub full_mindmap_request_seq: u64,
    pub tree_viewport: Option<iced::widget::scrollable::Viewport>,
    pub outline_viewport: Option<iced::widget::scrollable::Viewport>,
    /// The tab list's last scroll position, to keep the active tab in view.
    pub tab_list_viewport: Option<iced::widget::scrollable::Viewport>,
    /// Latest window size, tracked via `window::resize_events` for ⌘⌥W
    /// fraction-of-window panel sizing. `None` until the first resize event.
    pub window_size: Option<iced::Size>,
    /// True when the window is in native fullscreen, where macOS hides the
    /// traffic-light buttons and the sidebar header needs no reserved gap.
    pub window_fullscreen: bool,
    /// When the latest window event that can precede a fullscreen transition
    /// arrived. Settle samples of the window mode are timed from it.
    pub window_mode_last_trigger: Option<std::time::Instant>,
    /// Whether a settle timer is in flight. A burst of Moved/Resized events
    /// shares that one timer instead of starting its own.
    pub window_mode_settle_armed: bool,
    /// The window frame's top-left corner, from `Opened` and `Moved`.
    /// `None` where the platform reports no position (Wayland).
    pub window_position: Option<iced::Point>,
    /// Whether the window was maximized (zoomed) when its frame last
    /// settled; a close uses it, since it cannot ask the window.
    pub window_maximized: bool,
    /// When the window last moved or resized. Its frame is saved once it
    /// has been still for `WINDOW_FRAME_SETTLE`.
    pub window_frame_changed_at: Option<std::time::Instant>,
    /// Whether the frame's settle timer is in flight. A burst of moves and
    /// resizes shares that one timer.
    pub window_frame_settle_armed: bool,
    pub overlay_viewport: Option<iced::widget::scrollable::Viewport>,
    pub body_viewport: Option<iced::widget::scrollable::Viewport>,
    pub last_body_range: std::cell::Cell<(usize, usize)>,
    pub last_scroll_at: Option<std::time::Instant>,
    /// The reader scrollbar's fade in and out, and its hover.
    pub reader_scroller: ScrollerFade,
    /// What is left of an eased keyboard scroll or jump.
    smooth_scroll: smooth_scroll::SmoothScroll,
    /// The copy number and block key ([`crate::render::copy_key`]) of the
    /// block copy button that copied last, while it shows a check.
    pub copy_flash: Option<(u64, usize)>,
    pub copy_flash_seq: u64,
    /// Pixels per tick while a reader selection drag is past the viewport
    /// edge; `None` stops the tick.
    pub reader_autoscroll: Option<f32>,
    pub sidebar_width: f32,
    pub sidebar_drag: Option<f32>,
    /// Shared with the worker that prepares large documents (MDV-032).
    pub(crate) hl_cache: std::sync::Arc<std::sync::Mutex<crate::highlight::HlCache>>,
    /// Bumped whenever the reader's AST is replaced; a prepared document
    /// from an older generation is dropped (MDV-032).
    pub(crate) prepare_generation: u64,
    /// Document diagram renders dispatched and not yet landed (MDV-034).
    pub(crate) diagrams_in_flight: HashSet<(u64, u32)>,
    /// The mind-map panel target whose diagrams were last primed.
    pub(crate) diagram_panel_primed: Option<BlockId>,
    /// Messages handled, for work done every so many of them.
    updates: u32,
    data_colors: std::cell::RefCell<Option<(u64, Palette, crate::render::DataColors)>>,
    pub(crate) height_cache: crate::virt::HeightCache,
    /// `(id, content key)` of each block of the last parse, and the file it
    /// came from: the next parse of the same file carries ids over (MDV-033).
    pub(crate) ast_identity: Vec<(BlockId, u64)>,
    pub(crate) ast_identity_file: Option<PathBuf>,
    pub toast: Option<Toast>,
    pub toast_seq: u64,
    refresh_seq: u64,
    /// Invalidates a file-refresh read when the visible document or an
    /// overlapping save advances while that read is in flight.
    file_refresh_generation: u64,
    pending_refresh: Option<RefreshTracker>,
    pending_refresh_file: Option<PendingRefreshFile>,
    pending_refresh_workspace: Option<PendingRefreshWorkspace>,
    /// The scan of the open folder that is still running.
    pending_folder_scan: Option<PendingFolderScan>,
    folder_scan_seq: u64,
    /// How long opening a folder waits for its files; tests change it.
    scan_grace: std::time::Duration,
    pending_refresh_full_mindmap_workspace: Option<PendingFullMindmapWorkspaceLoad>,
    pending_clipboard_copy: Option<String>,
    /// Persistent neutral progress feedback for the active Full Mindmap
    /// verification wave. Kept separate from attention/error toasts so a
    /// blocked action never loses its own priority or expiry timing.
    pub full_mindmap_progress: Option<FullMindmapProgress>,
    pub custom_themes: Vec<crate::theme_load::CustomTheme>,
    pub theme_id: crate::theme::ThemeId,
    /// Theme active before opening the live-preview theme picker, restored on
    /// Esc or click outside.
    theme_preview_origin: Option<crate::theme::ThemeId>,
    /// Unsaved in-memory scratch documents (`rmdv-scratch://...` -> text),
    /// persisted in app data across launches until saved to disk or closed.
    scratch_notes: std::collections::BTreeMap<PathBuf, String>,
    /// Where `scratch_notes` are saved (`None` in tests).
    scratch_store: Option<PathBuf>,
    pub image_cache: ImageCache,
    pub zoom_url: Option<String>,
    pub view_mode: ViewMode,
    pub editor: Option<iced::widget::text_editor::Content>,
    source_view: source_view::SourceView,
    /// The pointer is in the toolbar's top band (Toolbar: On hover).
    toolbar_hovered: bool,
    /// The hover toolbar is shown: while hovered, and for a short delay after.
    toolbar_revealed: bool,
    /// Bumped on every band enter and leave; a hide delay that started under
    /// an older generation does nothing.
    toolbar_hover_generation: u64,
    /// Where the hover band last sat in the widget tree (`App::toolbar_band_slot`).
    toolbar_band_at: Option<ToolbarBandSlot>,
    /// The hidden sidebar shows over the content, because the pointer came
    /// to the left window edge (`App::sidebar_peek_hover`).
    sidebar_peek: bool,
    /// The pointer is over the peek.
    sidebar_peek_hovered: bool,
    /// Bumped on every peek enter and leave; a hide delay that started under
    /// an older generation does nothing.
    sidebar_peek_generation: u64,
    /// The peek is sliding back out: it still draws, but takes no input.
    sidebar_peek_retracting: bool,
    /// Last document text known to have been persisted successfully. `source`
    /// may contain unsaved edits after the source view was left.
    pub saved_source: String,
    pub dirty: bool,
    /// Undo and redo of `editor`. Cleared wherever `editor` is replaced.
    pub edit_history: crate::history::EditHistory,
    pub is_data_doc: bool,
    /// What to say once a save that changed the file's encoding is through.
    widened: Option<String>,
    /// Set when the open document cannot be edited or saved. It goes with
    /// the text that was loaded, so a rename of the file does not change it.
    view_only: Option<ViewOnly>,
    /// Opens every document read-only, in the reader ([`App::reader_for_test`]).
    #[cfg(test)]
    view_only_for_test: Option<ViewOnly>,
    /// ⌘A in the reader selected the whole document. ⌘C then copies the
    /// plain text of every block, including folded and off-screen ones.
    pub reader_select_all: bool,
    pub folded: HashSet<crate::ast::BlockId>,
    pub hovered_heading: Option<crate::ast::BlockId>,
    pub fold_chord_pending: bool,
    pub mindmap_collapsed: HashSet<crate::ast::BlockId>,
    /// The preview panel shows. Both levels of the Mindmap (folder and
    /// document) share the panel's state; only an explicit choice changes it.
    pub mindmap_panel_open: bool,
    pub mindmap_selected: Option<crate::ast::BlockId>,
    /// What the preview panel actually renders. Lags `mindmap_selected` by a
    /// short debounce during arrow-key navigation: rebuilding the rendered
    /// slice (shaping + highlighting up to MIND_PANEL_MAX_BLOCKS) on every
    /// key-repeat press churns multi-MB allocations per frame.
    pub mindmap_panel_shown: Option<crate::ast::BlockId>,
    /// Generation counter pairing debounce timers with the latest selection;
    /// a stale timer's `MindmapPanelSettle` is ignored.
    mindmap_panel_settle_gen: u64,
    pub mindmap_panel_width: f32,
    /// Current step in the ⌘⌥W width cycle (indexes `MIND_PANEL_FRACS`).
    pub mindmap_panel_step: usize,
    pub mindmap_panel_drag: Option<(f32, Option<f32>)>,
    pub mindmap_autocenter: bool,
    /// Cumulative macOS magnification delivered by the native pinch bridge.
    /// The canvas records its own baseline when mounted, so this is only an
    /// input stream and does not persist a document's zoom level.
    pub mindmap_native_pinch_log: f64,
    /// Full Mindmap has a distinct canvas state and therefore its own input
    /// stream. Keeping them separate prevents a mode switch from replaying a
    /// gesture into the other graph.
    pub full_mindmap_native_pinch_log: f64,
    /// The latest zoom button press for the document mind map and for Full
    /// Mindmap. Each canvas keeps its own zoom; see
    /// [`crate::mindmap::ZoomRequest`].
    pub mindmap_zoom_request: crate::mindmap::ZoomRequest,
    pub full_mindmap_zoom_request: crate::mindmap::ZoomRequest,
    /// The image viewer's latest zoom button or key, and its own native
    /// pinch stream; see [`crate::zoom_viewer`].
    pub image_zoom_request: crate::mindmap::ZoomRequest,
    pub image_zoom_pinch_log: f64,
    /// Pinch over the reader, collected into font steps.
    pub(crate) reader_zoom: gestures::ZoomAccumulator,
    /// The latest reader zoom flush that changed the font; its trailing
    /// [`Message::ReaderZoomSave`] writes prefs.
    reader_zoom_save: u64,
    /// The sharper raster of the diagram open in the viewer, and the last
    /// request id given out; see `zoom_raster`.
    image_zoom_raster: Option<ZoomRaster>,
    image_zoom_raster_seq: u64,
    /// Cached mindmap layout, lazily rebuilt from (ast, file, mindmap_collapsed).
    /// Every mutation of those inputs must invalidate it or atomically replace
    /// it with a layout built from the new state.
    /// RefCell so `view(&self)` can populate it on first read.
    mindmap_layout: std::cell::RefCell<
        Option<(
            std::sync::Arc<Vec<crate::mindmap::MNode>>,
            iced::Size,
            std::sync::Arc<
                std::collections::HashMap<crate::ast::BlockId, Vec<crate::data_mindmap::PathSeg>>,
            >,
        )>,
    >,
    /// Changes whenever the Document Mindmap graph is invalidated. The canvas
    /// uses this to re-center the focused node after collapse/expand relayouts.
    mindmap_layout_generation: std::cell::Cell<u64>,
    /// Pretty-printed subtree for the data-doc mindmap leaf panel, keyed by the
    /// shown node id. Recomputed when `mindmap_panel_shown` changes; cleared by
    /// `invalidate_mindmap_layout`.
    mindmap_data_panel: std::cell::RefCell<Option<(crate::ast::BlockId, String)>>,
    /// Bumped whenever `workspace_files` is replaced; keys `file_finder_memo`.
    workspace_files_rev: u64,
    /// Bumped whenever a new workspace snapshot replaces the tree; lazy
    /// sidebar folder scans from an older snapshot are dropped.
    workspace_epoch: u64,
    /// Expanded folders already given a dedicated scan in this epoch, so a
    /// folder that stays incomplete is never re-requested in a loop.
    sidebar_folder_scans: HashSet<PathBuf>,
    /// Latest file-finder results; see `filtered_files`.
    file_finder_memo: std::cell::RefCell<Option<FileFinderMemo>>,
    /// T3 — diagram render cache. T4 will populate it from a pre-walk +
    /// `iced::Task::perform` of `diagram::render_blocking`.
    pub diagram_cache: crate::diagram::DiagramCache,
    /// Stable digest of the current palette. Refreshed on every theme change
    /// so the diagram cache (keyed on `(hash, theme_id)`) is invalidated for
    /// the new palette automatically.
    pub diagram_theme_id: u32,
    /// Pre-rasterized image::Handle of the diagram currently shown in the
    /// zoom overlay. `None` when overlay shows a normal raster/svg image.
    /// Using image::Handle lets diagrams and images share one viewer
    /// (`crate::zoom_viewer`). Handle clones are cheap (Arc inside).
    pub zoom_diagram: Option<iced::widget::image::Handle>,
    /// Line numbers (0-based) for each block in `ast`, parallel to `ast`.
    /// Built from `parser::parse`'s byte-offset return via `build_byte_to_line`.
    pub block_lines: Vec<u32>,
    /// Set by IPC `Open { line, section }` so the subsequent `FileLoaded`
    /// can finish navigation once the AST/block_lines exist.
    pub pending_nav: Option<PendingNav>,
    /// IPC file activation waits here while Full Mindmap exits and, when
    /// needed, reconciles a stale hidden-file workspace snapshot.
    pending_ipc_file_open: Option<PendingIpcFileOpen>,
    /// In-flight screenshot: target PNG path + an optional deferred IPC reply
    /// sender. `Cmd::Screenshot` stashes `Some(tx)` so the client blocks until
    /// the file is written; the palette command stashes `None` (toast only).
    /// `Message::ScreenshotCaptured` writes the file and replies if a sender
    /// is present.
    /// `rmdv search` replies once its results arrive: the request id and
    /// sender wait here for `Message::VaultSearchDone`. The third field is
    /// the `vault_seq` of the search it waits for, bound when that search
    /// starts; a later search or reopening the page cancels the reply.
    pub pending_ipc_search: Option<(u64, IpcReplySlot, Option<u64>)>,
    pub pending_screenshot: Option<(
        std::path::PathBuf,
        Option<
            std::sync::Arc<
                std::sync::Mutex<Option<futures::channel::oneshot::Sender<crate::ipc::Response>>>,
            >,
        >,
    )>,
    /// Windowed-rendering state for the body (display list, prefix sums,
    /// rendered range + hysteresis band). Rebuilt only in `update` — on doc
    /// load/reparse, fold changes, font changes, measured-height feedback,
    /// goto jumps, and scroll-band exits — and read by `view`/`render`.
    pub(crate) virt_window: crate::virt::VirtWindow,
    /// AST index of an in-flight navigation target. While set, a band-exit
    /// rebuild recenters the window on the target instead of the raw offset,
    /// so the estimate snap can't evict the block the precise scroll op needs.
    /// Cleared on the first scroll event after the jump.
    pub(crate) nav_anchor: Option<usize>,
    /// User preferences (persisted to `~/.config/rmdv/prefs.json`).
    pub prefs: crate::prefs::Prefs,
    /// The open tabs (#90), one list for every workspace. Persisted into
    /// `prefs.json` as `tabs`.
    pub tabs: crate::tabs::Tabs,
    /// What the app pushed to the native menu bar last (MDV-048 P8).
    menu_pushed: menu_bar::MenuPushed,
    /// A tab from another workspace waits for that workspace to open; it
    /// is then activated.
    pending_tab_switch: Option<PendingTabSwitch>,
    /// A left press on a tab row, until the button goes up.
    tab_press: Option<TabPress>,
    /// The tab row under the pointer, for its hover fill.
    tab_hovered: Option<usize>,
    /// The tab list's height while its divider is dragged or after; none
    /// is the default.
    tab_list_height: Option<f32>,
    tab_split_drag: Option<TabSplitDrag>,
    /// The pointer is over the line under the tab list, and its last window
    /// y there.
    tab_split_hovered: bool,
    tab_split_pointer_y: Option<f32>,
    /// The tree or ⌘P asked for this file in a new tab; the next
    /// open of it inserts a tab instead of replacing the active one.
    pending_new_tab: Option<PathBuf>,
    /// Open "save before closing?" confirmation; it owns the keyboard while
    /// set.
    close_confirm: Option<CloseConfirm>,
    /// A close that waits for this save (the text it writes) to succeed.
    close_after_save: Option<CloseAfterSave>,
    /// The window close was sent; no further close request applies.
    window_closing: bool,
    /// Files are being dragged over the window: the drop highlight shows.
    drop_hover: bool,
    /// Recent files and folders that still exist, for the welcome page.
    recent: crate::recent::Recent,
    /// Where the recent list is stored; tests use a private file.
    recent_store: Option<PathBuf>,
    /// Where each file was last read, newest first.
    reading_log: crate::reading_log::ReadingLog,
    reading_log_store: Option<PathBuf>,
    /// Tabs closed in this session, for ⌘⇧T: the place each had in the
    /// list, and the tab. The last closed is last.
    closed_tabs: Vec<(usize, crate::tabs::Tab)>,
    /// The rows of the open Go to Heading or Follow Link list.
    jump_list: reading::JumpList,
    /// The primary modifier (⌘ on macOS, Ctrl elsewhere) is held: a click
    /// in the file tree opens a new tab, a web link opens behind rmdv.
    pub primary_modifier_held: bool,
    tabs_persist_generation: u64,
    tabs_persist_pending: bool,
    tab_activation_generation: u64,
    pending_tab_restore: Option<PendingTabRestore>,
    /// A reader position (0–1) that waits for the reader's first viewport
    /// report after a tab switch or a Back/Forward stop.
    body_restore: Option<crate::reading_log::Position>,
    /// The reader's top line, as last read off the page.
    top_line: Option<TopLine>,
    /// The content height the measured block heights belong to; `None` while
    /// a pass over a new window of blocks is under way, which brings its own.
    measured_content_h: Option<f32>,
    /// The app itself scrolled the reader; the next report is no sign that
    /// the reader moved on from a jump.
    reader_scroll_expected: bool,
    /// Block and row at the reader's top when the find bar opened.
    search_from: Option<(usize, usize)>,
    /// The reader's viewport from before the open file replaced another.
    last_file_viewport: Option<iced::widget::scrollable::Viewport>,
    /// Back and Forward navigation history.
    history: NavHistory,
    /// The pill of the two-finger swipe under way.
    swipe_hint: Option<swipe_hint::SwipeHint>,
    /// The link under the pointer; its destination shows bottom left.
    hovered_link: Option<HoveredLink>,
    /// The loaded preview of a hovered link, by its URL as written.
    link_preview: Option<(String, crate::link_preview::LinkPreview)>,
    /// Where the pointer was when the preview opened: the card stays there
    /// while the pointer moves along the link.
    link_preview_at: Option<iced::Point>,
    /// Counts link hovers; a preview loaded for an older one is dropped.
    link_preview_token: u64,
    /// Links handed to the OS, with whether they open in the background.
    /// Tests record them here instead of launching a browser.
    #[cfg(test)]
    pub(super) external_opens: Vec<(String, bool)>,
    /// Where tests save preferences instead of the user's file.
    prefs_persistence_path: Option<PathBuf>,
    watcher_generation: u64,
    pending_watcher_reload: Option<PendingWatcherReload>,
    /// The newest read under way of each local image, by cache key.
    pending_image_reads: HashMap<String, u64>,
    image_read_generation: u64,
    /// A downloaded + verified update awaiting user-initiated install. Drives
    /// the update banner. `None` until the background check finds a newer build.
    pub pending_update: Option<crate::update::ReadyUpdate>,
    /// The WYSIWYG document (MDV-051); empty for a document it does not edit.
    rich: rich::Rich,
    changes: changes::Changes,
    /// The version the person put off; not offered again until the next
    /// launch.
    update_later: Option<String>,
    /// The window was created transparent, so window glass can show. Set at
    /// launch from the saved glass mode (macOS only).
    glass_capable: bool,
    /// The window that hosts the glass blur view, once it exists.
    glass_window: Option<iced::window::Id>,
    /// The last (visible, dark) state pushed to the blur view.
    glass_applied: Option<(bool, bool)>,
    /// The main window handle used to tint the native title bar on Windows.
    #[allow(dead_code)]
    titlebar_window: Option<iced::window::Id>,
    /// Last `(caption_rgb, text_rgb, border_rgb, dark)` pushed to the title bar.
    #[allow(dead_code)]
    titlebar_applied: Option<(u32, u32, u32, bool)>,
    /// The system's appearance settings, as last reported.
    system: crate::system_look::SystemLook,
    /// This window has the keyboard; its chrome is quieter while it does not.
    window_active: bool,
    /// The last unsaved-edits mark pushed to the window's close button.
    edited_shown: bool,
}

#[cfg(test)]
fn test_prefs_persistence_path() -> PathBuf {
    static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
    std::env::temp_dir().join(format!(
        "rmdv-app-prefs-test-{}-{}.json",
        std::process::id(),
        NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
    ))
}

impl Default for App {
    fn default() -> Self {
        let (reading_log, reading_log_store) = reading::load_reading_log();
        let mode = ThemeMode::System;
        // Tests must not depend on the settings of the machine they run on.
        #[cfg(not(test))]
        let system = crate::system_look::current();
        #[cfg(test)]
        let system = crate::system_look::SystemLook::default();
        let preset = theme::system_preset(system.dark);
        // Migrate legacy `mdv` config into `rmdv` before the first read.
        #[cfg(not(test))]
        crate::config_migrate::run();
        #[cfg(not(test))]
        let prefs = crate::prefs::load();
        #[cfg(test)]
        let prefs = crate::prefs::Prefs::default();
        let tab_list_height_pref = prefs.tab_list_height;
        let glass_capable = crate::macos_vibrancy::launch_transparent(prefs.glass);
        let font_scale = crate::prefs::clamp_font_scale(prefs.font_scale);
        let (show_hidden, mindmap_autocenter) = (prefs.show_hidden, prefs.mindmap_autocenter);
        let app = Self {
            file: None,
            source: String::new(),
            source_words: crate::word_count::Words::default(),
            source_chars: 0,
            ast: Vec::new(),
            theme_mode: mode,
            theme_preset: preset,
            palette: theme::palette_for(preset).with_soft_syntax(prefs.soft_syntax),
            typography: Typography::DEFAULT
                .scaled(font_scale)
                .with_line_spacing(prefs.line_spacing),
            typography_base: Typography::DEFAULT,
            font_scale,
            line_spacing: prefs.line_spacing,
            show_footer: prefs.show_footer,
            error: None,
            error_path: None,
            generic_load: None,
            query: String::new(),
            matches: Matches::default(),
            match_idx: 0,
            search_generation: 0,
            search_pending: false,
            search_open: false,
            workspace: None,
            workspace_files: Vec::new(),
            workspace_sidebar_files: tree::SidebarFileIndex::default(),
            workspace_tree: None,
            workspace_snapshot_show_hidden: show_hidden,
            workspace_truncated: false,
            wiki_image_cache: HashMap::new(),
            broken_links: HashSet::new(),
            link_complete: None,
            external_conflict: None,
            // Set by `App::new`, so tests write no drafts.
            drafts: Default::default(),
            launch_store: None,
            history_root: {
                #[cfg(test)]
                {
                    Some(test_prefs_persistence_path().with_extension("history"))
                }
                #[cfg(not(test))]
                {
                    crate::local_history::default_root()
                }
            },
            show_hidden,
            expanded: HashSet::new(),
            sidebar_open: false,
            sidebar_tab: SidebarTab::Files,
            tree_cursor: 0,
            tree_cursor_shown: false,
            outline_cursor: 0,
            outline_sections: Vec::new(),
            overlay: Overlay::None,
            overlay_query: String::new(),
            overlay_selected: 0,
            list_pointer: ListPointer::default(),
            context_menu: None,
            tree_rename: None,
            tree_new_folders: Vec::new(),
            tree_last_click: None,
            reader_keys: false,
            tree_opening: None,
            right_press_at: None,
            reader_menu_target: None,
            vault_open: false,
            vault_query: String::new(),
            vault_searched_query: None,
            vault_waits: false,
            vault_results: Vec::new(),
            vault_file_count: 0,
            vault_match_count: 0,
            vault_truncated: false,
            vault_corrected: None,
            vault_corpus: Default::default(),
            vault_seq: 0,
            vault_cursor: 0,
            vault_collapsed: HashSet::new(),
            vault_expanded: HashSet::new(),
            vault_viewport: None,
            settings_open: false,
            settings_cursor: 0,
            picker: None,
            picker_click: PickerClick::Idle,
            full_mindmap: None,
            full_mindmap_request_seq: 0,
            tree_viewport: None,
            outline_viewport: None,
            tab_list_viewport: None,
            outline_spy_block: None,
            outline_hold: None,
            outline_hovered: false,
            window_size: None,
            window_fullscreen: false,
            window_mode_last_trigger: None,
            window_mode_settle_armed: false,
            window_position: None,
            window_maximized: false,
            window_frame_changed_at: None,
            window_frame_settle_armed: false,
            overlay_viewport: None,
            body_viewport: None,
            last_body_range: std::cell::Cell::new((0, 0)),
            last_scroll_at: None,
            reader_scroller: ScrollerFade::default(),
            smooth_scroll: smooth_scroll::SmoothScroll::default(),
            copy_flash: None,
            copy_flash_seq: 0,
            reader_autoscroll: None,
            sidebar_width: crate::prefs::clamp_sidebar_width(prefs.sidebar_width),
            sidebar_drag: None,
            hl_cache: Default::default(),
            prepare_generation: 0,
            diagrams_in_flight: HashSet::new(),
            diagram_panel_primed: None,
            updates: 0,
            data_colors: std::cell::RefCell::default(),
            height_cache: crate::virt::HeightCache::default(),
            ast_identity: Vec::new(),
            ast_identity_file: None,
            toast: None,
            toast_seq: 0,
            refresh_seq: 0,
            file_refresh_generation: 0,
            pending_refresh: None,
            pending_refresh_file: None,
            pending_refresh_workspace: None,
            pending_folder_scan: None,
            folder_scan_seq: 0,
            // A test's folder is always there at once, on a busy machine too.
            scan_grace: if cfg!(test) {
                std::time::Duration::from_secs(60)
            } else {
                folder_scan::SCAN_GRACE
            },
            pending_refresh_full_mindmap_workspace: None,
            pending_clipboard_copy: None,
            full_mindmap_progress: None,
            custom_themes: Vec::new(),
            theme_id: crate::theme::ThemeId::Preset(preset),
            theme_preview_origin: None,
            scratch_notes: std::collections::BTreeMap::new(),
            scratch_store: None,
            image_cache: ImageCache::default(),
            zoom_url: None,
            view_mode: ViewMode::Rendered,
            editor: None,
            source_view: Default::default(),
            toolbar_hovered: false,
            toolbar_revealed: false,
            toolbar_hover_generation: 0,
            toolbar_band_at: None,
            sidebar_peek: false,
            sidebar_peek_hovered: false,
            sidebar_peek_generation: 0,
            sidebar_peek_retracting: false,
            saved_source: String::new(),
            dirty: false,
            edit_history: crate::history::EditHistory::default(),
            is_data_doc: false,
            widened: None,
            view_only: None,
            #[cfg(test)]
            view_only_for_test: None,
            reader_select_all: false,
            folded: HashSet::new(),
            hovered_heading: None,
            fold_chord_pending: false,
            mindmap_collapsed: HashSet::new(),
            mindmap_panel_open: true,
            mindmap_selected: None,
            mindmap_panel_shown: None,
            mindmap_panel_settle_gen: 0,
            mindmap_panel_width: MIND_PANEL_DEFAULT,
            mindmap_panel_step: 0,
            mindmap_panel_drag: None,
            mindmap_autocenter,
            mindmap_native_pinch_log: 0.0,
            full_mindmap_native_pinch_log: 0.0,
            mindmap_zoom_request: crate::mindmap::ZoomRequest::default(),
            full_mindmap_zoom_request: crate::mindmap::ZoomRequest::default(),
            image_zoom_request: crate::mindmap::ZoomRequest::default(),
            image_zoom_pinch_log: 0.0,
            reader_zoom: gestures::ZoomAccumulator::default(),
            reader_zoom_save: 0,
            image_zoom_raster: None,
            image_zoom_raster_seq: 0,
            mindmap_layout: std::cell::RefCell::new(None),
            mindmap_layout_generation: std::cell::Cell::new(0),
            mindmap_data_panel: std::cell::RefCell::new(None),
            workspace_files_rev: 0,
            workspace_epoch: 0,
            sidebar_folder_scans: HashSet::new(),
            file_finder_memo: std::cell::RefCell::new(None),
            diagram_cache: crate::diagram::DiagramCache::new(64),
            diagram_theme_id: 0,
            zoom_diagram: None,
            block_lines: Vec::new(),
            pending_nav: None,
            pending_ipc_file_open: None,
            pending_ipc_search: None,
            pending_screenshot: None,
            virt_window: crate::virt::VirtWindow::default(),
            nav_anchor: None,
            // `App::new` restores the saved tabs; a bare default (tests)
            // starts without any.
            tabs: crate::tabs::Tabs::default(),
            prefs,
            menu_pushed: menu_bar::MenuPushed::default(),
            pending_tab_switch: None,
            tab_press: None,
            tab_hovered: None,
            tab_list_height: tab_list_height_pref,
            tab_split_drag: None,
            tab_split_hovered: false,
            tab_split_pointer_y: None,
            pending_new_tab: None,
            close_confirm: None,
            close_after_save: None,
            window_closing: false,
            drop_hover: false,
            recent: {
                #[cfg(not(test))]
                {
                    crate::recent::load().existing()
                }
                #[cfg(test)]
                {
                    crate::recent::Recent::default()
                }
            },
            recent_store: {
                #[cfg(not(test))]
                {
                    crate::recent::store_path()
                }
                #[cfg(test)]
                {
                    Some(test_prefs_persistence_path().with_extension("recent.json"))
                }
            },
            reading_log,
            reading_log_store,
            closed_tabs: Vec::new(),
            jump_list: reading::JumpList::default(),
            primary_modifier_held: false,
            tabs_persist_generation: 0,
            tabs_persist_pending: false,
            tab_activation_generation: 0,
            pending_tab_restore: None,
            body_restore: None,
            top_line: None,
            measured_content_h: Some(0.0),
            reader_scroll_expected: false,
            search_from: None,
            last_file_viewport: None,
            history: NavHistory::default(),
            swipe_hint: None,
            hovered_link: None,
            link_preview: None,
            link_preview_at: None,
            link_preview_token: 0,
            #[cfg(test)]
            external_opens: Vec::new(),
            prefs_persistence_path: {
                #[cfg(test)]
                {
                    Some(test_prefs_persistence_path())
                }
                #[cfg(not(test))]
                {
                    None
                }
            },
            watcher_generation: 0,
            pending_watcher_reload: None,
            pending_image_reads: HashMap::new(),
            image_read_generation: 0,
            pending_update: None,
            rich: rich::Rich::default(),
            changes: changes::Changes::default(),
            update_later: None,
            glass_capable,
            glass_window: None,
            glass_applied: None,
            titlebar_window: None,
            titlebar_applied: None,
            system,
            window_active: true,
            edited_shown: false,
        };
        app
    }
}

impl App {
    /// Record a new theme-provided typography base and re-apply the current
    /// font-zoom factor on top of it.
    fn set_typography_base(&mut self, base: Typography) {
        self.typography_base = base;
        self.rebuild_typography();
    }

    /// Rebuild `typography` from the theme base, font zoom, and line spacing.
    /// The reading column's cap: the Reading width setting at the current
    /// body size, so a font zoom keeps the characters per line.
    fn reading_max_width(&self) -> f32 {
        self.prefs
            .reading_width
            .max_width(self.typography.body_size)
    }

    /// Width of the reading column in a reader `width` wide.
    fn reading_column_width(&self, width: f32) -> f32 {
        (width - 2.0 * BODY_SIDE_PAD).min(self.reading_max_width())
    }

    fn rebuild_typography(&mut self) {
        self.typography = self
            .typography_base
            .scaled(self.font_scale)
            .with_line_spacing(self.line_spacing);
    }

    /// Adjust the font-zoom factor (clamped) and rebuild `typography` from the
    /// current theme base. Returns the resulting body size for the toast.
    fn adjust_font_scale(&mut self, factor: f32) -> f32 {
        self.font_scale = crate::prefs::clamp_font_scale(self.font_scale * factor);
        self.rebuild_typography();
        self.prefs.font_scale = self.font_scale;
        self.save_prefs();
        self.typography.body_size
    }

    /// `steps` ⌘+ (positive) or ⌘− (negative) steps at once, each clamped
    /// as [`Self::adjust_font_scale`] clamps it, with one typography rebuild.
    /// It does not write prefs: a gesture flushes many times, and the caller
    /// writes once when it pauses.
    fn step_font_scale(&mut self, steps: i32) -> f32 {
        let factor = if steps > 0 { 1.1 } else { 1.0 / 1.1 };
        let mut scale = self.font_scale;
        for _ in 0..steps.unsigned_abs() {
            scale = crate::prefs::clamp_font_scale(scale * factor);
        }
        if scale != self.font_scale {
            self.font_scale = scale;
            self.rebuild_typography();
            self.prefs.font_scale = self.font_scale;
        }
        self.typography.body_size
    }

    /// After a font size change: drop the measured heights, rebuild the
    /// reader window, and show `toast`.
    fn font_size_changed(&mut self, toast: String) -> Task<Message> {
        let reader = self.remeasure_reader();
        let preview_measure = self.refresh_full_mindmap_preview_heights();
        Task::batch([reader, preview_measure, self.show_toast(toast)])
    }

    /// Drop the block heights measured in the old type and measure again,
    /// keeping the line being read at the top.
    fn remeasure_reader(&mut self) -> Task<Message> {
        self.keeping_place(|app| {
            app.height_cache.forget_measured();
            app.rebuild_virt_here();
            app.measure_window_heights()
        })
    }

    /// Install a theme's typography. Block heights are measured again only
    /// when the type really changed: most themes share one.
    fn switch_typography(&mut self, base: Typography) -> Task<Message> {
        let before = self.typography;
        self.set_typography_base(base);
        if self.typography == before {
            Task::none()
        } else {
            self.remeasure_reader()
        }
    }

    /// Install a theme's palette. Every theme change goes through here so the
    /// Soft syntax option and the system's accent and contrast are never
    /// skipped.
    fn apply_palette(&mut self, palette: Palette) {
        self.palette = palette
            .with_system_accent(self.system.accent)
            .with_soft_syntax(self.prefs.soft_syntax)
            .with_increased_contrast(self.system.increase_contrast);
        // The held match was found by its color.
        self.release_match();
    }

    /// The current theme's palette before the Soft syntax option.
    fn theme_palette(&self) -> Palette {
        self.palette_of(&self.theme_id)
    }

    /// A theme's own palette.
    fn palette_of(&self, id: &theme::ThemeId) -> Palette {
        match id {
            theme::ThemeId::Custom(slug) => self
                .custom_themes
                .iter()
                .find(|t| &t.slug == slug)
                .map(|t| t.palette)
                .unwrap_or_else(|| theme::palette_for(self.theme_preset)),
            theme::ThemeId::Preset(p) => theme::palette_for(*p),
        }
    }

    /// Write `prefs` to the isolated test path when one is set, otherwise to
    /// the user's config.
    fn save_prefs(&self) {
        if let Some(path) = self.prefs_persistence_path.as_deref() {
            crate::prefs::save_to(path, &self.prefs);
        } else {
            crate::prefs::save(&self.prefs);
        }
    }

    /// Remember the sidebar width for the next launch; one write per drag.
    fn save_sidebar_width(&mut self) {
        if self.prefs.sidebar_width != self.sidebar_width {
            self.prefs.sidebar_width = self.sidebar_width;
            self.save_prefs();
        }
    }

    fn invalidate_pending_watcher_reload(&mut self) {
        self.watcher_generation = self.watcher_generation.wrapping_add(1);
        self.pending_watcher_reload = None;
    }

    fn begin_watcher_reload(&mut self, path: PathBuf) -> Option<PendingWatcherReload> {
        if self.file.as_ref() != Some(&path) || self.pending_tab_restore.is_some() {
            return None;
        }
        self.watcher_generation = self.watcher_generation.wrapping_add(1);
        let request = PendingWatcherReload {
            generation: self.watcher_generation,
            path,
        };
        self.pending_watcher_reload = Some(request.clone());
        Some(request)
    }

    fn watcher_reload_is_current(&self, request: &PendingWatcherReload) -> bool {
        self.watcher_generation == request.generation
            && self.pending_watcher_reload.as_ref() == Some(request)
            && self.file.as_ref() == Some(&request.path)
            && self.pending_tab_restore.is_none()
    }

    /// Return the current source in an Arc so read-only Full Mindmap parsing
    /// does not clone a `String` on the update thread. The worker performs the
    /// one owned conversion required by the parser off-thread.
    fn source_snapshot_for_preview(&self) -> Arc<str> {
        Arc::from(self.source.as_str())
    }

    fn sync_editor_to_source(&mut self) -> bool {
        let Some(text) = self.editor.as_ref().map(|editor| editor.text()) else {
            return false;
        };
        if text == self.source {
            self.dirty = self.source != self.saved_source;
            return false;
        }
        self.bump_file_refresh_generation();
        self.source = text;
        self.reparse_source();
        self.dirty = self.source != self.saved_source;
        true
    }

    fn unsaved_edits_open_message(&self) -> String {
        format!(
            "unsaved edits in {}; save or discard before opening another",
            self.file
                .as_ref()
                .map(|p| p.display().to_string())
                .unwrap_or_default()
        )
    }

    /// Guard a file open while the current document has unsaved edits.
    /// Opening that same document again only returns to it, keeping the
    /// edits, so leaving it (Full Mindmap, vault search, a picker) is never a
    /// dead end. Any other file stays blocked until the edits are saved.
    fn block_file_open_if_dirty(&mut self, target: &Path) -> Option<Task<Message>> {
        // A committed draft makes the document dirty, so the commit's task
        // goes with the answer below; with no change it has nothing to do.
        let commit = match self.rich_resolve_src(true) {
            Err(held) => return Some(held),
            Ok(commit) => commit,
        };
        if !self.dirty_after_autosave() {
            return None;
        }
        let blocked = self.block_dirty_file_open(target);
        Some(Task::batch([commit, blocked]))
    }

    fn block_dirty_file_open(&mut self, target: &Path) -> Task<Message> {
        let same_file = self.file.as_ref().is_some_and(|current| {
            current == target
                || canonicalize_existing_path(current.clone())
                    == canonicalize_existing_path(target.to_path_buf())
        });
        if same_file {
            self.overlay = Overlay::None;
            self.picker = None;
            self.vault_open = false;
            if self.full_mindmap.is_some() {
                return self.exit_full_mindmap(false);
            }
            return Task::none();
        }
        let name = self
            .file
            .as_ref()
            .and_then(|p| p.file_name())
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        self.show_unsaved_edits_toast(format!(
            "unsaved edits in {name} \u{2014} press \u{2318}S to save before opening another file"
        ))
    }

    fn cancel_refresh_tracking(&mut self) {
        self.pending_refresh = None;
        self.pending_refresh_file = None;
        self.pending_refresh_workspace = None;
        self.pending_refresh_full_mindmap_workspace = None;
    }

    fn bump_file_refresh_generation(&mut self) {
        self.file_refresh_generation = self.file_refresh_generation.wrapping_add(1);
        // Any newer file intent (open, tab switch, refresh, save, edit) also
        // outdates a document still being prepared (MDV-032).
        self.prepare_generation = self.prepare_generation.wrapping_add(1);
    }

    /// A tab switch's read is the newest file intent: older generic loads and an
    /// in-flight refresh must not land after it and override the tab.
    fn supersede_file_loads(&mut self) {
        self.cancel_refresh_tracking();
        self.bump_file_refresh_generation();
    }

    fn load_file_unless_dirty(&mut self, path: PathBuf) -> Task<Message> {
        self.cancel_refresh_tracking();
        if let Some(blocked) = self.block_file_open_if_dirty(&path) {
            return blocked;
        }
        let checkpoint = self.checkpoint_active_tab();
        self.invalidate_pending_tab_restore();
        Task::batch([checkpoint, self.begin_generic_file_load(path)])
    }

    fn begin_generic_file_load(&mut self, path: PathBuf) -> Task<Message> {
        self.cancel_refresh_tracking();
        self.bump_file_refresh_generation();
        let generation = self.file_refresh_generation;
        self.generic_load = Some((generation, path.clone()));
        Task::perform(load_file(path), move |result| Message::FileLoadCompleted {
            generation,
            result,
        })
    }

    /// Apply file contents after the caller has established async ownership
    /// and rechecked the dirty guard. Refresh uses this directly so the common
    /// state transition does not cancel its still-pending workspace leg.
    /// Read a local image off the UI thread. Only the newest read of a file
    /// counts: an older one that ends later must not bring back old pixels.
    fn read_image(&mut self, key: String) -> Task<Message> {
        self.image_read_generation = self.image_read_generation.wrapping_add(1);
        let generation = self.image_read_generation;
        self.pending_image_reads.insert(key.clone(), generation);
        Task::perform(read_local_image(key), move |(key, result)| {
            Message::LocalImageRead {
                key,
                generation,
                result,
            }
        })
    }

    /// Start loading the open document's images that are not cached yet:
    /// remote URLs over HTTP, local files from disk. Both land in the
    /// byte-budgeted `image_cache` through `Message::ImageFetched`.
    fn prime_document_images(&mut self) -> Vec<Task<Message>> {
        let mut fetches: Vec<Task<Message>> = Vec::new();
        let mut urls = Vec::new();
        for (_id, block) in &self.ast {
            collect_image_urls(block, &mut urls);
        }
        for url in urls {
            {
                let url = &url;
                if is_remote_url(url) {
                    if !self.image_cache.contains_key(url) {
                        self.image_cache.insert(url.clone(), ImageState::Loading);
                        let url = url.clone();
                        fetches.push(Task::perform(fetch_image(url), |(url, result)| {
                            Message::ImageFetched(url, result)
                        }));
                    }
                } else if let Some(key) = local_image_key(url, self.file.as_deref()) {
                    // Read local images off the UI thread into the budgeted
                    // cache, so `view()` never touches the filesystem. A
                    // missing file is retried on the next load, because an
                    // agent may write the image after the document.
                    let shown = matches!(
                        self.image_cache.get(&key),
                        Some(ImageState::Loaded(_) | ImageState::LoadedSvg { .. })
                    );
                    let loading = matches!(self.image_cache.get(&key), Some(ImageState::Loading));
                    // An opened image may have been written since: it is read
                    // again, and the last picture stays until then.
                    let reread = is_image_path(self.file.as_deref());
                    if !loading && (!shown || reread) {
                        if !shown {
                            self.image_cache.insert(key.clone(), ImageState::Loading);
                        }
                        fetches.push(self.read_image(key));
                    }
                }
            }
        }
        fetches
    }

    fn apply_loaded_file(&mut self, path: PathBuf, src: String) -> Task<Message> {
        // MDV-032: a large file is parsed and highlighted on a worker; the
        // open document stays on screen until it is ready.
        if src.len() >= crate::prepare::OFF_THREAD_BYTES {
            self.prepare_generation = self.prepare_generation.wrapping_add(1);
            let generation = self.prepare_generation;
            let hl = self.hl_cache.clone();
            let kind = document_kind(Some(path.as_path()));
            // A reload keeps the colors on screen rather than blink them off.
            let defer_long_code = self.file.as_deref() != Some(path.as_path());
            return Task::perform(
                async move {
                    tokio::task::spawn_blocking(move || {
                        let view_only = ViewOnly::of(&path, &src);
                        let prepared =
                            crate::prepare::prepare_document(&src, kind, &hl, defer_long_code);
                        (path, src, view_only, prepared)
                    })
                    .await
                    .map_err(|e| e.to_string())
                },
                move |result| Message::DocumentPrepared {
                    generation,
                    result: std::sync::Arc::new(result),
                },
            );
        }
        let view_only = ViewOnly::of(&path, &src);
        self.apply_loaded_file_now(path, src, view_only, None)
    }

    /// The prepared document of `apply_loaded_file`'s worker, when it is
    /// still the latest one asked for.
    pub(super) fn accept_prepared_document(
        &mut self,
        generation: u64,
        result: PreparedDocument,
    ) -> Task<Message> {
        if generation != self.prepare_generation {
            return Task::none();
        }
        if self.dirty_after_autosave() {
            // Typed into the old document while the new one was parsed.
            return self.show_unsaved_edits_toast(self.unsaved_edits_open_message());
        }
        let result = std::sync::Arc::try_unwrap(result).unwrap_or_else(|shared| (*shared).clone());
        match result {
            Ok((path, src, view_only, prepared)) => {
                self.apply_loaded_file_now(path, src, view_only, Some(prepared))
            }
            Err(error) => {
                self.error = Some(error);
                Task::none()
            }
        }
    }

    /// The line `nav` names in the open document.
    fn nav_line(&self, nav: &PendingNav) -> Option<u32> {
        nav.fragment
            .as_deref()
            .and_then(|fragment| self.fragment_line(fragment))
            .or(nav.line)
    }

    /// The line of the open document that `#fragment` leads to.
    pub(super) fn fragment_line(&self, fragment: &str) -> Option<u32> {
        let path = self.file.as_deref();
        if is_html_path(path) {
            let name = crate::compat::percent_decoded(fragment);
            return crate::compat::anchor_line(&self.source, &name).or_else(|| {
                let slug = slugify(&name);
                let mut sections = self.outline_sections.iter();
                sections.find(|s| slugify(&s.title) == slug).map(|s| s.line)
            });
        }
        line_for_fragment(&self.source, fragment, is_tex_path(path))
    }

    fn apply_loaded_file_now(
        &mut self,
        path: PathBuf,
        src: String,
        view_only: Option<ViewOnly>,
        mut prepared: Option<crate::prepare::Prepared>,
    ) -> Task<Message> {
        #[cfg(test)]
        let view_only = view_only.or(self.view_only_for_test);
        let uncolored = prepared
            .as_mut()
            .map(|p| std::mem::take(&mut p.uncolored))
            .unwrap_or_default();
        let pending_candidate = self.pending_tab_restore.clone();
        let pending_tab_restore = pending_candidate
            .clone()
            .filter(|pending| self.tab_restore_is_current(pending) && pending.tab.path == path);
        if pending_candidate.is_some() && pending_tab_restore.is_none() {
            self.invalidate_pending_tab_restore();
        }
        let switching_file = self.file.as_deref() != Some(path.as_path());
        // Read the stop being left before any state below changes.
        let history_restore = if switching_file {
            self.history_on_file_switch(&path)
        } else {
            None
        };
        let refresh_full_mindmap_preview = self.full_mindmap.as_ref().is_some_and(|full| {
            matches!(
                full.selected.as_ref(),
                Some(WorkspaceNodeId::File(selected)) if selected == &path
            )
        });
        let scratch = is_scratch_path(&path);
        self.bump_file_refresh_generation();
        if !scratch {
            self.remember_recent_file(&path);
        }
        let mut resume = Task::none();
        if switching_file {
            self.reader_keys = self.tree_opening.take().as_ref() != Some(&path);
        }
        if self.view_mode == ViewMode::Raw || self.editor.is_some() {
            self.leave_source_view();
        }
        let mut folder = Task::none();
        if self.workspace.is_none() && !scratch {
            if let Some(parent) = path.parent().map(PathBuf::from) {
                folder = self.show_folder(parent, false, false);
            }
        }
        // Ordinary navigation shows the file in the active tab (or a new
        // tab after ⌘-click); a tab switch already points at it. A reload of
        // the open file (live reload, ⌘R) leaves the tabs as they are.
        let reload = self.file.as_deref() == Some(path.as_path());
        if !scratch {
            self.reading_log.touch(&path);
        }
        if pending_tab_restore.is_none() && (!reload || self.pending_new_tab.is_some()) {
            self.show_file_in_tab(&path);
        }
        // A tab, Back, or a jump to a line brings its own position.
        if switching_file
            && !scratch
            && pending_tab_restore.is_none()
            && history_restore.is_none()
            && self.pending_nav.is_none()
            && !self.changes.lands_on(&path)
        {
            resume = self.resume_reading(&path);
        }
        self.persist_reading_log();
        // Opening a DIFFERENT file: the body scrollable's offset gets clamped
        // by iced on the next layout, but if the new content fits the viewport
        // no scroll notification ever fires — the stale viewport would poison
        // body-offset math. Watcher reloads of the same file keep it.
        if self.file.as_deref() != Some(path.as_path()) {
            // Kept when it was already gone: a second quick switch, before
            // any report.
            if let Some(viewport) = self.body_viewport.take() {
                self.last_file_viewport = Some(viewport);
            }
        }
        // A reload of the same file keeps the block at the top of the
        // viewport where it is, even when blocks above it changed (MDV-033).
        let place = if switching_file {
            self.search_from = None;
            self.top_line = None;
            None
        } else {
            self.place_now()
        };
        let view_only_before =
            std::mem::replace(&mut self.view_only, view_only).filter(|_| !switching_file);
        if !scratch {
            crate::encoding::accept(&path, &src);
        }
        self.source = src;
        let baseline = if scratch {
            String::new()
        } else {
            self.source.clone()
        };
        let text_before = std::mem::replace(&mut self.saved_source, baseline);
        let file_before = self.file.replace(path.clone());
        self.dirty = scratch && !self.source.is_empty();
        self.external_conflict = None;
        let recovered = if switching_file && !scratch {
            self.offer_draft(&path)
        } else {
            Task::none()
        };
        self.outline_cursor = 0;
        self.outline_spy_block = None;
        self.outline_hold = None;
        self.is_data_doc = document_kind(self.file.as_deref()).is_one_block();
        self.reader_select_all = false;
        if switching_file {
            self.mindmap_collapsed.clear();
        }
        self.mindmap_selected = None;
        self.mindmap_panel_shown = None;
        self.load_ast_with(prepared);
        self.document_loaded(file_before.as_deref(), text_before);
        self.error = None;
        // A glide belongs to the document it started in.
        self.end_slide();
        self.top_line = None;
        let keep_place = place.map_or_else(Task::none, |place| self.go_to_place(place));
        self.rebuild_matches();
        self.mindmap_focus_first_child();
        self.reveal_current_file();
        let mut fetches = self.prime_document_images();
        fetches.push(self.color_long_code(uncolored));
        self.refresh_diagram_theme_id();
        let prime = self.prime_diagram_cache();
        let nav_task: Task<Message> = if let Some(nav) = self.pending_nav.take() {
            let line = self.nav_line(&nav);
            match line {
                // A link's heading is there to be read: also from the Mindmap.
                Some(line) if nav.fragment.is_some() => Task::done(goto_line_message(line)),
                _ => Task::done(Message::Ipc(
                    crate::ipc::Request {
                        id: 0,
                        cmd: crate::ipc::Cmd::Goto {
                            line,
                            section: nav.section,
                            focus: crate::ipc::FocusBehavior::Default,
                        },
                    },
                    std::sync::Arc::new(std::sync::Mutex::new(None)),
                )),
            }
        } else {
            Task::none()
        };
        fetches.push(folder);
        fetches.push(prime);
        fetches.push(recovered);
        fetches.push(keep_place);
        fetches.push(resume);
        fetches.push(nav_task);
        let tab_restore = pending_tab_restore.map_or_else(Task::none, |pending| {
            self.apply_tab_restore_after_file(&path, pending.tab)
        });
        fetches.push(tab_restore);
        if let Some(entry) = history_restore {
            fetches.push(self.restore_history_after_file(entry));
        }
        if switching_file {
            fetches.push(measure_reader(Self::scroll_id()));
        }
        // Nothing else tells why such a file takes no typing.
        if self.view_only == Some(ViewOnly::NotText) && view_only_before != self.view_only {
            fetches.push(self.show_error_toast(ViewOnly::NotText.reason().into()));
        }
        // The document left behind was saved without a message.
        if let Some(widened) = self.widened.take() {
            fetches.push(self.show_toast(widened));
        }
        if refresh_full_mindmap_preview {
            let source = self.source_snapshot_for_preview();
            fetches.push(self.begin_full_mindmap_preview_source(path, source));
        }
        Task::batch(fetches)
    }

    /// Work out the colors of these code blocks of the open document.
    fn color_long_code(&self, blocks: Vec<usize>) -> Task<Message> {
        let code: Vec<(usize, String, String)> = blocks
            .into_iter()
            .filter_map(|i| match self.ast.get(i) {
                Some((
                    _,
                    Block::CodeBlock {
                        lang: Some(lang),
                        code,
                        ..
                    },
                )) => Some((i, lang.clone(), code.clone())),
                _ => None,
            })
            .collect();
        if code.is_empty() {
            return Task::none();
        }
        let hl = self.hl_cache.clone();
        let generation = self.prepare_generation;
        Task::perform(
            async move {
                tokio::task::spawn_blocking(move || {
                    code.into_iter()
                        .map(|(i, lang, code)| {
                            (i, crate::prepare::highlight_later(&lang, &code, &hl))
                        })
                        .collect()
                })
                .await
                .unwrap_or_default()
            },
            move |spans| Message::CodeColored { generation, spans },
        )
    }

    fn replace_workspace_snapshot(&mut self, path: PathBuf, snapshot: tree::WorkspaceSnapshot) {
        let path = canonicalize_existing_path(path);
        let workspace_changed = self.workspace.as_ref().is_some_and(|current| {
            crate::tabs::workspace_key(current) != crate::tabs::workspace_key(&path)
        });
        if workspace_changed {
            self.clear_history();
        }
        let _ = self.checkpoint_active_tab();
        self.persist_tabs_now();
        self.folder_listed(Listing::of(&path, &snapshot, self.show_hidden));
        self.workspace_files = snapshot.files;
        self.workspace_files_rev = self.workspace_files_rev.wrapping_add(1);
        self.workspace_sidebar_files = snapshot.sidebar_files;
        self.workspace_tree = Some(snapshot.root);
        self.keep_new_folders_in_tree();
        self.workspace_snapshot_show_hidden = self.show_hidden;
        self.workspace_truncated = snapshot.listing_truncated;
        self.begin_workspace_epoch();
        self.workspace = Some(path);
        self.check_links();
    }

    fn begin_workspace_epoch(&mut self) {
        self.workspace_epoch = self.workspace_epoch.wrapping_add(1);
        self.sidebar_folder_scans.clear();
        // The tree is newer than what a scan still running will bring.
        self.pending_folder_scan = None;
    }

    /// Give each expanded folder the workspace-wide budget stopped at its own
    /// bounded scan. A wide sibling (e.g. a 12k-entry folder) otherwise leaves
    /// every later folder as an empty lower-bound shell.
    fn load_incomplete_expanded_folders(&mut self) -> Task<Message> {
        let Some(tree) = self.workspace_tree.as_ref() else {
            return Task::none();
        };
        let mut folders: Vec<PathBuf> = self
            .expanded
            .iter()
            .filter(|folder| **folder != tree.path && !self.sidebar_folder_scans.contains(*folder))
            .filter(|folder| tree::find_folder(tree, folder).is_some_and(Node::scan_incomplete))
            .cloned()
            .collect();
        // An ancestor's scan replaces its descendants; scan outermost first
        // and let the follow-up pass pick up descendants still incomplete.
        folders.sort();
        folders.dedup_by(|later, earlier| later.starts_with(earlier));
        let epoch = self.workspace_epoch;
        let show_hidden = self.workspace_snapshot_show_hidden;
        let mut tasks = Vec::with_capacity(folders.len());
        for folder in folders {
            self.sidebar_folder_scans.insert(folder.clone());
            tasks.push(Task::perform(
                load_workspace_snapshot(folder.clone(), show_hidden),
                move |result| Message::SidebarFolderScanned {
                    epoch,
                    folder: folder.clone(),
                    result,
                },
            ));
        }
        Task::batch(tasks)
    }

    fn handle_sidebar_folder_scanned(
        &mut self,
        epoch: u64,
        folder: PathBuf,
        result: Result<(PathBuf, tree::WorkspaceSnapshot), String>,
    ) -> Task<Message> {
        if epoch != self.workspace_epoch {
            return Task::none();
        }
        // A failed scan stays recorded so it is not retried this epoch.
        let Ok((_, snapshot)) = result else {
            return Task::none();
        };
        let Some(root) = self.workspace_tree.as_mut() else {
            return Task::none();
        };
        let listing = Listing::of(&root.path, &snapshot, self.workspace_snapshot_show_hidden);
        if !tree::graft_folder(root, &folder, snapshot.root) {
            return Task::none();
        }
        self.folder_listed(listing);
        self.keep_new_folders_in_tree();
        self.workspace_sidebar_files
            .replace_subtree(&folder, snapshot.sidebar_files);
        self.workspace_files
            .retain(|file| !file.starts_with(&folder));
        self.workspace_files.extend(snapshot.files);
        self.workspace_files.sort();
        self.workspace_files_rev = self.workspace_files_rev.wrapping_add(1);
        let row_count = self
            .workspace_tree
            .as_ref()
            .map(|tree| {
                tree::flatten_with_files(tree, &self.workspace_sidebar_files, &self.expanded).len()
            })
            .unwrap_or(0);
        self.tree_cursor = self.tree_cursor.min(row_count.saturating_sub(1));
        // Descendants were replaced by fresh nodes; expanded ones that are
        // still incomplete get their own scan.
        self.sidebar_folder_scans
            .retain(|scanned| scanned == &folder || !scanned.starts_with(&folder));
        self.load_incomplete_expanded_folders()
    }

    fn apply_workspace_snapshot(
        &mut self,
        path: PathBuf,
        snapshot: tree::WorkspaceSnapshot,
        open_sidebar: bool,
    ) {
        self.replace_workspace_snapshot(path, snapshot);
        self.settle_opened_workspace(open_sidebar);
    }

    /// The tree of a folder just opened: only its root is unfolded.
    fn settle_opened_workspace(&mut self, open_sidebar: bool) {
        self.expanded.clear();
        if let Some(tree) = &self.workspace_tree {
            self.expanded.insert(tree.path.clone());
        }
        if open_sidebar {
            self.sidebar_open = true;
        }
        self.tree_cursor = 0;
        self.overlay = Overlay::None;
        self.picker = None;
        if self.full_mindmap.is_some() {
            self.reset_full_mindmap_workspace();
            self.normalize_full_mindmap_workspace();
        }
    }

    fn apply_refreshed_workspace_snapshot(
        &mut self,
        path: PathBuf,
        snapshot: tree::WorkspaceSnapshot,
    ) {
        self.replace_workspace_snapshot(path, snapshot);
        self.drop_gone_expanded_folders();
        let row_count = self
            .workspace_tree
            .as_ref()
            .map(|tree| {
                tree::flatten_with_files(tree, &self.workspace_sidebar_files, &self.expanded).len()
            })
            .unwrap_or(0);
        self.tree_cursor = self.tree_cursor.min(row_count.saturating_sub(1));
        self.reveal_current_file();
        self.error = None;
        // A rename field lives in its row: a rescan that drops the row (the
        // item was deleted or moved elsewhere) ends the rename.
        if self
            .tree_rename
            .as_ref()
            .is_some_and(|rename| !self.tree_rows().contains(&rename.path))
        {
            self.tree_rename = None;
        }
    }

    /// After a new tree is in place: folders that are gone are no longer
    /// open in it.
    fn drop_gone_expanded_folders(&mut self) {
        let Some(tree) = self.workspace_tree.as_ref() else {
            return;
        };
        self.expanded.retain(|folder| {
            // Folders inside a lazily scanned branch are absent from the
            // fresh bounded snapshot until that branch is rescanned; keep
            // them while they still exist.
            tree::deepest_folder(tree, folder).is_some_and(|found| {
                found.path == *folder || (found.scan_incomplete() && folder.is_dir())
            })
        });
        self.expanded.insert(tree.path.clone());
    }

    fn begin_refresh_workspace_load(&mut self, path: PathBuf, id: u64) -> Task<Message> {
        let request = PendingRefreshWorkspace {
            id,
            path: path.clone(),
            show_hidden: self.show_hidden,
        };
        self.pending_refresh_workspace = Some(request.clone());
        Task::perform(
            load_workspace_snapshot(path, request.show_hidden),
            move |result| Message::RefreshWorkspaceLoaded { request, result },
        )
    }

    fn handle_refresh_workspace_loaded(
        &mut self,
        request: PendingRefreshWorkspace,
        result: Result<(PathBuf, tree::WorkspaceSnapshot), String>,
    ) -> Task<Message> {
        let current = self.pending_refresh_workspace.as_ref() == Some(&request)
            && self
                .pending_refresh
                .as_ref()
                .is_some_and(|refresh| refresh.id == request.id)
            && self.full_mindmap.is_none()
            && self.workspace.as_deref() == Some(request.path.as_path())
            && self.show_hidden == request.show_hidden;
        if !current {
            // A newer refresh, navigation, or hidden-file filter owns the
            // current workspace. This completion must not overwrite it.
            return Task::none();
        }

        self.pending_refresh_workspace = None;
        let workspace_error = match result {
            Ok((path, snapshot)) if path == request.path => {
                self.apply_refreshed_workspace_snapshot(path, snapshot);
                None
            }
            Ok((path, _)) => {
                let error = format!("Loaded unexpected folder: {}", path.display());
                self.error = Some(error.clone());
                Some(error)
            }
            Err(error) => {
                let message = format!("Couldn't refresh {}: {error}", request.path.display());
                self.error = Some(message.clone());
                Some(message)
            }
        };
        if let Some(refresh) = self.pending_refresh.as_mut() {
            if refresh.id == request.id {
                refresh.workspace_done = true;
                refresh.workspace_error = workspace_error;
            }
        }
        self.finish_refresh()
    }

    fn refresh_completion_label(tracker: &RefreshTracker) -> String {
        let mut errors = Vec::new();
        if let Some(error) = &tracker.workspace_error {
            errors.push(format!("Folder refresh failed: {error}"));
        }
        if let Some(error) = &tracker.file_error {
            errors.push(format!("File refresh failed: {error}"));
        }
        if !errors.is_empty() {
            return errors.join("; ");
        }

        if let Some(reason) = tracker.file_skip_reason {
            let reason = match reason {
                FileRefreshSkipReason::UnsavedEdits => "unsaved edits",
                FileRefreshSkipReason::DocumentChanged => "document changed",
            };
            return if tracker.has_workspace {
                format!("Folder refreshed; file refresh skipped ({reason})")
            } else {
                format!("File refresh skipped ({reason})")
            };
        }

        match (tracker.has_workspace, tracker.has_file) {
            (true, true) => "File and folder refreshed".to_string(),
            (true, false) => "Folder refreshed".to_string(),
            (false, true) => "File refreshed".to_string(),
            (false, false) => "Nothing to refresh".to_string(),
        }
    }

    fn finish_refresh(&mut self) -> Task<Message> {
        let Some(tracker) = self.pending_refresh.as_ref() else {
            return Task::none();
        };
        if !tracker.file_done || !tracker.workspace_done {
            return Task::none();
        }
        let tracker = self
            .pending_refresh
            .take()
            .expect("refresh tracker was just checked");
        self.pending_refresh_file = None;
        self.pending_refresh_workspace = None;
        self.pending_refresh_full_mindmap_workspace = None;
        let label = Self::refresh_completion_label(&tracker);
        if tracker.workspace_error.is_some() || tracker.file_error.is_some() {
            // A successful second leg may have cleared `self.error` while the
            // first leg's failure was still waiting for the transaction to
            // finish. Restore the aggregate failure as the final state.
            self.error = Some(label.clone());
        } else {
            // A successful retry owns the refresh error surface. This matters
            // in Full Mindmap, whose workspace snapshot path does not pass
            // through the ordinary helpers that already clear `self.error`.
            self.error = None;
        }
        self.show_toast(label)
    }

    fn refresh_status(&mut self) -> Task<Message> {
        self.cancel_refresh_tracking();
        self.refresh_seq = self.refresh_seq.wrapping_add(1);
        let refresh_id = self.refresh_seq;
        let has_workspace = self.workspace.is_some();
        let has_file = self.file.is_some() && !self.is_scratch_open();
        if has_file {
            // Refresh is the latest file-read intent. A generic load that
            // started before this command must not later replace its result.
            self.bump_file_refresh_generation();
        }
        let file_skip_reason =
            (has_file && self.dirty).then_some(FileRefreshSkipReason::UnsavedEdits);
        let mut tasks = Vec::new();
        let mut workspace_done = !has_workspace;

        if let Some(path) = self.workspace.clone() {
            if self.full_mindmap.is_some() {
                let exit_after_refresh = self.pending_ipc_file_open.is_some();
                tasks.push(self.begin_full_mindmap_workspace_load(
                    path,
                    false,
                    None,
                    true,
                    false,
                    exit_after_refresh,
                ));
                self.pending_refresh_full_mindmap_workspace = self
                    .full_mindmap
                    .as_ref()
                    .and_then(|full| full.pending_workspace_load.clone());
                workspace_done = self.pending_refresh_full_mindmap_workspace.is_none();
            } else {
                tasks.push(self.begin_refresh_workspace_load(path, refresh_id));
                workspace_done = false;
            }
        }

        let mut file_done = !has_file || file_skip_reason.is_some();
        if has_file && !self.dirty {
            if let Some(path) = self.file.clone() {
                let request = PendingRefreshFile {
                    id: refresh_id,
                    path: path.clone(),
                    generation: self.file_refresh_generation,
                };
                self.pending_refresh_file = Some(request.clone());
                file_done = false;
                tasks.push(Task::perform(load_file(path), move |result| {
                    Message::RefreshFileLoaded { request, result }
                }));
            }
        }

        self.pending_refresh = Some(RefreshTracker {
            id: refresh_id,
            has_workspace,
            has_file,
            file_skip_reason,
            file_done,
            workspace_done,
            file_error: None,
            workspace_error: None,
        });
        tasks.push(self.finish_refresh());
        Task::batch(tasks)
    }

    /// Open Folder: open `path` as the workspace. Outside Full Mindmap it
    /// shows the sidebar when `open_sidebar` is set; a tab switch
    /// keeps the sidebar as it is.
    pub(super) fn open_workspace(&mut self, path: PathBuf, open_sidebar: bool) -> Task<Message> {
        self.cancel_refresh_tracking();
        // A workspace selected through Full Mindmap Mode should not
        // silently alter the hidden sidebar's open/closed preference.
        if self.full_mindmap.is_some() {
            let exit_after_refresh = self.pending_ipc_file_open.is_some();
            self.begin_full_mindmap_workspace_load(
                path,
                false,
                None,
                false,
                false,
                exit_after_refresh,
            )
        } else {
            self.show_folder(path, true, open_sidebar)
        }
    }

    /// Show `message` on the error card with a Reveal in Finder for `path`.
    fn set_error_for(&mut self, message: String, path: PathBuf) {
        self.error_path = Some((message.clone(), path));
        self.error = Some(message);
    }

    /// The path the error card can reveal: only while the error it was
    /// recorded for is still the one shown.
    fn error_reveal_path(&self) -> Option<&Path> {
        self.error_path
            .as_ref()
            .filter(|(message, _)| self.error.as_ref() == Some(message))
            .map(|(_, path)| path.as_path())
    }

    fn show_toast(&mut self, text: String) -> Task<Message> {
        self.show_toast_with_action(text, None)
    }

    fn link_page(&self) -> LinkPage {
        LinkPage {
            file: self.file.clone(),
            view_mode: self.view_mode,
            full_mindmap: self.full_mindmap.is_some(),
            overlay: self.overlay,
            settings_open: self.settings_open,
            vault_open: self.vault_open,
            error: self.error.is_some(),
        }
    }

    /// Hands a link target to the OS: a URL to the browser, a local file
    /// to its default app. `background` keeps rmdv in front.
    fn open_externally(&mut self, target: String, background: bool) {
        #[cfg(test)]
        {
            self.external_opens.push((target, background));
        }
        #[cfg(not(test))]
        {
            #[cfg(target_os = "macos")]
            if background {
                if let Some(mut child) =
                    background_open_command(&target).and_then(|mut c| c.spawn().ok())
                {
                    // Reap `open` when it exits; it returns at once.
                    std::thread::spawn(move || {
                        let _ = child.wait();
                    });
                    return;
                }
            }
            let _ = background;
            let _ = open::that_detached(&target);
        }
    }

    fn show_cli_install_prompt(&mut self) -> Task<Message> {
        self.show_toast_with_action(
            "Install the rmdv CLI to use rmdv from Terminal".to_string(),
            Some(ToastAction {
                label: "Install CLI".to_string(),
                message: Message::InstallCli,
            }),
        )
    }

    /// Before `text` is saved: when the file's encoding has no code for one
    /// of its characters, the file becomes UTF-8 rather than lose it. A toast
    /// says so once the save is through.
    fn widen_encoding(&mut self, path: &Path, text: &str) {
        if let Some((before, missing)) = crate::encoding::widen(path, text) {
            self.widened = Some(format!(
                "“{}” is now UTF-8: {} has no “{missing}”",
                conflict::shown_name(path),
                before.name()
            ));
        }
    }

    fn show_error_toast(&mut self, text: String) -> Task<Message> {
        self.push_toast(text, None, true)
    }

    /// The dirty-guard toast: it names the unsaved file and offers Save.
    fn show_unsaved_edits_toast(&mut self, text: String) -> Task<Message> {
        self.show_toast_with_action(
            text,
            Some(ToastAction {
                label: "Save".to_string(),
                message: Message::SaveFile,
            }),
        )
    }

    fn show_toast_with_action(
        &mut self,
        text: String,
        action: Option<ToastAction>,
    ) -> Task<Message> {
        self.push_toast(text, action, false)
    }

    fn push_toast(
        &mut self,
        text: String,
        action: Option<ToastAction>,
        error: bool,
    ) -> Task<Message> {
        self.toast_seq = self.toast_seq.wrapping_add(1);
        let id = self.toast_seq;
        let toast = Toast {
            id,
            text,
            action,
            error,
        };
        let duration = toast_duration(&toast);
        self.toast = Some(toast);
        Task::perform(
            async move { tokio::time::sleep(duration).await },
            move |_| Message::ToastExpire(id),
        )
    }

    /// How often `ScrollerTick` runs at `now`, or `None` while nothing
    /// fades.
    pub(crate) fn scroller_tick_interval(
        &self,
        now: std::time::Instant,
    ) -> Option<std::time::Duration> {
        let others = self.last_scroll_at.map(|_| SCROLLER_HOLD_TICK);
        match (self.reader_scroller.next_tick(now), others) {
            (Some(a), Some(b)) => Some(a.min(b)),
            (a, b) => a.or(b),
        }
    }

    fn scroll_id() -> iced::widget::Id {
        iced::widget::Id::new("body")
    }
    fn tree_scroll_id() -> iced::widget::Id {
        iced::widget::Id::new("tree")
    }
    fn outline_scroll_id() -> iced::widget::Id {
        iced::widget::Id::new("outline")
    }
    fn overlay_scroll_id() -> iced::widget::Id {
        iced::widget::Id::new("overlay")
    }
    fn editor_id() -> iced::widget::Id {
        iced::widget::Id::new("source-editor")
    }
    fn toast_close_id() -> iced::widget::Id {
        iced::widget::Id::new("toast-close")
    }
    fn search_input_id() -> iced::widget::Id {
        iced::widget::Id::new("search-input")
    }
    fn overlay_input_id() -> iced::widget::Id {
        iced::widget::Id::new("overlay-input")
    }
    fn vault_input_id() -> iced::widget::Id {
        iced::widget::Id::new("vault-input")
    }
    fn vault_scroll_id() -> iced::widget::Id {
        iced::widget::Id::new("vault")
    }
    fn vault_search_button_id() -> iced::widget::Id {
        iced::widget::Id::new("vault-search-button")
    }
    fn vault_close_button_id() -> iced::widget::Id {
        iced::widget::Id::new("vault-close-button")
    }
    /// Stable id for the n-th visible match block, used to scroll to the cursor
    /// by measured bounds (blocks vary in height, so estimation can't track it).
    fn vault_match_anchor_id(vis_idx: usize) -> iced::widget::Id {
        iced::widget::Id::from(format!("vault-match-{vis_idx}"))
    }

    /// Indices into `vault_results` for the hits on the page: not in a folded
    /// file, and not waiting behind "more". The page cursor and `↑↓` nav
    /// operate over this list.
    fn vault_visible_matches(&self) -> Vec<usize> {
        self.vault_results
            .iter()
            .enumerate()
            .filter(|(_, h)| {
                !self.vault_collapsed.contains(&h.path)
                    && (!h.more || self.vault_expanded.contains(&h.path))
            })
            .map(|(i, _)| i)
            .collect()
    }

    /// Scroll the results page so the cursor's match block is visible. Blocks
    /// vary in height (variable context lines, file headers, wrapped lines), so
    /// estimation can't track them — instead measure the block's real laid-out
    /// bounds by id and scroll just enough to bring it on screen.
    fn scroll_vault_to_cursor(&self) -> Task<Message> {
        let visible = self.vault_visible_matches();
        if visible.is_empty() {
            return Task::none();
        }
        scroll_vault_to_match(self.vault_cursor)
    }

    /// Edge-scroll the sidebar tree to the cursor. Takes the flattened row
    /// count from the caller (`TreeMove` already flattens for clamping) so the
    /// tree isn't flattened twice per keystroke.
    fn scroll_tree_to_cursor_with_len(&self, total: usize) -> Task<Message> {
        const ROW_H: f32 = SIDEBAR_ROW_H;
        if total == 0 {
            return Task::none();
        }
        edge_scroll(
            Self::tree_scroll_id(),
            self.tree_viewport.as_ref(),
            self.tree_cursor,
            total,
            ROW_H,
        )
    }

    /// Scroll-spy: marks the outline section that holds the reader's top
    /// line and, unless the pointer is over the outline, scrolls the outline
    /// list to keep the mark in view. Runs in `update` on `BodyScrolled`,
    /// never in `view`; `jumping` is true while a heading jump is landing.
    fn update_outline_spy(&mut self, jumping: bool) -> Task<Message> {
        if self.outline_sections.is_empty() || self.view_mode != ViewMode::Rendered {
            return Task::none();
        }
        let block = if self.rich_shown() {
            let Some(block) = self.rich_top_entry() else {
                return Task::none();
            };
            block
        } else {
            let offset = self.body_offset();
            let Some(dpos) = self.virt_window.display_pos_at(offset + OUTLINE_SPY_SLACK) else {
                return Task::none();
            };
            self.virt_window.display[dpos]
        };
        if self.outline_spy_block == Some(block) && self.outline_hold.is_none() {
            return Task::none();
        }
        self.outline_spy_block = Some(block);
        let Some(&top_line) = self.block_lines.get(block) else {
            return Task::none();
        };
        let at_top = self
            .outline_sections
            .partition_point(|section| section.line <= top_line)
            .checked_sub(1);
        let mark = match self.outline_hold {
            Some(held) if jumping => Some(held),
            Some(held) if at_top.is_none_or(|top| held > top) && self.heading_on_screen(held) => {
                Some(held)
            }
            _ => {
                self.outline_hold = None;
                at_top
            }
        };
        let Some(mark) = mark else {
            return Task::none();
        };
        if mark == self.outline_cursor {
            return Task::none();
        }
        self.outline_cursor = mark;
        if self.outline_shown() && !self.outline_hovered {
            self.scroll_outline_to_cursor()
        } else {
            Task::none()
        }
    }

    /// The outline list is on screen: the sidebar, open or peeking, shows
    /// its Outline tab.
    fn outline_shown(&self) -> bool {
        (self.sidebar_open || self.sidebar_peek)
            && self.workspace.is_some()
            && self.sidebar_tab == SidebarTab::Outline
            && self.full_mindmap.is_none()
    }

    /// Runs after every update. A list that left the screen (the sidebar
    /// hidden, another tab, Full Mindmap) reports no pointer exit, so
    /// it is no longer hovered. A list shown again is a new scrollable whose
    /// last viewport is stale, so it scrolls to the marked section, which
    /// the spy kept moving while it was hidden.
    pub(super) fn sync_outline_shown(&mut self, was_shown: bool) -> Option<Task<Message>> {
        if !self.outline_shown() {
            self.outline_hovered = false;
            return None;
        }
        if was_shown {
            return None;
        }
        self.outline_viewport = None;
        Some(self.scroll_outline_to_cursor())
    }

    /// True when outline section `index`'s heading lies inside the reader's
    /// viewport.
    fn heading_on_screen(&self, index: usize) -> bool {
        let Some(section) = self.outline_sections.get(index) else {
            return false;
        };
        let Some(block) = crate::ipc::lines::block_for_line(section.line, &self.block_lines) else {
            return false;
        };
        if self.rich_shown() {
            return self.rich_entry_on_screen(block);
        }
        let Some(dpos) = self.virt_window.display_pos(block) else {
            return false;
        };
        let top = self.virt_window.block_top(dpos);
        let offset = self.body_offset();
        top >= offset - 1.0 && top < offset + self.body_viewport_h()
    }

    /// Whether the tab list is on screen: in the docked left panel or in
    /// the peek that slides out over the page.
    pub(super) fn tab_list_shown(&self) -> bool {
        let docked = self.full_mindmap.is_none() && self.sidebar_open && self.workspace.is_some();
        !self.tabs.is_empty() && (docked || (self.sidebar_peek && self.sidebar_peek_allowed()))
    }

    /// The most the tab list may take: its set height, or ten rows.
    pub(super) fn tab_list_max_height(&self) -> f32 {
        self.clamp_tab_list_height(self.tab_list_height.unwrap_or(view::TAB_LIST_MAX_H))
    }

    /// The height the tab list shows now: its rows, up to its maximum.
    fn tab_list_shown_height(&self) -> f32 {
        let rows = self.tabs.len() as f32 * view::TAB_ROW_PITCH + view::TAB_LIST_PAD_Y;
        rows.min(self.tab_list_max_height())
    }

    /// One row at least; at most what leaves the file tree some room.
    fn clamp_tab_list_height(&self, height: f32) -> f32 {
        let min = view::TAB_ROW_H + view::TAB_LIST_PAD_Y;
        let max = self
            .window_size
            .map_or(f32::MAX, |size| size.height - view::TAB_SPLIT_TREE_MIN)
            .max(min);
        if height.is_finite() {
            height.clamp(min, max)
        } else {
            min
        }
    }

    /// Scroll the tab list just enough to show the active tab's row.
    fn scroll_tab_list_to_active(&self) -> Task<Message> {
        if self.tabs.is_empty() {
            return Task::none();
        }
        edge_scroll(
            iced::widget::Id::new(view::TAB_LIST_SCROLL_ID),
            self.tab_list_viewport.as_ref(),
            self.tabs.active,
            self.tabs.len(),
            view::TAB_ROW_PITCH,
        )
    }

    fn scroll_outline_to_cursor(&self) -> Task<Message> {
        const ROW_H: f32 = SIDEBAR_ROW_H;
        let total = self.outline_sections.len();
        if total == 0 {
            return Task::none();
        }
        edge_scroll(
            Self::outline_scroll_id(),
            self.outline_viewport.as_ref(),
            self.outline_cursor,
            total,
            ROW_H,
        )
    }

    fn scroll_overlay_to_cursor(&self) -> Task<Message> {
        let len = match self.overlay {
            Overlay::FileFinder => self.filtered_files().len(),
            Overlay::Command => self.filtered_commands().len(),
            Overlay::ThemePicker => self.filtered_themes().len(),
            Overlay::FolderPicker => self.picker.as_ref().map(|p| p.entries.len()).unwrap_or(0),
            Overlay::Headings | Overlay::Links => self.filtered_jumps().len(),
            Overlay::None | Overlay::ImageZoom | Overlay::Shortcuts => 0,
        };
        self.scroll_overlay_to_cursor_with_len(len)
    }

    /// `scroll_overlay_to_cursor` for callers that already computed the
    /// filtered list length this update (`OverlayMove` does, every arrow key).
    fn scroll_overlay_to_cursor_with_len(&self, len: usize) -> Task<Message> {
        let (total, row_h) = match self.overlay {
            // FileFinder renders at most FILE_FINDER_ROW_CAP rows; scroll
            // math matches.
            Overlay::FileFinder => (len.min(FILE_FINDER_ROW_CAP), 32.0),
            Overlay::Command | Overlay::ThemePicker | Overlay::Headings | Overlay::Links => {
                (len, JUMP_ROW_H)
            }
            Overlay::FolderPicker => (len, 33.0),
            Overlay::None | Overlay::ImageZoom | Overlay::Shortcuts => (0, 32.0),
        };
        if total == 0 {
            return Task::none();
        }
        edge_scroll(
            Self::overlay_scroll_id(),
            self.overlay_viewport.as_ref(),
            self.overlay_selected,
            total,
            row_h,
        )
    }

    pub fn new(initial: Option<PathBuf>) -> (Self, Task<Message>) {
        // Iced 0.14 does not forward macOS `PinchGesture` events. Register a
        // tiny process-local bridge while we're still on the app's main thread.
        crate::native_pinch::install();
        // Finder delivers document opens through AppKit rather than argv.
        crate::macos_open::install();
        // ⌘Q with unsaved edits asks first, as the red close button does.
        crate::macos_quit::install();
        crate::system_look::install();
        let mut app = Self::default();
        app.drafts.root = crate::drafts::default_root();
        app.launch_store = crate::launch_guard::default_store();
        app.scratch_store = scratch_store_path();
        app.load_scratch_notes();
        let seen = app.open_seen(crate::seen::default_root());
        let mut errs = Vec::new();
        let mut combined = crate::theme_load::bundled().clone();
        combined.extend(crate::theme_load::discover(&mut errs));
        combined.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
        app.custom_themes = combined;
        if !errs.is_empty() && app.error.is_none() {
            app.error = Some(format!("theme load: {}", errs.join("; ")));
        }
        app.restore_saved_theme();
        // The saved tabs come back, with the active tab's file (#90).
        let task = app.restore_tabs_on_launch(initial);
        let update_check = Task::done(Message::CheckForUpdate { manual: false });
        let cli_prompt =
            if crate::cli_install::should_offer() && !crate::cli_install::is_installed() {
                app.show_cli_install_prompt()
            } else {
                Task::none()
            };
        (app, Task::batch([task, seen, update_check, cli_prompt]))
    }

    /// Returns the next theme in cycle order: all built-in presets followed
    /// by every loaded custom theme, then wraps. Tuple = (id, display label,
    /// palette, optional typography override).
    fn next_theme(&self) -> theme::ThemeId {
        let presets = theme::ThemePreset::ALL
            .iter()
            .map(|p| theme::ThemeId::Preset(*p));
        let custom = self
            .custom_themes
            .iter()
            .map(|t| theme::ThemeId::Custom(t.slug.clone()));
        let mut cycle: Vec<theme::ThemeId> = presets.chain(custom).collect();
        let next = cycle
            .iter()
            .position(|id| id == &self.theme_id)
            .map_or(0, |i| (i + 1) % cycle.len());
        cycle.swap_remove(next)
    }

    pub fn is_dark(&self) -> bool {
        match &self.theme_id {
            crate::theme::ThemeId::Preset(p) => p.is_dark(),
            crate::theme::ThemeId::Custom(slug) => self
                .custom_themes
                .iter()
                .find(|t| &t.slug == slug)
                .map(|t| t.dark)
                .unwrap_or_else(|| self.theme_preset.is_dark()),
        }
    }

    /// Window title. The native title text stays hidden; the string still
    /// names the window in Mission Control and the Window menu, so it carries
    /// a bullet while the file has unsaved edits.
    pub fn title(&self) -> String {
        match &self.file {
            Some(p) => format!(
                "rmdv — {}{}",
                p.file_name().and_then(|n| n.to_str()).unwrap_or("?"),
                if self.dirty { " •" } else { "" }
            ),
            None => "rmdv".into(),
        }
    }

    /// The glass mode in effect: the saved mode, or off when the window was
    /// not created transparent.
    pub fn glass(&self) -> Glass {
        if self.glass_capable && !self.system.reduce_transparency {
            self.prefs.glass
        } else {
            Glass::Off
        }
    }

    pub(in crate::app) fn glass_opacity(&self) -> f32 {
        crate::macos_vibrancy::clamp_opacity(self.prefs.glass_opacity)
    }

    /// Root background: transparent while glass is on, so only the panels
    /// that paint their own fill cover the blur.
    pub fn app_style(&self, theme: &Theme) -> iced::theme::Style {
        iced::theme::Style {
            background_color: if self.glass() == Glass::Off {
                theme.palette().background
            } else {
                Color::TRANSPARENT
            },
            text_color: theme.palette().text,
        }
    }

    /// Push the glass state to the AppKit blur view when it changed: shown
    /// only while a glass mode is on, with the theme's light or dark
    /// material. The first push installs the view.
    fn sync_glass(&mut self) -> Option<Task<Message>> {
        let id = self.glass_window?;
        let want = (self.glass() != Glass::Off, self.is_dark());
        if self.glass_applied == Some(want) {
            return None;
        }
        self.glass_applied = Some(want);
        let (visible, dark) = want;
        Some(
            iced::window::run(id, move |window| {
                crate::macos_vibrancy::show(window, visible, dark)
            })
            .discard(),
        )
    }

    /// Dim text over glass moves toward the body color as the tint gets
    /// thinner, so it keeps its contrast against a busy wallpaper.
    fn glass_text(&self, mut pal: Palette) -> Palette {
        let thin = 1.0 - self.glass_opacity();
        pal.muted = theme::mix(pal.muted, pal.fg, thin);
        pal.subtle = theme::mix(pal.subtle, pal.fg, thin);
        pal
    }

    /// The palette for the reader and everything above it.
    fn view_palette(&self) -> Palette {
        if self.glass() == Glass::Window {
            self.glass_text(self.palette)
        } else {
            self.palette
        }
    }

    /// The palette for the sidebar column. With sidebar glass, the sidebar
    /// paints no fill (the ground behind it carries the tint); with
    /// whole-window glass it paints its own translucent tint.
    pub(in crate::app) fn chrome_palette(&self) -> Palette {
        let mut pal = self.palette;
        match self.glass() {
            Glass::Off => {}
            Glass::Sidebar => {
                pal = self.glass_text(pal);
                pal.sidebar = Color::TRANSPARENT;
            }
            Glass::Window => {
                pal = self.glass_text(pal);
                pal.sidebar.a = self.glass_opacity();
            }
        }
        self.window_chrome(pal)
    }

    /// The ground behind the sidebar and the reader panel's rounded corner.
    /// Whole-window glass leaves it clear: each panel paints its own tint,
    /// so the translucent reader never stacks on a second tint.
    fn chrome_ground(&self) -> Color {
        let mut ground = self.palette.sidebar;
        match self.glass() {
            Glass::Off => {}
            Glass::Sidebar => ground.a = self.glass_opacity(),
            Glass::Window => ground = Color::TRANSPARENT,
        }
        ground
    }

    /// Fill of the reader panel that sits directly on the window.
    fn reader_ground(&self) -> Color {
        let mut ground = self.palette.bg;
        if self.glass() == Glass::Window {
            ground.a = self.glass_opacity();
        }
        ground
    }

    /// Fill of views nested inside the reader ground: clear under
    /// whole-window glass, since the ground already carries the tint.
    pub(crate) fn reader_fill(&self) -> Color {
        if self.glass() == Glass::Window {
            Color::TRANSPARENT
        } else {
            self.palette.bg
        }
    }

    pub fn theme(&self) -> Theme {
        if self.is_dark() {
            Theme::Dark
        } else {
            Theme::Light
        }
    }

    /// Re-snap the body scrollable to its last known offset. Iced 0.14 keys
    /// scrollable widget state by tree position, so wrapping/unwrapping the
    /// reader (search bar toggle, sidebar toggle) reinitialises the state and
    /// snaps to the top. Call this after any toggle that changes the reader's
    /// place in the tree.
    fn restore_body_scroll(&self) -> Task<Message> {
        let Some(v) = self.body_viewport.as_ref() else {
            return Task::none();
        };
        let content_h = v.content_bounds().height;
        let view_h = v.bounds().height;
        if content_h <= view_h {
            return Task::none();
        }
        // Not a share of the page: another view height (the find bar) would
        // move the lines.
        Task::done(Message::RestoreBodyScroll(v.absolute_offset().y))
    }

    /// Top padding of the body scrollable's content. Virt-window math works
    /// in body-relative px; every conversion from scrollable offsets must
    /// subtract this. Always mode reserves the toolbar's height above the
    /// reader, so the text starts at the same height in both modes.
    fn body_top_pad(&self) -> f32 {
        match self.prefs.toolbar {
            crate::prefs::ToolbarMode::OnHover => READER_TOP_PAD,
            crate::prefs::ToolbarMode::Always => READER_TOP_PAD - TOOLBAR_H,
        }
    }

    /// Body-relative scroll offset (px past the top of the rendered column).
    fn body_offset(&self) -> f32 {
        let pad = self.body_top_pad();
        self.body_viewport
            .as_ref()
            .map(|v| (v.absolute_offset().y - pad).max(0.0))
            .unwrap_or(0.0)
    }

    /// Body viewport height, falling back to the window height before the
    /// first scroll event has reported real bounds.
    fn body_viewport_h(&self) -> f32 {
        self.body_viewport
            .as_ref()
            .map(|v| v.bounds().height)
            .or(self.window_size.map(|s| s.height))
            .unwrap_or(1000.0)
    }

    /// Rebuild the virt window around the current scroll position.
    fn rebuild_virt_here(&mut self) {
        let offset = self.body_offset();
        let vh = self.body_viewport_h();
        self.virt_window
            .rebuild(&self.ast, &self.folded, &self.height_cache, offset, vh);
    }

    /// Rebuild the virt window centered on an AST block (goto/search jumps),
    /// so the target is materialized before a precise scroll operation runs.
    fn rebuild_virt_around_block(&mut self, ast_idx: usize) {
        let vh = self.body_viewport_h();
        self.virt_window
            .rebuild_around(&self.ast, &self.folded, &self.height_cache, ast_idx, vh);
    }

    /// Widget operation harvesting real laid-out heights for the windowed
    /// blocks. Dispatch after window rebuilds (NOT from the measurement
    /// handler itself — that would loop).
    fn measure_window_heights(&self) -> Task<Message> {
        let (s, e) = self.virt_window.range;
        let targets: std::collections::HashMap<iced::widget::Id, crate::ast::BlockId> = self
            .virt_window
            .display[s.min(self.virt_window.display.len())..e.min(self.virt_window.display.len())]
            .iter()
            .filter_map(|&i| self.ast.get(i).map(|(id, _)| *id))
            .map(|id| (crate::render::block_anchor_id(id), id))
            .collect();
        measure_block_heights(targets, self.body_offset())
    }

    /// Remove fold state on every heading whose collapsed range hides the block
    /// at `block_idx`, so a search/nav target under (possibly nested) folds is
    /// actually rendered. Mirrors the fold logic in `render::render`: a folded
    /// heading hides following blocks until a heading of level ≤ its own.
    pub(super) fn unfold_to_reveal_in(
        ast: &[(crate::ast::BlockId, Block)],
        folded: &mut HashSet<crate::ast::BlockId>,
        block_idx: usize,
    ) {
        if folded.is_empty() || block_idx >= ast.len() {
            return;
        }
        // Stack of (heading_level, heading_id, is_folded) enclosing block_idx.
        let mut ancestors: Vec<(u8, crate::ast::BlockId, bool)> = Vec::new();
        for (i, (id, b)) in ast.iter().enumerate() {
            if i == block_idx {
                break;
            }
            if let Block::Heading { level, .. } = b {
                let lvl = *level as u8;
                while ancestors.last().is_some_and(|(l, _, _)| *l >= lvl) {
                    ancestors.pop();
                }
                ancestors.push((lvl, *id, folded.contains(id)));
            }
        }
        // Any folded heading on the ancestor path hides block_idx; reveal them.
        for (_, id, is_folded) in ancestors {
            if is_folded {
                folded.remove(&id);
            }
        }
    }

    fn unfold_to_reveal(&mut self, block_idx: usize) {
        Self::unfold_to_reveal_in(&self.ast, &mut self.folded, block_idx);
    }

    pub(super) fn toggle_fold_id(&mut self, id: crate::ast::BlockId) -> Task<Message> {
        if self.folded.contains(&id) {
            self.folded.remove(&id);
        } else {
            let mut parent_level: Option<u8> = None;
            let mut new_folds: Vec<crate::ast::BlockId> = Vec::new();
            for (bid, b) in &self.ast {
                if let Block::Heading { level, .. } = b {
                    let lvl = *level as u8;
                    if let Some(pl) = parent_level {
                        if lvl <= pl {
                            break;
                        }
                        new_folds.push(*bid);
                    } else if *bid == id {
                        parent_level = Some(lvl);
                    }
                }
            }
            if parent_level.is_some() {
                self.folded.insert(id);
                for bid in new_folds {
                    self.folded.insert(bid);
                }
            }
        }
        if self.rich_shown() {
            self.rich.virt_stale = true;
            return Task::none();
        }
        self.rebuild_virt_here();
        self.measure_window_heights()
    }

    /// Scrolls the reader by `dy`: eased when smooth scrolling is on.
    fn scroll_body_by(&mut self, dy: f32) -> Task<Message> {
        // The keyboard takes over from a trackpad flick still coasting.
        crate::native_swipe::cut_momentum();
        if self.glides() {
            self.smooth_scroll.add(dy);
            return Task::none();
        }
        self.smooth_scroll.stop();
        self.shift_reader(dy)
    }

    /// Moves what the reader area shows by `dy` px, at once.
    fn shift_reader(&mut self, dy: f32) -> Task<Message> {
        if self.rich_shown() {
            return self.rich_scroll(|view| view.scroll() + dy);
        }
        iced::widget::operation::scroll_by(
            Self::scroll_id(),
            iced::widget::scrollable::AbsoluteOffset { x: 0.0, y: dy },
        )
    }

    /// Scrolls the reader to the absolute offset `y`: a jump glides the
    /// last stretch when smooth scrolling is on, after cutting close to a
    /// far target.
    fn glide_body_to(&mut self, y: f32, jump: Jump) -> Task<Message> {
        crate::native_swipe::cut_momentum();
        let cut_to = |y: f32| {
            iced::widget::operation::scroll_to(
                Self::scroll_id(),
                iced::widget::scrollable::AbsoluteOffset { x: 0.0, y },
            )
        };
        self.reader_scroll_expected = true;
        let slides = self.glides() && !matches!(jump.spot, Spot::Part { .. });
        let Some(viewport) = self.body_viewport.as_ref().filter(|_| slides) else {
            self.smooth_scroll.hold(jump);
            return cut_to(y);
        };
        let current = viewport.absolute_offset().y;
        let view_h = viewport.bounds().height;
        let (cut, glide) = smooth_scroll::plan_glide(current, y, view_h);
        self.smooth_scroll.slide(glide, view_h, jump);
        cut.map_or_else(Task::none, cut_to)
    }

    fn scroll_to_line_top(&mut self, line: u32) -> Task<Message> {
        match self.spot_of_line(line) {
            Some((idx, spot)) => self.scroll_to_spot(idx, spot),
            None => Task::none(),
        }
    }

    /// Shows the Reader with the block at `idx` at the top: a heading, or
    /// the block a `#^footnote` / `#^block-id` link names.
    fn scroll_to_block_top(&mut self, idx: usize) -> Task<Message> {
        self.scroll_to_spot(idx, Spot::Start)
    }

    fn scroll_to_spot(&mut self, idx: usize, spot: Spot) -> Task<Message> {
        if self.view_mode == ViewMode::Raw && self.editor.is_some() {
            return self.source_jump(idx, spot);
        }
        // The scroll Operation walks the body scrollable, which only exists in
        // Rendered view — nav fired from Mindmap would otherwise no-op.
        self.view_mode = ViewMode::Rendered;
        // The jump replaces a scroll restore still waiting for the reader's
        // first viewport report; that report would scroll away from it.
        self.body_restore = None;
        self.history.arriving = None;
        self.jump_to(idx, spot, Landing::Top)
    }

    /// The Mindmap shows the keys and values of a data file. Code and plain
    /// text have neither those nor headings: only the file itself.
    fn has_data_map(&self) -> bool {
        let kind = document_kind(self.file.as_deref());
        self.is_data_doc && !matches!(kind, crate::prepare::Kind::Code(_))
    }

    /// Cached `mindmap::build_layout` result, rebuilt on first read after an
    /// invalidation. Pure function of (ast, file, mindmap_collapsed); see the
    /// field doc on `mindmap_layout` for the invalidation contract.
    fn mindmap_layout(
        &self,
    ) -> (
        std::sync::Arc<Vec<crate::mindmap::MNode>>,
        iced::Size,
        std::sync::Arc<
            std::collections::HashMap<crate::ast::BlockId, Vec<crate::data_mindmap::PathSeg>>,
        >,
    ) {
        let mut cache = self.mindmap_layout.borrow_mut();
        if cache.is_none() {
            let (nodes, size, paths) = if self.has_data_map() {
                let lang = data_lang_for(self.file.as_deref()).unwrap_or("json");
                crate::data_mindmap::build_layout(
                    &self.source,
                    lang,
                    self.file.as_deref(),
                    &self.mindmap_collapsed,
                )
            } else {
                let (nodes, size) = crate::mindmap::build_layout(
                    &self.ast,
                    self.file.as_deref(),
                    &self.mindmap_collapsed,
                );
                (nodes, size, std::collections::HashMap::new())
            };
            *cache = Some((std::sync::Arc::new(nodes), size, std::sync::Arc::new(paths)));
        }
        let (nodes, size, paths) = cache.as_ref().unwrap();
        (
            std::sync::Arc::clone(nodes),
            *size,
            std::sync::Arc::clone(paths),
        )
    }

    fn invalidate_mindmap_layout(&self) {
        *self.mindmap_layout.borrow_mut() = None;
        *self.mindmap_data_panel.borrow_mut() = None;
        self.mindmap_layout_generation
            .set(self.mindmap_layout_generation.get().wrapping_add(1));
    }

    fn replace_mindmap_layout(
        &self,
        nodes: Vec<crate::mindmap::MNode>,
        size: iced::Size,
        paths: std::collections::HashMap<crate::ast::BlockId, Vec<crate::data_mindmap::PathSeg>>,
    ) -> std::sync::Arc<Vec<crate::mindmap::MNode>> {
        let nodes = std::sync::Arc::new(nodes);
        *self.mindmap_layout.borrow_mut() = Some((
            std::sync::Arc::clone(&nodes),
            size,
            std::sync::Arc::new(paths),
        ));
        *self.mindmap_data_panel.borrow_mut() = None;
        self.mindmap_layout_generation
            .set(self.mindmap_layout_generation.get().wrapping_add(1));
        nodes
    }

    /// Select root's first child if nothing is selected. Called on mindmap toggle-on and on file load while in mindmap
    /// mode, so a freshly opened document focuses its first heading.
    fn mindmap_focus_first_child(&mut self) {
        if self.view_mode != ViewMode::Mindmap || self.mindmap_selected.is_some() {
            return;
        }
        let (nodes, _, _) = self.mindmap_layout();
        if let Some(id) = nodes
            .first()
            .and_then(|root| root.children.first().copied())
            .and_then(|idx| nodes[idx].id)
        {
            self.mindmap_selected = Some(id);
            self.mindmap_panel_shown = Some(id);
        }
    }

    /// Whether a press ends the whole-document selection now.
    /// Not while a context menu is open: the press that closes the menu,
    /// or chooses Copy in it, goes no further.
    pub(super) fn select_all_clear_listens(&self) -> bool {
        self.reader_select_all && self.context_menu.is_none()
    }

    /// Plain text to copy while the whole document is selected.
    pub(crate) fn select_all_text(&self) -> Option<String> {
        (self.reader_select_all && self.reader_shows_document())
            .then(|| crate::plain_text::document(&self.ast))
    }

    /// The rendered reader is the visible surface: not the editor, a
    /// Mindmap, or a full-page view drawn over it.
    /// Colors of the open data file, kept until its text or the palette
    /// changes.
    fn data_colors(&self, code: &str, pal: &Palette) -> crate::render::DataColors {
        let mut kept = self.data_colors.borrow_mut();
        match kept.as_ref() {
            Some((load, palette, colors)) if *load == self.prepare_generation && palette == pal => {
                colors.clone()
            }
            _ => {
                let colors = match (document_kind(self.file.as_deref()), self.ast.first()) {
                    (crate::prepare::Kind::Code(_), Some((_, Block::CodeBlock { spans, .. }))) => {
                        crate::render::code_colors(code, spans, pal)
                    }
                    _ => crate::render::data_colors(code, pal),
                };
                *kept = Some((self.prepare_generation, *pal, colors.clone()));
                colors
            }
        }
    }

    /// The open file when it is a PDF that was read but holds no text: its
    /// pages are pictures, or empty. A PDF that cannot be read is an error.
    fn pdf_without_text(&self) -> Option<&Path> {
        self.file
            .as_deref()
            .filter(|path| is_pdf_path(Some(path)) && self.source.trim().is_empty())
    }

    fn reader_shows_document(&self) -> bool {
        self.view_mode == ViewMode::Rendered
            && self.full_mindmap.is_none()
            && !self.vault_open
            && !self.settings_open
    }

    fn reparse_source(&mut self) {
        self.load_ast_from_source();
        self.rebuild_matches();
    }

    /// Parse `self.source` into `self.ast` (+ `block_lines`), dispatching by file
    /// type: structured-data files (json/yaml/toml) synthesize a single code
    /// block, `.tex` goes through the LaTeX parser, everything else is markdown.
    /// Shared by `reparse_source` (post-edit) and the `FileLoaded` handler so a
    /// `.tex` file can't render correctly on load then revert to markdown on edit.
    fn load_ast_from_source(&mut self) {
        self.load_ast_with(None);
    }

    /// `load_ast_from_source`, installing `prepared` when a worker already
    /// parsed `self.source` (MDV-032) instead of parsing it here.
    fn load_ast_with(&mut self, prepared: Option<crate::prepare::Prepared>) {
        // Anything still preparing an older text is stale now.
        self.prepare_generation = self.prepare_generation.wrapping_add(1);
        // Covers every `self.ast` write below; `self.file` and
        // `mindmap_collapsed` writes in FileLoaded happen before this call.
        self.invalidate_mindmap_layout();
        let kind = document_kind(self.file.as_deref());
        let prepared = prepared.unwrap_or_else(|| {
            crate::prepare::prepare_document(&self.source, kind, &self.hl_cache, false)
        });
        let crate::prepare::Prepared {
            mut blocks,
            keys,
            block_offsets,
            block_lines,
            outline,
            words,
            chars,
            uncolored: _,
        } = prepared;
        self.source_words = words;
        self.source_chars = chars;
        let rich_owns = self.editor.is_none()
            && self.file.is_some()
            && self.view_only.is_none()
            && !is_tex_path(self.file.as_deref())
            && !self.is_data_doc;
        if kind.is_one_block() {
            // One synthesized block: no identity to carry, no links.
            self.ast_identity.clear();
            self.ast_identity_file = None;
        } else {
            if rich_owns {
                self.ast_identity.clear();
                self.ast_identity_file = None;
            } else {
                self.carry_block_ids(&mut blocks, keys);
            }
            self.resolve_wiki_urls(&mut blocks);
        }
        self.block_lines = block_lines;
        let old = std::mem::replace(&mut self.ast, blocks);
        if old.len() > FREE_ON_WORKER_BLOCKS {
            // Freeing a long document takes longer than a frame has.
            std::thread::spawn(move || drop(old));
        }
        self.outline_sections = outline;
        self.check_links();
        // WYSIWYG: keys `ast` by node ids, aligns groups by offset.
        self.rich_after_parse(&block_offsets);
        // New AST → new display list/prefix sums. Ids carried over by
        // `carry_block_ids` (or WYSIWYG node ids) keep their measured heights.
        self.rebuild_virt_here();
    }

    /// MDV-033: give each block of a reparse of the same file the id of the
    /// block it continues, so heights, folds and widget state survive an
    /// insert or delete above them. A block whose text changed keeps its id
    /// but loses its measured height. State for ids that are gone is pruned.
    fn carry_block_ids(&mut self, parsed: &mut [(BlockId, Block)], keys: Vec<u64>) {
        let same_file = self.ast_identity_file.is_some() && self.ast_identity_file == self.file;
        if same_file {
            let old = std::mem::take(&mut self.ast_identity);
            for j in crate::identity::carry_ids(&old, parsed, &keys) {
                self.height_cache.remove(parsed[j].0);
            }
        }
        let ids: HashSet<BlockId> = parsed.iter().map(|(id, _)| *id).collect();
        self.height_cache.retain(&ids);
        // Callout and code-block fold keys are content hashes, kept while present.
        let mut callouts = Vec::new();
        for (_, b) in parsed.iter() {
            crate::render::collect_callout_keys(b, &mut callouts);
            crate::render::collect_code_keys(b, &mut callouts);
        }
        self.folded
            .retain(|id| ids.contains(id) || callouts.contains(id));
        self.mindmap_collapsed.retain(|id| ids.contains(id));
        self.ast_identity = parsed.iter().map(|(id, _)| *id).zip(keys).collect();
        self.ast_identity_file = self.file.clone();
    }

    /// Evict oldest fetched images once the cache exceeds its byte budget.
    /// Images referenced by the current document, visible Full Mindmap preview
    /// wave, or open zoom modal are never evicted, so what's on screen never
    /// changes.
    fn trim_image_cache(&mut self) {
        if self.image_cache.cost_bytes() <= IMAGE_CACHE_BYTE_BUDGET {
            return;
        }
        let mut urls = Vec::new();
        for (_, b) in &self.ast {
            collect_image_urls(b, &mut urls);
        }
        let mut keep: HashSet<String> = urls
            .iter()
            .filter_map(|url| {
                if is_remote_url(url) {
                    Some(url.clone())
                } else {
                    local_image_key(url, self.file.as_deref())
                }
            })
            .chain(self.zoom_url.clone())
            .collect();
        if let Some(full) = self.full_mindmap.as_ref() {
            // Keep only assets from the current materialized preview wave and
            // in-flight ownership. The worker index may cover thousands of
            // off-screen URLs; retaining all of them would defeat the cache
            // byte budget and recreate the original memory spike.
            keep.extend(full.preview_asset_images.iter().cloned());
            keep.extend(full.preview_loading_images.keys().cloned());
        }
        self.image_cache
            .trim(IMAGE_CACHE_BYTE_BUDGET, |k| keep.contains(k));
    }

    /// Indices into `self.ast` of the blocks near the reader viewport: one
    /// viewport above it to two below (MDV-034), nearest the viewport first.
    fn diagram_band_blocks(&self) -> Vec<usize> {
        let display = &self.virt_window.display;
        if display.is_empty() {
            return Vec::new();
        }
        let mut offset = self.body_offset();
        let mut vh = self.body_viewport_h().max(400.0);
        // A short document is rendered whole and never measured, so its
        // prefix is all estimates: map the real scroll position onto it in
        // proportion. A windowed document's prefix is measured near the
        // viewport and needs no mapping.
        if !self.virt_window.active {
            let real = self
                .body_viewport
                .as_ref()
                .map(|v| v.content_bounds().height)
                .unwrap_or(0.0);
            let estimated = self.virt_window.total_height();
            if real > 1.0 && estimated > 1.0 {
                let scale = estimated / real;
                offset *= scale;
                vh *= scale;
            }
        }
        let lo = (offset - vh).max(0.0);
        let hi = offset + vh * (1.0 + DIAGRAM_LOOKAHEAD_SCREENS);
        let first = self.virt_window.display_pos_at(lo).unwrap_or(0);
        let last = self
            .virt_window
            .display_pos_at(hi)
            .unwrap_or(display.len() - 1);
        let at = self.virt_window.display_pos_at(offset).unwrap_or(first);
        // Viewport downwards, then upwards from just above it.
        (at..=last)
            .chain((first..at).rev())
            .filter_map(|dpos| display.get(dpos).copied())
            .collect()
    }

    /// The heading whose slice the document mind map's panel shows, when
    /// that panel is on screen.
    pub(super) fn diagram_panel_target(&self) -> Option<BlockId> {
        (self.view_mode == ViewMode::Mindmap && self.mindmap_panel_open && !self.is_data_doc)
            .then_some(self.mindmap_panel_shown)
            .flatten()
    }

    /// Dispatch background renders for diagrams near the viewport whose
    /// `(hash, theme_id)` is not cached yet, at most
    /// `MAX_DIAGRAM_RENDERS_IN_FLIGHT` at a time (MDV-034). Diagrams in the
    /// band also get their LRU recency bumped, so the ones on screen are never
    /// the ones evicted. Inserts `Pending` placeholders so the render path
    /// doesn't re-dispatch the same hash on every redraw. Called on load, on
    /// scroll, and when a render lands.
    fn prime_diagram_cache(&mut self) -> Task<Message> {
        let theme_id = self.diagram_theme_id;
        let palette = self.palette;
        // Editor font carries through to mermaid/dot output for visual parity.
        let font_family = "JetBrains Mono".to_string();
        // Dedupe by hash so duplicate diagram blocks share a single task.
        let mut seen: std::collections::HashSet<u64> = std::collections::HashSet::new();
        let mut tasks: Vec<Task<Message>> = Vec::new();
        let mut pending_inserts: Vec<(u64, crate::ast::DiagramKind, String)> = Vec::new();
        // Diagram/math blocks can be nested inside list items, blockquotes and
        // table cells, so walk the tree rather than just the top level.
        fn collect_diagrams<'a>(
            b: &'a Block,
            out: &mut Vec<(u64, &'a crate::ast::DiagramKind, &'a String)>,
        ) {
            match b {
                Block::Diagram { hash, kind, source } => out.push((*hash, kind, source)),
                Block::Blockquote(blocks) | Block::Callout { blocks, .. } => {
                    for inner in blocks {
                        collect_diagrams(inner, out);
                    }
                }
                Block::List { items, .. } => {
                    for item in items {
                        for inner in &item.blocks {
                            collect_diagrams(inner, out);
                        }
                    }
                }
                _ => {}
            }
        }
        // The mind-map panel's slice first when it is on screen, then the
        // reader band.
        let mut band: Vec<usize> = self
            .diagram_panel_target()
            .and_then(|target| self.mindmap_panel_range(target))
            .map(|(start, end, _)| (start..end).collect())
            .unwrap_or_default();
        band.extend(self.diagram_band_blocks());
        let mut found: Vec<(u64, &crate::ast::DiagramKind, &String)> = Vec::new();
        for i in band {
            if let Some((_id, b)) = self.ast.get(i) {
                collect_diagrams(b, &mut found);
            }
        }
        let mut slots = MAX_DIAGRAM_RENDERS_IN_FLIGHT.saturating_sub(self.diagrams_in_flight.len());
        for (hash, kind, source) in found {
            if !seen.insert(hash) {
                continue;
            }
            // `get`, not `peek`: being near the viewport is a use.
            if self.diagram_cache.get(&(hash, theme_id)).is_some() {
                continue;
            }
            if slots == 0 {
                continue;
            }
            slots -= 1;
            pending_inserts.push((hash, kind.clone(), source.clone()));
        }
        for (hash, kind, source) in pending_inserts {
            self.diagrams_in_flight.insert((hash, theme_id));
            self.diagram_cache
                .put((hash, theme_id), crate::diagram::DiagramState::Pending);
            let ff = font_family.clone();
            tasks.push(Task::perform(
                crate::diagram::render_blocking_async(kind, source, palette, ff),
                move |result| Message::DiagramRendered {
                    hash,
                    theme_id,
                    result,
                },
            ));
        }
        if tasks.is_empty() {
            Task::none()
        } else {
            Task::batch(tasks)
        }
    }

    /// Recompute `diagram_theme_id` from current palette. Returns true iff
    /// the id changed (i.e. palette actually differs). Callers can skip
    /// `prime_diagram_cache` when this returns false — palette unchanged
    /// means existing cache entries are still valid.
    fn refresh_diagram_theme_id(&mut self) -> bool {
        let new_id = crate::diagram::theme_id(&self.palette);
        if new_id == self.diagram_theme_id {
            false
        } else {
            self.diagram_theme_id = new_id;
            true
        }
    }

    fn rebuild_matches(&mut self) {
        self.matches = match self.editor.as_ref() {
            Some(ed) => self.source_matches(ed),
            None => search::find_in_blocks(&self.ast, &self.query),
        };
        self.match_idx = self.first_match();
        self.search_pending = false;
    }

    /// Run a search the debounce is still holding back, so Enter right after
    /// typing navigates the new query's results.
    fn flush_pending_search(&mut self) {
        if self.search_pending {
            self.rebuild_matches();
        }
    }

    pub fn blocks(&self) -> impl Iterator<Item = &Block> {
        self.ast.iter().map(|(_, b)| b)
    }

    fn open_overlay(&mut self, kind: Overlay) {
        self.overlay = kind;
        self.overlay_query.clear();
        self.overlay_selected = 0;
        self.overlay_viewport = None;
        self.list_pointer = ListPointer::default();
        self.picker_click = PickerClick::Idle;
        if kind == Overlay::FolderPicker {
            let start = self.workspace.clone().or_else(|| {
                self.file
                    .as_ref()
                    .and_then(|p| p.parent().map(|x| x.to_path_buf()))
            });
            self.picker = Some(Picker::new(start, PickerMode::OpenAny, self.show_hidden));
        } else {
            self.picker = None;
        }
    }

    fn mindmap_panel_range(&self, target: BlockId) -> Option<(usize, usize, bool)> {
        let mut start = None;
        let mut natural_end = self.ast.len();
        if target == crate::mindmap::DOC_ROOT {
            // The root shows the document from its top, within the same caps.
            start = Some(0).filter(|_| !self.ast.is_empty());
        }
        let blocks = self
            .ast
            .iter()
            .enumerate()
            .take_while(|_| target != crate::mindmap::DOC_ROOT);
        for (i, (id, b)) in blocks {
            if start.is_none() {
                if *id == target && matches!(b, Block::Heading { .. }) {
                    start = Some(i);
                }
            } else if matches!(b, Block::Heading { .. }) {
                natural_end = i;
                break;
            }
        }

        let start = start?;
        let mut end = natural_end;
        let mut text_bytes = 0usize;
        for i in start..natural_end {
            let block_count = i - start + 1;
            text_bytes = text_bytes.saturating_add(block_text_bytes(&self.ast[i].1));
            if block_count >= MIND_PANEL_MAX_BLOCKS || text_bytes >= MIND_PANEL_MAX_TEXT_BYTES {
                end = i + 1;
                break;
            }
        }
        Some((start, end, end < natural_end))
    }

    /// Leaf panel for data-doc mindmaps: pretty-print the selected node's
    /// subtree and render it through the shared data code-block view. The pretty
    /// string is cached in `mindmap_data_panel` so it is computed at most once
    /// per selection change (mirrors the markdown panel's settle behavior).
    /// Padded panel text. The right side clears the panel's close button,
    /// which floats over the top-right corner.
    fn mindmap_panel_text_area(content: Element<'_, Message>) -> Element<'_, Message> {
        container(container(content).id(iced::widget::Id::new(MINDMAP_PANEL_TEXT_ID)))
            .padding(Padding {
                top: 24.0,
                right: 40.0,
                bottom: 24.0,
                left: 24.0,
            })
            .into()
    }

    fn mindmap_data_panel_view(
        &self,
        pal: &Palette,
        recently_scrolled: bool,
        panel_width: f32,
    ) -> Element<'_, Message> {
        let pal_c = *pal;
        // Refresh the cached pretty string if the shown node changed.
        if let Some(target) = self.mindmap_panel_shown {
            let needs = self
                .mindmap_data_panel
                .borrow()
                .as_ref()
                .map(|(id, _)| *id != target)
                .unwrap_or(true);
            if needs {
                let (_, _, paths) = self.mindmap_layout();
                let lang = data_lang_for(self.file.as_deref()).unwrap_or("json");
                let pretty = paths
                    .get(&target)
                    .and_then(|p| crate::data_mindmap::subtree_pretty(&self.source, lang, p))
                    .unwrap_or_default();
                *self.mindmap_data_panel.borrow_mut() = Some((target, pretty));
            }
        }

        let pretty_owned: Option<String> = self
            .mindmap_data_panel
            .borrow()
            .as_ref()
            .filter(|(_, p)| !p.is_empty())
            .map(|(_, p)| p.clone());
        let content: Element<'_, Message> = match pretty_owned {
            Some(pretty) => crate::render::data_view_owned(pretty, pal, &self.typography),
            None => container(
                text("Select a node to see its value")
                    .color(pal.muted)
                    .size(13),
            )
            .padding(24)
            .into(),
        };

        let scrolled = scrollable(Self::mindmap_panel_text_area(content))
            .height(Length::Shrink)
            .direction(slim_scroll_direction())
            .style(move |_, status| sleek_scrollable_style(status, pal_c, recently_scrolled));
        container(scrolled)
            .width(Length::Fixed(panel_width))
            .height(Length::Fill)
            .center_y(Length::Fill)
            .style(move |_| container::Style {
                background: Some(pal_c.surface.into()),
                ..Default::default()
            })
            .into()
    }

    /// Right-side panel shown in Mindmap mode. Renders a bounded markdown slice
    /// for the selected heading so panel open/redraw cannot rebuild huge trees.
    fn mindmap_panel_view(
        &self,
        pal: &Palette,
        hl: &Highlight,
        recently_scrolled: bool,
        panel_width: f32,
    ) -> Element<'_, Message> {
        if self.is_data_doc {
            return self.mindmap_data_panel_view(pal, recently_scrolled, panel_width);
        }
        let pal_c = *pal;
        let content: Element<'_, Message> = match self.mindmap_panel_shown {
            None => container(
                text("Click a heading to see its content")
                    .color(pal.muted)
                    .size(13),
            )
            .padding(24)
            .into(),
            Some(target) => match self.mindmap_panel_range(target) {
                Some((s, end, truncated)) => {
                    let mut col = Column::new().spacing(12).push(crate::render::render(
                        &self.ast[s..end],
                        pal,
                        &self.typography,
                        hl,
                        // Bounded slice in its own scrollable — never windowed.
                        None,
                        &self.image_cache,
                        self.file.as_deref(),
                        &self.folded,
                        self.hovered_heading,
                        &self.diagram_cache,
                        self.diagram_theme_id,
                        true,
                        (0, 0),
                        recently_scrolled,
                        crate::render::ReadingWidth::Fill,
                        self.copy_flash.map(|(_, key)| key),
                        Some(&self.broken_links),
                    ));
                    if truncated {
                        col = col.push(
                            container(
                                text("Panel preview truncated for performance")
                                    .color(pal.muted)
                                    .size(12),
                            )
                            .padding(Padding::from([8, 0])),
                        );
                    }
                    col.into()
                }
                None => container(text("Heading not found").color(pal.muted).size(13))
                    .padding(24)
                    .into(),
            },
        };
        // Center content vertically when it fits; scroll from the top when it
        // overflows. The scrollable measures the inner column's natural height:
        // a Fill-height wrapper would clamp to the viewport and kill scrolling,
        // so instead we anchor the column and let the outer container center it.
        let scrolled = scrollable(Self::mindmap_panel_text_area(content))
            .height(Length::Shrink)
            .direction(slim_scroll_direction())
            .style(move |_, status| sleek_scrollable_style(status, pal_c, recently_scrolled));
        // Scrollable fills the available height (short content stays centered via
        // center_y; long content scrolls). Keyboard hints live on the map canvas,
        // not in this content panel.
        let body = container(scrolled)
            .height(Length::Fill)
            .center_y(Length::Fill);
        container(body)
            .width(Length::Fixed(panel_width))
            .height(Length::Fill)
            .style(move |_| container::Style {
                background: Some(pal_c.surface.into()),
                border: Border {
                    color: pal_c.border(),
                    width: 1.0,
                    radius: 0.0.into(),
                },
                ..Default::default()
            })
            .into()
    }

    fn command_items(&self) -> Vec<(&'static str, Message)> {
        let toolbar = match self.prefs.toolbar {
            crate::prefs::ToolbarMode::Always => "Toolbar: Show on Hover Only",
            crate::prefs::ToolbarMode::OnHover => "Toolbar: Always Show",
        };
        let mut items = vec![
            ("Open Settings  ⌘,", Message::OpenSettings),
            ("New File…  ⌘N", Message::NewFile),
            ("Open Folder…  ⌘O", Message::OpenFolderPicker),
            ("Refresh File / Folder  ⌘R", Message::Refresh),
            (
                crate::platform::REVEAL_FILE_COMMAND,
                Message::RevealFileInFinder,
            ),
            (
                "Show Local History of This File",
                Message::RevealLocalHistory,
            ),
            ("Copy Focused File Path  ⌘⌥C", Message::CopyFilePath),
            ("Find File in Workspace…  ⌘P", Message::OpenFileFinder),
            ("Go Back  ⌘[", Message::HistoryGo(HistoryDir::Back)),
            ("Go Forward  ⌘]", Message::HistoryGo(HistoryDir::Forward)),
            (
                // As the menu: ⌘B is bold on the WYSIWYG surface.
                "Toggle Sidebar  ⌘\\",
                Message::ToggleSidebar,
            ),
            ("Toggle Hidden Files  ⌘⇧.", Message::ToggleHidden),
            ("Find in Document  ⌘F", Message::ToggleSearch),
            ("Search All Files…  ⌘⇧F", Message::OpenVaultSearch),
            ("Go to Heading…  ⌘⇧O", Message::OpenHeadingList),
            ("Follow Link…  f", Message::OpenLinkList),
            ("Next Heading  ]", Message::HeadingStep(1)),
            ("Previous Heading  [", Message::HeadingStep(-1)),
            ("Next File in Folder  }", Message::FileStep(1)),
            ("Previous File in Folder  {", Message::FileStep(-1)),
            ("Next Change  n", Message::Changes(ChangesMessage::Step(1))),
            (
                "Previous Change  N",
                Message::Changes(ChangesMessage::Step(-1)),
            ),
            (
                "Show Text Before Change  b",
                Message::Changes(ChangesMessage::Before),
            ),
            (
                "Mark File as Read",
                Message::Changes(ChangesMessage::ReadOpen),
            ),
            (
                "Mark All Files as Read",
                Message::Changes(ChangesMessage::ReadAll),
            ),
            ("Toggle Source View  ⌘⇧E", Message::ToggleViewMode),
            ("Increase Font Size  ⌘+", Message::FontSizeUp),
            ("Decrease Font Size  ⌘-", Message::FontSizeDown),
            ("Reset Font Size  ⌘0", Message::FontSizeReset),
            ("Narrower Reading Width  ⌘⌥[", Message::ReadingWidthStep(-1)),
            ("Wider Reading Width  ⌘⌥]", Message::ReadingWidthStep(1)),
            ("Toggle Status Footer", Message::ToggleFooter),
            (
                toolbar,
                Message::SetToolbarMode(self.prefs.toolbar.toggled()),
            ),
            ("Toggle Soft Syntax Colors", Message::ToggleSoftSyntax),
            ("Toggle Smooth Scrolling", Message::ToggleSmoothScroll),
            ("Toggle Link Previews", Message::ToggleLinkPreviews),
            (
                "Toggle Change Marks",
                Message::Changes(ChangesMessage::Toggle),
            ),
            ("Toggle Mindmap  ⌘M", Message::ToggleMindmap),
            ("Toggle Folder Mindmap  ⌘⇧M", Message::ToggleFullMindmap),
            ("Toggle Mindmap Panel  ⌘⌥B", Message::ToggleMindmapPanel),
            (
                "Cycle Mindmap Panel Width  ⌘⌥W",
                Message::MindmapCyclePanelWidth,
            ),
            (
                "Toggle Mindmap Auto-Center",
                Message::ToggleMindmapAutocenter,
            ),
            (
                "Toggle Mindmap Scroll to Pan",
                Message::ToggleMindmapScrollPans,
            ),
            ("Cycle Theme  ⌘T", Message::ToggleTheme),
            ("Pick Theme…", Message::OpenThemePicker),
            ("Reload Custom Themes", Message::ReloadThemes),
            ("Open Themes Folder", Message::OpenThemesDir),
            ("Scroll to Top  Home / g", Message::ScrollToTop),
            ("Scroll to Bottom  End / G", Message::ScrollToBottom),
            (
                "Toggle Auto-Focus on Agent Nav",
                Message::ToggleAutoFocusOnNav,
            ),
            ("Show Keyboard Shortcuts  ⌘/", Message::ToggleShortcuts),
            ("Close Tab  ⌘W", Message::TabCloseActive),
            ("Reopen Closed Tab  ⌘⇧T", Message::TabReopenClosed),
            ("Take Screenshot", Message::TakeScreenshot),
            ("Export as HTML", Message::ExportHtml),
            ("Export as PDF", Message::ExportPdf),
            ("Print…", Message::PrintDocument),
            ("Open in Default App", Message::OpenFileInDefaultApp),
            (
                "Check for Updates",
                Message::CheckForUpdate { manual: true },
            ),
            (
                if crate::net::is_offline() {
                    "Turn Offline Mode Off"
                } else {
                    "Turn Offline Mode On"
                },
                Message::ToggleOffline,
            ),
        ];
        if cfg!(target_os = "macos") {
            items.extend([
                ("Cycle Window Glass", Message::CycleGlass),
                ("Cycle Window Glass Opacity", Message::CycleGlassOpacity),
            ]);
        }
        if self.view_mode == ViewMode::Mindmap && self.full_mindmap.is_none() {
            items.extend([
                (
                    "Mindmap: Show All Node Levels  ⌘K 0",
                    Message::FoldToLevel(0),
                ),
                ("Mindmap: Show 1 Node Level  ⌘K 1", Message::FoldToLevel(1)),
                ("Mindmap: Show 2 Node Levels  ⌘K 2", Message::FoldToLevel(2)),
                ("Mindmap: Show 3 Node Levels  ⌘K 3", Message::FoldToLevel(3)),
                ("Mindmap: Show 4 Node Levels  ⌘K 4", Message::FoldToLevel(4)),
                ("Mindmap: Show 5 Node Levels  ⌘K 5", Message::FoldToLevel(5)),
                ("Mindmap: Show 6 Node Levels  ⌘K 6", Message::FoldToLevel(6)),
            ]);
        }
        items.push(("Copy as Markdown", Message::RichCopyAsMarkdown));
        #[cfg(any(target_os = "macos", target_os = "linux"))]
        if crate::cli_install::should_offer() {
            items.push(("Install CLI", Message::InstallCli));
        }
        items
    }

    /// The top 200 workspace files for the file-finder query. View and key
    /// handling call this on every frame and keypress, so the last answer is
    /// kept until the query, the workspace root, or the file list changes.
    fn filtered_files(&self) -> Vec<(PathBuf, String, i32)> {
        let root = self.workspace.as_ref();
        if let Some(memo) = self.file_finder_memo.borrow().as_ref() {
            if memo.query == self.overlay_query
                && memo.root.as_ref() == root
                && memo.files_rev == self.workspace_files_rev
                && memo.files_len == self.workspace_files.len()
                && memo.reading_rev == self.reading_log.revision()
            {
                return memo.results.clone();
            }
        }
        let query = self.overlay_query.to_lowercase();
        let mut scored: Vec<(PathBuf, String, i32)> = self
            .workspace_files
            .iter()
            .filter_map(|p| {
                let rel = root
                    .and_then(|r| p.strip_prefix(r).ok())
                    .map(|x| x.to_string_lossy().into_owned())
                    .unwrap_or_else(|| p.to_string_lossy().into_owned());
                let s = picker::fuzzy_score_lowered(&query, &rel)?;
                Some((p.clone(), rel, s))
            })
            .collect();
        self.rank_recent_files(&mut scored, &query);
        // A pasted path that exists (inside the workspace or not) is the
        // first row, so Enter opens it.
        let home = dirs::home_dir();
        if let Some(p) = pasted_finder_path(&self.overlay_query, home.as_deref()) {
            let p = canonicalize_existing_path(p);
            scored.retain(|(q, _, _)| q != &p);
            let label = tilde_path(&p, home.as_deref());
            scored.insert(0, (p, label, i32::MAX));
        }
        scored.truncate(FILE_FINDER_RESULT_CAP);
        self.file_finder_memo.replace(Some(FileFinderMemo {
            query: self.overlay_query.clone(),
            root: root.cloned(),
            files_rev: self.workspace_files_rev,
            files_len: self.workspace_files.len(),
            reading_rev: self.reading_log.revision(),
            results: scored.clone(),
        }));
        scored
    }

    fn filtered_commands(&self) -> Vec<(&'static str, Message, i32)> {
        let mut scored: Vec<(&'static str, Message, i32)> = self
            .command_items()
            .into_iter()
            .filter_map(|(label, msg)| {
                // Typing matches the command's name; its shortcut only shows.
                let (name, _) = split_command_label(label);
                let s = picker::fuzzy_score(&self.overlay_query, name)?;
                Some((label, msg, s))
            })
            .collect();
        scored.sort_by(|a, b| b.2.cmp(&a.2));
        scored
    }

    fn filtered_themes(&self) -> Vec<ThemeEntry> {
        let mut out: Vec<ThemeEntry> = ThemePreset::ALL
            .into_iter()
            .map(ThemeEntry::Preset)
            .chain(
                self.custom_themes
                    .iter()
                    .map(|t| ThemeEntry::Custom(t.slug.clone(), t.name.clone(), t.palette)),
            )
            .filter(|t| {
                if self.overlay_query.is_empty() {
                    true
                } else {
                    picker::fuzzy_score(&self.overlay_query, t.label()).is_some()
                }
            })
            .collect();
        let _ = &mut out;
        out
    }

    fn reveal_current_file(&mut self) {
        let (Some(ws), Some(file)) = (self.workspace.as_ref(), self.file.as_ref()) else {
            return;
        };
        for a in tree::ancestors_of(ws, file) {
            self.expanded.insert(a);
        }
    }

    fn focused_file_path(&self) -> Option<PathBuf> {
        if let Some(WorkspaceNodeId::File(path)) = self
            .full_mindmap
            .as_ref()
            .and_then(|full| full.selected.as_ref())
        {
            return Some(path.clone());
        }

        // A hidden tree cursor is not a visible target: the open file is.
        let files_sidebar_active = self.sidebar_open
            && self.tree_cursor_shown
            && self.workspace.is_some()
            && self.sidebar_tab == SidebarTab::Files
            && self.full_mindmap.is_none();
        if files_sidebar_active {
            if let Some(root) = &self.workspace_tree {
                let rows =
                    tree::flatten_with_files(root, &self.workspace_sidebar_files, &self.expanded);
                if let Some(row) = rows.get(self.tree_cursor) {
                    if !row.node.is_dir() {
                        return Some(row.node.path().to_path_buf());
                    }
                }
            }
        }

        self.file.clone()
    }

    /// What the keyboard handler needs to know about the app: which
    /// surface owns the keys. [`key_message`] maps a key on it.
    fn key_context(&self) -> KeyContext {
        let base = self.key_context_base();
        let full_mindmap = base.full_mindmap;
        KeyContext {
            rich_editing: !full_mindmap && self.rich_editing(),
            rich_reading: !full_mindmap && self.rich_reading(),
            rich_selection_or_caret: !full_mindmap && self.rich_selection_or_caret(),
            ..base
        }
    }

    /// [`Self::key_context`] without the WYSIWYG fields, which depend on it.
    fn key_context_base(&self) -> KeyContext {
        let full_mindmap = self.full_mindmap.is_some();
        let focused = self.search_open && !full_mindmap;
        let overlay_open = self.overlay != Overlay::None;
        let vault_open = self.vault_open && !full_mindmap;
        let editing = self.view_mode == ViewMode::Raw && self.editor.is_some() && !full_mindmap;
        KeyContext {
            focused,
            overlay_open,
            tree_active: self.tree_keys_active(),
            outline_active: self.sidebar_open
                && self.sidebar_tab == SidebarTab::Outline
                && !full_mindmap
                && !self.reader_keys,
            sidebar_open: self.sidebar_open && !full_mindmap,
            editing,
            fold_chord: self.fold_chord_pending && !full_mindmap,
            mindmap: self.view_mode == ViewMode::Mindmap && !full_mindmap,
            vault_open,
            full_mindmap,
            tabs_allowed: tab_shortcuts_enabled(
                overlay_open,
                vault_open,
                focused,
                editing,
                self.dirty && !self.source_autosaves(),
            ),
            settings_open: self.settings_open,
            select_all: self.reader_select_all,
            close_confirm_open: self.close_confirm.is_some(),
            image_zoom_open: self.overlay == Overlay::ImageZoom,
            menu_open: self.context_menu.is_some(),
            renaming: self.tree_rename.is_some(),
            rich_editing: false,
            rich_reading: false,
            rich_link_open: self.rich_shown()
                && self.rich.doc.as_ref().is_some_and(|rd| rd.link.is_some()),
            rich_lang_open: self.rich_shown() && self.rich.lang.is_some(),
            rich_src_open: self.rich_shown() && self.rich.src.is_some(),
            rich_selection_or_caret: false,
            completing: self.link_complete.is_some(),
            change_shown: self.change_shown(),
        }
    }

    pub fn subscription(&self) -> iced::Subscription<Message> {
        let dnd = iced::event::listen_with(|ev, _status, _id| match ev {
            iced::Event::Window(event) => file_drag_message(event),
            _ => None,
        });
        let watcher =
            crate::watch::watch_subscription(self.file.clone().filter(|p| !is_scratch_path(p)))
                .map(Message::FileChanged);
        let theme_watcher =
            crate::theme_watch::watch_subscription().map(|()| Message::ThemeFilesChanged);
        let folder_watcher = crate::folder_watch::subscription(self.watched_folder())
            .map(|()| Message::Changes(ChangesMessage::FolderHint));
        let reading = if self.unread_on_screen() {
            changes::reading_ticks()
        } else {
            iced::Subscription::none()
        };
        let full_mindmap = self.full_mindmap.is_some();
        let keys = iced::event::listen_with(|ev, status, _id| {
            let is_keyboard = matches!(
                &ev,
                iced::Event::Keyboard(
                    iced::keyboard::Event::KeyPressed { .. }
                        | iced::keyboard::Event::KeyReleased { .. }
                        | iced::keyboard::Event::ModifiersChanged(_)
                )
            );
            if !is_keyboard {
                return None;
            }
            // Always surface keyboard events even when a child widget captured them,
            // so global shortcuts (Cmd+E, Cmd+S, Esc, etc.) still fire while the
            // text_editor is focused. We rely on the sub handler's modifier-aware
            // checks to avoid stealing plain typing keys.
            // Selectable reader text captures ⌘C when it copied a selection.
            // The map skips the "how to select" hint then, unless the whole
            // document is selected: that copy replaces the block's.
            let reader_copied = crate::selectable::copied_by_reader(&ev, status);
            Some((ev, reader_copied))
        })
        .with(self.key_context())
        .map(|(context, (ev, reader_copied))| key_message(context, ev, reader_copied));
        let scroller = match self.scroller_tick_interval(std::time::Instant::now()) {
            Some(every) => iced::time::every(every).map(|_| Message::ScrollerTick),
            None => iced::Subscription::none(),
        };
        // While a reader selection drag is past the viewport edge: a tick
        // that scrolls, and a release anywhere that stops it. Nothing runs
        // otherwise, so an idle reader does not redraw.
        let reader_autoscroll = if self.reader_autoscroll.is_some() {
            iced::Subscription::batch([
                iced::time::every(std::time::Duration::from_millis(16))
                    .map(|_| Message::ReaderAutoScrollTick),
                iced::event::listen_with(|ev, _status, _id| match ev {
                    iced::Event::Mouse(iced::mouse::Event::ButtonReleased(
                        iced::mouse::Button::Left,
                    )) => Some(Message::ReaderAutoScroll(None)),
                    _ => None,
                }),
            ])
        } else {
            iced::Subscription::none()
        };
        // While a glide runs: a step each frame, and a wheel or a press
        // that hands the reader back to the pointer. Idle otherwise.
        let glide = if self.smooth_scroll.is_active() {
            iced::Subscription::batch([
                iced::window::frames().map(Message::SmoothScrollFrame),
                iced::event::listen_with(|ev, _status, _id| match ev {
                    iced::Event::Mouse(
                        iced::mouse::Event::WheelScrolled { .. }
                        | iced::mouse::Event::ButtonPressed(_),
                    ) => Some(Message::SmoothScrollStop),
                    _ => None,
                }),
            ])
        } else if self.smooth_scroll.jump().is_some() {
            // The jump's target stays put until the pointer moves the page.
            iced::event::listen_with(|ev, _status, _id| match ev {
                iced::Event::Mouse(
                    iced::mouse::Event::WheelScrolled { .. } | iced::mouse::Event::ButtonPressed(_),
                ) => Some(Message::SmoothScrollStop),
                _ => None,
            })
        } else {
            iced::Subscription::none()
        };
        let tab_press = if self.tab_press.is_some() {
            iced::event::listen_with(|ev, _status, _id| tab_press_message(&ev))
        } else {
            iced::Subscription::none()
        };
        let tab_split = if self.tab_split_drag.is_some() {
            iced::event::listen_with(|ev, _status, _id| tab_split_drag_message(&ev))
        } else if self.tab_split_hovered {
            iced::event::listen_with(|ev, _status, _id| tab_split_hover_message(&ev))
        } else {
            iced::Subscription::none()
        };
        let drag = if self.sidebar_drag.is_some() && !full_mindmap {
            iced::event::listen_with(|ev, _status, _id| sidebar_drag_message(&ev))
        } else {
            iced::Subscription::none()
        };
        let mind_drag = if (full_mindmap || self.view_mode == ViewMode::Mindmap)
            && self.mindmap_panel_drag.is_some()
        {
            iced::event::listen_with(|ev, _status, _id| match ev {
                iced::Event::Mouse(iced::mouse::Event::CursorMoved { position }) => {
                    Some(Message::MindmapPanelDragMove(position.x))
                }
                iced::Event::Mouse(iced::mouse::Event::ButtonReleased(
                    iced::mouse::Button::Left,
                )) => Some(Message::MindmapPanelDragEnd),
                _ => None,
            })
        } else {
            iced::Subscription::none()
        };
        // The mouse side buttons. The closure returns `None` for every
        // other event, so it adds no messages and no redraws.
        let mouse_history = iced::event::listen_with(|ev, _status, _id| mouse_history_message(&ev));
        let ipc = iced::Subscription::run(ipc_subscription_stream);
        let native_pinch = crate::native_pinch::subscription().map(Message::MindmapNativePinch);
        let native_swipe = crate::native_swipe::subscription().map(|swipe| {
            use crate::native_swipe::{Swipe, SwipeEvent};
            let dir = |swipe| match swipe {
                Swipe::Back => HistoryDir::Back,
                Swipe::Forward => HistoryDir::Forward,
            };
            match swipe {
                SwipeEvent::Moved {
                    swipe,
                    amount,
                    held,
                } => Message::NativeSwipeMoved(dir(swipe), amount, held),
                SwipeEvent::Completed(swipe) => Message::NativeSwipe(dir(swipe)),
            }
        });
        let swipe_hint = if self.swipe_hint_runs() {
            iced::window::frames().map(Message::SwipeHintFrame)
        } else {
            iced::Subscription::none()
        };
        let macos_open = crate::macos_open::subscription().map(Message::OpenExternalPath);
        let macos_quit = crate::macos_quit::subscription().map(|()| Message::QuitRequested);
        let native_menu = crate::native_menu::subscription().map(Message::NativeMenu);
        let close_requests = iced::window::close_requests().map(Message::WindowCloseRequested);
        let window_events = iced::window::events().filter_map(|(id, event)| match event {
            iced::window::Event::Unfocused => Some(Message::WindowUnfocused(id)),
            iced::window::Event::Opened { size, position } => {
                Some(Message::WindowOpened(id, size, position))
            }
            iced::window::Event::Moved(position) => Some(Message::WindowMoved(id, position)),
            iced::window::Event::Focused => Some(Message::WindowFocused(id)),
            iced::window::Event::Rescaled(_) => Some(Message::RefreshWindowMode(id)),
            iced::window::Event::Resized(size) => Some(Message::WindowResized(id, size)),
            _ => None,
        });
        // A click anywhere, including the start of a new drag, ends a
        // whole-document selection.
        let select_all_clear = if self.select_all_clear_listens() {
            iced::event::listen_with(|ev, _status, _id| select_all_ends_on(&ev))
        } else {
            iced::Subscription::none()
        };
        iced::Subscription::batch([
            dnd,
            mouse_history,
            crate::system_look::subscription().map(|()| Message::SystemLookChanged),
            select_all_clear,
            watcher,
            theme_watcher,
            folder_watcher,
            reading,
            keys,
            scroller,
            reader_autoscroll,
            glide,
            drag,
            tab_press,
            tab_split,
            mind_drag,
            window_events,
            ipc,
            native_pinch,
            native_swipe,
            swipe_hint,
            macos_open,
            macos_quit,
            native_menu,
            close_requests,
        ])
    }

    pub fn view(&self) -> Element<'_, Message> {
        {
            use std::sync::OnceLock;
            // Print first_view BEFORE the font-load block so the timing reflects
            // when the window can actually paint (font load runs lazily after).
            static BENCH: OnceLock<bool> = OnceLock::new();
            if *BENCH.get_or_init(|| std::env::var_os("RMDV_BENCH_STARTUP").is_some()) {
                static FIRST: OnceLock<()> = OnceLock::new();
                FIRST.get_or_init(|| {
                    if let Some(d) = crate::bench::since_process_start() {
                        eprintln!("startup: first_view={:?}", d);
                    }
                });
            }
            static FONTS_LOADED: OnceLock<()> = OnceLock::new();
            FONTS_LOADED.get_or_init(|| {
                // iced scans the system fonts when its font system is first
                // used; `fonts::load` has started that already.
                let _ = iced::advanced::graphics::text::font_system();
                if std::env::var_os("RMDV_BENCH_STARTUP").is_some() {
                    if let Some(d) = crate::bench::since_process_start() {
                        eprintln!("startup: fonts_loaded={:?}", d);
                    }
                }
            });
        }
        let pal = self.view_palette();
        let reader_ground = self.reader_ground();
        let reader_fill = self.reader_fill();
        let recently_scrolled = self
            .last_scroll_at
            .is_some_and(|t| t.elapsed() < std::time::Duration::from_millis(SCROLLER_FADE_MS));
        let scroller_alpha = self.reader_scroller.alpha(std::time::Instant::now());
        let full_mindmap = self.full_mindmap.is_some();
        let footer_visible = !full_mindmap
            && !self.settings_open
            && self.show_footer
            && self.file.is_some()
            && !is_image_path(self.file.as_deref())
            && self.view_mode != ViewMode::Mindmap;

        let toolbar_always = self.prefs.toolbar == crate::prefs::ToolbarMode::Always;
        let reader_top_pad = self.body_top_pad();
        let reader: Element<'_, Message> = if self.settings_open {
            // Drawn over whatever view is open, which stays untouched below.
            arrow_cursor(settings_page(self, pal, reader_fill))
        } else if full_mindmap {
            self.full_mindmap_view(pal, recently_scrolled)
        } else if self.vault_open {
            // Workspace-level page — renders before the file/welcome checks so
            // it works with no document open.
            arrow_cursor(vault_search_page(self, pal, reader_fill))
        } else if let Some(err) = &self.error {
            let mut actions =
                irow![secondary_button("Dismiss", pal).on_press(Message::DismissError)]
                    .spacing(8)
                    .align_y(iced::Alignment::Center);
            if let Some(path) = self.error_reveal_path() {
                actions = actions.push(
                    secondary_button(crate::platform::REVEAL, pal)
                        .on_press(Message::RevealPath(path.to_path_buf())),
                );
            }
            actions = actions
                .push(primary_button("Open Folder", pal).on_press(Message::OpenFolderPicker));
            arrow_cursor(centered_card(
                column![
                    text("Couldn't open file").size(20).color(pal.fg),
                    text(err.clone()).color(pal.muted).size(13),
                    Space::new().height(8),
                    actions,
                ]
                .spacing(10)
                .align_x(iced::Alignment::Center)
                .into(),
                pal,
            ))
        } else if self.file.is_none() {
            arrow_cursor(welcome_view(&self.recent, pal))
        } else if let Some(path) = self.pdf_without_text() {
            arrow_cursor(pdf_without_text_view(path, pal))
        } else {
            // Results still belong to the previous query while a debounced
            // search is pending, so don't mark any hit as current.
            let current = if self.search_pending {
                None
            } else {
                self.matches.get(self.match_idx)
            };
            let hl = Highlight {
                query: self.query.clone(),
                current_block: current.map(|m| m.block),
                current_in_block: current.map(|m| m.in_block).unwrap_or(0),
            };
            let body: Element<'_, Message> = if self.view_mode == ViewMode::Mindmap {
                let (nodes, content_size, _) = self.mindmap_layout();
                let program = crate::mindmap::MindmapProgram {
                    nodes,
                    content_size,
                    palette: pal,
                    background: reader_fill,
                    selected: self.mindmap_selected,
                    // Document Mindmap keeps its historical selection-driven
                    // animated positioning. Full Mindmap passes a separate
                    // explicit focus request above.
                    focus: None,
                    panel_open: self.mindmap_panel_open,
                    panel_width: self.mindmap_panel_width,
                    autocenter: self.mindmap_autocenter,
                    layout_generation: Some(self.mindmap_layout_generation.get()),
                    keyboard_zoom_enabled: self.overlay == Overlay::None
                        && !self.search_open
                        && !self.fold_chord_pending
                        && self.context_menu.is_none(),
                    native_pinch_log: self.mindmap_native_pinch_log,
                    scroll_pans: self.prefs.mindmap_scroll_pans,
                    zoom_request: self.mindmap_zoom_request,
                    on_toggle: Box::new(Message::MindmapToggleNode),
                    on_select: Box::new(Message::MindmapSelectLeaf),
                    // A double click reads a heading in the Reader. The
                    // JSON/YAML map has no reader position to jump to.
                    on_activate: if self.is_data_doc {
                        None
                    } else {
                        Some(Box::new(Message::MindmapActivateNode))
                    },
                    hover_text: None,
                    on_context: Some(Box::new(Message::MindmapContextMenu)),
                    on_deselect: Message::MindmapDeselect,
                };
                let canvas_el: Element<'_, Message> = iced::widget::canvas(program)
                    .width(Length::Fill)
                    .height(Length::Fill)
                    .into();
                // JSON and YAML have no reading position for Enter.
                let hints: &[(&str, &str)] = if self.is_data_doc {
                    &[("←↑→↓", "move"), ("Space", "fold")]
                } else {
                    &[("←↑→↓", "move"), ("Space", "fold"), ("Enter", "read")]
                };
                let canvas_with_hint: Element<'_, Message> =
                    stack![canvas_el, floating_mindmap_controls(hints, pal),]
                        .width(Length::Fill)
                        .height(Length::Fill)
                        .into();
                // The canvas keeps its tree position whether or not the
                // panel is shown, so a panel toggle keeps its zoom, pan, and
                // pointer focus.
                let mut body = irow![canvas_with_hint];
                if self.mindmap_panel_open {
                    let panel = self.mindmap_panel_view(
                        &pal,
                        &hl,
                        recently_scrolled,
                        self.mindmap_panel_width,
                    );
                    let panel = with_panel_close(panel, Message::ToggleMindmapPanel, pal);
                    let handle = mindmap_panel_resize_handle(reader_fill, pal);
                    body = body.push(handle).push(panel);
                }
                // A press in the map takes the keys, as one in the page.
                PressWatch::new(body)
                    .on_press_inside(
                        (self.sidebar_open && !self.reader_keys).then_some(Message::ReaderPressed),
                    )
                    .into()
            } else if self.view_mode == ViewMode::Raw {
                if let Some(ed) = self.editor.as_ref() {
                    self.source_body(ed, pal)
                } else {
                    let fallback = text(self.source.as_str())
                        .font(crate::fonts::MONO)
                        .size(self.typography.code_size)
                        .color(pal.fg);
                    container(
                        container(fallback)
                            .width(Length::Fill)
                            .max_width(self.reading_max_width()),
                    )
                    .width(Length::Fill)
                    .height(Length::Fill)
                    .center_x(Length::Fill)
                    .into()
                }
            } else if let Some(el) = self.rich_body(&hl, recently_scrolled) {
                // The WYSIWYG surface scrolls itself (MDV-051).
                el
            } else if self.is_data_doc {
                if let Some((_, Block::CodeBlock { code, .. })) = self.ast.first() {
                    crate::render::data_document(
                        &self.ast,
                        code,
                        self.data_colors(code, &pal),
                        &pal,
                        &self.typography,
                        &hl,
                    )
                } else {
                    crate::render::render(
                        &self.ast,
                        &pal,
                        &self.typography,
                        &hl,
                        Some(&self.virt_window),
                        &self.image_cache,
                        self.file.as_deref(),
                        &self.folded,
                        self.hovered_heading,
                        &self.diagram_cache,
                        self.diagram_theme_id,
                        true,
                        (0, 0),
                        recently_scrolled,
                        crate::render::ReadingWidth::Fill,
                        self.copy_flash.map(|(_, key)| key),
                        Some(&self.broken_links),
                    )
                }
            } else {
                crate::render::render(
                    &self.ast,
                    &pal,
                    &self.typography,
                    &hl,
                    Some(&self.virt_window),
                    &self.image_cache,
                    self.file.as_deref(),
                    &self.folded,
                    self.hovered_heading,
                    &self.diagram_cache,
                    self.diagram_theme_id,
                    true,
                    (0, 0),
                    recently_scrolled,
                    crate::render::ReadingWidth::Fill,
                    self.copy_flash.map(|(_, key)| key),
                    Some(&self.broken_links),
                )
            };
            if self.view_mode == ViewMode::Raw
                || self.view_mode == ViewMode::Mindmap
                || self.rich_shown()
            {
                container(body)
                    .width(Length::Fill)
                    .height(Length::Fill)
                    .style(move |_| container::Style {
                        background: Some(reader_fill.into()),
                        ..Default::default()
                    })
                    .into()
            } else {
                // Whole-document selection: one selection-colored quad behind
                // the reading column, plus a hint. Cheaper than highlighting
                // each block, and it covers off-screen blocks as they scroll in.
                let select_all = self.reader_select_all && self.reader_shows_document();
                let column = container(body)
                    .id(iced::widget::Id::new("reader-column"))
                    .max_width(self.reading_max_width())
                    .width(Length::Fill)
                    .style(move |_| container::Style {
                        background: select_all.then(|| pal.selection.into()),
                        ..Default::default()
                    });
                let scroll = scrollable(
                    container(column)
                        .padding(Padding {
                            top: reader_top_pad,
                            right: BODY_SIDE_PAD,
                            bottom: BODY_BOTTOM_PAD,
                            left: BODY_SIDE_PAD,
                        })
                        .center_x(Length::Fill)
                        .width(Length::Fill),
                )
                .id(Self::scroll_id())
                .height(Length::Fill)
                .on_scroll(Message::BodyScrolled)
                .direction(reader_scroll_direction(self.reader_scroller.hovered))
                .style(move |_, status| reader_scrollable_style(status, pal, scroller_alpha));
                // The gate arms a two-finger swipe (macOS).
                let gate = Gate::Reader {
                    swipe: self.reader_swipe_probe(),
                };
                let scroll = WheelGate::new(scroll, gate);
                // A right press beside the text (the margins, below the
                // end) opens the reader's menu too; the text reports its
                // own presses first.
                let scroll = iced::widget::mouse_area(scroll)
                    .on_right_press(Message::ReaderContextMenu(ReaderHit::default()));
                // A press in the page gives the reader the keys the open
                // sidebar has.
                let scroll: Element<'_, Message> = PressWatch::new(scroll)
                    .on_press_inside(
                        (self.sidebar_open && !self.reader_keys).then_some(Message::ReaderPressed),
                    )
                    .into();
                // The scrollbar's strip reports hover so the bar widens; it
                // takes no presses, so the scrollbar under it gets them.
                let scroll: Element<'_, Message> = stack![scroll, reader_scrollbar_strip()]
                    .width(Length::Fill)
                    .height(Length::Fill)
                    .into();
                if select_all {
                    stack![
                        scroll,
                        floating_mindmap_hint(&[("⌘C", "copy all"), ("Esc", "cancel")], pal),
                    ]
                    .width(Length::Fill)
                    .height(Length::Fill)
                    .into()
                } else {
                    scroll
                }
            }
        };

        let find_bar_open = self.search_open && !full_mindmap;
        let sidebar_visible = !full_mindmap && self.sidebar_open && self.workspace.is_some();
        // On hover, the toolbar's band lies over the top of the reader, under
        // the find bar when that is open.
        let reader: Element<'_, Message> = if toolbar_always {
            reader
        } else {
            let revealed = self.toolbar_revealed.then(|| {
                toolbar(
                    self,
                    pal,
                    ToolbarLook {
                        fill: reader_ground,
                        left_inset: toolbar_left_inset(
                            !sidebar_visible && !find_bar_open,
                            self.window_fullscreen,
                        ),
                        corner_radius: if sidebar_visible && !find_bar_open {
                            READER_CORNER_RADIUS
                        } else {
                            0.0
                        },
                        hairline: true,
                    },
                )
            });
            // The vault search page keeps its own bar (query, Search, Close)
            // in the top band; the band would cover it.
            let vault_page = self.vault_open && !self.settings_open && !full_mindmap;
            let band: Element<'_, Message> = if vault_page {
                Space::new().into()
            } else {
                toolbar_band(revealed)
            };
            stack![reader, band]
                .width(Length::Fill)
                .height(Length::Fill)
                .into()
        };
        let reader = stack![reader, self.swipe_hint_layer(pal)]
            .width(Length::Fill)
            .height(Length::Fill);
        let reader_with_search: Element<'_, Message> = if find_bar_open {
            column![
                arrow_cursor(search_bar_view(
                    &self.query,
                    &self.matches,
                    self.match_idx,
                    self.search_pending,
                    pal,
                )),
                reader,
            ]
            .into()
        } else {
            reader.into()
        };

        // Always: the toolbar sits above everything in the reader panel; the
        // panel's own fill shows through it. It is a layer over the reader's
        // reserved top strip, not a column row: a stack stops at the press
        // the toolbar takes, so the source editor below keeps its focus.
        let reader_with_search: Element<'_, Message> = if toolbar_always {
            stack![
                container(reader_with_search)
                    .padding(Padding {
                        top: TOOLBAR_H,
                        ..Padding::ZERO
                    })
                    .width(Length::Fill)
                    .height(Length::Fill),
                toolbar(
                    self,
                    pal,
                    ToolbarLook {
                        fill: Color::TRANSPARENT,
                        left_inset: toolbar_left_inset(!sidebar_visible, self.window_fullscreen),
                        corner_radius: 0.0,
                        // A rule under the bar so it reads apart from the
                        // content, which shares its fill.
                        hairline: true,
                    },
                ),
            ]
            .width(Length::Fill)
            .height(Length::Fill)
            .into()
        } else {
            reader_with_search
        };
        let main_area: Element<'_, Message> =
            if !full_mindmap && self.sidebar_open && self.workspace.is_some() {
                // View panel paints its own rounded background. iced 0.14 doesn't
                // mask child draws to the radius, but background fill does respect
                // it — so the corner pixels outside the radius are transparent and
                // show the sidebar-colored area behind. Reader content has enough
                // padding that no text falls into the corner curve.
                let reader_panel = container(reader_with_search)
                    .width(Length::Fill)
                    .height(Length::Fill)
                    .style(move |_| container::Style {
                        background: Some(reader_ground.into()),
                        border: Border {
                            color: Color::TRANSPARENT,
                            width: 0.0,
                            radius: iced::border::top_left(READER_CORNER_RADIUS),
                        },
                        ..Default::default()
                    });
                // Whole-window glass leaves the ground clear, so the corner
                // paints the sidebar's tint itself and joins the sidebar.
                let reader_panel: Element<'_, Message> = if self.glass() == Glass::Window {
                    stack![
                        // The first layer sizes the stack, so it fills the area.
                        container(corner_fill(
                            self.chrome_palette().sidebar,
                            READER_CORNER_RADIUS,
                        ))
                        .width(Length::Fill)
                        .height(Length::Fill),
                        reader_panel,
                    ]
                    .into()
                } else {
                    reader_panel.into()
                };
                irow![
                    arrow_cursor(sidebar_view(self, self.chrome_palette())),
                    sidebar_resize_handle(self.chrome_palette()),
                    reader_panel,
                ]
                .into()
            } else {
                container(reader_with_search)
                    .width(Length::Fill)
                    .height(Length::Fill)
                    .into()
            };

        // When the sidebar is open, the area "behind" the view panel's rounded
        // top-left corner needs to look like sidebar, so the cutout pixels
        // outside the reader's rounded background pick up sidebar color.
        let main_bg = if !full_mindmap && self.sidebar_open && self.workspace.is_some() {
            self.chrome_ground()
        } else {
            reader_ground
        };
        let main = container(main_area)
            .style(move |_| container::Style {
                background: Some(main_bg.into()),
                ..Default::default()
            })
            .width(Length::Fill)
            .height(Length::Fill);

        let overlay_layer: Element<'_, Message> = match self.overlay {
            Overlay::None => Space::new().into(),
            Overlay::FolderPicker => {
                folder_picker_overlay(self.picker.as_ref(), self.overlay_selected, pal)
            }
            Overlay::FileFinder => {
                let files = self.filtered_files();
                file_finder_overlay(
                    &self.overlay_query,
                    files,
                    self.folder_unread(),
                    self.overlay_selected,
                    |path| self.reading_log.resume(path),
                    pal,
                )
            }
            Overlay::Headings | Overlay::Links => jump_overlay(
                self.overlay == Overlay::Headings,
                &self.overlay_query,
                self.filtered_jumps(),
                self.overlay_selected,
                self.overlay_viewport.as_ref(),
                pal,
            ),
            Overlay::Command => {
                let cmds = self.filtered_commands();
                command_overlay(&self.overlay_query, cmds, self.overlay_selected, pal)
            }
            Overlay::ThemePicker => {
                let themes = self.filtered_themes();
                theme_overlay(
                    &self.overlay_query,
                    themes,
                    self.overlay_selected,
                    self.theme_id.clone(),
                    pal,
                )
            }
            Overlay::Shortcuts => shortcuts_overlay(pal),
            Overlay::ImageZoom => {
                // A sharper raster, once made, draws at the inline raster's
                // size, so the zoom does not jump when it arrives.
                let raster = self.image_zoom_raster.as_ref();
                let diagram = raster
                    .and_then(|r| r.sharp.as_ref().map(|(_, handle)| handle))
                    .or(self.zoom_diagram.as_ref());
                image_zoom_overlay(
                    self.zoom_url.as_deref(),
                    diagram,
                    &self.image_cache,
                    ImageZoomInput {
                        request: self.image_zoom_request,
                        pinch_log: self.image_zoom_pinch_log,
                        content: raster.map(|r| iced::Size::new(r.base.0 as f32, r.base.1 as f32)),
                    },
                    pal,
                )
            }
        };
        // Status footer floats over the reader (content scrolls behind it),
        // pinned bottom-right. Shown for any open document except mindmap.
        let footer_layer: Element<'_, Message> = if footer_visible {
            status_footer(
                FooterCounts {
                    words: self.source_words,
                    characters: self.source_chars,
                },
                self.prefs.footer_stat,
                pal,
            )
        } else {
            Space::new().into()
        };
        // Floating cheatsheet button, bottom-right of the active reader or mindmap.
        // Sits just above the word-count pill when the footer is visible; drops to
        // the corner when it's off. Hidden only while an overlay is open.
        let kb_button_layer: Element<'_, Message> = if self.overlay == Overlay::None {
            let bottom_pad = if footer_visible {
                KEYBOARD_BUTTON_FOOTER_BOTTOM_PAD
            } else {
                KEYBOARD_BUTTON_BOTTOM_PAD
            };
            container(action_tip(
                ghost_lu(ic::KEYBOARD, pal).on_press(Message::ToggleShortcuts),
                "Keyboard Shortcuts",
                Some("⌘/"),
                iced::widget::tooltip::Position::Left,
                pal,
            ))
            .width(Length::Fill)
            .height(Length::Fill)
            .padding(Padding {
                top: 0.0,
                right: 12.0,
                bottom: bottom_pad,
                left: 0.0,
            })
            .align_x(iced::alignment::Horizontal::Right)
            .align_y(iced::alignment::Vertical::Bottom)
            .into()
        } else {
            Space::new().into()
        };
        // A link's preview opens beside the pointer with its destination
        // integrated at the bottom of the card; without a known pointer or
        // window size it falls back to the reader's bottom-left edge.
        let shown_preview = self.shown_link_preview();
        let preview_dest = self.hovered_link.as_ref().map(|l| l.label.as_str());
        let reader_left = if sidebar_visible {
            self.sidebar_width
        } else {
            0.0
        };
        let link_preview_layer: Element<'_, Message> =
            match (shown_preview, self.link_preview_at, self.window_size) {
                (Some(preview), Some(at), Some(window)) => {
                    link_preview_layer(preview, preview_dest, link_preview_place(at, window), pal)
                }
                (Some(preview), _, _) => link_preview_layer(
                    preview,
                    preview_dest,
                    PreviewPlace {
                        left: reader_left + 12.0,
                        top: None,
                        bottom: Some(14.0),
                    },
                    pal,
                ),
                _ => Space::new().into(),
            };
        // Only show the standalone bottom-left destination pill when no
        // unified preview card is currently displayed.
        let link_pill_layer: Element<'_, Message> = match (&self.hovered_link, shown_preview) {
            (Some(link), None) => link_pill(&link.label, pal, reader_left),
            _ => Space::new().into(),
        };
        // The hidden sidebar peeks over the content from the left edge. The
        // layer is always built, so its band keeps its state (a held button)
        // across rebuilds.
        let peek_allowed = self.sidebar_peek_allowed();
        let retracting = self.sidebar_peek_retracting && !self.sidebar_peek;
        let peek: Element<'_, Message> = if (self.sidebar_peek || retracting) && peek_allowed {
            arrow_cursor(sidebar_peek_view(self))
        } else {
            Space::new().into()
        };
        let peek_layer: Element<'_, Message> = EdgePeek::new(peek)
            .on_enter((peek_allowed && !self.sidebar_peek).then_some(Message::SidebarPeek(true)))
            .slide(
                self.sidebar_peek && peek_allowed,
                if self.system.reduce_motion {
                    0.0
                } else {
                    self.sidebar_width
                },
            )
            .retract(retracting && peek_allowed)
            .top(TOOLBAR_BAND_H)
            .into();
        let base: Element<'_, Message> = iced::widget::stack![
            Element::from(main),
            arrow_cursor(footer_layer),
            arrow_cursor(kb_button_layer),
            arrow_cursor(self.change_pill(pal, reader_left)),
            link_pill_layer,
            link_preview_layer,
            arrow_cursor(self.conflict_layer(pal)),
            arrow_cursor(self.recovery_layer(pal)),
            arrow_cursor(self.link_complete_layer(
                pal,
                if sidebar_visible {
                    self.sidebar_width
                } else {
                    0.0
                },
            )),
            peek_layer,
            arrow_cursor(overlay_layer)
        ]
        .into();
        let close_confirm_layer: Element<'_, Message> = if self.close_confirm.is_some() {
            close_confirm_overlay(self.file.as_deref(), pal)
        } else {
            Space::new().into()
        };
        let toast_layer: Element<'_, Message> = match &self.toast {
            Some(t) => toast_overlay(t, pal),
            None => Space::new().into(),
        };
        // Progress has its own neutral layer and never replaces the ordinary
        // toast. The stack order keeps attention/error feedback above this
        // persistent status while preserving each toast's expiry timing.
        let progress_layer: Element<'_, Message> = match &self.full_mindmap_progress {
            Some(progress) if self.full_mindmap.is_some() => {
                full_mindmap_progress_overlay(progress, pal)
            }
            _ => Space::new().into(),
        };
        let drop_layer: Element<'_, Message> = if self.drop_hover {
            drop_highlight(pal)
        } else {
            Space::new().into()
        };
        let update_layer: Element<'_, Message> = match &self.pending_update {
            Some(u) => update_banner(&u.version, pal),
            None => Space::new().into(),
        };
        let menu_layer: Element<'_, Message> = match &self.context_menu {
            Some(menu) => context_menu_layer(menu, pal),
            None => Space::new().into(),
        };
        let root = iced::widget::stack![
            base,
            arrow_cursor(close_confirm_layer),
            arrow_cursor(progress_layer),
            arrow_cursor(toast_layer),
            arrow_cursor(update_layer),
            arrow_cursor(menu_layer),
            drop_layer
        ];
        // The picker's double-click: presses are reported only while the
        // picker is open or a row click just closed it.
        let report: fn(bool) -> Message = |double| Message::PickerPointerPress { double };
        let watching =
            self.overlay == Overlay::FolderPicker || self.picker_click != PickerClick::Idle;
        PressWatch::new(root)
            .on_press(watching.then_some(report))
            .on_right_press(Message::PointerRightPress)
            .swallow_double(self.picker_click != PickerClick::Idle)
            .into()
    }
}

/// A press ends the whole-document selection; a right press keeps it, for
/// the reader's context menu to copy.
fn select_all_ends_on(event: &iced::Event) -> Option<Message> {
    match event {
        iced::Event::Mouse(iced::mouse::Event::ButtonPressed(button))
            if *button != iced::mouse::Button::Right =>
        {
            Some(Message::ClearSelectAll)
        }
        _ => None,
    }
}

fn inline_text_bytes(items: &[Inline]) -> usize {
    items
        .iter()
        .map(|i| match i {
            Inline::Text(t) | Inline::Code(t) | Inline::Math { text: t, .. } => t.len(),
            Inline::Emph(c)
            | Inline::Strong(c)
            | Inline::Strike(c)
            | Inline::Highlight(c)
            | Inline::Tag { children: c, .. } => inline_text_bytes(c),
            Inline::Image { url, alt, .. } => url.len().saturating_add(alt.len()),
            Inline::Link { children, url } => inline_text_bytes(children).saturating_add(url.len()),
        })
        .sum()
}

fn block_text_bytes(block: &Block) -> usize {
    match block {
        Block::Heading { inlines, .. } | Block::Paragraph(inlines) => inline_text_bytes(inlines),
        Block::CodeBlock { code, .. } => code.len(),
        Block::Blockquote(blocks) => blocks.iter().map(block_text_bytes).sum(),
        Block::List { items, .. } => items
            .iter()
            .flat_map(|item| item.blocks.iter())
            .map(block_text_bytes)
            .sum(),
        Block::Table { headers, rows, .. } => headers
            .iter()
            .chain(rows.iter().flat_map(|row| row.iter()))
            .map(|cells| inline_text_bytes(cells))
            .sum(),
        Block::Image { url, alt, link, .. } => url
            .len()
            .saturating_add(alt.len())
            .saturating_add(link.as_ref().map_or(0, String::len)),
        Block::Diagram { source, .. } => source.len(),
        Block::Rule => 0,
        Block::Callout { title, blocks, .. } => blocks
            .iter()
            .map(block_text_bytes)
            .sum::<usize>()
            .saturating_add(inline_text_bytes(title)),
    }
}

/// Every image url in `block`, including images nested in quotes,
/// callouts and list items.
fn collect_image_urls(block: &Block, out: &mut Vec<String>) {
    match block {
        Block::Image { url, .. } => out.push(url.clone()),
        Block::Blockquote(blocks) | Block::Callout { blocks, .. } => {
            blocks.iter().for_each(|b| collect_image_urls(b, out))
        }
        Block::List { items, .. } => items
            .iter()
            .flat_map(|i| i.blocks.iter())
            .for_each(|b| collect_image_urls(b, out)),
        Block::Table { headers, rows, .. } => {
            crate::ast::cell_images(headers, rows).for_each(|url| out.push(url.to_string()))
        }
        _ => {}
    }
}

fn diagram_hash_present(blocks: &[(crate::ast::BlockId, Block)], hash: u64) -> bool {
    blocks
        .iter()
        .any(|(_, block)| block_contains_diagram_hash(block, hash))
}

fn block_contains_diagram_hash(block: &Block, hash: u64) -> bool {
    match block {
        Block::Diagram { hash: h, .. } => *h == hash,
        Block::Blockquote(blocks) | Block::Callout { blocks, .. } => blocks
            .iter()
            .any(|block| block_contains_diagram_hash(block, hash)),
        Block::List { items, .. } => items.iter().any(|item| {
            item.blocks
                .iter()
                .any(|block| block_contains_diagram_hash(block, hash))
        }),
        _ => false,
    }
}

/// How long a toast stays on screen: a toast with an action button or an
/// error stays long enough to read and act on; a status note goes quickly.
fn toast_duration(toast: &Toast) -> std::time::Duration {
    if toast.action.is_some() || toast.error {
        std::time::Duration::from_secs(8)
    } else {
        std::time::Duration::from_millis(1500)
    }
}

/// The message a file or folder dropped on the window sends. It shares the
/// Finder open path: a folder opens as the workspace, a file honors Full
/// Mindmap and the unsaved-edits guard, and an open overlay closes.
fn dropped_path_message(path: PathBuf) -> Message {
    Message::FileDropped(path)
}

/// The message a file drag over the window sends: entering shows the drop
/// highlight; leaving or dropping removes it. Each arrives once per file, not
/// per pointer move.
fn file_drag_message(event: iced::window::Event) -> Option<Message> {
    match event {
        iced::window::Event::FileHovered(_) => Some(Message::DropHover(true)),
        iced::window::Event::FilesHoveredLeft => Some(Message::DropHover(false)),
        iced::window::Event::FileDropped(path) => Some(dropped_path_message(path)),
        _ => None,
    }
}

/// The path Finder can reveal for `path`: the path itself, or its nearest
/// existing folder when it no longer exists.
fn reveal_target(path: &Path) -> PathBuf {
    path.ancestors()
        .find(|ancestor| ancestor.exists())
        .unwrap_or(path)
        .to_path_buf()
}

#[cfg(test)]
mod autosave_tests;
#[cfg(test)]
mod format_tests;
#[cfg(test)]
mod gate_tests;
#[cfg(test)]
mod long_block_tests;
#[cfg(test)]
mod pointer_tests;
#[cfg(test)]
mod rich_tests;
#[cfg(test)]
mod tests;
