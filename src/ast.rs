use std::ops::Range;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default, serde::Serialize)]
pub struct BlockId(pub u64);

/// How many containers (quotes, lists, callouts, emphasis) the parsers nest.
/// Hashing, layout and drawing recurse into them, so a file of ten thousand
/// `>` would run out of stack and take the app down. Deeper content is kept
/// and joins the deepest container.
pub const MAX_NESTING: usize = 48;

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
    /// A boxed aside: an Obsidian/GitHub callout (`> [!note] Title`), a
    /// Notion `<aside>`, an HTML `<details>` toggle, or a footnote
    /// definition (`kind == "footnote"`, `title` = its label).
    Callout {
        /// Lowercase callout type (`note`, `warning`, …), `aside`,
        /// `details`, or `footnote`.
        kind: String,
        title: Vec<Inline>,
        blocks: Vec<Block>,
        /// `Some(true)` starts folded, `Some(false)` foldable and open,
        /// `None` not foldable.
        fold: Option<bool>,
    },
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
    Link {
        url: String,
        children: Vec<Inline>,
    },
    /// `==marked==` text (Obsidian, Bear, Typora). Last, so the other
    /// variants keep the discriminants block ids are hashed from.
    Highlight(Vec<Inline>),
    /// Inline math (`$…$`): its TeX, its plain Unicode reading for
    /// search and copying, and the reading set in math italic that the
    /// reader shows in the math font ([`crate::tex_unicode`]). After
    /// `Highlight` for the same reason.
    Math {
        tex: String,
        text: String,
        shown: String,
    },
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
