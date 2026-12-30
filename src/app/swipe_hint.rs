//! What a two-finger swipe is about to do: a pill at the page's edge names
//! the stop it goes to, follows the fingers in, and turns to the accent
//! color when the swipe counts. Only macOS reports swipes
//! (`crate::native_swipe`).

use super::*;
use std::time::{Duration, Instant};

/// How long the pill stays once the fingers lifted: after a swipe that
/// counted, and at most while one springs back.
const DONE_STAYS: Duration = Duration::from_millis(450);
const CANCELLED_STAYS: Duration = Duration::from_millis(300);
/// The end of [`DONE_STAYS`], over which the pill fades.
const FADE: Duration = Duration::from_millis(200);

/// The share of a page width at which the pill is all the way in. Most
/// swipes count after far less than a whole page.
const IN_AT: f32 = 0.25;
/// How far from the edge the pill rests, and where it comes from.
const INSET: f32 = 20.0;
const INSET_FROM: f32 = 2.0;

const LABEL_CHARS: usize = 32;

#[derive(Debug, Clone, PartialEq)]
pub(super) struct SwipeHint {
    pub(super) dir: HistoryDir,
    /// Where it goes: the file, or Back / Forward within the open one.
    pub(super) label: String,
    /// How much of a page the fingers have moved, 0 to 1.
    amount: f32,
    /// The swipe counted.
    pub(super) done: bool,
    /// When the fingers lifted.
    lifted: Option<Instant>,
}

impl SwipeHint {
    /// How far in the pill is, 0 to 1.
    fn shown(&self, now: Instant) -> f32 {
        if !self.done {
            return (self.amount / IN_AT).clamp(0.0, 1.0);
        }
        let left = self.lifted.map_or(DONE_STAYS, |at| {
            DONE_STAYS.saturating_sub(now.saturating_duration_since(at))
        });
        (left.as_secs_f32() / FADE.as_secs_f32()).min(1.0)
    }

    fn is_over(&self, now: Instant) -> bool {
        let stays = if self.done {
            DONE_STAYS
        } else {
            CANCELLED_STAYS
        };
        self.lifted
            .is_some_and(|at| now.saturating_duration_since(at) >= stays)
    }
}

impl App {
    /// The fingers moved (`held`), or the page springs back after they
    /// lifted.
    pub(super) fn swipe_moved(&mut self, dir: HistoryDir, amount: f32, held: bool, now: Instant) {
        match self.swipe_hint.as_mut() {
            Some(hint) if hint.dir == dir && (!held || hint.lifted.is_none()) => {
                hint.amount = amount;
                if !held && hint.lifted.is_none() {
                    hint.lifted = Some(now);
                }
            }
            // The rest of a swipe whose pill is gone already.
            _ if !held => {}
            _ => {
                self.swipe_hint = self.swipe_label(dir).map(|label| SwipeHint {
                    dir,
                    label,
                    amount,
                    done: false,
                    lifted: None,
                });
            }
        }
    }

    /// The swipe counts: the pill says so while the stop opens.
    pub(super) fn swipe_counted(&mut self, dir: HistoryDir, now: Instant) {
        // A quick flick can count before any movement was reported.
        if self.swipe_hint.as_ref().is_none_or(|hint| hint.dir != dir) {
            self.swipe_moved(dir, 1.0, true, now);
        }
        if let Some(hint) = self.swipe_hint.as_mut() {
            hint.done = true;
            hint.lifted = Some(now);
        }
    }

    pub(super) fn swipe_hint_frame(&mut self, now: Instant) {
        if self.swipe_hint.as_ref().is_some_and(|h| h.is_over(now)) {
            self.swipe_hint = None;
        }
    }

    /// The pill needs frames of its own once the fingers lifted.
    pub(super) fn swipe_hint_runs(&self) -> bool {
        self.swipe_hint
            .as_ref()
            .is_some_and(|hint| hint.lifted.is_some())
    }

    fn swipe_label(&self, dir: HistoryDir) -> Option<String> {
        let stop = self.history.stack(dir).last()?;
        if self.file.as_ref() == Some(&stop.path) {
            return Some(match dir {
                HistoryDir::Back => "Back".into(),
                HistoryDir::Forward => "Forward".into(),
            });
        }
        let name = stop.path.file_name()?.to_string_lossy();
        if name.chars().count() <= LABEL_CHARS {
            return Some(name.into_owned());
        }
        let cut: String = name.chars().take(LABEL_CHARS - 1).collect();
        Some(format!("{cut}…"))
    }

    /// The layer over the page that holds the pill. It takes no presses.
    pub(super) fn swipe_hint_layer(&self, pal: Palette) -> Element<'_, Message> {
        let Some(hint) = self.swipe_hint.as_ref().filter(|_| !self.history_blocked()) else {
            return Space::new().into();
        };
        let shown = hint.shown(Instant::now());
        let faded = |color: Color| Color {
            a: color.a * shown,
            ..color
        };
        let (fill, ink, edge) = if hint.done {
            (pal.accent, pal.accent_fg, pal.accent)
        } else {
            (pal.popover(), pal.fg, pal.border())
        };
        let (fill, ink, edge) = (faded(fill), faded(ink), faded(edge));
        let shadow = iced::Shadow {
            color: faded(theme::shadow::HINT.color),
            ..theme::shadow::HINT
        };
        let label = text(hint.label.as_str()).size(13).color(ink);
        let arrow = |code: char| crate::icon::glyph(code, 18.0, ink);
        let row = match hint.dir {
            HistoryDir::Back => irow![arrow(crate::icon::ic::ARROW_LEFT), label],
            HistoryDir::Forward => irow![label, arrow(crate::icon::ic::ARROW_RIGHT)],
        };
        let pill = container(row.spacing(8).align_y(iced::Alignment::Center))
            .id(iced::widget::Id::new("swipe-hint"))
            .padding(Padding::from([10, 16]))
            .style(move |_| container::Style {
                background: Some(fill.into()),
                border: Border {
                    color: edge,
                    width: 1.0,
                    radius: theme::radius::PILL.into(),
                },
                shadow,
                ..Default::default()
            });
        let inset = if hint.done {
            INSET
        } else {
            INSET_FROM + (INSET - INSET_FROM) * shown
        };
        container(pill)
            .width(Length::Fill)
            .height(Length::Fill)
            .padding(Padding::from([0.0, inset]))
            .align_x(match hint.dir {
                HistoryDir::Back => iced::alignment::Horizontal::Left,
                HistoryDir::Forward => iced::alignment::Horizontal::Right,
            })
            .align_y(iced::alignment::Vertical::Center)
            .into()
    }
}
