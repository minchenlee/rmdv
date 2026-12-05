//! Eased reader scrolling: keyboard steps, pages, and jumps glide to where
//! they land instead of cutting there.
//!
//! The animation keeps only the distance still to travel and hands the
//! scrollable a relative step each frame. A relative step stays correct
//! when the virtual window re-anchors the offset under it (a measured
//! height replacing an estimate), which an absolute target would not.

use std::time::{Duration, Instant};

/// Time constant of the ease-out: each frame covers `1 - e^(-dt/TAU)` of
/// what is left, so a step is about 95 % done after three of these.
const TAU: Duration = Duration::from_millis(45);

/// Below this many pixels left, the last step lands at once.
const SETTLE_PX: f32 = 0.5;

/// A frame gap longer than this (the window was hidden, the machine was
/// busy) counts as this long, so one late frame does not jump.
const MAX_FRAME: Duration = Duration::from_millis(50);

/// A jump this many view heights or farther starts close to the target and
/// glides the rest: gliding across the whole document would show blank
/// spacers for blocks the virtual window has not built.
pub(super) const GLIDE_MAX_VIEWS: f32 = 0.6;

#[derive(Debug, Default, Clone, Copy, PartialEq)]
pub(super) struct SmoothScroll {
    /// Pixels still to scroll; positive is down.
    remaining: f32,
    /// When the last step was taken; `None` until the first frame.
    last: Option<Instant>,
}

impl SmoothScroll {
    /// Whether frames are needed.
    pub(super) fn is_active(&self) -> bool {
        self.remaining != 0.0
    }

    /// Adds `dy` to the distance still to travel. A press that reverses
    /// direction drops what was left of the other way, as a reader expects
    /// from tapping `k` right after `j`.
    pub(super) fn add(&mut self, dy: f32) {
        if self.remaining != 0.0 && self.remaining.signum() != dy.signum() {
            self.remaining = 0.0;
        }
        if self.remaining == 0.0 {
            self.last = None;
        }
        self.remaining += dy;
    }

    /// Stops at once, leaving the reader where it is.
    pub(super) fn stop(&mut self) {
        *self = SmoothScroll::default();
    }

    /// The step to scroll for a frame at `now`.
    pub(super) fn step(&mut self, now: Instant) -> f32 {
        if self.remaining == 0.0 {
            return 0.0;
        }
        // The first frame of a glide moves one nominal frame (60 Hz).
        let dt = self
            .last
            .map_or(Duration::from_millis(16), |last| {
                now.saturating_duration_since(last)
            })
            .min(MAX_FRAME);
        self.last = Some(now);
        let share = 1.0 - (-dt.as_secs_f32() / TAU.as_secs_f32()).exp();
        let mut dy = self.remaining * share;
        if (self.remaining - dy).abs() < SETTLE_PX {
            dy = self.remaining;
        }
        self.remaining -= dy;
        if self.remaining.abs() < f32::EPSILON {
            self.stop();
        }
        dy
    }

    /// Stops a glide that the reader's edge has ended: at the top going up,
    /// or at the bottom going down.
    pub(super) fn stop_at_edge(&mut self, offset: f32, max_offset: f32) {
        let at_top = offset <= 0.5 && self.remaining < 0.0;
        let at_bottom = offset >= max_offset - 0.5 && self.remaining > 0.0;
        if at_top || at_bottom {
            self.stop();
        }
    }
}

/// How to reach `target` from `current` in a view `view_h` tall: an offset
/// to cut to first (for a far jump), then the distance to glide.
pub(super) fn plan_glide(current: f32, target: f32, view_h: f32) -> (Option<f32>, f32) {
    let distance = target - current;
    let reach = (view_h * GLIDE_MAX_VIEWS).max(1.0);
    if distance.abs() <= reach {
        (None, distance)
    } else {
        let start = target - reach * distance.signum();
        (Some(start.max(0.0)), target - start.max(0.0))
    }
}

/// One page for Space / Page Down: the view less a little overlap, so the
/// last line read stays on screen.
pub(super) fn page_distance(view_h: f32) -> f32 {
    const OVERLAP: f32 = 64.0;
    if view_h <= 0.0 {
        // Before the reader reports its size: the old fixed page.
        400.0
    } else {
        (view_h - OVERLAP).max(view_h * 0.5)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(scroll: &mut SmoothScroll, start: Instant, frames: u32) -> f32 {
        let mut moved = 0.0;
        for i in 1..=frames {
            moved += scroll.step(start + Duration::from_millis(16 * u64::from(i)));
        }
        moved
    }

    #[test]
    fn a_step_glides_all_the_way_and_then_stops() {
        let mut scroll = SmoothScroll::default();
        scroll.add(40.0);
        let start = Instant::now();
        let first = scroll.step(start);
        assert!(
            first > 0.0 && first < 40.0,
            "first frame moves part: {first}"
        );
        let rest = run(&mut scroll, start, 40);
        assert!((first + rest - 40.0).abs() < 1e-3, "lands exactly");
        assert!(!scroll.is_active());
    }

    #[test]
    fn a_step_is_mostly_done_within_150_ms() {
        let mut scroll = SmoothScroll::default();
        scroll.add(100.0);
        let start = Instant::now();
        let moved = scroll.step(start) + run(&mut scroll, start, 9);
        assert!(moved > 90.0, "moved {moved} of 100 in ~150 ms");
    }

    #[test]
    fn repeated_presses_add_up() {
        let mut scroll = SmoothScroll::default();
        let start = Instant::now();
        scroll.add(40.0);
        let mut moved = scroll.step(start);
        scroll.add(40.0);
        moved += run(&mut scroll, start, 60);
        assert!((moved - 80.0).abs() < 1e-3, "moved {moved}");
    }

    #[test]
    fn reversing_drops_the_rest_of_the_other_way() {
        let mut scroll = SmoothScroll::default();
        let start = Instant::now();
        scroll.add(400.0);
        let down = scroll.step(start);
        scroll.add(-40.0);
        let up = run(&mut scroll, start, 60);
        assert!(down > 0.0);
        assert!((up + 40.0).abs() < 1e-3, "went up 40: {up}");
    }

    #[test]
    fn a_late_frame_does_not_jump() {
        let mut scroll = SmoothScroll::default();
        let start = Instant::now();
        scroll.add(1000.0);
        let _ = scroll.step(start);
        let late = scroll.step(start + Duration::from_secs(2));
        assert!(late < 700.0, "a 2 s gap moves like 50 ms: {late}");
    }

    #[test]
    fn the_edges_stop_a_glide() {
        let mut scroll = SmoothScroll::default();
        scroll.add(-40.0);
        scroll.stop_at_edge(0.0, 500.0);
        assert!(!scroll.is_active());
        scroll.add(40.0);
        scroll.stop_at_edge(500.0, 500.0);
        assert!(!scroll.is_active());
        scroll.add(40.0);
        scroll.stop_at_edge(0.0, 500.0);
        assert!(scroll.is_active(), "down from the top keeps going");
    }

    #[test]
    fn a_near_jump_glides_the_whole_way() {
        assert_eq!(plan_glide(100.0, 300.0, 800.0), (None, 200.0));
    }

    #[test]
    fn a_far_jump_cuts_close_then_glides() {
        let near = |a: f32, b: f32| (a - b).abs() < 0.01;
        let (cut, glide) = plan_glide(0.0, 10_000.0, 800.0);
        assert!(near(cut.unwrap(), 10_000.0 - 480.0) && near(glide, 480.0));
        let (cut, glide) = plan_glide(10_000.0, 0.0, 800.0);
        assert!(near(cut.unwrap(), 480.0) && near(glide, -480.0));
    }

    #[test]
    fn a_page_keeps_some_overlap() {
        assert_eq!(page_distance(800.0), 736.0);
        assert_eq!(page_distance(0.0), 400.0);
        assert_eq!(page_distance(100.0), 50.0);
    }
}
