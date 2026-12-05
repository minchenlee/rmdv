# MDV-032 — Parse and highlight the open document off the UI thread

State: design (awaiting owner approval)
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

- [ ] Owner approves this design.
- [ ] Bench; split prepare/apply; worker + guard; two-phase highlight.
