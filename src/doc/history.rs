//! Undo and redo (spec 6.6).

use std::time::{Duration, Instant};

use super::model::{Node, NodeId};
use super::transaction::{Change, EditKind, Transaction};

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
    /// Transactions held for one entry (`begin_group`).
    group: Option<Group>,
}

/// An open group: its nesting depth and the steps recorded so far.
#[derive(Debug, Default)]
struct Group {
    depth: usize,
    steps: Vec<(Transaction, Transaction, Instant)>,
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
            group: None,
        }
    }

    /// Records an applied transaction. Merges it into the last entry when
    /// both are typing in the same single node, the caret did not move in
    /// between, less than `MERGE_WINDOW` passed, and the last entry is not
    /// the saved point.
    pub(crate) fn record(&mut self, redo: Transaction, undo: Transaction, now: Instant) {
        if let Some(group) = self.group.as_mut() {
            group.steps.push((redo, undo, now));
            return;
        }
        self.undone.clear();
        if let Some(last) = self.done.last_mut() {
            let mergeable = !last.sealed
                && redo.kind == EditKind::Typing
                && last.redo.kind == EditKind::Typing
                && last.after_version == self.version
                && self.saved != self.version
                && now.duration_since(last.at) < MERGE_WINDOW
                && redo.prefix.is_none()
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
        self.push(redo, undo, now, false);
        self.trim();
    }

    /// Starts holding the transactions recorded from now on for one entry
    /// (lead decision A, review r2 #8). Groups nest: only the outer
    /// `end_group` makes the entry.
    pub(crate) fn begin_group(&mut self) {
        self.group.get_or_insert_with(Group::default).depth += 1;
    }

    pub(crate) fn in_group(&self) -> bool {
        self.group.is_some()
    }

    /// Ends a group. At the outer end the steps become one entry, made
    /// before it is recorded, so the cap trims as for any entry. A last
    /// `InputRule` step stays its own entry after it (spec 6.4). No steps:
    /// no entry, the redo stack kept. `nodes`: the document now. Returns
    /// what the steps changed, for derived views.
    pub(crate) fn end_group(&mut self, nodes: &[Node]) -> Option<Change> {
        let group = self.group.as_mut()?;
        group.depth -= 1;
        if group.depth > 0 {
            return None;
        }
        let mut steps = self.group.take()?.steps;
        if steps.is_empty() {
            return None;
        }
        // The region the steps wrote: [lo, hi) now, [lo, hi - delta) before.
        let (mut lo, mut hi, mut delta) = (usize::MAX, 0usize, 0isize);
        for (redo, _, _) in &steps {
            let (s, e, k) = (redo.range.start, redo.range.end, redo.nodes.len());
            let grow = k as isize - (e - s) as isize;
            if lo == usize::MAX {
                (lo, hi) = (s, e);
            } else {
                lo = lo.min(s);
                hi = hi.max(e);
            }
            hi = (hi as isize + grow) as usize;
            delta += grow;
        }
        let hi = hi.min(nodes.len());
        let lo = lo.min(hi);
        let mut region: Vec<Node> = nodes[lo..hi].to_vec();
        let change_ids: Vec<NodeId> = region.iter().map(|n| n.id).collect();
        let rule = (steps.len() > 1
            && steps
                .last()
                .is_some_and(|s| s.0.kind == EditKind::InputRule))
        .then(|| steps.pop())
        .flatten();
        // Undo the steps on the region, newest first.
        // A step outside the region (the nodes changed beside the steps)
        // makes no composite: the steps stay their own entries.
        let undo_on = |region: &mut Vec<Node>, undo: &Transaction| -> bool {
            let ok = undo.range.start >= lo && undo.range.end - lo <= region.len();
            if ok {
                let r = undo.range.start - lo..undo.range.end - lo;
                region.splice(r, undo.nodes.iter().cloned());
            }
            ok
        };
        let mut ok = true;
        if let Some((_, undo, _)) = &rule {
            ok &= undo_on(&mut region, undo);
        }
        let before_rule = region.clone();
        for (_, undo, _) in steps.iter().rev() {
            ok = ok && undo_on(&mut region, undo);
        }
        ok &= region.len() as isize == (hi - lo) as isize - delta;
        if !ok {
            self.undone.clear();
            for (redo, undo, at) in steps.into_iter().chain(rule) {
                self.push(redo, undo, at, true);
            }
            self.trim();
            return None;
        }
        let removed = region
            .iter()
            .map(|n| n.id)
            .filter(|id| !change_ids.contains(id))
            .collect();
        let change = Change {
            range: lo..hi,
            removed,
            inserted: change_ids,
        };
        self.undone.clear();
        if steps.len() == 1 {
            let (redo, undo, at) = steps.pop()?;
            self.push(redo, undo, at, false);
        } else {
            let (first, last) = (&steps[0], &steps[steps.len() - 1]);
            let kind = if steps.iter().all(|s| s.0.kind == first.0.kind) {
                first.0.kind
            } else {
                EditKind::Other
            };
            let redo = Transaction {
                range: lo..lo + region.len(),
                nodes: before_rule.clone(),
                before: first.0.before,
                after: last.0.after,
                before_table: first.0.before_table,
                after_table: last.0.after_table,
                kind,
                prefix: steps.iter().rev().find_map(|s| s.0.prefix.clone()),
            };
            let undo = Transaction {
                range: lo..lo + before_rule.len(),
                nodes: region,
                before: last.0.after,
                after: first.0.before,
                before_table: last.0.after_table,
                after_table: first.0.before_table,
                kind,
                prefix: steps.iter().find_map(|s| s.1.prefix.clone()),
            };
            let at = last.2;
            self.push(redo, undo, at, true);
        }
        if let Some((redo, undo, at)) = rule {
            self.push(redo, undo, at, false);
        }
        self.trim();
        Some(change)
    }

    /// A new entry, without merge or trim.
    fn push(&mut self, redo: Transaction, undo: Transaction, at: Instant, sealed: bool) {
        self.done.push(Entry {
            redo,
            undo,
            at,
            before_version: self.version,
            after_version: self.next_version,
            sealed,
        });
        self.version = self.next_version;
        self.next_version += 1;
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
        if let Some(group) = self.group.as_mut() {
            group.steps.clear();
        }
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
