//! Running the format's input rules after typing (spec 6.4). The rules
//! are data from the format; this engine knows no syntax of its own.

use super::format::{BlockChange, InputRule, Typed};
use super::model::{CalloutBox, Container, Kind, Node, Refs, Role};
use super::rich::{Delim, MarkKind, Rich};

/// The ASCII character a full-width character stands for, so Markdown
/// typed with a CJK input method works without switching layouts. A dash
/// (`—`) stays one: `— Lu Xun` under a quote is no list.
pub(crate) fn halfwidth(c: char) -> char {
    match c {
        '\u{FF01}'..='\u{FF5E}' => char::from_u32(c as u32 - 0xFF01 + 0x21).unwrap_or(c),
        '\u{3000}' => ' ',
        '【' => '[',
        '】' => ']',
        c => c,
    }
}

/// What a rule did.
#[derive(Debug)]
pub(crate) struct Fired {
    /// The new text of the node.
    pub(crate) rich: Rich,
    /// Caret byte after the rule.
    pub(crate) caret: usize,
    /// A block rule: the shape the node becomes.
    pub(crate) block: Option<BlockChange>,
    /// With `BlockChange::Callout`: its marker.
    pub(crate) callout: Option<CalloutBox>,
    /// An inline rule: the mark that typing after the caret must not get.
    pub(crate) ended: Option<MarkKind>,
    pub(crate) link_ended: bool,
}

/// Tries every rule on `node` with the caret at `caret` (just after the
/// typed character). The first rule that matches wins.
///
/// `first`: the leaf starts the container it is in.
pub(crate) fn run(
    rules: &[InputRule],
    node: &Node,
    first: bool,
    caret: usize,
    refs: Option<&Refs>,
) -> Option<Fired> {
    let Kind::Text { role, rich } = &node.kind else {
        return None;
    };
    let text = rich.text();
    if caret == 0 || caret > text.len() || !text.is_char_boundary(caret) {
        return None;
    }
    // `[!note]` is a title already: the space typed after it is its own.
    if node.syntax.callout.is_some() && text.starts_with(' ') && caret == 1 {
        let mut rich = rich.clone();
        rich.remove(0..1);
        return Some(Fired {
            rich,
            caret: 0,
            block: None,
            callout: None,
            ended: None,
            link_ended: false,
        });
    }
    // (byte index, ASCII form) of every character before the caret.
    let head: Vec<(usize, char)> = text[..caret]
        .char_indices()
        .map(|(j, c)| (j, halfwidth(c)))
        .collect();
    for rule in rules {
        let fired = match *rule {
            InputRule::Block { trigger, to } => {
                let matched = if to == BlockChange::Rule {
                    *role == Role::Paragraph
                        && node.path.is_empty()
                        && caret == text.len()
                        && text == trigger
                        && rich.all(0..caret, |m| !m.code)
                } else {
                    // Heading `# `..`###### ` also triggers at the start of an existing
                    // heading (outside inline code); other block rules stay paragraph-only.
                    // A task box can also be typed at the start of an item.
                    let plain = (*role == Role::Paragraph
                        || (matches!(to, BlockChange::Heading(_))
                            && matches!(*role, Role::Heading(_))
                            && rich.all(0..caret, |m| !m.code)))
                        && (to != BlockChange::Code || rich.all(0..caret, |m| !m.code))
                        && (!node.is_item()
                            || (to == BlockChange::Task && node.syntax.task.is_none()));
                    let norm: String = head.iter().map(|h| h.1).collect();
                    plain && norm == trigger
                };
                if matched {
                    let mut rich = rich.clone();
                    rich.remove(0..caret);
                    Some(Fired {
                        rich,
                        caret: 0,
                        block: Some(to),
                        callout: None,
                        ended: None,
                        link_ended: false,
                    })
                } else {
                    None
                }
            }
            InputRule::Inline { open, close, mark } => {
                inline(rich, &head, caret, open, close, mark)
            }
            InputRule::Callout(read) => {
                let quote = matches!(node.path.last(), Some(Container::Quote { .. }));
                let plain = *role == Role::Paragraph && rich.all(0..caret, |m| !m.code);
                let head: String = head.iter().map(|h| h.1).collect();
                read(&head)
                    .filter(|_| quote && plain && first && node.syntax.callout.is_none())
                    .map(|callout| {
                        let mut rich = rich.clone();
                        rich.remove(0..caret);
                        Fired {
                            rich,
                            caret: 0,
                            block: Some(BlockChange::Callout),
                            callout: Some(callout),
                            ended: None,
                            link_ended: false,
                        }
                    })
            }
            InputRule::Link => link(rich, &head, caret),
            InputRule::Token(find) => token(rich, find, caret, refs),
        };
        if fired.is_some() {
            return fired;
        }
    }
    None
}

/// Runs only inline and link input rules (used inside single-line table cells).
pub(super) fn run_inline(
    rules: &[InputRule],
    rich: &Rich,
    caret: usize,
    refs: Option<&Refs>,
) -> Option<Fired> {
    let text = rich.text();
    if caret == 0 || caret > text.len() || !text.is_char_boundary(caret) {
        return None;
    }
    let head: Vec<(usize, char)> = text[..caret]
        .char_indices()
        .map(|(j, c)| (j, halfwidth(c)))
        .collect();
    for rule in rules {
        let fired = match *rule {
            InputRule::Block { .. } | InputRule::Callout(_) => None,
            InputRule::Inline { open, close, mark } => {
                inline(rich, &head, caret, open, close, mark)
            }
            InputRule::Link => link(rich, &head, caret),
            InputRule::Token(find) => token(rich, find, caret, refs),
        };
        if fired.is_some() {
            return fired;
        }
    }
    None
}

fn matches_at(head: &[(usize, char)], at: usize, s: &str) -> bool {
    let n = s.chars().count();
    at + n <= head.len() && head[at..at + n].iter().map(|h| h.1).eq(s.chars())
}

fn inline(
    rich: &Rich,
    head: &[(usize, char)],
    caret: usize,
    open: &str,
    close: &str,
    mark: MarkKind,
) -> Option<Fired> {
    let (no, nc) = (open.chars().count(), close.chars().count());
    let len = head.len();
    let close_at = len.checked_sub(nc)?;
    if !matches_at(head, close_at, close) {
        return None;
    }
    let delim_char = close.chars().next()?;
    // `*` closing must not be the first half of a `**`.
    if close_at > 0 && head[close_at - 1].1 == delim_char {
        return None;
    }
    let body_end = close_at;
    let open_at = (0..body_end.checked_sub(no + 1)? + 1)
        .rev()
        .find(|&o| matches_at(head, o, open))?;
    let body_start = open_at + no;
    if body_start >= body_end {
        return None;
    }
    // The opener must stand alone: not part of a longer run of the same
    // character, not inside a word for `_`.
    let before = open_at.checked_sub(1).map(|k| head[k].1);
    if before == Some(delim_char) || head.get(body_start).map(|h| h.1) == Some(delim_char) {
        return None;
    }
    if delim_char == '_' && before.is_some_and(|c| c.is_alphanumeric()) {
        return None;
    }
    let edge = |k: usize| head[k].1.is_whitespace();
    if edge(body_start) || edge(body_end - 1) {
        return None;
    }
    let byte = |k: usize| head.get(k).map_or(caret, |h| h.0);
    let (open_b, body_b, end_b) = (byte(open_at), byte(body_start), byte(body_end));
    let mut rich = rich.clone();
    // Nor in a formula, whose `^` and `_` are its own.
    let whole = |b: usize| rich.formula_at(b).is_none();
    if !rich.all(body_b..end_b, |m| !m.code) || ![open_b, body_b, end_b].into_iter().all(whole) {
        return None;
    }
    rich.remove(end_b..caret);
    rich.remove(open_b..body_b);
    let end = end_b - (body_b - open_b);
    let underscore = delim_char == '_';
    rich.apply(open_b..end, |m| {
        m.set(mark, true);
        match mark {
            MarkKind::Bold if underscore => m.strong_delim = Delim::Underscore,
            MarkKind::Italic if underscore => m.delim = Delim::Underscore,
            _ => {}
        }
    });
    Some(Fired {
        rich,
        caret: end,
        block: None,
        callout: None,
        ended: Some(mark),
        link_ended: false,
    })
}

/// `[text](url)` with the `)` just typed.
fn link(rich: &Rich, head: &[(usize, char)], caret: usize) -> Option<Fired> {
    let len = head.len();
    if head.last()?.1 != ')' {
        return None;
    }
    let mid = (0..len - 1).rev().find(|&k| head[k].1 == '(')?;
    if mid == 0 || head[mid - 1].1 != ']' || mid + 1 >= len - 1 {
        return None;
    }
    let url: String = text_of(rich, head, mid + 1, len - 1, caret);
    if url.contains(char::is_whitespace) {
        return None;
    }
    let close_text = mid - 1;
    let open = (0..close_text).rev().find(|&k| head[k].1 == '[')?;
    if open + 1 >= close_text {
        return None;
    }
    let byte = |k: usize| head.get(k).map_or(caret, |h| h.0);
    let (open_b, text_b, close_b) = (byte(open), byte(open + 1), byte(close_text));
    let whole = |b: usize| rich.formula_at(b).is_none();
    if !rich.all(open_b..caret, |m| !m.code)
        || !rich.all(close_b..caret, |m| m.math.is_none())
        || ![open_b, text_b, close_b].into_iter().all(whole)
    {
        return None;
    }
    // `【公告】（重要）` is Chinese punctuation. It is a link only when what is
    // in the parentheses can be nothing else.
    let ascii = |k: usize| rich.text()[byte(k)..].starts_with(head[k].1);
    let typed = [open, close_text, mid, len - 1].into_iter().all(ascii);
    let address = url.is_ascii()
        && (url.contains("://")
            || url.ends_with(".md")
            || ["/", "./", "../", "#", "mailto:"]
                .iter()
                .any(|p| url.starts_with(p)));
    if !typed && !address {
        return None;
    }
    let mut rich = rich.clone();
    rich.remove(close_b..caret);
    rich.remove(open_b..text_b);
    let end = close_b - (text_b - open_b);
    let url: std::sync::Arc<str> = url.into();
    rich.apply(open_b..end, |m| m.set_link(Some(url.clone())));
    Some(Fired {
        rich,
        caret: end,
        block: None,
        callout: None,
        ended: None,
        link_ended: true,
    })
}

/// Syntax that shows as other text, in plain text with no style changes.
fn token(
    rich: &Rich,
    find: fn(&str, usize, Option<&Refs>) -> Option<Typed>,
    caret: usize,
    refs: Option<&Refs>,
) -> Option<Fired> {
    let Typed {
        start,
        text,
        link,
        form,
        math,
    } = find(rich.text(), caret, refs)?;
    let marks = rich.slice(start..caret);
    let mut marks = marks.runs().map(|r| r.1);
    let mut m = marks.next()?.clone();
    if marks.next().is_some() || m.code || m.math.is_some() || (m.link.is_some() && link.is_some())
    {
        return None;
    }
    let inside = |b: usize| (start..caret).contains(&b);
    if rich.breaks().iter().any(|&b| inside(b)) || rich.hard_breaks().iter().any(|h| inside(h.0)) {
        return None;
    }
    let link_ended = link.is_some();
    if link.is_some() {
        m.link = link.map(Into::into);
        m.form = form.map(Into::into);
    }
    m.math = math.map(Into::into);
    m.twin = false;
    let mut rich = rich.clone();
    rich.remove(start..caret);
    rich.insert(start, &text, m);
    Some(Fired {
        rich,
        caret: start + text.len(),
        block: None,
        callout: None,
        ended: None,
        link_ended,
    })
}

/// ASCII form of the characters `a..b`.
fn text_of(_rich: &Rich, head: &[(usize, char)], a: usize, b: usize, _caret: usize) -> String {
    head[a..b].iter().map(|h| h.1).collect()
}
