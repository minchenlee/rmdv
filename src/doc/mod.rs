//! The WYSIWYG document model (MDV-051, spec
//! `docs/specs/2026-11-12-wysiwyg-editing-design.md` section 4.1).
//!
//! No Iced types live here. The surface (`edit`) reads nodes and calls the
//! editing commands of [`Document`]; the format adapter turns source into
//! nodes and dirty nodes back into source.

mod block_ops;
mod document;
pub mod format;
pub mod history;
mod identity;
mod input_rules;
mod model;
mod rich;
mod transaction;

#[cfg(test)]
mod block_ops_tests;
#[cfg(test)]
mod gate_tests;
#[cfg(test)]
mod structure_tests;
#[cfg(test)]
mod tests;

pub use block_ops::{BlockKind, DropTarget, Fragment};
pub use document::{Dir, Document};
pub use format::{Around, BlockChange, Format, InputRule, ItemPlace, Markdown, Parsed};
pub use history::History;
pub use model::{
    Container, Ids, ItemMarker, Kind, Marker, Node, NodeId, Pos, Prefix, Role, Selection, Syntax,
    TaskBox,
};
pub use rich::{Delim, HardBreak, MarkKind, Marks, Rich, StrikeDelim};
pub use transaction::{Change, EditKind, Transaction};
