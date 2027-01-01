//! Files that must never take the app down: deep nesting, huge tokens, and
//! broken syntax. Each case runs on a 2 MB stack, the size of the worker
//! threads that parse large files; a stack overflow aborts the test run.

use rmdv::ast::{Block, BlockId, DiagramKind};

fn on_worker_stack(name: &str, run: impl FnOnce() + Send + 'static) {
    std::thread::Builder::new()
        .name(name.to_string())
        .stack_size(2 * 1024 * 1024)
        .spawn(run)
        .expect("spawn")
        .join()
        .unwrap_or_else(|_| panic!("{name} panicked"));
}

/// Everything opening a document runs over its blocks, short of the GPU.
fn open_like_the_app(blocks: &[(BlockId, Block)]) {
    let folded = Default::default();
    for (_, block) in blocks {
        rmdv::virt::estimate_height(block);
        rmdv::identity::content_key(block);
        let mut keys = Vec::new();
        rmdv::render::collect_callout_keys(block, &mut keys);
    }
    rmdv::virt::display_list(blocks, &folded);
    rmdv::search::find_in_blocks(blocks, "a");
    rmdv::mindmap::collapsed_for_depth(blocks, 2);
}

fn markdown_cases() -> Vec<(&'static str, String)> {
    let n = 5_000;
    vec![
        ("deep quotes", format!("{} a\n", ">".repeat(n))),
        ("deep spaced quotes", format!("{}a\n", "> ".repeat(n))),
        ("deep callouts", format!("{}[!note] a\n", "> ".repeat(n))),
        (
            "deep lists",
            (0..400)
                .map(|i| format!("{}- a\n", "  ".repeat(i)))
                .collect(),
        ),
        ("one-line lists", format!("{}a\n", "- ".repeat(n))),
        ("mixed", format!("{}a\n", "> - ".repeat(n / 2))),
        ("open emphasis", "*a ".repeat(n)),
        (
            "nested emphasis",
            format!("{}a{}", "*_".repeat(n), "_*".repeat(n)),
        ),
        (
            "nested strong",
            format!("{}a{}", "**a ".repeat(n), " a**".repeat(n)),
        ),
        (
            "nested highlight",
            format!("{}a{}", "==*".repeat(n), "*==".repeat(n)),
        ),
        ("open brackets", "[".repeat(n * 4)),
        (
            "nested links",
            format!("{}a{}", "[".repeat(n), "](b)".repeat(n)),
        ),
        (
            "nested images",
            format!("{}a{}", "![".repeat(n), "](b)".repeat(n)),
        ),
        ("open wikilinks", "[[".repeat(n)),
        ("open embeds", "![[a ".repeat(n)),
        ("open highlights", "==a ".repeat(n * 2 + 1)),
        ("open comments", "%%a%% %%".repeat(n)),
        ("open inline notes", "^[a ".repeat(n)),
        ("open emoji", ":a".repeat(n * 2)),
        ("open subscripts", "~a ".repeat(n)),
        ("footnotes", "[^1]: ".repeat(n)),
        ("many footnotes", "[^1]: a[^1]\n\n".repeat(n)),
        ("many callouts", "> [!note]\n\n".repeat(n)),
        (
            "closed details",
            format!(
                "{}{}",
                "<details>\n\n".repeat(n),
                "</details>\n\n".repeat(n)
            ),
        ),
        (
            "open details",
            "<details><summary>a</summary>\n\n".repeat(n),
        ),
        ("open asides", "<aside>\n\n".repeat(n)),
        ("open tables", "<table><tr><td>a\n\n".repeat(n)),
        ("open HTML lists", "<ul><li>a\n\n".repeat(n)),
        ("open HTML quotes", "<blockquote>a\n\n".repeat(n)),
        (
            "nested inline tags",
            format!("a {}a{}", "<sub>a".repeat(n), "</sub>".repeat(n)),
        ),
        ("mixed HTML", "<ul><li><b>\n\n> - a\n\n".repeat(n)),
        ("dollars", "$a ".repeat(n)),
        ("many formulas", format!("{}\n", "$x_1$ ".repeat(n))),
        ("many embeds", format!("{}\n", "![[a]] ".repeat(n))),
        (
            "many reference links",
            format!("{}\n\n[a]: b\n", "[a] [b][a] ".repeat(n)),
        ),
        (
            "many definitions",
            (0..n).map(|i| format!("[{i}]: a\n\n[{i}]\n\n")).collect(),
        ),
        ("backticks", (1..300).map(|i| "`".repeat(i) + " ").collect()),
        (
            "table pipes",
            format!("{0}\n{1}\n{0}\n", "|a".repeat(n), "|-".repeat(n)),
        ),
        ("one long line", "字".repeat(300_000)),
        (
            "nul and controls",
            "a\0b\u{1}\u{7f}\u{feff}\u{202e}c\r\r\n".repeat(200),
        ),
        ("open front matter", "---\na: b\n".repeat(200)),
        ("open fence", format!("```rust\n{}", "fn a() {\n".repeat(n))),
    ]
}

#[test]
fn hostile_markdown_opens() {
    for (name, src) in markdown_cases() {
        on_worker_stack(name, move || {
            let hl = std::sync::Mutex::new(Default::default());
            let prepared = rmdv::prepare::prepare(&src, false, &hl);
            open_like_the_app(&prepared.blocks);
            rmdv::export_html::to_html(&src, &Default::default());
        });
    }
}

/// The editable document of the same files: it opens, writes back what it
/// read, and takes a key in its first and last text.
#[test]
fn hostile_markdown_can_be_edited() {
    use rmdv::doc::{Document, Kind, Markdown, Pos, Selection};
    for (name, src) in markdown_cases() {
        on_worker_stack(name, move || {
            let mut doc = Document::parse(&src, std::sync::Arc::new(Markdown));
            assert_eq!(doc.markdown(), src, "{name}");
            let texts: Vec<_> = doc
                .nodes()
                .iter()
                .filter(|n| matches!(n.kind(), Kind::Text { .. }))
                .map(|n| n.id())
                .collect();
            for node in texts.first().into_iter().chain(texts.last()) {
                doc.set_selection(Some(Selection::caret(Pos {
                    node: *node,
                    byte: 0,
                })));
                doc.insert_text("x");
            }
            doc.markdown();
        });
    }
}

#[test]
fn hostile_tex_opens() {
    let n = 5_000;
    let cases = vec![
        ("tex groups", format!("{}a{}", "{".repeat(n), "}".repeat(n))),
        ("tex open groups", "{".repeat(n)),
        (
            "tex bold",
            format!("{}a{}", "\\textbf{".repeat(n), "}".repeat(n)),
        ),
        ("tex lists", "\\begin{itemize}\\item a\n".repeat(n)),
        (
            "tex closed lists",
            format!(
                "{}{}",
                "\\begin{itemize}\\item a\n".repeat(n),
                "\\end{itemize}\n".repeat(n)
            ),
        ),
        (
            "tex quotes",
            format!(
                "{}a{}",
                "\\begin{quote}\n".repeat(n),
                "\\end{quote}\n".repeat(n)
            ),
        ),
        (
            "tex footnotes",
            format!("{}a{}", "\\footnote{".repeat(n), "}".repeat(n)),
        ),
        ("tex trailing slash", "a\\".into()),
    ];
    for (name, src) in cases {
        on_worker_stack(name, move || {
            let hl = std::sync::Mutex::new(Default::default());
            let prepared = rmdv::prepare::prepare(&src, true, &hl);
            open_like_the_app(&prepared.blocks);
        });
    }
}

#[test]
fn hostile_data_files_open() {
    let n = 3_000;
    let cases = vec![
        (
            "json arrays",
            "json",
            format!("{}{}", "[".repeat(n), "]".repeat(n)),
        ),
        ("json open", "json", "[".repeat(n)),
        (
            "yaml flow",
            "yaml",
            format!("{}{}", "[".repeat(n), "]".repeat(n)),
        ),
        ("yaml open", "yaml", "[".repeat(n)),
        ("yaml seq", "yaml", format!("{}a", "- ".repeat(2000))),
        ("yaml bomb", "yaml", yaml_bomb()),
        (
            "toml arrays",
            "toml",
            format!("a = {}{}", "[".repeat(n), "]".repeat(n)),
        ),
        ("toml keys", "toml", format!("{}a = 1", "a.".repeat(n))),
    ];
    for (name, lang, src) in cases {
        on_worker_stack(name, move || {
            rmdv::data_mindmap::build_layout_for_depth(&src, lang, None, 1);
            rmdv::highlight::highlight(lang, &src);
        });
    }
}

/// "Billion laughs": eight levels of ten aliases each.
fn yaml_bomb() -> String {
    let mut s = String::from("a0: &a0 [x,x,x,x,x,x,x,x,x,x]\n");
    for i in 1..8 {
        let refs = vec![format!("*a{}", i - 1); 10].join(",");
        s.push_str(&format!("a{i}: &a{i} [{refs}]\n"));
    }
    s
}

#[test]
fn hostile_diagrams_render_or_fail_cleanly() {
    let n = 2_000;
    let cases = vec![
        ("mermaid empty", DiagramKind::Mermaid, String::new()),
        (
            "mermaid junk",
            DiagramKind::Mermaid,
            "graph TD\n A-->".into(),
        ),
        (
            "mermaid subgraphs",
            DiagramKind::Mermaid,
            format!(
                "graph TD\n{}A-->B\n{}",
                "subgraph a\n".repeat(200),
                "end\n".repeat(200)
            ),
        ),
        (
            "mermaid cycle",
            DiagramKind::Mermaid,
            "graph TD\nA-->A\nA-->B\nB-->A\n".into(),
        ),
        (
            "mermaid seq",
            DiagramKind::Mermaid,
            format!("sequenceDiagram\n{}", "loop a\n".repeat(200)),
        ),
        (
            "mermaid pie",
            DiagramKind::Mermaid,
            "pie\n\"a\" : -1\n\"b\" : 0\n".into(),
        ),
        (
            "mermaid gantt",
            DiagramKind::Mermaid,
            "gantt\ndateFormat X\nsection a\nb :99999999999999,1d\n".into(),
        ),
        ("dot empty", DiagramKind::Dot, String::new()),
        ("dot junk", DiagramKind::Dot, "digraph { a -> ".into()),
        (
            "dot self",
            DiagramKind::Dot,
            "digraph { a -> a; a -> b; b -> a }".into(),
        ),
        (
            "dot subgraphs",
            DiagramKind::Dot,
            format!(
                "digraph {{{}a->b{}}}",
                "subgraph { ".repeat(n),
                "}".repeat(n)
            ),
        ),
        ("dot single", DiagramKind::Dot, "graph { a }".into()),
        ("dot none", DiagramKind::Dot, "graph { }".into()),
        (
            "math groups",
            DiagramKind::Math,
            format!("{}a{}", "{".repeat(n), "}".repeat(n)),
        ),
        (
            "math fracs",
            DiagramKind::Math,
            format!("{}a{}", "\\frac{1}{".repeat(n), "}".repeat(n)),
        ),
        ("math scripts", DiagramKind::Math, "a^".repeat(n)),
        (
            "math nested scripts",
            DiagramKind::Math,
            format!("{}a{}", "a^{".repeat(n), "}".repeat(n)),
        ),
        (
            "math sqrt",
            DiagramKind::Math,
            format!("{}a{}", "\\sqrt{".repeat(n), "}".repeat(n)),
        ),
        ("math left", DiagramKind::Math, "\\left(".repeat(n)),
        (
            "math matrix",
            DiagramKind::Math,
            "\\begin{matrix}".repeat(n),
        ),
        ("math empty", DiagramKind::Math, " ".into()),
    ];
    for (name, kind, src) in cases {
        on_worker_stack(name, move || {
            let pal = rmdv::theme::palette_for(rmdv::theme::ThemePreset::ALL[0]);
            // Either answer is fine; a panic or an overflow is not.
            let _ = rmdv::diagram::render_blocking(kind, &src, &pal, "Inter");
        });
    }
}

#[test]
fn hostile_code_highlights() {
    for lang in [
        "yaml",
        "python",
        "markdown",
        "html",
        "bash",
        "rust",
        "javascript",
        "typescript",
        "json",
        "c",
        "cpp",
        "go",
        "java",
        "sql",
        "toml",
    ] {
        for (shape, code) in [
            ("dashes", "- ".repeat(3000) + "a"),
            ("quotes", "> ".repeat(3000) + "a"),
            ("numbers", "1. ".repeat(3000) + "a"),
            (
                "indents",
                (0..1200)
                    .map(|i| format!("{}if a:\n", " ".repeat(i)))
                    .collect(),
            ),
            (
                "keys",
                (0..1200)
                    .map(|i| format!("{}a:\n", " ".repeat(i)))
                    .collect(),
            ),
            (
                "lists",
                (0..1200)
                    .map(|i| format!("{}- a\n", "  ".repeat(i)))
                    .collect(),
            ),
            ("braces", "{".repeat(1500)),
            ("parens", "(".repeat(1500)),
            ("tags", "<div>".repeat(1000)),
            ("heredocs", "cat <<A <<B <<C\n".repeat(200)),
            ("templates", "`${".repeat(1000)),
            ("raw", format!("r{}\"", "#".repeat(5000))),
            ("longtag", format!("<{}>", "a".repeat(5000)).repeat(20)),
            ("strings", "f\"{".repeat(1000)),
        ] {
            let name = format!("hl {lang} {shape}");
            on_worker_stack(&name, move || {
                rmdv::highlight::highlight(lang, &code);
            });
        }
    }
}

#[test]
fn web_pages_never_overflow_or_hang() {
    let n = 5_000;
    for (name, html) in [
        ("deep divs", "<div>".repeat(n) + "a"),
        ("deep lists", "<ul><li>".repeat(n) + "a"),
        ("deep tables", "<table><tr><td>".repeat(n) + "a"),
        ("deep quotes", "<blockquote>a".repeat(n)),
        ("deep emphasis", format!("<p>{}a", "<b><i>".repeat(n))),
        ("deep toggles", "<details><summary>a".repeat(n)),
        ("open tags", "<p <".repeat(n)),
        ("quotes", "<p a=\"".repeat(n)),
        ("comments", "<!-- a".repeat(n)),
        ("scripts", "<script>a".repeat(n)),
        ("angles", "<".repeat(n)),
        ("minified", format!("<p>{}</p>", "word ".repeat(100_000))),
    ] {
        on_worker_stack(name, move || {
            let (blocks, offsets) = rmdv::parser::parse_html(&html);
            assert_eq!(blocks.len(), offsets.len());
            open_like_the_app(&blocks);
            rmdv::compat::page_text(&html);
        });
    }
}
