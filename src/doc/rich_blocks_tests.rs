//! M4 rich block doc-layer tests (parsing, serialization, editing, undo/redo,
//! asset path resolution, D10 Opaque re-parse). Every test starts with
//! `rich_blocks_doc_`.

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use super::tests::doc;
use super::*;

#[test]
fn rich_blocks_doc_parses_all_m4_kinds_and_opaque_fallbacks() {
    let src = "\
```rust no_run
fn main() {}
```

~~~python
print(1)
~~~

```mermaid
graph LR
  A --> B
```

```dot
digraph G { a -> b }
```

$$
E = mc^2
$$

| Name | Age |
| :--- | --: |
| Ada  | 36  |

![Alt](assets/pic.png \"Cap\")

[![Badge](https://img.shields.io/a.svg)](https://example.com)

---

Inline ![icon](a.png) in text.

<div>html</div>
";
    let d = doc(src);
    let nodes = d.nodes();

    assert_eq!(
        nodes[0].code(),
        Some(("rust no_run", "fn main() {}")),
        "fenced rust code block"
    );
    assert_eq!(nodes[1].code(), Some(("python", "print(1)")));
    assert_eq!(
        nodes[2].diagram(),
        Some((DiagramKind::Mermaid, "graph LR\n  A --> B"))
    );
    assert_eq!(
        nodes[3].diagram(),
        Some((DiagramKind::Dot, "digraph G { a -> b }"))
    );
    assert_eq!(
        nodes[4].diagram(),
        Some((DiagramKind::Math, "\nE = mc^2\n"))
    );

    let tbl = nodes[5].table().expect("table kind");
    assert_eq!(tbl.align, vec![Alignment::Left, Alignment::Right]);
    assert_eq!(tbl.head[0].text(), "Name");
    assert_eq!(tbl.rows[0][1].text(), "36");

    assert_eq!(
        nodes[6].image(),
        Some(("assets/pic.png", "Alt", "Cap", None))
    );
    assert_eq!(
        nodes[7].image(),
        Some((
            "https://img.shields.io/a.svg",
            "Badge",
            "",
            Some("https://example.com")
        ))
    );
    assert!(nodes[8].is_rule());
    assert!(
        nodes[9].is_opaque(),
        "inline image mixed with text stays Opaque"
    );
    assert!(nodes[10].is_opaque(), "raw HTML block stays Opaque");
    assert_eq!(d.markdown(), src);
}

#[test]
fn rich_blocks_doc_code_edit_lang_indent_exit_unwrap_and_fence_lengthen() {
    let src = "~~~~rust\nlet x = 1;\n~~~~\n";
    let mut d = doc(src);
    let id = d.nodes()[0].id();

    // Preserves tilde fence and length 4 when language changes or text edited.
    assert!(d.set_code_lang(id, "python").is_some());
    assert_eq!(d.markdown(), "~~~~python\nlet x = 1;\n~~~~\n");

    // Typing `~~~~` inside code body auto-lengthens fence to 5 tildes.
    assert!(d.edit_block_text(id, 10..10, "\n~~~~").is_some());
    assert_eq!(d.markdown(), "~~~~~python\nlet x = 1;\n~~~~\n~~~~~\n");

    // 1x undo restores previous code state and pre-edit fence.
    assert!(d.undo().is_some());
    assert_eq!(d.markdown(), "~~~~python\nlet x = 1;\n~~~~\n");

    // Tab / Shift-Tab indentation.
    assert!(d.indent_code_lines(id, 0..0, Dir::Right).is_some());
    assert_eq!(d.nodes()[0].code().unwrap().1, "    let x = 1;");
    assert!(d.indent_code_lines(id, 0..4, Dir::Left).is_some());
    assert_eq!(d.nodes()[0].code().unwrap().1, "let x = 1;");

    // No input rules / escaping inside code blocks (`# `, `**bold**`, `<tag>`).
    assert!(d.edit_block_text(id, 0..10, "# **a** <x>").is_some());
    assert_eq!(d.markdown(), "~~~~python\n# **a** <x>\n~~~~\n");

    // Double-Enter exit drops extra trailing blank line cleanly.
    assert!(d.edit_block_text(id, 11..11, "\n").is_some());
    assert!(d.exit_code_block(id, true).is_some());
    assert_eq!(d.nodes().len(), 2);
    assert_eq!(d.nodes()[0].code().unwrap().1, "# **a** <x>");
    assert!(d.nodes()[1].is_text());
    assert!(d.undo().is_some());
    assert_eq!(d.nodes().len(), 1);

    // Backspace on empty code block turns it into an empty paragraph.
    let len = d.nodes()[0].code().unwrap().1.len();
    assert!(d.edit_block_text(id, 0..len, "").is_some());
    assert!(d.unwrap_code_to_paragraph(id).is_some());
    assert_eq!(d.nodes()[0].role(), Some(Role::Paragraph));
}

#[test]
fn rich_blocks_doc_table_partial_writeback_marks_and_rows_cols() {
    let src = "\
| Col A   |   Col B |
| :------ | ------: |
| one     |       2 |
| a \\| b |       4 |
";
    let mut d = doc(src);
    let id = d.nodes()[0].id();

    // Edit cell (row 1, col 0) only: header, alignment row, and body row 2 must keep original formatting.
    assert!(d
        .edit_cell(id, CellPos { row: 1, col: 0 }, 0..3, "a|b")
        .is_some());
    assert_eq!(
        d.markdown(),
        "| Col A   |   Col B |\n| :------ | ------: |\n| a\\|b |       2 |\n| a \\| b |       4 |\n"
    );

    // Formatting inside table cell works via TableSelection + toggle_mark.
    d.set_table_selection(Some(TableSelection {
        node: id,
        cell: CellPos { row: 1, col: 0 },
        anchor: 0,
        head: 3,
    }));
    assert!(d.toggle_mark(MarkKind::Bold).is_some());
    assert!(d.markdown().contains("**a\\|b**"));

    // Undo restores non-bold, then restores `"one"`.
    assert!(d.undo().is_some());
    assert!(d.undo().is_some());
    assert_eq!(d.markdown(), src);

    // Insert row keeps delimiter line untouched; insert/delete col rewrites delimiter line.
    assert!(d.insert_row(id, 2).is_some());
    assert_eq!(d.nodes()[0].table().unwrap().rows.len(), 3);
    assert!(d.markdown().contains("| :------ | ------: |"));

    assert!(d.insert_col(id, 2).is_some());
    assert_eq!(d.nodes()[0].table().unwrap().cols(), 3);
    assert!(d.delete_col(id, 2).is_some());
    assert_eq!(d.nodes()[0].table().unwrap().cols(), 2);
}

#[test]
fn rich_blocks_doc_diagram_math_and_opaque_replace_with_source() {
    let mut d = doc("$$\nx^2\n$$\n\n<div>old</div>\n");
    let math_id = d.nodes()[0].id();
    let html_id = d.nodes()[1].id();

    assert!(d.edit_block_text(math_id, 1..4, "y^3").is_some());
    assert!(d.markdown().contains("y^3"));
    assert!(d.undo().is_some());
    assert_eq!(d.markdown(), "$$\nx^2\n$$\n\n<div>old</div>\n");

    // D10 Opaque source replacement re-parses into model nodes cleanly.
    assert!(d
        .replace_with_source(html_id, "# Parsed\n\nParagraph\n")
        .is_some());
    assert_eq!(d.nodes()[1].role(), Some(Role::Heading(1)));
    assert_eq!(d.nodes()[2].role(), Some(Role::Paragraph));
    assert!(d.undo().is_some());
    assert!(d.nodes()[1].is_opaque());
    assert_eq!(d.markdown(), "$$\nx^2\n$$\n\n<div>old</div>\n");
}

#[test]
fn rich_blocks_doc_image_insert_and_pure_asset_paths() {
    assert!(is_supported_image_ext(Path::new("a.PNG")));
    assert!(is_supported_image_ext(Path::new("a.jpeg")));
    assert!(is_supported_image_ext(Path::new("a.svg")));
    assert!(!is_supported_image_ext(Path::new("a.md")));

    let doc_path = Path::new("/vault/notes/doc.md");
    let ts = ImageTimestamp {
        year: 2026,
        month: 11,
        day: 17,
        hour: 15,
        minute: 30,
        second: 42,
    };
    let mut taken = HashSet::new();
    taken.insert(PathBuf::from(
        "/vault/notes/assets/image-20261117-153042.png",
    ));
    let (disk, rel) = pasted_image_asset(doc_path, ts, |p| taken.contains(p)).expect("asset");
    assert_eq!(
        disk,
        PathBuf::from("/vault/notes/assets/image-20261117-153042-2.png")
    );
    assert_eq!(rel, "assets/image-20261117-153042-2.png");

    let inside = linked_file_asset(doc_path, Path::new("/vault/notes/sub/shot.webp"), |_| false)
        .expect("inside tree");
    assert_eq!(
        inside,
        LinkedFile {
            url: "sub/shot.webp".to_string(),
            copy_to: None,
        }
    );

    let outside =
        linked_file_asset(doc_path, Path::new("/tmp/photo.jpg"), |_| false).expect("outside");
    assert_eq!(
        outside,
        LinkedFile {
            url: "assets/photo.jpg".to_string(),
            copy_to: Some(PathBuf::from("/vault/notes/assets/photo.jpg")),
        }
    );

    let mut d = doc("hello\n");
    let id = d.nodes()[0].id();
    assert!(d
        .insert_image(Some(Pos { node: id, byte: 5 }), &rel, "")
        .is_some());
    assert_eq!(
        d.markdown(),
        "hello\n\n![](assets/image-20261117-153042-2.png)\n"
    );
    assert!(d.undo().is_some());
    assert_eq!(d.markdown(), "hello\n");
}

#[test]
fn rich_blocks_doc_table_row_col_delete_edge_cases_and_links() {
    let src = "| A | B |\n| - | - |\n| 1 | 2 |\n";
    let mut d = doc(src);
    let id = d.nodes()[0].id();

    // Inline code with pipe inside cell escapes `|` as `\|` and round-trips.
    d.set_table_selection(Some(TableSelection::caret(
        id,
        CellPos { row: 1, col: 0 },
        1,
    )));
    assert!(d
        .edit_cell(id, CellPos { row: 1, col: 0 }, 0..1, "x|y")
        .is_some());
    d.set_table_selection(Some(TableSelection {
        node: id,
        cell: CellPos { row: 1, col: 0 },
        anchor: 0,
        head: 3,
    }));
    assert_eq!(d.selected_text().as_deref(), Some("x|y"));
    assert!(d.toggle_mark(MarkKind::Code).is_some());
    assert_eq!(d.markdown(), "| A | B |\n| - | - |\n| `x\\|y` | 2 |\n");
    assert_eq!(
        doc(&d.markdown()).nodes()[0].table().unwrap().rows[0][0].text(),
        "x|y"
    );

    // Link insert / update / remove inside table cell.
    d.set_table_selection(Some(TableSelection::caret(
        id,
        CellPos { row: 1, col: 1 },
        1,
    )));
    assert!(d.insert_link(" doc", "https://example.com").is_some());
    assert!(d.markdown().contains("2[ doc](https://example.com)"));
    d.set_table_selection(Some(TableSelection::caret(
        id,
        CellPos { row: 1, col: 1 },
        3,
    )));
    assert!(d.remove_link().is_some());
    assert!(!d.markdown().contains("https://example.com"));

    // Deleting row 0 promotes body row 0 to header; deleting the last row removes the table.
    assert!(d.delete_row(id, 0).is_some());
    assert_eq!(d.nodes()[0].table().unwrap().rows.len(), 0);
    assert!(d.delete_row(id, 0).is_some());
    assert!(d.nodes()[0].is_text());

    assert!(d.undo().is_some());
    assert!(d.nodes()[0].table().is_some());
    assert!(d.delete_table(id).is_some());
    assert!(d.nodes()[0].is_text());
}

#[test]
fn rich_blocks_doc_containers_and_fixture_locality() {
    use super::tests::{changed_lines, node_lines};

    let src = "\
- list item

  ````rust no_run
  let s = \"```\";
  ````

- second item

> ```graphviz
> digraph G { x -> y }
> ```

> | H1 | H2 |
> | :- | -: |
> | c1 | c2 |
";
    let base = doc(src);
    assert_eq!(base.markdown(), src);
    assert!(base.nodes()[1].is_item());
    assert_eq!(
        base.nodes()[1].code(),
        Some(("rust no_run", "let s = \"```\";"))
    );
    assert_eq!(
        base.nodes()[3].diagram(),
        Some((DiagramKind::Dot, "digraph G { x -> y }"))
    );

    // Edit code block in list item: only its lines change; siblings stay clean.
    let mut d1 = doc(src);
    let code_id = d1.nodes()[1].id();
    assert!(d1.edit_block_text(code_id, 0..0, "// top\n").is_some());
    assert!(!d1.nodes()[0].dirty());
    assert!(d1.nodes()[1].dirty());
    assert!(!d1.nodes()[2].dirty());
    let lines1 = node_lines(&base, src, 1);
    let ch1 = changed_lines(src, &d1.markdown());
    assert!(ch1.start >= lines1.start && ch1.end <= lines1.end);
    assert_eq!(
        doc(&d1.markdown()).nodes()[1].code(),
        Some(("rust no_run", "// top\nlet s = \"```\";"))
    );

    // Edit graphviz diagram inside quote: preserves `graphviz` fence info string and quote prefix.
    let mut d2 = doc(src);
    let dot_id = d2.nodes()[3].id();
    assert!(d2
        .edit_block_text(dot_id, 0..20, "digraph H { a -> b }")
        .is_some());
    assert!(d2
        .markdown()
        .contains("> ```graphviz\n> digraph H { a -> b }\n> ```\n"));

    // Edit quoted table cell: preserves quote prefix and untouched rows.
    let mut d3 = doc(src);
    let tbl_id = d3.nodes()[4].id();
    assert!(d3
        .edit_cell(tbl_id, CellPos { row: 1, col: 0 }, 0..2, "new")
        .is_some());
    assert!(d3
        .markdown()
        .contains("> | H1 | H2 |\n> | :- | -: |\n> | new | c2 |\n"));
}

#[test]
fn rich_blocks_doc_random_edits_reparse_and_preserve_locality() {
    struct Rng(u64);
    impl Rng {
        fn next(&mut self) -> usize {
            self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1);
            (self.0 >> 32) as usize
        }
    }

    fn summary(d: &Document) -> Vec<(usize, String)> {
        d.nodes()
            .iter()
            .filter(|n| {
                !(n.role() == Some(Role::Paragraph)
                    && !n.is_item()
                    && n.rich().is_some_and(Rich::is_empty))
            })
            .map(|n| {
                let s = match n.kind() {
                    Kind::Text { role, rich } => format!("T:{role:?}:{}", rich.text()),
                    Kind::Code { lang, text } => format!("C:{lang}:{text}"),
                    Kind::Diagram { kind, source } => format!("D:{kind:?}:{source}"),
                    Kind::Table(t) => {
                        let h: Vec<&str> = t.head.iter().map(Rich::text).collect();
                        let r: Vec<Vec<&str>> = t
                            .rows
                            .iter()
                            .map(|row| row.iter().map(Rich::text).collect())
                            .collect();
                        format!("Tbl:{:?}:{h:?}:{r:?}", t.align)
                    }
                    Kind::Image {
                        url,
                        alt,
                        title,
                        link,
                    } => format!("Img:{url}:{alt}:{title}:{link:?}"),
                    Kind::Rule => String::from("Rule"),
                    Kind::Opaque => format!("Op:{}", n.raw()),
                };
                (n.list_depth(), s)
            })
            .collect()
    }

    let seed_doc = "\
# Intro

```rust
let a = 1;
```

~~~ts
const b = 2;
~~~

```mermaid
graph LR
  A --> B
```

$$
x + y = z
$$

| K | V |
| :- | -: |
| a | 1 |
| b | 2 |

![pic](assets/a.png \"title\")

---

- [ ] ![t](u.png)

> $$
> q
> $$

sep

> | Q | R |
> | - | - |
> | 5 | 6 |

sep

- | A | B |
  | - | - |
  | 1 | 2 |

sep

- item

  | C | D |
  | :- | - |
  | 3 | 4 |
";
    let tables = doc(seed_doc)
        .nodes()
        .iter()
        .filter(|n| matches!(n.kind(), Kind::Table(_)))
        .count();
    assert_eq!(
        tables, 4,
        "every seed table (top, quote, item first leaf, item later leaf) parses as a table"
    );
    let mut rng = Rng(0x2026_1117_0409);
    let langs = ["", "rust", "python", "ts no_run", "c"];
    let snippets = ["foo", "bar | baz", "```", "~~~", "x_1", "中文"];

    // Structural ops (rows/cols) that changed each seed table, by table
    // order, and successful delete_row(0) calls: the run must reach them.
    let mut struct_ops = [0usize; 4];
    let mut del_head = 0usize;
    for _round in 0..60 {
        let mut d = doc(seed_doc);
        let table_ids: Vec<_> = d
            .nodes()
            .iter()
            .filter(|n| matches!(n.kind(), Kind::Table(_)))
            .map(|n| n.id())
            .collect();
        for _step in 0..16 {
            let before_md = d.markdown();
            let count = d.nodes().len();
            let idx = rng.next() % count;
            let id = d.nodes()[idx].id();
            let kind = d.nodes()[idx].kind().clone();
            let did = match kind {
                Kind::Code { text, .. } => match rng.next() % 3 {
                    0 => {
                        let s = snippets[rng.next() % snippets.len()];
                        let at = if text.is_empty() { 0 } else { text.len() };
                        d.edit_block_text(id, at..at, &format!("\n{s}")).is_some()
                    }
                    1 => d
                        .set_code_lang(id, langs[rng.next() % langs.len()])
                        .is_some(),
                    _ => {
                        let dir = if rng.next().is_multiple_of(2) {
                            Dir::Right
                        } else {
                            Dir::Left
                        };
                        d.indent_code_lines(id, 0..text.len(), dir).is_some()
                    }
                },
                Kind::Diagram { kind, source } => {
                    let end = source.len();
                    let math = [
                        " + 1", "\n- x", "\n# h", "\n> q", "\n1. n", "\n===", "\n---", "\n\n",
                        "$$", "\n| a |", "\n<div>", "\n```",
                    ];
                    let extra = match kind {
                        DiagramKind::Math => math[rng.next() % math.len()],
                        DiagramKind::Mermaid | DiagramKind::Dot => "\n  B --> C",
                    };
                    let at = if kind == DiagramKind::Math && source.ends_with('\n') {
                        end - 1
                    } else {
                        end
                    };
                    d.edit_block_text(id, at..at, extra).is_some()
                }
                Kind::Table(t) => {
                    let op = rng.next() % 6;
                    let ok = match op {
                        0 => {
                            let r = rng.next() % t.row_count();
                            let c = rng.next() % t.cols();
                            let s = snippets[rng.next() % snippets.len()];
                            d.edit_cell(id, CellPos { row: r, col: c }, 0..0, s)
                                .is_some()
                        }
                        1 => d.insert_row(id, rng.next() % (t.row_count() + 1)).is_some(),
                        2 if t.rows.len() > 1 => {
                            d.delete_row(id, 1 + (rng.next() % t.rows.len())).is_some()
                        }
                        3 if t.cols() < 5 => {
                            d.insert_col(id, rng.next() % (t.cols() + 1)).is_some()
                        }
                        4 if t.cols() > 2 => d.delete_col(id, rng.next() % t.cols()).is_some(),
                        5 if !t.rows.is_empty() => d.delete_row(id, 0).is_some(),
                        _ => false,
                    };
                    if ok && op > 0 {
                        if let Some(k) = table_ids.iter().position(|x| *x == id) {
                            struct_ops[k] += 1;
                        }
                        if op == 5 {
                            del_head += 1;
                        }
                    }
                    ok
                }
                Kind::Image { .. } => {
                    let alts = ["alt2", "*a* `c`", "&copy; <b>", "_x_ [y]"];
                    let alt = alts[rng.next() % alts.len()];
                    d.set_image(id, "assets/b.png", alt, "t2", Some("https://x.io"))
                        .is_some()
                }
                _ => false,
            };
            if !did {
                continue;
            }
            let out = d.markdown();
            let back = doc(&out);
            assert_eq!(summary(&d), summary(&back), "reparse mismatch on:\n{out}");
            assert!(d.undo().is_some());
            assert_eq!(d.markdown(), before_md);
            assert!(d.redo().is_some());
            assert_eq!(d.markdown(), out);
        }
    }
    for (k, n) in struct_ops.iter().enumerate() {
        assert!(
            *n > 0,
            "seed table {k} never got a row/col op: {struct_ops:?}"
        );
    }
    assert!(del_head > 0, "delete_row(0) never succeeded");
}

#[test]
fn rich_blocks_doc_table_in_container_keeps_other_lines_byte_for_byte() {
    // The odd spacing in the first body row is what a rewrite would
    // normalize: it must survive an edit of the second body row.
    let cases = [
        "> | Q | R |\n> |-|--|\n> |  5 |   6|\n> | 7 | 8 |\n",
        "- | A | B |\n  |-|--|\n  |  1 |   2|\n  | 3 | 4 |\n",
        "- item\n\n  | C | D |\n  |:-|--|\n  |  1 |   2|\n  | 3 | 4 |\n",
    ];
    for src in cases {
        let mut d = doc(src);
        assert_eq!(d.markdown(), src);
        let i = first_with(&d, |n| matches!(n.kind(), Kind::Table(_)));
        let id = d.nodes()[i].id();
        assert!(
            d.edit_cell(id, CellPos { row: 2, col: 0 }, 0..0, "z")
                .is_some(),
            "{src:?}"
        );
        let out = d.markdown();
        let (a, b): (Vec<&str>, Vec<&str>) = (src.lines().collect(), out.lines().collect());
        assert_eq!(a.len(), b.len(), "{out:?}");
        let changed: Vec<usize> = (0..a.len()).filter(|&k| a[k] != b[k]).collect();
        assert_eq!(
            changed,
            vec![a.len() - 1],
            "only the edited row changes: {out:?}"
        );
        assert!(b[a.len() - 1].contains("| z"), "{out:?}");
    }
}

// ---- M4 WP9 review round 1 ----

fn first_with(d: &Document, f: impl Fn(&Node) -> bool) -> usize {
    d.nodes()
        .iter()
        .position(f)
        .unwrap_or_else(|| panic!("no matching node in {:?}", d.markdown()))
}

#[test]
fn rich_blocks_doc_task_item_image_and_math_keep_task_box() {
    let cases = [
        ("- [ ] ![a](u)\n", "- [ ] ![a](u2)\n"),
        ("- [ ] ![a](u)\n\n- [x] b\n", "- [ ] ![a](u2)\n\n- [x] b\n"),
        ("- [x] $$x$$\n", "- [x] $$x+1$$\n"),
        ("- [ ] a\n\n- [x] $$x$$\n", "- [ ] a\n\n- [x] $$x+1$$\n"),
    ];
    for (src, want) in cases {
        let mut d = doc(src);
        let i = first_with(&d, |n| n.image().is_some() || n.diagram().is_some());
        assert!(
            d.nodes()[i].task().is_some(),
            "task box lost on parse: {src:?}"
        );
        assert_eq!(d.markdown(), src);
        let id = d.nodes()[i].id();
        let changed = if d.nodes()[i].image().is_some() {
            d.set_image(id, "u2", "a", "", None)
        } else {
            let len = d.nodes()[i].diagram().unwrap().1.len();
            d.edit_block_text(id, len..len, "+1")
        };
        assert!(changed.is_some(), "{src:?}");
        assert_eq!(d.markdown(), want, "{src:?}");
        let back = doc(want);
        assert_eq!(back.nodes()[i].task(), d.nodes()[i].task(), "{want:?}");
    }
}

#[test]
fn rich_blocks_doc_replace_with_source_keeps_line_end_and_blank_line() {
    for (src, source, want) in [
        (
            "<div>x</div>\n\nNext\n",
            "<div>y</div>",
            "<div>y</div>\n\nNext\n",
        ),
        (
            "<div>x</div>\r\n\r\nNext\r\n",
            "<div>y</div>",
            "<div>y</div>\r\n\r\nNext\r\n",
        ),
        ("<div>x</div>\n\nNext\n", "para", "para\n\nNext\n"),
        ("A\n\n<div>x</div>\n", "<div>y</div>", "A\n\n<div>y</div>\n"),
        ("A\n\n<div>x</div>", "<div>y</div>", "A\n\n<div>y</div>"),
    ] {
        let mut d = doc(src);
        let i = first_with(&d, Node::is_opaque);
        let id = d.nodes()[i].id();
        assert!(d.replace_with_source(id, source).is_some(), "{src:?}");
        assert_eq!(d.markdown(), want, "{src:?} <- {source:?}");
        assert!(d.undo().is_some());
        assert_eq!(d.markdown(), src);
    }
}

#[test]
fn rich_blocks_doc_replace_with_source_never_reads_frontmatter() {
    let mut d = doc("Para\n\n<div>x</div>\n");
    let id = d.nodes()[1].id();
    assert!(d.replace_with_source(id, "---\nk: v\n---\npara").is_some());
    // A rule, a setext heading and a paragraph (`build` may put blank
    // lines between new blocks), never frontmatter.
    assert_eq!(d.prefix(), "");
    let back = doc(&d.markdown());
    assert_eq!(back.prefix(), "");
    let kinds: Vec<_> = back
        .nodes()
        .iter()
        .map(|n| {
            (
                n.kind() == &Kind::Rule,
                n.role(),
                n.rich().map(|r| r.text().to_string()),
            )
        })
        .collect();
    assert_eq!(
        kinds,
        vec![
            (false, Some(Role::Paragraph), Some("Para".to_string())),
            (true, None, None),
            (false, Some(Role::Heading(2)), Some("k: v".to_string())),
            (false, Some(Role::Paragraph), Some("para".to_string())),
        ],
        "{:?}",
        d.markdown()
    );

    let mut d = doc("Para\n\n<div>x</div>\n");
    let id = d.nodes()[1].id();
    assert!(d.replace_with_source(id, "\n\n<div>y</div>").is_some());
    assert_eq!(d.markdown(), "Para\n\n\n\n<div>y</div>\n");
    assert!(d.undo().is_some());
    assert_eq!(d.markdown(), "Para\n\n<div>x</div>\n");
}

#[test]
fn rich_blocks_doc_math_edits_reparse_to_the_same_math() {
    // Line starts that read as block syntax must stay inside the math.
    let must_accept = [
        "\n- x", "\n# x", "\n> x", "\n1. x", "\n===", "\n---", "\n+ y", "\n* z",
    ];
    let maybe = [
        "\n\n", "\n  \n", "$$", "\n    z", "\n| a |", "\\", "$", "\n```", "\n<div>",
    ];
    for base in [
        "$$\nx\n$$\n",
        "- a\n\n  $$\n  x\n  $$\n",
        "> $$\n> x\n> $$\n",
        "Intro\n\n$$x$$\n\nOutro\n",
    ] {
        for (ins, required) in must_accept
            .iter()
            .map(|s| (*s, true))
            .chain(maybe.iter().map(|s| (*s, false)))
        {
            let mut d = doc(base);
            let i = first_with(&d, |n| n.diagram().is_some());
            let id = d.nodes()[i].id();
            let source = d.nodes()[i].diagram().unwrap().1.to_string();
            let at = source.find('x').unwrap() + 1;
            let r = d.edit_block_text(id, at..at, ins);
            if r.is_none() {
                assert!(!required, "rejected {ins:?} in {base:?}");
                assert_eq!(d.markdown(), base);
                continue;
            }
            let out = d.markdown();
            let back = doc(&out);
            assert_eq!(back.nodes().len(), d.nodes().len(), "{ins:?} -> {out:?}");
            assert_eq!(
                back.nodes()[i].diagram(),
                d.nodes()[i].diagram(),
                "{ins:?} -> {out:?}"
            );
        }
    }
}

#[test]
fn rich_blocks_doc_image_alt_escapes_round_trip() {
    let d = doc("![\\*a\\* \\`c\\`](u)\n");
    assert_eq!(d.nodes()[0].image().unwrap().1, "*a* `c`");
    let mut d = doc("![x](u)\n");
    let id = d.nodes()[0].id();
    for (k, alt) in [
        "*a* `c`", "&copy;", "_x_", "<b>", "a\\b", "[x]", "!#~|$", "&#32;", "a  b", "1. x",
    ]
    .into_iter()
    .enumerate()
    {
        let url = format!("u{k}");
        assert!(d.set_image(id, &url, alt, "", None).is_some());
        let out = d.markdown();
        let back = doc(&out);
        assert_eq!(
            back.nodes()[0].image(),
            Some((url.as_str(), alt, "", None)),
            "{out:?}"
        );
    }
}

#[test]
fn rich_blocks_doc_empty_code_backspace_and_exit_stay_in_item() {
    let src = "- a\n\n  ```\n  ```\n- b\n";
    let mut d = doc(src);
    let i = first_with(&d, |n| n.code().is_some());
    let path = d.nodes()[i].path().to_vec();
    let id = d.nodes()[i].id();
    d.set_selection(Some(Selection::caret(Pos { node: id, byte: 0 })));
    assert!(d.delete(None).is_some());
    assert_eq!(d.nodes()[i].path(), &path[..], "paragraph left the item");
    // Before typing, the file is still one list.
    let mid = doc(&d.markdown());
    let list = mid.nodes()[0].path().first();
    assert!(
        list.is_some() && mid.nodes().iter().all(|n| n.path().first() == list),
        "{:?}",
        d.markdown()
    );
    assert!(d.insert_text("x").is_some());
    let back = doc(&d.markdown());
    assert_eq!(back.nodes().len(), 3, "{:?}", d.markdown());
    assert_eq!(
        back.nodes()[1].path(),
        back.nodes()[0].path(),
        "{:?}",
        d.markdown()
    );
    assert_eq!(back.nodes()[1].rich().unwrap().text(), "x");
    assert_eq!(
        back.nodes()[2].path()[0],
        back.nodes()[0].path()[0],
        "one list"
    );

    let src = "- a\n\n  ```\n  x\n  ```\n- b\n";
    let mut d = doc(src);
    let i = first_with(&d, |n| n.code().is_some());
    let path = d.nodes()[i].path().to_vec();
    let id = d.nodes()[i].id();
    assert!(d.exit_code_block(id, false).is_some());
    assert_eq!(d.nodes()[i + 1].path(), &path[..], "exit left the item");
    assert!(d.insert_text("y").is_some());
    let back = doc(&d.markdown());
    assert_eq!(back.nodes().len(), 4, "{:?}", d.markdown());
    assert_eq!(
        back.nodes()[2].path(),
        back.nodes()[0].path(),
        "{:?}",
        d.markdown()
    );
    assert_eq!(back.nodes()[2].rich().unwrap().text(), "y");
    assert_eq!(
        back.nodes()[3].path()[0],
        back.nodes()[0].path()[0],
        "one list"
    );
}

#[test]
fn rich_blocks_doc_ragged_table_delete_header_and_extra_cells() {
    let mut d = doc("| a | b |\n|---|---|\n| c |\n");
    let id = d.nodes()[0].id();
    assert!(d.delete_row(id, 0).is_some());
    let out = d.markdown();
    let back = doc(&out);
    let t = back.nodes()[0]
        .table()
        .unwrap_or_else(|| panic!("not a table: {out:?}"));
    assert_eq!(t.cols(), 2, "{out:?}");
    assert_eq!(t.head[0].text(), "c");
    assert!(t.rows.is_empty());

    // A row with more cells than the header: editing must not drop text.
    let src = "| a | b |\n|---|---|\n| c | d | e |\n";
    let mut d = doc(src);
    let id = d.nodes()[0].id();
    if d.nodes()[0].table().is_some() {
        let _ = d.edit_cell(id, CellPos { row: 1, col: 0 }, 0..1, "C");
        let _ = d.insert_col(id, 0);
        let _ = d.delete_row(id, 0);
    }
    assert!(d.markdown().contains('e'), "{:?}", d.markdown());
}

#[test]
fn rich_blocks_doc_table_edit_keeps_other_rows_byte_for_byte() {
    for src in [
        "> | a | b |\n>|---|---|\n> | c | d |\n>| e | f |\n",
        "| a | b |\r\n|---|---|\n| c | d |\r\n| e | f |\n",
        "- x\n\n  | a | b |\n  |---|---|\n  | c | d |\n   | e | f |\n",
    ] {
        let mut d = doc(src);
        let i = first_with(&d, |n| n.table().is_some());
        let id = d.nodes()[i].id();
        assert!(d
            .edit_cell(id, CellPos { row: 1, col: 0 }, 0..1, "C")
            .is_some());
        let out = d.markdown();
        let old: Vec<&str> = src.split_inclusive('\n').collect();
        let new: Vec<&str> = out.split_inclusive('\n').collect();
        assert_eq!(old.len(), new.len(), "{out:?}");
        let row = old.iter().position(|l| l.contains("| c |")).unwrap();
        for (k, (a, b)) in old.iter().zip(&new).enumerate() {
            if k != row {
                assert_eq!(a, b, "line {k} changed: {out:?}");
            }
        }
        assert!(new[row].contains("C"), "{out:?}");
        let back = doc(&out);
        assert_eq!(back.nodes()[i].table().unwrap().rows[0][0].text(), "C");
    }
}

#[test]
fn rich_blocks_doc_table_cell_link_url_pipe_is_escaped() {
    let mut d = doc("| a | b |\n|---|---|\n| x | y |\n");
    let id = d.nodes()[0].id();
    d.set_table_selection(Some(TableSelection {
        node: id,
        cell: CellPos { row: 1, col: 0 },
        anchor: 0,
        head: 1,
    }));
    assert!(d.set_link("a|b").is_some());
    let out = d.markdown();
    let back = doc(&out);
    let t = back.nodes()[0].table().unwrap_or_else(|| panic!("{out:?}"));
    assert_eq!(t.rows[0].len(), 2, "{out:?}");
    assert_eq!(t.rows[0][1].text(), "y", "{out:?}");
    let link = t.rows[0][0].runs().find_map(|(_, m)| m.link.clone());
    assert_eq!(link.as_deref(), Some("a|b"), "{out:?}");
}

#[test]
fn rich_blocks_doc_forward_delete_keeps_empty_code_block() {
    let mut d = doc("```\n```\n\nNext\n");
    let code = d.nodes()[0].id();
    let next = d.nodes()[1].id();
    d.set_selection(Some(Selection::caret(Pos {
        node: code,
        byte: 0,
    })));
    let _ = d.delete(Some(Pos {
        node: next,
        byte: 0,
    }));
    assert!(
        d.nodes()[0].code().is_some(),
        "Delete turned code into {:?}",
        d.nodes()[0].kind()
    );
    // Backspace (a position before the caret, or none) still unwraps.
    d.set_selection(Some(Selection::caret(Pos {
        node: code,
        byte: 0,
    })));
    assert!(d.delete(None).is_some());
    assert_eq!(d.nodes()[0].role(), Some(Role::Paragraph));
}

/// The reader joins a relative image URL to the document folder as is
/// (`src/app/paths.rs` `resolve_image_path`).
fn reader_image_path(url: &str, doc_path: &Path) -> PathBuf {
    let url = crate::compat::percent_decoded(url);
    let url = url.as_ref();
    let p = Path::new(url);
    if p.is_absolute() {
        return p.to_path_buf();
    }
    doc_path.parent().unwrap().join(url)
}

#[test]
fn rich_blocks_doc_dropped_image_url_resolves_to_same_file() {
    let doc_path = Path::new("/vault/notes/a.md");
    let names = [
        "my pic.png",
        "p(1).png",
        "un)bal.png",
        "中文 圖.png",
        "a#1.png",
        "q?.png",
        "50%.png",
        "a%20b.png",
        "12:30.png",
        "back\\slash.png",
        "<b>.png",
    ];
    for name in names {
        let img = Path::new("/vault/notes/img").join(name);
        let r = linked_file_asset(doc_path, &img, |_| false).unwrap();
        let target = img.clone();
        assert_eq!(r.copy_to, None, "{name}: linked where it is");
        assert!(!r.url.contains(['#', '?']), "{}", r.url);
        let mut d = doc("Para\n");
        let id = d.nodes()[0].id();
        assert!(d
            .insert_image(Some(Pos { node: id, byte: 4 }), &r.url, "")
            .is_some());
        let out = d.markdown();
        let back = doc(&out);
        let url = back
            .nodes()
            .iter()
            .find_map(|n| n.image())
            .unwrap_or_else(|| panic!("{out:?}"))
            .0;
        assert_eq!(reader_image_path(url, doc_path), target, "{name}: {out:?}");
    }
    #[cfg(unix)]
    {
        use std::os::unix::ffi::OsStrExt;
        let name = std::ffi::OsStr::from_bytes(b"bad\xff name.png");
        let img = Path::new("/vault/notes/img").join(name);
        let r = linked_file_asset(doc_path, &img, |_| false).expect("non-UTF-8 name");
        let dest = r.copy_to.clone().expect("non-UTF-8 name is copied");
        assert!(dest.starts_with("/vault/notes/assets"));
        let file = dest.file_name().unwrap().to_str().expect("safe UTF-8 name");
        assert!(
            file.chars()
                .all(|c| c.is_alphanumeric() || "-_.".contains(c)),
            "{file}"
        );
        assert_eq!(reader_image_path(&r.url, doc_path), dest);
    }
}

// ---- M4 WP9 review round 2 ----

#[test]
fn rich_blocks_doc_replace_with_source_keeps_leading_definition() {
    // Top level after a node, the first node, and inside a quote: a link
    // definition before the first block of the source is never dropped.
    for (src, source, want) in [
        (
            "Para\n\n<div>x</div>\n",
            "[a]: http://u\n\n[t][a]",
            Some("Para\n\n[a]: http://u\n\n[t][a]\n"),
        ),
        (
            "<div>x</div>\n",
            "[a]: http://u\n\n[t][a]",
            Some("[a]: http://u\n\n[t][a]\n"),
        ),
        ("Para\n\n<div>x</div>\n", "\n[a]: http://u\n[t][a]", None),
        ("> <div>x</div>\n", "[a]: http://u\n\n[t][a]", None),
    ] {
        let mut d = doc(src);
        let i = first_with(&d, Node::is_opaque);
        let id = d.nodes()[i].id();
        assert!(d.replace_with_source(id, source).is_some(), "{src:?}");
        let out = d.markdown();
        if let Some(want) = want {
            assert_eq!(out, want, "{src:?} <- {source:?}");
        }
        assert!(out.contains("[a]: http://u"), "definition lost: {out:?}");
        assert!(out.contains("[t][a]"), "{out:?}");
        if src.starts_with('>') {
            assert!(
                out.lines().all(|l| l.starts_with('>')),
                "left the quote: {out:?}"
            );
        }
        assert!(d.undo().is_some());
        assert_eq!(d.markdown(), src);
    }
}

#[test]
fn rich_blocks_doc_table_blank_extra_cells_stay_a_table() {
    // Only `|` and spaces after the last cell (decision R1-7): still a table.
    for src in [
        "| a | b |\n|-|-|\n| 1 | 2 | |\n| 3 | 4 |\n",
        "| a | b |\n|-|-|\n| 1 | 2 |  |   |\n| 3 | 4 |\n",
    ] {
        let mut d = doc(src);
        let i = first_with(&d, |n| matches!(n.kind(), Kind::Table(_)) || n.is_opaque());
        assert!(
            matches!(d.nodes()[i].kind(), Kind::Table(_)),
            "{src:?} is not a table"
        );
        assert_eq!(d.markdown(), src);
        let id = d.nodes()[i].id();
        // Editing another row keeps the blank extra cells as written.
        assert!(d
            .edit_cell(id, CellPos { row: 2, col: 0 }, 0..0, "z")
            .is_some());
        let out = d.markdown();
        let (a, b): (Vec<&str>, Vec<&str>) = (src.lines().collect(), out.lines().collect());
        assert_eq!(&a[..3], &b[..3], "{out:?}");
        // Editing that row loses no text, and the table reads back the same.
        let row = if src.lines().nth(2).unwrap().matches('|').count() > 3 {
            1
        } else {
            0
        };
        assert!(d
            .edit_cell(id, CellPos { row, col: 1 }, 0..0, "y")
            .is_some());
        let out = d.markdown();
        let back = doc(&out);
        let j = first_with(&back, |n| {
            matches!(n.kind(), Kind::Table(_)) || n.is_opaque()
        });
        assert_eq!(back.nodes()[j].kind(), d.nodes()[i].kind(), "{out:?}");
    }
    // A cell with text past the header still makes the table opaque.
    let d = doc("| a | b |\n|-|-|\n| 1 | 2 | x |\n");
    assert!(d.nodes()[0].is_opaque());
}

// ---- M4 WP10 review r1 #6: block_source ----

fn md_files(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(rd) = std::fs::read_dir(dir) else {
        return;
    };
    let mut entries: Vec<PathBuf> = rd.flatten().map(|e| e.path()).collect();
    entries.sort();
    for p in entries {
        if p.is_dir() {
            md_files(&p, out);
        } else if p.extension().is_some_and(|e| e == "md") {
            out.push(p);
        }
    }
}

#[test]
fn rich_blocks_edit_block_source_round_trips_every_fixture_node() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut files = Vec::new();
    md_files(&root.join("demo"), &mut files);
    md_files(&root.join("tests/fixtures"), &mut files);
    assert!(files.len() > 5, "{files:?}");
    let mut checked = 0;
    for f in files {
        let text = std::fs::read_to_string(&f).unwrap();
        let mut d = doc(&text);
        let ids: Vec<NodeId> = d.nodes().iter().map(|n| n.id()).collect();
        for id in ids {
            let s = d.block_source(id).expect("node");
            let _ = d.replace_with_source(id, &s);
            assert_eq!(d.markdown(), text, "{f:?} node {id:?} source {s:?}");
            checked += 1;
        }
    }
    assert!(checked > 100, "{checked}");
}

#[test]
fn rich_blocks_edit_block_source_strips_container_prefixes() {
    for (src, want) in [
        // A lazy continuation line keeps no prefix to strip.
        ("> a\nlazy\n", "a\nlazy"),
        // The first line of an item and its continuation.
        ("- foo\n  bar\n", "foo\nbar"),
        ("1. foo\n   bar\n", "foo\nbar"),
        // Tab indentation.
        ("-\tfoo\n\tbar\n", "foo\nbar"),
        // A list inside a quote.
        ("> - a\n>   b\n", "a\nb"),
        ("> <div>\n> old\n> </div>\n", "<div>\nold\n</div>"),
        ("Top\n", "Top"),
    ] {
        let d = doc(src);
        let id = d.nodes()[0].id();
        assert_eq!(d.block_source(id).as_deref(), Some(want), "{src:?}");
    }
}

#[test]
fn rich_blocks_edit_block_source_edit_keeps_the_containers() {
    for (src, source, want) in [
        (
            "> <div>\n> old\n> </div>\n",
            "<div>\nnew\n</div>",
            "> <div>\n> new\n> </div>\n",
        ),
        ("> a\nlazy\n", "a\nb", "> a\nb\n"),
        ("- foo\n  bar\n", "foo\nbaz", "- foo\n  baz\n"),
        ("> - a\n>   b\n", "a\nc", "> - a\n>   c\n"),
    ] {
        let mut d = doc(src);
        let id = d.nodes()[0].id();
        assert!(d.replace_with_source(id, source).is_some(), "{src:?}");
        assert_eq!(d.markdown(), want, "{src:?} <- {source:?}");
        assert!(d.undo().is_some());
        assert_eq!(d.markdown(), src);
    }
}

#[test]
fn rich_blocks_edit_block_source_unchanged_is_no_edit() {
    let mut d = doc("> <div>\n> old\n> </div>\n");
    let id = d.nodes()[0].id();
    let len = d.history().len();
    assert!(d.replace_with_source(id, "<div>\nold\n</div>\n").is_none());
    assert_eq!(d.history().len(), len);
}

/// Review r2 #3 (lead decision B): a range out of or into a code block
/// copies the code from the endpoint on, the edges the delete keeps; a CJK
/// endpoint inside a character goes to its start.
#[test]
fn rich_blocks_edit_copy_slices_code_at_the_endpoints() {
    let mut d = doc("```\n保留程式碼\n```\n\n中文段落。\n\n```\nabc def\n```\n");
    let (code, para, code2) = (d.nodes()[0].id(), d.nodes()[1].id(), d.nodes()[2].id());
    let at = |node, byte| Pos { node, byte };
    for (a, b, want) in [
        (at(code, 7), at(para, 6), "程式碼\n中文"),
        (at(para, 6), at(code2, 4), "段落。\nabc "),
        (at(code, 3), at(code, 10), "留程"),
        (at(code, 6), at(code2, 3), "程式碼\n中文段落。\nabc"),
    ] {
        d.set_selection(Some(Selection { anchor: a, head: b }));
        assert_eq!(d.selected_text().as_deref(), Some(want), "{a:?} {b:?}");
        let f = d.copy_fragment().expect("a fragment");
        assert_eq!(f.plain, want);
        let texts: Vec<String> = f
            .nodes
            .iter()
            .map(|n| match (n.code(), n.rich()) {
                (Some((_, t)), _) => t.to_string(),
                (_, Some(r)) => r.text().to_string(),
                _ => String::new(),
            })
            .collect();
        assert_eq!(texts.join("\n"), want, "fragment nodes {a:?} {b:?}");
    }
}

/// Lead decision A: `begin_one_entry`/`end_one_entry` make one undo
/// entry of the transactions between them. None: no entry, the redo
/// stack kept.
#[test]
fn rich_blocks_edit_one_entry_without_edits_adds_nothing() {
    let mut d = doc("a\n");
    d.set_selection(Some(Selection::caret(Pos {
        node: d.nodes()[0].id(),
        byte: 1,
    })));
    d.insert_text("b");
    assert!(d.undo().is_some());
    let len = d.history().len();
    d.begin_one_entry();
    assert!(d.end_one_entry().is_none());
    assert_eq!(d.history().len(), len);
    assert!(d.history().can_redo(), "the redo stack is kept");
    assert!(d.redo().is_some());
    assert_eq!(d.markdown(), "ab\n");
}

/// Two edits in two nodes, a split between them: one entry, one undo
/// back, one redo forward. The redo stack is cleared once, by the entry.
#[test]
fn rich_blocks_edit_one_entry_groups_and_clears_redo() {
    let src = "one\n\ntwo\n";
    let mut d = doc(src);
    let (a, b) = (d.nodes()[0].id(), d.nodes()[1].id());
    d.set_selection(Some(Selection::caret(Pos { node: a, byte: 3 })));
    d.insert_text("!");
    assert!(d.undo().is_some());
    assert!(d.history().can_redo());
    let len = d.history().len();
    d.begin_one_entry();
    d.set_selection(Some(Selection::caret(Pos { node: b, byte: 3 })));
    d.insert_text("2");
    d.set_selection(Some(Selection::caret(Pos { node: a, byte: 1 })));
    d.split();
    d.insert_text("1");
    let change = d.end_one_entry().expect("a change");
    let after = d.markdown();
    assert_eq!(after, "o\n\n1ne\n\ntwo2\n");
    assert_eq!(change.range, 0..3, "the nodes the entry wrote");
    assert_eq!(d.history().len(), len + 1);
    assert!(!d.history().can_redo(), "the entry clears the redo stack");
    assert!(d.undo().is_some());
    assert_eq!(d.markdown(), src);
    assert!(d.redo().is_some());
    assert_eq!(d.markdown(), after);
    // Typing after the entry does not merge into it.
    d.insert_text("x");
    assert!(d.undo().is_some());
    assert_eq!(d.markdown(), after);
}

/// The history at its cap: the group is still one entry, and the oldest
/// entries go as usual.
#[test]
fn rich_blocks_edit_one_entry_at_the_cap_is_one_entry() {
    let mut d = doc("a\n\nb\n");
    let (a, b) = (d.nodes()[0].id(), d.nodes()[1].id());
    d.history = history::History::with_cap(4096);
    for k in 0..200 {
        d.set_selection(Some(Selection::caret(Pos { node: a, byte: 1 })));
        d.insert_text(&format!("{k} "));
    }
    let len = d.history().len();
    assert!(len < 200, "the cap trims: {len}");
    let before = d.markdown();
    d.begin_one_entry();
    d.set_selection(Some(Selection::caret(Pos { node: b, byte: 1 })));
    d.insert_text("x");
    d.set_selection(Some(Selection::caret(Pos { node: a, byte: 1 })));
    d.insert_text("y");
    d.end_one_entry();
    assert!(d.history().len() <= len + 1, "{} {len}", d.history().len());
    assert!(d.history().bytes() <= 4096 || d.history().len() == 1);
    assert!(d.undo().is_some());
    assert_eq!(d.markdown(), before, "one undo takes the whole group back");
}

/// A last input rule stays its own entry (spec 6.4): the first undo gives
/// the typed text literal, the second the text before.
#[test]
fn rich_blocks_edit_one_entry_keeps_a_last_input_rule_apart() {
    let src = "##y\n\nzx\n";
    let mut d = doc(src);
    let (a, b) = (d.nodes()[0].id(), d.nodes()[1].id());
    d.set_selection(Some(Selection {
        anchor: Pos { node: a, byte: 2 },
        head: Pos { node: b, byte: 1 },
    }));
    d.begin_one_entry();
    d.delete(None);
    d.insert_text(" ");
    d.end_one_entry();
    assert_eq!(d.markdown(), "## x\n");
    assert!(d.undo().is_some());
    assert_eq!(d.nodes()[0].role(), Some(Role::Paragraph));
    assert_eq!(d.nodes()[0].rich().map(|r| r.text()), Some("## x"));
    assert!(d.undo().is_some());
    assert_eq!(d.markdown(), src);
    assert!(d.redo().is_some());
    assert!(d.redo().is_some());
    assert_eq!(d.markdown(), "## x\n");
}

/// Nested groups are supported: only the outer end makes the entry.
#[test]
fn rich_blocks_edit_one_entry_nests() {
    let src = "a\n\nb\n";
    let mut d = doc(src);
    let (a, b) = (d.nodes()[0].id(), d.nodes()[1].id());
    let len = d.history().len();
    d.begin_one_entry();
    d.set_selection(Some(Selection::caret(Pos { node: a, byte: 1 })));
    d.insert_text("1");
    d.begin_one_entry();
    d.set_selection(Some(Selection::caret(Pos { node: b, byte: 1 })));
    d.insert_text("2");
    assert!(d.end_one_entry().is_none(), "the inner end makes no entry");
    assert_eq!(d.history().len(), len);
    d.set_selection(Some(Selection::caret(Pos { node: a, byte: 0 })));
    d.insert_text("0");
    assert!(d.end_one_entry().is_some());
    assert_eq!(d.markdown(), "0a1\n\nb2\n");
    assert_eq!(d.history().len(), len + 1);
    assert!(d.undo().is_some());
    assert_eq!(d.markdown(), src);
}

/// Review r3 #6: a tab after `>` gives one column to the quote; the rest
/// stays with the text, as the parser counts it. An edit of the block
/// source keeps the HTML an HTML block (not indented code).
#[test]
fn rich_blocks_edit_block_source_tab_after_quote_marker() {
    for (src, from, to) in [
        (">\t<div>\n>\told\n>\t</div>\n", "old", "new"),
        ("> <div>\n> old\n> </div>\n", "old", "new"),
        (">\t<div>\n>\t old\n>\t</div>\n", "old", "new"),
    ] {
        let mut d = doc(src);
        let id = d.nodes()[0].id();
        let source = d.block_source(id).expect("a source");
        let edited = source.replace(from, to);
        assert_ne!(edited, source);
        assert!(d.replace_with_source(id, &edited).is_some(), "{src:?}");
        let md = d.markdown();
        assert!(md.contains(to), "{md:?}");
        let again = doc(&md);
        assert!(
            again.nodes()[0].code().is_none() && again.nodes()[0].rich().is_none(),
            "{md:?} is still an HTML block"
        );
        assert_eq!(
            again.block_source(again.nodes()[0].id()),
            Some(edited.clone())
        );
    }
}

/// Review r3 #8: while one entry is open, undo and redo are refused in
/// every build (not only a debug assertion); the entry then ends as one
/// step and undoes as one.
#[test]
fn rich_blocks_edit_one_entry_refuses_undo_inside() {
    let mut d = doc("ab\n");
    let a = d.nodes()[0].id();
    d.set_selection(Some(Selection::caret(Pos { node: a, byte: 1 })));
    d.split();
    let split = d.markdown();
    let b = d.nodes()[1].id();
    let len = d.history().len();
    d.begin_one_entry();
    d.set_selection(Some(Selection::caret(Pos { node: b, byte: 1 })));
    d.insert_text("!");
    let inside = d.markdown();
    let undo = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| d.undo().is_none()));
    assert_eq!(undo.ok(), Some(true), "undo inside is refused");
    assert_eq!(d.markdown(), inside);
    let redo = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| d.redo().is_none()));
    assert_eq!(redo.ok(), Some(true), "redo inside is refused");
    assert!(d.end_one_entry().is_some());
    assert_eq!(d.history().len(), len + 1);
    assert!(d.undo().is_some());
    assert_eq!(d.markdown(), split);
}

/// Review r3 #3: a range that ends at the start of a code block, or starts
/// at its end, copies none of it: no empty code block in the fragment.
#[test]
fn rich_blocks_edit_copy_leaves_out_an_unselected_code_endpoint() {
    let mut d = doc("Para.\n\n```\nabc\n```\n\nEnd.\n");
    let (p, c, e) = (d.nodes()[0].id(), d.nodes()[1].id(), d.nodes()[2].id());
    for (a, b) in [
        (Pos { node: p, byte: 2 }, Pos { node: c, byte: 0 }),
        (Pos { node: c, byte: 3 }, Pos { node: e, byte: 2 }),
    ] {
        d.set_selection(Some(Selection { anchor: a, head: b }));
        let f = d.copy_fragment().expect("a fragment");
        assert!(
            f.nodes.iter().all(|n| n.code().is_none()),
            "{a:?} {b:?}: {:?}",
            f.to_markdown()
        );
        assert!(!f.to_markdown().contains("```"), "{:?}", f.to_markdown());
    }
}

/// Review r3 #8: the scoped form makes one entry of what its closure did.
#[test]
fn rich_blocks_edit_with_one_entry_is_one_step() {
    let src = "a\n\nb\n";
    let mut d = doc(src);
    let (a, b) = (d.nodes()[0].id(), d.nodes()[1].id());
    let len = d.history().len();
    let (n, change) = d.with_one_entry(|d| {
        d.set_selection(Some(Selection::caret(Pos { node: a, byte: 1 })));
        d.insert_text("1");
        d.set_selection(Some(Selection::caret(Pos { node: b, byte: 1 })));
        d.insert_text("2");
        assert!(d.undo().is_none(), "no undo inside");
        7
    });
    assert_eq!(n, 7);
    assert!(change.is_some());
    assert_eq!(d.markdown(), "a1\n\nb2\n");
    assert_eq!(d.history().len(), len + 1);
    assert!(d.undo().is_some());
    assert_eq!(d.markdown(), src);
}

/// Review r4 #6: a tab before an inner quote marker counts by columns too.
#[test]
fn rich_blocks_edit_block_source_tab_before_an_inner_quote_marker() {
    for src in [
        "> \t> <div>\n> \t> old\n> \t> </div>\n",
        ">\t> <div>\n>\t> old\n>\t> </div>\n",
    ] {
        let mut d = doc(src);
        let id = d.nodes()[0].id();
        let source = d.block_source(id).expect("a source");
        assert_eq!(source, "<div>\nold\n</div>", "{src:?}");
        let edited = source.replace("old", "new");
        assert!(d.replace_with_source(id, &edited).is_some(), "{src:?}");
        let again = doc(&d.markdown());
        assert!(again.nodes()[0].code().is_none() && again.nodes()[0].rich().is_none());
        assert_eq!(again.block_source(again.nodes()[0].id()), Some(edited));
    }
}

#[test]
fn rich_blocks_doc_image_stays_in_its_list_item() {
    for (src, item, want) in [
        (
            "- one\n- two\n- three\n",
            "two",
            "- one\n- two\n\n  ![a](a.png)\n- three\n",
        ),
        (
            "1. one\n2. two\n",
            "one",
            "1. one\n\n   ![a](a.png)\n2. two\n",
        ),
        (
            "- one\n  - deep\n- two",
            "deep",
            "- one\n  - deep\n\n    ![a](a.png)\n- two",
        ),
    ] {
        let mut d = doc(src);
        let id = d
            .nodes()
            .iter()
            .find(|n| n.rich().is_some_and(|r| r.text() == item))
            .unwrap()
            .id();
        d.insert_image(Some(Pos { node: id, byte: 0 }), "a.png", "a")
            .expect("inserted");
        assert_eq!(d.markdown(), want);
        // The written text reads back as the same blocks.
        let shape = |d: &Document| {
            d.nodes()
                .iter()
                .map(|n| (n.path().len(), n.image().is_some()))
                .collect::<Vec<_>>()
        };
        assert_eq!(shape(&doc(want)), shape(&d), "{want:?}");
        // A second one goes below it, in the same item.
        d.insert_image(None, "b.png", "b").expect("inserted");
        let two = d.markdown();
        assert_eq!(shape(&doc(&two)), shape(&d), "{two:?}");
        d.undo();
        d.undo();
        assert_eq!(d.markdown(), src);
    }
}
