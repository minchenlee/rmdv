---
title: Command line and agents
description: Open files, jump to a section and read rmdv's state from a script or an AI agent.
---

The `rmdv` command opens files and controls the window that is open. A script or an AI agent can use it to show you the part it is talking about. [Install](install.md#the-rmdv-command) explains how to set it up.

## Open a file or folder

```sh
rmdv notes.md
rmdv notes.md --line 42
rmdv notes.md --section "Install/Windows"
rmdv ~/notes
```

A section is written as its headings from the top one down, with `/` between them. If rmdv is already open, the file opens there. Otherwise rmdv starts.

To read what another program prints, use `-`:

```sh
git show HEAD:README.md | rmdv -
```

## Control the window

| Command | Does |
|---|---|
| `rmdv open <file>` | Opens a file; takes `--line` and `--section` |
| `rmdv open-folder <folder>` | Opens a folder |
| `rmdv goto --section <path>` | Goes to a section, or a line with `--line` |
| `rmdv mode <mode>` | Switches to `view`, `edit` (the source), `mindmap` or `full-mindmap` (the folder) |
| `rmdv search <words>` | Searches the folder and shows the results |
| `rmdv reveal <file>` | Opens a file and shows it in the file list |
| `rmdv current` | Prints the open file, line, folder and mode |
| `rmdv theme set <name>` | Changes to one of the 12 main [themes](settings.md#themes) |
| `rmdv screenshot <file.png>` | Saves a picture of the window |
| `rmdv resize <width> <height>` | Changes the window size |
| `rmdv focus` | Brings the window to the front |
| `rmdv close` | Closes the window |

`open`, `goto`, `mode` and `reveal` also bring the window to the front. Add `--no-focus` to leave it where it is. **Focus window on agent navigation** in Settings changes the default.

## Read the answers

Each command prints one line of JSON:

```json
{"id":1,"ok":true}
{"id":1,"ok":false,"error":"section \"Setup\" not found"}
```

The exit code is 0 when it worked, 1 when rmdv refused, and 2 when rmdv could not be reached or the command was wrong.

## Commands that need no window

`rmdv export` writes a note as [HTML or PDF](export.md). `rmdv list-sections` prints the headings of a file, with the path that `--section` takes:

```sh
rmdv list-sections notes.md | jq -r '.[].path'
```

Add `--pretty` before the command for JSON that is easier to read.

## Tell your agent about it

Put something like this in your agent's instructions, such as `AGENTS.md` or `CLAUDE.md`:

```md
When you point me to a Markdown file, open it for me at the right place:
rmdv open <file> --section "<Heading/Subheading>"
Run `rmdv list-sections <file>` to get the section paths.
```

You do not need this to see what an agent wrote. rmdv [marks the changes](changes.md) by itself.

## Offline mode

rmdv uses the network for two things: update checks, and images from the web that a document links to. `--offline` stops both.

```sh
rmdv --offline untrusted.md
```

To always start that way, set `RMDV_OFFLINE=1`. If rmdv is already open, it goes offline before it opens the file. **Turn Offline Mode On** and **Turn Offline Mode Off** in the command palette switch it by hand.
