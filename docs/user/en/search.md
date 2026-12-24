---
title: Search
description: Find a file by name, words in the open document, or words in the whole folder.
---

| Key | Searches |
|---|---|
| <kbd>⌘P</kbd> | File names |
| <kbd>⌘F</kbd> or <kbd>/</kbd> | The open document |
| <kbd>⌘⇧F</kbd> | The text of every file in the folder |
| <kbd>⌘⇧O</kbd> | The headings of the open document |

## Find a file

<kbd>⌘P</kbd> matches part of a name, and the letters do not have to be next to each other. Before you type, it lists the files you read last. You can also paste a path.

## Find in the document

<kbd>⌘F</kbd> marks every match. In the source view it searches the raw Markdown.

## Search the folder

<kbd>⌘⇧F</kbd> opens a page of results that fills while you type. The best file comes first, with the lines that match.

![Search results for a folder, best file first](../../../site/assets/docs/search-dark.webp)

- **Several words** can be in any order and anywhere in the file: `tide model`.
- **Quotes** keep a phrase together: `"tide model"`.
- **Typing mistakes** are fixed when the word is nowhere in the folder. rmdv then uses the closest word that is. Words in quotes are never changed.

Capital letters do not matter. File names count as well as text.

## What is not searched

- PDF files, and files larger than 16 MB
- Hidden files, unless you show them with <kbd>⌘⇧.</kbd>
