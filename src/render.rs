use crate::app::{ImageCache, ImageState, Message, ReaderTarget};
use crate::ast::{Align, Block, BlockId, Inline, InlineTag, ListItem};
use crate::diagram::{DiagramCache, DiagramState};
use crate::icon::ic;
use crate::keyed_body::{KeyedBody, RowKey};
use crate::row_window::{Band, RowColumn};
use crate::select_scope::TargetMark;
use crate::theme::{Palette, Typography};
use iced::advanced::widget::{tree, Operation, Tree, Widget};
use iced::advanced::{layout, mouse, overlay, renderer, Clipboard, Layout, Shell};
use iced::widget::{
    container, image as image_widget, mouse_area, row, scrollable, span, stack, svg as svg_widget,
    text, tooltip, Column, Row, Space,
};
use iced::{Background, Element, Event, Length, Padding, Rectangle, Size, Vector};
use std::cell::{Cell, RefCell};
use std::path::Path;
use std::rc::Rc;

pub fn block_anchor_id(id: BlockId) -> iced::widget::Id {
    iced::widget::Id::from(format!("block-anchor-{}", id.0))
}

#[derive(Clone, Default)]
pub struct Highlight {
    pub query: String,
    pub current_block: Option<usize>,
    pub current_in_block: usize,
}

/// How wide `render` lets its content column grow.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReadingWidth {
    /// Main reading area: capped at the reading column (`READING_MAX_PX`).
    Capped,
    /// Side panels: fill whatever width the panel gives.
    Fill,
}

const READING_MAX: f32 = crate::theme::READING_MAX_PX;

fn reading_max_width(width: ReadingWidth) -> f32 {
    match width {
        ReadingWidth::Capped => READING_MAX,
        ReadingWidth::Fill => f32::INFINITY,
    }
}

pub fn render<'a>(
    blocks: &'a [(BlockId, Block)],
    pal: &Palette,
    typ: &Typography,
    hl: &Highlight,
    virt: Option<&crate::virt::VirtWindow>,
    image_cache: &'a ImageCache,
    current_file: Option<&'a Path>,
    folded: &'a std::collections::HashSet<BlockId>,
    hovered_heading: Option<BlockId>,
    diagram_cache: &'a DiagramCache,
    diagram_theme_id: u32,
    keyed_widget_reuse: bool,
    keyed_widget_generation: (u64, u64),
    recently_scrolled: bool,
    reading_width: ReadingWidth,
    copied: Option<usize>,
    broken_links: Option<&'a std::collections::HashSet<String>>,
) -> Element<'a, Message> {
    let img_ctx = ImgCtx {
        cache: image_cache,
        current_file,
        diagram_cache,
        diagram_theme_id,
        recently_scrolled,
        copied,
        toggled: Some(folded),
        broken_links,
        long: Some(LongRows {
            in_reader: virt.is_some() && keyed_widget_reuse,
        }),
    };
    // Which blocks to materialize: the precomputed fold-aware window (body
    // view; built in `App::update`, never here), or the full fold-aware list
    // (mindmap panel, small docs). Spacers stand in for off-window blocks so
    // scrollbar geometry matches `VirtWindow`'s prefix sums.
    let local_display: Vec<usize>;
    let (display, (start, end)) = match virt {
        Some(w) => (w.display.as_slice(), w.range),
        None => {
            local_display = crate::virt::display_list(blocks, folded);
            let n = local_display.len();
            (local_display.as_slice(), (0, n))
        }
    };
    // Rows are always wrapped in `KeyedBody`. Normal document callers retain
    // state by BlockId; preview callers use fresh-diff mode, which clears the
    // inner child trees only when this materialized range/document namespace
    // changes. That keeps the tag-checked boundary while avoiding state reuse
    // across rapid preview transitions.
    let mut keys: Vec<RowKey> = Vec::with_capacity(end - start + 2);
    let mut col = Column::with_capacity(end - start + 2).spacing(crate::virt::BLOCK_GAP_PX);
    if let Some(h) = virt.and_then(|w| w.top_spacer()) {
        keys.push(RowKey::TopSpacer);
        col = col.push(Space::new().height(h));
    }
    let first = start.min(display.len());
    for (dpos, &idx) in (first..).zip(&display[first..end.min(display.len())]) {
        let (id, b) = &blocks[idx];
        let local = if hl.current_block == Some(idx) {
            Some(hl.current_in_block)
        } else {
            None
        };
        let el: Element<'a, Message> = if let Block::Heading { level, .. } = b {
            let is_folded = folded.contains(id);
            let show_chev = is_folded || hovered_heading == Some(*id);
            // Like Notion, the document's first block gets no space above.
            let space_above = if dpos == 0 {
                0.0
            } else {
                typ.heading_space_above(*level)
            };
            let id = *id;
            TargetMark::new(
                move || ReaderTarget::Heading(id),
                render_heading_with_chevron(
                    id,
                    b,
                    pal,
                    typ,
                    &hl.query,
                    local,
                    is_folded,
                    show_chev,
                    space_above,
                    broken_links,
                ),
            )
            .into()
        } else {
            // Inside the anchored container, so measured heights include it.
            container(render_block(b, pal, typ, &hl.query, local, &img_ctx))
                .padding(Padding::from([crate::virt::block_air(b), 0.0]))
                .id(block_anchor_id(*id))
                .into()
        };
        keys.push(RowKey::Block(id.0));
        col = col.push(crate::select_scope::BlockMark::new(idx, el));
    }
    if let Some(h) = virt.and_then(|w| w.bottom_spacer()) {
        keys.push(RowKey::BottomSpacer);
        col = col.push(Space::new().height(h));
    }

    // Reading column cap: READING_MAX_PX (theme.rs).
    let _ = typ.measure_ch;
    let body: Element<'a, Message> = if keyed_widget_reuse {
        KeyedBody::new(keys, col).into()
    } else {
        KeyedBody::new_fresh(keys, col, keyed_widget_generation).into()
    };
    container(crate::select_scope::SelectScope::new(blocks, folded, body))
        .max_width(reading_max_width(reading_width))
        .into()
}

/// Line height of code blocks: a little open, so long listings stay legible.
pub(crate) const CODE_LINE_HEIGHT: f32 = 1.45;

/// Space between a code block's frame and its text. The right side keeps
/// every line clear of the copy button.
pub(crate) const CODE_PADDING: Padding = Padding {
    top: 12.0,
    right: COPY_BUTTON_CLEARANCE,
    bottom: 12.0,
    left: 16.0,
};

/// Space around a quote's blocks, between them, and the width of the rule
/// on its left edge.
pub(crate) const QUOTE_PADDING: Padding = Padding {
    top: 2.0,
    right: 14.0,
    bottom: 2.0,
    left: 17.0,
};
pub(crate) const QUOTE_GAP: f32 = 8.0;
pub(crate) const QUOTE_RULE: f32 = 3.0;

/// How far an inline code chip stays inside its line, so chips on two
/// lines stay apart.
pub(crate) const CHIP_INSET_Y: f32 = 1.5;

/// Side of the square that a heading's fold chevron answers clicks in.
const FOLD_CHEVRON_HIT: f32 = 24.0;

pub(crate) fn render_heading_with_chevron<'a>(
    id: BlockId,
    b: &'a Block,
    pal: &Palette,
    typ: &Typography,
    query: &str,
    current_in_block: Option<usize>,
    folded: bool,
    visible: bool,
    space_above: f32,
    broken_links: Option<&'a std::collections::HashSet<String>>,
) -> Element<'a, Message> {
    let cache = EMPTY_IMG_CACHE.get_or_init(ImageCache::default);
    let dcache = EMPTY_DIAGRAM_CACHE.get_or_init(|| DiagramCache::new(1));
    let img = ImgCtx {
        cache,
        current_file: None,
        diagram_cache: dcache,
        diagram_theme_id: 0,
        recently_scrolled: false,
        copied: None,
        toggled: None,
        broken_links,
        long: None,
    };
    let head = render_block(b, pal, typ, query, current_in_block, &img);
    let glyph = if folded {
        crate::icon::ic::CHEVRON_RIGHT
    } else {
        crate::icon::ic::CHEVRON_DOWN
    };
    let color = if visible {
        pal.muted
    } else {
        iced::Color::TRANSPARENT
    };
    // Only the chevron folds; the rest of the row is text to select.
    let chev = mouse_area(
        container(crate::icon::glyph(glyph, 14.0, color))
            .center_x(Length::Fixed(FOLD_CHEVRON_HIT))
            .center_y(Length::Fixed(FOLD_CHEVRON_HIT)),
    )
    .interaction(iced::mouse::Interaction::Pointer)
    .on_press(Message::ToggleFold(id));
    let action = if folded {
        "Expand section"
    } else {
        "Collapse section"
    };
    let chev = crate::app::reader_tip(chev, action, tooltip::Position::Left, *pal);
    let chev_layer = container(chev)
        .width(Length::Fill)
        .height(Length::Fill)
        .align_x(iced::alignment::Horizontal::Right)
        .align_y(iced::alignment::Vertical::Center);
    let stacked = stack![container(head).width(Length::Fill), chev_layer];
    container(
        mouse_area(stacked)
            .on_enter(Message::HeadingHoverEnter(id))
            .on_exit(Message::HeadingHoverExit(id)),
    )
    // Inside the anchored container, so measured heights include the space.
    .padding(Padding {
        top: space_above,
        ..Padding::ZERO
    })
    .id(block_anchor_id(id))
    .into()
}

static EMPTY_IMG_CACHE: std::sync::OnceLock<ImageCache> = std::sync::OnceLock::new();
static EMPTY_DIAGRAM_CACHE: std::sync::OnceLock<DiagramCache> = std::sync::OnceLock::new();

pub fn data_view<'a>(
    code: &'a str,
    _spans: &'a [crate::ast::HlSpan],
    pal: &Palette,
    typ: &Typography,
) -> Element<'a, Message> {
    let lang = detect_data_lang(code);
    let colored = colorize_data(lang, code, pal);
    let mut out: Vec<RtSpan<'a>> = Vec::new();
    for (range, color) in colored {
        let slice = &code[range];
        out.push(
            span(slice)
                .color(color)
                .font(iced::Font::with_name("JetBrains Mono"))
                .size(typ.code_size)
                .line_height(iced::widget::text::LineHeight::Relative(DATA_LINE_HEIGHT)),
        );
    }
    container(rich_text_links(out, TextFills::of(pal)))
        .padding(Padding::from([28, 32]))
        .width(Length::Fill)
        .into()
}

/// Colored pieces of a data file, in order and covering all of its text.
pub type DataColors = Rc<[(std::ops::Range<usize>, iced::Color)]>;

pub fn data_colors(code: &str, pal: &Palette) -> DataColors {
    colorize_data(detect_data_lang(code), code, pal).into()
}

/// [`data_colors`] of code whose colors are known already.
pub fn code_colors(code: &str, spans: &[crate::ast::HlSpan], pal: &Palette) -> DataColors {
    let mut out = Vec::with_capacity(spans.len() * 2 + 1);
    let mut at = 0;
    for s in spans {
        let (start, end) = (s.range.start, s.range.end);
        // A name inside a longer match keeps the longer one's color.
        if start < at || end > code.len() || start == end {
            continue;
        }
        if start > at {
            out.push((at..start, pal.fg));
        }
        out.push((start..end, style_color(s.style, pal)));
        at = end;
    }
    if at < code.len() {
        out.push((at..code.len(), pal.fg));
    }
    out.into()
}

/// [`data_view`] of an open data file, whose colors are worked out once. A
/// long file lays out only the lines near the viewport. `blocks` is the
/// document: one code block that holds `code`.
pub fn data_document<'a>(
    blocks: &'a [(BlockId, Block)],
    code: &'a str,
    colors: DataColors,
    pal: &Palette,
    typ: &Typography,
    hl: &Highlight,
) -> Element<'a, Message> {
    let (pal, typ) = (*pal, *typ);
    let ctx = HlCtx {
        query: &hl.query,
        marks: Vec::new(),
        at: 0,
        counter: 0,
        current_in_block: hl.current_block.map(|_| hl.current_in_block),
        pal,
        recently_scrolled: false,
        broken_links: None,
    };
    let rows = code_rows(code);
    let search = RowSearch::new(
        &ctx,
        rows.as_ref().map_or(1, |rows| rows.len() - 1),
        |row| match &rows {
            Some(rows) => code[code_row(rows, row)].into(),
            None => code.into(),
        },
    );
    let part = move |row: usize, part: std::ops::Range<usize>| -> Element<'a, Message> {
        let mut ctx = HlCtx {
            query: &search.query,
            counter: search.before.get(row).copied().unwrap_or(0),
            marks: Vec::new(),
            at: 0,
            current_in_block: search.current,
            pal,
            recently_scrolled: false,
            broken_links: None,
        };
        ctx.enter(&code[part.clone()]);
        let first = colors.partition_point(|(range, _)| range.end <= part.start);
        let spans = colors[first..]
            .iter()
            .take_while(|(range, _)| range.start < part.end)
            .flat_map(|(range, color)| {
                let range = range.start.max(part.start)..range.end.min(part.end);
                let piece = &code[range];
                let marks = if ctx.query.is_empty() {
                    vec![(0..piece.len(), None)]
                } else {
                    ctx.cut(piece.len())
                };
                marks.into_iter().map(move |(range, mark)| {
                    let mut s = span(&piece[range])
                        .color(*color)
                        .font(iced::Font::with_name("JetBrains Mono"))
                        .size(typ.code_size)
                        .line_height(iced::widget::text::LineHeight::Relative(DATA_LINE_HEIGHT));
                    if let Some(mark) = mark {
                        s = s.background(mark);
                    }
                    s
                })
            })
            .collect();
        rich_text_links(spans, TextFills::of(&pal))
    };
    let body = match rows {
        None => part(0, 0..code.len()),
        Some(rows) => {
            let heights = rows.clone();
            let column = RowColumn::new(
                rows.len() - 1,
                source_of(code.as_bytes()),
                metrics_of(&typ),
                move |row, width| {
                    let text = &code[code_row(&heights, row)];
                    code_height(text, typ.code_size, DATA_LINE_HEIGHT, width)
                },
                move |row| part(row, code_row(&rows, row)),
            )
            .in_reader(true);
            // Selecting across rows needs the reader's selection scope.
            let block = crate::select_scope::BlockMark::new(0, column);
            let folded = std::collections::HashSet::new();
            crate::select_scope::SelectScope::new(blocks, &folded, block).into()
        }
    };
    let id = blocks.first().map_or(BlockId(0), |(id, _)| *id);
    container(container(body).id(block_anchor_id(id)))
        .padding(Padding::from([28, 32]))
        .width(Length::Fill)
        .into()
}

const DATA_LINE_HEIGHT: f32 = 1.55;

/// Owned-string variant of `data_view` for callers that compute the code on the
/// fly (mindmap data-doc leaf panel) and need a `'static` element. Spans own
/// their text so the returned element borrows nothing.
pub fn data_view_owned(code: String, pal: &Palette, typ: &Typography) -> Element<'static, Message> {
    let lang = detect_data_lang(&code);
    let colored = colorize_data(lang, &code, pal);
    let mut out: Vec<RtSpan<'static>> = Vec::new();
    for (range, color) in colored {
        let slice = code[range].to_string();
        out.push(
            span(slice)
                .color(color)
                .font(iced::Font::with_name("JetBrains Mono"))
                .size(typ.code_size)
                .line_height(iced::widget::text::LineHeight::Relative(DATA_LINE_HEIGHT)),
        );
    }
    container(rich_text_links(out, TextFills::of(pal)))
        .padding(Padding::from([28, 32]))
        .width(Length::Fill)
        .into()
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum DataLang {
    Json,
    Yaml,
    Toml,
}

fn detect_data_lang(code: &str) -> DataLang {
    let t = code.trim_start();
    if t.starts_with('{') || t.starts_with('[') {
        return DataLang::Json;
    }
    if code.lines().any(|l| {
        let lt = l.trim_start();
        lt.starts_with('[') && lt.contains(']')
    }) && !code.contains(':')
    {
        return DataLang::Toml;
    }
    if code.contains(" = ") || code.lines().any(|l| l.trim_start().starts_with('[')) {
        return DataLang::Toml;
    }
    DataLang::Yaml
}

fn depth_palette(pal: &Palette) -> [iced::Color; 6] {
    let s = pal.syntax;
    [
        s.function, s.keyword, s.type_, s.constant, s.variable, s.operator,
    ]
}

fn colorize_data(
    lang: DataLang,
    code: &str,
    pal: &Palette,
) -> Vec<(std::ops::Range<usize>, iced::Color)> {
    match lang {
        DataLang::Json => colorize_json(code, pal),
        DataLang::Yaml => colorize_yaml(code, pal),
        DataLang::Toml => colorize_toml(code, pal),
    }
}

fn color_for_value(text: &str, pal: &Palette) -> iced::Color {
    let s = pal.syntax;
    let t = text.trim();
    if t == "true" || t == "false" || t == "null" || t == "~" {
        s.constant
    } else if t.parse::<f64>().is_ok() {
        s.number
    } else if (t.starts_with('"') && t.ends_with('"')) || (t.starts_with('\'') && t.ends_with('\''))
    {
        s.string
    } else if t.is_empty() {
        pal.fg
    } else {
        s.string
    }
}

fn colorize_json(code: &str, pal: &Palette) -> Vec<(std::ops::Range<usize>, iced::Color)> {
    let depths = depth_palette(pal);
    let s = pal.syntax;
    let mut out: Vec<(std::ops::Range<usize>, iced::Color)> = Vec::new();
    let bytes = code.as_bytes();
    let mut i = 0usize;
    let mut depth: i32 = -1;
    let mut expect_key = true;
    while i < bytes.len() {
        let c = bytes[i];
        match c {
            b'{' | b'[' => {
                depth += 1;
                out.push((i..i + 1, s.punctuation));
                expect_key = c == b'{';
                i += 1;
            }
            b'}' | b']' => {
                out.push((i..i + 1, s.punctuation));
                depth -= 1;
                expect_key = false;
                i += 1;
            }
            b',' => {
                out.push((i..i + 1, s.punctuation));
                expect_key = true;
                i += 1;
            }
            b':' => {
                out.push((i..i + 1, s.punctuation));
                expect_key = false;
                i += 1;
            }
            b'"' => {
                let start = i;
                i += 1;
                while i < bytes.len() {
                    if bytes[i] == b'\\' && i + 1 < bytes.len() {
                        i += 2;
                        continue;
                    }
                    if bytes[i] == b'"' {
                        i += 1;
                        break;
                    }
                    i += 1;
                }
                let color = if expect_key {
                    let d = depth.max(0) as usize;
                    depths[d % depths.len()]
                } else {
                    s.string
                };
                out.push((start..i, color));
            }
            b' ' | b'\t' | b'\n' | b'\r' => {
                let start = i;
                while i < bytes.len() && matches!(bytes[i], b' ' | b'\t' | b'\n' | b'\r') {
                    i += 1;
                }
                out.push((start..i, pal.fg));
            }
            _ => {
                let start = i;
                while i < bytes.len()
                    && !matches!(
                        bytes[i],
                        b'{' | b'}'
                            | b'['
                            | b']'
                            | b','
                            | b':'
                            | b' '
                            | b'\t'
                            | b'\n'
                            | b'\r'
                            | b'"'
                    )
                {
                    i += 1;
                }
                let tok = &code[start..i];
                let col = if tok == "true" || tok == "false" || tok == "null" {
                    s.constant
                } else if tok.parse::<f64>().is_ok() {
                    s.number
                } else {
                    pal.fg
                };
                out.push((start..i, col));
            }
        }
    }
    out
}

fn colorize_yaml(code: &str, pal: &Palette) -> Vec<(std::ops::Range<usize>, iced::Color)> {
    let depths = depth_palette(pal);
    let s = pal.syntax;
    let mut out: Vec<(std::ops::Range<usize>, iced::Color)> = Vec::new();
    let mut offset = 0usize;
    for line in code.split_inclusive('\n') {
        let line_start = offset;
        let line_len = line.len();
        offset += line_len;

        let lead_ws: usize = line.chars().take_while(|c| *c == ' ').count();
        let after_ws_byte = line_start + lead_ws;
        if lead_ws > 0 {
            out.push((line_start..after_ws_byte, pal.fg));
        }
        let body = &line[lead_ws..];
        let body_trim = body.trim_end_matches(['\n', '\r']);
        let trailing_nl = body.len() - body_trim.len();

        if body_trim.is_empty() {
            if trailing_nl > 0 {
                out.push((after_ws_byte..line_start + line_len, pal.fg));
            }
            continue;
        }
        if body_trim.starts_with('#') {
            out.push((after_ws_byte..after_ws_byte + body_trim.len(), s.comment));
            if trailing_nl > 0 {
                out.push((
                    after_ws_byte + body_trim.len()..line_start + line_len,
                    pal.fg,
                ));
            }
            continue;
        }

        let depth = lead_ws / 2;
        let key_color = depths[depth % depths.len()];

        if let Some(rest) = body_trim.strip_prefix("- ") {
            out.push((after_ws_byte..after_ws_byte + 1, s.punctuation));
            out.push((after_ws_byte + 1..after_ws_byte + 2, pal.fg));
            let rest_start = after_ws_byte + 2;
            push_yaml_kv_or_value(rest, rest_start, key_color, pal, &mut out);
        } else {
            push_yaml_kv_or_value(body_trim, after_ws_byte, key_color, pal, &mut out);
        }
        if trailing_nl > 0 {
            let end = line_start + line_len;
            out.push((end - trailing_nl..end, pal.fg));
        }
    }
    out
}

fn push_yaml_kv_or_value(
    body: &str,
    body_start: usize,
    key_color: iced::Color,
    pal: &Palette,
    out: &mut Vec<(std::ops::Range<usize>, iced::Color)>,
) {
    let s = pal.syntax;
    if let Some(colon_idx) = body.find(':') {
        let after = &body[colon_idx + 1..];
        if after.is_empty() || after.starts_with(' ') {
            let key_end = body_start + colon_idx;
            out.push((body_start..key_end, key_color));
            out.push((key_end..key_end + 1, s.punctuation));
            let val = &body[colon_idx + 1..];
            let val_start = key_end + 1;
            let val_trim_start = val.len() - val.trim_start().len();
            if val_trim_start > 0 {
                out.push((val_start..val_start + val_trim_start, pal.fg));
            }
            let val_body = val.trim_start();
            if !val_body.is_empty() {
                let vs = val_start + val_trim_start;
                out.push((vs..vs + val_body.len(), color_for_value(val_body, pal)));
            }
            return;
        }
    }
    out.push((
        body_start..body_start + body.len(),
        color_for_value(body, pal),
    ));
}

fn colorize_toml(code: &str, pal: &Palette) -> Vec<(std::ops::Range<usize>, iced::Color)> {
    let depths = depth_palette(pal);
    let s = pal.syntax;
    let mut out: Vec<(std::ops::Range<usize>, iced::Color)> = Vec::new();
    let mut offset = 0usize;
    for line in code.split_inclusive('\n') {
        let line_start = offset;
        let line_len = line.len();
        offset += line_len;

        let body = line.trim_end_matches(['\n', '\r']);
        let trailing_nl = line.len() - body.len();
        let trimmed_start = body.len() - body.trim_start().len();
        if trimmed_start > 0 {
            out.push((line_start..line_start + trimmed_start, pal.fg));
        }
        let content = body.trim_start();
        let content_start = line_start + trimmed_start;

        if content.is_empty() {
            if trailing_nl > 0 {
                out.push((content_start..line_start + line_len, pal.fg));
            }
            continue;
        }
        if content.starts_with('#') {
            out.push((content_start..content_start + content.len(), s.comment));
            if trailing_nl > 0 {
                out.push((content_start + content.len()..line_start + line_len, pal.fg));
            }
            continue;
        }
        if content.starts_with('[') {
            let depth = content.bytes().take_while(|b| *b == b'[').count();
            let color = depths[(depth - 1) % depths.len()];
            out.push((content_start..content_start + content.len(), color));
            if trailing_nl > 0 {
                out.push((content_start + content.len()..line_start + line_len, pal.fg));
            }
            continue;
        }
        if let Some(eq_idx) = content.find('=') {
            let key = &content[..eq_idx].trim_end();
            let key_end = content_start + key.len();
            out.push((content_start..key_end, depths[0]));
            let between_end = content_start + eq_idx + 1;
            if between_end > key_end {
                out.push((key_end..between_end, s.punctuation));
            }
            let val = &content[eq_idx + 1..];
            let val_start = content_start + eq_idx + 1;
            let val_trim_start = val.len() - val.trim_start().len();
            if val_trim_start > 0 {
                out.push((val_start..val_start + val_trim_start, pal.fg));
            }
            let val_body = val.trim_start();
            if !val_body.is_empty() {
                let vs = val_start + val_trim_start;
                out.push((vs..vs + val_body.len(), color_for_value(val_body, pal)));
            }
        } else {
            out.push((content_start..content_start + content.len(), pal.fg));
        }
        if trailing_nl > 0 {
            let end = line_start + line_len;
            out.push((end - trailing_nl..end, pal.fg));
        }
    }
    out
}

#[derive(Clone, Copy)]
struct ImgCtx<'a> {
    cache: &'a ImageCache,
    current_file: Option<&'a Path>,
    diagram_cache: &'a DiagramCache,
    diagram_theme_id: u32,
    recently_scrolled: bool,
    /// The key ([`copy_key`]) of the block whose copy button copied last,
    /// while its check shows.
    copied: Option<usize>,
    /// Fold state: callouts whose key ([`callout_key`]) is here show the
    /// opposite of their default (folded ↔ open). `None` where nothing
    /// can be toggled.
    toggled: Option<&'a std::collections::HashSet<BlockId>>,
    /// Link urls whose target is missing (see `App::check_links`): drawn
    /// in the danger color.
    broken_links: Option<&'a std::collections::HashSet<String>>,
    /// How a very long block at the top level of the document is laid out;
    /// `None` inside another block, where every row is.
    long: Option<LongRows>,
}

/// See [`crate::row_window`].
#[derive(Clone, Copy)]
struct LongRows {
    /// Whether the rows scroll with the reader's own scrollable.
    in_reader: bool,
}

/// Lists and tables with more rows than this lay out only the rows near the
/// viewport, as does code with more lines than [`LONG_CODE_LINES`].
const LONG_ROWS: usize = 48;
const LONG_CODE_LINES: usize = 128;
use crate::spot::CODE_ROW_LINES;

/// Whether the reader lays out only the rows of `block` near the viewport.
pub fn lays_out_rows(block: &Block) -> bool {
    match block {
        Block::List { items, .. } => items.len() > LONG_ROWS,
        Block::Table { rows, .. } => rows.len() > LONG_ROWS,
        Block::CodeBlock { code, .. } => code
            .trim_end_matches('\n')
            .matches('\n')
            .nth(LONG_CODE_LINES - 1)
            .is_some(),
        _ => false,
    }
}

/// Advance of the bundled monospace face, in em.
const MONO_ADVANCE: f32 = 0.6;
/// Line height of text that sets none, as in code and table cells.
const DEFAULT_LINE_HEIGHT: f32 = 1.3;

/// Identifies borrowed content by its place in the document's AST.
fn source_of<T>(items: &[T]) -> (usize, usize) {
    (items.as_ptr() as usize, items.len())
}

/// Hash of the sizes that row heights depend on.
fn metrics_of(typ: &Typography) -> u64 {
    use std::hash::{DefaultHasher, Hash, Hasher};
    let mut h = DefaultHasher::new();
    for v in [typ.body_size, typ.line_height, typ.code_size] {
        v.to_bits().hash(&mut h);
    }
    h.finish()
}

/// Visual lines that `units` of text take in a column `available` wide.
fn wrapped_lines(units: f32, available: f32) -> f32 {
    (units / available.max(1.0)).ceil().max(1.0)
}

/// Rough width of inline text, in em: a CJK character is one em wide, a
/// Latin one about half.
fn inline_ems(inlines: &[Inline]) -> f32 {
    inlines
        .iter()
        .map(|i| match i {
            Inline::Text(t) | Inline::Math { text: t, .. } => text_ems(t, 0.49),
            Inline::Code(t) => text_ems(t, MONO_ADVANCE),
            Inline::Emph(c)
            | Inline::Strong(c)
            | Inline::Strike(c)
            | Inline::Highlight(c)
            | Inline::Tag { children: c, .. }
            | Inline::Link { children: c, .. } => inline_ems(c),
            Inline::Image { width, .. } => width.map_or(IMAGE_EMS, |w| w as f32 / 16.0),
        })
        .sum()
}

/// Width taken for an image in a table cell before it is laid out, in em.
const IMAGE_EMS: f32 = 12.0;

fn text_ems(t: &str, latin: f32) -> f32 {
    if t.is_ascii() {
        return t.len() as f32 * latin;
    }
    t.chars()
        .map(|c| if is_cjk_fallback_char(c) { 1.0 } else { latin })
        .sum()
}

/// What a row built on its own needs to mark search hits as it would when
/// built after the rows above it.
#[derive(Clone)]
struct RowSearch {
    query: Rc<str>,
    current: Option<usize>,
    /// Hits in the block before each row; empty without a query.
    before: Rc<[usize]>,
}

impl RowSearch {
    /// `text` is what a search looks through in one row.
    fn new<'t>(
        ctx: &HlCtx<'_>,
        rows: usize,
        text: impl Fn(usize) -> std::borrow::Cow<'t, str>,
    ) -> Self {
        let mut before = Vec::new();
        if !ctx.query.is_empty() {
            let lower = ctx.query.to_lowercase();
            let mut seen = ctx.counter;
            for row in 0..rows {
                before.push(seen);
                seen += crate::search::count_all_lowered(&text(row), &lower);
            }
        }
        Self {
            query: ctx.query.into(),
            current: ctx.current_in_block,
            before: before.into(),
        }
    }

    fn ctx<'s>(&'s self, row: usize, pal: &Palette, img: &ImgCtx<'s>) -> HlCtx<'s> {
        HlCtx {
            query: &self.query,
            marks: Vec::new(),
            at: 0,
            counter: self.before.get(row).copied().unwrap_or(0),
            current_in_block: self.current,
            pal: *pal,
            recently_scrolled: img.recently_scrolled,
            broken_links: img.broken_links,
        }
    }
}

fn render_block<'a>(
    b: &'a Block,
    pal: &Palette,
    typ: &Typography,
    query: &str,
    current_in_block: Option<usize>,
    img: &ImgCtx<'a>,
) -> Element<'a, Message> {
    let mut ctx = HlCtx {
        query,
        marks: Vec::new(),
        at: 0,
        counter: 0,
        current_in_block,
        pal: *pal,
        recently_scrolled: img.recently_scrolled,
        broken_links: img.broken_links,
    };
    render_part(b, pal, typ, &mut ctx, img)
}

/// [`render_block`] for a block that may lie inside another: `ctx` goes on
/// counting search hits where the text before it ended.
fn render_part<'a>(
    b: &'a Block,
    pal: &Palette,
    typ: &Typography,
    ctx: &mut HlCtx<'_>,
    img: &ImgCtx<'a>,
) -> Element<'a, Message> {
    let long = img.long;
    // Blocks inside this one are laid out whole.
    let img = &ImgCtx { long: None, ..*img };
    match b {
        Block::Heading { level, inlines, .. } => {
            let heading = Style {
                heading: true,
                ..Style::default()
            };
            let size = typ.heading_size(*level);
            let spans = inline_spans_with_style(inlines, pal, size, heading, ctx);
            rich_text_spaced(spans, crate::theme::HEADING_LINE_HEIGHT, TextFills::of(pal))
        }
        Block::Paragraph(inlines) => {
            let spans = inline_spans(inlines, pal, typ.body_size, ctx);
            rich_text_spaced(
                spans,
                paragraph_line_height(inlines, typ.line_height),
                TextFills::of(pal),
            )
        }
        Block::CodeBlock { code, spans, .. } => {
            let pal_c = *pal;
            let text = match long.zip(code_rows(code)) {
                Some((long, rows)) => long_code(code, spans, rows, pal, typ, ctx, img, long),
                None => {
                    let mut out: Vec<RtSpan<'a>> = Vec::new();
                    push_code_part(code, spans, 0..code.len(), pal, typ, &mut out, ctx);
                    rich_text_spaced(out, CODE_LINE_HEIGHT, TextFills::of(&pal_c))
                }
            };
            let body = container(text)
                .padding(CODE_PADDING)
                .style(move |_| container::Style {
                    background: Some(pal_c.code_bg.into()),
                    border: iced::Border {
                        color: pal_c.code_border,
                        width: 1.0,
                        radius: crate::theme::radius::MD.into(),
                    },
                    ..Default::default()
                })
                .width(Length::Fill);
            let copied = img.copied == Some(copy_key(code));
            let copy_btn = copy_button(code, "Copy Code", copied, &pal_c);
            TargetMark::new(
                move || ReaderTarget::Code(code.clone()),
                HoverReveal::new(body, copy_btn).pinned(copied),
            )
            .into()
        }
        Block::Blockquote(blocks) => {
            let inner = blocks
                .iter()
                .fold(Column::new().spacing(QUOTE_GAP), |c, b| {
                    c.push(render_part(b, pal, typ, ctx, img))
                });
            let pal_q = *pal;
            // The left rule is a 3 px layer over the quote's left edge.
            // A shadow behind a transparent container looks the same on
            // wgpu, but tiny-skia fills the whole shadow rectangle.
            let rule =
                container(Space::new().width(QUOTE_RULE).height(Length::Fill)).style(move |_| {
                    container::Style {
                        background: Some(pal_q.accent.into()),
                        border: iced::Border {
                            radius: crate::theme::radius::PILL.into(),
                            ..Default::default()
                        },
                        ..Default::default()
                    }
                });
            stack![
                container(inner).padding(QUOTE_PADDING).width(Length::Fill),
                rule,
            ]
            .into()
        }
        Block::Diagram { source, hash, kind } => {
            ctx.skip(source);
            if matches!(kind, crate::ast::DiagramKind::Math) {
                TargetMark::new(
                    move || ReaderTarget::Math(source.clone()),
                    render_math_block(*hash, source, pal, typ, img),
                )
                .into()
            } else {
                let hash = *hash;
                TargetMark::new(
                    move || ReaderTarget::Diagram(hash),
                    render_diagram(hash, source, pal, typ, img),
                )
                .into()
            }
        }
        Block::List {
            ordered,
            start,
            items,
        } => {
            let first = ordered.then_some(*start);
            match long.filter(|_| items.len() > LONG_ROWS) {
                Some(long) => long_list(first, items, pal, typ, ctx, img, long),
                None => render_list(first, items, pal, typ, ctx, img),
            }
        }
        Block::Table {
            aligns,
            headers,
            rows,
        } => {
            let table = TableData {
                aligns,
                headers,
                rows,
            };
            match long.filter(|_| rows.len() > LONG_ROWS) {
                Some(long) => long_table(table, pal, typ, ctx, img, long),
                None => render_table(table, pal, typ, ctx, img),
            }
        }
        Block::Image {
            url,
            alt,
            link,
            width,
        } => {
            ctx.skip(alt);
            let current_file = img.current_file;
            TargetMark::new(
                move || ReaderTarget::Image {
                    key: image_key(url, current_file),
                    link: link.clone(),
                },
                render_image(url, alt, link.as_deref(), *width, false, pal, img),
            )
            .into()
        }
        Block::Callout {
            kind,
            title,
            blocks,
            fold,
        } => render_callout(b, kind, title, blocks, *fold, pal, typ, ctx, img),
        Block::Rule => {
            let pal_r = *pal;
            container(Space::new().height(1.0))
                .width(Length::Fill)
                .style(move |_| container::Style {
                    background: Some(pal_r.rule.into()),
                    ..Default::default()
                })
                .into()
        }
    }
}

/// Spans of the part of a code block in `part`. `spans` are ascending and
/// disjoint (see `highlight`).
fn push_code_part<'a>(
    code: &'a str,
    spans: &[crate::ast::HlSpan],
    part: std::ops::Range<usize>,
    pal: &Palette,
    typ: &Typography,
    out: &mut Vec<RtSpan<'a>>,
    ctx: &mut HlCtx<'_>,
) {
    let size = typ.code_size;
    ctx.enter(&code[part.clone()]);
    let mut cursor = part.start;
    let first = spans.partition_point(|s| s.range.end <= part.start);
    for s in &spans[first..] {
        if s.range.start >= part.end {
            break;
        }
        let (start, end) = (s.range.start.max(part.start), s.range.end.min(part.end));
        if start < cursor {
            continue;
        }
        if start > cursor {
            push_code_with_hl(&code[cursor..start], pal.fg, size, out, ctx);
        }
        let color = style_color(s.style, pal);
        push_code_with_hl(&code[start..end], color, size, out, ctx);
        cursor = end;
    }
    if cursor < part.end {
        push_code_with_hl(&code[cursor..part.end], pal.fg, size, out, ctx);
    }
}

/// Where the rows of long code start, [`CODE_ROW_LINES`] lines apart, and
/// its end; `None` for code short enough to lay out whole.
fn code_rows(code: &str) -> Option<Rc<[usize]>> {
    if code.len() <= LONG_CODE_LINES {
        return None;
    }
    let mut lines = 1;
    let mut starts = vec![0];
    for i in memchr::memchr_iter(b'\n', code.as_bytes()) {
        // A trailing line break does not start a row of its own.
        if i + 1 == code.len() {
            break;
        }
        if lines % CODE_ROW_LINES == 0 {
            starts.push(i + 1);
        }
        lines += 1;
    }
    starts.push(code.len());
    (lines > LONG_CODE_LINES).then(|| starts.into())
}

/// The text of row `row`: without the line break that ends it, which the
/// next row's position stands for.
fn code_row(rows: &[usize], row: usize) -> std::ops::Range<usize> {
    let last = row + 2 == rows.len();
    rows[row]..if last {
        rows[row + 1]
    } else {
        rows[row + 1] - 1
    }
}

/// Height of `text` in the monospace face, wrapped to `width`.
fn code_height(text: &str, size: f32, line_height: f32, width: f32) -> f32 {
    let lines: f32 = text
        .lines()
        .map(|l| wrapped_lines(text_ems(l, MONO_ADVANCE) * size, width))
        .sum();
    lines.max(1.0) * size * line_height
}

#[allow(clippy::too_many_arguments)]
fn long_code<'a>(
    code: &'a str,
    spans: &'a [crate::ast::HlSpan],
    rows: Rc<[usize]>,
    pal: &Palette,
    typ: &Typography,
    ctx: &HlCtx<'_>,
    img: &ImgCtx<'a>,
    long: LongRows,
) -> Element<'a, Message> {
    let (pal, typ, img) = (*pal, *typ, *img);
    let count = rows.len() - 1;
    let search = RowSearch::new(ctx, count, |row| code[code_row(&rows, row)].into());
    let heights = rows.clone();
    RowColumn::new(
        count,
        source_of(code.as_bytes()),
        metrics_of(&typ),
        move |row, width| {
            let text = &code[code_row(&heights, row)];
            code_height(text, typ.code_size, CODE_LINE_HEIGHT, width)
        },
        move |row| {
            let mut ctx = search.ctx(row, &pal, &img);
            let mut out = Vec::new();
            let part = code_row(&rows, row);
            push_code_part(code, spans, part, &pal, &typ, &mut out, &mut ctx);
            rich_text_spaced(out, CODE_LINE_HEIGHT, TextFills::of(&pal))
        },
    )
    .in_reader(long.in_reader)
    .into()
}

pub(crate) use iced_selection::selection::FONT_CHANGE;

type RtSpan<'a> = iced::advanced::text::Span<'a, Message, iced::Font>;

/// `Inter` and the bundled monospace font deliberately do not contain CJK
/// glyphs. cosmic-text can normally find a system fallback, but it matches
/// fallback faces against the requested style/family first. On macOS that
/// means an `Inter Italic` CJK run has no matching PingFang face, and a
/// monospace CJK run has no matching monospace face, so both become tofu.
/// Keep CJK runs on the normal reader family for fallback while preserving
/// the requested style for Latin and other scripts.
pub(crate) fn is_cjk_fallback_char(c: char) -> bool {
    matches!(
        c as u32,
        0x1100..=0x11FF // Hangul Jamo
            | 0x2E80..=0x2FFF // CJK radicals, symbols, and punctuation
            | 0x3000..=0x303F // CJK symbols and punctuation
            | 0x3040..=0x30FF // Hiragana and Katakana
            | 0x3100..=0x312F // Bopomofo
            | 0x3130..=0x318F // Hangul compatibility Jamo
            | 0x31A0..=0x31BF // Bopomofo extensions
            | 0x3400..=0x4DBF // CJK unified ideographs extension A
            | 0x4E00..=0x9FFF // CJK unified ideographs
            | 0xA960..=0xA97F // Hangul Jamo extended-A
            | 0xAC00..=0xD7AF // Hangul syllables
            | 0xD7B0..=0xD7FF // Hangul Jamo extended-B
            | 0xF900..=0xFAFF // CJK compatibility ideographs
            | 0xFF00..=0xFFEF // Fullwidth and halfwidth forms
            | 0x20000..=0x2FA1F // CJK unified ideographs extensions
    )
}

/// Punctuation that Latin text also uses but CJK text sets in the CJK face
/// (centered ellipsis, full-width dashes). It joins a CJK run only when
/// it touches CJK text, so an English "wait… no" keeps Inter's glyph.
fn is_cjk_context_char(c: char) -> bool {
    matches!(c, '\u{2014}' | '\u{2015}' | '\u{2026}')
}

/// Visit contiguous CJK/non-CJK runs without splitting a UTF-8 character.
pub(crate) fn for_text_runs<'a>(text_str: &'a str, mut visit: impl FnMut(&'a str, bool)) {
    // Most text: no character needs a second look.
    if text_str.is_ascii() {
        if !text_str.is_empty() {
            visit(text_str, false);
        }
        return;
    }
    let chars: Vec<(usize, char)> = text_str.char_indices().collect();
    let mut cjk: Vec<bool> = chars
        .iter()
        .map(|&(_, c)| is_cjk_fallback_char(c))
        .collect();
    // A context char follows its neighbours: forward pass, then backward pass
    // so a run like "……" before CJK text resolves too.
    for i in 1..chars.len() {
        if is_cjk_context_char(chars[i].1) && cjk[i - 1] {
            cjk[i] = true;
        }
    }
    for i in (0..chars.len().saturating_sub(1)).rev() {
        if is_cjk_context_char(chars[i].1) && cjk[i + 1] {
            cjk[i] = true;
        }
    }

    let mut run_start = 0usize;
    let mut run_is_cjk: Option<bool> = None;
    for (n, &(idx, _)) in chars.iter().enumerate() {
        let is_cjk = cjk[n];
        match run_is_cjk {
            None => run_is_cjk = Some(is_cjk),
            Some(previous) if previous != is_cjk => {
                visit(&text_str[run_start..idx], previous);
                run_start = idx;
                run_is_cjk = Some(is_cjk);
            }
            Some(_) => {}
        }
    }

    if run_start < text_str.len() {
        visit(
            &text_str[run_start..],
            run_is_cjk.expect("a non-empty text run has a classification"),
        );
    }
}

use crate::selectable::{rich_text_aligned, rich_text_links, rich_text_spaced, TextFills};

/// CJK body text reads best at about 1.75 em leading where Latin uses 1.5
/// (Notion default), because ideographs fill the whole em box. The scale is
/// applied to the user's current line height, so Compact/Default/Relaxed keep
/// their proportions.
pub(crate) const CJK_LINE_HEIGHT_SCALE: f32 = 1.75 / 1.5;

fn inlines_have_cjk(inlines: &[Inline]) -> bool {
    inlines.iter().any(|i| match i {
        Inline::Text(t) | Inline::Code(t) | Inline::Math { text: t, .. } => {
            !t.is_ascii() && t.chars().any(is_cjk_fallback_char)
        }
        Inline::Emph(c)
        | Inline::Strong(c)
        | Inline::Strike(c)
        | Inline::Highlight(c)
        | Inline::Tag { children: c, .. }
        | Inline::Link { children: c, .. } => inlines_have_cjk(c),
        Inline::Image { .. } => false,
    })
}

/// Line height for a paragraph: `base` for Latin-only text, scaled up when
/// the paragraph holds any CJK character.
fn paragraph_line_height(inlines: &[Inline], base: f32) -> f32 {
    if inlines_have_cjk(inlines) {
        base * CJK_LINE_HEIGHT_SCALE
    } else {
        base
    }
}

struct HlCtx<'a> {
    query: &'a str,
    /// Hits in the text being drawn (see [`HlCtx::enter`]), and how much of
    /// that text is drawn already. A hit can run over several spans.
    marks: Vec<std::ops::Range<usize>>,
    at: usize,
    /// Hits in the block before that text.
    counter: usize,
    current_in_block: Option<usize>,
    pal: Palette,
    recently_scrolled: bool,
    broken_links: Option<&'a std::collections::HashSet<String>>,
}

impl HlCtx<'_> {
    /// `text` is about to be drawn, in pieces that [`HlCtx::cut`] takes in
    /// order.
    fn enter(&mut self, text: &str) {
        if self.query.is_empty() {
            return;
        }
        self.counter += self.marks.len();
        self.marks = crate::search::find_ranges(text, self.query);
        self.at = 0;
    }

    /// `text` is searched, but the reader does not draw it as text.
    fn skip(&mut self, text: &str) {
        self.enter(text);
        self.counter += self.marks.len();
        self.marks.clear();
    }

    /// Splits the next `len` bytes of the text where hits start and end:
    /// each part with its background, if it belongs to a hit.
    fn cut(&mut self, len: usize) -> Vec<(std::ops::Range<usize>, Option<iced::Color>)> {
        let (from, to) = (self.at, self.at + len);
        self.at = to;
        let first = self.marks.partition_point(|mark| mark.end <= from);
        let mut out = Vec::new();
        let mut cursor = from;
        for (index, mark) in self.marks.iter().enumerate().skip(first) {
            if mark.start >= to {
                break;
            }
            let (start, end) = (mark.start.max(from), mark.end.min(to));
            if start > cursor {
                out.push((cursor - from..start - from, None));
            }
            let current = self.current_in_block == Some(self.counter + index);
            let color = if current {
                self.pal.match_current_bg
            } else {
                self.pal.match_bg
            };
            out.push((start - from..end - from, Some(color)));
            cursor = end;
        }
        if cursor < to {
            out.push((cursor - from..len, None));
        }
        out
    }
}

fn inline_spans<'a>(
    inlines: &'a [Inline],
    pal: &Palette,
    size: f32,
    ctx: &mut HlCtx<'_>,
) -> Vec<RtSpan<'a>> {
    inline_spans_with_style(inlines, pal, size, Style::default(), ctx)
}

fn inline_spans_with_style<'a>(
    inlines: &'a [Inline],
    pal: &Palette,
    size: f32,
    style: Style,
    ctx: &mut HlCtx<'_>,
) -> Vec<RtSpan<'a>> {
    let mut out = Vec::new();
    if !ctx.query.is_empty() {
        ctx.enter(&crate::search::inlines_text(inlines));
    }
    for i in inlines {
        push_span(i, &mut out, pal, size, style.clone(), ctx);
    }
    mark_font_changes_in_words(&mut out);
    out
}

/// cosmic-text 0.15 shapes an all-ASCII word in the font its first letter
/// has, so in `**bold**,` the comma turned bold and in `**re**read` the whole
/// word did. A word with any non-ASCII character is shaped run by run, so
/// this puts an invisible [`FONT_CHANGE`] where the font changes inside a
/// word. It joins the letter before it, so grapheme positions stay the
/// same, and `Selection::text` leaves it out of copies. Fixed upstream in
/// cosmic-text 0.16; drop this when Iced moves to it.
fn mark_font_changes_in_words(spans: &mut [RtSpan<'_>]) {
    let in_word = |c: Option<char>| c.is_some_and(|c| c.is_ascii_graphic());
    for i in 1..spans.len() {
        let (before, after) = spans.split_at_mut(i);
        let (left, right) = (&mut before[i - 1], &after[0]);
        if left.font != right.font
            && in_word(left.text.chars().next_back())
            && in_word(right.text.chars().next())
        {
            left.text.to_mut().push(FONT_CHANGE);
        }
    }
}

#[derive(Clone, Default)]
struct Style {
    italic: bool,
    bold: bool,
    /// Heading text: semibold, so a heading reads as one at any size.
    heading: bool,
    strike: bool,
    /// `==highlighted==`.
    mark: bool,
    underline: bool,
    /// A key cap: code with a frame.
    key: bool,
    link: Option<String>,
    /// The link's target is missing.
    broken: bool,
}

fn make_span<'a>(
    text_str: &'a str,
    pal: &Palette,
    size: f32,
    st: &Style,
    code: bool,
    cjk: Option<crate::fonts::CjkFace>,
    bg: Option<iced::Color>,
) -> RtSpan<'a> {
    let mut font = if let Some(face) = cjk {
        iced::Font::with_name(face.family())
    } else if code {
        crate::fonts::MONO
    } else {
        iced::Font::with_name("Inter")
    };
    // CJK fonts generally do not ship italic faces. Asking cosmic-text for
    // one prevents it from selecting the normal CJK fallback face, so keep
    // the CJK glyphs upright and let Latin/other scripts carry the italic
    // styling.
    if st.italic && cjk.is_none() {
        font.style = iced::font::Style::Italic;
    }
    if st.bold {
        font.weight = iced::font::Weight::Bold;
    } else if st.heading && !code {
        // The bundled CJK faces have no semibold; bold is their nearest.
        font.weight = if cjk.is_some() {
            iced::font::Weight::Bold
        } else {
            iced::font::Weight::Semibold
        };
    }
    let mut s = span(text_str).size(size).font(font);
    if st.strike {
        s = s.strikethrough(true);
    }
    let rounded = iced::Border {
        radius: crate::theme::radius::MARK.into(),
        ..Default::default()
    };
    if let Some(c) = bg {
        s = s.background(c).border(rounded);
    } else if st.mark {
        s = s.background(mark_color(pal)).border(rounded);
    } else if code {
        // The padding only grows the chip: a little air at its ends, and
        // less than the full line height so chips on two lines stay apart.
        s = s
            .background(pal.chip())
            .padding(Padding::from([-CHIP_INSET_Y, 2.0]))
            .border(iced::Border {
                color: pal.rule,
                width: if st.key { 1.0 } else { 0.0 },
                radius: crate::theme::radius::XS.into(),
            });
    }
    if st.underline {
        s = s.underline(true);
    }
    if let Some(url) = &st.link {
        let color = if st.broken {
            broken_link_color(pal)
        } else {
            pal.accent
        };
        s = s
            .color(color)
            .underline(true)
            .link(Message::OpenLink(url.clone()));
    } else {
        s = s.color(pal.fg);
    }
    s
}

/// A link whose target is missing: the danger red, softer on dark themes.
pub(crate) fn broken_link_color(pal: &Palette) -> iced::Color {
    if pal.is_dark() {
        iced::Color::from_rgb8(0xf8, 0x71, 0x71)
    } else {
        iced::Color::from_rgb8(0xd7, 0x3a, 0x49)
    }
}

/// Background of `==highlighted==` text: a marker yellow, softer on dark
/// themes.
pub(crate) fn mark_color(pal: &Palette) -> iced::Color {
    let dark = pal.bg.r + pal.bg.g + pal.bg.b < 1.5;
    if dark {
        iced::Color::from_rgba8(0xd4, 0xa0, 0x17, 0.38)
    } else {
        iced::Color::from_rgba8(0xff, 0xe0, 0x5c, 0.65)
    }
}

fn push_styled_runs<'a>(
    text_str: &'a str,
    pal: &Palette,
    size: f32,
    st: &Style,
    code: bool,
    bg: Option<iced::Color>,
    out: &mut Vec<RtSpan<'a>>,
) {
    for_text_runs(text_str, |run, cjk| {
        if cjk {
            for (part, face) in crate::fonts::cjk_segments(run) {
                out.push(make_span(part, pal, size, st, code, Some(face), bg));
            }
        } else {
            out.push(make_span(run, pal, size, st, code, None, bg));
        }
    });
}

fn push_text_with_hl<'a>(
    text_str: &'a str,
    pal: &Palette,
    size: f32,
    st: &Style,
    monospace: bool,
    out: &mut Vec<RtSpan<'a>>,
    ctx: &mut HlCtx<'_>,
) {
    if ctx.query.is_empty() {
        push_styled_runs(text_str, pal, size, st, monospace, None, out);
        return;
    }
    for (part, bg) in ctx.cut(text_str.len()) {
        push_styled_runs(&text_str[part], pal, size, st, monospace, bg, out);
    }
}

fn push_code_runs<'a>(
    text_str: &'a str,
    color: iced::Color,
    size: f32,
    bg: Option<iced::Color>,
    out: &mut Vec<RtSpan<'a>>,
) {
    let mut push = |part: &'a str, font: iced::Font| {
        let mut s = span(part).font(font).size(size).color(color);
        if let Some(c) = bg {
            s = s.background(c).border(iced::Border {
                radius: crate::theme::radius::MARK.into(),
                ..Default::default()
            });
        }
        out.push(s);
    };
    for_text_runs(text_str, |run, cjk| {
        if !cjk {
            push(run, crate::fonts::MONO);
            return;
        }
        // The bundled CJK faces; no platform has a universal CJK mono face
        // that can be relied on here. Code keeps fullwidth punctuation
        // unsqueezed, so only the TC/SC split applies.
        for (part, sc) in crate::fonts::sc_segments(run) {
            let family = if sc {
                crate::fonts::CJK_SC_FAMILY
            } else {
                crate::fonts::CJK_FAMILY
            };
            push(part, iced::Font::with_name(family));
        }
    });
}

fn push_code_with_hl<'a>(
    text_str: &'a str,
    color: iced::Color,
    size: f32,
    out: &mut Vec<RtSpan<'a>>,
    ctx: &mut HlCtx<'_>,
) {
    if ctx.query.is_empty() {
        push_code_runs(text_str, color, size, None, out);
        return;
    }
    for (part, bg) in ctx.cut(text_str.len()) {
        push_code_runs(&text_str[part], color, size, bg, out);
    }
}

/// Inline math: its reading in math italic, set in the math font a touch
/// larger, since Latin Modern's letters run smaller than Inter's. Search
/// matches the plain reading, so a match lights the whole formula.
fn push_math<'a>(
    text: &str,
    shown: &'a str,
    pal: &Palette,
    size: f32,
    st: &Style,
    out: &mut Vec<RtSpan<'a>>,
    ctx: &mut HlCtx<'_>,
) {
    let bg = whole_match(text, ctx);
    // Runs: the math font, except the glyphs it draws for display math
    // only (a radical that hangs below the line, `^` as an accent), which
    // keep the body face.
    let body_face = |c: char| matches!(c, '√' | '∛' | '∜' | '^');
    let mut start = 0;
    for (i, c) in shown.char_indices().chain([(shown.len(), ' ')]) {
        let end_of_run = i == shown.len()
            || (i > start && body_face(c) != shown[start..].starts_with(body_face));
        if !end_of_run || i == start {
            continue;
        }
        let run = &shown[start..i];
        let mut s = make_span(run, pal, size, st, false, None, bg);
        if !run.starts_with(body_face) {
            let mut font = iced::Font::with_name(crate::fonts::MATH_FAMILY);
            if st.bold {
                font.weight = iced::font::Weight::Bold;
            }
            s = s.font(font).size(size * MATH_SCALE);
        }
        out.push(s);
        start = i;
    }
}

/// Background of text that is shown in other characters than it is searched
/// by, when the search matches it.
fn whole_match(text: &str, ctx: &mut HlCtx<'_>) -> Option<iced::Color> {
    if ctx.query.is_empty() {
        return None;
    }
    let hits: Vec<iced::Color> = ctx
        .cut(text.len())
        .into_iter()
        .filter_map(|(_, mark)| mark)
        .collect();
    let current = hits.iter().find(|c| **c == ctx.pal.match_current_bg);
    current.or(hits.first()).copied()
}

/// Subscript or superscript text. Spans share one baseline, so it is set in
/// Unicode's script characters; text without them (`<sup>註</sup>`) is only
/// set smaller.
fn push_script<'a>(
    children: &'a [Inline],
    up: bool,
    out: &mut Vec<RtSpan<'a>>,
    pal: &Palette,
    size: f32,
    st: &Style,
    ctx: &mut HlCtx<'_>,
) {
    if let [Inline::Text(t)] = children {
        if let Some(shown) = crate::tex_unicode::script_text(t, up) {
            let bg = whole_match(t, ctx);
            let mut s = make_span("", pal, size, st, false, None, bg);
            s.text = shown.into();
            out.push(s);
            return;
        }
    }
    for x in children {
        push_span(x, out, pal, size * SCRIPT_SCALE, st.clone(), ctx);
    }
}

/// Size of script text that Unicode has no characters for.
const SCRIPT_SCALE: f32 = 0.75;

/// Inline math's size against the body text.
const MATH_SCALE: f32 = 1.08;

fn push_span<'a>(
    i: &'a Inline,
    out: &mut Vec<RtSpan<'a>>,
    pal: &Palette,
    size: f32,
    st: Style,
    ctx: &mut HlCtx<'_>,
) {
    match i {
        Inline::Text(t) => push_text_with_hl(t.as_str(), pal, size, &st, false, out, ctx),
        Inline::Code(t) => {
            // Gaps beside inline code, the same as the edit surface
            // (`edit::text_layout`): a figure space on each side, and the
            // box reaches CODE_INNER_EM into each gap (decision 2026-11-13).
            use crate::edit::text_layout::{CODE_GAP_EM, CODE_INNER_EM, PAD_SIZE_PER_EM};
            let gap = || {
                span(iced_selection::selection::GAP)
                    .font(iced::Font::with_name("Inter"))
                    .size(size * CODE_GAP_EM * PAD_SIZE_PER_EM)
            };
            out.push(gap());
            let start = out.len();
            push_text_with_hl(t.as_str(), pal, size, &st, true, out, ctx);
            let end = out.len();
            for s in &mut out[start..end] {
                (s.padding.left, s.padding.right) = (0.0, 0.0);
            }
            if end > start {
                out[start].padding.left = size * CODE_INNER_EM;
                out[end - 1].padding.right = size * CODE_INNER_EM;
            }
            out.push(gap());
        }
        Inline::Math { text, shown, .. } => push_math(text, shown, pal, size, &st, out, ctx),
        Inline::Emph(c) => {
            for x in c {
                let mut child = st.clone();
                child.italic = true;
                push_span(x, out, pal, size, child, ctx);
            }
        }
        Inline::Strong(c) => {
            for x in c {
                let mut child = st.clone();
                child.bold = true;
                push_span(x, out, pal, size, child, ctx);
            }
        }
        Inline::Strike(c) => {
            for x in c {
                let mut child = st.clone();
                child.strike = true;
                push_span(x, out, pal, size, child, ctx);
            }
        }
        Inline::Highlight(c) => {
            for x in c {
                let mut child = st.clone();
                child.mark = true;
                push_span(x, out, pal, size, child, ctx);
            }
        }
        Inline::Link { url, children } => {
            for x in children {
                let mut child = st.clone();
                child.link = Some(url.clone());
                child.broken = ctx.broken_links.is_some_and(|b| b.contains(url));
                push_span(x, out, pal, size, child, ctx);
            }
        }
        Inline::Tag { tag, children } => match tag {
            InlineTag::Sub | InlineTag::Sup => {
                let up = *tag == InlineTag::Sup;
                push_script(children, up, out, pal, size, &st, ctx)
            }
            InlineTag::Underline => {
                for x in children {
                    let mut child = st.clone();
                    child.underline = true;
                    push_span(x, out, pal, size, child, ctx);
                }
            }
            InlineTag::Kbd => {
                let mut child = st.clone();
                child.key = true;
                for x in children {
                    match x {
                        Inline::Text(t) => push_text_with_hl(t, pal, size, &child, true, out, ctx),
                        x => push_span(x, out, pal, size, child.clone(), ctx),
                    }
                }
            }
        },
        // Placed beside the text by `cell_content`.
        Inline::Image { .. } => {}
    }
}

/// The fold-state key of a callout: its content hash, salted so it never
/// equals a heading's id in the same fold set.
pub fn callout_key(b: &Block) -> BlockId {
    BlockId(crate::parser::content_key(b) ^ 0xC0A1_1007_F01D_5EED)
}

/// The fold-state key of a code block: its content hash, salted so it never
/// equals a heading's or callout's key in the same fold set.
pub fn code_block_key(lang: Option<&str>, code: &str) -> BlockId {
    use std::hash::{DefaultHasher, Hash, Hasher};
    let mut h = DefaultHasher::new();
    (lang.unwrap_or(""), code).hash(&mut h);
    BlockId(h.finish() ^ 0xC0DE_B10C_E8DA_1107)
}

/// Push the [`code_block_key`] of every code block in `b`.
pub fn collect_code_keys(b: &Block, out: &mut Vec<BlockId>) {
    match b {
        Block::CodeBlock { lang, code, .. } => out.push(code_block_key(lang.as_deref(), code)),
        Block::Callout { blocks, .. } | Block::Blockquote(blocks) => {
            blocks.iter().for_each(|x| collect_code_keys(x, out))
        }
        Block::List { items, .. } => items
            .iter()
            .flat_map(|i| i.blocks.iter())
            .for_each(|x| collect_code_keys(x, out)),
        _ => {}
    }
}

/// Human-friendly label for a code fence info string.
pub(crate) fn code_lang_label(info: Option<&str>) -> String {
    let word = info
        .unwrap_or("")
        .split_whitespace()
        .next()
        .unwrap_or("")
        .trim();
    if word.is_empty() {
        return "Code".to_string();
    }
    match word.to_ascii_lowercase().as_str() {
        "rs" | "rust" => "Rust".to_string(),
        "py" | "python" => "Python".to_string(),
        "js" | "javascript" | "jsx" | "mjs" | "cjs" => "JavaScript".to_string(),
        "ts" | "typescript" | "tsx" => "TypeScript".to_string(),
        "sh" | "bash" | "zsh" | "shell" => "Bash".to_string(),
        "c" => "C".to_string(),
        "cpp" | "c++" | "cc" | "cxx" | "hpp" => "C++".to_string(),
        "go" | "golang" => "Go".to_string(),
        "html" | "htm" => "HTML".to_string(),
        "css" => "CSS".to_string(),
        "java" => "Java".to_string(),
        "json" => "JSON".to_string(),
        "md" | "markdown" => "Markdown".to_string(),
        "sql" => "SQL".to_string(),
        "toml" => "TOML".to_string(),
        "yaml" | "yml" => "YAML".to_string(),
        "txt" | "text" | "plain" => "Plain text".to_string(),
        _ => {
            let mut chars = word.chars();
            match chars.next() {
                Some(first) => format!("{}{}", first.to_uppercase(), chars.as_str()),
                None => "Code".to_string(),
            }
        }
    }
}

/// Number of lines in a code block, ignoring a single trailing newline.
pub(crate) fn code_line_count(code: &str) -> usize {
    let trimmed = code.trim_end_matches('\n');
    if trimmed.is_empty() {
        0
    } else {
        trimmed.lines().count()
    }
}

/// Push the [`callout_key`] of every foldable callout in `b`.
pub fn collect_callout_keys(b: &Block, out: &mut Vec<BlockId>) {
    match b {
        Block::Callout { blocks, fold, .. } => {
            if fold.is_some() {
                out.push(callout_key(b));
            }
            blocks.iter().for_each(|x| collect_callout_keys(x, out));
        }
        Block::Blockquote(blocks) => blocks.iter().for_each(|x| collect_callout_keys(x, out)),
        Block::List { items, .. } => items
            .iter()
            .flat_map(|i| i.blocks.iter())
            .for_each(|x| collect_callout_keys(x, out)),
        _ => {}
    }
}

/// The accent of a callout kind (Obsidian's families).
fn callout_color(kind: &str, pal: &Palette) -> iced::Color {
    callout_accent(callout_glyph(kind), pal)
}

/// The accent of the callouts that `icon` stands for.
pub(crate) fn callout_accent(icon: char, pal: &Palette) -> iced::Color {
    let dark = pal.is_dark();
    let c = |on_light: u32, on_dark: u32| {
        let rgb = if dark { on_dark } else { on_light };
        iced::Color::from_rgb8((rgb >> 16) as u8, (rgb >> 8) as u8, rgb as u8)
    };
    match icon {
        ic::LIGHTBULB | ic::CHECK => c(0x1a6b32, 0x5fc27e),
        ic::ALERT | ic::HELP => c(0x855300, 0xe5a84b),
        ic::ZAP | ic::BUG => c(0xb32738, 0xf7989d),
        ic::LIST => c(0x6a3cc4, 0xb39af5),
        ic::QUOTE => pal.muted,
        _ => c(0x1a5bb5, 0x74aef5),
    }
}

/// The icon beside a callout's title. It names the kind without relying on
/// color alone.
pub(crate) fn callout_glyph(kind: &str) -> char {
    match kind {
        "tip" | "hint" | "important" => ic::LIGHTBULB,
        "success" | "check" | "done" => ic::CHECK,
        "warning" | "caution" | "attention" => ic::ALERT,
        "question" | "help" | "faq" => ic::HELP,
        "danger" | "error" | "failure" | "fail" | "missing" => ic::ZAP,
        "bug" => ic::BUG,
        "example" => ic::LIST,
        "quote" | "cite" | "aside" | "details" => ic::QUOTE,
        _ => ic::INFO,
    }
}

/// A callout's box: its padding, the gap between its parts, and between its
/// icon and its title.
pub(crate) const CALLOUT_PADDING: Padding = Padding {
    top: 12.0,
    right: 16.0,
    bottom: 12.0,
    left: 16.0,
};
pub(crate) const CALLOUT_GAP: f32 = 6.0;
pub(crate) const CALLOUT_ICON_GAP: f32 = 8.0;

pub(crate) fn callout_fill(accent: iced::Color) -> iced::Color {
    iced::Color { a: 0.07, ..accent }
}

pub(crate) fn callout_border(accent: iced::Color) -> iced::Border {
    iced::Border {
        color: iced::Color { a: 0.22, ..accent },
        width: 1.0,
        radius: crate::theme::radius::MD.into(),
    }
}

#[allow(clippy::too_many_arguments)]
fn render_callout<'a>(
    b: &'a Block,
    kind: &'a str,
    title: &'a [Inline],
    blocks: &'a [Block],
    fold: Option<bool>,
    pal: &Palette,
    typ: &Typography,
    ctx: &mut HlCtx<'_>,
    img: &ImgCtx<'a>,
) -> Element<'a, Message> {
    let body = |c: Column<'a, Message>, ctx: &mut HlCtx<'_>| {
        blocks
            .iter()
            .fold(c, |c, b| c.push(render_part(b, pal, typ, ctx, img)))
    };
    // A footnote: its label, then its text, unboxed.
    if kind == "footnote" {
        ctx.skip(&crate::search::inlines_text(title));
        let label = text(format!("{}.", inline_to_plain(title)))
            .size(typ.body_size * 0.85)
            .color(pal.muted);
        return row![
            container(label).width(Length::Shrink).padding(Padding {
                top: 2.0,
                right: 6.0,
                ..Padding::ZERO
            }),
            body(Column::new().spacing(6), ctx).width(Length::Fill),
        ]
        .into();
    }
    let accent = callout_color(kind, pal);
    let key = callout_key(b);
    let toggled = img.toggled.is_some_and(|t| t.contains(&key));
    // Where nothing can be toggled (previews), every callout shows open.
    let folded = img.toggled.is_some() && fold.is_some_and(|f| f != toggled);
    let title_spans: Vec<RtSpan<'a>> = if title.is_empty() {
        Vec::new()
    } else {
        inline_spans_with_style(
            title,
            &Palette { fg: accent, ..*pal },
            typ.body_size,
            Style {
                bold: true,
                ..Style::default()
            },
            ctx,
        )
    };
    let default_title = match kind {
        "aside" => None,
        "details" => Some("Details".to_string()),
        k => Some(crate::compat::callout_default_title(k)),
    };
    let mut head = Row::new()
        .spacing(CALLOUT_ICON_GAP)
        .align_y(iced::Alignment::Center);
    if fold.is_some() {
        let glyph = if folded {
            crate::icon::ic::CHEVRON_RIGHT
        } else {
            crate::icon::ic::CHEVRON_DOWN
        };
        head = head.push(crate::icon::glyph(glyph, 14.0, accent));
    }
    let has_title = !title_spans.is_empty() || default_title.is_some();
    // Asides and `<details>` are plain boxes, not a kind of notice.
    if has_title && !matches!(kind, "aside" | "details") {
        head = head.push(crate::icon::glyph(
            callout_glyph(kind),
            typ.body_size,
            accent,
        ));
    }
    if !title_spans.is_empty() {
        head = head.push(rich_text_spaced(
            title_spans,
            typ.line_height,
            TextFills::of(pal),
        ));
    } else if let Some(t) = default_title.clone() {
        head = head.push(text(t).size(typ.body_size).color(accent).font(iced::Font {
            weight: iced::font::Weight::Bold,
            ..iced::Font::with_name("Inter")
        }));
    }
    let mut col = Column::new().spacing(CALLOUT_GAP);
    if has_title || fold.is_some() {
        let head: Element<'a, Message> = if fold.is_some() && img.toggled.is_some() {
            // A layer over the whole row, title text included, takes the
            // press: the title's selectable text would otherwise keep it.
            let hit = mouse_area(Space::new().width(Length::Fill).height(Length::Fill))
                .interaction(iced::mouse::Interaction::Pointer)
                .on_press(Message::ToggleCallout(key));
            stack![container(head).width(Length::Fill), hit].into()
        } else {
            head.into()
        };
        col = col.push(head);
    }
    if !folded {
        col = body(col, ctx);
    }
    let pal_c = *pal;
    container(col)
        .padding(CALLOUT_PADDING)
        .width(Length::Fill)
        .style(move |_| container::Style {
            background: Some(callout_fill(accent).into()),
            border: callout_border(accent),
            text_color: Some(pal_c.fg),
            ..Default::default()
        })
        .into()
}

fn inline_to_plain(v: &[Inline]) -> String {
    let mut s = String::new();
    fn go(i: &Inline, s: &mut String) {
        match i {
            Inline::Text(t) | Inline::Code(t) | Inline::Math { text: t, .. } => s.push_str(t),
            Inline::Emph(c)
            | Inline::Strong(c)
            | Inline::Strike(c)
            | Inline::Highlight(c)
            | Inline::Tag { children: c, .. }
            | Inline::Link { children: c, .. } => c.iter().for_each(|x| go(x, s)),
            Inline::Image { alt, .. } => s.push_str(alt),
        }
    }
    v.iter().for_each(|i| go(i, &mut s));
    s
}

/// `width` is the size the note asks for; the image never grows past the
/// text column. `in_cell` lets a drawing take only its own width.
fn render_image<'a>(
    url: &'a str,
    alt: &'a str,
    link: Option<&'a str>,
    width: Option<u32>,
    in_cell: bool,
    pal: &Palette,
    img: &ImgCtx<'a>,
) -> Element<'a, Message> {
    use crate::app::{is_remote_url, resolve_image_path};
    // A badge's placeholder still follows its link.
    let placeholder = |msg: String| -> Element<'a, Message> {
        let shown: Element<'a, Message> = text(msg).color(pal.muted).into();
        match link {
            Some(link) => linked_image(shown, link, url),
            None => shown,
        }
    };
    let bitmap = |h: iced::widget::image::Handle| -> Element<'a, Message> {
        let shown = image_widget(h);
        match width {
            Some(w) => container(shown.width(Length::Fill))
                .max_width(w as f32)
                .into(),
            None => shown.into(),
        }
    };
    let drawing = |h: iced::widget::svg::Handle| -> Element<'a, Message> {
        let shown = svg_widget(h);
        match width {
            Some(w) => container(shown).max_width(w as f32).into(),
            None if in_cell => shown.width(Length::Shrink).into(),
            None => shown.into(),
        }
    };
    let clickable = |image: Element<'a, Message>, key: String| match link {
        Some(link) => linked_image(image, link, url),
        None => zoomable(image, key),
    };
    if is_remote_url(url) {
        match img.cache.get(url) {
            Some(ImageState::Loaded(h)) => clickable(bitmap(h.clone()), url.to_string()),
            Some(ImageState::LoadedSvg { svg, .. }) => {
                clickable(drawing(svg.clone()), url.to_string())
            }
            _ if crate::net::is_offline() => {
                placeholder(format!("[image not loaded, offline: {alt} ({url})]"))
            }
            Some(ImageState::Failed) => placeholder(format!("[image failed: {alt} ({url})]")),
            _ => placeholder(format!("[loading: {alt} ({url})]")),
        }
    } else {
        // The open document's local images are read into the cache by a
        // Task (keyed by resolved path). Nothing here touches the filesystem.
        let Some(p) = resolve_image_path(url, img.current_file) else {
            return placeholder(format!("[image missing: {alt} ({url})]"));
        };
        let key = p.to_string_lossy().into_owned();
        match img.cache.get(&key) {
            Some(ImageState::Loaded(h)) => clickable(bitmap(h.clone()), key),
            Some(ImageState::LoadedSvg { svg, .. }) => clickable(drawing(svg.clone()), key),
            Some(ImageState::Failed) => placeholder(format!("[image missing: {alt} ({url})]")),
            Some(ImageState::Loading) => placeholder(format!("[loading: {alt} ({url})]")),
            // Not read ahead (an image added while editing, or a preview of
            // another file): let the renderer load the path lazily.
            None => {
                let is_svg = p
                    .extension()
                    .and_then(|e| e.to_str())
                    .is_some_and(|e| e.eq_ignore_ascii_case("svg"));
                if is_svg {
                    clickable(drawing(iced::widget::svg::Handle::from_path(p)), key)
                } else {
                    clickable(bitmap(p.into()), key)
                }
            }
        }
    }
}

/// What the image viewer opens for an image written as `url`: the URL of
/// a remote image, the resolved path of a local one (the image cache key).
fn image_key(url: &str, current_file: Option<&Path>) -> String {
    if crate::app::is_remote_url(url) {
        return url.to_string();
    }
    crate::app::resolve_image_path(url, current_file)
        .map(|p| p.to_string_lossy().into_owned())
        .unwrap_or_else(|| url.to_string())
}

/// An image wrapped in a link (a badge): a click follows the link instead
/// of opening the image viewer, and the pointer shows the destination.
fn linked_image<'a>(image: Element<'a, Message>, link: &str, url: &str) -> Element<'a, Message> {
    let source = linked_image_source(link, url);
    mouse_area(image)
        .interaction(iced::mouse::Interaction::Pointer)
        .on_press(Message::OpenLink(link.to_string()))
        .on_enter(Message::LinkHovered(link.to_string(), source))
        .on_exit(Message::LinkLeft(link.to_string(), source))
        .into()
}

/// The hover source of a linked image: its link and picture, so it stays
/// the same across rebuilds and reloads. The top bit keeps it apart from
/// the reader text widgets' ids, which count up from 1.
fn linked_image_source(link: &str, url: &str) -> u64 {
    use std::hash::{DefaultHasher, Hash, Hasher};
    let mut h = DefaultHasher::new();
    link.hash(&mut h);
    url.hash(&mut h);
    h.finish() | (1 << 63)
}

/// An image that opens the image viewer on click, with the zoom-in cursor
/// that says so.
fn zoomable<'a>(image: impl Into<Element<'a, Message>>, key: String) -> Element<'a, Message> {
    mouse_area(image)
        .interaction(iced::mouse::Interaction::ZoomIn)
        .on_press(Message::OpenImageZoom(key))
        .into()
}

/// Render a `Block::Diagram { kind: Math }`. Unlike mermaid/dot diagrams,
/// display math reads as document content, not a figure — so no card and
/// no border. Just the centered formula on its own line, with a copy
/// button at the right that shows while the pointer is over it.
///
/// - `Ready` → centered image of the rendered SVG; its button copies the LaTeX.
/// - `Pending` / cache miss → faded centered source.
/// - `Err(msg)` → centered source + a small error chip (tooltip carries detail).
fn render_math_block<'a>(
    hash: u64,
    source: &'a str,
    pal: &Palette,
    typ: &Typography,
    img: &ImgCtx<'a>,
) -> Element<'a, Message> {
    let key = (hash, img.diagram_theme_id);
    match img.diagram_cache.peek(&key) {
        Some(DiagramState::Ready {
            inline, device_w, ..
        }) => {
            // The inline raster is RASTER_SCALE× the intrinsic size; draw it at
            // intrinsic logical width so the formula matches its design size
            // instead of rendering 2× too large.
            let logical_w = *device_w as f32 / crate::diagram::RASTER_SCALE;
            let el = image_widget(inline.clone())
                .width(Length::Fixed(logical_w))
                .height(Length::Shrink)
                .content_fit(iced::ContentFit::Contain);
            // Equal side padding keeps the formula centered and clear of
            // the copy button; a click on the formula itself does nothing.
            let formula = container(el)
                .center_x(Length::Fill)
                .padding(Padding::from([8.0, COPY_BUTTON_CLEARANCE]));
            let copied = img.copied == Some(copy_key(source));
            HoverReveal::new(formula, copy_button(source, "Copy Math", copied, pal))
                .pinned(copied)
                .into()
        }
        Some(DiagramState::Err(msg)) => {
            let body = container(
                text(source)
                    .font(crate::fonts::MONO)
                    .size(typ.code_size)
                    .color(pal.fg),
            )
            .center_x(Length::Fill);
            let chip = container(chip(pal, "⚠ math error", pal.fg))
                .padding(Padding::from([4, 0]))
                .align_x(iced::alignment::Horizontal::Center)
                .width(Length::Fill);
            let stacked: Element<'_, Message> =
                Column::new().spacing(4).push(body).push(chip).into();
            tooltip(
                stacked,
                container(text(msg.clone()).color(pal.fg).size(12))
                    .padding(Padding::from([4, 8]))
                    .style({
                        let pal_t = *pal;
                        move |_| container::Style {
                            background: Some(pal_t.surface_alt.into()),
                            border: iced::Border {
                                color: pal_t.rule,
                                width: 1.0,
                                radius: crate::theme::radius::SM.into(),
                            },
                            ..Default::default()
                        }
                    }),
                iced::widget::tooltip::Position::Top,
            )
            .into()
        }
        _ => {
            let mut color = pal.fg;
            color.a *= 0.45;
            container(
                text(source)
                    .font(crate::fonts::MONO)
                    .size(typ.code_size)
                    .color(color),
            )
            .center_x(Length::Fill)
            .padding(Padding::from([4, 0]))
            .into()
        }
    }
}

/// Render a `Block::Diagram`. Looks up `(hash, theme_id)` in the cache.
///
/// - `Ready` → `iced::svg` with a hover overlay (zoom + copy icons).
/// - `Pending` / cache miss → faded source code block + "rendering" chip.
/// - `Err(msg)` → source code block + error chip wrapped in a tooltip.
///
/// T4 owns task dispatch; this function never kicks off a render.
fn render_diagram<'a>(
    hash: u64,
    source: &'a str,
    pal: &Palette,
    typ: &Typography,
    img: &ImgCtx<'a>,
) -> Element<'a, Message> {
    let key = (hash, img.diagram_theme_id);
    let state = img.diagram_cache.peek(&key);

    match state {
        Some(DiagramState::Ready { inline, .. }) => {
            let pal_c = *pal;
            // Use the pre-rasterized RGBA handle for inline display. This
            // bypasses iced_wgpu's per-redraw SVG parse step that the old
            // `svg::Handle::from_memory` path triggered.
            let inline_el = image_widget(inline.clone())
                .width(Length::Fill)
                .height(Length::Shrink)
                .content_fit(iced::ContentFit::Contain);
            let body = container(inline_el)
                .padding(Padding::from(10))
                .max_height(600.0)
                .width(Length::Fill)
                .style(move |_| container::Style {
                    background: Some(pal_c.code_bg.into()),
                    border: iced::Border {
                        color: pal_c.code_border,
                        width: 1.0,
                        radius: crate::theme::radius::MD.into(),
                    },
                    ..Default::default()
                });
            // Whole-area click → zoom (mirrors image click-to-zoom UX).
            let clickable = crate::app::reader_tip(
                mouse_area(body)
                    .interaction(iced::mouse::Interaction::Pointer)
                    .on_press(Message::DiagramZoom(hash)),
                "Click to enlarge",
                tooltip::Position::FollowCursor,
                pal_c,
            );
            let copied = img.copied == Some(copy_key(source));
            HoverReveal::new(
                clickable,
                copy_button(source, "Copy Source", copied, &pal_c),
            )
            .pinned(copied)
            .into()
        }
        Some(DiagramState::Err(msg)) => {
            let body = source_code_block(source, pal, typ, 1.0);
            let chip = chip(pal, "⚠ error", pal.fg);
            let overlay = container(chip)
                .padding(Padding::from([6, 8]))
                .align_x(iced::alignment::Horizontal::Right)
                .align_y(iced::alignment::Vertical::Bottom)
                .width(Length::Fill)
                .height(Length::Fill);
            let stacked: Element<'_, Message> = stack![body, overlay].into();
            tooltip(
                stacked,
                container(text(msg.clone()).color(pal.fg).size(12))
                    .padding(Padding::from([4, 8]))
                    .style({
                        let pal_t = *pal;
                        move |_| container::Style {
                            background: Some(pal_t.surface_alt.into()),
                            border: iced::Border {
                                color: pal_t.rule,
                                width: 1.0,
                                radius: crate::theme::radius::SM.into(),
                            },
                            ..Default::default()
                        }
                    }),
                iced::widget::tooltip::Position::Top,
            )
            .into()
        }
        // Pending or cache miss.
        _ => {
            let body = source_code_block(source, pal, typ, 0.45);
            let chip = chip(pal, "rendering…", pal.muted);
            let overlay = container(chip)
                .padding(Padding::from([6, 8]))
                .align_x(iced::alignment::Horizontal::Right)
                .align_y(iced::alignment::Vertical::Bottom)
                .width(Length::Fill)
                .height(Length::Fill);
            stack![body, overlay].into()
        }
    }
}

/// Render a diagram's raw source as a monospace block — mirrors the
/// `Block::CodeBlock` container styling. `opacity` is currently used only as
/// a hint for color fade (Iced 0.14 has no widget-level opacity); we fold it
/// into the text color alpha so Pending sources read as visually faded.
fn source_code_block<'a>(
    source: &'a str,
    pal: &Palette,
    typ: &Typography,
    opacity: f32,
) -> Element<'a, Message> {
    let pal_c = *pal;
    let mut color = pal_c.fg;
    color.a = (color.a * opacity).clamp(0.0, 1.0);
    container(
        text(source)
            .font(crate::fonts::MONO)
            .size(typ.code_size)
            .line_height(CODE_LINE_HEIGHT)
            .color(color),
    )
    .padding(Padding::from([12, 16]))
    .style(move |_| container::Style {
        background: Some(pal_c.code_bg.into()),
        border: iced::Border {
            color: pal_c.code_border,
            width: 1.0,
            radius: crate::theme::radius::MD.into(),
        },
        ..Default::default()
    })
    .width(Length::Fill)
    .into()
}

/// Small pill used by Pending / Err overlays.
fn chip<'a>(pal: &Palette, label: &'a str, fg: iced::Color) -> Element<'a, Message> {
    let pal_c = *pal;
    container(text(label).size(11).color(fg))
        .padding(Padding::from([2, 8]))
        .style(move |_| container::Style {
            background: Some(pal_c.chip().into()),
            border: iced::Border {
                color: pal_c.border(),
                width: 1.0,
                radius: crate::theme::radius::XS.into(),
            },
            ..Default::default()
        })
        .into()
}

/// Space between list items, and between the blocks of one item.
pub(crate) const LIST_ITEM_GAP: f32 = 5.0;

/// Width of a list's marker column: every item's text starts at the same
/// x, wide enough for the longest number (`100.`). `first` is the number of
/// an ordered list's first item.
fn list_marker_width(first: Option<u64>, items: usize, body_size: f32) -> f32 {
    let digits = match first {
        Some(first) => {
            (first.saturating_add(items as u64).saturating_sub(1))
                .max(1)
                .ilog10() as f32
                + 1.0
        }
        None => 1.0,
    };
    marker_width(digits, body_size)
}

/// Width of the marker column of a list whose longest number has `digits`
/// digits.
pub(crate) fn marker_width(digits: f32, body_size: f32) -> f32 {
    body_size * (1.0 + 0.62 * digits)
}

fn render_list<'a>(
    first: Option<u64>,
    items: &'a [ListItem],
    pal: &Palette,
    typ: &Typography,
    ctx: &mut HlCtx<'_>,
    img: &ImgCtx<'a>,
) -> Element<'a, Message> {
    let marker_width = list_marker_width(first, items.len(), typ.body_size);
    items
        .iter()
        .enumerate()
        .fold(Column::new().spacing(LIST_ITEM_GAP), |col, (idx, it)| {
            col.push(list_item(
                first.map(|n| n.saturating_add(idx as u64)),
                marker_width,
                it,
                pal,
                typ,
                ctx,
                img,
            ))
        })
        .into()
}

#[allow(clippy::too_many_arguments)]
fn list_item<'a>(
    number: Option<u64>,
    marker_width: f32,
    it: &'a ListItem,
    pal: &Palette,
    typ: &Typography,
    ctx: &mut HlCtx<'_>,
    img: &ImgCtx<'a>,
) -> Element<'a, Message> {
    let line = typ.body_size * typ.line_height;
    let marker: Element<'a, Message> = match it.task {
        Some(checked) => task_checkbox(checked, line, pal),
        None => {
            let bullet = match number {
                Some(n) => format!("{n}."),
                None => "•".to_string(),
            };
            text(bullet)
                .color(pal.muted)
                .size(typ.body_size)
                .line_height(iced::widget::text::LineHeight::Relative(typ.line_height))
                .into()
        }
    };
    let inner = it
        .blocks
        .iter()
        .fold(Column::new().spacing(LIST_ITEM_GAP), |c, b| {
            c.push(render_part(b, pal, typ, ctx, img))
        });
    row![container(marker).width(Length::Fixed(marker_width)), inner].into()
}

fn long_list<'a>(
    first: Option<u64>,
    items: &'a [ListItem],
    pal: &Palette,
    typ: &Typography,
    ctx: &HlCtx<'_>,
    img: &ImgCtx<'a>,
    long: LongRows,
) -> Element<'a, Message> {
    let (pal, typ, img) = (*pal, *typ, *img);
    let marker_width = list_marker_width(first, items.len(), typ.body_size);
    let search = RowSearch::new(ctx, items.len(), |row| {
        crate::search::item_text(&items[row]).into()
    });
    RowColumn::new(
        items.len(),
        source_of(items),
        metrics_of(&typ),
        move |row, width| {
            let width = width - marker_width;
            let blocks = &items[row].blocks;
            let text: f32 = blocks
                .iter()
                .map(|b| match b {
                    Block::Paragraph(inlines) => {
                        wrapped_lines(inline_ems(inlines) * typ.body_size, width)
                            * typ.body_size
                            * paragraph_line_height(inlines, typ.line_height)
                    }
                    _ => crate::virt::estimate_height(b),
                })
                .sum();
            let gaps = blocks.len().saturating_sub(1) as f32 * LIST_ITEM_GAP;
            (text + gaps).max(typ.body_size * typ.line_height)
        },
        move |row| {
            let mut ctx = search.ctx(row, &pal, &img);
            list_item(
                first.map(|n| n.saturating_add(row as u64)),
                marker_width,
                &items[row],
                &pal,
                &typ,
                &mut ctx,
                &img,
            )
        },
    )
    .spacing(LIST_ITEM_GAP)
    .in_reader(long.in_reader)
    .into()
}

/// Side of a task item's checkbox.
pub(crate) const TASK_BOX: f32 = 14.0;

/// A task item's checkbox, centered on the item's first line. The reader
/// does not write the file, so it is read-only: a not-allowed cursor and a
/// tooltip that says so.
fn task_checkbox<'a>(checked: bool, line: f32, pal: &Palette) -> Element<'a, Message> {
    let pal_c = *pal;
    let mark: Element<'a, Message> = if checked {
        crate::icon::glyph(crate::icon::ic::CHECK, 11.0, pal_c.accent_fg).into()
    } else {
        Space::new().into()
    };
    let face = container(mark)
        .center_x(Length::Fixed(TASK_BOX))
        .center_y(Length::Fixed(TASK_BOX))
        .style(move |_| container::Style {
            background: checked.then(|| pal_c.accent.into()),
            border: iced::Border {
                color: if checked { pal_c.accent } else { pal_c.muted },
                width: 1.5,
                radius: crate::theme::radius::XS.into(),
            },
            ..Default::default()
        });
    let cell = container(face).center_y(Length::Fixed(line));
    crate::app::reader_tip(
        mouse_area(cell).interaction(iced::mouse::Interaction::NotAllowed),
        "Read-only",
        tooltip::Position::Top,
        pal_c,
    )
}

/// Whether a table's header row is drawn: a blank one is left out.
pub fn shows_header(headers: &[Vec<Inline>], rows: &[Vec<Vec<Inline>>]) -> bool {
    rows.is_empty() || headers.iter().any(|cell| !cell.is_empty())
}

/// A table's content by row as shown: a header, then the body. A table with
/// a blank header (HTML tables without `<th>`, `| | |`) starts at its body.
#[derive(Clone, Copy)]
struct TableData<'a> {
    aligns: &'a [Align],
    headers: &'a [Vec<Inline>],
    rows: &'a [Vec<Vec<Inline>>],
}

impl<'a> TableData<'a> {
    fn has_header(&self) -> bool {
        shows_header(self.headers, self.rows)
    }

    fn row_count(&self) -> usize {
        self.rows.len() + usize::from(self.has_header())
    }

    fn columns(&self) -> usize {
        self.headers
            .len()
            .max(self.rows.iter().map(|r| r.len()).max().unwrap_or(0))
            .max(1)
    }

    fn row(&self, row: usize) -> &'a [Vec<Inline>] {
        match (self.has_header(), row) {
            (true, 0) => self.headers,
            (true, row) => &self.rows[row - 1],
            (false, row) => &self.rows[row],
        }
    }

    fn style(&self, pal: &Palette) -> TableStyle {
        let mut style = TableStyle::from_palette(pal);
        if !self.has_header() {
            style.header_bg = iced::Color::TRANSPARENT;
        }
        style
    }

    fn cell(
        &self,
        row: usize,
        column: usize,
        pal: &Palette,
        typ: &Typography,
        ctx: &mut HlCtx<'_>,
        img: &ImgCtx<'a>,
    ) -> Element<'a, Message> {
        let align = match self.aligns.get(column) {
            Some(Align::Center) => iced::alignment::Horizontal::Center,
            Some(Align::Right) => iced::alignment::Horizontal::Right,
            _ => iced::alignment::Horizontal::Left,
        };
        let content = match self.row(row).get(column) {
            Some(cell) => {
                let bold = row == 0 && self.has_header();
                cell_content(cell, bold, align, pal, typ, ctx, img)
            }
            None => text("").into(),
        };
        AdaptiveTableCell::new(content, align).into()
    }
}

/// The text of a cell; its images stand between the text around them,
/// side by side while they fit.
fn cell_content<'a>(
    cell: &'a [Inline],
    bold: bool,
    align: iced::alignment::Horizontal,
    pal: &Palette,
    typ: &Typography,
    ctx: &mut HlCtx<'_>,
    img: &ImgCtx<'a>,
) -> Element<'a, Message> {
    let mut words = |part: &'a [Inline]| {
        let style = Style {
            bold,
            ..Style::default()
        };
        let spans = inline_spans_with_style(part, pal, typ.body_size, style, ctx);
        rich_text_aligned(spans, align, TextFills::of(pal))
    };
    if !cell.iter().any(is_image) {
        return words(cell);
    }
    let mut parts: Vec<Element<'a, Message>> = Vec::new();
    for part in cell.chunk_by(|a, b| !is_image(a) && !is_image(b)) {
        match part {
            [Inline::Image {
                url,
                alt,
                link,
                width,
            }] => {
                let current_file = img.current_file;
                let shown = render_image(url, alt, link.as_deref(), *width, true, pal, img);
                parts.push(
                    TargetMark::new(
                        move || ReaderTarget::Image {
                            key: image_key(url, current_file),
                            link: link.clone(),
                        },
                        shown,
                    )
                    .into(),
                );
            }
            blank if is_blank(blank) => {}
            part => parts.push(words(part)),
        }
    }
    Row::with_children(parts)
        .spacing(6)
        .align_y(iced::Alignment::Center)
        .wrap()
        .align_x(align)
        .into()
}

fn is_image(i: &Inline) -> bool {
    matches!(i, Inline::Image { .. })
}

fn is_blank(part: &[Inline]) -> bool {
    part.iter()
        .all(|i| matches!(i, Inline::Text(t) if t.trim().is_empty()))
}

/// The texts [`cell_content`] draws for `cell`, in order: images split them.
pub fn cell_texts(cell: &[Inline]) -> Vec<&[Inline]> {
    if !cell.iter().any(is_image) {
        return vec![cell];
    }
    cell.chunk_by(|a, b| !is_image(a) && !is_image(b))
        .filter(|part| !is_image(&part[0]) && !is_blank(part))
        .collect()
}

fn render_table<'a>(
    table: TableData<'a>,
    pal: &Palette,
    typ: &Typography,
    ctx: &mut HlCtx<'_>,
    img: &ImgCtx<'a>,
) -> Element<'a, Message> {
    let columns = table.columns();
    let mut cells = Vec::with_capacity(table.row_count() * columns);
    for row in 0..table.row_count() {
        for column in 0..columns {
            cells.push(table.cell(row, column, pal, typ, ctx, img));
        }
    }
    let viewport = Rc::new(Cell::new(0.0_f32));
    let widget = AdaptiveTable::new(columns, cells, table.style(pal), viewport.clone())
        .width(Length::Shrink);
    table_scroller(widget, viewport, None, pal, ctx.recently_scrolled)
}

/// Puts a table in its horizontal scrollable. `viewport` receives the width
/// the table may take, `band` the reader's viewport.
fn table_scroller<'a>(
    table: impl Into<Element<'a, Message>>,
    viewport: Rc<Cell<f32>>,
    band: Option<Rc<Cell<Option<Band>>>>,
    pal: &Palette,
    recently_scrolled: bool,
) -> Element<'a, Message> {
    let pal_t = *pal;
    let scroller = scrollable(table)
        .width(Length::Fill)
        .height(Length::Shrink)
        .on_scroll(|_| Message::TableScrolled)
        .style(move |_, status| {
            crate::app::sleek_scrollable_style(status, pal_t, recently_scrolled)
        })
        .direction(scrollable::Direction::Horizontal(
            scrollable::Scrollbar::new()
                .width(6.0)
                .scroller_width(6.0)
                .margin(2.0),
        ));

    TableViewport {
        content: scroller.into(),
        viewport,
        band,
        edges: (false, false),
        shade: crate::theme::shadow::OVERFLOW_EDGE,
    }
    .into()
}

/// Cells per column that a long table measures to size its columns: the
/// ones that look widest.
const MEASURED_CELLS: usize = 12;

#[allow(clippy::too_many_arguments)]
fn long_table<'a>(
    data: TableData<'a>,
    pal: &Palette,
    typ: &Typography,
    ctx: &HlCtx<'_>,
    img: &ImgCtx<'a>,
    long: LongRows,
) -> Element<'a, Message> {
    let (pal, typ, img) = (*pal, *typ, *img);
    let columns = data.columns();
    let rows = data.rows;
    let count = data.row_count();
    let search = RowSearch::new(ctx, count, |row| {
        crate::search::cells_text(data.row(row)).into()
    });
    let style = data.style(&pal);
    let viewport = Rc::new(Cell::new(0.0_f32));
    let band = Rc::new(Cell::new(None));
    let widths: Rc<RefCell<Vec<f32>>> = Rc::default();
    let row_widths = widths.clone();
    let cell_widths = widths.clone();
    let measuring = search.clone();
    let list = RowColumn::new(
        count,
        source_of(rows),
        metrics_of(&typ),
        move |row, _| {
            let widths = row_widths.borrow();
            let lines = data
                .row(row)
                .iter()
                .zip(widths.iter())
                .map(|(cell, width)| {
                    let text = width - TABLE_CELL_PADDING.x();
                    wrapped_lines(inline_ems(cell) * typ.body_size, text)
                })
                .fold(1.0, f32::max);
            lines * typ.body_size * DEFAULT_LINE_HEIGHT + TABLE_CELL_PADDING.y()
        },
        move |row| {
            let mut ctx = search.ctx(row, &pal, &img);
            let cells = (0..columns)
                .map(|column| data.cell(row, column, &pal, &typ, &mut ctx, &img))
                .collect();
            Element::new(LongTableRow {
                cells,
                widths: cell_widths.clone(),
            })
        },
    )
    .spacing(style.row_rule)
    .in_reader(long.in_reader)
    .band(band.clone());

    let table = LongTable {
        columns,
        source: source_of(rows),
        metrics: metrics_of(&typ),
        style,
        viewport: viewport.clone(),
        widths,
        widest: Box::new(move |column| {
            let mut wide: Vec<(f32, usize)> = (1..count)
                .filter_map(|row| Some((inline_ems(data.row(row).get(column)?), row)))
                .collect();
            let top = MEASURED_CELLS.min(wide.len());
            if top < wide.len() {
                wide.select_nth_unstable_by(top, |a, b| b.0.total_cmp(&a.0));
            }
            std::iter::once(0)
                .chain(wide[..top].iter().map(|(_, row)| *row))
                .map(|row| {
                    let mut ctx = measuring.ctx(row, &pal, &img);
                    data.cell(row, column, &pal, &typ, &mut ctx, &img)
                })
                .collect()
        }),
        rows: list.into(),
    };
    table_scroller(
        Element::new(table),
        viewport,
        Some(band),
        &pal,
        ctx.recently_scrolled,
    )
}

/// One row of a [`LongTable`]: its cells at the table's column widths.
struct LongTableRow<'a> {
    cells: Vec<Element<'a, Message>>,
    widths: Rc<RefCell<Vec<f32>>>,
}

impl Widget<Message, iced::Theme, iced::Renderer> for LongTableRow<'_> {
    fn size(&self) -> Size<Length> {
        Size::new(Length::Fill, Length::Shrink)
    }

    fn children(&self) -> Vec<Tree> {
        self.cells.iter().map(Tree::new).collect()
    }

    fn diff(&self, tree: &mut Tree) {
        tree.diff_children(&self.cells);
    }

    fn layout(
        &mut self,
        tree: &mut Tree,
        renderer: &iced::Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        let widths = self.widths.borrow();
        let (mut x, mut height) = (0.0, 0.0_f32);
        let cells = self
            .cells
            .iter_mut()
            .zip(&mut tree.children)
            .zip(widths.iter())
            .map(|((cell, state), width)| {
                let node = cell
                    .as_widget_mut()
                    .layout(state, renderer, &cell_limits(*width))
                    .move_to((x, 0.0));
                x += width;
                height = height.max(node.size().height);
                node
            })
            .collect();
        layout::Node::with_children(Size::new(limits.max().width, height), cells)
    }

    fn update(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        renderer: &iced::Renderer,
        clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, Message>,
        viewport: &Rectangle,
    ) {
        for ((cell, state), layout) in self
            .cells
            .iter_mut()
            .zip(&mut tree.children)
            .zip(layout.children())
        {
            cell.as_widget_mut().update(
                state, event, layout, cursor, renderer, clipboard, shell, viewport,
            );
        }
    }

    fn draw(
        &self,
        tree: &Tree,
        renderer: &mut iced::Renderer,
        theme: &iced::Theme,
        style: &renderer::Style,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        for ((cell, state), layout) in self.cells.iter().zip(&tree.children).zip(layout.children())
        {
            cell.as_widget()
                .draw(state, renderer, theme, style, layout, cursor, viewport);
        }
    }

    fn mouse_interaction(
        &self,
        tree: &Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
        renderer: &iced::Renderer,
    ) -> mouse::Interaction {
        self.cells
            .iter()
            .zip(&tree.children)
            .zip(layout.children())
            .map(|((cell, state), layout)| {
                cell.as_widget()
                    .mouse_interaction(state, layout, cursor, viewport, renderer)
            })
            .max()
            .unwrap_or_default()
    }

    fn operate(
        &mut self,
        tree: &mut Tree,
        layout: Layout<'_>,
        renderer: &iced::Renderer,
        operation: &mut dyn Operation,
    ) {
        for ((cell, state), layout) in self
            .cells
            .iter_mut()
            .zip(&mut tree.children)
            .zip(layout.children())
        {
            cell.as_widget_mut()
                .operate(state, layout, renderer, operation);
        }
    }
}

/// An [`AdaptiveTable`] that lays out only the rows near the viewport. Its
/// columns are sized from the cells that look widest instead of from all.
struct LongTable<'a> {
    columns: usize,
    source: (usize, usize),
    metrics: u64,
    style: TableStyle,
    viewport: Rc<Cell<f32>>,
    /// Column widths, shared with the rows.
    widths: Rc<RefCell<Vec<f32>>>,
    /// The cells to size a column from.
    #[allow(clippy::type_complexity)]
    widest: Box<dyn Fn(usize) -> Vec<Element<'a, Message>> + 'a>,
    /// A [`RowColumn`] of [`LongTableRow`]s.
    rows: Element<'a, Message>,
}

#[derive(Default)]
struct LongTableState {
    source: (usize, usize),
    metrics: u64,
    natural: Vec<f32>,
}

impl Widget<Message, iced::Theme, iced::Renderer> for LongTable<'_> {
    fn size(&self) -> Size<Length> {
        Size::new(Length::Shrink, Length::Shrink)
    }

    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<LongTableState>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(LongTableState::default())
    }

    fn children(&self) -> Vec<Tree> {
        vec![Tree::new(&self.rows)]
    }

    fn diff(&self, tree: &mut Tree) {
        tree.diff_children(std::slice::from_ref(&self.rows));
    }

    fn layout(
        &mut self,
        tree: &mut Tree,
        renderer: &iced::Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        let state = tree.state.downcast_mut::<LongTableState>();
        if state.natural.len() != self.columns
            || state.source != self.source
            || state.metrics != self.metrics
        {
            let measure =
                layout::Limits::new(Size::ZERO, Size::new(limits.max().width, f32::INFINITY))
                    .width(Length::Shrink);
            state.natural = (0..self.columns)
                .map(|column| {
                    (self.widest)(column)
                        .iter_mut()
                        .map(|cell| {
                            let mut tree = Tree::new(&*cell);
                            cell.as_widget_mut()
                                .layout(&mut tree, renderer, &measure)
                                .size()
                                .width
                        })
                        .fold(MIN_COLUMN_WIDTH, f32::max)
                        .min(MAX_COLUMN_WIDTH)
                })
                .collect();
            state.source = self.source;
            state.metrics = self.metrics;
        }
        let widths = fit_table_columns(&state.natural, self.viewport.get(), 0.0, MIN_COLUMN_WIDTH);
        let width = widths.iter().sum();
        *self.widths.borrow_mut() = widths;
        let rows = self.rows.as_widget_mut().layout(
            &mut tree.children[0],
            renderer,
            &layout::Limits::new(Size::ZERO, Size::new(width, f32::INFINITY)),
        );
        layout::Node::with_children(rows.size(), vec![rows])
    }

    fn draw(
        &self,
        tree: &Tree,
        renderer: &mut iced::Renderer,
        theme: &iced::Theme,
        style: &renderer::Style,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        let bounds = layout.bounds();
        let rows = only_child(layout);
        // Rows that are laid out; only those can be in view.
        let shown: Vec<Rectangle> = rows.children().map(|row| row.bounds()).collect();
        self.style.draw_body(renderer, bounds);
        if let Some(header) = shown.first().filter(|row| row.y <= bounds.y) {
            self.style.draw_header(renderer, bounds, header.height, 2);
        }
        self.rows.as_widget().draw(
            &tree.children[0],
            renderer,
            theme,
            style,
            rows,
            cursor,
            viewport,
        );
        for row in &shown {
            let bottom = row.y + row.height;
            if bottom + self.style.row_rule < bounds.y + bounds.height {
                self.style.draw_rule(renderer, bounds, bottom);
            }
        }
        self.style.draw_frame(renderer, bounds);
    }

    fn update(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        renderer: &iced::Renderer,
        clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, Message>,
        viewport: &Rectangle,
    ) {
        self.rows.as_widget_mut().update(
            &mut tree.children[0],
            event,
            only_child(layout),
            cursor,
            renderer,
            clipboard,
            shell,
            viewport,
        );
    }

    fn mouse_interaction(
        &self,
        tree: &Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
        renderer: &iced::Renderer,
    ) -> mouse::Interaction {
        self.rows.as_widget().mouse_interaction(
            &tree.children[0],
            only_child(layout),
            cursor,
            viewport,
            renderer,
        )
    }

    fn operate(
        &mut self,
        tree: &mut Tree,
        layout: Layout<'_>,
        renderer: &iced::Renderer,
        operation: &mut dyn Operation,
    ) {
        self.rows.as_widget_mut().operate(
            &mut tree.children[0],
            only_child(layout),
            renderer,
            operation,
        );
    }
}

fn only_child(layout: Layout<'_>) -> Layout<'_> {
    layout.children().next().expect("one child")
}

/// Wraps the table's horizontal scrollable and publishes the width it is
/// offered, because `scrollable` hides that width from its child. It also
/// shades each side the table overflows on, read from the scrollable's
/// offset after every layout and event.
struct TableViewport<'a, Message, Theme, Renderer> {
    content: Element<'a, Message, Theme, Renderer>,
    viewport: Rc<Cell<f32>>,
    /// Receives the reader's viewport in table coordinates, for a table that
    /// lays out only part of its rows: `scrollable` hides that one too.
    band: Option<Rc<Cell<Option<Band>>>>,
    /// Whether more of the table lies past the left and right edges.
    edges: (bool, bool),
    shade: iced::Color,
}

/// Width of the shade at an edge a wide table overflows.
const TABLE_EDGE_SHADE: f32 = 16.0;

/// Whether a table scrolled `offset` px into `content` px, shown in
/// `viewport` px, has more to see on the left and on the right.
fn table_overflow(offset: f32, viewport: f32, content: f32) -> (bool, bool) {
    // Half a pixel of slack: layout rounding never shows a shade.
    (offset > 0.5, offset + viewport < content - 0.5)
}

/// Shades the (left, right) sides of a table in `bounds` where it goes on.
pub(crate) fn draw_overflow_shade<Renderer: renderer::Renderer>(
    renderer: &mut Renderer,
    bounds: Rectangle,
    (left, right): (bool, bool),
    shade: iced::Color,
) {
    let clear = iced::Color { a: 0.0, ..shade };
    let width = TABLE_EDGE_SHADE.min(bounds.width / 2.0);
    // Each shade runs from the edge (dark) inward (clear).
    for (shown, x, angle) in [
        (left, bounds.x, std::f32::consts::FRAC_PI_2),
        (
            right,
            bounds.x + bounds.width - width,
            3.0 * std::f32::consts::FRAC_PI_2,
        ),
    ] {
        if !shown {
            continue;
        }
        let gradient = iced::gradient::Linear::new(iced::Radians(angle))
            .add_stop(0.0, shade)
            .add_stop(1.0, clear);
        renderer.fill_quad(
            renderer::Quad {
                bounds: Rectangle {
                    x,
                    y: bounds.y,
                    width,
                    height: bounds.height,
                },
                ..renderer::Quad::default()
            },
            Background::Gradient(gradient.into()),
        );
    }
}

/// Reads a scrollable's offset without visiting its content.
struct OverflowProbe(Option<(bool, bool)>);

impl Operation for OverflowProbe {
    fn traverse(&mut self, _operate: &mut dyn FnMut(&mut dyn Operation)) {}

    fn scrollable(
        &mut self,
        _id: Option<&iced::widget::Id>,
        bounds: Rectangle,
        content_bounds: Rectangle,
        translation: Vector,
        _state: &mut dyn iced::advanced::widget::operation::Scrollable,
    ) {
        self.0 = Some(table_overflow(
            translation.x,
            bounds.width,
            content_bounds.width,
        ));
    }
}

impl<Message, Theme, Renderer> TableViewport<'_, Message, Theme, Renderer>
where
    Renderer: renderer::Renderer,
{
    fn probe_edges(&mut self, tree: &mut Tree, layout: Layout<'_>, renderer: &Renderer) {
        let mut probe = OverflowProbe(None);
        self.content
            .as_widget_mut()
            .operate(tree, layout, renderer, &mut probe);
        self.edges = probe.0.unwrap_or((false, false));
    }
}

impl<Message, Theme, Renderer> Widget<Message, Theme, Renderer>
    for TableViewport<'_, Message, Theme, Renderer>
where
    Renderer: renderer::Renderer,
{
    fn tag(&self) -> tree::Tag {
        self.content.as_widget().tag()
    }

    fn state(&self) -> tree::State {
        self.content.as_widget().state()
    }

    fn children(&self) -> Vec<Tree> {
        self.content.as_widget().children()
    }

    fn diff(&self, tree: &mut Tree) {
        self.content.as_widget().diff(tree);
    }

    fn size(&self) -> Size<Length> {
        self.content.as_widget().size()
    }

    fn layout(
        &mut self,
        tree: &mut Tree,
        renderer: &Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        self.viewport.set(limits.max().width);
        let node = self.content.as_widget_mut().layout(tree, renderer, limits);
        self.probe_edges(tree, Layout::new(&node), renderer);
        node
    }

    fn draw(
        &self,
        tree: &Tree,
        renderer: &mut Renderer,
        theme: &Theme,
        style: &renderer::Style,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        self.content
            .as_widget()
            .draw(tree, renderer, theme, style, layout, cursor, viewport);
        let (left, right) = self.edges;
        #[cfg(test)]
        draw_log::edges(left, right);
        let bounds = layout.bounds();
        // A nested layer does not inherit its parent's clip: clip to what
        // the reader shows.
        let Some(clip) = bounds.intersection(viewport).filter(|_| left || right) else {
            return;
        };
        // An overflowing table draws in the scrollable's own layer, which
        // composites after this one; the shade needs a layer above it.
        renderer.with_layer(clip, |renderer| {
            draw_overflow_shade(renderer, bounds, (left, right), self.shade);
        });
    }

    fn update(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        renderer: &Renderer,
        clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, Message>,
        viewport: &Rectangle,
    ) {
        if let Some(band) = &self.band {
            let top = viewport.y - layout.bounds().y;
            band.set(Some((top, top + viewport.height)));
        }
        self.content.as_widget_mut().update(
            tree, event, layout, cursor, renderer, clipboard, shell, viewport,
        );
        // A scroll moves the offset without a new layout.
        if let Event::Mouse(_) | Event::Touch(_) = event {
            self.probe_edges(tree, layout, renderer);
        }
    }

    fn mouse_interaction(
        &self,
        tree: &Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
        renderer: &Renderer,
    ) -> mouse::Interaction {
        self.content
            .as_widget()
            .mouse_interaction(tree, layout, cursor, viewport, renderer)
    }

    fn operate(
        &mut self,
        tree: &mut Tree,
        layout: Layout<'_>,
        renderer: &Renderer,
        operation: &mut dyn Operation,
    ) {
        self.content
            .as_widget_mut()
            .operate(tree, layout, renderer, operation);
    }

    fn overlay<'b>(
        &'b mut self,
        tree: &'b mut Tree,
        layout: Layout<'b>,
        renderer: &Renderer,
        viewport: &Rectangle,
        translation: Vector,
    ) -> Option<overlay::Element<'b, Message, Theme, Renderer>> {
        self.content
            .as_widget_mut()
            .overlay(tree, layout, renderer, viewport, translation)
    }
}

impl<'a, Message, Theme, Renderer> From<TableViewport<'a, Message, Theme, Renderer>>
    for Element<'a, Message, Theme, Renderer>
where
    Message: 'a,
    Theme: 'a,
    Renderer: 'a + renderer::Renderer,
{
    fn from(w: TableViewport<'a, Message, Theme, Renderer>) -> Self {
        Element::new(w)
    }
}

/// A block with a control layered over it (a copy button) that is drawn
/// only while the pointer is over the block, or while `pinned` (the check
/// after a copy). The control is laid out and updated like a `Stack`
/// layer either way, so it keeps its tooltip and widget state; a hover
/// change asks for one redraw instead of a view rebuild.
struct HoverReveal<'a> {
    children: [Element<'a, Message>; 2],
    pinned: bool,
}

#[derive(Default)]
struct HoverRevealState {
    hovered: bool,
}

impl<'a> HoverReveal<'a> {
    fn new(
        base: impl Into<Element<'a, Message>>,
        control: impl Into<Element<'a, Message>>,
    ) -> Self {
        Self {
            children: [base.into(), control.into()],
            pinned: false,
        }
    }

    fn pinned(mut self, pinned: bool) -> Self {
        self.pinned = pinned;
        self
    }
}

impl Widget<Message, iced::Theme, iced::Renderer> for HoverReveal<'_> {
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<HoverRevealState>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(HoverRevealState::default())
    }

    fn children(&self) -> Vec<Tree> {
        self.children.iter().map(Tree::new).collect()
    }

    fn diff(&self, tree: &mut Tree) {
        tree.diff_children(&self.children);
    }

    fn size(&self) -> Size<Length> {
        self.children[0].as_widget().size()
    }

    fn layout(
        &mut self,
        tree: &mut Tree,
        renderer: &iced::Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        let [base, control] = &mut self.children;
        let base = base
            .as_widget_mut()
            .layout(&mut tree.children[0], renderer, limits);
        let size = base.size();
        let control = control.as_widget_mut().layout(
            &mut tree.children[1],
            renderer,
            &layout::Limits::new(Size::ZERO, size),
        );
        layout::Node::with_children(size, vec![base, control])
    }

    fn update(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        renderer: &iced::Renderer,
        clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, Message>,
        viewport: &Rectangle,
    ) {
        if let Event::Mouse(_) | Event::Window(_) = event {
            let hovered = cursor.is_over(layout.bounds());
            let state = tree.state.downcast_mut::<HoverRevealState>();
            if state.hovered != hovered {
                state.hovered = hovered;
                shell.request_redraw();
            }
        }
        let mut layouts = layout.children();
        let (Some(base_layout), Some(control_layout)) = (layouts.next(), layouts.next()) else {
            return;
        };
        let [base, control] = &mut self.children;
        control.as_widget_mut().update(
            &mut tree.children[1],
            event,
            control_layout,
            cursor,
            renderer,
            clipboard,
            shell,
            viewport,
        );
        if shell.is_event_captured() {
            return;
        }
        // Over the control the block below sees a levitating cursor, as
        // in a `Stack`: no text hover or selection under the button.
        let over_control = control.as_widget().mouse_interaction(
            &tree.children[1],
            control_layout,
            cursor,
            viewport,
            renderer,
        ) != mouse::Interaction::None;
        let cursor = if over_control && !cursor.is_levitating() {
            cursor.levitate()
        } else {
            cursor
        };
        base.as_widget_mut().update(
            &mut tree.children[0],
            event,
            base_layout,
            cursor,
            renderer,
            clipboard,
            shell,
            viewport,
        );
    }

    fn mouse_interaction(
        &self,
        tree: &Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
        renderer: &iced::Renderer,
    ) -> mouse::Interaction {
        self.children
            .iter()
            .zip(&tree.children)
            .zip(layout.children())
            .rev()
            .map(|((child, tree), layout)| {
                child
                    .as_widget()
                    .mouse_interaction(tree, layout, cursor, viewport, renderer)
            })
            .find(|interaction| *interaction != mouse::Interaction::None)
            .unwrap_or_default()
    }

    fn draw(
        &self,
        tree: &Tree,
        renderer: &mut iced::Renderer,
        theme: &iced::Theme,
        style: &renderer::Style,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        let mut layouts = layout.children();
        let (Some(base_layout), Some(control_layout)) = (layouts.next(), layouts.next()) else {
            return;
        };
        self.children[0].as_widget().draw(
            &tree.children[0],
            renderer,
            theme,
            style,
            base_layout,
            cursor,
            viewport,
        );
        let revealed = self.pinned || cursor.is_over(layout.bounds());
        #[cfg(test)]
        draw_log::reveal(revealed);
        if revealed {
            use iced::advanced::Renderer as _;
            renderer.with_layer(*viewport, |renderer| {
                self.children[1].as_widget().draw(
                    &tree.children[1],
                    renderer,
                    theme,
                    style,
                    control_layout,
                    cursor,
                    viewport,
                );
            });
        }
    }

    fn operate(
        &mut self,
        tree: &mut Tree,
        layout: Layout<'_>,
        renderer: &iced::Renderer,
        operation: &mut dyn Operation,
    ) {
        operation.traverse(&mut |operation| {
            self.children
                .iter_mut()
                .zip(&mut tree.children)
                .zip(layout.children())
                .for_each(|((child, tree), layout)| {
                    child
                        .as_widget_mut()
                        .operate(tree, layout, renderer, operation);
                });
        });
    }

    fn overlay<'b>(
        &'b mut self,
        tree: &'b mut Tree,
        layout: Layout<'b>,
        renderer: &iced::Renderer,
        viewport: &Rectangle,
        translation: Vector,
    ) -> Option<overlay::Element<'b, Message, iced::Theme, iced::Renderer>> {
        overlay::from_children(
            &mut self.children,
            tree,
            layout,
            renderer,
            viewport,
            translation,
        )
    }
}

impl<'a> From<HoverReveal<'a>> for Element<'a, Message> {
    fn from(w: HoverReveal<'a>) -> Self {
        Element::new(w)
    }
}

/// Room the copy button keeps free at the right of a code block's text,
/// so no line runs under it: the button (25 px) and its 8 px inset, plus
/// a gap.
pub(crate) const COPY_BUTTON_CLEARANCE: f32 = 40.0;

/// Which block a copy button belongs to: the address of its source text
/// in the document. Blocks with the same text stay apart; a reparse moves
/// the text, which only ends a check early.
pub(crate) fn copy_key(source: &str) -> usize {
    source.as_ptr() as usize
}

/// The hover-revealed copy button at a block's top-right corner. It copies
/// `source` and, while `copied`, shows a check instead of the copy icon.
fn copy_button<'a>(
    source: &str,
    action: &'a str,
    copied: bool,
    pal: &Palette,
) -> Element<'a, Message> {
    let pal_c = *pal;
    let (code, color) = if copied {
        (crate::icon::ic::CHECK, pal_c.accent)
    } else {
        (crate::icon::ic::COPY, pal_c.muted)
    };
    let face = container(crate::icon::glyph(code, 13.0, color))
        .padding(Padding::from([4, 6]))
        .style(move |_| container::Style {
            background: Some(pal_c.code_bg.into()),
            border: iced::Border {
                color: pal_c.code_border,
                width: 1.0,
                radius: crate::theme::radius::SM.into(),
            },
            ..Default::default()
        });
    container(crate::app::reader_tip(
        mouse_area(face)
            .interaction(iced::mouse::Interaction::Pointer)
            .on_press(Message::CopyBlockSource(
                source.to_string(),
                copy_key(source),
            )),
        action,
        tooltip::Position::Left,
        pal_c,
    ))
    .padding(Padding::from([6, 8]))
    .align_x(iced::alignment::Horizontal::Right)
    .width(Length::Fill)
    .into()
}

/// A table cell that switches between intrinsic measurement and the shared
/// fixed-column layout supplied by [`AdaptiveTable`].
///
/// The table's first pass marks its limits as shrink-wrapped. In that pass the
/// cell uses `Length::Shrink`, so an unbounded horizontal scroll limit cannot
/// make every non-empty column report the same maximum width. The final pass
/// uses fixed limits, and the cell switches to `Length::Fill` so the content
/// wraps against the column width and all rows stay aligned.
struct AdaptiveTableCell<'a, Message, Theme, Renderer> {
    content: Element<'a, Message, Theme, Renderer>,
    align: iced::alignment::Horizontal,
    padding: Padding,
    clip: bool,
}

impl<'a, Message, Theme, Renderer> AdaptiveTableCell<'a, Message, Theme, Renderer> {
    fn new(
        content: Element<'a, Message, Theme, Renderer>,
        align: iced::alignment::Horizontal,
    ) -> Self {
        Self {
            content,
            align,
            padding: TABLE_CELL_PADDING,
            clip: true,
        }
    }
}

/// Padding of a table cell (the WYSIWYG surface lays tables out the same way).
pub(crate) const TABLE_CELL_PADDING: Padding = Padding {
    top: 11.0,
    right: 16.0,
    bottom: 11.0,
    left: 16.0,
};

/// Limits of a table cell in a column `width` wide.
fn cell_limits(width: f32) -> layout::Limits {
    layout::Limits::new(Size::ZERO, Size::new(width, f32::INFINITY))
        .width(Length::Fixed(width))
        .height(Length::Shrink)
}

fn adaptive_table_cell_width(limits: &layout::Limits) -> Length {
    if limits.compression().width {
        Length::Shrink
    } else {
        Length::Fill
    }
}

impl<Message, Theme, Renderer> Widget<Message, Theme, Renderer>
    for AdaptiveTableCell<'_, Message, Theme, Renderer>
where
    Renderer: renderer::Renderer,
{
    fn tag(&self) -> tree::Tag {
        self.content.as_widget().tag()
    }

    fn state(&self) -> tree::State {
        self.content.as_widget().state()
    }

    fn children(&self) -> Vec<Tree> {
        self.content.as_widget().children()
    }

    fn diff(&self, tree: &mut Tree) {
        self.content.as_widget().diff(tree);
    }

    fn size(&self) -> Size<Length> {
        Size {
            width: Length::Fill,
            height: Length::Shrink,
        }
    }

    fn layout(
        &mut self,
        tree: &mut Tree,
        renderer: &Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        // `AdaptiveTable` passes compressed limits during its intrinsic
        // measurement pass and fixed limits during final layout.
        let width = adaptive_table_cell_width(limits);

        container::layout(
            limits,
            width,
            Length::Shrink,
            f32::INFINITY,
            f32::INFINITY,
            self.padding,
            self.align,
            iced::alignment::Vertical::Top,
            |limits| self.content.as_widget_mut().layout(tree, renderer, limits),
        )
    }

    fn draw(
        &self,
        tree: &Tree,
        renderer: &mut Renderer,
        theme: &Theme,
        style: &renderer::Style,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        let bounds = layout.bounds();
        if let Some(clipped_viewport) = bounds.intersection(viewport) {
            self.content.as_widget().draw(
                tree,
                renderer,
                theme,
                style,
                layout.children().next().unwrap(),
                cursor,
                if self.clip {
                    &clipped_viewport
                } else {
                    viewport
                },
            );
        }
    }

    fn update(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        renderer: &Renderer,
        clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, Message>,
        viewport: &Rectangle,
    ) {
        self.content.as_widget_mut().update(
            tree,
            event,
            layout.children().next().unwrap(),
            cursor,
            renderer,
            clipboard,
            shell,
            viewport,
        );
    }

    fn mouse_interaction(
        &self,
        tree: &Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
        renderer: &Renderer,
    ) -> mouse::Interaction {
        self.content.as_widget().mouse_interaction(
            tree,
            layout.children().next().unwrap(),
            cursor,
            viewport,
            renderer,
        )
    }

    fn operate(
        &mut self,
        tree: &mut Tree,
        layout: Layout<'_>,
        renderer: &Renderer,
        operation: &mut dyn Operation,
    ) {
        self.content.as_widget_mut().operate(
            tree,
            layout.children().next().unwrap(),
            renderer,
            operation,
        );
    }

    fn overlay<'b>(
        &'b mut self,
        tree: &'b mut Tree,
        layout: Layout<'b>,
        renderer: &Renderer,
        viewport: &Rectangle,
        translation: Vector,
    ) -> Option<overlay::Element<'b, Message, Theme, Renderer>> {
        self.content.as_widget_mut().overlay(
            tree,
            layout.children().next().unwrap(),
            renderer,
            viewport,
            translation,
        )
    }
}

impl<'a, Message, Theme, Renderer> From<AdaptiveTableCell<'a, Message, Theme, Renderer>>
    for Element<'a, Message, Theme, Renderer>
where
    Message: 'a,
    Theme: 'a,
    Renderer: 'a + renderer::Renderer,
{
    fn from(cell: AdaptiveTableCell<'a, Message, Theme, Renderer>) -> Self {
        Element::new(cell)
    }
}

/// Final column widths for a table whose columns measured `natural` wide.
///
/// `viewport` is the text-column width the table may occupy. Short tables grow
/// to fill it, wide tables shrink (widest columns first, never below
/// `min_column`), and a table whose columns cannot fit at `min_column` keeps
/// its natural widths so the horizontal scroll takes over.
pub(crate) fn fit_table_columns(
    natural: &[f32],
    viewport: f32,
    separators: f32,
    min_column: f32,
) -> Vec<f32> {
    let columns = natural.len();
    let available = viewport - separators;
    if columns == 0
        || !available.is_finite()
        || available <= 0.0
        || columns as f32 * min_column > available
    {
        return natural.to_vec();
    }

    let sum = natural.iter().sum::<f32>();
    if sum <= available {
        let extra = (available - sum) / columns as f32;
        return natural.iter().map(|w| w + extra).collect();
    }

    // Water-fill: find the cap `c` where sum(min(w, c)) == available, so the
    // widest columns give up width first.
    let mut sorted = natural.to_vec();
    sorted.sort_by(|a, b| a.total_cmp(b));
    let mut remaining = available;
    let mut cap = available / columns as f32;
    for (i, w) in sorted.iter().enumerate() {
        let left = (columns - i) as f32;
        let share = remaining / left;
        if *w >= share {
            cap = share;
            break;
        }
        remaining -= w;
    }
    natural.iter().map(|w| w.min(cap).max(min_column)).collect()
}

/// Column width bounds of a table, shared with the WYSIWYG surface.
pub(crate) const MIN_COLUMN_WIDTH: f32 = 128.0;
pub(crate) const MAX_COLUMN_WIDTH: f32 = 320.0;

/// A content-driven table layout with a responsive minimum width.
///
/// Iced's stock table makes its first shrink column fluid. That is useful for
/// ordinary tables, but it prevents a table inside a horizontal scrollable
/// from exposing its intrinsic width. This layout measures every column,
/// fills the available document width when it can, and grows beyond it only
/// when the content actually needs more room.
struct AdaptiveTable<'a, Message, Theme, Renderer> {
    columns: usize,
    cells: Vec<Element<'a, Message, Theme, Renderer>>,
    width: Length,
    height: Length,
    style: TableStyle,
    viewport: Rc<Cell<f32>>,
}

/// Colors and metrics of a table's rounded frame, taken from the theme so
/// presets and custom themes share one look.
#[derive(Debug, Clone, Copy)]
struct TableStyle {
    radius: f32,
    border_width: f32,
    border: iced::Color,
    header_bg: iced::Color,
    body_bg: iced::Color,
    /// Width of the rules between columns. Zero: columns are separated by
    /// cell padding only.
    column_rule: f32,
    /// Width of the rules between rows.
    row_rule: f32,
}

impl TableStyle {
    fn from_palette(pal: &Palette) -> Self {
        Self {
            radius: crate::theme::radius::TABLE,
            border_width: 1.0,
            border: pal.rule,
            header_bg: pal.surface_alt,
            body_bg: pal.surface,
            column_rule: 0.0,
            row_rule: 1.0,
        }
    }

    /// The body fill, which carries the frame's rounded corners.
    fn draw_body(&self, renderer: &mut impl renderer::Renderer, bounds: Rectangle) {
        renderer.fill_quad(
            renderer::Quad {
                bounds,
                border: iced::Border {
                    radius: self.radius.into(),
                    ..Default::default()
                },
                snap: true,
                ..Default::default()
            },
            Background::Color(self.body_bg),
        );
    }

    fn draw_header(
        &self,
        renderer: &mut impl renderer::Renderer,
        bounds: Rectangle,
        height: f32,
        rows: usize,
    ) {
        renderer.fill_quad(
            renderer::Quad {
                bounds: Rectangle { height, ..bounds },
                border: iced::Border {
                    radius: self.header_radius(rows),
                    ..Default::default()
                },
                snap: true,
                ..Default::default()
            },
            Background::Color(self.header_bg),
        );
    }

    /// The rule below a row that ends at `y`. Rules stop inside the frame
    /// stroke. They sit at least a header height away from the top and bottom
    /// edges, so the rounded corners never cut them.
    fn draw_rule(&self, renderer: &mut impl renderer::Renderer, bounds: Rectangle, y: f32) {
        renderer.fill_quad(
            renderer::Quad {
                bounds: Rectangle {
                    x: bounds.x + self.border_width,
                    y,
                    width: (bounds.width - 2.0 * self.border_width).max(0.0),
                    height: self.row_rule,
                },
                snap: true,
                ..Default::default()
            },
            self.border,
        );
    }

    /// The frame stroke. It goes last, above the fills and rules.
    fn draw_frame(&self, renderer: &mut impl renderer::Renderer, bounds: Rectangle) {
        renderer.fill_quad(
            renderer::Quad {
                bounds,
                border: iced::Border {
                    color: self.border,
                    width: self.border_width,
                    radius: self.radius.into(),
                },
                snap: true,
                ..Default::default()
            },
            Background::Color(iced::Color::TRANSPARENT),
        );
    }

    /// Corners of the header fill. It follows the frame's top corners, and
    /// also its bottom corners when the header is the only row, so no fill
    /// shows outside the rounded frame.
    fn header_radius(&self, rows: usize) -> iced::border::Radius {
        let bottom = if rows <= 1 { self.radius } else { 0.0 };
        iced::border::Radius {
            top_left: self.radius,
            top_right: self.radius,
            bottom_right: bottom,
            bottom_left: bottom,
        }
    }
}

struct AdaptiveTableMetrics {
    columns: Vec<f32>,
    rows: Vec<f32>,
}

impl<'a, Message, Theme, Renderer> AdaptiveTable<'a, Message, Theme, Renderer> {
    fn new(
        columns: usize,
        cells: Vec<Element<'a, Message, Theme, Renderer>>,
        style: TableStyle,
        viewport: Rc<Cell<f32>>,
    ) -> Self {
        Self {
            columns: columns.max(1),
            cells,
            width: Length::Shrink,
            height: Length::Shrink,
            style,
            viewport,
        }
    }

    fn width(mut self, width: impl Into<Length>) -> Self {
        self.width = width.into();
        self
    }
}

impl<Message, Theme, Renderer> Widget<Message, Theme, Renderer>
    for AdaptiveTable<'_, Message, Theme, Renderer>
where
    Renderer: renderer::Renderer,
{
    fn size(&self) -> Size<Length> {
        Size {
            width: self.width,
            height: self.height,
        }
    }

    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<AdaptiveTableMetrics>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(AdaptiveTableMetrics {
            columns: Vec::new(),
            rows: Vec::new(),
        })
    }

    fn children(&self) -> Vec<Tree> {
        self.cells
            .iter()
            .map(|cell| Tree::new(cell.as_widget()))
            .collect()
    }

    fn diff(&self, tree: &mut Tree) {
        tree.diff_children(&self.cells);
    }

    fn layout(
        &mut self,
        tree: &mut Tree,
        renderer: &Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        let metrics = tree.state.downcast_mut::<AdaptiveTableMetrics>();
        let columns = self.columns;
        let row_count = (self.cells.len() + columns - 1) / columns;
        let table_limits = limits.width(self.width).height(self.height);
        let measure_max_width = table_limits.max().width;

        // First pass: measure the widest cell in every column without a
        // wrapping width. The cap keeps a single URL or token from turning
        // the entire document into an effectively unusable canvas.
        let measure_limits =
            layout::Limits::new(Size::ZERO, Size::new(measure_max_width, f32::INFINITY))
                .width(Length::Shrink);
        let mut column_widths = vec![0.0_f32; columns];

        for (index, (cell, state)) in self.cells.iter_mut().zip(&mut tree.children).enumerate() {
            let column = index % columns;
            let node = cell
                .as_widget_mut()
                .layout(state, renderer, &measure_limits);
            column_widths[column] =
                column_widths[column].max(node.size().width.min(MAX_COLUMN_WIDTH));
        }

        for width in &mut column_widths {
            *width = width.max(MIN_COLUMN_WIDTH).min(MAX_COLUMN_WIDTH);
        }

        let separators_width = self.style.column_rule * columns.saturating_sub(1) as f32;
        let viewport_width = self.viewport.get();

        // Horizontal scrollables hide the real viewport from their child, so
        // `TableViewport` publishes it. Tables fill the text column, shrink
        // by wrapping wide columns, and scroll only when columns cannot fit
        // at `MIN_COLUMN_WIDTH`.
        column_widths = fit_table_columns(
            &column_widths,
            viewport_width,
            separators_width,
            MIN_COLUMN_WIDTH,
        );

        // Second pass: lay out every cell against its shared column width.
        // This is what keeps all rows aligned and lets rich text wrap inside
        // a cell instead of painting past its boundary.
        let mut cells = Vec::with_capacity(self.cells.len());
        cells.resize(self.cells.len(), layout::Node::default());
        let mut row_heights = vec![0.0_f32; row_count];

        for (index, (cell, state)) in self.cells.iter_mut().zip(&mut tree.children).enumerate() {
            let row = index / columns;
            let column = index % columns;
            let width = column_widths[column];
            let node = cell
                .as_widget_mut()
                .layout(state, renderer, &cell_limits(width));
            row_heights[row] = row_heights[row].max(node.size().height);
            cells[index] = node;
        }

        metrics.columns = column_widths.clone();
        metrics.rows = row_heights.clone();

        let table_width = column_widths.iter().sum::<f32>() + separators_width;
        let table_height = row_heights.iter().sum::<f32>()
            + self.style.row_rule * row_count.saturating_sub(1) as f32;

        let mut y = 0.0;
        for row in 0..row_count {
            let mut x = 0.0;
            for column in 0..columns {
                let index = row * columns + column;
                if let Some(cell) = cells.get_mut(index) {
                    cell.move_to_mut((x, y));
                }
                x += column_widths[column] + self.style.column_rule;
            }
            y += row_heights[row] + self.style.row_rule;
        }

        let size = table_limits.resolve(
            self.width,
            self.height,
            Size::new(table_width, table_height),
        );

        layout::Node::with_children(size, cells)
    }

    fn update(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        renderer: &Renderer,
        clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, Message>,
        viewport: &Rectangle,
    ) {
        for ((cell, state), layout) in self
            .cells
            .iter_mut()
            .zip(&mut tree.children)
            .zip(layout.children())
        {
            cell.as_widget_mut().update(
                state, event, layout, cursor, renderer, clipboard, shell, viewport,
            );
        }
    }

    fn draw(
        &self,
        tree: &Tree,
        renderer: &mut Renderer,
        theme: &Theme,
        style: &renderer::Style,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        let bounds = layout.bounds();
        let metrics = tree.state.downcast_ref::<AdaptiveTableMetrics>();
        let table = &self.style;
        let row_count = metrics.rows.len();

        // Row surfaces are drawn independently from cell content, so the
        // header fill stays continuous even when a row's tallest cell is
        // taller than its neighbors.
        table.draw_body(renderer, bounds);
        if let Some(header) = metrics.rows.first().copied() {
            table.draw_header(renderer, bounds, header, row_count);
        }

        for ((cell, state), layout) in self.cells.iter().zip(&tree.children).zip(layout.children())
        {
            cell.as_widget()
                .draw(state, renderer, theme, style, layout, cursor, viewport);
        }

        let mut y = bounds.y;
        for height in metrics
            .rows
            .iter()
            .copied()
            .take(row_count.saturating_sub(1))
        {
            y += height;
            table.draw_rule(renderer, bounds, y);
            y += table.row_rule;
        }
        table.draw_frame(renderer, bounds);
    }

    fn mouse_interaction(
        &self,
        tree: &Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
        renderer: &Renderer,
    ) -> mouse::Interaction {
        self.cells
            .iter()
            .zip(&tree.children)
            .zip(layout.children())
            .map(|((cell, state), layout)| {
                cell.as_widget()
                    .mouse_interaction(state, layout, cursor, viewport, renderer)
            })
            .max()
            .unwrap_or_default()
    }

    fn operate(
        &mut self,
        tree: &mut Tree,
        layout: Layout<'_>,
        renderer: &Renderer,
        operation: &mut dyn Operation,
    ) {
        for ((cell, state), layout) in self
            .cells
            .iter_mut()
            .zip(&mut tree.children)
            .zip(layout.children())
        {
            cell.as_widget_mut()
                .operate(state, layout, renderer, operation);
        }
    }

    fn overlay<'b>(
        &'b mut self,
        tree: &'b mut Tree,
        layout: Layout<'b>,
        renderer: &Renderer,
        viewport: &Rectangle,
        translation: Vector,
    ) -> Option<overlay::Element<'b, Message, Theme, Renderer>> {
        overlay::from_children(
            &mut self.cells,
            tree,
            layout,
            renderer,
            viewport,
            translation,
        )
    }
}

impl<'a, Message, Theme, Renderer> From<AdaptiveTable<'a, Message, Theme, Renderer>>
    for Element<'a, Message, Theme, Renderer>
where
    Message: 'a,
    Theme: 'a,
    Renderer: 'a + renderer::Renderer,
{
    fn from(table: AdaptiveTable<'a, Message, Theme, Renderer>) -> Self {
        Element::new(table)
    }
}

pub fn style_color(s: crate::ast::HlStyle, pal: &Palette) -> iced::Color {
    use crate::ast::HlStyle::*;
    let sx = &pal.syntax;
    match s {
        Keyword => sx.keyword,
        Type => sx.type_,
        Function => sx.function,
        String => sx.string,
        Number => sx.number,
        Comment => sx.comment,
        Operator => sx.operator,
        Constant => sx.constant,
        Variable => sx.variable,
        Punctuation => sx.punctuation,
        Plain => pal.fg,
    }
}

/// Test-only record of what the reader drew: whether each hover-revealed
/// control (copy buttons) was drawn, and which overflow edges each wide
/// table shaded. Drawing leaves no other trace a headless test can read.
#[cfg(test)]
pub(crate) mod draw_log {
    use std::cell::RefCell;

    thread_local! {
        static REVEALS: RefCell<Vec<bool>> = const { RefCell::new(Vec::new()) };
        static EDGES: RefCell<Vec<(bool, bool)>> = const { RefCell::new(Vec::new()) };
    }

    pub(crate) fn reveal(drawn: bool) {
        REVEALS.with(|log| log.borrow_mut().push(drawn));
    }

    /// One entry per hover-revealed control drawn since the last call:
    /// whether its control was drawn.
    pub(crate) fn take_reveals() -> Vec<bool> {
        REVEALS.with(|log| std::mem::take(&mut *log.borrow_mut()))
    }

    pub(crate) fn edges(left: bool, right: bool) {
        EDGES.with(|log| log.borrow_mut().push((left, right)));
    }

    /// One entry per table drawn since the last call: whether its left and
    /// right edges were shaded.
    pub(crate) fn take_edges() -> Vec<(bool, bool)> {
        EDGES.with(|log| std::mem::take(&mut *log.borrow_mut()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::theme::{radius, Palette};
    use iced::advanced::layout;
    use iced::{Length, Size};

    fn paragraph_spans(markdown: &str) -> Vec<(String, iced::Font)> {
        let (blocks, _) = crate::parser::parse(markdown);
        let Some((_, Block::Paragraph(inlines))) = blocks.first() else {
            panic!("a paragraph");
        };
        let pal = Palette::ONE_LIGHT;
        let mut ctx = HlCtx {
            query: "",
            marks: Vec::new(),
            at: 0,
            counter: 0,
            current_in_block: None,
            pal,
            recently_scrolled: false,
            broken_links: None,
        };
        inline_spans(inlines, &pal, 16.0, &mut ctx)
            .into_iter()
            .map(|s| (s.text.into_owned(), s.font.expect("a font")))
            .collect()
    }

    /// The font each glyph of `markdown`'s first line is drawn in.
    fn drawn_weights(markdown: &str) -> Vec<(String, u16)> {
        use iced::advanced::graphics::text::{font_system, Paragraph};
        use iced::advanced::text::{self, Paragraph as _, Span};
        for face in crate::fonts::BUNDLED {
            font_system()
                .write()
                .expect("font system")
                .load_font(std::borrow::Cow::Borrowed(face));
        }
        let spans: Vec<Span<'_, (), iced::Font>> = paragraph_spans(markdown)
            .into_iter()
            .map(|(text, font)| Span::new(text).font(font))
            .collect();
        let paragraph = Paragraph::with_spans(text::Text {
            content: &spans[..],
            bounds: Size::new(1000.0, 100.0),
            size: iced::Pixels(16.0),
            line_height: text::LineHeight::default(),
            font: iced::Font::with_name("Inter"),
            align_x: text::Alignment::Default,
            align_y: iced::alignment::Vertical::Top,
            shaping: text::Shaping::Advanced,
            wrapping: text::Wrapping::None,
        });
        let mut system = font_system().write().expect("font system");
        let line = paragraph.buffer().lines[0].text().to_string();
        let run = paragraph.buffer().layout_runs().next().expect("a line");
        run.glyphs
            .iter()
            .map(|g| {
                let weight = system.raw().db().face(g.font_id).expect("a face").weight.0;
                (line[g.start..g.end].to_string(), weight)
            })
            .collect()
    }

    #[test]
    fn a_font_change_inside_a_word_keeps_to_its_letters() {
        let weights = drawn_weights("**bold**, then **re**read");
        let of = |c: &str| {
            let found: Vec<u16> = weights
                .iter()
                .filter(|(text, _)| text.starts_with(c))
                .map(|(_, w)| *w)
                .collect();
            found
        };
        assert_eq!(of("b"), vec![700]);
        assert_eq!(of(","), vec![400], "the comma after bold text is regular");
        assert_eq!(of("r"), vec![700, 400], "only the bold half is bold");
    }

    #[test]
    fn plain_text_gets_no_font_change_marks() {
        let marked = |md: &str| {
            paragraph_spans(md)
                .iter()
                .filter(|(text, _)| {
                    text.contains(FONT_CHANGE) && text != iced_selection::selection::GAP
                })
                .count()
        };
        assert_eq!(marked("plain words, one [link](a.md)."), 0);
        assert_eq!(marked("**bold** then *italic* text"), 0);
        // The gap beside inline code parts the two fonts already.
        assert_eq!(marked("`code`, and"), 0);
    }

    #[test]
    fn callout_titles_are_readable_on_their_tint_in_every_preset() {
        use crate::theme::{contrast_ratio, mix, palette_for, ThemePreset};
        for preset in ThemePreset::ALL {
            let pal = palette_for(preset);
            for kind in ["note", "tip", "warning", "danger", "example"] {
                let color = callout_color(kind, &pal);
                let ratio = contrast_ratio(color, mix(pal.bg, color, 0.07));
                assert!(ratio >= 4.5, "{kind} on {preset:?}: {ratio:.2}");
            }
        }
    }

    #[test]
    fn list_text_starts_clear_of_the_longest_number() {
        let w = |n| list_marker_width(Some(1), n, 16.0);
        assert_eq!(w(3), list_marker_width(None, 3, 16.0));
        assert!(w(3) < w(10) && w(10) < w(100));
        // Two items, but the second is number 10.
        assert_eq!(list_marker_width(Some(9), 2, 16.0), w(10));
    }

    #[test]
    fn counting_hits_agrees_with_drawing_them() {
        let source = "A **bold a** and *an `a a`* [a link](x.md) ==mark a== ~~a~~ 甲 a\n";
        let (blocks, _) = crate::parser::parse(source);
        let Block::Paragraph(inlines) = &blocks[0].1 else {
            panic!("a paragraph");
        };
        let pal = crate::theme::palette_for(crate::theme::ThemePreset::OneDark);
        let mut ctx = HlCtx {
            query: "A",
            marks: Vec::new(),
            at: 0,
            counter: 0,
            current_in_block: None,
            pal,
            recently_scrolled: false,
            broken_links: None,
        };
        let _ = inline_spans(inlines, &pal, 16.0, &mut ctx);
        assert!(ctx.marks.len() > 8);
        assert_eq!(
            crate::search::count_all_lowered(&crate::search::inlines_text(inlines), "a"),
            ctx.counter + ctx.marks.len()
        );
    }

    #[test]
    fn code_rows_put_every_line_in_one_row() {
        for lines in [LONG_CODE_LINES + 1, 160, 161] {
            for end in ["", "\n"] {
                let code = vec!["let x = 1;"; lines].join("\n") + end;
                let rows = code_rows(&code).expect("long");
                let parts: Vec<&str> = (0..rows.len() - 1)
                    .map(|row| &code[code_row(&rows, row)])
                    .collect();
                assert_eq!(parts.join("\n"), code);
                assert_eq!(parts.len(), lines.div_ceil(CODE_ROW_LINES));
            }
        }
        assert!(code_rows(&"x\n".repeat(LONG_CODE_LINES)).is_none());
    }

    #[test]
    fn table_frame_uses_the_theme_radius_and_palette() {
        for pal in [Palette::ONE_DARK, Palette::GITHUB_LIGHT] {
            let style = TableStyle::from_palette(&pal);
            assert_eq!(style.radius, radius::TABLE);
            assert_eq!(style.border_width, 1.0);
            assert_eq!(style.border, pal.rule);
            assert_eq!(style.header_bg, pal.surface_alt);
            assert_eq!(style.body_bg, pal.surface);
        }
    }

    #[test]
    fn table_header_rounds_only_the_top_corners() {
        let style = TableStyle::from_palette(&Palette::ONE_DARK);
        let r = style.header_radius(4);
        assert_eq!((r.top_left, r.top_right), (radius::TABLE, radius::TABLE));
        assert_eq!((r.bottom_left, r.bottom_right), (0.0, 0.0));

        // A header-only table is the whole frame, so all four corners round.
        let r = style.header_radius(1);
        assert_eq!(
            (r.bottom_left, r.bottom_right),
            (radius::TABLE, radius::TABLE)
        );
    }

    #[test]
    fn table_has_row_rules_but_no_column_rules() {
        let style = TableStyle::from_palette(&Palette::ONE_DARK);
        assert_eq!(style.column_rule, 0.0);
        assert_eq!(style.row_rule, 1.0);
    }

    #[test]
    fn table_cell_intrinsic_measurement_does_not_fill_unbounded_limits() {
        let measure_limits = layout::Limits::new(Size::ZERO, Size::INFINITE).width(Length::Shrink);
        assert_eq!(adaptive_table_cell_width(&measure_limits), Length::Shrink);

        let fixed_limits = layout::Limits::new(Size::ZERO, Size::new(256.0, f32::INFINITY))
            .width(Length::Fixed(256.0));
        assert_eq!(adaptive_table_cell_width(&fixed_limits), Length::Fill);
    }

    #[test]
    fn table_columns_grow_to_fill_a_wide_viewport() {
        let widths = fit_table_columns(&[128.0, 200.0, 128.0], 800.0, 2.0, 128.0);
        assert_eq!(widths.len(), 3);
        assert!((widths.iter().sum::<f32>() + 2.0 - 800.0).abs() < 0.01);
        assert!(widths
            .iter()
            .zip([128.0, 200.0, 128.0])
            .all(|(w, n)| *w >= n));
    }

    #[test]
    fn table_columns_shrink_widest_first_to_fit_a_narrow_viewport() {
        let widths = fit_table_columns(&[128.0, 320.0, 320.0], 600.0, 2.0, 128.0);
        assert!((widths.iter().sum::<f32>() + 2.0 - 600.0).abs() < 0.01);
        assert_eq!(widths[0], 128.0);
        assert!((widths[1] - widths[2]).abs() < 0.01);
        assert!(widths[1] < 320.0 && widths[1] >= 128.0);
    }

    #[test]
    fn table_columns_keep_natural_width_when_minimums_do_not_fit() {
        let natural = [200.0, 300.0, 250.0, 128.0];
        let widths = fit_table_columns(&natural, 400.0, 3.0, 128.0);
        assert_eq!(widths, natural.to_vec());
    }

    #[test]
    fn table_columns_ignore_unbounded_or_zero_viewport() {
        let natural = [150.0, 220.0];
        assert_eq!(
            fit_table_columns(&natural, f32::INFINITY, 1.0, 128.0),
            natural.to_vec()
        );
        assert_eq!(
            fit_table_columns(&natural, 0.0, 1.0, 128.0),
            natural.to_vec()
        );
    }

    #[test]
    fn reading_width_caps_main_area_and_fills_panels() {
        assert_eq!(reading_max_width(ReadingWidth::Capped), 832.0);
        assert!(reading_max_width(ReadingWidth::Fill) > 10_000.0);
    }

    #[test]
    fn hangul_jamo_boundaries_use_cjk_fallback() {
        for codepoint in [
            0x1100, 0x11FF, // Hangul Jamo
            0x3130, 0x318F, // Hangul compatibility Jamo
            0xA960, 0xA97F, // Hangul Jamo extended-A
            0xD7B0, 0xD7FF, // Hangul Jamo extended-B
        ] {
            assert!(
                is_cjk_fallback_char(char::from_u32(codepoint).unwrap()),
                "U+{codepoint:04X} should use CJK fallback"
            );
        }

        for codepoint in [0x10FF, 0x1200, 0x3190, 0xA95F, 0xA980, 0xE000] {
            assert!(
                !is_cjk_fallback_char(char::from_u32(codepoint).unwrap()),
                "U+{codepoint:04X} should not use CJK fallback"
            );
        }
    }

    #[test]
    fn decomposed_hangul_jamo_stays_in_one_cjk_run() {
        let mut runs = Vec::new();
        for_text_runs("A한B", |run, cjk| {
            runs.push((run.to_string(), cjk));
        });

        assert_eq!(
            runs,
            vec![
                ("A".to_string(), false),
                ("한".to_string(), true),
                ("B".to_string(), false),
            ]
        );
    }

    #[test]
    fn cjk_runs_are_split_without_breaking_utf8() {
        let mut runs = Vec::new();
        for_text_runs("A中文。B日本語C한국어D", |run, cjk| {
            runs.push((run.to_string(), cjk));
        });

        assert_eq!(
            runs,
            vec![
                ("A".to_string(), false),
                ("中文。".to_string(), true),
                ("B".to_string(), false),
                ("日本語".to_string(), true),
                ("C".to_string(), false),
                ("한국어".to_string(), true),
                ("D".to_string(), false),
            ]
        );
    }

    #[test]
    fn cjk_paragraphs_get_taller_lines_and_latin_paragraphs_do_not() {
        use crate::ast::Inline;
        let latin = [Inline::Text("plain english".into())];
        let cjk = [Inline::Text("這是中文".into())];
        let nested = [Inline::Strong(vec![Inline::Emph(vec![Inline::Text(
            "中".into(),
        )])])];
        let code = [Inline::Text("a ".into()), Inline::Code("終端".into())];
        assert_eq!(paragraph_line_height(&latin, 1.5), 1.5);
        assert!((paragraph_line_height(&cjk, 1.5) - 1.75).abs() < 1e-5);
        assert!((paragraph_line_height(&nested, 1.5) - 1.75).abs() < 1e-5);
        assert!((paragraph_line_height(&code, 1.5) - 1.75).abs() < 1e-5);
        // Compact 1.35 / Relaxed 1.725 keep their ratio to Default.
        assert!((paragraph_line_height(&cjk, 1.35) - 1.575).abs() < 1e-5);
        assert!((paragraph_line_height(&cjk, 1.725) - 2.0125).abs() < 1e-4);
    }

    #[test]
    fn ellipsis_and_dashes_join_cjk_runs_only_next_to_cjk_text() {
        let runs = |t: &str| {
            let mut v = Vec::new();
            for_text_runs(t, |r, c| v.push((r.to_string(), c)));
            v
        };
        assert_eq!(
            runs("等待……與——好"),
            vec![("等待……與——好".to_string(), true)]
        );
        assert_eq!(runs("wait… no"), vec![("wait… no".to_string(), false)]);
        assert_eq!(
            runs("a…中"),
            vec![("a".to_string(), false), ("…中".to_string(), true)]
        );
    }
    #[test]
    fn squeezed_punctuation_keeps_the_original_text_in_the_spans() {
        for text in [
            "他說（好",
            "是）。",
            "「他說」「好」，（對）。「……」",
            "一二三",
        ] {
            let mut out = Vec::new();
            push_styled_runs(
                text,
                &Palette::GITHUB_LIGHT,
                16.0,
                &Style::default(),
                false,
                None,
                &mut out,
            );
            let joined: String = out.iter().map(|s| s.text.as_ref()).collect();
            assert_eq!(joined, text);
            assert!(
                !joined
                    .chars()
                    .any(|c| ('\u{E000}'..='\u{F8FF}').contains(&c)),
                "private-use char in {joined:?}"
            );
        }
        // The squeezed marks sit in their own spans with the narrow face.
        let mut out = Vec::new();
        push_styled_runs(
            "「他說」「好」",
            &Palette::GITHUB_LIGHT,
            16.0,
            &Style::default(),
            false,
            None,
            &mut out,
        );
        let narrow: Vec<&str> = out
            .iter()
            .filter(|s| {
                s.font.map(|f| f.family)
                    == Some(iced::font::Family::Name(crate::fonts::PUNCT_FAMILY))
            })
            .map(|s| s.text.as_ref())
            .collect();
        assert_eq!(narrow, vec!["」"]);
    }

    /// (text, family, bold) of each span, in order.
    fn span_faces(spans: &[RtSpan<'_>]) -> Vec<(String, String, bool)> {
        spans
            .iter()
            .map(|s| {
                let font = s.font.expect("span font");
                let family = match font.family {
                    iced::font::Family::Name(n) => n.to_string(),
                    other => format!("{other:?}"),
                };
                (
                    s.text.to_string(),
                    family,
                    font.weight == iced::font::Weight::Bold,
                )
            })
            .collect()
    }

    #[test]
    fn bold_simplified_hanzi_missing_from_tc_get_the_sc_face_in_bold() {
        let st = Style {
            bold: true,
            ..Style::default()
        };
        let mut out = Vec::new();
        push_styled_runs(
            "阶段累计耗时",
            &Palette::GITHUB_LIGHT,
            16.0,
            &st,
            false,
            None,
            &mut out,
        );
        let tc = crate::fonts::CJK_FAMILY.to_string();
        let sc = crate::fonts::CJK_SC_FAMILY.to_string();
        assert_eq!(
            span_faces(&out),
            vec![
                ("阶".into(), sc.clone(), true),
                ("段累".into(), tc.clone(), true),
                ("计".into(), sc.clone(), true),
                ("耗".into(), tc, true),
                ("时".into(), sc, true),
            ]
        );
    }

    #[test]
    fn code_spans_send_simplified_hanzi_missing_from_tc_to_the_sc_face() {
        let mut out = Vec::new();
        push_code_runs("x = 阶段", iced::Color::BLACK, 14.0, None, &mut out);
        let faces: Vec<(String, String)> = span_faces(&out)
            .into_iter()
            .map(|(t, f, _)| (t, f))
            .collect();
        assert_eq!(
            faces,
            vec![
                ("x = ".into(), "JetBrains Mono".into()),
                ("阶".into(), crate::fonts::CJK_SC_FAMILY.into()),
                ("段".into(), crate::fonts::CJK_FAMILY.into()),
            ]
        );
    }
}
