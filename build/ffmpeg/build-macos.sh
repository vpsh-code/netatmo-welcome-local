#!/bin/sh
# Build the compact FFmpeg for macOS: same source and options as build-compact.sh, including the
# LADSPA plugin loader (enhanced audio) and a statically linked libopus 1.5.2 (LGPL-compatible build).
#   build/ffmpeg/build-macos.sh OUTDIR
set -eu
out=${1:?output directory}
mkdir -p "$out"
work=$(mktemp -d)
cd "$work"
curl --fail --location --retry 3 -sS https://ffmpeg.org/releases/ffmpeg-7.1.6.tar.xz -o ffmpeg.tar.xz
echo "d1406dea139dba8b99409d78222272fe25fe30cc5dad7e11c70874f45e4ed17f  ffmpeg.tar.xz" | shasum -a 256 -c -
tar -xf ffmpeg.tar.xz
# libopus, static
curl --fail --location --retry 3 -sS https://downloads.xiph.org/releases/opus/opus-1.5.2.tar.gz -o opus.tar.gz
echo "65c1d2f78b9f2fb20082c38cbe47c951ad5839345876e46941612ee87f9a7ce1  opus.tar.gz" | shasum -a 256 -c -
tar -xf opus.tar.gz
(cd opus-1.5.2 && ./configure --prefix="$work/deps" --disable-shared --enable-static --disable-doc --disable-extra-programs >/dev/null && make -j"$(sysctl -n hw.ncpu)" >/dev/null && make install >/dev/null)
# LADSPA header (the plugin API definition)
curl --fail --location --retry 3 -sS https://deb.debian.org/debian/pool/main/l/ladspa-sdk/ladspa-sdk_1.17.orig.tar.gz -o ladspa.tar.gz
echo "d9d596171d93f9c226fcdb7e27c6f917422ac487efe2c05e0a18094df4268061  ladspa.tar.gz" | shasum -a 256 -c -
mkdir -p "$work/deps/include" && tar -xzf ladspa.tar.gz -C "$work" ladspa_sdk_1.17/src/ladspa.h && cp "$work/ladspa_sdk_1.17/src/ladspa.h" "$work/deps/include/"
test -f "$work/deps/include/ladspa.h"
command -v pkg-config >/dev/null || { echo "pkg-config is required" >&2; exit 1; }
export PKG_CONFIG_PATH="$work/deps/lib/pkgconfig"
cd ffmpeg-7.1.6
./configure --prefix="$out" --disable-debug --disable-doc --disable-autodetect --disable-everything \
  --extra-cflags="-I$work/deps/include" --extra-ldflags="-L$work/deps/lib" \
  --disable-ffplay --disable-ffprobe --disable-shared --enable-static --enable-small --enable-network \
  --enable-ffmpeg --enable-indev=lavfi --enable-ladspa --enable-libopus --enable-swresample --enable-swscale \
  --enable-protocol='file,fd,pipe,tcp,udp,rtp' \
  --enable-demuxer='rtsp,rtp,sdp,wav,mov,h264' \
  --enable-muxer='rtsp,rtp,null,wav,mjpeg,mpegts,adts' \
  --enable-parser='h264,opus' \
  --enable-bsf='extract_extradata' \
  --enable-decoder='aac,h264,opus,pcm_s16le' \
  --enable-encoder='aac,libopus,mjpeg,pcm_s16le,wrapped_avframe' \
  --enable-filter='ladspa,aresample,aformat,anull,anullsrc,sine,volume,highpass,alimiter,acompressor,abuffer,abuffersink,buffer,buffersink,format,null,scale,fps'
make -j"$(sysctl -n hw.ncpu)" >/dev/null
strip -x ffmpeg
codesign --force -s - ffmpeg  # stripping invalidates the signature that Apple Silicon requires
cp ffmpeg "$out/ffmpeg"
cp COPYING.LGPLv2.1 "$out/"
cp ffbuild/config.log "$out/config.log"
./ffmpeg -hide_banner -L | head -3
echo BUILD_DONE
