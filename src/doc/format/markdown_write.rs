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
        Role::Heading(level) if node.syntax.setext && level <= 2 && !item => {
            let line_break = format!("{eol}{cont}");
            out.push_str(&first);
            out.push_str(&inline(rich, Some(&line_break), Context::Block));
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
                out.push_str(&inline(rich, None, Context::Atx));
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
            out.push_str(&inline(rich, Some(&line_break), Context::Block));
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

/// Underscore delimiters do not open or close inside a word; switch to
/// stars there so the run still parses as emphasis.
fn fix_underscores(rich: &Rich) -> Vec<(std::ops::Range<usize>, Marks)> {
    let text = rich.text();
    let runs: Vec<_> = rich.runs().map(|(r, m)| (r, m.clone())).collect();
    let word = |c: Option<char>| c.is_some_and(|c| c.is_alphanumeric());
    runs.into_iter()
        .map(|(r, mut m)| {
            let before = word(text[..r.start].chars().next_back());
            let after = word(text[r.end..].chars().next());
            if before || after {
                m.delim = Delim::Star;
                m.strong_delim = Delim::Star;
            }
            (r, m)
        })
        .collect()
}

/// The Markdown of marked text. `line_break` is written at each kept soft
/// break (with the continuation prefix); `None` writes a space.
fn inline(rich: &Rich, line_break: Option<&str>, ctx: Context) -> String {
    let text = rich.text();
    let breaks = rich.breaks();
    let mut out = String::new();
    let mut stack: Vec<Open> = Vec::new();
    let mut line_start = true;
    for (range, m) in fix_underscores(rich) {
        let want = wanted(&m);
        let keep = stack
            .iter()
            .position(|t| !want.contains(t))
            .unwrap_or(stack.len());
        while stack.len() > keep {
            close_into(&stack.pop().unwrap(), &mut out);
        }
        for tag in want {
            if !stack.contains(&tag) {
                out.push_str(open_str(&tag));
                stack.push(tag);
                line_start = false;
            }
        }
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
    }
    while let Some(tag) = stack.pop() {
        close_into(&tag, &mut out);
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
