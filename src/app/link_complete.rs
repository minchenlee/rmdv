//! Link completion in the source editor: after `[[` or `](` a popup lists
//! the workspace's files, and after `#` this document's headings
//! ([`crate::link_complete`]). ↑/↓ move, Enter or Tab inserts, Esc closes.

use super::*;
use crate::link_complete::{self as lc, Item};
use iced::widget::text_editor::{Action, Edit, Motion};

/// The open popup.
#[derive(Debug, Clone)]
pub(super) struct LinkComplete {
    pub(super) items: Vec<Item>,
    pub(super) selected: usize,
    /// Characters before the cursor that an insert replaces (the query).
    replace_chars: usize,
}

impl App {
    /// Open, update or close the popup for the text before the cursor.
    /// Called after every editor action.
    pub(super) fn refresh_link_complete(&mut self) {
        self.link_complete = self.link_complete_now();
    }

    fn link_complete_now(&self) -> Option<LinkComplete> {
        if self.view_mode != ViewMode::Raw {
            return None;
        }
        let ed = self.editor.as_ref()?;
        let cursor = ed.cursor();
        if cursor.selection.is_some() {
            return None;
        }
        let line = ed.line(cursor.position.line)?;
        let col = cursor.position.column.min(line.text.len());
        let before = line.text.get(..col)?;
        let trigger = lc::trigger(before)?;
        // Headings of the text being edited, not of the last parse.
        let titles = if trigger.query.starts_with('#') {
            lc::headings_in(&ed.text())
        } else {
            Vec::new()
        };
        let headings: Vec<&str> = titles.iter().map(String::as_str).collect();
        let items = lc::items(
            &trigger,
            &self.workspace_files,
            self.file.as_deref(),
            &headings,
        );
        if items.is_empty() {
            return None;
        }
        // Keep the highlighted row while it is still listed.
        let selected = self
            .link_complete
            .as_ref()
            .and_then(|old| old.items.get(old.selected))
            .and_then(|was| items.iter().position(|i| i == was))
            .unwrap_or(0);
        Some(LinkComplete {
            items,
            selected,
            replace_chars: trigger.query.chars().count(),
        })
    }

    pub(super) fn link_complete_move(&mut self, by: i32) -> Task<Message> {
        if let Some(lc) = self.link_complete.as_mut() {
            let n = lc.items.len() as i32;
            lc.selected = (lc.selected as i32 + by).rem_euclid(n.max(1)) as usize;
        }
        Task::none()
    }

    /// Replace the query with suggestion `index`; one undo step.
    pub(super) fn link_complete_accept(&mut self, index: Option<usize>) -> Task<Message> {
        let Some(shown) = self.link_complete.take() else {
            return Task::none();
        };
        let Some(chosen) = shown.items.get(index.unwrap_or(shown.selected)) else {
            return Task::none();
        };
        // The text may have changed since the popup drew (an undo): take
        // the query as it is now, and only if it still offers that item.
        let Some(lc) = self.link_complete_now() else {
            return Task::none();
        };
        let Some(item) = lc.items.iter().find(|i| *i == chosen) else {
            self.link_complete = Some(lc);
            return Task::none();
        };
        let mut insert = item.insert.clone();
        // A closer already after the cursor (`[[|]]`, typed by an editor
        // that pairs brackets) is not doubled.
        if let Some(ed) = self.editor.as_ref() {
            let cursor = ed.cursor();
            if let Some(line) = ed.line(cursor.position.line) {
                let after = line.text.get(cursor.position.column..).unwrap_or("");
                for closer in ["]]", ")"] {
                    if insert.ends_with(closer) && after.starts_with(closer) {
                        insert.truncate(insert.len() - closer.len());
                    }
                }
            }
        }
        for _ in 0..lc.replace_chars {
            let _ = self.update(Message::EditorAction(Action::Select(Motion::Left)));
        }
        let task = self.update(Message::EditorAction(Action::Edit(Edit::Paste(
            std::sync::Arc::new(insert),
        ))));
        // The insert closed the link; nothing more to complete.
        self.link_complete = None;
        Task::batch([task, iced::widget::operation::focus(Self::editor_id())])
    }

    /// The popup, bottom left over the editor, above the status bar.
    pub(super) fn link_complete_layer(&self, pal: Palette, left: f32) -> Element<'_, Message> {
        use iced::widget::{button, column, container, row, text as text_w};
        let Some(lc) = self.link_complete.as_ref() else {
            return Space::new().into();
        };
        if self.view_mode != ViewMode::Raw {
            return Space::new().into();
        }
        let mut list = column![].spacing(2);
        for (i, item) in lc.items.iter().enumerate() {
            let selected = i == lc.selected;
            let label = row![
                text_w(item.label.clone())
                    .size(13.0)
                    .color(pal.fg)
                    .wrapping(iced::widget::text::Wrapping::None),
                text_w(item.detail.clone())
                    .size(11.5)
                    .color(pal.muted)
                    .wrapping(iced::widget::text::Wrapping::None),
            ]
            .spacing(10)
            .align_y(iced::alignment::Vertical::Center);
            list = list.push(
                button(label)
                    .padding([4, 10])
                    .width(Length::Fill)
                    .on_press(Message::LinkCompletePick(i))
                    .style(move |_, status| {
                        let hot = selected || matches!(status, button::Status::Hovered);
                        button::Style {
                            background: hot.then(|| pal.selection.into()),
                            text_color: pal.fg,
                            border: Border {
                                radius: theme::radius::SM.into(),
                                ..Default::default()
                            },
                            ..Default::default()
                        }
                    }),
            );
        }
        let hint = text_w("↑↓ choose · Enter insert · Esc close")
            .size(11.0)
            .color(pal.subtle);
        let card = container(column![list, hint].spacing(6))
            .padding(6)
            .width(Length::Fixed(380.0))
            .clip(true)
            .style(move |_| container::Style {
                background: Some(pal.popover().into()),
                border: Border {
                    color: pal.border(),
                    width: 1.0,
                    radius: theme::radius::MD.into(),
                },
                shadow: theme::shadow::HINT,
                ..Default::default()
            });
        container(card)
            .width(Length::Fill)
            .height(Length::Fill)
            .padding(Padding {
                top: 0.0,
                right: 0.0,
                bottom: 40.0,
                left: left + 64.0,
            })
            .align_x(iced::alignment::Horizontal::Left)
            .align_y(iced::alignment::Vertical::Bottom)
            .into()
    }
}
