//! The open document: nodes, selection, history, format.

use std::borrow::Cow;
use std::collections::HashSet;
use std::ops::Range;
use std::sync::Arc;
use std::time::Instant;

use super::format::{Around, BlockChange, Format, ItemPlace};
use super::history::History;
use super::identity::match_ids;
use super::input_rules;
use super::model::{
    Container, Ids, ItemMarker, Kind, Marker, Node, NodeId, Pos, Role, Selection, Syntax,
    TableSelection, TaskBox,
};
use super::rich::{HardBreak, MarkKind, Marks, Rich};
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
    pub(crate) table_selection: Option<TableSelection>,
    /// Marks the next typed text gets (set by a toggle with no selection).
    pub(crate) pending: Option<Marks>,
}

impl Change {
    /// The union of two changes applied one after the other.
    fn then(mut self, next: Change) -> Change {
        self.removed.extend(next.removed);
        Change {
            range: self.range.start.min(next.range.start)..self.range.end.max(next.range.end),
            removed: self.removed,
            inserted: next.inserted,
        }
    }

    /// `next` after a change that may not have happened.
    fn after(prev: Option<Change>, next: Change) -> Change {
        match prev {
            Some(prev) => prev.then(next),
            None => next,
        }
    }
}

/// Gives `node` the text `rich`, as a paragraph when it was no text node.
pub(super) fn put_rich(node: &mut Node, rich: Rich) {
    let role = node.role().unwrap_or(Role::Paragraph);
    node.kind = Kind::Text { role, rich };
    node.dirty = true;
}

pub(super) fn with_rich(node: &Node, rich: Rich) -> Node {
    let mut n = node.clone();
    put_rich(&mut n, rich);
    n
}

/// An empty paragraph outside a list: it writes nothing.
pub(super) fn is_void(n: &Node) -> bool {
    !n.is_item() && n.role() == Some(Role::Paragraph) && n.is_empty_text()
}

/// The gaps of `nodes` that hold text (link reference definitions), in
/// order, so deleting or merging across them keeps that text.
pub(super) fn kept_gaps(format: &dyn Format, nodes: &[Node]) -> String {
    nodes
        .iter()
        .filter(|n| !format.blank_gap(&n.gap))
        .map(|n| n.gap.as_str())
        .collect()
}

/// Whether `n`, right after `prev`, is the first leaf of the item at
/// index `d` of its path.
pub(super) fn item_starts_at(prev: Option<&Node>, n: &Node, d: usize) -> bool {
    prev.and_then(|p| p.key_at(d)) != Some(n.path[d].key())
}

/// `item_starts_at` for every item of the path of `n`.
fn item_starts(prev: Option<&Node>, n: &Node) -> Vec<bool> {
    (0..n.path.len())
        .filter(|&d| n.path[d].is_item())
        .map(|d| item_starts_at(prev, n, d))
        .collect()
}

/// The item at index `d` of the path of `node` (at position `v` of `seq`)
/// and its list, for `Format::relevel`.
fn item_place<'a>(
    seq: impl Iterator<Item = &'a Node>,
    v: usize,
    node: &Node,
    d: usize,
) -> ItemPlace {
    let (list, item) = (node.path[d - 1].key(), node.path[d].key());
    let mut place = ItemPlace::default();
    let mut last: Option<u64> = None;
    let mut seen = false;
    for (u, n) in seq.enumerate() {
        if n.key_at(d - 1) != Some(list) {
            last = None;
            continue;
        }
        let Some(k) = n.key_at(d) else {
            continue;
        };
        if last != Some(k) {
            if k == item {
                if u != v && !seen {
                    place.head = Some(n.clone());
                }
                seen = true;
            } else {
                place.siblings.push(n.clone());
                if !seen {
                    place.before += 1;
                }
            }
        }
        last = Some(k);
    }
    place
}

/// Largest char boundary of `s` at or below `at`.
pub(super) fn floor_boundary(s: &str, at: usize) -> usize {
    let mut at = at.min(s.len());
    while !s.is_char_boundary(at) {
        at -= 1;
    }
    at
}

/// The ids of `old` that are not in `new`.
fn removed_ids(old: &[Node], new: &[Node]) -> Vec<NodeId> {
    let new_ids: HashSet<NodeId> = new.iter().map(|n| n.id).collect();
    let old_ids = old.iter().map(|n| n.id);
    old_ids.filter(|id| !new_ids.contains(id)).collect()
}

/// The marks of link text inserted at byte `at` of `rich` (never code), and
/// the marks of text typed after it: the same, outside the link.
pub(super) fn link_marks(rich: &Rich, at: usize, url: &str) -> (Marks, Marks) {
    let mut after = rich.marks_at(at);
    after.code = false;
    after.link = None;
    let link = Marks {
        link: Some(Arc::from(url)),
        ..after.clone()
    };
    (link, after)
}

/// The ends of a selection in document order, and the index of the node
/// of each (`Document::span`).
pub(super) type Span = (Pos, Pos, usize, usize);

/// The bytes of node `i` (`len` bytes long) that are in the selection.
fn selected((a, b, ia, ib): Span, i: usize, len: usize) -> Range<usize> {
    let from = if i == ia { a.byte } else { 0 };
    let to = if i == ib { b.byte } else { len };
    from..to
}

/// Number of leading containers two paths share.
pub(super) fn common_depth(a: &[Container], b: &[Container]) -> usize {
    a.iter()
        .zip(b)
        .take_while(|(x, y)| x.key() == y.key())
        .count()
}

/// The path of a new leaf next to one at `path`: an innermost item is a
/// new item.
pub(super) fn sibling_path(ids: &mut Ids, path: &[Container]) -> Vec<Container> {
    let mut path = path.to_vec();
    if let Some(Container::Item { key }) = path.last_mut() {
        *key = ids.key();
    }
    path
}

/// Takes `node` out of its innermost item (with its list). An empty
/// paragraph cannot be a later block of an item (it writes nothing
/// there): in a nested item it leaves every list.
pub(super) fn leave_item(node: &mut Node) {
    let first_item = node.path.iter().position(Container::is_item);
    let nested = node.path.iter().filter(|c| c.is_item()).count() > 1;
    let keep = if node.is_empty_text() && nested {
        first_item.unwrap_or(1) - 1
    } else {
        (node.path.len() - 1).saturating_sub(1)
    };
    node.path.truncate(keep);
    node.syntax.task = None;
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
            table_selection: None,
            pending: None,
        };
        doc.ensure_node();
        debug_assert_eq!(doc.markdown(), source);
        doc
    }

    fn ensure_node(&mut self) {
        if self.nodes.is_empty() {
            self.nodes.push(Node {
                dirty: false,
                ..Node::paragraph(self.ids.node(), Vec::new())
            });
        }
    }

    pub(super) fn written<'a>(&self, node: &'a Node) -> Cow<'a, str> {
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
            let key = node.key_at(0);
            let joins = key.is_some() && i > 0 && self.nodes[i - 1].key_at(0) == key;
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
        if selection.is_some() {
            self.table_selection = None;
        }
        self.selection = selection;
    }

    pub fn table_selection(&self) -> Option<TableSelection> {
        self.table_selection
    }

    /// Sets or clears the active selection/caret inside a `Kind::Table` cell.
    /// When `Some`, clears the regular node selection (`selection()`).
    pub fn set_table_selection(&mut self, selection: Option<TableSelection>) {
        if selection != self.table_selection {
            self.history.seal();
            self.pending = None;
        }
        if selection.is_some() {
            self.selection = None;
        }
        self.table_selection = selection;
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

    /// `ordered`, with the index of the node of each end.
    pub(super) fn span(&self, selection: Selection) -> Option<Span> {
        let (a, b) = self.ordered(selection);
        Some((a, b, self.index_of(a.node)?, self.index_of(b.node)?))
    }

    /// Plain text of the selection, without markers. Leaves are joined by
    /// a line end; an opaque leaf gives its source.
    pub fn selected_text(&self) -> Option<String> {
        let Some(sel) = self.selection else {
            return self.table_selected_text();
        };
        if sel.is_collapsed() {
            return None;
        }
        let span @ (_, _, ia, ib) = self.span(sel)?;
        let mut parts = Vec::new();
        for i in ia..=ib {
            let node = &self.nodes[i];
            parts.push(match &node.kind {
                Kind::Text { rich, .. } => {
                    let bytes = selected(span, i, rich.len());
                    rich.text().get(bytes)?.to_string()
                }
                // Code from the endpoints on, the edges a range delete
                // keeps (lead decision B, review r2 #3).
                Kind::Code { text, .. } => {
                    let bytes = selected(span, i, text.len());
                    let from = floor_boundary(text, bytes.start);
                    let to = floor_boundary(text, bytes.end);
                    text.get(from..to.max(from))?.to_string()
                }
                _ => self.format.opaque_plain(node),
            });
        }
        Some(parts.join("\n"))
    }

    /// Replaces nodes without touching the history.
    fn splice(&mut self, tx: &Transaction) -> (Vec<Node>, Change) {
        let old: Vec<Node> = self
            .nodes
            .splice(tx.range.clone(), tx.nodes.iter().cloned())
            .collect();
        let change = Change {
            range: tx.range.start..tx.range.start + tx.nodes.len(),
            removed: removed_ids(&old, &tx.nodes),
            inserted: tx.nodes.iter().map(|n| n.id).collect(),
        };
        self.selection = tx.after;
        self.table_selection = tx.after_table;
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
            before_table: tx.after_table,
            after_table: tx.before_table,
            kind: tx.kind,
        };
        self.history.record(tx, undo, now);
        // A transaction must not leave the document without nodes.
        debug_assert!(!self.nodes.is_empty(), "a transaction removed every node");
        self.ensure_node();
        change
    }

    /// `build`, then `apply_at`.
    pub(super) fn commit_at(
        &mut self,
        range: Range<usize>,
        nodes: Vec<Node>,
        after: Option<Selection>,
        kind: EditKind,
        now: Instant,
    ) -> Change {
        let tx = self.build(range, nodes, after, kind);
        self.apply_at(tx, now)
    }

    /// `build`, then `apply`: the last step of most editing commands.
    pub(super) fn commit(
        &mut self,
        range: Range<usize>,
        nodes: Vec<Node>,
        after: Option<Selection>,
        kind: EditKind,
    ) -> Option<Change> {
        let tx = self.build(range, nodes, after, kind);
        Some(self.apply_at(tx, Instant::now()))
    }

    /// Holds the transactions from now on for one undo entry, until
    /// `end_one_entry` (lead decision A, review r2 #8). Nested pairs are
    /// supported: only the outer end makes the entry. A last input rule
    /// stays its own entry (spec 6.4).
    pub fn begin_one_entry(&mut self) {
        self.history.begin_group();
    }

    /// Ends `begin_one_entry`. Returns, at the outer end, what the held
    /// transactions changed; `None` when they were none (no entry).
    pub fn end_one_entry(&mut self) -> Option<Change> {
        self.history.end_group(&self.nodes)
    }

    /// `f` as one undo entry: `begin_one_entry`, `f`, `end_one_entry`
    /// (review r3 #8). Returns `f`'s result and what the entry changed.
    pub fn with_one_entry<R>(&mut self, f: impl FnOnce(&mut Self) -> R) -> (R, Option<Change>) {
        self.begin_one_entry();
        let out = f(self);
        (out, self.end_one_entry())
    }

    /// `None` while one entry is open, in every build (review r3 #8).
    pub fn undo(&mut self) -> Option<Change> {
        if self.history.in_group() {
            return None;
        }
        let tx = self.history.pop_undo()?;
        self.pending = None;
        Some(self.splice(&tx).1)
    }

    pub fn redo(&mut self) -> Option<Change> {
        if self.history.in_group() {
            return None;
        }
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
        let removed = removed_ids(&self.nodes, &parsed.nodes);
        self.prefix = parsed.prefix;
        self.nodes = parsed.nodes;
        self.ensure_node();
        self.history.clear();
        self.pending = None;
        self.table_selection = None;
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

    /// Empties a gap that holds no text.
    pub(super) fn clear_blank_gap(&self, n: &mut Node) {
        if self.format.blank_gap(&n.gap) {
            n.gap.clear();
        }
    }

    /// The gap of the node that replaces nodes `ia..=ib`: the text their
    /// gaps hold (see `kept_gaps`), then the gap of the last one.
    pub(super) fn gap_after(&self, ia: usize, ib: usize) -> String {
        kept_gaps(&*self.format, &self.nodes[ia..ib]) + &self.nodes[ib].gap
    }

    /// Makes `a.gap` large enough that `a` and `b` stay apart. Text the
    /// format keeps in a gap (link reference definitions) is kept, with a
    /// blank line before it so it cannot join `a`.
    fn fix_gap(&self, a: &mut Node, b: &Node) {
        let eol = if a.syntax.crlf { "\r\n" } else { "\n" };
        let ends = self.ends_with_newline(a) as usize;
        if !self.format.blank_gap(&a.gap) {
            let lead = a.gap.len() - a.gap.trim_start().len();
            let have = ends + a.gap[..lead].matches('\n').count();
            let need = if self.format.continues(a) { 2 } else { 1 };
            for _ in have..need {
                a.gap.insert_str(0, eol);
            }
            return;
        }
        let sep = self.format.separator(a, b);
        let sep = sep.as_str();
        // Blank lines must carry the markers of the quotes both nodes are
        // in, and no others: a line of `>` would join or start a quote.
        let markers = |g: &str| -> Vec<String> {
            g.lines()
                .map(|l| l.trim().to_string())
                .filter(|l| !l.is_empty())
                .collect()
        };
        let want = markers(sep);
        if markers(&a.gap).iter().any(|m| !want.contains(m))
            || (!want.is_empty() && markers(&a.gap).is_empty())
        {
            a.gap = if ends == 0 {
                format!("{eol}{sep}")
            } else {
                sep.to_string()
            };
            return;
        }
        // Two items of one tight list: a blank line between them can only
        // be one a structural edit added; it would make the list loose.
        // Do not strip blank lines between consecutive blocks inside the same item.
        let common = common_depth(&a.path, &b.path);
        let same_item = common > 0 && a.path[common - 1].is_item();
        let empty_item_head = same_item && a.path.len() == common && a.is_empty_text();
        if sep.is_empty() && a.gap.contains('\n') && ends == 1 && (!same_item || empty_item_head) {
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
        let shape = |x: &Node, y: &Node| {
            x.path == y.path
                && x.role() == y.role()
                && is_void(x) == is_void(y)
                && x.is_empty_text() == y.is_empty_text()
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
    pub(super) fn build(
        &self,
        mut range: Range<usize>,
        mut nodes: Vec<Node>,
        after: Option<Selection>,
        kind: EditKind,
    ) -> Transaction {
        self.relevel(&mut range, &mut nodes);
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
                self.clear_blank_gap(&mut nodes[k]);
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
        let end = range.end.min(self.nodes.len());
        if let Some(rel) = self.nodes[end..].iter().position(|n| !is_void(n)) {
            let ni = end + rel;
            if !self.nodes[ni].is_text() {
                let prev = nodes
                    .iter()
                    .rfind(|n| !is_void(n))
                    .or_else(|| self.nodes[..start].iter().rfind(|n| !is_void(n)));
                if let Some(prev) = prev {
                    let mut cand = self.nodes[ni].clone();
                    let before_raw = cand.raw.clone();
                    self.format.avoid_list_swallow(prev, &mut cand);
                    if cand.raw != before_raw {
                        cand.dirty = true;
                        for mut v in self.nodes[end..ni].iter().cloned() {
                            self.clear_blank_gap(&mut v);
                            nodes.push(v);
                        }
                        nodes.push(cand);
                        range.end = ni + 1;
                    }
                }
            }
        }
        let mut range = start..range.end;
        self.retighten(&mut nodes, &mut range);
        self.split_lists(&mut nodes, &mut range);
        Transaction {
            range,
            nodes,
            before: self.selection,
            after,
            before_table: self.table_selection,
            after_table: None,
            kind,
        }
    }

    /// Brings the prefixes of the leaves of a transaction in line with
    /// their place (`Format::relevel`). A clean text leaf that starts or
    /// stops starting an item becomes dirty; the leaf right after the range
    /// joins the transaction when that happens to it.
    fn relevel(&self, range: &mut Range<usize>, nodes: &mut Vec<Node>) {
        let before = |k: usize, nodes: &[Node]| -> Option<Node> {
            match k.checked_sub(1) {
                Some(p) => Some(nodes[p].clone()),
                None => range.start.checked_sub(1).map(|p| self.nodes[p].clone()),
            }
        };
        let old_starts = |n: &Node| -> Option<Vec<bool>> {
            let oi = self.index_of(n.id)?;
            let old = &self.nodes[oi];
            (old.path == n.path)
                .then(|| item_starts(oi.checked_sub(1).map(|p| &self.nodes[p]), old))
        };
        if let Some(next) = self.nodes.get(range.end).filter(|n| n.is_item()) {
            let prev = before(nodes.len(), nodes);
            let old_prev = range.end.checked_sub(1).map(|p| &self.nodes[p]);
            if item_starts(prev.as_ref(), next) != item_starts(old_prev, next) {
                nodes.push(next.clone());
                range.end += 1;
            }
        }
        for k in 0..nodes.len() {
            let prev = before(k, nodes);
            if !nodes[k].dirty
                && old_starts(&nodes[k]).is_some_and(|o| o != item_starts(prev.as_ref(), &nodes[k]))
            {
                nodes[k].dirty = true;
            }
            if !nodes[k].dirty {
                continue;
            }
            let seq = || {
                self.nodes[..range.start]
                    .iter()
                    .chain(nodes.iter())
                    .chain(&self.nodes[range.end.min(self.nodes.len())..])
            };
            let starts = |d: usize| item_starts_at(prev.as_ref(), &nodes[k], d);
            let item = |d: usize| item_place(seq(), range.start + k, &nodes[k], d);
            let around = Around {
                starts: &starts,
                item: &item,
            };
            let mut n = nodes[k].clone();
            self.format.relevel(&mut n, &around);
            nodes[k] = n;
        }
        for k in 0..nodes.len() {
            if !nodes[k].dirty || nodes[k].is_text() {
                continue;
            }
            let prev = nodes[..k]
                .iter()
                .rfind(|n| !is_void(n))
                .or_else(|| self.nodes[..range.start].iter().rfind(|n| !is_void(n)))
                .cloned();
            if let Some(prev) = prev {
                self.format.avoid_list_swallow(&prev, &mut nodes[k]);
            }
        }
    }

    /// A list is loose when a blank line separates two of its leaves that
    /// it is the deepest shared list of, with no quote inside it around
    /// both (CommonMark 5.3). After a structural edit each list near the
    /// transaction gets that flag again from its gaps; a list whose flag
    /// changes joins the transaction whole.
    fn retighten(&self, nodes: &mut Vec<Node>, range: &mut Range<usize>) {
        let same = nodes.len() == range.len()
            && nodes
                .iter()
                .zip(&self.nodes[range.clone()])
                .all(|(a, b)| a.id == b.id && a.gap == b.gap && a.path == b.path);
        if same {
            return;
        }
        let mut keys: Vec<u64> = Vec::new();
        let near = range.start.checked_sub(1).and_then(|p| self.nodes.get(p));
        for n in nodes.iter().chain(near).chain(self.nodes.get(range.end)) {
            for c in &n.path {
                if let Container::List { key, .. } = c {
                    if !keys.contains(key) {
                        keys.push(*key);
                    }
                }
            }
        }
        for key in keys {
            let in_list = |n: &Node| n.path.iter().position(|c| c.key() == key);
            let seq = self.nodes[..range.start]
                .iter()
                .chain(nodes.iter())
                .chain(&self.nodes[range.end..]);
            // Written leaves; `None` for one outside the list, so only
            // neighbours pair up.
            let members: Vec<Option<(&Node, usize)>> = seq
                .filter(|n| !is_void(n))
                .map(|n| in_list(n).map(|d| (n, d)))
                .collect();
            let Some(&(first, d)) = members.iter().flatten().next() else {
                continue;
            };
            let Container::List { tight: was, .. } = first.path[d] else {
                continue;
            };
            let loose = members.windows(2).any(|w| {
                let (Some((a, d)), Some((b, _))) = (w[0], w[1]) else {
                    return false;
                };
                let common = common_depth(&a.path, &b.path);
                let inner = &a.path[d + 1..common.max(d + 1)];
                !inner
                    .iter()
                    .any(|c| matches!(c, Container::List { .. } | Container::Quote { .. }))
                    && self.format.has_blank_line(&a.gap)
            });
            if was == !loose {
                continue;
            }
            let lo = self.nodes.iter().position(|n| in_list(n).is_some());
            let hi = self.nodes.iter().rposition(|n| in_list(n).is_some());
            if let (Some(lo), Some(hi)) = (lo, hi) {
                if lo < range.start {
                    nodes.splice(0..0, self.nodes[lo..range.start].iter().cloned());
                    range.start = lo;
                }
                if hi + 1 > range.end {
                    nodes.extend(self.nodes[range.end..=hi].iter().cloned());
                    range.end = hi + 1;
                }
            }
            for c in nodes.iter_mut().flat_map(|n| &mut n.path) {
                match c {
                    Container::List { key: k, tight, .. } if *k == key => *tight = !loose,
                    _ => {}
                }
            }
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
            let action = {
                let all: Vec<&Node> = self.nodes[..r.start]
                    .iter()
                    .chain(nodes.iter())
                    .chain(&self.nodes[r.end..])
                    .collect();
                // Written leaves, with whether text sits in the gap after them
                // (their own or that of the empty paragraphs that follow).
                let mut written: Vec<(usize, bool)> = Vec::new();
                for (v, n) in all.iter().enumerate() {
                    let text = !self.format.blank_gap(&n.gap);
                    if is_void(n) {
                        if let Some(last) = written.last_mut() {
                            last.1 |= text;
                        }
                    } else {
                        written.push((v, text));
                    }
                }
                let inside = |v: usize| v >= r.start && v < r.start + n_in;
                let mut found = None;
                for j in 1..written.len() {
                    let ((p, text), (q, _)) = (written[j - 1], written[j]);
                    let touches = q >= r.start && p < r.start + n_in;
                    let pk = key_of(all[p]);
                    let joins = !text
                        && touches
                        && (self.format.lists_join(all[p], all[q])
                            || pk.is_some()
                                && pk != key_of(all[q])
                                && written[..j]
                                    .iter()
                                    .rev()
                                    .take_while(|&&(u, _)| key_of(all[u]) == pk)
                                    .any(|&(u, _)| self.format.lists_join(all[u], all[q])));
                    if !joins {
                        continue;
                    }
                    let members = |v: usize| -> Vec<usize> {
                        let key = key_of(all[v]);
                        (0..all.len()).filter(|&u| key_of(all[u]) == key).collect()
                    };
                    let candidates: Vec<usize> =
                        [q, p].into_iter().filter(|&v| all[v].is_item()).collect();
                    let pull_key = candidates
                        .iter()
                        .copied()
                        .find(|&v| !members(v).into_iter().all(inside))
                        .and_then(|v| key_of(all[v]));
                    let mut inside_relabel: Vec<(Vec<usize>, Vec<Node>)> = Vec::new();
                    for &v in &candidates {
                        if !members(v).into_iter().all(inside) {
                            continue;
                        }
                        let m = members(v);
                        let (first, last) = (m[0], *m.last().unwrap());
                        let at = written.iter().position(|w| w.0 == first).unwrap();
                        let till = written.iter().position(|w| w.0 == last).unwrap();
                        let mut avoid: Vec<Node> = Vec::new();
                        if at > 0 {
                            let prev_u = written[at - 1].0;
                            if let Some(prev_k) = key_of(all[prev_u]) {
                                for &(u, _) in written[..at]
                                    .iter()
                                    .rev()
                                    .take_while(|&&(u, _)| key_of(all[u]) == Some(prev_k))
                                {
                                    avoid.push(all[u].clone());
                                }
                            } else {
                                avoid.push(all[prev_u].clone());
                            }
                        }
                        if let Some(w) = written.get(till + 1) {
                            avoid.push(all[w.0].clone());
                        }
                        inside_relabel.push((m, avoid));
                    }
                    found = Some((inside_relabel, pull_key));
                    break;
                }
                found
            };
            let Some((inside_relabel, pull_key)) = action else {
                return;
            };
            let mut relabeled = false;
            for (m, avoid) in &inside_relabel {
                let avoid_refs: Vec<&Node> = avoid.iter().collect();
                let mut changed = false;
                for &u in m {
                    let before = nodes[u - r.start].clone();
                    self.format.relabel(&mut nodes[u - r.start], &avoid_refs);
                    changed |= nodes[u - r.start] != before;
                }
                if changed {
                    relabeled = true;
                    break;
                }
            }
            if relabeled {
                continue 'again;
            }
            if let Some(key) = pull_key {
                // Take the whole list into the transaction.
                let lo = self
                    .nodes
                    .iter()
                    .position(|n| key_of(n) == Some(key))
                    .unwrap();
                let hi = 1 + self
                    .nodes
                    .iter()
                    .rposition(|n| key_of(n) == Some(key))
                    .unwrap();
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
            return;
        }
    }

    pub(super) fn caret_pos(&self) -> Option<(usize, usize)> {
        let sel = self.selection?;
        let i = self.index_of(sel.head.node)?;
        Some((i, sel.head.byte))
    }

    pub(super) fn caret_at(&self, id: NodeId, byte: usize) -> Option<Selection> {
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
        self.selection?;
        let deleted = self.delete_selection(now);
        let (i, at) = self.caret_pos()?;
        let node = &self.nodes[i];
        let old = node.rich()?;
        let at = floor_boundary(old.text(), at);
        let marks = self.pending.take().unwrap_or_else(|| old.marks_at(at));
        // Typing inside code stays inside, also at the end of the span,
        // until the caret moves (`set_selection` clears `pending`).
        let keep = marks.code.then(|| marks.clone());
        let mut rich = old.clone();
        rich.insert(at, text, marks);
        let after = self.caret_at(node.id, at + rich.len() - old.len());
        let new = with_rich(node, rich);
        let c = self.commit_at(i..i + 1, vec![new], after, EditKind::Typing, now);
        self.pending = keep;
        let change = Change::after(deleted, c);
        Some(match self.run_rules(now) {
            Some(c) => change.then(c),
            None => change,
        })
    }

    fn run_rules(&mut self, now: Instant) -> Option<Change> {
        let (i, caret) = self.caret_pos()?;
        let node = &self.nodes[i];
        let fired = input_rules::run(self.format.input_rules(), node, caret)?;
        if fired.block == Some(BlockChange::Rule) {
            self.pending = None;
            return self.replace_with_rule(i, EditKind::InputRule, now);
        }
        let id = node.id;
        let mut new = with_rich(node, fired.rich);
        if let Some(to) = fired.block {
            self.reshape(i, &mut new, Some(to));
            let old = &self.nodes[i];
            if !matches!(to, BlockChange::Heading(_))
                && new.role() == old.role()
                && new.path == old.path
                && new.syntax.task == old.syntax.task
            {
                return None;
            }
        }
        let pending = (fired.ended.is_some() || fired.link_ended).then(|| {
            let mut m = new
                .rich()
                .map(|r| r.marks_at(fired.caret))
                .unwrap_or_default();
            if let Some(mark) = fired.ended {
                m.set(mark, false);
            }
            m.link = None;
            m
        });
        let after = self.caret_at(id, fired.caret);
        let change = self.commit_at(i..i + 1, vec![new], after, EditKind::InputRule, now);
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

    pub(super) fn reshape_after(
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
                node.syntax.setext = false;
                node.syntax.closer.clear();
                if node.is_item() {
                    node.path.clear();
                    node.syntax = Syntax::default();
                }
            }
            Some(to @ (BlockChange::Bullet | BlockChange::Ordered)) => {
                *role = Role::Paragraph;
                self.into_list(prev, i, node, to == BlockChange::Ordered);
            }
            Some(BlockChange::Task) => {
                *role = Role::Paragraph;
                let first = node.is_item()
                    && self
                        .index_of(node.id)
                        .is_none_or(|k| self.item_markers(k).last().is_some_and(Option::is_some));
                if !node.is_item() {
                    self.into_list(prev, i, node, false);
                } else if !first {
                    return;
                }
                node.syntax.task = Some(TaskBox::unchecked());
            }
            Some(BlockChange::Quote) => {
                *role = Role::Paragraph;
                node.path.push(Container::Quote {
                    key: self.ids.key(),
                });
            }
            Some(BlockChange::Rule) => {}
            None => {
                *role = Role::Paragraph;
                // The innermost item (with its list) or quote goes.
                match node.path.last() {
                    Some(Container::Item { .. }) => leave_item(node),
                    Some(Container::Quote { .. }) => {
                        node.path.pop();
                    }
                    _ => {}
                }
                if node.path.is_empty() {
                    node.syntax = Syntax::default();
                }
            }
        }
        node.syntax.crlf = crlf;
        node.syntax.no_eol = no_eol;
        node.dirty = true;
    }

    /// Makes the paragraph `node` an item: of the list right before it,
    /// else of the one right after it (same containers around, same kind),
    /// else of a new list. Text in a gap (a definition) ends a list, so no
    /// join crosses it.
    fn into_list(&mut self, prev: Option<Node>, i: usize, node: &mut Node, ordered: bool) {
        if node.is_item() {
            return;
        }
        let depth = node.path.len();
        let fits = |n: &Node| {
            n.path.len() == depth + 2
                && n.path[..depth] == node.path[..]
                && matches!(n.path[depth], Container::List { ordered: o, .. } if o == ordered)
        };
        let sibling = prev
            .filter(|n| fits(n) && self.format.blank_gap(&n.gap))
            .or_else(|| {
                self.nodes
                    .get(i + 1)
                    .filter(|n| fits(n) && self.format.blank_gap(&node.gap))
                    .cloned()
            });
        let list = match sibling {
            Some(s) => s.path[depth].clone(),
            None => Container::List {
                key: self.ids.key(),
                ordered,
                tight: true,
            },
        };
        node.path.push(list);
        node.path.push(Container::Item {
            key: self.ids.key(),
        });
        let opener = if ordered { "1. " } else { "- " };
        node.syntax = Syntax {
            opener: opener.into(),
            indent: " ".repeat(opener.len()),
            levels: std::mem::take(&mut node.syntax.levels),
            ..Syntax::default()
        };
    }

    /// Deletes a range selection; nothing for a caret.
    fn delete_selection(&mut self, now: Instant) -> Option<Change> {
        let sel = self.selection.filter(|sel| !sel.is_collapsed())?;
        let (a, b) = self.ordered(sel);
        self.delete_between(a, b, now)
    }

    fn delete_between(&mut self, a: Pos, b: Pos, now: Instant) -> Option<Change> {
        let (ia, ib) = (self.index_of(a.node)?, self.index_of(b.node)?);
        if (ia, a.byte) >= (ib, b.byte) {
            return None;
        }
        let first = &self.nodes[ia];
        let mut rich = first.rich()?.clone();
        let from = floor_boundary(rich.text(), a.byte);
        let new = if ia == ib {
            let to = floor_boundary(rich.text(), b.byte);
            rich.remove(from..to);
            with_rich(first, rich)
        } else {
            let last = &self.nodes[ib];
            let tail = last.rich()?;
            let tail = tail.clone().split_off(floor_boundary(tail.text(), b.byte));
            let _ = rich.split_off(from);
            rich.append(tail);
            let mut n = with_rich(first, rich);
            n.gap = self.gap_after(ia, ib);
            n.syntax.no_eol = last.syntax.no_eol;
            n
        };
        let after = self.caret_at(a.node, from);
        Some(self.commit_at(ia..ib + 1, vec![new], after, EditKind::Delete, now))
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
        let Some(sel) = self.selection else {
            return self.table_delete();
        };
        if !sel.is_collapsed() {
            return self.delete_selection(now);
        }
        // Backspace (`to` before the caret, or none) in an empty code block
        // makes it a paragraph; Delete (`to` after it) does not.
        if let Some((i, at)) = self.caret_pos() {
            let id = self.nodes[i].id;
            let backward = to.is_none_or(|p| self.index_of(p.node).is_some_and(|j| j < i));
            if at == 0
                && backward
                && matches!(&self.nodes[i].kind, Kind::Code { text, .. } if text.is_empty())
            {
                return self.unwrap_code_to_paragraph(id);
            }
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
        self.selection?;
        let deleted = self.delete_selection(now);
        let (i, at) = self.caret_pos()?;
        let node = self.nodes[i].clone();
        let (role, rich) = (node.role()?, node.rich()?);
        let at = floor_boundary(rich.text(), at);
        let nested = node
            .innermost_item()
            .is_some_and(|d| d >= 2 && node.path[d - 2].is_item());
        if rich.is_empty() && node.is_item() && nested {
            // A nested empty item goes one list out.
            self.selection = self.caret_at(node.id, 0);
            let c = self.outdent();
            return match (deleted, c) {
                (Some(p), Some(c)) => Some(p.then(c)),
                (p, c) => c.or(p),
            };
        }
        let c = if rich.is_empty() && node.is_item() {
            let mut new = node.clone();
            self.reshape(i, &mut new, None);
            let after = self.caret_at(node.id, 0);
            self.commit_at(i..i + 1, vec![new], after, EditKind::Structure, now)
        } else {
            let id = self.ids.node();
            let path = sibling_path(&mut self.ids, &node.path);
            if at == 0 && !rich.is_empty() {
                // A new empty node above; the caret's node is unchanged.
                let role = if node.is_item() {
                    role
                } else {
                    Role::Paragraph
                };
                let empty = Node {
                    syntax: Syntax {
                        no_eol: false,
                        ..node.syntax.sibling()
                    },
                    ..Node::text(id, path, role, Rich::default())
                };
                let after = self.caret_at(node.id, 0);
                self.commit_at(i..i, vec![empty], after, EditKind::Structure, now)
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
                // A new task item starts unchecked.
                let mut syntax = node.syntax.sibling();
                if tail_role != role {
                    syntax = syntax.line_ends();
                }
                let new = Node {
                    gap: std::mem::take(&mut head.gap),
                    syntax,
                    ..Node::text(id, path, tail_role, tail)
                };
                let after = self.caret_at(id, 0);
                self.commit_at(i..i + 1, vec![head, new], after, EditKind::Structure, now)
            }
        };
        Some(Change::after(deleted, c))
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
        if matches!(&node.kind, Kind::Code { text, .. } if text.is_empty()) {
            return self.unwrap_code_to_paragraph(node.id);
        }
        let role = node.role()?;
        // A later leaf of an item merges with the leaf before it: the
        // caret is not at the start of the item.
        let later = matches!(node.path.last(), Some(Container::Item { .. }))
            && self.item_markers(i).last().is_some_and(Option::is_none);
        let empty_nested =
            node.is_empty_text() && node.path.iter().filter(|c| c.is_item()).count() > 1;
        if role == Role::Paragraph && (later || empty_nested) {
            if let Some(c) = i.checked_sub(1).and_then(|p| self.merge(p, now)) {
                return Some(c);
            }
        }
        if role != Role::Paragraph || !node.path.is_empty() {
            let mut new = node.clone();
            if role != Role::Paragraph {
                new.set_role(Role::Paragraph);
                new.dirty = true;
            } else {
                self.reshape(i, &mut new, None);
            }
            let after = self.caret_at(node.id, 0);
            return Some(self.commit_at(i..i + 1, vec![new], after, EditKind::Structure, now));
        }
        self.merge(i.checked_sub(1)?, now)
    }

    /// Delete at the end of a text node: merges the next text node in.
    pub fn join_forward(&mut self) -> Option<Change> {
        let now = Instant::now();
        let (i, at) = self.caret_pos()?;
        if at != self.nodes[i].rich()?.len() || !self.selection?.is_collapsed() {
            return None;
        }
        self.merge(i, now)
    }

    /// Merges node `i + 1` into node `i`; both must be text nodes.
    fn merge(&mut self, i: usize, now: Instant) -> Option<Change> {
        let (a, b) = (self.nodes.get(i)?, self.nodes.get(i + 1)?);
        let (ra, rb) = (a.rich()?, b.rich()?);
        let mut rich = ra.clone();
        rich.append(rb.clone());
        let mut new = with_rich(a, rich);
        new.gap = self.gap_after(i, i + 1);
        new.syntax.no_eol = b.syntax.no_eol;
        let after = self.caret_at(a.id, ra.len());
        Some(self.commit_at(i..i + 2, vec![new], after, EditKind::Structure, now))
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
        Some(self.nodes[i].rich()?.code_around(at))
    }

    /// The marks text typed at the caret gets from the text around it.
    fn caret_marks(&self) -> Option<Marks> {
        let (i, at) = self.caret_pos()?;
        Some(self.nodes[i].rich()?.marks_at(at))
    }

    /// The caret is at an edge of a code span: code on one side only.
    fn at_code_edge(&self) -> Option<(bool, bool)> {
        self.code_around_caret().filter(|(b, a)| b != a)
    }

    /// Text typed at the caret now is code. At a code edge: the caret is
    /// inside the code. False for a range selection.
    pub fn caret_in_code(&self) -> bool {
        if self.code_around_caret().is_none() {
            return false;
        }
        match &self.pending {
            Some(m) => m.code,
            None => self.caret_marks().is_some_and(|m| m.code),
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
        let mut m = match self.pending.take() {
            Some(m) => m,
            None => self.caret_marks().unwrap_or_default(),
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
        switch.is_some_and(|inside| self.set_code_side(inside))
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
        let Some(sel) = self.selection else {
            return self.table_toggle_mark(mark);
        };
        if sel.is_collapsed() {
            let typed = self.caret_marks()?;
            let mut marks = self.pending.take().unwrap_or(typed);
            marks.set(mark, !marks.get(mark));
            self.pending = Some(marks);
            return None;
        }
        let span @ (_, _, ia, ib) = self.span(sel)?;
        let on = (ia..=ib).all(|i| {
            self.nodes[i].rich().is_none_or(|r| {
                let range = selected(span, i, r.len());
                range.is_empty() || r.all(range, |m| m.get(mark))
            })
        });
        let (nodes, _) = self.with_marks(span, |m| m.set(mark, !on));
        self.commit(ia..ib + 1, nodes, Some(sel), EditKind::Format)
    }

    /// The nodes of the selection `span` with `f` applied to the marks of
    /// the selected text, and whether that changed any of them.
    fn with_marks(&self, span: Span, f: impl Fn(&mut Marks)) -> (Vec<Node>, bool) {
        let (_, _, ia, ib) = span;
        let mut changed = false;
        let nodes = (ia..=ib)
            .map(|i| {
                let node = &self.nodes[i];
                let Some(r) = node.rich() else {
                    return node.clone();
                };
                let mut rich = r.clone();
                rich.apply(selected(span, i, r.len()), &f);
                if rich == *r {
                    return node.clone();
                }
                changed = true;
                with_rich(node, rich)
            })
            .collect();
        (nodes, changed)
    }

    /// Turns the text nodes of the selection into another block shape;
    /// `None` is a plain paragraph.
    pub fn set_block(&mut self, to: Option<BlockChange>) -> Option<Change> {
        let sel = self.selection?;
        let (_, _, ia, ib) = self.span(sel)?;
        let mut nodes: Vec<Node> = Vec::new();
        for i in ia..=ib {
            let mut node = self.nodes[i].clone();
            if node.is_text() {
                let before = node.clone();
                let prev = nodes
                    .last()
                    .cloned()
                    .or_else(|| i.checked_sub(1).map(|k| self.nodes[k].clone()));
                self.reshape_after(prev, i, &mut node, to);
                if node.path == before.path && node.kind == before.kind {
                    node = before;
                }
            }
            nodes.push(node);
        }
        self.commit(ia..ib + 1, nodes, Some(sel), EditKind::Structure)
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
        let prev = i.checked_sub(1).map(|p| &self.nodes[p]);
        let items = (0..node.path.len()).filter(|&d| node.path[d].is_item());
        let marker = |d: usize| {
            let ordered = d > 0 && node.path[d - 1].is_ordered_list();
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
            ItemMarker { marker, task }
        };
        items
            .map(|d| item_starts_at(prev, node, d).then(|| marker(d)))
            .collect()
    }

    /// The number item `path[d]` of leaf `i` shows: the start of its list
    /// plus the number of items before it.
    fn item_number(&self, i: usize, d: usize) -> u64 {
        // The leaves of a list are next to each other: walk back from `i`
        // to the list's first leaf only.
        let list = self.nodes[i].path[d - 1].key();
        let mut items = 0u64;
        let mut last: Option<u64> = None;
        let mut first = i;
        for k in (0..=i).rev() {
            let n = &self.nodes[k];
            if n.key_at(d - 1) != Some(list) {
                if is_void(n) {
                    continue;
                }
                break;
            }
            let key = n.key_at(d);
            if key.is_some() && key != last {
                items += 1;
                last = key;
            }
            first = k;
        }
        let start = self.format.list_start(&self.nodes[first], d).unwrap_or(1);
        start + items.saturating_sub(1)
    }

    /// The leaves an indent or outdent moves: the items at depth `d` (the
    /// innermost item of the first selected leaf) that the selection
    /// touches, with all their leaves. `(lo, hi, d)`, `hi` inclusive.
    fn moved_items(&self) -> Option<(usize, usize, usize)> {
        let (_, _, ia, ib) = self.span(self.selection?)?;
        let first = &self.nodes[ia];
        let d = first.innermost_item()?;
        let list = first.path[d - 1].key();
        let item_of = |n: &Node| n.key_at(d).filter(|_| n.key_at(d - 1) == Some(list));
        let mut lo = ia;
        while lo > 0 && item_of(&self.nodes[lo - 1]) == item_of(first) {
            lo -= 1;
        }
        let mut hi = ia;
        while hi < ib && item_of(&self.nodes[hi + 1]).is_some() {
            hi += 1;
        }
        let last = item_of(&self.nodes[hi]);
        while hi + 1 < self.nodes.len() && item_of(&self.nodes[hi + 1]) == last {
            hi += 1;
        }
        Some((lo, hi, d))
    }

    /// Tab: each list item of the selection becomes a child of the item
    /// before it. The first item of a list cannot go deeper. `None` when
    /// nothing changed.
    pub fn indent(&mut self) -> Option<Change> {
        let (lo, hi, d) = self.moved_items()?;
        let list = self.nodes[lo].path[d - 1].clone();
        let prev = self.nodes.get(lo.checked_sub(1)?)?;
        if prev.key_at(d - 1) != Some(list.key()) {
            return None;
        }
        let parent = prev.path[d].clone();
        let sub = match (prev.path.get(d + 1), list) {
            (Some(c @ Container::List { .. }), _) => c.clone(),
            (_, Container::List { ordered, tight, .. }) => Container::List {
                key: self.ids.key(),
                ordered,
                tight,
            },
            _ => return None,
        };
        let nodes: Vec<Node> = self.nodes[lo..=hi]
            .iter()
            .map(|n| {
                let mut m = n.clone();
                m.path.splice(d..d, [parent.clone(), sub.clone()]);
                m.dirty = true;
                m
            })
            .collect();
        self.commit(lo..hi + 1, nodes, self.selection, EditKind::Structure)
    }

    /// Shift-Tab: each list item of the selection moves one list out; an
    /// item of a top-level list becomes top-level blocks. The items after
    /// it in its list become its children. `None` when nothing changed.
    pub fn outdent(&mut self) -> Option<Change> {
        let (lo, hi, d) = self.moved_items()?;
        let sub = self.nodes[lo].path[d - 1].key();
        let nested = d >= 2 && self.nodes[lo].path[d - 2].is_item();
        let mut nodes: Vec<Node> = Vec::new();
        let mut end = hi;
        for n in &self.nodes[lo..=hi] {
            let mut m = n.clone();
            if nested {
                // The parent item and the list in it go; the item stays.
                m.path.drain(d - 2..d);
            } else {
                // Out of the list: no item, no list.
                m.path.drain(d - 1..=d);
                m.syntax.task = None;
            }
            m.dirty = true;
            if m.path.is_empty() && m.is_text() {
                m.syntax = n.syntax.line_ends();
            }
            nodes.push(m);
        }
        if nested {
            // The rest of the list goes under the moved item.
            let own = self.nodes[hi].path[d].clone();
            while let Some(n) = self.nodes.get(end + 1) {
                if n.key_at(d - 1) != Some(sub) {
                    break;
                }
                let mut m = n.clone();
                m.path[d - 2] = own.clone();
                m.dirty = true;
                nodes.push(m);
                end += 1;
            }
        }
        self.commit(lo..end + 1, nodes, self.selection, EditKind::Structure)
    }

    /// Checks or unchecks the task box of the item whose first leaf is
    /// `node`, or with `None` of every task item in the selection (all
    /// become checked unless all are checked already).
    pub fn toggle_task(&mut self, node: Option<NodeId>) -> Option<Change> {
        let range = match node {
            Some(id) => {
                let i = self.index_of(id)?;
                i..i + 1
            }
            None => {
                let (a, b) = self.ordered(self.selection?);
                self.index_of(a.node)?..self.index_of(b.node)? + 1
            }
        };
        let tasks: Vec<usize> = range
            .clone()
            .filter(|&i| self.nodes[i].syntax.task.is_some())
            .collect();
        if tasks.is_empty() {
            return None;
        }
        let on = !tasks.iter().all(|&i| self.nodes[i].task() == Some(true));
        let mut nodes = self.nodes[range.clone()].to_vec();
        for &i in &tasks {
            let n = &mut nodes[i - range.start];
            if let Some(t) = n.syntax.task.as_mut() {
                if t.checked != on {
                    t.checked = on;
                    n.dirty = true;
                }
            }
        }
        self.commit(range, nodes, self.selection, EditKind::Format)
    }

    /// The link around byte `at` of leaf `i`: inside it, or at its end.
    fn link_around(&self, i: usize, at: usize) -> Option<(Range<usize>, Arc<str>)> {
        let rich = self.nodes[i].rich()?;
        let runs: Vec<(Range<usize>, Option<Arc<str>>)> =
            rich.runs().map(|(r, m)| (r, m.link.clone())).collect();
        let k = runs
            .iter()
            .position(|(r, l)| l.is_some() && r.start <= at && at < r.end)
            .or_else(|| runs.iter().position(|(r, l)| l.is_some() && r.end == at))?;
        let url = runs[k].1.clone()?;
        let (mut a, mut b) = (k, k);
        while a > 0 && runs[a - 1].1.as_ref() == Some(&url) {
            a -= 1;
        }
        while b + 1 < runs.len() && runs[b + 1].1.as_ref() == Some(&url) {
            b += 1;
        }
        Some((runs[a].0.start..runs[b].0.end, url))
    }

    /// The link at a collapsed caret (inside it, or at its end) or the one
    /// link that covers a range selection: its start, end and URL. For the
    /// ⌘K dialog.
    pub fn link_at_caret(&self) -> Option<(Pos, Pos, Arc<str>)> {
        let sel = self.selection?;
        let (a, b) = self.ordered(sel);
        let i = self.index_of(a.node)?;
        let (range, url) = self.link_around(i, a.byte)?;
        if !sel.is_collapsed() && (a.node != b.node || b.byte > range.end || a.byte < range.start) {
            return None;
        }
        let pos = |byte| Pos { node: a.node, byte };
        Some((pos(range.start), pos(range.end), url))
    }

    /// Sets the link of the text from `a` to `b` (`None` removes it).
    fn link_range(&mut self, a: Pos, b: Pos, url: Option<Arc<str>>) -> Option<Change> {
        let (ia, ib) = (self.index_of(a.node)?, self.index_of(b.node)?);
        let (nodes, changed) = self.with_marks((a, b, ia, ib), |m| m.link = url.clone());
        if !changed {
            return None;
        }
        self.commit(ia..ib + 1, nodes, self.selection, EditKind::Format)
    }

    /// ⌘K: makes the selection a link to `url`; with a collapsed caret in a
    /// link, changes that link's URL. An empty `url` removes the link.
    pub fn set_link(&mut self, url: &str) -> Option<Change> {
        let Some(sel) = self.selection else {
            return self.table_set_link(url);
        };
        let url = (!url.is_empty()).then(|| Arc::<str>::from(url));
        if sel.is_collapsed() {
            let (a, b, _) = self.link_at_caret()?;
            return self.link_range(a, b, url);
        }
        let (a, b) = self.ordered(sel);
        self.link_range(a, b, url)
    }

    /// Removes the links in the selection, or the link at a collapsed
    /// caret.
    pub fn remove_link(&mut self) -> Option<Change> {
        self.set_link("")
    }

    /// ⌘K with nothing selected: inserts `text` at the caret as a link to
    /// `url`, in one transaction. With a range selection it is `set_link`.
    /// Typing after it is not part of the link.
    pub fn insert_link(&mut self, text: &str, url: &str) -> Option<Change> {
        let Some(sel) = self.selection else {
            return self.table_insert_link(text, url);
        };
        if !sel.is_collapsed() {
            return self.set_link(url);
        }
        if text.is_empty() || url.is_empty() {
            return None;
        }
        let (i, at) = self.caret_pos()?;
        let node = &self.nodes[i];
        let old = node.rich()?;
        let at = floor_boundary(old.text(), at);
        let (marks, after) = link_marks(old, at, url);
        let mut rich = old.clone();
        rich.insert(at, text, marks);
        let caret = self.caret_at(node.id, at + text.len());
        let new = with_rich(node, rich);
        let c = self.commit(i..i + 1, vec![new], caret, EditKind::Format);
        self.pending = Some(after);
        c
    }

    /// Shift+Enter: a hard line break at the caret (a `\n` in the text,
    /// see `Rich`), replacing the selection. A new break is written as a
    /// backslash.
    pub fn insert_line_break(&mut self) -> Option<Change> {
        let now = Instant::now();
        self.selection?;
        let deleted = self.delete_selection(now);
        let (i, at) = self.caret_pos()?;
        let node = &self.nodes[i];
        let old = node.rich()?;
        let at = floor_boundary(old.text(), at);
        let mut marks = old.marks_at(at);
        marks.code = false;
        let mut rich = old.clone();
        rich.insert_hard_break(at, HardBreak::Backslash, marks);
        let after = self.caret_at(node.id, at + 1);
        let new = with_rich(node, rich);
        let c = self.commit_at(i..i + 1, vec![new], after, EditKind::Structure, now);
        Some(Change::after(deleted, c))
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
        mut nodes: Vec<Node>,
        after: Option<Selection>,
        kind: EditKind,
    ) -> Change {
        let end = range.end.min(self.nodes.len());
        let start = range.start.min(end);
        if nodes.is_empty() && end - start == self.nodes.len() {
            nodes.push(Node::paragraph(self.ids.node(), Vec::new()));
        }
        let tx = self.build(start..end, nodes, after, kind);
        self.apply_at(tx, Instant::now())
    }
}
