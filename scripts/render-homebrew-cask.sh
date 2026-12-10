#!/usr/bin/env bash
# Render the Homebrew cask for one rmdv release from its SHA256SUMS.
#
#   scripts/render-homebrew-cask.sh 0.12.0 path/to/SHA256SUMS > rmdv.rb
#
# With no SHA256SUMS path the file is downloaded from the GitHub release.
set -euo pipefail

version="${1:?usage: render-homebrew-cask.sh VERSION [SHA256SUMS]}"
version="${version#v}"
sums="${2:-}"
if [ -z "$sums" ]; then
  sums="$(mktemp)"
  trap 'rm -f "$sums"' EXIT
  curl -fsSL "https://github.com/minchenlee/rmdv/releases/download/v${version}/SHA256SUMS" -o "$sums"
fi

sha_for() {
  local name="$1" sha
  sha="$(awk -v n="$name" '$2 == n { print $1 }' "$sums")"
  if [ -z "$sha" ]; then
    echo "render-homebrew-cask: no checksum for $name in SHA256SUMS" >&2
    exit 1
  fi
  printf '%s' "$sha"
}

arm="$(sha_for "rmdv_v${version}_aarch64.dmg")"
intel="$(sha_for "rmdv_v${version}_x86_64.dmg")"

sed -e "s/@VERSION@/${version}/" \
    -e "s/@SHA_ARM@/${arm}/" \
    -e "s/@SHA_INTEL@/${intel}/" \
    "$(dirname "$0")/../packaging/homebrew/rmdv.rb.in"
