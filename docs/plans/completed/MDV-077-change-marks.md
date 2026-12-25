# MDV-077 — Show what changed since you last read

State: done (merged to `main` at `db1cf03`, PR #148; ships in v0.14.0)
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
   with changes. `b` shows what the change replaced.
5. A file, a folder, or everything can be marked as read.

This is the headline of v0.14: "A native Markdown reader that shows what
changed since you last read it."

## Non-goals

- No accept or reject, no restore of old text, no comments back to an agent.
- No comparison with git commits: the reference is what you last read here.
- No bars in the plain reader (PDF, CSV, TeX, data files, files whose text
  can't be written back). These files get the dot only. A note in Big5,
  GB18030 or UTF-16 opens as a document and gets the bars.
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
- A step to the next change counts as having read the one before it, however
  short the look was.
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
- Settings › "Mark what changed" turns all of it off and removes the records.
  Turned on again, it starts from what is there then.

Files that are not on this computer (iCloud Drive, OneDrive) are never read in
the background: that would download them.

The source view (`⌘⇧E`) shows no marks. What arrives from outside while it is
open has its marks once the document is back; what is typed there gets none.

A document piped in with `rmdv -` leaves no record and has no marks: its own
temporary file is gone after a day, so no copy of its text may outlive it.

Going from change to change:

- `n` / `N`, `F7` / `⇧F7` (also with a caret in the text), or the arrows in the
  pill at the bottom. A walk starts at the first change on screen or below it,
  with a caret at the first one after the caret, and leaves none out.
- Past the last change it goes on to the next file with a dot, in the order of
  the sidebar, and lands on its first change (backwards on its last).
- A change in a folded section shows on the heading, and a step unfolds it.
- `b`, or a click on a bar, opens a card with the text from before under the
  change. The words that went are tinted. The card stays open from change to
  change; `Esc` closes it first and then ends the walk.
- The pill shows while something in the document is unread, during a walk, and
  for four seconds after the last change was read. "Mark as Read" is in it only
  while something unread is out of sight, "Next: file" once this one is read.

## Design

| Part | Where | Notes |
| --- | --- | --- |
| Line hashes, hunks, fold, word differences | `src/changes.rs` | Pure; `similar` for the diff, with a deadline |
| Baselines on disk | `src/seen.rs` | One JSON file per listed folder, one text file per opened document |
| Folder events | `src/folder_watch.rs` | `notify`; an event only asks for a new bounded scan |
| State, scans, read timer | `src/app/changes.rs` | Small hooks elsewhere |
| Bars, removed marks, word tints | `src/edit/changes.rs`, `src/edit/surface.rs` | Drawn in the left margin; no layout change |
| Which rows and words a change covers, and its text from before | `src/app/changes/compare.rs` | Runs on a worker for long documents |
| Dots, pill, card | `src/app/changes/view.rs`, `src/app/changes/walk.rs` | A dot takes the place of the file icon; on a closed folder and on Show Sidebar it is a small badge |

- A scan runs on a worker, at most one at a time, after 250 ms without events
  (at the latest one second after the first). Its result replaces the tree only
  when the listing differs, and keeps expanded folders, the cursor, a rename in
  progress, and folders scanned on their own.
- After a scan the next one waits eight times as long as it took. That does not
  show where a scan takes milliseconds; in a large folder that never rests (a
  home folder, a slow disk) it keeps rmdv from working all the time.
- Linux watches each folder that the scan reads (a recursive watch would count
  every folder in `node_modules`); macOS and Windows watch the root and drop
  events from ignored folders. Without a watcher (network folders, WSL
  `/mnt/c`), rmdv scans when the window gets the focus.
- The Mindmap's folder level shows a fixed picture of the folder; updates wait
  until it closes.
- Marks are attached to document rows by node id, so typing elsewhere does not
  move them. Tables and code blocks mark the changed lines, not the whole
  block.

## Constraints and authority

- `src/changes.rs` and `src/seen.rs` do not depend on `App` or Iced.
- Folder scans, hashing, and store writes stay off the interface thread;
  results carry a request identity. Documents under 64 KB are compared on it,
  as they are parsed on it; both parts of a comparison have a time limit.
- Merge, tag, release, and announcements need Min's own yes. The pull request
  opened after v0.13.0 was published.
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
- [x] `src/changes.rs`
- [x] `src/seen.rs`
- [x] `src/folder_watch.rs` and the scan that applies its events
- [x] Dots
- [x] Bars, removed marks, word tints, "before" card
- [x] Pill, `n`/`N`, mark as read, setting, menus, shortcut sheet
- [x] Tests, measurements, pictures: 1,863 unit and 106 integration tests, the
  lint baseline, and type checks for macOS and Windows pass. Timings are in
  `docs/performance.md`. The window was looked at on a virtual display in light
  and dark themes, wide and narrow.
- [x] macOS by hand: the owner tried a release build of `5baa898` on Apple
  silicon and approved it (2026-12-24)
- [x] README
- [x] Website: the shortcut table and a picture, prepared with v0.14.0
- [ ] Not covered: Windows by hand. CI compiles it there and runs no window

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
- 2026-12-24 — A walk starts at the first change on screen, also when that one
  was on screen long enough to count as read. Starting at the first unread one
  went from "6 changes" to "5 of 6", which reads as four lost.
- 2026-12-24 — `b` for "before". `o` (old) and `d` (diff) are closer to editors,
  but the card is titled "Before".
- 2026-12-24 — `F7` / `⇧F7` beside `n` / `N`: with a caret in the text the
  letters type, and F7 is "next change" in other editors.
