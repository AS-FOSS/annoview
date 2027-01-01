#!/usr/bin/env bash
# Opens every sample in a headless sway session and fails if one does not load.
# usage: formats.sh <annoview binary> <sample folder>   (needs sway on PATH)
set -u
bin=$1
samples=$2
work=$(mktemp -d) || exit 2
export HOME=$work XDG_CONFIG_HOME=$work/config XDG_RUNTIME_DIR=$work/run
export WLR_BACKENDS=headless WLR_LIBINPUT_NO_DEVICES=1 WLR_RENDERER=pixman GSK_RENDERER=cairo
export DBUS_SESSION_BUS_ADDRESS=disabled: NO_AT_BRIDGE=1
unset DISPLAY WAYLAND_DISPLAY SWAYSOCK
mkdir -m 700 "$XDG_RUNTIME_DIR"
: > "$work/sway.cfg"
sway -c "$work/sway.cfg" > "$work/sway.log" 2>&1 &
sway_pid=$!
trap 'kill "$sway_pid" 2>/dev/null; wait "$sway_pid" 2>/dev/null; [ -n "$work" ] && rm -rf -- "$work"' EXIT
socket=
for _ in $(seq 100); do
  for s in "$XDG_RUNTIME_DIR"/wayland-*; do
    [ -S "$s" ] && socket=${s##*/}
  done
  [ -n "$socket" ] && break
  sleep 0.1
done
if [ -z "$socket" ]; then
  cat "$work/sway.log" >&2
  echo "formats: sway did not start" >&2
  exit 2
fi
export WAYLAND_DISPLAY=$socket

# ANNOVIEW_TIMING=1 prints a number after the first painted frame and exits.
opened() { grep -qE '^[0-9]+\.[0-9]+$' <<< "$1"; }

total=0
failed=0
for f in "$samples"/*; do
  for mode in path stdin; do
    total=$((total + 1))
    if [ "$mode" = path ]; then
      out=$(ANNOVIEW_TIMING=1 timeout 60 "$bin" "$f" 2>&1)
    else
      out=$(ANNOVIEW_TIMING=1 timeout 60 "$bin" - < "$f" 2>&1)
    fi
    if opened "$out"; then
      echo "ok   $mode ${f##*/}"
    else
      failed=$((failed + 1))
      echo "FAIL $mode ${f##*/}: $out"
    fi
  done
done
echo "formats: $failed of $total failed"
[ "$total" -gt 0 ] && [ "$failed" -eq 0 ]
