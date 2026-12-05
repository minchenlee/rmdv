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
//!
//! A newly revealed peek slides in from the left edge over
//! [`PEEK_SLIDE`] (#90, as in Arc), and a hidden one slides back out the
//! same way (the app keeps it as content, `retract`, until the slide ends).
//! It floats over the content and never moves it; only its drawing is
//! offset while it slides. A peek sliding out takes no input.

use crate::app::Message;
use iced::advanced::widget::{tree, Operation, Tree, Widget};
use iced::advanced::{layout, mouse, overlay, renderer, Clipboard, Layout, Shell};
use iced::{Element, Event, Length, Rectangle, Size, Vector};

/// Width of the band at the left window edge.
pub(in crate::app) const EDGE_BAND_W: f32 = 5.0;

/// How long a revealed peek takes to slide in.
pub(in crate::app) const PEEK_SLIDE: std::time::Duration = std::time::Duration::from_millis(160);

/// How far left of its place the peek draws `elapsed` after it was
/// revealed: `width` at first, easing out to 0 at [`PEEK_SLIDE`].
pub(in crate::app) fn peek_slide_offset(elapsed: std::time::Duration, width: f32) -> f32 {
    let t = (elapsed.as_secs_f32() / PEEK_SLIDE.as_secs_f32()).clamp(0.0, 1.0);
    let eased = 1.0 - (1.0 - t).powi(3);
    width * (1.0 - eased)
}

/// How far left of its place a peek sliding out draws `elapsed` after it
/// started: 0 at first, easing in to `width` at [`PEEK_SLIDE`] (the slide
/// in, reversed).
pub(in crate::app) fn peek_retract_offset(elapsed: std::time::Duration, width: f32) -> f32 {
    let t = (elapsed.as_secs_f32() / PEEK_SLIDE.as_secs_f32()).clamp(0.0, 1.0);
    width * t.powi(3)
}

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

pub(in crate::app) struct EdgePeek<'a> {
    content: Element<'a, Message>,
    on_enter: Option<Message>,
    top: f32,
    /// The content is a revealed peek, and how wide it is.
    revealed: bool,
    slide_width: f32,
    /// The content is a peek sliding back out.
    retracting: bool,
}

impl<'a> EdgePeek<'a> {
    pub(in crate::app) fn new(content: impl Into<Element<'a, Message>>) -> Self {
        Self {
            content: content.into(),
            on_enter: None,
            top: 0.0,
            revealed: false,
            slide_width: 0.0,
            retracting: false,
        }
    }

    /// The content is a peek that shows now (`revealed`): it slides in
    /// from `width` left of its place when it first shows.
    pub(in crate::app) fn slide(mut self, revealed: bool, width: f32) -> Self {
        self.revealed = revealed;
        self.slide_width = width.max(0.0);
        self
    }

    /// The content is a peek sliding back out to the left edge.
    pub(in crate::app) fn retract(mut self, retracting: bool) -> Self {
        self.retracting = retracting;
        self
    }

    /// Published when the pointer enters the band; `None` turns the band off.
    pub(in crate::app) fn on_enter(mut self, message: Option<Message>) -> Self {
        self.on_enter = message;
        self
    }

    /// The band starts this far below the top, clear of the toolbar row.
    pub(in crate::app) fn top(mut self, top: f32) -> Self {
        self.top = top;
        self
    }
}

#[derive(Default)]
struct State {
    /// The pointer is in the band and its entry was handled.
    in_band: bool,
    /// A mouse button is down.
    held: bool,
    /// Where the peek is in its slide.
    slide: Slide,
}

#[derive(Default, Clone, Copy)]
enum Slide {
    /// No peek shows.
    #[default]
    Hidden,
    /// Sliding in since then; shown once the slide ends.
    In(std::time::Instant),
    /// Sliding out since then; hidden once the slide ends.
    Out(std::time::Instant),
}

impl State {
    /// How far left of its place the peek draws now.
    fn slide_offset(&self, width: f32) -> f32 {
        match self.slide {
            Slide::Hidden => width,
            Slide::In(at) => peek_slide_offset(at.elapsed(), width),
            Slide::Out(at) => peek_retract_offset(at.elapsed(), width),
        }
    }

    /// The slide is moving: frames keep coming until it ends.
    fn sliding(&self) -> bool {
        match self.slide {
            Slide::Hidden => false,
            Slide::In(at) | Slide::Out(at) => at.elapsed() < PEEK_SLIDE,
        }
    }
}

/// When a slide would have started to be at `fraction` (0 to 1) of its
/// length now, so a slide that turns around midway does not jump.
fn started_ago(fraction: f32) -> std::time::Instant {
    let now = std::time::Instant::now();
    now.checked_sub(PEEK_SLIDE.mul_f32(fraction.clamp(0.0, 1.0)))
        .unwrap_or(now)
}

impl<'a> Widget<Message, iced::Theme, iced::Renderer> for EdgePeek<'a> {
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<State>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(State::default())
    }

    fn children(&self) -> Vec<Tree> {
        vec![Tree::new(&self.content)]
    }

    fn diff(&self, tree: &mut Tree) {
        // The view rebuilt: a peek that shows now for the first time starts
        // its slide before it is drawn once.
        let state = tree.state.downcast_mut::<State>();
        let width = self.slide_width.max(1.0);
        // Where the peek is now, as a share of its width off to the left.
        let hidden_share = (state.slide_offset(width) / width).clamp(0.0, 1.0);
        state.slide = match (self.revealed, self.retracting, state.slide) {
            (true, _, Slide::Hidden) => Slide::In(std::time::Instant::now()),
            // Turning around: continue from where the peek is.
            (true, _, Slide::Out(_)) => Slide::In(started_ago(1.0 - (hidden_share).cbrt())),
            (true, _, slide @ Slide::In(_)) => slide,
            (false, true, Slide::In(_)) => Slide::Out(started_ago(hidden_share.cbrt())),
            (false, true, slide) => slide,
            (false, false, _) => Slide::Hidden,
        };
        tree.diff_children(std::slice::from_ref(&self.content));
    }

    fn size(&self) -> Size<Length> {
        Size::new(Length::Fill, Length::Fill)
    }

    fn layout(
        &mut self,
        tree: &mut Tree,
        renderer: &iced::Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        let child = self
            .content
            .as_widget_mut()
            .layout(&mut tree.children[0], renderer, limits);
        layout::Node::with_children(limits.max(), vec![child])
    }

    fn operate(
        &mut self,
        tree: &mut Tree,
        layout: Layout<'_>,
        renderer: &iced::Renderer,
        operation: &mut dyn Operation,
    ) {
        self.content.as_widget_mut().operate(
            &mut tree.children[0],
            child_layout(layout),
            renderer,
            operation,
        );
    }

    fn update(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        renderer: &iced::Renderer,
        clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, Message>,
        viewport: &Rectangle,
    ) {
        let state = tree.state.downcast_mut::<State>();
        // Keep drawing frames while the peek slides in or out.
        if state.sliding() {
            shell.request_redraw();
        }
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
        let bounds = layout.bounds();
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
        // A peek sliding out is only a picture of itself.
        if self.retracting {
            return;
        }
        self.content.as_widget_mut().update(
            &mut tree.children[0],
            event,
            child_layout(layout),
            cursor,
            renderer,
            clipboard,
            shell,
            viewport,
        );
    }

    fn mouse_interaction(
        &self,
        tree: &Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
        renderer: &iced::Renderer,
    ) -> mouse::Interaction {
        if self.retracting {
            return mouse::Interaction::None;
        }
        self.content.as_widget().mouse_interaction(
            &tree.children[0],
            child_layout(layout),
            cursor,
            viewport,
            renderer,
        )
    }

    fn draw(
        &self,
        tree: &Tree,
        renderer: &mut iced::Renderer,
        theme: &iced::Theme,
        style: &renderer::Style,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        use iced::advanced::Renderer as _;
        let offset = tree
            .state
            .downcast_ref::<State>()
            .slide_offset(self.slide_width);
        let draw = |renderer: &mut iced::Renderer| {
            self.content.as_widget().draw(
                &tree.children[0],
                renderer,
                theme,
                style,
                child_layout(layout),
                cursor,
                viewport,
            );
        };
        if offset >= self.slide_width && self.slide_width > 0.0 {
            // Fully off to the left (a slide out that ended).
        } else if offset > 0.0 {
            renderer.with_translation(Vector::new(-offset, 0.0), draw);
        } else {
            draw(renderer);
        }
    }

    fn overlay<'b>(
        &'b mut self,
        tree: &'b mut Tree,
        layout: Layout<'b>,
        renderer: &iced::Renderer,
        viewport: &Rectangle,
        translation: Vector,
    ) -> Option<overlay::Element<'b, Message, iced::Theme, iced::Renderer>> {
        // No tooltip or menu outlives the peek it came from.
        if self.retracting {
            return None;
        }
        self.content.as_widget_mut().overlay(
            &mut tree.children[0],
            child_layout(layout),
            renderer,
            viewport,
            translation,
        )
    }
}

fn child_layout(layout: Layout<'_>) -> Layout<'_> {
    layout.children().next().expect("EdgePeek has one child")
}

impl<'a> From<EdgePeek<'a>> for Element<'a, Message> {
    fn from(peek: EdgePeek<'a>) -> Self {
        Element::new(peek)
    }
}
