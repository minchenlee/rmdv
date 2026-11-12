//! Child-tree bookkeeping for embedded rows.
//!
//! The surface's children are the embedded rows of the current band, in
//! document order. When the band slides, keys leave at one end and enter at
//! the other. Iced's positional diff would pair a child tree with a widget
//! of another row (and, for different widget types, panic on a downcast);
//! so before the diff the trees are reordered to follow their keys, as
//! `keyed_body::KeyedBody` does for the reader. A tree whose key left the
//! band is dropped; a new key gets an empty tree, which the tag-checked
//! diff rebuilds.

use super::rows::RowKey;
use iced::advanced::widget::Tree;
use std::collections::HashMap;

pub(crate) fn reorder_by_keys(trees: &mut Vec<Tree>, old: &[RowKey], new: &[RowKey]) {
    if trees.len() != old.len() {
        // The children were replaced wholesale; the positional diff with
        // its tag check is all that is safe.
        trees.clear();
        return;
    }
    let mut by_key: HashMap<RowKey, Tree> = old.iter().copied().zip(trees.drain(..)).collect();
    *trees = new
        .iter()
        .map(|k| by_key.remove(k).unwrap_or_else(Tree::empty))
        .collect();
}
