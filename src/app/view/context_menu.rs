//! The context menu layer (MDV-048 P6): a clear backdrop that closes the
//! menu on any press outside it, and the menu itself at the pointer.

use super::menu_sink::MenuSink;
use super::*;
use iced::Vector;

/// Container id of the open context menu's panel.
pub(in crate::app) const CONTEXT_MENU_ID: &str = "context-menu";
/// Label font size in floating menus and toolbars.
pub(in crate::app) const MENU_LABEL_SIZE: f32 = 13.0;
/// Secondary hint / shortcut font size in floating menus.
pub(in crate::app) const MENU_HINT_SIZE: f32 = 12.0;
/// Inner padding of one menu row.
pub(in crate::app) const MENU_ITEM_PADDING: Padding = Padding {
    top: 3.0,
    right: 10.0,
    bottom: 3.0,
    left: 10.0,
};

/// Shared opaque container style for floating menus (context menu,
/// block menu, `/` menu, selection toolbar, Turn into, and ⌘K link editor).
pub(in crate::app) fn floating_menu_panel_style(pal: Palette) -> container::Style {
    container::Style {
        background: Some(pal.floating_menu_bg().into()),
        border: Border {
            color: pal.border(),
            width: 1.0,
            radius: theme::radius::MD.into(),
        },
        shadow: theme::shadow::MENU,
        ..Default::default()
    }
}

/// Label and right-side hint colors for one floating menu item.
pub(in crate::app) fn floating_menu_item_colors(
    enabled: bool,
    highlighted: bool,
    pal: Palette,
) -> (Color, Color) {
    if highlighted {
        (pal.accent_fg, pal.accent_fg)
    } else if enabled {
        (pal.floating_menu_fg(), pal.floating_menu_muted())
    } else {
        (pal.subtle, pal.subtle)
    }
}

fn floating_menu_style_for_active(enabled: bool, active: bool, pal: Palette) -> button::Style {
    let (fg, _) = floating_menu_item_colors(enabled, active, pal);
    button::Style {
        background: active.then(|| Background::Color(pal.accent)),
        text_color: fg,
        border: Border {
            radius: theme::radius::XS.into(),
            ..Default::default()
        },
        ..Default::default()
    }
}

/// Button style for a keyboard-selectable floating menu row (context menu,
/// block menu, submenu, or `/` menu): hover updates `highlighted` via app
/// state, so widget hover never lights a second row alongside keyboard focus.
pub(in crate::app) fn floating_menu_item_style(
    enabled: bool,
    highlighted: bool,
    pal: Palette,
) -> button::Style {
    floating_menu_style_for_active(enabled, enabled && highlighted, pal)
}

/// Button style for a floating toolbar button without keyboard selection,
/// lighting on pointer hover/press as well as active state while keeping
/// `text_color` synced.
pub(in crate::app) fn floating_menu_hover_button_style(
    enabled: bool,
    active: bool,
    status: button::Status,
    pal: Palette,
) -> button::Style {
    let lit =
        enabled && (active || matches!(status, button::Status::Hovered | button::Status::Pressed));
    floating_menu_style_for_active(enabled, lit, pal)
}

/// The open menu over the whole window. A press outside the menu (left,
/// right, or middle) closes it and goes no further; the wheel, hover, and
/// cursor shape stop at the backdrop too, as while a native menu tracks.
/// Keys stop here as well: the key subscription gives them to the menu,
/// and a field focused underneath must not also take them.
pub(in crate::app) fn context_menu_layer<'a>(
    menu: &'a ContextMenu,
    pal: Palette,
) -> Element<'a, Message> {
    let backdrop = mouse_area(Space::new().width(Length::Fill).height(Length::Fill))
        .interaction(iced::mouse::Interaction::Idle)
        .on_press(Message::ContextMenuClose)
        .on_right_press(Message::ContextMenuClose)
        .on_middle_press(Message::ContextMenuClose);
    // Laid out against the window, so the menu can flip and stay inside it.
    let placed = iced::widget::responsive(move |window| {
        let origin = context_menu_origin(menu.at, menu.size(), window);
        let main = iced::widget::pin(context_menu_panel(
            &menu.entries,
            menu.highlighted,
            false,
            Some(CONTEXT_MENU_ID),
            pal,
        ))
        .x(origin.x)
        .y(origin.y);
        if let Some(sub_items) = menu.submenu_entries() {
            let sub_size = context_menu::menu_box_size(sub_items);
            let mut sub_x = origin.x + context_menu::MENU_WIDTH - 2.0;
            if sub_x + sub_size.width > window.width - 6.0 {
                sub_x = (origin.x - sub_size.width + 2.0).max(6.0);
            }
            let sub_y = (origin.y + menu.submenu_top_offset())
                .min((window.height - sub_size.height - 6.0).max(6.0));
            let sub = iced::widget::pin(context_menu_panel(
                sub_items,
                menu.submenu_highlighted,
                true,
                None,
                pal,
            ))
            .x(sub_x)
            .y(sub_y);
            stack![main, sub].into()
        } else {
            main.into()
        }
    });
    MenuSink::new(stack![backdrop, placed]).into()
}

fn context_menu_panel<'a>(
    entries: &'a [MenuEntry],
    highlighted: Option<usize>,
    is_submenu: bool,
    id: Option<&'static str>,
    pal: Palette,
) -> Element<'a, Message> {
    let mut list = Column::new().width(Length::Fill);
    // Each item's top edge in the panel, so its hover reports the pointer in
    // one frame for the whole menu.
    let mut top = context_menu::MENU_PAD;
    for (index, entry) in entries.iter().enumerate() {
        list = list.push(match entry {
            MenuEntry::Item {
                label,
                shortcut,
                message,
            } => menu_item(
                index,
                Vector::new(context_menu::MENU_PAD, top),
                label,
                *shortcut,
                false,
                is_submenu,
                message.is_some(),
                highlighted == Some(index),
                pal,
            ),
            MenuEntry::Submenu { label, items } => menu_item(
                index,
                Vector::new(context_menu::MENU_PAD, top),
                label,
                None,
                true,
                is_submenu,
                items.iter().any(MenuEntry::enabled),
                highlighted == Some(index),
                pal,
            ),
            MenuEntry::Separator => menu_separator(pal),
        });
        top += entry.height();
    }
    let mut panel = container(list)
        .padding(context_menu::MENU_PAD)
        .width(Length::Fixed(context_menu::MENU_WIDTH))
        .style(move |_| floating_menu_panel_style(pal));
    if let Some(id) = id {
        panel = panel.id(iced::widget::Id::new(id));
    }
    // Opaque: a press on the menu (a disabled item, the padding) never
    // reaches the backdrop.
    iced::widget::opaque(panel)
}

fn menu_item<'a>(
    index: usize,
    offset: Vector,
    label: &'a str,
    shortcut: Option<&'static str>,
    has_submenu: bool,
    is_submenu: bool,
    enabled: bool,
    highlighted: bool,
    pal: Palette,
) -> Element<'a, Message> {
    let (fg, hint) = floating_menu_item_colors(enabled, highlighted, pal);
    let mut content = irow![
        text(label)
            .size(MENU_LABEL_SIZE)
            .color(fg)
            .wrapping(text::Wrapping::None),
        Space::new().width(Length::Fill),
    ]
    .align_y(iced::Alignment::Center);
    if has_submenu {
        content = content.push(
            text(ic::CHEVRON_RIGHT)
                .font(crate::icon::font())
                .size(MENU_HINT_SIZE)
                .color(hint),
        );
    } else if let Some(shortcut) = shortcut {
        content = content.push(
            text(crate::platform::keys(shortcut))
                .size(MENU_HINT_SIZE)
                .color(hint)
                .shaping(text::Shaping::Advanced),
        );
    }
    let choose_msg = if is_submenu {
        Message::ContextMenuSubChoose(index)
    } else {
        Message::ContextMenuChoose(index)
    };
    let item = button(content)
        .padding(MENU_ITEM_PADDING)
        .width(Length::Fill)
        .height(Length::Fixed(context_menu::MENU_ITEM_H))
        .style(move |_, _| floating_menu_item_style(enabled, highlighted, pal))
        .on_press_maybe(enabled.then_some(choose_msg));
    if !enabled {
        return item.into();
    }
    // Always a MouseArea, so a highlight change keeps the item's state. The
    // highlighted item reports no moves: they would change nothing, and each
    // message rebuilds the whole view.
    let area = mouse_area(item);
    if highlighted {
        area.into()
    } else if is_submenu {
        area.on_move(move |at| Message::ContextMenuSubHover(index, at + offset))
            .into()
    } else {
        area.on_move(move |at| Message::ContextMenuHover(index, at + offset))
            .into()
    }
}

fn menu_separator<'a>(pal: Palette) -> Element<'a, Message> {
    let line = container(Space::new().width(Length::Fill).height(Length::Fixed(1.0)))
        .width(Length::Fill)
        .style(move |_| container::Style {
            background: Some(pal.border().into()),
            ..Default::default()
        });
    container(line)
        .padding(Padding::from([4, 10]))
        .height(Length::Fixed(context_menu::MENU_SEPARATOR_H))
        .into()
}
