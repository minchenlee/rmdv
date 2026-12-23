//! The one shape of every mutation (spec 4.1).

use std::ops::Range;

use super::model::{Node, NodeId, Selection, TableSelection};

/// What kind of edit a transaction is. Consecutive `Typing` in one node
/// merges into one history entry (spec 6.6); a change of kind ends it.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub enum EditKind {
    Typing,
    Delete,
    /// Split, merge, role or container change.
    Structure,
    /// Mark toggle.
    Format,
    /// A conversion by an input rule; its own entry so one undo restores
    /// the typed characters.
    InputRule,
    Other,
}

/// Replace the nodes at indexes `range` with `nodes`, and move the
/// selection from `before` to `after`.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Transaction {
    pub range: Range<usize>,
    pub nodes: Vec<Node>,
    pub before: Option<Selection>,
    pub after: Option<Selection>,
    pub before_table: Option<TableSelection>,
    pub after_table: Option<TableSelection>,
    pub kind: EditKind,
    /// The new text before the first node, when it changes (pasted
    /// frontmatter).
    pub prefix: Option<String>,
}

/// What a transaction, undo or redo changed, for derived views.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Change {
    /// Indexes, in the document after the change, of the nodes written.
    pub range: Range<usize>,
    /// Ids that are no longer in the document.
    pub removed: Vec<NodeId>,
    /// Ids of the nodes in `range`.
    pub inserted: Vec<NodeId>,
}
