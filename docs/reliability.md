# Reliability

What rmdv does so that a crash, a full disk or a bad file costs nothing, and
how to check that it still does.

## Your text

- **Saving** (`src/doc_save.rs`) writes a temp file beside the document,
  flushes it, and renames it over the document. The disk holds the old text or
  the new text, never half of either. Permissions, symlinks, the creation date
  and extended attributes (Finder tags) are kept. A document with a second
  hard link, another owner, or a read-only folder is written in place, because
  a rename would break those.
- **Order.** Saves run in the background; each takes a ticket when it is asked
  for, so a slow older save cannot land after a newer one.
- **Drafts** (`src/drafts.rs`, `src/app/recovery.rs`). Unsaved edits are
  written to `<data dir>/rmdv/drafts` within a second of being typed and
  removed once saved or discarded. If one is still there when the document
  opens, a banner offers *Restore Edits* or *Discard*. Either way a copy goes
  to Local History.
- **View-only files** (`ViewOnly` in `src/app/loading.rs`). A PDF, a CSV and a
  web page are shown as converted text; a file that is not text (a Word
  document, a damaged file) is shown with `U+FFFD` for what could not be read.
  That text is not what the file holds, so it cannot be edited and ⌘S never
  writes it. Code and images are for reading only, too.
- **Encodings** (`src/encoding.rs`). A file in Big5, GB18030 (GBK, GB2312),
  UTF-16 or another encoding browsers know is edited like any other and saved
  in the encoding it came in. It opens for editing only if encoding the
  decoded text gives the file's bytes again. When you type a character the
  encoding lacks (an emoji in Big5), the file is saved as UTF-8 instead and a
  message says so; the version before that is in Local History. Except for
  UTF-16 with a byte order mark, nothing in such a file names its encoding, so
  it is guessed. The guess is reliable from about 16 Chinese characters on; a
  wrong one shows wrong characters but still keeps the file's bytes.

`<data dir>` is `~/Library/Application Support` on macOS and
`~/.local/share` on Linux.

## Staying open

- **Bad files.** The parsers keep at most `ast::MAX_NESTING` levels of
  quotes, lists and emphasis; deeper content is kept and joins the deepest
  level. Diagram and formula sources have a similar limit, and so does syntax
  coloring for YAML and Markdown code. A stack overflow cannot be caught, so
  these limits are what keeps such a file from closing the app.
- **Panics.** Release builds unwind, so a panic in a diagram renderer or a
  background task shows an error in its place instead of ending the process.
- **Launch** (`src/launch_guard.rs`). rmdv reopens the last tabs by itself. A
  file that ends the app within three seconds of being reopened is left closed
  at the next launch; its tab stays.
- **Crash log** (`src/crash_log.rs`). Panics are appended to
  `<data dir>/rmdv/crash.log`. It never leaves the computer.

## Checks

- `cargo test --test robustness` opens hostile Markdown, LaTeX, data files,
  code and diagrams on a 2 MB stack. Add a case there for every file that ever
  brings rmdv down.
- `cargo test --lib recovery` covers drafts, the launch guard and updates.
- CI: when GitHub never finds a runner for a job, `rerun-unstarted.yml` queues
  it again, up to three times. It leaves every run alone in which a job
  started and failed.
