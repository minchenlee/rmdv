//! `rich_doc` tests: round trip, edit locality, history, identity, input
//! rules. Every test name starts with `rich_doc` (spec 10).

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use super::*;

pub(super) fn md() -> Arc<dyn Format> {
    Arc::new(Markdown)
}

pub(super) fn doc(src: &str) -> Document {
    Document::parse(src, md())
}

pub(super) fn fixtures() -> Vec<PathBuf> {
    fn walk(dir: &Path, out: &mut Vec<PathBuf>) {
        let Ok(entries) = std::fs::read_dir(dir) else {
            return;
        };
        for e in entries.flatten() {
            let p = e.path();
            if p.is_dir() {
                walk(&p, out);
            } else if p.extension().is_some_and(|x| x == "md") {
                out.push(p);
            }
        }
    }
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut out = Vec::new();
    walk(&root.join("demo"), &mut out);
    walk(&root.join("tests"), &mut out);
    out.sort();
    out
}

pub(super) fn text_ids(d: &Document) -> Vec<NodeId> {
    d.nodes()
        .iter()
        .filter(|n| n.is_text())
        .map(|n| n.id())
        .collect()
}

pub(super) fn caret(d: &mut Document, id: NodeId, byte: usize) {
    d.set_selection(Some(Selection::caret(Pos { node: id, byte })));
}

pub(super) fn caret_end(d: &mut Document, i: usize) {
    let n = &d.nodes()[i];
    let (id, len) = (n.id(), n.rich().unwrap().len());
    caret(d, id, len);
}

pub(super) fn select(d: &mut Document, a: (NodeId, usize), b: (NodeId, usize)) {
    d.set_selection(Some(Selection {
        anchor: Pos {
            node: a.0,
            byte: a.1,
        },
        head: Pos {
            node: b.0,
            byte: b.1,
        },
    }));
}

/// Types one character at a time, as the surface does.
pub(super) fn type_str(d: &mut Document, s: &str) {
    let mut buf = [0u8; 4];
    for c in s.chars() {
        d.insert_text(c.encode_utf8(&mut buf));
    }
}

// ---- Gate 1: round trip.

#[test]
fn rich_doc_round_trip_fixtures() {
    let files = fixtures();
    assert!(files.len() >= 20, "found only {} fixtures", files.len());
    for path in files {
        let src = std::fs::read_to_string(&path).unwrap();
        let mut d = doc(&src);
        assert_eq!(d.markdown(), src, "{}", path.display());
        assert!(d.nodes().iter().all(|n| !n.dirty()));
        // Move the caret through every text position.
        for id in text_ids(&d) {
            let len = d.node(id).unwrap().rich().unwrap().len();
            for byte in [0, len / 2, len] {
                let text = d.node(id).unwrap().rich().unwrap().text();
                let byte = (0..=byte)
                    .rev()
                    .find(|&b| text.is_char_boundary(b))
                    .unwrap();
                caret(&mut d, id, byte);
            }
        }
        d.set_selection(None);
        assert_eq!(d.markdown(), src, "after caret walk: {}", path.display());
        assert!(!d.is_dirty());
        // Offsets tile the text.
        let offsets = d.offsets();
        assert_eq!(*offsets.last().unwrap(), src.len());
    }
}

#[test]
fn rich_doc_fixtures_have_text_nodes() {
    // The adapter must not give up on whole files: most leaves of the
    // fixtures are text.
    let (mut text, mut all) = (0, 0);
    for path in fixtures() {
        let d = doc(&std::fs::read_to_string(&path).unwrap());
        text += d.nodes().iter().filter(|n| n.is_text()).count();
        all += d.nodes().len();
    }
    assert!(text * 2 > all, "{text} text of {all} leaves");
}

#[test]
fn rich_doc_rewrite_keeps_fixture_text() {
    // Writing a text node from the model (as an edit does) and parsing
    // the result gives the same text, for every text leaf of the fixtures.
    // A leaf in a nested list or a quote cannot be parsed alone (M2): it
    // is written in its file instead.
    let mut failures = Vec::new();
    for path in fixtures() {
        let src = std::fs::read_to_string(&path).unwrap();
        let d = doc(&src);
        for (i, node) in d.nodes().iter().enumerate() {
            if !node.is_text() {
                continue;
            }
            let nested = node.path().len() > 2
                || node
                    .path()
                    .iter()
                    .any(|c| matches!(c, Container::Quote { .. }));
            // Nor can a link whose definition is elsewhere.
            let named = node.rich().is_some_and(|r| {
                r.runs()
                    .any(|(_, m)| m.form.as_ref().is_some_and(|f| f.label().is_some()))
            });
            if nested || named {
                let mut whole = doc(&src);
                whole.nodes[i].dirty = true;
                let out = whole.markdown();
                let back = doc(&out);
                let text = |d: &Document| {
                    d.nodes()
                        .get(i)
                        .and_then(|n| n.rich())
                        .map(|r| r.text().to_string())
                };
                if back.nodes().len() != d.nodes().len() || text(&back) != text(&d) {
                    failures.push(format!("{}: {:?} in its file", path.display(), node.raw()));
                }
                continue;
            }
            let mut dirty = node.clone();
            dirty.dirty = true;
            let written = Markdown.write_node(&dirty);
            let back = doc(&written);
            let got = back
                .nodes()
                .iter()
                .find(|n| n.is_text())
                .and_then(|n| n.rich().cloned());
            let want = node.rich().cloned();
            let same_text = got.as_ref().map(|r| r.text()) == want.as_ref().map(|r| r.text());
            if !same_text || back.nodes().len() != 1 {
                failures.push(format!(
                    "{}: {:?} -> {:?}",
                    path.display(),
                    node.raw(),
                    written
                ));
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn rich_doc_round_trip_edge_cases() {
    let cases = [
        "",
        "\n\n",
        "no final newline",
        "# Title\n\nlast line",
        "---\ntitle: x\n---\n# H\n\nbody\n",
        "\u{feff}---\ntitle: x\n---\n\nbody\n",
        "---\nnot: closed\n\nbody\n",
        "# A\r\n\r\npara one\r\nline two\r\n\r\n- a\r\n- b\r\n",
        "-\ttab item\n-\tsecond\n\n\tindented code\n",
        "Setext one\n==========\n\nSetext two\n---\n\nbody\n",
        "## closed ##\n\n#   spaced\n",
        "- a\n\n- loose\n\n- items\n",
        "- a\n  - nested\n- b\n",
        "1. ordered\n2. list\n",
        "> quote\n> more\n",
        "- [ ] task\n- [x] done\n",
        "```rust\nfn main() {}\n```\n",
        "| a | b |\n|---|---|\n| 1 | 2 |\n",
        "para with <span>html</span>\n",
        "[ref]: http://example.com\n\ntext [x][ref]\n",
        "line one  \nhard break\n",
        "trailing spaces   \n\n\n\n",
        "$$\nx^2\n$$\n",
        "term &amp; entity\n",
    ];
    for src in cases {
        let d = doc(src);
        assert_eq!(d.markdown(), src, "{src:?}");
    }
}

#[test]
fn rich_doc_parse_shapes() {
    let d = doc(
        "---\nt: 1\n---\n# H\n\npara *it* **b** `c` ~~s~~ [l](u)\n\n- a\n- b\n\nSet\n===\n\n> q\n",
    );
    assert!(d.prefix().starts_with("---\nt: 1\n---\n"));
    let n = d.nodes();
    assert_eq!(n[0].role(), Some(Role::Heading(1)));
    assert_eq!(n[1].rich().unwrap().text(), "para it b c s l");
    assert!(n[2].is_item() && n[3].is_item());
    assert_eq!(n[2].path()[0], n[3].path()[0]);
    assert_ne!(n[2].path()[1], n[3].path()[1]);
    assert_eq!(n[4].role(), Some(Role::Heading(1)));
    assert!(n[4].syntax().setext);
    // M2: a block quote holds text leaves.
    assert_eq!(n[5].rich().unwrap().text(), "q");
    assert!(matches!(n[5].path(), [Container::Quote { .. }]));
    assert_eq!(d.top_level_blocks(), vec![0..1, 1..2, 2..4, 4..5, 5..6]);
}

#[test]
fn rich_doc_frontmatter_offsets_are_absolute() {
    let src = "---\nt: 1\n---\n# H\n\nbody\n";
    let d = doc(src);
    let off = d.offsets();
    assert_eq!(&src[off[0]..off[0] + 3], "# H");
    assert_eq!(&src[off[1]..off[1] + 4], "body");
}

// ---- Gate 2: edit locality.

/// Lines of `a` and `b` that differ, as a range of line numbers of `a`.
pub(super) fn changed_lines(a: &str, b: &str) -> std::ops::Range<usize> {
    let la: Vec<&str> = a.split_inclusive('\n').collect();
    let lb: Vec<&str> = b.split_inclusive('\n').collect();
    let head = la.iter().zip(&lb).take_while(|(x, y)| x == y).count();
    let tail = la
        .iter()
        .rev()
        .zip(lb.iter().rev())
        .take(la.len().min(lb.len()) - head)
        .take_while(|(x, y)| x == y)
        .count();
    head..la.len() - tail
}

pub(super) fn node_lines(d: &Document, src: &str, i: usize) -> std::ops::Range<usize> {
    let off = d.offsets();
    let start = src[..off[i]].matches('\n').count();
    let n = &d.nodes()[i];
    let end = start + n.raw().trim_end_matches('\n').matches('\n').count() + 1;
    start..end
}

const LOCALITY: &str = "---\ntitle: t\n---\n# Title\n\nFirst para with *emph* and\na manual break.\n\n- one\n- two\n- three\n\n```\ncode\n```\n\nSetext\n------\n\n## Closed ##\n\nLast para\n";

#[test]
fn rich_doc_edit_locality() {
    type Edit = fn(&mut Document, NodeId);
    let edits: Vec<(&str, Edit)> = vec![
        ("type in para", |d, id| {
            caret(d, id, 5);
            d.insert_text("X");
        }),
        ("delete in para", |d, id| {
            caret(d, id, 6);
            d.delete(Some(Pos { node: id, byte: 5 }));
        }),
        ("bold a word", |d, id| {
            select(d, (id, 0), (id, 5));
            d.toggle_mark(MarkKind::Bold);
        }),
        ("type at end", |d, id| {
            let len = d.node(id).unwrap().rich().unwrap().len();
            caret(d, id, len);
            d.insert_text("!");
        }),
    ];
    let src = LOCALITY;
    let base = doc(src);
    for (name, edit) in edits {
        for i in 0..base.nodes().len() {
            if !base.nodes()[i].is_text() {
                continue;
            }
            let mut d = doc(src);
            let id = d.nodes()[i].id();
            edit(&mut d, id);
            let out = d.markdown();
            if out == src {
                continue;
            }
            let lines = node_lines(&base, src, i);
            let changed = changed_lines(src, &out);
            assert!(
                changed.start >= lines.start && changed.end <= lines.end,
                "{name} on node {i}: changed {changed:?}, node {lines:?}\n{out}"
            );
        }
    }
}

#[test]
fn rich_doc_split_and_merge_touch_only_neighbours() {
    let src = LOCALITY;
    let mut d = doc(src);
    let i = d
        .nodes()
        .iter()
        .position(|n| n.raw().starts_with("- two"))
        .unwrap();
    caret_end(&mut d, i);
    d.split();
    type_str(&mut d, "inserted");
    let out = d.markdown();
    assert_eq!(out, src.replace("- two\n", "- two\n- inserted\n"));
    // Backspace at the start of the new item drops the item, then merges.
    let new_id = d.nodes()[i + 1].id();
    caret(&mut d, new_id, 0);
    d.join_backward();
    d.join_backward();
    assert_eq!(d.markdown(), src.replace("- two\n", "- twoinserted\n"));
}

// ---- D7, D8.

#[test]
fn rich_doc_manual_line_breaks_kept() {
    let src = "This paragraph is wrapped\nby hand at a short width\nso that diffs stay small.\n";
    let mut d = doc(src);
    let id = d.nodes()[0].id();
    caret(&mut d, id, "This paragraph is wrapped\nby hand".len());
    d.insert_text(" here");
    assert_eq!(
        d.markdown(),
        "This paragraph is wrapped\nby hand here at a short width\nso that diffs stay small.\n"
    );
    // Deleting the space of a break deletes the break.
    let at = "This paragraph is wrapped".len();
    caret(&mut d, id, at + 1);
    d.delete(Some(Pos { node: id, byte: at }));
    assert_eq!(
        d.markdown(),
        "This paragraph is wrappedby hand here at a short width\nso that diffs stay small.\n"
    );
    // Breaks in a list item keep the continuation indent.
    let mut d = doc("- item text\n  continued\n");
    let id = d.nodes()[0].id();
    caret(&mut d, id, 4);
    d.insert_text("X");
    assert_eq!(d.markdown(), "- itemX text\n  continued\n");
}

#[test]
fn rich_doc_original_markers_kept() {
    let cases = [
        (
            "_under_ and __strong__ end\n",
            0,
            "_under_ and __strong__ end!\n",
        ),
        ("* star item\n* second\n", 0, "* star item!\n* second\n"),
        ("+ plus\n", 0, "+ plus!\n"),
        ("Setext\n======\n", 0, "Setext!\n======\n"),
        ("Two\n---\n", 0, "Two!\n---\n"),
        ("## Closed ##\n", 0, "## Closed! ##\n"),
        ("###   Wide\n", 0, "###   Wide!\n"),
        ("~~gone~~ text\n", 0, "~~gone~~ text!\n"),
        ("a\r\nb\r\n", 0, "a\r\nb!\r\n"),
        ("last line no eol", 0, "last line no eol!"),
    ];
    for (src, i, want) in cases {
        let mut d = doc(src);
        caret_end(&mut d, i);
        d.insert_text("!");
        assert_eq!(d.markdown(), want, "{src:?}");
    }
    // A new item copies its sibling's bullet.
    let mut d = doc("* a\n* b\n");
    caret_end(&mut d, 1);
    d.split();
    d.insert_text("c");
    assert_eq!(d.markdown(), "* a\n* b\n* c\n");
    // New emphasis uses `*`.
    let mut d = doc("word here\n");
    let id = d.nodes()[0].id();
    select(&mut d, (id, 0), (id, 4));
    d.toggle_mark(MarkKind::Italic);
    d.set_selection(None);
    assert_eq!(d.markdown(), "*word* here\n");
}

// ---- Escapes.

struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }

    fn pick<T: Copy>(&mut self, xs: &[T]) -> T {
        xs[(self.next() % xs.len() as u64) as usize]
    }
}

fn text_node(rich: Rich, role: Role, path: Vec<Container>, syntax: Syntax) -> Node {
    Node {
        id: NodeId(1),
        path,
        kind: Kind::Text { role, rich },
        raw: String::new(),
        gap: String::new(),
        dirty: true,
        syntax,
    }
}

fn reparse(node: &Node) -> (Rich, usize, String) {
    let written = Markdown.write_node(node);
    let back = doc(&written);
    let rich = back.nodes()[0].rich().cloned().unwrap_or_default();
    (rich, back.nodes().len(), written)
}

const ALPHABET: &[char] = &[
    'a', 'b', 'Z', '1', '9', ' ', ' ', '\t', '\\', '*', '_', '`', '[', ']', '(', ')', '<', '>',
    '#', '-', '+', '=', '.', ')', '!', '&', ';', '~', '$', '|', '中', '文', '，', '。', 'é', '"',
    '\'', ':', '/', '{', '}', '^', '%', '@',
];

#[test]
fn rich_doc_escape_property() {
    let mut rng = Rng(0x9e3779b97f4a7c15);
    let shapes: Vec<(Role, Vec<Container>, Syntax)> = vec![
        (Role::Paragraph, vec![], Syntax::default()),
        (Role::Heading(2), vec![], Syntax::default()),
        (
            Role::Paragraph,
            vec![
                Container::List {
                    key: 1,
                    ordered: false,
                    tight: true,
                },
                Container::Item { key: 2 },
            ],
            Syntax {
                opener: "- ".into(),
                indent: "  ".into(),
                ..Syntax::default()
            },
        ),
    ];
    for round in 0..3000 {
        let len = 1 + rng.next() % 24;
        let mut text: String = (0..len).map(|_| rng.pick(ALPHABET)).collect();
        // The parser trims a node's outer whitespace; the editor never
        // creates it at the edges of a paragraph.
        text = text.trim_matches([' ', '\t']).to_string();
        if text.is_empty() {
            continue;
        }
        let (role, path, syntax) = shapes[round % shapes.len()].clone();
        let node = text_node(Rich::plain(&text), role, path, syntax);
        let (back, count, written) = reparse(&node);
        assert_eq!(back.text(), text, "written as {written:?}");
        assert_eq!(count, 1, "{text:?} written as {written:?}");
        assert!(
            back.runs().all(|(_, m)| *m == Marks::default()),
            "{text:?} -> {written:?}"
        );
    }
}

#[test]
fn rich_doc_escape_property_marks_and_breaks() {
    let mut rng = Rng(0x2545f4914f6cdd1d);
    let words = [
        "alpha", "beta", "中文", "x1", "*", "#", "1.", "-", "`", "_a_",
    ];
    for _ in 0..2000 {
        let mut rich = Rich::default();
        let n = 1 + rng.next() % 8;
        for k in 0..n {
            if k > 0 {
                if rng.next().is_multiple_of(4) {
                    rich.push_break(&Marks::default());
                } else {
                    rich.push(" ", &Marks::default());
                }
            }
            let mut m = Marks::default();
            let w = rng.pick(&words);
            let plain_word = w.chars().all(char::is_alphanumeric);
            if plain_word {
                m.bold = rng.next().is_multiple_of(3);
                m.italic = rng.next().is_multiple_of(3);
                m.strike = rng.next().is_multiple_of(5);
                m.code = rng.next().is_multiple_of(6);
                if rng.next().is_multiple_of(6) {
                    m.link = Some(Arc::from("http://x.y/a_(b)"));
                }
            }
            rich.push(w, &m);
        }
        let node = text_node(rich.clone(), Role::Paragraph, vec![], Syntax::default());
        let (back, count, written) = reparse(&node);
        assert_eq!(count, 1, "{written:?}");
        assert_eq!(back.text(), rich.text(), "{written:?}");
        assert_eq!(back.breaks(), rich.breaks(), "{written:?}");
        let style = |r: &Rich| -> Vec<(std::ops::Range<usize>, Marks)> {
            let mut v: Vec<(std::ops::Range<usize>, Marks)> = Vec::new();
            for (range, m) in r.runs() {
                let mut m = m.clone();
                m.delim = Delim::Star;
                m.strong_delim = Delim::Star;
                match v.last_mut() {
                    Some((r0, m0)) if *m0 == m => r0.end = range.end,
                    _ => v.push((range, m)),
                }
            }
            v
        };
        assert_eq!(style(&back), style(&rich), "{written:?}");
    }
}

// ---- History.

#[test]
fn rich_doc_undo_returns_to_saved_point() {
    let src = LOCALITY;
    let mut d = doc(src);
    let id = text_ids(&d)[1];
    caret(&mut d, id, 3);
    type_str(&mut d, "abc");
    d.split();
    type_str(&mut d, "new");
    select(&mut d, (id, 0), (id, 2));
    d.toggle_mark(MarkKind::Bold);
    assert!(d.is_dirty());
    while d.undo().is_some() {}
    assert_eq!(d.markdown(), src);
    assert!(!d.is_dirty());
    while d.redo().is_some() {}
    let edited = d.markdown();
    assert_ne!(edited, src);
    // Save, edit, undo: clean again at the saved point.
    d.mark_saved();
    assert!(!d.is_dirty());
    caret(&mut d, id, 0);
    d.insert_text("Z");
    assert!(d.is_dirty());
    d.undo();
    assert!(!d.is_dirty());
    assert_eq!(d.markdown(), edited);
    // Undo past the saved point is dirty.
    d.undo();
    assert!(d.is_dirty());
}

#[test]
fn rich_doc_typing_merges_into_one_entry() {
    let mut d = doc("hello\n");
    let id = d.nodes()[0].id();
    caret(&mut d, id, 5);
    let t0 = Instant::now();
    for (k, c) in [" ", "w", "o"].iter().enumerate() {
        d.insert_text_at(c, t0 + Duration::from_millis(100 * k as u64));
    }
    assert_eq!(d.history().len(), 1);
    // A pause of more than a second starts a new entry.
    d.insert_text_at("r", t0 + Duration::from_millis(1500));
    assert_eq!(d.history().len(), 2);
    // A caret move starts a new entry.
    caret(&mut d, id, 0);
    d.insert_text_at("<", t0 + Duration::from_millis(1600));
    assert_eq!(d.history().len(), 3);
    // A different kind of edit starts a new entry.
    d.delete(Some(Pos { node: id, byte: 0 }));
    assert_eq!(d.history().len(), 4);
    d.undo();
    d.undo();
    assert_eq!(d.markdown(), "hello wor\n");
    d.undo();
    d.undo();
    assert_eq!(d.markdown(), "hello\n");
}

#[test]
fn rich_doc_history_cap_drops_oldest() {
    let mut d = doc("x\n");
    d.history = History::with_cap(8192);
    let id = d.nodes()[0].id();
    for k in 0..200 {
        caret(&mut d, id, 0);
        d.insert_text(&format!("{k} "));
    }
    assert!(
        d.history().bytes() <= 8192 + 4096,
        "{}",
        d.history().bytes()
    );
    assert!(d.history().len() < 200);
    assert!(!d.history().is_empty());
    while d.undo().is_some() {}
    assert!(
        d.is_dirty(),
        "the oldest edits are gone, so the saved point is unreachable"
    );
}

#[test]
fn rich_doc_undo_restores_selection() {
    let mut d = doc("abc\n");
    let id = d.nodes()[0].id();
    caret(&mut d, id, 1);
    d.insert_text("X");
    assert_eq!(d.selection().unwrap().head.byte, 2);
    d.undo();
    assert_eq!(d.selection().unwrap().head, Pos { node: id, byte: 1 });
    d.redo();
    assert_eq!(d.selection().unwrap().head, Pos { node: id, byte: 2 });
}

// ---- Identity.

#[test]
fn rich_doc_ids_stable_across_edits() {
    let mut d = doc(LOCALITY);
    let before: Vec<NodeId> = d.nodes().iter().map(|n| n.id()).collect();
    let i = 2;
    caret_end(&mut d, i);
    d.split();
    type_str(&mut d, "new paragraph");
    let after: Vec<NodeId> = d.nodes().iter().map(|n| n.id()).collect();
    assert_eq!(after.len(), before.len() + 1);
    assert_eq!(&after[..=i], &before[..=i]);
    assert_eq!(&after[i + 2..], &before[i + 1..]);
    // Typing changes no id.
    caret(&mut d, before[0], 0);
    d.insert_text("x");
    assert_eq!(d.nodes()[0].id(), before[0]);
}

#[test]
fn rich_doc_ids_stable_across_reload() {
    let src = LOCALITY;
    let mut d = doc(src);
    let before: Vec<(NodeId, String)> = d
        .nodes()
        .iter()
        .map(|n| (n.id(), n.raw().to_string()))
        .collect();
    let caret_id = before[1].0;
    caret(&mut d, caret_id, 2);
    // Another program edits one paragraph and inserts one.
    let changed = src
        .replace("Last para\n", "Last para, changed\n")
        .replace("# Title\n\n", "# Title\n\nInserted on disk.\n\n");
    let change = d.reload(&changed);
    assert_eq!(d.markdown(), changed);
    assert!(!d.is_dirty());
    assert!(!d.history().can_undo());
    for (id, raw) in &before {
        let now = d.nodes().iter().find(|n| &n.raw == raw);
        match now {
            Some(n) => assert_eq!(n.id(), *id, "{raw:?} lost its id"),
            None => assert!(change.removed.contains(id)),
        }
    }
    assert_eq!(
        d.selection().unwrap().head,
        Pos {
            node: caret_id,
            byte: 2
        }
    );
    // Reloading the same text keeps every id.
    let ids: Vec<NodeId> = d.nodes().iter().map(|n| n.id()).collect();
    d.reload(&changed);
    assert_eq!(ids, d.nodes().iter().map(|n| n.id()).collect::<Vec<_>>());
}

// ---- Input rules (spec 6.4).

#[test]
fn rich_doc_input_rules_blocks() {
    for (typed, role, item) in [
        ("# ", Some(Role::Heading(1)), false),
        ("### ", Some(Role::Heading(3)), false),
        ("＃＃ ", Some(Role::Heading(2)), false),
        ("＃　", Some(Role::Heading(1)), false),
        ("- ", Some(Role::Paragraph), true),
        ("* ", Some(Role::Paragraph), true),
        ("－ ", Some(Role::Paragraph), true),
    ] {
        let mut d = doc("");
        let id = d.nodes()[0].id();
        caret(&mut d, id, 0);
        type_str(&mut d, typed);
        let n = &d.nodes()[0];
        assert_eq!(n.role(), role, "{typed:?}");
        assert_eq!(n.is_item(), item, "{typed:?}");
        assert_eq!(n.rich().unwrap().text(), "", "{typed:?}");
        type_str(&mut d, "text");
        let want = if item { "- text\n" } else { "" };
        if item {
            assert_eq!(d.markdown(), want);
        }
    }
    // One undo after a conversion restores the typed characters.
    let mut d = doc("");
    let id = d.nodes()[0].id();
    caret(&mut d, id, 0);
    type_str(&mut d, "## ");
    assert_eq!(d.nodes()[0].role(), Some(Role::Heading(2)));
    d.undo();
    assert_eq!(d.nodes()[0].role(), Some(Role::Paragraph));
    assert_eq!(d.nodes()[0].rich().unwrap().text(), "## ");
    // Not inside a paragraph that has text.
    let mut d = doc("abc\n");
    let id = d.nodes()[0].id();
    caret(&mut d, id, 3);
    type_str(&mut d, " # ");
    assert_eq!(d.nodes()[0].role(), Some(Role::Paragraph));
}

#[test]
fn rich_doc_input_rules_inline() {
    #[allow(clippy::type_complexity)]
    let cases: Vec<(&str, &str, fn(&Marks) -> bool)> = vec![
        ("**bold**", "bold", |m| m.bold),
        ("＊＊粗體＊＊", "粗體", |m| m.bold),
        ("*it*", "it", |m| m.italic),
        ("_it_", "it", |m| m.italic),
        ("`code`", "code", |m| m.code),
        ("｀碼｀", "碼", |m| m.code),
        ("~~gone~~", "gone", |m| m.strike),
        ("[text](http://u)", "text", |m| {
            m.link.as_deref() == Some("http://u")
        }),
        ("【連結】（http://u）", "連結", |m| {
            m.link.as_deref() == Some("http://u")
        }),
    ];
    for (typed, text, has) in cases {
        let mut d = doc("");
        let id = d.nodes()[0].id();
        caret(&mut d, id, 0);
        type_str(&mut d, "a ");
        type_str(&mut d, typed);
        let rich = d.nodes()[0].rich().unwrap().clone();
        assert_eq!(rich.text(), format!("a {text}"), "{typed:?}");
        let (r, m) = rich.runs().last().unwrap();
        assert_eq!(&rich.text()[r], text, "{typed:?}");
        assert!(has(m), "{typed:?}: {m:?}");
        // Typing after the conversion is plain.
        d.insert_text("z");
        let rich = d.nodes()[0].rich().unwrap();
        assert_eq!(
            *rich.runs().last().unwrap().1,
            Marks::default(),
            "{typed:?}"
        );
    }
    // No conversion inside a word for `_`, or on a spaced body.
    for typed in ["snake_case_", "a * b *", "** x**"] {
        let mut d = doc("");
        let id = d.nodes()[0].id();
        caret(&mut d, id, 0);
        type_str(&mut d, typed);
        assert_eq!(d.nodes()[0].rich().unwrap().text(), typed);
    }
    // `**x*` waits for the second star.
    let mut d = doc("");
    let id = d.nodes()[0].id();
    caret(&mut d, id, 0);
    type_str(&mut d, "**x*");
    assert_eq!(d.nodes()[0].rich().unwrap().text(), "**x*");
    type_str(&mut d, "*");
    assert_eq!(d.nodes()[0].rich().unwrap().text(), "x");
    d.set_selection(None);
    assert_eq!(d.markdown(), "**x**\n");
    // A commit of several characters runs the rules on its last one.
    let mut d = doc("");
    let id = d.nodes()[0].id();
    caret(&mut d, id, 0);
    d.insert_text("**粗體**");
    assert_eq!(d.nodes()[0].rich().unwrap().text(), "粗體");
}

// ---- Structure commands.

#[test]
fn rich_doc_enter_and_backspace() {
    // Enter in an empty item leaves the list.
    let mut d = doc("- a\n");
    caret_end(&mut d, 0);
    d.split();
    assert!(d.nodes()[1].is_item());
    d.split();
    assert!(!d.nodes()[1].is_item());
    type_str(&mut d, "after");
    assert_eq!(d.markdown(), "- a\n\nafter\n");
    // Backspace at the start of a heading makes it a paragraph.
    let mut d = doc("# H\n\np\n");
    let id = d.nodes()[0].id();
    caret(&mut d, id, 0);
    d.join_backward();
    assert_eq!(d.markdown(), "H\n\np\n");
    // ... and then merges with the previous text node.
    let id = d.nodes()[1].id();
    caret(&mut d, id, 0);
    d.join_backward();
    assert_eq!(d.markdown(), "Hp\n");
    // Enter at the end of a heading gives a paragraph.
    let mut d = doc("# H\n");
    caret_end(&mut d, 0);
    d.split();
    type_str(&mut d, "body");
    assert_eq!(d.markdown(), "# H\n\nbody\n");
    // Enter at the start of a node inserts an empty node above, and the
    // node itself stays clean.
    let mut d = doc("abc\n");
    let id = d.nodes()[0].id();
    caret(&mut d, id, 0);
    d.split();
    assert_eq!(d.nodes().len(), 2);
    assert!(!d.nodes()[1].dirty());
    assert_eq!(d.selection().unwrap().head.node, id);
    // Splitting a node without a final newline keeps the file without one.
    // The leading space of the tail is kept as a character reference.
    let mut d = doc("one two");
    let id = d.nodes()[0].id();
    caret(&mut d, id, 3);
    d.split();
    assert_eq!(d.markdown(), "one\n\ntwo");
    // Delete at the end joins the next node; an opaque node is not merged.
    let mut d = doc("a\n\nb\n\n```\nc\n```\n");
    caret_end(&mut d, 0);
    d.join_forward();
    assert_eq!(d.markdown(), "ab\n\n```\nc\n```\n");
    caret_end(&mut d, 0);
    assert!(d.join_forward().is_none());
}

#[test]
fn rich_doc_delete_across_nodes() {
    let mut d = doc("first para\n\n```\ncode\n```\n\nlast para\n");
    let ids = text_ids(&d);
    select(&mut d, (ids[0], 5), (ids[1], 5));
    d.delete(None);
    assert_eq!(d.markdown(), "firstpara\n");
    d.undo();
    assert_eq!(d.markdown(), "first para\n\n```\ncode\n```\n\nlast para\n");
}

#[test]
fn rich_doc_set_block() {
    let mut d = doc("- a\n\nplain\n");
    let id = d.nodes()[1].id();
    caret(&mut d, id, 0);
    d.set_block(Some(BlockChange::Bullet));
    assert_eq!(d.nodes()[1].path()[0], d.nodes()[0].path()[0]);
    d.set_selection(None);
    // It joins the tight list, so the blank line goes.
    assert_eq!(d.markdown(), "- a\n- plain\n");
    caret(&mut d, id, 0);
    d.set_block(Some(BlockChange::Heading(2)));
    assert_eq!(d.markdown(), "- a\n\n## plain\n");
    d.set_block(None);
    assert_eq!(d.markdown(), "- a\n\nplain\n");
}

#[test]
fn rich_doc_selected_text_is_plain() {
    let mut d = doc("**bold** and *it*\n\n# Head\n");
    let ids = text_ids(&d);
    select(&mut d, (ids[0], 0), (ids[1], 4));
    assert_eq!(d.selected_text().unwrap(), "bold and it\nHead");
}

#[test]
fn rich_doc_has_no_iced_import() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("src/doc");
    let mut stack = vec![dir];
    while let Some(d) = stack.pop() {
        for e in std::fs::read_dir(d).unwrap().flatten() {
            let p = e.path();
            if p.is_dir() {
                stack.push(p);
            } else if p.file_name().is_some_and(|f| f != "tests.rs") {
                let s = std::fs::read_to_string(&p).unwrap();
                assert!(!s.contains("iced"), "{} mentions iced", p.display());
            }
        }
    }
}

// ---- WP1 review (reports/rmdv-wysiwyg/wp1-review.md), one test per item.

/// The block shape of a document: per leaf (item?, role, text), with
/// empty paragraphs left out (they write nothing) and without blanks at the
/// edges of lines (nor do they), plus the sizes of the top-level blocks.
#[allow(clippy::type_complexity)]
pub(super) fn shape(d: &Document) -> (Vec<(bool, Option<Role>, String)>, Vec<usize>) {
    let keep = |n: &Node| !super::document::is_void(n);
    let text = |r: &Rich| {
        let lines: Vec<&str> = r
            .text()
            .split('\n')
            .map(|l| l.trim_matches([' ', '\t']))
            .collect();
        lines.join("\n").trim_matches('\n').to_string()
    };
    let leaves = d
        .nodes()
        .iter()
        .filter(|n| keep(n))
        .map(|n| {
            (
                n.is_item(),
                n.role(),
                n.rich().map(text).unwrap_or_default(),
            )
        })
        .collect();
    // Group the kept leaves by their outermost container, as
    // `top_level_blocks` does, with the empty paragraphs taken out.
    let mut blocks: Vec<usize> = Vec::new();
    let mut last: Option<u64> = None;
    for n in d.nodes().iter().filter(|n| keep(n)) {
        let key = n.path().first().map(Container::key);
        match (blocks.last_mut(), key) {
            (Some(c), Some(k)) if last == Some(k) => *c += 1,
            _ => blocks.push(1),
        }
        last = key;
    }
    (leaves, blocks)
}

/// The model and a fresh parse of its text have the same shape.
pub(super) fn assert_model_matches_file(d: &Document) {
    let out = d.markdown();
    let back = doc(&out);
    assert_eq!(shape(&back), shape(d), "file:\n{out}");
    let tight = |d: &Document| -> Vec<bool> {
        d.nodes()
            .iter()
            .filter_map(|n| match n.path().first() {
                Some(Container::List { tight, .. }) => Some(*tight),
                _ => None,
            })
            .collect()
    };
    assert_eq!(tight(&back), tight(d), "tightness, file:\n{out}");
}

#[test]
fn rich_doc_review_1_underscore_span_keeps_one_delimiter() {
    for src in [
        "_see `x`_ end\n",
        "_Note: **important**_ end\n",
        "_see [docs](u)_ end\n",
        "__bold `c` here__ end\n",
    ] {
        let mut d = doc(src);
        caret_end(&mut d, 0);
        d.insert_text("!");
        assert_eq!(d.markdown(), src.replace(" end\n", " end!\n"), "{src:?}");
    }
}

#[test]
fn rich_doc_review_2_mark_edge_spaces_outside_delimiters() {
    for mark in [MarkKind::Bold, MarkKind::Italic, MarkKind::Strike] {
        let mut d = doc("");
        let id = d.nodes()[0].id();
        caret(&mut d, id, 0);
        d.toggle_mark(mark);
        type_str(&mut d, "bold ");
        d.toggle_mark(mark);
        type_str(&mut d, "plain");
        let out = d.markdown();
        let back = doc(&out);
        let rich = back.nodes()[0].rich().unwrap();
        assert_eq!(rich.text(), "bold plain", "{mark:?}: {out:?}");
        let runs: Vec<(String, bool)> = rich
            .runs()
            .map(|(r, m)| (rich.text()[r].to_string(), m.get(mark)))
            .collect();
        assert_eq!(runs[0], ("bold".to_string(), true), "{mark:?}: {out:?}");
        assert!(runs.iter().skip(1).all(|r| !r.1), "{mark:?}: {out:?}");
    }
}

#[test]
fn rich_doc_review_3_edge_soft_break_not_written() {
    let src = "- foo\n  bar\n- baz\n";
    // Delete `bar`: the text ends with the break's space.
    let mut d = doc(src);
    let id = d.nodes()[0].id();
    select(&mut d, (id, 4), (id, 7));
    d.delete(None);
    assert_model_matches_file(&d);
    // Enter before `bar`: the head ends with the break's space.
    let mut d = doc(src);
    let id = d.nodes()[0].id();
    caret(&mut d, id, 4);
    d.split();
    assert_model_matches_file(&d);
    // Enter on the break itself: the tail starts with it.
    let mut d = doc(src);
    let id = d.nodes()[0].id();
    caret(&mut d, id, 3);
    d.split();
    assert_model_matches_file(&d);
    // A setext heading must not lose its last line.
    let mut d = doc("Line one\nline two\n===\n");
    let id = d.nodes()[0].id();
    select(&mut d, (id, 9), (id, 17));
    d.delete(None);
    assert_model_matches_file(&d);
}

const ADJACENT: &str =
    "# Title\nText right after\n## Sub\n- item\n- item2\n\npara\n***\nafter rule\nlead\n- next\n";

#[test]
fn rich_doc_review_4_adjacent_blocks_keep_their_gap() {
    let mut d = doc("# Title\nText\n");
    caret_end(&mut d, 0);
    d.insert_text("X");
    assert_eq!(d.markdown(), "# TitleX\nText\n");
    // Every text edit in a document of blocks without blank lines stays
    // inside the edited node's lines.
    let src = ADJACENT;
    let base = doc(src);
    for i in 0..base.nodes().len() {
        if !base.nodes()[i].is_text() {
            continue;
        }
        let mut d = doc(src);
        caret_end(&mut d, i);
        d.insert_text("!");
        let out = d.markdown();
        let lines = node_lines(&base, src, i);
        let changed = changed_lines(src, &out);
        assert!(
            changed.start >= lines.start && changed.end <= lines.end,
            "node {i}: changed {changed:?}, node {lines:?}\n{out}"
        );
        assert_model_matches_file(&d);
    }
}

#[test]
fn rich_doc_review_5_leaving_a_tight_list_in_the_middle() {
    let mut d = doc("- a\n- b\n");
    caret_end(&mut d, 0);
    d.split();
    d.split();
    assert_model_matches_file(&d);
    type_str(&mut d, "x");
    assert_model_matches_file(&d);
    assert_eq!(d.markdown(), "- a\n\nx\n\n- b\n");
}

#[test]
fn rich_doc_review_6_set_block_on_many_paragraphs_makes_one_list() {
    let mut d = doc("p1\n\np2\n\np3\n");
    let ids = text_ids(&d);
    select(&mut d, (ids[0], 0), (ids[2], 2));
    d.set_block(Some(BlockChange::Bullet));
    d.set_selection(None);
    assert_eq!(d.markdown(), "- p1\n- p2\n- p3\n");
    assert_model_matches_file(&d);
}

#[test]
fn rich_doc_review_7_gap_content_survives_edits() {
    let def = "[r]: http://x";
    // Merge across a gap that holds a definition.
    let src = "para one\n\n[r]: http://x\n\npara two\n";
    let mut d = doc(src);
    caret_end(&mut d, 0);
    d.join_forward();
    assert!(d.markdown().contains(def), "{}", d.markdown());
    assert_model_matches_file(&d);
    // Delete across it.
    let mut d = doc(src);
    let ids = text_ids(&d);
    select(&mut d, (ids[0], 4), (ids[1], 4));
    d.delete(None);
    assert!(d.markdown().contains(def), "{}", d.markdown());
    assert_model_matches_file(&d);
    // A heading becomes a paragraph: the definition must not join it.
    let mut d = doc("# H\n[r]: http://x\npara\n");
    let id = d.nodes()[0].id();
    caret(&mut d, id, 0);
    d.join_backward();
    assert!(d.markdown().contains(def), "{}", d.markdown());
    assert_model_matches_file(&d);
}

#[test]
fn rich_doc_review_8_ids_kept_for_edited_nodes_after_save_and_reload() {
    let mut d = doc(LOCALITY);
    let ids = text_ids(&d);
    caret(&mut d, ids[1], 0);
    d.insert_text("Edited ");
    let saved = d.markdown();
    d.mark_saved();
    d.reload(&saved);
    assert_eq!(text_ids(&d), ids);
}

#[test]
fn rich_doc_review_9_bang_before_link_is_not_an_image() {
    let mut rich = Rich::plain("Hello!");
    rich.push(
        "doc",
        &Marks {
            link: Some(Arc::from("u")),
            ..Marks::default()
        },
    );
    let node = text_node(rich.clone(), Role::Paragraph, vec![], Syntax::default());
    let (back, count, written) = reparse(&node);
    assert_eq!(count, 1, "{written:?}");
    assert_eq!(back, rich, "{written:?}");
}

#[test]
fn rich_doc_review_10_empty_setext_heading_stays_a_heading() {
    for (src, level) in [("Title\n===\n\npara\n", 1), ("Title\n---\n\npara\n", 2)] {
        let mut d = doc(src);
        let id = d.nodes()[0].id();
        select(&mut d, (id, 0), (id, 5));
        d.delete(None);
        assert_eq!(d.nodes()[0].role(), Some(Role::Heading(level)));
        assert_model_matches_file(&d);
    }
}

// ---- WP1 recheck (reports/rmdv-wysiwyg/wp1-recheck.md).

#[test]
fn rich_doc_recheck_f1_gap_skips_empty_paragraph() {
    // Leave the list after `a`, then Backspace at the start of `b`.
    let mut d = doc("- a\n- b\n");
    caret_end(&mut d, 0);
    d.split();
    d.split();
    assert_model_matches_file(&d);
    let b = *text_ids(&d).last().unwrap();
    caret(&mut d, b, 0);
    d.join_backward();
    assert_model_matches_file(&d);
    // Enter after a paragraph, then Backspace at the start of the item.
    let mut d = doc("para\n- item\n");
    caret_end(&mut d, 0);
    d.split();
    let item = *text_ids(&d).last().unwrap();
    caret(&mut d, item, 0);
    d.join_backward();
    assert_model_matches_file(&d);
}

#[test]
fn rich_doc_recheck_f2_empty_item_after_paragraph() {
    for src in ["para\n- item\n", "para\n* item\n"] {
        let mut d = doc(src);
        let id = d.nodes()[1].id();
        select(&mut d, (id, 0), (id, 4));
        d.delete(None);
        assert_model_matches_file(&d);
        // And typing into it again.
        type_str(&mut d, "x");
        assert_model_matches_file(&d);
    }
}

#[test]
fn rich_doc_recheck_f3_new_list_next_to_a_list() {
    let mut d = doc("p1\n\np2\n\n- y\n");
    let ids = text_ids(&d);
    select(&mut d, (ids[0], 0), (ids[1], 2));
    d.set_block(Some(BlockChange::Bullet));
    assert_model_matches_file(&d);
    // The list after stays as it was.
    assert!(d.markdown().ends_with("\n\n- y\n"), "{}", d.markdown());
    // A new list before an existing one, the other way round.
    let mut d = doc("- y\n\np1\n");
    let ids = text_ids(&d);
    select(&mut d, (ids[1], 0), (ids[1], 2));
    d.set_block(Some(BlockChange::Bullet));
    assert_model_matches_file(&d);
}

#[test]
fn rich_doc_recheck_f4_escaped_backslash_before_bang_and_link() {
    for text in ["C:\\!", "a\\\\!", "x!"] {
        let mut rich = Rich::plain(text);
        rich.push(
            "doc",
            &Marks {
                link: Some(Arc::from("u")),
                ..Marks::default()
            },
        );
        let node = text_node(rich.clone(), Role::Paragraph, vec![], Syntax::default());
        let (back, count, written) = reparse(&node);
        assert_eq!(count, 1, "{written:?}");
        assert_eq!(back, rich, "{written:?}");
    }
}

#[test]
fn rich_doc_recheck_f6_heading_keeps_definition_gap() {
    let mut d = doc("# H\n[r]: x\npara\n");
    let id = d.nodes()[0].id();
    caret(&mut d, id, 0);
    d.set_block(Some(BlockChange::Heading(2)));
    assert_eq!(d.markdown(), "## H\n[r]: x\npara\n");
    assert_model_matches_file(&d);
}

/// Random edit sequences: after each step a fresh parse of the written
/// file has the model's block shape, text and list tightness.
#[test]
fn rich_doc_random_edits_reparse_to_model() {
    const STARTS: &[&str] = &[
        "",
        "para\n",
        "# Title\nText\n- a\n- b\n\npara two\n",
        "- one\n- two\n- three\n",
        "p1\n\np2\n\n- y\n- z\n",
        "Setext\n===\n\n> quoted\n\n* star\n* list\n\n[r]: http://x\n\nend\n",
        "1. first\n2. second\n\ntext *em* and **b**\n",
        "see [docs](http://u) and `code` here\n\n- [ ] task\n- [x] done\n\nafter\n",
        "para\n\n- a\n  - b\n\n`x` [l](u) end\n",
    ];
    const CHARS: &[&str] = &[
        "a", "b", " ", "x", "*", "-", "#", "1", "!", "_", "[", "]", "(", ")", "`", "中", "。",
        "（", "）",
    ];
    const BLOCKS: &[Option<BlockChange>] = &[
        None,
        Some(BlockChange::Bullet),
        Some(BlockChange::Heading(1)),
        Some(BlockChange::Heading(2)),
    ];
    const MARKS: &[MarkKind] = &[MarkKind::Bold, MarkKind::Italic, MarkKind::Strike];
    let mut rng = Rng(0x9e37_79b9_7f4a_7c15);
    for start in STARTS {
        for round in 0..40 {
            let mut d = doc(start);
            let mut log = Vec::new();
            for _ in 0..12 {
                let ids = text_ids(&d);
                if ids.is_empty() {
                    break;
                }
                let id = rng.pick(&ids);
                let len = d.node(id).unwrap().rich().unwrap().len();
                let text = d.node(id).unwrap().rich().unwrap().text().to_string();
                let at = |rng: &mut Rng| {
                    let mut b = (rng.next() % (len as u64 + 1)) as usize;
                    while !text.is_char_boundary(b) {
                        b -= 1;
                    }
                    b
                };
                let byte = at(&mut rng);
                let op = rng.next() % 9;
                match op {
                    0 | 1 => {
                        let c = rng.pick(CHARS);
                        caret(&mut d, id, byte);
                        d.insert_text(c);
                        log.push(format!("type {c:?} at {id:?}:{byte}"));
                    }
                    2 => {
                        caret(&mut d, id, byte);
                        if byte == 0 {
                            d.join_backward();
                            log.push(format!("backspace at {id:?}:0"));
                        } else {
                            let mut to = byte - 1;
                            while !text.is_char_boundary(to) {
                                to -= 1;
                            }
                            d.delete(Some(Pos { node: id, byte: to }));
                            log.push(format!("delete {id:?}:{to}..{byte}"));
                        }
                    }
                    3 => {
                        caret(&mut d, id, byte);
                        d.split();
                        log.push(format!("enter at {id:?}:{byte}"));
                    }
                    4 => {
                        let other = rng.pick(&ids);
                        let ob = d.node(other).unwrap().rich().unwrap().len();
                        select(&mut d, (id, byte), (other, ob));
                        d.delete(None);
                        log.push(format!("delete {id:?}:{byte}..{other:?}:{ob}"));
                    }
                    5 => {
                        let other = rng.pick(&ids);
                        select(&mut d, (id, byte), (other, 0));
                        let to = rng.pick(BLOCKS);
                        d.set_block(to);
                        log.push(format!("set_block {to:?} {id:?}..{other:?}"));
                    }
                    6 => {
                        // Word edges: a mark inside a word is the known
                        // flanking limit, skipped below.
                        let edges: Vec<usize> = (0..=len)
                            .filter(|&i| {
                                text.is_char_boundary(i)
                                    && (i == 0
                                        || i == len
                                        || text[..i].ends_with(' ')
                                        || text[i..].starts_with(' '))
                            })
                            .collect();
                        let (byte, b2) = (rng.pick(&edges), rng.pick(&edges));
                        select(&mut d, (id, byte.min(b2)), (id, byte.max(b2)));
                        let m = rng.pick(MARKS);
                        d.toggle_mark(m);
                        log.push(format!("toggle {m:?} {id:?}:{byte}..{b2}"));
                    }
                    7 => {
                        caret(&mut d, id, len);
                        d.join_forward();
                        log.push(format!("join_forward at {id:?}"));
                    }
                    _ => {
                        // `replace` as the app uses it (block selection
                        // delete, typing over a block or a range): a node
                        // range goes, nothing or one new top-level
                        // paragraph with the last node's gap comes in.
                        let n = d.nodes().len();
                        let a = (rng.next() % n as u64) as usize;
                        let b = a + (rng.next() % (n - a) as u64) as usize;
                        let mut nodes = Vec::new();
                        let with = rng.next() % 4;
                        if with == 3 {
                            // A range from inside node `a` to inside node
                            // `b` (`range_with_embeds` in the app): the head
                            // of `a` and the tail of `b` stay.
                            let cut = |rng: &mut Rng, r: &Rich| {
                                let ends: Vec<usize> = r
                                    .text()
                                    .char_indices()
                                    .map(|(i, _)| i)
                                    .chain([r.len()])
                                    .collect();
                                ends[(rng.next() % ends.len() as u64) as usize]
                            };
                            let all = d.nodes();
                            let keep_part = |n: &Node, rich: Rich| {
                                let mut k = n.clone();
                                k.kind = Kind::Text {
                                    role: n.role().unwrap_or(Role::Paragraph),
                                    rich,
                                };
                                k.dirty = true;
                                k
                            };
                            if let Some(r) = all[a].rich() {
                                let mut head = r.clone();
                                let at = cut(&mut rng, r);
                                let _ = head.split_off(at);
                                nodes.push(keep_part(&all[a], head));
                            }
                            if b != a {
                                if let Some(r) = all[b].rich() {
                                    let mut r2 = r.clone();
                                    let at = cut(&mut rng, r);
                                    let tail = r2.split_off(at);
                                    nodes.push(keep_part(&all[b], tail));
                                }
                            }
                            let kept_gap: String = all[a..=b]
                                .iter()
                                .filter(|n| !n.gap().trim().is_empty())
                                .map(|n| n.gap().to_string())
                                .collect();
                            if let Some(last) = nodes.last_mut() {
                                if !kept_gap.is_empty() && last.gap.trim().is_empty() {
                                    last.gap = kept_gap;
                                } else if last.gap.is_empty() {
                                    last.gap = all[b].gap().to_string();
                                }
                            }
                        } else if with > 0 {
                            let text = if with == 1 { "" } else { rng.pick(CHARS) };
                            let mut p = text_node(
                                Rich::plain(text),
                                Role::Paragraph,
                                Vec::new(),
                                Syntax::default(),
                            );
                            p.id = d.new_id();
                            p.gap = d.nodes()[b].gap().to_string();
                            nodes.push(p);
                        }
                        let after = nodes.first().map(|p| {
                            Selection::caret(Pos {
                                node: p.id,
                                byte: p.rich().map_or(0, Rich::len),
                            })
                        });
                        let added = nodes.len();
                        d.replace(a..b + 1, nodes, after, EditKind::Delete);
                        log.push(format!(
                            "replace {a}..={b} with {added} node(s){}",
                            if with == 3 { " (partial)" } else { "" }
                        ));
                    }
                }
                let out = d.markdown();
                let back = doc(&out);
                let tight = |d: &Document| -> Vec<bool> {
                    d.nodes()
                        .iter()
                        .filter_map(|n| match n.path().first() {
                            Some(Container::List { tight, .. }) => Some(*tight),
                            _ => None,
                        })
                        .collect()
                };
                let (model, file) = (shape(&d), shape(&back));
                assert!(
                    model == file && tight(&back) == tight(&d),
                    "start {start:?} round {round}\nsteps:\n{}\nfile:\n{out}\nmodel: {:?}\nfile:  {:?}",
                    log.join("\n"),
                    model,
                    file,
                );
            }
        }
    }
}

// Found by the random check.

#[test]
fn rich_doc_random_found_bullet_does_not_join_across_a_definition() {
    let mut d = doc("- a\n\n[r]: http://x\n\np\n");
    let id = *text_ids(&d).last().unwrap();
    caret(&mut d, id, 0);
    d.set_block(Some(BlockChange::Bullet));
    assert_model_matches_file(&d);
}

#[test]
fn rich_doc_random_found_longer_span_opens_outside() {
    let mut rich = Rich::plain("");
    let strike = Marks {
        strike: true,
        ..Marks::default()
    };
    let both = Marks {
        italic: true,
        ..strike.clone()
    };
    rich.push("x", &both);
    rich.push(" y", &strike);
    let node = text_node(rich.clone(), Role::Paragraph, vec![], Syntax::default());
    let (back, count, written) = reparse(&node);
    assert_eq!(count, 1, "{written:?}");
    assert_eq!(back, rich, "{written:?}");
}

#[test]
fn rich_doc_random_found_lists_meeting_after_a_merge_stay_apart() {
    let mut d = doc("* a\n* a2\n\n- b\n\n* c\n");
    caret_end(&mut d, 1);
    d.join_forward();
    assert_model_matches_file(&d);
}

// ---- WP1 recheck 2 (reports/rmdv-wysiwyg/wp1-recheck2.md).

#[test]
fn rich_doc_recheck2_1_opaque_list_marker_counts() {
    // A task list is opaque; a new list after it must not join it.
    let mut d = doc("- [ ] task\n\npara\n");
    let id = *text_ids(&d).last().unwrap();
    caret(&mut d, id, 0);
    d.set_block(Some(BlockChange::Bullet));
    assert_model_matches_file(&d);
    assert!(doc(&d.markdown()).nodes().last().unwrap().is_text());
    // A nested list (opaque) after the paragraph.
    let mut d = doc("para\n\n- a\n  - b\n");
    let id = text_ids(&d)[0];
    caret(&mut d, id, 0);
    d.set_block(Some(BlockChange::Bullet));
    assert_model_matches_file(&d);
    assert!(doc(&d.markdown()).nodes()[0].is_text());
    // The `- ` input rule.
    let mut d = doc("- [ ] task\n\npara\n");
    let id = *text_ids(&d).last().unwrap();
    caret(&mut d, id, 0);
    type_str(&mut d, "- ");
    assert_model_matches_file(&d);
    assert!(doc(&d.markdown()).nodes().last().unwrap().is_text());
}

#[test]
fn rich_doc_recheck2_2_relabel_keeps_untouched_source() {
    for (src, keep) in [
        (
            "- x &amp; y\n\np\n\n- b &amp; c\n",
            ["x &amp; y\n", "b &amp; c\n"],
        ),
        ("- a\nlazy\n\np\n\n- c\nmore\n", ["a\nlazy\n", "c\nmore\n"]),
    ] {
        let mut d = doc(src);
        let id = text_ids(&d)[1];
        select(&mut d, (id, 0), (id, 1));
        d.delete(None);
        let out = d.markdown();
        for k in keep {
            assert!(out.contains(k), "{k:?} in {out:?}");
        }
        assert!(d.nodes().iter().filter(|n| n.is_item()).all(|n| !n.dirty()));
        assert_model_matches_file(&d);
    }
}

#[test]
fn rich_doc_recheck2_3_definition_in_an_empty_paragraph_gap_splits_lists() {
    let mut d = doc("- a\n\n[r]: x\n\np\n");
    caret_end(&mut d, 0);
    d.split();
    d.split();
    let id = *text_ids(&d).last().unwrap();
    caret(&mut d, id, 0);
    d.set_block(Some(BlockChange::Bullet));
    assert!(d.markdown().ends_with("\n- p\n"), "{:?}", d.markdown());
    assert_model_matches_file(&d);
}

// ---- WP3: `Document::replace` (block selections, ranges ending on embeds).

fn paragraph(d: &mut Document, text: &str) -> Node {
    Node {
        id: d.new_id(),
        path: Vec::new(),
        kind: Kind::Text {
            role: Role::Paragraph,
            rich: Rich::plain(text),
        },
        raw: String::new(),
        gap: String::new(),
        dirty: true,
        syntax: Syntax::default(),
    }
}

fn opaque_index(d: &Document) -> usize {
    d.nodes()
        .iter()
        .position(|n| !n.is_text())
        .expect("an embed")
}

#[test]
fn rich_doc_replace_removes_an_embed() {
    let mut d = doc("before\n\n---\n\nafter\n");
    let i = opaque_index(&d);
    let after = d.nodes()[i + 1].id();
    let c = d.replace(
        i..i + 1,
        Vec::new(),
        Some(Selection::caret(Pos {
            node: after,
            byte: 0,
        })),
        EditKind::Delete,
    );
    assert_eq!(d.markdown(), "before\n\nafter\n");
    assert_eq!(c.removed.len(), 1);
    assert_eq!(d.selection().unwrap().head.node, after);
    assert_model_matches_file(&d);
    d.undo();
    assert_eq!(d.markdown(), "before\n\n---\n\nafter\n");
}

#[test]
fn rich_doc_replace_an_embed_with_a_paragraph() {
    let mut d = doc("before\n\n```\ncode\n```\n\nafter\n");
    let i = opaque_index(&d);
    let p = paragraph(&mut d, "typed");
    let id = p.id();
    d.replace(
        i..i + 1,
        vec![p],
        Some(Selection::caret(Pos { node: id, byte: 5 })),
        EditKind::Typing,
    );
    assert_eq!(d.markdown(), "before\n\ntyped\n\nafter\n");
    assert_model_matches_file(&d);
}

#[test]
fn rich_doc_replace_between_lists_keeps_them_apart() {
    // Removing the code block between two lists must not merge them into
    // one list, and the model must equal a parse of what it writes.
    for src in [
        "- a\n- b\n\n```\ncode\n```\n\n- c\n",
        "1. a\n2. b\n\n---\n\n1. c\n",
        "> q\n\n---\n\n> r\n",
    ] {
        let mut d = doc(src);
        let i = opaque_index(&d);
        d.replace(i..i + 1, Vec::new(), None, EditKind::Delete);
        assert_model_matches_file(&d);
        let tops = d.top_level_blocks().len();
        assert_eq!(
            doc(&d.markdown()).top_level_blocks().len(),
            tops,
            "{src:?} → {:?}",
            d.markdown()
        );
    }
}

#[test]
fn rich_doc_replace_a_range_ending_on_an_embed() {
    // Text from the middle of "before" to the rule (inclusive): the kept
    // head of "before" stays, the rule goes.
    let mut d = doc("before text\n\n---\n\nafter\n");
    let i = opaque_index(&d);
    let mut head = d.nodes()[0].clone();
    if let Kind::Text { rich, .. } = &mut head.kind {
        let _ = rich.split_off(6);
    }
    head.dirty = true;
    let id = head.id();
    d.replace(
        0..i + 1,
        vec![head],
        Some(Selection::caret(Pos { node: id, byte: 6 })),
        EditKind::Delete,
    );
    assert_eq!(d.markdown(), "before\n\nafter\n");
    assert_model_matches_file(&d);
}

#[test]
fn rich_doc_replace_everything_leaves_one_paragraph() {
    let mut d = doc("```\ncode\n```\n");
    let n = d.nodes().len();
    d.replace(0..n, Vec::new(), None, EditKind::Delete);
    assert_eq!(d.nodes().len(), 1);
    assert!(d.nodes()[0].is_text());
    assert_model_matches_file(&d);
}

// ---- WP4 review (reports/rmdv-wysiwyg/wp4-review.md), one test per item.

fn marked(parts: &[(&str, MarkKind)]) -> Rich {
    let mut rich = Rich::default();
    for (s, kinds) in parts.iter().map(|(s, k)| (s, *k)) {
        let mut m = Marks::default();
        m.set(kinds, true);
        rich.push(s, &m);
    }
    rich
}

fn plain_or(parts: &[(&str, Option<MarkKind>)]) -> Rich {
    let mut rich = Rich::default();
    for (s, k) in parts {
        let mut m = Marks::default();
        if let Some(k) = k {
            m.set(*k, true);
        }
        rich.push(s, &m);
    }
    rich
}

/// The written node reads back as the model alone, and also after an HTML
/// block whose ``` line stops the CJK emphasis rewrite for the rest of the
/// file. The writer may use `_` where the model has `*`.
fn assert_reads_back_in_both(rich: &Rich) {
    let stars = |r: &Rich| {
        let mut r = r.clone();
        r.apply(0..r.len(), |m| {
            m.delim = Delim::Star;
            m.strong_delim = Delim::Star;
        });
        r
    };
    let node = text_node(rich.clone(), Role::Paragraph, vec![], Syntax::default());
    let (back, count, written) = reparse(&node);
    assert_eq!(count, 1, "{written:?}");
    assert_eq!(stars(&back), stars(rich), "alone: {written:?}");
    let after_html = doc(&format!("<div>\n```\n</div>\n\n{written}"));
    let last = after_html.nodes().last().unwrap().rich().unwrap();
    assert_eq!(stars(last), stars(rich), "after HTML: {written:?}");
}

#[test]
fn rich_doc_wp4_review_1_cjk_bold_survives_where_the_rewrite_skips() {
    let b = Some(MarkKind::Bold);
    // An escaped backtick: the rewrite reads it as a code span opener.
    assert_reads_back_in_both(&plain_or(&[("a`b ", None), ("（x）", b), ("後", None)]));
    // A URL with a backtick. (A code span across a soft break is written
    // on one line: the model keeps no break inside code.)
    let mut bold = Marks::default();
    bold.set(MarkKind::Bold, true);
    let mut rich = Rich::default();
    let link = Marks {
        link: Some(Arc::from("http://x/`y")),
        ..Marks::default()
    };
    rich.push("l", &link);
    rich.push(" ", &Marks::default());
    rich.push("（x）", &bold);
    rich.push("後", &Marks::default());
    assert_reads_back_in_both(&rich);
    // Plain cases on both sides of the run.
    for parts in [
        [("前", None), ("（x）", b), ("後", None)],
        [("（", None), ("(x)", b), ("）", None)],
        [("(", None), ("（x）", b), (")", None)],
    ] {
        assert_reads_back_in_both(&plain_or(&parts));
    }
}

#[test]
fn rich_doc_wp4_review_2_references_only_when_needed() {
    let both = {
        let mut m = Marks::default();
        m.set(MarkKind::Bold, true);
        m.set(MarkKind::Italic, true);
        m
    };
    for (a, b) in [("a", "b"), ("中", "文")] {
        let mut rich = marked(&[(a, MarkKind::Bold)]);
        rich.push(b, &both);
        let node = text_node(rich.clone(), Role::Paragraph, vec![], Syntax::default());
        let (back, count, written) = reparse(&node);
        assert_eq!((count, &back), (1, &rich), "{written:?}");
        assert!(!written.contains("&#"), "{written:?}");
    }
}

#[test]
fn rich_doc_wp4_review_3_flanking_fixes_have_no_limit() {
    let parts: Vec<(&str, Option<MarkKind>)> = (0..33)
        .flat_map(|_| [("x", None), ("(a)", Some(MarkKind::Bold)), ("y", None)])
        .collect();
    let rich = plain_or(&parts);
    let node = text_node(rich.clone(), Role::Paragraph, vec![], Syntax::default());
    let (back, count, written) = reparse(&node);
    assert_eq!(count, 1, "{written:?}");
    assert_eq!(back, rich, "{written:?}");
}

#[test]
fn rich_doc_wp4_random_found_cjk_punct_before_a_nested_opener() {
    // `（*em*` inside an open `***`: after the CJK rewrite the `*` before
    // `em` can close too, and closed the outer run.
    let mut d = doc("text *em* and **b**\n");
    let id = text_ids(&d)[0];
    caret(&mut d, id, 5);
    d.insert_text("（");
    caret(&mut d, id, 2);
    d.insert_text(" ");
    select(&mut d, (id, 3), (id, 18));
    d.toggle_mark(MarkKind::Bold);
    select(&mut d, (id, 3), (id, 5));
    d.toggle_mark(MarkKind::Italic);
    assert_model_matches_file(&d);
    let rich = d.node(id).unwrap().rich().unwrap().clone();
    assert_reads_back_in_both(&rich);
}

/// `***字**%**字***`: beside Chinese the third run also closes, and closed
/// the italic.
#[test]
fn rich_doc_bold_and_italic_that_overlap_beside_chinese() {
    let mut both = Marks::default();
    both.set(MarkKind::Bold, true);
    both.set(MarkKind::Italic, true);
    for kind in [MarkKind::Bold, MarkKind::Italic] {
        for middle in ["%", "，", "字", "a"] {
            let mut rich = Rich::default();
            rich.push("字", &both);
            rich.push(middle, marked(&[("x", kind)]).runs().next().unwrap().1);
            rich.push("字", &both);
            assert_reads_back_in_both(&rich);
        }
    }
}

// ---- M1 trial: code is not inclusive (ProseMirror `inclusive: false`).

/// Typing `s` with the caret at `at` of the first text node: the text and
/// whether each typed character is code.
fn typed_code(src: &str, at: usize, toggle: bool, s: &str) -> (String, bool) {
    let mut d = doc(src);
    let id = text_ids(&d)[0];
    caret(&mut d, id, at);
    if toggle {
        d.toggle_mark(MarkKind::Code);
    }
    d.insert_text(s);
    assert_model_matches_file(&d);
    let r = d.node(id).unwrap().rich().unwrap().clone();
    let code = r
        .runs()
        .filter(|(range, _)| r.text()[range.clone()].contains(s))
        .all(|(_, m)| m.code);
    (d.markdown(), code)
}

#[test]
fn rich_doc_m1_typing_after_code_at_the_line_end_is_not_code() {
    let (out, code) = typed_code("a `code`\n", 6, false, "x");
    assert!(!code, "{out:?}");
    assert_eq!(out, "a `code`x\n");
}

#[test]
fn rich_doc_m1_typing_inside_code_is_code() {
    let (out, code) = typed_code("a `code` b\n", 4, false, "x");
    assert!(code, "{out:?}");
    assert_eq!(out, "a `coxde` b\n");
}

#[test]
fn rich_doc_m1_typing_at_the_end_of_code_before_text_is_not_code() {
    let (out, code) = typed_code("a `code`b\n", 6, false, "x");
    assert!(!code, "{out:?}");
    assert_eq!(out, "a `code`xb\n");
    // At the start of the node, before code: not code either.
    let (out, code) = typed_code("`code` b\n", 0, false, "x");
    assert!(!code, "{out:?}");
    assert_eq!(out, "x`code` b\n");
}

#[test]
fn rich_doc_m1_toggle_code_then_type_at_the_end_of_code() {
    // ⌘E at the end of a code span: the typed text is code (pending wins).
    let (out, code) = typed_code("a `code`\n", 6, true, "x");
    assert!(code, "{out:?}");
    assert_eq!(out, "a `codex`\n");
    // Bold still continues.
    let mut d = doc("a **bold**\n");
    let id = text_ids(&d)[0];
    caret(&mut d, id, 6);
    d.insert_text("x");
    assert_eq!(d.markdown(), "a **boldx**\n");
}

// ---- M1 trial 2: a caret at a code edge is inside or outside the code;
// only ← and → switch it (`step_code_boundary`, `arrive_by_step`).

/// Types `s` one character at a time and says whether all of it is code.
fn type_each(d: &mut Document, id: NodeId, s: &str) -> bool {
    for c in s.chars() {
        d.insert_text(&c.to_string());
    }
    let r = d.node(id).unwrap().rich().unwrap().clone();
    let at = r.text().find(s).expect("typed text");
    let all = r
        .runs()
        .filter(|(range, _)| range.start < at + s.len() && range.end > at)
        .all(|(_, m)| m.code);
    all
}

/// No character of `s` (typed at once) is code.
fn none_code(d: &Document, id: NodeId, s: &str) -> bool {
    let r = d.node(id).unwrap().rich().unwrap();
    let at = r.text().find(s).expect("typed text");
    r.runs()
        .filter(|(range, _)| range.start < at + s.len() && range.end > at)
        .all(|(_, m)| !m.code)
}

/// An arrow step as the surface does it: the edge switch, else a move of
/// one character and the arrival.
fn arrow(d: &mut Document, id: NodeId, dir: Dir) {
    if d.step_code_boundary(dir) {
        return;
    }
    let at = d.selection().unwrap().head.byte;
    let to = match dir {
        Dir::Left => at - 1,
        Dir::Right => at + 1,
    };
    caret(d, id, to);
    d.arrive_by_step(dir);
}

#[test]
fn rich_doc_m1_cmd_e_then_three_characters_are_code() {
    let mut d = doc("a b\n");
    let id = text_ids(&d)[0];
    caret(&mut d, id, 3);
    d.toggle_mark(MarkKind::Code);
    assert!(d.caret_in_code());
    assert!(type_each(&mut d, id, "xyz"), "{:?}", d.markdown());
    assert_eq!(d.markdown(), "a b`xyz`\n");
}

#[test]
fn rich_doc_m1_typing_from_inside_code_to_its_end_stays_code() {
    let mut d = doc("a `code`\n");
    let id = text_ids(&d)[0];
    caret(&mut d, id, 4);
    assert!(type_each(&mut d, id, "xy"));
    // Delete the rest of the span: the caret is at its end, still inside.
    d.delete(Some(Pos { node: id, byte: 8 }));
    assert!(d.caret_in_code());
    assert!(type_each(&mut d, id, "zw"), "{:?}", d.markdown());
    assert_eq!(d.markdown(), "a `coxyzw`\n");
}

#[test]
fn rich_doc_m1_arrow_into_the_end_of_code() {
    // From inside: inside.
    let mut d = doc("a `code` b\n");
    let id = text_ids(&d)[0];
    caret(&mut d, id, 5);
    arrow(&mut d, id, Dir::Right);
    assert_eq!(d.selection().unwrap().head.byte, 6);
    assert!(d.caret_in_code());
    assert!(type_each(&mut d, id, "x"));
    // From outside: outside.
    let mut d = doc("a `code` b\n");
    caret(&mut d, id, 7);
    arrow(&mut d, id, Dir::Left);
    assert_eq!(d.selection().unwrap().head.byte, 6);
    assert!(!d.caret_in_code());
    d.insert_text("x");
    assert!(none_code(&d, id, "x"), "{:?}", d.markdown());
}

#[test]
fn rich_doc_m1_arrow_switches_sides_at_the_end_of_code() {
    let mut d = doc("a `code` b\n");
    let id = text_ids(&d)[0];
    caret(&mut d, id, 5);
    arrow(&mut d, id, Dir::Right);
    assert!(d.caret_in_code());
    // → at the end, inside: no move, now outside.
    arrow(&mut d, id, Dir::Right);
    assert_eq!(d.selection().unwrap().head.byte, 6);
    assert!(!d.caret_in_code());
    // ← outside: no move, inside again; then → → moves on.
    arrow(&mut d, id, Dir::Left);
    assert_eq!(d.selection().unwrap().head.byte, 6);
    assert!(d.caret_in_code());
    arrow(&mut d, id, Dir::Right);
    arrow(&mut d, id, Dir::Right);
    assert_eq!(d.selection().unwrap().head.byte, 7);
    // Typing after the switch to outside.
    let mut d = doc("a `code` b\n");
    caret(&mut d, id, 5);
    arrow(&mut d, id, Dir::Right);
    arrow(&mut d, id, Dir::Right);
    d.insert_text("x");
    assert!(none_code(&d, id, "x"), "{:?}", d.markdown());
    assert_eq!(d.markdown(), "a `code`x b\n");
    // And after the switch back inside.
    let mut d = doc("a `code` b\n");
    caret(&mut d, id, 7);
    arrow(&mut d, id, Dir::Left);
    arrow(&mut d, id, Dir::Left);
    assert!(type_each(&mut d, id, "x"));
    assert_eq!(d.markdown(), "a `codex` b\n");
}

#[test]
fn rich_doc_m1_arrow_switches_sides_at_the_start_of_code() {
    // Arrive from inside (←): inside; ← again: outside, no move.
    let mut d = doc("a `code` b\n");
    let id = text_ids(&d)[0];
    caret(&mut d, id, 3);
    arrow(&mut d, id, Dir::Left);
    assert_eq!(d.selection().unwrap().head.byte, 2);
    assert!(d.caret_in_code());
    arrow(&mut d, id, Dir::Left);
    assert_eq!(d.selection().unwrap().head.byte, 2);
    assert!(!d.caret_in_code());
    d.insert_text("x");
    assert_eq!(d.markdown(), "a x`code` b\n");
    // Arrive from outside (→): outside; → again: inside, no move.
    let mut d = doc("a `code` b\n");
    caret(&mut d, id, 1);
    arrow(&mut d, id, Dir::Right);
    assert!(!d.caret_in_code());
    arrow(&mut d, id, Dir::Right);
    assert_eq!(d.selection().unwrap().head.byte, 2);
    assert!(d.caret_in_code());
    assert!(type_each(&mut d, id, "x"));
    assert_eq!(d.markdown(), "a `xcode` b\n");
}

#[test]
fn rich_doc_m1_click_at_the_end_of_code() {
    for src in ["a `code` b\n", "a `code`\n"] {
        // Right of the box: outside (a plain caret placement).
        let mut d = doc(src);
        let id = text_ids(&d)[0];
        caret(&mut d, id, 6);
        assert!(!d.caret_in_code(), "{src:?}");
        d.insert_text("x");
        assert!(none_code(&d, id, "x"), "{:?}", d.markdown());
        // Right half of the last character, in the box: inside.
        let mut d = doc(src);
        caret(&mut d, id, 6);
        assert!(d.set_code_side(true));
        assert!(d.caret_in_code());
        assert!(type_each(&mut d, id, "x"), "{:?}", d.markdown());
    }
    // Not at an edge: nothing to set.
    let mut d = doc("a `code` b\n");
    let id = text_ids(&d)[0];
    caret(&mut d, id, 1);
    assert!(!d.set_code_side(true));
    assert!(!d.step_code_boundary(Dir::Right));
}

#[test]
fn rich_doc_m1_backtick_rule_closes_code_outside() {
    let mut d = doc("a\n");
    let id = text_ids(&d)[0];
    caret(&mut d, id, 1);
    for c in " `co`".chars() {
        d.insert_text(&c.to_string());
    }
    assert!(!d.caret_in_code(), "{:?}", d.markdown());
    d.insert_text("x");
    assert!(none_code(&d, id, "x"), "{:?}", d.markdown());
    assert_eq!(d.markdown(), "a `co`x\n");
}

#[test]
fn rich_doc_m1_other_moves_and_backspace_leave_code() {
    // Typing code, then a move (Shift, ⌘←→, up/down all set a selection):
    // outside.
    let mut d = doc("a `code` b\n");
    let id = text_ids(&d)[0];
    caret(&mut d, id, 5);
    arrow(&mut d, id, Dir::Right);
    d.set_selection(Some(Selection {
        anchor: Pos { node: id, byte: 0 },
        head: Pos { node: id, byte: 6 },
    }));
    caret(&mut d, id, 6);
    assert!(!d.caret_in_code());
    // Backspace past the whole span: no code on either side, outside.
    let mut d = doc("a `c` b\n");
    caret(&mut d, id, 2);
    arrow(&mut d, id, Dir::Right); // the start of code: inside, no move
    arrow(&mut d, id, Dir::Right); // over `c` to its end: inside
    assert_eq!(d.selection().unwrap().head.byte, 3);
    assert!(d.caret_in_code());
    d.delete(Some(Pos { node: id, byte: 2 }));
    assert!(!d.caret_in_code(), "{:?}", d.markdown());
    d.insert_text("x");
    assert!(none_code(&d, id, "x"), "{:?}", d.markdown());
}

/// Two mark spans on a short text: every pair of ranges, so crossing
/// spans and edges that meet inside a word (ticket rmdv-wysiwyg-m2-flank).
/// The written node reads back as the model, alone and after an HTML block
/// that makes the CJK rewrite skip.
#[test]
fn rich_text_structure_doc_flank_every_two_spans_read_back() {
    let kinds = [MarkKind::Bold, MarkKind::Italic, MarkKind::Strike];
    let mut failures = Vec::new();
    let mut checked = 0usize;
    for text in ["abc de", "a bc d", "中文。字"] {
        let ends: Vec<usize> = text
            .char_indices()
            .map(|(i, _)| i)
            .chain([text.len()])
            .collect();
        let ranges: Vec<(usize, usize)> = ends
            .iter()
            .flat_map(|&a| ends.iter().filter(move |&&b| b > a).map(move |&b| (a, b)))
            // A span with a space at an edge is written with the space
            // outside it: another limit, not this one.
            .filter(|&(a, b)| {
                !text[a..].starts_with(char::is_whitespace)
                    && !text[..b].ends_with(char::is_whitespace)
            })
            .collect();
        for (ka, kb) in [(0, 1), (1, 0), (0, 2), (1, 2)] {
            for &ra in &ranges {
                for &rb in &ranges {
                    let mut rich = Rich::default();
                    for (i, c) in text.char_indices() {
                        let mut m = Marks::default();
                        m.set(kinds[ka], ra.0 <= i && i < ra.1);
                        if rb.0 <= i && i < rb.1 {
                            m.set(kinds[kb], true);
                        }
                        rich.push(&c.to_string(), &m);
                    }
                    checked += 1;
                    let node = text_node(rich.clone(), Role::Paragraph, vec![], Syntax::default());
                    let (back, count, written) = reparse(&node);
                    let after = doc(&format!("<div>\n```\n</div>\n\n{written}"));
                    let last = after.nodes().last().and_then(|n| n.rich().cloned());
                    // The delimiter character may differ where a span is
                    // reopened; the look may not.
                    let same = |r: &Rich| {
                        r.text() == rich.text()
                            && text.char_indices().all(|(i, _)| {
                                let m = |r: &Rich| {
                                    r.runs()
                                        .find(|(g, _)| g.contains(&i))
                                        .map(|(_, m)| m.clone())
                                        .unwrap_or_default()
                                };
                                m(r).same_style(&m(&rich))
                            })
                    };
                    if count != 1 || !same(&back) || !last.as_ref().is_some_and(same) {
                        let show = |r: &Rich| {
                            r.runs()
                                .map(|(g, m)| {
                                    format!(
                                        "{:?}{}{}{}",
                                        &r.text()[g],
                                        if m.bold { "B" } else { "" },
                                        if m.italic { "I" } else { "" },
                                        if m.strike { "S" } else { "" }
                                    )
                                })
                                .collect::<Vec<_>>()
                                .join(" ")
                        };
                        let text_ok = back.text() == rich.text()
                            && last.as_ref().is_some_and(|l| l.text() == rich.text());
                        failures.push(format!(
                            "{} {text:?} {:?}{ra:?} {:?}{rb:?}: {written:?}\n  want {}\n  got  {}\n  html {}",
                            if text_ok { "MARKS" } else { "TEXT" },
                            kinds[ka],
                            kinds[kb],
                            show(&rich),
                            show(&back),
                            last.as_ref().map(show).unwrap_or_default()
                        ));
                    }
                }
            }
        }
    }
    assert!(
        failures.is_empty(),
        "{} of {checked} ({} text):\n{}",
        failures.len(),
        failures.iter().filter(|f| f.starts_with("TEXT")).count(),
        failures
            .iter()
            .filter(|f| f.starts_with("TEXT"))
            .take(15)
            .chain(failures.iter().filter(|f| f.starts_with("MARKS")).take(15))
            .cloned()
            .collect::<Vec<_>>()
            .join("\n")
    );
}

#[test]
fn rich_doc_m5_list_nested_with_a_tab_is_editable() {
    // pulldown-cmark starts the tab-nested list at the line end before it;
    // the leaves used to overlap and the whole file became one opaque leaf.
    for (src, want) in [
        (
            "- dash item\n\t- tab nested\n",
            // Known limit (decisions.md, M5): the edited line's tab becomes
            // the parent item's two-space indent; other lines keep theirs.
            "- dash item\n  - xtab nested\n",
        ),
        (
            "# T\n\n1. one\n\t1. inner\n\nAfter.\n",
            "# T\n\n1. one\n\t1. inner\n\nxAfter.\n",
        ),
        ("- a\r\n\t- b\r\n", "- a\r\n  - xb\r\n"),
    ] {
        let mut d = doc(src);
        assert_eq!(d.markdown(), src);
        assert!(d.nodes().iter().all(|n| !n.is_opaque()), "{src:?}");
        let last = *text_ids(&d).last().unwrap();
        caret(&mut d, last, 0);
        type_str(&mut d, "x");
        assert_eq!(d.markdown(), want);
        // And it reads back as the same structure.
        let again = doc(want);
        assert_eq!(again.nodes().len(), d.nodes().len());
    }
}

#[test]
fn rich_doc_m5_tab_edge_cases_round_trip() {
    // Review r1 #8: a tab wider than the item's indent, a tab-nested list
    // inside a quote.
    for src in [
        "- a\n\n\t\tcode\n",
        "- a\n\n\tpara\n",
        "> - a\n>\t- b\n",
        "1. one\n\t- inner\n\n\t  more\n",
    ] {
        let mut d = doc(src);
        assert_eq!(d.markdown(), src, "open {src:?}");
        assert!(
            !(d.nodes().len() == 1 && d.nodes()[0].is_opaque()),
            "{src:?}: the whole file became opaque"
        );
        let first = text_ids(&d)[0];
        caret(&mut d, first, 0);
        type_str(&mut d, "x");
        let out = d.markdown();
        assert_eq!(out.replacen('x', "", 1), src, "{src:?} -> {out:?}");
    }
}
