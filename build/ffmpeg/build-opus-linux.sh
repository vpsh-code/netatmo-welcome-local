#!/usr/bin/env bash
# Build the Opus encoder used by compact FFmpeg. Run on the target ABI.
set -euo pipefail
out=${1:?output directory required}
mkdir -p "$out"
out=$(cd "$out" && pwd)
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
cd "$work"
curl -fsSL --proto '=https' --proto-redir '=https' \
    https://downloads.xiph.org/releases/opus/opus-1.5.2.tar.gz -o opus.tar.gz
echo '65c1d2f78b9f2fb20082c38cbe47c951ad5839345876e46941612ee87f9a7ce1  opus.tar.gz' | sha256sum -c -
tar -xzf opus.tar.gz
cd opus-1.5.2
CFLAGS="-O2 -fno-math-errno -fstack-protector-strong -D_FORTIFY_SOURCE=2" \
    LDFLAGS="-Wl,-z,relro,-z,now" \
    ./configure --disable-static --disable-doc --disable-extra-programs
make -j4
strip --strip-unneeded -o "$out/libopus.so.0" .libs/libopus.so.0
install -m 0644 COPYING "$out/COPYING.opus"
