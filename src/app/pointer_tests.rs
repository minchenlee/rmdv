//! Pointer (mouse and trackpad) behavior of overlays, lists, the vault page,
//! and the welcome page (MDV-048 P1). Each test builds `App::view` in a
//! headless tiny-skia `UserInterface`; no window opens.
//!
//! The first half of this file is the harness the `pointer_tests/` modules
//! share: the headless UI, events, finders, task draining, and fixtures.

use super::*;
use crate::prefs::ToolbarMode;
use iced::advanced::widget::operation::Focusable;
use iced::advanced::widget::{Id, Operation};
use iced::{keyboard, mouse};
use iced::{Event, Point, Rectangle, Size};
use iced_runtime::user_interface::{self, Cache, UserInterface};

const WINDOW: Size = Size::new(1280.0, 800.0);

const fn press_event(button: mouse::Button) -> Event {
    Event::Mouse(mouse::Event::ButtonPressed(button))
}

const fn release_event(button: mouse::Button) -> Event {
    Event::Mouse(mouse::Event::ButtonReleased(button))
}

const LEFT_PRESS: Event = press_event(mouse::Button::Left);
const LEFT_RELEASE: Event = release_event(mouse::Button::Left);

/// A wheel or trackpad scroll by `x` and `y` pixels.
fn scroll_event(x: f32, y: f32) -> Event {
    Event::Mouse(mouse::Event::WheelScrolled {
        delta: mouse::ScrollDelta::Pixels { x, y },
    })
}

/// A frame, as the event loop reports one after it redraws.
fn redraw_event() -> Event {
    Event::Window(iced::window::Event::RedrawRequested(
        std::time::Instant::now(),
    ))
}

fn modifiers_event(modifiers: keyboard::Modifiers) -> Event {
    Event::Keyboard(keyboard::Event::ModifiersChanged(modifiers))
}

/// Feeds events to a fresh `UserInterface` built from the current
/// `App::view`, keeping widget state (hover, last cursor position) between
/// calls the way the event loop does.
struct PointerUi {
    renderer: iced::Renderer,
    cache: Option<Cache>,
    size: Size,
}

/// What a widget shows or is, for [`PointerUi::find_all`].
enum Target<'a> {
    Text(&'a str),
    Containing(&'a str),
    Id(Id),
}

/// Collects the bounds of every widget that matches `target`, with its text
/// when it was found by text, in draw order.
struct Find<'a> {
    target: Target<'a>,
    found: Vec<(Rectangle, Option<String>)>,
}

impl Operation for Find<'_> {
    fn traverse(&mut self, operate: &mut dyn FnMut(&mut dyn Operation)) {
        operate(self);
    }

    fn container(&mut self, id: Option<&Id>, bounds: Rectangle) {
        if matches!(&self.target, Target::Id(wanted) if id == Some(wanted)) {
            self.found.push((bounds, None));
        }
    }

    fn text_input(
        &mut self,
        id: Option<&Id>,
        bounds: Rectangle,
        _state: &mut dyn iced::advanced::widget::operation::TextInput,
    ) {
        self.container(id, bounds);
    }

    fn text(&mut self, _id: Option<&Id>, bounds: Rectangle, text: &str) {
        let hit = match self.target {
            Target::Text(wanted) => wanted == text,
            Target::Containing(needle) => text.contains(needle),
            Target::Id(_) => false,
        };
        if hit {
            self.found.push((bounds, Some(text.to_string())));
        }
    }
}

/// Reports whether the focusable widget with `id` is focused.
struct FocusProbe {
    id: Id,
    focused: Option<bool>,
}

impl Operation for FocusProbe {
    fn traverse(&mut self, operate: &mut dyn FnMut(&mut dyn Operation)) {
        operate(self);
    }

    fn focusable(&mut self, id: Option<&Id>, _bounds: Rectangle, state: &mut dyn Focusable) {
        if id == Some(&self.id) {
            self.focused = Some(state.is_focused());
        }
    }
}

/// Registers the bundled Lucide font once, as `main` does, so toolbar
/// icons measure as they draw. Without it a glyph falls back to whatever
/// system font covers its private-use code point, or to nothing.
fn load_icon_font() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        let fonts = iced::advanced::graphics::text::font_system();
        let mut fonts = fonts.write().expect("font system");
        fonts.load_font(std::borrow::Cow::Borrowed(include_bytes!(
            "../assets/fonts/lucide.ttf"
        )));
    });
}

/// A headless tiny-skia renderer whose default font is `font`.
fn headless_renderer(font: iced::Font) -> iced::Renderer {
    use iced::advanced::renderer::Headless;
    iced::futures::executor::block_on(<iced::Renderer as Headless>::new(
        font,
        iced::Pixels(16.0),
        Some("tiny-skia"),
    ))
    .expect("headless tiny-skia renderer")
}

impl PointerUi {
    fn new() -> Self {
        Self::sized(WINDOW)
    }

    /// A window of `size` instead of the default.
    fn sized(size: Size) -> Self {
        load_icon_font();
        Self {
            renderer: headless_renderer(iced::Font::DEFAULT),
            cache: None,
            size,
        }
    }

    /// One batch of events under `cursor`; returns the published messages
    /// and the state the event loop would act on.
    fn update(
        &mut self,
        app: &App,
        cursor: mouse::Cursor,
        events: &[Event],
    ) -> (Vec<Message>, user_interface::State) {
        let cache = self.cache.take().unwrap_or_default();
        let mut ui = UserInterface::build(app.view(), self.size, cache, &mut self.renderer);
        let mut messages = Vec::new();
        let mut clipboard = iced::advanced::clipboard::Null;
        let (state, _) = ui.update(
            events,
            cursor,
            &mut self.renderer,
            &mut clipboard,
            &mut messages,
        );
        self.cache = Some(ui.into_cache());
        (messages, state)
    }

    /// One batch of events at `at`; returns the published messages.
    fn send(&mut self, app: &App, at: Point, events: Vec<Event>) -> Vec<Message> {
        self.update(app, mouse::Cursor::Available(at), &events).0
    }

    /// The pointer leaves the window: the event loop then reports no
    /// cursor position.
    fn leave_window(&mut self, app: &App) -> Vec<Message> {
        let left = Event::Mouse(mouse::Event::CursorLeft);
        self.update(app, mouse::Cursor::Unavailable, &[left]).0
    }

    /// Moves the pointer to `at`; returns the published messages and the
    /// resulting mouse interaction (cursor shape).
    fn hover(&mut self, app: &App, at: Point) -> (Vec<Message>, mouse::Interaction) {
        let moved = Event::Mouse(mouse::Event::CursorMoved { position: at });
        let (messages, state) = self.update(app, mouse::Cursor::Available(at), &[moved]);
        let interaction = match state {
            user_interface::State::Updated {
                mouse_interaction, ..
            } => mouse_interaction,
            user_interface::State::Outdated => mouse::Interaction::None,
        };
        (messages, interaction)
    }

    /// Moves the pointer to `at`; returns what the move publishes.
    fn move_to(&mut self, app: &App, at: Point) -> Vec<Message> {
        self.hover(app, at).0
    }

    /// Moves the pointer to `at`; returns the cursor shape it gets there.
    fn cursor_at(&mut self, app: &App, at: Point) -> mouse::Interaction {
        self.hover(app, at).1
    }

    /// A left press at `at`, without a move there first.
    fn press(&mut self, app: &App, at: Point) -> Vec<Message> {
        self.send(app, at, vec![LEFT_PRESS])
    }

    fn release(&mut self, app: &App, at: Point) -> Vec<Message> {
        self.send(app, at, vec![LEFT_RELEASE])
    }

    /// A frame with the pointer resting at `at`.
    fn redraw(&mut self, app: &App, at: Point) -> Vec<Message> {
        self.send(app, at, vec![redraw_event()])
    }

    fn click(&mut self, app: &App, at: Point) -> Vec<Message> {
        let mut out = self.move_to(app, at);
        out.extend(self.press(app, at));
        out.extend(self.release(app, at));
        out
    }

    /// Two clicks in one pass, so a slow machine cannot stretch them past
    /// the double-click interval.
    fn double_click(&mut self, app: &App, at: Point) -> Vec<Message> {
        let mut out = self.move_to(app, at);
        let clicks = vec![LEFT_PRESS, LEFT_RELEASE, LEFT_PRESS, LEFT_RELEASE];
        out.extend(self.send(app, at, clicks));
        out
    }

    fn wheel(&mut self, app: &App, at: Point) -> Vec<Message> {
        let mut out = self.move_to(app, at);
        out.extend(self.send(app, at, vec![scroll_event(0.0, -120.0)]));
        out
    }

    fn operate(&mut self, app: &App, operation: &mut dyn Operation) {
        let cache = self.cache.take().unwrap_or_default();
        let mut ui = UserInterface::build(app.view(), self.size, cache, &mut self.renderer);
        ui.operate(&self.renderer, operation);
        self.cache = Some(ui.into_cache());
    }

    fn find_all(&mut self, app: &App, target: Target<'_>) -> Vec<(Rectangle, Option<String>)> {
        let mut find = Find {
            target,
            found: Vec::new(),
        };
        self.operate(app, &mut find);
        find.found
    }

    /// Every place a widget shows exactly `text`, in draw order.
    fn all_text_bounds(&mut self, app: &App, text: &str) -> Vec<Rectangle> {
        let found = self.find_all(app, Target::Text(text));
        found.into_iter().map(|(bounds, _)| bounds).collect()
    }

    fn text_bounds(&mut self, app: &App, text: &str) -> Option<Rectangle> {
        self.all_text_bounds(app, text).first().copied()
    }

    /// The last widget showing exactly `text`. Overlays draw after the
    /// page under them, so this finds an overlay row whose label the page
    /// (for example the welcome page's shortcut list) shows too.
    #[track_caller]
    fn expect_overlay_text(&mut self, app: &App, text: &str) -> Rectangle {
        match self.all_text_bounds(app, text).pop() {
            Some(bounds) => bounds,
            None => panic!("no widget shows the text {text:?}"),
        }
    }

    /// The first text that contains `needle`, with its bounds.
    fn containing(&mut self, app: &App, needle: &str) -> Option<(Rectangle, String)> {
        let found = self.find_all(app, Target::Containing(needle));
        found
            .into_iter()
            .next()
            .map(|(bounds, text)| (bounds, text.unwrap_or_default()))
    }

    fn text_containing(&mut self, app: &App, needle: &str) -> Option<String> {
        self.containing(app, needle).map(|(_, text)| text)
    }

    fn widget_bounds(&mut self, app: &App, id: Id) -> Option<Rectangle> {
        let found = self.find_all(app, Target::Id(id));
        found.first().map(|(bounds, _)| *bounds)
    }

    fn id_bounds(&mut self, app: &App, id: &'static str) -> Option<Rectangle> {
        self.widget_bounds(app, Id::new(id))
    }

    /// The bounds of the reader block `id`, when it is mounted.
    fn anchor_bounds(&mut self, app: &App, id: BlockId) -> Option<Rectangle> {
        self.widget_bounds(app, crate::render::block_anchor_id(id))
    }

    /// Every place the icon glyph `code` is drawn.
    fn all_glyph_bounds(&mut self, app: &App, code: char) -> Vec<Rectangle> {
        self.all_text_bounds(app, &code.to_string())
    }

    fn glyph_bounds(&mut self, app: &App, code: char) -> Option<Rectangle> {
        self.all_glyph_bounds(app, code).first().copied()
    }

    /// Like `text_bounds`, for a widget the test needs: panics without it.
    #[track_caller]
    fn expect_text(&mut self, app: &App, text: &str) -> Rectangle {
        match self.text_bounds(app, text) {
            Some(bounds) => bounds,
            None => panic!("no widget shows the text {text:?}"),
        }
    }

    #[track_caller]
    fn expect_id(&mut self, app: &App, id: &'static str) -> Rectangle {
        match self.id_bounds(app, id) {
            Some(bounds) => bounds,
            None => panic!("no widget has the id {id:?}"),
        }
    }

    #[track_caller]
    fn expect_glyph(&mut self, app: &App, code: char) -> Rectangle {
        match self.glyph_bounds(app, code) {
            Some(bounds) => bounds,
            None => panic!("no widget shows the glyph {code:?}"),
        }
    }

    /// Clicks the middle of the widget that shows `text`.
    #[track_caller]
    fn click_text(&mut self, app: &App, text: &str) -> Vec<Message> {
        let at = self.expect_text(app, text).center();
        self.click(app, at)
    }

    #[track_caller]
    fn click_id(&mut self, app: &App, id: &'static str) -> Vec<Message> {
        let at = self.expect_id(app, id).center();
        self.click(app, at)
    }

    #[track_caller]
    fn click_glyph(&mut self, app: &App, code: char) -> Vec<Message> {
        let at = self.expect_glyph(app, code).center();
        self.click(app, at)
    }

    fn focused(&mut self, app: &App, id: &'static str) -> Option<bool> {
        let mut probe = FocusProbe {
            id: Id::new(id),
            focused: None,
        };
        self.operate(app, &mut probe);
        probe.focused
    }

    fn type_char(&mut self, app: &App, c: char) -> Vec<Message> {
        let event = Event::Keyboard(keyboard::Event::KeyPressed {
            key: keyboard::Key::Character(c.to_string().into()),
            modified_key: keyboard::Key::Character(c.to_string().into()),
            physical_key: keyboard::key::Physical::Code(keyboard::key::Code::KeyX),
            location: keyboard::Location::Standard,
            modifiers: keyboard::Modifiers::default(),
            text: Some(c.to_string().into()),
            repeat: false,
        });
        self.send(app, Point::new(640.0, 400.0), vec![event])
    }
}

/// Messages and widget operations a task yields without waiting (for example
/// `Task::done`, which yields once before its value). Polls a few times with
/// a no-op waker inside a Tokio context, so pending timers are created but
/// never awaited.
fn drain(task: Task<Message>) -> (Vec<Message>, Vec<Box<dyn Operation>>) {
    use iced::futures::task::{noop_waker, Context, Poll};
    use iced::futures::StreamExt;
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_time()
        .build()
        .expect("tokio runtime");
    let _guard = runtime.enter();
    let mut messages = Vec::new();
    let mut operations = Vec::new();
    let Some(mut stream) = iced_runtime::task::into_stream(task) else {
        return (messages, operations);
    };
    let waker = noop_waker();
    let mut cx = Context::from_waker(&waker);
    for _ in 0..8 {
        match stream.poll_next_unpin(&mut cx) {
            Poll::Ready(Some(iced_runtime::Action::Output(message))) => messages.push(message),
            Poll::Ready(Some(iced_runtime::Action::Widget(operation))) => {
                operations.push(operation)
            }
            Poll::Ready(Some(_)) | Poll::Pending => {}
            Poll::Ready(None) => break,
        }
    }
    (messages, operations)
}

/// The messages a task yields without waiting.
fn ready_outputs(task: Task<Message>) -> Vec<Message> {
    drain(task).0
}

/// Applies published messages and the messages their tasks yield at once
/// (one level, like `Task::done` follow-ups).
fn apply(app: &mut App, messages: Vec<Message>) {
    for message in messages {
        let task = app.update(message);
        for follow_up in ready_outputs(task) {
            let _ = app.update(follow_up);
        }
    }
}

/// Like `apply`, and also runs the widget operations (focus, scroll) the
/// tasks ask for on `ui`, as the runtime does after an update.
fn apply_ui(app: &mut App, ui: &mut PointerUi, messages: Vec<Message>) {
    for message in messages {
        let (follow_ups, operations) = drain(app.update(message));
        for mut operation in operations {
            ui.operate(app, operation.as_mut());
        }
        for follow_up in follow_ups {
            let (_, operations) = drain(app.update(follow_up));
            for mut operation in operations {
                ui.operate(app, operation.as_mut());
            }
        }
    }
}

/// Runs a task the way the runtime does: applies the messages it yields
/// (and theirs) and, given a `ui`, runs its widget operations there. A timer
/// that does not fire within a short wait (a toast's expiry) is dropped.
fn run(app: &mut App, mut ui: Option<&mut PointerUi>, task: Task<Message>) {
    use iced::futures::StreamExt;
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .expect("tokio runtime");
    let Some(mut stream) = iced_runtime::task::into_stream(task) else {
        return;
    };
    loop {
        let next = runtime.block_on(async {
            tokio::time::timeout(std::time::Duration::from_millis(200), stream.next()).await
        });
        match next {
            // A toast's expiry timer runs on the wall clock; a slow machine
            // would clear the toast before the test reads it.
            Ok(Some(iced_runtime::Action::Output(Message::ToastExpire(_)))) => {}
            Ok(Some(iced_runtime::Action::Output(message))) => {
                let task = app.update(message);
                run(app, ui.as_deref_mut(), task);
            }
            Ok(Some(iced_runtime::Action::Widget(operation))) => {
                let Some(ui) = ui.as_deref_mut() else {
                    continue;
                };
                // As the runtime does: operate, then finish, which hands a
                // result (a measured scroll target) back to the task.
                use iced::advanced::widget::operation::Outcome;
                let mut current = Some(operation);
                while let Some(mut operation) = current.take() {
                    ui.operate(app, operation.as_mut());
                    if let Outcome::Chain(next) = operation.finish() {
                        current = Some(next);
                    }
                }
            }
            Ok(Some(_)) => {}
            Ok(None) | Err(_) => break,
        }
    }
}

/// Published messages, applied in the statement that publishes them:
/// `ui.click(&app, at).apply_to(&mut app)`.
trait ApplyTo {
    fn apply_to(self, app: &mut App);
}

impl ApplyTo for Vec<Message> {
    fn apply_to(self, app: &mut App) {
        apply(app, self);
    }
}

fn has(messages: &[Message], pred: impl Fn(&Message) -> bool) -> bool {
    messages.iter().any(pred)
}

fn center(bounds: Rectangle) -> Point {
    bounds.center()
}

// --- App state the tests read often ------------------------------------------

/// Shorthands for `App` state behind an `Option` the test knows is set.
trait AppExt {
    fn full(&self) -> &FullMindmapState;
    fn full_mut(&mut self) -> &mut FullMindmapState;
    /// Asserts that the open context menu's item `label` runs `message`.
    fn assert_menu_runs(&self, label: &str, message: Message);
}

impl AppExt for App {
    fn full(&self) -> &FullMindmapState {
        self.full_mindmap.as_ref().expect("Full Mindmap is open")
    }

    fn full_mut(&mut self) -> &mut FullMindmapState {
        self.full_mindmap.as_mut().expect("Full Mindmap is open")
    }

    #[track_caller]
    fn assert_menu_runs(&self, label: &str, message: Message) {
        assert_eq!(menu_line(self, label).2, runs(message), "{label}");
    }
}

fn toast_text(app: &App) -> Option<&str> {
    app.toast.as_ref().map(|toast| toast.text.as_str())
}

/// The prefs file this test app writes; each test app has its own.
fn prefs_path(app: &App) -> PathBuf {
    app.quick_slots_persistence_path
        .clone()
        .expect("the test prefs path")
}

fn slot_path(app: &App, index: usize) -> Option<&str> {
    app.quick_slots
        .occupied(index)
        .map(|slot| slot.relative_path.as_str())
}

/// Puts `relative_path` of the open workspace in slot `index`.
fn occupy_slot(app: &mut App, index: usize, relative_path: &str) {
    assert!(app.quick_slots.set(
        index,
        crate::quick_slots::QuickSlot {
            root: crate::quick_slots::workspace_key(app.workspace.as_deref().unwrap()),
            relative_path: relative_path.into(),
            context: crate::quick_slots::SlotContext::default(),
        },
    ));
}

fn reader_offset(app: &App) -> f32 {
    app.body_viewport
        .as_ref()
        .map_or(0.0, |viewport| viewport.absolute_offset().y)
}

fn settings_row_index(row: SettingsRow) -> usize {
    SettingsRow::visible()
        .iter()
        .position(|r| *r == row)
        .expect("row is visible on this platform")
}

// --- Fixtures --------------------------------------------------------------------

/// A directory under the system temp dir, removed again when the test ends
/// (also when an assertion fails). Derefs to its path.
struct TempDir(PathBuf);

impl TempDir {
    /// `rmdv-<name>-<pid>`, emptied and created, by its canonical path.
    fn new(name: &str) -> Self {
        Self(canonicalize_existing_path(Self::create(name)))
    }

    /// The same, by the path under `std::env::temp_dir()` as given.
    fn raw(name: &str) -> Self {
        Self(Self::create(name))
    }

    fn create(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("rmdv-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("fixture dir");
        dir
    }
}

impl std::ops::Deref for TempDir {
    type Target = PathBuf;

    fn deref(&self) -> &PathBuf {
        &self.0
    }
}

impl AsRef<Path> for TempDir {
    fn as_ref(&self) -> &Path {
        &self.0
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// `count` numbered paragraphs, one reader line each.
fn paragraphs(count: usize) -> String {
    (0..count)
        .map(|i| format!("Paragraph {i} with enough words to fill a reader line here.\n\n"))
        .collect()
}

/// Loads `source` as the document at `path`, as a finished file read does.
fn open_doc(app: &mut App, path: impl Into<PathBuf>, source: impl Into<String>) {
    let _ = app.update(Message::FileLoaded(Ok((path.into(), source.into()))));
}

/// Loads the file at `path` with what it holds on disk.
fn open_file(app: &mut App, path: &Path) {
    open_doc(app, path, std::fs::read_to_string(path).unwrap());
    assert_eq!(app.file.as_deref(), Some(path));
}

/// A fresh app showing `source` as the document at `path`.
fn doc_app(path: impl Into<PathBuf>, source: impl Into<String>) -> App {
    let mut app = App::default();
    open_doc(&mut app, path, source);
    app
}

fn long_doc_app() -> App {
    doc_app("/tmp/pointer-long.md", paragraphs(200))
}

/// What a click on the file tree row for `path` publishes.
fn row_click(path: &Path, is_dir: bool) -> Message {
    let path = path.to_path_buf();
    Message::TreeRowClicked { path, is_dir }
}

/// What the Zen editor publishes when `c` is typed.
fn typed(c: char) -> Message {
    use iced::widget::text_editor::{Action, Edit};
    Message::EditorAction(Action::Edit(Edit::Insert(c)))
}

/// `long_doc_app` in edit mode with one typed character.
fn dirty_app() -> App {
    let mut app = long_doc_app();
    let _ = app.update(Message::ToggleViewMode);
    let _ = app.update(typed('x'));
    assert!(app.dirty, "typing makes the file dirty");
    app
}

fn always(mut app: App) -> App {
    let _ = app.update(Message::SetToolbarMode(ToolbarMode::Always));
    app
}

/// The toolbar shows always by default; hover tests pick On hover.
fn on_hover(mut app: App) -> App {
    let _ = app.update(Message::SetToolbarMode(ToolbarMode::OnHover));
    app
}

/// Marks `url` as a loaded 200x100 image.
fn seed_image(app: &mut App, url: &str) {
    let handle = iced::widget::image::Handle::from_rgba(200, 100, vec![200u8; 200 * 100 * 4]);
    app.image_cache
        .insert(url.to_string(), ImageState::Loaded(handle));
}

/// A workspace with two files and a folder holding a third, opened with
/// the Files sidebar showing.
fn tree_fixture(tag: &str) -> (App, TempDir) {
    let dir = TempDir::new(&format!("tree-{tag}"));
    std::fs::create_dir_all(dir.join("sub")).expect("fixture dir");
    std::fs::write(dir.join("alpha.md"), "# Alpha\n").expect("alpha.md");
    std::fs::write(dir.join("beta.md"), "# Beta\n").expect("beta.md");
    std::fs::write(dir.join("sub").join("gamma.md"), "# Gamma\n").expect("gamma.md");
    let mut app = App::default();
    app.set_workspace(dir.clone(), true);
    app.sidebar_tab = SidebarTab::Files;
    (app, dir)
}

/// The index of the file tree row for `path`, when the tree shows one.
fn tree_row(app: &App, path: &Path) -> Option<usize> {
    let rows = tree::flatten_with_files(
        app.workspace_tree.as_ref().unwrap(),
        &app.workspace_sidebar_files,
        &app.expanded,
    );
    rows.iter().position(|row| row.node.path() == path)
}

fn tree_index(app: &App, path: &Path) -> usize {
    tree_row(app, path).expect("row is in the tree")
}

/// The tree fixture with `source` open as `alpha.md` in the document mind
/// map.
fn document_mindmap_app(tag: &str, source: &str) -> (App, TempDir) {
    let (mut app, dir) = tree_fixture(tag);
    open_doc(&mut app, dir.join("alpha.md"), source);
    let _ = app.update(Message::ToggleMindmap);
    assert_eq!(app.view_mode, ViewMode::Mindmap);
    (app, dir)
}

/// Answers Full Mindmap's pending workspace index with a fresh snapshot;
/// returns the folder it was for, if one was pending.
fn land_full_mindmap_workspace(app: &mut App) -> Option<PathBuf> {
    let request = app.full().pending_workspace_load.clone()?;
    let snapshot = tree::build_workspace(&request.path, app.show_hidden).unwrap();
    let path = request.path.clone();
    let _ = app.update(Message::FullMindmapWorkspaceLoaded {
        request,
        result: Ok((path.clone(), snapshot)),
    });
    Some(path)
}

/// The tree fixture in Full Mindmap with its workspace graph loaded.
fn full_mindmap_app(tag: &str) -> (App, TempDir) {
    let (mut app, dir) = tree_fixture(tag);
    let _ = app.update(Message::ToggleFullMindmap);
    // The open workspace's snapshot may be reused without a new index.
    land_full_mindmap_workspace(&mut app);
    assert!(app.full_mindmap_graph().is_some(), "graph is ready");
    (app, dir)
}

/// The bounds of the first top-level block that `pick` accepts.
fn block_bounds(ui: &mut PointerUi, app: &App, pick: impl Fn(&Block) -> bool) -> Rectangle {
    let (id, _) = app
        .ast
        .iter()
        .find(|(_, block)| pick(block))
        .expect("the block is in the document");
    ui.anchor_bounds(app, *id).expect("the block is on screen")
}

/// The bounds of the first block whose text starts with `prefix`.
fn text_block(ui: &mut PointerUi, app: &App, prefix: &str) -> Rectangle {
    block_bounds(ui, app, |b| {
        crate::plain_text::block_text(b).is_some_and(|t| t.starts_with(prefix))
    })
}

/// Tooltip labels built for the current `view`.
fn tips(ui: &mut PointerUi, app: &App) -> Vec<String> {
    let _ = tip_log::take();
    let _ = ui.text_bounds(app, "\u{0}");
    tip_log::take()
}

fn assert_tips(tips: &[String], expected: &[&str]) {
    for label in expected {
        assert!(
            tips.iter().any(|tip| tip == label),
            "missing tooltip {label:?} in {tips:?}"
        );
    }
}

// --- Context menus -------------------------------------------------------------

/// A right press at `at` through the view; the messages it publishes are
/// applied.
fn right_press(app: &mut App, ui: &mut PointerUi, at: Point) -> Vec<Message> {
    let _ = ui.move_to(app, at);
    let messages = ui.send(app, at, vec![press_event(mouse::Button::Right)]);
    apply(app, messages.clone());
    messages
}

/// Right press the sidebar row that shows `name`.
fn right_press_row(app: &mut App, ui: &mut PointerUi, name: &str) -> Vec<Message> {
    let row = ui.text_bounds(app, name).expect("the tree row shows");
    assert!(row.x < app.sidebar_width, "{name} is a sidebar row");
    right_press(app, ui, center(row))
}

/// One line of the open menu: its label, shortcut, and message.
type MenuLine = (String, Option<&'static str>, Option<String>);

/// The open menu as (label, shortcut, message) lines, each message in its
/// `Debug` form (`Message` has no `PartialEq`); separators are
/// `("-", None, None)`.
fn menu_lines(app: &App) -> Vec<MenuLine> {
    app.context_menu
        .as_ref()
        .expect("a context menu is open")
        .entries
        .iter()
        .map(|entry| match entry {
            MenuEntry::Item {
                label,
                shortcut,
                message,
            } => (
                label.clone(),
                *shortcut,
                message.as_ref().map(|m| format!("{m:?}")),
            ),
            MenuEntry::Submenu { label, .. } => (format!("{label} >"), None, None),
            MenuEntry::Separator => ("-".to_owned(), None, None),
        })
        .collect()
}

fn menu_labels(app: &App) -> Vec<String> {
    menu_lines(app).into_iter().map(|line| line.0).collect()
}

fn menu_line(app: &App, label: &str) -> MenuLine {
    menu_lines(app)
        .into_iter()
        .find(|(line, _, _)| line == label)
        .unwrap_or_else(|| panic!("no {label:?} in {:?}", menu_lines(app)))
}

/// A message in the form `menu_lines` reports it.
fn runs(message: Message) -> Option<String> {
    Some(format!("{message:?}"))
}

/// Choose the open menu's item labelled `label`, as a click on it does.
fn choose_menu_item(app: &mut App, ui: &mut PointerUi, label: &str) {
    let index = menu_labels(app)
        .iter()
        .position(|line| line == label)
        .unwrap_or_else(|| panic!("no {label:?} in {:?}", menu_labels(app)));
    apply_ui(app, ui, vec![Message::ContextMenuChoose(index)]);
    assert!(app.context_menu.is_none(), "choosing closes the menu");
}

// --- Review screenshots ----------------------------------------------------------

/// Registers the bundled text fonts, which the review screenshots draw with.
fn load_bundled_fonts() {
    let fonts = iced::advanced::graphics::text::font_system();
    let mut fonts = fonts.write().expect("font system");
    for font in crate::fonts::BUNDLED {
        fonts.load_font(std::borrow::Cow::Borrowed(font));
    }
}

/// Draws `app` in a window `height` tall, at twice the size, into the PNG
/// file `path`.
fn screenshot(app: &App, height: f32, path: &Path) {
    use iced::advanced::renderer::Headless;
    let scale = 2.0;
    let mut renderer = headless_renderer(iced::Font::with_name("Inter"));
    let size = Size::new(WINDOW.width, height);
    let mut ui = UserInterface::build(app.view(), size, Cache::default(), &mut renderer);
    let pal = app.palette;
    ui.draw(
        &mut renderer,
        &app.theme(),
        &iced::advanced::renderer::Style { text_color: pal.fg },
        mouse::Cursor::Unavailable,
    );
    let (w, h) = ((size.width * scale) as u32, (size.height * scale) as u32);
    let rgba = renderer.screenshot(iced::Size::new(w, h), scale, pal.bg);
    image::RgbaImage::from_raw(w, h, rgba)
        .expect("rgba buffer")
        .save(path)
        .expect("write png");
    eprintln!("wrote {}", path.display());
}

fn command_index(app: &App, label: &str) -> usize {
    app.filtered_commands()
        .iter()
        .position(|(l, _, _)| *l == label)
        .expect("command label")
}

// --- 1. Palette and theme row clicks behave like Enter ----------------------

#[test]
fn palette_row_click_closes_overlay_and_runs_command() {
    let mut app = App::default();
    let _ = app.update(Message::OpenCommandPalette);
    let sidebar_before = app.sidebar_open;
    let mut ui = PointerUi::new();
    let row = ui.expect_overlay_text(&app, "Toggle Sidebar");

    ui.click(&app, center(row)).apply_to(&mut app);

    assert_eq!(app.overlay, Overlay::None, "a row click closes the palette");
    assert_ne!(app.sidebar_open, sidebar_before, "the command still runs");
}

#[test]
fn theme_row_click_applies_theme_and_closes_overlay() {
    let mut app = App::default();
    let _ = app.update(Message::OpenThemePicker);
    let target = ThemePreset::Nord;
    assert_ne!(app.theme_preset, target);
    let mut ui = PointerUi::new();

    ui.click_text(&app, target.label()).apply_to(&mut app);

    assert_eq!(app.overlay, Overlay::None, "a row click closes the picker");
    assert_eq!(app.theme_preset, target, "the clicked theme is applied");
}

// --- 2. Panels are opaque; the scrim blocks hover and wheel -----------------

#[test]
fn clicking_blank_panel_space_keeps_overlays_open() {
    // Shortcut sheet: the whole card is static text.
    let mut app = App::default();
    let _ = app.update(Message::ToggleShortcuts);
    let mut ui = PointerUi::new();
    let messages = ui.click_text(&app, "Navigation");
    assert!(
        !has(&messages, |m| matches!(m, Message::CloseOverlay)),
        "a click on the shortcut sheet must not close it: {messages:?}"
    );

    // Palette: the list padding beside a row is panel space, not scrim.
    let mut app = App::default();
    let _ = app.update(Message::OpenCommandPalette);
    let mut ui = PointerUi::new();
    let row_text = ui.expect_text(&app, "Open Settings");
    // Row text starts 12 px inside the row; the list pads rows by 8 px.
    let blank = Point::new(row_text.x - 12.0 - 4.0, row_text.center_y());
    let messages = ui.click(&app, blank);
    assert!(
        !has(&messages, |m| matches!(m, Message::CloseOverlay)),
        "a click on blank palette space must not close it: {messages:?}"
    );

    // The scrim outside the panel still closes it.
    let messages = ui.click(&app, Point::new(20.0, 20.0));
    assert!(
        has(&messages, |m| matches!(m, Message::CloseOverlay)),
        "a click on the scrim closes the palette: {messages:?}"
    );
}

#[test]
fn clicking_quick_slot_confirm_card_keeps_it_open() {
    let mut app = App::default();
    app.quick_slot_replace = Some(QuickSlotReplace {
        index: 0,
        current: "a.md".into(),
        current_workspace: None,
        incoming: "b.md".into(),
        path: None,
    });
    let mut ui = PointerUi::new();
    let messages = ui.click_text(&app, "Replace Quick Slot 1?");
    assert!(
        !has(&messages, |m| matches!(m, Message::QuickSlotReplaceCancel)),
        "a click on the card must not cancel: {messages:?}"
    );
    let messages = ui.click(&app, Point::new(20.0, 20.0));
    assert!(has(&messages, |m| matches!(
        m,
        Message::QuickSlotReplaceCancel
    )));
}

#[test]
fn overlay_scrim_blocks_hover_and_wheel_to_the_reader() {
    let mut app = long_doc_app();
    let mut ui = PointerUi::new();
    // Reader text above the palette panel (the panel starts at y = 190).
    let over_text = ui
        .text_bounds(
            &app,
            "Paragraph 0 with enough words to fill a reader line here.",
        )
        .map(center)
        .unwrap_or(Point::new(320.0, 70.0));
    assert!(over_text.y < 180.0, "probe point must sit above the panel");
    let reader_cursor = ui.cursor_at(&app, over_text);

    let _ = app.update(Message::OpenCommandPalette);
    let mut ui = PointerUi::new();
    assert_ne!(
        ui.cursor_at(&app, over_text),
        reader_cursor,
        "the reader's cursor shape must not show through the scrim"
    );
    let messages = ui.wheel(&app, over_text);
    assert!(
        !has(&messages, |m| matches!(m, Message::BodyScrolled(_))),
        "wheel over the scrim must not scroll the reader: {messages:?}"
    );

    // Scrollables inside the panel still scroll.
    let row = ui.expect_text(&app, "Open Settings");
    let messages = ui.wheel(&app, center(row));
    assert!(
        has(&messages, |m| matches!(m, Message::OverlayScrolled(_))),
        "the palette list keeps wheel scrolling: {messages:?}"
    );
}

// --- 3. Hover moves the selection only after real pointer motion ------------

#[test]
fn palette_hover_moves_selection_after_pointer_motion() {
    let mut app = App::default();
    let _ = app.update(Message::OpenCommandPalette);
    let label = "Find in Document  ⌘F";
    let target = command_index(&app, label);
    let mut ui = PointerUi::new();
    let row = ui.expect_overlay_text(&app, split_command_label(label).0);
    let moved = Point::new(row.center_x() + 6.0, row.center_y());

    // The first pointer event after the overlay opens only sets a baseline:
    // a pointer resting where the list appears must not steal the selection.
    ui.move_to(&app, center(row)).apply_to(&mut app);
    assert_eq!(app.overlay_selected, 0);

    ui.move_to(&app, moved).apply_to(&mut app);
    assert_eq!(app.overlay_selected, target, "hover moved the selection");

    // Arrow keys move on; a still pointer does not take it back.
    let _ = app.update(Message::OverlayMove(1));
    assert_eq!(app.overlay_selected, target + 1);
    ui.move_to(&app, moved).apply_to(&mut app);
    assert_eq!(app.overlay_selected, target + 1);
}

// --- 4. Folder picker: rows click and double-click -------------------------

mod picker;

// --- 5. Vault search close and search buttons --------------------------------

#[test]
fn vault_page_has_close_and_search_buttons() {
    let mut app = App::default();
    app.vault_open = true;
    app.vault_query = "needle".into();
    let mut ui = PointerUi::new();

    let messages = ui.click_id(&app, "vault-search-button");
    assert!(
        has(&messages, |m| matches!(m, Message::VaultRunSearch)),
        "{messages:?}"
    );

    let messages = ui.click_id(&app, "vault-close-button");
    assert!(
        has(&messages, |m| matches!(m, Message::VaultClose)),
        "{messages:?}"
    );
    apply(&mut app, messages);
    assert!(!app.vault_open);
}

// --- 6. File finder selection stays in the rendered rows ----------------------

fn finder_app(files: usize) -> App {
    let mut app = App::default();
    app.workspace = Some(PathBuf::from("/w"));
    app.workspace_files = (0..files)
        .map(|i| PathBuf::from(format!("/w/f{i:03}.md")))
        .collect();
    app.workspace_files_rev += 1;
    let _ = app.update(Message::OpenFileFinder);
    app
}

#[test]
fn file_finder_selection_stays_within_rendered_rows() {
    let mut app = finder_app(150);
    let _ = app.update(Message::OverlayMove(1000));
    assert_eq!(app.overlay_selected, 79, "only 80 rows are rendered");

    let mut ui = PointerUi::new();
    assert_eq!(
        ui.text_containing(&app, "keep typing to narrow").as_deref(),
        Some("70 more — keep typing to narrow")
    );

    // Past the 200-result cap the count is a lower bound.
    let app = finder_app(250);
    let mut ui = PointerUi::new();
    assert_eq!(
        ui.text_containing(&app, "keep typing to narrow").as_deref(),
        Some("120+ more — keep typing to narrow")
    );

    // Under the cap there is no hint.
    let app = finder_app(10);
    let mut ui = PointerUi::new();
    assert!(ui.text_containing(&app, "keep typing to narrow").is_none());
}

// --- 7. Welcome shortcut rows are buttons --------------------------------------

#[test]
fn welcome_shortcut_rows_send_their_shortcut_message() {
    let rows: [(&str, &str, Message); 9] = [
        ("Open Folder", "⌘O", Message::OpenFolderPicker),
        ("Find File in Workspace", "⌘P", Message::OpenFileFinder),
        ("Command Palette", "⌘⇧P", Message::OpenCommandPalette),
        ("Toggle Sidebar", "⌘B", Message::ToggleSidebar),
        ("Find in Document", "⌘F", Message::ToggleSearch),
        ("Cycle Theme", "⌘T", Message::ToggleTheme),
        ("Edit / Select Text", "⌘E", Message::WelcomeNeedsFile),
        ("Fold to Level (then 0–6)", "⌘K", Message::WelcomeNeedsFile),
        ("Full Mindmap Mode", "⌘⇧M", Message::ToggleFullMindmap),
    ];
    let app = App::default();
    for (label, key, expected) in rows {
        let mut ui = PointerUi::new();
        assert!(
            ui.text_bounds(&app, key).is_some(),
            "the {key} hint stays visible"
        );
        let messages = ui.click_text(&app, label);
        let expected = format!("{expected:?}");
        assert!(
            messages.iter().any(|m| format!("{m:?}") == expected),
            "{label} must send {expected}, got {messages:?}"
        );
    }
}

#[test]
fn hover_selection_ignores_rows_that_scroll_under_a_still_pointer() {
    let mut app = App::default();
    let _ = app.update(Message::OpenCommandPalette);

    // Baseline: the first pointer report is not motion.
    let _ = app.update(Message::ListPointerMoved(Point::new(10.0, 10.0)));
    let _ = app.update(Message::OverlayHover(3));
    assert_eq!(app.overlay_selected, 0);

    let _ = app.update(Message::ListPointerMoved(Point::new(10.0, 14.0)));
    let _ = app.update(Message::OverlayHover(3));
    assert_eq!(app.overlay_selected, 3);

    // Arrow keys scroll the list; the row now under the still pointer
    // reports a hover without pointer motion.
    let _ = app.update(Message::OverlayMove(2));
    assert_eq!(app.overlay_selected, 5);
    let _ = app.update(Message::OverlayHover(4));
    assert_eq!(
        app.overlay_selected, 5,
        "a still pointer keeps the selection"
    );

    // Real motion takes it again.
    let _ = app.update(Message::ListPointerMoved(Point::new(10.0, 20.0)));
    let _ = app.update(Message::OverlayHover(4));
    assert_eq!(app.overlay_selected, 4);
}

/// A vault hit on `line` of `/w/a.md`.
fn vault_hit(line: u32) -> crate::vault_search::VaultHit {
    crate::vault_search::VaultHit {
        path: PathBuf::from("/w/a.md"),
        line,
        col_start: 0,
        col_end: 1,
        context: Vec::new(),
    }
}

#[test]
fn vault_hover_moves_cursor_only_after_pointer_motion() {
    let mut app = App::default();
    app.workspace = Some(PathBuf::from("/w"));
    let _ = app.update(Message::OpenVaultSearch);
    app.vault_results.extend((1..=3).map(vault_hit));

    let _ = app.update(Message::ListPointerMoved(Point::new(5.0, 5.0)));
    let _ = app.update(Message::VaultHover(2));
    assert_eq!(app.vault_cursor, 0, "baseline report is not motion");

    let _ = app.update(Message::ListPointerMoved(Point::new(5.0, 9.0)));
    let _ = app.update(Message::VaultHover(2));
    assert_eq!(app.vault_cursor, 2);

    let _ = app.update(Message::VaultMove(-1));
    let _ = app.update(Message::VaultHover(2));
    assert_eq!(app.vault_cursor, 1, "a still pointer keeps the cursor");

    // A stale index past the visible hits is ignored.
    let _ = app.update(Message::ListPointerMoved(Point::new(5.0, 30.0)));
    let _ = app.update(Message::VaultHover(9));
    assert_eq!(app.vault_cursor, 1);
}

#[test]
fn file_finder_more_label_counts_hidden_results() {
    assert_eq!(file_finder_more_label(80), None);
    assert_eq!(
        file_finder_more_label(81).as_deref(),
        Some("1 more — keep typing to narrow")
    );
    assert_eq!(
        file_finder_more_label(FILE_FINDER_RESULT_CAP).as_deref(),
        Some("120+ more — keep typing to narrow")
    );
}

#[test]
fn welcome_rows_that_need_a_file_say_so() {
    // Edit and Fold act on an open document; the welcome page has none.
    for label in ["Edit / Select Text", "Fold to Level (then 0–6)"] {
        let mut app = App::default();
        let mut ui = PointerUi::new();
        ui.click_text(&app, label).apply_to(&mut app);
        assert_eq!(
            toast_text(&app),
            Some("Open a file first"),
            "{label} must explain why it does nothing"
        );
        assert!(!app.fold_chord_pending, "{label} arms no fold chord");
    }
}

fn nudge_list_pointer(app: &mut App) {
    // Baseline, then real motion that no row consumed (blank list space).
    let _ = app.update(Message::ListPointerMoved(Point::new(40.0, 300.0)));
    let _ = app.update(Message::ListPointerMoved(Point::new(40.0, 304.0)));
}

#[test]
fn new_vault_results_do_not_take_the_cursor_from_a_still_pointer() {
    let mut app = App::default();
    app.workspace = Some(PathBuf::from("/w"));
    let _ = app.update(Message::OpenVaultSearch);
    nudge_list_pointer(&mut app);

    let _ = app.update(Message::VaultQueryChanged("a".into()));
    let _ = app.update(Message::VaultRunSearch);
    let _ = app.update(Message::VaultSearchDone(
        crate::vault_search::VaultResults {
            seq: app.vault_seq,
            hits: (1..=3).map(vault_hit).collect(),
            truncated: false,
        },
    ));
    // The new row under the parked pointer reports a hover with no motion.
    let _ = app.update(Message::VaultHover(2));
    assert_eq!(app.vault_cursor, 0, "Enter still opens the first match");
}

#[test]
fn narrowing_an_overlay_query_does_not_take_the_selection_from_a_still_pointer() {
    let mut app = App::default();
    let _ = app.update(Message::OpenCommandPalette);
    nudge_list_pointer(&mut app);

    let _ = app.update(Message::OverlayQueryChanged("t".into()));
    let _ = app.update(Message::OverlayHover(1));
    assert_eq!(app.overlay_selected, 0, "the first match stays selected");
}

#[test]
fn moving_inside_the_selected_row_publishes_no_row_hover() {
    let mut app = App::default();
    let _ = app.update(Message::OpenCommandPalette);
    let first = split_command_label(app.filtered_commands()[0].0).0;
    let mut ui = PointerUi::new();
    let row = ui.expect_overlay_text(&app, first);
    assert_eq!(app.overlay_selected, 0);

    let mut messages = ui.move_to(&app, center(row));
    messages.extend(ui.move_to(&app, Point::new(row.center_x() + 4.0, row.center_y())));
    assert!(
        !has(&messages, |m| matches!(m, Message::OverlayHover(_))),
        "the selected row needs no hover report, got {messages:?}"
    );

    // Other rows still report hovers.
    let second = split_command_label(app.filtered_commands()[1].0).0;
    let row = ui.expect_overlay_text(&app, second);
    let messages = ui.move_to(&app, center(row));
    assert!(has(&messages, |m| matches!(m, Message::OverlayHover(1))));
}

// --- Group 2: find bar, toasts, error card, edit focus, file drop -----------

mod group2 {
    use super::*;
    use std::time::Duration;

    // --- 1. Edit mode focuses the editor ------------------------------------

    #[test]
    fn entering_edit_mode_focuses_the_editor_so_typing_works() {
        let mut app = long_doc_app();
        let mut ui = PointerUi::new();
        let _ = ui.move_to(&app, Point::new(640.0, 400.0));

        apply_ui(&mut app, &mut ui, vec![Message::ToggleViewMode]);
        assert!(app.editor.is_some(), "⌘E enters edit mode");
        assert_eq!(ui.focused(&app, "zen-editor"), Some(true));

        let typed = ui.type_char(&app, 'x');
        assert!(
            has(&typed, |m| matches!(m, Message::EditorAction(_))),
            "a key typed right after ⌘E reaches the editor: {typed:?}"
        );
    }

    #[test]
    fn clicking_the_margin_beside_the_editor_focuses_it() {
        let mut app = long_doc_app();
        let mut ui = PointerUi::new();
        let _ = ui.move_to(&app, Point::new(640.0, 400.0));
        let _ = app.update(Message::ToggleViewMode);
        assert!(app.editor.is_some());
        // The editor column is the reading width wide and centered; x = 24 is in
        // the empty left margin.
        assert!(WINDOW.width - app.reading_max_width() > 48.0);

        let messages = ui.click(&app, Point::new(24.0, 400.0));
        apply_ui(&mut app, &mut ui, messages);

        assert_eq!(ui.focused(&app, "zen-editor"), Some(true));
    }

    // --- 2. Find bar keeps the input focused after chevron clicks -----------

    #[test]
    fn find_chevron_clicks_return_focus_to_the_search_input() {
        let mut app = long_doc_app();
        let mut ui = PointerUi::new();
        let _ = ui.move_to(&app, Point::new(640.0, 400.0));
        apply_ui(
            &mut app,
            &mut ui,
            vec![
                Message::ToggleSearch,
                Message::QueryChanged("Paragraph".into()),
            ],
        );
        assert_eq!(ui.focused(&app, "search-input"), Some(true));

        for glyph in [ic::CHEVRON_RIGHT, ic::CHEVRON_LEFT] {
            let messages = ui.click_glyph(&app, glyph);
            assert!(
                has(&messages, |m| matches!(m, Message::FindStepClicked(_))),
                "{messages:?}"
            );
            apply_ui(&mut app, &mut ui, messages);
            assert_eq!(
                ui.focused(&app, "search-input"),
                Some(true),
                "after the {glyph:?} chevron, typing and Enter go to the input"
            );
        }
    }

    // --- 3. Toasts: Save action, longer errors, close button ----------------

    #[test]
    fn dirty_guard_toast_has_a_save_button() {
        let mut app = long_doc_app();
        app.dirty = true;
        let _ = app.update(Message::Open(PathBuf::from("/tmp/pointer-other.md")));
        assert!(app.toast.as_ref().is_some_and(|t| t.text.contains("⌘S")));

        let mut ui = PointerUi::new();
        let messages = ui.click_text(&app, "Save");
        assert!(
            has(&messages, |m| matches!(m, Message::SaveFile)),
            "{messages:?}"
        );
    }

    #[test]
    fn error_toast_stays_longer_and_has_a_close_button() {
        let mut app = long_doc_app();
        app.pending_clipboard_copy = Some("/tmp/x".into());
        let _ = app.update(Message::ClipboardCopyChecked {
            expected: "/tmp/x".into(),
            actual: None,
        });
        let toast = app.toast.clone().expect("error toast");
        assert_eq!(toast_duration(&toast), Duration::from_secs(8));

        let mut ui = PointerUi::new();
        ui.click_id(&app, "toast-close").apply_to(&mut app);
        assert!(app.toast.is_none(), "the close button hides the toast");
    }

    #[test]
    fn info_toast_stays_short_without_a_close_button() {
        let mut app = long_doc_app();
        app.pending_clipboard_copy = Some("/tmp/x".into());
        let _ = app.update(Message::ClipboardCopyChecked {
            expected: "/tmp/x".into(),
            actual: Some("/tmp/x".into()),
        });
        let toast = app.toast.clone().expect("info toast");
        assert_eq!(toast_duration(&toast), Duration::from_millis(1500));
        let mut ui = PointerUi::new();
        assert!(ui.id_bounds(&app, "toast-close").is_none());
    }

    // --- 4. Open-file error card: Dismiss and Reveal in Finder --------------

    #[test]
    fn open_error_card_offers_dismiss_and_reveal() {
        let mut app = long_doc_app();
        let missing = std::env::temp_dir()
            .join("rmdv-pointer-missing")
            .join("gone.md");
        let _ = app.update(Message::Open(missing.clone()));
        let generation = app.file_refresh_generation;
        let _ = app.update(Message::FileLoadCompleted {
            generation,
            result: Err("No such file or directory".into()),
        });
        assert!(app.error.is_some());

        let mut ui = PointerUi::new();
        let messages = ui.click_text(&app, "Reveal in Finder");
        assert!(
            has(
                &messages,
                |m| matches!(m, Message::RevealPath(p) if *p == missing)
            ),
            "Reveal targets the file that failed to open: {messages:?}"
        );

        ui.click_text(&app, "Dismiss").apply_to(&mut app);
        assert!(app.error.is_none());
        assert!(
            ui.text_bounds(&app, "Couldn't open file").is_none(),
            "the card is gone"
        );
        assert_eq!(
            app.file.as_deref(),
            Some(Path::new("/tmp/pointer-long.md")),
            "the open document shows again"
        );
    }

    #[test]
    fn reveal_target_falls_back_to_the_nearest_existing_folder() {
        let base = std::env::temp_dir();
        let missing = base.join("rmdv-pointer-missing").join("gone.md");
        assert_eq!(reveal_target(&missing), base);
        assert_eq!(reveal_target(&base), base);
    }

    // --- 5. Dropped files and folders ---------------------------------------

    fn drop_fixture(tag: &str) -> (TempDir, PathBuf, PathBuf) {
        let dir = TempDir::new(&format!("drop-{tag}"));
        let (a, b) = (dir.join("a.md"), dir.join("b.md"));
        std::fs::write(&a, "# alpha\n").expect("a.md");
        std::fs::write(&b, "# beta\n").expect("b.md");
        (dir, a, b)
    }

    #[test]
    fn dropping_a_folder_opens_it_as_the_workspace() {
        let (dir, ..) = drop_fixture("folder");
        let mut app = App::default();
        apply(&mut app, vec![dropped_path_message(dir.clone())]);
        assert_eq!(app.workspace.as_deref(), Some(dir.as_path()));
        assert!(app.error.is_none(), "{:?}", app.error);
    }

    #[test]
    fn dropping_a_folder_over_settings_shows_the_workspace() {
        let (dir, ..) = drop_fixture("settings");
        let mut app = App::default();
        let _ = app.update(Message::OpenSettings);
        assert!(app.settings_open);
        apply(&mut app, vec![dropped_path_message(dir.clone())]);
        assert_eq!(app.workspace.as_deref(), Some(dir.as_path()));
        assert!(!app.settings_open, "the dropped folder is not hidden");
    }

    #[test]
    fn dropping_a_file_closes_an_open_overlay() {
        let (_dir, a, b) = drop_fixture("overlay");
        let mut app = doc_app(a, "# alpha\n");
        let _ = app.update(Message::OpenCommandPalette);
        assert_ne!(app.overlay, Overlay::None);
        let _ = app.update(dropped_path_message(b));
        assert_eq!(app.overlay, Overlay::None);
    }

    #[test]
    fn dropping_with_unsaved_zen_edits_keeps_the_edits() {
        use iced::widget::text_editor::{Action, Motion};
        let (_dir, a, b) = drop_fixture("dirty");
        let mut app = App::default();
        open_doc(&mut app, &a, "# alpha\n");
        let _ = app.update(Message::ToggleViewMode);
        let _ = app.update(Message::EditorAction(Action::Move(Motion::DocumentEnd)));
        let _ = app.update(typed('z'));
        assert!(app.dirty);
        let edited = app.editor.as_ref().map(|ed| ed.text()).expect("editor");

        apply(&mut app, vec![dropped_path_message(b)]);
        assert_eq!(app.file.as_deref(), Some(a.as_path()), "the file stays");
        assert!(app.dirty);
        assert_eq!(
            app.editor.as_ref().map(|ed| ed.text()),
            Some(edited.clone())
        );
        assert!(
            app.toast
                .as_ref()
                .and_then(|t| t.action.as_ref())
                .is_some_and(|action| matches!(action.message, Message::SaveFile)),
            "the guard toast offers Save"
        );

        let (other, ..) = drop_fixture("dirty-folder");
        apply(&mut app, vec![dropped_path_message(other.clone())]);
        assert_eq!(app.workspace.as_deref(), Some(other.as_path()));
        assert_eq!(app.file.as_deref(), Some(a.as_path()));
        assert!(app.dirty);
        assert_eq!(app.editor.as_ref().map(|ed| ed.text()), Some(edited));
    }
}

// --- Group 3: sidebar, reader, tooltips, Full Mindmap exit ------------------

mod group3 {
    use super::*;

    // --- 1. Row clicks move the tree and outline cursors ---------------------

    #[test]
    fn clicking_a_tree_file_moves_the_cursor_and_focus_to_it() {
        let (mut app, dir) = tree_fixture("click-file");
        let beta = dir.join("beta.md");
        let _ = app.update(Message::TreeMove(1));
        assert!(app.tree_cursor_shown, "arrow keys show the cursor");
        let before = app.tree_cursor;
        let mut ui = PointerUi::new();
        let row = ui.expect_text(&app, "beta.md");
        assert!(row.x < app.sidebar_width);

        ui.click(&app, center(row)).apply_to(&mut app);

        assert_ne!(before, tree_index(&app, &beta));
        assert_eq!(
            app.tree_cursor,
            tree_index(&app, &beta),
            "cursor follows the click"
        );
        assert!(!app.tree_cursor_shown, "a click hides the keyboard cursor");
        // The click's open completes; Reveal/Copy follow the open file.
        open_doc(&mut app, &beta, "# Beta\n");
        assert_eq!(app.focused_file_path(), Some(beta), "Reveal/Copy act on it");
    }

    #[test]
    fn clicking_a_tree_folder_moves_the_cursor_and_toggles_it() {
        let (mut app, dir) = tree_fixture("click-folder");
        let sub = dir.join("sub");
        let alpha = dir.join("alpha.md");
        // Keyboard cursor on a file: Reveal would act on it.
        app.tree_cursor = tree_index(&app, &alpha);
        app.tree_cursor_shown = true;
        let mut ui = PointerUi::new();

        ui.click_text(&app, "sub").apply_to(&mut app);

        assert!(app.expanded.contains(&sub), "the folder opens");
        assert_eq!(app.tree_cursor, tree_index(&app, &sub));
        assert!(!app.tree_cursor_shown);
        assert_ne!(
            app.focused_file_path(),
            Some(alpha),
            "the old cursor row no longer drives Reveal/Copy"
        );
    }

    #[test]
    fn clicking_an_outline_row_moves_the_outline_cursor() {
        let (mut app, dir) = tree_fixture("click-outline");
        open_doc(
            &mut app,
            dir.join("alpha.md"),
            "# Outline One\n\ntext\n\n## Outline Two\n\ntext\n\n## Outline Three\n\ntext\n",
        );
        app.sidebar_tab = SidebarTab::Outline;
        assert_eq!(app.outline_cursor, 0);
        let mut ui = PointerUi::new();
        let row = ui.expect_text(&app, "Outline Three");
        assert!(
            row.x < app.sidebar_width,
            "the sidebar row, not the heading"
        );

        ui.click(&app, center(row)).apply_to(&mut app);

        assert_eq!(app.outline_cursor, 2);
    }

    // --- 4. Icon-button tooltips name the action and its shortcut ----------

    #[test]
    fn action_tip_label_joins_action_and_shortcut() {
        assert_eq!(
            tip_log::label("Command Palette", Some("⌘⇧P")),
            "Command Palette  ⌘⇧P"
        );
        assert_eq!(tip_log::label("Copy Code", None), "Copy Code");
    }

    #[test]
    fn sidebar_header_tooltips_name_their_actions() {
        let (app, _dir) = tree_fixture("tips-sidebar");
        let mut ui = PointerUi::new();
        assert_tips(
            &tips(&mut ui, &app),
            &[
                "Command Palette  ⌘⇧P",
                "Settings  ⌘,",
                "Hide Sidebar  ⌘B",
                "Switch Tab  ← →",
            ],
        );
    }

    #[test]
    fn find_bar_tooltips_name_their_actions() {
        let mut app = long_doc_app();
        let _ = app.update(Message::ToggleSearch);
        let mut ui = PointerUi::new();
        assert_tips(
            &tips(&mut ui, &app),
            &["Previous Match  ⇧↩", "Next Match  ↩", "Close Find  Esc"],
        );
    }

    #[test]
    fn picker_and_viewer_tooltips_name_their_actions() {
        let dir = TempDir::raw("tips-picker");
        std::fs::create_dir_all(dir.join("child")).unwrap();
        let mut app = App::default();
        app.overlay = Overlay::FolderPicker;
        app.picker = Some(Picker::new(Some(dir.clone()), PickerMode::OpenAny, false));
        let mut ui = PointerUi::new();
        assert_tips(&tips(&mut ui, &app), &["Home Folder", "Parent Folder  ←"]);

        let mut app = long_doc_app();
        let _ = app.update(Message::OpenImageZoom("/tmp/rmdv-tips.png".into()));
        assert_eq!(app.overlay, Overlay::ImageZoom);
        let mut ui = PointerUi::new();
        assert_tips(&tips(&mut ui, &app), &["Close  Esc"]);

        let mut app = App::default();
        let _ = app.update(Message::OpenSettings);
        let mut ui = PointerUi::new();
        assert_tips(&tips(&mut ui, &app), &["Close Settings  Esc"]);
    }

    #[test]
    fn code_copy_button_has_a_tooltip() {
        let app = doc_app(
            "/tmp/pointer-code.md",
            "# Code\n\n```rust\nfn main() {}\n```\n",
        );
        let mut ui = PointerUi::new();
        assert_tips(&tips(&mut ui, &app), &["Copy Code"]);
    }

    // --- 2. Heading rows: only the chevron folds -----------------------------

    fn heading_app() -> App {
        doc_app(
            "/tmp/pointer-heading.md",
            "# Fold Me\n\nbody text\n\n## Next Part\n\nmore text\n",
        )
    }

    #[test]
    fn clicking_blank_heading_space_does_not_fold() {
        let mut app = heading_app();
        let mut ui = PointerUi::new();
        // The first heading's fold chevron is drawn even while hidden.
        let chevron = ui.expect_glyph(&app, ic::CHEVRON_DOWN);
        // Between the short heading text and the chevron at the row's end.
        let blank = Point::new(chevron.x - 150.0, chevron.center_y());
        ui.move_to(&app, blank).apply_to(&mut app);

        assert_ne!(
            ui.cursor_at(&app, blank),
            mouse::Interaction::Pointer,
            "blank heading space does not look clickable"
        );
        let messages = ui.click(&app, blank);
        assert!(
            !has(&messages, |m| matches!(m, Message::ToggleFold(_))),
            "a click right of the heading text must not fold: {messages:?}"
        );
    }

    #[test]
    fn heading_chevron_has_a_24px_hit_target_and_a_tooltip() {
        let mut app = heading_app();
        let mut ui = PointerUi::new();
        let chevron = ui.expect_glyph(&app, ic::CHEVRON_DOWN);
        // Hover shows the chevron.
        ui.move_to(&app, chevron.center()).apply_to(&mut app);
        assert!(
            tips(&mut ui, &app).iter().any(|t| t == "Collapse section"),
            "the chevron names its action"
        );

        // 10 px off the glyph's center, inside a 24x24 target.
        let near = Point::new(chevron.center_x() - 10.0, chevron.center_y() + 10.0);
        assert_eq!(ui.cursor_at(&app, near), mouse::Interaction::Pointer);
        let messages = ui.click(&app, near);
        assert!(
            has(&messages, |m| matches!(m, Message::ToggleFold(_))),
            "the chevron folds: {messages:?}"
        );
        apply(&mut app, messages);
        assert!(
            tips(&mut ui, &app).iter().any(|t| t == "Expand section"),
            "a folded heading offers Expand"
        );
    }

    // --- 3. Reader images show the zoom-in cursor ----------------------------

    #[test]
    fn reader_images_show_the_zoom_in_cursor() {
        let url = "https://example.com/pointer.png";
        let mut app = doc_app(
            "/tmp/pointer-image.md",
            format!("Intro\n\n![a picture]({url})\n\nOutro\n"),
        );
        seed_image(&mut app, url);
        let mut ui = PointerUi::new();
        let bounds = block_bounds(&mut ui, &app, |b| matches!(b, Block::Image { .. }));
        let over = Point::new(bounds.x + 20.0, bounds.center_y());

        assert_eq!(ui.cursor_at(&app, over), mouse::Interaction::ZoomIn);
        let messages = ui.click(&app, over);
        assert!(has(&messages, |m| matches!(
            m,
            Message::OpenImageZoom(u) if u == url
        )));
    }

    // Back, the parent folder, and the panel toggle are toolbar buttons in
    // Full Mindmap (P8b); their tests live in `pointer_tests/toolbar.rs`.

    // --- Review fixes ------------------------------------------------------

    #[test]
    fn a_hidden_tree_cursor_leaves_reveal_and_copy_on_the_open_file() {
        let (mut app, dir) = tree_fixture("hidden-cursor");
        let alpha = dir.join("alpha.md");
        let beta = dir.join("beta.md");
        let _ = app.update(row_click(&alpha, false));
        assert_eq!(app.tree_cursor, tree_index(&app, &alpha));
        assert!(!app.tree_cursor_shown);
        // beta opens some other way (finder, link, Quick Slot).
        open_doc(&mut app, &beta, "# Beta\n");
        assert_eq!(app.file.as_deref(), Some(beta.as_path()));
        assert!(app.sidebar_open && app.sidebar_tab == SidebarTab::Files);

        assert_eq!(
            app.focused_file_path(),
            Some(beta),
            "Reveal/Copy act on the open file, not the hidden cursor row"
        );

        // Copy Tree Path shows the row it copied.
        let _ = app.update(Message::CopyTreePath);
        assert!(app.tree_cursor_shown, "the copied row is shown");
    }

    #[test]
    fn reader_tooltips_wait_before_they_open() {
        let app = doc_app(
            "/tmp/pointer-tip-delay.md",
            "# Heading\n\ntext\n\n```rust\nfn main() {}\n```\n",
        );
        let mut ui = PointerUi::new();
        let _ = tip_log::take_delays();
        let _ = ui.text_bounds(&app, "\u{0}");
        let delays = tip_log::take_delays();
        for label in ["Copy Code", "Collapse section"] {
            let delay = delays
                .iter()
                .find(|(tip, _)| tip == label)
                .map(|(_, delay)| *delay)
                .unwrap_or_else(|| panic!("missing tooltip {label:?} in {delays:?}"));
            assert!(
                delay >= std::time::Duration::from_millis(300),
                "{label} opens after a sweep-proof delay, got {delay:?}"
            );
        }
        // Chrome icon buttons keep their instant tooltips.
        assert!(delays
            .iter()
            .filter(|(tip, _)| tip.starts_with("Hide Sidebar") || tip.starts_with("Settings"))
            .all(|(_, delay)| delay.is_zero()));
    }
}

// --- P2: the top toolbar ------------------------------------------------------

mod toolbar;

// --- P2 group 2: window and lifecycle ---------------------------------------

mod window;

// --- P3: navigation history ---------------------------------------------------

mod history;

// --- P3 group 2: links --------------------------------------------------------

mod links;

// --- Polish: sidebar peek at the left window edge --------------------------

mod sidebar_peek;

// --- P4: the mind map pointer model -------------------------------------------

mod mindmap;

// --- P5: the image and diagram viewer ---------------------------------------

mod viewer;

// --- P5: reader and editor gestures -------------------------------------------

mod gestures;

// --- P6: the shared context menu --------------------------------------------

mod context_menu;

// --- P6: the file tree context menu -----------------------------------------

mod tree_menu;

// --- P6: file operations from the file tree --------------------------------

mod tree_ops;

// --- P6: double clicks in the sidebar -----------------------------------------

mod tree_double_click;

// --- P6: the reader's context menu -------------------------------------------

mod reader_menu;

// --- P6: the Zen editor's context menu -----------------------------------------

mod editor_menu;

// --- P6: mind map context menus ---------------------------------------------

mod mindmap_menu;

// --- P6: outline, vault, and finder context menus -----------------------------

mod list_menus;

// --- P6: the Quick Slot context menu ----------------------------------------

mod slot_menu;

// --- P7: reader selection with the pointer ------------------------------------

mod reader_select;

// --- P7: reader affordances (copy buttons, checkboxes, scrollbar, tables) ----

mod reader_affordances;

// --- P7: the outline follows the reader -----------------------------------

mod outline_spy;

// --- P7: the sidebar divider ------------------------------------------------

mod sidebar_divider;

// --- P7: the Quick Slots popover --------------------------------------------

mod slot_popover;

// --- P7: hit targets and button states ----------------------------------------

mod hit_targets;

// --- P7: footer pill, shortcut sheet, palette caps, and clear buttons -----

mod chrome_affordances;

// --- P8: window frame persistence ------------------------------------------

mod window_frame;

// --- P8b: global Quick Slots -------------------------------------------------

mod global_slots;
