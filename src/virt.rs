//! Virtual-scroll machinery: cheap per-block height estimates, a measured-height
//! cache, the fold-aware display list, and the hysteresis window that decides
//! which blocks are actually rendered.
//!
//! Geometry contract shared with `render::render`: the body column lays out the
//! display-list blocks with `BLOCK_GAP_PX` spacing, so the top of display entry
//! `k` sits at `prefix[k]` px from the top of the body column. Spacer heights in
//! `VirtWindow::top_spacer`/`bottom_spacer` are derived from the same prefix
//! sums, which keeps scrollbar geometry stable while only a window of blocks is
//! materialized.

use crate::ast::{Block, BlockId, Inline, ListItem};
use std::cell::RefCell;
use std::collections::{BTreeMap, HashMap, HashSet};

const LINE_PX: f32 = 24.0;
/// Heading line (size x 1.3) plus the Notion space above it.
const HEADING_PX: [f32; 6] = [71.0, 58.0, 46.0, 42.0, 37.0, 35.0];
pub const BLOCK_GAP_PX: f32 = 8.0;
const CODE_LINE_PX: f32 = 20.0;
const TABLE_ROW_PX: f32 = 28.0;
const PARAGRAPH_CHARS_PER_LINE: f32 = 80.0;

/// Docs with at most this many fold-visible blocks render in full; above it
/// the window + spacers path engages. A document around the limit fills four
/// or five viewports, about what the window itself holds, so a lower limit
/// would save nothing.
pub const VIRT_MIN_BLOCKS: usize = 64;

/// [`block_air`] of a block with a frame.
pub const FRAMED_AIR: f32 = 4.0;

/// Extra space above and below a top-level block that has a frame or a line
/// of its own, on top of [`BLOCK_GAP_PX`]: boxes need more room between them
/// than lines of text do.
pub fn block_air(b: &Block) -> f32 {
    match b {
        Block::CodeBlock { .. }
        | Block::Table { .. }
        | Block::Diagram { .. }
        | Block::Image { .. }
        | Block::Embed { .. }
        | Block::Blockquote(_) => FRAMED_AIR,
        Block::Callout { kind, .. } if kind != "footnote" => FRAMED_AIR,
        Block::Rule => 12.0,
        _ => 0.0,
    }
}

pub fn estimate_height(b: &Block) -> f32 {
    2.0 * block_air(b) + estimate_content(b)
}

fn estimate_content(b: &Block) -> f32 {
    match b {
        Block::Heading { level, .. } => {
            // Headings are single-line in rmdv; ignore inline length.
            HEADING_PX[((*level as usize).saturating_sub(1)).min(5)]
        }
        Block::Paragraph(inlines) => paragraph_lines(inlines) * LINE_PX,
        Block::CodeBlock { code, .. } => (code.lines().count().max(1) as f32) * CODE_LINE_PX + 16.0,
        Block::Image { .. } => 240.0,
        Block::Diagram { .. } => 200.0,
        Block::Blockquote(blocks) => blocks.iter().map(estimate_height).sum::<f32>() + BLOCK_GAP_PX,
        Block::List { items, .. } => items.iter().map(estimate_item).sum::<f32>(),
        Block::Table { rows, .. } => (rows.len() as f32 + 1.0) * TABLE_ROW_PX,
        Block::Rule => 1.0,
        Block::Embed { note, .. } => {
            let blocks = note.iter().flat_map(|n| &n.blocks);
            LINE_PX + BLOCK_GAP_PX + blocks.map(estimate_height).sum::<f32>()
        }
        Block::Callout { blocks, fold, .. } => {
            let head = LINE_PX + BLOCK_GAP_PX;
            if *fold == Some(true) {
                head
            } else {
                head + blocks.iter().map(estimate_height).sum::<f32>()
            }
        }
    }
}

fn estimate_item(it: &ListItem) -> f32 {
    let inner: f32 = it.blocks.iter().map(estimate_height).sum();
    inner.max(LINE_PX)
}

fn paragraph_lines(inlines: &[Inline]) -> f32 {
    let chars: f32 = inlines.iter().map(inline_chars).sum();
    (chars / PARAGRAPH_CHARS_PER_LINE).ceil().max(1.0)
}

pub(crate) fn inline_chars(i: &Inline) -> f32 {
    match i {
        Inline::Text(s) | Inline::Code(s) | Inline::Math { text: s, .. } => {
            s.chars().count() as f32
        }
        Inline::Emph(c)
        | Inline::Strong(c)
        | Inline::Strike(c)
        | Inline::Highlight(c)
        | Inline::Tag { children: c, .. } => c.iter().map(inline_chars).sum(),
        Inline::Image { .. } => 0.0,
        Inline::Link { children, .. } => children.iter().map(inline_chars).sum(),
    }
}

/// Block ids are content hashes already, so they need no hashing of their
/// own: a window rebuild looks up every block of the document.
#[derive(Default, Clone)]
struct IdHasher(u64);

impl std::hash::Hasher for IdHasher {
    fn finish(&self) -> u64 {
        self.0
    }
    fn write(&mut self, bytes: &[u8]) {
        for b in bytes {
            self.0 = self.0.rotate_left(8) ^ u64::from(*b);
        }
    }
    fn write_u64(&mut self, id: u64) {
        // Small sequential ids spread over the table's control bits too.
        self.0 = id.wrapping_mul(0x9E37_79B9_7F4A_7C15).rotate_left(26);
    }
}

type HeightMap = HashMap<BlockId, f32, std::hash::BuildHasherDefault<IdHasher>>;

#[derive(Default, Clone)]
pub struct HeightCache {
    measured: HeightMap,
    /// Estimates made so far. A window rebuild asks for every block of the
    /// document, and an estimate walks the block's whole text.
    estimated: RefCell<HeightMap>,
}

/// The immutable, estimate-based shape of a document. Large previews build
/// this on their blocking worker and transfer the vectors into the UI state;
/// viewport changes then only re-window the existing shape.
#[derive(Clone, Debug, Default)]
pub struct VirtShape {
    pub display: Vec<usize>,
    pub prefix: Vec<f32>,
}

impl HeightCache {
    pub fn get(&self, id: BlockId, b: &Block) -> f32 {
        self.measured.get(&id).copied().unwrap_or_else(|| {
            *self
                .estimated
                .borrow_mut()
                .entry(id)
                .or_insert_with(|| estimate_height(b))
        })
    }

    /// Whether this block has a layout measurement for the current viewport
    /// shape. Callers use this to avoid redispatching identical measurement
    /// operations while the scroll viewport is stable.
    pub fn is_measured(&self, id: BlockId) -> bool {
        self.measured.contains_key(&id)
    }

    pub fn set_measured(&mut self, id: BlockId, h: f32) {
        self.measured.insert(id, h);
    }

    pub fn remove(&mut self, id: BlockId) {
        self.measured.remove(&id);
        self.estimated.get_mut().remove(&id);
    }

    pub fn retain(&mut self, ids: &HashSet<BlockId>) {
        self.measured.retain(|k, _| ids.contains(k));
        self.estimated.get_mut().retain(|k, _| ids.contains(k));
    }

    /// Forget what was laid out at another width or font size. Estimates
    /// depend on neither, and making them again walks the whole document:
    /// too slow for every frame of a window resize.
    pub fn forget_measured(&mut self) {
        self.measured.clear();
    }

    pub fn clear(&mut self) {
        self.measured.clear();
        self.estimated.get_mut().clear();
    }
}

/// Indices into `blocks` of every block that is actually rendered given the
/// current fold state. Mirrors the historical fold-skip loop in
/// `render::render`: a folded heading stays visible (it carries the chevron)
/// but hides everything after it until a heading of level <= its own.
pub fn display_list(blocks: &[(BlockId, Block)], folded: &HashSet<BlockId>) -> Vec<usize> {
    let mut out = Vec::with_capacity(blocks.len());
    let mut fold_until: Option<u8> = None;
    for (i, (id, b)) in blocks.iter().enumerate() {
        if let Block::Heading { level, .. } = b {
            let lvl = *level as u8;
            if let Some(thresh) = fold_until {
                if lvl > thresh {
                    continue;
                }
                fold_until = None;
            }
            out.push(i);
            if folded.contains(id) {
                fold_until = Some(lvl);
            }
            continue;
        }
        if fold_until.is_some() {
            continue;
        }
        out.push(i);
    }
    out
}

/// `prefix[k]` = y of the top of display entry `k` relative to the body column
/// top; `prefix[display.len()]` = total tracked height (including one trailing
/// gap, see `VirtWindow::total_height`).
fn prefix_sums(blocks: &[(BlockId, Block)], display: &[usize], cache: &HeightCache) -> Vec<f32> {
    let mut prefix = Vec::with_capacity(display.len() + 1);
    let mut y = 0.0f32;
    prefix.push(0.0);
    for &i in display {
        let (id, b) = &blocks[i];
        y += cache.get(*id, b) + BLOCK_GAP_PX;
        prefix.push(y);
    }
    prefix
}

/// The state behind windowed rendering. Rebuilt in `App::update` (never in
/// `view`) whenever the document, folds, heights, or scroll band change;
/// `render::render` only reads it.
#[derive(Default, Clone)]
pub struct VirtWindow {
    /// Fold-visible block indices into the AST.
    pub display: Vec<usize>,
    /// Cumulative y positions over `display`; len = display.len() + 1.
    pub prefix: Vec<f32>,
    /// Rendered slice of `display`: `[range.0, range.1)`.
    pub range: (usize, usize),
    /// Scroll band (body-relative px) within which `range` stays valid.
    /// Offsets outside it trigger a rebuild (hysteresis: the rendered window
    /// is padded well past the band so fast scrolling never outruns content).
    pub band: (f32, f32),
    /// False = doc small enough to render fully (range covers all of display).
    pub active: bool,
    /// Sparse measured-height corrections layered over the worker-built
    /// estimate prefix. Keeping only measured entries avoids rebuilding or
    /// reallocating an O(all-blocks) prefix on every viewport measurement.
    adjustments: BTreeMap<usize, f32>,
}

impl VirtWindow {
    /// Recompute display list, prefix sums, and the rendered window around
    /// `offset_y` (body-relative px of the viewport top).
    pub fn rebuild(
        &mut self,
        blocks: &[(BlockId, Block)],
        folded: &HashSet<BlockId>,
        cache: &HeightCache,
        offset_y: f32,
        viewport_h: f32,
    ) {
        self.display = display_list(blocks, folded);
        self.prefix = prefix_sums(blocks, &self.display, cache);
        self.adjustments.clear();
        self.rebuild_at_current_shape(offset_y, viewport_h);
    }

    /// Build an immutable shape from a complete block list. Callers that own a
    /// large preview should run this on a blocking worker before accepting it
    /// on the Iced update thread.
    pub fn shape(
        blocks: &[(BlockId, Block)],
        folded: &HashSet<BlockId>,
        cache: &HeightCache,
    ) -> VirtShape {
        let display = display_list(blocks, folded);
        let prefix = prefix_sums(blocks, &display, cache);
        VirtShape { display, prefix }
    }

    /// Install a worker-built shape and compute only the bounded viewport
    /// range. The vectors are moved into this window; no all-block scan occurs
    /// on the update thread.
    pub fn install_shape(&mut self, shape: VirtShape, offset_y: f32, viewport_h: f32) {
        self.display = shape.display;
        self.prefix = shape.prefix;
        self.adjustments.clear();
        self.rebuild_at_current_shape(offset_y, viewport_h);
    }

    pub fn install_shape_arc(
        &mut self,
        shape: std::sync::Arc<VirtShape>,
        offset_y: f32,
        viewport_h: f32,
    ) {
        match std::sync::Arc::try_unwrap(shape) {
            Ok(shape) => self.install_shape(shape, offset_y, viewport_h),
            Err(shape) => self.install_shape((*shape).clone(), offset_y, viewport_h),
        }
    }

    /// Apply one measured display-entry height without rebuilding the complete
    /// prefix. The sparse delta is folded into prefix queries as needed.
    pub fn apply_height_delta(&mut self, dpos: usize, delta: f32) {
        if delta.abs() <= f32::EPSILON {
            return;
        }
        let entry = self.adjustments.entry(dpos).or_insert(0.0);
        *entry += delta;
        if entry.abs() <= 0.001 {
            self.adjustments.remove(&dpos);
        }
    }

    pub fn clear_height_adjustments(&mut self) {
        self.adjustments.clear();
    }

    fn adjustment_before(&self, index: usize) -> f32 {
        self.adjustments
            .range(..index)
            .map(|(_, delta)| *delta)
            .sum()
    }

    /// Prefix position including sparse measured corrections.
    pub fn prefix_at(&self, index: usize) -> f32 {
        self.prefix
            .get(index)
            .copied()
            .unwrap_or_else(|| self.prefix.last().copied().unwrap_or(0.0))
            + self.adjustment_before(index)
    }

    /// True when `offset_y` (body-relative px) left the band the current
    /// window was built for.
    pub fn needs_rebuild(&self, offset_y: f32) -> bool {
        self.active && (offset_y < self.band.0 || offset_y > self.band.1)
    }

    /// Position of AST block `ast_idx` in the display list (None if hidden
    /// under a fold). `display` is ascending, so binary search.
    pub fn display_pos(&self, ast_idx: usize) -> Option<usize> {
        self.display.binary_search(&ast_idx).ok()
    }

    /// Estimated y of the top of display entry `dpos`, body-relative.
    pub fn block_top(&self, dpos: usize) -> f32 {
        self.prefix_at(dpos)
    }

    /// Estimated height of display entry `dpos` (without trailing gap).
    pub fn block_height(&self, dpos: usize) -> f32 {
        if dpos >= self.display.len() {
            return 0.0;
        }
        (self.prefix_at(dpos + 1) - self.prefix_at(dpos) - BLOCK_GAP_PX).max(0.0)
    }

    /// Estimated total body-column height (matches a full render's height:
    /// every block plus a gap between consecutive ones, no trailing gap).
    pub fn total_height(&self) -> f32 {
        (self.prefix_at(self.display.len()) - BLOCK_GAP_PX).max(0.0)
    }

    /// Height of the spacer standing in for blocks above the window. None when
    /// the window starts at the top. Sized so that with the column's own gap
    /// after the spacer, the first rendered block lands exactly at
    /// `prefix[range.0]`.
    pub fn top_spacer(&self) -> Option<f32> {
        if !self.active || self.range.0 == 0 {
            return None;
        }
        Some((self.prefix_at(self.range.0) - BLOCK_GAP_PX).max(0.0))
    }

    /// Height of the spacer standing in for blocks below the window. None when
    /// the window reaches the end.
    pub fn bottom_spacer(&self) -> Option<f32> {
        if !self.active || self.range.1 >= self.display.len() {
            return None;
        }
        let tail = self.prefix_at(self.display.len()) - self.prefix_at(self.range.1);
        Some((tail - BLOCK_GAP_PX).max(0.0))
    }

    /// Rebuild the window centered on AST block `ast_idx` (used by goto/search
    /// jumps so the target is materialized before the precise scroll op runs).
    /// Folds may have changed (callers unfold targets first), so the display
    /// list is refreshed before locating the target.
    pub fn rebuild_around(
        &mut self,
        blocks: &[(BlockId, Block)],
        folded: &HashSet<BlockId>,
        cache: &HeightCache,
        ast_idx: usize,
        viewport_h: f32,
    ) {
        self.display = display_list(blocks, folded);
        self.prefix = prefix_sums(blocks, &self.display, cache);
        self.adjustments.clear();
        let dpos = self.display.binary_search(&ast_idx).unwrap_or_else(|i| i);
        let offset = self.block_top(dpos) - viewport_h.max(400.0) * 0.38;
        self.rebuild_at_current_shape(offset.max(0.0), viewport_h);
    }

    /// Re-window over the already-computed display/prefix.
    fn rebuild_at_current_shape(&mut self, offset_y: f32, viewport_h: f32) {
        self.active = self.display.len() > VIRT_MIN_BLOCKS;
        if !self.active {
            self.range = (0, self.display.len());
            self.band = (f32::NEG_INFINITY, f32::INFINITY);
            return;
        }
        let vh = viewport_h.max(400.0);
        let pad = pad_px(vh);
        let offset_y = offset_y.clamp(0.0, self.total_height());
        let lo = offset_y - pad;
        let hi = offset_y + vh + pad;
        let start = partition_point(self.display.len(), |index| self.prefix_at(index + 1) < lo);
        let end = partition_point(self.display.len(), |index| self.prefix_at(index) <= hi);
        self.range = (
            start.min(self.display.len()),
            end.max(start).min(self.display.len()),
        );
        self.band = (offset_y - pad * 0.5, offset_y + pad * 0.5);
    }

    /// Re-window an already-installed shape without rebuilding its display or
    /// prefix vectors. This is the preview path used for scroll/resize events.
    pub fn rebuild_at_current_shape_for_preview(&mut self, offset_y: f32, viewport_h: f32) {
        self.rebuild_at_current_shape(offset_y, viewport_h);
    }

    /// Display entry whose span contains `offset_y` (body-relative px).
    pub fn display_pos_at(&self, offset_y: f32) -> Option<usize> {
        if self.display.is_empty() {
            return None;
        }
        let k = partition_point(self.display.len(), |index| {
            self.prefix_at(index + 1) <= offset_y
        });
        Some(k.min(self.display.len() - 1))
    }
}

fn partition_point(len: usize, mut predicate: impl FnMut(usize) -> bool) -> usize {
    let mut lo = 0;
    let mut hi = len;
    while lo < hi {
        let mid = lo + (hi - lo) / 2;
        if predicate(mid) {
            lo = mid + 1;
        } else {
            hi = mid;
        }
    }
    lo
}

fn pad_px(viewport_h: f32) -> f32 {
    (viewport_h * 1.5).max(1200.0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ast::Block;

    fn para(chars: usize) -> Block {
        Block::Paragraph(vec![Inline::Text("x".repeat(chars))])
    }

    fn make_paragraphs(n: u64) -> Vec<(BlockId, Block)> {
        (0..n).map(|i| (BlockId(i), para(80))).collect()
    }

    fn heading(level: u8) -> Block {
        Block::Heading {
            level,
            id: String::new(),
            inlines: vec![Inline::Text("h".into())],
        }
    }

    #[test]
    fn display_list_without_folds_is_identity() {
        let blocks = make_paragraphs(5);
        let d = display_list(&blocks, &HashSet::new());
        assert_eq!(d, vec![0, 1, 2, 3, 4]);
    }

    #[test]
    fn display_list_hides_folded_section_but_keeps_heading() {
        // h1, p, h2, p, h1, p — folding the h2 hides only its paragraph.
        let blocks: Vec<(BlockId, Block)> = vec![
            (BlockId(0), heading(1)),
            (BlockId(1), para(10)),
            (BlockId(2), heading(2)),
            (BlockId(3), para(10)),
            (BlockId(4), heading(1)),
            (BlockId(5), para(10)),
        ];
        let mut folded = HashSet::new();
        folded.insert(BlockId(2));
        let d = display_list(&blocks, &folded);
        assert_eq!(d, vec![0, 1, 2, 4, 5]);
    }

    #[test]
    fn display_list_nested_folds() {
        // Folding an h1 hides nested h2 + content until the next h1.
        let blocks: Vec<(BlockId, Block)> = vec![
            (BlockId(0), heading(1)),
            (BlockId(1), para(10)),
            (BlockId(2), heading(2)),
            (BlockId(3), para(10)),
            (BlockId(4), heading(1)),
        ];
        let mut folded = HashSet::new();
        folded.insert(BlockId(0));
        let d = display_list(&blocks, &folded);
        assert_eq!(d, vec![0, 4]);
    }

    #[test]
    fn small_doc_is_inactive_and_renders_fully() {
        let blocks = make_paragraphs(10);
        let mut w = VirtWindow::default();
        w.rebuild(
            &blocks,
            &HashSet::new(),
            &HeightCache::default(),
            0.0,
            800.0,
        );
        assert!(!w.active);
        assert_eq!(w.range, (0, 10));
        assert_eq!(w.top_spacer(), None);
        assert_eq!(w.bottom_spacer(), None);
        assert!(!w.needs_rebuild(1_000_000.0));
    }

    #[test]
    fn big_doc_windows_and_spacers_cover_the_rest() {
        let blocks = make_paragraphs(1000);
        let mut w = VirtWindow::default();
        let cache = HeightCache::default();
        w.rebuild(&blocks, &HashSet::new(), &cache, 20_000.0, 800.0);
        assert!(w.active);
        let (s, e) = w.range;
        assert!(s > 0, "window must not start at the top");
        assert!(e < 1000, "window must not reach the end");
        assert!(e > s);
        // Spacer + gap accounting: first rendered block top == prefix[s].
        let top = w.top_spacer().unwrap();
        assert!((top + BLOCK_GAP_PX - w.prefix[s]).abs() < 0.01);
        // Total height = spacers + windowed blocks + gaps.
        let windowed: f32 = w.prefix[e] - w.prefix[s];
        let bottom = w.bottom_spacer().unwrap();
        let assembled = top + BLOCK_GAP_PX + windowed + bottom;
        assert!((assembled - (w.prefix[1000] - BLOCK_GAP_PX)).abs() < 0.5);
    }

    #[test]
    fn window_covers_viewport_plus_padding() {
        let blocks = make_paragraphs(1000);
        let mut w = VirtWindow::default();
        let cache = HeightCache::default();
        let offset = 20_000.0;
        let vh = 800.0;
        w.rebuild(&blocks, &HashSet::new(), &cache, offset, vh);
        let (s, e) = w.range;
        assert!(w.prefix[s] <= offset, "window starts above the viewport");
        assert!(w.prefix[e] >= offset + vh, "window ends below the viewport");
        // Hysteresis: stays valid within the band, rebuilds outside it.
        assert!(!w.needs_rebuild(offset));
        assert!(!w.needs_rebuild(offset + 100.0));
        assert!(w.needs_rebuild(offset + 100_000.0));
        assert!(w.needs_rebuild(0.0));
    }

    #[test]
    fn offset_past_end_clamps() {
        let blocks = make_paragraphs(1000);
        let mut w = VirtWindow::default();
        w.rebuild(
            &blocks,
            &HashSet::new(),
            &HeightCache::default(),
            10_000_000.0,
            800.0,
        );
        let (s, e) = w.range;
        assert!(s < e, "clamped window must still render the tail");
        assert_eq!(e, 1000);
    }

    #[test]
    fn measured_heights_shift_prefix() {
        let blocks = make_paragraphs(300);
        let mut cache = HeightCache::default();
        cache.set_measured(BlockId(0), 500.0);
        let mut w = VirtWindow::default();
        w.rebuild(&blocks, &HashSet::new(), &cache, 0.0, 800.0);
        assert_eq!(w.prefix[1], 500.0 + BLOCK_GAP_PX);
    }

    #[test]
    fn rebuild_around_materializes_target() {
        let blocks = make_paragraphs(2000);
        let mut w = VirtWindow::default();
        let cache = HeightCache::default();
        let folded = HashSet::new();
        w.rebuild(&blocks, &folded, &cache, 0.0, 800.0);
        w.rebuild_around(&blocks, &folded, &cache, 1500, 800.0);
        let dpos = w.display_pos(1500).unwrap();
        let (s, e) = w.range;
        assert!(s <= dpos && dpos < e, "target must be inside the window");
    }

    #[test]
    fn display_pos_at_maps_offsets_to_entries() {
        let blocks = make_paragraphs(100);
        let mut w = VirtWindow::default();
        let cache = HeightCache::default();
        w.rebuild(&blocks, &HashSet::new(), &cache, 0.0, 800.0);
        assert_eq!(w.display_pos_at(0.0), Some(0));
        let top_of_5 = w.prefix[5];
        assert_eq!(w.display_pos_at(top_of_5 + 1.0), Some(5));
        assert_eq!(w.display_pos_at(1e9), Some(99));
    }

    #[test]
    fn estimated_heights_per_block_kind() {
        let h = estimate_height(&heading(1));
        assert_eq!(h, HEADING_PX[0]);
        assert_eq!(estimate_height(&para(160)), 2.0 * LINE_PX);
        assert_eq!(estimate_height(&Block::Rule), 1.0 + 2.0 * 12.0);
    }

    #[test]
    fn block_gap_and_line_estimate_follow_notion_rhythm() {
        // Notion text blocks: 3 px padding + 1 px margin on each side.
        assert_eq!(BLOCK_GAP_PX, 8.0);
        // 16 px body at line height 1.5.
        assert_eq!(LINE_PX, 24.0);
    }
}
