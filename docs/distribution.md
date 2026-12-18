# Distribution: Homebrew and crates.io

How rmdv reaches `brew` and `cargo install`. Publishing needs the owner's
accounts, so the one-time setup and each release's publish step are the
owner's; everything else is in the repository.

## Homebrew (macOS cask, own tap)

rmdv ships a signed, notarized `.dmg` per architecture, so it is a **cask**
(an app), not a formula. It lives in the owner's shared tap,
`minchenlee/homebrew-tap` (next to c9watch), until it is well known enough for
`homebrew/cask` (which asks for a notable project: stars, forks, outside
users).

Users install with:

    brew install --cask minchenlee/tap/rmdv

The cask installs `rmdv.app` and links the `rmdv` command to
`Contents/MacOS/rmdv`, so the CLI works without the in-app "Install CLI".
`auto_updates true` tells Homebrew that the app updates itself.

Files:

- `packaging/homebrew/rmdv.rb.in` — the cask template.
- `scripts/render-homebrew-cask.sh VERSION [SHA256SUMS]` — fills in the version
  and both `.dmg` checksums from the release's `SHA256SUMS`.
- `packaging/homebrew/rmdv.rb` — the rendered cask for the latest release, for
  the first push to the tap and for review.
- `.github/workflows/homebrew-tap.yml` — after each successful Release run,
  renders the cask and pushes it to the tap. It skips until the secret below
  exists.

One-time setup (owner):

1. Add the first cask to the tap: `packaging/homebrew/rmdv.rb` copied to
   `Casks/rmdv.rb` in `minchenlee/homebrew-tap` (the `homebrew-` prefix is what
   makes `brew tap minchenlee/tap` find it).
2. Check it on a Mac: `brew install --cask minchenlee/tap/rmdv`, then
   `brew audit --cask --online minchenlee/tap/rmdv`.
3. For automatic updates: create a fine-grained token with Contents
   read/write on `minchenlee/homebrew-tap` only, and save it in this
   repository as the Actions secret `HOMEBREW_TAP_TOKEN`. The workflow only
   touches `Casks/rmdv.rb` there.

If `/usr/local/bin/rmdv` already exists from the in-app "Install CLI" (Intel
Macs, where Homebrew's prefix is `/usr/local`), `brew` refuses to overwrite
it; remove the old link first.

## crates.io

Users install with:

    cargo install rmdv --locked

crates.io ignores `[patch]`, so rmdv's fork of `iced_selection`
(`vendor/iced_selection`, see its `VENDORED.md`) is published as its own
crate, `rmdv-iced-selection`, and rmdv depends on it by that name
(`package = "rmdv-iced-selection"` in `Cargo.toml`, still built from the
vendored path locally). The package `include` list keeps the upload to what a
build needs (about 7 MB compressed; the limit is 10 MB).

Notes for users:

- PDF reading needs the PDFium library beside the executable, which only the
  app bundles ship. A `cargo install` build opens Markdown but not PDFs; build
  with `--no-default-features` to skip PDF support and its download.
- Linux builds need the usual Iced system libraries (`libxkbcommon`,
  Wayland/X11, Vulkan or GL drivers).

Publishing (owner, per release, after the release tag):

1. Once: `cargo login` with a crates.io API token.
2. When `vendor/iced_selection` changed (and the first time): bump its
   `version` in `vendor/iced_selection/Cargo.toml` and the matching
   `version` in rmdv's dependency line, then
   `cargo publish --manifest-path vendor/iced_selection/Cargo.toml`.
3. `cargo publish` from the repository root (on the release tag's commit).

`cargo package --list` shows exactly what will be uploaded.
