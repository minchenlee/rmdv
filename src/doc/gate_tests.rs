//! Gates 1 and 2 of the WYSIWYG spec (section 10) at the model layer.
//! Every test name starts with `rich_gate`. The app-layer versions live in
//! `app/gate_tests.rs`.

use super::tests::{
    caret, changed_lines, doc, fixtures, node_lines, select, shape, text_ids, type_str,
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
    (
        "m4 rich blocks",
        "# M4 Fixture\n\n```rust no_run\nfn main() {}\n```\n\n~~~python\nprint(1)\n~~~\n\n````markdown\n```nested```\n````\n\n- item one\n\n  ```sh\n  echo hi\n  ```\n\n```mermaid\ngraph TD\n  A --> B\n```\n\n```dot\ndigraph G { a -> b }\n```\n\n$$\n\\int_0^1 x^2 dx\n$$\n\n| Left | Center | Right | Plain |\n| :--- | :----: | ----: | ----- |\n| a\\|b | `x\\|y` | **z** | ok    |\n\n![Diagram](assets/d.png \"Title\")\n\n[![CI](https://example.com/ci.svg)](https://example.com)\n\n---\n",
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
/// apply to the node (wrong kind or too short).
fn edit_table() -> Vec<(&'static str, Edit)> {
    fn is_text(d: &Document, id: NodeId) -> bool {
        d.node(id).is_some_and(Node::is_text)
    }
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
            if !is_text(d, id) {
                return false;
            }
            caret(d, id, 0);
            d.insert_text("X");
            true
        }),
        ("type in the middle", |d, id| {
            if !is_text(d, id) {
                return false;
            }
            let at = boundary(d, id, len(d, id) / 2);
            caret(d, id, at);
            d.insert_text("X");
            true
        }),
        ("type at end", |d, id| {
            if !is_text(d, id) {
                return false;
            }
            let at = len(d, id);
            caret(d, id, at);
            d.insert_text("!");
            true
        }),
        ("delete a char", |d, id| {
            if !is_text(d, id) {
                return false;
            }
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
            if !is_text(d, id) {
                return false;
            }
            let at = boundary(d, id, len(d, id) / 2);
            if at == 0 {
                return false;
            }
            select(d, (id, 0), (id, at));
            d.toggle_mark(MarkKind::Bold);
            true
        }),
        ("italic the whole node", |d, id| {
            if !is_text(d, id) {
                return false;
            }
            let at = len(d, id);
            if at == 0 {
                return false;
            }
            select(d, (id, 0), (id, at));
            d.toggle_mark(MarkKind::Italic);
            true
        }),
        ("heading prefix", |d, id| {
            let Some(Role::Heading(level)) = d.node(id).and_then(|n| n.role()) else {
                return false;
            };
            let next = if level == 3 { "# " } else { "### " };
            caret(d, id, 0);
            for ch in next.chars() {
                let mut buf = [0u8; 4];
                d.insert_text(ch.encode_utf8(&mut buf));
            }
            true
        }),
        ("code edit text", |d, id| {
            let Some((_, text)) = d.node(id).and_then(|n| n.code()) else {
                return false;
            };
            let end = text.len();
            d.edit_block_text(id, end..end, "\nlet m4 = 1;").is_some()
        }),
        ("code set lang", |d, id| {
            let Some((lang, text)) = d.node(id).and_then(|n| n.code()) else {
                return false;
            };
            // Changing an indented code block to a named language fences it; if it
            // happens to be empty, skip.
            if text.is_empty() {
                return false;
            }
            let next = if lang == "rust" { "python" } else { "rust" };
            d.set_code_lang(id, next).is_some()
        }),
        ("diagram edit source", |d, id| {
            let Some((kind, source)) = d.node(id).and_then(|n| n.diagram()) else {
                return false;
            };
            let end = source.len();
            let extra = match kind {
                DiagramKind::Math => " + 1",
                DiagramKind::Mermaid | DiagramKind::Dot => "\n",
            };
            d.edit_block_text(id, end..end, extra).is_some()
        }),
        ("table edit cell", |d, id| {
            if d.node(id).and_then(|n| n.table()).is_none() {
                return false;
            }
            d.edit_cell(id, CellPos { row: 0, col: 0 }, 0..0, "M4_")
                .is_some()
        }),
        ("table insert row", |d, id| {
            if d.node(id).and_then(|n| n.table()).is_none() {
                return false;
            }
            d.insert_row(id, 1).is_some()
        }),
        ("table insert col", |d, id| {
            if d.node(id).and_then(|n| n.table()).is_none() {
                return false;
            }
            d.insert_col(id, 1).is_some()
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

fn rich_node_summary(n: &Node) -> String {
    match n.kind() {
        Kind::Text { role, rich } => format!("Text({role:?}, {:?})", rich.text()),
        Kind::Code { lang, text } => format!("Code({lang:?}, {text:?})"),
        Kind::Diagram { kind, source } => format!("Diagram({kind:?}, {source:?})"),
        Kind::Table(t) => {
            let head: Vec<&str> = t.head.iter().map(Rich::text).collect();
            let rows: Vec<Vec<&str>> = t
                .rows
                .iter()
                .map(|r| r.iter().map(Rich::text).collect())
                .collect();
            format!("Table({:?}, {head:?}, {rows:?})", t.align)
        }
        Kind::Image {
            url,
            alt,
            title,
            link,
        } => format!("Image({url:?}, {alt:?}, {title:?}, {link:?})"),
        Kind::Rule => String::from("Rule"),
        Kind::Opaque => String::from("Opaque"),
    }
}

#[test]
fn rich_gate2_edits_reparse_to_the_model_on_every_fixture_node() {
    // Locality alone could hide a wrong file; the written file must also
    // parse back to the model.
    let mut failures = Vec::new();
    for path in fixtures() {
        let src = std::fs::read_to_string(&path).unwrap();
        let base = doc(&src);
        for (name, edit) in edit_table() {
            for i in 0..base.nodes().len() {
                let mut d = doc(&src);
                let id = d.nodes()[i].id();
                if !edit(&mut d, id) {
                    continue;
                }
                let back = doc(&d.markdown());
                let (m, f) = (shape(&d), shape(&back));
                let summaries_eq = d.nodes().len() == back.nodes().len()
                    && d.nodes()
                        .iter()
                        .zip(back.nodes())
                        .all(|(a, b)| rich_node_summary(a) == rich_node_summary(b));
                if m != f || !summaries_eq {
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
        ("成長 **12%**，主要來自企業方案。\n", "12%"),
        ("進度**100%**完成\n", "100%"),
        ("執行**`cargo build`**指令\n", "cargo build"),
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
