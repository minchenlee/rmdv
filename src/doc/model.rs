//! Nodes of the document model. No format syntax lives here except the
//! recorded `Syntax`, which only format adapters read.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::Arc;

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

/// Kind of a rendered diagram or display math block.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub enum DiagramKind {
    Mermaid,
    Dot,
    Math,
}

/// Column alignment in a GFM table.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Hash)]
pub enum Alignment {
    #[default]
    None,
    Left,
    Center,
    Right,
}

/// Coordinates of a cell inside `Kind::Table`: `row == 0` is the header row;
/// `row >= 1` indexes body row `row - 1`.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug, Hash)]
pub struct CellPos {
    pub row: usize,
    pub col: usize,
}

/// Selection (or collapsed caret when `anchor == head`) inside one table cell.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub struct TableSelection {
    pub node: NodeId,
    pub cell: CellPos,
    pub anchor: usize,
    pub head: usize,
}

impl TableSelection {
    pub fn caret(node: NodeId, cell: CellPos, byte: usize) -> Self {
        Self {
            node,
            cell,
            anchor: byte,
            head: byte,
        }
    }

    pub fn is_collapsed(&self) -> bool {
        self.anchor == self.head
    }
}

/// A parsed/editable GFM table. Each cell holds inline `Rich` text.
#[derive(Clone, PartialEq, Eq, Debug, Default, Hash)]
pub struct Table {
    pub align: Vec<Alignment>,
    pub head: Vec<Rich>,
    pub rows: Vec<Vec<Rich>>,
}

impl Table {
    /// Number of columns.
    pub fn cols(&self) -> usize {
        self.head.len()
    }

    /// Total row count including the header row (`1 + self.rows.len()`).
    pub fn row_count(&self) -> usize {
        1 + self.rows.len()
    }

    /// Returns a reference to the cell at `pos` (`row == 0` is the header).
    pub fn cell(&self, pos: CellPos) -> Option<&Rich> {
        if pos.row == 0 {
            self.head.get(pos.col)
        } else {
            self.rows.get(pos.row - 1).and_then(|r| r.get(pos.col))
        }
    }

    /// Returns a mutable reference to the cell at `pos` (`row == 0` is the header).
    pub fn cell_mut(&mut self, pos: CellPos) -> Option<&mut Rich> {
        if pos.row == 0 {
            self.head.get_mut(pos.col)
        } else {
            self.rows
                .get_mut(pos.row - 1)
                .and_then(|r| r.get_mut(pos.col))
        }
    }
}

/// Timestamp used to name pasted image assets (`image-YYYYMMDD-HHMMSS.png`).
#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub struct ImageTimestamp {
    pub year: i32,
    pub month: u8,
    pub day: u8,
    pub hour: u8,
    pub minute: u8,
    pub second: u8,
}

/// How a file added to a document is linked.
#[derive(Clone, PartialEq, Eq, Debug, Hash)]
pub struct LinkedFile {
    /// Markdown link URL (relative path with forward slashes).
    pub url: String,
    /// Destination under `assets/` when the file sits outside the
    /// document's directory tree and needs to be copied by the app layer.
    pub copy_to: Option<PathBuf>,
}

/// What a leaf is. Code, tables, standalone images, diagrams/math and thematic
/// rules have their own editable variants; unsupported constructs fall back to
/// `Opaque` per leaf (D10).
#[derive(Clone, PartialEq, Eq, Debug, Hash)]
pub enum Kind {
    Text {
        role: Role,
        rich: Rich,
    },
    Code {
        lang: String,
        text: String,
    },
    Table(Table),
    Image {
        url: String,
        alt: String,
        title: String,
        link: Option<String>,
    },
    Diagram {
        kind: DiagramKind,
        source: String,
    },
    Rule,
    /// Written back from `raw` always; edited only as source (D10).
    Opaque,
}

/// Recorded raw Markdown lines and per-row dirty flags for `Kind::Table`, so
/// editing one cell only rewrites that row (delimiter row is rewritten only
/// when columns are inserted or deleted).
#[derive(Clone, PartialEq, Eq, Debug, Default, Hash)]
pub struct TableSyntax {
    /// Each line as written: container prefixes, the row, and the line's
    /// own line end (none on the table's last line). A clean line is
    /// written back as is while `levels` still fit the node.
    pub head_line: String,
    pub head_dirty: bool,
    pub delim_line: String,
    pub delim_dirty: bool,
    pub body_lines: Vec<(String, bool)>,
    /// The node's container prefixes when the lines were read.
    pub levels: Vec<Prefix>,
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
    /// Opening fence characters (for example `"```"`, `"~~~~"`) for fenced code
    /// or diagram blocks.
    pub fence: String,
    /// Leading spaces (up to 3) before an opening fence or rule.
    pub fence_indent: String,
    /// Whitespace between fence and info string (`" "` or `""`).
    pub fence_ws: String,
    /// Parsed as a 4-space indented code block rather than fenced.
    pub indented: bool,
    /// Parsed as a zero-line empty fenced code block (` ```\n``` `).
    pub code_empty_fence: bool,
    /// Recorded original info string for a `Kind::Diagram` fenced block (for example
    /// `"graphviz"` vs `"dot"`).
    pub diagram_info: String,
    /// Original marker line for a `Kind::Rule` (`"***"`, `"___"`, `"---"`).
    pub rule_marker: String,
    /// Recorded table source lines and per-row dirty state.
    pub table: Option<TableSyntax>,
    /// Line ends are `\r\n`.
    pub crlf: bool,
    /// The node has no line end of its own (the last line of a file
    /// without a final newline).
    pub no_eol: bool,
    /// The task box of a task item, on the first leaf of the item only.
    pub task: Option<TaskBox>,
    /// The leaf is the title of a callout: the first leaf of a quote, which
    /// starts with `[!note]`. The rest of the quote is the callout's text.
    pub callout: Option<CalloutBox>,
    /// How each container of `Node::path` prefixes the node's lines, one
    /// entry per container (empty strings for a list). Empty when not
    /// recorded: the writer then uses `opener`, `indent` and defaults.
    /// `Format::relevel` brings it in line with the path after a
    /// structural edit.
    pub levels: Vec<Prefix>,
    /// The text as it is written, set by `Format::respell` on an edited
    /// text leaf.
    pub spelling: Option<Arc<Spelling>>,
    /// The link definitions of the file, for text that can hold links.
    pub refs: Option<Arc<Refs>>,
}

/// The link reference definitions of a file (`[label]: url "title"`), by
/// label. The first one of a label counts.
#[derive(Clone, PartialEq, Eq, Debug, Default, Hash)]
pub struct Refs(BTreeMap<String, RefTarget>);

/// Where a definition points.
#[derive(Clone, PartialEq, Eq, Debug, Hash)]
pub struct RefTarget {
    pub url: Arc<str>,
    pub title: String,
}

impl Refs {
    /// Labels match in any case and with any blanks between their words.
    fn key(label: &str) -> String {
        let words: Vec<&str> = label.split_whitespace().collect();
        words.join(" ").to_uppercase().to_lowercase()
    }

    pub fn get(&self, label: &str) -> Option<&RefTarget> {
        self.0.get(&Refs::key(label))
    }

    pub fn add(&mut self, label: &str, target: RefTarget) {
        self.0.entry(Refs::key(label)).or_insert(target);
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// These definitions and those of `more` with other labels.
    pub fn with(&self, more: &Refs) -> Refs {
        let mut all = self.0.clone();
        for (label, target) in &more.0 {
            all.entry(label.clone()).or_insert_with(|| target.clone());
        }
        Refs(all)
    }
}

/// The source of a text leaf that was edited, so the next edit changes
/// only what it touches (see `Format::respell`).
#[derive(Clone, PartialEq, Eq, Debug, Hash)]
pub struct Spelling {
    /// The text `source` is for. Any other text makes the entry stale.
    pub rich: Rich,
    /// The source of the text alone: no container prefixes, task box or
    /// heading marker; lines joined by `\n`.
    pub source: String,
    /// `source` was written here, not read from the file: nobody chose its
    /// escapes, so an edit may take them back.
    pub own: bool,
    /// The spelling read from the file that this one came from by edits.
    pub author: Option<Arc<Spelling>>,
    pub heads: Option<Arc<Heads>>,
}

/// What stood before the text on each line of a leaf when it was read.
#[derive(Clone, PartialEq, Eq, Debug, Hash)]
pub struct Heads {
    /// The lines fit while these are still true of the leaf.
    pub levels: Vec<Prefix>,
    pub task: Option<TaskBox>,
    pub callout: Option<CalloutBox>,
    pub role: Role,
    pub setext: bool,
    pub lines: Vec<String>,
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

/// The marker of a callout (`[!note]`) before its title.
#[derive(Clone, PartialEq, Eq, Debug, Default, Hash)]
pub struct CalloutBox {
    /// In lower case: `"note"`.
    pub kind: String,
    /// The marker as written, with the whitespace after it (`"[!NOTE] "`).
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
            _ => None,
        }
    }

    pub fn role(&self) -> Option<Role> {
        match &self.kind {
            Kind::Text { role, .. } => Some(*role),
            _ => None,
        }
    }

    pub fn code(&self) -> Option<(&str, &str)> {
        match &self.kind {
            Kind::Code { lang, text } => Some((lang.as_str(), text.as_str())),
            _ => None,
        }
    }

    pub fn table(&self) -> Option<&Table> {
        match &self.kind {
            Kind::Table(table) => Some(table),
            _ => None,
        }
    }

    pub fn image(&self) -> Option<(&str, &str, &str, Option<&str>)> {
        match &self.kind {
            Kind::Image {
                url,
                alt,
                title,
                link,
            } => Some((url.as_str(), alt.as_str(), title.as_str(), link.as_deref())),
            _ => None,
        }
    }

    pub fn diagram(&self) -> Option<(DiagramKind, &str)> {
        match &self.kind {
            Kind::Diagram { kind, source } => Some((*kind, source.as_str())),
            _ => None,
        }
    }

    pub fn is_text(&self) -> bool {
        matches!(self.kind, Kind::Text { .. })
    }

    pub fn is_rule(&self) -> bool {
        matches!(self.kind, Kind::Rule)
    }

    pub fn is_opaque(&self) -> bool {
        matches!(self.kind, Kind::Opaque)
    }

    /// `Some(checked)` when the leaf is the first leaf of a task item.
    pub fn task(&self) -> Option<bool> {
        self.syntax.task.as_ref().map(|t| t.checked)
    }

    /// The kind of callout (`"note"`) the leaf is the title of.
    pub fn callout(&self) -> Option<&str> {
        self.syntax.callout.as_ref().map(|c| c.kind.as_str())
    }

    /// A text leaf that shows nothing: no text and no callout marker.
    pub fn is_blank_text(&self) -> bool {
        self.syntax.callout.is_none() && self.rich().is_some_and(Rich::is_blank)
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
        let rich_weight = |r: &Rich| r.len() * 2 + r.runs().count() * 48;
        let extra = match &self.kind {
            Kind::Text { rich, .. } => rich_weight(rich),
            Kind::Code { lang, text } => lang.len() + text.len(),
            Kind::Table(t) => t
                .head
                .iter()
                .chain(t.rows.iter().flat_map(|r| r.iter()))
                .map(rich_weight)
                .sum(),
            Kind::Image {
                url,
                alt,
                title,
                link,
            } => url.len() + alt.len() + title.len() + link.as_ref().map_or(0, String::len),
            Kind::Diagram { source, .. } => source.len(),
            Kind::Rule | Kind::Opaque => 0,
        };
        let spelling = self
            .syntax
            .spelling
            .as_ref()
            .map_or(0, |s| s.source.len() + rich_weight(&s.rich));
        spelling + std::mem::size_of::<Node>() + self.raw.len() + self.gap.len() + extra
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
