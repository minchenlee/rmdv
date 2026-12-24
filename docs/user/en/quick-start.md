---
title: Quick start
description: Open a folder, find a file, read it and change a line, in five minutes.
---

This page takes you through one folder of notes. Any folder with Markdown files will do. rmdv opens it where it is, without importing anything.

On Windows and Linux, ⌘ is Ctrl and ⌥ is Alt.

## Open a folder

Press <kbd>⌘O</kbd> and choose a folder, or drop one on the window. From a terminal:

```sh
rmdv ~/notes
```

The files appear on the left. Click one to read it. It opens in a tab above the file list.

![rmdv with a folder open: tabs and files on the left, a note with a flowchart on the right](../../../site/assets/docs/main-dark.webp)

## Find a file

Press <kbd>⌘P</kbd> and type part of a file name. The files you read last come first, so <kbd>⌘P</kbd> then <kbd>Enter</kbd> goes back to the previous one.

To find words inside files, press <kbd>⌘⇧F</kbd>. Results appear while you type.

## Read

Scroll as usual, or keep your hands on the keyboard:

- <kbd>Space</kbd> goes down one page, <kbd>⇧Space</kbd> goes up.
- <kbd>]</kbd> and <kbd>[</kbd> go to the next and previous heading.
- <kbd>⌘⇧O</kbd> lists the headings, so you can type part of one and jump to it.

When you open the file again, it starts where you left it.

## Change something

Click into the text and type. There is no edit mode to switch on. Type `# ` at the start of a line for a heading or `- ` for a list, and press <kbd>/</kbd> on an empty line to pick a block.

rmdv saves one second after you stop typing. Press <kbd>Esc</kbd> to go back to reading.

## See the whole picture

Press <kbd>⌘M</kbd> to see the headings of the document as a mind map. Press <kbd>←</kbd> on the first heading to go out to the folder. <kbd>Esc</kbd> takes you back to the text.

## Two keys to remember

- <kbd>⌘⇧P</kbd> opens the command palette, which has every command and its shortcut.
- <kbd>⌘/</kbd> shows all shortcuts on one sheet.

## Next steps

- [Read and move around](reading.md)
- [Edit](editing.md)
- [See what changed](changes.md), if an AI agent or a colleague writes in the same folder
