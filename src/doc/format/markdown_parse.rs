//! Markdown source to leaves (spec 5.1).
//!
//! M1 turns paragraphs, ATX and setext headings and flat bullet lists into
//! text leaves. Every other construct, and any of these that holds inline
//! syntax the model cannot hold, is one `Kind::Opaque` leaf with its source
//! slice. The decision is per leaf, never per document (D10).

use std::collections::HashMap;
use std::ops::Range;
use std::sync::Arc;

use pulldown_cmark::{CowStr, Event as Md, LinkType, Options, Parser, Tag, TagEnd};

use super::Parsed;
use crate::doc::model::{Container, Ids, Kind, Node, Prefix, Role, Syntax, TaskBox};
use crate::doc::rich::{Delim, HardBreak, Marks, Rich, StrikeDelim};

/// The reader's options without smart punctuation, which would change the
/// text.
pub(super) fn options() -> Options {
    let mut opts = Options::empty();
    opts.insert(Options::ENABLE_TABLES);
    opts.insert(Options::ENABLE_STRIKETHROUGH);
    opts.insert(Options::ENABLE_TASKLISTS);
    opts.insert(Options::ENABLE_MATH);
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
    let fm = frontmatter_len(source);
    let body = &source[fm..];
    // The reader's CJK emphasis rewrite (`parser.rs`, issue #6), so the
    // model reads `**粗體（括號）**後面` as bold as the reader does. Ranges
    // map back to `body`; the marker never reaches the model's text.
    let (cooked, inserts, marker) = crate::parser::preprocess_cjk_emphasis(body);
    let back = |off: usize| crate::parser::map_offset_back(off as u32, &inserts) as usize;
    let events: Vec<Ev<'_>> = Parser::new_ext(&cooked, options())
        .into_offset_iter()
        .map(|(ev, r)| match marker {
            Some(m) => (unmark(ev, m), back(r.start)..back(r.end)),
            None => (ev, r),
        })
        .collect();

    let mut walk = Walk {
        src: body,
        ids,
        seeds: Vec::new(),
        stack: Vec::new(),
        item_cont: HashMap::new(),
        quote_cont: HashMap::new(),
        task: None,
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

/// Inline events to marked text. `None`: something the model cannot hold.
fn inline(src: &str, events: &[Ev<'_>]) -> Option<Rich> {
    let mut rich = Rich::default();
    let mut marks = Marks::default();
    let (mut bold, mut italic, mut strike) = (0u32, 0u32, 0u32);
    for (event, range) in events {
        match event {
            Md::Text(t) => {
                if t.contains(['\n', '\r']) {
                    return None;
                }
                rich.push(t, &marks)
            }
            Md::Code(t) => {
                let mut m = marks.clone();
                m.code = true;
                rich.push(t, &m);
            }
            Md::SoftBreak => rich.push_break(&marks),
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
            Md::Start(Tag::Link {
                link_type: LinkType::Inline,
                dest_url,
                title,
                ..
            }) if title.is_empty() && marks.link.is_none() => {
                marks.link = Some(Arc::from(&**dest_url))
            }
            Md::End(TagEnd::Link) => marks.link = None,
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
    Some(rich)
}

/// `ev` without the CJK rewrite's marker character `m`.
fn unmark(ev: Md<'_>, m: char) -> Md<'_> {
    fn strip(s: CowStr<'_>, m: char) -> CowStr<'_> {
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
        ev => ev,
    }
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
}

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
                        let rest = &line[pos..];
                        let sp = rest.len() - rest.trim_start_matches(' ').len();
                        pos += sp.min(cont.len());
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
                        let cont = " ".repeat(columns(marker).max(2));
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
        match inline(self.src, events) {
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
                Tag::BlockQuote(_) if !inner.is_empty() => {
                    let key = self.ids.key();
                    self.stack.push(Open {
                        c: Container::Quote { key },
                        start: range.start,
                    });
                    self.blocks(inner);
                    self.stack.pop();
                }
                Tag::List(start) => self.list(range.clone(), start.is_some(), inner),
                Tag::CodeBlock(pulldown_cmark::CodeBlockKind::Indented) => {
                    let at = self.indented_code_prefix_end(range);
                    self.push(range.clone(), at, Kind::Opaque, Syntax::default());
                }
                _ => self.opaque(range.clone()),
            }
            i = end + 1;
        }
    }

    fn list(&mut self, range: Range<usize>, ordered: bool, inner: &[Ev<'_>]) {
        // The items, and whether a paragraph is a direct child of one.
        let mut items: Vec<(Range<usize>, &[Ev<'_>])> = Vec::new();
        let mut k = 0;
        while k < inner.len() {
            let close = k + matching_end(&inner[k..], 0);
            items.push((inner[k].1.clone(), &inner[k + 1..close]));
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
