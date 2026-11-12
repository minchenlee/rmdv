//! Text with inline marks and kept soft breaks.

use std::ops::Range;
use std::sync::Arc;

/// The character that wrote an emphasis run in the source. Kept so a
/// rewritten node uses the author's choice (D8).
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Hash)]
pub enum Delim {
    #[default]
    Star,
    Underscore,
}

/// Inline style of a run of text.
#[derive(Clone, PartialEq, Eq, Debug, Default, Hash)]
pub struct Marks {
    pub bold: bool,
    pub italic: bool,
    pub strike: bool,
    pub code: bool,
    pub link: Option<Arc<str>>,
    /// Delimiter of the italic run (`*x*` or `_x_`).
    pub delim: Delim,
    /// Delimiter of the bold run (`**x**` or `__x__`).
    pub strong_delim: Delim,
}

impl Marks {
    /// The style only: the delimiters do not change how the text looks.
    pub fn same_style(&self, other: &Marks) -> bool {
        self.bold == other.bold
            && self.italic == other.italic
            && self.strike == other.strike
            && self.code == other.code
            && self.link == other.link
    }

    pub fn get(&self, kind: MarkKind) -> bool {
        match kind {
            MarkKind::Bold => self.bold,
            MarkKind::Italic => self.italic,
            MarkKind::Strike => self.strike,
            MarkKind::Code => self.code,
        }
    }

    pub fn set(&mut self, kind: MarkKind, on: bool) {
        match kind {
            MarkKind::Bold => self.bold = on,
            MarkKind::Italic => self.italic = on,
            MarkKind::Strike => self.strike = on,
            MarkKind::Code => self.code = on,
        }
    }
}

/// A mark that can be toggled on a range.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub enum MarkKind {
    Bold,
    Italic,
    Strike,
    Code,
}

/// Text with marks. Run lengths always sum to `text.len()`; no run is empty
/// and two neighbouring runs never have equal marks.
///
/// A soft break of the source is a space in `text`; its byte index is in
/// `breaks` (sorted, unique). Serialization writes a line break there (D7).
#[derive(Clone, PartialEq, Eq, Debug, Default, Hash)]
pub struct Rich {
    text: String,
    runs: Vec<(usize, Marks)>,
    breaks: Vec<usize>,
}

impl Rich {
    /// Plain text with no marks.
    pub fn plain(text: &str) -> Self {
        let mut rich = Rich::default();
        rich.push(text, &Marks::default());
        rich
    }

    pub fn text(&self) -> &str {
        &self.text
    }

    pub fn len(&self) -> usize {
        self.text.len()
    }

    pub fn is_empty(&self) -> bool {
        self.text.is_empty()
    }

    /// Byte indexes of the kept soft breaks.
    pub fn breaks(&self) -> &[usize] {
        &self.breaks
    }

    /// The runs as byte ranges of `text()`.
    pub fn runs(&self) -> impl Iterator<Item = (Range<usize>, &Marks)> + '_ {
        let mut at = 0;
        self.runs.iter().map(move |(len, m)| {
            let r = at..at + len;
            at += len;
            (r, m)
        })
    }

    /// Appends text with the given marks.
    pub fn push(&mut self, s: &str, marks: &Marks) {
        todo!()
    }

    /// Appends a soft break (a space whose index is kept).
    pub fn push_break(&mut self, marks: &Marks) {
        todo!()
    }

    /// The marks a character typed at byte `at` gets.
    pub fn marks_at(&self, at: usize) -> Marks {
        todo!()
    }

    /// Inserts text at byte `at` (a char boundary).
    pub fn insert(&mut self, at: usize, s: &str, marks: Marks) {
        todo!()
    }

    /// Removes a byte range (char boundaries). Breaks inside it go away.
    pub fn remove(&mut self, range: Range<usize>) {
        todo!()
    }

    /// Splits at byte `at`; `self` keeps the head.
    pub fn split_off(&mut self, at: usize) -> Rich {
        todo!()
    }

    pub fn append(&mut self, other: Rich) {
        todo!()
    }

    /// Changes the marks of a byte range.
    pub fn apply(&mut self, range: Range<usize>, f: impl Fn(&mut Marks)) {
        todo!()
    }

    /// True when every run that overlaps `range` satisfies `f`.
    pub fn all(&self, range: Range<usize>, f: impl Fn(&Marks) -> bool) -> bool {
        todo!()
    }
}
