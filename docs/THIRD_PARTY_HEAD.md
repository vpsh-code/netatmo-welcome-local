# Third-party software, credits and licences

Welcome Local is built on the work of others. This file names them, states their licences and shows where their source is. The original files of this project are available under **either the MIT licence or the Apache License 2.0, at your option** (see `LICENSE`, `LICENSE-MIT`, `LICENSE-APACHE`). Third-party components keep their own licences, listed below.

This project is unofficial. Netatmo and Welcome are trademarks of Netatmo; Apple and HomeKit are trademarks of Apple Inc. They are named only to say which products this works with. There is no affiliation or endorsement.

## Components in the application image

| Component | Version | Licence | Credit | Source |
|---|---|---|---|---|
| **go2rtc** (media server and HomeKit client) | 1.10.0, commit `e220416fd477324be6d4e85491b1b2903a8bf4ee`, with local patches | MIT | Copyright (c) 2022 Alexey Khit and contributors | https://github.com/AlexxIT/go2rtc |
| **FFmpeg** (audio and video processing) | 7.1.6, compact build | LGPL-2.1-or-later | Copyright (c) 2000-2026 the FFmpeg developers | https://ffmpeg.org/releases/ffmpeg-7.1.6.tar.xz (SHA-256 `d1406dea139dba8b99409d78222272fe25fe30cc5dad7e11c70874f45e4ed17f`) |
| **libopus** | 1.5.2 | BSD-3-Clause | The Xiph.Org Foundation, Broadcom and other contributors | https://opus-codec.org/ |
| **GNU C Library** (libc, libm, dynamic loader) | 2.41 (Debian 13) | LGPL-2.1-or-later | The GNU C Library contributors | https://sources.debian.org/src/glibc/ |
| **GCC runtime** (libgcc_s) | GCC 14 (Debian 13) | GPL-3.0-or-later with the GCC Runtime Library Exception | Free Software Foundation | https://sources.debian.org/src/gcc-14/ |
| **Mozilla CA certificate list** (via Debian ca-certificates) | Debian 13 | MPL-2.0 | Mozilla | https://sources.debian.org/src/ca-certificates/ |
| **Svelte** (compiled into the browser interface) | 5.x | MIT | Copyright (c) 2016-2026 Svelte Contributors | https://github.com/sveltejs/svelte |

### What we changed

- **DeepFilterNet** 0.5.7-pre and tract (both MIT OR Apache-2.0) are in the image as the enhanced-audio plugin; the model weights derive from DeepFilterNet3. Their notices are in `/licenses`. The experimental camera-noise filter (`audio/`) is Welcome Local's own code, under the project licence, and is not shipped.
- **go2rtc** carries small patches: Opus sample-rate matching for browsers, a `camera-led` subcommand, and HomeKit session fixes. The patches and the exact upstream commit are recorded in the private development repository and are available on request. A related upstream audio patch is go2rtc pull request #2550.
- **FFmpeg** is unmodified upstream source, built with the configure options below.

### FFmpeg (LGPL) and your rights

The FFmpeg in the image is a separate executable, built from the unmodified upstream source above without `--enable-gpl`, `--enable-version3` or `--enable-nonfree`, so it is licensed under the LGPL version 2.1 or later. You may replace it with your own build. The configure line used was:

```
--disable-debug --disable-doc --disable-autodetect --disable-everything --disable-ffplay --disable-ffprobe
--disable-shared --enable-static --enable-small --enable-network --enable-ffmpeg --enable-indev=lavfi
--enable-ladspa --enable-libopus --enable-swresample --enable-swscale
--enable-protocol='file,pipe,tcp,udp,rtp,http' --enable-demuxer='rtsp,rtp,sdp,wav,aac,mov,mpegts,hls,ogg'
--enable-muxer='rtsp,rtp,ogg,null,wav,mp4,mpegts,adts' --enable-parser='h264,hevc,opus,aac'
--enable-decoder='h264,hevc,opus,aac,pcm_s16le,pcm_alaw,pcm_mulaw,pcm_u8'
--enable-encoder='libopus,aac,pcm_s16le,pcm_alaw,pcm_mulaw,wrapped_avframe'
--enable-filter='ladspa,aresample,aformat,anull,anullsrc,sine,volume,highpass,alimiter,acompressor,abuffer,abuffersink,scale,fps'
```

The C library and GCC runtime are the unmodified Debian packages; their source is available from the addresses above.
