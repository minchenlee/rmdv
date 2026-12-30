# rmdv

A native Rust markdown viewer, scriptable over an IPC socket.

**Built with AI (Claude Code and Codex). A human sets direction, tests, and reviews.** [How this was built](#how-this-was-built).

[rmdv.mclee.dev](https://rmdv.mclee.dev) · [Download](https://github.com/minchenlee/rmdv/releases) · [What's new](https://rmdv.mclee.dev/changelog/) · MIT

rmdv (Rust Markdown Viewer) is a fast, read-focused desktop app for browsing folders of `.md` files. It renders Markdown, [Mermaid](https://mermaid.js.org/) diagrams, Graphviz DOT graphs, block LaTeX math, and JSON/YAML mind maps without Electron, an embedded browser, or a JavaScript runtime. On macOS and Linux, it can also open text PDFs as locally extracted Markdown via PDFium.

It also exposes a scriptable IPC socket. Any program or agent (Claude Code, Codex, Cursor, a shell script) can drive the running window through the `rmdv` CLI: open files, scroll to a section, switch view mode, dump state.

![rmdv showing a folder file tree beside a rendered document](site/assets/shot-hero.webp)

## Why rmdv

rmdv is for reading a folder of Markdown files without starting a vault, an
editor-first workflow, or a static-site build. It is a pure-Rust GUI built with
[Iced](https://iced.rs/), with native Mermaid/DOT/LaTeX rendering and a
machine-readable IPC control interface.

## Features

- Workspace browser: open a folder, navigate the file tree sidebar
- Mermaid diagrams rendered natively, no JS, no browser
- Graphviz DOT diagrams rendered natively
- Block LaTeX math (`$$…$$`, `\[…\]`) via a pure-Rust layout engine ([iced_math](https://crates.io/crates/iced_math)); no MathJax, no KaTeX
- Mindmap (`⌘M`) with two levels: any Markdown, JSON, or YAML document as a collapsible tree, and the folder around it. `←` goes out, `→` goes in
- Native mindmap zoom: `=` / `−` / `0`, mouse wheel, touch pinch, and macOS trackpad pinch
- PDF viewing: open a `.pdf` and read it as rendered Markdown; text extracted locally via [liteparse](https://crates.io/crates/liteparse) (PDFium), no cloud, no LLM (macOS + Linux; view-only)
- Tree-sitter syntax highlighting: Rust, Python, JS, TS, Go, C, C++, Java, SQL, Bash, JSON, HTML, Markdown, and more
- Vault-wide search (`⌘⇧F`): full-page results as you type, best note first. Words match in any order, `"quotes"` keep a phrase together, and a typo finds the closest word
- In-document search (`⌘F`)
- Command palette (`⌘⇧P`) and quick file finder (`⌘P`), which lists the files
  you read last first: `⌘P` `Enter` goes back to the previous one
- Every file opens where you left it, also after its tab was closed; `⌘⇧T`
  reopens closed tabs
- Go to a heading (`⌘⇧O`) or follow a link (`f`) by typing part of its text
- See what changed since you last read it: when an agent, a colleague or
  `git pull` changes the open folder, new files appear in the sidebar, changed
  ones get a dot, and in the document a bar marks each new or changed passage.
  `n` / `N` go from change to change and on to the next file, and `b` shows
  what was there before. What you have read is kept on your computer only, and
  a switch in Settings turns the marks off
- Live reload: edits in your editor reflect instantly
- Edit in place: click into the text you are reading and type, as in a notes
  app. Typed Markdown (`# `, `- `, `**bold**`, `` `code` ``) turns into
  formatting at once; `/` inserts blocks; code, tables, diagrams, math and
  images are editable too. The file stays plain Markdown, and blocks you did
  not touch keep their exact bytes. `Esc` leaves the text; until you click in,
  `j`/`k`/`Space`/`/` scroll and search as before
- Autosave: one second after you stop typing, when the window loses focus,
  before another file opens, and on close. If another program (an agent, an
  editor) changes the file while you have unsaved edits, a bar asks whether to
  keep yours or load the version on disk; without unsaved edits the file just
  reloads
- Source view (`⌘⇧E`): the same document as raw Markdown, and back, with the
  caret where it was. It saves itself too, `⌘Z` goes on into the edits made
  before the switch, and `⌘F` finds in the raw text. `⌘E` works as well while
  no caret is in the document, and `Esc` leaves
- Unsaved edits are protected when you open another file and come back after a
  crash or a power cut
- Files rmdv cannot write back as they are (PDFs, CSV tables, text whose
  encoding cannot be kept) open read-only
- Reads what lies beside your notes: web pages (`.html`, as text with headings,
  tables and images, without styles or scripts), plain text (`.txt`, `.log`,
  exactly as written), code, and images. Pages, code and
  images are view-only; *Open in Default App* is a right-click away. `.mdx`
  opens as Markdown. The sidebar lists pages, `.txt` and `.mdx` with your
  notes; code, logs and images open from a link, `⌘O`, a drop, or the CLI
- 41 built-in themes: One Light/Dark, macOS Light/Dark, GitHub Light/Dark,
  Solarized Light/Dark, Gruvbox, Nord, Dracula, Tokyo Night, and 29 more such as
  Catppuccin, Rosé Pine and Everforest; `rmdv theme import` adds VS Code and
  Base16 themes
- Match the system appearance: pick one light and one dark theme, and rmdv
  switches between them when the system does
- Keyboard-first: `j`/`k`/`g`/`G`, Space and Home/End scroll the reader; `[`/`]`
  step through headings and `{`/`}` through the files of the folder; `⌘⇧[`/`⌘⇧]`
  cycle tabs; heading fold is `⌘K 0–6`
- Tabs down the left panel, shared by every workspace: a file tree click opens
  the file in a new tab (or the tab it already has), `⌘1–9` jumps to a tab,
  drag a tab or press `⌘⌥↑`/`⌘⌥↓` to reorder;
  rmdv reopens the last tabs at their reading positions. With the panel
  hidden, move the pointer to the left window edge and it slides out over the
  page; `⌘\` shows or hides it
- Auto-update: checks GitHub releases at launch and every few hours, or with
  `Check for Updates` in the command palette; SHA-256 verifies; signed +
  notarized on macOS, with a link to what the new version brings. On Windows it tells you about a new version and links to
  its installer
- Opens and saves text files in Big5, GB18030 (GBK), UTF-16 and other older
  encodings, each in its own encoding ([details](docs/reliability.md))
- CJK-friendly: bundled Inter + JetBrains Mono, system font fallback
- Drag and drop files or folders
- Reads notes exported from Notion, Obsidian, Bear, Typora, Logseq and Apple Notes ([details](docs/compatibility.md)): aligned tables with images, HTML tables and tags, bare links, image widths, percent-encoded links, and `.csv` files (Notion databases) as tables; Notion's page ids are hidden from file names. Callouts, `<details>` toggles, footnotes, `[[wikilinks]]`, `![[image]]` embeds and `==highlights==` are drawn in HTML export, but still show as typed in the page you edit (MDV-081)

## Screenshots

| | |
|:-:|:-:|
| ![A Mermaid flowchart rendered natively in rmdv](site/assets/shot-diagrams.webp) | ![The folder level of the rmdv Mindmap: folders and files as a graph, with a preview of the selected Markdown file](site/assets/shot-full-mindmap.webp) |
| Native Mermaid / DOT / LaTeX | Mindmap of a folder (`⌘⇧M`) |
| ![A JSON config file shown as a collapsible data mind map](site/assets/shot-mindmap.webp) | ![Syntax-highlighted Rust and Java code blocks](site/assets/shot-treesitter.webp) |
| Mindmap of a document (`⌘M`) | Tree-sitter highlighting |
| ![A deeply nested document with outline and breadcrumb navigation](site/assets/shot-search.webp) | ![The demo vault shown in a light theme](site/assets/shot-themes.webp) |
| Vault-wide search (`⌘⇧F`) | 41 built-in themes |
| ![A notes document with task lists and tables, updated live](site/assets/shot-livereload.webp) | |
| Live reload | |

More on [rmdv.mclee.dev](https://rmdv.mclee.dev).

## Install

### One line (macOS and Linux)

    curl -fsSL https://raw.githubusercontent.com/minchenlee/rmdv/main/scripts/install.sh | sh

This installs the latest release and the `rmdv` command for your account,
without `sudo`, after checking the download against the release's checksums.
Run it again to update, or add `-s -- --uninstall` after `sh` to remove it.
[Read the script](scripts/install.sh) first if you like.

### Homebrew (macOS)

    brew install --cask minchenlee/rmdv/rmdv

This installs `rmdv.app` and the `rmdv` command.

Not published yet; until it is, use the line above.

### Cargo

    cargo install rmdv --locked

A Cargo build reads Markdown but not PDFs (PDF support needs the PDFium
library that the app bundles ship). Not published yet either.

### By hand

Download the latest build from [Releases](https://github.com/minchenlee/rmdv/releases):

- macOS Apple Silicon: `rmdv_*_aarch64.dmg`
- macOS Intel: `rmdv_*_x86_64.dmg`
- Linux x86-64: `rmdv-*-x86_64.AppImage` (`chmod +x` then run)

After opening the macOS app for the first time, use the CLI installation toast
or run `Install CLI` from the command palette. This creates
`/usr/local/bin/rmdv`, pointing to the binary inside the app bundle.

On Linux, launch the AppImage once and use the same toast or command-palette
action. This creates `~/.local/bin/rmdv`, pointing to the AppImage. Keep
`~/.local/bin` on your `PATH` if your shell does not already include it.

### From source

    git clone https://github.com/minchenlee/rmdv && cd rmdv
    cargo build --release
    ./target/release/rmdv path/to/file.md

Requires Rust 1.95+. On Windows, build with `cargo build --release
--no-default-features`; PDF text extraction is currently available on macOS and
Linux only.

## CLI / agent control

rmdv is single-instance. The first invocation opens a window and an IPC listener; subsequent invocations talk to it and return one-line JSON.

```bash
# open a file at a specific line
rmdv path/to/foo.md --line 42

# drive the running instance
rmdv goto --section "Install/Setup"
rmdv mode mindmap
rmdv current                          # prints JSON state

# read Markdown from stdin (a pipe, an agent's output)
curl -s https://example.com/README.md | rmdv -

# open no network connection: no remote images, no update check
rmdv --offline untrusted.md

# stateless — no running instance needed
rmdv list-sections path/to/foo.md     # JSON array of headings
rmdv --pretty list-sections foo.md
rmdv export notes.md                  # writes notes.html beside it
rmdv export notes.md -o - > out.html  # or to stdout
cat notes.md | rmdv --offline export - > notes.html
```

`rmdv export` writes one self-contained HTML file: styles inline, no scripts,
local images embedded, Mermaid / Graphviz / math rendered to inline SVG. It
copies the look of rmdv: the theme you use in rmdv, your font size, line
spacing and reading width. `--theme <slug>` picks another theme (`rmdv theme
list`); `--theme auto` follows the reader's light/dark setting with the light and
dark theme you chose in Settings. With `--offline`, remote images become links
and the page makes no network request.
In the app, **Export as HTML** in the command palette does the same for the
open document, in the theme on screen, and writes it beside the file.

`--offline` (or `RMDV_OFFLINE=1`) also applies to a running instance: it is
switched offline before the document is handed over. The CLI only turns
offline mode on; **Turn Offline Mode On / Off** in the command palette switches
it either way.

Designed for coding agents (Claude Code, Codex, Cursor) to pull rmdv to the relevant section of a file without manual navigation. `rmdv list-sections spec.md | jq` works as a pure stateless command even when rmdv isn't running.

## Keyboard shortcuts

The Mindmap (`⌘M`) has two levels. With a document open it shows the document's
headings; with only a folder open it shows the folder's files. `←` from a top
heading goes out to the folder, `→` on a file goes into its headings, and the
title "folder › file" switches with a click. `Enter` reads the selected heading
or opens the selected file, and `Esc` goes back to reading from either level.
`⌘⇧M` goes straight to the folder. Looking around the folder does not replace
the document you are reading.

On Linux and Windows, `⌘` is `Ctrl` and `⌥` is `Alt`; the app shows them that way.

| Key | Action | | Key | Action |
|---|---|---|---|---|
| `⌘P` | File finder | | `⌘M` | Mindmap |
| `⌘⇧M` | Mindmap of the folder | | `⌘⌥W` | Cycle Mindmap panel width |
| `⌘R` | Refresh current file / folder | | `⌘⌥R` | Reveal file in Finder / file manager |
| `⌘⌥C` | Copy focused file path | | `⌘⇧E` | Toggle the source view |
| `⌘⇧P` | Command palette | | `⌘S` | Save now |
| `⌘O` | Open folder | | `⌘T` | Toggle theme |
| `⌘B` | Toggle sidebar | | `⌘K 0–6` | Fold headings to level |
| `⌘F` | Search in document | | `⌘/` | Shortcut cheatsheet |
| `=` / `−` | Mindmap zoom in / out | | `0` | Reset mindmap zoom |
| `⌘⇧F` | Search whole vault | | `j` / `k` | Scroll down / up |
| `g` / `G` | Top / bottom | | `Space` / `⇧Space` | Page down / up |
| `[` / `]` | Previous / next heading | | `{` / `}` | Previous / next file in folder |
| `n` / `N` | Next / previous change (`F7` / `⇧F7` while editing) | | `b` | Show the text before a change |
| `⌘⇧O` | Go to heading | | `f` | Follow a link |
| `/` | Search in document | | `⌘⇧T` | Reopen closed tab |
| `⌘1–9` | Show tab 1–9 | | `⌘⇧[` / `⌘⇧]` | Previous / next tab |
| `⌘W` | Close tab | | `⌘⌥↑` / `⌘⌥↓` | Move tab up / down (or drag it) |
| `⌘\` | Show / hide tabs and files | | | |
| `⌘⇧W` | Close window | | `Esc` | Leave Mindmap / close overlay |

## Historical performance benchmark

The following v0.2.0 measurements were taken on an Apple M2 MacBook Pro,
median of five runs. Current builds may differ.

| Metric | Value |
|---|---|
| Cold start to first paint | ~150 ms |
| Parse a 10,000-line (~1 MB) document | 8.1 ms |

The renderer is viewport-aware: only blocks intersecting the visible viewport
become widgets. Hot reload re-highlights only changed code blocks.

See [`docs/benchmarks.md`](docs/benchmarks.md) for the full table and how to reproduce.

## Demo

The [`demo/`](demo) folder is a sample vault exercising every feature: Mermaid, DOT, LaTeX, mind maps, nested folders, vault search. Open it with `rmdv demo/`.

## Roadmap

- [x] Code signing (mac notarization)
- [x] Auto-update
- [x] Export to HTML
- [ ] Export to PDF
- [ ] More tree-sitter grammars

## How this was built

rmdv is written by AI: Claude (Anthropic) via
[Claude Code](https://claude.com/claude-code), with OpenAI
[Codex](https://openai.com/codex/) for some changes and for code review. The
repository is open; read the code and judge it on its merits.

<details>
<summary>About the process</summary>

My role was direction, not authorship:

- Product direction: deciding what to build and why
- Testing: running the app, finding bugs, checking features behave
- Review: reading the generated code and the diffs before they land
- Measurement: the benchmark numbers above are real, taken on my own machine and reproducible from [`docs/benchmarks.md`](docs/benchmarks.md)

I'm disclosing this because it's true and because the code should stand on its own. If something is wrong, [open an issue](https://github.com/minchenlee/rmdv/issues).

</details>

## Tech stack

Rust, with [Iced](https://iced.rs/) for the GUI (pure native widgets, no webview), [pulldown-cmark](https://github.com/raphlinus/pulldown-cmark) for Markdown parsing, and [tree-sitter](https://tree-sitter.github.io/) for syntax highlighting.

<details>
<summary>Selected dependencies</summary>

| Area | Crate |
|---|---|
| GUI | [iced](https://iced.rs/) |
| Markdown | [pulldown-cmark](https://github.com/raphlinus/pulldown-cmark) |
| Syntax highlighting | [tree-sitter](https://tree-sitter.github.io/) + per-language grammars (rust, python, js, ts, go, c, cpp, java, sql, bash, json, html, md, yaml, toml) |
| Mermaid diagrams | [merman](https://crates.io/crates/merman) + [layout-rs](https://crates.io/crates/layout-rs) |
| LaTeX math | [iced_math](https://crates.io/crates/iced_math) (pure-Rust layout engine) |
| SVG rasterization | [resvg](https://github.com/RazrFalcon/resvg) |
| PDF text extraction | [liteparse](https://crates.io/crates/liteparse) (PDFium) |
| Images | [image](https://github.com/image-rs/image) |
| File watching | [notify](https://github.com/notify-rs/notify) |
| HTTP (update + remote images) | [reqwest](https://github.com/seanmonstar/reqwest) |
| Async runtime | [tokio](https://tokio.rs/) |
| IPC | [interprocess](https://github.com/kotauskas/interprocess) |
| CLI | [clap](https://github.com/clap-rs/clap) |
| Serialization | [serde](https://serde.rs/) (+ json/yaml/toml) |
| Clipboard | [arboard](https://github.com/1Password/arboard) |

</details>

## Acknowledgments

- [Iced](https://iced.rs/) — the pure-Rust GUI toolkit rmdv is built on
- [tree-sitter](https://tree-sitter.github.io/) and its grammar authors — real-parser syntax highlighting
- [pulldown-cmark](https://github.com/raphlinus/pulldown-cmark), [merman](https://crates.io/crates/merman), [resvg](https://github.com/RazrFalcon/resvg), [liteparse](https://crates.io/crates/liteparse) — rendering and parsing
- [Inter](https://rsms.me/inter/) and [JetBrains Mono](https://www.jetbrains.com/lp/mono/) — bundled fonts
- [Claude](https://anthropic.com) via [Claude Code](https://claude.com/claude-code) — AI-assisted implementation
- [Ferrite](https://github.com/OlaProeis/Ferrite) — a fellow AI-built Rust editor whose README inspired the disclosure here

## License

MIT — see [LICENSE](LICENSE).
