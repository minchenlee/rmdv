# rmdv project backlog

Last triaged: 2026-12-05

## State model

`proposed -> ready -> in_progress -> submitted -> verified -> done`

`blocked` and `deferred` are explicit side states. `done` means the acceptance
contract passed; code or prose merely existing is not sufficient.

## Active tasks

Roadmap order (owner-approved 2026-10-04, re-confirmed 2026-10-05): phases 0–2,
the phase-3 visual pass, the Settings page, and releases v0.8.0 and v0.9.0
have landed. Selectable text and CJK reading (MDV-040) are on `main`; the
v0.10.0 release (MDV-041), v0.10.1 (MDV-044), and v0.11.0 (MDV-048, MDV-049,
MDV-050) are published. The remaining
phase-4 items (MDV-008, MDV-030) run alongside. Phase 5 tasks (MDV-032 to MDV-035) start with
a design for the owner, not code. Sources:
[`MDV-022`](plans/completed/MDV-022-refactor-phases-0-2.md) and
[`MDV-024–028`](plans/completed/MDV-024-028-phase-2-performance.md).

| ID | Priority | State | Outcome | Acceptance | Plan | Blocked by |
| --- | --- | --- | --- | --- | --- | --- |
| MDV-057 | P1 | submitted | Folder search (⌘⇧F) that finds the right note: results while typing, words in any order, `"exact phrase"`, best file first, typo correction, the section each hit is in, and further hits of a file behind "Show more" (Tab). | `vault_search` unit and pointer tests pass; before/after timings recorded in [`docs/performance.md`](performance.md); owner trial on a Mac. | — | — |
| MDV-060 | P1 | submitted | Visual polish across the reader, sidebar, toolbar, welcome page, Settings, finder and shortcut sheet: one type hierarchy, bundled code font, tinted callouts with icons, consistent spacing, corners and key caps. | Unit and pointer tests, including callout contrast on every theme; before/after screenshots at 2x on Linux in One Light and One Dark. | — | — |
| MDV-062 | P1 | submitted | rmdv fits in beside native macOS apps: it follows the system appearance live with a chosen light and dark theme, adds macOS Light/Dark with the system accent colour, holds every bundled theme to contrast floors, and respects window focus, title bar, cursor, menu wording and accessibility conventions. | The items in [ui-quality.md](ui-quality.md) pass; the ones marked **Mac** need an owner trial. | — | Owner Mac trial. |
| MDV-058 | P1 | submitted | Reading without losing your place: files open where they were left, `⌘⇧T` reopens closed tabs, `⌘P` lists recent files first, `⌘⇧O` / `f` / `[ ]` / `{ }` go to headings, links, and neighboring files; the reader gets Space and the arrows when a file opens. | `reading_log` and `pointer_tests::reading` pass; keyboard walk-through on Linux/Xvfb; owner trial on a Mac. | — | — |
| MDV-056 | P1 | submitted | Reach people and pipes: Homebrew cask (own tap) and crates.io packaging, `rmdv export` to self-contained HTML, `rmdv -` reads stdin, `--offline` / `RMDV_OFFLINE` blocks every network fetch (also on a running instance). | Unit tests in `export_html`, `stdin_doc`; CLI tests; export checked in Chromium light/dark; cask renders from `SHA256SUMS` and passes `ruby -c`; `rmdv-iced-selection` packages. Owner creates the tap, `HOMEBREW_TAP_TOKEN`, and publishes to crates.io ([distribution](distribution.md)). | — | Owner accounts for publishing. |
| MDV-055 | P1 | in_review | Read notes exported from other apps: percent-encoded link/image paths (Notion, Apple Notes), Notion `<aside>` callouts and `<details>` toggles (foldable), `> [!note]` callouts, footnotes, `[[wikilinks]]` and `![[image]]` embeds, `==highlights==`, `.csv` as a view-only table (Notion databases), Notion page ids hidden from file names in the UI. | Unit tests in `compat`, `parser`, `app::wiki`, `app::tests`; Xvfb run on a Notion-style vault (links, toggles, CSV row links). Owner trial on macOS. | — | — |
| MDV-045 | P3 | done | Website screenshots: seven uniform full-screen-size captures (1470x956 logical, 2x) in a window frame with shadow; plain hero. | Before/after shown to the owner; deployed by the owner (rmdv-site `34037c9a`, 2026-10-18). Merged at `2fd7e5f`. | — | — |
| MDV-046 | P3 | proposed | Re-test cold start and parse numbers on a quiet machine (v0.8.0 claims). | Recorded numbers next to the v0.8.0 claims; docs flag cleared or corrected. | — | Quiet machine. |
| MDV-047 | P3 | proposed | Promo videos: README GIF and an agent-scenario short clip. | Owner records with the manual tour; files stored and linked. | — | Owner recording time. |
| MDV-043 | P3 | proposed | The website returns a blank 404 for unknown URLs instead of `404.html`. | Unknown path serves `404.html` with status 404. | — | — |
| MDV-019b | P2 | proposed | Theme Studio on the Settings page: custom-theme editing, `Import Theme…`, and the website theme gallery/composer (the pre-split candidate is reference only). | Design after MDV-019 lands. | — | — |
| MDV-038 | P3 | proposed | After `goto`, a table row clipped at the viewport top sometimes renders without text (seen in screenshots on both pre- and post-MDV-031 builds). | Reproduce with the IPC harness, find the cause, and fix or record a bounded limitation. Not reproduced on Linux/Xvfb (2026-12-05: 100 `goto` positions and 60 `j` steps over tables); needs a macOS capture. 2026-12-22: reproduced on Linux/Xvfb in an 800-row table (8 of 40 screenshots on `c6b2ec3`, 0 of 40 with MDV-061) and on macOS (6 of 20, 0 of 20 with MDV-061). The cause is unknown; close once MDV-061 has been in use for a while. 2026-12-22, later: with MDV-061 a short table was still blank in 47 of 109 `rmdv screenshot` captures taken 0.6 s after opening a file, on `7a4f0f4` and on MDV-062 alike. X11 captures of the same window had the text every time (36 of 36, including 3 taken just before a blank `rmdv screenshot`), so on Linux it looks like a fault in the capture path, not on screen. | — | — |
| MDV-008 | P2 | in_progress | Clippy baseline, then tighten lint by lint. (The rustfmt half landed in PR #28.) The baseline gate landed in PR #91: `scripts/clippy-baseline.sh` and `clippy-baseline.txt` (157 warnings in 31 lints), CI job `Clippy baseline` fails when any lint count grows. | Each tightening PR is lint-only with no behavior diff and lowers the baseline. | — | — |
| MDV-030 | P2 | proposed | Consolidate HTTP/TLS dependencies (reqwest 0.12 → 0.13 alongside liteparse; evaluate dropping `aws-lc-sys`). | Build, tests, update check, and remote-image fetch unchanged; dependency count and build time measured. | — | The resvg 0.45/0.47 split needs iced and mermaid git revs; known cost. |
| MDV-061 | P1 | in_review | Long lists, tables, code blocks, and JSON files scroll as smoothly as short notes; Chinese prose no longer stalls while it is shaped. | `cargo bench --bench reader_frame` before/after in [performance.md](performance.md); `app::long_block_tests`, `row_window`; same picture as before at eight positions of a mixed note under Xvfb. Owner trial on macOS. | — | — |
| MDV-002 | P2 | ready | Bound syntax-highlight cache memory by bytes (search results were bounded by PR #30 and #33). | `HlCache` source/total-byte budget with focused tests and measured evidence. | [`MDV-002`](plans/active/MDV-002-search-highlight-memory-bounds.md) | — |
| MDV-035 | P3 | proposed | Generalize the repeated begin/invalidate/is_current request guards into one `RequestSlot<T>`. | Design approved by the owner before code. | — | Core contract (request-identity guards). |
| MDV-003 | P2 | ready | Explain image-only PDFs instead of rendering an unexplained blank document. | Empty-text extraction reaches a clear OCR-disabled state; text PDFs remain unchanged; tests pass. | [`MDV-003`](plans/active/MDV-003-image-only-pdf-feedback.md) | OCR implementation is explicitly excluded. |
| MDV-005 | P2 | proposed | Determine whether native screenshot capture can include Zen `text_editor` content reliably. | Reproducible A/B captures classify the limitation and either land a tested fix or record a bounded platform limitation. | [`MDV-005`](plans/active/MDV-005-zen-screenshot-coverage.md) | Native macOS UI harness and active-app identity required. |

## Deferred

| ID | Priority | Reason | Revisit trigger |
| --- | --- | --- | --- |
| MDV-007 | P2 | One directory with more than 10,000 immediate entries is still truncated inside that directory. Budget exhaustion across siblings, the case the owner actually hit in `~/Documents`, was fixed in PR #43: a folder the budget skipped is scanned on its own when expanded. | A real directory with >10k immediate entries that hides needed files, or a bounded paging proposal with measurements. |

## Recently completed

| ID | Outcome | Evidence route |
| --- | --- | --- |
| MDV-052 | Multi-file tabs (#90) replace Quick Slots: one tab list down the left panel for every workspace, restored at launch with each reading position; ⌘⇧[ / ⌘⇧] and ⌘1–9 switch, drag or ⌘⌥↑ / ⌘⌥↓ reorder, at most 64 tabs. | PR #97 (`5a72857`, follow-ups #99, #101, #103–#106, #108), closes #90. Accepted by the owner on macOS 2026-12-05. To ship in v0.12.0. |
| MDV-053 | Smooth scrolling: keys, outline clicks, `goto` and find glide; far jumps slide 240–420 ms; Space/Page scroll the view height less 64 px; ⌘+wheel scrolls; Settings → Reading → Smooth scrolling. | PR #109 (`24d0172`); `smooth_scroll` tests and `pointer_tests::glide`. Accepted by the owner on macOS 2026-12-05. To ship in v0.12.0. |
| MDV-054 | Link hover preview card for local Markdown links and headings; ⌘-click opens the note in a new tab; Settings → Reading → Link previews. | PR #109 (`24d0172`); `link_preview` and `link_hover` tests. Accepted by the owner on macOS 2026-12-05. To ship in v0.12.0. |
| MDV-042 | `goto` / `open --section` land the target at the top of the view, and block lines in files with front matter count from the top of the file. | PR #109 (`24d0172`); `pointer_tests::goto` and `sections::tests::section_lines_count_the_front_matter` fail on the old code. To ship in v0.12.0. |
| MDV-033 | Block ids stay stable across reparses of the same file: heights, folds and mind-map collapse survive inserts above them, an edited block re-measures, and a reload keeps the reading position. | [`docs/plans/completed/MDV-033-stable-block-ids.md`](plans/completed/MDV-033-stable-block-ids.md), PR #107. Accepted by the owner 2026-12-05. |
| MDV-032 | Files of 64 KB or more are parsed and highlighted off the UI thread, guarded by `prepare_generation`. | [`docs/plans/completed/MDV-032-off-thread-parse.md`](plans/completed/MDV-032-off-thread-parse.md), PR #107. Accepted by the owner 2026-12-05. |
| MDV-034 | Diagrams render near the viewport (and in the mind-map panel) only, at most 4 in flight, with LRU recency for visible ones. | [`docs/plans/completed/MDV-034-lazy-diagrams.md`](plans/completed/MDV-034-lazy-diagrams.md), PR #107. Accepted by the owner 2026-12-05. |
| MDV-009 | Closed as superseded: Full Mindmap and document Mindmap already zoom by pinch, ⌘+scroll, and keyboard about the pointer, clamped to 0.2–4×, with Zoom to Fit and Actual Size; this shipped with MDV-048 in v0.11.0. The historical commit `46e3a6b` is no longer in the repository. | `src/mindmap.rs` (`set_zoom_about`, `ZOOM_MIN`/`ZOOM_MAX`, `ZoomCommand`), [`docs/plans/completed/MDV-009-mindmap-zoom-controls-integration.md`](plans/completed/MDV-009-mindmap-zoom-controls-integration.md). Checked 2026-12-05 on `main@33f3ee2`. |
| MDV-006 | Closed as obsolete: the KB-hints spec was deleted with the superpowers documents (PR #88), the Zoom status claim survives only in `docs/status-history/`, and `docs/performance.md`'s measured-heights note matches the current virtual scroll. | [`docs/plans/completed/MDV-006-stale-documentation-reconciliation.md`](plans/completed/MDV-006-stale-documentation-reconciliation.md). Checked 2026-12-05 on `main@33f3ee2`. |
| MDV-004 | Full Mindmap is discoverable: README features and shortcut table list `⌘⇧M`, and the in-app shortcut sheet has "Full Mindmap Mode". | `README.md` (Full Mindmap entries), `src/app/view/overlays.rs` (`sheet_action("⌘⇧M", …)`), [`docs/plans/completed/MDV-004-full-mindmap-discoverability.md`](plans/completed/MDV-004-full-mindmap-discoverability.md). Checked 2026-12-05 on `main@33f3ee2`. |
| MDV-050 | Reading width presets in the reader chrome (external PR #84). Published in v0.11.0. | PR #84 (`9c48eab`), tag `v0.11.0` (`ff1520d`), [`docs/releases/v0.11.0-release-notes.md`](releases/v0.11.0-release-notes.md). |
| MDV-049 | Mermaid diagrams rendered by Merman (dagre layout) to look like Mermaid.js (external PR #82). Published in v0.11.0. | PR #82 (`d76d058`), tag `v0.11.0` (`ff1520d`), [`docs/releases/v0.11.0-release-notes.md`](releases/v0.11.0-release-notes.md). |
| MDV-048 | Smooth pointer support: every flow works with the mouse or trackpad, keyboard shortcuts unchanged. Owner-accepted on the P8c trial. Published in v0.11.0. | PRs #70–#79 and #81 (`main` at `8d8b9eb`), tag `v0.11.0` (`ff1520d`), [`docs/plans/completed/MDV-048-pointer-support.md`](plans/completed/MDV-048-pointer-support.md). |
| MDV-044 | Full Mindmap lists a folder's direct files and folders up to 10,000 items; folders over 2,000 items open in pages behind `More (N left)`. Published in v0.10.1. | PR #69 (`a72381f`), tag `v0.10.1` (`09d6394`), Release run 39197195676, [`docs/releases/v0.10.1-release-notes.md`](releases/v0.10.1-release-notes.md). |
| MDV-041 | Published rmdv v0.10.0 (selectable text, cross-block copy, CJK reading); release notes follow the new template. | Tag `v0.10.0` (`9e876c0`), Release run 39039978898, [`docs/plans/completed/MDV-041-release-v0.10.0.md`](plans/completed/MDV-041-release-v0.10.0.md). |
| MDV-040 | Selectable text: drag, double-click, triple-click, ⌘A and ⌘C in the reader and the data view; one drag can cross blocks (visible range); ⌘C works under non-Latin input sources; CJK reading with bundled Noto Sans TC, taller CJK lines, and squeezed full-width punctuation. Owner-accepted on a trial build. | `main@d53f0a3`; cross-block drag is vendored `iced_selection` plus `src/select_scope.rs` (see `vendor/iced_selection/VENDORED.md`). |
| MDV-039 | Published rmdv v0.8.0. | [`docs/plans/completed/MDV-039-release-v0.8.0.md`](plans/completed/MDV-039-release-v0.8.0.md) and [`docs/releases/v0.8.0-release-notes.md`](releases/v0.8.0-release-notes.md). |
| v0.9.0 | Published rmdv v0.9.0 (rounded tables, Notion-like typography and Line spacing, Quick Slot assign and confirm). | Tag `v0.9.0` (`2a78558`), release run 38896180016; [`docs/releases/v0.9.0-content-pack.md`](releases/v0.9.0-content-pack.md). |
| MDV-021 | Release workflow fails closed: DMG containers signed, notarized, stapled, and Gatekeeper-checked; every artifact required and checksummed; `dry_run` dispatch mode. | PR #55 (`57badd8`); dry run 37559928672 green (app and DMG `accepted source=Notarized Developer ID`, no release created). |
| MDV-019 | Settings page (`⌘,`): every preference on one keyboard-driven page, with restart for glass; owner-accepted. | PR #54 (`4204211`) and [`docs/plans/completed/MDV-019-settings-page.md`](plans/completed/MDV-019-settings-page.md). |
| MDV-037 | Optional macOS window glass (Off / Sidebar / Window, opacity 60–90%); owner-accepted. | PR #51 (`f522cf1`). |
| MDV-031 | Visual refinement: derived overlay tokens, a 6/10/16 radius ladder with elevation, light-theme contrast fixes, a code-block recipe, and an opt-in Soft syntax option; owner-approved. | PR #47 and [`docs/plans/completed/MDV-031-visual-refinement.md`](plans/completed/MDV-031-visual-refinement.md). |
| MDV-036 | A bare directory launch argument opens the workspace without a "Couldn't open file" card. | [PR #45](https://github.com/minchenlee/rmdv/pull/45), squash `3909cfa`. |
| MDV-024–028 | Phase-2 performance round (sidebar rows, editor keystroke, local images, window events, mindmap animation) plus two acceptance fixes (⌘Z undo/scroll, lazy scan of budget-skipped folders); owner-accepted on device. | PRs #37–#43 and [`docs/plans/completed/MDV-024-028-phase-2-performance.md`](plans/completed/MDV-024-028-phase-2-performance.md). |
| MDV-029 | CI runs Linux and macOS tests plus a Windows check on PRs, gates release builds on tests, reports `cargo audit`, and caches PDFium. | PR #36 and [`docs/plans/completed/MDV-029-ci-coverage-and-release-gates.md`](plans/completed/MDV-029-ci-coverage-and-release-gates.md). |
| MDV-023 | Removed dead `first_frame_at` and the six Full Mindmap `expect("checked above")` panics. | PR #35 and [`docs/plans/completed/MDV-023-phase-1-leftovers.md`](plans/completed/MDV-023-phase-1-leftovers.md). |
| MDV-022 | Refactor phases 0–2 first wave: safety fixes, `src/app/` split with design tokens, vault-search, file-finder, and in-document search performance, and theme persistence; owner-accepted on device. | PRs #28–#33 and [`docs/plans/completed/MDV-022-refactor-phases-0-2.md`](plans/completed/MDV-022-refactor-phases-0-2.md). |
| MDV-017 | Workspace Quick Slots merged after a clean port onto `main`. | [PR #26](https://github.com/minchenlee/rmdv/pull/26), squash `1b3b94b`. |
| MDV-010 | Closed by archival: the owner aligned local `main` to `origin/main@1244e4c`; old local-only commits stay on `archive/main-before-sync-20261004`. | [`docs/plans/completed/MDV-010-local-main-reconciliation.md`](plans/completed/MDV-010-local-main-reconciliation.md). |
| MDV-020 | Published and live-verified rmdv v0.7.0 with native smoke, exact-head review/CI, nine verified release assets, signed/notarized macOS apps, and an authenticated production site deployment. | [`docs/plans/completed/MDV-020-release-v0.7.0.md`](plans/completed/MDV-020-release-v0.7.0.md) and [`docs/releases/v0.7.0-content-pack.md`](releases/v0.7.0-content-pack.md). |
| MDV-001 | Proved the Windows MSVC no-default-features build and NSIS package on exact v0.7.0 source; the downloadable app and setup executables are non-empty and match published SHA-256 values. | [`docs/plans/completed/MDV-001-windows-build-verification.md`](plans/completed/MDV-001-windows-build-verification.md). |
| MDV-018 | Added reviewed Document Mindmap depth folding for Markdown, JSON, YAML, and TOML; PR #23 merged and exact-head Linux CI passed. | [`docs/plans/completed/MDV-018-document-mindmap-depth-folding.md`](plans/completed/MDV-018-document-mindmap-depth-folding.md). |
| MDV-016 | Reconciled the static website shortcut reference with current Rust bindings, clarified the two-step fold chord, and added a drift-failing contract check. | [`docs/plans/completed/MDV-016-site-shortcut-contract.md`](plans/completed/MDV-016-site-shortcut-contract.md). |
| MDV-015 | Moved the animated ASCII wordmark from the hero into a dark terminal-style `[EOF]` footer that closes the page without competing with the product introduction. | [`docs/plans/completed/MDV-015-ascii-terminal-footer.md`](plans/completed/MDV-015-ascii-terminal-footer.md). |
| MDV-013 | Restored the animated ASCII `rmdv` wordmark as a responsive README pane inside the preferred Impeccable landing-page variant. | [`docs/plans/completed/MDV-013-ascii-wordmark-restoration.md`](plans/completed/MDV-013-ascii-wordmark-restoration.md). |
| MDV-012 | Preserved the first landing redesign, restored the original, and produced a separately reviewable Impeccable product-workspace variant with static and responsive browser acceptance. | [`docs/plans/completed/MDV-012-impeccable-site-variant.md`](plans/completed/MDV-012-impeccable-site-variant.md) and named Git stash identities. |
| MDV-C001 | Full Mindmap and Zen editing merged through PR #8. | [PR #8](https://github.com/minchenlee/rmdv/pull/8), squash `a8f8348`, and [`docs/status-history/2026-07-18-pre-control-plane-project-status.md`](status-history/2026-07-18-pre-control-plane-project-status.md). |
| MDV-C002 | CJK emphasis regression line merged through PR #7. | Remote `main` history and archived status. |
| MDV-C003 | v0.4.0 PDF release completed. | Tag `v0.4.0` and [`docs/v0.4.0-release-audit.md`](v0.4.0-release-audit.md). |

## Triage contract

- Keep stable IDs when tasks move state or priority.
- One task owns one observable outcome; split work when acceptance or authority
  boundaries differ.
- Add an active plan before a task becomes `in_progress`.
- Move accepted plans to `docs/plans/completed/` and keep only a short routing
  row here.
