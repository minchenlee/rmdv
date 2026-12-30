---
title: Edit
description: Type into the page, insert blocks, and switch to the Markdown source.
---

Click into the text and type. The file stays plain Markdown, and the parts you do not touch keep their exact text. Press <kbd>Esc</kbd> to leave the text and go back to reading.

## Type Markdown

Markdown turns into formatting while you type:

| Type | Get |
|---|---|
| `# ` to `###### ` | Heading 1 to 6 |
| `- `, `* ` or `+ ` | Bulleted list |
| `1. ` | Numbered list |
| `[] ` | To-do list |
| `> ` | Quote |
| ` ``` ` and a space | Code block |
| `---` | Divider |
| `**bold**`, `*italic*`, `~~strike~~` | Bold, italic, strikethrough |
| `` `code` `` | Inline code |
| `[text](address)` | Link |

Full-width characters from a Chinese or Japanese keyboard count too. If you wanted the characters themselves, press <kbd>⌘Z</kbd> once.

## Insert a block

Type <kbd>/</kbd> at the start of an empty line and choose from the menu: headings, lists, quote, code, table, divider, math, Mermaid, image, or file. Keep typing to filter the menu.

![The block menu open in a note](../../../site/assets/docs/slash-dark.webp)

## Format text

Select some text for a small toolbar, or use the keys:

- <kbd>⌘B</kbd> bold, <kbd>⌘I</kbd> italic, <kbd>⌘⇧X</kbd> strikethrough
- <kbd>⌘E</kbd> inline code
- <kbd>⌘K</kbd> add or edit a link

## Move blocks

Drag a block by the handle at its left, or press <kbd>⌥↑</kbd> and <kbd>⌥↓</kbd>. <kbd>⌘D</kbd> duplicates it. Click the handle to turn a block into another kind, copy it as Markdown, or delete it.

## Tables, code, diagrams and math

- **Tables**: click a cell and type. Point at a table to see the handles for its rows and columns and the bars that add new ones.
- **Code**: type in place. The menu on the block sets the language.
- **Diagrams and math**: click one to edit its source. The picture follows while you type.
- **Math in a sentence**: type `$x^2$`. To change a formula, double-click it and edit its TeX.

A few kinds of paragraph cannot be edited in place, such as one with an image in it. Double-click one to edit its Markdown.

## Images and files

Type `/image` or `/file`, drop a file on the page, or choose **Insert Image…** from the right-click menu. A file from outside the note's folder is copied into `assets/` beside the note, and the note links to the copy. You can also paste an image, such as a screenshot, or files you copied in the file manager.

## Saving

rmdv saves by itself one second after you stop typing. It also saves when the window loses focus, before it opens another file, and when it closes. <kbd>⌘S</kbd> saves at once.

If another program changes the file while you have unsaved edits, a bar asks which version to keep. The other one goes to [Local History](troubleshooting.md#get-an-earlier-version-back).

## Source view

Press <kbd>⌘⇧E</kbd> to see the raw Markdown, and again to go back. The caret stays at the same place, and <kbd>⌘Z</kbd> also undoes edits you made before the switch.

In the source view, type `[[` or `](` to pick a file to link to, and `#` after the file to pick a heading.

![The same note as raw Markdown](../../../site/assets/docs/source-dark.webp)

## Files you can only read

PDF and CSV files, and files that are not text, open read-only. rmdv shows a converted version of them, and never writes that version over your file. JSON, YAML, TOML and TeX files can be edited in the source view.
