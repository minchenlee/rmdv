#!/usr/bin/env bash
# Side-by-side benchmark of rmdv and ArcMD on macOS. See README.md.
#
#   ./run.sh setup     build the probe, write fixtures, first launch of each app
#   ./run.sh measure   startup, memory and scrolling (unattended, ~10 min)
#   ./run.sh typing    typing latency (asks you to place the caret each run)
#   ./run.sh report    summary table from results.jsonl
set -euo pipefail

HERE="$(cd "$(dirname "$0")" && pwd)"
WORK="${WORK:-$HOME/rmdv-bench}"
RMDV_APP="${RMDV_APP:-/Applications/rmdv.app}"
ARCMD_APP="${ARCMD_APP:-/Applications/ArcMD.app}"
RUNS="${RUNS:-5}"
TYPE_RUNS="${TYPE_RUNS:-3}"
KEYS="${KEYS:-100}"
SIZES="${SIZES:-10k 100k 1m}"
OUT="$WORK/results.jsonl"
PROBE="$WORK/mdbench"

# Each app gets isolated state so your own rmdv instance and ArcMD spaces are
# never touched: rmdv's IPC socket and ArcMD's settings/spaces live in $WORK.
RMDV_ENV=(--env "RMDV_SOCKET=$WORK/rmdv.sock")
ARCMD_ENV=(--env "ARCMD_HOME=$WORK/arcmd-home")

mkdir -p "$WORK/docs"

build() {
  if [[ ! -x "$PROBE" || "$HERE/mdbench.swift" -nt "$PROBE" ]]; then
    echo "• building probe"
    swiftc -O -parse-as-library -swift-version 5 "$HERE/mdbench.swift" -o "$PROBE"
  fi
  [[ -f "$WORK/fixtures/doc-1m.md" ]] || python3 -I "$HERE/gen_fixtures.py" "$WORK/fixtures"
}

# fresh copy per run, so autosave or edits never leak into the next run
doc() { local d="$WORK/docs/$1-$2"; mkdir -p "$d"; cp "$WORK/fixtures/doc-$3.md" "$d/doc-$3.md"; echo "$d/doc-$3.md"; }

one() { # label app size run extra...
  local label=$1 app=$2 size=$3 run=$4; shift 4
  local env=("${RMDV_ENV[@]}"); [[ $label == arcmd ]] && env=("${ARCMD_ENV[@]}")
  echo "• $label  doc-$size  run $run"
  "$PROBE" run --app "$app" --label "$label" --file "$(doc "$label" "$run" "$size")" \
    "${env[@]}" --out "${DEST:-$OUT}" "$@" >/dev/null
  sleep 2
}

case "${1:-}" in
  setup)
    for a in "$RMDV_APP" "$ARCMD_APP"; do [[ -d $a ]] || { echo "missing $a (set RMDV_APP / ARCMD_APP)"; exit 1; }; done
    build
    "$PROBE" check || { echo "Grant the permissions, restart the terminal, rerun setup."; exit 1; }
    echo
    echo "Both apps will open once with the 100k document in their isolated state."
    echo "In each: dismiss any welcome/onboarding, pick the LIGHT theme, then quit (⌘Q)."
    read -rp "Press Enter to open rmdv… "
    open -W -n -a "$RMDV_APP" --env "RMDV_SOCKET=$WORK/rmdv.sock" "$(doc setup rmdv 100k)"
    read -rp "Press Enter to open ArcMD… "
    open -W -n -a "$ARCMD_APP" --env "ARCMD_HOME=$WORK/arcmd-home" "$(doc setup arcmd 100k)"
    echo "Setup done. Next: ./run.sh measure"
    ;;
  measure)
    build
    echo "Hands off the Mac until this finishes (it moves the pointer and scrolls)."
    for size in $SIZES; do
      # one untimed warm-up launch each, then alternate which app goes first
      DEST="$WORK/warmup.jsonl" one rmdv "$RMDV_APP" "$size" 0 --scroll-secs 0
      DEST="$WORK/warmup.jsonl" one arcmd "$ARCMD_APP" "$size" 0 --scroll-secs 0
      for ((r = 1; r <= RUNS; r++)); do
        if ((r % 2)); then
          one rmdv "$RMDV_APP" "$size" "$r"; one arcmd "$ARCMD_APP" "$size" "$r"
        else
          one arcmd "$ARCMD_APP" "$size" "$r"; one rmdv "$RMDV_APP" "$size" "$r"
        fi
      done
    done
    python3 -I "$HERE/summarize.py" "$OUT"
    ;;
  typing)
    build
    for ((r = 1; r <= TYPE_RUNS; r++)); do
      one rmdv "$RMDV_APP" 100k "t$r" --scroll-secs 0 --type "$KEYS"
      one arcmd "$ARCMD_APP" 100k "t$r" --scroll-secs 0 --type "$KEYS"
    done
    python3 -I "$HERE/summarize.py" "$OUT"
    ;;
  report)
    python3 -I "$HERE/summarize.py" "$OUT"
    ;;
  *)
    sed -n '2,8p' "$0"; exit 2 ;;
esac
