//! Gates 1 and 2 of the WYSIWYG spec (section 10) at the model layer.
//! Every test name starts with `rich_gate`. The app-layer versions live in
//! `app/gate_tests.rs`.

use super::tests::{
    caret, changed_lines, doc, fixtures, flanking_limited, node_lines, select, shape, text_ids,
    type_str,
};
use super::*;

/// Every char boundary of every text node, in document order.
fn all_positions(d: &Document) -> Vec<Pos> {
    let mut out = Vec::new();
    for id in text_ids(d) {
        let text = d.node(id).unwrap().rich().unwrap().text();
        out.extend(
            (0..=text.len())
                .filter(|&b| text.is_char_boundary(b))
                .map(|byte| Pos { node: id, byte }),
        );
    }
    out
}

fn assert_round_trip_with_caret_walk(name: &str, src: &str) {
    let mut d = doc(src);
    assert_eq!(d.markdown(), src, "{name}: open");
    for pos in all_positions(&d) {
        d.set_selection(Some(Selection::caret(pos)));
    }
    // A selection over the whole document, too.
    let all = all_positions(&d);
    if let (Some(a), Some(b)) = (all.first(), all.last()) {
        d.set_selection(Some(Selection {
            anchor: *a,
            head: *b,
        }));
        let _ = d.selected_text();
    }
    d.set_selection(None);
    assert_eq!(d.markdown(), src, "{name}: after the caret walk");
    assert!(!d.is_dirty(), "{name}: dirty after the caret walk");
    assert!(d.nodes().iter().all(|n| !n.dirty()), "{name}: dirty node");
    assert_eq!(*d.offsets().last().unwrap(), src.len(), "{name}: offsets");
}

#[test]
fn rich_gate1_round_trip_fixtures_with_caret_walk() {
    let files = fixtures();
    assert!(files.len() >= 20, "found only {} fixtures", files.len());
    for path in files {
        let src = std::fs::read_to_string(&path).unwrap();
        assert_round_trip_with_caret_walk(&path.display().to_string(), &src);
    }
}

/// The extra cases the spec names: frontmatter, no final newline, CRLF
/// line ends, tabs, setext headings, nested and loose lists.
const GATE1_CASES: &[(&str, &str)] = &[
    (
        "frontmatter",
        "---\ntitle: t\ntags: [a, b]\n---\n# Title\n\nBody.\n",
    ),
    ("frontmatter only", "---\ntitle: t\n---\n"),
    ("no final newline", "# Title\n\nlast line"),
    ("no final newline in a list", "- a\n- b"),
    (
        "crlf",
        "# Title\r\n\r\nPara one\r\nline two\r\n\r\n- a\r\n- b\r\n",
    ),
    ("crlf no final newline", "a\r\nb"),
    (
        "tabs",
        "-\titem\n-\tother\n\n\tindented code\n\npara\twith tab\n",
    ),
    ("setext", "Title\n=====\n\nSub\n---\n\nText\n"),
    ("setext two lines", "Line one\nline two\n===\n"),
    ("nested list", "- a\n  - b\n    - c\n- d\n"),
    ("loose list", "- a\n\n- b\n\n- c\n"),
    ("loose nested", "- a\n\n  - b\n\n- c\n"),
    (
        "mixed",
        "---\nk: v\n---\r\n# H\r\n\r\n- a\r\n\r\n- b\r\n\r\nend",
    ),
];

#[test]
fn rich_gate1_round_trip_extra_cases_with_caret_walk() {
    for (name, src) in GATE1_CASES {
        assert_round_trip_with_caret_walk(name, src);
    }
}

type Edit = fn(&mut Document, NodeId) -> bool;

/// The table of edits for gate 2. Each returns false when it does not
/// apply to the node (too short).
fn edit_table() -> Vec<(&'static str, Edit)> {
    fn len(d: &Document, id: NodeId) -> usize {
        d.node(id).unwrap().rich().unwrap().len()
    }
    fn boundary(d: &Document, id: NodeId, at: usize) -> usize {
        let t = d.node(id).unwrap().rich().unwrap().text();
        (0..=at.min(t.len()))
            .rev()
            .find(|&b| t.is_char_boundary(b))
            .unwrap()
    }
    vec![
        ("type at start", |d, id| {
            caret(d, id, 0);
            d.insert_text("X");
            true
        }),
        ("type in the middle", |d, id| {
            let at = boundary(d, id, len(d, id) / 2);
            caret(d, id, at);
            d.insert_text("X");
            true
        }),
        ("type at end", |d, id| {
            let at = len(d, id);
            caret(d, id, at);
            d.insert_text("!");
            true
        }),
        ("delete a char", |d, id| {
            // Keep the node non-empty: emptying it is a structural edit.
            if len(d, id) < 2 {
                return false;
            }
            let at = boundary(d, id, len(d, id) / 2).max(1);
            let at = if at == 0 { 1 } else { at };
            let from = boundary(d, id, at - 1);
            if from == at {
                return false;
            }
            caret(d, id, at);
            d.delete(Some(Pos {
                node: id,
                byte: from,
            }));
            true
        }),
        ("bold the first half", |d, id| {
            let at = boundary(d, id, len(d, id) / 2);
            if at == 0 {
                return false;
            }
            select(d, (id, 0), (id, at));
            d.toggle_mark(MarkKind::Bold);
            true
        }),
        ("italic the whole node", |d, id| {
            let at = len(d, id);
            if at == 0 {
                return false;
            }
            select(d, (id, 0), (id, at));
            d.toggle_mark(MarkKind::Italic);
            true
        }),
    ]
}

#[test]
fn rich_gate2_edit_locality_on_every_fixture_node() {
    let mut failures = Vec::new();
    let mut checked = 0;
    for path in fixtures() {
        let src = std::fs::read_to_string(&path).unwrap();
        let base = doc(&src);
        for (name, edit) in edit_table() {
            for i in 0..base.nodes().len() {
                if !base.nodes()[i].is_text() {
                    continue;
                }
                let mut d = doc(&src);
                let id = d.nodes()[i].id();
                if !edit(&mut d, id) {
                    continue;
                }
                checked += 1;
                let out = d.markdown();
                if out == src {
                    continue;
                }
                let lines = node_lines(&base, &src, i);
                let changed = changed_lines(&src, &out);
                if changed.start < lines.start || changed.end > lines.end {
                    failures.push(format!(
                        "{} node {i} {name}: changed lines {changed:?}, node lines {lines:?}",
                        path.display()
                    ));
                }
            }
        }
    }
    assert!(checked > 1000, "only {checked} edits");
    assert!(
        failures.is_empty(),
        "{} of {checked} edits left the node:\n{}",
        failures.len(),
        failures.join("\n")
    );
}

#[test]
fn rich_gate2_edits_reparse_to_the_model_on_every_fixture_node() {
    // Locality alone could hide a wrong file; the written file must also
    // parse back to the model. Edits that leave the node in the known
    // limit (`flanking_limited`: crossing spans; bold and italic touching
    // in a word; M2 ticket rmdv-wysiwyg-m2-flank) are counted, and only the
    // text of that leaf is not checked.
    let mut failures = Vec::new();
    let mut limited = Vec::new();
    for path in fixtures() {
        let src = std::fs::read_to_string(&path).unwrap();
        let base = doc(&src);
        for (name, edit) in edit_table() {
            for i in 0..base.nodes().len() {
                if !base.nodes()[i].is_text() {
                    continue;
                }
                let mut d = doc(&src);
                let id = d.nodes()[i].id();
                if !edit(&mut d, id) {
                    continue;
                }
                // In the known limit only the text of this leaf is not
                // checked; the block shape and every other leaf are.
                let skip = d
                    .node(id)
                    .and_then(|n| n.rich())
                    .is_some_and(flanking_limited)
                    .then(|| {
                        d.nodes()
                            .iter()
                            .filter(|n| {
                                !(n.role() == Some(Role::Paragraph)
                                    && !n.is_item()
                                    && n.rich().is_some_and(Rich::is_empty))
                            })
                            .position(|n| n.id() == id)
                    })
                    .flatten();
                if skip.is_some() {
                    limited.push(format!("{} node {i} {name}", path.display()));
                }
                let back = doc(&d.markdown());
                let (mut m, mut f) = (shape(&d), shape(&back));
                if let Some(k) = skip {
                    for s in [&mut m, &mut f] {
                        if let Some(leaf) = s.0.get_mut(k) {
                            leaf.2.clear();
                        }
                    }
                }
                if m != f {
                    let diff =
                        m.0.iter()
                            .zip(&f.0)
                            .find(|(a, b)| a != b)
                            .map(|(a, b)| format!("{a:?} vs {b:?}"))
                            .unwrap_or_else(|| format!("blocks {:?} vs {:?}", m.1, f.1));
                    failures.push(format!(
                        "{} node {i} {name}: {:?} -> {diff}",
                        path.display(),
                        base.nodes()[i].raw()
                    ));
                }
            }
        }
    }
    eprintln!(
        "rich_gate2 reparse: {} edits in the known limit:\n{}",
        limited.len(),
        limited.join("\n")
    );
    assert!(
        limited.len() <= 5,
        "{} edits in the known limit",
        limited.len()
    );
    assert!(
        failures.is_empty(),
        "{} edits:\n{}",
        failures.len(),
        failures.join("\n")
    );
}

#[test]
fn rich_gate2_punctuation_at_a_mark_edge_round_trips() {
    // Recheck F5: `**Note:**x` would not close.
    for (mark, inside, outside) in [
        (MarkKind::Bold, "Note:", "x"),
        (MarkKind::Italic, "(a)", "b"),
        (MarkKind::Strike, "end.", "next"),
        (MarkKind::Bold, "重要な内容。", "その後"),
    ] {
        let mut d = doc("");
        let id = d.nodes()[0].id();
        caret(&mut d, id, 0);
        type_str(&mut d, "a");
        d.toggle_mark(mark);
        type_str(&mut d, inside);
        d.toggle_mark(mark);
        type_str(&mut d, outside);
        let out = d.markdown();
        let back = doc(&out);
        assert_eq!(
            back.nodes()[0].rich(),
            d.nodes()[0].rich(),
            "{mark:?} {inside:?}: {out:?}"
        );
    }
}

/// Gate 4 finding: the reader reads CJK emphasis that CommonMark's flanking
/// refuses (`parser.rs` issue #6). The model must read it the same way, and
/// an edited node must be written so that both read it back.
#[test]
fn rich_gate4_cjk_emphasis_reads_as_in_the_reader() {
    let bold_of = |r: &Rich| -> String {
        r.runs()
            .filter(|(_, m)| m.bold)
            .map(|(range, _)| &r.text()[range])
            .collect()
    };
    let reader_bold = |src: &str| -> bool {
        let (blocks, _) = crate::parser::parse(src);
        format!("{blocks:?}").contains("Strong")
    };
    for (src, bold) in [
        (
            "這是**粗體中文（含全形括號）**後面的文字。\n",
            "粗體中文（含全形括號）",
        ),
        ("前面**「引號」**後面\n", "「引號」"),
        ("- **列表中的中文重點。**\n", "列表中的中文重點。"),
    ] {
        let mut d = doc(src);
        assert_eq!(d.markdown(), src, "open");
        let id = text_ids(&d)[0];
        let r = d.node(id).unwrap().rich().unwrap().clone();
        assert_eq!(bold_of(&r), bold, "{src:?}: {:?}", r.text());
        assert!(!r.text().contains('*'), "{src:?}: {:?}", r.text());
        // Edit the node: the written file reads back the same in both.
        let end = r.len();
        caret(&mut d, id, end);
        d.insert_text("X");
        let out = d.markdown();
        let back = doc(&out);
        assert_eq!(shape(&back), shape(&d), "{src:?} -> {out:?}");
        let rb = back.nodes()[0].rich().unwrap();
        let rm = d.node(id).unwrap().rich().unwrap();
        assert_eq!(bold_of(rb), bold_of(rm), "{out:?}");
        assert!(reader_bold(&out), "reader: {out:?}");
    }
}
