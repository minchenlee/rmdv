//! What changed since the reader last looked. The folder in the sidebar
//! follows the disk by itself, a file with something unread has a dot, and
//! the open document marks what is new in it (MDV-077).
//!
//! What was read is in [`Seen`]. Scans, comparisons and writes run on
//! workers; an answer that comes too late is dropped, not applied.

mod compare;
#[cfg(test)]
mod tests;
mod view;
mod walk;

pub(super) use view::{badged, file_icon, folder_icon};

use super::*;
use crate::changes::{self as text, Hunk, LineHash, Lines, Version};
use crate::edit::{ChangeMark, ChangePart, RowKey};
use crate::folder_watch::Watched;
use crate::seen::{Known, Listing, Seen, Unseen};
use crate::tree::WorkspaceSnapshot;
use compare::{Compared, Passage};
use std::ops::Range;
use std::sync::Arc;
use std::time::{Duration, Instant};

/// A mark counts as read after it was on screen this long.
const READ_AFTER: Duration = Duration::from_millis(600);
/// The same for a document that has no marks: a new file, a PDF.
const GLANCE: Duration = Duration::from_secs(1);
/// How often the time on screen is taken, only while something unread is.
const TICK: Duration = Duration::from_millis(200);
/// What was read is written down after this pause; at once when the reader
/// leaves the window or the app.
const SAVE_AFTER: Duration = Duration::from_secs(20);
/// After a scan the next one waits this many times as long as it took. Most
/// take milliseconds; for a large folder that never rests, this keeps rmdv
/// from working all the time.
const REST: u32 = 8;

#[derive(Debug, Clone)]
pub enum ChangesMessage {
    /// Something in the open folder may have changed.
    FolderHint,
    /// The scan after a hint: what was asked for, what is there, and how
    /// long it took.
    Scanned(
        ScanRequest,
        Option<Box<(WorkspaceSnapshot, Listing)>>,
        Duration,
    ),
    /// The pause between two scans is over.
    ScanDue(Instant),
    /// Documents were compared with what was last read of them.
    Surveyed,
    /// The pause before what was read is written down is over.
    SaveDue,
    /// The open document was compared: the question's number, and the answer.
    Compared(u64, Arc<Answer>),
    /// Time passed while something unread is on screen.
    Tick,
    /// To the next change, or the one before.
    Step(i8),
    /// To the next document with something new.
    NextFile,
    /// Show or hide what a change said before.
    Before,
    CopyBefore,
    /// Close that card, or be done with the change jumped to.
    Leave,
    /// The pill was there long enough after the last change was read.
    Rested(u64),
    /// The open document counts as read.
    ReadOpen,
    /// A document, or all of a folder, counts as read.
    Read(PathBuf),
    /// Everything in the open folder does.
    ReadAll,
    /// Mark changes, or don't.
    Toggle,
}

/// One scan of the open folder.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScanRequest {
    epoch: u64,
    root: PathBuf,
    hidden: bool,
    /// Folders past the scan's limits that had a scan of their own.
    branches: Vec<PathBuf>,
}

/// A job that runs at most once at a time; a wish that comes meanwhile is
/// kept for afterwards.
#[derive(Debug, Default)]
struct Job {
    wanted: bool,
    running: bool,
}

pub(super) struct Changes {
    pub(super) seen: Seen,
    /// The documents of the folder with something unread, as the sidebar
    /// orders them.
    unread: Vec<PathBuf>,
    /// How many of them come before the open one.
    here: usize,
    dots: HashMap<PathBuf, Unseen>,
    /// The folders around them.
    around: HashSet<PathBuf>,
    /// The state of the store and of the file list the dots are for, and the
    /// open file.
    dots_of: Option<(u64, u64, Option<PathBuf>)>,
    scan: Job,
    /// The folder scanned last, and when it may be scanned again.
    rest: Option<(PathBuf, Instant)>,
    /// When a [`ChangesMessage::ScanDue`] comes.
    due: Option<Instant>,
    /// Folders listed and not compared yet.
    listed: Vec<Listing>,
    surveying: bool,
    /// The store's revision on disk, and whether a write is due.
    saved: u64,
    saving: bool,
    open: Option<Open>,
    /// The document that opens next shows its first change, or for a step
    /// back its last.
    land: Option<(PathBuf, i8)>,
    questions: u64,
    rests: u64,
    ticked: Option<Instant>,
}

impl Default for Changes {
    fn default() -> Self {
        let seen = Seen::default();
        Self {
            saved: seen.revision(),
            seen,
            unread: Vec::new(),
            here: 0,
            dots: HashMap::new(),
            around: HashSet::new(),
            dots_of: None,
            scan: Job::default(),
            rest: None,
            due: None,
            listed: Vec::new(),
            surveying: false,
            saving: false,
            open: None,
            land: None,
            questions: 0,
            rests: 0,
            ticked: None,
        }
    }
}

/// The open document against the version last read.
struct Open {
    path: PathBuf,
    known: Reading,
    /// A comparison that is wanted or under way.
    asked: Option<Asked>,
    /// Something was read, or saved, while the comparison runs.
    note: bool,
    /// The reader left the window since the marks came up.
    left: bool,
    /// The folds the marks on headings stand for, and the heading that shows
    /// for each hidden row.
    folded: HashSet<BlockId>,
    under: HashMap<RowKey, RowKey>,
    /// The change the reader jumped to, or opened the card of.
    current: Option<usize>,
    /// The card with the text from before it is open.
    card: bool,
    /// The last change was just read: the pill stays for a moment.
    resting: Option<u64>,
    /// The reader came here from another document, change by change: the pill
    /// stays to go on.
    walked: bool,
    /// The dot it had last.
    news: Option<Unseen>,
}

/// What is known about what was read of a document.
enum Reading {
    /// Nothing yet.
    Unknown,
    /// Nothing of it was read, or only that it changed is known: all of it
    /// counts as read once it was on screen this long.
    Whole(Duration),
    Marked(Marked),
}

/// A document with the version it is compared with. Without a change, that is
/// the text on screen.
struct Marked {
    base: Version,
    /// The text that was loaded; `hunks` lead from `base` to it.
    loaded: Lines,
    hunks: Vec<Hunk>,
    /// Beside `hunks`.
    changes: Vec<Change>,
}

struct Change {
    read: bool,
    places: Vec<Place>,
    before: Vec<Passage>,
}

struct Place {
    row: RowKey,
    part: ChangePart,
    /// How long it was on screen.
    seen: Duration,
}

struct Asked {
    /// The number of the question, once it is sent.
    sent: Option<u64>,
    from: From,
    /// The text of the file as it was loaded.
    loaded: Arc<str>,
}

/// What a text is compared with.
#[derive(Debug, Clone)]
enum From {
    /// The version the store has.
    Store,
    /// The one before it was loaded again.
    Last(Arc<Last>),
}

/// A document's reading state right before it was loaded again.
#[derive(Debug)]
struct Last {
    base: Version,
    loaded: Lines,
    hunks: Vec<Hunk>,
    /// The hunks whose marks are to go now.
    done: Vec<bool>,
    /// The file as rmdv knew it, the reader's own saved edits included.
    text: String,
}

impl Last {
    /// The version to compare the new text with. The reader's own edits are
    /// in it, so they never get a mark.
    fn fold(&self) -> Version {
        let lines = Lines::of(&self.text);
        let at = text::follow(&self.hunks, &self.loaded, &lines);
        text::fold(&self.base, &self.hunks, &self.text, lines, |k| {
            at[k].filter(|_| !self.done[k])
        })
    }
}

struct Question {
    path: PathBuf,
    root: Option<PathBuf>,
    from: From,
    loaded: Arc<str>,
    /// What the document holds: `loaded` with the reader's edits since.
    /// `None` where no rows can have a mark.
    now: Option<String>,
    /// The document's count of edits.
    doc: Option<(u64, u64)>,
}

#[derive(Debug, Clone)]
pub struct Answer {
    doc: Option<(u64, u64)>,
    /// The version to compare with, and what is different. `None`: there is
    /// none, or no way to show the difference.
    found: Option<(Version, Compared)>,
}

impl Question {
    fn answer(self, seen: &Seen) -> Answer {
        Answer {
            found: self.found(seen),
            doc: self.doc,
        }
    }

    fn found(&self, seen: &Seen) -> Option<(Version, Compared)> {
        let now = Version::of(&self.loaded);
        let read = |base: Version| {
            let loaded = Lines::of(&self.loaded);
            Some((base, Compared::same(loaded)))
        };
        let base = match &self.from {
            From::Last(last) => last.fold(),
            From::Store => match seen.known(&self.path, self.root.as_deref()) {
                Known::First => return read(now),
                Known::Digest(digest) if digest == now.digest() => return read(now),
                Known::New | Known::Digest(_) => return None,
                Known::Read(base) => base,
            },
        };
        if base.hashes == now.hashes {
            return read(now);
        }
        let rows = self.now.as_deref()?;
        let found = compare::compare(&base, &self.loaded, rows);
        Some((base, found))
    }
}

impl Marked {
    /// The version with everything read in it.
    fn read(text: &str) -> Self {
        Self {
            base: Version::of(text),
            loaded: Lines::of(text),
            hunks: Vec::new(),
            changes: Vec::new(),
        }
    }

    /// What tells a change apart from the others after the text was loaded
    /// again: the lines it had, and the lines it has.
    fn lines_of(&self, k: usize) -> (&[LineHash], &[LineHash]) {
        let hunk = &self.hunks[k];
        (
            &self.base.hashes[hunk.old.clone()],
            &self.loaded.hashes()[hunk.new.clone()],
        )
    }

    /// Changes that are still there keep what was seen of them.
    fn carry(&mut self, before: &Marked) {
        let mut old: HashMap<_, Vec<usize>> = HashMap::new();
        for k in (0..before.hunks.len()).rev() {
            old.entry(before.lines_of(k)).or_default().push(k);
        }
        let from: Vec<Option<usize>> = (0..self.hunks.len())
            .map(|k| old.get_mut(&self.lines_of(k))?.pop())
            .collect();
        for (change, from) in self.changes.iter_mut().zip(from) {
            let Some(was) = from.map(|k| &before.changes[k]) else {
                continue;
            };
            change.read |= was.read;
            for (place, was) in change.places.iter_mut().zip(&was.places) {
                place.seen = was.seen;
            }
        }
    }

    fn unread(&self) -> usize {
        self.changes.iter().filter(|change| !change.read).count()
    }

    /// The marks for the view.
    fn marks(&self) -> Vec<ChangeMark> {
        let mut out = Vec::new();
        for (k, change) in self.changes.iter().enumerate() {
            for (nth, place) in change.places.iter().enumerate() {
                out.push(ChangeMark {
                    key: place.row,
                    part: place.part.clone(),
                    change: k,
                    nth,
                    read: change.read,
                    opens: self.opens(k),
                });
            }
        }
        out
    }
}

impl ScanRequest {
    /// Reads the folder. Blocking. `None` when it can't be read.
    fn run(&self) -> Option<Box<(WorkspaceSnapshot, Listing)>> {
        let mut snapshot = tree::build_workspace(&self.root, self.hidden).ok()?;
        for branch in &self.branches {
            let cut = tree::find_folder(&snapshot.root, branch).is_some_and(Node::scan_incomplete);
            if let Some(part) = cut
                .then(|| tree::build_workspace(branch, self.hidden).ok())
                .flatten()
            {
                snapshot.graft(branch, part);
            }
        }
        let listing = Listing::of(&self.root, &snapshot, self.hidden);
        Some(Box::new((snapshot, listing)))
    }
}

/// Messages while something unread is on screen.
pub(super) fn reading_ticks() -> iced::Subscription<Message> {
    iced::time::every(TICK).map(|_| Message::Changes(ChangesMessage::Tick))
}

/// The folder in the sidebar.
impl App {
    pub(super) fn changes_message(&mut self, message: ChangesMessage) -> Task<Message> {
        match message {
            ChangesMessage::FolderHint => {
                self.look_at_folder();
                Task::none()
            }
            ChangesMessage::Scanned(request, found, took) => {
                let until = Instant::now() + took * REST;
                self.changes.rest = Some((request.root.clone(), until));
                self.folder_scanned(request, found);
                Task::none()
            }
            ChangesMessage::ScanDue(at) => {
                self.changes.due.take_if(|due| *due == at);
                Task::none()
            }
            ChangesMessage::Surveyed => {
                self.changes.surveying = false;
                Task::none()
            }
            ChangesMessage::SaveDue => {
                self.changes.saving = false;
                self.save_seen_now()
            }
            ChangesMessage::Compared(id, answer) => {
                self.show_changes(id, Arc::unwrap_or_clone(answer))
            }
            ChangesMessage::Tick => self.reading_tick(),
            ChangesMessage::Step(dir) => self.step_change(dir),
            ChangesMessage::NextFile => self.step_unread(1),
            ChangesMessage::Before => self.show_before(),
            ChangesMessage::CopyBefore => self.copy_before(),
            ChangesMessage::Leave => {
                self.leave_change();
                Task::none()
            }
            ChangesMessage::Rested(rest) => {
                let open = self.changes.open.as_mut();
                if let Some(open) = open.filter(|open| open.resting == Some(rest)) {
                    open.resting = None;
                }
                Task::none()
            }
            ChangesMessage::ReadOpen => {
                self.mark_open_read();
                self.rest()
            }
            ChangesMessage::Read(path) => self.mark_read(&path),
            ChangesMessage::ReadAll => {
                let all = self.workspace.clone().or_else(|| self.file.clone());
                all.map_or_else(Task::none, |all| self.mark_read(&all))
            }
            ChangesMessage::Toggle => self.toggle_changes(),
        }
    }

    /// Runs after every update: starts what is due, and brings the marks and
    /// the dots up to date.
    pub(super) fn changes_after_update(&mut self) -> Option<Task<Message>> {
        let open = self.changes.open.as_ref();
        if open.is_some_and(|open| self.file.as_ref() != Some(&open.path)) {
            self.changes.open = None;
        }
        let mut tasks = Vec::new();
        tasks.extend(self.ask_what_changed());
        self.mark_folds();
        self.drop_left_change();
        tasks.extend(self.scan_folder());
        tasks.extend(self.survey_folder());
        self.refresh_dots();
        let unsaved =
            self.changes.seen.on_disk() && self.changes.seen.revision() != self.changes.saved;
        if unsaved && !self.changes.saving {
            self.changes.saving = true;
            tasks.push(Task::perform(
                async { tokio::time::sleep(SAVE_AFTER).await },
                |()| Message::Changes(ChangesMessage::SaveDue),
            ));
        }
        (!tasks.is_empty()).then(|| Task::batch(tasks))
    }

    /// The folder whose changes the app wants to hear of.
    pub(super) fn watched_folder(&self) -> Option<Watched> {
        Some(Watched {
            root: self.workspace.clone()?,
            hidden: self.show_hidden,
        })
    }

    /// Scans the folder again soon: something in it may have changed.
    pub(super) fn look_at_folder(&mut self) {
        self.changes.scan.wanted = self.workspace.is_some();
    }

    /// The tree must stay as it is for now: another scan brings a new one, a
    /// name is being typed in it, or the mind map shows it.
    fn tree_is_held(&self) -> bool {
        self.full_mindmap.is_some()
            || self.pending_refresh.is_some()
            || self.pending_folder_scan.is_some()
            || self.tree_rename.is_some()
    }

    fn scan_folder(&mut self) -> Option<Task<Message>> {
        let scan = &self.changes.scan;
        if !scan.wanted || scan.running || self.tree_is_held() {
            return None;
        }
        let root = self.workspace.clone()?;
        let rest = self.changes.rest.as_ref();
        if let Some(&(_, until)) =
            rest.filter(|(last, until)| *last == root && *until > Instant::now())
        {
            return self.scan_at(until);
        }
        let mut branches: Vec<PathBuf> = self.sidebar_folder_scans.iter().cloned().collect();
        // An outer branch brings a new inner one.
        branches.sort();
        let request = ScanRequest {
            epoch: self.workspace_epoch,
            root,
            hidden: self.show_hidden,
            branches,
        };
        self.changes.scan = Job {
            wanted: false,
            running: true,
        };
        let scan = request.clone();
        Some(Task::perform(
            async move {
                let started = Instant::now();
                let found = tokio::task::spawn_blocking(move || scan.run()).await;
                (found.ok().flatten(), started.elapsed())
            },
            move |(found, took)| {
                Message::Changes(ChangesMessage::Scanned(request.clone(), found, took))
            },
        ))
    }

    /// Comes back to the scan that is wanted.
    fn scan_at(&mut self, at: Instant) -> Option<Task<Message>> {
        if self.changes.due.is_some_and(|due| due <= at) {
            return None;
        }
        self.changes.due = Some(at);
        Some(Task::perform(
            async move { tokio::time::sleep_until(at.into()).await },
            move |()| Message::Changes(ChangesMessage::ScanDue(at)),
        ))
    }

    fn folder_scanned(
        &mut self,
        request: ScanRequest,
        found: Option<Box<(WorkspaceSnapshot, Listing)>>,
    ) {
        self.changes.scan.running = false;
        let current = request.epoch == self.workspace_epoch
            && self.workspace.as_ref() == Some(&request.root)
            && self.show_hidden == request.hidden
            && !self.tree_is_held();
        if !current {
            self.look_at_folder();
            return;
        }
        // A folder that can't be read keeps what is shown.
        let Some(found) = found else {
            return;
        };
        let (snapshot, listing) = *found;
        self.folder_listed(listing);
        self.follow_folder(snapshot, request.branches);
    }

    /// Shows `snapshot` in the sidebar where it differs, and moves nothing
    /// else: the reader did not ask for it.
    fn follow_folder(&mut self, snapshot: WorkspaceSnapshot, branches: Vec<PathBuf>) {
        let shown = self.workspace_tree.replace(snapshot.root);
        self.keep_new_folders_in_tree();
        if shown == self.workspace_tree
            && self.workspace_files == snapshot.files
            && self.workspace_sidebar_files == snapshot.sidebar_files
        {
            return;
        }
        let new = self.workspace_tree.take();
        self.workspace_tree = shown;
        let at = self.tree_rows().into_iter().nth(self.tree_cursor);
        self.workspace_tree = new;
        self.workspace_files = snapshot.files;
        self.workspace_files_rev = self.workspace_files_rev.wrapping_add(1);
        self.workspace_sidebar_files = snapshot.sidebar_files;
        self.workspace_truncated = snapshot.listing_truncated;
        self.begin_workspace_epoch();
        // Their scans are in this one.
        self.sidebar_folder_scans = branches.into_iter().collect();
        self.drop_gone_expanded_folders();
        let rows = self.tree_rows();
        self.tree_cursor = at
            .and_then(|at| rows.iter().position(|row| *row == at))
            .unwrap_or(self.tree_cursor.min(rows.len().saturating_sub(1)));
        self.check_links();
    }

    /// The documents of `listing` are to be compared with what was read.
    pub(super) fn folder_listed(&mut self, listing: Listing) {
        let top = |listing: &Listing| listing.folders.first().map(|folder| folder.path.clone());
        let new = top(&listing);
        self.changes.listed.retain(|old| top(old) != new);
        self.changes.listed.push(listing);
    }

    fn survey_folder(&mut self) -> Option<Task<Message>> {
        if self.changes.surveying || self.changes.listed.is_empty() {
            return None;
        }
        let listed = std::mem::take(&mut self.changes.listed);
        if !self.prefs.show_changes {
            return None;
        }
        self.changes.surveying = true;
        let seen = self.changes.seen.clone();
        Some(Task::perform(
            async move {
                let survey = move || listed.iter().for_each(|listing| seen.survey(listing));
                let _ = tokio::task::spawn_blocking(survey).await;
            },
            |()| Message::Changes(ChangesMessage::Surveyed),
        ))
    }

    fn refresh_dots(&mut self) {
        let now = (self.changes.seen.revision(), self.workspace_files_rev);
        let same = |(revision, files, open): &(u64, u64, Option<PathBuf>)| {
            (*revision, *files) == now && *open == self.file
        };
        if self.changes.dots_of.as_ref().is_some_and(same) {
            return;
        }
        self.changes.dots_of = Some((now.0, now.1, self.file.clone()));
        let files = self.workspace_sidebar_files.folders();
        let files = files.flat_map(|(_, files)| files).map(PathBuf::as_path);
        let dots = if self.prefs.show_changes {
            self.changes.seen.unseen(files)
        } else {
            HashMap::new()
        };
        let mut around = HashSet::new();
        if let Some(root) = self.workspace_tree.as_ref() {
            for file in dots.keys() {
                around.extend(tree::ancestors_of(&root.path, file));
            }
            let open = self.file.as_deref();
            let mut folders = around.clone();
            folders.extend(open.map_or_else(Vec::new, |open| tree::ancestors_of(&root.path, open)));
            let rows = tree::flatten_with_files(root, &self.workspace_sidebar_files, &folders);
            let (mut unread, mut here) = (Vec::new(), 0);
            for path in rows.iter().map(|row| row.node.path()) {
                if Some(path) == open {
                    here = unread.len();
                }
                if dots.contains_key(path) {
                    unread.push(path.to_path_buf());
                }
            }
            (self.changes.unread, self.changes.here) = (unread, here);
        }
        if let Some(open) = self.changes.open.as_mut() {
            open.news = dots.get(&open.path).copied().or(open.news);
        }
        self.changes.dots = dots;
        self.changes.around = around;
    }

    /// Whether `path` has a dot: a document with something unread, or a
    /// folder that holds one.
    pub(super) fn has_unread(&self, path: &Path) -> bool {
        self.changes.dots.contains_key(path) || self.changes.around.contains(path)
    }

    /// Writes down what was read, without the pause.
    pub(super) fn save_seen_now(&mut self) -> Task<Message> {
        let now = self.changes.seen.revision();
        if std::mem::replace(&mut self.changes.saved, now) == now {
            return Task::none();
        }
        let seen = self.changes.seen.clone();
        Task::perform(
            async move {
                let _ = tokio::task::spawn_blocking(move || seen.save()).await;
            },
            |()| Message::Noop,
        )
    }
}

/// The open document.
impl App {
    /// The document holds the text of its file now. `was` is the file that was
    /// open before, and `text` what rmdv knew it to hold.
    pub(super) fn document_loaded(&mut self, was: Option<&Path>, text: String) {
        let open = self.changes.open.take();
        let kept = |path: &PathBuf| self.prefs.show_changes && !crate::stdin_doc::is_spooled(path);
        let Some(path) = self.file.clone().filter(kept) else {
            return;
        };
        self.changes.land.take_if(|(land, _)| *land != path);
        let walked = self.changes.land.is_some();
        if self.view_only.is_some() {
            // The text on screen is made from the file, it is not its own: the
            // dot says whether there is something new.
            let mut open = Open::new(path, Reading::Whole(Duration::ZERO));
            open.walked = walked;
            self.changes.open = Some(open);
            return;
        }
        let loaded: Arc<str> = self.saved_source.as_str().into();
        let mut open = open
            .filter(|open| open.path == path && was == Some(path.as_path()))
            .unwrap_or_else(|| Open::new(path, Reading::Unknown));
        open.walked |= walked;
        let from = match open.asked.take() {
            // Loaded twice before the answer to the first came.
            Some(asked) => asked.from,
            None => open.last(text),
        };
        open.asked = Some(Asked {
            sent: None,
            from,
            loaded,
        });
        self.changes.open = Some(open);
    }

    /// Files made in rmdv are not new to the reader.
    pub(super) fn made_here<'a>(&self, files: impl IntoIterator<Item = &'a Path>) {
        if self.prefs.show_changes {
            let documents = files.into_iter().filter(|file| {
                crate::picker::is_markdown_path(file) && !crate::stdin_doc::is_spooled(file)
            });
            self.changes.seen.adopt(documents);
        }
    }

    /// A file or folder has a new name: what was read of it stays read.
    pub(super) fn changes_rewire(&mut self, old: &Path, new: &Path) {
        self.changes.seen.rewire(old, new);
        if let Some(open) = self.changes.open.as_mut() {
            if let Some(path) = tree_ops::rewire_path(&open.path, old, new) {
                open.path = path;
            }
        }
    }

    /// The reader looks at another window. What was read is marked no longer
    /// when the document changes after this.
    pub(super) fn window_left(&mut self) -> Task<Message> {
        if let Some(open) = self.changes.open.as_mut() {
            open.left = true;
        }
        self.save_seen_now()
    }

    /// The reader's own text is in the file now.
    pub(super) fn document_saved(&mut self) {
        self.note_read();
    }

    /// Sends the question about the open document once its rows are there.
    fn ask_what_changed(&mut self) -> Option<Task<Message>> {
        // The raw editor holds the text; the rows come back when it closes.
        if self.editor.is_some() {
            return None;
        }
        let open = self.changes.open.as_mut()?;
        let asked = open.asked.as_mut().filter(|asked| asked.sent.is_none())?;
        let rows = self.rich.doc.as_ref().filter(|rd| rd.path == open.path);
        let question = Question {
            path: open.path.clone(),
            root: self.workspace.clone(),
            from: asked.from.clone(),
            loaded: asked.loaded.clone(),
            now: rows.map(|rd| rd.doc.markdown()),
            doc: rows.map(|rd| rd.edits()),
        };
        self.changes.questions += 1;
        let id = self.changes.questions;
        asked.sent = Some(id);
        if question.loaded.len() < crate::prepare::OFF_THREAD_BYTES
            && self.changes.seen.has_at_hand(&question.path)
        {
            let answer = question.answer(&self.changes.seen);
            return Some(self.show_changes(id, answer));
        }
        let seen = self.changes.seen.clone();
        Some(Task::perform(
            async move {
                let answer = tokio::task::spawn_blocking(move || question.answer(&seen)).await;
                answer.ok().map(Arc::new)
            },
            move |answer| match answer {
                Some(answer) => Message::Changes(ChangesMessage::Compared(id, answer)),
                None => Message::Noop,
            },
        ))
    }

    /// Puts up the marks an answer brings.
    fn show_changes(&mut self, id: u64, answer: Answer) -> Task<Message> {
        let Some(open) = self.changes.open.as_mut() else {
            return Task::none();
        };
        let Some(asked) = open.asked.as_mut().filter(|asked| asked.sent == Some(id)) else {
            return Task::none();
        };
        let rows = self.rich.doc.as_ref().filter(|rd| rd.path == open.path);
        if rows.map(|rd| rd.edits()) != answer.doc {
            // Typed into since: ask again with the rows there are now.
            asked.sent = None;
            return Task::none();
        }
        open.asked = None;
        open.left = false;
        open.folded.clear();
        open.under.clear();
        (open.current, open.card, open.resting) = (None, false, None);
        let before = std::mem::replace(&mut open.known, Reading::Unknown);
        let mut words = Vec::new();
        open.known = match answer.found {
            None => Reading::Whole(Duration::ZERO),
            Some((base, found)) => {
                let mut keys = HashMap::new();
                if let Some(rd) = rows.filter(|_| !found.changes.is_empty()) {
                    // Of two at the same byte, the first is empty.
                    let nodes = rd.doc.nodes().iter().map(|node| node.id().get());
                    keys.extend(rd.doc.offsets().into_iter().zip(nodes));
                }
                let tints = found.words.into_iter();
                words.extend(tints.filter_map(|(at, r)| Some((*keys.get(&at)?, r))));
                let mut marked = Marked {
                    base,
                    loaded: found.loaded,
                    hunks: Vec::new(),
                    changes: Vec::new(),
                };
                for change in found.changes {
                    let places: Vec<Place> = change
                        .places
                        .into_iter()
                        .filter_map(|(at, part)| {
                            Some(Place {
                                row: *keys.get(&at)?,
                                part,
                                seen: Duration::ZERO,
                            })
                        })
                        .collect();
                    marked.hunks.push(change.hunk);
                    marked.changes.push(Change {
                        // Nothing on screen would tell.
                        read: places.is_empty(),
                        places,
                        before: change.before,
                    });
                }
                if let Reading::Marked(before) = &before {
                    marked.carry(before);
                }
                Reading::Marked(marked)
            }
        };
        let done = match &open.known {
            Reading::Marked(marked) => marked.unread() == 0,
            _ => false,
        };
        if let Some(rd) = rows {
            let marks = match &open.known {
                Reading::Marked(marked) => marked.marks(),
                _ => Vec::new(),
            };
            rd.view.set_changes(marks, words);
        }
        if done || std::mem::take(&mut open.note) {
            self.note_read();
        }
        let hidden = self.open_changes().is_some_and(|(_, marked, _)| {
            let placed = |change: &Change| !change.places.is_empty();
            !marked.changes.is_empty() && !marked.changes.iter().any(placed)
        });
        if hidden {
            return self.rest();
        }
        let Some((_, dir)) = self.changes.land.take() else {
            return Task::none();
        };
        let new = self.open_changes().and_then(|(_, marked, _)| {
            let mut new = (0..marked.changes.len()).filter(|k| !marked.changes[*k].read);
            if dir > 0 {
                new.next()
            } else {
                new.next_back()
            }
        });
        new.map_or_else(Task::none, |k| self.go_to_change(k))
    }

    /// Writes down what was read of the open document so far.
    fn note_read(&mut self) {
        let Some(open) = self.changes.open.as_mut() else {
            return;
        };
        if open.asked.is_some() {
            open.note = true;
            return;
        }
        if self.view_only.is_some() {
            // The survey reads the file itself.
            self.changes.seen.adopt([open.path.as_path()]);
            self.look_at_folder();
            return;
        }
        let lines = Lines::of(&self.saved_source);
        let now = text::digest(lines.hashes());
        let version = match &mut open.known {
            Reading::Marked(marked) if marked.unread() > 0 => {
                let at = text::follow(&marked.hunks, &marked.loaded, &lines);
                for (k, at) in at.iter().enumerate() {
                    let change = &mut marked.changes[k];
                    if at.is_none() && !std::mem::replace(&mut change.read, true) {
                        if let Some(rd) = self.rich.doc.as_ref() {
                            rd.view.set_change_read(k);
                        }
                    }
                }
                text::fold(
                    &marked.base,
                    &marked.hunks,
                    &self.saved_source,
                    lines,
                    |k| at[k].filter(|_| !marked.changes[k].read),
                )
            }
            Reading::Marked(_) => Version::of(&self.saved_source),
            // Read as a whole: from here on it can be compared.
            known => {
                *known = Reading::Marked(Marked::read(&self.saved_source));
                Version::of(&self.saved_source)
            }
        };
        self.changes.seen.set_read(&open.path, &version, now);
    }

    /// Whether the reader can see something of the open document that does
    /// not count as read yet.
    pub(super) fn unread_on_screen(&self) -> bool {
        let looking = self.window_active
            && self.reader_shows_document()
            && self.overlay == Overlay::None
            && self.close_confirm.is_none();
        let Some(open) = self.changes.open.as_ref().filter(|_| looking) else {
            return false;
        };
        match &open.known {
            Reading::Unknown => false,
            Reading::Whole(_) => {
                let by_dot = self.view_only.is_some();
                open.asked.is_none() && (!by_dot || self.changes.dots.contains_key(&open.path))
            }
            Reading::Marked(marked) => {
                let rows = self.rich.doc.as_ref().filter(|_| marked.unread() > 0);
                rows.is_some_and(|rd| {
                    rd.view.changes_in_view().into_iter().any(|(k, nth)| {
                        marked.changes.get(k).is_some_and(|change| {
                            let place = change.places.get(nth);
                            !change.read && place.is_some_and(|place| place.seen < READ_AFTER)
                        })
                    })
                })
            }
        }
    }

    /// Time passed while the reader had something unread on screen.
    fn reading_tick(&mut self) -> Task<Message> {
        let now = Instant::now();
        let step = match self.changes.ticked.replace(now) {
            Some(last) if now - last <= TICK * 2 => now - last,
            _ => TICK,
        };
        if self.unread_on_screen() {
            self.read_for(step)
        } else {
            Task::none()
        }
    }

    fn read_for(&mut self, step: Duration) -> Task<Message> {
        let Some(open) = self.changes.open.as_mut() else {
            return Task::none();
        };
        let read = match &mut open.known {
            Reading::Unknown => false,
            Reading::Whole(shown) => {
                *shown += step;
                *shown >= GLANCE
            }
            Reading::Marked(marked) => {
                let Some(rd) = self.rich.doc.as_ref() else {
                    return Task::none();
                };
                let mut some = false;
                for (k, nth) in rd.view.changes_in_view() {
                    let Some(change) = marked.changes.get_mut(k).filter(|c| !c.read) else {
                        continue;
                    };
                    if let Some(place) = change.places.get_mut(nth) {
                        place.seen += step;
                    }
                    if change.places.iter().all(|place| place.seen >= READ_AFTER) {
                        change.read = true;
                        rd.view.set_change_read(k);
                        some = true;
                    }
                }
                some
            }
        };
        if !read {
            return Task::none();
        }
        self.note_read();
        match self.open_changes() {
            Some((_, marked, _)) if marked.unread() > 0 => Task::none(),
            _ => self.rest(),
        }
    }

    /// Changes in a folded section are marked on the heading that shows.
    fn mark_folds(&mut self) {
        let (Some(open), Some(rd)) = (self.changes.open.as_mut(), self.rich.doc.as_ref()) else {
            return;
        };
        let Reading::Marked(marked) = &open.known else {
            return;
        };
        if marked.changes.is_empty() || open.folded == self.folded {
            return;
        }
        open.folded = self.folded.clone();
        let mut heading = None;
        let mut hidden: HashMap<RowKey, RowKey> = HashMap::new();
        for node in rd.doc.nodes() {
            let row = node.id().get();
            if rd.view.index_of(row).is_some() {
                heading = Some(row);
            } else if let Some(heading) = heading {
                hidden.insert(row, heading);
            }
        }
        let mut marks: Vec<ChangeMark> = Vec::new();
        for (k, change) in marked.changes.iter().enumerate() {
            for place in &change.places {
                let Some(&key) = hidden.get(&place.row) else {
                    continue;
                };
                let mark = ChangeMark {
                    key,
                    part: ChangePart::Row,
                    change: k,
                    // No place of its own: it is not read here.
                    nth: usize::MAX,
                    read: change.read,
                    opens: marked.opens(k),
                };
                if marks.last() != Some(&mark) {
                    marks.push(mark);
                }
            }
        }
        rd.view.set_folded_changes(marks);
        open.under = hidden;
    }
}

impl Open {
    fn new(path: PathBuf, known: Reading) -> Self {
        Self {
            path,
            known,
            asked: None,
            note: false,
            left: false,
            folded: HashSet::new(),
            under: HashMap::new(),
            current: None,
            card: false,
            resting: None,
            walked: false,
            news: None,
        }
    }

    /// What to compare the next text with; `text` is what the file held.
    fn last(&self, text: String) -> From {
        let Reading::Marked(marked) = &self.known else {
            return From::Store;
        };
        From::Last(Arc::new(Last {
            base: marked.base.clone(),
            loaded: marked.loaded.clone(),
            hunks: marked.hunks.clone(),
            done: marked
                .changes
                .iter()
                .map(|change| change.read && self.left)
                .collect(),
            text,
        }))
    }
}
