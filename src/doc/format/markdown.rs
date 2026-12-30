//! The Markdown format adapter.

use super::{markdown_trace, Around, Format, InputRule, Parsed, Traced};
use crate::doc::model::{Container, Ids, Node, NodeId, Refs};

/// CommonMark plus the reader's extensions (tables, strikethrough, task
/// lists, math), without smart punctuation.
#[derive(Clone, Copy, Debug, Default)]
pub struct Markdown;

impl Format for Markdown {
    fn parse(&self, source: &str, ids: &mut Ids) -> Parsed {
        super::markdown_parse::parse(source, ids)
    }

    fn parse_fragment(&self, source: &str, ids: &mut Ids) -> Parsed {
        super::markdown_parse::parse_fragment(source, ids)
    }

    fn refs(&self, source: &str) -> Refs {
        super::markdown_parse::refs(source)
    }

    fn formula_tex<'a>(&self, source: &'a str) -> &'a str {
        super::markdown_parse::tex_of(source).unwrap_or(source)
    }

    fn formula_with(&self, was: &str, tex: &str) -> Option<(String, String)> {
        let source = super::markdown_parse::formula_with(was, tex)?;
        let shown = super::markdown_parse::formula_text(&source)?;
        Some((source, shown))
    }

    fn write_node(&self, node: &Node) -> String {
        super::markdown_write::write_node(node)
    }

    fn separator(&self, a: &Node, b: &Node) -> String {
        super::markdown_write::separator(a, b)
    }

    fn has_blank_line(&self, gap: &str) -> bool {
        super::markdown_write::has_blank_line(gap)
    }

    fn blank_gap(&self, gap: &str) -> bool {
        super::markdown_write::blank_gap(gap)
    }

    fn continues(&self, a: &Node) -> bool {
        super::markdown_write::continues(a)
    }

    fn lists_join(&self, a: &Node, b: &Node) -> bool {
        super::markdown_write::lists_join(a, b)
    }

    fn relabel(&self, item: &mut Node, avoid: &[&Node]) {
        super::markdown_write::relabel(item, avoid)
    }

    fn guard_opening(&self, first: &mut Node, rest: &mut dyn Iterator<Item = &str>) {
        super::markdown_write::guard_opening(first, rest);
    }

    fn relevel(&self, node: &mut Node, around: &Around<'_>) {
        super::markdown_write::relevel(node, around)
    }

    fn avoid_list_swallow(&self, prev: &Node, node: &mut Node) -> bool {
        super::markdown_write::avoid_list_swallow(prev, node)
    }

    fn fit_indent(&self, prev: &Node, node: &mut Node) {
        super::markdown_write::fit_indent(prev, node)
    }

    fn reads_apart(&self, a: &Node, b: &Node) -> bool {
        super::markdown_spell::reads_apart(a, b)
    }

    fn interrupts(&self, node: &Node) -> bool {
        super::markdown_write::starts_note(node)
    }

    fn fit_text(&self, node: &mut Node) {
        super::markdown_spell::fit_text(node)
    }

    fn respell(&self, node: &mut Node, old: &[&Node]) {
        super::markdown_spell::respell(node, old)
    }

    fn only_embeds(&self, rich: &crate::doc::Rich) -> bool {
        super::markdown_tokens::only_embeds(rich)
    }

    fn input_rules(&self) -> &[InputRule] {
        super::markdown_write::INPUT_RULES
    }

    fn list_start(&self, first: &Node, d: usize) -> Option<u64> {
        super::markdown_write::list_start(first, d)
    }

    fn code_lines(&self, node: &Node) -> Option<Vec<String>> {
        super::markdown_write::code_lines(node)
    }

    fn make_code(
        &self,
        id: NodeId,
        lines: &[String],
        path: Vec<Container>,
        crlf: bool,
        no_eol: bool,
    ) -> Option<Node> {
        Some(super::markdown_write::make_code(
            id, lines, path, crlf, no_eol,
        ))
    }

    fn make_rule(
        &self,
        id: NodeId,
        path: Vec<Container>,
        crlf: bool,
        no_eol: bool,
    ) -> Option<Node> {
        Some(super::markdown_write::make_rule(id, path, crlf, no_eol))
    }

    fn opaque_plain(&self, node: &Node) -> String {
        super::markdown_write::opaque_plain(node)
    }

    fn block_source(&self, node: &Node, written: &str) -> String {
        super::markdown_write::strip_prefixed_lines(node, written)
    }

    fn set_list_number(&self, node: &mut Node, item_depth: usize, num: u64) {
        super::markdown_write::set_list_number(node, item_depth, num);
    }

    fn trace(&self, node: &Node, written: &str) -> Vec<Traced> {
        markdown_trace::trace(node, written)
    }
}
