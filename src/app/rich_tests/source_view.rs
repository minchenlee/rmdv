//! The switch between the document and its source, both ways.

use super::*;
use iced::widget::text_editor::{Action as Ed, Cursor, Edit, Motion, Position};

fn toggle(h: &mut H) {
    let _ = h.app.update(Message::ToggleViewMode);
    if h.app.editor.is_some() {
        focus(h);
    }
    let _ = h.pixels();
}

/// What the focus task of the switch does.
fn focus(h: &mut H) {
    let cache = h.cache.take().unwrap_or_default();
    let mut ui = UserInterface::build(h.app.view(), SIZE, cache, &mut h.renderer);
    let mut focus = iced::advanced::widget::operation::focusable::focus::<()>(App::editor_id());
    ui.operate(&h.renderer, &mut focus);
    h.cache = Some(ui.into_cache());
}

fn edit(h: &mut H, action: Ed) {
    let _ = h.app.update(Message::EditorAction(action));
}

fn source_cursor(h: &H) -> Cursor {
    h.app.editor.as_ref().expect("the source view").cursor()
}

/// The caret as an offset of the source.
fn source_caret(h: &H) -> usize {
    let ed = h.app.editor.as_ref().expect("the source view");
    crate::source_editor::offset_of(ed, ed.cursor().position)
}

fn source_y(h: &H) -> f32 {
    (h.app.source_view.seen.caret_y.get()).expect("the editor drew its caret")
}

fn caret_y(h: &H) -> f32 {
    rd(&h.app).view.caret_rect().expect("a caret").y
}

fn put_caret(h: &mut H, needle: &str, byte: usize) {
    caret_at(h, needle, byte);
    // The document learns of it as from an arrow key.
    h.key(named(key::Named::ArrowRight, key::Code::ArrowRight));
    let _ = h.pixels();
}

/// Another program writes the open file.
fn reload(h: &mut H, text: &str) {
    let path = h.app.file.clone().unwrap();
    let request = h.app.begin_watcher_reload(path.clone()).unwrap();
    let _ = h.app.update(Message::FileChangedLoaded {
        request,
        result: Ok((path, text.into())),
    });
}

/// One source line, the height the switch may be off by.
const LINE: f32 = 28.0;

#[test]
fn rich_app_source_keeps_the_caret_and_its_height() {
    let mut h = H::new(&long(80));
    let _ = h.pixels();
    let key = row_with(&h.app, "number 40 ");
    rd(&h.app).view.hold(
        key,
        crate::edit::HeldSpot::Start,
        crate::edit::HeldAt::Y(300.0),
    );
    let _ = h.pixels();
    put_caret(&mut h, "number 40 ", 12);
    let y = caret_y(&h);
    assert!((250.0..350.0).contains(&y), "{y}");
    let at = h.app.source.find("Paragraph number 40").unwrap() + 13;

    toggle(&mut h);
    assert_eq!(source_caret(&h), at);
    assert!((source_y(&h) - y).abs() < LINE, "{} / {y}", source_y(&h));

    // Straight back: the same place, at the height of the source's caret.
    toggle(&mut h);
    let caret = rd(&h.app).view.caret().expect("the caret is back");
    assert_eq!(caret, TextPos { key, byte: 13 });
    assert!((caret_y(&h) - y).abs() < LINE, "{} / {y}", caret_y(&h));

    // Moved in the source: the caret comes along.
    toggle(&mut h);
    for _ in 0..4 {
        edit(&mut h, Ed::Move(Motion::Down));
    }
    let _ = h.pixels();
    let y = source_y(&h);
    toggle(&mut h);
    let caret = rd(&h.app).view.caret().expect("a caret");
    let key = row_with(&h.app, "number 42 ");
    assert_eq!(caret, TextPos { key, byte: 13 });
    assert!((caret_y(&h) - y).abs() < LINE, "{} / {y}", caret_y(&h));
    h.type_text("Z");
    h.app.rich_settle();
    assert!(
        h.app.source.contains("Paragraph numZber 42"),
        "typing goes on"
    );
}

#[test]
fn rich_app_source_keeps_a_selection_and_a_table_cell() {
    let mut h = H::new("Some **bold** words.\n\n| a | b |\n|---|---|\n| one | two |\n");
    let _ = h.pixels();
    let key = row_with(&h.app, "Some bold");
    let node = NodeId(key);
    let sel = crate::doc::Selection {
        anchor: crate::doc::Pos { node, byte: 5 },
        head: crate::doc::Pos { node, byte: 9 },
    };
    h.app
        .rich
        .doc
        .as_mut()
        .unwrap()
        .doc
        .set_selection(Some(sel));
    toggle(&mut h);
    let ed = h.app.editor.as_ref().unwrap();
    assert_eq!(ed.selection().as_deref(), Some("bold"));
    toggle(&mut h);
    assert_eq!(rd(&h.app).doc.selection(), Some(sel));

    toggle(&mut h);
    let at = h.app.source.find("two").unwrap() + 1;
    let ed = h.app.editor.as_mut().unwrap();
    let position = crate::source_editor::position_at(ed, at);
    ed.move_to(Cursor {
        position,
        selection: None,
    });
    toggle(&mut h);
    let cell = rd(&h.app)
        .doc
        .table_selection()
        .expect("a caret in the cell");
    assert_eq!((cell.head, cell.anchor), (1, 1));
    toggle(&mut h);
    assert_eq!(source_caret(&h), at);
}

#[test]
fn rich_app_source_without_a_caret_starts_at_the_line_read() {
    let mut h = H::new(&long(80));
    let _ = h.pixels();
    let key = row_with(&h.app, "number 30 ");
    rd(&h.app)
        .view
        .hold(key, crate::edit::HeldSpot::Start, crate::edit::HeldAt::Top);
    let _ = h.pixels();
    let scroll = rd(&h.app).view.scroll();
    assert!(scroll > 0.0);
    toggle(&mut h);
    let line = source_cursor(&h).position.line;
    assert!((58..=60).contains(&line), "{line}");
    assert!(source_y(&h) < 100.0, "{}", source_y(&h));
    // Only looked: the reader is where it was, with no caret.
    toggle(&mut h);
    assert_eq!(rd(&h.app).view.caret(), None);
    assert_eq!(rd(&h.app).view.scroll(), scroll);
}

#[test]
fn rich_app_source_undo_goes_through_the_switch() {
    let mut h = H::new("One.\n\nTwo.\n");
    let _ = h.pixels();
    caret_at(&h, "One", 0);
    h.type_text("A");
    toggle(&mut h);
    edit(&mut h, Ed::Edit(Edit::Insert('B')));
    edit(&mut h, Ed::Edit(Edit::Insert('C')));
    toggle(&mut h);
    assert_eq!(h.app.source, "ABCOne.\n\nTwo.\n");
    let undo = |h: &mut H| {
        h.key(cmd("z", key::Code::KeyZ));
        h.app.rich_settle();
        h.app.source.clone()
    };
    // The visit is one step, the edit before it another.
    assert_eq!(undo(&mut h), "AOne.\n\nTwo.\n");
    // The source goes on where the document's undo is.
    toggle(&mut h);
    let text = |h: &H| h.app.editor.as_ref().unwrap().text();
    let _ = h.app.update(Message::EditorUndo);
    assert_eq!(text(&h), "One.\n\nTwo.\n");
    let _ = h.app.update(Message::EditorUndo);
    assert_eq!(text(&h), "One.\n\nTwo.\n", "nothing is left");
    let _ = h.app.update(Message::EditorRedo);
    assert_eq!(text(&h), "AOne.\n\nTwo.\n");
    let _ = h.app.update(Message::EditorUndo);
    toggle(&mut h);
    assert_eq!(h.app.source, "One.\n\nTwo.\n");
    assert_eq!(rd(&h.app).doc.markdown(), "One.\n\nTwo.\n");
    assert!(row_with(&h.app, "One.") > 0, "the rows follow");
    assert!(!h.app.dirty);
}

#[test]
fn rich_app_source_finds_matches_in_the_source() {
    let mut h = H::new("**One** two.\n\nTwo **one**.\n");
    toggle(&mut h);
    let _ = h.app.update(Message::ToggleSearch);
    assert!(h.app.search_open);
    let _ = h.app.update(Message::QueryChanged("**one".into()));
    assert_eq!(h.app.matches.len(), 2, "the marks are text here");
    let _ = h.app.update(Message::NextMatch);
    let at = |line, column| Position { line, column };
    let cursor = source_cursor(&h);
    assert_eq!(cursor.position, at(2, 9));
    assert_eq!(cursor.selection, Some(at(2, 4)));
    let _ = h.app.update(Message::ToggleSearch);
    assert!(!h.app.search_open);
    assert_eq!(source_cursor(&h).position, at(2, 9), "the match stays");
}

#[test]
fn rich_app_source_shows_an_outside_change_and_keeps_undo() {
    let mut h = H::new("One.\n");
    toggle(&mut h);
    reload(&mut h, "Theirs.\n");
    let text = |h: &H| h.app.editor.as_ref().unwrap().text();
    assert_eq!(text(&h), "Theirs.\n");
    assert!(!h.app.dirty);
    let _ = h.app.update(Message::EditorUndo);
    assert_eq!(text(&h), "One.\n");
    assert!(h.app.dirty);
    toggle(&mut h);
    assert_eq!(rd(&h.app).doc.markdown(), "One.\n");
}

#[test]
fn rich_app_source_of_a_long_document_is_parsed_aside() {
    let mut h = H::new(&long(3000));
    assert!(h.app.source.len() > crate::prepare::OFF_THREAD_BYTES);
    toggle(&mut h);
    edit(&mut h, Ed::Edit(Edit::Insert('X')));
    let before = h.app.source.clone();
    let _ = h.app.update(Message::SaveFile);
    assert_eq!(h.app.source, before, "a worker parses it");
    // Its write lands first: the text is still the newest save.
    let saved = h.app.rich.last_written.clone().unwrap();
    let _ = h.app.update(Message::FileSaved {
        result: Ok(()),
        saved_source: saved.clone(),
        save: 0,
    });
    assert!(!h.app.dirty);
    // Left before the parse came back: nothing is lost.
    let generation = h.app.source_view.parse;
    toggle(&mut h);
    assert_eq!(h.app.source, saved);
    assert!(!h.app.dirty);
    assert_eq!(rd(&h.app).doc.markdown(), saved);
    // The late parse is dropped.
    let _ = h.app.update(Message::SourceParsed {
        generation,
        result: std::sync::Arc::new(Err("late".into())),
    });
    assert_eq!(h.app.source, saved);
}

#[test]
fn rich_app_source_key_works_in_every_view() {
    let shift = |app: &App| {
        let ev = press(
            Key::Character("e".into()),
            key::Code::KeyE,
            Modifiers::COMMAND | Modifiers::SHIFT,
            None,
        );
        key_message(app.key_context(), ev, false)
    };
    let mut h = H::new("One.\n");
    assert!(matches!(shift(&h.app), Message::ToggleViewMode), "reading");
    let k = row_with(&h.app, "One");
    h.click_row(k, 2.0);
    assert!(h.app.rich_editing());
    assert!(matches!(shift(&h.app), Message::ToggleViewMode), "editing");
    toggle(&mut h);
    assert!(matches!(shift(&h.app), Message::ToggleViewMode), "source");
}

#[test]
fn rich_app_source_shows_which_match_is_the_current_one() {
    use iced::advanced::text::Highlighter;
    let pal = App::default().palette;
    let settings = crate::md_highlight::Settings {
        palette: pal,
        query: "a".into(),
        current: Some((1, 1)),
    };
    let mut highlighter = crate::md_highlight::MdHighlighter::new(&settings);
    let mut colors = |line: &str| -> Vec<iced::Color> {
        highlighter
            .highlight_line(line)
            .map(|t| t.1.color)
            .collect()
    };
    let current = iced::Color {
        a: 1.0,
        ..pal.match_current_bg
    };
    assert_eq!(colors("# a"), [pal.muted, pal.fg]);
    assert_eq!(colors("a a"), [pal.muted, pal.fg, current]);
    assert_eq!(colors("b"), [pal.muted]);
}

#[test]
fn rich_app_source_undone_before_its_parse_drops_that_parse() {
    let mut h = H::new(&long(3000));
    let original = h.app.source.clone();
    toggle(&mut h);
    edit(&mut h, Ed::Edit(Edit::Insert('X')));
    let _ = h.app.update(Message::SaveFile);
    let generation = h.app.source_view.parse;
    // Back to the text the last parse is of, saved while the worker runs.
    let _ = h.app.update(Message::EditorUndo);
    let _ = h.app.update(Message::SaveFile);
    let text = format!("X{original}");
    let kind = document_kind(h.app.file.as_deref());
    let prepared = crate::prepare::prepare_document(&text, kind, &h.app.hl_cache, false);
    let _ = h.app.update(Message::SourceParsed {
        generation,
        result: std::sync::Arc::new(Ok((text, prepared))),
    });
    assert!(h.app.source == original, "the superseded text landed");
}

/// Another program writes the file while the user types: the next letter
/// goes where the caret was.
#[test]
fn rich_app_source_keeps_the_caret_when_the_file_changes_outside() {
    let text = |h: &H| h.app.editor.as_ref().unwrap().text();
    let mut h = H::new("One.\n\nTwo.\n\nThree.\n");
    toggle(&mut h);
    reload(&mut h, "One.\n\nTwo.\n\nThree 3.\n");
    edit(&mut h, Ed::Edit(Edit::Insert('X')));
    assert_eq!(text(&h), "XOne.\n\nTwo.\n\nThree 3.\n");

    // Changes above and below the caret, in a long note: the same letter,
    // at the same height.
    let before = long(80);
    let mut h = H::new(&before);
    let _ = h.pixels();
    put_caret(&mut h, "number 40 ", 12);
    toggle(&mut h);
    let y = source_y(&h);
    let after = before
        .replace("number 3 ", "number three, and more of it ")
        .replace("number 9 with", "number 9\n\nA new one\n\nwith")
        .replace("number 60 ", "number sixty ");
    reload(&mut h, &after);
    let _ = h.pixels();
    let at = after.find("Paragraph number 40").unwrap() + 13;
    assert_eq!(source_caret(&h), at);
    assert!((source_y(&h) - y).abs() < LINE, "{} / {y}", source_y(&h));
}

/// The reader only looks at the source while another program writes the file:
/// the document is back at the same text and without a caret, so the keys
/// still scroll and step instead of typing.
#[test]
fn rich_app_source_puts_no_caret_when_only_the_file_changed() {
    let before = long(80);
    let mut h = H::new(&before);
    let _ = h.pixels();
    let key = row_with(&h.app, "number 30 ");
    let y = |h: &H| {
        let (view, row) = (&rd(&h.app).view, crate::edit::ChangePart::Row);
        view.change_top(key, &row).expect("the row") - view.scroll()
    };
    let _ = h.app.update(Message::Rich(Action::Scroll(900.0)));
    let _ = h.pixels();
    let top = y(&h);
    assert!((0.0..200.0).contains(&top), "{top}");
    toggle(&mut h);
    let once = before.replace("number 3 with", "number 3\n\nA new one\n\nwith");
    reload(&mut h, &once);
    let _ = h.pixels();
    reload(&mut h, &once.replace("number 9 ", "number nine "));
    toggle(&mut h);
    assert_eq!(rd(&h.app).view.caret(), None);
    assert!((y(&h) - top).abs() < 1.0, "{} / {top}", y(&h));

    // Taking their change back is an edit: the caret comes along.
    toggle(&mut h);
    reload(&mut h, &before);
    let _ = h.app.update(Message::EditorUndo);
    toggle(&mut h);
    assert!(rd(&h.app).view.caret().is_some());
}
