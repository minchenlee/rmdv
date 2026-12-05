# rmdv — project status

Last verified: 2026-12-05 (Asia/Taipei), against `origin/main@e99f9f6`
Stale after: 7 days
Canonical repository: `~/Documents/GitHub/mdv`
Expected branch / HEAD / PR: start new work from the live `origin/main`.
Latest published release: `v0.11.0` → `ff1520d` (2026-11-11, Release run
42962700100). It shipped MDV-048 pointer support, #82 (Merman Mermaid
renderer) and #84 (reading width presets); notes:
[`docs/releases/v0.11.0-release-notes.md`](docs/releases/v0.11.0-release-notes.md).
`Cargo.toml` on `main` is `0.11.0`.
Authority: This is a routing snapshot. Verify Git, GitHub, runtime identity, and
manual evidence before mutation.

## Current outcome

- `v0.11.0` is published. The previous snapshot (v0.10.1, last verified
  2026-10-26) is archived in
  [`docs/status-history/2026-10-26-v0.10.1-project-status.md`](docs/status-history/2026-10-26-v0.10.1-project-status.md).
- Merged to `main` after `v0.11.0`, not released:
  - #91 Clippy baseline gate and UI-free architecture test (`Clippy baseline`
    is now a required check).
  - #92 AGENTS.md: changes reach `main` only through a PR with green checks.
  - #94 bundled Noto Sans SC subset for Simplified hanzi missing from TC.
  - #95 image and diagram previews in a centered panel (supersedes external
    PR #83, closed unmerged).
  - #96 `tests/workflows.rs` keeps `deploy-site` manual-only; PR template with
    What changes / Verification / Risk.
  - #88 removed the superpowers documents and their links.
- External PR #93 (Windows diagram text and `[diagram]` theme) was closed
  unmerged on 2026-11-27.

## Live workstreams

- `MDV-051` WYSIWYG editing: draft PR #98 (`feat/wysiwyg`, head `c4315e2`).
  M1–M5 implemented. CI: `Tests / Linux tests` and `Tests / macOS tests` fail
  (partly timing and font tests); Clippy, Linux x86_64 and Windows check pass.
  M5 waits for an owner trial on a Mac and the gate-3 keystroke timing there.
  Open owner decision: the label of the ⌘E "Edit" button (it opens Zen source
  mode).
- `MDV-052` multi-file tabs (issue #90): draft PR #97 (`feat/tabs-90`) replaces Quick
  Slots with tabs in the left panel. Owner trial feedback merged via #99 (each
  opened file gets its own tab, ⌘⇧[ / ⌘⇧] switch tabs). Old `quick_slots`
  preferences are kept in the file but not read. Waits for owner review.
- Ready P2 backlog items with active plans: `MDV-002` (byte-bounded
  `HlCache`), `MDV-003` (image-only PDF feedback), `MDV-004` (Full Mindmap
  discoverability), `MDV-006` (stale documentation reconciliation), `MDV-009`
  (Mindmap zoom controls on merged Full Mindmap).

## Human decisions / blockers

- Merges, tags, releases, and deployments need explicit owner authority per
  action. Pushing branches and opening PRs after verification is authorized for
  roadmap work.
- Visual work needs owner acceptance on device; batch it into one verify
  build per round.
- Phase-5 tasks (`MDV-032`–`MDV-035`) start with a design for the owner.
- GitHub Actions: the repo is public and uses standard runners only, which do
  not consume the owner's (exhausted) private-repo minutes. Keep it that way.
- Website deploys run locally with `wrangler deploy` by the owner;
  `tests/workflows.rs` fails if `deploy-site` gains any trigger other than
  `workflow_dispatch`.
- Release dispatches default to `dry_run: true`; a real release needs
  `dry_run: false` and owner authority.
- Stale remote branches (see below) need the owner's go-ahead before deletion.

## Next safe actions

1. Get PR #98 tests green on Linux and macOS; owner trials M5 on a Mac.
2. Owner reviews and trials PR #97 (tabs), then decides on merge.
3. Pick the next ready P2 item (`MDV-002`, `-003`, `-004`, `-006`, `-009`).

## Verification state

### Verified now (2026-12-05)

- `origin/main` is `e99f9f6` (merge of #88); tag `v0.11.0` points at
  `ff1520d`; `Cargo.toml` version is `0.11.0`.
- Open PRs: #97 and #98 only, both draft. Open issues: #90 only.
- Check runs on PR heads: #97 `1aab398` all green; #98 `c4315e2` Linux and
  macOS tests red, other checks green.

### Not verified / follow-up

- `docs/BACKLOG.md` still lists `MDV-049` and `MDV-050` as `submitted` with
  "Rebase onto `8d8b9eb`", and `MDV-048` as "Not released"; all three shipped
  in `v0.11.0`. `MDV-008` (Clippy baseline) may be done by #91. Reconcile in a
  backlog PR.
- Whether the v0.11.0 website is deployed was not checked.
- The x86_64, Linux, and Windows installers of recent releases were checked by
  SHA-256 only, not opened.
- `MDV-044`: the >10,000-item behavior is inferred from source, not tested on
  a real folder.
- `MDV-038`: a table row clipped at the viewport top can render without text
  after `goto` (pre-existing). `MDV-042`: `goto` stops about one block high.
- Cold start and parse numbers still need a quiet-machine re-run (`MDV-046`).

### Stale remote branches

Fully merged into `main` (safe to delete once the owner agrees):
`chore/slop-tidy-1204`, `codex/release-v0.9.0`, `docs/mdv-048-done`,
`docs/remove-superpowers`, `docs/v0110-published`, `feat/cjk-reading`,
`feat/cross-block-select`, `feat/pointer-p1`–`p8`, `feat/pointer-p8b`,
`feat/pointer-p8c`, `feat/pointer-polish`, `feat/table-rounded`,
`feat/text-select`, `release/v0.11.0`.

Content already on `main` by squash or cherry-pick (`git cherry` shows no
unapplied commits, or the PR merged): `feat/quick-slot-confirm`,
`feat/typography-notion`, `fix/mindmap-not-indexed` (PR #69).

Unmerged, no PR; the owner decides whether to keep or archive:
`chore/rename-rmdv` (2026-06-14), `seo-all100` (2026-06-15),
`codex/fix-site-deploy` (2026-07-18),
`codex/terminal-environment-compat` (2026-08-16), `codex/quick-slots`
(2026-09-02), `codex/mindmap-font-build` (2026-10-07),
`codex/v080-fixes-test` (2026-10-08), `codex/demo-f2` (2026-10-15, 6
commits), `claude/tender-mayer-alsia3` (2026-12-01, based on `94195c6`).

## Routes

- Product contract: [`PRODUCT.md`](PRODUCT.md)
- User-facing overview: [`README.md`](README.md)
- Backlog: [`docs/BACKLOG.md`](docs/BACKLOG.md)
- Active plans: [`docs/plans/active/`](docs/plans/active/)
- Completed plans: [`docs/plans/completed/`](docs/plans/completed/)
- Release records: [`docs/releases/`](docs/releases/)
- Status history: [`docs/status-history/`](docs/status-history/)
- Module map: [`src/AGENTS.md`](src/AGENTS.md)

## Update contract

- Start: read the effective `AGENTS.md` chain and this file, then verify Git,
  GitHub, runtime identity, and the selected task's active plan.
- During work: keep one accountable lead and one active writer per mutable
  artifact; preserve unrelated dirty work and authority boundaries.
- End: update only facts and evidence changed by the session, advance task state
  only to the level proven, and keep no more than three next safe actions here.
- Move completed plans to `docs/plans/completed/` and chronological narrative to
  `docs/status-history/`; do not grow this file back into a work diary.
