#!/usr/bin/env bash
# Build the patched go2rtc from a clean upstream checkout.
#   scripts/build-go2rtc.sh GOOS GOARCH OUTFILE
# Needs git and Go (the Go version in versions.lock or newer). Network access to github.com.
set -euo pipefail
goos=${1:?GOOS} goarch=${2:?GOARCH} out=${3:?output file}
root=$(cd "$(dirname -- "$0")/.." && pwd)
commit=$(cat "$root/patches/go2rtc/upstream.commit")
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
git clone -q https://github.com/AlexxIT/go2rtc "$work/src"
git -C "$work/src" checkout -q "$commit"
for p in welcome-local welcome-local-compact welcome-local-opus-rate welcome-local-camera-led; do
  git -C "$work/src" apply "$root/patches/go2rtc/$p.patch"
done
ldflags='-s -w'
if [[ "$goos/$goarch" == linux/amd64 ]]; then
  git -C "$work/src" apply "$root/patches/go2rtc/welcome-framing.patch"
  ldflags+=' -funcalign=16'
fi
# golang.org/x/net 0.64.0 fixes GO-2026-7051 and GO-2026-7052 (upstream pins 0.63.0).
(cd "$work/src" && go get golang.org/x/net@v0.64.0 && go mod tidy)
(cd "$work/src" && CGO_ENABLED=0 GOOS=$goos GOARCH=$goarch go build -trimpath -buildvcs=false -ldflags="$ldflags" -o "$out" .)
echo "built $out ($goos/$goarch) from go2rtc $commit"
