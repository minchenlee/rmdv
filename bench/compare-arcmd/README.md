# rmdv vs ArcMD benchmark (macOS)

Black-box comparison of two native Markdown apps on the same Mac, the same
documents and the same synthetic input. Neither app is instrumented, so the
numbers mean the same thing for both:

| Metric | How it is measured |
| --- | --- |
| Startup: window | Launch request (LaunchServices, file passed as an open-document event) → first on-screen window of that process (`CGWindowList`, polled every 1 ms). |
| Startup: settled | Last window update before 1 s with no update (ScreenCaptureKit). An upper bound: it can't be lower than `capture_ready_ms`. |
| Memory | Physical footprint (`proc_pid_rusage`, the Activity Monitor "Memory" figure) 1.5 s after settling, after scrolling, after typing. |
| Scrolling | Window resized to 1280×800, then trackpad-style pixel scroll events at 120/s, 20 px each, 0.75 s down / 0.75 s up for 4 s. Frames the window server actually received from the app are counted with ScreenCaptureKit: fps, gap p95/max, hitches (gap > 2.5 refreshes), CPU %. |
| Typing | 100 × `x` then 100 × Backspace, 60–140 ms apart, in the 100k document. Latency = key posted → first window update after it (one-refresh resolution). |

What it does *not* measure: photon latency (needs a camera or a Typometer
style probe), and the apps' own internal CPU timers. ArcMD's published
numbers (`docs/performance.md` in its repo) are in-process CPU scene times
and rmdv's (`docs/benchmarks.md`) are in-process checkpoints; neither is
comparable to the other, which is why this harness exists.

## Documents

`gen_fixtures.py` writes `doc-10k.md`, `doc-100k.md`, `doc-1m.md` (characters,
seeded and deterministic): headings, styled paragraphs, links, lists, quotes,
fenced code and pipe tables. No Mermaid, math or images, so no app is timed
on a feature the other lacks. The sizes match the ones ArcMD reports.

## Requirements

- macOS 14+, Xcode Command Line Tools (`swiftc`, `python3`).
- Both apps installed (defaults `/Applications/rmdv.app`, `/Applications/ArcMD.app`;
  override with `RMDV_APP=` / `ARCMD_APP=`). Use a release build of rmdv.
- The terminal running the script needs **Screen Recording** and
  **Accessibility** permission (the script prompts; restart the terminal after
  granting).
- Quit both apps first. Plug in power, close other heavy apps.

## Run

```sh
cd bench/compare-arcmd
./run.sh setup      # build probe + fixtures; open each app once: dismiss
                    # onboarding, choose the light theme, quit
./run.sh measure    # unattended, ~10 min: 3 sizes × 5 runs × 2 apps, alternating order
./run.sh typing     # 3 runs × 2 apps; you place the caret each time
./run.sh report     # prints the Markdown tables again
```

Results go to `~/rmdv-bench/results.jsonl` (one JSON object per run, every raw
metric), summary to stdout. Each run opens a fresh copy of the document.

## Isolation

- rmdv runs with `RMDV_SOCKET=~/rmdv-bench/rmdv.sock`, so a personal instance
  never receives the open request. rmdv still reads your normal prefs (theme,
  glass, saved window frame); the input tests resize the window anyway.
- ArcMD runs with `ARCMD_HOME=~/rmdv-bench/arcmd-home`, so its settings and
  spaces stay out of your own.

## Caveats

- ScreenCaptureKit counts window-server updates, so a blinking caret or a
  spinner also counts as a frame. Typing latency uses the first update after
  each key, so a caret blink can only make it look *faster*, rarely, and the
  median ignores it.
- Startup includes LaunchServices overhead, equally for both. The first
  launch of each app per size is an untimed warm-up; for a true cold start
  run `sudo purge` before `measure`.
- rmdv's editing comparison depends on the build: a release build edits in
  the ⌘E source mode, a `feat/wysiwyg` build edits in place like ArcMD. Say
  which build the numbers came from.
