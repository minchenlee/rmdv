#!/usr/bin/env bash
# Put pdfium.dll where the Windows installer and the tests take it from:
# target/packager/pdfium.dll (see `resources` in Cargo.toml).
#
#   scripts/stage-pdfium-windows.sh
#
# Fetches the release that the liteparse-pdfium-sys build script pins, because
# a build restored from a cargo cache skips that script and has no copy.
set -euo pipefail

cd "$(dirname "$0")/.."
sys=$(cargo metadata --format-version 1 --locked |
  jq -r '.packages[] | select(.name == "liteparse-pdfium-sys") | .manifest_path' | tr -d '\r')
build_script="$(dirname "${sys//\\//}")/build.rs"
tag=$(sed -n 's/^const PDFIUM_RELEASE_TAG: &str = "\(.*\)";\r\{0,1\}$/\1/p' "$build_script")
[ -n "$tag" ] || { echo "stage-pdfium-windows: no release tag in $build_script" >&2; exit 1; }

out=target/packager
mkdir -p "$out"
curl -fsSL --retry 3 -o "$out/pdfium.tgz" \
  "https://github.com/run-llama/pdfium-binaries/releases/download/${tag//\//%2F}/pdfium-win-x64.tgz"
tar -xzf "$out/pdfium.tgz" -C "$out" --strip-components=1 bin/pdfium.dll
rm "$out/pdfium.tgz"
[ -s "$out/pdfium.dll" ] || { echo "stage-pdfium-windows: no pdfium.dll in the archive" >&2; exit 1; }
echo "stage-pdfium-windows: $out/pdfium.dll from $tag"
