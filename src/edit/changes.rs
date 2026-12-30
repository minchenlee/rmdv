//! Marks for what changed in the document: a bar in the left margin beside
//! each new or changed passage, a short dash where something was removed, and
//! a tint on the new words. They take no room, so nothing moves when they
//! come and go.
//!
//! The owner says which rows changed ([`View::set_changes`]); a click on a
//! mark comes back as [`super::Action::Change`].

use super::rows::{RowContent, RowKey, RowSpec};
use super::surface::run_rects;
use super::text_layout::{self, Shaped};
use super::view::{Inner, View};
use iced::{Point, Rectangle, Size};
use std::collections::HashMap;
use std::ops::Range;

/// Width of a bar, and how far left of the column it starts. The drag handle
/// has its place between the two.
const BAR_W: f32 = 3.0;
const BAR_LEFT: f32 = 28.0;
/// A bar under the pointer or of the change jumped to.
const BAR_W_HOT: f32 = 5.0;
/// The dash for removed text.
const DASH: Size = Size::new(11.0, 3.0);
/// How far beside a mark a click still counts.
const REACH: f32 = 5.0;

/// One row's part in a change.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChangeMark {
    pub key: RowKey,
    pub part: ChangePart,
    /// Which change it belongs to, and which of its marks this is.
    /// Neighboring rows of one change share a bar.
    pub change: usize,
    pub nth: usize,
    /// Read already: a calmer color.
    pub read: bool,
    /// A click has something to show.
    pub opens: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ChangePart {
    /// The whole row.
    Row,
    /// The lines (in a table: the table's rows) that hold these bytes.
    Lines(Range<usize>),
    /// Something was removed above the row.
    Above,
    /// Something was removed below it, at the end of the document.
    Below,
    /// Something was removed above the line that holds this byte.
    AboveLine(usize),
}

impl ChangePart {
    pub fn removed(&self) -> bool {
        matches!(self, Self::Above | Self::Below | Self::AboveLine(_))
    }
}

/// The marks of a [`View`], by row.
#[derive(Default)]
pub(super) struct Changes {
    marks: HashMap<RowKey, Vec<ChangeMark>>,
    /// Marks on a folded heading, for the rows under it.
    folded: HashMap<RowKey, Vec<ChangeMark>>,
    /// The new words, as bytes of the row's text.
    words: HashMap<RowKey, Vec<Range<usize>>>,
    current: Option<usize>,
}

/// A bar or a dash as it is drawn, in document coordinates.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Drawn {
    pub change: usize,
    pub top: f32,
    pub bottom: f32,
    pub removed: bool,
    pub read: bool,
    pub opens: bool,
}

impl Changes {
    pub fn words(&self, key: RowKey) -> &[Range<usize>] {
        self.words.get(&key).map_or(&[], Vec::as_slice)
    }

    pub fn current(&self) -> Option<usize> {
        self.current
    }

    fn of_row(&self, key: RowKey) -> impl Iterator<Item = &ChangeMark> {
        let own = self.marks.get(&key).into_iter().flatten();
        own.chain(self.folded.get(&key).into_iter().flatten())
    }

    /// A row was replaced: what was typed in it moves the marks behind it,
    /// and takes no tint.
    pub fn row_changed(&mut self, old: &RowSpec, new: &RowSpec) {
        let marks = self.marks.get_mut(&new.key);
        let words = self.words.get_mut(&new.key);
        if marks.is_none() && words.is_none() {
            return;
        }
        let (RowContent::Text { text: old, .. }, RowContent::Text { text: new, .. }) =
            (&old.content, &new.content)
        else {
            return;
        };
        let (a, b) = (old.as_bytes(), new.as_bytes());
        let same =
            |pairs: &mut dyn Iterator<Item = (&u8, &u8)>| pairs.take_while(|(x, y)| x == y).count();
        let from = same(&mut a.iter().zip(b));
        let tail = same(&mut a[from..].iter().rev().zip(b[from..].iter().rev()));
        let (to, to_now) = (a.len() - tail, b.len() - tail);
        let start = |at: usize| match at {
            at if at >= to => at - to + to_now,
            at => at.min(from),
        };
        let end = |at: usize| match at {
            at if at <= from => at,
            at => at.max(to) - to + to_now,
        };
        for mark in marks.into_iter().flatten() {
            match &mut mark.part {
                ChangePart::Lines(bytes) => *bytes = start(bytes.start)..end(bytes.end),
                ChangePart::AboveLine(byte) => *byte = start(*byte),
                ChangePart::Row | ChangePart::Above | ChangePart::Below => {}
            }
        }
        if let Some(words) = words {
            for range in words.iter_mut() {
                *range = start(range.start)..end(range.end);
            }
            words.retain(|r| {
                r.start < r.end && new.is_char_boundary(r.start) && new.is_char_boundary(r.end)
            });
        }
    }
}

impl Inner {
    /// The rows on screen that have a mark, and one row above them.
    fn marks_on_screen(&self) -> impl Iterator<Item = (usize, &ChangeMark)> {
        let bottom = self.scroll + self.size.height;
        let first = if self.changes.marks.is_empty() {
            self.rows.len()
        } else {
            self.rows
                .partition_point(|r| r.top + r.height < self.scroll)
                .saturating_sub(1)
        };
        self.rows
            .iter()
            .enumerate()
            .skip(first)
            .take_while(move |(_, row)| row.top - row.gap <= bottom)
            .flat_map(|(i, row)| {
                let marks = self.changes.of_row(row.spec.key);
                marks.map(move |mark| (i, mark))
            })
    }

    /// The marks on screen as they are drawn, from top to bottom.
    pub(super) fn drawn_changes(&self) -> Vec<Drawn> {
        let mut out: Vec<Drawn> = Vec::new();
        // The row the last bar ends with, if it reaches that row's end.
        let mut open_at = None;
        for (i, mark) in self.marks_on_screen() {
            let Some((top, bottom)) = self.change_span(i, &mark.part) else {
                continue;
            };
            let frame = self.row_frame(i);
            let removed = mark.part.removed();
            let joins = !removed
                && top <= frame.0 + 0.5
                && open_at == Some(i.wrapping_sub(1))
                && out
                    .last()
                    .is_some_and(|last| last.change == mark.change && !last.removed);
            match out.last_mut() {
                Some(last) if joins => last.bottom = bottom,
                _ => out.push(Drawn {
                    change: mark.change,
                    top,
                    bottom,
                    removed,
                    read: mark.read,
                    opens: mark.opens,
                }),
            }
            if !removed {
                open_at = (bottom >= frame.1 - 0.5).then_some(i);
            }
        }
        out
    }

    /// Top and bottom of row `i` with its box.
    fn row_frame(&self, i: usize) -> (f32, f32) {
        match self.code_box(i) {
            Some(b) => (b.y, b.y + b.height),
            None => (self.rows[i].top, self.rows[i].top + self.rows[i].height),
        }
    }

    /// The stretch `part` of row `i` covers, in document coordinates; top and
    /// bottom are the same where something was removed. `None` until the row
    /// is laid out.
    fn change_span(&self, i: usize, part: &ChangePart) -> Option<(f32, f32)> {
        let row = &self.rows[i];
        if !row.measured {
            return None;
        }
        let frame = self.row_frame(i);
        let at = |y: f32| Some((y, y));
        let shaped = row.shaped.as_ref();
        match part {
            ChangePart::Row => Some(frame),
            ChangePart::Above => at(match i.checked_sub(1) {
                Some(before) => (self.row_frame(before).1 + frame.0) / 2.0,
                None => frame.0 - 6.0,
            }),
            ChangePart::Below => at(frame.1 + 6.0),
            ChangePart::Lines(bytes) => {
                let (top, end) = line_span(shaped?, bytes.clone()).unwrap_or((0.0, row.height));
                let full = top <= 0.5 && end >= row.height - 0.5;
                Some(if full {
                    frame
                } else {
                    (row.top + top, row.top + end)
                })
            }
            ChangePart::AboveLine(byte) => {
                let (top, _) = line_span(shaped?, *byte..*byte + 1)?;
                at(row.top + top)
            }
        }
    }

    fn change_x(&self) -> f32 {
        (self.column_x - BAR_LEFT).max(2.0)
    }

    /// Where a mark is drawn, in widget coordinates.
    pub(super) fn change_rect(&self, drawn: &Drawn, hot: bool) -> Rectangle {
        let x = self.change_x();
        if drawn.removed {
            let grow = if hot { 1.0 } else { 0.0 };
            return Rectangle::new(
                Point::new(
                    x - 2.0 - grow,
                    drawn.top - self.scroll - DASH.height / 2.0 - grow / 2.0,
                ),
                Size::new(DASH.width + 2.0 * grow, DASH.height + grow),
            );
        }
        let w = if hot { BAR_W_HOT } else { BAR_W };
        Rectangle::new(
            Point::new(x - (w - BAR_W) / 2.0, drawn.top - self.scroll),
            Size::new(w, drawn.bottom - drawn.top),
        )
    }

    /// The change whose mark is under widget point `p` and opens on a click.
    pub(super) fn change_at(&self, p: Point) -> Option<usize> {
        let x = self.change_x();
        if self.changes.marks.is_empty() || p.x < x - REACH - 2.0 || p.x > x + BAR_W + REACH {
            return None;
        }
        self.drawn_changes()
            .into_iter()
            .filter(|drawn| drawn.opens)
            .find(|drawn| self.change_rect(drawn, false).expand(REACH).contains(p))
            .map(|drawn| drawn.change)
    }
}

/// Top and bottom of the lines that hold `bytes`, relative to the row. In a
/// table: of the table's rows. `None` when no glyph is there.
fn line_span(shaped: &Shaped, bytes: Range<usize>) -> Option<(f32, f32)> {
    let mut span: Option<(f32, f32)> = None;
    let mut add = |top: f32, bottom: f32| {
        let (a, b) = span.unwrap_or((top, bottom));
        span = Some((a.min(top), b.max(bottom)));
    };
    if let Some(grid) = &shaped.grid {
        for cell in &shaped.cells {
            if cell.start <= bytes.end && bytes.start <= cell.start + cell.len {
                let above: f32 = grid.rows[..cell.row]
                    .iter()
                    .map(|h| h + text_layout::TABLE_RULE)
                    .sum();
                add(above, above + grid.rows[cell.row]);
            }
        }
    } else {
        for r in run_rects(shaped, bytes.start, bytes.end) {
            add(r.y, r.y + r.height);
        }
    }
    span
}

impl View {
    /// Shows these marks, and a tint on these words. A row not in the view
    /// has none.
    pub fn set_changes(&self, marks: Vec<ChangeMark>, words: Vec<(RowKey, Range<usize>)>) {
        let changes = &mut self.0.borrow_mut().changes;
        *changes = Changes::default();
        for mark in marks {
            changes.marks.entry(mark.key).or_default().push(mark);
        }
        for (key, range) in words {
            changes.words.entry(key).or_default().push(range);
        }
    }

    #[cfg(test)]
    pub(crate) fn marked_rows(&self) -> Vec<RowKey> {
        let changes = &self.0.borrow().changes;
        changes
            .marks
            .keys()
            .chain(changes.folded.keys())
            .copied()
            .collect()
    }

    /// Marks on folded headings for the changes under them, in place of the
    /// ones before.
    pub fn set_folded_changes(&self, marks: Vec<ChangeMark>) {
        let changes = &mut self.0.borrow_mut().changes;
        changes.folded.clear();
        for mark in marks {
            changes.folded.entry(mark.key).or_default().push(mark);
        }
    }

    /// `change` was read: its marks turn calm.
    pub fn set_change_read(&self, change: usize) {
        let changes = &mut self.0.borrow_mut().changes;
        let marks = changes
            .marks
            .values_mut()
            .chain(changes.folded.values_mut());
        for mark in marks.flatten().filter(|mark| mark.change == change) {
            mark.read = true;
        }
    }

    /// The change jumped to, or whose old text shows: its bar is wider.
    pub fn set_current_change(&self, change: Option<usize>) {
        self.0.borrow_mut().changes.current = change;
    }

    /// The marks whose text can be read now, as (change, which of its marks):
    /// all of it is on screen, or it fills half of the view.
    pub fn changes_in_view(&self) -> Vec<(usize, usize)> {
        let inner = self.0.borrow();
        let (from, to) = (inner.scroll, inner.scroll + inner.size.height);
        let mut out = Vec::new();
        for (i, mark) in inner.marks_on_screen() {
            let Some((top, bottom)) = inner.change_span(i, &mark.part) else {
                continue;
            };
            let seen = bottom.min(to) - top.max(from);
            if (top >= from - 1.0 && bottom <= to + 1.0) || seen >= inner.size.height / 2.0 {
                out.push((mark.change, mark.nth));
            }
        }
        out
    }

    /// Where a mark starts in the document. In a row that is not laid out
    /// yet: where the row starts.
    pub fn change_top(&self, key: RowKey, part: &ChangePart) -> Option<f32> {
        let inner = self.0.borrow();
        let i = inner.find(key)?;
        let span = inner.change_span(i, part);
        Some(span.map_or(inner.rows[i].top, |(top, _)| top))
    }

    /// The marks of `change` on screen as one box beside the text, in widget
    /// coordinates.
    pub fn change_box(&self, change: usize) -> Option<Rectangle> {
        let inner = self.0.borrow();
        inner
            .drawn_changes()
            .iter()
            .filter(|drawn| drawn.change == change)
            .map(|drawn| inner.change_rect(drawn, false))
            .reduce(|a, b| a.union(&b))
    }
}

#[cfg(test)]
mod tests {
    use super::super::rows::{Lead, Level, Marker, TextRole};
    use super::super::SurfaceStyle;
    use super::*;
    use crate::theme::{Palette, Typography};
    use iced::Padding;

    const VIEW: Size = Size::new(900.0, 600.0);

    fn view(rows: Vec<RowSpec>) -> View {
        let style = SurfaceStyle::of(&Palette::ONE_LIGHT, &Typography::DEFAULT);
        let view = View::new(rows, style).with_column(700.0, Padding::from([40, 32]));
        view.set_size(VIEW);
        view
    }

    fn para(key: RowKey, text: &str) -> RowSpec {
        RowSpec::text(key, TextRole::Paragraph, text)
    }

    fn mark(change: usize, nth: usize, key: RowKey, part: ChangePart) -> ChangeMark {
        ChangeMark {
            key,
            part,
            change,
            nth,
            read: false,
            opens: true,
        }
    }

    fn drawn(view: &View) -> Vec<Drawn> {
        view.0.borrow().drawn_changes()
    }

    #[test]
    fn neighboring_rows_of_one_change_share_a_bar() {
        let view = view((1..=5).map(|k| para(k, "Some text.")).collect());
        let row = |change, nth, key| mark(change, nth, key, ChangePart::Row);
        view.set_changes(vec![row(0, 0, 1), row(0, 1, 2), row(1, 0, 3)], vec![]);
        let bars = drawn(&view);
        assert_eq!(bars.len(), 2, "{bars:?}");
        let extent = |key| view.row_extent(key).unwrap();
        let (top, height) = extent(1);
        assert_eq!((bars[0].change, bars[0].top), (0, top));
        assert!(bars[0].bottom > top + height, "it covers the gap: {bars:?}");
        assert_eq!(bars[1].top, extent(3).0, "another change, another bar");

        // Not across a row that did not change.
        view.set_changes(vec![row(0, 0, 1), row(0, 1, 3)], vec![]);
        assert_eq!(drawn(&view).len(), 2);
    }

    #[test]
    fn only_the_changed_lines_of_a_listing_and_a_table_are_marked() {
        let table = RowSpec {
            key: 2,
            levels: Vec::new(),
            lead: Lead::Block,
            title: None,
            content: RowContent::Text {
                role: TextRole::Table { cols: 2 },
                text: "a\tb\tone\t1\ttwo\t2".into(),
                runs: vec![(17, Default::default())],
                breaks: Vec::new(),
                aligns: Vec::new(),
            },
        };
        let view = view(vec![
            RowSpec::text(1, TextRole::Code, "one\ntwo\nthree\nfour"),
            table,
        ]);
        view.set_changes(
            vec![
                mark(0, 0, 1, ChangePart::Lines(4..13)),
                mark(1, 0, 1, ChangePart::AboveLine(14)),
                mark(2, 0, 2, ChangePart::Lines(12..17)),
            ],
            vec![],
        );
        let bars = drawn(&view);
        let (code, code_h) = view.row_extent(1).unwrap();
        let line = code_h / 4.0;
        let near = |a: f32, b: f32| (a - b).abs() < 1.0;
        assert!(near(bars[0].top, code + line), "{bars:?}");
        assert!(near(bars[0].bottom, code + 3.0 * line), "{bars:?}");
        assert!(bars[1].removed && near(bars[1].top, code + 3.0 * line));
        let (table, table_h) = view.row_extent(2).unwrap();
        assert!(bars[2].top > table + table_h / 2.0, "{bars:?}");
        assert!(near(bars[2].bottom, table + table_h), "{bars:?}");
    }

    #[test]
    fn a_dash_stands_between_the_rows_where_text_was_removed() {
        let view = view((1..=3).map(|k| para(k, "Some text.")).collect());
        let marks = vec![
            mark(0, 0, 1, ChangePart::Above),
            mark(1, 0, 2, ChangePart::Above),
            mark(2, 0, 3, ChangePart::Below),
        ];
        view.set_changes(marks, vec![]);
        let at: Vec<f32> = drawn(&view).iter().map(|d| d.top).collect();
        let extent = |key| view.row_extent(key).unwrap();
        assert!(at[0] < extent(1).0);
        assert!(at[1] > extent(1).0 + extent(1).1 && at[1] < extent(2).0);
        assert!(at[2] > extent(3).0 + extent(3).1);
    }

    #[test]
    fn a_mark_opens_under_the_pointer_and_leaves_the_drag_handle_its_place() {
        let item = |key, text: &str| RowSpec {
            levels: vec![Level::Item {
                marker: Some(Marker::Bullet),
                digits: 0,
            }],
            ..para(key, text)
        };
        let view = view(vec![item(1, "One"), item(2, "Two"), para(3, "Three")]);
        let new = ChangeMark {
            opens: false,
            ..mark(1, 0, 3, ChangePart::Row)
        };
        view.set_changes(vec![mark(0, 0, 2, ChangePart::Row), new], vec![]);
        let at = |x: f32, key: RowKey| {
            let (top, height) = view.row_extent(key).unwrap();
            view.0
                .borrow()
                .change_at(Point::new(view.column_x() + x, top + height / 2.0))
        };
        assert_eq!(at(-26.0, 2), Some(0));
        assert_eq!(at(-26.0, 1), None, "beside a row that did not change");
        assert_eq!(at(-26.0, 3), None, "new text has nothing to open");
        let handle = view.row_handle_rect(2).unwrap();
        assert_eq!(at(handle.x - view.column_x() + 1.0, 2), None);
        assert_eq!(at(4.0, 2), None, "in the text");
    }

    #[test]
    fn marks_keep_their_place_while_the_row_is_edited() {
        let view = view(vec![
            para(1, "Ship on Friday, not before."),
            RowSpec::text(2, TextRole::Code, "one\ntwo\nthree"),
        ]);
        let marks = vec![
            mark(0, 0, 1, ChangePart::Row),
            mark(1, 0, 2, ChangePart::Lines(4..7)),
            mark(2, 0, 2, ChangePart::AboveLine(8)),
        ];
        view.set_changes(marks, vec![(1, 8..14)]);
        let tinted = |text: &str| -> Vec<String> {
            view.0
                .borrow()
                .changes
                .words(1)
                .iter()
                .map(|r| text[r.clone()].to_string())
                .collect()
        };
        // Before, right before, inside, right behind, and over the new word.
        for (text, tint) in [
            ("We ship on Friday, not before.", "Friday"),
            ("We ship on 週五 Friday, not before.", "Friday"),
            ("We ship on 週五 Fri-day, not before.", "Fri-day"),
            ("We ship on 週五 Fri-day only, not before.", "Fri-day"),
        ] {
            view.replace(1, para(1, text));
            assert_eq!(tinted(text), [tint], "{text}");
        }
        view.replace(1, para(1, "We ship, not before."));
        assert_eq!(tinted("We ship, not before."), [""; 0]);

        view.replace(2, RowSpec::text(2, TextRole::Code, "zero\none\ntwo\nthree"));
        let parts: Vec<_> = view.0.borrow().changes.marks[&2]
            .iter()
            .map(|m| m.part.clone())
            .collect();
        assert_eq!(
            parts,
            [ChangePart::Lines(9..12), ChangePart::AboveLine(13)],
            "a line above moves them"
        );
    }

    #[test]
    fn a_change_is_in_view_when_it_can_be_read() {
        let long = "A line of a long listing\n".repeat(120);
        let mut rows: Vec<_> = (1..=30).map(|k| para(k, "Some text.")).collect();
        rows.push(RowSpec::text(31, TextRole::Code, long.trim_end()));
        let view = view(rows);
        view.set_changes(
            vec![
                mark(0, 0, 1, ChangePart::Row),
                mark(0, 1, 30, ChangePart::Row),
                mark(1, 0, 31, ChangePart::Row),
            ],
            vec![],
        );
        assert_eq!(view.changes_in_view(), [(0, 0)]);
        let (top, height) = view.row_extent(31).unwrap();
        assert!(height > VIEW.height);
        view.scroll_to(top - VIEW.height * 0.8);
        assert_eq!(
            view.changes_in_view(),
            [(0, 1)],
            "too little of the listing"
        );
        let (top, _) = view.row_extent(31).unwrap();
        view.scroll_to(top - VIEW.height * 0.3);
        assert!(view.changes_in_view().contains(&(1, 0)));
    }
}
