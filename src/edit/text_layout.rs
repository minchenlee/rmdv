//! Shaping of text rows with the reader's text rules, and the row geometry
//! (indentation, gaps) that makes the surface look like the reader.
//!
//! Font choice follows `render::make_span` and `render::for_text_runs`:
//! `Inter` for Latin text, [`fonts::CJK_FAMILY`] for CJK runs,
//! [`fonts::PUNCT_FAMILY`] for squeezed CJK punctuation, the monospace family
//! for inline code. Sizes and line heights follow `render::render_block`.

use super::rows::{InlineStyle, Lead, Level, Marker, RowContent, RowSpec, TextRole};
use crate::ast::Align;
use crate::fonts;
use crate::render;
use crate::theme::{Palette, Typography};
use iced::advanced::graphics::text::cosmic_text as ct;
use iced::{Color, Point, Rectangle, Size, Vector};
use std::ops::Range;
use std::sync::Arc;

/// Reader constants the surface must match (see `render.rs`).
pub const BLOCK_GAP: f32 = crate::virt::BLOCK_GAP_PX;
/// `render_list`: spacing between items, and between blocks of one item.
pub const ITEM_GAP: f32 = render::LIST_ITEM_GAP;
/// `render_block` Blockquote: its padding and its rule.
pub const QUOTE_INDENT: f32 = render::QUOTE_PADDING.left;
pub const QUOTE_RIGHT: f32 = render::QUOTE_PADDING.right;
pub const QUOTE_PAD_Y: f32 = render::QUOTE_PADDING.top;
pub const QUOTE_GAP: f32 = render::QUOTE_GAP;
/// `render_callout`: its padding and the gap between its parts, and its
/// title's icon.
pub const CALLOUT_PAD_X: f32 = render::CALLOUT_PADDING.left;
pub const CALLOUT_PAD_Y: f32 = render::CALLOUT_PADDING.top;
pub const CALLOUT_GAP: f32 = render::CALLOUT_GAP;
pub const CALLOUT_ICON_GAP: f32 = render::CALLOUT_ICON_GAP;
pub const QUOTE_RULE: f32 = render::QUOTE_RULE;
/// `task_checkbox`.
pub const TASK_BOX: f32 = render::TASK_BOX;
/// `render_block` CodeBlock: the box's padding inside its 1 px border.
pub const CODE_PAD_X: f32 = render::CODE_PADDING.left;
pub const CODE_PAD_Y: f32 = render::CODE_PADDING.top;
/// The right padding keeps every line clear of the copy button.
pub const CODE_PAD_RIGHT: f32 = render::CODE_PADDING.right;
pub const CODE_LINE_HEIGHT: f32 = render::CODE_LINE_HEIGHT;
const CJK_LINE_HEIGHT_SCALE: f32 = render::CJK_LINE_HEIGHT_SCALE;

/// Colors the surface draws with.
#[derive(Clone, Copy, Debug)]
pub struct SurfaceStyle {
    pub fg: Color,
    pub muted: Color,
    pub accent: Color,
    pub accent_fg: Color,
    pub chip: Color,
    /// Behind marked text.
    pub mark: Color,
    pub selection: Color,
    pub match_bg: Color,
    pub match_current_bg: Color,
    pub embed_tint: Color,
    pub scrollbar: Color,
    pub code_bg: Color,
    pub code_border: Color,
    /// The reader's table frame and rules, header fill and body fill.
    pub table_border: Color,
    pub table_header_bg: Color,
    pub table_bg: Color,
    /// Marks beside new and removed text, and the tint on new words.
    pub added: Color,
    pub removed: Color,
    pub added_tint: Color,
    /// For the syntax colours of code rows (`render::style_color`).
    pub pal: Palette,
    pub typ: Typography,
}

impl SurfaceStyle {
    pub fn of(pal: &Palette, typ: &Typography) -> Self {
        Self {
            fg: pal.fg,
            muted: pal.muted,
            accent: pal.accent,
            accent_fg: pal.accent_fg,
            chip: pal.chip(),
            mark: render::mark_color(pal),
            selection: pal.selection,
            match_bg: pal.match_bg,
            match_current_bg: pal.match_current_bg,
            embed_tint: Color {
                a: pal.selection.a.max(0.25),
                ..pal.selection
            },
            // The reader's scroller colour while it shows.
            scrollbar: pal.scroller_hover,
            code_bg: pal.code_bg,
            code_border: pal.code_border,
            table_border: pal.rule,
            table_header_bg: pal.surface_alt,
            table_bg: pal.surface,
            added: pal.added(),
            removed: pal.removed(),
            added_tint: pal.added_tint(),
            pal: *pal,
            typ: *typ,
        }
    }
}

pub(crate) fn ct_color(c: Color) -> ct::Color {
    let [r, g, b, a] = c.into_rgba8();
    ct::Color::rgba(r, g, b, a)
}

/// Font size and line height of a text row.
pub fn metrics(role: TextRole, text: &str, typ: &Typography) -> ct::Metrics {
    match role {
        TextRole::Heading(level) => {
            let size = typ.heading_size(level);
            ct::Metrics::new(size, size * crate::theme::HEADING_LINE_HEIGHT)
        }
        TextRole::Code => ct::Metrics::new(typ.code_size, typ.code_size * CODE_LINE_HEIGHT),
        // The reader's table cells keep Iced's default line height.
        TextRole::Table { .. } => {
            ct::Metrics::new(typ.body_size, typ.body_size * TABLE_LINE_HEIGHT)
        }
        TextRole::Paragraph => {
            let scale = if text.chars().any(render::is_cjk_fallback_char) {
                CJK_LINE_HEIGHT_SCALE
            } else {
                1.0
            };
            let size = typ.body_size;
            ct::Metrics::new(size, size * typ.line_height * scale)
        }
    }
}

/// Right inset of a row's content (quotes pad their right side).
pub fn inset_right(levels: &[Level]) -> f32 {
    let pad = |l: &Level| match l {
        Level::Quote => QUOTE_RIGHT,
        Level::Callout { .. } => CALLOUT_PAD_X,
        Level::Item { .. } => 0.0,
    };
    levels.iter().map(pad).sum()
}

/// Space the title of a callout leaves for its icon.
pub fn title_indent(row: &RowSpec, typ: &Typography) -> f32 {
    match row.title_icon() {
        Some(_) => typ.body_size + CALLOUT_ICON_GAP,
        None => 0.0,
    }
}

/// Padding above the first row, and below the last, of quotes in `levels`.
fn quote_pads(levels: &[Level]) -> f32 {
    let pad = |l: &Level| match l {
        Level::Quote => QUOTE_PAD_Y,
        Level::Callout { .. } => CALLOUT_PAD_Y,
        Level::Item { .. } => 0.0,
    };
    levels.iter().map(pad).sum()
}

/// Space between the bottom of `prev` and the top of `row`.
pub fn gap_above(prev: Option<&RowSpec>, row: &RowSpec, typ: &Typography) -> f32 {
    let (base, heading) = gap_above_parts(prev, row, typ);
    base + heading
}

/// Splits `gap_above` into `(outer_gap, heading_space_above)` so `View::layout_pass`
/// can associate `heading_space_above` with `row.height` in `f32`, matching how
/// Iced's `Container` + `Column` accumulate vertical positions.
pub fn gap_above_parts(prev: Option<&RowSpec>, row: &RowSpec, typ: &Typography) -> (f32, f32) {
    // A code row's text sits inside its box: the box's padding is part
    // of the space above it and below it.
    let pad_in = code_pad(row);
    let Some(prev) = prev else {
        // Like Notion, the document's first block gets no space above.
        return (quote_pads(&row.levels) + pad_in + block_air(row), 0.0);
    };
    let pad_in = pad_in + code_pad(prev);
    // The padding of each quote that ends, and of each new one.
    let common = row.shared_levels(prev);
    let pad = quote_pads(&prev.levels[common..]) + quote_pads(&row.levels[common..]);
    let base = match row.lead {
        Lead::Block => BLOCK_GAP + block_air(prev) + block_air(row),
        Lead::Item => ITEM_GAP,
        Lead::Quote => match common.checked_sub(1).map(|d| &row.levels[d]) {
            Some(Level::Callout { .. }) => CALLOUT_GAP,
            _ => QUOTE_GAP,
        },
        Lead::Inner => match prev.levels.last() {
            // Standalone edit tests represent multi-paragraph blockquotes with
            // `Lead::Inner` between paragraphs at identical quote nesting.
            Some(Level::Quote) if prev.levels == row.levels => QUOTE_GAP,
            _ => ITEM_GAP,
        },
    };
    let heading = match (row.lead, row.role()) {
        (Lead::Block, Some(TextRole::Heading(level))) if row.levels.is_empty() => {
            typ.heading_space_above(level)
        }
        _ => 0.0,
    };
    (base + pad + pad_in, heading)
}

/// Space the last row's boxes take below its content.
pub fn gap_below(row: &RowSpec) -> f32 {
    quote_pads(&row.levels) + code_pad(row) + block_air(row)
}

/// Space between a row's content and the end of its quote at `depth`: the
/// padding of that quote and those inside it, and of a code box.
pub fn quote_ends(row: &RowSpec, depth: usize) -> f32 {
    quote_pads(&row.levels[depth..]) + code_pad(row)
}

fn code_pad(row: &RowSpec) -> f32 {
    if row.is_code() {
        CODE_PAD_Y
    } else {
        0.0
    }
}

/// `virt::block_air` of the top-level block that holds `row`. An embedded
/// row is drawn by the reader's renderer, which adds its own.
fn block_air(row: &RowSpec) -> f32 {
    let framed = match row.levels.first() {
        Some(Level::Quote | Level::Callout { .. }) => true,
        Some(Level::Item { .. }) => false,
        None => matches!(row.role(), Some(TextRole::Code | TextRole::Table { .. })),
    };
    if framed {
        crate::virt::FRAMED_AIR
    } else {
        0.0
    }
}

/// A decoration of a shaped span, in row-local coordinates.
#[derive(Clone, Copy, Debug)]
pub enum Deco {
    /// Inline code chip, behind the text.
    Chip(Rectangle),
    /// Marked text, behind it.
    Mark(Rectangle),
    Underline(Rectangle),
    Strike(Rectangle),
}

/// A shaped text row.
pub struct Shaped {
    pub buffer: Arc<ct::Buffer>,
    pub height: f32,
    pub line_height: f32,
    pub decos: Vec<Deco>,
    /// Byte ranges of link runs.
    pub links: Vec<(Range<usize>, Arc<str>)>,
    /// The shown byte where each buffer line starts: one line, plus one
    /// per soft break.
    pub line_starts: Vec<usize>,
    /// The gaps beside inline code, in shown order.
    pub pads: Vec<Pad>,
    /// The formulas, in order.
    pub formulas: Vec<FormulaSpan>,
    /// Buffer lines kept from the previous shaping (code rows).
    pub reused: usize,
    /// Code rows: each buffer line's signature (`code_line_sig`).
    pub line_sigs: Vec<u64>,
    /// Table rows: the cells (`buffer` is then empty), and the grid.
    pub cells: Vec<CellShape>,
    pub grid: Option<TableGrid>,
}

/// One cell of a shaped table row.
pub struct CellShape {
    pub shaped: Shaped,
    /// Its first byte in the row's text, and its length.
    pub start: usize,
    pub len: usize,
    /// Its content's signature, its natural width (padding included,
    /// capped) and the width its text was wrapped at: a reshape keeps a
    /// cell whose three are unchanged.
    pub sig: u64,
    pub natural: f32,
    pub wrap: f32,
    /// Its text's top left, relative to the row's.
    pub origin: Point,
    pub row: usize,
    pub col: usize,
}

/// The grid of a shaped table row: column widths and row heights (the
/// reader's `AdaptiveTable` layout), without the 1 px rules.
#[derive(Clone, Debug, Default)]
pub struct TableGrid {
    pub cols: Vec<f32>,
    pub rows: Vec<f32>,
}

/// Line height of table cell text, as a share of its size (Iced's
/// default `LineHeight`, which the reader's cells keep).
pub const TABLE_LINE_HEIGHT: f32 = 1.3;

/// Width of the rule between two table rows.
pub const TABLE_RULE: f32 = 1.0;

impl Shaped {
    /// The cell holding row byte `byte` (a table row), if any.
    pub fn cell_at(&self, byte: usize) -> Option<&CellShape> {
        let k = self
            .cells
            .partition_point(|c| c.start <= byte)
            .checked_sub(1)?;
        self.cells.get(k)
    }

    /// The cell under row-local point `p` (a table row), if any.
    pub fn cell_under(&self, p: Point) -> Option<&CellShape> {
        let grid = self.grid.as_ref()?;
        let mut x = 0.0;
        let col = grid
            .cols
            .iter()
            .position(|w| {
                x += w;
                p.x < x
            })
            .unwrap_or(grid.cols.len().saturating_sub(1));
        let mut y = 0.0;
        let row = grid
            .rows
            .iter()
            .position(|h| {
                y += h + TABLE_RULE;
                p.y < y
            })
            .unwrap_or(grid.rows.len().saturating_sub(1));
        self.cells.iter().find(|c| c.row == row && c.col == col)
    }

    /// The cell in grid place (`row`, `col`).
    pub fn cell(&self, row: usize, col: usize) -> Option<&CellShape> {
        self.cells.iter().find(|c| c.row == row && c.col == col)
    }
}

/// A gap beside an inline code span (M1 trial, 2026-11-13). The shaped
/// text has [`PAD_CHAR`] there, so the gap wraps and hit-tests as a glyph,
/// but it has no byte in the row: both of its edges are row byte `row`.
/// One edge is inside the code (the box's inner edge), the other outside.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pad {
    /// The row byte of the code edge it sits at.
    pub row: usize,
    /// Its first byte in the shown text.
    pub shown: usize,
    /// Before the code (true) or after it.
    pub lead: bool,
    /// Not a gap: the reader's invisible [`render::FONT_CHANGE`], which
    /// has no width and joins the character before it.
    pub join: bool,
}

/// A formula: its bytes in the row and in the shown text, which differ. No
/// place inside it is a caret's.
#[derive(Clone, Debug, PartialEq)]
pub struct FormulaSpan {
    pub row: Range<usize>,
    pub shown: Range<usize>,
}

/// The gap character: a figure space does not break a line.
pub const PAD_CHAR: char = '\u{2007}';
const PAD_LEN: usize = PAD_CHAR.len_utf8();
const _: () = assert!(render::FONT_CHANGE.len_utf8() == PAD_LEN);
/// The width of a gap, in em of the row's font size: the box's inner
/// padding ([`CODE_INNER_EM`]) plus as much again outside the box.
pub const CODE_GAP_EM: f32 = 0.4;
/// How far the box reaches past the code's glyphs into each gap.
pub const CODE_INNER_EM: f32 = 0.2;
/// Font size of the gap glyph per em of gap: the figure space is a digit
/// wide in Inter (see `pad_width_is_the_gap`).
pub const PAD_SIZE_PER_EM: f32 = 1.0 / 0.592;

impl Shaped {
    /// The row byte of shown byte `shown`.
    fn row_of(&self, shown: usize) -> usize {
        let mut gaps = 0;
        for p in &self.pads {
            if p.shown + PAD_LEN <= shown {
                gaps += PAD_LEN;
            } else if p.shown < shown {
                return p.row;
            } else {
                break;
            }
        }
        // What stands in the row for the formulas before.
        let mut row_less = 0;
        for f in self.formulas.iter().take_while(|f| f.shown.start < shown) {
            if shown < f.shown.end {
                let first = shown - f.shown.start < f.shown.end - shown;
                return if first { f.row.start } else { f.row.end };
            }
            gaps += f.shown.len();
            row_less += f.row.len();
        }
        shown + row_less - gaps
    }

    /// The formula that `index` in buffer line `line` is inside of.
    pub fn formula_inside(&self, line: usize, index: usize) -> Option<&FormulaSpan> {
        let s = self.shown_abs(line, index);
        let inside = |f: &&FormulaSpan| f.shown.start < s && s < f.shown.end;
        self.formulas.iter().find(inside)
    }

    fn shown_abs(&self, line: usize, index: usize) -> usize {
        self.line_starts.get(line).copied().unwrap_or(0) + index
    }

    /// The row byte of `index` in buffer line `line`.
    pub fn byte(&self, line: usize, index: usize) -> usize {
        self.row_of(self.shown_abs(line, index))
    }

    /// At a gap's edge: whether `index` in buffer line `line` is the
    /// inside edge (true) or the outside one.
    pub fn side(&self, line: usize, index: usize) -> Option<bool> {
        let s = self.shown_abs(line, index);
        self.pads.iter().filter(|p| !p.join).find_map(|p| {
            if s == p.shown {
                Some(!p.lead)
            } else if s == p.shown + PAD_LEN {
                Some(p.lead)
            } else {
                None
            }
        })
    }

    /// Whether the glyph at `index` in buffer line `line` is a code gap.
    pub fn is_pad(&self, line: usize, index: usize) -> bool {
        let s = self.shown_abs(line, index);
        self.pads.iter().any(|p| p.shown == s)
    }

    /// The gap at row byte `byte`, if code starts or ends there.
    pub fn pad_at(&self, byte: usize) -> Option<&Pad> {
        self.pads.iter().find(|p| p.row == byte && !p.join)
    }

    /// The shown byte of row byte `byte`; at a gap, its inside or its
    /// outside edge.
    fn shown_of(&self, byte: usize, inside: bool) -> usize {
        let mut s = byte;
        let mut byte = byte;
        for f in self.formulas.iter().take_while(|f| f.row.start < byte) {
            if byte < f.row.end {
                s -= byte - f.row.start;
                byte = f.row.start;
                break;
            }
            s = s + f.shown.len() - f.row.len();
        }
        for p in &self.pads {
            if p.row < byte || (p.row == byte && (p.join || p.lead == inside)) {
                s += PAD_LEN;
            }
        }
        s
    }

    /// The buffer cursor of row byte `byte`, outside a code gap. A break's
    /// own byte is the end of the line it ends.
    pub fn cursor(&self, byte: usize, aff: ct::Affinity) -> ct::Cursor {
        self.cursor_side(byte, aff, false)
    }

    /// The buffer cursor of row byte `byte`, on the `inside` edge of a
    /// code gap there.
    pub fn cursor_side(&self, byte: usize, aff: ct::Affinity, inside: bool) -> ct::Cursor {
        let s = self.shown_of(byte, inside);
        let line = self
            .line_starts
            .partition_point(|&l| l <= s)
            .saturating_sub(1);
        ct::Cursor::new_with_affinity(line, s - self.line_starts[line], aff)
    }

    /// The gap glyph of `pad`: its line top, x, width and line height.
    pub fn pad_glyph(&self, pad: &Pad) -> Option<(f32, f32, f32, f32)> {
        self.buffer.layout_runs().find_map(|run| {
            let start = self.line_starts.get(run.line_i).copied()?;
            run.glyphs
                .iter()
                .find(|g| start + g.start == pad.shown)
                .map(|g| (run.line_top, g.x, g.w, run.line_height))
        })
    }
}

#[derive(Clone, Copy)]
struct SpanDeco {
    code: bool,
    mark: bool,
    underline: bool,
    strike: bool,
}

/// Shapes a text row at `width`. `prev` is the row's last shaping: a
/// code row keeps its unchanged lines, so a key in a long block shapes one
/// line (gate 3).
pub fn shape_with(
    fs: &mut ct::FontSystem,
    row: &RowSpec,
    width: f32,
    style: &SurfaceStyle,
    prev: Option<Shaped>,
) -> Option<Shaped> {
    if row.is_code() {
        return shape_code(fs, row, width, style, prev);
    }
    if let Some(cols) = row.table_cols() {
        return shape_table(fs, row, width, style, cols, prev);
    }
    shape(fs, row, width, style)
}

/// Shapes a table row as the reader lays a table out: each cell's natural
/// width (capped), the column bounds, the columns fitted to `width`, each
/// cell wrapped in its column, a row as tall as its tallest cell.
fn shape_table(
    fs: &mut ct::FontSystem,
    row: &RowSpec,
    width: f32,
    style: &SurfaceStyle,
    cols: usize,
    prev: Option<Shaped>,
) -> Option<Shaped> {
    let RowContent::Text {
        text, runs, aligns, ..
    } = &row.content
    else {
        return None;
    };
    let (pad_y, pad_x) = (
        render::TABLE_CELL_PADDING.top,
        render::TABLE_CELL_PADDING.left,
    );
    let mut bounds = Vec::new();
    let mut s = 0;
    for (k, b) in text.bytes().enumerate() {
        if b == super::rows::TABLE_SEP {
            bounds.push((s, k));
            s = k + 1;
        }
    }
    bounds.push((s, text.len()));
    let specs: Vec<RowSpec> = bounds
        .iter()
        .enumerate()
        .map(|(k, &(a, b))| {
            let mut out = Vec::new();
            let mut at = 0;
            for (len, st) in runs {
                let (x, y) = (at.max(a), (at + len).min(b));
                at += len;
                if x < y {
                    out.push((y - x, st.clone()));
                }
            }
            RowSpec {
                key: row.key,
                levels: Vec::new(),
                lead: Lead::Block,
                title: None,
                content: RowContent::Text {
                    role: TextRole::Table { cols: 1 },
                    text: text[a..b].to_string(),
                    runs: out,
                    breaks: Vec::new(),
                    aligns: aligns.get(k % cols).copied().into_iter().collect(),
                },
            }
        })
        .collect();
    // The previous shaping's cells by signature: a key shapes only the
    // cell it changed (gate 3).
    let mut pool: std::collections::HashMap<u64, Vec<CellShape>> = Default::default();
    for c in prev.map(|p| p.cells).unwrap_or_default() {
        pool.entry(c.sig).or_default().push(c);
    }
    let sigs: Vec<u64> = specs.iter().map(|sp| cell_sig(sp, style)).collect();
    let mut kept: Vec<Option<CellShape>> = sigs
        .iter()
        .map(|s| pool.get_mut(s).and_then(|v| v.pop()))
        .collect();
    let mut cell_natural = Vec::with_capacity(specs.len());
    let mut natural = vec![0.0f32; cols];
    for (k, sp) in specs.iter().enumerate() {
        let w = match &kept[k] {
            Some(c) => c.natural,
            None => {
                let s = shape(fs, sp, 1.0e6, style)?;
                let w = s.buffer.layout_runs().map(|r| r.line_w).fold(0.0, f32::max);
                (w + 2.0 * pad_x).min(render::MAX_COLUMN_WIDTH)
            }
        };
        cell_natural.push(w);
        natural[k % cols] = natural[k % cols].max(w);
    }
    for w in &mut natural {
        *w = w.clamp(render::MIN_COLUMN_WIDTH, render::MAX_COLUMN_WIDTH);
    }
    let col_w = render::fit_table_columns(&natural, width, 0.0, render::MIN_COLUMN_WIDTH);
    let nrows = specs.len().div_ceil(cols);
    let mut row_h = vec![0.0f32; nrows];
    let mut shaped = Vec::with_capacity(specs.len());
    let mut reused = 0;
    for (k, sp) in specs.iter().enumerate() {
        let wrap = (col_w[k % cols] - 2.0 * pad_x).max(1.0);
        let s = match kept[k].take().filter(|c| c.wrap == wrap) {
            Some(c) => {
                reused += 1;
                c.shaped
            }
            None => shape(fs, sp, wrap, style)?,
        };
        row_h[k / cols] = row_h[k / cols].max(s.height + 2.0 * pad_y);
        shaped.push(s);
    }
    let mut decos = Vec::new();
    let mut links = Vec::new();
    let mut cells = Vec::with_capacity(shaped.len());
    for (k, s) in shaped.into_iter().enumerate() {
        let (r, c) = (k / cols, k % cols);
        let x = col_w[..c].iter().sum::<f32>() + pad_x;
        let y = row_h[..r].iter().sum::<f32>() + r as f32 * TABLE_RULE + pad_y;
        let off = Vector::new(x, y);
        let start = bounds[k].0;
        decos.extend(s.decos.iter().map(|d| match *d {
            Deco::Chip(b) => Deco::Chip(b + off),
            Deco::Mark(b) => Deco::Mark(b + off),
            Deco::Underline(b) => Deco::Underline(b + off),
            Deco::Strike(b) => Deco::Strike(b + off),
        }));
        links.extend(
            s.links
                .iter()
                .map(|(rg, url)| (rg.start + start..rg.end + start, url.clone())),
        );
        cells.push(CellShape {
            shaped: s,
            start,
            len: bounds[k].1 - start,
            sig: sigs[k],
            natural: cell_natural[k],
            wrap: (col_w[c] - 2.0 * pad_x).max(1.0),
            origin: Point::new(x, y),
            row: r,
            col: c,
        });
    }
    let m = metrics(TextRole::Table { cols: 1 }, "", &style.typ);
    let height = row_h.iter().sum::<f32>() + nrows.saturating_sub(1) as f32 * TABLE_RULE;
    let line_height = cells
        .first()
        .map_or(m.line_height, |c| c.shaped.line_height);
    Some(Shaped {
        buffer: Arc::new(ct::Buffer::new_empty(m)),
        height,
        line_height,
        decos,
        links,
        line_starts: vec![0],
        pads: Vec::new(),
        formulas: Vec::new(),
        reused,
        line_sigs: Vec::new(),
        cells,
        grid: Some(TableGrid {
            cols: col_w,
            rows: row_h,
        }),
    })
}

/// The buffer line of code line `line` (`start` is its first byte in the
/// row), coloured from the row's runs as `render_block` colours a code
/// block: syntax colour per run, the CJK face for CJK text.
fn code_line(
    line: &str,
    start: usize,
    last: bool,
    runs: &[(usize, InlineStyle)],
    runs_at: usize,
    base: &ct::Attrs<'static>,
    style: &SurfaceStyle,
) -> ct::BufferLine {
    let mut attrs = ct::AttrsList::new(base);
    let end = start + line.len();
    let mut at = runs_at;
    for (len, st) in runs {
        let (rs, re) = (at, at + len);
        at = re;
        if rs >= end {
            break;
        }
        if re <= start {
            continue;
        }
        let (s, e) = (rs.max(start) - start, re.min(end) - start);
        let color = st
            .syntax
            .map_or(style.fg, |h| render::style_color(h, &style.pal));
        let mut off = s;
        render::for_text_runs(&line[s..e], |part, cjk| {
            let a = base.clone().color(ct_color(color));
            if !cjk {
                let range = off..off + part.len();
                off = range.end;
                if a != *base {
                    attrs.add_span(range, &a);
                }
                return;
            }
            for (seg, sc) in fonts::sc_segments(part) {
                let range = off..off + seg.len();
                off = range.end;
                let family = if sc {
                    fonts::CJK_SC_FAMILY
                } else {
                    fonts::CJK_FAMILY
                };
                attrs.add_span(range, &a.clone().family(ct::Family::Name(family)));
            }
        });
    }
    let ending = if last {
        ct::LineEnding::None
    } else {
        ct::LineEnding::Lf
    };
    ct::BufferLine::new(line, ending, attrs, ct::Shaping::Advanced)
}

/// The signature of code line `line`: what `code_line` builds it from.
fn code_line_sig(
    line: &str,
    start: usize,
    last: bool,
    runs: &[(usize, InlineStyle)],
    runs_at: usize,
    style: &SurfaceStyle,
) -> u64 {
    // The text is compared on its own (`shape_code`'s `same`), so the
    // signature covers the ending and the colour runs, with a fast mix:
    // it runs for every line of the block on every key (gate 3).
    let mut h = LineSig(line.len() as u64);
    h.add(u64::from(last));
    let end = start + line.len();
    let mut at = runs_at;
    for (len, st) in runs {
        let (rs, re) = (at, at + len);
        at = re;
        if rs >= end {
            break;
        }
        if re <= start {
            continue;
        }
        let color = st
            .syntax
            .map_or(style.fg, |h| render::style_color(h, &style.pal));
        h.add(((rs.max(start) - start) as u64) << 32 | (re.min(end) - start) as u64);
        h.add(u64::from(color.r.to_bits()) << 32 | u64::from(color.g.to_bits()));
        h.add(u64::from(color.b.to_bits()) << 32 | u64::from(color.a.to_bits()));
    }
    h.0
}

/// An FxHash-style mix for code line signatures: fast, not strong.
struct LineSig(u64);

impl LineSig {
    fn add(&mut self, v: u64) {
        self.0 = (self.0.rotate_left(5) ^ v).wrapping_mul(0x517c_c1b7_2722_0a95);
    }
}

/// Shapes a code row: one buffer line per code line, the unchanged ones
/// taken from `prev` with their shaping and layout.
fn shape_code(
    fs: &mut ct::FontSystem,
    row: &RowSpec,
    width: f32,
    style: &SurfaceStyle,
    prev: Option<Shaped>,
) -> Option<Shaped> {
    let RowContent::Text { text, runs, .. } = &row.content else {
        return None;
    };
    let m = metrics(TextRole::Code, text, &style.typ);
    let base = ct::Attrs::new()
        .family(ct::Family::Name(fonts::MONO_FAMILY))
        .metrics(m)
        .color(ct_color(style.fg));
    let width = width.max(40.0);
    // Each line's signature: its text, its ending and its colour runs. A
    // line whose signature matches the old line at the same place from the
    // start or from the end keeps the old buffer line with its shaping and
    // layout; only the lines between are built (gate 3).
    let count = text.split('\n').count();
    let mut lines: Vec<(&str, usize, usize, usize, u64)> = Vec::with_capacity(count);
    let (mut start, mut ri, mut rat) = (0, 0, 0);
    for (k, line) in text.split('\n').enumerate() {
        while ri < runs.len() && rat + runs[ri].0 <= start {
            rat += runs[ri].0;
            ri += 1;
        }
        let sig = code_line_sig(line, start, k + 1 == count, &runs[ri..], rat, style);
        lines.push((line, start, ri, rat, sig));
        start += line.len() + 1;
    }
    let line_starts: Vec<usize> = lines.iter().map(|l| l.1).collect();
    let sigs: Vec<u64> = lines.iter().map(|l| l.4).collect();
    let (mut old, old_sigs) = prev
        .and_then(|p| {
            let b = Arc::try_unwrap(p.buffer).unwrap_or_else(|a| (*a).clone());
            (b.size().0 == Some(width) && b.metrics() == m && p.line_sigs.len() == b.lines.len())
                .then_some((b.lines, p.line_sigs))
        })
        .unwrap_or_default();
    let same = |k: usize, o: usize| sigs[k] == old_sigs[o] && old[o].text() == lines[k].0;
    let max = lines.len().min(old.len());
    let head = (0..max).take_while(|&k| same(k, k)).count();
    let tail = (0..max - head)
        .take_while(|&k| same(lines.len() - 1 - k, old.len() - 1 - k))
        .count();
    let ol = old.len();
    let mut new: Vec<ct::BufferLine> = Vec::with_capacity(lines.len());
    new.extend(old.drain(..head));
    for (k, &(line, start, ri, rat, _)) in
        lines.iter().enumerate().take(lines.len() - tail).skip(head)
    {
        new.push(code_line(
            line,
            start,
            k + 1 == count,
            &runs[ri..],
            rat,
            &base,
            style,
        ));
    }
    new.extend(old.drain(ol - head - tail..));
    let mut buffer = ct::Buffer::new_empty(m);
    buffer.set_wrap(fs, ct::Wrap::WordOrGlyph);
    buffer.set_size(fs, Some(width), None);
    buffer.lines = new;
    buffer.shape_until_scroll(fs, false);
    let height = buffer
        .layout_runs()
        .map(|r| r.line_height)
        .sum::<f32>()
        .max(m.line_height);
    Some(Shaped {
        buffer: Arc::new(buffer),
        height,
        line_height: m.line_height,
        decos: Vec::new(),
        links: Vec::new(),
        line_starts,
        pads: Vec::new(),
        formulas: Vec::new(),
        reused: head + tail,
        line_sigs: sigs,
        cells: Vec::new(),
        grid: None,
    })
}

/// Shapes a text row at `width`.
pub fn shape(
    fs: &mut ct::FontSystem,
    row: &RowSpec,
    width: f32,
    style: &SurfaceStyle,
) -> Option<Shaped> {
    let RowContent::Text {
        role,
        text,
        runs,
        breaks,
        aligns,
    } = &row.content
    else {
        return None;
    };
    // A callout's title is bold and in the callout's colour.
    let titled = row.title_icon().map(|icon| SurfaceStyle {
        fg: render::callout_accent(icon, &style.pal),
        ..*style
    });
    let bold = titled.is_some();
    let style = titled.as_ref().unwrap_or(style);
    // A soft break is a one-byte space drawn as a line break, and a hard
    // break is a '\n' in the text (`doc::Rich::hard_breaks`): the shaped
    // text has '\n' at both and each starts a buffer line (see
    // `Shaped::cursor`). Each inline code span has a gap glyph on both
    // sides, which has no row byte (see `Pad`).
    let is_break = |b: usize| match text.as_bytes().get(b) {
        Some(b'\n') => true,
        Some(b' ') => breaks.contains(&b),
        _ => false,
    };
    let mut shown = String::with_capacity(text.len() + 8);
    // (shown range, run index or None for a gap)
    let mut parts: Vec<(Range<usize>, Option<usize>)> = Vec::new();
    let mut pads = Vec::new();
    let mut formulas = Vec::new();
    let mut line_starts = vec![0];
    let mut at = 0;
    let mut in_code = false;
    let push_pad = |shown: &mut String,
                    parts: &mut Vec<(Range<usize>, Option<usize>)>,
                    pads: &mut Vec<Pad>,
                    row: usize,
                    lead: bool| {
        pads.push(Pad {
            row,
            shown: shown.len(),
            lead,
            join: false,
        });
        let s = shown.len();
        shown.push(PAD_CHAR);
        parts.push((s..shown.len(), None));
    };
    for (i, (len, st)) in runs.iter().enumerate() {
        if st.code && !in_code {
            push_pad(&mut shown, &mut parts, &mut pads, at, true);
        } else if !st.code && in_code {
            push_pad(&mut shown, &mut parts, &mut pads, at, false);
        }
        in_code = st.code;
        // As `render::mark_font_changes_in_words`.
        let ascii = |c: Option<char>| c.is_some_and(|c| c.is_ascii_graphic());
        if i > 0
            && runs[i - 1].1.bold != st.bold
            && !matches!(role, TextRole::Code)
            && ascii(shown.chars().next_back())
            && ascii(text[at..].chars().next())
        {
            pads.push(Pad {
                row: at,
                shown: shown.len(),
                lead: false,
                join: true,
            });
            let s = shown.len();
            shown.push(render::FONT_CHANGE);
            parts.push((s..shown.len(), Some(i - 1)));
        }
        let s = shown.len();
        if let Some(f) = &st.math {
            shown.push_str(&f.shown);
            formulas.push(FormulaSpan {
                row: at..at + len,
                shown: s..shown.len(),
            });
            parts.push((s..shown.len(), Some(i)));
            at += len;
            continue;
        }
        for (j, c) in text[at..at + len].char_indices() {
            if is_break(at + j) {
                shown.push('\n');
                line_starts.push(shown.len());
            } else {
                shown.push(c);
            }
        }
        parts.push((s..shown.len(), Some(i)));
        at += len;
    }
    if in_code {
        push_pad(&mut shown, &mut parts, &mut pads, at, false);
    }
    let shown = shown;
    let m = metrics(*role, text, &style.typ);
    let base = ct::Attrs::new()
        .family(ct::Family::Name("Inter"))
        .metrics(m)
        .color(ct_color(style.fg));
    let pad_attrs = base.clone().metrics(ct::Metrics::new(
        m.font_size * CODE_GAP_EM * PAD_SIZE_PER_EM,
        m.line_height,
    ));
    let mut buffer = ct::Buffer::new(fs, m);
    buffer.set_wrap(fs, ct::Wrap::WordOrGlyph);
    buffer.set_size(fs, Some(width.max(40.0)), None);
    let mut spans: Vec<(&str, ct::Attrs<'static>)> = Vec::new();
    let mut span_decos: Vec<SpanDeco> = Vec::new();
    let mut links = Vec::new();
    let mut row_at = 0;
    for (range, run) in &parts {
        let part = &shown[range.clone()];
        let Some(i) = run else {
            spans.push((part, pad_attrs.clone().metadata(span_decos.len())));
            span_decos.push(SpanDeco {
                code: false,
                mark: false,
                underline: false,
                strike: false,
            });
            continue;
        };
        let (len, st) = &runs[*i];
        if !part.starts_with(render::FONT_CHANGE) {
            if let Some(url) = &st.link {
                links.push((row_at..row_at + len, url.clone()));
            }
            row_at += len;
        }
        let heading = matches!(role, TextRole::Heading(_));
        let own = bold.then(|| InlineStyle { bold, ..st.clone() });
        let st = own.as_ref().unwrap_or(st);
        push_runs(
            part,
            heading,
            st,
            (&base, m),
            style,
            &mut spans,
            &mut span_decos,
        );
    }
    if spans.is_empty() {
        buffer.set_text(fs, "", &base, ct::Shaping::Advanced, None);
    } else {
        let align = match aligns.first() {
            Some(Align::Center) => Some(ct::Align::Center),
            Some(Align::Right) => Some(ct::Align::Right),
            _ => None,
        };
        buffer.set_rich_text(fs, spans, &base, ct::Shaping::Advanced, align);
    }
    buffer.shape_until_scroll(fs, false);
    let height = buffer
        .layout_runs()
        .map(|r| r.line_height)
        .sum::<f32>()
        .max(m.line_height);
    let decos = decorations(&buffer, &span_decos, m);
    Some(Shaped {
        buffer: Arc::new(buffer),
        height,
        line_height: m.line_height,
        decos,
        links,
        line_starts,
        pads,
        formulas,
        reused: 0,
        line_sigs: Vec::new(),
        cells: Vec::new(),
        grid: None,
    })
}

/// The signature of a table cell's content: its text, its runs' styles
/// and the body size.
fn cell_sig(sp: &RowSpec, style: &SurfaceStyle) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    if let RowContent::Text {
        text, runs, aligns, ..
    } = &sp.content
    {
        text.hash(&mut h);
        for a in aligns {
            (*a as u8).hash(&mut h);
        }
        for (len, st) in runs {
            (len, st.bold, st.italic, st.strike, st.code, st.highlight).hash(&mut h);
            st.link.as_deref().hash(&mut h);
            st.math.hash(&mut h);
        }
    }
    style.typ.body_size.to_bits().hash(&mut h);
    h.finish()
}

/// Splits one styled run by script, as `render::push_styled_runs` does.
fn push_runs<'a>(
    part: &'a str,
    heading: bool,
    st: &InlineStyle,
    (base, m): (&ct::Attrs<'static>, ct::Metrics),
    style: &SurfaceStyle,
    spans: &mut Vec<(&'a str, ct::Attrs<'static>)>,
    decos: &mut Vec<SpanDeco>,
) {
    let attrs = |family: ct::Family<'static>, cjk: bool, idx: usize| {
        let mut a = base.clone().family(family).metadata(idx);
        if st.bold || (heading && cjk && !st.code) {
            a = a.weight(ct::Weight::BOLD);
        } else if heading && !st.code {
            a = a.weight(ct::Weight::SEMIBOLD);
        }
        // No bundled face has an italic, so the rasterizer slants the
        // glyphs (spec 4.4). The flag takes no part in font matching, so a
        // CJK run keeps its CJK face.
        if st.italic {
            a = a.cache_key_flags(ct::CacheKeyFlags::FAKE_ITALIC);
        }
        let color = if st.link.is_some() {
            style.accent
        } else {
            style.fg
        };
        a.color(ct_color(color))
    };
    let deco = SpanDeco {
        code: st.code,
        mark: st.highlight && !st.code,
        underline: st.link.is_some(),
        strike: st.strike,
    };
    if st.math.is_some() {
        for (run, body) in render::math_runs(part) {
            let family = if body { "Inter" } else { fonts::MATH_FAMILY };
            let mut a = attrs(ct::Family::Name(family), false, decos.len());
            if !body {
                a = a.metrics(ct::Metrics::new(
                    m.font_size * render::MATH_SCALE,
                    m.line_height,
                ));
            }
            spans.push((run, a));
            decos.push(deco);
        }
        return;
    }
    let mut push = |s: &'a str, family: &'static str, cjk: bool| {
        spans.push((s, attrs(ct::Family::Name(family), cjk, decos.len())));
        decos.push(deco);
    };
    render::for_text_runs(part, |run, cjk| {
        if cjk {
            for (seg, face) in fonts::cjk_segments(run) {
                push(seg, face.family(), true);
            }
        } else if st.code {
            push(run, fonts::MONO_FAMILY, false);
        } else {
            push(run, "Inter", false);
        }
    });
}

/// Span regions per metadata index, as `iced_graphics` `span_bounds` does.
fn decorations(buffer: &ct::Buffer, span_decos: &[SpanDeco], m: ct::Metrics) -> Vec<Deco> {
    let mut out = Vec::new();
    if !span_decos
        .iter()
        .any(|d| d.code || d.mark || d.underline || d.strike)
    {
        return out;
    }
    for run in buffer.layout_runs() {
        let mut current: Option<(usize, Rectangle)> = None;
        let flush = |cur: Option<(usize, Rectangle)>, out: &mut Vec<Deco>| {
            let Some((idx, r)) = cur else { return };
            let Some(d) = span_decos.get(idx) else { return };
            let size = m.font_size;
            let baseline = r.y + size + (r.height - size) / 2.0;
            if d.underline {
                out.push(Deco::Underline(Rectangle::new(
                    Point::new(r.x, baseline - size * 0.08),
                    Size::new(r.width, 1.0),
                )));
            }
            if d.strike {
                out.push(Deco::Strike(Rectangle::new(
                    Point::new(r.x, baseline - size / 2.0),
                    Size::new(r.width, 1.0),
                )));
            }
        };
        // One box per code stretch on the line, whatever fonts it has,
        // reaching into the gaps beside it (M1 trial, 2026-11-13).
        let mut chip: Option<Rectangle> = None;
        let inner = m.font_size * CODE_INNER_EM;
        let flush_chip = |chip: Option<Rectangle>, out: &mut Vec<Deco>| {
            if let Some(r) = chip {
                out.push(Deco::Chip(Rectangle::new(
                    Point::new(r.x - inner, r.y + render::CHIP_INSET_Y),
                    Size::new(r.width + 2.0 * inner, r.height - 2.0 * render::CHIP_INSET_Y),
                )));
            }
        };
        // One box per marked stretch too, over its style changes.
        let mut mark: Option<Rectangle> = None;
        for g in run.glyphs {
            let rect = Rectangle::new(
                Point::new(g.x, run.line_top + g.y),
                Size::new(g.w, g.line_height_opt.unwrap_or(run.line_height)),
            );
            if span_decos.get(g.metadata).is_some_and(|d| d.mark) {
                match &mut mark {
                    Some(r) => r.width = rect.x + rect.width - r.x,
                    None => mark = Some(rect),
                }
            } else {
                out.extend(mark.take().map(Deco::Mark));
            }
            if span_decos.get(g.metadata).is_some_and(|d| d.code) {
                match &mut chip {
                    Some(r) => r.width = rect.x + rect.width - r.x,
                    None => chip = Some(rect),
                }
            } else {
                flush_chip(chip.take(), &mut out);
            }
            match &mut current {
                Some((idx, r)) if *idx == g.metadata => r.width = rect.x + rect.width - r.x,
                _ => {
                    flush(current.take(), &mut out);
                    current = Some((g.metadata, rect));
                }
            }
        }
        flush(current, &mut out);
        flush_chip(chip, &mut out);
        out.extend(mark.map(Deco::Mark));
    }
    out
}

/// Indent of one list level whose longest number has `digits` digits: the
/// reader's marker column.
pub fn item_indent(digits: u8, body_size: f32) -> f32 {
    render::marker_width(f32::from(digits), body_size)
}

/// The marker of a list item and where it sits, relative to the row's
/// content origin.
pub fn marker_label(marker: Marker) -> Option<String> {
    match marker {
        Marker::Bullet => Some("•".into()),
        Marker::Number(n) => Some(format!("{n}.")),
        Marker::Task(_) => None,
    }
}
