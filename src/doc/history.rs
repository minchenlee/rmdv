//! Undo and redo (spec 6.6).

use std::time::{Duration, Instant};

use super::transaction::{EditKind, Transaction};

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
    /// Typing may no longer merge into this entry.
    pub(crate) sealed: bool,
}

impl Entry {
    fn weight(&self) -> usize {
        let w = |t: &Transaction| t.nodes.iter().map(|n| n.weight()).sum::<usize>();
        w(&self.redo) + w(&self.undo) + 64
    }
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
        History {
            done: Vec::new(),
            undone: Vec::new(),
            version: 0,
            next_version: 1,
            saved: 0,
            cap,
        }
    }

    /// Records an applied transaction. Merges it into the last entry when
    /// both are typing in the same single node, the caret did not move in
    /// between, less than `MERGE_WINDOW` passed, and the last entry is not
    /// the saved point.
    pub(crate) fn record(&mut self, redo: Transaction, undo: Transaction, now: Instant) {
        self.undone.clear();
        if let Some(last) = self.done.last_mut() {
            let mergeable = !last.sealed
                && redo.kind == EditKind::Typing
                && last.redo.kind == EditKind::Typing
                && last.after_version == self.version
                && self.saved != self.version
                && now.duration_since(last.at) < MERGE_WINDOW
                && redo.range.len() == 1
                && redo.nodes.len() == 1
                && last.redo.nodes.len() == 1
                && last.redo.range.start == redo.range.start
                && last.redo.nodes[0].id == redo.nodes[0].id
                && last.redo.after == redo.before
                && last.redo.after_table == redo.before_table;
            if mergeable {
                last.redo.nodes = redo.nodes;
                last.redo.after = redo.after;
                last.redo.after_table = redo.after_table;
                last.at = now;
                last.after_version = self.next_version;
                self.version = self.next_version;
                self.next_version += 1;
                return;
            }
        }
        let entry = Entry {
            redo,
            undo,
            at: now,
            before_version: self.version,
            after_version: self.next_version,
            sealed: false,
        };
        self.version = self.next_version;
        self.next_version += 1;
        self.done.push(entry);
        self.trim();
    }

    /// Drops the oldest entries until the snapshots fit the cap. The
    /// newest entry is always kept.
    fn trim(&mut self) {
        let mut total = self.bytes();
        let mut drop = 0;
        while total > self.cap && drop + 1 < self.done.len() {
            total -= self.done[drop].weight();
            drop += 1;
        }
        self.done.drain(..drop);
    }

    /// Ends typing merge: the next transaction starts a new entry.
    pub(crate) fn seal(&mut self) {
        if let Some(last) = self.done.last_mut() {
            last.sealed = true;
        }
    }

    pub(crate) fn pop_undo(&mut self) -> Option<Transaction> {
        let mut entry = self.done.pop()?;
        entry.sealed = true;
        self.version = entry.before_version;
        let tx = entry.undo.clone();
        self.undone.push(entry);
        Some(tx)
    }

    pub(crate) fn pop_redo(&mut self) -> Option<Transaction> {
        let entry = self.undone.pop()?;
        self.version = entry.after_version;
        let tx = entry.redo.clone();
        self.done.push(entry);
        Some(tx)
    }

    pub(crate) fn mark_saved(&mut self) {
        self.saved = self.version;
    }

    /// Forgets every entry; the current state becomes the saved point.
    pub(crate) fn clear(&mut self) {
        self.done.clear();
        self.undone.clear();
        self.saved = self.version;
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
        self.done
            .iter()
            .chain(&self.undone)
            .map(Entry::weight)
            .sum()
    }
}
