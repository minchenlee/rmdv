//! The menu key outside the WYSIWYG surface (Min, 2026-12-14): ⌃↩ (macOS),
//! ⇧F10 or the Menu key opens the right-click menu of what the keyboard is
//! on: the file finder's row, the vault hit, the Full Mindmap or mind map
//! node, the file tree row, or the outline row. The menu opens beside that
//! row; arrows and Enter then drive it as they drive any context menu. The
//! WYSIWYG surface opens its own menu at the caret.

use super::*;

/// Where a menu for row `index` of a list `row_h` tall per row opens: just
/// below the row, inset from the list's left edge, kept inside the list.
fn row_point(
    viewport: Option<&iced::widget::scrollable::Viewport>,
    index: usize,
    row_h: f32,
) -> Option<iced::Point> {
    let v = viewport?;
    let b = v.bounds();
    let y = b.y + (index as f32 + 1.0) * row_h - v.absolute_offset().y;
    Some(iced::Point::new(
        b.x + 24.0,
        y.clamp(b.y, b.y + b.height.max(0.0)),
    ))
}

impl App {
    /// The middle of the window, for a menu whose target has no row.
    fn window_middle(&self) -> iced::Point {
        let s = self.window_size.unwrap_or(iced::Size::new(1200.0, 800.0));
        iced::Point::new(s.width * 0.5, s.height * 0.4)
    }

    pub(super) fn open_key_context_menu(&mut self) -> Task<Message> {
        if self.context_menu.is_some() || self.close_confirm.is_some() {
            return Task::none();
        }
        let (at, message) = match self.key_menu_target() {
            Some(t) => t,
            None => return Task::none(),
        };
        self.right_press_at = Some(at);
        self.update(message)
    }

    /// The point and the menu message for what the keyboard is on.
    fn key_menu_target(&self) -> Option<(iced::Point, Message)> {
        match self.overlay {
            Overlay::FileFinder => {
                let files = self.filtered_files();
                let (path, _, _) = files.get(self.overlay_selected)?;
                let at = row_point(self.overlay_viewport.as_ref(), self.overlay_selected, 32.0)
                    .unwrap_or_else(|| self.window_middle());
                return Some((at, Message::FileFinderContextMenu(path.clone())));
            }
            Overlay::None => {}
            // The palette and pickers list commands, themes and folders:
            // their rows have no menu.
            _ => return None,
        }
        if let Some(state) = self.full_mindmap.as_ref() {
            return Some((
                self.window_middle(),
                Message::FullMindmapContextMenu(state.selected.clone()),
            ));
        }
        if self.vault_open {
            let index = *self.vault_visible_matches().get(self.vault_cursor)?;
            let at = self
                .vault_viewport
                .as_ref()
                .map(|v| {
                    let b = v.bounds();
                    iced::Point::new(b.x + 24.0, b.y + 48.0)
                })
                .unwrap_or_else(|| self.window_middle());
            return Some((at, Message::VaultHitContextMenu(index)));
        }
        if self.tree_keys_active() && self.tree_cursor_shown {
            let root = self.workspace_tree.as_ref()?;
            let rows =
                tree::flatten_with_files(root, &self.workspace_sidebar_files, &self.expanded);
            let row = rows.get(self.tree_cursor)?;
            let at = row_point(self.tree_viewport.as_ref(), self.tree_cursor, SIDEBAR_ROW_H)
                .unwrap_or_else(|| self.window_middle());
            let target = (row.node.path().to_path_buf(), row.node.is_dir());
            return Some((at, Message::TreeContextMenu(Some(target))));
        }
        if self.view_mode == ViewMode::Mindmap {
            return Some((
                self.window_middle(),
                Message::MindmapContextMenu(self.mindmap_selected),
            ));
        }
        if self.sidebar_open && self.sidebar_tab == SidebarTab::Outline {
            let index = self.outline_cursor;
            self.outline_sections.get(index)?;
            let at = row_point(self.outline_viewport.as_ref(), index, SIDEBAR_ROW_H)
                .unwrap_or_else(|| self.window_middle());
            return Some((at, Message::OutlineContextMenu(index)));
        }
        None
    }
}

/// ⌃↩ on macOS, ⇧F10, or the Menu key.
pub(super) fn is_menu_key(key: &iced::keyboard::Key, mods: iced::keyboard::Modifiers) -> bool {
    use iced::keyboard::{key::Named, Key};
    match key {
        Key::Named(Named::ContextMenu) => true,
        Key::Named(Named::F10) => mods.shift() && !mods.command() && !mods.alt(),
        Key::Named(Named::Enter) => {
            cfg!(target_os = "macos")
                && mods.control()
                && !mods.logo()
                && !mods.shift()
                && !mods.alt()
        }
        _ => false,
    }
}
