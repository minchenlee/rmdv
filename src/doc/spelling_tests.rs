//! What an edit leaves in the file: the author's spelling outside the edit,
//! as few escapes as read back in it, and lists that stay together.

use super::tests::doc;
use super::*;

/// `d` with the caret where `|` stands in the text of a leaf of `src`.
fn at(src: &str, leaf: usize, byte: usize) -> Document {
    let mut d = doc(src);
    let node = d.nodes()[leaf].id();
    d.set_selection(Some(Selection::caret(Pos { node, byte })));
    d
}

fn type_str(d: &mut Document, s: &str) {
    for c in s.chars() {
        d.insert_text(c.encode_utf8(&mut [0; 4]));
    }
}

fn end(d: &Document, leaf: usize) -> usize {
    d.nodes()[leaf].rich().unwrap().len()
}

#[test]
fn rich_spelling_typing_keeps_the_rest_of_the_line() {
    for src in [
        "See [[Project Plan]] and [[a|b]]\n",
        "> [!NOTE] Read this\n",
        "A note[^1] here\n",
        "R&D &copy; 2026 &mdash; ok\n",
        "* star item with a_b_c and 5 * 3\n",
        "Costs $5 or $6, ~7 min\n",
        "A line  \nwith a\\\nbreak\n",
        "Setext\n======\n",
        "## Closed ##\n",
        "1) one\n",
        "__bold__ and _it_ and *it*\n",
    ] {
        let d = doc(src);
        let last = d.nodes().len() - 1;
        assert!(d.nodes()[last].is_text(), "{src:?}");
        let mut d = at(src, last, end(&d, last));
        type_str(&mut d, "x");
        let out = d.markdown();
        let k = src
            .bytes()
            .zip(out.bytes())
            .take_while(|(a, b)| a == b)
            .count();
        assert_eq!(&out[k..k + 1], "x", "{src:?} -> {out:?}");
        assert_eq!(out[..k].to_string() + &out[k + 1..], src);
    }
}

#[test]
fn rich_spelling_escapes_only_what_needs_it() {
    for (typed, want) in [
        ("5 * 3 = 15", "5 * 3 = 15\n"),
        ("snake_case_name", "snake_case_name\n"),
        ("[[Note]] #tag [x]", "[[Note]] #tag [x]\n"),
        ("#tag", "#tag\n"),
        ("a < b & c > d", "a < b & c > d\n"),
        ("C:\\new", "C:\\new\n"),
        ("~5 min", "~5 min\n"),
        ("ends with a space ", "ends with a space\n"),
    ] {
        let mut d = at("", 0, 0);
        type_str(&mut d, typed);
        let shown = typed.replace("[[", "").replace("]]", "");
        assert_eq!(d.nodes()[0].rich().unwrap().text(), shown);
        let out = d.markdown();
        assert_eq!(out.trim_end_matches('\n'), want.trim_end_matches('\n'));
    }
}

#[test]
fn rich_spelling_takes_back_an_escape_no_longer_needed() {
    let mut d = at("hello [[Note]]\n", 0, 0);
    type_str(&mut d, "#");
    type_str(&mut d, "tag ");
    assert_eq!(d.markdown(), "#tag hello [[Note]]\n");
    // The author's own stays.
    let mut d = at("a \\_b\\_ c\n", 0, 0);
    type_str(&mut d, "x");
    assert_eq!(d.markdown(), "xa \\_b\\_ c\n");
}

#[test]
fn rich_spelling_blanks_at_the_edges_stay_in_the_session_only() {
    let mut d = at("one two\n", 0, 3);
    d.split();
    assert_eq!(d.nodes()[1].rich().unwrap().text(), " two");
    assert_eq!(d.markdown(), "one\n\ntwo\n");
    d.undo();
    assert_eq!(d.markdown(), "one two\n");
}

#[test]
fn rich_spelling_table_edit_keeps_the_other_cells() {
    let src = "| Name | Link |\n|------|:----:|\n| `a`  | [[x]] & y |\n";
    let mut d = doc(src);
    let id = d.nodes()[0].id();
    d.edit_cell(id, CellPos { row: 0, col: 0 }, 4..4, "s");
    assert_eq!(
        d.markdown(),
        "| Names | Link |\n|------|:----:|\n| `a`  | [[x]] & y |\n"
    );
}

#[test]
fn rich_list_enter_keeps_the_sublist() {
    // In the middle: the second half takes the sublist along.
    let mut d = at("- ab\n  - c\n- d\n", 0, 1);
    d.split();
    assert_eq!(d.markdown(), "- a\n- b\n  - c\n- d\n");
}

#[test]
fn rich_list_merge_takes_the_sublist_along() {
    let mut d = at("- a\n- b\n  - c\n- d\n", 1, 0);
    d.set_block(Some(BlockChange::Heading(2)));
    assert_eq!(d.markdown(), "- a\n\n## b\n\n* c\n\n- d\n");
    let mut d = at("- a\n- b\n  - c\n- d\n", 0, 1);
    d.join_forward();
    assert_eq!(d.markdown(), "- ab\n  - c\n- d\n");
}

#[test]
fn rich_paste_keeps_definitions_and_frontmatter() {
    let mut d = at("a\n\nb\n", 0, 1);
    d.paste("[r]: http://r\n\nsee [r]\n", None);
    assert!(d.markdown().contains("[r]: http://r"), "{}", d.markdown());
    assert!(d.markdown().ends_with("[r]: http://r\n"));
    let mut d = at("", 0, 0);
    let note = "---\ntitle: x\n---\n\nbody\n";
    d.paste(note, None);
    assert_eq!(d.markdown().trim_end(), note.trim_end());
    d.undo();
    assert_eq!(d.markdown(), "");
    d.redo();
    assert_eq!(d.markdown().trim_end(), note.trim_end());
}

#[test]
fn rich_rule_first_does_not_start_frontmatter() {
    let mut d = at("a\n\n---\n\nb\n\n---\n", 0, 0);
    d.delete_unit();
    let back = doc(&d.markdown());
    assert!(back.prefix().is_empty(), "{}", d.markdown());
    assert_eq!(back.nodes().len(), 3);
}

#[test]
fn rich_chinese_punctuation_is_not_syntax() {
    for typed in ["【公告】（重要）", "【更新】（2026/12/22）", "— 魯迅"] {
        let mut d = at("", 0, 0);
        type_str(&mut d, typed);
        assert_eq!(d.nodes()[0].rich().unwrap().text(), typed);
        assert!(d.nodes()[0].path().is_empty());
        assert_eq!(d.markdown().trim_end(), typed);
    }
}

fn bold_of(d: &Document) -> String {
    let rich = d.nodes()[0].rich().unwrap();
    let bold = rich.runs().filter(|(_, m)| m.bold);
    bold.map(|(range, _)| &rich.text()[range]).collect()
}

#[test]
fn rich_bold_before_chinese_punctuation_is_written_as_typed() {
    for (typed, bold) in [
        ("成長 **12%**，主要來自企業方案。", "12%"),
        ("他說，**\"好\"**。", "\"好\""),
    ] {
        let mut d = at("", 0, 0);
        type_str(&mut d, typed);
        assert_eq!(d.markdown().trim_end(), typed);
        assert_eq!(bold_of(&d), bold, "{typed}");
    }
}

/// Bold that needs the CJK emphasis rewrite stays as its author wrote it,
/// also when an edit nearby takes an escape or a reference.
#[test]
fn rich_bold_beside_chinese_letters_stays_as_written() {
    let src = "進度**100%**完成，執行 **`make`**，看**(重點)**的說明。\n";
    let bold = "100%make(重點)";
    let caret = |s: &str| src.replace(['`', '*'], "").find(s).unwrap();
    for (byte, typed, want) in [
        (caret("度"), "x", src.replace("度", "x度")),
        (caret("完"), "x", src.replace("%**", "%x**")),
        (caret("成"), "*", src.replace("成", "*成")),
        (caret("make"), "x", src.replace("**`m", "&#120;**`m")),
        (caret("，看"), "x", src.replace("e`", "e`x")),
        (caret("說"), "**b**", src.replace("說", "**b**說")),
    ] {
        let mut d = at(src, 0, byte);
        assert_eq!(bold_of(&d), bold);
        type_str(&mut d, typed);
        assert_eq!(d.markdown(), want);
        let back = doc(&want);
        assert_eq!(bold_of(&back), bold_of(&d), "{want}");
    }
}

#[test]
fn rich_emphasis_with_chinese_after_a_fence_in_a_list() {
    // The rewrite for CJK emphasis lost track of a fence behind a marker.
    let src = "1. ```rust\n   fn a() {}\n   ```\n2. b\n\n結尾*＊星號＊*與\n";
    let d = doc(src);
    let last = d.nodes().last().unwrap();
    assert_eq!(last.rich().unwrap().text(), "結尾＊星號＊與");
}
