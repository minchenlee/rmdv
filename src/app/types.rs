//! Small state types shared by the app's update and view code.

use super::*;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ViewMode {
    Rendered,
    Raw,
    Mindmap,
}

/// The views the toolbar's segmented control switches between.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ToolbarView {
    Read,
    Edit,
    /// Either level: the open document's headings or its folder.
    Mindmap,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SidebarTab {
    Files,
    Outline,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MindmapDir {
    Up,
    Down,
    Left,
    Right,
}

/// What the folder picker's last row click did, for its double-click. The
/// next left press always consumes it; closing the picker drops a
/// `Descended`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(super) enum PickerClick {
    #[default]
    Idle,
    /// The click descended into this folder. When the next press completes
    /// a double-click, it opens this folder, whatever row is under it now.
    Descended(PathBuf),
    /// The click closed the picker (it opened a file or an empty folder).
    /// The second press of a double-click must not reach the view below.
    Closed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Overlay {
    None,
    FolderPicker,
    FileFinder,
    Command,
    ThemePicker,
    /// Settings → Text font or Chinese font.
    FontPicker(crate::fonts::FontSlot),
    ImageZoom,
    Shortcuts,
    /// Go to Heading (⌘⇧O).
    Headings,
    /// Follow Link (`f`).
    Links,
}

#[derive(Debug, Clone)]
pub enum ThemeEntry {
    Preset(ThemePreset),
    /// (slug, display name, palette)
    Custom(String, String, theme::Palette),
}

impl ThemeEntry {
    pub fn label(&self) -> &str {
        match self {
            ThemeEntry::Preset(p) => p.label(),
            ThemeEntry::Custom(_, n, _) => n,
        }
    }
    pub fn id(&self) -> theme::ThemeId {
        match self {
            ThemeEntry::Preset(p) => theme::ThemeId::Preset(*p),
            ThemeEntry::Custom(s, _, _) => theme::ThemeId::Custom(s.clone()),
        }
    }
    pub fn message(&self) -> Message {
        match self {
            ThemeEntry::Preset(p) => Message::SetTheme(*p),
            ThemeEntry::Custom(s, _, _) => Message::SetCustomTheme(s.clone()),
        }
    }
    pub fn palette(&self) -> theme::Palette {
        match self {
            ThemeEntry::Preset(p) => theme::palette_for(*p),
            ThemeEntry::Custom(_, _, pal) => *pal,
        }
    }
    pub fn matches_current(&self, current: &theme::ThemeId) -> bool {
        match (self, current) {
            (ThemeEntry::Preset(p), theme::ThemeId::Preset(c)) => p == c,
            (ThemeEntry::Custom(s, _, _), theme::ThemeId::Custom(c)) => s == c,
            _ => false,
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct PendingNav {
    pub line: Option<u32>,
    pub section: Option<String>,
    /// Link `#fragment` anchor, resolved by GitHub-style slug once the target
    /// file has loaded. Distinct from `section` (exact-title IPC matching).
    pub fragment: Option<String>,
}

#[derive(Debug, Clone)]
pub(super) struct PendingIpcFileOpen {
    pub(super) path: PathBuf,
    pub(super) nav: Option<PendingNav>,
}

/// A window close that waits for the user to save or drop unsaved edits.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct CloseConfirm {
    /// The window to close; `None` for a quit (⌘Q), which closes the latest.
    pub(super) window: Option<iced::window::Id>,
}

/// A close confirmed with Save: it goes ahead once the write of `text`
/// succeeds.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct CloseAfterSave {
    pub(super) window: Option<iced::window::Id>,
    pub(super) text: String,
}

/// A file tree row whose name is being edited in place.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct TreeRename {
    /// The file or folder being renamed.
    pub(super) path: PathBuf,
    /// The name typed so far.
    pub(super) value: String,
}

/// What a right press in the reader found in the reader's text (MDV-048
/// P6): the link under the pointer and the selected text.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ReaderHit {
    /// The link under the pointer, as written in the document.
    pub link: Option<String>,
    /// The text the reader has selected, wherever the selection is.
    pub selection: Option<String>,
    /// The pointer is inside that selection.
    pub in_selection: bool,
}

/// A reader element with its own context menu items. The element reports
/// itself on a right press, before the reader reports its [`ReaderHit`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ReaderTarget {
    /// A document heading: Copy Link to Heading.
    Heading(crate::ast::BlockId),
    /// A code block: Copy Code.
    Code(String),
    /// An image: `key` is what the viewer opens (the resolved path or the
    /// URL); `link` is the link the image is wrapped in.
    Image { key: String, link: Option<String> },
    /// A Mermaid or DOT diagram, by its source hash: Copy Source.
    Diagram(u64),
    /// A display math block: Copy Source.
    Math(String),
}

/// Tells real pointer motion over a list from the row hovers that scrolling
/// under a still pointer causes, so hover moves the keyboard selection only
/// when the pointer moves.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub(super) struct ListPointer {
    /// Latest pointer position over the list surface.
    last: Option<iced::Point>,
    /// The position a row hover or a keyboard move last consumed.
    consumed: Option<iced::Point>,
}

impl ListPointer {
    /// Record the pointer over the list surface. The first report after the
    /// list appears is a baseline, not motion: the pointer may rest where the
    /// list opened.
    pub(super) fn moved(&mut self, at: iced::Point) {
        if self.last.is_none() {
            self.consumed = Some(at);
        }
        self.last = Some(at);
    }

    /// Whether the pointer moved since the last hover or keyboard move.
    pub(super) fn take_motion(&mut self) -> bool {
        let moved = self.last != self.consumed;
        self.consumed = self.last;
        moved
    }

    /// The keyboard moved the selection; motion so far is spent.
    pub(super) fn settle(&mut self) {
        self.consumed = self.last;
    }
}

/// A tab switch whose file read is in flight: only this generation may
/// restore the tab's reading context.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct PendingTabRestore {
    pub(super) generation: u64,
    pub(super) index: usize,
    pub(super) tab: crate::tabs::Tab,
    /// Where to go in the file instead of the tab's own position.
    pub(super) nav: Option<PendingNav>,
}

/// A drag of the line between the tab list and the file tree.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct TabSplitDrag {
    /// The list's shown height when the drag began.
    pub start: f32,
    /// The pointer's window y at the press (or, unknown, at the first
    /// move); heights follow its distance.
    pub anchor: Option<f32>,
}

/// A left press on a tab row: a release over the same row shows the tab,
/// and the pointer entering another row first drags it there.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct TabPress {
    /// Where the pressed tab is now; it follows the drag.
    pub index: usize,
    /// The tab moved during this press, so the release shows nothing.
    pub moved: bool,
}

/// A tab from another workspace, waiting for that workspace to open.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct PendingTabSwitch {
    pub(super) index: usize,
    pub(super) path: PathBuf,
    /// As in [`PendingTabRestore`].
    pub(super) nav: Option<PendingNav>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct PendingWatcherReload {
    pub(super) generation: u64,
    pub(super) path: PathBuf,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PendingRefreshFile {
    pub(super) id: u64,
    pub(super) path: PathBuf,
    pub(super) generation: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PendingRefreshWorkspace {
    pub(super) id: u64,
    pub(super) path: PathBuf,
    pub(super) show_hidden: bool,
}

#[derive(Debug, Clone)]
pub(super) struct RefreshTracker {
    pub(super) id: u64,
    pub(super) has_workspace: bool,
    pub(super) has_file: bool,
    pub(super) file_skip_reason: Option<FileRefreshSkipReason>,
    pub(super) file_done: bool,
    pub(super) workspace_done: bool,
    pub(super) file_error: Option<String>,
    pub(super) workspace_error: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum FileRefreshSkipReason {
    UnsavedEdits,
    DocumentChanged,
}

#[derive(Debug, Clone)]
pub struct Toast {
    pub id: u64,
    pub text: String,
    pub action: Option<ToastAction>,
    /// A failure report: it stays as long as an action toast and can be
    /// closed.
    pub error: bool,
}

#[derive(Debug, Clone)]
pub struct ToastAction {
    pub label: String,
    pub message: Message,
}

/// File-finder results for one query over one workspace file list. `App`
/// keeps the latest so view and key handling reuse it instead of rescoring
/// every workspace file on each frame.
#[derive(Debug, Clone)]
pub(super) struct FileFinderMemo {
    pub(super) query: String,
    pub(super) root: Option<PathBuf>,
    pub(super) files_rev: u64,
    pub(super) files_len: usize,
    pub(super) reading_rev: u64,
    pub(super) results: Vec<(PathBuf, String, i32)>,
}

/// How `view` wraps the hover toolbar's band (`App::toolbar_band_slot`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ToolbarBandSlot {
    pub find_bar: bool,
    pub sidebar: bool,
    pub glass_corner: bool,
}

/// The reader's scrollable as laid out: its size, its content's size, and
/// how far it is scrolled.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ReaderLayout {
    pub(super) view: iced::Size,
    pub(super) content: iced::Size,
    pub(super) offset: f32,
}

impl ReaderLayout {
    /// `viewport` describes this layout, so the scrollable, having reported
    /// it once, will not report it again.
    pub(super) fn matches(&self, viewport: &iced::widget::scrollable::Viewport) -> bool {
        let near = |a: f32, b: f32| (a - b).abs() < 1.0;
        near(self.view.height, viewport.bounds().height)
            && near(self.view.width, viewport.bounds().width)
            && near(self.content.height, viewport.content_bounds().height)
            && near(self.offset, viewport.absolute_offset().y)
    }
}

/// The most stops Back keeps; the oldest drop off first.
pub(super) const HISTORY_LIMIT: usize = 100;

/// One stop in navigation history: a file, where its reader was scrolled
/// to, and the reading surface it showed.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct HistoryEntry {
    pub(super) path: PathBuf,
    /// Where the reader was, as a tab keeps it.
    pub(super) position: crate::reading_log::Position,
    /// `Rendered` or `Mindmap`; the source view maps to `Rendered`.
    pub(super) mode: ViewMode,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HistoryDir {
    Back,
    Forward,
}

/// Back and Forward stacks, like a browser's. A new navigation clears
/// Forward; a workspace change clears both.
#[derive(Debug, Default)]
pub(super) struct NavHistory {
    pub(super) back: Vec<HistoryEntry>,
    pub(super) forward: Vec<HistoryEntry>,
    /// A Back or Forward whose file is still loading. The stacks move only
    /// when that load lands, so a newer open that supersedes it records as
    /// an ordinary navigation.
    pub(super) pending: Option<(HistoryDir, PathBuf)>,
    /// The reader position a Back or Forward is scrolling the open file
    /// to, until the reader reports a viewport of its own. A stop left
    /// before then keeps this position, not the top.
    pub(super) arriving: Option<crate::reading_log::Position>,
}

impl NavHistory {
    pub(super) fn stack(&self, dir: HistoryDir) -> &Vec<HistoryEntry> {
        match dir {
            HistoryDir::Back => &self.back,
            HistoryDir::Forward => &self.forward,
        }
    }

    /// The stack `dir` takes from and the one it gives the current stop to.
    pub(super) fn stacks_mut(
        &mut self,
        dir: HistoryDir,
    ) -> (&mut Vec<HistoryEntry>, &mut Vec<HistoryEntry>) {
        match dir {
            HistoryDir::Back => (&mut self.back, &mut self.forward),
            HistoryDir::Forward => (&mut self.forward, &mut self.back),
        }
    }

    pub(super) fn push(stack: &mut Vec<HistoryEntry>, entry: HistoryEntry) {
        stack.push(entry);
        if stack.len() > HISTORY_LIMIT {
            stack.remove(0);
        }
    }
}

/// The link under the pointer, and the destination its pill shows.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct HoveredLink {
    /// The link as written; a leave for another link leaves this one shown.
    pub(super) url: String,
    pub(super) label: String,
    /// The widget that reported the hover; only its leave hides the pill.
    pub(super) source: u64,
    /// The reader's scroll position at the hover.
    pub(super) at_offset: f32,
}

/// What the reader shows under the pointer. When it changes (another
/// file, another view, a modal, a page over the reader), a link's pill no
/// longer matches what is under the pointer. A scroll is not a change:
/// the link widgets report leaving when content moves off the pointer.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct LinkPage {
    pub(super) file: Option<PathBuf>,
    pub(super) view_mode: ViewMode,
    pub(super) full_mindmap: bool,
    pub(super) overlay: Overlay,
    /// Settings, vault search and the error card replace the reader.
    pub(super) settings_open: bool,
    pub(super) vault_open: bool,
    pub(super) error: bool,
}

/// The reader scrollbar's visibility: it fades in when the reader scrolls
/// or the pointer reaches its strip, stays while scrolling continues or
/// the pointer rests there, and fades out after [`SCROLLER_FADE_MS`]. Ticks
/// run only while it fades or waits to fade; a hidden or hovered bar needs
/// none, so an idle reader does not redraw.
#[derive(Debug, Clone, Copy, Default)]
pub struct ScrollerFade {
    /// When the current fade-in started (moved back while a fade-out
    /// reverses, so the alpha continues from where it was).
    shown_at: Option<std::time::Instant>,
    /// The last scroll, or when the pointer left the strip.
    active_at: Option<std::time::Instant>,
    pub hovered: bool,
}

/// How long the reader scrollbar takes to fade in or out.
pub const SCROLLER_FADE: std::time::Duration = std::time::Duration::from_millis(150);
/// The tick while the scrollbar fades: one frame.
pub const SCROLLER_FRAME: std::time::Duration = std::time::Duration::from_millis(16);
/// The tick while the scrollbar waits to fade out.
pub const SCROLLER_HOLD_TICK: std::time::Duration = std::time::Duration::from_millis(150);

impl ScrollerFade {
    fn hold() -> std::time::Duration {
        std::time::Duration::from_millis(SCROLLER_FADE_MS)
    }

    /// How far the fade-in has come at `now`, 0 to 1.
    fn faded_in(&self, now: std::time::Instant) -> f32 {
        self.shown_at.map_or(0.0, |shown| {
            (now.saturating_duration_since(shown).as_secs_f32() / SCROLLER_FADE.as_secs_f32())
                .min(1.0)
        })
    }

    /// How much of the fade-out is left at `now`, 1 to 0.
    fn fade_out_left(&self, now: std::time::Instant) -> f32 {
        if self.hovered {
            return 1.0;
        }
        self.active_at.map_or(0.0, |active| {
            let past = now
                .saturating_duration_since(active)
                .saturating_sub(Self::hold());
            (1.0 - past.as_secs_f32() / SCROLLER_FADE.as_secs_f32()).max(0.0)
        })
    }

    /// The scrollbar's opacity at `now`, 0 to 1.
    pub fn alpha(&self, now: std::time::Instant) -> f32 {
        self.faded_in(now).min(self.fade_out_left(now))
    }

    /// The reader scrolled at `now`.
    pub fn poke(&mut self, now: std::time::Instant) {
        // Start the fade-in where the alpha is, so a fade-out that the
        // reader interrupts turns around instead of jumping.
        let alpha = self.alpha(now);
        self.shown_at = Some(now.checked_sub(SCROLLER_FADE.mul_f32(alpha)).unwrap_or(now));
        self.active_at = Some(now);
    }

    /// The pointer entered or left the scrollbar's strip.
    pub fn set_hovered(&mut self, hovered: bool, now: std::time::Instant) {
        if hovered == self.hovered {
            return;
        }
        // Entering shows the bar; leaving starts the wait before it fades.
        self.poke(now);
        self.hovered = hovered;
    }

    /// A tick at `now`: forgets a bar that has faded out.
    pub fn tick(&mut self, now: std::time::Instant) {
        if self.shown_at.is_some() && self.alpha(now) == 0.0 && !self.hovered {
            self.shown_at = None;
            self.active_at = None;
        }
    }

    /// How often to tick at `now`, or `None` when nothing changes.
    pub fn next_tick(&self, now: std::time::Instant) -> Option<std::time::Duration> {
        self.shown_at?;
        if self.faded_in(now) < 1.0 {
            return Some(SCROLLER_FRAME);
        }
        if self.hovered {
            return None;
        }
        let since = self.active_at.map_or(std::time::Duration::MAX, |active| {
            now.saturating_duration_since(active)
        });
        if since < Self::hold() {
            Some(SCROLLER_HOLD_TICK)
        } else {
            // Fading out, or faded out and waiting for the tick that
            // forgets it.
            Some(SCROLLER_FRAME)
        }
    }
}
