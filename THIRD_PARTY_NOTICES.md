# Third-party software, credits and licences

Welcome Local is built on the work of others. This file names them, states their licences and shows where their source is. The original files of this project are available under **either the MIT licence or the Apache License 2.0, at your option** (see `LICENSE`, `LICENSE-MIT`, `LICENSE-APACHE`). Third-party components keep their own licences, listed below.

This project is unofficial. Netatmo and Welcome are trademarks of Netatmo; Apple and HomeKit are trademarks of Apple Inc. They are named only to say which products this works with. There is no affiliation or endorsement.

## Components in the application image

| Component | Version | Licence | Credit | Source |
|---|---|---|---|---|
| **go2rtc** (media server and HomeKit client) | 1.10.0, commit `e220416fd477324be6d4e85491b1b2903a8bf4ee`, with local patches | MIT | Copyright (c) 2022 Alexey Khit and contributors | https://github.com/AlexxIT/go2rtc |
| **FFmpeg** (audio and video processing) | 7.1.6, compact build | LGPL-2.1-or-later | Copyright (c) 2000-2026 the FFmpeg developers | https://ffmpeg.org/releases/ffmpeg-7.1.6.tar.xz (SHA-256 `d1406dea139dba8b99409d78222272fe25fe30cc5dad7e11c70874f45e4ed17f`) |
| **DeepFilterNet** (noise suppression plugin and model weights) | 0.5.7-pre, commit `7b14b895fe7fc42cab72b4a4c1e49c982bd6404b`, with a small local patch | MIT OR Apache-2.0 (code and model weights, per the upstream README) | Copyright (c) 2021 Hendrik Schröter | https://github.com/Rikorose/DeepFilterNet |
| **tract** (neural-network inference used inside the DeepFilterNet plugin) | with a local override of `tract-linalg` | MIT OR Apache-2.0 | Sonos, Inc. and contributors | https://github.com/sonos/tract |
| **libopus** | 1.5.2 | BSD-3-Clause | The Xiph.Org Foundation, Broadcom and other contributors | https://opus-codec.org/ |
| **GNU C Library** (libc, libm, dynamic loader) | 2.41 (Debian 13) | LGPL-2.1-or-later | The GNU C Library contributors | https://sources.debian.org/src/glibc/ |
| **GCC runtime** (libgcc_s) | GCC 14 (Debian 13) | GPL-3.0-or-later with the GCC Runtime Library Exception | Free Software Foundation | https://sources.debian.org/src/gcc-14/ |
| **Mozilla CA certificate list** (via Debian ca-certificates) | Debian 13 | MPL-2.0 | Mozilla | https://sources.debian.org/src/ca-certificates/ |
| **Svelte** (compiled into the browser interface) | 5.x | MIT | Copyright (c) 2016-2026 Svelte Contributors | https://github.com/sveltejs/svelte |

### What we changed

- **go2rtc** carries small patches: Opus sample-rate matching for browsers, a `camera-led` subcommand, and HomeKit session fixes. The patches and the exact upstream commit are recorded in the private development repository and are available on request. A related upstream audio patch is go2rtc pull request #2550.
- **FFmpeg** is unmodified upstream source, built with the configure options below.
- **DeepFilterNet** is built from the upstream repository at the commit above.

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

### Please cite DeepFilterNet

If you use the noise suppression in research, cite the DeepFilterNet papers: Schröter, Escalante-B., Rosenkranz, Maier, "DeepFilterNet: A Low Complexity Speech Enhancement Framework for Full-Band Audio based on Deep Filtering" (ICASSP 2022, arXiv:2110.05588); "DeepFilterNet2: Towards Real-Time Speech Enhancement on Embedded Devices for Full-Band Audio" (IWAENC 2022, arXiv:2205.05474); "DeepFilterNet: Perceptually Motivated Real-Time Speech Enhancement" (INTERSPEECH 2023, arXiv:2305.08227).

## Rust crates compiled into the controller

Each crate is distributed under the licence shown (where two are shown with OR, the user may choose). The full text and copyright lines are in each crate's published source at the address shown.

| Crate | Version | Licence | Source |
|---|---|---|---|
| anstream | 1.0.1 | MIT OR Apache-2.0 | https://github.com/rust-cli/anstyle.git |
| anstyle | 1.0.15 | MIT OR Apache-2.0 | https://github.com/rust-cli/anstyle.git |
| anstyle-parse | 1.0.1 | MIT OR Apache-2.0 | https://github.com/rust-cli/anstyle.git |
| anstyle-query | 1.1.6 | MIT OR Apache-2.0 | https://github.com/rust-cli/anstyle.git |
| anstyle-wincon | 3.0.12 | MIT OR Apache-2.0 | https://github.com/rust-cli/anstyle.git |
| ascii | 1.1.0 | Apache-2.0 OR MIT | https://github.com/tomprogrammer/rust-ascii |
| autocfg | 1.5.1 | Apache-2.0 OR MIT | https://github.com/cuviper/autocfg |
| base64 | 0.23.1 | MIT OR Apache-2.0 | https://github.com/marshallpierce/rust-base64 |
| bytemuck | 1.25.2 | Zlib OR Apache-2.0 OR MIT | https://github.com/Lokathor/bytemuck |
| byteorder-lite | 0.1.0 | Unlicense OR MIT | https://github.com/image-rs/byteorder-lite |
| bytes | 1.12.2 | MIT | https://github.com/tokio-rs/bytes |
| cc | 1.13.0 | MIT OR Apache-2.0 | https://github.com/rust-lang/cc-rs |
| cfg-if | 1.0.5 | MIT OR Apache-2.0 | https://github.com/rust-lang/cfg-if |
| chunked_transfer | 1.5.0 | MIT OR Apache-2.0 | https://github.com/frewsxcv/rust-chunked-transfer |
| clap | 4.6.10 | MIT OR Apache-2.0 | https://github.com/clap-rs/clap |
| clap_builder | 4.6.10 | MIT OR Apache-2.0 | https://github.com/clap-rs/clap |
| clap_derive | 4.6.9 | MIT OR Apache-2.0 | https://github.com/clap-rs/clap |
| clap_lex | 1.1.2 | MIT OR Apache-2.0 | https://github.com/clap-rs/clap |
| colorchoice | 1.0.6 | MIT OR Apache-2.0 | https://github.com/rust-cli/anstyle.git |
| equivalent | 1.0.3 | Apache-2.0 OR MIT | https://github.com/indexmap-rs/equivalent |
| find-msvc-tools | 0.1.17 | MIT OR Apache-2.0 | https://github.com/rust-lang/cc-rs |
| form_urlencoded | 1.2.3 | MIT OR Apache-2.0 | https://github.com/servo/rust-url |
| getrandom | 0.2.17 | MIT OR Apache-2.0 | https://github.com/rust-random/getrandom |
| hashbrown | 0.17.2 | MIT OR Apache-2.0 | https://github.com/rust-lang/hashbrown |
| heck | 0.5.0 | MIT OR Apache-2.0 | https://github.com/withoutboats/heck |
| http | 1.6.0 | MIT OR Apache-2.0 | https://github.com/hyperium/http |
| httparse | 1.10.1 | MIT OR Apache-2.0 | https://github.com/seanmonstar/httparse |
| httpdate | 1.0.3 | MIT OR Apache-2.0 | https://github.com/pyfisch/httpdate |
| idna | 1.1.0 | MIT OR Apache-2.0 | https://github.com/servo/rust-url/ |
| idna_adapter | 1.0.0 | Apache-2.0 OR MIT | https://github.com/hsivonen/idna_adapter |
| image | 0.25.10 | MIT OR Apache-2.0 | https://github.com/image-rs/image |
| indexmap | 2.14.2 | Apache-2.0 OR MIT | https://github.com/indexmap-rs/indexmap |
| is_terminal_polyfill | 1.70.2 | MIT OR Apache-2.0 | https://github.com/polyfill-rs/is_terminal_polyfill |
| itoa | 1.0.19 | MIT OR Apache-2.0 | https://github.com/dtolnay/itoa |
| libc | 0.2.191 | MIT OR Apache-2.0 | https://github.com/rust-lang/libc |
| libyaml-rs | 0.3.0 | MIT | https://github.com/yaml/libyaml-rs |
| log | 0.4.35 | MIT OR Apache-2.0 | https://github.com/rust-lang/log |
| memchr | 2.8.4 | Unlicense OR MIT | https://github.com/BurntSushi/memchr |
| moxcms | 0.8.1 | BSD-3-Clause OR Apache-2.0 | https://github.com/awxkee/moxcms.git |
| num-traits | 0.2.19 | MIT OR Apache-2.0 | https://github.com/rust-num/num-traits |
| once_cell | 1.21.4 | MIT OR Apache-2.0 | https://github.com/matklad/once_cell |
| once_cell_polyfill | 1.70.2 | MIT OR Apache-2.0 | https://github.com/polyfill-rs/once_cell_polyfill |
| percent-encoding | 2.3.2 | MIT OR Apache-2.0 | https://github.com/servo/rust-url/ |
| proc-macro2 | 1.0.107 | MIT OR Apache-2.0 | https://github.com/dtolnay/proc-macro2 |
| pxfm | 0.1.30 | BSD-3-Clause OR Apache-2.0 | https://github.com/awxkee/pxfm |
| qrcode | 0.15.0 | MIT OR Apache-2.0 | https://github.com/kennytm/qrcode-rust |
| quote | 1.0.47 | MIT OR Apache-2.0 | https://github.com/dtolnay/quote |
| ring | 0.17.14 | Apache-2.0 AND ISC | https://github.com/briansmith/ring |
| rpassword | 7.5.5 | Apache-2.0 | https://github.com/conradkleinespel/rpassword |
| rtoolbox | 0.0.6 | Apache-2.0 | https://github.com/conradkleinespel/rtoolbox |
| rustls | 0.23.48 | Apache-2.0 OR ISC OR MIT | https://github.com/rustls/rustls |
| rustls-pki-types | 1.16.0 | MIT OR Apache-2.0 | https://github.com/rustls/pki-types |
| rustls-webpki | 0.103.17 | ISC | https://github.com/rustls/webpki |
| ryu | 1.0.23 | Apache-2.0 OR BSL-1.0 | https://github.com/dtolnay/ryu |
| serde | 1.0.230 | MIT OR Apache-2.0 | https://github.com/serde-rs/serde |
| serde_core | 1.0.230 | MIT OR Apache-2.0 | https://github.com/serde-rs/serde |
| serde_derive | 1.0.230 | MIT OR Apache-2.0 | https://github.com/serde-rs/serde |
| serde_json | 1.0.157 | MIT OR Apache-2.0 | https://github.com/serde-rs/json |
| shlex | 2.0.1 | MIT OR Apache-2.0 | https://github.com/comex/rust-shlex |
| smallvec | 1.16.6 | MIT OR Apache-2.0 | https://github.com/smallvec/smallvec |
| strsim | 0.11.1 | MIT | https://github.com/rapidfuzz/strsim-rs |
| subtle | 2.6.1 | BSD-3-Clause | https://github.com/dalek-cryptography/subtle |
| syn | 3.0.10 | MIT OR Apache-2.0 | https://github.com/dtolnay/syn |
| tiny_http | 0.12.0 | MIT OR Apache-2.0 | https://github.com/tiny-http/tiny-http |
| unicode-ident | 1.0.27 | (MIT OR Apache-2.0) AND Unicode-3.0 | https://github.com/dtolnay/unicode-ident |
| untrusted | 0.9.0 | ISC | https://github.com/briansmith/untrusted |
| ureq | 3.6.0 | MIT OR Apache-2.0 | https://github.com/algesten/ureq |
| ureq-proto | 0.7.2 | MIT OR Apache-2.0 | https://github.com/algesten/ureq-proto |
| url | 2.5.9 | MIT OR Apache-2.0 | https://github.com/servo/rust-url |
| utf8-zero | 0.8.1 | MIT OR Apache-2.0 | https://github.com/algesten/utf8-zero |
| utf8_iter | 1.1.0 | Apache-2.0 OR MIT | https://github.com/hsivonen/utf8_iter |
| utf8parse | 0.2.2 | Apache-2.0 OR MIT | https://github.com/alacritty/vte |
| utf_types | 1.0.0 | Apache-2.0 OR MIT | https://github.com/hsivonen/utf_types |
| wasi | 0.11.1+wasi-snapshot-preview1 | Apache-2.0 WITH LLVM-exception OR Apache-2.0 OR MIT | https://github.com/bytecodealliance/wasi |
| webpki-roots | 1.0.12 | CDLA-Permissive-2.0 | https://github.com/rustls/webpki-roots |
| windows-link | 0.101.0 | MIT OR Apache-2.0 | https://github.com/microsoft/windows-rs |
| windows-link | 0.2.1 | MIT OR Apache-2.0 | https://github.com/microsoft/windows-rs |
| windows-sys | 0.101.0 | MIT OR Apache-2.0 | https://github.com/microsoft/windows-rs |
| windows-sys | 0.52.0 | MIT OR Apache-2.0 | https://github.com/microsoft/windows-rs |
| windows-sys | 0.61.2 | MIT OR Apache-2.0 | https://github.com/microsoft/windows-rs |
| windows-targets | 0.52.6 | MIT OR Apache-2.0 | https://github.com/microsoft/windows-rs |
| windows_aarch64_gnullvm | 0.52.6 | MIT OR Apache-2.0 | https://github.com/microsoft/windows-rs |
| windows_aarch64_msvc | 0.52.6 | MIT OR Apache-2.0 | https://github.com/microsoft/windows-rs |
| windows_i686_gnu | 0.52.6 | MIT OR Apache-2.0 | https://github.com/microsoft/windows-rs |
| windows_i686_gnullvm | 0.52.6 | MIT OR Apache-2.0 | https://github.com/microsoft/windows-rs |
| windows_i686_msvc | 0.52.6 | MIT OR Apache-2.0 | https://github.com/microsoft/windows-rs |
| windows_x86_64_gnu | 0.52.6 | MIT OR Apache-2.0 | https://github.com/microsoft/windows-rs |
| windows_x86_64_gnullvm | 0.52.6 | MIT OR Apache-2.0 | https://github.com/microsoft/windows-rs |
| windows_x86_64_msvc | 0.52.6 | MIT OR Apache-2.0 | https://github.com/microsoft/windows-rs |
| yaml_serde | 0.10.7 | MIT OR Apache-2.0 | https://github.com/yaml/yaml-serde |
| zeroize | 1.9.2 | Apache-2.0 OR MIT | https://github.com/RustCrypto/utils |
| zmij | 1.0.23 | MIT | https://github.com/dtolnay/zmij |
