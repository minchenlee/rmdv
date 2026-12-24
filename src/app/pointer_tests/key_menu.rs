//! The menu key outside the WYSIWYG surface (Min, 2026-12-14): ⇧F10 (and ⌃↩
//! on macOS, the Menu key) opens the right-click menu of what the keyboard
//! is on, which arrows and Enter then drive.

use super::group3::{tree_fixture, tree_index};
use super::tree_menu::menu_lines;
use super::*;
use crate::app::keys::key_message;
use iced::keyboard::{self, key, Key, Modifiers};

fn shift_f10() -> iced::Event {
    iced::Event::Keyboard(keyboard::Event::KeyPressed {
        key: Key::Named(key::Named::F10),
        modified_key: Key::Named(key::Named::F10),
        physical_key: key::Physical::Code(key::Code::F10),
        location: keyboard::Location::Standard,
        modifiers: Modifiers::SHIFT,
        text: None,
        repeat: false,
    })
}

/// Sends the menu key as the app's key handler would.
fn menu_key(app: &mut App) {
    let m = key_message(app.key_context(), shift_f10(), false);
    assert!(matches!(m, Message::KeyContextMenu), "{m:?}");
    apply(app, vec![m]);
}

fn labels(app: &App) -> Vec<String> {
    menu_lines(app).into_iter().map(|(l, ..)| l).collect()
}

#[test]
fn the_menu_key_opens_the_tree_rows_menu_beside_it() {
    let (mut app, dir) = tree_fixture("key-menu-tree");
    let beta = dir.join("beta.md");
    app.tree_cursor = tree_index(&app, &beta);
    app.tree_cursor_shown = true;
    menu_key(&mut app);
    let lines = menu_lines(&app);
    assert!(
        lines.iter().any(|(_, _, m)| m
            .as_deref()
            .is_some_and(|m| m.contains("RevealPath") && m.contains("beta.md"))),
        "{lines:?}"
    );
    // Arrows and Enter drive it, as any context menu.
    let ctx = app.key_context();
    let down = iced::Event::Keyboard(keyboard::Event::KeyPressed {
        key: Key::Named(key::Named::ArrowDown),
        modified_key: Key::Named(key::Named::ArrowDown),
        physical_key: key::Physical::Code(key::Code::ArrowDown),
        location: keyboard::Location::Standard,
        modifiers: Modifiers::empty(),
        text: None,
        repeat: false,
    });
    assert!(matches!(
        key_message(ctx, down, false),
        Message::ContextMenuMove(1)
    ));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_menu_key_opens_the_outline_rows_menu() {
    let (mut app, dir) = tree_fixture("key-menu-outline");
    let _ = app.update(Message::FileLoaded(Ok((
        dir.join("alpha.md"),
        "# One\n\ntext\n\n## Two\n\ntext\n".into(),
    ))));
    app.sidebar_tab = SidebarTab::Outline;
    app.sidebar_open = true;
    menu_key(&mut app);
    assert_eq!(
        labels(&app),
        ["Go to Heading", "Copy Heading Text", "Copy Link to Heading"]
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_menu_key_opens_the_file_finder_rows_menu() {
    let (mut app, dir) = tree_fixture("key-menu-finder");
    app.workspace_files = ["alpha.md", "beta.md"]
        .iter()
        .map(|name| dir.join(name))
        .collect();
    app.workspace_files_rev += 1;
    app.sidebar_open = false;
    let _ = app.update(Message::OpenFileFinder);
    assert_eq!(app.overlay, Overlay::FileFinder);
    // The finder's query field has the focus; ⇧F10 still reaches the app
    // (the field does nothing with it).
    menu_key(&mut app);
    assert_eq!(labels(&app), ["Open", crate::platform::REVEAL, "Copy Path"]);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_menu_key_with_nothing_under_the_keyboard_opens_no_menu() {
    let mut app = App::default();
    let m = key_message(app.key_context(), shift_f10(), false);
    apply(&mut app, vec![m]);
    assert!(app.context_menu.is_none());
}
