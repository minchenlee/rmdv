//! Undo and redo (spec 6.6).

use std::time::{Duration, Instant};

use super::transaction::Transaction;

/// Typing pauses longer than this start a new entry.
pub const MERGE_WINDOW: Duration = Duration::from_secs(1);
/// Cap of the node snapshots kept; the oldest entries go first.
pub const CAP_BYTES: usize = 64 * 1024 * 1024;

/// A transaction and its inverse.
#[derive(Clone, Debug)]
pub(crate) struct Entry {
    pub(crate) redo: Transaction,
    pub(crate) undo: Transaction,
    pub(crate) at: Instant,
    /// Document versions before and after this entry.
    pub(crate) before_version: u64,
    pub(crate) after_version: u64,
}

/// Linear history with a saved point.
#[derive(Debug)]
pub struct History {
    pub(crate) done: Vec<Entry>,
    pub(crate) undone: Vec<Entry>,
    pub(crate) version: u64,
    pub(crate) next_version: u64,
    pub(crate) saved: u64,
    pub(crate) cap: usize,
}

impl Default for History {
    fn default() -> Self {
        Self::with_cap(CAP_BYTES)
    }
}

impl History {
    pub fn with_cap(cap: usize) -> Self {
        todo!()
    }

    pub fn can_undo(&self) -> bool {
        !self.done.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.undone.is_empty()
    }

    /// Number of entries that undo can reach.
    pub fn len(&self) -> usize {
        self.done.len()
    }

    pub fn is_empty(&self) -> bool {
        self.done.is_empty()
    }

    /// The state differs from the saved point.
    pub fn is_dirty(&self) -> bool {
        self.version != self.saved
    }

    /// Bytes of node snapshots held.
    pub fn bytes(&self) -> usize {
        todo!()
    }
}
