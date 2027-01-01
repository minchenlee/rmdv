//! Reading without losing your place: each file opens where it was left,
//! a closed tab comes back, and headings, links, and the neighboring files
//! are a key away.

use super::*;
use crate::reading_log::ReadingLog;
use crate::tabs::Tab;

/// Closed tabs ⌘⇧T can bring back; the oldest drops off first.
const CLOSED_TABS_MAX: usize = 25;
/// A file finder query ranks the files read last this much higher at most:
/// enough to settle near ties, less than one more matched letter.
const RECENT_BONUS: i32 = 9;

/// One row of the Go to Heading or Follow Link list.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct JumpRow {
    pub(super) label: String,
    /// Shown dimmed at the right end: where a link leads.
    pub(super) detail: String,
    /// Nesting below the document's top headings.
    pub(super) indent: u8,
    pub(super) target: JumpTarget,
}

#[derive(Debug, Clone, PartialEq)]
pub(super) enum JumpTarget {
    /// Outline section by index.
    Heading(usize),
    /// A link's destination, as written.
    Link(String),
}

/// The Go to Heading or Follow Link list, taken when it opens.
#[derive(Debug, Default)]
pub(super) struct JumpList {
    pub(super) rows: Vec<JumpRow>,
}

impl App {
    // --- Reading positions ---------------------------------------------------

    /// Write the reading log if it changed.
    pub(super) fn persist_reading_log(&mut self) {
        if let Some(store) = self.reading_log_store.as_deref() {
            self.reading_log.save(store);
        }
    }

    /// `path` was just opened by ordinary navigation: put the reader back
    /// where it was left, or at the top. The position applies once the new content reports
    /// its size (`BodyScrolled` applies `body_restore`), as for a tab.
    pub(super) fn resume_reading(&mut self, path: &Path) -> Task<Message> {
        // The body scrollable keeps the last file's offset, so a file with
        // no place to go back to needs the scroll to its top too.
        let to_top = iced::widget::operation::scroll_to(
            Self::scroll_id(),
            iced::widget::scrollable::AbsoluteOffset { x: 0.0, y: 0.0 },
        );
        let Some(position) = self.reading_log.resume_at(path) else {
            return to_top;
        };
        self.body_restore = Some(position);
        self.history.arriving = Some(position);
        // Closing or switching before that report must not lose the place.
        if let Some(tab) = self.tabs.active_tab_mut().filter(|tab| tab.path == path) {
            tab.context.body_position = position.fraction;
            tab.context.place = position.place;
        }
        // The reader reports a viewport only when it changes; from the top
        // it always does (see `restore_history_after_file`).
        to_top
    }

    /// Order the file finder's rows by what was read last. With no query the
    /// recent files lead, newest first, without the open one, so ⌘P Enter
    /// goes back to the previous file. With a query, recency settles ties.
    pub(super) fn rank_recent_files(&self, scored: &mut [(PathBuf, String, i32)], query: &str) {
        let ranks: HashMap<&Path, usize> = self
            .reading_log
            .paths()
            .filter(|path| Some(*path) != self.file.as_deref())
            .enumerate()
            .map(|(rank, path)| (path, rank))
            .collect();
        if query.is_empty() {
            scored.sort_by(|a, b| {
                let rank = |row: &(PathBuf, String, i32)| {
                    ranks.get(row.0.as_path()).copied().unwrap_or(usize::MAX)
                };
                rank(a).cmp(&rank(b)).then_with(|| a.1.cmp(&b.1))
            });
            return;
        }
        for (path, _, score) in scored.iter_mut() {
            if let Some(rank) = ranks.get(path.as_path()) {
                *score += (RECENT_BONUS - *rank as i32).max(1);
            }
        }
        scored.sort_by(|a, b| b.2.cmp(&a.2).then_with(|| a.1.cmp(&b.1)));
    }

    // --- Closed tabs ---------------------------------------------------------

    pub(super) fn remember_closed_tab(&mut self, index: usize, tab: Tab) {
        self.closed_tabs.push((index, tab));
        if self.closed_tabs.len() > CLOSED_TABS_MAX {
            self.closed_tabs.remove(0);
        }
    }

    /// ⌘⇧T: the tab closed last comes back at its place in the list and in
    /// the document. Files gone since, or open again, are passed over.
    pub(super) fn reopen_closed_tab(&mut self) -> Task<Message> {
        if self.dirty {
            return self.show_unsaved_edits_toast(self.unsaved_edits_open_message());
        }
        while let Some((index, tab)) = self.closed_tabs.last().cloned() {
            if self.tabs.position_of(&tab.path).is_some() || !tab.path.is_file() {
                self.closed_tabs.pop();
                continue;
            }
            // The list is full: the closed tab waits for room.
            if self.tabs_full() {
                return self.tabs_full_toast();
            }
            self.closed_tabs.pop();
            // The open tab's place is saved before another becomes active.
            let checkpoint = self.checkpoint_active_tab();
            let Some(index) = self.tabs.insert_at(index, tab) else {
                return checkpoint;
            };
            self.persist_tabs_now();
            return Task::batch([checkpoint, self.activate_tab(index)]);
        }
        self.show_toast("No closed tab to reopen".into())
    }

    // --- Headings and neighboring files --------------------------------------

    /// The outline section at the reader's top line: `None` above the first
    /// heading. A heading just jumped to counts even when the end of the
    /// document keeps it below the top.
    fn section_at_top(&self) -> Option<usize> {
        if let Some(held) = self.outline_hold {
            return Some(held);
        }
        let block = self.top_block()?;
        let line = *self.block_lines.get(block)?;
        self.outline_sections
            .partition_point(|section| section.line <= line)
            .checked_sub(1)
    }

    /// The block at the reader's top line.
    fn top_block(&self) -> Option<usize> {
        if self.rich_shown() {
            return self.rich_top_entry();
        }
        let offset = self.body_offset() + OUTLINE_SPY_SLACK;
        let pos = self.virt_window.display_pos_at(offset)?;
        self.virt_window.display.get(pos).copied()
    }

    /// `]` and `[`: the next heading, or the previous one. From inside a
    /// section, `[` goes to that section's own heading first.
    pub(super) fn step_heading(&mut self, dir: i8) -> Task<Message> {
        if !self.reader_shows_document() || self.outline_sections.is_empty() {
            return Task::none();
        }
        let here = self.section_at_top();
        let target = if dir > 0 {
            here.map_or(0, |section| section + 1)
        } else {
            match here {
                None => return self.update(Message::ScrollToTop),
                Some(section) if !self.heading_on_screen(section) => section,
                Some(0) => return self.update(Message::ScrollToTop),
                Some(section) => section - 1,
            }
        };
        self.jump_to_section(target)
    }

    fn jump_to_section(&mut self, index: usize) -> Task<Message> {
        let Some(line) = self.outline_sections.get(index).map(|s| s.line) else {
            return Task::none();
        };
        self.outline_cursor = index;
        self.outline_hold = Some(index);
        let jump = self.scroll_to_line_top(line);
        if self.outline_shown() && !self.outline_hovered {
            Task::batch([self.scroll_outline_to_cursor(), jump])
        } else {
            jump
        }
    }

    /// `}` and `{`: the next or previous file of the same folder, in the
    /// file tree's order. It takes the place of the open one, as a link does.
    pub(super) fn step_file(&mut self, dir: i8) -> Task<Message> {
        let Some(file) = self.file.clone() else {
            return Task::none();
        };
        let Some(folder) = file.parent() else {
            return Task::none();
        };
        let siblings = self.workspace_sidebar_files.files_for(folder);
        let Some(here) = siblings.iter().position(|path| *path == file) else {
            return self.show_toast("This file isn't in the open folder".into());
        };
        let next = here
            .checked_add_signed(isize::from(dir))
            .and_then(|index| siblings.get(index))
            .cloned();
        match next {
            Some(path) => match self.tabs.position_of(&path) {
                Some(index) => self.activate_tab(index),
                None => self.update(Message::Open(path)),
            },
            None if dir > 0 => self.show_toast("This is the last file in the folder".into()),
            None => self.show_toast("This is the first file in the folder".into()),
        }
    }

    // --- Go to Heading and Follow Link ---------------------------------------

    /// ⌘⇧O: the document's headings, with the section being read selected.
    pub(super) fn open_heading_list(&mut self) -> Task<Message> {
        let rows: Vec<JumpRow> = self
            .outline_sections
            .iter()
            .enumerate()
            .map(|(index, section)| JumpRow {
                label: section.title.clone(),
                detail: String::new(),
                indent: section.level.saturating_sub(1),
                target: JumpTarget::Heading(index),
            })
            .collect();
        let selected = if self.reader_shows_document() {
            self.section_at_top().unwrap_or(0)
        } else {
            self.outline_cursor
        };
        self.open_jump_list(Overlay::Headings, rows, selected)
    }

    /// `f`: the document's links, with the first one on screen selected.
    pub(super) fn open_link_list(&mut self) -> Task<Message> {
        let top = self.top_block().unwrap_or(0);
        // Right after a jump the heights around it are still estimates; the
        // heading jumped to is known exactly.
        let held = self
            .outline_hold
            .and_then(|index| self.outline_sections.get(index))
            .and_then(|s| crate::ipc::lines::block_for_line(s.line, &self.block_lines));
        let top = held.map_or(top, |held| held.max(top));
        let mut rows = Vec::new();
        let mut selected = None;
        for (index, (_, block)) in self.ast.iter().enumerate() {
            if index >= top && selected.is_none() {
                selected = Some(rows.len());
            }
            collect_links(block, &mut |label, url| {
                let detail = if self.broken_links.contains(url) {
                    "Not found".to_string()
                } else {
                    link_destination(url)
                };
                rows.push(JumpRow {
                    label: if label.trim().is_empty() {
                        url.to_string()
                    } else {
                        label
                    },
                    detail,
                    indent: 0,
                    target: JumpTarget::Link(url.to_string()),
                });
            });
        }
        // Past the last link, that link is the nearest.
        let selected = selected.unwrap_or(0).min(rows.len().saturating_sub(1));
        self.open_jump_list(Overlay::Links, rows, selected)
    }

    fn open_jump_list(
        &mut self,
        kind: Overlay,
        rows: Vec<JumpRow>,
        selected: usize,
    ) -> Task<Message> {
        self.open_overlay(kind);
        self.overlay_selected = selected.min(rows.len().saturating_sub(1));
        self.jump_list = JumpList { rows };
        Task::batch([
            iced::widget::operation::focus(Self::overlay_input_id()),
            self.scroll_overlay_to_cursor(),
        ])
    }

    /// The list's rows that match the query: all in document order without
    /// one, else best match first.
    pub(super) fn filtered_jumps(&self) -> Vec<&JumpRow> {
        if self.overlay_query.is_empty() {
            return self.jump_list.rows.iter().collect();
        }
        let query = self.overlay_query.to_lowercase();
        let mut scored: Vec<(i32, &JumpRow)> = self
            .jump_list
            .rows
            .iter()
            .filter_map(|row| Some((picker::fuzzy_score_lowered(&query, &row.label)?, row)))
            .collect();
        scored.sort_by_key(|(score, _)| std::cmp::Reverse(*score));
        scored.into_iter().map(|(_, row)| row).collect()
    }

    /// Enter on a row: go there. The place left is a stop for Back.
    pub(super) fn confirm_jump(&mut self) -> Task<Message> {
        let target = self
            .filtered_jumps()
            .get(self.overlay_selected)
            .map(|row| row.target.clone());
        let Some(target) = target else {
            return Task::none();
        };
        self.overlay = Overlay::None;
        self.reader_keys = true;
        match target {
            JumpTarget::Heading(index) => {
                self.record_history();
                self.jump_to_section(index)
            }
            JumpTarget::Link(url) => self.update(Message::OpenLink(url)),
        }
    }
}

/// Every link in `block`, in reading order: its text and its destination.
fn collect_links(block: &Block, found: &mut impl FnMut(String, &str)) {
    match block {
        Block::Heading { inlines, .. } | Block::Paragraph(inlines) => {
            collect_inline_links(inlines, found)
        }
        Block::Blockquote(blocks) => blocks.iter().for_each(|b| collect_links(b, found)),
        Block::Embed { title, .. } => collect_inline_links(title, found),
        Block::Callout { title, blocks, .. } => {
            collect_inline_links(title, found);
            blocks.iter().for_each(|b| collect_links(b, found));
        }
        Block::List { items, .. } => items
            .iter()
            .flat_map(|item| item.blocks.iter())
            .for_each(|b| collect_links(b, found)),
        Block::Table { headers, rows, .. } => headers
            .iter()
            .chain(rows.iter().flatten())
            .for_each(|cell| collect_inline_links(cell, found)),
        Block::Image {
            alt,
            link: Some(url),
            ..
        } => found(alt.clone(), url),
        _ => {}
    }
}

fn collect_inline_links(inlines: &[Inline], found: &mut impl FnMut(String, &str)) {
    for inline in inlines {
        match inline {
            Inline::Link { url, children } => found(crate::plain_text::inlines_text(children), url),
            Inline::Emph(c)
            | Inline::Strong(c)
            | Inline::Strike(c)
            | Inline::Highlight(c)
            | Inline::Tag { children: c, .. } => collect_inline_links(c, found),
            Inline::Image {
                alt,
                link: Some(url),
                ..
            } => found(alt.clone(), url),
            _ => {}
        }
    }
}

/// A link's destination as its row shows it: a web address without its
/// scheme, a local path with its escapes decoded.
fn link_destination(url: &str) -> String {
    if let Some(rest) = url
        .strip_prefix("https://")
        .or_else(|| url.strip_prefix("http://"))
    {
        return rest.trim_end_matches('/').to_string();
    }
    crate::compat::percent_decoded(url).into_owned()
}

/// The reading log a new `App` starts with, and where it is stored; tests
/// use a private file.
pub(super) fn load_reading_log() -> (ReadingLog, Option<PathBuf>) {
    #[cfg(not(test))]
    {
        let store = crate::reading_log::store_path();
        let log = store.as_deref().map(ReadingLog::load).unwrap_or_default();
        (log, store)
    }
    #[cfg(test)]
    (
        ReadingLog::default(),
        Some(test_prefs_persistence_path().with_extension("reading.json")),
    )
}
