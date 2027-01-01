//! The caret and undo across the document and its source.

use std::sync::Arc;

use super::*;

fn doc(source: &str) -> Document {
    Document::parse(source, Arc::new(Markdown))
}

/// The text up to the caret place `source` marks with `|`, and the place.
fn placed(marked: &str) -> (Document, usize, SourcePlace) {
    let at = marked.find('¦').expect("a caret");
    let d = doc(&marked.replace('¦', ""));
    let place = d.place_at(at).unwrap();
    (d, at, place)
}

fn text_before(d: &Document, place: SourcePlace) -> String {
    match place {
        SourcePlace::Text(pos) => {
            let node = d.node(pos.node).unwrap();
            let text = node
                .rich()
                .map(|r| r.text())
                .or(node.code().map(|c| c.1))
                .unwrap();
            text[..pos.byte].to_string()
        }
        SourcePlace::Cell { node, cell, byte } => {
            let table = d.node(node).unwrap().table().unwrap();
            table.cell(cell).unwrap().text()[..byte].to_string()
        }
        SourcePlace::Block(_) => "block".into(),
    }
}

#[test]
fn a_caret_in_the_source_is_at_the_same_character_in_the_document() {
    for (marked, before) in [
        ("one t¦wo\n", "one t"),
        ("---\na: 1\n---\n\none t¦wo\n", "one t"),
        ("# Ti¦tle #\n", "Ti"),
        ("Title\nmo¦re\n=====\n", "Title mo"),
        ("a **bo¦ld** b\n", "a bo"),
        ("a **bold** b¦c\n", "a bold b"),
        ("中文 **粗¦體** 字\n", "中文 粗"),
        ("a [li¦nk](http://a.li/link) b\n", "a li"),
        ("a [link](http://a.li/link) b¦c\n", "a link b"),
        ("a &amp; b¦c\n", "a & b"),
        ("a \\* b¦c\n", "a * b"),
        ("- one\n- [ ] tw¦o\n", "tw"),
        ("- one\n  mo¦re\n", "one mo"),
        ("> - quo¦te\n>   more\n", "quo"),
        ("> - quote\n>   mo¦re\n", "quote mo"),
        ("one\r\ntw¦o\r\n", "one tw"),
        ("```rust\nlet a;\nlet¦ b;\n```\n", "let a;\nlet"),
        ("- x\n\n  ```\n  a\n  b¦c\n  ```\n", "a\nb"),
        ("    a\n    b¦c\n", "a\nb"),
        ("| a | b |\n| - | - |\n| c | d¦e |\n", "d"),
        ("| a | b¦x |\n| - | - |\n| c | de |\n", "b"),
        ("> | a | b |\n> | - | - |\n> | c1¦2 | de |\n", "c1"),
        ("a | b\n- | -\nc1¦2 | de\n", "c1"),
        ("![x](y.p¦ng)\n", "block"),
    ] {
        let (d, at, place) = placed(marked);
        assert_eq!(text_before(&d, place), before, "{marked:?}");
        if before != "block" {
            assert_eq!(d.source_offset(place), Some(at), "{marked:?}");
        }
    }
}

#[test]
fn every_offset_has_a_place_that_comes_back_close_by() {
    for source in [
        include_str!("../../tests/fixtures/gfm.md"),
        include_str!("../../tests/fixtures/structures.md"),
        include_str!("../../tests/fixtures/basic.md"),
        include_str!("../../tests/fixtures/editing/chinese.md"),
        include_str!("../../tests/fixtures/editing/exported-page.md"),
        include_str!("../../tests/fixtures/editing/readme.md"),
        include_str!("../../tests/fixtures/editing/vault-note.md"),
    ] {
        round_trip(source);
    }
}

fn round_trip(source: &str) {
    let d = doc(source);
    let offsets = d.offsets();
    for at in (0..=source.len()).filter(|&i| source.is_char_boundary(i)) {
        let place = d.place_at(at).unwrap();
        let back = d.source_offset(place).unwrap();
        assert!(source.is_char_boundary(back), "{at} -> {back}");
        // In the same block, and going there again changes nothing.
        let block = |x: usize| {
            offsets
                .partition_point(|&o| o <= x)
                .clamp(1, d.nodes().len())
        };
        assert_eq!(block(at), block(back), "{at} -> {place:?} -> {back}");
        assert_eq!(d.place_at(back), Some(place), "{at} -> {back}");
    }
}

#[test]
fn an_edited_leaf_is_traced_in_what_it_writes_now() {
    let mut d = doc("- a **bold** &amp; word\n");
    let id = d.nodes()[0].id();
    d.set_selection(Some(Selection::caret(Pos { node: id, byte: 0 })));
    d.insert_text("new ");
    let source = d.markdown();
    let at = source.find("word").unwrap();
    let place = d.place_at(at).unwrap();
    assert_eq!(text_before(&d, place), "new a bold & ");
    assert_eq!(d.source_offset(place), Some(at));
}

#[test]
fn an_empty_document_and_empty_cells_have_places() {
    let d = doc("");
    let place = d.place_at(0).unwrap();
    assert_eq!(d.source_offset(place), Some(0));
    let source = "| a |  |\n| - | - |\n|  | d |\n";
    let d = doc(source);
    for at in 0..=source.len() {
        let place = d.place_at(at).unwrap();
        assert!(d.source_offset(place).unwrap() <= source.len());
    }
}

#[test]
fn a_source_edit_is_one_undo_entry_and_keeps_the_other_blocks() {
    let before = "# T\n\n- one\n- two\n\nmiddle\n\n1. x\n2. y\n";
    let after = "# T\n\n- one\n- 2\n- three\n\nmiddle\n\n1. x\n2. y\n";
    let mut d = doc(before);
    let ids: Vec<NodeId> = d.nodes().iter().map(|n| n.id()).collect();
    d.set_selection(Some(Selection::caret(Pos {
        node: ids[3],
        byte: 6,
    })));
    d.insert_text("!");
    let typed = d.markdown();
    let change = d.take_source(&after.replace("middle", "middle!")).unwrap();
    assert_eq!(change.range, 1..4, "only the list was written");
    assert_eq!(d.markdown(), after.replace("middle", "middle!"));
    assert_eq!(d.top_level_blocks().len(), 4, "the list is one list");
    assert_eq!(d.history().len(), 2);
    d.undo();
    assert_eq!(d.markdown(), typed);
    d.undo();
    assert_eq!(d.markdown(), before);
    d.redo();
    d.redo();
    assert_eq!(d.markdown(), after.replace("middle", "middle!"));
}

#[test]
fn the_same_source_is_no_entry_and_frontmatter_can_change() {
    let mut d = doc("---\na: 1\n---\n\ntext\n");
    assert!(d.take_source("---\na: 1\n---\n\ntext\n").is_none());
    assert!(d.history().is_empty());
    d.take_source("---\na: 2\n---\n\ntext\n").unwrap();
    assert_eq!(d.markdown(), "---\na: 2\n---\n\ntext\n");
    d.undo();
    assert_eq!(d.markdown(), "---\na: 1\n---\n\ntext\n");
    // Down to nothing and back.
    d.take_source("").unwrap();
    assert_eq!(d.markdown(), "");
    d.undo();
    assert_eq!(d.markdown(), "---\na: 1\n---\n\ntext\n");
}

#[test]
fn every_text_leaf_of_the_corpus_is_traced_to_its_own_characters() {
    for source in [
        include_str!("../../tests/fixtures/editing/chinese.md"),
        include_str!("../../tests/fixtures/editing/exported-page.md"),
        include_str!("../../tests/fixtures/editing/readme.md"),
        include_str!("../../tests/fixtures/editing/vault-note.md"),
    ] {
        let d = doc(source);
        for node in d.nodes() {
            let Some(text) = node.rich().map(|r| r.text()).or(node.code().map(|c| c.1)) else {
                continue;
            };
            let traced = d.format().trace(node, node.raw());
            assert_eq!(traced.len(), 1, "{:?}", node.raw());
            for (byte, r) in &traced[0].chars {
                let c = text[*byte..].chars().next().unwrap();
                let from = &node.raw()[r.clone()];
                let ok = from.ends_with(c)
                    || c.is_whitespace()
                    || (from.starts_with('&') && from.ends_with(';'))
                    // Syntax that shows as other text, as a whole.
                    || (from.starts_with("[[") && from.contains(c) && from.ends_with("]]"))
                    || (from.starts_with("[^") && from.contains(c) && from.ends_with(']'))
                    || (from.starts_with('~') && from.ends_with('~'))
                    // A link named by its text, and a formula.
                    || (from.starts_with('[') && from.contains(c) && from.ends_with(']'))
                    || (from.starts_with('<') && from.contains(c) && from.ends_with('>'))
                    || (from.starts_with('$') && from.ends_with('$'));
                assert!(ok, "{c:?} from {from:?} in {:?}", node.raw());
            }
        }
    }
}
