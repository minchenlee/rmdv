//! A list, table, or code block of thousands of rows lays out only the rows
//! near the viewport ([`crate::row_window`]). It must look, scroll, and copy
//! as if all of them were there.

use super::tests::{changed_in_band, reader_app, ReaderUi};
use super::*;
use iced::advanced::widget::operation::{self, scrollable::AbsoluteOffset};
use iced::keyboard::Modifiers;
use iced::{keyboard, mouse, Event, Point};

// Sources stay under `prepare::OFF_THREAD_BYTES`, so they open at once.

const MIDDLE: Point = Point::new(640.0, 400.0);

fn list(items: usize) -> String {
    (0..items)
        .map(|i| format!("- [ ] item {i} with **bold** and `code`\n"))
        .collect()
}

fn table(rows: usize) -> String {
    let rows: String = (0..rows)
        .map(|i| format!("| {:04} | row **{:04}** | same note |\n", i, i))
        .collect();
    format!("| Id | Name | Notes |\n|---|---|---|\n{rows}")
}

fn code(lines: usize) -> String {
    let lines: String = (0..lines)
        .map(|i| format!("let v{i} = {i}; /* a\nb */\n"))
        .collect();
    format!("```rust\n{lines}```\n")
}

/// Settles the window the way the event loop does before it draws: redraw
/// events until nothing moves, scrolling by what the rows ask for.
fn settle(ui: &mut ReaderUi<'_>) -> f32 {
    let mut shifted = 0.0;
    for _ in 0..4 {
        ui.messages.clear();
        ui.send(
            MIDDLE,
            vec![Event::Window(iced::window::Event::RedrawRequested(
                std::time::Instant::now(),
            ))],
        );
        for message in std::mem::take(&mut ui.messages) {
            if let Message::ReaderRowsShifted(dy) = message {
                shifted += dy;
                scroll(ui, dy);
            }
        }
    }
    shifted
}

fn scroll(ui: &mut ReaderUi<'_>, y: f32) {
    let by = AbsoluteOffset { x: 0.0, y };
    let mut op = operation::scrollable::scroll_by(App::scroll_id(), by);
    ui.ui.operate(&ui.renderer, &mut op);
}

#[test]
fn a_long_block_lays_out_only_the_rows_near_the_viewport() {
    for (source, per_screen) in [(list(1200), 25), (table(1200), 15), (code(1200), 2)] {
        let app = reader_app(&source);
        let mut ui = ReaderUi::new(&app);
        settle(&mut ui);
        let texts = ui.text_bounds().len();
        assert!(texts >= per_screen, "too few texts: {texts}");
        assert!(texts < 400, "{texts} texts laid out");
        scroll(&mut ui, 12_000.0);
        settle(&mut ui);
        let texts = ui.text_bounds().len();
        assert!((per_screen..400).contains(&texts), "{texts} after a jump");
    }
}

/// The first screen of a block just short enough to lay out whole, and of
/// one long enough to window, hold the same rows: every pixel must agree.
#[test]
fn a_long_block_looks_like_a_short_one() {
    for (name, short, long) in [
        ("list", list(48), list(300)),
        ("table", table(48), table(300)),
        ("code", code(60), code(300)),
    ] {
        super::pointer_tests::load_icon_font();
        let (mut short, mut long) = (reader_app(&short), reader_app(&long));
        // Lines a whole number of pixels high: at 13.6 px a row of lines may
        // round to the neighbouring pixel.
        short.typography.code_size = 20.0;
        long.typography.code_size = 20.0;
        let (mut short, mut long) = (ReaderUi::new(&short), ReaderUi::new(&long));
        settle(&mut short);
        settle(&mut long);
        // The footer below counts words, which do differ.
        let differing = changed_in_band(&short.shot(), &long.shot(), 0.0, 740.0);
        assert_eq!(differing, 0, "{name}: {differing} pixels differ");
    }
}

/// Rows whose height the estimate gets wrong must not move the text in view
/// when they are laid out above it.
#[test]
fn rows_laid_out_above_the_viewport_do_not_move_the_text() {
    // Narrow letters: the estimate takes these items for longer than they are.
    let source: String = (0..200)
        .map(|i| format!("- {i} {}\n", "ill ".repeat(60)))
        .collect();
    // Another test adding this font halfway would reflow the text.
    super::pointer_tests::load_icon_font();
    let app = reader_app(&source);
    let mut ui = ReaderUi::new(&app);
    settle(&mut ui);
    scroll(&mut ui, 10_000.0);
    settle(&mut ui);
    let mut corrected = 0.0;
    for _ in 0..40 {
        let before = ui.shot();
        assert!(!ui.text_bounds().is_empty());
        scroll(&mut ui, -60.0);
        corrected += settle(&mut ui).abs();
        scroll(&mut ui, 60.0);
        settle(&mut ui);
        let after = ui.shot();
        let differing = changed_in_band(&before, &after, 0.0, 740.0);
        assert_eq!(differing, 0, "the text moved");
        scroll(&mut ui, -120.0);
        corrected += settle(&mut ui).abs();
    }
    assert!(corrected > 0.0, "no estimate was wrong: nothing was tested");
}

fn press(ui: &mut ReaderUi<'_>, at: Point, shift: bool) {
    let held = if shift {
        Modifiers::SHIFT
    } else {
        Modifiers::empty()
    };
    ui.send(
        at,
        vec![Event::Keyboard(keyboard::Event::ModifiersChanged(held))],
    );
    ui.click(at);
}

#[test]
fn copying_across_rows_that_are_not_laid_out_keeps_every_line() {
    for (source, expected) in [
        (list(1000), "item 500 with bold and code"),
        (
            code(1000),
            "let v500 = 500; /* a\nb */\nlet v501 = 501; /* a",
        ),
        (table(1000), "0500\nrow 0500\nsame note\n0501"),
    ] {
        let app = reader_app(&source);
        let mut ui = ReaderUi::new(&app);
        settle(&mut ui);
        let first = ui.text_bounds()[0];
        press(&mut ui, Point::new(first.x, first.y + 4.0), false);
        // Clicks far apart are no double click.
        std::thread::sleep(std::time::Duration::from_millis(400));
        scroll(&mut ui, 1.0e9);
        settle(&mut ui);
        press(&mut ui, MIDDLE, true);
        let copied = ui.cmd_c();
        assert!(
            copied.contains(expected),
            "{expected:?} is missing from {} copied bytes",
            copied.len()
        );
    }
}

#[test]
fn a_selection_inside_one_row_survives_scrolling_it_away() {
    let app = reader_app(&list(1000));
    let mut ui = ReaderUi::new(&app);
    settle(&mut ui);
    let row = ui.text_bounds()[2];
    ui.drag(
        Point::new(row.x, row.y + 8.0),
        Point::new(row.x + 600.0, row.y + 8.0),
    );
    ui.mouse(MIDDLE, mouse::Event::CursorMoved { position: MIDDLE });
    scroll(&mut ui, 20_000.0);
    settle(&mut ui);
    assert_eq!(ui.cmd_c(), "item 2 with bold and code");
}

#[test]
fn a_long_data_file_windows_and_selects_across_rows() {
    let rows: Vec<String> = (0..2000).map(|i| format!("{{\"id\": {i}}}")).collect();
    let mut app = App::default();
    let _ = app.update(Message::FileLoaded(Ok((
        PathBuf::from("/tmp/long.json"),
        format!("[{}]", rows.join(",")),
    ))));
    let mut ui = ReaderUi::new(&app);
    settle(&mut ui);
    let texts = ui.text_bounds();
    assert!((2..60).contains(&texts.len()), "{} texts", texts.len());
    ui.drag(
        Point::new(texts[0].x, texts[0].y + 4.0),
        Point::new(texts[1].x + 900.0, texts[1].y + 4.0),
    );
    let copied = ui.cmd_c();
    assert!(copied.lines().count() == 17, "{copied:?}");
}

#[test]
fn the_colors_of_long_code_arrive_after_its_text() {
    use iced::futures::StreamExt;
    let runtime = tokio::runtime::Runtime::new().expect("runtime");
    let spans = |app: &App| match app.ast.first() {
        Some((_, Block::CodeBlock { spans, .. })) => spans.len(),
        _ => panic!("no code block"),
    };
    // What the event loop does, with a look at the page after each message.
    let open = |app: &mut App, source: String| {
        let path = PathBuf::from("/nonexistent/rmdv-long-code.md");
        let mut seen = Vec::new();
        let mut queue = vec![Message::FileLoaded(Ok((path, source)))];
        while let Some(message) = queue.pop() {
            let shows = matches!(
                message,
                Message::DocumentPrepared { .. } | Message::CodeColored { .. }
            );
            let task = app.update(message);
            if shows {
                seen.push(spans(app));
            }
            let Some(mut stream) = iced_runtime::task::into_stream(task) else {
                continue;
            };
            runtime.block_on(async {
                while let Some(action) = stream.next().await {
                    if let iced_runtime::Action::Output(
                        m @ (Message::DocumentPrepared { .. } | Message::CodeColored { .. }),
                    ) = action
                    {
                        queue.push(m);
                    }
                }
            });
        }
        seen
    };

    let mut app = App::default();
    let source = code(crate::prepare::OFF_THREAD_BYTES / 16);
    let seen = open(&mut app, source.clone());
    assert_eq!(seen.len(), 2, "shown, then colored: {seen:?}");
    assert!(seen[0] == 0 && seen[1] > 1000, "{seen:?}");

    // An edit on disk: the new text comes with its colors.
    let seen = open(&mut app, source.replacen("let v0", "let w0", 1));
    assert!(seen.len() == 1 && seen[0] > 1000, "{seen:?}");

    // Colors of a text that is gone are dropped.
    let stale = Message::CodeColored {
        generation: app.prepare_generation.wrapping_sub(1),
        spans: vec![(0, Vec::new())],
    };
    let _ = app.update(stale);
    assert!(spans(&app) > 1000);
}
