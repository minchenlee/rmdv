//! Persistent tabs (#90): one ordered list of open documents, shared by
//! every workspace, shown down the left panel.
//!
//! Each tab keeps its file as an absolute path, the workspace it was opened
//! in (so switching to it reopens that workspace), and the reading context
//! to restore (surface and scroll position). The list replaces the older
//! Quick Slots; their saved data stays untouched in the preferences file
//! (see `crate::prefs::Prefs::legacy_quick_slots`).
//!
//! The UI owns navigation and Iced state; this module only holds bounded,
//! serializable data and pure list operations, so it is tested without a
//! window or the user's real configuration.

use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// The most tabs the list keeps. Opening one more is refused, and a saved
/// list is cut to this length when it loads.
pub const MAX_TABS: usize = 64;

/// The reading surface a tab returns to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum TabMode {
    #[default]
    Rendered,
    DocumentMindmap,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct TabContext {
    #[serde(default)]
    pub mode: TabMode,
    /// Reader position as a relative [0, 1] offset of the scrollable range.
    #[serde(default)]
    pub body_position: f32,
    /// The same by content, which a changed layout does not shift.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub place: Option<crate::reading_log::Place>,
    /// Document-Mindmap selection, by the stable parser block id.
    #[serde(default)]
    pub mindmap_selection: Option<u64>,
    #[serde(default)]
    pub mindmap_panel_open: bool,
}

impl TabContext {
    pub fn position(&self) -> crate::reading_log::Position {
        crate::reading_log::Position {
            fraction: self.body_position,
            place: self.place,
        }
    }

    pub fn normalized(mut self) -> Self {
        self.body_position = normalize_position(self.body_position);
        self
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Tab {
    /// The document, as an absolute path.
    pub path: PathBuf,
    /// The workspace the tab was opened in, as [`workspace_key`] wrote it.
    /// Switching to the tab from another workspace opens this one first.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub root: Option<PathBuf>,
    #[serde(default)]
    pub context: TabContext,
}

impl Tab {
    pub fn new(path: PathBuf, root: Option<&Path>) -> Self {
        Self {
            path,
            root: root.map(|root| PathBuf::from(workspace_key(root))),
            context: TabContext::default(),
        }
    }

    /// A tab is kept only with an absolute file path and, when it names a
    /// workspace, an absolute one.
    pub fn normalized(mut self) -> Option<Self> {
        if !self.path.is_absolute() || self.path.as_os_str().is_empty() {
            return None;
        }
        if self.root.as_ref().is_some_and(|root| !root.is_absolute()) {
            self.root = None;
        }
        self.context = self.context.normalized();
        Some(self)
    }

    /// The tab's title: its file name (a Notion export's page id left out).
    pub fn title(&self) -> String {
        self.path
            .file_name()
            .map(|name| crate::compat::display_file_name(&name.to_string_lossy()).into_owned())
            .unwrap_or_else(|| self.path.to_string_lossy().into_owned())
    }

    /// Whether the tab was opened in workspace `root`, which must be
    /// canonical as [`workspace_key`] writes it (the app's open workspace
    /// is). It runs on the view path, so it never asks the filesystem.
    pub fn in_workspace(&self, root: &Path) -> bool {
        self.root.as_deref().map_or(true, |own| own == root)
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct Tabs {
    #[serde(default)]
    pub tabs: Vec<Tab>,
    /// Index of the active tab; meaningless while `tabs` is empty.
    #[serde(default)]
    pub active: usize,
}

impl Tabs {
    /// Normalize saved or older data at the boundary: malformed tabs are
    /// dropped, the list is cut to [`MAX_TABS`], and `active` points into it.
    pub fn normalized(mut self) -> Self {
        self.tabs = self
            .tabs
            .into_iter()
            .filter_map(Tab::normalized)
            .take(MAX_TABS)
            .collect();
        self.active = self.active.min(self.tabs.len().saturating_sub(1));
        self
    }

    pub fn len(&self) -> usize {
        self.tabs.len()
    }

    pub fn is_empty(&self) -> bool {
        self.tabs.is_empty()
    }

    pub fn get(&self, index: usize) -> Option<&Tab> {
        self.tabs.get(index)
    }

    pub fn active_tab(&self) -> Option<&Tab> {
        self.tabs.get(self.active)
    }

    pub fn active_tab_mut(&mut self) -> Option<&mut Tab> {
        self.tabs.get_mut(self.active)
    }

    /// The first tab that shows `path`.
    pub fn position_of(&self, path: &Path) -> Option<usize> {
        self.tabs.iter().position(|tab| tab.path == path)
    }

    /// Insert `tab` right after the active tab (as a browser does for a
    /// link opened in a new tab) and make it active. Returns its index, or
    /// `None` when the list is full.
    pub fn open_after_active(&mut self, tab: Tab) -> Option<usize> {
        if self.tabs.len() >= MAX_TABS {
            return None;
        }
        let index = if self.tabs.is_empty() {
            0
        } else {
            self.active + 1
        };
        self.tabs.insert(index, tab);
        self.active = index;
        Some(index)
    }

    /// Insert `tab` at `index` (the end, when the list got shorter) without
    /// showing it: the active tab stays the same. Returns its index, or
    /// `None` when the list is full.
    pub fn insert_at(&mut self, index: usize, tab: Tab) -> Option<usize> {
        if self.tabs.len() >= MAX_TABS {
            return None;
        }
        let index = index.min(self.tabs.len());
        if !self.tabs.is_empty() && index <= self.active {
            self.active += 1;
        }
        self.tabs.insert(index, tab);
        Some(index)
    }

    /// Put `path` in the active tab, or in a new first tab when there is
    /// none. Its reading context starts over.
    pub fn replace_active(&mut self, path: PathBuf, root: Option<&Path>) {
        let tab = Tab::new(path, root);
        match self.tabs.get_mut(self.active) {
            Some(active) => *active = tab,
            None => {
                self.tabs = vec![tab];
                self.active = 0;
            }
        }
    }

    /// Close tab `index`. Closing the active tab activates the one that
    /// takes its place (the next, or the previous when it was last).
    pub fn close(&mut self, index: usize) -> Option<Tab> {
        if index >= self.tabs.len() {
            return None;
        }
        let closed = self.tabs.remove(index);
        if index < self.active {
            self.active -= 1;
        }
        self.active = self.active.min(self.tabs.len().saturating_sub(1));
        Some(closed)
    }

    /// Close every tab on `gone` or inside it (a file or folder moved to
    /// the Trash). Returns whether the active tab was among them.
    pub fn close_under(&mut self, gone: &Path) -> bool {
        let active_gone = self
            .active_tab()
            .is_some_and(|tab| tab.path.starts_with(gone));
        for index in (0..self.tabs.len()).rev() {
            if self.tabs[index].path.starts_with(gone) {
                self.close(index);
            }
        }
        active_gone
    }

    /// Move tab `from` to position `to` (a drag, or ⌘⌥↑ / ⌘⌥↓). The active
    /// tab stays active wherever it lands. Returns whether anything moved.
    pub fn move_tab(&mut self, from: usize, to: usize) -> bool {
        let len = self.tabs.len();
        if from >= len || to >= len || from == to {
            return false;
        }
        let active = self.active;
        let tab = self.tabs.remove(from);
        self.tabs.insert(to, tab);
        self.active = if active == from {
            to
        } else if from < active && active <= to {
            active - 1
        } else if to <= active && active < from {
            active + 1
        } else {
            active
        };
        true
    }

    /// The tab `delta` steps from the active one, wrapping around.
    pub fn cycled(&self, delta: isize) -> Option<usize> {
        let len = self.tabs.len() as isize;
        if len < 2 {
            return None;
        }
        Some((self.active as isize + delta).rem_euclid(len) as usize)
    }

    /// A file or folder moved from `old` to `new`: tabs on it, or inside
    /// it, follow. Returns whether any tab changed.
    pub fn rewire(&mut self, old: &Path, new: &Path) -> bool {
        let mut changed = false;
        for tab in &mut self.tabs {
            if let Ok(rest) = tab.path.strip_prefix(old) {
                tab.path = if rest.as_os_str().is_empty() {
                    new.to_path_buf()
                } else {
                    new.join(rest)
                };
                changed = true;
            }
        }
        changed
    }
}

pub fn normalize_position(position: f32) -> f32 {
    if position.is_finite() {
        position.clamp(0.0, 1.0)
    } else {
        0.0
    }
}

/// Canonical workspace identity. Existing roots use their filesystem
/// canonical path; a missing root keeps the path as given.
pub fn workspace_key(root: &Path) -> String {
    std::fs::canonicalize(root)
        .unwrap_or_else(|_| root.to_path_buf())
        .to_string_lossy()
        .into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tab(name: &str) -> Tab {
        Tab {
            path: PathBuf::from(format!("/notes/{name}")),
            root: Some(PathBuf::from("/notes")),
            context: TabContext::default(),
        }
    }

    fn names(tabs: &Tabs) -> Vec<String> {
        tabs.tabs.iter().map(Tab::title).collect()
    }

    #[test]
    fn a_new_tab_opens_after_the_active_one_and_becomes_active() {
        let mut tabs = Tabs::default();
        assert_eq!(tabs.open_after_active(tab("a.md")), Some(0));
        assert_eq!(tabs.open_after_active(tab("b.md")), Some(1));
        tabs.active = 0;
        assert_eq!(tabs.open_after_active(tab("c.md")), Some(1));
        assert_eq!(names(&tabs), ["a.md", "c.md", "b.md"]);
        assert_eq!(tabs.active, 1);
    }

    #[test]
    fn replace_active_swaps_the_active_tab_and_creates_the_first() {
        let mut tabs = Tabs::default();
        tabs.replace_active("/notes/a.md".into(), None);
        assert_eq!(names(&tabs), ["a.md"]);
        tabs.open_after_active(tab("b.md"));
        tabs.tabs[1].context.body_position = 0.5;
        tabs.replace_active("/notes/c.md".into(), None);
        assert_eq!(names(&tabs), ["a.md", "c.md"]);
        assert_eq!(tabs.tabs[1].context.body_position, 0.0, "starts over");
    }

    #[test]
    fn closing_moves_the_active_index_like_a_browser() {
        let mut tabs = Tabs::default();
        for name in ["a.md", "b.md", "c.md", "d.md"] {
            tabs.open_after_active(tab(name));
        }
        tabs.active = 2;
        // Before the active tab: the active tab stays the same file.
        tabs.close(0);
        assert_eq!(tabs.active_tab().map(Tab::title).as_deref(), Some("c.md"));
        // The active tab: its right neighbor takes over.
        tabs.close(tabs.active);
        assert_eq!(tabs.active_tab().map(Tab::title).as_deref(), Some("d.md"));
        // The last tab, active: the left neighbor takes over.
        tabs.close(tabs.active);
        assert_eq!(tabs.active_tab().map(Tab::title).as_deref(), Some("b.md"));
        assert!(tabs.close(5).is_none());
        tabs.close(0);
        assert!(tabs.is_empty());
        assert_eq!(tabs.active, 0);
    }

    #[test]
    fn cycling_wraps_and_needs_two_tabs() {
        let mut tabs = Tabs::default();
        tabs.open_after_active(tab("a.md"));
        assert_eq!(tabs.cycled(1), None);
        tabs.open_after_active(tab("b.md"));
        tabs.open_after_active(tab("c.md"));
        assert_eq!(tabs.cycled(1), Some(0));
        assert_eq!(tabs.cycled(-1), Some(1));
    }

    #[test]
    fn moving_a_tab_keeps_the_active_tab_active() {
        let names = |tabs: &Tabs| -> Vec<String> { tabs.tabs.iter().map(Tab::title).collect() };
        let mut tabs = Tabs::default();
        for name in ["a.md", "b.md", "c.md", "d.md"] {
            tabs.open_after_active(tab(name));
        }
        tabs.active = 1; // b
                         // A tab from below the active one moves above it.
        assert!(tabs.move_tab(3, 0));
        assert_eq!(names(&tabs), ["d.md", "a.md", "b.md", "c.md"]);
        assert_eq!(tabs.active, 2, "b stays active");
        // A tab from above it moves below it.
        assert!(tabs.move_tab(0, 3));
        assert_eq!(names(&tabs), ["a.md", "b.md", "c.md", "d.md"]);
        assert_eq!(tabs.active, 1);
        // The active tab itself.
        assert!(tabs.move_tab(1, 2));
        assert_eq!(names(&tabs), ["a.md", "c.md", "b.md", "d.md"]);
        assert_eq!(tabs.active, 2);
        // Nothing to do.
        assert!(!tabs.move_tab(2, 2));
        assert!(!tabs.move_tab(9, 0));
        assert!(!tabs.move_tab(0, 9));
    }

    #[test]
    fn the_list_is_bounded() {
        let mut tabs = Tabs::default();
        for index in 0..MAX_TABS {
            assert!(tabs
                .open_after_active(tab(&format!("{index}.md")))
                .is_some());
        }
        assert_eq!(tabs.open_after_active(tab("more.md")), None);
        assert_eq!(tabs.len(), MAX_TABS);
    }

    #[test]
    fn malformed_saved_lists_normalize_without_panic() {
        let raw = r#"{"tabs":[{"path":"relative.md"},{"path":"/ok.md","root":"rel",
            "context":{"body_position":7.0,"mode":"document_mindmap"}},{"nope":1}],"active":99}"#;
        // An entry that is not a tab at all fails the whole list; the prefs
        // loader then falls back to no tabs.
        assert!(serde_json::from_str::<Tabs>(raw).is_err());
        let raw = r#"{"tabs":[{"path":"relative.md"},{"path":"/ok.md","root":"rel",
            "context":{"body_position":7.0,"mode":"document_mindmap"}}],"active":99}"#;
        let tabs = serde_json::from_str::<Tabs>(raw).unwrap().normalized();
        assert_eq!(tabs.len(), 1);
        assert_eq!(tabs.active, 0);
        assert_eq!(tabs.tabs[0].root, None, "a relative root is dropped");
        assert_eq!(tabs.tabs[0].context.body_position, 1.0);
        assert_eq!(tabs.tabs[0].context.mode, TabMode::DocumentMindmap);
        let empty: Tabs = serde_json::from_str("{}").unwrap();
        assert!(empty.normalized().is_empty());
    }

    #[test]
    fn rewire_follows_a_moved_file_or_folder() {
        let mut tabs = Tabs::default();
        tabs.open_after_active(tab("a.md"));
        tabs.open_after_active(tab("sub/b.md"));
        assert!(tabs.rewire(Path::new("/notes/a.md"), Path::new("/notes/z.md")));
        assert!(tabs.rewire(Path::new("/notes/sub"), Path::new("/notes/moved")));
        assert_eq!(tabs.tabs[0].path, Path::new("/notes/z.md"));
        assert_eq!(tabs.tabs[1].path, Path::new("/notes/moved/b.md"));
        assert!(!tabs.rewire(Path::new("/elsewhere"), Path::new("/x")));
    }

    #[test]
    fn close_under_drops_a_trashed_folders_tabs() {
        let mut tabs = Tabs::default();
        for name in ["a.md", "sub/b.md", "sub/c.md", "d.md"] {
            tabs.open_after_active(tab(name));
        }
        tabs.active = 3;
        assert!(!tabs.close_under(Path::new("/notes/sub")));
        assert_eq!(names(&tabs), ["a.md", "d.md"]);
        assert_eq!(tabs.active_tab().map(Tab::title).as_deref(), Some("d.md"));
        assert!(tabs.close_under(Path::new("/notes/d.md")));
        assert_eq!(tabs.active_tab().map(Tab::title).as_deref(), Some("a.md"));
    }
}
