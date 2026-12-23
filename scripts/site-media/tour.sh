#!/usr/bin/env bash
# Records the hero video in real time: real keys, no speed-up. Writes a
# near-lossless OUT/tour.mkv, and OUT/tour.txt with the start of each step in
# seconds (the data-at values in the page).
source "$(dirname "$0")/lib.sh"
OUT=${OUT:?set OUT to a folder for the recording}
mkdir -p "$OUT"
say() { xdotool type --delay 95 "$1"; }
step() { awk -v a="$t0" -v b="$(date +%s.%N)" -v n="$1" 'BEGIN { printf "%.2f %s\n", b - a, n }' >>"$OUT/tour.txt"; }

start_display
start_app one-dark
v=$vault
r open "$v/README.md"; sleep 1.5

: >"$OUT/tour.txt"
ffmpeg -y -loglevel error -f x11grab -draw_mouse 0 -framerate 30 \
  -video_size "$((1280 * SCALE))x$((800 * SCALE))" -i "$DISPLAY" \
  -c:v libx264 -preset ultrafast -qp 14 "$OUT/tour.mkv" </dev/null &
rec=$!
sleep 1; t0=$(date +%s.%N)

step open;   sleep 1.2; key ctrl+p; sleep .7; say ingest; sleep .8; key Return
sleep 1.4
step draw;   sleep 1.2; key space; sleep 1.5; key space; sleep 1.6; key g; sleep 1.2
step map;    key ctrl+shift+m; sleep .9; key ctrl+alt+b; sleep .5; sleep .7
key Down; sleep 1.2; key Down; sleep 1.4; key Return; sleep 2; key ctrl+m; sleep 1.2
step search; key ctrl+shift+f; sleep .7; say retry; sleep 2; key Down; sleep .7; key Down; sleep .7; key Return; sleep 1.8
step theme;  r open "$v/design/tide-model.md"; sleep 1.2
for _ in 1 2 3 4 5; do key ctrl+t; sleep 1.1; done
step end
kill -INT "$rec"; wait "$rec" || true
