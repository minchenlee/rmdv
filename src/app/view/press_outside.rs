//! Reports a press outside its content (MDV-048 P6). The file tree's inline
//! rename field cancels on one, as a Finder rename does when the field
//! loses focus; Iced's `text_input` reports no blur of its own.

use super::wrap::{Hook, Wrap};
use crate::app::Message;
use iced::advanced::widget::{tree, Operation};
use iced::advanced::{mouse, Shell};
use iced::{Element, Event, Rectangle};

/// Wraps `content`; any mouse press outside it publishes `on_outside`. The
/// press itself goes on to whatever is under the pointer.
pub(in crate::app) type PressOutside<'a> = Wrap<'a, Outside>;

pub(in crate::app) struct Outside {
    on_outside: Message,
}

impl<'a> PressOutside<'a> {
    pub(in crate::app) fn new(
        content: impl Into<Element<'a, Message>>,
        on_outside: Message,
    ) -> Self {
        Self {
            content: content.into(),
            hook: Outside { on_outside },
        }
    }
}

impl Hook for Outside {
    type State = ();

    fn update(
        &mut self,
        _state: &mut tree::State,
        event: &Event,
        bounds: Rectangle,
        cursor: mouse::Cursor,
        shell: &mut Shell<'_, Message>,
        _operate: &mut dyn FnMut(&mut dyn Operation),
    ) -> bool {
        // A pointer over a scrollbar or outside a scrollable arrives here
        // levitated or unavailable: not over the content either.
        if matches!(event, Event::Mouse(mouse::Event::ButtonPressed(_))) && !cursor.is_over(bounds)
        {
            shell.publish(self.on_outside.clone());
        }
        true
    }
}
