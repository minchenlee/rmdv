//! Syntax of note apps in the editable page: callouts, highlights, wikilinks,
//! emoji codes, footnotes and toggles. What each shows is checked against the
//! reader in `tests/compat.rs`; here is what editing around it does.

use super::tests::doc;
use super::*;

fn caret(d: &mut Document, leaf: usize, byte: usize) {
    let node = d.nodes()[leaf].id();
    d.set_selection(Some(Selection::caret(Pos { node, byte })));
}

fn type_str(d: &mut Document, s: &str) {
    for c in s.chars() {
        d.insert_text(c.encode_utf8(&mut [0; 4]));
    }
}

fn text(d: &Document, leaf: usize) -> &str {
    d.nodes()[leaf].rich().unwrap().text()
}

#[test]
fn note_syntax_a_callout_is_a_title_and_its_text() {
    let src = "> [!NOTE] Read\n> Body\n>\n> - item\n\n> [!tip]\n> Only text\n";
    let d = doc(src);
    let shown: Vec<_> = (d.nodes().iter())
        .map(|n| (n.callout(), n.rich().unwrap().text()))
        .collect();
    assert_eq!(
        shown,
        [
            (Some("note"), "Read"),
            (None, "Body"),
            (None, "item"),
            (Some("tip"), ""),
            (None, "Only text"),
        ]
    );
    assert_eq!(d.markdown(), src);
}

#[test]
fn note_syntax_typing_a_callout_makes_one() {
    let mut d = doc("");
    caret(&mut d, 0, 0);
    type_str(&mut d, "> [!tip] My tip");
    assert_eq!(d.nodes()[0].callout(), Some("tip"));
    d.split();
    type_str(&mut d, "Body");
    assert_eq!(d.markdown().trim_end(), "> [!tip] My tip\n> Body");
    while d.undo().is_some() {}
    assert_eq!(d.markdown().trim_end(), "");
}

#[test]
fn note_syntax_a_title_can_be_written_emptied_and_taken_back() {
    let src = "> [!warning]\n> Body\n";
    let mut d = doc(src);
    caret(&mut d, 0, 0);
    type_str(&mut d, "Hot");
    assert_eq!(d.markdown(), "> [!warning] Hot\n> Body\n");
    for _ in 0..3 {
        d.join_backward();
        let c = d.selection().unwrap().head;
        if c.byte > 0 {
            let node = c.node;
            let byte = c.byte - 1;
            d.delete(Some(Pos { node, byte }));
        }
    }
    assert_eq!(d.nodes()[0].callout(), Some("warning"));
    assert_eq!(text(&d, 0), "");
    // Backspace at its start makes it a plain quote.
    d.join_backward();
    assert_eq!(d.nodes()[0].callout(), None);
    assert!(!d.markdown().contains("[!warning]"));
}

#[test]
fn note_syntax_typed_codes_show_what_they_name() {
    let mut d = doc("");
    caret(&mut d, 0, 0);
    type_str(&mut d, "==hot== :smile: [[Note|n]] H~2~O[^1]");
    assert_eq!(text(&d, 0), "hot 😄 n H₂O[1]");
    let rich = d.nodes()[0].rich().unwrap();
    assert!(rich.all(0..3, |m| m.highlight));
    assert_eq!(
        d.markdown().trim_end(),
        "==hot== 😄 [[Note|n]] H₂O[^1]",
        "what is typed as a code is written as what it became"
    );
}

#[test]
fn note_syntax_an_edit_keeps_the_codes_around_it() {
    let src = "A :train: and H~2~O, [[a|b]] ==c *d*==[^1] end\n\n[^1]: Note\n";
    let mut d = doc(src);
    let end = text(&d, 0).len();
    caret(&mut d, 0, end);
    type_str(&mut d, "s");
    assert_eq!(d.markdown(), src.replace(" end\n", " ends\n"));
    let end = text(&d, 1).len();
    caret(&mut d, 1, end);
    type_str(&mut d, "s");
    assert!(d.markdown().ends_with("\n\n[^1]: Notes\n"));
}

#[test]
fn note_syntax_a_toggle_is_one_block() {
    let toggle = "<details>\n<summary>More</summary>\n\nHidden\n\n- a\n\n</details>\n";
    let src = format!("Before\n\n{toggle}\nAfter\n");
    let d = doc(&src);
    assert_eq!(d.nodes().len(), 3);
    assert_eq!(d.nodes()[1].kind(), &Kind::Opaque);
    assert_eq!(d.nodes()[1].raw(), toggle);
    // One that nothing closes hides nothing.
    let d = doc("<details>\n\nShown\n");
    assert!(d.nodes().iter().any(|n| n.rich().is_some()));
}

#[test]
fn note_syntax_literal_marks_stay_literal() {
    for src in [
        "a \\==b\\== c\n",
        "1 == 2 and 3 == 4\n",
        "`==code==` and `:smile:`\n",
        "10:30:45 and a:b:c\n",
        "~5 and ~6\n",
        "> \\[!note] text\n",
    ] {
        let d = doc(src);
        let rich = d.nodes()[0].rich().unwrap();
        assert!(!rich.runs().any(|(_, m)| m.highlight), "{src:?}");
        assert_eq!(d.nodes()[0].callout(), None, "{src:?}");
        // An edit does not turn them into marks either.
        let mut e = doc(src);
        caret(&mut e, 0, rich.len());
        type_str(&mut e, "x");
        let again = doc(&e.markdown());
        let rich = again.nodes()[0].rich().unwrap();
        assert!(!rich.runs().any(|(_, m)| m.highlight), "{src:?}");
        assert_eq!(again.nodes()[0].callout(), None, "{src:?}");
    }
}

#[test]
fn note_syntax_a_blank_before_a_footnotes_text_keeps_its_styles() {
    let mut d = doc("See[^1]\n\n[^1]: The *note* and [[Page]]\n");
    caret(&mut d, 1, "[1]:".len());
    type_str(&mut d, "  ");
    assert_eq!(d.markdown(), "See[^1]\n\n[^1]: The *note* and [[Page]]\n");
    type_str(&mut d, "x");
    assert!(d.markdown().ends_with("x The *note* and [[Page]]\n"));
}

#[test]
fn note_syntax_a_highlight_between_brackets_is_no_formula() {
    // `\[b ==m== c\]` would read as display math.
    let mut d = doc("x\n");
    caret(&mut d, 0, 0);
    type_str(&mut d, "[ab hot ]");
    for (range, mark) in [(0..1, MarkKind::Bold), (4..8, MarkKind::Highlight)] {
        let node = d.nodes()[0].id();
        d.set_selection(Some(Selection {
            anchor: Pos {
                node,
                byte: range.start,
            },
            head: Pos {
                node,
                byte: range.end,
            },
        }));
        d.toggle_mark(mark);
    }
    let again = doc(&d.markdown());
    let rich = again.nodes()[0].rich().expect("text, not a formula");
    assert_eq!(rich.text(), "[ab hot ]x");
    assert!(rich.all(4..7, |m| m.highlight), "{:?}", d.markdown());
    assert!(rich.all(0..1, |m| m.bold));
}

#[test]
fn note_syntax_styles_that_overlap_before_a_line_end_are_kept() {
    for (src, from, to) in [
        ("the *text*\ngoes on\n", 6, 16),
        ("the ==text==\ngoes on\n", 6, 16),
        ("the *text* goes on\n", 6, 13),
    ] {
        let mut d = doc(src);
        let node = d.nodes()[0].id();
        d.set_selection(Some(Selection {
            anchor: Pos { node, byte: from },
            head: Pos { node, byte: to },
        }));
        d.toggle_mark(MarkKind::Bold);
        let again = doc(&d.markdown());
        let rich = again.nodes()[0].rich().unwrap();
        let old = |m: &Marks| m.italic || m.highlight;
        assert!(rich.all(4..8, old), "{:?}", d.markdown());
        assert!(rich.all(from..8, |m| m.bold), "{:?}", d.markdown());
        assert!(rich.all(9..to, |m| m.bold), "{:?}", d.markdown());
    }
}
