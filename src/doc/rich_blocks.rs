//! Rich block editing commands (M4 WP9): code blocks, diagrams/math, tables,
//! standalone images, asset path resolution, and Opaque source re-parsing.

use std::borrow::Cow;
use std::ops::Range;
use std::path::{Component, Path, PathBuf};
use std::sync::Arc;
use std::time::Instant;

use super::document::{text_node, Dir, Document};
use super::input_rules;
use super::model::{
    Alignment, CellPos, Container, DiagramKind, Ids, ImageTimestamp, Kind, LinkedFile, Node,
    NodeId, Pos, Role, Selection, Syntax, Table, TableSelection, TableSyntax,
};
use super::rich::{MarkKind, Marks, Rich};
use super::transaction::{Change, EditKind};

/// The extensions of the images a document can show.
pub const IMAGE_EXTS: [&str; 6] = ["png", "jpg", "jpeg", "gif", "webp", "svg"];

/// Returns `true` if `path` has an extension of [`IMAGE_EXTS`]
/// (case-insensitive).
pub fn is_supported_image_ext(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|ext| IMAGE_EXTS.iter().any(|e| ext.eq_ignore_ascii_case(e)))
}

fn unique_asset_path(
    assets_dir: &Path,
    stem: &str,
    ext: &str,
    mut exists: impl FnMut(&Path) -> bool,
) -> (PathBuf, String) {
    let mut n = 1usize;
    loop {
        let mut file_name = if n == 1 {
            stem.to_string()
        } else {
            format!("{stem}-{n}")
        };
        if !ext.is_empty() {
            file_name = format!("{file_name}.{ext}");
        }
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
/// file added to the document at `doc_path`: linked in place when it sits in
/// the document's folder, else copied into `assets/`.
/// Returns `None` if `doc_path` has no file name or `file_path` has none.
pub fn linked_file_asset(
    doc_path: &Path,
    file_path: &Path,
    exists: impl FnMut(&Path) -> bool,
) -> Option<LinkedFile> {
    doc_path.file_name()?;
    let doc_dir = doc_path.parent()?;
    if let Ok(rel) = file_path.strip_prefix(doc_dir) {
        let parts: Option<Vec<String>> = rel
            .components()
            .filter(|c| !matches!(c, Component::CurDir))
            .map(|c| match c {
                Component::Normal(os) => os.to_str().map(encode_url_segment),
                _ => None,
            })
            .collect();
        if let Some(parts) = parts.filter(|p| !p.is_empty()) {
            return Some(LinkedFile {
                url: parts.join("/"),
                copy_to: None,
            });
        }
    }
    let part = |os: &std::ffi::OsStr| match os.to_str() {
        Some(s) => s.to_string(),
        None => safe_file_stem(&os.to_string_lossy()),
    };
    let stem = part(file_path.file_stem()?);
    let ext = file_path.extension().map(part).unwrap_or_default();
    let (dest, _) = unique_asset_path(&doc_dir.join("assets"), &stem, &ext, exists);
    let name = dest.file_name()?.to_str()?;
    Some(LinkedFile {
        url: format!("assets/{}", encode_url_segment(name)),
        copy_to: Some(dest),
    })
}

/// A file or folder name as a segment of a link URL. The reader
/// percent-decodes destinations (`app::paths::resolve_image_path`), so only
/// the characters with a meaning of their own there are encoded: `%`, the
/// `#` and `?` that end a path, the `:` of a scheme, `\\` and control
/// characters. `write_url` takes care of spaces and parentheses.
fn encode_url_segment(name: &str) -> String {
    let mut out = String::with_capacity(name.len());
    for c in name.chars() {
        if matches!(c, '%' | '#' | '?' | ':' | '\\') || c.is_ascii_control() {
            out.push_str(&format!("%{:02X}", c as u32));
        } else {
            out.push(c);
        }
    }
    out
}

/// A copied file's stem with only letters, digits, `-`, `_` and `.`:
/// anything else becomes `-`; an empty stem becomes `file`.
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
        "file".to_string()
    } else {
        s
    }
}

fn strip_outer_list(path: &[Container]) -> Vec<Container> {
    let first_list = path
        .iter()
        .position(|c| matches!(c, Container::List { .. }))
        .unwrap_or(path.len());
    path[..first_list].to_vec()
}

fn normalize_lf(s: &str) -> Cow<'_, str> {
    if !s.contains('\r') {
        Cow::Borrowed(s)
    } else {
        Cow::Owned(s.replace("\r\n", "\n").replace('\r', "\n"))
    }
}

fn single_line(s: &str) -> String {
    s.replace("\r\n", " ").replace(['\r', '\n'], " ")
}

fn ensure_table_syntax(syntax: &mut Syntax, rows_len: usize) -> &mut TableSyntax {
    let ts = syntax.table.get_or_insert_with(|| TableSyntax {
        head_line: String::new(),
        head_dirty: true,
        delim_line: String::new(),
        delim_dirty: true,
        body_lines: vec![(String::new(), true); rows_len],
        levels: Vec::new(),
    });
    if ts.body_lines.len() < rows_len {
        ts.body_lines.resize(rows_len, (String::new(), true));
    } else if ts.body_lines.len() > rows_len {
        ts.body_lines.truncate(rows_len);
    }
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

impl Document {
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

    fn caret_in_any(&self, id: NodeId, byte: usize) -> Option<Selection> {
        let node = self.node(id)?;
        let len = match &node.kind {
            Kind::Text { rich, .. } => rich.len(),
            Kind::Code { text, .. } => text.len(),
            Kind::Diagram { source, .. } => source.len(),
            Kind::Table(_) | Kind::Image { .. } | Kind::Rule | Kind::Opaque => 0,
        };
        Some(Selection::caret(Pos {
            node: id,
            byte: byte.min(len),
        }))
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
        let i = self.index_of(id)?;
        let mut node = self.nodes[i].clone();
        let norm = normalize_lf(text);
        let is_code = matches!(node.kind, Kind::Code { .. });
        let body = match &mut node.kind {
            Kind::Code { text: body, .. } | Kind::Diagram { source: body, .. } => body,
            _ => return None,
        };
        if range.start > range.end
            || range.end > body.len()
            || !body.is_char_boundary(range.start)
            || !body.is_char_boundary(range.end)
        {
            return None;
        }
        if body[range.clone()] == *norm {
            return None;
        }
        body.replace_range(range.clone(), &norm);
        if matches!(&node.kind, Kind::Diagram { kind: DiagramKind::Math, source } if !source.is_empty())
            && !self.math_reads_back(&node)
        {
            return None;
        }
        let (Kind::Code { text: body, .. } | Kind::Diagram { source: body, .. }) = &node.kind
        else {
            return None;
        };
        let empty_or_ws = body.lines().all(|l| l.trim().is_empty());
        if is_code {
            node.syntax.code_empty_fence = false;
            if node.syntax.indented && empty_or_ws {
                node.syntax.indented = false;
            }
        }
        node.dirty = true;
        let new_byte = range.start + norm.len();
        let kind = if range.is_empty() && norm.chars().count() == 1 && norm != "\n" {
            EditKind::Typing
        } else if norm.is_empty() && !range.is_empty() {
            EditKind::Delete
        } else {
            EditKind::Structure
        };
        let after = Some(Selection::caret(Pos {
            node: id,
            byte: new_byte,
        }));
        let tx = self.build(i..i + 1, vec![node], after, kind);
        self.pending = None;
        Some(self.apply_at(tx, Instant::now()))
    }

    /// Updates the fence info string / language of a `Kind::Code` node.
    pub fn set_code_lang(&mut self, id: NodeId, lang: &str) -> Option<Change> {
        let i = self.index_of(id)?;
        let mut node = self.nodes[i].clone();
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
        let after = match self.selection {
            Some(sel) if sel.head.node == id => Some(Selection {
                anchor: Pos {
                    node: id,
                    byte: sel.anchor.byte.min(text_len),
                },
                head: Pos {
                    node: id,
                    byte: sel.head.byte.min(text_len),
                },
            }),
            _ => Some(Selection::caret(Pos { node: id, byte: 0 })),
        };
        let tx = self.build(i..i + 1, vec![node], after, EditKind::Structure);
        self.pending = None;
        Some(self.apply_at(tx, Instant::now()))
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
        let i = self.index_of(id)?;
        let mut node = self.nodes[i].clone();
        let Kind::Code { text, .. } = &mut node.kind else {
            return None;
        };
        if range.start > range.end
            || range.end > text.len()
            || !text.is_char_boundary(range.start)
            || !text.is_char_boundary(range.end)
        {
            return None;
        }

        let new_caret = if range.is_empty() && dir == Dir::Right {
            let ls = text[..range.start].rfind('\n').map_or(0, |k| k + 1);
            let col = text[ls..range.start].chars().count();
            let add = 4 - (col % 4);
            text.insert_str(range.start, &" ".repeat(add));
            range.start + add
        } else {
            let block_start = text[..range.start].rfind('\n').map_or(0, |k| k + 1);
            let probe_end = if range.end > range.start && text[..range.end].ends_with('\n') {
                range.end - 1
            } else {
                range.end
            };
            let mut pos = block_start;
            let mut end_bound = probe_end;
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
                        let next_nl = text[pos..].find('\n').map(|rel| pos + rel);
                        match next_nl {
                            Some(nl) if nl < end_bound => pos = nl + 1,
                            _ => break,
                        }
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
                        let next_nl = text[pos..].find('\n').map(|rel| pos + rel);
                        match next_nl {
                            Some(nl) if nl < end_bound => pos = nl + 1,
                            _ => break,
                        }
                    }
                }
            }
            if !changed {
                return None;
            }
            head_byte.min(text.len())
        };

        node.syntax.code_empty_fence = false;
        node.dirty = true;
        let after = Some(Selection::caret(Pos {
            node: id,
            byte: new_caret,
        }));
        let tx = self.build(i..i + 1, vec![node], after, EditKind::Structure);
        self.pending = None;
        Some(self.apply_at(tx, Instant::now()))
    }

    /// Exits a `Kind::Code` block downward into a paragraph after it.
    /// When `strip_trailing_empty_line` is true, drops an extra trailing empty
    /// line created by pressing Enter twice on an empty last line.
    pub fn exit_code_block(
        &mut self,
        id: NodeId,
        strip_trailing_empty_line: bool,
    ) -> Option<Change> {
        let i = self.index_of(id)?;
        let mut code_node = self.nodes[i].clone();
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
        let crlf = code_node.syntax.crlf;
        let no_eol = code_node.syntax.no_eol;
        let orig_gap = std::mem::take(&mut code_node.gap);
        if no_eol {
            code_node.syntax.no_eol = false;
            code_node.dirty = true;
        }
        let para_id = self.ids.node();
        let para = Node {
            id: para_id,
            // Stays in the code block's item: leaving it would split the list.
            path: code_node.path.clone(),
            kind: Kind::Text {
                role: Role::Paragraph,
                rich: Rich::default(),
            },
            raw: String::new(),
            gap: orig_gap,
            dirty: true,
            syntax: Syntax {
                crlf,
                no_eol,
                ..Syntax::default()
            },
        };
        let tx = self.build(
            i..i + 1,
            vec![code_node, para],
            Some(Selection::caret(Pos {
                node: para_id,
                byte: 0,
            })),
            EditKind::Structure,
        );
        self.pending = None;
        Some(self.apply_at(tx, Instant::now()))
    }

    /// Converts an empty `Kind::Code` node into an empty paragraph preserving
    /// its `NodeId` and container `path` (one undo step).
    pub fn unwrap_code_to_paragraph(&mut self, id: NodeId) -> Option<Change> {
        let i = self.index_of(id)?;
        let orig = &self.nodes[i];
        let Kind::Code { text, .. } = &orig.kind else {
            return None;
        };
        if !text.is_empty() {
            return None;
        }
        let para = Node {
            id: orig.id,
            path: orig.path.clone(),
            kind: Kind::Text {
                role: Role::Paragraph,
                rich: Rich::default(),
            },
            raw: String::new(),
            gap: orig.gap.clone(),
            dirty: true,
            syntax: Syntax {
                crlf: orig.syntax.crlf,
                no_eol: orig.syntax.no_eol,
                ..Syntax::default()
            },
        };
        let tx = self.build(
            i..i + 1,
            vec![para],
            Some(Selection::caret(Pos { node: id, byte: 0 })),
            EditKind::Structure,
        );
        self.pending = None;
        Some(self.apply_at(tx, Instant::now()))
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
        let i = self.index_of(id)?;
        let mut node = self.nodes[i].clone();
        let clean = single_line(text);
        let rows_len = node.table()?.rows.len();
        let Kind::Table(table) = &mut node.kind else {
            return None;
        };
        let cell = table.cell_mut(pos)?;
        if range.start > range.end
            || range.end > cell.len()
            || !cell.text().is_char_boundary(range.start)
            || !cell.text().is_char_boundary(range.end)
        {
            return None;
        }
        let range = cell.off_formulas(range);
        if range.is_empty() && clean.is_empty() {
            return None;
        }
        let marks = self
            .pending
            .take()
            .unwrap_or_else(|| cell.marks_at(range.start));
        if !range.is_empty() {
            cell.remove(range.clone());
        }
        if !clean.is_empty() {
            cell.insert(range.start, &clean, marks);
        }
        let caret_byte = range.start + clean.len();
        mark_table_row_dirty(&mut node.syntax, rows_len, pos.row);
        node.dirty = true;
        let single_char = range.is_empty() && clean.chars().count() == 1;
        let kind = if single_char {
            EditKind::Typing
        } else if clean.is_empty() {
            EditKind::Delete
        } else {
            EditKind::Structure
        };
        let mut tx = self.build(i..i + 1, vec![node], None, kind);
        tx.after_table = Some(TableSelection::caret(id, pos, caret_byte));
        let mut change = self.apply_at(tx, now);

        if single_char {
            let cur_cell = self.nodes[i].table()?.cell(pos)?;
            if let Some(fired) = input_rules::run_inline(
                self.format.input_rules(),
                cur_cell,
                caret_byte,
                self.refs.as_deref(),
            ) {
                let mut rule_node = self.nodes[i].clone();
                if let Kind::Table(t) = &mut rule_node.kind {
                    if let Some(c) = t.cell_mut(pos) {
                        *c = fired.rich;
                    }
                }
                mark_table_row_dirty(&mut rule_node.syntax, rows_len, pos.row);
                rule_node.dirty = true;
                let mut rtx = self.build(i..i + 1, vec![rule_node], None, EditKind::InputRule);
                rtx.after_table = Some(TableSelection::caret(id, pos, fired.caret));
                let rc = self.apply_at(rtx, now);
                change.range =
                    change.range.start.min(rc.range.start)..change.range.end.max(rc.range.end);
            }
        }
        Some(change)
    }

    /// Replaces `range` inside table cell `pos` with formatted `Rich` content.
    pub fn edit_cell_rich(
        &mut self,
        id: NodeId,
        pos: CellPos,
        range: Range<usize>,
        rich: Rich,
    ) -> Option<Change> {
        let i = self.index_of(id)?;
        let mut node = self.nodes[i].clone();
        let rows_len = node.table()?.rows.len();
        let Kind::Table(table) = &mut node.kind else {
            return None;
        };
        let cell = table.cell_mut(pos)?;
        if range.start > range.end
            || range.end > cell.len()
            || !cell.text().is_char_boundary(range.start)
            || !cell.text().is_char_boundary(range.end)
        {
            return None;
        }
        let range = cell.off_formulas(range);
        if !range.is_empty() {
            cell.remove(range.clone());
        }
        let mut at = range.start;
        let src_text = rich.text();
        for (r, m) in rich.runs() {
            let piece = single_line(&src_text[r]);
            cell.insert(at, &piece, m.clone());
            at += piece.len();
        }
        mark_table_row_dirty(&mut node.syntax, rows_len, pos.row);
        node.dirty = true;
        let mut tx = self.build(i..i + 1, vec![node], None, EditKind::Structure);
        tx.after_table = Some(TableSelection::caret(id, pos, at));
        self.pending = None;
        Some(self.apply_at(tx, Instant::now()))
    }

    /// Inserts an empty row at visual row index `at` (`0` replaces header and
    /// demotes old header to body row `0`; `1..=rows.len()+1` inserts into body).
    pub fn insert_row(&mut self, id: NodeId, at: usize) -> Option<Change> {
        let i = self.index_of(id)?;
        let mut node = self.nodes[i].clone();
        let cols = node.table()?.cols();
        if cols == 0 {
            return None;
        }
        let old_rows_len = node.table()?.rows.len();
        ensure_table_syntax(&mut node.syntax, old_rows_len);
        let Kind::Table(table) = &mut node.kind else {
            return None;
        };
        let blank_row = vec![Rich::default(); cols];
        let target_row = if at == 0 {
            let old_head = std::mem::replace(&mut table.head, blank_row);
            table.rows.insert(0, old_head);
            if let Some(ts) = node.syntax.table.as_mut() {
                // The old header moves to the body: its first-line prefix
                // does not fit there.
                let prev_head = (ts.head_line.clone(), true);
                ts.head_line.clear();
                ts.head_dirty = true;
                ts.body_lines.insert(0, prev_head);
            }
            0
        } else {
            let bidx = (at - 1).min(table.rows.len());
            table.rows.insert(bidx, blank_row);
            if let Some(ts) = node.syntax.table.as_mut() {
                ts.body_lines.insert(bidx, (String::new(), true));
            }
            1 + bidx
        };
        let col = self
            .table_selection
            .filter(|t| t.node == id)
            .map_or(0, |t| t.cell.col.min(cols - 1));
        node.dirty = true;
        let mut tx = self.build(i..i + 1, vec![node], None, EditKind::Structure);
        tx.after_table = Some(TableSelection::caret(
            id,
            CellPos {
                row: target_row,
                col,
            },
            0,
        ));
        self.pending = None;
        Some(self.apply_at(tx, Instant::now()))
    }

    /// Inserts an empty column at column index `at`, updating header, delimiter,
    /// and all body rows.
    pub fn insert_col(&mut self, id: NodeId, at: usize) -> Option<Change> {
        let i = self.index_of(id)?;
        let mut node = self.nodes[i].clone();
        let Kind::Table(table) = &mut node.kind else {
            return None;
        };
        let col = at.min(table.cols());
        table.align.insert(col, Alignment::None);
        table.head.insert(col, Rich::default());
        for row in &mut table.rows {
            row.insert(col.min(row.len()), Rich::default());
        }
        let rows_len = table.rows.len();
        let row_count = table.row_count();
        mark_table_all_dirty(&mut node.syntax, rows_len);
        node.dirty = true;
        let row = self
            .table_selection
            .filter(|t| t.node == id)
            .map_or(0, |t| t.cell.row.min(row_count - 1));
        let mut tx = self.build(i..i + 1, vec![node], None, EditKind::Structure);
        tx.after_table = Some(TableSelection::caret(id, CellPos { row, col }, 0));
        self.pending = None;
        Some(self.apply_at(tx, Instant::now()))
    }

    /// Deletes table row `row` (`0` = header, `1..` = body rows). Deleting the
    /// last remaining row deletes the table.
    pub fn delete_row(&mut self, id: NodeId, row: usize) -> Option<Change> {
        self.delete_row_then(id, row, None)
    }

    /// Deletes table row `row`; the caret goes to `caret` (a cell and a
    /// byte in it) when given, else to the same column of the next row.
    pub fn delete_row_then(
        &mut self,
        id: NodeId,
        row: usize,
        caret: Option<(CellPos, usize)>,
    ) -> Option<Change> {
        let i = self.index_of(id)?;
        let mut node = self.nodes[i].clone();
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
        drop_table_row(&mut node, row, old_rows_len)?;
        let new_row_count = node.table()?.row_count();
        let col = self
            .table_selection
            .filter(|t| t.node == id)
            .map_or(0, |t| t.cell.col.min(cols.saturating_sub(1)));
        let next_row = row.min(new_row_count - 1);
        node.dirty = true;
        let mut tx = self.build(i..i + 1, vec![node], None, EditKind::Structure);
        let (cell, byte) = caret.unwrap_or((CellPos { row: next_row, col }, 0));
        tx.after_table = Some(TableSelection::caret(id, cell, byte));
        self.pending = None;
        Some(self.apply_at(tx, Instant::now()))
    }

    /// Deletes table rows `lo..=hi` (0: the header, whose place the first
    /// row left takes) in one undo step; all of them: the table. The caret
    /// goes to the first column of the row now at `lo`, else the last row
    /// (Min, 2026-12-13: deleting a multi-row selection).
    pub fn delete_rows(&mut self, id: NodeId, lo: usize, hi: usize) -> Option<Change> {
        let i = self.index_of(id)?;
        let mut node = self.nodes[i].clone();
        let count = node.table()?.row_count();
        if lo > hi || hi >= count {
            return None;
        }
        if lo == 0 && hi + 1 == count {
            return self.delete_table(id);
        }
        for row in (lo..=hi).rev() {
            let old_rows_len = node.table()?.rows.len();
            drop_table_row(&mut node, row, old_rows_len)?;
        }
        let left = node.table()?.row_count();
        node.dirty = true;
        let mut tx = self.build(i..i + 1, vec![node], None, EditKind::Structure);
        let cell = CellPos {
            row: lo.min(left - 1),
            col: 0,
        };
        tx.after_table = Some(TableSelection::caret(id, cell, 0));
        self.pending = None;
        Some(self.apply_at(tx, Instant::now()))
    }

    /// Moves body row `from` of table `id` before row `before` (rows count
    /// from the header, 0; `before` is past the last row to move it to the
    /// end). The header does not move. Both rows keep their recorded lines;
    /// the caret goes to the moved row (Min, 2026-12-05: dragging a row's
    /// grip).
    pub fn move_row(&mut self, id: NodeId, from: usize, before: usize) -> Option<Change> {
        let i = self.index_of(id)?;
        let mut node = self.nodes[i].clone();
        let old_rows_len = node.table()?.rows.len();
        if from == 0 || from > old_rows_len || before == 0 || before > old_rows_len + 1 {
            return None;
        }
        let (src, mut dst) = (from - 1, before - 1);
        if dst == src || dst == src + 1 {
            return None;
        }
        if dst > src {
            dst -= 1;
        }
        ensure_table_syntax(&mut node.syntax, old_rows_len);
        let Kind::Table(table) = &mut node.kind else {
            return None;
        };
        let row = table.rows.remove(src);
        table.rows.insert(dst, row);
        if let Some(ts) = node.syntax.table.as_mut() {
            if src < ts.body_lines.len() && dst < ts.body_lines.len() {
                let line = ts.body_lines.remove(src);
                ts.body_lines.insert(dst, line);
            }
        }
        let col = self
            .table_selection
            .filter(|t| t.node == id)
            .map_or(0, |t| t.cell.col);
        node.dirty = true;
        let mut tx = self.build(i..i + 1, vec![node], None, EditKind::Structure);
        tx.after_table = Some(TableSelection::caret(id, CellPos { row: dst + 1, col }, 0));
        self.pending = None;
        Some(self.apply_at(tx, Instant::now()))
    }

    /// Moves column `from` of table `id` before column `before` (`0..=cols`;
    /// `before == cols` moves it to the end). Moves the header cell, column
    /// alignment, and every body row's cell together in one undo step, keeping
    /// the caret in the moved column.
    pub fn move_col(&mut self, id: NodeId, from: usize, before: usize) -> Option<Change> {
        let i = self.index_of(id)?;
        let mut node = self.nodes[i].clone();
        let cols = node.table()?.cols();
        if from >= cols || before > cols || before == from || before == from + 1 {
            return None;
        }
        let dst = if before > from { before - 1 } else { before };
        let Kind::Table(table) = &mut node.kind else {
            return None;
        };
        let head = table.head.remove(from);
        table.head.insert(dst, head);
        let align = table.align.remove(from);
        table.align.insert(dst, align);
        for row in &mut table.rows {
            if from < row.len() {
                let cell = row.remove(from);
                row.insert(dst.min(row.len()), cell);
            }
        }
        let rows_len = table.rows.len();
        let row_count = table.row_count();
        mark_table_all_dirty(&mut node.syntax, rows_len);
        node.dirty = true;
        let row = self
            .table_selection
            .filter(|t| t.node == id)
            .map_or(0, |t| t.cell.row.min(row_count.saturating_sub(1)));
        let mut tx = self.build(i..i + 1, vec![node], None, EditKind::Structure);
        tx.after_table = Some(TableSelection::caret(id, CellPos { row, col: dst }, 0));
        self.pending = None;
        Some(self.apply_at(tx, Instant::now()))
    }

    /// Sets the GFM column alignment (`Left`, `Center`, `Right`, `None`) for
    /// column `col` of table `id`, touching only the delimiter row on disk.
    pub fn set_col_align(&mut self, id: NodeId, col: usize, align: Alignment) -> Option<Change> {
        let i = self.index_of(id)?;
        let mut node = self.nodes[i].clone();
        let (cols, old_rows_len) = {
            let t = node.table()?;
            (t.cols(), t.rows.len())
        };
        if col >= cols {
            return None;
        }
        if node.table()?.align.get(col).copied() == Some(align) {
            return None;
        }
        ensure_table_syntax(&mut node.syntax, old_rows_len);
        let Kind::Table(table) = &mut node.kind else {
            return None;
        };
        if table.align.len() < cols {
            table.align.resize(cols, Alignment::None);
        }
        table.align[col] = align;
        if let Some(ts) = node.syntax.table.as_mut() {
            ts.delim_dirty = true;
        }
        node.dirty = true;
        let after_table = self
            .table_selection
            .filter(|t| t.node == id)
            .or_else(|| Some(TableSelection::caret(id, CellPos { row: 0, col }, 0)));
        let mut tx = self.build(i..i + 1, vec![node], None, EditKind::Structure);
        tx.after_table = after_table;
        self.pending = None;
        Some(self.apply_at(tx, Instant::now()))
    }

    /// Duplicates row `row` (`0` = header, `1..` = body) of table `id`
    /// immediately below it, placing the caret at the new row in the active
    /// column.
    pub fn duplicate_row(&mut self, id: NodeId, row: usize) -> Option<Change> {
        let i = self.index_of(id)?;
        let mut node = self.nodes[i].clone();
        let (cols, old_rows_len) = {
            let t = node.table()?;
            (t.cols(), t.rows.len())
        };
        if cols == 0 || row > old_rows_len {
            return None;
        }
        ensure_table_syntax(&mut node.syntax, old_rows_len);
        let Kind::Table(table) = &mut node.kind else {
            return None;
        };
        let cloned = if row == 0 {
            table.head.clone()
        } else {
            table.rows[row - 1].clone()
        };
        let insert_bidx = row;
        table.rows.insert(insert_bidx, cloned);
        if let Some(ts) = node.syntax.table.as_mut() {
            ts.body_lines.insert(insert_bidx, (String::new(), true));
        }
        let target_row = 1 + insert_bidx;
        let col = self
            .table_selection
            .filter(|t| t.node == id)
            .map_or(0, |t| t.cell.col.min(cols - 1));
        node.dirty = true;
        let mut tx = self.build(i..i + 1, vec![node], None, EditKind::Structure);
        tx.after_table = Some(TableSelection::caret(
            id,
            CellPos {
                row: target_row,
                col,
            },
            0,
        ));
        self.pending = None;
        Some(self.apply_at(tx, Instant::now()))
    }

    /// Duplicates column `col` of table `id` immediately to its right (header,
    /// alignment, and every body cell) in one undo step.
    pub fn duplicate_col(&mut self, id: NodeId, col: usize) -> Option<Change> {
        let i = self.index_of(id)?;
        let mut node = self.nodes[i].clone();
        let cols = node.table()?.cols();
        if col >= cols {
            return None;
        }
        let Kind::Table(table) = &mut node.kind else {
            return None;
        };
        let align = table.align.get(col).copied().unwrap_or(Alignment::None);
        table.align.insert(col + 1, align);
        let head = table.head[col].clone();
        table.head.insert(col + 1, head);
        for row in &mut table.rows {
            let cell = row.get(col).cloned().unwrap_or_default();
            row.insert((col + 1).min(row.len()), cell);
        }
        let rows_len = table.rows.len();
        let row_count = table.row_count();
        mark_table_all_dirty(&mut node.syntax, rows_len);
        node.dirty = true;
        let row = self
            .table_selection
            .filter(|t| t.node == id)
            .map_or(0, |t| t.cell.row.min(row_count.saturating_sub(1)));
        let mut tx = self.build(i..i + 1, vec![node], None, EditKind::Structure);
        tx.after_table = Some(TableSelection::caret(id, CellPos { row, col: col + 1 }, 0));
        self.pending = None;
        Some(self.apply_at(tx, Instant::now()))
    }

    /// Clears every cell in row `row` (`0` = header, `1..` = body) of table
    /// `id`. Returns `None` if the row is already completely empty.
    pub fn clear_row(&mut self, id: NodeId, row: usize) -> Option<Change> {
        let i = self.index_of(id)?;
        let mut node = self.nodes[i].clone();
        let (cols, old_rows_len) = {
            let t = node.table()?;
            (t.cols(), t.rows.len())
        };
        if cols == 0 || row > old_rows_len {
            return None;
        }
        let any_non_empty = {
            let t = node.table()?;
            let cells = if row == 0 { &t.head } else { &t.rows[row - 1] };
            cells.iter().any(|c| !c.is_empty())
        };
        if !any_non_empty {
            return None;
        }
        ensure_table_syntax(&mut node.syntax, old_rows_len);
        let Kind::Table(table) = &mut node.kind else {
            return None;
        };
        let cells = if row == 0 {
            &mut table.head
        } else {
            &mut table.rows[row - 1]
        };
        for c in cells {
            *c = Rich::default();
        }
        if let Some(ts) = node.syntax.table.as_mut() {
            if row == 0 {
                ts.head_dirty = true;
            } else if let Some(entry) = ts.body_lines.get_mut(row - 1) {
                entry.1 = true;
            }
        }
        let col = self
            .table_selection
            .filter(|t| t.node == id)
            .map_or(0, |t| t.cell.col.min(cols - 1));
        node.dirty = true;
        let mut tx = self.build(i..i + 1, vec![node], None, EditKind::Delete);
        tx.after_table = Some(TableSelection::caret(id, CellPos { row, col }, 0));
        self.pending = None;
        Some(self.apply_at(tx, Instant::now()))
    }

    /// Clears every cell in column `col` (header and body) of table `id`.
    /// Returns `None` if every cell in that column is already empty.
    pub fn clear_col(&mut self, id: NodeId, col: usize) -> Option<Change> {
        let i = self.index_of(id)?;
        let mut node = self.nodes[i].clone();
        let cols = node.table()?.cols();
        if col >= cols {
            return None;
        }
        let any_non_empty = {
            let t = node.table()?;
            !t.head[col].is_empty()
                || t.rows
                    .iter()
                    .any(|r| r.get(col).is_some_and(|c| !c.is_empty()))
        };
        if !any_non_empty {
            return None;
        }
        let Kind::Table(table) = &mut node.kind else {
            return None;
        };
        table.head[col] = Rich::default();
        for r in &mut table.rows {
            if let Some(c) = r.get_mut(col) {
                *c = Rich::default();
            }
        }
        let rows_len = table.rows.len();
        let row_count = table.row_count();
        mark_table_all_dirty(&mut node.syntax, rows_len);
        node.dirty = true;
        let row = self
            .table_selection
            .filter(|t| t.node == id)
            .map_or(0, |t| t.cell.row.min(row_count.saturating_sub(1)));
        let mut tx = self.build(i..i + 1, vec![node], None, EditKind::Delete);
        tx.after_table = Some(TableSelection::caret(id, CellPos { row, col }, 0));
        self.pending = None;
        Some(self.apply_at(tx, Instant::now()))
    }

    /// Pastes a 2D grid of cell strings (e.g. TSV from a spreadsheet or
    /// multi-line text) starting at `start`, automatically adding any missing
    /// rows and columns in one atomic undo step.
    pub fn paste_table_grid(
        &mut self,
        id: NodeId,
        start: CellPos,
        grid: &[Vec<String>],
    ) -> Option<Change> {
        let max_cols = grid.iter().map(Vec::len).max().unwrap_or(0);
        if grid.is_empty() || max_cols == 0 {
            return None;
        }
        let i = self.index_of(id)?;
        let mut node = self.nodes[i].clone();
        let Kind::Table(table) = &mut node.kind else {
            return None;
        };
        let need_cols = start.col + max_cols;
        let need_rows = start.row + grid.len();
        if table.cols() < need_cols {
            let add = need_cols - table.cols();
            table
                .align
                .extend(std::iter::repeat_n(Alignment::None, add));
            table.head.extend(std::iter::repeat_n(Rich::default(), add));
            for r in &mut table.rows {
                if r.len() < need_cols {
                    r.resize_with(need_cols, Rich::default);
                }
            }
        }
        let cols = table.cols();
        while table.row_count() < need_rows {
            table.rows.push(vec![Rich::default(); cols]);
        }
        let mut last_cell = start;
        let mut last_len = 0usize;
        for (dr, row_vals) in grid.iter().enumerate() {
            for (dc, val) in row_vals.iter().enumerate() {
                let target = CellPos {
                    row: start.row + dr,
                    col: start.col + dc,
                };
                let clean = val.replace(['\r', '\n', '\t'], " ");
                let mut rich = Rich::default();
                if !clean.is_empty() {
                    rich.insert(0, &clean, Marks::default());
                }
                last_len = rich.len();
                last_cell = target;
                if target.row == 0 {
                    table.head[target.col] = rich;
                } else {
                    table.rows[target.row - 1][target.col] = rich;
                }
            }
        }
        let rows_len = table.rows.len();
        mark_table_all_dirty(&mut node.syntax, rows_len);
        node.dirty = true;
        let mut tx = self.build(i..i + 1, vec![node], None, EditKind::Structure);
        tx.after_table = Some(TableSelection::caret(id, last_cell, last_len));
        self.pending = None;
        Some(self.apply_at(tx, Instant::now()))
    }

    /// Exports table `id` as tab-separated plain text (header + body rows),
    /// ready to paste into spreadsheets.
    pub fn table_to_tsv(&self, id: NodeId) -> Option<String> {
        let t = self.node(id)?.table()?;
        let mut lines = Vec::with_capacity(t.row_count());
        let join_row = |cells: &[Rich]| -> String {
            cells
                .iter()
                .map(|c| c.text().replace(['\t', '\r', '\n'], " "))
                .collect::<Vec<_>>()
                .join("\t")
        };
        lines.push(join_row(&t.head));
        for row in &t.rows {
            lines.push(join_row(row));
        }
        Some(lines.join("\n"))
    }

    /// Drops body row `row` of table `id` and leaves the table: an empty
    /// paragraph after it takes the caret (one undo step). Enter on an empty
    /// last row (Min, 2026-12-05), as Enter on an empty last line leaves a
    /// code block.
    pub fn exit_table_dropping_row(&mut self, id: NodeId, row: usize) -> Option<Change> {
        let i = self.index_of(id)?;
        let mut node = self.nodes[i].clone();
        let old_rows_len = node.table()?.rows.len();
        if row == 0 || row > old_rows_len {
            return None;
        }
        drop_table_row(&mut node, row, old_rows_len)?;
        node.dirty = true;
        let crlf = node.syntax.crlf;
        let no_eol = node.syntax.no_eol;
        let orig_gap = std::mem::take(&mut node.gap);
        if no_eol {
            node.syntax.no_eol = false;
        }
        let para_id = self.ids.node();
        let para = Node {
            id: para_id,
            path: node.path.clone(),
            kind: Kind::Text {
                role: Role::Paragraph,
                rich: Rich::default(),
            },
            raw: String::new(),
            gap: orig_gap,
            dirty: true,
            syntax: Syntax {
                crlf,
                no_eol,
                ..Syntax::default()
            },
        };
        let tx = self.build(
            i..i + 1,
            vec![node, para],
            Some(Selection::caret(Pos {
                node: para_id,
                byte: 0,
            })),
            EditKind::Structure,
        );
        self.pending = None;
        Some(self.apply_at(tx, Instant::now()))
    }

    /// Exits table `id` into a new empty paragraph below it (used by `⌘Enter`),
    /// leaving all table rows intact.
    pub fn exit_table(&mut self, id: NodeId) -> Option<Change> {
        let i = self.index_of(id)?;
        let mut node = self.nodes[i].clone();
        let _ = node.table()?;
        let crlf = node.syntax.crlf;
        let no_eol = node.syntax.no_eol;
        let orig_gap = std::mem::take(&mut node.gap);
        if no_eol {
            node.syntax.no_eol = false;
            node.dirty = true;
        }
        let para_id = self.ids.node();
        let para = Node {
            id: para_id,
            path: node.path.clone(),
            kind: Kind::Text {
                role: Role::Paragraph,
                rich: Rich::default(),
            },
            raw: String::new(),
            gap: orig_gap,
            dirty: true,
            syntax: Syntax {
                crlf,
                no_eol,
                ..Syntax::default()
            },
        };
        let tx = self.build(
            i..i + 1,
            vec![node, para],
            Some(Selection::caret(Pos {
                node: para_id,
                byte: 0,
            })),
            EditKind::Structure,
        );
        self.pending = None;
        Some(self.apply_at(tx, Instant::now()))
    }

    /// Deletes table column `col`. Deleting the last remaining column deletes
    /// the table.
    pub fn delete_col(&mut self, id: NodeId, col: usize) -> Option<Change> {
        let i = self.index_of(id)?;
        let mut node = self.nodes[i].clone();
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
        let rows_len = table.rows.len();
        let row_count = table.row_count();
        let new_cols = table.cols();
        mark_table_all_dirty(&mut node.syntax, rows_len);
        node.dirty = true;
        let row = self
            .table_selection
            .filter(|t| t.node == id)
            .map_or(0, |t| t.cell.row.min(row_count - 1));
        let next_col = col.min(new_cols - 1);
        let mut tx = self.build(i..i + 1, vec![node], None, EditKind::Structure);
        tx.after_table = Some(TableSelection::caret(id, CellPos { row, col: next_col }, 0));
        self.pending = None;
        Some(self.apply_at(tx, Instant::now()))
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
        let before = self.nodes[..i].iter().rev().find(|n| n.is_text()).map(|n| {
            Selection::caret(Pos {
                node: n.id,
                byte: n.rich().map_or(0, Rich::len),
            })
        });
        let after = self.nodes[i + 1..].iter().find(|n| n.is_text()).map(|n| {
            Selection::caret(Pos {
                node: n.id,
                byte: 0,
            })
        });
        let same_container_neighbor = !orig.path.is_empty()
            && ((i > 0 && self.nodes[i - 1].path == orig.path)
                || (i + 1 < self.nodes.len() && self.nodes[i + 1].path == orig.path));
        if self.nodes.len() == 1 || (!orig.path.is_empty() && !same_container_neighbor) {
            let new_id = self.ids.node();
            let para = Node {
                id: new_id,
                path: orig.path.clone(),
                kind: Kind::Text {
                    role: Role::Paragraph,
                    rich: Rich::default(),
                },
                raw: String::new(),
                gap: orig.gap.clone(),
                dirty: true,
                syntax: Syntax {
                    crlf: orig.syntax.crlf,
                    no_eol: orig.syntax.no_eol,
                    ..Syntax::default()
                },
            };
            let tx = self.build(
                i..i + 1,
                vec![para],
                Some(Selection::caret(Pos {
                    node: new_id,
                    byte: 0,
                })),
                EditKind::Delete,
            );
            self.pending = None;
            return Some(self.apply_at(tx, Instant::now()));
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
        let tx = self.build(
            start..i + 1,
            replacement,
            before.or(after),
            EditKind::Delete,
        );
        self.pending = None;
        Some(self.apply_at(tx, Instant::now()))
    }

    /// Inserts a new `Kind::Table` with `body_rows` rows and `cols` columns
    /// at/after the current selection.
    pub fn insert_table(&mut self, body_rows: usize, cols: usize) -> Option<Change> {
        let cols = cols.max(1);
        let i = self
            .selection
            .map(|s| s.head.node)
            .or_else(|| self.table_selection.map(|t| t.node))
            .and_then(|id| self.index_of(id))?;
        let orig = &self.nodes[i];
        let table = Table {
            align: vec![Alignment::None; cols],
            head: vec![Rich::default(); cols],
            rows: vec![vec![Rich::default(); cols]; body_rows],
        };
        let is_empty_para = orig.role() == Some(Role::Paragraph)
            && orig.rich().is_some_and(Rich::is_empty)
            && !orig.is_item();
        let table_id = if is_empty_para {
            orig.id
        } else {
            self.ids.node()
        };
        let target_path = strip_outer_list(&orig.path);
        let mut table_node = Node {
            id: table_id,
            path: target_path,
            kind: Kind::Table(table),
            raw: String::new(),
            gap: orig.gap.clone(),
            dirty: true,
            syntax: Syntax {
                crlf: orig.syntax.crlf,
                no_eol: orig.syntax.no_eol,
                ..Syntax::default()
            },
        };
        let nodes = if is_empty_para {
            vec![table_node]
        } else {
            let mut prev = orig.clone();
            if prev.syntax.no_eol {
                prev.syntax.no_eol = false;
                prev.dirty = true;
            }
            table_node.gap = std::mem::take(&mut prev.gap);
            vec![prev, table_node]
        };
        let mut tx = self.build(i..i + 1, nodes, None, EditKind::Structure);
        tx.after_table = Some(TableSelection::caret(
            table_id,
            CellPos { row: 0, col: 0 },
            0,
        ));
        self.pending = None;
        Some(self.apply_at(tx, Instant::now()))
    }

    /// Inserts a standalone `Kind::Image` paragraph after `after` (or the current
    /// caret when `None`), replacing an empty paragraph if positioned on one.
    /// In a list item the image stays in the item.
    pub fn insert_image(&mut self, after: Option<Pos>, url: &str, alt: &str) -> Option<Change> {
        if url.is_empty() {
            return None;
        }
        let kind = Kind::Image {
            url: url.to_string(),
            alt: alt.to_string(),
            title: String::new(),
            link: None,
        };
        self.insert_leaf(after, kind, 0)
    }

    /// Inserts a paragraph of links, each `(text, url)`, after `after`: for
    /// a place that holds no text (an image, a diagram, a code block). The
    /// caret goes to its end. Placed as [`Document::insert_image`] is.
    pub fn insert_link_paragraph(
        &mut self,
        after: Option<Pos>,
        links: &[(String, String)],
    ) -> Option<Change> {
        let mut rich = Rich::default();
        push_links(&mut rich, 0, links, &Marks::default())?;
        let end = rich.len();
        let kind = Kind::Text {
            role: Role::Paragraph,
            rich,
        };
        self.insert_leaf(after, kind, end)
    }

    /// A new leaf of `kind` after the block of `after` (the caret's when
    /// `None`), the caret at its byte `caret`.
    fn insert_leaf(&mut self, after: Option<Pos>, kind: Kind, caret: usize) -> Option<Change> {
        let target_node = after
            .map(|p| p.node)
            .or_else(|| self.selection.map(|s| s.head.node))
            .or_else(|| self.table_selection.map(|t| t.node))?;
        let i = self.index_of(target_node)?;
        let orig = &self.nodes[i];
        let is_empty_para =
            orig.role() == Some(Role::Paragraph) && orig.rich().is_some_and(Rich::is_empty);
        let id = if is_empty_para {
            orig.id
        } else {
            self.ids.node()
        };
        let nodes = if is_empty_para {
            // Its place in the list, marker and task box included, stays.
            let mut leaf = orig.clone();
            leaf.kind = kind;
            leaf.dirty = true;
            vec![leaf]
        } else {
            let mut leaf = Node {
                id,
                path: orig.path.clone(),
                kind,
                raw: String::new(),
                gap: String::new(),
                dirty: true,
                syntax: Syntax {
                    crlf: orig.syntax.crlf,
                    no_eol: orig.syntax.no_eol,
                    ..Syntax::default()
                },
            };
            let mut prev = orig.clone();
            if prev.syntax.no_eol {
                prev.syntax.no_eol = false;
                prev.dirty = true;
            }
            leaf.gap = std::mem::take(&mut prev.gap);
            vec![prev, leaf]
        };
        let tx = self.build(
            i..i + 1,
            nodes,
            Some(Selection::caret(Pos {
                node: id,
                byte: caret,
            })),
            EditKind::Structure,
        );
        self.pending = None;
        Some(self.apply_at(tx, Instant::now()))
    }

    /// An empty paragraph after `id` (or before it), with the caret in it.
    /// `stay` keeps it in the list or quote of `id`, as an item of its own
    /// where Enter would make one; without it the paragraph is outside.
    pub fn insert_paragraph(&mut self, id: NodeId, after: bool, stay: bool) -> Option<Change> {
        let i = self.index_of(id)?;
        let orig = self.nodes[i].clone();
        let mut path = if stay { orig.path.clone() } else { Vec::new() };
        // More of the same item follows: a new item would cut it in two.
        let item_goes_on = self.nodes.get(i + 1).is_some_and(|n| {
            let d = orig.path.len();
            n.path.get(..d) == Some(&orig.path[..])
        });
        if let Some(Container::Item { key }) = path.last_mut() {
            if !item_goes_on {
                *key = self.ids.key();
            }
        }
        let new = self.ids.node();
        let mut row = Node {
            id: new,
            path,
            kind: Kind::Text {
                role: Role::Paragraph,
                rich: Rich::default(),
            },
            raw: String::new(),
            gap: String::new(),
            dirty: true,
            syntax: Syntax {
                crlf: orig.syntax.crlf,
                ..Syntax::default()
            },
        };
        let mut own = orig;
        let nodes = if after {
            row.syntax.no_eol = own.syntax.no_eol;
            if own.syntax.no_eol {
                own.syntax.no_eol = false;
                own.dirty = true;
            }
            row.gap = std::mem::take(&mut own.gap);
            vec![own, row]
        } else {
            vec![row, own]
        };
        let caret = Selection::caret(Pos { node: new, byte: 0 });
        let tx = self.build(i..i + 1, nodes, Some(caret), EditKind::Structure);
        self.pending = None;
        Some(self.apply_at(tx, Instant::now()))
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
        let i = self.index_of(id)?;
        let mut node = self.nodes[i].clone();
        let Kind::Image {
            url: cur_url,
            alt: cur_alt,
            title: cur_title,
            link: cur_link,
        } = &mut node.kind
        else {
            return None;
        };
        let next_link = link.filter(|s| !s.is_empty()).map(ToString::to_string);
        if cur_url == url && cur_alt == alt && cur_title == title && *cur_link == next_link {
            return None;
        }
        *cur_url = url.to_string();
        *cur_alt = alt.to_string();
        *cur_title = title.to_string();
        *cur_link = next_link;
        node.dirty = true;
        let tx = self.build(
            i..i + 1,
            vec![node],
            Some(Selection::caret(Pos { node: id, byte: 0 })),
            EditKind::Structure,
        );
        self.pending = None;
        Some(self.apply_at(tx, Instant::now()))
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
        let orig_id = orig.id;
        let orig_gap = orig.gap.clone();
        let orig_no_eol = orig.syntax.no_eol;
        let orig_crlf = orig.syntax.crlf;
        let orig_path = orig.path.clone();
        // The source ends as the node did, with its line end or without:
        // the blank lines that separate it from the next node stay in the
        // gap, and an HTML block cannot swallow the next line.
        let mut source = source.trim_end_matches(['\r', '\n']).to_string();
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
        let lead = source[..lead_len].to_string();
        let mut nodes = if parsed.nodes.is_empty() || keeps_text {
            vec![Node {
                id: orig_id,
                path: orig_path,
                kind: Kind::Opaque,
                raw: source[lead_len..].to_string(),
                gap: orig_gap,
                dirty: true,
                syntax: Syntax {
                    crlf: orig_crlf,
                    no_eol: orig_no_eol,
                    ..Syntax::default()
                },
            }]
        } else {
            parsed.nodes[0].id = orig_id;
            if !orig_path.is_empty() {
                for n in &mut parsed.nodes {
                    let mut combined = orig_path.clone();
                    combined.append(&mut n.path);
                    n.path = combined;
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
        let after = match &nodes[0].kind {
            Kind::Table(_) => None,
            _ => self
                .caret_in_any(first_id, 0)
                .or(Some(Selection::caret(Pos {
                    node: first_id,
                    byte: 0,
                }))),
        };
        let is_table = matches!(nodes[0].kind, Kind::Table(_));
        // Blank lines before the source go to the gap of the node before,
        // outside containers only (decision R1-3).
        let mut start = i;
        if i > 0
            && self.nodes[i].path.is_empty()
            && !lead.is_empty()
            && self.format.blank_gap(&lead)
        {
            let mut prev = self.nodes[i - 1].clone();
            prev.gap.push_str(&lead);
            nodes.insert(0, prev);
            start = i - 1;
        }
        let mut tx = self.build(
            start..i + 1,
            std::mem::take(&mut nodes),
            after,
            EditKind::Structure,
        );
        if is_table {
            tx.after_table = Some(TableSelection::caret(
                first_id,
                CellPos { row: 0, col: 0 },
                0,
            ));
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
        let (lo, hi) = (tsel.anchor.min(tsel.head), tsel.anchor.max(tsel.head));
        Some(cell.text().get(lo..hi)?.to_string())
    }

    pub(super) fn table_delete(&mut self) -> Option<Change> {
        let tsel = self.table_selection?;
        if tsel.is_collapsed() {
            return None;
        }
        let (lo, hi) = (tsel.anchor.min(tsel.head), tsel.anchor.max(tsel.head));
        self.edit_cell(tsel.node, tsel.cell, lo..hi, "")
    }

    pub(super) fn table_toggle_mark(&mut self, mark: MarkKind) -> Option<Change> {
        let tsel = self.table_selection?;
        let i = self.index_of(tsel.node)?;
        let mut node = self.nodes[i].clone();
        let rows_len = node.table()?.rows.len();
        let Kind::Table(table) = &mut node.kind else {
            return None;
        };
        let cell = table.cell_mut(tsel.cell)?;
        if tsel.is_collapsed() {
            let at = tsel.head.min(cell.len());
            let mut marks = self.pending.take().unwrap_or_else(|| cell.marks_at(at));
            let on = marks.get(mark);
            marks.set(mark, !on);
            self.pending = Some(marks);
            return None;
        }
        let (lo, hi) = (
            tsel.anchor.min(tsel.head).min(cell.len()),
            tsel.anchor.max(tsel.head).min(cell.len()),
        );
        if lo >= hi || !cell.text().is_char_boundary(lo) || !cell.text().is_char_boundary(hi) {
            return None;
        }
        let on = cell.all(lo..hi, |m| m.get(mark));
        let before_cell = cell.clone();
        cell.apply(lo..hi, |m| m.set(mark, !on));
        if *cell == before_cell {
            return None;
        }
        mark_table_row_dirty(&mut node.syntax, rows_len, tsel.cell.row);
        node.dirty = true;
        let mut tx = self.build(i..i + 1, vec![node], None, EditKind::Format);
        tx.after_table = Some(tsel);
        Some(self.apply_at(tx, Instant::now()))
    }

    pub(super) fn table_set_link(&mut self, url: &str) -> Option<Change> {
        let tsel = self.table_selection?;
        let i = self.index_of(tsel.node)?;
        let mut node = self.nodes[i].clone();
        let rows_len = node.table()?.rows.len();
        let Kind::Table(table) = &mut node.kind else {
            return None;
        };
        let cell = table.cell_mut(tsel.cell)?;
        let range = if tsel.is_collapsed() {
            link_span_at(cell, tsel.head)?.0
        } else {
            let lo = tsel.anchor.min(tsel.head).min(cell.len());
            let hi = tsel.anchor.max(tsel.head).min(cell.len());
            lo..hi
        };
        if range.is_empty() {
            return None;
        }
        let next_url = (!url.is_empty()).then(|| Arc::<str>::from(url));
        let before_cell = cell.clone();
        cell.apply(range, |m| m.set_link(next_url.clone()));
        if *cell == before_cell {
            return None;
        }
        mark_table_row_dirty(&mut node.syntax, rows_len, tsel.cell.row);
        node.dirty = true;
        let mut tx = self.build(i..i + 1, vec![node], None, EditKind::Format);
        tx.after_table = Some(tsel);
        Some(self.apply_at(tx, Instant::now()))
    }

    pub(super) fn table_set_formula(&mut self, source: Arc<str>, shown: &str) -> Option<Change> {
        let tsel = self.table_selection?;
        if source.contains('|') {
            return None;
        }
        let i = self.index_of(tsel.node)?;
        let mut node = self.nodes[i].clone();
        let rows_len = node.table()?.rows.len();
        let Kind::Table(table) = &mut node.kind else {
            return None;
        };
        let at = tsel.anchor.min(tsel.head);
        let cell = table.cell_mut(tsel.cell)?;
        cell.set_formula(at..tsel.anchor.max(tsel.head), source, shown);
        mark_table_row_dirty(&mut node.syntax, rows_len, tsel.cell.row);
        node.dirty = true;
        let mut tx = self.build(i..i + 1, vec![node], None, EditKind::Structure);
        tx.after_table = Some(TableSelection::caret(
            tsel.node,
            tsel.cell,
            at + shown.len(),
        ));
        self.pending = None;
        Some(self.apply_at(tx, Instant::now()))
    }

    pub(super) fn table_insert_links(&mut self, links: &[(String, String)]) -> Option<Change> {
        let tsel = self.table_selection?;
        if !tsel.is_collapsed() {
            return match links {
                [(_, url)] => self.table_set_link(url),
                _ => None,
            };
        }
        let i = self.index_of(tsel.node)?;
        let mut node = self.nodes[i].clone();
        let rows_len = node.table()?.rows.len();
        let Kind::Table(table) = &mut node.kind else {
            return None;
        };
        let cell = table.cell_mut(tsel.cell)?;
        let at = tsel.head.min(cell.len());
        if !cell.text().is_char_boundary(at) {
            return None;
        }
        let links: Vec<(String, String)> = links
            .iter()
            .map(|(text, url)| (single_line(text).to_string(), url.clone()))
            .collect();
        let mut marks = cell.marks_at(at);
        marks.code = false;
        let after_marks = Marks {
            link: None,
            form: None,
            ..marks
        };
        let end = push_links(cell, at, &links, &after_marks)?;
        mark_table_row_dirty(&mut node.syntax, rows_len, tsel.cell.row);
        node.dirty = true;
        let mut tx = self.build(i..i + 1, vec![node], None, EditKind::Format);
        tx.after_table = Some(TableSelection::caret(tsel.node, tsel.cell, end));
        let c = self.apply_at(tx, Instant::now());
        self.pending = Some(after_marks);
        Some(c)
    }

    #[allow(dead_code)]
    pub(super) fn is_text_or_code_caret(&self) -> bool {
        self.caret_pos()
            .and_then(|(i, _)| text_node(&self.nodes[i]))
            .is_some()
    }
}

/// Inserts `links`, each `(text, url)`, into `rich` at byte `at` with a space
/// between them, the text around the links with the marks `around`. Returns
/// the byte after the last one; `None`, with `rich` unchanged, when there is
/// no link or one has no text or URL.
pub(super) fn push_links(
    rich: &mut Rich,
    mut at: usize,
    links: &[(String, String)],
    around: &Marks,
) -> Option<usize> {
    if links.is_empty() || links.iter().any(|(t, u)| t.is_empty() || u.is_empty()) {
        return None;
    }
    for (k, (text, url)) in links.iter().enumerate() {
        if k > 0 {
            rich.insert(at, " ", around.clone());
            at += 1;
        }
        let marks = Marks {
            link: Some(Arc::from(url.as_str())),
            form: None,
            ..around.clone()
        };
        rich.insert(at, text, marks);
        at += text.len();
    }
    Some(at)
}

/// Removes table row `row` (0: the header, whose place the first body row
/// takes) from `node`, keeping the recorded lines of the other rows.
fn drop_table_row(node: &mut Node, row: usize, old_rows_len: usize) -> Option<()> {
    ensure_table_syntax(&mut node.syntax, old_rows_len);
    let Kind::Table(table) = &mut node.kind else {
        return None;
    };
    if row == 0 {
        table.head = table.rows.remove(0);
        if let Some(ts) = node.syntax.table.as_mut() {
            // The row moves to the header: it is written again, since
            // its cell count and first-line prefix may not fit there.
            let (line, _) = ts.body_lines.remove(0);
            ts.head_line = line;
            ts.head_dirty = true;
        }
    } else {
        let bidx = row - 1;
        table.rows.remove(bidx);
        if let Some(ts) = node.syntax.table.as_mut() {
            if bidx < ts.body_lines.len() {
                ts.body_lines.remove(bidx);
            }
        }
    }
    Some(())
}
