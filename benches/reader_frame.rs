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
//! - `open`: read result → first laid-out and drawn frame, parse included.
//! - `idle`: redraw after a message that changes nothing on screen.
//! - `scroll`: one wheel step, median / p95 over a scroll through the document.

use iced::advanced::renderer::Headless;
use iced::{mouse, Event, Font, Pixels, Point, Size};
use iced_runtime::user_interface::{Cache, UserInterface};
use rmdv::app::{App, Message};
use std::fmt::Write as _;
use std::time::{Duration, Instant};

const SIZE: Size = Size::new(1280.0, 800.0);
const AT: Point = Point::new(640.0, 400.0);
const SCROLL_STEPS: usize = 120;
/// Stop a measurement early once it has run this long.
const BUDGET: Duration = Duration::from_secs(6);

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
        }
    }

    /// Runs `message` and everything it leads to, except timers: tasks still
    /// pending after `patience` are dropped.
    fn dispatch(&mut self, message: Message, patience: Duration) {
        use iced::futures::StreamExt;
        let mut queue = vec![message];
        while let Some(message) = queue.pop() {
            let task = self.app.update(message);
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
                    iced_runtime::Action::Widget(mut op) => self.operate(op.as_mut()),
                    _ => {}
                }
            }
        }
    }

    fn operate(&mut self, op: &mut dyn iced::advanced::widget::Operation) {
        let mut ui = UserInterface::build(
            self.app.view(),
            SIZE,
            self.cache.take().unwrap_or_default(),
            &mut self.renderer,
        );
        ui.operate(&self.renderer, op);
        self.cache = Some(ui.into_cache());
    }

    /// One frame as the event loop runs it: `events` through the widgets that
    /// are already on screen, their messages through the app, a rebuilt and
    /// laid-out view if there were any, a redraw event, and the draw. The
    /// view the events go to is built off the clock: the event loop still has
    /// it from the frame before.
    fn frame(&mut self, events: &[Event]) -> Duration {
        let mut messages = Vec::new();
        let mut spent = Duration::ZERO;
        if !events.is_empty() {
            let mut ui = UserInterface::build(
                self.app.view(),
                SIZE,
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
        for message in messages.drain(..) {
            let _ = self.app.update(message);
        }
        let mut ui = UserInterface::build(
            self.app.view(),
            SIZE,
            self.cache.take().unwrap_or_default(),
            &mut self.renderer,
        );
        let _ = ui.update(
            &[Event::Window(iced::window::Event::RedrawRequested(started))],
            mouse::Cursor::Available(AT),
            &mut self.renderer,
            &mut NoClipboard,
            &mut messages,
        );
        ui.draw(
            &mut self.renderer,
            &iced::Theme::Light,
            &iced::advanced::renderer::Style {
                text_color: iced::Color::BLACK,
            },
            mouse::Cursor::Available(AT),
        );
        self.cache = Some(ui.into_cache());
        spent += started.elapsed();
        for message in messages {
            let _ = self.app.update(message);
        }
        spent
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
    let t = Instant::now();
    d.dispatch(
        Message::FileLoaded(Ok((path, source.to_string()))),
        Duration::from_secs(30),
    );
    d.frame(&[]);
    let open = ms(t.elapsed());

    let mut idle = sample(60, || d.frame(&[]));
    let wheel = [
        Event::Mouse(mouse::Event::CursorMoved { position: AT }),
        Event::Mouse(mouse::Event::WheelScrolled {
            delta: mouse::ScrollDelta::Pixels { x: 0.0, y: -120.0 },
        }),
    ];
    let mut scroll = sample(SCROLL_STEPS, || d.frame(&wheel));
    println!(
        "{name:<16} {:>8} KB  open {open:>9.2} ms   idle {:>8.3} ms   scroll {:>8.3} / {:>8.3} ms",
        source.len() / 1024,
        percentile(&mut idle, 0.5),
        percentile(&mut scroll, 0.5),
        percentile(&mut scroll, 0.95),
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
