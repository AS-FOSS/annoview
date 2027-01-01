#!/usr/bin/env bash
# Measures drawing latency, view changes, undo, save, image switching and memory in a headless
# sway session. Needs sway, magick and a binary built with `--features selftest`.
# usage: bench.sh <annoview binary> [cases...]   cases: small mp12 mp48 tall (default: all)
# build: cargo build --release --features selftest. It is too slow for CI, so it is run by hand.
# FORMAT=jpg uses JPEG input. WLR_RENDERER=gles2 measures with the GPU. KEEP=dir keeps the images.
set -u
[ $# -ge 1 ] || { echo "usage: bench.sh <annoview binary> [cases...]" >&2; exit 2; }
bin=$(realpath -- "$1")
shift
cases=("$@")
[ ${#cases[@]} -gt 0 ] || cases=(small mp12 mp48 tall)
format=${FORMAT:-png}
work=$(mktemp -d) || exit 2
images=${KEEP:-$work/images}
export HOME=$work XDG_CONFIG_HOME=$work/config XDG_RUNTIME_DIR=$work/run XDG_PICTURES_DIR=$work/pics
export WLR_BACKENDS=headless WLR_LIBINPUT_NO_DEVICES=1 WLR_RENDERER=${WLR_RENDERER:-pixman}
export DBUS_SESSION_BUS_ADDRESS=disabled: NO_AT_BRIDGE=1
unset DISPLAY WAYLAND_DISPLAY SWAYSOCK
mkdir -m 700 "$XDG_RUNTIME_DIR"
mkdir -p "$images" "$XDG_PICTURES_DIR"
printf 'output HEADLESS-1 resolution 1600x1000 scale 1\n' > "$work/sway.cfg"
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
  echo "bench: sway did not start" >&2
  exit 2
fi
export WAYLAND_DISPLAY=$socket

size_of() {
  case $1 in
    small) echo 880x500 ;;
    mp12) echo 4000x3000 ;;
    mp48) echo 8000x6000 ;;
    tall) echo 3000x20000 ;;
    *) echo "bench: unknown case $1" >&2; return 1 ;;
  esac
}

# A soft photo-like background with some hard edges.
make_image() {
  local size=$1 out=$2
  [ -s "$out" ] && return
  magick -seed 7 -size 400x300 plasma:white-gray60 -resize "$size!" -fill '#3584e4' \
    -draw 'rectangle 40,40 300,90' -draw 'rectangle 60,200 700,215' -depth 8 "$out"
}

# A shaky stroke of n events in widget px, about 5 px apart.
stroke() {
  awk -v n="$1" 'BEGIN {
    for (i = 0; i < n; i++) {
      s = i * 5; row = int(s / 500); t = s % 500; if (row % 2) t = 500 - t
      x = 550 + t + 2 * sin(i * 2.1)
      y = 250 + (row % 20) * 22 + 6 * sin(s / 14) + 2 * sin(i * 1.3)
      printf " %.1f,%.1f", x, y
    }
  }'
}

run() {
  local script=$1 image=$2
  ANNOVIEW_SCRIPT=$script timeout 600 "$bin" "$image" 2>&1 | grep -a '^bench:' | sed 's/^bench: //'
}

for c in "${cases[@]}"; do
  size=$(size_of "$c") || exit 2
  dir=$images/$c-$format
  mkdir -p "$dir"
  make_image "$size" "$dir/a.$format"
  cp "$dir/a.$format" "$dir/b.$format"
  echo "== $c $size $format $(du -h "$dir/a.$format" | cut -f1)"
  for _ in 1 2 3; do
    echo "open_ms $(ANNOVIEW_TIMING=1 timeout 120 "$bin" "$dir/a.$format" 2>/dev/null | tail -1)"
  done
  cp "$dir/a.$format" "$work/edit.$format"
  {
    echo 'wait 500'
    echo 'mem opened'
    for z in 'fit 0' 'x1 1' 'x4 4'; do
      echo "pan pan_$z 30"
    done
    echo 'zoom zoom_sweep 0.2 4 30'
    echo 'pan back 0 2'
    echo 'tool pen'
    echo 'size pen 3'
    echo 'size smooth 60'
    echo "play fit_short 125$(stroke 100)"
    echo "play fit_long 125$(stroke 1200)"
    echo 'pan zoomed 4 2'
    echo "play x4_short 125$(stroke 100)"
    echo 'mem drawn'
    echo 'op undo undo'
    echo 'op redo redo'
    echo 'savetime save'
    echo 'mem saved'
    echo 'quit'
  } > "$work/draw.txt"
  run "$work/draw.txt" "$work/edit.$format"
  printf 'wait 500\nop next next\nop prev prev\nmem switched\nquit\n' > "$work/nav.txt"
  run "$work/nav.txt" "$dir/a.$format"
  [ -n "$work" ] && rm -f -- "$work/edit.$format" "$work"/pics/*
done
