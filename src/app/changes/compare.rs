//! Which rows of a document changed since it was last read, and what they
//! said before. For a worker: a long document is parsed twice.

use super::super::rich::{is_fenced, table_starts};
use crate::changes::{self, Hunk, Lines, Version, Words};
use crate::doc::{self, CellPos, Document, Kind, Markdown, Node};
use crate::edit::ChangePart;
use std::collections::HashMap;
use std::ops::Range;
use std::sync::Arc;
use std::time::Instant;

/// Old versions longer than this are not parsed: their changes have no tints,
/// and show the Markdown from before.
const MAX_OLD_BYTES: usize = 512 * 1024;

/// What changed between two versions of a document. A row goes by the byte its
/// node starts at in the text on screen: a paragraph the reader just added is
/// in no Markdown yet, so counting nodes would point past it.
#[derive(Debug, Clone, Default)]
pub(crate) struct Compared {
    /// The lines of the version that was loaded.
    pub loaded: Lines,
    pub changes: Vec<Change>,
    /// Tints on new words: a row, and bytes of its text.
    pub words: Vec<(usize, Range<usize>)>,
}

impl Compared {
    /// Nothing changed.
    pub fn same(loaded: Lines) -> Self {
        Self {
            loaded,
            ..Self::default()
        }
    }
}

#[derive(Debug, Clone)]
pub(crate) struct Change {
    pub hunk: Hunk,
    /// The rows with a part in it, in order. None for a change no row shows:
    /// front matter, a link's address in its own line.
    pub places: Vec<(usize, ChangePart)>,
    /// What stood there before. None where nothing did, and where the old
    /// text was not kept.
    pub before: Vec<Passage>,
}

/// A piece of the old version, as the document showed it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Passage {
    pub look: Look,
    pub text: String,
    /// The words that are gone now, as bytes of `text`.
    pub gone: Vec<Range<usize>>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Look {
    Text,
    Heading,
    /// A list item with its bullet or number.
    Item(String),
    Code,
    /// A table row; tabs stand between the cells.
    Cells,
    /// Markdown source: only it tells what changed.
    Source,
}

/// Compares `base`, the version last read, with `loaded`. The rows are those
/// of `now`: `loaded` with the reader's own edits since.
pub(crate) fn compare(base: &Version, loaded: &str, now: &str) -> Compared {
    let loaded = Lines::of(loaded);
    let hunks = changes::diff(&base.hashes, &loaded);
    if hunks.is_empty() {
        return Compared::same(loaded);
    }
    let new = Side::of(now);
    let mut out = Compared::default();
    let kept = base.text.as_deref();
    let source = kept.map(|text| (text, Lines::of(text)));
    let old = kept
        .filter(|text| text.len() <= MAX_OLD_BYTES)
        .map(Side::of);
    let at = changes::follow(&hunks, &loaded, &new.lines);
    let until = Instant::now() + changes::WORD_BUDGET;
    let mut k = 0;
    while k < hunks.len() {
        let mut hunk = hunks[k].clone();
        let mut lines = at[k].map(|start| start..start + hunk.new.len());
        // Changes in one row are one change: a row has one bar.
        while let (Some(here), Some(next)) = (&lines, hunks.get(k + 1)) {
            let Some(start) = at[k + 1] else { break };
            if !new.one_row(here, start) {
                break;
            }
            lines = Some(here.start..start + next.new.len());
            hunk.old.end = next.old.end;
            hunk.new.end = next.new.end;
            k += 1;
        }
        k += 1;
        // A passage the reader edited has no mark.
        let places = lines
            .as_ref()
            .map(|lines| new.places(lines))
            .unwrap_or_default();
        let mut before = match (&old, &lines) {
            (Some(old), Some(lines)) => {
                let tints = &mut out.words;
                explain(old, &new, &hunk.old, lines, &places, until, tints)
            }
            _ => Vec::new(),
        };
        if let Some((text, all)) = source.as_ref().filter(|_| before.is_empty()) {
            // A long document, or lines the old one did not show either.
            let bytes = lines.as_ref().and_then(|_| all.bytes(&hunk.old));
            before.extend(bytes.map(|bytes| Passage {
                look: Look::Source,
                text: text[bytes].trim_end().to_string(),
                gone: Vec::new(),
            }));
        }
        let row = |(i, part): (usize, ChangePart)| (new.bytes[i].start, part);
        out.changes.push(Change {
            hunk,
            places: places.into_iter().map(row).collect(),
            before,
        });
    }
    out.loaded = loaded;
    out
}

/// One version, parsed.
struct Side<'a> {
    text: &'a str,
    lines: Lines,
    /// Where the line breaks of `text` are.
    breaks: Vec<usize>,
    doc: Document,
    /// The bytes and the text lines of each node.
    bytes: Vec<Range<usize>>,
    rows: Vec<Range<usize>>,
    /// The nodes that are marked line by line.
    blocks: HashMap<usize, Block>,
}

impl<'a> Side<'a> {
    fn of(text: &'a str) -> Self {
        let lines = Lines::of(text);
        let doc = Document::parse(text, Arc::new(Markdown));
        let bytes: Vec<Range<usize>> = doc
            .offsets()
            .iter()
            .zip(doc.nodes())
            .map(|(&at, node)| at..at + node.raw().len())
            .collect();
        let rows = bytes.iter().map(|bytes| lines.touching(bytes)).collect();
        let nodes = doc.nodes().iter().enumerate();
        let blocks = nodes
            .filter_map(|(i, node)| Some((i, Block::of(node)?)))
            .collect();
        Self {
            text,
            lines,
            breaks: text.match_indices('\n').map(|(at, _)| at).collect(),
            doc,
            bytes,
            rows,
            blocks,
        }
    }

    fn node(&self, i: usize) -> &Node {
        &self.doc.nodes()[i]
    }

    /// The nodes that show one of `lines`.
    fn nodes(&self, lines: &Range<usize>) -> Range<usize> {
        let first = self.rows.partition_point(|row| row.end <= lines.start);
        let end = self.rows.partition_point(|row| row.start < lines.end);
        first..end.max(first)
    }

    fn node_at(&self, line: usize) -> Option<usize> {
        let i = self.rows.partition_point(|row| row.end <= line);
        self.rows.get(i)?.contains(&line).then_some(i)
    }

    /// Whether a change of `lines` and the next one at `start` are in one
    /// row that is marked as a whole.
    fn one_row(&self, lines: &Range<usize>, start: usize) -> bool {
        let last = lines.end.max(lines.start + 1) - 1;
        self.node_at(last)
            .is_some_and(|i| self.node_at(start) == Some(i) && !self.blocks.contains_key(&i))
    }

    /// The places of a change of `lines`; none of them left means text was
    /// removed before line `start`.
    fn places(&self, lines: &Range<usize>) -> Vec<(usize, ChangePart)> {
        if lines.is_empty() {
            return self.removed_at(lines.start).into_iter().collect();
        }
        self.nodes(lines)
            .filter(|&i| !self.rows[i].is_empty())
            .map(|i| {
                let row = &self.rows[i];
                let here = lines.start.max(row.start)..lines.end.min(row.end);
                let part = self
                    .bytes_of(i, &here)
                    .filter(|_| here != *row)
                    .map_or(ChangePart::Row, ChangePart::Lines);
                (i, part)
            })
            .collect()
    }

    fn removed_at(&self, line: usize) -> Option<(usize, ChangePart)> {
        let shown = |i: &usize| !self.rows[*i].is_empty();
        let Some(i) = self.node_at(line) else {
            // Between two blocks, or behind the last one.
            let next = self.rows.partition_point(|row| row.end <= line);
            return match (next..self.rows.len()).find(shown) {
                Some(next) => Some((next, ChangePart::Above)),
                None => Some(((0..next).rev().find(shown)?, ChangePart::Below)),
            };
        };
        if line == self.rows[i].start {
            return Some((i, ChangePart::Above));
        }
        if !self.blocks.contains_key(&i) {
            // Inside a paragraph: that paragraph changed.
            return Some((i, ChangePart::Row));
        }
        Some(match self.bytes_of(i, &(line..line + 1)) {
            Some(bytes) => (i, ChangePart::AboveLine(bytes.start)),
            // Before the closing fence.
            None => (i, ChangePart::Below),
        })
    }

    /// The bytes of a code block's or a table's text that `lines` show.
    /// `None` for a block that shows no lines of its own, and for the lines
    /// around its text.
    fn bytes_of(&self, i: usize, lines: &Range<usize>) -> Option<Range<usize>> {
        let block = self.blocks.get(&i)?;
        let breaks_before = |at: usize| self.breaks.partition_point(|&b| b < at);
        let first = breaks_before(self.bytes[i].start);
        let shown = |line: usize| {
            let nth = breaks_before(self.lines.span(line).start).saturating_sub(first);
            block.shown.get(nth)?.clone()
        };
        Some(shown(lines.start)?.start..shown(lines.end - 1)?.end)
    }

    /// `lines` with all of the rows at their ends, where those are marked as a
    /// whole.
    fn whole_rows(&self, lines: &Range<usize>) -> Range<usize> {
        let row = |line: usize| {
            let i = self.node_at(line)?;
            (!self.blocks.contains_key(&i)).then(|| &self.rows[i])
        };
        let first = row(lines.start).unwrap_or(lines);
        let last = row(lines.end.max(lines.start + 1) - 1).unwrap_or(lines);
        first.start.min(lines.start)..last.end.max(lines.end)
    }

    /// The Markdown of `lines`.
    fn source(&self, lines: &Range<usize>) -> &'a str {
        self.lines
            .bytes(lines)
            .map_or("", |bytes| &self.text[bytes])
    }

    /// What `lines` show, as pieces to compare.
    fn pieces(&self, lines: &Range<usize>) -> Vec<Piece> {
        let mut out = Vec::new();
        let nodes = if lines.is_empty() {
            0..0
        } else {
            self.nodes(lines)
        };
        for i in nodes {
            let node = self.node(i);
            let row = &self.rows[i];
            if row.is_empty() {
                continue;
            }
            let here = lines.start.max(row.start)..lines.end.min(row.end);
            let piece = |look, at: Range<usize>, text: &str| Piece {
                row: self.bytes[i].start,
                at: at.start,
                look,
                text: text[at].to_string(),
            };
            if let Some(block) = self.blocks.get(&i) {
                let bytes = self.bytes_of(i, &here).unwrap_or(0..block.text.len());
                if block.by_row {
                    let rows = block.shown.iter().flatten();
                    let within = |r: &&Range<usize>| r.start >= bytes.start && r.end <= bytes.end;
                    out.extend(
                        rows.filter(within)
                            .map(|r| piece(Look::Cells, r.clone(), &block.text)),
                    );
                } else {
                    out.push(piece(Look::Code, bytes, &block.text));
                }
                continue;
            }
            match node.kind() {
                Kind::Text { role, rich } => {
                    let look = match (role, self.marker(i)) {
                        (doc::Role::Heading(_), _) => Look::Heading,
                        (_, Some(marker)) => Look::Item(marker),
                        _ => Look::Text,
                    };
                    out.push(piece(look, 0..rich.len(), rich.text()));
                }
                _ => {
                    let raw = node.raw().trim_end();
                    out.push(piece(Look::Source, 0..raw.len(), raw));
                }
            }
        }
        out
    }

    /// The bullet, number or task box a row starts with.
    fn marker(&self, i: usize) -> Option<String> {
        let marker = self.doc.item_markers(i).pop()??;
        Some(match (marker.task, marker.marker) {
            (Some(true), _) => "☑".into(),
            (Some(false), _) => "☐".into(),
            (None, doc::Marker::Bullet) => "•".into(),
            (None, doc::Marker::Number(n)) => format!("{n}."),
        })
    }
}

/// A piece of one version: bytes from `at` of the text of a row.
struct Piece {
    row: usize,
    at: usize,
    look: Look,
    text: String,
}

/// A block that is marked line by line.
struct Block {
    /// Its text on the surface.
    text: String,
    /// The bytes of it that each source line of the block shows: `None` for a
    /// fence and for a table's rule.
    shown: Vec<Option<Range<usize>>>,
    /// A table: its rows are compared one by one.
    by_row: bool,
}

impl Block {
    fn of(node: &Node) -> Option<Self> {
        match node.kind() {
            Kind::Code { text, .. } => {
                let mut shown = Vec::new();
                shown.extend(is_fenced(node).then_some(None));
                let mut start = 0;
                for line in text.split('\n') {
                    shown.push(Some(start..start + line.len()));
                    start += line.len() + 1;
                }
                Some(Self {
                    text: text.to_string(),
                    shown,
                    by_row: false,
                })
            }
            Kind::Table(table) => {
                let (text, rows) = table_rows(table);
                let mut shown: Vec<_> = rows.into_iter().map(Some).collect();
                shown.insert(shown.len().min(1), None);
                Some(Self {
                    text,
                    shown,
                    by_row: true,
                })
            }
            _ => None,
        }
    }
}

/// The text of a table's row on the surface, and the bytes of each of the
/// table's rows in it.
fn table_rows(table: &doc::Table) -> (String, Vec<Range<usize>>) {
    let cols = table.cols().max(1);
    let starts = table_starts(table);
    let rows: Vec<Range<usize>> = starts
        .chunks(cols)
        .map(|row| row[0].0..row[row.len() - 1].0 + row[row.len() - 1].1)
        .collect();
    let mut text = String::new();
    for row in 0..table.row_count() {
        for col in 0..cols {
            if row + col > 0 {
                text.push('\t');
            }
            if let Some(cell) = table.cell(CellPos { row, col }) {
                text.push_str(&cell.text().replace('\t', " "));
            }
        }
    }
    (text, rows)
}

/// The old text of a change with what is gone from it, and the tints on what
/// is new. `was` and `is` are its lines in the two versions; words are
/// compared `until` then.
fn explain(
    old: &Side,
    new: &Side,
    was: &Range<usize>,
    is: &Range<usize>,
    places: &[(usize, ChangePart)],
    until: Instant,
    tints: &mut Vec<(usize, Range<usize>)>,
) -> Vec<Passage> {
    if places.iter().any(|(_, part)| part.removed()) {
        let pieces = old.pieces(was).into_iter();
        return pieces.map(|piece| piece.passage(Vec::new())).collect();
    }
    // Rows are compared as a whole: the lines this adds are the same in both
    // versions.
    let whole = new.whole_rows(is);
    let was = was.start.saturating_sub(is.start - whole.start)
        ..(was.end + whole.end - is.end).min(old.lines.len());
    let (before, after) = (old.pieces(&was), new.pieces(&whole));
    let a: Vec<&str> = before.iter().map(|piece| piece.text.as_str()).collect();
    let b: Vec<&str> = after.iter().map(|piece| piece.text.as_str()).collect();
    if a == b {
        // A word made bold, a link's address, a heading's level: only the
        // source tells them apart.
        let (was, is) = (old.source(&was), new.source(&whole));
        return vec![Passage {
            look: Look::Source,
            text: was.to_string(),
            gone: changes::words(was, is, until).map_or_else(Vec::new, |words| words.old),
        }];
    }
    // A table's row is still that row when most of its cells are new.
    let rows = |pieces: &[Piece]| pieces.iter().all(|piece| piece.look == Look::Cells);
    let from = if a.len() == b.len() && rows(&before) && rows(&after) {
        (0..a.len()).map(Some).collect()
    } else {
        changes::pair(&a, &b)
    };
    let mut gone = vec![None; before.len()];
    for (piece, k) in after.iter().zip(from) {
        let Some((k, words)) = k.and_then(|k| Some((k, words(a[k], &piece.text, until)?))) else {
            continue;
        };
        let new = words.new.iter();
        tints.extend(new.map(|r| (piece.row, piece.at + r.start..piece.at + r.end)));
        gone[k] = Some(words.old);
    }
    // Beside passages that only lost some words, one that is gone is marked
    // as a whole.
    let some = gone.iter().any(Option::is_some);
    before
        .into_iter()
        .zip(gone)
        .map(|(piece, gone)| {
            let all = some.then(|| cells(&piece.text));
            piece.passage(gone.or(all).unwrap_or_default())
        })
        .collect()
}

impl Piece {
    fn passage(self, gone: Vec<Range<usize>>) -> Passage {
        Passage {
            look: self.look,
            text: self.text,
            gone,
        }
    }
}

/// The words that differ. In table rows with the same columns, cell by cell:
/// a tint does not cross the line between two cells.
fn words(old: &str, new: &str, until: Instant) -> Option<Words> {
    let (a, b) = (cells(old), cells(new));
    if a.len() != b.len() || a.len() < 2 {
        let mut words = changes::words(old, new, until)?;
        let split = |text: &str, ranges: &[Range<usize>]| -> Vec<Range<usize>> {
            let cells = cells(text);
            let within = |r: &Range<usize>, cell: &Range<usize>| {
                let part = r.start.max(cell.start)..r.end.min(cell.end);
                (part.start < part.end).then_some(part)
            };
            ranges
                .iter()
                .flat_map(|r| cells.iter().filter_map(|cell| within(r, cell)))
                .collect()
        };
        words.old = split(old, &words.old);
        words.new = split(new, &words.new);
        return Some(words);
    }
    let mut out = Words::default();
    for (a, b) in a.into_iter().zip(b) {
        match changes::words(&old[a.clone()], &new[b.clone()], until) {
            Some(words) => {
                let at = |start: usize| move |r: &Range<usize>| start + r.start..start + r.end;
                out.old.extend(words.old.iter().map(at(a.start)));
                out.new.extend(words.new.iter().map(at(b.start)));
            }
            None => {
                out.old.extend(Some(a).filter(|cell| !cell.is_empty()));
                out.new.extend(Some(b).filter(|cell| !cell.is_empty()));
            }
        }
    }
    Some(out)
}

/// The cells of a table row; any other text is one cell.
fn cells(text: &str) -> Vec<Range<usize>> {
    let mut start = 0;
    text.split('\t')
        .map(|cell| {
            let at = start..start + cell.len();
            start = at.end + 1;
            at
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The changes from `old` to `new`: the text each place marks, and the
    /// old text with what is gone in brackets.
    fn changes(old: &str, new: &str) -> Vec<(Vec<String>, Vec<String>)> {
        described(&compare(&Version::of(old), new, new), new)
    }

    fn described(found: &Compared, new: &str) -> Vec<(Vec<String>, Vec<String>)> {
        let text = |row: usize| shown_text(new, row);
        let place = |(i, part): &(usize, ChangePart)| match part {
            ChangePart::Row => text(*i),
            ChangePart::Lines(bytes) => format!("lines {:?}", &text(*i)[bytes.clone()]),
            ChangePart::Above => format!("above {:?}", text(*i)),
            ChangePart::Below => format!("below {:?}", text(*i)),
            ChangePart::AboveLine(at) => format!("above line {:?}", &text(*i)[*at..]),
        };
        found
            .changes
            .iter()
            .map(|change| {
                (
                    change.places.iter().map(place).collect(),
                    change.before.iter().map(shown).collect(),
                )
            })
            .collect()
    }

    /// The text of the row whose node starts at byte `row` of `source`.
    fn shown_text(source: &str, row: usize) -> String {
        let doc = Document::parse(source, Arc::new(Markdown));
        let i = doc.offsets().iter().position(|at| *at == row).unwrap();
        let node = &doc.nodes()[i];
        match node.kind() {
            Kind::Text { rich, .. } => rich.text().to_string(),
            Kind::Code { text, .. } => text.clone(),
            Kind::Table(table) => table_rows(table).0,
            _ => node.raw().trim_end().to_string(),
        }
    }

    fn shown(passage: &Passage) -> String {
        let mut out = match &passage.look {
            Look::Text => String::new(),
            Look::Item(marker) => format!("{marker} "),
            look => format!("{look:?}: "),
        };
        let mut at = 0;
        for r in &passage.gone {
            out += &passage.text[at..r.start];
            out += &format!("[{}]", &passage.text[r.clone()]);
            at = r.end;
        }
        out + &passage.text[at..]
    }

    fn tints(old: &str, new: &str) -> Vec<String> {
        let found = compare(&Version::of(old), new, new);
        let tint = |(row, r): &(usize, Range<usize>)| shown_text(new, *row)[r.clone()].to_string();
        found.words.iter().map(tint).collect()
    }

    fn one(places: &[&str], before: &[&str]) -> (Vec<String>, Vec<String>) {
        let own = |texts: &[&str]| texts.iter().map(|t| t.to_string()).collect();
        (own(places), own(before))
    }

    #[test]
    fn a_changed_paragraph_shows_what_it_said() {
        let old = "# Plan\n\nShip on **Monday**, not before.\n\nThe end.\n";
        let new = "# Plan\n\nShip on **Friday**, not before.\n\nThe end.\n";
        assert_eq!(
            changes(old, new),
            [one(
                &["Ship on Friday, not before."],
                &["Ship on [Monday], not before."]
            )]
        );
        assert_eq!(tints(old, new), ["Friday"]);
    }

    #[test]
    fn new_blocks_have_no_text_from_before() {
        let old = "One.\n\nTwo.\n";
        let new = "One.\n\n## New\n\n- a\n- b\n\nTwo.\n";
        assert_eq!(changes(old, new), [one(&["New", "a", "b"], &[])]);
        assert_eq!(tints(old, new), [""; 0], "the bar says it is all new");
    }

    #[test]
    fn list_items_change_on_their_own() {
        let old = "1. Ask the team\n2. Ship on Monday\n3. Rest\n";
        let new = "1. Ask the team\n2. Ship on Friday\n3. Rest\n4. Again\n";
        assert_eq!(
            changes(old, new),
            [
                one(&["Ship on Friday"], &["2. Ship on [Monday]"]),
                one(&["Again"], &[])
            ]
        );
    }

    #[test]
    fn removed_text_is_marked_where_it_stood() {
        let old = "One.\n\nTwo.\n\nThree.\n\nFour.\n";
        assert_eq!(
            changes(old, "One.\n\nThree.\n"),
            [
                one(&["above \"Three.\""], &["Two."]),
                one(&["below \"Three.\""], &["Four."])
            ]
        );
        let all = one(&[], &["One.", "Two.", "Three.", "Four."]);
        assert_eq!(changes(old, ""), [all], "nothing left to mark");
    }

    #[test]
    fn a_wrapped_paragraph_is_one_change() {
        let old = "One two three\nfour five six\nseven eight nine\nten.\n";
        let new = "One 2 three\nfour five six\nseven 8 nine\nten.\n";
        let got = changes(old, new);
        assert_eq!(got.len(), 1, "{got:?}");
        assert_eq!(got[0].0, ["One 2 three four five six seven 8 nine ten."]);
        assert_eq!(
            got[0].1,
            ["One [two] three four five six seven [eight] nine ten."]
        );
        assert_eq!(tints(old, new), ["2", "8"]);
        // A line taken out of the middle.
        let new = "One two three\nseven eight nine\nten.\n";
        assert_eq!(
            changes(old, new),
            [one(
                &["One two three seven eight nine ten."],
                &["One two three [four five six] seven eight nine ten."]
            )]
        );
    }

    #[test]
    fn code_changes_line_by_line() {
        let old = "```rust\nlet a = 1;\nlet b = 2;\n\nlet c = 3;\n```\n";
        let new = "```rust\nlet a = 1;\nlet b = 4;\n\nlet c = 3;\nlet d = 5;\n```\n";
        assert_eq!(
            changes(old, new),
            [
                one(&["lines \"let b = 4;\""], &["Code: let b = [2];"]),
                one(&["lines \"let d = 5;\""], &[])
            ]
        );
        assert_eq!(tints(old, new), ["4"]);
        assert_eq!(
            changes(new, old),
            [
                one(&["lines \"let b = 2;\""], &["Code: let b = [4];"]),
                one(
                    &["below \"let a = 1;\\nlet b = 2;\\n\\nlet c = 3;\""],
                    &["Code: let d = 5;"]
                )
            ]
        );
        let gone = "```rust\nlet a = 1;\n\nlet c = 3;\n```\n";
        assert_eq!(
            changes(old, gone),
            [one(&["above line \"let c = 3;\""], &["Code: let b = 2;"])]
        );
        // The language is on no line of the text.
        let toml = old.replace("rust", "toml");
        assert_eq!(
            changes(old, &toml),
            [one(
                &["let a = 1;\nlet b = 2;\n\nlet c = 3;"],
                &["Source: ```rust"]
            )]
        );
    }

    #[test]
    fn tables_change_row_by_row() {
        let old = "| Name | Day |\n|---|---|\n| Ann | Monday |\n| Bo | Tuesday |\n";
        let new =
            "| Name | Day |\n|---|---|\n| Ann | Friday |\n| Bo | Tuesday |\n| Cy | Sunday |\n";
        assert_eq!(
            changes(old, new),
            [
                one(&["lines \"Ann\\tFriday\""], &["Cells: Ann\t[Monday]"]),
                one(&["lines \"Cy\\tSunday\""], &[])
            ]
        );
        assert_eq!(tints(old, new), ["Friday"]);
        // A new column changes every row, and marks its own cells only.
        let new =
            "| Name | Day | Room |\n|---|---|---|\n| Ann | Monday | 4 |\n| Bo | Tuesday | 5 |\n";
        assert_eq!(changes(old, new).len(), 1);
        assert_eq!(tints(old, new), ["Room", "4", "5"]);
    }

    #[test]
    fn the_source_shows_what_the_text_does_not() {
        assert_eq!(
            changes(
                "See [the plan](a.md) today.\n",
                "See [the plan](b.md) today.\n"
            ),
            [one(
                &["See the plan today."],
                &["Source: See [the plan]([a].md) today."]
            )]
        );
        assert_eq!(
            changes("![A cat](a.png)\n", "![A cat](b.png)\n"),
            [one(&["![A cat](b.png)"], &["Source: ![A cat]([a].png)"])]
        );
    }

    #[test]
    fn what_no_row_shows_has_no_place() {
        let old = "---\ntags: a\n---\n\nText.\n";
        let new = "---\ntags: b\n---\n\nText.\n";
        let got = changes(old, new);
        assert_eq!(got.len(), 1);
        assert_eq!(got[0].0, [""; 0]);
    }

    #[test]
    fn without_the_old_text_the_places_are_the_same() {
        let old = "One.\n\nTwo two.\n";
        let new = "One.\n\nTwo 2.\n";
        let bare = Version {
            text: None,
            ..Version::of(old)
        };
        let found = compare(&bare, new, new);
        assert_eq!(described(&found, new), [one(&["Two 2."], &[])]);
        assert!(found.words.is_empty());
        assert_eq!(found.changes[0].hunk.old, 1..2, "there was something");
    }

    #[test]
    fn own_edits_move_the_marks_and_end_the_ones_they_touch() {
        let old = "Two.\n\nSame.\n\nThree.\n";
        let loaded = "Two 2.\n\nSame.\n\nThree 3.\n";
        let now = "Mine.\n\nTwo 2, mine.\n\nSame.\n\nThree 3.\n";
        let found = compare(&Version::of(old), loaded, now);
        assert_eq!(
            described(&found, now),
            [one(&[], &[]), one(&["Three 3."], &["Three."])]
        );
    }

    #[test]
    fn a_long_rewritten_document_is_compared_in_time() {
        let text = |word: &str| -> String {
            (0..4_000)
                .map(|i| format!("- Item {i} says {word} and goes on for a while\n\n"))
                .collect()
        };
        let started = std::time::Instant::now();
        let found = compare(&Version::of(&text("one")), &text("two"), &text("two"));
        assert!(!found.changes.is_empty());
        assert!(started.elapsed().as_secs() < 5, "{:?}", started.elapsed());
    }
}
