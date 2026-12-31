//! Modal overlays: folder picker, file finder, command palette, live theme popover, and the shortcuts sheet.

use super::*;
use crate::app::reading::JumpRow;
// Explicit import: the `column!` macro is otherwise ambiguous between the glob
// import and iced's exported macro.
use iced::widget::column;

pub(in crate::app) fn folder_picker_overlay<'a>(
    pk: Option<&'a Picker>,
    selected: usize,
    pal: Palette,
) -> Element<'a, Message> {
    let panel: Element<'a, Message> = if let Some(pk) = pk {
        let crumbs = pk.breadcrumbs();
        let mut crumb_row = iced::widget::Row::new()
            .spacing(2)
            .align_y(iced::Alignment::Center);
        crumb_row = crumb_row.push(action_tip(
            ghost_lu(ic::HOME, pal).on_press(Message::PickerHome),
            "Home Folder",
            None,
            iced::widget::tooltip::Position::Bottom,
            pal,
        ));
        crumb_row = crumb_row.push(action_tip(
            ghost_lu(ic::ARROW_UP, pal).on_press(Message::PickerParent),
            "Parent Folder",
            Some("←"),
            iced::widget::tooltip::Position::Bottom,
            pal,
        ));
        crumb_row = crumb_row.push(Space::new().width(8));
        for (label, path) in crumbs.iter() {
            crumb_row = crumb_row.push(text("/").color(pal.subtle).size(12));
            let label = label.clone();
            let path = path.clone();
            crumb_row = crumb_row.push(
                button(text(label).size(12).color(pal.fg))
                    .padding(Padding::from([3, 6]))
                    .style(move |_, status| button::Style {
                        background: match status {
                            button::Status::Hovered => Some(Background::Color(pal.hover())),
                            _ => None,
                        },
                        text_color: pal.fg,
                        border: Border {
                            radius: theme::radius::SM.into(),
                            ..Default::default()
                        },
                        ..Default::default()
                    })
                    .on_press(Message::PickerNavigate(path)),
            );
        }
        let header = container(crumb_row)
            .padding(Padding::from([10, 14]))
            .width(Length::Fill);

        let mut list = Column::new().spacing(1).padding(Padding::from([6, 8]));
        if let Some(err) = &pk.error {
            list = list.push(text(err.clone()).color(pal.muted).size(13));
        } else if pk.entries.is_empty() {
            list =
                list.push(container(text("Empty folder").color(pal.subtle).size(13)).padding(14));
        } else {
            for (i, e) in pk.entries.iter().enumerate() {
                let is_sel = i == selected;
                let path_clone = e.path.clone();
                let name = e.name.clone();
                let glyph = if e.is_dir { ic::FOLDER } else { ic::FILE_TEXT };
                let on_press = if e.is_dir {
                    Message::PickerNavigate(path_clone)
                } else {
                    Message::PickerOpenFile(path_clone)
                };
                let row = button(
                    irow![
                        icon::glyph(glyph, 13.0, pal.subtle),
                        text(name).size(13).color(pal.fg),
                    ]
                    .spacing(10)
                    .align_y(iced::Alignment::Center),
                )
                .padding(Padding::from([7, 12]))
                .width(Length::Fill)
                .height(Length::Fixed(32.0))
                .style(list_row_style(is_sel, pal))
                .on_press(on_press);
                list = list.push(hover_row(row, is_sel, Message::OverlayHover(i)));
            }
        }
        let body = scrollable(list)
            .id(App::overlay_scroll_id())
            .height(Length::Fill)
            .on_scroll(Message::OverlayScrolled)
            .direction(slim_scroll_direction())
            .style(move |_, status| sleek_scrollable_style(status, pal, true));

        let footer = picker_hint_footer(pal);
        column![header, body, footer].into()
    } else {
        text("No picker").into()
    };

    overlay_frame(panel, pal, 640.0, 560.0)
}

pub(in crate::app) fn file_finder_overlay<'a>(
    query: &'a str,
    files: Vec<(PathBuf, String, i32)>,
    // The folder's files are not known yet.
    unread: bool,
    selected: usize,
    progress: impl Fn(&Path) -> Option<f32>,
    pal: Palette,
) -> Element<'a, Message> {
    let input = overlay_query_row(
        text_input("Find file…", query)
            .id(App::overlay_input_id())
            .on_input(Message::OverlayQueryChanged)
            .on_submit(Message::OverlayConfirm)
            .padding(Padding::from([13, 10]))
            .size(15)
            .style(move |_, _| iced::widget::text_input::Style {
                background: Color::TRANSPARENT.into(),
                border: Border::default(),
                icon: pal.muted,
                placeholder: pal.subtle,
                value: pal.fg,
                selection: pal.selection,
            }),
        query,
        pal,
    );

    let mut list = Column::new().spacing(0).padding(Padding::from([6, 8]));
    let more = file_finder_more_label(files.len());
    if files.is_empty() {
        let note = if unread {
            "Reading folder…"
        } else {
            "No matches"
        };
        list = list.push(container(text(note).color(pal.subtle).size(13)).padding(14));
    } else {
        for (i, (p, rel, _)) in files.into_iter().enumerate().take(FILE_FINDER_ROW_CAP) {
            let is_sel = i == selected;
            let path_clone = p.clone();
            let parent = std::path::Path::new(&rel)
                .parent()
                .map(|x| crate::compat::display_path(&x.to_string_lossy()))
                .unwrap_or_default();
            let name = std::path::Path::new(&rel)
                .file_name()
                .map(|x| crate::compat::display_file_name(&x.to_string_lossy()).into_owned())
                .unwrap_or_else(|| rel.clone());
            let mut inner = irow![
                icon::glyph(ic::FILE_TEXT, 13.0, pal.subtle),
                Space::new().width(9),
                text(name).size(13).color(pal.fg),
                Space::new().width(8),
                text(parent).size(12).color(pal.subtle),
            ]
            .align_y(iced::Alignment::Center);
            // A file left partway opens there; say how far in that is.
            if let Some(position) = progress(&p) {
                let percent = (position * 100.0).round().clamp(1.0, 99.0);
                inner = inner
                    .push(Space::new().width(Length::Fill))
                    .push(text(format!("{percent}% read")).size(12).color(pal.subtle));
            }
            let row = button(inner)
                .padding(Padding::from([7, 12]))
                .width(Length::Fill)
                .height(Length::Fixed(32.0))
                .style(list_row_style(is_sel, pal))
                .on_press(Message::OpenFileFinderPath(path_clone));
            let row = mouse_area(row).on_right_press(Message::FileFinderContextMenu(p));
            list = list.push(hover_row(row, is_sel, Message::OverlayHover(i)));
        }
    }
    if let Some(more) = more {
        list = list
            .push(container(text(more).size(12).color(pal.subtle)).padding(Padding::from([8, 12])));
    }
    let body = scrollable(list)
        .id(App::overlay_scroll_id())
        .on_scroll(Message::OverlayScrolled)
        .height(Length::Fill)
        .direction(slim_scroll_direction())
        .style(move |_, status| sleek_scrollable_style(status, pal, true));

    let divider = container(Space::new().height(1.0))
        .width(Length::Fill)
        .style(move |_| container::Style {
            background: Some(pal.rule.into()),
            ..Default::default()
        });

    overlay_frame(column![input, divider, body].into(), pal, 600.0, 468.0)
}

/// Line under a capped file-finder list; `None` when every result shows.
/// Past `FILE_FINDER_RESULT_CAP` the hidden count is a lower bound.
pub(in crate::app) fn file_finder_more_label(total: usize) -> Option<String> {
    let hidden = total.saturating_sub(FILE_FINDER_ROW_CAP);
    if hidden == 0 {
        return None;
    }
    let plus = if total >= FILE_FINDER_RESULT_CAP {
        "+"
    } else {
        ""
    };
    Some(format!("{hidden}{plus} more — keep typing to narrow"))
}

pub(in crate::app) const TAB_SHORTCUT_HINTS: &[(&str, &str)] = &[
    ("⌘1–9", "Show tab 1 to 9"),
    ("⌘⇧[", "Previous tab"),
    ("⌘⇧]", "Next tab"),
    ("⌘⌥↑", "Move tab up (or drag it)"),
    ("⌘⌥↓", "Move tab down"),
    ("⌘W", "Close tab"),
    ("⌘⇧T", "Reopen closed tab"),
    ("⌘⇧W", "Close window"),
    ("⌘\\", "Show / hide tabs and files"),
];

/// One shortcut-sheet row: the keys, what they do, and the action a click
/// on the row runs, when one exists.
#[derive(Debug, Clone)]
pub(in crate::app) struct SheetRow {
    pub(in crate::app) keys: &'static str,
    pub(in crate::app) label: &'static str,
    pub(in crate::app) action: Option<Message>,
}

fn sheet_row(keys: &'static str, label: &'static str) -> SheetRow {
    SheetRow {
        keys,
        label,
        action: None,
    }
}

fn sheet_action(keys: &'static str, label: &'static str, action: Message) -> SheetRow {
    SheetRow {
        keys,
        label,
        action: Some(action),
    }
}

/// The shortcut sheet's rows by group. Hand-authored so we can group by
/// category and include non-command bindings (arrows, Space) the palette
/// omits; a test checks it against the palette's shortcuts and the key map.
/// A row runs an action on click only where the keys do one thing
/// everywhere; context-bound keys (arrows, Esc, the mindmap panel) do not.
pub(in crate::app) fn shortcut_sheet_groups() -> Vec<(&'static str, Vec<SheetRow>)> {
    // The editor's own keys that differ from macOS (`edit::input`).
    let (delete_keys, menu_keys) = if cfg!(target_os = "macos") {
        ("⌥⌫ ⌘⌫", "⌃↩ ⇧F10")
    } else {
        ("⌘⌫ ⌘⇧⌫", "⇧F10")
    };
    vec![
        (
            "General",
            vec![
                sheet_action("⌘⇧P", "Command Palette", Message::OpenCommandPalette),
                sheet_action("⌘,", "Open Settings", Message::OpenSettings),
                sheet_row("⌘/", "Show Shortcuts"),
            ],
        ),
        (
            "File",
            vec![
                sheet_action("⌘N", "New File", Message::NewFile),
                sheet_action("⌘O", "Open Folder", Message::OpenFolderPicker),
                sheet_action("⌘R", "Refresh File / Folder", Message::Refresh),
                sheet_action(
                    "⌘⌥R",
                    crate::platform::REVEAL_FILE,
                    Message::RevealFileInFinder,
                ),
                sheet_action("⌘⌥C", "Copy Focused File Path", Message::CopyFilePath),
                sheet_action("⌘P", "Find File in Workspace", Message::OpenFileFinder),
                sheet_action("⌘S", "Save", Message::SaveFile),
            ],
        ),
        (
            "Navigation",
            vec![
                sheet_row("⌘[ ⌘]", "Go Back / Forward"),
                sheet_action("⌘⇧O", "Go to Heading", Message::OpenHeadingList),
                sheet_row("[ ]", "Previous / next heading"),
                sheet_row("{ }", "Previous / next file in folder"),
                sheet_row("n N", "Next / previous change"),
                sheet_row("b", "Show text before the change"),
                sheet_action("f", "Follow Link", Message::OpenLinkList),
                sheet_action("⌘F", "Find in Document", Message::ToggleSearch),
                sheet_action("⌘⇧F", "Search All Files", Message::OpenVaultSearch),
                sheet_action("Home / g", "Top of the Document", Message::ScrollToTop),
                sheet_action("End / G", "Bottom of the Document", Message::ScrollToBottom),
                sheet_row("j k", "Scroll down / up"),
                sheet_row("Space ⇧Space", "Page down / up"),
                sheet_row("↑ ↓", "Move outline / tree selection"),
                sheet_row("← →", "Move keys to Files / Outline"),
                sheet_row("Enter", "Jump to selection"),
            ],
        ),
        (
            "View",
            vec![
                sheet_action("⌘B", "Toggle Sidebar", Message::ToggleSidebar),
                sheet_action("⌘⇧E", "Toggle Source View", Message::ToggleViewMode),
                sheet_row("Esc", "Leave Source View / Mindmap"),
                sheet_action("⌘T", "Cycle Theme", Message::ToggleTheme),
                sheet_action("⌘⇧.", "Toggle Hidden Files", Message::ToggleHidden),
                sheet_row("⌘+ ⌘-", "Reader Font Size Up / Down"),
                sheet_action("⌘0", "Reset Reader Font Size", Message::FontSizeReset),
                sheet_row("⌘⌥[ ⌘⌥]", "Reading Width Narrower / Wider"),
            ],
        ),
        (
            "Edit",
            vec![
                sheet_row("⌘A ⌘C", "Copy Whole Document"),
                sheet_row("⌘B ⌘I", "Bold / italic"),
                sheet_row("⌘E ⌘K", "Inline code / edit link"),
                sheet_row("⌘⇧X /", "Strike / block menu"),
                sheet_row("⌥↑ ⌥↓", "Move block up / down"),
                sheet_row("⌘D ⌘↵", "Duplicate / exit block"),
                sheet_row(delete_keys, "Delete word / line"),
                sheet_row(menu_keys, "Context menu at caret"),
                sheet_row("⇧↑ ⇧↓", "Select table rows"),
                sheet_row("⌘← ⌘→", "Line start / end"),
                sheet_row("⌘↑ ⌘↓", "Document start / end"),
                sheet_row("⌘Z ⌘⇧Z", "Undo / redo"),
            ],
        ),
        (
            "Mindmap",
            vec![
                sheet_action("⌘M", "Toggle Mindmap", Message::ToggleMindmap),
                sheet_action("⌘⇧M", "Toggle Folder Mindmap", Message::ToggleFullMindmap),
                sheet_row("⌘K 0–6", "Show Through Node Level"),
                sheet_row("⌘⌥B", "Toggle Panel"),
                sheet_row("⌘⌥W", "Cycle Panel Width"),
                sheet_row("= − 0", "Zoom Graph In / Out / 100%"),
                sheet_row("← ↑ → ↓", "Move, out to folder, into file"),
                sheet_row("Enter", "Read heading / open file"),
                sheet_row("Space", "Fold / unfold node"),
            ],
        ),
        (
            "Tabs",
            TAB_SHORTCUT_HINTS
                .iter()
                .map(|&(keys, label)| sheet_row(keys, label))
                .collect(),
        ),
    ]
}

/// A palette command label split into its name and its shortcut, which
/// follows two spaces ("Toggle Sidebar  ⌘B").
pub(in crate::app) fn split_command_label(
    label: &'static str,
) -> (&'static str, Option<&'static str>) {
    match label.split_once("  ") {
        Some((name, keys)) => (name, Some(keys)),
        None => (label, None),
    }
}

/// The shortcut sheet's id, for tests.
pub(in crate::app) const SHORTCUTS_SHEET_ID: &str = "shortcuts-sheet";
/// The sheet's close button.
pub(in crate::app) const SHORTCUTS_CLOSE_ID: &str = "shortcuts-close";

/// Keyboard cheatsheet, grouped by category, no search, no cursor. Esc, the
/// X button, or a backdrop click dismisses it; a row with an action runs it.
pub(in crate::app) fn shortcuts_overlay<'a>(pal: Palette) -> Element<'a, Message> {
    let mut groups = shortcut_sheet_groups().into_iter();
    let mut next = || groups.next().expect("seven sheet groups");
    let (general, file, navigation, view, edit, mindmap, tabs) =
        (next(), next(), next(), next(), next(), next(), next());

    // Three balanced columns (20 to 22 rows each) so nothing clips on desktop
    // windows, wrapped in a sleek scrollable for shorter windows:
    // General + View + Mindmap | File + Navigation | Edit + Tabs.
    let columns = [
        vec![general, view, mindmap],
        vec![file, navigation],
        vec![edit, tabs],
    ];

    let mut cols = irow![].spacing(28);
    for col_groups in columns {
        let mut col = Column::new().width(Length::Fill);
        for (gi, (title, rows)) in col_groups.into_iter().enumerate() {
            let top = if gi == 0 { 0.0 } else { 12.0 };
            col = col.push(
                container(text(title).size(12).color(pal.muted).font(semibold())).padding(
                    Padding {
                        top,
                        bottom: 5.0,
                        left: 6.0,
                        right: 0.0,
                    },
                ),
            );
            for row in rows {
                col = col.push(sheet_row_view(row, pal));
            }
        }
        cols = cols.push(col);
    }

    // The X sits in the card's top-right corner, over the padding.
    let close = container(action_tip(
        ghost_lu(ic::X, pal).on_press(Message::CloseOverlay),
        "Close",
        Some("Esc"),
        iced::widget::tooltip::Position::Left,
        pal,
    ))
    .id(SHORTCUTS_CLOSE_ID);
    let body = scrollable(container(cols).padding(Padding::from([20, 32])))
        .direction(scrollable::Direction::Vertical(
            scrollable::Scrollbar::new()
                .width(6)
                .scroller_width(4)
                .margin(3),
        ))
        .style(move |_, s| sleek_scrollable_style(s, pal, false));

    let card = stack![
        body,
        container(close)
            .width(Length::Fill)
            .padding(Padding::from([6, 6]))
            .align_x(iced::alignment::Horizontal::Right),
    ];

    // Dedicated frame: vertically centered (equal top/bottom margin). Scrim
    // darkness matches the command palette (`overlay_frame`).
    let panel = container(card)
        .id(SHORTCUTS_SHEET_ID)
        .max_width(1080.0)
        .max_height(680.0)
        .style(move |_| container::Style {
            background: Some(pal.popover().into()),
            border: Border {
                color: pal.border(),
                width: 1.0,
                radius: theme::radius::LG.into(),
            },
            shadow: theme::shadow::SHEET,
            ..Default::default()
        });

    let scrim = modal_scrim(Message::CloseOverlay);

    // Opaque: a click on the sheet itself must not reach the scrim.
    let centered = container(iced::widget::opaque(panel))
        .padding(Padding::from([48, 32]))
        .center_x(Length::Fill)
        .center_y(Length::Fill);

    stack![scrim, centered].into()
}

/// One sheet row, ~26 px tall. A row with an action is a button that
/// closes the sheet and runs it; the others only read.
fn sheet_row_view<'a>(row: SheetRow, pal: Palette) -> Element<'a, Message> {
    let content = irow![
        text(row.label).size(13).color(pal.fg).width(Length::Fill),
        key_caps(row.keys, pal),
    ]
    .spacing(10)
    .align_y(iced::Alignment::Center);
    let padding = Padding::from([3, 6]);
    match row.action {
        Some(action) => button(content)
            .padding(padding)
            .width(Length::Fill)
            .style(move |_, status| button::Style {
                background: match status {
                    button::Status::Hovered => Some(Background::Color(pal.hover())),
                    button::Status::Pressed => Some(Background::Color(pal.active())),
                    _ => None,
                },
                text_color: pal.fg,
                border: Border {
                    radius: theme::radius::SM.into(),
                    ..Default::default()
                },
                ..Default::default()
            })
            .on_press(Message::ShortcutSheetRun(Box::new(action)))
            .into(),
        None => container(content).padding(padding).into(),
    }
}

/// Split a shortcut string into key-cap labels. Space-separated combos;
/// within a combo each character gets its own cap, except multi-letter words
/// (e.g. `Enter`, `Space`, `⇧Space`) and digit ranges (e.g. `1–9`), which stay
/// whole.
pub(in crate::app) fn key_cap_labels(keys: &str) -> Vec<String> {
    let mut caps = Vec::new();
    for combo in keys.split(' ').filter(|s| !s.is_empty()) {
        let is_word = combo.chars().count() > 1 && combo.chars().all(|c| c.is_ascii_alphabetic());
        if is_word {
            caps.push(combo.to_string());
            continue;
        }
        let chars: Vec<char> = combo.chars().collect();
        let mut i = 0;
        while i < chars.len() {
            let range = i + 2 < chars.len()
                && chars[i].is_ascii_digit()
                && chars[i + 1] == '–'
                && chars[i + 2].is_ascii_digit();
            if range {
                caps.push(chars[i..i + 3].iter().collect());
                i += 3;
            } else if chars.len() - i > 1 && chars[i..].iter().all(char::is_ascii_alphabetic) {
                // A named key after its modifiers: ⇧Space.
                caps.push(chars[i..].iter().collect());
                i = chars.len();
            } else if chars[i] == 'F' && chars[i + 1..].iter().any(char::is_ascii_digit) {
                // A function key: ⇧F10.
                caps.push(chars[i..].iter().collect());
                i = chars.len();
            } else {
                caps.push(chars[i].to_string());
                i += 1;
            }
        }
    }
    caps
}

/// Render a shortcut string as a row of key caps (see `key_cap_labels`).
/// Single glyphs get square caps; longer labels get wider caps.
pub(in crate::app) fn key_caps<'a>(keys: &str, pal: Palette) -> Element<'a, Message> {
    key_caps_sized(keys, pal, SHEET_KEY_CAP)
}

/// The shortcut sheet's key-cap height.
const SHEET_KEY_CAP: f32 = 20.0;
/// The Command Palette's smaller key caps, which fit its 32 px rows.
const PALETTE_KEY_CAP: f32 = 18.0;

/// [`key_caps`] at a cap height of `cap` px.
pub(in crate::app) fn key_caps_sized<'a>(
    keys: &str,
    pal: Palette,
    cap: f32,
) -> Element<'a, Message> {
    // The caps of one combo sit close; the next combo stands apart.
    let mut combos = irow![].spacing(cap / 3.0).align_y(iced::Alignment::Center);
    for combo in keys.split(' ').filter(|combo| !combo.is_empty()) {
        // Between two keys a slash means "or"; as the last one it is a key.
        if combo == "/" && !keys.ends_with(" /") {
            combos = combos.push(text("/").size(cap / 2.0).color(pal.subtle));
            continue;
        }
        let mut row = irow![].spacing(2).align_y(iced::Alignment::Center);
        for label in key_cap_labels(combo) {
            row = row.push(key_cap(label, pal, cap));
        }
        combos = combos.push(row);
    }
    combos.into()
}

/// One key cap: square for single glyphs, wider for words.
fn key_cap<'a>(label: String, pal: Palette, cap: f32) -> Element<'a, Message> {
    let label = crate::platform::cap(&label).into_owned();
    let multi = label.chars().count() > 1;
    container(text(label).size(cap * 0.55).color(pal.muted))
        .width(if multi {
            Length::Shrink
        } else {
            Length::Fixed(cap)
        })
        .height(Length::Fixed(cap))
        .padding(if multi {
            Padding::from([0.0, cap / 3.0])
        } else {
            Padding::ZERO
        })
        .align_x(iced::alignment::Horizontal::Center)
        .align_y(iced::alignment::Vertical::Center)
        .style(move |_| container::Style {
            background: Some(pal.chip().into()),
            border: Border {
                radius: theme::radius::XS.into(),
                ..Default::default()
            },
            ..Default::default()
        })
        .into()
}

/// The clear button's id in the palette and finder query fields.
pub(in crate::app) const OVERLAY_QUERY_CLEAR_ID: &str = "overlay-query-clear";
/// The clear button's id in the vault page's query field.
pub(in crate::app) const VAULT_QUERY_CLEAR_ID: &str = "vault-query-clear";

/// A query field's clear button, shown only while the field holds text.
pub(in crate::app) fn query_clear_button<'a>(
    query: &str,
    id: &'static str,
    on_press: Message,
    pal: Palette,
) -> Option<Element<'a, Message>> {
    (!query.is_empty()).then(|| {
        container(action_tip(
            ghost_lu(ic::X, pal).on_press(on_press),
            "Clear",
            None,
            iced::widget::tooltip::Position::Bottom,
            pal,
        ))
        .id(id)
        .into()
    })
}

/// An overlay's query field with its clear button at the right end.
fn overlay_query_row<'a>(
    field: iced::widget::TextInput<'a, Message>,
    query: &str,
    pal: Palette,
) -> Element<'a, Message> {
    let mut row = irow![
        Space::new().width(16),
        icon::glyph(ic::SEARCH, 14.0, pal.subtle),
        field,
    ]
    .align_y(iced::Alignment::Center);
    if let Some(clear) = query_clear_button(
        query,
        OVERLAY_QUERY_CLEAR_ID,
        Message::OverlayQueryClear,
        pal,
    ) {
        row = row.push(clear).push(Space::new().width(8));
    }
    container(row).into()
}

pub(in crate::app) fn command_overlay<'a>(
    query: &'a str,
    cmds: Vec<(&'static str, Message, i32)>,
    selected: usize,
    pal: Palette,
) -> Element<'a, Message> {
    let input = overlay_query_row(
        text_input("Run a command…", query)
            .id(App::overlay_input_id())
            .on_input(Message::OverlayQueryChanged)
            .on_submit(Message::OverlayConfirm)
            .padding(Padding::from([13, 10]))
            .size(15)
            .style(move |_, _| iced::widget::text_input::Style {
                background: Color::TRANSPARENT.into(),
                border: Border::default(),
                icon: pal.muted,
                placeholder: pal.subtle,
                value: pal.fg,
                selection: pal.selection,
            }),
        query,
        pal,
    );

    let mut list = Column::new().spacing(0).padding(Padding::from([6, 8]));
    if cmds.is_empty() {
        list = list.push(container(text("No commands").color(pal.subtle).size(13)).padding(14));
    } else {
        for (i, (label, _, _)) in cmds.into_iter().enumerate() {
            let is_sel = i == selected;
            // The name on the left, the shortcut as key caps on the right.
            let (name, keys) = split_command_label(label);
            let mut content =
                irow![text(name).size(13).color(pal.fg)].align_y(iced::Alignment::Center);
            if let Some(keys) = keys {
                content = content
                    .push(Space::new().width(Length::Fill))
                    .push(key_caps_sized(keys, pal, PALETTE_KEY_CAP));
            }
            let row = button(content)
                .padding(Padding::from([7, 12]))
                .width(Length::Fill)
                .height(Length::Fixed(32.0))
                .style(list_row_style(is_sel, pal))
                .on_press(Message::OverlayPick(i));
            list = list.push(hover_row(row, is_sel, Message::OverlayHover(i)));
        }
    }

    let body = scrollable(list)
        .id(App::overlay_scroll_id())
        .on_scroll(Message::OverlayScrolled)
        .height(Length::Fill)
        .direction(slim_scroll_direction())
        .style(move |_, status| sleek_scrollable_style(status, pal, true));

    let divider = container(Space::new().height(1.0))
        .width(Length::Fill)
        .style(move |_| container::Style {
            background: Some(pal.rule.into()),
            ..Default::default()
        });

    overlay_frame(column![input, divider, body].into(), pal, 560.0, 428.0)
}

/// A row's height in the Go to Heading and Follow Link lists.
pub(in crate::app) const JUMP_ROW_H: f32 = 32.0;
/// Rows drawn above and below the visible ones.
const JUMP_ROW_MARGIN: usize = 6;
/// Rows drawn: the panel shows 11, and a long document has thousands.
const JUMP_ROWS_DRAWN: usize = 11 + 2 * JUMP_ROW_MARGIN;

/// The headings (⌘⇧O) or the links (`f`) of the open document. Only the
/// rows near the visible ones are built.
pub(in crate::app) fn jump_overlay<'a>(
    headings: bool,
    query: &'a str,
    rows: Vec<&'a JumpRow>,
    selected: usize,
    viewport: Option<&iced::widget::scrollable::Viewport>,
    pal: Palette,
) -> Element<'a, Message> {
    let (placeholder, empty) = match (headings, query.is_empty()) {
        (true, true) => ("Go to heading…", "No headings in this document"),
        (false, true) => ("Follow link…", "No links in this document"),
        (true, false) => ("Go to heading…", "No matches"),
        (false, false) => ("Follow link…", "No matches"),
    };
    let input = overlay_query_row(
        text_input(placeholder, query)
            .id(App::overlay_input_id())
            .on_input(Message::OverlayQueryChanged)
            .on_submit(Message::OverlayConfirm)
            .padding(Padding::from([13, 10]))
            .size(15)
            .style(move |_, _| iced::widget::text_input::Style {
                background: Color::TRANSPARENT.into(),
                border: Border::default(),
                icon: pal.muted,
                placeholder: pal.subtle,
                value: pal.fg,
                selection: pal.selection,
            }),
        query,
        pal,
    );

    let total = rows.len();
    // Before the list reports a viewport, it opens at the selected row.
    let top_row = viewport.map_or(selected.saturating_sub(JUMP_ROWS_DRAWN / 2), |v| {
        (v.absolute_offset().y / JUMP_ROW_H) as usize
    });
    let first = top_row
        .saturating_sub(JUMP_ROW_MARGIN)
        .min(total.saturating_sub(JUMP_ROWS_DRAWN));
    let last = (first + JUMP_ROWS_DRAWN).min(total);
    let mut list = Column::new().spacing(0).padding(Padding::from([6, 8]));
    if rows.is_empty() {
        list = list.push(container(text(empty).color(pal.subtle).size(13)).padding(14));
    }
    list = list.push(Space::new().height(first as f32 * JUMP_ROW_H));
    for (i, row) in rows.into_iter().enumerate().take(last).skip(first) {
        let is_sel = i == selected;
        // A query lists the best match first, so nesting says nothing.
        let indent = if query.is_empty() { row.indent } else { 0 };
        let one_line = |label: &'a str, size: u32, color: Color| {
            text(label)
                .size(size)
                .color(color)
                .wrapping(iced::widget::text::Wrapping::None)
        };
        let mut content = irow![
            Space::new().width(TREE_INDENT * f32::from(indent)),
            container(one_line(&row.label, 13, pal.fg))
                .width(Length::FillPortion(3))
                .clip(true),
        ]
        .spacing(8)
        .align_y(iced::Alignment::Center);
        if !row.detail.is_empty() {
            content = content.push(
                container(one_line(&row.detail, 12, pal.subtle))
                    .width(Length::FillPortion(2))
                    .clip(true),
            );
        }
        let row = button(content)
            .padding(Padding::from([7, 12]))
            .width(Length::Fill)
            .height(Length::Fixed(JUMP_ROW_H))
            .style(list_row_style(is_sel, pal))
            .on_press(Message::OverlayPick(i));
        list = list.push(hover_row(row, is_sel, Message::OverlayHover(i)));
    }
    list = list.push(Space::new().height((total - last) as f32 * JUMP_ROW_H));

    let body = scrollable(list)
        .id(App::overlay_scroll_id())
        .on_scroll(Message::OverlayScrolled)
        .height(Length::Fill)
        .direction(slim_scroll_direction())
        .style(move |_, status| sleek_scrollable_style(status, pal, true));

    let divider = container(Space::new().height(1.0))
        .width(Length::Fill)
        .style(move |_| container::Style {
            background: Some(pal.rule.into()),
            ..Default::default()
        });

    overlay_frame(column![input, divider, body].into(), pal, 600.0, 428.0)
}

/// Top-right live-preview theme popover anchored under the toolbar button.
/// Uses a transparent dismiss backdrop so the open document stays sharp and
/// un-dimmed while hovering or stepping through themes.
pub(in crate::app) fn theme_overlay<'a>(
    query: &'a str,
    themes: Vec<ThemeEntry>,
    selected: usize,
    current: theme::ThemeId,
    pal: Palette,
) -> Element<'a, Message> {
    let count = themes.len();
    let header = container(
        irow![
            text("Themes").size(13).font(semibold()).color(pal.fg),
            text(format!("{count}")).size(11.5).color(pal.subtle),
            Space::new().width(Length::Fill),
            action_tip(
                ghost_lu(ic::X, pal).on_press(Message::CloseOverlay),
                "Close",
                Some("Esc"),
                iced::widget::tooltip::Position::Left,
                pal,
            ),
        ]
        .spacing(6)
        .align_y(iced::Alignment::Center),
    )
    .padding(Padding {
        top: 6.0,
        right: 6.0,
        bottom: 2.0,
        left: 12.0,
    });

    let input = overlay_query_row(
        text_input("Filter themes…", query)
            .id(App::overlay_input_id())
            .on_input(Message::OverlayQueryChanged)
            .on_submit(Message::OverlayConfirm)
            .padding(Padding::from([8, 8]))
            .size(13)
            .style(move |_, _| iced::widget::text_input::Style {
                background: Color::TRANSPARENT.into(),
                border: Border::default(),
                icon: pal.muted,
                placeholder: pal.subtle,
                value: pal.fg,
                selection: pal.selection,
            }),
        query,
        pal,
    );

    let swatch_box = |fill: Color, border: Color| -> Element<'a, Message> {
        container(
            Space::new()
                .width(Length::Fixed(10.0))
                .height(Length::Fixed(10.0)),
        )
        .style(move |_| container::Style {
            background: Some(fill.into()),
            border: Border {
                color: border,
                width: 1.0,
                radius: theme::radius::XS.into(),
            },
            ..Default::default()
        })
        .into()
    };

    let mut list = Column::new().spacing(0).padding(Padding::from([4, 6]));
    if themes.is_empty() {
        list = list
            .push(container(text("No matching themes").color(pal.subtle).size(12.5)).padding(12));
    } else {
        for (i, t) in themes.into_iter().enumerate() {
            let is_sel = i == selected;
            let is_current = t.matches_current(&current);
            let swatch_pal = t.palette();
            let sw_border = swatch_pal.border_strong();
            let mode_tag = if swatch_pal.is_dark() {
                "Dark"
            } else {
                "Light"
            };
            let label = t.label().to_string();
            let marker: Element<'a, Message> = if is_current {
                icon::glyph(ic::CHECK, 12.0, pal.accent).into()
            } else {
                Space::new().width(12.0).into()
            };
            let row = button(
                irow![
                    marker,
                    Space::new().width(6),
                    swatch_box(swatch_pal.bg, sw_border),
                    Space::new().width(2),
                    swatch_box(swatch_pal.fg, sw_border),
                    Space::new().width(2),
                    swatch_box(swatch_pal.accent, sw_border),
                    Space::new().width(8),
                    container(
                        text(label)
                            .size(12.5)
                            .color(pal.fg)
                            .wrapping(iced::widget::text::Wrapping::None),
                    )
                    .width(Length::Fill)
                    .clip(true),
                    text(mode_tag).size(10.5).color(pal.subtle),
                ]
                .align_y(iced::Alignment::Center),
            )
            .padding(Padding::from([6, 8]))
            .width(Length::Fill)
            .height(Length::Fixed(JUMP_ROW_H))
            .style(list_row_style(is_sel, pal))
            .on_press(Message::OverlayPick(i));
            list = list.push(hover_row(row, is_sel, Message::OverlayHover(i)));
        }
    }

    let body = scrollable(list)
        .id(App::overlay_scroll_id())
        .on_scroll(Message::OverlayScrolled)
        .height(Length::Fill)
        .direction(slim_scroll_direction())
        .style(move |_, status| sleek_scrollable_style(status, pal, true));

    let divider = || -> Element<'a, Message> {
        container(Space::new().height(1.0))
            .width(Length::Fill)
            .style(move |_| container::Style {
                background: Some(pal.rule.into()),
                ..Default::default()
            })
            .into()
    };

    let footer = container(
        text("Hover / ↑↓ preview · ↵ apply · Esc revert")
            .size(11.0)
            .color(pal.subtle),
    )
    .padding(Padding::from([7, 12]))
    .width(Length::Fill)
    .align_x(iced::alignment::Horizontal::Center);

    let content = stack![
        column![header, divider(), input, divider(), body, divider(), footer],
        list_pointer_tracker(),
    ];

    let panel = container(content)
        .width(Length::Fixed(290.0))
        .max_height(520.0)
        .height(Length::Fill)
        .clip(true)
        .style(move |_| container::Style {
            background: Some(pal.popover().into()),
            border: Border {
                color: pal.border_strong(),
                width: 1.0,
                radius: theme::radius::MD.into(),
            },
            shadow: theme::shadow::DIALOG,
            ..Default::default()
        });

    let backdrop = mouse_area(Space::new().width(Length::Fill).height(Length::Fill))
        .interaction(iced::mouse::Interaction::Idle)
        .on_scroll(|_| Message::Noop)
        .on_press(Message::CloseOverlay);

    let anchored = container(iced::widget::opaque(panel))
        .width(Length::Fill)
        .height(Length::Fill)
        .padding(Padding {
            top: TOOLBAR_H + 8.0,
            right: 12.0,
            bottom: 16.0,
            left: 16.0,
        })
        .align_x(iced::alignment::Horizontal::Right)
        .align_y(iced::alignment::Vertical::Top);

    stack![backdrop, anchored].into()
}

pub(in crate::app) fn picker_hint_footer<'a>(pal: Palette) -> Element<'a, Message> {
    let hint = |k: &'static str, label: &'static str| -> Element<'a, Message> {
        irow![
            container(text(crate::platform::keys(k)).size(11).color(pal.fg))
                .padding(Padding::from([2, 6]))
                .style(move |_| container::Style {
                    background: Some(pal.chip().into()),
                    border: Border {
                        color: pal.border(),
                        width: 1.0,
                        radius: theme::radius::XS.into(),
                    },
                    ..Default::default()
                }),
            Space::new().width(6),
            text(label).size(11).color(pal.subtle),
        ]
        .align_y(iced::Alignment::Center)
        .into()
    };
    let divider = container(Space::new().height(1.0))
        .width(Length::Fill)
        .style(move |_| container::Style {
            background: Some(pal.rule.into()),
            ..Default::default()
        });
    let row = irow![
        hint("↑↓", "navigate"),
        Space::new().width(14),
        hint("←", "up"),
        Space::new().width(14),
        hint("→", "descend"),
        Space::new().width(14),
        hint("␣", "descend / open"),
        Space::new().width(14),
        // A click on a folder row descends; a double-click opens it, as ↵.
        hint("↵", "open / double-click"),
        Space::new().width(Length::Fill),
        hint("Esc", "close"),
    ]
    .align_y(iced::Alignment::Center);
    column![
        divider,
        container(row)
            .padding(Padding::from([8, 14]))
            .width(Length::Fill),
    ]
    .into()
}

/// A compact inline row of `key — label` hint pills, matching the picker footer
/// style (chip cap, hairline border, subtle label). Reused for floating mind
/// map hints and the sidebar tab-row hint.
pub(in crate::app) fn hint_pills<'a>(
    items: &[(&'a str, &'a str)],
    pal: Palette,
) -> Element<'a, Message> {
    let mut row = irow![].align_y(iced::Alignment::Center);
    for (i, (k, label)) in items.iter().enumerate() {
        if i > 0 {
            row = row.push(Space::new().width(12));
        }
        let pill = irow![
            container(text(crate::platform::keys(k)).size(11).color(pal.fg))
                .padding(Padding::from([2, 6]))
                .style(move |_| container::Style {
                    background: Some(pal.chip().into()),
                    border: Border {
                        color: pal.border(),
                        width: 1.0,
                        radius: theme::radius::XS.into(),
                    },
                    ..Default::default()
                }),
            Space::new().width(6),
            text(label.to_string()).size(11).color(pal.subtle),
        ]
        .align_y(iced::Alignment::Center);
        row = row.push(pill);
    }
    row.into()
}

pub(in crate::app) fn overlay_frame<'a>(
    content: Element<'a, Message>,
    pal: Palette,
    max_w: f32,
    max_h: f32,
) -> Element<'a, Message> {
    let content = stack![content, list_pointer_tracker()];
    let panel = container(content)
        .max_width(max_w)
        .max_height(max_h)
        .width(Length::Fill)
        .height(Length::Fill)
        .clip(true)
        .style(move |_| container::Style {
            background: Some(pal.popover().into()),
            border: Border {
                color: pal.border(),
                width: 1.0,
                radius: theme::radius::LG.into(),
            },
            shadow: theme::shadow::DIALOG,
            ..Default::default()
        });

    let scrim = modal_scrim(Message::CloseOverlay);

    // The panel is `Fill` tall up to `max_h`, so its box has a fixed height
    // and a fixed top while the result list filters. Centering that box (not
    // the content) keeps the input row still.
    // Opaque: a click on blank panel space must not reach the scrim.
    let centered = container(iced::widget::opaque(panel))
        .padding(Padding::from([40, 40]))
        .center_x(Length::Fill)
        .center_y(Length::Fill);

    iced::widget::stack![scrim, centered].into()
}

/// "Save changes before closing?" confirmation for the red close button and
/// ⌘Q. Esc or a backdrop click cancels; Enter saves, then closes; ⌘D closes
/// without saving.
pub(in crate::app) fn close_confirm_overlay<'a>(
    file: Option<&Path>,
    pal: Palette,
) -> Element<'a, Message> {
    let name = file
        .and_then(|path| path.file_name())
        .and_then(|name| name.to_str())
        .unwrap_or("this document");
    let mut title_font = iced::Font::with_name("Inter");
    title_font.weight = iced::font::Weight::Semibold;
    let title = text(format!("Save changes to {name}?"))
        .size(15)
        .font(title_font)
        .color(pal.fg);
    let body = text("Your edits are lost if you close without saving.")
        .size(13)
        .color(pal.muted);
    let actions = irow![
        secondary_button("Don't Save", pal).on_press(Message::CloseConfirmDiscard),
        Space::new().width(Length::Fill),
        secondary_button("Cancel", pal).on_press(Message::CloseConfirmCancel),
        primary_button("Save", pal).on_press(Message::CloseConfirmSave),
    ]
    .spacing(8)
    .align_y(iced::Alignment::Center);
    let hints = hint_pills(
        &[("Esc", "cancel"), ("⌘D", "don't save"), ("Enter", "save")],
        pal,
    );
    let card = container(column![title, body, Space::new().height(8), actions, hints].spacing(8))
        .padding(Padding::from([20, 22]))
        .max_width(440.0)
        .style(move |_| container::Style {
            background: Some(pal.popover().into()),
            border: Border {
                color: pal.border(),
                width: 1.0,
                radius: theme::radius::LG.into(),
            },
            shadow: theme::shadow::DIALOG,
            ..Default::default()
        });
    let scrim = modal_scrim(Message::CloseConfirmCancel);
    // Opaque: a click on blank card space must not reach the scrim.
    let centered = container(iced::widget::opaque(card))
        .padding(Padding::from([40, 40]))
        .center_x(Length::Fill)
        .center_y(Length::Fill);
    stack![scrim, centered].into()
}
