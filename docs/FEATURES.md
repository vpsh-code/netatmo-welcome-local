# Canonical Feature Inventory

Status is historical evidence, not a blanket claim of
support across every platform.

| ID | Capability | Evidence / current status |
|---|---|---|
| F001 | Local HomeKit PIN authentication | Physical Ethernet test passed |
| F002 | Cloud-independent Ethernet onboarding | Physical test passed |
| F003 | Automatic mDNS camera discovery | Native test passed |
| F004 | Original camera video and audio | Previously working; native regression |
| F005 | Enhanced audio stream | Previously working; native playback blocked |
| F006 | Monitoring-light On/Off | Previously working; native GUI regression |
| F007 | H.264 video passthrough | Previously working |
| F008 | DeepFilterNet noise removal (the experimental camera-noise filter is in `audio/`) | Live-feed test on two cameras, 2026-12-15 |
| F009 | Microphone volume enhancement | Previously working |
| F010 | High-pass filter, limiter and compressor | Previously working |
| F011 | Corrected Opus timestamp pacing | Regression tests passed |
| F012 | Low-latency media pipeline | Previously working; baseline needs measurement |
| F013 | RTSP integration with Frigate | Previously working |
| F040 | AAC and Opus on enhanced streams (sound in Frigate on iPhone and iPad) | Server-side codec probes and recordings on two cameras; playback on Apple devices pending |
| F014 | Virtual Apple Home camera | Previously working |
| F015 | Apple Home QR generation | `apple-home-qr` computes it offline from the saved setup. The page (Apple Home panel, Linux and Mac) and `./pair.sh --apple NAME` or `--apple all` (Docker) both prepare, start the service and show it. Verified end to end on Linux without an iPhone; physical iPhone and Mac checks pending |
| F016 | Monitoring-light event diagnostics | Previously implemented |
| F017 | Automatic native port allocation | Native test passed |
| F018 | Automatic service startup | Native test passed |
| F019 | GUI camera discovery and onboarding | Native test passed |
| F020 | Manual camera connection | Implemented; acceptance pending |
| F021 | Authorized RTSP import | Implemented; acceptance pending |
| F022 | Original/enhanced audio selection | GUI implemented; playback blocked |
| F023 | Private atomic configuration storage | Unit tests passed |
| F024 | Empty YAML mapping persistence | Regression tests passed |
| F025 | Durable pairing journal | Unit and synthetic recovery tests passed |
| F026 | Authenticated pairing recovery | Implemented; physical validation pending |
| F027 | PIN retention and Show/Hide | Implemented; acceptance pending |
| F028 | Safe physical disconnect (Release) | GUI Release asks the camera to delete this computer's pairing; credentials backed up first; "Remove anyway" only if the camera does not answer. Synthetic test passes; physical acceptance pending |
| F029 | Guided factory reset | Shown in the Add screen when a camera is already set up with something else; steps from Netatmo's help article "How can I reset my Smart Indoor Camera?" (text supplied by the user; the page blocks automated access) |
| F030 | Restart and stop service controls | Native test passed |
| F031 | Diagnostics and operation logs | Native test passed |
| F032 | Multiple-camera playback | Acceptance pending |
| F033 | Version and provenance information | Implemented; refresh required |
| F034 | Credential backup and migration | Planned |
| F035 | Bluetooth Wi-Fi provisioning | Research required |
| F036 | macOS native installation | Planned |
| F037 | macOS Docker installation | Acceptance pending |
| F039 | Linux native installation | AMD64 DEB, RPM and standalone artifacts built; install lifecycle acceptance pending |
| F040 | Linux OCI installation | AMD64 scratch-runtime image passed Docker Engine startup/API and persistence smoke; camera playback acceptance pending |
| F041 | Camera rename and lifecycle management | Acceptance pending |
| F042 | Independent virtual Apple Home reset | Required; acceptance pending |
| F043 | Terminal Wi-Fi setup over Bluetooth (`netatmo-local wifi-setup`, `pair.sh --wifi`), same code on Linux and Mac | Unit tested (fake helper) and real-helper scan verified; join on a camera in setup mode pending hardware |
| F044 | Terminal workflow (`netatmo-local app ...`, `pair.sh`): list, pair, show, import, release, restart; Frigate bridge forwarder | Unit tested (fake app) and run against a real app on Linux; hardware pairing/import/release and Mac pending |

Features must not disappear during interface, engine,
dependency or packaging changes.

Extend this inventory when discovering additional
capabilities in historical source.

## 2026-12-09 — Wireless provisioning progress

Research utility supports dynamic SDP-based RFCOMM resolution,
independent Wi-Fi scanning and WPA2-AES association. Two physical
cameras successfully onboarded. Production GUI integration and
secure provisioning remain pending.


## HAP protocol diagnostics

Characteristic response validation and operation-specific
endpoint diagnostics implemented and physically exercised.

### Experimental wireless provisioning completion

- Configurable Wi-Fi power mode: default or no-saving.
- Explicit DHCP configuration after association.
- Network check with validated acknowledgement.
- Bounded transaction processing and rejection handling.

Physical validation of these additions is pending.

### Engineering testbed controller

Persistent adoption, status reporting, restoration planning,
production fingerprint verification and resumable restoration
are implemented. Physical restoration acceptance and automated
testbed creation remain pending.

### Testbed physical restoration acceptance

PASS on 2026-12-09 for an adopted two-camera testbed.
Both cameras returned to production Ethernet, all four
production streams decoded successfully, and all 17
identified experimental router objects were removed.

Automated creation remains pending. See TESTBED.md
and TESTBED-CLI.md.

## 2026-12-10 — Private AMD64 packaging checkpoint

The verified 54.7 MB scratch runtime was reused for Docker and
native AMD64 packages. The Docker Engine image starts as UID 65532,
initializes private persistent configuration, and passed bounded API,
restart and graceful-stop checks. Native DEB, RPM and standalone
archives were generated from the same retained runtime. These are
artifact-reuse results, not clean source rebuilds or full install,
upgrade and uninstall acceptance. See PRIVATE-TESTBED-RELEASE.md.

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

### Shared Linux onboarding

| Workflow | Available path | Verification |
|---|---|---|
| Existing connection | Discover and match saved HomeKit identity, reuse paired authorization after DHCP changes, import authorized HomeKit or local RTSP, open the player | Synthetic reconnect and both authorization imports passed. Physical HomeKit import and live DHCP relocation still need acceptance. |
| Ethernet / LAN | Discover through mDNS, display camera details, authorize with a physical PIN and open the selected stream | Synthetic HomeKit pairing and decoded media passed. Physical re-pairing was outside this run. |
| Bluetooth | Explain unavailable provisioning without collecting credentials | Prior disposable-credential association and DHCP evidence. Secure transport and GUI adapter remain open. |
| USB | Explain unavailable provisioning without collecting credentials | Official installers show a USB HID transport clue. Report format and security remain open. |

### Onboarding GUI consolidation (2026-12-10)

Single "Add a camera" entry point with existing connection, Ethernet/LAN,
Bluetooth and USB methods; per-camera pairing status; capability reporting
for the optional Bluetooth host helper. Source and unit tested only. Screen
inspection, Bluetooth helper and physical acceptance pending. USB unavailable.
| F045 | `update.sh`: one update command for Mac, one-container and Docker Compose installs; `pair.sh --release NAME --force` | Dry-run tested (fake docker); real run pending |

### Linux media delivery, 2026-12-13

H.264 passthrough keeps queued access units independent. The snapshot
encoder and enhanced stereo Opus output are covered by the Linux AV tests.
| F041 | Natural camera self-noise engine, learned per camera and kept across restarts, with an Original / Natural / Voice Focus selector and a learning panel (off by default, beside the existing streams) | Two cameras live on the Frigate host since 2026-12-15; leave-one-recording-out validation in `docs/NATURAL-VALIDATION.md`; overnight learning pending |
