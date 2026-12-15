# Regression and Release Acceptance Matrix

Legend:
- PASS: demonstrated in the specified environment.
- HIST: worked in an earlier implementation.
- FAIL: known regression.
- PART: partial or synthetic evidence.
- TODO: not verified.

| Acceptance test | Linux native | Linux OCI | macOS native | macOS OCI |
|---|---|---|---|---|
| Clean installation | PART | HIST | TODO | TODO |
| Automatic service startup | PASS | HIST | TODO | TODO |
| Ethernet camera discovery | PASS | HIST | TODO | TODO |
| Original sticker PIN pairing | PASS | HIST | TODO | TODO |
| Actual original video playback | FAIL | HIST | TODO | TODO |
| Enhanced video and audio | FAIL | HIST | TODO | TODO |
| Monitoring-light On/Off | FAIL | HIST | TODO | TODO |
| Frigate RTSP integration | TODO | HIST | TODO | TODO |
| Apple Home QR and playback | TODO | HIST | TODO | TODO |
| Restart preserves pairing | TODO | HIST | TODO | TODO |
| Safe disconnect and re-pair | TODO | PART | TODO | TODO |
| Failed pairing recovery | PART | TODO | TODO | TODO |
| Multi-camera playback | TODO | HIST | TODO | TODO |
| PIN retention and visibility | TODO | TODO | TODO | TODO |
| Credential backup and restore | TODO | TODO | TODO | TODO |
| Thirty-minute playback | TODO | HIST | TODO | TODO |
| Wi-Fi provisioning | TODO | TODO | TODO | TODO |
| No Netatmo account dependency | PASS | HIST | TODO | TODO |

## 2026-12-10 — AMD64 packaging smoke checkpoint

| Check | Result | Scope |
|---|---|---|
| Retained runtime per-file manifest | PASS | 15 files, AMD64 rootfs |
| Retained OCI archive digest and structure | PASS | Existing OCI archive |
| Docker Engine image architecture and non-root identity | PASS | Linux/AMD64, UID 65532 |
| Docker startup and local API doctor | PASS | Isolated test container |
| Persistent config across container restart | PASS | Temporary Docker volume |
| Graceful Docker stop | PASS | Isolated test container |
| Shell-free go2rtc to FFmpeg RTSP process startup | PART | Synthetic H.264 producer and RTSP metadata observed |
| Decoded synthetic H.264 frames | FAIL | Known startup PPS synchronization issue reproduced |
| DEB/RPM/standalone package metadata | PASS | AMD64 artifacts built; no host installation |
| Native package upgrade/uninstall preservation | TODO | Not exercised end-to-end |
| macOS Docker Desktop discovery and media | TODO | Documentation only |
| ARM64 builds and validation | TODO | No cross-toolchains/QEMU available |

These are private testbed packaging results. They do not satisfy physical,
public-release, licence, security or complete installation acceptance.

## Mandatory automated checks

- Rust application tests.
- Complete Go engine tests.
- Targeted Go race-detector tests.
- Empty YAML mapping persistence.
- Atomic private configuration writes.
- Pairing journal validation and synthetic storage failure.
- Opus timestamp regression.
- Audio mono, stereo and concurrent processing.
- Injected audio worker failures.
- Required FFmpeg filter availability.
- GUI feature-parity checks.
- Upstream patch application from clean pinned sources.
- Dependency audit and source secret scan.
- Build and artifact checksum verification.
- Installation, upgrade and rollback testing.

Some checks exist; others must be implemented.
This document is a requirement matrix, not evidence
that every listed check has been automated.

## Physical acceptance

Use an explicitly approved test camera.
Never disrupt a working production camera to test recovery.

Verify media frames, audio, persistence, monitoring
light, safe disconnect and Apple Home integration.

Record source revision, platform, test procedure,
measured result and limitations for each acceptance run.

## 2026-12-09 — Wireless onboarding checkpoint

| Test | Result |
|---|---|
| Dynamic SDP channel resolution | Physical PASS, channel 5 |
| RFCOMM channels 1–30 | Automated PASS |
| Missing, ambiguous and invalid SDP channels | Automated PASS |
| Independent Bluetooth provisioning | Physical PASS, two cameras |
| WPA2-AES association and DHCP | Physical PASS, two cameras |
| Cross-network HomeKit discovery | Physical PASS |
| Simultaneous idle connectivity | Physical PASS, 600/600 packets |
| Hardened provisioning completion | Physical retest pending |
| Secure Bluetooth credential transport | Unverified |
| Fresh HomeKit pairing | Pending |
| Sustained dual-camera streaming | Pending |


## 2026-12-09 — HAP response validation

- Existing targeted HAP, HomeKit and SRTP tests: PASS.
- Nine response-parser cases, ten race-enabled repetitions: PASS.
- Physical authenticated accessory inspection: PASS.
- Endpoint rejection surfaced explicitly: PASS.
- Complete HTTP integration regression coverage: pending.
- Successful wireless media negotiation: BLOCKED.

### Wireless provisioning completion — 2026-12-09

| Capability | Validation | Result |
|---|---|---|
| Existing Bluetooth provisioning | Physical, prior revision | Pass |
| Power-mode selection | Synthetic | Pass |
| DHCP request serialization | Synthetic | Pass |
| Network-check serialization | Synthetic | Pass |
| Transaction acknowledgement handling | Synthetic | Pass |
| Malformed responses and rejection | Synthetic | Pass |
| Complete updated provisioning | Physical | Pending |
| HomeKit SetupEndpoints, routed | Physical | Rejected -70412 |
| HomeKit SetupEndpoints, same subnet | Physical | Rejected -70412 |
| HomeKit service availability and Active | Physical | Available, Active=1 |
| Sustained wireless playback | Physical | Pending |

### Engineering testbed

Synthetic tests cover configuration drift, missing recovery state,
dry-run behavior, disconnected cameras, failed media verification,
interrupted cleanup, restoration resume and cleanup ordering.

Physical restoration and individual router mutation recovery
remain separate acceptance requirements.

### Physical testbed acceptance — 2026-12-09

| Acceptance check | Result |
|---|---|
| Two-camera Ethernet restoration | PASS |
| Original configuration fingerprint | PASS |
| Delayed stream recovery and resume | PASS |
| Four-stream decoding before cleanup | PASS |
| Removal of 17 experimental objects | PASS |
| Production mDNS restoration | PASS |
| Four-stream decoding after cleanup | PASS |
| Persistent production-restored state | PASS |
| Automated testbed creation | PENDING |
| Sustained recording and audio acceptance | PENDING |
| Apple Home playback acceptance | PENDING |

Onboarding preflight: disposable SSID/password byte-length tests and clean/dirty
router inventory plan tests are included. These do not establish hardware or
container onboarding acceptance.

Current session verification: `cargo test --offline` passed 25 Rust tests;
`python3 -m unittest discover -s research/bluetooth -p 'test_*.py'` passed 28
tests; `python3 -m unittest discover -s research/testbed -p 'test_*.py'` passed
25 tests. These are source regression results. The new source is not packaged;
Docker GUI integration, Apple Home UI management, Bluetooth product flow,
package install lifecycle and physical acceptance remain pending.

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

### Private Linux onboarding acceptance

| Scenario | Evidence |
|---|---|
| Default non-root scratch startup, private link, shutdown and persistence | Docker Engine smoke and isolated integration test |
| Unauthorized API and wrong-origin mutation | Rejected by the running controller in `tests/onboarding-docker.sh` |
| Discovery metadata, wrong camera selection, explicit pairing consent and synthetic Ethernet path | mDNS advertisement and authenticated HomeKit test fixture |
| Stable identity and private-address validation across DHCP change | Rust relocation tests preserve the pairing fields. Physical DHCP relocation pending. |
| Recovery of saved authorization and existing RTSP import | Synthetic HAP verification and decoded H.264 and Opus on both raw streams |
| HomeKit backup import | Synthetic transfer into a new private controller verified by HAP and decoded video and audio. Physical import pending. |
| Bluetooth and USB credential submission | No endpoint on the packaged product. Bluetooth wire/session tests run with synthetic byte streams. |
| Physical media and camera-to-browser latency | Pending. Production cameras stayed in service. |

## 2026-12-10 — Onboarding GUI polish (source and unit level)

| Check | Result | Scope |
|---|---|---|
| Rust unit and integration tests (36) | PASS | Linux native source build |
| `node --check` on GUI script | PASS | Syntax only |
| Bluetooth helper and provisioner compile; Docker link script syntax | PASS | Syntax only |
| Second pairing attempt returns 409 | PART | Assertion added to synthetic smoke test; not re-run in this change |
| Cameras, Add camera and Settings screens inspected in a browser | TODO | Not inspected |
| Browser playback and physical camera acceptance | TODO | Not run |
| `/api/bluetooth` helper path | TODO | No host helper or physical camera exercised |

## 2026-12-11 — Entrance physical run and compact image

| Check | Class | Result |
|---|---|---|
| Ethernet pairing, SetupEndpoints accepted | Physical | Pass |
| Camera SRTP delivery to controller across VLANs | Physical | Pass with scoped router rule; blocked without it |
| Original and enhanced decode (1080p H.264, Opus 48 kHz) | Physical | Pass (≈24 fps) |
| Browser video, enhanced audio, original audio, light switch | Physical, operator | Pass |
| LED visual effect of characteristic 21D | Physical | Unconfirmed |
| Light read/write/read-back (21D) | Physical | Pass |
| Opus 16/24 kHz vs 48 kHz codec match | Unit | Pass |
| Native Apple accessory enable (strong PIN, once only) | Unit | Pass; route disabled (design flaw) |
| ffmpeg progress parser (video frames, audio duration) | Unit | Pass |
| Controller tests (39), testbed tests (32) | Source | Pass |
| Compact image: startup, API, stop 0.29 s exit 0 | Synthetic | Pass |
| Compact image: DeepFilterNet filter chain | Synthetic | Pass |
| Compact image: physical media, Frigate, Apple Home | Physical | Not run |
| Add camera flow in the new UI | Physical | Not run (no unpaired camera on Ethernet) |
| Footprint 61.79 → 41.70 MB | Measured | Pass for ≤43; 25 MB payload not met |
| Testbed Wi-Fi on/off cycle, router objects, SSID broadcast | Physical (router) | Pass; no client joined yet |

## 2026-12-11 — Guided onboarding slice

| Check | Class | Result |
|---|---|---|
| Wi-Fi list parser: 2.4 GHz, WPA2, named, strongest first, escaped colons | Unit (`scripts/platform/test_bluetooth_helper.py`) | Pass |
| Helper refuses to send any network except the disposable-test allowlist; password never echoed | Unit | Pass |
| Helper `wifi-scan` on the real host (nmcli) | Physical host | Pass |
| `/api/reach` (one TCP attempt, 2.5 s) reports an off-network camera as unreachable | Physical (reset camera) | Pass |
| `/api/remove` backs up pairing credentials (0600 in 0700) before deleting; rejects bad names | Synthetic (`scripts/test-remove-camera.sh`) | Pass |
| Guided flow in browser: find → Bluetooth → Wi-Fi list → password → join → discover → PIN | Physical | Not run (camera not yet put in setup mode) |
| Subnet advice shown when host and camera prefixes differ (assumes /24) | Source | Not run on hardware |
| Approve-this-browser: request, code match, allow/deny, one-time key, wrong origin rejected, no-session decide rejected | Unit (2) + synthetic API run | Pass |
| Approve-this-browser in two real browsers (normal + private) | Physical, operator | Not run yet |
| Relink: discovery reports saved-pairing match (`backup`/`moved`) for a paired camera | Physical (camera) | Pass (read-only) |
| Relink click: Reconnect without PIN, then media check | Physical | Not run |
| Fresh Docker Compose install: volume prepare, app starts, first browser auto-trusted, second needs approval | Synthetic | Pass |
| Helper lists and permits any 2.4 GHz network by default; restriction list still works | Unit | Pass |

| Release (authenticated unpair): an unreachable camera is refused, nothing changes, no stray backup | Synthetic (scripts/test-remove-camera.sh) | Pass |
| Release with `force` backs up credentials privately (0700/0600) before removing the entry | Synthetic | Pass |
| Release of a reachable paired camera returns it to "ready" without a factory reset, then it can be added on another computer | Physical | Pending (first: Mac, then ThinkPad) |
| Mac: Wi-Fi setup over Bluetooth (list, join, DHCP, network check), then pairing and video on a different network from the computer | Physical (Apple Silicon Mac, real camera) | Pass 2026-12-11 |
| Stale "prepared" pairing record is moved aside when the same camera advertises as unpaired (record parsing) | Unit | Pass |
| Stale pairing record: automatic move on a real camera | Physical | Pending |
| Mac: enhanced audio (DeepFilterNet plugin through FFmpeg) plays and sounds clean | Physical (Apple Silicon Mac) | Pass 2026-12-11 by listening; CPU use not measured |
| Camera Wi-Fi latency over a router hop: minimum 4 ms, average 68 ms, worst 239 ms (0 % loss) with the default power-saving mode; playback judged snappy by the user | Physical, one 15-packet ping | Recorded; "no-saving" mode not yet compared |
| Terminal Wi-Fi setup (`netatmo-local wifi-setup`, `pair.sh --wifi`) | Unit (6, fake helper) + partial physical (real helper scan, image run with the installer's mounts) | Pass; join on a camera in setup mode and the Mac run pending hardware |
| Terminal workflow (`app list/show/release/import`, `pair.sh`) | Unit (9, fake app) + partial physical (real app on Linux: list, show, refused release, bad file) | Pass; real pair/import/release and Mac pending hardware |
| Mac page: Bluetooth Wi-Fi setup of a camera onto a phone hotspot (2.4 GHz, Maximize Compatibility), then pairing | Physical (Apple Silicon Mac, owner-run) | Pass 2026-12-11 (owner: worked first time); video lag over the hotspot is expected and was not measured. The terminal `wifi-setup`/`pair.sh --wifi` path was not what was run |
| `update.sh` (Compose / one container / none) | Synthetic (fake docker, CI) | Pass; real update pending (the equivalent manual compose pull + up was run on the Frigate host 2026-12-11 and the new app served) |

### Linux amd64 media build, 2026-12-13

- Controller (66 tests), relay recovery (3), Bluetooth helper (4) and installer/update dry runs passed.
- H.264 sequence wrap, dropped fragments, retained frames, Opus timing and SRTP lifecycle passed.
- Synthetic 1080p24 test decoded 192 frames and 400 enhanced audio packets in eight seconds.
- Two physical cameras delivered video and stereo Opus to recorder and Apple relay readers. JPEG conversion passed for both.
- End-device playback, new pairing, radio provisioning, light control and sustained display latency remain hardware acceptance items.

### Offline media experiments

The acceptance runner checks controller behavior, helper framing,
installation dry runs, invalid light commands, decoded RTSP picture
identity and packet timing, then WebRTC reception. Go race tests cover
split relay delivery and cleanup. The synthetic speech comparison still
shows different peaks. No production switch to native audio is approved
by these tests.

## Natural engine (2026-12-15)

| Acceptance test | Linux OCI | Evidence |
|---|---|---|
| Bypass equals input delayed 256 samples | PASS | `tests/test_natural.py` |
| Finds an unannounced tone and 24 Hz throb | PASS | `tests/test_natural.py`; real recordings find 6404 Hz and 24.0 Hz (entrance), 24.0 Hz (living room) |
| Reduces the learned whine by 6 dB or more, keeps an unrelated 700 Hz tone within 1.5 dB | PASS | `tests/test_natural.py` |
| Fingerprint survives a restart; file 0600 and under 30 KB | PASS | `tests/test_natural.py`, and on the live host across a container recreate |
| Damaged file set aside, previous copy used, or fresh start | PASS | `tests/test_natural.py` |
| Digital silence never learned | PASS | `tests/test_natural.py` |
| Normal speech correlation of at least 0.999 | FAIL | 0.9977 and 0.9970 above 40 Hz at +20 dB; see `docs/NATURAL-VALIDATION.md` |
| Environmental sounds within 0.5 dB | PART | cricket, alarm, whisper within 0.9 dB alone; rain 1.4 to 2 dB at 0 dB; footsteps 1 to 2 dB; a 50 Hz hum at 0 dB 9 dB |
| Original, enhanced, RTSP, Frigate detect and record, A/V sync | PASS | live probes 2026-12-15: both cameras 5 fps in Frigate, h264 plus opus and aac present |
| HomeKit and WebRTC after redeploy | TODO | the apple service was not restarted; not re-tested |
| Overnight learning from 01:00 to 04:00 | TODO | running; compared by the 06:30 UTC report |
