use std::ops::Range;
use std::sync::Arc;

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
        /// The number of the first item of an ordered list, as written
        /// (`3.` → 3); 1 for an unordered list. Not serialized when 1.
        #[serde(skip_serializing_if = "is_one")]
        start: u64,
        items: Vec<ListItem>,
    },
    Table {
        /// How each column is aligned (`:--`, `:-:`, `--:`). Not serialized
        /// when no column says.
        #[serde(skip_serializing_if = "no_align")]
        aligns: Vec<Align>,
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
        /// The width the note gives it (`![[a.png|300]]`,
        /// `<img width="300">`), in logical pixels.
        #[serde(skip_serializing_if = "Option::is_none")]
        width: Option<u32>,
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
    /// `![[Note]]` on a line of its own: the content of that note is drawn
    /// there, in a frame. It is no part of the document around it.
    Embed {
        /// The link to the note.
        title: Vec<Inline>,
        /// `None` until the app has read the note.
        #[serde(skip)]
        note: Option<Arc<EmbeddedNote>>,
    },
}

/// What a [`Block::Embed`] shows of its note.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct EmbeddedNote {
    pub blocks: Vec<Block>,
    /// Said under the blocks: why there are none, or no more.
    pub remark: Option<&'static str>,
}

/// The address a [`Block::Embed`] with this `title` names.
pub fn embed_url(title: &[Inline]) -> Option<&str> {
    match title.first()? {
        Inline::Link { url, .. } => Some(url),
        _ => None,
    }
}

/// Alignment of a table column.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, serde::Serialize)]
pub enum Align {
    #[default]
    None,
    Left,
    Center,
    Right,
}

/// An HTML tag kept as inline style.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, serde::Serialize)]
pub enum InlineTag {
    /// `<u>`, `<ins>`.
    Underline,
    /// `<sub>`, `H~2~O`.
    Sub,
    /// `<sup>`.
    Sup,
    /// `<kbd>`.
    Kbd,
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
    /// Text in an HTML style tag.
    Tag {
        tag: InlineTag,
        children: Vec<Inline>,
    },
    /// An image in a table cell; elsewhere an image is a [`Block::Image`].
    Image {
        url: String,
        alt: String,
        link: Option<String>,
        width: Option<u32>,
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

fn is_one(n: &u64) -> bool {
    *n == 1
}

fn no_align(aligns: &[Align]) -> bool {
    aligns.iter().all(|a| *a == Align::None)
}

/// The urls of the images in a table's cells, in reading order.
pub fn cell_images<'a>(
    headers: &'a [Vec<Inline>],
    rows: &'a [Vec<Vec<Inline>>],
) -> impl Iterator<Item = &'a str> {
    headers
        .iter()
        .chain(rows.iter().flatten())
        .flatten()
        .filter_map(|i| match i {
            Inline::Image { url, .. } => Some(url.as_str()),
            _ => None,
        })
}
