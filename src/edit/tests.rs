//! Headless tests of the editing surface. All names start with `rich_edit`.
//!
//! The embedded rows are built with the reader's public `render::render`,
//! one block at a time, so they look exactly as in the reader. That brings
//! in `app::Message` and `app::ImageCache` here, in the tests only: the
//! `edit` module itself does not import `app`.
//!
//! Set `RICH_EDIT_SHOTS=<dir>` to write the screenshots.

use super::*;
use crate::app::{ImageCache, Message as ReaderMessage};
use crate::ast::{Block, BlockId, Inline};
use crate::diagram::DiagramCache;
use crate::theme::{Palette, Typography};
use iced::advanced::renderer::Headless;
use iced::advanced::widget::Operation;
use iced::keyboard::{self, key, Key, Modifiers};
use iced::{mouse, Element, Event, Padding, Point, Rectangle, Size, Vector};
use iced_runtime::user_interface::{Cache, UserInterface};
use std::collections::HashSet;
use std::sync::Arc;
use std::time::{Duration, Instant};

const SIZE: Size = Size::new(1000.0, 760.0);
const PAL: Palette = Palette::ONE_LIGHT;

#[derive(Debug, Clone)]
enum Msg {
    Act(Action),
    Reader,
}

fn renderer() -> iced::Renderer {
    {
        let fonts = iced::advanced::graphics::text::font_system();
        let mut fonts = fonts.write().expect("font system");
        for font in crate::fonts::BUNDLED {
            fonts.load_font(std::borrow::Cow::Borrowed(font));
        }
    }
    iced::futures::executor::block_on(<iced::Renderer as Headless>::new(
        iced::Font::with_name("Inter"),
        iced::Pixels(16.0),
        Some("tiny-skia"),
    ))
    .expect("headless tiny-skia renderer")
}

fn style() -> SurfaceStyle {
    SurfaceStyle::of(&PAL, &Typography::DEFAULT)
}

// ---- a test-only adapter from the reader AST to rows ------------------

fn flatten(inlines: &[Inline], st: &InlineStyle, out: &mut Vec<(String, InlineStyle)>) {
    for i in inlines {
        match i {
            Inline::Text(t) => out.push((t.clone(), st.clone())),
            Inline::Code(t) => out.push((
                t.clone(),
                InlineStyle {
                    code: true,
                    ..st.clone()
                },
            )),
            Inline::Emph(c) => flatten(
                c,
                &InlineStyle {
                    italic: true,
                    ..st.clone()
                },
                out,
            ),
            Inline::Strong(c) => flatten(
                c,
                &InlineStyle {
                    bold: true,
                    ..st.clone()
                },
                out,
            ),
            Inline::Strike(c) => flatten(
                c,
                &InlineStyle {
                    strike: true,
                    ..st.clone()
                },
                out,
            ),
            Inline::Link { url, children } => flatten(
                children,
                &InlineStyle {
                    link: Some(Arc::from(url.as_str())),
                    ..st.clone()
                },
                out,
            ),
            Inline::Highlight(c) | Inline::Tag { children: c, .. } => flatten(c, st, out),
            Inline::Image { .. } => {}
            Inline::Math { shown, .. } => out.push((shown.clone(), st.clone())),
        }
    }
}

fn runs(inlines: &[Inline]) -> Vec<(String, InlineStyle)> {
    let mut out = Vec::new();
    flatten(inlines, &InlineStyle::default(), &mut out);
    out
}

/// A document: rows for the surface, and the reader blocks behind the
/// embedded rows (by row key).
struct Doc {
    rows: Vec<RowSpec>,
    embeds: std::collections::HashMap<RowKey, (BlockId, Block)>,
}

fn doc(source: &str) -> Doc {
    let (blocks, _) = crate::parser::parse(source);
    let mut rows = Vec::new();
    let mut embeds = std::collections::HashMap::new();
    let mut next = 1u64;
    let mut key = || {
        next += 1;
        next
    };
    for (id, block) in blocks {
        match &block {
            Block::Heading { level, inlines, .. } => rows.push(RowSpec::rich(
                key(),
                TextRole::Heading(*level),
                runs(inlines),
            )),
            Block::Paragraph(inlines) => {
                rows.push(RowSpec::rich(key(), TextRole::Paragraph, runs(inlines)))
            }
            Block::List { ordered, items, .. }
                if items
                    .iter()
                    .all(|it| it.blocks.iter().all(|b| matches!(b, Block::Paragraph(_)))) =>
            {
                for (n, it) in items.iter().enumerate() {
                    for (k, b) in it.blocks.iter().enumerate() {
                        let Block::Paragraph(inlines) = b else {
                            continue;
                        };
                        let marker = (k == 0).then(|| match (it.task, ordered) {
                            (Some(c), _) => Marker::Task(c),
                            (None, true) => Marker::Number(n as u64 + 1),
                            (None, false) => Marker::Bullet,
                        });
                        let lead = match (n, k) {
                            (0, 0) => Lead::Block,
                            (_, 0) => Lead::Item,
                            _ => Lead::Inner,
                        };
                        rows.push(
                            RowSpec::rich(key(), TextRole::Paragraph, runs(inlines))
                                .with_levels(vec![Level::Item { marker, digits: 1 }], lead),
                        );
                    }
                }
            }
            Block::Blockquote(inner) if inner.iter().all(|b| matches!(b, Block::Paragraph(_))) => {
                for (k, b) in inner.iter().enumerate() {
                    let Block::Paragraph(inlines) = b else {
                        continue;
                    };
                    let lead = if k == 0 { Lead::Block } else { Lead::Inner };
                    rows.push(
                        RowSpec::rich(key(), TextRole::Paragraph, runs(inlines))
                            .with_levels(vec![Level::Quote], lead),
                    );
                }
            }
            _ => {
                let k = key();
                let plain = crate::plain_text::document(std::slice::from_ref(&(id, block.clone())));
                rows.push(RowSpec::embed(k, plain.trim_end().to_string()));
                embeds.insert(k, (id, block));
            }
        }
    }
    Doc { rows, embeds }
}

/// Everything a frame needs: the view, the reader caches, the renderer and
/// the retained widget tree.
struct Model {
    view: View,
    doc: Doc,
    images: ImageCache,
    diagrams: DiagramCache,
    /// How often each embed key was built (a frame counts once).
    built: std::cell::RefCell<std::collections::HashMap<RowKey, usize>>,
}

struct Harness {
    m: Model,
    renderer: iced::Renderer,
    cache: Option<Cache>,
    clipboard: Clip,
    /// Requests the owner received.
    requests: Vec<Request>,
}

#[derive(Default)]
struct Clip(Option<String>);

impl iced::advanced::Clipboard for Clip {
    fn read(&self, _kind: iced::advanced::clipboard::Kind) -> Option<String> {
        self.0.clone()
    }
    fn write(&mut self, _kind: iced::advanced::clipboard::Kind, contents: String) {
        self.0 = Some(contents);
    }
}

fn reader_padding() -> Padding {
    Padding {
        top: 24.0,
        right: 32.0,
        bottom: 56.0,
        left: 32.0,
    }
}

impl Harness {
    fn new(source: &str) -> Self {
        Self::from_doc(doc(source))
    }

    fn from_doc(doc: Doc) -> Self {
        let renderer = renderer();
        let view = View::new(doc.rows.clone(), style())
            .with_column(crate::theme::READING_MAX_PX, reader_padding());
        view.set_size(SIZE);
        Self {
            m: Model {
                view,
                doc,
                images: ImageCache::default(),
                diagrams: DiagramCache::new(8),
                built: Default::default(),
            },
            renderer,
            cache: Some(Cache::default()),
            clipboard: Clip::default(),
            requests: Vec::new(),
        }
    }
}

impl Model {
    fn embed_element(&self, key: RowKey) -> Option<Element<'_, ReaderMessage>> {
        let (id, block) = self.doc.embeds.get(&key)?;
        *self.built.borrow_mut().entry(key).or_default() += 1;
        let _ = id;
        let slice = std::slice::from_ref(self.doc.embeds.get(&key)?);
        Some(crate::render::render(
            slice,
            &PAL,
            &Typography::DEFAULT,
            &crate::render::Highlight::default(),
            None,
            &self.images,
            None,
            &EMPTY_FOLDED,
            None,
            &self.diagrams,
            0,
            true,
            (0, 0),
            false,
            crate::render::ReadingWidth::Fill,
            None,
            None,
        ))
        .inspect(|_| {
            let _ = block;
        })
    }

    fn element(&self) -> Element<'_, Msg> {
        let mut s = Surface::new(&self.view, Msg::Act);
        for key in self.view.band() {
            if let Some(el) = self.embed_element(key) {
                s = s.embed(key, el.map(|_| Msg::Reader));
            }
        }
        s.into()
    }
}

impl Harness {
    fn with_ui<R>(
        &mut self,
        f: impl FnOnce(
            &mut UserInterface<'_, Msg, iced::Theme, iced::Renderer>,
            &mut iced::Renderer,
            &mut Clip,
        ) -> R,
    ) -> R {
        let cache = self.cache.take().unwrap_or_default();
        let el = self.m.element();
        let mut ui = UserInterface::build(el, SIZE, cache, &mut self.renderer);
        let out = f(&mut ui, &mut self.renderer, &mut self.clipboard);
        self.cache = Some(ui.into_cache());
        out
    }

    /// Sends one batch of events at `at`, then lets the owner apply the
    /// actions (as `App::update` will), one frame per action batch.
    fn send(&mut self, at: Point, events: Vec<Event>) -> Vec<Action> {
        let mut msgs = Vec::new();
        self.with_ui(|ui, renderer, clip| {
            let _ = ui.update(
                &events,
                mouse::Cursor::Available(at),
                renderer,
                clip,
                &mut msgs,
            );
        });
        let mut actions = Vec::new();
        for m in msgs {
            if let Msg::Act(a) = m {
                actions.push(a.clone());
                if let Some(req) = self.m.view.apply(a) {
                    self.owner(req);
                }
            }
        }
        actions
    }

    /// A minimal owner: applies inserts and backspaces to the row's text.
    fn owner(&mut self, req: Request) {
        if let Request::Edit {
            edit,
            target: Target::Caret(pos),
        } = &req
        {
            if let Some(i) = self.m.view.index_of(pos.key) {
                let mut spec = self.m.view.spec(i).unwrap();
                let mut caret = pos.byte;
                if let RowContent::Text { text, runs, .. } = &mut spec.content {
                    match edit {
                        Edit::Insert(s) => {
                            text.insert_str(caret, s);
                            caret += s.len();
                        }
                        Edit::Backspace if caret > 0 => {
                            let prev = text[..caret]
                                .char_indices()
                                .last()
                                .map(|(b, _)| b)
                                .unwrap_or(0);
                            text.replace_range(prev..caret, "");
                            caret = prev;
                        }
                        _ => {}
                    }
                    *runs = if text.is_empty() {
                        Vec::new()
                    } else {
                        vec![(text.len(), InlineStyle::default())]
                    };
                }
                self.m.view.replace(pos.key, spec);
                self.m.view.set_caret(Some(TextPos {
                    key: pos.key,
                    byte: caret,
                }));
            }
        }
        self.requests.push(req);
    }

    fn mouse(&mut self, at: Point, e: mouse::Event) -> Vec<Action> {
        self.send(at, vec![Event::Mouse(e)])
    }

    fn click(&mut self, at: Point) -> Vec<Action> {
        use mouse::{Button, Event as M};
        let mut a = self.mouse(at, M::CursorMoved { position: at });
        a.extend(self.mouse(at, M::ButtonPressed(Button::Left)));
        a.extend(self.mouse(at, M::ButtonReleased(Button::Left)));
        a
    }

    fn drag(&mut self, from: Point, to: Point) {
        use mouse::{Button, Event as M};
        self.mouse(from, M::CursorMoved { position: from });
        self.mouse(from, M::ButtonPressed(Button::Left));
        for step in 1..=8 {
            let t = step as f32 / 8.0;
            let at = Point::new(from.x + (to.x - from.x) * t, from.y + (to.y - from.y) * t);
            self.mouse(at, M::CursorMoved { position: at });
        }
        self.mouse(to, M::ButtonReleased(Button::Left));
    }

    fn wheel(&mut self, at: Point, dx: f32, dy: f32) -> Vec<Action> {
        self.mouse(
            at,
            mouse::Event::WheelScrolled {
                delta: mouse::ScrollDelta::Pixels { x: dx, y: dy },
            },
        )
    }

    fn cmd(&mut self, ch: &str, code: key::Code) -> Vec<Action> {
        let k = Key::Character(ch.into());
        self.send(
            Point::ORIGIN,
            vec![
                Event::Keyboard(keyboard::Event::ModifiersChanged(Modifiers::COMMAND)),
                Event::Keyboard(keyboard::Event::KeyPressed {
                    key: k.clone(),
                    modified_key: k,
                    physical_key: key::Physical::Code(code),
                    location: keyboard::Location::Standard,
                    modifiers: Modifiers::COMMAND,
                    text: None,
                    repeat: false,
                }),
                Event::Keyboard(keyboard::Event::ModifiersChanged(Modifiers::empty())),
            ],
        )
    }

    fn redraw(&mut self, at: Instant) {
        self.send(
            Point::ORIGIN,
            vec![Event::Window(iced::window::Event::RedrawRequested(at))],
        );
    }

    fn shot(&mut self) -> Vec<u8> {
        self.with_ui(|ui, renderer, _| {
            ui.draw(
                renderer,
                &iced::Theme::Light,
                &iced::advanced::renderer::Style { text_color: PAL.fg },
                mouse::Cursor::Unavailable,
            );
            renderer.screenshot(
                Size::new(SIZE.width as u32, SIZE.height as u32),
                1.0,
                PAL.bg,
            )
        })
    }

    /// Screen rectangle of the content of row `key`.
    fn row_rect(&self, key: RowKey) -> Rectangle {
        let inner = self.m.view.0.borrow();
        let i = inner.find(key).unwrap();
        let r = &inner.rows[i];
        Rectangle::new(
            Point::new(inner.row_x(i), r.top - inner.scroll),
            Size::new(inner.row_width(i), r.height),
        )
    }

    fn key(&self, i: usize) -> RowKey {
        self.m.view.spec(i).unwrap().key
    }

    fn first_embed(&self, pred: impl Fn(&Block) -> bool) -> RowKey {
        (0..self.m.view.row_count())
            .map(|i| self.key(i))
            .find(|k| self.m.doc.embeds.get(k).is_some_and(|(_, b)| pred(b)))
            .expect("embed row")
    }

    /// Translations of every scrollable in the tree, in tree order.
    fn scroll_offsets(&mut self) -> Vec<Vector> {
        struct Collect(Vec<Vector>);
        impl Operation for Collect {
            fn traverse(&mut self, operate: &mut dyn FnMut(&mut dyn Operation)) {
                operate(self);
            }
            fn scrollable(
                &mut self,
                _id: Option<&iced::widget::Id>,
                _bounds: Rectangle,
                _content: Rectangle,
                translation: Vector,
                _state: &mut dyn iced::advanced::widget::operation::Scrollable,
            ) {
                self.0.push(translation);
            }
        }
        self.with_ui(|ui, renderer, _| {
            let mut op = Collect(Vec::new());
            ui.operate(renderer, &mut op);
            op.0
        })
    }
}

static EMPTY_FOLDED: std::sync::LazyLock<HashSet<BlockId>> = std::sync::LazyLock::new(HashSet::new);

fn save(name: &str, rgba: &[u8]) {
    if let Some(dir) = std::env::var_os("RICH_EDIT_SHOTS") {
        let path = std::path::PathBuf::from(dir).join(name);
        image::save_buffer(
            &path,
            rgba,
            SIZE.width as u32,
            SIZE.height as u32,
            image::ColorType::Rgba8,
        )
        .expect("save screenshot");
        eprintln!("screenshot: {}", path.display());
    }
}

/// Pixels that differ from the page background inside `r`.
fn ink(rgba: &[u8], r: Rectangle) -> usize {
    let bg = PAL.bg.into_rgba8();
    let w = SIZE.width as usize;
    let (x0, x1) = (
        r.x.max(0.0) as usize,
        (r.x + r.width).min(SIZE.width) as usize,
    );
    let (y0, y1) = (
        r.y.max(0.0) as usize,
        (r.y + r.height).min(SIZE.height) as usize,
    );
    (y0..y1)
        .flat_map(|y| (x0..x1).map(move |x| (y * w + x) * 4))
        .filter(|&i| rgba[i..i + 3] != bg[..3])
        .count()
}

fn changed(a: &[u8], b: &[u8], r: Rectangle) -> usize {
    let w = SIZE.width as usize;
    let (x0, x1) = (
        r.x.max(0.0) as usize,
        (r.x + r.width).min(SIZE.width) as usize,
    );
    let (y0, y1) = (
        r.y.max(0.0) as usize,
        (r.y + r.height).min(SIZE.height) as usize,
    );
    (y0..y1)
        .flat_map(|y| (x0..x1).map(move |x| (y * w + x) * 4))
        .filter(|&i| a[i..i + 3] != b[i..i + 3])
        .count()
}

const MIXED: &str = "# Editing surface\n\nA paragraph with **bold words**, *italic*, `inline code` and a [link](https://example.com). It is long enough to wrap onto a second line in the reading column.\n\n```rust\nfn main() {\n    println!(\"hello\");\n}\n```\n\n- first item\n- second item with **bold**\n- [x] a done task\n\n| Name | Value | Notes |\n| --- | --- | --- |\n| alpha | 1 | the first row |\n| beta | 2 | the second row |\n\n> A quote that the surface draws with its rule.\n\n```mermaid\ngraph LR\n  A --> B\n```\n\n---\n\n## 中文標題\n\n這是一段中文，裡面有**粗體**和`程式碼`。「引號」，標點擠壓。\n";

// ---- step 1: embedding the reader widgets ------------------------------

#[test]
fn rich_edit_embeds_mix_with_text_rows() {
    let mut h = Harness::new(MIXED);
    let shot = h.shot();
    save("rich-edit-mixed.png", &shot);
    let n = h.m.view.row_count();
    // Rows come in document order, without overlap.
    let rects: Vec<Rectangle> = (0..n).map(|i| h.row_rect(h.key(i))).collect();
    for w in rects.windows(2) {
        assert!(
            w[1].y >= w[0].y + w[0].height - 0.5,
            "rows overlap: {:?} then {:?}",
            w[0],
            w[1]
        );
    }
    // Every embedded row in the viewport has a child, laid out at its row,
    // and drew something.
    let code = h.first_embed(|b| matches!(b, Block::CodeBlock { .. }));
    let table = h.first_embed(|b| matches!(b, Block::Table { .. }));
    for key in [code, table] {
        let r = h.row_rect(key);
        assert!(r.height > 30.0, "embed {key} measured {r:?}");
        assert!(ink(&shot, r) > 200, "embed {key} at {r:?} is blank");
    }
    // The text rows drew their glyphs.
    let para = h.row_rect(h.key(1));
    assert!(ink(&shot, para) > 500, "paragraph is blank");
    // The measured heights are the children's layout heights, so they are
    // not the estimates any more.
    let measured = h.m.view.measured_heights();
    assert!(measured.iter().any(|(k, _)| *k == code));
}

#[test]
fn rich_edit_embed_state_survives_the_sliding_band() {
    // A wide table that scrolls sideways, then enough text below to slide
    // the band several times.
    let mut src = String::from("Intro paragraph.\n\n| a | b | c | d | e | f | g | h |\n| - | - | - | - | - | - | - | - |\n");
    src.push_str(&format!(
        "| {} |\n\n",
        (0..8)
            .map(|i| format!("a very long cell number {i} that is wide"))
            .collect::<Vec<_>>()
            .join(" | ")
    ));
    src.push_str("```\nselectable code line one\nsecond line\n```\n\n");
    for i in 0..60 {
        src.push_str(&format!(
            "Paragraph {i} of filler text that keeps the document long.\n\n"
        ));
        if i % 7 == 3 {
            src.push_str(&format!("```\nfiller code {i}\n```\n\n"));
        }
    }
    let mut h = Harness::new(&src);
    let table = h.first_embed(|b| matches!(b, Block::Table { .. }));
    let t = h.row_rect(table);
    let over_table = Point::new(t.x + 100.0, t.y + t.height / 2.0);
    let before = h.scroll_offsets();
    h.wheel(over_table, -120.0, 0.0);
    let after = h.scroll_offsets();
    let moved = |v: &[Vector]| v.iter().map(|t| t.x.abs()).fold(0.0f32, f32::max);
    assert!(
        moved(&before) < 0.5 && moved(&after) > 10.0,
        "table did not scroll: {before:?} → {after:?}"
    );
    let offset = moved(&after);

    // Text selection inside a code block (iced_selection state): select
    // while the block is on screen; it must survive the slide below.
    let code = h.first_embed(
        |b| matches!(b, Block::CodeBlock { code, .. } if code.starts_with("selectable")),
    );
    let c = h.row_rect(code);
    assert!(
        c.y > 0.0 && c.y + c.height < SIZE.height,
        "code block off screen: {c:?}"
    );
    h.drag(
        Point::new(c.x + 17.0, c.y + 26.0),
        Point::new(c.x + 120.0, c.y + 26.0),
    );
    let band0 = h.m.view.band();

    // Scroll the surface in small steps; the table and the code block stay
    // in the band while other embeds enter and leave it.
    let mut slid = false;
    for step in 0..20 {
        if slid && step >= 6 {
            break;
        }
        h.wheel(Point::new(500.0, 400.0), 0.0, -40.0);
        slid |= h.m.view.band() != band0;
    }
    assert!(h.m.view.scroll() > 100.0, "surface did not scroll");
    assert!(h.m.view.band().contains(&table), "table left the band");
    assert!(h.m.view.band().contains(&code), "code block left the band");
    assert!(slid, "the band never changed; the test does not slide it");
    let kept = h.scroll_offsets();
    assert!(
        (moved(&kept) - offset).abs() < 0.5,
        "table scroll offset lost when the band slid: {offset} → {kept:?}"
    );
    h.cmd("c", key::Code::KeyC);
    let copied = h.clipboard.0.clone().unwrap_or_default();
    assert!(
        copied.contains("selectable"),
        "code selection lost: {copied:?}"
    );
}

#[test]
fn rich_edit_band_rows_rebuild_and_leave() {
    let mut src = String::new();
    for i in 0..200 {
        src.push_str(&format!("Paragraph {i}.\n\n```\ncode {i}\n```\n\n"));
    }
    let mut h = Harness::new(&src);
    let band = h.m.view.band();
    assert!(!band.is_empty() && band.len() < 60, "band {}", band.len());
    let _ = h.shot();
    // Jump far: the old children are dropped, the new ones laid out.
    let mid = h.key(h.m.view.row_count() / 2);
    h.m.view.scroll_to_row(mid);
    let shot = h.shot();
    let band2 = h.m.view.band();
    assert!(band2.iter().all(|k| !band.contains(k)));
    let k = band2.iter().copied().find(|k| {
        let r = h.row_rect(*k);
        r.y > 0.0 && r.y + r.height < SIZE.height
    });
    let k = k.expect("an embed fully on screen");
    assert!(
        ink(&shot, h.row_rect(k)) > 100,
        "embed after the jump is blank"
    );
}

// ---- pointer, selection, caret ----------------------------------------

#[test]
fn rich_edit_click_places_the_caret() {
    let mut h = Harness::new("alpha bravo charlie\n\nsecond paragraph\n");
    let k0 = h.key(0);
    // Where byte 6 ("b") is drawn.
    h.m.view.set_caret(Some(TextPos { key: k0, byte: 6 }));
    let at = h.m.view.caret_rect().unwrap();
    h.m.view.apply(Action::Escape);
    assert!(!h.m.view.editing());
    h.click(Point::new(at.x + 2.0, at.y + at.height / 2.0));
    assert_eq!(h.m.view.caret(), Some(TextPos { key: k0, byte: 6 }));
    assert!(h.m.view.editing());
    // Far right of the line: the end of the row.
    let r = h.row_rect(k0);
    h.click(Point::new(r.x + r.width - 2.0, r.y + 4.0));
    assert_eq!(h.m.view.caret().unwrap().byte, "alpha bravo charlie".len());
    // In the gap above the second row: that row.
    let r1 = h.row_rect(h.key(1));
    h.click(Point::new(r1.x + 1.0, r1.y - 2.0));
    assert_eq!(h.m.view.caret().unwrap().key, h.key(1));
    // Esc leaves the editing state.
    h.send(
        Point::ORIGIN,
        vec![Event::Keyboard(keyboard::Event::KeyPressed {
            key: Key::Named(key::Named::Escape),
            modified_key: Key::Named(key::Named::Escape),
            physical_key: key::Physical::Code(key::Code::Escape),
            location: keyboard::Location::Standard,
            modifiers: Modifiers::empty(),
            text: None,
            repeat: false,
        })],
    );
    assert!(!h.m.view.editing());
}

#[test]
fn rich_edit_double_and_triple_click_select_word_and_row() {
    let mut h = Harness::new("alpha bravo charlie\n");
    let k = h.key(0);
    h.m.view.set_caret(Some(TextPos { key: k, byte: 8 }));
    let at = h.m.view.caret_rect().unwrap();
    h.m.view.apply(Action::Escape);
    let p = Point::new(at.x, at.y + at.height / 2.0);
    h.click(p);
    h.click(p);
    assert_eq!(h.m.view.selection_text().as_deref(), Some("bravo"));
    h.click(p);
    assert_eq!(
        h.m.view.selection_text().as_deref(),
        Some("alpha bravo charlie")
    );
}

#[test]
fn rich_edit_drag_selects_across_rows_and_embeds() {
    let mut h =
        Harness::new("one two three\n\n```\nembedded code\n```\n\nfour five six\n\nseven\n");
    let (k0, k2) = (h.key(0), h.key(2));
    let embed = h.key(1);
    let r0 = h.row_rect(k0);
    let r2 = h.row_rect(k2);
    let before = h.shot();
    h.m.view.set_caret(Some(TextPos { key: k0, byte: 4 }));
    let from = h.m.view.caret_rect().unwrap();
    h.m.view.set_caret(Some(TextPos { key: k2, byte: 4 }));
    let to = h.m.view.caret_rect().unwrap();
    h.m.view.apply(Action::Escape);
    h.drag(
        Point::new(from.x + 0.5, from.y + from.height / 2.0),
        Point::new(to.x + 0.5, to.y + to.height / 2.0),
    );
    assert_eq!(
        h.m.view.selection_text().as_deref(),
        Some("two three\nembedded code\nfour")
    );
    assert_eq!(
        h.m.view.target(),
        Some(Target::Range {
            start: TextPos { key: k0, byte: 4 },
            end: TextPos { key: k2, byte: 4 },
        })
    );
    let during = h.shot();
    save("rich-edit-selection.png", &during);
    // The embed between the ends is tinted, the text rows highlighted.
    let e = h.row_rect(embed);
    assert!(changed(&before, &during, e) > 1000, "embed not tinted");
    assert!(
        changed(&before, &during, r0) > 200,
        "first row not highlighted"
    );
    assert!(
        changed(&before, &during, r2) > 100,
        "last row not highlighted"
    );
    // ⌘C copies plain text.
    h.cmd("c", key::Code::KeyC);
    assert_eq!(
        h.clipboard.0.as_deref(),
        Some("two three\nembedded code\nfour")
    );
}

#[test]
fn rich_edit_click_on_an_embed_selects_the_block() {
    let mut h = Harness::new("before\n\n---\n\nafter\n");
    // Lay out one frame first: the rule's measured height replaces its
    // estimate, and the rows below it move up.
    let _ = h.shot();
    let rule = h.key(1);
    // Enter the editing state first (spec 6.1: in the reading state a
    // click on an embed selects nothing).
    let b = h.row_rect(h.key(0));
    h.click(Point::new(b.x + 2.0, b.y + 4.0));
    assert!(h.m.view.editing());
    std::thread::sleep(Duration::from_millis(600));
    let r = h.row_rect(rule);
    h.click(Point::new(r.x + r.width / 2.0, r.y + r.height / 2.0));
    assert_eq!(h.m.view.target(), Some(Target::Block(rule)));
    assert!(h.m.view.editing());
    // Backspace asks the owner to delete the block.
    h.send(
        Point::ORIGIN,
        vec![Event::Keyboard(keyboard::Event::KeyPressed {
            key: Key::Named(key::Named::Backspace),
            modified_key: Key::Named(key::Named::Backspace),
            physical_key: key::Physical::Code(key::Code::Backspace),
            location: keyboard::Location::Standard,
            modifiers: Modifiers::empty(),
            text: None,
            repeat: false,
        })],
    );
    assert_eq!(
        h.requests.last(),
        Some(&Request::Edit {
            edit: Edit::Backspace,
            target: Target::Block(rule)
        })
    );
    // An arrow key leaves the block to the next text row.
    h.m.view.apply(Action::Move {
        motion: Motion::Down,
        select: false,
    });
    assert_eq!(
        h.m.view.caret(),
        Some(TextPos {
            key: h.key(2),
            byte: 0
        })
    );
}

#[test]
fn rich_edit_link_click_opens_and_task_click_toggles() {
    let mut h = Harness::new("see [the docs](https://example.com/docs) here\n\n- [ ] todo\n");
    let k = h.key(0);
    h.m.view.set_caret(Some(TextPos { key: k, byte: 6 }));
    let at = h.m.view.caret_rect().unwrap();
    h.m.view.apply(Action::Escape);
    h.click(Point::new(at.x + 1.0, at.y + at.height / 2.0));
    assert_eq!(
        h.requests.last(),
        Some(&Request::OpenLink(Arc::from("https://example.com/docs")))
    );
    assert!(!h.m.view.editing(), "a link click places no caret (D12)");
    let task = h.key(1);
    let r = h.row_rect(task);
    h.click(Point::new(
        r.x - text_layout::item_indent(1, 16.0) + 7.0,
        r.y + 12.0,
    ));
    assert_eq!(h.requests.last(), Some(&Request::ToggleTask(task)));
}

#[test]
fn rich_edit_arrow_keys_cross_rows_and_skip_embeds() {
    let h = Harness::new("first row\n\n```\ncode\n```\n\nsecond row\n");
    let (k0, k2) = (h.key(0), h.key(2));
    h.m.view.set_caret(Some(TextPos {
        key: k0,
        byte: "first row".len(),
    }));
    h.m.view.apply(Action::Move {
        motion: Motion::Right,
        select: false,
    });
    assert_eq!(h.m.view.caret(), Some(TextPos { key: k2, byte: 0 }));
    h.m.view.apply(Action::Move {
        motion: Motion::Left,
        select: false,
    });
    assert_eq!(h.m.view.caret(), Some(TextPos { key: k0, byte: 9 }));
    h.m.view.apply(Action::Move {
        motion: Motion::Down,
        select: false,
    });
    assert_eq!(h.m.view.caret().unwrap().key, k2);
    h.m.view.apply(Action::Move {
        motion: Motion::Up,
        select: true,
    });
    assert_eq!(
        h.m.view
            .selection_text()
            .as_deref()
            .map(|s| s.contains("code")),
        Some(true)
    );
}

// ---- keyboard and input method ----------------------------------------

#[test]
fn rich_edit_cmd_shortcuts_use_the_physical_key_under_a_cjk_layout() {
    // Zhuyin: the B key types ㄖ, the Z key ㄈ.
    let press = |ch: &str, code: key::Code, modifiers: Modifiers| {
        input::from_event(&keyboard::Event::KeyPressed {
            key: Key::Character(ch.into()),
            modified_key: Key::Character(ch.into()),
            physical_key: key::Physical::Code(code),
            location: keyboard::Location::Standard,
            modifiers,
            text: None,
            repeat: false,
        })
    };
    assert_eq!(
        press("ㄖ", key::Code::KeyB, Modifiers::COMMAND),
        input::KeyOutcome::Action(Action::Edit(Edit::ToggleMark(Mark::Bold)))
    );
    assert_eq!(
        press("ㄈ", key::Code::KeyZ, Modifiers::COMMAND | Modifiers::SHIFT),
        input::KeyOutcome::Action(Action::Edit(Edit::Redo))
    );
    assert_eq!(
        press("ㄏ", key::Code::KeyC, Modifiers::COMMAND),
        input::KeyOutcome::Copy
    );
    // ⌘S is the app's.
    assert_eq!(
        press("ㄋ", key::Code::KeyS, Modifiers::COMMAND),
        input::KeyOutcome::Ignore
    );
}

#[test]
fn rich_edit_keys_do_nothing_without_a_caret() {
    let mut h = Harness::new("text\n");
    let typed = h.send(
        Point::ORIGIN,
        vec![Event::Keyboard(keyboard::Event::KeyPressed {
            key: Key::Character("j".into()),
            modified_key: Key::Character("j".into()),
            physical_key: key::Physical::Code(key::Code::KeyJ),
            location: keyboard::Location::Standard,
            modifiers: Modifiers::empty(),
            text: Some("j".into()),
            repeat: false,
        })],
    );
    assert!(
        typed.is_empty(),
        "the reading state must not type: {typed:?}"
    );
}

#[test]
fn rich_edit_ime_commit_inserts_and_preedit_hides_the_caret() {
    use iced::advanced::input_method::Event as Ime;
    let mut h = Harness::new("中文\n");
    let k = h.key(0);
    let r = h.row_rect(k);
    h.click(Point::new(r.x + r.width - 2.0, r.y + 4.0));
    assert_eq!(
        h.m.view.caret(),
        Some(TextPos {
            key: k,
            byte: "中文".len()
        })
    );
    let t0 = Instant::now();
    h.redraw(t0);
    let caret = h.m.view.caret_rect().unwrap();
    let caret = Rectangle::new(
        Point::new(caret.x - 1.0, caret.y),
        Size::new(4.0, caret.height),
    );
    let with_caret = h.shot();
    let acts = h.send(
        Point::ORIGIN,
        vec![Event::InputMethod(Ime::Preedit("ㄓㄨ".into(), Some(0..3)))],
    );
    assert!(acts.is_empty(), "a preedit does not edit: {acts:?}");
    let composing = h.shot();
    assert!(
        changed(&with_caret, &composing, caret) > 10,
        "the surface's caret must hide while a preedit exists"
    );
    let acts = h.send(
        Point::ORIGIN,
        vec![Event::InputMethod(Ime::Commit("輸入".into()))],
    );
    assert_eq!(acts, vec![Action::Edit(Edit::Insert("輸入".into()))]);
    assert_eq!(h.m.view.spec(0).unwrap().text_str(), "中文輸入");
    assert_eq!(
        h.m.view.caret(),
        Some(TextPos {
            key: k,
            byte: "中文輸入".len()
        })
    );
    let after = h.shot();
    save("rich-edit-ime.png", &after);
}

#[test]
fn rich_edit_caret_blinks() {
    let mut h = Harness::new("blink here\n");
    let k = h.key(0);
    let r = h.row_rect(k);
    h.click(Point::new(r.x + 2.0, r.y + 4.0));
    let t0 = Instant::now();
    h.redraw(t0);
    let c = h.m.view.caret_rect().unwrap();
    let area = Rectangle::new(Point::new(c.x - 1.0, c.y), Size::new(4.0, c.height));
    let on = h.shot();
    h.redraw(t0 + surface::BLINK + Duration::from_millis(10));
    let off = h.shot();
    assert!(changed(&on, &off, area) > 10, "caret did not blink off");
    h.redraw(t0 + surface::BLINK * 2 + Duration::from_millis(10));
    let on2 = h.shot();
    assert_eq!(changed(&on, &on2, area), 0, "caret did not blink back on");
    // Any caret move restarts the blink visible.
    h.m.view.apply(Action::Move {
        motion: Motion::Right,
        select: false,
    });
    h.redraw(t0 + surface::BLINK * 3 + Duration::from_millis(10));
    let c2 = h.m.view.caret_rect().unwrap();
    let moved = h.shot();
    let area2 = Rectangle::new(Point::new(c2.x - 1.0, c2.y), Size::new(4.0, c2.height));
    assert!(
        changed(&off, &moved, area2) > 10,
        "caret is hidden right after a move"
    );
}

// ---- virtualization ----------------------------------------------------

/// The prototype's measurement document: 4,000 paragraphs, 9,468 lines.
fn big_doc(paragraphs: usize) -> String {
    let mut s = String::new();
    for i in 0..paragraphs {
        if i % 20 == 0 {
            s.push_str(&format!("## Section {}\n\n", i / 20));
        }
        if i % 15 == 7 {
            s.push_str("```rust\nfn hello() { println!(\"hi\"); }\n```\n\n");
        }
        s.push_str(&format!(
            "Paragraph {i} with **bold** and *italic* and a [link](https://example.com), \
long enough to wrap onto a second line in the reading column of the window.\n\n"
        ));
    }
    s
}

#[test]
fn rich_edit_scroll_compensates_heights_that_change_above_the_viewport() {
    let src = big_doc(400);
    let mut h = Harness::new(&src);
    let mid = h.key(h.m.view.row_count() / 2);
    h.m.view.scroll_to_row(mid);
    let _ = h.shot();
    let y0 = h.row_rect(mid).y;
    // Scroll up in steps: rows above enter the band and are shaped (their
    // estimates change), embeds above get measured. The tracked row must
    // move by exactly the scrolled amount.
    let mut expected = y0;
    for _ in 0..10 {
        h.wheel(Point::new(500.0, 400.0), 0.0, 37.0);
        expected += 37.0;
        let _ = h.shot();
        let y = h.row_rect(mid).y;
        assert!(
            (y - expected).abs() < 0.5,
            "row jumped: expected {expected}, got {y}"
        );
    }
    // An embed above the viewport that is re-measured taller (its child
    // changed) moves the scroll, not the screen.
    let above = (0..h.m.view.index_of(mid).unwrap())
        .rev()
        .map(|i| h.key(i))
        .find(|k| h.m.doc.embeds.contains_key(k) && h.row_rect(*k).y + h.row_rect(*k).height < 0.0)
        .expect("an embed above the viewport");
    let y1 = h.row_rect(mid).y;
    let grew = {
        let mut inner = h.m.view.0.borrow_mut();
        let i = inner.find(above).unwrap();
        let hgt = inner.rows[i].height;
        inner.measure_embed(i, hgt + 80.0)
    };
    assert!(grew);
    h.m.view.set_size(SIZE);
    assert!(
        (h.row_rect(mid).y - y1).abs() < 0.5,
        "screen jumped after a height change above"
    );
}

#[test]
fn rich_edit_open_and_keystroke_cost_in_the_9468_line_document() {
    let _r = renderer();
    let src = big_doc(4000);
    assert_eq!(src.lines().count(), 9468);
    let doc = doc(&src);
    let rows = doc.rows.clone();
    let t = Instant::now();
    let view = View::new(rows, style()).with_column(crate::theme::READING_MAX_PX, reader_padding());
    view.set_size(SIZE);
    let open = t.elapsed().as_secs_f64() * 1e3;
    assert!(
        view.shaped_count() < 80,
        "shaped {} rows at open",
        view.shaped_count()
    );

    // Caret in the middle; type 300 characters, each the owner's edit of
    // one row plus the surface's relayout.
    let mid = (view.row_count() / 2..view.row_count())
        .find(|&i| view.spec(i).unwrap().role() == Some(TextRole::Paragraph))
        .unwrap();
    let key = view.spec(mid).unwrap().key;
    view.set_caret(Some(TextPos { key, byte: 3 }));
    let mut times = Vec::new();
    for _ in 0..300 {
        let t = Instant::now();
        let req = view.apply(Action::Edit(Edit::Insert("x".into())));
        let Some(Request::Edit {
            target: Target::Caret(pos),
            ..
        }) = req
        else {
            panic!("no edit request")
        };
        let i = view.index_of(pos.key).unwrap();
        let mut spec = view.spec(i).unwrap();
        if let RowContent::Text { text, runs, .. } = &mut spec.content {
            text.insert(pos.byte, 'x');
            runs[0].0 += 1;
        }
        view.splice(i..i + 1, vec![spec]);
        view.set_caret(Some(TextPos {
            key: pos.key,
            byte: pos.byte + 1,
        }));
        times.push(t.elapsed().as_secs_f64() * 1e3);
    }
    times.sort_by(|a, b| a.partial_cmp(b).unwrap());
    let median = times[times.len() / 2];
    let max = times[times.len() - 1];
    let mut moves = Vec::new();
    for _ in 0..200 {
        let t = Instant::now();
        view.apply(Action::Move {
            motion: Motion::Down,
            select: false,
        });
        moves.push(t.elapsed().as_secs_f64() * 1e3);
    }
    moves.sort_by(|a, b| a.partial_cmp(b).unwrap());
    eprintln!(
        "rich_edit cost: 9468 lines, {} rows: open {open:.2} ms; type median {median:.3} ms, max {max:.3} ms; caret down median {:.3} ms",
        view.row_count(),
        moves[moves.len() / 2]
    );
    assert!(
        median < super::KEY_BUDGET_MS,
        "keystroke median {median:.3} ms"
    );
    assert!(open < 100.0, "open {open:.2} ms");
}

#[test]
fn rich_edit_only_the_band_is_shaped_and_estimates_cover_the_rest() {
    let _r = renderer();
    let view = View::new(doc(&big_doc(1000)).rows, style());
    view.set_size(SIZE);
    let shaped = view.shaped_count();
    assert!(shaped > 5 && shaped < 80, "shaped {shaped}");
    assert!(
        view.total_height() > 50_000.0,
        "total {}",
        view.total_height()
    );
    view.apply(Action::ScrollTo(30_000.0));
    assert!(
        view.shaped_count() < shaped * 3,
        "scrolling shaped too much"
    );
}

// ---- parity with the reader --------------------------------------------

/// The reader's screenshot of the same document at the same size, for the
/// side-by-side comparison (rule 19). Not a pixel gate: WP4 owns gate 4.
#[test]
fn rich_edit_reader_side_by_side_screenshots() {
    let mut h = Harness::new(MIXED);
    let surface = h.shot();
    save("rich-edit-surface.png", &surface);
    let (blocks, _) = crate::parser::parse(MIXED);
    let images = ImageCache::default();
    let diagrams = DiagramCache::new(8);
    let mut renderer = renderer();
    let body = crate::render::render(
        &blocks,
        &PAL,
        &Typography::DEFAULT,
        &crate::render::Highlight::default(),
        None,
        &images,
        None,
        &EMPTY_FOLDED,
        None,
        &diagrams,
        0,
        true,
        (0, 0),
        false,
        crate::render::ReadingWidth::Fill,
        None,
        None,
    );
    let page: Element<'_, ReaderMessage> = iced::widget::container(
        iced::widget::container(body)
            .max_width(crate::theme::READING_MAX_PX)
            .width(iced::Length::Fill),
    )
    .padding(reader_padding())
    .center_x(iced::Length::Fill)
    .width(iced::Length::Fill)
    .into();
    let mut ui = UserInterface::build(page, SIZE, Cache::default(), &mut renderer);
    ui.draw(
        &mut renderer,
        &iced::Theme::Light,
        &iced::advanced::renderer::Style { text_color: PAL.fg },
        mouse::Cursor::Unavailable,
    );
    let reader = renderer.screenshot(
        Size::new(SIZE.width as u32, SIZE.height as u32),
        1.0,
        PAL.bg,
    );
    save("rich-edit-reader.png", &reader);
    // Same first heading and paragraph band: the surface's text is not
    // blank where the reader has text.
    let band = Rectangle::new(Point::new(0.0, 0.0), Size::new(SIZE.width, 140.0));
    let (a, b) = (ink(&surface, band), ink(&reader, band));
    assert!(a > 0 && b > 0);
    let ratio = a as f32 / b as f32;
    eprintln!("rich_edit parity: ink in the top band surface {a} reader {b} ratio {ratio:.3}");
    assert!((0.7..1.4).contains(&ratio), "ink ratio {ratio}");
}

// ---- WP2 review fixes ---------------------------------------------------

impl Harness {
    /// The visual lines of text row `key`: (first byte, end byte, line top).
    fn lines(&self, key: RowKey) -> Vec<(usize, usize, f32)> {
        let inner = self.m.view.0.borrow();
        let i = inner.find(key).unwrap();
        let shaped = inner.rows[i].shaped.as_ref().expect("row is shaped");
        shaped
            .buffer
            .layout_runs()
            .map(|run| {
                let start = run.glyphs.first().map_or(0, |g| g.start);
                let end = run.glyphs.last().map_or(0, |g| g.end);
                (start, end, run.line_top)
            })
            .collect()
    }

    fn named_key(&mut self, named: key::Named, code: key::Code, text: Option<&str>) {
        self.send(
            Point::ORIGIN,
            vec![Event::Keyboard(keyboard::Event::KeyPressed {
                key: Key::Named(named),
                modified_key: Key::Named(named),
                physical_key: key::Physical::Code(code),
                location: keyboard::Location::Standard,
                modifiers: Modifiers::empty(),
                text: text.map(Into::into),
                repeat: false,
            })],
        );
    }

    fn mv(&self, motion: Motion) {
        self.m.view.apply(Action::Move {
            motion,
            select: false,
        });
    }
}

/// Chinese wraps between two characters with no space, so the end of one
/// line and the start of the next are the same byte.
fn wrapping() -> String {
    format!("{}\n", "中文段落的軟換行測試，".repeat(16))
}

/// Review #1: at a soft-wrap boundary the caret keeps its affinity.
#[test]
fn rich_edit_soft_wrap_boundary_keeps_the_caret_affinity() {
    let mut h = Harness::new(&wrapping());
    let _ = h.shot();
    let k = h.key(0);
    let lines = h.lines(k);
    assert!(lines.len() >= 3, "paragraph does not wrap: {lines:?}");
    let (_, l1_end, l1_top) = lines[0];
    let (l2_start, l2_end, l2_top) = lines[1];
    assert_eq!(l1_end, l2_start, "no shared boundary byte: {lines:?}");
    let r = h.row_rect(k);

    // A click past the end of line 1: the caret is at the end of line 1.
    h.click(Point::new(r.x + r.width - 1.0, r.y + l1_top + 4.0));
    assert_eq!(
        h.m.view.caret(),
        Some(TextPos {
            key: k,
            byte: l1_end
        })
    );
    let c = h.m.view.caret_rect().unwrap();
    assert!(
        (c.y - (r.y + l1_top)).abs() < 0.5,
        "caret drawn on line 2: {c:?}, line 1 top {}",
        r.y + l1_top
    );
    // End there stays at the end of line 1.
    h.mv(Motion::LineEnd);
    assert_eq!(h.m.view.caret().unwrap().byte, l1_end);
    let c = h.m.view.caret_rect().unwrap();
    assert!(
        (c.y - (r.y + l1_top)).abs() < 0.5,
        "End moved the caret off line 1: {c:?}"
    );

    // A click at the start of line 2: the caret is at the start of line 2.
    std::thread::sleep(Duration::from_millis(600));
    h.click(Point::new(r.x + 1.0, r.y + l2_top + 4.0));
    assert_eq!(
        h.m.view.caret(),
        Some(TextPos {
            key: k,
            byte: l2_start
        })
    );
    let c = h.m.view.caret_rect().unwrap();
    assert!(
        (c.y - (r.y + l2_top)).abs() < 0.5,
        "caret not on line 2: {c:?}"
    );
    // Home stays on line 2; End goes to the end of line 2.
    h.mv(Motion::LineStart);
    assert_eq!(
        h.m.view.caret().unwrap().byte,
        l2_start,
        "Home jumped to line 1"
    );
    let c = h.m.view.caret_rect().unwrap();
    assert!(
        (c.y - (r.y + l2_top)).abs() < 0.5,
        "Home left line 2: {c:?}"
    );
    h.mv(Motion::LineEnd);
    assert_eq!(h.m.view.caret().unwrap().byte, l2_end, "End is stuck");
    let c = h.m.view.caret_rect().unwrap();
    assert!((c.y - (r.y + l2_top)).abs() < 0.5, "End left line 2: {c:?}");
}

/// Review #2: in the reading state a click on an embedded row places no
/// selection, and a key cannot change the document.
#[test]
fn rich_edit_reading_state_click_on_an_embed_does_not_enter_editing() {
    let mut h = Harness::new("before\n\n---\n\nafter\n");
    let _ = h.shot();
    let r = h.row_rect(h.key(1));
    h.click(Point::new(r.x + r.width / 2.0, r.y + r.height / 2.0));
    assert!(
        !h.m.view.editing(),
        "a click on an embed entered the editing state"
    );
    assert_eq!(h.m.view.target(), None);
    h.named_key(key::Named::Space, key::Code::Space, Some(" "));
    h.named_key(key::Named::Backspace, key::Code::Backspace, None);
    assert!(
        h.requests.is_empty(),
        "a key changed the document: {:?}",
        h.requests
    );
}

/// Review #3: a word or row drag can shrink back, and keeps its first
/// word or row.
#[test]
fn rich_edit_word_and_row_drag_shrink_back_to_the_first_unit() {
    let mut h = Harness::new("alpha bravo charlie delta\n\nsecond row\n\nthird row\n");
    let _ = h.shot();
    let k = h.key(0);
    let at = |h: &Harness, key, byte| {
        h.m.view.set_caret(Some(TextPos { key, byte }));
        let c = h.m.view.caret_rect().unwrap();
        Point::new(c.x + 2.0, c.y + c.height / 2.0)
    };
    let charlie = at(&h, k, 13);
    let alpha = at(&h, k, 1);
    let delta = at(&h, k, 21);
    h.m.view.apply(Action::Escape);
    use mouse::{Button, Event as M};
    h.mouse(charlie, M::CursorMoved { position: charlie });
    h.mouse(charlie, M::ButtonPressed(Button::Left));
    h.mouse(charlie, M::ButtonReleased(Button::Left));
    h.mouse(charlie, M::ButtonPressed(Button::Left));
    assert_eq!(h.m.view.selection_text().as_deref(), Some("charlie"));
    h.mouse(alpha, M::CursorMoved { position: alpha });
    assert_eq!(
        h.m.view.selection_text().as_deref(),
        Some("alpha bravo charlie")
    );
    h.mouse(delta, M::CursorMoved { position: delta });
    assert_eq!(
        h.m.view.selection_text().as_deref(),
        Some("charlie delta"),
        "word drag did not shrink back"
    );
    h.mouse(delta, M::ButtonReleased(Button::Left));

    // Row drag: triple click on row 2, drag to row 1, then to row 3.
    let k1 = h.key(1);
    let row2 = at(&h, k1, 3);
    let row1 = at(&h, k, 3);
    let row3 = at(&h, h.key(2), 3);
    h.m.view.apply(Action::Escape);
    std::thread::sleep(Duration::from_millis(5));
    h.mouse(row2, M::CursorMoved { position: row2 });
    for _ in 0..2 {
        h.mouse(row2, M::ButtonPressed(Button::Left));
        h.mouse(row2, M::ButtonReleased(Button::Left));
    }
    h.mouse(row2, M::ButtonPressed(Button::Left));
    assert_eq!(h.m.view.selection_text().as_deref(), Some("second row"));
    h.mouse(row1, M::CursorMoved { position: row1 });
    assert_eq!(
        h.m.view.selection_text().as_deref(),
        Some("alpha bravo charlie delta\nsecond row")
    );
    h.mouse(row3, M::CursorMoved { position: row3 });
    assert_eq!(
        h.m.view.selection_text().as_deref(),
        Some("second row\nthird row"),
        "row drag did not shrink back"
    );
}

/// Review #5: a link opens only for a press on one of its glyphs.
#[test]
fn rich_edit_link_hit_uses_the_glyph_under_the_pointer() {
    let src = "see [the docs](https://example.com/docs) here\n";
    let mut h = Harness::new(src);
    let _ = h.shot();
    let k = h.key(0);
    let (start, end) = (4, 4 + "the docs".len());
    h.m.view.set_caret(Some(TextPos {
        key: k,
        byte: start,
    }));
    let s = h.m.view.caret_rect().unwrap();
    h.m.view.set_caret(Some(TextPos { key: k, byte: end }));
    let e = h.m.view.caret_rect().unwrap();
    h.m.view.apply(Action::Escape);
    let y = s.y + s.height / 2.0;
    // The right half of the space before the link: no link.
    h.click(Point::new(s.x - 1.0, y));
    assert!(
        h.requests.is_empty(),
        "the space before the link opened it: {:?}",
        h.requests
    );
    assert!(h.m.view.editing());
    h.m.view.apply(Action::Escape);
    std::thread::sleep(Duration::from_millis(600));
    // The right half of the link's last glyph: the link.
    h.click(Point::new(e.x - 1.0, y));
    assert_eq!(
        h.requests.last(),
        Some(&Request::OpenLink(Arc::from("https://example.com/docs"))),
        "the last glyph of the link did not open it"
    );
}

/// Review #6: Up/Down across rows keep the on-screen column, whatever the
/// rows' indents.
#[test]
fn rich_edit_vertical_moves_keep_the_screen_column_across_indents() {
    let h = Harness::new("abcdefghijklmnop\n\n- abcdefghijklmnop\n\nabcdefghijklmnop\n");
    let (k0, k1) = (h.key(0), h.key(1));
    h.m.view.set_caret(Some(TextPos { key: k0, byte: 12 }));
    let x0 = h.m.view.caret_rect().unwrap().x;
    h.mv(Motion::Down);
    assert_eq!(h.m.view.caret().unwrap().key, k1);
    let x1 = h.m.view.caret_rect().unwrap().x;
    assert!(
        (x1 - x0).abs() < 6.0,
        "column moved by the indent: {x0} → {x1}"
    );
    h.mv(Motion::Down);
    let x2 = h.m.view.caret_rect().unwrap().x;
    assert!((x2 - x0).abs() < 0.5, "sticky column lost: {x0} → {x2}");
}

/// Review #7: arrow keys leaving a block selection reveal the caret, keep
/// the block when there is no text to go to, and extend with Shift.
#[test]
fn rich_edit_arrow_keys_leaving_a_block_selection() {
    let mut src = String::new();
    for i in 0..40 {
        src.push_str(&format!("Paragraph {i}.\n\n"));
    }
    src.push_str("---\n\nafter the rule\n\n---\n");
    let mut h = Harness::new(&src);
    let n = h.m.view.row_count();
    let (rule, after, last) = (h.key(n - 3), h.key(n - 2), h.key(n - 1));
    // Enter the editing state, then select the first rule as a block.
    h.m.view.set_caret(Some(TextPos {
        key: after,
        byte: 0,
    }));
    let _ = h.shot();
    let r = h.row_rect(rule);
    h.click(Point::new(r.x + r.width / 2.0, r.y + r.height / 2.0));
    assert_eq!(h.m.view.target(), Some(Target::Block(rule)));
    // Scroll away; Down reveals the caret on the next text row.
    h.m.view.apply(Action::ScrollTo(0.0));
    h.mv(Motion::Down);
    assert_eq!(
        h.m.view.caret(),
        Some(TextPos {
            key: after,
            byte: 0
        })
    );
    let c = h.m.view.caret_rect().unwrap();
    assert!(
        c.y >= 0.0 && c.y + c.height <= SIZE.height,
        "caret not revealed: {c:?}"
    );
    // Shift+Up from the block selects across it.
    let _ = h.shot();
    let r = h.row_rect(rule);
    h.click(Point::new(r.x + r.width / 2.0, r.y + r.height / 2.0));
    h.m.view.apply(Action::Move {
        motion: Motion::Up,
        select: true,
    });
    let p39 = h.key(n - 4);
    assert_eq!(
        h.m.view.target(),
        Some(Target::Range {
            start: TextPos {
                key: p39,
                byte: "Paragraph 39.".len()
            },
            end: TextPos {
                key: after,
                byte: 0
            },
        }),
        "Shift+Up from a block does not select across it"
    );
    // The last row is an embed: Down from it keeps the block.
    h.m.view.scroll_to_row(last);
    let _ = h.shot();
    let r = h.row_rect(last);
    assert!(
        r.y > 0.0 && r.y + r.height < SIZE.height,
        "last rule off screen: {r:?}"
    );
    h.click(Point::new(r.x + r.width / 2.0, r.y + r.height / 2.0));
    assert_eq!(h.m.view.target(), Some(Target::Block(last)));
    h.mv(Motion::Down);
    assert_eq!(
        h.m.view.target(),
        Some(Target::Block(last)),
        "Down from the last block cleared it"
    );
}

/// Review #8: Page keys move the caret a whole page, even where the view
/// cannot scroll that far.
#[test]
fn rich_edit_page_keys_move_the_caret_a_page() {
    let mut src = String::new();
    for i in 0..80 {
        src.push_str(&format!("Paragraph {i}.\n\n"));
    }
    let h = Harness::new(&src);
    h.m.view.set_caret(Some(TextPos {
        key: h.key(5),
        byte: 0,
    }));
    assert_eq!(h.m.view.scroll(), 0.0);
    h.mv(Motion::PageUp);
    assert_eq!(
        h.m.view.caret().unwrap().key,
        h.key(0),
        "PageUp at the top did not move the caret"
    );
    h.mv(Motion::PageDown);
    let one = h.m.view.caret().unwrap().key;
    let i1 = h.m.view.index_of(one).unwrap();
    assert!(i1 >= 15, "PageDown moved only to row {i1}");
    h.mv(Motion::DocEnd);
    h.mv(Motion::PageDown);
    assert_eq!(h.m.view.caret().unwrap().key, h.key(79));
}

/// Review #10: a 1-for-1 splice with a new key drops the old key.
#[test]
fn rich_edit_splice_with_a_new_key_drops_the_old_key() {
    let h = Harness::new("one\n\ntwo\n\nthree\n");
    let old = h.key(1);
    let new = RowSpec::rich(
        9_999,
        TextRole::Paragraph,
        vec![("TWO".to_string(), InlineStyle::default())],
    );
    h.m.view.splice(1..2, vec![new]);
    assert_eq!(h.m.view.index_of(9_999), Some(1));
    assert_eq!(h.m.view.index_of(old), None, "the old key still resolves");
}

// ---- WP2 recheck fixes --------------------------------------------------

/// Recheck #1: a splice during a row drag (the owner merged the dragged
/// row into the one above) leaves no stale drag origin behind.
#[test]
fn rich_edit_splice_during_a_row_drag_leaves_no_stale_origin() {
    let mut h = Harness::new("first row\n\nsecond row\n\nlast row\n");
    let _ = h.shot();
    let (k0, k1) = (h.key(0), h.key(1));
    let last = h.row_rect(h.key(2));
    let p = Point::new(last.x + 10.0, last.y + 4.0);
    use mouse::{Button, Event as M};
    h.mouse(p, M::CursorMoved { position: p });
    for _ in 0..2 {
        h.mouse(p, M::ButtonPressed(Button::Left));
        h.mouse(p, M::ButtonReleased(Button::Left));
    }
    h.mouse(p, M::ButtonPressed(Button::Left));
    assert_eq!(h.m.view.selection_text().as_deref(), Some("last row"));
    // The owner deletes the row's text and merges it into the row above,
    // with the button still down.
    let merged = h.m.view.spec(1).unwrap();
    h.m.view.splice(1..3, vec![merged]);
    h.m.view.set_caret(Some(TextPos {
        key: k1,
        byte: "second row".len(),
    }));
    let first = h.row_rect(k0);
    let up = Point::new(first.x + 10.0, first.y + 4.0);
    h.mouse(up, M::CursorMoved { position: up });
    let text = h.m.view.selection_text();
    h.cmd("c", key::Code::KeyC);
    assert_eq!(text.as_deref(), Some("first row\nsecond row"));
}

/// Recheck #1: a word drag's origin is re-mapped by a splice above it and
/// never lands inside a multi-byte character.
#[test]
fn rich_edit_splice_during_a_word_drag_remaps_the_origin() {
    let mut h = Harness::new("above\n\n中文 字詞 選取\n");
    let _ = h.shot();
    let k = h.key(1);
    h.m.view.set_caret(Some(TextPos {
        key: k,
        byte: "中文 ".len() + 3,
    }));
    let c = h.m.view.caret_rect().unwrap();
    h.m.view.apply(Action::Escape);
    let p = Point::new(c.x + 2.0, c.y + c.height / 2.0);
    use mouse::{Button, Event as M};
    h.mouse(p, M::CursorMoved { position: p });
    h.mouse(p, M::ButtonPressed(Button::Left));
    h.mouse(p, M::ButtonReleased(Button::Left));
    h.mouse(p, M::ButtonPressed(Button::Left));
    // Each CJK character is its own word: the press selected "詞".
    assert_eq!(h.m.view.selection_text().as_deref(), Some("詞"));
    // The owner removes the row above; the dragged row moves to index 0
    // and "中" (3 bytes) becomes "X", so the old word bytes fall inside
    // characters.
    let mut spec = h.m.view.spec(1).unwrap();
    if let RowContent::Text { text, runs, .. } = &mut spec.content {
        text.replace_range(0.."中".len(), "X");
        *runs = vec![(text.len(), InlineStyle::default())];
    }
    h.m.view.splice(0..2, vec![spec]);
    h.m.view.set_caret(Some(TextPos { key: k, byte: 0 }));
    let r = h.row_rect(k);
    let end = Point::new(r.x + r.width - 2.0, r.y + 4.0);
    h.mouse(end, M::CursorMoved { position: end });
    let inner = h.m.view.0.borrow();
    let len = inner.rows[0].spec.text_str().len();
    for p in [inner.caret, inner.anchor].into_iter().flatten() {
        assert!(
            p.row < inner.rows.len() && p.byte <= len,
            "stale position {p:?}"
        );
        assert!(
            inner.rows[0].spec.text_str().is_char_boundary(p.byte),
            "inside a character: {p:?}"
        );
    }
}

/// Recheck #2: the owner re-placing the caret where it was keeps its side
/// of a soft-wrap boundary.
#[test]
fn rich_edit_set_caret_at_the_same_place_keeps_the_affinity() {
    // No punctuation: a deleted character must not pull a "，" back onto
    // line 1 (it may not start a line), which would move the boundary.
    let mut h = Harness::new(&format!("{}\n", "中文段落的軟換行測試".repeat(20)));
    let _ = h.shot();
    let k = h.key(0);
    let lines = h.lines(k);
    let (b, l2_top) = (lines[1].0, lines[1].2);
    let r = h.row_rect(k);
    h.click(Point::new(r.x + 1.0, r.y + l2_top + 4.0));
    assert_eq!(h.m.view.caret(), Some(TextPos { key: k, byte: b }));
    // Forward Delete: the owner removes the character after the caret,
    // re-sends the row and puts the caret back at the same byte.
    let mut spec = h.m.view.spec(0).unwrap();
    if let RowContent::Text { text, runs, .. } = &mut spec.content {
        let next = text[b..].chars().next().unwrap().len_utf8();
        text.replace_range(b..b + next, "");
        *runs = vec![(text.len(), InlineStyle::default())];
    }
    h.m.view.replace(k, spec);
    h.m.view.set_caret(Some(TextPos { key: k, byte: b }));
    assert_eq!(h.lines(k)[1].0, b, "the edit moved the wrap boundary");
    let c = h.m.view.caret_rect().unwrap();
    assert!(
        (c.y - (r.y + l2_top)).abs() < 0.5,
        "caret moved to line 1: {c:?}"
    );
    h.mv(Motion::LineEnd);
    let c = h.m.view.caret_rect().unwrap();
    assert!(
        (c.y - (r.y + l2_top)).abs() < 0.5,
        "End stayed on line 1: {c:?}"
    );
}

/// Recheck #3: Shift+Down from a block-selected first row keeps that row in
/// the selection.
#[test]
fn rich_edit_shift_down_from_a_first_row_block_keeps_the_block() {
    let mut h = Harness::new("---\n\nafter the rule\n");
    let (rule, after) = (h.key(0), h.key(1));
    h.m.view.set_caret(Some(TextPos {
        key: after,
        byte: 0,
    }));
    let _ = h.shot();
    let r = h.row_rect(rule);
    h.click(Point::new(r.x + r.width / 2.0, r.y + r.height / 2.0));
    assert_eq!(h.m.view.target(), Some(Target::Block(rule)));
    h.m.view.apply(Action::Move {
        motion: Motion::Down,
        select: true,
    });
    assert_eq!(
        h.m.view.target(),
        Some(Target::Range {
            start: TextPos { key: rule, byte: 0 },
            end: TextPos {
                key: after,
                byte: 0
            },
        }),
        "the block left the selection"
    );
    assert!(
        h.m.view.0.borrow().embed_selected(0),
        "the rule is not tinted"
    );
    // Left collapses to a text row, never onto the embed.
    h.mv(Motion::Left);
    assert_eq!(
        h.m.view.caret(),
        Some(TextPos {
            key: after,
            byte: 0
        })
    );
}

// ---- WP3: review items #4 and #9 of WP2.

#[test]
fn rich_edit_press_outside_the_surface_ends_editing() {
    let mut h = Harness::new("text\n");
    let k = h.key(0);
    h.m.view.set_caret(Some(TextPos { key: k, byte: 0 }));
    let a = h.send(
        Point::new(-5.0, -5.0),
        vec![Event::Mouse(mouse::Event::ButtonPressed(
            mouse::Button::Left,
        ))],
    );
    assert!(a.contains(&Action::Escape), "{a:?}");
    assert!(!h.m.view.editing());
}

#[test]
fn rich_edit_press_in_an_embed_never_strands_the_caret() {
    // A child that takes the press ends editing (#4); one that does not
    // leaves the block selected. Either way no caret is left in a text row
    // while the pointer is in the embed.
    let mut h = Harness::new("text\n\n```\ncode line here\n```\n");
    let _ = h.shot();
    let (k, code) = (h.key(0), h.key(1));
    h.m.view.set_caret(Some(TextPos { key: k, byte: 0 }));
    let r = h.row_rect(code);
    h.click(Point::new(r.x + 30.0, r.y + r.height / 2.0));
    match h.m.view.target() {
        None => assert!(!h.m.view.editing()),
        Some(Target::Block(b)) => assert_eq!(b, code),
        other => panic!("caret stranded: {other:?}"),
    }
}

#[test]
fn rich_edit_keys_type_after_a_caret_set_without_a_click() {
    // Enter in the reading state sets the caret from the app, with no press
    // on the surface: typing must still reach it.
    let mut h = Harness::new("text\n");
    let k = h.key(0);
    h.m.view.set_caret(Some(TextPos { key: k, byte: 0 }));
    let a = h.send(
        Point::ORIGIN,
        vec![Event::Keyboard(keyboard::Event::KeyPressed {
            key: Key::Character("j".into()),
            modified_key: Key::Character("j".into()),
            physical_key: key::Physical::Code(key::Code::KeyJ),
            location: keyboard::Location::Standard,
            modifiers: Modifiers::empty(),
            text: Some("j".into()),
            repeat: false,
        })],
    );
    assert!(a.contains(&Action::Edit(Edit::Insert("j".into()))), "{a:?}");
}

#[test]
fn rich_edit_a_press_on_the_scroll_bar_places_no_caret() {
    let src: String = (0..80).map(|k| format!("row {k}\n\n")).collect();
    let mut h = Harness::new(&src);
    let _ = h.shot();
    let a = h.click(Point::new(SIZE.width - 3.0, SIZE.height * 0.8));
    assert!(
        !a.iter().any(|x| matches!(x, Action::Press { .. })),
        "{a:?}"
    );
    assert!(!h.m.view.editing());
}

// ---- M2 WP6: text structure --------------------------------------------

fn named(n: key::Named, modifiers: Modifiers) -> input::KeyOutcome {
    input::from_event(&keyboard::Event::KeyPressed {
        key: Key::Named(n),
        modified_key: Key::Named(n),
        physical_key: key::Physical::Code(key::Code::Tab),
        location: keyboard::Location::Standard,
        modifiers,
        text: None,
        repeat: false,
    })
}

#[test]
fn rich_text_structure_edit_tab_shift_tab_and_shift_enter() {
    use input::KeyOutcome::Action as A;
    assert_eq!(
        named(key::Named::Tab, Modifiers::empty()),
        A(Action::Edit(Edit::Indent))
    );
    assert_eq!(
        named(key::Named::Tab, Modifiers::SHIFT),
        A(Action::Edit(Edit::Outdent))
    );
    assert_eq!(
        named(key::Named::Enter, Modifiers::SHIFT),
        A(Action::Edit(Edit::LineBreak))
    );
    assert_eq!(
        named(key::Named::Enter, Modifiers::empty()),
        A(Action::Edit(Edit::Enter))
    );
    // ⌘Tab and ⌃Tab belong to the system.
    assert_eq!(
        named(key::Named::Tab, Modifiers::COMMAND),
        input::KeyOutcome::Ignore
    );
}

#[test]
fn rich_text_structure_edit_cmd_k_and_cmd_shift_x_under_a_cjk_layout() {
    // Zhuyin: the K key types ㄜ, the X key ㄌ.
    let press = |ch: &str, code: key::Code, modifiers: Modifiers| {
        input::from_event(&keyboard::Event::KeyPressed {
            key: Key::Character(ch.into()),
            modified_key: Key::Character(ch.into()),
            physical_key: key::Physical::Code(code),
            location: keyboard::Location::Standard,
            modifiers,
            text: None,
            repeat: false,
        })
    };
    assert_eq!(
        press("ㄜ", key::Code::KeyK, Modifiers::COMMAND),
        input::KeyOutcome::Action(Action::EditLink)
    );
    assert_eq!(
        press("ㄌ", key::Code::KeyX, Modifiers::COMMAND | Modifiers::SHIFT),
        input::KeyOutcome::Action(Action::Edit(Edit::ToggleMark(Mark::Strike)))
    );
}

#[test]
fn rich_text_structure_edit_link_click_while_editing_places_the_caret() {
    let mut h = Harness::new("see [the docs](https://example.com/docs) here\n");
    let k = h.key(0);
    h.m.view.set_caret(Some(TextPos { key: k, byte: 6 }));
    let at = h.m.view.caret_rect().unwrap();
    let p = Point::new(at.x + 1.0, at.y + at.height / 2.0);
    // Editing: a plain click on the link places the caret.
    h.m.view.set_caret(Some(TextPos { key: k, byte: 0 }));
    h.click(p);
    assert!(
        !h.requests.iter().any(|r| matches!(r, Request::OpenLink(_))),
        "{:?}",
        h.requests
    );
    let c = h.m.view.caret().expect("a caret");
    assert_eq!(c.key, k);
    assert!((5..=7).contains(&c.byte), "caret at {}", c.byte);
    // ⌘-click opens it.
    use mouse::{Button, Event as M};
    let cmd_click = |h: &mut Harness| {
        h.send(
            p,
            vec![
                Event::Mouse(M::CursorMoved { position: p }),
                Event::Keyboard(keyboard::Event::ModifiersChanged(Modifiers::COMMAND)),
                Event::Mouse(M::ButtonPressed(Button::Left)),
                Event::Mouse(M::ButtonReleased(Button::Left)),
                Event::Keyboard(keyboard::Event::ModifiersChanged(Modifiers::empty())),
            ],
        );
    };
    std::thread::sleep(Duration::from_millis(400)); // no double click
    cmd_click(&mut h);
    assert_eq!(
        h.requests.last(),
        Some(&Request::OpenLink(Arc::from("https://example.com/docs")))
    );
}

#[test]
fn rich_text_structure_edit_cmd_k_targets_the_link_or_the_selection() {
    let h = Harness::new("see [the docs](https://example.com/docs) here\n");
    let k = h.key(0);
    let link = "see ".len().."see the docs".len();
    // Caret inside a link: the whole link, with its URL.
    h.m.view.set_caret(Some(TextPos { key: k, byte: 7 }));
    assert_eq!(
        h.m.view.apply(Action::EditLink),
        Some(Request::EditLink {
            target: Target::Range {
                start: TextPos {
                    key: k,
                    byte: link.start
                },
                end: TextPos {
                    key: k,
                    byte: link.end
                },
            },
            url: Some(Arc::from("https://example.com/docs")),
        })
    );
    // A selection of plain text: that range, no URL yet.
    h.m.view
        .set_selection(TextPos { key: k, byte: 0 }, TextPos { key: k, byte: 3 });
    assert_eq!(
        h.m.view.apply(Action::EditLink),
        Some(Request::EditLink {
            target: Target::Range {
                start: TextPos { key: k, byte: 0 },
                end: TextPos { key: k, byte: 3 },
            },
            url: None,
        })
    );
    // A caret in plain text: insert a link at the caret.
    let end = h.m.view.spec(0).unwrap().text_str().len();
    h.m.view.set_caret(Some(TextPos { key: k, byte: end }));
    assert_eq!(
        h.m.view.apply(Action::EditLink),
        Some(Request::EditLink {
            target: Target::Caret(TextPos { key: k, byte: end }),
            url: None,
        })
    );
    // No caret: nothing.
    h.m.view.apply(Action::Escape);
    assert_eq!(h.m.view.apply(Action::EditLink), None);
}

#[test]
fn rich_text_structure_edit_hard_break_starts_a_line() {
    // A hard break is a `\n` in the row text (doc::Rich::hard_breaks).
    let text = "first half\nsecond half";
    let mut h = Harness::from_doc(Doc {
        rows: vec![RowSpec::text(7, TextRole::Paragraph, text)],
        embeds: Default::default(),
    });
    let _ = h.shot();
    let lines = h.lines(7);
    assert_eq!(lines.len(), 2, "{lines:?}");
    let nl = text.find('\n').unwrap();
    assert!(lines[1].2 > lines[0].2, "{lines:?}");
    // The caret after the break is on the second line, at its left edge.
    h.m.view.set_caret(Some(TextPos {
        key: 7,
        byte: nl + 1,
    }));
    let c = h.m.view.caret_rect().unwrap();
    h.m.view.set_caret(Some(TextPos { key: 7, byte: 0 }));
    let c0 = h.m.view.caret_rect().unwrap();
    assert!(c.y > c0.y + 10.0, "{c:?} vs {c0:?}");
    assert!((c.x - c0.x).abs() < 1.0, "{c:?} vs {c0:?}");
    // Right from the end of the first line goes over the break.
    h.m.view.set_caret(Some(TextPos { key: 7, byte: nl }));
    h.m.view.apply(Action::Move {
        motion: Motion::Right,
        select: false,
    });
    assert_eq!(
        h.m.view.caret(),
        Some(TextPos {
            key: 7,
            byte: nl + 1
        })
    );
}

fn alt_named(named: key::Named, code: key::Code) -> keyboard::Event {
    keyboard::Event::KeyPressed {
        key: Key::Named(named),
        modified_key: Key::Named(named),
        physical_key: key::Physical::Code(code),
        location: keyboard::Location::Standard,
        modifiers: Modifiers::ALT,
        text: None,
        repeat: false,
    }
}

fn alt_shift_named(named: key::Named, code: key::Code) -> keyboard::Event {
    keyboard::Event::KeyPressed {
        key: Key::Named(named),
        modified_key: Key::Named(named),
        physical_key: key::Physical::Code(code),
        location: keyboard::Location::Standard,
        modifiers: Modifiers::ALT | Modifiers::SHIFT,
        text: None,
        repeat: false,
    }
}

#[test]
fn rich_block_ops_edit_option_arrow_key_outcomes() {
    let ev_up = alt_named(key::Named::ArrowUp, key::Code::ArrowUp);
    let ev_down = alt_named(key::Named::ArrowDown, key::Code::ArrowDown);
    let ev_shift_up = alt_shift_named(key::Named::ArrowUp, key::Code::ArrowUp);
    let ev_shift_down = alt_shift_named(key::Named::ArrowDown, key::Code::ArrowDown);

    assert_eq!(
        input::from_event(&ev_up),
        input::KeyOutcome::Action(Action::Edit(Edit::MoveUnitUp))
    );
    assert_eq!(
        input::from_event(&ev_down),
        input::KeyOutcome::Action(Action::Edit(Edit::MoveUnitDown))
    );
    assert_eq!(
        input::from_event(&ev_shift_up),
        input::KeyOutcome::Action(Action::Move {
            motion: Motion::Up,
            select: true,
        })
    );
    assert_eq!(
        input::from_event(&ev_shift_down),
        input::KeyOutcome::Action(Action::Move {
            motion: Motion::Down,
            select: true,
        })
    );

    // macOS NSEvent may attach private-use arrow text (`\u{F700}`/`\u{F701}`) on Option+Arrow.
    let mac_up = keyboard::Event::KeyPressed {
        key: Key::Named(key::Named::ArrowUp),
        modified_key: Key::Named(key::Named::ArrowUp),
        physical_key: key::Physical::Code(key::Code::ArrowUp),
        location: keyboard::Location::Standard,
        modifiers: Modifiers::ALT,
        text: Some("\u{F700}".into()),
        repeat: false,
    };
    let mac_down = keyboard::Event::KeyPressed {
        key: Key::Named(key::Named::ArrowDown),
        modified_key: Key::Named(key::Named::ArrowDown),
        physical_key: key::Physical::Code(key::Code::ArrowDown),
        location: keyboard::Location::Standard,
        modifiers: Modifiers::ALT,
        text: Some("\u{F701}".into()),
        repeat: false,
    };
    assert_eq!(
        input::from_event(&mac_up),
        input::KeyOutcome::Action(Action::Edit(Edit::MoveUnitUp))
    );
    assert_eq!(
        input::from_event(&mac_down),
        input::KeyOutcome::Action(Action::Edit(Edit::MoveUnitDown))
    );
}

#[test]
fn rich_block_ops_edit_drag_handle_hover_drag_drop_cancel_and_click() {
    let mut h = Harness::new("First paragraph\n\nSecond paragraph\n\n```rust\nlet x = 1;\n```\n");
    let keys = h.m.view.keys();
    let k0 = keys[0];
    let k1 = keys[1];
    let k_code = keys[2];

    // Reading state (D13): hovering a row shows no drag handle.
    let (top0, _) = h.m.view.row_extent(k0).unwrap();
    let col_x = h.m.view.column_x();
    h.mouse(
        Point::new(col_x + 10.0, top0 + 6.0),
        mouse::Event::CursorMoved {
            position: Point::new(col_x + 10.0, top0 + 6.0),
        },
    );
    assert!(!h.m.view.editing());
    let handle_pt = Point::new(col_x - 12.0, top0 + 8.0);
    let actions = h.send(
        handle_pt,
        vec![
            Event::Mouse(mouse::Event::CursorMoved {
                position: handle_pt,
            }),
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)),
            Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)),
        ],
    );
    assert!(
        !actions
            .iter()
            .any(|a| matches!(a, Action::OpenBlockMenu { .. })),
        "reading state must not open block menu from gutter: {actions:?}"
    );

    // Editing state: clicking handle opens block menu.
    h.m.view.set_caret(Some(TextPos { key: k0, byte: 0 }));
    let hr = h.m.view.row_handle_rect(k0).expect("handle rect for row 0");
    assert_eq!(hr.width, 16.0);
    assert!((hr.x - (col_x - 20.0)).abs() < 0.5);
    let interaction = h.with_ui(|ui, renderer, clip| {
        let mut msgs = Vec::new();
        let cursor = mouse::Cursor::Available(hr.center());
        let (ui_state, _) = ui.update(
            &[Event::Mouse(mouse::Event::CursorMoved {
                position: hr.center(),
            })],
            cursor,
            renderer,
            clip,
            &mut msgs,
        );
        match ui_state {
            iced_runtime::user_interface::State::Updated {
                mouse_interaction, ..
            } => mouse_interaction,
            iced_runtime::user_interface::State::Outdated => mouse::Interaction::None,
        }
    });
    assert_eq!(interaction, mouse::Interaction::Grab);

    let click_acts = h.send(
        hr.center(),
        vec![
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)),
            Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)),
        ],
    );
    assert!(
        click_acts
            .iter()
            .any(|a| matches!(a, Action::OpenBlockMenu { key, .. } if *key == k0)),
        "clicking handle must emit OpenBlockMenu: {click_acts:?}"
    );

    // Dragging handle down and pressing Esc cancels drag without leaving editing state.
    let (top1, h1) = h.m.view.row_extent(k1).unwrap();
    let esc = Event::Keyboard(keyboard::Event::KeyPressed {
        key: Key::Named(key::Named::Escape),
        modified_key: Key::Named(key::Named::Escape),
        physical_key: key::Physical::Code(key::Code::Escape),
        location: keyboard::Location::Standard,
        modifiers: Modifiers::empty(),
        text: None,
        repeat: false,
    });
    let drop_pt = Point::new(hr.center_x(), top1 + h1 + 2.0);
    let mut cancel_acts = h.mouse(
        hr.center(),
        mouse::Event::CursorMoved {
            position: hr.center(),
        },
    );
    cancel_acts.extend(h.mouse(
        hr.center(),
        mouse::Event::ButtonPressed(mouse::Button::Left),
    ));
    cancel_acts.extend(h.send(
        drop_pt,
        vec![
            Event::Mouse(mouse::Event::CursorMoved { position: drop_pt }),
            esc,
        ],
    ));
    cancel_acts.extend(h.mouse(drop_pt, mouse::Event::ButtonReleased(mouse::Button::Left)));
    assert!(h.m.view.editing(), "Esc during drag must keep caret");
    assert!(
        !cancel_acts
            .iter()
            .any(|a| matches!(a, Action::DropUnit { .. } | Action::Escape)),
        "Esc during drag cancels without DropUnit or Escape: {cancel_acts:?}"
    );

    // Dragging embedded row's handle emits DropUnit without opening block menu.
    let h_code = h.m.view.row_handle_rect(k_code).expect("embed handle rect");
    let drop_at = Point::new(h_code.center_x(), top0 + 1.0);
    let mut drop_acts = h.mouse(
        h_code.center(),
        mouse::Event::CursorMoved {
            position: h_code.center(),
        },
    );
    drop_acts.extend(h.mouse(
        h_code.center(),
        mouse::Event::ButtonPressed(mouse::Button::Left),
    ));
    drop_acts.extend(h.mouse(drop_at, mouse::Event::CursorMoved { position: drop_at }));
    drop_acts.extend(h.mouse(drop_at, mouse::Event::ButtonReleased(mouse::Button::Left)));
    assert!(
        drop_acts
            .iter()
            .any(|a| matches!(a, Action::DropUnit { source, before, .. } if *source == k_code && *before == Some(k0))),
        "dragging embed handle to top must emit DropUnit: {drop_acts:?}"
    );
}

#[test]
fn rich_block_ops_edit_heading_fold_chevron_and_click() {
    let mut h = Harness::new("# Title\n\nBody paragraph\n");
    let keys = h.m.view.keys();
    let head = keys[0];

    // Before folding or hovering: chevron is not painted (reader parity).
    let before = h.shot();
    let chev =
        h.m.view
            .row_chevron_rect(head)
            .expect("heading chevron rect");
    assert_eq!(chev.width, 24.0);
    assert_eq!(chev.height, 24.0);

    // Folded heading shows chevron even without hover, matching the reader.
    let mut folded = HashSet::new();
    folded.insert(head);
    h.m.view.set_folded_rows(folded);
    let after_fold = h.shot();
    assert_ne!(before, after_fold, "folded heading must paint chevron");

    // Clicking chevron emits ToggleFold and stays in reading state.
    h.m.view.set_folded_rows(HashSet::new());
    let acts = h.send(
        chev.center(),
        vec![
            Event::Mouse(mouse::Event::CursorMoved {
                position: chev.center(),
            }),
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)),
            Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)),
        ],
    );
    assert!(
        acts.iter()
            .any(|a| matches!(a, Action::ToggleFold(k) if *k == head)),
        "clicking heading chevron emits ToggleFold: {acts:?}"
    );
    assert!(
        !h.m.view.editing(),
        "clicking fold chevron in reading state must not place a caret"
    );
}

#[test]
fn rich_block_ops_edit_copy_release_and_right_press() {
    let mut h = Harness::new("Hello world\n\n```rust\ncode\n```\n");
    let keys = h.m.view.keys();
    let k0 = keys[0];
    let k1 = keys[1];

    h.m.view
        .set_selection(TextPos { key: k0, byte: 0 }, TextPos { key: k0, byte: 5 });
    assert!(h.m.view.selection_rect().is_some());
    assert!(!h.m.view.selection_crosses_embed());

    // Selection reaching embedded row marks selection_crosses_embed.
    h.m.view
        .set_selection(TextPos { key: k0, byte: 0 }, TextPos { key: k1, byte: 0 });
    assert!(h.m.view.selection_crosses_embed());

    h.m.view
        .set_selection(TextPos { key: k0, byte: 0 }, TextPos { key: k0, byte: 5 });
    let copy_ev = Event::Keyboard(keyboard::Event::KeyPressed {
        key: Key::Character("c".into()),
        modified_key: Key::Character("c".into()),
        physical_key: key::Physical::Code(key::Code::KeyC),
        location: keyboard::Location::Standard,
        modifiers: Modifiers::COMMAND,
        text: None,
        repeat: false,
    });
    let acts = h.send(Point::new(100.0, 40.0), vec![copy_ev]);
    assert_eq!(h.clipboard.0.as_deref(), Some("Hello"));
    assert!(acts.iter().any(|a| matches!(a, Action::Copy)));

    let (top0, _) = h.m.view.row_extent(k0).unwrap();
    let pt = Point::new(h.m.view.column_x() + 10.0, top0 + 8.0);
    let rel_acts = h.send(
        pt,
        vec![
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)),
            Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)),
        ],
    );
    assert!(rel_acts.iter().any(|a| matches!(a, Action::Release)));

    let rp_acts = h.mouse(pt, mouse::Event::ButtonPressed(mouse::Button::Right));
    assert!(rp_acts
        .iter()
        .any(|a| matches!(a, Action::RightPress { .. })));
}

#[test]
fn rich_block_ops_edit_autoscroll_recomputes_drop_slot() {
    let mut src = String::new();
    for i in 0..50 {
        src.push_str(&format!("Paragraph {i}\n\n"));
    }
    let mut h = Harness::new(&src);
    let keys = h.m.view.keys();
    let k0 = keys[0];
    h.m.view.set_caret(Some(TextPos { key: k0, byte: 0 }));

    let hr = h.m.view.row_handle_rect(k0).expect("row 0 handle rect");
    let edge_pt = Point::new(h.m.view.column_x() + 10.0, SIZE.height - 10.0);
    let initial_before = {
        let mut acts = h.mouse(
            hr.center(),
            mouse::Event::CursorMoved {
                position: hr.center(),
            },
        );
        acts.extend(h.mouse(
            hr.center(),
            mouse::Event::ButtonPressed(mouse::Button::Left),
        ));
        acts.extend(h.mouse(edge_pt, mouse::Event::CursorMoved { position: edge_pt }));
        let _ = acts;
        // Target row before scroll: whichever row was around `edge_pt.y`.
        let mut before_key = None;
        for &k in &keys {
            if let Some((top, height)) = h.m.view.row_extent(k) {
                if edge_pt.y < top + height * 0.5 {
                    before_key = Some(k);
                    break;
                }
            }
        }
        before_key
    };
    let initial_before = initial_before.expect("initial slot must be before some visible row");

    // RedrawRequested near bottom edge must request auto-scroll, then after applying
    // Action::Scroll on View, the next RedrawRequested must recompute drop_slot_at.
    let now = Instant::now();
    let scroll_acts = h.send(
        edge_pt,
        vec![Event::Window(iced::window::Event::RedrawRequested(now))],
    );
    let mut scrolled = false;
    for a in scroll_acts {
        if let Action::Scroll(dy) = a {
            let _ = h.m.view.apply(Action::Scroll(dy));
            scrolled = true;
        }
    }
    assert!(
        scrolled,
        "dragging near bottom edge must emit Action::Scroll"
    );
    let _ = h.send(
        edge_pt,
        vec![Event::Window(iced::window::Event::RedrawRequested(
            now + Duration::from_millis(16),
        ))],
    );
    let drop_acts = h.mouse(edge_pt, mouse::Event::ButtonReleased(mouse::Button::Left));
    let dropped_before = drop_acts
        .iter()
        .find_map(|a| match a {
            Action::DropUnit { before, .. } => *before,
            _ => None,
        })
        .expect("drop after auto-scroll must emit DropUnit");
    assert_ne!(
        dropped_before, initial_before,
        "DropUnit before must advance after auto-scroll: still {dropped_before}"
    );
}

#[test]
fn rich_block_ops_edit_window_unfocused_cancels_handle_drag() {
    let mut h = Harness::new("Alpha\n\nBeta\n\nGamma\n");
    let keys = h.m.view.keys();
    let k0 = keys[0];
    h.m.view.set_caret(Some(TextPos { key: k0, byte: 0 }));
    let k2 = keys[2];

    let hr = h.m.view.row_handle_rect(k0).expect("row 0 handle rect");
    let (top2, _) = h.m.view.row_extent(k2).unwrap();
    let drag_pt = Point::new(hr.center_x(), top2 + 2.0);
    let _ = h.mouse(
        hr.center(),
        mouse::Event::CursorMoved {
            position: hr.center(),
        },
    );
    let _ = h.mouse(
        hr.center(),
        mouse::Event::ButtonPressed(mouse::Button::Left),
    );
    let _ = h.mouse(drag_pt, mouse::Event::CursorMoved { position: drag_pt });

    // WindowUnfocused must abort active handle drag so subsequent release/clicks cannot DropUnit.
    let mut after_acts = h.send(drag_pt, vec![Event::Window(iced::window::Event::Unfocused)]);
    after_acts.extend(h.mouse(drag_pt, mouse::Event::ButtonReleased(mouse::Button::Left)));
    after_acts.extend(h.send(
        Point::new(h.m.view.column_x() + 10.0, top2 + 4.0),
        vec![
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)),
            Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)),
        ],
    ));
    assert!(
        !after_acts
            .iter()
            .any(|a| matches!(a, Action::DropUnit { .. } | Action::OpenBlockMenu { .. })),
        "WindowUnfocused must cancel handle drag without emitting DropUnit: {after_acts:?}"
    );
}

#[test]
fn rich_block_ops_edit_drop_depth_by_cursor_x() {
    // 1. Between last item of a list and a following top-level paragraph.
    let h = Harness::new("- a\n- b\n\nPara\n");
    let keys = h.m.view.keys();
    let k_b = keys[1];
    let k_para = keys[2];
    let col_x = h.m.view.column_x();
    let (top_b, h_b) = h.m.view.row_extent(k_b).unwrap();
    let (top_p, _) = h.m.view.row_extent(k_para).unwrap();
    let mid_y = (top_b + h_b + top_p) * 0.5;

    let in_text = h.m.view.drop_slot_at(Point::new(col_x + 48.0, mid_y));
    assert_eq!(in_text.before, Some(k_para));
    assert_eq!(in_text.depth, Some(1));
    assert!(
        in_text.line_x > col_x + 20.0,
        "drop line in list depth must indent left edge: line_x={}, col_x={col_x}",
        in_text.line_x
    );

    let on_marker = h.m.view.drop_slot_at(Point::new(col_x + 8.0, mid_y));
    assert_eq!(on_marker.before, Some(k_para));
    assert_eq!(on_marker.depth, Some(1));
    assert!((on_marker.line_x - in_text.line_x).abs() < 0.1);

    let in_gutter = h.m.view.drop_slot_at(Point::new(col_x - 12.0, mid_y));
    assert_eq!(in_gutter.before, Some(k_para));
    assert_eq!(in_gutter.depth, Some(0));
    assert!((in_gutter.line_x - col_x).abs() < 0.1);

    // 2. At EOF (`before: None`) below a list item.
    let h_eof = Harness::new("- a\n- b\n");
    let k_b_eof = h_eof.m.view.keys()[1];
    let col_eof = h_eof.m.view.column_x();
    let (top_be, h_be) = h_eof.m.view.row_extent(k_b_eof).unwrap();
    let eof_y = top_be + h_be + 10.0;

    let eof_in = h_eof.m.view.drop_slot_at(Point::new(col_eof + 48.0, eof_y));
    assert_eq!(eof_in.before, None);
    assert_eq!(eof_in.depth, Some(1));
    assert!(eof_in.line_x > col_eof + 20.0);

    let eof_out = h_eof.m.view.drop_slot_at(Point::new(col_eof - 12.0, eof_y));
    assert_eq!(eof_out.before, None);
    assert_eq!(eof_out.depth, Some(0));
    assert!((eof_out.line_x - col_eof).abs() < 0.1);
}

// ---- tables wider than the page ----------------------------------------

/// A plain table of `cols` columns with text above and below it, its key and
/// the part of it that shows.
fn wide_table(cols: usize) -> (Harness, RowKey, Rectangle) {
    let mut d = doc(&format!("above\n\nbelow{}\n", "\n\nfiller".repeat(60)));
    let mut runs = Vec::new();
    for k in 0..cols * 2 {
        if k > 0 {
            let sep = char::from(super::rows::TABLE_SEP).to_string();
            runs.push((sep, InlineStyle::default()));
        }
        runs.push((format!("cell {k}"), InlineStyle::default()));
    }
    let role = TextRole::Table { cols: cols as u16 };
    d.rows.insert(1, RowSpec::rich(9_000, role, runs));
    let mut h = Harness::from_doc(d);
    // One frame, so the page knows its size.
    h.shot();
    let key = h.key(1);
    let frame = {
        let inner = h.m.view.0.borrow();
        inner.table_bounds_rect(1).expect("table")
    };
    (h, key, frame)
}

fn hscroll(h: &Harness) -> (f32, f32) {
    let inner = h.m.view.0.borrow();
    (inner.rows[1].hscroll, inner.max_hscroll(1))
}

#[test]
fn a_table_wider_than_the_page_scrolls_sideways() {
    let (mut h, key, frame) = wide_table(16);
    let (at_start, max) = hscroll(&h);
    assert!(at_start == 0.0 && max > 200.0, "{max}");
    // It stays in the reading column instead of running off the window.
    let column = h.m.view.column_w();
    assert!((frame.width - column).abs() < 0.5, "{frame:?} in {column}");
    let first = h.shot();
    let beside = Rectangle::new(
        Point::new(frame.x + frame.width + 1.0, frame.y),
        // Up to the page's own scroll bar.
        Size::new(SIZE.width - 12.0 - frame.x - frame.width, frame.height),
    );
    assert!(beside.width > 10.0);
    assert_eq!(ink(&first, beside), 0, "nothing past the frame");

    // A sideways gesture moves the table, not the page.
    h.wheel(frame.center(), -120.0, -10.0);
    assert_eq!(hscroll(&h).0, 120.0);
    assert_eq!(h.m.view.scroll(), 0.0);
    let moved = h.shot();
    assert!(changed(&first, &moved, frame) > 0, "other columns show");
    assert_eq!(ink(&moved, beside), 0, "nothing past the frame");
    let left = Rectangle::new(
        Point::new(0.0, frame.y),
        Size::new(frame.x - 1.0, frame.height),
    );
    assert_eq!(ink(&moved, left), 0, "nothing before the frame");

    // It stops at both ends.
    h.wheel(frame.center(), -1.0e5, 0.0);
    assert_eq!(hscroll(&h).0, max);
    h.wheel(frame.center(), 1.0e5, 0.0);
    assert_eq!(hscroll(&h).0, 0.0);

    // Up and down still scroll the page, and beside the table a sideways
    // gesture does nothing.
    h.wheel(frame.center(), -5.0, -40.0);
    assert_eq!((h.m.view.scroll(), hscroll(&h).0), (40.0, 0.0));
    let acts = h.wheel(Point::new(frame.center_x(), frame.y - 60.0), -50.0, 0.0);
    assert!(acts.is_empty(), "{acts:?}");
    assert!(h.m.view.index_of(key).is_some());
}

#[test]
fn a_table_that_fits_does_not_scroll_sideways() {
    let (mut h, _, frame) = wide_table(3);
    assert_eq!(hscroll(&h).1, 0.0);
    let acts = h.wheel(frame.center(), -50.0, 0.0);
    assert!(acts.is_empty(), "{acts:?}");
}

#[test]
fn a_click_and_the_caret_follow_a_table_scrolled_sideways() {
    let (mut h, key, frame) = wide_table(16);
    let text = h.m.view.row_text(key);
    let cell = |byte: usize| {
        text[..byte]
            .bytes()
            .filter(|&b| b == super::rows::TABLE_SEP)
            .count()
    };
    let (_, max) = hscroll(&h);

    // Scrolled to the end, a click at the right side lands in the last cell.
    h.wheel(frame.center(), -1.0e5, 0.0);
    let y = frame.y + frame.height * 0.75;
    h.click(Point::new(frame.x + frame.width - 60.0, y));
    let caret = h.m.view.caret().expect("caret");
    assert_eq!((caret.key, cell(caret.byte)), (key, 31));
    let c = h.m.view.caret_rect().expect("caret box");
    assert!(frame.contains(c.center()), "{c:?} in {frame:?}");
    assert_eq!(hscroll(&h).0, max, "a click does not move the table");

    // The caret set in a cell out of sight brings the cell into view, and
    // so does moving into one.
    h.m.view.set_caret(Some(TextPos { key, byte: 0 }));
    assert_eq!(hscroll(&h).0, 0.0);
    for _ in 0..text.len() {
        h.m.view.apply(Action::Move {
            motion: Motion::Right,
            select: false,
        });
        if h.m.view.caret().is_none_or(|c| c.key != key) {
            break;
        }
        let c = h.m.view.caret_rect().expect("caret box");
        assert!(c.x >= frame.x && c.x <= frame.x + frame.width, "{c:?}");
    }

    // An edit keeps the place.
    h.m.view.set_caret(Some(TextPos {
        key,
        byte: text.len(),
    }));
    let before = hscroll(&h).0;
    assert!(before > 0.0);
    let i = h.m.view.index_of(key).unwrap();
    let mut spec = h.m.view.spec(i).unwrap();
    if let RowContent::Text { text, runs, .. } = &mut spec.content {
        text.push('x');
        runs.push((1, InlineStyle::default()));
    }
    h.m.view.replace(key, spec);
    assert!((hscroll(&h).0 - before).abs() < 1.0);
}

#[test]
fn the_bar_of_a_wide_table_drags_it_sideways() {
    let (mut h, _, frame) = wide_table(16);
    let thumb = h.m.view.0.borrow().table_thumb(1).expect("thumb");
    assert!(frame.contains(thumb.center()));
    let to = Point::new(frame.x + frame.width + 200.0, thumb.center_y());
    h.drag(thumb.center(), to);
    let (x, max) = hscroll(&h);
    assert_eq!(x, max);
    assert!(h.m.view.caret().is_none(), "no caret from the drag");
}
