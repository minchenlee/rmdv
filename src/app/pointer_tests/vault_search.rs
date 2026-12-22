//! The folder search page: searching while typing, "more", and what closing
//! the page frees.

use super::group3::tree_fixture;
use super::*;
use crate::vault_search::{ContextLine, VaultHit, VaultResults};

fn page(name: &str) -> (App, std::path::PathBuf) {
    let (mut app, dir) = tree_fixture(name);
    let _ = app.update(Message::OpenVaultSearch);
    (app, dir)
}

fn hit(path: &std::path::Path, line: u32, more: bool) -> VaultHit {
    VaultHit {
        path: path.to_path_buf(),
        line,
        section: "Guide › Setup".into(),
        context: vec![ContextLine {
            number: line,
            text: format!("needle on line {line}"),
            is_match: true,
            ..Default::default()
        }],
        file_matches: 3,
        more,
    }
}

fn show(app: &mut App, hits: Vec<VaultHit>) {
    let _ = app.update(Message::VaultQueryChanged("needle".into()));
    let _ = app.update(Message::VaultSearchDone(VaultResults {
        matches: 3,
        files: 1,
        hits,
        seq: app.vault_seq,
        ..Default::default()
    }));
}

#[test]
fn typing_searches_and_enter_waits_for_the_results_of_the_query() {
    let (mut app, dir) = page("search-typing");
    let alpha = dir.join("alpha.md");
    show(&mut app, vec![hit(&alpha, 3, false)]);
    let enter = |app: &mut App| ready_outputs(app.update(Message::VaultEnter));
    assert!(has(&enter(&mut app), |m| matches!(
        m,
        Message::VaultOpenSelected
    )));

    // One more letter: the old results stay up, but Enter does not open them.
    let old = app.vault_seq;
    let _ = app.update(Message::VaultQueryChanged("needles".into()));
    assert_eq!(app.vault_results.len(), 1);
    assert!(has(&enter(&mut app), |m| matches!(
        m,
        Message::VaultRunSearch
    )));
    // Nor do late results of the old query count.
    let _ = app.update(Message::VaultSearchDone(VaultResults {
        seq: old,
        ..Default::default()
    }));
    assert_eq!(app.vault_results.len(), 1);

    // An emptied field empties the page at once.
    let _ = app.update(Message::VaultQueryChanged(String::new()));
    assert!(app.vault_results.is_empty());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn more_shows_the_files_other_hits_and_keeps_the_cursor() {
    let (mut app, dir) = page("search-more");
    let (alpha, beta) = (dir.join("alpha.md"), dir.join("beta.md"));
    show(
        &mut app,
        vec![
            hit(&alpha, 3, true),
            hit(&alpha, 20, false),
            hit(&alpha, 40, true),
            hit(&beta, 5, false),
        ],
    );
    assert_eq!(app.vault_visible_matches(), [1, 3]);
    let mut ui = PointerUi::new();
    let text = |ui: &mut PointerUi, app: &App, label: &'static str| {
        ui.find(
            app,
            Find {
                text: None,
                contains: Some(label),
                id: None,
                found: None,
                found_text: None,
            },
        )
        .map(|(bounds, _)| bounds)
    };
    assert!(text(&mut ui, &app, "Guide › Setup").is_some());

    let more = text(&mut ui, &app, "Show 2 more").expect("a row for the rest");
    let messages = ui.click(&app, center(more));
    apply(&mut app, messages);
    assert_eq!(app.vault_visible_matches(), [0, 1, 2, 3]);
    assert_eq!(app.vault_cursor, 1, "still on line 20");
    assert!(text(&mut ui, &app, "Show fewer").is_some());

    // Tab does the same for the file under the cursor.
    let _ = app.update(Message::VaultMove(1));
    let _ = app.update(Message::VaultToggleMoreSelected);
    assert_eq!(app.vault_visible_matches(), [1, 3]);
    assert_eq!(
        app.vault_cursor, 0,
        "line 40 went away; line 20 is above it"
    );
    // And nothing for a file that holds nothing back.
    let _ = app.update(Message::VaultMove(1));
    let _ = app.update(Message::VaultToggleMoreSelected);
    assert!(app.vault_expanded.is_empty());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn rows_are_as_tall_as_the_page_assumes() {
    // Rows off screen are spacers of a computed height. Were it off, the list
    // would shift while scrolling.
    let (mut app, dir) = page("search-heights");
    let (alpha, beta) = (dir.join("alpha.md"), dir.join("beta.md"));
    let mut by_name = hit(&beta, 1, false);
    by_name.section.clear();
    by_name.context.clear();
    let hits = vec![
        hit(&alpha, 3, false),
        hit(&alpha, 9, true),
        by_name.clone(),
        hit(&beta, 5, false),
    ];
    show(&mut app, hits.clone());
    let mut ui = PointerUi::new();
    let rows = ["vault-match-0", "vault-match-1", "vault-match-2"]
        .map(|id| ui.id_bounds(&app, id).expect("a row on the page"));
    let near = |a: f32, b: f32| assert!((a - b).abs() < 0.1, "{a} laid out, {b} assumed");
    near(rows[0].height, hit_height(&hits[0]));
    near(rows[1].height, hit_height(&by_name));
    near(rows[1].y - rows[0].y - rows[0].height, MORE_H + HEADER_H);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn leaving_the_page_frees_the_texts() {
    let (mut app, dir) = page("search-frees");
    let _ = app.update(Message::VaultQueryChanged("needle".into()));
    let texts = std::sync::Arc::downgrade(&app.vault_corpus);
    let _ = app.update(Message::VaultClose);
    assert!(texts.upgrade().is_none());
    let _ = std::fs::remove_dir_all(&dir);
}
