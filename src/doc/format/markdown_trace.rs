//! Where the characters of a leaf are in the text the leaf is written as,
//! so a caret can move between the document and its source.

use std::ops::Range;

use super::markdown_spell::{char_sources, Place, Shape};
use super::Traced;
use crate::doc::model::{Kind, Node};
use crate::doc::rich::Rich;

/// See `Format::trace`.
pub(super) fn trace(node: &Node, written: &str) -> Vec<Traced> {
    match &node.kind {
        Kind::Text { rich, .. } => trace_text(node, rich, written).into_iter().collect(),
        Kind::Code { text, .. } => {
            let fenced = !node.syntax.indented && !node.syntax.fence.is_empty();
            vec![trace_code(text, written, fenced as usize)]
        }
        Kind::Table(table) => {
            // The delimiter row holds no text.
            let mut rows = lines(written)
                .enumerate()
                .filter(|(i, _)| *i != 1)
                .map(|(_, l)| l);
            let cells = std::iter::once(&table.head).chain(&table.rows);
            let place = Place::cell(node.syntax.refs.as_deref());
            let mut out = Vec::new();
            for row in cells {
                let Some(line) = rows.next() else { break };
                let at = cell_ranges(&written[line.clone()], row.len());
                for (k, rich) in row.iter().enumerate() {
                    let cell = at.get(k).cloned().unwrap_or(line.len()..line.len());
                    let cell = line.start + cell.start..line.start + cell.end;
                    out.push(trace_cell(rich, written, cell, place));
                }
            }
            out
        }
        _ => Vec::new(),
    }
}

/// The byte ranges of the lines of `text`, without their line ends.
fn lines(text: &str) -> impl Iterator<Item = Range<usize>> + '_ {
    let mut at = 0;
    text.split_inclusive('\n').map(move |line| {
        let start = at;
        at += line.len();
        start..start + line.trim_end_matches(['\n', '\r']).len()
    })
}

fn trace_text(node: &Node, rich: &Rich, written: &str) -> Option<Traced> {
    let place = Place::of(node);
    let (source, chars) = char_sources(node, rich)?;
    // Each line of the text stands in one line of the leaf, after what the
    // containers, the heading marker and the task box put before it.
    let mut heads = Vec::new();
    let mut rows = lines(written);
    for line in lines(&source) {
        let row = rows.next()?;
        let found = written[row.clone()].rfind(&source[line.clone()])?;
        heads.push((line.start, row.start + found));
    }
    let to_written = |at: usize| {
        let k = heads.partition_point(|h| h.0 <= at).saturating_sub(1);
        heads.get(k).map_or(0, |h| h.1 + at - h.0)
    };
    let start = heads.first().map_or_else(
        || {
            let first = lines(written).next().unwrap_or(0..0);
            if place.shape == Shape::Atx {
                first.end
            } else {
                first.end.max(node.syntax.opener.len()).min(written.len())
            }
        },
        |h| h.1,
    );
    Some(Traced {
        start,
        chars: chars
            .into_iter()
            .map(|(byte, r)| (byte, to_written(r.start)..to_written(r.end)))
            .collect(),
        len: rich.len(),
    })
}

fn trace_code(text: &str, written: &str, skip: usize) -> Traced {
    let mut rows = lines(written).skip(skip);
    let mut chars = Vec::with_capacity(text.len());
    let mut start = None;
    let mut byte = 0;
    for line in text.split('\n') {
        let row = rows.next().unwrap_or(written.len()..written.len());
        let head = row.end.saturating_sub(line.len()).max(row.start);
        start.get_or_insert(head);
        // The break before this line ends where the line starts.
        if let Some((_, r)) = chars.last_mut() {
            let r: &mut Range<usize> = r;
            if byte > 0 {
                r.end = head;
            }
        }
        for (k, c) in line.char_indices() {
            let at = (head + k).min(row.end);
            chars.push((byte + k, at..(at + c.len_utf8()).min(row.end)));
        }
        byte += line.len();
        chars.push((byte, row.end..row.end));
        byte += 1;
    }
    // The last line has no break of its own.
    chars.pop();
    Traced {
        start: start.unwrap_or(0),
        chars,
        len: text.len(),
    }
}

fn trace_cell(rich: &Rich, written: &str, cell: Range<usize>, place: Place<'_>) -> Traced {
    let raw = &written[cell.clone()];
    let body = raw.trim();
    let start = if body.is_empty() {
        // Between the blanks of an empty cell.
        cell.start + raw.len().min(1)
    } else {
        cell.start + raw.len() - raw.trim_start().len()
    };
    let chars = super::markdown_spell::sources_in(rich, body, place).unwrap_or_default();
    Traced {
        start,
        chars: chars
            .into_iter()
            .map(|(byte, r)| (byte, start + r.start..start + r.end))
            .collect(),
        len: rich.len(),
    }
}

/// The ranges between the pipes of a table row of `cols` cells, whatever
/// container markers stand before it.
fn cell_ranges(line: &str, cols: usize) -> Vec<Range<usize>> {
    let mut parts = Vec::new();
    let (mut start, mut escaped) = (0, false);
    for (i, c) in line.char_indices() {
        if c == '|' && !escaped {
            parts.push(start..i);
            start = i + 1;
        }
        escaped = c == '\\' && !escaped;
    }
    parts.push(start..line.len());
    // What stands before a leading pipe is no cell.
    if parts.len() > cols {
        let head = line[parts[0].clone()].trim_matches([' ', '\t', '>']);
        let marker = head.is_empty()
            || matches!(head, "-" | "*" | "+")
            || head
                .strip_suffix(['.', ')'])
                .is_some_and(|n| n.bytes().all(|b| b.is_ascii_digit()));
        if marker {
            parts.remove(0);
        }
    }
    parts
}
