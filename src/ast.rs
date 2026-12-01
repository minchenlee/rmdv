use std::ops::Range;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default, serde::Serialize)]
pub struct BlockId(pub u64);

#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub enum Block {
    Heading {
        level: u8,
        id: String,
        inlines: Vec<Inline>,
    },
    Paragraph(Vec<Inline>),
    CodeBlock {
        lang: Option<String>,
        code: String,
        spans: Vec<HlSpan>,
    },
    Blockquote(Vec<Block>),
    List {
        ordered: bool,
        /// The number of the first item of an ordered list, as written
        /// (`3.` → 3); 1 for an unordered list. Not serialized when 1.
        #[serde(skip_serializing_if = "is_one")]
        start: u64,
        items: Vec<ListItem>,
    },
    Table {
        headers: Vec<Vec<Inline>>,
        rows: Vec<Vec<Vec<Inline>>>,
    },
    Image {
        url: String,
        alt: String,
        /// The link the image is wrapped in (a badge): a click follows it
        /// instead of opening the image viewer.
        #[serde(skip_serializing_if = "Option::is_none")]
        link: Option<String>,
    },
    Diagram {
        kind: DiagramKind,
        source: String,
        hash: u64,
    },
    Rule,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash, serde::Serialize)]
pub enum DiagramKind {
    Mermaid,
    Dot,
    Math,
}

#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub enum Inline {
    Text(String),
    Code(String),
    Emph(Vec<Inline>),
    Strong(Vec<Inline>),
    Strike(Vec<Inline>),
    Link { url: String, children: Vec<Inline> },
}

/// Append the plain text of `inlines` to `out`: formatting is dropped, and a
/// link gives its text, not its URL.
pub(crate) fn push_inlines_text(inlines: &[Inline], out: &mut String) {
    for inline in inlines {
        match inline {
            Inline::Text(t) | Inline::Code(t) => out.push_str(t),
            Inline::Emph(c)
            | Inline::Strong(c)
            | Inline::Strike(c)
            | Inline::Link { children: c, .. } => push_inlines_text(c, out),
        }
    }
}

/// The plain text of `inlines`, as [`push_inlines_text`] gives it.
pub(crate) fn inlines_text(inlines: &[Inline]) -> String {
    let mut out = String::new();
    push_inlines_text(inlines, &mut out);
    out
}

#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct ListItem {
    pub task: Option<bool>,
    pub blocks: Vec<Block>,
}

#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct HlSpan {
    pub range: Range<usize>,
    pub style: HlStyle,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
pub enum HlStyle {
    Plain,
    Keyword,
    Type,
    Function,
    String,
    Number,
    Comment,
    Operator,
    Constant,
    Variable,
    Punctuation,
}

fn is_one(n: &u64) -> bool {
    *n == 1
}
