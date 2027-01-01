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

use crate::ast::{Align, Inline, InlineTag};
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
// Source rewrites that keep every byte offset
// ---------------------------------------------------------------------------

/// Stands in for a source byte that must not show: the parser drops it from
/// all text. One byte wide, so offsets into the source stay valid.
pub const FILLER: char = '\u{3}';

/// Hide `%%comments%%` and write `\(…\)` and `\[…\]` math with dollar signs,
/// each in the bytes it had. Code and `$$` blocks are left alone.
pub fn mask_source(src: &str) -> std::borrow::Cow<'_, str> {
    if !(src.contains("%%") || src.contains(r"\(") || src.contains(r"\[")) {
        return src.into();
    }
    let mut out = src.as_bytes().to_vec();
    let mut changed = false;
    let mut from = 0;
    for code in protected_ranges(src)
        .into_iter()
        .chain(std::iter::once(src.len()..src.len()))
    {
        let part = from..code.start.max(from);
        from = code.end;
        changed |= mask_comments(src, part.clone(), &mut out);
        changed |= mask_tex(src, part, &mut out);
    }
    if !changed {
        return src.into();
    }
    // Only whole characters are ever overwritten, with ASCII.
    String::from_utf8(out).map_or(src.into(), Into::into)
}

/// Fenced and indented code, inline code and `$$…$$`, in order.
fn protected_ranges(src: &str) -> Vec<std::ops::Range<usize>> {
    let mut out: Vec<std::ops::Range<usize>> = Vec::new();
    let mut fence: Option<(usize, char, usize)> = None;
    let mut span: Option<(usize, usize)> = None;
    let mut math: Option<usize> = None;
    let mut indented = IndentedCode::default();
    let mut after_heading = false;
    let mut at = 0;
    for line in src.split_inclusive('\n') {
        let start = at;
        at += line.len();
        if fence.is_none() && indented.holds(line) {
            out.push(start..at);
            continue;
        }
        let body = line.trim_start_matches([' ', '\t', '>']);
        let mark = body.chars().next().unwrap_or(' ');
        let run = body.chars().take_while(|c| *c == mark).count();
        if let Some((open, c, len)) = fence {
            if mark == c && run >= len && body[run..].trim().is_empty() {
                out.push(open..at);
                fence = None;
            }
            continue;
        }
        // A fence may open inside a list item (`- ```sh`).
        let inner = body
            .strip_prefix("- ")
            .or_else(|| body.strip_prefix("* "))
            .unwrap_or(body);
        let mark = inner.chars().next().unwrap_or(' ');
        let run = inner.chars().take_while(|c| *c == mark).count();
        if math.is_none()
            && matches!(mark, '`' | '~')
            && run >= 3
            && !(mark == '`' && inner[run..].contains('`'))
        {
            fence = Some((start, mark, run));
            span = None;
            continue;
        }
        // Inline code does not cross a blank line (`>` is one in a quote),
        // and a heading or a list item is a block of its own.
        let hashes = body.len() - body.trim_start_matches('#').len();
        let heading = (1..=6).contains(&hashes) && body[hashes..].starts_with(' ');
        let bullet = ["- ", "* ", "+ "].iter().any(|m| body.starts_with(m));
        if body.trim().is_empty() || heading || bullet || after_heading {
            span = None;
            math = None;
        }
        after_heading = heading;
        let bytes = line.as_bytes();
        let mut i = 0;
        while i < bytes.len() {
            let b = bytes[i];
            let run = |most: usize| {
                let same = bytes[i..].iter().take(most);
                same.take_while(|x| **x == b).count()
            };
            match b {
                b'`' => {
                    let run = run(usize::MAX);
                    match span {
                        Some((open, len)) if len == run => {
                            out.push(open..start + i + run);
                            span = None;
                        }
                        None if math.is_none() => span = Some((start + i, run)),
                        _ => {}
                    }
                    i += run;
                }
                b'\\' if span.is_none() => i += 2,
                b'$' if span.is_none() && run(3) == 2 => {
                    match math.take() {
                        Some(open) => out.push(open..start + i + 2),
                        None => math = Some(start + i),
                    }
                    i += 2;
                }
                _ => i += 1,
            }
        }
    }
    if let Some((open, ..)) = fence {
        out.push(open..src.len());
    }
    out
}

/// Tells the lines of code blocks indented by four columns, read in order.
#[derive(Default)]
struct IndentedCode {
    /// The line before is text that an indented line would continue.
    in_text: bool,
    /// The column where the text of the open list item starts.
    item: usize,
}

impl IndentedCode {
    fn holds(&mut self, line: &str) -> bool {
        let mut rest = line;
        let mut indent = 0;
        loop {
            match rest.bytes().next() {
                Some(b' ') => indent += 1,
                Some(b'\t') => indent += 4 - indent % 4,
                // A quote's own marker and the space after it.
                Some(b'>') if indent < 4 => {
                    rest = rest[1..].strip_prefix(' ').unwrap_or(&rest[1..]);
                    indent = 0;
                    continue;
                }
                _ => break,
            }
            rest = &rest[1..];
        }
        if rest.trim().is_empty() {
            self.in_text = false;
            return false;
        }
        if !self.in_text && indent >= self.item + 4 {
            return true;
        }
        let digits = rest.bytes().take_while(u8::is_ascii_digit).count();
        let marker = match rest.as_bytes().get(digits) {
            Some(b'-' | b'*' | b'+') if digits == 0 => 1,
            Some(b'.' | b')') if digits > 0 => digits + 1,
            _ => 0,
        };
        if marker > 0 && rest[marker..].starts_with([' ', '\t', '\r', '\n']) {
            self.item = indent + marker + 1;
        } else if !self.in_text {
            self.item = self.item.min(indent);
        }
        self.in_text = true;
        false
    }
}

fn mask_comments(src: &str, part: std::ops::Range<usize>, out: &mut [u8]) -> bool {
    let mut changed = false;
    let mut from = part.start;
    while let Some(open) = src[from..part.end].find("%%").map(|o| from + o) {
        let Some(close) = src[open + 2..part.end].find("%%").map(|c| open + 2 + c) else {
            break;
        };
        let end = close + 2;
        // `%%{init: …}%%` is a Mermaid directive someone writes about.
        if src[open + 2..].starts_with('{') {
            from = end;
            continue;
        }
        // A comment on lines of its own goes with them; one inside a line
        // leaves no width behind.
        let before = src[..open].rsplit('\n').next().unwrap_or("").trim();
        let after = src[end..].split('\n').next().unwrap_or("").trim();
        let blank = if before.is_empty() && after.is_empty() {
            b' '
        } else {
            FILLER as u8
        };
        for b in &mut out[open..end] {
            if *b != b'\n' && *b != b'\r' {
                *b = blank;
            }
        }
        changed = true;
        from = end;
    }
    changed
}

/// Bytes between `\\(` or `\\[` and its end that are still looked at.
const LONGEST_FORMULA: usize = 8192;

fn mask_tex(src: &str, part: std::ops::Range<usize>, out: &mut [u8]) -> bool {
    let text = &src[part.clone()];
    let mut changed = false;
    let mut from = 0;
    while let Some(open) = text[from..].find('\\').map(|o| from + o) {
        let close = match text[open + 1..].chars().next() {
            Some('(') => r"\)",
            Some('[') => r"\]",
            // `\\[4pt]` and other escapes.
            other => {
                from = open + 1 + other.map_or(0, char::len_utf8);
                continue;
            }
        };
        from = open + 2;
        // A formula ends in its own paragraph; look no further than it could.
        let mut limit = text.len().min(from + LONGEST_FORMULA);
        while !text.is_char_boundary(limit) {
            limit -= 1;
        }
        let Some(len) = text[from..limit].find(close) else {
            continue;
        };
        let body = &text[from..from + len];
        let end = from + len;
        if body.contains("\n\n") || body.contains("\n\r\n") || body.trim().is_empty() {
            continue;
        }
        let at = part.start;
        if close == r"\)" {
            if body.contains('$') || !reads_as_math(body) {
                continue;
            }
            // `\( x \)` as `$x$`: the dollars sit against the formula.
            let lead = body.len() - body.trim_start().len();
            let tail = body.len() - body.trim_end().len();
            out[at + open..at + from + lead].fill(FILLER as u8);
            out[at + from + lead - 1] = b'$';
            out[at + end - tail..at + end + 2].fill(FILLER as u8);
            out[at + end - tail] = b'$';
        } else {
            let line_before = src[..at + open].rsplit('\n').next().unwrap_or("");
            let line_after = src[at + end + 2..].split('\n').next().unwrap_or("");
            let alone = line_before
                .chars()
                .all(|c| c.is_whitespace() || c.is_ascii_digit() || ">-*+.".contains(c))
                && line_after
                    .chars()
                    .all(|c| c.is_whitespace() || ".,;".contains(c));
            if !alone || !has_tex(body) {
                continue;
            }
            out[at + open..at + from].fill(b'$');
            out[at + end..at + end + 2].fill(b'$');
        }
        changed = true;
        from = end + 2;
    }
    changed
}

/// A command, a script or an equation: what brackets escaped by a
/// converter (`\[1\]`, `\[draft\]`) do not hold.
fn has_tex(body: &str) -> bool {
    body.contains(['^', '_', '='])
        || body
            .match_indices('\\')
            .any(|(i, _)| body[i + 1..].starts_with(|c: char| c.is_ascii_alphabetic()))
}

/// Like [`has_tex`], or a short expression such as `x` or `f(x)`.
pub(crate) fn reads_as_math(body: &str) -> bool {
    let b = body.trim();
    has_tex(b)
        || b.is_ascii()
            && !b.contains(char::is_whitespace)
            && (b.len() <= 2 || !b.chars().all(|c| c.is_ascii_alphabetic()))
        || b.contains([' '])
            && b.is_ascii()
            && b.contains(['+', '<', '>', '/', '-'])
            && b.split_whitespace().all(|w| w.len() <= 3)
}

/// The bare web addresses in `src`, as GitHub links them: from `https://`,
/// `http://` or `www.` to the next space, less trailing punctuation. An
/// address also ends at the reader's own `markers` (`preprocess_cjk_emphasis`).
pub fn bare_urls(src: &str, markers: Option<[char; 2]>) -> Vec<std::ops::Range<usize>> {
    if !(src.contains("://") || src.contains("www.")) {
        return Vec::new();
    }
    let mut out = Vec::new();
    let mut from = 0;
    let mut web = src.match_indices("http").map(|(i, _)| i).peekable();
    let mut www = src.match_indices("www.").map(|(i, _)| i).peekable();
    loop {
        while web.next_if(|i| *i < from).is_some() {}
        while www.next_if(|i| *i < from).is_some() {}
        let Some(start) = web.peek().into_iter().chain(www.peek()).min().copied() else {
            break;
        };
        from = start + 4;
        let rest = &src[start..];
        let scheme = ["https://", "http://", "www."]
            .into_iter()
            .find(|s| rest.starts_with(s));
        let Some(scheme) = scheme else { continue };
        let before = src[..start].chars().next_back();
        if before.is_some_and(|c| c.is_ascii_alphanumeric() || matches!(c, '/' | '.' | '-' | '@')) {
            continue;
        }
        let end = rest
            .find(|c: char| {
                c.is_whitespace()
                    || c.is_control()
                    || matches!(c, '<' | '>' | '"' | '`' | '|' | ']' | '\\')
                    || markers.is_some_and(|m| m.contains(&c))
                    || matches!(c, '\u{3001}'..='\u{303F}' | '\u{FF01}'..='\u{FF60}' | '\u{2018}'..='\u{201F}')
            })
            .unwrap_or(rest.len());
        let mut url = &rest[..end];
        while let Some(last) = url.chars().next_back() {
            let closes = |open, close| {
                last == close && url.matches(close).count() > url.matches(open).count()
            };
            if matches!(
                last,
                '?' | '!' | '.' | ',' | ':' | ';' | '*' | '_' | '~' | '\''
            ) || closes('(', ')')
            {
                url = &url[..url.len() - last.len_utf8()];
            } else {
                break;
            }
        }
        let host = url.get(scheme.len()..).unwrap_or("");
        if !host.starts_with(|c: char| c.is_alphanumeric() || c == '[')
            || (scheme == "www." && !host.contains('.'))
        {
            continue;
        }
        out.push(start..start + url.len());
        from = start + url.len();
    }
    out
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
            "md" | "markdown"
                | "mdx"
                | "tex"
                | "json"
                | "yaml"
                | "yml"
                | "toml"
                | "csv"
                | "pdf"
                | "html"
                | "htm"
                | "txt"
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

/// Turn `[[wikilinks]]`, `[text](a path.md)`, `:shortcodes:` and `**bold **`
/// into what they mean, and `==text==` into highlights, recursively.
/// `![[embeds]]` of images become [`Inline::Image`]s, which the caller places
/// as blocks; other embeds stay links.
pub fn enrich_inlines(v: Vec<Inline>) -> Vec<Inline> {
    if !needs_enrich(&v) {
        return v;
    }
    let v = merge_texts(v);
    let mut linked = Vec::with_capacity(v.len());
    for i in v {
        match i {
            Inline::Text(t) => match split_wikilinks(&t).or_else(|| split_spaced_links(&t)) {
                Some(pieces) => {
                    for p in pieces {
                        match p {
                            WikiPiece::Text(s) => linked.push(Inline::Text(s)),
                            WikiPiece::Embed { url, label } if is_image_url(&url) => {
                                linked.push(embedded_image(url, label))
                            }
                            WikiPiece::Link { url, label } | WikiPiece::Embed { url, label } => {
                                linked.push(Inline::Link {
                                    url,
                                    children: vec![Inline::Text(label)],
                                })
                            }
                        }
                    }
                }
                None => linked.push(Inline::Text(t)),
            },
            Inline::Emph(c) => linked.push(Inline::Emph(enrich_inlines(c))),
            Inline::Strong(c) => linked.push(Inline::Strong(enrich_inlines(c))),
            Inline::Strike(c) => linked.push(Inline::Strike(enrich_inlines(c))),
            Inline::Highlight(c) => linked.push(Inline::Highlight(enrich_inlines(c))),
            Inline::Tag { tag, children } => linked.push(Inline::Tag {
                tag,
                children: enrich_inlines(children),
            }),
            other => linked.push(other),
        }
    }
    let linked = highlight_pass(subscripts(loose_bold(linked)));
    linked
        .into_iter()
        .map(|i| match i {
            Inline::Text(t) => Inline::Text(emoji_shortcodes(t)),
            other => other,
        })
        .collect()
}

/// The notes of a paragraph that is nothing but `![[Note]]`, or several of
/// them: the link to each.
pub fn embedded_notes(v: &[Inline]) -> Option<Vec<Inline>> {
    let mut text = String::new();
    for i in v {
        match i {
            Inline::Text(t) => text.push_str(t),
            _ => return None,
        }
    }
    if !text.trim_start().starts_with("![[") {
        return None;
    }
    let mut out = Vec::new();
    for piece in split_wikilinks(&text)? {
        match piece {
            WikiPiece::Embed { url, label } if !is_image_url(&url) => out.push(Inline::Link {
                url,
                children: vec![Inline::Text(label)],
            }),
            WikiPiece::Text(t) if t.trim().is_empty() => {}
            _ => return None,
        }
    }
    (!out.is_empty()).then_some(out)
}

fn needs_enrich(v: &[Inline]) -> bool {
    // Markers may be split between texts: single characters say enough.
    let pairs = |c| {
        v.iter()
            .filter_map(|i| match i {
                Inline::Text(t) => Some(t.matches(c).take(2).count()),
                _ => None,
            })
            .sum::<usize>()
            > 1
    };
    pairs(':')
        || pairs('~')
        || v.iter().any(|i| match i {
            Inline::Text(t) => ["[[", "==", "](", "**"].iter().any(|s| t.contains(s)),
            Inline::Emph(c)
            | Inline::Strong(c)
            | Inline::Strike(c)
            | Inline::Highlight(c)
            | Inline::Tag { children: c, .. } => needs_enrich(c),
            _ => false,
        })
        || has_split_brackets(v)
}

pub fn is_image_url(url: &str) -> bool {
    let path = url.strip_prefix(WIKI_SCHEME).unwrap_or(url);
    Path::new(path)
        .extension()
        .is_some_and(|e| is_image_ext(&e.to_string_lossy()))
}

/// An embedded image. Its label is a description, a size, or both; without
/// a description it takes the file's name.
fn embedded_image(url: String, label: String) -> Inline {
    let target = url.strip_prefix(WIKI_SCHEME).unwrap_or(&url);
    let (alt, width) = split_image_size(&label);
    let alt = if alt.is_empty() || alt == target {
        Path::new(target)
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default()
    } else {
        alt.to_string()
    };
    Inline::Image {
        url,
        alt,
        link: None,
        width,
    }
}

/// `[doc](My Notes.md)` and `![](my shot.png)`: destinations with spaces,
/// which CommonMark leaves as text. Only destinations that name a file count.
fn split_spaced_links(text: &str) -> Option<Vec<WikiPiece>> {
    let mut out = Vec::new();
    let mut done = 0;
    let mut from = 0;
    while let Some(mid) = text[from..].find("](").map(|m| from + m) {
        from = mid + 2;
        let Some(open) = text[done..mid].rfind('[').map(|o| done + o) else {
            continue;
        };
        let Some(close) = text[from..].find(')').map(|c| from + c) else {
            break;
        };
        let dest = text[from..close].trim();
        let path = dest.split('#').next().unwrap_or(dest);
        let names_a_file = Path::new(path).extension().is_some_and(|e| {
            let e = e.to_string_lossy();
            is_image_ext(&e)
                || matches!(
                    &*e,
                    "md" | "markdown" | "mdx" | "pdf" | "csv" | "html" | "txt"
                )
        });
        if !dest.contains(' ') || dest.contains('\n') || !names_a_file {
            continue;
        }
        let label = text[open + 1..mid].to_string();
        let embed = text[done..open].ends_with('!');
        let start = open - usize::from(embed);
        if start > done {
            out.push(WikiPiece::Text(text[done..start].to_string()));
        }
        let url = dest.to_string();
        out.push(if embed {
            WikiPiece::Embed { url, label }
        } else {
            WikiPiece::Link { url, label }
        });
        done = close + 1;
        from = done;
    }
    if out.is_empty() {
        return None;
    }
    if done < text.len() {
        out.push(WikiPiece::Text(text[done..].to_string()));
    }
    Some(out)
}

/// `**Note: **text`: a space before the closing `**` keeps CommonMark from
/// closing the bold, and rich-text exports write it often.
fn loose_bold(v: Vec<Inline>) -> Vec<Inline> {
    let mut out = Vec::with_capacity(v.len());
    for i in v {
        let Inline::Text(t) = i else {
            out.push(i);
            continue;
        };
        let mut rest = t.as_str();
        while let Some((open, close)) = rest.find("**").and_then(|open| {
            let inner = &rest[open + 2..];
            let len = inner.find("**")?;
            let bold = &inner[..len];
            (bold.ends_with(' ') && !bold.starts_with([' ', '*']) && !bold.contains('\n'))
                .then_some((open, open + 2 + len))
        }) {
            if open > 0 {
                out.push(Inline::Text(rest[..open].to_string()));
            }
            out.push(Inline::Strong(vec![Inline::Text(
                rest[open + 2..close].to_string(),
            )]));
            rest = &rest[close + 2..];
        }
        if !rest.is_empty() {
            out.push(Inline::Text(rest.to_string()));
        }
    }
    out
}

/// `H~2~O`: a short run between single tildes right after a letter or
/// digit. `~this~` standing apart is strikethrough, which the parser reads.
fn subscripts(v: Vec<Inline>) -> Vec<Inline> {
    let mut out = Vec::with_capacity(v.len());
    for i in v {
        let Inline::Text(t) = i else {
            out.push(i);
            continue;
        };
        let mut done = 0;
        let mut from = 0;
        while let Some(open) = t[from..].find('~').map(|o| from + o) {
            from = open + 1;
            let Some(len) = t[from..].find('~') else {
                break;
            };
            let sub = &t[from..from + len];
            let after_word = t[..open].ends_with(|c: char| c.is_ascii_alphanumeric() || c == ')');
            if !after_word
                || sub.is_empty()
                || sub.chars().count() > 8
                || !sub
                    .chars()
                    .all(|c| c.is_alphanumeric() || "+-=()".contains(c))
            {
                continue;
            }
            if open > done {
                out.push(Inline::Text(t[done..open].to_string()));
            }
            out.push(Inline::Tag {
                tag: InlineTag::Sub,
                children: vec![Inline::Text(sub.to_string())],
            });
            done = from + len + 1;
            from = done;
        }
        if done < t.len() {
            out.push(Inline::Text(t[done..].to_string()));
        }
    }
    out
}

/// Whether the `^[` after `before` opens a footnote rather than a regular
/// expression (`/^[a-z]/`): it follows a word or the end of a sentence.
pub(crate) fn opens_footnote(before: &str) -> bool {
    before
        .trim_end_matches(' ')
        .ends_with(|c: char| c.is_alphanumeric() || ".,;:!?)」』）。，；：！？”’".contains(c))
}

/// Take the first `^[note]` out of `v`, leaving a link to footnote `label`.
/// Returns the note. A note has words in it, unlike `^[a-z]`.
pub fn take_inline_footnote(v: &mut Vec<Inline>, label: &str) -> Option<Vec<Inline>> {
    if !v
        .iter()
        .any(|i| matches!(i, Inline::Text(t) if t.contains('^')))
    {
        return None;
    }
    let merged = merge_texts(std::mem::take(v));
    let open = merged.iter().enumerate().find_map(|(n, i)| match i {
        Inline::Text(t) => t
            .match_indices("^[")
            .map(|(at, _)| at)
            .find(|&at| match at {
                0 => n > 0,
                _ => opens_footnote(&t[..at]),
            })
            .map(|at| (n, at)),
        _ => None,
    });
    // The `]` that closes it: brackets inside the note come in pairs.
    let close = open.and_then(|(first, at)| {
        let mut depth = 0;
        merged.iter().enumerate().skip(first).find_map(|(n, i)| {
            let Inline::Text(t) = i else { return None };
            let from = if n == first { at + 1 } else { 0 };
            t[from..].char_indices().find_map(|(i, c)| {
                depth += match c {
                    '[' => 1,
                    ']' => -1,
                    _ => 0,
                };
                (c == ']' && depth == 0).then_some((n, from + i))
            })
        })
    });
    let close = close.filter(|&(last, close)| {
        let (first, open) = open.unwrap_or_default();
        first != last
            || matches!(&merged[first], Inline::Text(t) if t[open + 2..close]
                .contains(|c: char| c == ' ' || (!c.is_ascii() && c.is_alphabetic())))
    });
    let (Some((first, open)), Some((last, close))) = (open, close) else {
        *v = merged;
        return None;
    };
    let mut note = Vec::new();
    let text = |s: &str, out: &mut Vec<Inline>| {
        if !s.is_empty() {
            out.push(Inline::Text(s.to_string()));
        }
    };
    for (n, i) in merged.into_iter().enumerate() {
        let Inline::Text(t) = &i else {
            if n > first && n < last {
                note.push(i);
            } else {
                v.push(i);
            }
            continue;
        };
        let (from, to) = (
            if n == first { open + 2 } else { 0 },
            if n == last { close } else { t.len() },
        );
        if n < first || n > last {
            v.push(i);
            continue;
        }
        if n == first {
            text(&t[..open], v);
            v.push(Inline::Link {
                url: format!("#^{label}"),
                children: vec![Inline::Text(format!("[{label}]"))],
            });
        }
        text(&t[from..to], &mut note);
        if n == last {
            text(&t[close + 1..], v);
        }
    }
    Some(note)
}

/// `:white_check_mark:` as ✅. The colons must stand apart from words, so
/// `10:30:00` and `a:b:c` stay as written.
fn emoji_shortcodes(t: String) -> String {
    if !t.contains(':') {
        return t;
    }
    let mut out = String::new();
    let mut done = 0;
    let mut from = 0;
    while let Some(open) = t[from..].find(':').map(|o| from + o) {
        from = open + 1;
        let Some(len) = t[from..].find(|c: char| {
            !(c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, '_' | '+' | '-'))
        }) else {
            break;
        };
        let end = from + len;
        let apart = |c: Option<char>| c.is_none_or(|c| !c.is_ascii_alphanumeric() && c != ':');
        if len == 0
            || !t[end..].starts_with(':')
            || !apart(t[..open].chars().next_back())
            || !apart(t[end + 1..].chars().next())
        {
            continue;
        }
        if let Some(e) = emojis::get_by_shortcode(&t[from..end]) {
            out.push_str(&t[done..open]);
            out.push_str(e.as_str());
            done = end + 1;
            from = done;
        }
    }
    if done == 0 {
        return t;
    }
    out.push_str(&t[done..]);
    out
}

/// Drop Logseq's block properties (`id:: 64f0…`, `collapsed:: true`), which
/// it writes under a block's text and does not show.
pub fn strip_block_properties(v: Vec<Inline>) -> Vec<Inline> {
    let is_property = |line: &str| {
        let line = line.trim();
        line.strip_prefix("id:: ")
            .is_some_and(|id| id.len() == 36 && id.bytes().filter(|b| *b == b'-').count() == 4)
            || matches!(line, "collapsed:: true" | "collapsed:: false")
    };
    if !v
        .iter()
        .any(|i| matches!(i, Inline::Text(t) if t.lines().any(is_property)))
    {
        return v;
    }
    let mut out = Vec::new();
    for i in merge_texts(v) {
        match i {
            Inline::Text(t) => {
                let kept: Vec<&str> = t.split('\n').filter(|l| !is_property(l)).collect();
                let kept = kept.join("\n");
                if !kept.is_empty() {
                    out.push(Inline::Text(kept));
                }
            }
            other => out.push(other),
        }
    }
    out
}

/// `[/] text` at the start of a list item: a task state from a theme or a
/// plugin. Returns whether the box is checked and the text without the mark;
/// a dropped task (`[-]`) reads as done and struck through.
pub fn custom_task(v: &[Inline]) -> Option<(bool, Vec<Inline>)> {
    let Some(Inline::Text(first)) = v.first() else {
        return None;
    };
    if !first.starts_with('[') {
        return None;
    }
    let mut v = merge_texts(v.to_vec());
    let Some(Inline::Text(first)) = v.first_mut() else {
        return None;
    };
    let mut chars = first.chars();
    let (Some('['), Some(mark), Some(']'), Some(' ')) =
        (chars.next(), chars.next(), chars.next(), chars.next())
    else {
        return None;
    };
    if !matches!(mark, '/' | '-' | '>' | '<' | '!' | '?' | '*') {
        return None;
    }
    *first = chars.as_str().to_string();
    if mark == '-' {
        return Some((true, vec![Inline::Strike(v)]));
    }
    Some((false, v))
}

/// pulldown-cmark emits `[[x]]` as five text runs; `[` alone in one run
/// still needs a merge, as do the other two-character markers.
fn has_split_brackets(v: &[Inline]) -> bool {
    v.windows(2).any(|w| {
        matches!((&w[0], &w[1]), (Inline::Text(a), Inline::Text(b))
            if [('[', '['), ('=', '='), (']', '('), ('*', '*')]
                .iter()
                .any(|(end, start)| a.ends_with(*end) && b.starts_with(*start)))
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
    /// Markdown text between tags. Inline tags (`<b>`, `<img>`, `<a>`) stay
    /// in it; the Markdown parser hands them back one by one.
    Text(String),
    /// A block tag that holds others.
    Open(BlockTag, Attrs),
    Close(BlockTag),
    /// `<summary>…</summary>` text, its inline tags kept.
    Summary(String),
    /// `<pre>`: the language its class names, and its text.
    Pre {
        lang: Option<String>,
        code: String,
    },
    Rule,
    /// `<iframe>`, `<video>`, `<audio>`: shown as a link to its source.
    Media(String),
    /// `<br>`, `<p>`, `</p>`, `<div>`: a paragraph or line break.
    Break,
}

/// The block tags whose structure is kept.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BlockTag {
    Aside,
    Details,
    Heading(u8),
    Quote,
    List,
    OrderedList,
    Item,
    Table,
    Row,
    Cell,
    HeadCell,
}

/// The attributes that change how a [`BlockTag`] reads.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Attrs {
    /// `<details open>`.
    pub open: bool,
    /// `<ol start="3">`.
    pub start: Option<u64>,
    pub align: Align,
    pub colspan: usize,
    pub rowspan: usize,
    /// `<table header-row="true">`.
    pub header_row: bool,
}

impl BlockTag {
    fn from_name(name: &str) -> Option<Self> {
        Some(match name {
            "aside" => Self::Aside,
            "details" => Self::Details,
            "h1" | "h2" | "h3" | "h4" | "h5" | "h6" => Self::Heading(name.as_bytes()[1] - b'0'),
            "blockquote" => Self::Quote,
            "ul" | "menu" => Self::List,
            "ol" => Self::OrderedList,
            "li" => Self::Item,
            "table" => Self::Table,
            "tr" => Self::Row,
            "td" => Self::Cell,
            "th" => Self::HeadCell,
            _ => return None,
        })
    }
}

/// Inline tags left in a block's text for the Markdown parser.
fn is_inline_tag(name: &str) -> bool {
    matches!(
        name,
        "a" | "abbr"
            | "b"
            | "big"
            | "br"
            | "cite"
            | "code"
            | "del"
            | "dfn"
            | "em"
            | "font"
            | "i"
            | "img"
            | "ins"
            | "kbd"
            | "mark"
            | "q"
            | "s"
            | "samp"
            | "small"
            | "span"
            | "strike"
            | "strong"
            | "sub"
            | "sup"
            | "time"
            | "tt"
            | "u"
            | "var"
            | "wbr"
    )
}

/// `text` with `\n` for every `\r\n`. Code is drawn as it stands, and a `\r`
/// left on a line with Chinese in it draws an empty line below.
pub fn unix_lines(text: String) -> String {
    if text.contains("\r\n") {
        text.replace("\r\n", "\n")
    } else {
        text
    }
}

/// The lowercase name of the tag whose inside is `tag` (`/td`, `img src=…`).
pub fn tag_name(tag: &str) -> String {
    tag.trim_start_matches('/')
        .chars()
        .take_while(|c| c.is_ascii_alphanumeric())
        .collect::<String>()
        .to_ascii_lowercase()
}

/// Where the tag that starts `tail` ends: its `>`, outside quotes.
fn tag_end(tail: &str) -> Option<usize> {
    let mut quote = None;
    for (i, c) in tail.char_indices() {
        match (quote, c) {
            (None, '>') => return Some(i),
            (None, '"' | '\'') => quote = Some(c),
            (Some(q), c) if c == q => quote = None,
            _ => {}
        }
    }
    // An unbalanced quote: the first `>` ends it.
    tail.find('>')
}

/// Split `html` after the closing tag `</name…>`: what comes before it, and
/// what comes after.
fn until_close<'a>(html: &'a str, name: &str) -> (&'a str, &'a str) {
    let close = html.match_indices("</").find(|(at, _)| {
        html.get(at + 2..at + 2 + name.len())
            .is_some_and(|n| n.eq_ignore_ascii_case(name))
            // `</header>` does not end a `<head>`.
            && !html[at + 2 + name.len()..].starts_with(|c: char| c.is_ascii_alphanumeric())
    });
    match close {
        Some((at, _)) => {
            let after = html[at..].find('>').map_or(html.len(), |g| at + g + 1);
            (&html[..at], &html[after..])
        }
        None => (html, ""),
    }
}

/// Tokenize an HTML block into the pieces rmdv understands. Every other
/// tag is dropped and its text kept; comments, scripts and styles are
/// dropped whole.
pub fn html_pieces(html: &str) -> Vec<HtmlPiece> {
    let pieces = located_pieces(html, false);
    pieces.into_iter().map(|(_, piece)| piece).collect()
}

/// [`html_pieces`] of a whole web page, each with the byte it starts at.
/// Here every tag that is not inline breaks the text, and drawings and form
/// fields show nothing.
pub fn page_pieces(html: &str) -> Vec<(usize, HtmlPiece)> {
    located_pieces(html, true)
}

/// Elements of a web page whose content rmdv does not show. The reader, the
/// folder search, the word count and the anchors must agree on them.
fn hides_content(name: &str) -> bool {
    matches!(
        name,
        "script"
            | "style"
            | "template"
            | "noscript"
            | "title"
            | "svg"
            | "canvas"
            | "select"
            | "textarea"
    )
}

fn located_pieces(html: &str, page: bool) -> Vec<(usize, HtmlPiece)> {
    let mut out = Vec::new();
    let mut text = String::new();
    // Where the first letter of `text` stands.
    let mut text_at = None;
    let mut rest = html;
    let flush = |text: &mut String, at: &mut Option<usize>, out: &mut Vec<_>| {
        if let Some(at) = at.take() {
            out.push((at, HtmlPiece::Text(std::mem::take(text))));
        } else {
            text.clear();
        }
    };
    let first_letter = |s: &str| Some(s.len() - s.trim_start().len()).filter(|n| *n < s.len());
    while let Some(lt) = rest.find('<') {
        let here = html.len() - rest.len();
        text.push_str(&rest[..lt]);
        text_at = text_at.or_else(|| Some(here + first_letter(&rest[..lt])?));
        let here = here + lt;
        let tail = &rest[lt..];
        if let Some(body) = tail.strip_prefix("<!--") {
            rest = match body.find("-->") {
                Some(e) => &body[e + 3..],
                None => "",
            };
            continue;
        }
        let Some(gt) = tag_end(tail) else {
            rest = tail;
            break;
        };
        let tag = &tail[1..gt];
        let name = tag_name(tag);
        if page && tag.starts_with(['!', '?']) {
            // `<!DOCTYPE html>`, `<?xml …?>`.
            rest = &tail[gt + 1..];
            continue;
        }
        if name.is_empty() {
            // `a < b>` and the like: not a tag.
            text.push('<');
            text_at = text_at.or(Some(here));
            rest = &tail[1..];
            continue;
        }
        rest = &tail[gt + 1..];
        if is_inline_tag(&name) {
            // A tag written over several lines must not look like
            // Markdown lines of its own.
            text.push_str(&tail[..gt + 1].replace('\n', " "));
            text_at = text_at.or(Some(here));
            continue;
        }
        let closing = tag.starts_with('/');
        if let Some(block) = BlockTag::from_name(&name) {
            flush(&mut text, &mut text_at, &mut out);
            let piece = if closing {
                HtmlPiece::Close(block)
            } else {
                HtmlPiece::Open(block, attrs(tag))
            };
            out.push((here, piece));
            continue;
        }
        match (name.as_str(), closing) {
            ("summary", false) => {
                flush(&mut text, &mut text_at, &mut out);
                let (inner, after) = until_close(rest, "summary");
                out.push((here, HtmlPiece::Summary(inner.trim().to_string())));
                rest = after;
            }
            ("pre", false) => {
                flush(&mut text, &mut text_at, &mut out);
                let (inner, after) = until_close(rest, "pre");
                let lang = language(tag).or_else(|| {
                    let code = inner.trim_start().strip_prefix("<code")?;
                    language(&code[..code.find('>')?])
                });
                let code = unix_lines(decode_entities(&strip_tags(inner)));
                let code = code.strip_prefix('\n').unwrap_or(&code);
                let code = format!("{}\n", code.trim_end_matches('\n'));
                out.push((here, HtmlPiece::Pre { lang, code }));
                rest = after;
            }
            // `</head>` may be left out: then the page starts at once.
            ("head", false) if page => {
                let (inner, after) = until_close(rest, "head");
                if inner.len() < rest.len() {
                    rest = after;
                }
            }
            (name, false) if page && hides_content(name) => {
                rest = until_close(rest, name).1;
            }
            ("script" | "style" | "template" | "head" | "noscript", false) => {
                rest = until_close(rest, &name).1;
            }
            ("hr", _) => {
                flush(&mut text, &mut text_at, &mut out);
                out.push((here, HtmlPiece::Rule));
            }
            ("iframe" | "video" | "audio" | "embed", false) => {
                flush(&mut text, &mut text_at, &mut out);
                if let Some(src) = attr(tag, "src") {
                    out.push((here, HtmlPiece::Media(src)));
                }
            }
            (
                "p" | "div" | "center" | "section" | "article" | "header" | "footer" | "main"
                | "nav" | "figure" | "figcaption" | "caption" | "dl" | "dt" | "dd" | "address"
                | "columns" | "column" | "form" | "fieldset",
                _,
            ) => {
                flush(&mut text, &mut text_at, &mut out);
                out.push((here, HtmlPiece::Break));
            }
            _ if page => {
                flush(&mut text, &mut text_at, &mut out);
                out.push((here, HtmlPiece::Break));
            }
            _ => {}
        }
    }
    let here = html.len() - rest.len();
    text.push_str(rest);
    text_at = text_at.or_else(|| Some(here + first_letter(rest)?));
    flush(&mut text, &mut text_at, &mut out);
    out
}

/// A web page with every block of a very long line on a line of its own.
/// Jumps, search hits and kept places go by lines, and a minified page has
/// only one. Other lines stay as they are.
pub fn page_lines(html: String) -> String {
    const LONG: usize = 2_000;
    if html.lines().all(|line| line.len() <= LONG) {
        return html;
    }
    let mut out = String::with_capacity(html.len() + html.len() / 16);
    for line in html.split_inclusive('\n') {
        if line.len() <= LONG {
            out.push_str(line);
            continue;
        }
        let mut from = 0;
        for (at, _) in line.match_indices('<') {
            let tag = &line[at + 1..];
            let end = tag.find(|c: char| !c.is_ascii_alphanumeric());
            let name = tag[..end.unwrap_or(tag.len())].to_ascii_lowercase();
            let starts_block = matches!(name.as_str(), "p" | "div" | "section" | "pre" | "hr")
                || BlockTag::from_name(&name).is_some();
            if starts_block && at > from {
                out.push_str(&line[from..at]);
                out.push('\n');
                from = at;
            }
        }
        out.push_str(&line[from..]);
    }
    out
}

/// The text of a web page on the lines it has in the file, for searching and
/// counting: tags, scripts, styles and comments are blank.
pub fn page_text(html: &str) -> String {
    let mut out = String::with_capacity(html.len() / 2);
    let mut rest = html;
    let blank = |out: &mut String, s: &str| {
        out.extend(s.bytes().filter(|b| *b == b'\n').map(char::from));
    };
    while let Some(lt) = rest.find('<') {
        out.push_str(&decode_entities(&rest[..lt]));
        let tail = &rest[lt..];
        if let Some(body) = tail.strip_prefix("<!--") {
            let end = body.find("-->").map_or(tail.len(), |e| e + 7);
            blank(&mut out, &tail[..end]);
            rest = &tail[end..];
            continue;
        }
        let name = tag_name(&tail[1..]);
        let end = tag_end(tail).filter(|_| tail[1..].starts_with(['/', '!']) || !name.is_empty());
        let Some(end) = end else {
            out.push('<');
            rest = &tail[1..];
            continue;
        };
        blank(&mut out, &tail[..end + 1]);
        rest = &tail[end + 1..];
        if !tail.starts_with("</") && hides_content(&name) {
            let after = until_close(rest, &name).1;
            blank(&mut out, &rest[..rest.len() - after.len()]);
            rest = after;
        } else if !is_inline_tag(&name) {
            out.push(' ');
        }
    }
    out.push_str(&decode_entities(rest));
    out
}

/// Text of a web page as Markdown that reads as the same text: white space is
/// one space, and what Markdown or a note app would take for markup is
/// written as an entity. Inline tags stay.
pub fn literal_markdown(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 8);
    // Nothing at the start of a line opens a list, a heading or a tag.
    out.push(FILLER);
    let mut rest = text;
    let mut before = ' ';
    while let Some(c) = rest.chars().next() {
        if c == '<' {
            let name = tag_name(&rest[1..]);
            if let Some(end) = tag_end(rest).filter(|_| !name.is_empty()) {
                out.push_str(&rest[..end + 1]);
                rest = &rest[end + 1..];
                if name == "br" {
                    before = ' ';
                }
                continue;
            }
        }
        rest = &rest[c.len_utf8()..];
        let next = rest.chars().next();
        if c.is_ascii_whitespace() {
            if before != ' ' {
                out.push(' ');
            }
            before = ' ';
            continue;
        }
        let markup = match c {
            '*' | '[' | ']' | '`' | '\\' | '$' | '~' | '{' | '}' | '^' | '<' => true,
            // Inside a word (`snake_case`, an address) it means nothing.
            '_' => !before.is_alphanumeric() || !next.is_some_and(char::is_alphanumeric),
            '=' | '%' | '-' | ':' => before == c || next == Some(c),
            _ => false,
        };
        if markup {
            out.push_str(&format!("&#{};", c as u32));
        } else {
            out.push(c);
        }
        before = c;
    }
    out
}

/// The places on a web page that a `#fragment` can name: the value of every
/// `id` and `name` attribute, with where its tag starts. Scripts, comments
/// and plain text that look like one do not count.
pub fn page_anchors(html: &str) -> Vec<(usize, &str)> {
    let mut out = Vec::new();
    let mut rest = html;
    while let Some(lt) = rest.find('<') {
        let at = html.len() - rest.len() + lt;
        let tail = &rest[lt..];
        if let Some(body) = tail.strip_prefix("<!--") {
            rest = body.find("-->").map_or("", |e| &body[e + 3..]);
            continue;
        }
        let name = tag_name(&tail[1..]);
        let markup = !name.is_empty() || tail[1..].starts_with(['/', '!', '?']);
        let Some(end) = tag_end(tail).filter(|_| markup) else {
            rest = &tail[1..];
            continue;
        };
        rest = &tail[end + 1..];
        if name.is_empty() || tail[1..].starts_with('/') {
            continue;
        }
        out.extend(
            attributes(&tail[1 + name.len()..end])
                .filter(|(attr, value)| {
                    !value.is_empty()
                        && (attr.eq_ignore_ascii_case("id") || attr.eq_ignore_ascii_case("name"))
                })
                .map(|(_, value)| (at, value)),
        );
        if hides_content(&name) {
            rest = until_close(rest, &name).1;
        }
    }
    out
}

/// The attributes written in `rest`, a tag without its name. One without a
/// value has an empty one.
fn attributes(mut rest: &str) -> impl Iterator<Item = (&str, &str)> {
    std::iter::from_fn(move || {
        rest = rest.trim_start_matches(|c: char| c.is_whitespace() || matches!(c, '/' | '='));
        if rest.is_empty() {
            return None;
        }
        let end = rest.find(|c: char| c.is_whitespace() || matches!(c, '/' | '='));
        let (name, after) = rest.split_at(end.unwrap_or(rest.len()));
        rest = after;
        let Some(value) = after.trim_start().strip_prefix('=') else {
            return Some((name, ""));
        };
        let value = value.trim_start();
        let (value, after) = match value.chars().next() {
            Some(quote @ ('"' | '\'')) => value[1..].split_once(quote).unwrap_or((&value[1..], "")),
            _ => value.split_at(value.find(char::is_whitespace).unwrap_or(value.len())),
        };
        rest = after;
        Some((name, value))
    })
}

/// The line, from 1, of the element that `#name` leads to on a web page.
pub fn anchor_line(html: &str, name: &str) -> Option<u32> {
    let (at, _) = page_anchors(html)
        .into_iter()
        .find(|(_, anchor)| *anchor == name)?;
    Some(html[..at].matches('\n').count() as u32 + 1)
}

fn attrs(tag: &str) -> Attrs {
    let number = |name| attr(tag, name).and_then(|v| v.trim().parse::<u64>().ok());
    let span = |name| number(name).unwrap_or(1).clamp(1, 100) as usize;
    let style = attr(tag, "style").unwrap_or_default().to_ascii_lowercase();
    let align = attr(tag, "align").or_else(|| {
        let (_, v) = style.split_once("text-align")?;
        let v = v.trim_start().strip_prefix(':')?;
        Some(v.split(';').next()?.trim().to_string())
    });
    Attrs {
        open: tag
            .split_whitespace()
            .skip(1)
            .any(|a| a.trim_end_matches('/').eq_ignore_ascii_case("open")),
        start: number("start"),
        align: match align.map(|a| a.to_ascii_lowercase()).as_deref() {
            Some("left") => Align::Left,
            Some("center") => Align::Center,
            Some("right") => Align::Right,
            _ => Align::None,
        },
        colspan: span("colspan"),
        rowspan: span("rowspan"),
        header_row: attr(tag, "header-row").is_some_and(|v| v == "true"),
    }
}

/// The language in `class="language-rust"` or `class="lang-rust"`.
fn language(tag: &str) -> Option<String> {
    let class = attr(tag, "class")?;
    class
        .split_whitespace()
        .find_map(|c| {
            c.strip_prefix("language-")
                .or_else(|| c.strip_prefix("lang-"))
        })
        .map(str::to_string)
}

/// `&lt;`, `&gt;`, `&amp;`, quotes, `&nbsp;` and numeric references, as code
/// and attribute values need them.
pub fn decode_entities(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(at) = rest.find('&') {
        out.push_str(&rest[..at]);
        rest = &rest[at..];
        let decoded = rest.find(';').filter(|end| *end <= 10).and_then(|end| {
            let c = match &rest[1..end] {
                "lt" => '<',
                "gt" => '>',
                "amp" => '&',
                "quot" => '"',
                "apos" => '\'',
                "nbsp" => '\u{a0}',
                name => {
                    let n = name.strip_prefix('#')?;
                    let code = match n.strip_prefix(['x', 'X']) {
                        Some(hex) => u32::from_str_radix(hex, 16).ok()?,
                        None => n.parse().ok()?,
                    };
                    char::from_u32(code)?
                }
            };
            Some((c, end))
        });
        match decoded {
            Some((c, end)) => {
                out.push(c);
                rest = &rest[end + 1..];
            }
            None => {
                out.push('&');
                rest = &rest[1..];
            }
        }
    }
    out.push_str(rest);
    out
}

/// An `<img>` tag's source, description and width.
pub fn image_tag(tag: &str) -> Option<(String, String, Option<u32>)> {
    let src = decode_entities(&attr(tag, "src")?);
    let alt = decode_entities(&attr(tag, "alt").unwrap_or_default());
    let width = attr(tag, "width").or_else(|| {
        let style = attr(tag, "style")?.to_ascii_lowercase();
        style.split(';').find_map(|rule| {
            let (name, value) = rule.split_once(':')?;
            (name.trim() == "width").then(|| value.trim().to_string())
        })
    });
    Some((src, alt, width.and_then(|w| pixels(&w))))
}

/// `300`, `300px` → 300; a percentage has no width of its own.
fn pixels(w: &str) -> Option<u32> {
    let w = w.trim();
    let w = w.strip_suffix("px").unwrap_or(w).trim();
    let n = w.parse::<f32>().ok()?.round() as u32;
    (n > 0).then_some(n)
}

/// The width an app wrote after an image: Bear's
/// `<!-- {"width":300} -->`, Logseq's `{:height 200, :width 400}`.
pub fn trailing_width(note: &str) -> Option<u32> {
    let note = note.trim();
    let after = if let Some(json) = note.strip_prefix("<!--") {
        json.split_once("\"width\"")?
            .1
            .trim_start()
            .strip_prefix(':')?
    } else if note.starts_with("{:") && note.ends_with('}') {
        note.split_once(":width")?.1
    } else {
        return None;
    };
    let digits: String = after
        .trim_start()
        .chars()
        .take_while(|c| c.is_ascii_digit())
        .collect();
    pixels(&digits)
}

/// Split Obsidian's size off an image description: `Cat|300`, `Cat|300x200`,
/// or the size alone.
pub fn split_image_size(alt: &str) -> (&str, Option<u32>) {
    let (text, size) = match alt.rsplit_once('|') {
        Some((t, s)) => (t.trim_end(), s.trim()),
        None => ("", alt.trim()),
    };
    let (w, h) = size.split_once('x').unwrap_or((size, "1"));
    let digits = |s: &str| !s.is_empty() && s.len() < 5 && s.bytes().all(|b| b.is_ascii_digit());
    // `![1](a.png)` is a description, not a one-pixel image.
    let wide_enough = alt.contains('|') || w.len() > 1;
    if digits(w) && digits(h) && wide_enough {
        (text, pixels(w))
    } else {
        (alt, None)
    }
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
pub fn attr(tag: &str, name: &str) -> Option<String> {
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
                .split(|c: char| c.is_whitespace() || c == '>')
                .next()
                .unwrap_or("")
                .trim_end_matches('/')
                .to_string(),
        });
    }
    None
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
        let v = enrich_inlines(vec![Inline::Text("a ==b== c".into())]);
        assert_eq!(
            v,
            vec![
                Inline::Text("a ".into()),
                Inline::Highlight(vec![Inline::Text("b".into())]),
                Inline::Text(" c".into()),
            ]
        );
        let v = enrich_inlines(vec![Inline::Text("x == y and z == w".into())]);
        assert_eq!(v, vec![Inline::Text("x == y and z == w".into())]);
        let v = enrich_inlines(vec![Inline::Text("a === b".into())]);
        assert_eq!(v, vec![Inline::Text("a === b".into())]);
        // Across inline formatting.
        let v = enrich_inlines(vec![
            Inline::Text("==".into()),
            Inline::Strong(vec![Inline::Text("bold".into())]),
            Inline::Text("==".into()),
        ]);
        assert_eq!(
            v,
            vec![Inline::Highlight(vec![Inline::Strong(vec![Inline::Text(
                "bold".into()
            )])])]
        );
    }

    #[test]
    fn image_embeds_become_images_and_note_embeds_stay_links() {
        let v = enrich_inlines(vec![Inline::Text("![[a b.png|200]] ![[Note]]".into())]);
        assert_eq!(
            v,
            vec![
                Inline::Image {
                    url: "wiki:a b.png".into(),
                    alt: "a b.png".into(),
                    link: None,
                    width: Some(200),
                },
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
        let open = |tag| HtmlPiece::Open(tag, attrs(""));
        assert_eq!(
            html_pieces("<aside>\n💡 Tip text\n"),
            vec![
                open(BlockTag::Aside),
                HtmlPiece::Text("\n💡 Tip text\n".into())
            ]
        );
        assert_eq!(
            html_pieces("<details>\n<summary>Title <b>x</b></summary>\nBody\n"),
            vec![
                open(BlockTag::Details),
                HtmlPiece::Summary("Title <b>x</b>".into()),
                HtmlPiece::Text("\nBody\n".into())
            ]
        );
        let Some(HtmlPiece::Open(BlockTag::Details, a)) = html_pieces("<details open>").pop()
        else {
            panic!("details");
        };
        assert!(a.open);
    }

    #[test]
    fn page_text_leaves_out_what_the_reader_does_not_show() {
        let html = "<p>Shown</p><textarea>draft</textarea><canvas>old</canvas>\
                    <select><option>one</option></select><p>End</p>";
        let text = page_text(html);
        assert_eq!(
            text.split_whitespace().collect::<Vec<_>>(),
            ["Shown", "End"]
        );
    }

    #[test]
    fn page_anchors_are_attributes_of_tags_only() {
        let html = "<script>const id=\"t\";</script><!-- <b id=\"t\"> -->\n\
                    <p title='id=\"t\"'>id=\"t\" a < b</p>\n\
                    <h2 class=x id = 't'>T</h2><a name=u></a><input disabled id=v/>";
        assert_eq!(anchor_line(html, "t"), Some(3));
        let names: Vec<_> = page_anchors(html).into_iter().map(|(_, n)| n).collect();
        assert_eq!(names[..2], ["t", "u"]);
        assert_eq!(names.len(), 3);
    }

    #[test]
    fn the_text_of_a_page_stays_on_its_lines() {
        let html = "<head>\n<title>T</title>\n<style>\np{}\n</style></head>\n\
                    <p>a &amp; b<br\n>c</p><!--\n-->\nx < y\n";
        let text = page_text(html);
        assert_eq!(text.lines().count(), html.lines().count());
        assert_eq!(text.lines().nth(5).map(str::trim), Some("a & b"));
        assert_eq!(text.lines().nth(8), Some("x < y"));
        assert!(!text.contains("p{}") && !text.contains('T'));
    }

    #[test]
    fn a_minified_page_gets_lines_and_reads_the_same() {
        let html = "<h2 id=a>One</h2><p>two <b>x</b></p><ul><li>three</ul>".repeat(60);
        let lined = page_lines(format!("short<p>line\n{html}"));
        assert!(lined.starts_with("short<p>line\n<h2"));
        assert_eq!(lined.lines().count(), 1 + 60 * 4);
        let blocks = |s: &str| format!("{:?}", crate::parser::parse_html(s).0);
        assert_eq!(blocks(&lined), blocks(&format!("short<p>line\n{html}")));
    }

    #[test]
    fn anchors_are_found_by_id_or_name() {
        let html = "<p>x id=top\n<a name='x'></a>\n<h2 class=a id=\"x2\">";
        assert_eq!(anchor_line(html, "x"), Some(2));
        assert_eq!(anchor_line(html, "x2"), Some(3));
        assert_eq!(anchor_line(html, "a"), None);
        assert_eq!(anchor_line(html, ""), None);
    }

    #[test]
    fn html_pieces_keep_inline_tags_and_drop_what_does_not_show() {
        assert_eq!(
            html_pieces("<!-- c --><style>p{}</style><center>a <img\n src='x>y.png'></center>"),
            vec![
                HtmlPiece::Break,
                HtmlPiece::Text("a <img  src='x>y.png'>".into()),
                HtmlPiece::Break,
            ]
        );
        assert_eq!(
            html_pieces("<pre class=\"lang-c\">a &lt; <b>b</b>\n</pre>"),
            vec![HtmlPiece::Pre {
                lang: Some("c".into()),
                code: "a < b\n".into()
            }]
        );
        assert_eq!(html_pieces("a < b"), vec![HtmlPiece::Text("a < b".into())]);
    }

    #[test]
    fn image_tags_give_source_text_and_width() {
        let img = |t| image_tag(t).unwrap();
        assert_eq!(
            img("img width=200 src=\"a b.png\" alt='A &amp; B'/"),
            ("a b.png".into(), "A & B".into(), Some(200))
        );
        assert_eq!(img("img src='?a&#x3D;1&#38;b&c;'").0, "?a=1&b&c;");
        assert_eq!(img("img src=http://x.y/a/b.png/").0, "http://x.y/a/b.png");
        assert_eq!(img("img src=a.png style=\"width: 40px; x:y\"").2, Some(40));
        assert_eq!(img("img src=a.png width=\"50%\"").2, None);
        assert_eq!(image_tag("img alt=x"), None);
    }

    #[test]
    fn image_sizes_come_off_the_description() {
        assert_eq!(split_image_size("Cat|300"), ("Cat", Some(300)));
        assert_eq!(split_image_size("300x200"), ("", Some(300)));
        assert_eq!(split_image_size("Fig 3"), ("Fig 3", None));
        assert_eq!(split_image_size("a|b"), ("a|b", None));
        assert_eq!(split_image_size("1"), ("1", None));
        assert_eq!(trailing_width("<!-- {\"width\":300} -->"), Some(300));
        assert_eq!(trailing_width("{:height 20, :width 40}"), Some(40));
        assert_eq!(trailing_width("<!-- width -->"), None);
    }

    #[test]
    fn source_masks_keep_every_offset() {
        for src in [
            r"a \( x^2 \) b",
            "\\[\nx = 1\n\\]\n",
            "中 %%註解%% 文\r\n%%\nx\n%%\n",
        ] {
            let masked = mask_source(src);
            assert_ne!(masked, src);
            assert_eq!(masked.len(), src.len());
            let lines = |s: &str| s.match_indices('\n').map(|(i, _)| i).collect::<Vec<_>>();
            assert_eq!(lines(&masked), lines(src));
        }
    }

    #[test]
    fn indented_text_that_is_no_code_is_masked() {
        for src in [
            "text\n    %%gone%%\n",
            "- item\n\n    %%gone%%\n",
            "- a\n  - b\n\n    %%gone%%\n",
            "10. item\n\n    \\( x^2 \\)\n",
        ] {
            assert_ne!(mask_source(src), src);
        }
    }

    /// One long line of the same character took quadratic time.
    #[test]
    fn a_long_run_of_one_character_is_scanned_once() {
        for c in ["a", "$", "`", " "] {
            let src = format!("%%\nx{}\n", c.repeat(2_000_000));
            let started = std::time::Instant::now();
            mask_source(&src);
            assert!(started.elapsed().as_secs() < 10, "{c:?}");
        }
    }

    #[test]
    fn source_masks_leave_text_and_code_alone() {
        for src in [
            r"see \[1\] and \(as before\)",
            r"`\(x\)` and ``%%a%%``",
            "```\n%%a%%\n\\[ x^2 \\]\n```\n",
            "~~~\n%%a%%\n~~~\n",
            "$$\na \\\\[4pt] b = c \\]\n$$\n",
            r"escaped \\(x\\)",
            "50%% off",
            "about %%{init: x}%% here",
            "text\n\n    printf(\"%%keep%%\");\n\n\t\\( x^2 \\)\n",
            "- item\n\n      %%keep%%\n",
            "> quote\n>\n>     %%keep%%\n",
        ] {
            assert_eq!(mask_source(src), src);
        }
    }

    #[test]
    fn bare_urls_end_where_the_sentence_goes_on() {
        let urls = |s: &str| -> Vec<String> {
            let found = bare_urls(s, None).into_iter();
            found.map(|r| s[r].to_string()).collect()
        };
        assert_eq!(urls("(see http://a.b/c_(d))."), ["http://a.b/c_(d)"]);
        assert_eq!(
            urls("看https://a.b/文。www.c.d！"),
            ["https://a.b/文", "www.c.d"]
        );
        assert!(urls("https:// http://. www. xhttp://a.b wwww.x.y").is_empty());
    }

    #[test]
    fn shortcodes_and_subscripts_need_their_context() {
        let one = |s: &str| enrich_inlines(vec![Inline::Text(s.into())]);
        let same = |s: &str| assert_eq!(one(s), vec![Inline::Text(s.into())]);
        assert_eq!(one("ok :tada:!"), vec![Inline::Text("ok 🎉!".into())]);
        same("at 10:30:00");
        same("std:tada:x, std::hash::Hash and :not_an_emoji:");
        same("~/a and ~/b");
        same("a~long words here~ b");
        assert_eq!(
            one("CO~2~"),
            vec![
                Inline::Text("CO".into()),
                Inline::Tag {
                    tag: InlineTag::Sub,
                    children: vec![Inline::Text("2".into())]
                }
            ]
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
