//! Turning the open document's source into what the reader shows (MDV-032).
//!
//! `prepare` is pure and UI-free, so it can run on a blocking worker for
//! large files: parse, code highlighting, the byte→line table, the outline,
//! and the content keys that MDV-033 matches block identity by.

use crate::ast::{Block, BlockId};
use crate::highlight::HlCache;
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
    pub words: usize,
    pub chars: usize,
}

/// Parse and highlight `source`. `hl` is shared with the UI thread; it is
/// locked once per code block, never across the parse.
pub fn prepare(source: &str, is_tex: bool, hl: &Mutex<HlCache>) -> Prepared {
    let (mut blocks, offsets) = if is_tex {
        crate::tex::parse(source)
    } else {
        crate::parser::parse(source)
    };
    let keys: Vec<u64> = blocks
        .iter()
        .map(|(_, b)| crate::identity::content_key(b))
        .collect();
    for (_, b) in blocks.iter_mut() {
        if let Block::CodeBlock {
            lang: Some(l),
            code,
            spans,
        } = b
        {
            if spans.is_empty() {
                *spans = lock(hl).highlight(l, code);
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
        words: source.split_whitespace().count(),
        chars: source.chars().count(),
    }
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
        assert_eq!(p.words, src.split_whitespace().count());
        assert!(matches!(&p.blocks[2].1, Block::CodeBlock { spans, .. } if !spans.is_empty()));
        assert_eq!(lock(&hl).len(), 1);
    }
}
