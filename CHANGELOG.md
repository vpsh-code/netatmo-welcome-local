# Changelog

## Unreleased (0.1.30-preview)

- **Ambient, a self-learning camera-noise engine, added beside the existing audio (preview, off by default).** It learns each camera's own whine and throb from quiet moments, keeps a 5.7 KB fingerprint per camera across restarts, and leaves other sound alone. The page has an Original / Ambient / Voice Focus selector, an A/B toggle, "Hear what is removed" and a panel showing what each camera has learned. Turn it on with `natural-enable`; `natural-disable` removes it. See [docs/AMBIENT-ENGINE.md](docs/AMBIENT-ENGINE.md).
- **Ambient is the new name for the camera self-noise engine** (it was called Natural, which suggests untouched sound; it is processed). The learning panel shows only on Ambient, not on Original or Voice Focus. Saved configurations and stream names (`*_natural`) are unchanged. Architecture diagrams: [docs/AUDIO-ARCHITECTURE.md](docs/AUDIO-ARCHITECTURE.md).
- **`./welcome.sh`**: one everyday command. `--url` prints the private page link again after the screen was cleared (the installer never prints it), plus `--open`, `--status`, `--ambient on|off`, `--start`, `--stop`, `--update`, `--doctor`, `--pair`.
- **Voice Focus streams are kept connected with their AAC track** (`natural-enable`; `natural-disable` removes only a preload it added). This is meant to stop the audio button disappearing in Frigate on iPhone and iPad after switching cameras; that is not yet confirmed on a phone, and the cause may also be Frigate's own player choice.
- **Ambient follows the camera's 24 Hz throb** and cancels it about 20 dB below the original (10 to 14 dB before), with no change to speech above 0.2 dB. The build now refuses a plugin that needs a newer glibc than 2.34, and the packaging step loads both plugins inside the image and removes the tag if either fails.
- **Hear what is removed now works for Voice Focus too, and is hidden on Original.** Ambient cuts the camera's hiss harder (a stronger noise estimate and a deeper cut at the whines above 3.5 kHz), the Living Room's learning panel shows its statistics, and the page explains the three ways to listen with a diagram in [docs/AMBIENT-ENGINE.md](docs/AMBIENT-ENGINE.md).
- **The engine now starts when another program holds the same port on the host's LAN address.** The controller used to refuse to start if any program held the API or RTSP port on any address, such as a container port published for Home Assistant, although the engine only uses loopback.

- **DeepFilterNet is the enhanced-audio filter again.** The custom camera-noise filter let one camera's whine at about 5.6 kHz through, which sounded like a cricket. DeepFilterNet removes it on every unit. Voices stay clear; other sounds such as a cricket or breaking glass are turned down too. Saved recipes from 0.1.25 to 0.1.29 move over at startup, including ones with changed settings. AAC for iPhone and iPad, the louder gain and the smaller FFmpeg stay. The Linux image is 34.9 MB installed (25.6 MB before).

## 0.1.29-preview

See the [release notes](docs/releases/0.1.29-preview.md).

- **Sound on iPhone and iPad in Frigate.** Enhanced streams offer AAC as well as Opus, and a plain RTSP address hands out both. Saved setups move over at startup.
- **Enhanced audio is about 12 dB louder.** Noise removal is unchanged. Edited recipes are left alone.

## 0.1.24-preview

- Reduce installed image size and media processing resource use while preserving GUI and CLI workflows, Apple Home, enhanced audio and H.264. See the [0.1.24 preview release notes](docs/releases/0.1.24-preview.md) for measurements and scope.

## 0.1.28-preview

See the [release notes](docs/releases/0.1.28-preview.md).

- **iPhone live view in Frigate works again.** Enhanced streams now carry the H.264 decoder settings (`sprop-parameter-sets`); without them Frigate fell back to its low-bandwidth mode on iPhones. The compact FFmpeg introduced in 0.1.24 was built without the `extract_extradata` filter.

## 0.1.27-preview

See the [release notes](docs/releases/0.1.27-preview.md).

- The project is now Netatmo Welcome Local, at `github.com/vpsh-code/netatmo-welcome-local`. Old links redirect; the Docker image keeps its name.
- Stronger camera-noise removal by default (`controls=80|6|12`), chosen by listening on the real cameras. Faint sounds are thinned more than before; see [settings](docs/CAMERA-NOISE-FILTER.md#settings). Saved recipes from 0.1.25 and 0.1.26 move over at startup; edited ones are left alone.

## 0.1.26-preview

- The camera-noise filter cuts no more than the noise it actually hears, so a camera without that noise keeps its faint sounds. See the [release notes](docs/releases/0.1.26-preview.md).

## 0.1.25-preview

See the [0.1.25 preview release notes](docs/releases/0.1.25-preview.md).

- **Custom camera-noise filter.** It fingerprints the Netatmo Welcome camera's own hiss and hum and cuts it, replacing DeepFilterNet in the enhanced audio. Real sounds such as crickets, alarms and breaking glass are no longer removed. The plugin shrank from 9,269,456 to 14,336 bytes and the Linux image from 34,599,352 to 25,342,944 installed bytes; on the production host each camera's audio process fell from 12–13% to 4.5% of a core and from 13.9 to 7.7 MB. Saved settings move over at startup. See [how it works](docs/CAMERA-NOISE-FILTER.md).
- Linux amd64 media image `welcome-local:optimized-2026-12-13` contains 34,599,352 installed file bytes (34.599 MB). Docker image metadata reports 34,599,408 bytes. It includes a smaller FFmpeg build, less H.264 packet copying, and cleanup of the LADSPA descriptor. The image is running in production on CT 117. Controller and Go sources passed Linux and macOS CI. See [optimization measurements](docs/OPTIMIZATIONS.md) for what changed and what remains an experiment.
- Research prototypes for native Opus, split video routing and faster inference are available under `research/`. Their CPU and memory results are measured on test workloads. The production media path continues to use FFmpeg and the validated filter.

- Apple Home snapshots (the camera picture in the Home app) now work: the compact FFmpeg could not read the keyframe from stdin, had no raw H.264 reader and no JPEG encoder. Checked on a real camera frame; 0.1.24-preview fails the same test.
- Smaller, specialized build (Linux image 37,628,857 → 35,528,776 installed bytes, −5.6%): FFmpeg keeps only what Welcome uses (−950 KB, enhanced audio bit-identical); the controller uses the smaller ring TLS provider and ASCII-only host names (−923 KB); the unused CA bundle is gone (−222 KB). See docs/OPTIMIZATIONS.md.
- Enhanced-audio filter without the FFT library's SIMD variants (−623 KB; image 34,906,000 bytes, −7.2% in all). On real camera audio 0.12% of samples differ by at most 2 steps (72 dB below the signal); CPU and memory unchanged. Pending a listening check before release.
- `check-updates` describes the FFmpeg that is actually shipped (7.1.6 from source).
- Onboarding smoke test expects the Bluetooth endpoint that now exists (409 without a helper).
- Apple Home in the page (Linux and Mac): the camera's **Apple Home** panel now has **Add to Apple Home**. It prepares the camera, starts a second supervised engine for the pairing service, checks that only pairing answers on the network port, and shows the QR code. The service comes back after a restart; a camera already added to a Home is refused without stopping anything. Verified end to end on Linux in a container; not yet on a Mac.
- Apple Home: `./pair.sh --apple all` does every camera with one restart and one QR per camera, skipping cameras already added to a Home. Another camera can be added after the pairing port is published (the Apple service is stopped around the edit and started again). `pair.sh` finds the main app even while the Apple service, which uses the same image, is running.
- Apple Home: `./pair.sh --apple NAME` adds a paired camera to the iPhone Home app with one command (Linux/Docker): prepares it, asks before opening the pairing port, starts the Apple service, checks from the network side that only pairing answers, and prints the QR code. The QR (`apple-home-qr`) is now computed from the saved setup instead of asking a running service, so it works in setup and published mode; it refuses once a Home has paired. `apple-home-publish` can be run twice safely. The setup ID matches the engine's and the camera's advertised setup hash.
- Public repository now holds the full source: controller, page, engine patches, audio filter sources, both Bluetooth helpers and build scripts, with a Mac build workflow on public runners. `scripts/make-public-source.sh` assembles it and refuses to finish if a personal string or secret is found.
- New public README with diagrams, plain-language problem statement, command reference and contributor guide.
- Mac: the Welcome app icon is shipped as a ready-made `.icns` (no macOS tools needed at install time).
- A stale unfinished-pairing record (camera still advertising as unpaired) is moved aside automatically instead of blocking pairing.
- Mac: quieter Bluetooth log (debug detail on request), firewall check in `./doctor.sh`, opt-in "no saving" Wi-Fi power mode, Welcome app icon.
- macOS: Wi-Fi setup over Bluetooth confirmed on a real Mac and camera (pairing and video through to playback). The Welcome app now has the same icon as the page header.
- macOS: the Bluetooth helper's messages now say what the camera saw ("cannot see X; it sees A, B, C") instead of a generic failure; the app no longer reports every join failure as a password-length problem.
- Security: go2rtc rebuilt with golang.org/x/net 0.64.0 (two DoS advisories); serde 1.0.230.
- Licence: MIT OR Apache-2.0, third-party credits, /licenses in the image.
- macOS: enhanced audio and Bluetooth Wi-Fi setup (preview, unverified on hardware).
- Reset card waits and lists paired cameras instead of blaming one at once.
- Fix: Release no longer fails with "Invalid local configuration mapping" when the last camera is released.
- Remove is now Release: the camera is asked to delete this computer's pairing, so it can be added on another computer without a factory reset.
- Waiting text removed everywhere; reset instructions redesigned; docs/DESIGN-PRINCIPLES.md.
- The Add screen shows step-by-step reset instructions when a camera is already set up with something else.
- install.sh lists what it will do before changing anything, asks to continue, and supports --dry-run and --yes.
- install.sh and stop.sh support Docker and Podman and pull from ghcr.io.

## Unreleased (private)

- Onboarding GUI: single "Add a camera" control revealing existing connection, Ethernet/LAN, Bluetooth and USB methods; Cameras is the landing view; installation checks moved to Settings; preview wording removed from primary views.
- Native controller reports onboarding capabilities and per-camera pairing status; adds a local `/api/bluetooth` route that forwards to an optional host helper socket. No Bluetooth transport security is claimed; USB provisioning is unavailable.
- Already-paired cameras now return guidance to use an existing authorized connection. No reset or unpair is performed.
- Onboarding smoke test asserts a second pairing attempt returns 409.
- Add `docs/EXISTING-INSTALLATION-ACCEPTANCE.md`, Docker GUI link helper, Bluetooth host helper and `vendor-src/compact-audio` source provenance.

## 0.1.1-private — packaging checkpoint (2026-12-10)

- Add a scratch-runtime Docker packaging path and Docker Desktop host guidance.
- Add private AMD64 DEB, RPM and standalone package recipes from the retained runtime.
- Add artifact structure and checksum verification helpers.
- Record artifact reuse and known acceptance limits; source-reproducible builds and public release remain blocked.

## 0.1.0-private (development preview)

- Preserve the verified go2rtc audio timing fix and DeepFilterNet LADSPA binary by SHA-256.
- Add Rust discovery, PIN pairing, enhanced stream generation, status, repair and offline Apple Home QR management.
- Add Debian 12 native packaging and an amd64 private container baseline.
- Use private persistent configuration and loopback-only administration by default.
- Add source tests, checksums, documentation and release gates.

Standalone hardware tests, complete distribution licences, security-updated baseline and public release are outstanding.

### Graphical private preview

- Added a local graphical Docker setup controller, browser assets and optional Tauri shell.
- Camera pairing and enhanced streaming reuse the pinned media pipeline.
- Apple Home QR generation is local; GUI LAN publication remains blocked.

## Modernization checkpoint — 2026-12-08

Unreleased engineering checkpoint, not a production release.

- Updated media and audio dependencies.
- Preserved Opus pacing and enhanced audio processing.
- Added native graphical onboarding.
- Added atomic configuration storage and pairing recovery.
- Verified cloud-independent Ethernet PIN pairing.
- Preserved experimental compact distribution recipes.
- Established canonical feature and regression inventories.

Known blockers: native media playback, monitoring-light
parity, physical recovery acceptance and release security.

## Modernization checkpoint — 2026-12-08

Unreleased engineering checkpoint, not a production release.

- Updated media and audio dependencies.
- Preserved Opus pacing and enhanced audio processing.
- Added native graphical onboarding.
- Added atomic configuration storage and pairing recovery.
- Verified cloud-independent Ethernet PIN pairing.
- Preserved experimental compact distribution recipes.
- Established canonical feature and regression inventories.

Known blockers: native media playback, monitoring-light
parity, physical recovery acceptance and release security.

## 2026-12-09 — Wireless research checkpoint

- Added reusable Bluetooth Wi-Fi provisioning research utility.
- Added dynamic RFCOMM service discovery and regression tests.
- Verified independent wireless onboarding of two physical cameras.
- Established simultaneous idle wireless latency baseline.
- Improved failure reporting and diagnostic privacy.


## 2026-12-09 — Protocol diagnostics

- Validate HomeKit characteristic responses.
- Report endpoint negotiation failures explicitly.
- Add nine response-parser regression cases.
- Record unresolved physical-camera endpoint rejection.

### 2026-12-09 — Experimental provisioning completion

- Add configurable Wi-Fi power saving.
- Add explicit DHCP and network-check transactions.
- Validate network acknowledgements and bound response processing.
- Add synthetic regression tests.
- Record same-subnet HomeKit endpoint rejection.
- Physical validation remains pending.

### Engineering testbed restoration checkpoint

- Added persistent testbed adoption and status reporting.
- Added resumable production restoration and media verification.
- Added scoped router cleanup and recovery regression tests.
- Physical restoration acceptance remains pending.

### Physical testbed restoration acceptance

- Verified two-camera return to production Ethernet.
- Verified recovery from delayed streaming availability.
- Verified all four production streams before and after cleanup.
- Removed all 17 identified experimental router objects.
- Retained the recovery journal and research evidence.
- Documented the proposed modular testbed CLI.

### Experimental integrated GUI packaging candidate

Opt-in Docker `gui` mode reuses the native controller and removes external
`timeout` and `kill` requirements. Default media mode is unchanged.
Build, shutdown, GUI and physical acceptance remain unverified. Bluetooth
production integration and Apple Home GUI parity remain outstanding.

### Onboarding entry points and Docker GUI link

Existing authorized RTSP import and LAN pairing are exposed as onboarding
choices. Bluetooth and USB display explicit unavailable guidance; no new
credential transport is implemented. Docker startup reports the non-secret
loopback address; scripts/docker-gui-link.sh retrieves the private link on
explicit request. Physical acceptance and Rust build remain pending.

### Private Linux onboarding candidate

- Start the shared Linux browser controller by default in Docker. Print its loopback URL and issue the private session through the built-in launcher command.
- Follow Ethernet discovery through PIN pairing to the selected camera's player. Reuse or import existing authorization and verify HomeKit before starting playback.
- Cover the private browser API, synthetic HomeKit onboarding and decoded H.264 and Opus in an isolated Docker integration test.
- Keep Bluetooth and USB credential submission unavailable while transport security and the USB protocol remain unresolved.

## Unreleased
- Add isolated native Opus, direct video routing, inference and WebRTC regression experiments. The default runtime is unchanged by these experiments.
- Linux amd64 uses fewer copies for H.264 and a smaller FFmpeg build. Installed files total 34,601,448 bytes. See [measurements](docs/OPTIMIZATIONS.md).

- Add a Svelte-based browser UI (home, add camera, camera page with live view,
  original/enhanced audio, monitoring light, Frigate config, Apple Home placeholder).
- Add `/api/verify`, `/api/host` and native Apple routes (enable disabled).
- Fix original audio in WebRTC (Opus sample-rate match) and the monitoring light.
- Fold `camera-led` into go2rtc and `container-init` into the controller; drop
  ffprobe and OpenSSL from the image. Installed size 61.79 → 41.70 MB.
- Add switchable test Wi-Fi to the engineering testbed.
- Guided camera setup: finds the camera by network or Bluetooth, lists 2.4 GHz Wi-Fi networks, joins the camera to the chosen network, explains different-network setups, and replaces a stale entry after a reset (credentials are kept in a private backup). A camera that stops answering now shows what to do instead of a raw error.
- Add-camera screen starts with the connection choice (Wi-Fi over Bluetooth, network cable, USB) and guides through the chosen mode; USB is listed and explains that it is not available yet.
- New browsers no longer need a key: they show a short code and a browser you already use allows them. Cameras that are still paired but moved (or whose entry was removed) reconnect without a reset or PIN.
- Docker Compose starts without scripts (`compose.yaml`, optional `compose.bluetooth.yaml`); one-time volume ownership step in the image; first browser trusted automatically; any Wi-Fi network can be set up over Bluetooth.
