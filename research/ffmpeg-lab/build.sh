#!/bin/bash
# Keep the entire release feature set. Reuse the repository checksum and base.
set -euo pipefail
cd "$(dirname "$0")/../.."
work=$(mktemp -d)
trap 'podman unshare rm -rf -- "$work"' EXIT
cp "${1:?FFmpeg source archive}" "$work/ffmpeg.tar.xz"
out=$(realpath "${2:?fresh output directory}")
test -d "$out" && test ! -e "$out/ffmpeg" || exit 1
sed -e '/^curl /d' -e 's/make -j"$(nproc)"/make -j6/' build/ffmpeg/build-compact.sh > "$work/build.sh"
podman run --rm --pull=never -v "$work:/build:Z" -v "$out:/out:Z" "$(grep '^docker.io/library/debian@' base-images.lock)" sh /build/build.sh
