#!/usr/bin/env bash
# Build the camera-noise LADSPA filter for the machine running this script.
# usage: build-camnoise.sh OUTFILE   (libcamnoise.so on Linux, libcamnoise.dylib on macOS)
# No -ffast-math: it lets the compiler assume values that are not true of quiet audio.
set -euo pipefail
cd "$(dirname -- "$0")/.."
out=${1:?usage: build-camnoise.sh OUTFILE}
flags=(-O3 -fno-math-errno -fPIC -fvisibility=hidden -shared)
[[ $(uname -s) == Darwin ]] || flags+=(-s)
"${CC:-cc}" "${flags[@]}" audio/camnoise.c -o "$out" -lm
chmod 0755 "$out"
