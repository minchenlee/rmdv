#!/usr/bin/env bash
# Render the winget manifest for one rmdv release from its SHA256SUMS.
#
#   scripts/render-winget-manifest.sh 0.14.0 OUT_DIR [path/to/SHA256SUMS]
#
# Writes OUT_DIR/manifests/m/minchenlee/rmdv/VERSION/*.yaml, the path used in
# microsoft/winget-pkgs. With no SHA256SUMS path the file is downloaded from
# the GitHub release.
set -euo pipefail

usage="usage: render-winget-manifest.sh VERSION OUT_DIR [SHA256SUMS]"
version="${1:?$usage}"
version="${version#v}"
out="${2:?$usage}/manifests/m/minchenlee/rmdv/${version}"
sums="${3:-}"
if [ -z "$sums" ]; then
  sums="$(mktemp)"
  trap 'rm -f "$sums"' EXIT
  curl -fsSL "https://github.com/minchenlee/rmdv/releases/download/v${version}/SHA256SUMS" -o "$sums"
fi

name="rmdv_${version}_x64-setup.exe"
sha="$(awk -v n="$name" '$2 == n { print toupper($1) }' "$sums")"
if [ -z "$sha" ]; then
  echo "render-winget-manifest: no checksum for $name in SHA256SUMS" >&2
  exit 1
fi

mkdir -p "$out"
for template in "$(dirname "$0")"/../packaging/winget/*.yaml.in; do
  file="$(basename "$template" .in)"
  sed -e "s/@VERSION@/${version}/g" -e "s/@SHA256@/${sha}/g" "$template" > "$out/$file"
done
echo "$out"
