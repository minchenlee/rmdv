#!/usr/bin/env bash
# Screenshots for the documentation pages, written straight to
# site/assets/docs/ as WebP at 2x. SIDES limits it, as in shots.sh.
source "$(dirname "$0")/lib.sh"
site=$here/../../site/assets/docs
mkdir -p "$site"
start_display
v=$vault
save() { shot "$WORK/$1.png"; ffmpeg -y -loglevel error -i "$WORK/$1.png" -c:v libwebp -quality 82 "$site/$1-$side.webp"; }

for side in ${SIDES:-dark light}; do
  export XDG_DATA_HOME=$WORK/data-$side
  rm -rf "$XDG_DATA_HOME"
  start_app "one-$side"
  # What the reader has read before the agent below changes it.
  r open "$v/notes/release-plan.md"; sleep 2
  r open "$v/design/ingest.md"; sleep 2.5
  save main

  key ctrl+shift+e; sleep 1.5
  save source
  key ctrl+shift+e; sleep 1

  key ctrl+shift+f; sleep 1
  xdotool type --delay 40 'tide model'; sleep 2
  save search
  key Escape; sleep 1

  # Another program writes while the note is closed.
  r open "$v/notes/release-plan.md"; sleep 1.5
  python3 - "$v" <<'PY'
import pathlib, sys
vault = pathlib.Path(sys.argv[1])
note = vault / "design/ingest.md"
text = note.read_text()
lines = text.split("\n")
at = next(i for i, l in enumerate(lines) if l and not l.startswith("#"))
lines[at] += " Every reading now carries the firmware version of its buoy."
lines[at + 1:at + 1] = ["", "Readings that arrive twice are dropped by their sequence number."]
note.write_text("\n".join(lines))
(vault / "design/alerts.md").write_text("# Alerts\n\nWho hears about a failed buoy, and when.\n")
PY
  sleep 2.5
  r open "$v/design/ingest.md"; sleep 1.2
  save changes
  sleep 2

  r open "$v/notes/standup.md"; sleep 1.5
  # A caret at the end of the note, a new line, and the block menu.
  at 700 300; sleep 0.5
  key ctrl+Down; key Return; key Return; sleep 0.3
  xdotool type '/'; sleep 1
  save slash
  key Escape; key Escape; sleep 1

  key ctrl+backslash; sleep 0.6
  r open "$v/notes/release-plan.md"; r mode mindmap; sleep 2
  at 554 766; sleep 1.5 # "fit" in the map's toolbar
  save mindmap-doc
  r mode full-mindmap; sleep 2
  at 514 767; sleep 1.5
  save mindmap-folder
done
