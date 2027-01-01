//! Links that name their address elsewhere (`[a][b]`, `<url>`) or have a
//! title, and formulas in a line: shown, edited in place, written back.

use super::tests::{caret, caret_end, doc, select, text_ids, type_str};
use super::*;

/// The runs of the first text leaf: text, address, title, formula.
fn runs(d: &Document) -> Vec<(String, String, String, String)> {
    let r = d.nodes().iter().find_map(|n| n.rich()).unwrap();
    r.runs()
        .map(|(range, m)| {
            (
                r.text()[range].to_string(),
                m.link.as_deref().unwrap_or_default().to_string(),
                m.title().to_string(),
                m.math.as_deref().unwrap_or_default().to_string(),
            )
        })
        .collect()
}

fn run(text: &str, url: &str, title: &str, math: &str) -> (String, String, String, String) {
    (text.into(), url.into(), title.into(), math.into())
}

/// Types `s` at byte `at` of the first text leaf and gives the file back.
fn typed(source: &str, at: usize, s: &str) -> String {
    let mut d = doc(source);
    let id = text_ids(&d)[0];
    caret(&mut d, id, at);
    type_str(&mut d, s);
    d.markdown()
}

#[test]
fn a_reference_link_shows_its_text_and_goes_to_its_definition() {
    let d = doc("See [the *guide*][Ref], [ref] and [ref][].\n\n[ref]: http://u \"T\"\n");
    assert!(d.nodes()[0].is_text());
    let links: Vec<_> = runs(&d).into_iter().filter(|r| !r.1.is_empty()).collect();
    let want = ["the ", "guide", "ref", "ref"].map(|t| run(t, "http://u", "T", ""));
    assert_eq!(links, want);
}

#[test]
fn typing_in_a_reference_link_keeps_its_label() {
    let source = "a [text][ref] b\n\n[ref]: http://u\n";
    assert_eq!(typed(source, 4, "x"), source.replace("text", "texxt"));
    // A link named by its own text gets the label apart from the text.
    let source = "a [ref] b\n\n[ref]: http://u\n";
    assert_eq!(
        typed(source, 4, "x"),
        source.replacen("[ref]", "[rexf][ref]", 1)
    );
    assert_eq!(typed(source, 7, "!"), source.replacen(" b", " b!", 1));
}

#[test]
fn a_title_and_an_address_in_brackets_survive_an_edit() {
    let source = "a [bc](u \"The \\\"title\\\"\") c <http://x.y> d\n";
    assert_eq!(typed(source, 0, "x"), format!("x{source}"));
    assert_eq!(typed(source, 3, "x"), source.replace("[bc]", "[bxc]"));
    // The address follows its text.
    let at = "a bc c http://x.y".len();
    let mut d = doc(source);
    let id = text_ids(&d)[0];
    select(&mut d, (id, at - 1), (id, at));
    d.delete(None);
    assert_eq!(d.markdown(), source.replace("x.y>", "x.>"));
}

#[test]
fn text_that_a_definition_would_make_a_link_is_escaped() {
    let out = typed("a\n\n[r]: http://r\n", 1, " [r] b");
    let back = doc(&out);
    assert_eq!(back.nodes()[0].rich().unwrap().text(), "a [r] b", "{out:?}");
    assert!(runs(&back).iter().all(|r| r.1.is_empty()), "{out:?}");
}

#[test]
fn a_typed_reference_becomes_a_link() {
    let out = typed("a\n\n[r]: http://r\n", 1, " [the text][R]!");
    assert_eq!(out, "a [the text][R]!\n\n[r]: http://r\n");
    // No definition: text.
    let mut d = doc("a\n");
    caret_end(&mut d, 0);
    type_str(&mut d, " [t][r]");
    assert_eq!(d.nodes()[0].rich().unwrap().text(), "a [t][r]");
}

#[test]
fn a_link_moved_away_from_its_definition_names_its_address() {
    let mut from = doc("[t][r]\n\n[r]: http://r \"T\"\n");
    let id = text_ids(&from)[0];
    select(&mut from, (id, 0), (id, 1));
    let f = from.copy_fragment().unwrap();
    let mut to = doc("a\n");
    caret_end(&mut to, 0);
    to.paste(f.plain(), Some(&f));
    assert_eq!(to.markdown(), "a[t](http://r \"T\")\n");
}

#[test]
fn moving_a_block_keeps_the_definitions_after_it() {
    let mut d = doc("- a\n- b [x]\n\n[x]: http://x\n\nend\n");
    let id = text_ids(&d)[2];
    caret(&mut d, id, 0);
    d.move_unit(-1);
    assert!(d.markdown().contains("[x]: http://x"), "{}", d.markdown());
}

#[test]
fn a_formula_shows_as_it_reads_and_is_written_as_it_was() {
    let source = "Let $x^2$ be \\(\\alpha\\) and $5 or $6.\n";
    let d = doc(source);
    let got = runs(&d);
    assert_eq!(got[1], run("x²", "", "", "$x^2$"));
    assert_eq!(got[3], run("α", "", "", "\\(\\alpha\\)"));
    assert_eq!(got[4].0, " and $5 or $6.");
    assert_eq!(typed(source, 0, "x"), format!("x{source}"));
    let end = d.nodes()[0].rich().unwrap().len();
    assert_eq!(typed(source, end, "x"), source.replace('\n', "x\n"));
}

#[test]
fn a_formula_is_one_piece() {
    let source = "a $x^2+y$ b\n";
    let mut d = doc(source);
    let id = text_ids(&d)[0];
    let text = d.nodes()[0].rich().unwrap().text().to_string();
    let (from, end) = (2, text.len() - 2);
    // The caret stands next to it.
    caret(&mut d, id, from + 1);
    assert_eq!(d.selection().unwrap().head.byte, from);
    type_str(&mut d, "n");
    assert_eq!(d.markdown(), "a n$x^2+y$ b\n");
    d.undo();
    // Backspace after it takes all of it.
    caret(&mut d, id, end);
    d.delete(Some(Pos {
        node: id,
        byte: end - 1,
    }));
    assert_eq!(d.markdown(), "a  b\n");
    d.undo();
    // A style takes it whole too.
    select(&mut d, (id, 0), (id, from + 1));
    d.toggle_mark(MarkKind::Bold);
    assert_eq!(d.markdown(), "**a $x^2+y$** b\n");
}

#[test]
fn a_digit_after_a_formula_does_not_end_it() {
    let out = typed("a $x$ b\n", 3, "5");
    assert_eq!(runs(&doc(&out))[1], run("x", "", "", "$x$"), "{out:?}");
    assert_eq!(doc(&out).nodes()[0].rich().unwrap().text(), "a x5 b");
}

#[test]
fn a_typed_formula_becomes_one_and_prices_stay_text() {
    assert_eq!(typed("a\n", 1, " $x^2$ b"), "a $x^2$ b\n");
    let mut d = doc("a\n");
    caret_end(&mut d, 0);
    type_str(&mut d, " $\\alpha$");
    assert_eq!(runs(&d)[1], run("α", "", "", "$\\alpha$"));
    for text in ["$5 and US$", "$5-$10", "$5/$6", "$20$"] {
        let mut d = doc("a\n");
        caret_end(&mut d, 0);
        type_str(&mut d, &format!(" {text}"));
        assert_eq!(d.nodes()[0].rich().unwrap().text(), format!("a {text}"));
        let back = doc(&d.markdown());
        assert_eq!(back.nodes()[0].rich(), d.nodes()[0].rich(), "{text}");
    }
}

#[test]
fn a_table_with_formulas_and_reference_links_is_edited_in_place() {
    let source = "| $x_1$ | [tt][r] |\n|---|---|\n| a | [r] |\n\n[r]: http://r\n";
    let mut d = doc(source);
    let id = d.nodes()[0].id();
    assert!(d.nodes()[0].table().is_some());
    d.edit_cell(id, CellPos { row: 0, col: 1 }, 1..1, "x");
    assert_eq!(d.markdown(), source.replace("[tt][r]", "[txt][r]"));
    d.undo();
    d.edit_cell(id, CellPos { row: 1, col: 0 }, 1..1, "x");
    assert_eq!(d.markdown(), source.replace("| a |", "| ax |"));
}

#[test]
fn hostile_links_and_formulas_do_not_hang_or_panic() {
    let many = 4000;
    let defs: String = (0..many)
        .map(|k| format!("[l{k}]: http://u/{k}\n"))
        .collect();
    let uses: String = (0..many)
        .map(|k| format!("[t][l{k}] $x_{{{k}}}$ "))
        .collect();
    let mut d = doc(&format!("{uses}\n\n{defs}"));
    caret_end(&mut d, 0);
    type_str(&mut d, "x");
    let deep = format!("a ${}x{}$ b\n", "{".repeat(20_000), "}".repeat(20_000));
    for s in [
        deep,
        "$".repeat(9_999),
        "[a][".repeat(5_000),
        "\\(".repeat(5_000),
    ] {
        let mut d = doc(&s);
        assert_eq!(d.markdown(), s);
        if d.nodes()[0].is_text() {
            caret_end(&mut d, 0);
            type_str(&mut d, "$]x");
        }
    }
}

#[test]
fn an_embedded_note_in_a_line_keeps_its_mark() {
    let source = "See ![[Note#Part]] and ![[B|text]].\n";
    assert_eq!(typed(source, 0, "x"), format!("x{source}"));
    let d = doc(source);
    let text = d.nodes()[0].rich().unwrap().text().to_string();
    assert_eq!(text, "See Note > Part and text.");
    let end = text.len() - 1;
    assert_eq!(typed(source, end - 1, "x"), source.replace("text", "texxt"));
}

#[test]
fn notes_on_lines_of_their_own_are_one_block() {
    for source in ["![[Note]]\n", "![[A]]\n![[B#c]] ![[d|e]]\n", "- ![[A]]\n"] {
        assert_eq!(doc(source).nodes()[0].kind(), &Kind::Opaque, "{source}");
    }
    // A picture stays what it was; a heading keeps its text.
    assert!(doc("# ![[Note]]\n").nodes()[0].is_text());
}

#[test]
fn enter_after_a_typed_embed_makes_it_a_block() {
    let mut d = doc("a\n");
    let id = text_ids(&d)[0];
    caret(&mut d, id, 1);
    d.split();
    type_str(&mut d, "![[Note]]");
    assert!(d.nodes()[1].is_text());
    d.split();
    assert_eq!(d.nodes()[1].kind(), &Kind::Opaque);
    type_str(&mut d, "b");
    assert_eq!(d.markdown(), "a\n\n![[Note]]\n\nb\n");
    while d.undo().is_some() {}
    assert_eq!(d.markdown(), "a\n");
}

#[test]
fn the_same_formula_twice_in_a_row_stays_two() {
    let two = [("x", "$x$"), ("x", "$x$")].map(|(t, m)| run(t, "", "", m));
    let math =
        |d: &Document| -> Vec<_> { runs(d).into_iter().filter(|r| !r.3.is_empty()).collect() };
    // The space between them goes.
    let mut d = doc("a $x$ $x$ b\n");
    let id = text_ids(&d)[0];
    select(&mut d, (id, 3), (id, 4));
    d.delete(None);
    assert_eq!(math(&d), two);
    assert_eq!(d.markdown(), "a $x$$x$ b\n");
    // Read from a file, and edited beside them.
    assert_eq!(math(&doc("a $x$$x$ b\n")), two);
    assert_eq!(typed("a $x$$x$ b\n", 0, "y"), "ya $x$$x$ b\n");
    // Between them, and one of them away.
    assert_eq!(typed("a $x$$x$ b\n", 3, "y"), "a $x$y$x$ b\n");
    let mut d = doc("a $x$$x$$x$ b\n");
    let id = text_ids(&d)[0];
    select(&mut d, (id, 3), (id, 4));
    d.delete(None);
    assert_eq!(d.markdown(), "a $x$$x$ b\n");
}

#[test]
fn a_collapsed_link_at_the_end_keeps_its_brackets() {
    let refs = "\n[r]: u\n";
    for (before, after) in [
        ("- [r][]\n", "- [r][]5\n"),
        ("- a\n- [r][]\n", "- a5\n- [r][]\n"),
        ("- [ ] [r][]\n", "- [ ] [r][]5\n"),
        ("1. [r][]\n   - b\n", "1. [r][]5\n   - b\n"),
        ("> - **[r][]**\n", "> - **[r][]5**\n"),
        ("# [r][]\n", "# [r][]5\n"),
        ("# [r][] #\n", "# [r][]5 #\n"),
        ("[r][]\n===\n", "[r][]5\n===\n"),
        ("> [r][]\n", "> [r][]5\n"),
    ] {
        let source = format!("{before}{refs}");
        assert_eq!(typed(&source, 1, "5"), format!("{after}{refs}"), "{before}");
    }
    // An edit before the link leaves it as it is.
    for before in ["- x [r][]\n", "# x [r][]\n", "# x [r][] #\n"] {
        let source = format!("{before}{refs}");
        assert_eq!(typed(&source, 1, "5"), source.replacen('x', "x5", 1));
    }
}

#[test]
fn a_collapsed_link_at_the_end_of_a_cell_keeps_its_brackets() {
    let source = "| a [r][] | [r][] |\n|---|---|\n| x [r][] | y [r][] |\n\n[r]: u\n";
    for (row, col, at, want) in [
        (0, 0, 1, source.replacen("| a ", "| a5 ", 1)),
        (0, 1, 1, source.replacen("| [r][] |", "| [r][]5 |", 1)),
        (1, 0, 3, source.replacen("x [r][]", "x [r][]5", 1)),
        (1, 1, 3, source.replacen("y [r][]", "y [r][]5", 1)),
    ] {
        let mut d = doc(source);
        let id = d.nodes()[0].id;
        d.edit_cell(id, CellPos { row, col }, at..at, "5").unwrap();
        assert_eq!(d.markdown(), want);
    }
}
