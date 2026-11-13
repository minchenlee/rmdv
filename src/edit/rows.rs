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
    pub link: Option<Arc<str>>,
}

/// The role of a text row.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TextRole {
    Paragraph,
    Heading(u8),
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
    /// A list item. `marker` is `Some` only on the item's first leaf.
    Item {
        marker: Option<Marker>,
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
            content: RowContent::Text {
                role,
                text,
                runs,
                breaks: Vec::new(),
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
            content: RowContent::Text {
                role,
                text,
                runs: out,
                breaks: Vec::new(),
            },
        }
    }

    /// A top-level embedded row.
    pub fn embed(key: RowKey, plain: impl Into<String>) -> Self {
        Self {
            key,
            levels: Vec::new(),
            lead: Lead::Block,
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
        self.levels.iter().rev().find_map(|l| match l {
            Level::Item { marker } => *marker,
            Level::Quote => None,
        })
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
