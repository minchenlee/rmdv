# WYSIWYG editing design (MDV-051)

Status: draft for milestone M0 of
[`the roadmap`](../plans/active/MDV-051-wysiwyg/roadmap.md). Owner decisions
are in the roadmap section 「預先決定」; this document refers to them as D1–D17.

## 1. Goal

The reader is the editor. A Markdown document opens as it does today. A click
in text puts a caret there, and typing changes the document. No Markdown
marker is ever visible. The file stays Markdown, and a block that was not
edited is written back byte for byte.

The feel to match is Notion and Claude Docs: block structure, Markdown typed
as text turns into structure at once, a `/` menu, block handles.

Not goals: collaborative editing, a rich clipboard format, a second file
format for storage, editing PDF or data files (D14).

## 2. What the spike proved

Prototype: `src/rich_edit.rs` on branch `spike/inline-block-edit` (`781e627`).

- cosmic-text shapes mixed sizes, weights and families in one buffer; a custom
  Iced widget draws it with `Renderer::fill_raw`. No Iced fork.
- A document of 9,468 lines opens in 5.5 ms (only the viewport is shaped); a
  key press costs about 0.1 ms. Headless numbers, no GPU time.
- Round trip: every Markdown file in `demo/` comes back identical when it is
  not edited; an edit rewrites one block.
- The owner tested by hand: Zhuyin input, full-width markers (`＃`, `＊＊`,
  `｀`), ⌘ shortcuts under a CJK layout, CJK bold at the same width.

Not proved: existing reader widgets (diagram, table, image, code block)
inside the new surface. This is the first work package of M1.

## 3. Facts about the current code that the design depends on

- `App.source: String` and `App.ast: Vec<(BlockId, Block)>` are the truth
  (`src/app/mod.rs`). `load_ast_from_source` parses the whole document on the
  UI thread and rebuilds everything derived from it.
- `BlockId` is a hash of the top-level index and the block content
  (`parser.rs` `block_id`). An edit changes the id of the edited block; an
  insert changes the id of every later block. `HeightCache`, `KeyedBody` row
  keys, `folded`, the mindmap state and `queued_goto` are keyed by it.
- `parser::parse` returns block offsets relative to the source without its
  frontmatter, but `block_lines` is built from the full source. Documents with
  frontmatter therefore map blocks to wrong lines. (Found during the spike.)
- Search matches, selection, the outline spy and `nav_anchor` use the AST
  index, not `BlockId`.
- Zen mode keeps a second copy of the text in `text_editor::Content`; `source`
  is updated only when Zen mode is left or the file is saved. Undo is a
  `SnapshotStack` of whole texts.
- The watcher ignores an external change while `dirty` is true and shows a
  toast.
- The keyboard subscription receives every key event, also the ones a widget
  captured. `KeyContext.editing` turns the bare keys off.

## 4. Architecture

```
            file (Markdown)
                 │ parse (format adapter)          serialize dirty nodes only
                 ▼                                         ▲
        ┌──────────────────┐   transactions   ┌───────────┴────────┐
        │  doc::Document    │◀────────────────│  edit::Surface      │
        │  nodes + history  │────────────────▶│  (Iced widget)      │
        └────────┬─────────┘   rows to draw   └────────────────────┘
                 │ derive (changed top-level blocks only)
                 ▼
        App.ast, block_lines, outline_sections
        (search, outline, mindmap, IPC goto keep reading these)
```

Three layers:

1. **`src/doc/`: the model.** No Iced types. Owns the nodes, the selection,
   the history and the format adapters.
2. **`src/edit/`: the surface.** One Iced widget that draws the rows, handles
   pointer, keyboard and input-method events, and embeds existing reader
   widgets for blocks it does not draw itself.
3. **`App` integration.** `App` holds `Option<Document>` for the open file.
   `ast`, `block_lines` and `outline_sections` become views derived from the
   document, so the features that read them need no rewrite.

`App.source` stays, as a cache of `Document::markdown()`. It is refreshed when
something needs the text: save, Zen mode, a `#fragment` link, IPC.

### 4.1 Model

```rust
pub struct NodeId(u64);            // counter; never derived from content

pub struct Node {
    id: NodeId,
    path: Vec<Container>,          // outermost first: Quote, List{..}, Item{..}
    kind: Kind,
    raw: String,                   // source slice; written back while !dirty
    gap: String,                   // source between this node and the next
    dirty: bool,
    syntax: Syntax,                // how this node was written (see 5.2)
}

pub enum Kind {
    Text { role: Role, rich: Rich },     // Role: Paragraph | Heading(1..=6)
    Code { lang: String, text: String },
    Table(Table),
    Image { url, alt, link },
    Diagram { kind, source },
    Rule,
    Opaque,                              // anything else; shown by the reader
}

pub struct Rich { text: String, runs: Vec<(usize, Marks)>, breaks: Vec<usize> }
pub struct Marks { bold, italic, strike, code: bool, link: Option<Arc<str>>,
                   delim: Delim }        // `*` or `_`, kept for the round trip
```

The document is a **flat list of leaf nodes**. Nesting is the `path` of each
leaf, not a tree. A list item with two paragraphs is two leaves with the same
`Item` in their path. Reasons: caret movement, selection and virtualization
are one-dimensional; Enter, Tab and Backspace change a path instead of moving
subtrees; the prototype's exact tiling of the source (`prefix + Σ raw + gap`)
carries over unchanged.

Invariant, checked by a debug assertion and by tests: for a document with no
dirty node, `prefix + Σ (raw + gap)` equals the file.

Every mutation is a **transaction**: replace the node range `a..b` with new
nodes, plus the selection before and after. Typing, a mark toggle, a split, a
merge, a drag and a paste are all this one shape, so undo has one code path.

### 4.2 Stable identity (absorbs MDV-033)

`BlockId` of a top-level block becomes the `NodeId` of its first leaf. Ids are
handed out by a counter when the document is parsed, so an edit or an insert
changes no other id. `HeightCache`, row keys, `folded` and the mindmap state
keep their entries across edits.

When the file is reloaded from disk (watcher), the new parse is
matched against the old nodes by `raw` text with a longest-common-subsequence
pass over the two node lists. A matched node keeps its id. Unmatched nodes get
new ids. The pass is linear when the documents are equal and is bounded to the
changed window otherwise.

### 4.3 Derived views

After a transaction the document reports the top-level blocks it touched.
`App` rebuilds only those `(BlockId, Block)` entries by converting the leaves
of that block to the existing `ast::Block` type. `block_lines` and
`outline_sections` are recomputed from node offsets; offsets come from the
tiling, so they are relative to the full file and the frontmatter bug goes
away. Outline, search matches and the mindmap layout refresh on a 150 ms
debounce after the last edit, not per key.

No whole-document parse happens while typing. A whole-document parse happens
at open and at reload only.

### 4.4 Surface

One widget, `edit::Surface`, replaces `KeyedBody` + `SelectScope` for an
editable document. Each leaf is a row:

- **Text rows** (paragraph, heading, list item text, quote text) are drawn by
  the surface from one cosmic-text buffer per row, as in the prototype. The
  surface draws list bullets, numbers, task boxes, quote bars and indentation
  from the row's `path`.
- **Embedded rows** (code, table, image, diagram, rule, opaque) are child
  widgets built by the existing `render::render_block`. They look exactly as
  they do today. They are read-only until M4 gives each kind its editor.

The surface does its own virtualization, as the prototype does: rows outside
the viewport keep an estimated height; a row is shaped when it enters the
viewport; a height change above the viewport moves the scroll offset by the
same amount. It writes measured heights into the existing `HeightCache` so
`scroll_block_to_center` and the outline spy keep working. Embedded child
widgets exist only for rows in the viewport band.

Text styling reuses the reader's rules so the page looks the same before and
after the switch: `for_text_runs` and `squeeze_segments` choose the family per
run (`Inter`, `CJK_FAMILY`, `PUNCT_FAMILY`, monospace), search highlights are
drawn as quads behind the text, and link runs keep the accent color.
Italic is synthesized by the rasterizer (`CacheKeyFlags::FAKE_ITALIC`) because
no bundled face has an italic; this also applies to CJK text.

### 4.5 Selection

The selection is a pair of positions `(NodeId, byte)` in the model. It can
start and end only in text rows. An embedded row between the two ends is
selected as a whole and is drawn with a tint. A click on an embedded row
selects that row (a block selection: Backspace deletes it, typing replaces
it). Selecting text *inside* a code block or a table cell keeps today's
`iced_selection` behaviour until M4.

## 5. Markdown adapter

### 5.1 Parsing

`pulldown-cmark` with the reader's options, without smart punctuation (it
would change the text). The adapter walks the events with offsets and emits
leaves. A construct it cannot represent exactly becomes `Kind::Opaque` with
its source slice. "Cannot represent" is decided per leaf, never per document
(D10). Trailing blank lines belong to `gap`, not `raw`, so rewriting a node
cannot remove them.

### 5.2 Serialization rules

Only a dirty node is serialized. The rules keep what the author wrote (D8):

- `Syntax` records, per node: bullet character (`-`, `*`, `+`), ordered
  delimiter and start number, heading style (ATX, with or without closing
  hashes; setext), fence character and length, table alignment row, task box.
  A rewritten node uses its recorded syntax. A new node copies the syntax of
  the nearest sibling of the same kind, else the defaults `-`, `1.`, ATX,
  ```` ``` ````.
- Emphasis keeps the delimiter of each run (`Marks.delim`). New emphasis uses
  `*` and `**`.
- **Manual line breaks are kept (D7).** A soft break in the source is a space
  in `Rich.text` with its byte index in `Rich.breaks`. Serialization writes a
  newline plus the container prefix at those indexes. Edits shift the indexes;
  deleting the space deletes the break. New text is never wrapped by the
  editor.
- Characters that would start Markdown syntax are escaped: `\`, `*`, `` ` ``,
  `[`, `_` at a word edge, `<`, a leading `#`, `>`, `-`, `+`, `1.` and a
  leading run of four spaces. A property test checks
  `parse(serialize(node)) == node` on generated text.
- Separators: two leaves that are not items of the same tight list are
  separated by a blank line. A structural edit repairs the `gap` of the
  neighbours, as the prototype's `ensure_sep` does.
- The container prefix (`> `, list indentation) of a rewritten leaf is
  regenerated from `path`, using the indentation width recorded in `Syntax`.

### 5.3 Other formats (D14)

Parsing and serialization sit behind one trait:

```rust
pub trait Format {
    fn parse(&self, source: &str) -> Parsed;        // prefix + nodes
    fn write_node(&self, node: &Node) -> String;    // dirty nodes only
    fn separator(&self, a: &Node, b: &Node) -> &'static str;
    fn input_rules(&self) -> &[InputRule];          // "# " → heading, …
}
```

M1–M5 implement `Markdown`. M6 implements `Latex` on top of `tex::parse`,
which already gives absolute block offsets. Nothing in `doc/` or `edit/`
outside the adapters may mention Markdown syntax.

## 6. Editing behaviour

### 6.1 Reading state and editing state (D13)

A document opens in the **reading state**: no caret. Bare keys (`j`, `k`, `g`,
`G`, Space, arrows, Page keys) scroll as today. A click in text, or Enter with
keyboard focus on the document, places the caret: the **editing state**. Esc
returns to the reading state. `KeyContext.editing` is true exactly when the
caret exists, so the existing `if editing { return Noop }` guard keeps
working. There is no visible mode switch, no toolbar change and no layout
change between the two states.

A document cannot be changed without a caret. This is what prevents an
accidental key press from editing a file that was opened to read.

### 6.2 Pointer

- Click in text: caret. Drag: selection. Double click: word. Triple click:
  block.
- Click on a link: opens it, as today (D12). To edit link text, move the caret
  into it with the arrow keys; ⌘K edits the URL.
- Click on a task box toggles it.

### 6.3 Keys

Enter splits a node; in an empty list item it leaves the list. Backspace at
the start of a node first removes its role or container (heading → paragraph,
item → paragraph), then merges with the previous text node. Tab and Shift-Tab
change the list depth. Arrow keys cross rows and keep a sticky column. ⌥↑/⌥↓
move the node (M3). All ⌘ shortcuts match on `Key::to_latin(physical_key)`,
so they work under a CJK layout.

### 6.4 Input rules

Typed Markdown turns into structure at once: `# ` to `###### `, `- `, `* `,
`+ `, `1. `, `[] `, `> `, ```` ``` ````, `---`, and inline `**x**`, `*x*`,
`_x_`, `` `x` ``, `~~x~~`, `[x](url)`. Full-width forms of the markers count
as the ASCII ones. One ⌘Z after a conversion restores the typed characters.

### 6.5 Input method

As in the prototype: the surface reports the caret rectangle with
`InputMethod::Enabled`, hides its own caret while a preedit exists, and
inserts on `Commit`. Input rules run on the last character of a commit, so a
commit of several characters still triggers them.

### 6.6 Undo

Per document, kept until the document is closed or reloaded from disk. A
history entry is a transaction and its inverse. Consecutive typing in one node
merges into one entry until 1 s passes, the caret moves, or the kind of edit
changes. The history is capped at 64 MB of node snapshots; the oldest entries
are dropped first.

### 6.7 Clipboard (D15)

Copy writes plain text without markers. "Copy as Markdown" is a separate
command (palette and context menu). The app also remembers the last copied
fragment as nodes, with a hash of the plain text; a paste whose clipboard text
has that hash inserts the nodes, so cut and paste inside rmdv keeps the
formatting. Any other paste is parsed as Markdown when it contains block
syntax, else inserted as text.

### 6.8 Blocks without an editor of their own

- **Opaque nodes (D10):** drawn by the reader. A double click opens the node's
  source in a monospace editor in place; Esc or a click outside commits, and
  the slice is parsed again into nodes.
- **Diagrams and math (D11, M4):** a click opens the source editor under the
  rendered block; the block above re-renders 200 ms after the last key.
- **Code blocks (M4):** edited in place with the existing highlighter; the
  language is a small menu on the block.
- **Tables (M4):** each cell is a text row of the surface; Tab moves between
  cells.

## 7. Saving, reloading and the source view

- **Dirty** means: the document has a transaction after the last save. Undoing
  back to the saved point clears it.
- **Save (D3):** ⌘S until M5. M5 adds autosave: 1 s after the last edit, and
  when the window loses focus, if the document is dirty. The file is written
  through a temporary file and a rename.
- **Own writes:** the watcher compares the file content with the text that was
  just written and ignores a match, so a save does not trigger a reload.
- **External change (D9):** when the document is not dirty, reload and keep
  node ids (4.2), the caret and the scroll position. When it is dirty, show a
  bar with two actions, "Keep mine" and "Load the version on disk". Nothing is
  discarded without one of these two clicks.
- **Source view (D1):** one key shows the document as raw Markdown and one
  key goes back (`src/app/source_view.rs`). The caret or selection stays at
  its character and at its height on screen (`Document::source_offset`,
  `Document::place_at`). A visit that changed the text is one undo entry of
  the document (`Document::take_source`), which keeps the nodes of the blocks
  it left alone; ⌘Z in the source goes on into the document's own history.
  Autosave runs there as well.

## 8. Features that read the document

| Feature | What it reads today | Change |
| --- | --- | --- |
| Search | AST index + in-block index | None. Matches are rebuilt on the 150 ms debounce. The surface maps a match to a row and draws the highlight. |
| Outline, scroll spy | `outline_sections`, `block_lines` | Rebuilt from node offsets. |
| Mindmap (⌘M) | `ast`, keyed by `BlockId` | None; ids are now stable, so collapsed state survives edits. |
| IPC `goto`, `open --section` | `block_lines`, `queued_goto` | None. Frontmatter documents now resolve to the right line. |
| Heading fold | `folded: HashSet<BlockId>` | Folded rows are skipped by layout, caret movement and selection. |
| Links, images, diagrams | AST | None. |
| Vault search results, PDF, data files | their own views | Not editable; unchanged. |

## 9. Modules and flag

```
src/doc/      model.rs  rich.rs  transaction.rs  history.rs  identity.rs
              format/{mod.rs, markdown_parse.rs, markdown_write.rs}
src/edit/     surface.rs  rows.rs  text_layout.rs  input.rs  input_rules.rs
              ime.rs  embed.rs
```

`doc` must not import `iced`. `edit` must not import `app`. `app` owns the
`Document` and translates `edit::Action` messages into transactions.

Until M5 the feature is off unless the environment variable
`RMDV_WYSIWYG=1` is set, and the code lives on `feat/wysiwyg` only (D2, D5).
There is no entry in Settings before M5.
The variable was removed on 2026-12-24: the surface is always on.

## 10. Gates and tests

Each milestone must pass:

1. **Round trip.** Every `.md` under `demo/` and `tests/` opens and
   serializes to the same bytes, also after the caret was moved through the
   whole document. Extra cases: frontmatter, no final newline, CRLF line
   ends, tabs, setext headings, nested and loose lists.
2. **Edit locality.** For a table of edits, the output differs from the input
   only inside the edited node's lines.
3. **Keystroke cost.** In the 9,468-line document, the median cost of a typed
   character, including the derived-view update, is under 1 ms headless.
4. **Reader parity (M1).** With the flag on and no caret, screenshots of the
   `demo/` documents match the flag-off screenshots within a small tolerance
   (same fonts, sizes, spacing).
5. **Owner trial** at the acceptance points M1, M3 and M5 (D6).

Test names start with `rich_` so the roadmap's cheap checks select them.

## 11. Milestone M1 work packages

| WP | Content | Check |
| --- | --- | --- |
| 1 | `doc/`: model, Markdown parse and write for paragraph, heading, flat bullet list; transactions; history; id matching. | `cargo test --release --lib rich_doc` |
| 2 | `edit/`: surface with text rows and embedded rows, virtualization, caret, selection, input method, scroll bar, caret blink. | `cargo test --release --lib rich_edit` |
| 3 | `app` integration behind the flag: derived views, reading and editing state, save, watcher bar, Zen round trip, search highlight, links, fold. | `cargo test --release --lib rich_app` |
| 4 | Gates 1–4 as tests; parity screenshots. | `cargo test --release --lib rich_` |

WP1 and WP2 do not depend on each other and can run in parallel. WP3 needs
both. WP4 runs with WP3. Each package is reviewed by a fresh reviewer against
this document before it is merged into `feat/wysiwyg`.

## 12. Risks

- **Embedding reader widgets** inside a custom widget with its own
  virtualization is new. If the child widgets' state does not survive the
  moving window, the fallback is to keep `KeyedBody` for embedded rows and let
  the surface draw only the text rows between them.
- **Reader parity.** The reader lays text out with Iced's paragraph type; the
  surface uses cosmic-text directly. Line breaks can differ by a pixel. Gate 4
  measures it; the tolerance is set from the first measurement and recorded in
  `decisions.md`.
- **Flat model and deep nesting.** A list item that contains a code block or
  a table is a leaf with an `Item` in its path; the embed must be indented by
  the surface. Covered by a round-trip case in M2.
- **Long-lived branch (D5).** `main` is merged into `feat/wysiwyg` at the
  start of every milestone. `render.rs`, `app/mod.rs` and `dispatch.rs` are
  the files most likely to conflict; the integration keeps its changes to
  them small and puts new code in `doc/` and `edit/`.
