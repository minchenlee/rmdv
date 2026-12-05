//! Keeping node ids across a reload (spec 4.2).

use super::model::{Node, NodeId};

/// Windows larger than this (old × new nodes) are not searched; their
/// nodes get fresh ids.
const MAX_CELLS: usize = 4_000_000;

/// `old` is (id, text the node writes); `new` nodes are clean.
fn same(a: &(NodeId, String), b: &Node) -> bool {
    a.1 == b.raw
}

/// Gives each node of `new` the id of the old node it matches by text: a common prefix and suffix, then a longest common subsequence of
/// the window between. Unmatched nodes keep the fresh ids they were
/// parsed with. Linear when the documents are equal.
pub(crate) fn match_ids(old: &[(NodeId, String)], new: &mut [Node]) {
    let head = old
        .iter()
        .zip(new.iter())
        .take_while(|(a, b)| same(a, b))
        .count();
    for i in 0..head {
        new[i].id = old[i].0;
    }
    let max_tail = old.len().min(new.len()) - head;
    let tail = old
        .iter()
        .rev()
        .zip(new.iter().rev())
        .take(max_tail)
        .take_while(|(a, b)| same(a, b))
        .count();
    let (on, nn) = (old.len(), new.len());
    for k in 0..tail {
        new[nn - 1 - k].id = old[on - 1 - k].0;
    }
    let old_mid = &old[head..on - tail];
    let (n, m) = (old_mid.len(), nn - tail - head);
    if n == 0 || m == 0 || n.saturating_mul(m) > MAX_CELLS {
        return;
    }
    // LCS table over the window, suffix form: t[i][j] = LCS of old[i..], new[j..].
    let w = m + 1;
    let mut t = vec![0u32; (n + 1) * w];
    for i in (0..n).rev() {
        for j in (0..m).rev() {
            t[i * w + j] = if same(&old_mid[i], &new[head + j]) {
                t[(i + 1) * w + j + 1] + 1
            } else {
                t[(i + 1) * w + j].max(t[i * w + j + 1])
            };
        }
    }
    let (mut i, mut j) = (0, 0);
    while i < n && j < m {
        if same(&old_mid[i], &new[head + j]) {
            new[head + j].id = old_mid[i].0;
            i += 1;
            j += 1;
        } else if t[(i + 1) * w + j] >= t[i * w + j + 1] {
            i += 1;
        } else {
            j += 1;
        }
    }
}
