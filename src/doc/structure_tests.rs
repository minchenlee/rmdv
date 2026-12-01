//! M2 text structure at the model layer (spec 4.1, 5.2, 6.3, 6.4). Every
//! test name starts with `rich_text_structure_doc_`.

use std::collections::HashMap;

use super::tests::{
    applied, assert_model_matches_file, at, caret, doc, doc_at, doc_typed, escape_shapes,
    item_shape, select, stays_in_node, text_node, text_of, type_str, Rng,
};
use super::*;

/// A container as a test sees it: its kind and a key numbered by first
/// appearance, so two parses compare equal.
#[derive(Clone, PartialEq, Eq, Debug)]
pub(super) enum C {
    Q(usize),
    L(usize, bool, bool),
    I(usize),
}

/// One leaf: path, text or opaque, role, task, text, hard breaks.
pub(super) type Leaf = (
    Vec<C>,
    bool,
    Option<Role>,
    Option<bool>,
    String,
    Vec<(usize, HardBreak)>,
);

/// The leaves of a document, without empty paragraphs outside lists (they
/// write nothing).
pub(super) fn leaves(d: &Document) -> Vec<Leaf> {
    let mut keys: HashMap<u64, usize> = HashMap::new();
    let mut num = |k: u64| {
        let n = keys.len();
        *keys.entry(k).or_insert(n)
    };
    d.nodes()
        .iter()
        .filter(|n| {
            !(n.role() == Some(Role::Paragraph)
                && n.path().is_empty()
                && n.rich().is_some_and(Rich::is_empty))
        })
        .map(|n| {
            let path = n
                .path()
                .iter()
                .map(|c| match c {
                    Container::Quote { key } => C::Q(num(*key)),
                    Container::List {
                        key,
                        ordered,
                        tight,
                    } => C::L(num(*key), *ordered, *tight),
                    Container::Item { key } => C::I(num(*key)),
                })
                .collect();
            (
                path,
                n.is_text(),
                n.role(),
                n.task(),
                n.rich().map(|r| r.text().to_string()).unwrap_or_default(),
                n.rich()
                    .map(|r| r.hard_breaks().to_vec())
                    .unwrap_or_default(),
            )
        })
        .collect()
}

/// The model and a fresh parse of the text it writes have the same leaves.
pub(super) fn assert_reparses(d: &Document, what: &str) {
    let out = d.markdown();
    let back = doc(&out);
    assert_eq!(leaves(&back), leaves(d), "{what}: file:\n{out}");
}

fn ul(k: usize, tight: bool) -> C {
    C::L(k, false, tight)
}

fn ol(k: usize, tight: bool) -> C {
    C::L(k, true, tight)
}

/// Sources with the M2 structures, each also in demo/ or tests/ fixtures.
pub(super) const STRUCTURES: &[&str] = &[
    "1. one\n2. two\n3. three\n",
    "3) three\n4) four\n",
    "1. one\n1. one again\n1. and again\n",
    "- [ ] open\n- [x] done\n- [X] DONE\n",
    "1. [ ] ordered task\n2. [x] done\n",
    "- a\n  - b\n    - c\n- d\n",
    "- a\n  1. b\n  2. c\n     - [ ] d\n- e\n",
    "> quote\n> more\n",
    "> one\n>\n> two\n",
    "> - a\n> - b\n",
    "- a\n\n  > quoted in an item\n- b\n",
    "> > deep\n> back\n",
    "- first para\n\n  second para\n\n- next\n",
    "- lazy\ncontinuation\n- b\n",
    "~~double~~ and ~single~ strike\n",
    "line one  \nhard break\n",
    "line one\\\nbackslash break\n",
    "- item  \n  hard in item\n",
    "- item\n\n  ```rust\n  fn main() {}\n  ```\n- next\n",
    "- item\n\n  | a | b |\n  |---|---|\n  | 1 | 2 |\n- next\n",
    "* star\n  + plus nested\n    - minus deeper\n",
];

#[test]
fn rich_text_structure_doc_parse_shapes() {
    let cases: Vec<(&str, Vec<Leaf>)> = vec![
        (
            "1. one\n2. two\n",
            vec![
                (
                    vec![ol(0, true), C::I(1)],
                    true,
                    Some(Role::Paragraph),
                    None,
                    "one".into(),
                    vec![],
                ),
                (
                    vec![ol(0, true), C::I(2)],
                    true,
                    Some(Role::Paragraph),
                    None,
                    "two".into(),
                    vec![],
                ),
            ],
        ),
        (
            "- [ ] open\n- [x] done\n",
            vec![
                (
                    vec![ul(0, true), C::I(1)],
                    true,
                    Some(Role::Paragraph),
                    Some(false),
                    "open".into(),
                    vec![],
                ),
                (
                    vec![ul(0, true), C::I(2)],
                    true,
                    Some(Role::Paragraph),
                    Some(true),
                    "done".into(),
                    vec![],
                ),
            ],
        ),
        (
            "- a\n  - b\n- c\n",
            vec![
                (
                    vec![ul(0, true), C::I(1)],
                    true,
                    Some(Role::Paragraph),
                    None,
                    "a".into(),
                    vec![],
                ),
                (
                    vec![ul(0, true), C::I(1), ul(2, true), C::I(3)],
                    true,
                    Some(Role::Paragraph),
                    None,
                    "b".into(),
                    vec![],
                ),
                (
                    vec![ul(0, true), C::I(4)],
                    true,
                    Some(Role::Paragraph),
                    None,
                    "c".into(),
                    vec![],
                ),
            ],
        ),
        (
            "> q\n>\n> - a\n",
            vec![
                (
                    vec![C::Q(0)],
                    true,
                    Some(Role::Paragraph),
                    None,
                    "q".into(),
                    vec![],
                ),
                (
                    vec![C::Q(0), ul(1, true), C::I(2)],
                    true,
                    Some(Role::Paragraph),
                    None,
                    "a".into(),
                    vec![],
                ),
            ],
        ),
        (
            "- one\n\n  two\n",
            vec![
                (
                    vec![ul(0, false), C::I(1)],
                    true,
                    Some(Role::Paragraph),
                    None,
                    "one".into(),
                    vec![],
                ),
                (
                    vec![ul(0, false), C::I(1)],
                    true,
                    Some(Role::Paragraph),
                    None,
                    "two".into(),
                    vec![],
                ),
            ],
        ),
        (
            "a  \nb\\\nc\n",
            vec![(
                vec![],
                true,
                Some(Role::Paragraph),
                None,
                "a\nb\nc".into(),
                vec![(1, HardBreak::Spaces(2)), (3, HardBreak::Backslash)],
            )],
        ),
        (
            "- x\n\n  ```\n  code\n  ```\n",
            vec![
                (
                    vec![ul(0, false), C::I(1)],
                    true,
                    Some(Role::Paragraph),
                    None,
                    "x".into(),
                    vec![],
                ),
                (
                    vec![ul(0, false), C::I(1)],
                    false,
                    None,
                    None,
                    "".into(),
                    vec![],
                ),
            ],
        ),
    ];
    for (src, want) in cases {
        let d = doc(src);
        assert_eq!(d.markdown(), src);
        assert_eq!(leaves(&d), want, "{src:?}");
    }
}

#[test]
fn rich_text_structure_doc_strike_keeps_its_delimiter() {
    let d = doc("~one~ ~~two~~\n");
    let r = d.nodes()[0].rich().unwrap();
    let delims: Vec<StrikeDelim> = r
        .runs()
        .filter(|(_, m)| m.strike)
        .map(|(_, m)| m.strike_delim)
        .collect();
    assert_eq!(delims, vec![StrikeDelim::Single, StrikeDelim::Double]);
    let (mut d, _) = doc_at("~one~ ~~two~~\n", 0, 2);
    d.insert_text("X");
    assert_eq!(d.markdown(), "~onXe~ ~~two~~\n");
}

#[test]
fn rich_text_structure_doc_round_trip_and_reparse() {
    for src in STRUCTURES {
        let d = doc(src);
        assert_eq!(d.markdown(), *src);
        assert!(
            d.nodes().iter().any(|n| n.is_text()),
            "{src:?}: no text leaf"
        );
        assert_reparses(&d, src);
    }
}

/// Typing in any text leaf of the M2 structures changes only that leaf's
/// lines, and the file reads back to the model (gates 1 and 2).
#[test]
fn rich_text_structure_doc_edit_each_leaf_locally() {
    let mut failures = Vec::new();
    for src in STRUCTURES {
        let base = doc(src);
        for i in 0..base.nodes().len() {
            if !base.nodes()[i].is_text() {
                continue;
            }
            for at_end in [false, true] {
                let mut d = doc(src);
                let n = &d.nodes()[i];
                let (id, len) = (n.id(), n.rich().unwrap().len());
                caret(&mut d, id, if at_end { len } else { 0 });
                d.insert_text("Z");
                let out = d.markdown();
                if let Err(e) = stays_in_node(&base, src, i, &out) {
                    failures.push(format!("{src:?} leaf {i}: {e}: {out:?}"));
                }
                let back = doc(&out);
                if leaves(&back) != leaves(&d) {
                    failures.push(format!("{src:?} leaf {i}: reads back wrong: {out:?}"));
                }
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn rich_text_structure_doc_ordered_items_keep_their_numbers() {
    // A new item: the item before plus one.
    let (mut d, _) = doc_at("3. a\n4. b\n", 1, 1);
    d.split();
    type_str(&mut d, "c");
    assert_eq!(d.markdown(), "3. a\n4. b\n5. c\n");
    // The author wrote `1.` everywhere: so does the new item.
    let (mut d, _) = doc_at("1. a\n1. b\n", 1, 1);
    d.split();
    type_str(&mut d, "c");
    assert_eq!(d.markdown(), "1. a\n1. b\n1. c\n");
    // A new item in the middle: the lines after it keep their numbers.
    let (mut d, _) = doc_at("1. a\n2. b\n3. c\n", 0, 1);
    d.split();
    type_str(&mut d, "x");
    assert_eq!(d.markdown(), "1. a\n2. x\n2. b\n3. c\n");
    // `)` delimiter kept.
    let (mut d, _) = doc_at("1) a\n", 0, 1);
    d.split();
    type_str(&mut d, "b");
    assert_eq!(d.markdown(), "1) a\n2) b\n");
}

#[test]
fn rich_text_structure_doc_item_markers() {
    let d = doc("3. a\n4. b\n   - [x] c\n\n   more\n");
    let m = |i: usize| d.item_markers(i);
    let num = |n| {
        Some(ItemMarker {
            marker: Marker::Number(n),
            task: None,
        })
    };
    assert_eq!(m(0), vec![num(3)]);
    assert_eq!(m(1), vec![num(4)]);
    assert_eq!(
        m(2),
        vec![
            None,
            Some(ItemMarker {
                marker: Marker::Bullet,
                task: Some(true),
            })
        ]
    );
    // The second paragraph of item 4 shows no marker.
    assert_eq!(m(3), vec![None]);
}

#[test]
fn rich_text_structure_doc_task_boxes_kept() {
    let mut d = doc("- [X] upper\n- [ ]\ttab\n");
    for i in 0..2 {
        let id = d.nodes()[i].id();
        let len = d.nodes()[i].rich().unwrap().len();
        caret(&mut d, id, len);
        d.insert_text("!");
    }
    assert_eq!(d.markdown(), "- [X] upper!\n- [ ]\ttab!\n");
}

#[test]
fn rich_text_structure_doc_hard_breaks_written_as_read() {
    let src = "two  \nspaces\\\nslash\n";
    let mut d = doc(src);
    let id = d.nodes()[0].id();
    let len = d.nodes()[0].rich().unwrap().len();
    caret(&mut d, id, len);
    d.insert_text("!");
    assert_eq!(d.markdown(), "two  \nspaces\\\nslash!\n");
    // In a quote the next line keeps the prefix.
    let (mut d, _) = doc_at("> a  \n> b\n", 0, 0);
    d.insert_text("X");
    assert_eq!(d.markdown(), "> Xa  \n> b\n");
}

#[test]
fn rich_text_structure_doc_lazy_continuation_kept_while_clean() {
    let src = "> a\nlazy\n\n- b\nlazy too\n";
    let d = doc(src);
    assert_eq!(d.markdown(), src);
    assert_reparses(&d, src);
}

#[test]
fn rich_text_structure_doc_soft_break_in_nested_containers() {
    let (mut d, _) = doc_at("> - a\n>   b\n", 0, 0);
    d.insert_text("X");
    assert_eq!(d.markdown(), "> - Xa\n>   b\n");
}

#[test]
fn rich_text_structure_doc_selection_across_structures_reads_back() {
    let mut d = doc("- a\n  - b\n> q\n");
    let (a, q) = (d.nodes()[0].id(), d.nodes()[2].id());
    select(&mut d, (a, 1), (q, 0));
    d.delete(None);
    assert_reparses(&d, "delete across a nested list and a quote");
}

// ---- Editing commands (spec 6.3, ⌘K, Shift+Enter).

#[test]
fn rich_text_structure_doc_toggle_task_one_undo() {
    let src = "- [ ] a\n- [x] b\n";
    let mut d = doc(src);
    let id = d.nodes()[0].id();
    applied(d.toggle_task(Some(id)), &d, "- [x] a\n- [x] b\n");
    applied(d.undo(), &d, src);
    // A selection: all checked unless all are checked already.
    let (a, b) = (d.nodes()[0].id(), d.nodes()[1].id());
    select(&mut d, (a, 0), (b, 1));
    applied(d.toggle_task(None), &d, "- [x] a\n- [x] b\n");
    applied(d.toggle_task(None), &d, "- [ ] a\n- [ ] b\n");
    // Not a task item: nothing.
    let mut d = doc("- a\n");
    let id = d.nodes()[0].id();
    assert!(d.toggle_task(Some(id)).is_none());
}

#[test]
fn rich_text_structure_doc_indent_and_outdent() {
    let (mut d, _) = doc_at("- a\n- b\n", 0, 0);
    assert!(d.indent().is_none(), "the first item cannot go deeper");
    at(&mut d, 1, 1);
    applied(d.indent(), &d, "- a\n  - b\n");
    assert_reparses(&d, "indent");
    assert_eq!(d.nodes()[1].list_depth(), 2);
    applied(d.outdent(), &d, "- a\n- b\n");
    assert_reparses(&d, "outdent");
    applied(d.outdent(), &d, "- a\n\nb\n");
    assert_reparses(&d, "outdent out of the list");
    // Ordered: the new list starts at 1.
    let (mut d, _) = doc_at("1. a\n2. b\n3. c\n", 1, 0);
    applied(d.indent(), &d, "1. a\n   1. b\n3. c\n");
    assert_reparses(&d, "indent ordered");
    // One undo.
    applied(d.undo(), &d, "1. a\n2. b\n3. c\n");
}

#[test]
fn rich_text_structure_doc_indent_keeps_children() {
    // `b` takes its children along.
    let (mut d, _) = doc_at("- a\n- b\n  - c\n", 1, 0);
    applied(d.indent(), &d, "- a\n  - b\n    - c\n");
    assert_reparses(&d, "indent with children");
    applied(d.outdent(), &d, "- a\n- b\n  - c\n");
}

#[test]
fn rich_text_structure_doc_enter_in_empty_item_leaves_one_level() {
    let (mut d, _) = doc_at("- a\n  - b\n", 1, 1);
    d.split().unwrap();
    assert_eq!(d.nodes()[2].list_depth(), 2);
    d.split().unwrap();
    assert_eq!(d.nodes()[2].list_depth(), 1, "nested: one level out");
    type_str(&mut d, "c");
    assert_eq!(d.markdown(), "- a\n  - b\n- c\n");
    assert_reparses(&d, "enter out of a nested list");
}

#[test]
fn rich_text_structure_doc_backspace_removes_the_item() {
    // Nested: the item goes, the text stays in the parent item.
    let (mut d, _) = doc_at("- a\n  - b\n", 1, 0);
    d.join_backward().unwrap();
    assert_eq!(d.nodes()[1].list_depth(), 1);
    assert!(!d.nodes()[1].is_item() || d.item_markers(1) == vec![None]);
    assert_reparses(&d, "backspace in a nested item");
    // In a quote: the quote goes.
    let (mut d, _) = doc_at("> q\n", 0, 0);
    applied(d.join_backward(), &d, "q\n");
}

#[test]
fn rich_text_structure_doc_insert_line_break() {
    let (mut d, _) = doc_at("ab\n", 0, 1);
    d.insert_line_break().unwrap();
    assert_eq!(text_of(&d, 0), "a\nb");
    assert_eq!(d.markdown(), "a\\\nb\n");
    assert_reparses(&d, "line break");
    applied(d.undo(), &d, "ab\n");
    // In an item the next line keeps the indentation.
    let (mut d, _) = doc_at("- ab\n", 0, 1);
    applied(d.insert_line_break(), &d, "- a\\\n  b\n");
}

#[test]
fn rich_text_structure_doc_set_and_remove_link() {
    let mut d = doc("see docs here\n");
    let id = d.nodes()[0].id();
    select(&mut d, (id, 4), (id, 8));
    applied(
        d.set_link("https://x.dev"),
        &d,
        "see [docs](https://x.dev) here\n",
    );
    // The caret in the link: the link and its URL.
    caret(&mut d, id, 6);
    let (a, b, url) = d.link_at_caret().unwrap();
    assert_eq!((a.byte, b.byte, &*url), (4, 8, "https://x.dev"));
    // A collapsed caret in a link changes its URL.
    applied(
        d.set_link("https://y.dev"),
        &d,
        "see [docs](https://y.dev) here\n",
    );
    caret(&mut d, id, 6);
    applied(d.remove_link(), &d, "see docs here\n");
    applied(d.undo(), &d, "see [docs](https://y.dev) here\n");
    // An empty URL removes the link.
    caret(&mut d, id, 5);
    applied(d.set_link(""), &d, "see docs here\n");
    // No link at a plain caret.
    caret(&mut d, id, 1);
    assert!(d.link_at_caret().is_none());
}

#[test]
fn rich_text_structure_doc_insert_link_one_undo() {
    let (mut d, id) = doc_at("see here\n", 0, 4);
    applied(
        d.insert_link("docs", "https://x.dev"),
        &d,
        "see [docs](https://x.dev)here\n",
    );
    assert_eq!(d.selection().unwrap().head.byte, 8);
    applied(d.undo(), &d, "see here\n");
    // With a selection it is `set_link`.
    select(&mut d, (id, 0), (id, 3));
    applied(d.insert_link("ignored", "u"), &d, "[see](u) here\n");
}

#[test]
fn rich_text_structure_doc_block_input_rules() {
    let cases = [
        ("1. a", "1. a\n"),
        ("１．\u{3000}a", "1. a\n"),
        ("> q", "> q\n"),
        ("＞ q", "> q\n"),
        ("[] t", "- [ ] t\n"),
        ("- [ ] t", "- [ ] t\n"),
        ("> - x", "> - x\n"),
    ];
    for (typed, want) in cases {
        let d = doc_typed("", 0, 0, typed);
        assert_eq!(d.markdown(), want, "{typed:?}");
        assert_reparses(&d, typed);
    }
    // One undo after a conversion gives the typed characters back.
    let mut d = doc_typed("", 0, 0, "> ");
    assert_eq!(d.nodes()[0].path().len(), 1);
    d.undo().unwrap();
    assert_eq!(text_of(&d, 0), "> ");
    // A new ordered item after a list joins it.
    let d = doc_typed("1. a\n\nb\n", 1, 0, "1. ");
    assert_eq!(d.markdown(), "1. a\n2. b\n");
}

#[test]
fn rich_text_structure_doc_lists_stay_apart_when_the_paragraph_between_goes() {
    // decisions line 38: two lists with one marker and a paragraph between.
    // With the paragraph gone they must not read back as one list.
    for src in [
        "- a\n\nmid\n\n- b\n",
        "1. a\n\nmid\n\n1. b\n",
        "- a\n- x\n\nmid\n\n- b\n",
    ] {
        // Delete the text of the paragraph.
        let mut d = doc(src);
        let i = d.nodes().iter().position(|n| n.path().is_empty()).unwrap();
        let id = d.nodes()[i].id();
        select(&mut d, (id, 0), (id, 3));
        d.delete(None);
        assert_model_matches_file(&d);
        assert_reparses(&d, src);
        // Remove the paragraph node, as a block selection delete does.
        let mut d = doc(src);
        let i = d.nodes().iter().position(|n| n.path().is_empty()).unwrap();
        d.replace(i..i + 1, Vec::new(), None, EditKind::Delete);
        assert_model_matches_file(&d);
        assert_reparses(&d, src);
    }
}

#[test]
fn rich_text_structure_doc_escape_property_cjk_and_fullwidth() {
    const CJK_ALPHABET: &[char] = &[
        'a', 'b', '1', '9', ' ', '\t', '\u{3000}', '\\', '*', '_', '`', '[', ']', '(', ')', '<',
        '>', '#', '-', '+', '=', '.', '!', '&', ';', '~', '$', '|', '中', '文', '國', '字', 'あ',
        'ア', '한', '，', '。', '、', '：', '；', '！', '？', '（', '）', '「', '」', '『', '』',
        '《', '》', '【', '】', '～', '—', '…', '・', '“', '”', '‘', '’', '＊', '＿', '｀', '［',
        '］', '＜', '＞', '＃', '－', '＋', '＝', '．', '＼', '＆', '｜', '＄',
    ];
    // The shapes of `rich_doc_escape_property`, an ordered item and a quote.
    let mut shapes = escape_shapes();
    shapes.push(item_shape(3, true, "1. ", "   "));
    let quote = vec![Container::Quote { key: 5 }];
    shapes.push((Role::Paragraph, quote, Syntax::default()));

    let mut rng = Rng(0x517c_c1b7_2722_0a95);
    for round in 0..3000 {
        let len = 1 + rng.next() % 24;
        let text: String = (0..len).map(|_| rng.pick(CJK_ALPHABET)).collect();
        let text = text.trim_matches([' ', '\t']).to_string();
        if text.is_empty() {
            continue;
        }
        let shape = shapes[round % shapes.len()].clone();
        let (role, path) = (shape.0, shape.1.clone());
        let written = Markdown.write_node(&text_node(Rich::plain(&text), shape));
        let back = doc(&written);
        assert_eq!(back.nodes().len(), 1, "{text:?} -> {written:?}");
        let got = &back.nodes()[0];
        assert_eq!(got.role(), Some(role), "{text:?} -> {written:?}");
        assert_eq!(got.path().len(), path.len(), "{text:?} -> {written:?}");
        let rich = got.rich().unwrap();
        assert_eq!(rich.text(), text, "{text:?} -> {written:?}");
        assert!(
            rich.runs().all(|(_, m)| *m == Marks::default()),
            "{text:?} -> {written:?}"
        );
    }

    // Marked text and breaks with CJK and fullwidth punctuation.
    let chunks = [
        "中文",
        "（括號）",
        "「引號」",
        "あいう",
        "한글",
        "alpha",
        "！",
        "＊",
        "#",
        "1.",
        "~",
    ];
    for round in 0..1500 {
        let shape = shapes[round % shapes.len()].clone();
        let single_line = matches!(shape.0, Role::Heading(_));
        let mut rich = Rich::default();
        let n = 1 + rng.next() % 7;
        for k in 0..n {
            if k > 0 {
                match if single_line { 3 } else { rng.next() % 5 } {
                    0 => rich.push_break(&Marks::default()),
                    1 => rich.push_hard_break(HardBreak::Backslash, &Marks::default()),
                    2 => rich.push("　", &Marks::default()),
                    _ => rich.push(" ", &Marks::default()),
                }
            }
            let w = rng.pick(&chunks);
            let mut m = Marks::default();
            if !w.chars().any(|c| matches!(c, '#' | '~' | '＊') || c == '.') {
                m.bold = rng.next() % 3 == 0;
                m.italic = rng.next() % 3 == 0;
                m.strike = rng.next() % 4 == 0;
                m.code = rng.next() % 6 == 0;
                if rng.next() % 6 == 0 {
                    m.link = Some(std::sync::Arc::from("https://x.y/a"));
                }
            }
            rich.push(w, &m);
        }
        let written = Markdown.write_node(&text_node(rich.clone(), shape));
        let back = doc(&written);
        assert_eq!(back.nodes().len(), 1, "{written:?}");
        let got = back.nodes()[0].rich().unwrap();
        assert_eq!(got.text(), rich.text(), "{written:?}");
        assert_eq!(got.breaks(), rich.breaks(), "{written:?}");
        assert_eq!(got.hard_breaks(), rich.hard_breaks(), "{written:?}");
        let styles = |r: &Rich| {
            let mut v: Vec<(
                std::ops::Range<usize>,
                bool,
                bool,
                bool,
                bool,
                Option<String>,
            )> = Vec::new();
            for (g, m) in r.runs() {
                let s = (
                    g,
                    m.bold,
                    m.italic,
                    m.strike,
                    m.code,
                    m.link.as_deref().map(str::to_string),
                );
                match v.last_mut() {
                    Some(prev)
                        if prev.1 == s.1
                            && prev.2 == s.2
                            && prev.3 == s.3
                            && prev.4 == s.4
                            && prev.5 == s.5 =>
                    {
                        prev.0.end = s.0.end;
                    }
                    _ => v.push(s),
                }
            }
            v
        };
        assert_eq!(styles(got), styles(&rich), "{written:?}");
    }
}

#[test]
fn rich_text_structure_doc_inline_input_rules() {
    let cases = [
        ("~~strike~~", "strike", true, None),
        ("～～刪除～～", "刪除", true, None),
        (
            "[docs](https://x.dev)",
            "docs",
            false,
            Some("https://x.dev"),
        ),
        (
            "【文件】（https://x.dev）",
            "文件",
            false,
            Some("https://x.dev"),
        ),
        ("［字］（http：//x.dev）", "字", false, Some("http://x.dev")),
    ];
    for (typed, want_text, want_strike, want_link) in cases {
        let mut d = doc_typed("", 0, 0, typed);
        let r = d.nodes()[0].rich().unwrap().clone();
        assert_eq!(r.text(), want_text, "{typed:?}");
        let (_, m) = r.runs().next().unwrap();
        assert_eq!(m.strike, want_strike, "{typed:?}");
        assert_eq!(m.link.as_deref(), want_link, "{typed:?}");
        // One undo restores the typed characters.
        d.undo().unwrap();
        assert_eq!(text_of(&d, 0), typed, "{typed:?}");
    }
    // Inside inline code `[x](url)` must not convert to a link.
    let d = doc_typed("`a `\n", 0, 1, "[x](u)");
    assert!(d.nodes()[0]
        .rich()
        .unwrap()
        .runs()
        .all(|(_, m)| m.link.is_none()));
}

#[test]
fn rich_text_structure_doc_indent_and_outdent_with_opaque() {
    // Tight fenced code block inside an item: indent, outdent, outdent out of list.
    let src = "- a\n- b\n  ```rust\n  fn main() {}\n  ```\n";
    let (mut d, _) = doc_at(src, 1, 0);
    d.indent().unwrap();
    assert_eq!(
        d.markdown(),
        "- a\n  - b\n    ```rust\n    fn main() {}\n    ```\n"
    );
    assert_reparses(&d, "indent tight item with code block");
    applied(d.outdent(), &d, src);
    assert_reparses(&d, "outdent tight item with code block back");
    applied(d.outdent(), &d, "- a\n\nb\n\n```rust\nfn main() {}\n```\n");
    assert_reparses(&d, "outdent tight item with code block out of list");
    applied(d.undo(), &d, src);

    // Loose item with fenced code block: indent, outdent, outdent out of list.
    let src = "- a\n\n- b\n\n  ```rust\n  fn main() {}\n  ```\n";
    let (mut d, _) = doc_at(src, 1, 0);
    d.indent().unwrap();
    assert_eq!(
        d.markdown(),
        "- a\n\n  - b\n\n    ```rust\n    fn main() {}\n    ```\n"
    );
    assert_reparses(&d, "indent loose item with code block");
    applied(d.outdent(), &d, src);

    // Table inside an item.
    let src = "- a\n\n- b\n\n  | h1 | h2 |\n  |---|---|\n  | 1 | 2 |\n";
    let (mut d, _) = doc_at(src, 1, 0);
    d.indent().unwrap();
    assert_eq!(
        d.markdown(),
        "- a\n\n  - b\n\n    | h1 | h2 |\n    |---|---|\n    | 1 | 2 |\n"
    );
    assert_reparses(&d, "indent item with table");
    applied(d.outdent(), &d, src);

    // Ordered item whose marker width changes (10. -> 1.) changes its code indent.
    let src = "9. a\n\n10. b\n\n    ```\n    x\n    ```\n";
    let (mut d, _) = doc_at(src, 1, 0);
    d.indent().unwrap();
    assert_eq!(
        d.markdown(),
        "9. a\n\n   1. b\n\n      ```\n      x\n      ```\n"
    );
    assert_reparses(&d, "indent ordered 10. with code block");
    applied(d.outdent(), &d, src);

    // Opaque as the first leaf of an item.
    let src = "- a\n- ```\n  code\n  ```\n";
    let (mut d, _) = doc_at(src, 1, 0);
    applied(d.indent(), &d, "- a\n  - ```\n    code\n    ```\n");
    assert_reparses(&d, "indent opaque-first item");
    applied(d.outdent(), &d, src);
    applied(d.outdent(), &d, "- a\n\n```\ncode\n```\n");
    assert_reparses(&d, "outdent opaque-first item out of list");

    // Outdenting a nested item pulls later sibling items (including their opaque leaves) under it.
    let src = "- a\n\n  - b\n  - c\n\n    ```\n    child\n    ```\n";
    let (mut d, _) = doc_at(src, 1, 0);
    d.outdent().unwrap();
    assert_eq!(
        d.markdown(),
        "- a\n\n- b\n\n  - c\n\n    ```\n    child\n    ```\n"
    );
    assert_reparses(&d, "outdent pulls sibling with opaque");

    // Quoted list item with code block.
    let src = "> - a\n>\n> - b\n>\n>   ```\n>   q\n>   ```\n";
    let (mut d, _) = doc_at(src, 1, 0);
    d.indent().unwrap();
    assert_eq!(
        d.markdown(),
        "> - a\n>\n>   - b\n>\n>     ```\n>     q\n>     ```\n"
    );
    assert_reparses(&d, "indent quoted item with code block");
    applied(d.outdent(), &d, src);
}

#[test]
fn rich_text_structure_doc_quote_no_space_indent() {
    // Repro A: `>- a\n>- b\n` indenting `b` must keep `b` nested under `a` on reparse.
    let (mut d, _) = doc_at(">- a\n>- b\n", 1, 0);
    applied(d.indent(), &d, ">- a\n>   - b\n");
    assert_reparses(&d, "indent item in quote without space after >");

    // Repro B: `>- a\n>- b\n>   ```\n>   x\n>   ```\n` indenting `b` keeps code block inside `b`.
    let (mut d, _) = doc_at(">- a\n>- b\n>   ```\n>   x\n>   ```\n", 1, 0);
    d.indent().unwrap();
    assert_eq!(
        d.markdown(),
        ">- a\n>   - b\n>     ```\n>     x\n>     ```\n"
    );
    assert_reparses(
        &d,
        "indent item with code block in quote without space after >",
    );

    // Outdenting code block inside `>- a` back to the quote keeps indented lines intact.
    let (mut d, _) = doc_at(">- a\n>   ```\n>     x\n>   ```\n", 0, 0);
    applied(d.outdent(), &d, ">a\n>\n> ```\n>   x\n>```\n");
    assert_reparses(
        &d,
        "outdent item with indented code line to bare quote keeps indent",
    );
}

#[test]
fn rich_text_structure_doc_task_rule_on_later_leaf() {
    // Second paragraph of an item cannot become a task item: typing `[ ] `
    // must keep the literal characters instead of eating them.
    for (trigger, want) in [
        ("[ ] ", "- a\n\n  \\[ \\] b\n"),
        ("[] ", "- a\n\n  \\[\\] b\n"),
    ] {
        let d = doc_typed("- a\n\n  b\n", 1, 0, trigger);
        assert_eq!(d.nodes()[1].task(), None, "{trigger:?}");
        assert_eq!(text_of(&d, 1), format!("{trigger}b"), "{trigger:?}");
        assert_eq!(d.markdown(), want, "{trigger:?}");
        assert_reparses(&d, trigger);
    }

    // First leaf of the item still accepts `[ ] ` cleanly.
    let d = doc_typed("- a\n\n  b\n", 0, 0, "[ ] ");
    assert_eq!(d.nodes()[0].task(), Some(false));
    assert_eq!(d.markdown(), "- [ ] a\n\n  b\n");
}

#[test]
fn rich_text_structure_doc_outdent_indented_code_item() {
    let src = "- a\n-     code\n";
    let mut d = doc(src);
    assert!(
        !d.nodes()[1].is_text(),
        "indented code must parse as Opaque"
    );
    let id = d.nodes()[1].id();
    caret(&mut d, id, 0);
    d.outdent().unwrap();
    assert!(
        !d.nodes()[1].is_text(),
        "outdented indented code must remain Opaque, not Paragraph"
    );
    assert_eq!(d.markdown(), "- a\n\n```\ncode\n```\n");
    assert_reparses(&d, "outdent item whose first leaf is indented code");
    applied(d.undo(), &d, src);

    // Multi-line indented code inside an item keeps all lines (including whitespace-only ones) when outdented.
    let (mut d, _) = doc_at("- a\n-     line 1\n        \n      line 2\n", 1, 0);
    applied(d.outdent(), &d, "- a\n\n```\nline 1\n  \nline 2\n```\n");
    assert_reparses(&d, "outdent item with multiline indented code");

    // Standalone indented code item keeps indented form on outdent.
    let (mut d, _) = doc_at("-     code\n", 0, 0);
    applied(d.outdent(), &d, "    code\n");
    assert_reparses(&d, "outdent standalone indented code item");
}

#[test]
fn rich_text_structure_doc_untouched_indented_code_after_edited_list() {
    // 1) Turning a paragraph into a list item right before untouched indented code.
    let d = doc_typed("b\n\n    code\n", 0, 0, "- ");
    assert_eq!(d.markdown(), "- b\n\n```\ncode\n```\n");
    assert_reparses(&d, "paragraph becomes bullet before indented code");
    assert!(!doc(&d.markdown()).nodes()[1].is_text());

    // 2) Merging a paragraph into the preceding item right before untouched indented code.
    let (mut d, _) = doc_at("- a\n\npara\n\n    code\n", 1, 0);
    applied(d.join_backward(), &d, "- apara\n\n```\ncode\n```\n");
    assert_reparses(&d, "paragraph merged into item before indented code");

    // 3) Deleting the paragraph between a list item and untouched indented code.
    let mut d = doc("- a\n\nmid\n\n    code\n");
    let mid = d.nodes()[1].id();
    select(&mut d, (mid, 0), (mid, 3));
    applied(d.delete(None), &d, "- a\n\n```\ncode\n```\n");
    assert_reparses(&d, "deleted middle paragraph before indented code");
}

#[test]
fn rich_text_structure_doc_block_rule_noop_keeps_text() {
    // Non-heading block input rules do not fire when the node already has that
    // block shape, keeping literal characters. (Heading `# `..`###### ` is
    // exempt: even same-level `# ` eats the prefix without leaving literal `#`.)
    let d = doc_typed("- [ ] Item\n", 0, 0, "[] ");
    assert_eq!(d.nodes()[0].task(), Some(false));
    assert_eq!(text_of(&d, 0), "[] Item");
}

#[test]
fn rich_text_structure_doc_empty_item_does_not_fence_trailing_indented_code() {
    let mut d = doc("-\n\npara\n\n    code\n");
    let para = d.nodes()[1].id();
    select(&mut d, (para, 0), (para, 4));
    applied(d.delete(None), &d, "-\n\n    code\n");
    assert_reparses(&d, "empty item does not swallow top-level indented code");
}

#[test]
fn rich_text_structure_doc_outdent_item_keeps_blank_before_indented_code() {
    let src = "- a\n  - b\n\n        code\n";
    let (mut d, _) = doc_at(src, 1, 0);
    applied(d.outdent(), &d, "- a\n- b\n\n      code\n");
    assert_reparses(&d, "outdent keeps blank line before indented code child");
    applied(d.undo(), &d, src);
}

#[test]
fn rich_text_structure_doc_horizontal_rule_input_rule() {
    use super::rich::MarkKind;

    for trigger in ["---", "***", "___"] {
        let (mut d, orig_id) = doc_at("", 0, 0);
        type_str(&mut d, trigger);

        assert_eq!(
            d.markdown(),
            "---\n",
            "trigger {trigger:?} must convert to horizontal rule"
        );
        assert_eq!(d.nodes().len(), 2, "rule + trailing empty paragraph");
        assert!(!d.nodes()[0].is_text(), "first node must be Opaque rule");
        let after = d.selection().expect("caret after rule");
        assert!(after.is_collapsed());
        assert_eq!(
            after.head,
            Pos {
                node: d.nodes()[1].id(),
                byte: 0,
            }
        );

        // Typing immediately after continues inside the trailing paragraph.
        applied(d.insert_text("after"), &d, "---\n\nafter\n");
        applied(d.undo(), &d, "---\n");

        // 1x Cmd+Z restores literal trigger text with caret at end.
        d.undo().unwrap();
        assert_eq!(
            d.selection(),
            Some(Selection::caret(Pos {
                node: orig_id,
                byte: trigger.len(),
            }))
        );
        assert_eq!(text_of(&d, 0), trigger);
    }

    // Typing "---" between two existing blocks keeps surrounding blocks intact.
    let (mut mid, _) = doc_at("top\n\nbot\n", 0, 3);
    mid.split().unwrap();
    type_str(&mut mid, "---");
    assert_eq!(mid.markdown(), "top\n\n---\n\nbot\n");
    assert_reparses(&mid, "rule input rule between paragraphs");

    // Non-triggers: text before caret, text after caret, setext-like line break + "---",
    // inside list item, inside quote, inside inline code mark.
    let prefix = doc_typed("hello", 0, 5, "---");
    assert_eq!(prefix.nodes().len(), 1);
    assert_eq!(text_of(&prefix, 0), "hello---");

    let suffix = doc_typed("world", 0, 0, "---");
    assert_eq!(suffix.nodes().len(), 1);
    assert_eq!(text_of(&suffix, 0), "---world");

    let (mut setext, _) = doc_at("text", 0, 4);
    setext.insert_line_break().unwrap();
    type_str(&mut setext, "---");
    assert_eq!(setext.nodes().len(), 1);
    assert_eq!(setext.nodes()[0].role(), Some(Role::Paragraph));
    assert_eq!(text_of(&setext, 0), "text\n---");

    let in_list = doc_typed("- ", 0, 0, "---");
    assert_eq!(in_list.nodes().len(), 1);
    assert!(in_list.nodes()[0].is_item());
    assert_eq!(text_of(&in_list, 0), "---");

    let in_quote = doc_typed("", 0, 0, "> ---");
    assert_eq!(in_quote.nodes().len(), 1);
    assert_eq!(text_of(&in_quote, 0), "---");
    assert_eq!(in_quote.markdown(), "> \\---\n");

    let (mut in_code, _) = doc_at("", 0, 0);
    in_code.toggle_mark(MarkKind::Code);
    type_str(&mut in_code, "---");
    assert_eq!(in_code.nodes().len(), 1);
    assert_eq!(text_of(&in_code, 0), "---");
}

#[test]
fn rich_text_structure_doc_heading_input_rules_change_level() {
    // Changing heading level from the very start of the heading, plus undo/redo.
    let mut d = doc("## Title\n");
    let id = d.nodes()[0].id();
    at(&mut d, 0, 0);
    type_str(&mut d, "### ");
    assert_eq!(d.nodes()[0].role(), Some(Role::Heading(3)));
    assert_eq!(text_of(&d, 0), "Title");
    assert_eq!(
        d.selection().map(|s| s.head),
        Some(Pos { node: id, byte: 0 })
    );
    assert_eq!(d.markdown(), "### Title\n");

    // 1x undo restores the typed prefix text and the original heading level.
    assert!(d.undo().is_some());
    assert_eq!(d.nodes()[0].role(), Some(Role::Heading(2)));
    assert_eq!(text_of(&d, 0), "### Title");
    assert_eq!(
        d.selection().map(|s| s.head),
        Some(Pos { node: id, byte: 4 })
    );
    assert_eq!(d.markdown(), "## ### Title\n");

    assert!(d.redo().is_some());
    assert_eq!(d.nodes()[0].role(), Some(Role::Heading(3)));
    assert_eq!(text_of(&d, 0), "Title");
    assert_eq!(
        d.selection().map(|s| s.head),
        Some(Pos { node: id, byte: 0 })
    );

    // Down to H1 and all the way to H6.
    type_str(&mut d, "# ");
    assert_eq!(d.nodes()[0].role(), Some(Role::Heading(1)));
    assert_eq!(text_of(&d, 0), "Title");
    assert_eq!(
        d.selection().map(|s| s.head),
        Some(Pos { node: id, byte: 0 })
    );
    assert_eq!(d.markdown(), "# Title\n");

    type_str(&mut d, "###### ");
    assert_eq!(d.nodes()[0].role(), Some(Role::Heading(6)));
    assert_eq!(text_of(&d, 0), "Title");
    assert_eq!(d.markdown(), "###### Title\n");

    // Same-level `# ` / `## ` still consumes the prefix cleanly (and undo restores it).
    let mut same = doc("## Title\n");
    let same_id = same.nodes()[0].id();
    at(&mut same, 0, 0);
    type_str(&mut same, "## ");
    assert_eq!(same.nodes()[0].role(), Some(Role::Heading(2)));
    assert_eq!(text_of(&same, 0), "Title");
    assert_eq!(
        same.selection().map(|s| s.head),
        Some(Pos {
            node: same_id,
            byte: 0
        })
    );
    assert_eq!(same.markdown(), "## Title\n");
    assert!(same.undo().is_some());
    assert_eq!(same.nodes()[0].role(), Some(Role::Heading(2)));
    assert_eq!(text_of(&same, 0), "## Title");
    assert_eq!(
        same.selection().map(|s| s.head),
        Some(Pos {
            node: same_id,
            byte: 3
        })
    );

    // Fullwidth hashes + ideographic space also trigger at heading start.
    let mut fw = doc("# Title\n");
    let fw_id = fw.nodes()[0].id();
    at(&mut fw, 0, 0);
    type_str(&mut fw, "＃＃　");
    assert_eq!(fw.nodes()[0].role(), Some(Role::Heading(2)));
    assert_eq!(text_of(&fw, 0), "Title");
    assert_eq!(
        fw.selection().map(|s| s.head),
        Some(Pos {
            node: fw_id,
            byte: 0
        })
    );
    assert_eq!(fw.markdown(), "## Title\n");
    assert!(fw.undo().is_some());
    assert_eq!(fw.nodes()[0].role(), Some(Role::Heading(1)));
    assert_eq!(text_of(&fw, 0), "＃＃　Title");

    // Setext headings switch cleanly to ATX on trigger (undo restores setext).
    let mut setext1 = doc_typed("Title\n===\n", 0, 0, "### ");
    assert_eq!(setext1.nodes()[0].role(), Some(Role::Heading(3)));
    assert_eq!(setext1.markdown(), "### Title\n");
    assert!(setext1.undo().is_some());
    assert_eq!(setext1.nodes()[0].role(), Some(Role::Heading(1)));
    assert_eq!(text_of(&setext1, 0), "### Title");
    assert_eq!(setext1.markdown(), "\\### Title\n===\n");

    let setext2 = doc_typed("Title\n---\n", 0, 0, "# ");
    assert_eq!(setext2.nodes()[0].role(), Some(Role::Heading(1)));
    assert_eq!(setext2.markdown(), "# Title\n");

    // Headings inside blockquotes keep their quote container.
    let quoted = doc_typed("> ## Title\n", 0, 0, "### ");
    assert_eq!(quoted.nodes()[0].role(), Some(Role::Heading(3)));
    assert_eq!(quoted.markdown(), "> ### Title\n");

    // Neighboring headings remain untouched / clean (locality).
    let multi = doc_typed("# First\n\n## Second\n\n### Third\n", 1, 0, "#### ");
    assert!(!multi.nodes()[0].dirty);
    assert!(multi.nodes()[1].dirty);
    assert!(!multi.nodes()[2].dirty);
    assert_eq!(multi.markdown(), "# First\n\n#### Second\n\n### Third\n");

    // Non-triggers in headings: middle of text, missing trailing space, inline code,
    // and non-heading block triggers (- , 1. , > , [] , ---).
    let mid = doc_typed("## Title\n", 0, 1, "### ");
    assert_eq!(mid.nodes()[0].role(), Some(Role::Heading(2)));
    assert_eq!(text_of(&mid, 0), "T### itle");

    let no_space = doc_typed("## Title\n", 0, 0, "###");
    assert_eq!(no_space.nodes()[0].role(), Some(Role::Heading(2)));
    assert_eq!(text_of(&no_space, 0), "###Title");

    let (mut coded, _) = doc_at("## Title\n", 0, 0);
    coded.toggle_mark(MarkKind::Code);
    type_str(&mut coded, "### ");
    assert_eq!(coded.nodes()[0].role(), Some(Role::Heading(2)));
    assert_eq!(text_of(&coded, 0), "### Title");

    for other in ["- ", "1. ", "> ", "[] ", "---"] {
        let h = doc_typed("## Title\n", 0, 0, other);
        assert_eq!(
            h.nodes()[0].role(),
            Some(Role::Heading(2)),
            "block rule {other:?} must not trigger inside heading"
        );
        assert!(h.nodes()[0].path.is_empty());
        assert_eq!(text_of(&h, 0), format!("{other}Title"));
    }
}
