# MDV-034 — Render diagrams near the viewport, fix the diagram LRU

State: design (awaiting owner approval)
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

- [ ] Owner approves this design.
- [ ] Window priming; recency touch; in-flight queue; tests.
