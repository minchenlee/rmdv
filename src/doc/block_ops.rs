//! Block-level structural operations, slash-block insertion, and clipboard
//! fragments (MDV-051 M3, spec §5.2, §6.3, §6.7).

use std::collections::HashMap;
use std::ops::Range;
use std::sync::Arc;
use std::time::Instant;

use super::document::{is_void, kept_gaps, Document};
use super::format::Format;
use super::model::{Container, Kind, Node, NodeId, Pos, Role, Selection, Syntax};
use super::rich::Rich;
use super::transaction::{Change, EditKind};

/// Target block type for [`Document::convert`] and [`Document::insert_block`].
#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub enum BlockKind {
    Paragraph,
    /// ATX / setext heading level (`1..=6`; values outside range are clamped).
    Heading(u8),
    Bullet,
    Ordered,
    Task,
    Quote,
    Code,
    Rule,
}

/// Destination for [`Document::move_unit_to`].
#[derive(Clone, PartialEq, Eq, Debug, Hash)]
pub struct DropTarget {
    /// Reference leaf node in the document before the move.
    pub node: NodeId,
    /// `true` places the unit before `node`; `false` places it after `node`.
    pub before: bool,
    /// Destination container stack, outermost first.
    ///
    /// - `vec![]` places at top level (dragging out of a quote or list).
    /// - Ending in `Container::Quote` places inside that quote.
    /// - Ending in `Container::List` places the unit as a sibling item in that
    ///   list (wrapping a non-item leaf in a fresh `Container::Item`).
    /// - Ending in `Container::Item` places inside that item as child block(s)
    ///   (a moved item nests into a sub-list of that item).
    pub path: Vec<Container>,
}

/// Copied selection or block unit (spec §6.7, decisions #94).
#[derive(Clone, Debug)]
pub struct Fragment {
    pub(crate) plain: String,
    pub(crate) hash: u64,
    pub(crate) nodes: Vec<Node>,
    pub(crate) inline: bool,
    pub(crate) format: Arc<dyn Format>,
}

impl PartialEq for Fragment {
    fn eq(&self, other: &Self) -> bool {
        self.plain == other.plain
            && self.hash == other.hash
            && self.inline == other.inline
            && self.nodes == other.nodes
    }
}

impl Eq for Fragment {}

impl Fragment {
    /// Plain text representation without Markdown markers, for the system clipboard.
    pub fn plain(&self) -> &str {
        &self.plain
    }

    /// Hash (`std::collections::hash_map::DefaultHasher`) of normalized-newline plain text.
    pub fn hash(&self) -> u64 {
        self.hash
    }

    /// Copied leaf nodes retained for internal rich paste.
    pub fn nodes(&self) -> &[Node] {
        &self.nodes
    }

    /// Serializes the fragment as Markdown per spec §5.2 ("Copy as Markdown").
    pub fn to_markdown(&self) -> String {
        let mut out = String::new();
        for (idx, n) in self.nodes.iter().enumerate() {
            if n.dirty {
                out.push_str(&self.format.write_node(n));
            } else {
                out.push_str(&n.raw);
            }
            if idx + 1 < self.nodes.len() {
                out.push_str(&n.gap);
            }
        }
        out.trim_end_matches(&['\r', '\n'][..]).to_string()
    }
}

/// What a unit rooted at leaf `i` represents for block-level operations.
#[derive(Clone, Debug)]
struct UnitInfo {
    /// Node index range `lo..hi` belonging to the unit.
    range: Range<usize>,
    /// Depth in `nodes[range.start].path` of the enclosing container
    /// (for a started item, the depth of `Item` — i.e., `container_depth - 1`
    /// is its `List`; for a non-item leaf, `path.len()`).
    container_len: usize,
    /// `Some(item_depth)` if the unit is a list item starting at `item_depth`.
    item_depth: Option<usize>,
}

impl Document {
    /// Identifies the block unit starting at / containing leaf `i`.
    ///
    /// If leaf `i` is the first leaf of one or more `Container::Item`s, the
    /// unit is the **innermost** such `Item` together with all of its descendant
    /// leaves (sub-items / continuation blocks). Otherwise the unit is just
    /// the single leaf `i..i + 1` inside its enclosing container (`path`).
    fn unit_at(&self, i: usize) -> Option<UnitInfo> {
        let node = self.nodes.get(i)?;
        let item_depth = (0..node.path.len()).rev().find(|&d| {
            matches!(node.path[d], Container::Item { .. })
                && (i == 0
                    || self.nodes[i - 1].path.get(d).map(Container::key)
                        != Some(node.path[d].key()))
        });
        if let Some(d) = item_depth {
            let key = node.path[d].key();
            let mut end = i + 1;
            while end < self.nodes.len()
                && self.nodes[end].path.get(d).map(Container::key) == Some(key)
            {
                end += 1;
            }
            Some(UnitInfo {
                range: i..end,
                container_len: d,
                item_depth: Some(d),
            })
        } else {
            Some(UnitInfo {
                range: i..i + 1,
                container_len: node.path.len(),
                item_depth: None,
            })
        }
    }

    /// Sibling unit ranges within the same enclosing container `unit` sits in
    /// (`nodes[..].path[..container_len] == unit.prefix`). Within a `List`,
    /// siblings are items at depth `container_len`; within a `Quote` or top level,
    /// a contiguous nested `List` or `Quote` counts as one unit for `⌥↑`/`⌥↓`.
    fn container_units(&self, unit: &UnitInfo) -> Vec<Range<usize>> {
        let lo_bound = unit.range.start;
        let c_len = unit.container_len;
        let prefix = &self.nodes[lo_bound].path[..c_len];

        let mut c_start = lo_bound;
        while c_start > 0 && self.nodes[c_start - 1].path.starts_with(prefix) {
            c_start -= 1;
        }
        let mut c_end = unit.range.end;
        while c_end < self.nodes.len() && self.nodes[c_end].path.starts_with(prefix) {
            c_end += 1;
        }

        let mut units: Vec<Range<usize>> = Vec::new();
        let mut idx = c_start;
        while idx < c_end {
            let n = &self.nodes[idx];
            if let Some(next_c) = n.path.get(c_len) {
                let key = next_c.key();
                let mut end = idx + 1;
                while end < c_end
                    && self.nodes[end].path.get(c_len).map(Container::key) == Some(key)
                {
                    end += 1;
                }
                units.push(idx..end);
                idx = end;
            } else {
                units.push(idx..idx + 1);
                idx += 1;
            }
        }
        units
    }

    /// Expands a node span `ia..=ib` (inclusive) to full unit boundaries.
    fn unit_span(&self, ia: usize, ib: usize) -> Option<Range<usize>> {
        let mut lo = self.unit_at(ia)?.range.start;
        // If `ia` was inside an item (e.g. non-first child block or sublist) and
        // `ib` covers multiple units, cover complete item boundaries as needed.
        let mut hi = self.unit_at(ia)?.range.end;
        for idx in ia + 1..=ib {
            let u = self.unit_at(idx)?;
            lo = lo.min(u.range.start);
            hi = hi.max(u.range.end);
        }
        Some(lo..hi)
    }

    /// Checks whether all items (>= 2) in the ordered list `list_key` (with
    /// items at `item_depth`) currently write `1.`.
    fn ordered_list_uses_all_ones(&self, list_key: u64, item_depth: usize) -> bool {
        let list_depth = item_depth - 1;
        let mut count = 0usize;
        let mut prev_item: Option<u64> = None;
        for n in &self.nodes {
            if n.path.get(list_depth).map(Container::key) != Some(list_key) {
                prev_item = None;
                continue;
            }
            let Some(item_key) = n.path.get(item_depth).map(Container::key) else {
                continue;
            };
            if prev_item != Some(item_key) {
                prev_item = Some(item_key);
                count += 1;
                if self.format.list_start(n, item_depth).unwrap_or(1) != 1 {
                    return false;
                }
            }
        }
        count >= 2
    }

    /// Marks the item's first leaf (plus child leaves whose container indent may
    /// change) to recompute its ordered marker at `item_depth` via `relevel`.
    fn invalidate_item_prefix(nodes: &mut [Node], item_depth: usize) {
        let Some(first) = nodes.first() else {
            return;
        };
        let item_key = first.path[item_depth].key();
        for (idx, n) in nodes.iter_mut().enumerate() {
            if n.path.get(item_depth).map(Container::key) != Some(item_key) {
                break;
            }
            if let Some(p) = n.syntax.levels.iter_mut().find(|l| l.key == item_key) {
                p.key = 0;
            }
            if idx == 0 || n.is_text() {
                n.dirty = true;
            }
        }
    }

    /// Transfers EOF `no_eol` flag when `old_end` stops being the last leaf of
    /// the document and `new_end` becomes the last leaf at EOF.
    fn swap_eof_no_eol(old_end: &mut Node, new_end: &mut Node) {
        if !old_end.syntax.no_eol {
            return;
        }
        old_end.syntax.no_eol = false;
        if old_end.is_text() {
            old_end.dirty = true;
        } else {
            let eol = if old_end.syntax.crlf { "\r\n" } else { "\n" };
            if !old_end.raw.ends_with('\n') {
                old_end.raw.push_str(eol);
            }
        }
        if !new_end.syntax.no_eol {
            new_end.syntax.no_eol = true;
            if new_end.is_text() {
                new_end.dirty = true;
            } else if new_end.raw.ends_with("\r\n") {
                new_end.raw.truncate(new_end.raw.len() - 2);
            } else if new_end.raw.ends_with('\n') {
                new_end.raw.truncate(new_end.raw.len() - 1);
            }
        }
    }

    /// Moves the unit containing the caret up (`dir < 0`) or down (`dir > 0`)
    /// within its enclosing container (`⌥↑` / `⌥↓`). Returns `None` at container
    /// boundaries or when no selection exists.
    pub fn move_unit(&mut self, dir: i8) -> Option<Change> {
        if dir == 0 {
            return None;
        }
        let sel = self.selection?;
        let (caret_idx, _) = self.caret_pos()?;
        let unit = self.unit_at(caret_idx)?;
        let siblings = self.container_units(&unit);
        let pos = siblings.iter().position(|r| r == &unit.range)?;
        let neighbor_pos = if dir < 0 {
            pos.checked_sub(1)?
        } else if pos + 1 < siblings.len() {
            pos + 1
        } else {
            return None;
        };

        let (a_range, b_range, moving_first_down) = if dir < 0 {
            (siblings[neighbor_pos].clone(), unit.range.clone(), false)
        } else {
            (unit.range.clone(), siblings[neighbor_pos].clone(), true)
        };
        if a_range.end != b_range.start {
            return None;
        }

        let ordered_renumber = unit.item_depth.filter(|&d| {
            let list_key = self.nodes[unit.range.start].path[d - 1].key();
            matches!(
                self.nodes[unit.range.start].path[d - 1],
                Container::List { ordered: true, .. }
            ) && !self.ordered_list_uses_all_ones(list_key, d)
        });

        let mut a = self.nodes[a_range.clone()].to_vec();
        let mut b = self.nodes[b_range.clone()].to_vec();

        // Preserve separating vs trailing gaps across the swap.
        let between_gap = a.last().map(|n| n.gap.clone()).unwrap_or_default();
        let after_gap = b.last().map(|n| n.gap.clone()).unwrap_or_default();
        if let Some(last) = b.last_mut() {
            last.gap = between_gap;
        }
        if let Some(last) = a.last_mut() {
            last.gap = after_gap;
        }

        // Preserve whether the file had no final line ending when swapping with EOF.
        let at_eof = b_range.end == self.nodes.len();
        if at_eof {
            if let (Some(old_last), Some(new_last)) = (b.last_mut(), a.last_mut()) {
                Self::swap_eof_no_eol(old_last, new_last);
            }
        }

        if let Some(d) = ordered_renumber {
            if moving_first_down {
                Self::invalidate_item_prefix(&mut a, d);
            } else {
                Self::invalidate_item_prefix(&mut b, d);
            }
        }

        let mut combined = b;
        combined.extend(a);

        let tx = self.build(
            a_range.start..b_range.end,
            combined,
            Some(sel),
            EditKind::Structure,
        );
        Some(self.apply_at(tx, Instant::now()))
    }

    /// Drags the unit headed by `id` to `target`, crossing containers when
    /// `target.path` differs. Returns `None` if nothing would move or `id`/`target`
    /// is invalid.
    pub fn move_unit_to(&mut self, id: NodeId, target: DropTarget) -> Option<Change> {
        let src_idx = self.index_of(id)?;
        let unit = self.unit_at(src_idx)?;
        let target_idx = self.index_of(target.node)?;
        if unit.range.contains(&target_idx) {
            return None;
        }

        let mut insert_at = if target.before {
            target_idx
        } else {
            target_idx + 1
        };
        // Never slice through the middle of an existing Item deeper than `target.path`.
        while insert_at > 0 && insert_at < self.nodes.len() {
            let d = target.path.len();
            let shares_deeper_item = self.nodes[insert_at - 1]
                .path
                .get(d..)
                .zip(self.nodes[insert_at].path.get(d..))
                .is_some_and(|(a, b)| {
                    a.iter()
                        .zip(b.iter())
                        .take_while(|(x, y)| x.key() == y.key())
                        .any(|(x, _)| matches!(x, Container::Item { .. }))
                });
            if shares_deeper_item {
                insert_at += 1;
            } else {
                break;
            }
        }

        let old_path = &self.nodes[unit.range.start].path[..unit.container_len];
        if target.path.as_slice() == old_path
            && insert_at >= unit.range.start
            && insert_at <= unit.range.end
        {
            return None;
        }

        let mut moved = self.nodes[unit.range.clone()].to_vec();
        let target_ordered_list = match target.path.last() {
            Some(Container::List {
                ordered: true, key, ..
            }) => Some((*key, target.path.len())),
            _ => None,
        };
        let target_all_ones =
            target_ordered_list.is_some_and(|(k, d)| self.ordered_list_uses_all_ones(k, d));

        // Reparent `moved` into `target.path`.
        if let Some(d) = unit.item_depth {
            let was_ordered = matches!(moved[0].path[d - 1], Container::List { ordered: true, .. });
            match target.path.last() {
                Some(Container::List { .. }) => {
                    let same_container = moved[0].path[..d] == target.path[..];
                    for n in &mut moved {
                        let mut p = target.path.clone();
                        p.extend_from_slice(&n.path[d..]);
                        if !same_container {
                            n.dirty = true;
                        }
                        n.path = p;
                    }
                    if target_ordered_list.is_some() && !target_all_ones {
                        Self::invalidate_item_prefix(&mut moved, target.path.len());
                    }
                }
                Some(Container::Item { .. }) => {
                    let neighbor = self
                        .nodes
                        .get(insert_at)
                        .or_else(|| insert_at.checked_sub(1).and_then(|k| self.nodes.get(k)));
                    let existing_sub = neighbor
                        .filter(|n| n.path.starts_with(&target.path))
                        .and_then(|n| n.path.get(target.path.len()))
                        .filter(|c| matches!(c, Container::List { .. }))
                        .cloned();
                    let sub_list = existing_sub.unwrap_or_else(|| Container::List {
                        key: self.ids.key(),
                        ordered: was_ordered,
                        tight: true,
                    });
                    for n in &mut moved {
                        let mut p = target.path.clone();
                        p.push(sub_list.clone());
                        p.extend_from_slice(&n.path[d..]);
                        n.path = p;
                        n.dirty = true;
                    }
                }
                None | Some(Container::Quote { .. }) => {
                    for n in &mut moved {
                        let was_unit_leaf = n.path.len() == d + 1;
                        let mut p = target.path.clone();
                        p.extend_from_slice(&n.path[d + 1..]);
                        n.path = p;
                        n.dirty = true;
                        if was_unit_leaf {
                            n.syntax.task = None;
                            if n.path.is_empty() && n.is_text() {
                                n.syntax = Syntax {
                                    closer: if matches!(n.role(), Some(Role::Heading(_))) {
                                        std::mem::take(&mut n.syntax.closer)
                                    } else {
                                        String::new()
                                    },
                                    setext: matches!(n.role(), Some(Role::Heading(_)))
                                        && n.syntax.setext,
                                    crlf: n.syntax.crlf,
                                    no_eol: n.syntax.no_eol,
                                    ..Syntax::default()
                                };
                            }
                        }
                    }
                }
            }
        } else if let Some(n) = moved.first_mut() {
            match target.path.last() {
                Some(Container::List { .. }) => {
                    n.path = target.path.clone();
                    n.path.push(Container::Item {
                        key: self.ids.key(),
                    });
                    n.syntax.task = None;
                    n.dirty = true;
                }
                None | Some(Container::Quote { .. }) | Some(Container::Item { .. }) => {
                    n.path = target.path.clone();
                    n.syntax.task = None;
                    n.dirty = true;
                    if n.path.is_empty() && n.is_text() {
                        n.syntax.levels.clear();
                        if !matches!(n.role(), Some(Role::Heading(_))) {
                            n.syntax.opener.clear();
                            n.syntax.indent.clear();
                        }
                    }
                }
            }
        }

        let (range, combined) = if insert_at < unit.range.start {
            let mut middle = self.nodes[insert_at..unit.range.start].to_vec();
            let between_gap = middle.last().map(|n| n.gap.clone()).unwrap_or_default();
            let after_gap = moved.last().map(|n| n.gap.clone()).unwrap_or_default();
            if let Some(last) = moved.last_mut() {
                last.gap = if self.format.blank_gap(&between_gap) {
                    String::new()
                } else {
                    between_gap
                };
            }
            if let Some(last) = middle.last_mut() {
                last.gap = after_gap;
            }
            if unit.range.end == self.nodes.len() {
                if let (Some(old_last), Some(new_last)) = (moved.last_mut(), middle.last_mut()) {
                    Self::swap_eof_no_eol(old_last, new_last);
                }
            }
            let mut out = moved;
            out.extend(middle);
            (insert_at..unit.range.end, out)
        } else {
            let mut middle = self.nodes[unit.range.end..insert_at].to_vec();
            let between_gap = moved.last().map(|n| n.gap.clone()).unwrap_or_default();
            let after_gap = middle.last().map(|n| n.gap.clone()).unwrap_or_default();
            if let Some(last) = middle.last_mut() {
                last.gap = if self.format.blank_gap(&between_gap) {
                    String::new()
                } else {
                    between_gap
                };
            }
            if let Some(last) = moved.last_mut() {
                last.gap = after_gap;
            }
            if insert_at == self.nodes.len() {
                if let (Some(old_last), Some(new_last)) = (middle.last_mut(), moved.last_mut()) {
                    Self::swap_eof_no_eol(old_last, new_last);
                }
            }
            let mut out = middle;
            out.extend(moved);
            (unit.range.start..insert_at, out)
        };

        let tx = self.build(range, combined, self.selection, EditKind::Structure);
        Some(self.apply_at(tx, Instant::now()))
    }

    /// Converts the caret's leaf (or all text leaves touched by a selection)
    /// into `kind`, keeping container `path` and `syntax` coherent.
    pub fn convert(&mut self, _kind: BlockKind) -> Option<Change> {
        None
    }

    /// `/` menu: replaces the current empty text node with `kind`. For `Code`
    /// and `Rule`, creates the block node and places the caret appropriately.
    pub fn insert_block(&mut self, _kind: BlockKind) -> Option<Change> {
        None
    }

    /// Duplicates the unit at the caret immediately after itself, with fresh
    /// node ids and container keys.
    pub fn duplicate_unit(&mut self) -> Option<Change> {
        let sel = self.selection?;
        let (a, b) = self.ordered(sel);
        let (ia, ib) = (self.index_of(a.node)?, self.index_of(b.node)?);
        let range = self.unit_span(ia, ib)?;
        let unit = self.unit_at(range.start)?;
        let caret_node_offset = ia.saturating_sub(range.start);

        let mut dup = self.nodes[range.clone()].to_vec();
        let mut key_map: HashMap<u64, u64> = HashMap::new();
        for n in &mut dup {
            n.id = self.ids.node();
            for c in &mut n.path[unit.container_len..] {
                let old_k = c.key();
                let new_k = *key_map.entry(old_k).or_insert_with(|| self.ids.key());
                match c {
                    Container::Quote { key }
                    | Container::List { key, .. }
                    | Container::Item { key } => *key = new_k,
                }
            }
            for l in &mut n.syntax.levels {
                if let Some(&new_k) = key_map.get(&l.key) {
                    l.key = new_k;
                }
            }
        }

        let at_eof = range.end == self.nodes.len();
        let target_id = dup
            .get(caret_node_offset)
            .map(|n| n.id)
            .unwrap_or_else(|| dup[0].id);
        let target_byte = dup
            .get(caret_node_offset)
            .and_then(|n| n.rich().map(|r| a.byte.min(r.len())))
            .unwrap_or(0);
        let after = self.caret_at(target_id, target_byte);

        // Keep numbering valid if duplicating inside a sequentially numbered ordered list.
        if let Some(d) = unit.item_depth {
            if matches!(
                self.nodes[range.start].path[d - 1],
                Container::List { ordered: true, .. }
            ) {
                let list_key = self.nodes[range.start].path[d - 1].key();
                if !self.ordered_list_uses_all_ones(list_key, d) {
                    Self::invalidate_item_prefix(&mut dup, d);
                }
            }
        }

        if at_eof && self.nodes[range.end - 1].syntax.no_eol {
            let mut orig_last = self.nodes[range.end - 1].clone();
            if let Some(dup_last) = dup.last_mut() {
                Self::swap_eof_no_eol(&mut orig_last, dup_last);
            }
            if self.format.blank_gap(&orig_last.gap) {
                orig_last.gap.clear();
            }
            let mut nodes = vec![orig_last];
            nodes.extend(dup);
            let tx = self.build(range.end - 1..range.end, nodes, after, EditKind::Structure);
            return Some(self.apply_at(tx, Instant::now()));
        }

        let tx = self.build(range.end..range.end, dup, after, EditKind::Structure);
        Some(self.apply_at(tx, Instant::now()))
    }

    /// Deletes the unit at the caret (a list item removes all its descendants)
    /// and moves the caret to a neighbouring node.
    pub fn delete_unit(&mut self) -> Option<Change> {
        let sel = self.selection?;
        let (a, b) = self.ordered(sel);
        let (ia, ib) = (self.index_of(a.node)?, self.index_of(b.node)?);
        let range = self.unit_span(ia, ib)?;

        let kept = kept_gaps(&*self.format, &self.nodes[range.clone()]);
        let after_written = self.nodes[range.end..].iter().any(|n| !is_void(n));

        let next_pos = self.nodes[range.end..]
            .iter()
            .find(|n| n.is_text())
            .or_else(|| self.nodes[..range.start].iter().rev().find(|n| n.is_text()))
            .or_else(|| self.nodes.get(range.end))
            .or_else(|| range.start.checked_sub(1).map(|i| &self.nodes[i]))
            .map(|n| Pos {
                node: n.id,
                byte: 0,
            });

        // Removing everything leaves a single empty paragraph (like `Document::replace`).
        if range.start == 0 && range.end == self.nodes.len() {
            let id = self.ids.node();
            let mut empty = Node {
                id,
                path: Vec::new(),
                kind: Kind::Text {
                    role: Role::Paragraph,
                    rich: Rich::default(),
                },
                raw: String::new(),
                gap: kept,
                dirty: true,
                syntax: Syntax::default(),
            };
            if empty.gap.is_empty() {
                empty.dirty = false;
            }
            let tx = self.build(range, vec![empty], self.caret_at(id, 0), EditKind::Delete);
            return Some(self.apply_at(tx, Instant::now()));
        }

        // Nothing written follows the deleted range: strip trailing blank gap from
        // the preceding written node (while preserving any link definitions in `kept`).
        if !after_written {
            if let Some(p) = self.nodes[..range.start].iter().rposition(|n| !is_void(n)) {
                let mut nodes = self.nodes[p..range.start].to_vec();
                let prev = &mut nodes[0];
                let old_blank = self.format.blank_gap(&prev.gap);
                if !kept.is_empty() || (old_blank && !prev.gap.is_empty()) {
                    if old_blank {
                        prev.gap = kept;
                    } else {
                        prev.gap.push_str(&kept);
                    }
                }
                let tx = self.build(
                    p..range.end,
                    nodes,
                    next_pos.map(Selection::caret),
                    EditKind::Delete,
                );
                return Some(self.apply_at(tx, Instant::now()));
            }
        }

        // Preserve non-blank gap text (definitions) when a node before it remains.
        let mut replacement: Vec<Node> = Vec::new();
        let mut del_range = range.clone();
        if !kept.is_empty() {
            if let Some(p) = del_range.start.checked_sub(1) {
                let mut prev = self.nodes[p].clone();
                if self.format.blank_gap(&prev.gap) {
                    prev.gap = kept;
                } else {
                    prev.gap.push_str(&kept);
                }
                replacement.push(prev);
                del_range.start = p;
            } else {
                let id = self.ids.node();
                replacement.push(Node {
                    id,
                    path: Vec::new(),
                    kind: Kind::Text {
                        role: Role::Paragraph,
                        rich: Rich::default(),
                    },
                    raw: String::new(),
                    gap: kept,
                    dirty: true,
                    syntax: Syntax::default(),
                });
            }
        }

        let tx = self.build(
            del_range,
            replacement,
            next_pos.map(Selection::caret),
            EditKind::Delete,
        );
        Some(self.apply_at(tx, Instant::now()))
    }

    /// Copies the current non-collapsed selection as a [`Fragment`]. Returns
    /// `None` when no selection exists or it is collapsed.
    pub fn copy_fragment(&self) -> Option<Fragment> {
        None
    }

    /// Copies the block unit rooted at `id` as a [`Fragment`] (for block-menu
    /// "Copy as Markdown").
    pub fn copy_unit_fragment(&self, _id: NodeId) -> Option<Fragment> {
        None
    }

    /// Pastes clipboard `text` as one transaction, matching `internal` by normalized
    /// plain-text hash, else parsing Markdown when block syntax is present, else
    /// inserting plain text line-by-line (decisions #94).
    pub fn paste(&mut self, _text: &str, _internal: Option<&Fragment>) -> Option<Change> {
        None
    }
}
