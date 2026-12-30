---
title: Export and print
description: Turn a note into one HTML file or a PDF, or print it.
---

rmdv writes a note as one HTML file with everything in it: the styles, your local images, and the diagrams and math as pictures. The page has no scripts and opens in any browser.

## HTML from the app

Open the note, press <kbd>⌘⇧P</kbd>, and run **Export as HTML**. rmdv writes the page beside the note, in the theme on your screen.

## HTML from the command line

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

Press <kbd>⌘⇧P</kbd> and run **Export as PDF**. rmdv writes the PDF beside the note, with page numbers and with the headings as bookmarks. From the command line:

```sh
rmdv export notes.md --pdf
```

| Option | Does |
|---|---|
| `-o report.pdf` | Writes to another file |
| `--paper letter` | Uses Letter paper, or `a4`; the default is the size of your region |

A browser makes the PDF without opening a window: Chrome, Edge, Brave or Chromium, whichever is installed. If there is none, rmdv opens the print dialog of your default browser, where you choose **Save as PDF**. The command line stops with an error instead. If your browser is in an unusual place, set `RMDV_BROWSER` to its program file.

A PDF is always light on white. If you use a dark theme, it takes the colors of your light theme. Folded parts are printed open, and links to other notes become plain text.

rmdv never replaces a PDF that it did not make. The app picks another name, such as `notes (2).pdf`.

## Print

Press <kbd>⌘⇧P</kbd> and run **Print…**. Your default browser opens the note with the print dialog, laid out like the PDF. On a Mac, **Print…** is also in the File menu.
