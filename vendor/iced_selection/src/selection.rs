//! Provides a [`Selection`] type for working with text selections in [`Paragraph`].
//!
//! [`Paragraph`]: https://docs.iced.rs/iced_graphics/text/paragraph/struct.Paragraph.html

use std::cmp::Ordering;

use iced_widget::graphics::text::cosmic_text;
use iced_widget::{graphics::text::Paragraph, text_input::Value};
use unicode_segmentation::UnicodeSegmentation;

/// An invisible character (zero width non-joiner) that rmdv puts after an
/// ASCII letter where the font changes inside a word. Copies leave it out.
pub const FONT_CHANGE: char = '\u{200c}';

/// Empty space that takes part in the text's layout but is no character of
/// it: a figure space, told from a written one by the mark after it.
pub const GAP: &str = "\u{2007}\u{200c}";

/// The font family rmdv sets inline math in. Its math italic letters
/// (`𝑥`, `ℎ`, `𝛼`) copy as the plain letters they stand for; the same
/// letters in any other span copy as written.
pub const MATH_FAMILY: &str = "Latin Modern Math";

/// The direction of a selection.
#[derive(Debug, Default, Clone, Copy, PartialEq)]
#[allow(missing_docs)]
pub enum Direction {
    Left,
    #[default]
    Right,
}

/// A text selection.
#[derive(Debug, Default, Clone, Copy, PartialEq)]
pub struct Selection {
    /// The start of the selection.
    pub start: SelectionEnd,
    /// The end of the selection.
    pub end: SelectionEnd,
    /// The last direction of the selection.
    pub direction: Direction,
    moving_line_index: Option<usize>,
}

/// One of the ends of a [`Selection`].
///
/// Note that the index refers to [`graphemes`], not glyphs or bytes.
///
/// [`graphemes`]: https://docs.rs/unicode-segmentation/latest/unicode_segmentation/trait.UnicodeSegmentation.html#tymethod.graphemes
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
#[allow(missing_docs)]
pub struct SelectionEnd {
    pub line: usize,
    pub index: usize,
}

impl SelectionEnd {
    /// Creates a new [`SelectionEnd`].
    pub fn new(line: usize, index: usize) -> Self {
        Self { line, index }
    }
}

impl PartialOrd for SelectionEnd {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for SelectionEnd {
    fn cmp(&self, other: &Self) -> Ordering {
        self.line
            .cmp(&other.line)
            .then(self.index.cmp(&other.index))
    }
}

impl Selection {
    /// Creates a new empty [`Selection`].
    pub fn new() -> Self {
        Self::default()
    }

    /// A selection is empty when the start and end are the same.
    pub fn is_empty(&self) -> bool {
        self.start == self.end
    }

    /// Returns the selected text from the given [`Paragraph`].
    ///
    /// [`Paragraph`]: https://docs.iced.rs/iced_graphics/text/paragraph/struct.Paragraph.html
    pub fn text(&self, paragraph: &Paragraph) -> String {
        let Selection { start, end, .. } = *self;

        let mut value = String::new();
        let buffer_lines = &paragraph.buffer().lines;
        let lines_total = end.line - start.line + 1;

        for (idx, line) in buffer_lines
            .iter()
            .skip(start.line)
            .enumerate()
            .take(lines_total)
        {
            let from = if idx == 0 { start.index } else { 0 };
            let to = if idx == lines_total - 1 {
                end.index
            } else {
                usize::MAX
            };
            let attrs = line.attrs_list();
            for (_, (at, grapheme)) in line
                .text()
                .grapheme_indices(true)
                .enumerate()
                .filter(|(i, _)| (from..to).contains(i))
            {
                if grapheme == GAP {
                    continue;
                }
                let math = matches!(
                    attrs.get_span(at).family,
                    cosmic_text::Family::Name(name) if name == MATH_FAMILY
                );
                let grapheme = if grapheme.as_bytes()[0].is_ascii() {
                    grapheme.trim_end_matches(FONT_CHANGE)
                } else {
                    grapheme
                };
                if math {
                    value.extend(grapheme.chars().map(plain_math_italic));
                } else {
                    value.push_str(grapheme);
                }
            }
            if idx < lines_total - 1 {
                value.push_str(line.ending().as_str());
            }
        }

        value
    }

    /// Returns the currently active [`SelectionEnd`].
    ///
    /// `self.end` if `self.direction` is [`Right`], `self.start` otherwise.
    ///
    /// [`Right`]: Direction::Right
    pub fn active_end(&self) -> SelectionEnd {
        if self.direction == Direction::Right {
            self.end
        } else {
            self.start
        }
    }

    /// Select a new range.
    ///
    /// `self.start` will be set to the smaller value, `self.end` to the larger.
    ///
    /// # Example
    ///
    /// ```
    /// use iced_selection::selection::{Selection, SelectionEnd};
    ///
    /// let mut selection = Selection::default();
    ///
    /// let start = SelectionEnd::new(5, 17);
    /// let end = SelectionEnd::new(2, 8);
    ///
    /// selection.select_range(start, end);
    ///
    /// assert_eq!(selection.start, end);
    /// assert_eq!(selection.end, start);
    /// ```
    pub fn select_range(&mut self, start: SelectionEnd, end: SelectionEnd) {
        self.start = start.min(end);
        self.end = end.max(start);
    }

    /// Updates the current selection by setting a new end point.
    ///
    /// This method adjusts the selection range based on the provided `new_end` position. The
    /// current [`Direction`] is used to determine the new values:
    ///
    /// - If the current direction is [`Right`] (i.e., the selection goes from `start` to `end`), the
    ///   range becomes `(start, new_end)`. If `new_end` is before `start`, the direction is flipped to [`Left`].
    ///
    /// - If it's [`Left`], the range becomes `(new_end, end)`. If `new_end` is after `end`, the
    ///   direction is flipped to [`Right`].
    ///
    /// # Example
    ///
    /// ```
    /// use iced_selection::selection::{Direction, Selection, SelectionEnd};
    ///
    /// let mut selection = Selection::default();
    ///
    /// let start = SelectionEnd::new(5, 17);
    /// let end = SelectionEnd::new(2, 8);
    ///
    /// selection.select_range(start, end);
    ///
    /// assert_eq!(selection.start, end);
    /// assert_eq!(selection.end, start);
    /// assert_eq!(selection.direction, Direction::Right);
    ///
    /// let new_end = SelectionEnd::new(2, 2);
    ///
    /// selection.change_selection(new_end);
    ///
    /// assert_eq!(selection.start, new_end);
    /// assert_eq!(selection.end, end);
    /// assert_eq!(selection.direction, Direction::Left);
    /// ```
    ///
    /// [`Left`]: Direction::Left
    /// [`Right`]: Direction::Right
    pub fn change_selection(&mut self, new_end: SelectionEnd) {
        let (start, end) = if self.direction == Direction::Right {
            if new_end < self.start {
                self.direction = Direction::Left;
            }

            (self.start, new_end)
        } else {
            if new_end > self.end {
                self.direction = Direction::Right;
            }

            (new_end, self.end)
        };

        self.moving_line_index = None;
        self.select_range(start, end);
    }

    /// Updates the current selection by setting a new end point, either to the start of the
    /// previous word, or to the next one's end.
    pub fn change_selection_by_word(
        &mut self,
        new_end: SelectionEnd,
        paragraph: &Paragraph,
    ) {
        let (base_word_start, base_word_end) = {
            if self.direction == Direction::Right {
                let end = SelectionEnd::new(
                    self.start.line,
                    crate::word::next_end_of_word(
                        paragraph.buffer().lines[self.start.line].text(),
                        self.start.index,
                    ),
                );

                (self.start, end)
            } else {
                let start = SelectionEnd::new(
                    self.end.line,
                    crate::word::previous_start_of_word(
                        paragraph.buffer().lines[self.end.line].text(),
                        self.end.index,
                    ),
                );

                (start, self.end)
            }
        };

        let line = paragraph.buffer().lines[new_end.line].text();

        let (start, end) = if new_end < self.start {
            self.direction = Direction::Left;

            let start = SelectionEnd::new(
                new_end.line,
                crate::word::previous_start_of_word(line, new_end.index),
            );

            (start, base_word_end)
        } else if new_end > self.end {
            self.direction = Direction::Right;

            let end = SelectionEnd::new(
                new_end.line,
                crate::word::next_end_of_word(line, new_end.index),
            );

            (base_word_start, end)
        } else if self.direction == Direction::Right {
            let end = SelectionEnd::new(
                new_end.line,
                crate::word::next_end_of_word(line, new_end.index),
            );

            (base_word_start, end.max(base_word_end))
        } else {
            let start = SelectionEnd::new(
                new_end.line,
                crate::word::previous_start_of_word(line, new_end.index),
            );

            (start.min(base_word_start), base_word_end)
        };

        self.moving_line_index = None;
        self.select_range(start, end);
    }

    /// Updates the current selection by setting a new end point, either to the end of a following
    /// line, or the beginning of a previous one.
    pub fn change_selection_by_line(
        &mut self,
        new_line: usize,
        paragraph: &Paragraph,
    ) {
        if self.active_end().line == new_line {
            return;
        }

        let old_direction = self.direction;

        if new_line < self.start.line {
            self.direction = Direction::Left;
        } else if new_line > self.end.line {
            self.direction = Direction::Right;
        }

        let (start, end) = if self.direction == Direction::Right {
            let value = Value::new(paragraph.buffer().lines[new_line].text());

            let start = if self.direction == old_direction {
                self.start
            } else {
                SelectionEnd::new(self.end.line, 0)
            };

            let end = SelectionEnd::new(new_line, value.len());

            (start, end)
        } else {
            let start = SelectionEnd::new(new_line, 0);

            let end = if self.direction == old_direction {
                self.end
            } else {
                let value = Value::new(
                    paragraph.buffer().lines[self.start.line].text(),
                );

                SelectionEnd::new(self.start.line, value.len())
            };

            (start, end)
        };

        self.moving_line_index = None;
        self.select_range(start, end);
    }

    /// Selects the word (or the run of spaces) that holds the grapheme at
    /// `index`; Chinese and Japanese words come from
    /// [`word`](crate::word).
    pub fn select_word(
        &mut self,
        line: usize,
        index: usize,
        paragraph: &Paragraph,
    ) {
        let (start, end) = crate::word::word_around(
            paragraph.buffer().lines[line].text(),
            index,
        );

        self.select_range(
            SelectionEnd::new(line, start),
            SelectionEnd::new(line, end),
        );
    }

    /// Moves the active [`SelectionEnd`] to the left by one, wrapping to the previous line if
    /// possible and required.
    pub fn select_left(&mut self, paragraph: &Paragraph) {
        let mut active_end = self.active_end();

        if active_end.index > 0 {
            active_end.index -= 1;

            self.change_selection(active_end);
        } else if active_end.line > 0 {
            active_end.line -= 1;

            let value =
                Value::new(paragraph.buffer().lines[active_end.line].text());
            active_end.index = value.len();

            self.change_selection(active_end);
        }
    }

    /// Moves the active [`SelectionEnd`] to the right by one, wrapping to the next line if
    /// possible and required.
    pub fn select_right(&mut self, paragraph: &Paragraph) {
        let mut active_end = self.active_end();

        let lines = &paragraph.buffer().lines;
        let value = Value::new(lines[active_end.line].text());

        if active_end.index < value.len() {
            active_end.index += 1;

            self.change_selection(active_end);
        } else if active_end.line < lines.len() - 1 {
            active_end.line += 1;
            active_end.index = 0;

            self.change_selection(active_end);
        }
    }

    /// Moves the active [`SelectionEnd`] up by one, keeping track of the original grapheme index.
    pub fn select_up(&mut self, paragraph: &Paragraph) {
        let mut active_end = self.active_end();

        if active_end.line == 0 {
            active_end.index = 0;

            self.change_selection(active_end);
        } else {
            active_end.line -= 1;

            let mut moving_line_index = None;

            if let Some(index) = self.moving_line_index.take() {
                active_end.index = index;
            }

            let value =
                Value::new(paragraph.buffer().lines[active_end.line].text());
            if active_end.index > value.len() {
                moving_line_index = Some(active_end.index);
                active_end.index = value.len();
            }

            self.change_selection(active_end);
            self.moving_line_index = moving_line_index;
        }
    }

    /// Moves the active [`SelectionEnd`] down by one, keeping track of the original grapheme index.
    pub fn select_down(&mut self, paragraph: &Paragraph) {
        let mut active_end = self.active_end();

        let lines = &paragraph.buffer().lines;
        let value = Value::new(lines[active_end.line].text());

        if active_end.line == lines.len() - 1 {
            active_end.index = value.len();

            self.change_selection(active_end);
        } else {
            active_end.line += 1;

            let mut moving_line_index = None;

            if let Some(index) = self.moving_line_index.take() {
                active_end.index = index;
            }

            let value =
                Value::new(paragraph.buffer().lines[active_end.line].text());
            if active_end.index > value.len() {
                moving_line_index = Some(active_end.index);
                active_end.index = value.len();
            }

            self.change_selection(active_end);
            self.moving_line_index = moving_line_index;
        }
    }

    /// Moves the active [`SelectionEnd`] to the previous start of a word on its current line, or
    /// the previous line if it exists and `index == 0`.
    pub fn select_left_by_words(&mut self, paragraph: &Paragraph) {
        let mut active_end = self.active_end();

        if active_end.index == 1 {
            active_end.index = 0;

            self.change_selection(active_end);
        } else if active_end.index > 1 {
            let value =
                Value::new(paragraph.buffer().lines[active_end.line].text());
            active_end.index = value.previous_start_of_word(active_end.index);

            self.change_selection(active_end);
        } else if active_end.line > 0 {
            active_end.line -= 1;

            let value =
                Value::new(paragraph.buffer().lines[active_end.line].text());
            active_end.index = value.previous_start_of_word(value.len());

            self.change_selection(active_end);
        }
    }

    /// Moves the active [`SelectionEnd`] to the next end of a word on its current line, or
    /// the next line if it exists and `index == line.len()`.
    pub fn select_right_by_words(&mut self, paragraph: &Paragraph) {
        let mut active_end = self.active_end();

        let lines = &paragraph.buffer().lines;
        let value = Value::new(lines[active_end.line].text());

        if value.len() - active_end.index == 1 {
            active_end.index = value.len();

            self.change_selection(active_end);
        } else if active_end.index < value.len() {
            active_end.index = value.next_end_of_word(active_end.index);

            self.change_selection(active_end);
        } else if active_end.line < lines.len() - 1 {
            active_end.line += 1;

            let value = Value::new(lines[active_end.line].text());
            active_end.index = value.next_end_of_word(0);

            self.change_selection(active_end);
        }
    }

    /// Moves the active [`SelectionEnd`] to the beginning of its current line.
    pub fn select_line_beginning(&mut self) {
        let mut active_end = self.active_end();

        if active_end.index > 0 {
            active_end.index = 0;

            self.change_selection(active_end);
        }
    }

    /// Moves the active [`SelectionEnd`] to the end of its current line.
    pub fn select_line_end(&mut self, paragraph: &Paragraph) {
        let mut active_end = self.active_end();

        let value =
            Value::new(paragraph.buffer().lines[active_end.line].text());

        if active_end.index < value.len() {
            active_end.index = value.len();

            self.change_selection(active_end);
        }
    }

    /// Moves the active [`SelectionEnd`] to the beginning of the [`Paragraph`].
    ///
    /// [`Paragraph`]: https://docs.iced.rs/iced_graphics/text/paragraph/struct.Paragraph.html
    pub fn select_beginning(&mut self) {
        self.change_selection(SelectionEnd::new(0, 0));
    }

    /// Moves the active [`SelectionEnd`] to the end of the [`Paragraph`].
    ///
    /// [`Paragraph`]: https://docs.iced.rs/iced_graphics/text/paragraph/struct.Paragraph.html
    pub fn select_end(&mut self, paragraph: &Paragraph) {
        let lines = &paragraph.buffer().lines;
        let value = Value::new(lines[lines.len() - 1].text());

        let new_end = SelectionEnd::new(lines.len() - 1, value.len());

        self.change_selection(new_end);
    }

    /// Selects an entire line.
    pub fn select_line(&mut self, line: usize, paragraph: &Paragraph) {
        let value = Value::new(paragraph.buffer().lines[line].text());

        let start = SelectionEnd::new(line, 0);
        let end = SelectionEnd::new(line, value.len());

        self.select_range(start, end);
    }

    /// Selects the entire [`Paragraph`].
    ///
    /// [`Paragraph`]: https://docs.iced.rs/iced_graphics/text/paragraph/struct.Paragraph.html
    pub fn select_all(&mut self, paragraph: &Paragraph) {
        let line = paragraph.buffer().lines.len() - 1;
        let index = Value::new(paragraph.buffer().lines[line].text()).len();

        let end = SelectionEnd::new(line, index);

        self.select_range(SelectionEnd::new(0, 0), end);
    }
}

/// A math italic letter as the plain letter it stands for.
fn plain_math_italic(c: char) -> char {
    let back =
        |from: u32, base: char| char::from_u32(base as u32 + (c as u32 - from));
    match c as u32 {
        0x210E => Some('h'),
        0x1D44E..=0x1D467 => back(0x1D44E, 'a'),
        0x1D434..=0x1D44D => back(0x1D434, 'A'),
        0x1D6FC..=0x1D714 => back(0x1D6FC, 'α'),
        _ => None,
    }
    .unwrap_or(c)
}

#[cfg(test)]
mod plain_math_tests {
    use super::{MATH_FAMILY, Selection, SelectionEnd};
    use iced_widget::core::text::{self, Paragraph as _, Span};
    use iced_widget::core::{Font, Pixels, Size, alignment};
    use iced_widget::graphics::text::Paragraph;

    #[test]
    fn only_math_spans_copy_as_plain_letters() {
        let spans: [Span<'_, (), Font>; 3] = [
            Span::new("code 𝑥 then "),
            Span::new("𝐸 = 𝑚𝑐²").font(Font::with_name(MATH_FAMILY)),
            Span::new(" end"),
        ];
        let paragraph = Paragraph::with_spans(text::Text {
            content: &spans[..],
            bounds: Size::new(1000.0, 100.0),
            size: Pixels(16.0),
            line_height: text::LineHeight::default(),
            font: Font::default(),
            align_x: text::Alignment::Default,
            align_y: alignment::Vertical::Top,
            shaping: text::Shaping::Advanced,
            wrapping: text::Wrapping::None,
        });
        let mut selection = Selection::new();
        selection
            .select_range(SelectionEnd::new(0, 0), SelectionEnd::new(0, 99));
        assert_eq!(selection.text(&paragraph), "code 𝑥 then E = mc² end");
        selection
            .select_range(SelectionEnd::new(0, 12), SelectionEnd::new(0, 13));
        assert_eq!(selection.text(&paragraph), "E");
    }

    #[test]
    fn copies_leave_out_font_change_marks() {
        let bold = Font {
            weight: iced_widget::core::font::Weight::Bold,
            ..Font::default()
        };
        let spans: [Span<'_, (), Font>; 2] = [
            Span::new(format!("re{}", super::FONT_CHANGE)).font(bold),
            Span::new("read می\u{200c}خواهم"),
        ];
        let paragraph = Paragraph::with_spans(text::Text {
            content: &spans[..],
            bounds: Size::new(1000.0, 100.0),
            size: Pixels(16.0),
            line_height: text::LineHeight::default(),
            font: Font::default(),
            align_x: text::Alignment::Default,
            align_y: alignment::Vertical::Top,
            shaping: text::Shaping::Advanced,
            wrapping: text::Wrapping::None,
        });
        let mut selection = Selection::new();
        selection
            .select_range(SelectionEnd::new(0, 0), SelectionEnd::new(0, 99));
        assert_eq!(selection.text(&paragraph), "reread می\u{200c}خواهم");
        // The mark joins the letter before it, so positions do not shift.
        selection
            .select_range(SelectionEnd::new(0, 2), SelectionEnd::new(0, 6));
        assert_eq!(selection.text(&paragraph), "read");
    }

    #[test]
    fn math_italic_copies_as_plain_letters() {
        let s: String = "𝐸 = 𝑚𝑐², ℎ𝜈, ℝ"
            .chars()
            .map(super::plain_math_italic)
            .collect();
        assert_eq!(s, "E = mc², hν, ℝ");
    }
}
