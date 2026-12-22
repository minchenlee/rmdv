//! Scroll, height-measurement, and window-mode tasks issued from update.

use super::*;

pub(super) fn edge_scroll(
    id: iced::widget::Id,
    viewport: Option<&iced::widget::scrollable::Viewport>,
    cursor: usize,
    total: usize,
    row_h: f32,
) -> Task<Message> {
    // List inside scrollable has small top/bottom padding (~6-8px each). Pad cur_bot
    // so the bottom edge of the *last* row is fully revealed instead of clipped.
    const PAD: f32 = 8.0;
    let Some(v) = viewport else {
        if total <= 1 {
            return Task::none();
        }
        let y = (cursor as f32 / (total - 1) as f32).clamp(0.0, 1.0);
        return iced::widget::operation::snap_to(
            id,
            iced::widget::scrollable::RelativeOffset { x: 0.0, y },
        );
    };
    let cur_top = cursor as f32 * row_h;
    let cur_bot = cur_top + row_h + PAD;
    let off = v.absolute_offset();
    let view_top = off.y;
    let view_h = v.bounds().height;
    let view_bot = view_top + view_h;
    let new_y = if cur_top < view_top {
        cur_top
    } else if cur_bot > view_bot {
        cur_bot - view_h
    } else {
        return Task::none();
    };
    iced::widget::operation::scroll_to(
        id,
        iced::widget::scrollable::AbsoluteOffset {
            x: 0.0,
            y: new_y.max(0.0),
        },
    )
}

/// Measure the reader as it is laid out now; see [`Message::ReaderLaidOut`].
pub(super) fn measure_reader(body_id: iced::widget::Id) -> Task<Message> {
    struct MeasureReader {
        body_id: iced::widget::Id,
        layout: Option<ReaderLayout>,
    }

    impl iced::advanced::widget::Operation<Message> for MeasureReader {
        fn traverse(
            &mut self,
            operate: &mut dyn FnMut(&mut dyn iced::advanced::widget::Operation<Message>),
        ) {
            operate(self);
        }

        fn scrollable(
            &mut self,
            id: Option<&iced::widget::Id>,
            bounds: iced::Rectangle,
            content_bounds: iced::Rectangle,
            translation: iced::Vector,
            _state: &mut dyn iced::advanced::widget::operation::Scrollable,
        ) {
            if id == Some(&self.body_id) {
                self.layout = Some(ReaderLayout {
                    view: bounds.size(),
                    content: content_bounds.size(),
                    offset: translation.y,
                });
            }
        }

        fn finish(&self) -> iced::advanced::widget::operation::Outcome<Message> {
            self.layout
                .map_or(iced::advanced::widget::operation::Outcome::None, |layout| {
                    iced::advanced::widget::operation::Outcome::Some(Message::ReaderLaidOut(layout))
                })
        }
    }

    iced::advanced::widget::operate(MeasureReader {
        body_id,
        layout: None,
    })
}

/// Where a jump puts its target.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Landing {
    /// At the top of the reader: headings and link targets.
    Top,
    /// Slightly above center, so the context around a match shows.
    Center,
}

/// What a jump goes to inside its block.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Spot {
    /// The block itself.
    Start,
    /// One line of its text.
    Line(crate::spot::TextLine),
    /// The current search match, drawn over `mark`, in row `row` when the
    /// block lays out its rows on their own.
    Match { row: usize, mark: iced::Color },
    /// A remembered place: this share of the block's height, or of a row's.
    /// The reader is put there without a slide.
    Part { row: Option<usize>, within: f32 },
}

/// The block a jump goes to, and where it lands.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Jump {
    pub(super) block: crate::ast::BlockId,
    pub(super) spot: Spot,
    pub(super) landing: Landing,
}

/// Space kept above a line that lands at the top from inside a block.
const LINE_MARGIN: f32 = 8.0;

/// Scroll the body to a jump's target, using real laid-out widget bounds
/// (not height estimates).
pub(super) fn scroll_to_jump(jump: Jump) -> Task<Message> {
    locate_jump(jump, |jump, y, _| Message::GlideBodyTo(y, jump))
}

/// Measures how far a jump still has to go. Rows of a long block are laid
/// out as the reader nears them, and images load, which moves the target.
pub(super) fn aim_jump(jump: Jump) -> Task<Message> {
    locate_jump(jump, |jump, y, offset| Message::JumpAimed(jump, y - offset))
}

/// Finds a jump's target and hands `found` the jump, the body offset that
/// lands it, and the current body offset.
fn locate_jump(jump: Jump, found: fn(Jump, f32, f32) -> Message) -> Task<Message> {
    use crate::row_window::{RowStart, RowsWanted};
    use crate::select_scope::{BlockIndex, TextState};
    use iced::advanced::widget::operation::Outcome;

    struct Locate {
        jump: Jump,
        found: fn(Jump, f32, f32) -> Message,
        target_id: iced::widget::Id,
        /// Content top, view height, and scroll offset of the body.
        body: Option<(f32, f32, f32)>,
        /// The target block's bounds, once reached.
        block: Option<iced::Rectangle>,
        inside: bool,
        /// The row being visited, in a block that lays out rows.
        row: Option<usize>,
        /// Texts visited in that row, or in the block.
        texts: usize,
        /// Top and bottom of the spot; `exact` once it is certain.
        spot: Option<(f32, f32)>,
        exact: bool,
    }

    impl Locate {
        fn wanted_row(&self) -> Option<usize> {
            match self.jump.spot {
                Spot::Start => None,
                Spot::Line(at) => Some(at.row),
                Spot::Match { row, .. } => Some(row),
                Spot::Part { row, .. } => row,
            }
        }

        fn visit_text(&mut self, bounds: iced::Rectangle, text: &TextState) {
            let index = self.texts;
            self.texts += 1;
            if self.exact || self.row.is_some_and(|row| Some(row) != self.wanted_row()) {
                return;
            }
            let drawn = |(top, bottom): (f32, f32)| (bounds.y + top, bounds.y + bottom);
            match self.jump.spot {
                Spot::Line(at) => {
                    let (wanted, line) = match self.row {
                        Some(_) => (at.row_text, at.row_line),
                        None => (at.text, at.line),
                    };
                    // A text that is not drawn (a folded callout's) leaves
                    // the last one before it.
                    if index <= wanted {
                        self.spot = Some(drawn(text.line_extent(line)));
                        self.exact = index == wanted;
                    }
                }
                Spot::Match { mark, .. } => {
                    let mark = iced::Background::Color(mark);
                    let is_match =
                        |highlight: iced::advanced::text::Highlight| highlight.background == mark;
                    let extent = text.span_extent(|span| span.highlight.is_some_and(is_match));
                    if let Some(extent) = extent {
                        self.spot = Some(drawn(extent));
                        self.exact = true;
                    }
                }
                Spot::Start | Spot::Part { .. } => {}
            }
        }
    }

    impl iced::advanced::widget::Operation<Message> for Locate {
        fn traverse(
            &mut self,
            operate: &mut dyn FnMut(&mut dyn iced::advanced::widget::Operation<Message>),
        ) {
            operate(self);
        }

        fn scrollable(
            &mut self,
            id: Option<&iced::widget::Id>,
            bounds: iced::Rectangle,
            content_bounds: iced::Rectangle,
            translation: iced::Vector,
            _state: &mut dyn iced::advanced::widget::operation::Scrollable,
        ) {
            if id == Some(&App::scroll_id()) {
                self.body = Some((content_bounds.y, bounds.height, translation.y));
            }
        }

        fn container(&mut self, id: Option<&iced::widget::Id>, bounds: iced::Rectangle) {
            if self.body.is_some() && id == Some(&self.target_id) {
                self.block = Some(bounds);
                self.inside = true;
            }
        }

        fn custom(
            &mut self,
            _id: Option<&iced::widget::Id>,
            bounds: iced::Rectangle,
            state: &mut dyn std::any::Any,
        ) {
            if state.is::<BlockIndex>() {
                // A long data file marks its one block inside the anchor.
                self.inside &= self.block.is_some_and(|block| {
                    bounds.y >= block.y && bounds.y + bounds.height <= block.y + block.height
                });
            }
            if !self.inside {
                return;
            }
            if let Some(ask) = state.downcast_mut::<RowsWanted>() {
                ask.wanted = self.wanted_row().map(|row| row..row + 1);
            } else if let Some(RowStart(row)) = state.downcast_ref::<RowStart>() {
                self.row = Some(*row);
                self.texts = 0;
                if self.wanted_row() == Some(*row) {
                    self.spot = Some((bounds.y, bounds.y + bounds.height));
                    self.exact = matches!(self.jump.spot, Spot::Part { .. });
                }
            } else if let Some(text) = state.downcast_ref::<TextState>() {
                self.visit_text(bounds, text);
            }
        }

        fn finish(&self) -> Outcome<Message> {
            let (Some((content_top, view_h, offset)), Some(block)) = (self.body, self.block) else {
                return Outcome::None;
            };
            let whole = (block.y, block.y + block.height);
            let y = match (self.jump.spot, self.jump.landing) {
                (Spot::Part { within, .. }, _) => match self.spot {
                    Some((top, bottom)) => top + (bottom - top) * within,
                    None => block.y + (block.height + crate::virt::BLOCK_GAP_PX) * within,
                },
                (_, Landing::Top) => match self.spot {
                    // Never above the block: its first line lands as it does.
                    Some((top, _)) => (top - LINE_MARGIN).max(block.y),
                    None => block.y,
                },
                (_, Landing::Center) => {
                    let (top, bottom) = self.spot.unwrap_or(whole);
                    (top + bottom) * 0.5 - view_h * 0.38
                }
            };
            let y = (y - content_top).max(0.0);
            Outcome::Some((self.found)(self.jump, y, offset))
        }
    }

    iced::advanced::widget::operate(Locate {
        jump,
        found,
        target_id: crate::render::block_anchor_id(jump.block),
        body: None,
        block: None,
        inside: false,
        row: None,
        texts: 0,
        spot: None,
        exact: false,
    })
}

/// What the reader draws at its top line.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TopLine {
    /// The block, by its index in the document.
    pub(super) block: usize,
    /// The row there, and how far into it the top line is, in a block that
    /// lays out its rows on their own.
    pub(super) row: Option<(usize, f32)>,
    /// The first text line that shows: which text of the row (of the block,
    /// without rows), and which line of that text.
    pub(super) text: usize,
    pub(super) line: usize,
    /// The body offset it was read at.
    pub(super) offset: f32,
}

/// Reads the reader's top line off the page and hands it to `found`; `None`
/// when no text shows.
pub(super) fn read_top_line(
    found: impl Fn(Option<TopLine>) -> Message + Send + 'static,
) -> Task<Message> {
    use crate::row_window::RowStart;
    use crate::select_scope::{BlockIndex, TextState};

    /// A line that shows less than this is taken as scrolled past. A jump
    /// leaves its margin above the line it went to.
    const SLIVER: f32 = LINE_MARGIN + 1.0;

    struct Read<F> {
        found: F,
        /// The view's top in content coordinates, and the body offset.
        view: Option<(f32, f32)>,
        block: Option<usize>,
        row: Option<usize>,
        row_at_top: Option<(usize, usize, f32)>,
        texts: usize,
        top: Option<TopLine>,
    }

    impl<F: Fn(Option<TopLine>) -> Message + Send> iced::advanced::widget::Operation<Message>
        for Read<F>
    {
        fn traverse(
            &mut self,
            operate: &mut dyn FnMut(&mut dyn iced::advanced::widget::Operation<Message>),
        ) {
            if self.top.is_none() {
                operate(self);
            }
        }

        fn scrollable(
            &mut self,
            id: Option<&iced::widget::Id>,
            bounds: iced::Rectangle,
            _content_bounds: iced::Rectangle,
            translation: iced::Vector,
            _state: &mut dyn iced::advanced::widget::operation::Scrollable,
        ) {
            if id == Some(&App::scroll_id()) {
                self.view = Some((bounds.y + translation.y, translation.y));
            }
        }

        fn custom(
            &mut self,
            _id: Option<&iced::widget::Id>,
            bounds: iced::Rectangle,
            state: &mut dyn std::any::Any,
        ) {
            let Some((view_top, offset)) = self.view.filter(|_| self.top.is_none()) else {
                return;
            };
            if let Some(BlockIndex(index)) = state.downcast_ref::<BlockIndex>() {
                self.block = Some(*index);
                self.row = None;
                self.texts = 0;
            } else if let Some(RowStart(row)) = state.downcast_ref::<RowStart>() {
                self.row = Some(*row);
                self.texts = 0;
                if let Some(block) = self.block.filter(|_| bounds.y <= view_top) {
                    let within = (view_top - bounds.y) / bounds.height.max(1.0);
                    self.row_at_top = Some((block, *row, within));
                }
            } else if let Some(text) = state.downcast_ref::<TextState>() {
                let index = self.texts;
                self.texts += 1;
                let Some(block) = self.block else {
                    return;
                };
                if bounds.y + bounds.height <= view_top + SLIVER {
                    return;
                }
                let lines = text.end().line;
                let shows = |line: &usize| bounds.y + text.line_extent(*line).1 > view_top + SLIVER;
                let line = (0..=lines).find(shows).unwrap_or(lines);
                let row = self.row.map(|row| match self.row_at_top {
                    Some((b, at_top, within)) if (b, at_top) == (block, row) => (row, within),
                    _ => (row, 0.0),
                });
                self.top = Some(TopLine {
                    block,
                    row,
                    text: index,
                    line,
                    offset,
                });
            }
        }

        fn finish(&self) -> iced::advanced::widget::operation::Outcome<Message> {
            iced::advanced::widget::operation::Outcome::Some((self.found)(self.top))
        }
    }

    iced::advanced::widget::operate(Read {
        found,
        view: None,
        block: None,
        row: None,
        row_at_top: None,
        texts: 0,
        top: None,
    })
}

/// Harvest real laid-out heights for the given anchored block containers.
/// Feeds the virt-window `HeightCache` so prefix estimates converge.
pub(super) fn measure_block_heights(
    targets: HashMap<iced::widget::Id, crate::ast::BlockId>,
    at_offset: f32,
) -> Task<Message> {
    struct MeasureHeights {
        targets: HashMap<iced::widget::Id, crate::ast::BlockId>,
        at_offset: f32,
        out: Vec<(crate::ast::BlockId, f32)>,
    }

    impl iced::advanced::widget::Operation<Message> for MeasureHeights {
        fn traverse(
            &mut self,
            operate: &mut dyn FnMut(&mut dyn iced::advanced::widget::Operation<Message>),
        ) {
            operate(self);
        }

        fn container(&mut self, id: Option<&iced::widget::Id>, bounds: iced::Rectangle) {
            if let Some(bid) = id.and_then(|i| self.targets.get(i)) {
                self.out.push((*bid, bounds.height));
            }
        }

        fn finish(&self) -> iced::advanced::widget::operation::Outcome<Message> {
            if self.out.is_empty() {
                iced::advanced::widget::operation::Outcome::None
            } else {
                iced::advanced::widget::operation::Outcome::Some(Message::BlockHeightsMeasured(
                    self.out.clone(),
                    self.at_offset,
                ))
            }
        }
    }

    if targets.is_empty() {
        return Task::none();
    }
    iced::advanced::widget::operate(MeasureHeights {
        targets,
        at_offset,
        out: Vec::new(),
    })
}

/// Preview-owned counterpart to `measure_block_heights`. The widget operation
/// is identical, but carries the selected path and preview generation so the
/// update handler can reject a result after navigation changed the panel.
pub(super) fn measure_full_mindmap_preview_block_heights(
    path: PathBuf,
    namespace: u64,
    identity: u64,
    generation: u64,
    targets: HashMap<iced::widget::Id, crate::ast::BlockId>,
    at_offset: f32,
) -> Task<Message> {
    struct MeasurePreviewHeights {
        path: PathBuf,
        namespace: u64,
        identity: u64,
        generation: u64,
        targets: HashMap<iced::widget::Id, crate::ast::BlockId>,
        at_offset: f32,
        out: Vec<(crate::ast::BlockId, f32)>,
    }

    impl iced::advanced::widget::Operation<Message> for MeasurePreviewHeights {
        fn traverse(
            &mut self,
            operate: &mut dyn FnMut(&mut dyn iced::advanced::widget::Operation<Message>),
        ) {
            operate(self);
        }

        fn container(&mut self, id: Option<&iced::widget::Id>, bounds: iced::Rectangle) {
            if let Some(block_id) = id.and_then(|widget_id| self.targets.get(widget_id)) {
                self.out.push((*block_id, bounds.height));
            }
        }

        fn finish(&self) -> iced::advanced::widget::operation::Outcome<Message> {
            iced::advanced::widget::operation::Outcome::Some(
                Message::FullMindmapPreviewBlockHeightsMeasured {
                    path: self.path.clone(),
                    namespace: self.namespace,
                    identity: self.identity,
                    generation: self.generation,
                    measured: self.out.clone(),
                    at_offset: self.at_offset,
                },
            )
        }
    }

    if targets.is_empty() {
        return Task::none();
    }
    iced::advanced::widget::operate(MeasurePreviewHeights {
        path,
        namespace,
        identity,
        generation,
        targets,
        at_offset,
        out: Vec::new(),
    })
}

/// Scroll the vault results page just enough to bring the cursor's match block
/// fully into view, measuring its real bounds (blocks have variable height).
/// Only moves when the block is off-screen, like a code editor's cursor follow.
pub(super) fn scroll_vault_to_match(vis_idx: usize) -> Task<Message> {
    scroll_anchor_into_view(
        App::vault_scroll_id(),
        App::vault_match_anchor_id(vis_idx),
        Message::VaultScrollTo,
    )
}

/// Scroll `scroll_id` just enough to bring the container `target_id` fully
/// into view, measuring its real bounds. Does nothing when it is visible.
pub(super) fn scroll_anchor_into_view(
    scroll_id: iced::widget::Id,
    target_id: iced::widget::Id,
    scroll_to: fn(f32) -> Message,
) -> Task<Message> {
    struct ScrollAnchorIntoView {
        scroll_id: iced::widget::Id,
        target_id: iced::widget::Id,
        scroll_to: fn(f32) -> Message,
        content_top: Option<f32>,
        view_top: f32,
        view_h: f32,
        target_y: Option<f32>,
    }

    impl iced::advanced::widget::Operation<Message> for ScrollAnchorIntoView {
        fn traverse(
            &mut self,
            operate: &mut dyn FnMut(&mut dyn iced::advanced::widget::Operation<Message>),
        ) {
            operate(self);
        }

        fn scrollable(
            &mut self,
            id: Option<&iced::widget::Id>,
            bounds: iced::Rectangle,
            content_bounds: iced::Rectangle,
            translation: iced::Vector,
            _state: &mut dyn iced::advanced::widget::operation::Scrollable,
        ) {
            if id == Some(&self.scroll_id) {
                self.content_top = Some(content_bounds.y);
                self.view_top = translation.y;
                self.view_h = bounds.height;
            }
        }

        fn container(&mut self, id: Option<&iced::widget::Id>, bounds: iced::Rectangle) {
            if id == Some(&self.target_id) {
                if let Some(content_top) = self.content_top {
                    const PAD: f32 = 12.0;
                    let block_top = bounds.y - content_top;
                    let block_bot = block_top + bounds.height;
                    let view_top = self.view_top;
                    let view_bot = view_top + self.view_h;
                    let y = if block_top < view_top {
                        block_top - PAD
                    } else if block_bot > view_bot {
                        // Reveal the block's bottom; if taller than the viewport,
                        // pin its top so the match line stays visible.
                        let candidate = block_bot - self.view_h + PAD;
                        candidate.min(block_top - PAD)
                    } else {
                        return; // already fully visible — don't move
                    };
                    self.target_y = Some(y.max(0.0));
                }
            }
        }

        fn finish(&self) -> iced::advanced::widget::operation::Outcome<Message> {
            self.target_y
                .map_or(iced::advanced::widget::operation::Outcome::None, |y| {
                    iced::advanced::widget::operation::Outcome::Some((self.scroll_to)(y))
                })
        }
    }

    iced::advanced::widget::operate(ScrollAnchorIntoView {
        scroll_id,
        target_id,
        scroll_to,
        content_top: None,
        view_top: 0.0,
        view_h: 0.0,
        target_y: None,
    })
}

pub(super) fn refresh_window_mode(id: iced::window::Id) -> Task<Message> {
    iced::window::mode(id).map(Message::WindowModeChanged)
}

/// First settle sample after the latest window event.
pub(super) const WINDOW_MODE_SETTLE_FIRST: std::time::Duration =
    std::time::Duration::from_millis(250);
/// Final settle sample after the latest window event.
pub(super) const WINDOW_MODE_SETTLE_FINAL: std::time::Duration =
    std::time::Duration::from_millis(600);

/// What a settle timer does when it fires `since` after the latest window
/// event: whether to sample the mode, and when to fire again.
pub(super) fn window_mode_settle_step(
    since: std::time::Duration,
) -> (bool, Option<std::time::Duration>) {
    if since < WINDOW_MODE_SETTLE_FIRST {
        (false, Some(WINDOW_MODE_SETTLE_FIRST - since))
    } else if since < WINDOW_MODE_SETTLE_FINAL {
        (true, Some(WINDOW_MODE_SETTLE_FINAL - since))
    } else {
        (true, None)
    }
}

fn window_mode_settle_after(id: iced::window::Id, delay: std::time::Duration) -> Task<Message> {
    Task::perform(
        async move {
            tokio::time::sleep(delay).await;
            id
        },
        Message::RefreshWindowModeSettled,
    )
}

impl App {
    /// Sample the window mode now and again after the native transition settles.
    ///
    /// macOS native fullscreen enter/exit animates; the resize/focus event that
    /// triggers a refresh can fire *before* the mode flips, so a single
    /// immediate query can read the stale (pre-transition) mode on exit. Two
    /// later samples, 250 ms and 600 ms after the *latest* event, land after
    /// the animation completes and correct the flag, restoring the windowed
    /// header reserve. See the fullscreen-exit relayout bug.
    ///
    /// Dragging or resizing sends these events at display rate. Only the first
    /// event of a burst samples immediately and starts a timer; later events
    /// just move the settle deadline that timer re-arms toward.
    pub(super) fn refresh_window_mode_after_native_transition(
        &mut self,
        id: iced::window::Id,
    ) -> Task<Message> {
        self.window_mode_last_trigger = Some(std::time::Instant::now());
        if self.window_mode_settle_armed {
            return Task::none();
        }
        self.window_mode_settle_armed = true;
        Task::batch([
            refresh_window_mode(id),
            window_mode_settle_after(id, WINDOW_MODE_SETTLE_FIRST),
        ])
    }

    pub(super) fn window_mode_settle_fired(&mut self, id: iced::window::Id) -> Task<Message> {
        let since = self
            .window_mode_last_trigger
            .map(|at| at.elapsed())
            .unwrap_or(WINDOW_MODE_SETTLE_FINAL);
        let (sample, again) = window_mode_settle_step(since);
        self.window_mode_settle_armed = again.is_some();
        let sample = if sample {
            refresh_window_mode(id)
        } else {
            Task::none()
        };
        match again {
            Some(delay) => Task::batch([sample, window_mode_settle_after(id, delay)]),
            None => sample,
        }
    }
}
