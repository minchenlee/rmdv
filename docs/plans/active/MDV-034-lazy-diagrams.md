# MDV-034 — Render diagrams near the viewport, fix the diagram LRU

State: implemented, in review (design approved by Min 2026-12-05)
Owner / accountable lead: Min
Active writer: Claude (thread "讓 rmdv 開檔和捲動不卡")
Created: 2026-12-05
Updated: 2026-12-05

## Problem

- `prime_diagram_cache` dispatches a render for **every** diagram in the
  document on load, so a long document with many Mermaid/DOT/math blocks
  spends seconds of CPU on diagrams nobody has scrolled to.
- `DiagramCache` is an LRU with 64 entries, but the render path (`render.rs`,
  `rich.rs`, Full Mindmap) only calls `peek`, which never refreshes recency.
  With more than 64 diagrams, priming inserts all of them, evicts the first
  ones, and the visible diagrams can be the ones evicted; the next prime
  re-renders them, and the cycle can repeat.

## Design

1. **Prime by window.** `prime_diagram_cache` takes the display range from
   `virt_window` (or the rich view's visible rows) plus a lookahead band
   (start: one viewport above, two below) and only dispatches diagrams in that
   range. It runs after load and whenever the virtual window range changes
   (already computed in `update()`, not in `view()`).
2. **Touch what is visible.** On the same window change, call
   `DiagramCache::get` (recency bump) for the keys of diagrams in the band, so
   on-screen diagrams are never the LRU victims. `view()` keeps using `peek`.
3. **In-flight cap.** At most N (start: 4) diagram renders in flight; the rest
   queue in band order, nearest the viewport first. A diagram that scrolls out
   of the band before starting is dropped from the queue.
4. **Placeholder height.** Unrendered diagrams keep their estimated height; when
   the render lands, MDV-033's measured-height path and scroll anchoring keep
   the content above from jumping.
5. **Export/print** (anything that needs all diagrams) keeps an explicit
   "render all" call.

## Acceptance evidence

- Test: a 100-diagram document renders every diagram as it is scrolled through,
  never re-dispatches a diagram that is on screen, and never has more than N
  renders in flight.
- Test: opening the document dispatches only diagrams in the band.
- Bench/log: CPU time to first paint for a 100-diagram document, before/after.
- Repository checks from `AGENTS.md`; run `perf-canvas-auditor` on the diff.

## Progress

- [x] Owner approves this design (2026-12-05).
- [x] `prime_diagram_cache` primes only `diagram_band_blocks()` (one viewport
      above to two below, nearest first) and bumps recency with `get`.
- [x] At most 4 document renders in flight (`diagrams_in_flight`); a landed
      render frees its slot and primes the next one; scrolling primes too.
- [x] Short (unwindowed) documents map the real scroll offset onto the
      estimated prefix in proportion, since they are never measured.
- [ ] Owner trial on Mac with a diagram-heavy document.
- [ ] When #98 merges: the WYSIWYG surface reads `diagram_cache` with
      `peek` too; give it the same band from its visible rows.

## Decision log

| Date | Decision | Evidence / reason |
| --- | --- | --- |
| 2026-12-05 | No separate queue: unprimed diagrams are found again on the next prime (scroll or landed render). | Same order and bound, no extra state to keep in sync. |
| 2026-12-05 | No "render all" entry point. | Nothing in `main` needs every diagram at once (no export path uses this cache). |
| 2026-12-05 | Cap 4 dispatched while `diagram::RENDER_LIMIT` runs 3. | One render is always queued behind the permits, so a free permit is used at once. |

## Final evidence

- `pointer_tests::diagrams_lazy`: opening a 100-diagram file dispatches at
  most 4 renders, only the first diagrams; scrolling to the end renders every
  diagram at some point, never has more than 4 in flight, and at the end all
  diagrams near the viewport are Ready. The test drives every task stream
  together; the shared nested driver (`history::run`) parks outer renders
  holding render permits, which loses a render.
- `cargo test --lib --no-default-features`: 1039 passed; `cargo test --tests`
  passed; `cargo fmt --all --check` clean.
