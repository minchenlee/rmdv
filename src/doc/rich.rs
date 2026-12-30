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

/// The delimiter of a strikethrough run: `~~x~~` or `~x~`.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Hash)]
pub enum StrikeDelim {
    #[default]
    Double,
    Single,
}

/// How a hard line break was written: trailing spaces (at least two) or a
/// backslash before the line end.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub enum HardBreak {
    Spaces(usize),
    Backslash,
}

/// How a link that is not `[text](url)` was written.
#[derive(Clone, PartialEq, Eq, Debug, Default, Hash)]
pub struct LinkForm {
    /// The title of an inline link, or the one its definition gives.
    pub title: String,
    pub by: LinkBy,
}

/// What names the address of a link.
#[derive(Clone, PartialEq, Eq, Debug, Default, Hash)]
pub enum LinkBy {
    /// `(url "title")`.
    #[default]
    Url,
    /// `[text][label]`: a definition elsewhere in the file.
    Label(String),
    /// `[label][]`.
    Collapsed(String),
    /// `[label]`.
    Shortcut(String),
    /// `<url>`: the text is the address.
    Auto,
    /// `![[Note]]` in a line with other text.
    Embed,
}

impl LinkForm {
    /// The label of the definition the link needs.
    pub fn label(&self) -> Option<&str> {
        match &self.by {
            LinkBy::Label(l) | LinkBy::Collapsed(l) | LinkBy::Shortcut(l) => Some(l),
            LinkBy::Url | LinkBy::Auto | LinkBy::Embed => None,
        }
    }
}

/// Inline style of a run of text.
#[derive(Clone, PartialEq, Eq, Debug, Default, Hash)]
pub struct Marks {
    pub bold: bool,
    pub italic: bool,
    pub strike: bool,
    pub code: bool,
    /// Marked text (`==x==`).
    pub highlight: bool,
    pub link: Option<Arc<str>>,
    /// How the link is written, when not as `[text](url)`. Set only with
    /// `link` (see [`Marks::set_link`]).
    pub form: Option<Arc<LinkForm>>,
    /// The source of a formula with its delimiters (`$x^2$`, `\\(x\\)`); the
    /// text of the run is how it shows. The run is one piece: nothing goes
    /// into it and no part of it goes away alone.
    pub math: Option<Arc<str>>,
    /// The formula comes right after the same one: `$x$$x$` is two runs. In
    /// a row of them every second one has this.
    pub twin: bool,
    /// Delimiter of the italic run (`*x*` or `_x_`).
    pub delim: Delim,
    /// Delimiter of the bold run (`**x**` or `__x__`).
    pub strong_delim: Delim,
    /// Delimiter of the strike run (`~~x~~` or `~x~`).
    pub strike_delim: StrikeDelim,
}

impl Marks {
    /// The style only: the delimiters do not change how the text looks.
    pub fn same_style(&self, other: &Marks) -> bool {
        self.bold == other.bold
            && self.italic == other.italic
            && self.strike == other.strike
            && self.code == other.code
            && self.highlight == other.highlight
            && self.link == other.link
            && self.title() == other.title()
            && self.math == other.math
            && self.twin == other.twin
    }

    /// The title of the link.
    pub fn title(&self) -> &str {
        self.form.as_deref().map_or("", |f| &f.title)
    }

    /// Makes the text a link to `url`, written the plain way, or no link. A
    /// link that goes there already stays as it is.
    pub fn set_link(&mut self, url: Option<Arc<str>>) {
        if self.link != url {
            self.link = url;
            self.form = None;
        }
    }

    pub fn get(&self, kind: MarkKind) -> bool {
        match kind {
            MarkKind::Bold => self.bold,
            MarkKind::Italic => self.italic,
            MarkKind::Strike => self.strike,
            MarkKind::Code => self.code,
            MarkKind::Highlight => self.highlight,
        }
    }

    pub fn set(&mut self, kind: MarkKind, on: bool) {
        match kind {
            MarkKind::Bold => {
                self.bold = on;
                if !on {
                    self.strong_delim = Delim::Star;
                }
            }
            MarkKind::Italic => {
                self.italic = on;
                if !on {
                    self.delim = Delim::Star;
                }
            }
            MarkKind::Strike => {
                self.strike = on;
                if !on {
                    self.strike_delim = StrikeDelim::Double;
                }
            }
            MarkKind::Code => self.code = on,
            MarkKind::Highlight => self.highlight = on,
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
    Highlight,
}

/// Text with marks. Run lengths always sum to `text.len()`; no run is empty
/// and two neighbouring runs never have equal marks.
///
/// A soft break of the source is a space in `text`; its byte index is in
/// `breaks` (sorted, unique). Serialization writes a line break there (D7).
///
/// A hard break is a `\n` in `text` (the surface shows a new line); its
/// byte index and how it was written are in `hard` (sorted, unique). No
/// other `\n` is in `text`.
#[derive(Clone, PartialEq, Eq, Debug, Default, Hash)]
pub struct Rich {
    text: String,
    runs: Vec<(usize, Marks)>,
    breaks: Vec<usize>,
    hard: Vec<(usize, HardBreak)>,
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

    /// Nothing but blanks and breaks: a file has no text for it.
    pub fn is_blank(&self) -> bool {
        self.runs().all(|(r, m)| {
            let blank = |b| b == b'\n' || !m.code && matches!(b, b' ' | b'\t');
            self.text.as_bytes()[r].iter().all(|&b| blank(b))
        })
    }

    /// Byte indexes of the kept soft breaks.
    pub fn breaks(&self) -> &[usize] {
        &self.breaks
    }

    /// Byte indexes of the hard breaks (each a `\n` in `text()`) and how
    /// each was written.
    pub fn hard_breaks(&self) -> &[(usize, HardBreak)] {
        &self.hard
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
        if s.is_empty() {
            return;
        }
        self.text.push_str(s);
        match self.runs.last_mut() {
            Some((len, m)) if m == marks => *len += s.len(),
            _ => self.runs.push((s.len(), marks.clone())),
        }
    }

    /// Appends a soft break (a space whose index is kept).
    pub fn push_break(&mut self, marks: &Marks) {
        self.breaks.push(self.text.len());
        self.push(" ", marks);
    }

    /// Appends a hard break (a `\n`).
    pub fn push_hard_break(&mut self, style: HardBreak, marks: &Marks) {
        self.hard.push((self.text.len(), style));
        self.text.push('\n');
        match self.runs.last_mut() {
            Some((len, m)) if m == marks => *len += 1,
            _ => self.runs.push((1, marks.clone())),
        }
    }

    /// Inserts a hard break at byte `at` (a char boundary).
    pub fn insert_hard_break(&mut self, at: usize, style: HardBreak, marks: Marks) {
        self.insert(at, " ", marks);
        self.text.replace_range(at..at + 1, "\n");
        // `insert` shifted the hard breaks at `at`; this one goes before.
        let k = self.hard.partition_point(|h| h.0 < at);
        self.hard.insert(k, (at, style));
    }

    /// Turns every break into a space.
    pub fn join_lines(&mut self) {
        self.breaks.clear();
        if !self.hard.is_empty() {
            self.hard.clear();
            self.text = self.text.replace('\n', " ");
        }
    }

    /// Whether the character before and the character after byte `at`
    /// are code (`false` at the ends of the text).
    pub fn code_around(&self, at: usize) -> (bool, bool) {
        let (mut start, mut before, mut after) = (0, false, false);
        for (len, m) in &self.runs {
            let end = start + len;
            if start < at && at <= end {
                before = m.code;
            }
            if start <= at && at < end {
                after = m.code;
            }
            start = end;
        }
        (before, after)
    }

    /// The marks a character typed at byte `at` gets: those of the
    /// character before, except that a link does not grow at its end and
    /// code only holds with code on both sides (not at either end).
    pub fn marks_at(&self, at: usize) -> Marks {
        let mut start = 0;
        let mut found: Option<(Marks, usize, bool)> = None;
        for (k, (len, m)) in self.runs.iter().enumerate() {
            let end = start + len;
            if (at > start && at <= end) || (at == 0 && start == 0) {
                // Code is not inclusive (ProseMirror `inclusive: false`):
                // typed text is code only with code on both sides.
                let code_after = if at < end {
                    at > 0
                } else {
                    self.runs.get(k + 1).is_some_and(|(_, n)| n.code)
                };
                found = Some((m.clone(), end, code_after));
                break;
            }
            start = end;
        }
        match found {
            Some((mut m, end, code_after)) => {
                if at == end && at > 0 {
                    m.set_link(None);
                }
                m.math = None;
                m.twin = false;
                m.code &= code_after;
                m
            }
            None => Marks::default(),
        }
    }

    /// The formula that byte `at` is inside of (not at one of its ends).
    pub fn formula_at(&self, at: usize) -> Option<Range<usize>> {
        type Formula<'a> = (&'a Arc<str>, bool);
        let mut span: Option<(Range<usize>, Formula<'_>)> = None;
        for (r, m) in self.runs() {
            let Some(math) = &m.math else {
                continue;
            };
            span = match span {
                Some((s, of)) if s.end == r.start && of == (math, m.twin) => {
                    Some((s.start..r.end, of))
                }
                _ if r.start >= at => break,
                _ => Some((r, (math, m.twin))),
            };
            if span.as_ref().is_some_and(|(s, _)| s.end > at) {
                break;
            }
        }
        span.map(|s| s.0).filter(|s| s.start < at && at < s.end)
    }

    /// `range` with the whole of a formula at each end.
    pub fn whole_formulas(&self, range: Range<usize>) -> Range<usize> {
        let start = self
            .formula_at(range.start)
            .map_or(range.start, |f| f.start);
        let end = self.formula_at(range.end).map_or(range.end, |f| f.end);
        start..end
    }

    /// Puts the formula `source` in the place of the one at `range`.
    pub(super) fn set_formula(&mut self, range: Range<usize>, source: Arc<str>, shown: &str) {
        let marks = self.runs().find(|(r, _)| *r == range).map(|(_, m)| Marks {
            math: Some(source),
            ..m.clone()
        });
        if let Some(marks) = marks {
            let at = range.start;
            self.remove(range);
            self.insert(at, shown, marks);
        }
    }

    /// Where an edit of `range` takes place: all of a formula it touches, and
    /// next to the one it is inside of.
    pub fn off_formulas(&self, range: Range<usize>) -> Range<usize> {
        if !range.is_empty() {
            return self.whole_formulas(range);
        }
        let at = range.start;
        match self.formula_at(at) {
            Some(f) if at - f.start < f.end - at => f.start..f.start,
            Some(f) => f.end..f.end,
            None => range,
        }
    }

    /// Makes a run boundary at byte `at`; returns the index of the run
    /// that starts there.
    fn boundary(&mut self, at: usize) -> usize {
        let mut start = 0;
        for i in 0..self.runs.len() {
            let len = self.runs[i].0;
            if at == start {
                return i;
            }
            if at < start + len {
                let marks = self.runs[i].1.clone();
                self.runs[i].0 = at - start;
                self.runs.insert(i + 1, (start + len - at, marks));
                return i + 1;
            }
            start += len;
        }
        self.runs.len()
    }

    fn normalize(&mut self) {
        self.runs.retain(|r| r.0 > 0);
        self.runs.dedup_by(|b, a| {
            if a.1 == b.1 {
                a.0 += b.0;
                true
            } else {
                false
            }
        });
    }

    /// Inserts text at byte `at` (a char boundary). Line ends in `s`
    /// become spaces: a node holds one block of text.
    pub fn insert(&mut self, at: usize, s: &str, marks: Marks) {
        if s.is_empty() {
            return;
        }
        let s: String = s
            .chars()
            .map(|c| if c == '\n' || c == '\r' { ' ' } else { c })
            .collect();
        let i = self.boundary(at);
        self.runs.insert(i, (s.len(), marks));
        self.text.insert_str(at, &s);
        for b in &mut self.breaks {
            if *b >= at {
                *b += s.len();
            }
        }
        for h in &mut self.hard {
            if h.0 >= at {
                h.0 += s.len();
            }
        }
        self.normalize();
    }

    /// Removes a byte range (char boundaries). Breaks inside it go away.
    pub fn remove(&mut self, range: Range<usize>) {
        if range.is_empty() {
            return;
        }
        let i = self.boundary(range.start);
        let j = self.boundary(range.end);
        self.runs.drain(i..j);
        let n = range.len();
        self.breaks.retain(|b| !range.contains(b));
        for b in &mut self.breaks {
            if *b >= range.end {
                *b -= n;
            }
        }
        self.hard.retain(|h| !range.contains(&h.0));
        for h in &mut self.hard {
            if h.0 >= range.end {
                h.0 -= n;
            }
        }
        self.text.replace_range(range, "");
        self.normalize();
    }

    /// Splits at byte `at`; `self` keeps the head.
    pub fn split_off(&mut self, at: usize) -> Rich {
        let i = self.boundary(at);
        let tail_breaks = self
            .breaks
            .iter()
            .filter(|&&b| b >= at)
            .map(|b| b - at)
            .collect();
        self.breaks.retain(|&b| b < at);
        let tail_hard = self
            .hard
            .iter()
            .filter(|h| h.0 >= at)
            .map(|&(b, s)| (b - at, s))
            .collect();
        self.hard.retain(|h| h.0 < at);
        let tail = Rich {
            text: self.text.split_off(at),
            runs: self.runs.split_off(i),
            breaks: tail_breaks,
            hard: tail_hard,
        };
        self.normalize();
        tail
    }

    /// Clones a subrange `[range.start..range.end]` (char boundaries), keeping marks and breaks.
    pub fn slice(&self, range: Range<usize>) -> Rich {
        let mut head = self.clone();
        let mut mid = head.split_off(range.start);
        let _ = mid.split_off(range.end - range.start);
        mid
    }

    pub fn append(&mut self, other: Rich) {
        let base = self.text.len();
        self.text.push_str(&other.text);
        self.runs.extend(other.runs);
        self.breaks.extend(other.breaks.iter().map(|b| b + base));
        self.hard
            .extend(other.hard.iter().map(|&(b, s)| (b + base, s)));
        self.normalize();
    }

    /// Changes the marks of a byte range.
    pub fn apply(&mut self, range: Range<usize>, f: impl Fn(&mut Marks)) {
        if range.is_empty() {
            return;
        }
        let i = self.boundary(range.start);
        let j = self.boundary(range.end);
        for run in &mut self.runs[i..j] {
            f(&mut run.1);
        }
        self.normalize();
    }

    /// True when every run that overlaps `range` satisfies `f`. An empty
    /// range looks at the marks typed there.
    pub fn all(&self, range: Range<usize>, f: impl Fn(&Marks) -> bool) -> bool {
        if range.is_empty() {
            return f(&self.marks_at(range.start));
        }
        let mut start = 0;
        self.runs.iter().all(|(len, m)| {
            let hit = start < range.end && start + len > range.start;
            start += len;
            !hit || f(m)
        })
    }

    /// Checks the invariants; used by debug assertions and tests.
    pub fn is_valid(&self) -> bool {
        let sum: usize = self.runs.iter().map(|r| r.0).sum();
        sum == self.text.len()
            && self.runs.iter().all(|r| r.0 > 0)
            && self.runs.windows(2).all(|w| w[0].1 != w[1].1)
            && self.breaks.windows(2).all(|w| w[0] < w[1])
            && self
                .breaks
                .iter()
                .all(|&b| self.text.as_bytes().get(b) == Some(&b' '))
            && self.hard.windows(2).all(|w| w[0].0 < w[1].0)
            && self
                .text
                .bytes()
                .enumerate()
                .filter(|&(_, c)| c == b'\n')
                .map(|(i, _)| i)
                .eq(self.hard.iter().map(|h| h.0))
    }
}
