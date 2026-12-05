# MDV-033 — Stable block identity across reparses

State: implemented, in review (design approved by Min 2026-12-05)
Owner / accountable lead: Min
Active writer: Claude (thread "讓 rmdv 開檔和捲動不卡")
Created: 2026-12-05
Updated: 2026-12-05

## Problem

`parser::block_id(pos, block)` and `tex::block_id` hash the block's **index**
together with its content. Inserting or deleting one block changes the index of
every later block, so every later `BlockId` changes. Everything keyed by
`BlockId` is then lost for the rest of the document:

| Keyed by `BlockId` | What the user sees when ids shift |
| --- | --- |
| `HeightCache.measured` | Every later block falls back to an estimate; the virtual window re-measures and the scroll position jumps. |
| `folded`, `mindmap_collapsed`, `mindmap_selected`, `hovered_heading`, `queued_goto` | Folded sections below the edit unfold; the mind map loses collapse state and selection. |
| `KeyedBody` widget keys | Every later block's widget state (text selection, code-block horizontal scroll) is rebuilt. |

This happens on every external change the watcher reloads (an agent writing the
file is a core rmdv scenario), on save, on Zen exit, and for every `.tex` file.

### What WYSIWYG (#98, `feat/wysiwyg`) already does

`src/doc/identity.rs` keeps `NodeId`s across a reload with prefix/suffix
matching plus an LCS over the changed window (capped at 4M cells), and
`rich_after_parse` re-keys `self.ast` as `hash(epoch, first NodeId, k)`. So for
Markdown files with the rich surface on, reader ids are already stable. Gaps
that remain:

1. Rich off, Zen source mode, `.tex`, data docs, and the Full Mindmap preview
   still use position-hashed ids.
2. Stable ids without a content check are a new risk: in rich mode an edited
   block keeps its id, so `HeightCache` can return the height measured for the
   *old* content.
3. `HeightCache` is never pruned (`retain` exists but nothing calls it), so it
   grows with every reparse.

## Design

1. **One matcher, two users.** Move the prefix/suffix + windowed LCS from
   `doc/identity.rs` into a neutral, Iced-free `src/identity.rs`:
   `fn match_seq<K: Eq>(old: &[K], new: &[K], max_cells) -> Vec<Option<usize>>`
   (for each new item, the old index it continues). `doc::identity::match_ids`
   becomes a thin wrapper, keeping its behaviour and tests.
2. **Content key separate from identity.** `parser`/`tex` compute
   `content_key(block)` (today's `fmt_block_for_hash` without the position).
   `BlockId` stays an opaque `u64`, but means "this block across edits", not
   "this content at this index".
3. **Reader reparse keeps ids.** `load_ast_from_source` matches the new
   content keys against the previous parse of the same file
   (`(BlockId, content_key)` kept on `App`):
   - matched block → old id;
   - an unmatched run of new blocks that sits between two matched anchors
     exactly where an unmatched old run of the same length was → inherits those
     old ids in order (an edited paragraph or heading keeps folds and widget
     state);
   - anything else → fresh id from a per-document counter (no collisions,
     duplicate `---` blocks stay distinct because LCS pairs them in order).
   A different file, or no previous parse, gets fresh ids. Rich mode keeps
   overriding ids from `NodeId`s as now; both paths produce the same
   guarantees.
4. **Heights are checked against content.** `HeightCache` stores
   `(content_key, height)`; `get`/`is_measured` treat a key mismatch as a miss,
   so an edited block is re-estimated and re-measured, unchanged ones keep
   their measurement. After each reparse, `retain` to the current ids.
5. **Scroll anchoring on reload.** Before the swap, remember the first visible
   block id and its offset inside the viewport; after the swap, if that id
   still exists, scroll so it sits at the same offset (no jump when an agent
   appends or edits above the reading position).
6. **Prune keyed state.** `folded`, `mindmap_collapsed` and the mind-map
   selection drop ids that no longer exist after a reparse.

## Non-goals

- No change to how WYSIWYG edits the document or to `NodeId` itself.
- No incremental parser: the whole file is still parsed (10k lines ≈ 8 ms,
  `docs/benchmarks.md`). Moving that parse off the UI thread is MDV-032.
- Full Mindmap preview panel: may adopt the matcher later; not in scope.

## Sequencing

Implemented against `main` (`src/identity.rs`, `App::carry_block_ids`), so it
does not wait on #98. When #98 lands, `doc::identity::match_ids` becomes a
wrapper over `identity::match_seq` and `rich_after_parse` keeps overriding ids
from `NodeId`s; the reader-side changes merge with a small conflict in
`load_ast_from_source`.

## Acceptance evidence

- Unit: insert a paragraph at the top of a 1,000-block document → 1,000 old
  ids survive; measured heights survive; a folded heading below stays folded.
- Unit: edit one paragraph → same id, height falls back to estimate for that
  block only.
- Unit: two identical `---` blocks keep distinct ids across an insert between
  them; `.tex` parse gets the same behaviour.
- App test: watcher reload that inserts above the viewport keeps the first
  visible block at the same screen offset.
- Bench: matching 10k blocks with one change < 1 ms (linear path); worst case
  bounded by the 4M-cell cap.
- Repository checks from `AGENTS.md`; existing `doc::identity` tests unchanged.

## Progress

- [x] Map current id scheme and its consumers (main and `feat/wysiwyg`).
- [x] Owner approves this design (2026-12-05).
- [x] Matcher (`src/identity.rs`), `parser::content_key`, reader id carry-over,
      height drop for edited blocks, `HeightCache` pruning.
- [x] Scroll anchoring on same-file reload; fold / mind-map collapse kept and
      pruned; tests.
- [ ] Unify with `doc::identity` after #98 merges.
- [ ] Owner trial on Mac: an agent writing above the reading position.

## Decision log

| Date | Decision | Evidence / reason |
| --- | --- | --- |
| 2026-12-05 | Reuse WYSIWYG's LCS matcher rather than a second scheme. | One identity rule for reader and editor; already tested and capped. |
| 2026-12-05 | Separate identity from content key in `HeightCache`. | Stable ids alone would serve stale heights for edited blocks. |
| 2026-12-05 | Drop the edited block's height at reparse time instead of storing a content key in `HeightCache`. | Same guarantee, no hash per `get` in `prefix_sums`. |
| 2026-12-05 | Keep mind-map collapse across same-file reloads; still clear mind-map selection and panel. | Collapse is keyed by now-stable ids; the panel caches derived data. |

## Final evidence

- Unit (`identity::tests`): insert at top of 1,000 paragraphs keeps all 1,000
  ids; edit in place keeps the id and reports it; duplicate `***` rules stay
  distinct; over-cap window stays unmatched; fresh-id collisions are salted.
- App (`pointer_tests::reload`): a 21-block insert above the viewport of a
  400-paragraph file keeps every old id, the fold, measured heights, and the
  same block at the top of the viewport (within 8 px). With the anchor
  restore disabled the same test fails ("same block at the top").
- Matching 10k blocks with one edit: ~5 ms in a debug build (content keys
  2.5 ms of it), cloud container; release not measured.
- `cargo test --lib --no-default-features`: 1033 passed. `cargo test --tests
  --no-default-features`: all passed. `cargo fmt --all --check` clean.
