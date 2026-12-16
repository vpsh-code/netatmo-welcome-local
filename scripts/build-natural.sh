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
# The images carry glibc 2.41 and some newer libm functions (log10f, atan2f, hypotf) bind to symbol versions
# above what an older image or host has. Refuse a plugin that needs anything newer than 2.34.
if [[ $(uname -s) == Linux ]] && command -v objdump >/dev/null; then
    newest=$(objdump -T "$out" | grep -oE 'GLIBC_[0-9]+\.[0-9]+' | sort -uV | tail -1)
    if [[ -n $newest && $(printf '%s\nGLIBC_2.34\n' "$newest" | sort -V | tail -1) != GLIBC_2.34 ]]; then
        echo "error: $out needs $newest; allowed GLIBC_2.34 (use double math or a logf-based form)" >&2
        rm -f "$out"; exit 1
    fi
fi
