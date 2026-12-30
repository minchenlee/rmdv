//! Turning the open document's source into what the reader shows (MDV-032).
//!
//! `prepare` is pure and UI-free, so it can run on a blocking worker for
//! large files: parse, code highlighting, the byte→line table, the outline,
//! and the content keys that MDV-033 matches block identity by.

use crate::ast::{Block, BlockId};
use crate::highlight::HlCache;
use crate::word_count::Words;
use std::sync::Mutex;

/// Files at least this large are prepared off the UI thread when opened or
/// reloaded. Smaller files are prepared inline, so short notes never show an
/// intermediate state.
pub const OFF_THREAD_BYTES: usize = 64 * 1024;

/// A parsed document, ready to install.
#[derive(Debug, Clone)]
pub struct Prepared {
    pub blocks: Vec<(BlockId, Block)>,
    /// Content key of each block, in order (see `identity::content_key`).
    pub keys: Vec<u64>,
    /// 0-based source byte offset of each block (whole source, front matter included).
    pub block_offsets: Vec<u32>,
    /// 1-based source line of each block.
    pub block_lines: Vec<u32>,
    pub outline: Vec<crate::ipc::sections::Section>,
    pub words: Words,
    pub chars: usize,
    /// Long code blocks, by index in `blocks`, left without colors for
    /// [`highlight_later`].
    pub uncolored: Vec<usize>,
}

/// What the text of a file is written in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Markdown,
    Tex,
    /// Structured data, shown as one block of code in this language.
    Data(&'static str),
    /// Code or plain text, shown as one block as it stands, in the colors of
    /// this language if there is one.
    Code(Option<&'static str>),
    /// A web page.
    Html,
    /// The document an image file is shown as.
    Image,
}

impl Kind {
    /// The whole document is one block of monospaced text.
    pub fn is_one_block(self) -> bool {
        matches!(self, Kind::Data(_) | Kind::Code(_))
    }
}

/// Code longer than this can be shown before its colors are worked out.
pub const LONG_CODE_BYTES: usize = 16 * 1024;

/// Parse and highlight `source`. `hl` is shared with the UI thread; it is
/// never locked across a parse.
pub fn prepare(source: &str, is_tex: bool, hl: &Mutex<HlCache>) -> Prepared {
    let kind = if is_tex { Kind::Tex } else { Kind::Markdown };
    prepare_document(source, kind, hl, false)
}

/// [`prepare`] for any kind of file. With `defer_long_code`, code longer than
/// [`LONG_CODE_BYTES`] whose colors are not known yet is only listed in
/// [`Prepared::uncolored`], so its text can be read sooner.
pub fn prepare_document(
    source: &str,
    kind: Kind,
    hl: &Mutex<HlCache>,
    defer_long_code: bool,
) -> Prepared {
    // Counting reads the whole text once more; next to the parse of a large
    // file it costs nothing.
    if kind == Kind::Image {
        return parse(source, kind, hl, defer_long_code, Words::default(), 0);
    }
    if source.len() < OFF_THREAD_BYTES {
        let (words, chars) = count(source, kind);
        return parse(source, kind, hl, defer_long_code, words, chars);
    }
    std::thread::scope(|scope| {
        let counting = scope.spawn(|| count(source, kind));
        let mut prepared = parse(source, kind, hl, defer_long_code, Words::default(), 0);
        (prepared.words, prepared.chars) = counting.join().unwrap_or_else(|_| count(source, kind));
        prepared
    })
}

fn count(source: &str, kind: Kind) -> (Words, usize) {
    if kind == Kind::Html {
        let text = crate::compat::page_text(source);
        let chars = text.split_whitespace().map(|w| w.chars().count()).sum();
        return (crate::word_count::count(&text), chars);
    }
    (crate::word_count::count(source), source.chars().count())
}

fn parse(
    source: &str,
    kind: Kind,
    hl: &Mutex<HlCache>,
    defer_long_code: bool,
    words: Words,
    chars: usize,
) -> Prepared {
    let (mut blocks, offsets) = match kind {
        Kind::Markdown | Kind::Image => crate::parser::parse(source),
        Kind::Html => {
            let mut page = crate::parser::parse_html(source);
            if page.0.is_empty() {
                page = (vec![(BlockId(0), empty_page())], vec![0]);
            }
            page
        }
        Kind::Tex => crate::tex::parse(source),
        Kind::Code(lang) => {
            let code = crate::compat::unix_lines(source.to_string());
            let known = lang.map(|lang| (lang, lock(hl).cached(lang, &code)));
            let mut uncolored = Vec::new();
            let spans = match known {
                None => Vec::new(),
                Some((_, Some(known))) => known,
                Some(_) if defer_long_code && code.len() > LONG_CODE_BYTES => {
                    uncolored.push(0);
                    Vec::new()
                }
                Some((lang, None)) => highlight_later(lang, &code, hl),
            };
            let block = Block::CodeBlock {
                lang: lang.map(str::to_string),
                code,
                spans,
            };
            return Prepared {
                blocks: vec![(BlockId(0), block)],
                keys: Vec::new(),
                block_offsets: Vec::new(),
                block_lines: vec![1],
                outline: Vec::new(),
                words,
                chars,
                uncolored,
            };
        }
        Kind::Data(lang) => {
            // One block at line 1. The reader colors it by itself, from the
            // text, so it carries no spans.
            let block = Block::CodeBlock {
                lang: Some(lang.to_string()),
                code: prettify_data(lang, source),
                spans: Vec::new(),
            };
            return Prepared {
                blocks: vec![(BlockId(0), block)],
                keys: Vec::new(),
                block_offsets: Vec::new(),
                block_lines: vec![1],
                outline: Vec::new(),
                words,
                chars,
                uncolored: Vec::new(),
            };
        }
    };
    let keys: Vec<u64> = blocks
        .iter()
        .map(|(_, b)| crate::identity::content_key(b))
        .collect();
    let mut uncolored = Vec::new();
    for (i, (_, b)) in blocks.iter_mut().enumerate() {
        if let Block::CodeBlock {
            lang: Some(l),
            code,
            spans,
        } = b
        {
            if spans.is_empty() {
                let known = lock(hl).cached(l, code);
                match known {
                    Some(known) => *spans = known,
                    None if defer_long_code && code.len() > LONG_CODE_BYTES => uncolored.push(i),
                    None => *spans = highlight_later(l, code, hl),
                }
            }
        }
    }
    let table = crate::ipc::lines::build_byte_to_line(source);
    let block_lines = offsets
        .iter()
        .map(|&b| table.line_for_byte(b as usize))
        .collect();
    // Valid only while the span fill above never adds or removes blocks.
    debug_assert_eq!(blocks.len(), offsets.len());
    let outline = crate::ipc::sections::list_sections_from_ast(&blocks, &offsets, &table);
    Prepared {
        blocks,
        keys,
        block_offsets: offsets,
        block_lines,
        outline,
        words,
        chars,
        uncolored,
    }
}

/// Shown for a web page without text: scripts draw it, or it is blank.
fn empty_page() -> Block {
    let text = "This page has no text rmdv can show. Its content may be drawn by scripts: \
                right-click here and choose Open in Default App to see it in your browser.";
    Block::Paragraph(vec![crate::ast::Inline::Text(text.into())])
}

/// Colors of `code`, worked out without holding the cache, then kept in it.
pub fn highlight_later(lang: &str, code: &str, hl: &Mutex<HlCache>) -> Vec<crate::ast::HlSpan> {
    let spans = crate::highlight::highlight(lang, code);
    lock(hl).keep(lang, code, spans.clone());
    spans
}

/// The text a data file is shown as: JSON is laid out anew, one value a line.
pub fn prettify_data(lang: &str, src: &str) -> String {
    if lang == "json" {
        if let Ok(v) = serde_json::from_str::<serde_json::Value>(src) {
            if let Ok(s) = serde_json::to_string_pretty(&v) {
                return s;
            }
        }
    }
    crate::compat::unix_lines(src.to_string())
}

/// The cache stays usable after a panic elsewhere: it holds only spans.
pub fn lock(hl: &Mutex<HlCache>) -> std::sync::MutexGuard<'_, HlCache> {
    hl.lock().unwrap_or_else(|e| e.into_inner())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prepares_blocks_lines_outline_and_highlight() {
        let src = "# Title\n\nSome words here.\n\n```rust\nfn main() {}\n```\n";
        let hl = Mutex::new(HlCache::default());
        let p = prepare(src, false, &hl);
        assert_eq!(p.blocks.len(), 3);
        assert_eq!(p.keys.len(), 3);
        assert_eq!(p.block_lines, vec![1, 3, 5]);
        assert_eq!(p.outline.len(), 1);
        assert_eq!(p.words, crate::word_count::count(src));
        assert!(matches!(&p.blocks[2].1, Block::CodeBlock { spans, .. } if !spans.is_empty()));
        assert_eq!(lock(&hl).len(), 1);
    }

    #[test]
    fn long_code_can_wait_for_its_colors_until_they_are_known() {
        let code = "fn main() {}\n".repeat(LONG_CODE_BYTES / 10);
        let src = format!("Text\n\n```rust\n{code}```\n\n```rust\nlet a = 1;\n```\n");
        let hl = Mutex::new(HlCache::default());
        let spans = |p: &Prepared, i: usize| match &p.blocks[i].1 {
            Block::CodeBlock { spans, .. } => spans.clone(),
            other => panic!("not code: {other:?}"),
        };
        let p = prepare_document(&src, Kind::Markdown, &hl, true);
        assert_eq!(p.uncolored, vec![1]);
        assert!(spans(&p, 1).is_empty() && !spans(&p, 2).is_empty());

        let now = prepare(&src, false, &hl);
        assert!(now.uncolored.is_empty() && !spans(&now, 1).is_empty());
        let again = prepare_document(&src, Kind::Markdown, &hl, true);
        assert!(again.uncolored.is_empty(), "the colors are known by now");
        assert_eq!(spans(&again, 1), spans(&now, 1));
    }

    #[test]
    fn counts_are_the_same_on_either_side_of_the_worker_limit() {
        let hl = Mutex::new(HlCache::default());
        for len in [100, OFF_THREAD_BYTES] {
            let src = "字 word\n\n".repeat(len / 8);
            let p = prepare(&src, false, &hl);
            assert_eq!(p.words, crate::word_count::count(&src));
            assert_eq!(p.chars, src.chars().count());
        }
    }

    #[test]
    fn code_shows_windows_line_ends_as_plain_ones() {
        let hl = Mutex::new(HlCache::default());
        let shown = |source: &str, kind| {
            let p = prepare_document(source, kind, &hl, false);
            match &p.blocks[..] {
                [(_, Block::CodeBlock { code, spans, .. })] => (code.clone(), spans.clone()),
                other => panic!("one block of code: {other:?}"),
            }
        };
        let (rs, unix) = ("// 純文字\r\nlet a = 1;\r\n", "// 純文字\nlet a = 1;\n");
        for kind in [
            Kind::Code(None),
            Kind::Code(Some("rust")),
            Kind::Data("toml"),
        ] {
            assert_eq!(shown(rs, kind), shown(unix, kind), "{kind:?}");
            assert_eq!(shown(rs, kind).0, unix, "{kind:?}");
        }
        let fenced = format!("```rust\r\n{rs}```\r\n");
        assert_eq!(shown(&fenced, Kind::Markdown).0.trim_end(), unix.trim_end());
        let page = format!("<pre>\r\n{rs}</pre>\r\n");
        assert_eq!(shown(&page, Kind::Html).0.trim_end(), unix.trim_end());
    }

    #[test]
    fn a_data_file_is_one_block_of_laid_out_text() {
        let hl = Mutex::new(HlCache::default());
        let p = prepare_document("{\"a\":1}", Kind::Data("json"), &hl, true);
        assert_eq!(p.block_lines, vec![1]);
        assert!(
            matches!(&p.blocks[..], [(BlockId(0), Block::CodeBlock { code, .. })] if code == "{\n  \"a\": 1\n}")
        );
    }
}
