#!/usr/bin/env bash
# Renders the home page film with Mografy and writes site/assets/film.webm and
# film.mp4. Needs Node 22 and ffmpeg with libsvtav1 and libx264. Takes about
# ten minutes. `render.sh dev` opens the film in the Mografy player instead.
set -euo pipefail
cd "$(dirname "$0")"
mkdir -p assets
cp ../../../src/assets/fonts/{Inter-Variable,Inter-Medium,Inter-SemiBold,Inter-Bold,lucide}.ttf \
  ../../../src/assets/fonts/{JetBrainsMono-Regular,LatinModernMath}.otf assets/
mografy() { npx --yes mografy@0.1.8 "$@"; }
if [[ ${1:-} == dev ]]; then mografy dev .; exit; fi
mografy export . --codec h264 -o master.mp4
bash encode.sh
