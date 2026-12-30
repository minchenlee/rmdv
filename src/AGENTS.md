# Rust application guidance

## Scope

Applies to `src/**`.

## Purpose

Owns the rmdv library and the Iced desktop application's state machine. The
library exposes parsers, renderers, workspace models, and the IPC boundary;
`src/main.rs` starts either the stateless CLI path or the single GUI instance.

## Start here

- [`lib.rs`](lib.rs) — crate module graph and public boundaries
- [`main.rs`](main.rs) — process startup, single-instance fallback, and Iced wiring
- [`app/mod.rs`](app/mod.rs) — `App` state, `view`, `subscription`, and shared helpers; its unit tests live in [`app/tests.rs`](app/tests.rs)
- `app/` submodules, by concern:
  - [`message.rs`](app/message.rs) and [`types.rs`](app/types.rs) — `Message` and small shared state types
  - [`dispatch.rs`](app/dispatch.rs) — `App::update`; [`ipc_handler.rs`](app/ipc_handler.rs) — CLI/IPC requests and goto
  - [`full_mindmap.rs`](app/full_mindmap.rs), [`full_mindmap_state.rs`](app/full_mindmap_state.rs), [`full_mindmap_view.rs`](app/full_mindmap_view.rs), and [`preview_worker.rs`](app/preview_worker.rs) — the folder level of the Mindmap (`full_mindmap` in code)
  - [`tabs.rs`](app/tabs.rs) — tabs (model in [`src/tabs.rs`](tabs.rs)); [`keys.rs`](app/keys.rs) — key bindings
  - [`source_view.rs`](app/source_view.rs) — the document as raw Markdown: the switch, its undo, find and outline jumps
  - [`folder_scan.rs`](app/folder_scan.rs) — opening a folder: its scan runs on a thread, and what needs the file list waits for it
  - [`loading.rs`](app/loading.rs), [`paths.rs`](app/paths.rs), [`scroll_tasks.rs`](app/scroll_tasks.rs), [`image_cache.rs`](app/image_cache.rs) — async loads, path helpers, scroll tasks, image cache
  - [`view/`](app/view/) — free view functions (chrome, sidebar, overlays, vault search, widgets)
- [`theme.rs`](theme.rs) — palettes plus the `radius` and `shadow` tokens; use them instead of literal radii and shadows
- [`parser.rs`](parser.rs) and [`render.rs`](render.rs) — document AST and widget materialization
- [`export_html.rs`](export_html.rs) and [`print.rs`](print.rs) — HTML export, and PDF and printing on top of it through an installed browser
- [`tree.rs`](tree.rs) and [`workspace_mindmap.rs`](workspace_mindmap.rs) — bounded filesystem graph and workspace nodes

## Architecture and boundaries

- `app/` is the UI orchestrator: it owns application state, Iced messages,
  subscriptions, view-mode transitions, and request-identity checks for
  background work.
- `parser.rs`, `ast.rs`, and `tex.rs` produce document structures and source
  offsets. `render.rs`, `diagram.rs`, and `virt.rs` turn those structures into
  bounded, viewport-aware widgets and caches.
- `tree.rs` owns bounded filesystem discovery and the ordinary sidebar index;
  `workspace_mindmap.rs` adapts accepted snapshots into path-based workspace
  graph nodes. Workspace node identities must not reuse document `BlockId`s.
- `cli.rs` and the nested [`ipc/AGENTS.md`](ipc/AGENTS.md) guide the
  process-control boundary. IPC requests are handled by `App`, not by direct
  rendering or filesystem mutations in transport code.
- Document writes go through `doc_save.rs`, never `fs::write`; recursion over
  document content needs a depth limit and a case in `tests/robustness.rs`
  ([reliability](../docs/reliability.md)).
- New parser/model code should remain independent of `App` and Iced (checked by `tests/arch.rs`). Preserve
  the existing render-to-app cache/message seam, and keep large preview reads,
  parses, and measurements off the Iced update thread.
- Any async completion that can outlive a selection, workspace, preview range,
  or navigator instance must retain the relevant identity guard; stale results
  must be ignored rather than normalized into current state.

## Commands

- `cargo test --lib` — run unit tests embedded in the library modules.
- `cargo check` — check the default feature set, including PDF support.
- `cargo check --no-default-features` — check the lean feature path, without PDF support.
- `cargo check --features pdf` — check the explicit PDF feature path.
- `cargo build --release --bin rmdv` — build the runnable optimized binary.
- `cargo fmt --all --check` — formatting gate; CI runs the same command over the whole repo.

## Editing constraints

- Read the relevant design spec and `PROJECT_STATUS.md` before changing the
  large `app/` state machine; do not copy current status into this file.
- Keep the folder Mindmap's workspace indexing, preview parsing, asset loading, and
  measurement bounded and request-identified. Do not reintroduce synchronous
  large-file work on the UI thread.
- Keep document navigation semantics separate from workspace navigation, and
  route protocol changes through `src/ipc/` plus its integration tests.
- Put behavior regressions in `src` unit tests or `tests/`; do not edit files
  under `target/` as product source.

## Verification

1. Run the narrowest affected `cargo test --lib` filter or module test.
2. Run `cargo check` and `cargo fmt --all --check`.
3. Run `cargo test --tests` when public behavior, CLI/IPC, parsing, or fixture contracts cross the library boundary.
4. Run `git diff --check` before handing off; use the root release build only when the change needs a runnable binary.

## Status and handoff

- [Current status](../PROJECT_STATUS.md)
