#!/bin/sh
set -eu
export DEBIAN_FRONTEND=noninteractive
apt-get update -qq
apt-get install -y -qq --no-install-recommends build-essential pkg-config nasm curl ca-certificates xz-utils libopus-dev ladspa-sdk >/dev/null
cd /build
curl --fail --location --retry 3 -sS https://ffmpeg.org/releases/ffmpeg-7.1.6.tar.xz -o ffmpeg.tar.xz
echo "d1406dea139dba8b99409d78222272fe25fe30cc5dad7e11c70874f45e4ed17f  ffmpeg.tar.xz" | sha256sum -c -
sha256sum ffmpeg.tar.xz | tee /out/source.sha256
tar -xf ffmpeg.tar.xz
cd ffmpeg-7.1.6
./configure --prefix=/out --disable-debug --disable-doc --disable-autodetect --disable-everything \
  --disable-ffplay --disable-ffprobe --disable-shared --enable-static --enable-small --enable-lto=auto \
  --extra-cflags="-ffunction-sections -fdata-sections -fstack-protector-strong" \
  --extra-ldflags="-Wl,--gc-sections,-z,relro,-z,now" --enable-network \
  --enable-ffmpeg --enable-indev=lavfi --enable-ladspa --enable-libopus --enable-swresample --enable-swscale \
  --enable-protocol='file,fd,pipe,tcp,udp,rtp' \
  --enable-demuxer='rtsp,rtp,sdp,wav,mov,h264' \
  --enable-muxer='rtsp,rtp,null,wav,mjpeg,mpegts,adts' \
  --enable-parser='h264,opus' \
  --enable-bsf='extract_extradata' \
  --enable-decoder='aac,h264,opus,pcm_s16le' \
  --enable-encoder='aac,libopus,mjpeg,pcm_s16le,wrapped_avframe' \
  --enable-filter='ladspa,aresample,aformat,anull,anullsrc,sine,volume,highpass,alimiter,acompressor,abuffer,abuffersink,buffer,buffersink,format,null,scale,fps'
make -j"$(nproc)" >/dev/null
strip --strip-unneeded ffmpeg
cp ffmpeg /out/ffmpeg
cp ffbuild/config.log /out/config.log
cp COPYING.LGPLv2.1 /out/
ls -l /out/ffmpeg
echo BUILD_DONE
