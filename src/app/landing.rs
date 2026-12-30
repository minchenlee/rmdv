//! Landing on the line itself: jumps into long blocks, search matches, and
//! the place a file was left at.

use super::scroll_tasks::{read_top_line, TopLine};
use super::*;
use crate::reading_log::{Place, Position};

/// A top line in the gap below a row is a little past the row's end.
const WITHIN_MAX: f32 = 1.5;

impl App {
    // --- Source lines ----------------------------------------------------------

    /// The source of block `idx`, from the line it starts on.
    pub(super) fn block_source(&self, idx: usize) -> &str {
        let first = self.block_lines.get(idx).map_or(1, |line| *line);
        let next = self.block_lines[idx.min(self.block_lines.len())..]
            .iter()
            .find(|line| **line > first);
        let start = |line: u32| {
            crate::ipc::lines::build_byte_to_line(&self.source)
                .line_start(line)
                .unwrap_or(self.source.len())
        };
        &self.source[start(first)..next.map_or(self.source.len(), |line| start(*line))]
    }

    /// The block that shows source line `line`, and the spot inside it.
    pub(super) fn spot_of_line(&self, line: u32) -> Option<(usize, Spot)> {
        let idx = crate::ipc::lines::block_for_line(line, &self.block_lines)?;
        let (_, block) = self.ast.get(idx)?;
        let into = line.saturating_sub(self.block_lines[idx]) as usize;
        if into == 0 {
            return Some((idx, Spot::Start));
        }
        let at = match block {
            // The reader shows a data file laid out anew.
            Block::CodeBlock { code, .. } if self.is_data_doc => {
                let line = crate::spot::same_content_line(&self.source, code, into);
                crate::spot::text_line(block, code, line)
            }
            _ => crate::spot::text_line(block, self.block_source(idx), into),
        };
        Some((idx, Spot::Line(at)))
    }

    /// The source line drawn at `top`.
    fn line_of(&self, top: &TopLine) -> Option<u32> {
        let (_, block) = self.ast.get(top.block)?;
        let into = match block {
            Block::CodeBlock { code, .. } if self.is_data_doc => {
                let line = crate::spot::source_line(block, code, top.row, top.text, top.line);
                crate::spot::same_content_line(code, &self.source, line)
            }
            _ => {
                let source = self.block_source(top.block);
                crate::spot::source_line(block, source, top.row, top.text, top.line)
            }
        };
        Some(self.block_lines.get(top.block)? + into as u32)
    }

    /// `rmdv current` for the page as it is drawn now.
    pub(super) fn answer_current(
        &self,
        id: u64,
        tx: &std::sync::Arc<
            std::sync::Mutex<Option<futures::channel::oneshot::Sender<crate::ipc::Response>>>,
        >,
        top: Option<TopLine>,
    ) {
        let line = top
            .and_then(|top| self.line_of(&top))
            .or_else(|| super::ipc_handler::current_line_estimate(self));
        let mode = match self.view_mode {
            ViewMode::Rendered => "view",
            ViewMode::Raw => "edit",
            ViewMode::Mindmap => "mindmap",
        };
        let body = serde_json::json!({
            "file": self.file.as_ref().map(|p| p.to_string_lossy().into_owned()),
            "line": line,
            "mode": mode,
            "folder": self.workspace.as_ref().map(|p| p.to_string_lossy().into_owned()),
            "full_mindmap": self.full_mindmap.is_some(),
            "offline": crate::net::is_offline(),
        });
        Self::reply(tx, crate::ipc::Response::ok_with(id, body));
    }

    // --- Jumps -----------------------------------------------------------------

    /// Brings block `idx` on the page (out of folds, into the laid-out
    /// window) and scrolls to `spot` in it.
    pub(super) fn jump_to(&mut self, idx: usize, spot: Spot, landing: Landing) -> Task<Message> {
        let Some((id, _)) = self.ast.get(idx) else {
            return Task::none();
        };
        let block = *id;
        if self.view_mode == ViewMode::Raw && self.editor.is_some() {
            return self.source_jump(idx, spot);
        }
        self.unfold_to_reveal(idx);
        if self.rich_shown() {
            self.nav_anchor = Some(idx);
            return self.rich_jump(idx, spot, landing);
        }
        if !matches!(spot, Spot::Start | Spot::Part { .. }) {
            self.open_callouts_in(idx);
        }
        // No measure pass here: it would compute scroll-anchoring against
        // the pre-jump offset and fight the landing; the report after the
        // landing measures instead.
        self.rebuild_virt_around_block(idx);
        self.nav_anchor = Some(idx);
        scroll_to_jump(Jump {
            block,
            spot,
            landing,
        })
    }

    /// Opens the folded callouts of block `idx`, which may hide the line a
    /// jump goes to.
    fn open_callouts_in(&mut self, idx: usize) {
        let mut folded = Vec::new();
        push_folded_callouts(&self.ast[idx].1, &self.folded, &mut folded);
        if folded.is_empty() {
            return;
        }
        for key in folded {
            if !self.folded.remove(&key) {
                self.folded.insert(key);
            }
        }
        self.height_cache.remove(self.ast[idx].0);
    }

    // --- The remembered place --------------------------------------------------

    /// The place at the reader's top line; `None` at the very top, or while
    /// no reader shows.
    pub(super) fn place_now(&self) -> Option<Place> {
        if self.view_mode != ViewMode::Rendered {
            return None;
        }
        if self.rich_shown() {
            return self.rich_place();
        }
        self.body_viewport.as_ref()?;
        let offset = self.body_offset();
        if offset <= 0.0 {
            return None;
        }
        // Held where it was put: reading it anew could only lose precision.
        if let Some(Jump {
            block,
            spot: Spot::Part { row, within },
            ..
        }) = self.smooth_scroll.jump()
        {
            let idx = self.ast.iter().position(|(id, _)| *id == block)?;
            return Some(Place {
                block: self.block_key(idx),
                line: *self.block_lines.get(idx)?,
                row: row.map(|row| row as u32),
                within,
            });
        }
        let dpos = self.virt_window.display_pos_at(offset)?;
        let idx = *self.virt_window.display.get(dpos)?;
        let cut = self.top_line_now().and_then(|top| top.cut);
        let (row, within) = match cut.filter(|(block, ..)| *block == idx) {
            Some((_, row, within)) => (Some(row as u32), within),
            None => {
                let top = self.virt_window.block_top(dpos);
                let height = self.virt_window.block_height(dpos) + crate::virt::BLOCK_GAP_PX;
                (None, (offset - top) / height)
            }
        };
        Some(Place {
            block: self.block_key(idx),
            line: *self.block_lines.get(idx)?,
            row,
            within: within.clamp(0.0, WITHIN_MAX),
        })
    }

    /// The top line, if it was read where the reader is now.
    fn top_line_now(&self) -> Option<TopLine> {
        let y = self.body_viewport.as_ref()?.absolute_offset().y;
        self.top_line.filter(|top| (top.offset - y).abs() < 1.0)
    }

    pub(super) fn position_now(&self) -> Position {
        Position {
            fraction: self.reader_fraction(),
            place: self.place_now(),
        }
    }

    /// How far down the document the reader is, 0 to 1.
    pub(super) fn reader_fraction(&self) -> f32 {
        if self.rich_shown() {
            self.rich_fraction()
        } else {
            Self::scroll_fraction(self.body_viewport.as_ref())
        }
    }

    /// Content hash of block `idx`. A data file is one block, whatever it
    /// holds.
    pub(super) fn block_key(&self, idx: usize) -> u64 {
        match self.ast_identity.get(idx) {
            Some((_, key)) => *key,
            // The WYSIWYG document names its blocks itself.
            None if self.rich_shown() => self
                .ast
                .get(idx)
                .map_or(0, |(_, block)| crate::identity::content_key(block)),
            None => 0,
        }
    }

    /// The block `place` is in now: the one with its content nearest to its
    /// line, else the one at that line.
    fn block_of(&self, place: &Place) -> Option<usize> {
        let near = crate::ipc::lines::block_for_line(place.line, &self.block_lines)?;
        if self.block_key(near) == place.block {
            return Some(near);
        }
        let same = (0..self.ast.len().min(self.block_lines.len()))
            .filter(|idx| self.block_key(*idx) == place.block)
            .min_by_key(|idx| self.block_lines[*idx].abs_diff(place.line));
        Some(same.unwrap_or(near))
    }

    /// Puts the reader at `place` at once.
    pub(super) fn go_to_place(&mut self, place: Place) -> Task<Message> {
        let Some(idx) = self.block_of(&place) else {
            return Task::none();
        };
        // The surface's top line can be in the space over a heading: a
        // negative share. The view keeps it within that space.
        let least = if self.rich_shown() { f32::MIN } else { 0.0 };
        let spot = Spot::Part {
            row: place.row.map(|row| row as usize),
            within: place.within.clamp(least, WITHIN_MAX),
        };
        self.jump_to(idx, spot, Landing::Top)
    }

    /// Runs `change`, which lays the text out anew (another font size, line
    /// spacing, or width), and keeps the line being read at the top.
    pub(super) fn keeping_place(
        &mut self,
        change: impl FnOnce(&mut Self) -> Task<Message>,
    ) -> Task<Message> {
        // The surface keeps its top line itself.
        if self.rich_shown() {
            return change(self);
        }
        // A place already held is the one to keep: reading it anew after
        // every step would let it drift.
        let place = match self.smooth_scroll.jump() {
            None => self.place_now(),
            Some(_) => None,
        };
        let task = change(self);
        match place {
            Some(place) => Task::batch([task, self.go_to_place(place)]),
            None => task,
        }
    }

    /// A scroll came to rest. Inside a block that lays out rows on their
    /// own, the place needs the row, which only the page knows.
    pub(super) fn read_row_at_rest(&self) -> Task<Message> {
        if !self.reader_shows_document() || self.place_now().is_none_or(|p| p.row.is_some()) {
            return Task::none();
        }
        let block = self
            .virt_window
            .display_pos_at(self.body_offset())
            .and_then(|dpos| self.virt_window.display.get(dpos))
            .and_then(|idx| self.ast.get(*idx));
        if !block.is_some_and(|(_, block)| crate::render::lays_out_rows(block)) {
            return Task::none();
        }
        read_top_line(Message::ReaderTopLine)
    }

    // --- Search ----------------------------------------------------------------

    /// The find bar opens: matches count from the line being read.
    pub(super) fn search_from_here(&mut self) {
        if let Some(ed) = self.editor.as_ref() {
            self.search_from = Some((ed.cursor().position.line, 0));
            return;
        }
        if self.rich_shown() {
            self.search_from = self.rich_place().and_then(|place| {
                let block = self.block_of(&place)?;
                Some((block, place.row.unwrap_or(0) as usize))
            });
            return;
        }
        self.search_from = self
            .virt_window
            .display_pos_at(self.body_offset())
            .filter(|_| self.body_offset() > 0.0 && self.reader_shows_document())
            .and_then(|dpos| self.virt_window.display.get(dpos).copied())
            .map(|block| {
                let read = self.top_line_now().filter(|top| top.block == block);
                (block, read.and_then(|top| top.row).unwrap_or(0))
            });
    }

    /// The match a new search starts at: the first one from the line that
    /// was being read, else the document's first.
    pub(super) fn first_match(&self) -> usize {
        let Some((block, row)) = self.search_from else {
            return 0;
        };
        let Some(mut index) = self.matches.first_from(block) else {
            return 0;
        };
        if self.rich_shown() {
            index += match self.matches.get(index) {
                Some(found) if found.block == block => self.rich_hits_above(block, row),
                _ => 0,
            };
            return if index < self.matches.len() { index } else { 0 };
        }
        if self.editor.is_some() {
            return index;
        }
        while let Some(found) = self.matches.get(index).filter(|m| m.block == block) {
            let block = &self.ast[block].1;
            if row == 0 || crate::spot::row_of_hit(block, &self.query, found.in_block) >= row {
                return index;
            }
            index += 1;
        }
        if index < self.matches.len() {
            index
        } else {
            0
        }
    }

    /// The match a jump went to is no longer marked: the page stays where
    /// it is, and nothing is held.
    pub(super) fn release_match(&mut self) {
        let on_match = |jump: Jump| matches!(jump.spot, Spot::Match { .. });
        if self.smooth_scroll.jump().is_some_and(on_match) {
            self.end_slide();
        }
    }

    pub(super) fn scroll_to_current_match(&mut self) -> Task<Message> {
        let Some(found) = self.matches.get(self.match_idx) else {
            self.release_match();
            return Task::none();
        };
        if self.editor.is_some() {
            return self.source_show_match();
        }
        let Some((_, block)) = self.ast.get(found.block) else {
            return Task::none();
        };
        let spot = Spot::Match {
            row: crate::spot::row_of_hit(block, &self.query, found.in_block),
            mark: self.palette.match_current_bg,
        };
        self.jump_to(found.block, spot, Landing::Center)
    }
}

/// The keys of the callouts in `block` that are folded now; `toggled` holds
/// the ones flipped from how they start.
fn push_folded_callouts(block: &Block, toggled: &HashSet<BlockId>, out: &mut Vec<BlockId>) {
    match block {
        Block::Callout { blocks, fold, .. } => {
            let key = crate::render::callout_key(block);
            if fold.is_some_and(|fold| fold != toggled.contains(&key)) {
                out.push(key);
            }
            blocks
                .iter()
                .for_each(|b| push_folded_callouts(b, toggled, out));
        }
        Block::Blockquote(blocks) => blocks
            .iter()
            .for_each(|b| push_folded_callouts(b, toggled, out)),
        Block::List { items, .. } => items
            .iter()
            .flat_map(|item| &item.blocks)
            .for_each(|b| push_folded_callouts(b, toggled, out)),
        _ => {}
    }
}
