//! What the reader costs per frame, headless: the real `App` drives
//! `update` → `view` → layout → draw the way the event loop does, on the
//! tiny-skia renderer (primitives are recorded, not rasterized).
//!
//! ```text
//! cargo bench --bench reader_frame              # every document
//! cargo bench --bench reader_frame -- table     # only names containing "table"
//! RMDV_BENCH_FILE=notes.md cargo bench --bench reader_frame -- file
//! ```
//!
//! - `open`: read result → first laid-out and drawn frame, parse included;
//!   then → everything in place, the colors of long code included.
//! - `idle`: redraw after a message that changes nothing on screen.
//! - `scroll`: one wheel step, median / p95 over a scroll through the document.
//! - `resize`: a frame of a window resize, median / p95.
//! - `find`: a query in the find bar → its results on screen.
//! - `reload`: the file changed on disk by one word → the new text on screen.
//! - `edit`: ⌘E → the source editor's first frame.
//! - `type`: one key in the middle of the source → the letter drawn, median /
//!   p95. The editor's own state, undo history included, is part of it.
//! - `heap`: live heap the open document adds, and the peak while it opened;
//!   then what the source editor adds to it.
//!
//! The first line is a cold start: the app's state and first frame in a fresh
//! process, fonts included, without the window and the GPU.

use iced::advanced::renderer::Headless;
use iced::advanced::widget::operation::{Operation, Outcome};
use iced::futures::{FutureExt, StreamExt};
use iced::{keyboard, mouse, Event, Font, Pixels, Point, Size};
use iced_runtime::user_interface::{Cache, UserInterface};
use rmdv::app::{App, Message};
use std::alloc::{GlobalAlloc, Layout, System};
use std::fmt::Write as _;
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
use std::time::{Duration, Instant};

const SIZE: Size = Size::new(1280.0, 800.0);
const AT: Point = Point::new(640.0, 400.0);
const SCROLL_STEPS: usize = 120;
const TYPED_KEYS: usize = 60;
/// Stop a measurement early once it has run this long.
const BUDGET: Duration = Duration::from_secs(6);

/// Passes a frame may take to settle; what is left goes to the next frame.
const MAX_PASSES: usize = 4;

/// Counts live heap bytes, the same way on every system.
struct Counting;
static LIVE: AtomicUsize = AtomicUsize::new(0);
static PEAK: AtomicUsize = AtomicUsize::new(0);

fn grew(by: usize) {
    PEAK.fetch_max(LIVE.fetch_add(by, Relaxed) + by, Relaxed);
}

// SAFETY: every call goes to `System` unchanged; the counters are only read.
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        grew(layout.size());
        System.alloc(layout)
    }
    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        grew(layout.size());
        System.alloc_zeroed(layout)
    }
    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        LIVE.fetch_sub(layout.size(), Relaxed);
        System.dealloc(ptr, layout)
    }
    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        grew(new_size);
        LIVE.fetch_sub(layout.size(), Relaxed);
        System.realloc(ptr, layout, new_size)
    }
}

#[global_allocator]
static ALLOCATOR: Counting = Counting;

fn mb(bytes: usize) -> f64 {
    bytes as f64 / (1024.0 * 1024.0)
}

struct NoClipboard;
impl iced::advanced::Clipboard for NoClipboard {
    fn read(&self, _: iced::advanced::clipboard::Kind) -> Option<String> {
        None
    }
    fn write(&mut self, _: iced::advanced::clipboard::Kind, _: String) {}
}

struct Driver {
    app: App,
    renderer: iced::Renderer,
    cache: Option<Cache>,
    runtime: tokio::runtime::Runtime,
    size: Size,
    /// Messages the last frame left for this one.
    pending: Vec<Message>,
}

impl Driver {
    fn new() -> Self {
        let renderer = iced::futures::executor::block_on(<iced::Renderer as Headless>::new(
            Font::DEFAULT,
            Pixels(16.0),
            Some("tiny-skia"),
        ))
        .expect("headless tiny-skia renderer");
        Self {
            app: App::default(),
            renderer,
            cache: Some(Cache::default()),
            runtime: tokio::runtime::Runtime::new().expect("tokio runtime"),
            size: SIZE,
            pending: Vec::new(),
        }
    }

    /// Runs `message` and everything it leads to, except timers: tasks still
    /// pending after `patience` are dropped.
    fn dispatch(&mut self, message: Message, patience: Duration) {
        self.dispatch_seen(message, patience, |_| false);
    }

    /// [`Self::dispatch`] that also draws a frame as soon as `seen` holds,
    /// and says how long that took.
    fn dispatch_seen(
        &mut self,
        message: Message,
        patience: Duration,
        seen: impl Fn(&App) -> bool,
    ) -> Option<Duration> {
        let started = Instant::now();
        let mut shown = None;
        let mut queue = vec![message];
        while let Some(message) = queue.pop() {
            let task = self.app.update(message);
            if shown.is_none() && seen(&self.app) {
                self.frame(&[]);
                shown = Some(started.elapsed());
            }
            let Some(mut stream) = iced_runtime::task::into_stream(task) else {
                continue;
            };
            let deadline = Instant::now() + patience;
            while let Ok(Some(action)) = self
                .runtime
                .block_on(async { tokio::time::timeout_at(deadline.into(), stream.next()).await })
            {
                match action {
                    iced_runtime::Action::Output(m) => queue.push(m),
                    iced_runtime::Action::Widget(op) => self.operate(op),
                    _ => {}
                }
            }
        }
        shown
    }

    fn operate(&mut self, op: Box<dyn Operation>) {
        let mut ui = UserInterface::build(
            self.app.view(),
            self.size,
            self.cache.take().unwrap_or_default(),
            &mut self.renderer,
        );
        operate(&mut ui, &self.renderer, op);
        self.cache = Some(ui.into_cache());
    }

    /// One frame as the event loop runs it: `events` through the widgets that
    /// are already on screen, then their messages through the app, a rebuilt
    /// and laid-out view, the widget operations the app asked for, and a
    /// redraw event, again while that brings new messages; then the draw. The
    /// view the events go to is built off the clock: the event loop still has
    /// it from the frame before.
    fn frame(&mut self, events: &[Event]) -> Duration {
        let mut spent = Duration::ZERO;
        let mut messages = std::mem::take(&mut self.pending);
        if !events.is_empty() {
            let mut ui = UserInterface::build(
                self.app.view(),
                self.size,
                self.cache.take().unwrap_or_default(),
                &mut self.renderer,
            );
            let started = Instant::now();
            let _ = ui.update(
                events,
                mouse::Cursor::Available(AT),
                &mut self.renderer,
                &mut NoClipboard,
                &mut messages,
            );
            self.cache = Some(ui.into_cache());
            spent += started.elapsed();
        }
        let started = Instant::now();
        for pass in 1..=MAX_PASSES {
            // Timers inside a task need the runtime; they do not finish here.
            let _runtime = self.runtime.enter();
            let tasks: Vec<_> = messages
                .drain(..)
                .filter_map(|message| iced_runtime::task::into_stream(self.app.update(message)))
                .collect();
            let mut ui = UserInterface::build(
                self.app.view(),
                self.size,
                self.cache.take().unwrap_or_default(),
                &mut self.renderer,
            );
            for mut task in tasks {
                while let Some(Some(action)) = task.next().now_or_never() {
                    match action {
                        iced_runtime::Action::Output(message) => messages.push(message),
                        iced_runtime::Action::Widget(op) => {
                            operate(&mut ui, &self.renderer, op);
                        }
                        _ => {}
                    }
                }
            }
            let _ = ui.update(
                &[Event::Window(iced::window::Event::RedrawRequested(started))],
                mouse::Cursor::Available(AT),
                &mut self.renderer,
                &mut NoClipboard,
                &mut messages,
            );
            let last = messages.is_empty() || pass == MAX_PASSES;
            if last {
                ui.draw(
                    &mut self.renderer,
                    &iced::Theme::Light,
                    &iced::advanced::renderer::Style {
                        text_color: iced::Color::BLACK,
                    },
                    mouse::Cursor::Available(AT),
                );
            }
            self.cache = Some(ui.into_cache());
            if last {
                break;
            }
        }
        self.pending = messages;
        spent + started.elapsed()
    }
}

/// Runs an operation to its end: finishing it is what hands its result back
/// to the task that asked.
fn operate(
    ui: &mut UserInterface<'_, Message, iced::Theme, iced::Renderer>,
    renderer: &iced::Renderer,
    op: Box<dyn Operation>,
) {
    let mut next = Some(op);
    while let Some(mut op) = next.take() {
        ui.operate(renderer, op.as_mut());
        if let Outcome::Chain(chained) = op.finish() {
            next = Some(chained);
        }
    }
}

fn ms(d: Duration) -> f64 {
    d.as_secs_f64() * 1000.0
}

fn percentile(samples: &mut [Duration], p: f64) -> f64 {
    samples.sort();
    ms(samples[((samples.len() - 1) as f64 * p) as usize])
}

fn sample(n: usize, mut frame: impl FnMut() -> Duration) -> Vec<Duration> {
    let started = Instant::now();
    let mut out = Vec::with_capacity(n);
    for _ in 0..n {
        out.push(frame());
        if started.elapsed() > BUDGET {
            break;
        }
    }
    out
}

/// `update` and then a frame, as a message from a key or a file watcher runs.
fn timed(d: &mut Driver, message: Message, patience: Duration) -> f64 {
    let t = Instant::now();
    d.dispatch(message, patience);
    d.frame(&[]);
    ms(t.elapsed())
}

fn key(letter: &str) -> Event {
    let logical = keyboard::Key::Character(letter.into());
    Event::Keyboard(keyboard::Event::KeyPressed {
        key: logical.clone(),
        modified_key: logical,
        physical_key: keyboard::key::Physical::Unidentified(
            keyboard::key::NativeCode::Unidentified,
        ),
        location: keyboard::Location::Standard,
        modifiers: keyboard::Modifiers::default(),
        text: Some(letter.into()),
        repeat: false,
    })
}

fn cold_start() {
    let t = Instant::now();
    let mut d = Driver::new();
    d.frame(&[]);
    println!("cold start        first frame {:>8.2} ms", ms(t.elapsed()));
}

fn measure(name: &str, ext: &str, source: &str) {
    let mut d = Driver::new();
    // A first document warms the fonts, so `open` is the document's own cost.
    let warm = std::path::PathBuf::from("/tmp/rmdv-bench-warm.md");
    d.dispatch(
        Message::FileLoaded(Ok((warm, "# Warm\n\nText `code` **b**.\n".into()))),
        Duration::from_millis(200),
    );
    d.frame(&[]);

    let path = std::path::PathBuf::from(format!("/tmp/rmdv-bench-{name}.{ext}"));
    let load = |text: String| Message::FileLoaded(Ok((path.clone(), text)));
    let message = load(source.to_string());
    let before = LIVE.load(Relaxed) - source.len();
    PEAK.store(before, Relaxed);
    let started = Instant::now();
    let shown = d.dispatch_seen(message, Duration::from_secs(30), |app| {
        app.file.as_ref() == Some(&path)
    });
    d.frame(&[]);
    let settled = ms(started.elapsed());
    let open = ms(shown.expect("the document opened"));
    let held = mb(LIVE.load(Relaxed).saturating_sub(before));
    let peak = mb(PEAK.load(Relaxed).saturating_sub(before));

    let mut idle = sample(60, || d.frame(&[]));
    let wheel = [
        Event::Mouse(mouse::Event::CursorMoved { position: AT }),
        Event::Mouse(mouse::Event::WheelScrolled {
            delta: mouse::ScrollDelta::Pixels { x: 0.0, y: -120.0 },
        }),
    ];
    let mut scroll = sample(SCROLL_STEPS, || d.frame(&wheel));
    println!(
        "{name:<16} {:>8} KB  open {open:>7.2} / {settled:>7.2} ms   idle {:>8.3} ms   scroll {:>8.3} / {:>8.3} ms",
        source.len() / 1024,
        percentile(&mut idle, 0.5),
        percentile(&mut scroll, 0.5),
        percentile(&mut scroll, 0.95),
    );

    let mut width = SIZE.width;
    let mut resize = sample(40, || {
        width -= 6.0;
        d.size.width = width;
        d.frame(&[Event::Window(iced::window::Event::Resized(d.size))])
    });
    d.size = SIZE;
    d.frame(&[]);

    d.dispatch(Message::ToggleSearch, Duration::from_millis(50));
    d.frame(&[]);
    // Enter runs a search that typing has only scheduled; no pause is timed.
    let _ = d.app.update(Message::QueryChanged("section 7".into()));
    let find = timed(&mut d, Message::NextMatch, Duration::ZERO);
    d.dispatch(Message::ToggleSearch, Duration::from_millis(50));
    d.frame(&[]);

    let mut middle = source.len() / 2;
    while !source.is_char_boundary(middle) {
        middle += 1;
    }
    let middle = source[middle..].find(' ').map_or(middle, |i| middle + i);
    let changed = format!("{} word{}", &source[..middle], &source[middle..]);
    let message = load(changed);
    let reload = timed(&mut d, message, Duration::from_secs(30));
    println!(
        "{:<28}  resize {:>7.2} / {:>7.2} ms   find {find:>8.2} ms   reload {reload:>8.2} ms   \
         heap {held:>6.1} MB, peak {peak:>6.1} MB",
        "",
        percentile(&mut resize, 0.5),
        percentile(&mut resize, 0.95),
    );

    d.dispatch(load(source.to_string()), Duration::from_secs(30));
    d.frame(&[]);
    // The document before is freed on another thread; let that finish.
    std::thread::sleep(Duration::from_millis(100));
    let before = LIVE.load(Relaxed);
    let edit = timed(&mut d, Message::ToggleViewMode, Duration::ZERO);
    let held = mb(LIVE.load(Relaxed).saturating_sub(before));
    if d.app.editor.is_none() {
        return;
    }
    let line = source[..middle].lines().count();
    for _ in 0..line / 20 {
        let _ = d.app.update(Message::EditorAction(
            iced::widget::text_editor::Action::Move(iced::widget::text_editor::Motion::PageDown),
        ));
    }
    d.frame(&[]);
    d.frame(&[]);
    let mut typed = 0;
    let mut typing = sample(TYPED_KEYS, || {
        typed += 1;
        d.frame(&[key(if typed % 6 == 0 { " " } else { "e" })])
    });
    let text = d.app.editor.as_ref().map(|e| e.text()).unwrap_or_default();
    assert!(text.contains("eeeee "), "the keys reached the editor");
    println!(
        "{:<28}  edit {edit:>9.2} ms   type {:>8.3} / {:>8.3} ms   heap {held:>6.1} MB",
        "",
        percentile(&mut typing, 0.5),
        percentile(&mut typing, 0.95),
    );
}

const LATIN: &str = "This is a paragraph with **bold** and *italic* words, some `inline code`, \
    and a [link](https://example.com) that wraps over a couple of lines in the reading column.";
const CJK: &str = "這是一段中文內容，包含**粗體**與`程式碼`，還有一個[連結](https://example.com)，\
    用來測試閱讀欄位裡的換行與標點擠壓（例如括號、頓號），句子長度大約兩行。";

fn prose(paragraphs: usize, text: &str) -> String {
    let mut s = String::new();
    for i in 0..paragraphs {
        if i % 12 == 0 {
            let _ = write!(s, "## Section {}\n\n", i / 12);
        }
        let _ = write!(s, "P{i} {text}\n\n");
    }
    s
}

fn list(items: usize) -> String {
    (0..items).fold(String::new(), |mut s, i| {
        let _ = writeln!(
            s,
            "- [{}] Item {i}: {LATIN}",
            if i % 3 == 0 { "x" } else { " " }
        );
        s
    })
}

fn table(rows: usize) -> String {
    let mut s = String::from("| Id | Name | Status | Notes |\n|---|---|---|---|\n");
    for i in 0..rows {
        let _ = writeln!(
            s,
            "| {i} | Row **{i}** | `open` | A short note about row {i} |"
        );
    }
    s
}

fn code(lines: usize) -> String {
    let mut s = String::from("```rust\n");
    for i in 0..lines {
        let _ = writeln!(
            s,
            "    let value_{i} = compute(\"key {i}\", {i}) + offset; // step {i}"
        );
    }
    s.push_str("```\n");
    s
}

fn json(entries: usize) -> String {
    let rows: Vec<String> = (0..entries)
        .map(|i| format!("  {{\"id\": {i}, \"name\": \"entry {i}\", \"ok\": true}}"))
        .collect();
    format!("[\n{}\n]\n", rows.join(",\n"))
}

fn main() {
    let filter: Vec<String> = std::env::args()
        .skip(1)
        .filter(|a| !a.starts_with("--"))
        .collect();
    let wanted = |name: &str| filter.is_empty() || filter.iter().any(|f| name.contains(f.as_str()));
    let docs: [(&str, &str, fn() -> String); 8] = [
        ("note", "md", || prose(40, LATIN)),
        ("prose-250", "md", || prose(230, LATIN)),
        ("prose-10k", "md", || prose(10_000, LATIN)),
        ("cjk-10k", "md", || prose(10_000, CJK)),
        ("list-2k", "md", || list(2_000)),
        ("table-1k", "md", || table(1_000)),
        ("code-5k", "md", || code(5_000)),
        ("json-2k", "json", || json(2_000)),
    ];
    cold_start();
    for (name, ext, source) in docs {
        if wanted(name) {
            measure(name, ext, &source());
        }
    }
    if let Some(path) = std::env::var_os("RMDV_BENCH_FILE") {
        let path = std::path::PathBuf::from(path);
        let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("md");
        match std::fs::read_to_string(&path) {
            Ok(source) => measure("file", ext, &source),
            Err(e) => eprintln!("{}: {e}", path.display()),
        }
    }
}
