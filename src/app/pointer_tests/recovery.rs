//! Work that must survive: unsaved edits after a crash, a file that brings
//! the app down at launch, and updates put off.

use super::history::run;
use super::*;
use crate::update::{Outcome, ReadyUpdate};

/// A document on disk and an app that keeps drafts, as `App::new` sets up.
struct Desk {
    dir: PathBuf,
    note: PathBuf,
}

impl Desk {
    fn new(name: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("rmdv-recovery-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let dir = canonicalize_existing_path(dir);
        let note = dir.join("note.md");
        std::fs::write(&note, "# Saved\n").unwrap();
        Self { dir, note }
    }

    fn app(&self) -> App {
        let mut app = App::default();
        app.drafts.root = Some(self.dir.join("drafts"));
        app.launch_store = Some(self.dir.join("reopening"));
        app.history_root = Some(self.dir.join("history"));
        app
    }

    /// An app with the note open, and everything opening it did.
    fn open(&self, ui: &mut PointerUi) -> App {
        let mut app = self.app();
        let text = std::fs::read_to_string(&self.note).unwrap();
        let task = app.update(Message::FileLoaded(Ok((self.note.clone(), text))));
        run(&mut app, ui, task);
        app
    }

    fn draft(&self) -> Option<String> {
        crate::drafts::load(&self.dir.join("drafts"), &self.note).map(|draft| draft.text)
    }

    fn history(&self) -> Vec<String> {
        crate::local_history::list(&self.dir.join("history"), &self.note)
            .iter()
            .map(|path| std::fs::read_to_string(path).unwrap())
            .collect()
    }
}

impl Drop for Desk {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

fn type_text(app: &mut App, text: &str) {
    use iced::widget::text_editor::{Action, Edit, Motion};
    let _ = app.update(Message::EditorAction(Action::Move(Motion::DocumentEnd)));
    for c in text.chars() {
        let _ = app.update(Message::EditorAction(Action::Edit(Edit::Insert(c))));
    }
}

/// Edits the note and lets the draft timer fire, then "crashes".
fn crash_while_editing(desk: &Desk, ui: &mut PointerUi) {
    let mut app = desk.open(ui);
    let _ = app.enter_zen_edit_mode();
    type_text(&mut app, "未存 edits");
    let task = app.update(Message::DraftDue);
    run(&mut app, ui, task);
    assert_eq!(desk.draft().as_deref(), Some("# Saved\n未存 edits"));
    // Dropped without closing: nothing cleans up.
}

#[test]
fn edits_come_back_after_a_crash_and_the_draft_goes_once_saved() {
    let desk = Desk::new("restore");
    let mut ui = PointerUi::new();
    crash_while_editing(&desk, &mut ui);

    let mut app = desk.open(&mut ui);
    assert!(!app.dirty, "the file shows as it is on disk");
    let button = ui
        .text_bounds(&app, "Restore Edits")
        .expect("the banner offers the edits");
    for message in ui.click(&app, button.center()) {
        let task = app.update(message);
        run(&mut app, &mut ui, task);
    }
    assert!(app.dirty);
    assert_eq!(app.source, "# Saved\n未存 edits");
    assert!(ui.text_bounds(&app, "Restore Edits").is_none());
    assert_eq!(std::fs::read_to_string(&desk.note).unwrap(), "# Saved\n");

    let task = app.update(Message::DraftDue);
    run(&mut app, &mut ui, task);
    let task = app.update(Message::SaveFile);
    run(&mut app, &mut ui, task);
    assert!(!app.dirty);
    assert_eq!(
        std::fs::read_to_string(&desk.note).unwrap(),
        "# Saved\n未存 edits"
    );
    assert_eq!(desk.draft(), None);
}

/// Text typed on the WYSIWYG surface reaches `App::source` a moment later;
/// the draft must hold it without waiting for that.
#[test]
fn a_draft_holds_wysiwyg_typing_that_has_not_settled() {
    use crate::edit::{Action, Edit};
    let desk = Desk::new("unsettled");
    let mut ui = PointerUi::new();
    let mut app = desk.app();
    app.rich.enabled = true;
    let _ = app.update(Message::FileLoaded(Ok((
        desk.note.clone(),
        "# Saved\n".into(),
    ))));
    {
        let rd = app.rich.doc.as_ref().expect("a WYSIWYG document");
        let heading = rd.doc.nodes().iter().find(|n| n.is_text()).unwrap().id();
        rd.view.set_caret(Some(crate::edit::TextPos {
            key: heading.get(),
            byte: 0,
        }));
    }
    let _ = app.update(Message::Rich(Action::Edit(Edit::Insert("新".into()))));
    assert_eq!(app.source, "# Saved\n", "still in the settle debounce");

    let task = app.update(Message::DraftDue);
    run(&mut app, &mut ui, task);
    assert_eq!(desk.draft().as_deref(), Some("# 新Saved\n"));
}

/// A cleanup asked for at a save can come up after newer edits were kept.
#[test]
fn a_late_cleanup_leaves_a_newer_draft_alone() {
    let desk = Desk::new("late");
    let mut ui = PointerUi::new();
    let mut app = desk.open(&mut ui);
    let _ = app.enter_zen_edit_mode();
    type_text(&mut app, "one");
    let task = app.update(Message::DraftDue);
    run(&mut app, &mut ui, task);

    app.dirty = false;
    let late = app.sync_draft().expect("the draft is removed");
    type_text(&mut app, " two");
    let task = app.update(Message::DraftDue);
    run(&mut app, &mut ui, task);
    run(&mut app, &mut ui, late);
    assert_eq!(desk.draft().as_deref(), Some("# Saved\none two"));
}

#[test]
fn discarded_edits_stay_in_local_history() {
    let desk = Desk::new("discard");
    let mut ui = PointerUi::new();
    crash_while_editing(&desk, &mut ui);

    let mut app = desk.open(&mut ui);
    let task = app.update(Message::DraftDiscard);
    run(&mut app, &mut ui, task);
    assert!(!app.dirty);
    assert_eq!(app.source, "# Saved\n");
    assert_eq!(desk.draft(), None);
    assert_eq!(desk.history(), ["# Saved\n未存 edits"]);
}

#[test]
fn restoring_over_newer_edits_keeps_both() {
    let desk = Desk::new("both");
    let mut ui = PointerUi::new();
    crash_while_editing(&desk, &mut ui);

    let mut app = desk.open(&mut ui);
    let _ = app.enter_zen_edit_mode();
    type_text(&mut app, "newer");
    let task = app.update(Message::DraftRestore);
    run(&mut app, &mut ui, task);
    assert_eq!(app.editor.as_ref().unwrap().text(), "# Saved\n未存 edits");
    assert!(desk.history().contains(&"# Saved\nnewer".to_string()));
    let _ = app.update(Message::EditorUndo);
    assert_eq!(app.editor.as_ref().unwrap().text(), "# Saved\nnewer");
}

/// Restoring would leave edits that cannot be saved: the file's text is only
/// a lossy copy of an older encoding.
#[test]
fn a_draft_waits_while_its_file_is_view_only() {
    let desk = Desk::new("view-only");
    let mut ui = PointerUi::new();
    crash_while_editing(&desk, &mut ui);
    let bytes = b"# \xa4\xa4\xa4\xe5\n";
    std::fs::write(&desk.note, bytes).unwrap();

    let mut app = desk.app();
    let text = String::from_utf8_lossy(bytes).into_owned();
    let task = app.update(Message::FileLoaded(Ok((desk.note.clone(), text))));
    run(&mut app, &mut ui, task);
    assert!(ui.text_bounds(&app, "Restore Edits").is_none());
    assert_eq!(desk.draft().as_deref(), Some("# Saved\n未存 edits"));

    std::fs::write(&desk.note, "# Saved\n").unwrap();
    let app = desk.open(&mut ui);
    assert!(ui.text_bounds(&app, "Restore Edits").is_some());
}

#[test]
fn a_draft_that_was_saved_after_all_is_not_offered() {
    let desk = Desk::new("same");
    let mut ui = PointerUi::new();
    crash_while_editing(&desk, &mut ui);
    std::fs::write(&desk.note, "# Saved\n未存 edits").unwrap();
    let app = desk.open(&mut ui);
    assert!(ui.text_bounds(&app, "Restore Edits").is_none());
    assert_eq!(desk.draft(), None);
}

#[test]
fn closing_without_saving_leaves_no_draft() {
    let desk = Desk::new("close");
    let mut ui = PointerUi::new();
    let mut app = desk.open(&mut ui);
    let _ = app.enter_zen_edit_mode();
    type_text(&mut app, "x");
    let task = app.update(Message::DraftDue);
    run(&mut app, &mut ui, task);
    assert!(desk.draft().is_some());
    let _ = app.request_window_close(None);
    let _ = app.close_confirm_discard();
    assert_eq!(desk.draft(), None);
}

#[test]
fn a_file_that_ended_the_last_launch_is_left_closed() {
    let desk = Desk::new("launch");
    let other = desk.dir.join("other.md");
    std::fs::write(&other, "# Other\n").unwrap();
    let store = desk.dir.join("reopening");
    crate::fs_atomic::write_atomic(&store, desk.note.to_string_lossy().as_bytes()).unwrap();

    let mut ui = PointerUi::new();
    let mut app = desk.app();
    for path in [&desk.note, &other] {
        app.prefs
            .tabs
            .open_after_active(crate::tabs::Tab::new(path.clone(), None));
    }
    app.prefs.tabs.active = 0;
    let task = app.restore_tabs_on_launch(None);
    assert_eq!(
        std::fs::read_to_string(&store).unwrap(),
        other.to_string_lossy()
    );
    run(&mut app, &mut ui, task);
    assert_eq!(app.file.as_ref(), Some(&other));
    assert_eq!(app.tabs.len(), 2, "its tab stays, to be opened by hand");
    let _ = app.close_window_now(None);
    assert!(!store.exists());
}

/// The parsers cap nesting so that layout and drawing, which recurse much
/// harder than parsing, fit a stack a quarter the size of the main thread's.
#[test]
fn the_deepest_nesting_the_parsers_keep_can_be_drawn() {
    for source in [
        format!("{}deepest\n", "> ".repeat(5_000)),
        format!("{}deepest\n", "- ".repeat(5_000)),
        format!(
            "{}deepest\n",
            "> [!note] a\n> ".to_string() + &"> ".repeat(5_000)
        ),
        format!("{}deepest", "<aside>\n\n".repeat(5_000)),
        format!("{}deepest{}", "**a *b ".repeat(2_000), "* **".repeat(2_000)),
    ] {
        let app = super::super::tests::reader_app(&source);
        let mut ui = PointerUi::new();
        let _ = ui.move_to(&app, Point::new(640.0, 400.0));
        assert!(app.source_words > 0);
    }
}

fn ready(version: &str) -> Result<Option<Outcome>, String> {
    Ok(Some(Outcome::Ready(ReadyUpdate {
        version: version.into(),
        notes_url: None,
        artifact: PathBuf::new(),
        sha256: String::new(),
    })))
}

#[test]
fn an_update_put_off_waits_for_a_newer_one_or_the_person() {
    let mut app = App::default();
    let mut check = |manual, version: &str| {
        let result = ready(version);
        let _ = app.update(Message::UpdateChecked { manual, result });
        let shown = app.pending_update.as_ref().map(|u| u.version.clone());
        if shown.is_some() {
            let _ = app.update(Message::DismissUpdate);
        }
        shown
    };
    assert_eq!(check(false, "9.0.0").as_deref(), Some("9.0.0"));
    assert_eq!(check(false, "9.0.0"), None);
    assert_eq!(check(true, "9.0.0").as_deref(), Some("9.0.0"));
    assert_eq!(check(false, "9.1.0").as_deref(), Some("9.1.0"));
}

#[test]
fn a_copy_that_cannot_update_itself_says_where_to_get_the_new_version() {
    let elsewhere = |packaged| {
        Ok(Some(Outcome::Elsewhere {
            version: "9.0.0".into(),
            url: crate::update::RELEASES_URL.into(),
            packaged,
        }))
    };
    let mut app = App::default();
    let _ = app.update(Message::UpdateChecked {
        manual: false,
        result: elsewhere(false),
    });
    assert!(app.toast.is_none(), "a Cargo build is left alone");
    let _ = app.update(Message::UpdateChecked {
        manual: false,
        result: elsewhere(true),
    });
    let toast = app.toast.take().expect("told once");
    assert_eq!(toast.text, "rmdv 9.0.0 is available");
    let _ = app.update(Message::UpdateChecked {
        manual: false,
        result: elsewhere(true),
    });
    assert!(app.toast.is_none(), "not again");
}
