#!/bin/bash
# Input is a trusted, already patched go2rtc source tree as prepared by scripts/build-go2rtc.sh.
set -euo pipefail
lab=$(cd "$(dirname "$0")" && pwd)
src=$(realpath "${1:?pass a Welcome-patched go2rtc source tree}")
test -f "$src/pkg/h264/rtp.go"
tmp=$(mktemp -d)
trap 'rm -rf -- "$tmp"' EXIT
cd "$tmp"
cp -R "$src"/{pkg,internal,www,go.mod,go.sum,*.go} .
cp "$lab/welcome_test.go" pkg/h264/
export GOPROXY=off GOTOOLCHAIN=local CGO_ENABLED=0 GOMAXPROCS=2
build() {
  local name=$1
  shift
  go build -mod=readonly -trimpath -buildvcs=false -ldflags='-s -w' "$@" -o "$name" .
  wc -c "$name"
}
bench() {
  go test -mod=readonly "$@" ./pkg/h264 -bench Welcome -benchmem -count 3 -benchtime 250ms
}
build baseline
if go test -mod=readonly ./pkg/h264 -run '^TestWelcomeRetainedFrame$' >before.log 2>&1; then
  echo "Baseline already passed retention test, check source revision" >&2
  exit 1
fi
grep 'later access unit overwrote queued frame' before.log
bench -run '^(TestRTP|TestWelcomeFragmentParity)'
git apply --no-index "$lab/../../patches/go2rtc/welcome-framing.patch"
build fixed
bench
go build -mod=readonly -trimpath -buildvcs=false -ldflags='-s -w -funcalign=16' -o aligned .
wc -c aligned
bench -ldflags='-s -w -funcalign=16'
go test -mod=readonly -ldflags='-s -w -funcalign=16' ./pkg/srtp ./pkg/homekit ./pkg/core -run 'Test(Opus|Timekeeper|ConsumerStop|InvalidSession|SocketBinding|RepeatedSocket|DuplicateSession|ConcurrentSessions|ShortDatagrams)'
if [[ -n ${2:-} ]]; then
  [[ $2 = /* && ! -e $2 ]] || { echo "Use a fresh absolute output filename" >&2; exit 1; }
  cp aligned "$2"
fi
build noinline -gcflags=all=-l
bench -gcflags=all=-l
# Keep packet processing, crypto, Go runtime and dependencies at normal optimization.
flags=(-gcflags=encoding/json=-l -gcflags=encoding/xml=-l -gcflags=reflect=-l -gcflags=fmt=-l -gcflags=net/http=-l)
build selective "${flags[@]}"
bench "${flags[@]}"
