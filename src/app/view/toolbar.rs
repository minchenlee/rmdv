//! The top toolbar: sidebar toggle, New File, file name with its dirty dot,
//! the Read / Edit / Mind Map switch (icons), the Mindmap's parent folder and
//! panel toggle while it shows, and Save, Find, Command Palette, Theme,
//! Settings.
//! In the Mindmap the file name grows into "folder › file", and the part not
//! on screen switches level.
//! Every action here also has a keyboard shortcut; the toolbar is the pointer
//! path to it.

use super::*;
// Explicit import: the `column!` macro is otherwise ambiguous between the glob
// import and iced's exported macro.
use iced::widget::column;
use iced::widget::tooltip::Position;

/// Toolbar height.
pub(in crate::app) const TOOLBAR_H: f32 = 32.0;
/// Height of the top band that reveals the hover toolbar. It is a little
/// taller than the toolbar, so the pointer finds it without aiming.
pub(in crate::app) const TOOLBAR_BAND_H: f32 = 40.0;
/// How long the hover toolbar stays after the pointer leaves its band.
pub(in crate::app) const TOOLBAR_HIDE_DELAY: std::time::Duration =
    std::time::Duration::from_millis(500);

/// Space the toolbar leaves at its left edge. On macOS the traffic lights
/// sit over the top-left of the window while it is not fullscreen.
pub(in crate::app) fn toolbar_left_inset(at_window_edge: bool, fullscreen: bool) -> f32 {
    #[cfg(target_os = "macos")]
    {
        if at_window_edge && !fullscreen {
            return 80.0;
        }
    }
    let _ = (at_window_edge, fullscreen);
    10.0
}

/// How the toolbar sits: its fill, whether its top-left corner follows the
/// reader panel's rounded corner, and whether a hairline closes it off from
/// content that scrolls under it.
pub(in crate::app) struct ToolbarLook {
    pub(in crate::app) fill: Color,
    pub(in crate::app) left_inset: f32,
    pub(in crate::app) corner_radius: f32,
    pub(in crate::app) hairline: bool,
}

pub(in crate::app) fn toolbar<'a>(
    app: &'a App,
    pal: Palette,
    look: ToolbarLook,
) -> Element<'a, Message> {
    let pal = app.window_chrome(pal);
    let full_mindmap = app.full_mindmap.is_some();
    let has_file = app.file.is_some();
    let sidebar_visible = !full_mindmap && app.sidebar_open && app.workspace.is_some();

    // Left: the sidebar toggle while the sidebar is hidden (its header has
    // its own Hide button), Back and Forward through navigation history, and
    // the New File button.
    let mut left = irow![].spacing(2).align_y(iced::Alignment::Center);
    if app.workspace.is_some() && !full_mindmap && !sidebar_visible {
        let show = tool_button(
            ic::PANEL_LEFT_OPEN,
            Some(Message::ToggleSidebar),
            false,
            pal,
        );
        // The dots are in there, out of sight.
        let unread = app.unread_elsewhere();
        left = left.push(action_tip(
            changes::badged(show, unread, Padding::from([6, 7]), pal),
            "Show Sidebar",
            Some("⌘B"),
            Position::Bottom,
            pal,
        ));
    }
    for (dir, glyph, action, key) in [
        (HistoryDir::Back, ic::CHEVRON_LEFT, "Go Back", "⌘["),
        (HistoryDir::Forward, ic::CHEVRON_RIGHT, "Go Forward", "⌘]"),
    ] {
        left = left.push(action_tip(
            tool_button(
                glyph,
                app.can_go(dir).then_some(Message::HistoryGo(dir)),
                false,
                pal,
            ),
            action,
            Some(key),
            Position::Bottom,
            pal,
        ));
    }
    left = left.push(Space::new().width(4.0)).push(action_tip(
        text_tool_button(ic::PLUS, "New", Some(Message::NewFile), pal),
        "New File",
        Some("⌘N"),
        Position::Bottom,
        pal,
    ));

    // Middle: the file name, centered on the window, and while it has
    // unsaved edits a dot after it. A long name is cut where the controls
    // begin.
    let mindmap = full_mindmap || (has_file && app.view_mode == ViewMode::Mindmap);
    let name: Element<'a, Message> = match app.file.as_deref() {
        _ if mindmap => mindmap_levels(app, pal),
        Some(file) => {
            let label = file
                .file_name()
                .and_then(|n| n.to_str())
                .map(|n| crate::compat::display_file_name(n).into_owned())
                .unwrap_or_else(|| "?".to_string());
            container(
                text(label)
                    .size(12.5)
                    .color(pal.muted)
                    .wrapping(iced::widget::text::Wrapping::None),
            )
            .clip(true)
            .into()
        }
        None => Space::new().into(),
    };
    let dot: Element<'a, Message> = if has_file && app.dirty {
        container(Space::new().width(6.0).height(6.0))
            .id(iced::widget::Id::new("toolbar-dirty-dot"))
            .style(move |_| container::Style {
                background: Some(pal.accent.into()),
                border: Border {
                    radius: theme::radius::PILL.into(),
                    ..Default::default()
                },
                ..Default::default()
            })
            .into()
    } else {
        Space::new().into()
    };

    // Right: the view switch, the folder Mindmap's parent folder, the
    // Mindmap's panel toggle, then Save, Find, Command Palette, Theme, and
    // Settings.
    let current = match app.view_mode {
        _ if full_mindmap => ToolbarView::Mindmap,
        ViewMode::Rendered => ToolbarView::Read,
        ViewMode::Raw => ToolbarView::Edit,
        ViewMode::Mindmap => ToolbarView::Mindmap,
    };
    let read_key = match current {
        // Entered from the editor, the folder Mindmap goes back there.
        ToolbarView::Mindmap if app.view_mode == ViewMode::Raw => None,
        ToolbarView::Edit | ToolbarView::Mindmap => Some("Esc"),
        ToolbarView::Read => None,
    };
    // Each view is an icon; the tooltip names it and its shortcut. All three
    // glyphs share one size, so the segments are equally wide.
    let segment = |view: ToolbarView, enabled: bool| -> Element<'a, Message> {
        let (code, id) = match view {
            ToolbarView::Read => (ic::BOOK_OPEN, "view-read"),
            ToolbarView::Edit => (ic::PENCIL_LINE, "view-edit"),
            ToolbarView::Mindmap => (ic::GIT_FORK, "view-mindmap"),
        };
        let selected = current == view;
        let color = if selected {
            pal.fg
        } else if enabled {
            pal.muted
        } else {
            pal.subtle
        };
        container(view_segment(
            icon::glyph(code, 13.0, color).into(),
            selected,
            enabled.then_some(Message::ToolbarView(view)),
            pal,
        ))
        .id(iced::widget::Id::new(id))
        .into()
    };
    let segments = irow![
        action_tip(
            // In the folder Mindmap, Read leaves it even with no file open, as Back.
            segment(ToolbarView::Read, has_file || full_mindmap),
            "Read",
            read_key,
            Position::Bottom,
            pal,
        ),
        action_tip(
            segment(ToolbarView::Edit, has_file),
            "Source",
            Some("⌘⇧E"),
            Position::Bottom,
            pal,
        ),
        action_tip(
            segment(ToolbarView::Mindmap, has_file || app.workspace.is_some()),
            "Mind Map",
            Some("⌘M"),
            Position::Bottom,
            pal,
        ),
    ]
    .spacing(2)
    .align_y(iced::Alignment::Center);
    let segments = container(segments)
        .padding(2)
        .style(move |_| segment_track(pal));

    let mut right = irow![segments].spacing(2).align_y(iced::Alignment::Center);
    // Settings covers the folder Mindmap: its actions hide.
    if full_mindmap && !app.settings_open {
        // The workspace's parent folder, disabled at the filesystem root.
        let has_parent = app.workspace.as_deref().and_then(Path::parent).is_some();
        right = right.push(action_tip(
            tool_button(
                ic::FOLDER_UP,
                has_parent.then_some(Message::FullMindmapWorkspaceParent),
                false,
                pal,
            ),
            "Open Parent Folder",
            None,
            Position::Bottom,
            pal,
        ));
    }
    if mindmap && !(full_mindmap && app.settings_open) {
        let (glyph, action) = if app.mindmap_panel_open {
            (ic::PANEL_RIGHT_CLOSE, "Hide Panel")
        } else {
            (ic::PANEL_RIGHT_OPEN, "Show Panel")
        };
        right = right.push(action_tip(
            tool_button(glyph, Some(Message::ToggleMindmapPanel), false, pal),
            action,
            Some("⌘⌥B"),
            Position::Bottom,
            pal,
        ));
    }
    let can_find = has_file && !full_mindmap && !app.vault_open;
    right = right
        .push(Space::new().width(6.0))
        .push(action_tip(
            tool_button(
                ic::SAVE,
                (has_file && (app.dirty || app.is_scratch_open())).then_some(Message::SaveFile),
                false,
                pal,
            ),
            "Save",
            Some("⌘S"),
            Position::Bottom,
            pal,
        ))
        .push(action_tip(
            tool_button(
                ic::SEARCH,
                can_find.then_some(Message::ToggleSearch),
                can_find && app.search_open,
                pal,
            ),
            "Find",
            Some("⌘F"),
            Position::Bottom,
            pal,
        ))
        .push(action_tip(
            tool_button(ic::COMMAND, Some(Message::OpenCommandPalette), false, pal),
            "Command Palette",
            Some("⌘⇧P"),
            Position::Bottom,
            pal,
        ))
        .push(action_tip(
            tool_button(
                if app.is_dark() { ic::MOON } else { ic::SUN },
                Some(Message::ToggleThemePicker),
                app.overlay == Overlay::ThemePicker,
                pal,
            ),
            "Change Theme",
            None,
            Position::Bottom,
            pal,
        ))
        .push(action_tip(
            tool_button(
                ic::SETTINGS,
                Some(Message::ToggleSettings),
                app.settings_open,
                pal,
            ),
            "Settings",
            Some("⌘,"),
            Position::Bottom,
            pal,
        ));

    let fill = look.fill;
    let radius = look.corner_radius;
    const RIGHT_PAD: f32 = 10.0;
    let bar = container(
        TitleRow::new(left, name, dot, right)
            .gap(8.0)
            .padding(look.left_inset, RIGHT_PAD)
            .window_width(app.window_size.map(|size| size.width)),
    )
    .id(iced::widget::Id::new("toolbar"))
    .width(Length::Fill)
    .height(Length::Fixed(TOOLBAR_H))
    .padding(Padding {
        top: 0.0,
        right: RIGHT_PAD,
        bottom: 0.0,
        left: look.left_inset,
    })
    .align_y(iced::alignment::Vertical::Center)
    .clip(true)
    .style(move |_| container::Style {
        background: Some(fill.into()),
        border: Border {
            radius: iced::border::top_left(radius),
            ..Default::default()
        },
        ..Default::default()
    });
    // Its blank space moves the window, as the titlebar it replaces does.
    // Opaque: where no drag area takes the press (a native title bar), a
    // press on blank space still must not reach the editor under it.
    let bar = arrow_cursor(iced::widget::opaque(window_drag_area(bar)));
    if look.hairline {
        column![
            bar,
            container(Space::new().height(1.0))
                .width(Length::Fill)
                .style(move |_| container::Style {
                    background: Some(pal.border().into()),
                    ..Default::default()
                }),
        ]
        .into()
    } else {
        bar.into()
    }
}

/// The top band of the reader in On hover mode. Entering it reveals the
/// toolbar (`toolbar` is `Some` while revealed); leaving starts the hide
/// delay. It publishes on enter and leave only, never on plain moves, and
/// takes no input while the toolbar is hidden, so the content under it keeps
/// its hover, cursor, and clicks.
pub(in crate::app) fn toolbar_band<'a>(
    toolbar: Option<Element<'a, Message>>,
) -> Element<'a, Message> {
    let content: Element<'a, Message> = match toolbar {
        // Opaque: a press on the toolbar's blank space must not reach the
        // content under it.
        Some(bar) => iced::widget::opaque(bar),
        None => Space::new().width(Length::Fill).height(Length::Fill).into(),
    };
    mouse_area(
        container(content)
            .width(Length::Fill)
            .height(Length::Fixed(TOOLBAR_BAND_H))
            .align_y(iced::alignment::Vertical::Top),
    )
    .on_enter(Message::ToolbarHover(true))
    .on_exit(Message::ToolbarHover(false))
    .into()
}

/// A toolbar control takes every press on it, even while disabled: a
/// disabled button lets presses through, and the toolbar's blank space
/// under it would start a window drag or zoom.
fn control<'a>(button: button::Button<'a, Message>) -> Element<'a, Message> {
    iced::widget::opaque(button)
}

/// The two levels of the Mindmap in the title's place: "folder › file". The
/// level on screen is plain text; the other one is a button that shows it.
fn mindmap_levels<'a>(app: &'a App, pal: Palette) -> Element<'a, Message> {
    let at_folder = app.full_mindmap.is_some();
    let name = |path: &Path| {
        path.file_name()
            .and_then(|name| name.to_str())
            .map(|name| crate::compat::display_file_name(name).into_owned())
            .unwrap_or_else(|| path.display().to_string())
    };
    let level = |label: String, switch: Option<Message>| -> Element<'a, Message> {
        let label = |color: Color| {
            text(label)
                .size(12.5)
                .color(color)
                .wrapping(iced::widget::text::Wrapping::None)
        };
        match switch {
            None => container(label(pal.fg))
                .padding(Padding::from([3, 6]))
                .into(),
            Some(message) => control(
                button(label(pal.muted))
                    .padding(Padding::from([3, 6]))
                    .on_press(message)
                    .style(move |_, status| segment_style(false, true, status, pal)),
            ),
        }
    };
    let mut levels = irow![].align_y(iced::Alignment::Center);
    let folder = match (app.workspace.as_deref(), app.file.as_deref()) {
        (Some(root), Some(file)) if !at_folder && !file.starts_with(root) => file.parent(),
        (None, Some(file)) if !at_folder => file.parent(),
        (root, _) => root,
    };
    if let Some(folder) = folder {
        // A long folder name leaves room for the file's.
        const FOLDER_MAX_W: f32 = 180.0;
        levels = levels.push(
            container(level(
                name(folder),
                (!at_folder).then_some(Message::MindmapShowFolder),
            ))
            .id(iced::widget::Id::new("mindmap-level-folder"))
            .max_width(FOLDER_MAX_W)
            .clip(true),
        );
    }
    if let Some(file) = app.file.as_deref() {
        if folder.is_some() {
            levels = levels.push(icon::glyph(ic::CHEVRON_RIGHT, 11.0, pal.subtle));
        }
        levels = levels.push(
            container(level(
                name(file),
                at_folder.then_some(Message::MindmapShowDocument),
            ))
            .id(iced::widget::Id::new("mindmap-level-file"))
            .clip(true),
        );
    }
    container(levels).clip(true).into()
}

/// An icon button; `on_press` `None` draws it disabled, `active` filled.
fn tool_button<'a>(
    code: char,
    on_press: Option<Message>,
    active: bool,
    pal: Palette,
) -> Element<'a, Message> {
    let enabled = on_press.is_some();
    let color = if enabled { pal.muted } else { pal.subtle };
    control(
        button(icon::glyph(code, 14.0, color))
            .padding(Padding::from([4, 8]))
            .on_press_maybe(on_press)
            .style(move |_, status| button::Style {
                background: match status {
                    _ if active => Some(Background::Color(pal.active())),
                    button::Status::Hovered => Some(Background::Color(pal.hover())),
                    button::Status::Pressed => Some(Background::Color(pal.active())),
                    _ => None,
                },
                text_color: color,
                border: Border {
                    radius: theme::radius::PILL.into(),
                    ..Default::default()
                },
                ..Default::default()
            }),
    )
}

/// A compact outlined icon+label toolbar pill button (used for "+ New").
fn text_tool_button<'a>(
    code: char,
    label: &'static str,
    on_press: Option<Message>,
    pal: Palette,
) -> Element<'a, Message> {
    let enabled = on_press.is_some();
    let color = if enabled { pal.muted } else { pal.subtle };
    control(
        button(
            irow![
                icon::glyph(code, 13.0, color),
                text(label).size(12.5).color(color),
            ]
            .spacing(4.0)
            .align_y(iced::Alignment::Center),
        )
        .padding(Padding::from([4, 9]))
        .on_press_maybe(on_press)
        .style(move |_, status| button::Style {
            background: match status {
                button::Status::Hovered => Some(Background::Color(pal.hover())),
                button::Status::Pressed => Some(Background::Color(pal.active())),
                _ => None,
            },
            text_color: color,
            border: Border {
                color: pal.border(),
                width: 1.0,
                radius: theme::radius::PILL.into(),
            },
            ..Default::default()
        }),
    )
}

/// One segment of the view switch.
fn view_segment<'a>(
    content: Element<'a, Message>,
    selected: bool,
    on_press: Option<Message>,
    pal: Palette,
) -> Element<'a, Message> {
    let enabled = on_press.is_some();
    control(
        button(content)
            .padding(Padding::from([3, 10]))
            .on_press_maybe(on_press)
            .style(move |_, status| segment_style(selected, enabled, status, pal)),
    )
}
