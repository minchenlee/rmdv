#!/usr/bin/env bash
# Screenshots for site/assets, as PNG at 2x into OUT. encode.sh turns them
# into the WebP files that the page uses.
source "$(dirname "$0")/lib.sh"
OUT=${OUT:?set OUT to a folder for the PNG files}
mkdir -p "$OUT"
start_display
v=$vault

for side in ${SIDES:-dark light}; do
  start_app "one-$side"
  r open "$v/design/tide-model.md"; sleep 1.5
  shot "$OUT/tide-$side.png"
  r open "$v/design/ingest.md"; sleep 2
  shot "$OUT/ingest-$side.png"
  r open "$v/reading/潮汐筆記.md"; sleep 1.5
  shot "$OUT/chinese-$side.png"
  key ctrl+b
  r open "$v/notes/release-plan.md"; r mode mindmap; sleep 1
  key ctrl+alt+b; sleep 1 # the page panel off
  at 749 767; sleep 1.5 # "fit"
  shot "$OUT/mindmap-$side.png"
  key ctrl+alt+b; sleep .5
  r mode view; r open "$v/design/ingest.md"; sleep 1
  r mode full-mindmap; sleep 1.5
  at 514 767; sleep 1.5 # "fit" in the map's toolbar
  shot "$OUT/full-mindmap-$side.png"

  # Another program changes a note that was read before, and adds one.
  start_app "one-$side"
  r open "$v/notes/operator-guide.md"; sleep 2.5
  r open "$v/README.md"; sleep 2
  cp "$here/operator-guide-changed.md" "$v/notes/operator-guide.md"
  printf '# Station check\n\nThree buoys need a new battery.\n' >"$v/notes/station-check.md"
  sleep 2
  r open "$v/notes/operator-guide.md"; sleep .8
  key n; sleep .4; key b; sleep .8
  shot "$OUT/changes-$side.png"

  # The menu of blocks, on a new line of a note.
  start_app "one-$side"
  r open "$v/notes/operator-guide.md"; sleep 1.5
  xdotool mousemove "$((900 * SCALE))" "$((181 * SCALE))" click 1; sleep .4
  key End Return; sleep .4; key slash; sleep 1
  shot "$OUT/edit-$side.png"

  # A note with the marks of other note apps.
  start_app "one-$side"
  cp "$here/station-visit.md" "$v/notes/station-visit.md"
  r open "$v/notes/station-visit.md"; sleep 7 # until the "New file" notice is gone
  shot "$OUT/notes-$side.png"

  # A web page beside the notes.
  start_app "one-$side"
  cp "$here/week-report.html" "$here/week-chart.svg" "$v/notes/"
  r open "$v/notes/week-report.html"; sleep 7 # until the "New file" notice is gone
  shot "$OUT/files-$side.png"
done

for t in ${THEMES:-one-dark one-light github-dark github-light solarized-dark solarized-light gruvbox-dark nord dracula tokyo-night}; do
  start_app "$t"
  r open "$v/design/tide-model.md"; sleep 1.5
  shot "$OUT/theme-$t.png"
done
