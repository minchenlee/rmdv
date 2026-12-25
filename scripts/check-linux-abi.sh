#!/usr/bin/env bash
# Fail when a Linux binary needs a newer glibc than the oldest system rmdv
# supports (Ubuntu 22.04, glibc 2.35). A binary built on a newer system starts
# there and nowhere older: v0.12.0 needed glibc 2.43 that way.
#
#   scripts/check-linux-abi.sh path/to/rmdv
set -euo pipefail

oldest=2.35
binary="${1:?usage: check-linux-abi.sh BINARY}"

# Weak symbols ("w") are optional: the program checks for them at run time.
symbols=$(objdump -T "$binary" | grep '\*UND\*' | grep -vE '^[0-9a-f]+ +w ')
needed=$(grep -oE 'GLIBC_[0-9.]+' <<<"$symbols" | sed 's/GLIBC_//' | sort -Vu | tail -1)
[ -n "$needed" ] || { echo "check-linux-abi: no glibc symbols in $binary" >&2; exit 1; }
if [ "$(printf '%s\n' "$needed" "$oldest" | sort -V | tail -1)" != "$oldest" ]; then
  echo "check-linux-abi: $binary needs glibc $needed; the limit is $oldest" >&2
  grep -F "GLIBC_$needed" <<<"$symbols" | awk '{ print "  " $NF }' >&2
  exit 1
fi
echo "check-linux-abi: $binary needs glibc $needed (limit $oldest)"
