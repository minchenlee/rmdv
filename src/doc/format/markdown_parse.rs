//! Markdown source to leaves (spec 5.1).
//!
//! M1 turns paragraphs, ATX and setext headings and flat bullet lists into
//! text leaves. Every other construct, and any of these that holds inline
//! syntax the model cannot hold, is one `Kind::Opaque` leaf with its source
//! slice. The decision is per leaf, never per document (D10).

use std::collections::HashMap;
use std::ops::Range;
use std::sync::Arc;

use pulldown_cmark::{CodeBlockKind, CowStr, Event as Md, LinkType, Options, Parser, Tag, TagEnd};

use super::markdown_write::fence_open;
use super::Parsed;
use crate::doc::model::{
    Alignment, Container, DiagramKind, Ids, Kind, Node, Prefix, Role, Syntax, Table, TableSyntax,
    TaskBox,
};
use crate::doc::rich::{Delim, HardBreak, Marks, Rich, StrikeDelim};

/// The reader's options without smart punctuation, which would change the
/// text.
pub(super) fn options() -> Options {
    Options::ENABLE_TABLES
        | Options::ENABLE_STRIKETHROUGH
        | Options::ENABLE_TASKLISTS
        | Options::ENABLE_MATH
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

type Ev<'a> = (Md<'a>, Range<usize>);

pub(super) fn parse(source: &str, ids: &mut Ids) -> Parsed {
    parse_with(source, ids, frontmatter_len(source))
}

/// `parse` without frontmatter: the source is a part of a document.
pub(super) fn parse_fragment(source: &str, ids: &mut Ids) -> Parsed {
    parse_with(source, ids, 0)
}

fn parse_with(source: &str, ids: &mut Ids, fm: usize) -> Parsed {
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
        seeds = vec![Seed {
            range: 0..body.len(),
            path: Vec::new(),
            kind: Kind::Opaque,
            syntax: Syntax::default(),
        }];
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

/// The `Start`..`End` groups that follow one another in `events`: the
/// start event of each and the events inside it.
fn children<'a, 'e>(events: &'a [Ev<'e>]) -> impl Iterator<Item = (&'a Ev<'e>, &'a [Ev<'e>])> {
    let mut k = 0;
    std::iter::from_fn(move || {
        let start = events.get(k)?;
        let close = k + matching_end(&events[k..], 0);
        let inner = &events[k + 1..close];
        k = close + 1;
        Some((start, inner))
    })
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

fn heading(src: &str, range: &Range<usize>, level: u8, inner: &[Ev<'_>]) -> Option<(Kind, Syntax)> {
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
    let role = Role::Heading(level);
    Some((Kind::Text { role, rich }, syntax))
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
        self.seed(line_start..range.end, kind, syntax);
    }

    /// A leaf with `range` (from the start of its first line) and `syntax`,
    /// whose levels are recorded.
    fn seed(&mut self, range: Range<usize>, kind: Kind, mut syntax: Syntax) {
        if let (Some(Container::Item { .. }), Some(last)) =
            (self.stack.last().map(|o| &o.c), syntax.levels.last())
        {
            syntax.opener = last.first.clone();
            syntax.indent = last.cont.clone();
        }
        self.seeds.push(Seed {
            range,
            path: self.path(),
            kind,
            syntax,
        });
    }

    fn opaque(&mut self, range: Range<usize>) {
        let at = range.start;
        self.push(range, at, Kind::Opaque, Syntax::default());
    }

    /// The leaf read from `range`, or an opaque one when it could not be
    /// read.
    fn leaf(&mut self, range: Range<usize>, prefix_end: usize, leaf: Option<(Kind, Syntax)>) {
        match leaf {
            Some((kind, syntax)) => self.push(range, prefix_end, kind, syntax),
            None => self.opaque(range),
        }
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
        after + (self.src.as_bytes().get(after) == Some(&b' ')) as usize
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
        let kind = self.try_special_inline(events).or_else(|| {
            let (role, rich) = (Role::Paragraph, inline(self.src, events)?);
            Some(Kind::Text { role, rich })
        });
        // A task item's image or math keeps its box (`- [ ] ![a](u)`).
        let syntax = Syntax {
            task,
            ..Syntax::default()
        };
        self.leaf(range, prefix_end, kind.map(|kind| (kind, syntax)));
    }

    /// A paragraph that is only display math, or only an image (with a
    /// link around it or not).
    fn try_special_inline(&self, events: &[Ev<'_>]) -> Option<Kind> {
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
            let framed = raw.starts_with("$$") && raw.ends_with("$$") && raw.len() >= 4;
            return framed.then(|| Kind::Diagram {
                kind: DiagramKind::Math,
                source: unprotect_math(source),
            });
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
        Some(Kind::Image {
            url: dest_url.to_string(),
            alt,
            title: title.to_string(),
            link,
        })
    }

    /// A code block whose events are all text; a fenced one is a diagram
    /// when its info string names one.
    fn code_block(
        &self,
        range: &Range<usize>,
        cb_kind: &CodeBlockKind<'_>,
        inner: &[Ev<'_>],
    ) -> Option<(Kind, Syntax)> {
        let mut body = String::new();
        for (ev, _) in inner {
            let Md::Text(t) = ev else { return None };
            body.push_str(t);
        }
        let text = body.strip_suffix('\n').unwrap_or(&body).to_string();
        let CodeBlockKind::Fenced(info) = cb_kind else {
            let lang = String::new();
            let syntax = Syntax {
                indented: true,
                ..Syntax::default()
            };
            return Some((Kind::Code { lang, text }, syntax));
        };
        let first_line = eol_trimmed(self.src[range.clone()].lines().next().unwrap_or(""));
        let (indent_len, _, run) = fence_open(first_line)?;
        let (fence_indent, after) = first_line.split_at(indent_len);
        let (fence, after_fence) = after.split_at(run);
        let ws_len = after_fence.len() - after_fence.trim_start_matches([' ', '\t']).len();
        let diagram = match info.as_ref() {
            "mermaid" => Some(DiagramKind::Mermaid),
            "dot" | "graphviz" => Some(DiagramKind::Dot),
            _ => None,
        };
        let (kind, diagram_info) = match diagram {
            Some(kind) => (Kind::Diagram { kind, source: text }, info.to_string()),
            None => (
                Kind::Code {
                    lang: info.to_string(),
                    text,
                },
                String::new(),
            ),
        };
        let syntax = Syntax {
            fence: fence.to_string(),
            fence_indent: fence_indent.to_string(),
            fence_ws: after_fence[..ws_len].to_string(),
            code_empty_fence: inner.is_empty(),
            diagram_info,
            ..Syntax::default()
        };
        Some((kind, syntax))
    }

    fn table_block(
        &mut self,
        range: Range<usize>,
        aligns: &[pulldown_cmark::Alignment],
        inner: &[Ev<'_>],
    ) {
        let table = self.parse_table_rows(inner).filter(|(head, rows)| {
            !head.is_empty()
                && rows.iter().all(|r| r.len() == head.len())
                && !self.has_extra_cells(inner)
        });
        let Some((head, rows)) = table else {
            self.opaque(range);
            return;
        };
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

        let line_start = self.line_start(range.start);
        let levels = self.levels(line_start, range.start);
        // Each line as written, with its container prefixes and its own
        // line end (none on the last): a clean row is written back as is.
        let lines: Vec<String> = eol_trimmed(&self.src[line_start..range.end])
            .split_inclusive('\n')
            .map(ToString::to_string)
            .collect();
        let mut syntax = Syntax {
            levels,
            ..Syntax::default()
        };
        if lines.len() != 2 + rows.len() {
            // Re-using Opaque still needs clean levels without duplicating work.
            self.seeds.push(Seed {
                range: line_start..range.end,
                path: self.path(),
                kind: Kind::Opaque,
                syntax,
            });
            return;
        }
        syntax.table = Some(TableSyntax {
            head_line: lines[0].clone(),
            delim_line: lines[1].clone(),
            body_lines: lines[2..].iter().map(|l| (l.clone(), false)).collect(),
            levels: syntax.levels.clone(),
            ..TableSyntax::default()
        });
        let kind = Kind::Table(Table { align, head, rows });
        self.seed(line_start..range.end, kind, syntax);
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
        for ((ev, _), row) in children(inner) {
            let is_head = match ev {
                Md::Start(Tag::TableHead) => true,
                Md::Start(Tag::TableRow) => false,
                _ => return None,
            };
            let cells = children(row)
                .map(|((ev, _), cell)| match ev {
                    Md::Start(Tag::TableCell) => inline(self.src, cell),
                    _ => None,
                })
                .collect::<Option<Vec<Rich>>>()?;
            if is_head {
                head = Some(cells);
            } else {
                rows.push(cells);
            }
        }
        Some((head?, rows))
    }

    fn blocks(&mut self, events: &[Ev<'_>]) {
        let mut i = 0;
        while i < events.len() {
            let (event, range) = &events[i];
            if let [(Md::TaskListMarker(c), _), (Md::Start(Tag::Paragraph), _), ..] = &events[i..] {
                self.task = Some((*c, range.clone()));
                i += 1;
                continue;
            }
            if is_inline(event) {
                let j = i + events[i..]
                    .iter()
                    .position(|(e, _)| !is_inline(e))
                    .unwrap_or(events.len() - i);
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
                    let leaf = heading(self.src, range, *level as u8, inner);
                    self.leaf(range.clone(), range.start, leaf);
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
                Tag::CodeBlock(kind) => {
                    let at = match kind {
                        CodeBlockKind::Indented => self.indented_code_prefix_end(range),
                        CodeBlockKind::Fenced(_) => range.start,
                    };
                    let leaf = self.code_block(range, kind, inner);
                    self.leaf(range.clone(), at, leaf);
                }
                Tag::Table(aligns) => self.table_block(range.clone(), aligns, inner),
                _ => self.opaque(range.clone()),
            }
            i = end + 1;
        }
    }

    fn list(&mut self, range: Range<usize>, ordered: bool, inner: &[Ev<'_>]) {
        // The items, and whether a paragraph is a direct child of one.
        let items: Vec<(Range<usize>, &[Ev<'_>])> = children(inner)
            .map(|(item, body)| (item.1.clone(), body))
            .collect();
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
            let empty = |walk: &mut Self, item: &Range<usize>| {
                let line = &walk.src[item.clone()];
                let end = line.find('\n').unwrap_or(line.len());
                let end = item.start + line[..end].trim_end().len();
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
