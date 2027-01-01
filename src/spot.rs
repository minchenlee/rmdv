//! Which drawn text line of a block a source line became, and back.
//!
//! The parser keeps the source line where each top-level block starts, and
//! nothing inside it. A jump into a long list, table, or listing needs the
//! line itself. The texts a block draws come in source order, so this walks
//! both side by side and pairs each drawn line with the next source line
//! that holds its letters. Markup, link targets, and entities only add
//! letters to the source, so "holds" means as a subsequence.

use crate::ast::{Block, Inline};

/// Lines of long code laid out as one row (see [`crate::row_window`]).
pub const CODE_ROW_LINES: usize = 16;

/// How far ahead a drawn line looks for its source line. Farther away it
/// is taken to follow the line before it.
const LOOKAHEAD: usize = 64;

/// A line of text inside a block, as the reader draws it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct TextLine {
    /// The item, table row, or run of code lines it is in: what a long
    /// block lays out on its own.
    pub row: usize,
    /// Which text of that row, and which line of that text.
    pub row_text: usize,
    pub row_line: usize,
    /// The same, counted from the start of the block.
    pub text: usize,
    pub line: usize,
}

/// One text a block draws.
struct Drawn {
    row: usize,
    text: String,
    /// Shares its source line with the text before it (a table cell).
    beside: bool,
}

/// Source line, counted from the block's first line, of every text line the
/// block draws, in order. `source` is the block's own source.
fn pairs(block: &Block, source: &str) -> Vec<(usize, TextLine)> {
    if let Block::CodeBlock { code, .. } = block {
        let first = source.trim_start();
        let fence = usize::from(first.starts_with("```") || first.starts_with("~~~"));
        return (0..code.lines().count().max(1))
            .map(|line| {
                let at = TextLine {
                    row: line / CODE_ROW_LINES,
                    row_text: 0,
                    row_line: line % CODE_ROW_LINES,
                    text: 0,
                    line,
                };
                (line + fence, at)
            })
            .collect();
    }
    let source: Vec<String> = source.lines().map(letters).collect();
    let mut out: Vec<(usize, TextLine)> = Vec::new();
    // The source line the next text may start on.
    let mut next = 0;
    let (mut row, mut row_text) = (0, 0);
    for (text, drawn) in drawn_texts(block).into_iter().enumerate() {
        if drawn.row != row {
            (row, row_text) = (drawn.row, 0);
        }
        for (line, content) in drawn.text.split('\n').enumerate() {
            let from = if drawn.beside && line == 0 {
                next.max(1) - 1
            } else {
                next
            };
            let content = letters(content);
            let found = (from..source.len().min(from + LOOKAHEAD))
                .find(|&at| holds(&source[at], &content))
                .unwrap_or(from);
            let at = TextLine {
                row,
                row_text,
                row_line: line,
                text,
                line,
            };
            out.push((found, at));
            next = found + 1;
        }
        row_text += 1;
    }
    out
}

/// The drawn line that shows source line `line` of the block; `line` counts
/// from the block's first line.
pub fn text_line(block: &Block, source: &str, line: usize) -> TextLine {
    let pairs = pairs(block, source);
    let after = pairs.partition_point(|(at, _)| *at <= line);
    let Some((at, _)) = after.checked_sub(1).map(|last| pairs[last]) else {
        return TextLine::default();
    };
    // The first cell of a table row, not its last.
    let first = pairs.partition_point(|(other, _)| *other < at);
    pairs[first].1
}

/// The inverse of [`text_line`]: `row` is known where rows are laid out on
/// their own, and `text` and `line` count from it.
pub fn source_line(
    block: &Block,
    source: &str,
    row: Option<usize>,
    text: usize,
    line: usize,
) -> usize {
    pairs(block, source)
        .into_iter()
        .take_while(|(_, at)| match row {
            Some(row) => (at.row, at.row_text, at.row_line) <= (row, text, line),
            None => (at.text, at.line) <= (text, line),
        })
        .last()
        .map_or(0, |(source, _)| source)
}

/// The line of `to` that holds the same content as line `line` of `from`,
/// two layouts of one data file that differ in white space only.
pub fn same_content_line(from: &str, to: &str, line: usize) -> usize {
    let solid = |text: &str| text.chars().filter(|c| !c.is_whitespace()).count();
    let mut before: usize = from.lines().take(line).map(solid).sum();
    for (at, content) in to.lines().enumerate() {
        let here = solid(content);
        if before < here {
            return at;
        }
        before -= here;
    }
    to.lines().count().saturating_sub(1)
}

/// The row of `block` that holds its search hit `hit`.
pub fn row_of_hit(block: &Block, query: &str, hit: usize) -> usize {
    let lower = query.to_lowercase();
    let hits = |text: &str| crate::search::count_all_lowered(text, &lower);
    let mut left = hit;
    let mut in_row = |count: usize| {
        let here = left < count;
        left = left.saturating_sub(count);
        here
    };
    let found = match block {
        Block::CodeBlock { code, .. } => {
            // Hits never cross a line, so whole lines can be counted.
            return code
                .lines()
                .position(|line| in_row(hits(line)))
                .map_or(0, |line| line / CODE_ROW_LINES);
        }
        Block::List { items, .. } => items
            .iter()
            .position(|item| in_row(hits(&crate::search::item_text(item)))),
        Block::Table { headers, rows, .. } => table_rows(headers, rows)
            .position(|cells| in_row(hits(&crate::search::cells_text(cells)))),
        _ => None,
    };
    found.unwrap_or(0)
}

fn drawn_texts(block: &Block) -> Vec<Drawn> {
    let mut out = Vec::new();
    match block {
        Block::List { items, .. } => {
            for (row, item) in items.iter().enumerate() {
                item.blocks
                    .iter()
                    .for_each(|b| push_texts(b, row, &mut out));
            }
        }
        Block::Table { headers, rows, .. } => {
            for (row, cells) in table_rows(headers, rows).enumerate() {
                push_cells(cells, row, &mut out);
            }
        }
        _ => push_texts(block, 0, &mut out),
    }
    out
}

/// The rows a table draws: a blank header is not one of them.
fn table_rows<'a>(
    headers: &'a [Vec<Inline>],
    rows: &'a [Vec<Vec<Inline>>],
) -> impl Iterator<Item = &'a [Vec<Inline>]> {
    crate::render::shows_header(headers, rows)
        .then_some(headers)
        .into_iter()
        .chain(rows.iter().map(Vec::as_slice))
}

fn push_cells(cells: &[Vec<Inline>], row: usize, out: &mut Vec<Drawn>) {
    let first = out.len();
    for cell in cells {
        for part in crate::render::cell_texts(cell) {
            out.push(Drawn {
                row,
                text: crate::search::inlines_text(part),
                beside: out.len() > first,
            });
        }
    }
}

fn push_texts(block: &Block, row: usize, out: &mut Vec<Drawn>) {
    let mut push = |text: String| {
        out.push(Drawn {
            row,
            text,
            beside: false,
        })
    };
    match block {
        Block::Heading { inlines, .. } | Block::Paragraph(inlines) => {
            push(crate::search::inlines_text(inlines))
        }
        Block::CodeBlock { code, .. } => push(code.trim_end_matches('\n').to_string()),
        Block::Blockquote(blocks) => blocks.iter().for_each(|b| push_texts(b, row, out)),
        Block::Embed { title, .. } => push(crate::search::inlines_text(title)),
        Block::Callout {
            kind,
            title,
            blocks,
            ..
        } => {
            // A footnote's label and a missing title are not reader text.
            if kind != "footnote" && !title.is_empty() {
                push(crate::search::inlines_text(title));
            }
            blocks.iter().for_each(|b| push_texts(b, row, out));
        }
        Block::List { items, .. } => items
            .iter()
            .flat_map(|item| &item.blocks)
            .for_each(|b| push_texts(b, row, out)),
        Block::Table { headers, rows, .. } => {
            for cells in table_rows(headers, rows) {
                push_cells(cells, row, out);
            }
        }
        Block::Image { .. } | Block::Diagram { .. } | Block::Rule => {}
    }
}

/// The letters and digits of `text`: what markup leaves alone.
fn letters(text: &str) -> String {
    text.chars().filter(|c| c.is_alphanumeric()).collect()
}

/// Whether `source` holds the characters of `text` in order.
fn holds(source: &str, text: &str) -> bool {
    let mut source = source.chars();
    text.chars().all(|c| source.any(|s| s == c))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Source and drawn text of the only block of `source`.
    fn block(source: &str) -> Block {
        let (mut blocks, _) = crate::parser::parse(source);
        assert_eq!(blocks.len(), 1, "one block: {blocks:?}");
        blocks.remove(0).1
    }

    /// The text drawn at `at`, found both ways of counting.
    fn text_at(block: &Block, at: TextLine) -> String {
        let texts = drawn_texts(block);
        let by_block = texts[at.text].text.split('\n').nth(at.line).unwrap();
        if !matches!(block, Block::CodeBlock { .. }) {
            let in_row = texts.iter().filter(|t| t.row == at.row).nth(at.row_text);
            assert_eq!(
                in_row.unwrap().text.split('\n').nth(at.row_line),
                Some(by_block)
            );
        }
        by_block.to_string()
    }

    #[test]
    fn every_line_of_a_nested_list_finds_its_text_and_back() {
        let source =
            "- one [link](https://example.com/a/b)\n  - two **bold** `x`\n\n    more of two\n  \
                      - three\n- [ ] four\n  wrapped four\n- five\n";
        let list = block(source);
        for (line, text) in [
            (0, "one link"),
            (1, "two bold x"),
            (3, "more of two"),
            (4, "three"),
            (5, "four"),
            (6, "wrapped four"),
            (7, "five"),
        ] {
            let at = text_line(&list, source, line);
            assert_eq!(text_at(&list, at), text, "line {line}");
            assert_eq!(source_line(&list, source, None, at.text, at.line), line);
            let row = Some(at.row);
            assert_eq!(
                source_line(&list, source, row, at.row_text, at.row_line),
                line
            );
        }
        // The blank line belongs to the text above it.
        let at = text_line(&list, source, 2);
        assert_eq!(text_at(&list, at), "two bold x");
    }

    #[test]
    fn a_table_line_is_its_row() {
        let source = "| a | b |\n|---|---|\n| c | d |\n| c |  |\n| e | c |\n";
        let table = block(source);
        for (line, row) in [(0, 0), (1, 0), (2, 1), (3, 2), (4, 3)] {
            let at = text_line(&table, source, line);
            assert_eq!((at.row, at.row_text), (row, 0), "line {line}");
        }
        assert_eq!(source_line(&table, source, Some(2), 0, 0), 3);
        assert_eq!(source_line(&table, source, None, 6, 0), 4);
    }

    #[test]
    fn a_table_counts_the_rows_and_texts_it_draws() {
        // A blank header is not drawn, and an image splits its cell's text.
        let source = "| | |\n|---|---|\n| ![i](i.png) | b |\n| c ![i](i.png) d | e |\n";
        let table = block(source);
        for (line, row, text) in [(2, 0, "b"), (3, 1, "c ")] {
            let at = text_line(&table, source, line);
            assert_eq!((at.row, at.row_text), (row, 0), "line {line}");
            assert_eq!(text_at(&table, at), text);
        }
        assert_eq!(source_line(&table, source, Some(1), 2, 0), 3);
        assert_eq!(row_of_hit(&table, "e", 0), 1);
    }

    #[test]
    fn code_lines_skip_the_fence() {
        let source = format!("```rust\n{}```\n", "r\n\n".repeat(20));
        let code = block(&source);
        assert_eq!(text_line(&code, &source, 0).line, 0);
        assert_eq!(text_line(&code, &source, 1).line, 0);
        let at = text_line(&code, &source, 36);
        assert_eq!((at.line, at.row, at.row_line), (35, 2, 3));
        assert_eq!(source_line(&code, &source, Some(2), 0, 3), 36);
    }

    #[test]
    fn quotes_and_callouts_find_their_lines() {
        let quote = "> one\n> two\n>\n> three\n";
        let at = text_line(&block(quote), quote, 3);
        assert_eq!(text_at(&block(quote), at), "three");
        let callout = "> [!note] Title\n> body\n> - item\n";
        for (line, text) in [(0, "Title"), (1, "body"), (2, "item")] {
            let at = text_line(&block(callout), callout, line);
            assert_eq!(text_at(&block(callout), at), text);
        }
    }

    #[test]
    fn a_data_line_is_found_in_the_other_layout() {
        let source = "{\"a\": 1,\n\"b\": [1, 2]}";
        let pretty = "{\n  \"a\": 1,\n  \"b\": [\n    1,\n    2\n  ]\n}";
        assert_eq!(same_content_line(source, pretty, 0), 0);
        assert_eq!(same_content_line(source, pretty, 1), 2);
        assert_eq!(same_content_line(pretty, source, 4), 1);
    }

    #[test]
    fn a_hit_knows_its_row() {
        let list = block("- a\n- b a\n  - a a\n- a\n");
        let rows: Vec<usize> = (0..5).map(|hit| row_of_hit(&list, "A", hit)).collect();
        assert_eq!(rows, [0, 1, 1, 1, 2]);
        let table = block("| a | b |\n|---|---|\n| c | a |\n| a | a |\n");
        let rows: Vec<usize> = (0..4).map(|hit| row_of_hit(&table, "a", hit)).collect();
        assert_eq!(rows, [0, 1, 2, 2]);
    }
}
