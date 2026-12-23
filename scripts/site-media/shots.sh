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
  r open "$v/notes/release-plan.md"; r mode mindmap; sleep 1.5
  shot "$OUT/mindmap-$side.png"
  r mode view; r open "$v/design/ingest.md"; sleep 1
  r mode full-mindmap; sleep 1.5
  key ctrl+alt+b; sleep 1
  at 514 767; sleep 1.5 # "fit" in the map's toolbar
  shot "$OUT/full-mindmap-$side.png"
done

for t in ${THEMES:-one-dark one-light github-dark github-light solarized-dark solarized-light gruvbox-dark nord dracula tokyo-night}; do
  start_app "$t"
  r open "$v/design/tide-model.md"; sleep 1.5
  shot "$OUT/theme-$t.png"
done
