//! A file that changes on disk while the editor holds unsaved edits: a
//! banner asks which text to keep, and the other one goes to local
//! history ([`crate::local_history`]) so neither is lost. Saves keep the
//! text they overwrite there too.

use super::*;

/// The disk text that arrived while the editor had unsaved edits.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct ExternalConflict {
    pub(super) path: PathBuf,
    pub(super) disk: String,
}

impl App {
    /// A watcher read of the open file finished while it has unsaved
    /// edits. A disk text other than the one the edits started from opens
    /// the banner; the same text (this app's own save) changes nothing.
    pub(super) fn external_change_while_dirty(
        &mut self,
        path: PathBuf,
        disk: String,
    ) -> Task<Message> {
        if self.file.as_deref() != Some(path.as_path()) {
            return Task::none();
        }
        if disk == self.saved_source {
            // Back to the text the edits started from: nothing to choose.
            self.external_conflict = None;
            return Task::none();
        }
        // The answer to a save of ours is still on its way.
        if self.rich.last_written.as_deref() == Some(disk.as_str()) {
            return Task::none();
        }
        self.external_conflict = Some(ExternalConflict { path, disk });
        Task::none()
    }

    /// Keep the edits: the disk text goes to local history, and the next
    /// save replaces it.
    pub(super) fn conflict_keep_mine(&mut self) -> Task<Message> {
        let Some(c) = self.external_conflict.take() else {
            return Task::none();
        };
        let task = self.snapshot_task(c.path.clone(), c.disk.clone());
        // Unsaved now means "differs from what is on disk".
        self.saved_source = c.disk;
        self.rich.last_written = None;
        self.dirty = true;
        Task::batch([
            task,
            // Mine is the version to keep: autosave writes it.
            self.rich_schedule_autosave(),
            self.show_toast("Kept your edits. The disk version is in Local History.".into()),
        ])
    }

    /// Take the disk text: the edits go to local history, and ⌘Z brings
    /// them back.
    pub(super) fn conflict_use_disk(&mut self) -> Task<Message> {
        let Some(c) = self.external_conflict.take() else {
            return Task::none();
        };
        self.rich.last_written = None;
        let mine = match self.editor.as_ref() {
            Some(ed) => ed.text(),
            None => self.source.clone(),
        };
        let task = self.snapshot_task(c.path.clone(), mine.clone());
        if ViewOnly::possible(&c.path, &c.disk) {
            // Perhaps not for an editor: opening the file again finds out.
            self.dirty = false;
            let load = self.apply_loaded_file(c.path, c.disk);
            return Task::batch([task, load]);
        }
        if let Some(ed) = self.editor.as_mut() {
            crate::history::replace_text(ed, &c.disk);
            self.edit_history.replaced(ed, mine);
        }
        self.bump_file_refresh_generation();
        crate::encoding::accept(&c.path, &c.disk);
        self.source = c.disk.clone();
        let text_before = std::mem::replace(&mut self.saved_source, c.disk);
        self.dirty = false;
        self.reparse_source();
        self.document_loaded(Some(&c.path), text_before);
        // The disk text may bring images and diagrams this text did not have.
        let mut tasks = self.prime_document_images();
        tasks.push(self.prime_diagram_cache());
        tasks.push(task);
        tasks.push(self.show_toast("Loaded the disk version. ⌘Z brings your edits back.".into()));
        Task::batch(tasks)
    }

    /// Write `text` as a snapshot of `path`, away from the update thread.
    pub(super) fn snapshot_task(&self, path: PathBuf, text: String) -> Task<Message> {
        let Some(root) = self.history_root.clone() else {
            return Task::none();
        };
        Task::perform(
            async move {
                crate::local_history::snapshot(&root, &path, &text).map_err(|e| e.to_string())
            },
            |result| match result {
                Ok(_) => Message::Noop,
                Err(e) => Message::LocalHistoryFailed(e),
            },
        )
    }

    /// Reveal the open file's newest snapshot (or its history folder).
    pub(super) fn reveal_local_history(&mut self) -> Task<Message> {
        let (Some(root), Some(file)) = (self.history_root.clone(), self.file.clone()) else {
            return self.show_toast("No file open".into());
        };
        let target = match crate::local_history::list(&root, &file).pop() {
            Some(newest) => newest,
            None => return self.show_toast("No local history for this file yet".into()),
        };
        match crate::platform::reveal(&target) {
            Ok(()) => Task::none(),
            Err(error) => self.show_error_toast(error),
        }
    }

    /// The banner over the editor while a conflict waits.
    pub(super) fn conflict_layer(&self, pal: Palette) -> Element<'_, Message> {
        let Some(c) = self.external_conflict.as_ref() else {
            return Space::new().into();
        };
        question_banner(
            format!(
                "“{}” changed on disk while you were editing.",
                shown_name(&c.path)
            ),
            ("Keep My Edits", Message::ConflictKeepMine),
            ("Use Disk Version", Message::ConflictUseDisk),
            pal,
        )
    }
}

/// `path`'s file name as the app shows it.
pub(super) fn shown_name(path: &Path) -> String {
    path.file_name()
        .map(|n| crate::compat::display_file_name(&n.to_string_lossy()).into_owned())
        .unwrap_or_default()
}

/// A banner at the top of the document that asks one question with two
/// answers, the first being the recommended one.
pub(super) fn question_banner<'a>(
    question: String,
    primary: (&'static str, Message),
    other: (&'static str, Message),
    pal: Palette,
) -> Element<'a, Message> {
    use iced::widget::{button, container, row, text as text_w};
    let action = |label: &'static str, message: Message, primary: bool| {
        button(text_w(label).size(12.5))
            .padding([4, 12])
            .on_press(message)
            .style(move |_, status| {
                let hover = matches!(status, button::Status::Hovered);
                let (bg, fg) = if primary {
                    (pal.accent, pal.accent_fg)
                } else if hover {
                    (pal.chip(), pal.fg)
                } else {
                    (iced::Color::TRANSPARENT, pal.fg)
                };
                button::Style {
                    background: Some(bg.into()),
                    text_color: fg,
                    border: Border {
                        color: pal.border(),
                        width: if primary { 0.0 } else { 1.0 },
                        radius: theme::radius::PILL.into(),
                    },
                    ..Default::default()
                }
            })
    };
    let bar = row![
        text_w(question).size(13.0).color(pal.fg),
        action(primary.0, primary.1, true),
        action(other.0, other.1, false),
    ]
    .spacing(10)
    .align_y(iced::alignment::Vertical::Center);
    container(
        container(bar)
            .padding([8, 14])
            .style(move |_| container::Style {
                background: Some(pal.popover().into()),
                border: Border {
                    color: pal.border(),
                    width: 1.0,
                    radius: theme::radius::MD.into(),
                },
                shadow: theme::shadow::HINT,
                ..Default::default()
            }),
    )
    .width(Length::Fill)
    .padding(Padding {
        top: 52.0,
        ..Padding::ZERO
    })
    .align_x(iced::alignment::Horizontal::Center)
    .into()
}
