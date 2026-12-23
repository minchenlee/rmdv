//! The WYSIWYG editing surface (MDV-051, spec §4.4–§4.5, §6.1–§6.5).
//!
//! `edit` draws and edits; it does not own the document and must not import
//! `app`. The owner describes the document as rows ([`RowSpec`]), keeps a
//! [`View`], builds the reader widgets for the embedded rows in
//! [`View::band`], and turns [`Request`]s into document transactions.

mod embed;
pub mod input;
pub mod rows;
pub mod surface;
pub mod text_layout;
pub mod view;

pub use rows::{
    BlockKind, InlineStyle, Lead, Level, Marker, RowContent, RowKey, RowSpec, TextRole,
};
pub use surface::Surface;
pub use text_layout::SurfaceStyle;
pub use view::{
    Action, DropSlot, Edit, HeldAt, HeldSpot, Mark, Motion, Request, TableGrip, Target, TextPos,
    View,
};

#[cfg(test)]
mod tests;
