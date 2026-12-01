//! The widget plumbing shared by the wrappers around one child
//! (`PressOutside`, `PressWatch`, `WheelGate`, `EdgePeek`).
//!
//! A [`Wrap`] keeps its state in its own tree node, with the content as that
//! node's only child. It lays out, draws, and operates as the content does;
//! its [`Hook`] sees each event before the content.

use crate::app::Message;
use iced::advanced::widget::{tree, Operation, Tree, Widget};
use iced::advanced::{layout, mouse, overlay, renderer, Clipboard, Layout, Shell};
use iced::{Element, Event, Length, Rectangle, Size, Vector};

/// What a wrapper does with the events it sees.
pub(in crate::app) trait Hook {
    /// The type of the wrapper's widget state; `()` for none. A hook with a
    /// state downcasts the `state` it is given to this type. One without
    /// shares its tag with every stateless widget, so its node can hold the
    /// state of the widget it replaced: it must not read `state`.
    type State: Default + 'static;

    /// The wrapper fills its parent, whatever size the content has.
    const FILL: bool = false;

    /// Runs before each layout of the content.
    fn before_layout(_state: &mut tree::State) {}

    /// Sees `event` before the content does. `bounds` are the wrapper's, and
    /// `operate` runs a widget operation over the content. Returns whether
    /// the content gets the event too.
    fn update(
        &mut self,
        state: &mut tree::State,
        event: &Event,
        bounds: Rectangle,
        cursor: mouse::Cursor,
        shell: &mut Shell<'_, Message>,
        operate: &mut dyn FnMut(&mut dyn Operation),
    ) -> bool;
}

pub(in crate::app) struct Wrap<'a, H> {
    pub(super) content: Element<'a, Message>,
    pub(super) hook: H,
}

impl<H: Hook> Widget<Message, iced::Theme, iced::Renderer> for Wrap<'_, H> {
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<H::State>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(H::State::default())
    }

    fn children(&self) -> Vec<Tree> {
        vec![Tree::new(&self.content)]
    }

    fn diff(&self, tree: &mut Tree) {
        tree.diff_children(std::slice::from_ref(&self.content));
    }

    fn size(&self) -> Size<Length> {
        if H::FILL {
            Size::new(Length::Fill, Length::Fill)
        } else {
            self.content.as_widget().size()
        }
    }

    fn size_hint(&self) -> Size<Length> {
        if H::FILL {
            self.size()
        } else {
            self.content.as_widget().size_hint()
        }
    }

    fn layout(
        &mut self,
        tree: &mut Tree,
        renderer: &iced::Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        H::before_layout(&mut tree.state);
        let child = self
            .content
            .as_widget_mut()
            .layout(&mut tree.children[0], renderer, limits);
        let size = if H::FILL { limits.max() } else { child.size() };
        layout::Node::with_children(size, vec![child])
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
        let (state, child) = (&mut tree.state, &mut tree.children[0]);
        let content = &mut self.content;
        let pass = self.hook.update(
            state,
            event,
            layout.bounds(),
            cursor,
            shell,
            &mut |operation| {
                content
                    .as_widget_mut()
                    .operate(child, child_layout(layout), renderer, operation);
            },
        );
        if pass {
            content.as_widget_mut().update(
                child,
                event,
                child_layout(layout),
                cursor,
                renderer,
                clipboard,
                shell,
                viewport,
            );
        }
    }

    fn mouse_interaction(
        &self,
        tree: &Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
        renderer: &iced::Renderer,
    ) -> mouse::Interaction {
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
        self.content.as_widget().draw(
            &tree.children[0],
            renderer,
            theme,
            style,
            child_layout(layout),
            cursor,
            viewport,
        );
    }

    fn overlay<'b>(
        &'b mut self,
        tree: &'b mut Tree,
        layout: Layout<'b>,
        renderer: &iced::Renderer,
        viewport: &Rectangle,
        translation: Vector,
    ) -> Option<overlay::Element<'b, Message, iced::Theme, iced::Renderer>> {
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
    layout.children().next().expect("a Wrap has one child")
}

impl<'a, H: Hook + 'a> From<Wrap<'a, H>> for Element<'a, Message> {
    fn from(wrap: Wrap<'a, H>) -> Self {
        Element::new(wrap)
    }
}
