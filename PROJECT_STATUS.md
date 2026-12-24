# rmdv — project status

Last verified: 2026-12-24 (Asia/Taipei), against `origin/main@3e46c80`
Stale after: 7 days
Canonical repository: `~/Documents/GitHub/mdv`
Expected branch / HEAD / PR: start new work from the live `origin/main`.
Latest published release: `v0.13.0` → `8fd75d9` (2026-12-24, Release run
51500356847). It shipped WYSIWYG editing (MDV-051, #98), crash safety and the
install script (MDV-066, #136), remembered reading positions (MDV-058/067),
folder search (MDV-057), the macOS look (MDV-062), note-app compatibility
(MDV-055/068) and faster scrolling and editing (MDV-061/071); notes:
[`docs/releases/v0.13.0-release-notes.md`](docs/releases/v0.13.0-release-notes.md).
`Cargo.toml` on `main` is `0.13.0`.
Authority: This is a routing snapshot. Verify Git, GitHub, runtime identity, and
manual evidence before mutation.

## Current outcome

- `v0.13.0` is published with macOS (aarch64, x86_64), Linux AppImage and
  Windows assets, `latest.json` and `SHA256SUMS`. The previous snapshot
  (v0.12.0, last verified 2026-12-06) is archived in
  [`docs/status-history/2026-12-06-v0.12.0-project-status.md`](docs/status-history/2026-12-06-v0.12.0-project-status.md).
- The rebuilt website (MDV-069, #134) names v0.13.0. Until the next release,
  deploy it from `e360e42`: since #147 the shortcut table on `main` lists
  `⌘⇧E`, which v0.13.0 does not have. Check the live site for what is deployed.

## Live workstreams

- `MDV-051` WYSIWYG editing: published and on by default (`RMDV_WYSIWYG=0`
  turns it off). Next: the removal of the reading mode.
- `MDV-076` source view: `⌘⇧E` replaces the Zen editor. It is on `main` (#147)
  and not in v0.13.0.
- `MDV-056` distribution: the Homebrew tap and crates.io are not live.
- Ready P2 backlog items with active plans: `MDV-002` (byte-bounded
  `HlCache`) and `MDV-003` (image-only PDF feedback).

## Human decisions / blockers

- Merges, tags, releases, and deployments need explicit owner authority per
  action. Pushing branches and opening PRs after verification is authorized for
  roadmap work.
- Visual work needs owner acceptance on device; batch it into one verify
  build per round.
- `MDV-035` still starts with a design for the owner.
- Homebrew: PR #126, the tap `minchenlee/homebrew-tap` and the secret
  `HOMEBREW_TAP_TOKEN` wait for the owner. crates.io publishing does too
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

1. With the v0.13.0 website live, check `MDV-043` (404 page) on it.
2. Finish the Homebrew tap (PR #126).
3. Owner trial of the source view (`MDV-076`) on a Mac.

## Verification state

### Verified now (2026-12-24)

- Tag `v0.13.0` points at `8fd75d9`; `Cargo.toml` version is `0.13.0`.
- Release run 51500356847 (tag push) succeeded; the GitHub release `v0.13.0`
  is published (not a draft) and is the latest release.
- Open PRs: #126, #148, #149.

### Not verified / follow-up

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
