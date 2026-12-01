//! Headless tests of the WYSIWYG document in the app (MDV-051 WP3). All
//! names start with `rich_app`.
//!
//! The whole `App::view` is built at a window size, so the surface sits
//! where the app puts it. Keys go to the widgets and to `key_message`, as
//! the app's keyboard subscription does.
//!
//! Set `RICH_APP_SHOTS=<dir>` to write the screenshots.

use super::*;
use crate::doc::NodeId;
use crate::edit::{Action, TextPos};
use iced::keyboard::{self, key, Key, Modifiers};
use iced::{mouse, Event, Point, Rectangle, Size, Vector};
use iced_runtime::user_interface::{Cache, UserInterface};

const SIZE: Size = Size::new(1280.0, 800.0);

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

struct H {
    app: App,
    renderer: iced::Renderer,
    cache: Option<Cache>,
    clip: Clip,
    /// Screen position of the surface's top-left corner.
    origin: Vector,
}

fn renderer() -> iced::Renderer {
    use iced::advanced::renderer::Headless;
    iced::futures::executor::block_on(<iced::Renderer as Headless>::new(
        iced::Font::DEFAULT,
        iced::Pixels(16.0),
        Some("tiny-skia"),
    ))
    .expect("headless tiny-skia renderer")
}

fn press(key: Key, code: key::Code, modifiers: Modifiers, text: Option<&str>) -> Event {
    Event::Keyboard(keyboard::Event::KeyPressed {
        key: key.clone(),
        modified_key: key,
        physical_key: key::Physical::Code(code),
        location: keyboard::Location::Standard,
        modifiers,
        text: text.map(Into::into),
        repeat: false,
    })
}

const LEFT_DOWN: Event = Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left));
const LEFT_UP: Event = Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left));
const RIGHT_DOWN: Event = Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Right));

fn moved(position: Point) -> Event {
    Event::Mouse(mouse::Event::CursorMoved { position })
}

/// A left click at `at`: the move, the press and the release.
fn click_events(at: Point) -> Vec<Event> {
    vec![moved(at), LEFT_DOWN, LEFT_UP]
}

fn named(n: key::Named, code: key::Code) -> Event {
    press(Key::Named(n), code, Modifiers::empty(), None)
}

fn ch(c: &str, code: key::Code) -> Event {
    press(Key::Character(c.into()), code, Modifiers::empty(), Some(c))
}

fn cmd(c: &str, code: key::Code) -> Event {
    press(Key::Character(c.into()), code, Modifiers::COMMAND, None)
}

/// What `pick` takes from the actions a task gives at once (`Task::done`,
/// batches of them).
fn drained<T>(
    task: Task<Message>,
    pick: impl Fn(iced_runtime::Action<Message>) -> Option<T>,
) -> Vec<T> {
    use iced::futures::task::{noop_waker, Context, Poll};
    use iced::futures::StreamExt;
    let Some(mut stream) = iced_runtime::task::into_stream(task) else {
        return Vec::new();
    };
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_time()
        .build()
        .expect("tokio test runtime");
    let _guard = runtime.enter();
    let waker = noop_waker();
    let mut cx = Context::from_waker(&waker);
    let mut out = Vec::new();
    let mut pending = 0u8;
    for _ in 0..64 {
        match stream.poll_next_unpin(&mut cx) {
            Poll::Ready(Some(action)) => {
                pending = 0;
                out.extend(pick(action));
            }
            Poll::Pending => {
                pending += 1;
                if pending >= 2 {
                    break;
                }
            }
            Poll::Ready(None) => break,
        }
    }
    out
}

/// The messages a task gives at once.
fn outputs(task: Task<Message>) -> Vec<Message> {
    drained(task, |action| match action {
        iced_runtime::Action::Output(m) => Some(m),
        _ => None,
    })
}

fn clipboard_writes(task: Task<Message>) -> Vec<String> {
    drained(task, |action| match action {
        iced_runtime::Action::Clipboard(iced_runtime::clipboard::Action::Write {
            contents,
            ..
        }) => Some(contents),
        _ => None,
    })
}

fn rd(app: &App) -> &rich::RichDoc {
    app.rich.doc.as_ref().expect("a WYSIWYG document")
}

fn ids(app: &App) -> Vec<NodeId> {
    rd(app).doc.nodes().iter().map(|n| n.id()).collect()
}

/// Key of the first row whose text contains `needle`.
fn row_with(app: &App, needle: &str) -> u64 {
    let view = &rd(app).view;
    (0..view.row_count())
        .filter_map(|i| view.spec(i))
        .find(|s| match &s.content {
            crate::edit::RowContent::Text { text, .. } => text.contains(needle),
            crate::edit::RowContent::Embed { plain } => plain.contains(needle),
        })
        .map(|s| s.key)
        .unwrap_or_else(|| panic!("no row with {needle:?}"))
}

fn pos(key: u64, byte: usize) -> TextPos {
    TextPos { key, byte }
}

fn ast_text(app: &App) -> String {
    crate::plain_text::document(&app.ast)
}

fn long(n: usize) -> String {
    (0..n)
        .map(|k| format!("Paragraph number {k} with some words.\n\n"))
        .collect()
}

impl H {
    fn new(source: &str) -> Self {
        Self::with(App::rich_for_test(source))
    }

    fn with(app: App) -> Self {
        let mut h = Self {
            app,
            renderer: renderer(),
            cache: None,
            clip: Clip::default(),
            origin: Vector::ZERO,
        };
        h.calibrate();
        h
    }

    /// Finds the surface's origin from the local point of a press it
    /// reports. The press is not applied.
    fn calibrate(&mut self) {
        let at = Point::new(SIZE.width * 0.5, SIZE.height - 60.0);
        let msgs = self.raw(at, click_events(at));
        let local = msgs
            .iter()
            .find_map(|m| match m {
                Message::Rich(Action::Press { at, .. }) => Some(*at),
                _ => None,
            })
            .expect("the surface takes a press in the reader area");
        self.origin = Vector::new(at.x - local.x, at.y - local.y);
        // Let the next click count as a single one.
        std::thread::sleep(std::time::Duration::from_millis(400));
    }

    /// Runs the events through the widgets and returns their messages
    /// without applying them.
    fn raw(&mut self, at: Point, events: Vec<Event>) -> Vec<Message> {
        let cache = self.cache.take().unwrap_or_default();
        let mut msgs = Vec::new();
        let mut ui = UserInterface::build(self.app.view(), SIZE, cache, &mut self.renderer);
        let _ = ui.update(
            &events,
            mouse::Cursor::Available(at),
            &mut self.renderer,
            &mut self.clip,
            &mut msgs,
        );
        self.cache = Some(ui.into_cache());
        msgs
    }

    /// Sends the events and applies the messages, as the app does. Key
    /// events also go through `key_message`. Returns the messages and the
    /// immediate outputs of their tasks.
    fn send(&mut self, at: Point, events: Vec<Event>) -> Vec<Message> {
        let context = self.app.key_context();
        let mut msgs = self.raw(at, events.clone());
        for ev in events {
            if matches!(ev, Event::Keyboard(_)) {
                let m = key_message(context, ev, false);
                if !matches!(m, Message::Noop) {
                    msgs.push(m);
                }
            }
        }
        let mut out = msgs.clone();
        for m in msgs {
            // Only a press's task is drained: edit and save tasks hold
            // timers and writes that need a runtime.
            let drain = matches!(m, Message::Rich(Action::Press { .. }));
            let task = self.app.update(m);
            if drain {
                out.extend(outputs(task));
            }
        }
        out
    }

    fn key(&mut self, ev: Event) -> Vec<Message> {
        self.send(Point::ORIGIN, vec![ev])
    }

    fn type_text(&mut self, s: &str) {
        for c in s.chars() {
            let t = c.to_string();
            self.key(ch(&t, key::Code::KeyX));
        }
    }

    /// The document as Markdown.
    fn md(&self) -> String {
        rd(&self.app).doc.markdown()
    }

    fn caret(&self) -> Option<TextPos> {
        rd(&self.app).view.caret()
    }

    fn set_caret(&self, key: u64, byte: usize) {
        rd(&self.app).view.set_caret(Some(pos(key, byte)));
    }

    /// Selects from `a` to `b`, as a drag would.
    fn select(&self, a: TextPos, b: TextPos) {
        rd(&self.app).view.set_selection(a, b);
    }

    /// Applies `message` as the app does; its task is dropped.
    fn apply(&mut self, message: Message) {
        let _ = self.app.update(message);
    }

    fn click(&mut self, at: Point) -> Vec<Message> {
        self.send(at, click_events(at))
    }

    /// Screen rectangle of the content of row `key`.
    fn row_rect(&self, key: u64) -> Rectangle {
        let inner = rd(&self.app).view.0.borrow();
        inner.row_rect(inner.find(key).expect("row")) + self.origin
    }

    /// Presses the left button at `from` and releases it at `to`.
    fn drag(&mut self, from: Point, to: Point) {
        self.send(from, vec![moved(from), LEFT_DOWN]);
        self.send(to, vec![moved(to), LEFT_UP]);
    }

    fn right_click(&mut self, at: Point) {
        self.send(at, vec![moved(at), RIGHT_DOWN]);
    }

    fn click_row(&mut self, key: u64, dx: f32) -> Vec<Message> {
        let r = self.row_rect(key);
        self.click(Point::new(r.x + dx, r.y + r.height.min(20.0) * 0.5))
    }

    fn pixels(&mut self) -> Vec<u8> {
        self.pixels_with_cursor(mouse::Cursor::Unavailable)
    }

    fn pixels_with_cursor(&mut self, cursor: mouse::Cursor) -> Vec<u8> {
        self.pixels_at_size(SIZE, cursor)
    }

    fn pixels_at_size(&mut self, size: Size, cursor: mouse::Cursor) -> Vec<u8> {
        use iced::advanced::renderer::Headless;
        let cache = self.cache.take().unwrap_or_default();
        let mut msgs = Vec::new();
        let mut ui = UserInterface::build(self.app.view(), size, cache, &mut self.renderer);
        let mut events = Vec::new();
        if let mouse::Cursor::Available(position) = cursor {
            events.push(moved(position));
        }
        events.push(Event::Window(iced::window::Event::RedrawRequested(
            std::time::Instant::now(),
        )));
        let _ = ui.update(
            &events,
            cursor,
            &mut self.renderer,
            &mut self.clip,
            &mut msgs,
        );
        ui.draw(
            &mut self.renderer,
            &iced::Theme::Light,
            &iced::advanced::renderer::Style {
                text_color: self.app.palette.fg,
            },
            cursor,
        );
        self.cache = Some(ui.into_cache());
        self.renderer.screenshot(
            Size::new(size.width as u32, size.height as u32),
            1.0,
            self.app.palette.bg,
        )
    }

    fn shot(&mut self, name: &str) -> Vec<u8> {
        let px = self.pixels();
        save(name, &px);
        px
    }
}

fn save(name: &str, rgba: &[u8]) {
    let Ok(dir) = std::env::var("RICH_APP_SHOTS") else {
        return;
    };
    let dir = std::path::PathBuf::from(dir);
    let _ = std::fs::create_dir_all(&dir);
    let img = image::RgbaImage::from_raw(SIZE.width as u32, SIZE.height as u32, rgba.to_vec())
        .expect("rgba size");
    img.save(dir.join(format!("{name}.png")))
        .expect("write png");
}

// ---- flag and reading state ----

#[test]
fn rich_app_flag_off_leaves_the_reader_unchanged() {
    let source = "# Title\n\nSome text.\n\n- a\n- b\n";
    let mut app = App::default();
    assert!(!app.rich.enabled);
    let _ = app.update(Message::FileLoaded(Ok((
        PathBuf::from("/tmp/rich-off.md"),
        source.to_string(),
    ))));
    assert!(app.rich.doc.is_none());
    assert!(!app.rich_shown());
    let (parsed, _) = parser::parse(source);
    let want: Vec<BlockId> = parsed.iter().map(|(id, _)| *id).collect();
    let have: Vec<BlockId> = app.ast.iter().map(|(id, _)| *id).collect();
    assert_eq!(have, want, "flag off: content-hashed ids as before");
    let ctx = app.key_context();
    assert!(!ctx.rich_editing && !ctx.rich_reading);
}

#[test]
fn rich_app_opens_in_the_reading_state() {
    let mut h = H::new("# Title\n\nSome text.\n\n```\ncode\n```\n");
    assert!(h.app.rich_shown());
    assert!(h.app.rich_reading());
    assert!(!h.app.rich_editing());
    assert_eq!(rd(&h.app).view.row_count(), 3);
    assert_eq!(h.caret(), None);
    let _ = h.shot("01-reading");
}

#[test]
fn rich_app_click_places_the_caret() {
    let mut h = H::new("# Title\n\nSome text.\n");
    let k = row_with(&h.app, "Some text");
    h.click_row(k, 2.0);
    let caret = h.caret().expect("a caret");
    assert_eq!(caret.key, k);
    assert!(h.app.rich_editing());
    assert!(h.app.key_context().rich_editing);
    let _ = h.shot("02-caret");
}

#[test]
fn rich_app_typing_updates_ast_and_rows_and_keeps_block_ids() {
    let mut h = H::new("# Title\n\nSome text.\n\nLast.\n");
    let ids_before: Vec<BlockId> = h.app.ast.iter().map(|(id, _)| *id).collect();
    let k = row_with(&h.app, "Some text");
    h.click_row(k, 1.0);
    h.set_caret(k, 0);
    h.apply(Message::Rich(Action::Move {
        motion: crate::edit::Motion::LineEnd,
        select: false,
    }));
    h.type_text(" more");
    assert!(
        ast_text(&h.app).contains("Some text. more"),
        "{}",
        ast_text(&h.app)
    );
    assert!(
        row_with(&h.app, "Some text. more") == k,
        "same row, new text"
    );
    let ids_after: Vec<BlockId> = h.app.ast.iter().map(|(id, _)| *id).collect();
    assert_eq!(ids_after, ids_before, "block ids survive typing");
    assert!(h.app.dirty);
    // The derived views wait for the settle.
    assert!(!h.app.source.contains("more"));
    h.app.rich_settle();
    assert_eq!(h.app.source, "# Title\n\nSome text. more\n\nLast.\n");
    assert_eq!(h.app.block_lines, vec![1, 3, 5]);
    let _ = h.shot("03-typed");
}

#[test]
fn rich_app_enter_in_reading_places_a_caret() {
    let mut h = H::new("```\ncode\n```\n\nFirst text.\n\nSecond.\n");
    let ctx = h.app.key_context();
    assert!(ctx.rich_reading);
    assert!(matches!(
        key_message(ctx, named(key::Named::Enter, key::Code::Enter), false),
        Message::RichEnter
    ));
    h.key(named(key::Named::Enter, key::Code::Enter));
    let caret = h.caret().expect("Enter places a caret");
    assert_eq!(
        caret,
        TextPos {
            key: row_with(&h.app, "First text"),
            byte: 0
        }
    );
    // And typing works at once, with no click (the surface has no focus).
    h.type_text("X");
    assert!(ast_text(&h.app).contains("XFirst text."));
}

#[test]
fn rich_app_escape_returns_to_reading() {
    let mut h = H::new("Some text.\n");
    let k = row_with(&h.app, "Some text");
    h.click_row(k, 2.0);
    assert!(h.app.rich_editing());
    h.key(named(key::Named::Escape, key::Code::Escape));
    assert!(!h.app.rich_editing());
    assert!(h.app.rich_reading());
    assert_eq!(rd(&h.app).doc.selection(), None);
}

#[test]
fn rich_app_bare_keys_scroll_while_reading_and_are_blocked_while_editing() {
    let mut h = H::new(&long(80));
    let _ = h.shot("04-long");
    assert_eq!(rd(&h.app).view.scroll(), 0.0);
    h.key(ch("j", key::Code::KeyJ));
    assert!(
        rd(&h.app).view.scroll() > 0.0,
        "j scrolls the reading surface"
    );
    h.key(named(key::Named::End, key::Code::End));
    let bottom = rd(&h.app).view.scroll();
    assert!(bottom > 1000.0);
    h.key(named(key::Named::Home, key::Code::Home));
    assert_eq!(rd(&h.app).view.scroll(), 0.0);

    let k = row_with(&h.app, "number 0 ");
    h.click_row(k, 2.0);
    let ctx = h.app.key_context();
    assert!(ctx.rich_editing);
    for ev in [
        ch("j", key::Code::KeyJ),
        named(key::Named::Space, key::Code::Space),
        cmd("e", key::Code::KeyE),
        cmd("b", key::Code::KeyB),
        cmd("k", key::Code::KeyK),
        cmd("z", key::Code::KeyZ),
    ] {
        let m = key_message(ctx, ev.clone(), false);
        assert!(matches!(m, Message::Noop), "{ev:?} → {m:?}");
    }
    assert!(matches!(
        key_message(ctx, cmd("s", key::Code::KeyS), false),
        Message::SaveFile
    ));
    assert!(matches!(
        key_message(ctx, cmd("f", key::Code::KeyF), false),
        Message::ToggleSearch
    ));
    // `j` typed, not scrolled.
    h.set_caret(k, 0);
    h.type_text("j");
    assert_eq!(rd(&h.app).view.scroll(), 0.0);
    assert!(ast_text(&h.app).starts_with("jParagraph number 0 "));
}

// ---- save, Zen, reload ----

#[test]
fn rich_app_save_writes_markdown_and_clears_dirty() {
    let mut h = H::new("# Title\n\nSome *text*.\n");
    let k = row_with(&h.app, "Some text");
    h.set_caret(k, 0);
    h.type_text("A ");
    assert!(h.app.dirty);
    h.apply(Message::SaveFile);
    assert_eq!(h.app.source, "# Title\n\nA Some *text*.\n");
    let saved = h.app.source.clone();
    h.apply(Message::FileSaved {
        result: Ok(()),
        saved_source: saved,
    });
    assert!(!h.app.dirty);
    assert!(!rd(&h.app).doc.is_dirty());
}

#[test]
fn rich_app_zen_round_trip_keeps_ids() {
    let mut h = H::new("# Title\n\nOne.\n\nTwo.\n");
    let before = ids(&h.app);
    let k = row_with(&h.app, "One");
    h.set_caret(k, 0);
    h.type_text("Z");
    // Zen takes the edit still in the debounce.
    h.apply(Message::ToggleViewMode);
    assert_eq!(h.app.view_mode, ViewMode::Raw);
    assert_eq!(
        h.app.editor.as_ref().unwrap().text(),
        "# Title\n\nZOne.\n\nTwo.\n"
    );
    assert!(!h.app.rich_shown());
    // An edit in Zen.
    h.app.editor = Some(iced::widget::text_editor::Content::with_text(
        "# Title\n\nZOne.\n\nTwo!\n",
    ));
    h.apply(Message::ToggleViewMode);
    assert_eq!(h.app.view_mode, ViewMode::Rendered);
    assert!(h.app.rich_shown());
    assert_eq!(h.md(), "# Title\n\nZOne.\n\nTwo!\n");
    let after = ids(&h.app);
    assert_eq!(after[..2], before[..2], "unchanged nodes keep their ids");
    assert!(ast_text(&h.app).contains("Two!"));
}

#[test]
fn rich_app_watcher_reload_keeps_ids() {
    let mut h = H::new("# Title\n\nOne.\n\nTwo.\n");
    let before = ids(&h.app);
    let path = h.app.file.clone().unwrap();
    h.apply(Message::FileLoaded(Ok((
        path,
        "# Title\n\nOne.\n\nTwo, changed.\n".into(),
    ))));
    let after = ids(&h.app);
    assert_eq!(after[..2], before[..2]);
    assert!(ast_text(&h.app).contains("Two, changed."));
    assert!(row_with(&h.app, "Two, changed") > 0);
}

#[test]
fn rich_app_dirty_external_change_offers_both_choices() {
    let mut h = H::new("# Title\n\nOne.\n\nTwo.\n");
    let path = h.app.file.clone().unwrap();
    let k = row_with(&h.app, "One");
    h.set_caret(k, 0);
    h.type_text("Mine ");
    assert!(h.app.dirty);
    h.apply(Message::FileChanged(path.clone()));
    let disk = "# Title\n\nOne.\n\nTwo from disk.\n".to_string();
    h.apply(Message::RichDiskLoaded(Ok((path.clone(), disk.clone()))));
    assert_eq!(rd(&h.app).disk.as_deref(), Some(disk.as_str()));
    let _ = h.shot("05-conflict-bar");
    // Keep mine: the bar goes, the edit stays.
    h.apply(Message::RichKeepMine);
    assert!(rd(&h.app).disk.is_none());
    assert!(ast_text(&h.app).contains("Mine One."));
    assert!(h.app.dirty);
    // Again, and load the disk version this time.
    h.apply(Message::RichDiskLoaded(Ok((path.clone(), disk.clone()))));
    let before = ids(&h.app);
    h.apply(Message::RichLoadDisk);
    assert!(rd(&h.app).disk.is_none());
    assert_eq!(h.app.source, disk);
    assert_eq!(h.md(), disk);
    assert!(!h.app.dirty);
    assert_eq!(ids(&h.app)[0], before[0], "the heading keeps its id");
}

// ---- search, links, folds, outline, goto ----

#[test]
fn rich_app_search_highlights_text_rows() {
    let mut h = H::new("alpha beta\n\ngamma beta beta\n");
    h.app.query = "beta".into();
    h.app.rebuild_matches();
    h.apply(Message::Noop);
    let k0 = row_with(&h.app, "alpha");
    let k1 = row_with(&h.app, "gamma");
    let inner = rd(&h.app).view.0.borrow();
    assert_eq!(inner.highlights(k0), &[(6..10, true)]);
    assert_eq!(inner.highlights(k1), &[(6..10, false), (11..15, false)]);
    drop(inner);
    let _ = h.shot("06-search");
}

#[test]
fn rich_app_link_click_opens_the_link() {
    let mut h = H::new("[the docs](https://example.com/docs)\n");
    let k = row_with(&h.app, "the docs");
    let out = h.click_row(k, 6.0);
    assert!(
        out.iter()
            .any(|m| matches!(m, Message::OpenLink(u) if u == "https://example.com/docs")),
        "{out:?}"
    );
    assert!(!h.app.rich_editing(), "a link click places no caret");
}

#[test]
fn rich_app_fold_hides_rows() {
    let mut h = H::new("# A\n\nunder a\n\n# B\n\nunder b\n");
    assert_eq!(rd(&h.app).view.row_count(), 4);
    let heading = h.app.ast[0].0;
    h.apply(Message::ToggleFold(heading));
    let keys = rd(&h.app).view.keys();
    assert_eq!(keys.len(), 3, "the paragraph under A is hidden");
    assert!(rd(&h.app).view.spec(1).is_some());
    let _ = h.shot("07-folded");
    h.apply(Message::ToggleFold(heading));
    assert_eq!(rd(&h.app).view.row_count(), 4);
}

#[test]
fn rich_app_outline_and_goto_lines_with_frontmatter() {
    let mut src = String::from("---\ntitle: t\n---\n\n# Alpha\n\ntext\n\n");
    src.push_str(&long(60));
    src.push_str("## Beta\n\nmore\n");
    let mut h = H::new(&src);
    let lines: Vec<u32> = h.app.outline_sections.iter().map(|s| s.line).collect();
    let beta_line = src.lines().position(|l| l == "## Beta").unwrap() as u32 + 1;
    assert_eq!(lines, vec![5, beta_line]);
    assert_eq!(h.app.block_lines[0], 5);
    let r = apply_goto(&mut h.app, 1, Some(beta_line), None);
    assert!(
        format!("{r:?}").contains("Ok") || format!("{r:?}").contains("ok"),
        "{r:?}"
    );
    let beta = row_with(&h.app, "Beta");
    let (top, _) = rd(&h.app).view.row_extent(beta).unwrap();
    let scroll = rd(&h.app).view.scroll();
    let vh = rd(&h.app).view.viewport_height();
    assert!(
        top > scroll && top < scroll + vh,
        "Beta on screen: {top} in {scroll}+{vh}"
    );
    let _ = h.shot("08-goto");
    // Outline jump puts the heading at the top.
    h.apply(Message::ScrollToTop);
    let _ = h.app.scroll_to_block_top(0);
    assert!(rd(&h.app).view.scroll() < 200.0);
    // The spy sees the top entry.
    assert_eq!(h.app.rich_top_entry(), Some(0));
}

// ---- the surface in the app (#4, #9) ----

#[test]
fn rich_app_a_window_drag_press_keeps_the_caret_and_its_keys() {
    // The toolbar strip above the surface takes the press (it drags the
    // window), so the surface never sees it: the caret stays, as in a
    // native editor, and typing still reaches it. A press the surface does
    // see outside its bounds ends editing (`rich_edit_press_outside_*`).
    let mut h = H::new("Some text.\n");
    let k = row_with(&h.app, "Some text");
    h.click_row(k, 2.0);
    assert!(
        h.origin.y >= 4.0,
        "the surface sits below the toolbar: {:?}",
        h.origin
    );
    let out = h.click(Point::new(SIZE.width * 0.5, h.origin.y - 2.0));
    assert!(
        out.iter().any(|m| matches!(m, Message::WindowDrag)),
        "{out:?}"
    );
    assert!(h.app.rich_editing());
    h.set_caret(k, 0);
    h.type_text("Q");
    assert!(ast_text(&h.app).starts_with("QSome text."));
}

#[test]
fn rich_app_find_field_keeps_its_keys() {
    let mut h = H::new("Some text.\n");
    let k = row_with(&h.app, "Some text");
    h.click_row(k, 2.0);
    h.apply(Message::ToggleSearch);
    assert!(h.app.search_open);
    assert!(!h.app.rich_editing(), "the find field has the keys");
    let before = h.md();
    h.type_text("q");
    assert_eq!(h.md(), before, "typing went to the field");
}

// ---- edits that rich.rs builds itself ----

#[test]
fn rich_app_backspace_on_a_selected_embed_deletes_it() {
    let mut h = H::new("before\n\n---\n\nafter\n");
    let _ = h.shot("09-embed-before");
    let before = row_with(&h.app, "before");
    h.click_row(before, 2.0);
    std::thread::sleep(std::time::Duration::from_millis(400));
    let rule = rd(&h.app).view.spec(1).unwrap().key;
    let r = h.row_rect(rule);
    h.click(Point::new(r.x + r.width * 0.5, r.y + r.height * 0.5));
    assert_eq!(
        rd(&h.app).view.target(),
        Some(crate::edit::Target::Block(rule))
    );
    h.key(named(key::Named::Backspace, key::Code::Backspace));
    h.app.rich_settle();
    assert_eq!(h.app.source, "before\n\nafter\n");
    assert_eq!(h.app.ast.len(), 2);
    assert_eq!(rd(&h.app).view.row_count(), 2);
    assert_eq!(h.caret(), Some(pos(before, 6)));
}

#[test]
fn rich_app_a_range_ending_on_an_embed_deletes_through_it() {
    let mut h = H::new("before\n\n---\n\nafter\n");
    let before = row_with(&h.app, "before");
    let rule = rd(&h.app).view.spec(1).unwrap().key;
    h.select(pos(before, 3), pos(rule, 0));
    h.apply(Message::Rich(Action::Edit(crate::edit::Edit::Backspace)));
    h.app.rich_settle();
    assert_eq!(h.app.source, "bef\n\nafter\n");
    assert_eq!(rd(&h.app).view.row_count(), 2);
}

#[test]
fn rich_app_enter_splits_and_undo_restores() {
    let mut h = H::new("alpha beta\n");
    let k = row_with(&h.app, "alpha");
    h.set_caret(k, 5);
    h.key(named(key::Named::Enter, key::Code::Enter));
    assert_eq!(rd(&h.app).view.row_count(), 2);
    assert_eq!(h.app.ast.len(), 2);
    h.app.rich_settle();
    // A leading space is escaped so it survives a parse (WP1 format).
    assert_eq!(h.app.source, "alpha\n\n&#32;beta\n");
    h.key(cmd("z", key::Code::KeyZ));
    h.app.rich_settle();
    assert_eq!(h.app.source, "alpha beta\n");
    assert_eq!(rd(&h.app).view.row_count(), 1);
    assert!(!h.app.dirty, "undo back to the saved text");
}

#[test]
fn rich_app_paste_splits_lines_into_paragraphs() {
    let mut h = H::new("start\n");
    let k = row_with(&h.app, "start");
    h.set_caret(k, 5);
    h.apply(Message::Rich(Action::Edit(crate::edit::Edit::Paste(
        " one\ntwo\r\nthree".into(),
    ))));
    h.app.rich_settle();
    assert_eq!(h.app.source, "start one\n\ntwo\n\nthree\n");
    assert_eq!(rd(&h.app).view.row_count(), 3);
    assert_eq!(h.app.ast.len(), 3);
}

// ---- WP3 review (wp3-review.md) ----

fn caret_at(h: &H, needle: &str, byte: usize) {
    let key = row_with(&h.app, needle);
    h.set_caret(key, byte);
}

#[test]
fn rich_app_review_1_zen_then_mindmap_keeps_the_zen_edits() {
    // Every way out of Zen syncs the document: here ⌘M, twice.
    let mut h = H::new("# T\n\nOne.\n\nTwo.\n\nThree.\n");
    h.apply(Message::ToggleViewMode);
    assert_eq!(h.app.view_mode, ViewMode::Raw);
    h.app.editor = Some(iced::widget::text_editor::Content::with_text(
        "# T\n\nOne!\n",
    ));
    h.apply(Message::ToggleMindmap);
    assert_eq!(h.app.view_mode, ViewMode::Mindmap);
    h.apply(Message::ToggleMindmap);
    assert_eq!(h.app.view_mode, ViewMode::Rendered);
    let _ = h.shot("10-zen-mindmap-back");
    assert_eq!(h.md(), "# T\n\nOne!\n");
    assert_eq!(h.app.ast.len(), 2);
    assert_eq!(rd(&h.app).view.row_count(), 2);
    caret_at(&h, "One!", 4);
    h.type_text("?");
    h.app.rich_settle();
    assert_eq!(h.app.source, "# T\n\nOne!?\n");
}

#[test]
fn rich_app_review_1_ipc_mindmap_from_zen_keeps_the_zen_edits() {
    let mut h = H::new("# T\n\nOne.\n\nTwo.\n");
    h.apply(Message::ToggleViewMode);
    h.app.editor = Some(iced::widget::text_editor::Content::with_text(
        "# T\n\nOnly.\n",
    ));
    h.apply(Message::Ipc(
        crate::ipc::Request {
            id: 1,
            cmd: crate::ipc::Cmd::Mode {
                mode: crate::ipc::Mode::Mindmap,
                focus: crate::ipc::FocusBehavior::Suppress,
            },
        },
        std::sync::Arc::new(std::sync::Mutex::new(None)),
    ));
    assert_eq!(h.app.view_mode, ViewMode::Mindmap);
    h.apply(Message::ToggleMindmap);
    assert_eq!(h.app.view_mode, ViewMode::Rendered);
    let _ = h.shot("11-zen-mindmap-zen-back");
    assert_eq!(h.md(), "# T\n\nOnly.\n");
    assert_eq!(h.app.ast.len(), 2);
}

#[test]
fn rich_app_review_2_modal_layers_take_the_caret() {
    // A context menu.
    let mut h = H::new("Some text.\n");
    let k = row_with(&h.app, "Some text");
    h.click_row(k, 2.0);
    assert!(h.app.rich_editing());
    h.apply(Message::ReaderContextMenu(ReaderHit::default()));
    assert!(h.app.context_menu.is_some());
    assert!(!h.app.rich_editing());
    assert_eq!(h.caret(), None, "no key reaches the surface");

    // The close confirmation (⌘Q with unsaved edits).
    let mut h = H::new("Some text.\n");
    caret_at(&h, "Some text", 0);
    h.type_text("A");
    assert!(h.app.dirty);
    h.apply(Message::QuitRequested);
    assert!(h.app.close_confirm.is_some());
    assert_eq!(h.caret(), None);
    let before = h.md();
    let ui = h.raw(
        Point::ORIGIN,
        vec![named(key::Named::Enter, key::Code::Enter)],
    );
    assert!(
        !ui.iter().any(|m| matches!(m, Message::Rich(_))),
        "Enter belongs to the dialog: {ui:?}"
    );
    assert_eq!(h.md(), before);
}

#[test]
fn rich_app_review_3_save_after_a_conflict_clears_the_bar() {
    let mut h = H::new("One.\n");
    let path = h.app.file.clone().unwrap();
    caret_at(&h, "One", 0);
    h.type_text("M");
    h.apply(Message::RichDiskLoaded(Ok((path, "Other.\n".to_string()))));
    assert!(rd(&h.app).disk.is_some());
    h.apply(Message::SaveFile);
    let saved = h.app.source.clone();
    h.apply(Message::FileSaved {
        result: Ok(()),
        saved_source: saved,
    });
    assert!(
        rd(&h.app).disk.is_none(),
        "the write replaced the disk text"
    );
    h.apply(Message::RichLoadDisk);
    assert_eq!(h.app.source, "MOne.\n");
}

#[test]
fn rich_app_review_4_external_change_in_zen_shows_the_toast() {
    let mut h = H::new("One.\n");
    let path = h.app.file.clone().unwrap();
    caret_at(&h, "One", 0);
    h.type_text("M");
    h.apply(Message::ToggleViewMode);
    assert!(h.app.dirty);
    let seq = h.app.toast_seq;
    h.apply(Message::FileChanged(path));
    assert_ne!(
        h.app.toast_seq, seq,
        "the Zen user is told, as with the flag off"
    );
}

#[test]
fn rich_app_review_5_a_stale_settle_timer_does_nothing() {
    let mut h = H::new("beta one\n\nbeta two\n");
    caret_at(&h, "one", 0);
    h.type_text("X");
    let generation = h.app.rich_generation();
    h.apply(Message::SaveFile); // settles now
    h.app.query = "beta".into();
    h.app.rebuild_matches();
    h.app.match_idx = 1;
    h.apply(Message::RichSettle(generation));
    assert_eq!(h.app.match_idx, 1, "the old timer must not settle again");
}

#[test]
fn rich_app_review_6_edit_during_a_watcher_read_offers_the_bar() {
    let mut h = H::new("One.\n");
    let path = h.app.file.clone().unwrap();
    h.apply(Message::FileChanged(path.clone()));
    let request = h
        .app
        .pending_watcher_reload
        .clone()
        .expect("a watcher read is pending");
    caret_at(&h, "One", 0);
    h.type_text("M");
    assert!(h.app.dirty);
    h.apply(Message::FileChangedLoaded {
        request,
        result: Ok((path, "Disk.\n".into())),
    });
    assert_eq!(rd(&h.app).disk.as_deref(), Some("Disk.\n"));
}

#[test]
fn rich_app_review_8_reference_links_resolve_after_an_edit() {
    // Enter in the paragraph re-derives its neighbour, the table, alone:
    // its `[x]` must still find the definition at the end of the file.
    let mut h = H::new("para\n\n| a |\n|---|\n| [x] |\n\n[x]: https://example.com\n");
    let table = |app: &App| {
        app.ast
            .iter()
            .find(|(_, b)| matches!(b, Block::Table { .. }))
            .map(|(_, b)| format!("{b:?}"))
            .expect("a table")
    };
    assert!(
        table(&h.app).contains("https://example.com"),
        "{}",
        table(&h.app)
    );
    caret_at(&h, "para", 4);
    h.key(named(key::Named::Enter, key::Code::Enter));
    assert_eq!(rd(&h.app).view.row_count(), 3);
    assert!(
        table(&h.app).contains("https://example.com"),
        "after an edit: {}",
        table(&h.app)
    );
}

// ---- WP3 recheck (wp3-recheck.md) ----

#[test]
fn rich_app_recheck_1_a_caret_ends_a_pending_fold_chord() {
    let mut h = H::new("# A\n\nSome text.\n");
    h.apply(Message::FoldChordStart);
    assert!(h.app.fold_chord_pending);
    let k = row_with(&h.app, "Some text");
    h.click_row(k, 2.0);
    assert!(h.app.rich_editing());
    assert!(
        !h.app.fold_chord_pending,
        "the digit is typing now, not a fold level"
    );
}

#[test]
fn rich_app_recheck_2_an_open_fence_does_not_take_the_definitions() {
    // Enter in the paragraph re-derives the unclosed fence after it.
    let mut h = H::new("para\n\n[x]: https://example.com\n\n```\nabc\n");
    let code = |app: &App| {
        app.ast
            .iter()
            .find_map(|(_, b)| match b {
                Block::CodeBlock { code, .. } => Some(code.clone()),
                _ => None,
            })
            .expect("a code block")
    };
    assert!(!code(&h.app).contains("[x]"), "{}", code(&h.app));
    caret_at(&h, "para", 4);
    h.key(named(key::Named::Enter, key::Code::Enter));
    assert!(
        !code(&h.app).contains("[x]"),
        "after an edit: {}",
        code(&h.app)
    );
}

#[test]
fn rich_app_recheck_3_a_read_from_before_a_save_is_dropped() {
    let mut h = H::new("One.\n");
    let path = h.app.file.clone().unwrap();
    caret_at(&h, "One", 0);
    h.type_text("M");
    // The watcher starts a read of the file another program wrote...
    let read = h.app.rich_external_change(&path).expect("a read");
    drop(read);
    let started = h.app.rich_disk_read();
    // ...then ⌘S writes ours before the read returns.
    h.apply(Message::SaveFile);
    let saved = h.app.source.clone();
    h.apply(Message::FileSaved {
        result: Ok(()),
        saved_source: saved,
    });
    h.apply(Message::RichDiskRead(
        started,
        Ok((path, "Other.\n".to_string())),
    ));
    assert!(
        rd(&h.app).disk.is_none(),
        "the read is older than the write"
    );
    assert_eq!(h.app.source, "MOne.\n", "and is not loaded either");
}

// ---- gate 4: soft breaks draw as line breaks ----

#[test]
fn rich_app_soft_break_row_has_two_lines_and_the_caret_follows_bytes() {
    let mut h = H::new("first line\nsecond line\n");
    let k = row_with(&h.app, "second");
    let r = h.row_rect(k);
    let _ = h.shot("12-soft-break");
    // Two lines high, as the reader draws it.
    let one = {
        let inner = rd(&h.app).view.0.borrow();
        let i = inner.find(k).unwrap();
        inner.rows[i].shaped.as_ref().unwrap().line_height
    };
    assert!(r.height >= one * 1.9, "height {} for line {one}", r.height);

    // A click on the second line puts the caret in "second".
    h.click(Point::new(r.x + 2.0, r.y + one * 1.5));
    let c = h.caret().expect("a caret");
    assert_eq!(c.byte, "first line ".len(), "{c:?}");

    // Typing there edits the second line; the break stays.
    h.type_text("X");
    h.app.rich_settle();
    assert_eq!(h.app.source, "first line\nXsecond line\n");

    // ← from the start of the second line: the end of the first.
    let _ = h.key(named(key::Named::ArrowLeft, key::Code::ArrowLeft));
    let _ = h.key(named(key::Named::ArrowLeft, key::Code::ArrowLeft));
    assert_eq!(h.caret().unwrap().byte, "first line".len());
    // ↓ goes to the second line of the same row.
    caret_at(&h, "second", 2);
    let _ = h.key(named(key::Named::ArrowDown, key::Code::ArrowDown));
    let c = h.caret().unwrap();
    assert_eq!(c.key, k);
    assert!(c.byte > "first line ".len(), "{c:?}");
}

// ---- gate 3: the settle updates only what changed ----

#[test]
fn rich_app_settle_counts_and_lines_match_a_full_rebuild() {
    let src =
        "# Title\n\nalpha beta\ngamma\n\n- one\n- two é\n\n```\ncode\n```\n\nlast words here\n";
    let mut h = H::new(src);
    let check = |app: &App, what: &str| {
        assert_eq!(
            app.source_words,
            app.source.split_whitespace().count(),
            "{what}: words"
        );
        assert_eq!(
            app.source_chars,
            app.source.chars().count(),
            "{what}: chars"
        );
        let table = crate::ipc::lines::build_byte_to_line(&app.source);
        let (_, offsets) = crate::parser::parse(&app.source);
        let full: Vec<u32> = offsets
            .iter()
            .map(|&o| table.line_for_byte(o as usize))
            .collect();
        assert_eq!(app.block_lines, full, "{what}: block lines");
    };
    // Join two words, split one, add a line, type CJK, delete across marks.
    caret_at(&h, "alpha", 5);
    h.key(named(key::Named::Delete, key::Code::Delete));
    h.app.rich_settle();
    check(&h.app, "join");
    caret_at(&h, "alphabeta", 2);
    h.type_text(" ");
    h.app.rich_settle();
    check(&h.app, "split");
    caret_at(&h, "two", 3);
    h.key(named(key::Named::Enter, key::Code::Enter));
    h.type_text("新的字");
    h.app.rich_settle();
    check(&h.app, "new item");
    caret_at(&h, "Title", 0);
    h.key(named(key::Named::Enter, key::Code::Enter));
    h.app.rich_settle();
    check(&h.app, "split heading");
    caret_at(&h, "last words", 15);
    for _ in 0..6 {
        h.key(named(key::Named::Backspace, key::Code::Backspace));
    }
    h.app.rich_settle();
    check(&h.app, "backspace");
}

#[test]
fn rich_app_reader_window_catches_up_when_the_surface_hides() {
    let mut h = H::new("One.\n\nTwo.\n");
    caret_at(&h, "One", 4);
    h.key(named(key::Named::Enter, key::Code::Enter));
    h.type_text("Mid.");
    h.app.rich_settle();
    assert!(
        h.app.rich.virt_stale,
        "the surface is shown: no rebuild yet"
    );
    h.apply(Message::ToggleViewMode);
    assert!(!h.app.rich.virt_stale);
    assert_eq!(h.app.virt_window.display.len(), h.app.ast.len());
}

// ---- M1 trial: the sidebar key (decisions 2026-11-13) ----

/// ⌘ and the key at the Backslash place, giving `c` (`\`, or what another
/// layout gives there, as `、` in Zhuyin).
fn cmd_backslash(c: &str) -> Event {
    cmd(c, key::Code::Backslash)
}

/// The shortcut the menu bar shows for Toggle Sidebar.
fn sidebar_menu_shortcut(app: &App) -> Option<crate::native_menu::Shortcut> {
    use crate::native_menu::Entry;
    fn walk(entries: &[Entry]) -> Option<Option<crate::native_menu::Shortcut>> {
        entries.iter().find_map(|entry| match entry {
            Entry::Item {
                title, shortcut, ..
            } if title == "Toggle Sidebar" => Some(*shortcut),
            Entry::Submenu(menu) => walk(&menu.entries),
            _ => None,
        })
    }
    app.menu_bar()
        .iter()
        .find_map(|menu| walk(&menu.entries))
        .expect("a Toggle Sidebar item")
}

#[test]
fn rich_app_m1keys_cmd_backslash_toggles_the_sidebar_while_editing() {
    let mut h = H::new("# Title\n\nSome text.\n");
    let k = row_with(&h.app, "Some text");
    h.click_row(k, 2.0);
    let caret = h.caret().expect("a caret");
    let open = h.app.sidebar_open;
    for c in ["\\", "、"] {
        let before = h.app.sidebar_open;
        h.key(cmd_backslash(c));
        assert_ne!(h.app.sidebar_open, before, "⌘{c} toggles the sidebar");
        assert!(h.app.rich_editing(), "⌘{c}: still editing");
        assert_eq!(h.caret(), Some(caret), "⌘{c}: caret kept");
    }
    assert_eq!(h.app.sidebar_open, open);
    assert_eq!(ast_text(&h.app), "Title\n\nSome text.", "nothing typed");
    assert_eq!(
        sidebar_menu_shortcut(&h.app),
        Some(crate::native_menu::Shortcut::cmd('\\')),
        "the menu shows ⌘\\ with the flag on"
    );
    assert!(
        matches!(
            h.app
                .menu_message(super::menu_bar::MenuCommand::ToggleSidebar),
            Some(Message::ToggleSidebar)
        ),
        "the menu item works while editing"
    );
}

#[test]
fn rich_app_m1keys_cmd_b_is_bold_while_editing() {
    let mut h = H::new("# Title\n\nSome text.\n");
    let k = row_with(&h.app, "Some text");
    h.click_row(k, 2.0);
    h.select(pos(k, 0), pos(k, 4));
    let open = h.app.sidebar_open;
    let msgs = h.key(cmd("b", key::Code::KeyB));
    assert!(
        !msgs.iter().any(|m| matches!(m, Message::ToggleSidebar)),
        "{msgs:?}"
    );
    assert_eq!(h.app.sidebar_open, open);
    assert!(
        msgs.iter().any(|m| matches!(
            m,
            Message::Rich(Action::Edit(crate::edit::Edit::ToggleMark(
                crate::edit::Mark::Bold
            )))
        )),
        "⌘B is bold: {msgs:?}"
    );
}

#[test]
fn rich_app_m1keys_cmd_b_toggles_the_sidebar_while_reading() {
    let mut h = H::new("# Title\n\nSome text.\n");
    assert!(h.app.rich_reading());
    let open = h.app.sidebar_open;
    h.key(cmd("b", key::Code::KeyB));
    assert_ne!(h.app.sidebar_open, open, "⌘B toggles the sidebar");
    h.key(cmd_backslash("\\"));
    assert_eq!(h.app.sidebar_open, open, "⌘\\ too");
}

#[test]
fn rich_app_m1keys_flag_off_keeps_cmd_b_and_adds_cmd_backslash() {
    let mut app = App::default();
    assert!(!app.rich.enabled);
    let _ = app.update(Message::FileLoaded(Ok((
        PathBuf::from("/tmp/rich-off.md"),
        "# A\n\nText.\n".to_string(),
    ))));
    let open = app.sidebar_open;
    let key = |app: &App, ev: Event| key_message(app.key_context(), ev, false);
    let m = key(&app, cmd("b", key::Code::KeyB));
    assert!(matches!(m, Message::ToggleSidebar), "⌘B: {m:?}");
    for c in ["\\", "、"] {
        let m = key(&app, cmd_backslash(c));
        assert!(matches!(m, Message::ToggleSidebar), "⌘{c}: {m:?}");
    }
    let _ = app.update(key(&app, cmd_backslash("\\")));
    assert_ne!(app.sidebar_open, open);
    // Zen: ⌘B and ⌘\ both still toggle the sidebar.
    let _ = app.update(Message::ToggleViewMode);
    assert!(app.editor.is_some());
    assert!(matches!(
        key(&app, cmd("b", key::Code::KeyB)),
        Message::ToggleSidebar
    ));
    assert!(matches!(
        key(&app, cmd_backslash("\\")),
        Message::ToggleSidebar
    ));
    assert_eq!(
        sidebar_menu_shortcut(&app),
        Some(crate::native_menu::Shortcut::cmd('b')),
        "the menu keeps ⌘B with the flag off"
    );
}

// ---- M1 trial: gaps beside inline code (2026-11-13) ----

/// Row-local geometry of the code in row `key`: the box, the lead and the
/// trail gap glyph (x, width), and the row's font size.
struct CodeGeom {
    chip: Rectangle,
    lead: (f32, f32),
    trail: (f32, f32),
    em: f32,
}

fn code_geom(h: &H, key: u64) -> CodeGeom {
    use crate::edit::text_layout::Deco;
    let inner = rd(&h.app).view.0.borrow();
    let i = inner.find(key).expect("row");
    let shaped = inner.rows[i].shaped.as_ref().expect("shaped");
    let chips: Vec<Rectangle> = shaped
        .decos
        .iter()
        .filter_map(|d| match d {
            Deco::Chip(r) => Some(*r),
            _ => None,
        })
        .collect();
    assert_eq!(chips.len(), 1, "one box: {chips:?}");
    let gap = |lead: bool| {
        let pad = shaped
            .pads
            .iter()
            .find(|p| p.lead == lead)
            .expect("a gap on each side");
        let (_, x, w, _) = shaped.pad_glyph(pad).expect("its glyph");
        (x, w)
    };
    CodeGeom {
        chip: chips[0],
        lead: gap(true),
        trail: gap(false),
        em: inner.style.typ.body_size,
    }
}

/// The caret's x in row `key`'s content coordinates.
fn caret_x(h: &H, key: u64) -> f32 {
    let c = rd(&h.app).view.caret_rect().expect("a caret");
    let inner = rd(&h.app).view.0.borrow();
    c.x - inner.row_x(inner.find(key).expect("row"))
}

/// "ab `cd` ef": the code is bytes 3..5 of the row.
const CODE_ROW: &str = "ab `cd` ef\n";

#[test]
fn rich_app_m1pad_code_has_a_gap_on_each_side() {
    let mut h = H::new(CODE_ROW);
    let k = row_with(&h.app, "ab cd ef");
    let _ = h.shot("m1pad-01-reading");
    let g = code_geom(&h, k);
    for (name, (_, w)) in [("lead", g.lead), ("trail", g.trail)] {
        assert!(
            (w - 0.4 * g.em).abs() < 0.06 * g.em,
            "{name} gap {w} px, want 0.4 em of {}",
            g.em
        );
    }
    // The box reaches 0.2 em into each gap; the rest is outside it.
    let inner = 0.2 * g.em;
    assert!(
        (g.chip.x - (g.lead.0 + g.lead.1 - inner)).abs() < 0.5,
        "{:?}",
        g.chip
    );
    let right = g.chip.x + g.chip.width;
    assert!((right - (g.trail.0 + inner)).abs() < 0.5, "{:?}", g.chip);
    assert!(g.lead.0 + g.lead.1 - inner - g.lead.0 > 0.15 * g.em);
}

#[test]
fn rich_app_m1pad_caret_at_the_code_end_is_outside_the_box() {
    let mut h = H::new(CODE_ROW);
    let k = row_with(&h.app, "ab cd ef");
    caret_at(&h, "ab cd ef", 5);
    let g = code_geom(&h, k);
    let right = g.chip.x + g.chip.width;
    let out = caret_x(&h, k);
    assert!(!rd(&h.app).view.caret_inside());
    assert!(
        out >= right && out + 1.5 <= g.trail.0 + g.trail.1 + 0.01,
        "outside: caret {out}, box ends {right}, gap ends {}",
        g.trail.0 + g.trail.1
    );
    let _ = h.shot("m1pad-02-end-outside");
    rd(&h.app).view.set_caret_inside(true);
    let inside = caret_x(&h, k);
    assert!(
        inside >= g.trail.0 - 0.01 && inside + 1.5 <= right,
        "inside: caret {inside}, code ends {}, box ends {right}",
        g.trail.0
    );
    let _ = h.shot("m1pad-03-end-inside");
    // The start, the other way round.
    caret_at(&h, "ab cd ef", 3);
    let out = caret_x(&h, k);
    assert!(
        out + 1.5 <= g.chip.x && out >= g.lead.0 - 0.01,
        "start outside: {out}"
    );
    rd(&h.app).view.set_caret_inside(true);
    let inside = caret_x(&h, k);
    assert!(
        inside >= g.chip.x && inside + 1.5 <= g.lead.0 + g.lead.1 + 0.01,
        "start inside: {inside}"
    );
}

#[test]
fn rich_app_m1pad_a_click_lands_on_the_side_it_hits() {
    let mut h = H::new(CODE_ROW);
    let k = row_with(&h.app, "ab cd ef");
    let g = code_geom(&h, k);
    let em = g.em;
    let right = g.chip.x + g.chip.width;
    let gap_end = g.trail.0 + g.trail.1;
    let cases = [
        // The trail gap outside the box: after the code, outside.
        ("trail gap", (right + gap_end) / 2.0, 5, false),
        // The right half of the last code glyph: inside.
        ("last glyph", g.trail.0 - 0.15 * em, 5, true),
        // The box's own padding: inside.
        ("box padding", g.trail.0 + 0.1 * em, 5, true),
        // The lead gap outside the box: before the code, outside.
        ("lead gap", g.lead.0 + 0.05 * em, 3, false),
        // The left half of the first code glyph: inside.
        ("first glyph", g.lead.0 + g.lead.1 + 0.15 * em, 3, true),
    ];
    for (name, x, byte, inside) in cases {
        std::thread::sleep(std::time::Duration::from_millis(400));
        h.click_row(k, x);
        let caret = h.caret().expect("a caret");
        assert_eq!((caret.key, caret.byte), (k, byte), "{name} at x {x}");
        assert_eq!(rd(&h.app).view.caret_inside(), inside, "{name} at x {x}");
    }
}

/// The caret's byte in row `key` and whether it is inside the code, in
/// the view and in the document (they must agree).
fn code_caret(h: &H, key: u64) -> (usize, bool) {
    let caret = h.caret().expect("a caret");
    assert_eq!(caret.key, key);
    let inside = rd(&h.app).view.caret_inside();
    assert_eq!(
        inside,
        rd(&h.app).doc.caret_in_code(),
        "view and document agree at byte {}",
        caret.byte
    );
    (caret.byte, inside)
}

#[test]
fn rich_app_m1pad_arrows_switch_sides_at_a_code_edge_before_moving() {
    let mut h = H::new(CODE_ROW);
    let k = row_with(&h.app, "ab cd ef");
    let g = code_geom(&h, k);
    // The right half of `d`: the end of the code, inside.
    h.click_row(k, g.trail.0 - 0.15 * g.em);
    assert_eq!(code_caret(&h, k), (5, true));
    let right = || named(key::Named::ArrowRight, key::Code::ArrowRight);
    let left = || named(key::Named::ArrowLeft, key::Code::ArrowLeft);
    let steps = [
        ("→ goes outside", right(), (5, false)),
        ("→ moves past the space", right(), (6, false)),
        ("← back to the end, outside", left(), (5, false)),
        ("← goes inside", left(), (5, true)),
        ("← moves into the code", left(), (4, false)),
        ("← to the start, inside", left(), (3, true)),
        ("← goes outside", left(), (3, false)),
        ("→ goes inside", right(), (3, true)),
    ];
    for (name, ev, want) in steps {
        h.key(ev);
        let got = code_caret(&h, k);
        // Inside the code (not at an edge) the side does not matter.
        if want.0 == 4 {
            assert_eq!(got.0, 4, "{name}");
        } else {
            assert_eq!(got, want, "{name}");
        }
    }
    let _ = h.shot("m1pad-04-start-inside");
}

#[test]
fn rich_app_m1pad_typing_follows_the_side() {
    // Outside at the end: plain text.
    let mut h = H::new(CODE_ROW);
    let k = row_with(&h.app, "ab cd ef");
    let g = code_geom(&h, k);
    let right = g.chip.x + g.chip.width;
    h.click_row(k, (right + g.trail.0 + g.trail.1) / 2.0);
    assert_eq!(code_caret(&h, k), (5, false));
    h.type_text("X");
    h.app.rich_settle_now();
    assert_eq!(h.app.source, "ab `cd`X ef\n");
    // Inside at the end: code.
    let mut h = H::new(CODE_ROW);
    std::thread::sleep(std::time::Duration::from_millis(400));
    h.click_row(k, g.trail.0 + 0.1 * g.em);
    assert_eq!(code_caret(&h, k), (5, true));
    h.type_text("X");
    h.app.rich_settle_now();
    assert_eq!(h.app.source, "ab `cdX` ef\n");
}

/// A screenshot of `app` at [`SIZE`].
fn shot_of(app: &App, name: &str) -> Vec<u8> {
    use iced::advanced::renderer::Headless;
    let mut renderer = renderer();
    let mut ui = UserInterface::build(app.view(), SIZE, Cache::default(), &mut renderer);
    ui.draw(
        &mut renderer,
        &iced::Theme::Light,
        &iced::advanced::renderer::Style {
            text_color: app.palette.fg,
        },
        mouse::Cursor::Unavailable,
    );
    let px = renderer.screenshot(
        Size::new(SIZE.width as u32, SIZE.height as u32),
        1.0,
        app.palette.bg,
    );
    save(name, &px);
    px
}

/// In a shot of one line with one code span: the space between the box
/// and the ink before it, and between the box and the ink after it, in px.
fn box_gaps(app: &App, px: &[u8]) -> (f32, f32) {
    let w = SIZE.width as usize;
    let bg = app.palette.bg.into_rgba8();
    let chip = {
        let c = app.palette.chip();
        let blend = |b: u8, f: f32| (b as f32 * (1.0 - c.a) + f * 255.0 * c.a).round() as i32;
        [blend(bg[0], c.r), blend(bg[1], c.g), blend(bg[2], c.b)]
    };
    let at = |x: usize, y: usize| &px[(y * w + x) * 4..(y * w + x) * 4 + 3];
    let is_chip = |x: usize, y: usize| {
        let p = at(x, y);
        (0..3).all(|c| (p[c] as i32 - chip[c]).abs() <= 3)
            && (0..3).any(|c| (p[c] as i32 - bg[c] as i32).abs() >= 4)
    };
    let is_ink = |x: usize, y: usize| {
        let p = at(x, y);
        (0..3).any(|c| (p[c] as i32 - bg[c] as i32).abs() > 64)
    };
    // The box: runs of at least 3 box-coloured pixels, below the toolbar.
    let (mut left, mut right, mut rows) = (usize::MAX, 0, Vec::new());
    for y in 40..SIZE.height as usize - 40 {
        let mut run = 0;
        let mut hit = false;
        for x in 200..w - 24 {
            if is_chip(x, y) {
                run += 1;
                if run >= 3 {
                    left = left.min(x + 1 - run);
                    right = right.max(x);
                    hit = true;
                }
            } else {
                run = 0;
            }
        }
        if hit {
            rows.push(y);
        }
    }
    assert!(!rows.is_empty(), "no code box in the shot");
    let ink_before = rows
        .iter()
        .flat_map(|&y| (200..left).filter(move |&x| is_ink(x, y)))
        .max()
        .expect("ink before the box");
    let ink_after = rows
        .iter()
        .flat_map(|&y| (right + 1..w - 24).filter(move |&x| is_ink(x, y)))
        .min()
        .expect("ink after the box");
    (
        (left - ink_before - 1) as f32,
        (ink_after - right - 1) as f32,
    )
}

#[test]
fn rich_app_m1pad_reader_code_has_gaps_with_the_flag_off_and_on() {
    // No spaces: any room between the box and the letters is the gap.
    let src = "ab`cd`ef\n";
    let mut off = App::default();
    assert!(!off.rich.enabled);
    let _ = off.update(Message::FileLoaded(Ok((
        PathBuf::from("/tmp/rich-off.md"),
        src.to_string(),
    ))));
    let on = App::rich_for_test(src);
    assert!(on.rich_shown());
    for (name, app) in [("off", &off), ("on", &on)] {
        let px = shot_of(app, &format!("m1pad-05-reader-{name}"));
        let em = app.typography.body_size;
        let (before, after) = box_gaps(app, &px);
        assert!(
            before >= 0.15 * em && after >= 0.15 * em,
            "flag {name}: {before} px before the box, {after} px after it (em {em})"
        );
    }
}

// ---- M2 WP6: text structure in the app ----------------------------------

fn spec_of(app: &App, needle: &str) -> crate::edit::RowSpec {
    let view = &rd(app).view;
    let k = row_with(app, needle);
    view.spec(view.index_of(k).unwrap()).unwrap()
}

fn shift_named(n: key::Named, code: key::Code) -> Event {
    press(Key::Named(n), code, Modifiers::SHIFT, None)
}

fn cmd_shift(c: &str, code: key::Code) -> Event {
    press(
        Key::Character(c.into()),
        code,
        Modifiers::COMMAND | Modifiers::SHIFT,
        None,
    )
}

/// Selects bytes `a..b` of the row with `needle`, as a drag would.
fn select_in(h: &mut H, needle: &str, a: usize, b: usize) {
    let k = row_with(&h.app, needle);
    h.click_row(k, 2.0);
    h.select(pos(k, a), pos(k, b));
}

#[test]
fn rich_text_structure_app_rows_show_numbers_tasks_quotes_and_nesting() {
    use crate::edit::{Level, Marker};
    let h =
        H::new("3. three\n4. four\n\n- [ ] todo\n- [x] done\n\n- outer\n  - inner\n\n> - quoted\n");
    let item = |m| Level::Item { marker: Some(m) };
    assert_eq!(
        spec_of(&h.app, "three").levels,
        vec![item(Marker::Number(3))]
    );
    assert_eq!(
        spec_of(&h.app, "four").levels,
        vec![item(Marker::Number(4))]
    );
    assert_eq!(
        spec_of(&h.app, "todo").levels,
        vec![item(Marker::Task(false))]
    );
    assert_eq!(
        spec_of(&h.app, "done").levels,
        vec![item(Marker::Task(true))]
    );
    assert_eq!(
        spec_of(&h.app, "inner").levels,
        vec![Level::Item { marker: None }, item(Marker::Bullet)]
    );
    assert_eq!(
        spec_of(&h.app, "quoted").levels,
        vec![Level::Quote, item(Marker::Bullet)]
    );
}

#[test]
fn rich_text_structure_app_task_box_click_toggles_in_the_reading_state() {
    let src = "- [ ] todo\n";
    let mut h = H::new(src);
    let k = row_with(&h.app, "todo");
    let r = h.row_rect(k);
    h.click(Point::new(
        r.x - crate::edit::text_layout::ITEM_INDENT + 7.0,
        r.y + 10.0,
    ));
    assert_eq!(h.md(), "- [x] todo\n");
    assert!(!h.app.rich_editing(), "a box click places no caret");
    assert!(h.app.dirty);
    // It is one edit: one ⌘Z (with a caret) restores the box.
    h.click_row(k, 20.0);
    h.key(cmd("z", key::Code::KeyZ));
    assert_eq!(h.md(), src);
}

#[test]
fn rich_text_structure_app_tab_and_shift_tab_change_the_depth() {
    let mut h = H::new("- a\n- b\n");
    let k = row_with(&h.app, "b");
    h.click_row(k, 2.0);
    h.key(named(key::Named::Tab, key::Code::Tab));
    assert_eq!(spec_of(&h.app, "b").levels.len(), 2, "{}", h.md());
    assert_ne!(h.md(), "- a\n- b\n");
    h.key(shift_named(key::Named::Tab, key::Code::Tab));
    assert_eq!(spec_of(&h.app, "b").levels.len(), 1);
    assert!(h.app.rich_editing(), "Tab keeps the caret");
}

#[test]
fn rich_text_structure_app_shift_enter_breaks_the_line() {
    let mut h = H::new("ab\n");
    let k = row_with(&h.app, "ab");
    h.click_row(k, 2.0);
    h.set_caret(k, 1);
    h.key(shift_named(key::Named::Enter, key::Code::Enter));
    assert_eq!(spec_of(&h.app, "a").text_str(), "a\nb");
    assert_eq!(rd(&h.app).view.row_count(), 1, "one paragraph");
    let md = h.md();
    let (blocks, _) = crate::parser::parse(&md);
    assert_eq!(blocks.len(), 1, "{md:?}");
}

#[test]
fn rich_text_structure_app_cmd_shift_x_strikes_the_selection() {
    let mut h = H::new("see docs here\n");
    select_in(&mut h, "docs", 4, 8);
    h.key(cmd_shift("x", key::Code::KeyX));
    assert_eq!(h.md(), "see ~~docs~~ here\n");
}

#[test]
fn rich_text_structure_app_cmd_k_sets_changes_and_removes_a_link() {
    let mut h = H::new("see docs here\n");
    select_in(&mut h, "docs", 4, 8);
    h.key(cmd("k", key::Code::KeyK));
    assert_eq!(h.app.rich_link_field(), Some(""), "the field opens empty");
    assert!(!h.app.rich_editing(), "the field has the keys");
    // Typing goes to the field, not the document.
    h.type_text("q");
    assert_eq!(h.md(), "see docs here\n");
    h.apply(Message::RichLinkInput("https://x.dev".into()));
    h.apply(Message::RichLinkSubmit);
    assert_eq!(h.app.rich_link_field(), None);
    assert_eq!(h.md(), "see [docs](https://x.dev) here\n");
    assert!(h.app.rich_editing(), "the caret comes back");
    // ⌘K on the link shows its URL; Esc cancels.
    let k = row_with(&h.app, "docs");
    h.set_caret(k, 6);
    h.key(cmd("k", key::Code::KeyK));
    assert_eq!(h.app.rich_link_field(), Some("https://x.dev"));
    h.key(named(key::Named::Escape, key::Code::Escape));
    assert_eq!(h.app.rich_link_field(), None);
    assert_eq!(h.md(), "see [docs](https://x.dev) here\n");
    assert!(h.app.rich_editing(), "Esc returns to the text");
    // An empty URL removes the link.
    h.set_caret(k, 6);
    h.key(cmd("k", key::Code::KeyK));
    h.apply(Message::RichLinkInput(String::new()));
    h.apply(Message::RichLinkSubmit);
    assert_eq!(h.md(), "see docs here\n");
}

#[test]
fn rich_text_structure_app_cmd_k_at_a_caret_inserts_a_link() {
    let mut h = H::new("see it\n");
    let k = row_with(&h.app, "see");
    h.click_row(k, 2.0);
    h.set_caret(k, 4);
    h.key(cmd("k", key::Code::KeyK));
    h.apply(Message::RichLinkInput("https://x.dev".into()));
    h.apply(Message::RichLinkSubmit);
    assert_eq!(h.md(), "see [https://x.dev](https://x.dev)it\n");
    // One transaction: one undo removes the text and the link.
    h.key(cmd("z", key::Code::KeyZ));
    assert_eq!(h.md(), "see it\n");
}

#[test]
fn rich_text_structure_app_link_click_while_editing_places_the_caret() {
    let mut h = H::new("see [the docs](https://example.com/docs) here\n");
    let k = row_with(&h.app, "the docs");
    h.click_row(k, 2.0);
    assert!(h.app.rich_editing());
    let out = h.click_row(k, 50.0);
    assert!(
        !out.iter().any(|m| matches!(m, Message::OpenLink(_))),
        "{out:?}"
    );
    assert!(h.app.rich_editing());
}

#[test]
fn rich_text_structure_app_embed_in_a_list_item_is_indented() {
    let mut h = H::new("- item\n\n  ```\n  code\n  ```\n\ntop\n");
    let _ = h.shot("m2-embed-in-item");
    let item = h.row_rect(row_with(&h.app, "item"));
    let code_key = row_with(&h.app, "code");
    let code = h.row_rect(code_key);
    let top = h.row_rect(row_with(&h.app, "top"));
    // The code block's box lines up with the item's text (lead-approved
    // change: code blocks are text rows with the reader's box, 2026-11-23).
    let code_box = rd(&h.app)
        .view
        .code_box_on_screen(code_key)
        .expect("code box");
    let box_x = code_box.x + h.origin.x;
    assert!((box_x - item.x).abs() < 0.5, "{code_box:?} vs {item:?}");
    // The code text sits inside the box by the box padding.
    assert!(
        (code.x - (box_x + crate::edit::text_layout::CODE_PAD_X)).abs() < 0.5,
        "{code:?} vs {code_box:?}"
    );
    assert!(
        code.x - top.x > crate::edit::text_layout::ITEM_INDENT - 0.5,
        "{code:?} vs {top:?}"
    );
}

#[test]
fn rich_text_structure_app_screenshots() {
    let src = "- one\n- two\n  - nested a\n    - deeper\n\n1. first\n2. second\n\n\
               - [ ] open task\n- [x] done task\n\n> A quote.\n>\n> - quoted item\n\n\
               Some ~~struck~~ text and a hard\\\nbreak here.\n\nsee docs here\n";
    let mut h = H::new(src);
    let _ = h.shot("m2-01-structures");
    // The ⌘K field over the selected word.
    select_in(&mut h, "see docs", 4, 8);
    h.key(cmd("k", key::Code::KeyK));
    assert!(h.app.rich_link_field().is_some());
    h.apply(Message::RichLinkInput("https://example.com".into()));
    let _ = h.shot("m2-02-link-field");
}

#[test]
fn rich_text_structure_app_numbers_follow_an_inserted_item() {
    use crate::edit::{Level, Marker};
    let mut h = H::new("1. a\n2. b\n3. c\n");
    let k = row_with(&h.app, "a");
    h.click_row(k, 2.0);
    h.set_caret(k, 1);
    h.key(named(key::Named::Enter, key::Code::Enter));
    h.type_text("x");
    let label = |needle: &str| spec_of(&h.app, needle).levels;
    let n = |v| {
        vec![Level::Item {
            marker: Some(Marker::Number(v)),
        }]
    };
    assert_eq!(label("x"), n(2), "{}", h.md());
    assert_eq!(label("b"), n(3));
    assert_eq!(label("c"), n(4));
}

#[test]
fn rich_text_structure_app_pressing_surface_or_edit_closes_link_field() {
    let mut h = H::new("see docs here\n");
    let k = row_with(&h.app, "see docs");
    select_in(&mut h, "see docs", 4, 8);
    h.key(cmd("k", key::Code::KeyK));
    assert!(h.app.rich_link_field().is_some());
    h.apply(Message::RichLinkInput("https://stale.example".into()));

    // Pressing the surface cancels the open ⌘K field so subsequent typing and
    // stale link messages cannot restore or link the old target range.
    h.click_row(k, 2.0);
    assert!(
        h.app.rich_link_field().is_none(),
        "clicking the surface must close the open link field"
    );
    h.type_text("prefix ");
    h.apply(Message::RichLinkSubmit);
    assert_eq!(h.md(), "prefix see docs here\n");

    // Any Edit arriving while the field is open also cancels it first.
    select_in(&mut h, "see docs", 4, 8);
    h.key(cmd("k", key::Code::KeyK));
    assert!(h.app.rich_link_field().is_some());
    h.apply(Message::Rich(crate::edit::Action::Edit(
        crate::edit::Edit::Insert("text".into()),
    )));
    assert!(
        h.app.rich_link_field().is_none(),
        "Action::Edit must close the open link field"
    );
}

#[test]
fn rich_text_structure_app_embed_after_image_paragraph_in_item() {
    let md = "- see ![alt](a.png)\n\n  ```rust\n  let x = 1;\n  ```\n";
    let h = H::new(md);
    let k = row_with(&h.app, "let x = 1;");
    let blocks = h.app.rich_embed_blocks(k).expect("code block embed");
    assert!(
        matches!(blocks, [(_, crate::ast::Block::CodeBlock { .. })]),
        "expected CodeBlock embed, got {blocks:?}"
    );
}

#[test]
fn rich_text_structure_app_search_current_highlight_in_nested_embed() {
    let mut h = H::new("- item hit\n\n  ```\n  code hit\n  ```\n");
    let code_k = row_with(&h.app, "code hit");
    let code_rect = h.row_rect(code_k);
    h.app.query = "hit".into();
    h.app.rebuild_matches();

    let count_current_pixels = |rgba: &[u8]| -> usize {
        let w = SIZE.width as usize;
        let x0 = (code_rect.x.max(0.0) as usize).min(w);
        let x1 = ((code_rect.x + code_rect.width).ceil() as usize).min(w);
        let y0 = (code_rect.y.max(0.0) as usize).min(SIZE.height as usize);
        let y1 = ((code_rect.y + code_rect.height).ceil() as usize).min(SIZE.height as usize);
        let mut n = 0;
        for y in y0..y1 {
            for x in x0..x1 {
                let p = (y * w + x) * 4;
                if rgba[p] > 180 && rgba[p].saturating_sub(rgba[p + 2]) > 100 {
                    n += 1;
                }
            }
        }
        n
    };

    // Match 0 is on the outer text row ("item hit"), NOT the nested code block.
    h.app.match_idx = 0;
    h.apply(Message::Noop);
    let shot0 = h.pixels();
    assert_eq!(
        count_current_pixels(&shot0),
        0,
        "code embed must not take current-hit highlight when match 0 is in item text"
    );

    // Match 1 is inside the nested code block ("code hit").
    h.app.match_idx = 1;
    h.apply(Message::Noop);
    let shot1 = h.pixels();
    assert!(
        count_current_pixels(&shot1) > 10,
        "code embed must show current-hit highlight when match 1 is inside it"
    );
}

#[test]
fn rich_text_structure_app_outputs_drains_after_many_widget_operations() {
    let mut tasks: Vec<Task<Message>> = (0..12)
        .map(|_| iced::widget::operation::focus(iced::widget::Id::unique()))
        .collect();
    tasks.push(Task::done(Message::OpenLink("https://example.com".into())));
    let out = outputs(Task::batch(tasks));
    assert!(
        out.iter()
            .any(|m| matches!(m, Message::OpenLink(u) if u == "https://example.com")),
        "outputs() dropped Output after >8 widget operations: {out:?}"
    );
}

#[test]
fn rich_text_structure_app_mode_switch_closes_link_field_and_restores_keys() {
    let mut h = H::new("see docs here\n");
    select_in(&mut h, "docs", 4, 8);
    h.key(cmd("k", key::Code::KeyK));
    assert_eq!(h.app.rich_link_field(), Some(""));
    assert!(h.app.key_context().rich_link_open);

    // Even before rich_sync runs, hiding the surface drops rich_link_open.
    h.app.view_mode = ViewMode::Mindmap;
    assert!(!h.app.rich_shown());
    assert!(
        !h.app.key_context().rich_link_open,
        "rich_link_open must stay false when the rich surface is not shown"
    );
    h.app.view_mode = ViewMode::Rendered;
    assert!(h.app.rich_shown());

    // Mouse-clicking mode switch into Zen Edit closes the link field and keeps keys working.
    h.apply(Message::ToggleViewMode);
    assert_eq!(h.app.view_mode, ViewMode::Raw);
    assert!(!h.app.rich_shown());
    assert!(!h.app.key_context().rich_link_open);
    let key_e = key_message(h.app.key_context(), cmd("e", key::Code::KeyE), false);
    assert!(
        matches!(key_e, Message::ToggleViewMode),
        "⌘E in Raw mode must not turn into Noop: {key_e:?}"
    );
    h.apply(Message::ToggleViewMode);
    assert!(h.app.rich_shown());
    assert_eq!(
        h.app.rich_link_field(),
        None,
        "leaving WYSIWYG view must close the open link field"
    );

    // Same for switching to Mindmap while the link field is open.
    select_in(&mut h, "docs", 4, 8);
    h.key(cmd("k", key::Code::KeyK));
    assert_eq!(h.app.rich_link_field(), Some(""));
    h.apply(Message::ToggleMindmap);
    assert_eq!(h.app.view_mode, ViewMode::Mindmap);
    assert!(!h.app.key_context().rich_link_open);
    let key_m = key_message(h.app.key_context(), cmd("m", key::Code::KeyM), false);
    assert!(
        matches!(key_m, Message::ToggleMindmap),
        "⌘M in Mindmap mode must not turn into Noop: {key_m:?}"
    );
    h.apply(Message::ToggleMindmap);
    assert!(h.app.rich_shown());
    assert_eq!(h.app.rich_link_field(), None);
}

#[test]
fn rich_block_ops_app_fold_chevron_and_arrow_auto_unfold() {
    let mut h = H::new("# Alpha\n\nHidden line\n\n# Beta\n\nVisible after\n");
    let k_alpha = row_with(&h.app, "Alpha");
    let k_hidden = row_with(&h.app, "Hidden line");
    let k_beta = row_with(&h.app, "Beta");
    let visible_keys = |app: &App| rd(app).view.keys();
    assert!(visible_keys(&h.app).contains(&k_hidden));

    // Clicking Alpha's fold chevron in reading state folds Hidden line without entering editing state.
    let chev = rd(&h.app).view.row_chevron_rect(k_alpha).unwrap();
    h.click(chev.center() + h.origin);
    assert!(
        !rd(&h.app).view.editing(),
        "fold chevron click must stay in reading state"
    );
    assert!(rd(&h.app).view.is_folded_row(k_alpha));
    assert!(
        !visible_keys(&h.app).contains(&k_hidden),
        "Hidden line must leave View when Alpha is folded: {:?}",
        visible_keys(&h.app)
    );

    // ArrowDown from folded Alpha auto-unfolds Alpha and lands in Hidden line.
    h.click_row(k_alpha, 4.0);
    assert_eq!(h.caret().map(|c| c.key), Some(k_alpha));
    h.key(named(key::Named::ArrowDown, key::Code::ArrowDown));
    assert!(
        visible_keys(&h.app).contains(&k_hidden),
        "ArrowDown from folded heading must unfold hidden rows"
    );
    assert!(!rd(&h.app).view.is_folded_row(k_alpha));
    assert_eq!(h.caret().map(|c| c.key), Some(k_hidden));

    // Refold Alpha, click start of Beta, press ArrowLeft -> auto-unfolds Alpha and lands in Hidden line.
    let chev = rd(&h.app).view.row_chevron_rect(k_alpha).unwrap();
    h.click(chev.center() + h.origin);
    assert!(!visible_keys(&h.app).contains(&k_hidden));
    h.click_row(k_beta, 0.0);
    h.key(named(key::Named::ArrowLeft, key::Code::ArrowLeft));
    assert!(
        visible_keys(&h.app).contains(&k_hidden),
        "ArrowLeft across folded section boundary must unfold hidden rows"
    );
    assert_eq!(h.caret().map(|c| c.key), Some(k_hidden));
}

#[test]
fn rich_block_ops_app_context_menu_submenu_block_menu_and_palette() {
    let off = App::default();
    assert!(
        !off.command_items()
            .iter()
            .any(|(label, _)| *label == "Copy as Markdown"),
        "D13: Copy as Markdown must stay hidden when RMDV_WYSIWYG is off"
    );

    let mut h = H::new("# Title\n\nAlpha **bold** beta\n");
    assert!(
        h.app
            .command_items()
            .iter()
            .any(|(label, _)| *label == "Copy as Markdown"),
        "command palette must offer Copy as Markdown in rich mode"
    );
    h.apply(Message::OpenCommandPalette);
    let palette_writes = clipboard_writes(h.app.update(Message::RichCopyAsMarkdown));
    assert_eq!(h.app.overlay, Overlay::None);
    assert_eq!(
        palette_writes,
        vec![String::from("# Title\n\nAlpha **bold** beta\n")],
        "palette Copy as Markdown without selection must copy whole document markdown"
    );

    // Block menu from gutter drag handle click.
    let k_title = row_with(&h.app, "Title");
    let k_alpha = row_with(&h.app, "Alpha");
    h.click_row(k_title, 4.0);
    let hr = rd(&h.app).view.row_handle_rect(k_title).unwrap();
    h.click(hr.center() + h.origin);
    let menu = h.app.context_menu.as_ref().expect("block menu open");
    assert!(
        matches!(menu.entries.first(), Some(context_menu::MenuEntry::Submenu { label, items }) if label == "Turn into" && items.len() == 9),
        "block menu must start with Turn into submenu of 9 convertible kinds: {:?}",
        menu.entries
    );
    assert!(menu
        .entries
        .iter()
        .any(|e| matches!(e, context_menu::MenuEntry::Item { label, .. } if label == "Duplicate")));
    assert!(menu.entries.iter().any(
        |e| matches!(e, context_menu::MenuEntry::Item { label, .. } if label == "Copy as Markdown")
    ));
    assert!(menu
        .entries
        .iter()
        .any(|e| matches!(e, context_menu::MenuEntry::Item { label, .. } if label == "Delete")));

    // Keyboard submenu open/close navigation.
    h.apply(Message::ContextMenuMove(1));
    h.apply(Message::ContextMenuSubOpen);
    assert_eq!(h.app.context_menu.as_ref().unwrap().submenu_open, Some(0));
    assert!(h
        .app
        .context_menu
        .as_ref()
        .unwrap()
        .submenu_highlighted
        .is_some());
    h.apply(Message::ContextMenuSubClose);
    assert_eq!(h.app.context_menu.as_ref().unwrap().submenu_open, None);
    h.apply(Message::ContextMenuClose);

    // Editing right-click context menu.
    select_in(&mut h, "Alpha", 0, 5);
    let r = h.row_rect(k_alpha);
    let right_pt = Point::new(r.x + 12.0, r.y + 8.0);
    h.right_click(right_pt);
    let ctx = h
        .app
        .context_menu
        .as_ref()
        .expect("editing context menu open");
    for label in ["Copy", "Cut", "Copy as Markdown", "Paste", "Select All"] {
        assert!(
            ctx.entries
                .iter()
                .any(|e| matches!(e, context_menu::MenuEntry::Item { label: l, .. } if l == label)),
            "missing {label:?} in editing context menu: {:?}",
            ctx.entries
        );
    }
    h.apply(Message::ContextMenuClose);

    // Block menu "Copy as Markdown" writes exact block markdown to clipboard.
    let block_writes = clipboard_writes(h.app.update(Message::RichBlockOp(
        crate::app::message::RichBlockOp::CopyMarkdown(k_title),
    )));
    assert_eq!(
        block_writes,
        vec![String::from("# Title")],
        "block menu Copy as Markdown must write exact block markdown"
    );

    // Editing context menu "Copy as Markdown" writes exact selection markdown.
    select_in(&mut h, "bold", 6, 10);
    let r = h.row_rect(k_alpha);
    let right_pt = Point::new(r.x + 12.0, r.y + 8.0);
    h.right_click(right_pt);
    let ctx_idx = h
        .app
        .context_menu
        .as_ref()
        .unwrap()
        .entries
        .iter()
        .position(|e| matches!(e, context_menu::MenuEntry::Item { label, .. } if label == "Copy as Markdown"))
        .unwrap();
    let msgs = outputs(h.app.update(Message::ContextMenuChoose(ctx_idx)));
    let mut ctx_writes = Vec::new();
    for m in msgs {
        ctx_writes.extend(clipboard_writes(h.app.update(m)));
    }
    assert_eq!(
        ctx_writes,
        vec![String::from("**bold**")],
        "editing context menu Copy as Markdown must write selected markdown"
    );
}

#[test]
fn rich_block_ops_app_move_unit_drag_drop_convert_duplicate_delete_and_paste() {
    use crate::app::message::RichBlockOp;
    use crate::edit::{BlockKind, Edit};

    // 1. ⌥↑ / ⌥↓ movement, boundary no-op, 1× Undo, and offscreen scroll-into-view.
    let mut lines = String::from("# One\n\nTwo\n\n- a\n- b\n\n");
    for i in 0..40 {
        lines.push_str(&format!("Filler {i}\n\n"));
    }
    lines.push_str("TailA\n\nTailB\n");
    let mut h = H::new(&lines);
    let k_one = row_with(&h.app, "One");
    let k_a = row_with(&h.app, "a");
    let k_tail_b = row_with(&h.app, "TailB");

    // Place caret in `One` and move down past `Two`.
    h.click_row(k_one, 4.0);
    h.key(press(
        Key::Named(key::Named::ArrowDown),
        key::Code::ArrowDown,
        Modifiers::ALT,
        None,
    ));
    let md_after_down = h.md();
    assert!(
        md_after_down.starts_with("Two\n\n# One\n"),
        "⌥↓ must move # One below Two: {md_after_down:?}"
    );
    // 1× ⌘Z restores original order.
    h.key(cmd("z", key::Code::KeyZ));
    assert!(h.md().starts_with("# One\n\nTwo\n"), "1× ⌘Z must undo ⌥↓");

    // Top-level list boundary hops over preceding unit `Two` (leaving `- b` below),
    // and ⌥↓ hops back to rejoin `- b`.
    h.click_row(k_a, 4.0);
    let before_boundary = h.md();
    h.key(press(
        Key::Named(key::Named::ArrowUp),
        key::Code::ArrowUp,
        Modifiers::ALT,
        None,
    ));
    assert!(
        h.md().starts_with("# One\n\n- a\n\nTwo\n\n- b\n"),
        "⌥↑ at start of top-level list must hop over Two: {:?}",
        &h.md()[..40.min(h.md().len())]
    );
    h.key(press(
        Key::Named(key::Named::ArrowDown),
        key::Code::ArrowDown,
        Modifiers::ALT,
        None,
    ));
    assert_eq!(
        h.md(),
        before_boundary,
        "⌥↓ must hop back over Two and rejoin same-kind list"
    );

    // Offscreen caret move via ⌥↑ reveals the caret row in viewport.
    let vh = rd(&h.app).view.viewport_height();
    let max_s = rd(&h.app).view.total_height();
    assert!(
        max_s > vh * 1.5,
        "test doc must exceed viewport: total={max_s}, vh={vh}"
    );
    rd(&h.app).view.scroll_to_row(k_tail_b);
    h.click_row(k_tail_b, 4.0);
    // Scroll to top while caret stays at bottom row `TailB`, then ⌥↑.
    rd(&h.app).view.scroll_to(0.0);
    assert!(rd(&h.app).view.scroll() < 1.0);
    h.key(press(
        Key::Named(key::Named::ArrowUp),
        key::Code::ArrowUp,
        Modifiers::ALT,
        None,
    ));
    let md_tail = h.md();
    assert!(
        md_tail.ends_with("TailB\n\nTailA\n"),
        "⌥↑ must move TailB above TailA: {:?}",
        &md_tail[md_tail.len().saturating_sub(40)..]
    );
    let (top, h_row) = rd(&h.app).view.row_extent(k_tail_b).unwrap();
    let scroll = rd(&h.app).view.scroll();
    assert!(
        top >= scroll && top + h_row <= scroll + vh,
        "caret row must scroll into view after ⌥↑: top={top}, h={h_row}, scroll={scroll}, vh={vh}"
    );

    // 2. Drag-handle MoveUnitTo (before row AND to end when before: None) + BlockOp.
    let mut h = H::new("# Heading\n\nAlpha\n\n- item1\n- item2\n");
    let k_alpha = row_with(&h.app, "Alpha");
    let k_heading = row_with(&h.app, "Heading");
    let k_item2 = row_with(&h.app, "item2");

    // Drag Alpha into list before item2 via Action::DropUnit -> MoveUnitTo.
    h.apply(Message::Rich(Action::DropUnit {
        source: k_alpha,
        before: Some(k_item2),
        depth: None,
    }));
    assert_eq!(h.md(), "# Heading\n\n- item1\n- Alpha\n- item2\n");

    // Drag Heading to the very end (before: None).
    h.apply(Message::Rich(Action::DropUnit {
        source: k_heading,
        before: None,
        depth: None,
    }));
    assert_eq!(h.md(), "- item1\n- Alpha\n- item2\n\n# Heading\n");

    // BlockOp::Convert Heading -> Paragraph, Duplicate, Delete.
    let k_heading = row_with(&h.app, "Heading");
    h.apply(Message::RichBlockOp(RichBlockOp::Convert(
        k_heading,
        BlockKind::Paragraph,
    )));
    assert_eq!(h.md(), "- item1\n- Alpha\n- item2\n\nHeading\n");
    h.apply(Message::RichBlockOp(RichBlockOp::Duplicate(k_heading)));
    assert_eq!(h.md(), "- item1\n- Alpha\n- item2\n\nHeading\n\nHeading\n");
    h.apply(Message::RichBlockOp(RichBlockOp::Delete(k_heading)));
    assert_eq!(h.md(), "- item1\n- Alpha\n- item2\n\nHeading\n");

    // 3. Internal clipboard Copy/Cut/Paste vs external Markdown vs single-line literal.
    let mut h = H::new("This is **bold** and *em*.\n\nTarget:");
    select_in(&mut h, "bold", 8, 12);
    h.apply(Message::Rich(Action::Copy));
    let k_target = row_with(&h.app, "Target:");
    let target_len = rd(&h.app).view.row_text(k_target).len();
    h.click_row(k_target, 200.0);
    h.apply(Message::Rich(Action::Edit(Edit::Paste("bold".into()))));
    assert!(
        h.md().contains("Target:**bold**"),
        "internal copy+paste must preserve inline marks: {:?}",
        h.md()
    );
    assert_eq!(target_len, "Target:".len());

    // Cut *em* and paste it after Target:**bold**.
    select_in(&mut h, "em", 17, 19);
    h.apply(Message::Rich(Action::Edit(Edit::Cut)));
    h.click_row(k_target, 200.0);
    h.apply(Message::Rich(Action::Edit(Edit::Paste("em".into()))));
    assert!(
        h.md().contains("Target:**bold**_em_") || h.md().contains("Target:**bold***em*"),
        "internal cut+paste must preserve inline marks: {:?}",
        h.md()
    );

    // External Markdown block paste vs single-line literal inline syntax.
    let mut h = H::new("Start\n\nEnd\n");
    let k_start = row_with(&h.app, "Start");
    h.click_row(k_start, 200.0);
    h.apply(Message::Rich(Action::Edit(Edit::Paste(
        "**literal**".into(),
    ))));
    let md_lit = h.md();
    assert!(
        md_lit.contains(r"\*\*literal\*\*"),
        "single-line inline markers from external clipboard must stay literal text, not become bold: {md_lit:?}"
    );

    let k_end = row_with(&h.app, "End");
    h.click_row(k_end, 200.0);
    h.apply(Message::Rich(Action::Edit(Edit::Paste(
        "\n\n## Pasted\n\n- one".into(),
    ))));
    let md_blk = h.md();
    assert!(
        md_blk.contains("## Pasted") && md_blk.contains("- one"),
        "external Markdown block paste must parse heading and list: {md_blk:?}"
    );
}

#[test]
fn rich_block_ops_app_slash_menu() {
    use crate::edit::BlockKind;

    // 1. Reading state: '/' must NOT open slash menu.
    let mut h = H::new("");
    h.key(ch("/", key::Code::Slash));
    assert!(
        h.app.rich_slash_items().is_none(),
        "slash menu must not open in reading state"
    );

    // 2. Mid-paragraph: typing '/' in "abc" must NOT open slash menu.
    let mut h = H::new("abc\n");
    let k_abc = row_with(&h.app, "abc");
    h.click_row(k_abc, 200.0);
    h.type_text("/");
    assert!(
        h.app.rich_slash_items().is_none(),
        "slash menu must not open mid-paragraph"
    );

    // 3. Empty row at byte 0: '/' opens menu with 10 items in exact order.
    let mut h = H::new("before\n");
    let k_before = row_with(&h.app, "before");
    h.click_row(k_before, 200.0);
    h.key(named(key::Named::Enter, key::Code::Enter));
    let keys = rd(&h.app).view.keys();
    let empty_key = *keys.last().unwrap();
    assert_eq!(rd(&h.app).view.row_text(empty_key), "");
    h.key(ch("/", key::Code::Slash));
    let (items, sel) = h
        .app
        .rich_slash_items()
        .expect("slash menu must open on empty row at byte 0");
    assert_eq!(items.as_slice(), &BlockKind::ALL_SLASH);
    assert_eq!(sel, 0);

    // Filter with uppercase/lowercase "H2" -> [Heading(2)].
    h.type_text("H2");
    let (items, sel) = h.app.rich_slash_items().unwrap();
    assert_eq!(items, vec![BlockKind::Heading(2)]);
    assert_eq!(sel, 0);

    // Enter converts to empty Heading(2), closes menu; 1× ⌘Z restores "/H2".
    h.key(named(key::Named::Enter, key::Code::Enter));
    assert!(h.app.rich_slash_items().is_none());
    assert!(rd(&h.app).view.editing());
    assert!(
        h.md().contains("##")
            && rd(&h.app).doc.nodes().last().and_then(|n| n.role())
                == Some(crate::doc::Role::Heading(2)),
        "Enter on slash Heading(2) must insert H2: {:?}",
        h.md()
    );
    h.key(cmd("z", key::Code::KeyZ));
    assert!(
        h.md().contains("/H2"),
        "1× ⌘Z after slash insert must restore /H2: {:?}",
        h.md()
    );

    // 4. Keyboard ↑/↓ wrap, Chinese filter "標題 2", Esc closes keeping "/..." and editing.
    let mut h = H::new("Intro\n");
    let k_intro = row_with(&h.app, "Intro");
    h.click_row(k_intro, 200.0);
    h.key(named(key::Named::Enter, key::Code::Enter));
    h.key(ch("/", key::Code::Slash));
    let (items, sel) = h.app.rich_slash_items().unwrap();
    assert_eq!(items.len(), 13);
    assert_eq!(sel, 0);

    // ↑ at index 0 wraps to last (index 12); ↓ wraps back to 0.
    h.key(named(key::Named::ArrowUp, key::Code::ArrowUp));
    assert_eq!(h.app.rich_slash_items().unwrap().1, 12);
    h.key(named(key::Named::ArrowDown, key::Code::ArrowDown));
    assert_eq!(h.app.rich_slash_items().unwrap().1, 0);

    // Esc closes slash menu leaving "/" and stays editing.
    h.key(named(key::Named::Escape, key::Code::Escape));
    assert!(h.app.rich_slash_items().is_none());
    assert!(rd(&h.app).view.editing());
    assert!(h.md().contains('/'));

    // Reset: filter by Chinese label "標題 2".
    h.key(named(key::Named::Backspace, key::Code::Backspace));
    h.key(ch("/", key::Code::Slash));
    h.type_text("標題 2");
    let (items, _) = h.app.rich_slash_items().unwrap();
    assert_eq!(items, vec![BlockKind::Heading(2)]);

    // 5. 0 matches ("/zzzz") closes menu leaving text intact.
    for _ in 0.."標題 2".chars().count() {
        h.key(named(key::Named::Backspace, key::Code::Backspace));
    }
    h.type_text("zzzz");
    assert!(
        h.app.rich_slash_items().is_none(),
        "0 matches must close slash menu"
    );
    assert!(
        h.md().contains("/zzzz"),
        "0 matches must leave /zzzz text intact: {:?}",
        h.md()
    );

    // 6. Divider "/div" + Enter creates `---` + trailing empty paragraph with caret inside it.
    let mut h = H::new("Top\n");
    let k_top = row_with(&h.app, "Top");
    h.click_row(k_top, 200.0);
    h.key(named(key::Named::Enter, key::Code::Enter));
    h.key(ch("/", key::Code::Slash));
    h.type_text("div");
    assert_eq!(
        h.app.rich_slash_items().unwrap().0,
        vec![BlockKind::Divider]
    );
    h.key(named(key::Named::Enter, key::Code::Enter));
    assert!(h.app.rich_slash_items().is_none());
    let md_div = h.md();
    assert!(
        md_div.contains("---"),
        "slash Divider must insert ---: {md_div:?}"
    );
    let caret = h
        .caret()
        .expect("caret must sit in trailing empty paragraph after ---");
    assert_eq!(rd(&h.app).view.row_text(caret.key), "");

    // 7. Clicking an item in the floating slash card applies it (and renders inside view).
    h.key(ch("/", key::Code::Slash));
    assert!(h.app.rich_slash_items().is_some());
    let _ = h.raw(Point::ORIGIN, vec![]);
    h.apply(Message::RichSlashSelect(BlockKind::Quote));
    assert!(h.app.rich_slash_items().is_none());
    assert!(
        rd(&h.app).doc.nodes().last().is_some_and(|n| n
            .path()
            .iter()
            .any(|c| matches!(c, crate::doc::Container::Quote { .. }))),
        "clicking slash Quote must convert node path to Quote"
    );
    h.type_text("hello");
    assert!(
        h.md().contains("> hello"),
        "clicking slash Quote and typing must write > quote: {:?}",
        h.md()
    );
}

#[test]
fn rich_block_ops_app_selection_toolbar() {
    use crate::app::message::RichSelectionOp;
    use crate::edit::BlockKind;

    // 1. Mouse drag-release opens toolbar immediately above selection.
    let mut h = H::new("hello world\n");
    let k_row = row_with(&h.app, "hello");
    let r = h.row_rect(k_row);
    let p_start = Point::new(r.x + 2.0, r.y + r.height * 0.5);
    let p_end = Point::new(r.x + 120.0, r.y + r.height * 0.5);
    h.drag(p_start, p_end);
    let (_anchor, inline_enabled, turn_into_open) = h
        .app
        .rich_selection_toolbar()
        .expect("mouse drag-release must open selection toolbar immediately");
    assert!(inline_enabled);
    assert!(!turn_into_open);

    // Build view with toolbar open + Turn into dropdown open.
    h.apply(Message::RichSelectionOp(
        crate::app::message::RichSelectionOp::ToggleTurnInto,
    ));
    assert_eq!(h.app.rich_selection_toolbar().unwrap().2, true);
    let _ = h.raw(Point::ORIGIN, vec![]);

    // Clicking B / I / S / </> toggles inline marks.
    select_in(&mut h, "world", 6, 11);
    let g_after_select = h.app.rich_sel_bar_gen();
    h.apply(Message::RichSelectionToolbarShow(g_after_select));
    assert!(h.app.rich_selection_toolbar().is_some());

    h.apply(Message::RichSelectionOp(RichSelectionOp::Bold));
    assert!(
        h.md().contains("**world**"),
        "Bold button must wrap selection in **: {:?}",
        h.md()
    );
    h.apply(Message::RichSelectionOp(RichSelectionOp::Italic));
    assert!(h.md().contains("***world***") || h.md().contains("**_world_**"));
    h.apply(Message::RichSelectionOp(RichSelectionOp::Strike));
    assert!(h.md().contains("~~"));
    h.apply(Message::RichSelectionOp(RichSelectionOp::Code));
    assert!(h.md().contains('`'));

    // Link button hides toolbar and opens ⌘K link field.
    h.apply(Message::RichSelectionOp(RichSelectionOp::Link));
    assert!(h.app.rich_selection_toolbar().is_none());
    assert!(h.app.rich_link_field().is_some());
    h.apply(Message::RichLinkCancel);

    // Re-open toolbar via 300ms debounce and use TurnInto(Heading(2)).
    let g = h.app.rich_sel_bar_gen();
    h.apply(Message::RichSelectionToolbarShow(g));
    assert!(h.app.rich_selection_toolbar().is_some());
    h.apply(Message::RichSelectionOp(RichSelectionOp::TurnInto(
        BlockKind::Heading(2),
    )));
    assert!(h.app.rich_selection_toolbar().is_none());
    assert!(h.md().starts_with("## "));

    // 2. Keyboard selection (Shift+Arrow / ⌘A): does not open synchronously, respects generation.
    let mut h = H::new("alpha beta\n");
    let k_row = row_with(&h.app, "alpha");
    h.click_row(k_row, 2.0);
    assert!(h.app.rich_selection_toolbar().is_none());
    h.key(cmd("a", key::Code::KeyA));
    assert!(
        h.app.rich_selection_toolbar().is_none(),
        "keyboard selection must wait for 300ms debounce"
    );
    let g_cur = h.app.rich_sel_bar_gen();
    // Stale generation ignored.
    h.apply(Message::RichSelectionToolbarShow(g_cur.wrapping_sub(1)));
    assert!(h.app.rich_selection_toolbar().is_none());
    // Current generation opens toolbar.
    h.apply(Message::RichSelectionToolbarShow(g_cur));
    assert!(h.app.rich_selection_toolbar().is_some());

    // Hides on WindowUnfocused.
    h.apply(Message::WindowUnfocused(iced::window::Id::unique()));
    assert!(h.app.rich_selection_toolbar().is_none());

    // Re-show, then hide on Esc.
    h.apply(Message::RichSelectionToolbarShow(h.app.rich_sel_bar_gen()));
    assert!(h.app.rich_selection_toolbar().is_some());
    h.key(named(key::Named::Escape, key::Code::Escape));
    assert!(h.app.rich_selection_toolbar().is_none());

    // Selection collapse hides toolbar; typing hides toolbar.
    h.click_row(k_row, 2.0);
    h.key(cmd("a", key::Code::KeyA));
    h.apply(Message::RichSelectionToolbarShow(h.app.rich_sel_bar_gen()));
    assert!(h.app.rich_selection_toolbar().is_some());
    h.type_text("z");
    assert!(h.app.rich_selection_toolbar().is_none());

    h.key(cmd("a", key::Code::KeyA));
    h.apply(Message::RichSelectionToolbarShow(h.app.rich_sel_bar_gen()));
    assert!(h.app.rich_selection_toolbar().is_some());
    h.click_row(k_row, 4.0);
    assert!(h.app.rich_selection_toolbar().is_none());

    // 3. Cross-embed selection disables inline buttons while keeping Turn into enabled.
    let mut h = H::new("before\n\n```rs\ncode\n```\n\nafter\n");
    let k_before = row_with(&h.app, "before");
    h.click_row(k_before, 2.0);
    h.key(cmd("a", key::Code::KeyA));
    h.apply(Message::RichSelectionToolbarShow(h.app.rich_sel_bar_gen()));
    let (_rect, inline_enabled, _) = h
        .app
        .rich_selection_toolbar()
        .expect("cross-embed selection still opens toolbar");
    assert!(
        !inline_enabled,
        "inline format buttons must be disabled when selection crosses an embed"
    );
    let md_before_bold = h.md();
    h.apply(Message::RichSelectionOp(RichSelectionOp::Bold));
    assert_eq!(
        h.md(),
        md_before_bold,
        "Bold must be ignored when inline buttons are disabled"
    );
    h.apply(Message::RichSelectionOp(RichSelectionOp::TurnInto(
        BlockKind::Quote,
    )));
    assert!(
        h.md().contains('>'),
        "Turn into must remain enabled across embeds: {:?}",
        h.md()
    );
}

#[test]
fn rich_block_ops_app_block_menu_targets_handle_row_not_selection() {
    let mut h = H::new("Alpha\n\nBeta\n");
    let k_alpha = row_with(&h.app, "Alpha");
    let k_beta = row_with(&h.app, "Beta");

    // Select Alpha 0..5, then open Beta's handle menu and choose "Turn into" -> "Heading 1".
    select_in(&mut h, "Alpha", 0, 5);
    let hr = rd(&h.app).view.row_handle_rect(k_beta).unwrap();
    h.click(hr.center() + h.origin);
    h.apply(Message::ContextMenuMove(1));
    h.apply(Message::ContextMenuSubOpen);
    let h1_idx = h
        .app
        .context_menu
        .as_ref()
        .and_then(|m| m.submenu_entries())
        .and_then(|items| {
            items.iter().position(
                |e| matches!(e, context_menu::MenuEntry::Item { label, .. } if label == "Heading 1"),
            )
        })
        .expect("Turn into submenu must contain Heading 1");
    for msg in outputs(h.app.update(Message::ContextMenuSubChoose(h1_idx))) {
        h.apply(msg);
    }
    assert_eq!(
        h.md(),
        "Alpha\n\n# Beta\n",
        "block menu Turn into must convert the handle row Beta, not selected Alpha"
    );

    // Keep Alpha selected and verify Duplicate, Copy as Markdown, and Delete also target Beta.
    select_in(&mut h, "Alpha", 0, 5);
    let hr = rd(&h.app).view.row_handle_rect(k_beta).unwrap();
    h.click(hr.center() + h.origin);
    let copy_idx = h
        .app
        .context_menu
        .as_ref()
        .unwrap()
        .entries
        .iter()
        .position(|e| matches!(e, context_menu::MenuEntry::Item { label, .. } if label == "Copy as Markdown"))
        .unwrap();
    let mut block_md = Vec::new();
    for msg in outputs(h.app.update(Message::ContextMenuChoose(copy_idx))) {
        block_md.extend(clipboard_writes(h.app.update(msg)));
    }
    assert_eq!(block_md, vec![String::from("# Beta")]);

    select_in(&mut h, "Alpha", 0, 5);
    let hr = rd(&h.app).view.row_handle_rect(k_beta).unwrap();
    h.click(hr.center() + h.origin);
    let dup_idx = h
        .app
        .context_menu
        .as_ref()
        .unwrap()
        .entries
        .iter()
        .position(
            |e| matches!(e, context_menu::MenuEntry::Item { label, .. } if label == "Duplicate"),
        )
        .unwrap();
    for msg in outputs(h.app.update(Message::ContextMenuChoose(dup_idx))) {
        h.apply(msg);
    }
    assert_eq!(h.md(), "Alpha\n\n# Beta\n\n# Beta\n");

    select_in(&mut h, "Alpha", 0, 5);
    let hr = rd(&h.app).view.row_handle_rect(k_beta).unwrap();
    h.click(hr.center() + h.origin);
    let del_idx = h
        .app
        .context_menu
        .as_ref()
        .unwrap()
        .entries
        .iter()
        .position(|e| matches!(e, context_menu::MenuEntry::Item { label, .. } if label == "Delete"))
        .unwrap();
    for msg in outputs(h.app.update(Message::ContextMenuChoose(del_idx))) {
        h.apply(msg);
    }
    assert_eq!(h.md(), "Alpha\n\n# Beta\n");
    let _ = k_alpha;
}

#[test]
fn rich_block_ops_app_drop_between_container_and_outside_uses_x() {
    // 1. Between last list item `b` and outside paragraph `Para`.
    let mut h = H::new("- a\n- b\n\nPara\n");
    let k_a = row_with(&h.app, "a");
    let k_b = row_with(&h.app, "b");
    let k_para = row_with(&h.app, "Para");
    h.click_row(k_a, 4.0);

    let hr_a = rd(&h.app).view.row_handle_rect(k_a).unwrap();
    let (top_b, h_b) = rd(&h.app).view.row_extent(k_b).unwrap();
    let (top_p, _) = rd(&h.app).view.row_extent(k_para).unwrap();
    let slot_y = h.origin.y + (top_b + h_b + top_p) * 0.5;
    let b_rect = h.row_rect(k_b);
    let on_item_text = Point::new(b_rect.x + 10.0, slot_y);
    let in_gutter = Point::new(h.origin.x + hr_a.x, slot_y);

    // Drag with x over item text -> stays inside list after `b`.
    h.drag(hr_a.center() + h.origin, on_item_text);
    assert_eq!(
        h.md(),
        "- b\n- a\n\nPara\n",
        "dropping between list end and outside paragraph with x on item text must stay in list"
    );

    // Undo and drag with x at gutter left edge -> leaves list.
    h.key(cmd("z", key::Code::KeyZ));
    assert_eq!(h.md(), "- a\n- b\n\nPara\n");
    let k_a = row_with(&h.app, "a");
    let hr_a = rd(&h.app).view.row_handle_rect(k_a).unwrap();
    h.drag(hr_a.center() + h.origin, in_gutter);
    assert_eq!(
        h.md(),
        "- b\n\na\n\nPara\n",
        "dropping between list end and outside paragraph with x in gutter must leave list"
    );

    // 2. End of document (`before: None`) follows the same cursor-x rule.
    let mut h = H::new("- a\n- b\n");
    let k_a = row_with(&h.app, "a");
    let k_b = row_with(&h.app, "b");
    h.click_row(k_a, 4.0);
    let hr_a = rd(&h.app).view.row_handle_rect(k_a).unwrap();
    let (top_b, h_b) = rd(&h.app).view.row_extent(k_b).unwrap();
    let eof_y = h.origin.y + top_b + h_b + 8.0;
    let b_rect = h.row_rect(k_b);
    let eof_text = Point::new(b_rect.x + 10.0, eof_y);
    let eof_gutter = Point::new(h.origin.x + hr_a.x, eof_y);

    h.drag(hr_a.center() + h.origin, eof_text);
    assert_eq!(
        h.md(),
        "- b\n- a\n",
        "dropping at EOF after list item with x on text must stay in list"
    );

    h.key(cmd("z", key::Code::KeyZ));
    let k_a = row_with(&h.app, "a");
    let hr_a = rd(&h.app).view.row_handle_rect(k_a).unwrap();
    h.drag(hr_a.center() + h.origin, eof_gutter);
    assert_eq!(
        h.md(),
        "- b\n\na\n",
        "dropping at EOF after list item with x in gutter must leave list"
    );
}

#[test]
fn rich_block_ops_app_drag_below_container_up_into_container() {
    // 1. List immediately above Para: dragging Para up between b and Para with x on b's text.
    let mut h = H::new("- a\n- b\n\nPara\n");
    let k_b = row_with(&h.app, "b");
    let k_para = row_with(&h.app, "Para");
    h.click_row(k_para, 4.0);

    let hr_para = rd(&h.app).view.row_handle_rect(k_para).unwrap();
    let b_rect = h.row_rect(k_b);
    let para_rect = h.row_rect(k_para);
    let drop_pt = Point::new(
        b_rect.x + 12.0,
        (b_rect.y + b_rect.height + para_rect.y) * 0.5,
    );
    h.drag(hr_para.center() + h.origin, drop_pt);
    assert_eq!(
        h.md(),
        "- a\n- b\n- Para\n",
        "dragging Para up into list above it must append Para as a list item"
    );

    // 2. Quote immediately above Para: dragging Para up into the quote.
    let mut h = H::new("> q\n\nPara\n");
    let k_q = row_with(&h.app, "q");
    let k_para = row_with(&h.app, "Para");
    h.click_row(k_para, 4.0);

    let hr_para = rd(&h.app).view.row_handle_rect(k_para).unwrap();
    let q_rect = h.row_rect(k_q);
    let para_rect = h.row_rect(k_para);
    let drop_pt = Point::new(
        q_rect.x + 12.0,
        (q_rect.y + q_rect.height + para_rect.y) * 0.5,
    );
    h.drag(hr_para.center() + h.origin, drop_pt);
    assert_eq!(
        h.md(),
        "> q\n>\n> Para\n",
        "dragging Para up into quote above it must move Para into the quote"
    );
}

#[test]
fn rich_block_ops_app_drop_into_item_before_continuation_paragraph() {
    let mut h = H::new("- a\n  - a1\n\n  more\n\nZ\n");
    let k_a = row_with(&h.app, "a");
    let k_a1 = row_with(&h.app, "a1");
    let k_more = row_with(&h.app, "more");
    let k_z = row_with(&h.app, "Z");
    h.click_row(k_z, 4.0);

    let hr_z = rd(&h.app).view.row_handle_rect(k_z).unwrap();
    let a_rect = h.row_rect(k_a);
    let a1_rect = h.row_rect(k_a1);
    let more_rect = h.row_rect(k_more);
    // Depth 1 (left of nested item a1's marker column, line_x aligns with `a` text left edge).
    let drop_pt = Point::new(
        a_rect.x - 4.0,
        (a1_rect.y + a1_rect.height + more_rect.y) * 0.5,
    );
    h.drag(hr_z.center() + h.origin, drop_pt);
    let md = h.md();
    assert!(
        !md.contains("- Z"),
        "dropping between sub-item a1 and continuation `more` at depth 1 must stay inside item `a`, not create `- Z`: {md:?}"
    );
    let z_pos = md.find("Z").expect("Z in markdown");
    let more_pos = md.find("more").expect("more in markdown");
    assert!(
        z_pos < more_pos,
        "Z must be placed inside item `a` before `more`: {md:?}"
    );
}

#[test]
fn rich_block_ops_app_drop_unit_carries_depth() {
    // Action::DropUnit carries depth directly without side-channel view state,
    // and outdenting the last sub-item when `prev == source` falls back to `before`.
    let mut h = H::new("- a\n  - a1\n  - a2\n\nZ\n");
    let k_a2 = row_with(&h.app, "a2");
    let k_z = row_with(&h.app, "Z");
    h.apply(Message::Rich(Action::DropUnit {
        source: k_a2,
        before: Some(k_z),
        depth: Some(1),
    }));
    assert_eq!(
        h.md(),
        "- a\n  - a1\n- a2\n\nZ\n",
        "DropUnit depth=Some(1) must apply directly without view side-channel state"
    );
}

#[test]
fn rich_block_ops_app_closing_context_menu_clears_pending_menu() {
    let mut h = H::new("Alpha **first**\n\nBeta **second**\n");
    let k_alpha = row_with(&h.app, "Alpha");
    h.click_row(k_alpha, 4.0);

    // Right-click row A, then close the menu with ContextMenuClose (Esc / click outside).
    let r_a = h.row_rect(k_alpha);
    let right_pt = Point::new(r_a.x + 10.0, r_a.y + 8.0);
    h.right_click(right_pt);
    assert!(h.app.context_menu.is_some());
    h.apply(Message::ContextMenuClose);
    assert!(h.app.context_menu.is_none());

    // Select `second` in row B, open Command Palette, and invoke Copy as Markdown.
    select_in(&mut h, "second", 5, 11);
    h.apply(Message::OpenCommandPalette);
    let writes = clipboard_writes(h.app.update(Message::RichCopyAsMarkdown));
    assert_eq!(
        writes,
        vec![String::from("**second**")],
        "stale pending_menu from closed row-A menu must not override row-B selection"
    );
}

#[test]
fn rich_block_ops_app_fullwidth_slash_menu() {
    let mut h = H::new("Alpha\n");
    // Place caret in an empty paragraph block (append an empty paragraph via Enter at end of Alpha).
    let k_alpha = row_with(&h.app, "Alpha");
    h.click_row(k_alpha, 200.0);
    h.key(named(key::Named::Enter, key::Code::Enter));
    assert!(h.app.rich_slash_items().is_none());

    // Simulate Zhuyin/IME committing fullwidth `／`.
    h.key(Event::InputMethod(
        iced::advanced::input_method::Event::Commit("／".into()),
    ));
    assert!(
        h.app.rich_slash_items().is_some(),
        "fullwidth `／` on empty line must open slash menu"
    );

    // Filter with `h2` and apply Heading 2.
    h.type_text("h2");
    assert_eq!(
        h.app.rich_slash_items(),
        Some((vec![crate::edit::BlockKind::Heading(2)], 0))
    );
    h.key(named(key::Named::Enter, key::Code::Enter));
    assert!(h.app.rich_slash_items().is_none());
    assert_eq!(h.md(), "Alpha\n\n##\n");
}

#[test]
fn rich_block_ops_app_option_arrows_in_lists_and_key_routing() {
    use crate::app::keys::KeyContext;

    let alt_up = press(
        Key::Named(key::Named::ArrowUp),
        key::Code::ArrowUp,
        Modifiers::ALT,
        Some("\u{F700}"),
    );
    let alt_down = press(
        Key::Named(key::Named::ArrowDown),
        key::Code::ArrowDown,
        Modifiers::ALT,
        Some("\u{F701}"),
    );

    // 1. Verify `app::keys::key_message` never intercepts ⌥↑/⌥↓ while rich_editing is active.
    let ctx = KeyContext {
        rich_editing: true,
        quick_slots_allowed: true,
        ..KeyContext::default()
    };
    assert!(matches!(
        key_message(ctx, alt_up.clone(), false),
        Message::Noop
    ));
    assert!(matches!(
        key_message(ctx, alt_down.clone(), false),
        Message::Noop
    ));

    // 2. Two+ item bullet and ordered lists move middle items cleanly via real key events.
    let mut h_bul = H::new("- one\n- two\n- three\n");
    let k_two = row_with(&h_bul.app, "two");
    h_bul.click_row(k_two, 4.0);
    h_bul.key(alt_up.clone());
    assert_eq!(h_bul.md(), "- two\n- one\n- three\n");
    h_bul.key(alt_down.clone());
    assert_eq!(h_bul.md(), "- one\n- two\n- three\n");

    let mut h_ord = H::new("1. alpha\n2. beta\n3. gamma\n");
    let k_beta = row_with(&h_ord.app, "beta");
    h_ord.click_row(k_beta, 4.0);
    h_ord.key(alt_down.clone());
    assert_eq!(h_ord.md(), "1. alpha\n3. gamma\n4. beta\n");
    h_ord.key(alt_up.clone());
    assert_eq!(h_ord.md(), "1. alpha\n2. beta\n3. gamma\n");

    // 3. Single-item-per-level nested list (`1. a` > `1. b` > `1. c`): ⌥↑ climbs out step by step,
    //    ⌥↓ climbs out below parent, and 1× ⌘Z undoes each move cleanly.
    let mut h_nest = H::new("1. a\n   1. b\n      1. c\n");
    let k_c = row_with(&h_nest.app, "c");
    h_nest.click_row(k_c, 4.0);

    h_nest.key(alt_up.clone());
    assert_eq!(h_nest.md(), "1. a\n   1. c\n   1. b\n");
    h_nest.key(alt_up.clone());
    assert_eq!(h_nest.md(), "1. c\n1. a\n   1. b\n");
    // At top of document, ⌥↑ has nowhere left to go -> stays no-op.
    h_nest.key(alt_up.clone());
    assert_eq!(h_nest.md(), "1. c\n1. a\n   1. b\n");

    h_nest.key(cmd("z", key::Code::KeyZ));
    assert_eq!(h_nest.md(), "1. a\n   1. c\n   1. b\n");
    h_nest.key(cmd("z", key::Code::KeyZ));
    assert_eq!(h_nest.md(), "1. a\n   1. b\n      1. c\n");
}

fn pixel_at_w(rgba: &[u8], width: u32, x: u32, y: u32) -> [u8; 4] {
    let idx = ((y * width + x) * 4) as usize;
    [rgba[idx], rgba[idx + 1], rgba[idx + 2], rgba[idx + 3]]
}

fn pixel_at(rgba: &[u8], x: u32, y: u32) -> [u8; 4] {
    pixel_at_w(rgba, SIZE.width as u32, x, y)
}

fn max_channel_diff(a: [u8; 4], b: [u8; 4]) -> u8 {
    (0..3).map(|i| a[i].abs_diff(b[i])).max().unwrap_or(0)
}

#[test]
fn rich_floating_menus_opaque_and_match_context_menu_style() {
    // 1. Both light and dark themes render floating menus with solid opaque
    //    popover backgrounds (underlying glyphs must not bleed through), while
    //    keeping accent selection and consistent panel geometry across `/`,
    //    context/block menu, selection toolbar, and Turn into dropdown.
    let m_line = "MMMMMMMMMMMMMMMMMMMMMMMMMMMM";
    let text_doc = format!("anchor\n\n{m_line}\n\n{m_line}\n\n{m_line}\n\ntarget\n");
    let clean_doc = "anchor\n\n.\n\n.\n\n.\n\ntarget\n";
    let blank_key = |app: &App| {
        let view = &rd(app).view;
        (0..view.row_count())
            .filter_map(|i| view.spec(i))
            .find(|s| {
                matches!(&s.content, crate::edit::RowContent::Text { text, .. } if text.is_empty())
            })
            .expect("blank row")
            .key
    };
    let find_glyph = |base_text: &[u8],
                      base_clean: &[u8],
                      xs: std::ops::Range<u32>,
                      ys: std::ops::Range<u32>| {
        for y in ys {
            for x in xs.clone() {
                if max_channel_diff(pixel_at(base_text, x, y), pixel_at(base_clean, x, y)) >= 40 {
                    return Some((x, y));
                }
            }
        }
        None
    };

    for (name, preset) in [
        ("light", crate::theme::ThemePreset::OneLight),
        ("dark", crate::theme::ThemePreset::OneDark),
    ] {
        let make = |src: &str| {
            let mut app = App::rich_for_test(src);
            app.theme_id = crate::theme::ThemeId::Preset(preset);
            app.palette = crate::theme::palette_for(preset);
            H::with(app)
        };
        let mut h = make(&text_doc);
        let mut h_clean = make(clean_doc);

        // Insert a real empty paragraph after `anchor` in both harnesses so layout matches.
        for hh in [&mut h, &mut h_clean] {
            let k_anchor = row_with(&hh.app, "anchor");
            hh.click_row(k_anchor, 200.0);
            hh.key(named(key::Named::Enter, key::Code::Enter));
        }
        let k_blank = blank_key(&h.app);
        let k_blank_clean = blank_key(&h_clean.app);
        let k_m1 = row_with(&h.app, "MMMM");
        let r_blank = h.row_rect(k_blank);
        let r_m1 = h.row_rect(k_m1);
        let r_target = h.row_rect(row_with(&h.app, "target"));
        assert_eq!(r_target, h_clean.row_rect(row_with(&h_clean.app, "target")));

        let base_text_px = h.pixels();
        let base_clean_px = h_clean.pixels();
        let (text_x, menu_y_over_m) = find_glyph(
            &base_text_px,
            &base_clean_px,
            (r_m1.x as u32 + 100)..(r_m1.x as u32 + 200),
            (r_m1.y as u32 + 2)..(r_m1.y as u32 + r_m1.height as u32 - 2),
        )
        .expect("must find M glyph pixel past `.` column");

        // `/` menu on blank line above `M` row.
        h.key(ch("/", key::Code::Slash));
        h_clean.key(ch("/", key::Code::Slash));
        assert!(h.app.rich_slash_items().is_some());
        let slash_px = h.shot(&format!("m3fix2-{name}-slash-menu"));

        let acc = h.app.palette.accent;
        let expected_acc = [
            (acc.r * 255.0).round() as u8,
            (acc.g * 255.0).round() as u8,
            (acc.b * 255.0).round() as u8,
            255,
        ];
        let row0_sample = pixel_at(
            &slash_px,
            r_m1.x as u32 + 120,
            (r_blank.y + r_blank.height + 16.0) as u32,
        );
        assert!(
            max_channel_diff(row0_sample, expected_acc) <= 35,
            "{name} slash menu selected item must use accent highlight: got {row0_sample:?}, accent {expected_acc:?}"
        );

        // Move selection to row 1 so row 0 (over `M` glyphs) shows solid panel background.
        h.key(named(key::Named::ArrowDown, key::Code::ArrowDown));
        h_clean.key(named(key::Named::ArrowDown, key::Code::ArrowDown));
        let slash_text_px = h.pixels();
        let slash_clean_px = h_clean.pixels();
        assert_eq!(
            pixel_at(&slash_text_px, text_x, menu_y_over_m),
            pixel_at(&slash_clean_px, text_x, menu_y_over_m),
            "{name} slash menu must be opaque so underlying text does not bleed"
        );

        // Right-click context menu over `M` row must also be opaque.
        for (hh, k_b) in [(&mut h, k_blank), (&mut h_clean, k_blank_clean)] {
            hh.key(named(key::Named::Escape, key::Code::Escape));
            hh.click_row(k_b, 2.0);
            hh.send(Point::new(r_m1.x - 10.0, r_m1.y - 25.0), vec![RIGHT_DOWN]);
            assert!(hh.app.context_menu.is_some());
        }
        let ctx_text_px = h.shot(&format!("m3fix2-{name}-context-menu"));
        let ctx_clean_px = h_clean.pixels();
        assert_eq!(
            pixel_at(&ctx_text_px, text_x, menu_y_over_m),
            pixel_at(&ctx_clean_px, text_x, menu_y_over_m),
            "{name} context menu must be opaque so underlying text does not bleed"
        );
        for hh in [&mut h, &mut h_clean] {
            hh.apply(Message::ContextMenuClose);
        }

        // Selection toolbar anchored on `target` opens above `target`, covering the `M` rows.
        for hh in [&mut h, &mut h_clean] {
            select_in(hh, "target", 0, 6);
            hh.apply(Message::RichSelectionToolbarShow(hh.app.rich_sel_bar_gen()));
        }
        let (sel_anchor, _, _) = h.app.rich_selection_toolbar().expect("sel toolbar");
        let bar_left = sel_anchor.x.max(8.0);
        let bar_top = (sel_anchor.y - crate::app::rich::SEL_TOOLBAR_H - 6.0).max(8.0);
        let (bar_gx, bar_gy) = find_glyph(
            &base_text_px,
            &base_clean_px,
            (h.origin.x + bar_left + 28.0) as u32..(h.origin.x + bar_left + 210.0) as u32,
            (h.origin.y + bar_top + 4.0) as u32
                ..(h.origin.y + bar_top + crate::app::rich::SEL_TOOLBAR_H - 4.0) as u32,
        )
        .expect("selection toolbar must overlap rendered M glyph");
        let sel_text_px = h.pixels();
        let sel_clean_px = h_clean.pixels();
        assert_eq!(
            pixel_at(&sel_text_px, bar_gx, bar_gy),
            pixel_at(&sel_clean_px, bar_gx, bar_gy),
            "{name} selection toolbar must be opaque so underlying text does not bleed"
        );

        // Turn into dropdown anchored from `anchor` extends downward over the `M` rows.
        for hh in [&mut h, &mut h_clean] {
            select_in(hh, "anchor", 0, 6);
            hh.apply(Message::RichSelectionToolbarShow(hh.app.rich_sel_bar_gen()));
            hh.apply(Message::RichSelectionOp(
                crate::app::message::RichSelectionOp::ToggleTurnInto,
            ));
        }
        let (drop_anchor, _, drop_open) = h.app.rich_selection_toolbar().expect("sel toolbar open");
        assert!(drop_open);
        let drop_bar_left = drop_anchor.x.max(8.0);
        let drop_bar_above = drop_anchor.y - crate::app::rich::SEL_TOOLBAR_H - 6.0;
        let drop_bar_top = if drop_bar_above >= 8.0 {
            drop_bar_above
        } else {
            drop_anchor.y + drop_anchor.height + 6.0
        };
        let drop_top = drop_bar_top + crate::app::rich::SEL_TOOLBAR_H + 4.0;
        let (drop_gx, drop_gy) = find_glyph(
            &base_text_px,
            &base_clean_px,
            (h.origin.x + drop_bar_left + 80.0) as u32..(h.origin.x + drop_bar_left + 210.0) as u32,
            (h.origin.y + drop_top + 4.0) as u32..(h.origin.y + drop_top + 180.0) as u32,
        )
        .expect("Turn into dropdown must overlap rendered M glyph");
        let turn_text_px = h.shot(&format!("m3fix2-{name}-sel-toolbar-turn-into"));
        let turn_clean_px = h_clean.pixels();
        assert_eq!(
            pixel_at(&turn_text_px, drop_gx, drop_gy),
            pixel_at(&turn_clean_px, drop_gx, drop_gy),
            "{name} Turn into dropdown must be opaque so underlying text does not bleed"
        );

        h.key(cmd("k", key::Code::KeyK));
        let _ = h.shot(&format!("m3fix2-{name}-link-field"));
        assert!(h.app.rich_link_field().is_some());
    }
}

#[test]
fn rich_slash_menu_hides_chinese_labels_while_keeping_chinese_filter() {
    use crate::edit::BlockKind;
    let mut h = H::new("anchor\n");
    let k_anchor = row_with(&h.app, "anchor");
    h.click_row(k_anchor, 200.0);
    h.key(named(key::Named::Enter, key::Code::Enter));
    let k_blank = {
        let view = &rd(&h.app).view;
        (0..view.row_count())
            .filter_map(|i| view.spec(i))
            .find(|s| {
                matches!(&s.content, crate::edit::RowContent::Text { text, .. } if text.is_empty())
            })
            .expect("blank row")
            .key
    };
    let r_blank = h.row_rect(k_blank);

    h.key(ch("/", key::Code::Slash));
    assert!(h.app.rich_slash_items().is_some());
    let px = h.shot("m3fix-slash-no-chinese");

    let menu_left = (r_blank.x - 4.0).max(8.0);
    let row1_top = r_blank.y
        + r_blank.height
        + 4.0
        + crate::app::context_menu::MENU_PAD
        + crate::app::context_menu::MENU_ITEM_H;
    let ref_px = pixel_at(&px, (menu_left + 120.0) as u32, (row1_top + 12.0) as u32);
    let right_glyphs = ((menu_left + 140.0) as u32..(menu_left + 218.0) as u32).any(|x| {
        ((row1_top + 5.0) as u32..(row1_top + 19.0) as u32)
            .any(|y| max_channel_diff(pixel_at(&px, x, y), ref_px) >= 12)
    });
    assert!(
        !right_glyphs,
        "`/` menu right side must not display Chinese label hints"
    );

    // Every displayed BlockKind label in floating menus must remain English.
    for kind in BlockKind::ALL_SLASH {
        assert!(
            kind.label().is_ascii(),
            "slash menu label must be English/ASCII: {:?}",
            kind.label()
        );
    }

    // Chinese aliases must still match when filtering.
    h.type_text("標題");
    assert_eq!(
        h.app.rich_slash_items(),
        Some((
            vec![
                BlockKind::Heading(1),
                BlockKind::Heading(2),
                BlockKind::Heading(3),
            ],
            0
        )),
        "typing /標題 must still filter Headings via Chinese aliases"
    );
}

#[test]
fn rich_cmd_k_link_vs_fold_all_states() {
    // 1. After drag-selecting text (including drag release outside surface bounds)
    {
        let mut h = H::new("# Title\n\nsee docs here\n");
        let k = row_with(&h.app, "see docs");
        let r = h.row_rect(k);
        let p_start = Point::new(r.x + 25.0, r.y + r.height * 0.5);
        let p_end = Point::new(SIZE.width - 2.0, r.y + r.height * 0.5);
        h.drag(p_start, p_end);
        h.key(cmd("k", key::Code::KeyK));
        assert!(
            h.app.rich_link_field().is_some(),
            "1: drag select Cmd+K opens link"
        );
        assert!(
            !h.app.fold_chord_pending,
            "1: drag select must not start fold chord"
        );
    }

    // 2. After double-clicking a word (from reading state)
    {
        let mut h = H::new("# Title\n\nsee docs here\n");
        let k = row_with(&h.app, "see docs");
        let r = h.row_rect(k);
        let p = Point::new(r.x + 42.0, r.y + r.height * 0.5);
        h.click(p);
        h.click(p);
        assert!(matches!(
            rd(&h.app).view.target(),
            Some(crate::edit::Target::Range { .. })
        ));
        h.key(cmd("k", key::Code::KeyK));
        assert!(
            h.app.rich_link_field().is_some(),
            "2: double-click Cmd+K opens link"
        );
        assert!(
            !h.app.fold_chord_pending,
            "2: double-click must not start fold chord"
        );
    }

    // 3. After clicking toolbar buttons (selection toolbar B + Turn into ▾ + window Hover/Always toolbar)
    {
        let mut h = H::new("# Title\n\nsee docs here\n");
        let k = row_with(&h.app, "see docs");
        let r = h.row_rect(k);
        let p_start = Point::new(r.x + 25.0, r.y + r.height * 0.5);
        let p_end = Point::new(r.x + 65.0, r.y + r.height * 0.5);
        h.drag(p_start, p_end);
        let (anchor, _, _) = h.app.rich_selection_toolbar().expect("3: sel_bar open");
        let bar_left = anchor.x.max(8.0);
        let above = anchor.y - crate::app::rich::SEL_TOOLBAR_H - 6.0;
        let bar_top = if above >= 8.0 {
            above
        } else {
            anchor.y + anchor.height + 6.0
        };
        // Click `B` on selection toolbar.
        h.click(
            Point::new(
                bar_left + 14.0,
                bar_top + crate::app::rich::SEL_TOOLBAR_H * 0.5,
            ) + h.origin,
        );
        // Click `Turn into ▾` button on selection toolbar to open dropdown.
        let bar_mid_y = (h.origin.y + bar_top + crate::app::rich::SEL_TOOLBAR_H * 0.5) as u32;
        let pop_c = h.app.palette.popover();
        let pop = [
            (pop_c.r * 255.0).round() as u8,
            (pop_c.g * 255.0).round() as u8,
            (pop_c.b * 255.0).round() as u8,
            255,
        ];
        let bar_px = h.pixels();
        let bar_inner_right = (0..SIZE.width as u32)
            .rev()
            .find(|&x| max_channel_diff(pixel_at(&bar_px, x, bar_mid_y), pop) <= 1)
            .expect("bar right interior");
        h.click(Point::new(
            bar_inner_right as f32 - 25.0,
            h.origin.y + bar_top + crate::app::rich::SEL_TOOLBAR_H * 0.5,
        ));
        assert!(
            h.app
                .rich_selection_toolbar()
                .is_some_and(|(_, _, open)| open),
            "3: Turn into dropdown must open on click"
        );
        h.key(cmd("k", key::Code::KeyK));
        assert!(
            h.app.rich_link_field().is_some(),
            "3a: Cmd+K after selection toolbar opens link"
        );
        assert!(!h.app.fold_chord_pending, "3a: no fold chord");

        // Window toolbar (`Hover` mode revealed -> click top toolbar).
        h.key(named(key::Named::Escape, key::Code::Escape));
        h.apply(Message::ToolbarHover(true));
        assert!(h.app.toolbar_revealed);
        h.click(Point::new(400.0, 16.0));
        h.key(cmd("k", key::Code::KeyK));
        assert!(
            h.app.rich_link_field().is_some(),
            "3b: Cmd+K after Hover toolbar click opens link"
        );
        assert!(!h.app.fold_chord_pending, "3b: no fold chord");
    }

    // 4. While selection toolbar is open (keyboard selection + debounce)
    {
        let mut h = H::new("# Title\n\nsee docs here\n");
        let k = row_with(&h.app, "see docs");
        h.click_row(k, 4.0);
        h.key(cmd("a", key::Code::KeyA));
        h.apply(Message::RichSelectionToolbarShow(h.app.rich_sel_bar_gen()));
        assert!(h.app.rich_selection_toolbar().is_some());
        h.key(cmd("k", key::Code::KeyK));
        assert!(
            h.app.rich_link_field().is_some(),
            "4: Cmd+K while sel_bar open opens link"
        );
        assert!(!h.app.fold_chord_pending);
    }

    // 5. When caret is on a link
    {
        let mut h = H::new("# Title\n\nsee [docs](https://x.dev) here\n");
        let k = row_with(&h.app, "docs");
        h.click_row(k, 2.0);
        h.set_caret(k, 6);
        h.key(cmd("k", key::Code::KeyK));
        assert_eq!(h.app.rich_link_field(), Some("https://x.dev"));
        assert!(!h.app.fold_chord_pending);
    }

    // 6. Native menu bar does not steal Cmd+K
    {
        let has_cmd_k = crate::app::menu_bar::MenuCommand::ALL.iter().any(|c| {
            c.spec()
                .shortcut
                .is_some_and(|s| s.mods.command && s.key == crate::native_menu::Key::Char('k'))
        });
        assert!(!has_cmd_k, "6: native menu bar must not bind Cmd+K");
    }

    // 7. Pressing another key after Cmd+K does not fold
    {
        let mut h = H::new("# Title\n\n## Sub\n\nsee docs here\n");
        select_in(&mut h, "docs", 4, 8);
        h.key(cmd("k", key::Code::KeyK));
        assert!(h.app.rich_link_field().is_some());
        assert!(!h.app.fold_chord_pending);
        h.key(ch("1", key::Code::Digit1));
        assert!(
            h.app.folded.is_empty(),
            "7: digit after Cmd+K link must not fold"
        );
        assert!(!h.app.fold_chord_pending);
    }

    // 8. Pure reading state (no caret, no selection): Cmd+K -> FoldChordStart, then 1 folds.
    {
        let mut h = H::new("# Title\n\n## Sub\n\nsee docs here\n");
        h.key(cmd("k", key::Code::KeyK));
        assert!(h.app.rich_link_field().is_none());
        assert!(h.app.fold_chord_pending);
        h.key(ch("1", key::Code::Digit1));
        assert!(!h.app.fold_chord_pending);
        assert!(!h.app.folded.is_empty());
    }

    // 9. CapsLock uppercase Cmd+K (`Key::Character("K")` without shift)
    //    must still open link; doc selection without view caret routes Cmd+K
    //    to EditLink; overlay/find open must not start fold chord.
    {
        let mut h = H::new("# Title\n\nsee docs here\n");
        select_in(&mut h, "docs", 4, 8);
        h.key(cmd("K", key::Code::KeyK));
        assert!(
            h.app.rich_link_field().is_some(),
            "9: CapsLock Cmd+K with selection must still open link"
        );
        assert!(!h.app.fold_chord_pending);
        h.key(named(key::Named::Escape, key::Code::Escape));

        // Document selection present even if view caret was cleared still opens link on Cmd+K.
        let k = row_with(&h.app, "see docs");
        rd(&h.app).view.set_caret(None);
        h.app
            .rich
            .doc
            .as_mut()
            .unwrap()
            .doc
            .set_selection(Some(crate::doc::Selection {
                anchor: crate::doc::Pos {
                    node: NodeId(k),
                    byte: 4,
                },
                head: crate::doc::Pos {
                    node: NodeId(k),
                    byte: 8,
                },
            }));
        assert!(h.app.key_context().rich_selection_or_caret);
        h.key(cmd("k", key::Code::KeyK));
        assert!(
            h.app.rich_link_field().is_some(),
            "doc selection without view caret must still open link on Cmd+K"
        );
        assert!(!h.app.fold_chord_pending);
        h.key(named(key::Named::Escape, key::Code::Escape));
        h.key(named(key::Named::Escape, key::Code::Escape));

        // Toolbar button toggle (`ToggleSidebar`, `QuickSlotsPopover`) keeps selection + Cmd+K opens link.
        select_in(&mut h, "docs", 4, 8);
        h.apply(Message::ToggleSidebar);
        h.apply(Message::QuickSlotsPopover(true));
        h.key(cmd("k", key::Code::KeyK));
        assert!(
            h.app.rich_link_field().is_some(),
            "Cmd+K after toolbar toggles must still open link"
        );
        assert!(!h.app.fold_chord_pending);
    }
}

#[test]
fn rich_floating_menus_hover_and_keyboard_highlight_never_light_two_rows() {
    // 1. Context / block menu: pointer sits over row 0, then ArrowDown moves keyboard
    //    highlight to row 1 without moving pointer. Only row 1 may show accent fill.
    let mut app = App::rich_for_test("Alpha\n\nBeta\n");
    app.theme_id = crate::theme::ThemeId::Preset(crate::theme::ThemePreset::OneLight);
    app.palette = crate::theme::palette_for(crate::theme::ThemePreset::OneLight);
    let mut h = H::with(app);
    let k_alpha = row_with(&h.app, "Alpha");
    h.click_row(k_alpha, 4.0);
    let hr = rd(&h.app).view.row_handle_rect(k_alpha).unwrap();
    let press_at = hr.center() + h.origin;
    h.send(press_at, click_events(press_at));
    assert!(h.app.context_menu.is_some());
    let menu_origin = crate::app::context_menu::context_menu_origin(
        press_at,
        h.app.context_menu.as_ref().unwrap().size(),
        SIZE,
    );
    let row0_pt = Point::new(
        menu_origin.x + 160.0,
        menu_origin.y
            + crate::app::context_menu::MENU_PAD
            + crate::app::context_menu::MENU_ITEM_H * 0.5,
    );
    let row1_pt = Point::new(
        menu_origin.x + 160.0,
        menu_origin.y
            + crate::app::context_menu::MENU_PAD
            + crate::app::context_menu::MENU_SEPARATOR_H
            + crate::app::context_menu::MENU_ITEM_H * 1.5,
    );
    // Hover row 0 ("Turn into") with two small moves so ListPointer registers motion,
    // then move keyboard selection to row 1 ("Duplicate").
    h.send(row0_pt, vec![moved(row0_pt)]);
    let row0_pt2 = row0_pt + Vector::new(2.0, 0.0);
    h.send(row0_pt2, vec![moved(row0_pt2)]);
    assert_eq!(h.app.context_menu.as_ref().unwrap().highlighted, Some(0));
    h.send(
        row0_pt,
        vec![named(key::Named::ArrowDown, key::Code::ArrowDown)],
    );
    assert_eq!(h.app.context_menu.as_ref().unwrap().highlighted, Some(2));

    let px = h.pixels_with_cursor(mouse::Cursor::Available(row0_pt));
    let acc = h.app.palette.accent;
    let expected_acc = [
        (acc.r * 255.0).round() as u8,
        (acc.g * 255.0).round() as u8,
        (acc.b * 255.0).round() as u8,
        255,
    ];
    let row0_px = pixel_at(&px, row0_pt.x as u32, row0_pt.y as u32);
    let row1_px = pixel_at(&px, row1_pt.x as u32, row1_pt.y as u32);
    assert!(
        max_channel_diff(row1_px, expected_acc) <= 35,
        "keyboard-selected context menu row must show accent fill: {row1_px:?}"
    );
    assert!(
        max_channel_diff(row0_px, expected_acc) >= 60,
        "hovered context menu row must not stay accent-lit after ArrowDown: {row0_px:?}"
    );
    h.apply(Message::ContextMenuClose);

    // 2. `/` menu: pointer sits over row 0, then ArrowDown moves keyboard highlight to row 1.
    let k_alpha = row_with(&h.app, "Alpha");
    h.click_row(k_alpha, 200.0);
    h.key(named(key::Named::Enter, key::Code::Enter));
    let k_blank = {
        let view = &rd(&h.app).view;
        (0..view.row_count())
            .filter_map(|i| view.spec(i))
            .find(|s| matches!(&s.content, crate::edit::RowContent::Text { text, .. } if text.is_empty()))
            .expect("blank row")
            .key
    };
    let r_blank = h.row_rect(k_blank);
    h.key(ch("/", key::Code::Slash));
    let menu_left = (r_blank.x - 4.0).max(8.0);
    let row0_top = r_blank.y + r_blank.height + 4.0 + crate::app::context_menu::MENU_PAD;
    let slash_row0_pt = Point::new(
        menu_left + 160.0,
        row0_top + crate::app::context_menu::MENU_ITEM_H * 0.5,
    );
    let slash_row1_pt = Point::new(
        menu_left + 160.0,
        row0_top + crate::app::context_menu::MENU_ITEM_H * 1.5,
    );
    h.send(slash_row0_pt, vec![moved(slash_row0_pt)]);
    h.send(
        slash_row0_pt,
        vec![named(key::Named::ArrowDown, key::Code::ArrowDown)],
    );
    assert_eq!(h.app.rich_slash_items().unwrap().1, 1);

    let slash_px = h.pixels_with_cursor(mouse::Cursor::Available(slash_row0_pt));
    let slash_row0_px = pixel_at(&slash_px, slash_row0_pt.x as u32, slash_row0_pt.y as u32);
    let slash_row1_px = pixel_at(&slash_px, slash_row1_pt.x as u32, slash_row1_pt.y as u32);
    assert!(
        max_channel_diff(slash_row1_px, expected_acc) <= 35,
        "keyboard-selected slash menu row 1 must show accent fill: {slash_row1_px:?}"
    );
    assert!(
        max_channel_diff(slash_row0_px, expected_acc) >= 60,
        "hovered slash menu row 0 must not stay accent-lit after ArrowDown: {slash_row0_px:?}"
    );

    // 3. Selection toolbar buttons have no keyboard selection, so hovering B still lights accent.
    h.key(named(key::Named::Escape, key::Code::Escape));
    let k_alpha = row_with(&h.app, "Alpha");
    let r_alpha = h.row_rect(k_alpha);
    let p_start = Point::new(r_alpha.x + 8.0, r_alpha.y + r_alpha.height * 0.5);
    let p_end = Point::new(r_alpha.x + 48.0, r_alpha.y + r_alpha.height * 0.5);
    h.drag(p_start, p_end);
    let (anchor, _, _) = h.app.rich_selection_toolbar().expect("sel toolbar");
    let bar_left = anchor.x.max(8.0);
    let bar_h = crate::app::rich::SEL_TOOLBAR_H;
    let above = anchor.y - bar_h - 6.0;
    let bar_top = if above >= 8.0 {
        above
    } else {
        (anchor.y + anchor.height + 6.0)
            .clamp(8.0, (SIZE.height - h.origin.y - bar_h - 8.0).max(8.0))
    };
    let b_pt = Point::new(
        bar_left + crate::app::context_menu::MENU_PAD + 3.0,
        bar_top + crate::app::context_menu::MENU_PAD + 3.0,
    ) + h.origin;
    h.send(b_pt, vec![moved(b_pt)]);
    let sel_px = h.pixels_with_cursor(mouse::Cursor::Available(b_pt));
    let b_px = pixel_at(&sel_px, b_pt.x as u32, b_pt.y as u32);
    assert!(
        max_channel_diff(b_px, expected_acc) <= 35,
        "hovered selection toolbar button must still show accent fill: {b_px:?}"
    );
}

#[test]
fn rich_fold_change_clears_hidden_doc_selection() {
    let mut h = H::new("# Top\n\n## Sub\n\nBody text\n");
    let k_body = row_with(&h.app, "Body text");
    h.click_row(k_body, 15.0);
    assert!(rd(&h.app).view.editing());
    assert!(rd(&h.app).doc.selection().is_some());

    // Fold heading level 2 so "Body text" disappears from visible rows.
    h.apply(Message::FoldToLevel(1));
    assert!(!rd(&h.app).view.editing());
    assert!(
        rd(&h.app).doc.selection().is_none(),
        "folding the edited row must clear leftover doc selection"
    );
    assert!(
        !h.app.key_context().rich_selection_or_caret,
        "key_context must reflect no active rich selection or caret after fold"
    );
    h.key(cmd("k", key::Code::KeyK));
    assert!(
        h.app.fold_chord_pending,
        "Cmd+K after folding away the caret should start a fold chord"
    );
    assert!(h.app.rich_link_field().is_none());
}

#[test]
fn rich_find_bar_and_palette_focused_cmd_k_starts_no_fold_chord() {
    // Flag-on rich reading state: neither focused find bar nor open command palette
    // nor Cmd+Shift+K may arm fold_chord_pending.
    let mut h = H::new("# Title\n\nBody text\n");
    h.apply(Message::ToggleSearch);
    assert!(h.app.search_open);
    h.key(cmd("k", key::Code::KeyK));
    assert!(
        !h.app.fold_chord_pending,
        "Cmd+K while find bar is focused must not start fold chord"
    );
    h.key(cmd_shift("k", key::Code::KeyK));
    assert!(
        !h.app.fold_chord_pending,
        "Cmd+Shift+K while find bar is focused must not start fold chord"
    );
    h.apply(Message::ToggleSearch);
    assert!(!h.app.search_open);

    h.apply(Message::OpenCommandPalette);
    assert!(h.app.key_context().overlay_open);
    h.key(cmd("k", key::Code::KeyK));
    assert!(
        !h.app.fold_chord_pending,
        "Cmd+K while command palette is open must not start fold chord"
    );
    h.key(named(key::Named::Escape, key::Code::Escape));
    assert!(!h.app.key_context().overlay_open);

    h.key(cmd_shift("k", key::Code::KeyK));
    assert!(
        !h.app.fold_chord_pending,
        "Cmd+Shift+K in rich reading state must not start fold chord"
    );
    h.key(cmd("k", key::Code::KeyK));
    assert!(
        h.app.fold_chord_pending,
        "plain Cmd+K in reading state with overlays closed must start fold chord"
    );
    h.apply(Message::FoldChordCancel);

    // Flag-off reader mode: find bar focus and overlay also prevent FoldChordStart.
    let mut off = App::default();
    let _ = off.update(Message::FileLoaded(Ok((
        PathBuf::from("/tmp/rich-off-fold-guard.md"),
        "# Title\n\nBody text\n".to_string(),
    ))));
    let _ = off.update(Message::ToggleSearch);
    assert!(off.search_open);
    assert!(matches!(
        key_message(off.key_context(), cmd("k", key::Code::KeyK), false),
        Message::Noop
    ));
    let _ = off.update(Message::ToggleSearch);
    let _ = off.update(Message::OpenCommandPalette);
    assert!(matches!(
        key_message(off.key_context(), cmd("k", key::Code::KeyK), false),
        Message::Noop
    ));
    let _ = off.update(Message::CloseOverlay);
    assert!(!matches!(
        key_message(off.key_context(), cmd_shift("k", key::Code::KeyK), false),
        Message::FoldChordStart
    ));
    assert!(matches!(
        key_message(off.key_context(), cmd("k", key::Code::KeyK), false),
        Message::FoldChordStart
    ));
}

#[test]
fn rich_cmd_shift_shortcuts_require_exact_shift_flag() {
    use crate::edit::input::{from_event, KeyOutcome};
    use crate::edit::{Edit, Mark};

    let outcome = |ev: Event| match ev {
        Event::Keyboard(ke) => from_event(&ke),
        _ => unreachable!(),
    };

    // Cmd+Shift+A/B/I/E/C/V/K must be ignored (whether Latin reports upper or lowercase).
    for (ch_s, code) in [
        ("A", key::Code::KeyA),
        ("a", key::Code::KeyA),
        ("B", key::Code::KeyB),
        ("b", key::Code::KeyB),
        ("I", key::Code::KeyI),
        ("i", key::Code::KeyI),
        ("E", key::Code::KeyE),
        ("e", key::Code::KeyE),
        ("C", key::Code::KeyC),
        ("c", key::Code::KeyC),
        ("V", key::Code::KeyV),
        ("v", key::Code::KeyV),
        ("K", key::Code::KeyK),
        ("k", key::Code::KeyK),
    ] {
        assert!(
            matches!(outcome(cmd_shift(ch_s, code)), KeyOutcome::Ignore),
            "Cmd+Shift+{ch_s} must be ignored"
        );
    }

    // Cmd+Shift+Z (Redo) and Cmd+Shift+X (Strike) remain active.
    for ch_s in ["z", "Z"] {
        assert!(
            matches!(
                outcome(cmd_shift(ch_s, key::Code::KeyZ)),
                KeyOutcome::Action(Action::Edit(Edit::Redo))
            ),
            "Cmd+Shift+{ch_s} must trigger Redo"
        );
    }
    for ch_s in ["x", "X"] {
        assert!(
            matches!(
                outcome(cmd_shift(ch_s, key::Code::KeyX)),
                KeyOutcome::Action(Action::Edit(Edit::ToggleMark(Mark::Strike)))
            ),
            "Cmd+Shift+{ch_s} must trigger Strike"
        );
    }

    // Without Shift (including CapsLock uppercase), all plain Cmd shortcuts work.
    for ch_k in ["k", "K"] {
        assert!(
            matches!(
                outcome(cmd(ch_k, key::Code::KeyK)),
                KeyOutcome::Action(Action::EditLink)
            ),
            "Cmd+{ch_k} without Shift must trigger EditLink"
        );
    }
    for ch_a in ["a", "A"] {
        assert!(matches!(
            outcome(cmd(ch_a, key::Code::KeyA)),
            KeyOutcome::Action(Action::SelectAll)
        ));
    }
    for ch_b in ["b", "B"] {
        assert!(matches!(
            outcome(cmd(ch_b, key::Code::KeyB)),
            KeyOutcome::Action(Action::Edit(Edit::ToggleMark(Mark::Bold)))
        ));
    }
    for ch_i in ["i", "I"] {
        assert!(matches!(
            outcome(cmd(ch_i, key::Code::KeyI)),
            KeyOutcome::Action(Action::Edit(Edit::ToggleMark(Mark::Italic)))
        ));
    }
    for ch_e in ["e", "E"] {
        assert!(matches!(
            outcome(cmd(ch_e, key::Code::KeyE)),
            KeyOutcome::Action(Action::Edit(Edit::ToggleMark(Mark::Code)))
        ));
    }
    for ch_z in ["z", "Z"] {
        assert!(matches!(
            outcome(cmd(ch_z, key::Code::KeyZ)),
            KeyOutcome::Action(Action::Edit(Edit::Undo))
        ));
    }
    for ch_c in ["c", "C"] {
        assert!(matches!(
            outcome(cmd(ch_c, key::Code::KeyC)),
            KeyOutcome::Copy
        ));
    }
    for ch_x in ["x", "X"] {
        assert!(matches!(
            outcome(cmd(ch_x, key::Code::KeyX)),
            KeyOutcome::Cut
        ));
    }
    for ch_v in ["v", "V"] {
        assert!(matches!(
            outcome(cmd(ch_v, key::Code::KeyV)),
            KeyOutcome::Paste
        ));
    }
}

#[test]
fn rich_selection_toolbar_width_matches_turn_into_right_edge() {
    let color_rgba = |c: iced::Color| {
        [
            (c.r * 255.0).round() as u8,
            (c.g * 255.0).round() as u8,
            (c.b * 255.0).round() as u8,
            255,
        ]
    };
    let check_bar = |h: &mut H, size: Size, bar_top: f32, label: &str| {
        let w = size.width as u32;
        let pop = color_rgba(h.app.palette.popover());
        let acc = color_rgba(h.app.palette.accent);
        let bar_mid_y = (h.origin.y + bar_top + crate::app::rich::SEL_TOOLBAR_H * 0.5) as u32;
        let drop_mid_y = (h.origin.y
            + bar_top
            + crate::app::rich::SEL_TOOLBAR_H
            + 4.0
            + crate::app::context_menu::MENU_PAD
            + crate::app::context_menu::MENU_ITEM_H * 0.5) as u32;
        let is_accent = |px: [u8; 4]| max_channel_diff(px, acc) <= 35;
        let is_pop = |px: [u8; 4]| max_channel_diff(px, pop) <= 1;
        let is_interior = |px: [u8; 4]| is_pop(px) || is_accent(px);

        // First render once without hover to locate the card's interior band,
        // then hover `"B"` so both `"B"` and `"Turn into ▾"` fill accent.
        let base = h.pixels_at_size(size, mouse::Cursor::Unavailable);
        let bar_hint_left = (0..w)
            .find(|&x| is_interior(pixel_at_w(&base, w, x, bar_mid_y)))
            .unwrap_or_else(|| panic!("{label}: bar left interior not found at y={bar_mid_y}"));
        let bar_hint_right = (bar_hint_left..w)
            .rev()
            .find(|&x| is_interior(pixel_at_w(&base, w, x, bar_mid_y)))
            .expect("bar right interior");

        let b_pt = Point::new(
            bar_hint_left as f32 + crate::app::context_menu::MENU_PAD + 4.0,
            bar_mid_y as f32,
        );
        let hovered = h.pixels_at_size(size, mouse::Cursor::Available(b_pt));
        let b_left = (bar_hint_left..=bar_hint_right)
            .find(|&x| is_accent(pixel_at_w(&hovered, w, x, bar_mid_y)))
            .unwrap_or_else(|| panic!("{label}: hovered B accent not found"));
        let turn_right = (bar_hint_left..=bar_hint_right)
            .rev()
            .find(|&x| is_accent(pixel_at_w(&hovered, w, x, bar_mid_y)))
            .unwrap_or_else(|| panic!("{label}: active Turn into accent not found"));
        // Walk outward from each button across its contiguous `popover` padding strip
        // (stopping right before the 1 px card border).
        let left_pop_end = (0..b_left)
            .rev()
            .find(|&x| is_pop(pixel_at_w(&hovered, w, x, bar_mid_y)))
            .expect("bar left popover strip");
        let bar_inner_left = (0..=left_pop_end)
            .rev()
            .take_while(|&x| is_pop(pixel_at_w(&hovered, w, x, bar_mid_y)))
            .last()
            .expect("bar inner left");
        let right_pop_start = (turn_right + 1..w)
            .find(|&x| is_pop(pixel_at_w(&hovered, w, x, bar_mid_y)))
            .expect("bar right popover strip");
        let bar_inner_right = (right_pop_start..w)
            .take_while(|&x| is_pop(pixel_at_w(&hovered, w, x, bar_mid_y)))
            .last()
            .expect("bar inner right");
        let left_pad = b_left - bar_inner_left;
        let right_pad = bar_inner_right - turn_right;
        assert!(
            (left_pad as i32 - right_pad as i32).abs() <= 1,
            "{label}: selection toolbar padding must be symmetric (left_pad={left_pad}, right_pad={right_pad}, bar=[{bar_inner_left}..={bar_inner_right}], b_left={b_left}, turn_right={turn_right})"
        );
        assert!(
            right_pad <= crate::app::context_menu::MENU_PAD as u32 + 1,
            "{label}: right padding ({right_pad}) must not exceed MENU_PAD"
        );

        let drop_inner_right = (turn_right.saturating_sub(15)..w)
            .take_while(|&x| is_pop(pixel_at_w(&hovered, w, x, drop_mid_y)))
            .last()
            .unwrap_or_else(|| panic!("{label}: drop right interior not found"));
        assert!(
            (bar_inner_right as i32 - drop_inner_right as i32).abs() <= 1,
            "{label}: bar right ({bar_inner_right}) must align with Turn into dropdown right ({drop_inner_right})"
        );
        assert!(
            bar_inner_right <= w - 8,
            "{label}: bar right ({bar_inner_right}) must stay within 8 px of window edge ({w})"
        );
    };

    for (name, preset) in [
        ("light", crate::theme::ThemePreset::OneLight),
        ("dark", crate::theme::ThemePreset::OneDark),
    ] {
        let mut app = App::rich_for_test("Alpha\n\n\n\nsee docs here\n");
        app.theme_id = crate::theme::ThemeId::Preset(preset);
        app.palette = crate::theme::palette_for(preset);
        let mut h = H::with(app);
        let k = row_with(&h.app, "see docs");
        let r = h.row_rect(k);
        let p_start = Point::new(r.x + 25.0, r.y + r.height * 0.5);
        let p_end = Point::new(r.x + 75.0, r.y + r.height * 0.5);
        h.drag(p_start, p_end);
        let (anchor, _, _) = h.app.rich_selection_toolbar().expect("sel toolbar");
        h.apply(Message::RichSelectionOp(
            crate::app::message::RichSelectionOp::ToggleTurnInto,
        ));
        assert!(
            h.app
                .rich_selection_toolbar()
                .is_some_and(|(_, _, open)| open),
            "{name}: Turn into dropdown must open"
        );
        let above = anchor.y - crate::app::rich::SEL_TOOLBAR_H - 6.0;
        let bar_top = if above >= 8.0 {
            above
        } else {
            anchor.y + anchor.height + 6.0
        };
        check_bar(&mut h, SIZE, bar_top, name);

        // Font zoom (⌘+) must keep toolbar symmetric and aligned.
        h.apply(Message::ReaderZoomBy(2.0));
        select_in(&mut h, "see docs", 0, 5);
        h.apply(Message::RichSelectionToolbarShow(h.app.rich_sel_bar_gen()));
        h.apply(Message::RichSelectionOp(
            crate::app::message::RichSelectionOp::ToggleTurnInto,
        ));
        let (zoom_anchor, _, _) = h.app.rich_selection_toolbar().expect("zoomed toolbar");
        let zoom_top = (zoom_anchor.y - crate::app::rich::SEL_TOOLBAR_H - 6.0).max(8.0);
        check_bar(&mut h, SIZE, zoom_top, &format!("{name}-zoom"));
    }

    // Window right-edge clamping at narrow viewport width (420 px).
    let mut narrow_app = App::rich_for_test("Alpha\n\nAlpha beta gamma delta epsilon target\n");
    narrow_app.theme_id = crate::theme::ThemeId::Preset(crate::theme::ThemePreset::OneDark);
    narrow_app.palette = crate::theme::palette_for(crate::theme::ThemePreset::OneDark);
    let mut nh = H::with(narrow_app);
    select_in(&mut nh, "target", 31, 37);
    nh.apply(Message::RichSelectionToolbarShow(nh.app.rich_sel_bar_gen()));
    nh.apply(Message::RichSelectionOp(
        crate::app::message::RichSelectionOp::ToggleTurnInto,
    ));
    let (n_anchor, _, _) = nh.app.rich_selection_toolbar().expect("narrow toolbar");
    let n_top = (n_anchor.y - crate::app::rich::SEL_TOOLBAR_H - 6.0).max(8.0);
    check_bar(&mut nh, Size::new(420.0, 800.0), n_top, "narrow-clamp");
}

#[test]
fn rich_block_ops_app_heading_prefix_changes_level() {
    use crate::doc::{Pos, Role};

    let mut h = H::new("## Title\n");
    let id = ids(&h.app)[0];
    let k = row_with(&h.app, "Title");
    h.click_row(k, 0.0);
    h.key(named(key::Named::Home, key::Code::Home));
    assert_eq!(
        rd(&h.app).doc.selection().map(|s| s.head),
        Some(Pos { node: id, byte: 0 })
    );

    h.type_text("### ");
    assert_eq!(rd(&h.app).doc.nodes()[0].role(), Some(Role::Heading(3)));
    assert_eq!(h.md(), "### Title\n");
    assert_eq!(
        rd(&h.app).doc.selection().map(|s| s.head),
        Some(Pos { node: id, byte: 0 })
    );

    // Same-level `### ` consumes the prefix cleanly without leaving literal `#`.
    h.type_text("### ");
    assert_eq!(rd(&h.app).doc.nodes()[0].role(), Some(Role::Heading(3)));
    assert_eq!(h.md(), "### Title\n");
    assert_eq!(
        rd(&h.app).doc.selection().map(|s| s.head),
        Some(Pos { node: id, byte: 0 })
    );

    // 1x Cmd+Z restores literal `### Title` (at H3 from the previous step) with caret right after `### `.
    h.key(cmd("z", key::Code::KeyZ));
    assert_eq!(rd(&h.app).doc.nodes()[0].role(), Some(Role::Heading(3)));
    assert_eq!(h.md(), "### ### Title\n");
    assert_eq!(
        rd(&h.app).doc.selection().map(|s| s.head),
        Some(Pos { node: id, byte: 4 })
    );

    // Undo the typing of `### `, leaving H3 `Title`, then another undo returns to H2 `### Title`.
    h.key(cmd("z", key::Code::KeyZ));
    assert_eq!(h.md(), "### Title\n");
    h.key(cmd("z", key::Code::KeyZ));
    assert_eq!(rd(&h.app).doc.nodes()[0].role(), Some(Role::Heading(2)));
    assert_eq!(h.md(), "## ### Title\n");
    assert_eq!(
        rd(&h.app).doc.selection().map(|s| s.head),
        Some(Pos { node: id, byte: 4 })
    );
}

// ---- M4 WP10: code blocks (names start with rich_blocks_app_) ----

fn code_key(app: &App) -> u64 {
    rd(app)
        .doc
        .nodes()
        .iter()
        .find(|n| matches!(n.kind(), crate::doc::Kind::Code { .. }))
        .expect("a code node")
        .id()
        .get()
}

#[test]
fn rich_blocks_app_code_block_is_an_editable_monospace_row() {
    let mut h = H::new("Intro.\n\n```rust\nfn a() {}\nlet b = 1;\n```\n\nAfter.\n");
    let key = code_key(&h.app);
    let view = &rd(&h.app).view;
    let spec = view.spec(view.index_of(key).unwrap()).unwrap();
    assert!(spec.is_code(), "{spec:?}");
    assert_eq!(spec.text_str(), "fn a() {}\nlet b = 1;");
    // Coloured from the highlight: the keyword `fn` has a syntax style.
    let crate::edit::RowContent::Text { runs, .. } = &spec.content else {
        unreachable!()
    };
    assert!(runs.iter().any(|(_, st)| st.syntax.is_some()), "{runs:?}");
    // A click in the block puts the caret in it.
    h.click_row(key, 30.0);
    assert_eq!(h.caret().map(|c| c.key), Some(key));
}

#[test]
fn rich_blocks_app_code_keys_edit_the_block_text() {
    let mut h = H::new("Intro.\n\n```rust\nfn a() {}\n```\n\nAfter.\n");
    let key = code_key(&h.app);
    h.set_caret(key, 4);
    h.type_text("x");
    assert_eq!(h.md(), "Intro.\n\n```rust\nfn ax() {}\n```\n\nAfter.\n");
    // Markdown input rules and escaping do not apply: `# `, `*` stay.
    h.type_text("*# ");
    assert_eq!(h.md(), "Intro.\n\n```rust\nfn ax*# () {}\n```\n\nAfter.\n");
    // Enter is a new line in the block; Tab indents to the next multiple
    // of 4.
    h.key(named(key::Named::Enter, key::Code::Enter));
    h.key(named(key::Named::Tab, key::Code::Tab));
    assert_eq!(
        h.md(),
        "Intro.\n\n```rust\nfn ax*# \n    () {}\n```\n\nAfter.\n"
    );
    // ⌘B does nothing in code; `/` does not open the menu.
    h.key(cmd("b", key::Code::KeyB));
    h.type_text("/");
    assert!(h.app.rich_slash_items().is_none());
    assert!(h.md().contains("    /() {}"));
    // Backspace deletes one character.
    h.key(named(key::Named::Backspace, key::Code::Backspace));
    assert!(h.md().contains("\n    () {}\n"));
    // One ⌘Z undoes the Backspace only; the block keeps its row.
    h.key(cmd("z", key::Code::KeyZ));
    assert_eq!(
        h.md(),
        "Intro.\n\n```rust\nfn ax*# \n    /() {}\n```\n\nAfter.\n"
    );
    assert!(rd(&h.app).view.index_of(key).is_some());
    assert_eq!(h.caret().map(|c| c.key), Some(key));
}

#[test]
fn rich_blocks_app_code_enter_twice_on_the_last_line_leaves_the_block() {
    let mut h = H::new("```\ncode\n```\n");
    let key = code_key(&h.app);
    h.set_caret(key, 4);
    h.key(named(key::Named::Enter, key::Code::Enter));
    assert_eq!(h.md(), "```\ncode\n\n```\n");
    h.key(named(key::Named::Enter, key::Code::Enter));
    // The extra line is gone and the caret is in a new paragraph after it.
    let caret = h.caret().expect("caret");
    assert_ne!(caret.key, key);
    h.type_text("next");
    assert_eq!(h.md(), "```\ncode\n```\n\nnext\n");
}

#[test]
fn rich_blocks_app_code_backspace_in_an_empty_block_makes_a_paragraph() {
    let mut h = H::new("Intro.\n\n```\nx\n```\n");
    let key = code_key(&h.app);
    h.set_caret(key, 1);
    h.key(named(key::Named::Backspace, key::Code::Backspace));
    // Empty now; Backspace at its start does not join the paragraph above.
    assert!(rd(&h.app).doc.node(NodeId(key)).is_some_and(
        |n| matches!(n.kind(), crate::doc::Kind::Code { text, .. } if text.is_empty())
    ));
    h.key(named(key::Named::Backspace, key::Code::Backspace));
    let n = rd(&h.app).doc.node(NodeId(key)).expect("same node");
    assert!(
        n.is_text(),
        "the empty block is a paragraph: {:?}",
        n.kind()
    );
    h.type_text("p");
    assert_eq!(h.md(), "Intro.\n\np\n");
}

#[test]
fn rich_blocks_app_code_arrows_leave_at_the_first_and_last_line() {
    let mut h = H::new("Above.\n\n```\none\ntwo\n```\n\nBelow.\n");
    let key = code_key(&h.app);
    let above = row_with(&h.app, "Above");
    let below = row_with(&h.app, "Below");
    h.set_caret(key, 1);
    h.key(named(key::Named::ArrowDown, key::Code::ArrowDown));
    assert_eq!(h.caret().map(|c| c.key), Some(key), "line two");
    h.key(named(key::Named::ArrowDown, key::Code::ArrowDown));
    assert_eq!(h.caret().map(|c| c.key), Some(below));
    h.key(named(key::Named::ArrowUp, key::Code::ArrowUp));
    h.key(named(key::Named::ArrowUp, key::Code::ArrowUp));
    h.key(named(key::Named::ArrowUp, key::Code::ArrowUp));
    assert_eq!(h.caret().map(|c| c.key), Some(above));
}

/// The screen point of the language button of code row `key`.
fn lang_button(h: &H, key: u64) -> Point {
    let r = rd(&h.app).view.code_box_on_screen(key).expect("code box");
    Point::new(r.x + r.width - 24.0, r.y + 14.0) + h.origin
}

fn open_lang_menu(src: &str) -> (H, u64) {
    let mut h = H::new(src);
    let key = code_key(&h.app);
    h.click_row(key, 30.0);
    std::thread::sleep(std::time::Duration::from_millis(400));
    let at = lang_button(&h, key);
    let msgs = h.click(at);
    assert!(
        msgs.iter().any(|m| matches!(m, Message::RichLangOpen)),
        "{msgs:?}"
    );
    (h, key)
}

#[test]
fn rich_blocks_app_code_lang_menu_opens_from_the_block_button() {
    let (h, key) = open_lang_menu("Intro.\n\n```rust\nfn a() {}\n```\n\nAfter.\n");
    let (query, items, selected) = h.app.rich_lang_menu().expect("menu open");
    assert_eq!(query, "");
    assert_eq!(items[0], "Plain text");
    assert_eq!(items[selected], "Rust");
    // The menu has the keys and the caret leaves (spec 6.1); Esc puts it
    // back where it was.
    assert!(h.app.key_context().rich_lang_open);
    assert!(h.app.key_context().layer_owns_keys());
    let mut h = h;
    h.key(named(key::Named::Escape, key::Code::Escape));
    assert_eq!(h.caret(), Some(pos(key, 4)));
}

#[test]
fn rich_blocks_app_code_lang_menu_filter_and_enter_set_the_language() {
    let (mut h, _) = open_lang_menu("Intro.\n\n```rust\nfn a() {}\n```\n\nAfter.\n");
    h.apply(Message::RichLangInput("py".into()));
    assert_eq!(
        h.app.rich_lang_menu().unwrap().1,
        vec!["Python".to_string()]
    );
    h.key(named(key::Named::Enter, key::Code::Enter));
    assert!(h.app.rich_lang_menu().is_none());
    assert_eq!(h.md(), "Intro.\n\n```python\nfn a() {}\n```\n\nAfter.\n");
    // The surface has the keys again and typing goes into the block.
    assert!(!h.app.key_context().rich_lang_open);
    h.type_text("x");
    assert_eq!(h.md(), "Intro.\n\n```python\nfn ax() {}\n```\n\nAfter.\n");
}

#[test]
fn rich_blocks_app_code_lang_menu_arrows_move_and_esc_closes() {
    let (mut h, _) = open_lang_menu("Intro.\n\n```rust\nfn a() {}\n```\n\nAfter.\n");
    let before = h.md();
    let (_, items, start) = h.app.rich_lang_menu().unwrap();
    h.key(named(key::Named::ArrowDown, key::Code::ArrowDown));
    assert_eq!(h.app.rich_lang_menu().unwrap().2, (start + 1) % items.len());
    h.key(named(key::Named::ArrowUp, key::Code::ArrowUp));
    h.key(named(key::Named::ArrowUp, key::Code::ArrowUp));
    assert_eq!(h.app.rich_lang_menu().unwrap().2, start - 1);
    h.key(named(key::Named::Escape, key::Code::Escape));
    assert!(h.app.rich_lang_menu().is_none());
    assert_eq!(h.md(), before);
}

#[test]
fn rich_blocks_app_code_lang_menu_plain_text_and_a_typed_language() {
    let (mut h, key) = open_lang_menu("Intro.\n\n```rust\nfn a() {}\n```\n\nAfter.\n");
    h.apply(Message::RichLangInput("純文字".into()));
    assert_eq!(
        h.app.rich_lang_menu().unwrap().1,
        vec!["Plain text".to_string()]
    );
    h.key(named(key::Named::Enter, key::Code::Enter));
    assert_eq!(h.md(), "Intro.\n\n```\nfn a() {}\n```\n\nAfter.\n");
    // A language that is not in the list is written as typed.
    std::thread::sleep(std::time::Duration::from_millis(400));
    let at = lang_button(&h, key);
    let _ = h.click(at);
    h.apply(Message::RichLangInput("zig".into()));
    assert_eq!(h.app.rich_lang_menu().unwrap().1, vec!["zig".to_string()]);
    h.key(named(key::Named::Enter, key::Code::Enter));
    assert_eq!(h.md(), "Intro.\n\n```zig\nfn a() {}\n```\n\nAfter.\n");
}

#[test]
fn rich_blocks_app_code_lang_menu_click_outside_closes_without_change() {
    let (mut h, _) = open_lang_menu("Intro.\n\n```rust\nfn a() {}\n```\n\nAfter.\n");
    let before = h.md();
    let first = rd(&h.app).doc.nodes()[0].id().get();
    std::thread::sleep(std::time::Duration::from_millis(400));
    h.click_row(first, 10.0);
    assert!(h.app.rich_lang_menu().is_none());
    assert_eq!(h.md(), before);
    assert_eq!(h.caret().map(|c| c.key), Some(first));
}

#[test]
fn rich_blocks_app_code_lang_button_only_with_the_caret_in_the_block() {
    let mut h = H::new("Intro.\n\n```rust\nfn a() {}\n```\n\nAfter.\n");
    let key = code_key(&h.app);
    // Reading: a click where the button would be opens no menu.
    let at = lang_button(&h, key);
    let msgs = h.raw(at, click_events(at));
    assert!(
        !msgs.iter().any(|m| matches!(m, Message::RichLangOpen)),
        "{msgs:?}"
    );
}

#[test]
fn rich_blocks_app_code_unedited_blocks_use_the_reader_highlight() {
    let mut h = H::new("Intro.\n\n```rust\nfn a() {}\nlet b = 1;\n```\n\nAfter.\n");
    let _ = h.pixels();
    // No second highlight on open: the row takes the reader's spans.
    assert!(rd(&h.app).code_hl.borrow().is_empty());
    let key = code_key(&h.app);
    h.set_caret(key, 2);
    h.type_text("x");
    assert_eq!(rd(&h.app).code_hl.borrow().len(), 1);
}

#[test]
fn rich_blocks_app_code_lang_button_stays_in_view() {
    let bx = Rectangle::new(Point::new(10.0, -500.0), Size::new(400.0, 900.0));
    // The box's top is scrolled out: the button stays at the surface top.
    assert_eq!(super::rich::lang_button_y(bx, 600.0), 4.0);
    // The box is in view: its top right.
    let bx = Rectangle::new(Point::new(10.0, 100.0), Size::new(400.0, 200.0));
    assert_eq!(super::rich::lang_button_y(bx, 600.0), 104.0);
    // Only the box's last 20 px are in view: the button stays at the top.
    let bx = Rectangle::new(Point::new(10.0, -180.0), Size::new(400.0, 200.0));
    assert_eq!(super::rich::lang_button_y(bx, 600.0), 4.0);
    // Near the surface bottom: the button stays above it.
    let bx = Rectangle::new(Point::new(10.0, 590.0), Size::new(400.0, 200.0));
    assert_eq!(super::rich::lang_button_y(bx, 600.0), 600.0 - 24.0 - 4.0);
}

// ---- M4 WP10: table cells (decision row 113) ----

const TABLE: &str = "Intro.\n\n| a | b |\n|---|---|\n| c | d |\n| e | f |\n";

fn table_key(app: &App) -> u64 {
    rd(app)
        .doc
        .nodes()
        .iter()
        .find(|n| matches!(n.kind(), crate::doc::Kind::Table(_)))
        .expect("a table node")
        .id()
        .get()
}

fn shift_tab() -> Event {
    press(
        Key::Named(key::Named::Tab),
        key::Code::Tab,
        Modifiers::SHIFT,
        None,
    )
}

#[test]
fn rich_blocks_app_table_is_one_text_row_of_its_cells() {
    let h = H::new(TABLE);
    let key = table_key(&h.app);
    let view = &rd(&h.app).view;
    let spec = (0..)
        .map_while(|i| view.spec(i))
        .find(|s| s.key == key)
        .expect("row");
    assert!(spec.is_text(), "a table is a text row");
    assert_eq!(spec.table_cols(), Some(2));
    assert_eq!(spec.text_str(), "a\tb\tc\td\te\tf");
    // The header is bold, the body is not.
    assert!(spec.style_at(1).is_some_and(|s| s.bold));
    assert!(spec.style_at(5).is_some_and(|s| !s.bold));
}

#[test]
fn rich_blocks_app_table_click_puts_the_caret_in_the_cell() {
    let mut h = H::new(TABLE);
    let key = table_key(&h.app);
    let r = h.row_rect(key);
    // The middle row's right cell holds "d".
    h.click(Point::new(r.x + r.width * 0.75, r.y + r.height * 0.5));
    let caret = h.caret().expect("caret");
    assert_eq!(caret.key, key);
    assert!((6..=7).contains(&caret.byte), "caret in d: {caret:?}");
    let ts = rd(&h.app).doc.table_selection().expect("table selection");
    assert_eq!(ts.cell, crate::doc::CellPos { row: 1, col: 1 });
}

#[test]
fn rich_blocks_app_table_typing_rewrites_only_its_row() {
    let mut h = H::new(TABLE);
    let key = table_key(&h.app);
    let r = h.row_rect(key);
    h.click(Point::new(r.x + r.width * 0.75, r.y + r.height * 0.5));
    h.set_caret(key, 7);
    h.type_text("X");
    let md = h.md();
    let lines: Vec<&str> = md.lines().collect();
    assert_eq!(lines[2], "| a | b |");
    assert_eq!(lines[3], "|---|---|");
    assert!(lines[4].contains("dX"), "{md}");
    assert_eq!(lines[5], "| e | f |");
    assert_eq!(h.caret(), Some(pos(key, 8)));
    // Backspace stays in the cell.
    h.key(named(key::Named::Backspace, key::Code::Backspace));
    assert_eq!(h.md().lines().nth(4), Some("| c | d |"));
}

#[test]
fn rich_blocks_app_table_backspace_at_a_cell_start_does_nothing() {
    let mut h = H::new(TABLE);
    let key = table_key(&h.app);
    let before = h.md();
    h.set_caret(key, 6);
    h.key(named(key::Named::Backspace, key::Code::Backspace));
    assert_eq!(h.md(), before);
    assert_eq!(h.caret(), Some(pos(key, 6)));
}

#[test]
fn rich_blocks_app_table_tab_and_shift_tab_move_between_cells() {
    let mut h = H::new(TABLE);
    let key = table_key(&h.app);
    h.set_caret(key, 4);
    h.key(named(key::Named::Tab, key::Code::Tab));
    assert_eq!(h.caret(), Some(pos(key, 7)));
    h.key(shift_tab());
    assert_eq!(h.caret(), Some(pos(key, 5)));
    h.type_text("Y");
    assert_eq!(h.md().lines().nth(4), Some("| cY | d |"));
}

#[test]
fn rich_blocks_app_table_tab_in_the_last_cell_adds_a_row() {
    let mut h = H::new(TABLE);
    let key = table_key(&h.app);
    h.set_caret(key, 11);
    h.key(named(key::Named::Tab, key::Code::Tab));
    h.type_text("g");
    let md = h.md();
    let lines: Vec<&str> = md.lines().collect();
    assert_eq!(lines.len(), 7, "{md}");
    assert!(lines[6].starts_with("| g"), "{md}");
    assert_eq!(
        &lines[2..6],
        &["| a | b |", "|---|---|", "| c | d |", "| e | f |"]
    );
}

#[test]
fn rich_blocks_app_table_enter_moves_down_and_adds_a_row_at_the_end() {
    let mut h = H::new(TABLE);
    let key = table_key(&h.app);
    h.set_caret(key, 3);
    h.key(named(key::Named::Enter, key::Code::Enter));
    assert_eq!(h.caret(), Some(pos(key, 7)));
    h.key(named(key::Named::Enter, key::Code::Enter));
    assert_eq!(h.caret(), Some(pos(key, 11)));
    h.key(named(key::Named::Enter, key::Code::Enter));
    h.type_text("h");
    let md = h.md();
    let last = md.lines().last().expect("a line");
    assert!(last.contains('h') && !last.starts_with("| h"), "{md}");
}

#[test]
fn rich_blocks_app_table_arrows_cross_cells() {
    let mut h = H::new(TABLE);
    let key = table_key(&h.app);
    h.set_caret(key, 5);
    h.key(named(key::Named::ArrowRight, key::Code::ArrowRight));
    assert_eq!(h.caret(), Some(pos(key, 6)));
    h.key(named(key::Named::ArrowLeft, key::Code::ArrowLeft));
    assert_eq!(h.caret(), Some(pos(key, 5)));
    // Down goes to the cell below in the same column, up to the one above.
    h.key(named(key::Named::ArrowDown, key::Code::ArrowDown));
    let c = h.caret().expect("caret");
    assert!((8..=9).contains(&c.byte), "{c:?}");
    h.key(named(key::Named::ArrowUp, key::Code::ArrowUp));
    h.key(named(key::Named::ArrowUp, key::Code::ArrowUp));
    let c = h.caret().expect("caret");
    assert_eq!(c.key, key);
    assert!(c.byte <= 1, "{c:?}");
}

#[test]
fn rich_blocks_app_table_bold_in_a_cell() {
    let mut h = H::new(TABLE);
    let key = table_key(&h.app);
    h.set_caret(key, 7);
    h.key(press(
        Key::Named(key::Named::ArrowLeft),
        key::Code::ArrowLeft,
        Modifiers::SHIFT,
        None,
    ));
    h.key(cmd("b", key::Code::KeyB));
    assert_eq!(h.md().lines().nth(4), Some("| c | **d** |"));
}

#[test]
fn rich_blocks_app_table_undo_restores_the_cell() {
    let mut h = H::new(TABLE);
    let key = table_key(&h.app);
    h.set_caret(key, 9);
    h.type_text("zz");
    h.key(cmd("z", key::Code::KeyZ));
    assert_eq!(h.md(), TABLE);
}

fn table_menu_message(h: &mut H, label: &str) -> Option<Message> {
    let key = table_key(&h.app);
    let r = h.row_rect(key);
    let at = Point::new(r.x + r.width * 0.75, r.y + r.height * 0.5);
    h.click(at);
    std::thread::sleep(std::time::Duration::from_millis(400));
    h.right_click(at);
    let ctx = h.app.context_menu.as_ref().expect("context menu open");
    let m = ctx.entries.iter().find_map(|e| match e {
        context_menu::MenuEntry::Item {
            label: l, message, ..
        } if l == label => message.clone(),
        _ => None,
    });
    // As `choose_context_menu_item` does: the menu closes, then the item runs.
    h.app.context_menu = None;
    m
}

#[test]
fn rich_blocks_app_table_context_menu_has_the_table_items() {
    let mut h = H::new(TABLE);
    for label in [
        "Insert row above",
        "Insert row below",
        "Insert column left",
        "Insert column right",
        "Delete row",
        "Delete column",
        "Delete table",
    ] {
        assert!(table_menu_message(&mut h, label).is_some(), "{label}");
        h.apply(Message::ContextMenuClose);
    }
    // Not on a paragraph.
    let intro = row_with(&h.app, "Intro");
    let r = h.row_rect(intro);
    let at = Point::new(r.x + 12.0, r.y + 8.0);
    h.click(at);
    std::thread::sleep(std::time::Duration::from_millis(400));
    h.right_click(at);
    let ctx = h.app.context_menu.as_ref().expect("context menu open");
    assert!(!ctx.entries.iter().any(
        |e| matches!(e, context_menu::MenuEntry::Item { label, .. } if label == "Delete row")
    ));
}

#[test]
fn rich_blocks_app_table_context_menu_row_and_column_items() {
    let mut h = H::new(TABLE);
    let m = table_menu_message(&mut h, "Insert row below").expect("item");
    h.apply(m);
    let md = h.md();
    let lines: Vec<&str> = md.lines().collect();
    assert_eq!(lines.len(), 7, "{md}");
    assert_eq!(lines[4], "| c | d |");
    assert_eq!(lines[6], "| e | f |");
    // The caret is in the new row, same column.
    h.type_text("n");
    let md = h.md();
    let row = md.lines().nth(5).expect("new row");
    assert!(row.contains('n') && !row.starts_with("| n"), "{md}");

    let mut h = H::new(TABLE);
    let m = table_menu_message(&mut h, "Delete column").expect("item");
    h.apply(m);
    let md = h.md();
    assert!(
        !md.contains('b') && !md.contains('d') && !md.contains('f'),
        "{md}"
    );
    assert!(
        md.contains('a') && md.contains('c') && md.contains('e'),
        "{md}"
    );

    let mut h = H::new(TABLE);
    let m = table_menu_message(&mut h, "Delete row").expect("item");
    h.apply(m);
    assert_eq!(h.md(), "Intro.\n\n| a | b |\n|---|---|\n| e | f |\n");

    let mut h = H::new(TABLE);
    let m = table_menu_message(&mut h, "Delete table").expect("item");
    h.apply(m);
    let md = h.md();
    assert!(md.starts_with("Intro.\n") && !md.contains('|'), "{md:?}");
}

#[test]
fn rich_blocks_app_table_shift_selection_stays_in_the_cell() {
    let mut h = H::new(TABLE);
    let key = table_key(&h.app);
    h.set_caret(key, 6);
    let shift_right = || {
        press(
            Key::Named(key::Named::ArrowRight),
            key::Code::ArrowRight,
            Modifiers::SHIFT,
            None,
        )
    };
    h.key(shift_right());
    h.key(shift_right());
    h.key(shift_right());
    assert_eq!(rd(&h.app).view.selection_text().as_deref(), Some("d"));
    h.type_text("Q");
    assert_eq!(h.md().lines().nth(4), Some("| c | Q |"));
}

#[test]
fn rich_blocks_app_table_copy_text_keeps_the_rows() {
    let h = H::new(TABLE);
    let key = table_key(&h.app);
    h.select(pos(key, 0), pos(key, 11));
    assert_eq!(
        rd(&h.app).view.selection_text().as_deref(),
        Some("a\tb\nc\td\ne\tf")
    );
}

#[test]
fn rich_blocks_app_table_select_all_then_type_or_delete() {
    for (ev, want) in [
        (ch("x", key::Code::KeyX), "x\n"),
        (named(key::Named::Backspace, key::Code::Backspace), ""),
    ] {
        let mut h = H::new(TABLE);
        let key = table_key(&h.app);
        h.set_caret(key, 3);
        h.key(cmd("a", key::Code::KeyA));
        h.key(cmd("c", key::Code::KeyC));
        h.key(ev);
        let md = h.md();
        assert!(!md.contains('|'), "{md:?}");
        assert!(md.trim() == want.trim(), "{md:?}");
    }
}

#[test]
fn rich_blocks_app_table_range_from_a_paragraph_into_the_table() {
    // A range that ends in a table takes the whole table (the drawn
    // selection, the edit and the clipboard agree).
    use crate::edit::Target;
    for (ev, want) in [
        (named(key::Named::Backspace, key::Code::Backspace), "Int\n"),
        (ch("x", key::Code::KeyX), "Intx\n"),
        (cmd("x", key::Code::KeyX), "Int\n"),
        (cmd("c", key::Code::KeyC), TABLE),
    ] {
        let mut h = H::new(TABLE);
        let intro = row_with(&h.app, "Intro");
        let table = table_key(&h.app);
        h.set_caret(intro, 3);
        h.key(press(
            Key::Named(key::Named::ArrowDown),
            key::Code::ArrowDown,
            Modifiers::SHIFT,
            None,
        ));
        let len = rd(&h.app).view.row_text(table).len();
        assert_eq!(
            rd(&h.app).view.target(),
            Some(Target::Range {
                start: pos(intro, 3),
                end: pos(table, len),
            }),
            "the selection takes the whole table"
        );
        h.key(ev.clone());
        assert_eq!(h.md(), want);
        if want != TABLE {
            h.key(cmd("z", key::Code::KeyZ));
            assert_eq!(h.md(), TABLE, "one undo");
        }
        if matches!(&ev, Event::Keyboard(keyboard::Event::KeyPressed { modifiers, .. }) if modifiers.command())
        {
            let copied = h
                .app
                .rich_copied_markdown()
                .unwrap_or_else(|| panic!("nothing copied ({want:?})"));
            assert!(copied.starts_with("ro.\n"), "{copied:?}");
            assert!(copied.contains("| e | f |"), "{copied:?}");
        }
    }
}

#[test]
fn rich_blocks_app_table_slash_in_a_cell_opens_no_menu() {
    // A one-cell table: its row's text is the "/" alone.
    let mut h = H::new("Intro.\n\n|  |\n|---|\n");
    let key = table_key(&h.app);
    h.set_caret(key, 0);
    h.type_text("/");
    assert!(h.app.rich_slash_items().is_none());
    assert_eq!(rd(&h.app).view.row_text(key), "/");
}

// ---- M4 WP10: diagram and math source editor (decision row 114) ----

const MATH: &str = "Intro.\n\n$$\nx^2\n$$\n\nEnd.\n";

fn diagram_key(app: &App) -> u64 {
    rd(app)
        .doc
        .nodes()
        .iter()
        .find(|n| matches!(n.kind(), crate::doc::Kind::Diagram { .. }))
        .expect("a diagram node")
        .id()
        .get()
}

/// Clicks the middle of embedded row `key`.
fn click_embed(h: &mut H, key: u64) {
    let r = h.row_rect(key);
    h.click(Point::new(r.x + r.width * 0.5, r.y + r.height * 0.5));
}

/// Clicks into the open source editor (the bottom of the block's row),
/// after a layout so the row has its new height.
fn click_src_field(h: &mut H, key: u64) {
    let _ = h.raw(Point::ORIGIN, vec![]);
    std::thread::sleep(std::time::Duration::from_millis(400));
    let r = h.row_rect(key);
    h.click(Point::new(r.x + r.width * 0.5, r.y + r.height - 14.0));
}

fn src_flush(h: &mut H) {
    let (_, _, _, gen) = h.app.rich_src_state().expect("editor open");
    h.apply(Message::RichSrcFlush(gen));
}

#[test]
fn rich_blocks_app_diagram_click_on_math_opens_the_source_editor() {
    let mut h = H::new(MATH);
    let key = diagram_key(&h.app);
    click_embed(&mut h, key);
    let (node, text, error, _) = h.app.rich_src_state().expect("editor open");
    assert_eq!(node, key);
    assert_eq!(text, "x^2");
    assert!(error.is_none());
    assert!(h.app.key_context().rich_src_open);
}

#[test]
fn rich_blocks_app_diagram_typing_writes_after_the_timer_and_undoes() {
    let mut h = H::new(MATH);
    let key = diagram_key(&h.app);
    click_embed(&mut h, key);
    click_src_field(&mut h, key);
    assert!(
        h.app.rich_src_state().is_some(),
        "a click in the field keeps it open"
    );
    h.type_text("+1");
    assert_eq!(h.app.rich_src_state().unwrap().1, "x^2+1");
    // The document waits for the preview timer.
    assert_eq!(h.md(), MATH);
    src_flush(&mut h);
    assert_eq!(h.md(), "Intro.\n\n$$\nx^2+1\n$$\n\nEnd.\n");
    h.key(cmd("z", key::Code::KeyZ));
    assert_eq!(h.md(), MATH);
    assert_eq!(h.app.rich_src_state().unwrap().1, "x^2");
    h.key(press(
        Key::Character("z".into()),
        key::Code::KeyZ,
        Modifiers::COMMAND | Modifiers::SHIFT,
        None,
    ));
    assert_eq!(h.app.rich_src_state().unwrap().1, "x^2+1");
}

#[test]
fn rich_blocks_app_diagram_esc_commits_and_closes() {
    let mut h = H::new(MATH);
    let key = diagram_key(&h.app);
    click_embed(&mut h, key);
    click_src_field(&mut h, key);
    h.type_text("y");
    h.key(named(key::Named::Escape, key::Code::Escape));
    assert!(h.app.rich_src_state().is_none());
    assert!(!h.app.key_context().rich_src_open);
    assert_eq!(h.md(), "Intro.\n\n$$\nx^2y\n$$\n\nEnd.\n");
}

#[test]
fn rich_blocks_app_diagram_click_outside_commits_and_closes() {
    let mut h = H::new(MATH);
    let key = diagram_key(&h.app);
    click_embed(&mut h, key);
    click_src_field(&mut h, key);
    h.type_text("z");
    std::thread::sleep(std::time::Duration::from_millis(400));
    let end = row_with(&h.app, "End");
    h.click_row(end, 10.0);
    assert!(h.app.rich_src_state().is_none());
    assert!(h.md().contains("x^2z"));
}

#[test]
fn rich_blocks_app_diagram_math_that_does_not_read_back_stays_in_the_field() {
    let mut h = H::new(MATH);
    let key = diagram_key(&h.app);
    click_embed(&mut h, key);
    click_src_field(&mut h, key);
    h.type_text("$$");
    src_flush(&mut h);
    assert_eq!(h.md(), MATH);
    let (_, text, error, _) = h.app.rich_src_state().expect("still open");
    assert_eq!(text, "x^2$$");
    assert!(error.is_some());
}

#[test]
fn rich_blocks_app_diagram_render_error_keeps_the_last_good_preview() {
    let src = "Intro.\n\n```mermaid\ngraph TD; A-->B\n```\n\nEnd.\n";
    let mut h = H::new(src);
    let key = diagram_key(&h.app);
    let first = h
        .app
        .rich_embed_blocks(key)
        .and_then(|b| {
            b.iter().find_map(|(_, b)| match b {
                crate::ast::Block::Diagram { hash, .. } => Some(*hash),
                _ => None,
            })
        })
        .expect("a diagram hash");
    // A click on a drawn diagram sends this.
    h.apply(Message::DiagramZoom(first));
    assert_eq!(h.app.rich_src_state().map(|s| s.0), Some(key));
    click_src_field(&mut h, key);
    h.type_text(" bad");
    src_flush(&mut h);
    assert!(h.md().contains("A-->B bad"));
    let now = h
        .app
        .rich_embed_blocks(key)
        .and_then(|b| {
            b.iter().find_map(|(_, b)| match b {
                crate::ast::Block::Diagram { hash, .. } => Some(*hash),
                _ => None,
            })
        })
        .unwrap();
    assert_ne!(now, first);
    h.apply(Message::DiagramRendered {
        hash: now,
        theme_id: h.app.diagram_theme_id,
        result: Err("Parse error on line 1".into()),
    });
    let (_, _, error, _) = h.app.rich_src_state().expect("open");
    assert_eq!(error.as_deref(), Some("Parse error on line 1"));
    assert_eq!(h.app.rich_src_preview_hash(), Some(first));
}

#[test]
fn rich_blocks_app_diagram_opaque_block_opens_on_double_click() {
    let src = "Intro.\n\n<div>\nhi\n</div>\n\nEnd.\n";
    let mut h = H::new(src);
    let key = rd(&h.app)
        .doc
        .nodes()
        .iter()
        .find(|n| matches!(n.kind(), crate::doc::Kind::Opaque))
        .expect("an opaque node")
        .id()
        .get();
    let r = h.row_rect(key);
    let at = Point::new(r.x + 10.0, r.y + r.height * 0.5);
    h.click(at);
    assert!(
        h.app.rich_src_state().is_none(),
        "one click does not open it"
    );
    h.click(at);
    let (node, text, _, _) = h.app.rich_src_state().expect("open on a double click");
    assert_eq!(node, key);
    assert_eq!(text, "<div>\nhi\n</div>");
    h.key(named(key::Named::Escape, key::Code::Escape));
    assert_eq!(h.md(), src);
}

// ---- M4 WP10: image paste and drop (decision rows 115, 129) ----

/// A document `doc.md` in a new folder of its own, opened in the surface.
fn image_doc(tag: &str, source: &str) -> (H, PathBuf) {
    let dir = std::env::temp_dir()
        .canonicalize()
        .unwrap()
        .join(format!("rmdv-img-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("doc.md");
    std::fs::write(&path, source).unwrap();
    let mut app = App::default();
    app.rich.enabled = true;
    let _ = app.update(Message::FileLoaded(Ok((path, source.to_string()))));
    (H::with(app), dir)
}

fn fake_png() -> Option<Vec<u8>> {
    Some(b"\x89PNG fake".to_vec())
}

fn assets(dir: &Path) -> Vec<String> {
    let mut v: Vec<String> = std::fs::read_dir(dir.join("assets"))
        .map(|r| {
            r.filter_map(|e| e.ok())
                .map(|e| e.file_name().to_string_lossy().into_owned())
                .collect()
        })
        .unwrap_or_default();
    v.sort();
    v
}

#[test]
fn rich_blocks_app_image_paste_saves_the_png_and_inserts_it() {
    let (mut h, dir) = image_doc("paste", "Intro.\n\nEnd.\n");
    h.app.rich.clipboard_image = fake_png;
    let intro = row_with(&h.app, "Intro");
    h.click_row(intro, 400.0);
    h.key(cmd("v", key::Code::KeyV));
    let files = assets(&dir);
    assert_eq!(files.len(), 1, "{files:?}");
    assert!(files[0].starts_with("image-") && files[0].ends_with(".png"));
    assert_eq!(
        std::fs::read(dir.join("assets").join(&files[0])).unwrap(),
        b"\x89PNG fake"
    );
    let md = h.md();
    assert_eq!(md, format!("Intro.\n\n![](assets/{})\n\nEnd.\n", files[0]));
    // A second paste in the same second gets a new name.
    h.key(cmd("v", key::Code::KeyV));
    assert_eq!(assets(&dir).len(), 2);
}

#[test]
fn rich_blocks_app_image_paste_of_text_stays_text() {
    let (mut h, dir) = image_doc("text", "Intro.\n\nEnd.\n");
    h.app.rich.clipboard_image = fake_png;
    h.clip = Clip(Some(" more".into()));
    let intro = row_with(&h.app, "Intro");
    h.click_row(intro, 400.0);
    h.key(cmd("v", key::Code::KeyV));
    assert_eq!(h.md(), "Intro. more\n\nEnd.\n");
    assert!(assets(&dir).is_empty());
}

#[test]
fn rich_blocks_app_image_drop_inside_the_folder_links_in_place() {
    let (mut h, dir) = image_doc("in", "Intro.\n\nEnd.\n");
    std::fs::create_dir_all(dir.join("pics")).unwrap();
    std::fs::write(dir.join("pics/a.png"), b"x").unwrap();
    let intro = row_with(&h.app, "Intro");
    h.click_row(intro, 400.0);
    h.apply(Message::FileDropped(dir.join("pics/a.png")));
    assert_eq!(h.md(), "Intro.\n\n![](pics/a.png)\n\nEnd.\n");
    assert!(assets(&dir).is_empty());
    assert!(!h.app.drop_hover);
}

#[test]
fn rich_blocks_app_image_drop_from_elsewhere_copies_into_assets() {
    let (mut h, dir) = image_doc("out", "Intro.\n\nEnd.\n");
    let (_, other) = image_doc("out-src", "x\n");
    std::fs::write(other.join("b.jpg"), b"jpeg").unwrap();
    let intro = row_with(&h.app, "Intro");
    h.click_row(intro, 400.0);
    h.apply(Message::FileDropped(other.join("b.jpg")));
    assert_eq!(h.md(), "Intro.\n\n![](assets/b.jpg)\n\nEnd.\n");
    assert_eq!(std::fs::read(dir.join("assets/b.jpg")).unwrap(), b"jpeg");
}

#[test]
fn rich_blocks_app_image_drop_of_a_markdown_file_does_not_edit() {
    let (mut h, dir) = image_doc("md", "Intro.\n\nEnd.\n");
    std::fs::write(dir.join("other.md"), "# Other\n").unwrap();
    let intro = row_with(&h.app, "Intro");
    h.click_row(intro, 400.0);
    h.apply(Message::FileDropped(dir.join("other.md")));
    assert_eq!(h.md(), "Intro.\n\nEnd.\n");
    assert!(assets(&dir).is_empty());
}

// ---- M4 WP10: `/` menu Table, Math and Mermaid (brief item 5) ----

/// Opens the `/` menu on a new empty row after "Top", types `query`
/// and presses Enter.
fn slash_pick(query: &str) -> H {
    let mut h = H::new("Top\n");
    let k_top = row_with(&h.app, "Top");
    h.click_row(k_top, 200.0);
    h.key(named(key::Named::Enter, key::Code::Enter));
    h.key(ch("/", key::Code::Slash));
    h.type_text(query);
    h.key(named(key::Named::Enter, key::Code::Enter));
    assert!(h.app.rich_slash_items().is_none());
    h
}

#[test]
fn rich_blocks_app_slash_menu_lists_table_math_and_mermaid() {
    use crate::edit::BlockKind;
    let mut h = H::new("Top\n");
    let k_top = row_with(&h.app, "Top");
    h.click_row(k_top, 200.0);
    h.key(named(key::Named::Enter, key::Code::Enter));
    h.key(ch("/", key::Code::Slash));
    let (items, _) = h.app.rich_slash_items().unwrap();
    let tail: Vec<_> = items[items.len() - 5..].to_vec();
    assert_eq!(
        tail,
        vec![
            BlockKind::Code,
            BlockKind::Table,
            BlockKind::Divider,
            BlockKind::Math,
            BlockKind::Mermaid
        ]
    );
    for k in [BlockKind::Table, BlockKind::Math, BlockKind::Mermaid] {
        assert!(k.label().is_ascii());
    }
    h.type_text("表格");
    assert_eq!(h.app.rich_slash_items().unwrap().0, vec![BlockKind::Table]);
}

#[test]
fn rich_blocks_app_slash_table_inserts_a_table_with_the_caret_in_it() {
    let mut h = slash_pick("table");
    assert_eq!(h.md(), "Top\n\n|  |  |\n| --- | --- |\n|  |  |\n");
    assert!(rd(&h.app).doc.table_selection().is_some());
    h.type_text("a");
    assert!(h.md().starts_with("Top\n\n| a |"), "{}", h.md());
    // One ⌘Z takes the table away again.
    h.key(cmd("z", key::Code::KeyZ));
    h.key(cmd("z", key::Code::KeyZ));
    assert!(!h.md().contains('|'));
}

#[test]
fn rich_blocks_app_slash_math_inserts_math_and_opens_its_editor() {
    let h = slash_pick("math");
    let key = diagram_key(&h.app);
    let (node, text, _, _) = h.app.rich_src_state().expect("the source editor opens");
    assert_eq!(node, key);
    assert_eq!(text, "E = mc^2");
    assert_eq!(h.md(), "Top\n\n$$\nE = mc^2\n$$\n");
}

#[test]
fn rich_blocks_app_slash_mermaid_inserts_a_diagram_and_opens_its_editor() {
    let mut h = slash_pick("mermaid");
    let key = diagram_key(&h.app);
    assert_eq!(h.app.rich_src_state().map(|s| s.0), Some(key));
    click_src_field(&mut h, key);
    h.type_text("graph TD; A-->B");
    src_flush(&mut h);
    assert_eq!(h.md(), "Top\n\n```mermaid\ngraph TD; A-->B\n```\n");
}

// ---- M4 WP10: selection, ⌥↑↓ and the drag handle over rich blocks (§4.5) ----

const BLOCKS: &str = "Intro.\n\n```rust\nfn a() {}\n```\n\n| a | b |\n|---|---|\n| c | d |\n\n$$\nx^2\n$$\n\n![](p.png)\n\nEnd.\n";

fn kind_key(app: &App, f: impl Fn(&crate::doc::Kind) -> bool) -> u64 {
    rd(app)
        .doc
        .nodes()
        .iter()
        .find(|n| f(n.kind()))
        .expect("a node of that kind")
        .id()
        .get()
}

fn alt_arrow(h: &mut H, up: bool) {
    let (k, c) = if up {
        (key::Named::ArrowUp, key::Code::ArrowUp)
    } else {
        (key::Named::ArrowDown, key::Code::ArrowDown)
    };
    h.key(press(Key::Named(k), c, Modifiers::ALT, None));
}

/// Drags the handle of row `key` to the top half of row `onto`.
fn drag_handle(h: &mut H, key: u64, onto: u64) {
    let _ = h.raw(Point::ORIGIN, vec![]);
    let r = {
        let inner = rd(&h.app).view.0.borrow();
        let i = inner.find(key).expect("row");
        inner.handle_rect(i).expect("a handle")
    };
    let at = Point::new(r.x + r.width * 0.5, r.y + r.height * 0.5) + h.origin;
    let to_r = h.row_rect(onto);
    let to = Point::new(to_r.x + 20.0, to_r.y + 2.0);
    let msgs = h.raw(at, vec![moved(at), LEFT_DOWN]);
    for m in msgs {
        h.apply(m);
    }
    let mid = Point::new(at.x, (at.y + to.y) * 0.5);
    for p in [mid, to] {
        let msgs = h.raw(p, vec![moved(p)]);
        for m in msgs {
            h.apply(m);
        }
    }
    let msgs = h.raw(to, vec![LEFT_UP]);
    for m in msgs {
        h.apply(m);
    }
}

#[test]
fn rich_blocks_app_select_across_rich_blocks_backspace_and_typing() {
    for (ev, want) in [
        (
            named(key::Named::Backspace, key::Code::Backspace),
            "Intd.\n",
        ),
        (ch("x", key::Code::KeyX), "Intxd.\n"),
    ] {
        let mut h = H::new(BLOCKS);
        let intro = row_with(&h.app, "Intro");
        let end = row_with(&h.app, "End");
        h.click_row(intro, 4.0);
        h.select(pos(intro, 3), pos(end, 2));
        use crate::edit::Target;
        h.key(ev);
        assert_eq!(h.md(), want);
        h.key(cmd("z", key::Code::KeyZ));
        assert_eq!(h.md(), BLOCKS, "one undo step per edit");
        assert_eq!(
            rd(&h.app).view.target(),
            Some(Target::Range {
                start: pos(intro, 3),
                end: pos(end, 2),
            }),
            "the undo puts the selection back"
        );
    }
}

#[test]
fn rich_blocks_app_alt_arrows_move_code_and_table_blocks() {
    let mut h = H::new(BLOCKS);
    let code = kind_key(&h.app, |k| matches!(k, crate::doc::Kind::Code { .. }));
    h.set_caret(code, 2);
    alt_arrow(&mut h, false);
    let md = h.md();
    assert!(
        md.find("| a |").unwrap() < md.find("```rust").unwrap(),
        "{md:?}"
    );
    assert!(md.contains("fn a() {}"));
    // The caret stays in the moved code block.
    assert_eq!(h.caret().map(|c| c.key), Some(code));
    alt_arrow(&mut h, true);
    assert_eq!(h.md(), BLOCKS);
    // In a table cell.
    let table = kind_key(&h.app, |k| matches!(k, crate::doc::Kind::Table(_)));
    let table_row = row_with(&h.app, "a\tb");
    h.click_row(table_row, 30.0);
    assert!(rd(&h.app).doc.table_selection().is_some());
    alt_arrow(&mut h, true);
    let md = h.md();
    assert!(
        md.find("| a |").unwrap() < md.find("```rust").unwrap(),
        "{md:?}"
    );
    assert_eq!(h.caret().map(|c| c.key), Some(table));
}

#[test]
fn rich_blocks_app_image_block_selection_moves_and_deletes() {
    let mut h = H::new(BLOCKS);
    let intro = row_with(&h.app, "Intro");
    h.click_row(intro, 4.0);
    let image = kind_key(&h.app, |k| matches!(k, crate::doc::Kind::Image { .. }));
    click_embed(&mut h, image);
    alt_arrow(&mut h, true);
    let md = h.md();
    assert!(
        md.find("![](p.png)").unwrap() < md.find("$$").unwrap(),
        "{md:?}"
    );
    h.key(named(key::Named::Backspace, key::Code::Backspace));
    assert!(!h.md().contains("p.png"));
}

#[test]
fn rich_blocks_app_drag_handle_moves_rich_blocks() {
    for (name, f) in [
        (
            "code",
            (|k: &crate::doc::Kind| matches!(k, crate::doc::Kind::Code { .. }))
                as fn(&crate::doc::Kind) -> bool,
        ),
        ("table", |k| matches!(k, crate::doc::Kind::Table(_))),
        ("math", |k| matches!(k, crate::doc::Kind::Diagram { .. })),
        ("image", |k| matches!(k, crate::doc::Kind::Image { .. })),
    ] {
        let mut h = H::new(BLOCKS);
        let intro = row_with(&h.app, "Intro");
        h.click_row(intro, 4.0);
        let key = kind_key(&h.app, f);
        drag_handle(&mut h, key, intro);
        let md = h.md();
        assert!(!md.starts_with("Intro."), "{name}: {md:?}");
        assert!(md.contains("\n\nIntro.\n\n"), "{name}: {md:?}");
        assert_eq!(md.len(), BLOCKS.len(), "{name}: nothing lost: {md:?}");
    }
}

// ---- M4 WP10 review r1 ----

fn opaque_key(app: &App) -> u64 {
    kind_key(app, |k| matches!(k, crate::doc::Kind::Opaque))
}

fn open_opaque(h: &mut H, key: u64) {
    let r = h.row_rect(key);
    let at = Point::new(r.x + 10.0, r.y + r.height * 0.5);
    h.click(at);
    h.click(at);
    assert_eq!(
        h.app.rich_src_state().map(|s| s.0),
        Some(key),
        "editor open"
    );
}

fn src_replace_all(h: &mut H, text: &str) {
    use iced::widget::text_editor::{Action as TA, Edit as TE};
    h.apply(Message::RichSrcAction(TA::SelectAll));
    h.apply(Message::RichSrcAction(TA::Edit(TE::Paste(
        std::sync::Arc::new(text.to_string()),
    ))));
}

/// Review r1 #1: an editor's draft never reaches another document.
#[test]
fn rich_blocks_app_src_draft_stays_with_its_document() {
    let a = "Intro.\n\n<div>\nA\n</div>\n\nEnd.\n";
    let b = "Intro.\n\n<div>\nB\n</div>\n\nEnd.\n";
    let (mut h, dir) = image_doc("src-nav", a);
    let b_path = dir.join("b.md");
    std::fs::write(&b_path, b).unwrap();
    // Another document loads while the draft is open.
    let key = opaque_key(&h.app);
    open_opaque(&mut h, key);
    src_replace_all(&mut h, "<div>\nA2\n</div>");
    h.apply(Message::FileLoaded(Ok((b_path.clone(), b.into()))));
    // Lead-approved edit (orch msg bf4ccad6, review r3 #1): the read that
    // lands commits the draft to its own document, which then blocks the
    // load; B gets nothing of it.
    assert_eq!(h.app.file.as_deref(), Some(dir.join("doc.md").as_path()));
    assert_eq!(h.md(), "Intro.\n\n<div>\nA2\n</div>\n\nEnd.\n");
    assert!(h.app.dirty);
    assert_eq!(std::fs::read_to_string(&b_path).unwrap(), b, "B on disk");
    // Opening a file from the sidebar commits the draft first, so the
    // unsaved-edits guard sees it and keeps the document.
    let (mut h, dir) = image_doc("src-nav2", a);
    let b_path = dir.join("b.md");
    std::fs::write(&b_path, b).unwrap();
    let key = opaque_key(&h.app);
    open_opaque(&mut h, key);
    src_replace_all(&mut h, "<div>\nA2\n</div>");
    h.apply(Message::Open(b_path));
    assert!(h.app.rich_src_state().is_none());
    assert_eq!(h.md(), "Intro.\n\n<div>\nA2\n</div>\n\nEnd.\n");
    assert!(h.app.dirty);
    assert_eq!(h.app.file.as_deref(), Some(dir.join("doc.md").as_path()));
}

/// Review r1 #1: a preview timer of an editor that closed does not
/// flush the next editor.
#[test]
fn rich_blocks_app_src_old_timer_does_not_flush_a_new_editor() {
    let mut h = H::new(MATH);
    let key = diagram_key(&h.app);
    click_embed(&mut h, key);
    click_src_field(&mut h, key);
    h.type_text("y");
    let (_, _, _, old) = h.app.rich_src_state().unwrap();
    h.key(named(key::Named::Escape, key::Code::Escape));
    let after_first = h.md();
    click_embed(&mut h, key);
    click_src_field(&mut h, key);
    h.type_text("z");
    h.apply(Message::RichSrcFlush(old));
    assert_eq!(h.md(), after_first);
}

/// Review r1 #5: a click on the second of two identical diagrams edits
/// the second.
#[test]
fn rich_blocks_app_diagram_click_edits_the_clicked_copy() {
    let fence = "```mermaid\ngraph TD; A-->B\n```\n";
    let src = format!("{fence}\nOne.\n\n{fence}\nTwo.\n\n{fence}");
    let src = src.as_str();
    let mut h = H::new(src);
    let keys: Vec<u64> = rd(&h.app)
        .doc
        .nodes()
        .iter()
        .filter(|n| matches!(n.kind(), crate::doc::Kind::Diagram { .. }))
        .map(|n| n.id().get())
        .collect();
    assert_eq!(keys.len(), 3);
    for &k in &keys {
        let hash = h
            .app
            .rich_embed_blocks(k)
            .and_then(|b| {
                b.iter().find_map(|(_, b)| match b {
                    crate::ast::Block::Diagram { hash, .. } => Some(*hash),
                    _ => None,
                })
            })
            .expect("a diagram hash");
        let theme = h.app.diagram_theme_id;
        h.app.diagram_cache.put(
            (hash, theme),
            crate::diagram::DiagramState::Ready {
                inline: iced::widget::image::Handle::from_rgba(4, 4, vec![128; 64]),
                source_bytes: std::sync::Arc::new(Vec::new()),
                device_w: 4,
            },
        );
    }
    // Each copy opens its own editor (the hashes are equal).
    for &k in &keys {
        let _ = h.raw(Point::ORIGIN, vec![]);
        std::thread::sleep(std::time::Duration::from_millis(400));
        click_embed(&mut h, k);
        assert_eq!(h.app.rich_src_state().map(|s| s.0), Some(k));
        h.key(named(key::Named::Escape, key::Code::Escape));
        assert!(h.app.rich_src_state().is_none());
    }
}

/// Review r1 #6: editing quoted opaque source keeps one quote level.
#[test]
fn rich_blocks_app_src_quoted_opaque_keeps_its_quote() {
    let src = "Intro.\n\n> <div>\n> old\n> </div>\n\nEnd.\n";
    let mut h = H::new(src);
    let key = opaque_key(&h.app);
    open_opaque(&mut h, key);
    assert_eq!(h.app.rich_src_state().unwrap().1, "<div>\nold\n</div>");
    src_replace_all(&mut h, "<div>\nnew\n</div>");
    h.key(named(key::Named::Escape, key::Code::Escape));
    assert_eq!(h.md(), "Intro.\n\n> <div>\n> new\n> </div>\n\nEnd.\n");
}

/// Review r1 #7: Esc on a draft the document rejects keeps the draft.
#[test]
fn rich_blocks_app_src_esc_keeps_a_rejected_draft() {
    let mut h = H::new(MATH);
    let key = diagram_key(&h.app);
    click_embed(&mut h, key);
    click_src_field(&mut h, key);
    h.type_text("$$");
    h.key(named(key::Named::Escape, key::Code::Escape));
    let (_, text, error, _) = h.app.rich_src_state().expect("still open");
    assert_eq!(text, "x^2$$");
    assert!(error.is_some());
    assert_eq!(h.md(), MATH);
    // A second Esc gives the draft up.
    h.key(named(key::Named::Escape, key::Code::Escape));
    assert!(h.app.rich_src_state().is_none());
    assert_eq!(h.md(), MATH);
}

/// Review r1 #7: ⌘Z that takes the block away closes its editor.
#[test]
fn rich_blocks_app_src_undo_of_the_insert_closes_the_editor() {
    let mut h = slash_pick("math");
    assert!(h.app.rich_src_state().is_some());
    h.key(cmd("z", key::Code::KeyZ));
    assert!(!h.md().contains("$$"), "{:?}", h.md());
    assert!(h.app.rich_src_state().is_none());
    assert!(!h.app.key_context().rich_src_open);
    h.type_text("k");
    assert!(h.md().contains('k'), "the keys reach the document");
}

/// Review r1 #3: a range from inside a code block keeps the code before it.
#[test]
fn rich_blocks_app_range_from_code_into_a_paragraph_keeps_the_rest() {
    let src = "```\n保留 abc\n```\n\nPara text.\n";
    let mut h = H::new(src);
    let code = code_key(&h.app);
    let para = row_with(&h.app, "Para");
    h.click_row(para, 4.0);
    h.select(pos(code, "保留 ".len()), pos(para, 4));
    h.key(named(key::Named::Backspace, key::Code::Backspace));
    // The paragraph keeps its leading space (written as `&#32;`).
    assert_eq!(h.md(), "```\n保留 \n```\n\n&#32;text.\n");
    h.key(cmd("z", key::Code::KeyZ));
    assert_eq!(h.md(), src);
    // And into a code block: the code after the end stays.
    let src = "Para.\n\n```\nabc def\n```\n";
    let mut h = H::new(src);
    let code = code_key(&h.app);
    let para = row_with(&h.app, "Para");
    h.click_row(para, 4.0);
    h.select(pos(para, 2), pos(code, 4));
    h.key(named(key::Named::Backspace, key::Code::Backspace));
    assert_eq!(h.md(), "Pa\n\n```\ndef\n```\n");
}

/// The screen point of byte `byte` of row `key` (the caret's rectangle).
fn byte_point(h: &H, key: u64, byte: usize) -> Point {
    let view = &rd(&h.app).view;
    let old = view.caret();
    view.set_caret(Some(pos(key, byte)));
    let c = view.caret_rect().expect("a caret");
    view.set_caret(old);
    Point::new(c.x + 1.0, c.y + c.height * 0.5) + h.origin
}

/// Review r1 #4: a right click on a cell acts on that cell, not on the
/// caret's.
#[test]
fn rich_blocks_app_table_right_click_acts_on_the_clicked_cell() {
    let mut h = H::new(TABLE);
    let key = table_key(&h.app);
    // The caret in the first body row ("c"); right-click "e".
    h.click(byte_point(&h, key, 4));
    std::thread::sleep(std::time::Duration::from_millis(400));
    let at = byte_point(&h, key, 8);
    h.right_click(at);
    let ctx = h.app.context_menu.as_ref().expect("context menu open");
    let m = ctx
        .entries
        .iter()
        .find_map(|e| match e {
            context_menu::MenuEntry::Item {
                label: l, message, ..
            } if l == "Delete row" => message.clone(),
            _ => None,
        })
        .expect("Delete row");
    h.app.context_menu = None;
    h.apply(m);
    assert_eq!(h.md(), "Intro.\n\n| a | b |\n|---|---|\n| c | d |\n");
}

/// Review r1 #10: ⌘K in a table cell inserts the link there.
#[test]
fn rich_blocks_app_table_cmd_k_links_in_the_cell() {
    let src = "Intro.\n\n| a | b |\n|---|---|\n| 中文 | d |\n";
    // At a caret after 中文: the URL becomes the text.
    let mut h = H::new(src);
    let key = table_key(&h.app);
    h.click(byte_point(&h, key, 4));
    h.set_caret(key, 4 + "中文".len());
    h.key(cmd("k", key::Code::KeyK));
    h.apply(Message::RichLinkInput("https://x.dev".into()));
    h.apply(Message::RichLinkSubmit);
    assert_eq!(
        h.md(),
        "Intro.\n\n| a | b |\n|---|---|\n| 中文[https://x.dev](https://x.dev) | d |\n"
    );
    // On a selection of 中文: it becomes the link text.
    let mut h = H::new(src);
    let key = table_key(&h.app);
    h.click(byte_point(&h, key, 4));
    h.select(pos(key, 4), pos(key, 4 + "中文".len()));
    h.key(cmd("k", key::Code::KeyK));
    h.apply(Message::RichLinkInput("https://x.dev".into()));
    h.apply(Message::RichLinkSubmit);
    assert_eq!(
        h.md(),
        "Intro.\n\n| a | b |\n|---|---|\n| [中文](https://x.dev) | d |\n"
    );
}

/// Review r1 #9: a fence with words after the language keeps one
/// incremental highlighter (no parse from scratch per key).
#[test]
fn rich_blocks_app_code_info_suffix_keeps_the_incremental_highlight() {
    let src = "Intro.\n\n```rust linenos\nfn a() {}\n```\n";
    let mut h = H::new(src);
    let key = code_key(&h.app);
    h.set_caret(key, 4);
    h.type_text("xyz");
    h.app.rich_settle();
    assert_eq!(h.md(), "Intro.\n\n```rust linenos\nfn axyz() {}\n```\n");
    let full = rd(&h.app)
        .code_hl
        .borrow()
        .get(&NodeId(key))
        .map(|i| i.full_parses())
        .expect("a highlighter");
    assert_eq!(full, 1, "parsed from scratch once, then incrementally");
}

/// A document folder with a fixed paste time (review r1 #2 tests).
fn fixed_time() -> crate::doc::ImageTimestamp {
    crate::doc::ImageTimestamp {
        year: 2026,
        month: 1,
        day: 2,
        hour: 3,
        minute: 4,
        second: 5,
    }
}

/// Review r1 #2: an `assets` symlink to a folder outside the document's
/// is not written through.
#[cfg(unix)]
#[test]
fn rich_blocks_app_image_paste_refuses_a_symlinked_assets_folder() {
    let (mut h, dir) = image_doc("symlink", "Intro.\n\nEnd.\n");
    let outside = dir.with_extension("outside");
    let _ = std::fs::remove_dir_all(&outside);
    std::fs::create_dir_all(&outside).unwrap();
    std::os::unix::fs::symlink(&outside, dir.join("assets")).unwrap();
    h.app.rich.clipboard_image = fake_png;
    let intro = row_with(&h.app, "Intro");
    h.click_row(intro, 400.0);
    h.key(cmd("v", key::Code::KeyV));
    assert_eq!(std::fs::read_dir(&outside).unwrap().count(), 0);
    assert_eq!(h.md(), "Intro.\n\nEnd.\n");
    // A dropped file is not copied there either.
    let img = dir.with_extension("png");
    std::fs::write(&img, b"\x89PNG drop").unwrap();
    h.apply(Message::FileDropped(img));
    assert_eq!(std::fs::read_dir(&outside).unwrap().count(), 0);
    assert_eq!(h.md(), "Intro.\n\nEnd.\n");
}

/// Review r1 #2: a name taken after the check is not overwritten; the
/// paste takes the next name.
#[test]
fn rich_blocks_app_image_paste_never_overwrites_a_file() {
    let (mut h, dir) = image_doc("race", "Intro.\n\nEnd.\n");
    h.app.rich.clipboard_image = fake_png;
    h.app.rich.now = fixed_time;
    // The check sees nothing, as when the file appears after it.
    h.app.rich.asset_exists = |_| false;
    std::fs::create_dir_all(dir.join("assets")).unwrap();
    let taken = dir.join("assets/image-20260102-030405.png");
    std::fs::write(&taken, b"old").unwrap();
    let intro = row_with(&h.app, "Intro");
    h.click_row(intro, 400.0);
    h.key(cmd("v", key::Code::KeyV));
    assert_eq!(std::fs::read(&taken).unwrap(), b"old");
    let files = assets(&dir);
    assert_eq!(files.len(), 2, "{files:?}");
    let new = files.iter().find(|f| !f.ends_with("030405.png")).unwrap();
    assert_eq!(
        std::fs::read(dir.join("assets").join(new)).unwrap(),
        b"\x89PNG fake"
    );
    assert!(h.md().contains(&format!("](assets/{new})")));
}

/// Review r2 #1: closing the window, the file picker and a change on disk
/// commit the draft first, so the unsaved-edits guards see it.
#[test]
fn rich_blocks_app_src_draft_is_committed_before_close_picker_and_reload() {
    let a = "Intro.\n\n<div>\nA\n</div>\n\nEnd.\n";
    let want = "Intro.\n\n<div>\nA2\n</div>\n\nEnd.\n";
    let draft = |name: &str| {
        let (mut h, dir) = image_doc(name, a);
        let key = opaque_key(&h.app);
        open_opaque(&mut h, key);
        src_replace_all(&mut h, "<div>\nA2\n</div>");
        (h, dir)
    };
    // The window closes (⌘Q): the close asks first.
    let (mut h, _dir) = draft("src-close");
    h.apply(Message::QuitRequested);
    assert!(h.app.rich_src_state().is_none());
    assert_eq!(h.md(), want);
    assert!(h.app.dirty);
    assert!(h.app.close_confirm.is_some(), "the close asks first");
    // The file picker opens another file: blocked by the edits.
    let (mut h, dir) = draft("src-picker");
    let b_path = dir.join("b.md");
    std::fs::write(&b_path, "B\n").unwrap();
    h.apply(Message::PickerOpenFile(b_path));
    assert_eq!(h.md(), want);
    assert!(h.app.dirty);
    assert_eq!(h.app.file.as_deref(), Some(dir.join("doc.md").as_path()));
    // The file changes on disk: the edits stay.
    let (mut h, _dir) = draft("src-reload");
    let path = h.app.file.clone().unwrap();
    std::fs::write(&path, "Changed.\n").unwrap();
    h.apply(Message::FileChanged(path));
    assert_eq!(h.md(), want);
    assert!(h.app.dirty);
}

/// Review r2 #2: a failed write removes only the file it made, even when
/// `assets` was replaced during the write.
#[cfg(unix)]
#[test]
fn rich_blocks_app_image_failed_write_removes_only_its_own_file() {
    let dir = std::env::temp_dir().join(format!("rmdv-asset-clean-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let dest = dir.join("assets").join("image.png");
    let pick_dest = dest.clone();
    let swap_dir = dir.clone();
    let out = super::rich::save_new_asset(
        |taken| (!taken(&pick_dest)).then(|| (pick_dest.clone(), "assets/image.png".into())),
        |_| false,
        |_| {
            // Another program swaps the folder and puts a file of the
            // same name in it.
            std::fs::rename(swap_dir.join("assets"), swap_dir.join("assets-old")).unwrap();
            std::fs::create_dir(swap_dir.join("assets")).unwrap();
            std::fs::write(swap_dir.join("assets/image.png"), "theirs").unwrap();
            Err(std::io::ErrorKind::Other.into())
        },
    );
    assert!(out.is_err());
    assert_eq!(std::fs::read_to_string(&dest).unwrap(), "theirs");
    // Its own file, in the folder it was made in, is gone.
    assert!(!dir.join("assets-old/image.png").exists());
    let _ = std::fs::remove_dir_all(&dir);
}

/// Review r2 #4: with the caret in a table, a right-click on the paragraph
/// before it offers no table commands.
#[test]
fn rich_blocks_app_table_right_click_beside_the_table_has_no_table_items() {
    let mut h = H::new(TABLE);
    let key = table_key(&h.app);
    h.click(byte_point(&h, key, 4));
    std::thread::sleep(std::time::Duration::from_millis(400));
    let intro = rd(&h.app).doc.nodes()[0].id().get();
    let r = h.row_rect(intro);
    let at = Point::new(r.x + 10.0, r.y + r.height * 0.5);
    h.right_click(at);
    let ctx = h.app.context_menu.as_ref().expect("context menu open");
    let labels: Vec<&str> = ctx
        .entries
        .iter()
        .filter_map(|e| match e {
            context_menu::MenuEntry::Item { label, .. } => Some(label.as_str()),
            _ => None,
        })
        .collect();
    assert!(labels.contains(&"Paste"), "{labels:?}");
    assert!(!labels.contains(&"Delete row"), "{labels:?}");
    assert!(!labels.contains(&"Delete table"), "{labels:?}");
}

/// Review r2 #3: typing and pasting over a range out of a code block keep
/// the code before it, and the text goes into the code.
#[test]
fn rich_blocks_app_range_from_code_typing_and_paste_go_into_the_code() {
    let src = "```\n保留 abc\n```\n\nPara text.\n";
    let select = |h: &mut H| {
        let code = code_key(&h.app);
        let para = row_with(&h.app, "Para");
        h.click_row(para, 4.0);
        h.select(pos(code, "保留 ".len()), pos(para, 4));
    };
    let mut h = H::new(src);
    select(&mut h);
    h.type_text("x");
    assert_eq!(h.md(), "```\n保留 x\n```\n\n&#32;text.\n");
    h.key(cmd("z", key::Code::KeyZ));
    assert_eq!(h.md(), src, "one undo");
    // A Markdown paste: plain text in the code.
    let mut h = H::new(src);
    select(&mut h);
    h.apply(Message::Rich(Action::Edit(crate::edit::Edit::Paste(
        "# H\n\nmore".into(),
    ))));
    assert_eq!(h.md(), "```\n保留 # H\n\nmore\n```\n\n&#32;text.\n");
    // Into a code block from a paragraph: the paste is the document's, at
    // the paragraph's caret, and the code after the end stays.
    let src = "Para.\n\n```\nabc def\n```\n";
    let mut h = H::new(src);
    let code = code_key(&h.app);
    let para = row_with(&h.app, "Para");
    h.click_row(para, 4.0);
    h.select(pos(para, 2), pos(code, 4));
    h.apply(Message::Rich(Action::Edit(crate::edit::Edit::Paste(
        "X".into(),
    ))));
    assert_eq!(h.md(), "PaX\n\n```\ndef\n```\n");
}

/// Review r2 #8: a range in one paragraph keeps the input rule's own undo
/// step (spec 6.4): select x in "##x", type a space.
#[test]
fn rich_blocks_app_range_typing_keeps_the_input_rule_undo() {
    let mut h = H::new("##x\n");
    let para = row_with(&h.app, "##x");
    h.click_row(para, 4.0);
    h.select(pos(para, 2), pos(para, 3));
    h.type_text(" ");
    assert_eq!(
        rd(&h.app).doc.nodes()[0].role(),
        Some(crate::doc::Role::Heading(2))
    );
    h.key(cmd("z", key::Code::KeyZ));
    assert_eq!(h.md(), "\\##&#32;\n", "the typed text, literal");
    // Then back to the text before (the typing's own steps).
    for _ in 0..3 {
        if h.md() == "##x\n" {
            break;
        }
        h.key(cmd("z", key::Code::KeyZ));
    }
    assert_eq!(h.md(), "##x\n");
}

/// Review r2 #8: a range over two paragraphs keeps the input rule's own
/// undo step too: "##y" / "zx", select "y" to "z", type a space.
#[test]
fn rich_blocks_app_cross_node_range_typing_keeps_the_input_rule_undo() {
    let src = "##y\n\nzx\n";
    let mut h = H::new(src);
    let a = row_with(&h.app, "##y");
    let b = row_with(&h.app, "zx");
    h.click_row(a, 4.0);
    h.select(pos(a, 2), pos(b, 1));
    h.type_text(" ");
    assert_eq!(h.md(), "## x\n");
    h.key(cmd("z", key::Code::KeyZ));
    let d = &rd(&h.app).doc;
    assert_eq!(d.nodes().len(), 1, "{:?}", d.markdown());
    assert_eq!(d.nodes()[0].role(), Some(crate::doc::Role::Paragraph));
    assert_eq!(d.nodes()[0].rich().map(|r| r.text()), Some("## x"));
    h.key(cmd("z", key::Code::KeyZ));
    assert_eq!(h.md(), src, "the second undo: the text before");
}

/// Review r2 #3 (lead decision B): the copy of a range out of a code
/// block takes the same edges the delete keeps, CJK endpoints included:
/// the kept text and the copied text make the original.
#[test]
fn rich_blocks_app_range_copy_and_delete_share_the_code_edges() {
    let code0 = "保留程式碼";
    let para0 = "中文段落。";
    let src = format!("```\n{code0}\n```\n\n{para0}\n");
    // Inside 程 (floored to its start), and after 中文.
    for (cb, pb) in [(7, "中文".len()), ("保留".len(), "中文".len() + 1)] {
        let mut h = H::new(&src);
        let code = code_key(&h.app);
        let para = row_with(&h.app, "中文");
        h.click_row(para, 4.0);
        h.select(pos(code, cb), pos(para, pb));
        h.apply(Message::Rich(Action::Copy));
        let shown = rd(&h.app).view.selection_text().unwrap_or_default();
        let copied = h
            .app
            .rich
            .copied_fragment
            .as_ref()
            .map(|f| f.plain.clone())
            .unwrap_or_default();
        assert_eq!(copied, shown, "the clipboard and the copied fragment");
        h.key(named(key::Named::Backspace, key::Code::Backspace));
        let d = &rd(&h.app).doc;
        let head = d.nodes()[0]
            .code()
            .map(|(_, t)| t.to_string())
            .unwrap_or_default();
        let tail = d.nodes()[1]
            .rich()
            .map(|r| r.text().to_string())
            .unwrap_or_default();
        assert_eq!(
            format!("{head}{copied}{tail}"),
            format!("{code0}\n{para0}"),
            "{cb} {pb}: kept {head:?} + copied {copied:?} + kept {tail:?}"
        );
    }
}

/// Review r3 #3: a range that ends at the start of a code block leaves the
/// block as it is written (its four-backtick closer too).
#[test]
fn rich_blocks_app_range_to_the_code_start_keeps_the_block_bytes() {
    let src = "Para.\n\n```\nabc\n````\n";
    let mut h = H::new(src);
    let code = code_key(&h.app);
    let para = row_with(&h.app, "Para");
    h.click_row(para, 4.0);
    h.select(pos(para, 2), pos(code, 0));
    h.key(named(key::Named::Backspace, key::Code::Backspace));
    assert_eq!(h.md(), "Pa\n\n```\nabc\n````\n");
    // Copy as Markdown of the same range has no empty code block.
    let mut h = H::new(src);
    let code = code_key(&h.app);
    let para = row_with(&h.app, "Para");
    h.click_row(para, 4.0);
    h.select(pos(para, 2), pos(code, 0));
    h.apply(Message::Rich(Action::Copy));
    let writes = clipboard_writes(h.app.update(Message::RichCopyAsMarkdown));
    assert!(!writes.is_empty());
    assert!(writes.iter().all(|w| !w.contains("```")), "{writes:?}");
}

/// Review r3 new 1: the guard hands the commit's task back. Close with a
/// Mermaid draft, cancel: the new diagram still gets its render task.
#[test]
fn rich_blocks_app_src_close_guard_keeps_the_commit_task() {
    let src = "Intro.\n\n```mermaid\ngraph LR\n  A --> B\n```\n";
    let (mut h, _dir) = image_doc("src-task", src);
    let key = diagram_key(&h.app);
    click_embed(&mut h, key);
    assert!(h.app.rich_src_state().is_some(), "editor open");
    src_replace_all(&mut h, "graph LR\n  A --> C");
    let task = h.app.update(Message::QuitRequested);
    assert!(h.app.close_confirm.is_some(), "the close asks first");
    assert!(task.units() > 0, "the commit's tasks come back");
    h.apply(Message::CloseConfirmCancel);
    assert!(h.md().contains("A --> C"));
}

/// Review r3 #1: Back and a file read that lands later both see the draft.
#[test]
fn rich_blocks_app_src_draft_is_kept_for_back_and_late_reads() {
    let a = "Intro.\n\n<div>\nA\n</div>\n\nEnd.\n";
    let want = "Intro.\n\n<div>\nA2\n</div>\n\nEnd.\n";
    // A read in flight lands while the editor holds a draft.
    let (mut h, dir) = image_doc("src-late", a);
    let key = opaque_key(&h.app);
    open_opaque(&mut h, key);
    src_replace_all(&mut h, "<div>\nA2\n</div>");
    let b_path = dir.join("b.md");
    std::fs::write(&b_path, "B\n").unwrap();
    h.apply(Message::FileLoaded(Ok((b_path.clone(), "B\n".into()))));
    assert_eq!(h.app.file.as_deref(), Some(dir.join("doc.md").as_path()));
    assert_eq!(h.md(), want);
    assert!(h.app.dirty);
    // Back from B to A with a draft in B.
    let (mut h, dir) = image_doc("src-back", "A\n");
    let b_path = dir.join("b.md");
    std::fs::write(&b_path, a).unwrap();
    h.apply(Message::FileLoaded(Ok((b_path.clone(), a.into()))));
    assert_eq!(h.app.file.as_deref(), Some(b_path.as_path()));
    let key = opaque_key(&h.app);
    open_opaque(&mut h, key);
    src_replace_all(&mut h, "<div>\nA2\n</div>");
    h.apply(Message::HistoryGo(crate::app::types::HistoryDir::Back));
    assert_eq!(h.app.file.as_deref(), Some(b_path.as_path()));
    assert_eq!(h.md(), want);
    assert!(h.app.dirty, "the draft is in the document; the guard holds");
}

/// Review r3 new 2: external changes never give up a rejected draft; only
/// the user does.
#[test]
fn rich_blocks_app_src_watcher_keeps_a_rejected_draft() {
    let (mut h, _dir) = image_doc("src-watch", MATH);
    let path = h.app.file.clone().unwrap();
    let key = diagram_key(&h.app);
    click_embed(&mut h, key);
    click_src_field(&mut h, key);
    h.type_text("$$");
    for _ in 0..3 {
        std::fs::write(&path, "Changed.\n").unwrap();
        h.apply(Message::FileChanged(path.clone()));
    }
    let (_, text, _, _) = h.app.rich_src_state().expect("still open");
    assert_eq!(text, "x^2$$");
    assert_eq!(h.md(), MATH);
}

/// Review r3 #2: the bytes go to a file of the app's own under a temporary
/// name; the name is taken without overwriting at the end, and a failed
/// write leaves nothing behind.
#[cfg(unix)]
#[test]
fn rich_blocks_app_image_write_goes_through_a_temporary_file() {
    let dir = std::env::temp_dir().join(format!("rmdv-asset-tmp-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let dest = dir.join("assets").join("image.png");
    let names = |d: &Path| -> Vec<String> {
        let mut v: Vec<String> = std::fs::read_dir(d.join("assets"))
            .map(|r| {
                r.filter_map(|e| e.ok())
                    .map(|e| e.file_name().to_string_lossy().into_owned())
                    .collect()
            })
            .unwrap_or_default();
        v.sort();
        v
    };
    let pick = |dest: PathBuf| {
        move |taken: &mut dyn FnMut(&Path) -> bool| {
            let alt = dest.with_file_name("image-2.png");
            if !taken(&dest) {
                Some((dest.clone(), "assets/image.png".to_string()))
            } else if !taken(&alt) {
                Some((alt, "assets/image-2.png".to_string()))
            } else {
                None
            }
        }
    };
    // A failed write: the name was never taken, nothing is left.
    let probe = dest.clone();
    let out = super::rich::save_new_asset(
        pick(dest.clone()),
        |_| false,
        |_| {
            assert!(!probe.exists(), "the name is not taken while writing");
            Err(std::io::ErrorKind::Other.into())
        },
    );
    assert!(out.is_err());
    assert!(names(&dir).is_empty(), "{:?}", names(&dir));
    // Another program takes the name while the bytes are written: its
    // file stays, and the image takes the next name.
    let theirs = dest.clone();
    let out = super::rich::save_new_asset(
        pick(dest.clone()),
        |_| false,
        |f| {
            std::fs::write(&theirs, "theirs").unwrap();
            std::io::Write::write_all(f, b"ours")
        },
    );
    let (path, url) = out.unwrap().expect("a name");
    assert_eq!(url, "assets/image-2.png");
    assert_eq!(std::fs::read_to_string(&dest).unwrap(), "theirs");
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "ours");
    assert_eq!(names(&dir), vec!["image-2.png", "image.png"]);
    let _ = std::fs::remove_dir_all(&dir);
}

/// Review r4 #3: typing over a range from the end of a clean code block
/// puts the text into the code, and the saved Markdown has it.
#[test]
fn rich_blocks_app_range_from_the_code_end_typing_is_saved() {
    let src = "```\nabc\n```\n\nPara text.\n";
    let mut h = H::new(src);
    let code = code_key(&h.app);
    let para = row_with(&h.app, "Para");
    h.click_row(para, 4.0);
    h.select(pos(code, 3), pos(para, 4));
    h.type_text("x");
    assert_eq!(h.md(), "```\nabcx\n```\n\n&#32;text.\n");
}
