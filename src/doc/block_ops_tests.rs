//! M3 block-ops & clipboard tests (spec §5.2, §6.3, §6.7; decisions #90–94).

use super::tests::{doc, shape, text_ids};
use super::*;

fn assert_reparse_shape(d: &Document) {
    let md = d.markdown();
    let again = doc(&md);
    assert_eq!(shape(d), shape(&again), "reparse shape mismatch:\n{md}");
}

#[test]
fn rich_block_ops_doc_move_unit_top_level_and_boundaries() {
    let mut d = doc("first\n\n- a\n  - a1\n- b\n\n> q1\n> q2\n\nlast\n");
    let ids = text_ids(&d);
    let p_first = ids[0];
    let p_last = ids[5];

    // At top boundary, moving up returns None.
    d.set_selection(Some(Selection::caret(Pos {
        node: p_first,
        byte: 2,
    })));
    assert!(d.move_unit(-1).is_none());

    // Moving down crosses the entire contiguous list (- a, - a1, - b).
    assert!(d.move_unit(1).is_some());
    assert_eq!(
        d.markdown(),
        "- a\n  - a1\n- b\n\nfirst\n\n> q1\n> q2\n\nlast\n"
    );
    // Caret stays on moved node at same byte offset.
    assert_eq!(
        d.selection(),
        Some(Selection::caret(Pos {
            node: p_first,
            byte: 2,
        }))
    );

    // Moving down again crosses the entire contiguous quote (> q1, > q2).
    assert!(d.move_unit(1).is_some());
    assert_eq!(
        d.markdown(),
        "- a\n  - a1\n- b\n\n> q1\n> q2\n\nfirst\n\nlast\n"
    );

    // 1 undo restores one move at a time; redo reapplies.
    assert!(d.undo().is_some());
    assert_eq!(
        d.markdown(),
        "- a\n  - a1\n- b\n\nfirst\n\n> q1\n> q2\n\nlast\n"
    );
    assert!(d.redo().is_some());
    assert_eq!(
        d.markdown(),
        "- a\n  - a1\n- b\n\n> q1\n> q2\n\nfirst\n\nlast\n"
    );

    // At bottom boundary, moving down returns None.
    d.set_selection(Some(Selection::caret(Pos {
        node: p_last,
        byte: 0,
    })));
    assert!(d.move_unit(1).is_none());
}

#[test]
fn rich_block_ops_doc_move_unit_item_with_subitems_no_container_escape() {
    let mut d = doc("before\n\n- a\n  - a1\n  - a2\n- b\n\nafter\n");
    let ids = text_ids(&d);
    let a = ids[1];
    let a1 = ids[2];

    // Inside `- a`: cannot move up out of list.
    d.set_selection(Some(Selection::caret(Pos { node: a, byte: 0 })));
    assert!(d.move_unit(-1).is_none());

    // Moving down swaps `- a` together with its children (`- a1`, `- a2`) past `- b`.
    assert!(d.move_unit(1).is_some());
    assert_eq!(
        d.markdown(),
        "before\n\n- b\n- a\n  - a1\n  - a2\n\nafter\n"
    );
    assert_eq!(
        d.selection(),
        Some(Selection::caret(Pos { node: a, byte: 0 }))
    );

    // Now at bottom of list: cannot move down out of list.
    assert!(d.move_unit(1).is_none());

    // Inside sub-item `- a1`: cannot escape sublist, swaps with `- a2` inside sublist.
    d.set_selection(Some(Selection::caret(Pos { node: a1, byte: 0 })));
    assert!(d.move_unit(-1).is_none());
    assert!(d.move_unit(1).is_some());
    assert_eq!(
        d.markdown(),
        "before\n\n- b\n- a\n  - a2\n  - a1\n\nafter\n"
    );
    assert!(d.move_unit(1).is_none());
}

#[test]
fn rich_block_ops_doc_move_unit_ordered_list_numbers_and_locality() {
    // Sequential ordered list: only the moved item updates its own number;
    // untouched siblings keep their exact bytes.
    let mut d = doc("1. *one*\n2. _two_\n3. **three**\n");
    let ids = text_ids(&d);
    let two = ids[1];
    d.set_selection(Some(Selection::caret(Pos { node: two, byte: 1 })));
    assert!(d.move_unit(-1).is_some());
    assert_eq!(d.markdown(), "1. _two_\n1. *one*\n3. **three**\n");
    // Check untouched siblings kept exact raw markup (_two_, *one*, **three**) and dirtiness.
    assert!(
        !d.nodes()[1].dirty(),
        "untouched sibling 1. *one* stays clean"
    );
    assert!(
        !d.nodes()[2].dirty(),
        "untouched sibling 3. **three** stays clean"
    );
    assert_reparse_shape(&d);

    // All-1. convention keeps `1.` even when moved.
    let mut ones = doc("1. alpha\n1. beta\n1. gamma\n");
    let beta = text_ids(&ones)[1];
    ones.set_selection(Some(Selection::caret(Pos {
        node: beta,
        byte: 0,
    })));
    assert!(ones.move_unit(1).is_some());
    assert_eq!(ones.markdown(), "1. alpha\n1. gamma\n1. beta\n");
}

#[test]
fn rich_block_ops_doc_move_unit_within_quote_container() {
    let mut d = doc("out\n\n> q1\n>\n> q2\n");
    let ids = text_ids(&d);
    let q1 = ids[1];
    let q2 = ids[2];

    d.set_selection(Some(Selection::caret(Pos { node: q1, byte: 0 })));
    assert!(d.move_unit(-1).is_none());
    assert!(d.move_unit(1).is_some());
    assert_eq!(d.markdown(), "out\n\n> q2\n>\n> q1\n");

    d.set_selection(Some(Selection::caret(Pos { node: q2, byte: 0 })));
    assert!(d.move_unit(-1).is_none());
}

#[test]
fn rich_block_ops_doc_duplicate_and_delete_unit() {
    let mut d = doc("# Title\n\n- a\n  - sub\n- b\n\ntail\n");
    let ids = text_ids(&d);
    let title = ids[0];
    let a = ids[1];
    let tail = ids[4];

    // Duplicate heading creates a copy right after with fresh NodeId, caret on copy.
    d.set_selection(Some(Selection::caret(Pos {
        node: title,
        byte: 2,
    })));
    let ch = d.duplicate_unit().expect("duplicate heading");
    assert_eq!(
        d.markdown(),
        "# Title\n\n# Title\n\n- a\n  - sub\n- b\n\ntail\n"
    );
    assert_ne!(ch.inserted[0], title);
    assert_eq!(
        d.selection().map(|s| (s.head.node, s.head.byte)),
        Some((ch.inserted[0], 2))
    );
    assert!(d.undo().is_some());
    assert_eq!(d.markdown(), "# Title\n\n- a\n  - sub\n- b\n\ntail\n");

    // Duplicate item `- a` copies it together with sub-item `- sub`.
    d.set_selection(Some(Selection::caret(Pos { node: a, byte: 0 })));
    let ch2 = d.duplicate_unit().expect("duplicate item with subitem");
    assert_eq!(
        d.markdown(),
        "# Title\n\n- a\n  - sub\n- a\n  - sub\n- b\n\ntail\n"
    );
    // Different Item keys!
    assert_ne!(d.nodes()[1].path()[1], d.nodes()[3].path()[1]);
    assert_ne!(ch2.inserted[0], a);
    assert!(d.undo().is_some());

    // Delete item `- a` removes both `- a` and `- sub` in 1 transaction.
    d.set_selection(Some(Selection::caret(Pos { node: a, byte: 0 })));
    assert!(d.delete_unit().is_some());
    assert_eq!(d.markdown(), "# Title\n\n- b\n\ntail\n");
    assert!(d.undo().is_some());
    assert_eq!(d.markdown(), "# Title\n\n- a\n  - sub\n- b\n\ntail\n");

    // Deleting only remaining node leaves an empty paragraph with valid caret.
    let mut one = doc("only\n");
    let only_id = text_ids(&one)[0];
    one.set_selection(Some(Selection::caret(Pos {
        node: only_id,
        byte: 1,
    })));
    assert!(one.delete_unit().is_some());
    assert_eq!(one.nodes().len(), 1);
    assert_eq!(one.markdown(), "");
    assert!(one.selection().is_some());
    assert!(one.undo().is_some());
    assert_eq!(one.markdown(), "only\n");

    // Caret sanity check on tail delete.
    d.set_selection(Some(Selection::caret(Pos {
        node: tail,
        byte: 0,
    })));
    assert!(d.delete_unit().is_some());
    assert_eq!(d.markdown(), "# Title\n\n- a\n  - sub\n- b\n");
    assert!(d.selection().is_some());
}

#[test]
fn rich_block_ops_doc_move_unit_to_cross_containers() {
    // Drag paragraph into list, drag item out to top-level, drag paragraph into/out of quote,
    // drag item into another item as sub-item, and drag sequential ordered item.
    let mut d = doc("para\n\n- a\n  - a1\n- b\n\n> q\n");
    let ids = text_ids(&d);
    let para = ids[0];
    let a = ids[1];
    let a1 = ids[2];
    let b = ids[3];
    let q = ids[4];

    let list_only = vec![d.nodes()[1].path()[0].clone()]; // [List]
    let quote_only = d.nodes()[4].path().to_vec(); // [Quote]
    let item_b_path = d.nodes()[3].path().to_vec(); // [List, Item(b)]

    // Dropping onto self returns None.
    assert!(d
        .move_unit_to(
            para,
            DropTarget {
                node: para,
                before: true,
                path: Vec::new(),
            }
        )
        .is_none());

    // 1. Drag top-level `para` into list before `- b`.
    d.set_selection(Some(Selection::caret(Pos {
        node: para,
        byte: 2,
    })));
    assert!(d
        .move_unit_to(
            para,
            DropTarget {
                node: b,
                before: true,
                path: list_only.clone(),
            }
        )
        .is_some());
    assert_eq!(d.markdown(), "- a\n  - a1\n- para\n- b\n\n> q\n");
    assert_eq!(
        d.selection(),
        Some(Selection::caret(Pos {
            node: para,
            byte: 2,
        }))
    );

    // 2. Drag `- a` (with child `  - a1`) out of list to after `> q` at top-level.
    // (`a` becomes paragraph `a`; `a1` promotes to top-level `- a1`).
    assert!(d
        .move_unit_to(
            a,
            DropTarget {
                node: q,
                before: false,
                path: Vec::new(),
            }
        )
        .is_some());
    assert_eq!(d.markdown(), "- para\n- b\n\n> q\n\na\n\n- a1\n");
    assert_reparse_shape(&d);

    // Undo restores in reverse.
    assert!(d.undo().is_some());
    assert_eq!(d.markdown(), "- a\n  - a1\n- para\n- b\n\n> q\n");

    // 3. Drag top-level `para` (`undo` returned it above) -> let's test quote & nested sub-item cleanly.
    let mut d2 = doc("free\n\n- x\n- y\n\n> inside\n");
    let ids2 = text_ids(&d2);
    let free = ids2[0];
    let x = ids2[1];
    let y = ids2[2];
    let inside = ids2[3];
    let q_path = d2.nodes()[3].path().to_vec();
    let y_item_path = d2.nodes()[2].path().to_vec();

    // Drag `free` into Quote after `inside`.
    assert!(d2
        .move_unit_to(
            free,
            DropTarget {
                node: inside,
                before: false,
                path: q_path,
            }
        )
        .is_some());
    assert_eq!(d2.markdown(), "- x\n- y\n\n> inside\n>\n> free\n");

    // Drag `inside` out of Quote to before `- x` at top-level.
    assert!(d2
        .move_unit_to(
            inside,
            DropTarget {
                node: x,
                before: true,
                path: Vec::new(),
            }
        )
        .is_some());
    assert_eq!(d2.markdown(), "inside\n\n- x\n- y\n\n> free\n");

    // Drag `- x` into item `- y` as nested sub-item.
    assert!(d2
        .move_unit_to(
            x,
            DropTarget {
                node: y,
                before: false,
                path: y_item_path,
            }
        )
        .is_some());
    assert_eq!(d2.markdown(), "inside\n\n- y\n  - x\n\n> free\n");
    assert_reparse_shape(&d2);

    // Silence unused warning if quote_only / a1 / item_b_path aren't reused below.
    let _ = (a1, quote_only, item_b_path);
}

#[test]
fn rich_block_ops_doc_move_unit_to_ordered_and_after_nested_item() {
    let mut d = doc("1. *first*\n2. _second_\n3. third\n");
    let ids = text_ids(&d);
    let third = ids[2];
    let first = ids[0];
    let list_path = vec![d.nodes()[0].path()[0].clone()];

    assert!(d
        .move_unit_to(
            third,
            DropTarget {
                node: first,
                before: true,
                path: list_path,
            }
        )
        .is_some());
    assert_eq!(d.markdown(), "1. third\n1. *first*\n2. _second_\n");
    assert!(!d.nodes()[1].dirty());
    assert!(!d.nodes()[2].dirty());
    assert_reparse_shape(&d);
}
