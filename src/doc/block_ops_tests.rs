//! M3 block-ops & clipboard tests (spec §5.2, §6.3, §6.7; decisions #90–94).

use super::tests::{applied, caret, doc, doc_at, select, shape, text_ids, text_of, Rng};
use super::*;

/// A drop before `node`, into the containers `path`.
fn before(node: NodeId, path: Vec<Container>) -> DropTarget {
    DropTarget {
        node,
        before: true,
        path,
    }
}

/// A drop after `node`, into the containers `path`.
fn after(node: NodeId, path: Vec<Container>) -> DropTarget {
    DropTarget {
        before: false,
        ..before(node, path)
    }
}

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
    caret(&mut d, p_first, 2);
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
    caret(&mut d, p_last, 0);
    assert!(d.move_unit(1).is_none());
}

#[test]
fn rich_block_ops_doc_move_unit_item_with_subitems_and_escape() {
    let mut d = doc("before\n\n- a\n  - a1\n  - a2\n- b\n\nafter\n");
    let ids = text_ids(&d);
    let a = ids[1];
    let a1 = ids[2];

    // At top of list: `- a` (with children) hops over `before` as a single-item list.
    caret(&mut d, a, 0);
    assert!(d.move_unit(-1).is_some());
    assert_eq!(
        d.markdown(),
        "- a\n  - a1\n  - a2\n\nbefore\n\n- b\n\nafter\n"
    );
    assert!(d.undo().is_some());
    assert_eq!(
        d.markdown(),
        "before\n\n- a\n  - a1\n  - a2\n- b\n\nafter\n"
    );

    // Moving down swaps `- a` together with its children (`- a1`, `- a2`) past `- b`.
    caret(&mut d, a, 0);
    assert!(d.move_unit(1).is_some());
    assert_eq!(
        d.markdown(),
        "before\n\n- b\n- a\n  - a1\n  - a2\n\nafter\n"
    );
    assert_eq!(
        d.selection(),
        Some(Selection::caret(Pos { node: a, byte: 0 }))
    );

    // At bottom of list: `a` (with children) hops over `after` as a single-item list.
    assert!(d.move_unit(1).is_some());
    assert_eq!(
        d.markdown(),
        "before\n\n- b\n\nafter\n\n- a\n  - a1\n  - a2\n"
    );
    // Undo hops back and rejoins `- b`!
    assert!(d.undo().is_some());
    assert_eq!(
        d.markdown(),
        "before\n\n- b\n- a\n  - a1\n  - a2\n\nafter\n"
    );

    // Inside sub-item `- a1`: at top sublist boundary escapes out before `- a`, then undo and test down.
    caret(&mut d, a1, 0);
    applied(
        d.move_unit(-1),
        &d,
        "before\n\n- b\n- a1\n- a\n  - a2\n\nafter\n",
    );
    assert!(d.undo().is_some());
    assert!(d.move_unit(1).is_some());
    assert_eq!(
        d.markdown(),
        "before\n\n- b\n- a\n  - a2\n  - a1\n\nafter\n"
    );
    applied(
        d.move_unit(1),
        &d,
        "before\n\n- b\n- a\n  - a2\n- a1\n\nafter\n",
    );
}

#[test]
fn rich_block_ops_doc_move_unit_ordered_list_numbers_and_locality() {
    // Sequential ordered list: only the moved item updates its own number;
    // untouched siblings keep their exact bytes.
    let mut d = doc("1. *one*\n2. _two_\n3. **three**\n");
    let ids = text_ids(&d);
    let two = ids[1];
    caret(&mut d, two, 1);
    applied(d.move_unit(-1), &d, "1. _two_\n1. *one*\n3. **three**\n");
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
    caret(&mut ones, beta, 0);
    applied(ones.move_unit(1), &ones, "1. alpha\n1. gamma\n1. beta\n");
}

#[test]
fn rich_block_ops_doc_move_unit_within_quote_container() {
    let mut d = doc("out\n\n> q1\n>\n> q2\n");
    let ids = text_ids(&d);
    let q1 = ids[1];
    let q2 = ids[2];

    // At top boundary of quote, `q1` escapes out just before the quote; undo restores it.
    caret(&mut d, q1, 0);
    applied(d.move_unit(-1), &d, "out\n\nq1\n\n> q2\n");
    applied(d.undo(), &d, "out\n\n> q1\n>\n> q2\n");

    applied(d.move_unit(1), &d, "out\n\n> q2\n>\n> q1\n");

    // At top boundary of quote, `q2` escapes out just before the quote.
    caret(&mut d, q2, 0);
    applied(d.move_unit(-1), &d, "out\n\nq2\n\n> q1\n");
    applied(d.undo(), &d, "out\n\n> q2\n>\n> q1\n");
}

#[test]
fn rich_block_ops_doc_duplicate_and_delete_unit() {
    let mut d = doc("# Title\n\n- a\n  - sub\n- b\n\ntail\n");
    let ids = text_ids(&d);
    let title = ids[0];
    let a = ids[1];
    let tail = ids[4];

    // Duplicate heading creates a copy right after with fresh NodeId, caret on copy.
    caret(&mut d, title, 2);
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
    applied(d.undo(), &d, "# Title\n\n- a\n  - sub\n- b\n\ntail\n");

    // Duplicate item `- a` copies it together with sub-item `- sub`.
    caret(&mut d, a, 0);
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
    caret(&mut d, a, 0);
    applied(d.delete_unit(), &d, "# Title\n\n- b\n\ntail\n");
    applied(d.undo(), &d, "# Title\n\n- a\n  - sub\n- b\n\ntail\n");

    // Deleting only remaining node leaves an empty paragraph with valid caret.
    let (mut one, _) = doc_at("only\n", 0, 1);
    assert!(one.delete_unit().is_some());
    assert_eq!(one.nodes().len(), 1);
    assert_eq!(one.markdown(), "");
    assert!(one.selection().is_some());
    applied(one.undo(), &one, "only\n");

    // Caret sanity check on tail delete.
    caret(&mut d, tail, 0);
    applied(d.delete_unit(), &d, "# Title\n\n- a\n  - sub\n- b\n");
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
    assert!(d.move_unit_to(para, before(para, Vec::new())).is_none());

    // 1. Drag top-level `para` into list before `- b`.
    caret(&mut d, para, 2);
    assert!(d.move_unit_to(para, before(b, list_only.clone())).is_some());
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
    applied(
        d.move_unit_to(a, after(q, Vec::new())),
        &d,
        "- para\n- b\n\n> q\n\na\n\n- a1\n",
    );
    assert_reparse_shape(&d);

    // Undo restores in reverse.
    applied(d.undo(), &d, "- a\n  - a1\n- para\n- b\n\n> q\n");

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
    applied(
        d2.move_unit_to(free, after(inside, q_path)),
        &d2,
        "- x\n- y\n\n> inside\n>\n> free\n",
    );

    // Drag `inside` out of Quote to before `- x` at top-level.
    applied(
        d2.move_unit_to(inside, before(x, Vec::new())),
        &d2,
        "inside\n\n- x\n- y\n\n> free\n",
    );

    // Drag `- x` into item `- y` as nested sub-item.
    applied(
        d2.move_unit_to(x, after(y, y_item_path)),
        &d2,
        "inside\n\n- y\n  - x\n\n> free\n",
    );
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

    assert!(d.move_unit_to(third, before(first, list_path)).is_some());
    assert_eq!(d.markdown(), "1. third\n1. *first*\n2. _second_\n");
    assert!(!d.nodes()[1].dirty());
    assert!(!d.nodes()[2].dirty());
    assert_reparse_shape(&d);
}

#[test]
fn rich_block_ops_doc_convert_all_block_kinds_and_round_trip() {
    let (mut d, _) = doc_at("alpha\n", 0, 2);

    // No-op returns None.
    assert!(d.convert(BlockKind::Paragraph).is_none());

    // Paragraph -> Heading(2) -> Bullet -> Ordered -> Task -> Quote -> Paragraph.
    applied(d.convert(BlockKind::Heading(2)), &d, "## alpha\n");
    applied(d.convert(BlockKind::Bullet), &d, "- alpha\n");
    applied(d.convert(BlockKind::Ordered), &d, "1. alpha\n");
    applied(d.convert(BlockKind::Task), &d, "- [ ] alpha\n");
    applied(d.convert(BlockKind::Bullet), &d, "- alpha\n");
    applied(d.convert(BlockKind::Quote), &d, "> alpha\n");
    assert!(d.convert(BlockKind::Quote).is_none());
    applied(d.convert(BlockKind::Paragraph), &d, "alpha\n");
    assert_reparse_shape(&d);

    // Undo walks back cleanly one op per ⌘Z.
    applied(d.undo(), &d, "> alpha\n");

    // Multi-node selection convert (paragraphs -> bullet list, and converting first bullet item -> ordered splits cleanly).
    let mut d2 = doc("one\n\ntwo\n");
    let ids2 = text_ids(&d2);
    select(&mut d2, (ids2[0], 1), (ids2[1], 2));
    applied(d2.convert(BlockKind::Bullet), &d2, "- one\n- two\n");
    assert_reparse_shape(&d2);

    // Convert only first item of Bullet list to Ordered -> splits into Ordered + Bullet.
    caret(&mut d2, ids2[0], 0);
    applied(d2.convert(BlockKind::Ordered), &d2, "1. one\n\n- two\n");
    assert_reparse_shape(&d2);
}

#[test]
fn rich_block_ops_doc_convert_code_and_text_fidelity() {
    // Text (including literal backticks / fence run) -> fenced Code Opaque, then back to per-line Paragraphs.
    let mut d = doc("let a = \\`x\\`;\n\nline ``` two\n");
    let ids = text_ids(&d);
    select(&mut d, (ids[0], 0), (ids[1], 12));
    assert!(d.convert(BlockKind::Code).is_some());
    let md = d.markdown();
    assert_eq!(md, "````\nlet a = `x`;\nline ``` two\n````\n");
    assert!(!d.nodes()[0].is_text());
    assert_reparse_shape(&d);

    // Converting Code back to Paragraph turns lines into separate Paragraph nodes.
    let code_id = d.nodes()[0].id();
    caret(&mut d, code_id, 0);
    applied(
        d.convert(BlockKind::Paragraph),
        &d,
        "let a = \\`x\\`;\n\nline \\`\\`\\` two\n",
    );
    assert_eq!(d.nodes().len(), 2);

    // Indented code block inside a doc also converts to Paragraphs.
    let (mut ind, _) = doc_at("    fn f() {}\n    fn g() {}\n", 0, 0);
    applied(
        ind.convert(BlockKind::Paragraph),
        &ind,
        "fn f() {}\n\nfn g() {}\n",
    );

    // Paragraph inside Quote -> Quote-prefixed fenced Code -> back to Quote Paragraphs.
    let (mut q, _) = doc_at("> hello\n", 0, 0);
    applied(q.convert(BlockKind::Code), &q, "> ```\n> hello\n> ```\n");
    assert_reparse_shape(&q);
    applied(q.convert(BlockKind::Paragraph), &q, "> hello\n");
}

#[test]
fn rich_block_ops_doc_insert_block_slash_menu() {
    // Non-empty non-slash node rejects insert_block.
    let (mut nonempty, _) = doc_at("text\n", 0, 0);
    assert!(nonempty.insert_block(BlockKind::Heading(1)).is_none());

    // Slash text `/篩選字` typed at empty line is replaced atomically in ONE transaction
    // (old node removed -> 1 ⌘Z restores exact `/篩選字` text and caret).
    let (mut d, _) = doc_at("intro\n", 0, 5);
    d.split().unwrap();
    d.insert_text("/h2").unwrap();
    let slash_id = d.selection().unwrap().head.node;
    let ch = d.insert_block(BlockKind::Heading(2)).expect("slash h2");
    assert!(ch.removed.contains(&slash_id));
    assert_eq!(d.markdown(), "intro\n\n##\n");
    let new_h2_id = ch.inserted[0];
    assert_ne!(new_h2_id, slash_id);
    assert_eq!(
        d.selection(),
        Some(Selection::caret(Pos {
            node: new_h2_id,
            byte: 0
        }))
    );

    // 1 ⌘Z restores `/h2`!
    applied(d.undo(), &d, "intro\n\n/h2\n");
    assert_eq!(
        d.selection(),
        Some(Selection::caret(Pos {
            node: slash_id,
            byte: 3
        }))
    );

    // Re-test slash filter in Chinese for Code block & Rule.
    d.insert_text("程式碼").unwrap(); // "/h2程式碼"
    let ch_code = d.insert_block(BlockKind::Code).expect("slash code");
    assert!(ch_code.removed.contains(&slash_id));
    assert_eq!(d.markdown(), "intro\n\n```\n\n```\n");
    assert!(d.selection().is_some());
    applied(d.undo(), &d, "intro\n\n/h2程式碼\n");

    let ch_rule = d.insert_block(BlockKind::Rule).expect("slash rule");
    assert!(ch_rule.removed.contains(&slash_id));
    assert_eq!(d.markdown(), "intro\n\n---\n");
    let caret_after_rule = d.selection().expect("caret after rule").head;
    assert!(d.node(caret_after_rule.node).unwrap().is_text());
    applied(
        d.insert_text("below rule"),
        &d,
        "intro\n\n---\n\nbelow rule\n",
    );
    applied(d.undo(), &d, "intro\n\n---\n");
    applied(d.undo(), &d, "intro\n\n/h2程式碼\n");
}

#[test]
fn rich_block_ops_doc_clipboard_copy_fragment_and_paste() {
    // 1. Copy formatted inline text: plain() strips markers; to_markdown() keeps §5.2;
    //    internal paste keeps bold/link even with CRLF clipboard normalization!
    let mut src = doc("See **bold** and [docs](https://example.com) end\n");
    let s_id = text_ids(&src)[0];
    // "See bold and docs end": "bold and docs" is bytes 4..17
    select(&mut src, (s_id, 4), (s_id, 17));
    let frag = src.copy_fragment().expect("copy fragment");
    assert_eq!(frag.plain(), "bold and docs");
    assert_eq!(
        frag.to_markdown(),
        "**bold** and [docs](https://example.com)"
    );

    let (mut dst, _) = doc_at("here end\n", 0, 5);
    assert!(dst.paste(frag.plain(), Some(&frag)).is_some());
    assert_eq!(
        dst.markdown(),
        "here **bold** and [docs](https://example.com)end\n"
    );

    // 2. Copy multi-block unit (list + item keys): internal paste creates fresh NodeIds & Container keys.
    let mut list_doc = doc("# H\n\n- a\n  - sub\n- b\n");
    let l_ids = text_ids(&list_doc);
    let unit_frag = list_doc.copy_unit_fragment(l_ids[1]).expect("unit frag");
    assert_eq!(unit_frag.plain(), "a\nsub");
    assert_eq!(unit_frag.to_markdown(), "- a\n  - sub");

    caret(&mut list_doc, l_ids[0], 1);
    // Paste unit inside `# H`? Wait: paste below `# H` at empty line or end of `# H`.
    caret(&mut list_doc, l_ids[3], 1);
    let clip_crlf = unit_frag.plain().replace('\n', "\r\n");
    let ch = list_doc
        .paste(&clip_crlf, Some(&unit_frag))
        .expect("internal unit paste with CRLF match");
    let mut seen_ids = std::collections::HashSet::new();
    for n in list_doc.nodes() {
        assert!(seen_ids.insert(n.id()), "duplicate NodeId {:?}", n.id());
    }
    assert!(!ch.inserted.is_empty());
    assert_reparse_shape(&list_doc);

    // 3. External paste decision (#94):
    //    Single-line `**x**` -> plain text literal;
    //    Block syntax (`# title`, `- x\n- y`, multi-para `a\n\nb`) -> Markdown;
    //    Multi-line plain (`line1\nline2`) -> split into paragraphs in ONE transaction.
    let (mut ext, eid) = doc_at("start end\n", 0, 6);
    applied(ext.paste("**x**", None), &ext, "start \\*\\*x\\*\\*end\n");
    applied(ext.undo(), &ext, "start end\n");

    caret(&mut ext, eid, 6);
    applied(
        ext.paste("line1\nline2", None),
        &ext,
        "start line1\n\nline2end\n",
    );
    // ONE ⌘Z undoes both pasted lines!
    applied(ext.undo(), &ext, "start end\n");

    // External Markdown paste on empty line.
    let (mut blank, _) = doc_at("", 0, 0);
    applied(
        blank.paste("## pasted\n\n- p1\n- p2", None),
        &blank,
        "## pasted\n\n- p1\n- p2\n",
    );
    assert_reparse_shape(&blank);
    applied(blank.undo(), &blank, "");
}

#[test]
fn rich_block_ops_doc_random_block_ops_round_trip_and_locality() {
    const STARTS: &[&str] = &[
        "first *para*\n\n# Heading _keep_\n\n- a\n  - sub1\n  - sub2\n- b\n\n> q1\n>\n> q2\n",
        "1. one\n2. two\n3. three\n\nmiddle\n\n```\ncode\n```\n\nend",
        "- [ ] t1\n- [x] t2\n\n* alt\n* item\n",
        "> - q_item1\n> - q_item2\n\ntail\n",
    ];
    const KINDS: &[BlockKind] = &[
        BlockKind::Paragraph,
        BlockKind::Heading(1),
        BlockKind::Heading(3),
        BlockKind::Bullet,
        BlockKind::Ordered,
        BlockKind::Task,
        BlockKind::Quote,
        BlockKind::Code,
    ];

    let mut rng = Rng(0x5eed_c0de_0303_u64);
    for start in STARTS {
        for round in 0..25 {
            let mut d = doc(start);
            let mut snapshots = vec![d.markdown()];
            let mut log = Vec::new();
            for step in 0..10 {
                let nodes_len = d.nodes().len();
                if nodes_len == 0 {
                    break;
                }
                let idx = (rng.next() as usize) % nodes_len;
                let node_id = d.nodes()[idx].id();
                let byte_len = d.nodes()[idx].rich().map_or(0, Rich::len);
                let byte = if byte_len == 0 {
                    0
                } else {
                    let s = text_of(&d, idx);
                    let mut b = (rng.next() as usize) % (byte_len + 1);
                    while !s.is_char_boundary(b) {
                        b -= 1;
                    }
                    b
                };

                let applied = match rng.next() % 7 {
                    0 => {
                        d.set_selection(Some(Selection::caret(Pos {
                            node: node_id,
                            byte,
                        })));
                        let dir = if rng.next() % 2 == 0 { -1 } else { 1 };
                        log.push(format!("move_unit({dir}) @ {idx}"));
                        d.move_unit(dir).is_some()
                    }
                    1 => {
                        let t_idx = (rng.next() as usize) % nodes_len;
                        let target_node = d.nodes()[t_idx].id();
                        let before = rng.next() % 2 == 0;
                        let target_path = if rng.next() % 3 == 0 {
                            Vec::new()
                        } else {
                            let full = d.nodes()[t_idx].path().to_vec();
                            if matches!(full.last(), Some(Container::Item { .. }))
                                && rng.next() % 2 == 0
                            {
                                full[..full.len() - 1].to_vec()
                            } else {
                                full
                            }
                        };
                        log.push(format!(
                            "move_unit_to({node_id:?} -> {target_node:?} before={before} path_len={})",
                            target_path.len()
                        ));
                        d.move_unit_to(
                            node_id,
                            DropTarget {
                                node: target_node,
                                before,
                                path: target_path,
                            },
                        )
                        .is_some()
                    }
                    2 => {
                        d.set_selection(Some(Selection::caret(Pos {
                            node: node_id,
                            byte,
                        })));
                        let k = rng.pick(KINDS);
                        log.push(format!("convert({k:?}) @ {idx}"));
                        d.convert(k).is_some()
                    }
                    3 => {
                        d.set_selection(Some(Selection::caret(Pos {
                            node: node_id,
                            byte,
                        })));
                        log.push(format!("duplicate @ {idx}"));
                        d.duplicate_unit().is_some()
                    }
                    4 => {
                        d.set_selection(Some(Selection::caret(Pos {
                            node: node_id,
                            byte,
                        })));
                        log.push(format!("delete @ {idx}"));
                        d.delete_unit().is_some()
                    }
                    5 => {
                        let frag = d.copy_unit_fragment(node_id);
                        d.set_selection(Some(Selection::caret(Pos {
                            node: node_id,
                            byte,
                        })));
                        if let Some(f) = frag {
                            log.push(format!("paste_internal @ {idx}"));
                            d.paste(f.plain(), Some(&f)).is_some()
                        } else {
                            false
                        }
                    }
                    _ => {
                        d.set_selection(Some(Selection::caret(Pos {
                            node: node_id,
                            byte,
                        })));
                        let k = rng.pick(&[
                            BlockKind::Heading(2),
                            BlockKind::Bullet,
                            BlockKind::Code,
                            BlockKind::Rule,
                        ]);
                        log.push(format!("insert_block({k:?}) @ {idx}"));
                        d.insert_block(k).is_some()
                    }
                };

                if applied {
                    // Check unique NodeIds and valid Rich invariants.
                    let mut seen = std::collections::HashSet::new();
                    for n in d.nodes() {
                        assert!(
                            seen.insert(n.id()),
                            "round {round} step {step} duplicate NodeId {:?}: {log:?}",
                            n.id()
                        );
                        if let Some(r) = n.rich() {
                            assert!(r.is_valid(), "invalid Rich after {log:?}");
                        }
                    }
                    // Gate 1: serialized markdown reparses to exact model shape.
                    let md = d.markdown();
                    let back = doc(&md);
                    assert_eq!(
                        shape(&d),
                        shape(&back),
                        "round {round} step {step} reparse mismatch after {log:?}:\n{md}"
                    );
                    snapshots.push(md);
                }
            }
            // Every step undoes cleanly back to the start snapshot!
            while snapshots.len() > 1 {
                snapshots.pop();
                assert!(d.undo().is_some(), "round {round} undo failed: {log:?}");
                assert_eq!(
                    d.markdown(),
                    *snapshots.last().unwrap(),
                    "round {round} undo mismatch: {log:?}"
                );
            }
        }
    }
}

#[test]
fn rich_block_ops_doc_gate2_locality_across_ops() {
    // Untouched sibling lines/nodes (preserving unconventional formatting like `*`
    // bullets, spaces in headings `#  keep`, setext headings, or ordered numbering)
    // must remain `!dirty` and byte-for-byte intact across M3 operations.
    let base = "#  Untouched Top\n\n* keep **this** _style_\n\nTarget\n\n/h\n\nSub\n---\n\n1. alpha\n2. beta\n3. gamma\n";
    let mut d = doc(base);
    let ids: Vec<NodeId> = d.nodes().iter().map(|n| n.id()).collect();
    let keep_h = ids[0];
    let keep_bullet = ids[1];
    let target = ids[2];
    let slash_node = ids[3];
    let keep_setext = ids[4];
    let ord1 = ids[5];
    let ord2 = ids[6];
    let ord3 = ids[7];

    // 1. convert + undo keeps untouched siblings !dirty.
    caret(&mut d, target, 0);
    assert!(d.convert(BlockKind::Heading(2)).is_some());
    assert!(!d.node(keep_h).unwrap().dirty);
    assert!(!d.node(keep_bullet).unwrap().dirty);
    assert!(!d.node(keep_setext).unwrap().dirty);
    assert_eq!(d.node(keep_h).unwrap().raw, "#  Untouched Top\n");
    assert_eq!(d.node(keep_setext).unwrap().raw, "Sub\n---\n");

    // 2. duplicate_unit keeps unrelated siblings !dirty.
    assert!(d.duplicate_unit().is_some());
    assert!(!d.node(keep_h).unwrap().dirty);
    assert!(!d.node(keep_bullet).unwrap().dirty);
    assert!(!d.node(keep_setext).unwrap().dirty);

    // 3. insert_block on slash_node keeps surrounding setext & list !dirty.
    caret(&mut d, slash_node, 2);
    assert!(d.insert_block(BlockKind::Quote).is_some());
    assert!(!d.node(keep_bullet).unwrap().dirty);
    assert!(!d.node(keep_setext).unwrap().dirty);
    assert!(!d.node(ord1).unwrap().dirty);
    assert!(!d.node(ord3).unwrap().dirty);

    // 4. move_unit(1) on first ordered item sets new index 0 (`ord2`) to 1. while leaving 3rd item !dirty.
    caret(&mut d, ord1, 0);
    assert!(d.move_unit(1).is_some());
    assert!(d.node(ord2).unwrap().dirty);
    assert!(!d.node(ord3).unwrap().dirty);
    assert_eq!(d.node(ord3).unwrap().raw, "3. gamma\n");
    assert!(!d.node(keep_h).unwrap().dirty);

    // 5. paste plain text into `target` leaves other blocks verbatim.
    caret(&mut d, target, 0);
    assert!(d.paste("X ", None).is_some());
    assert!(!d.node(keep_h).unwrap().dirty);
    assert!(!d.node(keep_bullet).unwrap().dirty);
    assert!(!d.node(keep_setext).unwrap().dirty);
    assert!(d.markdown().contains("#  Untouched Top\n"));
    assert!(d.markdown().contains("* keep **this** _style_\n"));
    assert!(d.markdown().contains("Sub\n---\n"));

    // 6. delete_unit & move_unit_to preserve untouched siblings.
    assert!(d
        .move_unit_to(target, before(keep_setext, Vec::new()))
        .is_some());
    assert!(!d.node(keep_h).unwrap().dirty);
    assert!(!d.node(keep_bullet).unwrap().dirty);
    assert!(!d.node(keep_setext).unwrap().dirty);
    caret(&mut d, target, 0);
    assert!(d.delete_unit().is_some());
    assert!(!d.node(keep_h).unwrap().dirty);
    assert!(!d.node(keep_bullet).unwrap().dirty);
    assert!(!d.node(keep_setext).unwrap().dirty);

    // All 7 operations undo cleanly back to `base`.
    for _ in 0..7 {
        assert!(d.undo().is_some());
    }
    assert_eq!(d.markdown(), base);
}

#[test]
fn rich_block_ops_doc_ordered_list_index0_move_and_delete_preserves_start() {
    // 1. move_unit(1) on index 0 marks the new index-0 item dirty with original start (1.).
    let mut d = doc("1. a\n2. b\n3. c\n");
    let ids = text_ids(&d);
    let a = ids[0];
    let c = ids[2];
    caret(&mut d, a, 0);
    applied(d.move_unit(1), &d, "1. b\n2. a\n3. c\n");
    assert!(!d.node(c).unwrap().dirty, "untouched 3. c must stay clean");
    assert_reparse_shape(&d);
    applied(d.undo(), &d, "1. a\n2. b\n3. c\n");

    // 2. move_unit_to dragging item 0 down to index 1 keeps index 0 at original start (1.).
    let b = ids[1];
    let list_only = vec![d.nodes()[0].path()[0].clone()];
    applied(
        d.move_unit_to(a, after(b, list_only)),
        &d,
        "1. b\n2. a\n3. c\n",
    );
    assert!(!d.node(c).unwrap().dirty);
    assert!(d.undo().is_some());

    // 3. Dragging item 0 out of a custom-start ordered list preserves 5. on the surviving item.
    let mut custom = doc("5. first\n6. second\n7. third\n");
    let cid = text_ids(&custom);
    caret(&mut custom, cid[0], 0);
    assert!(custom
        .move_unit_to(cid[0], after(cid[2], Vec::new()))
        .is_some());
    assert_eq!(custom.markdown(), "5. second\n7. third\n\nfirst\n");
    assert!(!custom.node(cid[2]).unwrap().dirty);

    // 4. delete_unit on index 0 sets the new first item to original start, leaving untouched siblings clean.
    caret(&mut d, a, 0);
    applied(d.delete_unit(), &d, "1. b\n3. c\n");
    assert!(d.node(b).unwrap().dirty);
    assert!(!d.node(c).unwrap().dirty);
    assert_reparse_shape(&d);

    let (mut two, _) = doc_at("1. a\n2. b\n", 0, 0);
    applied(two.delete_unit(), &two, "1. b\n");
}

#[test]
fn rich_block_ops_doc_paste_from_opaque_keeps_trailing_text() {
    let mut d = doc("```\nc\n```\n\nhello world\n");
    let code_id = d.nodes()[0].id();
    let hello_id = d.nodes()[1].id();
    select(&mut d, (code_id, 0), (hello_id, 5));
    applied(d.paste("# T\n\nu", None), &d, "# T\n\nu world\n");
    assert_reparse_shape(&d);
    applied(d.undo(), &d, "```\nc\n```\n\nhello world\n");

    // Pasting non-text ending block (Rule) preserves ` world\n` after it.
    let mut d2 = doc("```\nc\n```\n\nhello world\n");
    let c2 = d2.nodes()[0].id();
    let h2 = d2.nodes()[1].id();
    select(&mut d2, (c2, 0), (h2, 5));
    applied(d2.paste("---", None), &d2, "---\n\n&#32;world\n");
    assert_reparse_shape(&d2);
}

#[test]
fn rich_block_ops_doc_copy_plain_strips_code_fence_and_quote_prefix() {
    // Top-level fenced and indented code blocks strip fences / 4-space indents.
    let fenced = doc("```rust\nlet x = 1;\n```\n");
    let f_frag = fenced
        .copy_unit_fragment(fenced.nodes()[0].id())
        .expect("fenced unit");
    assert_eq!(f_frag.plain(), "let x = 1;");

    let indented = doc("    let y = 2;\n    let z = 3;\n");
    let i_frag = indented
        .copy_unit_fragment(indented.nodes()[0].id())
        .expect("indented unit");
    assert_eq!(i_frag.plain(), "let y = 2;\nlet z = 3;");

    // Quote + fenced code + thematic break strip both `> ` and code fences.
    let mut quoted = doc("> quoted **bold**\n>\n> ```\n> in_quote\n> ```\n>\n> ---\n");
    let q_text_id = quoted.nodes()[0].id();
    let q_code_id = quoted.nodes()[1].id();
    let q_hr_id = quoted.nodes()[2].id();

    assert_eq!(
        quoted.copy_unit_fragment(q_code_id).unwrap().plain(),
        "in_quote"
    );
    assert_eq!(quoted.copy_unit_fragment(q_hr_id).unwrap().plain(), "---");

    select(&mut quoted, (q_text_id, 0), (q_code_id, 0));
    let sel_frag = quoted.copy_fragment().expect("selection across quote+code");
    // Lead-approved edit (orch msg de9f1d28): the copy ends where the
    // selection ends in the code (lead decision B), here at its start.
    assert_eq!(sel_frag.plain(), "quoted bold\n");
    // Ending inside the code: its text up to there, no fence, no `> `.
    select(&mut quoted, (q_text_id, 0), (q_code_id, 2));
    let in_code = quoted.copy_fragment().expect("selection into the code");
    assert_eq!(in_code.plain(), "quoted bold\nin");
    assert!(!in_code.plain().contains("```") && !in_code.plain().contains('>'));
}

#[test]
fn rich_block_ops_doc_paste_verifies_plain_on_hash_match() {
    let mut src = doc("**rich**");
    let sid = text_ids(&src)[0];
    select(&mut src, (sid, 0), (sid, 4));
    let mut frag = src.copy_fragment().expect("copy rich");

    let mut other_src = doc("other text");
    let oid = text_ids(&other_src)[0];
    select(&mut other_src, (oid, 0), (oid, 10));
    let other_frag = other_src.copy_fragment().expect("copy other");
    // Simulate hash collision: `frag.hash` equals `other_frag.hash`, but `plain` differs.
    frag.hash = other_frag.hash();

    let (mut dst, _) = doc_at("", 0, 0);
    applied(dst.paste("other text", Some(&frag)), &dst, "other text\n");
}

#[test]
fn rich_block_ops_doc_duplicate_unit_empty_doc_returns_none() {
    let (mut empty, _) = doc_at("", 0, 0);
    assert!(empty.duplicate_unit().is_none());
    assert_eq!(empty.markdown(), "");

    // After deleting the only node to reach empty doc, duplicate_unit still returns None.
    let (mut one, _) = doc_at("only\n", 0, 0);
    applied(one.delete_unit(), &one, "");
    assert!(one.duplicate_unit().is_none());
}

#[test]
fn rich_block_ops_doc_move_unit_nested_list_boundary_escapes_and_kinds() {
    // 1. User repro: nested 1-item-per-level list climbs out step-by-step on ⌥↑ and ⌥↓.
    let mut d = doc("1. a\n   1. b\n      1. c\n");
    let ids = text_ids(&d);
    let c = ids[2];
    caret(&mut d, c, 1);

    applied(d.move_unit(-1), &d, "1. a\n   1. c\n   1. b\n");
    assert_eq!(
        d.selection(),
        Some(Selection::caret(Pos { node: c, byte: 1 }))
    );
    assert_reparse_shape(&d);

    applied(d.move_unit(-1), &d, "1. c\n1. a\n   1. b\n");
    assert_reparse_shape(&d);

    // Document top boundary returns None.
    assert!(d.move_unit(-1).is_none());

    // Undo restores each step cleanly.
    applied(d.undo(), &d, "1. a\n   1. c\n   1. b\n");
    applied(d.undo(), &d, "1. a\n   1. b\n      1. c\n");

    // Moving down on nested boundary puts child right AFTER its parent.
    applied(d.move_unit(1), &d, "1. a\n   1. b\n   2. c\n");
    assert_reparse_shape(&d);
    applied(d.move_unit(1), &d, "1. a\n   1. b\n2. c\n");
    assert_reparse_shape(&d);
    // Document bottom boundary returns None.
    assert!(d.move_unit(1).is_none());

    // 2. Escaping adopts the new parent container's kind (bullet/ordered/task)
    //    and carries sub-items along.
    let mut d_bul_from_ord = doc("- a\n  1. b\n     1. b1\n");
    let b = text_ids(&d_bul_from_ord)[1];
    caret(&mut d_bul_from_ord, b, 0);
    applied(
        d_bul_from_ord.move_unit(-1),
        &d_bul_from_ord,
        "- b\n  1. b1\n- a\n",
    );
    assert_reparse_shape(&d_bul_from_ord);

    let mut d_ord_from_task = doc("1. a\n   - [ ] b\n2. x\n");
    let ids_ot = text_ids(&d_ord_from_task);
    caret(&mut d_ord_from_task, ids_ot[1], 0);
    applied(
        d_ord_from_task.move_unit(1),
        &d_ord_from_task,
        "1. a\n2. b\n2. x\n",
    );
    assert!(
        !d_ord_from_task.nodes()[2].dirty,
        "untouched sibling 2. x stays clean"
    );
    assert_reparse_shape(&d_ord_from_task);

    let mut d_task_from_bul = doc("- [ ] a\n  - b\n");
    let b_tb = text_ids(&d_task_from_bul)[1];
    caret(&mut d_task_from_bul, b_tb, 0);
    applied(
        d_task_from_bul.move_unit(-1),
        &d_task_from_bul,
        "- [ ] b\n- [ ] a\n",
    );
    assert_reparse_shape(&d_task_from_bul);

    // 3. Nested non-1 start number at outer item head preserves start when child jumps before it.
    let (mut d_num, _) = doc_at("5. 1. a\n   2. b\n", 0, 0);
    applied(d_num.move_unit(-1), &d_num, "5. a\n6. 1. b\n");
    assert_reparse_shape(&d_num);
}

#[test]
fn rich_block_ops_doc_move_unit_top_level_list_cross_and_merge() {
    // 1. Hop over paragraph above/below while staying a single-item list,
    //    then merge when reaching a same-kind list across that block.
    let mut d = doc("- x\n\npara\n\n- a\n- b\n");
    let ids = text_ids(&d);
    let a = ids[2];
    caret(&mut d, a, 1);

    applied(d.move_unit(-1), &d, "- x\n- a\n\npara\n\n- b\n");
    assert_eq!(
        d.selection(),
        Some(Selection::caret(Pos { node: a, byte: 1 }))
    );
    assert_reparse_shape(&d);

    // Move down once (now at bottom of first list -> hops over `para` and merges back into `- b`).
    applied(d.move_unit(1), &d, "- x\n\npara\n\n- a\n- b\n");
    assert_reparse_shape(&d);

    // 2. Different list kinds (ordered vs bullet, task vs bullet) stay separate instead of merging.
    let mut diff_kind = doc("1. x\n\npara\n\n- a\n- b\n");
    let a_dk = text_ids(&diff_kind)[2];
    caret(&mut diff_kind, a_dk, 0);
    applied(
        diff_kind.move_unit(-1),
        &diff_kind,
        "1. x\n\n- a\n\npara\n\n- b\n",
    );
    assert_reparse_shape(&diff_kind);

    let mut diff_task = doc("- x\n\npara\n\n- [ ] t1\n- [ ] t2\n");
    let t1 = text_ids(&diff_task)[2];
    caret(&mut diff_task, t1, 0);
    assert!(diff_task.move_unit(-1).is_some());
    // Must remain separate bullet and task lists without corrupting structure.
    assert_reparse_shape(&diff_task);
    assert!(diff_task.nodes()[0].task().is_none());
    assert!(diff_task.nodes()[1].task().is_some());

    // 3. Ordered list boundary hop preserves start number of surviving index-0 item & keeps untouched sibling clean.
    let mut ord = doc("para\n\n5. a\n6. b\n7. c\n");
    let ids_o = text_ids(&ord);
    caret(&mut ord, ids_o[1], 0);
    applied(ord.move_unit(-1), &ord, "5. a\n\npara\n\n5. b\n7. c\n");
    assert!(!ord.nodes()[3].dirty, "7. c must stay untouched/clean");
    assert_reparse_shape(&ord);

    // Single top-level list with no neighbors returns None at both boundaries.
    let (mut solo, _) = doc_at("- only\n", 0, 0);
    assert!(solo.move_unit(-1).is_none());
    assert!(solo.move_unit(1).is_none());
}

#[test]
fn rich_block_ops_doc_move_unit_quote_and_doc_boundaries() {
    // Escaping a quote at top and bottom boundaries, including nested quotes and lists in quotes.
    let mut d = doc("top\n\n> q1\n>\n> q2\n\nbot\n");
    let ids = text_ids(&d);
    let q1 = ids[1];
    let q2 = ids[2];

    caret(&mut d, q1, 0);
    applied(d.move_unit(-1), &d, "top\n\nq1\n\n> q2\n\nbot\n");
    assert_reparse_shape(&d);

    caret(&mut d, q2, 0);
    applied(d.move_unit(1), &d, "top\n\nq1\n\nq2\n\nbot\n");
    assert_reparse_shape(&d);

    // Nested quote escapes one layer at a time.
    let (mut nested_q, _) = doc_at("> > inner\n", 0, 0);
    applied(nested_q.move_unit(-1), &nested_q, "> inner\n");
    applied(nested_q.move_unit(-1), &nested_q, "inner\n");
    assert!(nested_q.move_unit(-1).is_none());

    // List inside quote jumps across sibling paragraph inside quote, then escapes quote keeping list.
    let mut list_in_q = doc("> intro\n>\n> - item\n");
    let item = text_ids(&list_in_q)[1];
    caret(&mut list_in_q, item, 0);
    applied(
        list_in_q.move_unit(-1),
        &list_in_q,
        "> - item\n>\n> intro\n",
    );
    applied(list_in_q.move_unit(-1), &list_in_q, "- item\n\n> intro\n");
    assert_reparse_shape(&list_in_q);
}

#[test]
fn rich_block_ops_doc_move_unit_random_boundary_gate1_and_gate2() {
    const STARTS: &[&str] = &[
        "1. a\n   1. b\n      1. c\n\npara\n\n1. x\n",
        "- x\n\npara\n\n- a\n  - a1\n- b\n\n> q1\n>\n> q2\n",
        "5. 1. a\n   2. b\n6. c\n7. d\n\n> - [ ] t1\n> - [ ] t2\n",
    ];
    let mut rng = Rng(0x517c_c1b7_2722_0a95);
    for start in STARTS {
        for round in 0..20 {
            let mut d = doc(start);
            let mut snapshots = vec![d.markdown()];
            let mut log = Vec::new();
            for step in 0..20 {
                let n = d.nodes().len();
                let idx = (rng.next() as usize) % n;
                let node_id = d.nodes()[idx].id();
                let dir: i8 = if rng.next() % 2 == 0 { -1 } else { 1 };
                caret(&mut d, node_id, 0);
                log.push(format!("step {step}: move_unit({dir}) @ idx {idx}"));
                if d.move_unit(dir).is_some() {
                    // Gate 1: serialized markdown reparses to exact model shape.
                    let md = d.markdown();
                    let back = doc(&md);
                    assert_eq!(
                        shape(&d),
                        shape(&back),
                        "round {round} {log:?} reparse mismatch:\n{md}"
                    );
                    snapshots.push(md);
                }
            }
            while snapshots.len() > 1 {
                snapshots.pop();
                assert!(d.undo().is_some(), "round {round} undo failed: {log:?}");
                assert_eq!(
                    d.markdown(),
                    *snapshots.last().unwrap(),
                    "round {round} undo mismatch: {log:?}"
                );
            }
        }
    }

    // Explicit Gate 2 check: boundary move between nested/top-level blocks leaves unrelated siblings !dirty.
    let mut g2 = doc("#  Untouched Head\n\n- x\n\npara\n\n- a\n- b\n\n3. **Untouched Tail**\n");
    let ids = text_ids(&g2);
    let head_id = ids[0];
    let tail_id = ids[5];
    g2.set_selection(Some(Selection::caret(Pos {
        node: ids[3], // `- a`
        byte: 0,
    })));
    assert!(g2.move_unit(-1).is_some());
    assert_eq!(
        g2.markdown(),
        "#  Untouched Head\n\n- x\n- a\n\npara\n\n- b\n\n3. **Untouched Tail**\n"
    );
    assert!(!g2.node(head_id).unwrap().dirty);
    assert!(!g2.node(tail_id).unwrap().dirty);
    assert_eq!(g2.node(head_id).unwrap().raw, "#  Untouched Head\n");
    assert_eq!(g2.node(tail_id).unwrap().raw, "3. **Untouched Tail**\n");
}

#[test]
fn rich_block_ops_doc_move_unit_to_in_place_out_of_ordered_list_preserves_start() {
    let mut d = doc("1. a\n2. b\n");
    let ids = text_ids(&d);
    let id_a = ids[0];
    let id_b = ids[1];

    applied(
        d.move_unit_to(id_a, before(id_b, Vec::new())),
        &d,
        "a\n\n1. b\n",
    );
    assert_reparse_shape(&d);
    applied(d.undo(), &d, "1. a\n2. b\n");

    let mut d2 = doc("5. a\n6. b\n7. c\n");
    let ids2 = text_ids(&d2);
    assert!(d2
        .move_unit_to(ids2[0], before(ids2[1], Vec::new()),)
        .is_some());
    assert_eq!(d2.markdown(), "a\n\n5. b\n7. c\n");
    assert!(
        !d2.nodes()[2].dirty,
        "surviving sibling c should stay untouched/clean"
    );
    assert_reparse_shape(&d2);
}

#[test]
fn rich_block_ops_doc_delete_unit_nested_ordered_list_preserves_start() {
    let mut d = doc("1. 1. a\n   2. b\n2. x\n");
    let ids = text_ids(&d);
    caret(&mut d, ids[0], 0);
    applied(d.delete_unit(), &d, "1. 1. b\n2. x\n");
    assert!(
        !d.nodes()[1].dirty,
        "outer sibling x should stay untouched/clean"
    );
    assert_reparse_shape(&d);
    applied(d.undo(), &d, "1. 1. a\n   2. b\n2. x\n");
}

#[test]
fn rich_block_ops_doc_move_unit_ordered_new_list_preserves_item_number() {
    // 1. Single non-1 ordered item hopping back and forth across a paragraph keeps `5.` byte-for-byte.
    let mut single = doc("para\n\n5. a\n");
    let a = text_ids(&single)[1];
    caret(&mut single, a, 1);
    applied(single.move_unit(-1), &single, "5. a\n\npara\n");
    assert_reparse_shape(&single);
    applied(single.move_unit(1), &single, "para\n\n5. a\n");
    assert_reparse_shape(&single);
    applied(single.undo(), &single, "5. a\n\npara\n");
    applied(single.undo(), &single, "para\n\n5. a\n");

    // 2. Index 0 leaving sequential list keeps `5.` on the moved item while surviving index 0 keeps list start `5.`.
    let mut seq = doc("para\n\n5. a\n6. b\n");
    let a_seq = text_ids(&seq)[1];
    caret(&mut seq, a_seq, 0);
    applied(seq.move_unit(-1), &seq, "5. a\n\npara\n\n5. b\n");
    assert_reparse_shape(&seq);

    // 3. Trailing item `6. b` hopping down then back up round-trips byte-for-byte!
    let mut tail_hop = doc("para\n\n5. a\n6. b\n\ntail\n");
    let b_tail = text_ids(&tail_hop)[2];
    caret(&mut tail_hop, b_tail, 0);
    applied(
        tail_hop.move_unit(1),
        &tail_hop,
        "para\n\n5. a\n\ntail\n\n6. b\n",
    );
    applied(
        tail_hop.move_unit(-1),
        &tail_hop,
        "para\n\n5. a\n6. b\n\ntail\n",
    );

    // 4. Non-`.` delimiter (`)`) and escaping quote preserve both start number and delimiter.
    let mut paren = doc("para\n\n5) a\n");
    let a_p = text_ids(&paren)[1];
    caret(&mut paren, a_p, 0);
    applied(paren.move_unit(-1), &paren, "5) a\n\npara\n");
    applied(paren.move_unit(1), &paren, "para\n\n5) a\n");

    let mut q_ord = doc("para\n\n> 5) a\n");
    let a_q = text_ids(&q_ord)[1];
    caret(&mut q_ord, a_q, 0);
    applied(q_ord.move_unit(-1), &q_ord, "para\n\n5) a\n");
    assert_reparse_shape(&q_ord);

    // 5. All-1. ordered list keeps `1.` instead of numbering from index.
    let mut ones = doc("para\n\n1. a\n1. b\n");
    let a_1 = text_ids(&ones)[1];
    caret(&mut ones, a_1, 0);
    applied(ones.move_unit(-1), &ones, "1. a\n\npara\n\n1. b\n");
}

#[test]
fn rich_block_ops_doc_move_unit_skips_void_empty_paragraphs() {
    // 1. Divider replacement leaves a void empty paragraph; ⌥↑ on `- b` must skip
    //    that void node in one step, cross `---`, and merge into `- a`.
    let mut d = doc("- a\n\n/div\n\n- b\n");
    let ids = text_ids(&d);
    let mid = ids[1];
    let b = ids[2];
    caret(&mut d, mid, 4);
    d.insert_block(BlockKind::Rule).unwrap();
    assert_eq!(d.nodes().len(), 4, "- a, ---, void_para, - b");
    assert_eq!(d.markdown(), "- a\n\n---\n\n- b\n");

    caret(&mut d, b, 0);
    assert!(d.move_unit(-1).is_some());
    assert_eq!(
        d.markdown(),
        "- a\n- b\n\n---\n",
        "single ⌥↑ must skip void empty paragraph, cross `---`, and merge with `- a`"
    );
    applied(d.undo(), &d, "- a\n\n---\n\n- b\n");

    // 2. Same-level sibling swap skips `void_para` both after `---` and after deletion.
    let mut d2 = doc("first\n\n/div\n\nsecond\n");
    let ids2 = text_ids(&d2);
    let mid2 = ids2[1];
    let second2 = ids2[2];
    caret(&mut d2, mid2, 4);
    d2.insert_block(BlockKind::Rule).unwrap();
    caret(&mut d2, second2, 0);
    applied(d2.move_unit(-1), &d2, "first\n\nsecond\n\n---\n");
    applied(d2.undo(), &d2, "first\n\n---\n\nsecond\n");

    let mut d3 = doc("first\n\nreplace\n\nsecond\n");
    let ids3 = text_ids(&d3);
    select(&mut d3, (ids3[1], 0), (ids3[1], 7));
    d3.delete(None).unwrap();
    caret(&mut d3, ids3[2], 0);
    applied(d3.move_unit(-1), &d3, "second\n\nfirst\n");

    // 3. Moving from a standalone rule across its trailing void paragraph is a no-op,
    //    and moving from inside the void paragraph itself is a no-op.
    let (mut solo, _) = doc_at("", 0, 0);
    solo.insert_text("---").unwrap();
    assert_eq!(solo.nodes().len(), 2);
    // Caret sits on trailing void paragraph.
    assert!(solo.move_unit(-1).is_none());
    let rule_id = solo.nodes()[0].id();
    caret(&mut solo, rule_id, 0);
    assert!(solo.move_unit(1).is_none());
}

#[test]
fn rich_block_ops_doc_move_unit_merge_keeps_void_outside_list() {
    // 1. Merging downward across `---` + trailing void paragraph must keep the void
    //    paragraph BEFORE the merged list so `a` and `b` become direct siblings.
    let mut down = doc("- a\n\n/div\n\n- b\n");
    let ids = text_ids(&down);
    let a = ids[0];
    let mid = ids[1];
    let b = ids[2];
    caret(&mut down, mid, 4);
    applied(
        down.insert_block(BlockKind::Rule),
        &down,
        "- a\n\n---\n\n- b\n",
    );

    caret(&mut down, a, 0);
    applied(down.move_unit(1), &down, "---\n\n- a\n- b\n");

    // Next ⌥↓ on `a` must swap `a` and `b` as siblings!
    applied(down.move_unit(1), &down, "---\n\n- b\n- a\n");
    applied(down.undo(), &down, "---\n\n- a\n- b\n");
    applied(down.undo(), &down, "- a\n\n---\n\n- b\n");

    // Repeat downward merge then press ⌥↑ on `b`: must swap `b` and `a` as siblings!
    applied(down.move_unit(1), &down, "---\n\n- a\n- b\n");
    caret(&mut down, b, 0);
    applied(down.move_unit(-1), &down, "---\n\n- b\n- a\n");

    // 2. Merging upward across `V` + `P` must keep `V` AFTER `[a, b]` so `b` and `a`
    //    become direct siblings.
    let mut up = doc("- a\n\nx\n\nP\n\n- b\n");
    let ids_u = text_ids(&up);
    let x_u = ids_u[1];
    let b_u = ids_u[3];
    select(&mut up, (x_u, 0), (x_u, 1));
    up.delete(None).unwrap();
    assert_eq!(up.nodes().len(), 4, "[a, V, P, b]");
    assert_eq!(up.markdown(), "- a\n\nP\n\n- b\n");

    caret(&mut up, b_u, 0);
    applied(up.move_unit(-1), &up, "- a\n- b\n\nP\n");

    // Next ⌥↑ on `b` must swap `b` and `a` as siblings!
    applied(up.move_unit(-1), &up, "- b\n- a\n\nP\n");
    applied(up.undo(), &up, "- a\n- b\n\nP\n");
    applied(up.undo(), &up, "- a\n\nP\n\n- b\n");
}

#[test]
fn rich_block_ops_doc_move_unit_void_at_eof_receives_no_eol() {
    // 1. Moving an EOF no-EOL node up past `[X, V]` leaves `V` at EOF with `no_eol`.
    let mut d = doc("- a\n\nX\n\nmid\n\n- b");
    let ids = text_ids(&d);
    let mid = ids[2];
    let b = ids[3];
    select(&mut d, (mid, 0), (mid, 3));
    d.delete(None).unwrap();
    assert_eq!(d.nodes().len(), 4, "[La, X, V, b(EOF)]");
    assert_eq!(d.markdown(), "- a\n\nX\n\n- b");
    let v_id = d.nodes()[2].id();

    caret(&mut d, b, 0);
    assert!(d.move_unit(-1).is_some());
    // Typing in `V` (now the real EOF node) must preserve no trailing newline!
    caret(&mut d, v_id, 0);
    applied(d.insert_text("tail"), &d, "- a\n- b\n\nX\n\ntail");

    // 2. Symmetric: moving down over `[X, V(EOF)]` transfers `no_eol` from `V` to `moved`.
    let mut d2 = doc("- a\n\nX\n\nend");
    let ids2 = text_ids(&d2);
    let a2 = ids2[0];
    let end2 = ids2[2];
    select(&mut d2, (end2, 0), (end2, 3));
    d2.delete(None).unwrap();
    assert_eq!(d2.nodes().len(), 3, "[a, X, V(EOF)]");
    caret(&mut d2, a2, 0);
    applied(d2.move_unit(1), &d2, "X\n\n- a");
}
