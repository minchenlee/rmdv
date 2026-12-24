//! MDV-034: diagrams render near the viewport only, a few at a time, and
//! the ones on screen are never the ones the cache evicts.

use super::*;
use std::time::Duration;

/// Like `history::run`, but every task's stream is polled together, as the
/// runtime does. A nested driver would leave the renders it started parked
/// while a newer render waits on the shared render permits.
fn drive(app: &mut App, ui: &mut PointerUi, task: Task<Message>) {
    use iced::futures::stream::{SelectAll, StreamExt};
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .expect("tokio runtime");
    let mut streams = SelectAll::new();
    if let Some(stream) = iced_runtime::task::into_stream(task) {
        streams.push(stream);
    }
    // A file read or a render still owed to the app gets more time than the
    // wait that drops idle timers: on a loaded CI runner either can take
    // longer, and a dropped render would hold its place in flight for good.
    let give_up = std::time::Instant::now() + Duration::from_secs(60);
    loop {
        let next = runtime.block_on(async {
            tokio::time::timeout(Duration::from_millis(500), streams.next()).await
        });
        let read_owed = app
            .generic_load
            .as_ref()
            .is_some_and(|(generation, _)| *generation == app.file_refresh_generation);
        let owed = read_owed || !app.diagrams_in_flight.is_empty();
        if next.is_err() && owed && std::time::Instant::now() < give_up {
            continue;
        }
        match next {
            Ok(Some(iced_runtime::Action::Output(Message::ToastExpire(_)))) => {}
            Ok(Some(iced_runtime::Action::Output(message))) => {
                if let Some(stream) = iced_runtime::task::into_stream(app.update(message)) {
                    streams.push(stream);
                }
            }
            Ok(Some(iced_runtime::Action::Widget(operation))) => {
                use iced::advanced::widget::operation::Outcome;
                let mut current = Some(operation);
                while let Some(mut operation) = current.take() {
                    ui.operate(app, operation.as_mut());
                    if let Outcome::Chain(next) = operation.finish() {
                        current = Some(next);
                    }
                }
            }
            Ok(Some(_)) => {}
            Ok(None) | Err(_) => break,
        }
    }
}

fn send(app: &mut App, ui: &mut PointerUi, message: Message) {
    let task = app.update(message);
    drive(app, ui, task);
}

fn settle(app: &mut App, ui: &mut PointerUi) {
    for _ in 0..4 {
        let (messages, _) = ui.send(
            app,
            READER,
            vec![Event::Window(iced::window::Event::RedrawRequested(
                std::time::Instant::now(),
            ))],
        );
        for message in messages {
            send(app, ui, message);
        }
    }
}

const READER: Point = Point::new(700.0, 420.0);
const DIAGRAMS: usize = 100;

fn doc() -> String {
    let mut s = String::from("# Many diagrams\n\n");
    for i in 0..DIAGRAMS {
        s.push_str(&format!(
            "Paragraph before diagram {i}, long enough to take a line.\n\n$$\nx_{{{i}}} = {i}^2\n$$\n\n"
        ));
    }
    s
}

fn diagram_hashes(app: &App) -> Vec<u64> {
    app.ast
        .iter()
        .filter_map(|(_, b)| match b {
            Block::Diagram { hash, .. } => Some(*hash),
            _ => None,
        })
        .collect()
}

fn state(app: &App, hash: u64) -> &'static str {
    match app.diagram_cache.peek(&(hash, app.diagram_theme_id)) {
        None => "none",
        Some(crate::diagram::DiagramState::Pending) => "pending",
        Some(crate::diagram::DiagramState::Ready { .. }) => "ready",
        Some(crate::diagram::DiagramState::Err(_)) => "err",
    }
}

#[test]
fn opening_dispatches_only_a_few_diagrams_near_the_top() {
    let dir = std::env::temp_dir().join(format!("rmdv-lazy-open-{}", std::process::id()));
    let _ = std::fs::create_dir_all(&dir);
    let path = dir.join("many.md");
    let mut app = App::default();
    let _task = app.update(Message::FileLoaded(Ok((path, doc()))));
    let hashes = diagram_hashes(&app);
    assert_eq!(hashes.len(), DIAGRAMS);
    assert!(app.diagrams_in_flight.len() <= MAX_DIAGRAM_RENDERS_IN_FLIGHT);
    assert!(!app.diagrams_in_flight.is_empty());
    let pending: Vec<usize> = (0..DIAGRAMS)
        .filter(|&i| state(&app, hashes[i]) == "pending")
        .collect();
    assert_eq!(
        pending,
        (0..pending.len()).collect::<Vec<_>>(),
        "the first ones"
    );
    assert_eq!(
        state(&app, hashes[DIAGRAMS - 1]),
        "none",
        "the last one waits"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn scrolling_through_renders_every_diagram_and_keeps_visible_ones() {
    let dir = std::env::temp_dir().join(format!("rmdv-lazy-scroll-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("dir");
    let path = dir.join("many.md");
    std::fs::write(&path, doc()).expect("many.md");
    let mut app = App::reader_for_test();
    app.set_workspace(canonicalize_existing_path(dir.clone()), false);
    let mut ui = PointerUi::new();
    send(
        &mut app,
        &mut ui,
        Message::Open(canonicalize_existing_path(path)),
    );
    settle(&mut app, &mut ui);
    let hashes = diagram_hashes(&app);
    let mut seen_ready = [false; DIAGRAMS];
    let mut last_offset = -1.0;
    for _ in 0..400 {
        for (i, h) in hashes.iter().enumerate() {
            if state(&app, *h) == "ready" {
                seen_ready[i] = true;
            }
        }
        assert!(app.diagrams_in_flight.len() <= MAX_DIAGRAM_RENDERS_IN_FLIGHT);
        for message in ui.wheel(&app, READER) {
            send(&mut app, &mut ui, message);
        }
        settle(&mut app, &mut ui);
        let offset = app.body_offset();
        if (offset - last_offset).abs() < 0.5 {
            break;
        }
        last_offset = offset;
    }
    for (i, h) in hashes.iter().enumerate() {
        if state(&app, *h) == "ready" {
            seen_ready[i] = true;
        }
    }
    let missed: Vec<usize> = (0..DIAGRAMS).filter(|&i| !seen_ready[i]).collect();
    assert!(missed.is_empty(), "never rendered: {missed:?}");
    // At the bottom, everything near the viewport is still cached.
    for i in app.diagram_band_blocks() {
        if let Some((_, Block::Diagram { hash, .. })) = app.ast.get(i) {
            assert_eq!(state(&app, *hash), "ready", "block {i} near the viewport");
        }
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_mind_map_panel_primes_the_diagrams_it_shows() {
    let mut src = String::from("# Root\n\n## Near\n\nText.\n\n");
    for i in 0..300 {
        src.push_str(&format!(
            "Filler paragraph {i} pushing the last section down.\n\n"
        ));
    }
    src.push_str("## Far\n\n$$\ny = far\n$$\n");
    let mut app = App::default();
    let _ = app.update(Message::FileLoaded(Ok((PathBuf::from("/tmp/far.md"), src))));
    let far_hash = diagram_hashes(&app)[0];
    assert_eq!(state(&app, far_hash), "none", "out of the reader band");
    let far = app
        .ast
        .iter()
        .rev()
        .find(|(_, b)| matches!(b, Block::Heading { level: 2, .. }))
        .map(|(id, _)| *id)
        .expect("Far heading");
    app.view_mode = ViewMode::Mindmap;
    let _ = app.update(Message::MindmapSelectLeaf(far));
    assert_ne!(
        state(&app, far_hash),
        "none",
        "the panel's diagram is primed"
    );
}
