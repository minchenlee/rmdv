//! From one change to the next, and on to the next document with something
//! new; the text from before a change; and marking as read.

use super::*;
use crate::edit::{Action, HeldAt, HeldSpot};

/// How long the pill stays after the last change was read.
const REST: Duration = Duration::from_secs(4);

/// What the pill over the document offers.
#[derive(Debug, PartialEq, Eq)]
pub(super) struct Pill<'a> {
    pub label: String,
    /// There are marks to step through.
    pub steps: bool,
    /// Something new is out of sight.
    pub more: bool,
    /// The next document with something new, once this one is read.
    pub next: Option<&'a Path>,
}

impl Open {
    pub(super) fn marked(&self) -> Option<&Marked> {
        match &self.known {
            Reading::Marked(marked) => Some(marked),
            _ => None,
        }
    }
}

impl Changes {
    /// Whether a step from change to change opens `path`: then the change is
    /// its place, not the one read last.
    pub(in crate::app) fn lands_on(&self, path: &Path) -> bool {
        self.land.as_ref().is_some_and(|(land, _)| land == path)
    }
}

impl App {
    /// The open document's changes, while its rows are there.
    pub(super) fn open_changes(&self) -> Option<(&Open, &Marked, &rich::RichDoc)> {
        let open = self.changes.open.as_ref()?;
        let rd = self.rich.doc.as_ref().filter(|rd| rd.path == open.path)?;
        Some((open, open.marked()?, rd))
    }

    /// `n` and `N`: the next change, or the one before. Past the last one, the
    /// next document with something new.
    pub(super) fn step_change(&mut self, dir: i8) -> Task<Message> {
        if !self.reader_shows_document() {
            return Task::none();
        }
        // Going on is being done with the one before, however short the look.
        let done = self.changes.open.as_mut().and_then(|open| {
            let k = open.current?;
            let Reading::Marked(marked) = &mut open.known else {
                return None;
            };
            let change = marked.changes.get_mut(k)?;
            (!std::mem::replace(&mut change.read, true)).then_some(k)
        });
        if let Some(k) = done {
            if let Some(rd) = self.rich.doc.as_ref() {
                rd.view.set_change_read(k);
            }
            self.note_read();
        }
        match self.next_change(dir) {
            Some(k) => self.go_to_change(k),
            None => self.step_unread(dir),
        }
    }

    /// The next document with something new, or the one before.
    pub(super) fn step_unread(&mut self, dir: i8) -> Task<Message> {
        let Some(path) = self.next_unread(dir).map(Path::to_path_buf) else {
            let none = if !self.prefs.show_changes {
                "Change marks are off. Turn them on in Settings."
            } else if self.change_shown() {
                "No more changes"
            } else {
                "Nothing new to read"
            };
            return self.show_toast(none.into());
        };
        self.changes.land = Some((path.clone(), dir));
        // It takes the place of the open one, as a link does.
        match self.tabs.position_of(&path) {
            Some(index) => self.activate_tab(index),
            None => self.update(Message::Open(path)),
        }
    }

    fn next_change(&self, dir: i8) -> Option<usize> {
        let (open, marked, rd) = self.open_changes()?;
        let mut at: Vec<(usize, f32)> = (0..marked.changes.len())
            .filter_map(|k| Some((k, self.change_top(k)?)))
            .collect();
        if dir < 0 {
            at.reverse();
        }
        let unread = |k: usize| !marked.changes[k].read;
        let current = |current| at.iter().position(|(k, _)| *k == current);
        if let Some(i) = open.current.and_then(current) {
            let next = at.get(i + 1);
            let next = next.or_else(|| at.iter().find(|(k, _)| unread(*k)));
            return next.map(|(k, _)| *k);
        }
        // A walk starts at the caret, or without one at the first change on
        // screen or below it. That one may count as read by now, but a walk
        // that starts further on would seem to have lost some.
        let scroll = rd.view.scroll();
        let caret = self.rich_editing().then(|| rd.view.caret_rect()).flatten();
        let caret = caret.filter(|caret| (0.0..rd.view.viewport_height()).contains(&caret.y));
        let ahead = |top: f32| match caret {
            Some(caret) if dir > 0 => top > scroll + caret.y + 1.0,
            Some(caret) => top < scroll + caret.y - caret.height / 2.0,
            None if dir > 0 => top >= scroll,
            None => top < rd.view.center_line() - 1.0,
        };
        let next = at.iter().find(|(_, top)| ahead(*top));
        let next = next.or_else(|| at.iter().find(|(k, _)| unread(*k)));
        next.map(|(k, _)| *k)
    }

    /// Where change `k` starts in the document. `None` for a change no row
    /// shows.
    fn change_top(&self, k: usize) -> Option<f32> {
        let (open, marked, rd) = self.open_changes()?;
        marked.changes[k].places.iter().find_map(|place| {
            rd.view.change_top(place.row, &place.part).or_else(|| {
                let heading = open.under.get(&place.row)?;
                rd.view.change_top(*heading, &ChangePart::Row)
            })
        })
    }

    /// Whether there is a change to step to.
    pub(in crate::app) fn can_step(&self) -> bool {
        let shown = |change: &Change| !change.places.is_empty();
        self.reader_shows_document()
            && (self.unread_elsewhere()
                || self
                    .open_changes()
                    .is_some_and(|(_, marked, _)| marked.changes.iter().any(shown)))
    }

    /// Whether anything in the open folder is unread.
    pub(in crate::app) fn any_unread(&self) -> bool {
        !self.changes.dots.is_empty()
    }

    /// Whether another document than the open one is unread.
    pub(in crate::app) fn unread_elsewhere(&self) -> bool {
        self.next_unread(1).is_some()
    }

    /// The next document with something new, in the sidebar's order, without
    /// the open one.
    fn next_unread(&self, dir: i8) -> Option<&Path> {
        let unread = &self.changes.unread;
        let (before, after) = unread.split_at(self.changes.here.min(unread.len()));
        let other = |path: &&PathBuf| Some(*path) != self.file.as_ref();
        let next = if dir > 0 {
            after.iter().chain(before).find(other)
        } else {
            before.iter().rev().chain(after.iter().rev()).find(other)
        };
        next.map(PathBuf::as_path)
    }

    /// The pill, while there is something to go on to.
    pub(super) fn pill(&self) -> Option<Pill<'_>> {
        let open = self.changes.open.as_ref().filter(|open| {
            self.file.as_ref() == Some(&open.path) && self.reader_shows_document()
        })?;
        let next = self.next_unread(1);
        let lingers = open.resting.is_some() || open.walked && next.is_some();
        let (changes, unread) = match &open.known {
            Reading::Unknown => return None,
            Reading::Whole(_) => (0, self.changes.dots.contains_key(&open.path)),
            Reading::Marked(marked) => {
                let placed = |change: &&Change| !change.places.is_empty();
                (
                    marked.changes.iter().filter(placed).count(),
                    marked.unread() > 0,
                )
            }
        };
        if !(unread || lingers || open.current.is_some()) {
            return None;
        }
        if changes == 0 {
            // No mark says what is new.
            let hidden = open
                .marked()
                .is_some_and(|marked| !marked.changes.is_empty());
            let label = match open.news {
                _ if hidden => "Only hidden text changed",
                Some(Unseen::New) => "New file",
                Some(Unseen::Changed) => "Changed file",
                None => return None,
            };
            return Some(Pill {
                label: label.into(),
                steps: false,
                more: false,
                next,
            });
        }
        let (_, marked, rd) = self.open_changes()?;
        let placed = (0..marked.changes.len()).filter(|k| !marked.changes[*k].places.is_empty());
        let at = open
            .current
            .and_then(|k| placed.clone().position(|p| p == k));
        let in_view = rd.view.changes_in_view();
        let out_of_sight = |k: usize| {
            // A mark on a folded heading is none of its places.
            let places = marked.changes[k].places.len();
            let here = |(shown, nth): &(usize, usize)| *shown == k && *nth < places;
            !in_view.iter().any(here)
        };
        Some(Pill {
            label: match (at, changes) {
                (Some(at), n) => format!("{} of {n}", at + 1),
                (None, 1) => "1 change".into(),
                (None, n) => format!("{n} changes"),
            },
            steps: true,
            more: placed
                .clone()
                .any(|k| !marked.changes[k].read && out_of_sight(k)),
            next: next.filter(|_| !unread),
        })
    }

    pub(super) fn go_to_change(&mut self, k: usize) -> Task<Message> {
        let Some((_, marked, rd)) = self.open_changes() else {
            return Task::none();
        };
        let Some(place) = marked.changes[k].places.first() else {
            return Task::none();
        };
        let (row, part) = (place.row, place.part.clone());
        let entry = rd.entry_of_row(row);
        if let Some(entry) = entry {
            self.unfold_to_reveal(entry);
        }
        self.rich_after_update();
        self.smooth_scroll.stop();
        // The place read last does not come back over this.
        self.body_restore = None;
        self.history.arriving = None;
        let spot = match part {
            ChangePart::Lines(bytes) => HeldSpot::Byte(bytes.start),
            ChangePart::AboveLine(byte) => HeldSpot::Byte(byte),
            _ => HeldSpot::Start,
        };
        match entry.and_then(|entry| self.ast.get(entry)) {
            Some((block, _)) => {
                let jump = scroll_tasks::Jump {
                    block: *block,
                    spot: Spot::Start,
                    landing: Landing::Center,
                };
                self.rich_slide_to(row, spot, HeldAt::Center, jump);
            }
            None => {
                if let Some(rd) = self.rich.doc.as_ref() {
                    rd.view.hold(row, spot, HeldAt::Center);
                }
            }
        }
        self.set_current_change(Some(k));
        Task::batch([self.checkpoint_active_tab(), self.update_outline_spy(true)])
    }

    fn set_current_change(&mut self, current: Option<usize>) {
        if let Some(open) = self.changes.open.as_mut() {
            open.current = current;
            open.card &= current.is_some();
        }
        if let Some(rd) = self.rich.doc.as_ref() {
            rd.view.set_current_change(current);
        }
    }

    /// The change jumped to stays the current one until the reader moves on.
    pub(super) fn drop_left_change(&mut self) {
        let left = self.open_changes().is_some_and(|(open, _, rd)| {
            open.current
                .is_some_and(|k| !rd.view.is_held() && rd.view.change_box(k).is_none())
        });
        if left {
            self.set_current_change(None);
        }
    }

    /// `b`: what the current change said before, or the first on screen.
    pub(super) fn show_before(&mut self) -> Task<Message> {
        let change = self.open_changes().and_then(|(open, marked, rd)| {
            let first = || {
                let mut on_screen = rd.view.changes_in_view().into_iter().map(|(k, _)| k);
                on_screen.find(|k| marked.opens(*k))
            };
            let k = open.current.or_else(first)?;
            Some((k, marked.opens(k)))
        });
        match change {
            Some((k, true)) => {
                self.toggle_card(k);
                Task::none()
            }
            Some((_, false)) => self.show_toast("This is new. Nothing was here before.".into()),
            None => self.show_toast("No change on screen".into()),
        }
    }

    fn toggle_card(&mut self, k: usize) {
        let open = self.changes.open.as_ref();
        let shown = open.is_some_and(|open| open.card && open.current == Some(k));
        self.set_current_change(Some(k));
        if let Some(open) = self.changes.open.as_mut() {
            open.card = !shown;
        }
    }

    /// Esc: the card goes first, then the reader is done with this change.
    /// Returns whether there was something to leave.
    pub(super) fn leave_change(&mut self) -> bool {
        let Some(open) = self.changes.open.as_mut() else {
            return false;
        };
        if std::mem::take(&mut open.card) {
            return true;
        }
        let had = std::mem::take(&mut open.walked) || open.current.is_some();
        open.resting = None;
        self.set_current_change(None);
        had
    }

    /// What the reader does in the document: a click on a mark opens its card,
    /// a click elsewhere and an edit close it. Returns whether that was all.
    pub(in crate::app) fn change_action(&mut self, action: &Action) -> bool {
        match action {
            Action::Change(k) => {
                self.toggle_card(*k);
                return true;
            }
            Action::Escape => {
                let card = self.changes.open.as_ref().is_some_and(|open| open.card);
                return card && self.leave_change();
            }
            Action::Press { .. } | Action::RightPress { .. } | Action::Edit(_) => {
                if let Some(open) = self.changes.open.as_mut() {
                    open.card = false;
                }
            }
            _ => {}
        }
        false
    }

    /// Whether the reader is going through the changes, for Esc to end that.
    pub(in crate::app) fn change_shown(&self) -> bool {
        let open = self.changes.open.as_ref();
        open.is_some_and(|open| open.current.is_some() || open.walked)
            && self.reader_shows_document()
    }

    pub(super) fn copy_before(&mut self) -> Task<Message> {
        let text = self
            .open_changes()
            .and_then(|(open, marked, _)| marked.source_before(open.current?));
        match text {
            Some(text) => Task::batch([
                iced::clipboard::write(text),
                self.show_toast("Copied the earlier text".into()),
            ]),
            None => Task::none(),
        }
    }

    /// The last change was read: the pill goes after a while.
    pub(super) fn rest(&mut self) -> Task<Message> {
        let Some(open) = self.changes.open.as_mut() else {
            return Task::none();
        };
        self.changes.rests += 1;
        let rest = self.changes.rests;
        open.resting = Some(rest);
        Task::perform(async { tokio::time::sleep(REST).await }, move |()| {
            Message::Changes(ChangesMessage::Rested(rest))
        })
    }

    /// Everything in `path`, a file or a folder, counts as read.
    pub(super) fn mark_read(&mut self, path: &Path) -> Task<Message> {
        let open = self.changes.open.as_ref();
        let open = open.filter(|open| open.path.starts_with(path));
        let marks = open.is_some_and(|open| open.marked().is_some_and(|m| m.unread() > 0));
        let open = open.map(|open| open.path.clone());
        let dots = self.changes.dots.keys();
        let mut files: Vec<PathBuf> = dots.filter(|f| f.starts_with(path)).cloned().collect();
        let all = files.len();
        files.retain(|file| Some(file) != open.as_ref());
        let count = files.len() + usize::from(marks || files.len() < all);
        if open.is_some() {
            self.mark_open_read();
        }
        if !files.is_empty() {
            self.changes.seen.adopt(files.iter().map(PathBuf::as_path));
            self.look_at_folder();
        }
        match count {
            0 => self.show_toast("Nothing new to read".into()),
            1 => Task::none(),
            n => self.show_toast(format!("Marked {n} files as read")),
        }
    }

    pub(super) fn mark_open_read(&mut self) {
        let Some(open) = self.changes.open.as_mut() else {
            return;
        };
        open.resting = None;
        let rd = self.rich.doc.as_ref().filter(|rd| rd.path == open.path);
        match &mut open.known {
            Reading::Marked(marked) if open.asked.is_none() => {
                for (k, change) in marked.changes.iter_mut().enumerate() {
                    change.read = true;
                    if let Some(rd) = rd {
                        rd.view.set_change_read(k);
                    }
                }
            }
            known => {
                // Not compared yet, and no need to.
                open.asked = None;
                if self.view_only.is_none() {
                    *known = Reading::Marked(Marked::read(&self.saved_source));
                }
                if let Some(rd) = rd {
                    rd.view.set_changes(Vec::new(), Vec::new());
                }
            }
        }
        self.set_current_change(None);
        self.note_read();
    }

    /// The switch in Settings. Off forgets everything that was read; on
    /// starts from what is there now.
    pub(super) fn toggle_changes(&mut self) -> Task<Message> {
        self.prefs.show_changes = !self.prefs.show_changes;
        self.save_prefs();
        self.changes.open = None;
        if self.prefs.show_changes {
            self.look_at_folder();
            let text = self.saved_source.clone();
            self.document_loaded(None, text);
            return self.show_toast("Change marks on".into());
        }
        if let Some(rd) = self.rich.doc.as_ref() {
            rd.view.set_changes(Vec::new(), Vec::new());
        }
        let forget = self.forget_seen();
        Task::batch([forget, self.show_toast("Change marks off".into())])
    }

    /// Opens the records in `root`. With the marks off there are none, unless
    /// the run before ended too soon to remove them.
    pub(in crate::app) fn open_seen(&mut self, root: Option<PathBuf>) -> Task<Message> {
        self.changes.seen = Seen::at(root);
        if self.prefs.show_changes {
            Task::none()
        } else {
            self.forget_seen()
        }
    }

    /// Starts with nothing read. The task removes what is on disk.
    fn forget_seen(&mut self) -> Task<Message> {
        let seen = self.changes.seen.renew();
        self.changes.saved = self.changes.seen.revision();
        self.changes.dots_of = None;
        Task::perform(
            async move {
                let _ = tokio::task::spawn_blocking(move || seen.clear()).await;
            },
            |()| Message::Noop,
        )
    }
}

impl Marked {
    /// Whether change `k` had a text before that a card can show.
    pub(super) fn opens(&self, k: usize) -> bool {
        !self.changes[k].before.is_empty() || !self.hunks[k].old.is_empty()
    }

    /// The Markdown change `k` replaced, if rmdv kept it.
    pub(super) fn source_before(&self, k: usize) -> Option<String> {
        let text = self.base.text.as_deref()?;
        let bytes = Lines::of(text).bytes(&self.hunks[k].old)?;
        Some(text[bytes].to_string())
    }
}
