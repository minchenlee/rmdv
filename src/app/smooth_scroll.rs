//! Eased reader scrolling: keyboard steps, pages, and jumps glide to where
//! they land instead of cutting there.
//!
//! The animation keeps only the distance still to travel and hands the
//! scrollable a relative step each frame. A relative step stays correct
//! when the virtual window re-anchors the offset under it (a measured
//! height replacing an estimate), which an absolute target would not. Rows
//! between the view and a jump's target can change height as well, so a
//! jump is aimed again after every step.

use super::scroll_tasks::Jump;
use std::time::{Duration, Instant};

/// Time constant of the ease-out: each frame covers `1 - e^(-dt/TAU)` of
/// what is left, so a step is about 95 % done after three of these.
const TAU: Duration = Duration::from_millis(45);

/// Below this many pixels left, the last step lands at once.
const SETTLE_PX: f32 = 0.5;

/// A frame gap longer than this (the window was hidden, the machine was
/// busy) counts as this long, so one late frame does not jump.
const MAX_FRAME: Duration = Duration::from_millis(50);

/// A jump farther than this many view heights starts this far from the
/// target and slides the rest: sliding across the whole document would
/// show blank spacers for blocks the virtual window has not built. The
/// window built around a jump's target reaches about 1.9 views above it.
pub(super) const GLIDE_MAX_VIEWS: f32 = 1.8;

/// Shortest and longest slide of a jump.
const JUMP_MIN: Duration = Duration::from_millis(240);
const JUMP_MAX: Duration = Duration::from_millis(420);

/// A jump's slide: a fixed distance over a fixed time, eased in and out, so
/// the reader sees the page travel instead of a cut.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Timed {
    total: f32,
    done: f32,
    elapsed: Duration,
    duration: Duration,
}

#[derive(Debug, Default, Clone, Copy, PartialEq)]
pub(super) struct SmoothScroll {
    /// Pixels still to scroll; positive is down.
    remaining: f32,
    /// When the last step was taken; `None` until the first frame.
    last: Option<Instant>,
    /// Set while a jump slides; key steps chase instead.
    timed: Option<Timed>,
    /// The jump under way. It outlives the slide: until the reader moves,
    /// its target stays where it landed while rows and images around it
    /// are laid out.
    jump: Option<Jump>,
}

impl SmoothScroll {
    /// Whether a jump is sliding (not a key step).
    pub(super) fn is_sliding(&self) -> bool {
        self.timed.is_some()
    }

    /// Whether frames are needed.
    pub(super) fn is_active(&self) -> bool {
        self.remaining != 0.0
    }

    /// Adds `dy` to the distance still to travel. A press that reverses
    /// direction drops what was left of the other way, as a reader expects
    /// from tapping `k` right after `j`.
    pub(super) fn add(&mut self, dy: f32) {
        // A key during a jump's slide takes over from where it is.
        self.timed = None;
        self.jump = None;
        if self.remaining != 0.0 && self.remaining.signum() != dy.signum() {
            self.remaining = 0.0;
        }
        if self.remaining == 0.0 {
            self.last = None;
        }
        self.remaining += dy;
    }

    /// Slides `distance` over a time that grows with it (a jump).
    pub(super) fn slide(&mut self, distance: f32, view_h: f32, jump: Jump) {
        self.hold(jump);
        if distance.abs() < SETTLE_PX {
            return;
        }
        self.remaining = distance;
        self.timed = Some(Timed {
            total: distance,
            done: 0.0,
            elapsed: Duration::ZERO,
            duration: jump_duration(distance, view_h),
        });
    }

    /// The reader was put at `jump`'s target at once.
    pub(super) fn hold(&mut self, jump: Jump) {
        *self = SmoothScroll {
            jump: Some(jump),
            ..SmoothScroll::default()
        };
    }

    /// The jump under way.
    pub(super) fn jump(&self) -> Option<Jump> {
        self.jump
    }

    /// Corrects a slide to `jump` whose target turned out to be `remaining`
    /// pixels away. Returns what to scroll at once: the rest, when the slide
    /// has already ended.
    pub(super) fn aim(&mut self, jump: Jump, remaining: f32) -> f32 {
        if self.jump != Some(jump) {
            // Another jump, a key, or the pointer took over.
            return 0.0;
        }
        if let Some(timed) = self.timed.as_mut() {
            timed.total = timed.done + remaining;
            self.remaining = remaining;
            return 0.0;
        }
        if remaining.abs() < SETTLE_PX {
            0.0
        } else {
            remaining
        }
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
        if let Some(timed) = self.timed.as_mut() {
            timed.elapsed += dt;
            let t = (timed.elapsed.as_secs_f32() / timed.duration.as_secs_f32()).min(1.0);
            let target = timed.total * ease_in_out(t);
            let dy = target - timed.done;
            timed.done = target;
            self.remaining = timed.total - target;
            if t >= 1.0 {
                *self = SmoothScroll {
                    jump: self.jump,
                    ..SmoothScroll::default()
                };
            }
            return dy;
        }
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
            *self = SmoothScroll {
                jump: self.jump,
                ..SmoothScroll::default()
            };
        }
    }
}

/// Ease-in-out (cubic): the slide starts and ends gently.
fn ease_in_out(t: f32) -> f32 {
    if t < 0.5 {
        4.0 * t * t * t
    } else {
        1.0 - (-2.0 * t + 2.0).powi(3) / 2.0
    }
}

/// How long a jump of `distance` slides in a view `view_h` tall.
fn jump_duration(distance: f32, view_h: f32) -> Duration {
    let views = distance.abs() / view_h.max(1.0);
    let ms = JUMP_MIN.as_secs_f32() * 1000.0 + 100.0 * views;
    Duration::from_secs_f32(ms / 1000.0).clamp(JUMP_MIN, JUMP_MAX)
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
    use super::super::scroll_tasks::Landing;
    use super::*;

    const JUMP: Jump = Jump {
        block: crate::ast::BlockId(7),
        spot: super::super::scroll_tasks::Spot::Start,
        landing: Landing::Top,
    };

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
        assert!(near(cut.unwrap(), 10_000.0 - 1440.0) && near(glide, 1440.0));
        let (cut, glide) = plan_glide(10_000.0, 0.0, 800.0);
        assert!(near(cut.unwrap(), 1440.0) && near(glide, -1440.0));
    }

    #[test]
    fn a_jump_slides_visibly_and_lands_exactly() {
        let mut scroll = SmoothScroll::default();
        scroll.slide(1440.0, 800.0, JUMP);
        let start = Instant::now();
        let mut moved = scroll.step(start);
        let mut frames = 1;
        let mut biggest: f32 = moved;
        while scroll.is_active() {
            let dy = scroll.step(start + Duration::from_millis(16 * frames));
            biggest = biggest.max(dy);
            moved += dy;
            frames += 1;
        }
        assert!((moved - 1440.0).abs() < 1e-2, "lands: {moved}");
        assert!(frames >= 15, "slides over {frames} frames (≥ 240 ms)");
        assert!(biggest < 200.0, "no frame jumps far: {biggest}");
    }

    #[test]
    fn a_key_during_a_slide_takes_over() {
        let mut scroll = SmoothScroll::default();
        scroll.slide(800.0, 800.0, JUMP);
        let start = Instant::now();
        let first = scroll.step(start);
        scroll.add(40.0);
        let rest = run(&mut scroll, start, 120);
        assert!((first + rest - 840.0).abs() < 1e-2, "{}", first + rest);
    }

    #[test]
    fn a_page_keeps_some_overlap() {
        assert_eq!(page_distance(800.0), 736.0);
        assert_eq!(page_distance(0.0), 400.0);
        assert_eq!(page_distance(100.0), 50.0);
    }

    #[test]
    fn a_jump_follows_a_target_that_moves() {
        let start = Instant::now();
        let mut scroll = SmoothScroll::default();
        scroll.slide(800.0, 800.0, JUMP);
        let first = scroll.step(start + Duration::from_millis(16));
        assert_eq!(scroll.aim(JUMP, 900.0 - first), 0.0);
        let moved = first + run(&mut scroll, start + Duration::from_millis(16), 60);
        assert!((moved - 900.0).abs() < 0.01, "{moved}");
        // The last aim, after the slide: what is left is scrolled at once.
        assert_eq!(scroll.aim(JUMP, 12.0), 12.0);
        // An image above it loads later: the target stays where it landed,
        // until the reader moves.
        assert_eq!(scroll.aim(JUMP, 80.0), 80.0);
        scroll.add(40.0);
        assert_eq!(scroll.aim(JUMP, 80.0), 0.0);
    }

    #[test]
    fn a_key_during_a_jump_ends_its_aim() {
        let mut scroll = SmoothScroll::default();
        scroll.slide(800.0, 800.0, JUMP);
        scroll.add(80.0);
        assert_eq!(scroll.aim(JUMP, 500.0), 0.0);
        assert_eq!(scroll.remaining, 880.0);
    }
}
