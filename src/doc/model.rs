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
    /// The task box of a task item, on the first leaf of the item only.
    pub task: Option<TaskBox>,
    /// How each container of `Node::path` prefixes the node's lines, one
    /// entry per container (empty strings for a list). Empty when not
    /// recorded: the writer then uses `opener`, `indent` and defaults.
    /// `Format::relevel` brings it in line with the path after a
    /// structural edit.
    pub levels: Vec<Prefix>,
}

/// The prefix one container puts before a line of a node.
#[derive(Clone, PartialEq, Eq, Debug, Default, Hash)]
pub struct Prefix {
    /// The key of the container this prefix is for. An entry whose key is
    /// not the key of the container at its index in the path is stale.
    pub key: u64,
    /// On the node's first line: the quote marker (`"> "`), the item
    /// marker (`"1. "`, without the task box) when the node starts the
    /// item, else the item's indentation.
    pub first: String,
    /// On the node's other lines: the quote marker, or the item's
    /// indentation.
    pub cont: String,
}

/// The task box of a list item (`[ ]`, `[x]`, `[X]`).
#[derive(Clone, PartialEq, Eq, Debug, Default, Hash)]
pub struct TaskBox {
    pub checked: bool,
    /// The box as written, with the whitespace after it (`"[X] "`). A
    /// rewritten node uses it while it matches `checked`.
    pub raw: String,
}

/// How the surface labels a list item.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub enum Marker {
    Bullet,
    /// The number the item shows: the list's start plus the item's index,
    /// as CommonMark renders it (not the digits the author wrote).
    Number(u64),
}

/// The label of one list item level of a leaf (see
/// `Document::item_markers`).
#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub struct ItemMarker {
    pub marker: Marker,
    /// `Some(checked)` for a task item.
    pub task: Option<bool>,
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

    /// `Some(checked)` when the leaf is the first leaf of a task item.
    pub fn task(&self) -> Option<bool> {
        self.syntax.task.as_ref().map(|t| t.checked)
    }

    /// Number of lists the leaf is in (0 outside a list).
    pub fn list_depth(&self) -> usize {
        self.path
            .iter()
            .filter(|c| matches!(c, Container::List { .. }))
            .count()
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
