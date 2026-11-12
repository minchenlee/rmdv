//! Shaping of text rows with the reader's text rules, and the row geometry
//! (indentation, gaps) that makes the surface look like the reader.
//!
//! Font choice follows `render::make_span` and `render::for_text_runs`:
//! `Inter` for Latin text, [`fonts::CJK_FAMILY`] for CJK runs,
//! [`fonts::PUNCT_FAMILY`] for squeezed CJK punctuation, the monospace family
//! for inline code. Sizes and line heights follow `render::render_block`.

use super::rows::{InlineStyle, Lead, Level, Marker, RowContent, RowSpec, TextRole};
use crate::fonts;
use crate::render;
use crate::theme::{Palette, Typography};
use iced::advanced::graphics::text::cosmic_text as ct;
use iced::{Color, Point, Rectangle, Size};
use std::ops::Range;
use std::sync::Arc;

/// Reader constants the surface must match (see `render.rs`).
pub const BLOCK_GAP: f32 = crate::virt::BLOCK_GAP_PX;
/// `render_list`: marker column 28 px plus row spacing 6 px.
pub const ITEM_INDENT: f32 = 34.0;
pub const ITEM_MARKER_W: f32 = 28.0;
/// `render_list`: spacing between items, and between blocks of one item.
pub const ITEM_GAP: f32 = 8.0;
pub const ITEM_INNER_GAP: f32 = 6.0;
/// `render_block` Blockquote: padding left 17, top/bottom 2; rule 1.5 px.
pub const QUOTE_INDENT: f32 = 17.0;
pub const QUOTE_RIGHT: f32 = 14.0;
pub const QUOTE_PAD_Y: f32 = 2.0;
pub const QUOTE_GAP: f32 = 8.0;
pub const QUOTE_RULE: f32 = 1.5;
/// `task_checkbox`.
pub const TASK_BOX: f32 = 14.0;
/// `render.rs` CJK_LINE_HEIGHT_SCALE.
const CJK_LINE_HEIGHT_SCALE: f32 = 1.75 / 1.5;

/// Colors the surface draws with.
#[derive(Clone, Copy, Debug)]
pub struct SurfaceStyle {
    pub fg: Color,
    pub muted: Color,
    pub accent: Color,
    pub accent_fg: Color,
    pub chip: Color,
    pub selection: Color,
    pub match_bg: Color,
    pub match_current_bg: Color,
    pub embed_tint: Color,
    pub scrollbar: Color,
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
            selection: pal.selection,
            match_bg: pal.match_bg,
            match_current_bg: pal.match_current_bg,
            embed_tint: Color {
                a: pal.selection.a.max(0.25),
                ..pal.selection
            },
            // The reader's scroller colour while it shows.
            scrollbar: pal.scroller_hover,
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

/// Left edge of a row's content, relative to the reading column.
pub fn indent(levels: &[Level]) -> f32 {
    levels
        .iter()
        .map(|l| match l {
            Level::Quote => QUOTE_INDENT,
            Level::Item { .. } => ITEM_INDENT,
        })
        .sum()
}

/// Right inset of a row's content (quotes pad their right side).
pub fn inset_right(levels: &[Level]) -> f32 {
    levels.iter().filter(|l| **l == Level::Quote).count() as f32 * QUOTE_RIGHT
}

fn quote_depth(levels: &[Level]) -> usize {
    levels.iter().filter(|l| **l == Level::Quote).count()
}

/// Space between the bottom of `prev` and the top of `row`.
pub fn gap_above(prev: Option<&RowSpec>, row: &RowSpec, typ: &Typography) -> f32 {
    let Some(prev) = prev else {
        // Like Notion, the document's first block gets no space above.
        return quote_depth(&row.levels) as f32 * QUOTE_PAD_Y;
    };
    // Quote padding: 2 px closes each quote that ends, 2 px opens each new one.
    let common = prev
        .levels
        .iter()
        .zip(&row.levels)
        .take_while(|(a, b)| a == b && row.lead != Lead::Block)
        .count();
    let closed = quote_depth(&prev.levels[common.min(prev.levels.len())..]);
    let opened = quote_depth(&row.levels[common.min(row.levels.len())..]);
    let pad = (closed + opened) as f32 * QUOTE_PAD_Y;
    let base = match row.lead {
        Lead::Block => BLOCK_GAP,
        Lead::Item => ITEM_GAP,
        Lead::Inner => match row.levels.last() {
            Some(Level::Quote) => QUOTE_GAP,
            _ => ITEM_INNER_GAP,
        },
    };
    let heading = match (row.lead, row.role()) {
        (Lead::Block, Some(TextRole::Heading(level))) => typ.heading_space_above(level),
        _ => 0.0,
    };
    base + pad + heading
}

/// A decoration of a shaped span, in row-local coordinates.
#[derive(Clone, Copy, Debug)]
pub enum Deco {
    /// Inline code chip, behind the text.
    Chip(Rectangle),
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
    /// The row byte where each buffer line starts: one line, plus one
    /// per soft break.
    pub line_starts: Vec<usize>,
}

impl Shaped {
    /// The row byte of `index` in buffer line `line`.
    pub fn byte(&self, line: usize, index: usize) -> usize {
        self.line_starts.get(line).copied().unwrap_or(0) + index
    }

    /// The buffer cursor of row byte `byte`. A break's own byte is the end
    /// of the line it ends.
    pub fn cursor(&self, byte: usize, aff: ct::Affinity) -> ct::Cursor {
        let line = self
            .line_starts
            .partition_point(|&s| s <= byte)
            .saturating_sub(1);
        ct::Cursor::new_with_affinity(line, byte - self.line_starts[line], aff)
    }
}

#[derive(Clone, Copy)]
struct SpanDeco {
    code: bool,
    underline: bool,
    strike: bool,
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
    } = &row.content
    else {
        return None;
    };
    // A soft break is a one-byte space drawn as a line break: the shaped
    // text has '\n' there, so byte offsets do not move, but each break
    // starts a buffer line (see `Shaped::cursor`).
    let broken;
    let shown: &str = if breaks.is_empty() {
        text
    } else {
        let mut bytes = text.clone().into_bytes();
        for &b in breaks {
            if bytes.get(b) == Some(&b' ') {
                bytes[b] = b'\n';
            }
        }
        broken = String::from_utf8(bytes).expect("a space swapped for a newline");
        &broken
    };
    let mut line_starts = vec![0];
    line_starts.extend(
        breaks
            .iter()
            .filter(|&&b| text.as_bytes().get(b) == Some(&b' '))
            .map(|b| b + 1),
    );
    let m = metrics(*role, text, &style.typ);
    let base = ct::Attrs::new()
        .family(ct::Family::Name("Inter"))
        .metrics(m)
        .color(ct_color(style.fg));
    let mut buffer = ct::Buffer::new(fs, m);
    buffer.set_wrap(fs, ct::Wrap::WordOrGlyph);
    buffer.set_size(fs, Some(width.max(40.0)), None);
    let mut spans: Vec<(&str, ct::Attrs<'static>)> = Vec::new();
    let mut span_decos: Vec<SpanDeco> = Vec::new();
    let mut links = Vec::new();
    let mut at = 0;
    for (len, st) in runs {
        let part = &shown[at..at + len];
        if let Some(url) = &st.link {
            links.push((at..at + len, url.clone()));
        }
        at += len;
        push_runs(part, st, &base, style, &mut spans, &mut span_decos);
    }
    if spans.is_empty() {
        buffer.set_text(fs, "", &base, ct::Shaping::Advanced, None);
    } else {
        buffer.set_rich_text(fs, spans, &base, ct::Shaping::Advanced, None);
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
    })
}

/// Splits one styled run by script, as `render::push_styled_runs` does.
fn push_runs<'a>(
    part: &'a str,
    st: &InlineStyle,
    base: &ct::Attrs<'static>,
    style: &SurfaceStyle,
    spans: &mut Vec<(&'a str, ct::Attrs<'static>)>,
    decos: &mut Vec<SpanDeco>,
) {
    let attrs = |family: ct::Family<'static>, idx: usize| {
        let mut a = base.clone().family(family).metadata(idx);
        if st.bold {
            a = a.weight(ct::Weight::BOLD);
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
        underline: st.link.is_some(),
        strike: st.strike,
    };
    let mut push = |s: &'a str, family: ct::Family<'static>| {
        spans.push((s, attrs(family, decos.len())));
        decos.push(deco);
    };
    render::for_text_runs(part, |run, cjk| {
        if cjk {
            for (seg, narrow) in fonts::squeeze_segments(run) {
                let family = if narrow {
                    fonts::PUNCT_FAMILY
                } else {
                    fonts::CJK_FAMILY
                };
                push(seg, ct::Family::Name(family));
            }
        } else if st.code {
            push(run, ct::Family::Monospace);
        } else {
            push(run, ct::Family::Name("Inter"));
        }
    });
}

/// Span regions per metadata index, as `iced_graphics` `span_bounds` does.
fn decorations(buffer: &ct::Buffer, span_decos: &[SpanDeco], m: ct::Metrics) -> Vec<Deco> {
    let mut out = Vec::new();
    if !span_decos.iter().any(|d| d.code || d.underline || d.strike) {
        return out;
    }
    for run in buffer.layout_runs() {
        let mut current: Option<(usize, Rectangle)> = None;
        let flush = |cur: Option<(usize, Rectangle)>, out: &mut Vec<Deco>| {
            let Some((idx, r)) = cur else { return };
            let Some(d) = span_decos.get(idx) else { return };
            let size = m.font_size;
            let baseline = r.y + size + (r.height - size) / 2.0;
            if d.code {
                out.push(Deco::Chip(r));
            }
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
        for g in run.glyphs {
            let rect = Rectangle::new(
                Point::new(g.x, run.line_top + g.y),
                Size::new(g.w, g.line_height_opt.unwrap_or(run.line_height)),
            );
            match &mut current {
                Some((idx, r)) if *idx == g.metadata => r.width = rect.x + rect.width - r.x,
                _ => {
                    flush(current.take(), &mut out);
                    current = Some((g.metadata, rect));
                }
            }
        }
        flush(current, &mut out);
    }
    out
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
