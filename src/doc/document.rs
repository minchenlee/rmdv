//! The open document: nodes, selection, history, format.

use std::ops::Range;
use std::sync::Arc;
use std::time::Instant;

use super::format::{BlockChange, Format};
use super::history::History;
use super::model::{Ids, Node, NodeId, Pos, Selection};
use super::rich::{MarkKind, Marks};
use super::transaction::{Change, Transaction};

/// A document in the model. `prefix + Σ(raw or written node + gap)` is its
/// text.
#[derive(Debug)]
pub struct Document {
    pub(crate) format: Arc<dyn Format>,
    pub(crate) prefix: String,
    pub(crate) nodes: Vec<Node>,
    pub(crate) ids: Ids,
    pub(crate) history: History,
    pub(crate) selection: Option<Selection>,
    /// Marks the next typed text gets (set by a toggle with no selection).
    pub(crate) pending: Option<Marks>,
}

impl Document {
    /// Parses `source`. Every node is clean.
    pub fn parse(source: &str, format: Arc<dyn Format>) -> Self {
        todo!()
    }

    /// The document as text: clean nodes from `raw`, dirty nodes written by
    /// the format.
    pub fn markdown(&self) -> String {
        todo!()
    }

    pub fn format(&self) -> &Arc<dyn Format> {
        &self.format
    }

    pub fn prefix(&self) -> &str {
        &self.prefix
    }

    pub fn nodes(&self) -> &[Node] {
        &self.nodes
    }

    pub fn index_of(&self, id: NodeId) -> Option<usize> {
        todo!()
    }

    pub fn node(&self, id: NodeId) -> Option<&Node> {
        self.index_of(id).map(|i| &self.nodes[i])
    }

    /// Byte offset of every node in `markdown()`, plus the total length at
    /// the end (`nodes().len() + 1` entries).
    pub fn offsets(&self) -> Vec<usize> {
        todo!()
    }

    /// Node index ranges of the top-level blocks: a run of leaves that
    /// share their outermost container, or one leaf with an empty path.
    /// The block id of a range is the id of its first leaf (spec 4.2).
    pub fn top_level_blocks(&self) -> Vec<Range<usize>> {
        todo!()
    }

    pub fn history(&self) -> &History {
        &self.history
    }

    /// The document has a change after the last save.
    pub fn is_dirty(&self) -> bool {
        self.history.is_dirty()
    }

    /// Records the current state as saved. Call after the file is written.
    pub fn mark_saved(&mut self) {
        todo!()
    }

    pub fn selection(&self) -> Option<Selection> {
        self.selection
    }

    /// Sets or clears the caret (the reading state has none, spec 6.1).
    /// A caret move ends typing merge and clears pending marks.
    pub fn set_selection(&mut self, selection: Option<Selection>) {
        todo!()
    }

    /// The selection ends in document order.
    pub fn ordered(&self, selection: Selection) -> (Pos, Pos) {
        todo!()
    }

    /// Plain text of the selection, without markers.
    pub fn selected_text(&self) -> Option<String> {
        todo!()
    }

    /// Applies a transaction and records it for undo.
    pub fn apply(&mut self, tx: Transaction) -> Change {
        self.apply_at(tx, Instant::now())
    }

    /// `apply` with an explicit time, for the typing merge rule.
    pub fn apply_at(&mut self, tx: Transaction, now: Instant) -> Change {
        todo!()
    }

    pub fn undo(&mut self) -> Option<Change> {
        todo!()
    }

    pub fn redo(&mut self) -> Option<Change> {
        todo!()
    }

    /// Replaces the content with a new parse of `source` (watcher, Zen
    /// exit). Matched nodes keep their ids (spec 4.2); the history is
    /// cleared and the new state is the saved point. The caret is kept
    /// when its node survives.
    pub fn reload(&mut self, source: &str) -> Change {
        todo!()
    }

    // ---- Editing commands. Each builds one or more transactions and
    // applies them. All take the current selection. `None`: nothing to do.

    /// Types text at the selection (replacing it), then runs the input
    /// rules on the last character.
    pub fn insert_text(&mut self, text: &str) -> Option<Change> {
        self.insert_text_at(text, Instant::now())
    }

    pub fn insert_text_at(&mut self, text: &str, now: Instant) -> Option<Change> {
        todo!()
    }

    /// Deletes the selection; with a collapsed selection, deletes from
    /// `to` (a position the surface computed, e.g. the previous grapheme)
    /// to the caret, either direction. A range that crosses nodes merges
    /// the end nodes.
    pub fn delete(&mut self, to: Option<Pos>) -> Option<Change> {
        todo!()
    }

    /// Enter: splits the node at the caret. In an empty list item, leaves
    /// the list.
    pub fn split(&mut self) -> Option<Change> {
        todo!()
    }

    /// Backspace at the start of a text node: drops the role, then the
    /// container, then merges with the previous text node.
    pub fn join_backward(&mut self) -> Option<Change> {
        todo!()
    }

    /// Delete at the end of a text node: merges the next text node in.
    pub fn join_forward(&mut self) -> Option<Change> {
        todo!()
    }

    /// Toggles a mark on the selection, or on the pending marks when the
    /// selection is collapsed.
    pub fn toggle_mark(&mut self, mark: MarkKind) -> Option<Change> {
        todo!()
    }

    /// Turns the text nodes of the selection into another block shape.
    pub fn set_block(&mut self, to: Option<BlockChange>) -> Option<Change> {
        todo!()
    }

    /// Allocates a fresh node id (for transactions built outside `doc`).
    pub fn new_id(&mut self) -> NodeId {
        self.ids.node()
    }
}
