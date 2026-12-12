//! Keeping block identity across reparses (MDV-033).
//!
//! A reparse produces a fresh block list. To keep per-block state (measured
//! heights, folds, mind-map collapse, widget state) for blocks that did not
//! change, each new block is matched to the old block it continues: a common
//! prefix and suffix, then a longest common subsequence over the window
//! between them. Linear when the two lists are equal or differ in one place.

use crate::ast::{Block, BlockId};
use std::collections::HashSet;

/// Windows larger than this (old × new items) are not searched; their items
/// stay unmatched.
pub const MAX_CELLS: usize = 4_000_000;

/// For each item of `new`, the index in `old` of the item it continues, by
/// equal keys. Matches are strictly increasing in both lists.
pub fn match_seq<K: Eq>(old: &[K], new: &[K], max_cells: usize) -> Vec<Option<usize>> {
    let mut out = vec![None; new.len()];
    let head = old
        .iter()
        .zip(new.iter())
        .take_while(|(a, b)| a == b)
        .count();
    for (i, slot) in out.iter_mut().enumerate().take(head) {
        *slot = Some(i);
    }
    let max_tail = old.len().min(new.len()) - head;
    let tail = old
        .iter()
        .rev()
        .zip(new.iter().rev())
        .take(max_tail)
        .take_while(|(a, b)| a == b)
        .count();
    let (on, nn) = (old.len(), new.len());
    for k in 0..tail {
        out[nn - 1 - k] = Some(on - 1 - k);
    }
    let old_mid = &old[head..on - tail];
    let new_mid = &new[head..nn - tail];
    let (n, m) = (old_mid.len(), new_mid.len());
    if n == 0 || m == 0 || n.saturating_mul(m) > max_cells {
        return out;
    }
    // Suffix-form LCS table: t[i][j] = LCS of old_mid[i..], new_mid[j..].
    let w = m + 1;
    let mut t = vec![0u32; (n + 1) * w];
    for i in (0..n).rev() {
        for j in (0..m).rev() {
            t[i * w + j] = if old_mid[i] == new_mid[j] {
                t[(i + 1) * w + j + 1] + 1
            } else {
                t[(i + 1) * w + j].max(t[i * w + j + 1])
            };
        }
    }
    let (mut i, mut j) = (0, 0);
    while i < n && j < m {
        if old_mid[i] == new_mid[j] {
            out[head + j] = Some(head + i);
            i += 1;
            j += 1;
        } else if t[(i + 1) * w + j] >= t[i * w + j + 1] {
            i += 1;
        } else {
            j += 1;
        }
    }
    out
}

/// Like [`match_seq`], then pairs leftover runs: where an unmatched run of
/// new items sits between the same two matched anchors as an unmatched run of
/// old items of equal length, the items pair up in order. That is an edit in
/// place (a paragraph or heading whose text changed), which keeps its
/// identity; its content differs, so content-keyed caches still miss.
pub fn match_with_edits<K: Eq>(old: &[K], new: &[K], max_cells: usize) -> Vec<Option<usize>> {
    let mut out = match_seq(old, new, max_cells);
    let mut j = 0;
    while j < out.len() {
        if out[j].is_some() {
            j += 1;
            continue;
        }
        let run_start = j;
        while j < out.len() && out[j].is_none() {
            j += 1;
        }
        let old_lo = if run_start == 0 {
            0
        } else {
            out[run_start - 1].map_or(0, |o| o + 1)
        };
        let old_hi = if j == out.len() {
            old.len()
        } else {
            out[j].unwrap_or(old.len())
        };
        if old_hi.saturating_sub(old_lo) == j - run_start {
            for (k, slot) in out[run_start..j].iter_mut().enumerate() {
                *slot = Some(old_lo + k);
            }
        }
    }
    out
}

/// Content key of a block: its hash without position. Equal blocks have equal
/// keys wherever they sit.
pub fn content_key(b: &Block) -> u64 {
    crate::parser::content_key(b)
}

/// Re-key `new` so blocks that continue a block of the previous parse keep
/// its id. `old` holds the previous parse's `(id, content key)` pairs; `keys`
/// are the content keys of `new`, in order. Unmatched blocks keep their
/// parsed ids unless one collides with a carried id, in which case it is
/// salted until unique. Returns the indices of `new` whose id was carried
/// over but whose content changed (callers drop content-keyed state for
/// them).
pub fn carry_ids(old: &[(BlockId, u64)], new: &mut [(BlockId, Block)], keys: &[u64]) -> Vec<usize> {
    debug_assert_eq!(new.len(), keys.len());
    let old_keys: Vec<u64> = old.iter().map(|(_, k)| *k).collect();
    let matched = match_with_edits(&old_keys, keys, MAX_CELLS);
    let mut used: HashSet<BlockId> = HashSet::with_capacity(new.len());
    let mut changed = Vec::new();
    for (j, m) in matched.iter().enumerate() {
        if let Some(i) = *m {
            new[j].0 = old[i].0;
            used.insert(old[i].0);
            if old[i].1 != keys[j] {
                changed.push(j);
            }
        }
    }
    for (j, m) in matched.iter().enumerate() {
        if m.is_some() {
            continue;
        }
        let mut id = new[j].0;
        let mut salt = 0u64;
        while used.contains(&id) {
            salt += 1;
            id = BlockId(id.0 ^ salt.wrapping_mul(0x9E37_79B9_7F4A_7C15));
        }
        used.insert(id);
        new[j].0 = id;
    }
    changed
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ast::Inline;

    fn para(s: &str) -> Block {
        Block::Paragraph(vec![Inline::Text(s.into())])
    }

    fn parse_keyed(src: &str) -> (Vec<(BlockId, Block)>, Vec<u64>) {
        let (blocks, _) = crate::parser::parse(src);
        let keys = blocks.iter().map(|(_, b)| content_key(b)).collect();
        (blocks, keys)
    }

    fn pairs(blocks: &[(BlockId, Block)], keys: &[u64]) -> Vec<(BlockId, u64)> {
        blocks
            .iter()
            .map(|(id, _)| *id)
            .zip(keys.iter().copied())
            .collect()
    }

    #[test]
    fn equal_lists_match_linearly() {
        let a = [1, 2, 3];
        assert_eq!(
            match_seq(&a, &a, MAX_CELLS),
            vec![Some(0), Some(1), Some(2)]
        );
    }

    #[test]
    fn insert_and_delete_keep_the_rest() {
        assert_eq!(
            match_seq(&[1, 2, 3], &[1, 9, 2, 3], MAX_CELLS),
            vec![Some(0), None, Some(1), Some(2)]
        );
        assert_eq!(
            match_seq(&[1, 2, 3, 4], &[1, 3, 4], MAX_CELLS),
            vec![Some(0), Some(2), Some(3)]
        );
    }

    #[test]
    fn edit_in_place_pairs_the_run() {
        assert_eq!(
            match_with_edits(&[1, 2, 3], &[1, 7, 3], MAX_CELLS),
            vec![Some(0), Some(1), Some(2)]
        );
        // Unequal runs stay unmatched: a split is not an edit in place.
        assert_eq!(
            match_with_edits(&[1, 2, 3], &[1, 7, 8, 3], MAX_CELLS),
            vec![Some(0), None, None, Some(2)]
        );
    }

    #[test]
    fn window_over_cap_is_not_searched() {
        assert_eq!(match_seq(&[1, 2, 3], &[3, 2, 1], 1), vec![None, None, None]);
    }

    #[test]
    fn inserting_at_top_keeps_every_later_id() {
        let body: String = (0..1000).map(|i| format!("Paragraph {i}.\n\n")).collect();
        let (old, old_keys) = parse_keyed(&body);
        let (mut new, keys) = parse_keyed(&format!("A new first paragraph.\n\n{body}"));
        assert_eq!(new.len(), 1001);
        let changed = carry_ids(&pairs(&old, &old_keys), &mut new, &keys);
        assert!(changed.is_empty());
        for k in 0..1000 {
            assert_eq!(new[k + 1].0, old[k].0, "block {k}");
        }
        assert!(old.iter().all(|(id, _)| *id != new[0].0));
    }

    #[test]
    fn edited_block_keeps_id_and_is_reported() {
        let (old, old_keys) = parse_keyed("# Title\n\nOne.\n\nTwo.\n");
        let (mut new, keys) = parse_keyed("# Title\n\nOne, edited.\n\nTwo.\n");
        let changed = carry_ids(&pairs(&old, &old_keys), &mut new, &keys);
        assert_eq!(changed, vec![1]);
        let ids: Vec<_> = new.iter().map(|(id, _)| *id).collect();
        let old_ids: Vec<_> = old.iter().map(|(id, _)| *id).collect();
        assert_eq!(ids, old_ids);
    }

    #[test]
    fn duplicate_blocks_stay_distinct() {
        let (old, old_keys) = parse_keyed("Intro.\n\n***\n\n***\n");
        assert_eq!(old.len(), 3);
        assert_ne!(old[1].0, old[2].0);
        let (mut new, keys) = parse_keyed("Intro.\n\n***\n\nBetween.\n\n***\n");
        carry_ids(&pairs(&old, &old_keys), &mut new, &keys);
        assert_eq!(new[1].0, old[1].0);
        assert_eq!(new[3].0, old[2].0);
        let ids: HashSet<_> = new.iter().map(|(id, _)| *id).collect();
        assert_eq!(ids.len(), 4);
    }

    #[test]
    fn fresh_id_colliding_with_a_carried_one_is_salted() {
        let old = vec![(BlockId(7), content_key(&para("a")))];
        let mut new = vec![(BlockId(1), para("z")), (BlockId(7), para("a"))];
        let keys: Vec<u64> = new.iter().map(|(_, b)| content_key(b)).collect();
        carry_ids(&old, &mut new, &keys);
        assert_eq!(new[1].0, BlockId(7));
        assert_ne!(new[0].0, BlockId(7));
    }
}
