//! M5 of MDV-051: autosave, external changes with real files, the default
//! flag. Names start with `rich_app_m5_` so `cargo test --lib rich_` runs
//! them.

use super::autosave::AUTOSAVE_DELAY;
use super::*;
use crate::doc::NodeId;
use crate::doc_save::write;
use crate::edit::{Action, Edit, TextPos};
use std::time::{Duration, Instant};

/// A fresh folder under the system temp folder.
fn dir(name: &str) -> PathBuf {
    static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let d = std::env::temp_dir().join(format!(
        "rmdv-m5-{name}-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
    ));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    std::fs::canonicalize(d).unwrap()
}

/// The app with the WYSIWYG flag on and `path` (written with `text`) open.
fn open(path: &Path, text: &str) -> App {
    std::fs::write(path, text).unwrap();
    let mut app = App::default();
    app.rich.enabled = true;
    let _ = app.update(Message::FileLoaded(Ok((path.to_path_buf(), text.into()))));
    assert!(app.rich.doc.is_some());
    app
}

fn rd(app: &App) -> &rich::RichDoc {
    app.rich.doc.as_ref().expect("a WYSIWYG document")
}

fn first_text(app: &App) -> NodeId {
    rd(app)
        .doc
        .nodes()
        .iter()
        .find(|n| n.is_text())
        .map(|n| n.id())
        .unwrap()
}

/// Types `s` at the start of the first text node; returns the last task.
fn type_at_start(app: &mut App, s: &str) -> Task<Message> {
    let id = first_text(app);
    rd(app).view.set_caret(Some(TextPos {
        key: id.get(),
        byte: 0,
    }));
    let mut last = Task::none();
    for c in s.chars() {
        last = app.update(Message::Rich(Action::Edit(Edit::Insert(c.to_string()))));
    }
    last
}

/// Runs `task` on a real runtime until a message matches `want` (or 5 s
/// pass). Returns the messages, in order, up to and with the match.
fn drive(task: Task<Message>, want: impl Fn(&Message) -> bool) -> Vec<Message> {
    use iced::futures::StreamExt;
    let Some(mut stream) = iced_runtime::task::into_stream(task) else {
        return Vec::new();
    };
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(1)
        .enable_all()
        .build()
        .unwrap();
    runtime.block_on(async move {
        let mut out = Vec::new();
        let deadline = tokio::time::Instant::now() + Duration::from_secs(5);
        while let Ok(Some(action)) = tokio::time::timeout_at(deadline, stream.next()).await {
            if let iced_runtime::Action::Output(m) = action {
                let hit = want(&m);
                out.push(m);
                if hit {
                    break;
                }
            }
        }
        out
    })
}

fn is_saved(m: &Message) -> bool {
    matches!(m, Message::FileSaved { .. })
}

/// Whether `task` writes the file.
fn saves(task: Task<Message>) -> bool {
    drive(task, is_saved).iter().any(is_saved)
}

/// Drives a save task and gives its result to the app.
fn finish_save(app: &mut App, task: Task<Message>) {
    let msgs = drive(task, is_saved);
    let saved = msgs
        .into_iter()
        .find(is_saved)
        .expect("the task wrote the file");
    let _ = app.update(saved);
}

fn disk(path: &Path) -> String {
    std::fs::read_to_string(path).unwrap()
}

// ---- the flag ----

#[test]
fn rich_app_m5_flag_is_on_unless_set_to_zero() {
    assert!(rich::flag_from_env(None), "on by default (M5)");
    assert!(rich::flag_from_env(Some("1")));
    assert!(rich::flag_from_env(Some("")));
    assert!(!rich::flag_from_env(Some("0")));
    assert!(!rich::flag_from_env(Some(" 0 ")));
}

// ---- autosave timing ----

#[test]
fn rich_app_m5_autosave_fires_one_second_after_the_last_edit() {
    assert_eq!(AUTOSAVE_DELAY, Duration::from_millis(1000));
    let d = dir("timer");
    let path = d.join("a.md");
    let mut app = open(&path, "# Title\n\nOne.\n");
    let t = Instant::now();
    let task = type_at_start(&mut app, "x");
    assert!(app.dirty);
    let msgs = drive(task, |m| matches!(m, Message::RichAutosave(_)));
    let elapsed = t.elapsed();
    let Some(Message::RichAutosave(generation)) = msgs.last().cloned() else {
        panic!("an edit starts the autosave timer: {msgs:?}");
    };
    assert!(
        elapsed >= Duration::from_millis(990),
        "fired after {elapsed:?}"
    );
    // Not written before the timer.
    assert_eq!(disk(&path), "# Title\n\nOne.\n");
    let save = app.update(Message::RichAutosave(generation));
    finish_save(&mut app, save);
    assert_eq!(disk(&path), "# xTitle\n\nOne.\n");
    assert!(!app.dirty);
    assert!(!rd(&app).doc.is_dirty());
    assert!(app.toast.is_none(), "an autosave shows no toast");
}

#[test]
fn rich_app_m5_a_later_edit_restarts_the_timer() {
    let d = dir("restart");
    let path = d.join("a.md");
    let mut app = open(&path, "One.\n");
    let _ = type_at_start(&mut app, "a");
    let first = app.rich.autosave_gen;
    let _ = type_at_start(&mut app, "b");
    assert_ne!(first, app.rich.autosave_gen);
    // The first edit's timer ends while typing goes on: nothing is written.
    let task = app.update(Message::RichAutosave(first));
    assert!(!saves(task));
    assert_eq!(disk(&path), "One.\n");
    assert!(app.dirty);
    let task = app.update(Message::RichAutosave(app.rich.autosave_gen));
    finish_save(&mut app, task);
    assert_eq!(disk(&path), "baOne.\n");
}

#[test]
fn rich_app_m5_losing_focus_saves() {
    let d = dir("focus");
    let path = d.join("a.md");
    let mut app = open(&path, "One.\n\nTwo.\n");
    let _ = type_at_start(&mut app, "z");
    // Still in the settle debounce: the save settles first.
    assert!(rd(&app).unsettled);
    let task = app.update(Message::WindowUnfocused(iced::window::Id::unique()));
    finish_save(&mut app, task);
    assert_eq!(disk(&path), "zOne.\n\nTwo.\n");
    assert!(!app.dirty);
    // Clean: losing focus again writes nothing.
    let task = app.update(Message::WindowUnfocused(iced::window::Id::unique()));
    assert!(!saves(task));
}

#[test]
fn rich_app_m5_opening_another_file_saves_first() {
    let d = dir("switch");
    let (a, b) = (d.join("a.md"), d.join("b.md"));
    std::fs::write(&b, "# B\n").unwrap();
    let mut app = open(&a, "One.\n");
    let _ = type_at_start(&mut app, "q");
    let task = app.update(Message::PickerOpenFile(b.clone()));
    // Written before the open went on, and not blocked.
    assert_eq!(disk(&a), "qOne.\n");
    assert!(!app.dirty);
    let msgs = drive(task, |m| matches!(m, Message::FileLoadCompleted { .. }));
    for m in msgs {
        let _ = app.update(m);
    }
    assert_eq!(app.file.as_deref(), Some(b.as_path()));
    assert_eq!(app.source, "# B\n");
}

#[test]
fn rich_app_m5_back_saves_first() {
    let d = dir("back");
    let (a, b) = (d.join("a.md"), d.join("b.md"));
    std::fs::write(&a, "A.\n").unwrap();
    let mut app = open(&b, "B.\n");
    app.history.back.push(HistoryEntry {
        path: a.clone(),
        position: 0.0.into(),
        mode: ViewMode::Rendered,
    });
    let _ = type_at_start(&mut app, "w");
    let _ = app.update(Message::HistoryGo(HistoryDir::Back));
    assert_eq!(disk(&b), "wB.\n");
    assert!(!app.dirty);
}

#[test]
fn rich_app_m5_closing_the_window_saves_and_closes() {
    let d = dir("close");
    let path = d.join("a.md");
    let mut app = open(&path, "One.\n");
    let _ = type_at_start(&mut app, "c");
    let _ = app.update(Message::WindowCloseRequested(iced::window::Id::unique()));
    assert_eq!(disk(&path), "cOne.\n");
    assert!(app.close_confirm.is_none(), "no question after a good save");
    assert!(app.window_closing);
}

#[test]
fn rich_app_m5_a_failed_save_keeps_the_edits_and_asks() {
    let d = dir("fail");
    let path = d.join("a.md");
    let mut app = open(&path, "One.\n");
    let _ = type_at_start(&mut app, "f");
    // The file became a folder: no write can succeed.
    std::fs::remove_file(&path).unwrap();
    std::fs::create_dir(&path).unwrap();
    let other = d.join("b.md");
    std::fs::write(&other, "B.\n").unwrap();
    let _ = app.update(Message::PickerOpenFile(other));
    assert!(app.dirty, "the edits stay");
    assert_eq!(app.file.as_deref(), Some(path.as_path()), "the open waits");
    assert_eq!(rd(&app).doc.markdown(), "fOne.\n");
    let _ = app.update(Message::WindowCloseRequested(iced::window::Id::unique()));
    assert!(app.close_confirm.is_some(), "the close asks, as before M5");
    assert!(!app.window_closing);
}

#[test]
fn rich_app_m5_the_source_view_autosaves() {
    use iced::widget::text_editor::{Action, Edit};
    let d = dir("source");
    let path = d.join("a.md");
    let mut app = open(&path, "One.\n");
    let _ = app.update(Message::ToggleViewMode);
    let _ = app.update(Message::EditorAction(Action::Edit(Edit::Insert('T'))));
    assert!(app.dirty);
    let task = app.update(Message::RichAutosave(app.rich.autosave_gen));
    assert!(saves(task), "the timer saves the source");
    let _ = app.update(Message::FileSaved {
        result: Ok(()),
        saved_source: "TOne.\n".into(),
        save: 0,
    });
    assert!(!app.dirty);
    assert!(app.toast.is_none(), "autosave is quiet");
    // Leaving the file writes what was typed since.
    let _ = app.update(Message::EditorAction(Action::Edit(Edit::Insert('w'))));
    assert!(!app.dirty_after_autosave());
    assert_eq!(disk(&path), "TwOne.\n");
    // Not while the banner waits for a choice.
    let _ = app.update(Message::EditorAction(Action::Edit(Edit::Insert('o'))));
    app.external_conflict = Some(super::conflict::ExternalConflict {
        path: path.clone(),
        disk: "theirs\n".into(),
    });
    let task = app.update(Message::RichAutosave(app.rich.autosave_gen));
    assert!(!saves(task));
    assert!(app.dirty_after_autosave());
}

#[test]
fn rich_app_m5_save_writes_through_a_rename_and_keeps_the_mode() {
    let d = dir("atomic");
    let path = d.join("a.md");
    std::fs::write(&path, "old\n").unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o640)).unwrap();
    }
    write(&path, "new\n").unwrap();
    assert_eq!(disk(&path), "new\n");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        let mode = std::fs::metadata(&path).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o640);
        // A link stays a link; the file it points to changes.
        let link = d.join("link.md");
        std::os::unix::fs::symlink(&path, &link).unwrap();
        write(&link, "via link\n").unwrap();
        assert!(std::fs::symlink_metadata(&link)
            .unwrap()
            .file_type()
            .is_symlink());
        assert_eq!(disk(&path), "via link\n");
    }
    // No temporary file is left behind.
    let names: Vec<_> = std::fs::read_dir(&d)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    assert!(names.iter().all(|n| !n.contains("rmdv-save")), "{names:?}");
}

// ---- external changes (decision 9) ----

/// The watcher's route: `FileChanged`, the read, its result.
fn external_change(app: &mut App, path: &Path) {
    let task = app.update(Message::FileChanged(path.to_path_buf()));
    let msgs = drive(task, |m| {
        matches!(
            m,
            Message::RichDiskRead(..) | Message::FileLoaded(_) | Message::FileChangedLoaded { .. }
        )
    });
    for m in msgs {
        let _ = app.update(m);
    }
}

#[test]
fn rich_app_m5_external_change_without_edits_reloads() {
    let d = dir("ext-clean");
    let path = d.join("a.md");
    let mut app = open(&path, "# T\n\nOne.\n");
    std::fs::write(&path, "# T\n\nOne, from an agent.\n").unwrap();
    external_change(&mut app, &path);
    assert_eq!(rd(&app).doc.markdown(), "# T\n\nOne, from an agent.\n");
    assert!(rd(&app).disk.is_none(), "no question");
    assert!(!app.dirty);
}

#[test]
fn rich_app_m5_external_change_with_edits_asks_and_pauses_autosave() {
    let d = dir("ext-dirty");
    let path = d.join("a.md");
    let mut app = open(&path, "One.\n\nTwo.\n");
    let _ = type_at_start(&mut app, "m");
    std::fs::write(&path, "One.\n\nTwo, theirs.\n").unwrap();
    external_change(&mut app, &path);
    assert_eq!(rd(&app).disk.as_deref(), Some("One.\n\nTwo, theirs.\n"));
    // While the bar waits, nothing writes over their version.
    let task = app.update(Message::RichAutosave(app.rich.autosave_gen));
    assert!(!saves(task));
    let task = app.update(Message::WindowUnfocused(iced::window::Id::unique()));
    assert!(!saves(task));
    assert_eq!(disk(&path), "One.\n\nTwo, theirs.\n");
    // Load the version on disk: mine goes, nothing is written.
    let _ = app.update(Message::RichLoadDisk);
    assert_eq!(rd(&app).doc.markdown(), "One.\n\nTwo, theirs.\n");
    assert!(!app.dirty);
    assert_eq!(disk(&path), "One.\n\nTwo, theirs.\n");
}

#[test]
fn rich_app_m5_keep_mine_writes_mine() {
    let d = dir("ext-keep");
    let path = d.join("a.md");
    let mut app = open(&path, "One.\n");
    let _ = type_at_start(&mut app, "k");
    std::fs::write(&path, "Theirs.\n").unwrap();
    external_change(&mut app, &path);
    assert!(rd(&app).disk.is_some());
    let task = app.update(Message::RichKeepMine);
    assert!(rd(&app).disk.is_none());
    let msgs = drive(task, |m| matches!(m, Message::RichAutosave(_)));
    let fired = msgs.into_iter().last().expect("Keep mine starts the timer");
    let task = app.update(fired);
    finish_save(&mut app, task);
    assert_eq!(disk(&path), "kOne.\n");
    assert!(!app.dirty);
    // Our own write comes back through the watcher: no bar, no reload.
    external_change(&mut app, &path);
    assert!(rd(&app).disk.is_none());
    assert_eq!(rd(&app).doc.markdown(), "kOne.\n");
}

/// Closing or switching right after "Keep mine" still keeps their version.
#[test]
fn rich_app_m5_a_save_before_a_switch_keeps_the_replaced_text() {
    let d = dir("switch-history");
    let path = d.join("a.md");
    let mut app = open(&path, "One.\n");
    app.history_root = Some(d.join("history"));
    let _ = type_at_start(&mut app, "k");
    std::fs::write(&path, "Theirs.\n").unwrap();
    external_change(&mut app, &path);
    let _ = app.update(Message::RichKeepMine);
    assert_eq!(app.rich_autosave_blocking(), Ok(true));
    assert_eq!(disk(&path), "kOne.\n");
    let kept: Vec<String> = crate::local_history::list(&d.join("history"), &path)
        .iter()
        .map(|p| disk(p))
        .collect();
    assert_eq!(kept, ["Theirs.\n"]);
}

/// Two files with the same text: a failed save of the open one is not taken
/// for the other one's answer.
#[test]
fn rich_app_m5_answers_of_saves_with_equal_text_stay_apart() {
    let d = dir("equal-text");
    let (a, b) = (d.join("a.md"), d.join("b.md"));
    let mut app = open(&b, "Old.\n");
    let of_a = app.rich_begin_save(a);
    let of_b = app.rich_begin_save(b);
    let _ = type_at_start(&mut app, "x");
    app.rich_settle_now();
    let answer = |result, save| Message::FileSaved {
        result,
        saved_source: "xOld.\n".into(),
        save,
    };
    let _ = app.update(answer(Err("disk full".into()), of_b));
    assert!(app.error.is_some(), "the failure is shown");
    let _ = app.update(answer(Ok(()), of_a));
    assert!(app.dirty, "the open file was never saved");
}

// ---- review r1 ----

#[test]
fn rich_app_m5_r1_autosave_never_writes_over_an_unseen_external_change() {
    // The agent writes before the watcher polls: the timer must not save
    // over it; the bar offers both versions.
    let d = dir("r1-race");
    let path = d.join("a.md");
    let mut app = open(&path, "One.\n");
    let _ = type_at_start(&mut app, "m");
    std::fs::write(&path, "Agent.\n").unwrap();
    let task = app.update(Message::RichAutosave(app.rich.autosave_gen));
    assert!(!saves(task));
    assert_eq!(disk(&path), "Agent.\n");
    assert_eq!(rd(&app).disk.as_deref(), Some("Agent.\n"));
    assert!(app.dirty);
    // The same before a file switch: the open waits, the bar decides.
    let b = d.join("b.md");
    std::fs::write(&b, "B.\n").unwrap();
    let _ = app.update(Message::RichKeepMine);
    std::fs::write(&path, "Agent again.\n").unwrap();
    let _ = app.update(Message::PickerOpenFile(b));
    assert_eq!(disk(&path), "Agent again.\n");
    assert_eq!(app.file.as_deref(), Some(path.as_path()));
    assert_eq!(rd(&app).disk.as_deref(), Some("Agent again.\n"));
}

#[test]
fn rich_app_m5_r1_no_autosave_while_a_source_editor_is_open() {
    let d = dir("r1-src");
    let path = d.join("a.md");
    let mut app = open(&path, "One.\n\n<div>\nA\n</div>\n");
    let _ = type_at_start(&mut app, "e");
    let node = rd(&app)
        .doc
        .nodes()
        .iter()
        .find(|n| n.is_opaque())
        .map(|n| n.id())
        .unwrap();
    let _ = app.rich_open_src(node);
    assert!(app.rich.src.is_some());
    let task = app.update(Message::RichAutosave(app.rich.autosave_gen));
    assert!(!saves(task));
    let task = app.update(Message::WindowUnfocused(iced::window::Id::unique()));
    assert!(!saves(task));
    assert_eq!(disk(&path), "One.\n\n<div>\nA\n</div>\n");
    assert!(app.rich.src.is_some(), "the editor stays open");
}

#[test]
fn rich_app_m5_r1_a_late_background_save_does_not_break_the_next_open() {
    let d = dir("r1-late");
    let (a, b) = (d.join("a.md"), d.join("b.md"));
    std::fs::write(&b, "B.\n").unwrap();
    let mut app = open(&a, "One.\n");
    let _ = type_at_start(&mut app, "1");
    // The timer's save is dispatched but has not run yet.
    let late = app.update(Message::RichAutosave(app.rich.autosave_gen));
    // More typing, then a switch: the switch writes the newer text.
    let _ = type_at_start(&mut app, "2");
    let open_b = app.update(Message::PickerOpenFile(b.clone()));
    assert_eq!(disk(&a), "21One.\n");
    // The late save runs now: it must not write its older text...
    let late_msgs = drive(late, is_saved);
    assert_eq!(disk(&a), "21One.\n", "an older save never wins");
    // ...and B's load still lands after its answer.
    for m in late_msgs {
        let _ = app.update(m);
    }
    for m in drive(open_b, |m| matches!(m, Message::FileLoadCompleted { .. })) {
        let _ = app.update(m);
    }
    assert_eq!(app.file.as_deref(), Some(b.as_path()));
    assert_eq!(app.source, "B.\n");
    assert!(!app.dirty);
}

#[test]
fn rich_app_m5_r1_a_read_only_file_is_not_replaced() {
    // Root ignores permission bits, so there is nothing to refuse.
    // SAFETY: `geteuid` has no preconditions and cannot fail.
    #[cfg(unix)]
    if unsafe { libc::geteuid() } == 0 {
        return;
    }
    let d = dir("r1-ro");
    let path = d.join("a.md");
    std::fs::write(&path, "Locked.\n").unwrap();
    let mut perms = std::fs::metadata(&path).unwrap().permissions();
    perms.set_readonly(true);
    std::fs::set_permissions(&path, perms).unwrap();
    assert!(write(&path, "New.\n").is_err());
    assert_eq!(disk(&path), "Locked.\n");
}

// ---- review r2 ----

#[test]
fn rich_app_m5_r2_autosave_follows_a_renamed_file() {
    let d = dir("r2-rename");
    let (old, new) = (d.join("a.md"), d.join("renamed.md"));
    let mut app = open(&old, "One.\n");
    std::fs::rename(&old, &new).unwrap();
    app.rewire_renamed(&old, &new);
    let _ = type_at_start(&mut app, "r");
    let task = app.update(Message::RichAutosave(app.rich.autosave_gen));
    finish_save(&mut app, task);
    assert_eq!(disk(&new), "rOne.\n");
    assert!(!old.exists(), "the old name is not written again");
    assert!(!app.dirty);
}

#[test]
fn rich_app_m5_r2_a_file_that_is_not_utf8_is_not_autosaved() {
    let d = dir("r2-latin1");
    let path = d.join("a.md");
    let bytes = b"Caf\xe9.\n".to_vec();
    std::fs::write(&path, &bytes).unwrap();
    let text = super::loading::document_text(bytes.clone());
    let mut app = App::default();
    app.rich.enabled = true;
    let _ = app.update(Message::FileLoaded(Ok((path.clone(), text))));
    let _ = type_at_start(&mut app, "x");
    let task = app.update(Message::RichAutosave(app.rich.autosave_gen));
    assert!(!saves(task));
    let task = app.update(Message::WindowUnfocused(iced::window::Id::unique()));
    assert!(!saves(task));
    assert_eq!(std::fs::read(&path).unwrap(), bytes, "the bytes stay");
    assert!(app.dirty, "⌘S is still the way to write it");
}

#[test]
fn rich_app_m5_r2_an_old_write_of_ours_restored_by_another_program_asks() {
    // We write X; an agent writes Y (reloaded, clean); the user edits; the
    // agent restores X. X is not ours any more: autosave asks.
    let d = dir("r2-restore");
    let path = d.join("a.md");
    let mut app = open(&path, "One.\n");
    let _ = type_at_start(&mut app, "X");
    let task = app.update(Message::RichAutosave(app.rich.autosave_gen));
    finish_save(&mut app, task);
    assert_eq!(disk(&path), "XOne.\n");
    std::fs::write(&path, "Agent.\n").unwrap();
    external_change(&mut app, &path);
    assert_eq!(rd(&app).doc.markdown(), "Agent.\n");
    let _ = type_at_start(&mut app, "u");
    std::fs::write(&path, "XOne.\n").unwrap();
    let task = app.update(Message::RichAutosave(app.rich.autosave_gen));
    assert!(!saves(task));
    assert_eq!(disk(&path), "XOne.\n");
    assert_eq!(rd(&app).disk.as_deref(), Some("XOne.\n"));
}
