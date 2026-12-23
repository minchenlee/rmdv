//! Gates 1–4 of the WYSIWYG spec (section 10) at the app layer. Every
//! test name starts with `rich_gate`. The model-layer versions of gates 1
//! and 2 live in `doc/gate_tests.rs`.
//!
//! Edits go through `App::update(Message::Rich(..))`, as the surface
//! reports them. Set `RICH_GATE_SHOTS=<dir>` to write the gate 4
//! screenshots (flag off, flag on, difference).

use super::*;
use crate::doc::NodeId;
use crate::edit::{Action, Edit, Mark, Motion, TextPos};
use iced::{mouse, Size};
use iced_runtime::user_interface::{Cache, UserInterface};
use std::ops::Range;
use std::path::Path;
use std::time::Instant;

fn fixtures() -> Vec<PathBuf> {
    fn walk(dir: &Path, out: &mut Vec<PathBuf>) {
        let Ok(entries) = std::fs::read_dir(dir) else {
            return;
        };
        for e in entries.flatten() {
            let p = e.path();
            if p.is_dir() {
                walk(&p, out);
            } else if p.extension().is_some_and(|x| x == "md") {
                out.push(p);
            }
        }
    }
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut out = Vec::new();
    walk(&root.join("demo"), &mut out);
    walk(&root.join("tests"), &mut out);
    out.sort();
    out
}

fn rd(app: &App) -> &rich::RichDoc {
    app.rich.doc.as_ref().expect("a WYSIWYG document")
}

fn act(app: &mut App, action: Action) {
    let _ = app.update(Message::Rich(action));
}

fn text_ids(app: &App) -> Vec<NodeId> {
    rd(app)
        .doc
        .nodes()
        .iter()
        .filter(|n| n.is_text())
        .map(|n| n.id())
        .collect()
}

fn set_caret(app: &App, id: NodeId, byte: usize) {
    rd(app).view.set_caret(Some(TextPos {
        key: id.get(),
        byte,
    }));
}

fn select(app: &App, id: NodeId, a: usize, b: usize) {
    let key = id.get();
    rd(app)
        .view
        .set_selection(TextPos { key, byte: a }, TextPos { key, byte: b });
}

fn node_text(app: &App, id: NodeId) -> String {
    rd(app)
        .doc
        .node(id)
        .and_then(|n| n.rich())
        .map(|r| r.text().to_string())
        .unwrap_or_default()
}

/// Lines `a` and `b` differ in, as a range of `a`'s lines.
fn changed_lines(a: &str, b: &str) -> std::ops::Range<usize> {
    let la: Vec<&str> = a.split_inclusive('\n').collect();
    let lb: Vec<&str> = b.split_inclusive('\n').collect();
    let head = la.iter().zip(&lb).take_while(|(x, y)| x == y).count();
    let tail = la
        .iter()
        .rev()
        .zip(lb.iter().rev())
        .take(la.len().min(lb.len()) - head)
        .take_while(|(x, y)| x == y)
        .count();
    head..la.len() - tail
}

/// Lines of node `i` in `src`.
fn node_lines(app: &App, src: &str, i: usize) -> std::ops::Range<usize> {
    let d = &rd(app).doc;
    let off = d.offsets();
    let start = src[..off[i]].matches('\n').count();
    let n = &d.nodes()[i];
    let end = start + n.raw().trim_end_matches('\n').matches('\n').count() + 1;
    start..end
}

// ---- gate 1: round trip ----

/// Opens `src`, walks the caret with Right from the first text position
/// to the end, selects all, leaves with Escape and saves.
fn assert_app_round_trip(name: &str, src: &str) {
    let mut app = App::rich_for_test(src);
    assert_eq!(rd(&app).doc.markdown(), src, "{name}: open");
    // The caret stops: the rows the surface lets the caret into (its
    // `Inner::is_text` test, `RowSpec::is_text`), text and code alike.
    let view = &rd(&app).view;
    let ids: Vec<(u64, usize)> = (0..view.row_count())
        .filter_map(|i| view.spec(i))
        .filter(|s| s.is_text())
        .map(|s| (s.key, s.text_str().len()))
        .collect();
    let rows = view.row_count();
    let ends_in_text = rows
        .checked_sub(1)
        .and_then(|i| view.spec(i))
        .is_some_and(|s| s.is_text());
    let Some(&(first, _)) = ids.first() else {
        return;
    };
    set_caret(&app, NodeId(first), 0);
    // Every grapheme boundary is one Right. At an inline-code edge one
    // Right can also move the caret from outside the code to inside it
    // with the same byte (owner decision 2026-11-13), so the walk ends
    // only when neither the caret nor its side changes.
    let mut steps = 0usize;
    let state = |app: &App| (rd(app).view.caret(), rd(app).view.caret_inside());
    let mut last = state(&app);
    loop {
        act(
            &mut app,
            Action::Move {
                motion: Motion::Right,
                select: false,
            },
        );
        let now = state(&app);
        if now == last {
            break;
        }
        last = now;
        steps += 1;
        // Each code span adds at most two side steps.
        assert!(
            steps <= 2 * src.len() + ids.len() + 1,
            "{name}: caret loops"
        );
    }
    // The walk still covers the whole file: it ends at the end of the last
    // text row, or past the images, rules or diagrams at the end, in the
    // empty row the caret gets there (it is not written to the file).
    let view = &rd(&app).view;
    let (end, end_len) = if ends_in_text {
        *ids.last().unwrap()
    } else {
        assert_eq!(view.row_count(), rows + 1, "{name}: one row added");
        (view.spec(rows).unwrap().key, 0)
    };
    assert_eq!(
        last.0,
        Some(TextPos {
            key: end,
            byte: end_len,
        }),
        "{name}: the walk stopped before the end of the file"
    );
    act(&mut app, Action::SelectAll);
    act(&mut app, Action::Escape);
    app.rich_settle_now();
    assert!(!app.dirty, "{name}: dirty after the caret walk");
    let _ = app.update(Message::SaveFile);
    assert_eq!(app.source, src, "{name}: saved bytes");
    assert_eq!(rd(&app).doc.markdown(), src, "{name}: model bytes");
}

#[test]
fn rich_gate1_app_round_trip_fixtures_with_caret_walk() {
    let files = fixtures();
    assert!(files.len() >= 20, "found only {} fixtures", files.len());
    for path in files {
        let src = std::fs::read_to_string(&path).unwrap();
        assert_app_round_trip(&path.display().to_string(), &src);
    }
}

#[test]
fn rich_gate1_app_round_trip_extra_cases_with_caret_walk() {
    for (name, src) in [
        (
            "frontmatter",
            "---\ntitle: t\ntags: [a, b]\n---\n# Title\n\nBody.\n",
        ),
        ("no final newline", "# Title\n\nlast line"),
        (
            "crlf",
            "# Title\r\n\r\nPara one\r\nline two\r\n\r\n- a\r\n- b\r\n",
        ),
        (
            "tabs",
            "-\titem\n-\tother\n\n\tindented code\n\npara\twith tab\n",
        ),
        ("setext", "Title\n=====\n\nSub\n---\n\nText\n"),
        ("nested list", "- a\n  - b\n    - c\n- d\n"),
        ("loose list", "- a\n\n- b\n\n- c\n"),
    ] {
        assert_app_round_trip(name, src);
    }
}

// ---- gate 2: edit locality ----

type AppEdit = fn(&mut App, NodeId) -> bool;

/// The table of edits for gate 2, as surface actions. Each returns false
/// when it does not apply to the node.
fn edit_table() -> Vec<(&'static str, AppEdit)> {
    fn mid(app: &App, id: NodeId) -> usize {
        let t = node_text(app, id);
        (0..=t.len() / 2)
            .rev()
            .find(|&b| t.is_char_boundary(b))
            .unwrap()
    }
    vec![
        ("type at start", |app, id| {
            set_caret(app, id, 0);
            act(app, Action::Edit(Edit::Insert("X".into())));
            true
        }),
        ("type in the middle", |app, id| {
            let at = mid(app, id);
            set_caret(app, id, at);
            act(app, Action::Edit(Edit::Insert("X".into())));
            true
        }),
        ("type at end", |app, id| {
            let at = node_text(app, id).len();
            set_caret(app, id, at);
            act(app, Action::Edit(Edit::Insert("!".into())));
            true
        }),
        ("backspace in the middle", |app, id| {
            // Keep the node non-empty: emptying it is a structural edit.
            if node_text(app, id).chars().count() < 2 {
                return false;
            }
            let at = mid(app, id).max(1);
            let at = if node_text(app, id).is_char_boundary(at) {
                at
            } else {
                return false;
            };
            set_caret(app, id, at);
            act(app, Action::Edit(Edit::Backspace));
            true
        }),
        ("bold the first half", |app, id| {
            let at = mid(app, id);
            if at == 0 {
                return false;
            }
            select(app, id, 0, at);
            act(app, Action::Edit(Edit::ToggleMark(Mark::Bold)));
            true
        }),
        ("italic the whole node", |app, id| {
            let at = node_text(app, id).len();
            if at == 0 {
                return false;
            }
            select(app, id, 0, at);
            act(app, Action::Edit(Edit::ToggleMark(Mark::Italic)));
            true
        }),
    ]
}

#[test]
fn rich_gate2_app_edit_locality_on_every_fixture_node() {
    let mut failures = Vec::new();
    let mut checked = 0;
    for path in fixtures() {
        let src = std::fs::read_to_string(&path).unwrap();
        let base = App::rich_for_test(&src);
        let n = rd(&base).doc.nodes().len();
        for (name, edit) in edit_table() {
            for i in 0..n {
                if !rd(&base).doc.nodes()[i].is_text() {
                    continue;
                }
                let mut app = App::rich_for_test(&src);
                let id = rd(&app).doc.nodes()[i].id();
                if !edit(&mut app, id) {
                    continue;
                }
                app.rich_settle_now();
                checked += 1;
                let _ = app.update(Message::SaveFile);
                let out = app.source.clone();
                if out == src {
                    failures.push(format!("{} node {i} {name}: no change", path.display()));
                    continue;
                }
                let lines = node_lines(&base, &src, i);
                let changed = changed_lines(&src, &out);
                if changed.start < lines.start || changed.end > lines.end {
                    failures.push(format!(
                        "{} node {i} {name}: changed lines {changed:?}, node lines {lines:?}",
                        path.display()
                    ));
                }
            }
        }
    }
    assert!(checked > 1000, "only {checked} edits");
    assert!(
        failures.is_empty(),
        "{} of {checked} edits:\n{}",
        failures.len(),
        failures.join("\n")
    );
}

// ---- gate 3: keystroke cost ----

/// The 9,468-line document of `edit/tests.rs` (`big_doc(4000)`).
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

fn median(mut v: Vec<f64>) -> (f64, f64) {
    v.sort_by(|a, b| a.partial_cmp(b).unwrap());
    (v[v.len() / 2], v[v.len() - 1])
}

#[test]
fn rich_gate3_app_keystroke_cost_in_the_9468_line_document() {
    let src = big_doc(4000);
    assert_eq!(src.lines().count(), 9468);
    let t = Instant::now();
    let mut app = App::rich_for_test(&src);
    let open = t.elapsed().as_secs_f64() * 1e3;
    // Lay the surface out once at a window size, as the first frame does.
    let mut h = Shots::new();
    let _ = h.shot(&app);
    let ids = text_ids(&app);
    let id = ids[ids.len() / 2];
    set_caret(&app, id, 3);
    let (mut action, mut settle) = (Vec::new(), Vec::new());
    for _ in 0..300 {
        let t = Instant::now();
        act(&mut app, Action::Edit(Edit::Insert("x".into())));
        action.push(t.elapsed().as_secs_f64() * 1e3);
        // The debounced derived views (source, outline, line tables,
        // search), run after every key: the worst case.
        let t = Instant::now();
        app.rich_settle();
        settle.push(t.elapsed().as_secs_f64() * 1e3);
    }
    assert!(node_text(&app, id).contains(&"x".repeat(300)));
    // The part of the settle that writes the whole file.
    let write: Vec<f64> = (0..50)
        .map(|_| {
            let t = Instant::now();
            std::hint::black_box(rd(&app).doc.markdown());
            t.elapsed().as_secs_f64() * 1e3
        })
        .collect();
    let (wm, _) = median(write);
    let both: Vec<f64> = action.iter().zip(&settle).map(|(a, s)| a + s).collect();
    let (am, ax) = median(action);
    let (sm, sx) = median(settle);
    let (bm, bx) = median(both);
    eprintln!(
        "rich_gate3: open {open:.1} ms; per key: rich_action median {am:.3} ms (max {ax:.2}), \
rich_settle median {sm:.3} ms (max {sx:.2}; Document::markdown alone {wm:.3}), \
both median {bm:.3} ms (max {bx:.2})"
    );
    assert!(
        am < crate::edit::KEY_BUDGET_MS,
        "rich_action median {am:.3} ms"
    );
    assert!(
        bm < crate::edit::KEY_BUDGET_MS,
        "rich_action + rich_settle median {bm:.3} ms"
    );
}

/// Gate 3 inside code (M4 WP10): a 200-line code block in the 9,468-line
/// document, the caret in it, keys through the real route.
#[test]
fn rich_blocks_app_gate3_code_keystroke_cost_in_the_9468_line_document() {
    let base = big_doc(4000);
    let mut code = String::from("```rust\n");
    for i in 0..200 {
        code.push_str(&format!(
            "fn f{i}(x: u32) -> u32 {{ let y = x * {i}; println!(\"{{}}\", y); y }}\n"
        ));
    }
    code.push_str("```\n\n");
    let mid = base.len() / 2;
    let at = base[mid..].find("\n\n").unwrap() + mid + 2;
    let mut src = format!("{}{}{}", &base[..at], code, &base[at..]);
    // Keep 9,468 lines: drop whole paragraphs from the end.
    let keep: usize = src.lines().take(9468).map(|l| l.len() + 1).sum();
    src.truncate(keep);
    assert_eq!(src.lines().count(), 9468);
    let mut app = App::rich_for_test(&src);
    let mut h = Shots::new();
    let _ = h.shot(&app);
    let id = rd(&app)
        .doc
        .nodes()
        .iter()
        .find(|n| matches!(n.kind(), crate::doc::Kind::Code { text, .. } if text.len() > 5000))
        .expect("the long code block")
        .id();
    set_caret(&app, id, 40);
    let (mut action, mut settle) = (Vec::new(), Vec::new());
    for k in 0..300 {
        let t = Instant::now();
        act(&mut app, Action::Edit(Edit::Insert("x".into())));
        action.push(t.elapsed().as_secs_f64() * 1e3);
        let t = Instant::now();
        app.rich_settle();
        settle.push(t.elapsed().as_secs_f64() * 1e3);
        if k == 0 {
            // The code row is shaped in the band and the reshape kept the
            // lines the key did not touch.
            let _ = h.shot(&app);
        }
    }
    {
        let inner = rd(&app).view.0.borrow();
        let i = inner.find(id.get()).expect("code row");
        let shaped = inner.rows[i]
            .shaped
            .as_ref()
            .expect("the code row is shaped");
        assert!(shaped.reused >= 199, "reused {} lines", shaped.reused);
    }
    let text = match rd(&app).doc.node(id).unwrap().kind() {
        crate::doc::Kind::Code { text, .. } => text.clone(),
        _ => unreachable!(),
    };
    assert!(text.contains(&"x".repeat(300)));
    let both: Vec<f64> = action.iter().zip(&settle).map(|(a, s)| a + s).collect();
    let (am, ax) = median(action);
    let (sm, sx) = median(settle);
    let (bm, bx) = median(both);
    eprintln!(
        "rich_blocks_gate3 code: per key: rich_action median {am:.3} ms (max {ax:.2}), \
rich_settle median {sm:.3} ms (max {sx:.2}), both median {bm:.3} ms (max {bx:.2})"
    );
    assert!(
        am < crate::edit::KEY_BUDGET_MS,
        "rich_action median {am:.3} ms"
    );
    assert!(
        bm < crate::edit::KEY_BUDGET_MS,
        "rich_action + rich_settle median {bm:.3} ms"
    );
}

/// Gate 3 inside code with words after the language (review r1 #9):
/// `rust linenos` must keep the incremental highlighter.
#[test]
fn rich_blocks_app_gate3_code_linenos_keystroke_cost_in_the_9468_line_document() {
    let base = big_doc(4000);
    let mut code = String::from("```rust linenos\n");
    for i in 0..200 {
        code.push_str(&format!(
            "fn f{i}(x: u32) -> u32 {{ let y = x * {i}; println!(\"{{}}\", y); y }}\n"
        ));
    }
    code.push_str("```\n\n");
    let mid = base.len() / 2;
    let at = base[mid..].find("\n\n").unwrap() + mid + 2;
    let mut src = format!("{}{}{}", &base[..at], code, &base[at..]);
    // Keep 9,468 lines: drop whole paragraphs from the end.
    let keep: usize = src.lines().take(9468).map(|l| l.len() + 1).sum();
    src.truncate(keep);
    assert_eq!(src.lines().count(), 9468);
    let mut app = App::rich_for_test(&src);
    let mut h = Shots::new();
    let _ = h.shot(&app);
    let id = rd(&app)
        .doc
        .nodes()
        .iter()
        .find(|n| matches!(n.kind(), crate::doc::Kind::Code { text, .. } if text.len() > 5000))
        .expect("the long code block")
        .id();
    set_caret(&app, id, 40);
    let (mut action, mut settle) = (Vec::new(), Vec::new());
    for k in 0..300 {
        let t = Instant::now();
        act(&mut app, Action::Edit(Edit::Insert("x".into())));
        action.push(t.elapsed().as_secs_f64() * 1e3);
        let t = Instant::now();
        app.rich_settle();
        settle.push(t.elapsed().as_secs_f64() * 1e3);
        if k == 0 {
            // The code row is shaped in the band and the reshape kept the
            // lines the key did not touch.
            let _ = h.shot(&app);
        }
    }
    {
        let inner = rd(&app).view.0.borrow();
        let i = inner.find(id.get()).expect("code row");
        let shaped = inner.rows[i]
            .shaped
            .as_ref()
            .expect("the code row is shaped");
        assert!(shaped.reused >= 199, "reused {} lines", shaped.reused);
    }
    let text = match rd(&app).doc.node(id).unwrap().kind() {
        crate::doc::Kind::Code { text, .. } => text.clone(),
        _ => unreachable!(),
    };
    assert!(text.contains(&"x".repeat(300)));
    let both: Vec<f64> = action.iter().zip(&settle).map(|(a, s)| a + s).collect();
    let (am, ax) = median(action);
    let (sm, sx) = median(settle);
    let (bm, bx) = median(both);
    eprintln!(
        "rich_blocks_gate3 code_linenos: per key: rich_action median {am:.3} ms (max {ax:.2}), \
rich_settle median {sm:.3} ms (max {sx:.2}), both median {bm:.3} ms (max {bx:.2})"
    );
    assert!(
        am < crate::edit::KEY_BUDGET_MS,
        "rich_action median {am:.3} ms"
    );
    assert!(
        bm < crate::edit::KEY_BUDGET_MS,
        "rich_action + rich_settle median {bm:.3} ms"
    );
}

// ---- gate 4: reader parity ----

const SHOT: Size = Size::new(1280.0, 2400.0);

struct Shots {
    renderer: iced::Renderer,
}

impl Shots {
    fn new() -> Self {
        use iced::advanced::renderer::Headless;
        let renderer = iced::futures::executor::block_on(<iced::Renderer as Headless>::new(
            iced::Font::DEFAULT,
            iced::Pixels(16.0),
            Some("tiny-skia"),
        ))
        .expect("headless tiny-skia renderer");
        Self { renderer }
    }

    /// Two passes, so that measured heights and lazy content settle.
    fn shot(&mut self, app: &App) -> Vec<u8> {
        use iced::advanced::renderer::Headless;
        let mut cache = Cache::default();
        for _ in 0..4 {
            let mut ui = UserInterface::build(app.view(), SHOT, cache, &mut self.renderer);
            ui.draw(
                &mut self.renderer,
                &iced::Theme::Light,
                &iced::advanced::renderer::Style {
                    text_color: app.palette.fg,
                },
                mouse::Cursor::Unavailable,
            );
            cache = ui.into_cache();
        }
        self.renderer.screenshot(
            Size::new(SHOT.width as u32, SHOT.height as u32),
            1.0,
            app.palette.bg,
        )
    }
}

/// The reader with the flag off, `src` open at the test path.
fn reader_app(src: &str) -> App {
    let mut app = App::default();
    assert!(!app.rich.enabled);
    let _ = app.update(Message::FileLoaded(Ok((
        PathBuf::from("/tmp/rich-test.md"),
        src.to_string(),
    ))));
    app
}

struct Diff {
    /// Pixels whose largest channel difference is above 32.
    pixels: usize,
    /// Rows (of pixels) with at least one such pixel.
    rows: usize,
    /// First pixel row with such a pixel: where the layouts part.
    first: Option<usize>,
    /// Pixel rows with ink (text, rules) in one shot and none in the other:
    /// a vertical shift. Glyph changes inside a line leave this at 0.
    ink_rows: usize,
    image: Vec<u8>,
}

fn diff(a: &[u8], b: &[u8]) -> Diff {
    let w = SHOT.width as usize;
    let mut image = a.to_vec();
    let (mut pixels, mut rows, mut first, mut ink_rows) = (0, 0, None, 0);
    let bg = [a[0], a[1], a[2]];
    let ink = |row: &[u8]| {
        // Right of the sidebar and left of the scroll bar.
        (200..w - 24).any(|x| (0..3).any(|c| row[x * 4 + c].abs_diff(bg[c]) > 64))
    };
    for (y, (ra, rb)) in a.chunks(w * 4).zip(b.chunks(w * 4)).enumerate() {
        let mut row_hit = false;
        for x in 0..w {
            let pa = &ra[x * 4..x * 4 + 4];
            let pb = &rb[x * 4..x * 4 + 4];
            let d = (0..3).map(|c| pa[c].abs_diff(pb[c])).max().unwrap();
            let o = (y * w + x) * 4;
            if d > 32 {
                pixels += 1;
                row_hit = true;
                image[o..o + 4].copy_from_slice(&[255, 0, 0, 255]);
            } else {
                // Faded flag-off pixels as the background.
                for c in 0..3 {
                    image[o + c] = 255 - (255 - pa[c]) / 4;
                }
            }
        }
        rows += row_hit as usize;
        ink_rows += (y >= 40 && ink(ra) != ink(rb)) as usize;
        if row_hit && first.is_none() {
            first = Some(y);
        }
    }
    Diff {
        pixels,
        rows,
        first,
        ink_rows,
        image,
    }
}

fn save(name: &str, rgba: &[u8]) {
    save_sized(name, rgba, SHOT.height as u32);
}

fn save_sized(name: &str, rgba: &[u8], height: u32) {
    let Ok(dir) = std::env::var("RICH_GATE_SHOTS") else {
        return;
    };
    let dir = PathBuf::from(dir);
    let _ = std::fs::create_dir_all(&dir);
    let img =
        image::RgbaImage::from_raw(SHOT.width as u32, height, rgba.to_vec()).expect("rgba size");
    img.save(dir.join(format!("{name}.png")))
        .expect("write png");
}

/// Flag off vs flag on without a caret, for `src`.
fn parity(h: &mut Shots, name: &str, src: &str) -> Diff {
    let mut off = reader_app(src);
    let mut on = App::rich_for_test(src);
    // As the window's first resize event does.
    for app in [&mut off, &mut on] {
        let _ = app.update(Message::WindowResized(iced::window::Id::unique(), SHOT));
    }
    assert!(on.rich_shown(), "{name}: the surface is shown");
    assert!(rd(&on).view.caret().is_none(), "{name}: no caret");
    let a = h.shot(&off);
    let b = h.shot(&on);
    let d = diff(&a, &b);
    save(&format!("{name}-off"), &a);
    save(&format!("{name}-on"), &b);
    save(&format!("{name}-diff"), &d.image);
    if let Some(y) = d.first {
        // Both shots around the first difference, one above the other.
        let w = SHOT.width as usize * 4;
        let top = y.saturating_sub(60).min(SHOT.height as usize - 240);
        let mut both = a[top * w..(top + 240) * w].to_vec();
        both.extend(std::iter::repeat_n(255u8, 4 * w));
        both.extend_from_slice(&b[top * w..(top + 240) * w]);
        save_sized(&format!("{name}-first"), &both, 484);
    }
    d
}

/// Share of the shot's pixels that may differ (see decisions.md, gate 4).
const PARITY_PIXELS: f64 = 1.0;
/// Ink rows that may differ: less than one line of body text. A layout
/// shift (a soft break, a block gap) moves hundreds of rows.
const PARITY_INK_ROWS: usize = 24;

#[test]
fn rich_gate4_reader_parity_on_demo_documents() {
    let mut h = Shots::new();
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("demo");
    let total = SHOT.width as f64 * SHOT.height as f64;
    let mut report = Vec::new();
    let (mut worst, mut worst_ink) = (0.0f64, 0usize);
    for path in fixtures().into_iter().filter(|p| p.starts_with(&root)) {
        let src = std::fs::read_to_string(&path).unwrap();
        let name = path
            .strip_prefix(&root)
            .unwrap()
            .display()
            .to_string()
            .replace(['/', '.'], "_");
        let d = parity(&mut h, &name, &src);
        let share = d.pixels as f64 / total * 100.0;
        worst = worst.max(share);
        worst_ink = worst_ink.max(d.ink_rows);
        report.push(format!(
            "{name}: {} px ({share:.3}%), {} pixel rows, {} ink rows, first at y={:?}",
            d.pixels, d.rows, d.ink_rows, d.first
        ));
    }
    eprintln!("rich_gate4:\n{}", report.join("\n"));
    assert!(
        worst <= PARITY_PIXELS,
        "worst {worst:.3}% > {PARITY_PIXELS}%:\n{}",
        report.join("\n")
    );
    assert!(
        worst_ink <= PARITY_INK_ROWS,
        "worst {worst_ink} ink rows > {PARITY_INK_ROWS}:\n{}",
        report.join("\n")
    );
}

/// The italic difference alone: the surface draws FAKE_ITALIC, the reader
/// draws upright text. Measured on one paragraph, italic and not.
#[test]
fn rich_gate4_italic_difference() {
    let mut h = Shots::new();
    let words = "The quick brown fox jumps over the lazy dog, again and again.";
    let plain = parity(&mut h, "italic-plain", &format!("{words}\n"));
    let italic = parity(&mut h, "italic-marked", &format!("*{words}*\n"));
    let cjk = parity(&mut h, "italic-cjk", "*這是一段斜體的中文句子。*\n");
    eprintln!(
        "rich_gate4 italic: plain {} px, italic {} px, CJK italic {} px",
        plain.pixels, italic.pixels, cjk.pixels
    );
}

// ---- gate 4 findings, one cause each (see the WP4 report) ----

/// A soft break in the source: the reader keeps the line break
/// (`parser.rs`, SoftBreak → "\n"); the surface must too. It is a space in
/// `Rich.text` with its index in `Rich.breaks` (spec D7).
#[test]
fn rich_gate4_soft_break_draws_a_line_break_as_in_the_reader() {
    let mut h = Shots::new();
    let d = parity(
        &mut h,
        "soft-break",
        "Press the key to fold this document into a map.\nThe nesting becomes the tree.\n",
    );
    assert_eq!(d.pixels, 0, "first difference at y={:?}", d.first);
}

/// Smart punctuation: the reader shows `’` for `'` (pulldown-cmark
/// ENABLE_SMART_PUNCTUATION); the surface shows the source character. M1
/// keeps this as a known difference (decisions.md, gate 4). The test
/// records it: the glyphs differ, the layout does not move. When the
/// surface takes smart punctuation, this test fails and becomes a parity
/// test.
#[test]
fn rich_gate4_smart_punctuation_is_a_known_difference() {
    let mut h = Shots::new();
    let d = parity(
        &mut h,
        "smart-punct",
        "Everything rmdv's renderer supports.\n",
    );
    assert!(d.pixels > 0, "no difference left: make this a parity test");
    assert!(
        d.rows <= 24,
        "more than one line differs: {} pixel rows",
        d.rows
    );
}

/// A long document: the reader's scroll bar is hidden until the pointer
/// scrolls; the surface draws it from the start.
#[test]
fn rich_gate4_scroll_bar_hidden_at_rest_as_in_the_reader() {
    let mut h = Shots::new();
    let src: String = (0..200)
        .map(|k| format!("Paragraph {k} with some words.\n\n"))
        .collect();
    let d = parity(&mut h, "scroll-bar", &src);
    assert_eq!(d.pixels, 0, "first difference at y={:?}", d.first);
}

// ---- M2 WP6: gate 4 on the text structures ----

const STRUCTURES: &str = "# Structures

- one
- two
  - nested a
  - nested b
    - deeper

1. first
2. second

- [ ] open task
- [x] done task

> A quote with **bold** text.
>
> - quoted item
> - another

Some ~~struck~~ text and a hard\\
break here.

- item with code

  ```
  let x = 1;
  ```

The end.
";

/// The surface draws these rows itself (they are text rows, not the
/// reader's widgets), so the comparison means something.
fn assert_text_rows(app: &App, needles: &[&str]) {
    let view = &rd(app).view;
    for needle in needles {
        let found = (0..view.row_count())
            .filter_map(|i| view.spec(i))
            .any(|s| s.is_text() && s.text_str().contains(needle));
        assert!(found, "{needle:?} is not a text row");
    }
}

#[test]
fn rich_text_structure_app_reader_parity_on_text_structures() {
    let mut h = Shots::new();
    let on = App::rich_for_test(STRUCTURES);
    assert_text_rows(
        &on,
        &[
            "nested a",
            "deeper",
            "first",
            "open task",
            "quoted item",
            "struck",
            "item with code",
        ],
    );
    let d = parity(&mut h, "m2-structures", STRUCTURES);
    let total = SHOT.width as f64 * SHOT.height as f64;
    let share = d.pixels as f64 / total * 100.0;
    eprintln!(
        "rich_text_structure parity: {} px ({share:.3}%), {} ink rows, first at y={:?}",
        d.pixels, d.ink_rows, d.first
    );
    assert!(share <= PARITY_PIXELS, "{share:.3}% > {PARITY_PIXELS}%");
    assert!(
        d.ink_rows <= PARITY_INK_ROWS,
        "{} ink rows > {PARITY_INK_ROWS}",
        d.ink_rows
    );
}

/// A list that starts at 3: both the surface (`Document::item_markers`) and
/// the reader (`Block::List::start`) show 3. and 4. This was a known
/// difference until the reader fix (owner decision 2026-11-13).
#[test]
fn rich_text_structure_app_list_start_parity() {
    let mut h = Shots::new();
    let src = "3. three\n4. four\n";
    let on = App::rich_for_test(src);
    assert_text_rows(&on, &["three", "four"]);
    let d = parity(&mut h, "m2-list-start", src);
    let total = SHOT.width as f64 * SHOT.height as f64;
    let share = d.pixels as f64 / total * 100.0;
    assert!(share <= PARITY_PIXELS, "{share:.3}% > {PARITY_PIXELS}%");
    assert!(
        d.ink_rows <= PARITY_INK_ROWS,
        "{} ink rows > {PARITY_INK_ROWS}",
        d.ink_rows
    );
}

/// The reader draws the number the author wrote first (owner decision
/// 2026-11-13: the reader bug behind the list-start difference). Flag off.
#[test]
fn rich_text_structure_app_reader_draws_the_list_start() {
    let (blocks, _) = crate::parser::parse("3. three\n4. four\n");
    match &blocks[0].1 {
        Block::List { ordered, start, .. } => {
            assert!(*ordered);
            assert_eq!(*start, 3);
        }
        other => panic!("not a list: {other:?}"),
    }
    assert_eq!(
        crate::plain_text::document(&blocks).trim_end(),
        "3. three\n4. four"
    );
    let mut h = Shots::new();
    let mut shot = |src: &str| {
        let mut app = reader_app(src);
        let _ = app.update(Message::WindowResized(iced::window::Id::unique(), SHOT));
        h.shot(&app)
    };
    let from_one = shot("1. three\n2. four\n");
    let from_three = shot("3. three\n4. four\n");
    let d = diff(&from_one, &from_three);
    save("m2-reader-start-1", &from_one);
    save("m2-reader-start-3", &from_three);
    assert!(d.pixels > 0, "the reader drew 1. and 2. for a list from 3");
    assert!(d.rows <= 48, "only the labels differ: {} rows", d.rows);
}

fn assert_rich_parity(name: &str, src: &str) {
    let mut h = Shots::new();
    let d = parity(&mut h, name, src);
    let share = d.pixels as f64 / (SHOT.width * SHOT.height) as f64 * 100.0;
    assert!(
        share <= PARITY_PIXELS,
        "{name}: {share:.3}% > {PARITY_PIXELS}%"
    );
    assert!(
        d.ink_rows <= PARITY_INK_ROWS,
        "{name}: {} ink rows > {PARITY_INK_ROWS} (first diff y={:?})",
        d.ink_rows,
        d.first,
    );
}

#[test]
fn rich_text_structure_app_nested_list_and_quote_gaps_match_reader() {
    use crate::edit::rows::Lead;
    let src =
        "- one\n  - nested\n    - deeper\n- back\n\n> A quote.\n>\n> - quoted item\n> - another\n";
    assert_rich_parity("m2-reg-nested-quote", src);
    let on = App::rich_for_test(src);
    let view = &rd(&on).view;
    let leads: Vec<Lead> = (0..view.row_count())
        .map(|i| view.spec(i).unwrap().lead)
        .collect();
    assert_eq!(
        leads,
        vec![
            Lead::Block, // one
            Lead::Inner, // nested (inner to one's Item, not sibling Item)
            Lead::Inner, // deeper (inner to nested's Item)
            Lead::Item,  // back (sibling in outer List)
            Lead::Block, // A quote.
            Lead::Quote, // quoted item (child of Quote)
            Lead::Item,  // another (sibling in quoted List)
        ]
    );
}

#[test]
fn rich_text_structure_app_opaque_embed_in_container_unwraps_parent() {
    let code_in_item = "- item with code\n\n  ```rust\n  let x = 1;\n  ```\n\nAfter.\n";
    assert_rich_parity("m2-reg-code-in-item", code_in_item);
    let autolink_in_quote = "> Title\n> <https://example.com>\n\nAfter.\n";
    assert_rich_parity("m2-reg-autolink-in-quote", autolink_in_quote);
}

#[test]
fn rich_text_structure_app_checked_task_box_matches_reader() {
    let mut h = Shots::new();
    let d = parity(&mut h, "m2-reg-checked-task", "- [x] done\n- [ ] todo\n");
    assert!(
        d.pixels <= 16,
        "m2-reg-checked-task: {} differing pixels > 16 (ink_rows={}, first y={:?})",
        d.pixels,
        d.ink_rows,
        d.first,
    );
    assert!(
        d.ink_rows <= 4,
        "m2-reg-checked-task: {} ink rows > 4 (pixels={}, first y={:?})",
        d.ink_rows,
        d.pixels,
        d.first,
    );
}

#[test]
fn rich_text_structure_app_large_list_start_number_parity() {
    assert_rich_parity("m2-list-start-2024", "2024. year\n2025. next\n");
}

#[test]
fn rich_text_structure_app_wide_list_marker_does_not_overlap_text() {
    /// Left and right of the marker and left of the text on the first line:
    /// a marker's own letters stand closer than `GAP`, the text farther.
    fn marker_and_text_bounds(rgba: &[u8]) -> (usize, usize, usize) {
        const GAP: usize = 5;
        let w = SHOT.width as usize;
        let ink = |x: usize, y: usize| {
            let (p, ground) = ((y * w + x) * 4, (y * w + w - 40) * 4);
            (0..3).any(|k| rgba[p + k].abs_diff(rgba[ground + k]) > 60)
        };
        let row = (48..SHOT.height as usize - 40)
            .find(|&y| (0..w).any(|x| ink(x, y)))
            .expect("a line of text");
        let mut columns = (0..w).filter(|&x| (row..row + 28).any(|y| ink(x, y)));
        let left = columns.next().expect("a marker");
        let mut right = left;
        for x in columns {
            if x > right + GAP {
                return (left, right, x);
            }
            right = x;
        }
        panic!("no text beside the marker");
    }

    let mut shots = Shots::new();
    for (name, src, scale, min_marker_w) in [
        ("m2-wide-marker-2024", "2024. year\n", 1.0_f32, 34_usize),
        ("m2-wide-marker-100-15x", "100. word\n", 1.5_f32, 40_usize),
    ] {
        let mut off = reader_app(src);
        let mut on = App::rich_for_test(src);
        for app in [&mut off, &mut on] {
            // The probes look for light body text on a dark ground.
            app.pin_dark_theme_for_test();
            if scale != 1.0 {
                app.font_scale = scale;
                app.rebuild_typography();
            }
            let _ = app.update(Message::WindowResized(iced::window::Id::unique(), SHOT));
        }
        let off_px = shots.shot(&off);
        let on_px = shots.shot(&on);
        for (mode, px) in [("reader", &off_px), ("surface", &on_px)] {
            let (m_left, m_right, t_left) = marker_and_text_bounds(px);
            let m_width = m_right - m_left + 1;
            assert!(
                m_width >= min_marker_w,
                "{name} ({mode}): marker clipped to {m_width}px < {min_marker_w}px (left={m_left}, right={m_right})"
            );
            assert!(
                m_right + 3 <= t_left,
                "{name} ({mode}): marker right {m_right} overlaps text left {t_left}"
            );
        }
        let d = diff(&off_px, &on_px);
        let share = d.pixels as f64 / (SHOT.width * SHOT.height) as f64 * 100.0;
        assert!(
            share <= PARITY_PIXELS,
            "{name}: {share:.3}% > {PARITY_PIXELS}%"
        );
        assert!(
            d.ink_rows <= PARITY_INK_ROWS,
            "{name}: {} ink rows > {PARITY_INK_ROWS}",
            d.ink_rows
        );
    }
}

/// Gate 3 inside a table: a 40×5 table in the 9,468-line document, the
/// caret in one cell, keys through the real route; the caret rectangle
/// is asked for after each key, so the table row is shaped again.
#[test]
fn rich_blocks_app_gate3_table_keystroke_cost_in_the_9468_line_document() {
    let base = big_doc(4000);
    let mut table = String::from("| A | B | C | D | E |\n|---|---|---|---|---|\n");
    for r in 0..40 {
        table.push_str(&format!(
            "| row {r} one | row {r} two words | row {r} three | row {r} four | row {r} five |\n"
        ));
    }
    table.push('\n');
    let mid = base.len() / 2;
    let at = base[mid..].find("\n\n").unwrap() + mid + 2;
    let mut src = format!("{}{}{}", &base[..at], table, &base[at..]);
    let keep: usize = src.lines().take(9468).map(|l| l.len() + 1).sum();
    src.truncate(keep);
    assert_eq!(src.lines().count(), 9468);
    let mut app = App::rich_for_test(&src);
    let mut h = Shots::new();
    let _ = h.shot(&app);
    let id = rd(&app)
        .doc
        .nodes()
        .iter()
        .find(|n| matches!(n.kind(), crate::doc::Kind::Table(_)))
        .expect("the table")
        .id();
    // The end of "row 20 two words".
    let key = id.get();
    let text = rd(&app).view.row_text(key);
    let byte = text.find("row 20 two words").unwrap() + "row 20 two words".len();
    set_caret(&app, id, byte);
    let _ = rd(&app).view.caret_rect();
    let (mut action, mut settle) = (Vec::new(), Vec::new());
    for _ in 0..300 {
        let t = Instant::now();
        act(&mut app, Action::Edit(Edit::Insert("x".into())));
        let _ = rd(&app).view.caret_rect();
        action.push(t.elapsed().as_secs_f64() * 1e3);
        let t = Instant::now();
        app.rich_settle();
        settle.push(t.elapsed().as_secs_f64() * 1e3);
    }
    assert!(rd(&app)
        .doc
        .markdown()
        .contains(&format!("row 20 two words{}", "x".repeat(300))));
    let both: Vec<f64> = action.iter().zip(&settle).map(|(a, s)| a + s).collect();
    let (am, ax) = median(action);
    let (sm, sx) = median(settle);
    let (bm, bx) = median(both);
    eprintln!(
        "rich_blocks_gate3 table: per key: rich_action median {am:.3} ms (max {ax:.2}), \
         rich_settle median {sm:.3} ms (max {sx:.2}), both median {bm:.3} ms (max {bx:.2})"
    );
    assert!(
        bm < crate::edit::KEY_BUDGET_MS,
        "a key in a table cell takes {bm:.3} ms (median)"
    );
}

// ---- M5 acceptance: edit one block, save, the rest is unchanged ----

/// Every syntax variant whose spelling a save must keep (owner, 12-01):
/// list markers, emphasis markers, link styles, hard and manual line
/// breaks, indentation.
const M5_SYNTAX_KEEPER: &str = "\
# Syntax keeper

Setext heading
==============

* star item one
* star item two
    * nested four spaces

- dash item
    - four-space nested

+ plus item
  continued with two spaces

1) paren ordered
2) second

Paragraph with *star em*, _under em_, __under strong__ and **star strong**.
Hard break with two spaces \x20
and a backslash\\
and a manual wrap
in the middle.

Only an [inline link](https://example.com) and *emphasis*
in this paragraph, with a manual wrap.

Inline [link](https://example.com \"title\"), a [reference link][ref],
a [collapsed][] one, a [shortcut] one and <https://auto.example>.

    indented code block

> quote with *em*
> second line

- [ ] open task
- [x] done task

***

[ref]: https://example.com/ref
[collapsed]: https://example.com/c
[shortcut]: https://example.com/s
";

/// The typed character: in no fixture.
const M5_MARK: &str = "\u{1C2}";

/// Opens `src` from a real file, types one character in text node `k`,
/// saves through the autosave's write, and returns the file's bytes and
/// the edited node's byte range in `src`. `None` when node `k` takes no
/// plain character there.
fn m5_edit_one_and_save(path: &Path, src: &str, k: usize) -> Option<(String, Range<usize>)> {
    std::fs::write(path, src).unwrap();
    let mut app = App::default();
    app.rich.enabled = true;
    let _ = app.update(Message::FileLoaded(Ok((path.to_path_buf(), src.into()))));
    let rd = app.rich.doc.as_ref()?;
    let offsets = rd.doc.offsets();
    let (i, node) = rd
        .doc
        .nodes()
        .iter()
        .enumerate()
        .filter(|(_, n)| n.is_text())
        .nth(k)?;
    let text = node.rich()?.text().to_string();
    let range = offsets[i]..offsets[i + 1];
    // A char boundary near the middle of the node's text.
    let mut byte = text.len() / 2;
    while !text.is_char_boundary(byte) {
        byte -= 1;
    }
    let id = node.id();
    set_caret(&app, id, byte);
    act(&mut app, Action::Edit(Edit::Insert(M5_MARK.into())));
    if !app.dirty {
        return None;
    }
    assert_eq!(app.rich_autosave_blocking(), Ok(true), "{}", path.display());
    assert!(!app.dirty);
    Some((std::fs::read_to_string(path).unwrap(), range))
}

/// The bytes before and after the edited node's range are the input's.
fn m5_assert_rest_unchanged(name: &str, k: usize, src: &str, out: &str, r: &Range<usize>) {
    let tail = src.len() - r.end;
    assert!(
        out.len() >= r.start + tail,
        "{name} node {k}: output shorter than the untouched parts"
    );
    assert_eq!(
        &out[..r.start],
        &src[..r.start],
        "{name} node {k}: before the edited block"
    );
    assert_eq!(
        &out[out.len() - tail..],
        &src[r.end..],
        "{name} node {k}: after the edited block"
    );
    assert_ne!(out, src, "{name} node {k}: the edit was not saved");
}

#[test]
fn rich_m5_edit_one_block_keeps_every_other_block_byte_for_byte() {
    let dir = std::env::temp_dir().join(format!("rmdv-m5-locality-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let path = std::fs::canonicalize(&dir).unwrap().join("doc.md");
    let mut inputs: Vec<(String, String)> = vec![("syntax keeper".into(), M5_SYNTAX_KEEPER.into())];
    for f in fixtures() {
        inputs.push((
            f.display().to_string(),
            std::fs::read_to_string(&f).unwrap(),
        ));
    }
    let (mut edits, mut files) = (0, 0);
    for (name, src) in &inputs {
        // Up to 24 text nodes per file, spread over the file.
        let n = {
            std::fs::write(&path, src).unwrap();
            let mut app = App::default();
            app.rich.enabled = true;
            let _ = app.update(Message::FileLoaded(Ok((path.clone(), src.clone()))));
            match app.rich.doc.as_ref() {
                Some(rd) => rd.doc.nodes().iter().filter(|n| n.is_text()).count(),
                None => continue,
            }
        };
        files += 1;
        let step = n.div_ceil(24).max(1);
        for k in (0..n).step_by(step) {
            if let Some((out, r)) = m5_edit_one_and_save(&path, src, k) {
                m5_assert_rest_unchanged(name, k, src, &out, &r);
                edits += 1;
            }
        }
    }
    let _ = std::fs::remove_dir_all(&dir);
    eprintln!("rich_m5 locality: {edits} edits in {files} files");
    assert!(files >= 20, "only {files} files");
    assert!(edits > 250, "only {edits} edits");
}

#[test]
fn rich_m5_syntax_keeper_every_node_keeps_its_own_spelling() {
    // Stronger, for the variants file: the edited block itself keeps its
    // markers, links and breaks; only the typed character is new.
    let dir = std::env::temp_dir().join(format!("rmdv-m5-keeper-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let path = std::fs::canonicalize(&dir).unwrap().join("keeper.md");
    let src = M5_SYNTAX_KEEPER;
    let mut k = 0;
    let mut edits = 0;
    let mut failures = Vec::new();
    loop {
        std::fs::write(&path, src).unwrap();
        let mut app = App::default();
        app.rich.enabled = true;
        let _ = app.update(Message::FileLoaded(Ok((path.clone(), src.into()))));
        let count = rd(&app).doc.nodes().iter().filter(|n| n.is_text()).count();
        if k >= count {
            break;
        }
        if let Some((out, r)) = m5_edit_one_and_save(&path, src, k) {
            m5_assert_rest_unchanged("syntax keeper", k, src, &out, &r);
            // Remove the one typed character: the input comes back.
            let at = out[r.start..]
                .find(M5_MARK)
                .map(|p| r.start + p)
                .expect("the typed character");
            let back = format!("{}{}", &out[..at], &out[at + M5_MARK.len()..]);
            if back != src {
                failures.push(format!(
                    "node {k}: block became {:?}, was {:?}",
                    &out[r.start..out.len() - (src.len() - r.end)],
                    &src[r.clone()]
                ));
            }
            edits += 1;
        }
        k += 1;
    }
    let _ = std::fs::remove_dir_all(&dir);
    assert!(edits >= 15, "only {edits} edits");
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// M5 report numbers: opening the 9,468-line document, and the app's part
/// of one autosave of it (settle, serialize, the save's bookkeeping; the
/// write itself runs off the update thread).
#[test]
fn rich_m5_open_and_save_cost_in_the_9468_line_document() {
    let src = big_doc(4000);
    assert_eq!(src.lines().count(), 9468);
    let mut opens = Vec::new();
    for _ in 0..5 {
        let t = Instant::now();
        let app = App::rich_for_test(&src);
        opens.push(t.elapsed().as_secs_f64() * 1e3);
        std::hint::black_box(&app);
    }
    let mut app = App::rich_for_test(&src);
    let ids = text_ids(&app);
    let id = ids[ids.len() / 2];
    let mut saves = Vec::new();
    for _ in 0..10 {
        set_caret(&app, id, 3);
        act(&mut app, Action::Edit(Edit::Insert("x".into())));
        let t = Instant::now();
        let task = app.update(Message::SaveFile);
        saves.push(t.elapsed().as_secs_f64() * 1e3);
        drop(task);
        let saved = app.source.clone();
        let _ = app.update(Message::FileSaved {
            result: Ok(()),
            saved_source: saved,
            save: 0,
        });
        assert!(!app.dirty);
    }
    let (om, ox) = median(opens);
    let (sm, sx) = median(saves);
    eprintln!(
        "rich_m5: open median {om:.1} ms (max {ox:.1}); save on the update thread median \
{sm:.2} ms (max {sx:.2})"
    );
}
