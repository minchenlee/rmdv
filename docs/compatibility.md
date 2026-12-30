# Compatibility with other Markdown apps

What rmdv reads beyond CommonMark and GFM, how that is measured, and what it
still gets wrong (MDV-068).

## Measure

`tests/compat/*.md` holds short sources as other apps write them, each with
the outline rmdv must read from it. `tests/compat/formulas.txt` holds one
display formula per line.

```sh
cargo test --test compat -- --nocapture
```

| Corpus | Before | After |
| --- | ---: | ---: |
| `github.md`: READMEs, HTML in Markdown, bare links | 9 / 35 | 35 / 35 |
| `notion.md`: Notion exports | 11 / 16 | 16 / 16 |
| `obsidian.md`: Obsidian vaults | 11 / 20 | 20 / 20 |
| `other-apps.md`: Typora, Bear, Logseq, Joplin, chat exports | 9 / 23 | 23 / 23 |
| `formulas.txt`: display math that renders | 63 / 91 | 88 / 91 |

What still fails is listed in `tests/compat.rs`. The test also fails when a
listed case starts to pass, so the list cannot go stale. To add a case, write
the source and the outline it should have, then run the test.

## What is read

This is what the parser behind the read-only reader and HTML export reads, and
what the scores above measure. Markdown files open in the page you edit, which
has its own model (`src/doc/format/`). The same test compares the two: the page
shows 84 of the 94 cases as the reader does, and writes all of them back byte
for byte. The others are in the list `PAGE_GAPS` in `tests/compat.rs`.

- **Tables**: column alignment, images and display math in cells, tables
  without a header.
- **HTML**: `<table>` with `colspan`, `rowspan` and `align`, lists, headings,
  quotes, `<pre>`, `<hr>`, `<picture>`, `<details>`, `<aside>`; inline `<b>`,
  `<i>`, `<s>`, `<u>`, `<mark>`, `<sub>`, `<sup>`, `<kbd>`, `<code>`,
  `<a>`, `<img width>`. Other tags are dropped and their text kept. Scripts,
  styles and comments show nothing.
- **Links**: bare `https://` and `www.` addresses, email autolinks, and
  destinations with spaces (`[doc](My Notes.md)`).
- **Images**: widths from `![alt|300](a.png)`, `![[a.png|300]]`,
  `<img width>`, `<!-- {"width":300} -->` and `{:width 300}`. An image shows
  where it stands in its paragraph.
- **Lists**: the number an ordered list starts at; `[/]`, `[>]`, `[!]`, `[?]`
  and `[*]` as open tasks, `[-]` as a dropped one.
- **Notes**: `%%comments%%` hidden, `^[inline footnotes]`, `:emoji:` codes,
  `H~2~O`, Logseq block properties hidden.
- **Embedded notes**: `![[Note]]`, `![[Note#Heading]]` and `![[Note#^id]]` on
  a line of their own show the content of that note in a frame, up to 80
  blocks and three notes inside each other. HTML export writes a link there.
- **Math**: `$…$`, `$$…$$`, `\(…\)`, `\[…\]`, and `math` fences. Chinese,
  Japanese and Korean text, `\tag`, `\substack`, `\ce`, `\newcommand`,
  `\not`, `align`, `eqnarray` and bare `&` / `\\` lines.
- **Mermaid**: front matter, and fences written `Mermaid` or `{mermaid}`.

HTML export keeps the same things.

## Web pages and MDX

- An `.html` file opens as a view-only document: headings, lists, tables,
  quotes, `<pre>`, links, images and toggles. Unlike HTML inside Markdown, its
  text is never read as Markdown. Styles, scripts, `<svg>`, `<canvas>` and
  form fields show nothing, so a page drawn by scripts says that it has no
  text and points to *Open in Default App*. The folder search looks in the
  text a page shows, not in its tags. A page that rmdv exported stays in the
  sidebar, but is never marked as new or changed and is not searched: it
  repeats its note.
- An `.mdx` file opens as Markdown and is edited like it. `import` and
  `export` lines and `{expressions}` show as typed; the tags of components are
  not run.

## Known gaps

- In the page you edit, bare addresses are plain text, and these show as typed:
  ` ^block-ids`, `[/]` and the other task states of Obsidian, Logseq block
  properties, destinations with spaces, and `**bold: **text`.
- In the page you edit, a formula in a line is one piece: a double-click edits
  its TeX. `![[Note]]` in a line with other text is a link.
- Edited as source, by a double-click, not in place: a callout that folds
  (`> [!note]-`), `<details>` and `<aside>`, a paragraph that holds
  `![[image.png]]`, `^[an inline footnote]` or a `%%comment%%`, a footnote of
  several blocks, display math, and `![[Note]]` on a line of its own.
- `![[image.png]]`, `^[a note]` and `%%a comment%%` typed in the page show what
  they stand for once the file is opened again. `:emoji:` and `H~2~O` typed in
  the page are written as the characters they show.
- `<p align>` and `<div align>` do not center text.
- Display math: `\cancel`, `CD` diagrams and `\qty(…)` show their source.
  `\overbrace` and `\underbrace` do not stretch, `\boxed` has no frame,
  arrays have no rules, and colors are ignored.
- `$$…$$` in Mermaid labels does not render.
- A cell of an HTML table that holds a list, code or another table shows it as
  lines of text.
- Text in `<sub>` and `<sup>` that Unicode has no script characters for is
  smaller but stays on the baseline.
