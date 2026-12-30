# Repository guidance

## Shared agent rules (Min's own sessions only)

If you are an agent working for Min (minchenlee) in one of his Claude projects, read `AGENT-RULES-PROJECTS.md` in his private `minchenlee/alfred-status` repo before starting work: evidence before saying "done", reviews stop after 3 rounds, hard stops that need Min's own yes, recovery notes, and how to ask Min a question. Where this repo's own rules are stricter, follow them. If your session can't reach alfred-status, tell Min this project isn't connected to it yet, then carry on with this file.

Everyone else: that repo is private and you don't need it to work here. Skip this section, and don't search for the repo or ask for access to it.

## First pass

1. Read [`PROJECT_STATUS.md`](PROJECT_STATUS.md) and verify its Git/GitHub and
   runtime claims before changing the repository.
2. If control-plane files are already modified, review that diff and reconcile
   status, backlog, and plans before selecting new product work. Present the
   candidate for owner approval; do not land it implicitly.
3. Select one ready outcome from [`docs/BACKLOG.md`](docs/BACKLOG.md), then read
   its execution contract under [`docs/plans/active/`](docs/plans/active/).
4. Identify the module that owns the behavior and read that module's `AGENTS.md`
   before broad exploration or edits.
5. Start from the module's listed entrypoints and run its smallest relevant
   checks.

## Module map

| Path | Responsibility | Read next |
| --- | --- | --- |
| `src/` | Rust library, Iced application state, parsing, rendering, and workspace navigation | [`src/AGENTS.md`](src/AGENTS.md) |
| `src/ipc/` | Cross-platform CLI/IPC request types, local-socket transport, and section lookup | [`src/ipc/AGENTS.md`](src/ipc/AGENTS.md) |
| `tests/` | Integration tests, parser/renderer fixtures, and snapshots | [`tests/AGENTS.md`](tests/AGENTS.md) |
| `site/` | Static landing site and Cloudflare asset payload | [`site/AGENTS.md`](site/AGENTS.md) |
| `demo/` | Sample vault content and the manual recording tour | [`demo/AGENTS.md`](demo/AGENTS.md) |

## Project control plane

- `PROJECT_STATUS.md` is the compact current snapshot, not a chronological log.
- `docs/BACKLOG.md` owns stable task IDs and portfolio state.
- `docs/plans/active/` owns multi-session execution and acceptance contracts;
  accepted plans move to `docs/plans/completed/`.
- Update current facts and acceptance evidence before ending material work.
- Route completed and superseded narrative to `docs/status-history/`.

## Global invariants

- Preserve unrelated work in a dirty checkout or sibling worktree.
- The actual repository is `~/Documents/GitHub/mdv`;
  `~/Documents/GitHub/mdv-main` is a legacy non-repo path.
- This is one Cargo package: keep the library/binary split in `src/lib.rs` and
  `src/main.rs` coherent.
- The `pdf` feature is enabled by default and in every release. PDFium is
  loaded at run time from beside the executable, so each package must ship it.
- Keep durable design and volatile status in their linked documents instead of
  copying them into every module guide.
- Do not describe an uncommitted change as merged, released, deployed, or
  manually accepted.
- After verification, you may push a branch and open a PR. Do not merge, tag,
  release, publish, or deploy without explicit owner authority.

## Merge flow

- Every change reaches `main` through a pull request. Do not push to `main`
  directly; a GitHub ruleset rejects it, with no bypass for anyone.
- Flow: branch from `origin/main`, push the branch, open a PR, wait until the
  required checks pass, then merge the PR.
- Required checks: `Tests / Linux tests`, `Tests / macOS tests`,
  `Linux x86_64`, `Windows check`, `Clippy baseline`. `cargo audit
  (report-only)` is not required.
- The merge itself still needs owner authority (see Global invariants).

## Repository checks

- `cargo check`
- `cargo test --lib`
- `cargo test --tests`
- `cargo build --release --bin rmdv`
- `git diff --check`
- The `Windows trial` workflow installs rmdv on a Windows desktop and keeps
  pictures of it (`scripts/windows-trial.ps1`).

## Longer references

- [Current status](PROJECT_STATUS.md)
- [Project backlog](docs/BACKLOG.md)
- [Product contract](PRODUCT.md)
