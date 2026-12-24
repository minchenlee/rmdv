//! The dots in the sidebar, and over the document: the pill that walks from
//! change to change, and the card with the text from before.

use super::compare::Look;
use super::*;
use crate::app::view::{
    action_tip, floating_menu_panel_style, ghost_lu, ghost_style, reader_tip,
    sleek_scrollable_style, slim_scroll_direction,
};
use crate::fonts;
use iced::widget::{button, container, rich_text, scrollable, span, text, Column, Space};

/// The room a file's icon takes in the sidebar; the dot has its middle.
const ICON: f32 = 13.0;
const DOT: f32 = 7.0;
/// The dot on a folder's icon.
const BADGE: f32 = 5.0;

const PILL_BOTTOM: f32 = 16.0;
/// In a reading area narrower than this it stays clear of the word count in
/// the corner, too.
const NARROW: f32 = 720.0;
const PILL_ABOVE: f32 = 52.0;
/// "123 of 456".
const LABEL_W: f32 = 84.0;
/// The pill and the room around it, for the card to stay clear of.
const PILL_ROOM: f32 = 64.0;

const CARD_W: f32 = 640.0;
const CARD_H: f32 = 340.0;
const CARD_PAD: f32 = 12.0;
const CARD_GAP: f32 = 8.0;
/// The card is under the change where it has this much room.
const CARD_ROOM: f32 = 180.0;
/// The least room for a card.
const CARD_LEAST: f32 = 90.0;
/// A longer passage ends in "…": the card is for a look.
const MOST_TEXT: usize = 20_000;
const CARD_LINE: f32 = 1.55;

type Words<'a> = iced::advanced::text::Span<'a, Message, iced::Font>;

fn dot<'a>(size: f32, color: Color) -> Element<'a, Message> {
    container(Space::new())
        .width(size)
        .height(size)
        .style(move |_| container::Style {
            background: Some(color.into()),
            border: Border {
                radius: (size / 2.0).into(),
                ..Default::default()
            },
            ..Default::default()
        })
        .into()
}

/// A document's place for its icon: the dot when something in it is unread.
pub(in crate::app) fn file_icon<'a>(unread: bool, pal: Palette) -> Element<'a, Message> {
    if !unread {
        return icon::glyph(ic::FILE_TEXT, ICON, pal.subtle).into();
    }
    container(dot(DOT, pal.accent))
        .center_x(ICON)
        .center_y(ICON)
        .into()
}

/// A folder's icon, with a dot when a closed folder holds something unread.
pub(in crate::app) fn folder_icon<'a>(
    open: bool,
    unread: bool,
    pal: Palette,
) -> Element<'a, Message> {
    let glyph = if open { ic::FOLDER_OPEN } else { ic::FOLDER };
    let glyph = icon::glyph(glyph, ICON, pal.subtle);
    badged(glyph, !open && unread, Padding::ZERO, pal)
}

/// `icon` with a dot on its lower right corner when something in it is
/// unread. `padding` is the room the icon has around it.
pub(in crate::app) fn badged<'a>(
    icon: impl Into<Element<'a, Message>>,
    unread: bool,
    padding: Padding,
    pal: Palette,
) -> Element<'a, Message> {
    if !unread {
        return icon.into();
    }
    let badge = container(dot(BADGE, pal.accent))
        .padding(padding)
        .align_right(Length::Fill)
        .align_bottom(Length::Fill);
    iced::widget::stack![icon.into(), badge].into()
}

impl App {
    /// The pill that goes through the changes, at the bottom of the reading
    /// area, which starts at `left`.
    pub(in crate::app) fn change_pill(&self, pal: Palette, left: f32) -> Element<'_, Message> {
        let Some(pill) = self.pill() else {
            return Space::new().into();
        };
        let layer = iced::widget::responsive(move |area| {
            // Its buttons stay under the pointer: the label has a fixed
            // width, and what comes and goes is beside the pill.
            let mut stepper = iced::widget::row![].align_y(iced::Alignment::Center);
            let label = text(pill.label.clone()).size(12.5).color(pal.fg);
            stepper = if pill.steps {
                stepper
                    .push(step(ic::CHEVRON_UP, "Previous Change", "⇧N", -1, pal))
                    .push(container(label).center_x(LABEL_W))
                    .push(step(ic::CHEVRON_DOWN, "Next Change", "N", 1, pal))
            } else {
                stepper.push(container(label).padding(Padding::from([5, 10])))
            };
            let beside: Element<'_, Message> = if let Some(next) = pill.next {
                let name = next.file_name().unwrap_or_default().to_string_lossy();
                let name = crate::compat::display_file_name(&name);
                let label = format!("Next: {}", shortened(&name, 28));
                island(pill_button(label, ChangesMessage::NextFile, pal), pal)
            } else if pill.more {
                let read = pill_button("Mark as Read".into(), ChangesMessage::ReadOpen, pal);
                island(read, pal)
            } else {
                Space::new().into()
            };
            let row = iced::widget::row![
                Space::new().width(Length::Fill),
                island(stepper, pal),
                container(beside)
                    .padding(Padding::default().left(8))
                    .width(Length::Fill),
            ]
            .align_y(iced::Alignment::Center);
            let bottom = if area.width < NARROW {
                PILL_ABOVE
            } else {
                PILL_BOTTOM
            };
            container(row)
                .padding(Padding::default().bottom(bottom))
                .align_bottom(Length::Fill)
                .into()
        });
        container(layer)
            .padding(Padding::default().left(left))
            .into()
    }

    /// The card with what the current change said before, over the document.
    pub(in crate::app) fn before_card(&self) -> Option<Element<'_, Message>> {
        let (open, marked, rd) = self.open_changes()?;
        let k = open.current.filter(|k| open.card && marked.opens(*k))?;
        let at = rd.view.change_box(k)?;
        let left = (rd.view.column_x() - CARD_PAD).max(CARD_GAP);
        let card = iced::widget::responsive(move |window| {
            let width = (window.width - left - CARD_GAP).min(CARD_W);
            let floor = window.height - PILL_ROOM;
            let (top, end) = (at.y + at.height + CARD_GAP, at.y - CARD_GAP);
            let (below, above) = (floor - top, end - CARD_GAP);
            // Under the change, or above it, or for a change as long as the
            // window over its end.
            let (at, height) = if below >= CARD_ROOM || (below >= CARD_LEAST && below >= above) {
                (Ok(top), below)
            } else if above >= CARD_LEAST {
                (Err(end), above)
            } else {
                (Err(floor), window.height * 0.45)
            };
            let card = iced::widget::opaque(self.card(marked, k, height.min(CARD_H)));
            let place = container(container(card).width(width));
            match at {
                Ok(top) => place.padding(Padding::default().left(left).top(top)).into(),
                Err(end) => place
                    .padding(Padding::default().left(left))
                    .align_bottom(end)
                    .into(),
            }
        });
        Some(card.into())
    }

    fn card<'a>(&'a self, marked: &'a Marked, k: usize, height: f32) -> Element<'a, Message> {
        let pal = self.palette;
        let change = &marked.changes[k];
        let removed = change.places.iter().any(|place| place.part.removed());
        let title = if removed { "Removed" } else { "Before" };
        let mut head = iced::widget::row![
            text(title).size(12).color(pal.floating_menu_muted()),
            Space::new().width(Length::Fill)
        ]
        .align_y(iced::Alignment::Center);
        if marked.base.text.is_some() {
            head = head.push(reader_tip(
                ghost_lu(ic::COPY, pal).on_press(Message::Changes(ChangesMessage::CopyBefore)),
                "Copy as Markdown",
                iced::widget::tooltip::Position::Top,
                pal,
            ));
        }
        head = head.push(ghost_lu(ic::X, pal).on_press(Message::Changes(ChangesMessage::Leave)));
        let mut body = Column::new().spacing(6).width(Length::Fill);
        let mut room = MOST_TEXT;
        for passage in &change.before {
            body = body.push(passage_view(passage, room, pal));
            room = room.saturating_sub(passage.text.len());
            if room == 0 {
                break;
            }
        }
        if change.before.is_empty() {
            let note = "The earlier text was not kept. rmdv keeps it for files you have opened.";
            body = body.push(text(note).size(13).color(pal.floating_menu_muted()));
        }
        let body = scrollable(container(body).padding(Padding {
            right: CARD_PAD,
            bottom: CARD_PAD,
            ..Padding::ZERO
        }))
        .direction(slim_scroll_direction())
        .style(move |_, status| sleek_scrollable_style(status, pal, false));
        container(iced::widget::column![head, body].spacing(2))
            .padding(Padding {
                top: 4.0,
                right: 4.0,
                bottom: 0.0,
                left: CARD_PAD,
            })
            .width(Length::Fill)
            .max_height(height)
            .style(move |_| floating_menu_panel_style(pal))
            .into()
    }
}

fn step<'a>(
    glyph: char,
    name: &'a str,
    key: &'a str,
    dir: i8,
    pal: Palette,
) -> Element<'a, Message> {
    action_tip(
        ghost_lu(glyph, pal).on_press(Message::Changes(ChangesMessage::Step(dir))),
        name,
        Some(key),
        iced::widget::tooltip::Position::Top,
        pal,
    )
}

fn island<'a>(content: impl Into<Element<'a, Message>>, pal: Palette) -> Element<'a, Message> {
    let island = container(content)
        .padding(4)
        .style(move |_| container::Style {
            background: Some(pal.popover().into()),
            border: Border {
                color: pal.border(),
                width: 1.0,
                radius: theme::radius::PILL.into(),
            },
            shadow: theme::shadow::HINT,
            ..Default::default()
        });
    iced::widget::opaque(island)
}

fn pill_button<'a>(label: String, press: ChangesMessage, pal: Palette) -> Element<'a, Message> {
    button(text(label).size(12.5).wrapping(text::Wrapping::None))
        .padding(Padding::from([5, 10]))
        .style(move |_, status| button::Style {
            text_color: pal.accent,
            ..ghost_style(status, pal)
        })
        .on_press(Message::Changes(press))
        .into()
}

/// `name` with its middle left out when it is longer than `most` characters.
fn shortened(name: &str, most: usize) -> String {
    let n = name.chars().count();
    if n <= most {
        return name.to_string();
    }
    let tail = most / 2 - 1;
    let start: String = name.chars().take(most - tail - 1).collect();
    let end: String = name.chars().skip(n - tail).collect();
    format!("{start}…{end}")
}

/// One passage as the document showed it, the words that are gone tinted.
fn passage_view(passage: &Passage, most: usize, pal: Palette) -> Element<'_, Message> {
    let code = matches!(passage.look, Look::Code | Look::Source);
    let heading = passage.look == Look::Heading;
    let size = if code { 12.5 } else { 14.0 };
    let mut end = passage.text.len().min(most);
    while !passage.text.is_char_boundary(end) {
        end -= 1;
    }
    let mut spans: Vec<Words<'_>> = Vec::new();
    let mut push = |range: Range<usize>, gone: bool| {
        // Between two cells of a table row, a rule.
        for (i, cell) in passage.text[range].split('\t').enumerate() {
            if i > 0 {
                spans.push(span("  │  ").color(pal.floating_menu_muted()));
            }
            in_faces(cell, code, heading, |words| {
                spans.push(if gone {
                    words.background(pal.removed_tint())
                } else {
                    words
                });
            });
        }
    };
    let mut at = 0;
    for gone in &passage.gone {
        let (from, to) = (gone.start.clamp(at, end), gone.end.clamp(at, end));
        push(at..from, false);
        push(from..to, true);
        at = to;
    }
    push(at..end, false);
    if end < passage.text.len() {
        spans.push(span("…"));
    }
    let words = rich_text(spans)
        .size(size)
        .line_height(CARD_LINE)
        .font(iced::Font::with_name("Inter"))
        .color(pal.floating_menu_fg())
        .width(Length::Fill);
    match &passage.look {
        Look::Item(marker) => iced::widget::row![
            text(marker.as_str())
                .size(size)
                .line_height(CARD_LINE)
                .color(pal.floating_menu_muted()),
            words
        ]
        .spacing(6)
        .into(),
        _ => words.into(),
    }
}

/// `text` in the faces that the document sets it in: Chinese in the bundled
/// ones, as another face would draw some characters another way.
fn in_faces<'a>(text: &'a str, code: bool, heading: bool, mut push: impl FnMut(Words<'a>)) {
    use iced::font::Weight;
    let mut set = |part: &'a str, mut font: iced::Font, weight: Weight| {
        if heading {
            font.weight = weight;
        }
        push(span(part).font(font));
    };
    crate::render::for_text_runs(text, |run, cjk| {
        if !cjk && code {
            set(run, fonts::MONO, Weight::Normal);
        } else if !cjk {
            set(run, iced::Font::with_name("Inter"), Weight::Semibold);
        } else if code {
            for (part, sc) in fonts::sc_segments(run) {
                let face = if sc {
                    fonts::CjkFace::Sc
                } else {
                    fonts::CjkFace::Tc
                };
                set(part, iced::Font::with_name(face.family()), Weight::Normal);
            }
        } else {
            for (part, face) in fonts::cjk_segments(run) {
                set(part, iced::Font::with_name(face.family()), Weight::Bold);
            }
        }
    });
}
