//! Format adapters (spec 5.3). Only code under `format/` may mention the
//! syntax of a file format.

mod markdown;
mod markdown_parse;
mod markdown_write;

pub use markdown::Markdown;

use super::model::{Ids, Node};
use super::rich::MarkKind;

/// The result of parsing a file.
#[derive(Clone, Debug, Default)]
pub struct Parsed {
    /// Source before the first node (frontmatter, leading blank lines).
    pub prefix: String,
    pub nodes: Vec<Node>,
}

/// The block a block input rule turns a paragraph into.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub enum BlockChange {
    Heading(u8),
    Bullet,
    /// An ordered list item.
    Ordered,
    /// A task item (unchecked), in a bullet list.
    Task,
    /// A paragraph in a block quote (one more level).
    Quote,
}

/// Typed syntax that turns into structure (spec 6.4). Triggers are ASCII;
/// full-width forms of the characters match too.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub enum InputRule {
    /// The whole text before the caret of a plain paragraph equals
    /// `trigger` (the trigger ends with the character just typed).
    Block {
        trigger: &'static str,
        to: BlockChange,
    },
    /// `open` text `close`, with the last character of `close` just typed.
    Inline {
        open: &'static str,
        close: &'static str,
        mark: MarkKind,
    },
    /// `[text](url)`, with the `)` just typed.
    Link,
}

/// A file format: parse, write dirty nodes, keep separators, and the input
/// rules that type its syntax.
pub trait Format: Send + Sync + std::fmt::Debug {
    /// Splits the source into a prefix and leaves. `prefix + Σ(raw + gap)`
    /// is the source again, byte for byte. Ids come from `ids`.
    fn parse(&self, source: &str, ids: &mut Ids) -> Parsed;

    /// The source of a node whose `dirty` is true, including its own line
    /// end when its `raw` had one (a new node always has one). Uses
    /// `node.syntax` where it fits the node's role and path, else defaults.
    fn write_node(&self, node: &Node) -> String;

    /// The least gap that must follow `a` when `b` comes next, so the two
    /// are not joined on the next parse.
    fn separator(&self, a: &Node, b: &Node) -> &'static str;

    /// A line right after `a` can join it (paragraph text, a lazy item
    /// line). A heading ends at its line, so text in its gap is safe.
    fn continues(&self, a: &Node) -> bool;

    /// `a` and `b` are items of two lists that a parse would read as one,
    /// whatever gap is between them.
    fn lists_join(&self, a: &Node, b: &Node) -> bool;

    /// Gives `item` a list marker that does not join the lists of `avoid`.
    /// A clean item stays clean: only its marker changes in `raw`.
    fn relabel(&self, item: &mut Node, avoid: &[&Node]);

    fn input_rules(&self) -> &[InputRule];

    /// The start number of the ordered list at depth `d` of `first`'s path
    /// (`path[d]` is an item of it), read from how `first`, the first leaf
    /// of the list, was written. `None`: not written, use 1.
    fn list_start(&self, first: &Node, d: usize) -> Option<u64>;
}
