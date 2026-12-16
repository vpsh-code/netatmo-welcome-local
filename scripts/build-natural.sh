#!/usr/bin/env bash
# Build the Natural camera self-noise LADSPA plugin for the machine running this script.
# usage: build-natural.sh OUTFILE   (libnatural.so on Linux, libnatural.dylib on macOS)
# No -ffast-math: it lets the compiler assume values that are not true of quiet audio.
set -euo pipefail
cd "$(dirname -- "$0")/.."
out=${1:?usage: build-natural.sh OUTFILE}
flags=(-O3 -fno-math-errno -fPIC -fvisibility=hidden -shared)
[[ $(uname -s) == Darwin ]] || flags+=(-s)
"${CC:-cc}" "${flags[@]}" -Wall -Wextra audio/natural.c -o "$out" -lm -lpthread -ldl
chmod 0755 "$out"
