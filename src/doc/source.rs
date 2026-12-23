//! The document beside its source: a caret in one has a place in the
//! other, and a text edited as source comes back as one undo entry.

use std::ops::Range;

use super::document::Document;
use super::format::Traced;
use super::model::{CellPos, Container, Kind, Node, NodeId, Pos};
use super::transaction::{Change, EditKind, Transaction};

/// A place for a caret.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SourcePlace {
    /// In the text of a paragraph, a heading or a code block.
    Text(Pos),
    /// In a table cell.
    Cell {
        node: NodeId,
        cell: CellPos,
        byte: usize,
    },
    /// A block that is edited as a whole (an image, a diagram, a rule).
    Block(NodeId),
}

impl Document {
    /// The byte offset of `place` in `markdown()`.
    pub fn source_offset(&self, place: SourcePlace) -> Option<usize> {
        self.offset_by(place, Traced::written_at)
    }

    /// The offsets of the two ends of a selection, without the marks
    /// around the selected text.
    pub fn source_selection(
        &self,
        anchor: SourcePlace,
        head: SourcePlace,
    ) -> Option<(usize, usize)> {
        let (a, h) = (self.source_offset(anchor)?, self.source_offset(head)?);
        let (start, end) = if a < h { (anchor, h) } else { (head, a) };
        let start = self.offset_by(start, Traced::starts_at)?.min(end);
        Some(if a < h { (start, end) } else { (end, start) })
    }

    fn offset_by(&self, place: SourcePlace, at: fn(&Traced, usize) -> usize) -> Option<usize> {
        let (id, part, byte) = match place {
            SourcePlace::Text(pos) => (pos.node, 0, pos.byte),
            SourcePlace::Cell { node, cell, byte } => {
                let cols = self.node(node)?.table()?.cols();
                (node, cell.row * cols + cell.col, byte)
            }
            SourcePlace::Block(node) => (node, 0, 0),
        };
        let i = self.index_of(id)?;
        let node = &self.nodes()[i];
        let written = self.written(node);
        let traced = self.format().trace(node, &written);
        let within = traced.get(part).map_or(0, |t| at(t, byte));
        let before: usize = self.nodes()[..i]
            .iter()
            .map(|n| self.written(n).len() + n.gap().len())
            .sum();
        Some(self.prefix().len() + before + within.min(written.len()))
    }

    /// The place a caret at byte `offset` of `markdown()` stands at. Between
    /// two blocks it is the end of the one before.
    pub fn place_at(&self, offset: usize) -> Option<SourcePlace> {
        let mut start = self.prefix().len();
        let mut found = None;
        for node in self.nodes() {
            if found.is_some() && start > offset {
                break;
            }
            found = Some((node, start));
            start += self.written(node).len() + node.gap().len();
        }
        let (node, start) = found?;
        let written = self.written(node);
        let at = offset.saturating_sub(start).min(written.len());
        let traced = self.format().trace(node, &written);
        let text = |byte| {
            SourcePlace::Text(Pos {
                node: node.id(),
                byte,
            })
        };
        Some(match node.kind() {
            Kind::Text { .. } | Kind::Code { .. } => {
                text(traced.first().map_or(0, |t| t.text_at(at)))
            }
            Kind::Table(table) if !traced.is_empty() => {
                // The last cell that starts at or before the caret.
                let begins = |t: &Traced| t.chars.first().map_or(t.start, |c| c.1.start);
                let k = traced
                    .partition_point(|t| begins(t) <= at)
                    .saturating_sub(1);
                let cols = table.cols().max(1);
                SourcePlace::Cell {
                    node: node.id(),
                    cell: CellPos {
                        row: k / cols,
                        col: k % cols,
                    },
                    byte: traced[k].text_at(at),
                }
            }
            _ => SourcePlace::Block(node.id()),
        })
    }

    /// Takes `source`, the document's text after it was edited as source,
    /// as one undo entry. Blocks the edit left alone keep their nodes.
    pub fn take_source(&mut self, source: &str) -> Option<Change> {
        let (prefix, mut new) = self.parse_beside(source);
        if new.is_empty() {
            new.push(self.empty_node());
        }
        let old = self.nodes();
        let (old_blocks, new_blocks) = (blocks(old), blocks(&new));
        let same = |a: &Range<usize>, b: &Range<usize>| {
            a.len() == b.len()
                && old[a.clone()]
                    .iter()
                    .zip(&new[b.clone()])
                    .all(|(a, b)| self.reads_same(a, b))
        };
        let head = old_blocks
            .iter()
            .zip(&new_blocks)
            .take_while(|(a, b)| same(a, b))
            .count();
        let most = old_blocks.len().min(new_blocks.len()) - head;
        let tail = old_blocks
            .iter()
            .rev()
            .zip(new_blocks.iter().rev())
            .take(most)
            .take_while(|(a, b)| same(a, b))
            .count();
        let span = |all: &[Range<usize>], nodes: usize| {
            let start = all.get(head).map_or(nodes, |r| r.start);
            let end = all[head..all.len() - tail].last().map_or(start, |r| r.end);
            start..end
        };
        let (gone, came) = (span(&old_blocks, old.len()), span(&new_blocks, new.len()));
        let prefix = (prefix != self.prefix()).then_some(prefix);
        if gone.is_empty() && came.is_empty() && prefix.is_none() {
            return None;
        }
        let nodes = new[came].to_vec();
        Some(self.apply(Transaction {
            range: gone,
            nodes,
            before: self.selection(),
            after: None,
            before_table: self.table_selection(),
            after_table: None,
            kind: EditKind::Other,
            prefix,
        }))
    }

    /// `old` stands for what `new` was read from.
    fn reads_same(&self, old: &Node, new: &Node) -> bool {
        old.gap() == new.gap()
            && old.path().len() == new.path().len()
            && old.kind() == new.kind()
            && *self.written(old) == *new.raw()
    }
}

/// The runs of nodes that share their outermost container.
fn blocks(nodes: &[Node]) -> Vec<Range<usize>> {
    let key = |n: &Node| n.path().first().map(Container::key);
    let mut out: Vec<Range<usize>> = Vec::new();
    for (i, node) in nodes.iter().enumerate() {
        match out.last_mut() {
            Some(r) if key(node).is_some() && key(node) == key(&nodes[i - 1]) => r.end = i + 1,
            _ => out.push(i..i + 1),
        }
    }
    out
}
