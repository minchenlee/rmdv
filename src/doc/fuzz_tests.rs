//! Editing reliability checks over a corpus (`tests/fixtures/editing/`).
//!
//! `rich_fuzz_fidelity_*` edits one character at every caret position of the
//! corpus and demands that the file changes by that character only.
//! `rich_fuzz_random_*` runs random editing sessions and checks after every
//! step that the written file reads back as the model (text, styles, links,
//! nesting, task boxes, tables) and that undo and redo give the exact bytes
//! back. A failure is shrunk to a short list of steps.
//!
//! Environment: `RMDV_FUZZ_ROUNDS` (sessions per start document),
//! `RMDV_FUZZ_SEED`.

use std::collections::{BTreeMap, HashSet};
use std::panic::{catch_unwind, AssertUnwindSafe};

use super::tests::doc;
use super::*;

const CORPUS: &[(&str, &str)] = &[
    (
        "vault-note",
        include_str!("../../tests/fixtures/editing/vault-note.md"),
    ),
    (
        "readme",
        include_str!("../../tests/fixtures/editing/readme.md"),
    ),
    (
        "chinese",
        include_str!("../../tests/fixtures/editing/chinese.md"),
    ),
    (
        "exported-page",
        include_str!("../../tests/fixtures/editing/exported-page.md"),
    ),
];

// ---- Fidelity: one keystroke changes one character of the file.

/// The part of `old` that an edit replaced and what it put there.
fn diff<'a>(old: &'a str, new: &'a str) -> (&'a str, &'a str) {
    let mut a = old
        .bytes()
        .zip(new.bytes())
        .take_while(|(x, y)| x == y)
        .count();
    while !old.is_char_boundary(a) || !new.is_char_boundary(a) {
        a -= 1;
    }
    let most = old.len().min(new.len()) - a;
    let mut b = old
        .bytes()
        .rev()
        .zip(new.bytes().rev())
        .take(most)
        .take_while(|(x, y)| x == y)
        .count();
    while !old.is_char_boundary(old.len() - b) || !new.is_char_boundary(new.len() - b) {
        b -= 1;
    }
    (&old[a..old.len() - b], &new[a..new.len() - b])
}

/// Types `x` at every caret position of every text leaf.
#[test]
fn rich_fuzz_fidelity_one_keystroke_changes_one_character() {
    let (mut edits, mut bad) = (0, Vec::new());
    for (name, src) in CORPUS {
        let base = doc(src);
        for n in base.nodes().iter().filter(|n| n.is_text()) {
            let text = n.rich().unwrap().text();
            for (at, _) in text.char_indices().chain([(text.len(), ' ')]) {
                let mut d = doc(src);
                let id = d.nodes()[base.index_of(n.id()).unwrap()].id();
                d.set_selection(Some(Selection::caret(Pos { node: id, byte: at })));
                d.insert_text("x");
                let new = d.markdown();
                edits += 1;
                let (was, now) = diff(src, &new);
                // The character may make syntax of what was text next to
                // it (`*x*`): one or two backslashes may come with it.
                // `~a~` must become `x~~a~~`.
                // What is no footnote any more needs a blank line before it.
                let note = n.raw().starts_with("[^");
                let extra = ['\\', '~', if note { '\n' } else { '~' }];
                let (was_plain, now_plain) = (was.replace(extra, ""), now.replace(extra, ""));
                let slashes = now.matches(extra).count() - was.matches(extra).count();
                // A link named by its target gets a text of its own.
                let named = was.is_empty() && now.starts_with('|') && now.contains('x');
                // So does one named by its text: `[a]` becomes `[xa][a]`.
                let label = was.is_empty() && now.contains('x') && now.contains("][");
                let ok =
                    named || label || slashes <= 2 && diff(&was_plain, &now_plain) == ("", "x");
                if !ok {
                    bad.push(format!("{name}: {was:?} -> {now:?}"));
                }
            }
        }
    }
    println!(
        "fidelity: {} of {edits} keystrokes changed other text",
        bad.len()
    );
    bad.dedup();
    assert!(bad.is_empty(), "{}", bad[..bad.len().min(40)].join("\n"));
}

/// Paragraphs that can only be edited as source.
#[test]
fn rich_fuzz_corpus_paragraphs_are_editable() {
    let (mut text, mut opaque) = (0, Vec::new());
    for (_, src) in CORPUS {
        for n in doc(src).nodes() {
            text += n.is_text() as usize;
            if n.is_opaque() {
                opaque.push(n.raw().to_string());
            }
        }
    }
    println!("{text} text leaves, {} opaque: {opaque:#?}", opaque.len());
}

// ---- Random sessions.

struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 24) as u32
    }
}

/// One step: what to do and the numbers it picks its places with.
#[derive(Clone, Copy)]
struct Step {
    op: u32,
    a: u32,
    b: u32,
    c: u32,
}

const TYPED: &[&str] = &[
    "![[Note]]",
    "a",
    "x",
    " ",
    "  ",
    "word",
    "中",
    "，",
    "「引號」",
    "（",
    "）",
    "。",
    "é",
    "👨‍👩‍👧‍👦",
    "*",
    "**",
    "_",
    "`",
    "~",
    "~~",
    "$",
    "$$",
    "|",
    "\\",
    "!",
    "[",
    "]",
    "(",
    ")",
    "<",
    ">",
    "&",
    "#",
    "-",
    "+",
    "=",
    ".",
    ":",
    "\"",
    "1. ",
    "- ",
    "# ",
    "> ",
    "[ ] ",
    "---",
    "``` ",
    "**b**",
    "*i*",
    "`c`",
    "~~s~~",
    "**粗體**",
    "[t](http://u)",
    "[[Note]]",
    "[^1]",
    "[!NOTE]",
    "[[Note|a name]]",
    "==marked==",
    "==",
    ":smile:",
    "H~2~O",
    "[^1]: a note",
    "<b>",
    "<!-- ",
    "&amp;",
    "&#35;",
    "\\*",
    "C:\\new",
    "http://a.b/c_d?x=1&y=2",
    "$x$",
    "| a | b |",
    "===",
    "＊＊全形＊＊",
    "[t][ref]",
    "[Ref][]",
    "$x^2$",
    "$a_1+b$",
];

const PASTED: &[&str] = &[
    "plain",
    "two\nlines",
    "win\r\nlines\r\n",
    "**not** rendered",
    "- a\n- b\n",
    "- a\n  - b\n\n    c\n- d\n",
    "1. a\n2. b\n",
    "3) a\n4) b\n",
    "- [ ] t\n- [x] u\n",
    "# H\n\npara *em*\n",
    "> q1\n> q2\n\nend",
    "```rust\nfn a() {}\n```\n",
    "| a | b |\n|---|---|\n| 1 | 2 |\n",
    "p1\n\np2\n\n\np3\n",
    "---\ntitle: x\n---\n\nbody\n",
    "[r]: http://r\n\nsee [r]\n",
    "[only]: http://def\n",
    "    code\n\ntext\n",
    "$$\nx\n$$\n",
    "<div>\nhi\n</div>\n",
    "\n\nlead\n",
    "tab\tbed\u{a0}nbsp",
    "多行\n中文\n貼上",
    "http://x.y/z",
    "* * *\n",
    "![a](b.png)\n",
    "a  \nb\\\nc\n\nd",
    "[the *text*][ref] and [ref]\n\n[ref]: http://other \"T\"\n",
    "a $x^2$ and \\(y\\) b\n",
    "<http://auto.link> [t](u \"Title\")\n",
    "$x^2$",
];

const MARKS: &[MarkKind] = &[
    MarkKind::Highlight,
    MarkKind::Bold,
    MarkKind::Italic,
    MarkKind::Strike,
    MarkKind::Code,
];

const CHANGES: &[Option<BlockChange>] = &[
    None,
    Some(BlockChange::Bullet),
    Some(BlockChange::Ordered),
    Some(BlockChange::Task),
    Some(BlockChange::Quote),
    Some(BlockChange::Heading(1)),
    Some(BlockChange::Heading(3)),
];

const KINDS: &[BlockKind] = &[
    BlockKind::Paragraph,
    BlockKind::Heading(2),
    BlockKind::Bullet,
    BlockKind::Ordered,
    BlockKind::Task,
    BlockKind::Quote,
    BlockKind::Code,
    BlockKind::Rule,
];

fn pick<T: Copy>(xs: &[T], n: u32) -> T {
    xs[n as usize % xs.len()]
}

/// The char boundary number `n` of `s`, wrapped around.
fn spot(s: &str, n: u32) -> usize {
    let ends: Vec<usize> = s.char_indices().map(|c| c.0).chain([s.len()]).collect();
    // The ends of a text are where most edits are, and most bugs.
    match n % 8 {
        0 => 0,
        1 | 2 => s.len(),
        _ => ends[(n / 8) as usize % ends.len()],
    }
}

/// Runs one step; returns a line for the failure report.
fn run(d: &mut Document, s: Step) -> String {
    let texts: Vec<NodeId> = d
        .nodes()
        .iter()
        .filter(|n| n.is_text())
        .map(|n| n.id())
        .collect();
    let all = d.nodes().len() as u32;
    let any = d.nodes()[(s.a % all) as usize].id();
    let place = |d: &Document, a: u32, b: u32| -> Option<Pos> {
        let node = *texts.get(a as usize % texts.len().max(1))?;
        let byte = spot(d.node(node)?.rich()?.text(), b);
        Some(Pos { node, byte })
    };
    let Some(p) = place(d, s.a, s.b) else {
        return "nothing (no text)".into();
    };
    let near = |d: &Document| -> Pos {
        // A second end up to two leaves away.
        place(d, (s.a % texts.len() as u32) + s.c % 3, s.c / 3).unwrap_or(p)
    };
    let caret = |d: &mut Document, p: Pos| d.set_selection(Some(Selection::caret(p)));
    match s.op % 32 {
        0..=6 => {
            // One character at a time, as the surface sends them.
            if s.op % 32 < 5 || d.selection().is_none() {
                caret(d, p);
            }
            let t = pick(TYPED, s.c);
            for c in t.chars() {
                d.insert_text(c.encode_utf8(&mut [0; 4]));
            }
            format!("type {t:?} at {p:?}")
        }
        7 => {
            // An input method commits several characters at once.
            caret(d, p);
            let t = pick(TYPED, s.c);
            d.insert_text(t);
            format!("commit {t:?} at {p:?}")
        }
        8 | 9 => {
            caret(d, p);
            if p.byte == 0 {
                d.join_backward();
            } else {
                let text = d.node(p.node).unwrap().rich().unwrap().text();
                let byte = text[..p.byte].char_indices().last().unwrap().0;
                d.delete(Some(Pos { byte, ..p }));
            }
            format!("backspace at {p:?}")
        }
        10 => {
            let byte = d.node(p.node).unwrap().rich().unwrap().len();
            caret(d, Pos { byte, ..p });
            d.join_forward();
            format!("delete at the end of {:?}", p.node)
        }
        11..=13 => {
            caret(d, p);
            d.split();
            format!("enter at {p:?}")
        }
        14 => {
            caret(d, p);
            d.insert_line_break();
            format!("shift-enter at {p:?}")
        }
        15 => {
            let q = near(d);
            d.set_selection(Some(Selection { anchor: p, head: q }));
            d.delete(None);
            format!("delete {p:?}..{q:?}")
        }
        16 => {
            let q = near(d);
            d.set_selection(Some(Selection { anchor: p, head: q }));
            let t = pick(TYPED, s.a ^ s.b);
            d.insert_text(t);
            format!("type {t:?} over {p:?}..{q:?}")
        }
        17..=19 => {
            let byte = spot(d.node(p.node).unwrap().rich().unwrap().text(), s.c);
            let q = if s.op % 32 == 19 {
                near(d)
            } else {
                Pos { byte, ..p }
            };
            d.set_selection(Some(Selection { anchor: p, head: q }));
            let m = pick(MARKS, s.a ^ s.c);
            d.toggle_mark(m);
            format!("toggle {m:?} on {p:?}..{q:?}")
        }
        20 => {
            let q = near(d);
            d.set_selection(Some(Selection { anchor: p, head: q }));
            let to = pick(CHANGES, s.b ^ s.c);
            d.set_block(to);
            format!("set_block {to:?} on {p:?}..{q:?}")
        }
        21 => {
            caret(d, p);
            if s.c.is_multiple_of(3) {
                d.outdent();
                format!("outdent {p:?}")
            } else {
                d.indent();
                format!("indent {p:?}")
            }
        }
        22 => {
            caret(d, p);
            d.toggle_task(None);
            format!("toggle task {p:?}")
        }
        23 | 24 => {
            let q = if s.b.is_multiple_of(3) { near(d) } else { p };
            d.set_selection(Some(Selection { anchor: p, head: q }));
            let t = pick(PASTED, s.c);
            d.paste(t, None);
            format!("paste {t:?} over {p:?}..{q:?}")
        }
        25 => {
            let q = near(d);
            d.set_selection(Some(Selection { anchor: p, head: q }));
            let Some(f) = d.copy_fragment() else {
                return "copy nothing".into();
            };
            let to = place(d, s.b, s.a).unwrap_or(p);
            caret(d, to);
            d.paste(f.plain(), Some(&f));
            format!("copy {p:?}..{q:?}, paste at {to:?}")
        }
        26 => {
            let byte = spot(d.node(p.node).unwrap().rich().unwrap().text(), s.c);
            let q = Pos { byte, ..p };
            d.set_selection(Some(Selection { anchor: p, head: q }));
            let url = pick(&["http://u/(a)", "a b.md", "x|y", "#h", "u_*"], s.a);
            if p == q {
                d.insert_link("link", url);
            } else {
                d.set_link(url);
            }
            format!("link {url:?} on {p:?}..{q:?}")
        }
        27 => {
            caret(d, p);
            match s.c % 4 {
                0 => {
                    d.move_unit(-1);
                    format!("move up {p:?}")
                }
                1 => {
                    d.move_unit(1);
                    format!("move down {p:?}")
                }
                2 => {
                    d.duplicate_unit();
                    format!("duplicate {p:?}")
                }
                _ => {
                    d.delete_unit();
                    format!("delete unit {p:?}")
                }
            }
        }
        28 => {
            caret(d, p);
            let k = pick(KINDS, s.c);
            if s.b.is_multiple_of(2) {
                d.convert(k);
                format!("convert {p:?} to {k:?}")
            } else {
                d.insert_block(k);
                format!("insert {k:?} at {p:?}")
            }
        }
        29 | 30 => rich_block(d, any, s),
        _ => {
            if s.c.is_multiple_of(3) {
                d.undo();
                d.undo();
                d.redo();
                "undo, undo, redo".into()
            } else {
                d.undo();
                "undo".into()
            }
        }
    }
}

/// An edit of a code block, a diagram or a table, when the leaf is one.
fn rich_block(d: &mut Document, id: NodeId, s: Step) -> String {
    let kind = d.node(id).unwrap().kind().clone();
    let t = pick(TYPED, s.c);
    match kind {
        Kind::Code { text, .. } => {
            let at = spot(&text, s.b);
            let t = pick(&["\n", "\n\n", "```", "~~~", "    ", "\t", "x", "中"], s.c);
            d.edit_block_text(id, at..at, t);
            format!("code {id:?}: {t:?} at {at}")
        }
        Kind::Diagram { source, .. } => {
            let at = spot(&source, s.b);
            d.edit_block_text(id, at..at, t);
            format!("diagram {id:?}: {t:?} at {at}")
        }
        Kind::Table(table) => {
            let cell = CellPos {
                row: s.b as usize % table.row_count(),
                col: (s.b >> 8) as usize % table.cols(),
            };
            let at = spot(table.cell(cell).unwrap().text(), s.b >> 4);
            match s.a % 11 {
                0..=4 => {
                    for (k, c) in t.char_indices() {
                        let len = |d: &Document| {
                            d.node(id)
                                .unwrap()
                                .table()
                                .unwrap()
                                .cell(cell)
                                .unwrap()
                                .len()
                        };
                        let at = (at + k).min(len(d));
                        d.edit_cell(id, cell, at..at, c.encode_utf8(&mut [0; 4]));
                    }
                    format!("cell {cell:?}: {t:?} at {at}")
                }
                5 => {
                    d.insert_row(id, cell.row);
                    format!("insert row {}", cell.row)
                }
                6 => {
                    d.insert_col(id, cell.col);
                    format!("insert col {}", cell.col)
                }
                7 => {
                    d.delete_row(id, cell.row);
                    format!("delete row {}", cell.row)
                }
                8 => {
                    d.delete_col(id, cell.col);
                    format!("delete col {}", cell.col)
                }
                9 => {
                    let to = (s.c as usize) % (table.row_count() + 1);
                    d.move_row(id, cell.row, to);
                    format!("move row {} before {to}", cell.row)
                }
                _ => {
                    d.set_table_selection(Some(TableSelection {
                        node: id,
                        cell,
                        anchor: 0,
                        head: at,
                    }));
                    let m = pick(MARKS, s.c);
                    d.toggle_mark(m);
                    format!("cell {cell:?}: toggle {m:?} on 0..{at}")
                }
            }
        }
        _ => "nothing (no rich block)".into(),
    }
}

/// Text and styles as they look: blanks at the edges of a line and the
/// style of a blank do not show, and a run of blanks counts as one.
fn look(r: &Rich) -> Vec<(char, u8, String)> {
    let mut out: Vec<(char, u8, String)> = Vec::new();
    for (range, m) in r.runs() {
        let style = m.bold as u8
            | (m.italic as u8) << 1
            | (m.strike as u8) << 2
            | (m.code as u8) << 3
            | (m.highlight as u8) << 4;
        let mut link = m.link.as_deref().unwrap_or_default().to_string();
        link.push_str(m.title());
        if m.form.as_deref().is_some_and(|f| f.by == LinkBy::Embed) {
            link.push('!');
        }
        link.push_str(m.math.as_deref().unwrap_or_default());
        for c in r.text()[range].chars() {
            match c {
                ' ' | '\t' => {
                    if out.last().is_some_and(|l| !matches!(l.0, ' ' | '\n')) {
                        out.push((' ', 0, String::new()));
                    }
                }
                '\n' => {
                    while out.last().is_some_and(|l| l.0 == ' ') {
                        out.pop();
                    }
                    if !out.is_empty() {
                        out.push(('\n', 0, String::new()));
                    }
                }
                c => out.push((c, style, link.clone())),
            }
        }
    }
    while out.last().is_some_and(|l| matches!(l.0, ' ' | '\n')) {
        out.pop();
    }
    out
}

/// What a reader sees of each leaf, and where the leaf sits: for each
/// container what it is and whether the leaf before is in it too.
/// `numbered`: with the numbers of ordered items.
fn view(d: &Document, numbered: &mut bool) -> Vec<String> {
    let show = |r: &Rich| {
        let mut s = String::new();
        let mut last = (0, String::new());
        for (c, style, link) in look(r) {
            if !c.is_whitespace() && (style, &link) != (last.0, &last.1) {
                s.push_str(&format!("⟨{style:x}{link}⟩"));
                last = (style, link);
            }
            s.push(c);
        }
        s
    };
    let mut out = Vec::new();
    let mut prev: Vec<u64> = Vec::new();
    // Lists in a quote or an item with only an empty paragraph between them
    // are one list in the file. (`first`, `second`)
    let mut joined: Vec<(u64, u64)> = Vec::new();
    let mut last: Option<(usize, &Node)> = None;
    for (i, n) in d.nodes().iter().enumerate() {
        let starts_item = d.item_markers(i).last().is_some_and(Option::is_some);
        if !starts_item
            && n.callout().is_none()
            && n.role() == Some(Role::Paragraph)
            && look(n.rich().unwrap()).is_empty()
        {
            continue; // Writes nothing.
        }
        let mut place = String::new();
        let mut path = n.path();
        if n.callout().is_none() && n.rich().is_some_and(|r| look(r).is_empty()) {
            // An empty quote in an item is written as an empty item.
            while path.len() > 1 && matches!(path.last(), Some(Container::Quote { .. })) {
                path = &path[..path.len() - 1];
            }
        }
        if let Some((l, m)) = last.filter(|l| l.0 + 1 < i) {
            let same = |(x, y): &(&Container, &Container)| x.key() == y.key();
            let k = m.path().iter().zip(path).take_while(same).count();
            let ordered = |n: &[Container]| match n.get(k) {
                Some(Container::List { ordered, .. }) => Some(*ordered),
                _ => None,
            };
            let gap = d.nodes()[l..i]
                .iter()
                .all(|n| n.gap().trim_matches([' ', '>', '\n']).is_empty());
            let marker = |n: &Node| {
                let list = n.path().get(k)?.key();
                let all = d.nodes().iter();
                all.filter(|n| n.path().get(k).is_some_and(|c| c.key() == list))
                    .filter_map(|n| n.syntax.levels.get(k + 1))
                    .find(|l| l.first != l.cont)
                    .and_then(|l| l.first.trim_end().chars().last())
            };
            let same = ordered(path) == ordered(m.path()) && marker(n) == marker(m);
            if k > 0 && gap && ordered(path).is_some() && same {
                *numbered = false; // The surface counts them apart.
                joined.push((m.path()[k].key(), path[k].key()));
            }
        }
        last = Some((i, n));
        let key = |c: &Container| {
            let k = c.key();
            joined.iter().rev().find(|j| j.1 == k).map_or(k, |j| j.0)
        };
        for (k, c) in path.iter().enumerate() {
            place.push_str(match c {
                Container::Quote { .. } => ">",
                Container::List { ordered: true, .. } => "1",
                Container::List { .. } => "-",
                Container::Item { .. } => "",
            });
            if prev.get(k) == Some(&key(c)) {
                place.push('~');
            }
        }
        prev = path.iter().map(key).collect();
        let body = match n.kind() {
            // Its note is drawn there once it is read again.
            Kind::Text {
                role: Role::Paragraph,
                rich,
            } if d.format().only_embeds(rich) => {
                format!("Opaque {:?}", d.block_source(n.id()))
            }
            Kind::Text { role, rich } => {
                let empty = look(rich).is_empty();
                let task = n.task().filter(|_| !empty);
                let callout = n.callout().map_or(String::new(), |c| format!("[!{c}] "));
                format!("{role:?} {task:?} {callout}{}", show(rich))
            }
            Kind::Table(t) => {
                let rows: Vec<Vec<String>> = std::iter::once(&t.head)
                    .chain(&t.rows)
                    .map(|r| r.iter().map(show).collect())
                    .collect();
                format!("{:?} {rows:?}", t.align)
            }
            Kind::Opaque => format!("Opaque {:?}", d.block_source(n.id())),
            k => format!("{k:?}"),
        };
        // The numbers that the surface shows.
        let numbers: Vec<u64> = d
            .item_markers(i)
            .into_iter()
            .flatten()
            .filter_map(|m| match m.marker {
                Marker::Number(n) => Some(n),
                Marker::Bullet => None,
            })
            .collect();
        out.push(format!("{place} {numbers:?} {body}"));
    }
    if !*numbered {
        for s in &mut out {
            let from = s.find('[').unwrap();
            let to = s.find(']').unwrap();
            s.replace_range(from..=to, "[]");
        }
    }
    out
}

/// Styles that overlap in the middle of a word have no spelling in Markdown;
/// one of them is dropped then. Rare enough to be allowed once in a while.
const STYLE_LOST: &str = "a style was lost";

/// A line of `view` with the links but without the styles.
fn no_styles(s: &str) -> String {
    let mut out = String::new();
    let mut last = "";
    for (k, part) in s.split('⟨').enumerate() {
        let Some((mark, text)) = part.split_once('⟩').filter(|_| k > 0) else {
            out.push_str(part);
            continue;
        };
        let link = mark.get(1..).unwrap_or("");
        if link != last {
            out.push_str(&format!("⟨{link}⟩"));
            last = link;
        }
        out.push_str(text);
    }
    out
}

fn first_difference(a: &[String], b: &[String]) -> String {
    let k = a.iter().zip(b).take_while(|(x, y)| x == y).count();
    format!("model: {:?}\nfile:  {:?}", a.get(k), b.get(k))
}

/// Runs `steps` on `start`. `Err`: the kind of failure and the report.
fn session(start: &str, steps: &[Step]) -> Result<(), (&'static str, String)> {
    let mut log: Vec<String> = Vec::new();
    let result = catch_unwind(AssertUnwindSafe(|| {
        let mut d = doc(start);
        let mut now = d.markdown();
        for s in steps {
            log.push(run(&mut d, *s));
            let before = std::mem::replace(&mut now, d.markdown());
            let mut ids = HashSet::new();
            for n in d.nodes() {
                if !ids.insert(n.id()) || !n.rich().is_none_or(Rich::is_valid) {
                    return Err(("invalid model", format!("{n:?}")));
                }
            }
            if let Some(sel) = d.selection() {
                for p in [sel.anchor, sel.head] {
                    let ok = d.node(p.node).is_some_and(|n| match n.kind() {
                        Kind::Text { rich, .. } => rich.text().is_char_boundary(p.byte),
                        Kind::Code { text, .. } | Kind::Diagram { source: text, .. } => {
                            text.is_char_boundary(p.byte)
                        }
                        _ => true,
                    });
                    if !ok {
                        return Err(("caret outside the text", format!("{p:?}")));
                    }
                }
            }
            if now.contains("![[") {
                continue; // Typed, an embed is text until the file is read.
            }
            let mut numbered = true;
            let model = view(&d, &mut numbered);
            let file = view(&doc(&now), &mut numbered);
            let plain = |v: &[String]| v.iter().map(|s| no_styles(s)).collect::<Vec<_>>();
            if model != file && plain(&model) == plain(&file) {
                return Err((STYLE_LOST, first_difference(&model, &file)));
            }
            if model != file {
                return Err((
                    "the file reads differently",
                    format!(
                        "{}\nbefore:\n{before}\nafter:\n{now}",
                        first_difference(&model, &file)
                    ),
                ));
            }
        }
        // Undo to the start and redo to the end, byte for byte.
        let mut states = vec![now.clone()];
        while d.undo().is_some() {
            states.push(d.markdown());
        }
        if states.last().unwrap() != start {
            return Err(("undo", format!("{:?}", diff(start, states.last().unwrap()))));
        }
        while let Some(want) = states.pop() {
            if d.markdown() != want {
                return Err(("redo", format!("{:?}", diff(&want, &d.markdown()))));
            }
            d.redo();
        }
        Ok(())
    }));
    match result {
        Ok(Ok(())) => Ok(()),
        Ok(Err((kind, report))) => Err((kind, format!("{}\n{report}", log.join("\n")))),
        Err(p) => {
            let why = p
                .downcast_ref::<String>()
                .cloned()
                .or_else(|| p.downcast_ref::<&str>().map(|s| s.to_string()))
                .unwrap_or_default();
            Err(("panic", format!("{}\n{why}", log.join("\n"))))
        }
    }
}

/// The start as small and the steps as few as still fail the same way.
fn shrink(start: &str, steps: &[Step], kind: &str) -> (String, Vec<Step>) {
    let (mut start, mut steps) = (start.to_string(), steps.to_vec());
    let fails = |start: &str, steps: &[Step]| session(start, steps).is_err_and(|e| e.0 == kind);
    for _ in 0..4 {
        let size = (start.len(), steps.len());
        let mut k = 0;
        while k < steps.len() {
            let mut fewer = steps.clone();
            fewer.remove(k);
            if fails(&start, &fewer) {
                steps = fewer;
            } else {
                k += 1;
            }
        }
        for chunk in [8, 3, 1] {
            let mut k = 0;
            loop {
                let lines: Vec<&str> = start.split_inclusive('\n').collect();
                if k >= lines.len() {
                    break;
                }
                let end = (k + chunk).min(lines.len());
                let less = lines[..k].concat() + &lines[end..].concat();
                if fails(&less, &steps) {
                    start = less;
                } else {
                    k += 1;
                }
            }
        }
        if (start.len(), steps.len()) == size {
            break;
        }
    }
    (start, steps)
}

const SMALL: &[&str] = &[
    "",
    "para\n",
    "no line end",
    "one two\nthree four\n\n- a\n- b\n",
    "- a\n  - b\n    - c\n  - d\n- e\n",
    "1. one\n2. two\n\n   more\n3. three\n",
    "- [ ] task\n- [x] done\n  - [ ] sub\n",
    "> quote **bold**\n> > inner\n>\n> - item\n",
    "Title\n=====\ntext *em* and **b** `c` [l](u)\n\n# H\n## H2 ##\nafter\n",
    "a\n\n```rust\ncode\n```\n\n| a | b |\n|---|:-:|\n| 1 | 2 |\n\nz\n",
    "win\r\nline\r\n\r\n- a\r\n- b\r\n\r\nend\r\n",
    "* a\n\n* b\n\n  c\n\n      code\n\n---\n\n+ d\n",
    "中文**粗體**，「引號」*斜體*。\n\n第二段\n",
    "> [!NOTE] A title\n> the *text*\n> goes on\n>\n> - item\n\nafter\n",
    "- a\n\n  > [!tip]\n  > text\n\n> [!warning]\n>\n> apart\n> > [!x]Tight\n",
    "See [[Note]], [[Dir/B#c|b]] and ==mark== :smile: H~2~O[^1].\n\n[^1]: The *note*.\n[^b]: Two\n",
    "| [[A\\|b]] | ==x== |\n|---|---|\n| :+1: | [^1] |\n",
    "See [the *text*][ref], [Ref] and [ref][].\n\n[ref]: http://r/a \"A title\"\n",
    "- a [link](u \"t\") b\n- <http://auto.link> and [b][x y]\n\n[x y]: <a b.md>\n\nend\n",
    "Let $x^2$ be **$a_1$** or \\(f(x)\\).\n\n# Of $E=mc^2$\n\n> $5 and $6, $\\alpha$中文\n",
    "See ![[Note]] and ![[N#h|b]] here.\n\n![[Note]]\n\n- ![[a]]\n- ![[b]] c\n\nend\n",
    "$x$ $x$ and **$x$** $x$ $y$\n",
    "| $x_1$ | [ref] |\n|---|---|\n| a $b$ c | [t][ref] |\n\n[ref]: #r\n",
];

fn rounds(default: u64) -> u64 {
    std::env::var("RMDV_FUZZ_ROUNDS")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(default)
}

/// Runs the sessions on all cores; returns the failures by kind.
fn campaign(starts: &[&str], rounds: u64, len: usize) {
    let seed: u64 = std::env::var("RMDV_FUZZ_SEED")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(1);
    std::panic::set_hook(Box::new(|_| {}));
    let threads = std::thread::available_parallelism().map_or(4, |n| n.get()) as u64;
    let mut failed: Vec<(String, Vec<Step>, &'static str)> = std::thread::scope(|scope| {
        let hands: Vec<_> = (0..threads)
            .map(|t| {
                scope.spawn(move || {
                    let mut failed = Vec::new();
                    for (k, start) in starts.iter().enumerate() {
                        for round in (t..rounds).step_by(threads as usize) {
                            let mut rng = Rng(seed
                                .wrapping_mul(0x9e37_79b9_7f4a_7c15)
                                .wrapping_add(round * 1_000_003 + k as u64)
                                | 1);
                            for _ in 0..8 {
                                rng.next();
                            }
                            let steps: Vec<Step> = (0..len)
                                .map(|_| Step {
                                    op: rng.next(),
                                    a: rng.next(),
                                    b: rng.next(),
                                    c: rng.next(),
                                })
                                .collect();
                            if let Err((kind, _)) = session(start, &steps) {
                                failed.push((start.to_string(), steps, kind));
                            }
                        }
                    }
                    failed
                })
            })
            .collect();
        hands.into_iter().flat_map(|h| h.join().unwrap()).collect()
    });
    let mut kinds: BTreeMap<&str, usize> = BTreeMap::new();
    for f in &failed {
        *kinds.entry(f.2).or_default() += 1;
    }
    let total = rounds * starts.len() as u64;
    let lost = kinds.get(STYLE_LOST).copied().unwrap_or(0);
    println!(
        "{} of {total} sessions of {len} steps failed: {kinds:?}",
        failed.len()
    );
    if (lost as u64) <= 1 + total / 1000 {
        failed.retain(|f| f.2 != STYLE_LOST);
    }
    let mut reports: Vec<String> = failed
        .iter()
        .take(200)
        .map(|(start, steps, kind)| {
            let (start, steps) = shrink(start, steps, kind);
            let (kind, report) = session(&start, &steps).unwrap_err();
            format!("==== {kind}\nstart: {start:?}\n{report}")
        })
        .collect();
    // One report for each list of steps, the shortest first.
    reports.sort_by_key(String::len);
    let mut seen = HashSet::new();
    reports.retain(|r| {
        let steps: Vec<&str> = r
            .lines()
            .skip(2)
            .take_while(|l| !l.starts_with("model:"))
            .map(|l| l.split(" Pos").next().unwrap())
            .collect();
        seen.insert(steps.join(";"))
    });
    let _ = std::panic::take_hook();
    assert!(
        failed.is_empty(),
        "{}",
        reports[..reports.len().min(12)].join("\n\n")
    );
}

#[test]
fn rich_fuzz_random_sessions_on_small_documents() {
    campaign(SMALL, rounds(40), 12);
}

#[test]
fn rich_fuzz_random_sessions_on_the_corpus() {
    let starts: Vec<&str> = CORPUS.iter().map(|c| c.1).collect();
    campaign(&starts, rounds(40), 12);
}
