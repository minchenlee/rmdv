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
mod rich_blocks;
mod transaction;

#[cfg(test)]
mod block_ops_tests;
#[cfg(test)]
mod fuzz_tests;
#[cfg(test)]
mod gate_tests;
#[cfg(test)]
mod rich_blocks_tests;
#[cfg(test)]
mod spelling_tests;
#[cfg(test)]
mod structure_tests;
#[cfg(test)]
mod tests;

pub use block_ops::{is_pasteable_url, BlockKind, DropTarget, Fragment};
pub use document::{is_math_opener, parse_fence_opener, Dir, Document};
pub use format::{Around, BlockChange, Format, InputRule, ItemPlace, Markdown, Parsed};
pub use history::History;
pub use model::{
    Alignment, CellPos, Container, DiagramKind, DroppedImage, Heads, Ids, ImageTimestamp,
    ItemMarker, Kind, Marker, Node, NodeId, Pos, Prefix, Role, Selection, Spelling, Syntax, Table,
    TableSelection, TableSyntax, TaskBox,
};
pub use rich::{Delim, HardBreak, MarkKind, Marks, Rich, StrikeDelim};
pub use rich_blocks::{dropped_image_asset, is_supported_image_ext, pasted_image_asset};
pub use transaction::{Change, EditKind, Transaction};
