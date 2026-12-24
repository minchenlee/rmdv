#!/usr/bin/env bash
# Turns the PNG files and the recording in OUT into the files under site/assets.
set -euo pipefail
OUT=${OUT:?set OUT to the folder that shots.sh and tour.sh filled}
A=$(cd "$(dirname "$0")/../../site/assets" && pwd)
webp() { ffmpeg -y -loglevel error -i "$1" ${4:+-vf "$4"} -c:v libwebp -quality "$3" -compression_level 6 "$A/$2.webp"; }

for side in dark light; do
  for n in chinese mindmap full-mindmap changes edit; do
    webp "$OUT/$n-$side.png" "shot-$n-$side" 82
    webp "$OUT/$n-$side.png" "shot-$n-$side-1x" 86 scale=1280:-1:flags=lanczos
  done
  webp "$OUT/ingest-$side.png" "render-mermaid-$side" 88 crop=1664:320:732:276
  webp "$OUT/tide-$side.png" "render-math-$side" 88 crop=1000:180:1064:256
done
for f in "$OUT"/theme-*.png; do
  webp "$f" "$(basename "$f" .png)" 84 scale=1600:-1:flags=lanczos
done

# tour.sh starts recording one second before the first step.
end=$(awk '$2 == "end" { print $1 }' "$OUT/tour.txt")
webp "$OUT/ingest-dark.png" tour-poster 82
webp "$OUT/ingest-dark.png" tour-poster-1x 86 scale=1280:-1:flags=lanczos
cut=(-ss 1 -t "$end" -i "$OUT/tour.mkv" -an -pix_fmt yuv420p)
ffmpeg -y -loglevel error "${cut[@]}" -vf scale=1920:-2:flags=lanczos -c:v libsvtav1 -preset 5 -crf 36 -g 90 "$A/tour.webm" &
ffmpeg -y -loglevel error "${cut[@]}" -vf scale=1600:-2:flags=lanczos -c:v libx264 -preset slow -crf 24 -g 90 -movflags +faststart "$A/tour.mp4" &
wait
