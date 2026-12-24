# MDV-077 — Show what changed since you last read

State: in_progress
Owner / accountable lead: Min
Active writer: branch `claude/project-thread-wl2sam`
Created: 2026-12-24
Updated: 2026-12-24

## Outcome

Open rmdv next to an agent (or a colleague, or `git pull`) and see at once what
is new:

1. A file that appears in the open folder shows up in the sidebar by itself.
2. A file that changed since you last read it has a dot, also on its folder and
   its tab.
3. In the document, a green bar stands beside each new or changed passage, the
   new words are tinted, and a red mark shows where something was removed. A
   click shows what was there before.
4. `n` and `N` jump to the next and previous change, and on to the next file
   with changes.
5. A file, a folder, or everything can be marked as read.

This is the headline of v0.14: "A native Markdown reader that shows what
changed since you last read it."

## Non-goals

- No accept or reject, no restore of old text, no comments back to an agent.
- No comparison with git commits: the reference is what you last read here.
- No bars in the plain reader (PDF, CSV, TeX, data files, not UTF-8). These
  files get the dot only.
- No sync of the read state between computers.

## Rules

What counts as read:

- The reference (baseline) of a file is the version you last read in rmdv.
- The first time rmdv sees a folder, everything in it counts as read. A file
  that appears later is new. "Later" needs proof: the folder must have been
  listed completely before, with hidden files if the file is hidden.
- A new file has a dot and no bars. The dot goes when the file was open for
  about a second.
- A change counts as read after its rows were on screen for about a second
  while the window had the focus. "Mark as Read" does it at once.
- Bars stay while the file is open, so they do not vanish while you look at
  them. Leaving the file (another file, closing the tab, quitting) folds the
  read changes into the baseline; unread ones keep their mark and the dot.
- When another change arrives after you left the window, the changes read
  before that are folded first: only what is new since then has a mark.
- What you type yourself never gets a mark. Editing a changed passage counts
  as reading it.
- Changes only in blank lines, trailing spaces, or line endings are no
  changes.
- Dots compare content, not times: switching a git branch back and forth
  leaves none.

What is kept, and where:

- `<local data>/rmdv/seen/`, on this computer only, readable only by its owner.
- For every document listed in an opened folder: size, time, and one 32-bit
  hash per line. From this rmdv can tell which lines changed, not what they
  said.
- For documents opened in rmdv: also the text last read (up to 1 MB per file,
  64 MB in total, oldest first out). This is what "before" shows.
- Records of deleted files stay for 30 days, so a file that an agent deletes and
  writes again, or a branch switched back, does not come back as new.
- Settings › Reading › "Show changes since you last read" turns all of it off
  and removes the records.

Files that are not on this computer (iCloud Drive, OneDrive) are never read in
the background: that would download them.

## Design

| Part | Where | Notes |
| --- | --- | --- |
| Line hashes, hunks, fold, word differences | `src/changes.rs` | Pure; `similar` for the diff, with a deadline |
| Baselines on disk | `src/seen.rs` | One JSON file per listed folder, one text file per opened document |
| Folder events | `src/folder_watch.rs` | `notify`; an event only asks for a new bounded scan |
| State, read timer, jumps, pill, "before" card | `src/app/changes.rs` | Small hooks elsewhere |
| Bars, removed marks, word tints | `src/edit/view.rs`, `src/edit/surface.rs` | Drawn in the left margin; no layout change |
| Dots | `src/app/view/sidebar.rs`, `src/app/view/tab_list.rs` | In place of the file icon |

- A scan runs on a worker, at most one at a time, after 250 ms without events
  (at the latest one second after the first). Its result replaces the tree only
  when the listing differs, and keeps expanded folders, the cursor, a rename in
  progress, and folders scanned on their own.
- Linux watches each folder that the scan reads (a recursive watch would count
  every folder in `node_modules`); macOS and Windows watch the root and drop
  events from ignored folders. Without a watcher (network folders, WSL
  `/mnt/c`), rmdv scans when the window gets the focus.
- The Full Mindmap shows a fixed picture of the folder; updates wait until it
  closes.
- Marks are attached to document rows by node id, so typing elsewhere does not
  move them. Tables and code blocks mark the changed lines, not the whole
  block.

## Constraints and authority

- `src/changes.rs` and `src/seen.rs` do not depend on `App` or Iced.
- Folder scans, hashing, and store writes stay off the interface thread;
  results carry a request identity.
- Merge, tag, release, and announcements need Min's own yes. The pull request
  opens after v0.13.0 is published.
- New dependencies: `notify` 9 (CC0-1.0) and `similar` (Apache-2.0; already in
  the lock file through `insta`).

## Acceptance evidence

Completion check, repeatable in a cloud container:

- `cargo test --lib change` and `cargo test --lib seen` and
  `cargo test --lib folder_watch` pass, then the repository checks.
- One scripted run of the real window on a virtual display: a second program
  writes to the open folder, and the pictures show a new file, a dot, bars,
  tinted words, a removed mark, the "before" card, and the pill. Each picture
  is looked at.
- Measured on a folder with 5,000 documents and on a 1.7 MB document: time from
  a write to the dot, scan cost, extra time to open a file.
- Not covered in the cloud: macOS and Windows windows by hand. Say so.

## Progress

- [x] Read the code paths for reload, sidebar, tabs, and the editing surface.
- [ ] `src/changes.rs`
- [ ] `src/seen.rs`
- [ ] `src/folder_watch.rs` and the scan that applies its events
- [ ] Dots
- [ ] Bars, removed marks, word tints, "before" card
- [ ] Pill, `n`/`N`, mark as read, setting, menus, shortcut sheet
- [ ] Tests, measurements, pictures
- [ ] README, CHANGELOG, site shortcut list

## Decision log

- 2026-12-24 — Min chose this as the headline of the version after v0.13.0,
  over reading more file formats and over trimming.
- 2026-12-24 — A change counts as read when it was on screen, not when the file
  was opened: opening a long file at the top would otherwise clear changes far
  below that nobody saw.
- 2026-12-24 — The text of a document is kept only once it was opened in rmdv.
  Copying every file of a folder into the app's data would surprise people.
- 2026-12-24 — Line hashes for documents never opened: a first run then shows
  bars too, only without the old text.
