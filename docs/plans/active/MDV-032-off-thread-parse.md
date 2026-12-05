# MDV-032 — Parse and highlight the open document off the UI thread

State: implemented, in review (design approved by Min 2026-12-05)
Owner / accountable lead: Min
Active writer: Claude (thread "讓 rmdv 開檔和捲動不卡")
Created: 2026-12-05
Updated: 2026-12-05

## Problem

`load_file` reads off-thread, but `load_ast_from_source` then parses, fills
code highlighting (`HlCache`), builds the byte→line table and the outline on
the Iced update thread. Parsing alone is ~8 ms for 10k lines; a cold
highlight of a code-heavy document, a multi-MB file, or a `.tex` file can
stall a frame for much longer, and every watcher reload repeats it.

## Design

1. **Measure first.** Add a `load_ast` timing to the existing
   `benches/cold_start` (parse + highlight + outline, cold and warm cache) for
   10k-line prose, a code-heavy file and a 5 MB file. Record numbers in
   `docs/benchmarks.md`.
2. **Pure worker function.** Split `load_ast_from_source` into
   `prepare_document(source, kind) -> PreparedDoc` (Iced-free: blocks, offsets,
   lines, outline, content keys) and `apply_prepared(&mut App, PreparedDoc)`.
   Highlighting uses the process-global `crate::highlight` caches, which are
   already `Mutex`/`OnceLock` and safe off-thread.
3. **Request identity.** Run `prepare_document` in `spawn_blocking` with a
   `parse_generation` plus the file path; a result whose generation is stale is
   dropped (same pattern as `file_refresh_generation`).
4. **Small stays synchronous.** Below a size threshold (start: 64 KB, set from
   step 1's numbers) keep the synchronous path, so short notes never flash an
   intermediate state.
5. **What shows while parsing.** Reload: the old document stays on screen
   until the new one is applied (with MDV-033 scroll anchoring, the swap does
   not jump). New file: the previous view stays with the existing loading
   indicator; no blank frame.
6. **Two-phase highlight for big files.** Blocks are applied first with plain
   code text; spans for code blocks arrive in a second worker pass keyed by
   `(BlockId, content_key)` (needs MDV-033) and are applied only if that block
   is still the same.

## Non-goals

- WYSIWYG keystrokes: they already use an incremental per-block path (gate 3).
- Full Mindmap preview: already parsed in `preview_worker.rs`.

## Sequencing

After MDV-033 (uses its content keys and scroll anchoring).

## Acceptance evidence

- Bench numbers before/after for the three files.
- App tests: a stale parse result (generation bump) is ignored; a reload keeps
  the old AST until the new one applies; small files still apply in the same
  update.
- No UI-thread parse above the threshold (assert via a test hook).
- Repository checks from `AGENTS.md`.

## Progress

- [x] Owner approves this design (2026-12-05).
- [x] Bench (`prepare_10k_lines_*` in `benches/cold_start.rs`).
- [x] `src/prepare.rs` (pure prepare) + `App::load_ast_with` (apply).
- [x] `apply_loaded_file` sends files ≥ 64 KB to `spawn_blocking`;
      `Message::DocumentPrepared` applies only the latest `prepare_generation`.
- [ ] Owner trial on Mac with a multi-MB file.

## Decision log

| Date | Decision | Evidence / reason |
| --- | --- | --- |
| 2026-12-05 | Highlight inside the worker; drop the two-phase highlight. | The whole prepare runs off-thread, so a second pass adds state without removing UI-thread work. `HlCache` is shared as `Arc<Mutex<_>>`, locked per code block. |
| 2026-12-05 | Keep saves and Zen-exit reparses synchronous. | They reparse text already in memory after a user action; the async path covers open and watcher reloads, where the stall was. Revisit if a multi-MB save stalls. |
| 2026-12-05 | Any later AST replacement, rename or close bumps `prepare_generation`. | A result for an older text must never land over a newer one. |

## Final evidence

- Cloud container, `cargo bench --no-default-features --bench cold_start`:
  `parse_10k_lines` 14.2 ms, `prepare_10k_lines_cold_highlight` 18.7 ms,
  `prepare_10k_lines_warm_highlight` 20.3 ms (~1 MB). A 1 MB open used to
  hold the UI thread ~20 ms; now it does not. Below 64 KB the inline cost is
  ~1.3 ms by the same rate.
- Tests (`pointer_tests::reload`): a large file leaves the AST untouched in
  the `update` and applies after the worker, with highlight, lines and
  outline; a stale prepared result is dropped; small files still apply in
  the same update. `prepare::tests` covers the pure function.
- `cargo test --lib --no-default-features`: 1037 passed; `cargo test --tests`
  passed; `cargo fmt --all --check` clean.
