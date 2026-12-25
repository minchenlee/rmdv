//! Undo and redo for the source editor, one entry per edit action.
//!
//! An entry holds only the lines an edit touched, so a key press costs the
//! same in a 2 MB note as in a short one: nothing here reads the rest of the
//! document. [`EditHistory::edit`] runs an edit and records it; an edit
//! changes nothing outside the selected lines and their direct neighbours
//! (Backspace at a line start joins the line above, Delete at a line end the
//! line below), and those are the lines it keeps.

use iced::widget::text_editor::{Action, Content, Cursor, Edit, LineEnding, Position};
use std::collections::VecDeque;
use std::sync::Arc;

/// Edits kept for undo.
const MAX_ENTRIES: usize = 200;

/// The lines `first..first + count` replace `text` (lines joined by their
/// endings, without the last one).
#[derive(Debug, Clone, PartialEq, Eq)]
struct Splice {
    first: usize,
    count: usize,
    text: String,
}

#[derive(Debug, Default)]
pub struct EditHistory {
    undo: VecDeque<Splice>,
    redo: Vec<Splice>,
    /// Bytes of the editor's text, once counted.
    len: Option<usize>,
}

impl EditHistory {
    /// Run the edit `action` on `ed` and keep what undoes it.
    pub fn edit(&mut self, ed: &mut Content, action: Action) {
        let total = ed.line_count();
        let cursor = ed.cursor();
        let caret = cursor.position.line;
        let anchor = cursor.selection.map_or(caret, |s| s.line);
        let first = caret.min(anchor).saturating_sub(1);
        // Lines below the ones kept: the edit leaves them alone.
        let below = total.saturating_sub(caret.max(anchor) + 2);
        let before = lines_text(ed, first, total - below - first);
        let len = self.len.unwrap_or_else(|| text_len(ed));

        ed.perform(action);

        let count = ed.line_count().saturating_sub(below + first);
        let after = lines_text(ed, first, count);
        self.len = Some(len + after.len() - before.len());
        if after != before {
            self.record(Splice {
                first,
                count,
                text: before,
            });
        }
    }

    /// Record that `ed`, which held `before`, was given another text whole.
    pub fn replaced(&mut self, ed: &Content, before: String) {
        self.len = None;
        self.record(Splice {
            first: 0,
            count: ed.line_count(),
            text: before,
        });
    }

    /// The editor was given another text whole, by something with an undo
    /// of its own: nothing to record here.
    pub fn text_replaced(&mut self) {
        self.len = None;
    }

    fn record(&mut self, splice: Splice) {
        if self.undo.len() == MAX_ENTRIES {
            self.undo.pop_front();
        }
        self.undo.push_back(splice);
        self.redo.clear();
    }

    /// Take back the last edit. Returns whether there was one.
    pub fn undo(&mut self, ed: &mut Content) -> bool {
        let Some(splice) = self.undo.pop_back() else {
            return false;
        };
        let inverse = self.apply(ed, splice);
        self.redo.push(inverse);
        true
    }

    /// Make the last edit taken back again. Returns whether there was one.
    pub fn redo(&mut self, ed: &mut Content) -> bool {
        let Some(splice) = self.redo.pop() else {
            return false;
        };
        let inverse = self.apply(ed, splice);
        self.undo.push_back(inverse);
        true
    }

    /// Put `splice` into `ed`; returns the splice that takes it out again.
    fn apply(&mut self, ed: &mut Content, splice: Splice) -> Splice {
        let len = self.len.unwrap_or_else(|| text_len(ed));
        let total = ed.line_count();
        let now = lines_text(ed, splice.first, splice.count);
        replace_lines(ed, splice.first, splice.count, &now, &splice.text);
        self.len = Some(len + splice.text.len() - now.len());
        Splice {
            first: splice.first,
            count: ed.line_count() + splice.count - total,
            text: now,
        }
    }

    /// Whether the editor's text is other than `saved`. Reads the text only
    /// when the two have the same length.
    pub fn differs(&mut self, ed: &Content, saved: &str) -> bool {
        let len = *self.len.get_or_insert_with(|| text_len(ed));
        len != saved.len() || !text_is(ed, saved)
    }

    pub fn clear(&mut self) {
        *self = Self::default();
    }

    /// Edits that can be taken back.
    pub fn len(&self) -> usize {
        self.undo.len()
    }

    pub fn is_empty(&self) -> bool {
        self.undo.is_empty()
    }
}

/// What [`Content::text`] writes after a line that is not the last one.
pub(crate) fn ending(e: LineEnding) -> &'static str {
    match e {
        LineEnding::None => LineEnding::default().as_str(),
        e => e.as_str(),
    }
}

/// The text of `count` lines from `first`, as [`Content::text`] writes it,
/// without the ending of the last one.
fn lines_text(ed: &Content, first: usize, count: usize) -> String {
    let mut out = String::new();
    for index in first..first + count {
        let Some(line) = ed.line(index) else { break };
        out.push_str(&line.text);
        if index + 1 < first + count {
            out.push_str(ending(line.ending));
        }
    }
    out
}

/// `ed.text().len()`, without building the text.
fn text_len(ed: &Content) -> usize {
    let count = ed.line_count();
    ed.lines()
        .enumerate()
        .map(|(i, line)| {
            let end = if i + 1 < count {
                ending(line.ending).len()
            } else {
                0
            };
            line.text.len() + end
        })
        .sum()
}

/// `ed.text() == text`, without building the text.
fn text_is(ed: &Content, text: &str) -> bool {
    let count = ed.line_count();
    let mut rest = text;
    for (i, line) in ed.lines().enumerate() {
        let Some(after) = rest.strip_prefix(&*line.text) else {
            return false;
        };
        rest = after;
        if i + 1 < count {
            let Some(after) = rest.strip_prefix(ending(line.ending)) else {
                return false;
            };
            rest = after;
        }
    }
    rest.is_empty()
}

/// Where a caret at byte `at` of `current` belongs once the text has become
/// `target`: at the same text. Between two changes it follows its line, and
/// in a line that is gone it stays as near as it can.
pub fn follow(current: &str, target: &str, at: usize) -> usize {
    let (start, current_end, target_end) = changed_span(current, target);
    if at <= start {
        return at;
    }
    if at >= current_end {
        return at - current_end + target_end;
    }
    let line_start = |text: &str, at: usize| text[..at].rfind('\n').map_or(0, |i| i + 1);
    let line_end = |text: &str, at: usize| text[at..].find('\n').map_or(text.len(), |i| at + i);
    let from = line_start(current, at);
    let line = &current[from..line_end(current, at)];
    let near = at.min(target_end);
    let mut begins = line_start(target, start);
    let mut found: Option<usize> = None;
    if !line.is_empty() {
        for other in target[begins..line_end(target, target_end)].split('\n') {
            if other == line && found.is_none_or(|f| begins.abs_diff(from) < f.abs_diff(from)) {
                found = Some(begins);
            }
            begins += other.len() + 1;
        }
    }
    match found {
        Some(begins) => begins + (at - from),
        None => (0..=near)
            .rev()
            .find(|&i| target.is_char_boundary(i))
            .unwrap_or(0),
    }
}

/// Turn the whole of `ed` into `target`, as [`replace_lines`] does.
pub fn replace_text(ed: &mut Content, target: &str) {
    let current = ed.text();
    replace_lines(ed, 0, ed.line_count(), &current, target);
}

/// Turn `count` lines from `first`, which read `current`, into `target` by
/// replacing only the span that differs, the way an editor's own undo does.
/// Rebuilding the content would reset its scroll and put the cursor on the
/// first line; a splice keeps the view where it was and leaves the cursor at
/// the restored text.
fn replace_lines(ed: &mut Content, first: usize, count: usize, current: &str, target: &str) {
    let (start, current_end, target_end) = changed_span(current, target);
    let position = |text: &str, offset: usize| {
        let before = &text[..offset];
        Position {
            line: first + before.matches('\n').count(),
            column: offset - before.rfind('\n').map_or(0, |i| i + 1),
        }
    };
    let below = ed.line_count().saturating_sub(first + count);
    // Line endings other than `\n` do not map to (line, column) one to one.
    if !current.contains('\r') && !target.contains('\r') {
        let insert = &target[start..target_end];
        if start == current_end && insert.is_empty() {
            return;
        }
        // Always pass an anchor: `move_to` keeps any earlier selection when
        // given none, and an empty one replaces nothing.
        ed.move_to(Cursor {
            position: position(current, current_end),
            selection: Some(position(current, start)),
        });
        ed.perform(Action::Edit(if insert.is_empty() {
            Edit::Delete
        } else {
            Edit::Paste(Arc::new(insert.to_string()))
        }));
        let now = ed.line_count().saturating_sub(first + below);
        if lines_text(ed, first, now) == target {
            return;
        }
        // Not what was asked for: put it together from its parts.
        return rebuild(ed, first, now, target, position(target, target_end));
    }
    rebuild(ed, first, count, target, position(target, target_end));
}

/// Give `ed` a new content: its lines, `target` instead of `count` of them
/// from `first`, and the cursor at `cursor`.
fn rebuild(ed: &mut Content, first: usize, count: usize, target: &str, cursor: Position) {
    let total = ed.line_count();
    let mut text = lines_text(ed, 0, first);
    if let Some(line) = first.checked_sub(1).and_then(|i| ed.line(i)) {
        text.push_str(ending(line.ending));
    }
    text.push_str(target);
    if first + count < total {
        if let Some(line) = ed.line((first + count).saturating_sub(1)) {
            text.push_str(ending(line.ending));
        }
        text.push_str(&lines_text(ed, first + count, total - first - count));
    }
    *ed = crate::source_editor::content(&text);
    ed.move_to(Cursor {
        position: cursor,
        selection: None,
    });
}

/// Byte span where `a` and `b` differ: the shared prefix length, then where
/// the shared suffix starts in `a` and in `b`. Both ends sit on char
/// boundaries of both strings.
fn changed_span(a: &str, b: &str) -> (usize, usize, usize) {
    let mut start = a.bytes().zip(b.bytes()).take_while(|(x, y)| x == y).count();
    while !a.is_char_boundary(start) || !b.is_char_boundary(start) {
        start -= 1;
    }
    let max_suffix = (a.len() - start).min(b.len() - start);
    let mut suffix = a
        .bytes()
        .rev()
        .zip(b.bytes().rev())
        .take(max_suffix)
        .take_while(|(x, y)| x == y)
        .count();
    while !a.is_char_boundary(a.len() - suffix) || !b.is_char_boundary(b.len() - suffix) {
        suffix -= 1;
    }
    (start, a.len() - suffix, b.len() - suffix)
}

#[cfg(test)]
mod tests {
    use super::*;
    use iced::widget::text_editor::Motion;

    fn edited(ed: &mut Content, h: &mut EditHistory, edit: Edit) {
        h.edit(ed, Action::Edit(edit));
    }

    #[test]
    fn undo_and_redo_match_whole_text_snapshots_through_random_edits() {
        for source in [
            "one\ntwo\n\nthree 中文字 four\n  indented\nlast",
            "crlf\r\nlines\r\n\r\nhere\r\n",
            "",
            "one line",
        ] {
            let mut seed = 0x2545_f491_4f6c_dd1d_u64;
            let mut next = |n: usize| {
                seed ^= seed << 13;
                seed ^= seed >> 7;
                seed ^= seed << 17;
                (seed % n as u64) as usize
            };
            let mut ed = Content::with_text(source);
            let mut h = EditHistory::default();
            // The texts an undo should bring back, newest last.
            let mut before: Vec<String> = Vec::new();
            for step in 0..600 {
                let motion = [
                    Motion::Left,
                    Motion::Right,
                    Motion::Up,
                    Motion::Down,
                    Motion::Home,
                    Motion::End,
                    Motion::WordLeft,
                    Motion::DocumentEnd,
                ][next(8)];
                ed.perform(if next(3) == 0 {
                    Action::Select(motion)
                } else {
                    Action::Move(motion)
                });
                let text = ed.text();
                if next(6) == 0 {
                    if let Some(expected) = before.pop() {
                        assert!(h.undo(&mut ed));
                        assert_eq!(ed.text(), expected, "undo at step {step}");
                        assert!(h.redo(&mut ed));
                        assert_eq!(ed.text(), text, "redo at step {step}");
                        assert!(h.undo(&mut ed));
                        assert_eq!(ed.text(), expected, "undo again at step {step}");
                    }
                } else {
                    let edit = match next(9) {
                        0 => Edit::Enter,
                        1 => Edit::Backspace,
                        2 => Edit::Delete,
                        3 => Edit::Paste(Arc::new("pa\nste\n字".into())),
                        4 => Edit::Indent,
                        5 => Edit::Unindent,
                        6 => Edit::Insert('中'),
                        _ => Edit::Insert('x'),
                    };
                    edited(&mut ed, &mut h, edit);
                    if ed.text() != text {
                        before.push(text);
                        if before.len() > MAX_ENTRIES {
                            before.remove(0);
                        }
                    }
                }
                assert_eq!(h.len(), before.len(), "entries at step {step}");
                let now = ed.text();
                assert_eq!(h.len, h.len.map(|_| now.len()), "length at step {step}");
                assert!(!h.differs(&ed, &now));
                assert!(h.differs(&ed, &format!("{now}x")));
            }
        }
    }

    #[test]
    fn an_edit_that_changes_nothing_is_no_undo_step() {
        let mut ed = Content::with_text("a");
        let mut h = EditHistory::default();
        edited(&mut ed, &mut h, Edit::Backspace);
        assert!(h.is_empty());
        assert!(!h.undo(&mut ed));
        assert!(!h.redo(&mut ed));
    }

    #[test]
    fn a_new_edit_drops_what_could_be_redone_and_old_steps_run_out() {
        let mut ed = Content::with_text("");
        let mut h = EditHistory::default();
        for _ in 0..MAX_ENTRIES + 10 {
            edited(&mut ed, &mut h, Edit::Insert('a'));
        }
        assert_eq!(h.len(), MAX_ENTRIES);
        assert!(h.undo(&mut ed));
        edited(&mut ed, &mut h, Edit::Insert('b'));
        assert!(!h.redo(&mut ed));
        while h.undo(&mut ed) {}
        assert_eq!(ed.text(), "a".repeat(10));
    }

    #[test]
    fn a_text_replaced_whole_comes_back() {
        let mut ed = Content::with_text("mine\nhere");
        let mut h = EditHistory::default();
        edited(&mut ed, &mut h, Edit::Insert('x'));
        let mine = ed.text();
        replace_text(&mut ed, "theirs\n");
        h.replaced(&ed, mine.clone());
        assert!(!h.differs(&ed, "theirs\n"));
        assert!(h.undo(&mut ed));
        assert_eq!(ed.text(), mine);
        assert!(h.undo(&mut ed));
        assert_eq!(ed.text(), "mine\nhere");
    }

    #[test]
    fn replace_text_splices_inserts_deletes_and_replacements() {
        for (from, to) in [
            ("abc\ndef\n", "abc\nXdef\n"),
            ("abc\nXdef\n", "abc\ndef\n"),
            ("héllo wörld", "héllo wörld!"),
            ("一二三四", "一二X三四"),
            ("一二X三四", "一二三四"),
            ("aaa\nbbb\nccc", "aaa\nccc"),
            ("same", "same"),
            ("", "new\ntext"),
            ("old\ntext", ""),
            ("crlf\r\nline", "crlf\r\nline2"),
        ] {
            let mut ed = Content::with_text(from);
            replace_text(&mut ed, to);
            assert_eq!(ed.text(), to, "{from:?} -> {to:?}");
        }
        assert_eq!(changed_span("一二三", "一X二三"), (3, 3, 4));
        assert_eq!(changed_span("aa", "aaa"), (2, 2, 3));
    }
}
