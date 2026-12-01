//! The band at the left window edge that reveals the hidden sidebar as a
//! peek (MDV-048 polish).
//!
//! [`EdgePeek`] fills the window as one layer of the view's stack and holds
//! the peek (or nothing) as its content. It watches a thin band at its left
//! edge: the pointer entering the band with no mouse button held publishes
//! `on_enter` once. A press anywhere sets the held state, so a drag-select
//! that reaches the edge does not reveal the sidebar. On macOS a pointer
//! move also asks the system whether a button is still down, because a
//! window drag can swallow the release. The band takes no input and shows
//! no cursor of its own, so the content under it keeps its hover, cursor,
//! and clicks. It publishes on entering only, never on plain moves.

use super::wrap::{Hook, Wrap};
use crate::app::Message;
use iced::advanced::widget::{tree, Operation};
use iced::advanced::{mouse, Shell};
use iced::{Element, Event, Rectangle};

/// Width of the band at the left window edge.
pub(in crate::app) const EDGE_BAND_W: f32 = 5.0;

/// Whether a mouse button is down, from the system rather than from
/// events: a window drag can swallow the release (winit's `drag_window` on
/// macOS "may prevent the button release event to be triggered").
#[cfg(all(not(test), target_os = "macos"))]
fn buttons_down() -> Option<bool> {
    Some(objc2_app_kit::NSEvent::pressedMouseButtons() != 0)
}

/// Elsewhere the events alone tell.
#[cfg(all(not(test), not(target_os = "macos")))]
fn buttons_down() -> Option<bool> {
    None
}

#[cfg(test)]
thread_local! {
    /// What [`buttons_down`] reports in tests; `None` as on platforms
    /// without the query.
    pub(in crate::app) static TEST_BUTTONS_DOWN: std::cell::Cell<Option<bool>> =
        const { std::cell::Cell::new(None) };
}

#[cfg(test)]
fn buttons_down() -> Option<bool> {
    TEST_BUTTONS_DOWN.with(std::cell::Cell::get)
}

pub(in crate::app) type EdgePeek<'a> = Wrap<'a, Band>;

pub(in crate::app) struct Band {
    on_enter: Option<Message>,
    top: f32,
}

impl<'a> EdgePeek<'a> {
    pub(in crate::app) fn new(content: impl Into<Element<'a, Message>>) -> Self {
        Self {
            content: content.into(),
            hook: Band {
                on_enter: None,
                top: 0.0,
            },
        }
    }

    /// Published when the pointer enters the band; `None` turns the band off.
    pub(in crate::app) fn on_enter(mut self, message: Option<Message>) -> Self {
        self.hook.on_enter = message;
        self
    }

    /// The band starts this far below the top, clear of the toolbar row.
    pub(in crate::app) fn top(mut self, top: f32) -> Self {
        self.hook.top = top;
        self
    }
}

#[derive(Default)]
pub(in crate::app) struct State {
    /// The pointer is in the band and its entry was handled.
    in_band: bool,
    /// A mouse button is down.
    held: bool,
}

impl Hook for Band {
    type State = State;

    const FILL: bool = true;

    fn update(
        &mut self,
        state: &mut tree::State,
        event: &Event,
        bounds: Rectangle,
        cursor: mouse::Cursor,
        shell: &mut Shell<'_, Message>,
        _operate: &mut dyn FnMut(&mut dyn Operation),
    ) -> bool {
        let state = state.downcast_mut::<State>();
        match event {
            Event::Mouse(mouse::Event::ButtonPressed(_)) => state.held = true,
            Event::Mouse(mouse::Event::ButtonReleased(_)) => state.held = false,
            // A held state whose release never came: ask the system.
            Event::Mouse(mouse::Event::CursorMoved { .. }) if state.held => {
                if let Some(down) = buttons_down() {
                    state.held = down;
                }
            }
            _ => {}
        }
        let band = Rectangle {
            x: bounds.x,
            y: bounds.y + self.top,
            width: EDGE_BAND_W,
            height: (bounds.height - self.top).max(0.0),
        };
        // A layer above (the peek itself, an overlay) levitates the cursor,
        // which is then over nothing here.
        let over = self.on_enter.is_some() && cursor.is_over(band);
        if !over {
            state.in_band = false;
        } else if !state.in_band && !state.held {
            state.in_band = true;
            if let Some(message) = &self.on_enter {
                shell.publish(message.clone());
            }
        }
        true
    }
}
