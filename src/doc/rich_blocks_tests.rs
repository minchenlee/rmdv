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
