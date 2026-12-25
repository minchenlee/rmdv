//! Compatibility corpus: what notes written or exported by other apps must
//! look like once rmdv has read them.
//!
//! Each `tests/compat/*.md` file holds cases: a `##` name, a `md` fence with
//! the source, and an `expect` fence with the outline [`outline`] prints.
//! Cases listed in [`KNOWN_GAPS`] are read wrong today; the test fails when
//! one starts to pass, so the list and `docs/compatibility.md` stay true.
//!
//! `cargo test --test compat -- --nocapture` prints the score per file.

use rmdv::ast::{Align, Block, DiagramKind, Inline, InlineTag, ListItem};
use std::fmt::Write as _;

/// `file: case name`.
const KNOWN_GAPS: &[&str] = &["obsidian: note embed"];

/// Formulas in `formulas.txt` that do not render: the reader shows their
/// source with an error.
const UNREADABLE_FORMULAS: &[&str] = &[
    r"\cancel{x} \bcancel{y} \xcancel{z}",
    r"\begin{CD} A @>a>> B \end{CD}",
    r"\dv{y}{x} \pdv{f}{x} \abs{x} \norm{x} \qty(x)",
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
