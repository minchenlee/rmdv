#!/bin/sh
# Install or update rmdv on macOS or Linux:
#
#   curl -fsSL https://raw.githubusercontent.com/minchenlee/rmdv/main/scripts/install.sh | sh
#
# Options (after `sh -s --` when piped):
#   --version X.Y.Z   install that release instead of the latest
#   --uninstall       remove what this script installed; notes and settings stay
#
# Everything goes under your own account, without sudo. The download is
# checked against the release's SHA256SUMS before anything is replaced.
set -eu

REPO="https://github.com/minchenlee/rmdv"
TMP=""

say() { printf '%s\n' "$*"; }
fail() {
  printf 'rmdv install: %s\n' "$*" >&2
  exit 1
}
cleanup() { if [ -n "$TMP" ]; then rm -rf "$TMP"; fi; }

fetch() { curl -fsSL --retry 3 --connect-timeout 15 -o "$2" "$1" || fail "could not download $1"; }

latest_version() {
  # The "latest" page redirects to the newest tag; no API, no rate limit.
  url=$(curl -fsSLI --retry 3 --connect-timeout 15 -o /dev/null -w '%{url_effective}' "$REPO/releases/latest") ||
    fail "could not reach $REPO"
  case "$url" in
    */tag/v*) printf '%s' "${url##*/tag/v}" ;;
    *) fail "could not read the latest version from $url" ;;
  esac
}

sha256_of() {
  if command -v sha256sum >/dev/null 2>&1; then
    sha256sum "$1" | cut -d' ' -f1
  else
    shasum -a 256 "$1" | cut -d' ' -f1
  fi
}

# download NAME: put the release file NAME in $TMP, verified.
download() {
  fetch "$REPO/releases/download/v$VERSION/SHA256SUMS" "$TMP/SHA256SUMS"
  want=$(awk -v n="$1" '$2 == n { print $1 }' "$TMP/SHA256SUMS")
  [ -n "$want" ] || fail "release v$VERSION has no $1"
  say "Downloading rmdv $VERSION"
  fetch "$REPO/releases/download/v$VERSION/$1" "$TMP/$1"
  got=$(sha256_of "$TMP/$1")
  [ "$got" = "$want" ] || fail "checksum mismatch for $1; nothing was changed"
}

# link_cli TARGET DIR: point DIR/rmdv at TARGET, unless something that is
# not a link (another program) has that name.
link_cli() {
  if [ -e "$2/rmdv" ] && [ ! -L "$2/rmdv" ]; then
    say "Left $2/rmdv alone: it is not a link this script made."
    return 0
  fi
  mkdir -p "$2"
  ln -sfn "$1" "$2/rmdv"
  case ":$PATH:" in
    *":$2:"*) say "Command: rmdv" ;;
    *) say "Command: $2/rmdv (add $2 to your PATH to type just rmdv)" ;;
  esac
}

# unlink_cli DIR PREFIX: remove DIR/rmdv when it points under PREFIX.
unlink_cli() {
  if [ -L "$1/rmdv" ]; then
    case "$(readlink "$1/rmdv")" in
      "$2"*) rm -f "$1/rmdv" ;;
    esac
  fi
}

mac_apps_dir() {
  if [ -d /Applications/rmdv.app ] || [ -w /Applications ]; then
    printf '/Applications'
  else
    printf '%s/Applications' "$HOME"
  fi
}

install_macos() {
  case "$(uname -m)" in
    arm64) arch=aarch64 ;;
    x86_64)
      arch=x86_64
      # A shell under Rosetta reports x86_64 on Apple silicon.
      if [ "$(sysctl -n sysctl.proc_translated 2>/dev/null || true)" = 1 ]; then arch=aarch64; fi
      ;;
    *) fail "no macOS build for $(uname -m)" ;;
  esac
  name="rmdv_v${VERSION}_${arch}.app.tar.gz"
  download "$name"
  tar -xzf "$TMP/$name" -C "$TMP"
  codesign --verify --deep --strict "$TMP/rmdv.app" || fail "the app's signature is not valid; nothing was changed"

  dir=$(mac_apps_dir)
  app="$dir/rmdv.app"
  old="$dir/rmdv.app.old"
  mkdir -p "$dir"
  rm -rf "$old"
  if [ -d "$app" ]; then
    mv "$app" "$old" || fail "could not replace $app"
  fi
  if ! ditto "$TMP/rmdv.app" "$app"; then
    rm -rf "$app"
    if [ -d "$old" ]; then mv "$old" "$app"; fi
    fail "could not copy to $dir; the previous version was kept"
  fi
  rm -rf "$old"
  say "Installed $app"

  bin=/usr/local/bin
  [ -w "$bin" ] || bin="$HOME/.local/bin"
  link_cli "$app/Contents/MacOS/rmdv" "$bin"
  if pgrep -xq rmdv; then say "rmdv is running; quit and reopen it to use the new version."; fi
}

uninstall_macos() {
  for dir in /Applications "$HOME/Applications"; do
    for bin in /usr/local/bin "$HOME/.local/bin"; do unlink_cli "$bin" "$dir/rmdv.app/"; done
    if [ -d "$dir/rmdv.app" ]; then
      rm -rf "$dir/rmdv.app"
      say "Removed $dir/rmdv.app"
    fi
  done
}

linux_paths() {
  data="${XDG_DATA_HOME:-$HOME/.local/share}"
  home_dir="$data/rmdv-app"
  image="$home_dir/rmdv.AppImage"
  desktop="$data/applications/rmdv.desktop"
  icon="$data/icons/hicolor/512x512/apps/rmdv.png"
}

install_linux() {
  [ "$(uname -m)" = x86_64 ] || fail "no Linux build for $(uname -m); build it with: cargo build --release"
  name="rmdv-v${VERSION}-x86_64.AppImage"
  download "$name"
  chmod +x "$TMP/$name"

  linux_paths
  mkdir -p "$home_dir" "${desktop%/*}" "${icon%/*}"
  # Copied beside the old image first, so the swap itself cannot stop halfway.
  cp "$TMP/$name" "$image.new"
  mv -f "$image.new" "$image"
  say "Installed $image"

  # The icon is worth having, not worth failing for.
  if (cd "$TMP" && "./$name" --appimage-extract rmdv.png >/dev/null 2>&1); then
    cp "$TMP/squashfs-root/rmdv.png" "$icon"
  fi
  cat >"$desktop" <<DESKTOP
[Desktop Entry]
Type=Application
Name=rmdv
Comment=Markdown viewer and editor
Exec="$image" %f
Icon=rmdv
Categories=Utility;Viewer;TextEditor;
MimeType=text/markdown;text/x-markdown;
StartupNotify=true
DESKTOP
  if command -v update-desktop-database >/dev/null 2>&1; then
    update-desktop-database "${desktop%/*}" >/dev/null 2>&1 || true
  fi
  link_cli "$image" "$HOME/.local/bin"
  if ! why=$("$image" --help 2>&1); then
    case "$why" in
      *GLIBC*) say "rmdv $VERSION does not start here: it needs a newer Linux system (glibc)." ;;
      *fuse* | *FUSE*)
        say "rmdv needs FUSE 2 to start. On Debian or Ubuntu:"
        say "  sudo apt install libfuse2t64 || sudo apt install libfuse2"
        ;;
      *) say "rmdv did not start: $why" ;;
    esac
    exit 1
  fi
}

uninstall_linux() {
  linux_paths
  unlink_cli "$HOME/.local/bin" "$home_dir/"
  rm -f "$image" "$desktop" "$icon"
  rmdir "$home_dir" 2>/dev/null || true
  say "Removed rmdv"
}

main() {
  VERSION=""
  action=install
  while [ $# -gt 0 ]; do
    case "$1" in
      --version)
        [ $# -ge 2 ] || fail "--version needs a number, such as 0.12.0"
        VERSION="${2#v}"
        shift
        ;;
      --uninstall) action=uninstall ;;
      *) fail "unknown option $1" ;;
    esac
    shift
  done
  case "$(uname -s)" in
    Darwin) os=macos ;;
    Linux) os=linux ;;
    *) fail "this script covers macOS and Linux; other builds: $REPO/releases" ;;
  esac
  if [ "$action" = install ]; then
    command -v curl >/dev/null 2>&1 || fail "curl is required"
    [ -n "$VERSION" ] || VERSION=$(latest_version)
    TMP=$(mktemp -d)
    trap cleanup EXIT
    trap 'exit 1' HUP INT TERM
  fi
  "${action}_$os"
}

# The last line, so a download cut short runs nothing.
main "$@"
