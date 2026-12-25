//! Where jumps, search hits, and remembered places land, to the line.
//!
//! Every fixture line carries its own mark (`mk0123` on source line 123), so
//! a test can ask the drawn page which source line is where.

use super::history::{offset, scroll_down, send, settle};
use super::*;
use crate::select_scope::TextState;

/// Text lines the reader draws, as (y from the reader's top, text).
fn drawn_lines(app: &App, ui: &mut PointerUi) -> Vec<(f32, String)> {
    struct Lines(Vec<(f32, String)>);
    impl Operation for Lines {
        fn traverse(&mut self, operate: &mut dyn FnMut(&mut dyn Operation)) {
            operate(self);
        }
        fn custom(&mut self, _id: Option<&Id>, bounds: Rectangle, state: &mut dyn std::any::Any) {
            let Some(text) = state.downcast_ref::<TextState>() else {
                return;
            };
            let all = text.text_between(Default::default(), text.end());
            for (i, line) in all.split('\n').enumerate() {
                self.0
                    .push((bounds.y + text.line_extent(i).0, line.to_string()));
            }
        }
    }
    let mut op = Lines(Vec::new());
    ui.operate(app, &mut op);
    let top = app.body_viewport.as_ref().expect("viewport").bounds().y + offset(app);
    op.0.into_iter().map(|(y, text)| (y - top, text)).collect()
}

/// How far below the reader's top the line with `mark` is drawn.
fn y_of(app: &App, ui: &mut PointerUi, mark: &str) -> Option<f32> {
    drawn_lines(app, ui)
        .into_iter()
        .find(|(_, text)| text.contains(mark))
        .map(|(y, _)| y)
}

fn mark(line: usize) -> String {
    format!("mk{line:04}")
}

/// `count` lines made by `line(mark)`, which starts at source line `first`.
fn marked(first: usize, count: usize, line: impl Fn(String) -> String) -> String {
    (first..first + count)
        .map(|n| line(mark(n)) + "\n")
        .collect()
}

const FILLER: &str = "word 字詞 and more words to wrap over the reader line, ";

fn varied(m: &str) -> String {
    let n: usize = m[2..].parse().unwrap();
    format!("{m} {}", FILLER.repeat(n * 7 % 5))
}

/// Source with something to jump into from line 3, and enough below it.
fn doc(kind: &str) -> (String, std::ops::Range<usize>) {
    let (body, lines) = match kind {
        "table" => (
            format!(
                "| {} | b |\n|---|---|\n{}",
                mark(3),
                marked(5, 400, |m| format!("| {} | x |", varied(&m)))
            ),
            5..405,
        ),
        "short table" => (
            format!(
                "| {} | b |\n|---|---|\n{}",
                mark(3),
                marked(5, 40, |m| format!("| {} | x |", varied(&m)))
            ),
            5..45,
        ),
        "list" => (marked(3, 400, |m| format!("- {}", varied(&m))), 3..403),
        "nested list" => (
            marked(3, 300, |m| {
                let n: usize = m[2..].parse().unwrap();
                let pad = if n % 30 == 3 { "" } else { "  " };
                format!("{pad}- {}", varied(&m))
            }),
            3..303,
        ),
        "code" => (
            format!(
                "```rust\n{}```\n",
                marked(4, 400, |m| format!("let {m} = 1;"))
            ),
            4..404,
        ),
        "short code" => (
            format!("```\n{}```\n", marked(4, 100, |m| format!("let {m}"))),
            4..104,
        ),
        "quote" => (marked(3, 60, |m| format!("> {m}")), 3..63),
        "callout" => (
            format!(
                "> [!note] {}\n{}",
                mark(3),
                marked(4, 60, |m| format!("> - {m}"))
            ),
            4..64,
        ),
        "paragraph" => (marked(3, 80, |m| m), 3..83),
        _ => unreachable!(),
    };
    let tail: String = (1000..1060)
        .map(|n| format!("{} tail.\n\n", mark(n)))
        .collect();
    (format!("# Doc\n\n{body}\n{tail}"), lines)
}

fn opened(tag: &str, name: &str, source: &str) -> (App, PointerUi, PathBuf) {
    load_icon_font();
    let tag = tag.replace(' ', "-");
    let dir = std::env::temp_dir().join(format!("rmdv-landing-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("fixture dir");
    std::fs::write(dir.join(name), source).expect("fixture");
    std::fs::write(dir.join("other.md"), "# Other\n\nshort\n").expect("other");
    let dir = canonicalize_existing_path(dir);
    let mut app = App::reader_for_test();
    app.set_workspace(dir.clone(), false);
    app.prefs.smooth_scroll = false;
    let mut ui = PointerUi::new();
    open(&mut app, &mut ui, &dir.join(name));
    (app, ui, dir)
}

fn open(app: &mut App, ui: &mut PointerUi, path: &Path) {
    send(app, ui, Message::Open(path.to_path_buf()));
    settle(app, ui);
    settle(app, ui);
}

fn goto_line(app: &mut App, ui: &mut PointerUi, line: usize) {
    let request = crate::ipc::Request {
        id: 7,
        cmd: crate::ipc::Cmd::Goto {
            line: Some(line as u32),
            section: None,
            focus: crate::ipc::FocusBehavior::Suppress,
        },
    };
    let reply = std::sync::Arc::new(std::sync::Mutex::new(None));
    send(app, ui, Message::Ipc(request, reply));
    settle(app, ui);
    settle(app, ui);
}

/// The line `rmdv current` answers.
fn current(app: &mut App, ui: &mut PointerUi) -> Option<u64> {
    let request = crate::ipc::Request {
        id: 8,
        cmd: crate::ipc::Cmd::Current,
    };
    let (tx, mut rx) = futures::channel::oneshot::channel();
    let reply = std::sync::Arc::new(std::sync::Mutex::new(Some(tx)));
    send(app, ui, Message::Ipc(request, reply));
    let response = rx.try_recv().expect("open").expect("answered");
    response.result?["line"].as_u64()
}

/// A scroll came to rest: the timer that waits for it fires.
fn rest(app: &mut App, ui: &mut PointerUi) {
    send(app, ui, Message::TabsPersist(app.tabs_persist_generation));
}

/// Three lines spread over the block.
fn samples(lines: &std::ops::Range<usize>) -> [usize; 3] {
    let n = lines.len();
    [n / 6, n / 2, n * 4 / 5].map(|k| lines.start + k)
}

fn search(app: &mut App, ui: &mut PointerUi, query: &str) {
    send(app, ui, Message::QueryChanged(query.into()));
    settle(app, ui);
    settle(app, ui);
}

/// Goes to, searches for, and comes back to lines all over one kind of
/// block.
fn lands_everywhere(kind: &str) {
    let (source, lines) = doc(kind);
    let (mut app, mut ui, dir) = opened(kind, "doc.md", &source);
    let view_h = app.body_viewport_h();
    for smooth in [false, true] {
        app.prefs.smooth_scroll = smooth;
        for line in samples(&lines) {
            goto_line(&mut app, &mut ui, line);
            let y = y_of(&app, &mut ui, &mark(line)).expect("the line shows");
            assert!((0.0..24.0).contains(&y), "goto {line} lands at {y}");
            assert_eq!(current(&mut app, &mut ui), Some(line as u64));
        }
        for line in samples(&lines) {
            search(&mut app, &mut ui, &mark(line));
            let y = y_of(&app, &mut ui, &mark(line)).expect("the match shows");
            assert!(
                (view_h * 0.3..view_h * 0.46).contains(&y),
                "match on {line} lands at {y} of {view_h}"
            );
        }
        search(&mut app, &mut ui, "");
    }
    // Read a while, leave, and come back: in the same window, then in one
    // of another size.
    goto_line(&mut app, &mut ui, samples(&lines)[1]);
    scroll_down(&mut app, &mut ui, 2);
    rest(&mut app, &mut ui);
    let (was, text) = drawn_lines(&app, &mut ui)
        .into_iter()
        .find(|(y, text)| *y >= 0.0 && text.contains("mk"))
        .expect("a marked line on screen");
    let top = &text[text.find("mk").unwrap()..][..6];
    for size in [WINDOW, Size::new(900.0, 700.0)] {
        open(&mut app, &mut ui, &dir.join("other.md"));
        ui.size = size;
        open(&mut app, &mut ui, &dir.join("doc.md"));
        let y = y_of(&app, &mut ui, top).expect("the line shows again");
        // A long line wraps into more rows of text in the narrow window.
        let slack = if size == WINDOW { 1.0 } else { 60.0 };
        assert!((y - was).abs() <= slack, "{top} was at {was}, is at {y}");
    }
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn a_table_lands_on_the_line() {
    lands_everywhere("table");
}

#[test]
fn a_short_table_lands_on_the_line() {
    lands_everywhere("short table");
}

#[test]
fn a_list_lands_on_the_line() {
    lands_everywhere("list");
}

#[test]
fn a_nested_list_lands_on_the_line() {
    lands_everywhere("nested list");
}

#[test]
fn code_lands_on_the_line() {
    lands_everywhere("code");
}

#[test]
fn short_code_lands_on_the_line() {
    lands_everywhere("short code");
}

#[test]
fn a_quote_lands_on_the_line() {
    lands_everywhere("quote");
}

#[test]
fn a_callout_lands_on_the_line() {
    lands_everywhere("callout");
}

#[test]
fn a_paragraph_lands_on_the_line() {
    lands_everywhere("paragraph");
}

/// `sections` sections of long, wrapping paragraphs. Their heights are far
/// from the estimate.
fn chapters(first: usize, sections: usize) -> String {
    let mut line = first;
    let mut out = String::new();
    for section in 0..sections {
        out.push_str(&format!("## Section {section}\n\n"));
        line += 2;
        for _ in 0..5 {
            out.push_str(&format!("{} {}\n\n", mark(line), FILLER.repeat(12)));
            line += 2;
        }
    }
    out
}

/// The first marked line at or below the reader's top, and where it is.
fn top_mark(app: &App, ui: &mut PointerUi) -> (f32, String) {
    let (y, text) = drawn_lines(app, ui)
        .into_iter()
        // A line put at the top may sit a fraction of a pixel above it.
        .find(|(y, text)| *y >= -1.0 && text.contains("mk"))
        .expect("a marked line on screen");
    let at = text.find("mk").unwrap();
    (y, text[at..at + 6].to_string())
}

#[test]
fn the_outline_marks_the_section_on_screen() {
    // Laid out whole, and only near the viewport.
    for (sections, windowed) in [(10, false), (20, true)] {
        let (mut app, mut ui, dir) = opened("outline", "doc.md", &chapters(1, sections));
        assert_eq!(app.virt_window.active, windowed, "{sections} sections");
        for _ in 0..12 {
            scroll_down(&mut app, &mut ui, 7);
            let shown = drawn_lines(&app, &mut ui)
                .into_iter()
                .take_while(|(y, _)| *y <= 0.0)
                .filter_map(|(_, text)| text.strip_prefix("Section ")?.parse().ok())
                .last()
                .unwrap_or(0usize);
            assert_eq!(app.outline_cursor, shown, "at {}", offset(&app));
        }
        let _ = std::fs::remove_dir_all(dir);
    }
}

#[test]
fn an_edit_elsewhere_keeps_the_place_of_a_closed_file() {
    let (mut app, mut ui, dir) = opened("edited", "doc.md", &chapters(1, 20));
    scroll_down(&mut app, &mut ui, 30);
    let (was, line) = top_mark(&app, &mut ui);
    open(&mut app, &mut ui, &dir.join("other.md"));
    let added = "A new paragraph above.\n\n".repeat(30);
    std::fs::write(dir.join("doc.md"), added + &chapters(1, 20)).expect("edit");
    open(&mut app, &mut ui, &dir.join("doc.md"));
    let y = y_of(&app, &mut ui, &line).expect("still shown");
    assert!((y - was).abs() <= 2.0, "{line} was at {was}, is at {y}");
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn another_font_size_or_width_keeps_the_line_at_the_top() {
    let (mut app, mut ui, dir) = opened("reflow", "doc.md", &chapters(1, 20));
    // A paragraph at the very top, so its first line cannot reflow away.
    goto_line(&mut app, &mut ui, 125);
    send(&mut app, &mut ui, Message::SmoothScrollStop);
    let (_, line) = top_mark(&app, &mut ui);
    let near = |app: &App, ui: &mut PointerUi, what: &str| {
        let y = y_of(app, ui, &line).expect("still shown");
        assert!(y.abs() <= 30.0, "{what}: {line} is at {y}");
    };
    for _ in 0..4 {
        send(&mut app, &mut ui, Message::FontSizeUp);
        settle(&mut app, &mut ui);
    }
    near(&app, &mut ui, "larger font");
    for width in [1100.0, 900.0, 700.0, 1280.0] {
        ui.size = Size::new(width, 800.0);
        settle(&mut app, &mut ui);
        near(&app, &mut ui, "another width");
    }
    send(&mut app, &mut ui, Message::FontSizeReset);
    settle(&mut app, &mut ui);
    near(&app, &mut ui, "font reset");
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn a_wheel_after_a_jump_moves_the_page_as_far_as_ever() {
    let (source, _) = doc("table");
    let (mut app, mut ui, dir) = opened("wheel", "doc.md", &source);
    goto_line(&mut app, &mut ui, 205);
    let before = y_of(&app, &mut ui, &mark(205)).expect("landed");
    scroll_down(&mut app, &mut ui, 1);
    let after = y_of(&app, &mut ui, &mark(205)).expect("still laid out");
    assert!((before - after - 120.0).abs() < 1.0, "{before} to {after}");
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn a_row_with_only_a_sliver_showing_keeps_the_page_in_place() {
    let (source, _) = doc("list");
    let (mut app, mut ui, dir) = opened("sliver", "doc.md", &source);
    goto_line(&mut app, &mut ui, 205);
    // Row by row, every few pixels of what the top edge can cut.
    for step in 0..12 {
        send(&mut app, &mut ui, Message::ReaderRowsShifted(3.0));
        send(&mut app, &mut ui, Message::SmoothScrollStop);
        settle(&mut app, &mut ui);
        rest(&mut app, &mut ui);
        let (was, line) = top_mark(&app, &mut ui);
        open(&mut app, &mut ui, &dir.join("other.md"));
        open(&mut app, &mut ui, &dir.join("doc.md"));
        let y = y_of(&app, &mut ui, &line).expect("still shown");
        assert!(
            (y - was).abs() <= 1.0,
            "{step}: {line} was at {was}, is at {y}"
        );
    }
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn a_search_starts_at_the_line_being_read() {
    let (mut app, mut ui, dir) = opened("from-here", "doc.md", &chapters(1, 20));
    goto_line(&mut app, &mut ui, 121);
    let at = offset(&app);
    send(&mut app, &mut ui, Message::ToggleSearch);
    search(&mut app, &mut ui, "字詞");
    let moved = (offset(&app) - at).abs();
    assert!(moved < app.body_viewport_h(), "moved {moved} px away");
    assert!(app.match_idx > 0);
    // The matches above are still there, one step back.
    let first = app.match_idx;
    send(&mut app, &mut ui, Message::PrevMatch);
    assert_eq!(app.match_idx, first - 1);
    // Only matches above: the search wraps to the document's first.
    search(&mut app, &mut ui, &mark(3));
    assert_eq!(app.match_idx, 0);
    assert!(y_of(&app, &mut ui, &mark(3)).is_some_and(|y| y >= 0.0));
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn a_search_inside_a_long_table_starts_at_the_row_being_read() {
    let (source, _) = doc("table");
    let (mut app, mut ui, dir) = opened("from-row", "doc.md", &source);
    goto_line(&mut app, &mut ui, 205);
    send(&mut app, &mut ui, Message::SmoothScrollStop);
    rest(&mut app, &mut ui);
    send(&mut app, &mut ui, Message::ToggleSearch);
    search(&mut app, &mut ui, "mk0");
    assert_eq!(app.match_idx, 205 - 4, "header, then rows from line 5");
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn a_finished_search_lets_go_of_its_match() {
    let (source, lines) = doc("short code");
    let (mut app, mut ui, dir) = opened("let-go", "doc.md", &source);
    let line = mark(samples(&lines)[2]);
    for end in [
        Message::ToggleSearch,
        Message::QueryChanged(String::new()),
        Message::QueryChanged("nowhere".into()),
    ] {
        ui.size = WINDOW;
        if !app.search_open {
            send(&mut app, &mut ui, Message::ToggleSearch);
        }
        search(&mut app, &mut ui, &line);
        let was = y_of(&app, &mut ui, &line).expect("the match shows");
        send(&mut app, &mut ui, end.clone());
        settle(&mut app, &mut ui);
        ui.size = Size::new(1280.0, 700.0);
        settle(&mut app, &mut ui);
        let y = y_of(&app, &mut ui, &line).expect("still shown");
        assert!((y - was).abs() <= 1.0, "{end:?}: from {was} to {y}");
    }
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn a_match_across_formatting_or_inside_a_folded_callout_is_shown() {
    let source = format!(
        "{}\n- one\n  > see the **bold** [link](x.md) here\n\n> [!note]- Folded\n> hidden words\n\n{}",
        "Paragraph.\n\n".repeat(60),
        "Paragraph.\n\n".repeat(60),
    );
    let (mut app, mut ui, dir) = opened("across", "doc.md", &source);
    for (query, line) in [("the bold LINK", "see the"), ("hidden", "hidden words")] {
        search(&mut app, &mut ui, query);
        assert_eq!(app.matches.len(), 1, "{query}");
        let y = y_of(&app, &mut ui, line).expect("shown");
        assert!((200.0..400.0).contains(&y), "{query} lands at {y}");
    }
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn a_data_file_lands_on_the_line_too() {
    let rows: Vec<String> = (2..902)
        .map(|n| format!("{{\"id\": \"{}\", \"v\": [1, 2]}}", mark(n)))
        .collect();
    let source = format!("[\n{}\n]\n", rows.join(",\n"));
    let (mut app, mut ui, dir) = opened("data", "data.json", &source);
    for line in [150, 451, 700] {
        goto_line(&mut app, &mut ui, line);
        let y = y_of(&app, &mut ui, &mark(line)).expect("laid out");
        // The row's opening brace comes first.
        assert!((0.0..60.0).contains(&y), "line {line} lands at {y}");
        assert_eq!(current(&mut app, &mut ui), Some(line as u64));
        search(&mut app, &mut ui, &mark(line + 30));
        let y = y_of(&app, &mut ui, &mark(line + 30)).expect("laid out");
        assert!((200.0..400.0).contains(&y), "match lands at {y}");
    }
    let _ = std::fs::remove_dir_all(dir);
}
