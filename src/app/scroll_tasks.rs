//! Scroll, height-measurement, and window-mode tasks issued from update.

use super::*;
use iced::advanced::widget::operation::{Outcome, Scrollable};
use iced::advanced::widget::Operation;

/// How far `viewport` can scroll down.
pub(super) fn scroll_range(viewport: &iced::widget::scrollable::Viewport) -> f32 {
    (viewport.content_bounds().height - viewport.bounds().height).max(0.0)
}

/// Scroll `id` to the vertical offset `y`.
pub(super) fn scroll_to_y(id: iced::widget::Id, y: f32) -> Task<Message> {
    let offset = iced::widget::scrollable::AbsoluteOffset { x: 0.0, y };
    iced::widget::operation::scroll_to(id, offset)
}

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
    scroll_to_y(id, new_y.max(0.0))
}

/// Where to scroll for a target container, from its top and height in
/// content coordinates and the viewport's top and height. `None` leaves the
/// scroll where it is.
type Place = fn(f32, f32, f32, f32) -> Option<f32>;

/// Measure the container `target_id` inside the scrollable `scroll_id` by
/// their real laid-out bounds (not height estimates), and report where
/// `place` puts the scroll as `message`.
fn scroll_to_anchor(
    scroll_id: iced::widget::Id,
    target_id: iced::widget::Id,
    message: fn(f32) -> Message,
    place: Place,
) -> Task<Message> {
    struct ScrollToAnchor {
        scroll_id: iced::widget::Id,
        target_id: iced::widget::Id,
        message: fn(f32) -> Message,
        place: Place,
        content_top: Option<f32>,
        view_top: f32,
        view_h: f32,
        target_y: Option<f32>,
    }

    impl Operation<Message> for ScrollToAnchor {
        fn traverse(&mut self, operate: &mut dyn FnMut(&mut dyn Operation<Message>)) {
            operate(self);
        }

        fn scrollable(
            &mut self,
            id: Option<&iced::widget::Id>,
            bounds: iced::Rectangle,
            content_bounds: iced::Rectangle,
            translation: iced::Vector,
            _state: &mut dyn Scrollable,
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
                    let top = bounds.y - content_top;
                    if let Some(y) = (self.place)(top, bounds.height, self.view_top, self.view_h) {
                        self.target_y = Some(y.max(0.0));
                    }
                }
            }
        }

        fn finish(&self) -> Outcome<Message> {
            self.target_y
                .map_or(Outcome::None, |y| Outcome::Some((self.message)(y)))
        }
    }

    iced::advanced::widget::operate(ScrollToAnchor {
        scroll_id,
        target_id,
        message,
        place,
        content_top: None,
        view_top: 0.0,
        view_h: 0.0,
        target_y: None,
    })
}

pub(super) fn scroll_block_to_top(id: crate::ast::BlockId) -> Task<Message> {
    scroll_to_anchor(
        App::scroll_id(),
        crate::render::block_anchor_id(id),
        Message::RestoreBodyScroll,
        |top, _, _, _| Some(top),
    )
}

/// Scroll the body so the given block lands slightly above center, using real
/// laid-out widget bounds (not height estimates). Used by find/highlight nav so
/// the matched word is always actually visible.
pub(super) fn scroll_block_to_center(id: crate::ast::BlockId) -> Task<Message> {
    scroll_to_anchor(
        App::scroll_id(),
        crate::render::block_anchor_id(id),
        Message::RestoreBodyScroll,
        // Place block slightly above center so following context shows.
        |top, height, _, view_h| Some(top + height * 0.5 - view_h * 0.38),
    )
}

/// Collects the laid-out heights of the anchored block containers in
/// `targets`; `report` makes the message from them, or none.
struct MeasureHeights<F> {
    targets: HashMap<iced::widget::Id, crate::ast::BlockId>,
    out: Vec<(crate::ast::BlockId, f32)>,
    report: F,
}

impl<F> Operation<Message> for MeasureHeights<F>
where
    F: Fn(&[(crate::ast::BlockId, f32)]) -> Option<Message> + Send,
{
    fn traverse(&mut self, operate: &mut dyn FnMut(&mut dyn Operation<Message>)) {
        operate(self);
    }

    fn container(&mut self, id: Option<&iced::widget::Id>, bounds: iced::Rectangle) {
        if let Some(bid) = id.and_then(|i| self.targets.get(i)) {
            self.out.push((*bid, bounds.height));
        }
    }

    fn finish(&self) -> Outcome<Message> {
        (self.report)(&self.out).map_or(Outcome::None, Outcome::Some)
    }
}

fn measure_heights(
    targets: HashMap<iced::widget::Id, crate::ast::BlockId>,
    report: impl Fn(&[(crate::ast::BlockId, f32)]) -> Option<Message> + Send + 'static,
) -> Task<Message> {
    if targets.is_empty() {
        return Task::none();
    }
    iced::advanced::widget::operate(MeasureHeights {
        targets,
        out: Vec::new(),
        report,
    })
}

/// Harvest real laid-out heights for the given anchored block containers.
/// Feeds the virt-window `HeightCache` so prefix estimates converge.
pub(super) fn measure_block_heights(
    targets: HashMap<iced::widget::Id, crate::ast::BlockId>,
    at_offset: f32,
) -> Task<Message> {
    measure_heights(targets, move |out| {
        (!out.is_empty()).then(|| Message::BlockHeightsMeasured(out.to_vec(), at_offset))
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
    measure_heights(targets, move |measured| {
        Some(Message::FullMindmapPreviewBlockHeightsMeasured {
            path: path.clone(),
            namespace,
            identity,
            generation,
            measured: measured.to_vec(),
            at_offset,
        })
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
    scroll_to_anchor(
        scroll_id,
        target_id,
        scroll_to,
        |top, height, view_top, view_h| {
            const PAD: f32 = 12.0;
            let bottom = top + height;
            if top < view_top {
                Some(top - PAD)
            } else if bottom > view_top + view_h {
                // Reveal the block's bottom; if taller than the viewport,
                // pin its top so the match line stays visible.
                Some((bottom - view_h + PAD).min(top - PAD))
            } else {
                None // already fully visible — don't move
            }
        },
    )
}

/// `message(value)` once `delay` has passed.
pub(super) fn send_after<T: Send + 'static>(
    delay: std::time::Duration,
    value: T,
    message: fn(T) -> Message,
) -> Task<Message> {
    Task::perform(
        async move {
            tokio::time::sleep(delay).await;
            value
        },
        message,
    )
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
            send_after(
                WINDOW_MODE_SETTLE_FIRST,
                id,
                Message::RefreshWindowModeSettled,
            ),
        ])
    }

    pub(super) fn window_mode_settle_fired(&mut self, id: iced::window::Id) -> Task<Message> {
        let since = self
            .window_mode_last_trigger
            .map_or(WINDOW_MODE_SETTLE_FINAL, |at| at.elapsed());
        let (sample, again) = window_mode_settle_step(since);
        self.window_mode_settle_armed = again.is_some();
        let sample = if sample {
            refresh_window_mode(id)
        } else {
            Task::none()
        };
        match again {
            Some(delay) => Task::batch([
                sample,
                send_after(delay, id, Message::RefreshWindowModeSettled),
            ]),
            None => sample,
        }
    }
}
