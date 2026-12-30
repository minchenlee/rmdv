//! Compatibility corpus: what notes written or exported by other apps must
//! look like once rmdv has read them.
//!
//! Each `tests/compat/*.md` file holds cases: a `##` name, a `md` fence with
//! the source, and an `expect` fence with the outline [`outline`] prints.
//! Cases listed in [`KNOWN_GAPS`] are read wrong today; the test fails when
//! one starts to pass, so the list and `docs/compatibility.md` stay true.
//!
//! The same cases also run against the page a Markdown file is edited in,
//! which has its own model: it must show what the reader shows, and write
//! the file back byte for byte.
//!
//! `cargo test --test compat -- --nocapture` prints the score per file.

use rmdv::ast::{Align, Block, DiagramKind, Inline, InlineTag, ListItem};
use rmdv::doc::{Alignment, Container, Document, Format, Kind, Markdown, Marker, Node, Rich, Role};
use std::fmt::Write as _;

/// `file: case name`.
const KNOWN_GAPS: &[&str] = &[];

/// Formulas in `formulas.txt` that do not render: the reader shows their
/// source with an error.
const UNREADABLE_FORMULAS: &[&str] = &[
    r"\cancel{x} \bcancel{y} \xcancel{z}",
    r"\begin{CD} A @>a>> B \end{CD}",
    r"\dv{y}{x} \pdv{f}{x} \abs{x} \norm{x} \qty(x)",
];

/// Cases the editable page shows in another way than the reader.
const PAGE_GAPS: &[&str] = &[
    // Bare addresses are plain text.
    "github: bare URL",
    "github: bare URL punctuation",
    "github: bare URL keeps its dashes and dots",
    "github: URL with balanced parentheses",
    "obsidian: external link with a bare URL beside Chinese",
    // These show as typed.
    "notion: bold with trailing space",
    "obsidian: block id",
    "obsidian: custom task states",
    "other-apps: image path with spaces",
    "other-apps: Logseq block properties",
];

struct Case {
    name: String,
    src: String,
    expect: String,
}

fn cases(text: &str) -> Vec<Case> {
    let mut out: Vec<Case> = Vec::new();
    let mut lines = text.lines();
    while let Some(line) = lines.next() {
        if let Some(name) = line.strip_prefix("## ") {
            out.push(Case {
                name: name.to_string(),
                src: String::new(),
                expect: String::new(),
            });
        } else if let Some(info) = line.strip_prefix("`````") {
            let mut body = String::new();
            for l in lines.by_ref().take_while(|l| *l != "`````") {
                body.push_str(l);
                body.push('\n');
            }
            let case = out.last_mut().expect("a fence belongs to a case");
            match info {
                "md" => case.src = body,
                "md crlf" => case.src = body.replace('\n', "\r\n"),
                "expect" => case.expect = body,
                other => panic!("unknown fence `{other}` in {}", case.name),
            }
        }
    }
    out
}

fn outline(blocks: &[Block], depth: usize, out: &mut String) {
    for b in blocks {
        let pad = "  ".repeat(depth);
        out.push_str(&pad);
        block(b, depth, out);
    }
}

fn block(b: &Block, depth: usize, out: &mut String) {
    let pad = "  ".repeat(depth);
    match b {
        Block::Heading { level, inlines, .. } => {
            let _ = writeln!(out, "h{level} {}", inline(inlines));
        }
        Block::Paragraph(i) => {
            let _ = writeln!(out, "p {}", inline(i));
        }
        Block::CodeBlock { lang, code, .. } => {
            let _ = writeln!(out, "code {}", lang.as_deref().unwrap_or(""));
            for l in code.lines() {
                let _ = writeln!(out, "{pad}  {l}");
            }
        }
        Block::Blockquote(blocks) => {
            out.push_str("quote\n");
            outline(blocks, depth + 1, out);
        }
        Block::List {
            ordered,
            start,
            items,
        } => {
            if *ordered {
                let _ = writeln!(out, "ol {start}");
            } else {
                out.push_str("ul\n");
            }
            for ListItem { task, blocks } in items {
                let _ = write!(
                    out,
                    "{pad}  - {}",
                    match task {
                        Some(true) => "[x] ",
                        Some(false) => "[ ] ",
                        None => "",
                    }
                );
                let mut inner = String::new();
                outline(blocks, depth + 2, &mut inner);
                out.push_str(inner.trim_start());
            }
        }
        Block::Table {
            aligns,
            headers,
            rows,
        } => {
            out.push_str("table");
            for a in aligns {
                out.push_str(match a {
                    Align::None => " -",
                    Align::Left => " l",
                    Align::Center => " c",
                    Align::Right => " r",
                });
            }
            out.push('\n');
            for row in std::iter::once(headers).chain(rows) {
                let cells: Vec<String> = row.iter().map(|c| inline(c)).collect();
                let _ = writeln!(out, "{pad}  {}", cells.join(" | "));
            }
        }
        Block::Image {
            url,
            alt,
            link,
            width,
        } => {
            let _ = write!(out, "img {url} \"{alt}\"");
            if let Some(w) = width {
                let _ = write!(out, " w={w}");
            }
            if let Some(link) = link {
                let _ = write!(out, " ->{link}");
            }
            out.push('\n');
        }
        Block::Diagram { kind, source, .. } => {
            let kind = match kind {
                DiagramKind::Mermaid => "mermaid",
                DiagramKind::Dot => "dot",
                DiagramKind::Math => "math",
            };
            let _ = writeln!(out, "{kind} {}", source.trim());
        }
        Block::Rule => out.push_str("hr\n"),
        Block::Embed { title, .. } => {
            let text = rmdv::search::inlines_text(title);
            let _ = writeln!(out, "embed {text}");
        }
        Block::Callout {
            kind,
            title,
            blocks,
            fold,
        } => {
            let fold = match fold {
                Some(true) => " folded",
                Some(false) => " open",
                None => "",
            };
            let _ = writeln!(out, "callout {kind}{fold} \"{}\"", inline(title));
            outline(blocks, depth + 1, out);
        }
    }
}

fn inline(inlines: &[Inline]) -> String {
    let mut out = String::new();
    for i in inlines {
        match i {
            Inline::Text(t) => out.push_str(&t.replace('\n', "⏎").replace('\u{a0}', " ")),
            Inline::Code(t) => {
                let _ = write!(out, "`{t}`");
            }
            Inline::Emph(c) => wrap(&mut out, "em", c),
            Inline::Strong(c) => wrap(&mut out, "b", c),
            Inline::Strike(c) => wrap(&mut out, "s", c),
            Inline::Highlight(c) => wrap(&mut out, "mark", c),
            Inline::Link { url, children } => {
                let _ = write!(out, "[{}]({url})", inline(children));
            }
            Inline::Math { tex, .. } => {
                let _ = write!(out, "${tex}$");
            }
            Inline::Tag { tag, children } => {
                let tag = match tag {
                    InlineTag::Underline => "u",
                    InlineTag::Sub => "sub",
                    InlineTag::Sup => "sup",
                    InlineTag::Kbd => "kbd",
                };
                wrap(&mut out, tag, children);
            }
            Inline::Image {
                url,
                alt,
                link,
                width,
            } => {
                let _ = write!(out, "![{alt}]({url})");
                if let Some(link) = link {
                    let _ = write!(out, "->{link}");
                }
                if let Some(w) = width {
                    let _ = write!(out, " w={w}");
                }
            }
        }
    }
    out
}

fn wrap(out: &mut String, tag: &str, c: &[Inline]) {
    let _ = write!(out, "<{tag}>{}</{tag}>", inline(c));
}

/// Trailing spaces carry no meaning in an outline.
fn tidy(s: &str) -> String {
    s.lines().map(|l| l.trim_end().to_string() + "\n").collect()
}

/// Every case, by its id and file.
fn corpus() -> Vec<(String, String, Case)> {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/compat");
    let mut files: Vec<_> = std::fs::read_dir(&dir)
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.extension().is_some_and(|e| e == "md"))
        .collect();
    files.sort();
    let mut out = Vec::new();
    for file in files {
        let stem = file.file_stem().unwrap().to_string_lossy().into_owned();
        for c in cases(&std::fs::read_to_string(&file).unwrap()) {
            out.push((format!("{stem}: {}", c.name), stem.clone(), c));
        }
    }
    out
}

fn read(src: &str) -> Vec<Block> {
    rmdv::parser::parse(src)
        .0
        .into_iter()
        .map(|b| b.1)
        .collect()
}

/// The blocks the page draws for `nodes`, which share `depth` containers.
fn page_blocks(doc: &Document, nodes: std::ops::Range<usize>, depth: usize) -> Vec<Block> {
    let all = doc.nodes();
    let mut out = Vec::new();
    let mut at = nodes.start;
    while at < nodes.end {
        let Some(container) = all[at].path().get(depth) else {
            out.extend(leaf(&all[at], depth));
            at += 1;
            continue;
        };
        let runs_to = |from: usize, to: usize, d: usize| {
            let key = all[from].path()[d].key();
            let inside = |i: &usize| all[*i].path().get(d).map(Container::key) == Some(key);
            (from..to).take_while(inside).last().unwrap() + 1
        };
        let end = runs_to(at, nodes.end, depth);
        out.push(match container {
            Container::List { ordered, .. } => {
                let mut items = Vec::new();
                let mut start = 1;
                let mut from = at;
                while from < end {
                    let to = runs_to(from, end, depth + 1);
                    let level = all[at].path()[..depth].iter();
                    let level = level
                        .filter(|c| matches!(c, Container::Item { .. }))
                        .count();
                    let marker = doc.item_markers(from)[level].expect("the item's first leaf");
                    if let (Marker::Number(n), true) = (marker.marker, from == at) {
                        start = n;
                    }
                    items.push(ListItem {
                        task: marker.task,
                        blocks: page_blocks(doc, from..to, depth + 2),
                    });
                    from = to;
                }
                Block::List {
                    ordered: *ordered,
                    start,
                    items,
                }
            }
            _ => match all[at]
                .callout()
                .filter(|_| all[at].path().len() == depth + 1)
            {
                Some(kind) => Block::Callout {
                    kind: kind.to_string(),
                    title: page_inlines(all[at].rich().unwrap()),
                    blocks: page_blocks(doc, at + 1..end, depth + 1),
                    fold: None,
                },
                None => Block::Blockquote(page_blocks(doc, at..end, depth + 1)),
            },
        });
        at = end;
    }
    out
}

fn leaf(node: &Node, depth: usize) -> Vec<Block> {
    match node.kind() {
        Kind::Text { rich, .. } if rich.is_empty() => Vec::new(),
        Kind::Text { role, rich } => vec![match role {
            Role::Paragraph => Block::Paragraph(page_inlines(rich)),
            Role::Heading(level) => Block::Heading {
                level: *level,
                id: String::new(),
                inlines: page_inlines(rich),
            },
        }],
        Kind::Table(t) => vec![Block::Table {
            aligns: (t.align.iter())
                .map(|a| match a {
                    Alignment::None => Align::None,
                    Alignment::Left => Align::Left,
                    Alignment::Center => Align::Center,
                    Alignment::Right => Align::Right,
                })
                .collect(),
            headers: t.head.iter().map(page_inlines).collect(),
            rows: (t.rows.iter())
                .map(|r| r.iter().map(page_inlines).collect())
                .collect(),
        }],
        // The rest is drawn by the reader, without what it stands in.
        _ => {
            // In an item it is written behind the item's indent.
            let first = node.raw().lines().next().unwrap_or("");
            let indent = &first[..first.len() - first.trim_start().len()];
            let lines = node.raw().split_inclusive('\n');
            let raw: String = lines.map(|l| l.strip_prefix(indent).unwrap_or(l)).collect();
            let mut blocks = read(&raw);
            for _ in 0..depth {
                blocks = match blocks.as_mut_slice() {
                    [Block::Blockquote(inner)] => std::mem::take(inner),
                    [Block::List { items, .. }] if items.len() == 1 => {
                        std::mem::take(&mut items[0].blocks)
                    }
                    _ => break,
                };
            }
            blocks
        }
    }
}

fn page_inlines(rich: &Rich) -> Vec<Inline> {
    let mut out = Vec::new();
    for (r, m) in rich.runs() {
        let mut text = rich.text()[r.clone()].to_string();
        for &b in rich.breaks().iter().filter(|b| r.contains(b)) {
            text.replace_range(b - r.start..b - r.start + 1, "\n");
        }
        // The reader names a formula by its TeX.
        if let Some(source) = &m.math {
            text = Format::formula_tex(&Markdown, source).to_string();
        }
        out.push(styled(
            text,
            &Styles {
                math: m.math.is_some(),
                bold: m.bold,
                italic: m.italic,
                strike: m.strike,
                mark: m.highlight,
                code: m.code,
                link: m.link.as_deref().map(str::to_string),
            },
        ));
    }
    out
}

#[derive(Clone, Default, PartialEq)]
struct Styles {
    bold: bool,
    italic: bool,
    strike: bool,
    mark: bool,
    code: bool,
    math: bool,
    link: Option<String>,
}

fn styled(text: String, s: &Styles) -> Inline {
    let mut i = if s.math {
        Inline::Math {
            tex: text,
            text: String::new(),
            shown: String::new(),
        }
    } else if s.code {
        Inline::Code(text)
    } else {
        Inline::Text(text)
    };
    if s.bold {
        i = Inline::Strong(vec![i]);
    }
    if s.italic {
        i = Inline::Emph(vec![i]);
    }
    if s.strike {
        i = Inline::Strike(vec![i]);
    }
    if s.mark {
        i = Inline::Highlight(vec![i]);
    }
    if let Some(url) = &s.link {
        i = Inline::Link {
            url: url.clone(),
            children: vec![i],
        };
    }
    i
}

/// `inlines` as one run per style, so that two ways to nest the same styles
/// compare equal.
fn flat(inlines: &[Inline]) -> Vec<Inline> {
    fn walk(inlines: &[Inline], s: &Styles, out: &mut Vec<(Result<String, Inline>, Styles)>) {
        for i in inlines {
            let mut t = s.clone();
            let c = match i {
                Inline::Text(x) | Inline::Code(x) => {
                    t.code |= matches!(i, Inline::Code(_));
                    match out.last_mut() {
                        Some((Ok(last), style)) if *style == t => last.push_str(x),
                        _ => out.push((Ok(x.clone()), t)),
                    }
                    continue;
                }
                Inline::Emph(c) => {
                    t.italic = true;
                    c
                }
                Inline::Strong(c) => {
                    t.bold = true;
                    c
                }
                Inline::Strike(c) => {
                    t.strike = true;
                    c
                }
                Inline::Highlight(c) => {
                    t.mark = true;
                    c
                }
                Inline::Link { url, children } => {
                    t.link = Some(url.clone());
                    children
                }
                _ => {
                    out.push((Err(i.clone()), t));
                    continue;
                }
            };
            walk(c, &t, out);
        }
    }
    let mut out = Vec::new();
    walk(inlines, &Styles::default(), &mut out);
    out.into_iter()
        .map(|(x, s)| x.map_or_else(|i| i, |text| styled(text, &s)))
        .collect()
}

/// Flattens every text of `blocks`, and writes a footnote as the page does:
/// its label, a colon and its text.
fn canonical(blocks: Vec<Block>) -> Vec<Block> {
    blocks
        .into_iter()
        .map(|b| match b {
            Block::Paragraph(i) => Block::Paragraph(flat(&i)),
            Block::Heading { level, id, inlines } => Block::Heading {
                level,
                id,
                inlines: flat(&inlines),
            },
            Block::Table {
                aligns,
                headers,
                rows,
            } => Block::Table {
                aligns,
                headers: headers.iter().map(|c| flat(c)).collect(),
                rows: (rows.iter())
                    .map(|r| r.iter().map(|c| flat(c)).collect())
                    .collect(),
            },
            Block::Blockquote(b) => Block::Blockquote(canonical(b)),
            Block::List {
                ordered,
                start,
                items,
            } => Block::List {
                ordered,
                start,
                items: (items.into_iter())
                    .map(|i| ListItem {
                        task: i.task,
                        blocks: canonical(i.blocks),
                    })
                    .collect(),
            },
            Block::Callout {
                kind,
                title,
                blocks,
                ..
            } if kind == "footnote" && matches!(*blocks, [Block::Paragraph(_)]) => {
                let label = inline(&title);
                let mut line = vec![
                    Inline::Link {
                        url: format!("#^{label}"),
                        children: vec![Inline::Text(format!("[{label}]"))],
                    },
                    Inline::Text(": ".into()),
                ];
                if let [Block::Paragraph(text)] = &*blocks {
                    line.extend(text.iter().cloned());
                }
                Block::Paragraph(flat(&line))
            }
            Block::Callout {
                kind,
                title,
                blocks,
                fold,
            } => Block::Callout {
                kind,
                title: flat(&title),
                blocks: canonical(blocks),
                fold,
            },
            b => b,
        })
        .collect()
}

#[test]
fn the_editable_page_shows_what_the_reader_shows() {
    let (mut good, mut wrong) = (0, Vec::new());
    let corpus = corpus();
    for (id, _, c) in &corpus {
        let doc = Document::parse(&c.src, std::sync::Arc::new(Markdown));
        assert_eq!(doc.markdown(), c.src, "{id}: the file is not kept");
        let print = |blocks: Vec<Block>| {
            let mut out = String::new();
            outline(&canonical(blocks), 0, &mut out);
            tidy(&out)
        };
        let want = print(read(&c.src));
        let got = print(page_blocks(&doc, 0..doc.nodes().len(), 0));
        good += usize::from(want == got);
        match (want == got, PAGE_GAPS.contains(&id.as_str())) {
            (true, true) => wrong.push(format!("{id}: the same now, take it off PAGE_GAPS")),
            (false, false) => wrong.push(format!("{id}\n--- reader\n{want}--- page\n{got}")),
            _ => {}
        }
    }
    println!("editable page {good:>3} / {}", corpus.len());
    assert!(
        wrong.is_empty(),
        "{} wrong:\n\n{}",
        wrong.len(),
        wrong.join("\n")
    );
}

#[test]
fn notes_from_other_apps_read_as_written() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/compat");
    let mut files: Vec<_> = std::fs::read_dir(&dir)
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.extension().is_some_and(|e| e == "md"))
        .collect();
    files.sort();
    let (mut good, mut all, mut report) = (0, 0, String::new());
    let mut wrong = Vec::new();
    for file in files {
        let stem = file.file_stem().unwrap().to_string_lossy().into_owned();
        let cases = cases(&std::fs::read_to_string(&file).unwrap());
        let mut passed = 0;
        for c in &cases {
            let blocks: Vec<Block> = rmdv::parser::parse(&c.src)
                .0
                .into_iter()
                .map(|(_, b)| b)
                .collect();
            let mut got = String::new();
            outline(&blocks, 0, &mut got);
            let id = format!("{stem}: {}", c.name);
            let known = KNOWN_GAPS.contains(&id.as_str());
            let pass = tidy(&got) == tidy(&c.expect);
            passed += usize::from(pass);
            if pass && known {
                wrong.push(format!("{id}: passes now, take it off KNOWN_GAPS"));
            } else if !pass && !known {
                wrong.push(format!("{id}\n--- want\n{}--- got\n{got}", c.expect));
            }
        }
        let _ = writeln!(report, "{stem:<12} {passed:>3} / {}", cases.len());
        good += passed;
        all += cases.len();
    }
    println!("{report}{:<12} {good:>3} / {all}", "total");
    assert!(
        wrong.is_empty(),
        "{} wrong:\n\n{}",
        wrong.len(),
        wrong.join("\n")
    );
}

#[test]
fn formulas_from_other_apps_render() {
    use rmdv::{diagram::render_blocking, theme::Palette};
    let formulas = include_str!("compat/formulas.txt");
    let (mut good, mut all, mut wrong) = (0, 0, Vec::new());
    for tex in formulas.lines() {
        all += 1;
        let shown = render_blocking(DiagramKind::Math, tex, &Palette::ONE_LIGHT, "Inter");
        good += usize::from(shown.is_ok());
        let known = UNREADABLE_FORMULAS.contains(&tex);
        match shown {
            Ok(_) if known => wrong.push(format!("{tex}: renders now, take it off the list")),
            Err(e) if !known => wrong.push(format!("{tex}: {e}")),
            _ => {}
        }
    }
    println!("formulas     {good:>3} / {all}");
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}
