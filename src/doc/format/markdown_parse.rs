//! Markdown source to leaves (spec 5.1).
//!
//! M1 turns paragraphs, ATX and setext headings and flat bullet lists into
//! text leaves. Every other construct, and any of these that holds inline
//! syntax the model cannot hold, is one `Kind::Opaque` leaf with its source
//! slice. The decision is per leaf, never per document (D10).

use std::collections::HashMap;
use std::ops::Range;
use std::sync::Arc;

use pulldown_cmark::{
    BrokenLink, BrokenLinkCallback, CowStr, Event as Md, LinkType, Options, Parser, Tag, TagEnd,
};

use super::markdown_spell::{Place, Shape};
use super::markdown_tokens::{is_note, items, only_embeds, Item};
use super::Parsed;
use crate::compat::{callout_head, html_pieces, BlockTag, CalloutHead, HtmlPiece};
use crate::doc::model::{
    Alignment, CalloutBox, Container, DiagramKind, Ids, Kind, Node, Prefix, RefTarget, Refs, Role,
    Syntax, Table, TableSyntax, TaskBox,
};
use crate::doc::rich::{Delim, HardBreak, LinkBy, LinkForm, Marks, Rich, StrikeDelim};
use crate::parser::Markers;

/// The reader's options without smart punctuation, which would change the
/// text.
pub(super) fn options() -> Options {
    let mut opts = Options::empty();
    opts.insert(Options::ENABLE_TABLES);
    opts.insert(Options::ENABLE_STRIKETHROUGH);
    opts.insert(Options::ENABLE_TASKLISTS);
    opts.insert(Options::ENABLE_MATH);
    opts.insert(Options::ENABLE_FOOTNOTES);
    opts
}

/// Length of a byte-order mark plus a YAML frontmatter block at the start,
/// with the same rules as `parser::strip_frontmatter`.
pub(crate) fn frontmatter_len(src: &str) -> usize {
    let bom = if src.starts_with('\u{feff}') { 3 } else { 0 };
    let trimmed = &src[bom..];
    if !trimmed.starts_with("---") {
        return bom;
    }
    let after = &trimmed[3..];
    let rest = after
        .strip_prefix("\r\n")
        .or_else(|| after.strip_prefix('\n'));
    let Some(rest) = rest else { return bom };
    let head = src.len() - rest.len();
    let mut idx = 0;
    for line in rest.split_inclusive('\n') {
        let l = line.trim_end_matches(['\r', '\n']);
        if l == "---" || l == "..." {
            return head + idx + line.len();
        }
        idx += line.len();
    }
    bom
}

struct Seed {
    range: Range<usize>,
    path: Vec<Container>,
    kind: Kind,
    syntax: Syntax,
}

impl Seed {
    fn opaque(range: Range<usize>) -> Self {
        Seed {
            range,
            path: Vec::new(),
            kind: Kind::Opaque,
            syntax: Syntax::default(),
        }
    }
}

type Ev<'a> = (Md<'a>, Range<usize>);

pub(super) fn parse(source: &str, ids: &mut Ids) -> Parsed {
    parse_with(source, ids, frontmatter_len(source))
}

/// `parse` without frontmatter: the source is a part of a document.
pub(super) fn parse_fragment(source: &str, ids: &mut Ids) -> Parsed {
    parse_with(source, ids, 0)
}

/// See `Format::refs`.
pub(super) fn refs(source: &str) -> Refs {
    if !source.contains("]:") {
        return Refs::default();
    }
    let masked = crate::compat::mask_source(&source[frontmatter_len(source)..]);
    let (cooked, _, marker) = crate::parser::preprocess_cjk_emphasis(&masked);
    known_refs(&Parser::new_ext(&cooked, options()), marker)
}

fn known_refs<'a, F: BrokenLinkCallback<'a>>(parser: &Parser<'a, F>, m: Option<Markers>) -> Refs {
    let plain = |s: &str| m.map_or_else(|| s.to_string(), |m| s.replace(m, ""));
    let mut refs = Refs::default();
    for (label, def) in parser.reference_definitions().iter() {
        let target = RefTarget {
            url: plain(&def.dest).into(),
            title: def.title.as_deref().map(plain).unwrap_or_default(),
        };
        refs.add(&plain(label), target);
    }
    refs
}

/// The events of `src`, whose comments and `\\(…\\)` are written the other
/// way in `masked`, with ranges in `src`. `refs`: definitions that stand
/// elsewhere. Also `masked` with the formulas as they are in `src`, and the
/// definitions found.
fn events_of<'a>(
    src: &str,
    masked: &str,
    cjk: bool,
    refs: Option<&Refs>,
) -> (Vec<Ev<'a>>, String, Refs) {
    let (cooked, inserts, marker) = if cjk {
        crate::parser::preprocess_cjk_emphasis(masked)
    } else {
        (masked.into(), Vec::new(), None)
    };
    // The dollars of `$5 and $6`.
    let (cooked, dollars) = crate::parser::mask_currency_dollars(cooked, options());
    let back = |off: usize| crate::parser::map_offset_back(off as u32, &inserts) as usize;
    let known = |link: BrokenLink<'_>| {
        let label = marker.map_or_else(
            || link.reference.to_string(),
            |m| link.reference.replace(m, ""),
        );
        let to = refs?.get(&label)?;
        Some((
            CowStr::from(to.url.to_string()),
            CowStr::from(to.title.clone()),
        ))
    };
    let parser = Parser::new_with_broken_link_callback(&cooked, options(), Some(known));
    let found = if masked.contains("]:") {
        known_refs(&parser, marker)
    } else {
        Refs::default()
    };
    let mut events: Vec<Ev<'a>> = parser
        .into_offset_iter()
        .map(|(ev, r)| {
            let mut ev = ev;
            if let Some(m) = marker {
                ev = unmark(ev, m);
            }
            if let Some(d) = dollars {
                ev = map_text(ev, |s| s.contains(d).then(|| s.replace(d, "$")));
            }
            (ev.into_static(), back(r.start)..back(r.end))
        })
        .collect();
    let mut shown = masked.to_string();
    if masked != src {
        whole_formulas(src, &mut events, &mut shown);
    }
    whole_collapsed(src, &mut events);
    (events, shown, found)
}

/// Gives each link and picture written `[label][]` its `[]` back: the parser
/// leaves it out of their range, and the end of a leaf is taken from that.
fn whole_collapsed(src: &str, events: &mut [Ev<'_>]) {
    for k in 0..events.len() {
        let (Md::Start(Tag::Link { link_type, .. } | Tag::Image { link_type, .. }), r) = &events[k]
        else {
            continue;
        };
        let collapsed = matches!(link_type, LinkType::Collapsed | LinkType::CollapsedUnknown);
        if collapsed && src[r.end..].starts_with("[]") {
            let end = r.end + 2;
            let close = matching_end(events, k);
            events[k].1.end = end;
            events[close].1.end = end;
        }
    }
}

/// Gives each formula written `\\(x\\)`, which was read as `$x$` among
/// fillers, its own bytes back.
fn whole_formulas(src: &str, events: &mut [Ev<'_>], shown: &mut String) {
    let filler = |c: char| c == crate::compat::FILLER;
    for k in 0..events.len() {
        let (Md::InlineMath(_), r) = &events[k] else {
            continue;
        };
        if src[r.start..].starts_with('$') {
            continue;
        }
        let before = shown[..r.start].len() - shown[..r.start].trim_end_matches(filler).len();
        let after = shown[r.end..].len() - shown[r.end..].trim_start_matches(filler).len();
        // Two formulas side by side: each has its own `\\(` and `\\)`.
        let head = &src[r.start - before..=r.start];
        let Some(open) = head.rfind("\\(").map(|o| r.start - before + o) else {
            continue;
        };
        let tail = &src[r.end - 1..r.end + after];
        let Some(close) = tail.find("\\)").map(|o| r.end - 1 + o + 2) else {
            continue;
        };
        shown.replace_range(open..close, &src[open..close]);
        events[k].1 = open..close;
        let cut = |e: &mut Ev<'_>, front: usize, end: usize| {
            if let Md::Text(t) = &e.0 {
                if t.len() == e.1.len() && t.len() >= front + end {
                    e.0 = Md::Text(CowStr::from(t[front..t.len() - end].to_string()));
                    e.1 = e.1.start + front..e.1.end - end;
                }
            }
        };
        if let Some(prev) = k.checked_sub(1).map(|p| &mut events[p]) {
            cut(prev, 0, prev.1.end.saturating_sub(open));
        }
        if let Some(next) = events.get_mut(k + 1).filter(|n| n.1.start < close) {
            cut(next, close - next.1.start, 0);
        }
    }
}

fn parse_with(source: &str, ids: &mut Ids, fm: usize) -> Parsed {
    let body = &source[fm..];
    // The reader's CJK emphasis rewrite (`parser.rs`, issue #6), so the
    // model reads `**粗體（括號）**後面` as bold as the reader does. Ranges
    // map back to `body`; the marker never reaches the model's text.
    // Comments hidden and `\[…\]` written as math, each in the bytes it had.
    let masked = crate::compat::mask_source(body);
    let (events, masked, refs) = events_of(body, &masked, true, None);
    let refs = (!refs.is_empty()).then(|| Arc::new(refs));

    let mut walk = Walk {
        src: body,
        ids,
        seeds: Vec::new(),
        stack: Vec::new(),
        item_cont: HashMap::new(),
        quote_cont: HashMap::new(),
        task: None,
        unclosed: 0,
    };
    walk.blocks(&events);
    let ids = walk.ids;
    let mut seeds = walk.seeds;

    // A leaf keeps at most its own line end; blank lines after it belong
    // to the gap, so rewriting the leaf cannot remove them.
    for seed in &mut seeds {
        let raw = &body[seed.range.clone()];
        let content = raw.trim_end_matches(['\n', ' ', '\t', '\r']).len();
        let after = &body[seed.range.start + content..];
        let tail = after.len() - after.trim_start_matches([' ', '\t', '\r']).len();
        let newline = if after[tail..].starts_with('\n') {
            tail + 1
        } else {
            0
        };
        seed.range.end = seed.range.start + content + newline;
        seed.syntax.crlf =
            body[seed.range.clone()].ends_with("\r\n") || (newline == 0 && body.contains("\r\n"));
        seed.syntax.no_eol = newline == 0;
        if matches!(seed.kind, Kind::Text { .. } | Kind::Table(_)) {
            seed.syntax.refs = refs.clone();
        }
        // What was hidden or rewritten there must not reach the text of a
        // leaf, which is written back: the reader draws it.
        if masked[seed.range.clone()] != body[seed.range.clone()] {
            seed.kind = Kind::Opaque;
            seed.syntax = Syntax {
                levels: std::mem::take(&mut seed.syntax.levels),
                opener: std::mem::take(&mut seed.syntax.opener),
                indent: std::mem::take(&mut seed.syntax.indent),
                crlf: seed.syntax.crlf,
                no_eol: seed.syntax.no_eol,
                ..Syntax::default()
            };
        }
    }
    // Ranges must tile the source in order; if not, keep the body as one
    // opaque leaf rather than risk losing bytes.
    let ordered = seeds.windows(2).all(|w| w[0].range.end <= w[1].range.start)
        && seeds.iter().all(|s| s.range.start <= s.range.end);
    if !ordered {
        seeds = vec![Seed::opaque(0..body.len())];
    }

    let prefix_end = fm + seeds.first().map_or(body.len(), |s| s.range.start);
    let starts: Vec<usize> = seeds.iter().map(|s| s.range.start).collect();
    let nodes = seeds
        .into_iter()
        .enumerate()
        .map(|(n, seed)| {
            let next = starts.get(n + 1).copied().unwrap_or(body.len());
            Node {
                id: ids.node(),
                path: seed.path,
                kind: seed.kind,
                raw: body[seed.range.clone()].to_string(),
                gap: body[seed.range.end..next].to_string(),
                dirty: false,
                syntax: seed.syntax,
            }
        })
        .collect();
    Parsed {
        prefix: source[..prefix_end].to_string(),
        nodes,
    }
}

/// Index of the `End` that closes the `Start` at `i`.
fn matching_end(events: &[Ev<'_>], i: usize) -> usize {
    let mut depth = 0usize;
    for (j, (e, _)) in events.iter().enumerate().skip(i) {
        match e {
            Md::Start(_) => depth += 1,
            Md::End(_) => {
                depth -= 1;
                if depth == 0 {
                    return j;
                }
            }
            _ => {}
        }
    }
    events.len() - 1
}

fn delim_at(src: &str, at: usize) -> Delim {
    if src.as_bytes().get(at) == Some(&b'_') {
        Delim::Underscore
    } else {
        Delim::Star
    }
}

/// A part of a text and the part of the source it was read from.
pub(super) struct Piece {
    pub(super) text: Range<usize>,
    pub(super) source: Range<usize>,
    /// Character by character the same (not a reference or a break).
    pub(super) exact: bool,
}

/// Reads `source`, the text of one leaf in `place`, on its own. `cjk`: with
/// the CJK emphasis rewrite. `None`: it is not one leaf of text.
pub(super) fn read_inline(source: &str, place: Place, cjk: bool) -> Option<(Rich, Vec<Piece>)> {
    if source.is_empty() {
        return None;
    }
    // `[x] ` at the start of a list item is a task box.
    let shape = place.shape;
    if matches!(shape, Shape::Block { quote: true, .. }) && callout_head(source).is_some() {
        return None;
    }
    if matches!(shape, Shape::Block { item: true, .. }) {
        // `* **` is a rule.
        let mut line = source.lines().next().unwrap_or("").chars();
        let (mut only, mut other) = (None, false);
        for c in line.by_ref().filter(|c| !matches!(c, ' ' | '\t')) {
            other |= !matches!(c, '-' | '*') || only.is_some_and(|o| o != c);
            only = Some(c);
        }
        if !other {
            return None;
        }
        let b = source.trim_start_matches([' ', '\t']).as_bytes();
        if b.first() == Some(&b'[')
            && matches!(b.get(1), Some(b' ' | b'x' | b'X' | b'\t'))
            && b.get(2) == Some(&b']')
            && b.get(3).is_none_or(u8::is_ascii_whitespace)
        {
            return None;
        }
    }
    let (before, after) = match shape {
        Shape::Block { .. } => ("", "\n"),
        Shape::Atx => ("# ", "\n"),
        Shape::Cell => ("| ", " |\n| --- |\n"),
    };
    let src = [before, source, after].concat();
    // `\(x\)` is math in a file, as `\[x=1\]` is.
    let mut masked = std::borrow::Cow::Borrowed(src.as_str());
    if source.contains(r"\[") || source.contains(r"\(") {
        let other = crate::compat::mask_source(&src);
        if other.matches('$').count() != src.matches('$').count() {
            masked = other;
        }
    }
    let (events, shown, _) = events_of(&src, &masked, cjk, place.refs);
    if shown != src {
        return None;
    }
    let mut pieces = Vec::new();
    let mut lead = Rich::default();
    let inner = match (shape, &events[..]) {
        (
            // In an item, where a task box may stand before it, the reader
            // draws it.
            Shape::Block { item: false, .. },
            [(Md::Start(Tag::FootnoteDefinition(_)), def), inner @ .., (Md::End(TagEnd::FootnoteDefinition), _)],
        ) => {
            let inner = note_text(inner)?;
            lead = note_head(&src, def.start, inner, &mut pieces)?;
            inner
        }
        (
            Shape::Block { .. },
            [(Md::Start(Tag::Paragraph), _), inner @ .., (Md::End(TagEnd::Paragraph), _)],
        ) => inner,
        (
            Shape::Atx,
            [(Md::Start(Tag::Heading { .. }), _), inner @ .., (Md::End(TagEnd::Heading(_)), _)],
        ) => inner,
        (
            Shape::Cell,
            [(Md::Start(Tag::Table(_)), _), (Md::Start(Tag::TableHead), _), (Md::Start(Tag::TableCell), _), inner @ .., (Md::End(TagEnd::TableCell), _), (Md::End(TagEnd::TableHead), _), (Md::End(TagEnd::Table), _)],
        ) => inner,
        _ => return None,
    };
    let mut rich = lead;
    inline_mapped(&src, inner, false, &mut rich, &mut pieces)?;
    let note = matches!(events[0].0, Md::Start(Tag::FootnoteDefinition(_)));
    if !note && matches!(shape, Shape::Block { item: false, .. }) && is_note(&rich) {
        return None;
    }
    let lead = before.len();
    for p in &mut pieces {
        p.source.start = p.source.start.checked_sub(lead)?;
        p.source.end = p.source.end.checked_sub(lead)?;
        if p.source.end > source.len() {
            return None;
        }
    }
    Some((rich, pieces))
}

/// Inline events of a file to marked text. `None`: something the model
/// cannot hold.
fn inline(src: &str, events: &[Ev<'_>]) -> Option<Rich> {
    let mut rich = Rich::default();
    inline_mapped(src, events, true, &mut rich, &mut Vec::new())?;
    Some(rich)
}

/// The inline events of a footnote's text, when that is one paragraph.
fn note_text<'e, 'a>(inner: &'e [Ev<'a>]) -> Option<&'e [Ev<'a>]> {
    match inner {
        [] => Some(inner),
        [(Md::Start(Tag::Paragraph), _), text @ .., (Md::End(TagEnd::Paragraph), _)] => text
            .iter()
            .all(|e| !matches!(e.0, Md::Start(Tag::Paragraph)))
            .then_some(text),
        _ => None,
    }
}

/// The `[^1]: ` of a footnote's text as it shows: `[1]: `, a link to the
/// note. `start` is where it stands and `inner` is what follows it.
fn note_head(src: &str, start: usize, inner: &[Ev<'_>], pieces: &mut Vec<Piece>) -> Option<Rich> {
    let close = start + src[start..].find("]:")? + 1;
    let head: Ev<'_> = (Md::Text(CowStr::from(&src[start..close])), start..close);
    let mut rich = Rich::default();
    inline_mapped(src, &[head], false, &mut rich, pieces)?;
    // Only a label that a reference would have.
    rich.runs().next()?.1.link.as_ref()?;
    let mut push = |text: &str, source: Range<usize>, exact: bool| {
        let at = rich.len();
        rich.push(text, &Marks::default());
        pieces.push(Piece {
            text: at..rich.len(),
            source,
            exact,
        });
    };
    push(":", close..close + 1, true);
    if let Some((_, first)) = inner.first() {
        // The backslash of an escaped first character is not the text's.
        let blank = src.get(close + 1..first.start)?;
        let blank = blank.strip_suffix('\\').unwrap_or(blank);
        if !blank.chars().all(|c| c == ' ' || c == '\t') {
            return None;
        }
        if !blank.is_empty() {
            push(" ", close + 1..close + 1 + blank.len(), blank == " ");
        }
    }
    Some(rich)
}

/// Adds inline events to `rich`, with the source of every part of the text.
/// `whole`: they are those of a file, see [`items`].
fn inline_mapped(
    src: &str,
    events: &[Ev<'_>],
    whole: bool,
    rich: &mut Rich,
    pieces: &mut Vec<Piece>,
) -> Option<()> {
    fn note(pieces: &mut Vec<Piece>, start: usize, end: usize, source: Range<usize>, exact: bool) {
        pieces.push(Piece {
            text: start..end,
            source,
            exact,
        })
    }
    // A link whose text is also its address: where it starts in the text,
    // its first piece and its source.
    let mut named: Option<(usize, usize, Range<usize>)> = None;
    let mut marks = Marks::default();
    let (mut bold, mut italic, mut strike) = (0u32, 0u32, 0u32);
    for item in items(src, events, whole)? {
        let (event, range) = match item {
            Item::Text {
                text,
                source,
                exact,
            } => {
                if text.contains(['\n', '\r', crate::compat::FILLER]) {
                    return None;
                }
                let at = rich.len();
                rich.push(&text, &marks);
                note(pieces, at, rich.len(), source, exact);
                continue;
            }
            Item::Token {
                shown,
                source,
                label,
            } => {
                let mut m = marks.clone();
                if let Some(url) = shown.link {
                    m.link = Some(url.into());
                    m.form = shown.embed.then(|| {
                        Arc::new(LinkForm {
                            title: String::new(),
                            by: LinkBy::Embed,
                        })
                    });
                }
                let at = rich.len();
                rich.push(&shown.text, &m);
                let exact = label.is_some();
                note(pieces, at, rich.len(), label.unwrap_or(source), exact);
                continue;
            }
            Item::Mark(on, _) => {
                marks.highlight = on == Some(true);
                continue;
            }
            Item::Event(event, range) => (event, range),
        };
        match event {
            Md::Code(t) => {
                let mut m = marks.clone();
                m.code = true;
                let at = rich.len();
                rich.push(t, &m);
                let whole = src.get(range.clone()).unwrap_or_default();
                match whole.trim_matches('`').find(&**t) {
                    Some(k) if !t.starts_with('`') && !t.ends_with('`') => {
                        let open = whole.len() - whole.trim_start_matches('`').len();
                        let from = range.start + open + k;
                        note(pieces, at, rich.len(), from..from + t.len(), true);
                    }
                    _ => note(pieces, at, rich.len(), range.clone(), false),
                }
            }
            Md::SoftBreak => {
                rich.push_break(&marks);
                note(pieces, rich.len() - 1, rich.len(), range.clone(), false);
            }
            Md::HardBreak => {
                let written = &src[range.clone()];
                let style = if written.starts_with('\\') {
                    HardBreak::Backslash
                } else {
                    HardBreak::Spaces(written.chars().take_while(|&c| c == ' ').count().max(2))
                };
                let mut m = marks.clone();
                m.code = false;
                rich.push_hard_break(style, &m);
                note(pieces, rich.len() - 1, rich.len(), range.clone(), false);
            }
            Md::Start(Tag::Strong) => {
                bold += 1;
                marks.strong_delim = delim_at(src, range.start);
            }
            Md::End(TagEnd::Strong) => bold = bold.checked_sub(1)?,
            Md::Start(Tag::Emphasis) => {
                italic += 1;
                marks.delim = delim_at(src, range.start);
            }
            Md::End(TagEnd::Emphasis) => italic = italic.checked_sub(1)?,
            Md::Start(Tag::Strikethrough) => {
                strike += 1;
                marks.strike_delim = if src[range.start..].starts_with("~~") {
                    StrikeDelim::Double
                } else {
                    StrikeDelim::Single
                };
            }
            Md::End(TagEnd::Strikethrough) => strike = strike.checked_sub(1)?,
            Md::InlineMath(tex) => {
                let written = src.get(range.clone())?;
                if tex_of(written) != Some(&**tex) {
                    return None;
                }
                let mut m = marks.clone();
                m.math = Some(written.into());
                let at = rich.len();
                let last = rich.runs().last();
                m.twin = last.is_some_and(|(_, l)| l.math == m.math && !l.twin);
                rich.push(&formula_text(written)?, &m);
                note(pieces, at, rich.len(), range.clone(), false);
            }
            Md::Start(Tag::Link {
                link_type,
                dest_url,
                title,
                ..
            }) if marks.link.is_none() => {
                let range = range.clone();
                let by = link_by(*link_type, src.get(range.clone())?)?;
                if title.contains(['\n', '\r']) {
                    return None;
                }
                let mut url = dest_url.to_string();
                if *link_type == LinkType::Email {
                    url.insert_str(0, "mailto:");
                }
                marks.link = Some(url.into());
                if !title.is_empty() || by != LinkBy::Url {
                    marks.form = Some(Arc::new(LinkForm {
                        title: title.to_string(),
                        by: by.clone(),
                    }));
                }
                if !matches!(by, LinkBy::Url | LinkBy::Label(_)) {
                    named = Some((rich.len(), pieces.len(), range));
                }
            }
            Md::End(TagEnd::Link) => {
                marks.link = None;
                marks.form = None;
                if let Some((at, piece, source)) = named.take() {
                    // `:x:` in an address is no emoji.
                    let own = src[source.clone()].starts_with('<');
                    if own && src[source.start + 1..source.end - 1] != rich.text()[at..] {
                        return None;
                    }
                    // One piece: an edit of the text writes the whole link.
                    pieces.truncate(piece);
                    note(pieces, at, rich.len(), source, false);
                }
            }
            _ => return None,
        }
        marks.bold = bold > 0;
        marks.italic = italic > 0;
        marks.strike = strike > 0;
        if !marks.bold {
            marks.strong_delim = Delim::Star;
        }
        if !marks.italic {
            marks.delim = Delim::Star;
        }
        if !marks.strike {
            marks.strike_delim = StrikeDelim::Double;
        }
    }
    Some(())
}

/// How the link `written` names its address. `None`: not in one line, or
/// with characters that a new spelling could not repeat.
fn link_by(kind: LinkType, written: &str) -> Option<LinkBy> {
    let own =
        |label: &str| (!label.contains(['\n', '\r', '|', '\\'])).then(|| label.trim().to_string());
    let text = |tail: &str| own(written.strip_prefix('[')?.strip_suffix(tail)?);
    Some(match kind {
        LinkType::Inline => LinkBy::Url,
        LinkType::Reference | LinkType::ReferenceUnknown => {
            let body = written.strip_suffix(']')?;
            LinkBy::Label(own(&body[body.rfind('[')? + 1..])?)
        }
        LinkType::Collapsed | LinkType::CollapsedUnknown => LinkBy::Collapsed(text("][]")?),
        LinkType::Shortcut | LinkType::ShortcutUnknown => LinkBy::Shortcut(text("]")?),
        LinkType::Autolink | LinkType::Email => LinkBy::Auto,
    })
}

/// The TeX of a formula written with its delimiters.
pub(super) fn tex_of(written: &str) -> Option<&str> {
    if let Some(body) = written.strip_prefix("\\(") {
        return body.strip_suffix("\\)").map(str::trim);
    }
    written.strip_prefix('$')?.strip_suffix('$')
}

/// How the formula `written` shows in a line of text. `None`: it does not
/// fit there as one piece.
pub(super) fn formula_text(written: &str) -> Option<String> {
    let tex = tex_of(written)?;
    if tex.contains(['\n', '\r']) {
        return None;
    }
    let shown = crate::tex_unicode::to_unicode(tex);
    let whole = !shown.contains(['\n', '\r', '\t', crate::compat::FILLER])
        && !shown.starts_with(char::is_whitespace)
        && !shown.ends_with(char::is_whitespace)
        && !shown.is_empty();
    whole.then_some(shown)
}

/// The text that `![[Note|text]]` shows.
pub(super) fn embed_text(written: &str) -> Option<String> {
    let place = Place {
        shape: Shape::Block {
            item: false,
            quote: false,
        },
        refs: None,
    };
    let (rich, _) = read_inline(written, place, true)?;
    let mut runs = rich.runs();
    let form = runs.next()?.1.form.as_deref();
    let one = form.is_some_and(|f| f.by == LinkBy::Embed) && runs.next().is_none();
    one.then(|| rich.text().to_string())
}

/// The formula `was` with the TeX `tex` in it. `None`: a line of text cannot
/// hold it.
pub(super) fn formula_with(was: &str, tex: &str) -> Option<String> {
    let tex = tex.trim();
    let written = if was.starts_with("\\(") {
        format!("\\({tex}\\)")
    } else {
        format!("${tex}$")
    };
    let place = Place {
        shape: Shape::Block {
            item: false,
            quote: false,
        },
        refs: None,
    };
    let (rich, _) = read_inline(&written, place, true)?;
    let mut runs = rich.runs();
    let one = runs.next()?.1.math.as_deref() == Some(&*written) && runs.next().is_none();
    one.then_some(written)
}

/// `ev` with the text of its words changed by `f`.
fn map_text<'a>(ev: Md<'a>, f: impl Fn(&str) -> Option<String>) -> Md<'a> {
    let fit = |s: CowStr<'a>| f(&s).map_or(s, CowStr::from);
    match ev {
        Md::Text(t) => Md::Text(fit(t)),
        Md::Code(t) => Md::Code(fit(t)),
        Md::InlineMath(t) => Md::InlineMath(fit(t)),
        Md::DisplayMath(t) => Md::DisplayMath(fit(t)),
        Md::Html(t) => Md::Html(fit(t)),
        Md::InlineHtml(t) => Md::InlineHtml(fit(t)),
        ev => ev,
    }
}

/// `ev` without the CJK rewrite's markers `m`.
fn unmark(ev: Md<'_>, m: Markers) -> Md<'_> {
    fn strip(s: CowStr<'_>, m: Markers) -> CowStr<'_> {
        if s.contains(m) {
            CowStr::from(s.replace(m, ""))
        } else {
            s
        }
    }
    match ev {
        Md::Text(t) => Md::Text(strip(t, m)),
        Md::Code(t) => Md::Code(strip(t, m)),
        Md::InlineMath(t) => Md::InlineMath(strip(t, m)),
        Md::DisplayMath(t) => Md::DisplayMath(strip(t, m)),
        Md::Html(t) => Md::Html(strip(t, m)),
        Md::InlineHtml(t) => Md::InlineHtml(strip(t, m)),
        Md::Start(Tag::Link {
            link_type,
            dest_url,
            title,
            id,
        }) => Md::Start(Tag::Link {
            link_type,
            dest_url: strip(dest_url, m),
            title: strip(title, m),
            id,
        }),
        Md::Start(Tag::Image {
            link_type,
            dest_url,
            title,
            id,
        }) => Md::Start(Tag::Image {
            link_type,
            dest_url: strip(dest_url, m),
            title: strip(title, m),
            id,
        }),
        ev => ev,
    }
}

/// Display math as the model holds it: a line after the first that starts
/// with `MATH_GUARD` and then reads as block syntax was written with the
/// guard (`markdown_write::protect_math`), which comes off.
fn unprotect_math(source: &str) -> String {
    use super::markdown_write::{reads_as_block_start, MATH_GUARD};
    let mut out = String::with_capacity(source.len());
    for (k, line) in source.split('\n').enumerate() {
        if k > 0 {
            out.push('\n');
            if let Some(rest) = line.strip_prefix(MATH_GUARD) {
                if reads_as_block_start(rest) {
                    out.push_str(rest);
                    continue;
                }
            }
        }
        out.push_str(line);
    }
    out
}

fn eol_trimmed(s: &str) -> &str {
    s.trim_end_matches(['\n', '\r'])
}

fn heading(src: &str, range: Range<usize>, level: u8, inner: &[Ev<'_>]) -> Option<Seed> {
    let rich = inline(src, inner)?;
    let text = &src[range.clone()];
    let setext = !text.trim_start_matches([' ', '\t']).starts_with('#');
    let mut syntax = Syntax {
        setext,
        ..Syntax::default()
    };
    if setext {
        // The underline is the last non-empty line of the range.
        let lines: Vec<&str> = eol_trimmed(text).lines().collect();
        syntax.closer = lines.last()?.trim_end_matches('\r').to_string();
    } else {
        let first = inner.first().map(|e| e.1.start);
        let last = inner.last().map(|e| e.1.end);
        let line_end = range.start + eol_trimmed(text).len();
        match (first, last) {
            (Some(a), Some(b)) if a >= range.start && b <= line_end => {
                syntax.opener = src[range.start..a].to_string();
                syntax.closer = src[b..line_end].to_string();
            }
            (None, None) => syntax.opener = src[range.start..line_end].to_string(),
            _ => return None,
        }
    }
    Some(Seed {
        range,
        path: Vec::new(),
        kind: Kind::Text {
            role: Role::Heading(level),
            rich,
        },
        syntax,
    })
}

/// Width in columns of a list marker, tabs to the next multiple of 4.
pub(super) fn columns(s: &str) -> usize {
    s.chars().fold(0, |col, c| {
        if c == '\t' {
            col + 4 - col % 4
        } else {
            col + 1
        }
    })
}

/// An open container while walking the events, with the byte where it
/// starts in the source.
struct Open {
    c: Container,
    start: usize,
}

/// The event that ends the HTML element the block at `i` opens and does not
/// close; `end` is where the block itself ends. Only a sibling ends it.
fn element_end(src: &str, events: &[Ev<'_>], i: usize, end: usize) -> Option<usize> {
    let mut open: Vec<BlockTag> = Vec::new();
    let (mut from, mut to) = (i, end);
    loop {
        if matches!(events[from].0, Md::Start(Tag::HtmlBlock)) {
            for piece in html_pieces(&src[events[from].1.clone()]) {
                match piece {
                    HtmlPiece::Open(tag, _) => open.push(tag),
                    HtmlPiece::Close(tag) => {
                        if let Some(k) = open.iter().rposition(|t| *t == tag) {
                            open.truncate(k);
                        }
                    }
                    _ => {}
                }
            }
            if open.is_empty() {
                return Some(to);
            }
        }
        from = to + 1;
        if from >= events.len() {
            return None;
        }
        to = matching_end(&events[from..], 0) + from;
        if !matches!(events[from].0, Md::Start(_)) {
            to = from;
        }
    }
}

/// The first line of a callout.
struct CalloutTitle {
    range: Range<usize>,
    kind: Kind,
    syntax: Syntax,
    /// The event of the quote after the title and its line end.
    next: usize,
}

/// Turns block events into leaves with paths.
struct Walk<'s, 'i> {
    src: &'s str,
    ids: &'i mut Ids,
    seeds: Vec<Seed>,
    stack: Vec<Open>,
    /// Items that have their first leaf, with their indentation.
    item_cont: HashMap<u64, String>,
    /// The marker of each quote as its lines repeat it (`"> "` or `">"`).
    quote_cont: HashMap<u64, String>,
    /// A task box that came before its paragraph's start event.
    task: Option<(bool, Range<usize>)>,
    /// HTML elements that nothing closes.
    unclosed: usize,
}

/// Each element that nothing closes costs a walk to the end of the file:
/// after this many, HTML blocks stand alone.
const MAX_UNCLOSED: usize = 32;

/// An event that belongs to inline text (a tight item holds them without
/// a paragraph around them).
fn is_inline(e: &Md<'_>) -> bool {
    match e {
        Md::Text(_)
        | Md::Code(_)
        | Md::InlineMath(_)
        | Md::DisplayMath(_)
        | Md::SoftBreak
        | Md::HardBreak
        | Md::InlineHtml(_)
        | Md::FootnoteReference(_)
        | Md::TaskListMarker(_) => true,
        Md::Start(t) => matches!(
            t,
            Tag::Emphasis | Tag::Strong | Tag::Strikethrough | Tag::Link { .. } | Tag::Image { .. }
        ),
        Md::End(t) => matches!(
            t,
            TagEnd::Emphasis
                | TagEnd::Strong
                | TagEnd::Strikethrough
                | TagEnd::Link
                | TagEnd::Image
        ),
        _ => false,
    }
}

impl Walk<'_, '_> {
    fn line_start(&self, at: usize) -> usize {
        self.src[..at].rfind('\n').map_or(0, |n| n + 1)
    }

    fn path(&self) -> Vec<Container> {
        self.stack.iter().map(|o| o.c.clone()).collect()
    }

    /// The prefix of every open container on the line from `line_start`
    /// to `end` (where the node's own text, or its task box, starts).
    fn levels(&mut self, line_start: usize, end: usize) -> Vec<Prefix> {
        let end = end.max(line_start);
        let src = self.src;
        let line = &src[line_start..end];
        let mut pos = 0;
        let mut out = Vec::new();
        for k in 0..self.stack.len() {
            let key = self.stack[k].c.key();
            match self.stack[k].c {
                Container::List { .. } => out.push(Prefix {
                    key,
                    ..Prefix::default()
                }),
                Container::Quote { key } => {
                    let rest = &line[pos..];
                    let sp = rest.len() - rest.trim_start_matches(' ').len();
                    let take = if sp <= 3 && rest[sp..].starts_with('>') {
                        let t = sp + 1;
                        t + rest[t..].starts_with(' ') as usize
                    } else {
                        0
                    };
                    let first = &rest[..take];
                    let cont = self
                        .quote_cont
                        .entry(key)
                        .or_insert_with(|| {
                            if first.trim().is_empty() {
                                "> ".to_string()
                            } else {
                                first.trim_start().to_string()
                            }
                        })
                        .clone();
                    pos += take;
                    out.push(Prefix {
                        key,
                        first: if take == 0 {
                            cont.clone()
                        } else {
                            first.to_string()
                        },
                        cont,
                    });
                }
                Container::Item { key } => {
                    if let Some(cont) = self.item_cont.get(&key).cloned() {
                        // The item's indentation, in columns: a tab
                        // (to the next multiple of 4) counts as well as
                        // spaces, so `- a\n\t- b` nests `b` in `a`.
                        let rest = &line[pos..];
                        let (mut col, mut used) = (0, 0);
                        for ch in rest.chars() {
                            if col >= cont.len() {
                                break;
                            }
                            match ch {
                                ' ' => col += 1,
                                '\t' => col = (col / 4 + 1) * 4,
                                _ => break,
                            }
                            used += 1;
                        }
                        pos += used;
                        out.push(Prefix {
                            key,
                            first: cont.clone(),
                            cont,
                        });
                    } else {
                        // The item starts on this line: its marker runs to
                        // the next container that starts here, else to the
                        // text.
                        let next = self.stack[k + 1..]
                            .iter()
                            .filter(|o| !matches!(o.c, Container::List { .. }))
                            .map(|o| o.start)
                            .find(|&s| s >= line_start + pos && s <= end)
                            .unwrap_or(end);
                        let marker = &src[line_start + pos..next];
                        // An empty first line: one blank counts as the marker's.
                        let bare = !marker.ends_with([' ', '\t']);
                        let cont = " ".repeat((columns(marker) + bare as usize).max(2));
                        self.item_cont.insert(key, cont.clone());
                        pos = next - line_start;
                        out.push(Prefix {
                            key,
                            first: marker.to_string(),
                            cont,
                        });
                    }
                }
            }
        }
        out
    }

    /// A leaf with `range` (its content, from the first byte of its text)
    /// and the open containers as its path. `text_at` is where the text of
    /// the node starts on its first line (after the task box, if any is
    /// part of the content).
    fn push(&mut self, range: Range<usize>, prefix_end: usize, kind: Kind, mut syntax: Syntax) {
        let line_start = self.line_start(range.start);
        syntax.levels = self.levels(line_start, prefix_end);
        if let (Some(Container::Item { .. }), Some(last)) =
            (self.stack.last().map(|o| &o.c), syntax.levels.last())
        {
            syntax.opener = last.first.clone();
            syntax.indent = last.cont.clone();
        }
        if self.stack.is_empty() {
            syntax.levels.clear();
        }
        self.seeds.push(Seed {
            range: line_start..range.end,
            path: self.path(),
            kind,
            syntax,
        });
    }

    fn opaque(&mut self, range: Range<usize>) {
        let at = range.start;
        self.push(range, at, Kind::Opaque, Syntax::default());
    }

    /// For indented code starting on the same line as a list item's marker,
    /// CommonMark gives the marker at most one space of padding and keeps the
    /// remaining indentation (including the 4-space code prefix) inside the code.
    fn indented_code_prefix_end(&self, range: &Range<usize>) -> usize {
        let Some(Open {
            c: Container::Item { key },
            start,
        }) = self.stack.last()
        else {
            return range.start;
        };
        if self.item_cont.contains_key(key) {
            return range.start;
        }
        let line_start = self.line_start(range.start);
        if *start < line_start || *start >= range.start {
            return range.start;
        }
        let s = &self.src[*start..range.start];
        let trimmed = s.trim_start_matches(' ');
        let sp = s.len() - trimmed.len();
        let after = if trimmed.starts_with(['-', '*', '+']) {
            *start + sp + 1
        } else {
            let digits = trimmed.bytes().take_while(u8::is_ascii_digit).count();
            if digits > 0 && matches!(trimmed.as_bytes().get(digits), Some(b'.' | b')')) {
                *start + sp + digits + 1
            } else {
                return range.start;
            }
        };
        if self.src.as_bytes().get(after) == Some(&b' ') {
            after + 1
        } else {
            after
        }
    }

    /// A paragraph (or a tight item's text): `events` are its inline
    /// events, `range` its source.
    fn text(&mut self, range: Range<usize>, events: &[Ev<'_>]) {
        let mut events = events;
        let mut task = None;
        let mut prefix_end = range.start;
        let first = match (self.task.take(), events.first()) {
            (Some(t), _) => Some((t, false)),
            (None, Some((Md::TaskListMarker(c), r))) => Some(((*c, r.clone()), true)),
            _ => None,
        };
        if let Some(((checked, r), own)) = first {
            let rest = if own { &events[1..] } else { events };
            let next = rest.first().map_or(r.end, |e| e.1.start);
            task = Some(TaskBox {
                checked,
                raw: self.src[r.start..next].to_string(),
            });
            prefix_end = r.start;
            events = rest;
        }
        if let Some((kind, mut syntax)) = self.try_special_inline(events) {
            // A task item's image or math keeps its box (`- [ ] ![a](u)`).
            syntax.task = task;
            self.push(range, prefix_end, kind, syntax);
            return;
        }
        match inline(self.src, events).filter(|r| !only_embeds(r)) {
            Some(rich) => self.push(
                range,
                prefix_end,
                Kind::Text {
                    role: Role::Paragraph,
                    rich,
                },
                Syntax {
                    task,
                    ..Syntax::default()
                },
            ),
            None => self.opaque(range),
        }
    }

    /// The marker of a callout at the start of a quote's content.
    fn callout_marker(&self, inner: &[Ev<'_>]) -> Option<CalloutHead> {
        let (Md::Start(Tag::Paragraph), range) = inner.first()? else {
            return None;
        };
        let line = self.src[range.clone()].lines().next()?;
        let head = callout_head(line)?;
        // Read as text: `[!note](url)` is a link.
        let end = range.start + head.len;
        inner[1..matching_end(inner, 0)]
            .iter()
            .take_while(|e| e.1.start < end)
            .all(|(e, r)| matches!(e, Md::Text(t) if self.src.get(r.clone()) == Some(&**t)))
            .then_some(head)
    }

    /// A callout the reader draws: it folds, or its title line is not one
    /// leaf of text.
    fn is_drawn_callout(&self, inner: &[Ev<'_>]) -> bool {
        self.callout_marker(inner)
            .is_some_and(|head| head.fold.is_some() || self.callout_title(inner, &head).is_none())
    }

    fn callout(&self, inner: &[Ev<'_>]) -> Option<CalloutTitle> {
        let head = self.callout_marker(inner)?;
        self.callout_title(inner, &head)
    }

    fn callout_title(&self, inner: &[Ev<'_>], head: &CalloutHead) -> Option<CalloutTitle> {
        let para = inner[0].1.clone();
        let text = &inner[1..matching_end(inner, 0)];
        let start = para.start + head.len;
        let brk = text
            .iter()
            .position(|e| matches!(e.0, Md::SoftBreak | Md::HardBreak))
            .unwrap_or(text.len());
        let mut depth = 0i32;
        let mut title: Vec<Ev<'_>> = Vec::new();
        for (e, r) in &text[..brk] {
            match e {
                Md::Start(_) => depth += 1,
                Md::End(_) => depth -= 1,
                _ => {}
            }
            // What is left of the text after the marker.
            if r.end <= start && r.start < start {
                continue;
            }
            let from = r.start.max(start);
            let e = if from > r.start {
                Md::Text(CowStr::from(&self.src[from..r.end]))
            } else {
                e.clone()
            };
            title.push((e, from..r.end));
        }
        // A style or a link goes on in the next line, or the line ends in a
        // hard break.
        if depth != 0 || matches!(text.get(brk), Some((Md::HardBreak, _))) {
            return None;
        }
        let line = self.src[para.clone()].lines().next()?;
        Some(CalloutTitle {
            range: para.start..para.start + line.len(),
            kind: Kind::Text {
                role: Role::Paragraph,
                rich: inline(self.src, &title)?,
            },
            syntax: Syntax {
                callout: Some(CalloutBox {
                    kind: head.kind.clone(),
                    raw: self.src[para.start..start].to_string(),
                }),
                ..Syntax::default()
            },
            next: 1 + (brk + 1).min(text.len()),
        })
    }

    /// A footnote's text with its label, when it is one paragraph; else the
    /// whole note as source.
    fn footnote(&mut self, range: Range<usize>, inner: &[Ev<'_>]) {
        let in_item = |o: &Open| matches!(o.c, Container::Item { .. });
        let inner = note_text(inner).filter(|_| !self.stack.iter().any(in_item));
        let rich = inner.and_then(|inner| {
            let mut rich = note_head(self.src, range.start, inner, &mut Vec::new())?;
            inline_mapped(self.src, inner, true, &mut rich, &mut Vec::new())?;
            Some(rich)
        });
        let Some(rich) = rich else {
            self.opaque(range);
            return;
        };
        let at = range.start;
        let kind = Kind::Text {
            role: Role::Paragraph,
            rich,
        };
        self.push(range, at, kind, Syntax::default());
    }

    fn try_special_inline(&self, events: &[Ev<'_>]) -> Option<(Kind, Syntax)> {
        let is_ws = |ev: &Md<'_>| match ev {
            Md::Text(t) => t.trim().is_empty(),
            Md::SoftBreak => true,
            _ => false,
        };
        let first = events.iter().position(|(e, _)| !is_ws(e))?;
        let last = events.iter().rposition(|(e, _)| !is_ws(e))?;
        let trimmed = &events[first..=last];

        if let [(Md::DisplayMath(source), r)] = trimmed {
            let raw = &self.src[r.clone()];
            if raw.starts_with("$$") && raw.ends_with("$$") && raw.len() >= 4 {
                return Some((
                    Kind::Diagram {
                        kind: DiagramKind::Math,
                        source: unprotect_math(source),
                    },
                    Syntax::default(),
                ));
            }
            return None;
        }

        let (link, img_slice) = match trimmed {
            [(
                Md::Start(Tag::Link {
                    link_type: LinkType::Inline,
                    dest_url,
                    title,
                    ..
                }),
                _,
            ), inner @ .., (Md::End(TagEnd::Link), _)]
                if title.is_empty() =>
            {
                (Some(dest_url.to_string()), inner)
            }
            other => (None, other),
        };

        let [(
            Md::Start(Tag::Image {
                link_type: LinkType::Inline,
                dest_url,
                title,
                ..
            }),
            _,
        ), alt_events @ .., (Md::End(TagEnd::Image), _)] = img_slice
        else {
            return None;
        };

        let mut alt = String::new();
        for (ev, _) in alt_events {
            match ev {
                Md::Text(t) if !t.contains(['\n', '\r']) => alt.push_str(t),
                _ => return None,
            }
        }
        Some((
            Kind::Image {
                url: dest_url.to_string(),
                alt,
                title: title.to_string(),
                link,
            },
            Syntax::default(),
        ))
    }

    fn code_block(
        &mut self,
        range: Range<usize>,
        cb_kind: &pulldown_cmark::CodeBlockKind<'_>,
        inner: &[Ev<'_>],
    ) {
        let mut body = String::new();
        for (ev, _) in inner {
            match ev {
                Md::Text(t) => body.push_str(t),
                _ => {
                    self.opaque(range);
                    return;
                }
            }
        }
        let text = body.strip_suffix('\n').unwrap_or(&body).to_string();
        match cb_kind {
            pulldown_cmark::CodeBlockKind::Indented => {
                let at = self.indented_code_prefix_end(&range);
                self.push(
                    range,
                    at,
                    Kind::Code {
                        lang: String::new(),
                        text,
                    },
                    Syntax {
                        indented: true,
                        ..Syntax::default()
                    },
                );
            }
            pulldown_cmark::CodeBlockKind::Fenced(info) => {
                let first_line = eol_trimmed(self.src[range.clone()].lines().next().unwrap_or(""));
                let indent_len = first_line.len() - first_line.trim_start_matches(' ').len();
                let after = &first_line[indent_len..];
                let Some(fence_ch) = after.chars().next().filter(|&c| c == '`' || c == '~') else {
                    self.opaque(range);
                    return;
                };
                let run = after.bytes().take_while(|&b| b == fence_ch as u8).count();
                if indent_len > 3 || run < 3 {
                    self.opaque(range);
                    return;
                }
                let after_fence = &after[run..];
                let ws_len = after_fence.len() - after_fence.trim_start_matches([' ', '\t']).len();
                let fence_indent = first_line[..indent_len].to_string();
                let fence = after[..run].to_string();
                let fence_ws = after_fence[..ws_len].to_string();
                let code_empty_fence = inner.is_empty();
                let info_str = info.as_ref();
                // A formula, drawn by the reader.
                if info_str
                    .split_whitespace()
                    .next()
                    .is_some_and(|l| l.eq_ignore_ascii_case("math"))
                {
                    self.opaque(range);
                    return;
                }
                let (kind, diagram_info) = match info_str {
                    "mermaid" => (
                        Kind::Diagram {
                            kind: DiagramKind::Mermaid,
                            source: text,
                        },
                        String::from("mermaid"),
                    ),
                    "dot" | "graphviz" => (
                        Kind::Diagram {
                            kind: DiagramKind::Dot,
                            source: text,
                        },
                        info_str.to_string(),
                    ),
                    _ => (
                        Kind::Code {
                            lang: info_str.to_string(),
                            text,
                        },
                        String::new(),
                    ),
                };
                let at = range.start;
                self.push(
                    range,
                    at,
                    kind,
                    Syntax {
                        fence,
                        fence_indent,
                        fence_ws,
                        code_empty_fence,
                        diagram_info,
                        ..Syntax::default()
                    },
                );
            }
        }
    }

    fn table_block(
        &mut self,
        range: Range<usize>,
        aligns: &[pulldown_cmark::Alignment],
        inner: &[Ev<'_>],
    ) {
        let Some((head, rows)) = self.parse_table_rows(inner) else {
            self.opaque(range);
            return;
        };
        if head.is_empty()
            || rows.iter().any(|r| r.len() != head.len())
            || self.has_extra_cells(inner)
        {
            self.opaque(range);
            return;
        }
        let align = aligns
            .iter()
            .map(|a| match a {
                pulldown_cmark::Alignment::None => Alignment::None,
                pulldown_cmark::Alignment::Left => Alignment::Left,
                pulldown_cmark::Alignment::Center => Alignment::Center,
                pulldown_cmark::Alignment::Right => Alignment::Right,
            })
            .collect::<Vec<_>>();
        let align = if align.len() == head.len() {
            align
        } else {
            vec![Alignment::None; head.len()]
        };

        let at = range.start;
        let line_start = self.line_start(range.start);
        let levels = self.levels(line_start, at);
        // Each line as written, with its container prefixes and its own
        // line end (none on the last): a clean row is written back as is.
        let lines: Vec<String> = eol_trimmed(&self.src[line_start..range.end])
            .split_inclusive('\n')
            .map(ToString::to_string)
            .collect();
        if lines.len() != 2 + rows.len() {
            // Re-using Opaque still needs clean levels without duplicating work.
            self.seeds.push(Seed {
                range: line_start..range.end,
                path: self.path(),
                kind: Kind::Opaque,
                syntax: Syntax {
                    levels,
                    ..Syntax::default()
                },
            });
            return;
        }
        let table_syntax = TableSyntax {
            head_line: lines[0].clone(),
            head_dirty: false,
            delim_line: lines[1].clone(),
            delim_dirty: false,
            body_lines: lines[2..].iter().map(|l| (l.clone(), false)).collect(),
            levels: if self.stack.is_empty() {
                Vec::new()
            } else {
                levels.clone()
            },
        };
        let mut syntax = Syntax {
            levels,
            table: Some(table_syntax),
            ..Syntax::default()
        };
        if let (Some(Container::Item { .. }), Some(last)) =
            (self.stack.last().map(|o| &o.c), syntax.levels.last())
        {
            syntax.opener = last.first.clone();
            syntax.indent = last.cont.clone();
        }
        if self.stack.is_empty() {
            syntax.levels.clear();
        }
        self.seeds.push(Seed {
            range: line_start..range.end,
            path: self.path(),
            kind: Kind::Table(Table { align, head, rows }),
            syntax,
        });
    }

    /// A row with more cells than the header: the reader drops the extra
    /// cells, so the model would lose their text (decision R1-7).
    fn has_extra_cells(&self, inner: &[Ev<'_>]) -> bool {
        let mut last_cell_end = None;
        let mut content_end = 0;
        for (ev, r) in inner {
            match ev {
                Md::Start(Tag::TableHead | Tag::TableRow) => {
                    content_end = r.start + self.src[r.clone()].trim_end().len();
                }
                // A cell the reader adds to a short row is empty, after the row.
                Md::End(TagEnd::TableCell) if !(r.is_empty() && r.start >= content_end) => {
                    last_cell_end = Some(r.end);
                }
                Md::End(TagEnd::TableHead | TagEnd::TableRow) => {
                    if let Some(end) = last_cell_end.take() {
                        // Only `|` and spaces after the last cell: empty
                        // extra cells, no text to lose; still a table.
                        let rest = &self.src[end..r.end.max(end)];
                        if !rest.chars().all(|c| c == '|' || c.is_whitespace()) {
                            return true;
                        }
                    }
                }
                _ => {}
            }
        }
        false
    }

    fn parse_table_rows(&self, inner: &[Ev<'_>]) -> Option<(Vec<Rich>, Vec<Vec<Rich>>)> {
        let mut head: Option<Vec<Rich>> = None;
        let mut rows: Vec<Vec<Rich>> = Vec::new();
        let mut k = 0;
        while k < inner.len() {
            let (ev, _) = &inner[k];
            match ev {
                Md::Start(Tag::TableHead) => {
                    let close = k + matching_end(&inner[k..], 0);
                    let cells = self.parse_table_cells(&inner[k + 1..close])?;
                    head = Some(cells);
                    k = close + 1;
                }
                Md::Start(Tag::TableRow) => {
                    let close = k + matching_end(&inner[k..], 0);
                    let cells = self.parse_table_cells(&inner[k + 1..close])?;
                    rows.push(cells);
                    k = close + 1;
                }
                _ => return None,
            }
        }
        Some((head?, rows))
    }

    fn parse_table_cells(&self, row_events: &[Ev<'_>]) -> Option<Vec<Rich>> {
        let mut cells = Vec::new();
        let mut k = 0;
        while k < row_events.len() {
            let Md::Start(Tag::TableCell) = &row_events[k].0 else {
                return None;
            };
            let close = k + matching_end(&row_events[k..], 0);
            cells.push(inline(self.src, &row_events[k + 1..close])?);
            k = close + 1;
        }
        Some(cells)
    }

    fn blocks(&mut self, events: &[Ev<'_>]) {
        let mut i = 0;
        while i < events.len() {
            let (event, range) = &events[i];
            if is_inline(event) {
                let j = i + events[i..]
                    .iter()
                    .position(|(e, _)| !is_inline(e))
                    .unwrap_or(events.len() - i);
                if j == i + 1
                    && matches!(event, Md::TaskListMarker(_))
                    && matches!(events.get(j), Some((Md::Start(Tag::Paragraph), _)))
                {
                    if let Md::TaskListMarker(c) = event {
                        self.task = Some((*c, range.clone()));
                    }
                    i = j;
                    continue;
                }
                let r = events[i].1.start..events[i..j].iter().map(|e| e.1.end).max().unwrap();
                self.text(r, &events[i..j]);
                i = j;
                continue;
            }
            if matches!(event, Md::Rule) {
                let raw = eol_trimmed(&self.src[range.clone()]);
                let indent_len = raw.len() - raw.trim_start_matches(' ').len();
                let syntax = Syntax {
                    fence_indent: raw[..indent_len].to_string(),
                    rule_marker: raw[indent_len..].to_string(),
                    ..Syntax::default()
                };
                self.push(range.clone(), range.start, Kind::Rule, syntax);
                i += 1;
                continue;
            }
            let Md::Start(tag) = event else {
                self.opaque(range.clone());
                i += 1;
                continue;
            };
            let end = matching_end(events, i);
            let inner = &events[i + 1..end];
            match tag {
                Tag::Paragraph => self.text(range.clone(), inner),
                Tag::Heading { level, .. } => {
                    match heading(self.src, range.clone(), *level as u8, inner) {
                        Some(seed) => {
                            let at = range.start;
                            self.push(seed.range, at, seed.kind, seed.syntax)
                        }
                        None => self.opaque(range.clone()),
                    }
                }
                // Deeper than the reader nests: shown, and edited as source.
                Tag::BlockQuote(_) | Tag::List(_)
                    if self.stack.len() + 2 > crate::ast::MAX_NESTING =>
                {
                    self.opaque(range.clone())
                }
                Tag::BlockQuote(_) if self.is_drawn_callout(inner) => self.opaque(range.clone()),
                Tag::BlockQuote(_) if !inner.is_empty() => {
                    let title = self.callout(inner);
                    let key = self.ids.key();
                    self.stack.push(Open {
                        c: Container::Quote { key },
                        start: range.start,
                    });
                    match title {
                        Some(t) => {
                            self.push(t.range.clone(), t.range.start, t.kind, t.syntax);
                            let close = matching_end(inner, 0);
                            let text = &inner[t.next..close];
                            if let Some(first) = text.first() {
                                self.text(first.1.start..inner[0].1.end, text);
                            }
                            self.blocks(&inner[close + 1..]);
                        }
                        None => self.blocks(inner),
                    }
                    self.stack.pop();
                }
                Tag::List(start) => self.list(range.clone(), start.is_some(), inner),
                Tag::CodeBlock(kind) => self.code_block(range.clone(), kind, inner),
                Tag::Table(aligns) => self.table_block(range.clone(), aligns, inner),
                Tag::FootnoteDefinition(_) => self.footnote(range.clone(), inner),
                // `<details>` and what it holds, up to `</details>`, are one
                // leaf: apart from it, the text would show beside it.
                Tag::HtmlBlock => {
                    let mut last = end;
                    if self.unclosed < MAX_UNCLOSED {
                        match element_end(self.src, events, i, end) {
                            Some(k) => last = k,
                            None => self.unclosed += 1,
                        }
                    }
                    self.opaque(range.start..events[last].1.end);
                    i = last + 1;
                    continue;
                }
                _ => self.opaque(range.clone()),
            }
            i = end + 1;
        }
    }

    /// pulldown-cmark starts a list nested with a tab, and its first item,
    /// at the line end before it (`- a\n\t- b`): the range starts at the
    /// marker, as it does for a list nested with spaces.
    fn own_line(&self, range: Range<usize>) -> Range<usize> {
        let rest = &self.src[range.clone()];
        if !rest.starts_with(['\r', '\n']) {
            return range;
        }
        let lead = rest.len() - rest.trim_start_matches([' ', '\t', '\r', '\n']).len();
        (range.start + lead).min(range.end)..range.end
    }

    fn list(&mut self, range: Range<usize>, ordered: bool, inner: &[Ev<'_>]) {
        let range = self.own_line(range);
        // The items, and whether a paragraph is a direct child of one.
        let mut items: Vec<(Range<usize>, &[Ev<'_>])> = Vec::new();
        let mut k = 0;
        while k < inner.len() {
            let close = k + matching_end(&inner[k..], 0);
            items.push((self.own_line(inner[k].1.clone()), &inner[k + 1..close]));
            k = close + 1;
        }
        let loose = items.iter().any(|(_, body)| {
            let mut j = 0;
            while j < body.len() {
                if matches!(body[j].0, Md::Start(Tag::Paragraph)) {
                    return true;
                }
                j = match body[j].0 {
                    Md::Start(_) => matching_end(body, j) + 1,
                    _ => j + 1,
                };
            }
            false
        });
        let key = self.ids.key();
        self.stack.push(Open {
            c: Container::List {
                key,
                ordered,
                tight: !loose,
            },
            start: range.start,
        });
        for (item, body) in items {
            let key = self.ids.key();
            self.stack.push(Open {
                c: Container::Item { key },
                start: item.start,
            });
            let first_line = |item: &Range<usize>| {
                let line = &self.src[item.clone()];
                let end = line.find('\n').unwrap_or(line.len());
                item.start + eol_trimmed(&line[..end]).trim_end().len()
            };
            let empty = |walk: &mut Self, item: &Range<usize>| {
                let end = first_line(item);
                walk.push(
                    item.start..end,
                    end,
                    Kind::Text {
                        role: Role::Paragraph,
                        rich: Rich::default(),
                    },
                    Syntax::default(),
                );
            };
            match body.first() {
                // An empty item: an empty text leaf after its marker.
                None => empty(self, &item),
                // The item's content starts on the line after the marker:
                // an empty leaf for the marker's line, then the content.
                Some((_, r)) if self.line_start(r.start) != self.line_start(item.start) => {
                    empty(self, &item);
                    self.blocks(body);
                }
                Some(_) => self.blocks(body),
            }
            self.stack.pop();
        }
        self.stack.pop();
    }
}
