//! What the surface shows: one row per document leaf.
//!
//! The surface does not own the document. The owner (WP3: `App` with a
//! `doc::Document`) describes every leaf as a [`RowSpec`] and replaces the
//! specs of the rows a transaction touched with [`super::View::splice`]. The
//! types here are the narrow seam between `edit` and `doc`; they carry no
//! Markdown syntax.

use std::sync::Arc;

/// Stable identity of a row. WP3 fills it with the leaf's `NodeId`, so it
/// survives edits and inserts elsewhere in the document.
pub type RowKey = u64;

/// Inline style of a run of text.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct InlineStyle {
    pub bold: bool,
    pub italic: bool,
    pub strike: bool,
    pub code: bool,
    /// Marked text (`==text==`).
    pub highlight: bool,
    pub link: Option<Arc<str>>,
    /// A formula: the run is one piece, shown as this says.
    pub math: Option<Arc<Formula>>,
    /// Syntax colour of a run in a code block row (`TextRole::Code`).
    pub syntax: Option<crate::ast::HlStyle>,
}

/// A formula in a line of text. The text of its run is its plain reading,
/// which is what is searched and copied.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct Formula {
    /// What the owner edits.
    pub tex: String,
    /// What is drawn, in the math font.
    pub shown: String,
}

/// The role of a text row.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TextRole {
    Paragraph,
    Heading(u8),
    /// A code block: monospace text in the reader's code box. Its `'\n'`
    /// bytes start lines; it has no marks, links or inline code.
    Code,
    /// A table: its cells in reading order (the header row first), each
    /// ended by [`TABLE_SEP`] but the last; `cols` cells a row.
    Table {
        cols: u16,
    },
}

/// The byte between two cells of a table row's text.
pub const TABLE_SEP: u8 = b'\t';

/// Block types offered by the `/` menu, block menu ("Turn into"), and
/// selection toolbar.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BlockKind {
    Paragraph,
    Heading(u8),
    BulletList,
    OrderedList,
    TaskList,
    Quote,
    Code,
    Divider,
    /// A new 2×2 table (`/` menu only).
    Table,
    /// A new `$$` math block (`/` menu only).
    Math,
    /// A new mermaid diagram (`/` menu only).
    Mermaid,
    /// Images picked in the system's file dialog (`/` menu only).
    Image,
    /// Links to files picked in the system's file dialog (`/` menu only).
    File,
}

impl BlockKind {
    /// Order in the `/` menu (MDV-051 decisions, 2026-11-14).
    pub const ALL_SLASH: [BlockKind; 15] = [
        BlockKind::Paragraph,
        BlockKind::Heading(1),
        BlockKind::Heading(2),
        BlockKind::Heading(3),
        BlockKind::BulletList,
        BlockKind::OrderedList,
        BlockKind::TaskList,
        BlockKind::Quote,
        BlockKind::Code,
        BlockKind::Table,
        BlockKind::Divider,
        BlockKind::Math,
        BlockKind::Mermaid,
        BlockKind::Image,
        BlockKind::File,
    ];

    /// Convertible block targets ("Turn into..." submenu & toolbar).
    pub const CONVERTIBLE: [BlockKind; 9] = [
        BlockKind::Paragraph,
        BlockKind::Heading(1),
        BlockKind::Heading(2),
        BlockKind::Heading(3),
        BlockKind::BulletList,
        BlockKind::OrderedList,
        BlockKind::TaskList,
        BlockKind::Quote,
        BlockKind::Code,
    ];

    pub const fn label(self) -> &'static str {
        match self {
            BlockKind::Paragraph => "Text",
            BlockKind::Heading(1) => "Heading 1",
            BlockKind::Heading(2) => "Heading 2",
            BlockKind::Heading(3) => "Heading 3",
            BlockKind::Heading(_) => "Heading",
            BlockKind::BulletList => "Bulleted list",
            BlockKind::OrderedList => "Numbered list",
            BlockKind::TaskList => "To-do list",
            BlockKind::Quote => "Quote",
            BlockKind::Code => "Code",
            BlockKind::Divider => "Divider",
            BlockKind::Table => "Table",
            BlockKind::Math => "Math",
            BlockKind::Mermaid => "Mermaid",
            BlockKind::Image => "Image",
            BlockKind::File => "File",
        }
    }

    /// Compact typographic badge shown on the left of slash and turn-into items.
    pub const fn badge(self) -> &'static str {
        match self {
            BlockKind::Paragraph => "T",
            BlockKind::Heading(1) => "H1",
            BlockKind::Heading(2) => "H2",
            BlockKind::Heading(3) => "H3",
            BlockKind::Heading(_) => "H",
            BlockKind::BulletList => "•",
            BlockKind::OrderedList => "1.",
            BlockKind::TaskList => "☐",
            BlockKind::Quote => "❝",
            BlockKind::Code => "</>",
            BlockKind::Divider => "—",
            BlockKind::Table => "⊞",
            BlockKind::Math => "∑",
            BlockKind::Mermaid => "◇",
            BlockKind::Image => "▣",
            BlockKind::File => "↗",
        }
    }

    /// Subtle Markdown trigger hint shown on the right of slash and turn-into items.
    pub const fn md_hint(self) -> &'static str {
        match self {
            BlockKind::Paragraph => "",
            BlockKind::Heading(1) => "#",
            BlockKind::Heading(2) => "##",
            BlockKind::Heading(3) => "###",
            BlockKind::Heading(_) => "#",
            BlockKind::BulletList => "-",
            BlockKind::OrderedList => "1.",
            BlockKind::TaskList => "[]",
            BlockKind::Quote => ">",
            BlockKind::Code => "```",
            BlockKind::Divider => "---",
            BlockKind::Table => "| |",
            BlockKind::Math => "$$",
            BlockKind::Mermaid => "```mermaid",
            BlockKind::Image => "![]()",
            BlockKind::File => "[]()",
        }
    }

    fn aliases(self) -> &'static [&'static str] {
        match self {
            BlockKind::Paragraph => &["text", "paragraph", "body", "p", "內文", "段落"],
            BlockKind::Heading(1) => &["heading 1", "heading1", "h1", "標題 1", "標題1"],
            BlockKind::Heading(2) => &["heading 2", "heading2", "h2", "標題 2", "標題2"],
            BlockKind::Heading(3) => &["heading 3", "heading3", "h3", "標題 3", "標題3"],
            BlockKind::Heading(_) => &["heading", "標題"],
            BlockKind::BulletList => &[
                "bulleted list",
                "bullet list",
                "unordered list",
                "bullet",
                "ul",
                "list",
                "項目清單",
                "無序清單",
            ],
            BlockKind::OrderedList => &[
                "numbered list",
                "ordered list",
                "number",
                "ol",
                "list",
                "編號清單",
                "有序清單",
            ],
            BlockKind::TaskList => &[
                "to-do list",
                "todo",
                "to-do",
                "task",
                "checkbox",
                "待辦",
                "待辦事項",
            ],
            BlockKind::Quote => &["quote", "blockquote", "引言", "引用"],
            BlockKind::Code => &["code", "code block", "codeblock", "程式碼"],
            BlockKind::Divider => &["divider", "horizontal rule", "rule", "hr", "分隔線"],
            BlockKind::Table => &["table", "grid", "表格"],
            BlockKind::Math => &[
                "math",
                "equation",
                "formula",
                "latex",
                "數學",
                "公式",
                "方程式",
            ],
            BlockKind::Mermaid => &["mermaid", "diagram", "flowchart", "chart", "圖表", "流程圖"],
            BlockKind::Image => &["image", "picture", "photo", "img", "圖片", "照片"],
            BlockKind::File => &["file", "attachment", "檔案", "附件"],
        }
    }

    /// Case-insensitive substring match against English and Chinese names.
    pub fn matches(self, query: &str) -> bool {
        let q = query.trim();
        if q.is_empty() {
            return true;
        }
        let q = q.to_lowercase();
        self.aliases().iter().any(|a| a.to_lowercase().contains(&q))
    }
}

/// The marker the surface draws before the first line of a list item.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Marker {
    Bullet,
    Number(u64),
    Task(bool),
}

/// How a row is nested. Outermost first, like the model's `path`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Level {
    Quote,
    /// A quote drawn as a box with an icon beside its first row.
    Callout {
        /// The icon of its kind, which also tells its colour
        /// (`render::callout_color`).
        icon: char,
    },
    /// A list item. `marker` is `Some` only on the item's first leaf.
    Item {
        marker: Option<Marker>,
        /// Digits of the longest number in the item's list (1 for bullets
        /// and tasks): all its items share one marker column.
        digits: u8,
    },
}

/// What separates a row from the row above it. The reader uses three gaps:
/// between top-level blocks, between list items, and between two blocks of
/// one item (or of one quote).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lead {
    /// First leaf of a top-level block.
    Block,
    /// First leaf of a list item that is not the first item of its block.
    Item,
    /// Block after the first directly inside the same blockquote.
    Quote,
    /// Any other leaf inside a container (e.g. second block of a list item,
    /// including a nested list's first item).
    Inner,
}

#[derive(Clone, Debug, PartialEq)]
pub enum RowContent {
    /// Drawn by the surface from a cosmic-text buffer.
    Text {
        role: TextRole,
        text: String,
        /// Run lengths in bytes; they sum to `text.len()`.
        runs: Vec<(usize, InlineStyle)>,
        /// Byte indexes of spaces drawn as line breaks: the soft breaks of
        /// the source, as the reader draws them (sorted).
        breaks: Vec<usize>,
        /// Alignment of a table row's columns; empty for other roles.
        aligns: Vec<crate::ast::Align>,
    },
    /// Drawn by a child widget the owner builds for the rows in
    /// [`super::View::band`]. `plain` is what a copy of the row writes.
    Embed { plain: String },
}

#[derive(Clone, Debug, PartialEq)]
pub struct RowSpec {
    pub key: RowKey,
    pub levels: Vec<Level>,
    pub lead: Lead,
    /// The row is the title of the callout it is in: what it says while it
    /// is empty.
    pub title: Option<String>,
    pub content: RowContent,
}

impl RowSpec {
    /// A top-level paragraph or heading with one unstyled run.
    pub fn text(key: RowKey, role: TextRole, text: impl Into<String>) -> Self {
        let text = text.into();
        let runs = if text.is_empty() {
            Vec::new()
        } else {
            vec![(text.len(), InlineStyle::default())]
        };
        Self {
            key,
            levels: Vec::new(),
            lead: Lead::Block,
            title: None,
            content: RowContent::Text {
                role,
                text,
                runs,
                breaks: Vec::new(),
                aligns: Vec::new(),
            },
        }
    }

    /// A top-level text row with styled runs.
    pub fn rich(key: RowKey, role: TextRole, runs: Vec<(String, InlineStyle)>) -> Self {
        let mut text = String::new();
        let mut out = Vec::new();
        for (part, style) in runs {
            if part.is_empty() {
                continue;
            }
            text.push_str(&part);
            out.push((part.len(), style));
        }
        Self {
            key,
            levels: Vec::new(),
            lead: Lead::Block,
            title: None,
            content: RowContent::Text {
                role,
                text,
                runs: out,
                breaks: Vec::new(),
                aligns: Vec::new(),
            },
        }
    }

    /// A top-level embedded row.
    pub fn embed(key: RowKey, plain: impl Into<String>) -> Self {
        Self {
            key,
            levels: Vec::new(),
            lead: Lead::Block,
            title: None,
            content: RowContent::Embed {
                plain: plain.into(),
            },
        }
    }

    pub fn with_levels(mut self, levels: Vec<Level>, lead: Lead) -> Self {
        self.levels = levels;
        self.lead = lead;
        self
    }

    /// A code block row.
    pub fn is_code(&self) -> bool {
        self.role() == Some(TextRole::Code)
    }

    /// The column count of a table row.
    pub fn table_cols(&self) -> Option<usize> {
        match self.role() {
            Some(TextRole::Table { cols }) => Some(cols.max(1) as usize),
            _ => None,
        }
    }

    pub fn is_text(&self) -> bool {
        matches!(self.content, RowContent::Text { .. })
    }

    /// The row's text; empty for an embedded row.
    pub fn text_str(&self) -> &str {
        match &self.content {
            RowContent::Text { text, .. } => text,
            RowContent::Embed { .. } => "",
        }
    }

    pub fn role(&self) -> Option<TextRole> {
        match &self.content {
            RowContent::Text { role, .. } => Some(*role),
            RowContent::Embed { .. } => None,
        }
    }

    /// The marker drawn on this row, if it starts a list item.
    pub fn marker(&self) -> Option<Marker> {
        self.marker_at().map(|(_, m)| m)
    }

    /// The marker drawn on this row, and the level it belongs to.
    pub fn marker_at(&self) -> Option<(usize, Marker)> {
        let levels = self.levels.iter().enumerate().rev();
        levels.into_iter().find_map(|(d, l)| match l {
            Level::Item { marker, .. } => marker.map(|m| (d, m)),
            Level::Quote | Level::Callout { .. } => None,
        })
    }

    /// The icon of the callout this row is the title of.
    pub fn title_icon(&self) -> Option<char> {
        match self.levels.last() {
            Some(Level::Callout { icon }) if self.title.is_some() => Some(*icon),
            _ => None,
        }
    }

    /// How many levels this row shares with the row above it, `prev`: the
    /// boxes and rules of those run on through the gap between the two.
    pub fn shared_levels(&self, prev: &RowSpec) -> usize {
        if self.lead == Lead::Block {
            return 0;
        }
        let same = |(a, b): &(&Level, &Level)| match (a, b) {
            // A later block of the item above.
            (
                Level::Item { digits: a, .. },
                Level::Item {
                    marker: None,
                    digits: b,
                },
            ) => a == b,
            (Level::Item { .. }, Level::Item { .. }) => false,
            (a, b) => a == b,
        };
        prev.levels
            .iter()
            .zip(&self.levels)
            .take_while(same)
            .count()
    }

    /// The style of the run that holds byte `at` (the run before it at a
    /// boundary).
    pub fn style_at(&self, at: usize) -> Option<&InlineStyle> {
        let RowContent::Text { runs, .. } = &self.content else {
            return None;
        };
        let mut start = 0;
        for (len, style) in runs {
            if at < start + len || (at == start + len && at > start) {
                return Some(style);
            }
            start += len;
        }
        None
    }
}
