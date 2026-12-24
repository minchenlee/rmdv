//! Filling the source editor without laying out the whole document, and
//! showing a place in it.
//!
//! `Content::with_text` shapes every line at once, because a new editor has
//! no height yet and so takes all of them to be in view; its first layout then
//! shapes them all again in the editor's font. [`content`] gives the empty
//! editor a size first and adds the text after, so only the lines on screen
//! are ever shaped, by the first frame. Opening a 1.7 MB note this way costs
//! milliseconds instead of most of a second.

use iced::advanced::layout;
use iced::advanced::renderer::Headless;
use iced::advanced::text::LineHeight;
use iced::advanced::widget::Tree;
use iced::futures::FutureExt;
use iced::widget::text_editor::{Action, Content, Cursor, Edit, Position};
use iced::{Element, Font, Length, Pixels, Point, Size};
use std::sync::Arc;

use crate::history::ending;

/// Lines pasted at a time. The editor inserts the lines of one paste one by
/// one before each other, which is quadratic in their number.
const LINES_PER_PASTE: usize = 32;
/// Texts under this are shaped whole; that is quick, and simpler.
const SHORT: usize = 8 * 1024;

/// An editor that holds `text`, with the cursor at its start: what
/// `Content::with_text(text)` gives.
pub fn content(text: &str) -> Content {
    if text.len() < SHORT {
        return Content::with_text(text);
    }
    let mut ed = Content::with_text("");
    if !lay_out(&ed, None) {
        return Content::with_text(text);
    }
    for part in pastes(text) {
        ed.perform(Action::Edit(Edit::Paste(Arc::new(part.to_string()))));
    }
    ed.move_to(Cursor {
        position: Position { line: 0, column: 0 },
        selection: None,
    });
    ed
}

/// How the editor's text is set.
#[derive(Debug, Clone, Copy)]
pub struct Page {
    /// The room for the text, without the editor's padding.
    pub size: Size,
    pub font: Font,
    pub text_size: f32,
    /// Relative to `text_size`.
    pub line_height: f32,
}

/// Lay `ed` out once: on `page`, or at a usual size. The layout only needs a
/// renderer to ask it for its defaults, so one without a window does.
fn lay_out(ed: &Content, page: Option<Page>) -> bool {
    let renderer =
        <iced::Renderer as Headless>::new(Font::DEFAULT, Pixels(16.0), Some("tiny-skia"))
            .now_or_never()
            .flatten();
    let Some(renderer) = renderer else {
        return false;
    };
    let mut editor = iced::widget::text_editor(ed).height(Length::Fill);
    if let Some(page) = page {
        editor = editor
            .padding(0)
            .font(page.font)
            .size(page.text_size)
            .line_height(LineHeight::Relative(page.line_height));
    }
    let mut editor: Element<'_, ()> = editor.into();
    let mut tree = Tree::new(&editor);
    let size = page.map_or(Size::new(800.0, 800.0), |page| page.size);
    let limits = layout::Limits::new(Size::ZERO, size);
    let _ = editor.as_widget_mut().layout(&mut tree, &renderer, &limits);
    true
}

/// Put the cursor at `cursor` and scroll so that its line is `y` px below
/// the top of `page`, or as close to it as the text allows.
pub fn show(ed: &mut Content, page: Page, cursor: Cursor, y: f32) {
    ed.move_to(cursor);
    // The layout scrolls the cursor into view; the rest is counted in rows.
    if !lay_out(ed, Some(page)) {
        return;
    }
    let row_height = page.text_size * page.line_height;
    let rows = (page.size.height / row_height).floor().max(1.0) as usize;
    let key = |p: Position| (p.line, p.column);
    let target = key(cursor.position);
    // A press at the start of a row tells which text the row starts with.
    let mut starts = |row: usize| {
        let middle = (row as f32 + 0.5) * row_height;
        ed.perform(Action::Click(Point::new(0.0, middle)));
        key(ed.cursor().position)
    };
    let (mut row, mut below) = (0, rows);
    while row + 1 < below {
        let middle = (row + below) / 2;
        if starts(middle) <= target {
            row = middle;
        } else {
            below = middle;
        }
    }
    // Rows past the end of the text answer with its last row.
    let first = starts(row);
    while row > 0 && starts(row - 1) == first {
        row -= 1;
    }
    let want = (y / row_height).round().clamp(0.0, (rows - 1) as f32) as i32;
    let lines = row as i32 - want;
    ed.move_to(cursor);
    lay_out(ed, Some(page));
    if lines != 0 {
        ed.perform(Action::Scroll { lines });
    }
}

/// The byte offset of `at` in `ed.text()`.
pub fn offset_of(ed: &Content, at: Position) -> usize {
    let before: usize = ed
        .lines()
        .take(at.line)
        .map(|line| line.text.len() + ending(line.ending).len())
        .sum();
    before + at.column
}

/// Where byte `offset` of `ed.text()` is.
pub fn position_at(ed: &Content, offset: usize) -> Position {
    let mut left = offset;
    let mut last = Position { line: 0, column: 0 };
    for (index, line) in ed.lines().enumerate() {
        let len = line.text.len();
        if left <= len {
            let column = (0..=left)
                .rev()
                .find(|&i| line.text.is_char_boundary(i))
                .unwrap_or(0);
            return Position {
                line: index,
                column,
            };
        }
        last = Position {
            line: index,
            column: len,
        };
        left = left.saturating_sub(len + ending(line.ending).len());
    }
    last
}

/// `text` in parts of whole lines.
fn pastes(text: &str) -> impl Iterator<Item = &str> {
    let bytes = text.as_bytes();
    let mut start = 0;
    std::iter::from_fn(move || {
        if start == text.len() {
            return None;
        }
        let mut lines = 0;
        let end = (start..text.len())
            .find(|&i| {
                // `\n\r` is one line ending to the editor: keep it whole.
                if bytes[i] == b'\n' && bytes.get(i + 1) != Some(&b'\r') {
                    lines += 1;
                }
                lines == LINES_PER_PASTE
            })
            .map_or(text.len(), |i| i + 1);
        let part = &text[start..end];
        start = end;
        Some(part)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn holds_what_with_text_holds() {
        let line = "Some **text** 中文字 in a line";
        for ending in ["\n", "\r\n", "\r", "\n\r", "\n\n"] {
            for tail in ["", ending, "last"] {
                let text = format!("{}{tail}", format!("{line}{ending}").repeat(400));
                assert!(text.len() >= SHORT);
                let (got, want): (Content, Content) = (content(&text), Content::with_text(&text));
                assert_eq!(got.line_count(), want.line_count(), "{ending:?} {tail:?}");
                for (a, b) in got.lines().zip(want.lines()) {
                    assert_eq!((a.text, a.ending), (b.text, b.ending), "{ending:?}");
                }
                assert_eq!(got.text(), want.text());
                assert_eq!(got.cursor(), want.cursor());
                assert!(got.selection().is_none());
            }
        }
        // One long line, and no text.
        let long = "字".repeat(SHORT);
        assert_eq!(content(&long).text(), long);
        assert_eq!(content("").text(), "");
    }

    #[test]
    fn parts_join_to_the_text() {
        let text = "a\nb\r\n\n\rc\n".repeat(50) + "end";
        let parts: Vec<&str> = pastes(&text).collect();
        assert!(parts.len() > 3);
        assert_eq!(parts.concat(), text);
    }
}
