//! Syntax of note apps inside a line: `[[links]]`, `[^1]`, `:emoji:`,
//! `H~2~O` and `==marks==`.
//!
//! CommonMark reads all of it as plain text. [`items`] takes the inline
//! events of a leaf and finds it there, with the part of the source each
//! piece came from, so an edit next to it leaves its spelling alone.

use std::ops::Range;
use std::sync::Arc;

use pulldown_cmark::{Event as Md, Tag};

use super::markdown_parse::formula_text;
use super::Typed;

use super::markdown_parse::embed_text;
use crate::compat::{is_image_url, opens_footnote, split_wikilinks, WikiPiece, WIKI_SCHEME};
use crate::doc::model::Refs;
use crate::doc::rich::{LinkBy, LinkForm, Marks, Rich};

/// Start of the address of a footnote or a block (`#^1`).
const NOTE_SCHEME: &str = "#^";

/// What a token shows.
#[derive(Clone, PartialEq, Eq, Debug)]
pub(super) struct Shown {
    pub(super) text: String,
    pub(super) link: Option<String>,
    /// The link asks for the content of its note (`![[Note]]`).
    pub(super) embed: bool,
    /// Where `text` stands in the token, character by character.
    label: Option<Range<usize>>,
}

/// What the scanner finds at a byte of a text.
enum Found {
    Token(usize, Shown),
    /// Something only the reader draws (`![[a.png]]`, `^[a note]`), this
    /// many bytes of it.
    Reader(usize),
    /// A `^[note` with no end in this text.
    OpenNote,
    /// Small letters Unicode does not have (`x~b~`).
    Small,
}

/// A piece of a leaf's inline content.
pub(super) enum Item<'e, 'a> {
    /// An event that is not text.
    Event(&'e Md<'a>, Range<usize>),
    Text {
        text: String,
        source: Range<usize>,
        exact: bool,
    },
    Token {
        shown: Shown,
        source: Range<usize>,
        /// The source of the text, when it is written there as it shows.
        label: Option<Range<usize>>,
    },
    /// `==`: marked text starts or ends; `None` until it is paired.
    Mark(Option<bool>, Range<usize>),
}

/// Text events that follow each other in the source, as one text.
#[derive(Default)]
struct Group {
    text: String,
    /// Where each part of `text` starts, there and in the source. A part
    /// after the first follows an escaped `|` of a table cell.
    parts: Vec<(usize, usize)>,
    end: usize,
    /// A backslash stands before it: its first character is only text.
    escaped: bool,
}

impl Group {
    fn source(&self, at: usize) -> usize {
        let k = self.parts.partition_point(|p| p.0 <= at).max(1) - 1;
        let (text, source) = self.parts[k];
        source + (at - text)
    }

    /// The source of a part of the text.
    fn range(&self, r: Range<usize>) -> Range<usize> {
        let end = if r.end > r.start {
            let last = self.text[..r.end]
                .chars()
                .next_back()
                .map_or(0, char::len_utf8);
            self.source(r.end - last) + last
        } else {
            self.source(r.start)
        };
        self.source(r.start)..end
    }

    fn plain<'e, 'a>(&self, r: Range<usize>, out: &mut Vec<Item<'e, 'a>>) {
        let mut from = r.start;
        while from < r.end {
            let next = self.parts.iter().map(|p| p.0).find(|&p| p > from);
            let to = next.unwrap_or(r.end).min(r.end);
            out.push(Item::Text {
                text: self.text[from..to].to_string(),
                source: self.range(from..to),
                exact: true,
            });
            from = to;
        }
    }
}

/// The content of a leaf in order. `whole`: the events are those of a file
/// being read, where `None` says that only the reader can draw the leaf;
/// else such syntax is text as typed.
pub(super) fn items<'e, 'a>(
    src: &str,
    events: &'e [(Md<'a>, Range<usize>)],
    whole: bool,
) -> Option<Vec<Item<'e, 'a>>> {
    let mut out = Vec::with_capacity(events.len());
    let mut links = 0usize;
    let mut k = 0;
    while k < events.len() {
        let (event, range) = &events[k];
        if text_of(event, src, range).is_none() {
            match event {
                Md::Start(Tag::Link { .. } | Tag::Image { .. }) => links += 1,
                Md::End(pulldown_cmark::TagEnd::Link | pulldown_cmark::TagEnd::Image) => {
                    links = links.saturating_sub(1)
                }
                _ => {}
            }
            out.push(match event {
                Md::Text(t) => Item::Text {
                    text: t.to_string(),
                    source: range.clone(),
                    exact: false,
                },
                e => Item::Event(e, range.clone()),
            });
            k += 1;
            continue;
        }
        let mut group = Group {
            escaped: range.start > 0 && src.as_bytes()[range.start - 1] == b'\\',
            end: range.start,
            ..Group::default()
        };
        while let Some((t, r)) = events
            .get(k)
            .and_then(|(e, r)| Some((text_of(e, src, r)?, r)))
        {
            let pipe = r.start == group.end + 1
                && src.as_bytes()[group.end] == b'\\'
                && t.starts_with('|')
                && !group.text.is_empty();
            if !(pipe || r.start == group.end) {
                break;
            }
            if pipe || group.parts.is_empty() {
                group.parts.push((group.text.len(), r.start));
            }
            group.text.push_str(t);
            group.end = r.end;
            k += 1;
        }
        let follows = !out.is_empty();
        let last = events.last().map_or(group.end, |e| e.1.end);
        let closes = src[group.end..last.max(group.end)].contains(']');
        scan(&group, links > 0, follows, whole, closes, &mut out)?;
    }
    pair_marks(&mut out);
    Some(out)
}

/// The text of an event that stands in the source as it is.
fn text_of<'s>(event: &Md<'_>, src: &'s str, range: &Range<usize>) -> Option<&'s str> {
    let written = src.get(range.clone())?;
    match event {
        Md::Text(t) => (**t == *written && !t.is_empty()).then_some(written),
        Md::FootnoteReference(_) => Some(written),
        _ => None,
    }
}

fn scan<'e, 'a>(
    group: &Group,
    in_link: bool,
    follows: bool,
    whole: bool,
    closes: bool,
    out: &mut Vec<Item<'e, 'a>>,
) -> Option<()> {
    let text = group.text.as_str();
    let first = if group.escaped {
        text.chars().next().map_or(0, char::len_utf8)
    } else {
        0
    };
    let (mut done, mut at) = (0, first);
    while let Some(k) = text[at..].find(['[', '!', '^', ':', '~', '=']) {
        at += k;
        if text[at..].starts_with('=') {
            let run = text.len() - at - text[at..].trim_start_matches('=').len();
            if run == 2 {
                group.plain(done..at, out);
                // Paired later; a mark that stays alone turns to text.
                out.push(Item::Mark(None, group.range(at..at + 2)));
                done = at + 2;
            }
            at += run;
            continue;
        }
        match found_at(text, at, in_link, follows) {
            Some(Found::Token(len, shown)) => {
                group.plain(done..at, out);
                let label = shown
                    .label
                    .clone()
                    .map(|l| group.range(at + l.start..at + l.end));
                out.push(Item::Token {
                    source: group.range(at..at + len),
                    label,
                    shown,
                });
                at += len;
                done = at;
            }
            Some(Found::Small) => return None,
            Some(Found::Reader(_)) if whole => return None,
            Some(Found::OpenNote) if whole && closes => return None,
            Some(Found::Reader(len)) => at += len,
            Some(Found::OpenNote) | None => at += 1,
        }
    }
    group.plain(done..text.len(), out);
    Some(())
}

/// The token that starts at byte `at`. `follows`: something comes before
/// `text` in its leaf.
fn found_at(text: &str, at: usize, in_link: bool, follows: bool) -> Option<Found> {
    let rest = &text[at..];
    let before = text[..at].chars().next_back();
    match rest.as_bytes()[0] {
        b'!' if rest.starts_with("![[") && !in_link => {
            let (len, mut shown) = wiki(&rest[1..])?;
            if shown.link.as_deref().is_some_and(is_image_url) {
                return Some(Found::Reader(len + 1));
            }
            shown.embed = true;
            shown.label = shown.label.map(|l| l.start + 1..l.end + 1);
            Some(Found::Token(len + 1, shown))
        }
        b'^' if rest.starts_with("^[") && !in_link => {
            let opens = if at == 0 {
                follows
            } else {
                opens_footnote(&text[..at])
            };
            // Past this many brackets inside each other it is no note, and
            // text full of them is not walked again for each.
            const MAX_DEPTH: i32 = 32;
            let mut depth = 0;
            let stop = rest[1..].char_indices().find_map(|(i, c)| {
                depth += match c {
                    '[' => 1,
                    ']' => -1,
                    _ => 0,
                };
                (depth == 0 || depth > MAX_DEPTH).then_some(1 + i)
            });
            match stop {
                _ if !opens || depth > MAX_DEPTH => None,
                Some(close) => rest[2..close]
                    .contains(|c: char| c == ' ' || (!c.is_ascii() && c.is_alphabetic()))
                    .then_some(Found::Reader(close + 1)),
                // The note has styles in it and ends in another event.
                None => Some(Found::OpenNote),
            }
        }
        b'[' if !in_link => {
            if let Some(len) = note_ref(rest) {
                let label = &rest[2..len - 1];
                let shown = Shown {
                    text: format!("[{label}]"),
                    link: Some(format!("{NOTE_SCHEME}{label}")),
                    embed: false,
                    label: None,
                };
                return Some(Found::Token(len, shown));
            }
            wiki(rest).map(|(len, shown)| Found::Token(len, shown))
        }
        b':' => {
            let apart = |c: Option<char>| c.is_none_or(|c| !c.is_ascii_alphanumeric() && c != ':');
            let len = rest[1..].find(|c: char| {
                !(c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, '_' | '+' | '-'))
            })?;
            let after = rest[1 + len..].strip_prefix(':')?;
            if len == 0 || !apart(before) || !apart(after.chars().next()) {
                return None;
            }
            let emoji = emojis::get_by_shortcode(&rest[1..1 + len])?;
            Some(Found::Token(len + 2, plain_shown(emoji.as_str())))
        }
        b'~' => {
            let sub = &rest[1..1 + rest[1..].find('~')?];
            if !before.is_some_and(|c| c.is_ascii_alphanumeric() || c == ')')
                || sub.is_empty()
                || sub.chars().count() > 8
                || !sub
                    .chars()
                    .all(|c| c.is_alphanumeric() || "+-=()".contains(c))
            {
                return None;
            }
            let len = sub.len() + 2;
            Some(match crate::tex_unicode::script_text(sub, false) {
                Some(shown) => Found::Token(len, plain_shown(&shown)),
                None => Found::Small,
            })
        }
        _ => None,
    }
}

fn plain_shown(text: &str) -> Shown {
    Shown {
        text: text.to_string(),
        link: None,
        embed: false,
        label: None,
    }
}

/// Bytes of a footnote reference (`[^1]`) at the start of `s`. A set of a
/// regular expression (`[^a-z]`) is not one.
fn note_ref(s: &str) -> Option<usize> {
    let label = s.strip_prefix("[^")?;
    let label = &label[..label.find(']')?];
    let set = label.chars().nth(1) == Some('-') && label.chars().count() > 2;
    let word = |c: char| c.is_alphanumeric() || matches!(c, '-' | '_' | '.');
    (!label.is_empty() && !set && label.chars().all(word)).then_some(label.len() + 3)
}

/// The `[[link]]` at the start of `s`: its length and what it shows.
fn wiki(s: &str) -> Option<(usize, Shown)> {
    let inner = s.strip_prefix("[[")?;
    let inner = &inner[..inner.find("]]")?];
    let len = inner.len() + 4;
    if inner.contains("[[") {
        return None;
    }
    let mut pieces = split_wikilinks(&s[..len])?;
    let (Some(WikiPiece::Link { url, label }), true) = (pieces.pop(), pieces.is_empty()) else {
        return None;
    };
    if label.is_empty() || url.len() == WIKI_SCHEME.len() {
        return None;
    }
    // With a label of its own, that is where the text stands.
    let place = inner.split_once('|').and_then(|(target, own)| {
        let at = 2 + target.len() + 1 + own.len() - own.trim_start().len();
        (s.get(at..at + label.len()) == Some(&*label)).then_some(at..at + label.len())
    });
    let shown = Shown {
        text: label,
        link: Some(url),
        embed: false,
        label: place,
    };
    Some((len, shown))
}

/// Turns the `==` that pair up into marks, the others back into text. An
/// opening one stands before text and a closing one after it, both inside
/// the same styles.
fn pair_marks(items: &mut [Item<'_, '_>]) {
    let is_mark = |i: &Item<'_, '_>| matches!(i, Item::Mark(..));
    if !items.iter().any(is_mark) {
        return;
    }
    // The first or last character next to a mark: a blank or the end of a
    // style is no text.
    let tight = |i: Option<&Item<'_, '_>>, before: bool| match i {
        Some(Item::Text { text, .. }) => {
            let c = if before {
                text.chars().next_back()
            } else {
                text.chars().next()
            };
            c.is_some_and(|c| !c.is_whitespace())
        }
        Some(Item::Token { .. }) => true,
        Some(Item::Event(Md::Code(_) | Md::InlineMath(_), _)) => true,
        Some(Item::Event(Md::Start(_), _)) => !before,
        Some(Item::Event(Md::End(_), _)) => before,
        _ => false,
    };
    let mut open: Vec<Option<usize>> = vec![None];
    let mut pairs = Vec::new();
    for k in 0..items.len() {
        match &items[k] {
            Item::Event(Md::Start(_), _) => open.push(None),
            Item::Event(Md::End(_), _) => {
                open.pop();
            }
            i if is_mark(i) => {
                let Some(open) = open.last_mut() else {
                    continue;
                };
                match *open {
                    Some(o) if tight(items.get(k - 1), true) => {
                        pairs.push((o, k));
                        *open = None;
                    }
                    _ if tight(items.get(k + 1), false) => *open = Some(k),
                    _ => {}
                }
            }
            _ => {}
        }
    }
    for (a, b) in pairs {
        for (k, starts) in [(a, true), (b, false)] {
            if let Item::Mark(on, _) = &mut items[k] {
                *on = Some(starts);
            }
        }
    }
    for i in items {
        if let Item::Mark(None, source) = i {
            *i = Item::Text {
                text: "==".to_string(),
                source: source.clone(),
                exact: true,
            };
        }
    }
}

/// How a link of this address with this text is written when it has syntax
/// of its own: `[[Note]]`, `[[Note|text]]`, `[^1]`.
pub(super) fn written_link(url: &str, text: &str, in_cell: bool) -> Option<String> {
    if let Some(label) = url.strip_prefix(NOTE_SCHEME) {
        let own = format!("[^{label}]");
        return (text == format!("[{label}]") && note_ref(&own) == Some(own.len())).then_some(own);
    }
    let target = url.strip_prefix(WIKI_SCHEME)?;
    let short = format!("[[{target}]]");
    match wiki(&short) {
        Some((len, shown)) if len == short.len() && shown.text == text => Some(short),
        _ => {
            let bar = if in_cell { "\\|" } else { "|" };
            Some(format!("[[{target}{bar}{text}]]"))
        }
    }
}

/// Links to footnotes follow their text: `[2]` typed over `[1]` is a link
/// to note 2, and what is no longer `[…]` is plain text.
pub(super) fn fit_notes(rich: &mut Rich) {
    let mut links: Vec<(Range<usize>, Arc<str>)> = Vec::new();
    for (r, m) in rich.runs() {
        let Some(url) = m.link.as_ref().filter(|u| u.starts_with(NOTE_SCHEME)) else {
            continue;
        };
        match links.last_mut() {
            Some((last, u)) if last.end == r.start && u == url => last.end = r.end,
            _ => links.push((r, url.clone())),
        }
    }
    for (r, url) in links {
        let text = &rich.text()[r.clone()];
        // A link someone gave a text of its own.
        if !text.contains(['[', ']']) || text == format!("[{}]", &url[NOTE_SCHEME.len()..]) {
            continue;
        }
        let note = text.match_indices('[').find_map(|(at, _)| {
            let label = &text[at + 1..];
            let label = &label[..label.find(']')?];
            let own = format!("[^{label}]");
            (note_ref(&own) == Some(own.len())).then(|| (at, label.to_string()))
        });
        rich.apply(r.clone(), |m| m.set_link(None));
        if let Some((at, label)) = note {
            let start = r.start + at;
            let url: Arc<str> = format!("{NOTE_SCHEME}{label}").into();
            rich.apply(start..start + label.len() + 2, |m| {
                m.set_link(Some(url.clone()))
            });
        }
    }
}

/// Makes each formula one piece of one style, and what is no longer the
/// whole of one plain text.
pub(super) fn fit_formulas(rich: &mut Rich) {
    type Runs = Vec<(Range<usize>, Marks)>;
    // Each stretch of one formula, with the runs in it. Two of the same
    // side by side (`$x$$x$`) are one stretch.
    let mut spans: Vec<(Range<usize>, Runs)> = Vec::new();
    for (r, m) in rich.runs().filter(|(_, m)| m.math.is_some()) {
        match spans.last_mut() {
            Some((last, runs)) if last.end == r.start && runs[0].1.math == m.math => {
                last.end = r.end;
                runs.push((r, m.clone()));
            }
            _ => spans.push((r.clone(), vec![(r, m.clone())])),
        }
    }
    for (span, runs) in spans {
        let shown = runs[0].1.math.as_deref().and_then(formula_text);
        let broken = rich.breaks().iter().any(|b| span.contains(b))
            || rich.hard_breaks().iter().any(|h| span.contains(&h.0));
        let text = &rich.text()[span.clone()];
        let shown = shown.filter(|s| {
            let times = text.len() / s.len();
            !broken && s.repeat(times) == *text
        });
        let Some(shown) = shown else {
            rich.apply(span, |m| {
                m.math = None;
                m.twin = false;
            });
            continue;
        };
        for (k, at) in span.clone().step_by(shown.len()).enumerate() {
            let piece = at..at + shown.len();
            let of = runs.partition_point(|(r, _)| r.end <= at);
            let mut m = runs[of].1.clone();
            m.code = false;
            m.twin = k % 2 == 1;
            if runs[of] != (piece.clone(), m.clone()) {
                rich.apply(piece, |x| *x = m.clone());
            }
        }
    }
}

/// Links whose definition is not in the file, or says something else there,
/// name their address themselves. The address of `<url>` follows its text.
pub(super) fn fit_links(rich: &mut Rich, refs: Option<&Refs>) {
    if rich.runs().all(|(_, m)| m.form.is_none()) {
        return;
    }
    let mut links: Vec<(Range<usize>, Marks, bool)> = Vec::new();
    for (r, m) in rich.runs() {
        match links.last_mut() {
            Some((last, of, one))
                if last.end == r.start && of.link == m.link && of.form == m.form =>
            {
                last.end = r.end;
                *one = false;
            }
            _ => links.push((r, m.clone(), true)),
        }
    }
    for (r, m, one) in links {
        let (Some(url), Some(form)) = (&m.link, &m.form) else {
            continue;
        };
        if form.by == LinkBy::Auto {
            let text = &rich.text()[r.clone()];
            if text != &**url && url.strip_prefix("mailto:") != Some(text) {
                let to = auto_url(text).map(Arc::<str>::from);
                rich.apply(r, |m| match &to {
                    Some(to) => m.link = Some(to.clone()),
                    None => m.form = None,
                });
            }
            continue;
        }
        if form.by == LinkBy::Embed {
            // `![[Note|text]]` has one style, on one line.
            let text = &rich.text()[r.clone()];
            let one = one
                && !m.code
                && !rich.breaks().iter().any(|b| r.contains(b))
                && !rich.hard_breaks().iter().any(|h| r.contains(&h.0));
            let written = written_link(url, text, false).filter(|_| one);
            let reads =
                written.is_some_and(|w| embed_text(&format!("!{w}")).as_deref() == Some(text));
            if !reads {
                rich.apply(r, |m| m.form = None);
            }
            continue;
        }
        let Some(label) = form.label() else {
            continue;
        };
        let known = refs
            .and_then(|refs| refs.get(label))
            .is_some_and(|to| to.url == *url && to.title == form.title);
        if !known {
            let plain = (!form.title.is_empty()).then(|| {
                Arc::new(LinkForm {
                    title: form.title.clone(),
                    by: LinkBy::Url,
                })
            });
            rich.apply(r, |m| m.form = plain.clone());
        }
    }
}

/// Where `<text>` leads, when that is a link.
pub(super) fn auto_url(text: &str) -> Option<String> {
    let plain = |c: char| !(c.is_whitespace() || c.is_control() || matches!(c, '<' | '>'));
    if !text.chars().all(plain) {
        return None;
    }
    if let Some((scheme, _)) = text.split_once(':') {
        let ok = (2..=32).contains(&scheme.len())
            && scheme.starts_with(|c: char| c.is_ascii_alphabetic())
            && (scheme.chars()).all(|c| c.is_ascii_alphanumeric() || "+.-".contains(c));
        return ok.then(|| text.to_string());
    }
    let (name, host) = text.split_once('@')?;
    let label = |l: &str| {
        !l.is_empty()
            && !l.starts_with('-')
            && !l.ends_with('-')
            && l.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
    };
    let ok = !name.is_empty()
        && (name.chars()).all(|c| c.is_ascii_alphanumeric() || ".!#$%&'*+/=?^_`{|}~-".contains(c))
        && host.split('.').all(label);
    ok.then(|| format!("mailto:{text}"))
}

/// `rich` starts with the label of a footnote and a colon: written, it is
/// the text of that note.
pub(super) fn is_note(rich: &Rich) -> bool {
    let mut runs = rich.runs();
    let (Some((r, m)), Some((_, after))) = (runs.next(), runs.next()) else {
        return false;
    };
    let label = rich.text().get(1..r.end.max(2) - 1).unwrap_or("");
    let plain = Marks {
        link: m.link.clone(),
        ..Marks::default()
    };
    *m == plain
        && *after == Marks::default()
        && m.link.as_deref().and_then(|u| u.strip_prefix(NOTE_SCHEME)) == Some(label)
        && rich.text()[r.end..].starts_with(':')
}

/// A line that starts with `[^1]:` is a footnote. In an item (`first`) and
/// after the first line of a text it is a reference and a colon, as at the
/// start of a footnote's own text.
pub(super) fn part_notes(source: String, first: bool) -> String {
    let starts = |line: &str| {
        let len = note_ref(line)?;
        line[len..].starts_with(':').then_some(len)
    };
    if !source.split('\n').any(|l| starts(l).is_some()) {
        return source;
    }
    let mut out = String::with_capacity(source.len() + 4);
    for (k, line) in source.split('\n').enumerate() {
        if k > 0 {
            out.push('\n');
        }
        match starts(line).filter(|_| first || k > 0) {
            Some(len) => out.extend([&line[..len], "\\", &line[len..]]),
            None => {
                // The text of the note this line starts.
                let own = starts(line).map_or(0, |len| {
                    let text = line[len + 1..].trim_start_matches([' ', '\t']);
                    line.len() - text.len()
                });
                match starts(&line[own..]).filter(|_| own > 0) {
                    Some(len) => out.extend([&line[..own + len], "\\", &line[own + len..]]),
                    None => out.push_str(line),
                }
            }
        }
    }
    out
}

/// The first character of `rest`, after `prev`, starts a token or could be
/// a part of one.
pub(super) fn could_be_token(rest: &str, prev: Option<char>) -> bool {
    match rest.as_bytes().first() {
        Some(b':') => matches!(found_at(rest, 0, false, false), Some(Found::Token(..))),
        Some(b'=') => rest[1..].starts_with('=') || prev == Some('='),
        _ => false,
    }
}

/// A token that ends at byte `caret` of `text`, just typed: where it starts
/// and what it shows.
pub(super) fn typed(text: &str, caret: usize, refs: Option<&Refs>) -> Option<Typed> {
    let as_typed = |start: usize, shown: Shown| Typed {
        start,
        text: shown.text,
        link: shown.link,
        form: shown.embed.then(|| LinkForm {
            title: String::new(),
            by: LinkBy::Embed,
        }),
        math: None,
    };
    match text[..caret].chars().next_back()? {
        '$' => return typed_formula(text, caret),
        ']' => {
            let link = refs.and_then(|refs| typed_reference(text, caret, refs));
            if link.is_some() {
                return link;
            }
        }
        ':' | '~' => {}
        _ => return None,
    }
    let mut at = 0;
    while let Some(k) = text[at..caret].find(['[', '!', '^', ':', '~']) {
        at += k;
        at += match found_at(text, at, false, false) {
            Some(Found::Token(len, shown)) if at + len == caret => {
                return Some(as_typed(at, shown))
            }
            Some(Found::Token(len, _) | Found::Reader(len)) => len,
            _ => 1,
        };
        if at >= caret {
            break;
        }
    }
    None
}

/// `[text][label]` or `[label][]` that ends at `caret`, with a definition
/// for the label.
fn typed_reference(text: &str, caret: usize, refs: &Refs) -> Option<Typed> {
    let (head, label) = text[..caret].strip_suffix(']')?.rsplit_once('[')?;
    let (before, shown) = head.strip_suffix(']')?.rsplit_once('[')?;
    let plain = |s: &str| !s.contains(['[', ']', '\\', '|', '\n']);
    if shown.trim().is_empty() || !plain(shown) || !plain(label) || before.ends_with(['!', '\\']) {
        return None;
    }
    let (label, by) = if label.is_empty() {
        (shown, LinkBy::Collapsed(shown.to_string()))
    } else {
        (label, LinkBy::Label(label.to_string()))
    };
    let to = refs.get(label)?;
    Some(Typed {
        start: before.len(),
        text: shown.to_string(),
        link: Some(to.url.to_string()),
        form: Some(LinkForm {
            title: to.title.clone(),
            by,
        }),
        math: None,
    })
}

/// `$x^2$` that ends at `caret`. Two prices are no formula.
fn typed_formula(text: &str, caret: usize) -> Option<Typed> {
    let (before, tex) = text[..caret].strip_suffix('$')?.rsplit_once('$')?;
    if before.ends_with(['$', '\\'])
        || text[caret..].starts_with(|c: char| c == '$' || c.is_ascii_digit())
        || tex.starts_with(char::is_whitespace)
        || tex.ends_with(|c: char| c.is_whitespace() || "\\-+/~,;:(<>".contains(c))
        || !tex.contains(|c: char| c.is_alphabetic() || c == '\\')
        || !crate::compat::reads_as_math(tex)
    {
        return None;
    }
    let math = format!("${tex}$");
    Some(Typed {
        start: before.len(),
        text: formula_text(&math)?,
        link: None,
        form: None,
        math: Some(math),
    })
}

/// The leaf is nothing but `![[Note]]`, or several of them: the reader draws
/// the notes in its place.
pub(super) fn only_embeds(rich: &Rich) -> bool {
    let embed = |m: &Marks| m.form.as_deref().is_some_and(|f| f.by == LinkBy::Embed);
    let mut found = false;
    rich.runs().all(|(r, m)| {
        let it = embed(m);
        found |= it;
        it || rich.text()[r].chars().all(char::is_whitespace)
    }) && found
}
