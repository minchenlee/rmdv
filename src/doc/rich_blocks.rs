//! Rich block editing commands (M4 WP9): code blocks, diagrams/math, tables,
//! standalone images, asset path resolution, and Opaque source re-parsing.

use std::borrow::Cow;
use std::ops::Range;
use std::path::{Component, Path, PathBuf};
use std::sync::Arc;
use std::time::Instant;

use super::block_ops::{normalize_eol, strip_outer_list};
use super::document::{is_void, link_marks, Dir, Document};
use super::input_rules;
use super::model::{
    Alignment, CellPos, DiagramKind, DroppedImage, Ids, ImageTimestamp, Kind, Node, NodeId, Pos,
    Selection, Syntax, TableSelection, TableSyntax,
};
use super::rich::{MarkKind, Rich};
use super::transaction::{Change, EditKind};

/// Returns `true` if `path` has a supported image extension (case-insensitive):
/// `png`, `jpg`, `jpeg`, `gif`, `webp`, `svg`.
pub fn is_supported_image_ext(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|ext| {
            matches!(
                ext.to_ascii_lowercase().as_str(),
                "png" | "jpg" | "jpeg" | "gif" | "webp" | "svg"
            )
        })
}

fn unique_asset_path(
    assets_dir: &Path,
    stem: &str,
    ext: &str,
    mut exists: impl FnMut(&Path) -> bool,
) -> (PathBuf, String) {
    let mut n = 1usize;
    loop {
        let file_name = if n == 1 {
            format!("{stem}.{ext}")
        } else {
            format!("{stem}-{n}.{ext}")
        };
        let candidate = assets_dir.join(&file_name);
        if !exists(&candidate) {
            return (candidate, format!("assets/{file_name}"));
        }
        n += 1;
    }
}

/// Computes the target path and Markdown relative URL (`assets/image-YYYYMMDD-HHMMSS[-N].png`)
/// for a clipboard image pasted into a document saved at `doc_path`.
/// Returns `None` if `doc_path` has no file name or parent directory.
pub fn pasted_image_asset(
    doc_path: &Path,
    now: ImageTimestamp,
    exists: impl FnMut(&Path) -> bool,
) -> Option<(PathBuf, String)> {
    doc_path.file_name()?;
    let doc_dir = doc_path.parent()?;
    let stem = format!(
        "image-{:04}{:02}{:02}-{:02}{:02}{:02}",
        now.year, now.month, now.day, now.hour, now.minute, now.second
    );
    Some(unique_asset_path(
        &doc_dir.join("assets"),
        &stem,
        "png",
        exists,
    ))
}

/// Resolves the Markdown URL and optional `assets/` copy destination for a
/// dropped image file relative to `doc_path`.
/// Returns `None` if the extension is not supported or `doc_path` has no parent.
pub fn dropped_image_asset(
    doc_path: &Path,
    image_path: &Path,
    exists: impl FnMut(&Path) -> bool,
) -> Option<DroppedImage> {
    if !is_supported_image_ext(image_path) {
        return None;
    }
    doc_path.file_name()?;
    let doc_dir = doc_path.parent()?;
    // The reader joins a relative URL to the document folder as written
    // (`app::paths::resolve_image_path`, no percent-decoding), so a name
    // is linked in place only when it is UTF-8 without `#`, `?` or `%`;
    // `write_url` takes care of spaces and parentheses (decision R1-11).
    let portable = |s: &str| !s.contains(['#', '?', '%']);
    if let Ok(rel) = image_path.strip_prefix(doc_dir) {
        let mut parts = Vec::new();
        let mut clean = true;
        for comp in rel.components() {
            match comp {
                Component::Normal(os) if os.to_str().is_some_and(portable) => {
                    parts.push(os.to_str().unwrap_or_default());
                }
                Component::CurDir => {}
                _ => {
                    clean = false;
                    break;
                }
            }
        }
        if clean && !parts.is_empty() {
            return Some(DroppedImage {
                url: parts.join("/"),
                copy_to: None,
            });
        }
    }
    let ext = image_path.extension()?.to_str()?;
    let stem = image_path.file_stem()?;
    let stem: Cow<'_, str> = match stem.to_str() {
        Some(s) if portable(s) => Cow::Borrowed(s),
        _ => Cow::Owned(safe_file_stem(&stem.to_string_lossy())),
    };
    if stem.is_empty() || ext.is_empty() {
        return None;
    }
    let (dest, url) = unique_asset_path(&doc_dir.join("assets"), &stem, ext, exists);
    Some(DroppedImage {
        url,
        copy_to: Some(dest),
    })
}

/// A copied file's stem with only letters, digits, `-`, `_` and `.`:
/// anything else becomes `-`; an empty stem becomes `image`.
fn safe_file_stem(stem: &str) -> String {
    let s: String = stem
        .chars()
        .map(|c| {
            if c.is_alphanumeric() || "-_.".contains(c) {
                c
            } else {
                '-'
            }
        })
        .collect();
    if s.is_empty() {
        "image".to_string()
    } else {
        s
    }
}

fn single_line(s: &str) -> String {
    s.replace("\r\n", " ").replace(['\r', '\n'], " ")
}

fn ensure_table_syntax(syntax: &mut Syntax, rows_len: usize) -> &mut TableSyntax {
    let ts = syntax.table.get_or_insert_with(|| TableSyntax {
        head_dirty: true,
        delim_dirty: true,
        ..TableSyntax::default()
    });
    ts.body_lines.resize(rows_len, (String::new(), true));
    ts
}

fn mark_table_row_dirty(syntax: &mut Syntax, rows_len: usize, row: usize) {
    let ts = ensure_table_syntax(syntax, rows_len);
    if row == 0 {
        ts.head_dirty = true;
    } else if let Some(entry) = ts.body_lines.get_mut(row - 1) {
        entry.1 = true;
    }
}

fn mark_table_all_dirty(syntax: &mut Syntax, rows_len: usize) {
    let ts = ensure_table_syntax(syntax, rows_len);
    ts.head_dirty = true;
    ts.delim_dirty = true;
    for (_, dirty) in &mut ts.body_lines {
        *dirty = true;
    }
}

fn link_span_at(rich: &Rich, at: usize) -> Option<(Range<usize>, Arc<str>)> {
    let text_len = rich.len();
    let probe = at.min(text_len);
    for (r, m) in rich.runs() {
        if let Some(url) = &m.link {
            if (r.start <= probe && probe < r.end) || (probe == r.end && probe > r.start) {
                return Some((r, url.clone()));
            }
        }
    }
    None
}

/// `range` is a range of `s` on char boundaries.
fn valid_range(s: &str, range: &Range<usize>) -> bool {
    range.start <= range.end
        && range.end <= s.len()
        && s.is_char_boundary(range.start)
        && s.is_char_boundary(range.end)
}

fn table_cell_mut(node: &mut Node, pos: CellPos) -> Option<&mut Rich> {
    match &mut node.kind {
        Kind::Table(table) => table.cell_mut(pos),
        _ => None,
    }
}

impl Document {
    /// The index of node `id` and a copy of the node to edit.
    fn editable(&self, id: NodeId) -> Option<(usize, Node)> {
        let i = self.index_of(id)?;
        Some((i, self.nodes[i].clone()))
    }

    /// Math that the format writes and reads back as the same math, alone
    /// (decision R1-4): a blank line, a `$$` inside, or a `$` or `\\`
    /// at an edge would end it or make it text.
    fn math_reads_back(&self, node: &Node) -> bool {
        let mut alone = node.clone();
        alone.path.clear();
        alone.syntax.levels.clear();
        alone.syntax.task = None;
        alone.syntax.no_eol = false;
        alone.dirty = true;
        let written = self.format.write_node(&alone);
        let parsed = self.format.parse_fragment(&written, &mut Ids::default());
        parsed.prefix.is_empty() && matches!(&parsed.nodes[..], [n] if n.kind == alone.kind)
    }

    /// Replaces `range` in a `Kind::Code` (`text`) or `Kind::Diagram` (`source`)
    /// node with `text`, moving the caret to `(id, range.start + text.len())`.
    /// Does not trigger Markdown input rules or escaping.
    pub fn edit_block_text(
        &mut self,
        id: NodeId,
        range: Range<usize>,
        text: &str,
    ) -> Option<Change> {
        let (i, mut node) = self.editable(id)?;
        let norm = normalize_eol(text);
        let body = match &mut node.kind {
            Kind::Code { text: body, .. } | Kind::Diagram { source: body, .. } => body,
            _ => return None,
        };
        if !valid_range(body, &range) || body[range.clone()] == *norm {
            return None;
        }
        body.replace_range(range.clone(), &norm);
        if matches!(&node.kind, Kind::Diagram { kind: DiagramKind::Math, source } if !source.is_empty())
            && !self.math_reads_back(&node)
        {
            return None;
        }
        if let Kind::Code { text: body, .. } = &node.kind {
            node.syntax.code_empty_fence = false;
            if node.syntax.indented && body.lines().all(|l| l.trim().is_empty()) {
                node.syntax.indented = false;
            }
        }
        node.dirty = true;
        let kind = if range.is_empty() && norm.chars().count() == 1 && norm != "\n" {
            EditKind::Typing
        } else if norm.is_empty() && !range.is_empty() {
            EditKind::Delete
        } else {
            EditKind::Structure
        };
        let after = self.caret_at(id, range.start + norm.len());
        self.pending = None;
        self.commit(i..i + 1, vec![node], after, kind)
    }

    /// Updates the fence info string / language of a `Kind::Code` node.
    pub fn set_code_lang(&mut self, id: NodeId, lang: &str) -> Option<Change> {
        let (i, mut node) = self.editable(id)?;
        let clean = lang.replace(['\r', '\n'], "");
        let clean = clean.trim();
        let (cur_lang, text_len) = match &mut node.kind {
            Kind::Code { lang: cur, text } => (cur, text.len()),
            _ => return None,
        };
        if cur_lang == clean {
            return None;
        }
        *cur_lang = clean.to_string();
        if !cur_lang.is_empty() {
            node.syntax.indented = false;
        }
        node.dirty = true;
        let at = |byte: usize| Pos {
            node: id,
            byte: byte.min(text_len),
        };
        let after = match self.selection {
            Some(sel) if sel.head.node == id => Some(Selection {
                anchor: at(sel.anchor.byte),
                head: at(sel.head.byte),
            }),
            _ => self.caret_at(id, 0),
        };
        self.pending = None;
        self.commit(i..i + 1, vec![node], after, EditKind::Structure)
    }

    /// Indents (`Dir::Right`) to the next multiple of 4 spaces or outdents
    /// (`Dir::Left`) leading spaces for the selected byte `range` inside a
    /// `Kind::Code` node, updating the caret within the node.
    pub fn indent_code_lines(
        &mut self,
        id: NodeId,
        range: Range<usize>,
        dir: Dir,
    ) -> Option<Change> {
        let (i, mut node) = self.editable(id)?;
        let Kind::Code { text, .. } = &mut node.kind else {
            return None;
        };
        if !valid_range(text, &range) {
            return None;
        }

        let new_caret = if range.is_empty() && dir == Dir::Right {
            let ls = text[..range.start].rfind('\n').map_or(0, |k| k + 1);
            let col = text[ls..range.start].chars().count();
            let add = 4 - (col % 4);
            text.insert_str(range.start, &" ".repeat(add));
            range.start + add
        } else {
            let mut pos = text[..range.start].rfind('\n').map_or(0, |k| k + 1);
            let mut end_bound = if range.end > range.start && text[..range.end].ends_with('\n') {
                range.end - 1
            } else {
                range.end
            };
            let mut head_byte = range.end;
            let mut changed = false;
            loop {
                let line_end = text[pos..].find('\n').map_or(text.len(), |rel| pos + rel);
                let line = &text[pos..line_end];
                let lead_sp = line.bytes().take_while(|&b| b == b' ').count();
                match dir {
                    Dir::Right => {
                        let add = 4 - (lead_sp % 4);
                        text.insert_str(pos, &" ".repeat(add));
                        end_bound += add;
                        if head_byte >= pos {
                            head_byte += add;
                        }
                        changed = true;
                    }
                    Dir::Left => {
                        let drop = if lead_sp > 0 {
                            ((lead_sp - 1) % 4) + 1
                        } else if line.starts_with('\t') {
                            1
                        } else {
                            0
                        };
                        if drop > 0 {
                            text.drain(pos..pos + drop);
                            end_bound = end_bound.saturating_sub(drop);
                            if head_byte > pos {
                                head_byte = (head_byte - drop).max(pos);
                            }
                            changed = true;
                        }
                    }
                }
                match text[pos..].find('\n').map(|rel| pos + rel) {
                    Some(nl) if nl < end_bound => pos = nl + 1,
                    _ => break,
                }
            }
            if !changed {
                return None;
            }
            head_byte.min(text.len())
        };

        node.syntax.code_empty_fence = false;
        node.dirty = true;
        let after = self.caret_at(id, new_caret);
        self.pending = None;
        self.commit(i..i + 1, vec![node], after, EditKind::Structure)
    }

    /// Exits a `Kind::Code` block downward into a paragraph after it.
    /// When `strip_trailing_empty_line` is true, drops an extra trailing empty
    /// line created by pressing Enter twice on an empty last line.
    pub fn exit_code_block(
        &mut self,
        id: NodeId,
        strip_trailing_empty_line: bool,
    ) -> Option<Change> {
        let (i, mut code_node) = self.editable(id)?;
        let Kind::Code { text, .. } = &mut code_node.kind else {
            return None;
        };
        if strip_trailing_empty_line && text.ends_with('\n') {
            text.pop();
            code_node.syntax.code_empty_fence = false;
            if code_node.syntax.indented && text.lines().all(|l| l.trim().is_empty()) {
                code_node.syntax.indented = false;
            }
            code_node.dirty = true;
        }
        let para_id = self.ids.node();
        let para = Node {
            gap: std::mem::take(&mut code_node.gap),
            syntax: code_node.syntax.line_ends(),
            // Stays in the code block's item: leaving it would split the list.
            ..Node::paragraph(para_id, code_node.path.clone())
        };
        if code_node.syntax.no_eol {
            code_node.syntax.no_eol = false;
            code_node.dirty = true;
        }
        let after = self.caret_at(para_id, 0);
        self.pending = None;
        self.commit(i..i + 1, vec![code_node, para], after, EditKind::Structure)
    }

    /// Converts an empty `Kind::Code` node into an empty paragraph preserving
    /// its `NodeId` and container `path` (one undo step).
    pub fn unwrap_code_to_paragraph(&mut self, id: NodeId) -> Option<Change> {
        let i = self.index_of(id)?;
        let orig = &self.nodes[i];
        if !matches!(&orig.kind, Kind::Code { text, .. } if text.is_empty()) {
            return None;
        }
        let para = Node {
            gap: orig.gap.clone(),
            syntax: orig.syntax.line_ends(),
            ..Node::paragraph(orig.id, orig.path.clone())
        };
        let after = self.caret_at(id, 0);
        self.pending = None;
        self.commit(i..i + 1, vec![para], after, EditKind::Structure)
    }

    /// Applies the edited table `node` in place of node `i`, the table
    /// caret at `after`.
    fn commit_table(
        &mut self,
        i: usize,
        mut node: Node,
        after: TableSelection,
        kind: EditKind,
        now: Instant,
    ) -> Change {
        node.dirty = true;
        let mut tx = self.build(i..i + 1, vec![node], None, kind);
        tx.after_table = Some(after);
        self.apply_at(tx, now)
    }

    /// `commit_table` after an edit in the cell of the table caret `after`:
    /// only the row of that cell is written again.
    fn commit_cell(
        &mut self,
        i: usize,
        mut node: Node,
        after: TableSelection,
        kind: EditKind,
        now: Instant,
    ) -> Change {
        let rows_len = node.table().map_or(0, |t| t.rows.len());
        mark_table_row_dirty(&mut node.syntax, rows_len, after.cell.row);
        self.commit_table(i, node, after, kind, now)
    }

    /// `commit_table` after the rows or columns changed, the table caret at
    /// the start of the cell at `row` and `col`.
    fn commit_table_shape(
        &mut self,
        i: usize,
        node: Node,
        row: usize,
        col: usize,
    ) -> Option<Change> {
        let after = TableSelection::caret(node.id, CellPos { row, col }, 0);
        self.pending = None;
        Some(self.commit_table(i, node, after, EditKind::Structure, Instant::now()))
    }

    /// The cell the table caret is in; the first cell when the caret is not
    /// in table `id`.
    fn table_caret_cell(&self, id: NodeId) -> CellPos {
        self.table_selection
            .filter(|t| t.node == id)
            .map_or(CellPos { row: 0, col: 0 }, |t| t.cell)
    }

    /// Replaces `range` inside table cell `pos` (`row == 0` header, `row >= 1` body)
    /// with plain text `text`, preserving cell marks and updating `table_selection()`.
    /// Only the touched table row is marked dirty for serialization.
    pub fn edit_cell(
        &mut self,
        id: NodeId,
        pos: CellPos,
        range: Range<usize>,
        text: &str,
    ) -> Option<Change> {
        let now = Instant::now();
        let (i, mut node) = self.editable(id)?;
        let clean = single_line(text);
        let cell = table_cell_mut(&mut node, pos)?;
        if !valid_range(cell.text(), &range) || (range.is_empty() && clean.is_empty()) {
            return None;
        }
        let marks = self
            .pending
            .take()
            .unwrap_or_else(|| cell.marks_at(range.start));
        cell.remove(range.clone());
        cell.insert(range.start, &clean, marks);
        let caret_byte = range.start + clean.len();
        let single_char = range.is_empty() && clean.chars().count() == 1;
        let kind = if single_char {
            EditKind::Typing
        } else if clean.is_empty() {
            EditKind::Delete
        } else {
            EditKind::Structure
        };
        let after = TableSelection::caret(id, pos, caret_byte);
        let mut change = self.commit_cell(i, node, after, kind, now);

        if single_char {
            let cur_cell = self.nodes[i].table()?.cell(pos)?;
            if let Some(fired) =
                input_rules::run_inline(self.format.input_rules(), cur_cell, caret_byte)
            {
                let mut rule_node = self.nodes[i].clone();
                if let Some(cell) = table_cell_mut(&mut rule_node, pos) {
                    *cell = fired.rich;
                }
                let after = TableSelection::caret(id, pos, fired.caret);
                let rc = self.commit_cell(i, rule_node, after, EditKind::InputRule, now);
                change.range =
                    change.range.start.min(rc.range.start)..change.range.end.max(rc.range.end);
            }
        }
        Some(change)
    }

    /// Inserts an empty row at visual row index `at` (`0` replaces header and
    /// demotes old header to body row `0`; `1..=rows.len()+1` inserts into body).
    pub fn insert_row(&mut self, id: NodeId, at: usize) -> Option<Change> {
        let (i, mut node) = self.editable(id)?;
        let cols = node.table()?.cols();
        if cols == 0 {
            return None;
        }
        let old_rows_len = node.table()?.rows.len();
        let ts = ensure_table_syntax(&mut node.syntax, old_rows_len);
        let Kind::Table(table) = &mut node.kind else {
            return None;
        };
        let blank_row = vec![Rich::default(); cols];
        let target_row = if at == 0 {
            let old_head = std::mem::replace(&mut table.head, blank_row);
            table.rows.insert(0, old_head);
            // The old header moves to the body: its first-line prefix
            // does not fit there.
            let prev_head = (std::mem::take(&mut ts.head_line), true);
            ts.head_dirty = true;
            ts.body_lines.insert(0, prev_head);
            0
        } else {
            let bidx = (at - 1).min(table.rows.len());
            table.rows.insert(bidx, blank_row);
            ts.body_lines.insert(bidx, (String::new(), true));
            1 + bidx
        };
        let col = self.table_caret_cell(id).col.min(cols - 1);
        self.commit_table_shape(i, node, target_row, col)
    }

    /// Inserts an empty column at column index `at`, updating header, delimiter,
    /// and all body rows.
    pub fn insert_col(&mut self, id: NodeId, at: usize) -> Option<Change> {
        let (i, mut node) = self.editable(id)?;
        let Kind::Table(table) = &mut node.kind else {
            return None;
        };
        let col = at.min(table.cols());
        table.align.insert(col, Alignment::None);
        table.head.insert(col, Rich::default());
        for row in &mut table.rows {
            row.insert(col.min(row.len()), Rich::default());
        }
        let (rows_len, row_count) = (table.rows.len(), table.row_count());
        mark_table_all_dirty(&mut node.syntax, rows_len);
        let row = self.table_caret_cell(id).row.min(row_count - 1);
        self.commit_table_shape(i, node, row, col)
    }

    /// Deletes table row `row` (`0` = header, `1..` = body rows). Deleting the
    /// last remaining row deletes the table.
    pub fn delete_row(&mut self, id: NodeId, row: usize) -> Option<Change> {
        let (i, mut node) = self.editable(id)?;
        let (cols, old_rows_len) = {
            let t = node.table()?;
            (t.cols(), t.rows.len())
        };
        if row > old_rows_len {
            return None;
        }
        if row == 0 && old_rows_len == 0 {
            return self.delete_table(id);
        }
        let ts = ensure_table_syntax(&mut node.syntax, old_rows_len);
        let Kind::Table(table) = &mut node.kind else {
            return None;
        };
        if row == 0 {
            table.head = table.rows.remove(0);
            // The row moves to the header: it is written again, since
            // its cell count and first-line prefix may not fit there.
            ts.head_line = ts.body_lines.remove(0).0;
            ts.head_dirty = true;
        } else {
            table.rows.remove(row - 1);
            if row - 1 < ts.body_lines.len() {
                ts.body_lines.remove(row - 1);
            }
        }
        let next_row = row.min(table.row_count() - 1);
        let col = self.table_caret_cell(id).col.min(cols.saturating_sub(1));
        self.commit_table_shape(i, node, next_row, col)
    }

    /// Deletes table column `col`. Deleting the last remaining column deletes
    /// the table.
    pub fn delete_col(&mut self, id: NodeId, col: usize) -> Option<Change> {
        let (i, mut node) = self.editable(id)?;
        let cols = node.table()?.cols();
        if col >= cols {
            return None;
        }
        if cols <= 1 {
            return self.delete_table(id);
        }
        let Kind::Table(table) = &mut node.kind else {
            return None;
        };
        table.align.remove(col);
        table.head.remove(col);
        for row in &mut table.rows {
            if col < row.len() {
                row.remove(col);
            }
        }
        let (rows_len, row_count, new_cols) = (table.rows.len(), table.row_count(), table.cols());
        mark_table_all_dirty(&mut node.syntax, rows_len);
        let row = self.table_caret_cell(id).row.min(row_count - 1);
        self.commit_table_shape(i, node, row, col.min(new_cols - 1))
    }

    /// Deletes the entire `Kind::Table` node (leaving an empty paragraph if the
    /// document or container would become empty).
    pub fn delete_table(&mut self, id: NodeId) -> Option<Change> {
        let i = self.index_of(id)?;
        if !matches!(self.nodes[i].kind, Kind::Table(_)) {
            return None;
        }
        self.remove_single_block_node(i)
    }

    fn remove_single_block_node(&mut self, i: usize) -> Option<Change> {
        let orig = &self.nodes[i];
        let before = self.nodes[..i]
            .iter()
            .rev()
            .find(|n| n.is_text())
            .and_then(|n| self.caret_at(n.id, n.rich().map_or(0, Rich::len)));
        let after = self.nodes[i + 1..]
            .iter()
            .find(|n| n.is_text())
            .and_then(|n| self.caret_at(n.id, 0));
        let same_container_neighbor = !orig.path.is_empty()
            && ((i > 0 && self.nodes[i - 1].path == orig.path)
                || (i + 1 < self.nodes.len() && self.nodes[i + 1].path == orig.path));
        self.pending = None;
        if self.nodes.len() == 1 || (!orig.path.is_empty() && !same_container_neighbor) {
            let new_id = self.ids.node();
            let para = Node {
                gap: orig.gap.clone(),
                syntax: orig.syntax.line_ends(),
                ..Node::paragraph(new_id, orig.path.clone())
            };
            let after = self.caret_at(new_id, 0);
            return self.commit(i..i + 1, vec![para], after, EditKind::Delete);
        }

        let mut start = i;
        let mut replacement = Vec::new();
        if i + 1 == self.nodes.len() && orig.syntax.no_eol && i > 0 {
            start = i - 1;
            let mut prev = self.nodes[i - 1].clone();
            prev.syntax.no_eol = true;
            prev.gap.clear();
            prev.dirty = true;
            replacement.push(prev);
        } else if !self.format.blank_gap(&orig.gap) && i > 0 {
            start = i - 1;
            let mut prev = self.nodes[i - 1].clone();
            prev.gap.push_str(&orig.gap);
            replacement.push(prev);
        }
        let after = before.or(after);
        self.commit(start..i + 1, replacement, after, EditKind::Delete)
    }

    /// Inserts a standalone `Kind::Image` paragraph after `after` (or the current
    /// caret when `None`), replacing an empty paragraph if positioned on one.
    pub fn insert_image(&mut self, after: Option<Pos>, url: &str, alt: &str) -> Option<Change> {
        if url.is_empty() {
            return None;
        }
        let target_node = after
            .map(|p| p.node)
            .or_else(|| self.selection.map(|s| s.head.node))
            .or_else(|| self.table_selection.map(|t| t.node))?;
        let i = self.index_of(target_node)?;
        let orig = &self.nodes[i];
        let is_empty_para = is_void(orig);
        let img_id = if is_empty_para {
            orig.id
        } else {
            self.ids.node()
        };
        let kind = Kind::Image {
            url: url.to_string(),
            alt: alt.to_string(),
            title: String::new(),
            link: None,
        };
        let mut img_node = Node {
            gap: orig.gap.clone(),
            syntax: orig.syntax.line_ends(),
            ..Node::new(img_id, strip_outer_list(&orig.path), kind)
        };
        let nodes = if is_empty_para {
            vec![img_node]
        } else {
            let mut prev = orig.clone();
            if prev.syntax.no_eol {
                prev.syntax.no_eol = false;
                prev.dirty = true;
            }
            img_node.gap = std::mem::take(&mut prev.gap);
            vec![prev, img_node]
        };
        let after = self.caret_at(img_id, 0);
        self.pending = None;
        self.commit(i..i + 1, nodes, after, EditKind::Structure)
    }

    /// Updates metadata (`url`, `alt`, `title`, optional `link`) of a `Kind::Image` node.
    pub fn set_image(
        &mut self,
        id: NodeId,
        url: &str,
        alt: &str,
        title: &str,
        link: Option<&str>,
    ) -> Option<Change> {
        if url.is_empty() {
            return None;
        }
        let (i, mut node) = self.editable(id)?;
        let image = Kind::Image {
            url: url.to_string(),
            alt: alt.to_string(),
            title: title.to_string(),
            link: link.filter(|s| !s.is_empty()).map(ToString::to_string),
        };
        if !matches!(node.kind, Kind::Image { .. }) || node.kind == image {
            return None;
        }
        node.kind = image;
        node.dirty = true;
        let after = self.caret_at(id, 0);
        self.pending = None;
        self.commit(i..i + 1, vec![node], after, EditKind::Structure)
    }

    /// The Markdown of node `id` without its container prefixes (quote
    /// markers, item markers and indentation): the source a block editor
    /// shows, and what [`Self::replace_with_source`] takes back.
    pub fn block_source(&self, id: NodeId) -> Option<String> {
        let node = self.node(id)?;
        Some(self.format.block_source(node, &self.written(node)))
    }

    /// Re-parses raw Markdown `source` to replace node `id` (D10 `Opaque` editing),
    /// returning nodes to the model in a single undoable transaction.
    pub fn replace_with_source(&mut self, id: NodeId, source: &str) -> Option<Change> {
        let i = self.index_of(id)?;
        if source.trim().is_empty() {
            return self.remove_single_block_node(i);
        }
        // The node's own source (see `block_source`) is no edit.
        let eol = ['\r', '\n'];
        if self
            .block_source(id)
            .is_some_and(|s| s.trim_end_matches(eol) == source.trim_end_matches(eol))
        {
            return None;
        }
        let orig = &self.nodes[i];
        let (orig_id, orig_gap, orig_path) = (orig.id, orig.gap.clone(), orig.path.clone());
        let (orig_crlf, orig_no_eol) = (orig.syntax.crlf, orig.syntax.no_eol);
        // The source ends as the node did, with its line end or without:
        // the blank lines that separate it from the next node stay in the
        // gap, and an HTML block cannot swallow the next line.
        let mut source = source.trim_end_matches(eol).to_string();
        if !orig_no_eol {
            source.push_str(if orig_crlf { "\r\n" } else { "\n" });
        }

        // A fragment: `---` at its start is a rule, not frontmatter.
        let mut parsed = self.format.parse_fragment(&source, &mut self.ids);
        // Text before the first block that is not blank (a link
        // definition makes no node) must not be lost: the source, from
        // its first non-blank line, becomes one opaque node (decision
        // R2-1). Blank lines before it follow the R1-3 rule below.
        let keeps_text = !parsed.prefix.is_empty() && !self.format.blank_gap(&parsed.prefix);
        let lead_len = if keeps_text {
            source
                .split_inclusive('\n')
                .take_while(|l| l.trim().is_empty())
                .map(str::len)
                .sum()
        } else {
            parsed.prefix.len()
        };
        let lead = &source[..lead_len];
        let mut nodes = if parsed.nodes.is_empty() || keeps_text {
            vec![Node {
                raw: source[lead_len..].to_string(),
                gap: orig_gap,
                syntax: orig.syntax.line_ends(),
                ..Node::new(orig_id, orig_path, Kind::Opaque)
            }]
        } else {
            parsed.nodes[0].id = orig_id;
            if !orig_path.is_empty() {
                for n in &mut parsed.nodes {
                    n.path.splice(0..0, orig_path.iter().cloned());
                    n.dirty = true;
                }
            }
            if let Some(last) = parsed.nodes.last_mut() {
                last.gap.push_str(&orig_gap);
                if orig_no_eol != last.syntax.no_eol {
                    last.syntax.no_eol = orig_no_eol;
                    last.dirty = true;
                }
            }
            parsed.nodes
        };
        let first_id = nodes[0].id;
        let is_table = matches!(nodes[0].kind, Kind::Table(_));
        // Blank lines before the source go to the gap of the node before,
        // outside containers only (decision R1-3).
        let mut start = i;
        if i > 0 && orig.path.is_empty() && !lead.is_empty() && self.format.blank_gap(lead) {
            let mut prev = self.nodes[i - 1].clone();
            prev.gap.push_str(lead);
            nodes.insert(0, prev);
            start = i - 1;
        }
        let after = self.caret_at(first_id, 0).filter(|_| !is_table);
        let mut tx = self.build(start..i + 1, nodes, after, EditKind::Structure);
        if is_table {
            let first_cell = CellPos { row: 0, col: 0 };
            tx.after_table = Some(TableSelection::caret(first_id, first_cell, 0));
        }
        self.pending = None;
        Some(self.apply_at(tx, Instant::now()))
    }

    pub(super) fn table_selected_text(&self) -> Option<String> {
        let tsel = self.table_selection?;
        if tsel.is_collapsed() {
            return None;
        }
        let cell = self.node(tsel.node)?.table()?.cell(tsel.cell)?;
        let (lo, hi) = tsel.ordered();
        Some(cell.text().get(lo..hi)?.to_string())
    }

    pub(super) fn table_delete(&mut self) -> Option<Change> {
        let tsel = self.table_selection?;
        if tsel.is_collapsed() {
            return None;
        }
        let (lo, hi) = tsel.ordered();
        self.edit_cell(tsel.node, tsel.cell, lo..hi, "")
    }

    pub(super) fn table_toggle_mark(&mut self, mark: MarkKind) -> Option<Change> {
        let tsel = self.table_selection?;
        let (i, mut node) = self.editable(tsel.node)?;
        let cell = table_cell_mut(&mut node, tsel.cell)?;
        if tsel.is_collapsed() {
            let at = tsel.head.min(cell.len());
            let mut marks = self.pending.take().unwrap_or_else(|| cell.marks_at(at));
            marks.set(mark, !marks.get(mark));
            self.pending = Some(marks);
            return None;
        }
        let (lo, hi) = tsel.ordered();
        let (lo, hi) = (lo.min(cell.len()), hi.min(cell.len()));
        if lo >= hi || !cell.text().is_char_boundary(lo) || !cell.text().is_char_boundary(hi) {
            return None;
        }
        let on = cell.all(lo..hi, |m| m.get(mark));
        let before_cell = cell.clone();
        cell.apply(lo..hi, |m| m.set(mark, !on));
        if *cell == before_cell {
            return None;
        }
        Some(self.commit_cell(i, node, tsel, EditKind::Format, Instant::now()))
    }

    pub(super) fn table_set_link(&mut self, url: &str) -> Option<Change> {
        let tsel = self.table_selection?;
        let (i, mut node) = self.editable(tsel.node)?;
        let cell = table_cell_mut(&mut node, tsel.cell)?;
        let range = if tsel.is_collapsed() {
            link_span_at(cell, tsel.head)?.0
        } else {
            let (lo, hi) = tsel.ordered();
            lo.min(cell.len())..hi.min(cell.len())
        };
        if range.is_empty() {
            return None;
        }
        let next_url = (!url.is_empty()).then(|| Arc::<str>::from(url));
        let before_cell = cell.clone();
        cell.apply(range, |m| m.link = next_url.clone());
        if *cell == before_cell {
            return None;
        }
        Some(self.commit_cell(i, node, tsel, EditKind::Format, Instant::now()))
    }

    pub(super) fn table_insert_link(&mut self, text: &str, url: &str) -> Option<Change> {
        let tsel = self.table_selection?;
        if !tsel.is_collapsed() {
            return self.table_set_link(url);
        }
        if text.is_empty() || url.is_empty() {
            return None;
        }
        let (i, mut node) = self.editable(tsel.node)?;
        let cell = table_cell_mut(&mut node, tsel.cell)?;
        let at = tsel.head.min(cell.len());
        if !cell.text().is_char_boundary(at) {
            return None;
        }
        let clean = single_line(text);
        let (marks, after_marks) = link_marks(cell, at, url);
        cell.insert(at, &clean, marks);
        let after = TableSelection::caret(tsel.node, tsel.cell, at + clean.len());
        let c = self.commit_cell(i, node, after, EditKind::Format, Instant::now());
        self.pending = Some(after_marks);
        Some(c)
    }
}
