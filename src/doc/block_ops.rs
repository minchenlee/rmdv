//! Block-level structural operations, slash-block insertion, and clipboard
//! fragments (MDV-051 M3, spec §5.2, §6.3, §6.7).

use std::borrow::Cow;
use std::collections::hash_map::DefaultHasher;
use std::collections::HashMap;
use std::hash::{Hash, Hasher};
use std::ops::Range;
use std::sync::Arc;
use std::time::Instant;

use super::document::{floor_boundary, is_void, kept_gaps, text_node, with_rich, Document};
use super::format::{BlockChange, Format};
use super::model::{Container, Kind, Node, NodeId, Pos, Role, Selection, Syntax, TaskBox};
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

#[derive(Clone, Copy, PartialEq, Eq)]
enum TightJoin {
    None,
    WithPrevTight,
    WithNextTight,
}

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
        self.container_units_from(unit.range.start, unit.container_len)
    }

    /// Sibling unit ranges around `anchor` sharing `nodes[anchor].path[..c_len]`.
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
            let n = &self.nodes[idx];
            if let Some(next_c) = n.path.get(c_len) {
                let key = next_c.key();
                let mut end = idx + 1;
                while end < c_end
                    && self.nodes[end].path.get(c_len).map(Container::key) == Some(key)
                {
                    end += 1;
                }
                if !self.nodes[idx..end].iter().all(is_void) {
                    units.push(idx..end);
                }
                idx = end;
            } else {
                if !is_void(n) {
                    units.push(idx..idx + 1);
                }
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

    /// True when `node_idx` is in the first item of the list container at `item_depth - 1`.
    fn is_first_item_of_list(&self, node_idx: usize, list_key: u64, item_depth: usize) -> bool {
        let Some(list_d) = item_depth.checked_sub(1) else {
            return false;
        };
        !self.nodes[..node_idx]
            .iter()
            .any(|n| n.path.get(list_d).map(Container::key) == Some(list_key))
    }

    /// Index just past the last leaf sharing `nodes[start]`'s item key at `item_depth`.
    fn item_leaf_end(&self, start: usize, item_depth: usize) -> usize {
        let Some(item_key) = self
            .nodes
            .get(start)
            .and_then(|n| n.path.get(item_depth))
            .map(Container::key)
        else {
            return start;
        };
        let mut end = start + 1;
        while self
            .nodes
            .get(end)
            .is_some_and(|n| n.path.get(item_depth).map(Container::key) == Some(item_key))
        {
            end += 1;
        }
        end
    }

    /// Writes `num` into the start leaf of `slice`'s item at `item_depth` and
    /// marks subsequent text leaves of that item to align indentation if needed.
    fn set_item_start_number(&self, slice: &mut [Node], item_depth: usize, num: u64) {
        let Some(first) = slice.first_mut() else {
            return;
        };
        self.format.set_list_number(first, item_depth, num);
        let Some(item_key) = first.path.get(item_depth).map(Container::key) else {
            return;
        };
        for n in slice.iter_mut().skip(1) {
            if n.path.get(item_depth).map(Container::key) != Some(item_key) {
                break;
            }
            if let Some(p) = n.syntax.levels.iter_mut().find(|l| l.key == item_key) {
                p.key = 0;
            }
            if n.is_text() {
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
        let siblings = self.container_units(&unit);
        let pos = siblings.iter().position(|r| r == &unit.range)?;
        let neighbor_pos = if dir < 0 {
            pos.checked_sub(1)
        } else if pos + 1 < siblings.len() {
            Some(pos + 1)
        } else {
            None
        };

        let Some(neighbor_pos) = neighbor_pos else {
            let dest = self.escape_move_target(&unit, dir)?;
            return self.move_unit_into(
                &unit,
                dest.insert_at,
                dest.target_path,
                dest.task_override,
                dest.preserve_start_override,
                dest.tight_join,
            );
        };

        let (a_range, b_range, moving_first_down) = if dir < 0 {
            (siblings[neighbor_pos].clone(), unit.range.clone(), false)
        } else {
            (unit.range.clone(), siblings[neighbor_pos].clone(), true)
        };
        if a_range.end > b_range.start
            || !self.nodes[a_range.end..b_range.start].iter().all(is_void)
        {
            return None;
        }
        let between_void = self.nodes[a_range.end..b_range.start].to_vec();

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
            let list_key = self.nodes[unit.range.start].path[d - 1].key();
            let was_at_start = self.is_first_item_of_list(a_range.start, list_key, d);
            let orig_start = if was_at_start {
                self.format
                    .list_start(&self.nodes[a_range.start], d)
                    .unwrap_or(1)
            } else {
                1
            };
            if moving_first_down {
                if was_at_start {
                    self.set_item_start_number(&mut b, d, orig_start);
                }
                Self::invalidate_item_prefix(&mut a, d);
            } else {
                Self::invalidate_item_prefix(&mut b, d);
            }
        }

        let mut combined = b;
        combined.extend(between_void);
        combined.extend(a);

        let tx = self.build(
            a_range.start..b_range.end,
            combined,
            Some(sel),
            EditKind::Structure,
        );
        Some(self.apply_at(tx, Instant::now()))
    }

    fn container_span(&self, anchor: usize, depth: usize, key: u64) -> Range<usize> {
        let mut start = anchor;
        while start > 0 && self.nodes[start - 1].path.get(depth).map(Container::key) == Some(key) {
            start -= 1;
        }
        let end = self.item_leaf_end(anchor, depth);
        start..end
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

    /// Computes destination for a list item hopping over an adjacent unit or
    /// escaping a quote directly enclosing the list (`prefix_len == d - 1`).
    fn escape_list_in_outer(&mut self, unit: &UnitInfo, d: usize, dir: i8) -> Option<EscapeDest> {
        let outer_c_len = d - 1;
        let path = &self.nodes[unit.range.start].path;
        let Container::List { ordered, .. } = path[outer_c_len] else {
            return None;
        };
        let my_kind = Self::list_kind_at(&self.nodes[unit.range.start], d)?;
        let outer_siblings = self.container_units_from(unit.range.start, outer_c_len);
        let list_key = path[outer_c_len].key();
        let outer_pos = outer_siblings.iter().position(|r| {
            self.nodes[r.start]
                .path
                .get(outer_c_len)
                .map(Container::key)
                == Some(list_key)
        })?;

        let adj_outer = if dir < 0 {
            outer_pos.checked_sub(1)
        } else if outer_pos + 1 < outer_siblings.len() {
            Some(outer_pos + 1)
        } else {
            None
        };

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
            let q_key = path[q_depth].key();
            let q_range = self.container_span(unit.range.start, q_depth, q_key);
            let at = if dir < 0 { q_range.start } else { q_range.end };
            (at, q_depth)
        };

        let prefix = self.nodes[unit.range.start].path[..check_prefix_len].to_vec();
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
            if let Some(Container::List { tight, .. }) =
                self.nodes[far_idx].path.get(check_prefix_len).cloned()
            {
                let item_key = self.nodes[far_idx]
                    .path
                    .get(dest_item_depth)
                    .map(Container::key);
                let mut far_head = far_idx;
                if dir < 0 {
                    if let Some(ik) = item_key {
                        while far_head > 0
                            && self.nodes[far_head - 1]
                                .path
                                .get(dest_item_depth)
                                .map(Container::key)
                                == Some(ik)
                        {
                            far_head -= 1;
                        }
                    }
                }
                if Self::list_kind_at(&self.nodes[far_head], dest_item_depth) == Some(my_kind) {
                    let tight_join = if tight {
                        if dir < 0 {
                            TightJoin::WithPrevTight
                        } else {
                            TightJoin::WithNextTight
                        }
                    } else {
                        TightJoin::None
                    };
                    let merge_at = if dir < 0 { far_idx + 1 } else { far_idx };
                    return Some(EscapeDest {
                        insert_at: merge_at,
                        target_path: self.nodes[far_head].path[..dest_item_depth].to_vec(),
                        task_override: None,
                        preserve_start_override: None,
                        tight_join,
                    });
                }
            }
        }

        let preserve_start_override = if ordered && !self.ordered_list_uses_all_ones(list_key, d) {
            self.format.list_start(&self.nodes[unit.range.start], d)
        } else {
            None
        };
        let mut target_path = prefix;
        target_path.push(Container::List {
            key: self.ids.key(),
            ordered,
            tight: true,
        });
        Some(EscapeDest {
            insert_at,
            target_path,
            task_override: None,
            preserve_start_override,
            tight_join: TightJoin::None,
        })
    }

    fn escape_move_target(&mut self, unit: &UnitInfo, dir: i8) -> Option<EscapeDest> {
        if unit.container_len == 0 {
            return None;
        }
        if let Some(d) = unit.item_depth {
            if d >= 2
                && matches!(
                    self.nodes[unit.range.start].path[d - 2],
                    Container::Item { .. }
                )
            {
                let parent_d = d - 2;
                let parent_key = self.nodes[unit.range.start].path[parent_d].key();
                let parent_range = self.container_span(unit.range.start, parent_d, parent_key);
                let target_path = self.nodes[unit.range.start].path[..d - 2].to_vec();
                let insert_at = if dir < 0 {
                    parent_range.start
                } else {
                    parent_range.end
                };
                let task_override = match target_path.last() {
                    Some(Container::List { ordered: true, .. }) => Some(false),
                    Some(Container::List { ordered: false, .. }) => {
                        Some(self.nodes[parent_range.start].syntax.task.is_some())
                    }
                    _ => None,
                };
                let preserve_start_override = (dir < 0 && parent_range.start == unit.range.start)
                    .then(|| {
                        let parent_list_key = target_path.last().map(Container::key)?;
                        let ordered = matches!(
                            target_path.last(),
                            Some(Container::List { ordered: true, .. })
                        );
                        if ordered
                            && self.is_first_item_of_list(
                                parent_range.start,
                                parent_list_key,
                                d - 2,
                            )
                            && !self.ordered_list_uses_all_ones(parent_list_key, d - 2)
                        {
                            self.format
                                .list_start(&self.nodes[parent_range.start], d - 2)
                        } else {
                            None
                        }
                    })
                    .flatten();
                return Some(EscapeDest {
                    insert_at,
                    target_path,
                    task_override,
                    preserve_start_override,
                    tight_join: TightJoin::None,
                });
            }
            return self.escape_list_in_outer(unit, d, dir);
        }

        // Non-item unit at boundary of Quote or Item.
        let inner_d = unit.container_len - 1;
        let path = &self.nodes[unit.range.start].path;
        let c_key = path[inner_d].key();
        let span = self.container_span(unit.range.start, inner_d, c_key);
        let insert_at = if dir < 0 { span.start } else { span.end };
        let target_path = path[..inner_d].to_vec();
        let task_override = match &path[inner_d] {
            Container::Item { .. } => match target_path.last() {
                Some(Container::List { ordered: true, .. }) => Some(false),
                Some(Container::List { ordered: false, .. }) => {
                    Some(self.nodes[span.start].syntax.task.is_some())
                }
                _ => None,
            },
            Container::Quote { .. } | Container::List { .. } => None,
        };
        Some(EscapeDest {
            insert_at,
            target_path,
            task_override,
            preserve_start_override: None,
            tight_join: TightJoin::None,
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

        self.move_unit_into(&unit, insert_at, target.path, None, None, TightJoin::None)
    }

    fn move_unit_into(
        &mut self,
        unit: &UnitInfo,
        insert_at: usize,
        target_path: Vec<Container>,
        task_override: Option<bool>,
        preserve_start_override: Option<u64>,
        tight_join: TightJoin,
    ) -> Option<Change> {
        let old_path = &self.nodes[unit.range.start].path[..unit.container_len];
        if target_path.as_slice() == old_path
            && insert_at >= unit.range.start
            && insert_at <= unit.range.end
        {
            return None;
        }

        let mut moved = self.nodes[unit.range.clone()].to_vec();
        let target_ordered_list = match target_path.last() {
            Some(Container::List {
                ordered: true, key, ..
            }) => Some((*key, target_path.len())),
            _ => None,
        };
        let target_all_ones =
            target_ordered_list.is_some_and(|(k, d)| self.ordered_list_uses_all_ones(k, d));

        // Reparent `moved` into `target_path`.
        if let Some(d) = unit.item_depth {
            let was_ordered = matches!(moved[0].path[d - 1], Container::List { ordered: true, .. });
            match target_path.last() {
                Some(Container::List { .. }) => {
                    let same_container = moved[0].path[..d] == target_path[..];
                    for n in &mut moved {
                        let mut p = target_path.clone();
                        p.extend_from_slice(&n.path[d..]);
                        if !same_container {
                            n.dirty = true;
                        }
                        n.path = p;
                    }
                    if let Some(want_task) = task_override {
                        if let Some(head) = moved.first_mut() {
                            head.syntax.task = want_task.then(|| {
                                head.syntax.task.clone().unwrap_or(TaskBox {
                                    checked: false,
                                    raw: "[ ] ".into(),
                                })
                            });
                            head.dirty = true;
                        }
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
                    } else if target_ordered_list.is_some() && !target_all_ones {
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
                        let mut p = target_path.clone();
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
            match target_path.last() {
                Some(Container::List { .. }) => {
                    n.path = target_path.clone();
                    n.path.push(Container::Item {
                        key: self.ids.key(),
                    });
                    n.syntax.task = task_override.unwrap_or(false).then(|| TaskBox {
                        checked: false,
                        raw: "[ ] ".into(),
                    });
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
            let Container::List {
                ordered: true,
                key: src_list_key,
                ..
            } = self.nodes[unit.range.start].path.get(sd - 1)?
            else {
                return None;
            };
            if self.ordered_list_uses_all_ones(*src_list_key, sd)
                || !self.is_first_item_of_list(unit.range.start, *src_list_key, sd)
            {
                return None;
            }
            let next = self.nodes.get(unit.range.end)?;
            if next.path.get(sd - 1).map(Container::key) != Some(*src_list_key) {
                return None;
            }
            let orig_start = self
                .format
                .list_start(&self.nodes[unit.range.start], sd)
                .unwrap_or(1);
            Some((sd, orig_start))
        });

        let (range, combined) = if insert_at >= unit.range.start && insert_at <= unit.range.end {
            if let Some((sd, orig_start)) = src_first_surviving.filter(|&(sd, _)| {
                moved
                    .first()
                    .and_then(|n| n.path.get(sd - 1).map(Container::key))
                    != self.nodes[unit.range.start]
                        .path
                        .get(sd - 1)
                        .map(Container::key)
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
                last.gap = if self.format.blank_gap(&between_gap) {
                    String::new()
                } else {
                    between_gap
                };
            }
            if let Some(k) = mid_tail {
                middle[k].gap = after_gap;
                for v in &mut middle[k + 1..] {
                    if self.format.blank_gap(&v.gap) {
                        v.gap.clear();
                    }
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
                middle[k].gap = if self.format.blank_gap(&between_gap) {
                    String::new()
                } else {
                    between_gap
                };
                for v in &mut middle[k + 1..] {
                    if self.format.blank_gap(&v.gap) {
                        v.gap.clear();
                    }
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

        let mut tx = self.build(range, combined, self.selection, EditKind::Structure);
        if self.table_selection.is_some() {
            tx.after_table = self.table_selection;
        }
        Some(self.apply_at(tx, Instant::now()))
    }

    /// Converts the caret's leaf (or all text leaves touched by a selection)
    /// into `kind`, keeping container `path` and `syntax` coherent.
    pub fn convert(&mut self, kind: BlockKind) -> Option<Change> {
        let sel = self.selection?;
        let (a, b) = self.ordered(sel);
        let (ia, ib) = (self.index_of(a.node)?, self.index_of(b.node)?);

        // Single non-text node selected: supports Code <-> text conversions.
        if ia == ib && !self.nodes[ia].is_text() {
            if matches!(kind, BlockKind::Code | BlockKind::Rule) {
                return None;
            }
            let lines = self.format.code_lines(&self.nodes[ia])?;
            let orig = &self.nodes[ia];
            let crlf = orig.syntax.crlf;
            let no_eol = orig.syntax.no_eol;
            let lines = if lines.is_empty() {
                vec![String::new()]
            } else {
                lines
            };
            let mut new_nodes: Vec<Node> = lines
                .into_iter()
                .enumerate()
                .map(|(k, line)| {
                    let id = if k == 0 { orig.id } else { self.ids.node() };
                    let mut path = orig.path.clone();
                    if k > 0 {
                        if let Some(Container::Item { key }) = path.last_mut() {
                            *key = self.ids.key();
                        }
                    }
                    Node {
                        id,
                        path,
                        kind: Kind::Text {
                            role: Role::Paragraph,
                            rich: Rich::plain(&line),
                        },
                        raw: String::new(),
                        gap: String::new(),
                        dirty: true,
                        syntax: Syntax {
                            crlf,
                            no_eol: false,
                            ..Syntax::default()
                        },
                    }
                })
                .collect();
            if let Some(last) = new_nodes.last_mut() {
                last.syntax.no_eol = no_eol;
                last.gap = orig.gap.clone();
            }
            if kind != BlockKind::Paragraph {
                let _ = self.apply_text_block_kind(ia, &mut new_nodes, kind);
            }
            let caret_id = new_nodes[0].id;
            let tx = self.build(
                ia..ia + 1,
                new_nodes,
                self.caret_at(caret_id, 0),
                EditKind::Structure,
            );
            return Some(self.apply_at(tx, Instant::now()));
        }

        if kind == BlockKind::Code {
            if ia == ib && self.format.code_lines(&self.nodes[ia]).is_some() {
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
            let target_path = strip_outer_list_path(&self.nodes[ia].path);
            let code_id = self.nodes[ia].id;
            let mut code_node = self.format.make_code(
                code_id,
                &lines,
                target_path,
                self.nodes[ia].syntax.crlf,
                self.nodes[ib].syntax.no_eol,
            )?;
            let mut gap = kept_gaps(&*self.format, &self.nodes[ia..ib]);
            gap.push_str(&self.nodes[ib].gap);
            code_node.gap = gap;
            let tx = self.build(
                ia..ib + 1,
                vec![code_node],
                self.caret_at(code_id, 0),
                EditKind::Structure,
            );
            return Some(self.apply_at(tx, Instant::now()));
        }

        if kind == BlockKind::Rule {
            let target_path = strip_outer_list_path(&self.nodes[ia].path);
            let rule_id = self.nodes[ia].id;
            let mut rule_node = self.format.make_rule(
                rule_id,
                target_path,
                self.nodes[ia].syntax.crlf,
                self.nodes[ib].syntax.no_eol,
            )?;
            let mut gap = kept_gaps(&*self.format, &self.nodes[ia..ib]);
            gap.push_str(&self.nodes[ib].gap);
            rule_node.gap = gap;
            let tx = self.build(
                ia..ib + 1,
                vec![rule_node],
                self.caret_at(rule_id, 0),
                EditKind::Structure,
            );
            return Some(self.apply_at(tx, Instant::now()));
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
                if let Some(d) = n
                    .path
                    .iter()
                    .rposition(|c| matches!(c, Container::Item { .. }))
                {
                    let is_ord = matches!(n.path[d - 1], Container::List { ordered: true, .. });
                    if is_ord != want_ordered {
                        let item_key = n.path[d].key();
                        while start_incl > 0
                            && self.nodes[start_incl - 1].path.get(d).map(Container::key)
                                == Some(item_key)
                        {
                            start_incl -= 1;
                        }
                        while end_excl < self.nodes.len()
                            && self.nodes[end_excl].path.get(d).map(Container::key)
                                == Some(item_key)
                        {
                            end_excl += 1;
                        }
                    }
                }
                i += 1;
            }
        }

        let mut nodes = self.nodes[start_incl..end_excl].to_vec();
        if !self.apply_text_block_kind(start_incl, &mut nodes, kind) {
            return None;
        }
        let tx = self.build(start_incl..end_excl, nodes, Some(sel), EditKind::Structure);
        Some(self.apply_at(tx, Instant::now()))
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
        let crlf = orig.syntax.crlf;
        let no_eol = orig.syntax.no_eol;
        let orig_gap = orig.gap.clone();
        let target_path = strip_outer_list_path(&orig.path);
        let rule_id = self.ids.node();
        let rule_node = self
            .format
            .make_rule(rule_id, target_path.clone(), crlf, false)?;
        let para_id = self.ids.node();
        let trailing = Node {
            id: para_id,
            path: target_path,
            kind: Kind::Text {
                role: Role::Paragraph,
                rich: Rich::default(),
            },
            raw: String::new(),
            gap: orig_gap,
            dirty: true,
            syntax: Syntax {
                crlf,
                no_eol,
                ..Syntax::default()
            },
        };
        let tx = self.build(
            i..i + 1,
            vec![rule_node, trailing],
            self.caret_at(para_id, 0),
            kind,
        );
        Some(self.apply_at(tx, now))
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
        let (_, rich) = text_node(orig)?;
        let text = rich.text();
        let text_empty = text.is_empty();
        let is_slash = text.starts_with('/') || text.starts_with('／');
        if !text_empty && !is_slash {
            return None;
        }

        let crlf = orig.syntax.crlf;
        let no_eol = orig.syntax.no_eol;
        let orig_gap = orig.gap.clone();
        let new_id = self.ids.node();

        if kind == BlockKind::Code {
            let target_path = strip_outer_list_path(&orig.path);
            let mut code_node =
                self.format
                    .make_code(new_id, &[String::new()], target_path, crlf, no_eol)?;
            code_node.gap = orig_gap;
            let tx = self.build(
                i..i + 1,
                vec![code_node],
                self.caret_at(new_id, 0),
                EditKind::Structure,
            );
            return Some(self.apply_at(tx, Instant::now()));
        }

        if kind == BlockKind::Rule {
            return self.replace_with_rule(i, EditKind::Structure, Instant::now());
        }

        let mut blank = orig.clone();
        blank.id = new_id;
        blank.kind = Kind::Text {
            role: orig.role().unwrap_or(Role::Paragraph),
            rich: Rich::default(),
        };
        blank.raw.clear();
        blank.dirty = true;
        let mut nodes = vec![blank];
        let changed = self.apply_text_block_kind(i, &mut nodes, kind);
        if !changed && text_empty {
            return None;
        }
        let tx = self.build(
            i..i + 1,
            nodes,
            self.caret_at(new_id, 0),
            EditKind::Structure,
        );
        Some(self.apply_at(tx, Instant::now()))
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
            let prev = if idx > 0 {
                Some(nodes[idx - 1].clone())
            } else {
                base_idx.checked_sub(1).map(|p| self.nodes[p].clone())
            };
            let before_path = nodes[idx].path.clone();
            let before_kind = nodes[idx].kind.clone();
            let before_task = nodes[idx].syntax.task.clone();

            match kind {
                BlockKind::Paragraph => {
                    let was_heading = matches!(nodes[idx].role(), Some(Role::Heading(_)));
                    if let Kind::Text { role, .. } = &mut nodes[idx].kind {
                        *role = Role::Paragraph;
                    }
                    if was_heading {
                        nodes[idx].syntax.closer.clear();
                        nodes[idx].syntax.setext = false;
                        if !nodes[idx].is_item() {
                            nodes[idx].syntax.opener.clear();
                            nodes[idx].syntax.indent.clear();
                        }
                    } else if matches!(nodes[idx].path.last(), Some(Container::Item { .. })) {
                        let empty = nodes[idx].rich().is_some_and(Rich::is_empty);
                        let first_item = nodes[idx]
                            .path
                            .iter()
                            .position(|c| matches!(c, Container::Item { .. }));
                        let deeper = nodes[idx]
                            .path
                            .iter()
                            .filter(|c| matches!(c, Container::Item { .. }))
                            .count()
                            > 1;
                        let d = nodes[idx].path.len() - 1;
                        if empty && deeper {
                            nodes[idx].path.truncate(first_item.unwrap_or(1) - 1);
                        } else {
                            nodes[idx].path.truncate(d.saturating_sub(1));
                        }
                        nodes[idx].syntax.task = None;
                        if nodes[idx].path.is_empty() {
                            nodes[idx].syntax = Syntax {
                                crlf: nodes[idx].syntax.crlf,
                                no_eol: nodes[idx].syntax.no_eol,
                                ..Syntax::default()
                            };
                        }
                    } else if matches!(nodes[idx].path.last(), Some(Container::Quote { .. })) {
                        nodes[idx].path.pop();
                        if nodes[idx].path.is_empty() {
                            nodes[idx].syntax = Syntax {
                                crlf: nodes[idx].syntax.crlf,
                                no_eol: nodes[idx].syntax.no_eol,
                                ..Syntax::default()
                            };
                        }
                    }
                }
                BlockKind::Heading(n) => {
                    let lvl = n.clamp(1, 6);
                    let had_item = nodes[idx].is_item();
                    if had_item {
                        nodes[idx].path = strip_outer_list_path(&nodes[idx].path);
                        let levels_len = nodes[idx].path.len();
                        nodes[idx].syntax = Syntax {
                            crlf: nodes[idx].syntax.crlf,
                            no_eol: nodes[idx].syntax.no_eol,
                            levels: nodes[idx]
                                .syntax
                                .levels
                                .iter()
                                .take(levels_len)
                                .cloned()
                                .collect(),
                            ..Syntax::default()
                        };
                    }
                    if let Kind::Text { role, .. } = &mut nodes[idx].kind {
                        *role = Role::Heading(lvl);
                    }
                    nodes[idx].syntax.closer.clear();
                    nodes[idx].syntax.setext = false;
                }
                BlockKind::Bullet | BlockKind::Ordered | BlockKind::Task => {
                    let want_ordered = kind == BlockKind::Ordered;
                    let want_task = kind == BlockKind::Task;
                    if let Kind::Text { role, .. } = &mut nodes[idx].kind {
                        *role = Role::Paragraph;
                    }
                    nodes[idx].syntax.closer.clear();
                    nodes[idx].syntax.setext = false;

                    // A task box is for the item itself, not for a quote in it.
                    let last = nodes[idx].path.len().wrapping_sub(1);
                    if let Some(d) = nodes[idx]
                        .path
                        .iter()
                        .rposition(|c| matches!(c, Container::Item { .. }))
                        .filter(|&d| !want_task || d == last)
                    {
                        let old_list_key = nodes[idx].path[d - 1].key();
                        let cur_ordered = matches!(
                            nodes[idx].path[d - 1],
                            Container::List { ordered: true, .. }
                        );
                        if cur_ordered != want_ordered {
                            let new_list = switched_list
                                .entry(old_list_key)
                                .or_insert_with(|| Container::List {
                                    key: self.ids.key(),
                                    ordered: want_ordered,
                                    tight: true,
                                })
                                .clone();
                            nodes[idx].path[d - 1] = new_list;
                            let item_key = nodes[idx].path[d].key();
                            if let Some(p) = nodes[idx]
                                .syntax
                                .levels
                                .iter_mut()
                                .find(|l| l.key == item_key)
                            {
                                p.key = 0;
                            }
                            nodes[idx].dirty = true;
                        } else if let Some(new_list) = switched_list.get(&old_list_key) {
                            // Child leaf whose parent item switched its enclosing list layer.
                            nodes[idx].path[d - 1] = new_list.clone();
                            nodes[idx].dirty = true;
                        }
                        if want_task {
                            let starts = prev
                                .as_ref()
                                .and_then(|p| p.path.get(d))
                                .is_none_or(|c| c.key() != nodes[idx].path[d].key());
                            if starts && nodes[idx].syntax.task.is_none() {
                                nodes[idx].syntax.task = Some(TaskBox {
                                    checked: false,
                                    raw: "[ ] ".into(),
                                });
                            }
                        } else {
                            nodes[idx].syntax.task = None;
                        }
                    } else {
                        let list_change = if want_ordered {
                            BlockChange::Ordered
                        } else if want_task {
                            BlockChange::Task
                        } else {
                            BlockChange::Bullet
                        };
                        self.reshape_after(
                            prev,
                            base_idx + idx,
                            &mut nodes[idx],
                            Some(list_change),
                        );
                    }
                }
                BlockKind::Quote => {
                    if let Kind::Text { role, .. } = &mut nodes[idx].kind {
                        *role = Role::Paragraph;
                    }
                    nodes[idx].syntax.closer.clear();
                    nodes[idx].syntax.setext = false;
                    if nodes[idx].is_item() {
                        nodes[idx].path = strip_outer_list_path(&nodes[idx].path);
                        nodes[idx].syntax.task = None;
                        nodes[idx].syntax.opener.clear();
                        nodes[idx].syntax.indent.clear();
                    }
                    if !matches!(nodes[idx].path.last(), Some(Container::Quote { .. })) {
                        let depth = nodes[idx].path.len();
                        let q = match last_new_quote {
                            Some((d, ref q)) if d == depth => q.clone(),
                            _ => {
                                let q = Container::Quote {
                                    key: self.ids.key(),
                                };
                                last_new_quote = Some((depth, q.clone()));
                                q
                            }
                        };
                        nodes[idx].path.push(q);
                    } else {
                        last_new_quote = None;
                    }
                }
                BlockKind::Code | BlockKind::Rule => {}
            }

            if nodes[idx].path != before_path
                || nodes[idx].kind != before_kind
                || nodes[idx].syntax.task != before_task
            {
                nodes[idx].dirty = true;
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

    /// Duplicates the unit at the caret immediately after itself, with fresh
    /// node ids and container keys. Returns `None` on an empty document.
    pub fn duplicate_unit(&mut self) -> Option<Change> {
        if self.nodes.len() == 1
            && self.nodes[0].path.is_empty()
            && self.nodes[0].role() == Some(Role::Paragraph)
            && self.nodes[0].rich().is_some_and(Rich::is_empty)
            && self.nodes[0].gap.is_empty()
        {
            return None;
        }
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
            if !self.format.blank_gap(&n.gap) {
                // A link definition stays where it is, once.
                n.gap.clear();
            }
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

        // A link definition after the unit comes after the copy.
        let last = &self.nodes[range.end - 1];
        let text_after = !self.format.blank_gap(&last.gap);
        if at_eof && last.syntax.no_eol || text_after {
            let mut orig_last = last.clone();
            if let Some(dup_last) = dup.last_mut() {
                if text_after {
                    dup_last.gap = std::mem::take(&mut orig_last.gap);
                }
                if at_eof && orig_last.syntax.no_eol {
                    Self::swap_eof_no_eol(&mut orig_last, dup_last);
                }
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

        // If deleting from the start of a sequentially numbered ordered list,
        // update the surviving new first item at each qualifying list depth
        // (outer item takeover and/or inner list new index 0) to the original start.
        if let Some(next_node) = self.nodes.get(range.end) {
            let deleted_start = &self.nodes[range.start];
            let max_d = deleted_start.path.len().min(next_node.path.len());
            let depths: Vec<(usize, u64)> = (1..max_d)
                .filter(|&d| {
                    matches!(
                        deleted_start.path[d - 1],
                        Container::List { ordered: true, .. }
                    ) && deleted_start.path[d - 1].key() == next_node.path[d - 1].key()
                        && matches!(deleted_start.path[d], Container::Item { .. })
                        && matches!(next_node.path[d], Container::Item { .. })
                        && self.is_first_item_of_list(
                            range.start,
                            deleted_start.path[d - 1].key(),
                            d,
                        )
                        && !self.ordered_list_uses_all_ones(deleted_start.path[d - 1].key(), d)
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
        let sel = self.selection?;
        if sel.is_collapsed() {
            return None;
        }
        let plain = self.selected_text()?;
        let hash = hash_plain(&plain);
        let (a, b) = self.ordered(sel);
        let (ia, ib) = (self.index_of(a.node)?, self.index_of(b.node)?);

        let mut nodes: Vec<Node> = Vec::new();
        let mut inline = false;

        if ia == ib {
            let n = &self.nodes[ia];
            if let Some((_, rich)) = text_node(n) {
                let from = floor_boundary(rich.text(), a.byte);
                let to = floor_boundary(rich.text(), b.byte);
                let piece = rich.slice(from..to);
                let full = from == 0 && to == rich.len();
                let mut cloned = if full {
                    n.clone()
                } else {
                    Node {
                        id: n.id,
                        path: Vec::new(),
                        kind: Kind::Text {
                            role: Role::Paragraph,
                            rich: piece.clone(),
                        },
                        raw: String::new(),
                        gap: String::new(),
                        dirty: true,
                        syntax: Syntax::default(),
                    }
                };
                cloned.kind = Kind::Text {
                    role: cloned.role().unwrap_or(Role::Paragraph),
                    rich: piece,
                };
                cloned.gap.clear();
                cloned.dirty = true;
                cloned.syntax.no_eol = false;
                inline =
                    !full || (cloned.path.is_empty() && cloned.role() == Some(Role::Paragraph));
                nodes.push(cloned);
                shorten_paths(&mut nodes, &n.path);
            } else {
                let mut cloned = n.clone();
                cloned.gap.clear();
                cloned.syntax.no_eol = false;
                // The selected code only (lead decision B).
                let _ = code_slice(&mut cloned, Some(a.byte), Some(b.byte));
                nodes.push(cloned);
            }
        } else {
            for (k, n) in self.nodes[ia..=ib].iter().enumerate() {
                let mut cloned = n.clone();
                cloned.syntax.no_eol = false;
                if k == 0 {
                    if let Some((_, rich)) = text_node(n) {
                        let from = floor_boundary(rich.text(), a.byte);
                        let tail = rich.slice(from..rich.len());
                        if from > 0 {
                            cloned.path.clear();
                            cloned.syntax = Syntax::default();
                            cloned.kind = Kind::Text {
                                role: Role::Paragraph,
                                rich: tail,
                            };
                        } else {
                            cloned.kind = Kind::Text {
                                role: cloned.role().unwrap_or(Role::Paragraph),
                                rich: tail,
                            };
                        }
                        cloned.dirty = true;
                    }
                    if !code_slice(&mut cloned, Some(a.byte), None) {
                        // None of the code is selected (review r3 #3).
                        continue;
                    }
                } else if k == ib - ia {
                    cloned.gap.clear();
                    if let Some((_, rich)) = text_node(n) {
                        let to = floor_boundary(rich.text(), b.byte);
                        let head = rich.slice(0..to);
                        if to < rich.len() {
                            cloned.kind = Kind::Text {
                                role: cloned.role().unwrap_or(Role::Paragraph),
                                rich: head,
                            };
                            cloned.dirty = true;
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
            shorten_paths(&mut nodes, &self.nodes[ia].path);
        }

        Some(Fragment {
            plain,
            hash,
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
        let outer_len = unit.item_depth.map(|d| d - 1).unwrap_or(unit.container_len);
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
        let hash = hash_plain(&plain);
        let inline = nodes.len() == 1
            && nodes[0].path.is_empty()
            && nodes[0].role() == Some(Role::Paragraph);
        Some(Fragment {
            plain,
            hash,
            nodes,
            inline,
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
            let pasted = self.clone_fragment_with_fresh_ids(&frag.nodes);
            return self.paste_block_nodes(sel, pasted, None);
        }

        // Smart URL paste: pasting a single http(s) URL onto selected text in a
        // text block wraps the selection as a link instead of replacing the text.
        if !sel.is_collapsed()
            && sel.anchor.node == sel.head.node
            && self
                .node(sel.anchor.node)
                .is_some_and(|n| n.rich().is_some())
            && is_pasteable_url(norm.as_ref())
        {
            return self.set_link(norm.trim());
        }

        // Frontmatter is only that at the top of a file.
        let blank = self.prefix.trim().is_empty() && self.nodes.iter().all(is_void);
        let parsed = if blank {
            self.format.parse(&norm, &mut self.ids)
        } else {
            self.format.parse_fragment(&norm, &mut self.ids)
        };
        let lead = parsed.prefix;
        let has_block = !lead.is_empty()
            || parsed.nodes.len() > 1
            || parsed
                .nodes
                .iter()
                .any(|n| !n.path.is_empty() || !matches!(n.role(), Some(Role::Paragraph)));
        if has_block && !parsed.nodes.is_empty() {
            if lead.trim().is_empty() {
                return self.paste_block_nodes(sel, parsed.nodes, None);
            }
            let defs = parsed.nodes;
            return self.paste_block_nodes(sel, defs, Some((lead, blank)));
        }

        self.paste_plain_lines(sel, &norm)
    }

    fn clone_fragment_with_fresh_ids(&mut self, src: &[Node]) -> Vec<Node> {
        let mut key_map: HashMap<u64, u64> = HashMap::new();
        src.iter()
            .map(|orig| {
                let mut n = orig.clone();
                n.id = self.ids.node();
                if !self.format.blank_gap(&n.gap) {
                    // A link definition is not copied: it works from where
                    // it is.
                    n.gap.clear();
                }
                for c in &mut n.path {
                    let new_k = *key_map.entry(c.key()).or_insert_with(|| self.ids.key());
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
                n
            })
            .collect()
    }

    fn paste_inline_rich(&mut self, sel: Selection, frag_rich: Rich) -> Option<Change> {
        let (a, b) = self.ordered(sel);
        let (ia, ib) = (self.index_of(a.node)?, self.index_of(b.node)?);
        let first = &self.nodes[ia];
        let (_, hr) = text_node(first)?;
        let from = floor_boundary(hr.text(), a.byte);
        let mut head = hr.slice(0..from);
        head.append(frag_rich);
        let caret_byte = head.len();
        let tail = if ia == ib {
            hr.slice(floor_boundary(hr.text(), b.byte)..hr.len())
        } else {
            let last = &self.nodes[ib];
            let (_, tr) = text_node(last)?;
            tr.slice(floor_boundary(tr.text(), b.byte)..tr.len())
        };
        head.append(tail);
        let mut node = with_rich(first, head);
        if ia != ib {
            node.gap = kept_gaps(&*self.format, &self.nodes[ia..ib]) + &self.nodes[ib].gap;
            node.syntax.no_eol = self.nodes[ib].syntax.no_eol;
        }
        let id = node.id;
        let tx = self.build(
            ia..ib + 1,
            vec![node],
            self.caret_at(id, caret_byte),
            EditKind::Structure,
        );
        Some(self.apply_at(tx, Instant::now()))
    }

    fn paste_plain_lines(&mut self, sel: Selection, text: &str) -> Option<Change> {
        if text.is_empty() && sel.is_collapsed() {
            return None;
        }
        let (a, b) = self.ordered(sel);
        let (ia, ib) = (self.index_of(a.node)?, self.index_of(b.node)?);
        let first = &self.nodes[ia];
        let last_src = &self.nodes[ib];
        let (_, hr) = text_node(first)?;
        let from = floor_boundary(hr.text(), a.byte);
        let to_rich = if ia == ib {
            let to = floor_boundary(hr.text(), b.byte);
            hr.slice(to..hr.len())
        } else {
            let (_, tr) = text_node(last_src)?;
            tr.slice(floor_boundary(tr.text(), b.byte)..tr.len())
        };
        let marks: Marks = self.pending.take().unwrap_or_else(|| hr.marks_at(from));

        let lines: Vec<&str> = text.split('\n').collect();
        let mut out: Vec<Node> = Vec::with_capacity(lines.len());

        let mut head = hr.slice(0..from);
        if !lines[0].is_empty() {
            head.insert(head.len(), lines[0], marks.clone());
        }

        if lines.len() == 1 {
            let caret_byte = head.len();
            head.append(to_rich);
            let mut merged = with_rich(first, head);
            if ia != ib {
                merged.gap = kept_gaps(&*self.format, &self.nodes[ia..ib]) + &last_src.gap;
                merged.syntax.no_eol = last_src.syntax.no_eol;
            }
            let id = merged.id;
            let tx = self.build(
                ia..ib + 1,
                vec![merged],
                self.caret_at(id, caret_byte),
                EditKind::Structure,
            );
            return Some(self.apply_at(tx, Instant::now()));
        }

        let mut first_out = with_rich(first, head);
        first_out.syntax.no_eol = false;
        first_out.gap.clear();
        out.push(first_out);

        for (k, &line) in lines.iter().enumerate().skip(1) {
            let is_last = k + 1 == lines.len();
            let mut rich = Rich::default();
            if !line.is_empty() {
                rich.insert(0, line, marks.clone());
            }
            if is_last {
                let caret_byte = rich.len();
                rich.append(to_rich.clone());
                let mut path = first.path.clone();
                if let Some(Container::Item { key }) = path.last_mut() {
                    *key = self.ids.key();
                }
                let node_id = self.ids.node();
                let mut node = Node {
                    id: node_id,
                    path,
                    kind: Kind::Text {
                        role: if first.is_item() {
                            first.role().unwrap_or(Role::Paragraph)
                        } else {
                            Role::Paragraph
                        },
                        rich,
                    },
                    raw: String::new(),
                    gap: kept_gaps(&*self.format, &self.nodes[ia..ib]) + &last_src.gap,
                    dirty: true,
                    syntax: Syntax {
                        no_eol: last_src.syntax.no_eol,
                        task: first.syntax.task.clone().map(|mut t| {
                            t.checked = false;
                            t
                        }),
                        ..first.syntax.clone()
                    },
                };
                if node.path.is_empty() {
                    node.syntax = Syntax {
                        crlf: last_src.syntax.crlf,
                        no_eol: last_src.syntax.no_eol,
                        ..Syntax::default()
                    };
                }
                out.push(node);
                let tx = self.build(
                    ia..ib + 1,
                    out,
                    self.caret_at(node_id, caret_byte),
                    EditKind::Structure,
                );
                return Some(self.apply_at(tx, Instant::now()));
            } else {
                let mut path = first.path.clone();
                if let Some(Container::Item { key }) = path.last_mut() {
                    *key = self.ids.key();
                }
                out.push(Node {
                    id: self.ids.node(),
                    path,
                    kind: Kind::Text {
                        role: if first.is_item() {
                            first.role().unwrap_or(Role::Paragraph)
                        } else {
                            Role::Paragraph
                        },
                        rich,
                    },
                    raw: String::new(),
                    gap: String::new(),
                    dirty: true,
                    syntax: Syntax {
                        no_eol: false,
                        task: first.syntax.task.clone().map(|mut t| {
                            t.checked = false;
                            t
                        }),
                        ..first.syntax.clone()
                    },
                });
            }
        }
        None
    }

    /// `lead`: text that came before the first pasted leaf and is no leaf
    /// (frontmatter, link definitions), and whether it may stay at the top
    /// of the file. Definitions work from anywhere, so elsewhere they go to
    /// the end of the document.
    fn paste_block_nodes(
        &mut self,
        sel: Selection,
        mut pasted: Vec<Node>,
        lead: Option<(String, bool)>,
    ) -> Option<Change> {
        if pasted.is_empty() {
            return None;
        }
        let (a, b) = self.ordered(sel);
        let (ia, ib) = (self.index_of(a.node)?, self.index_of(b.node)?);
        let last_src = &self.nodes[ib];
        let trail_gap = kept_gaps(&*self.format, &self.nodes[ia..ib]) + &last_src.gap;
        let trail_no_eol = last_src.syntax.no_eol;

        let caret_target = |p: &[Node]| -> Selection {
            let last = p.last().unwrap();
            let byte = last.rich().map_or(0, Rich::len);
            Selection::caret(Pos {
                node: last.id,
                byte,
            })
        };

        let head = match text_node(&self.nodes[ia]) {
            Some((_, hr)) => hr.slice(0..floor_boundary(hr.text(), a.byte)),
            None => Rich::default(),
        };
        let tail = match text_node(last_src) {
            Some((_, tr)) if ia < ib || text_node(&self.nodes[ia]).is_some() => {
                tr.slice(floor_boundary(tr.text(), b.byte)..tr.len())
            }
            _ => Rich::default(),
        };

        let caret = caret_target(&pasted);
        let common_depth = self.nodes[ia]
            .path
            .iter()
            .zip(&last_src.path)
            .take_while(|(x, y)| x.key() == y.key())
            .count();
        // Across two items of a list the text goes into the first one.
        let in_list = common_depth > 0
            && matches!(
                self.nodes[ia].path[common_depth - 1],
                Container::List { .. }
            );
        let enc_path = self.nodes[ia].path[..common_depth + in_list as usize].to_vec();

        // Splicing top-level list items into an enclosing item (without subsequent
        // child blocks of that item) inserts them directly into the enclosing list.
        let item_continues = self.nodes.get(ib + 1).is_some_and(|next| {
            enc_path.last().is_some_and(|c| {
                matches!(c, Container::Item { .. })
                    && next.path.get(enc_path.len() - 1).map(Container::key) == Some(c.key())
            })
        });
        let pasted_is_list_only = pasted
            .iter()
            .all(|n| matches!(n.path.first(), Some(Container::List { .. })));

        if !item_continues
            && pasted_is_list_only
            && matches!(enc_path.last(), Some(Container::Item { .. }))
            && enc_path.len() >= 2
        {
            let outer_list = enc_path[enc_path.len() - 2].clone();
            let prefix = &enc_path[..enc_path.len() - 2];
            for n in &mut pasted {
                let mut new_path = prefix.to_vec();
                new_path.push(outer_list.clone());
                new_path.extend_from_slice(&n.path[1..]);
                // The items take the marker of this list.
                let item = n.path[1].key();
                if let Some(l) = n.syntax.levels.iter_mut().find(|l| l.key == item) {
                    l.key = 0;
                }
                if n.path.len() == 2 {
                    n.syntax.opener.clear();
                }
                n.path = new_path;
                n.dirty = true;
            }
        } else if !enc_path.is_empty() {
            for n in &mut pasted {
                let mut new_path = enc_path.clone();
                new_path.extend(std::mem::take(&mut n.path));
                n.path = new_path;
                n.dirty = true;
            }
        }

        let mut tail_leftover = Rich::default();
        if !tail.is_empty() {
            let can_append = !item_continues
                && pasted
                    .last()
                    .is_some_and(|n| matches!(n.kind, Kind::Text { .. }));
            if can_append {
                if let Some(last) = pasted.last_mut() {
                    if let Kind::Text { rich, .. } = &mut last.kind {
                        rich.append(tail);
                        last.dirty = true;
                    }
                }
            } else {
                tail_leftover = tail;
            }
        }

        let mut out: Vec<Node> = Vec::new();
        if !head.is_empty() {
            let mut h_node = with_rich(&self.nodes[ia], head);
            h_node.syntax.no_eol = false;
            h_node.gap.clear();
            out.push(h_node);
        } else if item_continues && !enc_path.is_empty() {
            // Keep the item starter before child sub-leaves if nothing else starts this Item.
            let mut starter = with_rich(&self.nodes[ia], Rich::default());
            starter.syntax.no_eol = false;
            starter.gap.clear();
            out.push(starter);
        }
        out.extend(pasted);
        if !tail_leftover.is_empty() {
            let mut t_node = with_rich(last_src, tail_leftover);
            if ia == ib {
                t_node.id = self.ids.node();
            }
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

        let mut range = ia..ib + 1;
        let mut prefix = None;
        match lead {
            Some((text, true)) => prefix = Some(text),
            Some((text, false)) => {
                out.extend(self.nodes[range.end..].iter().cloned());
                range.end = self.nodes.len();
                let eol = if self.nodes[ia].syntax.crlf {
                    "\r\n"
                } else {
                    "\n"
                };
                // Empty paragraphs at the end write nothing.
                let last = out.iter().rposition(|n| !is_void(n));
                if let Some(last) = last.and_then(|k| out.get_mut(k)) {
                    if !last.gap.is_empty() && !last.gap.ends_with('\n') {
                        last.gap.push_str(eol);
                    }
                    if last.syntax.no_eol {
                        last.syntax.no_eol = false;
                        last.dirty = true;
                    }
                    // A blank line first, so it cannot join a paragraph.
                    last.gap.push_str(eol);
                    last.gap.push_str(&text.trim().replace('\n', eol));
                    last.gap.push_str(eol);
                }
            }
            None => {}
        }
        let mut tx = self.build(range, out, Some(caret), EditKind::Structure);
        tx.prefix = prefix;
        Some(self.apply_at(tx, Instant::now()))
    }
}

/// Leaves out the containers a copied range is not a whole part of. `from`:
/// the path of the first leaf in the document; its path in `nodes` is empty
/// when only the end of its text is copied.
fn shorten_paths(nodes: &mut [Node], from: &[Container]) {
    let shared = |n: &Node, with: &[Container]| {
        let same = |(x, y): &(&Container, &Container)| x.key() == y.key();
        n.path.iter().zip(with).take_while(same).count()
    };
    let cut = |n: &mut Node, by: usize| {
        if by > 0 {
            n.path.drain(..by);
            n.dirty = true;
        }
    };
    let Some(first) = nodes.first().map(|n| n.path.clone()) else {
        return;
    };
    if first.is_empty() {
        // The rest is not in the item (or quote) of a text cut in two.
        for n in nodes {
            let k = shared(n, from);
            let in_list = k > 0 && matches!(from[k - 1], Container::List { .. });
            cut(n, k - in_list as usize);
        }
        return;
    }
    // The items around the first leaf that it does not start: a sublist is
    // copied without them, and what follows it in them is on its own.
    let item = |c: &Container| matches!(c, Container::Item { .. });
    let list = |c: Option<&Container>| matches!(c, Some(Container::List { .. }));
    let left: Vec<u64> = (1..first.len())
        .filter(|&d| item(&first[d]) && list(first.get(d + 1)))
        .map(|d| first[d].key())
        .collect();
    let mut before: Vec<Container> = Vec::new();
    for n in nodes {
        while let Some(d) =
            (1..n.path.len()).find(|&d| left.contains(&n.path[d].key()) && list(n.path.get(d + 1)))
        {
            n.path.drain(d - 1..=d);
            n.dirty = true;
        }
        // The lists this puts next to each other are one.
        let k = shared(n, &before);
        if let (
            Some(Container::List { ordered: x, .. }),
            Some(Container::List { ordered: y, .. }),
        ) = (before.get(k), n.path.get(k))
        {
            if !left.is_empty() && x == y {
                n.path[k] = before[k].clone();
                n.dirty = true;
            }
        }
        before = n.path.clone();
    }
}

fn strip_outer_list_path(path: &[Container]) -> Vec<Container> {
    let first_list = path
        .iter()
        .position(|c| matches!(c, Container::List { .. }))
        .unwrap_or(path.len());
    path[..first_list].to_vec()
}

fn normalize_eol(s: &str) -> Cow<'_, str> {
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

/// True when `s` (trimmed) is a single-line `http://` or `https://` URL
/// without whitespace, suitable for smart URL paste onto selected text.
pub fn is_pasteable_url(s: &str) -> bool {
    let t = s.trim();
    if t.is_empty() || t.chars().any(char::is_whitespace) {
        return false;
    }
    let Some(rest) = t
        .strip_prefix("https://")
        .or_else(|| t.strip_prefix("http://"))
    else {
        return false;
    };
    !rest.is_empty() && !rest.starts_with('/')
}
