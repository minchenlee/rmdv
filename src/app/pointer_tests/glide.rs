//! Smooth scrolling: keyboard steps, pages, and jumps glide over frames
//! and land where an instant scroll would.

use super::history::{finish_glide, offset, send, settle};
use super::*;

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
