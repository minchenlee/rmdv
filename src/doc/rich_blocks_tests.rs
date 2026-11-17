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
| a | b   |       4 |
";
    let mut d = doc(src);
    let id = d.nodes()[0].id();

    // Edit cell (row 1, col 0) only: header, alignment row, and body row 2 must keep original formatting.
    assert!(d
        .edit_cell(id, CellPos { row: 1, col: 0 }, 0..3, "a|b")
        .is_some());
    assert_eq!(
        d.markdown(),
        "| Col A   |   Col B |\n| :------ | ------: |\n| a\\|b | 2 |\n| a | b   |       4 |\n"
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

    let inside = dropped_image_asset(doc_path, Path::new("/vault/notes/sub/shot.webp"), |_| false)
        .expect("inside tree");
    assert_eq!(
        inside,
        DroppedImage {
            url: "sub/shot.webp".to_string(),
            copy_to: None,
        }
    );

    let outside =
        dropped_image_asset(doc_path, Path::new("/tmp/photo.jpg"), |_| false).expect("outside");
    assert_eq!(
        outside,
        DroppedImage {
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
";
    let mut rng = Rng(0x2026_1117_0409);
    let langs = ["", "rust", "python", "ts no_run", "c"];
    let snippets = ["foo", "bar | baz", "```", "~~~", "x_1", "中文"];

    for _round in 0..25 {
        let mut d = doc(seed_doc);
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
                        let dir = if rng.next() % 2 == 0 {
                            Dir::Right
                        } else {
                            Dir::Left
                        };
                        d.indent_code_lines(id, 0..text.len(), dir).is_some()
                    }
                },
                Kind::Diagram { kind, source } => {
                    let end = source.len();
                    let extra = match kind {
                        DiagramKind::Math => " + 1",
                        DiagramKind::Mermaid | DiagramKind::Dot => "\n  B --> C",
                    };
                    let at = if kind == DiagramKind::Math && source.ends_with('\n') {
                        end - 1
                    } else {
                        end
                    };
                    d.edit_block_text(id, at..at, extra).is_some()
                }
                Kind::Table(t) => match rng.next() % 5 {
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
                    3 if t.cols() < 5 => d.insert_col(id, rng.next() % (t.cols() + 1)).is_some(),
                    4 if t.cols() > 2 => d.delete_col(id, rng.next() % t.cols()).is_some(),
                    _ => false,
                },
                Kind::Image { .. } => d
                    .set_image(id, "assets/b.png", "alt2", "t2", Some("https://x.io"))
                    .is_some(),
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
}
