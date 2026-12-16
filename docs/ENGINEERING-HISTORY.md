# Engineering History

This is a reconstructed development record, established
on 2026-12-08. It is not a fabricated historical Git log.

## Original graphical preview

The original application supported local HomeKit camera
connections, enhanced audio, RTSP delivery, monitoring
light control and virtual Apple Home integration.

The original source is preserved in Git as the historical
baseline preceding the modernization commit.

## Media engine modernization

- Adopted go2rtc 1.10.0 stable.
- Remediated the identified Go websocket dependency issue.
- Preserved Opus timestamp and pacing corrections.
- Added targeted timestamp regression tests.
- Preserved upstream revision and complete local patch.

## Audio modernization

- Adopted a newer DeepFilterNet upstream revision.
- Removed unsafe shared mutable processing state.
- Isolated processing in a worker.
- Corrected mono and stereo channel handling.
- Implemented failure detection and bypass behavior.
- Updated affected Rust dependency constraints.
- Preserved the tract-linalg compatibility override.
- Ran synthetic audio tests on Debian 12 and Debian 13.

Synthetic tests do not establish perceptual audio quality
or complete failure isolation.

## Native application

- Added native graphical setup and automatic engine startup.
- Added port availability checks and automatic allocation.
- Added automatic camera discovery and integrated dashboard.
- Added original and enhanced stream controls.
- Corrected absolute LADSPA plugin path handling.
- Retained generic configuration without personal data.
- Native application suite reported 24 passing tests.

## Pairing persistence incident

Physical HomeKit authentication succeeded, but an empty
YAML mapping prevented credentials from being persisted.

The camera retained its pairing while the controller lost
its private identity. Re-entering the sticker PIN could
not reconstruct that identity.

Corrections:
- Fix empty root and nested flow-style YAML mappings.
- Use private atomic configuration replacement.
- Save controller identity before contacting the camera.
- Persist authenticated credentials in a recovery journal.
- Validate recovery records.
- Add authenticated recovery operation.
- Add configuration preflight and native recovery handling.
- Prevent unsafe duplicate pairing attempts.

Go unit tests and targeted race-detector tests passed.
A synthetic storage failure test recovered the journal.

Crash recovery across every authentication boundary has
not been demonstrated. Physical authenticated recovery
remains unverified.

## Factory reset and Ethernet acceptance

A physical factory reset released the orphaned pairing.
Ethernet DHCP and local discovery worked afterward.
The original sticker PIN successfully paired the camera.

No Netatmo app or account was required for this sequence.

The native application configured original and enhanced
streams, but browser video did not appear.

## Current native media regression

Both original and enhanced RTSP probes failed.
No useful incoming camera media was observed.
SRTP initialization has potential silent-error paths.

The root cause is not established. The last socket trace
was inconclusive. Do not assume a firewall or engine fault
without evidence.

## Feature-parity regression

The native interface hides an existing monitoring-light
control and lacks its native backend integration.

Restore this capability using the existing working
implementation. Add a regression test that detects
missing native controls.

## Engineering continuity correction

Development was previously distributed across uncommitted
working trees. A private checkpoint preserved the source
and engineering evidence.

The original baseline, modernized application, upstream
patches and experimental build recipes are consolidated
into one canonical product repository.

Future work must preserve traceable source history,
feature parity and measured optimization baselines.

## SRTP-RECOVERY-20261208

Observed:
- Both previous and current native engines failed to deliver video.
- Camera pairing remained valid.
- Camera-to-ThinkPad UDP 8443 required a routed firewall exception.
- Packet capture confirmed camera media reaching the ThinkPad.
- No receiving UDP 8443 socket was present during the failure.
- Power-cycling the camera restored video without re-pairing.

Root cause hypothesis:
Stale camera-side streaming state or failed SRTP session negotiation.
The precise mechanism remains unconfirmed.

Confirmed implementation weaknesses:
- SRTP session initialization errors are silently discarded.
- UDP socket binding errors are silently discarded.
- Camera streaming begins before local session registration.

Required improvements:
- Explicit, credential-safe error reporting.
- Correct SRTP socket and session lifecycle management.
- Bounded session teardown and renegotiation.
- Automated regression tests for failure and recovery.
- Preserve physical camera pairing throughout recovery.

Verified workaround:
Power-cycle the affected camera. Do not factory-reset or re-pair.

## SRTP-LIFECYCLE-20261208

Status: source inspection complete; remediation pending.

### Confirmed implementation findings

- pkg/srtp/server.go:
  AddSession silently discards session initialization
  and UDP binding errors.
- DelSession closes the last socket without clearing
  the stored connection reference.
- Port reads the connection without synchronization.
- The receive loop references the mutable server
  connection rather than a dedicated socket reference.
- Incoming packet parsing lacks minimum length checks.
- Session registration and deletion use remote SSRC
  as the map key; collision handling requires review.

### HomeKit producer

- pkg/homekit/producer.go:
  camera.NewStream starts camera streaming before
  local SRTP sessions are registered.
- RTP callbacks are assigned after session registration.
- Stop deletes local SRTP sessions and calls
  core.Connection.Stop.
- The underlying HAP transport Close only closes
  the network connection.
- No explicit camera.Stream.Close invocation was found
  in the inspected producer lifecycle.

### HomeKit camera negotiation

- pkg/hap/camera/stream.go:
  Stream.Close implements SessionCommandEnd.
- ExchangeEndpoints does not explicitly validate the
  returned session identity or response status.
- NewStream returns on negotiation failure without
  explicit camera-side session cleanup.
- GetFreeStream selects an available streaming service.
- Codec capability discovery and stream service
  selection require consistency verification.

### HomeKit consumer

- pkg/homekit/consumer.go:
  SetConfig registers both SRTP sessions without
  checking registration success.
- Consumer.Stop does not explicitly unregister
  its SRTP sessions.
- Full consumer ownership and cleanup paths must be
  reviewed before modifying lifecycle behavior.

### Existing recovery infrastructure

- internal/streams/producer.go already implements
  reconnect(workerID, retry).
- Inspect and reuse existing reconnect behavior before
  introducing another retry mechanism.

### Physical camera verification

Following a camera power-cycle, without re-pairing:

- Original video: H264, 1920x1080.
- Original audio: Opus, 48000 Hz.
- RTSP codec discovery: successful.
- Browser video: restored, confirmed by operator.
- Enhanced audio and long-duration stability remain
  to be independently verified.

### Network requirement

HomeKit SRTP requires camera-initiated UDP delivery
to the negotiated receiver address and port.

A temporary scoped router exception permitted
camera-to-ThinkPad UDP 8443.
Packet counters and host packet capture verified
delivery. The exception alone did not restore video.

### Causal confidence

The camera power-cycle is a verified workaround.
Stale camera-side session state remains a hypothesis.
Missing explicit stream termination and other lifecycle
defects are confirmed source findings, not proven
causes of this particular incident.

### Engineering requirements

- Preserve camera pairing and credentials.
- Propagate credential-safe initialization errors.
- Register receiving sessions before starting media.
- Explicitly terminate owned camera streaming sessions.
- Bound cleanup and recovery operations.

## PRIVATE-AMD64-PACKAGING-20261210

- Reused the retained integrated scratch runtime after validating its
  per-file SHA-256 manifest and OCI archive digest.
- Built a scratch-based Docker Engine image and private Docker-loadable
  archive, plus DEB, RPM and standalone Linux AMD64 artifacts.
- Docker Engine startup, non-root UID, local API, persistent config
  across restart, and graceful stop passed bounded smoke checks.
- A synthetic H.264 RTSP attempt exposed the already-known startup PPS
  synchronization limitation; stream metadata arrived but decoded frame
  acceptance did not pass. No camera pairing or production service was used.
- ARM64, Docker Desktop, native install/upgrade/uninstall lifecycle,
  physical playback and source-reproducible rebuild remain unverified.
- All generated artifacts reuse binaries from the retained runtime and
  are not a clean rebuild from the current source checkout.
- Reuse existing reconnect infrastructure.
- Preserve existing audio timing optimizations.
- Verify producer and consumer behavior independently.
- Test malformed packets, failed binds, invalid keys,
  repeated starts/stops, partial failures, concurrency
  and multiple cameras.
- Run race detection and physical camera acceptance.
- Do not require factory reset for streaming recovery.

## SRTP-RECONNECT-20261208

Confirmed source findings:

- internal/streams/producer.go reconnects before stopping
  the previous producer connection.
- Failed replacement connections leave the previous
  producer allocated during retry backoff.
- Failed Dial retries use intervals of 1, 5, 10 and
  eventually 60 seconds.
- Successful Dial followed by failed Start can reset
  the retry sequence.
- Existing reconnect behavior preserves track continuity
  and must not be globally reversed without testing.
- HomeKit requires explicit termination of owned camera
  streaming sessions before releasing the HAP transport.
- HAP defines three-second dial and connection deadline
  constants; enforcement during cleanup needs verification.
- SetupEndpointsResponse includes session identity, status,
  address, ports, crypto suites and SSRC values.
- Virtual HomeKit consumer startup failure paths require
  explicit session and connection cleanup.
- Existing trace logging can expose source URLs, pairing
  material and encoded HomeKit characteristic values.
  Do not enable or share raw trace logs.

Implementation direction:

1. Correct SRTP socket ownership and error propagation.
2. Validate endpoint negotiation responses.
3. Register receiving sessions before camera stream start.
4. Explicitly terminate owned camera streaming sessions.
5. Clean up all partial initialization failures.
6. Reuse existing reconnect infrastructure.
7. Preserve track continuity and audio timing optimizations.
8. Add automated lifecycle, concurrency and recovery tests.

The relationship between these defects and the physical
camera lockup remains a hypothesis, not a proven cause.

## SRTP-RELIABILITY-PATCH1-20261208

Implemented:
- Explicit SRTP registration errors.
- Synchronized socket ownership.
- Safe socket recreation.
- Duplicate SSRC rejection and ownership checks.
- Minimum datagram length and RTP version checks.
- Producer and consumer partial-registration rollback.

Verification:
- Targeted race tests passed, ten repetitions.
- Full Go regression suite passed.
- Isolated engine compilation passed.

Limitations:
- Physical camera acceptance pending.
- Explicit camera-side stream termination pending.
- Automatic stale-session recovery pending.
- Running production and native binaries unchanged.

## ONBOARDING-AUDIO-20261208

- Native monitoring light control restored using the
  original authenticated HomeKit helper.
- Application build and 24 existing tests passed.
- Operator confirmed the toggle is visible again.
- Physical LED write/readback acceptance remains required.
- Previously omitted upstream source paths restored.
- Wi-Fi onboarding is a mandatory public release gate.
- Investigate Bluetooth Classic, BLE and local provisioning.
- Original audio playback currently fails in the browser.
- Original RTSP advertises Opus at 48000 Hz.
- Actual audio decoding and browser delivery require testing.
- Prefer one player with original/enhanced audio selection.
- Preserve both audio modes and existing optimizations.

## PLAYBACK-OPUS-20261208

- Original mono Opus audio decoded successfully at 48 kHz.
- Strict channel matching can reject mono Opus against
  WebRTC's two-channel Opus signaling.
- Implemented 48 kHz Opus channel compatibility.
- Targeted race tests and full engine tests passed.
- Added dedicated Opus compatibility regression test.
- Navigation previously destroyed playback without restoring it.
- Frontend now retains playback and audio selection state.
- JavaScript syntax, Rust tests and compilation passed.
- Physical browser acceptance remains pending.
- Bluetooth controller operational.
- Camera provisioning interface not conclusively identified.
- Wi-Fi onboarding remains a mandatory release gate.

## BLUETOOTH-CLASSIC-20261208

Verified physical camera discovery:

- Netatmo Welcome detected while inverted in setup mode.
- BlueZ identified the device as BR/EDR (Bluetooth Classic).
- Advertised address: 00:11:22:33:44:55.
- Do not assume this address uniquely identifies a camera.
- RSSI reached -46 dBm.
- Interactive bluetoothctl discovery succeeded where
  previous noninteractive scans were inconclusive.
- Investigate SDP service records and RFCOMM transport.
- BLE-only provisioning is not the appropriate starting point.
- No Bluetooth pairing or provisioning writes attempted.
- Local Wi-Fi provisioning protocol remains unknown.
- Wireless onboarding is a mandatory public release gate.

## BLUETOOTH-SDP-20261208

Confirmed by both SDP browse and records:
- Service name: Netatmo
- UUID: 0000cafe-c77f-11e2-8b8b-0800200c9a66
- Transport: Bluetooth Classic, L2CAP, RFCOMM
- Observed RFCOMM channel: 5
- Discovery works without Ethernet.
- Resolve the service channel dynamically in the final product.
- Authentication and application framing remain unknown.
- No Wi-Fi credentials transmitted.
- RFCOMM is the primary provisioning research path.

## BLUETOOTH-RFCOMM-HANDSHAKE-20261208

Verified:
- Direct Linux RFCOMM socket connection works.
- No libbluetooth dependency required.
- No Ethernet connection required.
- Camera initiates a seven-byte application message.
- Observed message: 55 04 00 38 00 00 C4.
- Repeated connections can time out or reset.
- Upright/inverted setup refresh followed by SDP
  discovery restored RFCOMM communication.

Unverified:
- Application frame format and checksum.
- Authentication and encryption.
- Wi-Fi provisioning command identifiers.
- Credential transfer and association confirmation.

No application commands or credentials transmitted.

## 2026-12-09 — Dual-camera local wireless onboarding

- Implemented dynamic RFCOMM channel resolution using the advertised
  Netatmo SDP service UUID.
- Physically provisioned two cameras independently using Bluetooth
  Classic, WPA2-AES, and a hardware access point.
- Both cameras advertised the same Bluetooth address. Bluetooth
  address alone is insufficient for physical camera identification.
- Both cameras obtained DHCP addresses and advertised HomeKit
  endpoints across routed networks.
- Existing HomeKit pairing was retained.
- Initial single-camera idle test: 300/300 packets, mean RTT 10.739 ms.
- Simultaneous idle test: 300/300 packets per camera, zero loss,
  mean RTT 13.125 ms and 17.961 ms.
- Maximum simultaneous-test RTT: 114.261 ms and 168.129 ms.
- No local streaming engine was running during baseline measurement.
- Added eight automated regression tests, including all 30 valid
  RFCOMM channels.
- Hardened incomplete-session exit handling and reduced diagnostic
  disclosure after physical onboarding.

Limitations: the hardened utility requires physical retesting.
Bluetooth credential transport security, fresh HomeKit pairing,
streaming stability and glass-to-glass latency remain unverified.


## 2026-12-09 — HAP characteristic validation

Recovered the newer authenticated pairing after an older
configuration failed accessory signature validation.
Authenticated accessory inspection succeeded.

Added HTTP and per-characteristic response validation,
single-characteristic identity and cardinality checks,
missing-value detection, and endpoint operation diagnostics.

Physical camera testing exposed repeated SetupEndpoints PUT
rejection with HAP status -70412. Both streaming services
reported available and advertised identical video capabilities.
The root cause remains unresolved.

### 2026-12-09 — Wireless provisioning lifecycle

Static analysis established the Wi-Fi join power-mode field,
explicit DHCP request (0x0034, LE32 30000), network check
(0x003A, LE32 zero), and network acknowledgement
(0x003F, four-byte status).

The independent provisioning implementation now executes
join, explicit DHCP configuration, and network check.
Default power saving remains the default; no-saving is
available as an experimental configuration.

These additions have synthetic regression coverage but
have not yet been validated against physical cameras.

Authenticated HomeKit SetupEndpoints writes returned
status -70412 on both routed and same-subnet connections.
Both advertised streaming services reported available
and Active=1. Cross-subnet routing alone therefore does
not explain the rejection.

Camera activation, network release, and acknowledged
Bluetooth termination remain separate research topics.

### Persistent engineering testbed

Introduced a local recovery journal, exclusive controller lock,
atomic state persistence and production restoration orchestration.

Live read-only checks verified existing experimental infrastructure,
production configuration fingerprints, protected video decoding
and unique cleanup selectors.

Physical restoration has not yet been accepted.

### Testbed physical restoration — 2026-12-09

Completed physical production restoration from an
adopted two-camera wireless testbed.

One camera experienced delayed streaming recovery.
Layered diagnostics confirmed eventual native and
enhanced media delivery without power cycling or
additional service restarts.

Resumed restoration verified production media,
removed experimental infrastructure and verified
production media again.

The recovery journal retained 53 entries.

## 2026-12-09 — Hubless HomeKit remote access research

Verified local HomeKit operation and direct TCP connectivity
through two WireGuard implementations. Remote native HomeKit
operation was not demonstrated.

Completed synthetic unicast mDNS, multicast mDNS and
conventional DNS-SD experiments. Restored production
accessory, router and DNS configurations.

Research suspended with explicit evidence limitations.

See [HomeKit VPN research](RESEARCH-HOMEKIT-VPN.md).

### Onboarding integration preflight
Added explicit disposable-network confirmation and byte-length checks to the
experimental Bluetooth provisioner, plus a read-only testbed plan gate.
No runtime binaries or production configurations changed. GUI integration,
Rust Bluetooth transport, packaging rebuild and physical acceptance remain open.

### Private product integration attempt
Built the shared Rust source at version 0.1.1 with the native browser backend
and private session-file changes. Rust tests (25), Bluetooth protocol tests
(28) and testbed tests (25) passed. The retained Docker and Linux packages
remain the earlier 0.1.0 application payload / 0.1.1 image checkpoint; they
were not rebuilt because Docker launch still bypasses the GUI, the native
backend retains external timeout/kill dependencies and omits Apple Home routes,
and Bluetooth provisioning is not integrated into the product. A Go patch
adds SRTP session cleanup and startup rollback with focused upstream tests;
the payload binary still requires a source rebuild before adoption. The
physical acceptance sequence is documented but not run. No production service,
router or camera was mutated.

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

The history already contained `6617642` (two-camera RFCOMM evidence), `b6ffd2d` (Ethernet and wireless checkpoint), `50fe472` (playback state and Opus compatibility), and `695bc17` (pairing recovery and SRTP lifecycle work). The shared controller builds on them and keeps one go2rtc engine and the existing audio filter.

A discovery-based pair identifies the selected device again before using its PIN. Saved HomeKit authorization follows the advertised identity across address changes and is verified via HAP. Existing playback uses the same player after pairing or import. The default scratch image starts the controller and publishes a non-secret loopback URL. The private link comes from `gui-link`.

An isolated synthetic camera passed discovery, pairing, reconnect, RTSP import and decoded H.264 and Opus. The first decode attempt used FFmpeg's `null` output with its default video encoder, which the compact build omits. The test now counts actual decoded audio and video frames using ffprobe.

USB is a documented vendor computer setup transport. A bounded static inspection of the Windows installer and the macOS binary found Windows HID/SetupAPI imports and macOS HID input callback and report-write symbols. The protocol payload, peer authentication, credential protection and supported firmware variants remain unknown. No camera was enumerated on USB or moved into provisioning mode. [Netatmo setup procedure](https://helpcenter.netatmo.com/hc/en-us/articles/360021431951-How-to-install-the-Smart-Indoor-Camera)

The compact module patch preserves the existing runtime module set. Focused patches passed Go tests for HomeKit, HAP, SRTP, Opus codec selection and YAML persistence. The Docker root filesystem reuses compact FFmpeg, ffprobe and DeepFilterNet from the existing private candidate.

Final artifacts were built from controller revision `37a70c869464e6bc65c4387bfea1f60b31007db3`. The expanded Docker regression transferred the synthetic HomeKit pairing into a second controller and decoded both original and enhanced streams. The packaged native binaries passed an independent Fedora Linux AMD64 test with RTSP import, decoded video and audio and clean shutdown. Existing Firefox negotiated WebRTC with the synthetic container feed and the media engine recorded sends of H.264 and Opus packets. Physical playback and subjective audio acceptance remain open.

Docker archive SHA-256 `c519d6fffc36d9f3469270e3390152d4bccf07c65f3bdd4d364efc293d1eb60c`. Native archive SHA-256 `781de3e921416a83e729c89abc89956770cf48dccdd488b56e639b0e9569a4d7`. The Docker archive carries the exact controller and packaging revisions and a checksum for the staged rootfs manifest. The compact FFmpeg and DeepFilterNet dependencies were retained from the private comparison candidate. No production service or camera was changed.

### GUI production-polish pass (source implementation)

Navigation now opens on Cameras; the installation checks moved to Settings and retitle themselves "Prepare your computer" only while the service is not running. The "Early access" tag, preview wording, the player's engineering disclaimer and the capability line were removed from primary views; the capability line moved under Support tools. Onboarding is a single "Add a camera" control that reveals the existing four methods (existing connection, Ethernet/LAN, Bluetooth, USB); it opens automatically when no camera is configured. Camera cards use an SVG icon and a status chip. Session storage key renamed `welcome-session` with read fallback to the old key. No API, pairing, streaming or vault behaviour changed.

Verification: `node --check` and `cargo build` pass; a headless Firefox capture confirmed the new shell (header, nav order, footer). Screens past the session check (Cameras, Add camera flow, Settings) have not been inspected, and no browser playback or physical acceptance was run for this change. Not yet done: screenshot regression test, feature inventory and regression matrix updates, CHANGELOG entry.

### Verification of the GUI polish pass

`cargo test` (36), `node --check`, Python compilation and shell syntax pass.
The Cameras, Add camera and Settings screens were not inspected: no browser
driver was available. No Docker run, browser playback or physical camera
acceptance was performed. The `/api/bluetooth` route forwards to an optional
host helper and has not been exercised.

## 2026-12-10/11 — Physical Entrance run, GUI v2 slice, compact image

### Physical (Ethernet, patched compact go2rtc, fresh pairing of Entrance)
- SetupEndpoints was accepted; no `-70412` on Ethernet. The Dec 9 `-70412`
  was not reproduced and remains unexplained (it belongs to the
  Bluetooth-provisioned state or to stale sessions; unproven).
- The camera transmitted SRTP (≈3.2 Mbps video, 87 kbps audio) to the
  controller. The router dropped it: only a production rule allowed
  camera→production controller:8443, none allowed camera→controller. Evidence: router torch on
  the camera VLAN ingress, nothing on the controller VLAN egress, media within
  seconds of a scoped temporary accept rule. This is the cause of the
  "loading, then RTC, no video" symptom, not an engine fault.
- Decoded 1920x1080 H.264 (~24 fps) and Opus 48 kHz, original and enhanced
  (232–237 frames / 10 s). Operator confirmed browser video and enhanced
  audio, then original audio after the Opus rate fix, and the light switch after
  the UI fix. The LED colour effect of HAP characteristic 21D was not confirmed;
  the red "monitoring" LED may be driven by another characteristic.

### Fixes (source + unit + physical read-back)
- Monitoring light: helper was never packaged and the native GUI used the
  external `timeout` binary (absent in scratch). Replaced by an in-process
  bounded wait and by `go2rtc camera-led` (no separate binary). Protocol
  write/read-back verified on hardware.
- Original audio in WebRTC: HomeKit Opus is offered at 8/16/24 kHz while
  browsers signal 48 kHz; the earlier compatibility patch only matched 48 kHz.
  `welcome-local-opus-rate.patch` widens it with a unit test.
- Switch UI loaded state only when a details element opened and stayed
  disabled after a failed read; it now reads on render and retries.

### Failed experiments (do not repeat)
- **Single-engine Apple Home accessory.** go2rtc serves HAP on its API
  listener (loopback) and advertises that port. An iPhone cannot reach it, the
  accessory appeared in the camera list and a pairing was sent to it, leaving a
  `prepared` journal that blocked pairing. The native route is disabled until a
  separate HAP-only endpoint exists. The stale journal held no camera
  credentials (stage `prepared`) and was removed; the old config was backed up.
- **RouterOS array values with `;`.** `;` is a statement separator; setting
  `mdns-repeat-ifaces=a;b;c` truncated production mDNS repeat to one VLAN for a
  few minutes before it was restored. Arrays use commas; the testbed now reads
  back and compares the list.
- A synthetic RTSP source for parser testing failed (host ffmpeg lacked the
  encoder); the parser is covered by unit tests on ffmpeg's output format.

### Footprint reduction (measured, uncompressed regular files)
61.79 MB → 41.70 MB. See OPTIMIZATIONS.md. Physical media was not re-run on the
compact image (camera was reset); synthetic filter-chain, startup and shutdown
checks passed.

### Testbed Wi-Fi
`./scripts/testbed wifi on|off|status` creates and removes the disposable
2.4 GHz WPA2 `disposable-net` network using the testbed.toml names and
ownership comment. Verified on the live router: all objects created, rules at
the top of both chains, SSID visible on channel 6, and a clean `off`. No client
(camera) has joined it yet.

### Guided onboarding slice (2026-12-11)
Added helper `wifi-scan`, controller `/api/reach` and `/api/remove` (credentials backed up, never discarded), and rebuilt the Add screen as a find → Bluetooth → Wi-Fi → password → join → PIN flow with exact one-line instructions and subnet advice. Router check showed the reset camera's lease bound but ARP incomplete, so "no route to host" was the host failing ARP, not a firewall fault. The steady red LED the user saw is night vision, not connectivity or monitoring; earlier LED conclusions drawn in a dark room are unreliable.

### Finding: `-70412` after Bluetooth setup tracks camera orientation (2026-12-11)
Two Bluetooth→Wi-Fi onboardings on the isolated test network gave repeated
SetupEndpoints `-70412` for as long as the camera stayed upside down (its setup
mode per the NSC01 manual). Within seconds of turning it right side up, video (1080p
H.264) and audio decoded (verified by the in-app check). The earlier "power cycle fixed it"
observation coincided with the camera being set upright. Two observations,
not an isolated variable test; internet access was absent in both, so that
hypothesis is not excluded. The onboarding flow now tells the user to turn the camera
right side up after the Wi-Fi step. The first-run monitoring light is switched off after
verified video (default off).

### Reconnect and browser approval (2026-12-11)
A camera re-run through Bluetooth setup without a reset stayed paired to this controller with the same identity as the private backup, so "wait for a ready camera" never completed. Discovery now matches identities against configured entries and removed-entry backups and offers Reconnect (credentials reused, address rewritten). Browser access: persistent 0600 key plus code-based approval from a trusted browser.

## 2026-12-11 Dependency vulnerability audit and dual licensing

- Rust controller (`cargo audit`, RustSec 1,640 advisories): 0 vulnerabilities; serde, serde_core and serde_derive 1.0.229 were yanked and are now 1.0.230.
- DeepFilterNet plugin lock (`vendor-src/compact-audio/Cargo.lock`): 0 vulnerabilities; 9 "unmaintained" notices (zvariant, zbus_names, paste, instant, derivative, humantime, anymap2, proc-macro-error) with no fixed upgrade available; accepted, they sit behind the plugin's inference path and are not network-facing.
- go2rtc binary (`govulncheck -mode=binary`): 2 reachable vulnerabilities in golang.org/x/net 0.63.0 (GO-2026-7051 IDNA CPU use, GO-2026-7052 HTTP/2 trailers). Fixed by building with x/net 0.64.0 (x/crypto 0.60.0); rescan: none found.
- FFmpeg 7.1.6, libopus 1.5.2, glibc 2.41-12+deb13u5: no scanner covers these; a web search found no advisory that names 7.1.6 specifically, and newer advisories concern decoders and a Vulkan path this build does not contain (h264, hevc, opus, aac only). NOT verified by a scanner; recorded as a residual risk.
- Licensing is MIT OR Apache-2.0; THIRD_PARTY_NOTICES.md is generated; the image carries /licenses.
- install.sh/stop.sh work with Docker or Podman and pull the image from ghcr.io before falling back to a local tarball.
- Verified: new image, live camera: H.264 1920x1080 and Opus 48 kHz decode; Bluetooth helper Wi-Fi scan returns 10 networks; 43 controller tests pass.

## 2026-12-11 Native macOS port, step 1 (controller)

- GitHub's macOS 15 arm64 runner (`.github/workflows/macos.yml`, manual) builds the controller and ran the tests: first run 41/42 (the port-in-use probe passed on BSD because a wildcard bind succeeds beside a loopback listener); after adding a loopback connect probe, 43/43 pass.
- Replaced Linux-only pieces: process ownership check (`lsof` instead of /proc), user identity (`/usr/bin/id`), plugin file name (`.dylib`). The native controller now accepts macOS.
- go2rtc (with the recorded patches) cross-compiles for darwin arm64 and amd64 (CGO off); not yet run on a Mac.
- NOT done: FFmpeg for macOS, the DeepFilterNet plugin for macOS (and its clean-source recipe, still an open acceptance item on Linux), packaging, the macOS Bluetooth helper, the installer's native branch, and any run on real Mac hardware.

## 2026-12-11 macOS preview release v0.1.1-preview (public repo)

- Packages built by `.github/workflows/macos.yml` (run 48748041780, source 7753de43) on macos-15 (arm64) and macos-15-intel: controller, go2rtc (scripts/build-go2rtc.sh, Go 1.27.5, govulncheck clean), FFmpeg 7.1.6 without LADSPA/libopus (build/ffmpeg/build-macos.sh), ad-hoc signed. Start-up smoke test of all three binaries passed in CI.
- Enhanced audio is OFF on macOS by explicit user approval (plugin not yet built for macOS); the plugin became optional in the controller.
- Published as a pre-release on the public repository with SHA-256 files; anonymous download and checksum verified.
- NOT verified: installation, LaunchAgent, Applications icon, camera discovery, pairing and video playback on a real Mac; macOS "Local Network" permission prompt behaviour; Bluetooth.

## 2026-12-11 Discovery held the management lock (found on the first Mac trial)

- Symptom: `netatmo-local discover` (doctor.sh) failed with "Another management command is running" while the GUI was open. Cause: `/api/discover` held the management lock for the whole network discovery (several seconds, repeated by the page), so any other management operation, including pairing and removal, could be refused meanwhile. Fix: the lock now covers only reading the configuration. Not reproduced with a pairing attempt; verified by build, 45 tests and doctor.sh on Linux.
- doctor.sh check 3 now asks the running app (private key kept inside the script, never printed).

## 2026-12-11 Guided factory reset in the Add screen (F029)

- Source of the steps: Netatmo help article "How can I reset my Smart Indoor Camera?" (helpcenter.netatmo.com, article 360021184992). The page returns HTTP 403 to automated fetches and was not worked around; the user pasted the text. Steps: turn the camera upside down (light blinks green); remove the micro SD card and wait for red; reinsert it (five fast red blinks, twice); leave it powered until green (up to 2 minutes). The article states a factory reset deletes all data and configuration and formats the SD card. The user confirmed the SD-card step worked on this camera earlier.
- The card appears only when a camera is found that is paired and not configured here, and no ready camera exists. The app never performs a reset; it only instructs.
- Added step "turn right side up" is ours (an inverted camera stays in setup mode, see the -70412 findings).
- Not verified: the card on a real Mac screen; the article names the Smart Indoor Camera, which is the same product line as the original Welcome per the user's experience, not per Netatmo's page.

## 2026-12-11 First Mac pairing: video blocked by the router (found, not yet fixed on the router)

- Mac (network A) paired the camera (network B) over Ethernet; discovery, name and PIN worked. Video never arrived. Read-only router check: forward rules allow the camera's UDP 8443 only to the ThinkPad and to Frigate, nothing to the Mac, so the camera's SRTP is dropped between VLANs. The "different networks" advice was correct; the failure text said "turn it right side up", which was misleading in this case.
- GUI change: when computer and camera are on different networks, the failure text says the video cannot reach this computer and the router must allow camera -> computer UDP 8443, and the details open by default. Not released yet.
- Router rule needed (requires the owner's approval before any change): accept udp, src the camera, dst the Mac, camera network -> computer network, dst-port 8443.
- 2026-12-11: with the owner's approval, added the router rule "TEMP welcome-local test video entrance" (accept udp the camera -> the Mac, camera network -> computer network, dst-port 8443), placed before the ThinkPad rule. Temporary: remove when the owner says so (`/ip firewall filter remove [find comment="TEMP welcome-local test SRTP entrance to MacBook"]`).

## 2026-12-11 Release instead of reset when moving a camera between computers

- Problem (user): a camera belongs to one controller, so moving it between the ThinkPad and the Mac meant a factory reset (SD card formatted) every time. Cause: Remove only forgot the camera locally and left the pairing on the camera.
- Change: `/api/remove` first asks the camera to delete this computer's pairing (the engine's authenticated HAP RemovePairing, `DELETE /api/homekit?id=`), and only forgets the entry here once the camera confirms (or advertises itself as unpaired). Credentials are written to a private backup first and the backup is deleted again if the release fails, so nothing is discarded. `force` removes an entry whose camera does not answer (reset, off, gone).
- Verified: synthetic test (unreachable camera refused; forced removal backs up first). NOT verified: unpairing a real camera.
- Also: reset card redesigned (light-colour steps), "Waiting for camera…" and "Searching…" text removed everywhere (layout no longer shifts), player falls back from WebRTC to MSE, docs/DESIGN-PRINCIPLES.md added.

## 2026-12-11 Release failed with "Invalid local configuration mapping"

- Found by the user on the Mac. After the camera confirmed the unpair, the engine rewrote its config and left the emptied `streams:` section as null; our reader accepted only a mapping, so forgetting the camera failed.
- Fix: an empty (null) section is treated as an empty mapping on read and write; a unit test covers it. The synthetic test could not catch it because it never reaches a real unpair. Physical acceptance still pending.

## 2026-12-11 macOS enhanced audio and Bluetooth Wi-Fi setup (0.1.7-preview)

- Enhanced audio: the plugin is now reproducible from clean source (`scripts/build-df-plugin.sh`: pinned DeepFilterNet commit + patch, compact adapter, C kernels and graphs, three weight files checked against `model.sha256`, bitflags 0.8.2 verified by registry hash and patched). Recovered the weight files (hash-verified) from the original build tree into `vendor-src/compact-audio/weights/`. On Linux the new build gives bit-identical output (max sample difference 0) to the shipped plugin on a noisy test signal. FFmpeg for macOS now builds with the LADSPA loader and a static libopus 1.5.2 (ladspa.h from LADSPA SDK 1.17, hash pinned). CI checks the filter really reduces noise.
- Bluetooth: `helper-macos/welcome-bluetooth.swift` speaks the camera's framed protocol over IOBluetooth RFCOMM (scan, camera Wi-Fi scan, join + DHCP + network check), same socket interface as the Linux helper, own LaunchAgent, Bluetooth usage text embedded in the binary. Frame encoding matches the Linux test vector (CI self-test). NOT verified against a real camera.
- Reset card: no longer appears at once for an unrelated paired camera; waits a few passes, lists every paired address, and says a just-released camera can take a minute to appear.

## 2026-12-11 macOS Wi-Fi setup confirmed on hardware (0.1.14 to 0.1.19-preview)

- Root cause of the Mac helper giving up after about 2 s: the wait loop called its completion check a second time after the loop ended, and that check consumed the camera's greeting, so the result was overwritten with nothing. The camera sends it about 2 s after the channel opens. Fixed by one check per iteration.
- Wi-Fi list: the computer lists networks (as on Linux); the camera only needs a name and password. A short-lived experiment listing only networks the camera can see was reverted because it made the Mac behave differently from Linux. Join request bytes were compared with the Linux script and are identical.
- Joining works end to end on a real camera: association, DHCP and network check all pass. A join to one network was refused by the camera (code 16) before a name check existed; the same camera later joined it, so that failure is unexplained and was not reproduced.
- The GUI mapped any error containing "password" to "must be 8 to 63 characters". That text was wrong for camera refusals; it now shows the helper's real message.
- Pairing after setup was blocked by a stale "prepared" pairing record left by an attempt made while the camera was on a network the computer could not reach. The camera advertised itself as unpaired and with the same identity, so the record was moved aside by hand (not deleted) and pairing then worked. TODO: have the app detect this itself and offer to clear it.
- Video from the camera to the Mac crossed two networks once the router allowed the computer to talk to the camera (TCP 5001, UDP 8443 back, and mDNS forwarded into the camera network). First playback was confirmed by the user on the Mac. Router-specific values are kept out of the repository.

## 2026-12-11 What the first Mac hardware run taught us

- Finding the camera is the fragile step. macOS Bluetooth needs the Mac's known devices read first, one nearby search of about 10 s, and the search listener kept alive (the framework holds only a weak reference to it). Each of these was found by failing on real hardware.
- A completion check that consumes its result must be called once per loop iteration. Calling it again after the loop silently threw the camera's first message away.
- Show the camera's own view when something fails. The error "the camera cannot see X; it sees A, B, C" found the cause in one attempt where a generic message had cost five.
- Never map a whole class of errors to one friendly sentence. "Password" appearing in a camera refusal produced a wrong "8 to 63 characters" message.
- The computer and the camera may be on different networks. Pairing, mDNS discovery and video each need their own router rule (TCP 5001 to the camera, UDP 8443 back to the computer, mDNS forwarded). The app should say which one is missing.
- A pairing started over an unreachable network leaves a "prepared" record that blocks every later pairing, by design. The camera's own advertisement (unpaired flag and identity) proves the record is stale.
- Camera Wi-Fi power saving makes latency to the camera jumpy (4 ms best, 450 ms worst) while the stream into the router stays steady; this is the leading suspect for the occasional stop-and-jump seen on both Mac and ThinkPad.

## 2026-12-11 Smoother setup (unreleased)

- A stale "prepared" pairing record is moved aside automatically, but only when it is at least five minutes old and the same camera is advertising itself as unpaired. It is never deleted, and an authenticated record (the camera did accept) is never touched. Unit-tested for the record parsing; the move itself is not yet exercised on hardware.
- The Bluetooth log keeps frame bytes and neighbouring network names out by default; create `~/.welcome-local/debug-bluetooth` to turn the detail back on when reporting a problem. The GUI still lists the camera's networks when the chosen one is missing.
- `./doctor.sh` on a Mac reports whether the macOS firewall is on and what to allow.
- Opt-in Wi-Fi "no saving" power mode for the next camera setup on a Mac: create `~/.welcome-local/wifi-power-no-saving` first. Default unchanged. Untested on hardware.
- The Welcome app gets the same icon as the page header (built at install time with macOS tools).

## 2026-12-11 — Frigate host deployment and test-network teardown
Welcome Local ran in Docker on a Frigate container host (host networking, its own named volume),
with a forwarder bound only to the Docker bridge so the Frigate container could read the streams.
Lessons: (1) a forwarder must not use the engine's own port, or the engine refuses to restart once a
camera exists; (2) the printed Frigate address must come from the Frigate container's network, not the
default bridge; (3) a camera moved from Wi-Fi to Ethernet is followed by the engine through its mDNS
announcement even while the saved source still holds the old address (verified across a restart);
(4) importing an existing pairing needs the camera announced to the machine, so mDNS must be repeated
into the camera network. Terminal commands added: `pair.sh` (pair), `--show`, `--import`, `--release`.
The disposable test network (SSID, bridge, DHCP, TEMP rules) was removed after both cameras were back on
the camera VLAN; a router export was saved first. Real 1080p H.264 + Opus verified from inside the
Frigate container before and after moving the camera and after a restart.

### Wi-Fi setup moved into the program (2026-12-11)
The first terminal Wi-Fi client was Python on the host. It was replaced by `netatmo-local wifi-setup` (Rust)
so Linux and Mac share one implementation and neither needs Python: on Linux it runs in the container and
reaches the host helper through the socket the installer already mounts; on a Mac it is the native binary
talking to the Mac helper. The helper protocol (one JSON line: scan, wifi-scan, join) was not changed.

## 2026-12-11 — Windows removed from scope (owner decision)
Windows is no longer planned. Supported platforms are Linux and Apple Silicon Macs. Removed: the Windows
column of the acceptance matrix, the Windows Docker installation feature row (F038), roadmap and design-doc
plans, installer and host-check branches for Windows shells, and the public README's Windows column and idea.
Kept on purpose: licence records for dependency crates whose names contain "windows", upstream patch text,
a Tauri configuration key, and the record of a static inspection of the vendor's own Windows installer.

### Everything the page does, from a terminal (2026-12-11)
Owner decision: whatever the page can do must also be available in the terminal, equally on Linux and Mac
(people SSH into Macs). The first terminal pairing called the program's direct `pair`, which skips the page's
guards (unfinished-pairing check, stale-record move, restart handling, media verification). It was replaced by
`netatmo-local app ...`, a client of the page's own local API using the private session token, so both share
one code path. `pair.sh` became a thin wrapper. A container cannot read host files, so `import` takes the key
file on standard input there. A forwarder that listened on the engine's own port had earlier blocked engine
restarts; it now uses its own port. Mac testing without a Mac: real macOS runners (free for public repos)
run the tests, the helper self-test and the installer dry run; emulators (Darling, macOS in a VM) were
rejected: they cannot give Bluetooth or a camera, and macOS may only run on Apple hardware.

### Phone-hotspot test recipe (2026-12-11)
The owner tested Bluetooth Wi-Fi setup from the Mac page onto an iPhone Personal Hotspot with Maximize
Compatibility (2.4 GHz) instead of reconfiguring the router: it worked first time. Recorded as a safe way
for anyone to try setup. Findings: forced removal is needed when the computer has left the camera's network
(Release must reach the camera); video over a hotspot is expected to lag. Not covered: the terminal path.

### Update path for every setup (2026-12-11)
Updating the Frigate host's Welcome needed hand-given commands, and the copied `pair.sh` there lacked newer
options (the app had `release --force`, the script did not: a gap in my wrapper). The folder was copied
files, not a clone, and `install.sh` would have started a second container beside the Compose one.
Owner asked for the commands to live in the repository. `update.sh` detects the install by Compose labels
(working directory, config files) rather than guessing, reuses those exact files, and refuses to touch
anything it does not recognise. Lesson: every app option must be exposed by its wrapper and tested.

## 2026-12-13 — Linux media build

The specialized Linux build retains the existing audio filter and removes
redundant copies in H.264 assembly. Tests reproduced a queued-frame overwrite
and verified the fix. Snapshot conversion and both relay paths passed with
two cameras. See OPTIMIZATIONS.md and REGRESSION-MATRIX.md for scope.

### Offline follow-up

Reused the TLS digest library in a controller patch, evaluated a smaller
single convolution kernel, and fixed descriptor cleanup in an experimental
plugin build. The independent native packet processor and split video
path remain prototypes. See OPTIMIZATIONS.md for measurements.

## 2026-12-15 — Natural self-noise engine

Reference archives (`netatmo-fourier`, `welcome-hybrid`, `welcome-ground-truth`, `netatmo-speech-results`,
`welcome-pulse`) were extracted into a scratch directory outside Git and treated as research. The reference
scorer was reproduced first (scores match `scores.csv` to 1e-12; Entrance quiet 0.934291, Living Room 0.823950).
It counts the whole background, real room sounds included, as noise, and its 8 Hz bins are not available to a
16 ms streaming engine, so Natural is not expected to reach those figures and does not.

Built `audio/natural.c`, the page, the stream recipes and the monitoring units, then deployed to the two
cameras on the Frigate host beside the existing streams. Defects found and fixed along the way:

- The page's A/B view and "hear what is removed" were silent: they play over MP4, which carries AAC, and the
  camera's own Opus is not offered there. A/B Original is now `<camera>_natural_original`, the same path with the
  filter bypassed (same delay, codec and gain), and `_natural_removed` also offers AAC.
- 2026-12-16: after listening, the defaults were changed to a 30 dB cut limit, a 1.5 times noise over-estimate and
  a deeper, wider tone cut (see `NATURAL-VALIDATION.md`). Both fingerprints reloaded unchanged; the engine
  restarted in about two seconds.
- 2026-12-16 08:25 to 08:36 UTC: the throb canceller used `atan2f` and `hypotf`, which bind to glibc 2.43 and 2.35
  symbol versions, so the plugin did not load in the image (glibc 2.41) and both `_natural` streams were down, and
  the learners stopped, for about eleven minutes. Voice Focus, Original and Frigate were unaffected. I had not
  loaded the plugin in the image before shipping. Now `build-natural.sh` refuses a plugin that needs anything newer
  than glibc 2.34, and `package-natural.sh` loads both plugins inside the built image and removes the tag if either
  fails (checked against the broken build). The 0.1.30 Frigate stream restarts today matched my restarts of the engine:
  no disconnect of the Voice Focus restream was logged between 21:33 and 07:49.
- 2026-12-16: "Hear what is removed" is offered for Voice Focus as well as Natural and hidden on Original. The
  FFmpeg in the image cannot subtract one signal from another, so a second descriptor in the Natural library does it
  (see `NATURAL-VALIDATION.md`). Headphone listening showed the 24 Hz throb and the hiss still audible, so the
  noise over-estimate went to 2.0; the Living Room then lost loud-speech quality to the deeper tone cut at 1.7 kHz,
  so tone cuts below 3.5 kHz keep the gentle shape.
- 2026-12-16: the Living Room's learning panel showed no statistics. The plugin reads its camera id with `+ 0.5`,
  which a 32-bit float cannot hold from 2^23 up, so an odd id (Living Room's) was rounded up and the engine wrote
  its files under another name than the page read. Ids are now made even above 2^23 before they enter the recipe;
  the Living Room's learned fingerprint kept its file and was not lost.
- The saved profile was never reloaded after a restart: its checksum covered the trailing struct padding.
  It now covers `offsetof(Profile, crc)`. Earlier "restart" results had not used the saved profile and were rerun.
- A higher high-pass cost waveform fidelity at +20 dB (12 Hz kept, higher values trade it for quiet-room gain).
- The reference Wiener formula barely cut noise-only bins; the engine uses decision-directed a priori SNR.
- A confidence mapping that scaled the gain linearly was too weak; the dB depth is scaled instead.
- `log10f` linked against glibc 2.43 and would not start in the image (glibc 2.41); replaced by `logf`.
- Ring overflow when ffmpeg ran faster than real time dropped 623,616 samples into the learner as one
  stretch; a gap now resets the learner only.
- Recreating the container left the engine unstarted: the controller's port check bound `0.0.0.0`, so a
  container port published on the LAN address (Frigate's 8554 for Home Assistant) counted as "occupied".
  Frigate's watchdog logged both Netatmo cameras down from 21:09:17 to 21:11:16 UTC (about two minutes), and Frigate
  recordings were interrupted for that time. Later redeploys restarted only `local`, about three seconds each. The check is now
  loopback-only for the API and RTSP ports. The 0.1.30 container had the same latent fault.
