//! The file tree's context menu (MDV-048 P6): a right press on a file, a
//! folder, or the empty tree space (the workspace root) opens a menu for
//! that item. The press does not move the tree cursor; the row shows a ring
//! while its menu is open.

use super::*;

impl App {
    /// Open the menu for `target` (`(path, is_dir)`), or for the workspace
    /// root when `None`.
    pub(super) fn open_tree_context_menu(
        &mut self,
        target: Option<(PathBuf, bool)>,
    ) -> Task<Message> {
        let Some(root) = self.workspace.clone() else {
            return Task::none();
        };
        let entries = match &target {
            Some((path, is_dir)) => {
                // ⌘⌥R and ⌘⌥C act on the focused file: show them only on its
                // row, where they do the same thing.
                let focused = !is_dir && self.focused_file_path().as_ref() == Some(path);
                tree_item_menu(&root, path, *is_dir, focused)
            }
            None => tree_item_menu(&root, &root, true, false),
        };
        self.open_context_menu(entries, target.map(|(path, _)| path));
        Task::none()
    }
}

/// The entries for `path` in the workspace at `root`; `path == root` is the
/// empty tree space.
fn tree_item_menu(root: &Path, path: &Path, is_dir: bool, focused: bool) -> Vec<MenuEntry> {
    let is_root = path == root;
    let relative = (!is_root).then(|| path.strip_prefix(root).ok()).flatten();
    let mut entries = Vec::new();
    if !is_dir {
        entries.push(MenuEntry::item("Open", Message::Open(path.to_path_buf())));
    }
    entries.push(
        MenuEntry::item("Reveal in Finder", Message::RevealPath(path.to_path_buf()))
            .shortcut(focused.then_some("⌘⌥R")),
    );
    entries.push(copy_path_item("Copy Path", Some(path)).shortcut(focused.then_some("⌘⌥C")));
    entries.push(copy_path_item("Copy Relative Path", relative));
    if !is_dir {
        entries.push(MenuEntry::item(
            "Add to Quick Slot",
            Message::QuickSlotAssignPath(path.to_path_buf()),
        ));
    }
    // New items go inside a folder, or next to a file.
    let folder = if is_dir {
        path
    } else {
        path.parent().unwrap_or(root)
    };
    // The workspace root itself is not renamed or trashed from its tree.
    let own = |message: fn(PathBuf) -> Message| (!is_root).then(|| message(path.to_path_buf()));
    entries.extend([
        MenuEntry::Separator,
        MenuEntry::item("New File", Message::TreeNewFile(folder.to_path_buf())),
        MenuEntry::item("New Folder", Message::TreeNewFolder(folder.to_path_buf())),
        menu_item("Rename", own(Message::TreeRenameStart)),
        menu_item("Move to Trash", own(Message::TreeTrash)),
    ]);
    entries
}
