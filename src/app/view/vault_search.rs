//! The full-page workspace search results view (⌘⇧F).

use super::*;
// Explicit import: the `column!` macro is otherwise ambiguous between the glob
// import and iced's exported macro.
use iced::widget::column;

/// Vault-wide search results page (Zed-style). Fills the reader area. Query bar
/// plus match count on top, results grouped under collapsible file headers,
/// best file first. Each hit shows its section and surrounding lines with line
/// numbers and the matched words highlighted. Arrow keys move the cursor over
/// visible hits, Enter/click open the file at the line, Tab shows more from the
/// file, Esc exits.
pub(in crate::app) fn vault_search_page<'a>(
    app: &'a App,
    pal: Palette,
    // Page fill; clear when the window glass shows through the reader.
    fill: Color,
) -> Element<'a, Message> {
    let query = app.vault_query.as_str();
    let hits = app.vault_results.as_slice();
    let cursor = app.vault_cursor;
    // The results shown stay up while a search for an edited query runs.
    let current = app.vault_searched_query.as_deref() == Some(query);
    let count_text = if query.is_empty() || (hits.is_empty() && current) {
        String::new()
    } else if hits.is_empty() {
        "Searching…".to_string()
    } else {
        let count = |n: usize, one: &str, many: &str| match n {
            1 => format!("1 {one}"),
            _ => format!("{n} {many}"),
        };
        let mut text = format!(
            "{} in {}",
            count(app.vault_match_count, "match", "matches"),
            count(app.vault_file_count, "file", "files"),
        );
        if app.vault_truncated {
            text.push_str(", best shown");
        }
        text
    };
    let bar = container(
        irow![text_input("Search all files…", query)
            .id(App::vault_input_id())
            .on_input(Message::VaultQueryChanged)
            .on_submit(Message::VaultEnter)
            .padding(Padding::from([8, 12]))
            .size(14)
            .style(move |_, _| iced::widget::text_input::Style {
                background: Color::TRANSPARENT.into(),
                border: Border::default(),
                icon: pal.muted,
                placeholder: pal.subtle,
                value: pal.fg,
                selection: pal.selection,
            }),]
        .push(query_clear_button(
            query,
            VAULT_QUERY_CLEAR_ID,
            Message::VaultQueryClear,
            pal,
        ))
        .push(text(count_text).size(12).color(pal.subtle))
        .extend([
            // Pointer paths for Enter (search) and Esc (close).
            container(ghost_lu(icon::ic::SEARCH, pal).on_press(Message::VaultRunSearch))
                .id(App::vault_search_button_id())
                .into(),
            container(ghost_lu(icon::ic::X, pal).on_press(Message::VaultClose))
                .id(App::vault_close_button_id())
                .into(),
        ])
        .spacing(12)
        .align_y(iced::Alignment::Center),
    )
    .padding(Padding::from([6, 14]))
    .width(Length::Fill);

    let mut list = Column::new().spacing(0).padding(Padding::from([6, 10]));
    let note = |note: &'static str| container(text(note).color(pal.subtle).size(13)).padding(14);
    if query.is_empty() {
        list = list.push(note(
            "Type words in any order. Use \"quotes\" for an exact phrase.",
        ));
    } else if hits.is_empty() {
        if current {
            list = list.push(note("No matches"));
        }
    } else {
        // Virtualized results list. Walk all hits once to build a flat row model
        // (one Header per file run, one Hit per visible hit, one More for the
        // hits a file holds back) with estimated
        // heights, then render only the rows intersecting the viewport plus an
        // overscan — and always the cursor row, so the cursor-follow scroll
        // Operation can measure its real bounds by anchor id. Skipped rows above
        // and below collapse into `Space` of their summed estimated heights so
        // the scrollbar extent and positions stay correct.
        enum Row<'a> {
            Header {
                path: &'a std::path::Path,
                matches: usize,
                folded: bool,
            },
            Hit {
                hi: usize,
                vis_idx: usize,
            },
            More {
                path: &'a std::path::Path,
                held_back: usize,
                expanded: bool,
            },
        }

        // Build the row model, best file first.
        let mut rows: Vec<Row<'_>> = Vec::new();
        let mut vis = 0usize;
        let mut idx = 0usize;
        while idx < hits.len() {
            let path = hits[idx].path.as_path();
            let folded = app.vault_collapsed.contains(path);
            let expanded = app.vault_expanded.contains(path);
            rows.push(Row::Header {
                path,
                matches: hits[idx].file_matches,
                folded,
            });
            let mut held_back = 0;
            while idx < hits.len() && hits[idx].path == path {
                held_back += usize::from(hits[idx].more);
                if !folded && (expanded || !hits[idx].more) {
                    rows.push(Row::Hit {
                        hi: idx,
                        vis_idx: vis,
                    });
                    vis += 1;
                }
                idx += 1;
            }
            if held_back > 0 && !folded {
                rows.push(Row::More {
                    path,
                    held_back,
                    expanded,
                });
            }
        }

        let row_h = |row: &Row<'_>| -> f32 {
            match row {
                Row::Header { .. } => HEADER_H,
                Row::Hit { hi, .. } => hit_height(&hits[*hi]),
                Row::More { .. } => MORE_H,
            }
        };

        // Cumulative tops + total height from the estimates.
        let mut tops: Vec<f32> = Vec::with_capacity(rows.len());
        let mut y = 0.0f32;
        for r in &rows {
            tops.push(y);
            y += row_h(r);
        }
        let total_h = y;

        // Viewport window in content coordinates (fall back to "render all" until
        // the first scroll event lands a viewport).
        let virtualize = std::env::var("RMDV_NO_VIRT").is_err();
        let (win_top, win_bot) = match (virtualize, app.vault_viewport.as_ref()) {
            (true, Some(vp)) => {
                let off = vp.absolute_offset().y;
                let vh = vp.bounds().height;
                const OVERSCAN: f32 = 600.0;
                (off - OVERSCAN, off + vh + OVERSCAN)
            }
            _ => (0.0, total_h),
        };

        let in_window = |i: usize| -> bool {
            let top = tops[i];
            let bot = top + row_h(&rows[i]);
            bot >= win_top && top <= win_bot
        };

        // Render with a leading spacer for skipped rows, the windowed rows, and a
        // trailing spacer. The cursor's hit row is force-rendered even if off the
        // window so its anchor id exists for measurement.
        let mut skipped_above = 0.0f32;
        let mut pending_below = 0.0f32;
        let mut started = false;
        for (i, r) in rows.iter().enumerate() {
            let is_cursor_row = matches!(r, Row::Hit { vis_idx, .. } if *vis_idx == cursor);
            let render = in_window(i) || is_cursor_row;
            if !render {
                if started {
                    pending_below += row_h(r);
                } else {
                    skipped_above += row_h(r);
                }
                continue;
            }
            if !started {
                if skipped_above > 0.0 {
                    list = list.push(Space::new().height(skipped_above));
                }
                started = true;
            } else if pending_below > 0.0 {
                // Reclaim a gap created by jumping to the cursor row out of window.
                list = list.push(Space::new().height(pending_below));
                pending_below = 0.0;
            }

            match r {
                Row::Header {
                    path,
                    matches,
                    folded,
                } => {
                    let rel = app
                        .workspace
                        .as_deref()
                        .and_then(|ws| path.strip_prefix(ws).ok())
                        .unwrap_or(path);
                    let name = rel.file_name().unwrap_or(rel.as_os_str());
                    let folder = rel.parent().map(|p| p.to_string_lossy());
                    let chevron = if *folded {
                        icon::ic::CHEVRON_RIGHT
                    } else {
                        icon::ic::CHEVRON_DOWN
                    };
                    let single = |label: String, size: f32, color: Color| {
                        text(label)
                            .size(size)
                            .color(color)
                            .wrapping(iced::widget::text::Wrapping::None)
                    };
                    let mut header_row = irow![
                        icon::glyph(chevron, 13.0, pal.accent),
                        single(name.to_string_lossy().into_owned(), 13.0, pal.accent),
                    ]
                    .spacing(8)
                    .align_y(iced::Alignment::Center);
                    if *matches > 1 {
                        header_row = header_row.push(single(matches.to_string(), 12.0, pal.muted));
                    }
                    if let Some(folder) = folder.filter(|folder| !folder.is_empty()) {
                        header_row = header_row.push(single(folder.into_owned(), 12.0, pal.subtle));
                    }
                    let header_row = header_row.clip(true);
                    let path = path.to_path_buf();
                    let header = button(header_row)
                        .padding(Padding::from([6, 8]))
                        .width(Length::Fill)
                        .style(move |_, status| button::Style {
                            background: match status {
                                button::Status::Hovered => Some(Background::Color(pal.hover())),
                                _ => None,
                            },
                            text_color: pal.accent,
                            border: Border {
                                radius: theme::radius::SM.into(),
                                ..Default::default()
                            },
                            ..Default::default()
                        })
                        .on_press(Message::VaultToggleFile(path));
                    list = list.push(header);
                }
                Row::Hit { hi, vis_idx } => {
                    let hi = *hi;
                    let is_cursor = *vis_idx == cursor;
                    let hit = &hits[hi];
                    let mut block = Column::new().spacing(ROW_GAP);
                    if !hit.section.is_empty() {
                        block = block.push(section_row(&hit.section, pal));
                    }
                    if hit.context.is_empty() {
                        block = block.push(section_row("The name matches", pal));
                    }
                    for cl in &hit.context {
                        block = block.push(context_line_row(cl, is_cursor, pal));
                    }
                    let row = button(block)
                        .padding(Padding::from([6, 8]))
                        .width(Length::Fill)
                        .style(list_row_style(is_cursor, pal))
                        .on_press(Message::VaultOpenHit(hi));
                    let row = mouse_area(row).on_right_press(Message::VaultHitContextMenu(hi));
                    let vis_idx = *vis_idx;
                    let row = hover_row(row, is_cursor, Message::VaultHover(vis_idx));
                    // Stable id so cursor-follow can scroll by measured bounds.
                    let row = container(row)
                        .id(App::vault_match_anchor_id(vis_idx))
                        .width(Length::Fill);
                    list = list.push(row);
                }
                Row::More {
                    path,
                    held_back,
                    expanded,
                } => {
                    let label = if *expanded {
                        "Show fewer".to_string()
                    } else {
                        format!("Show {held_back} more")
                    };
                    let more = button(text(label).size(12))
                        .padding(Padding::from([4.0, 8.0]).left(8.0 + GUTTER_PX))
                        .style(move |_, status| button::Style {
                            background: None,
                            text_color: match status {
                                button::Status::Hovered => pal.accent,
                                _ => pal.muted,
                            },
                            ..Default::default()
                        })
                        .on_press(Message::VaultToggleMore(path.to_path_buf()));
                    list = list.push(more);
                }
            }
        }
        // Trailing spacer for everything skipped after the last rendered row.
        if pending_below > 0.0 {
            list = list.push(Space::new().height(pending_below));
        }
    }

    // Constrain the results column to a comfortable reading width so long lines
    // wrap instead of sprawling edge-to-edge; centre it in the viewport.
    let list = container(container(list).max_width(1100.0).width(Length::Fill))
        .width(Length::Fill)
        .align_x(iced::Alignment::Center);

    let body = scrollable(list)
        .id(App::vault_scroll_id())
        .on_scroll(Message::VaultScrolled)
        .height(Length::Fill)
        .width(Length::Fill)
        .direction(slim_scroll_direction())
        .style(move |_, status| sleek_scrollable_style(status, pal, true));
    let body = stack![body, list_pointer_tracker()];

    let divider = container(Space::new().height(1.0))
        .width(Length::Fill)
        .style(move |_| container::Style {
            background: Some(pal.rule.into()),
            ..Default::default()
        });

    // A word that is nowhere in the folder was taken for a typo; say so.
    let corrected = app.vault_corrected.as_deref().map(|better| {
        container(
            container(
                text(format!("No match for “{query}”. Showing “{better}”."))
                    .size(13)
                    .color(pal.muted),
            )
            .padding(Padding::from([8, 18]))
            .max_width(1100.0)
            .width(Length::Fill),
        )
        .width(Length::Fill)
        .align_x(iced::Alignment::Center)
    });

    let footer = container(
        text(crate::platform::keys(
            "↑↓ move · ⏎ open · ⇥ more from the file · esc exit",
        ))
        .size(11)
        .color(pal.subtle),
    )
    .padding(Padding::from([6, 14]))
    .width(Length::Fill);

    container(
        column![bar, divider]
            .push(corrected)
            .push(body)
            .push(footer),
    )
    .width(Length::Fill)
    .height(Length::Fill)
    .style(move |_| container::Style {
        background: Some(fill.into()),
        ..Default::default()
    })
    .into()
}

// Exact row heights. Every line of a row is a fixed single line (no wrapping),
// so the spacers standing in for rows off screen match the real layout and do
// not drift against the measured scroll offset.

/// A file header: padding and one 13px line.
pub(in crate::app) const HEADER_H: f32 = 12.0 + 13.0 * 1.3;
/// The "Show 5 more" row: padding and one 12px line.
pub(in crate::app) const MORE_H: f32 = 8.0 + 12.0 * 1.3;
/// Padding above and below a hit's lines.
const ROW_PAD_H: f32 = 12.0;
/// Between a hit's lines.
const ROW_GAP: f32 = 1.0;

pub(in crate::app) fn hit_height(hit: &crate::vault_search::VaultHit) -> f32 {
    // A name match in a file without text is one plain line.
    let lines = hit.context.len().max(1) + usize::from(!hit.section.is_empty());
    ROW_PAD_H + lines as f32 * LINE_SIZE * LINE_H + (lines - 1) as f32 * ROW_GAP
}

/// Text size and line height of a result line; every row of a hit is one line.
const LINE_SIZE: f32 = 12.5;
const LINE_H: f32 = 1.4;

/// Width of the line-number gutter and the space after it: six monospace
/// chars at [`LINE_SIZE`], and the row spacing.
const GUTTER_PX: f32 = 6.0 * 0.6 * LINE_SIZE + 4.0;

/// Where a hit is in its file, above its lines and level with their text.
fn section_row(section: &str, pal: Palette) -> Element<'_, Message> {
    container(
        text(section)
            .size(11.5)
            .color(pal.muted)
            .wrapping(iced::widget::text::Wrapping::None),
    )
    .padding(Padding::ZERO.left(GUTTER_PX))
    .width(Length::Fill)
    .height(Length::Fixed(LINE_SIZE * LINE_H))
    .align_y(iced::Alignment::Center)
    .clip(true)
    .into()
}

/// One context line: a fixed-width line-number gutter + the source line as
/// markdown-highlighted `rich_text`. Matched words get a highlight background;
/// lines around the match are dimmed.
pub(in crate::app) fn context_line_row<'a>(
    cl: &'a crate::vault_search::ContextLine,
    is_cursor: bool,
    pal: Palette,
) -> Element<'a, Message> {
    use iced::widget::{rich_text, span};

    const SIZE: f32 = LINE_SIZE;

    // Plain (shrink-height) gutter text; a fixed-width box would let the row's
    // height be driven by container sizing rather than the text line.
    let gutter = text(format!("{:>5} ", cl.number))
        .size(SIZE)
        .line_height(LINE_H)
        .font(crate::fonts::MONO)
        .color(pal.subtle);

    let match_bg = if is_cursor {
        pal.match_current_bg
    } else {
        pal.match_bg
    };

    // Build (byte-range, color) segments from the highlight spans: highlighted
    // ranges get their style colour, gaps get the base colour. Matches are then
    // laid over them, splitting any segment that straddles one.
    let line = &cl.text;
    let base_color = if cl.is_match { pal.fg } else { pal.muted };
    let mut segs: Vec<(usize, usize, iced::Color)> = Vec::new();
    let mut cursor = 0usize;
    for sp in &cl.spans {
        let r = sp.range.clone();
        // Spans may overlap (highlight() emits nested captures); drop any that
        // starts inside a range already claimed, like the code-block renderer.
        if r.start < cursor || r.start >= line.len() {
            continue;
        }
        let end = r.end.min(line.len());
        if r.start > cursor {
            segs.push((cursor, r.start, base_color));
        }
        if end > r.start {
            segs.push((r.start, end, crate::render::style_color(sp.style, &pal)));
        }
        cursor = end;
    }
    if cursor < line.len() {
        segs.push((cursor, line.len(), base_color));
    }

    let mut rt: Vec<iced::advanced::text::Span<'a, Message, iced::Font>> = Vec::new();
    let mut push = |a: usize, b: usize, color: Color, marked: bool| {
        if a >= b {
            return;
        }
        let s = span(&line[a..b])
            .font(crate::fonts::MONO)
            .size(SIZE)
            .line_height(LINE_H)
            .color(color);
        rt.push(if marked { s.background(match_bg) } else { s });
    };
    for (lo, hi, color) in segs {
        let mut at = lo;
        for range in cl.ranges.iter().filter(|r| r.start < hi && r.end > lo) {
            let (start, end) = (range.start.max(lo), range.end.min(hi));
            push(at, start, color, false);
            push(start, end, if cl.is_match { color } else { pal.fg }, true);
            at = end;
        }
        push(at, hi, color, false);
    }
    if rt.is_empty() {
        rt.push(
            span(" ")
                .font(crate::fonts::MONO)
                .size(SIZE)
                .line_height(LINE_H)
                .color(base_color),
        );
    }

    // Single visual line per source line (Zed-style): no wrapping, so every row
    // is exactly one line tall. This keeps long / CJK / table lines from blowing
    // the row height up vertically AND makes the virtualization height estimate
    // exact. Overflow past the column width is clipped by the parent.
    let body = rich_text(rt)
        .size(SIZE)
        .line_height(LINE_H)
        .wrapping(iced::widget::text::Wrapping::None)
        .width(Length::Fill);

    irow![gutter, body]
        .width(Length::Fill)
        .height(Length::Fixed(SIZE * LINE_H))
        .spacing(4)
        .align_y(iced::Alignment::Center)
        .clip(true)
        .into()
}
