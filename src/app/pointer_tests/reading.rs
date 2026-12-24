//! Reading without losing your place (MDV-058): remembered positions,
//! reopened tabs, recent files first, and the reader's keys.

use super::history::{offset, run, scroll_down, send, settle};
use super::*;
use iced::keyboard::{self, key::Named, key::Physical, Modifiers};

/// Wheel steps that leave the first screen well behind.
const WHEEL_STEPS: usize = 12;

/// A folder of four chapters with six sections each. Every chapter links to
/// the notes, and is long enough to scroll.
fn fixture(tag: &str) -> (App, PointerUi, PathBuf) {
    let dir = std::env::temp_dir().join(format!("rmdv-reading-ui-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("fixture dir");
    for chapter in 1..=4 {
        let mut text = format!("# Chapter {chapter}\n\nIntro.\n\n");
        for section in 1..=6 {
            text.push_str(&format!("## Part {chapter}.{section}\n\n"));
            // Each chapter has its own height, so the reader reports it.
            for i in 0..10 + chapter {
                text.push_str(&format!("Paragraph {i} fills a line of the reader.\n\n"));
            }
            text.push_str(&format!("See [note {section}](notes.md#plans).\n\n"));
        }
        std::fs::write(dir.join(format!("ch{chapter}.md")), text).expect("chapter");
    }
    std::fs::write(dir.join("notes.md"), "# Notes\n\n## Plans\n\nShip.\n").expect("notes");
    let dir = canonicalize_existing_path(dir);
    let mut app = App::default();
    app.set_workspace(dir.clone(), true);
    (app, PointerUi::new(), dir)
}

fn press(key: keyboard::Key, modifiers: Modifiers) -> iced::Event {
    iced::Event::Keyboard(keyboard::Event::KeyPressed {
        key: key.clone(),
        modified_key: key,
        physical_key: Physical::Unidentified(keyboard::key::NativeCode::Unidentified),
        location: keyboard::Location::Standard,
        modifiers,
        text: None,
        repeat: false,
    })
}

/// Press a character key; the message it maps to runs and the reader
/// settles.
fn key(app: &mut App, ui: &mut PointerUi, c: &str, modifiers: Modifiers) {
    let event = press(keyboard::Key::Character(c.into()), modifiers);
    let message = key_message(app.key_context(), event, false);
    send(app, ui, message);
    settle(app, ui);
}

fn named(app: &mut App, ui: &mut PointerUi, name: Named, modifiers: Modifiers) {
    let event = press(keyboard::Key::Named(name), modifiers);
    let message = key_message(app.key_context(), event, false);
    send(app, ui, message);
    settle(app, ui);
}

fn open(app: &mut App, ui: &mut PointerUi, path: &Path) {
    send(app, ui, Message::Open(path.to_path_buf()));
    settle(app, ui);
    assert_eq!(app.file.as_deref(), Some(path));
}

fn finder_names(app: &App) -> Vec<String> {
    app.filtered_files()
        .into_iter()
        .map(|(_, rel, _)| rel)
        .collect()
}

fn top_heading(app: &App) -> String {
    app.outline_sections[app.outline_cursor].title.clone()
}

// --- Positions -----------------------------------------------------------------

#[test]
fn a_file_opens_where_it_was_left_even_after_its_tab_is_gone() {
    let (mut app, mut ui, dir) = fixture("resume");
    let one = dir.join("ch1.md");
    open(&mut app, &mut ui, &one);
    scroll_down(&mut app, &mut ui, WHEEL_STEPS);
    let left_at = offset(&app);
    assert!(left_at > 500.0);
    // An ordinary open replaces the tab, and its saved position with it.
    open(&mut app, &mut ui, &dir.join("ch2.md"));
    assert_eq!(app.tabs.len(), 1);
    assert!(offset(&app) < 1.0, "a file never read opens at its top");
    open(&mut app, &mut ui, &one);
    assert!(
        (offset(&app) - left_at).abs() < 40.0,
        "back at {left_at}: {}",
        offset(&app)
    );
    // The next launch reads the same log.
    let store = app.reading_log_store.clone().expect("store");
    assert!(crate::reading_log::ReadingLog::load(&store)
        .resume(&one)
        .is_some());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_link_to_a_heading_beats_the_remembered_position() {
    let (mut app, mut ui, dir) = fixture("nav");
    let one = dir.join("ch1.md");
    open(&mut app, &mut ui, &one);
    scroll_down(&mut app, &mut ui, WHEEL_STEPS);
    open(&mut app, &mut ui, &dir.join("notes.md"));
    send(
        &mut app,
        &mut ui,
        Message::OpenLink("ch1.md#part-15".into()),
    );
    settle(&mut app, &mut ui);
    assert_eq!(app.file.as_deref(), Some(one.as_path()));
    let line = app.outline_sections[5].line;
    let drawn_at = super::goto::block_bounds(&app, &mut ui, line)
        .expect("the heading")
        .y;
    assert!(
        (0.0..200.0).contains(&drawn_at),
        "at the top of the reader: {drawn_at}"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn an_outline_jump_beats_a_restore_that_waits_in_the_mind_map() {
    let (mut app, mut ui, dir) = fixture("mindmap");
    let one = dir.join("ch1.md");
    open(&mut app, &mut ui, &one);
    scroll_down(&mut app, &mut ui, WHEEL_STEPS);
    open(&mut app, &mut ui, &dir.join("ch2.md"));
    send(&mut app, &mut ui, Message::ToggleMindmap);
    open(&mut app, &mut ui, &one);
    assert_eq!(app.view_mode, ViewMode::Mindmap);
    let last = app.outline_sections[5].line;
    send(
        &mut app,
        &mut ui,
        Message::OutlineRowClicked {
            index: 5,
            line: last,
        },
    );
    settle(&mut app, &mut ui);
    assert_eq!(top_heading(&app), "Part 1.5");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn files_of_the_same_height_keep_their_places_too() {
    // The reader's scrollable reports nothing when the next file lays out
    // exactly as the last one did.
    let (mut app, mut ui, dir) = fixture("same-height");
    let text = std::fs::read_to_string(dir.join("ch1.md")).expect("chapter");
    std::fs::write(dir.join("twin.md"), text).expect("twin");
    let one = dir.join("ch1.md");
    let twin = dir.join("twin.md");
    send(&mut app, &mut ui, Message::OpenInNewTab(one.clone()));
    settle(&mut app, &mut ui);
    scroll_down(&mut app, &mut ui, WHEEL_STEPS);
    let left_at = offset(&app);
    send(&mut app, &mut ui, Message::OpenInNewTab(twin));
    settle(&mut app, &mut ui);
    assert!(offset(&app) < 1.0);
    send(&mut app, &mut ui, Message::TabActivate(0));
    settle(&mut app, &mut ui);
    assert_eq!(app.file.as_ref(), Some(&one));
    assert!(
        (offset(&app) - left_at).abs() < 40.0,
        "{} vs {left_at}",
        offset(&app)
    );
    let _ = std::fs::remove_dir_all(&dir);
}

// --- Closed tabs ---------------------------------------------------------------

#[test]
fn cmd_shift_t_reopens_closed_tabs_in_place() {
    use iced::keyboard::key::Code;
    let (mut app, mut ui, dir) = fixture("reopen");
    let files: Vec<PathBuf> = (1..=3).map(|i| dir.join(format!("ch{i}.md"))).collect();
    for file in &files {
        send(&mut app, &mut ui, Message::OpenInNewTab(file.clone()));
        settle(&mut app, &mut ui);
    }
    send(&mut app, &mut ui, Message::TabActivate(1));
    settle(&mut app, &mut ui);
    scroll_down(&mut app, &mut ui, WHEEL_STEPS);
    let left_at = offset(&app);
    send(&mut app, &mut ui, Message::TabCloseActive);
    settle(&mut app, &mut ui);
    send(&mut app, &mut ui, Message::TabClose(0));
    assert_eq!(app.tabs.len(), 1);

    let reopen = tab_physical_message(
        Physical::Code(Code::KeyT),
        Modifiers::COMMAND | Modifiers::SHIFT,
        true,
        true,
    )
    .expect("⌘⇧T is bound");
    assert!(matches!(reopen, Message::TabReopenClosed));
    send(&mut app, &mut ui, reopen.clone());
    settle(&mut app, &mut ui);
    assert_eq!(app.file.as_ref(), Some(&files[0]), "the last closed first");
    send(&mut app, &mut ui, reopen.clone());
    settle(&mut app, &mut ui);
    assert_eq!(app.file.as_ref(), Some(&files[1]));
    let order: Vec<_> = app.tabs.tabs.iter().map(|tab| tab.path.clone()).collect();
    assert_eq!(order, files, "each at its old place");
    assert!(
        (offset(&app) - left_at).abs() < 40.0,
        "and scrolled where it was: {} vs {left_at}",
        offset(&app)
    );
    send(&mut app, &mut ui, reopen);
    assert_eq!(app.tabs.len(), 3, "nothing left to reopen");
    assert!(app
        .toast
        .as_ref()
        .is_some_and(|toast| toast.text.contains("No closed tab")));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn reopening_passes_over_files_that_are_gone() {
    let (mut app, mut ui, dir) = fixture("reopen-gone");
    for i in 1..=3 {
        send(
            &mut app,
            &mut ui,
            Message::OpenInNewTab(dir.join(format!("ch{i}.md"))),
        );
    }
    send(&mut app, &mut ui, Message::TabClose(0));
    send(&mut app, &mut ui, Message::TabClose(0));
    std::fs::remove_file(dir.join("ch2.md")).expect("remove");
    send(&mut app, &mut ui, Message::TabReopenClosed);
    assert_eq!(app.file.as_ref(), Some(&dir.join("ch1.md")));
    let _ = std::fs::remove_dir_all(&dir);
}

// --- File finder ---------------------------------------------------------------

#[test]
fn the_finder_lists_the_files_read_last_first() {
    let (mut app, mut ui, dir) = fixture("recent");
    for name in ["ch3.md", "ch1.md", "ch4.md"] {
        open(&mut app, &mut ui, &dir.join(name));
    }
    send(&mut app, &mut ui, Message::OpenFileFinder);
    assert_eq!(
        finder_names(&app),
        ["ch1.md", "ch3.md", "ch2.md", "ch4.md", "notes.md"],
        "newest first, the open file with the rest"
    );
    // ⌘P Enter goes back to the previous file.
    send(&mut app, &mut ui, Message::OverlayConfirm);
    settle(&mut app, &mut ui);
    assert_eq!(app.file.as_ref(), Some(&dir.join("ch1.md")));

    // A query still ranks by match; recency settles the tie.
    send(&mut app, &mut ui, Message::OpenFileFinder);
    send(&mut app, &mut ui, Message::OverlayQueryChanged("ch".into()));
    assert_eq!(finder_names(&app)[..2], ["ch4.md", "ch3.md"]);
    send(
        &mut app,
        &mut ui,
        Message::OverlayQueryChanged("ch2".into()),
    );
    assert_eq!(finder_names(&app), ["ch2.md"]);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_finder_says_how_far_a_file_was_read() {
    let (mut app, mut ui, dir) = fixture("progress");
    open(&mut app, &mut ui, &dir.join("ch1.md"));
    scroll_down(&mut app, &mut ui, WHEEL_STEPS);
    open(&mut app, &mut ui, &dir.join("ch2.md"));
    send(&mut app, &mut ui, Message::OpenFileFinder);
    let percent = (app.reading_log.resume(&dir.join("ch1.md")).unwrap() * 100.0).round();
    assert!(ui
        .overlay_text_bounds(&app, &format!("{percent}% read"))
        .is_some());
    let _ = std::fs::remove_dir_all(&dir);
}

// --- Who has the keys ------------------------------------------------------------

#[test]
fn space_and_arrows_scroll_the_file_just_opened_beside_an_open_sidebar() {
    let (mut app, mut ui, dir) = fixture("keys");
    assert!(app.sidebar_open);
    for tab in [SidebarTab::Files, SidebarTab::Outline] {
        send(&mut app, &mut ui, Message::SetSidebarTab(tab));
        for (name, file) in [(Named::Space, "ch1.md"), (Named::ArrowDown, "ch2.md")] {
            open(&mut app, &mut ui, &dir.join(file));
            let before = offset(&app);
            named(&mut app, &mut ui, name, Modifiers::empty());
            assert!(
                offset(&app) > before + 20.0,
                "{name:?} scrolls {file} beside {tab:?}"
            );
        }
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_click_in_the_tree_keeps_the_arrows_there_but_space_pages_the_open_file() {
    let (mut app, mut ui, dir) = fixture("tree-keys");
    let click = |file: &str| Message::TreeRowClicked {
        path: dir.join(file),
        is_dir: false,
    };
    send(&mut app, &mut ui, click("ch1.md"));
    settle(&mut app, &mut ui);
    assert_eq!(app.file.as_ref(), Some(&dir.join("ch1.md")));
    assert!(app.tree_keys_active(), "↓ goes to the next row");
    named(&mut app, &mut ui, Named::Space, Modifiers::empty());
    assert!(offset(&app) > 100.0, "Space reads the file on screen");
    named(&mut app, &mut ui, Named::Space, Modifiers::SHIFT);
    assert!(offset(&app) < 1.0, "⇧Space goes back up");

    // On another row, Space opens it, as before.
    named(&mut app, &mut ui, Named::ArrowDown, Modifiers::empty());
    named(&mut app, &mut ui, Named::Space, Modifiers::empty());
    assert_eq!(app.file.as_ref(), Some(&dir.join("ch2.md")));
    assert!(!app.tree_keys_active(), "opened to read");
    // ← hands the keys back to the tree.
    named(&mut app, &mut ui, Named::ArrowLeft, Modifiers::empty());
    assert!(app.tree_keys_active());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_press_in_the_page_gives_the_reader_the_keys() {
    let (mut app, mut ui, dir) = fixture("press");
    open(&mut app, &mut ui, &dir.join("ch1.md"));
    send(&mut app, &mut ui, Message::SetSidebarTab(SidebarTab::Files));
    assert!(app.tree_keys_active());
    let messages = ui.click(&app, Point::new(60.0, 760.0));
    assert!(
        !has(&messages, |m| matches!(m, Message::ReaderPressed)),
        "a press in the sidebar is not one in the page"
    );
    let messages = ui.click(&app, Point::new(800.0, 420.0));
    for message in messages {
        send(&mut app, &mut ui, message);
    }
    assert!(!app.tree_keys_active());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn shift_g_goes_to_the_end() {
    // iced reports ⇧G as the key "g" with Shift held.
    let (mut app, mut ui, dir) = fixture("shift-g");
    open(&mut app, &mut ui, &dir.join("ch1.md"));
    key(&mut app, &mut ui, "g", Modifiers::SHIFT);
    assert!(offset(&app) > 1000.0, "at the end: {}", offset(&app));
    key(&mut app, &mut ui, "g", Modifiers::empty());
    assert!(offset(&app) < 1.0);
    let _ = std::fs::remove_dir_all(&dir);
}

// --- Headings, files, links ---------------------------------------------------------

#[test]
fn brackets_step_through_the_headings() {
    let (mut app, mut ui, dir) = fixture("headings");
    open(&mut app, &mut ui, &dir.join("ch1.md"));
    let none = Modifiers::empty();
    for expected in ["Part 1.1", "Part 1.2", "Part 1.3"] {
        key(&mut app, &mut ui, "]", none);
        assert_eq!(top_heading(&app), expected);
    }
    // From inside a section, [ goes to its own heading first.
    scroll_down(&mut app, &mut ui, 2);
    key(&mut app, &mut ui, "[", none);
    assert_eq!(top_heading(&app), "Part 1.3");
    key(&mut app, &mut ui, "[", none);
    assert_eq!(top_heading(&app), "Part 1.2");
    // The last headings cannot reach the top; ] still visits each.
    for _ in 0..10 {
        key(&mut app, &mut ui, "]", none);
    }
    assert_eq!(top_heading(&app), "Part 1.6");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn braces_step_through_the_files_of_the_folder() {
    let (mut app, mut ui, dir) = fixture("files");
    open(&mut app, &mut ui, &dir.join("ch1.md"));
    key(&mut app, &mut ui, "]", Modifiers::SHIFT);
    assert_eq!(app.file.as_ref(), Some(&dir.join("ch2.md")));
    assert_eq!(app.tabs.len(), 1, "in the same tab");
    key(&mut app, &mut ui, "[", Modifiers::SHIFT);
    assert_eq!(app.file.as_ref(), Some(&dir.join("ch1.md")));
    key(&mut app, &mut ui, "[", Modifiers::SHIFT);
    assert_eq!(app.file.as_ref(), Some(&dir.join("ch1.md")));
    assert!(app
        .toast
        .as_ref()
        .is_some_and(|toast| toast.text.contains("first file")));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn go_to_heading_opens_at_the_section_being_read_and_back_returns() {
    let (mut app, mut ui, dir) = fixture("goto-heading");
    open(&mut app, &mut ui, &dir.join("ch1.md"));
    for _ in 0..3 {
        key(&mut app, &mut ui, "]", Modifiers::empty());
    }
    let left_at = offset(&app);
    key(
        &mut app,
        &mut ui,
        "o",
        Modifiers::COMMAND | Modifiers::SHIFT,
    );
    assert_eq!(app.overlay, Overlay::Headings);
    assert_eq!(app.filtered_jumps()[app.overlay_selected].label, "Part 1.3");
    assert!(ui.overlay_text_bounds(&app, "Part 1.3").is_some());

    send(
        &mut app,
        &mut ui,
        Message::OverlayQueryChanged("1.5".into()),
    );
    send(&mut app, &mut ui, Message::OverlayConfirm);
    settle(&mut app, &mut ui);
    assert_eq!(app.overlay, Overlay::None);
    assert_eq!(top_heading(&app), "Part 1.5");
    send(&mut app, &mut ui, Message::HistoryGo(HistoryDir::Back));
    settle(&mut app, &mut ui);
    // The heading comes back at the top, without the gap over it.
    assert!(
        (offset(&app) - left_at).abs() < 40.0,
        "Back returns to {left_at}: {}",
        offset(&app)
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn follow_link_starts_at_the_first_link_on_screen_and_opens_it() {
    let (mut app, mut ui, dir) = fixture("links");
    open(&mut app, &mut ui, &dir.join("ch1.md"));
    for _ in 0..3 {
        key(&mut app, &mut ui, "]", Modifiers::empty());
    }
    key(&mut app, &mut ui, "f", Modifiers::empty());
    assert_eq!(app.overlay, Overlay::Links);
    assert_eq!(app.filtered_jumps().len(), 6);
    let row = app.filtered_jumps()[app.overlay_selected].clone();
    assert_eq!(
        (row.label.as_str(), row.detail.as_str()),
        ("note 3", "notes.md#plans")
    );
    let task = app.update(Message::OverlayConfirm);
    run(&mut app, &mut ui, task);
    assert_eq!(app.file.as_ref(), Some(&dir.join("notes.md")));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_long_heading_list_builds_only_the_rows_near_the_selected_one() {
    let (mut app, mut ui, dir) = fixture("many");
    let mut text = String::new();
    for i in 0..3000 {
        text.push_str(&format!("## Heading {i}\n\nText.\n\n"));
    }
    std::fs::write(dir.join("many.md"), text).expect("many.md");
    open(&mut app, &mut ui, &dir.join("many.md"));
    app.outline_hold = Some(1500);
    send(&mut app, &mut ui, Message::OpenHeadingList);
    settle(&mut app, &mut ui);
    assert_eq!(app.overlay_selected, 1500);
    assert!(ui.overlay_text_bounds(&app, "Heading 1500").is_some());
    assert!(ui.overlay_text_bounds(&app, "Heading 0").is_none());

    // Typing selects the best match, so the list goes back to its top. So
    // does clearing the query.
    for message in [
        Message::OverlayQueryChanged("heading".into()),
        Message::OverlayQueryClear,
    ] {
        send(&mut app, &mut ui, message);
        settle(&mut app, &mut ui);
        assert_eq!(app.overlay_selected, 0);
        let shown = ui.overlay_text_bounds(&app, &app.filtered_jumps()[0].label.clone());
        assert!(shown.is_some(), "the selected row is on screen");
        send(&mut app, &mut ui, Message::OverlayMove(1500));
        settle(&mut app, &mut ui);
    }
    let _ = std::fs::remove_dir_all(&dir);
}
