//! The Markdown format adapter.

use super::{markdown_parse as parse, markdown_write as write};
use super::{Around, Format, InputRule, Parsed};
use crate::doc::model::{Container, Ids, Node, NodeId};

/// CommonMark plus the reader's extensions (tables, strikethrough, task
/// lists, math), without smart punctuation.
#[derive(Clone, Copy, Debug, Default)]
pub struct Markdown;

impl Format for Markdown {
    fn parse(&self, source: &str, ids: &mut Ids) -> Parsed {
        parse::parse(source, ids)
    }

    fn parse_fragment(&self, source: &str, ids: &mut Ids) -> Parsed {
        parse::parse_fragment(source, ids)
    }

    fn write_node(&self, node: &Node) -> String {
        write::write_node(node)
    }

    fn separator(&self, a: &Node, b: &Node) -> String {
        write::separator(a, b)
    }

    fn has_blank_line(&self, gap: &str) -> bool {
        write::has_blank_line(gap)
    }

    fn blank_gap(&self, gap: &str) -> bool {
        write::blank_gap(gap)
    }

    fn continues(&self, a: &Node) -> bool {
        write::continues(a)
    }

    fn lists_join(&self, a: &Node, b: &Node) -> bool {
        write::lists_join(a, b)
    }

    fn relabel(&self, item: &mut Node, avoid: &[&Node]) {
        write::relabel(item, avoid)
    }

    fn relevel(&self, node: &mut Node, around: &Around<'_>) {
        write::relevel(node, around)
    }

    fn avoid_list_swallow(&self, prev: &Node, node: &mut Node) {
        write::avoid_list_swallow(prev, node)
    }

    fn input_rules(&self) -> &[InputRule] {
        write::INPUT_RULES
    }

    fn list_start(&self, first: &Node, d: usize) -> Option<u64> {
        write::list_start(first, d)
    }

    fn code_lines(&self, node: &Node) -> Option<Vec<String>> {
        write::code_lines(node)
    }

    fn make_code(
        &self,
        id: NodeId,
        lines: &[String],
        path: Vec<Container>,
        crlf: bool,
        no_eol: bool,
    ) -> Option<Node> {
        Some(write::make_code(id, lines, path, crlf, no_eol))
    }

    fn make_rule(
        &self,
        id: NodeId,
        path: Vec<Container>,
        crlf: bool,
        no_eol: bool,
    ) -> Option<Node> {
        Some(write::make_rule(id, path, crlf, no_eol))
    }

    fn opaque_plain(&self, node: &Node) -> String {
        write::opaque_plain(node)
    }

    fn block_source(&self, node: &Node, written: &str) -> String {
        write::strip_prefixed_lines(node, written)
    }

    fn set_list_number(&self, node: &mut Node, item_depth: usize, num: u64) {
        write::set_list_number(node, item_depth, num);
    }
}
