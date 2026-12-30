---
title: Read and move around
description: Tabs, headings, links, history and reading comfort in rmdv.
---

## The left panel

The left panel has your open tabs on top and the folder's files below. <kbd>⌘\</kbd> hides or shows it. While it is hidden, move the pointer to the left edge of the window and it slides out over the page.

Right-click a file for more: reveal it in Finder or your file manager, copy its path, create, rename, or move it to the trash. <kbd>⌘⇧.</kbd> shows hidden files. <kbd>⌘R</kbd> reads the file and the folder again, though rmdv follows changes on disk by itself.

## Tabs

A click on a file opens it in a new tab, or shows the tab it already has. The tabs come back when you start rmdv again.

- <kbd>⌘1–9</kbd> shows tab 1 to 9, and <kbd>⌘⇧[</kbd> and <kbd>⌘⇧]</kbd> show the previous and next tab.
- <kbd>⌘W</kbd> closes a tab. <kbd>⌘⇧T</kbd> opens it again.
- <kbd>⌘⌥↑</kbd> and <kbd>⌘⌥↓</kbd> move a tab. You can also drag it.

rmdv keeps up to 64 tabs open.

## Scroll

| Key | Moves |
|---|---|
| <kbd>j</kbd> / <kbd>k</kbd> | A little down / up |
| <kbd>Space</kbd> / <kbd>⇧Space</kbd> | One page down / up |
| <kbd>g</kbd> / <kbd>G</kbd> | To the top / bottom |
| <kbd>]</kbd> / <kbd>[</kbd> | To the next / previous heading |
| <kbd>}</kbd> / <kbd>{</kbd> | To the next / previous file in the folder |

These keys work while no caret is in the text. If you are typing, press <kbd>Esc</kbd> first.

## Jump to a heading

Press <kbd>⌘⇧O</kbd> and type part of the heading. The outline in the sidebar shows the same headings and marks the one you are reading.

To fold headings, press <kbd>⌘K</kbd> and then a number: <kbd>1</kbd> folds every heading, and <kbd>2</kbd> folds the headings from level 2 down. <kbd>⌘K</kbd> then <kbd>0</kbd> opens them all.

## Follow a link

Click a link, or press <kbd>f</kbd> and type part of its text. That works for links to other notes, to headings (`note.md#heading`) and to web pages. For `[[wikilinks]]`, use <kbd>f</kbd>.

- Rest the pointer on a link to a note to see its first lines.
- If the file does not exist, rmdv says so when you click the link.
- <kbd>⌘[</kbd> goes back to where you were, and <kbd>⌘]</kbd> goes forward. On a Mac, a two-finger swipe does the same when “Swipe between pages” is on in System Settings.

## Come back to your place

rmdv remembers where you stopped in every file, also after its tab was closed or rmdv was restarted. <kbd>⌘P</kbd> shows how far you got.

## Make it comfortable

- <kbd>⌘+</kbd> and <kbd>⌘-</kbd> change the text size. <kbd>⌘0</kbd> resets it.
- <kbd>⌘⌥[</kbd> and <kbd>⌘⌥]</kbd> make the text column narrower or wider.
- <kbd>⌘T</kbd> goes to the next theme.

[Settings and themes](settings.md) has the rest, such as line spacing.

## Copy text

Drag to select. A selection can run over paragraphs, headings, lists and quotes. A double click selects a word and a triple click selects a line. <kbd>⌘A</kbd> then <kbd>⌘C</kbd> copies the whole document.
