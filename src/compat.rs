//! Reading notes exported from other apps (Notion, Obsidian, Bear, Typora,
//! Apple Notes): pure, UI-free helpers the parser and the app share.
//!
//! - percent-decoding link and image destinations (`Page%20Name.md`)
//! - Notion's 32-hex page ids in file names (`Page 1a2b…ef01.md`)
//! - `[[wikilinks]]` / `![[embeds]]` and `==highlights==` in inline text
//! - `> [!note] Title` callouts at the top of a block quote
//! - the few HTML tags exports use (`<aside>`, `<details>`, `<summary>`,
//!   `<img>`, `<br>`)
//! - CSV (Notion databases) as a Markdown table

use crate::ast::Inline;
use std::path::{Path, PathBuf};

/// URL scheme the parser gives `[[wikilinks]]` and `![[embeds]]`; the app
/// resolves the target against the workspace.
pub const WIKI_SCHEME: &str = "wiki:";

// ---------------------------------------------------------------------------
// Percent-decoding
// ---------------------------------------------------------------------------

/// Decode `%XX` escapes. Returns `None` when there is nothing to decode or
/// the result is not UTF-8, so callers keep the string as written.
pub fn percent_decode(s: &str) -> Option<String> {
    if !s.contains('%') {
        return None;
    }
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    let mut changed = false;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            let hex = |b: u8| (b as char).to_digit(16);
            if let (Some(h), Some(l)) = (hex(bytes[i + 1]), hex(bytes[i + 2])) {
                out.push((h * 16 + l) as u8);
                i += 3;
                changed = true;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    if !changed {
        return None;
    }
    String::from_utf8(out).ok()
}

/// `s` with `%XX` escapes decoded, or `s` unchanged.
pub fn percent_decoded(s: &str) -> std::borrow::Cow<'_, str> {
    match percent_decode(s) {
        Some(d) => std::borrow::Cow::Owned(d),
        None => std::borrow::Cow::Borrowed(s),
    }
}

// ---------------------------------------------------------------------------
// Notion ids
// ---------------------------------------------------------------------------

/// `name` without a trailing Notion page id: a space and 32 hex digits
/// (`Meeting notes 1a2b3c4d5e6f7a8b9c0d1e2f3a4b5c6d`), kept intact when
/// stripping would leave nothing. Works on a file stem or a folder name.
pub fn strip_notion_id(name: &str) -> &str {
    let Some((head, tail)) = name.rsplit_once(' ') else {
        return name;
    };
    if tail.len() == 32 && tail.bytes().all(|b| b.is_ascii_hexdigit()) && !head.trim().is_empty() {
        head
    } else {
        name
    }
}

/// A file or folder name for display: the Notion id taken out of the stem,
/// the extension kept (`Page 1a2b…ef01.md` → `Page.md`).
pub fn display_file_name(name: &str) -> std::borrow::Cow<'_, str> {
    let (stem, ext) = match name.rfind('.') {
        Some(dot) if dot > 0 => (&name[..dot], &name[dot..]),
        _ => (name, ""),
    };
    let clean = strip_notion_id(stem);
    if clean.len() == stem.len() {
        std::borrow::Cow::Borrowed(name)
    } else {
        std::borrow::Cow::Owned(format!("{clean}{ext}"))
    }
}

/// A relative path for display, each part through [`display_file_name`].
pub fn display_path(path: &str) -> String {
    if !path.contains(' ') {
        return path.to_string();
    }
    path.split(['/', '\\'])
        .map(|part| display_file_name(part).into_owned())
        .collect::<Vec<_>>()
        .join(std::path::MAIN_SEPARATOR_STR)
}

// ---------------------------------------------------------------------------
// Wikilinks
// ---------------------------------------------------------------------------

/// Find the file a `[[target]]` names. `target` is the text before any
/// `#heading` or `|alias`; it may carry a folder (`dir/Note`) and may omit
/// `.md`. Looks beside `current_file` first, then through `candidates`
/// (the workspace's files) by path suffix, then by name with Notion ids
/// stripped and case ignored.
pub fn resolve_wiki_target(
    target: &str,
    current_file: Option<&Path>,
    candidates: &[PathBuf],
) -> Option<PathBuf> {
    let target = target.trim().trim_start_matches("./");
    if target.is_empty() {
        return current_file.map(Path::to_path_buf);
    }
    let has_ext = Path::new(target).extension().is_some_and(|e| {
        let e = e.to_string_lossy().to_ascii_lowercase();
        matches!(
            e.as_str(),
            "md" | "markdown" | "tex" | "json" | "yaml" | "yml" | "toml" | "csv" | "pdf"
        ) || is_image_ext(&e)
    });
    let with_md = if has_ext {
        target.to_string()
    } else {
        format!("{target}.md")
    };
    if let Some(dir) = current_file.and_then(Path::parent) {
        let p = dir.join(&with_md);
        if p.is_file() {
            return Some(p);
        }
    }
    let want_suffix = with_md.replace('\\', "/").to_lowercase();
    let want_name = Path::new(&with_md)
        .file_name()
        .map(|n| n.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    let want_clean = display_file_name(&want_name).to_lowercase();
    // A target with a folder (`B/Note`) names that path; check every
    // candidate for it before falling back to the name alone.
    if want_suffix.contains('/') {
        let suffix = format!("/{want_suffix}");
        if let Some(c) = candidates.iter().find(|c| {
            c.to_string_lossy()
                .replace('\\', "/")
                .to_lowercase()
                .ends_with(&suffix)
        }) {
            return Some(c.clone());
        }
    }
    let mut by_name = None;
    for c in candidates {
        let Some(name) = c.file_name().map(|n| n.to_string_lossy().to_lowercase()) else {
            continue;
        };
        if name == want_name {
            return Some(c.clone());
        }
        if by_name.is_none() && display_file_name(&name).to_lowercase() == want_clean {
            by_name = Some(c.clone());
        }
    }
    by_name
}

pub fn is_image_ext(ext: &str) -> bool {
    matches!(
        ext.to_ascii_lowercase().as_str(),
        "png" | "jpg" | "jpeg" | "gif" | "webp" | "svg" | "bmp" | "avif" | "tif" | "tiff"
    )
}

/// One piece of inline text after `[[wikilink]]` scanning.
#[derive(Debug, PartialEq)]
pub enum WikiPiece {
    Text(String),
    /// `[[target#frag|alias]]`: `url` is `wiki:target#frag`.
    Link {
        url: String,
        label: String,
    },
    /// `![[target]]`.
    Embed {
        url: String,
        label: String,
    },
}

/// Split `text` at `[[…]]` and `![[…]]`. `None` when there are none.
pub fn split_wikilinks(text: &str) -> Option<Vec<WikiPiece>> {
    if !text.contains("[[") {
        return None;
    }
    let mut out = Vec::new();
    let mut rest = text;
    let mut buf = String::new();
    let mut found = false;
    while let Some(open) = rest.find("[[") {
        let after = &rest[open + 2..];
        let Some(close) = after.find("]]") else { break };
        let inner = &after[..close];
        if inner.is_empty() || inner.contains('\n') || inner.contains("[[") {
            buf.push_str(&rest[..open + 2]);
            rest = after;
            continue;
        }
        let embed = rest[..open].ends_with('!');
        let before = if embed {
            &rest[..open - 1]
        } else {
            &rest[..open]
        };
        buf.push_str(before);
        if !buf.is_empty() {
            out.push(WikiPiece::Text(std::mem::take(&mut buf)));
        }
        let inner = inner.replace("\\|", "|");
        let (target, alias) = match inner.split_once('|') {
            Some((t, a)) => (t.trim().to_string(), Some(a.trim().to_string())),
            None => (inner.trim().to_string(), None),
        };
        let label = alias.unwrap_or_else(|| {
            // `Note#Heading` reads as `Note > Heading`; `#Heading` as itself.
            match target.split_once('#') {
                Some(("", frag)) => frag.trim_start_matches('^').to_string(),
                Some((page, frag)) => format!("{page} > {}", frag.trim_start_matches('^')),
                None => target.clone(),
            }
        });
        let url = format!("{WIKI_SCHEME}{target}");
        out.push(if embed {
            WikiPiece::Embed { url, label }
        } else {
            WikiPiece::Link { url, label }
        });
        found = true;
        rest = &after[close + 2..];
    }
    if !found {
        return None;
    }
    buf.push_str(rest);
    if !buf.is_empty() {
        out.push(WikiPiece::Text(buf));
    }
    Some(out)
}

// ---------------------------------------------------------------------------
// Inline enrichment: wikilinks and ==highlights==
// ---------------------------------------------------------------------------

/// Merge neighbouring `Text` runs (pulldown-cmark splits text at `[`, `]`,
/// `!`), so multi-character syntax can be matched.
fn merge_texts(v: Vec<Inline>) -> Vec<Inline> {
    let mut out: Vec<Inline> = Vec::with_capacity(v.len());
    for i in v {
        if let Inline::Text(t) = &i {
            if let Some(Inline::Text(prev)) = out.last_mut() {
                prev.push_str(t);
                continue;
            }
        }
        out.push(i);
    }
    out
}

/// Turn `[[wikilinks]]` into links and `==text==` into highlights,
/// recursively. `![[embeds]]` of images are returned separately (their
/// targets, as `wiki:` urls, with the label) so the caller can place them
/// as image blocks; other embeds stay links.
pub fn enrich_inlines(v: Vec<Inline>, embeds: &mut Vec<(String, String)>) -> Vec<Inline> {
    if !needs_enrich(&v) {
        return v;
    }
    let v = merge_texts(v);
    let mut linked = Vec::with_capacity(v.len());
    for i in v {
        match i {
            Inline::Text(t) => match split_wikilinks(&t) {
                Some(pieces) => {
                    for p in pieces {
                        match p {
                            WikiPiece::Text(s) => linked.push(Inline::Text(s)),
                            WikiPiece::Link { url, label } => linked.push(Inline::Link {
                                url,
                                children: vec![Inline::Text(label)],
                            }),
                            WikiPiece::Embed { url, label } => {
                                let ext = Path::new(&url[WIKI_SCHEME.len()..])
                                    .extension()
                                    .map(|e| e.to_string_lossy().into_owned())
                                    .unwrap_or_default();
                                if is_image_ext(&ext) {
                                    let target = url[WIKI_SCHEME.len()..].to_string();
                                    let alt = if label == target {
                                        Path::new(&target)
                                            .file_name()
                                            .map(|n| n.to_string_lossy().into_owned())
                                            .unwrap_or(label)
                                    } else {
                                        label
                                    };
                                    embeds.push((url, alt));
                                } else {
                                    linked.push(Inline::Link {
                                        url,
                                        children: vec![Inline::Text(label)],
                                    });
                                }
                            }
                        }
                    }
                }
                None => linked.push(Inline::Text(t)),
            },
            Inline::Emph(c) => linked.push(Inline::Emph(enrich_inlines(c, embeds))),
            Inline::Strong(c) => linked.push(Inline::Strong(enrich_inlines(c, embeds))),
            Inline::Strike(c) => linked.push(Inline::Strike(enrich_inlines(c, embeds))),
            Inline::Highlight(c) => linked.push(Inline::Highlight(enrich_inlines(c, embeds))),
            other => linked.push(other),
        }
    }
    highlight_pass(linked)
}

fn needs_enrich(v: &[Inline]) -> bool {
    v.iter().any(|i| match i {
        Inline::Text(t) => t.contains("[[") || t.contains("=="),
        Inline::Emph(c) | Inline::Strong(c) | Inline::Strike(c) | Inline::Highlight(c) => {
            needs_enrich(c)
        }
        _ => false,
    }) || has_split_brackets(v)
}

/// pulldown-cmark emits `[[x]]` as five text runs; `[` alone in one run
/// still needs a merge.
fn has_split_brackets(v: &[Inline]) -> bool {
    v.windows(2).any(|w| {
        matches!((&w[0], &w[1]), (Inline::Text(a), Inline::Text(b))
            if (a.ends_with('[') && b.starts_with('['))
                || (a.ends_with('=') && b.starts_with('=')))
    })
}

enum Tok {
    Inl(Inline),
    Mark,
}

/// Pair `==` markers at one nesting level. An opening marker must be
/// followed by non-space and a closing one preceded by non-space, so
/// `a == b` stays text; `===` is left alone.
fn highlight_pass(v: Vec<Inline>) -> Vec<Inline> {
    if !v
        .iter()
        .any(|i| matches!(i, Inline::Text(t) if t.contains("==")))
    {
        return v;
    }
    let mut toks: Vec<Tok> = Vec::new();
    for i in v {
        match i {
            Inline::Text(t) => {
                let mut rest = t.as_str();
                let mut piece = String::new();
                while let Some(at) = rest.find("==") {
                    let triple = rest[at + 2..].starts_with('=')
                        || rest[..at].ends_with('=')
                        || (at == 0 && piece.ends_with('='));
                    if triple {
                        // Skip the whole run of `=`.
                        let run = rest[at..].bytes().take_while(|&b| b == b'=').count();
                        piece.push_str(&rest[..at + run]);
                        rest = &rest[at + run..];
                        continue;
                    }
                    piece.push_str(&rest[..at]);
                    if !piece.is_empty() {
                        toks.push(Tok::Inl(Inline::Text(std::mem::take(&mut piece))));
                    }
                    toks.push(Tok::Mark);
                    rest = &rest[at + 2..];
                }
                piece.push_str(rest);
                if !piece.is_empty() {
                    toks.push(Tok::Inl(Inline::Text(piece)));
                }
            }
            other => toks.push(Tok::Inl(other)),
        }
    }
    // Decide which marks pair up.
    let n = toks.len();
    let starts_tight = |k: usize| match toks.get(k + 1) {
        Some(Tok::Inl(Inline::Text(t))) => t.chars().next().is_some_and(|c| !c.is_whitespace()),
        Some(Tok::Inl(_)) => true,
        _ => false,
    };
    let ends_tight = |k: usize| match k.checked_sub(1).and_then(|j| toks.get(j)) {
        Some(Tok::Inl(Inline::Text(t))) => {
            t.chars().next_back().is_some_and(|c| !c.is_whitespace())
        }
        Some(Tok::Inl(_)) => true,
        _ => false,
    };
    let mut pair = vec![None; n];
    let mut open: Option<usize> = None;
    for (k, tok) in toks.iter().enumerate() {
        if !matches!(tok, Tok::Mark) {
            continue;
        }
        match open {
            Some(o) if ends_tight(k) => {
                pair[o] = Some(k);
                open = None;
            }
            _ if starts_tight(k) => open = Some(k),
            _ => {}
        }
    }
    let mut out: Vec<Inline> = Vec::new();
    let mut k = 0;
    let mut toks: Vec<Option<Tok>> = toks.into_iter().map(Some).collect();
    while k < n {
        match toks[k].take() {
            Some(Tok::Mark) => {
                if let Some(end) = pair[k] {
                    let inner: Vec<Inline> = (k + 1..end)
                        .filter_map(|j| match toks[j].take() {
                            Some(Tok::Inl(i)) => Some(i),
                            Some(Tok::Mark) => Some(Inline::Text("==".into())),
                            None => None,
                        })
                        .collect();
                    out.push(Inline::Highlight(merge_texts(inner)));
                    k = end + 1;
                    continue;
                }
                out.push(Inline::Text("==".into()));
            }
            Some(Tok::Inl(i)) => out.push(i),
            None => {}
        }
        k += 1;
    }
    merge_texts(out)
}

/// Drop an Obsidian block id (` ^blk1`) from the end of a paragraph; links
/// reach it as `#^blk1`, and Obsidian does not show it.
pub fn strip_block_id(mut v: Vec<Inline>) -> Vec<Inline> {
    if let Some(Inline::Text(t)) = v.last_mut() {
        let trimmed = t.trim_end();
        if let Some(at) = trimmed.rfind('^') {
            let id = &trimmed[at + 1..];
            let before = &trimmed[..at];
            if !id.is_empty()
                && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
                && (before.is_empty() || before.ends_with([' ', '\t', '\n']))
            {
                let keep = before.trim_end().len();
                t.truncate(keep);
                if t.is_empty() {
                    v.pop();
                }
            }
        }
    }
    v
}

// ---------------------------------------------------------------------------
// Callouts in block quotes
// ---------------------------------------------------------------------------

/// The marker at the start of a callout's first line: `[!kind]`, an
/// optional `+`/`-` fold sign, then the title text.
#[derive(Debug, PartialEq)]
pub struct CalloutHead {
    pub kind: String,
    pub fold: Option<bool>,
    /// Bytes of the marker, the fold sign and the space after them.
    pub len: usize,
}

pub fn callout_head(line: &str) -> Option<CalloutHead> {
    let rest = line.strip_prefix("[!")?;
    let close = rest.find(']')?;
    let kind = &rest[..close];
    if kind.is_empty()
        || !kind
            .chars()
            .all(|c| c.is_alphanumeric() || c == '-' || c == '_')
    {
        return None;
    }
    let mut len = 2 + close + 1;
    let after = &line[len..];
    let fold = match after.chars().next() {
        Some('-') => Some(true),
        Some('+') => Some(false),
        _ => None,
    };
    if fold.is_some() {
        len += 1;
    }
    let spaces = line[len..].len() - line[len..].trim_start_matches([' ', '\t']).len();
    len += spaces;
    Some(CalloutHead {
        kind: kind.to_lowercase(),
        fold,
        len,
    })
}

/// Split a callout's first paragraph: drop the `[!kind]` marker, return the
/// title (the rest of the first line) and the body (the following lines).
pub fn split_callout_paragraph(
    inlines: Vec<Inline>,
) -> Option<(CalloutHead, Vec<Inline>, Vec<Inline>)> {
    let inlines = merge_texts(inlines);
    let Some(Inline::Text(first)) = inlines.first() else {
        return None;
    };
    let head = callout_head(first)?;
    let mut iter = inlines.into_iter();
    let Some(Inline::Text(first)) = iter.next() else {
        unreachable!()
    };
    let first = first[head.len..].to_string();
    let mut title = Vec::new();
    let mut body = Vec::new();
    let mut in_body = false;
    let mut push = |i: Inline, in_body: &mut bool| {
        if *in_body {
            body.push(i);
            return;
        }
        match i {
            Inline::Text(t) => match t.split_once('\n') {
                Some((a, b)) => {
                    if !a.is_empty() {
                        title.push(Inline::Text(a.to_string()));
                    }
                    *in_body = true;
                    if !b.is_empty() {
                        body.push(Inline::Text(b.to_string()));
                    }
                }
                None => title.push(Inline::Text(t)),
            },
            other => title.push(other),
        }
    };
    if !first.is_empty() {
        push(Inline::Text(first), &mut in_body);
    }
    for i in iter {
        push(i, &mut in_body);
    }
    Some((head, title, body))
}

/// A readable title for a callout kind with no title of its own.
pub fn callout_default_title(kind: &str) -> String {
    let mut c = kind.chars();
    match c.next() {
        Some(f) => f.to_uppercase().collect::<String>() + c.as_str(),
        None => String::new(),
    }
}

// ---------------------------------------------------------------------------
// HTML in exports
// ---------------------------------------------------------------------------

/// One piece of an HTML block, in order.
#[derive(Debug, PartialEq)]
pub enum HtmlPiece {
    /// Markdown text between tags.
    Text(String),
    OpenAside,
    CloseAside,
    /// `<details>`; `true` when it has the `open` attribute.
    OpenDetails(bool),
    CloseDetails,
    /// `<summary>…</summary>` text.
    Summary(String),
    Image {
        src: String,
        alt: String,
    },
    /// `<br>`, `<p>`, `</p>`, `<div>`: a paragraph or line break.
    Break,
}

/// Tokenize an HTML block into the pieces rmdv understands. Every other
/// tag is dropped and its text kept; comments are dropped.
pub fn html_pieces(html: &str) -> Vec<HtmlPiece> {
    let mut out = Vec::new();
    let mut text = String::new();
    let mut rest = html;
    let flush = |text: &mut String, out: &mut Vec<HtmlPiece>| {
        if !text.trim().is_empty() {
            out.push(HtmlPiece::Text(std::mem::take(text)));
        } else {
            text.clear();
        }
    };
    while let Some(lt) = rest.find('<') {
        text.push_str(&rest[..lt]);
        let tail = &rest[lt..];
        if let Some(body) = tail.strip_prefix("<!--") {
            rest = match body.find("-->") {
                Some(e) => &body[e + 3..],
                None => "",
            };
            continue;
        }
        let Some(gt) = tail.find('>') else {
            text.push_str(tail);
            rest = "";
            break;
        };
        let tag = &tail[1..gt];
        rest = &tail[gt + 1..];
        let closing = tag.starts_with('/');
        let name: String = tag
            .trim_start_matches('/')
            .chars()
            .take_while(|c| c.is_ascii_alphanumeric())
            .collect::<String>()
            .to_ascii_lowercase();
        if name.is_empty() {
            // `a < b>` and the like: not a tag.
            text.push_str(&tail[..gt + 1]);
            continue;
        }
        match (name.as_str(), closing) {
            ("aside", false) => {
                flush(&mut text, &mut out);
                out.push(HtmlPiece::OpenAside);
            }
            ("aside", true) => {
                flush(&mut text, &mut out);
                out.push(HtmlPiece::CloseAside);
            }
            ("details", false) => {
                flush(&mut text, &mut out);
                let open = tag
                    .split_whitespace()
                    .skip(1)
                    .any(|a| a.trim_end_matches('/').eq_ignore_ascii_case("open"));
                out.push(HtmlPiece::OpenDetails(open));
            }
            ("details", true) => {
                flush(&mut text, &mut out);
                out.push(HtmlPiece::CloseDetails);
            }
            ("summary", false) => {
                flush(&mut text, &mut out);
                let end = rest.to_ascii_lowercase().find("</summary");
                let (inner, after) = match end {
                    Some(e) => {
                        let close = rest[e..].find('>').map(|g| e + g + 1).unwrap_or(rest.len());
                        (&rest[..e], &rest[close..])
                    }
                    None => (rest, ""),
                };
                out.push(HtmlPiece::Summary(strip_tags(inner).trim().to_string()));
                rest = after;
            }
            ("img", false) => {
                flush(&mut text, &mut out);
                if let Some(src) = attr(tag, "src") {
                    out.push(HtmlPiece::Image {
                        src,
                        alt: attr(tag, "alt").unwrap_or_default(),
                    });
                }
            }
            ("br", _) | ("p", _) | ("div", _) | ("hr", _) => {
                flush(&mut text, &mut out);
                out.push(HtmlPiece::Break);
            }
            _ => {}
        }
    }
    text.push_str(rest);
    flush(&mut text, &mut out);
    out
}

/// Text of `html` with every tag removed.
pub fn strip_tags(html: &str) -> String {
    let mut out = String::new();
    let mut rest = html;
    while let Some(lt) = rest.find('<') {
        out.push_str(&rest[..lt]);
        match rest[lt..].find('>') {
            Some(gt) => rest = &rest[lt + gt + 1..],
            None => {
                out.push_str(&rest[lt..]);
                rest = "";
            }
        }
    }
    out.push_str(rest);
    out
}

/// The value of attribute `name` in a tag's inside (`img src="a.png"`).
fn attr(tag: &str, name: &str) -> Option<String> {
    let lower = tag.to_ascii_lowercase();
    let mut from = 0;
    while let Some(at) = lower[from..].find(name) {
        let at = from + at;
        from = at + name.len();
        let before_ok = at == 0 || lower.as_bytes()[at - 1].is_ascii_whitespace();
        let rest = tag[at + name.len()..].trim_start();
        if !before_ok || !rest.starts_with('=') {
            continue;
        }
        let v = rest[1..].trim_start();
        return Some(match v.chars().next() {
            Some(q @ ('"' | '\'')) => v[1..].split(q).next().unwrap_or("").to_string(),
            _ => v
                .split(|c: char| c.is_whitespace() || c == '>' || c == '/')
                .next()
                .unwrap_or("")
                .to_string(),
        });
    }
    None
}

/// The text an inline HTML tag stands for: a line break for `<br>`.
pub fn inline_html_text(html: &str) -> Option<&'static str> {
    let t = html.trim().to_ascii_lowercase();
    (t.starts_with("<br")).then_some("\n")
}

// ---------------------------------------------------------------------------
// CSV
// ---------------------------------------------------------------------------

/// Parse CSV (RFC 4180: quoted fields, `""` escapes, newlines inside
/// quotes). A UTF-8 BOM is skipped.
pub fn parse_csv(src: &str) -> Vec<Vec<String>> {
    let src = src.trim_start_matches('\u{feff}');
    let mut rows = Vec::new();
    let mut row = Vec::new();
    let mut field = String::new();
    let mut quoted = false;
    let mut chars = src.chars().peekable();
    let mut any = false;
    while let Some(c) = chars.next() {
        any = true;
        if quoted {
            if c == '"' {
                if chars.peek() == Some(&'"') {
                    field.push('"');
                    chars.next();
                } else {
                    quoted = false;
                }
            } else {
                field.push(c);
            }
            continue;
        }
        match c {
            '"' if field.is_empty() => quoted = true,
            ',' => row.push(std::mem::take(&mut field)),
            '\r' => {}
            '\n' => {
                row.push(std::mem::take(&mut field));
                rows.push(std::mem::take(&mut row));
                any = false;
            }
            _ => field.push(c),
        }
    }
    if any {
        row.push(field);
        rows.push(row);
    }
    rows
}

/// Escape a CSV cell for a Markdown table cell.
fn md_cell(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '|' => out.push_str("\\|"),
            '\n' => out.push_str("<br>"),
            '\\' | '*' | '_' | '`' | '[' | ']' | '<' | '>' | '#' | '$' | '=' => {
                out.push('\\');
                out.push(c)
            }
            _ => out.push(c),
        }
    }
    out.trim().to_string()
}

/// A CSV file as a Markdown document: a title and one table. When
/// `row_pages` finds a page for a first-column value (a Notion database's
/// row pages), that cell links to it.
pub fn csv_to_markdown(
    title: &str,
    src: &str,
    row_page: &dyn Fn(&str) -> Option<String>,
) -> String {
    let rows = parse_csv(src);
    let mut out = format!("# {}\n\n", md_cell(title));
    let Some(header) = rows.first() else {
        out.push_str("*Empty CSV file.*\n");
        return out;
    };
    let cols = rows.iter().map(Vec::len).max().unwrap_or(0).max(1);
    let cell = |r: &Vec<String>, i: usize| r.get(i).map(|s| md_cell(s)).unwrap_or_default();
    out.push('|');
    for i in 0..cols {
        let h = cell(header, i);
        out.push_str(&format!(" {} |", if h.is_empty() { " ".into() } else { h }));
    }
    out.push_str("\n|");
    for _ in 0..cols {
        out.push_str(" --- |");
    }
    out.push('\n');
    for r in rows.iter().skip(1) {
        if r.iter().all(|c| c.trim().is_empty()) {
            continue;
        }
        out.push('|');
        for i in 0..cols {
            let mut c = cell(r, i);
            if i == 0 {
                if let Some(link) = r.first().and_then(|v| row_page(v.trim())) {
                    c = format!("[{c}](<{link}>)");
                }
            }
            out.push_str(&format!(" {c} |"));
        }
        out.push('\n');
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn percent_decoding_handles_notion_paths_and_leaves_plain_ones() {
        assert_eq!(
            percent_decode("Page%20Name%201a2b/Untitled%20(1).png").as_deref(),
            Some("Page Name 1a2b/Untitled (1).png")
        );
        assert_eq!(
            percent_decode("%E4%B8%AD%E6%96%87.md").as_deref(),
            Some("中文.md")
        );
        assert_eq!(percent_decode("plain.md"), None);
        assert_eq!(percent_decode("100%.md"), None);
        assert_eq!(percent_decode("a%zz"), None);
        assert_eq!(percent_decode("%FF"), None, "not UTF-8");
    }

    #[test]
    fn notion_ids_come_off_names_for_display() {
        let id = "1a2b3c4d5e6f7a8b9c0d1e2f3a4b5c6d";
        assert_eq!(
            strip_notion_id(&format!("Meeting notes {id}")),
            "Meeting notes"
        );
        assert_eq!(display_file_name(&format!("Plan {id}.md")), "Plan.md");
        assert_eq!(display_file_name(&format!("Plan {id}")), "Plan");
        assert_eq!(display_file_name("Plan.md"), "Plan.md");
        assert_eq!(strip_notion_id(id), id, "nothing would be left");
        assert_eq!(strip_notion_id("v 1234"), "v 1234");
        assert_eq!(
            display_file_name(&format!("Tasks {id}_all.csv")),
            format!("Tasks {id}_all.csv")
        );
    }

    #[test]
    fn wikilinks_split_with_alias_heading_and_embed() {
        let p = split_wikilinks("see [[Note#Part|here]] and ![[pic.png]] or [[Other]].").unwrap();
        assert_eq!(
            p,
            vec![
                WikiPiece::Text("see ".into()),
                WikiPiece::Link {
                    url: "wiki:Note#Part".into(),
                    label: "here".into()
                },
                WikiPiece::Text(" and ".into()),
                WikiPiece::Embed {
                    url: "wiki:pic.png".into(),
                    label: "pic.png".into()
                },
                WikiPiece::Text(" or ".into()),
                WikiPiece::Link {
                    url: "wiki:Other".into(),
                    label: "Other".into()
                },
                WikiPiece::Text(".".into()),
            ]
        );
        assert_eq!(split_wikilinks("no links [here]"), None);
        assert_eq!(split_wikilinks("[[]] [[open"), None);
    }

    #[test]
    fn highlights_pair_and_leave_comparisons() {
        let mut e = Vec::new();
        let v = enrich_inlines(vec![Inline::Text("a ==b== c".into())], &mut e);
        assert_eq!(
            v,
            vec![
                Inline::Text("a ".into()),
                Inline::Highlight(vec![Inline::Text("b".into())]),
                Inline::Text(" c".into()),
            ]
        );
        let v = enrich_inlines(vec![Inline::Text("x == y and z == w".into())], &mut e);
        assert_eq!(v, vec![Inline::Text("x == y and z == w".into())]);
        let v = enrich_inlines(vec![Inline::Text("a === b".into())], &mut e);
        assert_eq!(v, vec![Inline::Text("a === b".into())]);
        // Across inline formatting.
        let v = enrich_inlines(
            vec![
                Inline::Text("==".into()),
                Inline::Strong(vec![Inline::Text("bold".into())]),
                Inline::Text("==".into()),
            ],
            &mut e,
        );
        assert_eq!(
            v,
            vec![Inline::Highlight(vec![Inline::Strong(vec![Inline::Text(
                "bold".into()
            )])])]
        );
        assert!(e.is_empty());
    }

    #[test]
    fn image_embeds_are_returned_and_note_embeds_stay_links() {
        let mut e = Vec::new();
        let v = enrich_inlines(
            vec![Inline::Text("![[a b.png|200]] ![[Note]]".into())],
            &mut e,
        );
        assert_eq!(e, vec![("wiki:a b.png".to_string(), "200".to_string())]);
        assert_eq!(
            v,
            vec![
                Inline::Text(" ".into()),
                Inline::Link {
                    url: "wiki:Note".into(),
                    children: vec![Inline::Text("Note".into())]
                }
            ]
        );
    }

    #[test]
    fn block_ids_come_off_paragraph_ends_only() {
        let t = |s: &str| vec![Inline::Text(s.into())];
        assert_eq!(strip_block_id(t("Target ^blk1")), t("Target"));
        assert_eq!(strip_block_id(t("Line\n^a-1")), t("Line"));
        assert_eq!(strip_block_id(t("x^2")), t("x^2"));
        assert_eq!(strip_block_id(t("2^10 ^")), t("2^10 ^"));
        assert_eq!(strip_block_id(t("a ^b c")), t("a ^b c"));
    }

    #[test]
    fn callout_heads_parse_kind_fold_and_title() {
        assert_eq!(
            callout_head("[!NOTE]"),
            Some(CalloutHead {
                kind: "note".into(),
                fold: None,
                len: 7
            })
        );
        let h = callout_head("[!tip]- Fold me").unwrap();
        assert_eq!((h.kind.as_str(), h.fold, h.len), ("tip", Some(true), 8));
        assert_eq!(callout_head("[link]"), None);
        assert_eq!(callout_head("[!]"), None);
        assert_eq!(callout_head("[!a b]"), None);
    }

    #[test]
    fn html_pieces_cover_notion_callouts_and_toggles() {
        assert_eq!(
            html_pieces("<aside>\n💡 Tip text\n"),
            vec![
                HtmlPiece::OpenAside,
                HtmlPiece::Text("\n💡 Tip text\n".into())
            ]
        );
        assert_eq!(
            html_pieces("<details>\n<summary>Title <b>x</b></summary>\nBody\n"),
            vec![
                HtmlPiece::OpenDetails(false),
                HtmlPiece::Summary("Title x".into()),
                HtmlPiece::Text("\nBody\n".into())
            ]
        );
        assert_eq!(
            html_pieces("<!-- c --><img width=200 src=\"a b.png\" alt='A'/>"),
            vec![HtmlPiece::Image {
                src: "a b.png".into(),
                alt: "A".into()
            }]
        );
        assert_eq!(
            html_pieces("<span style=\"color:red\">red</span>"),
            vec![HtmlPiece::Text("red".into())]
        );
        assert_eq!(
            html_pieces("<details open>"),
            vec![HtmlPiece::OpenDetails(true)]
        );
    }

    #[test]
    fn csv_parses_quotes_and_becomes_a_table() {
        let rows = parse_csv("\u{feff}Name,Tags\n\"A, b\",\"x \"\"q\"\"\"\r\nC,\"multi\nline\"\n");
        assert_eq!(
            rows,
            vec![
                vec!["Name".to_string(), "Tags".into()],
                vec!["A, b".into(), "x \"q\"".into()],
                vec!["C".into(), "multi\nline".into()],
            ]
        );
        let md = csv_to_markdown("Tasks", "Name,Status\nWrite|it,Done\n", &|v| {
            (v == "Write|it").then(|| "Tasks/Write it.md".to_string())
        });
        assert_eq!(
            md,
            "# Tasks\n\n| Name | Status |\n| --- | --- |\n| [Write\\|it](<Tasks/Write it.md>) | Done |\n"
        );
    }

    #[test]
    fn wiki_targets_resolve_by_suffix_name_and_notion_id() {
        let id = "1a2b3c4d5e6f7a8b9c0d1e2f3a4b5c6d";
        let files = vec![
            PathBuf::from("/w/a/Note.md"),
            PathBuf::from(format!("/w/b/Plan {id}.md")),
            PathBuf::from("/w/c/d/Deep.md"),
        ];
        assert_eq!(
            resolve_wiki_target("note", None, &files),
            Some(PathBuf::from("/w/a/Note.md"))
        );
        assert_eq!(
            resolve_wiki_target("Plan", None, &files),
            Some(PathBuf::from(format!("/w/b/Plan {id}.md")))
        );
        assert_eq!(
            resolve_wiki_target("d/Deep", None, &files),
            Some(PathBuf::from("/w/c/d/Deep.md"))
        );
        assert_eq!(resolve_wiki_target("Missing", None, &files), None);
        let same_name = vec![PathBuf::from("/v/A/Note.md"), PathBuf::from("/v/B/Note.md")];
        assert_eq!(
            resolve_wiki_target("B/Note", None, &same_name),
            Some(PathBuf::from("/v/B/Note.md"))
        );
    }
}
