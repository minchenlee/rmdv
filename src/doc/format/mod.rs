//! Format adapters (spec 5.3). Only code under `format/` may mention the
//! syntax of a file format.

mod markdown;
mod markdown_parse;
mod markdown_spell;
mod markdown_tokens;
mod markdown_trace;
mod markdown_write;

pub use markdown::Markdown;

use std::ops::Range;

use super::model::{CalloutBox, Container, Ids, Node, NodeId, Refs};
use super::rich::{LinkForm, MarkKind};

/// The result of parsing a file.
#[derive(Clone, Debug, Default)]
pub struct Parsed {
    /// Source before the first node (frontmatter, leading blank lines).
    pub prefix: String,
    pub nodes: Vec<Node>,
}

/// One list item a leaf is in, as `Format::relevel` sees it.
#[derive(Clone, Debug, Default)]
pub struct ItemPlace {
    /// The first leaf of the item, when the leaf is not it.
    pub head: Option<Node>,
    /// The first leaf of each other item of the list, in order.
    pub siblings: Vec<Node>,
    /// How many of `siblings` come before the leaf's item.
    pub before: usize,
}

/// What `Format::relevel` may ask about the leaves around a leaf. `d` is
/// the index in the leaf's path of a `Container::Item`.
pub struct Around<'a> {
    /// The leaf before.
    pub prev: Option<&'a Node>,
    /// The leaf is the first leaf of the item at `d`.
    pub starts: &'a dyn Fn(usize) -> bool,
    /// The item at `d` and its list (costs a pass over the document).
    pub item: &'a dyn Fn(usize) -> ItemPlace,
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
    /// A horizontal rule (thematic break).
    Rule,
    /// A fenced code block (triggered by `` ``` `` + Space).
    Code,
    /// The title of a callout, on the first line of a quote.
    Callout,
}

/// Typed syntax that turns into structure (spec 6.4). Triggers are ASCII;
/// full-width forms of the characters match too.
#[derive(Clone, Copy, Debug)]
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
    /// The whole text before the caret, on the first line of a quote, is the
    /// marker of a callout (`[!note]`).
    Callout(fn(&str) -> Option<CalloutBox>),
    /// `[text](url)`, with the `)` just typed.
    Link,
    /// Syntax that shows as other text (`[[Note]]`, `:smile:`), found in a
    /// text by the format with its last character just typed, at the caret.
    /// The last argument holds the link definitions of the file.
    Token(fn(&str, usize, Option<&Refs>) -> Option<Typed>),
}

/// A piece of typed syntax and what it turns into.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Typed {
    /// Byte where it starts.
    pub start: usize,
    pub text: String,
    pub link: Option<String>,
    pub form: Option<LinkForm>,
    /// The source of a formula (`Marks::math`).
    pub math: Option<String>,
}

/// A file format: parse, write dirty nodes, keep separators, and the input
/// rules that type its syntax.
pub trait Format: Send + Sync + std::fmt::Debug {
    /// Splits the source into a prefix and leaves. `prefix + Σ(raw + gap)`
    /// is the source again, byte for byte. Ids come from `ids`.
    fn parse(&self, source: &str, ids: &mut Ids) -> Parsed;

    /// Parses `source` as blocks inside a document, not as a whole file:
    /// no frontmatter is read. `prefix` holds only what comes before the
    /// first leaf (blank lines).
    fn parse_fragment(&self, source: &str, ids: &mut Ids) -> Parsed {
        self.parse(source, ids)
    }

    /// The text of a paragraph is nothing but notes to draw in its place.
    fn only_embeds(&self, _rich: &crate::doc::Rich) -> bool {
        false
    }

    /// The link definitions that `source`, a whole file, holds.
    fn refs(&self, _source: &str) -> Refs {
        Refs::default()
    }

    /// The TeX of a formula (`Marks::math`).
    fn formula_tex<'a>(&self, source: &'a str) -> &'a str {
        source
    }

    /// The formula `was` with other TeX, and how it shows. `None`: a line of
    /// text cannot hold it.
    fn formula_with(&self, _was: &str, _tex: &str) -> Option<(String, String)> {
        None
    }

    /// The source of a node whose `dirty` is true, including its own line
    /// end when its `raw` had one (a new node always has one). Uses
    /// `node.syntax` where it fits the node's role and path, else defaults.
    fn write_node(&self, node: &Node) -> String;

    /// The least gap that must follow `a` when `b` comes next, so the two
    /// are not joined on the next parse.
    fn separator(&self, a: &Node, b: &Node) -> String;

    /// The gap holds a blank line: between two leaves of one list it makes
    /// the list loose (see `Document::retighten`).
    fn has_blank_line(&self, gap: &str) -> bool;

    /// The gap holds no text of its own (only blank lines and container
    /// markers), so an edit may rewrite it.
    fn blank_gap(&self, gap: &str) -> bool;

    /// A line right after `a` can join it (paragraph text, a lazy item
    /// line). A heading ends at its line, so text in its gap is safe.
    fn continues(&self, a: &Node) -> bool;

    /// `node` starts a block of its own right after a line of text, with no
    /// blank line between them, where other text of its role would not.
    fn interrupts(&self, _node: &Node) -> bool {
        false
    }

    /// `a` and `b`, with nothing between them, are read as these two leaves.
    /// Asked for the title of a callout and the leaf after it, which can be
    /// lines of one paragraph.
    fn reads_apart(&self, _a: &Node, _b: &Node) -> bool {
        true
    }

    /// `a` and `b` are items of two lists that a parse would read as one,
    /// whatever gap is between them.
    fn lists_join(&self, a: &Node, b: &Node) -> bool;

    /// Gives `item` a list marker that does not join the lists of `avoid`.
    /// A clean item stays clean: only its marker changes in `raw`.
    fn relabel(&self, item: &mut Node, avoid: &[&Node]);

    /// Rewrites the first leaf of a document when it and a later line
    /// would be read as frontmatter (`---` and `---`). `rest`: the text of
    /// the leaves after it.
    fn guard_opening(&self, first: &mut Node, rest: &mut dyn Iterator<Item = &str>);

    /// Brings the recorded prefixes of a dirty text leaf in line with its
    /// path and place after a structural edit: a new item gets a marker
    /// like its siblings' (an ordered one the number after the item
    /// before), a leaf that no longer starts its item gets the item's
    /// indentation. Prefixes that still fit are kept.
    fn relevel(&self, node: &mut Node, around: &Around<'_>);

    /// Gives `node` a form that the list item `prev` is in will not swallow
    /// as a part of it: less indentation, or a fence for indented code.
    /// `true`: it changed.
    fn avoid_list_swallow(&self, prev: &Node, node: &mut Node) -> bool;

    /// The same for the lines of a text leaf, after `respell`.
    fn fit_indent(&self, prev: &Node, node: &mut Node);

    /// Makes the text of a leaf one its block can hold (a heading is one
    /// line).
    fn fit_text(&self, _node: &mut Node) {}

    /// Works out how the text of the dirty text leaf `node` is written,
    /// from the leaves of `old` it came from, so that `write_node` keeps
    /// the author's spelling of all that the edit did not touch.
    fn respell(&self, _node: &mut Node, _old: &[&Node]) {}

    fn input_rules(&self) -> &[InputRule];

    /// The start number of the ordered list at depth `d` of `first`'s path
    /// (`path[d]` is an item of it), read from how `first`, the first leaf
    /// of the list, was written. `None`: not written, use 1.
    fn list_start(&self, first: &Node, d: usize) -> Option<u64>;

    /// If `node` is an opaque code block (fenced or indented), returns its
    /// logical code lines with container prefixes and fence/indent stripped.
    fn code_lines(&self, _node: &Node) -> Option<Vec<String>> {
        None
    }

    /// Builds a fenced code `Opaque` node from `lines` in `path`.
    fn make_code(
        &self,
        _id: NodeId,
        _lines: &[String],
        _path: Vec<Container>,
        _crlf: bool,
        _no_eol: bool,
    ) -> Option<Node> {
        None
    }

    /// Builds a thematic-break (`Rule`) `Opaque` node in `path`.
    fn make_rule(
        &self,
        _id: NodeId,
        _path: Vec<Container>,
        _crlf: bool,
        _no_eol: bool,
    ) -> Option<Node> {
        None
    }

    /// Plain text representation of a non-text (`Opaque`) node with any
    /// format markers (fences, container prefixes) stripped.
    fn opaque_plain(&self, node: &Node) -> String {
        node.raw.trim_end().to_string()
    }

    /// `written`, the text of `node`, without its container prefixes:
    /// the source a block editor shows (see `Document::block_source`).
    fn block_source(&self, _node: &Node, written: &str) -> String {
        written.trim_end_matches(['\r', '\n']).to_string()
    }

    /// Sets the item start marker at `item_depth` to ordered number `num` and
    /// marks the node dirty so display numbering stays intact when item 0 changes.
    fn set_list_number(&self, _node: &mut Node, _item_depth: usize, _num: u64) {}

    /// Where the text of `node` is in `written`, the text the node is
    /// written as: one entry for a text or code leaf, one per cell (row by
    /// row, the header first) for a table. Empty when it is not known.
    fn trace(&self, _node: &Node, _written: &str) -> Vec<Traced> {
        Vec::new()
    }
}

/// Where the characters of a text are in what a node is written as.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Traced {
    /// Where the first character is, or would be written.
    pub start: usize,
    /// Each character: its byte in the text and its range as written.
    pub chars: Vec<(usize, Range<usize>)>,
    /// Bytes of the text.
    pub len: usize,
}

impl Traced {
    /// The written offset of a caret at `byte` of the text: behind the
    /// character before it, so typing goes on in that character's style.
    pub fn written_at(&self, byte: usize) -> usize {
        let k = self.chars.partition_point(|c| c.0 < byte);
        match k.checked_sub(1) {
            Some(before) => self.chars[before].1.end,
            None => self.chars.first().map_or(self.start, |c| c.1.start),
        }
    }

    /// The written offset where the character at `byte` of the text starts,
    /// for the start of a selection.
    pub fn starts_at(&self, byte: usize) -> usize {
        let k = self.chars.partition_point(|c| c.0 < byte);
        self.chars
            .get(k)
            .map_or_else(|| self.written_at(byte), |c| c.1.start)
    }

    /// The byte of the text a caret at written offset `at` stands at: in
    /// front of the first character that ends after it.
    pub fn text_at(&self, at: usize) -> usize {
        let k = self.chars.partition_point(|c| c.1.end <= at);
        self.chars.get(k).map_or(self.len, |c| c.0)
    }
}
