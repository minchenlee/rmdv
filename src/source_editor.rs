//! Filling the source editor without laying out the whole document.
//!
//! `Content::with_text` shapes every line at once, because a new editor has
//! no height yet and so takes all of them to be in view; its first layout then
//! shapes them all again in the editor's font. [`content`] gives the empty
//! editor a size first and adds the text after, so only the lines on screen
//! are ever shaped, by the first frame. Opening a 1.7 MB note this way costs
//! milliseconds instead of most of a second.

use iced::advanced::layout;
use iced::advanced::renderer::Headless;
use iced::advanced::widget::Tree;
use iced::futures::FutureExt;
use iced::widget::text_editor::{Action, Content, Cursor, Edit, Position};
use iced::{Element, Font, Length, Pixels, Size};
use std::sync::Arc;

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
    if !give_size(&ed) {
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

/// Lay `ed` out once at a usual size. The layout only needs a renderer to ask
/// it for its defaults, so one without a window does.
fn give_size(ed: &Content) -> bool {
    let renderer =
        <iced::Renderer as Headless>::new(Font::DEFAULT, Pixels(16.0), Some("tiny-skia"))
            .now_or_never()
            .flatten();
    let Some(renderer) = renderer else {
        return false;
    };
    let mut editor: Element<'_, ()> = iced::widget::text_editor(ed).height(Length::Fill).into();
    let mut tree = Tree::new(&editor);
    let limits = layout::Limits::new(Size::ZERO, Size::new(800.0, 800.0));
    let _ = editor.as_widget_mut().layout(&mut tree, &renderer, &limits);
    true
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
