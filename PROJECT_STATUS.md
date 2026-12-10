# rmdv — project status

Last verified: 2026-12-06 (Asia/Taipei), against `origin/main@a566662`
Stale after: 7 days
Canonical repository: `~/Documents/GitHub/mdv`
Expected branch / HEAD / PR: start new work from the live `origin/main`.
Latest published release: `v0.12.0` → `a566662` (2026-12-06, Release run
47592735489). It shipped multi-file tabs (MDV-052, #97), smoother open and
scroll (MDV-032/033/034, #107), smooth scrolling, link previews and the
`goto` fix (MDV-053/054/042, #109), the preview panel (#95) and the
Simplified Chinese font fix (#94); notes:
[`docs/releases/v0.12.0-release-notes.md`](docs/releases/v0.12.0-release-notes.md).
`Cargo.toml` on `main` is `0.12.0`.
Authority: This is a routing snapshot. Verify Git, GitHub, runtime identity, and
manual evidence before mutation.

## Current outcome

- `v0.12.0` is published with macOS (aarch64, x86_64), Linux AppImage and
  Windows assets, `latest.json` and `SHA256SUMS`. The previous snapshot
  (v0.11.0, last verified 2026-12-05) is archived in
  [`docs/status-history/2026-12-05-v0.11.0-project-status.md`](docs/status-history/2026-12-05-v0.11.0-project-status.md).
- Site version strings (`site/index.html`, `site/llms.txt`,
  `site/sitemap.xml`) say v0.12.0 on `main` (#111, `f2a203f`). The site was
  deployed from `f2a203f` with local `wrangler deploy` on 2026-12-07 (version
  `b22aa9e5`); rmdv.mclee.dev, `llms.txt` and `sitemap.xml` show v0.12.0.

## Live workstreams

- `MDV-051` WYSIWYG editing: draft PR #98 (`feat/wysiwyg`, head `9701889`).
  M1–M5 implemented, plus the owner's M5 trial feedback. Not in v0.12.0. M5
  waits for an owner trial on a Mac and the gate-3 keystroke timing there.
  Open owner decision: the label of the ⌘E "Edit" button (it opens Zen source
  mode).
- Ready P2 backlog items with active plans: `MDV-002` (byte-bounded
  `HlCache`) and `MDV-003` (image-only PDF feedback).

## Human decisions / blockers

- Merges, tags, releases, and deployments need explicit owner authority per
  action. Pushing branches and opening PRs after verification is authorized for
  roadmap work.
- Visual work needs owner acceptance on device; batch it into one verify
  build per round.
- Phase-5: `MDV-032`, `MDV-033`, `MDV-034` done (PR #107, 2026-12-05); `MDV-035` still starts with a design for the owner.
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
2. Pick the next ready P2 item (`MDV-003` or `MDV-002`).

## Verification state

### Verified now (2026-12-06)

- `origin/main` is `a566662` (merge of #110); annotated tag `v0.12.0` points
  at `a566662`; `Cargo.toml` version is `0.12.0`.
- Release run 47592735489 (tag push) succeeded; the GitHub release `v0.12.0`
  is published (not a draft) and is the latest release.
- Open PRs: #98 only (draft). Open issues: none.

### Not verified / follow-up

- The x86_64, Linux, and Windows installers of recent releases were checked by
  SHA-256 only, not opened.
- `MDV-044`: the >10,000-item behavior is inferred from source, not tested on
  a real folder.
- `MDV-038`: a table row clipped at the viewport top can render without text
  after `goto` (pre-existing; not reproduced on Linux/Xvfb, needs a macOS
  capture).
- Cold start and parse numbers still need a quiet-machine re-run (`MDV-046`).

### Stale remote branches (listed 2026-12-05, not re-checked)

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
