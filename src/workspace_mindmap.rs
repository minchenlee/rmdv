//! Filesystem/workspace adapters for the shared mindmap canvas.
//!
//! This module owns path-based identity and visible-graph construction only.
//! It deliberately does not open files, mutate `App`, or reuse document
//! `BlockId` state.

use crate::mindmap::{self, MNode};
use crate::tree::{Node, RecursiveFileCount};
use iced::Size;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum WorkspaceStatus {
    Empty,
    Error,
    Truncated,
    LoadingFiles,
    BranchTruncated,
    MoreItems,
}

/// Stable, filesystem-scoped canvas identity. These values never enter the
/// document mindmap's `BlockId` sets or preview-panel maps.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum WorkspaceNodeId {
    Root(PathBuf),
    Folder(PathBuf),
    File(PathBuf),
    Status(PathBuf, WorkspaceStatus),
}

impl WorkspaceNodeId {
    /// Return the filesystem path represented by this graph identity.
    pub fn path(&self) -> &Path {
        match self {
            Self::Root(path) | Self::Folder(path) | Self::File(path) | Self::Status(path, _) => {
                path
            }
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WorkspaceNodeKind {
    Root,
    Folder,
    File,
    Empty,
    Error,
    Truncated,
    More,
    Loading,
}

#[derive(Debug, Clone)]
pub enum MaterializedFolder {
    /// A verification result retains only its recursive count/status. The
    /// immediate children/files are intentionally not cached until this
    /// folder is explicitly expanded and owns a branch materialization.
    Verified {
        recursive_supported_file_count: RecursiveFileCount,
        truncated: bool,
    },
    Loaded {
        folders: Arc<Vec<Node>>,
        files: Arc<Vec<PathBuf>>,
        recursive_supported_file_count: RecursiveFileCount,
        truncated: bool,
        /// How many direct children (folders first, then files) are shown.
        shown: usize,
    },
    Error(String),
}

impl MaterializedFolder {
    /// The folder's recursive file count as this result knows it.
    pub fn recursive_count(&self) -> RecursiveFileCount {
        match self {
            Self::Verified {
                recursive_supported_file_count,
                ..
            }
            | Self::Loaded {
                recursive_supported_file_count,
                ..
            } => *recursive_supported_file_count,
            // A branch-local verification that cannot read its folder is still a
            // visible folder with an unavailable count. Do not let the retained
            // LowerBound(0) shell continue to masquerade as "scan limit reached".
            Self::Error(_) => RecursiveFileCount::Unavailable,
        }
    }
}

#[derive(Debug, Clone)]
pub struct WorkspaceNode {
    pub id: WorkspaceNodeId,
    pub kind: WorkspaceNodeKind,
    pub path: Option<PathBuf>,
    pub visible_children: usize,
    pub has_hidden_children: bool,
}

/// A visible, laid-out adapter graph plus domain metadata for app actions.
#[derive(Clone)]
pub struct WorkspaceGraph {
    pub nodes: Arc<Vec<MNode<WorkspaceNodeId>>>,
    pub content_size: Size,
    root: WorkspaceNodeId,
    by_id: HashMap<WorkspaceNodeId, WorkspaceNode>,
}

impl WorkspaceGraph {
    pub fn root_id(&self) -> WorkspaceNodeId {
        self.root.clone()
    }

    pub fn node(&self, id: &WorkspaceNodeId) -> Option<&WorkspaceNode> {
        self.by_id.get(id)
    }

    pub fn index_of(&self, id: &WorkspaceNodeId) -> Option<usize> {
        self.nodes
            .iter()
            .position(|node| node.id.as_ref() == Some(id))
    }

    /// Index of the node that lists node `idx` among its children.
    fn parent_index(&self, idx: usize) -> Option<usize> {
        self.nodes
            .iter()
            .position(|node| node.children.contains(&idx))
    }

    pub fn parent(&self, id: &WorkspaceNodeId) -> Option<WorkspaceNodeId> {
        let parent = self.parent_index(self.index_of(id)?)?;
        self.nodes[parent].id.clone()
    }

    /// Find the closest visible folder/root ancestor for a path that was
    /// removed from the accepted graph (for example, an unknown shell that a
    /// bounded retry proved exactly empty). The graph, rather than the source
    /// tree, is authoritative here: omitted exact-empty ancestors are skipped
    /// and the workspace root is returned only when it is the first visible
    /// ancestor.
    pub fn nearest_visible_ancestor(&self, path: &Path) -> Option<WorkspaceNodeId> {
        let root_path = self.node(&self.root)?.path.as_deref()?;
        let mut ancestor = path.parent();
        while let Some(candidate) = ancestor {
            if !candidate.starts_with(root_path) {
                break;
            }
            let id = if candidate == root_path {
                self.root.clone()
            } else {
                WorkspaceNodeId::Folder(candidate.to_path_buf())
            };
            if self.node(&id).is_some() {
                return Some(id);
            }
            if candidate == root_path {
                break;
            }
            ancestor = candidate.parent();
        }
        None
    }

    pub fn first_child(&self, id: &WorkspaceNodeId) -> Option<WorkspaceNodeId> {
        let child = *self.nodes[self.index_of(id)?].children.first()?;
        self.nodes.get(child)?.id.clone()
    }

    pub fn sibling(&self, id: &WorkspaceNodeId, delta: isize) -> Option<WorkspaceNodeId> {
        let idx = self.index_of(id)?;
        let siblings = &self.nodes[self.parent_index(idx)?].children;
        let pos = siblings.iter().position(|&child| child == idx)?;
        let sibling = *siblings.get(pos.checked_add_signed(delta)?)?;
        self.nodes.get(sibling)?.id.clone()
    }
}

/// Builds the visible graph from the retained tree and the navigator's
/// expansion and branch-load state.
struct Builder<'a> {
    nodes: Vec<MNode<WorkspaceNodeId>>,
    by_id: HashMap<WorkspaceNodeId, WorkspaceNode>,
    expanded: &'a HashSet<PathBuf>,
    materialized: &'a HashMap<PathBuf, MaterializedFolder>,
    pending: &'a HashSet<PathBuf>,
    hidden_unverified: &'a HashSet<PathBuf>,
}

impl Builder<'_> {
    /// Add a node under `parent` (the root has none) and return its index.
    /// Its kind and path follow from its identity.
    fn push(
        &mut self,
        parent: Option<usize>,
        id: WorkspaceNodeId,
        full_label: String,
        level: u8,
        has_hidden_children: bool,
    ) -> usize {
        let (kind, path) = match &id {
            WorkspaceNodeId::Root(path) => (WorkspaceNodeKind::Root, Some(path.clone())),
            WorkspaceNodeId::Folder(path) => (WorkspaceNodeKind::Folder, Some(path.clone())),
            WorkspaceNodeId::File(path) => (WorkspaceNodeKind::File, Some(path.clone())),
            WorkspaceNodeId::Status(_, status) => {
                let kind = match status {
                    WorkspaceStatus::Empty => WorkspaceNodeKind::Empty,
                    WorkspaceStatus::Error => WorkspaceNodeKind::Error,
                    WorkspaceStatus::Truncated | WorkspaceStatus::BranchTruncated => {
                        WorkspaceNodeKind::Truncated
                    }
                    WorkspaceStatus::LoadingFiles => WorkspaceNodeKind::Loading,
                    WorkspaceStatus::MoreItems => WorkspaceNodeKind::More,
                };
                (kind, None)
            }
        };
        let idx = self.nodes.len();
        let mut node = MNode::new(id.clone(), full_label, level);
        node.has_hidden_children = has_hidden_children;
        self.nodes.push(node);
        self.by_id.insert(
            id.clone(),
            WorkspaceNode {
                id,
                kind,
                path,
                visible_children: 0,
                has_hidden_children,
            },
        );
        if let Some(parent) = parent {
            self.nodes[parent].children.push(idx);
            let parent_id = self.nodes[parent].id.as_ref();
            if let Some(info) = parent_id.and_then(|id| self.by_id.get_mut(id)) {
                info.visible_children += 1;
            }
        }
        idx
    }

    /// Add a status row for `folder` under `parent`.
    fn push_status(
        &mut self,
        parent: usize,
        folder: &Path,
        status: WorkspaceStatus,
        detail: Option<&str>,
        level: u8,
    ) {
        let id = WorkspaceNodeId::Status(folder.to_path_buf(), status);
        self.push(Some(parent), id, status_label(status, detail), level, false);
    }

    /// Add the root or a folder and, when it is expanded, what it shows:
    /// its folders, then the files and status rows of its branch load.
    fn push_folder(
        &mut self,
        parent: Option<usize>,
        id: WorkspaceNodeId,
        node: &Node,
        level: u8,
    ) -> usize {
        let is_expanded = self.expanded.contains(&node.path);
        let idx = self.push(
            parent,
            id,
            workspace_folder_label(node, is_expanded, self.materialized),
            level,
            has_discoverable_children(node) && !is_expanded,
        );
        if is_expanded {
            let child_level = level.saturating_add(1);
            for child in visible_folder_children(node, self.materialized) {
                // Production snapshots retain folders only, but test/fallback
                // snapshots may still carry a file child. `should_show_folder`
                // ignores it rather than manufacturing a folder identity or
                // panicking while a user expands that branch.
                if should_show_folder(child, self.materialized)
                    && !self.hidden_unverified.contains(&child.path)
                {
                    let id = WorkspaceNodeId::Folder(child.path.clone());
                    self.push_folder(Some(idx), id, child, child_level);
                }
            }
            self.push_materialized_children(idx, &node.path, child_level);
        }
        idx
    }

    fn push_materialized_children(&mut self, parent: usize, folder: &Path, level: u8) {
        match self.materialized.get(folder) {
            Some(MaterializedFolder::Loaded {
                files, truncated, ..
            }) => {
                let (_, shown_files, left) = page_split(folder, self.materialized);
                for path in files.iter().take(shown_files) {
                    let label = path
                        .file_name()
                        .map(|name| name.to_string_lossy().into_owned())
                        .unwrap_or_else(|| path.to_string_lossy().into_owned());
                    let id = WorkspaceNodeId::File(path.clone());
                    self.push(Some(parent), id, label, level, false);
                }
                if left > 0 {
                    let left = left.to_string();
                    self.push_status(
                        parent,
                        folder,
                        WorkspaceStatus::MoreItems,
                        Some(&left),
                        level,
                    );
                }
                if *truncated {
                    self.push_status(
                        parent,
                        folder,
                        WorkspaceStatus::BranchTruncated,
                        None,
                        level,
                    );
                }
            }
            Some(MaterializedFolder::Error(error)) => {
                self.push_status(parent, folder, WorkspaceStatus::Error, Some(error), level);
            }
            // Verification intentionally retains only count/status. The branch
            // loader owns child/file materialization after explicit expansion.
            Some(MaterializedFolder::Verified { .. }) => {}
            None if self.pending.contains(folder) => {
                self.push_status(parent, folder, WorkspaceStatus::LoadingFiles, None, level);
            }
            None => {}
        }
    }
}

/// The label of a status row. `detail` is the error text, or how many items
/// a "More…" row has left.
fn status_label(status: WorkspaceStatus, detail: Option<&str>) -> String {
    match (status, detail) {
        (WorkspaceStatus::Empty, _) => "Empty folder".to_string(),
        (WorkspaceStatus::Error, Some(error)) => format!("⚠ {error}"),
        (WorkspaceStatus::Error, None) => "⚠ Couldn't read folder".to_string(),
        (WorkspaceStatus::Truncated, _) => "More files not indexed".to_string(),
        (WorkspaceStatus::LoadingFiles, _) => "Loading files…".to_string(),
        (WorkspaceStatus::BranchTruncated, _) => "More items not indexed".to_string(),
        (WorkspaceStatus::MoreItems, Some(left)) => format!("More… ({left} left)"),
        (WorkspaceStatus::MoreItems, None) => "More…".to_string(),
    }
}

fn has_discoverable_children(node: &Node) -> bool {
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

fn effective_folder_count(
    node: &Node,
    materialized: &HashMap<PathBuf, MaterializedFolder>,
) -> Option<RecursiveFileCount> {
    materialized
        .get(&node.path)
        .map_or(node.recursive_supported_file_count, |folder| {
            Some(folder.recursive_count())
        })
}

fn should_show_folder(node: &Node, materialized: &HashMap<PathBuf, MaterializedFolder>) -> bool {
    node.is_dir
        && !matches!(
            effective_folder_count(node, materialized),
            Some(RecursiveFileCount::Exact(0))
        )
}

fn workspace_folder_label(
    node: &Node,
    expanded: bool,
    materialized: &HashMap<PathBuf, MaterializedFolder>,
) -> String {
    if expanded {
        return node.name.clone();
    }
    match effective_folder_count(node, materialized) {
        Some(RecursiveFileCount::Exact(count)) => {
            let noun = if count == 1 { "file" } else { "files" };
            format!("{} · {count} {noun}", node.name)
        }
        Some(RecursiveFileCount::LowerBound(0)) => {
            format!("{} · scan limit reached", node.name)
        }
        Some(RecursiveFileCount::LowerBound(count)) => {
            format!("{} · {count}+ files", node.name)
        }
        Some(RecursiveFileCount::Unavailable) => {
            format!("{} · count unavailable", node.name)
        }
        None => node.name.clone(),
    }
}

/// Adapt the existing prebuilt workspace tree. The caller owns expansion;
/// folders outside `expanded` remain present but contribute no visible children
/// and advertise their hidden descendants to the shared canvas.
/// Adapt the retained workspace tree without delayed verification hiding.
/// Kept as the compatibility entry point for document/sidebar tests and
/// callers that do not own Full Mindmap verification state.
pub fn from_tree(
    tree_root: &Node,
    expanded: &HashSet<PathBuf>,
    materialized: &HashMap<PathBuf, MaterializedFolder>,
    pending: &HashSet<PathBuf>,
    truncated: bool,
) -> WorkspaceGraph {
    from_tree_with_hidden(
        tree_root,
        expanded,
        materialized,
        pending,
        &HashSet::new(),
        truncated,
    )
}

/// Adapt the retained workspace tree while omitting unresolved LowerBound(0)
/// folders owned by a fixed Full Mindmap verification wave.
pub fn from_tree_with_hidden(
    tree_root: &Node,
    expanded: &HashSet<PathBuf>,
    materialized: &HashMap<PathBuf, MaterializedFolder>,
    pending: &HashSet<PathBuf>,
    hidden_unverified: &HashSet<PathBuf>,
    truncated: bool,
) -> WorkspaceGraph {
    let mut builder = Builder {
        nodes: Vec::new(),
        by_id: HashMap::new(),
        expanded,
        materialized,
        pending,
        hidden_unverified,
    };
    let root = WorkspaceNodeId::Root(tree_root.path.clone());
    let root_idx = builder.push_folder(None, root.clone(), tree_root, 0);
    if expanded.contains(&tree_root.path) {
        if truncated {
            builder.push_status(
                root_idx,
                &tree_root.path,
                WorkspaceStatus::Truncated,
                None,
                1,
            );
        }
        if builder.nodes[root_idx].children.is_empty()
            && matches!(
                effective_folder_count(tree_root, materialized),
                Some(RecursiveFileCount::Exact(0))
            )
        {
            builder.push_status(root_idx, &tree_root.path, WorkspaceStatus::Empty, None, 1);
        }
    }
    let content_size = mindmap::lay_out(&mut builder.nodes);
    WorkspaceGraph {
        nodes: Arc::new(builder.nodes),
        content_size,
        root,
        by_id: builder.by_id,
    }
}

fn visible_folder_children<'a>(
    node: &'a Node,
    materialized: &'a HashMap<PathBuf, MaterializedFolder>,
) -> &'a [Node] {
    match materialized.get(&node.path) {
        Some(MaterializedFolder::Loaded { folders, .. }) => {
            &folders[..page_split(&node.path, materialized).0]
        }
        _ => &node.children,
    }
}

/// Split a loaded folder's direct children into the page that is shown:
/// `(folders shown, files shown, children left)`. Folders come first, then
/// files. Folders left behind that would not render (exact-empty) are not
/// counted.
fn page_split(
    folder: &Path,
    materialized: &HashMap<PathBuf, MaterializedFolder>,
) -> (usize, usize, usize) {
    let Some(MaterializedFolder::Loaded {
        folders,
        files,
        shown,
        ..
    }) = materialized.get(folder)
    else {
        return (0, 0, 0);
    };
    let shown = (*shown).min(folders.len() + files.len());
    let shown_folders = shown.min(folders.len());
    let shown_files = shown - shown_folders;
    let left_folders = folders[shown_folders..]
        .iter()
        .filter(|node| should_show_folder(node, materialized))
        .count();
    (
        shown_folders,
        shown_files,
        left_folders + files.len() - shown_files,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn node(path: &str, is_dir: bool, children: Vec<Node>) -> Node {
        let path = PathBuf::from(path);
        let count = children
            .iter()
            .map(|child| match child.recursive_supported_file_count {
                Some(RecursiveFileCount::Exact(count)) => count,
                _ if !child.is_dir => 1,
                _ => 0,
            })
            .sum();
        Node {
            name: path
                .file_name()
                .map(|name| name.to_string_lossy().into_owned())
                .unwrap_or_else(|| path.to_string_lossy().into_owned()),
            path,
            is_dir,
            children,
            recursive_supported_file_count: is_dir.then_some(RecursiveFileCount::Exact(count)),
        }
    }

    fn test_graph(root: &Node, expanded: &HashSet<PathBuf>, truncated: bool) -> WorkspaceGraph {
        fn collect(node: &Node, out: &mut HashMap<PathBuf, MaterializedFolder>) {
            if !node.is_dir {
                return;
            }
            let files = node
                .children
                .iter()
                .filter(|child| !child.is_dir)
                .map(|child| child.path.clone())
                .collect::<Vec<_>>();
            out.insert(
                node.path.clone(),
                MaterializedFolder::Loaded {
                    folders: Arc::new(
                        node.children
                            .iter()
                            .filter(|child| child.is_dir)
                            .map(skeleton)
                            .collect(),
                    ),
                    files: Arc::new(files),
                    recursive_supported_file_count: node
                        .recursive_supported_file_count
                        .unwrap_or(RecursiveFileCount::Unavailable),
                    truncated: false,
                    shown: crate::tree::DIRECT_PAGE,
                },
            );
            for child in node.children.iter().filter(|child| child.is_dir) {
                collect(child, out);
            }
        }

        fn skeleton(node: &Node) -> Node {
            Node {
                path: node.path.clone(),
                name: node.name.clone(),
                is_dir: node.is_dir,
                children: node
                    .children
                    .iter()
                    .filter(|child| child.is_dir)
                    .map(skeleton)
                    .collect(),
                recursive_supported_file_count: node.recursive_supported_file_count,
            }
        }

        let mut materialized = HashMap::new();
        collect(root, &mut materialized);
        from_tree(
            &skeleton(root),
            expanded,
            &materialized,
            &HashSet::new(),
            truncated,
        )
    }

    #[test]
    fn expanded_workspace_root_uses_plain_label() {
        let mut root = node(
            "/vault",
            true,
            vec![node("/vault/readme.md", false, vec![])],
        );
        root.recursive_supported_file_count = Some(RecursiveFileCount::LowerBound(5_000));
        let graph = test_graph(&root, &HashSet::from([PathBuf::from("/vault")]), true);
        let label = graph
            .index_of(&graph.root_id())
            .and_then(|index| graph.nodes.get(index))
            .map(|node| node.full_label.as_str());
        assert_eq!(label, Some("vault"));
    }

    #[test]
    fn collapsed_folders_render_exact_lower_bound_limit_and_unavailable_counts() {
        let mut exact = node("/vault/exact", true, vec![]);
        exact.recursive_supported_file_count = Some(RecursiveFileCount::Exact(1));
        let mut lower = node("/vault/lower", true, vec![]);
        lower.recursive_supported_file_count = Some(RecursiveFileCount::LowerBound(12));
        let mut limit = node("/vault/limit", true, vec![]);
        limit.recursive_supported_file_count = Some(RecursiveFileCount::LowerBound(0));
        let mut unavailable = node("/vault/unavailable", true, vec![]);
        unavailable.recursive_supported_file_count = Some(RecursiveFileCount::Unavailable);
        let root = node("/vault", true, vec![exact, lower, limit, unavailable]);

        let graph = test_graph(&root, &HashSet::from([PathBuf::from("/vault")]), true);
        let label = |path: &str| {
            graph
                .index_of(&WorkspaceNodeId::Folder(PathBuf::from(path)))
                .and_then(|index| graph.nodes.get(index))
                .map(|node| node.full_label.clone())
        };
        assert_eq!(label("/vault/exact").as_deref(), Some("exact · 1 file"));
        assert_eq!(label("/vault/lower").as_deref(), Some("lower · 12+ files"));
        assert_eq!(
            label("/vault/limit").as_deref(),
            Some("limit · scan limit reached")
        );
        assert_eq!(
            label("/vault/unavailable").as_deref(),
            Some("unavailable · count unavailable")
        );
    }

    #[test]
    fn expanded_folder_uses_plain_label_after_collapsed_count() {
        let mut folder = node(
            "/vault/notes",
            true,
            vec![node("/vault/notes/guide.md", false, vec![])],
        );
        folder.recursive_supported_file_count = Some(RecursiveFileCount::Exact(1));
        let root = node("/vault", true, vec![folder]);
        let collapsed = test_graph(&root, &HashSet::from([PathBuf::from("/vault")]), false);
        let id = WorkspaceNodeId::Folder(PathBuf::from("/vault/notes"));
        let collapsed_label = collapsed.nodes[collapsed.index_of(&id).unwrap()]
            .full_label
            .clone();
        assert_eq!(collapsed_label, "notes · 1 file");

        let expanded = test_graph(
            &root,
            &HashSet::from([PathBuf::from("/vault"), PathBuf::from("/vault/notes")]),
            false,
        );
        assert_eq!(
            expanded.nodes[expanded.index_of(&id).unwrap()].full_label,
            "notes"
        );
    }

    #[test]
    fn expansion_hides_only_descendants_of_collapsed_folder() {
        let root = node(
            "/vault",
            true,
            vec![
                node(
                    "/vault/src",
                    true,
                    vec![node("/vault/src/app.rs", false, vec![])],
                ),
                node("/vault/readme.md", false, vec![]),
            ],
        );
        let mut expanded = HashSet::from([PathBuf::from("/vault")]);
        let collapsed = test_graph(&root, &expanded, false);
        let src = WorkspaceNodeId::Folder(PathBuf::from("/vault/src"));
        let app = WorkspaceNodeId::File(PathBuf::from("/vault/src/app.rs"));
        assert!(collapsed.node(&src).unwrap().has_hidden_children);
        assert!(collapsed.node(&app).is_none());

        expanded.insert(PathBuf::from("/vault/src"));
        let open = test_graph(&root, &expanded, false);
        assert!(!open.node(&src).unwrap().has_hidden_children);
        assert!(open.node(&app).is_some());
    }

    #[test]
    fn path_identity_survives_unrelated_sibling_insertion() {
        let one = node(
            "/vault",
            true,
            vec![node(
                "/vault/src",
                true,
                vec![node("/vault/src/app.rs", false, vec![])],
            )],
        );
        let two = node(
            "/vault",
            true,
            vec![
                node(
                    "/vault/docs",
                    true,
                    vec![node("/vault/docs/guide.md", false, vec![])],
                ),
                node(
                    "/vault/src",
                    true,
                    vec![node("/vault/src/app.rs", false, vec![])],
                ),
            ],
        );
        let expanded = HashSet::from([PathBuf::from("/vault"), PathBuf::from("/vault/src")]);
        let id = WorkspaceNodeId::File(PathBuf::from("/vault/src/app.rs"));
        assert!(test_graph(&one, &expanded, false).node(&id).is_some());
        assert!(test_graph(&two, &expanded, false).node(&id).is_some());
    }

    #[test]
    fn graph_navigation_follows_parent_child_and_sibling_relationships() {
        let root = node(
            "/vault",
            true,
            vec![
                node("/vault/a.md", false, vec![]),
                node("/vault/b.md", false, vec![]),
            ],
        );
        let graph = test_graph(&root, &HashSet::from([PathBuf::from("/vault")]), false);
        let root_id = graph.root_id();
        let a = WorkspaceNodeId::File(PathBuf::from("/vault/a.md"));
        let b = WorkspaceNodeId::File(PathBuf::from("/vault/b.md"));
        assert_eq!(graph.first_child(&root_id), Some(a.clone()));
        assert_eq!(graph.parent(&a), Some(root_id));
        assert_eq!(graph.sibling(&a, 1), Some(b));
    }

    #[test]
    fn truncated_workspace_has_an_explicit_status_node() {
        let root = node(
            "/vault",
            true,
            vec![node("/vault/readme.md", false, vec![])],
        );
        let graph = test_graph(&root, &HashSet::from([PathBuf::from("/vault")]), true);

        assert!(graph
            .node(&WorkspaceNodeId::Status(
                PathBuf::from("/vault"),
                WorkspaceStatus::Truncated,
            ))
            .is_some());
    }

    #[test]
    fn expanded_folder_shows_stable_loading_then_only_its_accepted_files() {
        let mut folder = node("/vault/notes", true, vec![]);
        folder.recursive_supported_file_count = Some(RecursiveFileCount::Exact(1));
        let root = node("/vault", true, vec![folder]);
        let expanded = HashSet::from([PathBuf::from("/vault"), PathBuf::from("/vault/notes")]);
        let pending = HashSet::from([PathBuf::from("/vault/notes")]);
        let loading = from_tree(&root, &expanded, &HashMap::new(), &pending, false);
        assert!(loading
            .node(&WorkspaceNodeId::Status(
                PathBuf::from("/vault/notes"),
                WorkspaceStatus::LoadingFiles,
            ))
            .is_some());
        assert!(loading
            .node(&WorkspaceNodeId::File(PathBuf::from("/vault/notes/a.md")))
            .is_none());

        let materialized = HashMap::from([(
            PathBuf::from("/vault/notes"),
            MaterializedFolder::Loaded {
                folders: Arc::new(Vec::new()),
                files: Arc::new(vec![PathBuf::from("/vault/notes/a.md")]),
                recursive_supported_file_count: RecursiveFileCount::Exact(1),
                truncated: false,
                shown: crate::tree::DIRECT_PAGE,
            },
        )]);
        let loaded = from_tree(&root, &expanded, &materialized, &HashSet::new(), false);
        assert!(loaded
            .node(&WorkspaceNodeId::File(PathBuf::from("/vault/notes/a.md")))
            .is_some());
        assert!(loaded
            .node(&WorkspaceNodeId::Status(
                PathBuf::from("/vault/notes"),
                WorkspaceStatus::LoadingFiles,
            ))
            .is_none());
    }

    #[test]
    fn collapsed_folder_never_exposes_retained_materialized_files() {
        let mut folder = node("/vault/notes", true, vec![]);
        folder.recursive_supported_file_count = Some(RecursiveFileCount::Exact(1));
        let root = node("/vault", true, vec![folder]);
        let materialized = HashMap::from([(
            PathBuf::from("/vault/notes"),
            MaterializedFolder::Loaded {
                folders: Arc::new(Vec::new()),
                files: Arc::new(vec![PathBuf::from("/vault/notes/a.md")]),
                recursive_supported_file_count: RecursiveFileCount::Exact(1),
                truncated: false,
                shown: crate::tree::DIRECT_PAGE,
            },
        )]);
        let graph = from_tree(
            &root,
            &HashSet::from([PathBuf::from("/vault")]),
            &materialized,
            &HashSet::new(),
            false,
        );
        assert!(graph
            .node(&WorkspaceNodeId::File(PathBuf::from("/vault/notes/a.md")))
            .is_none());
        assert!(
            graph
                .node(&WorkspaceNodeId::Folder(PathBuf::from("/vault/notes")))
                .unwrap()
                .has_hidden_children
        );
    }

    #[test]
    fn exact_empty_folders_are_hidden_while_interrupted_unknowns_remain() {
        let mut empty = node("/vault/empty", true, vec![]);
        empty.recursive_supported_file_count = Some(RecursiveFileCount::Exact(0));
        let mut unknown = node("/vault/unknown", true, vec![]);
        unknown.recursive_supported_file_count = Some(RecursiveFileCount::LowerBound(0));
        let root = node("/vault", true, vec![empty, unknown]);

        let graph = from_tree(
            &root,
            &HashSet::from([PathBuf::from("/vault")]),
            &HashMap::new(),
            &HashSet::new(),
            true,
        );

        assert!(graph
            .node(&WorkspaceNodeId::Folder(PathBuf::from("/vault/empty")))
            .is_none());
        assert!(graph
            .node(&WorkspaceNodeId::Folder(PathBuf::from("/vault/unknown")))
            .is_some());
    }

    #[test]
    fn delayed_reveal_hides_only_unresolved_zero_lower_bounds() {
        let mut pending = node("/vault/pending", true, vec![]);
        pending.recursive_supported_file_count = Some(RecursiveFileCount::LowerBound(0));
        let mut positive = node("/vault/positive", true, vec![]);
        positive.recursive_supported_file_count = Some(RecursiveFileCount::LowerBound(2));
        let mut unavailable = node("/vault/unavailable", true, vec![]);
        unavailable.recursive_supported_file_count = Some(RecursiveFileCount::Unavailable);
        let root = node("/vault", true, vec![pending, positive, unavailable]);
        let hidden = HashSet::from([PathBuf::from("/vault/pending")]);

        let graph = from_tree_with_hidden(
            &root,
            &HashSet::from([PathBuf::from("/vault")]),
            &HashMap::new(),
            &HashSet::new(),
            &hidden,
            false,
        );

        assert!(graph
            .node(&WorkspaceNodeId::Folder(PathBuf::from("/vault/pending")))
            .is_none());
        assert_eq!(
            graph
                .node(&WorkspaceNodeId::Folder(PathBuf::from("/vault/positive")))
                .map(|node| node.kind.clone()),
            Some(WorkspaceNodeKind::Folder)
        );
        assert!(graph
            .node(&WorkspaceNodeId::Folder(PathBuf::from(
                "/vault/unavailable"
            )))
            .is_some());
    }

    #[test]
    fn verification_error_relabels_zero_lower_bound_as_unavailable() {
        let mut shell = node("/vault/locked", true, vec![]);
        shell.recursive_supported_file_count = Some(RecursiveFileCount::LowerBound(0));
        let root = node("/vault", true, vec![shell]);
        let materialized = HashMap::from([(
            PathBuf::from("/vault/locked"),
            MaterializedFolder::Error("permission denied".into()),
        )]);
        let graph = from_tree(
            &root,
            &HashSet::from([PathBuf::from("/vault")]),
            &materialized,
            &HashSet::new(),
            false,
        );
        let id = WorkspaceNodeId::Folder(PathBuf::from("/vault/locked"));
        let idx = graph.index_of(&id).expect("error folder remains visible");
        assert_eq!(graph.nodes[idx].full_label, "locked · count unavailable");
    }

    #[test]
    fn completed_lazy_scan_removes_a_previously_unknown_exact_empty_folder() {
        let mut shell = node("/vault/unknown", true, vec![]);
        shell.recursive_supported_file_count = Some(RecursiveFileCount::LowerBound(0));
        let root = node("/vault", true, vec![shell]);
        let materialized = HashMap::from([(
            PathBuf::from("/vault/unknown"),
            MaterializedFolder::Loaded {
                folders: Arc::new(Vec::new()),
                files: Arc::new(Vec::new()),
                recursive_supported_file_count: RecursiveFileCount::Exact(0),
                truncated: false,
                shown: crate::tree::DIRECT_PAGE,
            },
        )]);

        let graph = from_tree(
            &root,
            &HashSet::from([PathBuf::from("/vault"), PathBuf::from("/vault/unknown")]),
            &materialized,
            &HashSet::new(),
            true,
        );
        assert!(graph
            .node(&WorkspaceNodeId::Folder(PathBuf::from("/vault/unknown")))
            .is_none());
    }

    #[test]
    fn removed_shell_uses_nearest_visible_ancestor_before_root_fallback() {
        let shell_path = PathBuf::from("/vault/Documents/Archive");
        let documents_path = PathBuf::from("/vault/Documents");
        let mut shell = node(shell_path.to_str().unwrap(), true, vec![]);
        shell.recursive_supported_file_count = Some(RecursiveFileCount::LowerBound(0));
        let mut documents = node(documents_path.to_str().unwrap(), true, vec![shell.clone()]);
        documents.recursive_supported_file_count = Some(RecursiveFileCount::LowerBound(0));
        let mut root = node("/vault", true, vec![documents]);
        root.recursive_supported_file_count = Some(RecursiveFileCount::LowerBound(0));
        let materialized = HashMap::from([(
            shell_path.clone(),
            MaterializedFolder::Loaded {
                folders: Arc::new(Vec::new()),
                files: Arc::new(Vec::new()),
                recursive_supported_file_count: RecursiveFileCount::Exact(0),
                truncated: false,
                shown: crate::tree::DIRECT_PAGE,
            },
        )]);
        let graph = from_tree(
            &root,
            &HashSet::from([PathBuf::from("/vault"), documents_path.clone(), shell_path]),
            &materialized,
            &HashSet::new(),
            true,
        );
        assert_eq!(
            graph.nearest_visible_ancestor(PathBuf::from("/vault/Documents/Archive").as_path()),
            Some(WorkspaceNodeId::Folder(documents_path.clone()))
        );

        let mut direct_shell = node("/vault/direct", true, vec![]);
        direct_shell.recursive_supported_file_count = Some(RecursiveFileCount::LowerBound(0));
        let mut direct_root = node("/vault", true, vec![direct_shell]);
        direct_root.recursive_supported_file_count = Some(RecursiveFileCount::LowerBound(0));
        let direct_materialized = HashMap::from([(
            PathBuf::from("/vault/direct"),
            MaterializedFolder::Loaded {
                folders: Arc::new(Vec::new()),
                files: Arc::new(Vec::new()),
                recursive_supported_file_count: RecursiveFileCount::Exact(0),
                truncated: false,
                shown: crate::tree::DIRECT_PAGE,
            },
        )]);
        let direct_graph = from_tree(
            &direct_root,
            &HashSet::from([PathBuf::from("/vault"), PathBuf::from("/vault/direct")]),
            &direct_materialized,
            &HashSet::new(),
            true,
        );
        assert_eq!(
            direct_graph.nearest_visible_ancestor(PathBuf::from("/vault/direct").as_path()),
            Some(direct_graph.root_id())
        );
    }

    #[test]
    fn loaded_interrupted_branch_renders_discovered_folders_files_and_status() {
        let mut shell = node("/vault/limited", true, vec![]);
        shell.recursive_supported_file_count = Some(RecursiveFileCount::LowerBound(0));
        let root = node("/vault", true, vec![shell]);
        let mut notes = node("/vault/limited/notes", true, vec![]);
        notes.recursive_supported_file_count = Some(RecursiveFileCount::Exact(1));
        let materialized = HashMap::from([(
            PathBuf::from("/vault/limited"),
            MaterializedFolder::Loaded {
                folders: Arc::new(vec![notes]),
                files: Arc::new(vec![PathBuf::from("/vault/limited/readme.md")]),
                recursive_supported_file_count: RecursiveFileCount::LowerBound(2),
                truncated: true,
                shown: crate::tree::DIRECT_PAGE,
            },
        )]);

        let graph = from_tree(
            &root,
            &HashSet::from([PathBuf::from("/vault"), PathBuf::from("/vault/limited")]),
            &materialized,
            &HashSet::new(),
            true,
        );

        assert!(graph
            .node(&WorkspaceNodeId::Folder(PathBuf::from(
                "/vault/limited/notes"
            )))
            .is_some());
        assert!(graph
            .node(&WorkspaceNodeId::File(PathBuf::from(
                "/vault/limited/readme.md"
            )))
            .is_some());
        assert!(graph
            .node(&WorkspaceNodeId::Status(
                PathBuf::from("/vault/limited"),
                WorkspaceStatus::BranchTruncated,
            ))
            .is_some());
    }

    #[test]
    fn exact_branch_reuses_retained_folders_with_indexed_immediate_files() {
        let mut nested = node("/vault/notes/nested", true, vec![]);
        nested.recursive_supported_file_count = Some(RecursiveFileCount::Exact(1));
        let notes = node("/vault/notes", true, vec![nested.clone()]);
        let root = node("/vault", true, vec![notes]);
        let materialized = HashMap::from([(
            PathBuf::from("/vault/notes"),
            MaterializedFolder::Loaded {
                folders: Arc::new(vec![nested]),
                files: Arc::new(vec![PathBuf::from("/vault/notes/readme.md")]),
                recursive_supported_file_count: RecursiveFileCount::Exact(2),
                truncated: false,
                shown: crate::tree::DIRECT_PAGE,
            },
        )]);
        let graph = from_tree(
            &root,
            &HashSet::from([PathBuf::from("/vault"), PathBuf::from("/vault/notes")]),
            &materialized,
            &HashSet::new(),
            false,
        );

        assert!(graph
            .node(&WorkspaceNodeId::Folder(PathBuf::from(
                "/vault/notes/nested"
            )))
            .is_some());
        assert!(graph
            .node(&WorkspaceNodeId::File(PathBuf::from(
                "/vault/notes/readme.md"
            )))
            .is_some());
    }

    #[test]
    fn interrupted_branch_without_discoveries_has_truthful_terminal_status() {
        let mut shell = node("/vault/limited", true, vec![]);
        shell.recursive_supported_file_count = Some(RecursiveFileCount::LowerBound(0));
        let root = node("/vault", true, vec![shell]);
        let materialized = HashMap::from([(
            PathBuf::from("/vault/limited"),
            MaterializedFolder::Loaded {
                folders: Arc::new(Vec::new()),
                files: Arc::new(Vec::new()),
                recursive_supported_file_count: RecursiveFileCount::LowerBound(0),
                truncated: true,
                shown: crate::tree::DIRECT_PAGE,
            },
        )]);

        let graph = from_tree(
            &root,
            &HashSet::from([PathBuf::from("/vault"), PathBuf::from("/vault/limited")]),
            &materialized,
            &HashSet::new(),
            true,
        );
        let status = WorkspaceNodeId::Status(
            PathBuf::from("/vault/limited"),
            WorkspaceStatus::BranchTruncated,
        );
        assert_eq!(
            graph
                .index_of(&status)
                .and_then(|index| graph.nodes.get(index))
                .map(|node| node.full_label.as_str()),
            Some("More items not indexed")
        );
    }

    #[test]
    fn direct_children_beyond_the_page_collapse_into_a_counted_more_node() {
        let root = node("/vault", true, vec![]);
        let files: Vec<PathBuf> = (0..5)
            .map(|i| PathBuf::from(format!("/vault/n{i}.md")))
            .collect();
        let materialized = HashMap::from([(
            PathBuf::from("/vault"),
            MaterializedFolder::Loaded {
                folders: Arc::new(Vec::new()),
                files: Arc::new(files.clone()),
                recursive_supported_file_count: RecursiveFileCount::Exact(5),
                truncated: false,
                shown: 2,
            },
        )]);
        let graph = from_tree(
            &root,
            &HashSet::from([PathBuf::from("/vault")]),
            &materialized,
            &HashSet::new(),
            false,
        );
        assert!(graph
            .node(&WorkspaceNodeId::File(files[1].clone()))
            .is_some());
        assert!(graph
            .node(&WorkspaceNodeId::File(files[2].clone()))
            .is_none());
        let more = WorkspaceNodeId::Status(PathBuf::from("/vault"), WorkspaceStatus::MoreItems);
        assert_eq!(
            graph
                .index_of(&more)
                .and_then(|index| graph.nodes.get(index))
                .map(|node| node.full_label.as_str()),
            Some("More… (3 left)")
        );
        assert_eq!(
            graph.node(&more).map(|n| n.kind.clone()),
            Some(WorkspaceNodeKind::More)
        );
    }

    #[test]
    fn page_counts_folders_before_files() {
        let folders: Vec<Node> = (0..3)
            .map(|i| {
                let mut folder = node(&format!("/vault/d{i}"), true, vec![]);
                folder.recursive_supported_file_count = Some(RecursiveFileCount::Exact(1));
                folder
            })
            .collect();
        let root = node("/vault", true, vec![]);
        let files = vec![PathBuf::from("/vault/a.md")];
        let materialized = HashMap::from([(
            PathBuf::from("/vault"),
            MaterializedFolder::Loaded {
                folders: Arc::new(folders),
                files: Arc::new(files.clone()),
                recursive_supported_file_count: RecursiveFileCount::Exact(1),
                truncated: false,
                shown: 3,
            },
        )]);
        let graph = from_tree(
            &root,
            &HashSet::from([PathBuf::from("/vault")]),
            &materialized,
            &HashSet::new(),
            false,
        );
        assert!(graph
            .node(&WorkspaceNodeId::Folder(PathBuf::from("/vault/d2")))
            .is_some());
        assert!(graph
            .node(&WorkspaceNodeId::File(files[0].clone()))
            .is_none());
        assert!(graph
            .node(&WorkspaceNodeId::Status(
                PathBuf::from("/vault"),
                WorkspaceStatus::MoreItems
            ))
            .is_some());
    }

    #[test]
    fn more_count_excludes_exact_empty_folders() {
        let mk = |name: &str, count| {
            let mut folder = node(&format!("/vault/{name}"), true, vec![]);
            folder.recursive_supported_file_count = Some(count);
            folder
        };
        let folders = vec![
            mk("a", RecursiveFileCount::Exact(1)),
            mk("empty", RecursiveFileCount::Exact(0)),
            mk("c", RecursiveFileCount::Exact(1)),
        ];
        let root = node("/vault", true, vec![]);
        let materialized = HashMap::from([(
            PathBuf::from("/vault"),
            MaterializedFolder::Loaded {
                folders: Arc::new(folders),
                files: Arc::new(Vec::new()),
                recursive_supported_file_count: RecursiveFileCount::Exact(2),
                truncated: false,
                shown: 1,
            },
        )]);
        let graph = from_tree(
            &root,
            &HashSet::from([PathBuf::from("/vault")]),
            &materialized,
            &HashSet::new(),
            false,
        );
        let more = WorkspaceNodeId::Status(PathBuf::from("/vault"), WorkspaceStatus::MoreItems);
        assert_eq!(
            graph
                .index_of(&more)
                .and_then(|index| graph.nodes.get(index))
                .map(|node| node.full_label.as_str()),
            Some("More… (1 left)")
        );
    }
}
