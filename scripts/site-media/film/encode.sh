#!/usr/bin/env bash
# renders/master.mp4 -> the two files of the home page. If the size or the
# frame rate changes, update the `codecs` of both <source> elements.
set -euo pipefail
cd "$(dirname "$0")"
A=$(cd ../../../site/assets && pwd)
in=(-y -loglevel error -i renders/master.mp4 -an -pix_fmt yuv420p)
ffmpeg "${in[@]}" -c:v libsvtav1 -preset 7 -crf 46 -g 120 "$A/film.webm" &
webm=$!
ffmpeg "${in[@]}" -vf scale=1600:-2:flags=lanczos -c:v libx264 -preset slow -tune animation -crf 29 -g 120 -movflags +faststart "$A/film.mp4"
wait "$webm"
