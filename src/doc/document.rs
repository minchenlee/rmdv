//! The open document: nodes, selection, history, format.

use std::borrow::Cow;
use std::collections::HashSet;
use std::ops::Range;
use std::sync::Arc;
use std::time::Instant;

use super::format::{BlockChange, Format};
use super::history::History;
use super::identity::match_ids;
use super::input_rules;
use super::model::{
    Container, Ids, ItemMarker, Kind, Marker, Node, NodeId, Pos, Role, Selection, Syntax,
};
use super::rich::{MarkKind, Marks, Rich};
use super::transaction::{Change, EditKind, Transaction};

/// A step of the caret along the text: ← or →.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Dir {
    Left,
    Right,
}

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

impl Change {
    /// The union of two changes applied one after the other.
    fn then(self, next: Change) -> Change {
        let removed: Vec<NodeId> = self
            .removed
            .into_iter()
            .chain(next.removed.iter().copied())
            .collect();
        let start = self.range.start.min(next.range.start);
        let end = self.range.end.max(next.range.end);
        Change {
            range: start..end,
            removed,
            inserted: next.inserted,
        }
    }
}

fn text_node(node: &Node) -> Option<(Role, &Rich)> {
    match &node.kind {
        Kind::Text { role, rich } => Some((*role, rich)),
        Kind::Opaque => None,
    }
}

fn with_rich(node: &Node, rich: Rich) -> Node {
    let role = node.role().unwrap_or(Role::Paragraph);
    let mut n = node.clone();
    n.kind = Kind::Text { role, rich };
    n.dirty = true;
    n
}

/// An empty paragraph outside a list: it writes nothing.
fn is_void(n: &Node) -> bool {
    !n.is_item() && n.role() == Some(Role::Paragraph) && n.rich().is_some_and(Rich::is_empty)
}

/// The gaps of `nodes` that hold text (link reference definitions), in
/// order, so deleting or merging across them keeps that text.
fn kept_gaps(nodes: &[Node]) -> String {
    nodes
        .iter()
        .filter(|n| !n.gap.trim().is_empty())
        .map(|n| n.gap.as_str())
        .collect()
}

/// Largest char boundary of `s` at or below `at`.
fn floor_boundary(s: &str, at: usize) -> usize {
    let mut at = at.min(s.len());
    while !s.is_char_boundary(at) {
        at -= 1;
    }
    at
}

impl Document {
    /// Parses `source`. Every node is clean. A document with no node gets
    /// one empty paragraph, so a caret has a place.
    pub fn parse(source: &str, format: Arc<dyn Format>) -> Self {
        let mut ids = Ids::default();
        let parsed = format.parse(source, &mut ids);
        let mut doc = Document {
            format,
            prefix: parsed.prefix,
            nodes: parsed.nodes,
            ids,
            history: History::default(),
            selection: None,
            pending: None,
        };
        doc.ensure_node();
        debug_assert_eq!(doc.markdown(), source);
        doc
    }

    fn ensure_node(&mut self) {
        if self.nodes.is_empty() {
            let id = self.ids.node();
            self.nodes.push(Node {
                id,
                path: Vec::new(),
                kind: Kind::Text {
                    role: Role::Paragraph,
                    rich: Rich::default(),
                },
                raw: String::new(),
                gap: String::new(),
                dirty: false,
                syntax: Syntax::default(),
            });
        }
    }

    fn written<'a>(&self, node: &'a Node) -> Cow<'a, str> {
        if node.dirty {
            Cow::Owned(self.format.write_node(node))
        } else {
            Cow::Borrowed(node.raw.as_str())
        }
    }

    /// The document as text: clean nodes from `raw`, dirty nodes written by
    /// the format.
    pub fn markdown(&self) -> String {
        let mut out = String::with_capacity(self.prefix.len() + self.nodes.len() * 64);
        out.push_str(&self.prefix);
        for node in &self.nodes {
            out.push_str(&self.written(node));
            out.push_str(&node.gap);
        }
        out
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
        self.nodes.iter().position(|n| n.id == id)
    }

    pub fn node(&self, id: NodeId) -> Option<&Node> {
        self.index_of(id).map(|i| &self.nodes[i])
    }

    /// Byte offset of every node in `markdown()`, plus the total length at
    /// the end (`nodes().len() + 1` entries).
    pub fn offsets(&self) -> Vec<usize> {
        let mut at = self.prefix.len();
        let mut out = Vec::with_capacity(self.nodes.len() + 1);
        for node in &self.nodes {
            out.push(at);
            at += self.written(node).len() + node.gap.len();
        }
        out.push(at);
        out
    }

    /// Node index ranges of the top-level blocks: a run of leaves that
    /// share their outermost container, or one leaf with an empty path.
    /// The block id of a range is the id of its first leaf (spec 4.2).
    pub fn top_level_blocks(&self) -> Vec<Range<usize>> {
        let mut out: Vec<Range<usize>> = Vec::new();
        for (i, node) in self.nodes.iter().enumerate() {
            let key = node.path.first().map(Container::key);
            let joins =
                key.is_some() && i > 0 && self.nodes[i - 1].path.first().map(Container::key) == key;
            match out.last_mut() {
                Some(r) if joins => r.end = i + 1,
                _ => out.push(i..i + 1),
            }
        }
        out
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
        self.history.mark_saved();
    }

    pub fn selection(&self) -> Option<Selection> {
        self.selection
    }

    /// Sets or clears the caret (the reading state has none, spec 6.1).
    /// A caret move ends typing merge and clears pending marks.
    pub fn set_selection(&mut self, selection: Option<Selection>) {
        if selection != self.selection {
            self.history.seal();
            self.pending = None;
        }
        self.selection = selection;
    }

    fn key(&self, pos: Pos) -> (usize, usize) {
        (self.index_of(pos.node).unwrap_or(usize::MAX), pos.byte)
    }

    /// The selection ends in document order.
    pub fn ordered(&self, selection: Selection) -> (Pos, Pos) {
        let (a, b) = (selection.anchor, selection.head);
        if self.key(a) <= self.key(b) {
            (a, b)
        } else {
            (b, a)
        }
    }

    /// Plain text of the selection, without markers. Leaves are joined by
    /// a line end; an opaque leaf gives its source.
    pub fn selected_text(&self) -> Option<String> {
        let sel = self.selection?;
        if sel.is_collapsed() {
            return None;
        }
        let (a, b) = self.ordered(sel);
        let (ia, ib) = (self.index_of(a.node)?, self.index_of(b.node)?);
        let mut parts = Vec::new();
        for i in ia..=ib {
            let node = &self.nodes[i];
            match text_node(node) {
                Some((_, rich)) => {
                    let from = if i == ia { a.byte } else { 0 };
                    let to = if i == ib { b.byte } else { rich.len() };
                    parts.push(rich.text().get(from..to)?.to_string());
                }
                None => parts.push(node.raw.trim_end().to_string()),
            }
        }
        Some(parts.join("\n"))
    }

    /// Replaces nodes without touching the history.
    fn splice(&mut self, tx: &Transaction) -> (Vec<Node>, Change) {
        let old: Vec<Node> = self
            .nodes
            .splice(tx.range.clone(), tx.nodes.iter().cloned())
            .collect();
        let new_ids: HashSet<NodeId> = tx.nodes.iter().map(|n| n.id).collect();
        let change = Change {
            range: tx.range.start..tx.range.start + tx.nodes.len(),
            removed: old
                .iter()
                .map(|n| n.id)
                .filter(|id| !new_ids.contains(id))
                .collect(),
            inserted: tx.nodes.iter().map(|n| n.id).collect(),
        };
        self.selection = tx.after;
        (old, change)
    }

    /// Applies a transaction and records it for undo.
    pub fn apply(&mut self, tx: Transaction) -> Change {
        self.apply_at(tx, Instant::now())
    }

    /// `apply` with an explicit time, for the typing merge rule.
    pub fn apply_at(&mut self, tx: Transaction, now: Instant) -> Change {
        let (old, change) = self.splice(&tx);
        let undo = Transaction {
            range: change.range.clone(),
            nodes: old,
            before: tx.after,
            after: tx.before,
            kind: tx.kind,
        };
        self.history.record(tx, undo, now);
        self.ensure_node_tx();
        change
    }

    /// A transaction must not leave the document without nodes.
    fn ensure_node_tx(&mut self) {
        debug_assert!(!self.nodes.is_empty(), "a transaction removed every node");
        self.ensure_node();
    }

    pub fn undo(&mut self) -> Option<Change> {
        let tx = self.history.pop_undo()?;
        self.pending = None;
        Some(self.splice(&tx).1)
    }

    pub fn redo(&mut self) -> Option<Change> {
        let tx = self.history.pop_redo()?;
        self.pending = None;
        Some(self.splice(&tx).1)
    }

    /// Replaces the content with a new parse of `source` (watcher, Zen
    /// exit). Matched nodes keep their ids (spec 4.2); the history is
    /// cleared and the new state is the saved point. The caret is kept
    /// when its node survives.
    pub fn reload(&mut self, source: &str) -> Change {
        let mut parsed = self.format.parse(source, &mut self.ids);
        // A dirty node is matched by the text it writes, not its old raw.
        let old: Vec<(NodeId, String)> = self
            .nodes
            .iter()
            .map(|n| (n.id, self.written(n).into_owned()))
            .collect();
        match_ids(&old, &mut parsed.nodes);
        let new_ids: HashSet<NodeId> = parsed.nodes.iter().map(|n| n.id).collect();
        let removed = self
            .nodes
            .iter()
            .map(|n| n.id)
            .filter(|id| !new_ids.contains(id))
            .collect();
        self.prefix = parsed.prefix;
        self.nodes = parsed.nodes;
        self.ensure_node();
        self.history.clear();
        self.pending = None;
        self.selection = self.selection.and_then(|sel| {
            let fix = |p: Pos| -> Option<Pos> {
                let rich = self.node(p.node)?.rich()?;
                Some(Pos {
                    node: p.node,
                    byte: floor_boundary(rich.text(), p.byte),
                })
            };
            Some(Selection {
                anchor: fix(sel.anchor)?,
                head: fix(sel.head)?,
            })
        });
        Change {
            range: 0..self.nodes.len(),
            removed,
            inserted: self.nodes.iter().map(|n| n.id).collect(),
        }
    }

    // ---- Building transactions.

    fn ends_with_newline(&self, node: &Node) -> bool {
        let w = self.written(node);
        w.is_empty() || w.ends_with('\n')
    }

    /// Makes `a.gap` large enough that `a` and `b` stay apart. Text the
    /// format keeps in a gap (link reference definitions) is kept, with a
    /// blank line before it so it cannot join `a`.
    fn fix_gap(&self, a: &mut Node, b: &Node) {
        let eol = if a.syntax.crlf { "\r\n" } else { "\n" };
        let ends = self.ends_with_newline(a) as usize;
        if !a.gap.trim().is_empty() {
            let lead = a.gap.len() - a.gap.trim_start().len();
            let have = ends + a.gap[..lead].matches('\n').count();
            let need = if self.format.continues(a) { 2 } else { 1 };
            for _ in have..need {
                a.gap.insert_str(0, eol);
            }
            return;
        }
        let sep = self.format.separator(a, b);
        // Two items of one tight list: a blank line between them can only
        // be one a structural edit added; it would make the list loose.
        if sep.is_empty() && a.gap.contains('\n') && ends == 1 {
            a.gap.clear();
            return;
        }
        let need = 1 + sep.matches('\n').count();
        let have = ends + a.gap.matches('\n').count();
        if have < need {
            let mut gap = String::new();
            if ends == 0 {
                gap.push_str(eol);
            }
            gap.push_str(sep);
            if gap.matches('\n').count() + ends < need {
                gap.push_str(eol);
            }
            a.gap = gap;
        }
    }

    /// `a` and `b` were neighbours before (empty paragraphs between them
    /// write nothing), with the same shape and gap: the gap is the
    /// author's and stays as it is (gate 2). Shape includes emptiness: an
    /// empty list item cannot interrupt a paragraph.
    fn untouched_pair(&self, a: &Node, b: &Node) -> bool {
        let empty = |x: &Node| x.rich().is_some_and(Rich::is_empty);
        let shape = |x: &Node, y: &Node| {
            x.path == y.path
                && x.role() == y.role()
                && is_void(x) == is_void(y)
                && empty(x) == empty(y)
        };
        let Some(i) = self.index_of(a.id) else {
            return false;
        };
        let old_a = &self.nodes[i];
        let Some(old_b) = self.nodes[i + 1..].iter().find(|n| !is_void(n)) else {
            return false;
        };
        old_b.id == b.id && old_a.gap == a.gap && shape(old_a, a) && shape(old_b, b)
    }

    fn fix_pair(&self, a: &mut Node, b: &Node) {
        if !self.untouched_pair(a, b) {
            self.fix_gap(a, b);
        }
    }

    /// A transaction that replaces `range` with `nodes`, repairing the
    /// gaps between them and their neighbours. An empty paragraph writes
    /// nothing, so gaps are repaired between the nodes around it. The
    /// range grows by one to the left when the previous node's gap must
    /// change.
    fn build(
        &self,
        range: Range<usize>,
        mut nodes: Vec<Node>,
        after: Option<Selection>,
        kind: EditKind,
    ) -> Transaction {
        let tail = &self.nodes[range.end.min(self.nodes.len())..];
        let mut start = range.start;
        let mut skip = 0;
        // The node written right before: empty paragraphs between it and
        // the range write nothing.
        let written_prev = self.nodes[..start].iter().rposition(|n| !is_void(n));
        if let Some(p) = written_prev {
            let mut prev = self.nodes[p].clone();
            if let Some(b) = nodes.iter().chain(tail).find(|n| !is_void(n)).cloned() {
                let before = prev.gap.clone();
                self.fix_pair(&mut prev, &b);
                if prev.gap != before {
                    let between = self.nodes[p + 1..start].to_vec();
                    skip = 1 + between.len();
                    nodes.splice(0..0, std::iter::once(prev).chain(between));
                    start = p;
                }
            }
        }
        for k in skip..nodes.len() {
            if is_void(&nodes[k]) {
                if nodes[k].gap.trim().is_empty() {
                    nodes[k].gap.clear();
                }
                continue;
            }
            let next = nodes[k + 1..]
                .iter()
                .chain(tail)
                .find(|n| !is_void(n))
                .cloned();
            if let Some(b) = next {
                self.fix_pair(&mut nodes[k], &b);
            }
        }
        let mut range = start..range.end;
        self.split_lists(&mut nodes, &mut range);
        Transaction {
            range,
            nodes,
            before: self.selection,
            after,
            kind,
        }
    }

    /// Two lists that meet at the edge of or inside a transaction would
    /// be read as one list: one of them takes another marker. That is a
    /// list of text items (an opaque one cannot change), the one after
    /// first, whose items are all in `nodes`; when none is, the range
    /// grows to cover it.
    fn split_lists(&self, nodes: &mut Vec<Node>, range: &mut Range<usize>) {
        let key_of = |n: &Node| n.path.first().map(Container::key);
        'again: for _ in 0..8 {
            let r = range.clone();
            let n_in = nodes.len();
            let all: Vec<&Node> = self.nodes[..r.start]
                .iter()
                .chain(nodes.iter())
                .chain(&self.nodes[r.end..])
                .collect();
            // Written leaves, with whether text sits in the gap after them
            // (their own or that of the empty paragraphs that follow).
            let mut written: Vec<(usize, bool)> = Vec::new();
            for (v, n) in all.iter().enumerate() {
                let text = !n.gap.trim().is_empty();
                if is_void(n) {
                    if let Some(last) = written.last_mut() {
                        last.1 |= text;
                    }
                } else {
                    written.push((v, text));
                }
            }
            let inside = |v: usize| v >= r.start && v < r.start + n_in;
            for j in 1..written.len() {
                let ((p, text), (q, _)) = (written[j - 1], written[j]);
                let touches = q >= r.start && p < r.start + n_in;
                if !touches || text || !self.format.lists_join(all[p], all[q]) {
                    continue;
                }
                let members = |v: usize| -> Vec<usize> {
                    let key = key_of(all[v]);
                    (0..all.len()).filter(|&u| key_of(all[u]) == key).collect()
                };
                let candidates: Vec<usize> =
                    [q, p].into_iter().filter(|&v| all[v].is_item()).collect();
                if let Some(&v) = candidates
                    .iter()
                    .find(|&&v| members(v).into_iter().all(inside))
                {
                    let m = members(v);
                    let (first, last) = (m[0], *m.last().unwrap());
                    let at = written.iter().position(|w| w.0 == first).unwrap();
                    let till = written.iter().position(|w| w.0 == last).unwrap();
                    let mut avoid: Vec<Node> = Vec::new();
                    if at > 0 {
                        avoid.push(all[written[at - 1].0].clone());
                    }
                    if let Some(w) = written.get(till + 1) {
                        avoid.push(all[w.0].clone());
                    }
                    let avoid: Vec<&Node> = avoid.iter().collect();
                    for u in m {
                        self.format.relabel(&mut nodes[u - r.start], &avoid);
                    }
                    continue 'again;
                }
                if let Some(&v) = candidates.first() {
                    // Take the whole list into the transaction.
                    let key = key_of(all[v]);
                    let lo = self.nodes.iter().position(|n| key_of(n) == key).unwrap();
                    let hi = 1 + self.nodes.iter().rposition(|n| key_of(n) == key).unwrap();
                    if lo < r.start {
                        nodes.splice(0..0, self.nodes[lo..r.start].iter().cloned());
                        range.start = lo;
                    }
                    if hi > r.end {
                        nodes.extend(self.nodes[r.end..hi].iter().cloned());
                        range.end = hi;
                    }
                    continue 'again;
                }
            }
            return;
        }
    }

    fn caret_pos(&self) -> Option<(usize, usize)> {
        let sel = self.selection?;
        let i = self.index_of(sel.head.node)?;
        Some((i, sel.head.byte))
    }

    fn caret_at(&self, id: NodeId, byte: usize) -> Option<Selection> {
        Some(Selection::caret(Pos { node: id, byte }))
    }

    // ---- Editing commands.

    /// Types text at the selection (replacing it), then runs the input
    /// rules on the last character.
    pub fn insert_text(&mut self, text: &str) -> Option<Change> {
        self.insert_text_at(text, Instant::now())
    }

    pub fn insert_text_at(&mut self, text: &str, now: Instant) -> Option<Change> {
        if text.is_empty() {
            return None;
        }
        let sel = self.selection?;
        let mut change: Option<Change> = None;
        if !sel.is_collapsed() {
            change = self.delete_selection(now);
        }
        let (i, at) = self.caret_pos()?;
        let node = &self.nodes[i];
        let (_, rich) = text_node(node)?;
        let at = floor_boundary(rich.text(), at);
        let marks = self.pending.take().unwrap_or_else(|| rich.marks_at(at));
        // Typing inside code stays inside, also at the end of the span,
        // until the caret moves (`set_selection` clears `pending`).
        let keep = marks.code.then(|| marks.clone());
        let mut rich = rich.clone();
        rich.insert(at, text, marks);
        let inserted = rich.len() - text_node(node)?.1.len();
        let caret = at + inserted;
        let id = node.id;
        let new = with_rich(node, rich);
        let tx = self.build(
            i..i + 1,
            vec![new],
            self.caret_at(id, caret),
            EditKind::Typing,
        );
        let c = self.apply_at(tx, now);
        self.pending = keep;
        change = Some(match change {
            Some(prev) => prev.then(c),
            None => c,
        });
        if let Some(c) = self.run_rules(now) {
            change = Some(change.unwrap().then(c));
        }
        change
    }

    fn run_rules(&mut self, now: Instant) -> Option<Change> {
        let (i, caret) = self.caret_pos()?;
        let node = &self.nodes[i];
        let fired = input_rules::run(self.format.input_rules(), node, caret)?;
        let id = node.id;
        let mut new = with_rich(node, fired.rich);
        if let Some(to) = fired.block {
            self.reshape(i, &mut new, Some(to));
        }
        let pending = if fired.ended.is_some() || fired.link_ended {
            let mut m = new
                .rich()
                .map(|r| r.marks_at(fired.caret))
                .unwrap_or_default();
            if let Some(mark) = fired.ended {
                m.set(mark, false);
            }
            m.link = None;
            Some(m)
        } else {
            None
        };
        let tx = self.build(
            i..i + 1,
            vec![new],
            self.caret_at(id, fired.caret),
            EditKind::InputRule,
        );
        let change = self.apply_at(tx, now);
        self.pending = pending;
        Some(change)
    }

    /// Gives `node` (at index `i`, or new next to it) another block shape.
    /// `prev` is the node before as the transaction leaves it, when that
    /// differs from `self.nodes[i - 1]` (several nodes reshaped at once).
    fn reshape(&mut self, i: usize, node: &mut Node, to: Option<BlockChange>) {
        let prev = i.checked_sub(1).map(|k| self.nodes[k].clone());
        self.reshape_after(prev, i, node, to)
    }

    fn reshape_after(
        &mut self,
        prev: Option<Node>,
        i: usize,
        node: &mut Node,
        to: Option<BlockChange>,
    ) {
        let Kind::Text { role, .. } = &mut node.kind else {
            return;
        };
        let crlf = node.syntax.crlf;
        let no_eol = node.syntax.no_eol;
        match to {
            Some(BlockChange::Heading(n)) => {
                *role = Role::Heading(n.clamp(1, 6));
                if node.is_item() {
                    node.path.clear();
                    node.syntax = Syntax::default();
                }
            }
            Some(BlockChange::Bullet) => {
                *role = Role::Paragraph;
                if !node.is_item() {
                    // Join the list right before, else the one right after,
                    // else start one. Text in a gap (a definition) ends a
                    // list, so no join crosses it.
                    let sibling = prev
                        .filter(|n| n.is_item() && n.gap.trim().is_empty())
                        .or_else(|| {
                            self.nodes
                                .get(i + 1)
                                .filter(|n| n.is_item() && node.gap.trim().is_empty())
                                .cloned()
                        });
                    match sibling {
                        Some(s) if s.path.len() == 2 => {
                            node.path = vec![
                                s.path[0].clone(),
                                Container::Item {
                                    key: self.ids.key(),
                                },
                            ];
                            node.syntax = s.syntax.clone();
                        }
                        _ => {
                            node.path = vec![
                                Container::List {
                                    key: self.ids.key(),
                                    ordered: false,
                                    tight: true,
                                },
                                Container::Item {
                                    key: self.ids.key(),
                                },
                            ];
                            node.syntax = Syntax {
                                opener: "- ".into(),
                                indent: "  ".into(),
                                ..Syntax::default()
                            };
                        }
                    }
                }
            }
            // WP5: not yet implemented.
            Some(BlockChange::Ordered | BlockChange::Task | BlockChange::Quote) => return,
            None => {
                *role = Role::Paragraph;
                if node.is_item() {
                    node.path.clear();
                    node.syntax = Syntax::default();
                }
            }
        }
        node.syntax.crlf = crlf;
        node.syntax.no_eol = no_eol;
        node.dirty = true;
    }

    fn delete_selection(&mut self, now: Instant) -> Option<Change> {
        let sel = self.selection?;
        let (a, b) = self.ordered(sel);
        self.delete_between(a, b, now)
    }

    fn delete_between(&mut self, a: Pos, b: Pos, now: Instant) -> Option<Change> {
        let (ia, ib) = (self.index_of(a.node)?, self.index_of(b.node)?);
        if (ia, a.byte) >= (ib, b.byte) {
            return None;
        }
        let first = &self.nodes[ia];
        let (_, head_rich) = text_node(first)?;
        let mut rich = head_rich.clone();
        let from = floor_boundary(rich.text(), a.byte);
        let mut new = if ia == ib {
            let to = floor_boundary(rich.text(), b.byte);
            rich.remove(from..to);
            with_rich(first, rich)
        } else {
            let last = &self.nodes[ib];
            let (_, tail_rich) = text_node(last)?;
            let mut tail = tail_rich.clone();
            let tail = tail.split_off(floor_boundary(tail_rich.text(), b.byte));
            let _ = rich.split_off(from);
            rich.append(tail);
            let mut n = with_rich(first, rich);
            n.gap = kept_gaps(&self.nodes[ia..ib]) + &last.gap;
            n.syntax.no_eol = last.syntax.no_eol;
            n
        };
        new.dirty = true;
        let tx = self.build(
            ia..ib + 1,
            vec![new],
            self.caret_at(a.node, from),
            EditKind::Delete,
        );
        Some(self.apply_at(tx, now))
    }

    /// Deletes the selection; with a collapsed selection, deletes from
    /// `to` (a position the surface computed, e.g. the previous grapheme)
    /// to the caret, either direction. A range that crosses nodes merges
    /// the end nodes.
    pub fn delete(&mut self, to: Option<Pos>) -> Option<Change> {
        let c = self.delete_inner(to);
        // Inside code only while code is next to the caret.
        if self.pending.as_ref().is_some_and(|m| m.code) {
            let (before, after) = self.code_around_caret().unwrap_or_default();
            if !before && !after {
                if let Some(m) = self.pending.as_mut() {
                    m.code = false;
                }
            }
        }
        c
    }

    fn delete_inner(&mut self, to: Option<Pos>) -> Option<Change> {
        let now = Instant::now();
        let sel = self.selection?;
        if !sel.is_collapsed() {
            return self.delete_selection(now);
        }
        let to = to?;
        let (a, b) = self.ordered(Selection {
            anchor: to,
            head: sel.head,
        });
        self.delete_between(a, b, now)
    }

    /// Enter: splits the node at the caret. In an empty list item, leaves
    /// the list.
    pub fn split(&mut self) -> Option<Change> {
        let now = Instant::now();
        let sel = self.selection?;
        let mut change = None;
        if !sel.is_collapsed() {
            change = self.delete_selection(now);
        }
        let (i, at) = self.caret_pos()?;
        let node = self.nodes[i].clone();
        let (role, rich) = text_node(&node)?;
        let at = floor_boundary(rich.text(), at);
        let c = if rich.is_empty() && node.is_item() {
            let mut new = node.clone();
            self.reshape(i, &mut new, None);
            let tx = self.build(
                i..i + 1,
                vec![new],
                self.caret_at(node.id, 0),
                EditKind::Structure,
            );
            self.apply_at(tx, now)
        } else {
            let fresh_path = |doc: &mut Document| -> Vec<Container> {
                let mut path = node.path.clone();
                if let Some(Container::Item { key }) = path.last_mut() {
                    *key = doc.ids.key();
                }
                path
            };
            if at == 0 && !rich.is_empty() {
                // A new empty node above; the caret's node is unchanged.
                let id = self.ids.node();
                let path = fresh_path(self);
                let empty = Node {
                    id,
                    path,
                    kind: Kind::Text {
                        role: if node.is_item() {
                            role
                        } else {
                            Role::Paragraph
                        },
                        rich: Rich::default(),
                    },
                    raw: String::new(),
                    gap: String::new(),
                    dirty: true,
                    syntax: Syntax {
                        no_eol: false,
                        ..node.syntax.clone()
                    },
                };
                let tx = self.build(
                    i..i,
                    vec![empty],
                    self.caret_at(node.id, 0),
                    EditKind::Structure,
                );
                self.apply_at(tx, now)
            } else {
                let mut head = node.clone();
                let mut head_rich = rich.clone();
                let tail = head_rich.split_off(at);
                if !tail.is_empty() {
                    head = with_rich(&node, head_rich);
                }
                let tail_role = match role {
                    Role::Heading(_) if tail.is_empty() => Role::Paragraph,
                    r => r,
                };
                let id = self.ids.node();
                let path = fresh_path(self);
                let mut syntax = node.syntax.clone();
                if tail_role != role {
                    syntax = Syntax {
                        crlf: syntax.crlf,
                        no_eol: syntax.no_eol,
                        ..Syntax::default()
                    };
                }
                let new = Node {
                    id,
                    path,
                    kind: Kind::Text {
                        role: tail_role,
                        rich: tail,
                    },
                    raw: String::new(),
                    gap: std::mem::take(&mut head.gap),
                    dirty: true,
                    syntax,
                };
                let tx = self.build(
                    i..i + 1,
                    vec![head, new],
                    self.caret_at(id, 0),
                    EditKind::Structure,
                );
                self.apply_at(tx, now)
            }
        };
        Some(match change {
            Some(prev) => Change::then(prev, c),
            None => c,
        })
    }

    /// Backspace at the start of a text node: drops the role, then the
    /// container, then merges with the previous text node.
    pub fn join_backward(&mut self) -> Option<Change> {
        let now = Instant::now();
        let (i, at) = self.caret_pos()?;
        if at != 0 || !self.selection?.is_collapsed() {
            return None;
        }
        let node = self.nodes[i].clone();
        let (role, _) = text_node(&node)?;
        if role != Role::Paragraph || node.is_item() {
            let mut new = node.clone();
            if role != Role::Paragraph {
                if let Kind::Text { role, .. } = &mut new.kind {
                    *role = Role::Paragraph;
                }
                new.dirty = true;
            } else {
                self.reshape(i, &mut new, None);
            }
            let tx = self.build(
                i..i + 1,
                vec![new],
                self.caret_at(node.id, 0),
                EditKind::Structure,
            );
            return Some(self.apply_at(tx, now));
        }
        self.merge(i.checked_sub(1)?, now)
    }

    /// Delete at the end of a text node: merges the next text node in.
    pub fn join_forward(&mut self) -> Option<Change> {
        let now = Instant::now();
        let (i, at) = self.caret_pos()?;
        let (_, rich) = text_node(&self.nodes[i])?;
        if at != rich.len() || !self.selection?.is_collapsed() {
            return None;
        }
        self.merge(i, now)
    }

    /// Merges node `i + 1` into node `i`; both must be text nodes.
    fn merge(&mut self, i: usize, now: Instant) -> Option<Change> {
        let a = self.nodes.get(i)?;
        let b = self.nodes.get(i + 1)?;
        let (_, ra) = text_node(a)?;
        let (_, rb) = text_node(b)?;
        let at = ra.len();
        let mut rich = ra.clone();
        rich.append(rb.clone());
        let mut new = with_rich(a, rich);
        new.gap = kept_gaps(std::slice::from_ref(a)) + &b.gap;
        new.syntax.no_eol = b.syntax.no_eol;
        let id = a.id;
        let tx = self.build(
            i..i + 2,
            vec![new],
            self.caret_at(id, at),
            EditKind::Structure,
        );
        Some(self.apply_at(tx, now))
    }

    // ---- The caret at a code edge (M1 trial 2).
    //
    // At the end or start of a code span a collapsed caret is inside the
    // code (typed text is code) or outside it. The state is the `code` of
    // the pending marks; with none it is `Rich::marks_at` (outside at both
    // edges). Any `set_selection` clears it: a click, Shift or ⌘ arrows and
    // up/down leave the caret outside. Only ← and → switch it, through
    // `step_code_boundary` and `arrive_by_step`.

    /// Whether code is before and after a collapsed caret.
    fn code_around_caret(&self) -> Option<(bool, bool)> {
        let sel = self.selection?;
        if !sel.is_collapsed() {
            return None;
        }
        let (i, at) = self.caret_pos()?;
        let (_, rich) = text_node(&self.nodes[i])?;
        Some(rich.code_around(at))
    }

    /// The caret is at an edge of a code span: code on one side only.
    fn at_code_edge(&self) -> Option<(bool, bool)> {
        self.code_around_caret().filter(|(b, a)| b != a)
    }

    /// Text typed at the caret now is code. At a code edge: the caret is
    /// inside the code. False for a range selection.
    pub fn caret_in_code(&self) -> bool {
        let Some(_) = self.code_around_caret() else {
            return false;
        };
        match &self.pending {
            Some(m) => m.code,
            None => {
                let (i, at) = self.caret_pos().unwrap();
                text_node(&self.nodes[i]).is_some_and(|(_, r)| r.marks_at(at).code)
            }
        }
    }

    /// Puts a caret at a code edge inside (`true`) or outside the code,
    /// for a click: the surface knows whether the box or the space next to
    /// it was hit. False (and nothing changes) when the caret is not at a
    /// code edge.
    pub fn set_code_side(&mut self, inside: bool) -> bool {
        if self.at_code_edge().is_none() {
            return false;
        }
        let (i, at) = self.caret_pos().unwrap();
        let mut m = match self.pending.take() {
            Some(m) => m,
            None => text_node(&self.nodes[i])
                .map(|(_, r)| r.marks_at(at))
                .unwrap_or_default(),
        };
        m.code = inside;
        self.pending = Some(m);
        true
    }

    /// ← or → without Shift or ⌘. At the end of code, → from inside goes
    /// outside and ← from outside goes inside; at the start, ← from inside
    /// goes outside and → from outside goes inside. The caret does not
    /// move then and the result is true (the key is used). Else false:
    /// the surface moves the caret and then calls `arrive_by_step`.
    pub fn step_code_boundary(&mut self, dir: Dir) -> bool {
        let Some((before, _)) = self.at_code_edge() else {
            return false;
        };
        let inside = self.caret_in_code();
        let end = before;
        let switch = match (end, inside, dir) {
            (true, true, Dir::Right) | (false, true, Dir::Left) => Some(false),
            (true, false, Dir::Left) | (false, false, Dir::Right) => Some(true),
            _ => None,
        };
        match switch {
            Some(v) => self.set_code_side(v),
            None => false,
        }
    }

    /// After the surface moved the caret one step with ← or →: at a code
    /// edge the caret is inside when the character it passed is code
    /// (→ into the end of code, ← into its start), else outside.
    pub fn arrive_by_step(&mut self, dir: Dir) {
        if let Some((before, after)) = self.at_code_edge() {
            let passed = match dir {
                Dir::Right => before,
                Dir::Left => after,
            };
            self.set_code_side(passed);
        }
    }

    /// Toggles a mark on the selection, or on the pending marks when the
    /// selection is collapsed (then no transaction happens).
    pub fn toggle_mark(&mut self, mark: MarkKind) -> Option<Change> {
        let sel = self.selection?;
        if sel.is_collapsed() {
            let (i, at) = self.caret_pos()?;
            let (_, rich) = text_node(&self.nodes[i])?;
            let mut marks = self.pending.take().unwrap_or_else(|| rich.marks_at(at));
            let on = marks.get(mark);
            marks.set(mark, !on);
            self.pending = Some(marks);
            return None;
        }
        let (a, b) = self.ordered(sel);
        let (ia, ib) = (self.index_of(a.node)?, self.index_of(b.node)?);
        let range_of = |i: usize, len: usize| {
            let from = if i == ia { a.byte } else { 0 };
            let to = if i == ib { b.byte } else { len };
            from..to
        };
        let on = (ia..=ib).all(|i| match text_node(&self.nodes[i]) {
            Some((_, r)) => {
                let range = range_of(i, r.len());
                range.is_empty() || r.all(range, |m| m.get(mark))
            }
            None => true,
        });
        let mut nodes = Vec::new();
        for i in ia..=ib {
            let node = &self.nodes[i];
            match text_node(node) {
                Some((_, r)) if !range_of(i, r.len()).is_empty() => {
                    let mut rich = r.clone();
                    rich.apply(range_of(i, r.len()), |m| m.set(mark, !on));
                    nodes.push(if rich == *r {
                        node.clone()
                    } else {
                        with_rich(node, rich)
                    });
                }
                _ => nodes.push(node.clone()),
            }
        }
        let tx = self.build(ia..ib + 1, nodes, Some(sel), EditKind::Format);
        Some(self.apply_at(tx, Instant::now()))
    }

    /// Turns the text nodes of the selection into another block shape;
    /// `None` is a plain paragraph.
    pub fn set_block(&mut self, to: Option<BlockChange>) -> Option<Change> {
        let sel = self.selection?;
        let (a, b) = self.ordered(sel);
        let (ia, ib) = (self.index_of(a.node)?, self.index_of(b.node)?);
        let mut nodes = Vec::new();
        for i in ia..=ib {
            let mut node = self.nodes[i].clone();
            if node.is_text() {
                let before = node.clone();
                let prev = match nodes.last() {
                    Some(p) => Some(Node::clone(p)),
                    None => i.checked_sub(1).map(|k| self.nodes[k].clone()),
                };
                self.reshape_after(prev, i, &mut node, to);
                if node.path == before.path && node.kind == before.kind {
                    node = before;
                }
            }
            nodes.push(node);
        }
        let tx = self.build(ia..ib + 1, nodes, Some(sel), EditKind::Structure);
        Some(self.apply_at(tx, Instant::now()))
    }

    // ---- Text structure (M2, spec 4.1, 6.3).

    /// The label of every list item the leaf at index `i` is in, outermost
    /// first: one entry per `Container::Item` of its path. An entry is
    /// `Some` when the leaf is the first leaf of that item (the row that
    /// shows the bullet, number or task box), else `None`.
    pub fn item_markers(&self, i: usize) -> Vec<Option<ItemMarker>> {
        let Some(node) = self.nodes.get(i) else {
            return Vec::new();
        };
        let mut out = Vec::new();
        for (d, c) in node.path.iter().enumerate() {
            let Container::Item { key } = c else {
                continue;
            };
            let first = i == 0
                || self.nodes[i - 1]
                    .path
                    .get(d)
                    .is_none_or(|p| p.key() != *key);
            if !first {
                out.push(None);
                continue;
            }
            let ordered = match d.checked_sub(1).map(|l| &node.path[l]) {
                Some(Container::List { ordered, .. }) => *ordered,
                _ => false,
            };
            let marker = if ordered {
                Marker::Number(self.item_number(i, d))
            } else {
                Marker::Bullet
            };
            // The task box is on the innermost item of the leaf.
            let task = if d + 1 == node.path.len() {
                node.task()
            } else {
                None
            };
            out.push(Some(ItemMarker { marker, task }));
        }
        out
    }

    /// The number item `path[d]` of leaf `i` shows: the start of its list
    /// plus the number of items before it.
    fn item_number(&self, i: usize, d: usize) -> u64 {
        let list = self.nodes[i].path[d - 1].key();
        let mut items: Vec<u64> = Vec::new();
        let mut first: Option<&Node> = None;
        for n in &self.nodes[..=i] {
            if n.path.get(d - 1).map(Container::key) != Some(list) {
                continue;
            }
            let key = n.path[d].key();
            if items.last() != Some(&key) {
                items.push(key);
            }
            first.get_or_insert(n);
        }
        let start = first
            .and_then(|n| self.format.list_start(n, d))
            .unwrap_or(1);
        start + items.len().saturating_sub(1) as u64
    }

    /// Tab: each list item of the selection becomes a child of the item
    /// before it. The first item of a list cannot go deeper. `None` when
    /// nothing changed.
    pub fn indent(&mut self) -> Option<Change> {
        None
    }

    /// Shift-Tab: each list item of the selection moves one list out; an
    /// item of a top-level list becomes paragraphs. `None` when nothing
    /// changed.
    pub fn outdent(&mut self) -> Option<Change> {
        None
    }

    /// Checks or unchecks the task box of the item whose first leaf is
    /// `node`, or with `None` of every task item in the selection (all
    /// become checked unless all are checked already).
    pub fn toggle_task(&mut self, node: Option<NodeId>) -> Option<Change> {
        let _ = node;
        None
    }

    /// The link at a collapsed caret (inside it, or at its end) or the one
    /// link that covers a range selection: its start, end and URL. For the
    /// ⌘K dialog.
    pub fn link_at_caret(&self) -> Option<(Pos, Pos, Arc<str>)> {
        None
    }

    /// ⌘K: makes the selection a link to `url`; with a collapsed caret in a
    /// link, changes that link's URL. An empty `url` removes the link.
    pub fn set_link(&mut self, url: &str) -> Option<Change> {
        let _ = url;
        None
    }

    /// Removes the links in the selection, or the link at a collapsed
    /// caret.
    pub fn remove_link(&mut self) -> Option<Change> {
        None
    }

    /// Shift+Enter: a hard line break at the caret (a `\n` in the text,
    /// see `Rich`), replacing the selection.
    pub fn insert_line_break(&mut self) -> Option<Change> {
        None
    }

    /// Allocates a fresh node id (for transactions built outside `doc`).
    pub fn new_id(&mut self) -> NodeId {
        self.ids.node()
    }

    /// Replaces the nodes at `range` with `nodes` as one transaction, with
    /// the gaps around them repaired (for edits built outside `doc`, such
    /// as deleting a block selection). A document left without nodes gets
    /// one empty paragraph.
    pub fn replace(
        &mut self,
        range: Range<usize>,
        nodes: Vec<Node>,
        after: Option<Selection>,
        kind: EditKind,
    ) -> Change {
        let end = range.end.min(self.nodes.len());
        let start = range.start.min(end);
        let mut nodes = nodes;
        if nodes.is_empty() && end - start == self.nodes.len() {
            let id = self.ids.node();
            nodes.push(Node {
                id,
                path: Vec::new(),
                kind: Kind::Text {
                    role: Role::Paragraph,
                    rich: Rich::default(),
                },
                raw: String::new(),
                gap: String::new(),
                dirty: true,
                syntax: Syntax::default(),
            });
        }
        let tx = self.build(start..end, nodes, after, kind);
        self.apply_at(tx, Instant::now())
    }
}
