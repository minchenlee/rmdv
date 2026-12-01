use crate::picker::is_markdown_path;
use std::borrow::Cow;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

pub const WORKSPACE_TREE_MAX_DEPTH: usize = 12;
pub const WORKSPACE_FILE_INDEX_MAX_DEPTH: usize = 8;
pub const WORKSPACE_MAX_FILES: usize = 5_000;
/// Hard filesystem-work budget for one workspace index. Counting every entry,
/// including unsupported files, prevents a wide non-Markdown tree from
/// bypassing the file cap and monopolizing the UI or a background worker.
pub const WORKSPACE_MAX_ENTRIES: usize = 10_000;
/// Direct children (folders plus files) one Full Mindmap branch shows per page.
/// Larger folders keep a "More…" node that reveals the next page.
pub const DIRECT_PAGE: usize = 2_000;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Node {
    pub path: PathBuf,
    pub name: String,
    pub is_dir: bool,
    pub children: Vec<Node>,
    /// Recursive supported-file count gathered while this node's subtree is
    /// visited by the one bounded workspace scan. Files leave this as `None`.
    pub recursive_supported_file_count: Option<RecursiveFileCount>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RecursiveFileCount {
    Exact(usize),
    LowerBound(usize),
    Unavailable,
}

impl RecursiveFileCount {
    fn counted(self) -> usize {
        match self {
            Self::Exact(count) | Self::LowerBound(count) => count,
            Self::Unavailable => 0,
        }
    }

    fn is_exact(self) -> bool {
        matches!(self, Self::Exact(_))
    }
}

/// One bounded filesystem pass produces both consumers that previously walked
/// the workspace independently: the sidebar/mindmap tree and file-finder list.
#[derive(Debug, Clone)]
pub struct WorkspaceSnapshot {
    pub root: Node,
    /// File-finder/vault-search index, limited by
    /// `WORKSPACE_FILE_INDEX_MAX_DEPTH` as before.
    pub files: Vec<PathBuf>,
    /// Lightweight, parent-grouped file paths for the standard Files sidebar
    /// across the full retained tree depth. This remains bounded by the same
    /// global scan and replaces permanent file `Node`s without reducing sidebar
    /// coverage.
    pub sidebar_files: SidebarFileIndex,
    pub truncated: bool,
    /// The scan root's own direct listing was cut short. Unlike `truncated`,
    /// the global budget running out in a descendant does not set this.
    pub listing_truncated: bool,
}

/// Immutable, already-grouped sidebar file paths produced with the background
/// workspace snapshot. Keeping the map private forces render/navigation code
/// through parent-local lookup instead of re-grouping every frame.
#[derive(Debug, Clone, Default)]
pub struct SidebarFileIndex {
    by_parent: HashMap<PathBuf, Vec<PathBuf>>,
}

impl SidebarFileIndex {
    fn from_paths(paths: Vec<PathBuf>) -> Self {
        let mut by_parent: HashMap<PathBuf, Vec<PathBuf>> = HashMap::new();
        for path in paths {
            if let Some(parent) = path.parent() {
                by_parent
                    .entry(parent.to_path_buf())
                    .or_default()
                    .push(path);
            }
        }
        for siblings in by_parent.values_mut() {
            siblings.sort_by(|a, b| sidebar_file_order(a, b));
        }
        Self { by_parent }
    }

    pub fn files_for(&self, parent: &Path) -> &[PathBuf] {
        self.by_parent.get(parent).map(Vec::as_slice).unwrap_or(&[])
    }

    /// Swap in the files of a dedicated scan rooted at `folder`.
    pub fn replace_subtree(&mut self, folder: &Path, scanned: SidebarFileIndex) {
        self.by_parent
            .retain(|parent, _| !parent.starts_with(folder));
        self.by_parent.extend(scanned.by_parent);
    }

    #[cfg(test)]
    fn contains(&self, path: &Path) -> bool {
        path.parent()
            .is_some_and(|parent| self.files_for(parent).iter().any(|file| file == path))
    }
}

/// Bounded branch-local discovery for one expanded explorer folder. Immediate
/// files and shallow immediate folder nodes are retained only while that branch
/// is expanded; recursive work is used solely to produce truthful child counts.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExpandedFolderSnapshot {
    pub folders: Vec<Node>,
    pub files: Vec<PathBuf>,
    pub recursive_supported_file_count: RecursiveFileCount,
    pub truncated: bool,
    /// See `WorkspaceSnapshot::listing_truncated`.
    pub listing_truncated: bool,
}

pub fn load_expanded_folder(
    folder: &Path,
    show_hidden: bool,
) -> Result<ExpandedFolderSnapshot, String> {
    build_workspace(folder, show_hidden).map(|snapshot| expanded_folder(folder, snapshot))
}

/// The shallow, branch-local view of a scan rooted at `folder`.
fn expanded_folder(folder: &Path, snapshot: WorkspaceSnapshot) -> ExpandedFolderSnapshot {
    let files = snapshot.sidebar_files.files_for(folder).to_vec();
    let recursive_supported_file_count = snapshot
        .root
        .recursive_supported_file_count
        .unwrap_or(RecursiveFileCount::Unavailable);
    let mut folders = snapshot.root.children;
    // Descendants are deliberately not retained. Expanding one of these
    // shallow children starts a new bounded request owned by that branch.
    for child in &mut folders {
        child.children.clear();
    }
    ExpandedFolderSnapshot {
        folders,
        files,
        recursive_supported_file_count,
        truncated: snapshot.truncated,
        listing_truncated: snapshot.listing_truncated,
    }
}

pub fn find_folder<'a>(node: &'a Node, path: &Path) -> Option<&'a Node> {
    if node.path == path {
        return node.is_dir.then_some(node);
    }
    if !path.starts_with(&node.path) {
        return None;
    }
    node.children
        .iter()
        .filter(|child| path.starts_with(&child.path))
        .find_map(|child| find_folder(child, path))
}

fn find_folder_mut<'a>(node: &'a mut Node, path: &Path) -> Option<&'a mut Node> {
    if node.path == path {
        return node.is_dir.then_some(node);
    }
    if !path.starts_with(&node.path) {
        return None;
    }
    node.children
        .iter_mut()
        .find(|child| path.starts_with(&child.path))
        .and_then(|child| find_folder_mut(child, path))
}

/// Deepest folder of the retained tree that is `path` or one of its ancestors.
pub fn deepest_folder<'a>(node: &'a Node, path: &Path) -> Option<&'a Node> {
    if !node.is_dir || !path.starts_with(&node.path) {
        return None;
    }
    node.children
        .iter()
        .find_map(|child| deepest_folder(child, path))
        .or(Some(node))
}

/// Replace one folder's subtree with a dedicated scan rooted at that folder.
/// A folder the workspace-wide budget stopped at keeps its lower-bound shell
/// until the user expands it; the branch-local scan then gets its own budget.
pub fn graft_folder(root: &mut Node, folder: &Path, scanned: Node) -> bool {
    let Some(node) = find_folder_mut(root, folder) else {
        return false;
    };
    node.children = scanned.children;
    node.recursive_supported_file_count = scanned.recursive_supported_file_count;
    true
}

/// Show `folder`, an empty folder made in the app, in the tree: the scan
/// prunes empty folders. Its parent must be in the tree already. Returns
/// whether it was added.
pub fn insert_empty_folder(root: &mut Node, folder: &Path) -> bool {
    let (Some(parent), Some(name)) = (folder.parent(), folder.file_name()) else {
        return false;
    };
    let Some(parent) = find_folder_mut(root, parent) else {
        return false;
    };
    if parent.children.iter().any(|child| child.path == folder) {
        return false;
    }
    let name = name.to_string_lossy().into_owned();
    // The scan's order: hidden last, then by name ignoring case.
    let key = |name: &str| (name.starts_with('.'), name.to_lowercase());
    let at = parent
        .children
        .iter()
        .position(|child| key(&child.name) > key(&name))
        .unwrap_or(parent.children.len());
    let count = Some(RecursiveFileCount::Exact(0));
    parent
        .children
        .insert(at, Node::folder(folder.to_path_buf(), name, count));
    true
}

impl Node {
    fn folder(path: PathBuf, name: String, count: Option<RecursiveFileCount>) -> Self {
        Node {
            path,
            name,
            is_dir: true,
            children: Vec::new(),
            recursive_supported_file_count: count,
        }
    }

    /// True when the bounded scan stopped before this folder's subtree was
    /// fully discovered (budget, depth, or read interruption below it).
    pub fn scan_incomplete(&self) -> bool {
        matches!(
            self.recursive_supported_file_count,
            Some(RecursiveFileCount::LowerBound(_))
        )
    }
}

pub fn build(root: &Path, show_hidden: bool) -> Node {
    build_workspace(root, show_hidden)
        .map(|snapshot| snapshot.root)
        .unwrap_or_else(|_| empty_root(root))
}

pub fn build_workspace(root: &Path, show_hidden: bool) -> Result<WorkspaceSnapshot, String> {
    build_workspace_with_limits(
        root,
        show_hidden,
        WORKSPACE_TREE_MAX_DEPTH,
        WORKSPACE_FILE_INDEX_MAX_DEPTH,
        WORKSPACE_MAX_FILES,
        WORKSPACE_MAX_ENTRIES,
    )
}

fn empty_root(root: &Path) -> Node {
    Node::folder(root.to_path_buf(), display_name(root).into_owned(), None)
}

/// A path's last component, or the whole path when it has none.
fn display_name(path: &Path) -> Cow<'_, str> {
    path.file_name()
        .map(|name| name.to_string_lossy())
        .unwrap_or_else(|| path.as_os_str().to_string_lossy())
}

pub(crate) fn build_workspace_with_limits(
    root: &Path,
    show_hidden: bool,
    tree_max_depth: usize,
    file_index_max_depth: usize,
    max_files: usize,
    max_entries: usize,
) -> Result<WorkspaceSnapshot, String> {
    let mut root_node = empty_root(root);
    let mut scan = Scan {
        tree_max_depth,
        file_index_max_depth,
        max_files,
        max_entries,
        show_hidden,
        ..Scan::default()
    };
    scan.fill(&mut root_node, 0)?;
    // Exact-empty subtrees are safe to remove even when an unrelated branch
    // exhausted the global budget. Unknown lower bounds and unreadable folders
    // remain visible so interrupted discovery is never presented as empty.
    prune(&mut root_node);
    scan.indexed_files.sort();
    Ok(WorkspaceSnapshot {
        root: root_node,
        files: scan.indexed_files,
        sidebar_files: SidebarFileIndex::from_paths(scan.sidebar_files),
        truncated: scan.truncated,
        listing_truncated: scan.listing_truncated,
    })
}

/// The limits, running budget, and collected paths of one bounded scan.
#[derive(Default)]
struct Scan {
    tree_max_depth: usize,
    file_index_max_depth: usize,
    max_files: usize,
    max_entries: usize,
    show_hidden: bool,
    examined_entries: usize,
    supported_files: usize,
    /// Hard global entry/file budget exhausted. Unlike a depth or read
    /// interruption, this stops later sibling walks too.
    exhausted: bool,
    truncated: bool,
    /// Set only while reading the scan root's own entries (depth 0).
    listing_truncated: bool,
    indexed_files: Vec<PathBuf>,
    sidebar_files: Vec<PathBuf>,
}

impl Scan {
    fn fill(&mut self, node: &mut Node, depth: usize) -> Result<(), String> {
        if depth >= self.tree_max_depth {
            node.recursive_supported_file_count = Some(RecursiveFileCount::LowerBound(0));
            self.truncated = true;
            return Ok(());
        }
        if self.exhausted {
            node.recursive_supported_file_count = Some(RecursiveFileCount::LowerBound(0));
            return Ok(());
        }
        let rd = match std::fs::read_dir(&node.path) {
            Ok(rd) => rd,
            Err(error) if depth == 0 => return Err(error.to_string()),
            Err(_) => {
                node.recursive_supported_file_count = Some(RecursiveFileCount::Unavailable);
                return Ok(());
            }
        };
        struct ScanEntry {
            path: PathBuf,
            name: String,
            is_dir: bool,
            is_hidden: bool,
        }

        let mut entries = Vec::new();
        let mut subtree_incomplete = false;
        for entry in rd {
            if self.examined_entries >= self.max_entries {
                self.exhausted = true;
                self.truncated = true;
                subtree_incomplete = true;
                self.listing_truncated |= depth == 0;
                break;
            }
            self.examined_entries += 1;
            let Ok(e) = entry else {
                self.truncated = true;
                subtree_incomplete = true;
                self.listing_truncated |= depth == 0;
                continue;
            };
            let name = e.file_name().to_string_lossy().into_owned();
            // Always skip massive build/vcs caches.
            if name == "node_modules" || name == "target" || name == ".git" {
                continue;
            }
            // Other dot-entries gated on the toggle.
            if !self.show_hidden && name.starts_with('.') {
                continue;
            }
            let path = e.path();
            entries.push(ScanEntry {
                is_dir: path.is_dir(),
                is_hidden: name.starts_with('.'),
                path,
                name,
            });
        }

        // Among entries admitted by the hard read budget, ordinary entries always
        // precede optional dot entries. This prevents traversal of an admitted
        // hidden cache from consuming the remaining budget before Documents. A
        // directory with >10k immediate entries is still explicitly truncated.
        entries.sort_by(|a, b| {
            a.is_hidden
                .cmp(&b.is_hidden)
                .then_with(|| b.is_dir.cmp(&a.is_dir))
                .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
        });

        let mut dirs: Vec<Node> = Vec::new();
        let mut local_supported_files = 0;
        for entry in entries {
            if entry.is_dir {
                dirs.push(Node::folder(entry.path, entry.name, None));
            } else if is_markdown_path(&entry.path) {
                if self.supported_files >= self.max_files {
                    self.exhausted = true;
                    self.truncated = true;
                    subtree_incomplete = true;
                    self.listing_truncated |= depth == 0;
                    break;
                }
                self.supported_files += 1;
                local_supported_files += 1;
                self.sidebar_files.push(entry.path.clone());
                if depth < self.file_index_max_depth {
                    self.indexed_files.push(entry.path.clone());
                }
                if self.supported_files >= self.max_files {
                    // The cap is full but nothing was left out yet: keep the
                    // budget closed without claiming this listing is cut. A
                    // further file hits the check above and flags it.
                    self.exhausted = true;
                    self.truncated = true;
                    subtree_incomplete = true;
                }
            }
        }

        // Discover all immediate siblings before descending. This prevents one
        // early subtree from making later top-level folders disappear entirely.
        for child in &mut dirs {
            self.fill(child, depth + 1)?;
            subtree_incomplete |= !child
                .recursive_supported_file_count
                .is_some_and(RecursiveFileCount::is_exact);
        }
        let recursive_count = local_supported_files
            + dirs
                .iter()
                .filter_map(|child| child.recursive_supported_file_count)
                .map(RecursiveFileCount::counted)
                .sum::<usize>();
        node.children = dirs;
        node.recursive_supported_file_count = Some(if subtree_incomplete {
            RecursiveFileCount::LowerBound(recursive_count)
        } else {
            RecursiveFileCount::Exact(recursive_count)
        });
        Ok(())
    }
}

/// Remove dirs with no markdown descendants.
fn prune(node: &mut Node) -> bool {
    if !node.is_dir {
        return true;
    }
    node.children.retain_mut(|c| prune(c));
    !node.children.is_empty()
        || matches!(
            node.recursive_supported_file_count,
            Some(
                RecursiveFileCount::Exact(1..)
                    | RecursiveFileCount::LowerBound(_)
                    | RecursiveFileCount::Unavailable
            )
        )
}

/// Flatten the retained folder skeleton for the standard Files sidebar and
/// splice bounded indexed file paths beneath their visible parent. This keeps
/// Full Mindmap's retained tree folder-only without removing ordinary sidebar
/// file rows or allocating a second permanent file-node tree.
pub fn flatten_with_files<'a>(
    root: &'a Node,
    files: &'a SidebarFileIndex,
    expanded: &HashSet<PathBuf>,
) -> Vec<Row<'a>> {
    let mut out = Vec::new();
    for child in &root.children {
        push_with_files(child, 0, expanded, files, &mut out);
    }
    append_indexed_files(&root.path, 0, files, &mut out);
    out
}

fn push_with_files<'a>(
    node: &'a Node,
    depth: usize,
    expanded: &HashSet<PathBuf>,
    files: &'a SidebarFileIndex,
    out: &mut Vec<Row<'a>>,
) {
    out.push(Row {
        node: RowNode::Retained(node),
        depth,
    });
    if node.is_dir && expanded.contains(&node.path) {
        for child in &node.children {
            push_with_files(child, depth + 1, expanded, files, out);
        }
        append_indexed_files(&node.path, depth + 1, files, out);
    }
}

fn append_indexed_files<'a>(
    parent: &Path,
    depth: usize,
    files: &'a SidebarFileIndex,
    out: &mut Vec<Row<'a>>,
) {
    out.extend(files.files_for(parent).iter().map(|path| Row {
        node: RowNode::IndexedFile(path),
        depth,
    }));
}

fn sidebar_file_order(a: &Path, b: &Path) -> std::cmp::Ordering {
    let (a_name, b_name) = (display_name(a), display_name(b));
    a_name
        .starts_with('.')
        .cmp(&b_name.starts_with('.'))
        .then_with(|| a_name.to_lowercase().cmp(&b_name.to_lowercase()))
        .then_with(|| a_name.cmp(&b_name))
}

#[derive(Debug, Clone, Copy)]
pub struct Row<'a> {
    pub node: RowNode<'a>,
    pub depth: usize,
}

#[derive(Debug, Clone, Copy)]
pub enum RowNode<'a> {
    Retained(&'a Node),
    IndexedFile(&'a Path),
}

impl<'a> RowNode<'a> {
    pub fn path(self) -> &'a Path {
        match self {
            Self::Retained(node) => &node.path,
            Self::IndexedFile(path) => path,
        }
    }

    pub fn name(self) -> Cow<'a, str> {
        match self {
            Self::Retained(node) => Cow::Borrowed(&node.name),
            Self::IndexedFile(path) => display_name(path),
        }
    }

    pub fn is_dir(self) -> bool {
        matches!(self, Self::Retained(node) if node.is_dir)
    }
}

/// Set containing every ancestor path (within root) needed to reveal `target`.
pub fn ancestors_of(root: &Path, target: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let mut cur = target.parent();
    while let Some(p) = cur {
        out.push(p.to_path_buf());
        if p == root {
            break;
        }
        cur = p.parent();
    }
    out
}

#[cfg(test)]
mod tests {
    use super::RecursiveFileCount::{Exact, LowerBound};
    use super::*;

    #[test]
    fn an_empty_folder_made_in_the_app_joins_its_parent_in_scan_order() {
        let folder = |path: &str, children: Vec<Node>| Node {
            children,
            ..Node::folder(
                PathBuf::from(path),
                display_name(Path::new(path)).into_owned(),
                Some(Exact(1)),
            )
        };
        let mut root = folder(
            "/w",
            vec![
                folder("/w/apple", vec![]),
                folder("/w/Cherry", vec![]),
                folder("/w/.git", vec![]),
            ],
        );
        assert!(insert_empty_folder(&mut root, Path::new("/w/banana")));
        assert!(
            !insert_empty_folder(&mut root, Path::new("/w/banana")),
            "once"
        );
        assert!(
            !insert_empty_folder(&mut root, Path::new("/x/y")),
            "no parent"
        );
        let names: Vec<&str> = root.children.iter().map(|c| c.name.as_str()).collect();
        assert_eq!(names, ["apple", "banana", "Cherry", ".git"]);
        assert!(insert_empty_folder(&mut root, Path::new("/w/banana/inner")));
        assert_eq!(root.children[1].children[0].name, "inner");
    }

    fn test_dir(label: &str) -> PathBuf {
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        std::env::temp_dir().join(format!("rmdv-tree-{label}-{}-{stamp}", std::process::id()))
    }

    /// A fresh workspace holding `files` (their folders are created) and the
    /// extra, otherwise empty `dirs`.
    fn workspace(label: &str, dirs: &[&str], files: &[&str]) -> PathBuf {
        let root = test_dir(label);
        std::fs::create_dir_all(&root).unwrap();
        for dir in dirs {
            std::fs::create_dir_all(root.join(dir)).unwrap();
        }
        for file in files {
            let path = root.join(file);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, "# Doc\n").unwrap();
        }
        root
    }

    /// A scan at the production depths with test-sized file and entry budgets.
    fn scan(
        root: &Path,
        show_hidden: bool,
        max_files: usize,
        max_entries: usize,
    ) -> WorkspaceSnapshot {
        build_workspace_with_limits(root, show_hidden, 12, 8, max_files, max_entries).unwrap()
    }

    fn child<'a>(node: &'a Node, name: &str) -> &'a Node {
        let found = node.children.iter().find(|child| child.name == name);
        found.unwrap_or_else(|| panic!("no folder {name} under {}", node.name))
    }

    fn rows<'a>(snapshot: &'a WorkspaceSnapshot, expanded: &[&Path]) -> Vec<Row<'a>> {
        let expanded = expanded.iter().map(|path| path.to_path_buf()).collect();
        flatten_with_files(&snapshot.root, &snapshot.sidebar_files, &expanded)
    }

    fn shows(rows: &[Row<'_>], path: &Path) -> bool {
        rows.iter().any(|row| row.node.path() == path)
    }

    #[test]
    fn workspace_snapshot_builds_tree_and_file_index_in_one_bounded_pass() {
        let root = workspace(
            "snapshot",
            &[],
            &[
                "readme.md",
                "docs/guide.md",
                "target/generated.md",
                ".hidden/secret.md",
            ],
        );

        let snapshot = build_workspace(&root, false).unwrap();

        assert!(!snapshot.truncated);
        assert_eq!(snapshot.files.len(), 2);
        assert!(snapshot.files.contains(&root.join("readme.md")));
        assert!(snapshot.files.contains(&root.join("docs/guide.md")));
        assert_eq!(snapshot.root.children.len(), 1);
        assert!(snapshot.root.children.iter().all(|node| node.is_dir));
        assert_eq!(snapshot.root.recursive_supported_file_count, Some(Exact(2)));
        let docs = child(&snapshot.root, "docs");
        assert_eq!(docs.recursive_supported_file_count, Some(Exact(1)));

        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn expanded_folder_load_is_shallow_hidden_aware_and_bounded() {
        let root = workspace(
            "immediate",
            &[],
            &[
                "b.md",
                "a.md",
                ".secret.md",
                "ignored.txt",
                "nested/deep.md",
            ],
        );
        let load = |show_hidden, max_files| {
            expanded_folder(&root, scan(&root, show_hidden, max_files, 10))
        };

        let visible = load(false, 10);
        assert_eq!(visible.files, vec![root.join("a.md"), root.join("b.md")]);
        let visible_folders = &visible.folders;
        assert_eq!(visible_folders.len(), 1);
        assert!(visible_folders[0].children.is_empty());
        assert_eq!(
            visible_folders[0].recursive_supported_file_count,
            Some(Exact(1))
        );
        assert!(!visible.truncated);

        let hidden = load(true, 10);
        assert_eq!(hidden.files.len(), 3);
        assert!(hidden.files.contains(&root.join(".secret.md")));
        assert!(!hidden.files.contains(&root.join("nested/deep.md")));

        let bounded = load(true, 1);
        assert_eq!(bounded.files.len(), 1);
        assert!(bounded.truncated);

        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn sidebar_rows_splice_indexed_files_under_only_visible_parents() {
        let root = workspace(
            "sidebar-rows",
            &[],
            &[
                "b.md",
                "a.md",
                ".secret.md",
                "docs/nested.md",
                ".hidden/inside.md",
            ],
        );

        let visible = build_workspace(&root, false).unwrap();
        assert!(visible.root.children.iter().all(|node| node.is_dir));
        let collapsed = rows(&visible, &[&root]);
        assert_eq!(
            collapsed
                .iter()
                .map(|row| row.node.name().into_owned())
                .collect::<Vec<_>>(),
            vec!["docs", "a.md", "b.md"]
        );
        assert!(!shows(&collapsed, &root.join("docs/nested.md")));

        let expanded = rows(&visible, &[&root, &root.join("docs")]);
        assert_eq!(
            expanded
                .iter()
                .map(|row| (row.node.name().into_owned(), row.depth))
                .collect::<Vec<_>>(),
            vec![
                ("docs".into(), 0),
                ("nested.md".into(), 1),
                ("a.md".into(), 0),
                ("b.md".into(), 0),
            ]
        );

        let shown = build_workspace(&root, true).unwrap();
        let shown_rows = rows(&shown, &[&root]);
        assert!(shows(&shown_rows, &root.join(".hidden")));
        assert!(shows(&shown_rows, &root.join(".secret.md")));

        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn sidebar_paths_keep_tree_depth_without_broadening_file_finder_depth() {
        let root = workspace("sidebar-depth", &[], &["one/two/deep.md"]);
        let deep_folder = root.join("one/two");
        let deep_file = deep_folder.join("deep.md");

        let snapshot = build_workspace_with_limits(&root, false, 4, 2, 100, 100).unwrap();
        assert!(!snapshot.files.contains(&deep_file));
        assert!(snapshot.sidebar_files.contains(&deep_file));
        assert!(snapshot.root.children.iter().all(|node| node.is_dir));

        let rows = rows(&snapshot, &[&root, &root.join("one"), &deep_folder]);
        assert!(shows(&rows, &deep_file));

        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn sidebar_flatten_reuses_pre_grouped_sorted_parent_slices() {
        let root = workspace("sidebar-pre-grouped", &[], &["z.md", "a.md"]);
        let snapshot = build_workspace(&root, false).unwrap();

        let parent_files = snapshot.sidebar_files.files_for(&root);
        assert_eq!(
            parent_files
                .iter()
                .filter_map(|path| path.file_name())
                .map(|name| name.to_string_lossy().into_owned())
                .collect::<Vec<_>>(),
            vec!["a.md", "z.md"]
        );
        let grouped_storage = parent_files.as_ptr();

        for _ in 0..3 {
            let rows = rows(&snapshot, &[&root]);
            assert_eq!(
                snapshot.sidebar_files.files_for(&root).as_ptr(),
                grouped_storage
            );
            assert_eq!(rows.iter().filter(|row| !row.node.is_dir()).count(), 2);
        }

        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn workspace_snapshot_stops_at_entry_budget() {
        let root = workspace("entry-cap", &[], &["one.bin", "two.bin"]);

        let snapshot = scan(&root, false, 5_000, 1);

        assert!(snapshot.truncated);
        assert!(snapshot.files.is_empty());
        assert_eq!(
            snapshot.root.recursive_supported_file_count,
            Some(LowerBound(0))
        );
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn workspace_snapshot_marks_the_exact_file_cap_incomplete() {
        let root = workspace("file-cap", &[], &["one.md"]);

        let snapshot = scan(&root, false, 1, 10);

        assert!(snapshot.truncated);
        assert_eq!(
            snapshot.root.recursive_supported_file_count,
            Some(LowerBound(1))
        );
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn workspace_snapshot_marks_only_interrupted_subtrees_as_lower_bounds() {
        let root = workspace(
            "subtree-cap",
            &[],
            &[
                "a-exact/one.md",
                "b-interrupted/two.md",
                "b-interrupted/three.md",
            ],
        );

        let snapshot = scan(&root, false, 2, 20);
        let exact = child(&snapshot.root, "a-exact");
        let interrupted = child(&snapshot.root, "b-interrupted");
        assert_eq!(exact.recursive_supported_file_count, Some(Exact(1)));
        assert_eq!(
            interrupted.recursive_supported_file_count,
            Some(LowerBound(1))
        );
        assert_eq!(
            snapshot.root.recursive_supported_file_count,
            Some(LowerBound(2))
        );

        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn workspace_snapshot_surfaces_unreadable_root() {
        let missing = test_dir("missing");
        assert!(build_workspace(&missing, false).is_err());
    }

    #[test]
    fn hidden_workspace_entries_are_additive_and_do_not_crowd_documents() {
        let root = workspace(
            "hidden-union",
            &[],
            &["Documents/visible.md", ".cache/hidden.md"],
        );
        let documents = root.join("Documents");
        let hidden = root.join(".cache");
        for index in 0..12 {
            std::fs::write(hidden.join(format!("cache-{index}.bin")), "").unwrap();
        }

        let hidden_off = scan(&root, false, 20, 8);
        assert!(hidden_off.files.contains(&documents.join("visible.md")));
        assert!(!hidden_off.files.contains(&hidden.join("hidden.md")));

        let complete_hidden_on = build_workspace(&root, true).unwrap();
        assert!(complete_hidden_on
            .files
            .contains(&documents.join("visible.md")));
        assert!(complete_hidden_on.files.contains(&hidden.join("hidden.md")));

        let hidden_on = scan(&root, true, 20, 8);
        assert!(hidden_on.files.contains(&documents.join("visible.md")));
        assert!(hidden_on
            .root
            .children
            .iter()
            .any(|node| node.path == documents));
        assert!(hidden_on.truncated);

        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn truncated_workspace_prunes_exact_empty_subtrees_but_keeps_unknowns() {
        let root = workspace(
            "truncated-prune",
            &["a-empty"],
            &["b-unknown/one.bin", "b-unknown/two.bin"],
        );
        let empty = root.join("a-empty");

        let snapshot = scan(&root, false, 100, 3);

        assert!(snapshot.truncated);
        assert!(snapshot.root.children.iter().all(|node| node.path != empty));
        let unknown = child(&snapshot.root, "b-unknown");
        assert_eq!(unknown.recursive_supported_file_count, Some(LowerBound(0)));

        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn expanded_folder_recovers_documents_like_children_missed_from_ancestor_scan() {
        let root = workspace(
            "late-documents",
            &["liminchen/Documents/Empty"],
            &[
                "liminchen/a-heavy/one.bin",
                "liminchen/a-heavy/two.bin",
                "liminchen/Documents/Notes/guide.md",
            ],
        );
        let home = root.join("liminchen");
        let documents = home.join("Documents");
        for index in 0..24 {
            std::fs::create_dir_all(home.join(format!("a-sibling-{index:02}"))).unwrap();
        }

        // Admit every wide immediate sibling, then exhaust the shared budget
        // inside the first subtree before Documents is visited recursively.
        let ancestor = scan(&root, false, 100, 28);
        let documents_shell = child(child(&ancestor.root, "liminchen"), "Documents");
        assert_eq!(
            documents_shell.recursive_supported_file_count,
            Some(LowerBound(0))
        );
        assert!(documents_shell.children.is_empty());

        let expanded = expanded_folder(&documents, scan(&documents, false, 100, 100));
        assert!(!expanded.truncated);
        let expanded_folders = &expanded.folders;
        assert_eq!(expanded_folders.len(), 1);
        assert_eq!(expanded_folders[0].path, documents.join("Notes"));
        assert_eq!(
            expanded_folders[0].recursive_supported_file_count,
            Some(Exact(1))
        );
        assert!(expanded_folders[0].children.is_empty());
        let empty = documents.join("Empty");
        assert!(expanded_folders.iter().all(|folder| folder.path != empty));

        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn grafting_a_budget_stopped_folder_fills_its_subtree_and_files() {
        let root = workspace(
            "graft-budget-stopped",
            &[],
            &["a/1.md", "a/2.md", "a/3.md", "b/note.md", "b/inner/deep.md"],
        );
        let early = root.join("a");
        let late = root.join("b");
        let inner = late.join("inner");
        let note = late.join("note.md");
        let deep = inner.join("deep.md");

        // Root (a, b) + a's three files exhaust five entries before b.
        let mut snapshot = scan(&root, false, 100, 5);
        let shell = find_folder(&snapshot.root, &late).expect("later folder stays visible");
        assert!(shell.scan_incomplete());
        assert!(shell.children.is_empty());
        assert!(snapshot.sidebar_files.files_for(&late).is_empty());
        assert_eq!(deepest_folder(&snapshot.root, &inner).unwrap().path, late);

        let scanned = build_workspace(&late, false).unwrap();
        assert!(graft_folder(&mut snapshot.root, &late, scanned.root));
        snapshot
            .sidebar_files
            .replace_subtree(&late, scanned.sidebar_files);

        let grafted = find_folder(&snapshot.root, &late).unwrap();
        assert!(!grafted.scan_incomplete());
        assert_eq!(grafted.name, "b");
        assert_eq!(find_folder(&snapshot.root, &inner).unwrap().path, inner);
        assert_eq!(snapshot.sidebar_files.files_for(&late), [note]);
        assert_eq!(snapshot.sidebar_files.files_for(&inner), [deep]);
        assert_eq!(snapshot.sidebar_files.files_for(&early).len(), 3);
        let shell = grafted.clone();
        assert!(!graft_folder(
            &mut snapshot.root,
            &root.join("missing"),
            shell
        ));

        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn exhausted_global_budget_keeps_every_root_child_and_a_complete_listing() {
        let root = test_dir("listing-complete");
        for i in 0..6 {
            let dir = root.join(format!("d{i}"));
            std::fs::create_dir_all(&dir).unwrap();
            for j in 0..3 {
                std::fs::write(dir.join(format!("f{j}.md")), "# F\n").unwrap();
            }
        }
        let snapshot = scan(&root, false, 5_000, 8);
        assert!(snapshot.truncated, "global budget must run out");
        assert_eq!(snapshot.root.children.len(), 6);
        assert!(
            !snapshot.listing_truncated,
            "root's direct listing was complete"
        );
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn oversized_root_listing_is_flagged() {
        let root = test_dir("listing-cut");
        for i in 0..6 {
            std::fs::create_dir_all(root.join(format!("d{i}"))).unwrap();
        }
        let snapshot = scan(&root, false, 5_000, 3);
        assert!(snapshot.listing_truncated);
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn file_cap_flags_listing_only_when_a_file_is_actually_left_out() {
        let exact = workspace("cap-exact", &[], &["f0.md", "f1.md", "f2.md"]);
        let snapshot = scan(&exact, false, 3, 10_000);
        assert!(
            !snapshot.listing_truncated,
            "exactly at the cap, none left out"
        );
        std::fs::write(exact.join("f3.md"), "# F\n").unwrap();
        let over = scan(&exact, false, 3, 10_000);
        assert!(over.listing_truncated);
        std::fs::remove_dir_all(exact).unwrap();
    }
}
