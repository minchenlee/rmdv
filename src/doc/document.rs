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
    Container, Ids, ItemMarker, Kind, Marker, Node, NodeId, Pos, Refs, Role, Selection, Syntax,
    TableSelection, TaskBox,
};
use super::rich::{HardBreak, MarkKind, Marks, Rich};
use super::rich_blocks::push_links;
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
    /// The link definitions of the file, when it has any.
    pub(crate) refs: Option<Arc<Refs>>,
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

pub(super) fn text_node(node: &Node) -> Option<(Role, &Rich)> {
    match &node.kind {
        Kind::Text { role, rich } => Some((*role, rich)),
        _ => None,
    }
}

pub(super) fn with_rich(node: &Node, rich: Rich) -> Node {
    let role = node.role().unwrap_or(Role::Paragraph);
    let mut n = node.clone();
    n.kind = Kind::Text { role, rich };
    n.dirty = true;
    n
}

/// An empty paragraph that is not the start of a list item: it writes
/// nothing.
pub(super) fn is_void(n: &Node) -> bool {
    n.role() == Some(Role::Paragraph) && n.is_blank_text() && (!n.is_item() || is_later_leaf(n))
}

/// `n` is a leaf of an item that another leaf starts, as its prefixes were
/// last brought in line (`Format::relevel`).
pub(super) fn is_later_leaf(n: &Node) -> bool {
    n.path
        .iter()
        .zip(&n.syntax.levels)
        .rfind(|(c, _)| matches!(c, Container::Item { .. }))
        .is_some_and(|(c, l)| l.key == c.key() && l.first == l.cont)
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
fn item_starts_at(prev: Option<&Node>, n: &Node, d: usize) -> bool {
    let key = n.path[d].key();
    prev.and_then(|p| p.path.get(d))
        .is_none_or(|c| c.key() != key)
}

/// `item_starts_at` for every item of the path of `n`.
fn item_starts(prev: Option<&Node>, n: &Node) -> Vec<bool> {
    (0..n.path.len())
        .filter(|&d| matches!(n.path[d], Container::Item { .. }))
        .map(|d| item_starts_at(prev, n, d))
        .collect()
}

/// `a` is the first leaf of an item, with no text, and `b` is in that item
/// too. An empty quote in an item is written as an empty item.
pub(super) fn is_empty_head(a: &Node, b: &Node) -> bool {
    let quotes = a.path.iter().rev();
    let n = a.path.len()
        - quotes
            .take_while(|c| matches!(c, Container::Quote { .. }))
            .count();
    n > 0
        && matches!(a.path[n - 1], Container::Item { .. })
        && b.path
            .get(n - 1)
            .is_some_and(|c| c.key() == a.path[n - 1].key())
        && a.is_blank_text()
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
        if n.path.get(d - 1).map(Container::key) != Some(list) {
            last = None;
            continue;
        }
        let Some(k) = n.path.get(d).map(Container::key) else {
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

impl Document {
    /// Parses `source`. Every node is clean. A document with no node gets
    /// one empty paragraph, so a caret has a place.
    pub fn parse(source: &str, format: Arc<dyn Format>) -> Self {
        let mut ids = Ids::default();
        let parsed = format.parse(source, &mut ids);
        let refs = Some(format.refs(source)).filter(|r| !r.is_empty());
        let mut doc = Document {
            format,
            prefix: parsed.prefix,
            nodes: parsed.nodes,
            ids,
            history: History::default(),
            selection: None,
            table_selection: None,
            pending: None,
            refs: refs.map(Arc::new),
        };
        doc.ensure_node();
        debug_assert_eq!(doc.markdown(), source);
        doc
    }

    fn ensure_node(&mut self) {
        if self.nodes.is_empty() {
            let node = self.empty_node();
            self.nodes.push(node);
        }
    }

    /// The paragraph a document without text holds.
    pub(super) fn empty_node(&mut self) -> Node {
        Node {
            id: self.ids.node(),
            path: Vec::new(),
            kind: Kind::Text {
                role: Role::Paragraph,
                rich: Rich::default(),
            },
            raw: String::new(),
            gap: String::new(),
            dirty: false,
            syntax: Syntax::default(),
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
        let selection = selection.map(|s| self.off_formulas(s));
        if selection != self.selection {
            self.history.seal();
            self.pending = None;
        }
        if selection.is_some() {
            self.table_selection = None;
        }
        self.selection = selection;
    }

    /// The selection with the whole of a formula at each end: nothing goes
    /// into one. A caret inside one goes to its nearer end.
    fn off_formulas(&self, sel: Selection) -> Selection {
        let rich = |p: Pos| self.node(p.node).and_then(Node::rich);
        let at = |p: Pos, byte: usize| Pos { byte, ..p };
        if sel.is_collapsed() {
            let p = sel.head;
            return rich(p).map_or(sel, |r| {
                Selection::caret(at(p, r.off_formulas(p.byte..p.byte).start))
            });
        }
        let (a, _) = self.ordered(sel);
        let out = |p: Pos| {
            let end = |f: Range<usize>| if p == a { f.start } else { f.end };
            let formula = rich(p).and_then(|r| r.formula_at(p.byte));
            formula.map_or(p, |f| at(p, end(f)))
        };
        Selection {
            anchor: out(sel.anchor),
            head: out(sel.head),
        }
    }

    pub fn table_selection(&self) -> Option<TableSelection> {
        self.table_selection
    }

    /// Sets or clears the active selection/caret inside a `Kind::Table` cell.
    /// When `Some`, clears the regular node selection (`selection()`).
    pub fn set_table_selection(&mut self, selection: Option<TableSelection>) {
        let selection = selection.map(|mut s| {
            let cell = self.node(s.node).and_then(|n| n.table()?.cell(s.cell));
            if let Some(cell) = cell {
                let r = cell.off_formulas(s.anchor.min(s.head)..s.anchor.max(s.head));
                (s.anchor, s.head) = if s.anchor <= s.head {
                    (r.start, r.end)
                } else {
                    (r.end, r.start)
                };
            }
            s
        });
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

    /// Plain text of the selection, without markers. Leaves are joined by
    /// a line end; an opaque leaf gives its source.
    pub fn selected_text(&self) -> Option<String> {
        if self.selection.is_none() {
            return self.table_selected_text();
        }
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
                // Code from the endpoints on, the edges a range delete
                // keeps (lead decision B, review r2 #3).
                None => match &node.kind {
                    Kind::Code { text, .. } => {
                        let from = if i == ia {
                            floor_boundary(text, a.byte)
                        } else {
                            0
                        };
                        let to = if i == ib {
                            floor_boundary(text, b.byte)
                        } else {
                            text.len()
                        };
                        parts.push(text.get(from..to.max(from))?.to_string());
                    }
                    _ => parts.push(self.format.opaque_plain(node)),
                },
            }
        }
        Some(parts.join("\n"))
    }

    /// Replaces nodes without touching the history.
    fn splice(&mut self, tx: &Transaction) -> (Vec<Node>, Option<String>, Change) {
        let prefix = tx
            .prefix
            .clone()
            .map(|p| std::mem::replace(&mut self.prefix, p));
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
        self.table_selection = tx.after_table;
        if prefix.is_some() || self.definitions(&old) != self.definitions(&tx.nodes) {
            self.read_refs();
        }
        (old, prefix, change)
    }

    /// The parts of `nodes` that may hold link definitions.
    fn definitions(&self, nodes: &[Node]) -> Vec<String> {
        let mut out = Vec::new();
        for n in nodes {
            if n.kind == Kind::Opaque {
                out.push(self.written(n).into_owned());
            }
            out.push(n.gap.clone());
        }
        out.retain(|s| s.contains("]:"));
        out
    }

    fn read_refs(&mut self) {
        let refs = Some(self.format.refs(&self.markdown())).filter(|r| !r.is_empty());
        self.refs = refs.map(Arc::new);
    }

    /// Tells the text of a transaction the link definitions of the file. A
    /// leaf from elsewhere whose definition says something else here is
    /// written again.
    fn tell_refs(&self, nodes: &mut [Node]) {
        for n in nodes {
            if self.refs.is_none() && n.syntax.refs.is_none() || n.is_opaque() {
                continue;
            }
            if self.refs != n.syntax.refs {
                n.syntax.refs = match (&self.refs, &n.syntax.refs) {
                    (Some(own), Some(new)) => Some(Arc::new(own.with(new))),
                    (own, new) => own.clone().or_else(|| new.clone()),
                };
            }
            if !n.dirty {
                let mut fit = n.clone();
                self.format.fit_text(&mut fit);
                if fit.kind != n.kind {
                    *n = fit;
                    n.dirty = true;
                }
            }
        }
    }

    /// Applies a transaction and records it for undo.
    pub fn apply(&mut self, tx: Transaction) -> Change {
        self.apply_at(tx, Instant::now())
    }

    /// `apply` with an explicit time, for the typing merge rule.
    pub fn apply_at(&mut self, tx: Transaction, now: Instant) -> Change {
        let (old, prefix, change) = self.splice(&tx);
        let undo = Transaction {
            range: change.range.clone(),
            nodes: old,
            before: tx.after,
            after: tx.before,
            before_table: tx.after_table,
            after_table: tx.before_table,
            kind: tx.kind,
            prefix,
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
        Some(self.splice(&tx).2)
    }

    pub fn redo(&mut self) -> Option<Change> {
        if self.history.in_group() {
            return None;
        }
        let tx = self.history.pop_redo()?;
        self.pending = None;
        Some(self.splice(&tx).2)
    }

    /// Replaces the content with a new parse of `source` (the file changed
    /// on disk). Matched nodes keep their ids (spec 4.2); the history is
    /// cleared and the new state is the saved point. The caret is kept
    /// when its node survives.
    pub fn reload(&mut self, source: &str) -> Change {
        let (prefix, nodes) = self.parse_beside(source);
        let new_ids: HashSet<NodeId> = nodes.iter().map(|n| n.id).collect();
        let removed = self
            .nodes
            .iter()
            .map(|n| n.id)
            .filter(|id| !new_ids.contains(id))
            .collect();
        self.prefix = prefix;
        self.nodes = nodes;
        self.ensure_node();
        self.read_refs();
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

    /// `source` parsed: the text before the first node, and the nodes,
    /// with the ids of the nodes here that write the same text.
    pub(super) fn parse_beside(&mut self, source: &str) -> (String, Vec<Node>) {
        let mut parsed = self.format.parse(source, &mut self.ids);
        // A dirty node is matched by the text it writes, not its old raw.
        let old: Vec<(NodeId, String)> = self
            .nodes
            .iter()
            .map(|n| (n.id, self.written(n).into_owned()))
            .collect();
        match_ids(&old, &mut parsed.nodes);
        (parsed.prefix, parsed.nodes)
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
        if !self.format.blank_gap(&a.gap) {
            let lead = a.gap.len() - a.gap.trim_start().len();
            let have = ends + a.gap[..lead].matches('\n').count();
            let need = if self.format.continues(a) { 2 } else { 1 };
            for _ in have..need {
                a.gap.insert_str(0, eol);
            }
            // A list or an underline must not follow the text directly.
            let ending = a.gap.trim_end().len();
            if b.is_item() && a.gap[ending..].matches('\n').count() < 2 {
                a.gap.push_str(eol);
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
        // The columns before the markers are those of the items around the
        // quote, and may be others now.
        let lead = |g: &str| {
            let l = g.lines().find(|l| !l.trim().is_empty())?;
            Some(l.len() - l.trim_start().len())
        };
        // A blank line with no marker ends the quote.
        let bare = a.gap.lines().skip(1 - ends).any(|l| l.trim().is_empty());
        if markers(&a.gap).iter().any(|m| !want.contains(m))
            || (!want.is_empty() && bare)
            || (!want.is_empty() && lead(&a.gap) != lead(sep))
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
        let same_item = matches!(
            a.path
                .iter()
                .zip(&b.path)
                .take_while(|(x, y)| x.key() == y.key())
                .last(),
            Some((Container::Item { .. }, _))
        );
        let common = a
            .path
            .iter()
            .zip(&b.path)
            .take_while(|(x, y)| x.key() == y.key())
            .count();
        let empty_item_head = is_empty_head(a, b);
        let in_quote = a.path[..common]
            .iter()
            .any(|c| matches!(c, Container::Quote { .. }));
        if sep.is_empty()
            && a.gap.matches('\n').count() + ends > 1
            && (!same_item || empty_item_head || in_quote)
        {
            a.gap.clear();
            if ends == 0 {
                a.gap.push_str(eol);
            }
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
        let empty = Node::is_blank_text;
        let shape = |x: &Node, y: &Node| {
            x.path == y.path
                && x.role() == y.role()
                && is_void(x) == is_void(y)
                && empty(x) == empty(y)
                && self.format.interrupts(x) == self.format.interrupts(y)
                && x.callout().is_some() == y.callout().is_some()
        };
        let Some(i) = self.index_of(a.id) else {
            return false;
        };
        let old_a = &self.nodes[i];
        let Some(old_b) = self.nodes[i + 1..].iter().find(|n| !is_void(n)) else {
            return false;
        };
        (a.gap.is_empty() || !is_empty_head(a, b))
            && old_b.id == b.id
            && old_a.gap == a.gap
            && shape(old_a, a)
            && shape(old_b, b)
            && (a.callout().is_none() || !a.gap.is_empty() || self.format.reads_apart(a, b))
    }

    /// The gap after the last leaf that is written.
    fn fix_last(&self, a: &mut Node) {
        let untouched = self
            .node(a.id)
            .is_some_and(|o| o.gap == a.gap && o.path == a.path && o.role() == a.role());
        if untouched || a.gap.is_empty() {
            return;
        }
        if !self.format.blank_gap(&a.gap) {
            self.fix_gap(a, &a.clone());
        } else if !a.gap.trim().is_empty() {
            // Markers of a quote that is gone.
            a.gap.clear();
        }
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
        self.keep_definitions(&range, &mut nodes);
        self.adopt(&mut range, &mut nodes);
        self.join_sublists(&mut range, &mut nodes);
        self.place_callouts(&mut range, &mut nodes);
        self.relevel(&mut range, &mut nodes);
        self.tell_refs(&mut nodes);
        self.respell(&range, &mut nodes);
        self.fit_indent(&range, &mut nodes);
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
                if self.format.blank_gap(&nodes[k].gap) {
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
            } else {
                self.fix_last(&mut nodes[k]);
            }
        }
        let mut range = start..range.end;
        self.retighten(&mut nodes, &mut range);
        self.split_lists(&mut nodes, &mut range);
        self.guard_opening(&mut nodes, &mut range);
        Transaction {
            range,
            nodes,
            before: self.selection,
            after,
            before_table: self.table_selection,
            after_table: None,
            kind,
            prefix: None,
        }
    }

    /// A link definition in the gaps of the leaves that `nodes` take the
    /// place of goes after the last of them, unless one of them has it.
    fn keep_definitions(&self, range: &Range<usize>, nodes: &mut [Node]) {
        let end = range.end.min(self.nodes.len());
        for old in &self.nodes[range.start.min(end)..end] {
            let text = old.gap.trim();
            if !text.contains("]:") || self.format.blank_gap(&old.gap) {
                continue;
            }
            let kept = |n: &Node| n.gap.contains(text) || n.raw.contains(text);
            if nodes.iter().any(kept) {
                continue;
            }
            if let Some(last) = nodes.last_mut() {
                last.gap.push_str(&old.gap);
            }
        }
    }

    /// See `Format::guard_opening`. The first leaf joins the transaction
    /// when it must change.
    fn guard_opening(&self, nodes: &mut Vec<Node>, range: &mut Range<usize>) {
        if !matches!(self.prefix.as_str(), "" | "\u{feff}") {
            return;
        }
        let all = || {
            self.nodes[..range.start]
                .iter()
                .chain(nodes.iter())
                .chain(&self.nodes[range.end..])
        };
        let Some(at) = all().position(|n| !is_void(n)) else {
            return;
        };
        let mut first = all().nth(at).unwrap().clone();
        if !matches!(first.kind, Kind::Rule) {
            return;
        }
        let was = first.syntax.rule_marker.clone();
        let rest: Vec<Cow<'_, str>> = all().skip(at + 1).map(|n| self.written(n)).collect();
        self.format
            .guard_opening(&mut first, &mut rest.iter().map(|t| t.as_ref()));
        if first.syntax.rule_marker == was {
            return;
        }
        if at < range.start {
            nodes.splice(0..0, self.nodes[at..range.start].iter().cloned());
            range.start = at;
        } else if at >= range.start + nodes.len() {
            let to = range.end + at - range.start - nodes.len();
            nodes.extend(self.nodes[range.end..=to].iter().cloned());
            range.end = to + 1;
        }
        nodes[at - range.start] = first;
    }

    /// Gives the leaves of an item whose first leaf went away a place: its
    /// sublists and later paragraphs follow the leaf now before them. A
    /// first leaf goes away when it is merged, deleted, split, or made a
    /// block outside the list; without this the leaves after it would be an
    /// item that starts with a sublist (`- - b`).
    fn adopt(&self, range: &mut Range<usize>, nodes: &mut Vec<Node>) {
        let first = range.start;
        // An item that is in another list now takes all its leaves along.
        let mut k = (first == 0) as usize;
        while k <= nodes.len() {
            let prev = match k.checked_sub(1) {
                Some(p) => &nodes[p],
                None => &self.nodes[first - 1],
            };
            let Some(n) = nodes.get(k).or_else(|| self.nodes.get(range.end)) else {
                break;
            };
            let d = n
                .path
                .iter()
                .zip(&prev.path)
                .rposition(|(x, y)| matches!(x, Container::Item { .. }) && x.key() == y.key());
            let other =
                |x: &[Container], y: &[Container]| x.iter().zip(y).any(|(x, y)| x.key() != y.key());
            match d.filter(|&d| other(&n.path[..d], &prev.path[..d])) {
                Some(d) => {
                    let mut n = n.clone();
                    n.path.splice(..d, prev.path[..d].iter().cloned());
                    n.dirty = true;
                    if k < nodes.len() {
                        nodes[k] = n;
                    } else {
                        nodes.push(n);
                        range.end += 1;
                    }
                }
                None if k >= nodes.len() => break,
                None => {}
            }
            k += 1;
        }
        // The items that lost their first leaf, and where their leaves go.
        let mut moved: Vec<(u64, Vec<Container>)> = Vec::new();
        let mut k = 0;
        let mut turns = 0;
        loop {
            let taken = k < nodes.len();
            let n = match nodes.get(k) {
                Some(n) => n,
                None => match self.nodes.get(range.end) {
                    Some(n) => n,
                    None => return,
                },
            };
            let prev = match k.checked_sub(1) {
                Some(p) => nodes.get(p),
                None => first.checked_sub(1).map(|p| &self.nodes[p]),
            };
            let known = n
                .path
                .iter()
                .enumerate()
                .find_map(|(d, c)| Some((d, moved.iter().find(|m| m.0 == c.key())?.1.clone())));
            let found = known.or_else(|| {
                let d = self.orphan_at(prev, n, nodes, k, range)?;
                let base = match prev {
                    Some(p) if matches!(p.path.get(d), Some(Container::Item { .. })) => {
                        p.path[..=d].to_vec()
                    }
                    Some(p) => p.path.clone(),
                    None => n.path[..d.saturating_sub(1)].to_vec(),
                };
                moved.push((n.path[d].key(), base.clone()));
                Some((d, base))
            });
            let Some((d, base)) = found else {
                if !taken {
                    return;
                }
                turns = 0;
                k += 1;
                continue;
            };
            let path = [&base[..], &n.path[d + 1..]].concat();
            if taken {
                nodes[k].path = path;
                nodes[k].dirty = true;
            } else {
                let mut n = n.clone();
                n.path = path;
                n.dirty = true;
                nodes.push(n);
                range.end += 1;
            }
            // Items further in may have lost their first leaf too.
            turns += 1;
            if turns > nodes[k].path.len() {
                turns = 0;
                k += 1;
            }
        }
    }

    /// The index in the path of `n` (number `k` of the new `nodes`, or right
    /// after them) of an item that `n` did not start but would start now,
    /// after the leaf that did is gone from it.
    fn orphan_at(
        &self,
        prev: Option<&Node>,
        n: &Node,
        nodes: &[Node],
        k: usize,
        range: &Range<usize>,
    ) -> Option<usize> {
        if !n.is_item() {
            return None;
        }
        let i = self.index_of(n.id)?;
        let before = i.checked_sub(1).map(|p| &self.nodes[p]);
        (0..n.path.len()).find(|&d| {
            let key = n.path[d].key();
            // At another depth when a container outside it went away.
            let has = |x: &Node| x.path.iter().any(|c| c.key() == key);
            if !matches!(n.path[d], Container::Item { .. })
                || prev.is_some_and(has)
                || !before.is_some_and(has)
            {
                return false;
            }
            let Some(head) = self.nodes.iter().find(|x| has(x)) else {
                return false;
            };
            // An item with no text of its own (`1. 1. a`) lost nothing.
            let at = head.path.iter().position(|c| c.key() == key);
            if at.is_some_and(|d| matches!(head.path.get(d + 1), Some(Container::List { .. }))) {
                return false;
            }
            // Moved above the first leaf, `n` starts the item itself.
            let head = Some(head.id);
            let later = nodes.iter().skip(k + 1).chain(&self.nodes[range.end..]);
            !later.into_iter().any(|x| Some(x.id) == head && has(x))
        })
    }

    /// Two lists of one kind that an edit put next to each other inside a
    /// container read as one list: they become one.
    fn join_sublists(&self, range: &mut Range<usize>, nodes: &mut Vec<Node>) {
        let mut k = 0;
        while k <= nodes.len() {
            let a = match k.checked_sub(1) {
                Some(p) => nodes.get(p),
                None => range.start.checked_sub(1).map(|p| &self.nodes[p]),
            };
            let b = nodes.get(k).or_else(|| self.nodes.get(range.end));
            k += 1;
            let (Some(a), Some(b)) = (a, b) else {
                continue;
            };
            let c = a
                .path
                .iter()
                .zip(&b.path)
                .take_while(|(x, y)| x.key() == y.key())
                .count();
            let (
                Some(Container::List { ordered: x, .. }),
                Some(Container::List { ordered: y, .. }),
            ) = (a.path.get(c), b.path.get(c))
            else {
                continue;
            };
            let were_neighbours = || {
                let (i, j) = (self.index_of(a.id), self.index_of(b.id));
                i.zip(j).is_some_and(|(i, j)| {
                    i + 1 == j && self.nodes[i].path == a.path && self.nodes[j].path == b.path
                })
            };
            if c == 0 || x != y || !self.format.blank_gap(&a.gap) || were_neighbours() {
                continue;
            }
            let (list, old) = (a.path[c].clone(), b.path[c].key());
            let has = |n: &Node| n.path.get(c).is_some_and(|x| x.key() == old);
            while let Some(n) = self.nodes.get(range.end).filter(|n| has(n)) {
                nodes.push(n.clone());
                range.end += 1;
            }
            for n in nodes[k - 1..].iter_mut().filter(|n| has(n)) {
                n.path[c] = list.clone();
                n.dirty = true;
            }
        }
    }

    /// Only a paragraph that starts a quote is the title of a callout: a
    /// leaf that moved, or has another in front of it now, is text. That
    /// can happen to the leaf right after the range too.
    fn place_callouts(&self, range: &mut Range<usize>, nodes: &mut Vec<Node>) {
        let stays = |prev: Option<&Node>, n: &Node| match n.path.last() {
            Some(quote @ Container::Quote { .. }) => {
                n.role() == Some(Role::Paragraph)
                    && prev.is_none_or(|p| p.path.iter().all(|c| c.key() != quote.key()))
            }
            _ => false,
        };
        let before = range.start.checked_sub(1).map(|p| &self.nodes[p]);
        for k in 0..nodes.len() {
            let prev = k.checked_sub(1).map(|p| &nodes[p]).or(before);
            if nodes[k].callout().is_some() && !stays(prev, &nodes[k]) {
                nodes[k].syntax.callout = None;
                nodes[k].dirty = true;
            }
        }
        if let Some(next) = self.nodes.get(range.end).filter(|n| n.callout().is_some()) {
            if !stays(nodes.last().or(before), next) {
                let mut next = next.clone();
                next.syntax.callout = None;
                next.dirty = true;
                nodes.push(next);
                range.end += 1;
            }
        }
    }

    /// Works out how each edited text leaf is written, from the leaves it
    /// takes the place of (`Format::respell`).
    fn respell(&self, range: &Range<usize>, nodes: &mut [Node]) {
        // More leaves than any split or merge has: a paste or a change of
        // many leaves, where each comes from itself or is new.
        const NEAR: usize = 4;
        let end = range.end.min(self.nodes.len());
        let replaced = &self.nodes[range.start.min(end)..end];
        for n in nodes.iter_mut().filter(|n| n.dirty) {
            self.format.fit_text(n);
            if !n.is_text() {
                continue;
            }
            let old: Vec<&Node> = match replaced.iter().find(|o| o.id == n.id) {
                Some(own) if own.rich() == n.rich() || replaced.len() > NEAR => vec![own],
                Some(_) => replaced.iter().collect(),
                None if replaced.len() <= NEAR => replaced.iter().collect(),
                None => Vec::new(),
            };
            self.format.respell(n, &old);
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
        // The first leaf of an item has another marker now, of another width.
        let other_width =
            |prev: Option<&Node>, n: &Node| {
                prev.is_some_and(|p| {
                    p.syntax.levels.iter().zip(&n.syntax.levels).any(|(x, y)| {
                        x.key == y.key && x.cont.trim().is_empty() && x.cont != y.cont
                    })
                })
            };
        // Items that moved left, whose later leaves move too.
        let mut shifted: Vec<u64> = Vec::new();
        let mut k = 0;
        loop {
            if k == nodes.len() {
                // The next leaf that is written may have to move as well.
                let Some(rel) = self.nodes[range.end..].iter().position(|n| !is_void(n)) else {
                    return;
                };
                let next = &self.nodes[range.end + rel];
                let last = nodes.last();
                let wide = rel == 0 && !nodes.is_empty() && other_width(last, next);
                let moves = wide || next.path.iter().any(|c| shifted.contains(&c.key())) || {
                    let prev = nodes
                        .iter()
                        .rfind(|n| !is_void(n))
                        .or_else(|| self.nodes[..range.start].iter().rfind(|n| !is_void(n)));
                    prev.is_some_and(|p| self.format.avoid_list_swallow(p, &mut next.clone()))
                };
                if !moves {
                    return;
                }
                nodes.extend(self.nodes[range.end..=range.end + rel].iter().cloned());
                range.end += rel + 1;
            }
            let prev = before(k, nodes);
            if !nodes[k].dirty
                && (nodes[k].path.iter().any(|c| shifted.contains(&c.key()))
                    || other_width(prev.as_ref(), &nodes[k])
                    || old_starts(&nodes[k])
                        .is_some_and(|o| o != item_starts(prev.as_ref(), &nodes[k])))
            {
                nodes[k].dirty = true;
            }
            if nodes[k].dirty {
                let mut n = nodes[k].clone();
                let seq = || {
                    self.nodes[..range.start]
                        .iter()
                        .chain(nodes.iter())
                        .chain(&self.nodes[range.end.min(self.nodes.len())..])
                };
                let v = range.start + k;
                let starts = |d: usize| item_starts_at(prev.as_ref(), &nodes[k], d);
                let item = |d: usize| item_place(seq(), v, &nodes[k], d);
                let around = Around {
                    prev: prev.as_ref(),
                    starts: &starts,
                    item: &item,
                };
                self.format.relevel(&mut n, &around);
                nodes[k] = n;
            }
            let written = nodes[..k]
                .iter()
                .rfind(|n| !is_void(n))
                .or_else(|| self.nodes[..range.start].iter().rfind(|n| !is_void(n)))
                .cloned();
            if !is_void(&nodes[k]) {
                if let Some(prev) = written {
                    if self.format.avoid_list_swallow(&prev, &mut nodes[k]) {
                        let has = |c: &&Container| prev.path.iter().all(|p| p.key() != c.key());
                        let first = nodes[k].path.iter().filter(has);
                        shifted.extend(
                            first
                                .filter(|c| matches!(c, Container::Item { .. }))
                                .map(Container::key),
                        );
                    }
                }
            }
            k += 1;
        }
    }

    /// See `Format::fit_indent`.
    fn fit_indent(&self, range: &Range<usize>, nodes: &mut [Node]) {
        let mut prev = self.nodes[..range.start]
            .iter()
            .rfind(|n| !is_void(n))
            .cloned();
        for n in nodes.iter_mut().filter(|n| !is_void(n)) {
            if let Some(prev) = prev.filter(|_| n.dirty && n.is_text()) {
                self.format.fit_indent(&prev, n);
            }
            prev = Some(n.clone());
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
                let common = a
                    .path
                    .iter()
                    .zip(&b.path)
                    .take_while(|(x, y)| x.key() == y.key())
                    .count();
                let inner = &a.path[d + 1..common.max(d + 1)];
                !inner
                    .iter()
                    .any(|c| matches!(c, Container::List { .. } | Container::Quote { .. }))
                    && self.format.has_blank_line(&a.gap)
            });
            if was != loose {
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
            for n in nodes.iter_mut() {
                for c in n.path.iter_mut() {
                    if let Container::List { key: k, tight, .. } = c {
                        if *k == key {
                            *tight = !loose;
                        }
                    }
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
                        // `v` is written; a leaf at an end may not be.
                        let at = written.iter().position(|w| m.contains(&w.0)).unwrap();
                        let till = written.iter().rposition(|w| m.contains(&w.0)).unwrap();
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
        let first = i.checked_sub(1).is_none_or(|p| {
            let own = node.path.last().map(Container::key);
            self.nodes[p].path.iter().all(|c| Some(c.key()) != own)
        });
        let fired = input_rules::run(
            self.format.input_rules(),
            node,
            first,
            caret,
            self.refs.as_deref(),
        )?;
        if fired.block == Some(BlockChange::Rule) {
            self.pending = None;
            return self.replace_with_rule(i, EditKind::InputRule, now);
        }
        if fired.block == Some(BlockChange::Code) {
            self.pending = None;
            return self.replace_with_code(i, "", fired.rich.text(), EditKind::InputRule, now);
        }
        let id = node.id;
        let mut new = with_rich(node, fired.rich);
        if fired.callout.is_some() {
            new.syntax.callout = fired.callout;
        } else if let Some(to) = fired.block {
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
        let pending = if fired.ended.is_some() || fired.link_ended {
            let mut m = new
                .rich()
                .map(|r| r.marks_at(fired.caret))
                .unwrap_or_default();
            if let Some(mark) = fired.ended {
                m.set(mark, false);
            }
            m.set_link(None);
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

    fn replace_with_code(
        &mut self,
        i: usize,
        lang: &str,
        body: &str,
        kind: EditKind,
        now: Instant,
    ) -> Option<Change> {
        let orig = self.nodes.get(i)?.clone();
        let lines: Vec<String> = if body.is_empty() {
            Vec::new()
        } else {
            body.split('\n').map(str::to_string).collect()
        };
        let mut code_node = self.format.make_code(
            orig.id,
            &lines,
            orig.path.clone(),
            orig.syntax.crlf,
            orig.syntax.no_eol,
        )?;
        if !lang.is_empty() {
            if let Kind::Code { lang: l, .. } = &mut code_node.kind {
                *l = lang.to_string();
            }
        }
        code_node.gap = orig.gap;
        let tx = self.build(i..i + 1, vec![code_node], self.caret_at(orig.id, 0), kind);
        Some(self.apply_at(tx, now))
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
            Some(BlockChange::Bullet) => {
                *role = Role::Paragraph;
                self.into_list(prev, i, node, false);
            }
            Some(BlockChange::Ordered) => {
                *role = Role::Paragraph;
                self.into_list(prev, i, node, true);
            }
            Some(BlockChange::Task) => {
                *role = Role::Paragraph;
                let in_item = matches!(node.path.last(), Some(Container::Item { .. }));
                let first = in_item
                    && self
                        .index_of(node.id)
                        .is_none_or(|k| self.item_markers(k).last().is_some_and(Option::is_some));
                if !in_item {
                    self.into_list(prev, i, node, false);
                } else if !first {
                    return;
                }
                node.syntax.task = Some(TaskBox {
                    checked: false,
                    raw: "[ ] ".into(),
                });
            }
            Some(BlockChange::Quote) => {
                *role = Role::Paragraph;
                // `- > [ ] a` is no task.
                node.syntax.task = None;
                node.path.push(Container::Quote {
                    key: self.ids.key(),
                });
            }
            Some(BlockChange::Rule | BlockChange::Code | BlockChange::Callout) => {}
            None => {
                *role = Role::Paragraph;
                // The innermost item (with its list) or quote goes. An
                // empty paragraph cannot be a later block of an item (it
                // writes nothing there): it leaves every list.
                let empty = node.rich().is_some_and(Rich::is_empty);
                let first_item = node
                    .path
                    .iter()
                    .position(|c| matches!(c, Container::Item { .. }));
                let deeper = node
                    .path
                    .iter()
                    .filter(|c| matches!(c, Container::Item { .. }))
                    .count()
                    > 1;
                match node.path.last() {
                    Some(Container::Item { .. }) if empty && deeper => {
                        node.path.truncate(first_item.unwrap_or(1) - 1);
                        node.syntax.task = None;
                    }
                    Some(Container::Item { .. }) => {
                        let d = node.path.len() - 1;
                        node.path.truncate(d.saturating_sub(1));
                        node.syntax.task = None;
                    }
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
    #[allow(clippy::wrong_self_convention)] // mutating helper, not a conversion
    fn into_list(&mut self, prev: Option<Node>, i: usize, node: &mut Node, ordered: bool) {
        if matches!(node.path.last(), Some(Container::Item { .. })) {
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

    pub(super) fn delete_selection(&mut self, now: Instant) -> Option<Change> {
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
            n.gap = kept_gaps(&*self.format, &self.nodes[ia..ib]) + &last.gap;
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
        // Backspace after a formula takes all of it.
        let sel = self.off_formulas(Selection {
            anchor: to,
            head: sel.head,
        });
        let (a, b) = self.ordered(sel);
        self.delete_between(a, b, now)
    }

    /// Enter: splits the node at the caret. In an empty list item, leaves
    /// the list.
    pub fn split(&mut self) -> Option<Change> {
        // After `![[Note]]` on a line of its own, the note is drawn there.
        let embeds = self
            .selection
            .filter(Selection::is_collapsed)
            .and_then(|_| {
                let (i, at) = self.caret_pos()?;
                let (role, rich) = text_node(&self.nodes[i])?;
                let whole = role == Role::Paragraph && at == rich.len();
                (whole && self.format.only_embeds(rich)).then(|| self.nodes[i].id)
            });
        let split = self.split_text()?;
        let Some(i) = embeds.and_then(|id| self.index_of(id)) else {
            return Some(split);
        };
        let mut node = self.nodes[i].clone();
        node.raw = self.written(&node).into_owned();
        node.kind = Kind::Opaque;
        let tx = self.build(i..i + 1, vec![node], self.selection, EditKind::InputRule);
        Some(split.then(self.apply_at(tx, Instant::now())))
    }

    fn split_text(&mut self) -> Option<Change> {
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
        if role == Role::Paragraph
            && at == rich.len()
            && !rich.is_empty()
            && rich.all(0..at, |m| !m.code)
        {
            if let Some(lang) = parse_fence_opener(rich.text()) {
                let lower = lang.to_ascii_lowercase();
                if !matches!(lower.as_str(), "mermaid" | "dot" | "graphviz") {
                    self.pending = None;
                    let c = self.replace_with_code(i, &lang, "", EditKind::InputRule, now)?;
                    return Some(match change {
                        Some(p) => p.then(c),
                        None => c,
                    });
                }
            }
        }
        let nested = node
            .path
            .iter()
            .rposition(|c| matches!(c, Container::Item { .. }))
            .is_some_and(|d| d >= 2 && matches!(node.path[d - 2], Container::Item { .. }));
        if rich.is_empty() && node.is_item() && nested {
            // A nested empty item goes one list out.
            self.selection = self.caret_at(node.id, 0);
            let c = self.outdent();
            return match (change, c) {
                (Some(p), Some(c)) => Some(p.then(c)),
                (p, c) => c.or(p),
            };
        }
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
            if at == 0 && !rich.is_empty() && is_later_leaf(&node) {
                // A later paragraph of an item becomes an item, with the
                // leaves after it.
                let mut own = node.clone();
                own.path = fresh_path(self);
                own.dirty = true;
                let tx = self.build(
                    i..i + 1,
                    vec![own],
                    self.caret_at(node.id, 0),
                    EditKind::Structure,
                );
                self.apply_at(tx, now)
            } else if at == 0 && !rich.is_empty() {
                // A new empty node above; the caret's node is unchanged.
                let id = self.ids.node();
                let mut path = fresh_path(self);
                if node.callout().is_some() {
                    // Above the callout, which still starts with its title.
                    path.pop();
                }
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
                        task: node.syntax.task.clone().map(|mut t| {
                            t.checked = false;
                            t
                        }),
                        callout: None,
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
            } else if at == rich.len()
                && node.is_item()
                && self.nodes.get(i + 1).is_some_and(|n| n.path == node.path)
            {
                // At the end of the first paragraph of an item with more:
                // they stay with it, and the new item comes after them.
                let own = node.path.last().map(Container::key);
                let d = node.path.len() - 1;
                let last = (i + 1..self.nodes.len())
                    .take_while(|&j| self.nodes[j].path.get(d).map(Container::key) == own)
                    .last()
                    .unwrap_or(i + 1);
                let mut end = self.nodes[last].clone();
                let id = self.ids.node();
                let mut syntax = node.syntax.clone();
                if let Some(t) = syntax.task.as_mut() {
                    t.checked = false;
                }
                syntax.no_eol = end.syntax.no_eol;
                if end.syntax.no_eol {
                    end.syntax.no_eol = false;
                    end.dirty = true;
                }
                let new = Node {
                    id,
                    path: fresh_path(self),
                    kind: Kind::Text {
                        role,
                        rich: Rich::default(),
                    },
                    raw: String::new(),
                    gap: std::mem::take(&mut end.gap),
                    dirty: true,
                    syntax,
                };
                let tx = self.build(
                    last..last + 1,
                    vec![end, new],
                    self.caret_at(id, 0),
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
                syntax.callout = None;
                // A new task item starts unchecked.
                if let Some(t) = syntax.task.as_mut() {
                    t.checked = false;
                }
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
        if matches!(&node.kind, Kind::Code { text, .. } if text.is_empty()) {
            return self.unwrap_code_to_paragraph(node.id);
        }
        let (role, _) = text_node(&node)?;
        // A later leaf of an item merges with the leaf before it: the
        // caret is not at the start of the item.
        let later = matches!(node.path.last(), Some(Container::Item { .. }))
            && self.item_markers(i).last().is_some_and(Option::is_none);
        let empty_nested = node.rich().is_some_and(Rich::is_empty)
            && node
                .path
                .iter()
                .filter(|c| matches!(c, Container::Item { .. }))
                .count()
                > 1;
        if role == Role::Paragraph && (later || empty_nested) {
            if let Some(c) = i.checked_sub(1).and_then(|p| self.merge(p, now)) {
                return Some(c);
            }
        }
        if role != Role::Paragraph || !node.path.is_empty() {
            let mut new = node.clone();
            if node.callout().is_some() {
                // The callout is a quote again.
                new.syntax.callout = None;
                new.dirty = true;
            } else if role != Role::Paragraph {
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
        let prev = i.checked_sub(1)?;
        if let Some(c) = self.merge(prev, now) {
            return Some(c);
        }
        // Backspace at the start of a paragraph right after a Divider (`---`)
        // or empty code block deletes that block directly; from an empty
        // paragraph right after a non-empty code block, removes the empty
        // paragraph and puts the caret at the end of the code block.
        match &self.nodes[prev].kind {
            Kind::Rule => {
                let kept = kept_gaps(&*self.format, &self.nodes[prev..prev + 1]);
                let mut cur = node;
                if !kept.is_empty() {
                    cur.gap = kept + &cur.gap;
                }
                let tx = self.build(
                    prev..i + 1,
                    vec![cur],
                    self.caret_at(self.nodes[i].id, 0),
                    EditKind::Delete,
                );
                Some(self.apply_at(tx, now))
            }
            Kind::Code { text, .. } if text.is_empty() => {
                let kept = kept_gaps(&*self.format, &self.nodes[prev..prev + 1]);
                let mut cur = node;
                if !kept.is_empty() {
                    cur.gap = kept + &cur.gap;
                }
                let tx = self.build(
                    prev..i + 1,
                    vec![cur],
                    self.caret_at(self.nodes[i].id, 0),
                    EditKind::Delete,
                );
                Some(self.apply_at(tx, now))
            }
            Kind::Table(t)
                if t.head.iter().all(Rich::is_empty)
                    && t.rows.iter().all(|r| r.iter().all(Rich::is_empty)) =>
            {
                let kept = kept_gaps(&*self.format, &self.nodes[prev..prev + 1]);
                let mut cur = node;
                if !kept.is_empty() {
                    cur.gap = kept + &cur.gap;
                }
                let tx = self.build(
                    prev..i + 1,
                    vec![cur],
                    self.caret_at(self.nodes[i].id, 0),
                    EditKind::Delete,
                );
                Some(self.apply_at(tx, now))
            }
            Kind::Code { text, .. } if node.rich().is_some_and(Rich::is_empty) => {
                let code_id = self.nodes[prev].id;
                let code_end = text.len();
                let mut code = self.nodes[prev].clone();
                code.gap = kept_gaps(&*self.format, &self.nodes[prev..prev + 1]) + &node.gap;
                code.syntax.no_eol = node.syntax.no_eol;
                let tx = self.build(
                    prev..i + 1,
                    vec![code],
                    Some(Selection::caret(Pos {
                        node: code_id,
                        byte: code_end,
                    })),
                    EditKind::Delete,
                );
                Some(self.apply_at(tx, now))
            }
            _ => None,
        }
    }

    /// Delete at the end of a text node: merges the next text node in, removes
    /// an adjacent Divider or empty code/table block, or steps into a non-empty
    /// code block from an empty paragraph.
    pub fn join_forward(&mut self) -> Option<Change> {
        let now = Instant::now();
        let (i, at) = self.caret_pos()?;
        let (rich_len, cur_empty) = {
            let (_, rich) = text_node(&self.nodes[i])?;
            (rich.len(), rich.is_empty())
        };
        if at != rich_len || !self.selection?.is_collapsed() {
            return None;
        }
        if let Some(c) = self.merge(i, now) {
            return Some(c);
        }
        let next = i + 1;
        let next_node = self.nodes.get(next)?;
        match &next_node.kind {
            Kind::Rule => {
                let mut cur = self.nodes[i].clone();
                cur.gap = kept_gaps(&*self.format, &self.nodes[i..i + 1]) + &next_node.gap;
                cur.syntax.no_eol = next_node.syntax.no_eol;
                let id = cur.id;
                let tx = self.build(
                    i..next + 1,
                    vec![cur],
                    self.caret_at(id, at),
                    EditKind::Delete,
                );
                Some(self.apply_at(tx, now))
            }
            Kind::Code { text, .. } if text.is_empty() => {
                let mut cur = self.nodes[i].clone();
                cur.gap = kept_gaps(&*self.format, &self.nodes[i..i + 1]) + &next_node.gap;
                cur.syntax.no_eol = next_node.syntax.no_eol;
                let id = cur.id;
                let tx = self.build(
                    i..next + 1,
                    vec![cur],
                    self.caret_at(id, at),
                    EditKind::Delete,
                );
                Some(self.apply_at(tx, now))
            }
            Kind::Table(t)
                if t.head.iter().all(Rich::is_empty)
                    && t.rows.iter().all(|r| r.iter().all(Rich::is_empty)) =>
            {
                let mut cur = self.nodes[i].clone();
                cur.gap = kept_gaps(&*self.format, &self.nodes[i..i + 1]) + &next_node.gap;
                cur.syntax.no_eol = next_node.syntax.no_eol;
                let id = cur.id;
                let tx = self.build(
                    i..next + 1,
                    vec![cur],
                    self.caret_at(id, at),
                    EditKind::Delete,
                );
                Some(self.apply_at(tx, now))
            }
            Kind::Code { .. } if cur_empty => {
                let code_id = next_node.id;
                let kept = kept_gaps(&*self.format, &self.nodes[i..i + 1]);
                let mut code = next_node.clone();
                if !kept.is_empty() {
                    code.gap = kept + &code.gap;
                }
                let tx = self.build(
                    i..next + 1,
                    vec![code],
                    Some(Selection::caret(Pos {
                        node: code_id,
                        byte: 0,
                    })),
                    EditKind::Delete,
                );
                Some(self.apply_at(tx, now))
            }
            _ => None,
        }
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
        new.gap = kept_gaps(&*self.format, std::slice::from_ref(a)) + &b.gap;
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
        let Some(sel) = self.selection else {
            return self.table_toggle_mark(mark);
        };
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
        for (offset, node) in self.nodes[ia..=ib].iter().enumerate() {
            let i = ia + offset;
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
        // The leaves of a list are next to each other: walk back from `i`
        // to the list's first leaf only.
        let list = self.nodes[i].path[d - 1].key();
        let mut items = 0u64;
        let mut last: Option<u64> = None;
        let mut first = i;
        for k in (0..=i).rev() {
            let n = &self.nodes[k];
            if n.path.get(d - 1).map(Container::key) != Some(list) {
                if is_void(n) {
                    continue;
                }
                break;
            }
            let key = n.path.get(d).map(Container::key);
            if key.is_some() && key != last {
                items += 1;
                last = key;
            }
            first = k;
        }
        let start = self.format.list_start(&self.nodes[first], d).unwrap_or(1);
        start + items.saturating_sub(1)
    }

    /// Digits of the longest number in the list of item `path[d]` of leaf
    /// `i`; 1 for a list without numbers.
    pub fn list_digits(&self, i: usize, d: usize) -> u8 {
        let path = &self.nodes[i].path;
        let Some(Container::List {
            key: list,
            ordered: true,
            ..
        }) = d.checked_sub(1).map(|l| &path[l])
        else {
            return 1;
        };
        let mut item = path[d].key();
        let mut number = self.item_number(i, d);
        for n in &self.nodes[i + 1..] {
            if n.path.get(d - 1).map(Container::key) != Some(*list) {
                if is_void(n) {
                    continue;
                }
                break;
            }
            if let Some(key) = n.path.get(d).map(Container::key).filter(|&k| k != item) {
                item = key;
                number = number.saturating_add(1);
            }
        }
        number.max(1).ilog10() as u8 + 1
    }

    /// The leaves an indent or outdent moves: the items at depth `d` (the
    /// innermost item of the first selected leaf) that the selection
    /// touches, with all their leaves. `(lo, hi, d)`, `hi` inclusive.
    fn moved_items(&self) -> Option<(usize, usize, usize)> {
        let sel = self.selection?;
        let (a, b) = self.ordered(sel);
        let (ia, ib) = (self.index_of(a.node)?, self.index_of(b.node)?);
        let first = &self.nodes[ia];
        let d = first
            .path
            .iter()
            .rposition(|c| matches!(c, Container::Item { .. }))?;
        let list = first.path[d - 1].key();
        let item_of = |n: &Node| -> Option<u64> {
            (n.path.get(d - 1).map(Container::key) == Some(list))
                .then(|| n.path.get(d).map(Container::key))
                .flatten()
        };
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
        if prev.path.get(d - 1).map(Container::key) != Some(list.key()) {
            return None;
        }
        let parent = prev.path[d].clone();
        let sub = match prev.path.get(d + 1) {
            Some(c @ Container::List { .. }) => c.clone(),
            _ => match list {
                Container::List { ordered, tight, .. } => Container::List {
                    key: self.ids.key(),
                    ordered,
                    tight,
                },
                _ => return None,
            },
        };
        let nodes: Vec<Node> = self.nodes[lo..=hi]
            .iter()
            .map(|n| {
                let mut m = n.clone();
                let mut path = n.path[..d].to_vec();
                path.push(parent.clone());
                path.push(sub.clone());
                path.extend_from_slice(&n.path[d..]);
                m.path = path;
                m.dirty = true;
                m
            })
            .collect();
        let tx = self.build(lo..hi + 1, nodes, self.selection, EditKind::Structure);
        Some(self.apply_at(tx, Instant::now()))
    }

    /// Shift-Tab: each list item of the selection moves one list out; an
    /// item of a top-level list becomes top-level blocks. The items after
    /// it in its list become its children. `None` when nothing changed.
    pub fn outdent(&mut self) -> Option<Change> {
        let (lo, hi, d) = self.moved_items()?;
        let sub = self.nodes[lo].path[d - 1].key();
        let nested = d >= 2 && matches!(self.nodes[lo].path[d - 2], Container::Item { .. });
        let mut nodes: Vec<Node> = Vec::new();
        let mut end = hi;
        for n in &self.nodes[lo..=hi] {
            let mut m = n.clone();
            let mut path = n.path[..d - 1].to_vec();
            if nested {
                path.pop();
                path.push(n.path[d].clone());
            } else {
                // Out of the list: no item, no list.
                m.syntax.task = None;
            }
            path.extend_from_slice(&n.path[d + 1..]);
            m.path = path;
            m.dirty = true;
            if m.path.is_empty() && m.is_text() {
                m.syntax = Syntax {
                    crlf: n.syntax.crlf,
                    no_eol: n.syntax.no_eol,
                    ..Syntax::default()
                };
            }
            nodes.push(m);
        }
        if nested {
            // The rest of the list goes under the moved item.
            let own = self.nodes[hi].path[d].clone();
            while let Some(n) = self.nodes.get(end + 1) {
                if n.path.get(d - 1).map(Container::key) != Some(sub) {
                    break;
                }
                let mut m = n.clone();
                let mut path = n.path[..d - 2].to_vec();
                path.push(own.clone());
                path.extend_from_slice(&n.path[d - 1..]);
                m.path = path;
                m.dirty = true;
                nodes.push(m);
                end += 1;
            }
        }
        let tx = self.build(lo..end + 1, nodes, self.selection, EditKind::Structure);
        Some(self.apply_at(tx, Instant::now()))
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
        let tx = self.build(range, nodes, self.selection, EditKind::Format);
        Some(self.apply_at(tx, Instant::now()))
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
        let id = a.node;
        Some((
            Pos {
                node: id,
                byte: range.start,
            },
            Pos {
                node: id,
                byte: range.end,
            },
            url,
        ))
    }

    /// Sets the link of the text from `a` to `b` (`None` removes it).
    fn link_range(&mut self, a: Pos, b: Pos, url: Option<Arc<str>>) -> Option<Change> {
        let (ia, ib) = (self.index_of(a.node)?, self.index_of(b.node)?);
        let mut nodes = Vec::new();
        let mut changed = false;
        for (offset, node) in self.nodes[ia..=ib].iter().enumerate() {
            let i = ia + offset;
            match text_node(node) {
                Some((_, r)) => {
                    let from = if i == ia { a.byte } else { 0 };
                    let to = if i == ib { b.byte } else { r.len() };
                    let mut rich = r.clone();
                    rich.apply(from..to, |m| m.set_link(url.clone()));
                    if rich == *r {
                        nodes.push(node.clone());
                    } else {
                        changed = true;
                        nodes.push(with_rich(node, rich));
                    }
                }
                None => nodes.push(node.clone()),
            }
        }
        if !changed {
            return None;
        }
        let tx = self.build(ia..ib + 1, nodes, self.selection, EditKind::Format);
        Some(self.apply_at(tx, Instant::now()))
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

    /// The formula the selection holds, and nothing else: its source.
    fn selected_formula(&self) -> Option<Arc<str>> {
        let (rich, range) = match (self.selection, self.table_selection) {
            (Some(sel), _) => {
                let (a, b) = self.ordered(sel);
                let rich = self.node(a.node).filter(|_| a.node == b.node)?.rich()?;
                (rich, a.byte..b.byte)
            }
            (None, Some(t)) => {
                let cell = self.node(t.node)?.table()?.cell(t.cell)?;
                (cell, t.anchor.min(t.head)..t.anchor.max(t.head))
            }
            _ => return None,
        };
        let (_, m) = rich.runs().find(|(r, _)| *r == range)?;
        m.math.clone()
    }

    /// Gives the formula that is selected other TeX, without any its text
    /// goes away. `None`: no formula is selected, or a line of text cannot
    /// hold `tex`.
    pub fn set_formula(&mut self, tex: &str) -> Option<Change> {
        let was = self.selected_formula()?;
        if tex.trim().is_empty() {
            return self.delete(None);
        }
        let (source, shown) = self.format.formula_with(&was, tex)?;
        if *source == *was {
            return None;
        }
        let Some(sel) = self.selection else {
            return self.table_set_formula(source.into(), &shown);
        };
        let (a, b) = self.ordered(sel);
        let i = self.index_of(a.node)?;
        let mut rich = self.nodes[i].rich()?.clone();
        rich.set_formula(a.byte..b.byte, source.into(), &shown);
        let new = with_rich(&self.nodes[i], rich);
        let after = self.caret_at(a.node, a.byte + shown.len());
        let tx = self.build(i..i + 1, vec![new], after, EditKind::Structure);
        self.pending = None;
        Some(self.apply_at(tx, Instant::now()))
    }

    /// Removes the links in the selection, or the link at a collapsed
    /// caret.
    pub fn remove_link(&mut self) -> Option<Change> {
        let Some(sel) = self.selection else {
            return self.table_set_link("");
        };
        if sel.is_collapsed() {
            let (a, b, _) = self.link_at_caret()?;
            return self.link_range(a, b, None);
        }
        let (a, b) = self.ordered(sel);
        self.link_range(a, b, None)
    }

    /// ⌘K with nothing selected: inserts `text` at the caret as a link to
    /// `url`, in one transaction. With a range selection it is `set_link`.
    /// Typing after it is not part of the link.
    pub fn insert_link(&mut self, text: &str, url: &str) -> Option<Change> {
        self.insert_links(&[(text.to_string(), url.to_string())])
    }

    /// [`Document::insert_link`] for several links, each `(text, url)`, with
    /// a space between them. `None` for several links over a selection.
    pub fn insert_links(&mut self, links: &[(String, String)]) -> Option<Change> {
        let Some(sel) = self.selection else {
            return self.table_insert_links(links);
        };
        if !sel.is_collapsed() {
            return match links {
                [(_, url)] => self.set_link(url),
                _ => None,
            };
        }
        let (i, at) = self.caret_pos()?;
        let node = &self.nodes[i];
        let (_, rich) = text_node(node)?;
        let at = floor_boundary(rich.text(), at);
        let after = Marks {
            link: None,
            form: None,
            code: false,
            ..rich.marks_at(at)
        };
        let mut rich = rich.clone();
        let end = push_links(&mut rich, at, links, &after)?;
        let id = node.id;
        let new = with_rich(node, rich);
        let tx = self.build(
            i..i + 1,
            vec![new],
            self.caret_at(id, end),
            EditKind::Format,
        );
        let c = self.apply_at(tx, Instant::now());
        self.pending = Some(after);
        Some(c)
    }

    /// Shift+Enter: a hard line break at the caret (a `\n` in the text,
    /// see `Rich`), replacing the selection. A new break is written as a
    /// backslash.
    pub fn insert_line_break(&mut self) -> Option<Change> {
        let now = Instant::now();
        let sel = self.selection?;
        let mut change = None;
        if !sel.is_collapsed() {
            change = self.delete_selection(now);
        }
        let (i, at) = self.caret_pos()?;
        let node = &self.nodes[i];
        let (role, rich) = text_node(node)?;
        if matches!(role, Role::Heading(_)) {
            // A heading is one line: the next line is a block of its own.
            let c = self.split();
            return match (change, c) {
                (Some(p), Some(c)) => Some(p.then(c)),
                (p, c) => c.or(p),
            };
        }
        let at = floor_boundary(rich.text(), at);
        let mut marks = rich.marks_at(at);
        marks.code = false;
        let mut rich = rich.clone();
        rich.insert_hard_break(at, HardBreak::Backslash, marks);
        let id = node.id;
        let new = with_rich(node, rich);
        let tx = self.build(
            i..i + 1,
            vec![new],
            self.caret_at(id, at + 1),
            EditKind::Structure,
        );
        let c = self.apply_at(tx, now);
        Some(match change {
            Some(p) => p.then(c),
            None => c,
        })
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

/// If `text` is a fenced-code opener (` ``` ` or ` ```lang `, including full-width
/// backticks `｀｀｀`), returns the trimmed language string (possibly empty).
pub fn parse_fence_opener(text: &str) -> Option<String> {
    let norm: String = text.chars().map(input_rules::halfwidth).collect();
    let rest = norm.strip_prefix("```")?;
    if rest.contains('`') || rest.chars().any(char::is_whitespace) {
        return None;
    }
    Some(rest.to_string())
}

/// True when `text` is a display-math opener (`$$`, including full-width `＄＄`).
pub fn is_math_opener(text: &str) -> bool {
    let norm: String = text.chars().map(input_rules::halfwidth).collect();
    norm == "$$"
}
