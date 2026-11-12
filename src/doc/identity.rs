//! Keeping node ids across a reload (spec 4.2).

use super::model::{Ids, Node};

/// Gives each node of `new` the id of the old node it matches by `raw`
/// text (longest common subsequence, bounded to the changed window).
/// Unmatched nodes keep the fresh ids they were parsed with.
pub(crate) fn match_ids(old: &[Node], new: &mut [Node], ids: &mut Ids) {
    todo!()
}
