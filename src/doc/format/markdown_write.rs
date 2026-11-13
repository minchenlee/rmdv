//! Leaves back to Markdown (spec 5.2). Only dirty leaves come here.

use std::sync::Arc;

use super::{BlockChange, InputRule};
use crate::doc::model::{Container, Kind, Node, Role};
use crate::doc::rich::{Delim, MarkKind, Marks, Rich};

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
    InputRule::Link,
];

pub(super) fn separator(a: &Node, b: &Node) -> &'static str {
    let same_tight_list = match (a.path.first(), b.path.first()) {
        (
            Some(Container::List {
                key: x,
                tight: true,
                ..
            }),
            Some(Container::List { key: y, .. }),
        ) => x == y && a.is_item() && b.is_item(),
        _ => false,
    };
    if same_tight_list {
        ""
    } else if a.syntax.crlf {
        "\r\n"
    } else {
        "\n"
    }
}

pub(super) fn continues(a: &Node) -> bool {
    !matches!(a.role(), Some(Role::Heading(_)))
}

/// The bullet character of a top-level bullet list leaf, as it is
/// written: an item, or an opaque list (its marker is in `opener`).
fn bullet_of(n: &Node) -> Option<char> {
    match (&n.kind, n.path.first()) {
        (Kind::Opaque, None) => n.syntax.opener.chars().next(),
        (Kind::Text { .. }, Some(Container::List { ordered: false, .. }))
            if n.path.len() == 2 && n.is_item() =>
        {
            let o = if n.dirty {
                item_opener(n)
            } else {
                n.syntax.opener.clone()
            };
            o.chars().next()
        }
        _ => None,
    }
}

/// Two bullet lists with one marker character join across blank lines.
pub(super) fn lists_join(a: &Node, b: &Node) -> bool {
    let same = match (a.path.first(), b.path.first()) {
        (Some(x), Some(y)) => x.key() == y.key(),
        _ => a.id == b.id,
    };
    !same && bullet_of(a).is_some() && bullet_of(a) == bullet_of(b)
}

/// A clean item changes only the marker byte of its source and stays
/// clean, so nothing else of the author's text is rewritten (gate 2).
pub(super) fn relabel(item: &mut Node, avoid: &[&Node]) {
    if !item.is_item() {
        return;
    }
    let used: Vec<char> = avoid.iter().filter_map(|n| bullet_of(n)).collect();
    let Some(c) = ['-', '*', '+'].into_iter().find(|c| !used.contains(c)) else {
        return;
    };
    if item.dirty {
        let opener = item_opener(item);
        item.syntax.opener = format!("{c}{}", &opener[1..]);
    } else if item.raw.starts_with(['-', '*', '+'])
        && item.syntax.opener.starts_with(['-', '*', '+'])
    {
        item.raw.replace_range(0..1, c.encode_utf8(&mut [0; 4]));
        item.syntax
            .opener
            .replace_range(0..1, c.encode_utf8(&mut [0; 4]));
    }
}

/// The start number of an ordered list: the digits of the marker of its
/// first leaf. Only the innermost item's marker is recorded (`opener`).
pub(super) fn list_start(first: &Node, d: usize) -> Option<u64> {
    if d + 1 != first.path.len() {
        return None;
    }
    let digits: String = first
        .syntax
        .opener
        .trim_start()
        .chars()
        .take_while(char::is_ascii_digit)
        .collect();
    digits.parse().ok()
}

/// The list marker a rewritten item uses: its own, else `- `.
fn item_opener(node: &Node) -> String {
    let o = &node.syntax.opener;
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
    // A letter in a word next to a run is written as a reference only when
    // the file would read wrong without it (`inline`).
    let mut skipped = false;
    let out = write_node_with(node, false, &mut skipped);
    if !skipped || reads_back(node, &out) {
        return out;
    }
    write_node_with(node, true, &mut skipped)
}

/// `written` parses alone to one node with the text and style of `node`,
/// and the CJK emphasis rewrite does not touch it (whether it runs depends
/// on the rest of the file).
fn reads_back(node: &Node, written: &str) -> bool {
    if !crate::parser::preprocess_cjk_emphasis(written).1.is_empty() {
        return false;
    }
    let parsed = super::markdown_parse::parse(written, &mut crate::doc::model::Ids::default());
    let (Some(want), [back]) = (node.rich(), &parsed.nodes[..]) else {
        return false;
    };
    let Some(got) = back.rich() else {
        return false;
    };
    let styles = |r: &Rich| {
        let mut out: Vec<(usize, Marks)> = Vec::new();
        for (range, m) in r.runs() {
            match out.last_mut() {
                Some((end, last)) if last.same_style(m) => *end = range.end,
                _ => out.push((range.end, m.clone())),
            }
        }
        out.into_iter()
            .map(|(end, m)| (end, m.bold, m.italic, m.strike, m.code, m.link))
            .collect::<Vec<_>>()
    };
    back.role() == node.role()
        && got.text() == want.text()
        && got.breaks() == want.breaks()
        && styles(got) == styles(want)
}

fn write_node_with(node: &Node, refs: bool, skipped: &mut bool) -> String {
    let (role, rich) = match &node.kind {
        Kind::Text { role, rich } => (*role, rich),
        Kind::Opaque => return node.raw.clone(),
    };
    let eol = if node.syntax.crlf { "\r\n" } else { "\n" };
    let item = node.is_item();
    let quote = node
        .path
        .iter()
        .filter(|c| matches!(c, Container::Quote { .. }))
        .count();
    let quote_prefix = "> ".repeat(quote);
    let (first, cont) = if item {
        (
            format!("{quote_prefix}{}", item_opener(node)),
            format!("{quote_prefix}{}", node.syntax.indent),
        )
    } else {
        (quote_prefix.clone(), quote_prefix)
    };
    let mut out = String::new();
    match role {
        Role::Heading(level) if node.syntax.setext && level <= 2 && !item && !rich.is_empty() => {
            let line_break = format!("{eol}{cont}");
            out.push_str(&first);
            out.push_str(&inline(
                rich,
                Some(&line_break),
                Context::Block,
                refs,
                skipped,
            ));
            let ch = if level == 1 { '=' } else { '-' };
            let under = &node.syntax.closer;
            let under = if !under.is_empty() && under.trim().chars().all(|c| c == ch) {
                under.clone()
            } else {
                ch.to_string().repeat(3)
            };
            out.push_str(eol);
            out.push_str(&under);
        }
        Role::Heading(level) => {
            out.push_str(&first);
            if rich.is_empty() {
                out.push_str(atx_opener(node, level).trim_end());
            } else {
                out.push_str(&atx_opener(node, level));
                out.push_str(&inline(rich, None, Context::Atx, refs, skipped));
                let closer = node.syntax.closer.trim();
                if !closer.is_empty() && closer.chars().all(|c| c == '#') {
                    out.push_str(&node.syntax.closer);
                }
            }
        }
        Role::Paragraph => {
            if item {
                if rich.is_empty() {
                    out.push_str(first.trim_end());
                } else {
                    out.push_str(&first);
                }
            } else if rich.is_empty() {
                // An empty paragraph is nothing in Markdown.
                return String::new();
            } else {
                out.push_str(&first);
            }
            let line_break = format!("{eol}{cont}");
            out.push_str(&inline(
                rich,
                Some(&line_break),
                Context::Block,
                refs,
                skipped,
            ));
        }
    }
    if !node.syntax.no_eol {
        out.push_str(eol);
    }
    out
}

#[derive(Clone, Copy, PartialEq)]
enum Context {
    /// Paragraph, item or setext heading text.
    Block,
    /// ATX heading: one line, a trailing `#` run must not close it.
    Atx,
}

#[derive(PartialEq, Clone)]
enum Open {
    Link(Arc<str>),
    Bold(Delim),
    Italic(Delim),
    Strike,
}

fn wanted(m: &Marks) -> Vec<Open> {
    let mut want = Vec::new();
    if let Some(url) = &m.link {
        want.push(Open::Link(url.clone()));
    }
    if m.bold {
        want.push(Open::Bold(m.strong_delim));
    }
    if m.italic {
        want.push(Open::Italic(m.delim));
    }
    if m.strike {
        want.push(Open::Strike);
    }
    want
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
        Open::Link(_) => "[",
        Open::Bold(d) => delim_str(*d, 2),
        Open::Italic(d) => delim_str(*d, 1),
        Open::Strike => "~~",
    }
}

fn close_into(tag: &Open, out: &mut String) {
    match tag {
        Open::Link(url) => {
            out.push_str("](");
            write_url(url, out);
            out.push(')');
        }
        other => out.push_str(open_str(other)),
    }
}

fn write_url(url: &str, out: &mut String) {
    let mut depth = 0i32;
    let balanced = url.chars().all(|c| {
        match c {
            '(' => depth += 1,
            ')' => depth -= 1,
            _ => {}
        }
        depth >= 0
    }) && depth == 0;
    let plain = balanced
        && !url.is_empty()
        && !url
            .chars()
            .any(|c| c.is_whitespace() || c == '<' || c == '>' || c == '\\');
    if plain {
        out.push_str(url);
    } else {
        out.push('<');
        for c in url.chars() {
            if matches!(c, '<' | '>' | '\\') {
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
    // (kind, span, delimiter)
    let mut spans: Vec<(MarkKind, std::ops::Range<usize>, Delim)> = Vec::new();
    for kind in [MarkKind::Bold, MarkKind::Italic, MarkKind::Strike] {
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
            spans.push((kind, a..b, delim));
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
            ..Marks::default()
        };
        for (kind, span, delim) in &spans {
            if span.start <= a && a < span.end {
                m.set(*kind, true);
                match kind {
                    MarkKind::Bold => m.strong_delim = *delim,
                    MarkKind::Italic => m.delim = *delim,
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
    refs: bool,
    skipped: &mut bool,
) -> String {
    let text = rich.text();
    let breaks = &written_breaks(rich)[..];
    let mut out = String::new();
    let mut stack: Vec<Open> = Vec::new();
    let mut line_start = true;
    // Emphasis and strike delimiters written: (byte in `out`, length,
    // closing).
    let mut delims: Vec<(usize, usize, bool)> = Vec::new();
    let segs = segments(rich);
    for (s, (range, m)) in segs.iter().enumerate() {
        let (range, m) = (range.clone(), m);
        let mut want = wanted(m);
        // A span that lasts longer opens outside, so it is not closed and
        // opened again where a shorter one ends.
        let extent = |tag: &Open| {
            segs[s..]
                .iter()
                .take_while(|(_, m)| wanted(m).contains(tag))
                .count()
        };
        want.sort_by_key(|t| std::cmp::Reverse(extent(t)));
        let keep = stack
            .iter()
            .position(|t| !want.contains(t))
            .unwrap_or(stack.len());
        let closed_here = stack.len() > keep;
        while stack.len() > keep {
            let tag = stack.pop().unwrap();
            let at = out.len();
            close_into(&tag, &mut out);
            if !matches!(tag, Open::Link(_)) {
                delims.push((at, out.len() - at, true));
            }
        }
        // Inside a word, a run with an outer `*` span still open can both
        // open and close, and the rule of 3 may pair it wrongly; the
        // letter on its outside becomes a reference, so the run only
        // opens (or only closes). CJK punctuation next to a run counts as
        // a letter: the CJK emphasis rewrite puts a letter-like marker
        // between them.
        let wordish = |c: &char| c.is_alphanumeric() || crate::parser::is_cjk_punct(*c);
        let star_open = |stack: &[Open]| {
            stack
                .iter()
                .any(|t| matches!(t, Open::Bold(Delim::Star) | Open::Italic(Delim::Star)))
        };
        let opens_here = want
            .iter()
            .any(|t| !stack.contains(t) && !matches!(t, Open::Link(_)));
        let first_word = text[range.clone()]
            .chars()
            .next()
            .is_some_and(|c| wordish(&c));
        if opens_here && !closed_here && first_word && star_open(&stack) && !refs {
            *skipped = true;
        } else if opens_here && !closed_here && first_word && star_open(&stack) {
            if let Some(c) = out.chars().next_back().filter(wordish) {
                let at = out.len() - c.len_utf8();
                out.replace_range(at.., &format!("&#{};", c as u32));
            }
        }
        let encode_first = closed_here
            && !opens_here
            && first_word
            && star_open(&stack)
            && out
                .chars()
                .next_back()
                .is_some_and(|c| matches!(c, '*' | '_' | '~'));
        for tag in want {
            if !stack.contains(&tag) {
                // `!` right before `[` would make the link an image.
                // The `!` is escaped already when an odd run of
                // backslashes comes before it.
                if matches!(tag, Open::Link(_)) && out.ends_with('!') {
                    let slashes = out[..out.len() - 1]
                        .bytes()
                        .rev()
                        .take_while(|&b| b == b'\\')
                        .count();
                    if slashes % 2 == 0 {
                        out.insert(out.len() - 1, '\\');
                    }
                }
                if !matches!(tag, Open::Link(_)) {
                    delims.push((out.len(), open_str(&tag).len(), false));
                }
                out.push_str(open_str(&tag));
                stack.push(tag);
                line_start = false;
            }
        }
        let seg_start = out.len();
        if m.code {
            write_code(
                &text[range.clone()],
                range.start,
                breaks,
                line_break,
                &mut out,
            );
            line_start = false;
        } else {
            escape(
                text,
                range,
                breaks,
                line_break,
                ctx,
                &mut line_start,
                &mut out,
            );
        }
        if encode_first && !m.code && !refs {
            *skipped = true;
        } else if encode_first && !m.code {
            if let Some(c) = out[seg_start..].chars().next().filter(wordish) {
                out.replace_range(
                    seg_start..seg_start + c.len_utf8(),
                    &format!("&#{};", c as u32),
                );
            }
        }
    }
    while let Some(tag) = stack.pop() {
        let at = out.len();
        close_into(&tag, &mut out);
        if !matches!(tag, Open::Link(_)) {
            delims.push((at, out.len() - at, true));
        }
    }
    fix_flanking(&mut out, &mut delims);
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
/// (`parser::preprocess_cjk_emphasis`): it puts a non-punctuation marker
/// between a `*` run and CJK punctuation next to it. Whether it does depends
/// on more than this text (a backslash-escaped backtick reads to it as code,
/// a ``` line of an earlier HTML block as a fence), so each run must flank
/// correctly both with the marker and without it.
///
/// Each fix puts `&` or `;` on one side of one run, and a side with ASCII
/// punctuation is never fixed again: the loop ends.
fn fix_flanking(out: &mut String, delims: &mut [(usize, usize, bool)]) {
    let ws = |c: Option<char>| c.is_none_or(char::is_whitespace);
    let punct = |c: Option<char>| c.is_some_and(|c| !c.is_alphanumeric() && !c.is_whitespace());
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
            let star = out.as_bytes()[at] == b'*';
            let marked = |c: Option<char>| match c {
                Some(c) if star && crate::parser::is_cjk_punct(c) => Some('a'),
                c => c,
            };
            let prev = out[..at].chars().next_back();
            let next = out[at + len..].chars().next();
            let reads = [(prev, next), (marked(prev), marked(next))];
            if closes && reads.iter().any(|&(p, n)| !right(p, n)) && !ws(prev) && !ws(next) {
                fix = Some(at + len);
            } else if opens && reads.iter().any(|&(p, n)| !left(p, n)) && !ws(next) && !ws(prev) {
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

fn write_code(s: &str, base: usize, breaks: &[usize], line_break: Option<&str>, out: &mut String) {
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
            _ => out.push(c),
        }
    }
    if pad {
        out.push(' ');
    }
    out.push_str(&fence);
}

/// Writes plain text so that it parses back to the same text (spec 5.2).
fn escape(
    text: &str,
    range: std::ops::Range<usize>,
    breaks: &[usize],
    line_break: Option<&str>,
    ctx: Context,
    line_start: &mut bool,
    out: &mut String,
) {
    let line_end = |i: usize| -> usize {
        breaks
            .iter()
            .copied()
            .find(|&b| b >= i && line_break.is_some())
            .unwrap_or(text.len())
    };
    let mut ordered_escape: Option<usize> = None;
    for (i, c) in text[range.clone()].char_indices() {
        let i = range.start + i;
        if line_break.is_some() && breaks.contains(&i) {
            out.push_str(line_break.unwrap());
            *line_start = true;
            continue;
        }
        // Whitespace at the edges of a line would be dropped or change
        // the block (indented code, hard break): write it as a reference.
        if c == ' ' || c == '\t' {
            let trailing = text[i..line_end(i)].chars().all(|c| c == ' ' || c == '\t');
            if *line_start || trailing {
                out.push_str(if c == ' ' { "&#32;" } else { "&#9;" });
                continue;
            }
        }
        let next = text[i + c.len_utf8()..].chars().next();
        let prev = text[..i].chars().next_back();
        let word = |c: Option<char>| c.is_some_and(|c| c.is_alphanumeric());
        let mut special = match c {
            '\\' | '*' | '`' | '[' | ']' | '<' | '~' | '$' | '|' => true,
            '_' => !(word(prev) && word(next)),
            '&' => next.is_some_and(|n| n.is_ascii_alphanumeric() || n == '#'),
            '#' | '>' | '-' | '+' | '=' => *line_start && ctx == Context::Block,
            _ => false,
        };
        if *line_start && ctx == Context::Block && c.is_ascii_digit() {
            let digits = text[i..].chars().take_while(|d| d.is_ascii_digit()).count();
            let after = text[i + digits..].chars().next();
            if digits <= 9 && matches!(after, Some('.' | ')')) {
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
