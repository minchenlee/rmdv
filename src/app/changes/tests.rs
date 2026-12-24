//! The marks, the dots and the sidebar while files change on disk. Each test
//! runs the app's own tasks on real files, and lays its window out headless.

use super::*;
use crate::edit::{Action, Edit, TextPos};
use iced::futures::stream::{BoxStream, SelectAll};
use iced::futures::StreamExt;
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
                || changes.surveying
                || asked.is_some_and(|asked| asked.sent.is_some());
            if !busy {
                break;
            }
            let next = self.runtime.block_on(async {
                tokio::time::timeout(Duration::from_secs(20), self.running.next()).await
            });
            match next.expect("the work ends").expect("there is work") {
                iced_runtime::Action::Output(message @ Message::Changes(_)) => self.send(message),
                _ => {}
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
        let text = std::fs::read_to_string(&path).unwrap();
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
            self.app.read_for(TICK);
            left = left.saturating_sub(TICK);
        }
        self.settle();
    }

    fn scroll_to_end(&mut self) {
        let view = &self.app.rich.doc.as_ref().unwrap().view;
        view.scroll_to_row(*view.keys().last().unwrap());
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
