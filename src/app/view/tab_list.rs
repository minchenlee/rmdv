//! The tab list at the top of the left panel (#90): one row per open
//! document, top to bottom, as in Arc. A row shows the file name, and its
//! full path on hover; a click shows the tab, a drag moves it, the ×
//! button or a middle click closes it.

use super::*;
use iced::widget::column;
use iced::widget::tooltip::Position;

/// Height of one tab row: a 28 px pointer target.
pub(in crate::app) const TAB_ROW_H: f32 = 28.0;

/// The list scrolls past this height, so the file tree keeps its room.
pub(in crate::app) const TAB_LIST_MAX_H: f32 = TAB_ROW_H * 10.0 + 8.0;

/// Container id of the tab list, for tests.
pub(in crate::app) const TAB_LIST_ID: &str = "tab-list";

/// Id of the tab list's scrollable, to keep the active tab in view.
pub(in crate::app) const TAB_LIST_SCROLL_ID: &str = "tab-list-scroll";

/// The list's top and bottom padding together.
pub(in crate::app) const TAB_LIST_PAD_Y: f32 = 4.0;

/// Window height the tab list's divider leaves to the header and file tree.
pub(in crate::app) const TAB_SPLIT_TREE_MIN: f32 = 220.0;

/// Container id of the divider under the tab list, for tests.
pub(in crate::app) const TAB_SPLIT_ID: &str = "tab-split";

/// Distance from one tab row's top to the next: the row and its 1 px gap.
pub(in crate::app) const TAB_ROW_PITCH: f32 = TAB_ROW_H + 1.0;

/// The tab list, or nothing while no tab is open.
pub(in crate::app) fn tab_list<'a>(app: &'a App, pal: Palette) -> Option<Element<'a, Message>> {
    if app.tabs.is_empty() {
        return None;
    }
    let mut rows = Column::new()
        .spacing(1)
        .padding(Padding::from([2.0, SIDEBAR_LIST_PAD_X]));
    for (index, tab) in app.tabs.tabs.iter().enumerate() {
        let hovered = app.tab_hovered == Some(index)
            || app.tab_press.is_some_and(|press| press.index == index);
        rows = rows.push(tab_row(
            index,
            tab,
            index == app.tabs.active,
            hovered,
            app.has_unread(&tab.path),
            pal,
        ));
    }
    let list = scrollable(rows)
        .id(iced::widget::Id::new(TAB_LIST_SCROLL_ID))
        .on_scroll(Message::TabListScrolled)
        .direction(slim_scroll_direction())
        .style(move |_, status| sleek_scrollable_style(status, pal, false));
    let divider = container(Space::new().height(1.0))
        .width(Length::Fill)
        .style(move |_| container::Style {
            background: Some(pal.border().into()),
            ..Default::default()
        });
    // The line under the list: a drag sets the list's height, a double
    // click returns it to the default.
    let split = mouse_area(
        container(divider)
            .id(iced::widget::Id::new(TAB_SPLIT_ID))
            .width(Length::Fill)
            .padding(Padding::from([6, 16])),
    )
    .interaction(iced::mouse::Interaction::ResizingVertically)
    .on_enter(Message::TabSplitHover(true))
    .on_exit(Message::TabSplitHover(false))
    .on_press(Message::TabSplitDragStart)
    .on_release(Message::TabSplitDragEnd)
    .on_double_click(Message::TabSplitReset);
    Some(
        container(column![
            container(list).max_height(app.tab_list_max_height()),
            split,
        ])
        .id(iced::widget::Id::new(TAB_LIST_ID))
        .width(Length::Fill)
        .into(),
    )
}

fn tab_row<'a>(
    index: usize,
    tab: &'a crate::tabs::Tab,
    active: bool,
    hovered: bool,
    unread: bool,
    pal: Palette,
) -> Element<'a, Message> {
    let label = container(
        text(tab.title())
            .size(13)
            .color(if active { pal.fg } else { pal.muted })
            .wrapping(text::Wrapping::None),
    )
    .width(Length::Fill)
    .clip(true);
    let close = button(icon::glyph(ic::X, 11.0, pal.subtle))
        .padding(Padding::from([3, 4]))
        .style(move |_, status| ghost_style(status, pal))
        .on_press(Message::TabClose(index));
    let content = irow![
        changes::file_icon(unread, pal),
        Space::new().width(7.0),
        label,
        close,
    ]
    // The row's full height, so the name and × centre on its middle.
    .height(Length::Fill)
    .align_y(iced::Alignment::Center);
    let background = if active {
        Some(Background::Color(pal.tree_selected_bg))
    } else if hovered {
        Some(Background::Color(pal.hover()))
    } else {
        None
    };
    let row = container(content)
        .padding(Padding {
            top: 0.0,
            right: 2.0,
            bottom: 0.0,
            left: 8.0,
        })
        .width(Length::Fill)
        .height(Length::Fixed(TAB_ROW_H))
        .style(move |_| container::Style {
            background,
            text_color: Some(pal.fg),
            border: Border {
                radius: theme::radius::SM.into(),
                ..Default::default()
            },
            ..Default::default()
        });
    // A press starts a click or a drag (the app tracks the release); the
    // pointer entering another row during a press moves the tab there.
    let row = mouse_area(row)
        .on_press(Message::TabPress(index))
        .on_enter(Message::TabEnter(index))
        .on_exit(Message::TabExit(index))
        .on_middle_press(Message::TabClose(index));
    let tip_text = if crate::app::is_scratch_path(&tab.path) {
        format!("Unsaved draft ({} to save)", crate::platform::keys("⌘S"))
    } else {
        tab.path.to_string_lossy().into_owned()
    };
    label_tip(row, tip_text, Position::Right, pal)
}
