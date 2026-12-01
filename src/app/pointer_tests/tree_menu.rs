//! The file tree's context menu (MDV-048 P6): a right press on a file, a
//! folder, or the empty tree space opens a menu for that item. The menu
//! itself (placement, closing, keys) is tested in `context_menu`.

use super::*;

fn text_of(path: &Path) -> String {
    path.to_str().expect("utf-8 path").to_owned()
}

#[test]
fn right_clicking_a_file_row_opens_its_menu_without_moving_the_cursor() {
    let (mut app, dir) = tree_fixture("menu-file");
    let beta = dir.join("beta.md");
    let alpha = dir.join("alpha.md");
    app.tree_cursor = tree_index(&app, &alpha);
    let mut ui = PointerUi::new();

    let messages = right_press_row(&mut app, &mut ui, "beta.md");

    assert!(
        has(&messages, |m| matches!(m, Message::PointerRightPress(_))),
        "{messages:?}"
    );
    assert!(
        has(&messages, |m| matches!(
            m,
            Message::TreeContextMenu(Some((path, false))) if *path == beta
        )),
        "the row asks for its menu: {messages:?}"
    );
    let menu = app.context_menu.as_ref().expect("the menu opens");
    assert_eq!(menu.tree_target.as_deref(), Some(beta.as_path()));
    assert_eq!(
        app.tree_cursor,
        tree_index(&app, &alpha),
        "a right press does not move the tree cursor"
    );
    assert!(app.file.is_none(), "a right press opens nothing");
    assert_eq!(
        menu_labels(&app)[..5],
        [
            "Open",
            "Reveal in Finder",
            "Copy Path",
            "Copy Relative Path",
            "Add to Quick Slot",
        ]
    );
    app.assert_menu_runs("Open", Message::Open(beta.clone()));
    app.assert_menu_runs("Reveal in Finder", Message::RevealPath(beta.clone()));
    app.assert_menu_runs("Copy Path", Message::CopyPath(text_of(&beta)));
    app.assert_menu_runs("Copy Relative Path", Message::CopyPath("beta.md".into()));
    app.assert_menu_runs(
        "Add to Quick Slot",
        Message::QuickSlotAssignPath(beta.clone()),
    );
    // Beta is not the focused file: ⌘⌥R / ⌘⌥C would act on something else.
    assert_eq!(menu_line(&app, "Reveal in Finder").1, None);
    assert_eq!(menu_line(&app, "Copy Path").1, None);

    // Choosing Open runs it and closes the menu.
    let index = menu_labels(&app).iter().position(|l| l == "Open").unwrap();
    let task = app.update(Message::ContextMenuChoose(index));
    assert!(app.context_menu.is_none());
    let outputs = ready_outputs(task);
    assert!(
        matches!(outputs.as_slice(), [Message::Open(path)] if *path == beta),
        "{outputs:?}"
    );
}

#[test]
fn the_focused_file_row_menu_shows_the_reveal_and_copy_shortcuts() {
    let (mut app, dir) = tree_fixture("menu-focused");
    let alpha = dir.join("alpha.md");
    let _ = app.update(Message::FileLoaded(Ok((alpha.clone(), "# Alpha\n".into()))));
    assert_eq!(app.focused_file_path(), Some(alpha));
    let mut ui = PointerUi::new();

    let _ = right_press_row(&mut app, &mut ui, "alpha.md");

    assert_eq!(menu_line(&app, "Reveal in Finder").1, Some("⌘⌥R"));
    assert_eq!(menu_line(&app, "Copy Path").1, Some("⌘⌥C"));
}

#[test]
fn right_clicking_a_folder_row_offers_folder_actions() {
    let (mut app, dir) = tree_fixture("menu-folder");
    let sub = dir.join("sub");
    let mut ui = PointerUi::new();

    let messages = right_press_row(&mut app, &mut ui, "sub");

    assert!(
        has(&messages, |m| matches!(
            m,
            Message::TreeContextMenu(Some((path, true))) if *path == sub
        )),
        "{messages:?}"
    );
    assert!(
        !app.expanded.contains(&sub),
        "a right press does not toggle"
    );
    let labels = menu_labels(&app);
    assert!(!labels.iter().any(|l| l == "Open"), "{labels:?}");
    assert!(
        !labels.iter().any(|l| l == "Add to Quick Slot"),
        "{labels:?}"
    );
    app.assert_menu_runs("Reveal in Finder", Message::RevealPath(sub.clone()));
    app.assert_menu_runs("Copy Relative Path", Message::CopyPath("sub".into()));
}

#[test]
fn right_clicking_empty_tree_space_opens_the_workspace_menu() {
    let (mut app, dir) = tree_fixture("menu-root");
    let mut ui = PointerUi::new();
    let last = ui.expect_text(&app, "sub");
    let below = Point::new(last.x, last.y + 160.0);

    let messages = right_press(&mut app, &mut ui, below);

    assert!(
        has(&messages, |m| matches!(m, Message::TreeContextMenu(None))),
        "the empty space asks for the workspace menu: {messages:?}"
    );
    let menu = app.context_menu.as_ref().expect("the menu opens");
    assert_eq!(menu.tree_target, None);
    app.assert_menu_runs("Reveal in Finder", Message::RevealPath(dir.clone()));
    app.assert_menu_runs("Copy Path", Message::CopyPath(text_of(&dir)));
    assert_eq!(
        menu_line(&app, "Copy Relative Path").2,
        None,
        "the root has no relative path"
    );
}

#[test]
fn copy_path_copies_the_text_and_says_so() {
    let (mut app, _dir) = tree_fixture("menu-copy");
    let _ = app.update(Message::CopyPath("sub/gamma.md".into()));
    assert_eq!(toast_text(&app), Some("Path copied"));
}

#[test]
fn add_to_quick_slot_takes_the_first_free_slot() {
    let (mut app, dir) = tree_fixture("menu-slot-free");
    occupy_slot(&mut app, 0, "alpha.md");

    let _ = app.update(Message::QuickSlotAssignPath(
        dir.join("sub").join("gamma.md"),
    ));

    assert_eq!(slot_path(&app, 1), Some("sub/gamma.md"));
    assert_eq!(slot_path(&app, 0), Some("alpha.md"));
    assert!(app.file.is_none(), "the file does not open");
    assert_eq!(app.quick_slots.active, None, "no open file, no active slot");
    assert_eq!(toast_text(&app), Some("Quick Slot 2 assigned"));

    // A file already in a slot stays where it is.
    let _ = app.update(Message::QuickSlotAssignPath(dir.join("alpha.md")));
    assert_eq!(slot_path(&app, 0), Some("alpha.md"));
    assert_eq!(slot_path(&app, 2), None);
    assert_eq!(
        toast_text(&app),
        Some("alpha.md is already in Quick Slot 1")
    );
}

#[test]
fn add_to_quick_slot_with_every_slot_full_asks_to_replace_the_last() {
    let (mut app, dir) = tree_fixture("menu-slot-full");
    for index in 0..crate::quick_slots::SLOT_COUNT {
        occupy_slot(&mut app, index, &format!("other-{index}.md"));
    }
    let beta = dir.join("beta.md");

    let _ = app.update(Message::QuickSlotAssignPath(beta.clone()));

    let last = crate::quick_slots::SLOT_COUNT - 1;
    let pending = app
        .quick_slot_replace
        .clone()
        .expect("a full bank asks before replacing");
    assert_eq!(pending.index, last);
    assert_eq!(pending.incoming, "beta.md");
    assert_eq!(slot_path(&app, last), Some("other-8.md"));

    let _ = app.update(Message::QuickSlotReplaceConfirm);
    assert_eq!(slot_path(&app, last), Some("beta.md"));
    assert!(app.file.is_none());
}

#[test]
fn add_to_quick_slot_for_the_open_file_keeps_its_place_and_activates() {
    let (mut app, dir) = tree_fixture("menu-slot-open");
    let alpha = dir.join("alpha.md");
    let _ = app.update(Message::FileLoaded(Ok((alpha.clone(), "# Alpha\n".into()))));

    let _ = app.update(Message::QuickSlotAssignPath(alpha));

    assert_eq!(slot_path(&app, 0), Some("alpha.md"));
    assert_eq!(app.quick_slots.active, Some(0), "the open file's slot");
}
