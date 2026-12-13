# Linux AV experiment 1

The installed file total for local image `welcome-local:lab-876ba9a-av1`
is 34,601,448 bytes. The trial C reference is 34,906,000 bytes. Both use
the same controller, plugin, Opus library and runtime. FFmpeg saves 173,480
bytes and the aligned relay saves 131,072. The image was deployed privately without a public release.

Run from the repository root with a trusted compact runtime, a separate
production FFmpeg binary and a raw H.264 keyframe. The build uses rootless
Podman and the pinned Debian image. It installs build dependencies inside
the disposable container and verifies the FFmpeg source checksum.

```sh
out=$(mktemp -d)
research/ffmpeg-lab/build.sh "$SOURCE_TAR_XZ" "$out"
python3 research/ffmpeg-lab/verify.py "$ROOTFS" "$REFERENCE_FFMPEG" "$out/ffmpeg" "$KEYFRAME"
research/relay-lab/measure.sh "$PATCHED_GO2RTC" "$out/go2rtc"
scripts/package-compact.sh "$LAB_TAG" "$CONTROLLER" "$out/go2rtc" "$out/ffmpeg" "$ROOTFS"
research/ffmpeg-lab/relay-smoke.sh "$LAB_TAG"
```

On 2026-12-13 FFmpeg 7.1.6 with GCC 14 link-time optimization, section
garbage collection, stack protection and immediate binding measured
3,472,312 bytes versus 3,645,792. Protocol, filter, encoder, decoder,
muxer, demuxer and bitstream filter lists matched. Three resized JPEGs,
12 seconds of enhanced PCM and the stereo Opus transport stream matched
byte for byte. Five alternating trials per build measured median CPU
0.515 s versus 0.506 s and identical median peak RSS of 21,772 KiB.
That small difference does not establish a sustained CPU improvement.

The isolated smoke test exercised both relay and FFmpeg binaries together
with synthetic 1080p24 video and mono audio. It decoded 192 H.264 frames
and 400 enhanced 48 kHz two-channel Opus frames in eight seconds.
Physical pairing, controls, live WebRTC, actual viewing latency and sustained
resource use remain unverified for this lab image.
