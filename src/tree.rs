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
    /// Folders whose own entries the scan did not read, or not all of.
    pub unlisted: HashSet<PathBuf>,
}

impl WorkspaceSnapshot {
    /// What is known of `root` before it is scanned: nothing.
    pub fn unread(root: &Path) -> Self {
        let mut node = empty_root(root);
        node.recursive_supported_file_count = Some(RecursiveFileCount::LowerBound(0));
        Self {
            root: node,
            files: Vec::new(),
            sidebar_files: SidebarFileIndex::default(),
            truncated: false,
            listing_truncated: false,
            unlisted: HashSet::from([root.to_path_buf()]),
        }
    }

    /// Puts a scan of its own in place of `folder`, where this one stopped.
    pub fn graft(&mut self, folder: &Path, scanned: WorkspaceSnapshot) {
        if !graft_folder(&mut self.root, folder, scanned.root) {
            return;
        }
        self.sidebar_files
            .replace_subtree(folder, scanned.sidebar_files);
        self.files.retain(|file| !file.starts_with(folder));
        self.files.extend(scanned.files);
        self.files.sort();
        self.unlisted.retain(|path| !path.starts_with(folder));
        self.unlisted.extend(scanned.unlisted);
    }
}

/// Immutable, already-grouped sidebar file paths produced with the background
/// workspace snapshot. Keeping the map private forces render/navigation code
/// through parent-local lookup instead of re-grouping every frame.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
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

    /// Every folder that has files, with them.
    pub fn folders(&self) -> impl Iterator<Item = (&Path, &[PathBuf])> {
        self.by_parent
            .iter()
            .map(|(parent, files)| (parent.as_path(), files.as_slice()))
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
    load_expanded_folder_with_limits(
        folder,
        show_hidden,
        WORKSPACE_TREE_MAX_DEPTH,
        WORKSPACE_FILE_INDEX_MAX_DEPTH,
        WORKSPACE_MAX_FILES,
        WORKSPACE_MAX_ENTRIES,
    )
}

fn load_expanded_folder_with_limits(
    folder: &Path,
    show_hidden: bool,
    tree_max_depth: usize,
    file_index_max_depth: usize,
    max_files: usize,
    max_entries: usize,
) -> Result<ExpandedFolderSnapshot, String> {
    let snapshot = build_workspace_with_limits(
        folder,
        show_hidden,
        tree_max_depth,
        file_index_max_depth,
        max_files,
        max_entries,
    )?;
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
    Ok(ExpandedFolderSnapshot {
        folders,
        files,
        recursive_supported_file_count,
        truncated: snapshot.truncated,
        listing_truncated: snapshot.listing_truncated,
    })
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
    parent.children.insert(
        at,
        Node {
            path: folder.to_path_buf(),
            name,
            is_dir: true,
            children: Vec::new(),
            recursive_supported_file_count: Some(RecursiveFileCount::Exact(0)),
        },
    );
    true
}

impl Node {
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
    let name = root
        .file_name()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| root.to_string_lossy().into_owned());
    Node {
        path: root.to_path_buf(),
        name,
        is_dir: true,
        children: Vec::new(),
        recursive_supported_file_count: None,
    }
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
    let mut files = Vec::new();
    let mut sidebar_files = Vec::new();
    let mut budget = ScanBudget {
        examined_entries: 0,
        supported_files: 0,
        max_entries,
        max_files,
        exhausted: false,
        truncated: false,
        listing_truncated: false,
        unlisted: HashSet::new(),
    };
    fill_bounded(
        &mut root_node,
        0,
        tree_max_depth,
        file_index_max_depth,
        show_hidden,
        &mut budget,
        &mut files,
        &mut sidebar_files,
    )?;
    // Exact-empty subtrees are safe to remove even when an unrelated branch
    // exhausted the global budget. Unknown lower bounds and unreadable folders
    // remain visible so interrupted discovery is never presented as empty.
    prune(&mut root_node);
    files.sort();
    let sidebar_files = SidebarFileIndex::from_paths(sidebar_files);
    Ok(WorkspaceSnapshot {
        root: root_node,
        files,
        sidebar_files,
        truncated: budget.truncated,
        listing_truncated: budget.listing_truncated,
        unlisted: budget.unlisted,
    })
}

struct ScanBudget {
    examined_entries: usize,
    supported_files: usize,
    max_entries: usize,
    max_files: usize,
    /// Hard global entry/file budget exhausted. Unlike a depth or read
    /// interruption, this stops later sibling walks too.
    exhausted: bool,
    truncated: bool,
    /// Set only while reading the scan root's own entries (depth 0).
    listing_truncated: bool,
    unlisted: HashSet<PathBuf>,
}

fn fill_bounded(
    node: &mut Node,
    depth: usize,
    tree_max_depth: usize,
    file_index_max_depth: usize,
    show_hidden: bool,
    budget: &mut ScanBudget,
    indexed_files: &mut Vec<PathBuf>,
    sidebar_files: &mut Vec<PathBuf>,
) -> Result<(), String> {
    if depth >= tree_max_depth {
        node.recursive_supported_file_count = Some(RecursiveFileCount::LowerBound(0));
        budget.truncated = true;
        budget.unlisted.insert(node.path.clone());
        return Ok(());
    }
    if budget.exhausted {
        node.recursive_supported_file_count = Some(RecursiveFileCount::LowerBound(0));
        budget.unlisted.insert(node.path.clone());
        return Ok(());
    }
    let rd = match std::fs::read_dir(&node.path) {
        Ok(rd) => rd,
        Err(error) if depth == 0 => return Err(error.to_string()),
        Err(_) => {
            node.recursive_supported_file_count = Some(RecursiveFileCount::Unavailable);
            budget.unlisted.insert(node.path.clone());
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
        if budget.examined_entries >= budget.max_entries {
            budget.exhausted = true;
            budget.truncated = true;
            subtree_incomplete = true;
            budget.listing_truncated |= depth == 0;
            budget.unlisted.insert(node.path.clone());
            break;
        }
        budget.examined_entries += 1;
        let e = match entry {
            Ok(entry) => entry,
            Err(_) => {
                budget.truncated = true;
                subtree_incomplete = true;
                budget.listing_truncated |= depth == 0;
                budget.unlisted.insert(node.path.clone());
                continue;
            }
        };
        let name = e.file_name().to_string_lossy().into_owned();
        if is_skipped(&name) {
            continue;
        }
        // Other dot-entries gated on the toggle.
        if !show_hidden && name.starts_with('.') {
            continue;
        }
        let path = e.path();
        entries.push(ScanEntry {
            is_dir: is_dir(&e),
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
            dirs.push(Node {
                path: entry.path,
                name: entry.name,
                is_dir: true,
                children: Vec::new(),
                recursive_supported_file_count: None,
            });
        } else if is_markdown_path(&entry.path) {
            if budget.supported_files >= budget.max_files {
                budget.exhausted = true;
                budget.truncated = true;
                subtree_incomplete = true;
                budget.listing_truncated |= depth == 0;
                budget.unlisted.insert(node.path.clone());
                break;
            }
            budget.supported_files += 1;
            local_supported_files += 1;
            sidebar_files.push(entry.path.clone());
            if depth < file_index_max_depth {
                indexed_files.push(entry.path.clone());
            }
            if budget.supported_files >= budget.max_files {
                // The cap is full but nothing was left out yet: keep the
                // budget closed without claiming this listing is cut. A
                // further file hits the check above and flags it.
                budget.exhausted = true;
                budget.truncated = true;
                subtree_incomplete = true;
            }
        }
    }

    // Discover all immediate siblings before descending. This prevents one
    // early subtree from making later top-level folders disappear entirely.
    for child in &mut dirs {
        fill_bounded(
            child,
            depth + 1,
            tree_max_depth,
            file_index_max_depth,
            show_hidden,
            budget,
            indexed_files,
            sidebar_files,
        )?;
        let child_count = child
            .recursive_supported_file_count
            .unwrap_or(RecursiveFileCount::LowerBound(0));
        if !child_count.is_exact() {
            subtree_incomplete = true;
        }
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

/// Whether `entry` is a folder, or a link to one. The listing itself tells
/// for all but links, so a slow disk is not asked again for every file.
fn is_dir(entry: &std::fs::DirEntry) -> bool {
    match entry.file_type() {
        Ok(kind) if !kind.is_symlink() => kind.is_dir(),
        _ => entry.path().is_dir(),
    }
}

/// Massive build and version control caches, which no scan enters.
pub fn is_skipped(name: &str) -> bool {
    matches!(name, "node_modules" | "target" | ".git")
}

/// The folders a workspace scan of `root` reads, `root` included. Blocking,
/// within the scan's own limits.
pub fn scanned_folders(root: &Path, show_hidden: bool) -> Vec<PathBuf> {
    let mut folders = vec![root.to_path_buf()];
    let mut entries = 0;
    let (mut at, mut level_end) = (0, 1);
    for _ in 1..WORKSPACE_TREE_MAX_DEPTH {
        while at < level_end {
            for entry in std::fs::read_dir(&folders[at])
                .into_iter()
                .flatten()
                .flatten()
            {
                entries += 1;
                if entries > WORKSPACE_MAX_ENTRIES {
                    return folders;
                }
                let name = entry.file_name();
                let name = name.to_string_lossy();
                if is_skipped(&name) || (!show_hidden && name.starts_with('.')) {
                    continue;
                }
                if is_dir(&entry) {
                    folders.push(entry.path());
                }
            }
            at += 1;
        }
        level_end = folders.len();
    }
    folders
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

/// Flatten tree into visible rows respecting `expanded` set. Root not shown.
pub fn flatten<'a>(root: &'a Node, expanded: &HashSet<PathBuf>) -> Vec<Row<'a>> {
    let mut out = Vec::new();
    for child in &root.children {
        push(child, 0, expanded, &mut out);
    }
    out
}

fn push<'a>(node: &'a Node, depth: usize, expanded: &HashSet<PathBuf>, out: &mut Vec<Row<'a>>) {
    out.push(Row {
        node: RowNode::Retained(node),
        depth,
    });
    if node.is_dir && expanded.contains(&node.path) {
        for c in &node.children {
            push(c, depth + 1, expanded, out);
        }
    }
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
    let a_name = a
        .file_name()
        .map(|name| name.to_string_lossy())
        .unwrap_or_else(|| a.as_os_str().to_string_lossy());
    let b_name = b
        .file_name()
        .map(|name| name.to_string_lossy())
        .unwrap_or_else(|| b.as_os_str().to_string_lossy());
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
            Self::IndexedFile(path) => path
                .file_name()
                .map(|name| name.to_string_lossy())
                .unwrap_or_else(|| path.as_os_str().to_string_lossy()),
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
    use super::*;

    #[test]
    fn an_empty_folder_made_in_the_app_joins_its_parent_in_scan_order() {
        let folder = |path: &str, children: Vec<Node>| Node {
            path: PathBuf::from(path),
            name: Path::new(path)
                .file_name()
                .unwrap()
                .to_string_lossy()
                .into_owned(),
            is_dir: true,
            children,
            recursive_supported_file_count: Some(RecursiveFileCount::Exact(1)),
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

    #[test]
    fn workspace_snapshot_builds_tree_and_file_index_in_one_bounded_pass() {
        let root = test_dir("snapshot");
        std::fs::create_dir_all(root.join("docs")).unwrap();
        std::fs::create_dir_all(root.join("target")).unwrap();
        std::fs::create_dir_all(root.join(".hidden")).unwrap();
        std::fs::write(root.join("readme.md"), "# Root\n").unwrap();
        std::fs::write(root.join("docs/guide.md"), "# Guide\n").unwrap();
        std::fs::write(root.join("target/generated.md"), "# Generated\n").unwrap();
        std::fs::write(root.join(".hidden/secret.md"), "# Secret\n").unwrap();

        let snapshot = build_workspace(&root, false).unwrap();

        assert!(!snapshot.truncated);
        assert_eq!(snapshot.files.len(), 2);
        assert!(snapshot.files.contains(&root.join("readme.md")));
        assert!(snapshot.files.contains(&root.join("docs/guide.md")));
        assert_eq!(snapshot.root.children.len(), 1);
        assert!(snapshot
            .root
            .children
            .iter()
            .any(|node| node.name == "docs"));
        assert!(snapshot.root.children.iter().all(|node| node.is_dir));
        assert_eq!(
            snapshot.root.recursive_supported_file_count,
            Some(RecursiveFileCount::Exact(2))
        );
        assert_eq!(
            snapshot
                .root
                .children
                .iter()
                .find(|node| node.name == "docs")
                .and_then(|node| node.recursive_supported_file_count),
            Some(RecursiveFileCount::Exact(1))
        );

        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn expanded_folder_load_is_shallow_hidden_aware_and_bounded() {
        let root = test_dir("immediate");
        std::fs::create_dir_all(root.join("nested")).unwrap();
        std::fs::write(root.join("b.md"), "# B\n").unwrap();
        std::fs::write(root.join("a.md"), "# A\n").unwrap();
        std::fs::write(root.join(".secret.md"), "# Secret\n").unwrap();
        std::fs::write(root.join("ignored.txt"), "nope\n").unwrap();
        std::fs::write(root.join("nested/deep.md"), "# Deep\n").unwrap();

        let visible = load_expanded_folder_with_limits(&root, false, 12, 8, 10, 10).unwrap();
        assert_eq!(visible.files, vec![root.join("a.md"), root.join("b.md")]);
        let visible_folders = &visible.folders;
        assert_eq!(visible_folders.len(), 1);
        assert!(visible_folders[0].children.is_empty());
        assert_eq!(
            visible_folders[0].recursive_supported_file_count,
            Some(RecursiveFileCount::Exact(1))
        );
        assert!(!visible.truncated);

        let hidden = load_expanded_folder_with_limits(&root, true, 12, 8, 10, 10).unwrap();
        assert_eq!(hidden.files.len(), 3);
        assert!(hidden.files.contains(&root.join(".secret.md")));
        assert!(!hidden.files.contains(&root.join("nested/deep.md")));

        let bounded = load_expanded_folder_with_limits(&root, true, 12, 8, 1, 10).unwrap();
        assert_eq!(bounded.files.len(), 1);
        assert!(bounded.truncated);

        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn sidebar_rows_splice_indexed_files_under_only_visible_parents() {
        let root = test_dir("sidebar-rows");
        std::fs::create_dir_all(root.join("docs")).unwrap();
        std::fs::create_dir_all(root.join(".hidden")).unwrap();
        std::fs::write(root.join("b.md"), "# B\n").unwrap();
        std::fs::write(root.join("a.md"), "# A\n").unwrap();
        std::fs::write(root.join(".secret.md"), "# Secret\n").unwrap();
        std::fs::write(root.join("docs/nested.md"), "# Nested\n").unwrap();
        std::fs::write(root.join(".hidden/inside.md"), "# Inside\n").unwrap();

        let visible = build_workspace(&root, false).unwrap();
        assert!(visible.root.children.iter().all(|node| node.is_dir));
        let collapsed = flatten_with_files(
            &visible.root,
            &visible.sidebar_files,
            &HashSet::from([root.clone()]),
        );
        assert_eq!(
            collapsed
                .iter()
                .map(|row| row.node.name().into_owned())
                .collect::<Vec<_>>(),
            vec!["docs", "a.md", "b.md"]
        );
        assert!(!collapsed
            .iter()
            .any(|row| row.node.path() == root.join("docs/nested.md")));

        let expanded = flatten_with_files(
            &visible.root,
            &visible.sidebar_files,
            &HashSet::from([root.clone(), root.join("docs")]),
        );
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
        let shown_rows = flatten_with_files(
            &shown.root,
            &shown.sidebar_files,
            &HashSet::from([root.clone()]),
        );
        assert!(shown_rows
            .iter()
            .any(|row| row.node.path() == root.join(".hidden")));
        assert!(shown_rows
            .iter()
            .any(|row| row.node.path() == root.join(".secret.md")));

        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn sidebar_paths_keep_tree_depth_without_broadening_file_finder_depth() {
        let root = test_dir("sidebar-depth");
        let deep_folder = root.join("one/two");
        let deep_file = deep_folder.join("deep.md");
        std::fs::create_dir_all(&deep_folder).unwrap();
        std::fs::write(&deep_file, "# Deep\n").unwrap();

        let snapshot = build_workspace_with_limits(&root, false, 4, 2, 100, 100).unwrap();
        assert!(!snapshot.files.contains(&deep_file));
        assert!(snapshot.sidebar_files.contains(&deep_file));
        assert!(snapshot.root.children.iter().all(|node| node.is_dir));

        let rows = flatten_with_files(
            &snapshot.root,
            &snapshot.sidebar_files,
            &HashSet::from([root.clone(), root.join("one"), deep_folder.clone()]),
        );
        assert!(rows.iter().any(|row| row.node.path() == deep_file));

        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn sidebar_flatten_reuses_pre_grouped_sorted_parent_slices() {
        let root = test_dir("sidebar-pre-grouped");
        std::fs::create_dir_all(&root).unwrap();
        std::fs::write(root.join("z.md"), "# Z\n").unwrap();
        std::fs::write(root.join("a.md"), "# A\n").unwrap();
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
            let rows = flatten_with_files(
                &snapshot.root,
                &snapshot.sidebar_files,
                &HashSet::from([root.clone()]),
            );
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
        let root = test_dir("entry-cap");
        std::fs::create_dir_all(&root).unwrap();
        std::fs::write(root.join("one.bin"), "").unwrap();
        std::fs::write(root.join("two.bin"), "").unwrap();

        let snapshot = build_workspace_with_limits(&root, false, 12, 8, 5_000, 1).unwrap();

        assert!(snapshot.truncated);
        assert!(snapshot.files.is_empty());
        assert_eq!(
            snapshot.root.recursive_supported_file_count,
            Some(RecursiveFileCount::LowerBound(0))
        );
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn workspace_snapshot_marks_the_exact_file_cap_incomplete() {
        let root = test_dir("file-cap");
        std::fs::create_dir_all(&root).unwrap();
        std::fs::write(root.join("one.md"), "# One\n").unwrap();

        let snapshot = build_workspace_with_limits(&root, false, 12, 8, 1, 10).unwrap();

        assert!(snapshot.truncated);
        assert_eq!(
            snapshot.root.recursive_supported_file_count,
            Some(RecursiveFileCount::LowerBound(1))
        );
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn workspace_snapshot_marks_only_interrupted_subtrees_as_lower_bounds() {
        let root = test_dir("subtree-cap");
        std::fs::create_dir_all(root.join("a-exact")).unwrap();
        std::fs::create_dir_all(root.join("b-interrupted")).unwrap();
        std::fs::write(root.join("a-exact/one.md"), "# One\n").unwrap();
        std::fs::write(root.join("b-interrupted/two.md"), "# Two\n").unwrap();
        std::fs::write(root.join("b-interrupted/three.md"), "# Three\n").unwrap();

        let snapshot = build_workspace_with_limits(&root, false, 12, 8, 2, 20).unwrap();
        let exact = snapshot
            .root
            .children
            .iter()
            .find(|node| node.name == "a-exact")
            .unwrap();
        let interrupted = snapshot
            .root
            .children
            .iter()
            .find(|node| node.name == "b-interrupted")
            .unwrap();
        assert_eq!(
            exact.recursive_supported_file_count,
            Some(RecursiveFileCount::Exact(1))
        );
        assert_eq!(
            interrupted.recursive_supported_file_count,
            Some(RecursiveFileCount::LowerBound(1))
        );
        assert_eq!(
            snapshot.root.recursive_supported_file_count,
            Some(RecursiveFileCount::LowerBound(2))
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
        let root = test_dir("hidden-union");
        let documents = root.join("Documents");
        let hidden = root.join(".cache");
        std::fs::create_dir_all(&documents).unwrap();
        std::fs::create_dir_all(&hidden).unwrap();
        std::fs::write(documents.join("visible.md"), "# Visible\n").unwrap();
        for index in 0..12 {
            std::fs::write(hidden.join(format!("cache-{index}.bin")), "").unwrap();
        }
        std::fs::write(hidden.join("hidden.md"), "# Hidden\n").unwrap();

        let hidden_off = build_workspace_with_limits(&root, false, 12, 8, 20, 8).unwrap();
        assert!(hidden_off.files.contains(&documents.join("visible.md")));
        assert!(!hidden_off.files.contains(&hidden.join("hidden.md")));

        let complete_hidden_on = build_workspace(&root, true).unwrap();
        assert!(complete_hidden_on
            .files
            .contains(&documents.join("visible.md")));
        assert!(complete_hidden_on.files.contains(&hidden.join("hidden.md")));

        let hidden_on = build_workspace_with_limits(&root, true, 12, 8, 20, 8).unwrap();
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
        let root = test_dir("truncated-prune");
        let empty = root.join("a-empty");
        let unknown = root.join("b-unknown");
        std::fs::create_dir_all(&empty).unwrap();
        std::fs::create_dir_all(&unknown).unwrap();
        std::fs::write(unknown.join("one.bin"), "").unwrap();
        std::fs::write(unknown.join("two.bin"), "").unwrap();

        let snapshot = build_workspace_with_limits(&root, false, 12, 8, 100, 3).unwrap();

        assert!(snapshot.truncated);
        assert!(snapshot.root.children.iter().all(|node| node.path != empty));
        assert_eq!(
            snapshot
                .root
                .children
                .iter()
                .find(|node| node.path == unknown)
                .and_then(|node| node.recursive_supported_file_count),
            Some(RecursiveFileCount::LowerBound(0))
        );

        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn expanded_folder_recovers_documents_like_children_missed_from_ancestor_scan() {
        let root = test_dir("late-documents");
        let home = root.join("liminchen");
        let early = home.join("a-heavy");
        let documents = home.join("Documents");
        let notes = documents.join("Notes");
        let empty = documents.join("Empty");
        std::fs::create_dir_all(&early).unwrap();
        std::fs::create_dir_all(&notes).unwrap();
        std::fs::create_dir_all(&empty).unwrap();
        for index in 0..24 {
            std::fs::create_dir_all(home.join(format!("a-sibling-{index:02}"))).unwrap();
        }
        std::fs::write(early.join("one.bin"), "").unwrap();
        std::fs::write(early.join("two.bin"), "").unwrap();
        std::fs::write(notes.join("guide.md"), "# Guide\n").unwrap();

        // Admit every wide immediate sibling, then exhaust the shared budget
        // inside the first subtree before Documents is visited recursively.
        let ancestor = build_workspace_with_limits(&root, false, 12, 8, 100, 28).unwrap();
        let home_node = ancestor
            .root
            .children
            .iter()
            .find(|node| node.path == home)
            .unwrap();
        let documents_shell = home_node
            .children
            .iter()
            .find(|node| node.path == documents)
            .unwrap();
        assert_eq!(
            documents_shell.recursive_supported_file_count,
            Some(RecursiveFileCount::LowerBound(0))
        );
        assert!(documents_shell.children.is_empty());

        let expanded =
            load_expanded_folder_with_limits(&documents, false, 12, 8, 100, 100).unwrap();
        assert!(!expanded.truncated);
        let expanded_folders = &expanded.folders;
        assert_eq!(expanded_folders.len(), 1);
        assert_eq!(expanded_folders[0].path, notes);
        assert_eq!(
            expanded_folders[0].recursive_supported_file_count,
            Some(RecursiveFileCount::Exact(1))
        );
        assert!(expanded_folders[0].children.is_empty());
        assert!(expanded_folders.iter().all(|folder| folder.path != empty));

        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn grafting_a_budget_stopped_folder_fills_its_subtree_and_files() {
        let root = test_dir("graft-budget-stopped");
        let early = root.join("a");
        let late = root.join("b");
        let inner = late.join("inner");
        std::fs::create_dir_all(&early).unwrap();
        std::fs::create_dir_all(&inner).unwrap();
        for name in ["1.md", "2.md", "3.md"] {
            std::fs::write(early.join(name), "# Early\n").unwrap();
        }
        let note = late.join("note.md");
        let deep = inner.join("deep.md");
        std::fs::write(&note, "# Note\n").unwrap();
        std::fs::write(&deep, "# Deep\n").unwrap();

        // Root (a, b) + a's three files exhaust five entries before b.
        let mut snapshot = build_workspace_with_limits(&root, false, 12, 8, 100, 5).unwrap();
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
        let snapshot = build_workspace_with_limits(&root, false, 12, 8, 5_000, 8).unwrap();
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
        let snapshot = build_workspace_with_limits(&root, false, 12, 8, 5_000, 3).unwrap();
        assert!(snapshot.listing_truncated);
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn file_cap_flags_listing_only_when_a_file_is_actually_left_out() {
        let exact = test_dir("cap-exact");
        for i in 0..3 {
            std::fs::write(exact.join(format!("f{i}.md")), "# F\n").unwrap_or_else(|_| {
                std::fs::create_dir_all(&exact).unwrap();
                std::fs::write(exact.join(format!("f{i}.md")), "# F\n").unwrap();
            });
        }
        let snapshot = build_workspace_with_limits(&exact, false, 12, 8, 3, 10_000).unwrap();
        assert!(
            !snapshot.listing_truncated,
            "exactly at the cap, none left out"
        );
        std::fs::write(exact.join("f3.md"), "# F\n").unwrap();
        let over = build_workspace_with_limits(&exact, false, 12, 8, 3, 10_000).unwrap();
        assert!(over.listing_truncated);
        std::fs::remove_dir_all(exact).unwrap();
    }
}
