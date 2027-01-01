---
title: Supported files
description: Markdown from other apps, diagrams, math, data files, PDF, web pages, code, images and older text encodings.
---

| File | How it opens |
|---|---|
| `.md`, `.markdown`, `.mdx` | As a document you can edit |
| `.json`, `.yaml`, `.yml`, `.toml` | As code, or as a [map](mindmap.md#json-yaml-and-toml); edit in the source view |
| `.tex` | As a document; edit in the source view |
| `.csv` | As a table, read-only |
| `.pdf` | As text, read-only |
| `.html`, `.htm`, `.xhtml` | As a document, read-only |
| `.txt`, `.log` | As it is written; edit in the source view |
| Code, such as `.py`, `.rs`, `.ts` or `Makefile` | As colored code, read-only |
| `.png`, `.jpg`, `.gif`, `.webp`, `.svg` | As a picture; click it to zoom |

The file list, <kbd>⌘P</kbd> and the folder search leave out code, `.log`, `.xhtml` and images, so that they do not bury your notes. Open them from a link, with <kbd>⌘O</kbd>, or from the [command line](cli.md).

## Diagrams

rmdv draws Mermaid and Graphviz diagrams itself, without a browser. Put them in a code block marked `mermaid` or `dot`:

````md
```mermaid
flowchart LR
  Draft --> Review --> Publish
```
````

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

- Callouts (`> [!note]`), `<details>` toggles, and Notion's `<aside>` boxes
- `[[wikilinks]]`, `![[image.png]]`, `==highlights==` and footnotes
- `:emoji:` codes, `H~2~O`, and `%%comments%%`, which stay hidden
- `![[Another note]]` or `![[Another note#Heading]]` on a line of its own, which shows that note, or that part of it, in a frame
- Math in `\[…\]` or in a code block marked `math`
- Image widths, such as `![alt|300](a.png)`
- HTML tables, and tags such as `<kbd>`, `<sub>`, `<mark>`

rmdv hides the long ids that Notion adds to file names. A Notion database exported as `.csv` shows as a table.

### What you edit as source

You edit most of these in place, like any other text. Type `> [!tip]` and a space to make a callout. For these, double-click to edit the source:

- Callouts that fold (`> [!note]-`), `<details>` and `<aside>`
- Math on its own, and `![[Another note]]` on its own
- Paragraphs with `![[image.png]]`, `^[a note]` or `%%a comment%%`

`![[image.png]]`, `^[a note]` and `%%a comment%%` that you type in the page show what they stand for once you open the file again.

### Shown as you typed it

Bare web addresses, `^block-ids`, extra task states such as `[/]`, and Logseq properties show as plain text in the page. rmdv has no plugins.

## PDF

rmdv takes the text out of a PDF on your computer and shows it like any other document. Pictures are left out. A scanned PDF has no text in it. rmdv then says so and offers to open it in your default app.

## Web pages

rmdv shows the text of an HTML page with its headings, lists, tables, code, links and images. It leaves out styles, scripts and drawings inside the page. To see the page as it was made, right-click it and choose **Open in Default App**.

## Older text encodings

Files in Big5, GB18030 (GBK, GB2312), UTF-16 and other older encodings open with the right characters, and rmdv saves them in the encoding they came in.

- If you type a character that the encoding does not have, such as an emoji in a Big5 file, rmdv saves the file as UTF-8 and tells you.
- These files usually do not say which encoding they use, so rmdv guesses. A very short text may show wrong characters. The file itself stays intact.
