//! The surface's state: rows, their measured heights, the scroll offset, the
//! caret and the selection.
//!
//! [`View`] is shared between the owner and the [`super::Surface`] widget
//! (the widget borrows it, like the prototype's `RichDoc`). The widget turns
//! events into [`Action`]s; the owner passes each one to [`View::apply`].
//! Actions that only move the caret, select or scroll are done there;
//! actions that change the document come back as a [`Request`] for the
//! owner to turn into a transaction, after which the owner calls
//! [`View::splice`] and [`View::set_caret`].

use super::rows::{BlockKind, Lead, Level, RowContent, RowKey, RowSpec, TextRole};
use super::text_layout::{self, Shaped, SurfaceStyle};
use iced::advanced::graphics::text::cosmic_text as ct;
use iced::advanced::graphics::text::font_system;
use iced::{Padding, Point, Rectangle, Size, Vector};
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::ops::Range;
use std::sync::Arc;

/// Gutter drag handle dimensions and horizontal gap to the reading column.
pub(crate) const HANDLE_W: f32 = 16.0;
pub(crate) const HANDLE_H: f32 = 20.0;
pub(crate) const HANDLE_GAP: f32 = 4.0;
/// Heading fold chevron hit square matching `crate::render::FOLD_CHEVRON_HIT`.
pub(crate) const FOLD_CHEVRON_HIT: f32 = 24.0;
/// Collapsible code block header height and gap below the header divider.
pub(crate) const CODE_HEADER_H: f32 = 34.0;
pub(crate) const CODE_HEADER_BODY_GAP: f32 = 10.0;
/// A table's add-column bar: its width and its gap to the table's right edge.
pub(crate) const TABLE_ADD_W: f32 = 16.0;
pub(crate) const TABLE_ADD_GAP: f32 = 6.0;
/// A table's add-row bar: a thin strip below the table shown while editing.
pub(crate) const TABLE_ADD_ROW_H: f32 = 14.0;
pub(crate) const TABLE_ADD_ROW_GAP: f32 = 3.0;
/// A table column grip: a pill straddling the top edge of the header cell.
pub(crate) const TABLE_COL_GRIP: Size = Size::new(26.0, 10.0);
/// Space kept between the caret and the side of a table that scrolls
/// sideways: a cell's padding.
const TABLE_REVEAL: f32 = 16.0;
/// The sideways scroll bar of a wide table, inside its bottom edge: its
/// thickness, its margin and the height of the strip that takes a press.
pub(crate) const TABLE_BAR_W: f32 = 6.0;
const TABLE_BAR_MARGIN: f32 = 2.0;
const TABLE_BAR_HIT: f32 = 10.0;

/// What part of a collapsible code block header the pointer is on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum CodeHit {
    Toggle(RowKey),
    Copy(RowKey),
    Lang(RowKey),
}

/// A row or column grip of a table (Min, 2026-12-05): a click opens that
/// row's or column's menu. The header row has none: a table needs it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum TableGrip {
    Row(usize),
    Col(usize),
}

/// Rows this far outside the viewport (in viewports) are still shaped and
/// get their embedded child widget.
const BAND_MARGIN: f32 = 1.0;
/// Lines one wheel notch scrolls.
pub(crate) const WHEEL_LINE: f32 = 48.0;
/// Space the caret keeps from the viewport edges when it is revealed.
const REVEAL_MARGIN: f32 = 8.0;
/// Caret width.
const CARET_W: f32 = 1.5;

/// A position in a text row.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct TextPos {
    pub key: RowKey,
    pub byte: usize,
}

/// What an edit applies to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Target {
    Caret(TextPos),
    /// `start` is before `end` in document order.
    Range {
        start: TextPos,
        end: TextPos,
    },
    /// An embedded row selected as a whole.
    Block(RowKey),
}

/// Inline marks the owner toggles over a target.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mark {
    Bold,
    Italic,
    Code,
    Strike,
}

/// Drop target geometry computed from widget-local cursor coordinates.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DropSlot {
    pub before: Option<RowKey>,
    pub line_x: f32,
    pub line_y: f32,
    pub depth: Option<usize>,
}

fn same_level_kind(a: &Level, b: &Level) -> bool {
    matches!(
        (a, b),
        (Level::Quote, Level::Quote)
            | (Level::Callout { .. }, Level::Callout { .. })
            | (Level::Item { .. }, Level::Item { .. })
    )
}

/// An edit the owner turns into a transaction.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Edit {
    Insert(String),
    Enter,
    /// `⌘Enter`: toggle task checkbox on a task item, or exit a code block / table.
    CmdEnter,
    Backspace,
    Delete,
    /// `⌥⌫` (or `Ctrl+Backspace` off macOS): delete to previous word boundary.
    DeleteWordBack,
    /// `⌥⌦` (or `Ctrl+Delete` off macOS): delete to next word boundary.
    DeleteWordForward,
    /// `⌘⌫`: delete to start of visual line.
    DeleteLineBack,
    /// `⌘⌦` / `Ctrl+K`: delete to end of visual line.
    DeleteLineForward,
    ToggleMark(Mark),
    Undo,
    Redo,
    /// The widget already wrote the plain text to the clipboard.
    Cut,
    Paste(String),
    /// Tab: one list level deeper.
    Indent,
    /// Shift-Tab: one list level up.
    Outdent,
    /// Shift+Enter: a line break inside the paragraph.
    LineBreak,
    /// Set the link of the target to a URL, or remove it (`None`). On a
    /// caret target the owner inserts the URL as linked text.
    SetLink(Option<String>),
    /// `⌥↑`: move the current unit up past its previous sibling.
    MoveUnitUp,
    /// `⌥↓`: move the current unit down past its next sibling.
    MoveUnitDown,
    /// Convert the current block / selection to another block kind.
    Convert(BlockKind),
    /// Insert / replace an empty slash row with a block of this kind.
    InsertBlock(BlockKind),
    /// Duplicate the current unit.
    DuplicateUnit,
    /// Delete the current unit.
    DeleteUnit,
    /// Move `source` before `before` (or to the end when `None`), targeting
    /// `depth` container levels when specified by cursor-x drag placement.
    MoveUnitTo {
        source: RowKey,
        before: Option<RowKey>,
        depth: Option<usize>,
    },
}

/// What [`View::apply`] asks the owner to do.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Request {
    Edit {
        edit: Edit,
        target: Target,
    },
    OpenLink(Arc<str>),
    ToggleTask(RowKey),
    /// ⌘K: the owner asks for a URL and answers with
    /// [`Edit::SetLink`] on `target`. `url` is the link already there.
    EditLink {
        target: Target,
        url: Option<Arc<str>>,
    },
    /// ⌘C: the widget wrote plain text; owner stores internal fragment copy.
    Copy(Target),
    /// Left mouse button released after text click/drag in editing state.
    Release,
    /// Right mouse button pressed in editing state at optional row under pointer.
    RightPress(Option<RowKey>),
    /// Gutter drag handle clicked without dragging.
    OpenBlockMenu(RowKey),
    /// Heading fold chevron clicked.
    ToggleFold(RowKey),
    /// Copy button in a code block header clicked.
    CopyCode(RowKey),
    /// Language badge in an expanded code block header clicked.
    OpenCodeLang(RowKey),
    /// The caret leaves the document's text past the embedded rows at its
    /// end (`after`) or its start: it needs a row there. The key is the
    /// last or the first row.
    NewRow {
        key: RowKey,
        after: bool,
    },
}

/// Caret motions.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Motion {
    Left,
    Right,
    Up,
    Down,
    WordLeft,
    WordRight,
    LineStart,
    LineEnd,
    DocStart,
    DocEnd,
    PageUp,
    PageDown,
}

/// What the widget reports. Points are in widget coordinates.
#[derive(Clone, Debug, PartialEq)]
pub enum Action {
    /// A press of the left button; `clicks` is 1, 2 or 3. `command` is
    /// true with ⌘ held (⌘-click opens a link while editing). `shift`
    /// extends the current selection on single-click while editing.
    Press {
        at: Point,
        clicks: u8,
        command: bool,
        shift: bool,
    },
    Drag(Point),
    Scroll(f32),
    /// Scroll so the top of the viewport is at `y` (the scroll bar).
    ScrollTo(f32),
    /// Scrolls the wide table of row `key` sideways by `dx`.
    ScrollTable {
        key: RowKey,
        dx: f32,
    },
    Move {
        motion: Motion,
        select: bool,
    },
    SelectAll,
    /// Esc: leave the editing state.
    Escape,
    Edit(Edit),
    /// ⌘K: ask the owner to edit the link at the caret or selection.
    EditLink,
    /// ⌘C: plain text already copied to clipboard; notify owner for internal fragment.
    Copy,
    /// ⌘V with no text on the clipboard: the owner looks for an image.
    PasteImage,
    /// Left mouse button released after text press/drag.
    Release,
    /// Right mouse button pressed over the editing surface.
    RightPress {
        at: Point,
    },
    /// Drag handle clicked (< 4 px movement).
    OpenBlockMenu {
        key: RowKey,
        at: Point,
    },
    /// Drag handle dropped at slot `before` (or end when `None`), with optional
    /// cursor-x container `depth` when dropping across a container boundary.
    DropUnit {
        source: RowKey,
        before: Option<RowKey>,
        depth: Option<usize>,
    },
    /// Heading fold chevron clicked.
    ToggleFold(RowKey),
    /// Collapsible code block header clicked.
    ToggleCode(RowKey),
    /// Copy button in a code block header clicked.
    CopyCode(RowKey),
    /// Language badge in an expanded code block header clicked.
    OpenCodeLang(RowKey),
    /// The mark of this change clicked: the owner shows what was there
    /// before. The view does nothing.
    Change(usize),
    /// A table's add-column bar clicked: a column after the last. The owner
    /// edits the table; the view does nothing.
    TableAddColumn(RowKey),
    /// A table's add-row bar clicked: a row after the last. The owner edits
    /// the table; the view does nothing.
    TableAddRow(RowKey),
    /// The right-click menu asked for from the keyboard: the owner opens
    /// it at the caret.
    KeyMenu,
    /// ⇧-click on a table row grip: the owner extends the row selection to
    /// row `row`.
    TableRowGripShift {
        key: RowKey,
        row: usize,
    },
    /// A table's row or column grip clicked: the owner opens its menu.
    TableGrip {
        key: RowKey,
        grip: TableGrip,
    },
    /// A table row's grip dragged: row `from` goes before row `before`.
    TableMoveRow {
        key: RowKey,
        from: usize,
        before: usize,
    },
    /// A table column's grip dragged: column `from` goes before column `before`.
    TableMoveCol {
        key: RowKey,
        from: usize,
        before: usize,
    },
    /// Pointer entered or left a link on a text row, with the pointer's
    /// window position so the owner can place the hover preview card beside it.
    HoverLink(Option<(Arc<str>, Point)>),
}

impl Action {
    pub fn wheel(lines: f32) -> Self {
        Action::Scroll(-lines * WHEEL_LINE)
    }
}

/// A caret position by row index.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct Pos {
    pub row: usize,
    pub byte: usize,
}

pub(crate) struct Row {
    pub spec: RowSpec,
    pub shaped: Option<Shaped>,
    /// The last shaping of a code row whose text changed: the next shaping
    /// keeps its unchanged lines.
    pub stale: Option<Shaped>,
    /// Content height (shaped, measured, or estimated).
    pub height: f32,
    /// The height came from shaping or from the child widget's layout.
    pub measured: bool,
    /// Space above the row's content.
    pub gap: f32,
    /// Top of the row's content in document coordinates.
    pub top: f32,
    /// How far a table wider than the column is scrolled sideways.
    pub hscroll: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Granularity {
    Char,
    Word,
    Row,
}

pub(crate) struct Inner {
    pub rows: Vec<Row>,
    index: HashMap<RowKey, usize>,
    pub style: SurfaceStyle,
    pub max_width: f32,
    pub padding: Padding,
    /// Widget size.
    pub size: Size,
    /// Left edge and width of the reading column, in widget coordinates.
    pub column_x: f32,
    pub column_w: f32,
    /// Top-left corner of the surface in window coordinates (updated by `Surface::update`).
    pub surface_origin: Point,
    pub scroll: f32,
    pub total: f32,
    pub caret: Option<Pos>,
    /// Which side of a soft-wrap boundary the caret is drawn on: `Before`
    /// sticks to the character before it (the end of the upper line),
    /// `After` to the one after it (the start of the lower line).
    pub caret_aff: ct::Affinity,
    /// At an inline code edge: the caret is inside the code (drawn at the
    /// box's inner edge) or outside it (in the gap). The document decides
    /// which; the app sets it from `Document::caret_in_code`.
    pub caret_inside: bool,
    /// The side the last hit or motion landed on, taken by the next
    /// `set_caret_aff`.
    next_inside: bool,
    pub anchor: Option<Pos>,
    /// An embedded row selected as a whole.
    pub block: Option<usize>,
    /// Sticky column for Up/Down, in widget coordinates (rows have
    /// different indents).
    want_x: Option<f32>,
    granularity: Granularity,
    /// The word or row a double or triple click selected; a drag extends
    /// from it and can shrink back to it.
    origin: Option<(Pos, Pos)>,
    /// Search highlights per row: byte range, is the current match.
    highlights: HashMap<RowKey, Vec<(Range<usize>, bool)>>,
    /// What changed since the document was last read.
    pub(super) changes: super::changes::Changes,
    /// Visible heading rows currently folded (to paint their chevron in rest state).
    pub folded_rows: HashSet<RowKey>,
    /// When true, code blocks draw a header bar and start collapsed by default.
    pub code_collapsible: bool,
    /// Code rows currently expanded.
    pub expanded_code: HashSet<RowKey>,
    /// Fence language string per code row key.
    pub code_langs: HashMap<RowKey, String>,
    /// Code row whose copy button just succeeded and shows a check.
    pub copied_code: Option<RowKey>,
    /// Bumped whenever the caret or the selection changes; the widget
    /// restarts the caret blink on a change.
    pub epoch: u64,
    /// The spot that stays put while rows are laid out around it.
    hold: Option<Hold>,
}

fn estimate(spec: &RowSpec, width: f32, style: &SurfaceStyle) -> f32 {
    match &spec.content {
        RowContent::Text {
            role: TextRole::Code,
            text,
            ..
        } => {
            let m = text_layout::metrics(TextRole::Code, text, &style.typ);
            text.split('\n').count() as f32 * m.line_height
        }
        RowContent::Text {
            role: TextRole::Table { cols },
            text,
            ..
        } => {
            let cells = text
                .bytes()
                .filter(|&b| b == super::rows::TABLE_SEP)
                .count()
                + 1;
            cells.div_ceil((*cols).max(1) as usize) as f32 * 44.0
        }
        RowContent::Text { role, text, .. } => {
            let m = text_layout::metrics(*role, text, &style.typ);
            let per_line = (width.max(200.0) / (m.font_size * 0.5)).max(1.0);
            let lines = (text.chars().count() as f32 / per_line).ceil().max(1.0);
            lines * m.line_height
        }
        RowContent::Embed { plain } => plain.lines().count().max(1) as f32 * 20.0 + 20.0,
    }
}

/// A spot kept in place in the viewport ([`View::hold`]).
#[derive(Clone, Copy, Debug)]
struct Hold {
    key: RowKey,
    spot: HeldSpot,
    landing: HeldAt,
    /// The view is still on its way there ([`View::slide_to`]): layout
    /// leaves the scroll alone until it lands.
    sliding: bool,
}

/// What of a row is held.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum HeldSpot {
    /// The row itself, with the space over it.
    Start,
    /// This share of its height. A negative one is in the space over it.
    Part(f32),
    /// The line that holds this byte of its text.
    Byte(usize),
}

/// Where in the viewport it is held.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum HeldAt {
    Top,
    Center,
    /// This far below the viewport's top.
    Y(f32),
}

/// How far down the viewport a centered spot sits: a little above the
/// middle, where the eye rests.
const CENTER_AT: f32 = 0.38;
/// Space kept above a line that lands at the top from inside a row.
const LINE_MARGIN: f32 = 8.0;

impl Inner {
    fn new(rows: Vec<RowSpec>, style: SurfaceStyle) -> Self {
        let mut inner = Self {
            rows: Vec::new(),
            index: HashMap::new(),
            style,
            max_width: crate::theme::READING_MAX_PX,
            padding: Padding::ZERO,
            size: Size::ZERO,
            column_x: 0.0,
            column_w: 0.0,
            surface_origin: Point::ORIGIN,
            scroll: 0.0,
            total: 0.0,
            caret: None,
            caret_aff: ct::Affinity::Before,
            caret_inside: false,
            next_inside: false,
            anchor: None,
            block: None,
            want_x: None,
            granularity: Granularity::Char,
            origin: None,
            highlights: HashMap::new(),
            changes: Default::default(),
            folded_rows: HashSet::new(),
            code_collapsible: false,
            expanded_code: HashSet::new(),
            code_langs: HashMap::new(),
            copied_code: None,
            epoch: 0,
            hold: None,
        };
        inner.rows = rows.into_iter().map(Self::row).collect();
        inner.reindex();
        inner
    }

    fn row(spec: RowSpec) -> Row {
        Row {
            spec,
            shaped: None,
            stale: None,
            height: 0.0,
            measured: false,
            gap: 0.0,
            top: 0.0,
            hscroll: 0.0,
        }
    }

    fn reindex(&mut self) {
        self.index.clear();
        for (i, r) in self.rows.iter().enumerate() {
            self.index.insert(r.spec.key, i);
        }
    }

    pub fn find(&self, key: RowKey) -> Option<usize> {
        self.index.get(&key).copied()
    }

    pub fn is_code_collapsed(&self, i: usize) -> bool {
        self.code_collapsible
            && self
                .rows
                .get(i)
                .is_some_and(|r| r.spec.is_code() && !self.expanded_code.contains(&r.spec.key))
    }

    pub fn code_pad_top(&self, i: usize) -> f32 {
        if !self.rows[i].spec.is_code() {
            return 0.0;
        }
        if self.is_code_collapsed(i) {
            0.0
        } else if self.code_collapsible {
            CODE_HEADER_H + CODE_HEADER_BODY_GAP
        } else {
            text_layout::CODE_PAD_Y
        }
    }

    pub fn code_pad_bottom(&self, i: usize) -> f32 {
        if !self.rows[i].spec.is_code() || self.is_code_collapsed(i) {
            0.0
        } else {
            text_layout::CODE_PAD_Y
        }
    }

    /// Horizontal step added by `rows[i].spec.levels[depth]`.
    pub fn level_indent(&self, i: usize, depth: usize) -> f32 {
        match self.rows[i].spec.levels.get(depth) {
            Some(Level::Quote) => text_layout::QUOTE_INDENT,
            Some(Level::Callout { .. }) => text_layout::CALLOUT_PAD_X,
            Some(Level::Item { digits, .. }) => {
                text_layout::item_indent(*digits, self.style.typ.body_size)
            }
            None => 0.0,
        }
    }

    pub fn row_indent(&self, i: usize) -> f32 {
        (0..self.rows[i].spec.levels.len())
            .map(|d| self.level_indent(i, d))
            .sum()
    }

    /// Content width of row `i`.
    pub fn row_width(&self, i: usize) -> f32 {
        let levels = &self.rows[i].spec.levels;
        let code = if self.rows[i].spec.is_code() {
            text_layout::CODE_PAD_X + text_layout::CODE_PAD_RIGHT
        } else {
            0.0
        };
        let title = text_layout::title_indent(&self.rows[i].spec, &self.style.typ);
        let taken = self.row_indent(i) + text_layout::inset_right(levels) + title + code;
        (self.column_w - taken).max(40.0)
    }

    /// Where the marker of level `depth` of row `i` goes, from the row's text.
    pub fn marker_column(&self, i: usize, depth: usize) -> Range<f32> {
        let start: f32 = (0..depth).map(|d| self.level_indent(i, d)).sum();
        let start = self.column_x + start - self.row_x(i);
        start..start + self.level_indent(i, depth)
    }

    /// Left edge of row `i`'s text (inside the box of a code row). A table
    /// scrolled sideways starts left of its frame.
    pub fn row_x(&self, i: usize) -> f32 {
        self.frame_x(i) - self.rows[i].hscroll
    }

    /// How far table row `i` can scroll sideways: zero for a table that
    /// fits, and for any other row.
    pub fn max_hscroll(&self, i: usize) -> f32 {
        let grid = self.rows[i].shaped.as_ref().and_then(|s| s.grid.as_ref());
        let over = grid.map_or(0.0, |g| g.cols.iter().sum::<f32>() - self.row_width(i));
        // Half a pixel of slack: fitted columns may add up to a hair more.
        if over > 0.5 {
            over
        } else {
            0.0
        }
    }

    /// The part of table row `i` that shows, in widget coordinates, when the
    /// table is wider than the column.
    pub fn wide_table_rect(&self, i: usize) -> Option<Rectangle> {
        (self.max_hscroll(i) > 0.0)
            .then(|| self.table_bounds_rect(i))
            .flatten()
    }

    /// The table under widget-local point `p` that scrolls sideways.
    pub fn wide_table_at(&self, p: Point) -> Option<usize> {
        let i = self.row_at(p.y + self.scroll)?;
        self.wide_table_rect(i)
            .filter(|r| r.contains(p))
            .and(Some(i))
    }

    /// The table whose sideways scroll bar strip is under `p`.
    pub fn table_bar_at(&self, p: Point) -> Option<usize> {
        let i = self.wide_table_at(p)?;
        let r = self.table_bounds_rect(i)?;
        (p.y >= r.y + r.height - TABLE_BAR_HIT).then_some(i)
    }

    /// The thumb of table row `i`'s sideways scroll bar.
    pub fn table_thumb(&self, i: usize) -> Option<Rectangle> {
        let r = self.wide_table_rect(i)?;
        let max = self.max_hscroll(i);
        let track = r.width - 2.0 * TABLE_BAR_MARGIN;
        let len = (track * r.width / (r.width + max)).max(24.0).min(track);
        let at = (self.rows[i].hscroll / max).clamp(0.0, 1.0) * (track - len);
        Some(Rectangle::new(
            Point::new(
                r.x + TABLE_BAR_MARGIN + at,
                r.y + r.height - TABLE_BAR_W - TABLE_BAR_MARGIN,
            ),
            Size::new(len, TABLE_BAR_W),
        ))
    }

    /// The sideways offset of table row `i` whose thumb starts at `x`.
    pub fn table_thumb_scroll(&self, i: usize, x: f32) -> Option<f32> {
        let (r, thumb) = (self.wide_table_rect(i)?, self.table_thumb(i)?);
        let track = (r.width - 2.0 * TABLE_BAR_MARGIN - thumb.width).max(1.0);
        let share = (x - r.x - TABLE_BAR_MARGIN) / track;
        Some(share.clamp(0.0, 1.0) * self.max_hscroll(i))
    }

    fn set_hscroll(&mut self, i: usize, x: f32) {
        let x = x.clamp(0.0, self.max_hscroll(i));
        let by = x - self.rows[i].hscroll;
        self.rows[i].hscroll = x;
        // The column Up and Down keep moves with the table.
        if self.caret.is_some_and(|c| c.row == i) {
            self.want_x = self.want_x.map(|w| w - by);
        }
    }

    /// Scrolls table row `i` sideways so the row-local `x` shows.
    fn reveal_x(&mut self, i: usize, x: f32) {
        if self.max_hscroll(i) == 0.0 {
            return;
        }
        let (width, now) = (self.row_width(i), self.rows[i].hscroll);
        let to = if x < now + TABLE_REVEAL {
            x - TABLE_REVEAL
        } else if x > now + width - TABLE_REVEAL {
            x - width + TABLE_REVEAL
        } else {
            return;
        };
        self.set_hscroll(i, to);
    }

    /// Where row `i` starts in the column, whatever its sideways scroll.
    pub fn frame_x(&self, i: usize) -> f32 {
        let code = if self.rows[i].spec.is_code() {
            text_layout::CODE_PAD_X
        } else {
            0.0
        };
        let title = text_layout::title_indent(&self.rows[i].spec, &self.style.typ);
        self.column_x + self.row_indent(i) + title + code
    }

    /// The boxes of the callouts on screen, outer ones first, in document
    /// coordinates, with the icon that tells their colour. `first` is the
    /// first row on screen.
    pub fn callout_boxes(&self, first: usize, view: &Range<f32>) -> Vec<(Rectangle, char)> {
        let mut out = Vec::new();
        // The end of a box shows a little longer than its last row.
        let first = first.saturating_sub(1);
        let shared = |i: usize| match i.checked_sub(1).and_then(|p| self.rows.get(p)) {
            Some(prev) => self
                .rows
                .get(i)
                .map_or(0, |r| r.spec.shared_levels(&prev.spec)),
            None => 0,
        };
        for i in first..self.rows.len() {
            let row = &self.rows[i];
            if row.top - row.gap > view.end {
                break;
            }
            let runs_on = if i == first { 0 } else { shared(i) };
            let mut x = self.column_x;
            for (depth, level) in row.spec.levels.iter().enumerate() {
                let left = x;
                x += self.level_indent(i, depth);
                let Level::Callout { icon } = level else {
                    continue;
                };
                if depth < runs_on {
                    continue;
                }
                let mut start = i;
                while depth < shared(start) && self.rows[start].top > view.start {
                    start -= 1;
                }
                let mut end = i;
                while depth < shared(end + 1) && self.rows[end].top < view.end {
                    end += 1;
                }
                let (a, b) = (&self.rows[start], &self.rows[end]);
                let top_extra = if self.code_collapsible && a.spec.is_code() {
                    self.code_pad_top(start) - text_layout::CODE_PAD_Y
                } else {
                    0.0
                };
                let bottom_extra = if self.code_collapsible && b.spec.is_code() {
                    self.code_pad_bottom(end) - text_layout::CODE_PAD_Y
                } else {
                    0.0
                };
                let top = a.top - (text_layout::quote_ends(&a.spec, depth) + top_extra);
                let bottom =
                    b.top + b.height + (text_layout::quote_ends(&b.spec, depth) + bottom_extra);
                let right = text_layout::inset_right(&row.spec.levels[..depth]);
                let width = self.column_x + self.column_w - right - left;
                out.push((
                    Rectangle::new(Point::new(left, top), Size::new(width, bottom - top)),
                    *icon,
                ));
            }
        }
        out
    }

    /// The reader's code box around code row `i`, in document coordinates.
    pub fn code_box(&self, i: usize) -> Option<Rectangle> {
        let row = self.rows.get(i).filter(|r| r.spec.is_code())?;
        if self.is_code_collapsed(i) {
            return Some(Rectangle::new(
                Point::new(self.row_x(i) - text_layout::CODE_PAD_X, row.top),
                Size::new(
                    self.row_width(i) + text_layout::CODE_PAD_X + text_layout::CODE_PAD_RIGHT,
                    CODE_HEADER_H,
                ),
            ));
        }
        let top_pad = self.code_pad_top(i);
        let bottom_pad = self.code_pad_bottom(i);
        Some(Rectangle::new(
            Point::new(self.row_x(i) - text_layout::CODE_PAD_X, row.top - top_pad),
            Size::new(
                self.row_width(i) + text_layout::CODE_PAD_X + text_layout::CODE_PAD_RIGHT,
                row.height + top_pad + bottom_pad,
            ),
        ))
    }

    /// Collapsible code header rectangle for row `i`, in widget coordinates.
    pub fn code_header_rect(&self, i: usize) -> Option<Rectangle> {
        if !self.code_collapsible {
            return None;
        }
        let b = self.code_box(i)?;
        Some(Rectangle::new(
            Point::new(b.x, b.y - self.scroll),
            Size::new(b.width, CODE_HEADER_H),
        ))
    }

    pub fn code_chevron_rect(header: Rectangle) -> Rectangle {
        Rectangle::new(
            Point::new(header.x + header.width - 34.0, header.y + 4.0),
            Size::new(26.0, 26.0),
        )
    }

    pub fn code_copy_rect(header: Rectangle) -> Rectangle {
        Rectangle::new(
            Point::new(header.x + header.width - 34.0 - 32.0, header.y + 4.0),
            Size::new(28.0, 26.0),
        )
    }
    pub fn code_lang_rect(&self, i: usize, header: Rectangle) -> Option<Rectangle> {
        if self.is_code_collapsed(i) {
            return None;
        }
        let key = self.rows.get(i)?.spec.key;
        let label = crate::render::code_lang_label(self.code_langs.get(&key).map(String::as_str));
        let w = (label.chars().count() as f32 * 7.2 + 16.0).max(40.0);
        Some(Rectangle::new(
            Point::new(header.x + 38.0, header.y + 5.0),
            Size::new(w, 24.0),
        ))
    }

    /// Hit-tests collapsible code block headers in widget-local coordinates.
    pub(crate) fn code_header_hit(&self, p: Point) -> Option<CodeHit> {
        if !self.code_collapsible {
            return None;
        }
        let doc_y = p.y + self.scroll;
        let start = self
            .rows
            .partition_point(|r| r.top + r.height + CODE_HEADER_H < doc_y);
        for (i, row) in self.rows.iter().enumerate().skip(start) {
            if row.top - (CODE_HEADER_H + CODE_HEADER_BODY_GAP + 4.0) > doc_y {
                break;
            }
            let Some(h) = self.code_header_rect(i) else {
                continue;
            };
            if !h.contains(p) {
                continue;
            }
            let key = row.spec.key;
            let copy_r = Self::code_copy_rect(h);
            let copy_hit = Rectangle::new(
                Point::new(copy_r.x - 4.0, h.y),
                Size::new(copy_r.width + 6.0, h.height),
            );
            if copy_hit.contains(p) {
                return Some(CodeHit::Copy(key));
            }
            let chev_r = Self::code_chevron_rect(h);
            let chev_hit = Rectangle::new(
                Point::new(chev_r.x - 2.0, h.y),
                Size::new(chev_r.width + 8.0, h.height),
            );
            if chev_hit.contains(p) {
                return Some(CodeHit::Toggle(key));
            }
            if self.code_lang_rect(i, h).is_some_and(|r| r.contains(p)) {
                return Some(CodeHit::Lang(key));
            }
            return Some(CodeHit::Toggle(key));
        }
        None
    }

    pub fn is_heading_row(&self, i: usize) -> bool {
        matches!(
            self.rows.get(i).map(|r| &r.spec.content),
            Some(RowContent::Text {
                role: TextRole::Heading(_),
                ..
            })
        )
    }

    /// Drag handle box in widget coordinates for row `i`.
    pub fn handle_rect(&self, i: usize) -> Option<Rectangle> {
        let row = self.rows.get(i)?;
        let line_h = row
            .shaped
            .as_ref()
            .map(|s| s.line_height)
            .unwrap_or_else(|| row.height.min(HANDLE_H));
        let y = if self.code_collapsible && row.spec.is_code() {
            let b = self.code_box(i)?;
            b.y - self.scroll + (CODE_HEADER_H - HANDLE_H) * 0.5
        } else {
            row.top - self.scroll + (line_h - HANDLE_H) * 0.5
        };
        Some(Rectangle::new(
            Point::new(self.column_x - HANDLE_GAP - HANDLE_W, y),
            Size::new(HANDLE_W, HANDLE_H),
        ))
    }

    /// Heading fold chevron hit box in widget coordinates for row `i`.
    pub fn chevron_rect(&self, i: usize) -> Option<Rectangle> {
        if !self.is_heading_row(i) {
            return None;
        }
        let row = self.rows.get(i)?;
        let x = self.row_x(i) + self.row_width(i) - FOLD_CHEVRON_HIT;
        let y = row.top - self.scroll + (row.height - FOLD_CHEVRON_HIT) * 0.5;
        Some(Rectangle::new(
            Point::new(x, y),
            Size::new(FOLD_CHEVRON_HIT, FOLD_CHEVRON_HIT),
        ))
    }

    /// The add-column bar of table row `i` in widget coordinates.
    pub fn table_add_rect(&self, i: usize) -> Option<Rectangle> {
        let frame = self.table_bounds_rect(i)?;
        Some(Rectangle::new(
            Point::new(frame.x + frame.width + TABLE_ADD_GAP, frame.y),
            Size::new(TABLE_ADD_W, frame.height),
        ))
    }

    /// The add-row bar below table row `i` in widget coordinates.
    pub fn table_add_row_rect(&self, i: usize) -> Option<Rectangle> {
        let frame = self.table_bounds_rect(i)?;
        Some(Rectangle::new(
            Point::new(frame.x, frame.y + frame.height + TABLE_ADD_ROW_GAP),
            Size::new(frame.width, TABLE_ADD_ROW_H),
        ))
    }

    /// The outer frame of table row `i` in widget coordinates: all of it, or
    /// the part that shows when it is wider than the column.
    pub fn table_bounds_rect(&self, i: usize) -> Option<Rectangle> {
        let (at, grid) = self.table_frame(i)?;
        let at = Point::new(self.frame_x(i), at.y);
        let w = grid.cols.iter().sum::<f32>() - self.max_hscroll(i);
        let rules = grid.rows.len().saturating_sub(1) as f32 * text_layout::TABLE_RULE;
        let h = grid.rows.iter().sum::<f32>() + rules;
        Some(Rectangle::new(at, Size::new(w, h)))
    }

    /// The top left of table row `i`'s grid in widget coordinates (left of
    /// its frame when scrolled sideways), and the grid.
    fn table_frame(&self, i: usize) -> Option<(Point, &text_layout::TableGrid)> {
        let row = self.rows.get(i)?;
        let grid = row.shaped.as_ref()?.grid.as_ref()?;
        Some((Point::new(self.row_x(i), row.top - self.scroll), grid))
    }

    /// The grip of `grip` in table row `i`, in widget coordinates: a row's
    /// in the gutter beside it, a column's straddling the top edge of its
    /// header so it never covers header text.
    pub fn table_grip_rect(&self, i: usize, grip: TableGrip) -> Option<Rectangle> {
        let (at, grid) = self.table_frame(i)?;
        match grip {
            TableGrip::Row(r) => {
                if r == 0 || r >= grid.rows.len() {
                    return None;
                }
                let y =
                    at.y + grid.rows[..r].iter().sum::<f32>() + r as f32 * text_layout::TABLE_RULE;
                let h = grid.rows[r].min(HANDLE_H);
                Some(Rectangle::new(
                    Point::new(
                        self.frame_x(i) - HANDLE_GAP - HANDLE_W,
                        y + (grid.rows[r] - h) * 0.5,
                    ),
                    Size::new(HANDLE_W, h),
                ))
            }
            TableGrip::Col(c) => {
                let w = *grid.cols.get(c)?;
                let x = at.x + grid.cols[..c].iter().sum::<f32>();
                let grip = Rectangle::new(
                    Point::new(
                        x + (w - TABLE_COL_GRIP.width) * 0.5,
                        at.y - TABLE_COL_GRIP.height * 0.5,
                    ),
                    TABLE_COL_GRIP,
                );
                // A column scrolled out of the frame has none.
                let frame = self.table_bounds_rect(i)?;
                (grip.x >= frame.x && grip.x + grip.width <= frame.x + frame.width).then_some(grip)
            }
        }
    }

    /// The full row or column rectangle of `grip` in table row `i`, in
    /// widget coordinates, for painting the subtle hover tint.
    pub fn table_grip_tint_rect(&self, i: usize, grip: TableGrip) -> Option<Rectangle> {
        let (at, grid) = self.table_frame(i)?;
        let total_w: f32 = grid.cols.iter().sum();
        let rules = grid.rows.len().saturating_sub(1) as f32 * text_layout::TABLE_RULE;
        let total_h = grid.rows.iter().sum::<f32>() + rules;
        let rect = match grip {
            TableGrip::Row(r) => {
                let h = *grid.rows.get(r)?;
                let y =
                    at.y + grid.rows[..r].iter().sum::<f32>() + r as f32 * text_layout::TABLE_RULE;
                Rectangle::new(Point::new(at.x, y), Size::new(total_w, h))
            }
            TableGrip::Col(c) => {
                let w = *grid.cols.get(c)?;
                let x = at.x + grid.cols[..c].iter().sum::<f32>();
                Rectangle::new(Point::new(x, at.y), Size::new(w, total_h))
            }
        };
        rect.intersection(&self.table_bounds_rect(i)?)
    }

    /// The full cell rectangle holding the caret inside table row `i`,
    /// in widget coordinates.
    pub fn active_table_cell_rect(&self, i: usize) -> Option<Rectangle> {
        let caret = self.caret.filter(|c| c.row == i)?;
        let (at, grid) = self.table_frame(i)?;
        let shaped = self.rows[i].shaped.as_ref()?;
        let cell = shaped.cell_at(caret.byte)?;
        let x = at.x + grid.cols[..cell.col].iter().sum::<f32>();
        let y = at.y
            + grid.rows[..cell.row].iter().sum::<f32>()
            + cell.row as f32 * text_layout::TABLE_RULE;
        let w = *grid.cols.get(cell.col)?;
        let h = *grid.rows.get(cell.row)?;
        Some(Rectangle::new(Point::new(x, y), Size::new(w, h)))
    }

    /// The table cell beside or under widget-local point `p`: its table,
    /// row and column. Left of the table (the row grips) counts as its
    /// first column, and the thin band straddling the top edge (column grips)
    /// counts as its header row so moving onto a grip never flickers.
    pub fn table_cell_at(&self, p: Point) -> Option<(RowKey, usize, usize)> {
        let doc_y = p.y + self.scroll;
        let top_pad = TABLE_COL_GRIP.height * 0.5 + 1.0;
        let i = self
            .row_at(doc_y)
            .filter(|&i| self.table_frame(i).is_some())
            .or_else(|| {
                self.row_at(doc_y + top_pad).filter(|&i| {
                    self.table_frame(i)
                        .is_some_and(|(at, _)| p.y >= at.y - top_pad && p.y < at.y)
                })
            })?;
        let (at, grid) = self.table_frame(i)?;
        let frame = self.table_bounds_rect(i)?;
        if p.x < frame.x - HANDLE_GAP - HANDLE_W - 4.0 || p.x > frame.x + frame.width {
            return None;
        }
        // Beside a table scrolled sideways: the first column that shows.
        let px = p.x.max(frame.x);
        let mut y = at.y;
        let mut row = if p.y >= at.y - top_pad && p.y < at.y {
            Some(0)
        } else {
            None
        };
        if row.is_none() {
            for (r, h) in grid.rows.iter().enumerate() {
                if p.y >= y && p.y < y + h + text_layout::TABLE_RULE {
                    row = Some(r);
                    break;
                }
                y += h + text_layout::TABLE_RULE;
            }
        }
        let row = row?;
        let mut x = at.x;
        let mut col = 0;
        for (c, cw) in grid.cols.iter().enumerate() {
            col = c;
            if px < x + cw {
                break;
            }
            x += cw;
        }
        Some((self.rows[i].spec.key, row, col))
    }

    /// Where a dragged row of table `key` lands for widget-local y `y`: the
    /// row it goes before (1 to the row count; the header stays first) and
    /// the y of the line that shows it, in widget coordinates.
    pub fn table_row_slot(&self, key: RowKey, y: f32) -> Option<(usize, f32)> {
        let (at, grid) = self.table_frame(self.find(key)?)?;
        let n = grid.rows.len();
        let mut top = at.y;
        let mut best = None;
        for (r, h) in grid.rows.iter().enumerate() {
            if r >= 1 {
                let d = (y - top).abs();
                if best.is_none_or(|(_, _, bd)| d < bd) {
                    best = Some((r, top, d));
                }
            }
            top += h + text_layout::TABLE_RULE;
        }
        let end = top - text_layout::TABLE_RULE;
        if best.is_none_or(|(_, _, bd)| (y - end).abs() < bd) {
            return Some((n, end));
        }
        best.map(|(r, y, _)| (r, y))
    }

    /// Where a dragged column of table `key` lands for widget-local x `x`:
    /// the column it goes before (`0..=cols`) and the x of the vertical drop
    /// line that shows it, in widget coordinates.
    pub fn table_col_slot(&self, key: RowKey, x: f32) -> Option<(usize, f32)> {
        let i = self.find(key)?;
        let (at, grid) = self.table_frame(i)?;
        let frame = self.table_bounds_rect(i)?;
        // The line stays in the part of a wide table that shows.
        let shown = |x: f32| x.clamp(frame.x, frame.x + frame.width);
        let n = grid.cols.len();
        let mut left = at.x;
        let mut best: Option<(usize, f32, f32)> = None;
        for (c, &w) in grid.cols.iter().enumerate() {
            let d = (x - left).abs();
            if best.is_none_or(|(_, _, bd)| d < bd) {
                best = Some((c, left, d));
            }
            left += w;
        }
        if best.is_none_or(|(_, _, bd)| (x - left).abs() < bd) {
            return Some((n, shown(left)));
        }
        best.map(|(c, x, _)| (c, shown(x)))
    }

    /// The table grip under widget-local point `p`.
    pub fn table_grip_at(&self, p: Point) -> Option<(RowKey, TableGrip)> {
        let (key, row, col) = self.table_cell_at(p)?;
        let i = self.find(key)?;
        [TableGrip::Row(row), TableGrip::Col(col)]
            .into_iter()
            .find(|&g| self.table_grip_rect(i, g).is_some_and(|r| r.contains(p)))
            .map(|g| (key, g))
    }

    /// The table whose add-column bar is under widget-local point `p`.
    pub fn table_add_at(&self, p: Point) -> Option<RowKey> {
        let doc_y = p.y + self.scroll;
        let start = self.rows.partition_point(|r| r.top + r.height < doc_y);
        for (i, row) in self.rows.iter().enumerate().skip(start) {
            if row.top > doc_y {
                break;
            }
            if self.table_add_rect(i).is_some_and(|r| r.contains(p)) {
                return Some(row.spec.key);
            }
        }
        None
    }

    /// The table whose bottom add-row bar is under widget-local point `p`.
    pub fn table_add_row_at(&self, p: Point) -> Option<RowKey> {
        let doc_y = p.y + self.scroll;
        let margin = TABLE_ADD_ROW_GAP + TABLE_ADD_ROW_H + 2.0;
        let start = self
            .rows
            .partition_point(|r| r.top + r.height + margin < doc_y);
        for (i, row) in self.rows.iter().enumerate().skip(start) {
            if row.top > doc_y {
                break;
            }
            if self.table_add_row_rect(i).is_some_and(|r| r.contains(p)) {
                return Some(row.spec.key);
            }
        }
        None
    }

    /// Handle under widget-local point `p`, if any.
    pub fn handle_at(&self, p: Point) -> Option<RowKey> {
        let min_x = self.column_x - HANDLE_GAP - HANDLE_W;
        if p.x < min_x || p.x > min_x + HANDLE_W {
            return None;
        }
        let doc_y = p.y + self.scroll;
        let start = self
            .rows
            .partition_point(|r| r.top + r.height + HANDLE_H < doc_y);
        for (i, row) in self.rows.iter().enumerate().skip(start) {
            if row.top - (CODE_HEADER_H + CODE_HEADER_BODY_GAP + HANDLE_H) > doc_y {
                break;
            }
            if self.handle_rect(i).is_some_and(|r| r.contains(p)) {
                return Some(row.spec.key);
            }
        }
        None
    }

    /// Heading chevron under widget-local point `p`, if any.
    pub fn chevron_at(&self, p: Point) -> Option<RowKey> {
        let doc_y = p.y + self.scroll;
        let start = self
            .rows
            .partition_point(|r| r.top + r.height + FOLD_CHEVRON_HIT < doc_y);
        for (i, row) in self.rows.iter().enumerate().skip(start) {
            if row.top - FOLD_CHEVRON_HIT > doc_y {
                break;
            }
            if self.chevron_rect(i).is_some_and(|r| r.contains(p)) {
                return Some(row.spec.key);
            }
        }
        None
    }

    /// Row hovered across gutter + reading column under widget-local point `p`.
    pub fn gutter_row_at(&self, p: Point) -> Option<RowKey> {
        if let Some(k) = self.handle_at(p) {
            return Some(k);
        }
        let left = self.column_x - HANDLE_GAP - HANDLE_W - 4.0;
        let right = self.column_x + self.column_w;
        if p.x < left || p.x > right {
            return None;
        }
        let doc_y = p.y + self.scroll;
        let first = self.rows.first()?;
        let last = self.rows.last()?;
        if doc_y < first.top - first.gap || doc_y > last.top + last.height + 4.0 {
            return None;
        }
        let i = self.row_at(doc_y)?;
        Some(self.rows[i].spec.key)
    }

    /// Drop target geometry at widget-local `local`.
    pub fn drop_slot_at(&self, local: Point) -> DropSlot {
        if self.rows.is_empty() {
            return DropSlot {
                before: None,
                line_x: self.column_x,
                line_y: self.padding.top - self.scroll,
                depth: Some(0),
            };
        }
        let doc_y = local.y + self.scroll;
        let mut slot = None;
        for (i, row) in self.rows.iter().enumerate() {
            let mid = row.top + row.height * 0.5;
            if doc_y < mid {
                let line_y = if i == 0 {
                    (row.top - 2.0).max(0.0)
                } else {
                    let prev = &self.rows[i - 1];
                    (prev.top + prev.height + row.top) * 0.5
                };
                slot = Some((
                    i.checked_sub(1),
                    Some(i),
                    Some(row.spec.key),
                    line_y - self.scroll,
                ));
                break;
            }
        }
        let (prev_idx, next_idx, before, line_y) = slot.unwrap_or_else(|| {
            let last_idx = self.rows.len() - 1;
            let last = &self.rows[last_idx];
            (
                Some(last_idx),
                None,
                None,
                last.top + last.height + 2.0 - self.scroll,
            )
        });
        let Some(pi) = prev_idx else {
            return DropSlot {
                before,
                line_x: self.row_x(0),
                line_y,
                depth: None,
            };
        };
        let prev = &self.rows[pi];
        let max_depth = prev.spec.levels.len();
        let min_depth = match next_idx.map(|ni| &self.rows[ni]) {
            Some(next) if next.spec.lead != Lead::Block => {
                let shared = prev
                    .spec
                    .levels
                    .iter()
                    .zip(&next.spec.levels)
                    .take_while(|(a, b)| same_level_kind(a, b))
                    .count();
                shared.min(next.spec.levels.len())
            }
            _ => 0,
        };
        if min_depth < max_depth {
            let mut x = self.column_x;
            let mut chosen = min_depth;
            for (d, level) in prev.spec.levels.iter().enumerate() {
                let step = self.level_indent(pi, d);
                if d >= min_depth {
                    // For list items, the container owns its marker column as well
                    // as its text; for blockquotes, text begins inside the rule pad.
                    let threshold = match level {
                        Level::Item { .. } => x,
                        Level::Quote | Level::Callout { .. } => x + step,
                    };
                    if local.x >= threshold {
                        chosen = d + 1;
                    } else {
                        break;
                    }
                }
                x += step;
            }
            let line_x = self.column_x + (0..chosen).map(|k| self.level_indent(pi, k)).sum::<f32>();
            return DropSlot {
                before,
                line_x,
                line_y,
                depth: Some(chosen),
            };
        }
        DropSlot {
            before,
            line_x: next_idx.map_or(self.column_x, |ni| self.row_x(ni)),
            line_y,
            depth: None,
        }
    }

    fn selection_rect(&mut self, fs: &mut ct::FontSystem) -> Option<Rectangle> {
        if let Some(b) = self.block {
            let row = self.rows.get(b)?;
            return Some(Rectangle::new(
                Point::new(self.row_x(b), row.top - self.scroll),
                Size::new(self.row_width(b), row.height),
            ));
        }
        let (a, b) = self.selection()?;
        let band_top = self.scroll - 100.0;
        let band_bot = self.scroll + self.size.height + 100.0;
        let mut rect: Option<Rectangle> = None;
        for i in a.row..=b.row {
            let row_top = self.rows[i].top;
            let row_bot = row_top + self.rows[i].height;
            if row_bot < band_top || row_top > band_bot {
                continue;
            }
            if !self.is_editable_text(i) {
                let r = Rectangle::new(
                    Point::new(self.row_x(i), row_top - self.scroll),
                    Size::new(self.row_width(i), self.rows[i].height),
                );
                rect = Some(match rect {
                    Some(prev) => prev.union(&r),
                    None => r,
                });
                continue;
            }
            self.shape(fs, i);
            let Some(shaped) = self.rows[i].shaped.as_ref() else {
                continue;
            };
            let from = if i == a.row { a.byte } else { 0 };
            let to = if i == b.row {
                b.byte
            } else {
                self.rows[i].spec.text_str().len()
            };
            let rx = self.row_x(i);
            let ry = self.rows[i].top - self.scroll;
            let frame = self.wide_table_rect(i);
            for mut r in super::surface::run_rects(shaped, from, to) {
                r.x += rx;
                r.y += ry;
                // Cells scrolled out of a wide table do not count.
                if let Some(frame) = frame {
                    match r.intersection(&frame) {
                        Some(shown) => r = shown,
                        None => continue,
                    }
                }
                rect = Some(match rect {
                    Some(prev) => prev.union(&r),
                    None => r,
                });
            }
            if from == to && i < b.row {
                let r = Rectangle::new(Point::new(rx, ry), Size::new(4.0, shaped.line_height));
                rect = Some(match rect {
                    Some(prev) => prev.union(&r),
                    None => r,
                });
            }
        }
        rect
    }

    fn selection_crosses_embed(&self) -> bool {
        if self.block.is_some() {
            return true;
        }
        let Some((a, b)) = self.selection() else {
            return false;
        };
        // A code block is a block for the inline buttons (§4.5).
        (a.row..=b.row).any(|i| !self.is_text(i) || self.rows[i].spec.is_code())
    }

    fn set_size(&mut self, size: Size) {
        let avail = (size.width - self.padding.left - self.padding.right).max(40.0);
        let column_w = avail.min(self.max_width);
        let column_x = self.padding.left + (avail - column_w) / 2.0;
        if column_w != self.column_w {
            self.hold_top();
            for row in &mut self.rows {
                row.shaped = None;
                row.measured = false;
                row.height = 0.0;
            }
        }
        self.size = size;
        self.column_w = column_w;
        self.column_x = column_x;
    }

    fn shape(&mut self, fs: &mut ct::FontSystem, i: usize) {
        if !self.rows[i].spec.is_text()
            || self.is_code_collapsed(i)
            || self.rows[i].shaped.is_some()
        {
            return;
        }
        let width = self.row_width(i);
        let prev = self.rows[i].stale.take();
        let shaped = text_layout::shape_with(fs, &self.rows[i].spec, width, &self.style, prev);
        let row = &mut self.rows[i];
        if let Some(s) = shaped {
            row.height = s.height;
            row.shaped = Some(s);
            row.measured = true;
        }
        // Fewer or narrower columns, or a wider page.
        if self.rows[i].hscroll > 0.0 {
            self.set_hscroll(i, self.rows[i].hscroll);
        }
    }

    pub fn view_range(&self) -> Range<f32> {
        let margin = self.size.height * BAND_MARGIN;
        (self.scroll - margin)..(self.scroll + self.size.height + margin)
    }

    /// Places every row, and brings the held spot back to where it belongs:
    /// the rows shaped on the way there may move it, so a few rounds.
    pub fn layout_pass(&mut self, fs: &mut ct::FontSystem) {
        self.place_rows(fs);
        if self.is_sliding() {
            return;
        }
        for _ in 0..4 {
            let Some(y) = self.held_scroll(fs) else {
                return;
            };
            let y = y.clamp(0.0, self.max_scroll());
            if (y - self.scroll).abs() < 0.5 {
                return;
            }
            self.scroll = y;
            self.place_rows(fs);
        }
    }

    /// The scroll offset that puts the held spot where it was asked for.
    fn held_scroll(&mut self, fs: &mut ct::FontSystem) -> Option<f32> {
        let Hold {
            key, spot, landing, ..
        } = self.hold?;
        let Some(i) = self.find(key) else {
            self.hold = None;
            return None;
        };
        let (from_row, height) = match spot {
            HeldSpot::Start => (0.0, self.rows[i].height),
            HeldSpot::Part(share) => {
                // Over the row there is only its gap; over the first one,
                // the page's top padding.
                let row = &self.rows[i];
                let over = if i == 0 { row.top } else { row.gap };
                ((share * row.height).max(-over), 0.0)
            }
            HeldSpot::Byte(byte) => {
                let byte = self.clamp_byte(i, byte);
                let c = self.caret_local(fs, Pos { row: i, byte }, ct::Affinity::After);
                self.reveal_x(i, c.x);
                (c.y, c.height)
            }
        };
        let row = &self.rows[i];
        Some(match (landing, spot) {
            (HeldAt::Center, _) => row.top + from_row + height * 0.5 - self.size.height * CENTER_AT,
            (HeldAt::Y(y), _) => row.top + from_row - y,
            // The first row's gap is the page's own top padding.
            (HeldAt::Top, HeldSpot::Start) if i == 0 => 0.0,
            (HeldAt::Top, HeldSpot::Start) => row.top - row.gap,
            (HeldAt::Top, HeldSpot::Part(_)) => row.top + from_row,
            (HeldAt::Top, HeldSpot::Byte(_)) => row.top + from_row - LINE_MARGIN,
        })
    }

    fn is_sliding(&self) -> bool {
        self.hold.is_some_and(|hold| hold.sliding)
    }

    /// Where the view comes to rest: the target of a slide, else where it
    /// is now.
    fn rest_scroll(&mut self, fs: &mut ct::FontSystem) -> f32 {
        if !self.is_sliding() {
            return self.scroll;
        }
        match self.held_scroll(fs) {
            Some(y) => y.clamp(0.0, self.max_scroll()),
            None => self.scroll,
        }
    }

    /// Ends a slide at its target.
    fn land(&mut self, fs: &mut ct::FontSystem) {
        if let Some(hold) = self.hold.as_mut().filter(|hold| hold.sliding) {
            hold.sliding = false;
            self.layout_pass(fs);
        }
    }

    /// The row at the top of the viewport scrolled to `scroll`, and how much
    /// of it is above.
    fn top_spot(&self, scroll: f32) -> Option<(RowKey, f32)> {
        let row = &self.rows[self.row_at(scroll)?];
        let height = row.height.max(1.0);
        Some((row.spec.key, (scroll - row.top) / height))
    }

    /// The rows are about to be laid out in another way (type, width): what
    /// is at the top now stays there.
    fn hold_top(&mut self) {
        // Every height is about to change: a slide lands at once.
        if let Some(hold) = self.hold.as_mut() {
            hold.sliding = false;
        }
        if self.hold.is_none() && self.scroll > 0.0 {
            self.hold = self.top_spot(self.scroll).map(|(key, share)| Hold {
                key,
                spot: HeldSpot::Part(share),
                landing: HeldAt::Top,
                sliding: false,
            });
        }
    }

    /// Places every row and shapes the text rows in the band. A row above
    /// the viewport whose height changes moves the scroll by the same amount,
    /// so what is on screen does not jump.
    fn place_rows(&mut self, fs: &mut ct::FontSystem) {
        let mut y = self.padding.top;
        for i in 0..self.rows.len() {
            let (mut gap_base, heading_space) = text_layout::gap_above_parts(
                i.checked_sub(1).map(|p| &self.rows[p].spec),
                &self.rows[i].spec,
                &self.style.typ,
            );
            if self.code_collapsible {
                if let Some(prev) = i.checked_sub(1) {
                    if self.rows[prev].spec.is_code() {
                        gap_base += self.code_pad_bottom(prev) - text_layout::CODE_PAD_Y;
                    }
                }
                if self.rows[i].spec.is_code() {
                    gap_base += self.code_pad_top(i) - text_layout::CODE_PAD_Y;
                }
            }
            y += gap_base;
            let row_top = y + heading_space;
            if self.is_code_collapsed(i) {
                self.rows[i].shaped = None;
                self.rows[i].height = CODE_HEADER_H;
                self.rows[i].measured = true;
            } else {
                if self.rows[i].height == 0.0 {
                    self.rows[i].height =
                        estimate(&self.rows[i].spec, self.row_width(i), &self.style);
                }
                let before = self.rows[i].height;
                let band = self.view_range();
                if self.rows[i].shaped.is_none()
                    && self.rows[i].spec.is_text()
                    && row_top < band.end
                    && row_top + before > band.start
                {
                    self.shape(fs, i);
                    if row_top + before <= self.scroll {
                        self.scroll += self.rows[i].height - before;
                    }
                }
            }
            let row = &mut self.rows[i];
            row.gap = gap_base + heading_space;
            row.top = row_top;
            y += heading_space + row.height;
        }
        let mut below = self
            .rows
            .last()
            .map_or(0.0, |r| text_layout::gap_below(&r.spec));
        if self.code_collapsible {
            if let Some(last) = self.rows.len().checked_sub(1) {
                if self.rows[last].spec.is_code() {
                    below += self.code_pad_bottom(last) - text_layout::CODE_PAD_Y;
                }
            }
        }
        self.total = y + below + self.padding.bottom;
        self.clamp_scroll();
    }

    fn clamp_scroll(&mut self) {
        self.scroll = self.scroll.clamp(0.0, self.max_scroll());
    }

    pub fn max_scroll(&self) -> f32 {
        (self.total - self.size.height).max(0.0)
    }

    /// Records the measured height of embedded row `i`. Returns whether it
    /// changed.
    pub fn measure_embed(&mut self, i: usize, height: f32) -> bool {
        let row = &mut self.rows[i];
        let old = row.height;
        row.measured = true;
        if (old - height).abs() < 0.01 {
            return false;
        }
        row.height = height;
        if row.top + old <= self.scroll {
            self.scroll += height - old;
        }
        true
    }

    // ---- hit testing -------------------------------------------------

    /// The row under document y: the row whose gap or content holds it.
    fn row_at(&self, y: f32) -> Option<usize> {
        if self.rows.is_empty() {
            return None;
        }
        let i = self
            .rows
            .partition_point(|r| r.top - r.gap <= y)
            .saturating_sub(1);
        Some(i)
    }

    /// Widget point → (row, row-local point).
    fn locate(&self, p: Point) -> Option<(usize, Point)> {
        let y = p.y + self.scroll;
        let i = self.row_at(y)?;
        let row = &self.rows[i];
        Some((i, Point::new(p.x - self.row_x(i), y - row.top)))
    }

    /// The text position under row-local point (x, y), with the side of a
    /// soft-wrap boundary it is on.
    fn hit(&mut self, fs: &mut ct::FontSystem, i: usize, x: f32, y: f32) -> (usize, ct::Affinity) {
        self.shape(fs, i);
        let row = &self.rows[i];
        let Some(shaped) = row.shaped.as_ref() else {
            return (0, ct::Affinity::After);
        };
        let len = row.spec.text_str().len();
        if y < 0.0 {
            return (0, ct::Affinity::After);
        }
        if y >= row.height {
            return (len, ct::Affinity::Before);
        }
        // A table: the cell under the point, its text's lines only.
        let (byte, aff, inside) = match shaped.cell_under(Point::new(x, y)) {
            Some(cell) => {
                let ly = (y - cell.origin.y).clamp(0.0, (cell.shaped.height - 0.5).max(0.0));
                let (b, a, s) = hit_shaped(&cell.shaped, cell.len, x - cell.origin.x, ly);
                (cell.start + b, a, s)
            }
            None => hit_shaped(shaped, len, x, y),
        };
        self.next_inside = inside;
        (byte, aff)
    }

    /// Caret rectangle relative to row `pos.row`'s content origin. The
    /// caret is placed as cosmic-text's `layout_cursor` places it: with
    /// `After` at the left edge of the glyph that starts at the byte, with
    /// `Before` at the right edge of the glyph that ends there.
    fn caret_local(&mut self, fs: &mut ct::FontSystem, pos: Pos, aff: ct::Affinity) -> Rectangle {
        self.shape(fs, pos.row);
        let row = &self.rows[pos.row];
        let lh = row
            .shaped
            .as_ref()
            .map(|s| s.line_height)
            .unwrap_or(row.height);
        let Some(shaped) = row.shaped.as_ref() else {
            return Rectangle::new(Point::ORIGIN, Size::new(1.5, lh));
        };
        let inside = self.caret == Some(pos) && self.caret_inside;
        match shaped.cell_at(pos.byte) {
            Some(cell) => {
                let r = caret_shaped(
                    &cell.shaped,
                    pos.byte - cell.start,
                    aff,
                    inside,
                    cell.shaped.line_height,
                );
                r + Vector::new(cell.origin.x, cell.origin.y)
            }
            None => caret_shaped(shaped, pos.byte, aff, inside, lh),
        }
    }
}

/// The position under shaped-local point (x, y) of a shaping whose text is
/// `len` bytes: byte, side of a soft wrap, inside a code gap.
fn hit_shaped(shaped: &Shaped, len: usize, x: f32, y: f32) -> (usize, ct::Affinity, bool) {
    {
        // A press on a code gap: the part the box covers is inside, the
        // rest outside, whichever edge the gap glyph's halves give.
        let on_pad = shaped.pads.iter().find_map(|pad| {
            let (top, gx, gw, lh) = shaped.pad_glyph(pad)?;
            if !(y >= top && y < top + lh && x >= gx && x < gx + gw) {
                return None;
            }
            let inner = gw * text_layout::CODE_INNER_EM / text_layout::CODE_GAP_EM;
            let in_box = if pad.lead {
                x >= gx + gw - inner
            } else {
                x < gx + inner
            };
            let aff = if pad.lead {
                ct::Affinity::After
            } else {
                ct::Affinity::Before
            };
            Some((pad.row.min(len), aff, in_box))
        });
        on_pad
            .or_else(|| {
                shaped.buffer.hit(x, y).map(|c| {
                    (
                        shaped.byte(c.line, c.index).min(len),
                        c.affinity,
                        shaped.side(c.line, c.index).unwrap_or(false),
                    )
                })
            })
            .unwrap_or((0, ct::Affinity::After, false))
    }
}

/// The caret rectangle at `byte` of a shaping, relative to its origin
/// (`inside`: the caret is on the inner side of a code edge).
fn caret_shaped(
    shaped: &Shaped,
    byte: usize,
    aff: ct::Affinity,
    inside: bool,
    lh: f32,
) -> Rectangle {
    let pos = Pos { row: 0, byte };
    let mut found = Rectangle::new(Point::ORIGIN, Size::new(1.5, lh));
    {
        // At a code edge: in the box's inner padding, or in the gap
        // outside the box.
        if let Some(pad) = shaped.pad_at(pos.byte) {
            if let Some((top, gx, gw, lh)) = shaped.pad_glyph(pad) {
                let inner = gw * text_layout::CODE_INNER_EM / text_layout::CODE_GAP_EM;
                let near = (inner - CARET_W) / 2.0;
                let far = inner + (gw - inner - CARET_W) / 2.0;
                let x = match (pad.lead, inside) {
                    (false, true) => gx + near,
                    (false, false) => gx + far,
                    (true, true) => gx + gw - CARET_W - near,
                    (true, false) => gx + gw - CARET_W - far,
                };
                return Rectangle::new(Point::new(x, top), Size::new(CARET_W, lh));
            }
        }
        let aff = resolve_aff(shaped, pos.byte, aff);
        if let Some((x, top, height)) = glyph_edge(shaped, pos.byte, aff) {
            return Rectangle::new(Point::new(x, top), Size::new(1.5, height));
        }
        // A byte inside a cluster, or an empty row.
        for run in shaped.buffer.layout_runs() {
            let rect = |x: f32| {
                Rectangle::new(Point::new(x, run.line_top), Size::new(1.5, run.line_height))
            };
            let at = |i: usize| shaped.byte(run.line_i, i);
            if let Some(g) = run
                .glyphs
                .iter()
                .find(|g| at(g.start) <= pos.byte && pos.byte < at(g.end))
            {
                let x = if g.level.is_rtl() { g.x + g.w } else { g.x };
                return rect(x);
            }
            match run.glyphs.last() {
                Some(g) if at(g.end) == pos.byte => found = rect(g.x + g.w),
                None if at(0) == pos.byte => found = rect(0.0),
                _ => {}
            }
        }
        found
    }
}

impl Inner {
    /// Caret rectangle in widget coordinates.
    pub fn caret_rect(&mut self, fs: &mut ct::FontSystem) -> Option<Rectangle> {
        let pos = self.caret?;
        let c = self.caret_local(fs, pos, self.caret_aff);
        let row = &self.rows[pos.row];
        Some(Rectangle::new(
            Point::new(self.row_x(pos.row) + c.x, row.top + c.y - self.scroll),
            c.size(),
        ))
    }

    fn motion_in(
        &mut self,
        fs: &mut ct::FontSystem,
        pos: Pos,
        aff: ct::Affinity,
        motion: ct::Motion,
    ) -> (usize, ct::Affinity) {
        self.shape(fs, pos.row);
        let inside = self.caret == Some(pos) && self.caret_inside;
        let Some(shaped) = self.rows[pos.row].shaped.as_mut() else {
            return (pos.byte, aff);
        };
        // A table: the motion in the caret's cell; → at a cell's end and ←
        // at its start step to the next and the previous cell.
        if !shaped.cells.is_empty() {
            let k = shaped
                .cells
                .partition_point(|c| c.start <= pos.byte)
                .saturating_sub(1);
            let (start, len) = (shaped.cells[k].start, shaped.cells[k].len);
            let local = pos.byte - start;
            let out = motion_shaped(fs, &mut shaped.cells[k].shaped, local, aff, inside, motion);
            let fwd = matches!(motion, ct::Motion::Next | ct::Motion::NextWord);
            let back = matches!(motion, ct::Motion::Previous | ct::Motion::PreviousWord);
            self.next_inside = false;
            if out.0 == local && fwd && local == len && k + 1 < shaped.cells.len() {
                return (shaped.cells[k + 1].start, ct::Affinity::After);
            }
            if out.0 == local && back && local == 0 && k > 0 {
                let p = &shaped.cells[k - 1];
                return (p.start + p.len, ct::Affinity::Before);
            }
            self.next_inside = out.2;
            return (start + out.0, out.1);
        }
        let out = motion_shaped(fs, shaped, pos.byte, aff, inside, motion);
        self.next_inside = out.2;
        (out.0, out.1)
    }
}

/// A cosmic-text motion from `byte` in a shaping: the byte, its side and
/// whether it is inside a code edge.
fn motion_shaped(
    fs: &mut ct::FontSystem,
    shaped: &mut Shaped,
    byte: usize,
    aff: ct::Affinity,
    inside: bool,
    motion: ct::Motion,
) -> (usize, ct::Affinity, bool) {
    let pos = Pos { row: 0, byte };
    {
        let aff = resolve_aff(shaped, pos.byte, aff);
        let mut cursor = shaped.cursor_side(pos.byte, aff, inside);
        let horizontal = !matches!(
            motion,
            ct::Motion::Up | ct::Motion::Down | ct::Motion::PageUp | ct::Motion::PageDown
        );
        let mut out = (pos.byte, aff, false);
        // A code gap has no byte: a step that only crossed one steps on.
        for _ in 0..2 {
            let buffer = Arc::make_mut(&mut shaped.buffer);
            let Some((c, _)) = buffer.cursor_motion(fs, cursor, None, motion) else {
                break;
            };
            let byte = shaped.byte(c.line, c.index);
            let side = shaped.side(c.line, c.index).unwrap_or(false);
            out = (byte, c.affinity, side);
            if horizontal && byte == pos.byte && c != cursor {
                cursor = c;
                continue;
            }
            break;
        }
        out
    }
}

impl Inner {
    fn is_text(&self, i: usize) -> bool {
        self.rows[i].spec.is_text()
    }

    fn is_editable_text(&self, i: usize) -> bool {
        self.is_text(i) && !self.is_code_collapsed(i)
    }

    fn prev_text(&self, i: usize) -> Option<usize> {
        (0..i).rev().find(|&j| self.is_editable_text(j))
    }

    fn next_text(&self, i: usize) -> Option<usize> {
        (i + 1..self.rows.len()).find(|&j| self.is_editable_text(j))
    }

    fn len(&self, i: usize) -> usize {
        self.rows[i].spec.text_str().len()
    }

    /// The text position nearest to widget point `p`.
    fn point(&mut self, fs: &mut ct::FontSystem, p: Point) -> Option<(Pos, ct::Affinity)> {
        let (i, mut local) = self.locate(p)?;
        if self.max_hscroll(i) > 0.0 {
            // Beside a wide table: the nearest cell that shows.
            let from = self.rows[i].hscroll;
            local.x = local.x.clamp(from, from + self.row_width(i) - 1.0);
        }
        if self.is_editable_text(i) {
            let (byte, aff) = self.hit(fs, i, local.x, local.y);
            return Some((Pos { row: i, byte }, aff));
        }
        // On an embedded or collapsed code row: the end of the text row above,
        // else the start of the one below.
        if local.y < self.rows[i].height / 2.0 {
            if let Some(p) = self.prev_text(i) {
                return Some((
                    Pos {
                        row: p,
                        byte: self.len(p),
                    },
                    ct::Affinity::Before,
                ));
            }
        }
        self.next_text(i)
            .map(|n| (Pos { row: n, byte: 0 }, ct::Affinity::After))
            .or_else(|| {
                self.prev_text(i).map(|p| {
                    (
                        Pos {
                            row: p,
                            byte: self.len(p),
                        },
                        ct::Affinity::Before,
                    )
                })
            })
    }

    /// The row-local y a step up and a step down from caret rectangle `c`
    /// at `byte` of row `i` aims at, while it stays in the row: the line
    /// above or below; in a table, the cell above or below at its edge.
    fn vertical_targets(&self, i: usize, byte: usize, c: Rectangle) -> (Option<f32>, Option<f32>) {
        let height = self.rows[i].height;
        let cell = self.rows[i].shaped.as_ref().and_then(|s| {
            let cell = s.cell_at(byte)?;
            Some((s, cell))
        });
        let Some((s, cell)) = cell else {
            return (
                (c.y > 0.5).then_some(c.y - 1.0),
                (c.y + c.height < height - 0.5).then_some(c.y + c.height + 1.0),
            );
        };
        let (top, bottom) = (cell.origin.y, cell.origin.y + cell.shaped.height);
        let up = if c.y > top + 0.5 {
            Some(c.y - 1.0)
        } else {
            cell.row
                .checked_sub(1)
                .and_then(|r| s.cell(r, cell.col))
                .map(|a| a.origin.y + a.shaped.height - 1.0)
        };
        let down = if c.y + c.height < bottom - 0.5 {
            Some(c.y + c.height + 1.0)
        } else {
            s.cell(cell.row + 1, cell.col).map(|b| b.origin.y + 1.0)
        };
        (up, down)
    }

    /// Row `i`'s position under widget x `x`, at row-local y `y`.
    fn hit_at_x(
        &mut self,
        fs: &mut ct::FontSystem,
        i: usize,
        x: f32,
        y: f32,
    ) -> (Pos, ct::Affinity) {
        let (byte, aff) = self.hit(fs, i, x - self.row_x(i), y);
        (Pos { row: i, byte }, aff)
    }

    /// An arrow with only embedded rows (images, rules, diagrams) left on
    /// its side: they hold no caret, so without a row past them the arrow
    /// would do nothing.
    fn new_row(&mut self, fs: &mut ct::FontSystem, motion: Motion) -> Option<Request> {
        let after = match motion {
            Motion::Down | Motion::Right => true,
            Motion::Up | Motion::Left => false,
            _ => return None,
        };
        let from = match (self.block, self.caret) {
            (Some(b), _) => b,
            (None, Some(c)) if self.selection().is_none() => {
                let at_edge = match motion {
                    Motion::Left => c.byte == 0,
                    Motion::Right => c.byte == self.len(c.row),
                    _ => {
                        let rect = self.caret_local(fs, c, self.caret_aff);
                        let (up, down) = self.vertical_targets(c.row, c.byte, rect);
                        if after { down } else { up }.is_none()
                    }
                };
                if !at_edge {
                    return None;
                }
                c.row
            }
            _ => return None,
        };
        let (end, text) = if after {
            (self.rows.len() - 1, self.next_text(from))
        } else {
            (0, self.prev_text(from))
        };
        (text.is_none() && !self.is_editable_text(end)).then(|| Request::NewRow {
            key: self.rows[end].spec.key,
            after,
        })
    }

    fn moved(&mut self, fs: &mut ct::FontSystem, from: Pos, motion: Motion) -> (Pos, ct::Affinity) {
        let Pos { row: i, byte: at } = from;
        let from_aff = self.caret_aff;
        let vertical = matches!(
            motion,
            Motion::Up | Motion::Down | Motion::PageUp | Motion::PageDown
        );
        if !vertical {
            self.want_x = None;
        }
        match motion {
            Motion::Up | Motion::Down => {
                let c = self.caret_local(fs, from, from_aff);
                let row_x = self.row_x(i);
                let x = *self.want_x.get_or_insert(row_x + c.x);
                let (up_y, down_y) = self.vertical_targets(i, from.byte, c);
                if motion == Motion::Up {
                    if let Some(y) = up_y {
                        self.hit_at_x(fs, i, x, y)
                    } else if let Some(p) = self.prev_text(i) {
                        self.shape(fs, p);
                        let h = self.rows[p].height;
                        self.hit_at_x(fs, p, x, h - 1.0)
                    } else {
                        (Pos { row: i, byte: 0 }, ct::Affinity::After)
                    }
                } else if let Some(y) = down_y {
                    self.hit_at_x(fs, i, x, y)
                } else if let Some(n) = self.next_text(i) {
                    self.hit_at_x(fs, n, x, 1.0)
                } else {
                    (
                        Pos {
                            row: i,
                            byte: self.len(i),
                        },
                        ct::Affinity::Before,
                    )
                }
            }
            Motion::PageUp | Motion::PageDown => {
                // The caret moves a whole page in the document; the view
                // scrolls by as much as it can.
                let c = self.caret_local(fs, from, from_aff);
                let row_x = self.row_x(i);
                let x = *self.want_x.get_or_insert(row_x + c.x);
                let dy = if motion == Motion::PageUp {
                    -self.size.height
                } else {
                    self.size.height
                };
                let doc_y = self.rows[i].top + c.y + c.height / 2.0 + dy;
                self.scroll = (self.scroll + dy).clamp(0.0, self.max_scroll());
                self.hold = None;
                self.point(fs, Point::new(x, doc_y - self.scroll))
                    .unwrap_or((from, from_aff))
            }
            Motion::DocStart => {
                let first = (0..self.rows.len())
                    .find(|&j| self.is_editable_text(j))
                    .unwrap_or(i);
                (
                    Pos {
                        row: first,
                        byte: 0,
                    },
                    ct::Affinity::After,
                )
            }
            Motion::DocEnd => {
                let last = self.prev_text(self.rows.len()).unwrap_or(i);
                (
                    Pos {
                        row: last,
                        byte: self.len(last),
                    },
                    ct::Affinity::Before,
                )
            }
            _ => {
                let ct_motion = match motion {
                    Motion::Left => ct::Motion::Previous,
                    Motion::Right => ct::Motion::Next,
                    Motion::WordLeft => ct::Motion::PreviousWord,
                    Motion::WordRight => ct::Motion::NextWord,
                    Motion::LineStart => ct::Motion::Home,
                    _ => ct::Motion::End,
                };
                let (to, aff) = self.motion_in(fs, from, from_aff, ct_motion);
                let back = matches!(motion, Motion::Left | Motion::WordLeft);
                let fwd = matches!(motion, Motion::Right | Motion::WordRight);
                if to == at && back && at == 0 {
                    match self.prev_text(i) {
                        Some(p) => (
                            Pos {
                                row: p,
                                byte: self.len(p),
                            },
                            ct::Affinity::Before,
                        ),
                        None => (from, from_aff),
                    }
                } else if to == at && fwd && at == self.len(i) {
                    match self.next_text(i) {
                        Some(n) => (Pos { row: n, byte: 0 }, ct::Affinity::After),
                        None => (from, from_aff),
                    }
                } else {
                    (Pos { row: i, byte: to }, aff)
                }
            }
        }
    }

    pub fn selection(&self) -> Option<(Pos, Pos)> {
        let a = self.anchor?;
        let c = self.caret?;
        if a == c {
            return None;
        }
        let (mut lo, mut hi) = (a.min(c), a.max(c));
        // A range out of a table takes the whole table, as its edit and
        // its copy do (review r1 #3).
        if lo.row != hi.row {
            if self.is_table_row(lo.row) {
                lo.byte = 0;
            }
            if self.is_table_row(hi.row) {
                hi.byte = self.len(hi.row);
            }
        }
        Some((lo, hi))
    }

    fn is_table_row(&self, i: usize) -> bool {
        matches!(
            &self.rows[i].spec.content,
            RowContent::Text {
                role: TextRole::Table { .. },
                ..
            }
        )
    }

    fn text_pos(&self, p: Pos) -> TextPos {
        TextPos {
            key: self.rows[p.row].spec.key,
            byte: p.byte,
        }
    }

    pub fn target(&self) -> Option<Target> {
        if let Some(b) = self.block {
            return Some(Target::Block(self.rows[b].spec.key));
        }
        if let Some((a, b)) = self.selection() {
            return Some(Target::Range {
                start: self.text_pos(a),
                end: self.text_pos(b),
            });
        }
        self.caret.map(|c| Target::Caret(self.text_pos(c)))
    }

    /// What ⌘K edits: the selection, the whole link at the caret, or the
    /// caret itself; with the link already there.
    fn link_request(&self) -> Option<Request> {
        if self.block.is_some() {
            return None;
        }
        if let Some((a, b)) = self.selection() {
            let url = (a.row == b.row)
                .then(|| self.link_span(a.row, a.byte + 1))
                .flatten()
                .filter(|(r, _)| r.start <= a.byte && b.byte <= r.end)
                .map(|(_, url)| url);
            return Some(Request::EditLink {
                target: Target::Range {
                    start: self.text_pos(a),
                    end: self.text_pos(b),
                },
                url,
            });
        }
        let c = self.caret?;
        let len = self.len(c.row);
        let at_link = self.link_span(c.row, c.byte).or_else(|| {
            (c.byte < len)
                .then(|| self.link_span(c.row, c.byte + 1))
                .flatten()
        });
        Some(match at_link {
            Some((r, url)) => Request::EditLink {
                target: Target::Range {
                    start: self.text_pos(Pos {
                        row: c.row,
                        byte: r.start,
                    }),
                    end: self.text_pos(Pos {
                        row: c.row,
                        byte: r.end,
                    }),
                },
                url: Some(url),
            },
            None => Request::EditLink {
                target: Target::Caret(self.text_pos(c)),
                url: None,
            },
        })
    }

    /// The link run of row `i` that holds the byte before `at` (`at` > 0),
    /// merged over neighbouring runs with the same URL.
    fn link_span(&self, i: usize, at: usize) -> Option<(Range<usize>, Arc<str>)> {
        let RowContent::Text { runs, .. } = &self.rows[i].spec.content else {
            return None;
        };
        if at == 0 {
            return None;
        }
        let mut spans: Vec<(Range<usize>, Option<&Arc<str>>)> = Vec::new();
        let mut start = 0;
        for (len, style) in runs {
            let url = style.link.as_ref();
            match spans.last_mut() {
                Some((r, u)) if *u == url => r.end = start + len,
                _ => spans.push((start..start + len, url)),
            }
            start += len;
        }
        spans
            .into_iter()
            .find(|(r, _)| r.start < at && at <= r.end)
            .and_then(|(r, u)| u.map(|u| (r, u.clone())))
    }

    /// Word around `pos`: the prototype's rule (previous word start, then the
    /// next word end from there).
    fn word(&mut self, fs: &mut ct::FontSystem, pos: Pos) -> (Pos, Pos) {
        const B: ct::Affinity = ct::Affinity::Before;
        let len = self.len(pos.row);
        let from = if pos.byte >= len {
            self.motion_in(fs, pos, B, ct::Motion::PreviousWord).0
        } else {
            let next = self.motion_in(fs, pos, B, ct::Motion::Next).0;
            self.motion_in(
                fs,
                Pos {
                    row: pos.row,
                    byte: next,
                },
                B,
                ct::Motion::PreviousWord,
            )
            .0
        };
        let to = self
            .motion_in(
                fs,
                Pos {
                    row: pos.row,
                    byte: from,
                },
                B,
                ct::Motion::NextWord,
            )
            .0;
        (
            Pos {
                row: pos.row,
                byte: from,
            },
            Pos {
                row: pos.row,
                byte: to.max(pos.byte.min(len)),
            },
        )
    }

    /// The link of the glyph under row-local point `local`, if any.
    fn link_at(&self, i: usize, local: Point) -> Option<Arc<str>> {
        let shaped = self.rows[i].shaped.as_ref()?;
        // Not in a cell scrolled out of a wide table.
        let shown = local.x - self.rows[i].hscroll;
        if self.max_hscroll(i) > 0.0 && !(0.0..self.row_width(i)).contains(&shown) {
            return None;
        }
        let (shaped, local) = match shaped.cell_under(local) {
            Some(c) => (&c.shaped, local - Vector::new(c.origin.x, c.origin.y)),
            None => (shaped, local),
        };
        let start = shaped.buffer.layout_runs().find_map(|run| {
            if local.y < run.line_top || local.y >= run.line_top + run.line_height {
                return None;
            }
            run.glyphs
                .iter()
                .find(|g| local.x >= g.x && local.x < g.x + g.w)
                // A code gap is no part of a link.
                .filter(|g| !shaped.is_pad(run.line_i, g.start))
                .map(|g| shaped.byte(run.line_i, g.start))
        })?;
        shaped
            .links
            .iter()
            .find(|(r, _)| r.start <= start && start < r.end)
            .map(|(_, url)| url.clone())
    }

    fn on_task_box(&self, i: usize, local: Point) -> bool {
        let row = &self.rows[i];
        let Some((depth, super::rows::Marker::Task(_))) = row.spec.marker_at() else {
            return false;
        };
        let lh = row
            .shaped
            .as_ref()
            .map(|s| s.line_height)
            .unwrap_or(row.height);
        let column = self.marker_column(i, depth);
        local.x >= column.start && local.x < column.end && local.y >= 0.0 && local.y < lh
    }

    /// Link URL under widget-local point `p`, if the pointer sits over a link glyph.
    pub fn link_under(&self, p: Point) -> Option<Arc<str>> {
        let (i, local) = self.locate(p)?;
        if !self.is_editable_text(i) || local.y < 0.0 || local.y >= self.rows[i].height {
            return None;
        }
        self.link_at(i, local)
    }

    /// Row key whose task checkbox is under widget-local point `p`, if any.
    pub fn task_box_under(&self, p: Point) -> Option<RowKey> {
        let (i, local) = self.locate(p)?;
        if !self.is_editable_text(i) {
            return None;
        }
        self.on_task_box(i, local).then(|| self.rows[i].spec.key)
    }

    fn set_caret_pos(&mut self, pos: Option<Pos>, anchor: Option<Pos>) {
        self.caret = pos;
        self.caret_aff = ct::Affinity::Before;
        self.caret_inside = false;
        self.next_inside = false;
        self.anchor = anchor;
        self.block = None;
        self.epoch += 1;
    }

    fn set_caret_aff(&mut self, pos: Pos, aff: ct::Affinity, anchor: Option<Pos>) {
        let inside = std::mem::take(&mut self.next_inside);
        self.set_caret_pos(Some(pos), anchor);
        self.caret_aff = aff;
        self.caret_inside = inside;
    }

    fn toggle_code(&mut self, key: RowKey) {
        let Some(i) = self.find(key) else {
            return;
        };
        if !self.rows[i].spec.is_code() {
            return;
        }
        if !self.expanded_code.remove(&key) {
            self.expanded_code.insert(key);
            self.rows[i].shaped = None;
            self.rows[i].height = 0.0;
            self.rows[i].measured = false;
        } else {
            self.rows[i].shaped = None;
            self.rows[i].height = CODE_HEADER_H;
            self.rows[i].measured = true;
            if self.caret.is_some_and(|c| c.row == i) || self.block == Some(i) {
                self.set_caret_pos(None, None);
            }
        }
    }

    fn apply(&mut self, fs: &mut ct::FontSystem, action: Action) -> Option<Request> {
        if matches!(
            action,
            Action::Scroll(_) | Action::ScrollTo(_) | Action::ScrollTable { .. }
        ) {
            self.hold = None;
        }
        self.next_inside = false;
        if !matches!(
            action,
            Action::Move {
                motion: Motion::Up | Motion::Down | Motion::PageUp | Motion::PageDown,
                ..
            } | Action::Scroll(_)
                | Action::ScrollTo(_)
                | Action::ScrollTable { .. }
                | Action::HoverLink(_)
        ) {
            self.want_x = None;
        }
        let mut follow = true;
        let out = match action {
            Action::Press {
                at,
                clicks,
                command,
                shift,
            } => {
                follow = false;
                self.press(fs, at, clicks, command, shift)
            }
            Action::Drag(at) => {
                self.drag(fs, at);
                None
            }
            Action::Scroll(dy) => {
                follow = false;
                self.scroll += dy;
                None
            }
            Action::ScrollTo(y) => {
                follow = false;
                self.scroll = y;
                None
            }
            Action::ScrollTable { key, dx } => {
                follow = false;
                if let Some(i) = self.find(key) {
                    self.set_hscroll(i, self.rows[i].hscroll + dx);
                }
                None
            }
            Action::Move {
                motion,
                select: false,
            } if self.new_row(fs, motion).is_some() => self.new_row(fs, motion),
            Action::Move { motion, select } => {
                match (self.caret, self.block) {
                    (Some(from), _) => {
                        let anchor = if select {
                            self.anchor.or(Some(from))
                        } else {
                            None
                        };
                        // Left/Right over a selection collapse it to its edge.
                        let (to, aff) = match (self.selection(), select, motion) {
                            (Some((a, _)), false, Motion::Left) => {
                                (self.text_edge(a, true), ct::Affinity::After)
                            }
                            (Some((_, b)), false, Motion::Right) => {
                                (self.text_edge(b, false), ct::Affinity::Before)
                            }
                            _ => self.moved(fs, from, motion),
                        };
                        let keep_x = self.want_x;
                        self.set_caret_aff(to, aff, anchor);
                        self.want_x = keep_x;
                    }
                    (None, Some(b)) => {
                        // Leave a block selection to the neighbouring text;
                        // with Shift, select across the block. Without text
                        // on that side the block stays selected.
                        let back = matches!(
                            motion,
                            Motion::Up
                                | Motion::Left
                                | Motion::WordLeft
                                | Motion::LineStart
                                | Motion::DocStart
                                | Motion::PageUp
                        );
                        let prev = self.prev_text(b).map(|p| Pos {
                            row: p,
                            byte: self.len(p),
                        });
                        let next = self.next_text(b).map(|n| Pos { row: n, byte: 0 });
                        let (to, other) = if back { (prev, next) } else { (next, prev) };
                        if let Some(to) = to {
                            let aff = if back {
                                ct::Affinity::Before
                            } else {
                                ct::Affinity::After
                            };
                            // With no text on the other side, the selection
                            // starts at the block itself, so it stays in it.
                            let block_edge = Pos { row: b, byte: 0 };
                            let anchor = select.then(|| other.unwrap_or(block_edge));
                            self.set_caret_aff(to, aff, anchor);
                        }
                    }
                    (None, None) => {}
                }
                None
            }
            Action::SelectAll => {
                let first = (0..self.rows.len()).find(|&j| self.is_editable_text(j));
                let last = self.prev_text(self.rows.len());
                if let (Some(f), Some(l)) = (first, last) {
                    self.set_caret_pos(
                        Some(Pos {
                            row: l,
                            byte: self.len(l),
                        }),
                        Some(Pos { row: f, byte: 0 }),
                    );
                }
                None
            }
            Action::Escape => {
                follow = false;
                self.set_caret_pos(None, None);
                None
            }
            Action::Edit(edit) => self.target().map(|target| Request::Edit { edit, target }),
            Action::EditLink => {
                follow = false;
                self.link_request()
            }
            Action::Copy => {
                follow = false;
                self.target().map(Request::Copy)
            }
            Action::PasteImage => {
                follow = false;
                None
            }
            Action::Release => {
                follow = false;
                self.selection().and(Some(Request::Release))
            }
            Action::KeyMenu => {
                follow = false;
                let key = self
                    .caret
                    .or(self.anchor)
                    .map(|p| self.rows[p.row].spec.key);
                Some(Request::RightPress(key))
            }
            Action::RightPress { at } => {
                follow = false;
                let key = self.locate(at).map(|(i, _)| self.rows[i].spec.key);
                // In a table the menu acts on the cell under the pointer:
                // the caret goes there unless the press is in the
                // selection (review r1 #4).
                if let Some((p, aff)) = self.point(fs, at).filter(|(p, _)| self.is_table_row(p.row))
                {
                    let inside = self.selection().is_some_and(|(lo, hi)| lo <= p && p <= hi);
                    if !inside {
                        self.set_caret_aff(p, aff, None);
                    }
                }
                Some(Request::RightPress(key))
            }
            Action::OpenBlockMenu { key, .. } => {
                follow = false;
                Some(Request::OpenBlockMenu(key))
            }
            Action::DropUnit {
                source,
                before,
                depth,
            } => {
                follow = false;
                Some(Request::Edit {
                    edit: Edit::MoveUnitTo {
                        source,
                        before,
                        depth,
                    },
                    target: Target::Block(source),
                })
            }
            Action::Change(_) => {
                follow = false;
                None
            }
            Action::ToggleFold(key) => {
                follow = false;
                Some(Request::ToggleFold(key))
            }
            Action::ToggleCode(key) => {
                follow = false;
                self.toggle_code(key);
                None
            }
            Action::CopyCode(key) => {
                follow = false;
                Some(Request::CopyCode(key))
            }
            Action::OpenCodeLang(key) => {
                follow = false;
                Some(Request::OpenCodeLang(key))
            }
            Action::TableAddColumn(_)
            | Action::TableAddRow(_)
            | Action::TableGrip { .. }
            | Action::TableRowGripShift { .. }
            | Action::TableMoveRow { .. }
            | Action::TableMoveCol { .. }
            | Action::HoverLink(_) => {
                follow = false;
                None
            }
        };
        self.layout_pass(fs);
        if follow && self.reveal_caret(fs) {
            self.layout_pass(fs);
        }
        out
    }

    fn press(
        &mut self,
        fs: &mut ct::FontSystem,
        at: Point,
        clicks: u8,
        command: bool,
        shift: bool,
    ) -> Option<Request> {
        let (i, local) = self.locate(at)?;
        self.origin = None;
        self.granularity = Granularity::Char;
        if !self.is_editable_text(i) && i + 1 == self.rows.len() && local.y > self.rows[i].height {
            // Below the last block, where a click after text goes to its end.
            return Some(Request::NewRow {
                key: self.rows[i].spec.key,
                after: true,
            });
        }
        if !self.is_editable_text(i) && local.y >= 0.0 {
            // A press on an embedded or collapsed row the child did not take
            // selects it, but only in the editing state: in the reading state
            // there is no caret, so nothing may become editable (spec 6.1).
            if self.caret.is_some() || self.block.is_some() {
                self.set_caret_pos(None, None);
                self.block = Some(i);
            }
            return None;
        }
        let (pos, aff) = self.point(fs, at)?;
        match clicks {
            1 => {
                if self.on_task_box(pos.row, local) {
                    return Some(Request::ToggleTask(self.rows[pos.row].spec.key));
                }
                // Reading: a click opens a link (D12). Editing: a click
                // places the caret in it, and ⌘-click opens it.
                let editing = self.caret.is_some() || self.block.is_some();
                if !editing || command {
                    if let Some(url) = self.link_at(pos.row, local) {
                        return Some(Request::OpenLink(url));
                    }
                }
                if shift && self.caret.is_some() {
                    let anchor = self.anchor.or(self.caret);
                    self.set_caret_aff(pos, aff, anchor);
                } else {
                    self.set_caret_aff(pos, aff, None);
                }
            }
            2 => {
                self.granularity = Granularity::Word;
                let (a, b) = self.word(fs, pos);
                self.origin = Some((a, b));
                self.set_caret_pos(Some(b), Some(a));
            }
            _ => {
                self.granularity = Granularity::Row;
                let (a, b) = (
                    Pos {
                        row: pos.row,
                        byte: 0,
                    },
                    Pos {
                        row: pos.row,
                        byte: self.len(pos.row),
                    },
                );
                self.origin = Some((a, b));
                self.set_caret_pos(Some(b), Some(a));
            }
        }
        None
    }

    fn drag(&mut self, fs: &mut ct::FontSystem, at: Point) {
        let Some((pos, aff)) = self.point(fs, at) else {
            return;
        };
        let Some(caret) = self.caret else { return };
        let anchor = self.anchor.unwrap_or(caret);
        // The unit the press selected: the drag grows from it either way
        // and can shrink back to it.
        let (sa, sb) = self
            .origin
            .unwrap_or((anchor.min(caret), anchor.max(caret)));
        let (anchor, head) = match self.granularity {
            Granularity::Char => {
                self.set_caret_aff(pos, aff, Some(anchor));
                return;
            }
            Granularity::Word => {
                let (wa, wb) = self.word(fs, pos);
                if pos < sa {
                    (sb, wa)
                } else {
                    (sa, wb.max(sb))
                }
            }
            Granularity::Row => {
                if pos.row < sa.row {
                    (
                        sb,
                        Pos {
                            row: pos.row,
                            byte: 0,
                        },
                    )
                } else {
                    (
                        sa,
                        Pos {
                            row: pos.row,
                            byte: self.len(pos.row),
                        },
                    )
                }
            }
        };
        self.set_caret_pos(Some(head), Some(anchor));
    }

    /// Scrolls so the caret is in the viewport. Returns whether it scrolled.
    fn reveal_caret(&mut self, fs: &mut ct::FontSystem) -> bool {
        let Some(pos) = self.caret else { return false };
        let c = self.caret_local(fs, pos, self.caret_aff);
        self.reveal_x(pos.row, c.x);
        let top = self.rows[pos.row].top + c.y;
        let before = self.scroll;
        if top < self.scroll + REVEAL_MARGIN {
            self.scroll = (top - REVEAL_MARGIN).max(0.0);
        } else if top + c.height > self.scroll + self.size.height - REVEAL_MARGIN {
            self.scroll = top + c.height - self.size.height + REVEAL_MARGIN;
        }
        self.clamp_scroll();
        let moved = self.scroll != before;
        if moved {
            self.hold = None;
        }
        moved
    }

    pub fn selection_text(&self) -> Option<String> {
        if let Some(b) = self.block {
            return match &self.rows[b].spec.content {
                RowContent::Embed { plain } => Some(plain.clone()),
                RowContent::Text { text, .. } => Some(text.clone()),
            };
        }
        let (a, b) = self.selection()?;
        let mut out = String::new();
        for (offset, row) in self.rows[a.row..=b.row].iter().enumerate() {
            let i = a.row + offset;
            if i > a.row {
                out.push('\n');
            }
            match &row.spec.content {
                RowContent::Text { text, .. } => {
                    let from = if i == a.row { a.byte } else { 0 };
                    let to = if i == b.row { b.byte } else { text.len() };
                    let (from, to) = (from.min(text.len()), to.min(text.len()));
                    match row.spec.table_cols() {
                        // A table: a line a table row, its cells
                        // tab-separated.
                        Some(cols) => {
                            let sep = super::rows::TABLE_SEP;
                            let mut n = text.as_bytes()[..from]
                                .iter()
                                .filter(|&&c| c == sep)
                                .count();
                            for ch in text[from..to].chars() {
                                if ch == sep as char {
                                    n += 1;
                                    out.push(if n % cols == 0 { '\n' } else { ch });
                                } else {
                                    out.push(ch);
                                }
                            }
                        }
                        None => out.push_str(&text[from..to]),
                    }
                }
                RowContent::Embed { plain } => out.push_str(plain),
            }
        }
        Some(out)
    }

    pub fn highlights(&self, key: RowKey) -> &[(Range<usize>, bool)] {
        self.highlights.get(&key).map(Vec::as_slice).unwrap_or(&[])
    }

    /// Is row `i` itself selected as a whole block (`Target::Block`)?
    pub fn is_block_selected(&self, i: usize) -> bool {
        self.block == Some(i)
    }

    /// Is embedded row `i` inside the text selection (or block-selected)?
    pub fn embed_selected(&self, i: usize) -> bool {
        if self.block == Some(i) {
            return true;
        }
        // An end of the selection is an embedded row only when the
        // selection grew out of a block selection; that row is selected.
        self.selection()
            .is_some_and(|(a, b)| a.row <= i && i <= b.row)
    }

    /// `byte` clamped to row `row`'s text and moved back to a character
    /// boundary.
    pub(crate) fn clamp_byte(&self, row: usize, byte: usize) -> usize {
        let text = self.rows[row].spec.text_str();
        text.floor_char_boundary(byte.min(text.len()))
    }

    /// `p` if it is in a text row, else the nearest text position in
    /// direction `forward` (the selection never collapses onto an embed).
    fn text_edge(&self, p: Pos, forward: bool) -> Pos {
        if self.is_editable_text(p.row) {
            return p;
        }
        let next = self.next_text(p.row).map(|n| Pos { row: n, byte: 0 });
        let prev = self.prev_text(p.row).map(|q| Pos {
            row: q,
            byte: self.len(q),
        });
        let found = if forward {
            next.or(prev)
        } else {
            prev.or(next)
        };
        found.unwrap_or(p)
    }

    fn splice(&mut self, range: Range<usize>, specs: Vec<RowSpec>) {
        // The rows of a key: the same keys in place. Nothing moves and no
        // position changes row (gate 3: thousands of rows sit below).
        if specs.len() == range.len()
            && specs
                .iter()
                .zip(&self.rows[range.clone()])
                .all(|(s, r)| s.key == r.spec.key)
        {
            for (i, (row, spec)) in self.rows[range.clone()].iter_mut().zip(specs).enumerate() {
                let abs_i = range.start + i;
                let collapsed = self.code_collapsible
                    && spec.is_code()
                    && !self.expanded_code.contains(&spec.key);
                self.changes.row_changed(&row.spec, &spec);
                if row.spec == spec {
                    row.spec = spec;
                } else if !spec.is_text() && !row.spec.is_text() {
                    row.spec = spec;
                    row.shaped = None;
                } else {
                    let stale = if !collapsed
                        && ((row.spec.is_code() && spec.is_code())
                            || (row.spec.table_cols().is_some() && spec.table_cols().is_some()))
                    {
                        row.shaped.take().or(row.stale.take())
                    } else {
                        None
                    };
                    let hscroll = match stale.as_ref().and_then(|s| s.grid.as_ref()) {
                        Some(_) => row.hscroll,
                        None => 0.0,
                    };
                    let height = if collapsed {
                        CODE_HEADER_H
                    } else {
                        let _ = abs_i;
                        row.height
                    };
                    *row = Row {
                        height,
                        measured: collapsed,
                        hscroll,
                        stale,
                        ..Self::row(spec)
                    };
                }
            }
            self.clamp_positions();
            return;
        }
        let added = specs.len();
        let removed = range.len();
        let start = range.start;
        let old_keys: Vec<RowKey> = self.rows[range.clone()]
            .iter()
            .map(|r| r.spec.key)
            .collect();
        // Keep the shaping of a replaced row whose spec did not change (a
        // re-sent row), and the measured height of a re-sent embed.
        let mut old: HashMap<RowKey, Row> = self
            .rows
            .splice(range, std::iter::empty())
            .map(|r| (r.spec.key, r))
            .collect();
        for spec in &specs {
            if let Some(row) = old.get(&spec.key) {
                self.changes.row_changed(&row.spec, spec);
            }
        }
        let new_rows: Vec<Row> = specs
            .into_iter()
            .map(|spec| match old.remove(&spec.key) {
                Some(mut row) if row.spec == spec => {
                    row.spec = spec;
                    row
                }
                Some(row) if !spec.is_text() && !row.spec.is_text() => Row {
                    spec,
                    shaped: None,
                    ..row
                },
                Some(row) => Row {
                    // Same key, new text: keep the old height as the
                    // estimate so rows below do not jump before it is
                    // shaped again.
                    height: row.height,
                    hscroll: if row.spec.table_cols().is_some() && spec.table_cols().is_some() {
                        row.hscroll
                    } else {
                        0.0
                    },
                    stale: if (row.spec.is_code() && spec.is_code())
                        || (row.spec.table_cols().is_some() && spec.table_cols().is_some())
                    {
                        row.shaped.or(row.stale)
                    } else {
                        None
                    },
                    ..Self::row(spec)
                },
                None => Self::row(spec),
            })
            .collect();
        // One move of the rows below (gate 3: the document has thousands).
        self.rows.splice(start..start, new_rows);
        // Keys that left (a 1-for-1 splice can change the key) must not
        // resolve any more.
        if added != removed || !old.is_empty() || self.index.len() != self.rows.len() {
            self.reindex();
        } else {
            for i in start..start + added {
                self.index.insert(self.rows[i].spec.key, i);
            }
        }
        let n = self.rows.len();
        // A position in a replaced row follows the row's key when the key
        // is still there (a re-sent or edited row); otherwise it is dropped.
        let rows = &self.rows;
        let fix = |p: Pos| -> Option<Pos> {
            if p.row < start {
                Some(p)
            } else if p.row >= start + removed {
                Some(Pos {
                    row: p.row + added - removed,
                    ..p
                })
            } else {
                let key = old_keys[p.row - start];
                (start..start + added)
                    .find(|&j| rows[j].spec.key == key)
                    .map(|row| Pos { row, ..p })
            }
        };
        self.caret = self.caret.and_then(fix).filter(|p| p.row < n);
        self.anchor = self.anchor.and_then(fix).filter(|p| p.row < n);
        self.block = self
            .block
            .and_then(|b| fix(Pos { row: b, byte: 0 }))
            .map(|p| p.row)
            .filter(|&b| b < n);
        // A drag's unit moves with its rows; it is dropped when its rows
        // were replaced.
        self.origin = self.origin.and_then(|(a, b)| {
            let (a, b) = (fix(a)?, fix(b)?);
            (a.row < n && b.row < n).then_some((a, b))
        });
        self.clamp_positions();
    }

    /// The caret, the anchor and a drag's unit inside their rows' text.
    fn clamp_positions(&mut self) {
        let clamp = |inner: &Self, p: Option<Pos>| {
            p.map(|p| Pos {
                byte: inner.clamp_byte(p.row, p.byte),
                ..p
            })
        };
        self.caret = clamp(self, self.caret);
        self.anchor = clamp(self, self.anchor);
        self.origin = self
            .origin
            .map(|(a, b)| (clamp(self, Some(a)).unwrap(), clamp(self, Some(b)).unwrap()));
    }
}

/// The surface's state. Shared by the owner and the widget.
pub struct View(pub(crate) RefCell<Inner>);

impl View {
    pub fn new(rows: Vec<RowSpec>, style: SurfaceStyle) -> Self {
        Self(RefCell::new(Inner::new(rows, style)))
    }

    /// Enable collapsible code blocks (collapsed by default with header bar).
    pub fn set_code_collapsible(&self, on: bool) {
        let mut inner = self.0.borrow_mut();
        if inner.code_collapsible == on {
            return;
        }
        inner.code_collapsible = on;
        for row in &mut inner.rows {
            if row.spec.is_code() {
                row.shaped = None;
                row.height = 0.0;
                row.measured = false;
            }
        }
        Self::relayout(&mut inner);
    }

    pub fn code_collapsible(&self) -> bool {
        self.0.borrow().code_collapsible
    }

    pub fn set_code_langs(&self, langs: HashMap<RowKey, String>) {
        self.0.borrow_mut().code_langs = langs;
    }

    pub fn set_copied_code(&self, key: Option<RowKey>) {
        self.0.borrow_mut().copied_code = key;
    }

    /// Expands code block `key` if it is currently collapsed.
    pub fn expand_code(&self, key: RowKey) {
        let mut inner = self.0.borrow_mut();
        if !inner.code_collapsible || !inner.expanded_code.insert(key) {
            return;
        }
        if let Some(i) = inner.find(key) {
            inner.rows[i].shaped = None;
            inner.rows[i].height = 0.0;
            inner.rows[i].measured = false;
            Self::relayout(&mut inner);
        }
    }

    /// Reading column cap and the padding around it, as the reader's
    /// scrollable uses them.
    pub fn with_column(self, max_width: f32, padding: Padding) -> Self {
        {
            let mut inner = self.0.borrow_mut();
            inner.max_width = max_width;
            inner.padding = padding;
        }
        self
    }

    pub fn set_style(&self, style: SurfaceStyle) {
        let mut inner = self.0.borrow_mut();
        inner.hold_top();
        inner.style = style;
        for row in &mut inner.rows {
            row.shaped = None;
            row.height = 0.0;
            row.measured = false;
        }
        Self::relayout(&mut inner);
    }

    fn relayout(inner: &mut Inner) {
        let mut fs = font_system().write().expect("font system");
        inner.layout_pass(fs.raw());
    }

    /// Sets the widget size and lays the rows out. The widget calls this
    /// from `layout`; tests call it directly.
    pub fn set_size(&self, size: Size) {
        let mut inner = self.0.borrow_mut();
        inner.set_size(size);
        Self::relayout(&mut inner);
    }

    /// Replaces rows `range` with `specs` (the rows a transaction touched).
    pub fn splice(&self, range: Range<usize>, specs: Vec<RowSpec>) {
        let mut inner = self.0.borrow_mut();
        // While the text is edited the caret leads, not a place held.
        if inner.caret.is_some() || inner.block.is_some() {
            if inner.is_sliding() {
                let mut fs = font_system().write().expect("font system");
                inner.land(fs.raw());
            }
            inner.hold = None;
        }
        inner.splice(range, specs);
        Self::relayout(&mut inner);
    }

    /// Replaces the row with key `key`.
    pub fn replace(&self, key: RowKey, spec: RowSpec) {
        let i = self.0.borrow().find(key);
        if let Some(i) = i {
            self.splice(i..i + 1, vec![spec]);
        }
    }

    pub fn index_of(&self, key: RowKey) -> Option<usize> {
        self.0.borrow().find(key)
    }

    /// The code box of code row `key` in widget coordinates; `None` for
    /// other rows.
    pub fn code_box_on_screen(&self, key: RowKey) -> Option<Rectangle> {
        let inner = self.0.borrow();
        let i = inner.find(key)?;
        let b = inner.code_box(i)?;
        Some(Rectangle::new(
            Point::new(b.x, b.y - inner.scroll),
            b.size(),
        ))
    }

    pub fn row_count(&self) -> usize {
        self.0.borrow().rows.len()
    }

    /// The widget size of the last layout.
    pub fn size(&self) -> Size {
        self.0.borrow().size
    }

    pub fn spec(&self, i: usize) -> Option<RowSpec> {
        self.0.borrow().rows.get(i).map(|r| r.spec.clone())
    }

    /// Applies an action; returns what the owner must do, if anything.
    pub fn apply(&self, action: Action) -> Option<Request> {
        let mut inner = self.0.borrow_mut();
        let mut fs = font_system().write().expect("font system");
        inner.apply(fs.raw(), action)
    }

    /// Places the caret (`None` leaves the editing state).
    pub fn set_caret(&self, pos: Option<TextPos>) {
        let mut inner = self.0.borrow_mut();
        // A caret on an embedded or collapsed code row is that row's block
        // selection (§4.5).
        if let Some(i) = pos.and_then(|p| inner.find(p.key)) {
            if !inner.is_editable_text(i) {
                inner.set_caret_pos(None, None);
                inner.block = Some(i);
                inner.epoch += 1;
                return;
            }
        }
        let p = pos.and_then(|p| {
            let row = inner.find(p.key)?;
            Some(Pos {
                row,
                byte: inner.clamp_byte(row, p.byte),
            })
        });
        // The caret put back where it was (an edit after it, a re-sent row)
        // keeps its side of a soft-wrap boundary.
        let kept =
            (p.is_some() && p == inner.caret).then_some((inner.caret_aff, inner.caret_inside));
        inner.set_caret_pos(p, None);
        if let Some((aff, inside)) = kept {
            inner.caret_aff = aff;
            inner.caret_inside = inside;
        }
        let mut fs = font_system().write().expect("font system");
        if inner.reveal_caret(fs.raw()) {
            inner.layout_pass(fs.raw());
        }
    }

    /// Selects row `key` as a whole block (`Target::Block`), clearing any text
    /// caret or range selection.
    pub fn set_block(&self, key: RowKey) {
        let mut inner = self.0.borrow_mut();
        if let Some(i) = inner.find(key) {
            inner.set_caret_pos(None, None);
            inner.block = Some(i);
            inner.epoch += 1;
        }
    }

    /// At an inline code edge: whether the caret is inside the code.
    pub fn caret_inside(&self) -> bool {
        self.0.borrow().caret_inside
    }

    /// Draws the caret inside (true) or outside the code at a code edge,
    /// as the document says; elsewhere it changes nothing visible.
    pub fn set_caret_inside(&self, inside: bool) {
        let mut inner = self.0.borrow_mut();
        if inner.caret_inside != inside {
            inner.caret_inside = inside;
            inner.epoch += 1;
        }
    }

    /// Selects from `anchor` to `head`.
    pub fn set_selection(&self, anchor: TextPos, head: TextPos) {
        let mut inner = self.0.borrow_mut();
        let pos = |inner: &Inner, p: TextPos| {
            inner.find(p.key).map(|row| Pos {
                row,
                byte: inner.clamp_byte(row, p.byte),
            })
        };
        let (a, h) = (pos(&inner, anchor), pos(&inner, head));
        if h.is_some() {
            let aff = (h == inner.caret).then_some(inner.caret_aff);
            inner.set_caret_pos(h, a);
            if let Some(aff) = aff {
                inner.caret_aff = aff;
            }
        }
    }

    /// The caret, when the document is in the editing state.
    pub fn caret(&self) -> Option<TextPos> {
        let inner = self.0.borrow();
        inner.caret.map(|c| inner.text_pos(c))
    }

    /// True while a caret or a block selection exists (spec 6.1:
    /// `KeyContext.editing`).
    pub fn editing(&self) -> bool {
        let inner = self.0.borrow();
        inner.caret.is_some() || inner.block.is_some()
    }

    pub fn target(&self) -> Option<Target> {
        self.0.borrow().target()
    }

    pub fn selection_text(&self) -> Option<String> {
        self.0.borrow().selection_text()
    }

    pub fn scroll(&self) -> f32 {
        self.0.borrow().scroll
    }

    pub fn total_height(&self) -> f32 {
        self.0.borrow().total
    }

    /// Search highlights: `(row, byte range, is current)`.
    pub fn set_highlights(&self, hl: Vec<(RowKey, Range<usize>, bool)>) {
        let mut inner = self.0.borrow_mut();
        inner.highlights.clear();
        for (key, range, current) in hl {
            inner
                .highlights
                .entry(key)
                .or_default()
                .push((range, current));
        }
    }

    /// The embedded rows that need a child widget now: the rows inside the
    /// viewport band, top to bottom.
    pub fn band(&self) -> Vec<RowKey> {
        let inner = self.0.borrow();
        let band = inner.view_range();
        let first = inner
            .rows
            .partition_point(|r| r.top + r.height < band.start);
        inner.rows[first..]
            .iter()
            .take_while(|r| r.top - r.gap < band.end)
            .filter(|r| !r.spec.is_text())
            .map(|r| r.spec.key)
            .collect()
    }

    /// Top of row `key`'s content in document coordinates, and its height.
    pub fn row_extent(&self, key: RowKey) -> Option<(f32, f32)> {
        let inner = self.0.borrow();
        let i = inner.find(key)?;
        Some((inner.rows[i].top, inner.rows[i].height))
    }

    /// Measured heights, for the app's `HeightCache` (spec 4.4).
    pub fn measured_heights(&self) -> Vec<(RowKey, f32)> {
        self.0
            .borrow()
            .rows
            .iter()
            .filter(|r| r.measured)
            .map(|r| (r.spec.key, r.height))
            .collect()
    }

    /// Number of shaped rows (tests check that only the band is shaped).
    pub fn shaped_count(&self) -> usize {
        self.0
            .borrow()
            .rows
            .iter()
            .filter(|r| r.shaped.is_some())
            .count()
    }

    /// Scrolls so row `key` is at the top of the viewport.
    pub fn scroll_to_row(&self, key: RowKey) {
        self.hold(key, HeldSpot::Start, HeldAt::Top);
    }

    /// Scrolls to a spot of row `key` and keeps it there, while rows around
    /// it are shaped and images load, until the reader scrolls or types.
    pub fn hold(&self, key: RowKey, spot: HeldSpot, landing: HeldAt) {
        let mut inner = self.0.borrow_mut();
        if inner.find(key).is_some() {
            inner.hold = Some(Hold {
                key,
                spot,
                landing,
                sliding: false,
            });
            Self::relayout(&mut inner);
        }
    }

    /// Starts a slide to where [`View::hold`] would put the view, and
    /// returns the distance to slide. From farther away than `reach` px, the
    /// view first moves that close. [`View::slide_by`] takes the steps and
    /// [`View::land`] ends it. `None`: nothing to slide, the view is there.
    pub fn slide_to(
        &self,
        key: RowKey,
        spot: HeldSpot,
        landing: HeldAt,
        reach: f32,
    ) -> Option<f32> {
        let from = {
            let inner = self.0.borrow();
            inner.top_spot(inner.scroll)
        };
        // Lays out the rows around the target.
        self.hold(key, spot, landing);
        let mut inner = self.0.borrow_mut();
        let target = inner.hold.filter(|hold| hold.key == key)?;
        if inner.size.height <= 0.0 {
            return None;
        }
        let to = inner.scroll;
        // Back to the line that was at the top: the heights over it may have
        // changed.
        let (from_key, share) = from?;
        inner.hold = Some(Hold {
            key: from_key,
            spot: HeldSpot::Part(share),
            landing: HeldAt::Top,
            sliding: false,
        });
        Self::relayout(&mut inner);
        inner.hold = Some(Hold {
            sliding: true,
            ..target
        });
        let far = to - inner.scroll;
        if far.abs() > reach {
            inner.scroll = to - reach * far.signum();
            Self::relayout(&mut inner);
        }
        let mut fs = font_system().write().expect("font system");
        let left = inner.rest_scroll(fs.raw()) - inner.scroll;
        if left.abs() < 0.5 {
            inner.land(fs.raw());
            return None;
        }
        Some(left)
    }

    /// Moves a slide on by `dy` px and returns what is left of it: rows laid
    /// out on the way may move the target. `None`: no slide is under way,
    /// because the reader scrolled or the text changed.
    pub fn slide_by(&self, dy: f32) -> Option<f32> {
        let mut inner = self.0.borrow_mut();
        if !inner.is_sliding() {
            return None;
        }
        inner.scroll = (inner.scroll + dy).clamp(0.0, inner.max_scroll());
        Self::relayout(&mut inner);
        let mut fs = font_system().write().expect("font system");
        let left = inner.rest_scroll(fs.raw()) - inner.scroll;
        inner.is_sliding().then_some(left)
    }

    /// Ends a slide at its target, which stays held there.
    pub fn land(&self) {
        let mut inner = self.0.borrow_mut();
        let mut fs = font_system().write().expect("font system");
        inner.land(fs.raw());
    }

    /// Ends a slide where the view is now.
    pub fn stop_slide(&self) {
        let mut inner = self.0.borrow_mut();
        if inner.is_sliding() {
            inner.hold = None;
        }
    }

    /// The scroll offset the view comes to rest at: a slide's target, else
    /// [`View::scroll`].
    pub fn rest_scroll(&self) -> f32 {
        let mut inner = self.0.borrow_mut();
        let mut fs = font_system().write().expect("font system");
        inner.rest_scroll(fs.raw())
    }

    /// Whether the view still stays with the spot of [`View::hold`].
    pub fn is_held(&self) -> bool {
        self.0.borrow().hold.is_some()
    }

    /// Where a spot held at [`HeldAt::Center`] is now, in the document.
    pub fn center_line(&self) -> f32 {
        let inner = self.0.borrow();
        inner.scroll + inner.size.height * CENTER_AT
    }

    /// The row at the top of the viewport and which share of it is above
    /// (negative: the viewport starts in the gap over it), where the view
    /// comes to rest.
    pub fn top_spot(&self) -> Option<(RowKey, f32)> {
        let scroll = self.rest_scroll();
        self.0.borrow().top_spot(scroll)
    }

    /// The first text byte of row `key` shown `below` px under the
    /// viewport's top.
    pub fn byte_at_top(&self, key: RowKey, below: f32) -> Option<usize> {
        let scroll = self.rest_scroll();
        let mut inner = self.0.borrow_mut();
        let i = inner.find(key)?;
        if !inner.rows[i]
            .spec
            .is_editable_text_key(inner.code_collapsible, &inner.expanded_code)
        {
            return None;
        }
        let y = (scroll + below - inner.rows[i].top).max(0.0);
        let mut fs = font_system().write().expect("font system");
        Some(inner.hit(fs.raw(), i, 0.0, y).0)
    }

    pub fn max_scroll(&self) -> f32 {
        self.0.borrow().max_scroll()
    }

    pub fn caret_rect(&self) -> Option<Rectangle> {
        let mut inner = self.0.borrow_mut();
        let mut fs = font_system().write().expect("font system");
        inner.caret_rect(fs.raw())
    }

    /// Sets the reading column cap and padding; lays out again when they
    /// changed (the app's top padding follows the toolbar).
    pub fn set_column(&self, max_width: f32, padding: Padding) {
        let mut inner = self.0.borrow_mut();
        if inner.max_width == max_width && inner.padding == padding {
            return;
        }
        inner.hold_top();
        inner.max_width = max_width;
        inner.padding = padding;
        for row in &mut inner.rows {
            row.shaped = None;
            row.measured = false;
        }
        Self::relayout(&mut inner);
    }

    /// Row keys in order.
    pub fn keys(&self) -> Vec<RowKey> {
        self.0.borrow().rows.iter().map(|r| r.spec.key).collect()
    }

    /// The position one grapheme before (or after) `pos` in its row, as
    /// the shaper segments the text; `None` at the row's edge.
    pub fn grapheme_step(&self, pos: TextPos, forward: bool) -> Option<TextPos> {
        let mut inner = self.0.borrow_mut();
        let row = inner.find(pos.key)?;
        if !inner.is_editable_text(row) {
            return None;
        }
        let byte = inner.clamp_byte(row, pos.byte);
        let len = inner.rows[row].spec.text_str().len();
        if (forward && byte >= len) || (!forward && byte == 0) {
            return None;
        }
        let motion = if forward {
            ct::Motion::Next
        } else {
            ct::Motion::Previous
        };
        let mut fs = font_system().write().expect("font system");
        let (to, _) = inner.motion_in(fs.raw(), Pos { row, byte }, ct::Affinity::Before, motion);
        let to = if to == byte {
            // Unshaped or the shaper did not move: step one char.
            let text = inner.rows[row].spec.text_str();
            if forward {
                text[byte..]
                    .chars()
                    .next()
                    .map_or(byte, |c| byte + c.len_utf8())
            } else {
                text[..byte]
                    .chars()
                    .next_back()
                    .map_or(byte, |c| byte - c.len_utf8())
            }
        } else {
            to
        };
        (to != byte).then_some(TextPos {
            key: pos.key,
            byte: to,
        })
    }

    /// Position reached by a word or line motion (`WordLeft`, `WordRight`,
    /// `LineStart`, `LineEnd`) within `pos.key`, clamped to the current table
    /// cell when `pos.key` is a table row. Returns `None` if already at the edge.
    pub fn motion_step(&self, pos: TextPos, motion: Motion) -> Option<TextPos> {
        let mut inner = self.0.borrow_mut();
        let row = inner.find(pos.key)?;
        if !inner.is_editable_text(row) {
            return None;
        }
        let byte = inner.clamp_byte(row, pos.byte);
        let len = inner.rows[row].spec.text_str().len();
        let ct_motion = match motion {
            Motion::WordLeft => ct::Motion::PreviousWord,
            Motion::WordRight => ct::Motion::NextWord,
            Motion::LineStart => ct::Motion::Home,
            Motion::LineEnd => ct::Motion::End,
            _ => return None,
        };
        let forward = matches!(motion, Motion::WordRight | Motion::LineEnd);
        if (forward && byte >= len) || (!forward && byte == 0) {
            return None;
        }
        let mut fs = font_system().write().expect("font system");
        inner.shape(fs.raw(), row);
        let cell_bounds = inner.rows[row]
            .shaped
            .as_ref()
            .and_then(|s| s.cell_at(byte))
            .map(|c| (c.start, c.start + c.len));
        let aff = if inner.caret == Some(Pos { row, byte }) {
            inner.caret_aff
        } else {
            ct::Affinity::Before
        };
        let (mut to, _) = inner.motion_in(fs.raw(), Pos { row, byte }, aff, ct_motion);
        if let Some((c_start, c_end)) = cell_bounds {
            to = to.clamp(c_start, c_end);
        }
        // Fallback if cosmic-text stayed put inside a word/punctuation span.
        if to == byte {
            let (lo, hi) = cell_bounds.unwrap_or((0, len));
            let text = inner.rows[row].spec.text_str();
            to = match motion {
                Motion::LineStart => lo,
                Motion::LineEnd => hi,
                Motion::WordLeft if byte > lo => text[lo..byte]
                    .char_indices()
                    .next_back()
                    .map_or(lo, |(i, _)| lo + i),
                Motion::WordRight if byte < hi => text[byte..hi]
                    .chars()
                    .next()
                    .map_or(hi, |c| byte + c.len_utf8()),
                _ => byte,
            };
        }
        (to != byte).then_some(TextPos {
            key: pos.key,
            byte: to,
        })
    }

    /// The scroll offset, set directly (the app's bare keys, goto).
    pub fn scroll_to(&self, y: f32) {
        let mut inner = self.0.borrow_mut();
        inner.hold = None;
        inner.scroll = y.clamp(0.0, inner.max_scroll());
        Self::relayout(&mut inner);
    }

    /// The viewport height.
    pub fn viewport_height(&self) -> f32 {
        self.0.borrow().size.height
    }

    /// The first row whose content reaches below document y `y`.
    pub fn row_at(&self, y: f32) -> Option<RowKey> {
        let inner = self.0.borrow();
        let i = inner.rows.partition_point(|r| r.top + r.height < y);
        inner.rows.get(i).map(|r| r.spec.key)
    }

    /// Top-left of the surface widget in window coordinates.
    pub fn surface_origin(&self) -> Point {
        self.0.borrow().surface_origin
    }

    pub(crate) fn set_surface_origin(&self, at: Point) {
        self.0.borrow_mut().surface_origin = at;
    }

    /// Left edge of the reading column in widget coordinates.
    pub fn column_x(&self) -> f32 {
        self.0.borrow().column_x
    }

    /// Width of the reading column in widget coordinates.
    pub fn column_w(&self) -> f32 {
        self.0.borrow().column_w
    }

    /// Drag handle box for `key` in widget coordinates.
    pub fn row_handle_rect(&self, key: RowKey) -> Option<Rectangle> {
        let inner = self.0.borrow();
        inner.handle_rect(inner.find(key)?)
    }

    /// The grip `grip` of table row `key`, in widget coordinates.
    pub fn row_table_grip_rect(&self, key: RowKey, grip: TableGrip) -> Option<Rectangle> {
        let inner = self.0.borrow();
        inner.table_grip_rect(inner.find(key)?, grip)
    }

    /// The tables that scroll sideways: the part of each that shows, in
    /// widget coordinates, its whole width and its offset.
    pub fn wide_tables(&self) -> Vec<(Rectangle, f32, f32)> {
        let inner = self.0.borrow();
        (0..inner.rows.len())
            .filter_map(|i| {
                let shown = inner.wide_table_rect(i)?;
                let width = shown.width + inner.max_hscroll(i);
                Some((shown, width, inner.rows[i].hscroll))
            })
            .collect()
    }

    /// How far table `key` scrolls to put its thumb's left edge at `x`.
    pub fn table_thumb_to(&self, key: RowKey, x: f32) -> Option<f32> {
        let inner = self.0.borrow();
        let i = inner.find(key)?;
        Some(inner.table_thumb_scroll(i, x)? - inner.rows[i].hscroll)
    }

    /// See [`Inner::table_row_slot`].
    pub fn table_row_slot(&self, key: RowKey, y: f32) -> Option<(usize, f32)> {
        self.0.borrow().table_row_slot(key, y)
    }

    /// See [`Inner::table_col_slot`].
    pub fn table_col_slot(&self, key: RowKey, x: f32) -> Option<(usize, f32)> {
        self.0.borrow().table_col_slot(key, x)
    }

    /// The add-column bar of table row `key`, in widget coordinates.
    pub fn row_table_add_rect(&self, key: RowKey) -> Option<Rectangle> {
        let inner = self.0.borrow();
        inner.table_add_rect(inner.find(key)?)
    }

    /// The bottom add-row bar of table row `key`, in widget coordinates.
    pub fn row_table_add_row_rect(&self, key: RowKey) -> Option<Rectangle> {
        let inner = self.0.borrow();
        inner.table_add_row_rect(inner.find(key)?)
    }

    pub fn row_chevron_rect(&self, key: RowKey) -> Option<Rectangle> {
        let inner = self.0.borrow();
        inner.chevron_rect(inner.find(key)?)
    }

    /// Drop slot geometry at widget-local `local`.
    pub fn drop_slot_at(&self, local: Point) -> DropSlot {
        self.0.borrow().drop_slot_at(local)
    }

    /// Sets which visible heading rows are currently folded.
    pub fn set_folded_rows(&self, folded: HashSet<RowKey>) {
        self.0.borrow_mut().folded_rows = folded;
    }

    /// Whether `key` is currently marked folded for chevron rendering.
    pub fn is_folded_row(&self, key: RowKey) -> bool {
        self.0.borrow().folded_rows.contains(&key)
    }

    /// Bounding rectangle of the visible selection in widget coordinates.
    pub fn selection_rect(&self) -> Option<Rectangle> {
        let mut inner = self.0.borrow_mut();
        let mut fs = font_system().write().expect("font system");
        inner.selection_rect(fs.raw())
    }

    /// True when a selection covers any embedded row (including a whole-block selection).
    pub fn selection_crosses_embed(&self) -> bool {
        self.0.borrow().selection_crosses_embed()
    }

    /// The embedded row under surface point `at`, if any.
    pub fn embed_at(&self, at: Point) -> Option<RowKey> {
        let inner = self.0.borrow();
        let (i, local) = inner.locate(at)?;
        (!inner.is_editable_text(i) && local.y >= 0.0).then(|| inner.rows[i].spec.key)
    }

    /// Text content of row `key` (empty string for embedded rows or unknown key).
    pub fn row_text(&self, key: RowKey) -> String {
        let inner = self.0.borrow();
        inner
            .find(key)
            .map(|i| inner.rows[i].spec.text_str().to_string())
            .unwrap_or_default()
    }

    /// True if the caret sits on the first visual line of its row.
    pub fn caret_at_first_line(&self) -> bool {
        let mut inner = self.0.borrow_mut();
        let Some(pos) = inner.caret else {
            return false;
        };
        let aff = inner.caret_aff;
        let mut fs = font_system().write().expect("font system");
        let c = inner.caret_local(fs.raw(), pos, aff);
        c.y <= 0.5
    }

    /// True if the caret sits on the last visual line of its row.
    pub fn caret_at_last_line(&self) -> bool {
        let mut inner = self.0.borrow_mut();
        let Some(pos) = inner.caret else {
            return false;
        };
        let aff = inner.caret_aff;
        let mut fs = font_system().write().expect("font system");
        let c = inner.caret_local(fs.raw(), pos, aff);
        c.y + c.height >= inner.rows[pos.row].height - 0.5
    }

    /// True if the caret is at the end byte of its row.
    pub fn caret_at_end_of_row(&self) -> bool {
        let inner = self.0.borrow();
        let Some(pos) = inner.caret else {
            return false;
        };
        pos.byte >= inner.len(pos.row)
    }
}

impl RowSpec {
    fn is_editable_text_key(&self, collapsible: bool, expanded: &HashSet<RowKey>) -> bool {
        self.is_text() && !(collapsible && self.is_code() && !expanded.contains(&self.key))
    }
}

/// The caret edge for (`byte`, `aff`) as cosmic-text's `layout_cursor`
/// matches it: `After` is the leading edge of the glyph starting at `byte`,
/// `Before` the trailing edge of the glyph ending there. Returns (x, line
/// top, line height).
fn glyph_edge(shaped: &Shaped, byte: usize, aff: ct::Affinity) -> Option<(f32, f32, f32)> {
    for run in shaped.buffer.layout_runs() {
        let at = |i: usize| shaped.byte(run.line_i, i);
        for g in run.glyphs {
            let rtl = g.level.is_rtl();
            let x = match aff {
                ct::Affinity::After if at(g.start) == byte => {
                    if rtl {
                        g.x + g.w
                    } else {
                        g.x
                    }
                }
                ct::Affinity::Before if at(g.end) == byte => {
                    if rtl {
                        g.x
                    } else {
                        g.x + g.w
                    }
                }
                _ => continue,
            };
            return Some((x, run.line_top, run.line_height));
        }
    }
    None
}

/// `aff` when a glyph edge matches it, else the other side when that one
/// matches (a wrap that dropped a space leaves only one side), else `aff`.
fn resolve_aff(shaped: &Shaped, byte: usize, aff: ct::Affinity) -> ct::Affinity {
    if glyph_edge(shaped, byte, aff).is_some() {
        return aff;
    }
    let other = match aff {
        ct::Affinity::Before => ct::Affinity::After,
        ct::Affinity::After => ct::Affinity::Before,
    };
    if glyph_edge(shaped, byte, other).is_some() {
        other
    } else {
        aff
    }
}
