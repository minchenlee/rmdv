//! The source view: the open document as raw text, in the place of the
//! WYSIWYG surface or the reader, and back with one key.
//!
//! What stays across the switch:
//!
//! - the caret or selection, at the same character and the same height on
//!   screen. Without a caret, the line being read is the first one shown,
//!   and coming back without having moved leaves the reader as it was;
//! - undo: a visit to the source is one undo entry of the document, and
//!   ⌘Z in the source goes on into the edits made before it;
//! - saving: a Markdown document saves itself here too ([`super::autosave`]).
//!   `.tex` and data files, which only the source view edits, keep ⌘S.

use super::conflict::ExternalConflict;
use super::*;
use crate::doc::{Selection, SourcePlace, TableSelection};
use crate::edit::{HeldAt, HeldSpot, Target};
use crate::source_editor::{offset_of, position_at, Page};
use iced::widget::text_editor::{Content, Cursor};
use std::cell::Cell;

/// Space left and right of the source text.
const PAD_LEFT: f32 = 64.0;
const PAD_RIGHT: f32 = 32.0;

/// The source view's state beside the editor itself.
#[derive(Debug, Default)]
pub(super) struct SourceView {
    entered: Option<Entered>,
    /// Edits made before the switch that ⌘Z took back from here.
    undone_before: usize,
    /// Bumped per parse on a worker: only the newest one lands.
    pub(super) parse: u64,
    pub(super) seen: Seen,
}

/// How the source view was entered.
#[derive(Debug, Clone, Copy)]
struct Entered {
    cursor: Cursor,
    /// The document had a caret, so it gets one back.
    caret: bool,
    /// Undo entries that are changes from outside, not edits made here.
    theirs: usize,
}

/// What the editor's gate saw of the editor as it was drawn last.
#[derive(Debug, Default)]
pub(in crate::app) struct Seen {
    /// The caret's top, from the top of the editor.
    pub(in crate::app) caret_y: Cell<Option<f32>>,
    pub(in crate::app) size: Cell<Option<iced::Size>>,
}

/// Where the source view starts.
struct Start {
    /// Offsets of the caret, and of the selection's other end.
    head: usize,
    anchor: Option<usize>,
    /// The caret's height on screen; `None`: its line goes to the top.
    y: Option<f32>,
    caret: bool,
}

impl App {
    /// The source view shows a document that saves itself.
    pub(super) fn source_autosaves(&self) -> bool {
        self.editor.is_some() && self.rich_doc_open()
    }

    /// The WYSIWYG document is that of the open file.
    fn rich_doc_open(&self) -> bool {
        self.rich.enabled
            && (self.rich.doc.as_ref())
                .is_some_and(|rd| self.file.as_deref() == Some(rd.path.as_path()))
    }

    pub(super) fn enter_source_view(&mut self) -> Task<Message> {
        if self.file.is_none() {
            return Task::none();
        }
        if let Some(view_only) = self.view_only {
            return self.show_toast(view_only.reason().into());
        }
        let focus = iced::widget::operation::focus(Self::editor_id());
        if self.view_mode == ViewMode::Raw && self.editor.is_some() {
            return focus;
        }
        // The draft of a diagram or math source belongs to the text.
        let commit = match self.rich_resolve_src(true) {
            Err(held) => return held,
            Ok(commit) => commit,
        };
        // So do WYSIWYG edits still in the debounce.
        self.rich_settle_now();
        let start = self.source_start();
        self.rich_dismiss_popups();
        // The source view asks about a changed file with its own banner.
        if let (Some(path), Some(rd)) = (self.file.clone(), self.rich.doc.as_mut()) {
            if let Some(disk) = rd.disk.take() {
                self.external_conflict = Some(ExternalConflict { path, disk });
            }
        }
        self.close_find();
        self.overlay = Overlay::None;
        self.mindmap_panel_drag = None;
        self.source_view = SourceView {
            parse: self.source_view.parse,
            ..SourceView::default()
        };
        let mut editor = crate::source_editor::content(&self.source);
        let at = |offset| position_at(&editor, offset);
        let cursor = Cursor {
            position: at(start.head),
            selection: start.anchor.map(at),
        };
        let page = self.source_page();
        let y = start.y.map_or(0.0, |y| y - self.source_top_inset());
        crate::source_editor::show(&mut editor, page, cursor, y);
        self.source_view.entered = Some(Entered {
            cursor: editor.cursor(),
            caret: start.caret,
            theirs: 0,
        });
        self.editor = Some(editor);
        self.edit_history.clear();
        self.view_mode = ViewMode::Raw;
        // The editor handles keys only while focused.
        Task::batch([commit, focus])
    }

    /// The caret of the document, or the line at the top of the reader.
    fn source_start(&self) -> Start {
        let doc = self.rich.doc.as_ref().filter(|_| self.rich_shown());
        let caret = doc.and_then(|rd| {
            let offset = |place| rd.doc.source_offset(place);
            let (head, anchor) = if let Some(at) = rd.doc.table_selection() {
                let cell = |byte| SourcePlace::Cell {
                    node: at.node,
                    cell: at.cell,
                    byte,
                };
                (cell(at.head), cell(at.anchor))
            } else if let Some(sel) = rd.doc.selection() {
                (SourcePlace::Text(sel.head), SourcePlace::Text(sel.anchor))
            } else {
                let Some(Target::Block(key)) = rd.view.target() else {
                    return None;
                };
                let block = SourcePlace::Block(crate::doc::NodeId(key));
                (block, block)
            };
            let (anchor, head) = if anchor == head {
                (None, offset(head)?)
            } else {
                let (anchor, head) = rd.doc.source_selection(anchor, head)?;
                (Some(anchor), head)
            };
            let height = rd.view.viewport_height();
            let editing = rd.view.editing();
            Some(Start {
                head,
                anchor,
                y: Some(
                    rd.view
                        .caret_rect()
                        .map(|r| r.y)
                        .filter(|y| (0.0..height).contains(y))
                        .unwrap_or(height * 0.38),
                ),
                caret: editing,
            })
        });
        caret.unwrap_or_else(|| {
            let at_top = match doc {
                Some(rd) => rd.view.scroll() <= 0.0,
                None => self.view_mode != ViewMode::Rendered || self.body_offset() <= 0.0,
            };
            let line = (!at_top)
                .then(|| super::ipc_handler::current_line_estimate(self))
                .flatten();
            Start {
                head: line.map_or(0, |line| line_start(&self.source, line)),
                anchor: None,
                y: None,
                caret: false,
            }
        })
    }

    /// The editor's text area: as drawn last, else as the page it takes the
    /// place of.
    fn source_page(&self) -> Page {
        let size = (self.source_view.seen.size.get())
            .or_else(|| {
                let size = self.rich.doc.as_ref()?.view.size();
                (size.width > 0.0 && size.height > 0.0).then_some(size)
            })
            .or_else(|| self.body_viewport.as_ref().map(|v| v.bounds().size()))
            .unwrap_or(iced::Size::new(800.0, 800.0));
        let insets = self.source_insets();
        Page {
            size: iced::Size::new(
                (size.width.min(self.reading_max_width()) - insets.left - insets.right).max(1.0),
                (size.height - insets.top - insets.bottom).max(1.0),
            ),
            font: editor_font(),
            text_size: self.typography.code_size,
            line_height: EDITOR_LINE_HEIGHT,
        }
    }

    fn source_top_inset(&self) -> f32 {
        source_view_top_inset(self.prefs.toolbar)
    }

    pub(super) fn source_insets(&self) -> iced::Padding {
        let footer = self.show_footer && self.file.is_some();
        iced::Padding {
            top: self.source_top_inset(),
            right: PAD_RIGHT,
            bottom: source_view_bottom_inset(footer),
            left: PAD_LEFT,
        }
    }

    /// Nothing was moved or typed in the source view since it was `entered`.
    fn only_looked(&self, entered: &Entered, ed: &Content) -> bool {
        entered.cursor == ed.cursor() && entered.theirs == self.edit_history.len()
    }

    /// Leaves the source view for the WYSIWYG surface or the reader, with
    /// the caret where it was in the source.
    pub(super) fn exit_source_view(&mut self) -> Task<Message> {
        let entered = self.source_view.entered.take();
        let left = self.editor.as_ref().map(|ed| {
            let cursor = ed.cursor();
            let selection = cursor.selection.filter(|s| *s != cursor.position);
            let stayed = entered.is_some_and(|e| self.only_looked(&e, ed));
            (
                offset_of(ed, cursor.position),
                selection.map(|s| offset_of(ed, s)),
                entered.is_some_and(|e| e.caret),
                stayed,
                cursor.position.line as u32 + 1,
            )
        });
        let caret_y = self.source_view.seen.caret_y.get();
        // Another program's change: the rows are still those from before it.
        let top = (self.rich.doc.as_ref())
            .filter(|rd| entered.is_some_and(|e| e.theirs > 0) && rd.view.scroll() > 0.0)
            .and_then(|rd| rd.view.top_spot());
        self.leave_source_view();
        let Some((head, anchor, had_caret, stayed, line)) = left else {
            return self.restore_body_scroll();
        };
        if stayed && !had_caret {
            let shown = self.rich.doc.as_ref().filter(|_| self.rich_shown());
            if let Some((rd, (key, within))) = shown.zip(top) {
                rd.view.hold(key, HeldSpot::Part(within), HeldAt::Top);
            }
            return self.restore_body_scroll();
        }
        if self.rich_shown() {
            self.rich_caret_from_source(head, anchor, caret_y);
            return Task::none();
        }
        match self.spot_of_line(line) {
            Some((idx, spot)) => self.jump_to(idx, spot, Landing::Center),
            None => self.restore_body_scroll(),
        }
    }

    /// Ends the source view: its text is the document's.
    pub(super) fn leave_source_view(&mut self) {
        let Some(editor) = self.editor.take() else {
            self.view_mode = ViewMode::Rendered;
            return;
        };
        self.close_find();
        self.link_complete = None;
        self.edit_history.clear();
        self.source_view.entered = None;
        // A parse on a worker is of an older text.
        self.source_view.parse += 1;
        self.view_mode = ViewMode::Rendered;
        let text = editor.text();
        if text != self.source {
            self.bump_file_refresh_generation();
            self.source = text;
            self.rich.source_stale = true;
            self.reparse_source();
        } else {
            self.rich_sync_after_source();
        }
        self.dirty = self.source != self.saved_source;
        if !self.dirty {
            self.rich_saved();
        }
    }

    /// The caret (and the other end of a selection) at offsets of the
    /// source goes to the surface, `y` below its top.
    fn rich_caret_from_source(&mut self, head: usize, anchor: Option<usize>, y: Option<f32>) {
        let Some(rd) = self.rich.doc.as_mut() else {
            return;
        };
        let Some(place) = rd.doc.place_at(head) else {
            return;
        };
        let other = anchor.and_then(|at| rd.doc.place_at(at));
        rd.doc.set_selection(None);
        rd.doc.set_table_selection(None);
        let (key, spot) = match (place, other) {
            (SourcePlace::Text(head), other) => {
                let anchor = match other {
                    Some(SourcePlace::Text(anchor)) => anchor,
                    _ => head,
                };
                rd.doc.set_selection(Some(Selection { anchor, head }));
                (head.node, HeldSpot::Byte(head.byte))
            }
            (SourcePlace::Cell { node, cell, byte }, other) => {
                let anchor = match other {
                    Some(SourcePlace::Cell {
                        node: n,
                        cell: c,
                        byte,
                    }) if (n, c) == (node, cell) => byte,
                    _ => byte,
                };
                rd.doc.set_table_selection(Some(TableSelection {
                    node,
                    cell,
                    anchor,
                    head: byte,
                }));
                (node, HeldSpot::Byte(rd.table_flat(node, cell, byte)))
            }
            (SourcePlace::Block(node), _) => (node, HeldSpot::Start),
        };
        // A caret inside a fold opens it.
        self.rich_unfold(key);
        let Some(rd) = self.rich.doc.as_mut() else {
            return;
        };
        match place {
            SourcePlace::Block(node) => rd.view.set_block(node.get()),
            _ => rd.show_selection(),
        }
        let height = rd.view.viewport_height();
        let landing = match y {
            Some(y) if (0.0..height).contains(&y) => HeldAt::Y(y),
            _ => HeldAt::Center,
        };
        rd.view.hold(key.get(), spot, landing);
    }

    /// The text of the source view was written or left alone for a moment:
    /// the outline, the counts and the find results follow it. A long text
    /// is parsed on a worker, so typing goes on meanwhile.
    pub(super) fn source_settled(&mut self, text: String) -> Task<Message> {
        // A parse still on a worker is of an older text.
        self.source_view.parse += 1;
        if text == self.source {
            return Task::none();
        }
        if text.len() < crate::prepare::OFF_THREAD_BYTES {
            self.source = text;
            self.reparse_source();
            return Task::none();
        }
        let generation = self.source_view.parse;
        let (kind, hl) = (document_kind(self.file.as_deref()), self.hl_cache.clone());
        Task::perform(
            async move {
                tokio::task::spawn_blocking(move || {
                    let prepared = crate::prepare::prepare_document(&text, kind, &hl, false);
                    (text, prepared)
                })
                .await
                .map_err(|e| e.to_string())
            },
            move |result| Message::SourceParsed {
                generation,
                result: std::sync::Arc::new(result),
            },
        )
    }

    pub(super) fn source_parsed(
        &mut self,
        generation: u64,
        result: std::sync::Arc<Result<(String, crate::prepare::Prepared), String>>,
    ) -> Task<Message> {
        if generation != self.source_view.parse || self.editor.is_none() {
            return Task::none();
        }
        let result = std::sync::Arc::try_unwrap(result).unwrap_or_else(|shared| (*shared).clone());
        // A parse that failed is done again when the view is left.
        if let Ok((text, prepared)) = result {
            self.source = text;
            self.load_ast_with(Some(prepared));
            self.rebuild_matches();
        }
        Task::none()
    }

    /// Another program changed the open file: the source view shows it, and
    /// ⌘Z brings the text before it back.
    pub(super) fn source_reload(&mut self, text: String) -> Task<Message> {
        let (page, top) = (self.source_page(), self.source_top_inset());
        let looked = (self.source_view.entered.as_ref().zip(self.editor.as_ref()))
            .is_some_and(|(entered, ed)| self.only_looked(entered, ed));
        let Some(ed) = self.editor.as_mut() else {
            return Task::none();
        };
        let before = ed.text();
        // The caret stays at its text: the user may be about to type there.
        let cursor = ed.cursor();
        let moved = |at| crate::history::follow(&before, &text, offset_of(ed, at));
        let head = moved(cursor.position);
        let anchor = cursor.selection.map(moved);
        crate::history::replace_text(ed, &text);
        let cursor = Cursor {
            position: position_at(ed, head),
            selection: anchor.map(|at| position_at(ed, at)),
        };
        self.edit_history.replaced(ed, before);
        let y = (self.source_view.seen.caret_y.get()).unwrap_or(top);
        crate::source_editor::show(ed, page, cursor, y - top);
        if let Some(entered) = self.source_view.entered.as_mut().filter(|_| looked) {
            entered.cursor = ed.cursor();
            entered.theirs = self.edit_history.len();
        }
        self.source_view.undone_before = 0;
        self.rich.last_written = None;
        self.bump_file_refresh_generation();
        let text_before = std::mem::replace(&mut self.saved_source, text.clone());
        self.dirty = false;
        self.refresh_link_complete();
        let settled = self.source_settled(text);
        let file = self.file.clone();
        self.document_loaded(file.as_deref(), text_before);
        settled
    }

    /// Whether `saved` is the text of the newest save. In the source view
    /// `source` may lag behind it.
    pub(super) fn save_is_newest(&self, saved: &str) -> bool {
        self.source == saved
            || (self.editor.is_some() && self.rich.last_written.as_deref() == Some(saved))
    }

    /// An action of the editor.
    pub(super) fn source_action(
        &mut self,
        action: iced::widget::text_editor::Action,
    ) -> Task<Message> {
        use iced::widget::text_editor::Action;
        // A press in the text ends the search, or Enter would go to both.
        if self.search_open && matches!(action, Action::Click(_)) {
            self.close_find();
        }
        let edits = action.is_edit();
        let mut task = Task::none();
        if edits {
            self.bump_file_refresh_generation();
        }
        if let Some(ed) = self.editor.as_mut() {
            if edits {
                self.edit_history.edit(ed, action);
                self.dirty = self.edit_history.differs(ed, &self.saved_source);
                // What was taken back before can not come again.
                self.source_view.undone_before = 0;
                task = self.source_edited();
            } else {
                ed.perform(action);
            }
        }
        self.refresh_link_complete();
        task
    }

    fn source_edited(&mut self) -> Task<Message> {
        if self.source_autosaves() {
            self.rich_schedule_autosave()
        } else {
            Task::none()
        }
    }

    /// ⌘Z and ⇧⌘Z: the edits made here, and past them the document's.
    pub(super) fn source_undo(&mut self, redo: bool) -> Task<Message> {
        let Some(ed) = self.editor.as_mut() else {
            return Task::none();
        };
        let changed = if redo {
            if self.source_view.undone_before > 0 {
                self.source_undo_before(true)
            } else {
                self.edit_history.redo(ed)
            }
        } else {
            self.edit_history.undo(ed) || self.source_undo_before(false)
        };
        if !changed {
            return Task::none();
        }
        if let Some(ed) = self.editor.as_ref() {
            self.dirty = self.edit_history.differs(ed, &self.saved_source);
        }
        self.bump_file_refresh_generation();
        self.refresh_link_complete();
        self.source_edited()
    }

    /// Undo or redo of an edit the document had before the switch.
    fn source_undo_before(&mut self, redo: bool) -> bool {
        if !self.rich_doc_open() {
            return false;
        }
        let (Some(rd), Some(ed)) = (self.rich.doc.as_mut(), self.editor.as_mut()) else {
            return false;
        };
        // Only from the text the document has: more edits than the editor
        // keeps, or a version loaded from disk, stand in between.
        if self.edit_history.differs(ed, &rd.doc.markdown()) {
            return false;
        }
        let change = if redo { rd.doc.redo() } else { rd.doc.undo() };
        if change.is_none() {
            return false;
        }
        rd.doc.set_selection(None);
        rd.doc.set_table_selection(None);
        rd.rows_stale = true;
        self.rich.source_stale = true;
        crate::history::replace_text(ed, &rd.doc.markdown());
        self.edit_history.text_replaced();
        let undone = &mut self.source_view.undone_before;
        *undone = if redo { *undone - 1 } else { *undone + 1 };
        true
    }

    /// Block `idx` of the last parse, or the spot in it: the caret goes to
    /// its line, at the top of the view.
    pub(super) fn source_jump(&mut self, idx: usize, spot: Spot) -> Task<Message> {
        let into = match (spot, self.ast.get(idx)) {
            (Spot::Line(at), Some((_, block))) => {
                let source = self.block_source(idx);
                crate::spot::source_line(block, source, None, at.text, at.line)
            }
            _ => 0,
        };
        let line = self.block_lines.get(idx).copied().unwrap_or(1) as usize + into;
        let page = self.source_page();
        let Some(ed) = self.editor.as_mut() else {
            return Task::none();
        };
        let cursor = Cursor {
            position: iced::widget::text_editor::Position {
                line: line
                    .saturating_sub(1)
                    .min(ed.line_count().saturating_sub(1)),
                column: 0,
            },
            selection: None,
        };
        crate::source_editor::show(ed, page, cursor, 0.0);
        self.link_complete = None;
        if self.search_open {
            return Task::none();
        }
        iced::widget::operation::focus(Self::editor_id())
    }

    /// The matches of the find bar in the source, by line.
    pub(super) fn source_matches(&self, ed: &Content) -> crate::search::Matches {
        crate::search::find_in_lines(ed.lines().map(|line| line.text), &self.query)
    }

    /// Selects the current match and shows it.
    pub(super) fn source_show_match(&mut self) -> Task<Message> {
        let page = self.source_page();
        let (Some(found), Some(ed)) = (self.matches.get(self.match_idx), self.editor.as_mut())
        else {
            return Task::none();
        };
        let Some(range) = ed.line(found.block).and_then(|line| {
            crate::search::find_ranges(&line.text, &self.query)
                .get(found.in_block)
                .cloned()
        }) else {
            return Task::none();
        };
        let at = |column| iced::widget::text_editor::Position {
            line: found.block,
            column,
        };
        let cursor = Cursor {
            position: at(range.end),
            selection: Some(at(range.start)),
        };
        let y = page.size.height * 0.38;
        crate::source_editor::show(ed, page, cursor, y);
        Task::none()
    }

    /// Closes the find bar and forgets the search.
    pub(super) fn close_find(&mut self) {
        self.search_open = false;
        self.query.clear();
        self.matches.clear();
        self.match_idx = 0;
        self.search_pending = false;
        self.release_match();
    }

    /// The source view's editor.
    pub(super) fn source_body<'a>(&'a self, ed: &'a Content, pal: Palette) -> Element<'a, Message> {
        use iced::widget::container;
        let fill = self.reader_fill();
        let editor = iced::widget::text_editor(ed)
            .id(Self::editor_id())
            .on_action(Message::EditorAction)
            // Filter cmd/ctrl combos so global shortcuts (⌘B, ⌘T, ⌘K, ⌘M,
            // ⌘P, ⌘O, etc.) don't ALSO get inserted as text by the editor.
            // Keep ⌘C/⌘X/⌘V/⌘A for standard editor bindings.
            .key_binding(if self.link_complete.is_some() {
                editor_key_binding_completing
            } else {
                editor_key_binding
            })
            .font(editor_font())
            .size(self.typography.code_size)
            .line_height(iced::widget::text::LineHeight::Relative(EDITOR_LINE_HEIGHT))
            .height(Length::Fill)
            .padding(self.source_insets())
            .highlight_with::<crate::md_highlight::MdHighlighter>(
                crate::md_highlight::Settings {
                    palette: pal,
                    query: self.query.clone(),
                    current: (self.matches.get(self.match_idx)).map(|m| (m.block, m.in_block)),
                },
                |hl, _theme| hl.to_format(),
            )
            .style(move |_, _| iced::widget::text_editor::Style {
                background: fill.into(),
                border: Border {
                    color: iced::Color::TRANSPARENT,
                    width: 0.0,
                    radius: 0.0.into(),
                },
                placeholder: pal.subtle,
                value: pal.fg,
                selection: pal.selection,
            });
        // A trackpad scrolls the editor by the finger distance.
        let editor = WheelGate::new(
            editor,
            Gate::EditorScroll {
                line_height: self.typography.code_size * EDITOR_LINE_HEIGHT,
            },
        )
        .seen(&self.source_view.seen);
        // A click in the empty margin beside the editor column focuses the
        // editor; clicks inside it are captured by the editor.
        iced::widget::mouse_area(
            container(
                container(editor)
                    .width(Length::Fill)
                    .height(Length::Fill)
                    .max_width(self.reading_max_width()),
            )
            .width(Length::Fill)
            .height(Length::Fill)
            .center_x(Length::Fill),
        )
        .on_press(Message::FocusEditor)
        // The editor ignores right presses: they open its menu and leave
        // its focus and selection alone.
        .on_right_press(Message::EditorContextMenu)
        .into()
    }
}

/// The byte offset of 1-based `line`.
fn line_start(text: &str, line: u32) -> usize {
    text.split_inclusive('\n')
        .take(line.saturating_sub(1) as usize)
        .map(str::len)
        .sum()
}
