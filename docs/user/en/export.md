---
title: Export to HTML
description: Turn a note into one HTML file that opens anywhere.
---

rmdv writes a note as one HTML file with everything in it: the styles, your local images, and the diagrams and math as pictures. The page has no scripts and opens in any browser.

## From the app

Open the note, press <kbd>⌘⇧P</kbd>, and run **Export as HTML**. rmdv writes the page beside the note, in the theme on your screen.

## From the command line

```sh
rmdv export notes.md
```

This writes `notes.html` beside the note. rmdv does not have to be open.

| Option | Does |
|---|---|
| `-o page.html` | Writes to another file; `-o -` writes to the terminal |
| `--title "My page"` | Sets the page title; the default is the first heading |
| `--theme nord` | Uses that theme; `rmdv theme list` shows the names |
| `--theme auto` | Follows the reader's light or dark setting |
| `--offline` | Turns images from the web into links, so the page loads nothing |

Without `--theme`, the page looks like your rmdv: the same theme, font size, line spacing and text width.

To export Markdown from another program, pipe it in:

```sh
cat notes.md | rmdv export - > notes.html
```

## Make a PDF

rmdv does not write PDF files. Export to HTML, open the page in a browser, and print it to PDF.
