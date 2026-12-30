---
title: File safety and help
description: Recover edits, find earlier versions, and fix common problems.
---

## Recover edits after a crash

Your edits are safe if rmdv closes unexpectedly or the power goes out. When you open the file again, a bar offers **Restore Edits** or **Discard**. If you discard them, a copy still goes to Local History.

Saving never leaves half a file. The disk has either the old version or the new one.

## Get an earlier version back

rmdv keeps a copy of a file before it saves over it, up to 50 for each file. Open the file, press <kbd>⌘⇧P</kbd>, and run **Show Local History of This File**. It shows the newest copy in Finder or your file manager, with the older ones beside it.

Local History has only versions that were replaced from within rmdv. It is no backup.

## What leaves your computer

Your files do not. rmdv uses the network for update checks and for images from the web that a document links to. [Offline mode](cli.md#offline-mode) stops both.

## Where rmdv keeps its files

rmdv puts nothing in your folders, except the files you add to a note.

| | Settings and themes | History, drafts and change marks |
|---|---|---|
| macOS | `~/Library/Application Support/rmdv` | `~/Library/Application Support/rmdv` |
| Linux | `~/.config/rmdv` | `~/.local/share/rmdv` |
| Windows | `%APPDATA%\rmdv` | `%LOCALAPPDATA%\rmdv` |

## Common problems

### A file is not in the list

- rmdv lists documents, not code, logs or images. [Supported files](formats.md) says which it lists and how to open the others.
- Files and folders that start with a dot are hidden. <kbd>⌘⇧.</kbd> shows them.
- In very large folders, rmdv stops at 5,000 files, and <kbd>⌘P</kbd> looks 8 folders deep. Open a smaller folder inside it.

### I cannot type in a file

PDF, CSV, HTML, code and image files are read-only. For JSON, YAML, TOML, TeX and plain text, use the source view (<kbd>⌘⇧E</kbd>).

### A PDF is blank

It is probably a scan, which has no text in it. If rmdv on Windows says that it needs `pdfium.dll`, [use the installer](install.md#windows) instead of the single `rmdv.exe`.

### The terminal does not find rmdv

Run **Install CLI** from the command palette. On Linux, check that `~/.local/bin` is in your `PATH`.

### Windows warns about the installer

The installer is not code-signed yet. In the SmartScreen window, choose **More info**, then **Run anyway**. Every release lists checksums in `SHA256SUMS`, so you can check the download first.

### There are no change marks

The first time you open a folder, everything in it counts as read. Also check that **Mark what changed** is on in Settings.

## Report a bug

Open an [issue on GitHub](https://github.com/minchenlee/rmdv/issues) and say what you did, which system you use, and which version of rmdv. If rmdv crashed, `crash.log` in the folder for history and drafts helps. It can name files on your computer, so read it before you attach it.
