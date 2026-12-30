#!/usr/bin/env bash
# Turns the PNG files in OUT into the files under site/assets.
set -euo pipefail
OUT=${OUT:?set OUT to the folder that shots.sh filled}
A=$(cd "$(dirname "$0")/../../site/assets" && pwd)
webp() { ffmpeg -y -loglevel error -i "$1" ${4:+-vf "$4"} -c:v libwebp -quality "$3" -compression_level 6 "$A/$2.webp"; }

for side in dark light; do
  for n in chinese mindmap full-mindmap changes edit notes files; do
    webp "$OUT/$n-$side.png" "shot-$n-$side" 82
    webp "$OUT/$n-$side.png" "shot-$n-$side-1x" 86 scale=1280:-1:flags=lanczos
  done
  webp "$OUT/ingest-$side.png" "render-mermaid-$side" 88 crop=1664:320:732:276
  webp "$OUT/tide-$side.png" "render-math-$side" 88 crop=1000:180:1064:256
done
for f in "$OUT"/theme-*.png; do
  webp "$f" "$(basename "$f" .png)" 84 scale=1600:-1:flags=lanczos
done

webp "$OUT/ingest-dark.png" tour-poster 82
webp "$OUT/ingest-dark.png" tour-poster-1x 86 scale=1280:-1:flags=lanczos
