//! Smooth scrolling: keyboard steps, pages, and jumps glide over frames
//! and land where an instant scroll would.

use super::history::{finish_glide, offset, send, settle};
use super::*;
use std::time::Duration;

fn fixture(tag: &str) -> (App, PointerUi, PathBuf) {
    fixture_in(App::default(), tag)
}

fn fixture_in(mut app: App, tag: &str) -> (App, PointerUi, PathBuf) {
    let dir = std::env::temp_dir().join(format!("rmdv-glide-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("fixture dir");
    let mut doc = String::new();
    for s in 0..20 {
        doc.push_str(&format!("## Section {s}\n\n"));
        for p in 0..6 {
            doc.push_str(&format!(
                "Paragraph {s}.{p} with enough words to fill a reader line here and a bit more.\n\n"
            ));
        }
    }
    std::fs::write(dir.join("doc.md"), &doc).expect("doc.md");
    let dir = canonicalize_existing_path(dir);
    app.set_workspace(dir.clone(), false);
    app.prefs.smooth_scroll = true;
    let mut ui = PointerUi::new();
    send(&mut app, &mut ui, Message::Open(dir.join("doc.md")));
    settle(&mut app, &mut ui);
    (app, ui, dir)
}

/// Where the block of source `line` is drawn, in window coordinates.
fn top_of_line(app: &App, ui: &mut PointerUi, line: u32) -> f32 {
    let idx = crate::ipc::lines::block_for_line(line, &app.block_lines).unwrap();
    let (id, _) = app.ast[idx];
    ui.find(
        app,
        Find {
            text: None,
            contains: None,
            id: Some(crate::render::block_anchor_id(id)),
            found: None,
            found_text: None,
        },
    )
    .map(|(bounds, _)| bounds.y - offset(app))
    .expect("heading built")
}

#[test]
fn a_key_step_glides_then_lands_on_the_full_distance() {
    let (mut app, mut ui, dir) = fixture("step");
    let before = offset(&app);
    send(&mut app, &mut ui, Message::ScrollBy(40.0));
    assert!(app.smooth_scroll.is_active(), "the step glides");
    finish_glide(&mut app, &mut ui);
    settle(&mut app, &mut ui);
    assert!(
        (offset(&app) - before - 40.0).abs() < 1.0,
        "moved {} px",
        offset(&app) - before
    );
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn a_page_is_the_view_less_an_overlap() {
    let (mut app, mut ui, dir) = fixture("page");
    let view_h = app.rich_extent().expect("the surface").2;
    send(&mut app, &mut ui, Message::ScrollPage(1.0));
    settle(&mut app, &mut ui);
    let expected = super::super::smooth_scroll::page_distance(view_h);
    assert!(
        (offset(&app) - expected).abs() < 1.0,
        "paged {} px, expected {expected}",
        offset(&app)
    );
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn with_smooth_scrolling_off_a_step_lands_at_once() {
    let (mut app, mut ui, dir) = fixture("off");
    app.prefs.smooth_scroll = false;
    send(&mut app, &mut ui, Message::ScrollBy(40.0));
    assert!(!app.smooth_scroll.is_active());
    settle(&mut app, &mut ui);
    assert!((offset(&app) - 40.0).abs() < 1.0, "at {}", offset(&app));
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn a_wheel_takes_over_from_a_glide() {
    let (mut app, mut ui, dir) = fixture("wheel");
    send(&mut app, &mut ui, Message::ScrollBy(400.0));
    assert!(app.smooth_scroll.is_active());
    send(&mut app, &mut ui, Message::SmoothScrollStop);
    assert!(!app.smooth_scroll.is_active());
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn an_outline_jump_far_down_glides_its_last_stretch_to_the_heading() {
    let (mut app, mut ui, dir) = fixture_in(App::reader_for_test(), "outline");
    let line = 15 * 14 + 1;
    send(&mut app, &mut ui, Message::ScrollToLine(line));
    assert!(
        app.smooth_scroll.is_active(),
        "the jump glides its last stretch"
    );
    settle(&mut app, &mut ui);
    let found = top_of_line(&app, &mut ui, line);
    let top = app.body_viewport.as_ref().unwrap().bounds().y;
    assert!((found - top).abs() < 2.0, "heading at {found}, top {top}");
    let _ = std::fs::remove_dir_all(dir);
}

/// The rows between the view and the target are laid out only as the slide
/// nears them, at heights the estimate gets wrong.
#[test]
fn a_jump_past_a_long_block_lands_on_the_heading() {
    super::load_icon_font();
    let (mut app, mut ui, dir) = fixture_in(App::reader_for_test(), "long-block");
    let rows: String = (0..600)
        .map(|i| format!("| {i} | {} |\n", "ill ".repeat(i % 7 * 20)))
        .collect();
    let doc = format!(
        "# Doc\n\n| Id | Notes |\n|---|---|\n{rows}\n## After\n\n{}",
        "Paragraph.\n\n".repeat(60)
    );
    std::fs::write(dir.join("long.md"), &doc).expect("long.md");
    for smooth in [true, false] {
        app.prefs.smooth_scroll = smooth;
        send(&mut app, &mut ui, Message::Open(dir.join("doc.md")));
        settle(&mut app, &mut ui);
        send(&mut app, &mut ui, Message::Open(dir.join("long.md")));
        settle(&mut app, &mut ui);
        let line = app.outline_sections.last().expect("sections").line;
        send(&mut app, &mut ui, Message::ScrollToLine(line));
        settle(&mut app, &mut ui);
        let found = top_of_line(&app, &mut ui, line);
        let top = app.body_viewport.as_ref().unwrap().bounds().y;
        assert!(
            (found - top).abs() < 2.0,
            "smooth {smooth}: heading at {found}, top {top}"
        );
    }
    let _ = std::fs::remove_dir_all(dir);
}

/// The surface's offset at each frame of the glide under way.
fn frames(app: &mut App, ui: &mut PointerUi) -> Vec<f32> {
    let start = std::time::Instant::now();
    let mut seen = vec![offset(app)];
    for frame in 1..=240u64 {
        if !app.smooth_scroll.is_active() {
            return seen;
        }
        let now = start + Duration::from_millis(16 * frame);
        send(app, ui, Message::SmoothScrollFrame(now));
        let redraw = Event::Window(iced::window::Event::RedrawRequested(now));
        ui.send(app, Point::new(640.0, 400.0), vec![redraw]);
        seen.push(offset(app));
    }
    panic!("the glide did not land within 240 frames");
}

/// Line of the heading `## Section {s}` in the fixture.
fn section(s: u32) -> u32 {
    s * 14 + 1
}

#[test]
fn a_far_jump_on_the_page_slides_its_last_stretch() {
    let (mut app, mut ui, dir) = fixture("page-far");
    let (_, _, view_h) = app.rich_extent().expect("the surface");
    let mut lands = Vec::new();
    for smooth in [false, true] {
        app.prefs.smooth_scroll = smooth;
        for to in [15, 2, 3] {
            send(&mut app, &mut ui, Message::ScrollToLine(section(to)));
            assert_eq!(app.smooth_scroll.is_active(), smooth, "section {to}");
            // The place to come back to is where the jump goes, not where
            // the slide is.
            let place = app.place_now();
            let seen = frames(&mut app, &mut ui);
            settle(&mut app, &mut ui);
            let landed = offset(&app);
            let there = app.place_now().expect("a place");
            let place = place.expect("a place");
            assert_eq!(place.line, there.line, "section {to}");
            assert!((place.within - there.within).abs() < 0.01, "section {to}");
            assert!((seen.last().unwrap() - landed).abs() < 0.5, "it stays");
            lands.push(landed);
            if !smooth {
                continue;
            }
            assert!(seen.len() > 12, "{} frames", seen.len());
            let whole = (landed - seen[0]).abs();
            assert!(whole > view_h * 0.3 && whole < view_h * 2.0, "{whole}");
            let down = landed > seen[0];
            for step in seen.windows(2) {
                let dy = step[1] - step[0];
                assert!(dy == 0.0 || (dy > 0.0) == down, "one way: {seen:?}");
                assert!(dy.abs() < view_h * 0.25, "no cut on the way: {dy}");
            }
        }
    }
    for to in 0..3 {
        let (cut, slid) = (lands[to], lands[to + 3]);
        assert!((cut - slid).abs() < 0.5, "same place: {cut} and {slid}");
    }
    let _ = std::fs::remove_dir_all(dir);
}

/// Starts a jump and runs a few frames of its slide.
fn half_way(app: &mut App, ui: &mut PointerUi) -> f32 {
    send(app, ui, Message::ScrollToLine(section(15)));
    let start = std::time::Instant::now();
    for frame in 1..=8 {
        let now = start + Duration::from_millis(16 * frame);
        send(app, ui, Message::SmoothScrollFrame(now));
    }
    assert!(app.smooth_scroll.is_active());
    offset(app)
}

#[test]
fn the_wheel_and_the_keys_take_over_from_a_slide_on_the_page() {
    let (mut app, mut ui, dir) = fixture("page-take-over");
    let there = half_way(&mut app, &mut ui);
    // What the subscription sends for a wheel or a press.
    send(&mut app, &mut ui, Message::SmoothScrollStop);
    settle(&mut app, &mut ui);
    assert!((offset(&app) - there).abs() < 0.5, "it stops where it is");

    send(&mut app, &mut ui, Message::ScrollToTop);
    let there = half_way(&mut app, &mut ui);
    send(&mut app, &mut ui, Message::ScrollBy(-40.0));
    settle(&mut app, &mut ui);
    assert!((offset(&app) - (there - 40.0)).abs() < 1.0, "a step up");

    // Turned off half way, the jump still arrives.
    send(&mut app, &mut ui, Message::ScrollToLine(section(15)));
    settle(&mut app, &mut ui);
    let target = offset(&app);
    send(&mut app, &mut ui, Message::ScrollToTop);
    half_way(&mut app, &mut ui);
    send(&mut app, &mut ui, Message::ToggleSmoothScroll);
    assert!((offset(&app) - target).abs() < 0.5, "at {}", offset(&app));
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn back_to_a_heading_keeps_the_space_over_it() {
    let (mut app, mut ui, dir) = fixture("page-back");
    let go = |app: &mut App, ui: &mut PointerUi, message| {
        send(app, ui, message);
        settle(app, ui);
        offset(app)
    };
    std::fs::write(dir.join("other.md"), "# Other\n").expect("other.md");
    let heading = go(&mut app, &mut ui, Message::ScrollToLine(section(9)));
    // Also from a little under the heading's space, and just into it.
    for nudge in [0.0, 1.0, 12.0, 30.0] {
        app.prefs.smooth_scroll = false;
        let left = go(&mut app, &mut ui, Message::ScrollBy(nudge));
        assert!((left - heading - nudge).abs() < 0.5);
        for smooth in [true, false] {
            app.prefs.smooth_scroll = smooth;
            go(&mut app, &mut ui, Message::Open(dir.join("other.md")));
            let back = Message::HistoryGo(HistoryDir::Back);
            let back = go(&mut app, &mut ui, back);
            assert!((back - left).abs() < 0.5, "+{nudge}: {left}, back {back}");
        }
        app.prefs.smooth_scroll = false;
        go(&mut app, &mut ui, Message::ScrollBy(-nudge));
    }
    let _ = std::fs::remove_dir_all(dir);
}
