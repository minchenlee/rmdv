# Shared by shots.sh and tour.sh: one private rmdv on its own virtual display.
# Needs Xvfb, xdotool, ffmpeg, a software Vulkan driver (mesa-vulkan-drivers),
# and a CJK system font. RMDV points at the binary to photograph.
set -euo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
RMDV=${RMDV:-$here/../../target/release/rmdv}
WORK=${WORK:-$(mktemp -d)}
SCALE=${SCALE:-2}
# The app shows this path, so pick one that reads well in a picture.
vault=${VAULT_PARENT:-$WORK}/tidepool
export DISPLAY=${SITE_DISPLAY:-:97}
export XDG_CONFIG_HOME=$WORK/config XDG_CACHE_HOME=$WORK/cache XDG_DATA_HOME=$WORK/data RMDV_SOCKET=$WORK/rmdv.sock
export WINIT_X11_SCALE_FACTOR=$SCALE RMDV_OFFLINE=1
export LANG=C.UTF-8
unset WAYLAND_DISPLAY

start_display() {
  Xvfb "$DISPLAY" -screen 0 "$((1280 * SCALE))x$((800 * SCALE))x24" -nolisten tcp >/dev/null 2>&1 &
  xvfb=$!
  trap 'kill "${app:-}" "$xvfb" 2>/dev/null || true' EXIT
  sleep 1
}

# start_app THEME: a fresh profile, so every picture starts from the same state.
start_app() {
  [ -z "${app:-}" ] || { kill "$app"; wait "$app" 2>/dev/null || true; }
  rm -rf "$WORK/config" "$WORK/data" "$vault" "$RMDV_SOCKET"
  mkdir -p "$WORK/config/rmdv" "$WORK/cache" "$WORK/data" "$(dirname "$vault")"
  cp -r "$here/vault" "$vault"
  printf '{"theme":"%s"}' "$1" >"$WORK/config/rmdv/prefs.json"
  "$RMDV" "$vault" >"$WORK/app.log" 2>&1 &
  app=$!
  # Wait for the window: a command sent before it exists would open a second one.
  for _ in $(seq 60); do
    xdotool search --onlyvisible --name . >/dev/null 2>&1 && [ -S "$RMDV_SOCKET" ] && break
    sleep 0.25
  done
  "$RMDV" resize 1280 800 >/dev/null
  win=$(xdotool search --onlyvisible --name . | tail -1)
  xdotool windowmove "$win" 0 0 windowfocus "$win"
  xdotool mousemove "$((1280 * SCALE - 1))" "$((500 * SCALE))"
  sleep 1
}

r() { "$RMDV" "$@" >/dev/null; }
key() { xdotool key --clearmodifiers "$@"; }
# at X Y: click a point given in logical pixels, then park the pointer.
at() { xdotool mousemove "$(($1 * SCALE))" "$(($2 * SCALE))" click 1 mousemove "$((1280 * SCALE - 1))" "$((500 * SCALE))"; }
# shot FILE: what is on the screen, without the pointer.
shot() { ffmpeg -y -loglevel error -f x11grab -draw_mouse 0 -video_size "$((1280 * SCALE))x$((800 * SCALE))" -i "$DISPLAY" -frames:v 1 "$1"; }
