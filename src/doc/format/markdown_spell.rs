//! How an edited text leaf is spelled in the file (spec 5.2).
//!
//! One set of marked text has many spellings: `[[Note]]` and `\[\[Note\]\]`,
//! `&copy;` and `©`. A rewritten leaf keeps the author's: [`respell`] puts
//! an edit into the source the leaf had, so typing one character changes one
//! character of the file. Where that does not read back, and for new text,
//! [`canonical`] writes the leaf with as few escapes as read back.
//!
//! Every spelling is parsed before it is used. The last resort escapes all
//! that could be syntax and needs no check.

use std::ops::Range;
use std::sync::Arc;

use super::markdown_parse::{read_inline, Piece};
use super::markdown_write::{full_spelling, strip_prefixed_lines, write_inline, Care, Context};
use crate::doc::model::{Container, Heads, Kind, Node, Refs, Role, Spelling};
use crate::doc::rich::{Delim, HardBreak, MarkKind, Marks, Rich, StrikeDelim};

/// Where a text is written: in what, and in a file with which definitions.
#[derive(Clone, Copy, Debug)]
pub(super) struct Place<'a> {
    pub(super) shape: Shape,
    pub(super) refs: Option<&'a Refs>,
}

/// What the text is written in.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Shape {
    /// A paragraph or a setext heading. `item`: a list item, where `[x] `
    /// at the start is a task box. `quote`: it may be the first line of a
    /// quote, where `[!note]` starts a callout.
    Block { item: bool, quote: bool },
    /// An ATX heading, or the title of a callout: one line.
    Atx,
    /// A table cell.
    Cell,
}

impl<'a> Place<'a> {
    pub(super) fn of(node: &'a Node) -> Self {
        Place {
            shape: Shape::of(node),
            refs: node.syntax.refs.as_deref(),
        }
    }

    pub(super) fn cell(refs: Option<&'a Refs>) -> Self {
        Place {
            shape: Shape::Cell,
            refs,
        }
    }

    fn context(self) -> Context {
        match self.shape {
            Shape::Block { .. } => Context::Block,
            Shape::Atx => Context::Atx,
            Shape::Cell => Context::TableCell,
        }
    }
}

impl Shape {
    fn of(node: &Node) -> Self {
        match node.role() {
            Some(Role::Heading(level)) if !writes_setext(node, level) => Shape::Atx,
            _ if node.callout().is_some() => Shape::Atx,
            _ => Shape::Block {
                item: node.is_item(),
                quote: matches!(node.path.last(), Some(Container::Quote { .. })),
            },
        }
    }
}

/// A heading of this level is written with an underline.
pub(super) fn writes_setext(node: &Node, level: u8) -> bool {
    // `[^1]: ` before the text would make a footnote of it.
    let text = |r: &Rich| !r.is_blank() && !super::markdown_tokens::is_note(r);
    node.syntax.setext && level <= 2 && !node.is_item() && node.rich().is_some_and(text)
}

/// One character of a text with all that shows of it.
#[derive(Clone, Copy)]
struct Cell<'a> {
    at: usize,
    c: char,
    marks: &'a Marks,
    soft: bool,
    hard: Option<HardBreak>,
}

impl Cell<'_> {
    /// A blank shows no style but the link it is part of.
    fn looks_like(&self, o: &Cell<'_>) -> bool {
        self.c == o.c
            && self.soft == o.soft
            && self.hard.is_some() == o.hard.is_some()
            && if self.c.is_whitespace() {
                self.marks.code == o.marks.code
            } else {
                self.marks.same_style(o.marks)
            }
    }

    fn same(&self, o: &Cell<'_>) -> bool {
        self.c == o.c && self.soft == o.soft && self.hard == o.hard && self.marks == o.marks
    }
}

fn cells(rich: &Rich) -> Vec<Cell<'_>> {
    let (text, breaks, hard) = (rich.text(), rich.breaks(), rich.hard_breaks());
    let mut out = Vec::with_capacity(text.len());
    let (mut b, mut h) = (0, 0);
    for (range, marks) in rich.runs() {
        for (k, c) in text[range.clone()].char_indices() {
            let at = range.start + k;
            let soft = breaks.get(b) == Some(&at);
            b += soft as usize;
            let hard = hard.get(h).filter(|x| x.0 == at).map(|x| x.1);
            h += hard.is_some() as usize;
            out.push(Cell {
                at,
                c,
                marks,
                soft,
                hard,
            });
        }
    }
    out
}

/// `rich` without what a file cannot hold: blanks at the edges of its
/// lines, breaks at the edges of the text and blanks a footnote starts with.
fn tidy(rich: &Rich) -> Rich {
    let all = cells(rich);
    let blank = |c: &Cell<'_>| matches!(c.c, ' ' | '\t') && !c.soft && !c.marks.code;
    let edge = |c: &Cell<'_>| c.soft || c.hard.is_some();
    let mut keep = vec![true; all.len()];
    let mut start = 0;
    // Lines, each without the break that ends it.
    while start <= all.len() {
        let end = (start..all.len())
            .find(|&k| edge(&all[k]))
            .unwrap_or(all.len());
        for k in start..end {
            if !blank(&all[k]) {
                break;
            }
            keep[k] = false;
        }
        for k in (start..end).rev() {
            if !blank(&all[k]) {
                break;
            }
            keep[k] = false;
        }
        start = end + 1;
    }
    let shows = |k: &usize| keep[*k] && !edge(&all[*k]);
    let first = (0..all.len()).find(shows).unwrap_or(all.len());
    let last = (0..all.len()).rev().find(shows).map_or(first, |k| k + 1);
    let mut out = Rich::default();
    let mut line_empty = false;
    for k in first..last {
        let c = &all[k];
        if c.soft {
            // A soft break next to another break has no line of its own.
            if !line_empty {
                out.push_break(c.marks);
                line_empty = true;
            }
        } else if let Some(style) = c.hard {
            // Two spaces cannot break an empty line: it would end the
            // paragraph.
            let next_empty = (k + 1..last)
                .find(|&j| keep[j])
                .is_some_and(|j| edge(&all[j]));
            let style = if line_empty || next_empty {
                HardBreak::Backslash
            } else {
                style
            };
            // A code span holds no line break: it is two spans.
            let mut m = c.marks.clone();
            m.code = false;
            out.push_hard_break(style, &m);
            line_empty = true;
        } else if keep[k] {
            out.push(c.c.encode_utf8(&mut [0; 4]), c.marks);
            line_empty = false;
        }
    }
    // One blank stands before the text of a footnote.
    if super::markdown_tokens::is_note(&out) {
        let from = out.text().find("]:").map_or(0, |k| k + 2);
        let blanks = (out.text().bytes().enumerate().skip(from))
            .take_while(|(k, b)| matches!(b, b' ' | b'\t') && !out.breaks().contains(k))
            .count();
        if blanks > 1 {
            out.remove(from + 1..from + blanks);
        }
    }
    out
}

fn alike(got: &[Cell<'_>], want: &[Cell<'_>]) -> bool {
    got.len() == want.len() && got.iter().zip(want).all(|(a, b)| a.looks_like(b))
}

/// `source`, alone in `place`, reads as `want` (tidy).
fn reads_as(source: &str, want: &[Cell<'_>], place: Place<'_>, strict: bool) -> bool {
    // Whether the CJK emphasis rewrite runs over a line can depend on the
    // rest of the file, so new syntax must read well with and without it.
    read_inline(source, place, true).is_some_and(|r| alike(&cells(&r.0), want))
        && !(strict && needs_rewrite(source, want, place))
}

/// `source` does not read as `want` without the CJK emphasis rewrite.
fn needs_rewrite(source: &str, want: &[Cell<'_>], place: Place<'_>) -> bool {
    let read = || read_inline(source, place, false);
    source.contains('*') && !source.is_ascii() && !read().is_some_and(|r| alike(&cells(&r.0), want))
}

/// The text with the fewest escapes that reads back.
pub(super) fn canonical(rich: &Rich, place: Place<'_>) -> String {
    spell(rich, place, true)
}

fn spell(rich: &Rich, place: Place<'_>, strict: bool) -> String {
    let rich = &tidy(rich);
    if rich.is_empty() {
        return String::new();
    }
    let want = cells(rich);
    let parted = |s: String| match place.shape {
        Shape::Block { item, .. } => super::markdown_tokens::part_notes(s, item),
        _ => s,
    };
    for care in [Care::None, Care::Some] {
        let mut s = parted(write_inline(rich, place.context(), care));
        if !strict {
            s = fewer_references(s, &want, place);
        }
        if reads_as(&s, &want, place, strict) {
            return s;
        }
        if care == Care::None {
            if let Some(s) = with_few_escapes(&s, 0, &want, place, strict) {
                return s;
            }
        }
    }
    if let Some(plainer) = plainer(rich) {
        return spell(&plainer, place, strict);
    }
    // Bold and italic that overlap may need a delimiter each: a run of `_`
    // never pairs with one of `*`.
    let under: [fn(&mut Marks); 2] = [
        |m| m.delim = Delim::Underscore,
        |m| m.strong_delim = Delim::Underscore,
    ];
    for set in under {
        let mut two = rich.clone();
        two.apply(0..rich.len(), set);
        let s = write_inline(&two, place.context(), Care::Some);
        if reads_as(&s, &want, place, strict) {
            return s;
        }
    }
    // A style that goes on where another one ends is closed and opened again
    // there, which it cannot be next to a blank.
    let apart = blanks_apart(rich);
    for care in [Care::None, Care::Some, Care::Full] {
        let s = parted(write_inline(&apart, place.context(), care));
        if apart != *rich && reads_as(&s, &want, place, strict) {
            return s;
        }
    }
    // Styles that overlap in the middle of a word may have no spelling. It
    // is better to lose one of them than to show its delimiters as text.
    let losing: [&[MarkKind]; 5] = [
        &[],
        &[MarkKind::Highlight],
        &[MarkKind::Italic],
        &[MarkKind::Bold],
        &[
            MarkKind::Italic,
            MarkKind::Bold,
            MarkKind::Strike,
            MarkKind::Highlight,
        ],
    ];
    let mut out = String::new();
    for kinds in losing {
        let mut less = rich.clone();
        less.apply(0..rich.len(), |m| {
            kinds.iter().for_each(|&k| m.set(k, false))
        });
        let want = cells(&less);
        let reads = |s: &str| reads_as(s, &want, place, strict);
        out = parted(full_spelling(&less, place.context(), reads));
        if reads(&out) {
            break;
        }
    }
    out
}

/// `source` without the character references it reads the same without.
fn fewer_references(mut source: String, want: &[Cell<'_>], place: Place<'_>) -> String {
    let mut from = 0;
    while let Some(at) = source[from..].find("&#").map(|k| from + k) {
        let Some(end) = source[at..].find(';').map(|k| at + k) else {
            break;
        };
        from = end + 1;
        let c = source[at + 2..end].parse().ok().and_then(char::from_u32);
        if let Some(c) = c {
            let mut plain = source.clone();
            plain.replace_range(at..from, c.encode_utf8(&mut [0; 4]));
            if reads_as(&plain, want, place, false) {
                source = plain;
                from = at + c.len_utf8();
            }
        }
    }
    source
}

/// A text that looks the same with less that is hard to write, when there is
/// one: no single `~`, which is no delimiter next to a letter; no line break
/// in code, which could make a fence; no style on blanks where a link ends.
fn plainer(rich: &Rich) -> Option<Rich> {
    let mut double = rich.clone();
    double.apply(0..rich.len(), |m| m.strike_delim = StrikeDelim::Double);
    if double != *rich {
        return Some(double);
    }
    let all = cells(rich);
    let mut out = Rich::default();
    for (k, c) in all.iter().enumerate() {
        let mut m = c.marks.clone();
        let near = [k.checked_sub(1), Some(k + 1)];
        let near = near.into_iter().flatten().filter_map(|k| all.get(k));
        if c.c.is_whitespace() && !m.code && near.into_iter().any(|n| n.marks.link != m.link) {
            m = Marks::default();
        }
        match c.hard {
            _ if c.soft && m.code => out.push(" ", &m),
            _ if c.soft => out.push_break(&m),
            Some(style) => out.push_hard_break(style, &m),
            None => out.push(c.c.encode_utf8(&mut [0; 4]), &m),
        }
    }
    (out != *rich).then_some(out)
}

/// `rich` without styles on the blanks where some style starts or ends: they
/// do not show there.
fn blanks_apart(rich: &Rich) -> Rich {
    let mut out = rich.clone();
    let ends: Vec<usize> = rich.runs().map(|(r, _)| r.end).collect();
    let text = rich.text();
    for at in ends {
        let blanks = |s: &str| s.len() - s.trim_start().len();
        let after = blanks(&text[at..]);
        let before = at - text[..at].trim_end().len();
        out.apply(at - before..at + after, |m| {
            if !m.code {
                *m = Marks {
                    link: m.link.clone(),
                    form: m.form.clone(),
                    ..Marks::default()
                };
            }
        });
    }
    out
}

/// A tidy text and where each of its characters is in its source.
struct Mapped<'a> {
    source: &'a str,
    rich: Rich,
    /// The source of each character, its escape included.
    at: Vec<Range<usize>>,
    /// It needs the CJK emphasis rewrite to read so. That runs here, then,
    /// and an edit may need it too.
    rewritten: bool,
}

/// `None`: the source does not read as `rich`.
fn map<'a>(sp: &'a Spelling, place: Place<'_>) -> Option<Mapped<'a>> {
    let (got, pieces) = read_inline(&sp.source, place, true)?;
    let rich = tidy(&sp.rich);
    let got = cells(&got);
    if !alike(&got, &cells(&rich)) {
        return None;
    }
    let rewritten = needs_rewrite(&sp.source, &got, place);
    let mut at: Vec<Range<usize>> = Vec::with_capacity(got.len());
    let bytes = sp.source.as_bytes();
    let (mut piece, mut end) = (0, 0);
    let mut whole = None;
    for g in &got {
        while pieces.get(piece).is_some_and(|p| p.text.end <= g.at) {
            piece += 1;
        }
        let p: &Piece = pieces.get(piece)?;
        // The characters of one token share its source.
        if !p.exact && whole == Some(piece) {
            at.push(at.last()?.clone());
            continue;
        }
        whole = Some(piece);
        let mut r = p.source.clone();
        if p.exact {
            r.start += g.at - p.text.start;
            r.end = r.start + g.c.len_utf8();
        }
        if r.start > end && bytes[r.start - 1] == b'\\' && !g.marks.code && g.hard.is_none() {
            r.start -= 1;
        }
        if r.start < end || r.end > sp.source.len() {
            return None;
        }
        end = r.end;
        at.push(r);
    }
    Some(Mapped {
        source: &sp.source,
        rich,
        at,
        rewritten,
    })
}

/// Bytes past which a leaf is not mapped to its source on a key press.
const MAX: usize = 64 * 1024;

/// `new` (tidy) written by changing only what differs from the spellings it
/// came from: a head of one and a tail of one (the same, or two that merged).
fn splice(new: &Rich, from: &[Mapped<'_>], place: Place<'_>) -> Option<String> {
    let cs = cells(new);
    let strict = !from.iter().any(|m| m.rewritten);
    let ends: Vec<(usize, usize)> = from
        .iter()
        .map(|m| {
            let old = cells(&m.rich);
            let same = |(a, b): &(&Cell<'_>, &Cell<'_>)| a.same(b);
            (
                cs.iter().zip(&old).take_while(same).count(),
                cs.iter()
                    .rev()
                    .zip(old.iter().rev())
                    .take_while(same)
                    .count(),
            )
        })
        .collect();
    let longest = |by: fn(&(usize, usize)) -> usize| {
        (0..ends.len()).reduce(|x, y| if by(&ends[y]) > by(&ends[x]) { y } else { x })
    };
    let (ka, kb) = (longest(|e| e.0)?, longest(|e| e.1)?);
    let (a, b, one) = (&from[ka], &from[kb], ka == kb);
    // Neither ends inside a token.
    let cut = |m: &Mapped<'_>, k: usize| k > 0 && k < m.at.len() && m.at[k] == m.at[k - 1];
    let mut p = ends[ka].0;
    while cut(a, p) {
        p -= 1;
    }
    let mut s = ends[kb].1.min(cs.len() - p);
    if one {
        s = s.min(a.at.len() - p);
    }
    while cut(b, b.at.len() - s) {
        s -= 1;
    }
    if p + s == 0 {
        return None;
    }
    let mid = new.slice(
        cs.get(p).map_or(new.len(), |c| c.at)..cs.get(cs.len() - s).map_or(new.len(), |c| c.at),
    );
    // The source up to the head's end and from the tail's start.
    let head_end = if p == 0 { 0 } else { a.at[p - 1].end };
    let first_kept = b.at.len() - s;
    let tail_start = if s == 0 {
        b.source.len()
    } else {
        b.at[first_kept].start
    };
    let mut cuts: Vec<(usize, usize)> = Vec::with_capacity(4);
    if one && p < first_kept {
        // Text went away: without the delimiters around it, or with them.
        cuts.push((a.at[p].start, a.at[first_kept - 1].end));
    } else if one {
        cuts.push((head_end, head_end));
        cuts.push((tail_start, tail_start));
    }
    cuts.push((head_end, tail_start));
    cuts.dedup();
    // The styles the middle shares with the text it goes into are open
    // there already.
    let near = [
        p.checked_sub(1).map(|k| cs[k].marks),
        cs.get(cs.len() - s).map(|c| c.marks),
    ];
    let mut mids: Vec<Rich> = Vec::with_capacity(3);
    if mid.is_empty() {
        mids.push(mid);
    } else {
        for m in near.into_iter().flatten() {
            let mut inner = mid.clone();
            inner.apply(0..inner.len(), |x| {
                for kind in [
                    MarkKind::Bold,
                    MarkKind::Italic,
                    MarkKind::Strike,
                    MarkKind::Code,
                    MarkKind::Highlight,
                ] {
                    if m.get(kind) {
                        x.set(kind, false);
                    }
                }
                if x.link == m.link && x.form == m.form {
                    x.link = None;
                    x.form = None;
                }
            });
            if !mids.contains(&inner) {
                mids.push(inner);
            }
        }
        if !mids.contains(&mid) {
            mids.push(mid);
        }
    }
    // Inside code nothing is escaped.
    let in_code = near.iter().flatten().any(|m| m.code);
    let mut tried: Vec<String> = Vec::new();
    for care in [Care::None, Care::Some] {
        for inner in &mids {
            let body = write_inline(inner, place.context(), care);
            for &(x, y) in &cuts {
                if x > a.source.len() || y > b.source.len() || (one && x > y) {
                    continue;
                }
                let out = [&a.source[..x], body.as_str(), &b.source[y..]].concat();
                if tried.contains(&out) {
                    continue;
                }
                if reads_as(&out, &cs, place, false) {
                    return Some(out);
                }
                tried.push(out);
            }
        }
        if care == Care::None {
            // An edit can make syntax of what was text (`x$3`).
            for out in &tried {
                if let Some(out) = with_few_escapes(out, head_end, &cs, place, strict) {
                    return Some(out);
                }
            }
        }
        if in_code || mids.iter().all(Rich::is_empty) {
            break;
        }
    }
    None
}

/// `source` with one or two more backslashes, close to byte `near`, when that
/// makes it read as `want`.
fn with_few_escapes(
    source: &str,
    near: usize,
    want: &[Cell<'_>],
    place: Place<'_>,
    strict: bool,
) -> Option<String> {
    const TRIES: usize = 12;
    let mut spots: Vec<usize> = source
        .char_indices()
        .filter(|(_, c)| "*_`~$[]<&#>+-=|\\.():^".contains(*c))
        .map(|(i, _)| i)
        .collect();
    // The first of a run (`\###`) before the others.
    let bytes = source.as_bytes();
    let inside = |i: usize| i > 0 && bytes[i - 1] == bytes[i];
    spots.sort_by_key(|&i| (bytes[i] == b':', inside(i), i.abs_diff(near)));
    let put = |at: &[usize]| {
        let mut out = source.to_string();
        for &i in at {
            out.insert(i, '\\');
        }
        reads_as(&out, want, place, strict).then_some(out)
    };
    let one = spots.iter().take(TRIES).find_map(|&i| put(&[i]));
    one.or_else(|| {
        // Two, nearer still: the ends of a pair (`**`, `$x$`).
        let near = &spots[..spots.len().min(5)];
        near.iter()
            .flat_map(|&i| near.iter().map(move |&j| (i, j)))
            .filter(|(i, j)| i > j)
            .find_map(|(i, j)| put(&[i, j]))
    })
}

/// The spelling of a clean leaf, read from its source.
fn spelling_of(node: &Node) -> Option<Spelling> {
    if let Some(sp) = &node.syntax.spelling {
        return (Some(&sp.rich) == node.rich()).then(|| (**sp).clone());
    }
    if node.dirty || node.raw.len() > MAX {
        return None;
    }
    let (role, rich) = match &node.kind {
        Kind::Text { role, rich } => (*role, rich),
        _ => return None,
    };
    let body = strip_prefixed_lines(node, &node.raw);
    let mut lines: Vec<&str> = body.lines().collect();
    if lines.is_empty() {
        return None;
    }
    if let Some(t) = &node.syntax.task {
        lines[0] = lines[0].strip_prefix(t.raw.as_str())?;
    }
    if let Some(c) = &node.syntax.callout {
        lines[0] = lines[0].trim_start_matches(' ');
        lines[0] = lines[0].strip_prefix(c.raw.trim_end())?;
    }
    if let Role::Heading(level) = role {
        if node.syntax.setext {
            lines.pop();
        } else {
            let l = lines[0].trim_start_matches(' ');
            let l = l.strip_prefix(&"#".repeat(level as usize))?;
            let l = l.trim_start_matches([' ', '\t']);
            lines = vec![l.strip_suffix(node.syntax.closer.as_str()).unwrap_or(l)];
        }
    }
    // Blanks before a line are not text; they go to `heads`.
    for l in &mut lines {
        *l = l.trim_start_matches([' ', '\t']);
    }
    let source = lines.join("\n");
    // What stands before the text on each line, to write it back as it is
    // while the leaf stays where it is.
    let heads: Option<Vec<String>> = node
        .raw
        .lines()
        .zip(&lines)
        .map(|(raw, line)| {
            let raw = raw.strip_suffix(node.syntax.closer.as_str()).unwrap_or(raw);
            raw.strip_suffix(line).map(str::to_string)
        })
        .collect();
    let sp = Spelling {
        rich: rich.clone(),
        source,
        own: false,
        author: None,
        heads: heads.map(|lines| {
            Arc::new(Heads {
                levels: node.syntax.levels.clone(),
                task: node.syntax.task.clone(),
                callout: node.syntax.callout.clone(),
                role,
                setext: node.syntax.setext,
                lines,
            })
        }),
    };
    map(&sp, Place::of(node)).is_some().then_some(sp)
}

/// Each character of a text: its byte there and its range in the source.
pub(super) type CharSources = Vec<(usize, Range<usize>)>;

/// The source of `rich`, the text of `node`, and where each character of
/// it is there: its byte in the text and its range in the source.
pub(super) fn char_sources(node: &Node, rich: &Rich) -> Option<(String, CharSources)> {
    if rich.is_empty() {
        return Some((String::new(), Vec::new()));
    }
    let sp = spelling_of(node)?;
    let chars = sources_in(rich, &sp.source, Place::of(node))?;
    Some((sp.source, chars))
}

/// Where each character of `rich` is in `source`, which reads as it. A
/// blank the source leaves out is where the character before it ends.
pub(super) fn sources_in(
    rich: &Rich,
    source: &str,
    place: Place<'_>,
) -> Option<Vec<(usize, Range<usize>)>> {
    if rich.is_empty() {
        return Some(Vec::new());
    }
    let sp = Spelling {
        rich: rich.clone(),
        source: source.to_string(),
        own: false,
        author: None,
        heads: None,
    };
    let mapped = map(&sp, place)?;
    let kept = cells(&mapped.rich);
    let mut k = 0;
    let mut end = 0;
    let out = cells(rich)
        .iter()
        .map(|c| match kept.get(k) {
            Some(t) if t.c == c.c && t.soft == c.soft && t.hard == c.hard => {
                let r = mapped.at[k].clone();
                k += 1;
                end = r.end;
                (c.at, r)
            }
            _ => (c.at, end..end),
        })
        .collect();
    Some(out)
}

/// See `Format::fit_text`.
pub(super) fn fit_text(node: &mut Node) {
    let refs = node.syntax.refs.clone();
    let fit = |rich: &mut Rich| {
        super::markdown_tokens::fit_notes(rich);
        super::markdown_tokens::fit_formulas(rich);
        super::markdown_tokens::fit_links(rich, refs.as_deref());
    };
    match &mut node.kind {
        Kind::Text { rich, .. } => fit(rich),
        Kind::Table(table) => {
            // A row that changes is written again.
            let row = |cells: &mut Vec<Rich>| {
                let before = cells.clone();
                cells.iter_mut().for_each(fit);
                *cells != before
            };
            let head = row(&mut table.head);
            let body: Vec<bool> = table.rows.iter_mut().map(row).collect();
            if let Some(ts) = &mut node.syntax.table {
                ts.head_dirty |= head;
                for (line, changed) in ts.body_lines.iter_mut().zip(body) {
                    line.1 |= changed;
                }
            }
            return;
        }
        _ => return,
    }
    if Shape::of(node) != Shape::Atx {
        return;
    }
    if let Kind::Text { rich, .. } = &mut node.kind {
        if !rich.breaks().is_empty() || !rich.hard_breaks().is_empty() {
            rich.join_lines();
        }
    }
}

/// See `Format::respell`.
pub(super) fn respell(node: &mut Node, old: &[&Node]) {
    let Some(rich) = node.rich() else {
        return;
    };
    let refs = node.syntax.refs.clone();
    let place = Place {
        shape: Shape::of(node),
        refs: refs.as_deref(),
    };
    let shown = tidy(rich);
    let known: Vec<(bool, Spelling)> = old
        .iter()
        .filter_map(|o| Some((o.id == node.id, spelling_of(o)?)))
        .collect();
    let heads = known.iter().find(|k| k.0).and_then(|k| k.1.heads.clone());
    let own = known.iter().all(|k| k.1.own);
    let mapped: Vec<Mapped<'_>> = if own || shown.is_empty() || shown.len() > MAX {
        Vec::new()
    } else {
        // The place may be another than that of the old leaf (`# a` in a
        // paragraph): `map` checks that the source reads there too.
        known.iter().filter_map(|k| map(&k.1, place)).collect()
    };
    let source = mapped
        .iter()
        .find(|m| m.rich == shown)
        .map(|m| m.source.to_string())
        .or_else(|| splice(&shown, &mapped, place));
    let author = known
        .iter()
        .find(|k| k.0 && !k.1.own)
        .map(|k| match &k.1.author {
            Some(a) => a.clone(),
            None => Arc::new(k.1.clone()),
        });
    // An escape of an earlier edit may not be needed any more (`#`, then
    // `#tag`): it goes when the edit put into what the author wrote says
    // the same without it.
    let slashes = |s: &str| s.matches('\\').count();
    let source = source.map(|s| {
        let fewer = author
            .as_ref()
            .filter(|a| slashes(&s) > slashes(&a.source))
            .and_then(|a| splice(&shown, &[map(a, place)?], place))
            .filter(|t| slashes(t) < slashes(&s) && t.replace('\\', "") == s.replace('\\', ""));
        fewer.unwrap_or(s)
    });
    let strict = !mapped.iter().any(|m| m.rewritten);
    let source = source.unwrap_or_else(|| spell(rich, place, strict));
    node.syntax.spelling = Some(Arc::new(Spelling {
        rich: rich.clone(),
        source,
        own,
        author,
        heads,
    }));
}

/// See `Format::reads_apart`.
pub(super) fn reads_apart(a: &Node, b: &Node) -> bool {
    let alone = |n: &Node| {
        let mut n = n.clone();
        n.path.clear();
        n.syntax.levels.clear();
        n.syntax.no_eol = false;
        n.dirty = true;
        super::markdown_write::write_node(&n)
    };
    if !b.is_text() {
        return true;
    }
    let mut source = String::new();
    for line in [alone(a), alone(b)].iter().flat_map(|t| t.lines()) {
        source.push_str("> ");
        source.push_str(line);
        source.push('\n');
    }
    let parsed = super::markdown_parse::parse_fragment(&source, &mut Default::default());
    let same = |x: &Node, y: &Node| match (x.rich(), y.rich()) {
        (Some(x_rich), Some(y_rich)) => {
            x.role() == y.role() && alike(&cells(&tidy(x_rich)), &cells(&tidy(y_rich)))
        }
        _ => false,
    };
    // An opaque `a` or a list before `b` cannot be: `b` is a text leaf.
    matches!(&parsed.nodes[..], [x, y] if x.callout().is_some() && same(x, a) && same(y, b))
}

/// The source of the text of `node`, lines joined by `\n`.
pub(super) fn source_of(node: &Node, rich: &Rich) -> String {
    match &node.syntax.spelling {
        Some(sp) if sp.rich == *rich => sp.source.clone(),
        _ => canonical(rich, Place::of(node)),
    }
}

/// What stood before each line of the text, while the leaf is where it was
/// and has as many lines.
pub(super) fn heads_of(node: &Node, lines: usize) -> Option<&[String]> {
    let sp = node.syntax.spelling.as_ref()?;
    let h = sp.heads.as_ref()?;
    let fits = h.levels == node.syntax.levels
        && h.levels.len() == node.path.len()
        && h.levels
            .iter()
            .zip(&node.path)
            .all(|(l, c)| l.key == c.key())
        && h.task == node.syntax.task
        && h.callout == node.syntax.callout
        && (h.callout.as_ref()).is_none_or(|c| c.raw.ends_with([' ', '\t']))
        && Some(h.role) == node.role()
        && h.setext == node.syntax.setext
        && !(h.setext && Shape::of(node) == Shape::Atx)
        && h.lines.len() == lines;
    fits.then_some(&h.lines[..])
}

/// The cells of a table row as written, when the row splits into `want`
/// cells that read as them; a cell that does not is `None`.
pub(super) fn row_sources<'a>(
    line: &'a str,
    want: &[Rich],
    place: Place<'_>,
) -> Vec<Option<&'a str>> {
    let body = line.trim();
    let body = body.strip_prefix('|').unwrap_or(body);
    let mut parts: Vec<&str> = Vec::new();
    let (mut start, mut escaped) = (0, false);
    for (i, c) in body.char_indices() {
        if c == '|' && !escaped {
            parts.push(&body[start..i]);
            start = i + 1;
        }
        escaped = c == '\\' && !escaped;
    }
    if !body[start..].trim().is_empty() {
        parts.push(&body[start..]);
    }
    if parts.len() != want.len() {
        return vec![None; want.len()];
    }
    parts
        .into_iter()
        .zip(want)
        .map(|(part, rich)| {
            let t = tidy(rich);
            let same = if t.is_empty() {
                part.trim().is_empty()
            } else {
                reads_as(part.trim(), &cells(&t), place, false)
            };
            same.then_some(part)
        })
        .collect()
}
