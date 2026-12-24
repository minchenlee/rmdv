//! `goto` (IPC, `open --section`, link fragments) lands its target at the
//! top of the reader, as an outline click does (MDV-042).

use super::history::{send, settle};
use super::*;

/// A workspace whose `doc.md` has `sections` headings, each followed by
/// enough paragraphs to fill more than a screen between two headings.
fn fixture(tag: &str, sections: usize) -> (App, PointerUi, PathBuf) {
    let dir = std::env::temp_dir().join(format!("rmdv-goto-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("fixture dir");
    let mut doc = String::new();
    for s in 0..sections {
        doc.push_str(&format!("## Section {s}\n\n"));
        for p in 0..6 {
            doc.push_str(&format!(
                "Paragraph {s}.{p} with enough words to fill a reader line here and a bit more.\n\n"
            ));
        }
    }
    std::fs::write(dir.join("doc.md"), &doc).expect("doc.md");
    let dir = canonicalize_existing_path(dir);
    let mut app = App::default();
    app.set_workspace(dir.clone(), false);
    let mut ui = PointerUi::new();
    send(&mut app, &mut ui, Message::Open(dir.join("doc.md")));
    settle(&mut app, &mut ui);
    (app, ui, dir)
}

fn goto(app: &mut App, ui: &mut PointerUi, line: Option<u32>, section: Option<&str>) {
    let request = crate::ipc::Request {
        id: 7,
        cmd: crate::ipc::Cmd::Goto {
            line,
            section: section.map(str::to_owned),
            focus: crate::ipc::FocusBehavior::Suppress,
        },
    };
    send(
        app,
        ui,
        Message::Ipc(request, std::sync::Arc::new(std::sync::Mutex::new(None))),
    );
}

/// Bounds of the block that holds source `line`, as drawn, from the top of
/// the window (of the surface, where that shows). The operation reports content bounds before the reader's scroll.
pub(super) fn block_bounds(app: &App, ui: &mut PointerUi, line: u32) -> Option<Rectangle> {
    let idx = crate::ipc::lines::block_for_line(line, &app.block_lines)?;
    if app.rich_shown() {
        let (y, height) = app.rich_entry_y(idx)?;
        return Some(Rectangle {
            x: 0.0,
            y,
            width: 1.0,
            height,
        });
    }
    let (id, _) = app.ast.get(idx)?;
    ui.find(
        app,
        Find {
            text: None,
            contains: None,
            id: Some(crate::render::block_anchor_id(*id)),
            found: None,
            found_text: None,
        },
    )
    .map(|(bounds, _)| {
        let offset = app
            .body_viewport
            .as_ref()
            .map_or(0.0, |viewport| viewport.absolute_offset().y);
        Rectangle {
            y: bounds.y - offset,
            ..bounds
        }
    })
}

/// Source line of section `s`'s heading.
fn heading_line(s: u32) -> u32 {
    s * 14 + 1
}

/// Top of the page, in the coordinates of [`block_bounds`].
fn reader_top(app: &App) -> f32 {
    if app.rich_shown() {
        return 0.0;
    }
    app.body_viewport
        .as_ref()
        .map(|viewport| viewport.bounds().y)
        .expect("reader viewport")
}

#[test]
fn goto_section_lands_its_heading_at_the_top() {
    let (mut app, mut ui, dir) = fixture("section", 20);
    goto(&mut app, &mut ui, None, Some("Section 11"));
    settle(&mut app, &mut ui);
    let heading = block_bounds(&app, &mut ui, heading_line(11)).expect("heading shown");
    let top = reader_top(&app);
    assert!(
        heading.y >= top - 1.0 && heading.y < top + 48.0,
        "heading at {} with the reader top at {top}",
        heading.y
    );
    // The paragraph before it is not in view.
    let before = block_bounds(&app, &mut ui, heading_line(11) - 2);
    assert!(
        before.is_none_or(|b| b.y + b.height <= top + 1.0),
        "Paragraph 10.5 is not in view: {before:?}"
    );
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn goto_line_lands_its_block_at_the_top() {
    let (mut app, mut ui, dir) = fixture("line", 20);
    // Section 7's third paragraph: each section is 2 + 6 * 2 lines.
    let line = 7 * 14 + 2 + 2 * 2 + 1;
    goto(&mut app, &mut ui, Some(line), None);
    settle(&mut app, &mut ui);
    let para = block_bounds(&app, &mut ui, line).expect("paragraph shown");
    let top = reader_top(&app);
    assert!(
        para.y >= top - 1.0 && para.y < top + 48.0,
        "paragraph at {} with the reader top at {top}",
        para.y
    );
    let _ = std::fs::remove_dir_all(dir);
}
