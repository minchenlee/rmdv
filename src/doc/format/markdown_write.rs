//! Leaves back to Markdown (spec 5.2). Only dirty leaves come here.

use std::sync::Arc;

use super::markdown_spell::{canonical, heads_of, reads_apart, source_of, writes_setext, Place};
use super::markdown_tokens::{self, auto_url, could_be_token, written_link};
use super::{Around, BlockChange, InputRule, ItemPlace};
use crate::compat::{callout_head, WIKI_SCHEME};
use crate::doc::document::{is_empty_head, is_later_leaf};
use crate::doc::model::{
    Alignment, CalloutBox, Container, DiagramKind, Kind, Node, NodeId, Prefix, Role, Syntax, Table,
};
use crate::doc::rich::{Delim, HardBreak, LinkBy, LinkForm, MarkKind, Marks, Rich, StrikeDelim};

pub(super) const INPUT_RULES: &[InputRule] = &[
    InputRule::Block {
        trigger: "# ",
        to: BlockChange::Heading(1),
    },
    InputRule::Block {
        trigger: "## ",
        to: BlockChange::Heading(2),
    },
    InputRule::Block {
        trigger: "### ",
        to: BlockChange::Heading(3),
    },
    InputRule::Block {
        trigger: "#### ",
        to: BlockChange::Heading(4),
    },
    InputRule::Block {
        trigger: "##### ",
        to: BlockChange::Heading(5),
    },
    InputRule::Block {
        trigger: "###### ",
        to: BlockChange::Heading(6),
    },
    InputRule::Block {
        trigger: "- ",
        to: BlockChange::Bullet,
    },
    InputRule::Block {
        trigger: "* ",
        to: BlockChange::Bullet,
    },
    InputRule::Block {
        trigger: "+ ",
        to: BlockChange::Bullet,
    },
    InputRule::Block {
        trigger: "1. ",
        to: BlockChange::Ordered,
    },
    InputRule::Block {
        trigger: "1) ",
        to: BlockChange::Ordered,
    },
    InputRule::Block {
        trigger: "[] ",
        to: BlockChange::Task,
    },
    InputRule::Block {
        trigger: "[ ] ",
        to: BlockChange::Task,
    },
    InputRule::Block {
        trigger: "> ",
        to: BlockChange::Quote,
    },
    InputRule::Block {
        trigger: "``` ",
        to: BlockChange::Code,
    },
    InputRule::Block {
        trigger: "---",
        to: BlockChange::Rule,
    },
    InputRule::Block {
        trigger: "***",
        to: BlockChange::Rule,
    },
    InputRule::Block {
        trigger: "___",
        to: BlockChange::Rule,
    },
    InputRule::Inline {
        open: "**",
        close: "**",
        mark: MarkKind::Bold,
    },
    InputRule::Inline {
        open: "__",
        close: "__",
        mark: MarkKind::Bold,
    },
    InputRule::Inline {
        open: "~~",
        close: "~~",
        mark: MarkKind::Strike,
    },
    InputRule::Inline {
        open: "*",
        close: "*",
        mark: MarkKind::Italic,
    },
    InputRule::Inline {
        open: "_",
        close: "_",
        mark: MarkKind::Italic,
    },
    InputRule::Inline {
        open: "`",
        close: "`",
        mark: MarkKind::Code,
    },
    InputRule::Inline {
        open: "==",
        close: "==",
        mark: MarkKind::Highlight,
    },
    InputRule::Callout(|text| {
        let head = callout_head(text)?;
        (head.fold.is_none() && head.len == text.len()).then(|| CalloutBox {
            kind: head.kind,
            raw: format!("{text} "),
        })
    }),
    InputRule::Link,
    InputRule::Token(markdown_tokens::typed),
];

/// The least gap between `a` and `b`. In a tight list (the deepest list
/// both are in, with no quote inside it that both are in) nothing; else a
/// blank line that keeps the markers of the quotes both are in.
pub(super) fn separator(a: &Node, b: &Node) -> String {
    let eol = if a.syntax.crlf { "\r\n" } else { "\n" };
    let common = a
        .path
        .iter()
        .zip(&b.path)
        .take_while(|(x, y)| x.key() == y.key())
        .count();
    let shared = &a.path[..common];
    let list = shared
        .iter()
        .rposition(|c| matches!(c, Container::List { .. }));
    let quote = shared
        .iter()
        .rposition(|c| matches!(c, Container::Quote { .. }));
    // An empty list item's first leaf (e.g. `-\n  - sub`) closes the item
    // in CommonMark if a blank line separates it from its continuation block.
    if is_empty_head(a, b) {
        return String::new();
    }
    // The title of a callout and its text are lines of one paragraph.
    if a.callout().is_some()
        && a.path == b.path
        && b.role() == Some(Role::Paragraph)
        && reads_apart(a, b)
    {
        return String::new();
    }
    if let Some(l) = list {
        let tight = matches!(shared[l], Container::List { tight: true, .. });
        let quotes = [a, b].map(|n| matches!(n.path.get(common), Some(Container::Quote { .. })));
        if tight
            && quote.is_none_or(|q| q < l)
            && quotes != [true, true]
            && !cannot_interrupt(a, b, common)
        {
            return String::new();
        }
    }
    let (_, cont) = prefixes_to(a, common);
    format!("{}{eol}", cont.trim_end())
}

/// `b` comes right after the text of `a` (`common` containers shared) and
/// cannot interrupt it: `b` is a paragraph of the same item, or starts a
/// list whose first item is empty or which is ordered and does not start
/// at 1. Without a blank line it would be read as part of `a` (an empty
/// `-` as a setext underline).
fn cannot_interrupt(a: &Node, b: &Node, common: usize) -> bool {
    // Images, math and paragraphs the model cannot hold are paragraphs in
    // the file; `Opaque` may be one.
    let paragraph = |n: &Node| match n.kind() {
        Kind::Text { role, .. } => *role == Role::Paragraph && !n.is_blank_text(),
        Kind::Diagram { kind, .. } => *kind == DiagramKind::Math,
        Kind::Image { .. } | Kind::Opaque => true,
        _ => false,
    };
    if matches!(a.kind(), Kind::Opaque) {
        return true; // Only a blank line ends an HTML block.
    }
    let table = matches!(a.kind(), Kind::Table(_)) && b.path.len() == common;
    if !paragraph(a) && !table {
        return false;
    }
    let Some(l) = b.path[common.min(b.path.len())..]
        .iter()
        .position(|c| matches!(c, Container::List { .. }))
        .map(|p| p + common)
    else {
        // `b` is a later block of an item `a` is in, with no list of its
        // own: a paragraph or indented code right after `a` would join it.
        let in_item = matches!(a.path[..common].last(), Some(Container::Item { .. }));
        return in_item
            && common == b.path.len()
            && (paragraph(b)
                || b.role() == Some(Role::Paragraph)
                || matches!(b.kind(), Kind::Table(_) | Kind::Rule)
                || indented_code_lines(b).is_some());
    };
    if !matches!(b.path.get(l + 1), Some(Container::Item { .. })) {
        return false;
    }
    let empty = b.is_blank_text();
    let ordered = matches!(b.path[l], Container::List { ordered: true, .. });
    empty || (ordered && list_start(b, l + 1).is_some_and(|n| n != 1))
}

/// The gap has a blank line (one with nothing but quote markers).
pub(super) fn has_blank_line(gap: &str) -> bool {
    gap.lines()
        .any(|l| l.chars().all(|c| c.is_whitespace() || c == '>'))
}

/// A gap with nothing but blank lines and the markers of quotes.
pub(super) fn blank_gap(gap: &str) -> bool {
    gap.lines()
        .all(|l| l.chars().all(|c| c.is_whitespace() || c == '>'))
}

/// The leaf is written as the text of a footnote (`[^1]: …`).
pub(super) fn starts_note(node: &Node) -> bool {
    node.role() == Some(Role::Paragraph)
        && !node.is_item()
        && node.rich().is_some_and(markdown_tokens::is_note)
}

pub(super) fn continues(a: &Node) -> bool {
    !matches!(a.role(), Some(Role::Heading(_)))
}

/// The recorded prefix of container `d` of a leaf, when it is for that
/// container.
fn level(node: &Node, d: usize) -> Option<&Prefix> {
    let l = node.syntax.levels.get(d)?;
    (node.path.get(d)?.key() == l.key).then_some(l)
}

/// The byte in `s` of its list marker character (`-`, `*`, `+`, or the `.`
/// or `)` after the digits), after leading whitespace.
fn marker_char(s: &str) -> Option<(usize, char)> {
    let t = s.trim_start_matches([' ', '\t']);
    let lead = s.len() - t.len();
    let c = t.chars().next()?;
    if matches!(c, '-' | '*' | '+') {
        return Some((lead, c));
    }
    let digits = t.bytes().take_while(u8::is_ascii_digit).count();
    if digits == 0 || digits > 9 {
        return None;
    }
    let c = t[digits..]
        .chars()
        .next()
        .filter(|c| matches!(c, '.' | ')'))?;
    Some((lead + digits, c))
}

/// The marker character of the top-level list a leaf is in (a bullet, or
/// the delimiter of an ordered list), when the leaf shows it (it starts an
/// item of that list).
fn list_char(n: &Node) -> Option<char> {
    let Some(Container::List { .. }) = n.path.first() else {
        return None;
    };
    if !matches!(n.path.get(1), Some(Container::Item { .. })) {
        return None;
    }
    let opener;
    let src = match (level(n, 1), &n.kind) {
        (Some(l), _) if l.first == l.cont => return None,
        (Some(l), _) => l.first.as_str(),
        (None, k) if !matches!(k, Kind::Text { .. }) => n.raw.as_str(),
        (None, _) if n.path.len() == 2 => {
            opener = item_opener(n);
            opener.as_str()
        }
        (None, _) => return None,
    };
    marker_char(src).map(|m| m.1)
}

/// Two lists of one kind with one marker character join across blank
/// lines.
pub(super) fn lists_join(a: &Node, b: &Node) -> bool {
    let same = match (a.path.first(), b.path.first()) {
        (Some(x), Some(y)) => x.key() == y.key(),
        _ => a.id == b.id,
    };
    !same && list_char(a).is_some() && list_char(a) == list_char(b)
}

/// A clean item changes only the marker byte of its source and stays
/// clean, so nothing else of the author's text is rewritten (gate 2). A
/// bullet becomes another bullet, an ordered delimiter the other one.
pub(super) fn relabel(item: &mut Node, avoid: &[&Node]) {
    let Some(mine) = list_char(item) else {
        return;
    };
    let family: &[char] = if matches!(mine, '.' | ')') {
        &['.', ')']
    } else {
        &['-', '*', '+']
    };
    let used: Vec<char> = avoid.iter().filter_map(|n| list_char(n)).collect();
    let Some(c) = family.iter().copied().find(|c| !used.contains(c)) else {
        return;
    };
    let swap = |s: &mut String| {
        if let Some((at, _)) = marker_char(s) {
            s.replace_range(at..at + 1, c.encode_utf8(&mut [0; 4]));
        }
    };
    let recorded = level(item, 1).is_some();
    if !item.dirty || !item.is_text() {
        swap(&mut item.raw);
    }
    if recorded {
        swap(&mut item.syntax.levels[1].first);
    }
    if item.path.len() == 2 {
        if recorded || !item.dirty {
            swap(&mut item.syntax.opener);
        } else {
            let mut o = item_opener(item);
            swap(&mut o);
            item.syntax.opener = o;
        }
    }
}

/// The start number of an ordered list: the digits of the marker of its
/// first leaf.
pub(super) fn list_start(first: &Node, d: usize) -> Option<u64> {
    let src = match level(first, d) {
        Some(l) => l.first.as_str(),
        None if d + 1 == first.path.len() => first.syntax.opener.as_str(),
        None => return None,
    };
    marker_number(src)
}

fn marker_number(m: &str) -> Option<u64> {
    let digits: String = m
        .trim_start()
        .chars()
        .take_while(char::is_ascii_digit)
        .collect();
    digits.parse().ok()
}

/// See `Format::relevel`.
pub(super) fn relevel(node: &mut Node, around: &Around<'_>) {
    let old = std::mem::take(&mut node.syntax.levels);
    if node.path.is_empty() {
        if !node.is_text() && !old.is_empty() {
            rewrite_opaque_prefixes(&mut node.raw, &old, &node.path, &node.syntax.levels);
        }
        return;
    }
    let mut levels = Vec::with_capacity(node.path.len());
    for (d, c) in node.path.iter().enumerate() {
        let key = c.key();
        let kept = old.iter().find(|l| l.key == key).cloned();
        levels.push(match c {
            Container::List { .. } => Prefix {
                key,
                ..Prefix::default()
            },
            Container::Quote { .. } => kept.unwrap_or_else(|| Prefix {
                key,
                first: "> ".into(),
                cont: "> ".into(),
            }),
            Container::Item { .. } => {
                let starts = (around.starts)(d);
                // An item that moved to another list gets a new marker.
                let same_list = |l: &Prefix| {
                    let j = old.iter().position(|o| o.key == l.key);
                    j.and_then(|j| j.checked_sub(1)).map(|j| old[j].key)
                        == d.checked_sub(1).map(|p| node.path[p].key())
                };
                match kept {
                    Some(mut l) if (l.first != l.cont) == starts && same_list(&l) => {
                        // The item may have a new marker, of another width.
                        let head = around.prev.and_then(|p| level(p, d));
                        if let Some(p) = head.filter(|p| !starts && p.cont != l.cont) {
                            l.first = p.cont.clone();
                            l.cont = p.cont.clone();
                        }
                        l
                    }
                    _ => item_prefix(node, d, starts, &(around.item)(d)),
                }
            }
        });
    }
    node.syntax.levels = levels;
    if let (Some(Container::Item { .. }), Some(last)) =
        (node.path.last(), node.syntax.levels.last())
    {
        node.syntax.opener = last.first.clone();
        node.syntax.indent = last.cont.clone();
        if last.first == last.cont {
            // Only the first leaf of an item holds its task box.
            node.syntax.task = None;
        }
    }
    if matches!(node.path.last(), Some(Container::Quote { .. })) {
        node.syntax.task = None;
    }
    if !node.is_text() && old != node.syntax.levels {
        rewrite_opaque_prefixes(&mut node.raw, &old, &node.path, &node.syntax.levels);
    }
}

/// Appends one container prefix segment, inserting the optional CommonMark space
/// after a bare `>` whenever the following text or prefix starts with whitespace
/// (otherwise CommonMark consumes that first space as part of `>`).
fn push_prefix_part(dst: &mut String, prev_bare_quote: &mut bool, part: &str, is_quote: bool) {
    if part.is_empty() {
        return;
    }
    if *prev_bare_quote && part.starts_with([' ', '\t']) {
        dst.push(' ');
    }
    dst.push_str(part);
    *prev_bare_quote = is_quote && !part.ends_with([' ', '\t']);
}

fn join_level_prefixes(path: &[Container], levels: &[Prefix], first_line: bool) -> (String, bool) {
    let mut out = String::new();
    let mut bare_quote = false;
    for (c, l) in path.iter().zip(levels) {
        let part = if first_line { &l.first } else { &l.cont };
        push_prefix_part(
            &mut out,
            &mut bare_quote,
            part,
            matches!(c, Container::Quote { .. }),
        );
    }
    (out, bare_quote)
}

/// Rewrites the container prefixes on every line of an `Opaque` node's `raw`
/// from `old` to `new` when its path or item role changed.
fn rewrite_opaque_prefixes(
    raw: &mut String,
    old: &[Prefix],
    new_path: &[Container],
    new: &[Prefix],
) {
    if raw.is_empty() {
        return;
    }
    let eols: Vec<&str> = raw
        .split_inclusive('\n')
        .map(|l| {
            if l.ends_with("\r\n") {
                "\r\n"
            } else if l.ends_with('\n') {
                "\n"
            } else {
                ""
            }
        })
        .collect();
    let stripped: Vec<String> = raw
        .split_inclusive('\n')
        .enumerate()
        .map(|(idx, line)| {
            let body = line
                .strip_suffix("\r\n")
                .or_else(|| line.strip_suffix('\n'))
                .unwrap_or(line);
            strip_old_prefixes(body, old, idx == 0).into_owned()
        })
        .collect();
    *raw = format_opaque_lines(&stripped, &eols, new_path, new);
}

fn format_opaque_lines(
    stripped: &[String],
    eols: &[&str],
    path: &[Container],
    levels: &[Prefix],
) -> String {
    let (new_first, first_bare_q) = join_level_prefixes(path, levels, true);
    let (new_cont, cont_bare_q) = join_level_prefixes(path, levels, false);
    let last_quote = path
        .iter()
        .rposition(|c| matches!(c, Container::Quote { .. }));
    let blank_quote: String = match last_quote {
        Some(q) => join_level_prefixes(&path[..=q], &levels[..=q], false)
            .0
            .trim_end()
            .to_string(),
        None => String::new(),
    };
    let mut out = String::new();
    for (idx, (body, eol)) in stripped.iter().zip(eols).enumerate() {
        if idx == 0 {
            out.push_str(&new_first);
            if first_bare_q && body.starts_with([' ', '\t']) {
                out.push(' ');
            }
            out.push_str(body);
        } else if body.is_empty() {
            out.push_str(&blank_quote);
        } else {
            out.push_str(&new_cont);
            if cont_bare_q && body.starts_with([' ', '\t']) {
                out.push(' ');
            }
            out.push_str(body);
        }
        out.push_str(eol);
    }
    out
}

fn leading_ws_cols(s: &str) -> usize {
    let mut col = 0usize;
    for c in s.chars() {
        match c {
            ' ' => col += 1,
            '\t' => col += 4 - col % 4,
            _ => break,
        }
    }
    col
}

/// If `node` is an indented code block under its `syntax.levels`, returns the
/// leading column count of its first line and its 4-column-dedented body lines.
fn indented_code_lines(node: &Node) -> Option<(usize, Vec<String>)> {
    if node.is_text() || node.raw.is_empty() {
        return None;
    }
    let stripped = stripped_opaque_lines(node);
    let first = stripped.first()?;
    let lead = leading_ws_cols(first);
    if lead < 4 {
        return None;
    }
    let mut code_lines = Vec::with_capacity(stripped.len());
    for l in &stripped {
        if !l.trim().is_empty() && leading_ws_cols(l) < 4 {
            return None;
        }
        code_lines.push(strip_cols(l, 4).into_owned());
    }
    Some((lead, code_lines))
}

/// The index in the path of `prev` of the item that ends before `node`, and
/// how many containers both are in.
fn item_left(prev: &Node, node: &Node) -> Option<(usize, usize)> {
    let common = prev
        .path
        .iter()
        .zip(&node.path)
        .take_while(|(x, y)| x.key() == y.key())
        .count();
    let d = common + matches!(prev.path.get(common), Some(Container::List { .. })) as usize;
    matches!(prev.path.get(d), Some(Container::Item { .. })).then_some((d, common))
}

/// `line`, the first of a leaf that shares `common` containers with `prev`,
/// is indented so far that it would be read as part of item `d` of `prev`.
fn reaches_into(prev: &Node, d: usize, common: usize, line: &str, levels: &[Prefix]) -> bool {
    let cols = level(prev, d).map_or(2, |l| super::markdown_parse::columns(&l.cont));
    let shared = levels.get(..common).unwrap_or(&[]);
    leading_ws_cols(&strip_prefixes_by_column(line, shared, false)) >= cols
}

/// See `Format::avoid_list_swallow`.
pub(super) fn avoid_list_swallow(prev: &Node, node: &mut Node) -> bool {
    if !blank_gap(&prev.gap) {
        return false;
    }
    let Some((d, common)) = item_left(prev, node) else {
        // Two blocks of indented code would be one, and after a footnote it
        // would be a part of the note.
        let same = prev
            .path
            .iter()
            .map(Container::key)
            .eq(node.path.iter().map(Container::key));
        let takes = prev.syntax.indented || starts_note(prev);
        if same && takes && node.syntax.indented {
            if let Some((_, code_lines)) = indented_code_lines(node) {
                fence_indented(node, &code_lines);
                return true;
            }
        }
        return false;
    };
    if node.path.len() > common {
        // The first item of `node` that is not in `prev`: without the
        // columns before its marker it is as far left as its list.
        let e = common + matches!(node.path[common], Container::List { .. }) as usize;
        let Some(l) = level(node, e).filter(|l| l.first != l.cont) else {
            return false;
        };
        if !reaches_into(prev, d, 0, &l.first, &[]) {
            return false;
        }
        let old = node.syntax.levels.clone();
        let l = &mut node.syntax.levels[e];
        let lead = l.first.len() - l.first.trim_start().len();
        l.first.drain(..lead);
        l.cont = " ".repeat(super::markdown_parse::columns(&l.first).max(2));
        if e + 1 == node.path.len() {
            node.syntax.opener = l.first.clone();
            node.syntax.indent = l.cont.clone();
        }
        if !node.is_text() {
            rewrite_opaque_prefixes(&mut node.raw, &old, &node.path, &node.syntax.levels);
        }
        node.dirty = true;
        return true;
    }
    // An empty list item cannot continue across a blank line in CommonMark.
    if prev.path.len() == d + 1 && prev.is_blank_text() {
        return false;
    }
    if node.is_text() {
        // `fit_indent` does the rest.
        let heads = node.syntax.spelling.as_ref().and_then(|s| s.heads.as_ref());
        let first = match heads.and_then(|h| h.lines.first()) {
            Some(first) => first.as_str(),
            None if node.dirty => return false,
            None => node.raw.lines().next().unwrap_or(""),
        };
        let reaches = reaches_into(prev, d, common, first, &node.syntax.levels);
        node.dirty |= reaches;
        return reaches;
    }
    let first = node.raw.lines().next().unwrap_or("");
    if first.is_empty() || !reaches_into(prev, d, common, first, &node.syntax.levels) {
        return false;
    }
    let was = node.raw.clone();
    if let Some((_, code_lines)) = indented_code_lines(node) {
        fence_indented(node, &code_lines);
    } else {
        let stripped = stripped_opaque_lines(node);
        let lead = stripped.first().map_or(0, |l| leading_ws_cols(l));
        let lines: Vec<String> = stripped
            .iter()
            .map(|l| strip_cols(l, lead.min(leading_ws_cols(l))).into_owned())
            .collect();
        let eols: Vec<&str> = node
            .raw
            .split_inclusive('\n')
            .map(|l| &l[l.trim_end_matches(['\r', '\n']).len()..])
            .collect();
        let raw = format_opaque_lines(&lines, &eols, &node.path, &node.syntax.levels);
        node.syntax.fence_indent.clear();
        node.raw = raw;
    }
    node.dirty |= node.raw != was;
    node.raw != was
}

/// Writes indented code as fenced code.
fn fence_indented(node: &mut Node, code_lines: &[String]) {
    if matches!(node.kind, Kind::Code { .. }) {
        node.syntax.indented = false;
        if node.syntax.fence.is_empty() {
            node.syntax.fence = minimal_backtick_fence(code_lines);
        }
    }
    node.raw = format_fenced_code(
        code_lines,
        &node.path,
        &node.syntax.levels,
        node.syntax.crlf,
        !node.raw.ends_with('\n') && !node.raw.is_empty(),
    );
    node.dirty = true;
}

/// See `Format::fit_indent`.
pub(super) fn fit_indent(prev: &Node, node: &mut Node) {
    let Some((d, common)) = item_left(prev, node).filter(|_| blank_gap(&prev.gap)) else {
        return;
    };
    let Some(sp) = &node.syntax.spelling else {
        return;
    };
    let reaches = common == node.path.len()
        && sp.heads.as_ref().is_some_and(|h| {
            let first = h.lines.first().map_or("", String::as_str);
            reaches_into(prev, d, common, first, &node.syntax.levels)
        });
    if reaches {
        let mut sp = (**sp).clone();
        sp.heads = None;
        node.syntax.spelling = Some(std::sync::Arc::new(sp));
    }
}

fn fence_run_with(text: &str, fence_ch: char) -> usize {
    let mut max_run = 2usize;
    for l in text.lines() {
        let mut run = 0usize;
        for c in l.chars() {
            if c == fence_ch {
                run += 1;
                max_run = max_run.max(run);
            } else {
                run = 0;
            }
        }
    }
    max_run
}

fn minimal_backtick_fence(lines: &[String]) -> String {
    let mut max_ticks = 2usize;
    for l in lines {
        max_ticks = max_ticks.max(fence_run_with(l, '`'));
    }
    "`".repeat(max_ticks + 1)
}

fn format_fenced_code(
    code_lines: &[String],
    path: &[Container],
    levels: &[Prefix],
    crlf: bool,
    no_eol: bool,
) -> String {
    let fence = minimal_backtick_fence(code_lines);
    let eol = if crlf { "\r\n" } else { "\n" };
    let mut fenced = Vec::with_capacity(code_lines.len() + 2);
    fenced.push(fence.clone());
    fenced.extend(code_lines.iter().cloned());
    fenced.push(fence);
    let mut eols = vec![eol; fenced.len()];
    if no_eol {
        if let Some(last) = eols.last_mut() {
            *last = "";
        }
    }
    format_opaque_lines(&fenced, &eols, path, levels)
}

fn stripped_opaque_lines(node: &Node) -> Vec<String> {
    node.raw
        .lines()
        .enumerate()
        .map(|(idx, line)| {
            let body = line.strip_suffix('\r').unwrap_or(line);
            strip_old_prefixes(body, &node.syntax.levels, idx == 0).into_owned()
        })
        .collect()
}

pub(super) fn opaque_plain(node: &Node) -> String {
    match &node.kind {
        Kind::Text { rich, .. } => rich.text().to_string(),
        Kind::Code { text, .. } => text.clone(),
        Kind::Diagram { source, .. } => source.clone(),
        Kind::Image { alt, url, .. } => {
            if !alt.is_empty() {
                alt.clone()
            } else {
                url.clone()
            }
        }
        Kind::Table(table) => {
            let join_row = |cells: &[Rich]| {
                cells
                    .iter()
                    .map(|c| c.text())
                    .collect::<Vec<_>>()
                    .join("\t")
            };
            let mut rows = Vec::with_capacity(1 + table.rows.len());
            rows.push(join_row(&table.head));
            for r in &table.rows {
                rows.push(join_row(r));
            }
            rows.join("\n")
        }
        Kind::Rule => String::from("---"),
        Kind::Opaque => {
            if let Some(lines) = code_lines(node) {
                return lines.join("\n");
            }
            stripped_opaque_lines(node).join("\n")
        }
    }
}

pub(super) fn code_lines(node: &Node) -> Option<Vec<String>> {
    if let Kind::Code { text, .. } = &node.kind {
        if text.is_empty() && node.syntax.code_empty_fence {
            return Some(Vec::new());
        }
        return Some(text.split('\n').map(ToString::to_string).collect());
    }
    if node.is_text() || node.raw.is_empty() {
        return None;
    }
    if let Some((_, lines)) = indented_code_lines(node) {
        return Some(lines);
    }
    let stripped = stripped_opaque_lines(node);
    let first = stripped.first()?;
    let open_indent = first.bytes().take_while(|&b| b == b' ').count();
    if open_indent > 3 {
        return None;
    }
    let after_indent = &first[open_indent..];
    let fence_ch = after_indent.chars().next()?;
    if fence_ch != '`' && fence_ch != '~' {
        return None;
    }
    let open_len = after_indent.chars().take_while(|&c| c == fence_ch).count();
    if open_len < 3 {
        return None;
    }
    let info = &after_indent[open_len..];
    if fence_ch == '`' && info.contains('`') {
        return None;
    }
    let is_close = |l: &str| {
        let ind = l.bytes().take_while(|&b| b == b' ').count();
        if ind > 3 {
            return false;
        }
        let rest = &l[ind..];
        let run = rest.chars().take_while(|&c| c == fence_ch).count();
        run >= open_len && rest[run..].chars().all(|c| c == ' ' || c == '\t')
    };
    let last_idx = stripped.len().saturating_sub(1);
    if last_idx > 0 && stripped[1..last_idx].iter().any(|l| is_close(l)) {
        return None;
    }
    let end = if last_idx > 0 && is_close(&stripped[last_idx]) {
        last_idx
    } else {
        stripped.len()
    };
    let body = stripped[1..end]
        .iter()
        .map(|l| {
            let drop = l
                .bytes()
                .take(open_indent)
                .take_while(|&b| b == b' ')
                .count();
            l[drop..].to_string()
        })
        .collect();
    Some(body)
}

pub(super) fn make_code(
    id: NodeId,
    lines: &[String],
    path: Vec<Container>,
    crlf: bool,
    no_eol: bool,
) -> Node {
    let fence = minimal_backtick_fence(lines);
    let text = lines.join("\n");
    let raw = format_fenced_code(lines, &[], &[], crlf, no_eol);
    Node {
        id,
        path,
        kind: Kind::Code {
            lang: String::new(),
            text,
        },
        raw,
        gap: String::new(),
        dirty: true,
        syntax: Syntax {
            fence,
            code_empty_fence: lines.is_empty(),
            crlf,
            no_eol,
            ..Syntax::default()
        },
    }
}

pub(super) fn make_rule(id: NodeId, path: Vec<Container>, crlf: bool, no_eol: bool) -> Node {
    let eol = if no_eol {
        ""
    } else if crlf {
        "\r\n"
    } else {
        "\n"
    };
    Node {
        id,
        path,
        kind: Kind::Rule,
        raw: format!("---{eol}"),
        gap: String::new(),
        dirty: true,
        syntax: Syntax {
            crlf,
            no_eol,
            ..Syntax::default()
        },
    }
}

pub(super) fn strip_old_prefixes<'a>(
    body: &'a str,
    old: &[Prefix],
    first_line: bool,
) -> std::borrow::Cow<'a, str> {
    let mut cur = std::borrow::Cow::Borrowed(body);
    for p in old {
        if p.first.is_empty() && p.cont.is_empty() {
            continue;
        }
        let is_quote = p.cont.trim() == ">";
        let expected = if first_line { &p.first } else { &p.cont };
        if is_quote {
            let rest = if first_line {
                cur.strip_prefix(expected.as_str())
                    .or_else(|| strip_quote_prefix(&cur))
            } else {
                strip_quote_prefix(&cur)
            };
            let Some(rest) = rest else {
                break;
            };
            let keep = rest.len();
            let drop = cur.len() - keep;
            match &mut cur {
                std::borrow::Cow::Borrowed(s) => *s = &s[drop..],
                std::borrow::Cow::Owned(s) => {
                    s.drain(..drop);
                }
            }
        } else if first_line && cur.starts_with(expected.as_str()) {
            match &mut cur {
                std::borrow::Cow::Borrowed(s) => *s = &s[expected.len()..],
                std::borrow::Cow::Owned(s) => {
                    s.drain(..expected.len());
                }
            }
        } else {
            let cols = super::markdown_parse::columns(expected);
            cur = std::borrow::Cow::Owned(strip_cols(&cur, cols).into_owned());
        }
    }
    cur
}

fn strip_quote_prefix(s: &str) -> Option<&str> {
    let sp = s.len() - s.trim_start_matches(' ').len();
    if sp > 3 || !s[sp..].starts_with('>') {
        return None;
    }
    let after = &s[sp + 1..];
    Some(after.strip_prefix(' ').unwrap_or(after))
}

fn strip_cols(s: &str, target: usize) -> std::borrow::Cow<'_, str> {
    if target == 0 {
        return std::borrow::Cow::Borrowed(s);
    }
    let mut col = 0usize;
    for (i, c) in s.char_indices() {
        if col >= target {
            return std::borrow::Cow::Borrowed(&s[i..]);
        }
        match c {
            ' ' => col += 1,
            '\t' => {
                let next = col + 4 - col % 4;
                if next > target {
                    let spaces = " ".repeat(next - target);
                    return std::borrow::Cow::Owned(format!("{spaces}{}", &s[i + 1..]));
                }
                col = next;
            }
            _ => return std::borrow::Cow::Borrowed(&s[i..]),
        }
    }
    std::borrow::Cow::Borrowed("")
}

/// The prefix item `path[d]` of `node` gets: a marker like the other items'
/// when the leaf starts the item, else the item's indentation.
fn item_prefix(node: &Node, d: usize, starts: bool, place: &ItemPlace) -> Prefix {
    let key = node.path[d].key();
    if !starts {
        let cont = place
            .head
            .as_ref()
            .and_then(|h| level(h, d))
            .map(|l| l.cont.clone())
            .unwrap_or_else(|| "  ".to_string());
        return Prefix {
            key,
            first: cont.clone(),
            cont,
        };
    }
    let ordered = d
        .checked_sub(1)
        .is_some_and(|l| matches!(node.path[l], Container::List { ordered: true, .. }));
    let marker_of = |s: &Node| {
        if let Some(l) = level(s, d) {
            (l.first != l.cont && marker_char(&l.first).is_some()).then(|| l.first.clone())
        } else if s.path.len() == d + 1 && s.is_text() {
            let op = &s.syntax.opener;
            marker_char(op).is_some().then(|| item_opener(s))
        } else if d == 1 && !s.is_text() {
            let line = s.raw.lines().next().unwrap_or("");
            marker_char(line).map(|(at, _)| line[..at + 1].to_string())
        } else {
            None
        }
    };
    // Pasted items have no marker of this list yet.
    let (before, after) = place.siblings.split_at(place.before);
    let prev = before.iter().rev().find_map(marker_of);
    let next = after.iter().find_map(marker_of);
    let template = prev.clone().or(next.clone());
    let mut marker = if ordered {
        let nums: Vec<u64> = place
            .siblings
            .iter()
            .filter_map(marker_of)
            .filter_map(|m| marker_number(&m))
            .collect();
        let n = if nums.len() >= 2 && nums.iter().all(|&x| x == 1) {
            1
        } else if let Some(p) = prev.as_deref().and_then(marker_number) {
            p + 1
        } else {
            next.as_deref().and_then(marker_number).unwrap_or(1)
        };
        format_ordered_marker(template.as_deref(), n)
    } else {
        template
            .filter(|t| marker_char(t).is_some_and(|m| matches!(m.1, '-' | '*' | '+')))
            .unwrap_or_else(|| "- ".to_string())
    };
    if !marker.ends_with([' ', '\t']) {
        marker.push(' ');
    }
    let cont = " ".repeat(super::markdown_parse::columns(&marker).max(2));
    Prefix {
        key,
        first: marker,
        cont,
    }
}

fn format_ordered_marker(template: Option<&str>, n: u64) -> String {
    let mut marker = match template.and_then(|t| marker_char(t).map(|m| (t, m))) {
        Some((t, (at, delim))) if matches!(delim, '.' | ')') && n < 1_000_000_000 => {
            let lead = &t[..t.len() - t.trim_start_matches([' ', '\t']).len()];
            format!("{lead}{n}{}", &t[at..])
        }
        _ => format!("{n}. "),
    };
    if !marker.ends_with([' ', '\t']) {
        marker.push(' ');
    }
    marker
}

pub(super) fn set_list_number(node: &mut Node, d: usize, num: u64) {
    let Some(item_c) = node.path.get(d) else {
        return;
    };
    let Some(list_d) = d.checked_sub(1) else {
        return;
    };
    if !matches!(item_c, Container::Item { .. })
        || !matches!(
            node.path.get(list_d),
            Some(Container::List { ordered: true, .. })
        )
    {
        return;
    }
    let item_key = item_c.key();
    let list_key = node.path[list_d].key();
    let template = level(node, d)
        .map(|l| l.first.clone())
        .or_else(|| (d + 1 == node.path.len() && node.is_text()).then(|| item_opener(node)))
        .or_else(|| (!node.is_text()).then(|| node.raw.lines().next().unwrap_or("").to_string()));
    let marker = format_ordered_marker(template.as_deref(), num);
    let cont = " ".repeat(super::markdown_parse::columns(&marker).max(2));
    let old_levels = node.syntax.levels.clone();
    if let Some(l) = node.syntax.levels.get_mut(d).filter(|l| l.key == item_key) {
        l.first = marker.clone();
        l.cont = cont.clone();
    } else if node.syntax.levels.is_empty() && d == 1 {
        node.syntax.levels.push(Prefix {
            key: list_key,
            ..Prefix::default()
        });
        node.syntax.levels.push(Prefix {
            key: item_key,
            first: marker.clone(),
            cont: cont.clone(),
        });
    }
    if d + 1 == node.path.len() {
        node.syntax.opener = marker;
        node.syntax.indent = cont;
    }
    if !node.is_text() && old_levels != node.syntax.levels {
        rewrite_opaque_prefixes(&mut node.raw, &old_levels, &node.path, &node.syntax.levels);
    }
    node.dirty = true;
}

/// The list marker a rewritten item uses: its own, else `- `.
fn item_opener(node: &Node) -> String {
    let o = &node.syntax.opener;
    if let Some(m) = ordered_marker(o) {
        return m;
    }
    let mut chars = o.chars();
    let bullet = matches!(chars.next(), Some('-' | '*' | '+'));
    let rest: String = chars.collect();
    if bullet && rest.chars().all(|c| c == ' ' || c == '\t') && !rest.is_empty() {
        o.clone()
    } else if bullet && rest.is_empty() {
        format!("{o} ")
    } else {
        "- ".to_string()
    }
}

/// `o` when it is an ordered list marker (`12. `, `3)\t`), with the
/// whitespace after it (a space when there is none).
fn ordered_marker(o: &str) -> Option<String> {
    let digits = o.chars().take_while(char::is_ascii_digit).count();
    if digits == 0 || digits > 9 {
        return None;
    }
    let rest = &o[digits..];
    let delim = rest.chars().next().filter(|c| matches!(c, '.' | ')'))?;
    let ws = &rest[1..];
    if !ws.chars().all(|c| c == ' ' || c == '\t') {
        return None;
    }
    Some(if ws.is_empty() {
        format!("{}{delim} ", &o[..digits])
    } else {
        o.to_string()
    })
}

/// The first-line and continuation prefixes of the first `upto`
/// containers of a node's path.
fn prefixes_to(node: &Node, upto: usize) -> (String, String) {
    let (mut first, mut cont) = (String::new(), String::new());
    let (mut first_bare_q, mut cont_bare_q) = (false, false);
    let n = node.path.len();
    for (k, c) in node.path.iter().enumerate().take(upto) {
        let lv = level(node, k);
        match c {
            Container::List { .. } => {}
            Container::Quote { .. } => {
                let ok = |q: &&String| q.trim() == ">";
                let q = lv
                    .map(|l| &l.cont)
                    .filter(ok)
                    .cloned()
                    .unwrap_or_else(|| "> ".to_string());
                let f = lv
                    .map(|l| &l.first)
                    .filter(ok)
                    .cloned()
                    .unwrap_or(q.clone());
                push_prefix_part(&mut first, &mut first_bare_q, &f, true);
                push_prefix_part(&mut cont, &mut cont_bare_q, &q, true);
            }
            Container::Item { .. } => {
                let (f, c) = match lv {
                    Some(l) => (l.first.clone(), l.cont.clone()),
                    None if k + 1 == n => {
                        let indent = if node.syntax.indent.is_empty() {
                            " ".repeat(item_opener(node).chars().count())
                        } else {
                            node.syntax.indent.clone()
                        };
                        (item_opener(node), indent)
                    }
                    None => ("  ".to_string(), "  ".to_string()),
                };
                push_prefix_part(&mut first, &mut first_bare_q, &f, false);
                push_prefix_part(&mut cont, &mut cont_bare_q, &c, false);
            }
        }
    }
    (first, cont)
}

/// The task box a rewritten first leaf of a task item writes: the
/// author's while it says the same, else `[x] ` or `[ ] `.
fn task_box(node: &Node) -> Option<String> {
    let t = node.syntax.task.as_ref()?;
    let said = t.raw.get(..3).map(|b| match b {
        "[ ]" => Some(false),
        "[x]" | "[X]" => Some(true),
        _ => None,
    });
    let ws = t.raw.get(3..).unwrap_or("");
    let kept = said.flatten() == Some(t.checked)
        && !ws.is_empty()
        && ws.chars().all(|c| c == ' ' || c == '\t');
    Some(if kept {
        t.raw.clone()
    } else if t.checked {
        "[x] ".to_string()
    } else {
        "[ ] ".to_string()
    })
}

fn atx_opener(node: &Node, level: u8) -> String {
    let o = node.syntax.opener.trim_start_matches(' ');
    let hashes = "#".repeat(level as usize);
    let rest = o.trim_start_matches('#');
    if !node.syntax.setext
        && o.len() - rest.len() == level as usize
        && !rest.is_empty()
        && rest.chars().all(|c| c == ' ' || c == '\t')
    {
        format!("{hashes}{rest}")
    } else {
        format!("{hashes} ")
    }
}

pub(super) fn write_node(node: &Node) -> String {
    let eol = if node.syntax.crlf { "\r\n" } else { "\n" };
    let (role, rich) = match &node.kind {
        Kind::Text { role, rich } => (*role, rich),
        Kind::Code { lang, text } => return write_code_block(node, lang, text, eol),
        Kind::Diagram { kind, source } => return write_diagram_block(node, *kind, source, eol),
        Kind::Table(table) => return write_table_block(node, table, eol),
        Kind::Image {
            url,
            alt,
            title,
            link,
        } => return write_image_block(node, url, alt, title, link.as_deref(), eol),
        Kind::Rule => return write_rule_block(node, eol),
        Kind::Opaque => return node.raw.clone(),
    };
    let blank = rich.is_blank();
    let source = if blank {
        String::new()
    } else {
        source_of(node, rich)
    };
    let item = node.is_item();
    let (mut first, cont) = prefixes_to(node, node.path.len());
    // An empty task item cannot be written: `- [ ]` alone reads as the
    // text `[ ]`. It is written as an empty item until it has text.
    if let Some(b) = task_box(node).filter(|_| !blank) {
        first.push_str(&b);
    }
    if let Some(c) = &node.syntax.callout {
        first.push_str(if blank { c.raw.trim_end() } else { &c.raw });
        if !blank && !c.raw.ends_with([' ', '\t']) {
            first.push(' ');
        }
    }
    let lines = source.split('\n').count();
    let kept = heads_of(node, lines).filter(|_| !blank);
    let mut out = String::new();
    // The text, each line behind its prefix. `opener`: a heading marker,
    // part of what was read before the first line.
    let body = |out: &mut String, opener: &str| {
        for (k, line) in source.split('\n').enumerate() {
            if k > 0 {
                out.push_str(eol);
            }
            match kept {
                Some(heads) => out.push_str(&heads[k]),
                None if k == 0 => {
                    out.push_str(&first);
                    out.push_str(opener);
                }
                None => out.push_str(&cont),
            }
            out.push_str(line);
        }
    };
    match role {
        Role::Heading(level) if writes_setext(node, level) => {
            body(&mut out, "");
            let ch = if level == 1 { '=' } else { '-' };
            let mut under = node.syntax.closer.as_str();
            if !node.path.is_empty() {
                // The recorded line has the markers of its containers.
                under = under.trim_start_matches(['>', ' ', '\t']);
            }
            let under = if !under.trim().is_empty() && under.trim().chars().all(|c| c == ch) {
                under.to_string()
            } else {
                ch.to_string().repeat(3)
            };
            out.push_str(eol);
            out.push_str(&cont);
            out.push_str(&under);
        }
        Role::Heading(level) => {
            if blank {
                out.push_str(&first);
                out.push_str(atx_opener(node, level).trim_end());
            } else {
                body(&mut out, &atx_opener(node, level));
                let closer = node.syntax.closer.trim();
                if !closer.is_empty() && closer.chars().all(|c| c == '#') {
                    out.push_str(&node.syntax.closer);
                }
            }
        }
        Role::Paragraph if !blank => body(&mut out, ""),
        Role::Paragraph if node.callout().is_some() => out.push_str(&first),
        Role::Paragraph if item && !is_later_leaf(node) => {
            // An empty quote in an item would not read as text.
            let last = node
                .path
                .iter()
                .rposition(|c| matches!(c, Container::Item { .. }));
            let to_item = prefixes_to(node, last.map_or(0, |d| d + 1)).0;
            out.push_str(to_item.trim_end());
        }
        // An empty paragraph is nothing in Markdown.
        Role::Paragraph => return String::new(),
    }
    if !node.syntax.no_eol {
        out.push_str(eol);
    }
    out
}

/// How much is escaped. The first that reads back is used (see
/// `markdown_spell`).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Care {
    /// Only what always needs it: a backslash before punctuation, a `|` in
    /// a table cell.
    None,
    /// What could be syntax where it stands.
    Some,
    /// Every character that is ever syntax.
    Full,
}

/// `rich` as inline Markdown, lines joined by `\n`.
pub(super) fn write_inline(rich: &Rich, ctx: Context, care: Care) -> String {
    let line_break = (ctx == Context::Block).then_some("\n");
    inline(rich, line_break, ctx, care, false, &mut false)
}

/// `rich` with everything escaped. A letter in a word next to a run is
/// written as a reference only when the text would read wrong without it
/// (`inline`).
pub(super) fn full_spelling(rich: &Rich, ctx: Context, reads: impl Fn(&str) -> bool) -> String {
    let line_break = (ctx == Context::Block).then_some("\n");
    let mut skipped = false;
    let out = inline(rich, line_break, ctx, Care::Full, false, &mut skipped);
    if (!skipped && !out.contains("\\[")) || reads(&out) {
        return out;
    }
    // Escaped brackets around what looks like a formula are one: `\[a = b\]`.
    let brackets = |s: &str| s.replace("\\[", "&#91;");
    let referenced = brackets(&out);
    if reads(&referenced) {
        return referenced;
    }
    let out = inline(rich, line_break, ctx, Care::Full, true, &mut skipped);
    let referenced = brackets(&out);
    if !reads(&out) && reads(&referenced) {
        return referenced;
    }
    out
}

#[derive(Clone, Copy, PartialEq)]
pub(super) enum Context {
    /// Paragraph, item or setext heading text.
    Block,
    /// ATX heading: one line, a trailing `#` run must not close it.
    Atx,
    /// Table cell: single-line, `|` inside inline code is escaped as `\|`.
    TableCell,
}

/// The inverse of [`write_prefixed_lines`]: `text`, the written Markdown
/// of `node`, without the node's container prefixes (quote markers, item
/// markers and item indentation), lines joined by `\n`. A line without the
/// prefix (a lazy continuation line) is kept as it is.
pub(super) fn strip_prefixed_lines(node: &Node, text: &str) -> String {
    let levels_ok = node.syntax.levels.len() == node.path.len()
        && node
            .path
            .iter()
            .zip(&node.syntax.levels)
            .all(|(c, p)| c.key() == p.key);
    let (first, cont) = if node.path.is_empty() || levels_ok {
        (String::new(), String::new())
    } else {
        prefixes_to(node, node.path.len())
    };
    text.lines()
        .enumerate()
        .map(|(idx, line)| {
            let body = line.strip_suffix('\r').unwrap_or(line);
            if node.path.is_empty() {
                return body.to_string();
            }
            if levels_ok {
                return strip_prefixes_by_column(body, &node.syntax.levels, idx == 0);
            }
            let pref = if idx == 0 { &first } else { &cont };
            body.strip_prefix(pref.as_str())
                .or_else(|| (body == pref.trim_end_matches([' ', '\t'])).then_some(""))
                .unwrap_or(body)
                .to_string()
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// `strip_old_prefixes` with the parser's column rules (review r3 #6): a
/// tab after `>` gives one column to the marker, and the columns left of
/// it stay as spaces; item indentation is counted from the column the
/// prefixes before it end at.
fn strip_prefixes_by_column(body: &str, old: &[Prefix], first_line: bool) -> String {
    let mut cur = body.to_string();
    let mut col = 0usize;
    for p in old {
        if p.first.is_empty() && p.cont.is_empty() {
            continue;
        }
        let expected = if first_line { &p.first } else { &p.cont };
        if p.cont.trim() == ">" {
            // Up to three columns of indentation before the marker, a
            // tab counted to its next stop (review r4 #6).
            let mut at = col;
            let mut sp = 0;
            for ch in cur.chars() {
                match ch {
                    ' ' => at += 1,
                    '\t' => at += 4 - at % 4,
                    _ => break,
                }
                sp += 1;
            }
            if at - col > 3 || !cur[sp..].starts_with('>') {
                break;
            }
            col = at + 1;
            let after = &cur[sp + 1..];
            cur = if let Some(rest) = after.strip_prefix(' ') {
                col += 1;
                rest.to_string()
            } else if let Some(rest) = after.strip_prefix('\t') {
                let width = 4 - col % 4;
                col += 1;
                format!("{}{rest}", " ".repeat(width - 1))
            } else {
                after.to_string()
            };
        } else if first_line && !expected.is_empty() && cur.starts_with(expected.as_str()) {
            // An item marker on the first line, as written.
            col = expected
                .chars()
                .fold(col, |c, ch| if ch == '\t' { c + 4 - c % 4 } else { c + 1 });
            cur = cur[expected.len()..].to_string();
        } else {
            let want = super::markdown_parse::columns(expected);
            let (rest, end) = strip_cols_from(&cur, col, want);
            cur = rest;
            col = end;
        }
    }
    cur
}

/// `s` starts at column `start`; drops up to `n` columns of leading
/// blanks, a tab cut at the end leaving its other columns as spaces.
/// Returns the rest and the column it starts at.
fn strip_cols_from(s: &str, start: usize, n: usize) -> (String, usize) {
    let target = start + n;
    let mut col = start;
    for (i, c) in s.char_indices() {
        if col >= target {
            return (s[i..].to_string(), col);
        }
        match c {
            ' ' => col += 1,
            '\t' => {
                let next = col + 4 - col % 4;
                if next > target {
                    let spaces = " ".repeat(next - target);
                    return (format!("{spaces}{}", &s[i + 1..]), target);
                }
                col = next;
            }
            _ => return (s[i..].to_string(), col),
        }
    }
    (String::new(), col)
}

fn write_prefixed_lines(node: &Node, lines: &[String], eol: &str) -> String {
    if !node.path.is_empty()
        && node.syntax.levels.len() == node.path.len()
        && node
            .path
            .iter()
            .zip(&node.syntax.levels)
            .all(|(c, p)| c.key() == p.key)
    {
        let mut eols = vec![eol; lines.len()];
        if node.syntax.no_eol {
            if let Some(last) = eols.last_mut() {
                *last = "";
            }
        }
        return format_opaque_lines(lines, &eols, &node.path, &node.syntax.levels);
    }
    let (first, cont) = prefixes_to(node, node.path.len());
    let mut out = String::new();
    for (idx, line) in lines.iter().enumerate() {
        let pref = if idx == 0 { &first } else { &cont };
        if line.is_empty() && idx > 0 {
            out.push_str(pref.trim_end_matches([' ', '\t']));
        } else {
            out.push_str(pref);
            out.push_str(line);
        }
        if idx + 1 < lines.len() || !node.syntax.no_eol {
            out.push_str(eol);
        }
    }
    out
}

fn write_fenced_lines(
    node: &Node,
    info: &str,
    body: &str,
    empty_zero_lines: bool,
    eol: &str,
) -> String {
    let mut fence_ch = node
        .syntax
        .fence
        .chars()
        .next()
        .filter(|&c| c == '`' || c == '~')
        .unwrap_or('`');
    if fence_ch == '`' && info.contains('`') {
        fence_ch = '~';
    }
    let min_len = node.syntax.fence.len().max(3);
    let needed = fence_run_with(body, fence_ch) + 1;
    let fence = fence_ch.to_string().repeat(min_len.max(needed));
    let indent = if node.syntax.fence_indent.len() <= 3
        && node.syntax.fence_indent.bytes().all(|b| b == b' ')
    {
        node.syntax.fence_indent.as_str()
    } else {
        ""
    };
    let ws = if info.is_empty() {
        ""
    } else if !node.syntax.fence_ws.is_empty()
        && node.syntax.fence_ws.chars().all(|c| c == ' ' || c == '\t')
    {
        node.syntax.fence_ws.as_str()
    } else {
        ""
    };
    let mut lines = Vec::new();
    lines.push(format!("{indent}{fence}{ws}{info}"));
    if !(body.is_empty() && empty_zero_lines) {
        for l in body.split('\n') {
            lines.push(format!("{indent}{l}"));
        }
    }
    lines.push(format!("{indent}{fence}"));
    write_prefixed_lines(node, &lines, eol)
}

fn write_code_block(node: &Node, lang: &str, text: &str, eol: &str) -> String {
    // Blank lines at its ends are not part of an indented block.
    let full = |l: Option<&str>| l.is_some_and(|l| !l.trim().is_empty());
    let fits = full(text.split('\n').next()) && full(text.split('\n').next_back());
    if node.syntax.indented && lang.is_empty() && fits {
        let lines: Vec<String> = text
            .split('\n')
            .map(|l| {
                if l.is_empty() {
                    String::new()
                } else {
                    format!("    {l}")
                }
            })
            .collect();
        return write_prefixed_lines(node, &lines, eol);
    }
    write_fenced_lines(node, lang, text, node.syntax.code_empty_fence, eol)
}

/// A line that would read as block syntax (a list item, heading, quote,
/// setext underline, rule, fence, HTML or table) where a paragraph goes on.
/// In display math such a line is written behind `MATH_GUARD`: four
/// spaces are a paragraph continuation, never a block.
pub(super) fn reads_as_block_start(line: &str) -> bool {
    let t = line.trim_start_matches([' ', '\t']);
    let Some(c) = t.chars().next() else {
        return false;
    };
    if "-+*#>=_<~`|".contains(c) {
        return true;
    }
    let digits = t.bytes().take_while(u8::is_ascii_digit).count();
    digits > 0 && matches!(t.as_bytes().get(digits), Some(b'.' | b')'))
}

pub(super) const MATH_GUARD: &str = "    ";

/// The math source as written: every line after the first that would read
/// as block syntax gets `MATH_GUARD` (`unprotect_math` takes it off).
fn protect_math(source: &str) -> String {
    let mut out = String::with_capacity(source.len());
    for (k, line) in source.split('\n').enumerate() {
        if k > 0 {
            out.push('\n');
            if reads_as_block_start(line) {
                out.push_str(MATH_GUARD);
            }
        }
        out.push_str(line);
    }
    out
}

fn write_diagram_block(node: &Node, kind: DiagramKind, source: &str, eol: &str) -> String {
    if kind == DiagramKind::Math {
        let framed = if source.is_empty() {
            String::from("$$\n$$")
        } else {
            format!("$${}$$", protect_math(source))
        };
        let mut lines: Vec<String> = framed.split('\n').map(ToString::to_string).collect();
        if let Some(b) = task_box(node) {
            lines[0].insert_str(0, &b);
        }
        return write_prefixed_lines(node, &lines, eol);
    }
    let info = if !node.syntax.diagram_info.is_empty() {
        node.syntax.diagram_info.as_str()
    } else {
        match kind {
            DiagramKind::Mermaid => "mermaid",
            DiagramKind::Dot => "dot",
            DiagramKind::Math => "math",
        }
    };
    write_fenced_lines(node, info, source, node.syntax.code_empty_fence, eol)
}

fn write_image_block(
    node: &Node,
    url: &str,
    alt: &str,
    title: &str,
    link: Option<&str>,
    eol: &str,
) -> String {
    let mut img = String::from("![");
    // Not at a line start: only the inline escapes apply.
    let mut line_start = false;
    escape(
        alt,
        0..alt.len(),
        (&[], &[]),
        None,
        (Context::Block, Care::Full),
        &mut line_start,
        &mut img,
    );
    img.push_str("](");
    write_url(url, false, &mut img);
    if !title.is_empty() {
        img.push_str(" \"");
        for c in title.chars() {
            if matches!(c, '\\' | '"') {
                img.push('\\');
            }
            img.push(c);
        }
        img.push('"');
    }
    img.push(')');
    let line = match link {
        Some(href) => {
            let mut out = format!("[{img}](");
            write_url(href, false, &mut out);
            out.push(')');
            out
        }
        None => img,
    };
    let line = task_box(node).unwrap_or_default() + &line;
    write_prefixed_lines(node, &[line], eol)
}

/// See `Format::guard_opening`.
pub(super) fn guard_opening(first: &mut Node, mut rest: &mut dyn Iterator<Item = &str>) {
    let opens = |t: &str| t.lines().next() == Some("---");
    if matches!(first.kind, Kind::Rule)
        && first.path.is_empty()
        && (opens(&first.raw) || opens(&write_node(first)))
        && (&mut rest).any(|t| t.lines().any(|l| l == "---" || l == "..."))
    {
        first.syntax.rule_marker = "***".to_string();
        first.dirty = true;
    }
}

fn write_rule_block(node: &Node, eol: &str) -> String {
    let marker = if !node.syntax.rule_marker.is_empty() {
        node.syntax.rule_marker.as_str()
    } else {
        "---"
    };
    // `- ---` and `* ***` are rules, not items: another character.
    let bullet = prefixes_to(node, node.path.len()).0;
    let same = |c: char| marker.starts_with(c) && bullet.trim_end().ends_with(c);
    let marker = match () {
        _ if same('-') => "***",
        _ if same('*') => "---",
        _ => marker,
    };
    let indent = if node.syntax.fence_indent.len() <= 3
        && node.syntax.fence_indent.bytes().all(|b| b == b' ')
    {
        node.syntax.fence_indent.as_str()
    } else {
        ""
    };
    write_prefixed_lines(node, &[format!("{indent}{marker}")], eol)
}

/// A table row. `was`: the row before the edit, whose cells are kept as
/// they are where they still read as `cells`.
fn format_table_row(cells: &[Rich], was: Option<&str>, place: Place<'_>) -> String {
    let kept = was.map_or_else(
        || vec![None; cells.len()],
        |line| super::markdown_spell::row_sources(line, cells, place),
    );
    let mut out = String::from("|");
    for (cell, kept) in cells.iter().zip(kept) {
        match kept {
            Some(source) => {
                out.push_str(source);
                out.push('|');
            }
            None => {
                out.push(' ');
                out.push_str(&canonical(cell, place));
                out.push_str(" |");
            }
        }
    }
    out
}

fn format_table_delim(align: &[Alignment]) -> String {
    let mut out = String::from("|");
    for a in align {
        let cell = match a {
            Alignment::None => "---",
            Alignment::Left => ":---",
            Alignment::Center => ":---:",
            Alignment::Right => "---:",
        };
        out.push(' ');
        out.push_str(cell);
        out.push_str(" |");
    }
    out
}

fn write_table_block(node: &Node, table: &Table, eol: &str) -> String {
    let ts = node.syntax.table.as_ref();
    let old_levels = ts.map_or(&[][..], |t| t.levels.as_slice());
    // A clean line read from the file: its row without the old prefixes.
    let unprefixed = |raw: &str, first: bool| {
        let (body, _) = split_eol(raw);
        strip_old_prefixes(body, old_levels, first).into_owned()
    };
    let mut lines = Vec::with_capacity(2 + table.rows.len());
    let mut raws: Vec<Option<&str>> = Vec::with_capacity(2 + table.rows.len());
    match ts.filter(|t| !t.head_dirty) {
        Some(t) => {
            lines.push(unprefixed(&t.head_line, true));
            raws.push(Some(&t.head_line));
        }
        None => {
            lines.push(format_table_row(
                &table.head,
                ts.map(|t| unprefixed(&t.head_line, true)).as_deref(),
                Place::cell(node.syntax.refs.as_deref()),
            ));
            raws.push(None);
        }
    }
    match ts.filter(|t| !t.delim_dirty) {
        Some(t) => {
            lines.push(unprefixed(&t.delim_line, false));
            raws.push(Some(&t.delim_line));
        }
        None => {
            lines.push(format_table_delim(&table.align));
            raws.push(None);
        }
    }
    for (idx, row) in table.rows.iter().enumerate() {
        match ts.and_then(|t| t.body_lines.get(idx)).filter(|(_, d)| !*d) {
            Some((raw, _)) => {
                lines.push(unprefixed(raw, false));
                raws.push(Some(raw));
            }
            None => {
                lines.push(format_table_row(
                    row,
                    ts.and_then(|t| t.body_lines.get(idx))
                        .map(|(raw, _)| unprefixed(raw, false))
                        .as_deref(),
                    Place::cell(node.syntax.refs.as_deref()),
                ));
                raws.push(None);
            }
        }
    }
    let written = write_prefixed_lines(node, &lines, eol);
    // While the recorded prefixes still fit the node, a clean line is
    // written back byte for byte (a lazy `>`, a CRLF among LF lines).
    let fits = ts.is_some_and(|t| {
        t.levels == node.syntax.levels
            && node.path.len() == t.levels.len()
            && node
                .path
                .iter()
                .zip(&t.levels)
                .all(|(c, p)| c.key() == p.key)
    });
    if !fits {
        return written;
    }
    let n = lines.len();
    let mut out = String::with_capacity(written.len());
    for (k, line) in written.split_inclusive('\n').enumerate() {
        match raws.get(k).copied().flatten() {
            Some(raw) => {
                let (body, own) = split_eol(raw);
                out.push_str(body);
                if k + 1 < n || !node.syntax.no_eol {
                    out.push_str(if own.is_empty() { eol } else { own });
                }
            }
            None => out.push_str(line),
        }
    }
    out
}

/// A line and its line end (`""` when it has none).
fn split_eol(line: &str) -> (&str, &str) {
    if let Some(b) = line.strip_suffix("\r\n") {
        (b, "\r\n")
    } else if let Some(b) = line.strip_suffix('\n') {
        (b, "\n")
    } else {
        (line, "")
    }
}

#[derive(PartialEq, Clone)]
enum Open {
    Link(Arc<str>, Option<Arc<LinkForm>>),
    Bold(Delim),
    Italic(Delim),
    Strike(StrikeDelim),
    Highlight,
    /// A link written with its text as one piece (`[[Note]]`, `[^1]`).
    Piece(Arc<str>),
}

/// What is not a delimiter run of CommonMark.
fn is_run(tag: &Open) -> bool {
    !matches!(tag, Open::Link(..) | Open::Highlight | Open::Piece(_))
}

fn wanted(m: &Marks, care: Care) -> Vec<Open> {
    let mut want = Vec::new();
    if let Some(url) = &m.link {
        // Where the label of a link does not read well, its address does.
        let form = m.form.as_ref().map(|f| match f.label() {
            Some(_) if care == Care::Full => Arc::new(LinkForm {
                title: f.title.clone(),
                by: LinkBy::Url,
            }),
            _ => f.clone(),
        });
        want.push(Open::Link(url.clone(), form));
    }
    if m.bold {
        want.push(Open::Bold(m.strong_delim));
    }
    if m.italic {
        want.push(Open::Italic(m.delim));
    }
    if m.strike {
        want.push(Open::Strike(m.strike_delim));
    }
    if m.highlight {
        want.push(Open::Highlight);
    }
    want
}

/// The same span written with the other emphasis character.
fn flip(tag: &Open) -> Open {
    let other = |d: &Delim| match d {
        Delim::Star => Delim::Underscore,
        Delim::Underscore => Delim::Star,
    };
    match tag {
        Open::Bold(d) => Open::Bold(other(d)),
        Open::Italic(d) => Open::Italic(other(d)),
        t => t.clone(),
    }
}

fn delim_str(d: Delim, n: usize) -> &'static str {
    match (d, n) {
        (Delim::Star, 1) => "*",
        (Delim::Star, _) => "**",
        (Delim::Underscore, 1) => "_",
        (Delim::Underscore, _) => "__",
    }
}

fn open_str(tag: &Open) -> &'static str {
    match tag {
        Open::Link(..) => "[",
        Open::Bold(d) => delim_str(*d, 2),
        Open::Italic(d) => delim_str(*d, 1),
        Open::Strike(StrikeDelim::Double) => "~~",
        Open::Strike(StrikeDelim::Single) => "~",
        Open::Highlight => "==",
        Open::Piece(_) => "",
    }
}

/// `link`: where the text of the link starts in `out`.
fn close_into(tag: &Open, (ctx, care): (Context, Care), link: usize, out: &mut String) {
    if *tag == Open::Highlight {
        part_from_equals(out);
    }
    match tag {
        Open::Link(url, form) => {
            let form = form.as_deref();
            if let Some(label) = form.and_then(LinkForm::label) {
                // The text is still the label.
                let same = out.get(link..) == Some(label);
                match form.map(|f| &f.by) {
                    // `[a]` right before a `(` or a `:` is something else.
                    Some(LinkBy::Shortcut(_)) if same && care == Care::None => out.push(']'),
                    Some(LinkBy::Shortcut(_) | LinkBy::Collapsed(_)) if same => out.push_str("][]"),
                    _ => out.extend(["][", label, "]"]),
                }
                return;
            }
            out.push_str("](");
            write_url(url, ctx == Context::TableCell, out);
            if let Some(f) = form.filter(|f| !f.title.is_empty()) {
                out.push_str(" \"");
                for c in f.title.chars() {
                    if matches!(c, '"' | '\\' | '&') || (c == '|' && ctx == Context::TableCell) {
                        out.push('\\');
                    }
                    out.push(c);
                }
                out.push('"');
            }
            out.push(')');
        }
        other => out.push_str(open_str(other)),
    }
}

/// An `=` of the text right before a `==` is escaped: `===` is no mark.
fn part_from_equals(out: &mut String) {
    if out.ends_with('=') && !out.ends_with("\\=") && !out.ends_with("==") {
        out.insert(out.len() - 1, '\\');
    }
}

/// In a table cell (`in_cell`) a `|` is written `\|`: the row is split
/// into cells before the link is read.
fn write_url(url: &str, in_cell: bool, out: &mut String) {
    let mut depth = 0i32;
    let balanced = url.chars().all(|c| {
        match c {
            '(' => depth += 1,
            ')' => depth -= 1,
            _ => {}
        }
        depth >= 0
    }) && depth == 0;
    // `&amp;` in an address is no `&`.
    let entity = |at: usize| {
        let name = &url[at + 1..];
        let end = name.find(|c: char| !(c.is_ascii_alphanumeric() || c == '#'));
        end.is_some_and(|e| e > 0 && name[e..].starts_with(';'))
    };
    let plain = balanced
        && !url.is_empty()
        && !url
            .chars()
            .any(|c| c.is_whitespace() || c == '<' || c == '>' || c == '\\');
    if plain {
        for (at, c) in url.char_indices() {
            if in_cell && c == '|' || c == '&' && entity(at) {
                out.push('\\');
            }
            out.push(c);
        }
    } else {
        out.push('<');
        for (at, c) in url.char_indices() {
            let special = matches!(c, '<' | '>' | '\\') || c == '&' && entity(at);
            if special || (in_cell && c == '|') {
                out.push('\\');
            }
            out.push(c);
        }
        out.push('>');
    }
}

/// The runs as they are written: each bold, italic or strike span uses one
/// delimiter for its whole length (the author's, else `*` where `_` could
/// not open or close), and whitespace at the edges of a span moves outside
/// it, where delimiters could not open or close.
fn segments(rich: &Rich) -> Vec<(std::ops::Range<usize>, Marks)> {
    let text = rich.text();
    let runs: Vec<(std::ops::Range<usize>, Marks)> =
        rich.runs().map(|(r, m)| (r, m.clone())).collect();
    let word = |c: Option<char>| c.is_some_and(|c| c.is_alphanumeric());
    // (kind, span, delimiter, strike delimiter)
    let mut spans: Vec<(MarkKind, std::ops::Range<usize>, Delim, StrikeDelim)> = Vec::new();
    for kind in [
        MarkKind::Bold,
        MarkKind::Italic,
        MarkKind::Strike,
        MarkKind::Highlight,
    ] {
        let mut k = 0;
        while k < runs.len() {
            if !runs[k].1.get(kind) {
                k += 1;
                continue;
            }
            let first = &runs[k].1;
            let delim = match kind {
                MarkKind::Bold => first.strong_delim,
                _ => first.delim,
            };
            let tildes = first.strike_delim;
            let start = runs[k].0.start;
            while k < runs.len() && runs[k].1.get(kind) {
                k += 1;
            }
            let end = runs[k - 1].0.end;
            let body = &text[start..end];
            let lead = body.len() - body.trim_start().len();
            let trail = body.len() - body.trim_end().len();
            let (a, b) = (start + lead, end - trail);
            if a >= b {
                continue;
            }
            let outside = word(text[..a].chars().next_back()) || word(text[b..].chars().next());
            let delim = if outside { Delim::Star } else { delim };
            spans.push((kind, a..b, delim, tildes));
        }
    }
    let mut cuts: Vec<usize> = runs.iter().map(|r| r.0.start).collect();
    cuts.extend(spans.iter().flat_map(|s| [s.1.start, s.1.end]));
    cuts.push(text.len());
    cuts.sort_unstable();
    cuts.dedup();
    let mut out: Vec<(std::ops::Range<usize>, Marks)> = Vec::new();
    for w in cuts.windows(2) {
        let (a, b) = (w[0], w[1]);
        if a >= b {
            continue;
        }
        let base = &runs
            .iter()
            .find(|r| r.0.start <= a && a < r.0.end)
            .unwrap()
            .1;
        let mut m = Marks {
            code: base.code,
            link: base.link.clone(),
            form: base.form.clone(),
            math: base.math.clone(),
            twin: base.twin,
            ..Marks::default()
        };
        for (kind, span, delim, tildes) in &spans {
            if span.start <= a && a < span.end {
                m.set(*kind, true);
                match kind {
                    MarkKind::Bold => m.strong_delim = *delim,
                    MarkKind::Italic => m.delim = *delim,
                    MarkKind::Strike => m.strike_delim = *tildes,
                    _ => {}
                }
            }
        }
        match out.last_mut() {
            Some((r, last)) if *last == m => r.end = b,
            _ => out.push((a..b, m)),
        }
    }
    out
}

/// Highlights that go on where another style starts or ends are written as
/// one on each side, and a `==` cannot stand next to a blank there: such
/// blanks lose the mark, which does not show on them.
fn part_marks(
    text: &str,
    segs: Vec<(std::ops::Range<usize>, Marks)>,
) -> Vec<(std::ops::Range<usize>, Marks)> {
    let mut out = Vec::with_capacity(segs.len());
    for (k, (r, m)) in segs.iter().enumerate() {
        let goes_on = |j: Option<usize>| j.and_then(|j| segs.get(j)).is_some_and(|s| s.1.highlight);
        if !m.highlight || m.code {
            out.push((r.clone(), m.clone()));
            continue;
        }
        let body = &text[r.clone()];
        let (mut a, mut b) = (r.start, r.end);
        if goes_on(k.checked_sub(1)) {
            a = r.end - body.trim_start().len();
        }
        if goes_on(Some(k + 1)) && a < b {
            b = r.start + body.trim_end().len();
        }
        let mut plain = m.clone();
        plain.highlight = false;
        for (part, marks) in [(r.start..a, &plain), (a..b, m), (b..r.end, &plain)] {
            if !part.is_empty() {
                out.push((part, marks.clone()));
            }
        }
    }
    out
}

/// Breaks that can be written as line ends: not at the edges of the text
/// (an empty first or last line would end the block) and not right after
/// another written break (an empty line would end the paragraph).
fn written_breaks(rich: &Rich) -> Vec<usize> {
    let len = rich.len();
    let mut out: Vec<usize> = Vec::new();
    for &b in rich.breaks() {
        if b == 0 || b + 1 >= len {
            continue;
        }
        if out.last().is_some_and(|&p| p + 1 == b) {
            continue;
        }
        out.push(b);
    }
    out
}

/// The Markdown of marked text. `line_break` is written at each kept soft
/// break (with the continuation prefix); `None` writes a space. `refs`
/// writes the in-word references below; without it `skipped` is set where
/// one was left out.
fn inline(
    rich: &Rich,
    line_break: Option<&str>,
    ctx: Context,
    care: Care,
    refs: bool,
    skipped: &mut bool,
) -> String {
    let text = rich.text();
    let breaks = &written_breaks(rich)[..];
    let mut out = String::new();
    // The open spans as the model wants them, and as written: a span
    // reopened where a run of its character just closed is written with
    // the other character (`flip`).
    let mut stack: Vec<Open> = Vec::new();
    let mut written: Vec<Open> = Vec::new();
    let mut line_start = true;
    // Where the text of the last link starts.
    let mut link_at = 0;
    // Where the last formula or note ends.
    let mut piece_end = usize::MAX;
    // Emphasis and strike delimiters written: (byte in `out`, length,
    // closing).
    let mut delims: Vec<(usize, usize, bool)> = Vec::new();
    let mut segs = segments(rich);
    if care != Care::None {
        segs = part_marks(text, segs);
    }
    for (s, (range, m)) in segs.iter().enumerate() {
        let (range, m) = (range.clone(), m);
        let mut want = wanted(m, care);
        // A link with syntax of its own is written as a whole, inside every
        // style it has.
        let alone = |k: usize| {
            segs.get(k)
                .is_none_or(|(_, o)| (&o.link, &o.form) != (&m.link, &m.form))
        };
        let piece = m
            .link
            .as_ref()
            .filter(|u| {
                // `![[…]]` reads back as it is (see `fit_links`).
                let embed = m.form.as_deref().is_some_and(|f| f.by == LinkBy::Embed);
                care != Care::Full || embed || !u.starts_with(WIKI_SCHEME)
            })
            .filter(|_| !m.code && alone(s + 1) && (s == 0 || alone(s - 1)))
            .and_then(|url| {
                let text = &text[range.clone()];
                match m.form.as_deref().map(|f| &f.by) {
                    Some(LinkBy::Auto) => {
                        let own = care != Care::Full
                            && !text.contains('|')
                            && auto_url(text).as_deref() == Some(&**url);
                        own.then(|| format!("<{text}>"))
                    }
                    Some(LinkBy::Embed) => written_link(url, text, ctx == Context::TableCell)
                        .map(|link| format!("!{link}")),
                    Some(_) => None,
                    None => written_link(url, text, ctx == Context::TableCell),
                }
            });
        if let (Some(_), Some(url)) = (&piece, &m.link) {
            want[0] = Open::Piece(url.clone());
        }
        // A span that lasts longer opens outside, so it is not closed and
        // opened again where a shorter one ends.
        let extent = |tag: &Open| {
            segs[s..]
                .iter()
                .take_while(|(_, m)| wanted(m, care).contains(tag))
                .count()
        };
        want.sort_by_key(|t| (matches!(t, Open::Piece(_)), std::cmp::Reverse(extent(t))));
        let keep = stack
            .iter()
            .position(|t| !want.contains(t))
            .unwrap_or(stack.len());
        let closed_here = stack.len() > keep;
        while stack.len() > keep {
            stack.pop();
            let tag = written.pop().unwrap();
            let at = out.len();
            close_into(&tag, (ctx, care), link_at, &mut out);
            if is_run(&tag) {
                delims.push((at, out.len() - at, true));
            }
        }
        // Inside a word, a run with an outer `*` span still open can both
        // open and close, and the rule of 3 may pair it wrongly; the
        // letter on its outside becomes a reference, so the run only
        // opens (or only closes). CJK punctuation next to a run counts as
        // a letter: after the CJK emphasis rewrite the run works both ways
        // there too.
        let wordish = |c: &char| c.is_alphanumeric() || crate::parser::is_cjk_punct(*c);
        let star_open = |stack: &[Open]| {
            stack
                .iter()
                .any(|t| matches!(t, Open::Bold(Delim::Star) | Open::Italic(Delim::Star)))
        };
        let opens_here = want.iter().any(|t| !stack.contains(t) && is_run(t));
        let first_word = text[range.clone()]
            .chars()
            .next()
            .is_some_and(|c| wordish(&c));
        if opens_here && !closed_here && first_word && star_open(&written) && !refs {
            *skipped = true;
        } else if opens_here && !closed_here && first_word && star_open(&written) {
            if let Some(c) = out.chars().next_back().filter(wordish) {
                let at = out.len() - c.len_utf8();
                out.replace_range(at.., &format!("&#{};", c as u32));
            }
        }
        let encode_first = closed_here
            && !opens_here
            && first_word
            && star_open(&written)
            && out
                .chars()
                .next_back()
                .is_some_and(|c| matches!(c, '*' | '_' | '~'));
        for tag in want {
            if !stack.contains(&tag) {
                // `!` right before `[` would make the link an image.
                // The `!` is escaped already when an odd run of
                // backslashes comes before it.
                if matches!(tag, Open::Link(..) | Open::Piece(_)) && out.ends_with('!') {
                    let slashes = out[..out.len() - 1]
                        .bytes()
                        .rev()
                        .take_while(|&b| b == b'\\')
                        .count();
                    if slashes % 2 == 0 {
                        out.insert(out.len() - 1, '\\');
                    }
                }
                // A run that closes and one that opens at the same place,
                // of one character, read as one run: `*a**` + `*b*` gives
                // `****`, and the rule of 3 stops it pairing.
                let just_closed = delims
                    .last()
                    .is_some_and(|&(at, len, closing)| closing && at + len == out.len());
                let w = if just_closed && is_run(&tag) && out.ends_with(&open_str(&tag)[..1]) {
                    flip(&tag)
                } else {
                    tag.clone()
                };
                if is_run(&w) {
                    delims.push((out.len(), open_str(&w).len(), false));
                }
                if w == Open::Highlight {
                    part_from_equals(&mut out);
                }
                out.push_str(open_str(&w));
                if matches!(w, Open::Link(..)) {
                    link_at = out.len();
                }
                stack.push(tag);
                written.push(w);
                line_start = false;
            }
        }
        let seg_start = out.len();
        if let Some(piece) = &piece {
            out.push_str(piece);
            if care != Care::None && piece.starts_with("[^") {
                piece_end = out.len();
            }
            line_start = false;
        } else if let Some(math) = &m.math {
            out.push_str(math);
            piece_end = out.len();
            line_start = false;
        } else if m.code {
            write_code(
                &text[range.clone()],
                range.start,
                breaks,
                line_break,
                ctx == Context::TableCell,
                &mut out,
            );
            line_start = false;
        } else {
            escape(
                text,
                range,
                (breaks, rich.hard_breaks()),
                line_break,
                (ctx, care),
                &mut line_start,
                &mut out,
            );
            // `$x$5` is no formula, and `[^1](x)` is another link.
            let next = out[seg_start..].chars().next();
            if let Some(c) = next.filter(|c| c.is_ascii_digit() || *c == '(') {
                let ends = if c == '(' { ']' } else { '$' };
                if seg_start == piece_end && out[..seg_start].ends_with(ends) {
                    let end = seg_start + 1;
                    out.replace_range(seg_start..end, &format!("&#{};", c as u32));
                }
            }
        }
        let encode_first = encode_first && !m.code && piece.is_none() && m.math.is_none();
        if encode_first && !refs {
            *skipped = true;
        } else if encode_first {
            if let Some(c) = out[seg_start..].chars().next().filter(wordish) {
                out.replace_range(
                    seg_start..seg_start + c.len_utf8(),
                    &format!("&#{};", c as u32),
                );
            }
        }
    }
    while let Some(tag) = written.pop() {
        let at = out.len();
        close_into(&tag, (ctx, care), link_at, &mut out);
        if is_run(&tag) {
            delims.push((at, out.len() - at, true));
        }
    }
    if care != Care::None {
        fix_flanking(&mut out, &mut delims);
    }
    if ctx == Context::Atx {
        // A trailing run of `#` would be read as the closing sequence.
        let trimmed = out.trim_end_matches('#');
        if trimmed.len() < out.len() && !trimmed.ends_with('\\') {
            let at = trimmed.len();
            out.insert(at, '\\');
        }
    }
    out
}

/// A delimiter run opens only when left-flanking and closes only when
/// right-flanking (CommonMark 6.2). With punctuation on its inside and a
/// letter on its outside it is neither; a space right inside an opener
/// stops it too. The character next to it on the outside is then written as
/// a numeric character reference: `&` and `;` are ASCII punctuation, and the
/// reference parses back to the same character. Runs that touch are one run.
///
/// The reader and the model parse after the CJK emphasis rewrite
/// (`parser::preprocess_cjk_emphasis`): next to a single `*`, CJK punctuation
/// then counts as a letter. Whether it runs depends on more than this text (a
/// backslash-escaped backtick reads to it as code, a ``` line of an earlier
/// HTML block as a fence), so each run must flank correctly both ways. What
/// the rewrite does for `**` only helps.
///
/// Each fix puts `&` or `;` on one side of one run, and a side with ASCII
/// punctuation is never fixed again: the loop ends.
fn fix_flanking(out: &mut String, delims: &mut [(usize, usize, bool)]) {
    let ws = |c: Option<char>| c.is_none_or(char::is_whitespace);
    let punct = |c: Option<char>| c.is_some_and(crate::parser::is_punct);
    let left = |prev: Option<char>, next: Option<char>| {
        !ws(next) && (!punct(next) || ws(prev) || punct(prev))
    };
    let right = |prev: Option<char>, next: Option<char>| {
        !ws(prev) && (!punct(prev) || ws(next) || punct(next))
    };
    loop {
        delims.sort_unstable();
        // Merge runs of one character that touch.
        let mut runs: Vec<(usize, usize, bool, bool)> = Vec::new();
        for &(at, len, closing) in delims.iter() {
            let ch = out.as_bytes()[at];
            match runs.last_mut() {
                Some(r) if r.0 + r.1 == at && out.as_bytes()[r.0] == ch => {
                    r.1 += len;
                    r.2 |= closing;
                    r.3 |= !closing;
                }
                _ => runs.push((at, len, closing, !closing)),
            }
        }
        let mut fix: Option<usize> = None;
        for &(at, len, closes, opens) in &runs {
            let star = len == 1 && out.as_bytes()[at] == b'*';
            let marked = |c: Option<char>| match c {
                Some(c) if star && crate::parser::is_cjk_punct(c) => Some('a'),
                c => c,
            };
            let prev = out[..at].chars().next_back();
            let next = out[at + len..].chars().next();
            let reads = [(prev, next), (marked(prev), marked(next))];
            // `_` inside a word neither opens nor closes (CommonMark 6.2,
            // rules 2 and 4): a run that is both left- and right-flanking
            // closes only before punctuation and opens only after it.
            let under = out.as_bytes()[at] == b'_';
            let both = left(prev, next) && right(prev, next);
            if (closes && reads.iter().any(|&(p, n)| !right(p, n)) && !ws(prev) && !ws(next))
                || (under && closes && both && !punct(next))
            {
                fix = Some(at + len);
            } else if (under && opens && both && !punct(prev))
                || (opens && reads.iter().any(|&(p, n)| !left(p, n)) && !ws(next) && !ws(prev))
            {
                fix = Some(at - prev.unwrap().len_utf8());
            } else if opens && next == Some(' ') {
                fix = Some(at + len);
            }
            if fix.is_some() {
                break;
            }
        }
        let Some(i) = fix else {
            return;
        };
        let c = out[i..].chars().next().unwrap();
        let entity = format!("&#{};", c as u32);
        out.replace_range(i..i + c.len_utf8(), &entity);
        let grow = entity.len() - c.len_utf8();
        for d in delims.iter_mut() {
            if d.0 > i {
                d.0 += grow;
            }
        }
    }
}

fn write_code(
    s: &str,
    base: usize,
    breaks: &[usize],
    line_break: Option<&str>,
    escape_pipe: bool,
    out: &mut String,
) {
    let mut longest = 0;
    let mut run = 0;
    for c in s.chars() {
        if c == '`' {
            run += 1;
            longest = longest.max(run);
        } else {
            run = 0;
        }
    }
    let fence = "`".repeat(longest + 1);
    let pad = s.starts_with('`')
        || s.ends_with('`')
        || (s.starts_with(' ') && s.ends_with(' ') && !s.trim().is_empty());
    out.push_str(&fence);
    if pad {
        out.push(' ');
    }
    for (i, c) in s.char_indices() {
        match line_break {
            Some(lb) if breaks.contains(&(base + i)) => out.push_str(lb),
            _ if escape_pipe && c == '|' => out.push_str("\\|"),
            _ => out.push(c),
        }
    }
    if pad {
        out.push(' ');
    }
    out.push_str(&fence);
}

/// The first character of `rest` could be Markdown where it stands: after
/// `prev`, at the start of a line or not. Pairs (`*a*`, `[a](b)`) are not
/// looked for.
fn could_be_syntax(rest: &str, prev: Option<char>, line_start: bool) -> bool {
    let mut chars = rest.chars();
    let Some(c) = chars.next() else {
        return false;
    };
    let next = chars.next();
    let blank = |c: Option<char>| c.is_none_or(char::is_whitespace);
    let run = rest.len() - rest.trim_start_matches(c).len();
    let after_run = rest[run..].chars().next();
    match c {
        // Before punctuation it is an escape, at a line end a hard break.
        '\\' => next.is_none_or(|n| n.is_ascii_punctuation() || n == '\n' || n == ' '),
        '*' => line_start || !(blank(prev) && blank(next)),
        '_' | '~' => !(blank(prev) && blank(next)),
        '<' => next.is_some_and(|n| n.is_ascii_alphabetic() || matches!(n, '/' | '!' | '?')),
        '&' => {
            let name = &rest[1..];
            let len = name
                .find(|c: char| !(c.is_ascii_alphanumeric() || c == '#'))
                .unwrap_or(name.len());
            len > 0 && name[len..].starts_with(';')
        }
        '#' => run <= 6 && blank(after_run),
        '=' => (line_start && blank(after_run)) || could_be_token(rest, prev),
        ':' => true,
        '-' => blank(after_run),
        '+' => blank(next),
        _ => true,
    }
}

/// Writes plain text so that it parses back to the same text (spec 5.2).
/// A hard break (a `\n` of the text) is written as it was read; one at
/// the start or the end of the text cannot be written and is left out.
fn escape(
    text: &str,
    range: std::ops::Range<usize>,
    (breaks, hard): (&[usize], &[(usize, HardBreak)]),
    line_break: Option<&str>,
    (ctx, care): (Context, Care),
    line_start: &mut bool,
    out: &mut String,
) {
    let line_end = |i: usize| -> usize {
        let soft = breaks
            .iter()
            .copied()
            .find(|&b| b >= i && line_break.is_some())
            .unwrap_or(text.len());
        let hard = hard
            .iter()
            .map(|h| h.0)
            .find(|&b| b >= i)
            .unwrap_or(text.len());
        soft.min(hard)
    };
    let mut ordered_escape: Option<usize> = None;
    for (i, c) in text[range.clone()].char_indices() {
        let i = range.start + i;
        if let Some(lb) = line_break.filter(|_| breaks.contains(&i)) {
            out.push_str(lb);
            *line_start = true;
            continue;
        }
        if c == '\n' {
            let style = hard.iter().find(|h| h.0 == i).map(|h| h.1);
            match (line_break, style) {
                _ if i == 0 || i + 1 == text.len() => {}
                (Some(lb), Some(style)) => {
                    match style {
                        HardBreak::Spaces(n) => out.push_str(&" ".repeat(n.max(2))),
                        HardBreak::Backslash => out.push('\\'),
                    }
                    out.push_str(lb);
                    *line_start = true;
                }
                _ => out.push(' '),
            }
            continue;
        }
        // Whitespace at the edges of a line would be dropped or change
        // the block (indented code, hard break): write it as a reference.
        if c == ' ' || c == '\t' {
            let trailing = text[i..line_end(i)].chars().all(|c| c == ' ' || c == '\t');
            if care == Care::Full && (*line_start || trailing) {
                out.push_str(if c == ' ' { "&#32;" } else { "&#9;" });
                continue;
            }
        }
        let next = text[i + c.len_utf8()..].chars().next();
        let prev = text[..i].chars().next_back();
        let word = |c: Option<char>| c.is_some_and(|c| c.is_alphanumeric());
        let written = if out.ends_with('=') { Some('=') } else { prev };
        let mut special = match c {
            '\\' | '*' | '`' | '[' | ']' | '<' | '~' | '$' | '|' => true,
            '_' => !(word(prev) && word(next)),
            '&' => next.is_some_and(|n| n.is_ascii_alphanumeric() || n == '#'),
            '=' if could_be_token(&text[i..], written) => true,
            // Styles end around it, whatever letters come next.
            ':' => could_be_token(&text[i..range.end], written),
            '#' | '>' | '-' | '+' | '=' => *line_start && ctx == Context::Block,
            _ => false,
        };
        let rest = &text[i..];
        special &= match care {
            Care::Full => true,
            Care::Some => could_be_syntax(rest, written, *line_start),
            Care::None => {
                (c == '\\' && could_be_syntax(rest, prev, *line_start))
                    || (c == '|' && ctx == Context::TableCell)
            }
        };
        if care != Care::None && *line_start && ctx == Context::Block && c.is_ascii_digit() {
            let digits = text[i..].chars().take_while(|d| d.is_ascii_digit()).count();
            let after = text[i + digits..].chars().next();
            let blank = text[i + digits..]
                .chars()
                .nth(1)
                .is_none_or(char::is_whitespace);
            if digits <= 9 && matches!(after, Some('.' | ')')) && (blank || care == Care::Full) {
                ordered_escape = Some(i + digits);
            }
        }
        if ordered_escape == Some(i) {
            special = true;
            ordered_escape = None;
        }
        if special {
            out.push('\\');
        }
        out.push(c);
        *line_start = false;
    }
}
