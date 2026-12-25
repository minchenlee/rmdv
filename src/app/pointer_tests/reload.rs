//! MDV-033: a reload of the open file (an external write, a save) keeps
//! block ids for blocks that did not change, their measured heights and
//! folds, and the block at the top of the viewport where it was.

use super::history::{send, settle};
use super::*;

const READER: Point = Point::new(700.0, 420.0);

fn long_doc(prefix: &str) -> String {
    let mut s = String::from(prefix);
    s.push_str("# Top\n\n");
    for i in 0..400 {
        if i % 50 == 0 {
            s.push_str(&format!("## Section {i}\n\n"));
        }
        s.push_str(&format!(
            "Paragraph {i} with enough words to fill a reader line here.\n\n"
        ));
    }
    s
}

fn fixture(tag: &str) -> (App, PathBuf) {
    let dir = std::env::temp_dir().join(format!("rmdv-reload-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("fixture dir");
    let path = dir.join("doc.md");
    std::fs::write(&path, long_doc("")).expect("doc.md");
    let dir = canonicalize_existing_path(dir);
    let mut app = App::reader_for_test();
    app.set_workspace(dir.clone(), false);
    (app, dir)
}

fn reload(app: &mut App, ui: &mut PointerUi, path: &Path, text: String) {
    std::fs::write(path, &text).expect("rewrite");
    send(app, ui, Message::FileLoaded(Ok((path.to_path_buf(), text))));
    settle(app, ui);
}

/// The block at the top of the reader's viewport, how far into it the
/// viewport starts, and the scroll offset.
fn top_block(app: &App) -> Option<(BlockId, f32, f32)> {
    let offset = app.body_offset();
    let dpos = app.virt_window.display_pos_at(offset)?;
    let (id, _) = app.ast.get(*app.virt_window.display.get(dpos)?)?;
    Some((*id, offset - app.virt_window.block_top(dpos), offset))
}

#[test]
fn inserting_above_the_viewport_keeps_ids_folds_heights_and_place() {
    let (mut app, dir) = fixture("insert");
    let mut ui = PointerUi::new();
    let path = dir.join("doc.md");
    send(&mut app, &mut ui, Message::Open(path.clone()));
    settle(&mut app, &mut ui);
    assert!(app.virt_window.active, "long enough to window");

    // Fold the last section, then scroll well into the document.
    let fold_id = app
        .ast
        .iter()
        .rev()
        .find(|(_, b)| matches!(b, Block::Heading { level: 2, .. }))
        .map(|(id, _)| *id)
        .expect("a section heading");
    send(&mut app, &mut ui, Message::ToggleFold(fold_id));
    for _ in 0..30 {
        for message in ui.wheel(&app, READER) {
            send(&mut app, &mut ui, message);
        }
    }
    settle(&mut app, &mut ui);
    let (anchor_id, within, offset) = top_block(&app).expect("scrolled");
    assert!(offset > 800.0, "scrolled: {offset}");
    let anchor_block = app
        .ast
        .iter()
        .find(|(id, _)| *id == anchor_id)
        .map(|(_, b)| b.clone())
        .expect("anchor block");
    let old_ids: Vec<BlockId> = app.ast.iter().map(|(id, _)| *id).collect();
    let measured: Vec<BlockId> = old_ids
        .iter()
        .copied()
        .filter(|id| app.height_cache.is_measured(*id))
        .collect();
    assert!(!measured.is_empty(), "some heights measured");

    let mut prefix = String::from("# Inserted\n\n");
    for i in 0..20 {
        prefix.push_str(&format!(
            "New paragraph {i} written by another program.\n\n"
        ));
    }
    reload(&mut app, &mut ui, &path, long_doc(&prefix));

    // Every old block survives with its id, after the 21 new ones.
    let new_ids: Vec<BlockId> = app.ast.iter().map(|(id, _)| *id).collect();
    assert_eq!(new_ids.len(), old_ids.len() + 21);
    assert_eq!(&new_ids[21..], &old_ids[..]);
    assert!(app.folded.contains(&fold_id), "the fold survives");
    for id in &measured {
        assert!(app.height_cache.is_measured(*id), "height kept for {id:?}");
    }

    // The same block is at the top of the viewport, at the same depth.
    let (after_id, after_within, after_offset) = top_block(&app).expect("still scrolled");
    let after_block = app
        .ast
        .iter()
        .find(|(id, _)| *id == after_id)
        .map(|(_, b)| b.clone())
        .expect("anchor block after");
    assert_eq!(after_block, anchor_block, "same block at the top");
    assert!(
        (after_within - within).abs() < 8.0,
        "same depth into it: {within} → {after_within}"
    );
    assert!(after_offset > offset + 200.0, "moved down by the insert");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn an_edited_block_keeps_its_id_and_drops_its_height() {
    let (mut app, dir) = fixture("edit");
    let mut ui = PointerUi::new();
    let path = dir.join("doc.md");
    send(&mut app, &mut ui, Message::Open(path.clone()));
    settle(&mut app, &mut ui);
    let old_ids: Vec<BlockId> = app.ast.iter().map(|(id, _)| *id).collect();
    let edited = old_ids[2];
    app.height_cache.set_measured(edited, 123.0);
    let text = long_doc("").replacen("Paragraph 0 with", "Paragraph zero, edited, with", 1);
    reload(&mut app, &mut ui, &path, text);
    let new_ids: Vec<BlockId> = app.ast.iter().map(|(id, _)| *id).collect();
    assert_eq!(new_ids, old_ids);
    assert_ne!(
        app.height_cache.get(edited, &app.ast[2].1),
        123.0,
        "the old height is not reused for new text"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn another_file_gets_fresh_ids() {
    let (mut app, dir) = fixture("switch");
    let mut ui = PointerUi::new();
    let (a, b) = (dir.join("doc.md"), dir.join("other.md"));
    std::fs::write(&b, "Other.\n\nMore.\n").expect("other.md");
    send(&mut app, &mut ui, Message::Open(a.clone()));
    settle(&mut app, &mut ui);
    assert_eq!(app.ast_identity_file.as_deref(), Some(a.as_path()));
    send(&mut app, &mut ui, Message::Open(b.clone()));
    settle(&mut app, &mut ui);
    assert_eq!(app.ast_identity_file.as_deref(), Some(b.as_path()));
    assert_eq!(app.ast_identity.len(), app.ast.len());
    let _ = std::fs::remove_dir_all(&dir);
}

// --- MDV-032: large documents are prepared off the UI thread ---------------

fn big_doc(tag: &str) -> String {
    let mut s = format!("# {tag}\n\n");
    while s.len() < crate::prepare::OFF_THREAD_BYTES + 1024 {
        s.push_str("A paragraph long enough to make the file large quickly.\n\n");
        s.push_str("```rust\nfn main() { println!(\"hi\"); }\n```\n\n");
    }
    s
}

fn first_heading(app: &App) -> String {
    match app.ast.first() {
        Some(entry @ (_, Block::Heading { .. })) => {
            crate::plain_text::document(std::slice::from_ref(entry))
                .trim()
                .to_string()
        }
        _ => String::new(),
    }
}

#[test]
fn a_large_file_is_prepared_on_a_worker_and_then_applied() {
    let (mut app, dir) = fixture("big");
    let path = dir.join("big.md");
    let text = big_doc("Big");
    std::fs::write(&path, &text).expect("big.md");
    // The update itself does not parse: the old document stays.
    let task = app.update(Message::FileLoaded(Ok((path.clone(), text.clone()))));
    assert!(app.ast.is_empty(), "nothing parsed on the UI thread");
    assert!(app.file.is_none());
    let mut ui = PointerUi::new();
    super::history::run(&mut app, &mut ui, task);
    assert_eq!(app.file.as_deref(), Some(path.as_path()));
    assert_eq!(first_heading(&app), "Big");
    assert!(app
        .ast
        .iter()
        .any(|(_, b)| matches!(b, Block::CodeBlock { spans, .. } if !spans.is_empty())));
    assert_eq!(app.block_lines.len(), app.ast.len());
    assert_eq!(app.outline_sections.len(), 1);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_stale_prepared_document_is_dropped() {
    let (mut app, dir) = fixture("stale");
    let (a, b) = (dir.join("a.md"), dir.join("b.md"));
    let first = app.update(Message::FileLoaded(Ok((a.clone(), big_doc("First")))));
    // A newer open wins even though it is small and applies at once.
    let _ = app.update(Message::FileLoaded(Ok((b.clone(), "# Second\n".into()))));
    assert_eq!(first_heading(&app), "Second");
    let mut ui = PointerUi::new();
    super::history::run(&mut app, &mut ui, first);
    assert_eq!(
        app.file.as_deref(),
        Some(b.as_path()),
        "the older result lost"
    );
    assert_eq!(first_heading(&app), "Second");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_small_file_still_applies_in_the_same_update() {
    let (mut app, dir) = fixture("small");
    let path = dir.join("small.md");
    let _ = app.update(Message::FileLoaded(Ok((
        path.clone(),
        "# Small\n\nText.\n".into(),
    ))));
    assert_eq!(app.file.as_deref(), Some(path.as_path()));
    assert_eq!(first_heading(&app), "Small");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_newer_open_outdates_a_document_still_preparing() {
    let (mut app, dir) = fixture("newer-open");
    let (a, b) = (dir.join("a.md"), dir.join("b.md"));
    std::fs::write(&b, "# Bee\n").expect("b.md");
    let prepare_a = app.update(Message::FileLoaded(Ok((a.clone(), big_doc("Ay")))));
    // The read of B starts before A's prepare lands, and finishes after.
    let read_b = app.update(Message::Open(b.clone()));
    let mut ui = PointerUi::new();
    super::history::run(&mut app, &mut ui, prepare_a);
    assert!(app.file.is_none(), "A no longer applies");
    super::history::run(&mut app, &mut ui, read_b);
    assert_eq!(app.file.as_deref(), Some(b.as_path()));
    assert_eq!(first_heading(&app), "Bee");
    let _ = std::fs::remove_dir_all(&dir);
}
