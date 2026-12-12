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
