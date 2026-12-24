//! Tabs in the left panel (#90): one tab list for every workspace, a new tab
//! for each file opened, ⌘1–9 to show a tab, the panel sliding out at the left
//! edge, and the tabs with their reading positions restored at launch.

use super::group3::{tips, tree_fixture};
use super::history::{offset, run, scroll_down, send, settle};
use super::*;
use iced::keyboard::{self, key::Code, key::Physical, Modifiers};

/// In the left-edge band, below the toolbar row.
const EDGE: Point = Point::new(2.0, 400.0);
/// Over the reader, right of any sidebar width.
const READER: Point = Point::new(900.0, 400.0);

fn key_press(c: &str, code: Code, modifiers: Modifiers) -> iced::Event {
    let key = keyboard::Key::Character(c.into());
    iced::Event::Keyboard(keyboard::Event::KeyPressed {
        key: key.clone(),
        modified_key: key,
        physical_key: Physical::Code(code),
        location: keyboard::Location::Standard,
        modifiers,
        text: None,
        repeat: false,
    })
}

/// A left button press (`true`) or release.
fn left(down: bool) -> iced::Event {
    let button = iced::mouse::Button::Left;
    iced::Event::Mouse(if down {
        iced::mouse::Event::ButtonPressed(button)
    } else {
        iced::mouse::Event::ButtonReleased(button)
    })
}

/// One pointer event as the runtime delivers it: to the widgets, and to
/// the tab-press subscription while a tab row is pressed. Returns the
/// widgets' messages, after running them.
fn pointer(app: &mut App, ui: &mut PointerUi, at: Point, event: iced::Event) -> Vec<Message> {
    let listening = app.tab_press.is_some();
    let (messages, _) = ui.send(app, at, vec![event.clone()]);
    for message in messages.clone() {
        send(app, ui, message);
    }
    if listening {
        if let Some(message) = super::super::keys::tab_press_message(&event) {
            send(app, ui, message);
        }
    }
    messages
}

fn pointer_to(app: &mut App, ui: &mut PointerUi, at: Point) -> Vec<Message> {
    let moved = iced::Event::Mouse(iced::mouse::Event::CursorMoved { position: at });
    pointer(app, ui, at, moved)
}

fn tab_paths(app: &App) -> Vec<PathBuf> {
    app.tabs.tabs.iter().map(|tab| tab.path.clone()).collect()
}

fn load(app: &mut App, path: &Path) {
    let source = std::fs::read_to_string(path).expect("fixture file");
    let _ = app.update(Message::FileLoaded(Ok((path.to_path_buf(), source))));
}

/// The centre of tab row `index` in the panel.
fn tab_row_center(ui: &mut PointerUi, app: &App, index: usize) -> Point {
    let list = ui.id_bounds(app, TAB_LIST_ID).expect("the tab list");
    Point::new(
        list.x + list.width / 2.0,
        list.y + TAB_ROW_H * (index as f32 + 0.5),
    )
}

/// A workspace whose files are long enough to scroll.
fn long_fixture(tag: &str) -> (App, PathBuf) {
    let dir = std::env::temp_dir().join(format!("rmdv-tabs-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("fixture dir");
    let mut long = String::from("# Long\n\n");
    for i in 0..200 {
        long.push_str(&format!(
            "Paragraph {i} with enough words to fill a reader line here.\n\n"
        ));
    }
    std::fs::write(dir.join("a.md"), &long).expect("a.md");
    // A different height from a.md, so the reader reports each switch.
    std::fs::write(dir.join("b.md"), format!("{long}{long}")).expect("b.md");
    std::fs::write(dir.join("c.md"), "# C\n\nshort\n").expect("c.md");
    let dir = canonicalize_existing_path(dir);
    let mut app = App::default();
    app.set_workspace(dir.clone(), false);
    (app, dir)
}

// --- Plan B: tabs replace Quick Slots; ⌘1–9 shows tab N --------------------

#[test]
fn cmd_3_shows_the_third_tab() {
    let (mut app, dir) = tree_fixture("tabs-cmd3");
    let mut ui = PointerUi::new();
    let alpha = dir.join("alpha.md");
    let beta = dir.join("beta.md");
    let gamma = dir.join("sub").join("gamma.md");
    send(&mut app, &mut ui, Message::Open(alpha.clone()));
    send(&mut app, &mut ui, Message::OpenInNewTab(beta.clone()));
    send(&mut app, &mut ui, Message::OpenInNewTab(gamma.clone()));
    assert_eq!(tab_paths(&app), [alpha.clone(), beta, gamma.clone()]);
    send(&mut app, &mut ui, Message::TabActivate(0));
    assert_eq!(app.file.as_deref(), Some(alpha.as_path()));

    let event = key_press("3", Code::Digit3, Modifiers::COMMAND);
    let message = key_message(app.key_context(), event, false);
    assert!(
        matches!(message, Message::TabActivate(2)),
        "⌘3 is tab 3: {message:?}"
    );
    send(&mut app, &mut ui, message);
    assert_eq!(app.tabs.active, 2);
    assert_eq!(app.file.as_deref(), Some(gamma.as_path()), "tab 3 shows");

    // A number with no tab does nothing.
    let event = key_press("7", Code::Digit7, Modifiers::COMMAND);
    let message = key_message(app.key_context(), event, false);
    send(&mut app, &mut ui, message);
    assert_eq!(app.tabs.active, 2);
    assert_eq!(app.file.as_deref(), Some(gamma.as_path()));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_tab_list_names_each_file_and_its_tip_is_the_full_path() {
    let (mut app, dir) = tree_fixture("tabs-list");
    let alpha = dir.join("alpha.md");
    let gamma = dir.join("sub").join("gamma.md");
    load(&mut app, &alpha);
    let _ = app.update(Message::OpenInNewTab(gamma.clone()));
    load(&mut app, &gamma);
    let mut ui = PointerUi::new();
    let list = ui.id_bounds(&app, TAB_LIST_ID).expect("the tab list");
    assert!(list.x < app.sidebar_width, "in the left panel: {list:?}");
    for (index, name) in ["alpha.md", "gamma.md"].into_iter().enumerate() {
        let row = ui.text_bounds(&app, name).expect(name);
        let center = tab_row_center(&mut ui, &app, index);
        assert!(
            (row.center_y() - center.y).abs() < TAB_ROW_H / 2.0,
            "{name} is row {index}, stacked down the panel: {row:?}"
        );
    }
    let tips = tips(&mut ui, &app);
    for path in [&alpha, &gamma] {
        let full = path.to_string_lossy().into_owned();
        assert!(tips.contains(&full), "{full} in {tips:?}");
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_click_on_a_tab_row_shows_it() {
    let (mut app, dir) = tree_fixture("tabs-click");
    let mut ui = PointerUi::new();
    let alpha = dir.join("alpha.md");
    let beta = dir.join("beta.md");
    send(&mut app, &mut ui, Message::Open(alpha.clone()));
    send(&mut app, &mut ui, Message::OpenInNewTab(beta.clone()));
    assert_eq!(app.file.as_deref(), Some(beta.as_path()));

    let at = tab_row_center(&mut ui, &app, 0);
    pointer_to(&mut app, &mut ui, at);
    let messages = pointer(&mut app, &mut ui, at, left(true));
    assert!(
        has(&messages, |m| matches!(m, Message::TabPress(0))),
        "{messages:?}"
    );
    pointer(&mut app, &mut ui, at, left(false));
    assert!(app.tab_press.is_none(), "the release ends the press");
    assert_eq!(app.tabs.active, 0);
    assert_eq!(app.file.as_deref(), Some(alpha.as_path()));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_tab_closes_by_its_button_a_middle_click_or_cmd_w() {
    let (mut app, dir) = tree_fixture("tabs-close");
    let mut ui = PointerUi::new();
    let alpha = dir.join("alpha.md");
    let beta = dir.join("beta.md");
    let gamma = dir.join("sub").join("gamma.md");
    send(&mut app, &mut ui, Message::Open(alpha.clone()));
    send(&mut app, &mut ui, Message::OpenInNewTab(beta.clone()));
    send(&mut app, &mut ui, Message::OpenInNewTab(gamma.clone()));
    assert_eq!(app.tabs.len(), 3);

    // Middle click on row 1 (beta.md).
    let at = tab_row_center(&mut ui, &app, 1);
    let _ = ui.move_to(&app, at);
    let (messages, _) = ui.send(
        &app,
        at,
        vec![
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Middle)),
            Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Middle)),
        ],
    );
    assert!(
        has(&messages, |m| matches!(m, Message::TabClose(1))),
        "{messages:?}"
    );
    for message in messages {
        send(&mut app, &mut ui, message);
    }
    assert_eq!(tab_paths(&app), [alpha.clone(), gamma.clone()]);
    assert_eq!(app.file.as_deref(), Some(gamma.as_path()), "active stays");

    // The × at the right end of row 0 (alpha.md).
    let list = ui.id_bounds(&app, TAB_LIST_ID).expect("the tab list");
    let row = tab_row_center(&mut ui, &app, 0);
    let mut closed = None;
    for dx in 6..40 {
        let at = Point::new(list.x + list.width - dx as f32, row.y);
        let _ = ui.move_to(&app, at);
        let messages = ui.click(&app, at);
        if has(&messages, |m| matches!(m, Message::TabClose(0))) {
            closed = Some(messages);
            break;
        }
    }
    let messages = closed.expect("the row's × closes it");
    assert!(
        !has(&messages, |m| matches!(m, Message::TabActivate(_))),
        "the × does not also show the tab: {messages:?}"
    );
    for message in messages {
        send(&mut app, &mut ui, message);
    }
    assert_eq!(tab_paths(&app), std::slice::from_ref(&gamma));

    // ⌘W closes the active tab; with one tab left it closes the window and
    // keeps the tab for the next launch.
    send(&mut app, &mut ui, Message::OpenInNewTab(beta.clone()));
    let event = key_press("w", Code::KeyW, Modifiers::COMMAND);
    let message = key_message(app.key_context(), event, false);
    assert!(matches!(message, Message::TabCloseActive), "{message:?}");
    send(&mut app, &mut ui, message);
    assert_eq!(tab_paths(&app), std::slice::from_ref(&gamma));
    assert_eq!(app.file.as_deref(), Some(gamma.as_path()));
    let _ = app.update(Message::TabCloseActive);
    assert_eq!(tab_paths(&app), [gamma], "the last tab stays saved");
    let _ = std::fs::remove_dir_all(&dir);
}

// --- Decision 1: a tree click opens a new tab, or shows the one it has ------

#[test]
fn a_tree_click_opens_a_new_tab_and_an_open_file_shows_its_tab() {
    let (mut app, dir) = tree_fixture("tabs-tree-click");
    let alpha = dir.join("alpha.md");
    let beta = dir.join("beta.md");
    load(&mut app, &alpha);
    assert_eq!(tab_paths(&app), std::slice::from_ref(&alpha));
    let mut ui = PointerUi::new();

    // A plain click on another file: a new tab, and it is active.
    let row = ui.text_bounds(&app, "beta.md").expect("beta row");
    let messages = ui.click(&app, center(row));
    for message in messages {
        send(&mut app, &mut ui, message);
    }
    assert_eq!(
        tab_paths(&app),
        [alpha.clone(), beta.clone()],
        "a click opens a new tab"
    );
    assert_eq!(app.tabs.active, 1, "the new tab is active");
    assert_eq!(app.file.as_deref(), Some(beta.as_path()));

    // A click on a file that has a tab shows that tab; no second copy.
    // The tree row: the last "alpha.md" drawn (the tab list is above).
    let at = center(ui.overlay_text_bounds(&app, "alpha.md").expect("alpha row"));
    let list = ui.id_bounds(&app, TAB_LIST_ID).expect("the tab list");
    assert!(at.y > list.y + list.height, "a tree row, below the tabs");
    let messages = ui.click(&app, at);
    assert!(
        has(
            &messages,
            |m| matches!(m, Message::TreeRowClicked { path, .. } if *path == alpha)
        ),
        "{messages:?}"
    );
    for message in messages {
        send(&mut app, &mut ui, message);
    }
    assert_eq!(tab_paths(&app), [alpha.clone(), beta.clone()]);
    assert_eq!(app.tabs.active, 0, "alpha's own tab shows");
    assert_eq!(app.file.as_deref(), Some(alpha.as_path()));

    // "Open in Current Tab" still replaces the active tab.
    send(
        &mut app,
        &mut ui,
        Message::Open(dir.join("sub").join("gamma.md")),
    );
    assert_eq!(tab_paths(&app).len(), 2, "the active tab is replaced");
    let _ = std::fs::remove_dir_all(&dir);
}

// --- Decision 2: every workspace shares the one tab list -------------------

#[test]
fn every_workspace_shares_one_tab_list() {
    let (mut app, first) = long_fixture("shared-a");
    let second = std::env::temp_dir().join(format!("rmdv-tabs-shared-b-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&second);
    std::fs::create_dir_all(&second).expect("second workspace");
    std::fs::write(second.join("other.md"), "# Other\n").expect("other.md");
    let second = canonicalize_existing_path(second);
    let mut ui = PointerUi::new();
    let a = first.join("a.md");
    let other = second.join("other.md");

    send(&mut app, &mut ui, Message::Open(a.clone()));
    // Switch workspace; the tab list stays, and the new file joins it.
    send(&mut app, &mut ui, Message::OpenWorkspace(second.clone()));
    assert_eq!(app.workspace.as_deref(), Some(second.as_path()));
    assert_eq!(
        tab_paths(&app),
        std::slice::from_ref(&a),
        "the tabs survive the switch"
    );
    send(&mut app, &mut ui, Message::OpenInNewTab(other.clone()));
    assert_eq!(tab_paths(&app), [a.clone(), other.clone()]);

    // The first tab belongs to the first workspace: showing it opens that
    // workspace and then the file.
    send(&mut app, &mut ui, Message::TabActivate(0));
    assert_eq!(app.workspace.as_deref(), Some(first.as_path()));
    assert_eq!(app.file.as_deref(), Some(a.as_path()));
    assert_eq!(app.tabs.len(), 2, "the same two tabs");
    send(&mut app, &mut ui, Message::TabActivate(1));
    assert_eq!(app.workspace.as_deref(), Some(second.as_path()));
    assert_eq!(app.file.as_deref(), Some(other.as_path()));
    let _ = std::fs::remove_dir_all(&first);
    let _ = std::fs::remove_dir_all(&second);
}

// --- Decision 3: a relaunch restores the tabs and each reading position ----

#[test]
fn a_relaunch_restores_the_tabs_and_each_scroll_position() {
    let (mut app, dir) = long_fixture("relaunch");
    let mut ui = PointerUi::new();
    let (a, b) = (dir.join("a.md"), dir.join("b.md"));
    send(&mut app, &mut ui, Message::Open(a.clone()));
    settle(&mut app, &mut ui);
    scroll_down(&mut app, &mut ui, 12);
    let a_offset = offset(&app);
    assert!(a_offset > 400.0, "a.md scrolled: {a_offset}");
    send(&mut app, &mut ui, Message::OpenInNewTab(b.clone()));
    settle(&mut app, &mut ui);
    scroll_down(&mut app, &mut ui, 6);
    let b_offset = offset(&app);
    assert!(b_offset > 200.0 && (b_offset - a_offset).abs() > 100.0);
    // The debounced write lands.
    let generation = app.tabs_persist_generation;
    send(&mut app, &mut ui, Message::TabsPersist(generation));
    let store = app.prefs_persistence_path.clone().expect("isolated prefs");

    // A new launch reads the same preferences file.
    let mut next = App::default();
    next.prefs = crate::prefs::load_from(&store);
    next.prefs_persistence_path = Some(store.clone());
    let mut ui = PointerUi::new();
    let task = next.restore_tabs_on_launch(None);
    run(&mut next, &mut ui, task);
    settle(&mut next, &mut ui);
    assert_eq!(tab_paths(&next), [a.clone(), b.clone()]);
    assert_eq!(next.tabs.active, 1);
    assert_eq!(next.file.as_deref(), Some(b.as_path()), "the active tab");
    assert_eq!(next.workspace.as_deref(), Some(dir.as_path()));
    let restored = offset(&next);
    assert!(
        (restored - b_offset).abs() < 40.0,
        "b.md where it was: {b_offset} vs {restored}"
    );
    send(&mut next, &mut ui, Message::TabActivate(0));
    settle(&mut next, &mut ui);
    assert_eq!(next.file.as_deref(), Some(a.as_path()));
    let restored = offset(&next);
    assert!(
        (restored - a_offset).abs() < 40.0,
        "a.md where it was: {a_offset} vs {restored}"
    );
    let _ = std::fs::remove_file(&store);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn an_old_quick_slots_preferences_file_launches_without_tabs() {
    let (_, dir) = long_fixture("legacy");
    let store = dir.join("prefs.json");
    // The layout older builds wrote: per-workspace banks, then one global
    // bank.
    let root = dir.to_string_lossy();
    let legacy = serde_json::json!({
        "show_footer": false,
        "quick_slots": {"banks": {root.as_ref(): {"slots": [{"relative_path": "a.md"}], "active": 0}}},
        "global_quick_slots": {"slots": [{"root": root.as_ref(), "relative_path": "b.md",
            "context": {"mode": "rendered", "body_position": 0.5}}], "active": 0}
    });
    std::fs::write(&store, legacy.to_string()).expect("legacy prefs");

    let mut app = App::default();
    app.prefs = crate::prefs::load_from(&store);
    app.prefs_persistence_path = Some(store.clone());
    let mut ui = PointerUi::new();
    let task = app.restore_tabs_on_launch(None);
    run(&mut app, &mut ui, task);
    settle(&mut app, &mut ui);
    assert!(!app.prefs.show_footer, "the other preferences load");
    assert!(app.tabs.is_empty(), "slots do not become tabs");
    assert!(app.file.is_none());
    // The app keeps working: a file opens in a first tab.
    send(&mut app, &mut ui, Message::Open(dir.join("c.md")));
    assert_eq!(tab_paths(&app), [dir.join("c.md")]);
    let _ = std::fs::remove_dir_all(&dir);
}

// --- Decision 4: the left edge slides the panel out over the page ---------

#[test]
fn the_left_edge_slides_the_panel_out_over_the_page_with_its_tabs() {
    let (mut app, dir) = long_fixture("peek");
    let mut ui = PointerUi::new();
    send(&mut app, &mut ui, Message::Open(dir.join("a.md")));
    send(&mut app, &mut ui, Message::OpenInNewTab(dir.join("b.md")));
    settle(&mut app, &mut ui);
    if !app.sidebar_open {
        send(&mut app, &mut ui, Message::ToggleSidebar);
    }
    assert!(app.sidebar_open);
    // ⌘\ hides the panel.
    let event = key_press("\\", Code::Backslash, Modifiers::COMMAND);
    let message = key_message(app.key_context(), event, false);
    assert!(
        matches!(message, Message::ToggleSidebar),
        "⌘\\: {message:?}"
    );
    send(&mut app, &mut ui, message);
    assert!(!app.sidebar_open, "⌘\\ hides the panel");
    let _ = ui.move_to(&app, READER);
    assert!(
        ui.id_bounds(&app, TAB_LIST_ID).is_none(),
        "no tabs while hidden"
    );

    let (messages, _) = ui.move_to(&app, EDGE);
    assert!(
        has(&messages, |m| matches!(m, Message::SidebarPeek(true))),
        "{messages:?}"
    );
    apply(&mut app, messages);
    assert!(app.sidebar_peek && !app.sidebar_open, "peeking, not open");
    let list = ui.id_bounds(&app, TAB_LIST_ID).expect("the tabs slide out");
    assert!(list.x < app.sidebar_width, "{list:?}");

    // Leaving the panel slides it back.
    let (messages, _) = ui.move_to(&app, Point::new(60.0, 400.0));
    apply(&mut app, messages);
    let (messages, _) = ui.move_to(&app, READER);
    assert!(
        has(&messages, |m| matches!(m, Message::SidebarPeek(false))),
        "{messages:?}"
    );
    apply(&mut app, messages);
    assert!(!app.sidebar_peek);

    // ⌘\ shows it again.
    let event = key_press("\\", Code::Backslash, Modifiers::COMMAND);
    let message = key_message(app.key_context(), event, false);
    send(&mut app, &mut ui, message);
    assert!(app.sidebar_open);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_peek_slides_in_from_off_the_window_and_eases_out() {
    let width = 240.0;
    assert_eq!(peek_slide_offset(std::time::Duration::ZERO, width), width);
    let half = peek_slide_offset(PEEK_SLIDE / 2, width);
    assert!(half > 0.0 && half < width / 2.0, "eases out: {half}");
    assert_eq!(peek_slide_offset(PEEK_SLIDE, width), 0.0);
    assert_eq!(peek_slide_offset(PEEK_SLIDE * 3, width), 0.0, "and stays");
}

// --- Review fixes: navigation never overwrites another tab -----------------

#[test]
fn back_after_a_tab_switch_shows_the_other_tab_and_keeps_both() {
    let (mut app, dir) = long_fixture("back-switch");
    let mut ui = PointerUi::new();
    let (a, c) = (dir.join("a.md"), dir.join("c.md"));
    send(&mut app, &mut ui, Message::Open(a.clone()));
    send(&mut app, &mut ui, Message::OpenInNewTab(c.clone()));
    send(&mut app, &mut ui, Message::TabActivate(0));
    send(&mut app, &mut ui, Message::TabActivate(1));
    assert_eq!(app.file.as_deref(), Some(c.as_path()));

    send(&mut app, &mut ui, Message::HistoryGo(HistoryDir::Back));
    assert_eq!(app.file.as_deref(), Some(a.as_path()), "Back shows a.md");
    assert_eq!(tab_paths(&app), [a.clone(), c.clone()], "both tabs stay");
    assert_eq!(app.tabs.active, 0, "a.md's own tab is active");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_reload_of_the_open_file_leaves_the_tabs_as_they_are() {
    let (mut app, dir) = tree_fixture("tabs-reload");
    let alpha = dir.join("alpha.md");
    let beta = dir.join("beta.md");
    load(&mut app, &alpha);
    let _ = app.update(Message::OpenInNewTab(beta.clone()));
    load(&mut app, &beta);
    // The active tab and the open file disagree (a switch that failed).
    app.tabs.active = 0;
    load(&mut app, &beta);
    assert_eq!(
        tab_paths(&app),
        [alpha.clone(), beta.clone()],
        "the reload does not copy beta.md over alpha.md's tab"
    );

    // With the last tab closed, a reload does not bring it back.
    let _ = app.update(Message::TabClose(1));
    let _ = app.update(Message::TabClose(0));
    assert!(app.tabs.is_empty());
    load(&mut app, &beta);
    assert!(app.tabs.is_empty(), "a closed tab stays closed");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_failed_tab_load_returns_to_the_tab_on_screen() {
    let (mut app, dir) = tree_fixture("tabs-failed");
    let mut ui = PointerUi::new();
    let alpha = dir.join("alpha.md");
    let beta = dir.join("beta.md");
    send(&mut app, &mut ui, Message::Open(alpha.clone()));
    send(&mut app, &mut ui, Message::OpenInNewTab(beta.clone()));
    send(&mut app, &mut ui, Message::TabActivate(0));
    // Tab 2's read fails after the switch began.
    let task = app.update(Message::TabActivate(1));
    drop(task);
    let generation = app.tab_activation_generation;
    let _ = app.update(Message::TabFileLoaded {
        generation,
        index: 1,
        result: Err("unreadable".into()),
    });
    assert_eq!(app.file.as_deref(), Some(alpha.as_path()));
    assert_eq!(app.tabs.active, 0, "the tab on screen is active again");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_relaunch_with_the_last_file_gone_shows_the_nearest_tab() {
    let (mut app, dir) = long_fixture("relaunch-gone");
    let mut ui = PointerUi::new();
    let (a, c) = (dir.join("a.md"), dir.join("c.md"));
    send(&mut app, &mut ui, Message::Open(a.clone()));
    send(&mut app, &mut ui, Message::OpenInNewTab(c.clone()));
    let store = app.prefs_persistence_path.clone().expect("isolated prefs");
    std::fs::remove_file(&c).expect("delete c.md");

    let mut next = App::default();
    next.prefs = crate::prefs::load_from(&store);
    next.prefs_persistence_path = Some(store.clone());
    let task = next.restore_tabs_on_launch(None);
    run(&mut next, &mut ui, task);
    assert_eq!(next.file.as_deref(), Some(a.as_path()), "a.md shows");
    assert_eq!(next.workspace.as_deref(), Some(dir.as_path()));
    assert_eq!(next.tabs.len(), 2, "the missing file keeps its tab");
    assert!(next.sidebar_open, "the restored tabs are in view");
    let _ = std::fs::remove_file(&store);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn closing_a_tab_above_a_loading_tab_keeps_its_switch() {
    let (mut app, dir) = tree_fixture("tabs-close-above");
    let mut ui = PointerUi::new();
    let alpha = dir.join("alpha.md");
    let beta = dir.join("beta.md");
    let gamma = dir.join("sub").join("gamma.md");
    send(&mut app, &mut ui, Message::Open(alpha.clone()));
    send(&mut app, &mut ui, Message::OpenInNewTab(beta.clone()));
    send(&mut app, &mut ui, Message::OpenInNewTab(gamma.clone()));
    send(&mut app, &mut ui, Message::TabActivate(0));
    // Switch to gamma.md; while it loads, close beta.md above it.
    drop(app.update(Message::TabActivate(2)));
    let generation = app.tab_activation_generation;
    let _ = app.update(Message::TabClose(1));
    let source = std::fs::read_to_string(&gamma).unwrap();
    let _ = app.update(Message::TabFileLoaded {
        generation,
        index: 2,
        result: Ok((gamma.clone(), source)),
    });
    assert_eq!(
        app.file.as_deref(),
        Some(gamma.as_path()),
        "the switch lands"
    );
    assert_eq!(app.tabs.active, 1);
    assert!(app.pending_tab_restore.is_none(), "nothing stays pending");
    let _ = std::fs::remove_dir_all(&dir);
}

// --- Review round 2: opens from outside rmdv and from Full Mindmap ---------

#[test]
fn a_file_from_finder_or_a_drop_opens_in_a_new_tab() {
    let (mut app, dir) = tree_fixture("tabs-external");
    let mut ui = PointerUi::new();
    let alpha = dir.join("alpha.md");
    let beta = dir.join("beta.md");
    let gamma = dir.join("sub").join("gamma.md");
    send(&mut app, &mut ui, Message::Open(alpha.clone()));
    send(&mut app, &mut ui, Message::OpenExternalPath(beta.clone()));
    assert_eq!(tab_paths(&app), [alpha.clone(), beta.clone()]);
    send(&mut app, &mut ui, Message::FileDropped(gamma.clone()));
    assert_eq!(
        tab_paths(&app),
        [alpha.clone(), beta.clone(), gamma.clone()]
    );
    // A file that has a tab shows it.
    send(&mut app, &mut ui, Message::OpenExternalPath(alpha.clone()));
    assert_eq!(app.tabs.len(), 3);
    assert_eq!(app.tabs.active, 0);
    assert_eq!(app.file.as_deref(), Some(alpha.as_path()));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_cli_open_into_a_running_rmdv_opens_a_new_tab() {
    let (mut app, dir) = tree_fixture("tabs-ipc");
    let mut ui = PointerUi::new();
    let alpha = dir.join("alpha.md");
    let beta = dir.join("beta.md");
    send(&mut app, &mut ui, Message::Open(alpha.clone()));
    let task = app.begin_ipc_file_open(beta.clone(), None);
    run(&mut app, &mut ui, task);
    assert_eq!(app.file.as_deref(), Some(beta.as_path()));
    assert_eq!(tab_paths(&app), [alpha, beta]);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn open_in_new_tab_from_full_mindmap_leaves_it_and_shows_the_file() {
    let (mut app, dir) = tree_fixture("tabs-fmm");
    let mut ui = PointerUi::new();
    let alpha = dir.join("alpha.md");
    let beta = dir.join("beta.md");
    send(&mut app, &mut ui, Message::Open(alpha.clone()));
    send(&mut app, &mut ui, Message::ToggleFullMindmap);
    assert!(app.full_mindmap.is_some());
    send(&mut app, &mut ui, Message::OpenInNewTab(beta.clone()));
    settle(&mut app, &mut ui);
    assert!(app.full_mindmap.is_none(), "Full Mindmap closes");
    assert_eq!(app.file.as_deref(), Some(beta.as_path()));
    assert_eq!(tab_paths(&app), [alpha, beta]);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn loose_files_with_no_folder_open_still_show_their_tabs() {
    let dir = std::env::temp_dir().join(format!("rmdv-tabs-loose-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("x")).expect("dirs");
    std::fs::create_dir_all(dir.join("y")).expect("dirs");
    std::fs::write(dir.join("x").join("one.md"), "# One\n").expect("one.md");
    std::fs::write(dir.join("y").join("two.md"), "# Two\n").expect("two.md");
    let dir = canonicalize_existing_path(dir);
    let (one, two) = (dir.join("x").join("one.md"), dir.join("y").join("two.md"));
    let mut app = App::default();
    assert!(app.workspace.is_none());
    let mut ui = PointerUi::new();
    send(&mut app, &mut ui, Message::OpenExternalPath(one.clone()));
    send(&mut app, &mut ui, Message::OpenExternalPath(two.clone()));
    assert_eq!(tab_paths(&app), [one.clone(), two.clone()]);
    assert!(app.workspace.is_some(), "a loose file opens its folder");
    if !app.sidebar_open {
        send(&mut app, &mut ui, Message::ToggleSidebar);
    }
    assert!(
        ui.id_bounds(&app, TAB_LIST_ID).is_some(),
        "the tab list shows"
    );
    // The first tab, from another folder, still shows.
    send(&mut app, &mut ui, Message::TabActivate(0));
    assert_eq!(app.file.as_deref(), Some(one.as_path()));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn cmd_shift_brackets_step_through_the_tabs_and_cmd_brackets_stay_history() {
    let (mut app, dir) = tree_fixture("tabs-cycle");
    let mut ui = PointerUi::new();
    let alpha = dir.join("alpha.md");
    let beta = dir.join("beta.md");
    send(&mut app, &mut ui, Message::Open(alpha.clone()));
    send(&mut app, &mut ui, Message::OpenInNewTab(beta.clone()));
    assert_eq!(app.tabs.active, 1);

    // ⇧ turns `[` into `{` on a US layout; the physical key decides.
    let shift = Modifiers::COMMAND | Modifiers::SHIFT;
    let event = key_press("{", Code::BracketLeft, shift);
    let message = key_message(app.key_context(), event, false);
    assert!(
        matches!(message, Message::TabCycle(-1)),
        "⌘⇧[ is the previous tab: {message:?}"
    );
    send(&mut app, &mut ui, message);
    assert_eq!(app.file.as_deref(), Some(alpha.as_path()));

    let event = key_press("}", Code::BracketRight, shift);
    let message = key_message(app.key_context(), event, false);
    assert!(
        matches!(message, Message::TabCycle(1)),
        "⌘⇧] is the next tab: {message:?}"
    );
    send(&mut app, &mut ui, message);
    assert_eq!(app.file.as_deref(), Some(beta.as_path()));

    let event = key_press("[", Code::BracketLeft, Modifiers::COMMAND);
    let message = key_message(app.key_context(), event, false);
    assert!(
        matches!(message, Message::HistoryGo(_)),
        "⌘[ stays Back: {message:?}"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_tab_rows_name_and_close_button_sit_on_its_vertical_middle() {
    let (mut app, dir) = tree_fixture("tabs-middle");
    let alpha = dir.join("alpha.md");
    load(&mut app, &alpha);
    let mut ui = PointerUi::new();
    let list = ui.id_bounds(&app, TAB_LIST_ID).expect("the tab list");
    let row_mid = tab_row_center(&mut ui, &app, 0).y + 2.0; // the list's top padding
    let in_list = |b: &Rectangle| b.y >= list.y && b.y + b.height <= list.y + list.height;
    let close = ui
        .all_text_bounds(&app, &crate::icon::ic::X.to_string())
        .into_iter()
        .find(in_list)
        .expect("the × glyph");
    let name = ui
        .all_text_bounds(&app, "alpha.md")
        .into_iter()
        .find(in_list)
        .expect("the tab name");
    for (what, b) in [("×", close), ("name", name)] {
        let mid = b.y + b.height / 2.0;
        assert!(
            (mid - row_mid).abs() <= 0.5,
            "{what} middle {mid} vs row middle {row_mid}: {b:?}"
        );
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_tab_list_scrolls_to_show_the_active_tab() {
    let (mut app, dir) = tree_fixture("tabs-autoscroll");
    let mut ui = PointerUi::new();
    let names: Vec<String> = (0..16).map(|i| format!("note-{i:02}.md")).collect();
    for name in &names {
        std::fs::write(dir.join(name), format!("# {name}\n")).expect("fixture file");
    }
    send(&mut app, &mut ui, Message::Open(dir.join(&names[0])));
    for name in &names[1..] {
        send(&mut app, &mut ui, Message::OpenInNewTab(dir.join(name)));
    }
    assert_eq!(app.tabs.len(), names.len());
    assert_eq!(app.tabs.active, names.len() - 1);

    // The row of `name`, moved by the list's scroll offset, lies inside
    // the list's visible box. (Text bounds here are unscrolled layout.)
    let shown = |ui: &mut PointerUi, app: &App, name: &str| {
        let view = app
            .tab_list_viewport
            .expect("the tab list reported its scroll");
        let top = view.bounds().y;
        let bottom = top + view.bounds().height;
        let scrolled = view.absolute_offset().y;
        let list = ui.id_bounds(app, TAB_LIST_ID).expect("the tab list");
        ui.all_text_bounds(app, name).into_iter().any(|b| {
            let y = b.y - scrolled;
            b.x < list.x + list.width && y >= top && y + b.height <= bottom
        })
    };
    settle(&mut app, &mut ui);
    assert!(
        shown(&mut ui, &app, &names[15]),
        "the last new tab is in view"
    );
    assert!(
        !shown(&mut ui, &app, &names[0]),
        "the first tab scrolled out"
    );

    // ⌘⇧] past the last tab wraps to the first; the list follows it.
    let shift = Modifiers::COMMAND | Modifiers::SHIFT;
    let message = key_message(
        app.key_context(),
        key_press("}", Code::BracketRight, shift),
        false,
    );
    send(&mut app, &mut ui, message);
    settle(&mut app, &mut ui);
    assert_eq!(app.tabs.active, 0);
    assert!(shown(&mut ui, &app, &names[0]), "the first tab is in view");

    // ⌘⇧[ wraps back to the last one.
    let message = key_message(
        app.key_context(),
        key_press("{", Code::BracketLeft, shift),
        false,
    );
    send(&mut app, &mut ui, message);
    settle(&mut app, &mut ui);
    assert_eq!(app.tabs.active, 15);
    assert!(
        shown(&mut ui, &app, &names[15]),
        "the last tab is in view again"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_tab_switch_with_the_panel_hidden_shows_its_row_when_the_panel_returns() {
    let (mut app, dir) = tree_fixture("tabs-autoscroll-hidden");
    let mut ui = PointerUi::new();
    let names: Vec<String> = (0..16).map(|i| format!("note-{i:02}.md")).collect();
    for name in &names {
        std::fs::write(dir.join(name), format!("# {name}\n")).expect("fixture file");
    }
    send(&mut app, &mut ui, Message::Open(dir.join(&names[0])));
    for name in &names[1..] {
        send(&mut app, &mut ui, Message::OpenInNewTab(dir.join(name)));
    }
    send(&mut app, &mut ui, Message::TabActivate(0));
    settle(&mut app, &mut ui);

    // Hidden panel: the switch to the last tab has no list to scroll.
    send(&mut app, &mut ui, Message::ToggleSidebar);
    assert!(!app.tab_list_shown());
    send(&mut app, &mut ui, Message::TabCycle(-1));
    settle(&mut app, &mut ui);
    assert_eq!(app.tabs.active, 15);

    // The panel comes back scrolled to the last tab.
    send(&mut app, &mut ui, Message::ToggleSidebar);
    settle(&mut app, &mut ui);
    assert!(app.tab_list_shown());
    let view = app
        .tab_list_viewport
        .expect("the tab list reported its scroll");
    let top = view.bounds().y;
    let bottom = top + view.bounds().height;
    let row = ui
        .all_text_bounds(&app, &names[15])
        .into_iter()
        .find(|b| b.x < view.bounds().x + view.bounds().width)
        .expect("the last tab's row");
    let y = row.y - view.absolute_offset().y;
    assert!(
        y >= top && y + row.height <= bottom,
        "the last tab is in view: {row:?} in {view:?}"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn dragging_a_tab_moves_it_and_a_click_still_shows_a_tab() {
    let (mut app, dir) = tree_fixture("tabs-drag");
    let mut ui = PointerUi::new();
    let alpha = dir.join("alpha.md");
    let beta = dir.join("beta.md");
    let gamma = dir.join("sub").join("gamma.md");
    send(&mut app, &mut ui, Message::Open(alpha.clone()));
    send(&mut app, &mut ui, Message::OpenInNewTab(beta.clone()));
    send(&mut app, &mut ui, Message::OpenInNewTab(gamma.clone()));
    send(&mut app, &mut ui, Message::TabActivate(1));
    assert_eq!(app.file.as_deref(), Some(beta.as_path()));
    settle(&mut app, &mut ui);

    // Press alpha, drag it down past beta to gamma's row, release there.
    let first = tab_row_center(&mut ui, &app, 0);
    let last = tab_row_center(&mut ui, &app, 2);
    pointer_to(&mut app, &mut ui, first);
    pointer(&mut app, &mut ui, first, left(true));
    let mid = tab_row_center(&mut ui, &app, 1);
    pointer_to(&mut app, &mut ui, mid);
    assert_eq!(
        tab_paths(&app),
        [beta.clone(), alpha.clone(), gamma.clone()]
    );
    pointer_to(&mut app, &mut ui, last);
    assert_eq!(
        tab_paths(&app),
        [beta.clone(), gamma.clone(), alpha.clone()],
        "the tab follows the pointer"
    );
    pointer(&mut app, &mut ui, last, left(false));
    assert!(app.tab_press.is_none());
    assert_eq!(app.tabs.active, 0, "beta stays the active tab");
    assert_eq!(
        app.file.as_deref(),
        Some(beta.as_path()),
        "a drag shows nothing new"
    );
    assert_eq!(
        app.prefs
            .tabs
            .tabs
            .iter()
            .map(|t| t.path.clone())
            .collect::<Vec<_>>(),
        [beta.clone(), gamma.clone(), alpha.clone()],
        "the new order is saved"
    );

    // A press and release on one row is a click: that tab shows.
    pointer(&mut app, &mut ui, last, left(true));
    pointer(&mut app, &mut ui, last, left(false));
    assert_eq!(app.tabs.active, 2);
    assert_eq!(app.file.as_deref(), Some(alpha.as_path()));

    // A press that ends off its row (dragged out of the list) shows nothing.
    pointer(&mut app, &mut ui, first, left(true));
    pointer_to(&mut app, &mut ui, READER);
    pointer(&mut app, &mut ui, READER, left(false));
    assert_eq!(app.tabs.active, 2);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn cmd_option_arrows_move_the_active_tab() {
    let (mut app, dir) = tree_fixture("tabs-move-keys");
    let mut ui = PointerUi::new();
    let alpha = dir.join("alpha.md");
    let beta = dir.join("beta.md");
    send(&mut app, &mut ui, Message::Open(alpha.clone()));
    send(&mut app, &mut ui, Message::OpenInNewTab(beta.clone()));
    assert_eq!(app.tabs.active, 1);

    let opt = Modifiers::COMMAND | Modifiers::ALT;
    let up = |app: &App| {
        let event = iced::Event::Keyboard(keyboard::Event::KeyPressed {
            key: keyboard::Key::Named(keyboard::key::Named::ArrowUp),
            modified_key: keyboard::Key::Named(keyboard::key::Named::ArrowUp),
            physical_key: Physical::Code(Code::ArrowUp),
            location: keyboard::Location::Standard,
            modifiers: opt,
            text: None,
            repeat: false,
        });
        key_message(app.key_context(), event, false)
    };
    let message = up(&app);
    assert!(matches!(message, Message::TabMove(-1)), "⌘⌥↑: {message:?}");
    send(&mut app, &mut ui, message);
    assert_eq!(tab_paths(&app), [beta.clone(), alpha.clone()]);
    assert_eq!(app.tabs.active, 0, "the moved tab stays active");
    assert_eq!(app.file.as_deref(), Some(beta.as_path()));
    // At the top it stays put.
    let message = up(&app);
    send(&mut app, &mut ui, message);
    assert_eq!(tab_paths(&app), [beta.clone(), alpha.clone()]);
    send(&mut app, &mut ui, Message::TabMove(1));
    assert_eq!(tab_paths(&app), [alpha, beta]);
    assert_eq!(app.tabs.active, 1);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn dragging_the_line_under_the_tabs_sets_the_list_height() {
    let (mut app, dir) = tree_fixture("tabs-split");
    let mut ui = PointerUi::new();
    let names: Vec<String> = (0..16).map(|i| format!("note-{i:02}.md")).collect();
    for name in &names {
        std::fs::write(dir.join(name), format!("# {name}\n")).expect("fixture file");
    }
    send(&mut app, &mut ui, Message::Open(dir.join(&names[0])));
    for name in &names[1..] {
        send(&mut app, &mut ui, Message::OpenInNewTab(dir.join(name)));
    }
    settle(&mut app, &mut ui);
    let list_height = |ui: &mut PointerUi, app: &App| {
        let list = ui.id_bounds(app, TAB_LIST_ID).expect("the tab list");
        let split = ui.id_bounds(app, TAB_SPLIT_ID).expect("the line under it");
        split.y - list.y
    };
    let before = list_height(&mut ui, &app);
    assert!(
        (before - TAB_LIST_MAX_H).abs() < 1.0,
        "ten rows by default: {before}"
    );

    // Point at the line (the hover subscription sees the move too), press,
    // and drag 120 px up in one move, then release.
    let split = ui.id_bounds(&app, TAB_SPLIT_ID).expect("the line");
    let at = Point::new(split.x + split.width / 2.0, split.y + split.height / 2.0);
    let (messages, interaction) = ui.move_to(&app, at);
    assert_eq!(interaction, iced::mouse::Interaction::ResizingVertically);
    for message in messages {
        send(&mut app, &mut ui, message);
    }
    assert!(app.tab_split_hovered);
    let hovered = iced::Event::Mouse(iced::mouse::Event::CursorMoved { position: at });
    let message = super::super::keys::tab_split_hover_message(&hovered).expect("a move");
    send(&mut app, &mut ui, message);
    let (messages, _) = ui.send(&app, at, vec![left(true)]);
    assert!(
        has(&messages, |m| matches!(m, Message::TabSplitDragStart)),
        "{messages:?}"
    );
    for message in messages {
        send(&mut app, &mut ui, message);
    }
    let moved = iced::Event::Mouse(iced::mouse::Event::CursorMoved {
        position: Point::new(at.x, at.y - 120.0),
    });
    let message = super::super::keys::tab_split_drag_message(&moved).expect("a move");
    send(&mut app, &mut ui, message);
    let release = super::super::keys::tab_split_drag_message(&left(false)).expect("the end");
    send(&mut app, &mut ui, release);
    let after = list_height(&mut ui, &app);
    assert!(
        (after - (before - 120.0)).abs() < 1.0,
        "{before} -> {after}"
    );
    assert_eq!(
        app.prefs.tab_list_height,
        Some(TAB_LIST_MAX_H - 120.0),
        "saved"
    );

    // The active (last) tab stays reachable in the shorter list.
    assert_eq!(app.tabs.active, 15);

    // A double click on the line returns the default height.
    send(&mut app, &mut ui, Message::TabSplitReset);
    let reset = list_height(&mut ui, &app);
    assert!((reset - before).abs() < 1.0, "{reset}");
    assert_eq!(app.prefs.tab_list_height, None);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_peek_slides_back_out_as_the_slide_in_reversed() {
    let width = 280.0;
    assert_eq!(peek_retract_offset(std::time::Duration::ZERO, width), 0.0);
    let half = peek_retract_offset(PEEK_SLIDE / 2, width);
    // Eased in: slow to start, so at half time it has gone an eighth.
    assert!((half - width / 8.0).abs() < 1.0, "{half}");
    assert_eq!(peek_retract_offset(PEEK_SLIDE, width), width);
    assert_eq!(
        peek_retract_offset(PEEK_SLIDE * 3, width),
        width,
        "and stays"
    );
    // Mirror of the slide in.
    let t = PEEK_SLIDE / 4;
    let back = peek_retract_offset(PEEK_SLIDE - t, width);
    let forth = peek_slide_offset(t, width);
    assert!((back - forth).abs() < 0.5, "{back} vs {forth}");
}

#[test]
fn a_tooltip_has_an_opaque_fill_in_every_theme() {
    for id in crate::theme::ThemePreset::ALL {
        let pal = crate::theme::palette_for(id);
        let style = crate::app::view::tip_style(pal);
        let Some(iced::Background::Color(fill)) = style.background else {
            panic!("{id:?}: the tooltip has a fill");
        };
        assert_eq!(
            fill.a, 1.0,
            "{id:?}: the text under a tooltip never shows through"
        );
    }
}

#[test]
fn a_tab_click_closes_the_vault_search_page() {
    let (mut app, dir) = tree_fixture("tabs-vault");
    let mut ui = PointerUi::new();
    let alpha = dir.join("alpha.md");
    let beta = dir.join("beta.md");
    send(&mut app, &mut ui, Message::Open(alpha.clone()));
    send(&mut app, &mut ui, Message::OpenInNewTab(beta.clone()));

    // The tab already on screen sits under the search page.
    send(&mut app, &mut ui, Message::OpenVaultSearch);
    assert!(app.vault_open);
    send(&mut app, &mut ui, Message::TabActivate(1));
    assert!(!app.vault_open, "its own tab shows the document again");

    // Another tab replaces the search page too.
    send(&mut app, &mut ui, Message::OpenVaultSearch);
    send(&mut app, &mut ui, Message::TabActivate(0));
    settle(&mut app, &mut ui);
    assert!(!app.vault_open);
    assert_eq!(app.file.as_deref(), Some(alpha.as_path()));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_cli_open_with_every_tab_taken_keeps_the_file_on_screen() {
    let (mut app, dir) = tree_fixture("tabs-ipc-full");
    let mut ui = PointerUi::new();
    let alpha = dir.join("alpha.md");
    let beta = dir.join("beta.md");
    send(&mut app, &mut ui, Message::Open(alpha.clone()));
    let mut filler = 0;
    while !app.tabs_full() {
        app.tabs.tabs.push(crate::tabs::Tab::new(
            dir.join(format!("filler-{filler}.md")),
            Some(&dir),
        ));
        filler += 1;
    }
    let before = tab_paths(&app);

    // `rmdv open` answers with the reason and leaves the tab on screen.
    let (sender, mut answer) = futures::channel::oneshot::channel();
    let reply = std::sync::Arc::new(std::sync::Mutex::new(Some(sender)));
    let task = app.update(Message::Ipc(
        crate::ipc::Request {
            id: 7,
            cmd: crate::ipc::Cmd::Open {
                file: beta.to_string_lossy().into_owned(),
                line: None,
                section: None,
                focus: crate::ipc::FocusBehavior::Suppress,
            },
        },
        reply,
    ));
    run(&mut app, &mut ui, task);
    settle(&mut app, &mut ui);
    let response = answer.try_recv().expect("answered").expect("a response");
    assert!(!response.ok);
    assert_eq!(response.error, Some(app.tabs_full_message()));
    assert_eq!(tab_paths(&app), before);
    assert_eq!(app.file.as_deref(), Some(alpha.as_path()));

    // A file from Finder is refused the same way.
    let task = app.begin_ipc_file_open(beta.clone(), None);
    run(&mut app, &mut ui, task);
    settle(&mut app, &mut ui);
    assert_eq!(tab_paths(&app), before);
    assert_eq!(app.file.as_deref(), Some(alpha.as_path()));

    // A file that already has a tab still shows.
    let task = app.begin_ipc_file_open(alpha.clone(), None);
    run(&mut app, &mut ui, task);
    assert_eq!(app.file.as_deref(), Some(alpha.as_path()));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_command_click_on_a_note_link_opens_it_in_a_new_tab_at_its_heading() {
    let dir = std::env::temp_dir().join(format!("rmdv-tab-link-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("fixture dir");
    std::fs::write(dir.join("a.md"), "# A\n\nSee [part](b.md#part).\n").expect("a.md");
    let mut b = String::from("# B\n\n");
    for i in 0..80 {
        b.push_str(&format!("Filler paragraph {i} with words.\n\n"));
    }
    b.push_str("## Part\n\nHere.\n");
    std::fs::write(dir.join("b.md"), &b).expect("b.md");
    let dir = canonicalize_existing_path(dir);
    let mut app = App::default();
    app.set_workspace(dir.clone(), false);
    let mut ui = PointerUi::new();
    send(&mut app, &mut ui, Message::Open(dir.join("a.md")));
    settle(&mut app, &mut ui);
    assert_eq!(tab_paths(&app).len(), 1);

    // A plain click opens the note in this tab.
    send(&mut app, &mut ui, Message::OpenLink("b.md".into()));
    settle(&mut app, &mut ui);
    assert_eq!(tab_paths(&app).len(), 1, "a plain click keeps one tab");
    send(&mut app, &mut ui, Message::Open(dir.join("a.md")));
    settle(&mut app, &mut ui);

    // ⌘-click opens it in a new tab, at the heading.
    app.primary_modifier_held = true;
    send(&mut app, &mut ui, Message::OpenLink("b.md#part".into()));
    settle(&mut app, &mut ui);
    app.primary_modifier_held = false;
    assert_eq!(
        tab_paths(&app),
        vec![dir.join("a.md"), dir.join("b.md")],
        "a new tab after the first"
    );
    assert_eq!(app.file.as_deref(), Some(dir.join("b.md").as_path()));
    assert!(offset(&app) > 0.0, "the reader moved to the heading");

    // Again, now that the note has a tab that was left at its top.
    send(&mut app, &mut ui, Message::ScrollToTop);
    settle(&mut app, &mut ui);
    assert_eq!(offset(&app), 0.0);
    send(&mut app, &mut ui, Message::TabActivate(0));
    settle(&mut app, &mut ui);
    app.primary_modifier_held = true;
    send(&mut app, &mut ui, Message::OpenLink("b.md#part".into()));
    settle(&mut app, &mut ui);
    app.primary_modifier_held = false;
    assert_eq!(app.tabs.active, 1);
    assert!(offset(&app) > 0.0, "its tab shows the heading");

    // From the preview of the folder's mind map, too.
    send(&mut app, &mut ui, Message::ScrollToTop);
    settle(&mut app, &mut ui);
    send(&mut app, &mut ui, Message::TabActivate(0));
    settle(&mut app, &mut ui);
    let preview_link = |url: &str| Message::FullMindmapPreviewLink {
        base: dir.join("a.md"),
        url: url.into(),
    };
    send(&mut app, &mut ui, Message::ToggleFullMindmap);
    settle(&mut app, &mut ui);
    assert!(app.full_mindmap.is_some());
    send(&mut app, &mut ui, preview_link("b.md#part"));
    settle(&mut app, &mut ui);
    assert!(app.full_mindmap.is_none());
    assert_eq!(app.file.as_deref(), Some(dir.join("b.md").as_path()));
    assert_eq!(app.view_mode, ViewMode::Rendered);
    assert!(offset(&app) > 0.0, "the reader moved to the heading");

    // A heading that is not there shows the file as a link without one does.
    send(&mut app, &mut ui, Message::TabActivate(0));
    settle(&mut app, &mut ui);
    send(&mut app, &mut ui, Message::ToggleFullMindmap);
    settle(&mut app, &mut ui);
    send(&mut app, &mut ui, preview_link("b.md#gone"));
    settle(&mut app, &mut ui);
    assert_eq!(app.file.as_deref(), Some(dir.join("b.md").as_path()));
    assert_eq!(app.view_mode, ViewMode::Mindmap);

    // The same without a tab for the note.
    send(&mut app, &mut ui, Message::TabClose(1));
    settle(&mut app, &mut ui);
    assert_eq!(tab_paths(&app), vec![dir.join("a.md")]);
    send(&mut app, &mut ui, Message::ToggleFullMindmap);
    settle(&mut app, &mut ui);
    send(&mut app, &mut ui, preview_link("b.md#part"));
    settle(&mut app, &mut ui);
    assert_eq!(app.file.as_deref(), Some(dir.join("b.md").as_path()));
    assert_eq!(app.view_mode, ViewMode::Rendered);
    assert!(offset(&app) > 0.0, "the reader moved to the heading");
    let _ = std::fs::remove_dir_all(dir);
}
