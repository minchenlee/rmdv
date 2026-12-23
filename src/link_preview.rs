//! The excerpt a link's hover preview shows: the heading a link points at
//! (or the top of the file) and the first lines of text under it.
//!
//! Pure and UI-free: the app reads the file off the update thread and
//! hands the text here.

use crate::ast::Block;

/// Most characters of body text a preview shows.
pub const MAX_CHARS: usize = 420;
/// Most lines of body text a preview shows so short-line files (YAML, lists)
/// stay compact instead of growing tall.
pub const MAX_LINES: usize = 8;
/// Most bytes of a file read for a preview.
pub const MAX_READ_BYTES: u64 = 512 * 1024;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LinkPreview {
    /// The heading the link points at, or the file's first heading, or the
    /// file name.
    pub title: String,
    /// Plain text under the title, cut to [`MAX_CHARS`] with an ellipsis.
    pub body: String,
}

/// The preview of `source` from the block at `line` (a heading a link's
/// fragment named, in the line numbering of
/// [`crate::ipc::sections::list_sections`]), or from the top when `line` is
/// `None`. `fallback_title` names the preview when no heading leads it.
pub fn excerpt(source: &str, line: Option<u32>, fallback_title: &str) -> LinkPreview {
    let (blocks, offsets) = crate::parser::parse(source);
    let table = crate::ipc::lines::build_byte_to_line(source);
    let block_lines: Vec<u32> = offsets
        .iter()
        .map(|&b| table.line_for_byte(b as usize))
        .collect();
    let start = line
        .and_then(|l| crate::ipc::lines::block_for_line(l, &block_lines))
        .unwrap_or(0);
    let rest = blocks.get(start..).unwrap_or_default();
    let (title, level, body) = match rest.first() {
        Some((_, heading @ Block::Heading { level, .. })) => (
            crate::plain_text::block_text(heading),
            Some(*level),
            &rest[1..],
        ),
        _ => (None, None, rest),
    };
    // A heading's preview ends at the next heading of its level or higher;
    // the whole file's runs on.
    // A link to one block (`#^footnote`, `#^block-id`) previews that block.
    let single = line.is_some() && level.is_none();
    let section_end = |block: &Block| match (block, level, line) {
        (Block::Heading { level: here, .. }, Some(level), Some(_)) => *here <= level,
        _ => false,
    };
    let mut parts: Vec<String> = Vec::new();
    let mut used = 0;
    for (_, block) in body {
        if section_end(block) || used >= MAX_CHARS {
            break;
        }
        let text = match block {
            // A footnote's text, without its `[label]`.
            Block::Callout { kind, blocks, .. } if kind == "footnote" => Some(
                blocks
                    .iter()
                    .filter_map(crate::plain_text::block_text)
                    .collect::<Vec<_>>()
                    .join("\n"),
            ),
            _ => crate::plain_text::block_text(block),
        };
        let Some(text) = text else {
            continue;
        };
        let text = text.trim();
        if text.is_empty() {
            continue;
        }
        used += text.chars().count();
        parts.push(text.to_string());
        if single {
            break;
        }
    }
    LinkPreview {
        title: title.unwrap_or_else(|| fallback_title.to_string()),
        body: cut(&parts.join("\n"), MAX_CHARS, MAX_LINES),
    }
}

/// `s` cut to `max` characters and `max_lines` lines, with an ellipsis.
fn cut(s: &str, max: usize, max_lines: usize) -> String {
    let mut lines = s.lines();
    let mut kept = Vec::new();
    let mut line_cut = false;
    for line in lines.by_ref() {
        if kept.len() == max_lines {
            line_cut = true;
            break;
        }
        kept.push(line);
    }
    let joined = kept.join("\n");
    if joined.chars().count() <= max {
        return if line_cut {
            format!("{}…", joined.trim_end())
        } else {
            joined
        };
    }
    let head: String = joined.chars().take(max).collect();
    let at = head
        .rfind(char::is_whitespace)
        .filter(|&i| i > max / 2)
        .unwrap_or(head.len());
    format!("{}…", head[..at].trim_end())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_footnote_or_block_link_previews_just_that_block() {
        let src = "# T\n\nText[^1] and more.\n\nTarget ^b1\n\nAfter.\n\n[^1]: The note.\n";
        let foot = excerpt(src, Some(9), "Footnote 1");
        assert_eq!(foot.title, "Footnote 1");
        assert_eq!(foot.body, "The note.");
        let block = excerpt(src, Some(5), "Block");
        assert_eq!(block.body, "Target");
    }

    const DOC: &str = "---\ntitle: x\n---\n# Guide\n\nIntro **text** with a [link](b.md).\n\n## Install\n\nRun `cargo install`.\n\n- one\n- two\n\n### Detail\n\nDeep.\n\n## Use\n\nOther section.\n";

    #[test]
    fn a_file_preview_starts_after_front_matter_with_its_first_heading() {
        let p = excerpt(DOC, None, "guide.md");
        assert_eq!(p.title, "Guide");
        assert!(
            p.body.starts_with("Intro text with a link."),
            "{:?}",
            p.body
        );
    }

    #[test]
    fn a_heading_preview_stops_at_the_next_sibling_heading() {
        let line = crate::ipc::sections::list_sections(DOC)
            .into_iter()
            .find(|s| s.title == "Install")
            .unwrap()
            .line;
        let p = excerpt(DOC, Some(line), "guide.md");
        assert_eq!(p.title, "Install");
        assert!(p.body.contains("Run cargo install."), "{:?}", p.body);
        assert!(p.body.contains("Deep."), "a subsection is part of it");
        assert!(!p.body.contains("Other section"), "{:?}", p.body);
    }

    #[test]
    fn a_hash_inside_a_code_fence_is_not_a_heading() {
        let src = "## A\n\n```sh\n# comment\n```\n\nAfter.\n\n## B\n\nNo.\n";
        let p = excerpt(src, Some(1), "x.md");
        assert_eq!(p.title, "A");
        assert!(p.body.contains("After."), "{:?}", p.body);
        assert!(!p.body.contains("No."));
    }

    #[test]
    fn a_file_with_no_heading_uses_the_fallback_title() {
        let p = excerpt("Just text.\n", None, "notes.md");
        assert_eq!(p.title, "notes.md");
        assert_eq!(p.body, "Just text.");
    }

    #[test]
    fn long_text_is_cut_at_a_word_with_an_ellipsis() {
        let src = format!("# T\n\n{}\n", "word ".repeat(400));
        let p = excerpt(&src, None, "t.md");
        assert!(p.body.ends_with('…'));
        assert!(p.body.chars().count() <= MAX_CHARS + 1);
    }

    #[test]
    fn many_short_lines_are_capped_at_max_lines() {
        let src = (1..=20)
            .map(|i| format!("k{i}: v{i}"))
            .collect::<Vec<_>>()
            .join("\n");
        let p = excerpt(
            &format!("# Config\n\n```yaml\n{src}\n```\n"),
            None,
            "c.yaml",
        );
        assert_eq!(p.body.lines().count(), MAX_LINES);
        assert!(p.body.ends_with('…'));
    }
}
