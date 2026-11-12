//! Nodes of the document model. No format syntax lives here except the
//! recorded `Syntax`, which only format adapters read.

use super::rich::Rich;

/// Identity of a leaf node. Handed out by a counter; never derived from
/// content, so an edit or an insert changes no other id (spec 4.2).
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub struct NodeId(pub(crate) u64);

impl NodeId {
    pub fn get(self) -> u64 {
        self.0
    }
}

/// Hands out node ids and container keys. One counter for both.
#[derive(Clone, Debug, Default)]
pub struct Ids {
    next: u64,
}

impl Ids {
    pub fn node(&mut self) -> NodeId {
        self.next += 1;
        NodeId(self.next)
    }

    pub fn key(&mut self) -> u64 {
        self.next += 1;
        self.next
    }
}

/// A container a leaf sits in, outermost first in `Node::path`. Two leaves
/// are in the same container when the keys are equal.
#[derive(Clone, PartialEq, Eq, Debug, Hash)]
pub enum Container {
    Quote {
        key: u64,
    },
    List {
        key: u64,
        ordered: bool,
        tight: bool,
    },
    Item {
        key: u64,
    },
}

impl Container {
    pub fn key(&self) -> u64 {
        match self {
            Container::Quote { key } | Container::List { key, .. } | Container::Item { key } => {
                *key
            }
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub enum Role {
    Paragraph,
    /// 1..=6
    Heading(u8),
}

/// What a leaf is. M1 parses paragraphs, headings and flat bullet items as
/// `Text`; everything else is `Opaque` and shown by the reader. Code,
/// tables, images, diagrams and rules get their own variants in M4.
#[derive(Clone, PartialEq, Eq, Debug, Hash)]
pub enum Kind {
    Text {
        role: Role,
        rich: Rich,
    },
    /// Written back from `raw` always; edited only as source (D10).
    Opaque,
}

/// How a node was written in the source, so a rewritten node keeps the
/// author's syntax (D8). Only format adapters interpret these strings.
#[derive(Clone, PartialEq, Eq, Debug, Default, Hash)]
pub struct Syntax {
    /// Text before the content on the first line: `"## "`, `"- "`, `"*\t"`.
    pub opener: String,
    /// Prefix of a continuation line (for a list item, spaces as wide as
    /// the marker).
    pub indent: String,
    /// ATX closing sequence (`" ##"`) or, for a setext heading, the
    /// underline line without its line end (`"====="`).
    pub closer: String,
    pub setext: bool,
    /// Line ends are `\r\n`.
    pub crlf: bool,
    /// The node has no line end of its own (the last line of a file
    /// without a final newline).
    pub no_eol: bool,
}

/// A leaf of the document. The document is a flat list of leaves; nesting
/// is the `path`.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Node {
    pub(crate) id: NodeId,
    pub(crate) path: Vec<Container>,
    pub(crate) kind: Kind,
    /// Source slice, including at most its own line end. Written back while
    /// `dirty` is false.
    pub(crate) raw: String,
    /// Source between this node and the next one (blank lines and anything
    /// the format does not turn into nodes).
    pub(crate) gap: String,
    pub(crate) dirty: bool,
    pub(crate) syntax: Syntax,
}

impl Node {
    pub fn id(&self) -> NodeId {
        self.id
    }

    pub fn path(&self) -> &[Container] {
        &self.path
    }

    pub fn kind(&self) -> &Kind {
        &self.kind
    }

    pub fn raw(&self) -> &str {
        &self.raw
    }

    pub fn gap(&self) -> &str {
        &self.gap
    }

    pub fn dirty(&self) -> bool {
        self.dirty
    }

    pub fn syntax(&self) -> &Syntax {
        &self.syntax
    }

    /// The text of a text node.
    pub fn rich(&self) -> Option<&Rich> {
        match &self.kind {
            Kind::Text { rich, .. } => Some(rich),
            Kind::Opaque => None,
        }
    }

    pub fn role(&self) -> Option<Role> {
        match &self.kind {
            Kind::Text { role, .. } => Some(*role),
            Kind::Opaque => None,
        }
    }

    pub fn is_text(&self) -> bool {
        matches!(self.kind, Kind::Text { .. })
    }

    /// True when the leaf is inside a list item.
    pub fn is_item(&self) -> bool {
        self.path
            .iter()
            .any(|c| matches!(c, Container::Item { .. }))
    }

    /// Bytes this node holds; used for the history cap.
    pub fn weight(&self) -> usize {
        let rich = match &self.kind {
            Kind::Text { rich, .. } => rich.len() * 2 + rich.runs().count() * 48,
            Kind::Opaque => 0,
        };
        std::mem::size_of::<Node>() + self.raw.len() + self.gap.len() + rich
    }
}

/// A caret position: a byte offset in the text of a text node.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug, Hash)]
pub struct Pos {
    pub node: NodeId,
    pub byte: usize,
}

/// Anchor and head; collapsed when equal.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub struct Selection {
    pub anchor: Pos,
    pub head: Pos,
}

impl Selection {
    pub fn caret(pos: Pos) -> Self {
        Selection {
            anchor: pos,
            head: pos,
        }
    }

    pub fn is_collapsed(&self) -> bool {
        self.anchor == self.head
    }
}
