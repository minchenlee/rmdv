use super::*;

/// A folder with two notes and a hidden one, and an app that never gets a
/// scan's answer in time.
struct Slow {
    dir: PathBuf,
    app: App,
}

impl Slow {
    fn new(label: &str) -> Self {
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::fs::canonicalize(std::env::temp_dir())
            .unwrap()
            .join(format!("rmdv-slow-{label}-{}-{stamp}", std::process::id()));
        std::fs::create_dir_all(dir.join("sub")).unwrap();
        std::fs::write(dir.join("a.md"), "# A\n").unwrap();
        std::fs::write(dir.join("sub/b.md"), "# B\n").unwrap();
        std::fs::write(dir.join(".hidden.md"), "# H\n").unwrap();
        let app = App {
            scan_grace: Duration::ZERO,
            ..App::default()
        };
        Self { dir, app }
    }

    fn open(&mut self, dir: &Path) -> PendingFolderScan {
        let _ = self.app.update(Message::OpenWorkspace(dir.to_path_buf()));
        self.pending()
    }

    fn pending(&self) -> PendingFolderScan {
        self.app.pending_folder_scan.clone().expect("a scan runs")
    }

    fn answer(&mut self, request: PendingFolderScan) {
        let result = tree::build_workspace(&request.path, request.show_hidden);
        let _ = self.app.update(Message::FolderScanned { request, result });
    }

    fn has(&self, name: &str) -> bool {
        self.app.workspace_files.contains(&self.dir.join(name))
    }
}

impl Drop for Slow {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

#[test]
fn a_slow_folder_shows_at_once_and_its_files_follow() {
    let mut slow = Slow::new("open");
    let dir = slow.dir.clone();
    let request = slow.open(&dir);
    assert_eq!(slow.app.workspace.as_ref(), Some(&dir));
    assert!(slow.app.sidebar_open && slow.app.folder_unread());
    assert!(slow.app.workspace_files.is_empty());

    // What the reader does meanwhile stays.
    let _ = slow.app.update(Message::OpenCommandPalette);
    slow.answer(request);
    assert!(!slow.app.folder_unread());
    assert!(slow.has("a.md") && slow.has("sub/b.md") && !slow.has(".hidden.md"));
    assert_eq!(slow.app.tree_rows().len(), 2);
    assert!(slow.app.overlay == Overlay::Command);
}

#[test]
fn a_fast_folder_needs_no_second_step() {
    let mut slow = Slow::new("fast");
    slow.app.scan_grace = Duration::from_secs(60);
    let dir = slow.dir.clone();
    let _ = slow.app.update(Message::OpenWorkspace(dir));
    assert!(slow.app.pending_folder_scan.is_none());
    assert!(slow.has("a.md"));
}

#[test]
fn an_answer_for_a_folder_left_behind_is_dropped() {
    let mut slow = Slow::new("stale");
    let (dir, sub) = (slow.dir.clone(), slow.dir.join("sub"));
    let first = slow.open(&dir);
    let second = slow.open(&sub);
    slow.answer(first);
    assert_eq!(slow.app.workspace.as_ref(), Some(&sub));
    assert!(slow.app.folder_unread() && slow.app.workspace_files.is_empty());
    slow.answer(second);
    assert!(slow.has("sub/b.md") && !slow.has("a.md"));
}

#[test]
fn a_newer_refresh_wins_over_the_first_scan() {
    let mut slow = Slow::new("refresh");
    let dir = slow.dir.clone();
    let first = slow.open(&dir);
    let old = tree::build_workspace(&dir, false);
    let _ = slow.app.update(Message::Refresh);
    std::fs::write(dir.join("new.md"), "# New\n").unwrap();
    let request = slow.app.pending_refresh_workspace.clone().unwrap();
    let result = tree::build_workspace(&dir, false).map(|snapshot| (dir.clone(), snapshot));
    let _ = slow
        .app
        .update(Message::RefreshWorkspaceLoaded { request, result });
    assert!(!slow.app.folder_unread() && slow.has("new.md"));
    let _ = slow.app.update(Message::FolderScanned {
        request: first,
        result: old,
    });
    assert!(slow.has("new.md"));
}

#[test]
fn a_folder_that_cannot_be_read_says_so() {
    let mut slow = Slow::new("gone");
    let gone = slow.dir.join("gone");
    let request = slow.open(&gone);
    slow.answer(request);
    assert!(!slow.app.folder_unread());
    let error = slow.app.error.clone().unwrap();
    assert!(error.starts_with("Couldn't index"), "{error}");

    // Known at once, it leaves the open folder alone.
    slow.app.scan_grace = Duration::from_secs(60);
    let dir = slow.dir.clone();
    let _ = slow.app.update(Message::OpenWorkspace(dir.clone()));
    let _ = slow.app.update(Message::OpenWorkspace(gone));
    assert_eq!(slow.app.workspace, Some(dir));
    assert!(slow.has("a.md") && slow.app.error.is_some());
}

#[test]
fn opening_the_open_folder_again_keeps_its_tree() {
    let mut slow = Slow::new("again");
    let dir = slow.dir.clone();
    let request = slow.open(&dir);
    slow.answer(request);
    let request = slow.open(&dir);
    assert!(!slow.app.folder_unread() && slow.has("a.md"));
    std::fs::write(dir.join("new.md"), "# New\n").unwrap();
    slow.answer(request);
    assert!(slow.has("new.md"));
}

#[test]
fn hidden_files_follow_the_last_toggle() {
    let mut slow = Slow::new("hidden");
    let dir = slow.dir.clone();
    // While the folder is still unread, and after.
    let request = slow.open(&dir);
    let _ = slow.app.update(Message::ToggleHidden);
    slow.answer(request);
    assert!(slow.app.folder_unread());
    let shown = slow.pending();
    slow.answer(shown);
    assert!(slow.has(".hidden.md") && !slow.app.folder_unread());

    let _ = slow.app.update(Message::ToggleHidden);
    let hidden = slow.pending();
    assert!(slow.has(".hidden.md"), "the tree stays meanwhile");
    let _ = slow.app.update(Message::ToggleHidden);
    slow.answer(hidden);
    let shown = slow.pending();
    slow.answer(shown);
    assert!(slow.has(".hidden.md"));
    assert!(slow.app.workspace_snapshot_show_hidden);
}

#[test]
fn a_file_opens_without_waiting_for_its_folder() {
    let mut slow = Slow::new("file");
    let path = slow.dir.join("main.tex");
    std::fs::write(&path, "text").unwrap();
    let _ = slow
        .app
        .apply_loaded_file(path.clone(), "\\section{One}\nHello\n".into());
    assert_eq!(slow.app.file, Some(path));
    assert!(!slow.app.ast.is_empty());
    assert_eq!(slow.app.workspace.as_ref(), Some(&slow.dir));
    let request = slow.pending();
    slow.answer(request);
    assert!(slow.has("a.md"));
}

#[test]
fn wikilinks_find_their_notes_once_the_folder_is_read() {
    let mut slow = Slow::new("wiki");
    let dir = slow.dir.clone();
    let request = slow.open(&dir);
    let url = "wiki:b".to_string();
    slow.app.ast = vec![(
        BlockId(0),
        Block::Paragraph(vec![Inline::Link {
            url: url.clone(),
            children: vec![Inline::Text("b".into())],
        }]),
    )];
    slow.app.check_links();
    assert!(slow.app.broken_links.contains(&url));
    slow.answer(request);
    let (_, Block::Paragraph(inlines)) = &slow.app.ast[0] else {
        panic!("a paragraph");
    };
    let found = dir.join("sub/b.md").to_string_lossy().into_owned();
    assert!(matches!(&inlines[0], Inline::Link { url, .. } if *url == found));
    assert!(slow.app.broken_links.is_empty());
}

#[test]
fn a_search_waits_for_the_files() {
    let mut slow = Slow::new("search");
    let dir = slow.dir.clone();
    let request = slow.open(&dir);
    let _ = slow.app.update(Message::OpenVaultSearch);
    let _ = slow.app.update(Message::VaultQueryChanged("B".into()));
    assert!(slow.app.vault_waits);
    let (seq, idle) = (slow.app.vault_seq, slow.app.vault_searched_query.is_none());
    assert!(idle, "no result is claimed yet");
    slow.answer(request);
    assert!(!slow.app.vault_waits && slow.app.vault_seq > seq);
}

#[test]
fn a_command_line_search_is_answered_after_the_files() {
    let mut slow = Slow::new("cli-search");
    let dir = slow.dir.clone();
    let request = slow.open(&dir);
    let (tx, mut rx) = futures::channel::oneshot::channel();
    let tx = std::sync::Arc::new(std::sync::Mutex::new(Some(tx)));
    slow.app.pending_ipc_search = Some((7, tx, None));
    let _ = slow.app.update(Message::OpenVaultSearch);
    let _ = slow.app.update(Message::VaultQueryChanged("B".into()));
    let _ = slow.app.update(Message::VaultRunSearch);
    assert!(rx.try_recv().unwrap().is_none(), "still waiting");
    slow.answer(request);
    let bound = slow
        .app
        .pending_ipc_search
        .as_ref()
        .and_then(|(_, _, seq)| *seq);
    assert_eq!(bound, Some(slow.app.vault_seq));
    assert!(rx.try_recv().unwrap().is_none(), "not cancelled either");
}

#[test]
fn the_mindmap_waits_for_the_files_too() {
    let mut slow = Slow::new("mindmap");
    let dir = slow.dir.clone();
    let first = slow.open(&dir);
    slow.app.file = Some(dir.join("a.md"));
    let _ = slow.app.enter_full_mindmap_for_current_file();
    let load = slow
        .app
        .full_mindmap
        .as_ref()
        .and_then(|full| full.pending_workspace_load.clone())
        .expect("the mind map loads the folder");
    assert_eq!(load.path, dir, "not the parent of the open file");
    slow.answer(first);
    assert!(slow.has("a.md"));
    let result = tree::build_workspace(&dir, false).map(|snapshot| (dir.clone(), snapshot));
    let _ = slow.app.update(Message::FullMindmapWorkspaceLoaded {
        request: load,
        result,
    });
    assert!(slow.app.full_mindmap_graph().is_some_and(|graph| {
        let root = WorkspaceNodeId::Root(dir.clone());
        graph.node(&root).is_some()
    }));
}

#[test]
fn a_new_file_waits_for_the_tree() {
    let mut slow = Slow::new("create");
    let dir = slow.dir.clone();
    slow.open(&dir);
    let before = std::fs::read_dir(&dir).unwrap().count();
    let _ = slow.app.create_tree_item(dir.clone(), false);
    assert_eq!(std::fs::read_dir(&dir).unwrap().count(), before);
    assert!(slow.app.toast.is_some());
}
