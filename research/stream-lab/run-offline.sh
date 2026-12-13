#!/bin/sh
set -eu
if [ "$#" -ne 1 ]; then
  echo "usage: $0 /path/to/disposable-go2rtc-checkout" >&2
  exit 2
fi
src=$(CDPATH= cd -- "$1" && pwd)
lab=$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)
tmp=$(mktemp -d "${TMPDIR:-/tmp}/stream-lab.XXXXXX")
trap 'rm -rf -- "$tmp"' EXIT HUP INT TERM
cp "$lab/go.mod.template" "$tmp/go.mod"
cp "$lab/relay.go" "$lab/relay_test.go" "$tmp/"
printf '\nreplace github.com/AlexxIT/go2rtc => %s\n' "$src" >> "$tmp/go.mod"
cd "$tmp"
GOPROXY=off go mod tidy
GOPROXY=off go test -count=1 -race -v ./...
