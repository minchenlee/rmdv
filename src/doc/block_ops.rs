//! Block-level structural operations, slash-block insertion, and clipboard
//! fragments (MDV-051 M3, spec §5.2, §6.3, §6.7).

use std::borrow::Cow;
use std::collections::hash_map::DefaultHasher;
use std::collections::HashMap;
use std::hash::{Hash, Hasher};
use std::ops::Range;
use std::sync::Arc;
use std::time::Instant;

use super::document::{
    common_depth, floor_boundary, is_void, item_starts_at, kept_gaps, leave_item, put_rich,
    sibling_path, with_rich, Document,
};
use super::format::{BlockChange, Format};
use super::model::{Container, Kind, Node, NodeId, Role, Selection, Syntax, TaskBox};
use super::rich::{Marks, Rich};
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

#[derive(Clone, Copy, PartialEq, Eq)]
enum ListKind {
    Bullet,
    Ordered,
    Task,
}

#[derive(Clone, Copy, Default, PartialEq, Eq)]
enum TightJoin {
    #[default]
    None,
    WithPrevTight,
    WithNextTight,
}

/// Where `move_unit_into` puts a unit, and what the unit takes along.
#[derive(Default)]
struct EscapeDest {
    insert_at: usize,
    target_path: Vec<Container>,
    task_override: Option<bool>,
    preserve_start_override: Option<u64>,
    tight_join: TightJoin,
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
        let prev = i.checked_sub(1).map(|p| &self.nodes[p]);
        let item_depth = (0..node.path.len())
            .rev()
            .find(|&d| node.path[d].is_item() && item_starts_at(prev, node, d));
        Some(match item_depth {
            Some(d) => UnitInfo {
                range: i..self.item_leaf_end(i, d),
                container_len: d,
                item_depth,
            },
            None => UnitInfo {
                range: i..i + 1,
                container_len: node.path.len(),
                item_depth,
            },
        })
    }

    /// Sibling unit ranges around `anchor` sharing `nodes[anchor].path[..c_len]`.
    /// Within a `List`, siblings are items at depth `c_len`; within a `Quote`
    /// or top level, a contiguous nested `List` or `Quote` counts as one unit
    /// for `⌥↑`/`⌥↓`.
    fn container_units_from(&self, anchor: usize, c_len: usize) -> Vec<Range<usize>> {
        let prefix = &self.nodes[anchor].path[..c_len];

        let mut c_start = anchor;
        while c_start > 0 && self.nodes[c_start - 1].path.starts_with(prefix) {
            c_start -= 1;
        }
        let mut c_end = anchor + 1;
        while c_end < self.nodes.len() && self.nodes[c_end].path.starts_with(prefix) {
            c_end += 1;
        }

        let mut units: Vec<Range<usize>> = Vec::new();
        let mut idx = c_start;
        while idx < c_end {
            let end = match self.nodes[idx].key_at(c_len) {
                Some(_) => self.item_leaf_end(idx, c_len).min(c_end),
                None => idx + 1,
            };
            if !self.nodes[idx..end].iter().all(is_void) {
                units.push(idx..end);
            }
            idx = end;
        }
        units
    }

    /// Expands a node span `ia..=ib` (inclusive) to full unit boundaries.
    fn unit_span(&self, ia: usize, ib: usize) -> Option<Range<usize>> {
        // If `ia` was inside an item (e.g. non-first child block or sublist) and
        // `ib` covers multiple units, cover complete item boundaries as needed.
        (ia + 1..=ib).try_fold(self.unit_at(ia)?.range, |span, idx| {
            let unit = self.unit_at(idx)?.range;
            Some(span.start.min(unit.start)..span.end.max(unit.end))
        })
    }

    /// Checks whether all items (>= 2) in the ordered list `list_key` (with
    /// items at `item_depth`) currently write `1.`.
    fn ordered_list_uses_all_ones(&self, list_key: u64, item_depth: usize) -> bool {
        let list_depth = item_depth - 1;
        let mut count = 0usize;
        let mut prev_item: Option<u64> = None;
        for n in &self.nodes {
            if n.key_at(list_depth) != Some(list_key) {
                prev_item = None;
                continue;
            }
            let Some(item_key) = n.key_at(item_depth) else {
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

    /// The key of the list of the item at depth `d` of leaf `i`, when that
    /// is an ordered list numbered in sequence (not all `1.`).
    fn sequential_list(&self, i: usize, d: usize) -> Option<u64> {
        let list = self.nodes[i].path.get(d.checked_sub(1)?)?;
        (list.is_ordered_list() && !self.ordered_list_uses_all_ones(list.key(), d))
            .then(|| list.key())
    }

    /// Marks the item's first leaf (plus child leaves whose container indent may
    /// change) to recompute its ordered marker at `item_depth` via `relevel`.
    fn invalidate_item_prefix(nodes: &mut [Node], item_depth: usize) {
        let Some(first) = nodes.first() else {
            return;
        };
        let item_key = first.path[item_depth].key();
        nodes[0].dirty = true;
        stale_item(nodes, item_depth, item_key);
    }

    /// True when `node_idx` is in the first item of the list container at `item_depth - 1`.
    fn is_first_item_of_list(&self, node_idx: usize, list_key: u64, item_depth: usize) -> bool {
        let Some(list_d) = item_depth.checked_sub(1) else {
            return false;
        };
        !self.nodes[..node_idx]
            .iter()
            .any(|n| n.key_at(list_d) == Some(list_key))
    }

    /// Index just past the last leaf sharing `nodes[start]`'s item key at `item_depth`.
    fn item_leaf_end(&self, start: usize, item_depth: usize) -> usize {
        let Some(key) = self.nodes.get(start).and_then(|n| n.key_at(item_depth)) else {
            return start;
        };
        let in_item = |n: &&Node| n.key_at(item_depth) == Some(key);
        start + 1 + self.nodes[start + 1..].iter().take_while(in_item).count()
    }

    /// Writes `num` into the start leaf of `slice`'s item at `item_depth` and
    /// marks subsequent text leaves of that item to align indentation if needed.
    fn set_item_start_number(&self, slice: &mut [Node], item_depth: usize, num: u64) {
        let Some((first, rest)) = slice.split_first_mut() else {
            return;
        };
        self.format.set_list_number(first, item_depth, num);
        if let Some(item_key) = first.key_at(item_depth) {
            stale_item(rest, item_depth, item_key);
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
    /// (`⌥↑` / `⌥↓`). Swaps with the sibling unit inside its container when one
    /// exists; at a container boundary, escapes one container level or (for a
    /// list directly in a quote / at top level) hops across the adjacent unit
    /// and merges into an adjacent list of the same kind. Returns `None` only
    /// when already at the top or bottom of the document with nowhere to go.
    pub fn move_unit(&mut self, dir: i8) -> Option<Change> {
        if dir == 0 {
            return None;
        }
        let sel = self.selection?;
        let (caret_idx, _) = self.caret_pos()?;
        let unit = self.unit_at(caret_idx)?;
        let siblings = self.container_units_from(unit.range.start, unit.container_len);
        let pos = siblings.iter().position(|r| r == &unit.range)?;
        let Some(neighbor_pos) = neighbor(pos, dir, siblings.len()) else {
            let dest = self.escape_move_target(&unit, dir)?;
            return self.move_unit_into(&unit, dest);
        };

        let (a_range, b_range) = if dir < 0 {
            (siblings[neighbor_pos].clone(), unit.range.clone())
        } else {
            (unit.range.clone(), siblings[neighbor_pos].clone())
        };
        if a_range.end > b_range.start
            || !self.nodes[a_range.end..b_range.start].iter().all(is_void)
        {
            return None;
        }
        let between_void = self.nodes[a_range.end..b_range.start].to_vec();
        let mut a = self.nodes[a_range.clone()].to_vec();
        let mut b = self.nodes[b_range.clone()].to_vec();

        if let (Some(a_last), Some(b_last)) = (a.last_mut(), b.last_mut()) {
            // Preserve separating vs trailing gaps across the swap.
            std::mem::swap(&mut a_last.gap, &mut b_last.gap);
            // Preserve whether the file had no final line ending when swapping with EOF.
            if b_range.end == self.nodes.len() {
                Self::swap_eof_no_eol(b_last, a_last);
            }
        }

        let renumber = unit
            .item_depth
            .and_then(|d| Some((d, self.sequential_list(unit.range.start, d)?)));
        if let Some((d, list_key)) = renumber {
            if dir < 0 {
                Self::invalidate_item_prefix(&mut b, d);
            } else {
                if self.is_first_item_of_list(a_range.start, list_key, d) {
                    let first = &self.nodes[a_range.start];
                    let start = self.format.list_start(first, d).unwrap_or(1);
                    self.set_item_start_number(&mut b, d, start);
                }
                Self::invalidate_item_prefix(&mut a, d);
            }
        }

        let mut combined = b;
        combined.extend(between_void);
        combined.extend(a);
        let range = a_range.start..b_range.end;
        self.commit(range, combined, Some(sel), EditKind::Structure)
    }

    fn container_span(&self, anchor: usize, depth: usize, key: u64) -> Range<usize> {
        let mut start = anchor;
        while start > 0 && self.nodes[start - 1].key_at(depth) == Some(key) {
            start -= 1;
        }
        start..self.item_leaf_end(anchor, depth)
    }

    fn list_kind_at(node: &Node, item_depth: usize) -> Option<ListKind> {
        let Container::List { ordered, .. } = node.path.get(item_depth - 1)? else {
            return None;
        };
        if !matches!(node.path.get(item_depth), Some(Container::Item { .. })) {
            return None;
        }
        Some(if *ordered {
            ListKind::Ordered
        } else if node.syntax.task.is_some() {
            ListKind::Task
        } else {
            ListKind::Bullet
        })
    }

    /// Whether a unit that joins the list at the end of `target_path` is a
    /// task item: like the item of leaf `sibling` there, and never in an
    /// ordered list. `None` when the path ends in no list.
    fn task_in(&self, target_path: &[Container], sibling: usize) -> Option<bool> {
        match target_path.last() {
            Some(Container::List { ordered, .. }) => {
                Some(!ordered && self.nodes[sibling].syntax.task.is_some())
            }
            _ => None,
        }
    }

    /// Computes destination for a list item hopping over an adjacent unit or
    /// escaping a quote directly enclosing the list (`prefix_len == d - 1`).
    fn escape_list_in_outer(&mut self, unit: &UnitInfo, d: usize, dir: i8) -> Option<EscapeDest> {
        let outer_c_len = d - 1;
        let head = unit.range.start;
        let path = &self.nodes[head].path;
        let Container::List { ordered, .. } = path[outer_c_len] else {
            return None;
        };
        let my_kind = Self::list_kind_at(&self.nodes[head], d)?;
        let outer_siblings = self.container_units_from(head, outer_c_len);
        let list_key = path[outer_c_len].key();
        let outer_pos = outer_siblings
            .iter()
            .position(|r| self.nodes[r.start].key_at(outer_c_len) == Some(list_key))?;

        let adj_outer = neighbor(outer_pos, dir, outer_siblings.len());
        let (insert_at, check_prefix_len) = if let Some(adj_pos) = adj_outer {
            let mut at = if dir < 0 {
                outer_siblings[adj_pos].start
            } else {
                outer_siblings[adj_pos].end
            };
            if dir > 0 && outer_c_len == 0 && self.nodes[at..].iter().all(is_void) {
                at = self.nodes.len();
            }
            (at, outer_c_len)
        } else {
            // At the start/end of `outer_prefix`: top level cannot move further,
            // while inside a Quote it escapes out of that Quote while remaining a list item.
            if outer_c_len == 0 {
                return None;
            }
            let q_depth = outer_c_len - 1;
            let q_range = self.container_span(head, q_depth, path[q_depth].key());
            let at = if dir < 0 { q_range.start } else { q_range.end };
            (at, q_depth)
        };

        let prefix = path[..check_prefix_len].to_vec();
        let dest_item_depth = check_prefix_len + 1;
        let far_idx = if dir < 0 {
            self.nodes[..insert_at].iter().rposition(|n| !is_void(n))
        } else {
            self.nodes[insert_at..]
                .iter()
                .position(|n| !is_void(n))
                .map(|rel| insert_at + rel)
        }
        .filter(|&idx| self.nodes[idx].path.starts_with(&prefix));

        if let Some(far_idx) = far_idx {
            let far = &self.nodes[far_idx];
            if let Some(&Container::List { tight, .. }) = far.path.get(check_prefix_len) {
                // Going up, the item that ends at `far_idx` is known by its first leaf.
                let far_head = match far.key_at(dest_item_depth) {
                    Some(item) if dir < 0 => {
                        self.container_span(far_idx, dest_item_depth, item).start
                    }
                    _ => far_idx,
                };
                if Self::list_kind_at(&self.nodes[far_head], dest_item_depth) == Some(my_kind) {
                    return Some(EscapeDest {
                        insert_at: if dir < 0 { far_idx + 1 } else { far_idx },
                        target_path: self.nodes[far_head].path[..dest_item_depth].to_vec(),
                        tight_join: match (tight, dir < 0) {
                            (false, _) => TightJoin::None,
                            (true, true) => TightJoin::WithPrevTight,
                            (true, false) => TightJoin::WithNextTight,
                        },
                        ..EscapeDest::default()
                    });
                }
            }
        }

        let preserve_start_override = self
            .sequential_list(head, d)
            .and_then(|_| self.format.list_start(&self.nodes[head], d));
        let mut target_path = prefix;
        target_path.push(Container::List {
            key: self.ids.key(),
            ordered,
            tight: true,
        });
        Some(EscapeDest {
            insert_at,
            target_path,
            preserve_start_override,
            ..EscapeDest::default()
        })
    }

    fn escape_move_target(&mut self, unit: &UnitInfo, dir: i8) -> Option<EscapeDest> {
        if unit.container_len == 0 {
            return None;
        }
        let head = unit.range.start;
        let path = &self.nodes[head].path;
        let Some(d) = unit.item_depth else {
            // Non-item unit at boundary of Quote or Item.
            let inner_d = unit.container_len - 1;
            let span = self.container_span(head, inner_d, path[inner_d].key());
            let target_path = path[..inner_d].to_vec();
            let task_override = match path[inner_d] {
                Container::Item { .. } => self.task_in(&target_path, span.start),
                Container::Quote { .. } | Container::List { .. } => None,
            };
            return Some(EscapeDest {
                insert_at: if dir < 0 { span.start } else { span.end },
                target_path,
                task_override,
                ..EscapeDest::default()
            });
        };
        if d < 2 || !path[d - 2].is_item() {
            return self.escape_list_in_outer(unit, d, dir);
        }
        let parent_d = d - 2;
        let parent_range = self.container_span(head, parent_d, path[parent_d].key());
        let target_path = path[..parent_d].to_vec();
        let preserve_start_override = (dir < 0 && parent_range.start == head)
            .then(|| self.sequential_list(head, parent_d))
            .flatten()
            .filter(|&list| self.is_first_item_of_list(parent_range.start, list, parent_d))
            .and_then(|_| {
                self.format
                    .list_start(&self.nodes[parent_range.start], parent_d)
            });
        Some(EscapeDest {
            insert_at: if dir < 0 {
                parent_range.start
            } else {
                parent_range.end
            },
            task_override: self.task_in(&target_path, parent_range.start),
            target_path,
            preserve_start_override,
            ..EscapeDest::default()
        })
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
        let d = target.path.len();
        let shares_deeper_item = |at: usize| {
            let (a, b) = (&self.nodes[at - 1].path, &self.nodes[at].path);
            a.get(d..)
                .zip(b.get(d..))
                .is_some_and(|(a, b)| a[..common_depth(a, b)].iter().any(Container::is_item))
        };
        while insert_at > 0 && insert_at < self.nodes.len() && shares_deeper_item(insert_at) {
            insert_at += 1;
        }

        let dest = EscapeDest {
            insert_at,
            target_path: target.path,
            ..EscapeDest::default()
        };
        self.move_unit_into(&unit, dest)
    }

    fn move_unit_into(&mut self, unit: &UnitInfo, dest: EscapeDest) -> Option<Change> {
        let EscapeDest {
            insert_at,
            target_path,
            task_override,
            preserve_start_override,
            tight_join,
        } = dest;
        let head = unit.range.start;
        let old_path = &self.nodes[head].path[..unit.container_len];
        if target_path.as_slice() == old_path
            && insert_at >= unit.range.start
            && insert_at <= unit.range.end
        {
            return None;
        }

        let mut moved = self.nodes[unit.range.clone()].to_vec();
        // The target is an ordered list numbered in sequence.
        let target_sequential = target_path.last().is_some_and(|c| {
            c.is_ordered_list() && !self.ordered_list_uses_all_ones(c.key(), target_path.len())
        });

        // Reparent `moved` into `target_path`.
        if let Some(d) = unit.item_depth {
            let was_ordered = moved[0].path[d - 1].is_ordered_list();
            match target_path.last() {
                Some(Container::List { .. }) => {
                    let same_container = moved[0].path[..d] == target_path[..];
                    for n in &mut moved {
                        n.path.splice(..d, target_path.iter().cloned());
                        n.dirty |= !same_container;
                    }
                    if let (Some(want_task), Some(head)) = (task_override, moved.first_mut()) {
                        head.syntax.task = want_task
                            .then(|| head.syntax.task.clone().unwrap_or_else(TaskBox::unchecked));
                        head.dirty = true;
                    }
                    if let Some(start_num) = preserve_start_override {
                        let d_t = target_path.len();
                        if let Some(head) = moved.first_mut() {
                            if head.syntax.levels.len() > d {
                                if d == d_t {
                                    head.syntax.levels[d_t - 1].key = head.path[d_t - 1].key();
                                    head.syntax.levels[d_t].key = head.path[d_t].key();
                                } else if d == d_t + 1 {
                                    head.syntax.levels.remove(d_t - 1);
                                    head.syntax.levels[d_t - 1].key = head.path[d_t - 1].key();
                                    head.syntax.levels[d_t].key = head.path[d_t].key();
                                } else if d > d_t + 1 {
                                    head.syntax.levels.drain(d_t + 1..=d);
                                    head.syntax.levels[d_t].key = head.path[d_t].key();
                                } else {
                                    head.syntax.levels.clear();
                                }
                            } else {
                                head.syntax.levels.clear();
                            }
                        }
                        self.set_item_start_number(&mut moved, d_t, start_num);
                    } else if target_sequential {
                        Self::invalidate_item_prefix(&mut moved, target_path.len());
                    }
                }
                Some(Container::Item { .. }) => {
                    let neighbor = self
                        .nodes
                        .get(insert_at)
                        .or_else(|| insert_at.checked_sub(1).and_then(|k| self.nodes.get(k)));
                    let existing_sub = neighbor
                        .filter(|n| n.path.starts_with(&target_path))
                        .and_then(|n| n.path.get(target_path.len()))
                        .filter(|c| matches!(c, Container::List { .. }))
                        .cloned();
                    let sub_list = existing_sub.unwrap_or_else(|| Container::List {
                        key: self.ids.key(),
                        ordered: was_ordered,
                        tight: true,
                    });
                    for n in &mut moved {
                        let mut p = target_path.clone();
                        p.push(sub_list.clone());
                        p.extend_from_slice(&n.path[d..]);
                        n.path = p;
                        n.dirty = true;
                    }
                }
                None | Some(Container::Quote { .. }) => {
                    for n in &mut moved {
                        let was_unit_leaf = n.path.len() == d + 1;
                        n.path.splice(..=d, target_path.iter().cloned());
                        n.dirty = true;
                        if was_unit_leaf {
                            n.syntax.task = None;
                            if n.path.is_empty() && n.is_text() {
                                let heading = matches!(n.role(), Some(Role::Heading(_)));
                                let closer = std::mem::take(&mut n.syntax.closer);
                                n.syntax = Syntax {
                                    closer: if heading { closer } else { String::new() },
                                    setext: heading && n.syntax.setext,
                                    ..n.syntax.line_ends()
                                };
                            }
                        }
                    }
                }
            }
        } else if let Some(n) = moved.first_mut() {
            match target_path.last() {
                Some(Container::List { .. }) => {
                    n.path = target_path.clone();
                    n.path.push(Container::Item {
                        key: self.ids.key(),
                    });
                    n.syntax.task = task_override.unwrap_or(false).then(TaskBox::unchecked);
                    n.dirty = true;
                }
                None | Some(Container::Quote { .. }) | Some(Container::Item { .. }) => {
                    n.path = target_path.clone();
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

        // If moving index 0 of an ordered list elsewhere, preserve the list's start
        // number on the surviving new first item without touching later siblings.
        let src_first_surviving = unit.item_depth.and_then(|sd| {
            let list = self.sequential_list(head, sd)?;
            let survives = self.nodes.get(unit.range.end)?.key_at(sd - 1) == Some(list);
            (survives && self.is_first_item_of_list(head, list, sd)).then(|| {
                let orig_start = self.format.list_start(&self.nodes[head], sd);
                (sd, orig_start.unwrap_or(1))
            })
        });

        let (range, combined) = if insert_at >= unit.range.start && insert_at <= unit.range.end {
            if let Some((sd, orig_start)) = src_first_surviving.filter(|&(sd, _)| {
                moved.first().and_then(|n| n.key_at(sd - 1)) != self.nodes[head].key_at(sd - 1)
            }) {
                let surv_end = self.item_leaf_end(unit.range.end, sd);
                let mut surv = self.nodes[unit.range.end..surv_end].to_vec();
                self.set_item_start_number(&mut surv, sd, orig_start);
                let mut out = moved;
                out.extend(surv);
                (unit.range.start..surv_end, out)
            } else {
                (unit.range.clone(), moved)
            }
        } else if insert_at < unit.range.start {
            let mut middle = self.nodes[insert_at..unit.range.start].to_vec();
            let mid_tail = middle
                .iter()
                .rposition(|n| !is_void(n))
                .or_else(|| middle.len().checked_sub(1));
            let between_gap = mid_tail.map(|k| middle[k].gap.clone()).unwrap_or_default();
            let after_gap = moved.last().map(|n| n.gap.clone()).unwrap_or_default();
            if let Some(last) = moved.last_mut() {
                last.gap = between_gap;
                self.clear_blank_gap(last);
            }
            if let Some(k) = mid_tail {
                middle[k].gap = after_gap;
                for v in &mut middle[k + 1..] {
                    self.clear_blank_gap(v);
                }
            }
            if unit.range.end == self.nodes.len() {
                if let (Some(old_last), Some(new_last)) = (moved.last_mut(), middle.last_mut()) {
                    Self::swap_eof_no_eol(old_last, new_last);
                }
            }
            let mut start = insert_at;
            let mut end = unit.range.end;
            let mut out = Vec::new();
            if matches!(tight_join, TightJoin::WithPrevTight) {
                if let Some(prev_idx) = insert_at.checked_sub(1) {
                    let mut lead = self.nodes[prev_idx].clone();
                    lead.gap.clear();
                    out.push(lead);
                    start = prev_idx;
                }
            }
            out.extend(moved);
            out.extend(middle);
            if let Some((sd, orig_start)) = src_first_surviving {
                let surv_end = self.item_leaf_end(unit.range.end, sd);
                let mut surv = self.nodes[unit.range.end..surv_end].to_vec();
                self.set_item_start_number(&mut surv, sd, orig_start);
                out.extend(surv);
                end = surv_end;
            }
            (start..end, out)
        } else {
            let mut middle = self.nodes[unit.range.end..insert_at].to_vec();
            let mid_tail = middle
                .iter()
                .rposition(|n| !is_void(n))
                .or_else(|| middle.len().checked_sub(1));
            let between_gap = moved.last().map(|n| n.gap.clone()).unwrap_or_default();
            let after_gap = if insert_at == self.nodes.len() {
                middle.last().map(|n| n.gap.clone()).unwrap_or_default()
            } else {
                mid_tail.map(|k| middle[k].gap.clone()).unwrap_or_default()
            };
            if let Some(k) = mid_tail {
                middle[k].gap = between_gap;
                for v in &mut middle[k..] {
                    self.clear_blank_gap(v);
                }
            }
            if let Some(last) = moved.last_mut() {
                last.gap = if matches!(tight_join, TightJoin::WithNextTight) {
                    String::new()
                } else {
                    after_gap
                };
            }
            if insert_at == self.nodes.len() {
                if let (Some(old_last), Some(new_last)) = (middle.last_mut(), moved.last_mut()) {
                    Self::swap_eof_no_eol(old_last, new_last);
                }
            }
            if let Some((sd, orig_start)) = src_first_surviving {
                self.set_item_start_number(&mut middle, sd, orig_start);
            }
            let mut out = middle;
            out.extend(moved);
            (unit.range.start..insert_at, out)
        };

        self.commit(range, combined, self.selection, EditKind::Structure)
    }

    /// Converts the caret's leaf (or all text leaves touched by a selection)
    /// into `kind`, keeping container `path` and `syntax` coherent.
    pub fn convert(&mut self, kind: BlockKind) -> Option<Change> {
        let sel = self.selection?;
        let (_, _, ia, ib) = self.span(sel)?;

        // Single non-text node selected: supports Code <-> text conversions.
        if ia == ib && !self.nodes[ia].is_text() {
            if matches!(kind, BlockKind::Code | BlockKind::Rule) {
                return None;
            }
            let mut lines = self.format.code_lines(&self.nodes[ia])?;
            if lines.is_empty() {
                lines.push(String::new());
            }
            let orig = &self.nodes[ia];
            let mut new_nodes: Vec<Node> = lines
                .iter()
                .enumerate()
                .map(|(k, line)| {
                    let (id, path) = if k == 0 {
                        (orig.id, orig.path.clone())
                    } else {
                        (self.ids.node(), sibling_path(&mut self.ids, &orig.path))
                    };
                    Node {
                        syntax: Syntax {
                            crlf: orig.syntax.crlf,
                            ..Syntax::default()
                        },
                        ..Node::text(id, path, Role::Paragraph, Rich::plain(line))
                    }
                })
                .collect();
            if let Some(last) = new_nodes.last_mut() {
                last.syntax.no_eol = orig.syntax.no_eol;
                last.gap = orig.gap.clone();
            }
            if kind != BlockKind::Paragraph {
                let _ = self.apply_text_block_kind(ia, &mut new_nodes, kind);
            }
            let after = self.caret_at(new_nodes[0].id, 0);
            return self.commit(ia..ia + 1, new_nodes, after, EditKind::Structure);
        }

        if matches!(kind, BlockKind::Code | BlockKind::Rule) {
            let (first, last) = (&self.nodes[ia], &self.nodes[ib]);
            let path = strip_outer_list(&first.path);
            let (id, crlf, no_eol) = (first.id, first.syntax.crlf, last.syntax.no_eol);
            let mut node = if kind == BlockKind::Rule {
                self.format.make_rule(id, path, crlf, no_eol)?
            } else {
                if ia == ib && self.format.code_lines(first).is_some() {
                    return None;
                }
                let mut lines: Vec<String> = Vec::new();
                for n in &self.nodes[ia..=ib] {
                    if let Some(rich) = n.rich() {
                        lines.extend(rich.text().split('\n').map(ToString::to_string));
                    } else {
                        lines.extend(self.format.code_lines(n)?);
                    }
                }
                self.format.make_code(id, &lines, path, crlf, no_eol)?
            };
            node.gap = self.gap_after(ia, ib);
            let after = self.caret_at(id, 0);
            return self.commit(ia..ib + 1, vec![node], after, EditKind::Structure);
        }

        // Expand range to cover any child leaves of an Item whose List order-kind changes.
        let mut start_incl = ia;
        let mut end_excl = ib + 1;
        if matches!(
            kind,
            BlockKind::Bullet | BlockKind::Ordered | BlockKind::Task
        ) {
            let want_ordered = kind == BlockKind::Ordered;
            let mut i = ia;
            while i < end_excl {
                let n = &self.nodes[i];
                let switches = |&d: &usize| n.path[d - 1].is_ordered_list() != want_ordered;
                if let Some(d) = n.innermost_item().filter(switches) {
                    let item_key = Some(n.path[d].key());
                    while start_incl > 0 && self.nodes[start_incl - 1].key_at(d) == item_key {
                        start_incl -= 1;
                    }
                    while end_excl < self.nodes.len() && self.nodes[end_excl].key_at(d) == item_key
                    {
                        end_excl += 1;
                    }
                }
                i += 1;
            }
        }

        let mut nodes = self.nodes[start_incl..end_excl].to_vec();
        if !self.apply_text_block_kind(start_incl, &mut nodes, kind) {
            return None;
        }
        self.commit(start_incl..end_excl, nodes, Some(sel), EditKind::Structure)
    }

    /// Replaces leaf `i` with a thematic break rule followed by an empty
    /// trailing paragraph (caret lands in that trailing paragraph).
    pub(super) fn replace_with_rule(
        &mut self,
        i: usize,
        kind: EditKind,
        now: Instant,
    ) -> Option<Change> {
        let orig = self.nodes.get(i)?;
        let path = strip_outer_list(&orig.path);
        let rule_id = self.ids.node();
        let rule = self
            .format
            .make_rule(rule_id, path.clone(), orig.syntax.crlf, false)?;
        let para_id = self.ids.node();
        let trailing = Node {
            gap: orig.gap.clone(),
            syntax: orig.syntax.line_ends(),
            ..Node::paragraph(para_id, path)
        };
        let after = self.caret_at(para_id, 0);
        Some(self.commit_at(i..i + 1, vec![rule, trailing], after, kind, now))
    }

    /// `/` menu: replaces the current empty or `/filter` text node with `kind`
    /// in a single transaction (`removed` preserves the original slash node so one
    /// `⌘Z` restores `/filter`). For `Code` and `Rule`, creates the block node and
    /// places the caret cleanly.
    pub fn insert_block(&mut self, kind: BlockKind) -> Option<Change> {
        let sel = self.selection?;
        if sel.anchor.node != sel.head.node {
            return None;
        }
        let (i, _) = self.caret_pos()?;
        let orig = &self.nodes[i];
        let text = orig.rich()?.text();
        let text_empty = text.is_empty();
        if !text_empty && !text.starts_with(['/', '／']) {
            return None;
        }
        let new_id = self.ids.node();
        let after = self.caret_at(new_id, 0);

        if kind == BlockKind::Code {
            let path = strip_outer_list(&orig.path);
            let (crlf, no_eol) = (orig.syntax.crlf, orig.syntax.no_eol);
            let mut code = self
                .format
                .make_code(new_id, &[String::new()], path, crlf, no_eol)?;
            code.gap = orig.gap.clone();
            return self.commit(i..i + 1, vec![code], after, EditKind::Structure);
        }

        if kind == BlockKind::Rule {
            return self.replace_with_rule(i, EditKind::Structure, Instant::now());
        }

        let mut blank = with_rich(orig, Rich::default());
        blank.id = new_id;
        blank.raw.clear();
        let mut nodes = vec![blank];
        let changed = self.apply_text_block_kind(i, &mut nodes, kind);
        if !changed && text_empty {
            return None;
        }
        self.commit(i..i + 1, nodes, after, EditKind::Structure)
    }

    /// Applies a text `BlockKind` (`Paragraph`, `Heading`, `Bullet`, `Ordered`,
    /// `Task`, `Quote`) across `nodes` starting at document index `base_idx`.
    /// Returns `true` when at least one node changed shape or path.
    fn apply_text_block_kind(
        &mut self,
        base_idx: usize,
        nodes: &mut [Node],
        kind: BlockKind,
    ) -> bool {
        let mut any_changed = false;
        // Remap switched list keys (e.g. old Bullet key -> new Ordered key) so
        // items from the same source list share one destination list and keep children.
        let mut switched_list: HashMap<u64, Container> = HashMap::new();
        let mut last_new_quote: Option<(usize, Container)> = None;

        for idx in 0..nodes.len() {
            if !nodes[idx].is_text() {
                continue;
            }
            let prev = match idx.checked_sub(1) {
                Some(p) => Some(nodes[p].clone()),
                None => base_idx.checked_sub(1).map(|p| self.nodes[p].clone()),
            };
            let n = &mut nodes[idx];
            let before = (n.path.clone(), n.kind.clone(), n.syntax.task.clone());

            match kind {
                BlockKind::Paragraph => {
                    let was_heading = matches!(n.role(), Some(Role::Heading(_)));
                    n.set_role(Role::Paragraph);
                    if was_heading {
                        n.syntax.closer.clear();
                        n.syntax.setext = false;
                        if !n.is_item() {
                            n.syntax.opener.clear();
                            n.syntax.indent.clear();
                        }
                    } else if n.is_item() || matches!(n.path.last(), Some(Container::Quote { .. }))
                    {
                        if n.is_item() {
                            leave_item(n);
                        } else {
                            n.path.pop();
                        }
                        if n.path.is_empty() {
                            n.syntax = n.syntax.line_ends();
                        }
                    }
                }
                BlockKind::Heading(level) => {
                    if n.is_item() {
                        n.path = strip_outer_list(&n.path);
                        let mut levels = std::mem::take(&mut n.syntax.levels);
                        levels.truncate(n.path.len());
                        n.syntax = Syntax {
                            levels,
                            ..n.syntax.line_ends()
                        };
                    }
                    n.set_role(Role::Heading(level.clamp(1, 6)));
                    n.syntax.closer.clear();
                    n.syntax.setext = false;
                }
                BlockKind::Bullet | BlockKind::Ordered | BlockKind::Task => {
                    let want_ordered = kind == BlockKind::Ordered;
                    let want_task = kind == BlockKind::Task;
                    n.set_role(Role::Paragraph);
                    n.syntax.closer.clear();
                    n.syntax.setext = false;

                    if let Some(d) = n.innermost_item() {
                        let old_list_key = n.path[d - 1].key();
                        if n.path[d - 1].is_ordered_list() != want_ordered {
                            let new_list = switched_list.entry(old_list_key).or_insert_with(|| {
                                Container::List {
                                    key: self.ids.key(),
                                    ordered: want_ordered,
                                    tight: true,
                                }
                            });
                            n.path[d - 1] = new_list.clone();
                            let item_key = n.path[d].key();
                            stale_level(n, item_key);
                            n.dirty = true;
                        } else if let Some(new_list) = switched_list.get(&old_list_key) {
                            // Child leaf whose parent item switched its enclosing list layer.
                            n.path[d - 1] = new_list.clone();
                            n.dirty = true;
                        }
                        if !want_task {
                            n.syntax.task = None;
                        } else if n.syntax.task.is_none() && item_starts_at(prev.as_ref(), n, d) {
                            n.syntax.task = Some(TaskBox::unchecked());
                        }
                    } else {
                        let list_change = if want_ordered {
                            BlockChange::Ordered
                        } else if want_task {
                            BlockChange::Task
                        } else {
                            BlockChange::Bullet
                        };
                        self.reshape_after(prev, base_idx + idx, n, Some(list_change));
                    }
                }
                BlockKind::Quote => {
                    n.set_role(Role::Paragraph);
                    n.syntax.closer.clear();
                    n.syntax.setext = false;
                    if n.is_item() {
                        n.path = strip_outer_list(&n.path);
                        n.syntax.task = None;
                        n.syntax.opener.clear();
                        n.syntax.indent.clear();
                    }
                    if matches!(n.path.last(), Some(Container::Quote { .. })) {
                        last_new_quote = None;
                    } else {
                        let depth = n.path.len();
                        let q = match &last_new_quote {
                            Some((d, q)) if *d == depth => q.clone(),
                            _ => Container::Quote {
                                key: self.ids.key(),
                            },
                        };
                        last_new_quote = Some((depth, q.clone()));
                        n.path.push(q);
                    }
                }
                BlockKind::Code | BlockKind::Rule => {}
            }

            if (&before.0, &before.1, &before.2) != (&n.path, &n.kind, &n.syntax.task) {
                n.dirty = true;
                any_changed = true;
            }
        }

        // Propagate switched List keys into any remaining trailing sub-leaves
        // (handled by widened range in `convert`! Wait: check `nodes[idx]` at outer `d`).
        if !switched_list.is_empty() {
            for n in nodes.iter_mut() {
                for c in &mut n.path {
                    if let Some(new_c) = switched_list.get(&c.key()) {
                        if c != new_c {
                            *c = new_c.clone();
                            n.dirty = true;
                        }
                    }
                }
            }
        }

        any_changed
    }

    /// Gives `nodes` new ids, and new keys to their containers from depth
    /// `from` on: one new key for each old one, also in the recorded prefixes.
    fn fresh_ids(&mut self, nodes: &mut [Node], from: usize) {
        let mut key_map: HashMap<u64, u64> = HashMap::new();
        for n in nodes {
            n.id = self.ids.node();
            for c in &mut n.path[from..] {
                let key = c.key_mut();
                *key = *key_map.entry(*key).or_insert_with(|| self.ids.key());
            }
            for l in &mut n.syntax.levels {
                if let Some(&new_k) = key_map.get(&l.key) {
                    l.key = new_k;
                }
            }
        }
    }

    /// Duplicates the unit at the caret immediately after itself, with fresh
    /// node ids and container keys. Returns `None` on an empty document.
    pub fn duplicate_unit(&mut self) -> Option<Change> {
        if matches!(&self.nodes[..], [n] if n.path.is_empty() && is_void(n) && n.gap.is_empty()) {
            return None;
        }
        let (a, _, ia, ib) = self.span(self.selection?)?;
        let range = self.unit_span(ia, ib)?;
        let unit = self.unit_at(range.start)?;

        let mut dup = self.nodes[range.clone()].to_vec();
        self.fresh_ids(&mut dup, unit.container_len);

        // The caret goes to the copy of its node.
        let target = dup.get(ia.saturating_sub(range.start));
        let target_byte = target.and_then(|n| Some(a.byte.min(n.rich()?.len())));
        let after = self.caret_at(target.map_or(dup[0].id, |n| n.id), target_byte.unwrap_or(0));

        // Keep numbering valid if duplicating inside a sequentially numbered ordered list.
        let sequential = |&d: &usize| self.sequential_list(range.start, d).is_some();
        if let Some(d) = unit.item_depth.filter(sequential) {
            Self::invalidate_item_prefix(&mut dup, d);
        }

        if range.end == self.nodes.len() && self.nodes[range.end - 1].syntax.no_eol {
            let mut orig_last = self.nodes[range.end - 1].clone();
            if let Some(dup_last) = dup.last_mut() {
                Self::swap_eof_no_eol(&mut orig_last, dup_last);
            }
            self.clear_blank_gap(&mut orig_last);
            let mut nodes = vec![orig_last];
            nodes.extend(dup);
            return self.commit(range.end - 1..range.end, nodes, after, EditKind::Structure);
        }

        self.commit(range.end..range.end, dup, after, EditKind::Structure)
    }

    /// Deletes the unit at the caret (a list item removes all its descendants)
    /// and moves the caret to a neighbouring node.
    pub fn delete_unit(&mut self) -> Option<Change> {
        let (_, _, ia, ib) = self.span(self.selection?)?;
        let range = self.unit_span(ia, ib)?;

        let kept = kept_gaps(&*self.format, &self.nodes[range.clone()]);
        let after_written = self.nodes[range.end..].iter().any(|n| !is_void(n));
        // `kept` goes after the gap of a node before, or in its place when
        // that gap holds no text.
        let keep_after = |prev: &mut Node, kept: String| {
            if self.format.blank_gap(&prev.gap) {
                prev.gap = kept;
            } else {
                prev.gap.push_str(&kept);
            }
        };

        let after = self.nodes[range.end..]
            .iter()
            .find(|n| n.is_text())
            .or_else(|| self.nodes[..range.start].iter().rev().find(|n| n.is_text()))
            .or_else(|| self.nodes.get(range.end))
            .or_else(|| range.start.checked_sub(1).map(|i| &self.nodes[i]))
            .and_then(|n| self.caret_at(n.id, 0));

        // Removing everything leaves a single empty paragraph (like `Document::replace`).
        if range.start == 0 && range.end == self.nodes.len() {
            let id = self.ids.node();
            let empty = Node {
                dirty: !kept.is_empty(),
                gap: kept,
                ..Node::paragraph(id, Vec::new())
            };
            let after = self.caret_at(id, 0);
            return self.commit(range, vec![empty], after, EditKind::Delete);
        }

        // Nothing written follows the deleted range: strip trailing blank gap from
        // the preceding written node (while preserving any link definitions in `kept`).
        if !after_written {
            if let Some(p) = self.nodes[..range.start].iter().rposition(|n| !is_void(n)) {
                let mut nodes = self.nodes[p..range.start].to_vec();
                keep_after(&mut nodes[0], kept);
                return self.commit(p..range.end, nodes, after, EditKind::Delete);
            }
        }

        // Preserve non-blank gap text (definitions) when a node before it remains.
        let mut replacement: Vec<Node> = Vec::new();
        let mut del_range = range.clone();
        if !kept.is_empty() {
            if let Some(p) = del_range.start.checked_sub(1) {
                let mut prev = self.nodes[p].clone();
                keep_after(&mut prev, kept);
                replacement.push(prev);
                del_range.start = p;
            } else {
                replacement.push(Node {
                    gap: kept,
                    ..Node::paragraph(self.ids.node(), Vec::new())
                });
            }
        }

        // If deleting from the start of a sequentially numbered ordered list,
        // update the surviving new first item at each qualifying list depth
        // (outer item takeover and/or inner list new index 0) to the original start.
        if let Some(next_node) = self.nodes.get(range.end) {
            let deleted_start = &self.nodes[range.start];
            let max_d = deleted_start.path.len().min(next_node.path.len());
            let depths: Vec<(usize, u64)> = (1..max_d)
                .filter(|&d| {
                    let list = deleted_start.path[d - 1].key();
                    list == next_node.path[d - 1].key()
                        && deleted_start.path[d].is_item()
                        && next_node.path[d].is_item()
                        && self.sequential_list(range.start, d).is_some()
                        && self.is_first_item_of_list(range.start, list, d)
                })
                .map(|d| (d, self.format.list_start(deleted_start, d).unwrap_or(1)))
                .collect();
            if let Some(max_surv_end) = depths
                .iter()
                .map(|&(d, _)| self.item_leaf_end(range.end, d))
                .max()
            {
                let mut surv = self.nodes[range.end..max_surv_end].to_vec();
                for (d, orig_start) in depths {
                    let d_len = self.item_leaf_end(range.end, d) - range.end;
                    self.set_item_start_number(&mut surv[..d_len], d, orig_start);
                }
                replacement.extend(surv);
                del_range.end = max_surv_end;
            }
        }

        self.commit(del_range, replacement, after, EditKind::Delete)
    }

    /// Copies the current non-collapsed selection as a [`Fragment`]. Returns
    /// `None` when no selection exists or it is collapsed.
    pub fn copy_fragment(&self) -> Option<Fragment> {
        let sel = self.selection?;
        if sel.is_collapsed() {
            return None;
        }
        let plain = self.selected_text()?;
        let (a, b, ia, ib) = self.span(sel)?;

        let mut nodes: Vec<Node> = Vec::new();
        let mut inline = false;

        if ia == ib {
            let n = &self.nodes[ia];
            let mut cloned = if let Some(rich) = n.rich() {
                let from = floor_boundary(rich.text(), a.byte);
                let to = floor_boundary(rich.text(), b.byte);
                let piece = rich.slice(from..to);
                let full = from == 0 && to == rich.len();
                inline = !full || (n.path.is_empty() && n.role() == Some(Role::Paragraph));
                if full {
                    with_rich(n, piece)
                } else {
                    Node::text(n.id, Vec::new(), Role::Paragraph, piece)
                }
            } else {
                let mut cloned = n.clone();
                // The selected code only (lead decision B).
                let _ = code_slice(&mut cloned, Some(a.byte), Some(b.byte));
                cloned
            };
            cloned.gap.clear();
            cloned.syntax.no_eol = false;
            nodes.push(cloned);
        } else {
            for (k, n) in self.nodes[ia..=ib].iter().enumerate() {
                let mut cloned = n.clone();
                cloned.syntax.no_eol = false;
                if k == 0 {
                    if let Some(rich) = n.rich() {
                        let from = floor_boundary(rich.text(), a.byte);
                        put_rich(&mut cloned, rich.slice(from..rich.len()));
                        if from > 0 {
                            cloned.path.clear();
                            cloned.syntax = Syntax::default();
                            cloned.set_role(Role::Paragraph);
                        }
                    }
                    if !code_slice(&mut cloned, Some(a.byte), None) {
                        // None of the code is selected (review r3 #3).
                        continue;
                    }
                } else if k == ib - ia {
                    cloned.gap.clear();
                    if let Some(rich) = n.rich() {
                        let to = floor_boundary(rich.text(), b.byte);
                        if to < rich.len() {
                            put_rich(&mut cloned, rich.slice(0..to));
                        }
                    }
                    if !code_slice(&mut cloned, None, Some(b.byte)) {
                        continue;
                    }
                }
                nodes.push(cloned);
            }
            if let Some(last) = nodes.last_mut() {
                last.gap.clear();
            }
        }

        Some(Fragment {
            hash: hash_plain(&plain),
            plain,
            nodes,
            inline,
            format: self.format.clone(),
        })
    }

    /// Copies the block unit rooted at `id` as a [`Fragment`] (for block-menu
    /// "Copy as Markdown").
    pub fn copy_unit_fragment(&self, id: NodeId) -> Option<Fragment> {
        let idx = self.index_of(id)?;
        let unit = self.unit_at(idx)?;
        let outer_len = unit.item_depth.map_or(unit.container_len, |d| d - 1);
        let unit_nodes = &self.nodes[unit.range.clone()];
        let plain: String = unit_nodes
            .iter()
            .map(|n| match n.rich() {
                Some(r) => r.text().to_string(),
                None => self.format.opaque_plain(n),
            })
            .collect::<Vec<_>>()
            .join("\n");
        let mut nodes: Vec<Node> = unit_nodes
            .iter()
            .cloned()
            .map(|mut n| {
                if outer_len > 0 {
                    n.path.drain(..outer_len);
                    n.dirty = true;
                }
                n.syntax.no_eol = false;
                n
            })
            .collect();
        if let Some(last) = nodes.last_mut() {
            last.gap.clear();
        }
        Some(Fragment {
            hash: hash_plain(&plain),
            inline: matches!(&nodes[..], [n] if n.path.is_empty() && n.role() == Some(Role::Paragraph)),
            plain,
            nodes,
            format: self.format.clone(),
        })
    }

    /// Pastes clipboard `text` as one transaction, matching `internal` by normalized
    /// plain-text hash, else parsing Markdown when block syntax is present, else
    /// inserting plain text line-by-line (decisions #94).
    pub fn paste(&mut self, text: &str, internal: Option<&Fragment>) -> Option<Change> {
        let sel = self.selection?;
        let norm = normalize_eol(text);

        if let Some(frag) =
            internal.filter(|f| f.hash == hash_plain(&norm) && f.plain == norm.as_ref())
        {
            if frag.inline && frag.nodes.len() == 1 {
                if let Some(frag_rich) = frag.nodes[0].rich() {
                    return self.paste_inline_rich(sel, frag_rich.clone());
                }
            }
            let mut pasted = frag.nodes.clone();
            self.fresh_ids(&mut pasted, 0);
            return self.paste_block_nodes(sel, pasted);
        }

        let parsed = self.format.parse(&norm, &mut self.ids);
        let has_block = !parsed.prefix.is_empty()
            || parsed.nodes.len() > 1
            || parsed
                .nodes
                .iter()
                .any(|n| !n.path.is_empty() || !matches!(n.role(), Some(Role::Paragraph)));
        if has_block && !parsed.nodes.is_empty() {
            return self.paste_block_nodes(sel, parsed.nodes);
        }

        self.paste_plain_lines(sel, &norm)
    }

    /// Replaces nodes `ia..=ib` by the first of them with the text `head`
    /// then `tail`, the caret between the two.
    fn join_ends(&mut self, ia: usize, ib: usize, mut head: Rich, tail: Rich) -> Option<Change> {
        let caret_byte = head.len();
        head.append(tail);
        let mut node = with_rich(&self.nodes[ia], head);
        if ia != ib {
            node.gap = self.gap_after(ia, ib);
            node.syntax.no_eol = self.nodes[ib].syntax.no_eol;
        }
        let after = self.caret_at(node.id, caret_byte);
        self.commit(ia..ib + 1, vec![node], after, EditKind::Structure)
    }

    fn paste_inline_rich(&mut self, sel: Selection, frag_rich: Rich) -> Option<Change> {
        let (a, b, ia, ib) = self.span(sel)?;
        let mut head = rich_before(self.nodes[ia].rich()?, a.byte);
        head.append(frag_rich);
        let tail = rich_from(self.nodes[ib].rich()?, b.byte);
        self.join_ends(ia, ib, head, tail)
    }

    fn paste_plain_lines(&mut self, sel: Selection, text: &str) -> Option<Change> {
        if text.is_empty() && sel.is_collapsed() {
            return None;
        }
        let (a, b, ia, ib) = self.span(sel)?;
        let (first, last_src) = (&self.nodes[ia], &self.nodes[ib]);
        let hr = first.rich()?;
        let from = floor_boundary(hr.text(), a.byte);
        let tail = rich_from(last_src.rich()?, b.byte);
        let marks: Marks = self.pending.take().unwrap_or_else(|| hr.marks_at(from));
        // A line of the pasted text, with the marks at the caret.
        let line_rich = |mut rich: Rich, line: &str| {
            if !line.is_empty() {
                rich.insert(rich.len(), line, marks.clone());
            }
            rich
        };

        let lines: Vec<&str> = text.split('\n').collect();
        let head = line_rich(hr.slice(0..from), lines[0]);
        if lines.len() == 1 {
            return self.join_ends(ia, ib, head, tail);
        }

        let mut first_out = with_rich(first, head);
        first_out.syntax.no_eol = false;
        first_out.gap.clear();
        let mut out = vec![first_out];
        // Each further line is a node like the first: a new item when that is one.
        let role = if first.is_item() {
            first.role().unwrap_or(Role::Paragraph)
        } else {
            Role::Paragraph
        };
        for &line in &lines[1..] {
            let path = sibling_path(&mut self.ids, &first.path);
            out.push(Node {
                syntax: Syntax {
                    no_eol: false,
                    ..first.syntax.sibling()
                },
                ..Node::text(
                    self.ids.node(),
                    path,
                    role,
                    line_rich(Rich::default(), line),
                )
            });
        }
        // The last line takes the text after the selection, with the gap
        // and the line end of the last selected node.
        let last = out.last_mut()?;
        let after = self.caret_at(last.id, last.rich().map_or(0, Rich::len));
        if let Kind::Text { rich, .. } = &mut last.kind {
            rich.append(tail);
        }
        last.gap = self.gap_after(ia, ib);
        last.syntax.no_eol = last_src.syntax.no_eol;
        if last.path.is_empty() {
            last.syntax = last_src.syntax.line_ends();
        }
        self.commit(ia..ib + 1, out, after, EditKind::Structure)
    }

    fn paste_block_nodes(&mut self, sel: Selection, mut pasted: Vec<Node>) -> Option<Change> {
        let caret_node = pasted.last()?;
        let caret = self.caret_at(caret_node.id, caret_node.rich().map_or(0, Rich::len));
        let (a, b, ia, ib) = self.span(sel)?;
        let last_src = &self.nodes[ib];
        let trail_gap = self.gap_after(ia, ib);
        let trail_no_eol = last_src.syntax.no_eol;

        let head = self.nodes[ia].rich().map(|hr| rich_before(hr, a.byte));
        let head = head.unwrap_or_default();
        let tail = last_src.rich().map(|tr| rich_from(tr, b.byte));
        let tail = tail.unwrap_or_default();

        let common = common_depth(&self.nodes[ia].path, &last_src.path);
        let enc_path = self.nodes[ia].path[..common].to_vec();

        // Splicing top-level list items into an enclosing item (without subsequent
        // child blocks of that item) inserts them directly into the enclosing list.
        let item_continues = self.nodes.get(ib + 1).is_some_and(|next| {
            enc_path
                .last()
                .is_some_and(|c| c.is_item() && next.key_at(enc_path.len() - 1) == Some(c.key()))
        });
        let pasted_is_list_only = pasted
            .iter()
            .all(|n| n.path.first().is_some_and(Container::is_list));

        let into_list = !item_continues
            && pasted_is_list_only
            && enc_path.last().is_some_and(Container::is_item)
            && enc_path.len() >= 2;
        // Into the enclosing list, the pasted items give up their own list.
        let (own, outer) = if into_list {
            (1, &enc_path[..enc_path.len() - 1])
        } else {
            (0, &enc_path[..])
        };
        if !outer.is_empty() {
            for n in &mut pasted {
                n.path.splice(..own, outer.iter().cloned());
                n.dirty = true;
            }
        }

        // The text after the selection joins a last pasted text node, else
        // it is a node of its own.
        let mut tail_leftover = Rich::default();
        if !tail.is_empty() {
            match pasted.last_mut() {
                Some(Node {
                    kind: Kind::Text { rich, .. },
                    dirty,
                    ..
                }) if !item_continues => {
                    rich.append(tail);
                    *dirty = true;
                }
                _ => tail_leftover = tail,
            }
        }

        let mut out: Vec<Node> = Vec::new();
        // Keep the item starter before child sub-leaves if nothing else starts this Item.
        if !head.is_empty() || (item_continues && !enc_path.is_empty()) {
            let mut h_node = with_rich(&self.nodes[ia], head);
            h_node.syntax.no_eol = false;
            h_node.gap.clear();
            out.push(h_node);
        }
        out.extend(pasted);
        if !tail_leftover.is_empty() {
            let mut t_node = with_rich(last_src, tail_leftover);
            t_node.id = self.ids.node();
            if !item_continues {
                if let Some(Container::Item { key }) = t_node.path.last_mut() {
                    *key = self.ids.key();
                }
            }
            t_node.gap = trail_gap;
            t_node.syntax.no_eol = trail_no_eol;
            out.push(t_node);
        } else if let Some(last) = out.last_mut() {
            let changed_eol = last.syntax.no_eol != trail_no_eol;
            last.gap = trail_gap;
            last.syntax.no_eol = trail_no_eol;
            if changed_eol {
                last.dirty = true;
            }
        }

        self.commit(ia..ib + 1, out, caret, EditKind::Structure)
    }
}

/// The index next to `pos` in direction `dir`, when it is inside `0..len`.
fn neighbor(pos: usize, dir: i8, len: usize) -> Option<usize> {
    if dir < 0 {
        pos.checked_sub(1)
    } else {
        Some(pos + 1).filter(|&next| next < len)
    }
}

/// Makes `n` take its prefix for the container `key` again (`relevel`).
fn stale_level(n: &mut Node, key: u64) {
    if let Some(p) = n.syntax.levels.iter_mut().find(|l| l.key == key) {
        p.key = 0;
    }
}

/// `stale_level` for the leaves `nodes` starts with that are in the item
/// `key` at `depth`; its text leaves are written again.
fn stale_item(nodes: &mut [Node], depth: usize, key: u64) {
    let item = nodes
        .iter_mut()
        .take_while(|n| n.key_at(depth) == Some(key));
    for n in item {
        stale_level(n, key);
        if n.is_text() {
            n.dirty = true;
        }
    }
}

/// The text of `rich` before byte `at`, floored to a char boundary.
fn rich_before(rich: &Rich, at: usize) -> Rich {
    rich.slice(0..floor_boundary(rich.text(), at))
}

/// The text of `rich` from byte `at` on, floored to a char boundary.
fn rich_from(rich: &Rich, at: usize) -> Rich {
    rich.slice(floor_boundary(rich.text(), at)..rich.len())
}

/// `path` up to its outermost list.
pub(super) fn strip_outer_list(path: &[Container]) -> Vec<Container> {
    let first_list = path
        .iter()
        .position(Container::is_list)
        .unwrap_or(path.len());
    path[..first_list].to_vec()
}

pub(super) fn normalize_eol(s: &str) -> Cow<'_, str> {
    if !s.contains('\r') {
        Cow::Borrowed(s)
    } else {
        Cow::Owned(s.replace("\r\n", "\n").replace('\r', "\n"))
    }
}

fn hash_plain(s: &str) -> u64 {
    let norm = normalize_eol(s);
    let mut hasher = DefaultHasher::new();
    norm.hash(&mut hasher);
    hasher.finish()
}

/// Keeps the code of a `Kind::Code` node between the two bytes, the edges
/// a range delete keeps (lead decision B, review r2 #3). Other nodes stay.
/// `false`: a code node with none of its code selected, to leave out.
fn code_slice(node: &mut Node, from: Option<usize>, to: Option<usize>) -> bool {
    if let Kind::Code { text, .. } = &mut node.kind {
        let from = from.map_or(0, |b| floor_boundary(text, b));
        let to = to.map_or(text.len(), |b| floor_boundary(text, b)).max(from);
        if from == to && !text.is_empty() {
            return false;
        }
        if from > 0 || to < text.len() {
            *text = text[from..to].to_string();
            node.dirty = true;
        }
    }
    true
}
