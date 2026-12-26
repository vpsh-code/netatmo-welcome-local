# Optimization Inventory

Historical measurements must retain their original scope.
Repeat equivalent benchmarks before claiming improvements.

| ID | Optimization | Recorded evidence |
|---|---|---|
| O001 | Avoid video transcoding | H.264 passthrough |
| O002 | Local HomeKit transport | Avoid cloud HLS dependency |
| O003 | Opus timestamp pacing | Go regression tests |
| O004 | FFmpeg low-latency output | Reduced interleave and immediate flushing |
| O005 | DeepFilterNet worker isolation | Implemented |
| O006 | Correct stereo processing | Synthetic tests passed |
| O007 | Nonblocking audio controls | Implemented |
| O008 | Audio failure bypass | Implemented; fault injection incomplete |
| O009 | Native binary stripping | About 18% binaries-only size reduction |
| O010 | Minimal OCI candidate | About 752 MB to 117 MB |
| O011 | Compressed minimal OCI archive | Approximately 68 MiB |
| O012 | Compact FFmpeg and ffprobe | Approximately 4.8 and 4.7 MiB |
| O013 | Reduced runtime dependencies | Experimental scratch OCI |
| O014 | MicroVM compatibility | Limited smoke test passed |
| O015 | Non-root runtime | Synthetic OCI tests passed |
| O016 | Modern dependency selection | Security and compatibility work |

## Benchmark requirements

Measure:
- actual camera-to-display latency;
- rendered video FPS and dropped frames;
- playback stalls and buffer depth;
- latency drift;
- audio continuity and perceptual quality;
- CPU and resident memory;
- startup time;
- binary and complete package sizes.

Use equivalent resolution, frame rate, audio recipe,
hardware and workload for comparisons.

Run sustained media tests for at least 30 minutes.
Target three seconds or less end-to-end latency.
Do not substitute packet arrival or startup time for
actual camera-to-display latency.

## Experimental constraints

The compact FFmpeg recipe lacks some filters required
by the full enhanced-audio pipeline.

The minimal OCI image has not passed normal startup
and full hardware acceptance.

The microVM test did not establish complete networking
or installation support.

Do not replace a working production distribution with
these experiments until their acceptance gates pass.

Further size optimization is deferred.

## 2026-12-09 — Hardware AP idle baseline

Two cameras, 2.4 GHz 802.11n, 20 MHz channel, streaming stopped.

| Measurement | Camera A | Camera B |
|---|---:|---:|
| Mean RTT (ms) | 13.125 | 17.961 |
| Minimum RTT (ms) | 3.156 | 3.643 |
| Maximum RTT (ms) | 114.261 | 168.129 |
| Packet loss | 0% | 0% |
| Signal (dBm) | -60 | -57 |
| Camera uplink PHY rate (Mbps) | 72.2 | 58.5 |

These are idle network measurements, not video latency or
sustained application throughput measurements.


## 2026-12-09 — Pre-stream diagnostic baseline

Following unsuccessful media negotiation, the wireless camera
returned 50 of 50 ICMP responses with mean RTT 6.968 ms.
This is network round-trip latency, not video latency.
No streaming performance improvement has been established.

### Experimental Wi-Fi power management

The provisioning protocol supports a no-saving mode.
Select it with NETATMO_WIFI_POWER=no-saving.

Retain default power saving for the initial physical
validation. Compare modes on the same camera with
unchanged AP, radio settings, and streaming workload.

Measure packet loss, latency distribution, streaming
continuity, and recovery after viewer termination.
Do not infer glass-to-glass latency from ICMP alone.

### Engineering testbed recovery

Restoration resumes from verified media and cleanup checkpoints
without unnecessarily restarting healthy production services.

No restoration-duration improvement has yet been measured.

### 2026-12-10 — Private AMD64 runtime reuse

The retained scratch filesystem is 54,690,141 bytes and the OCI archive
is 28,867,233 bytes. The Docker Engine image built from that runtime is
about 29.3 MB compressed. The native DEB and RPM packages are each about
16 MB compressed; the standalone archive is about 28 MB. These figures
describe different package contents and are not directly comparable.
No new binary-size optimization or performance improvement is claimed.

### Shared controller packaging candidate

The onboarding candidate retains the same compact FFmpeg and DeepFilterNet binaries and recompiles the existing compact go2rtc module set with the pinned media lifecycle patch. It creates no additional continuous camera consumers, and the selected camera opens through the existing WebRTC player. The Docker Engine candidate measured 29,272,388 bytes versus the supplied 31,924,946-byte comparison image, a reduction of 2,652,558 bytes (8.31%). This is a package-size measurement. Physical latency, sustained CPU, memory and audio quality need controlled remeasurement.

## 2026-12-11 — Compact image footprint (measured)

Method: export of the running container, sum of regular-file bytes
(uncompressed). `docker images` sizes are image-store sizes and are not used.

| Step | Installed bytes |
|---|---:|
| Starting point (0.1.1 + test layers, merged filesystem) | 61,794,105 |
| `camera-led` folded into go2rtc as a subcommand (go2rtc +8 KB) | −5.12 MB |
| `container-init` folded into the controller (`netatmo-local container`) | −1.90 MB |
| ffprobe removed (controller media check uses ffmpeg) | −4.49 MB |
| FFmpeg 7.1.6 rebuilt without OpenSSL/TLS; libssl, libcrypto, libzstd, libz removed | −8.7 MB |
| **Compact single-layer image (`scripts/package-compact.sh`)** | **41,695,361** |

FFmpeg keeps the full enhancement chain (ladspa, aresample, highpass, alimiter,
acompressor, volume, libopus). https and tls protocols are gone; plain RTSP/HTTP
remain. Verified: the recipe's complete filter chain, including the
DeepFilterNet plugin, runs on a synthetic signal inside the image.

Not met: the 25,000,000-byte application payload. go2rtc (15.09 MB) plus the
audio plugin (11.05 MB) already exceed it. The model is not reduced to meet the
target. Open: slim go2rtc further, or redefine the target as image size.

## Full-feature runtime experiment

The compact build keeps the same model, H.264 passthrough and Opus audio.
The plugin reads aligned immutable weights directly from the shared library.
The optimized dot products retain the existing accumulation order. x86-64
checks CPU support at runtime. Apple Silicon uses NEON.

### Build and verify

Use a private working copy of the compact Linux AMD64 runtime tree. The
following commands replace the plugin and Opus library in that copy.
The FFmpeg binary and glibc runtime must already be present. The image
does not need Python, a shell, or a host installation of the media tools.

```sh
set -eu
: "${ROOTFS:?set ROOTFS to a disposable runtime copy}"
cargo build --release --locked
scripts/build-go2rtc.sh linux amd64 "$PWD/target/go2rtc"
build/ffmpeg/build-opus-linux.sh "$ROOTFS/lib/x86_64-linux-gnu"
WELCOME_RUNTIME_ROOTFS="$ROOTFS" scripts/build-df-plugin.sh \
  "$ROOTFS/opt/netatmo-welcome-local/libdeep_filter_ladspa.so"
scripts/package-compact.sh welcome-local:trial target/release/netatmo-local \
  target/go2rtc "$ROOTFS/usr/bin/ffmpeg" "$ROOTFS"
```

The packaging check exercises the plugin and encoder offline under the
image's unprivileged user. Compare the filter against a reference build
with `python3 tests/audio-parity.py FFMPEG OLD_PLUGIN NEW_PLUGIN`.
The Mac workflow runs this on synthetic audio and reports installed bytes,
CPU time and peak resident memory. Test branches cannot publish releases.

### Local relay check

Run only on the Linux relay host with a trusted, locally built image.
Use loopback ports for the Welcome go2rtc API and RTSP listener. The test
needs the checkout, Docker CLI, Python 3 and FFprobe on the test host.

```sh
python3 tests/relay-check.py "$API_PORT" "$RTSP_PORT" \
  "$(docker image inspect --format '{{.Id}}' welcome-local:trial)"
```

The test requires existing consumers on all feeds. It attaches a six-second
FFmpeg reader to each active raw stream in turn. It uses host networking
to reach loopback, drops all capabilities, mounts no production volume,
and pipes the candidate output to FFprobe. After each trial it checks
the inventory and decodes all original feeds, including on trial failure.
A failed check stops further trials. Production services stay running.
This tests the media path. Camera pairing, direct camera negotiation,
visual quality and display latency need separate acceptance.

## 2026-12-12 — Specialized stack, first pass (branch `optimize/specialized-stack`)

Method: sum of regular-file bytes in the image, same as above. Baseline is the
published 0.1.24-preview (37,628,857 bytes). Each row was checked on its own.

| Change | Bytes saved | Check |
|---|---:|---|
| FFmpeg: only the protocols, formats, codecs and filters Welcome uses; adds `fd`, raw H.264 input and JPEG output | 950,152 | Full enhancement chain bit-identical (same SHA-256 on 30 s of audio), same CPU and RSS; live relay check on both cameras; Apple Home snapshot from a real keyframe |
| Controller: ureq with rustls + ring instead of aws-lc-rs, no gzip, `idna_adapter` 1.0 (ASCII host names) | 922,864 | 66 unit tests; `check-updates` over HTTPS inside the image |
| No CA bundle (nothing in the image reads it) | 222,073 | `check-updates` in the image without the file |
| DeepFilterNet plugin: rustfft without SIMD variants | 622,776 | Real camera audio: 0.12% of samples differ, max 2 LSB, 72 dB below signal; CPU and RSS unchanged. Needs a listening check |
| **Total** | **2,722,857 (−7.2%)** | Trial image 34,906,000 bytes; 19.2 MB compressed archive |

Findings:
- go2rtc (15.1 MB) is the floor of this design. Its own code is small; the
  Go runtime, standard library (HTTP, TLS, JSON) and pion WebRTC make up the
  rest. Dropping the HLS and MJPEG modules saves 123 KB and removes API
  features, so it was not done. Replacing one reflective lookup in pion/rtcp
  saves 33 KB; not worth a vendored patch.
- The DeepFilterNet weights (8.46 MB) are already mixed precision: the six
  GRUs (7.2 MB) use 4, 6, 8 or 16 bits; only about 1.2 MB is FP32. Storing
  everything as FP16 would save well under 1 MB. Lowering the 8- and 16-bit
  GRUs is a quality decision that needs listening tests.
- 15–20 MB is not reachable while go2rtc (15.1 MB) and the model (8.5 MB)
  both ship: together they are 23.6 MB.
- FFmpeg also makes the Apple Home snapshots, so in-process enhanced audio
  can shrink FFmpeg but not remove it, unless snapshots move as well.
- `tests/onboarding-docker.sh` needs a prepared data volume on rootless Podman
  and on engines that mount anonymous volumes read-only; mDNS discovery of the
  synthetic camera did not cross the internal bridge on the test workstation.

## 2026-12-13 — Linux amd64 media build

Installed files fell from 34,906,000 to 34,601,448 bytes. The
[relay benchmark](../research/relay-lab/README.md) measures the new
packet assembly path and 16-byte function alignment. The
[FFmpeg comparison](../research/ffmpeg-lab/README.md) covers link-time
optimization, feature lists, enhanced audio, snapshots and the combined
image. No versions changed in this step. Component measurements do not
establish whole-system CPU, memory or display latency improvements.

## 2026-12-13 — Production Linux media image

The optimized Linux amd64 image is deployed on Frigate CT 117 for Welcome Local and Apple Home. Its tag is `welcome-local:optimized-2026-12-13` and its image ID is `sha256:7af31f8df4dbc2bc6c5dfcdf42926dfbbbcd466f90857a490d31e95a46c23979`. Installed application files total 34,599,352 bytes (34.599 MB). Docker reports 34,599,408 bytes for the image size. The compressed OCI archive is a different measurement.

| Component | Bytes | Share |
|---|---:|---:|
| go2rtc streaming engine | 14,983,328 | 43.3% |
| DeepFilterNet noise removal plugin | 9,269,456 | 26.8% |
| FFmpeg media processing and snapshots | 3,472,312 | 10.0% |
| Welcome controller and web interface | 3,048,336 | 8.8% |
| Runtime libraries | 3,800,640 | 11.0% |
| Licenses and volume marker | 25,280 | 0.1% |
| **Total installed files** | **34,599,352** | **100.0%** |

Runtime libraries are glibc (1,995,216 bytes), libm (977,112), libopus
(419,784), the dynamic loader (225,672) and libgcc (182,856). The 56-byte
volume marker is included once in the installed file total. Docker's layered
image size counts the marker in both the application and volume layers, so its
reported total is 56 bytes higher.

The image combines three validated changes.

| Change | Evidence |
|---|---|
| FFmpeg built with link-time optimization and section cleanup | 173,480 bytes smaller. Supported feature lists matched the reference. Snapshot JPEGs, enhanced PCM and stereo Opus output matched byte-for-byte on the test inputs. Synthetic video and audio passed in the full image. |
| H.264 relay constructs frames without repeatedly copying fragments and does not reuse memory while a consumer may still hold a frame | H.264 tests cover retained frames, fragments, sequence wrap and packet loss. RTSP and WebRTC fixtures passed. This reduces per-frame work and setup allocations. |
| LADSPA descriptor cleanup reclaims its top-level allocation | AddressSanitizer and UndefinedBehaviorSanitizer passed on the C host and optimized plugin. The plugin API and feature set are unchanged. |

The installed size is 3,029,449 bytes below the 37,628,857-byte image measured before Claude's first optimization, an 8.05% reduction. It is 6,592 bytes below the 34,606,000-byte image from the first optimized Go build. The difference from the 34,601,504-byte image deployed immediately before this build is 2,096 bytes. Minor packaging totals vary by 56 bytes across builds.

The latest change also reuses the TLS library's SHA-512 implementation for the Apple Home setup ID. It preserves the same setup ID and all 66 controller tests. This controller change is included in source, but contributes no material package size reduction. The offline source and media tests passed. Both GitHub Linux and macOS CI jobs passed for the preceding source commit.

The target of 15–20 MB remains open. `go2rtc` and DeepFilterNet weights total about 23.6 MB before FFmpeg, the controller or runtime libraries. No feature was removed or quality reduced to chase the target.

## Follow-up experiments, not production changes

- [Neural inference](../research/inference-lab/README.md) matched all 3,006,976 tested values bit-for-bit. One candidate measured 9–15% less CPU on synthetic graph inputs. It has not been shown to improve camera audio CPU or memory in a sustained product run.
- [Native Opus](../research/opus-lab/README.md) handles packet files without FFmpeg. It measured 0.972 aligned correlation on synthetic speech, while its peak level still differed from the current filter. It remains a prototype.
- [Direct video routing](../research/stream-lab/README.md) exercises a separate raw video edge and audio transform. The isolated RTSP/WebRTC test passed, but product integration and end-device latency remain unmeasured.
- The [acceptance suite](../research/acceptance/README.md) records synthetic fixture results and cannot prove rendered latency or perceptual quality.

## 2026-12-13: camera-noise filter replaces DeepFilterNet (production)

Deployed on Frigate CT 117 as `welcome-local:camnoise-2026-12-13` for Welcome Local and Apple Home.
It reuses the previous image's go2rtc, FFmpeg and libraries byte for byte; the controller and the
filter are new.

| Measurement | Before | After |
|---|---:|---:|
| Installed bytes | 34,599,352 | 25,342,944 |
| Audio filter plugin | 9,269,456 | 14,336 |
| Audio process CPU, per camera (one core) | 12.0–12.8% | 4.4–4.5% |
| Audio process memory (PSS) | 13.9 MB | 7.6–7.8 MB |
| Quietest moment on the live feed, camera then enhanced | | -50 and -51 dBFS, then -69 and -68 dBFS |

Method, noise and preservation measurements, and limits are in
[CAMERA-NOISE-FILTER.md](CAMERA-NOISE-FILTER.md). After deployment all four streams delivered audio and
Frigate read both cameras at 5 fps. Apple Home was checked only as far as the service starting and
listening, not from a phone. The DeepFilterNet build sources stay in the tree because the inference
experiments under `research/` use them; the app no longer builds or ships them.

## 2026-12-15: AAC beside Opus (0.1.29-preview)

The cost of sound on iPhone and iPad, measured on the same two cameras with Frigate recording:

| | 0.1.28 | 0.1.29 |
|---|---:|---:|
| Installed Linux image | 25.34 MB | 25.60 MB |
| AAC encoder per camera, one core of an i5-6500T | none | 4.4 to 5.2% |
| AAC process memory per camera (PSS) | none | 3.1 MB |

The camera-noise filter process is unchanged at about 4.4%. AAC is encoded only while a player asks
for it, so without a recorder it costs nothing when nobody is watching.

## 2026-12-15: DeepFilterNet returns (0.1.30-preview, unreleased)

Measured on the same two cameras with Frigate recording; AAC and the gain change stay.

| | camera-noise filter (0.1.29) | DeepFilterNet |
|---|---:|---:|
| Installed Linux image | 25.60 MB | 34.85 MB |
| Filter process per camera, one core of an i5-6500T | 4.4% | 12 to 13% |
| Filter process memory per camera (PSS) | 6.2 MB | 12 to 13 MB |

The plugin is the one production ran until 2026-12-13 (9,269,456 bytes, SHA-256
`178750d0969ad4c67ac833bd4711b67acc778811825aa4beff2d68183845e221`, built from `vendor-src/compact-audio`
and `patches/deepfilternet`). On the live feed the living-room camera's 5.4 to 6.0 kHz band, which held a
whine 60 to 90 dB above the rest with the camera-noise filter, is silent.

## 2026-12-26 — DeepFilterNet with separate Frigate readers

Two simultaneous raw RTSP to MSE comparisons matched 751 and 733 picture
slices over 32 seconds. Median delay was 45 and 45 ms. A later 45-second
check matched 1,060 and 1,040 slices, with medians of 59 and 68 ms and maxima
of 153 and 168 ms. Both samples decoded without errors. These measurements
exclude camera capture, network delivery to the player and display buffering.
The encoder can run continuously when the Frigate overlay is active.
