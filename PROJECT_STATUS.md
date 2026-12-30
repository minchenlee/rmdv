# rmdv — project status

Last verified: 2026-12-30 (Asia/Taipei), against `origin/main@acc7302`
Stale after: 7 days
Canonical repository: `~/Documents/GitHub/mdv`
Expected branch / HEAD / PR: start new work from the live `origin/main`.
Release in progress: `v0.14.1`. It is published once the tag and the GitHub
release `v0.14.1` exist; check both. It holds the marks of other note apps on the
editable page (MDV-081, #170), smooth jumps and the swipe there (MDV-083, #164
and #171), wide tables that scroll sideways (MDV-091, #174), diagram labels and PDFs without text (MDV-082
and MDV-003, #161), text in zoomed SVG images (MDV-089, #165), and the fixes to
`rmdv.exe` with the winget manifest (MDV-088, #160); notes:
[`docs/releases/v0.14.1-release-notes.md`](docs/releases/v0.14.1-release-notes.md).
Release before it: `v0.14.0` → `de0a6a3` (2026-12-24, Release run 51632608635).
`Cargo.toml` on `main` is `0.14.1`.
Authority: This is a routing snapshot. Verify Git, GitHub, runtime identity, and
manual evidence before mutation.

## Current outcome

- The previous snapshot (v0.14.0) is archived in
  [`docs/status-history/2026-12-24-v0.14.0-project-status.md`](docs/status-history/2026-12-24-v0.14.0-project-status.md).
- The website text on `main` describes v0.14.1. Deploy it only after the
  release is published: its download links name v0.14.1. Check the live site
  for what is deployed.
- Each release adds an entry at the top of both changelog pages.

## Live workstreams

- `MDV-051` WYSIWYG editing: the only view for Markdown that rmdv can save.
  Left: M6, `.tex` files.
- `MDV-056` distribution: the Homebrew cask is served from
  `minchenlee/homebrew-tap`; both crates go to crates.io from the v0.14.1 tag.
- `MDV-088` Windows: the owner submits the winget manifest after v0.14.1 is
  published, and picks a way of signing later.
- Waiting for the v0.14.1 tag before they merge: #163, #166, #168, #169, #173.

## Human decisions / blockers

- Merges, tags, releases, and deployments need explicit owner authority per
  action. Pushing branches and opening PRs after verification is authorized for
  roadmap work.
- Visual work needs owner acceptance on device; batch it into one verify
  build per round.
- `MDV-035` still starts with a design for the owner.
- crates.io: the owner decided to publish both crates with v0.14.1
  ([`docs/distribution.md`](docs/distribution.md)).
- GitHub Actions: the repo is public and uses standard runners only, which do
  not consume the owner's (exhausted) private-repo minutes. Keep it that way.
- Website deploys run locally with `wrangler deploy` by the owner;
  `tests/workflows.rs` fails if `deploy-site` gains any trigger other than
  `workflow_dispatch`.
- Release dispatches default to `dry_run: true`; a real release needs
  `dry_run: false` and owner authority.
- Stale remote branches (see below) need the owner's go-ahead before deletion.

## Next safe actions

1. Publish v0.14.1, check that the Homebrew tap follows, then deploy the
   website.
2. Publish the crates and submit the winget manifest.
3. Check `MDV-043` (404 page) on the live site.

## Verification state

### Verified now (2026-12-30)

- #160, #161, #162, #164, #165, #167, #170, #171, #172 and #174 are in; `Cargo.toml`
  version is `0.14.1`.
- The owner tried the jumps, the swipe and the note-app marks in trial builds
  on macOS.

### Not verified / follow-up

- The console window fix was tried on Windows Server 2025 only. Windows 10 and
  Windows 11 before 24H2 may flash a window at the start.
- The change marks and the older encodings were not tried by hand on Windows;
  the encodings not on macOS either.
- The x86_64, Linux, and Windows installers were not opened by hand.
- WYSIWYG keystroke time was not measured on a Mac. In release builds on a
  4-core cloud machine the medians were 1.1–2.1 ms in a 9,468-line file,
  against a budget of 1 ms.
- `MDV-044`: the >10,000-item behavior is inferred from source, not tested on
  a real folder.
- `MDV-038`: a table row clipped at the viewport top can render without text
  after `goto`; not reproduced on screen since MDV-061.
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
