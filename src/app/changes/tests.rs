//! The marks, the dots and the sidebar while files change on disk. Each test
//! runs the app's own tasks on real files, and lays its window out headless.

use super::*;
use crate::edit::{Action, Edit, TextPos};
use iced::futures::stream::{BoxStream, SelectAll};
use iced::futures::StreamExt;
use iced::keyboard::{self, key::Named, Key, Modifiers};
use iced::{mouse, Event, Size};
use iced_runtime::user_interface::{Cache, UserInterface};

const SIZE: Size = Size::new(1200.0, 700.0);

struct Desk {
    app: App,
    dir: PathBuf,
    renderer: iced::Renderer,
    cache: Option<Cache>,
    runtime: tokio::runtime::Runtime,
    running: SelectAll<BoxStream<'static, iced_runtime::Action<Message>>>,
}

impl Drop for Desk {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
        let _ = std::fs::remove_dir_all(self.store());
    }
}

fn paragraphs(n: usize) -> String {
    (0..n)
        .map(|k| format!("Paragraph {k} has a few words.\n\n"))
        .collect()
}

impl Desk {
    /// `files` in a folder that is open in the sidebar.
    fn new(files: &[(&str, &str)]) -> Self {
        use iced::advanced::renderer::Headless;
        static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let dir = std::env::temp_dir().join(format!(
            "rmdv-changes-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let mut app = App::default();
        app.rich.enabled = true;
        app.window_active = true;
        let mut desk = Self {
            app,
            dir: std::fs::canonicalize(dir).unwrap(),
            renderer: iced::futures::executor::block_on(<iced::Renderer as Headless>::new(
                iced::Font::DEFAULT,
                iced::Pixels(16.0),
                Some("tiny-skia"),
            ))
            .expect("headless renderer"),
            cache: None,
            runtime: tokio::runtime::Builder::new_multi_thread()
                .worker_threads(1)
                .enable_all()
                .build()
                .unwrap(),
            running: SelectAll::new(),
        };
        for (name, text) in files {
            desk.write(name, text);
        }
        desk.app.set_workspace(desk.dir.clone(), true);
        desk.settle();
        desk
    }

    fn path(&self, name: &str) -> PathBuf {
        self.dir.join(name)
    }

    /// Where the records are, once the app was restarted.
    fn store(&self) -> PathBuf {
        self.dir.with_extension("store")
    }

    /// Writes the records to disk, and starts again from there.
    fn restart(&mut self) {
        self.app.changes.seen.save();
        self.app.changes = Changes {
            seen: Seen::at(Some(self.store())),
            ..Changes::default()
        };
        self.app.set_workspace(self.dir.clone(), true);
        self.settle();
    }

    /// Another program writes the file.
    fn write(&self, name: &str, text: impl AsRef<[u8]>) {
        let path = self.path(name);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }

    fn send(&mut self, message: Message) {
        let _guard = self.runtime.enter();
        let task = self.app.update(message);
        if let Some(stream) = iced_runtime::task::into_stream(task) {
            self.running.push(stream);
        }
    }

    /// Runs the work of this feature that is due, and only that.
    fn settle(&mut self) {
        self.send(Message::Noop);
        loop {
            let changes = &self.app.changes;
            let asked = changes.open.as_ref().and_then(|open| open.asked.as_ref());
            let busy = changes.scan.running
                || changes.due.is_some()
                || changes.surveying
                || asked.is_some_and(|asked| asked.sent.is_some());
            if !busy {
                break;
            }
            let next = self.runtime.block_on(async {
                tokio::time::timeout(Duration::from_secs(20), self.running.next()).await
            });
            let done = next.expect("the work ends").expect("there is work");
            if let iced_runtime::Action::Output(message @ Message::Changes(_)) = done {
                self.send(message);
            }
        }
    }

    /// The system says that the folder changed.
    fn look(&mut self) {
        self.send(Message::Changes(ChangesMessage::FolderHint));
        self.settle();
    }

    /// Opens the file, or loads it again after it changed.
    fn open(&mut self, name: &str) {
        let path = self.path(name);
        let text = loading::document_text(&path, std::fs::read(&path).unwrap());
        self.send(Message::FileLoaded(Ok((path, text))));
        self.settle();
        self.draw();
    }

    fn draw(&mut self) {
        let cache = self.cache.take().unwrap_or_default();
        let mut ui = UserInterface::build(self.app.view(), SIZE, cache, &mut self.renderer);
        let mut messages = Vec::new();
        let now = std::time::Instant::now();
        let _ = ui.update(
            &[Event::Window(iced::window::Event::RedrawRequested(now))],
            mouse::Cursor::Unavailable,
            &mut self.renderer,
            &mut iced::advanced::clipboard::Null,
            &mut messages,
        );
        self.cache = Some(ui.into_cache());
        for message in messages {
            self.send(message);
        }
    }

    /// The reader looks at the window for this long.
    fn read(&mut self, time: Duration) {
        self.draw();
        let mut left = time;
        while left > Duration::ZERO && self.app.unread_on_screen() {
            let _ = self.app.read_for(TICK);
            left = left.saturating_sub(TICK);
        }
        self.settle();
    }

    fn scroll_to_end(&mut self) {
        self.send(Message::Rich(Action::Scroll(1e6)));
        self.draw();
    }

    /// The names of the documents with a dot, in the order `n` takes them.
    fn dots(&self) -> Vec<String> {
        let unread = self.app.changes.unread.iter();
        unread.map(|path| self.inside(path)).collect()
    }

    fn inside(&self, path: &Path) -> String {
        let inside = path.strip_prefix(&self.dir).unwrap();
        inside.to_string_lossy().replace('\\', "/")
    }

    /// The marked rows of the open document: their text, in brackets where
    /// the change is still unread.
    fn marks(&self) -> Vec<String> {
        let Some(Reading::Marked(marked)) = self.app.changes.open.as_ref().map(|o| &o.known) else {
            return Vec::new();
        };
        let rd = self.app.rich.doc.as_ref().unwrap();
        let text = |place: &Place| {
            let node = rd.doc.nodes().iter().find(|n| n.id().get() == place.row);
            match node.unwrap().kind() {
                crate::doc::Kind::Text { rich, .. } => rich.text().to_string(),
                _ => node.unwrap().raw().trim_end().to_string(),
            }
        };
        let mut out = Vec::new();
        for change in &marked.changes {
            for place in &change.places {
                let text = text(place);
                out.push(if change.read {
                    text
                } else {
                    format!("[{text}]")
                });
            }
        }
        out
    }

    fn rows(&self) -> Vec<String> {
        let rows = self.app.tree_rows().into_iter();
        rows.map(|path| self.inside(&path)).collect()
    }

    /// `n`, or `N`. A file that this opens is loaded as the app loads it.
    fn step(&mut self, dir: i8) {
        self.send(Message::Changes(ChangesMessage::Step(dir)));
        if let Some((path, _)) = self.app.changes.land.clone() {
            let name = self.inside(&path);
            self.open(&name);
        }
        self.settle();
        self.draw();
    }

    /// The change jumped to: where it is, and the text of its first row. It
    /// has to be on screen.
    fn at(&self) -> Option<String> {
        let (open, marked, rd) = self.app.open_changes()?;
        let k = open.current?;
        let shown = rd.view.change_box(k).expect("on screen");
        assert!(shown.y >= 0.0 && shown.y < SIZE.height, "{shown:?}");
        let row = marked.changes[k].places[0].row;
        let node = rd.doc.nodes().iter().find(|n| n.id().get() == row);
        let file = self.inside(self.app.file.as_ref().unwrap());
        Some(format!("{file}: {}", node.unwrap().raw().trim_end()))
    }

    /// What the pill says, in brackets what is out of sight, and where it
    /// leads.
    fn pill(&self) -> String {
        let Some(pill) = self.app.pill() else {
            return String::new();
        };
        let more = if pill.more { " [more]" } else { "" };
        let next = pill.next.map(|next| format!(" > {}", self.inside(next)));
        format!("{}{more}{}", pill.label, next.unwrap_or_default())
    }

    /// A key press, as the app gets it.
    fn key(&mut self, key: Key, modifiers: Modifiers, repeat: bool) {
        let event = Event::Keyboard(keyboard::Event::KeyPressed {
            key: key.clone(),
            modified_key: key,
            physical_key: keyboard::key::Physical::Unidentified(
                keyboard::key::NativeCode::Unidentified,
            ),
            location: keyboard::Location::Standard,
            modifiers,
            text: None,
            repeat,
        });
        let message = key_message(self.app.key_context(), event, false);
        self.send(message);
        self.settle();
        self.draw();
    }

    fn toast(&mut self) -> String {
        self.app.toast.take().map_or_else(String::new, |t| t.text)
    }

    /// Types `text` at the start of the row that shows `row`.
    fn type_in(&mut self, row: &str, text: &str) {
        let rd = self.app.rich.doc.as_ref().unwrap();
        let node = rd.doc.nodes().iter().find(|node| node.raw().contains(row));
        let caret = TextPos {
            key: node.unwrap().id().get(),
            byte: 0,
        };
        rd.view.set_caret(Some(caret));
        self.send(Message::Rich(Action::Edit(Edit::Insert(text.into()))));
    }
}

const LONG_LOOK: Duration = Duration::from_secs(2);

#[test]
fn a_new_file_shows_up_by_itself() {
    let mut desk = Desk::new(&[("a.md", "A.\n"), ("notes/b.md", "B.\n")]);
    assert_eq!(desk.rows(), ["notes", "a.md"]);
    assert_eq!(desk.dots(), [""; 0], "the first look");
    desk.write("c.md", "C.\n");
    desk.write("notes/d.md", "D.\n");
    desk.write("plans/e.md", "E.\n");
    desk.look();
    assert_eq!(desk.rows(), ["notes", "plans", "a.md", "c.md"]);
    assert_eq!(desk.dots(), ["notes/d.md", "plans/e.md", "c.md"]);
    let unread = |name: &str| desk.app.has_unread(&desk.path(name));
    assert!(unread("notes") && unread("plans") && unread("c.md"));
    assert!(!unread("a.md") && !unread("notes/b.md"));

    std::fs::remove_file(desk.path("c.md")).unwrap();
    std::fs::remove_dir_all(desk.path("plans")).unwrap();
    desk.look();
    assert_eq!(desk.rows(), ["notes", "a.md"]);
    assert_eq!(desk.dots(), ["notes/d.md"]);

    desk.open("notes/d.md");
    desk.read(GLANCE - TICK);
    assert_eq!(desk.dots(), ["notes/d.md"], "a short look");
    desk.read(LONG_LOOK);
    assert_eq!(desk.dots(), [""; 0]);
    assert_eq!(desk.marks(), [""; 0], "a new file needs no bars");
    assert!(!desk.app.unread_on_screen(), "nothing left to time");
}

#[test]
fn a_changed_file_shows_what_is_new_in_it() {
    let old = "# Plan\n\nShip on Monday.\n\nRest.\n";
    let mut desk = Desk::new(&[("a.md", "A.\n"), ("plan.md", old)]);
    desk.write("plan.md", old.replace("Monday", "Friday"));
    desk.look();
    assert_eq!(desk.dots(), ["plan.md"]);
    desk.open("plan.md");
    assert_eq!(desk.marks(), ["[Ship on Friday.]"]);
    desk.read(READ_AFTER - TICK);
    assert_eq!(desk.marks(), ["[Ship on Friday.]"], "a short look");
    desk.read(LONG_LOOK);
    assert_eq!(desk.marks(), ["Ship on Friday."], "read, and still marked");
    assert_eq!(desk.dots(), [""; 0]);
    desk.look();
    assert_eq!(desk.dots(), [""; 0], "the next look agrees");

    desk.open("a.md");
    desk.open("plan.md");
    assert_eq!(
        desk.marks(),
        [""; 0],
        "the marks went when the file was left"
    );
}

#[test]
fn only_what_was_on_screen_is_read() {
    let old = paragraphs(60);
    let mut desk = Desk::new(&[("a.md", "A.\n"), ("long.md", &old)]);
    let new = old
        .replace("Paragraph 1 has", "Paragraph 1 had")
        .replace("Paragraph 58 has", "Paragraph 58 had");
    desk.write("long.md", &new);
    desk.look();
    desk.open("long.md");
    desk.read(LONG_LOOK);
    let (first, last) = (
        "Paragraph 1 had a few words.",
        "Paragraph 58 had a few words.",
    );
    assert_eq!(desk.marks(), [first.to_string(), format!("[{last}]")]);
    assert_eq!(desk.dots(), ["long.md"], "there is more to read");

    // The rest is there the next time.
    desk.open("a.md");
    desk.open("long.md");
    assert_eq!(desk.marks(), [format!("[{last}]")]);
    // Not while another window is in front.
    desk.scroll_to_end();
    desk.app.window_active = false;
    desk.read(LONG_LOOK);
    assert_eq!(desk.marks(), [format!("[{last}]")]);
    desk.app.window_active = true;
    desk.read(LONG_LOOK);
    assert_eq!(desk.marks(), [last]);
    assert_eq!(desk.dots(), [""; 0]);
}

#[test]
fn a_file_that_changes_while_it_is_open_gathers_its_marks() {
    let mut desk = Desk::new(&[("a.md", "One.\n\nTwo.\n\nThree.\n")]);
    desk.open("a.md");
    assert_eq!(desk.marks(), [""; 0]);
    desk.write("a.md", "One 1.\n\nTwo.\n\nThree.\n");
    desk.open("a.md");
    assert_eq!(desk.marks(), ["[One 1.]"]);
    desk.read(LONG_LOOK);
    // The agent goes on while the reader watches.
    desk.write("a.md", "One 1.\n\nTwo.\n\nThree 3.\n");
    desk.open("a.md");
    assert_eq!(desk.marks(), ["One 1.", "[Three 3.]"]);
    desk.read(LONG_LOOK);
    assert_eq!(desk.dots(), [""; 0]);
    // After the reader was away, only what is new since then has a mark.
    desk.send(Message::WindowUnfocused(iced::window::Id::unique()));
    desk.write("a.md", "One 1.\n\nTwo 2.\n\nThree 3.\n");
    desk.open("a.md");
    assert_eq!(desk.marks(), ["[Two 2.]"]);
    // Taken back before anyone saw it.
    desk.write("a.md", "One 1.\n\nTwo.\n\nThree 3.\n");
    desk.open("a.md");
    assert_eq!(desk.marks(), [""; 0]);
}

#[test]
fn own_words_get_no_mark() {
    let old = "One.\n\nTwo.\n\nThree.\n";
    let mut desk = Desk::new(&[("a.md", old), ("b.md", "B.\n")]);
    desk.open("a.md");
    desk.type_in("Two.", "My ");
    desk.app.rich_autosave_blocking().unwrap();
    assert_eq!(
        std::fs::read_to_string(desk.path("a.md")).unwrap(),
        "One.\n\nMy Two.\n\nThree.\n"
    );
    desk.look();
    assert_eq!(desk.dots(), [""; 0]);
    desk.write("a.md", "One 1.\n\nMy Two.\n\nThree.\n");
    desk.open("a.md");
    assert_eq!(desk.marks(), ["[One 1.]"], "theirs, not mine");
    // Editing something new is reading it; the rest stays unread.
    desk.write("a.md", "One 1.\n\nMy Two.\n\nThree 3.\n");
    desk.open("a.md");
    desk.type_in("One 1.", "And ");
    desk.app.rich_autosave_blocking().unwrap();
    assert_eq!(desk.marks(), ["And One 1.", "[Three 3.]"]);
    desk.open("b.md");
    desk.open("a.md");
    assert_eq!(desk.marks(), ["[Three 3.]"]);
}

/// The source view loads and saves the file by itself.
#[test]
fn the_source_view_tells_their_words_from_mine() {
    use iced::widget::text_editor::{Action as Source, Edit as Typed, Motion};
    let mut desk = Desk::new(&[("a.md", "One.\n\nTwo.\n\nThree.\n")]);
    desk.open("a.md");
    desk.send(Message::ToggleViewMode);
    let text = "One.\n\nTwo.\n\nThree 3.\n";
    desk.write("a.md", text);
    let path = desk.path("a.md");
    let request = desk.app.begin_watcher_reload(path.clone()).unwrap();
    let result = Ok((path, text.into()));
    desk.send(Message::FileChangedLoaded { request, result });
    desk.send(Message::EditorAction(Source::Move(Motion::DocumentStart)));
    desk.send(Message::EditorAction(Source::Edit(Typed::Insert('X'))));
    desk.app.rich_autosave_blocking().unwrap();
    let saved = std::fs::read_to_string(desk.path("a.md")).unwrap();
    assert_eq!(saved, "XOne.\n\nTwo.\n\nThree 3.\n");
    desk.look();
    assert_eq!(desk.dots(), ["a.md"], "nobody has seen their change");
    desk.send(Message::ToggleViewMode);
    desk.settle();
    desk.draw();
    assert_eq!(desk.marks(), ["[Three 3.]"], "theirs, not mine");
    desk.read(LONG_LOOK);
    assert_eq!(desk.dots(), [""; 0]);
}

#[test]
fn typing_right_after_opening_keeps_the_marks_in_place() {
    let old = paragraphs(4_000);
    let mut desk = Desk::new(&[("a.md", &old)]);
    assert!(old.len() > crate::prepare::OFF_THREAD_BYTES);
    let new = old.replace("Paragraph 7 has", "Paragraph 7 had");
    desk.write("a.md", &new);
    // The comparison runs on a worker; the reader is faster, and adds a
    // paragraph that is in no Markdown yet.
    let path = desk.path("a.md");
    let _ = desk.app.apply_loaded_file_now(path, new, None, None);
    desk.send(Message::Noop);
    let asked = |desk: &Desk| desk.app.changes.open.as_ref().unwrap().asked.is_some();
    assert!(asked(&desk));
    desk.type_in("Paragraph 3 has", "X");
    desk.send(Message::RichEnter);
    desk.settle();
    assert_eq!(desk.marks(), ["[Paragraph 7 had a few words.]"]);
}

#[test]
fn names_can_change_and_files_made_here_are_not_new() {
    let mut desk = Desk::new(&[("notes/a.md", "One.\n\nTwo.\n"), ("b.md", "B.\n")]);
    desk.open("notes/a.md");
    std::fs::rename(desk.path("notes"), desk.path("old")).unwrap();
    let (old, new) = (desk.path("notes"), desk.path("old"));
    desk.app.rewire_renamed(&old, &new);
    desk.look();
    assert_eq!(desk.dots(), [""; 0]);
    desk.write("old/a.md", "One.\n\nTwo 2.\n");
    desk.look();
    assert_eq!(desk.dots(), ["old/a.md"]);
    desk.open("old/a.md");
    assert_eq!(desk.marks(), ["[Two 2.]"]);

    let folder = desk.dir.clone();
    let _ = desk.app.create_tree_item(folder, false);
    assert!(desk.app.tree_rename.is_some());
    // A name is being typed in the sidebar: it stays as it is until then.
    desk.write("c.md", "C.\n");
    desk.look();
    assert!(!desk.rows().contains(&"c.md".to_string()));
    desk.app.tree_rename = None;
    desk.settle();
    assert_eq!(desk.dots(), ["old/a.md", "c.md"]);
    assert!(desk.rows().contains(&"c.md".to_string()));
}

#[test]
fn the_sidebar_stays_where_it_is_while_files_come_and_go() {
    let mut desk = Desk::new(&[("b/one.md", "1.\n"), ("c.md", "C.\n"), ("d.md", "D.\n")]);
    desk.app.expanded.insert(desk.path("b"));
    desk.open("c.md");
    let at = desk.path("d.md");
    let row = desk.app.tree_rows().iter().position(|row| *row == at);
    desk.app.tree_cursor = row.unwrap();
    desk.app.error = Some("something else".into());
    let epoch = desk.app.workspace_epoch;
    desk.look();
    assert_eq!(desk.app.workspace_epoch, epoch, "nothing changed");
    desk.write("a/zero.md", "0.\n");
    desk.look();
    assert_eq!(desk.rows(), ["a", "b", "b/one.md", "c.md", "d.md"]);
    assert_eq!(desk.app.tree_rows()[desk.app.tree_cursor], at);
    assert_eq!(desk.app.error.as_deref(), Some("something else"));
    assert_eq!(desk.app.file, Some(desk.path("c.md")));
    // A folder that can't be read for a moment is not an empty one.
    std::fs::rename(&desk.dir, desk.dir.with_extension("away")).unwrap();
    desk.look();
    assert_eq!(desk.rows(), ["a", "b", "b/one.md", "c.md", "d.md"]);
    std::fs::rename(desk.dir.with_extension("away"), &desk.dir).unwrap();
}

#[test]
fn dots_are_there_again_after_a_restart() {
    let mut desk = Desk::new(&[("a.md", "A.\n"), ("notes/b.md", "B.\n")]);
    desk.restart();
    desk.write("a.md", "A 2.\n");
    desk.write("notes/c.md", "C.\n");
    // Long enough ago that the next look has nothing to add.
    let written = std::time::SystemTime::now() - Duration::from_secs(60);
    for name in ["a.md", "notes/c.md"] {
        let file = std::fs::File::options().write(true).open(desk.path(name));
        file.unwrap().set_modified(written).unwrap();
    }
    desk.look();
    assert_eq!(desk.dots(), ["notes/c.md", "a.md"]);
    desk.restart();
    assert_eq!(desk.dots(), ["notes/c.md", "a.md"]);
}

#[test]
fn switched_off_it_keeps_no_records() {
    let mut desk = Desk::new(&[("a.md", "A.\n")]);
    desk.restart();
    desk.app.prefs_persistence_path = Some(desk.path(".settings/prefs.json"));
    desk.send(Message::Changes(ChangesMessage::Toggle));
    let folder = desk.dir.clone();
    let _ = desk.app.create_tree_item(folder, false);
    desk.app.tree_rename = None;
    desk.look();
    desk.app.changes.seen.save();
    assert!(!desk.store().exists());

    // Records that a run before did not get to remove.
    std::fs::create_dir_all(desk.store()).unwrap();
    std::fs::write(desk.store().join("0.json"), "{}").unwrap();
    let task = desk.app.open_seen(Some(desk.store()));
    let work = iced_runtime::task::into_stream(task).expect("work to do");
    desk.runtime.block_on(work.collect::<Vec<_>>());
    assert!(!desk.store().exists());
}

#[test]
fn a_folder_that_takes_long_to_scan_gets_a_rest() {
    let mut desk = Desk::new(&[("a.md", "One.\n")]);
    desk.look();
    let rest = desk.app.changes.rest.clone().expect("after a scan");
    assert_eq!(rest.0, desk.dir);

    let later = Instant::now() + Duration::from_secs(600);
    desk.app.changes.rest = Some((desk.dir.clone(), later));
    desk.write("b.md", "Two.\n");
    for _ in 0..2 {
        desk.send(Message::Changes(ChangesMessage::FolderHint));
        assert!(!desk.app.changes.scan.running);
        assert_eq!(desk.app.changes.due, Some(later));
    }
    // The pause is over: nothing that came meanwhile is lost.
    desk.app.changes.rest = None;
    desk.send(Message::Changes(ChangesMessage::ScanDue(later)));
    desk.settle();
    assert_eq!(desk.dots(), ["b.md"]);

    // It says nothing about another folder.
    desk.app.changes.rest = Some((desk.path("elsewhere"), later));
    desk.write("c.md", "Three.\n");
    desk.look();
    assert_eq!(desk.dots(), ["b.md", "c.md"]);
}

#[test]
fn nothing_is_kept_of_a_piped_document() {
    let mut desk = Desk::new(&[("a.md", "One.\n")]);
    let own = format!("test-{}", std::process::id());
    let spool = crate::stdin_doc::spool_root().join(own);
    std::fs::create_dir_all(&spool).unwrap();
    let spool = std::fs::canonicalize(spool).unwrap();
    let file = spool.join("stdin.md");
    std::fs::write(&file, "A password.\n").unwrap();
    let open = Message::FileLoaded(Ok((file.clone(), "A password.\n".into())));

    desk.send(open.clone());
    desk.settle();
    desk.read(Duration::from_secs(2));
    assert!(desk.app.changes.open.is_none());

    // Not when its folder is the one in the sidebar, either.
    desk.app.set_workspace(spool.clone(), true);
    desk.send(open);
    desk.settle();
    desk.look();
    assert_eq!(desk.app.changes.seen.known(&file, None), Known::First);
    assert_eq!(desk.app.changes.seen.known(&desk.path("a.md"), None), {
        Known::Read(Version {
            text: None,
            ..Version::of("One.\n")
        })
    });
    std::fs::remove_dir_all(&spool).unwrap();
}

#[test]
fn a_change_under_a_fold_is_marked_on_its_heading() {
    let old = "# Plan\n\n## One\n\nText.\n\n## Two\n\nMore.\n";
    let mut desk = Desk::new(&[("a.md", old)]);
    desk.open("a.md");
    desk.write("a.md", old.replace("Text.", "New text."));
    desk.open("a.md");
    let rd = desk.app.rich.doc.as_ref().unwrap();
    let keys: Vec<u64> = rd.doc.nodes().iter().map(|n| n.id().get()).collect();
    let marked = |desk: &Desk, key: u64| {
        let view = &desk.app.rich.doc.as_ref().unwrap().view;
        view.marked_rows().contains(&key)
    };
    assert!(marked(&desk, keys[2]) && !marked(&desk, keys[1]));
    desk.app.folded.insert(desk.app.ast[1].0);
    desk.send(Message::Noop);
    assert!(marked(&desk, keys[1]));
    desk.read(LONG_LOOK);
    assert_eq!(desk.marks(), ["[New text.]"], "not on screen");
    desk.app.folded.clear();
    desk.send(Message::Noop);
    assert!(!marked(&desk, keys[1]));
    desk.read(LONG_LOOK);
    assert_eq!(desk.marks(), ["New text."]);
}

#[test]
fn a_note_in_big5_is_compared_by_its_text() {
    let big5 = |text: &str| encoding_rs::BIG5.encode(text).0.into_owned();
    let old = "# 會議記錄\n\n星期一上線。\n\n其他不變。\n";
    let mut desk = Desk::new(&[("b.md", "B.\n")]);
    desk.write("a.md", big5(old));
    desk.look();
    desk.open("a.md");
    desk.read(LONG_LOOK);
    desk.open("b.md");
    desk.look();
    assert_eq!(desk.dots(), [""; 0]);

    desk.write("a.md", big5(&old.replace("星期一", "星期五")));
    desk.look();
    assert_eq!(desk.dots(), ["a.md"]);
    desk.open("a.md");
    assert_eq!(desk.marks(), ["[星期五上線。]"]);
    desk.read(LONG_LOOK);
    assert_eq!(desk.dots(), [""; 0]);
    desk.look();
    assert_eq!(desk.dots(), [""; 0], "the next look agrees");

    // The same text as UTF-8 is nothing new.
    desk.write("a.md", old.replace("星期一", "星期五"));
    desk.look();
    assert_eq!(desk.dots(), [""; 0]);
}

#[test]
fn a_converted_file_goes_by_its_dot() {
    let mut desk = Desk::new(&[("a.csv", "x,y\n1,2\n"), ("b.md", "B.\n")]);
    let load = |desk: &mut Desk| {
        let (path, view_only) = (desk.path("a.csv"), Some(loading::ViewOnly::Csv));
        let text = "| x | y |\n|---|---|\n| 1 | 2 |\n".to_string();
        let _ = desk.app.apply_loaded_file_now(path, text, view_only, None);
        desk.settle();
        desk.draw();
    };
    load(&mut desk);
    assert!(!desk.app.unread_on_screen(), "nothing new in it");
    desk.write("a.csv", "x,y\n1,3\n");
    load(&mut desk);
    desk.look();
    assert_eq!(desk.dots(), ["a.csv"]);
    desk.read(LONG_LOOK);
    assert_eq!(desk.dots(), [""; 0]);
    assert!(!desk.app.unread_on_screen());
    desk.look();
    assert_eq!(desk.dots(), [""; 0], "the next look agrees");
}

#[test]
fn a_conflict_marks_what_the_disk_brought() {
    let mut desk = Desk::new(&[("a.md", "One.\n\nTwo.\n")]);
    desk.open("a.md");
    desk.type_in("One.", "My ");
    assert!(desk.app.dirty);
    desk.write("a.md", "One.\n\nTwo 2.\n");
    let path = desk.path("a.md");
    let theirs = "One.\n\nTwo 2.\n".to_string();
    let _ = desk.app.external_change_while_dirty(path, theirs);
    let _ = desk.app.conflict_use_disk();
    desk.settle();
    assert_eq!(desk.marks(), ["[Two 2.]"]);
}

#[test]
fn a_walk_goes_from_change_to_change_and_file_to_file() {
    let old = paragraphs(60);
    let mut desk = Desk::new(&[
        ("a.md", &old),
        ("notes/b.md", "One.\n\nTwo.\n\nThree.\n"),
        ("d.md", "D.\n"),
    ]);
    let change = |text: &str, k: usize| {
        text.replace(
            &format!("Paragraph {k} has"),
            &format!("Paragraph {k} once had"),
        )
    };
    desk.write("a.md", change(&change(&change(&old, 1), 30), 58));
    desk.write("notes/b.md", "One 1.\n\nTwo.\n\nThree 3.\n");
    desk.write("c.md", "C.\n");
    desk.look();
    assert_eq!(desk.dots(), ["notes/b.md", "a.md", "c.md"]);
    desk.open("a.md");
    assert_eq!(desk.pill(), "3 changes [more]");
    let para = |k: usize| Some(format!("a.md: Paragraph {k} once had a few words."));
    for k in [1, 30] {
        desk.step(1);
        assert_eq!(desk.at(), para(k));
    }
    // However short the look was, going on is being done with it.
    desk.step(1);
    assert_eq!(desk.at(), para(58));
    assert_eq!(desk.pill(), "3 of 3");
    desk.read(LONG_LOOK);
    assert_eq!(desk.pill(), "3 of 3 > c.md");
    desk.step(-1);
    assert_eq!(desk.at(), para(30), "one that was read already");
    desk.step(1);
    desk.step(1);
    // A new file has no marks. The walk goes on from its top.
    assert_eq!(desk.app.file, Some(desk.path("c.md")));
    assert_eq!(desk.at(), None);
    assert_eq!(desk.pill(), "New file > notes/b.md");
    desk.read(LONG_LOOK);
    assert_eq!(desk.pill(), "New file > notes/b.md", "it leads on");
    desk.step(1);
    assert_eq!(desk.at().unwrap(), "notes/b.md: One 1.");
    assert_eq!(desk.pill(), "1 of 2");
    desk.read(LONG_LOOK);
    desk.step(1);
    assert_eq!(desk.at().unwrap(), "notes/b.md: Three 3.");
    assert_eq!(desk.toast(), "");
    desk.step(1);
    assert_eq!(desk.at().unwrap(), "notes/b.md: Three 3.");
    assert_eq!(desk.toast(), "No more changes");
    // Esc ends it, and the pill goes.
    desk.send(Message::Changes(ChangesMessage::Leave));
    assert_eq!((desk.at(), desk.pill()), (None, String::new()));
    desk.open("d.md");
    desk.step(1);
    assert_eq!(desk.toast(), "Nothing new to read");
}

#[test]
fn a_walk_starts_with_what_is_on_screen() {
    let old = paragraphs(60);
    let mut desk = Desk::new(&[("a.md", &old)]);
    let new = old
        .replace("Paragraph 1 has", "Paragraph 1 had")
        .replace("Paragraph 3 has", "Paragraph 3 had")
        .replace("Paragraph 50 has", "Paragraph 50 had");
    desk.write("a.md", new);
    desk.look();
    desk.open("a.md");
    desk.read(LONG_LOOK);
    let para = |k: usize| Some(format!("a.md: Paragraph {k} had a few words."));
    // Two count as read by now, and the walk takes them along.
    for k in [1, 3, 50] {
        desk.step(1);
        assert_eq!(desk.at(), para(k));
    }
    desk.send(Message::Changes(ChangesMessage::Leave));
    desk.step(-1);
    assert_eq!(desk.at(), para(3), "back from the middle of the screen");
    desk.step(1);
    desk.step(1);
    assert_eq!(desk.toast(), "No more changes");
}

#[test]
fn a_step_back_lands_on_the_last_change_of_the_file_before() {
    let old = paragraphs(60);
    let mut desk = Desk::new(&[("a.md", &old), ("b.md", "One.\n")]);
    desk.open("a.md");
    desk.scroll_to_end();
    let new = old
        .replace("Paragraph 2 has", "Paragraph 2 had")
        .replace("Paragraph 30 has", "Paragraph 30 had");
    desk.open("b.md");
    desk.write("a.md", new);
    desk.write("b.md", "One 1.\n");
    desk.look();
    desk.open("b.md");
    desk.step(-1);
    assert_eq!(desk.at().unwrap(), "b.md: One 1.");
    desk.step(-1);
    let last = "a.md: Paragraph 30 had a few words.";
    assert_eq!(desk.at().unwrap(), last, "not where a.md was read last");
    // What the reader scrolls away from is not the current one any more.
    desk.scroll_to_end();
    desk.send(Message::Noop);
    assert_eq!(desk.at(), None);
    desk.step(-1);
    assert_eq!(desk.at().unwrap(), last, "the first one above");
}

#[test]
fn a_step_opens_the_section_that_hides_the_change() {
    let old = "# Plan\n\n## One\n\nText.\n\n## Two\n\nMore.\n";
    let mut desk = Desk::new(&[("a.md", old)]);
    desk.open("a.md");
    desk.app.folded.insert(desk.app.ast[1].0);
    desk.write("a.md", old.replace("Text.", "New text."));
    desk.open("a.md");
    assert!(!desk.app.folded.is_empty());
    assert_eq!(desk.pill(), "1 change [more]");
    desk.step(1);
    assert!(desk.app.folded.is_empty());
    assert_eq!(desk.at().unwrap(), "a.md: New text.");
}

#[test]
fn the_text_from_before_is_one_key_away() {
    let old = "# Plan\n\nShip on **Monday**.\n\nAsk.\n\nRest.\n\nThe end.\n";
    let new = "# Plan\n\nShip on **Friday**.\n\nAsk.\n\nThe end.\n\nNew here.\n";
    let mut desk = Desk::new(&[("a.md", old)]);
    desk.open("a.md");
    desk.write("a.md", new);
    desk.open("a.md");
    let before = |desk: &mut Desk| {
        desk.send(Message::Changes(ChangesMessage::Before));
        desk.draw();
        shown(desk)
    };
    fn shown(desk: &Desk) -> Option<String> {
        desk.app.before_card()?;
        let (open, marked, _) = desk.app.open_changes()?;
        let text = marked.changes[open.current?].before.iter();
        Some(text.map(|passage| passage.text.as_str()).collect())
    }
    assert_eq!(before(&mut desk).unwrap(), "Ship on Monday.");
    let (_, marked, _) = desk.app.open_changes().unwrap();
    assert_eq!(marked.source_before(0).unwrap(), "Ship on **Monday**.");
    assert_eq!(before(&mut desk), None, "the same key hides it");
    before(&mut desk);
    // It stays open from change to change.
    desk.step(1);
    assert_eq!(shown(&desk).unwrap(), "Rest.");
    desk.step(1);
    assert_eq!(shown(&desk), None, "there was nothing");
    before(&mut desk);
    assert_eq!(desk.toast(), "This is new. Nothing was here before.");
    // A click on a mark opens it, one in the text closes it, and so does Esc
    // before it does anything else.
    desk.send(Message::Rich(Action::Change(0)));
    assert!(shown(&desk).is_some());
    desk.send(Message::Rich(Action::Scroll(1.0)));
    assert!(shown(&desk).is_some());
    desk.send(Message::Rich(Action::Press {
        at: iced::Point::new(500.0, 400.0),
        clicks: 1,
        command: false,
        shift: false,
    }));
    assert!(shown(&desk).is_none());
    desk.send(Message::Rich(Action::Change(0)));
    let caret = |desk: &Desk| desk.app.rich.doc.as_ref().unwrap().view.caret().is_some();
    assert!(caret(&desk));
    desk.send(Message::Rich(Action::Escape));
    assert!(shown(&desk).is_none() && caret(&desk));
    desk.send(Message::Rich(Action::Escape));
    assert!(!caret(&desk));
}

#[test]
fn a_document_or_a_folder_can_be_marked_as_read() {
    let old = paragraphs(60);
    let mut desk = Desk::new(&[
        ("a.md", &old),
        ("notes/b.md", "B.\n"),
        ("notes/deep/c.md", "C.\n"),
    ]);
    let new = old
        .replace("Paragraph 1 has", "Paragraph 1 had")
        .replace("Paragraph 58 has", "Paragraph 58 had");
    desk.write("a.md", &new);
    desk.write("notes/b.md", "B 2.\n");
    desk.write("notes/deep/c.md", "C 2.\n");
    desk.write("notes/deep/d.md", "D.\n");
    desk.look();
    desk.open("a.md");
    assert_eq!(desk.dots().len(), 4);
    desk.send(Message::Changes(ChangesMessage::ReadOpen));
    assert_eq!(
        desk.marks(),
        [
            "Paragraph 1 had a few words.",
            "Paragraph 58 had a few words."
        ],
        "still marked, but read"
    );
    assert_eq!(desk.pill(), "2 changes > notes/deep/c.md");
    let deep = desk.path("notes/deep");
    desk.send(Message::Changes(ChangesMessage::Read(deep)));
    assert_eq!(desk.toast(), "Marked 2 files as read");
    assert_eq!(desk.dots(), ["notes/b.md"], "at once");
    desk.settle();
    desk.look();
    assert_eq!(desk.dots(), ["notes/b.md"], "and for good");
    desk.write("notes/deep/c.md", "C 3.\n");
    desk.look();
    assert_eq!(desk.dots(), ["notes/deep/c.md", "notes/b.md"]);
    desk.open("notes/deep/c.md");
    assert_eq!(desk.marks(), ["[C 3.]"]);
    let all = desk.dir.clone();
    desk.send(Message::Changes(ChangesMessage::Read(all)));
    assert_eq!(desk.marks(), ["C 3."]);
    desk.settle();
    assert_eq!(desk.dots(), [""; 0]);
}

#[test]
fn the_switch_turns_the_marks_off_and_starts_afresh() {
    let mut desk = Desk::new(&[("a.md", "One.\n\nTwo.\n"), ("b.md", "B.\n")]);
    desk.open("a.md");
    desk.write("a.md", "One 1.\n\nTwo.\n");
    desk.write("b.md", "B 2.\n");
    desk.look();
    desk.open("a.md");
    assert_eq!((desk.marks().len(), desk.dots().len()), (1, 2));
    desk.app.prefs_persistence_path = Some(desk.path(".settings/prefs.json"));
    let toggle = |desk: &mut Desk| {
        desk.send(Message::Changes(ChangesMessage::Toggle));
        desk.settle();
    };
    toggle(&mut desk);
    assert_eq!((desk.marks().len(), desk.dots().len()), (0, 0));
    let marked = &desk.app.rich.doc.as_ref().unwrap().view;
    assert!(marked.marked_rows().is_empty());
    desk.write("c.md", "C.\n");
    desk.look();
    assert_eq!(desk.rows(), ["a.md", "b.md", "c.md"], "it still follows");
    assert_eq!((desk.dots(), desk.pill()), (vec![], String::new()));
    desk.step(1);
    assert!(desk.toast().starts_with("Change marks are off"));
    toggle(&mut desk);
    assert_eq!((desk.marks().len(), desk.dots().len()), (0, 0));
    desk.write("a.md", "One 1.\n\nTwo 2.\n");
    desk.look();
    desk.open("a.md");
    assert_eq!(desk.marks(), ["[Two 2.]"]);
}

#[test]
fn a_change_that_shows_nowhere_is_named() {
    let old = "---\ntags: a\n---\n\nText.\n";
    let mut desk = Desk::new(&[("a.md", old), ("b.md", "B.\n")]);
    desk.write("a.md", old.replace("tags: a", "tags: b"));
    desk.look();
    assert_eq!(desk.dots(), ["a.md"]);
    desk.open("a.md");
    assert_eq!(desk.pill(), "Only hidden text changed");
    assert_eq!(desk.dots(), [""; 0], "there is no more to see");
}

#[test]
fn the_keys_go_through_the_changes() {
    let old = paragraphs(60);
    let mut desk = Desk::new(&[("a.md", &old)]);
    desk.open("a.md");
    let mut new = old;
    for k in [1, 30, 58] {
        new = new.replace(
            &format!("Paragraph {k} has"),
            &format!("Paragraph {k} once had"),
        );
    }
    desk.write("a.md", new);
    desk.open("a.md");
    let para = |k: usize| Some(format!("a.md: Paragraph {k} once had a few words."));
    let key = |c: &str| Key::Character(c.into());
    let (none, shift) = (Modifiers::empty(), Modifiers::SHIFT);
    desk.key(key("n"), none, false);
    assert_eq!(desk.at(), para(1));
    desk.key(key("n"), none, true);
    assert_eq!(desk.at(), para(1), "a key held down is one step");
    desk.key(key("n"), none, false);
    assert_eq!(desk.at(), para(30));
    desk.key(key("n"), shift, false);
    assert_eq!(desk.at(), para(1));
    desk.key(Key::Named(Named::F7), none, false);
    assert_eq!(desk.at(), para(30));

    desk.key(key("b"), none, false);
    assert!(desk.app.before_card().is_some());
    desk.key(Key::Named(Named::Escape), none, false);
    assert!(desk.app.before_card().is_none());
    assert_eq!(desk.at(), para(30), "the card goes first");
    desk.key(Key::Named(Named::Escape), none, false);
    assert_eq!(desk.at(), None);
    assert!(!desk.app.change_shown());

    // With a caret in the text the letters type, and F7 still steps.
    desk.type_in("Paragraph 30", "I say: ");
    assert!(desk.app.key_context().rich_editing);
    desk.key(key("n"), none, false);
    assert_eq!(desk.at(), None);
    desk.key(Key::Named(Named::F7), none, false);
    assert_eq!(desk.at(), para(58), "the first one after the caret");
    desk.key(Key::Named(Named::F7), shift, false);
    assert_eq!(desk.at(), para(30));
    desk.send(Message::Changes(ChangesMessage::Leave));
    desk.key(Key::Named(Named::F7), shift, false);
    assert_eq!(desk.at(), para(1), "the first one before it");
}
