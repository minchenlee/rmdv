# rmdv performance log

Every performance optimization shipped, newest first, with measured numbers and
commit refs. Point-in-time baselines live in [benchmarks.md](benchmarks.md).
Hardware for all numbers: MacBook Pro (Apple M2), macOS 26.x, `--release` build.

Status note: commits from 2026-06-10 onward are on `perf/render-path`, not yet
merged to `main`.

## Opening a large folder (MDV-087) and highlight memory (MDV-002, 2026-12-30)

- **Folder scan.** It ran on the interface thread. It now has a thread of its
  own (`src/app/folder_scan.rs`). The interface waits at most 30 ms for it, so
  a small folder shows at once with its files, and goes on without it after
  that.
- **Fewer disk requests.** The scan asked the disk about every file to tell
  whether it is a folder. The listing already says so; only links are asked
  about.
- **Highlight cache.** It kept the colors of 200 code blocks of any size. It
  now also stops at 32 MiB.

Debug builds in a 4-core cloud Linux container under Xvfb, **not** the M2 used
elsewhere in this file. The folder has 8,000 notes in 400 subfolders, on a disk
slowed down on purpose: 5 ms to open a folder, 1 ms to ask about a file.

| | Before | After |
| --- | ---: | ---: |
| Longest wait for an answer (`rmdv screenshot` right after `open-folder`) | 8.88 s | 1.08 s |
| `rmdv current` with nothing going on, for comparison | 0.22 s | 0.21 s |
| Peak memory, 200 versions of a 499 KB code block | 845 MB | 47 MB |

A screenshot takes 0.86 s by itself when nothing else goes on.

## Following the folder and marking changes (MDV-077, 2026-12-24)

A new feature, so there is no "before". Scans, comparisons and store writes run
on workers. A 4-core cloud Linux container, optimized without LTO, **not** the
M2 used elsewhere in this file.

A folder with 5,000 documents of 1.9 KB in 100 subfolders:

| Step | Where | ms |
| --- | --- | ---: |
| Scan of the folder after an event | worker | 11 |
| First look: read and hash every document | worker | 50 |
| Later looks: compare sizes and times | worker | 7 |
| New listing compared with the one shown | interface | 0.5 |
| Dots worked out again, 1 and 1,000 of them | interface | 1.2, 3.3 |
| Store written, all folders and one | worker | 39, 1 |

- In the real window a dot appears 0.31 to 0.33 s after another program writes
  the file (eight times). 0.25 s of that is the pause that tells a burst of
  writes is over.
- The store takes 3.1 MB on disk for that folder.

A document with 40 changes:

| Step | Where | 94 KB | 948 KB | 1.7 MB |
| --- | --- | ---: | ---: | ---: |
| Comparison with the version last read | worker | 4.0 | 24 | 38 |
| Marks put up | interface | 0.04 | 0.25 | 0.56 |
| What was read noted, at each autosave | interface | 0.5 | 3.8 | 2.6 |
| One key typed, with and without marks | interface | 0.20, 0.30 | 0.62, 0.66 | 1.15, 1.77 |

A document under 64 KB is compared on the interface thread, where it is parsed
too. The most changes that fit in one, about 50 KB each:

| Document | Changed | ms |
| --- | --- | ---: |
| Table of 1,000 rows | 500 rows | 10 to 12 |
| List of 1,000 items | 500 items | 11 |
| Code block of 1,500 lines | 750 lines | 14 |
| 100 paragraphs | every other word | 15 |
| 10 very long paragraphs | every other word | 25, the limit |

## Editing, opening, and long documents (MDV-071, 2026-12-22)

- **Source editor.** `Content::with_text` lays out every line of a note, twice.
  The editor now gets a size first and its text after (`src/source_editor.rs`),
  so only the lines on screen are shaped. Undo kept a copy of the whole text
  per key press; it now keeps the lines an edit touched (`src/history.rs`).
- **Ordinary notes.** Documents of more than 64 blocks are windowed (was 256).
- **Window resize.** Block height estimates do not depend on the width, so a
  resize keeps them, and keeps measured heights while the reading column is as
  wide as before.
- **Opening.** Large JSON, YAML, and TOML files are prepared on a worker, and no
  longer highlighted a second time for nothing. A code block over 16 KB shows its
  text first and its colors a moment later; a reload waits for both. Words and
  characters are counted next to the parse. A long document that is replaced is
  freed on another thread.
- **Find.** Chinese and Japanese characters skip the lowercase lookup.
- **Start.** The system fonts were scanned twice, by iced and again in the first
  view. They are scanned once now, on a thread that starts first. The bundled
  fonts (9 MB) are no longer copied to the heap.

`cargo bench --bench reader_frame`, ms, medians of three runs of each build,
taken in turns. A 4-core cloud Linux container without LTO, **not** the M2 used
elsewhere in this file, so compare only within a row. `Open` is up to the first
frame with the text.

| Document | ⌘E before | after | One key before | after | Open before | after | Resize p95 before | after |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Short note, 6 KB | 4.3 | 3.6 | 0.07 | 0.07 | 5.0 | 4.3 | 0.38 | 0.39 |
| Prose, 250 paragraphs | 20.6 | 1.2 | 0.07 | 0.04 | 17.9 | 7.2 | 2.45 | 0.48 |
| Prose, 1.7 MB | 962 | 14.2 | 1.27 | 0.10 | 94 | 70 | 8.3 | 1.6 |
| Chinese prose, 2.2 MB | 759 | 20.6 | 1.74 | 0.11 | 83 | 84 | 14.4 | 1.5 |
| List, 354 KB | 182 | 4.2 | 0.58 | 0.09 | 25.8 | 23.9 | 1.98 | 0.88 |
| Table, 58 KB | 51 | 3.1 | 0.14 | 0.06 | 20.4 | 10.3 | 1.05 | 0.70 |
| Code block, 337 KB | 248 | 7.1 | 0.57 | 0.08 | 146 | 12.4 | 1.56 | 1.24 |
| JSON file, 95 KB | 73 | 2.5 | 0.28 | 0.07 | 43 | 10.2 | 1.17 | 0.49 |

- Heap the source editor adds: prose 697 to 7 MB, Chinese 490 to 8 MB, list 139,
  code 145, JSON 31 to under 1 MB.
- The 250-paragraph note: a wheel step 1.18 to 0.24 ms (p95 2.10 to 1.16), heap
  13.0 to 2.4 MB. Wheel steps in the other documents changed little.
- Find in Chinese prose: 36.8 to 15.7 ms. Reload of the JSON file: 59 to 16 ms.
- The code block's colors are in place after 120 ms (was 152 ms, with the text).
- First frame of a fresh process, 119 system fonts: 10.1 to 7.5 ms. Not measured
  on macOS, which has many more fonts.
- A window under Xvfb that went through a mixed note, the editor, a JSON file,
  and a code file held 201 MB instead of 228 MB (one run each).

## Long blocks and CJK text (MDV-061, 2026-12-22)

Virtual scrolling worked per block, so one long list, table, code block, or
JSON file was built, laid out, and walked whole on every frame. Rows inside a
long top-level block are now windowed too (`src/row_window.rs`): only the rows
near the viewport exist as widgets. Copy and find still cover every row.
cosmic-text keeps shaped runs (`shape-run-cache`), because its cache of six
shaping plans is evicted constantly by text that mixes scripts.

`cargo bench --bench reader_frame`, medians in ms. Measured in a 4-core cloud
Linux container without LTO, **not** on the M2 used elsewhere in this file, so
compare only within a row. `scroll` is one wheel event and the frame after it:
event, update, the scroll corrections that follow, view, layout, and draw
calls, without the GPU. Middle of two full runs (five for Chinese and code).

| Document | Open before | Open after | Scroll p50 before | after | Scroll p95 before | after |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Short note, 6 KB | 11.3 | 5.2 | 0.38 | 0.25 | 0.53 | 0.39 |
| Prose, 250 paragraphs | 51.4 | 23.2 | 1.90 | 1.42 | 3.40 | 2.22 |
| Prose, 1.7 MB | 100 | 110 | 0.45 | 0.32 | 6.85 | 2.11 |
| Chinese prose, 2.2 MB | 648 | 95 | 0.84 | 0.87 | 131 | 3.8 |
| List, 354 KB | 638 | 27 | 39.1 | 0.48 | 44.2 | 0.61 |
| Table, 58 KB | 100 | 7.6 | 16.4 | 0.49 | 19.7 | 0.64 |
| Code block, 337 KB | 975 | 165 | 39.4 | 0.57 | 50.0 | 0.74 |
| JSON file, 95 KB | 235 | 40 | 9.15 | 0.38 | 10.7 | 0.50 |

Peak memory of the same benchmark process: list 171 → 33 MB, table 66 → 28 MB,
code 271 → 54 MB, JSON 140 → 30 MB; prose is unchanged.

In a real window (Xvfb, software rendering, so painting on the CPU is
included), wheel scrolling a note with a 900-item list, an 800-row table, and
a 3,000-line code block used 7.5 s of CPU instead of 16.7 s in the list, 5.8
instead of 9.4 in the table, and 5.3 instead of 9.1 in the code. The process
held 223 MB instead of 424 MB.

On a MacBook Air (Apple M2, 16 GB, macOS 26.7.3, release build with LTO), same
benchmark, middle of two runs, in ms:

| Document | Open before | after | Scroll p50 before | after | Scroll p95 before | after |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Short note, 6 KB | 19.3 | 9.2 | 0.145 | 0.084 | 0.153 | 0.091 |
| Prose, 250 paragraphs | 68.6 | 15.8 | 0.72 | 0.37 | 1.37 | 0.67 |
| Prose, 1.7 MB | 45.4 | 37.1 | 0.185 | 0.104 | 4.31 | 0.68 |
| Chinese prose, 2.2 MB | 68.3 | 39.6 | 0.216 | 0.231 | 8.92 | 1.56 |
| List, 354 KB | 592 | 17.4 | 10.4 | 0.142 | 10.9 | 0.150 |
| Table, 58 KB | 102 | 10.2 | 5.28 | 0.137 | 5.88 | 0.142 |
| Code block, 337 KB | 2047 | 85.3 | 17.6 | 0.195 | 18.7 | 0.211 |
| JSON file, 95 KB | 272 | 23.2 | 6.84 | 0.148 | 7.49 | 0.156 |

In a window on that Mac, 20 jumps through the mixed note took 3–5 s of CPU
instead of 17–22 s, and the process held about 150 MB instead of 295 MB.

Costs: row heights outside the window are estimates, so the scrollbar thumb
can shift slightly while a long block is read for the first time. The text in
view does not move. Jumps are aimed again on every frame of their slide.

## Memory

### Arrow-spam footprint spike — `ab1c5de` (2026-06-11)
Rapid mindmap arrow-navigation spiked physical footprint 170MB → 500–650MB,
draining only after ~60s idle. Instrumentation (malloc_history at high-water
mark) showed live heap peaked at just 142MB while cumulative alloc/free traffic
hit 10.9GB in 3 minutes: the gap was freed multi-MB render allocations parked
in libmalloc's large-entry death-row cache as empty MALLOC_LARGE regions —
reclaim lag, not a leak. Fix: launch the GUI with `MallocLargeCache=0` (set via
a one-time self re-exec in `launch_instance`, since libmalloc reads it before
`main`). A churn testcase retaining 66.5MB of empty pages drops to 2.7MB with
the knob. Startup unchanged (2.303s vs 2.306s A/B on a 920KB doc).

Two approaches were tested and rejected on evidence: an iced_wgpu fork adding
`device.poll` after submit (wgpu-core 27 already maintains the device inside
every `queue.submit` — zero measured delta), and
`malloc_zone_pressure_relief()` (no-op on macOS 26's xzone allocator).

### Mindmap preview-panel debounce — `d1ee5a5` (2026-06-11)
During arrow-key bursts the right preview panel rebuilt its rendered markdown
on every keypress. Panel rebuild now lags selection by 75ms (generation
counter; clicks and panel-entry stay immediate), coalescing rebuilds during
key-repeat (30ms repeat rate) into one.

### Mindmap viewport culling — `ad6246f` (2026-06-10)
Node rects/labels were viewport-culled but edge béziers and collapsed-node
dots were not: all ~900 edges of a big doc tessellated every frame, and
iced_wgpu vertex buffers never shrink, so the high-water mark stuck. Edges now
cull via endpoint-AABB (conservative-exact: control points lie inside the
box), dots share the node `visible()` test. Big-doc mindmap settled
177.9MB → 126.8MB, peak 206MB → 142.8MB; GPU mesh buffers 23.8MB → 2.4MB.
Pixel-identical output (proved by geometry argument + adversarial review).

### Virtual scrolling, redesigned — `33cd247` (2026-06-10)
10k-line doc: **452.9MB → 69.8MB**. Fold-aware display list with height prefix
sums, rendered range + hysteresis band rebuilt only in `update()`; docs ≤256
display blocks stay full-render. Required a custom `KeyedBody` widget because
`iced::widget::keyed::Column` cannot diff a sliding key window (panics; see
commit + `docs/benchmarks.md` history). The v0.2 virtual scroll (`463f4f7`,
2026-05-10) had been disabled for smoothness issues (`f8be880`); this is the
re-enable with measured heights and stable widget state.

### Byte-budgeted caches + delta undo — `325bc45` (2026-06-10)
Diagram and image caches were entry-count LRUs, so a handful of huge rasters
could pin hundreds of MB; both now evict by byte budget. Editor undo stack
switched from full-document snapshots to deltas — undo memory on large docs
drops from O(doc × edits) to O(edits).

## Mindmap interaction

### Layout cache — `5a2eb9a` (2026-06-10)
`build_layout` (full AST walk + label fitting + recursive layout) ran on every
redraw, every arrow key, and every focus change. Now cached in `App` as
`RefCell<Option<(Arc<Vec<MNode>>, Size)>>`, invalidated only when AST, file,
or collapsed-set changes; `view()` pays a refcount bump instead of an O(n)
rebuild.

### Draw batching + projection (initial mindmap ship, `9ea0fc7`, 2026-05-16)
Two render-killers avoided by design: `frame.scale(z)` + `fill_text` makes
iced_wgpu re-rasterize all glyphs every zoom step — replaced with manual
screen-space projection and constant font size; and per-node `Path` allocation
— replaced with one batched Path per style category (edges, fills, borders,
dots). These are invariants: do not reintroduce.

## Hot paths (zero behavior change) — `92d2ccb` (2026-06-10)
- mindmap `draw()`: five full node-list passes merged into one
- render: search query lowercased once per block, not per span
- search: needle lowered once per query, no discarded offset Vec
- sidebar tree: one flatten per keystroke instead of two
- overlays: reuse the just-computed filtered-list length
- vault page: distinct-file count stored at search-done, not per frame

## Folder search

### Searching on every keystroke — MDV-057 (2026-12-22)
File texts stay in memory while the search page is open (up to 128 MB, freed
when it closes; a file is read again when its time or size changes), and files
are scanned on up to 8 threads without lowercasing them again. Measured on a
4-core cloud Linux container, not the M2 above: 5,000 notes, 53 MB, median of
10 or more runs, without the pause for typing.

| Query | Before | After |
|---|---|---|
| `kubernetes` (100 matches) | 578 ms | 22 ms |
| `token refresh` | 597 ms | 43 ms |
| `kubrenetes` (typo: second pass over the words) | 575 ms, no results | 163 ms, corrected |
| `ka` (796,264 matches in every file; before, it stopped at 200) | 78 ms | 115 ms |

The first search on a fresh page reads the files: 66 ms with a warm disk cache.
The cost is memory while the page is open: about 120 MB for this folder.

## Parsing & highlighting

### AST reuse for outline — `dd1eb3b` (2026-06-10)
File open/save/reparse ran the parser and byte-to-line table twice (once for
AST, once for outline sections). Sections now derive from the already-parsed
AST.

### Vault search (⌘⇧F) — `32255a4` (2026-06-02)
Compiled tree-sitter `Query` cached as `Arc<Query>` per language (~30µs/call,
helps all highlighting). Only the match line is highlighted, not context lines
(~6× fewer spans/frame). Files read + scanned concurrently (buffered 16) with
a global result cap.

### Highlight cache — `f0dd9e4`, `1e5dc48`, `a795831` (2026-05-10)
The v0.2 headline: parsing 10k lines took **~10.5s** because the parser
compiled a tree-sitter query per code block. Highlighting moved to a shared
LRU (`HlCache`, capped 64 entries) keyed so hot-reload reparses reuse spans
for unchanged blocks; `Language` cached per name. Parse of the same doc:
**8.1ms** (~99.9% drop).

## Diagrams (Mermaid + DOT) — `3e2447b`, `943a78b`, `75ddd37` (2026-05-16)
Rendered SVGs rasterized off-thread with a render concurrency cap; LRU cache
(now byte-budgeted, see `325bc45`); cache-key collision fix and hot-path clone
removal; short-circuit when priming an already-cached diagram.

## Startup — `55e59b4`, `dc9880f` (2026-05-10)
System font scan (~7.7ms but on the critical path) deferred to first view —
window paints with bundled fonts, fallback table builds lazily after first
frame. `--benchmark-startup` flag records checkpoint timings (`pre_run`
~16µs, `first_view` ~150ms on a small doc). Criterion bench: `cargo bench
--bench cold_start`.

## Measuring

```
cargo bench --bench cold_start          # parse + font-load microbenches
./target/release/rmdv --benchmark-startup
vmmap --summary <pid> | grep "Physical footprint"
```

Footprint measurements use isolated instances (`RMDV_SOCKET=<dir>/rmdv.sock`
makes that path the only IPC endpoint) so a running personal instance isn't
disturbed. `TMPDIR` alone no longer isolates an instance: the stable socket
lives in the user cache directory. Caveat learned the
hard way: footprint ≠ live heap — freed pages linger in malloc caches (see
`ab1c5de`), so always cross-check a "leak" with `malloc_history`/`heap`
before attributing.
