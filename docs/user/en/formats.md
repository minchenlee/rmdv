---
title: Supported files
description: Markdown from other apps, diagrams, math, data files, PDF and older text encodings.
---

| File | How it opens |
|---|---|
| `.md`, `.markdown` | As a document you can edit |
| `.json`, `.yaml`, `.yml`, `.toml` | As code, or as a [map](mindmap.md#json-yaml-and-toml); edit in the source view |
| `.tex` | As a document; edit in the source view |
| `.csv` | As a table, read-only |
| `.pdf` | As text, read-only (macOS and Linux) |

## Diagrams

rmdv draws Mermaid and Graphviz diagrams itself, without a browser. Put them in a code block marked `mermaid` or `dot`:

````md
```mermaid
flowchart LR
  Draft --> Review --> Publish
```
````

On a Linux system without the Times font, a Graphviz diagram can miss its labels.

## Math

| Where | Write |
|---|---|
| In a line | `$x^2$` or `\(x^2\)` |
| On its own | `$$…$$` |

Most LaTeX math works, including `align`, matrices, `\newcommand`, and Chinese, Japanese and Korean text. A formula that rmdv cannot draw shows its source.

## Code

Code blocks are colored for Rust, Python, JavaScript, TypeScript, Go, C, C++, Java, SQL, Bash, JSON, YAML, TOML, HTML, Markdown and more.

## Notes from other apps

rmdv reads notes exported from Notion, Obsidian, Bear, Typora, Logseq and Apple Notes. Beyond standard Markdown, these show as they should:

- Notion's `<aside>` boxes
- Image widths, such as `![alt|300](a.png)`
- HTML tables, and tags such as `<kbd>`, `<sub>`, `<mark>`

rmdv hides the long ids that Notion adds to file names. A Notion database exported as `.csv` shows as a table.

### Shown as you typed it

Some marks from other apps show as plain text in the page for now. Your file is not changed, and [HTML export](export.md) draws all of them:

- Callouts (`> [!note]`) show as a quote, and the text of a `<details>` block may show below its closed box
- Footnotes, `[[wikilinks]]`, `![[image.png]]` and `==highlights==`
- `:emoji:` codes and `%%comments%%`
- Math in `\[…\]` or in a code block marked `math`

You can still follow a wikilink: press <kbd>f</kbd> and choose it. `![[Other note]]` is a link to that note, not its content. rmdv has no plugins.

## PDF

rmdv takes the text out of a PDF on your computer and shows it like any other document. Pictures are left out. A scanned PDF has no text in it, so its page stays blank.

## Older text encodings

Files in Big5, GB18030 (GBK, GB2312), UTF-16 and other older encodings open with the right characters, and rmdv saves them in the encoding they came in.

- If you type a character that the encoding does not have, such as an emoji in a Big5 file, rmdv saves the file as UTF-8 and tells you.
- These files usually do not say which encoding they use, so rmdv guesses. A very short text may show wrong characters. The file itself stays intact.
