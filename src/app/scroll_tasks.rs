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

/// Where a jump puts its block.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Landing {
    /// At the top of the reader: headings and link targets.
    Top,
    /// Slightly above center, so the context around a match shows.
    Center,
}

/// The block a jump goes to, and where it lands.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Jump {
    pub(super) block: crate::ast::BlockId,
    pub(super) landing: Landing,
}

/// Scroll the body to a jump's block, using real laid-out widget bounds (not
/// height estimates).
pub(super) fn scroll_to_jump(jump: Jump) -> Task<Message> {
    locate_jump(jump, |jump, y, _| Message::GlideBodyTo(y, jump))
}

/// Measures how far a sliding jump still has to go. Rows of a long block are
/// laid out as the reader nears them, which moves the target when their
/// heights were estimated wrong.
pub(super) fn aim_jump(jump: Jump) -> Task<Message> {
    locate_jump(jump, |jump, y, offset| Message::JumpAimed(jump, y - offset))
}

/// Finds a jump's block and hands `found` the jump, the body offset that
/// lands it, and the current body offset.
fn locate_jump(jump: Jump, found: fn(Jump, f32, f32) -> Message) -> Task<Message> {
    struct Locate {
        jump: Jump,
        found: fn(Jump, f32, f32) -> Message,
        target_id: iced::widget::Id,
        /// Content top, view height, and scroll offset of the body.
        body: Option<(f32, f32, f32)>,
        target_y: Option<f32>,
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
            if id != Some(&self.target_id) {
                return;
            }
            if let Some((content_top, view_h, _)) = self.body {
                let top = bounds.y - content_top;
                let y = match self.jump.landing {
                    Landing::Top => top,
                    Landing::Center => top + bounds.height * 0.5 - view_h * 0.38,
                };
                self.target_y = Some(y.max(0.0));
            }
        }

        fn finish(&self) -> iced::advanced::widget::operation::Outcome<Message> {
            use iced::advanced::widget::operation::Outcome;
            match (self.target_y, self.body) {
                (Some(y), Some((_, _, offset))) => {
                    Outcome::Some((self.found)(self.jump, y, offset))
                }
                _ => Outcome::None,
            }
        }
    }

    iced::advanced::widget::operate(Locate {
        jump,
        found,
        target_id: crate::render::block_anchor_id(jump.block),
        body: None,
        target_y: None,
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
