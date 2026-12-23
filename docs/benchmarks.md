# rmdv benchmarks

Hardware: MacBook Pro (Apple M2), macOS 26.1
Build: `cargo build --release` at v0.2.0
Date: 2026-05-10

## Cold start

Measured by `rmdv --benchmark-startup`. Median of 5 runs. All deltas are from process entry.

| Checkpoint | Time |
|---|---|
| `pre_run` — argv parsed, window settings built, just before `iced::application().run_with()` | ~16 µs |
| `first_view` — first `App::view()` call (window can paint) | ~150 ms |
| `fonts_loaded` — system font scan complete (runs lazily after first paint) | ~157 ms |

These are v0.2.0 numbers. Since MDV-071 the system fonts are scanned once, on a thread started before the window, and `fonts_loaded` marks when the first view has them.

`first_view < fonts_loaded` because v0.2 defers `load_system_fonts` to the first frame, so the window appears with bundled fonts (Inter, JetBrains Mono, Lucide) and the system-font fallback table is built lazily on the render thread.

## Parse + highlight

Criterion: `cargo bench --bench cold_start`.

| Workload | Median |
|---|---|
| `parse_10k_lines` (~1 MB synthetic markdown, parse only — highlight is lazy) | 8.1 ms |
| `font_system_load_system_fonts` (one-time, deferred to first view) | 7.7 ms |

MDV-032 (2026-12-05, cloud Linux container, not the M2 above, so compare within the row set): `parse_10k_lines` 14.2 ms, `prepare_10k_lines_cold_highlight` 18.7 ms, `prepare_10k_lines_warm_highlight` 20.3 ms. `prepare` = parse + highlight + byte→line table + outline + content keys, what the reader installs; files ≥ 64 KB now run it off the UI thread.

Highlighting moved out of parser in v0.2 (`HlCache` LRU). Re-parses on hot reload reuse cached spans for unchanged code blocks. Before this change, parsing 10k lines took ~10.5 s because the parser invoked `tree-sitter::Query::new` per code block; isolating highlighting to a cached step dropped that ~99.9%.

## Virtual scrolling

The renderer is viewport-aware: only blocks intersecting the visible viewport (plus 5-block padding) are turned into widgets, with cumulative spacers above/below for elided regions. Memory and per-frame work stay roughly constant regardless of document length.

Block heights use a cheap estimator (line-count × line-height with a per-block-type lookup). Measured-height feedback from the rendered widgets is not yet wired in for v0.2 — the estimate is sufficient for paragraphs/code/tables but can drift on documents with large images or unusual wrap behaviour. Real measurement plumbing is a v0.3 follow-up; today's spacer math is estimate-only.

Since MDV-061 the rows inside one long list, table, or code block are windowed the same way, with measured heights; numbers in [performance.md](performance.md).

## Reproducing

    cargo bench --bench cold_start
    cargo bench --bench reader_frame              # cold start, open, scroll, resize, find, reload, edit, type, and heap per kind of document
    cargo bench --bench reader_frame -- list      # only matching documents
    RMDV_BENCH_FILE=note.md cargo bench --bench reader_frame
    ./target/release/rmdv --benchmark-startup
