//! Modal overlays: folder picker, file finder, command palette, themes, and the shortcuts sheet.

use super::*;
// Explicit import: the `column!` macro is otherwise ambiguous between the glob
// import and iced's exported macro.
use iced::widget::column;
use iced::widget::tooltip::Position;

pub(in crate::app) fn folder_picker_overlay<'a>(
    pk: Option<&'a Picker>,
    selected: usize,
    pal: Palette,
) -> Element<'a, Message> {
    let panel: Element<'a, Message> = if let Some(pk) = pk {
        let mut crumb_row = irow![
            action_tip(
                ghost_lu(ic::HOME, pal).on_press(Message::PickerHome),
                "Home Folder",
                None,
                Position::Bottom,
                pal,
            ),
            action_tip(
                ghost_lu(ic::ARROW_UP, pal).on_press(Message::PickerParent),
                "Parent Folder",
                Some("←"),
                Position::Bottom,
                pal,
            ),
            Space::new().width(8),
        ]
        .spacing(2)
        .align_y(iced::Alignment::Center);
        for (label, path) in pk.breadcrumbs() {
            crumb_row = crumb_row.push(text("/").color(pal.subtle).size(12));
            crumb_row = crumb_row.push(
                button(text(label).size(12).color(pal.fg))
                    .padding(Padding::from([3, 6]))
                    .style(move |_, status| hover_style(status, pal.fg, pal))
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
            list = list.push(empty_note("Empty folder", pal));
        } else {
            for (i, e) in pk.entries.iter().enumerate() {
                let is_sel = i == selected;
                let (glyph, on_press) = if e.is_dir {
                    (ic::FOLDER, Message::PickerNavigate(e.path.clone()))
                } else {
                    (ic::FILE_TEXT, Message::PickerOpenFile(e.path.clone()))
                };
                let content = irow![
                    icon::glyph(glyph, 13.0, pal.subtle),
                    text(e.name.clone()).size(13).color(pal.fg),
                ]
                .spacing(10)
                .align_y(iced::Alignment::Center);
                let row = overlay_row(content, is_sel, on_press, pal);
                list = list.push(hover_row(row, is_sel, Message::OverlayHover(i)));
            }
        }
        column![header, overlay_list(list, pal), picker_hint_footer(pal)].into()
    } else {
        text("No picker").into()
    };

    overlay_frame(panel, pal, 640.0, 560.0)
}

pub(in crate::app) fn file_finder_overlay<'a>(
    query: &'a str,
    files: Vec<(PathBuf, String, i32)>,
    selected: usize,
    pal: Palette,
) -> Element<'a, Message> {
    let input = overlay_query_row("Find file… (fuzzy)", query, pal);

    let mut list = Column::new().spacing(0).padding(Padding::from([6, 8]));
    let more = file_finder_more_label(files.len());
    if files.is_empty() {
        list = list.push(empty_note("No matches", pal));
    } else {
        for (i, (p, rel, _)) in files.into_iter().enumerate().take(FILE_FINDER_ROW_CAP) {
            let is_sel = i == selected;
            let parent = std::path::Path::new(&rel)
                .parent()
                .map(|x| x.to_string_lossy().into_owned())
                .unwrap_or_default();
            let name = std::path::Path::new(&rel)
                .file_name()
                .map(|x| x.to_string_lossy().into_owned())
                .unwrap_or_else(|| rel.clone());
            let inner = irow![
                text(name).size(13).color(pal.fg),
                Space::new().width(8),
                text(parent).size(12).color(pal.subtle),
            ]
            .align_y(iced::Alignment::Center);
            let row = overlay_row(inner, is_sel, Message::OpenFileFinderPath(p.clone()), pal);
            let row = mouse_area(row).on_right_press(Message::FileFinderContextMenu(p));
            list = list.push(hover_row(row, is_sel, Message::OverlayHover(i)));
        }
    }
    if let Some(more) = more {
        list = list
            .push(container(text(more).size(12).color(pal.subtle)).padding(Padding::from([8, 12])));
    }
    query_overlay(input, list, pal, 600.0, 460.0)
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

pub(in crate::app) const QUICK_SLOT_SHORTCUT_HINTS: &[(&str, &str)] = &[
    ("⌘1–9", "Activate slots 1 to 9"),
    (QUICK_SLOT_ASSIGN_HINT, "Assign current file to slot"),
    ("⌘↑", "Previous slot (outside Zen)"),
    ("⌘↓", "Next slot (outside Zen)"),
    ("⌘W", "Close active slot"),
    ("⌘⇧W", "Close window"),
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
                sheet_action("⌘O", "Open Folder", Message::OpenFolderPicker),
                sheet_action("⌘R", "Refresh File / Folder", Message::Refresh),
                sheet_action("⌘⌥R", "Reveal File in Finder", Message::RevealFileInFinder),
                sheet_action("⌘⌥C", "Copy Focused File Path", Message::CopyFilePath),
                sheet_action("⌘P", "Find File in Workspace", Message::OpenFileFinder),
                sheet_action("⌘S", "Save", Message::SaveFile),
            ],
        ),
        (
            "Navigation",
            vec![
                sheet_row("⌘[ ⌘]", "Go Back / Forward"),
                sheet_action("⌘F", "Find in Document", Message::ToggleSearch),
                sheet_action("⌘⇧F", "Search All Files", Message::OpenVaultSearch),
                sheet_row("⌘A ⌘C", "Copy Whole Document"),
                sheet_action("Home / g", "Reader top (outside Zen)", Message::ScrollToTop),
                sheet_action(
                    "End / G",
                    "Reader bottom (outside Zen)",
                    Message::ScrollToBottom,
                ),
                sheet_row("j k", "Scroll down / up"),
                sheet_row("Space ⇧Space", "Page down / up"),
                sheet_row("↑ ↓", "Move outline / tree selection"),
                sheet_row("← →", "Files / Outline tab"),
                sheet_row("Enter", "Jump to selection"),
            ],
        ),
        (
            "View",
            vec![
                sheet_action("⌘B", "Toggle Sidebar", Message::ToggleSidebar),
                sheet_action("⌘E", "Toggle Zen Edit", Message::ToggleViewMode),
                sheet_row("Esc", "Exit Zen Edit"),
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
                sheet_row("⌘← ⌘→", "Zen line start / end"),
                sheet_row("⌘↑ ⌘↓", "Zen document start / end"),
                sheet_row("⌘Z ⌘⇧Z", "Zen undo / redo"),
            ],
        ),
        (
            "Mindmap",
            vec![
                sheet_action("⌘M", "Toggle Mindmap", Message::ToggleMindmap),
                sheet_action("⌘⇧M", "Full Mindmap Mode", Message::ToggleFullMindmap),
                sheet_row("⌘K 0–6", "Show Through Node Level"),
                sheet_row("⌘⌥B", "Toggle Panel"),
                sheet_row("⌘⌥W", "Cycle Panel Width"),
                sheet_row("= −", "Zoom Graph In / Out"),
                sheet_row("0", "Reset Graph Zoom (100%)"),
                sheet_row("← ↑ → ↓", "Navigate nodes"),
                sheet_row("Space", "Fold / unfold node"),
            ],
        ),
        (
            "Quick Slots",
            QUICK_SLOT_SHORTCUT_HINTS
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
    let (general, file, navigation, view, edit, mindmap, slots) =
        (next(), next(), next(), next(), next(), next(), next());

    // Three balanced columns so the sheet is compact and nothing clips:
    // General + File + Quick Slots | Navigation + Edit | View + Mindmap.
    let columns = [
        vec![general, file, slots],
        vec![navigation, edit],
        vec![view, mindmap],
    ];

    let mut cols = irow![].spacing(24);
    for col_groups in columns {
        let mut col = Column::new().width(Length::Fixed(300.0));
        for (gi, (title, rows)) in col_groups.into_iter().enumerate() {
            let top = if gi == 0 { 0.0 } else { 16.0 };
            let header_font = inter(iced::font::Weight::Semibold);
            col = col.push(
                container(text(title).size(11).color(pal.muted).font(header_font)).padding(
                    Padding {
                        top,
                        bottom: 5.0,
                        left: 2.0,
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
        Position::Left,
        pal,
    ))
    .id(SHORTCUTS_CLOSE_ID);
    let card = stack![
        container(cols).padding(Padding::from([34, 40])),
        container(close)
            .width(Length::Fill)
            .padding(Padding::from([6, 6]))
            .align_x(iced::alignment::Horizontal::Right),
    ];

    // Dedicated frame: vertically centered (equal top/bottom margin). Scrim
    // darkness matches the command palette (`overlay_frame`).
    let panel = container(card)
        .id(SHORTCUTS_SHEET_ID)
        .max_width(1060.0)
        .max_height(630.0)
        .style(move |_| framed(pal.popover(), theme::radius::LG, pal).shadow(theme::shadow::SHEET));
    modal(panel, [60, 40], Message::CloseOverlay)
}

/// `panel` centered over the dimming scrim, `margin` from the window's
/// edges. A press on the scrim sends `on_dismiss`.
fn modal<'a>(
    panel: impl Into<Element<'a, Message>>,
    margin: [u16; 2],
    on_dismiss: Message,
) -> Element<'a, Message> {
    // Opaque: a click on blank panel space must not reach the scrim.
    let centered = container(iced::widget::opaque(panel))
        .padding(Padding::from(margin))
        .center_x(Length::Fill)
        .center_y(Length::Fill);
    stack![modal_scrim(on_dismiss), centered].into()
}

/// One sheet row, 28 px tall. A row with an action is a button that
/// closes the sheet and runs it; the others only read.
fn sheet_row_view<'a>(row: SheetRow, pal: Palette) -> Element<'a, Message> {
    let content = irow![
        container(key_caps(row.keys, pal)).width(Length::Fixed(118.0)),
        text(row.label).size(13).color(pal.fg),
    ]
    .spacing(12)
    .align_y(iced::Alignment::Center);
    let padding = Padding::from([2, 2]);
    match row.action {
        Some(action) => button(content)
            .padding(padding)
            .width(Length::Fill)
            .style(move |_, status| flat_style(status, pal.fg, theme::radius::SM, pal))
            .on_press(Message::ShortcutSheetRun(Box::new(action)))
            .into(),
        None => container(content).padding(padding).into(),
    }
}

/// Split a shortcut string into key-cap labels. Space-separated combos;
/// within a combo each character gets its own cap, except multi-letter words
/// (e.g. `Enter`, `Space`) and digit ranges (e.g. `1–9`), which stay whole.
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
const SHEET_KEY_CAP: f32 = 24.0;
/// The Command Palette's smaller key caps, which fit its 32 px rows.
const PALETTE_KEY_CAP: f32 = 18.0;

/// [`key_caps`] at a cap height of `cap` px.
pub(in crate::app) fn key_caps_sized<'a>(
    keys: &str,
    pal: Palette,
    cap: f32,
) -> Element<'a, Message> {
    let mut row = irow![].spacing(cap / 6.0).align_y(iced::Alignment::Center);
    for label in key_cap_labels(keys) {
        let multi = label.chars().count() > 1;
        let cap_text = text(label)
            .size(cap / 2.0)
            .color(pal.fg)
            .font(editor_font());
        // Square for single glyphs; wider but the same height for words.
        let w = if multi {
            Length::Shrink
        } else {
            Length::Fixed(cap)
        };
        row = row.push(
            container(cap_text)
                .width(w)
                .height(Length::Fixed(cap))
                .padding(if multi {
                    Padding::from([0.0, cap / 3.0])
                } else {
                    Padding::ZERO
                })
                .align_x(iced::alignment::Horizontal::Center)
                .align_y(iced::alignment::Vertical::Center)
                .style(move |_| framed(pal.chip(), theme::radius::SM, pal)),
        );
    }
    row.into()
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
            Position::Bottom,
            pal,
        ))
        .id(id)
        .into()
    })
}

/// An overlay's query field.
fn overlay_query_input<'a>(
    placeholder: &'a str,
    query: &'a str,
    pal: Palette,
) -> iced::widget::TextInput<'a, Message> {
    text_input(placeholder, query)
        .id(App::overlay_input_id())
        .on_input(Message::OverlayQueryChanged)
        .on_submit(Message::OverlayConfirm)
        .padding(Padding::from([10, 14]))
        .size(14)
        .style(move |_, _| field_style(Color::TRANSPARENT, Border::default(), pal))
}

/// An overlay's query field with its clear button at the right end.
fn overlay_query_row<'a>(
    placeholder: &'a str,
    query: &'a str,
    pal: Palette,
) -> Element<'a, Message> {
    let mut row =
        irow![overlay_query_input(placeholder, query, pal)].align_y(iced::Alignment::Center);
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

/// One 32 px row of an overlay's result list.
fn overlay_row<'a>(
    content: impl Into<Element<'a, Message>>,
    selected: bool,
    on_press: Message,
    pal: Palette,
) -> button::Button<'a, Message> {
    button(content)
        .padding(Padding::from([7, 12]))
        .width(Length::Fill)
        .height(Length::Fixed(32.0))
        .style(list_row_style(selected, pal))
        .on_press(on_press)
}

/// An overlay's result list, which scrolls.
fn overlay_list<'a>(list: Column<'a, Message>, pal: Palette) -> Element<'a, Message> {
    scrollable(list)
        .id(App::overlay_scroll_id())
        .on_scroll(Message::OverlayScrolled)
        .height(Length::Fill)
        .direction(slim_scroll_direction())
        .style(move |_, status| sleek_scrollable_style(status, pal, true))
        .into()
}

/// The frame of an overlay that filters a list: the query field, a rule, and
/// the results.
fn query_overlay<'a>(
    input: Element<'a, Message>,
    list: Column<'a, Message>,
    pal: Palette,
    max_w: f32,
    max_h: f32,
) -> Element<'a, Message> {
    let content = column![input, rule(pal.rule), overlay_list(list, pal)];
    overlay_frame(content.into(), pal, max_w, max_h)
}

pub(in crate::app) fn command_overlay<'a>(
    query: &'a str,
    cmds: Vec<(&'static str, Message, i32)>,
    selected: usize,
    pal: Palette,
) -> Element<'a, Message> {
    let input = overlay_query_row("Run a command…", query, pal);

    let mut list = Column::new().spacing(0).padding(Padding::from([6, 8]));
    if cmds.is_empty() {
        list = list.push(empty_note("No commands", pal));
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
            let row = overlay_row(content, is_sel, Message::OverlayPick(i), pal);
            list = list.push(hover_row(row, is_sel, Message::OverlayHover(i)));
        }
    }
    query_overlay(input, list, pal, 560.0, 420.0)
}

pub(in crate::app) fn theme_overlay<'a>(
    query: &'a str,
    themes: Vec<ThemeEntry>,
    selected: usize,
    current: theme::ThemeId,
    pal: Palette,
) -> Element<'a, Message> {
    let input = container(overlay_query_input("Pick theme…", query, pal));

    let mut list = Column::new().spacing(0).padding(Padding::from([6, 8]));
    for (i, t) in themes.into_iter().enumerate() {
        let is_sel = i == selected;
        let is_current = t.matches_current(&current);
        let swatch_pal = t.palette();
        // A swatch wears its own theme's border, not the current one's.
        let swatch = |color: Color| {
            container(
                Space::new()
                    .width(Length::Fixed(14.0))
                    .height(Length::Fixed(14.0)),
            )
            .style(move |_| framed(color, theme::radius::XS, swatch_pal))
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
                Space::new().width(4),
                swatch(swatch_pal.bg),
                Space::new().width(2),
                swatch(swatch_pal.accent),
                Space::new().width(8),
                text(label).size(13).color(pal.fg),
            ]
            .align_y(iced::Alignment::Center),
        )
        .padding(Padding::from([7, 12]))
        .width(Length::Fill)
        .style(list_row_style(is_sel, pal))
        .on_press(Message::OverlayPick(i));
        list = list.push(hover_row(row, is_sel, Message::OverlayHover(i)));
    }
    query_overlay(input.into(), list, pal, 480.0, 420.0)
}

/// One `key — label` hint: the key on a chip cap, then the subtle label.
fn hint_pill<'a>(key: &'a str, label: &'a str, pal: Palette) -> Element<'a, Message> {
    irow![
        container(text(key).size(11).color(pal.fg))
            .padding(Padding::from([2, 6]))
            .style(move |_| framed(pal.chip(), theme::radius::XS, pal)),
        Space::new().width(6),
        text(label).size(11).color(pal.subtle),
    ]
    .align_y(iced::Alignment::Center)
    .into()
}

pub(in crate::app) fn picker_hint_footer<'a>(pal: Palette) -> Element<'a, Message> {
    let hint = |key, label| hint_pill(key, label, pal);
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
        hint("⎋", "close"),
    ]
    .align_y(iced::Alignment::Center);
    column![
        rule(pal.rule),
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
    for (i, &(key, label)) in items.iter().enumerate() {
        if i > 0 {
            row = row.push(Space::new().width(12));
        }
        row = row.push(hint_pill(key, label, pal));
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
        .style(move |_| dialog_style(pal));
    // The panel is `Fill` tall up to `max_h`, so its box has a fixed height
    // and a fixed top while the result list filters. Centering that box (not
    // the content) keeps the input row still.
    modal(panel, [40, 40], Message::CloseOverlay)
}

/// A dialog's box: the popover fill, the hairline border, and a shadow.
fn dialog_style(pal: Palette) -> container::Style {
    framed(pal.popover(), theme::radius::LG, pal).shadow(theme::shadow::DIALOG)
}

/// A confirmation card over the scrim: `title`, `body`, then `rows` (the
/// buttons and the key hints). A press on the scrim sends `on_cancel`.
fn confirm_dialog<'a>(
    title: String,
    body: impl text::IntoFragment<'a>,
    rows: impl IntoIterator<Item = Element<'a, Message>>,
    on_cancel: Message,
    pal: Palette,
) -> Element<'a, Message> {
    let title = text(title)
        .size(15)
        .font(inter(iced::font::Weight::Semibold))
        .color(pal.fg);
    let body = text(body).size(13).color(pal.muted);
    let content = column![title, body, Space::new().height(8)]
        .extend(rows)
        .spacing(8);
    let card = container(content)
        .padding(Padding::from([20, 22]))
        .max_width(440.0)
        .style(move |_| dialog_style(pal));
    modal(card, [40, 40], on_cancel)
}

/// "Replace Quick Slot N?" confirmation. Esc or a backdrop click cancels;
/// Enter or the primary button replaces.
pub(in crate::app) fn quick_slot_replace_overlay<'a>(
    pending: &QuickSlotReplace,
    pal: Palette,
) -> Element<'a, Message> {
    let slot = pending.index + 1;
    let file_name = |relative: &str| {
        std::path::Path::new(relative)
            .file_name()
            .and_then(|name| name.to_str())
            .map(str::to_owned)
            .unwrap_or_else(|| relative.to_owned())
    };
    // A slot of another workspace names it, as the rail tooltip does.
    let current = match pending.current_workspace.as_deref() {
        Some(workspace) => format!("{} — {workspace}", file_name(&pending.current)),
        None => file_name(&pending.current),
    };
    let body = format!(
        "Slot {slot} holds {current}. Replace it with {}?",
        file_name(&pending.incoming)
    );
    let actions = irow![
        hint_pills(&[("Esc", "cancel"), ("Enter", "replace")], pal),
        Space::new().width(Length::Fill),
        outlined_pill("Cancel", pal.fg, pal).on_press(Message::QuickSlotReplaceCancel),
        primary_button("Replace", pal).on_press(Message::QuickSlotReplaceConfirm),
    ]
    .spacing(8)
    .align_y(iced::Alignment::Center);
    confirm_dialog(
        format!("Replace Quick Slot {slot}?"),
        body,
        [actions.into()],
        Message::QuickSlotReplaceCancel,
        pal,
    )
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
    confirm_dialog(
        format!("Save changes to {name}?"),
        "Your edits are lost if you close without saving.",
        [actions.into(), hints],
        Message::CloseConfirmCancel,
        pal,
    )
}
