//! Markdown source to leaves (spec 5.1).
//!
//! M1 turns paragraphs, ATX and setext headings and flat bullet lists into
//! text leaves. Every other construct, and any of these that holds inline
//! syntax the model cannot hold, is one `Kind::Opaque` leaf with its source
//! slice. The decision is per leaf, never per document (D10).

use std::ops::Range;
use std::sync::Arc;

use pulldown_cmark::{CowStr, Event as Md, LinkType, Options, Parser, Tag, TagEnd};

use super::Parsed;
use crate::doc::model::{Container, Ids, Kind, Node, Role, Syntax};
use crate::doc::rich::{Delim, Marks, Rich};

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

    let mut seeds: Vec<Seed> = Vec::new();
    let mut i = 0;
    while i < events.len() {
        let (event, range) = &events[i];
        let Md::Start(tag) = event else {
            seeds.push(Seed::opaque(range.clone()));
            i += 1;
            continue;
        };
        let end = matching_end(&events, i);
        let inner = &events[i + 1..end];
        match tag {
            Tag::Paragraph => match inline(body, inner) {
                Some(rich) => seeds.push(Seed {
                    range: range.clone(),
                    path: Vec::new(),
                    kind: Kind::Text {
                        role: Role::Paragraph,
                        rich,
                    },
                    syntax: Syntax::default(),
                }),
                None => seeds.push(Seed::opaque(range.clone())),
            },
            Tag::Heading { level, .. } => match heading(body, range.clone(), *level as u8, inner) {
                Some(seed) => seeds.push(seed),
                None => seeds.push(Seed::opaque(range.clone())),
            },
            Tag::List(None) => match bullet_list(body, inner, ids) {
                Some(items) => seeds.extend(items),
                None => {
                    // The writer must see the marker of a list it cannot
                    // edit, so a new list next to it does not join it.
                    let mut seed = Seed::opaque(range.clone());
                    let marker = body[range.clone()].trim_start().chars().next();
                    if let Some(c @ ('-' | '*' | '+')) = marker {
                        seed.syntax.opener = c.to_string();
                    }
                    seeds.push(seed)
                }
            },
            _ => seeds.push(Seed::opaque(range.clone())),
        }
        i = end + 1;
    }

    // A leaf keeps at most its own line end; blank lines after it belong
    // to the gap, so rewriting the leaf cannot remove them.
    for seed in &mut seeds {
        let raw = &body[seed.range.clone()];
        let content = raw.trim_end_matches(['\n', ' ', '\t', '\r']).len();
        let newline = raw[content..].find('\n').map_or(0, |n| n + 1);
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
            Md::Start(Tag::Strikethrough) => strike += 1,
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
fn columns(s: &str) -> usize {
    s.chars().fold(0, |col, c| {
        if c == '\t' {
            col + 4 - col % 4
        } else {
            col + 1
        }
    })
}

/// A bullet list whose every item is one run of inline text. `None` when
/// any item holds more (nested list, second paragraph, task box, code…).
fn bullet_list(src: &str, inner: &[Ev<'_>], ids: &mut Ids) -> Option<Vec<Seed>> {
    let tight = !inner
        .iter()
        .any(|(e, _)| matches!(e, Md::Start(Tag::Paragraph)));
    let list = Container::List {
        key: ids.key(),
        ordered: false,
        tight,
    };
    let mut items = Vec::new();
    let mut k = 0;
    while k < inner.len() {
        let (Md::Start(Tag::Item), item_range) = &inner[k] else {
            return None;
        };
        let close = k + matching_end(&inner[k..], 0);
        let mut body = &inner[k + 1..close];
        if !tight {
            match body {
                [(Md::Start(Tag::Paragraph), _), mid @ .., (Md::End(TagEnd::Paragraph), _)]
                    if !mid
                        .iter()
                        .any(|(e, _)| matches!(e, Md::Start(Tag::Paragraph))) =>
                {
                    body = mid
                }
                [] => {}
                _ => return None,
            }
        }
        let rich = inline(src, body)?;
        let source = &src[item_range.clone()];
        let marker = source.chars().next()?;
        if !matches!(marker, '-' | '*' | '+') {
            return None;
        }
        let opener = match body.first() {
            Some((_, r)) if r.start >= item_range.start => {
                src[item_range.start..r.start].to_string()
            }
            Some(_) => return None,
            None => eol_trimmed(source).trim_end().to_string(),
        };
        if opener.contains('\n') {
            return None;
        }
        let width = columns(&opener).max(2);
        items.push(Seed {
            range: item_range.clone(),
            path: vec![list.clone(), Container::Item { key: ids.key() }],
            kind: Kind::Text {
                role: Role::Paragraph,
                rich,
            },
            syntax: Syntax {
                opener,
                indent: " ".repeat(width),
                ..Syntax::default()
            },
        });
        k = close + 1;
    }
    (!items.is_empty()).then_some(items)
}
