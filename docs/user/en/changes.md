---
title: See what changed
description: Find out what an AI agent, a colleague or git pull changed since you last read.
---

When something else writes in your folder, such as an AI agent, a colleague, or `git pull`, rmdv shows what is new since you last read it. You do not have to set anything up.

![A note with green bars beside new text, and dots on changed files in the sidebar](../../../site/assets/docs/changes-dark.webp)

## What the marks mean

- **A dot** on a file means that it is new or that it changed. A closed folder shows a dot when something inside it did.
- **A green bar** stands beside each new or changed passage. New words have a tint.
- **A red mark** shows where text was removed.

New files appear in the sidebar by themselves. What you type yourself never gets a mark.

## Go through the changes

| Key | Does |
|---|---|
| <kbd>n</kbd> | Goes to the next change, then on to the next changed file |
| <kbd>N</kbd> | Goes to the previous change |
| <kbd>b</kbd> | Shows the text from before the change |
| <kbd>Esc</kbd> | Closes the text from before |

While the caret is in the text, use <kbd>F7</kbd> and <kbd>⇧F7</kbd> instead of <kbd>n</kbd> and <kbd>N</kbd>. You can also click a bar to see the text from before, or use the arrows at the bottom of the page.

## When a change counts as read

A change counts as read once it was on screen for about a second while the rmdv window was active. The bars stay until you leave the file, so they do not disappear while you look at them.

To clear marks without reading, right-click a file or folder and choose **Mark as Read**. **Mark All Files as Read** in the command palette clears the whole folder.

## Good to know

- The first time you open a folder, everything in it counts as read. Marks start with the next change.
- rmdv compares with what you last read, not with a git commit.
- rmdv can show the text from before only for files that you have opened in it.
- Switching to another git branch and back leaves no dots, because rmdv compares the content of the files.
- PDF, CSV, TeX, JSON, YAML and TOML files get a dot but no bars. The source view shows no bars either.

## Privacy

The record of what you have read stays on your computer. To turn the marks off and delete the record, open Settings (<kbd>⌘,</kbd>) and switch off **Mark what changed**.
