# Known Issues

## P0 — Native media delivery

Physical pairing succeeds, but no usable video appears.
Original and enhanced RTSP probes fail.

Investigate media negotiation, advertised IP and port,
socket initialization and routed media delivery.
Do not change firewall policy based only on suspicion.

## P0 — Missing monitoring-light control

Native GUI hides the previously working control.
Native backend and helper packaging require parity.

## P0 — Pairing recovery completeness

Prepared journals may lack complete accessory credentials.
Authenticated recovery has not been physically verified.
Safe unpair and journal cleanup require failure testing.

## P0 — Release security

Earlier container scans reported unresolved critical and
high-severity findings. Refresh audits against exact
candidate artifacts before release approval.

## P1 — Native Apple Home and Frigate

Complete native publication and interoperability testing.
Provide appropriate authenticated network access rather
than exposing the management API indiscriminately.

## P1 — Native packaging

Validate service lifecycle, restart persistence,
installation, upgrades and rollback.

## P1 — Reproducible builds

Refresh versions.lock and artifact provenance.
Test patches from clean upstream revisions.
Consolidate redundant dependency source representations
only after successful reproduction.

## P2 — Compact distribution

Experimental compact FFmpeg lacks required audio filters.
Minimal OCI startup and hardware tests are incomplete.

Private AMD64 packaging now starts under Docker Engine and passes
bounded config/API lifecycle checks. H.264 RTSP metadata was observed,
but synthetic frames did not decode because of the known PPS startup
synchronization limitation. Native package install/upgrade/uninstall,
Docker Desktop discovery, ARM64 and complete source rebuild remain open.

## P2 — Bluetooth provisioning

Determine the actual camera provisioning protocol.
Independent local wireless provisioning remains unverified.

## 2026-12-09 — Provisioning limitations

- Bluetooth addresses may be shared between physical cameras.
- Provision one camera at a time and verify its network identity.
- Use disposable Wi-Fi credentials until Bluetooth transport
  security is established.
- Dynamic channel resolution does not eliminate setup-session expiry.
- Wireless streaming latency and session teardown remain unresolved.


## Wireless endpoint negotiation

Authenticated SetupEndpoints PUT returns HAP status -70412
despite both streaming services advertising availability.
Cross-subnet endpoint compatibility is an untested hypothesis.
Do not reset or discard pairing credentials as a diagnostic
shortcut. SRTP startup and teardown corrections remain pending.

### Wireless streaming endpoint rejection

HomeKit SetupEndpoints returns -70412 even with the
controller on the camera's subnet and both streaming
services available and active.

Incomplete provisioning remains a hypothesis, not a
confirmed cause. The new DHCP and network-check steps
require physical validation.

Rapid producer retries can repeatedly issue rejected
endpoint requests. Prefer bounded diagnostic attempts.

Camera activation and graceful Bluetooth termination
are not yet implemented.

### Engineering testbed limitations

Automated testbed creation, session rotation and provisioning
integration remain incomplete. Router dependency inspection is
limited to explicitly inspected categories.

Ethernet verification combines live reachability with DHCP
identity. It does not cryptographically authenticate the device.

Decoded video verification does not establish browser playback,
audio quality or sustained streaming reliability.

### Delayed media recovery after transport transition

A camera may respond over Ethernet before production
video becomes available. Container health alone does
not establish camera readiness.

Physical recovery succeeded without a power cycle
or additional restart. The underlying cause remains
unresolved.

Future lifecycle work must account for separate
streaming and Apple Home accessory services.

## Native Apple Home access through VPN without a home hub

Status: Investigated; unresolved; research suspended.

Direct VPN connectivity works, but native Apple Home
remote accessory control and streaming were not demonstrated.

Do not classify this as a confirmed iOS restriction or
a proven technical impossibility.

See [HomeKit VPN research](RESEARCH-HOMEKIT-VPN.md)
for experiments, evidence limitations and restoration.

### Integrated onboarding remains blocked
The scratch entrypoint still starts go2rtc only. The browser controller now
has a direct native Linux backend and session-file support, but that backend
still depends on external `timeout` and `kill`, lacks Apple Home management
routes, and has not been installed or integrated into the Docker entrypoint.
The existing Docker preview controller still uses a separate preview image and
directories. Bluetooth provisioning is not integrated into Rust or the UI.
The research transport now requests and verifies Linux RFCOMM high security,
but no physical camera handshake has verified that security level; it remains
disposable-network-only. The testbed has read-only planning and restoration
history but no safe `start`/camera-isolation implementation. No updated
integrated package was produced from these changes.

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

### Remaining onboarding acceptance

- Ethernet pairing and existing HomeKit reconnect have synthetic coverage. Verify physical Ethernet onboarding, actual DHCP renumbering and imported HomeKit backup playback on an authorized physical camera.
- Bluetooth has historical association and DHCP evidence for disposable credentials. Camera identity during setup, secure peer authentication, credential protection and production GUI hardware access still block supported provisioning.
- USB HID is suggested by the official desktop installers. A device capture and validated report exchange are required before enabling credential input.
- The GUI management API requires a private session. The underlying go2rtc API and RTSP listener retain their local-loopback behavior for existing local clients. Do not publish these ports.
- Real-camera audio quality, sustained CPU and memory use, end-to-end video latency, and Docker Desktop/ARM64 acceptance remain open. The public release gate stays closed.

## 2026-12-11 additions

- **Apple Home.** The page and `./pair.sh --apple` start a separate pairing service (a
  second supervised engine, or a Compose container); do not run both at once (the port
  check says so). Not yet tried with a physical iPhone or on a Mac. Releasing a camera
  leaves its Apple accessory entry in `apple.yaml`.
- **Frigate from another host.** RTSP listens on loopback. Network sharing with
  an authenticated listener is not implemented; its interaction with the
  enhancement pipeline's loopback RTSP is untested.
- **Monitoring LED colour.** Characteristic 21D reads and writes correctly, but
  its relation to the red LED is unconfirmed.
- **GUI v2.** Add flow, error taxonomy, subnet check, Wi-Fi/Bluetooth screens and
  verified animations are missing or untested on hardware.
- **Docker Desktop (macOS).** SRTP return path, Apple mDNS and Bluetooth
  are untested; a host companion is designed only (docs/DESIGN-ONBOARDING-V2.md).
- **Temporary router rule** `TEMP welcome-local test SRTP entrance to thinkpad`
  remains for the Ethernet test camera and must be removed after testing.
- **ffmpeg without TLS.** https/tls inputs no longer work in the bundled ffmpeg.
- **Payload target.** 25,000,000 bytes is not reachable without slimming go2rtc.

## Guided onboarding (2026-12-11)

- **Orientation**: a camera left upside down after setup refuses streaming (`-70412`); the flow instructs the user to set it upright.
- **Wi-Fi list comes from this computer's radio**, not the camera's. A network the computer sees but the camera cannot (distance) fails inside provisioning with a plain message. The camera's own scan (available in the provisioning protocol) is the better source and is the planned replacement.
- **Any network can be set up over Bluetooth** (the test-network restriction was removed at the owner's request; `WELCOME_PROVISION_SSIDS` can still restrict it). The provisioner refuses to send the password unless the link reports authentication and encryption, but the strength of the camera's Bluetooth pairing method is unverified (link-key type needs root to read). A dedicated camera Wi-Fi password is advisable.
- **Setup-mode instruction is manual-backed but unverified on the user's unit**: the NSC01 manual says turning the camera upside down starts Bluetooth pairing and a glowing blue light means it is waiting. Reset-button timings for the Welcome are not documented in the sources reachable here, so none are shown.
- **Subnet check assumes /24.**
- **The controller is single-threaded**: a Bluetooth scan (about 15 s) or join (up to 180 s) delays other API calls.
- Night vision turns the camera's LED red in the dark; LED colour tests must be done with the room lit.

## Remembered browser (2026-12-11)

- The browser key is now persisted in the data directory (mode 0600, `.gui-token`) and kept in the browser's local storage, so a browser opened once through the launcher link stays trusted across tabs and restarts. Private windows, new browsers and new profiles still need the launcher link by design. There is no "sign out all browsers" action yet (delete `.gui-token` and restart to rotate).
- First view of a camera warms the stream for about 2.5 s before showing the player; the cause of the black first view (camera session plus audio filter starting on demand) was inferred from behaviour, not traced.
- ffmpeg without a video encoder made the media check report "no video" while video played. Fixed by adding `wrapped_avframe`; the compact image grew by about 8 KB.

- **Approve this browser (2026-12-11)**: any local process can ask for a code and a pending request lasts 120 s; the owner must only allow a code showing in the browser they just opened. One request at a time, at most one every 3 s. Approving hands over the same persistent key; there is still no per-browser revocation.
- **Reconnect** reuses saved credentials for a camera that is still paired here at a new address or whose entry was removed; it needs the camera to advertise the same identity. It does not help after a camera reset (new identity): use Set up again.

## Distribution and first run (2026-12-11)

- **No reproducible image build from a clean checkout yet.** `scripts/package-compact.sh` needs the patched go2rtc binary, the compact FFmpeg, and the pinned runtime libraries and audio plugin as inputs; those are produced by recipes in `build/` and `patches/` but are not yet wired into one command. Until they are, the image comes from a private registry or from the maintainer's build.
- **First browser is trusted on first use.** Until any browser has connected, the first one to ask is allowed (marker `.gui-trusted`). On a shared computer another local user could win that race. After that, new browsers need approval.
- **New Docker volumes are root-owned.** The image's `prepare` step (compose service and `install.sh`) fixes ownership once; running the image directly on a fresh volume without it fails with a read-only/permission error.
- Compose test volume `netatmo-welcome-local-data` was created by testing and left in place.

## Dependency audit residuals (2026-12-11)

- FFmpeg 7.1.6, libopus 1.5.2 and Debian glibc/libgcc have no automated vulnerability scan in this repository; track upstream releases manually.
- The DeepFilterNet plugin dependency tree contains unmaintained crates without a fixed upgrade.
- Podman support (install.sh, stop.sh) is untested on macOS.

## macOS: container route does not work (found 2026-12-11)

- First Mac trial: `install.sh` started the container but `http://127.0.0.1:1987/` refused the connection. Docker Desktop and Podman run containers in a Linux VM; "host networking" attaches to the VM, not the Mac, so the loopback page, mDNS discovery and the camera's SRTP return to UDP 8443 do not reach the Mac. Cause confirmed from the code (page, RTSP and API bind 127.0.0.1) and the Docker Desktop model; not yet traced on the Mac itself.
- `install.sh` now checks the page is reachable and says plainly that this OS is unsupported instead of reporting success.
- Direction: a native macOS build, which also gives Bluetooth access. Network access from other devices (iPad) needs an opt-in listen address plus an authenticated video path; the go2rtc API is unauthenticated and must not be exposed on the LAN.

## macOS preview (2026-12-11)

- Untested on real Macs: install, LaunchAgent, Welcome.app launcher, camera discovery over mDNS (macOS may prompt for Local Network access), pairing, video. The camera's SRTP return to UDP 8443 may be blocked by the macOS firewall.
- macOS 0.1.7: enhanced audio and Bluetooth Wi-Fi setup are built but NOT yet confirmed on a real Mac. Enhanced audio runs the int4 kernels in scalar code on Apple Silicon (AVX2 only on Intel); CPU use is unmeasured. The Bluetooth helper has never talked to a real camera from macOS (pairing, permission prompt, RFCOMM).
- Binaries are ad-hoc signed and not notarized; they are installed through curl so Gatekeeper does not prompt. Downloading the tarball through a browser would trigger it.
- The Linux image still contains go2rtc built with Go 1.27.4 (the scan database now lists standard-library advisories fixed in 1.27.5); rebuild the image with scripts/build-go2rtc.sh output.

## Mac, found during first hardware acceptance (2026-12-11)

- A pairing attempt interrupted before the camera accepted it leaves a "prepared" record that blocks every later pairing ("Unfinished pairing exists"). Restarting does not clear it by design. The record can be moved aside by hand when the camera still advertises itself as unpaired; the app now does this check itself (unit-tested parsing; not yet exercised on hardware).
- If the computer and the camera are on different networks the router must allow the computer to reach the camera on TCP 5001, the camera to reach the computer on UDP 8443, and forward mDNS. The Different networks note says this but the app does not yet offer to enter a camera address by hand.
- The macOS firewall can silently drop the camera's video; `./doctor.sh` now reports it; the installer does not check it.
- The Welcome app icon is built at install time from `assets/welcome-icon.png` using macOS tools; not yet seen on a real Mac.
- Camera Wi-Fi power saving ("default" mode, sent during setup) makes latency to the camera jumpy (4 to 239 ms). Playback is acceptable; a "no-saving" setup option exists in the setup script but is not used by the app. Not yet compared on hardware.

## Frigate forwarder port (fixed 2026-12-11)
The forwarder first listened on the engine's own port (8554). Welcome probes its ports when it
restarts and refused to start the engine ("saved connection port is occupied") once a camera was
paired. The forwarder now uses 18554. `pair.sh` also printed the default Docker bridge address
instead of the Frigate network's gateway; it now reads `.env` or the Frigate container's network.
Verified on a Frigate host: 1080p H.264 + Opus read from inside the Frigate container.

## Terminal Wi-Fi setup is unproven on a real join
`pair.sh --wifi` reuses the Bluetooth helper and passes its unit tests and a real scan, but a full run
(camera in setup mode, password sent, camera joins) has not been exercised on hardware yet. It needs a
computer with a Bluetooth adapter; a container or an LXC has none. Mac: use the app (the script needs Docker).
- The Linux Bluetooth helper is started by `./install.sh` (not a boot service): after a reboot run `./install.sh` again before using Wi-Fi setup. A systemd user unit would fix this.

## Terminal Wi-Fi setup: Mac and package install unproven
`wifi-setup` on a Mac talks to the Mac helper through the same one-line protocol but has not been run on a Mac
yet; the Mac finishes pairing in the app (a terminal `pair` next to the running app is untested because of the
app's pairing record and locks). `install.sh`'s offer to install `bluez` was tested with fake package managers
and the interactive prompt only; no real apt, dnf, pacman or zypper install has been run.

## Installer: Bluetooth-tools offer misplaced (fixed 2026-12-11)
The offer was first wired into the Mac installer by mistake and failed with `command not found` on a real Mac; it is Linux-only and now runs on the Linux path. A dry-run test covers both paths.

## Terminal workflow on a Mac is unproven on hardware
`app list|pair|show|import|release` use the page's own API, so the Mac native app exposes them too, and the
installer dry run is tested for a simulated Mac and in CI on a real macOS runner. They have not been run on
a real Mac with a camera. On Linux they were run against a real app (list, show, a refused release, bad-file
handling); pairing, import and release of a real camera through them are pending hardware. This replaces the
earlier note that a terminal `pair` next to the Mac app was untested: the CLI no longer bypasses the app.

## Update script: dry run only, not yet run on a real Compose install
`update.sh` is tested with a fake Docker (Compose, one container, none) and its Mac branch only hands over to
`install.sh --yes`. The real replacement was done by hand (the same `docker compose pull` and `up -d`) on the
Frigate container host; the script itself has not been run there. It cannot update a Compose install whose
containers were removed (nothing to detect): run `./install.sh` or `docker compose up -d` first. A folder of
copied files is refreshed from the public repository's main branch, not from a pinned release.

### Relay replacement, 2026-12-13

Replacing a running relay interrupts RTP sequence numbers. In a live
two-camera test the recorder restarted both readers and discarded a
segment per camera. Processing resumed without restarting the recorder.
Plan for a recording gap during upgrades. Physical phone playback and
camera-to-display latency have not been verified for this build.

### Research-only audio and video paths

The first native Opus prototype downmixes to mono and differs from the
production limiter. Split feed startup varies and lip sync has yet to
be measured. A sanitizer build reported a 152-byte descriptor allocation
on unload with the existing LADSPA library. A separate candidate reclaims
the descriptor. See research/inference-lab for the isolated build.

## DeepFilterNet turns down non-voice sounds

DeepFilterNet keeps voices and removes everything else, so a cricket, an alarm or breaking glass is
quieter than in the original (measured 15 to 22 dB in a test mix). **Original** audio is one click away.
The custom camera-noise filter in `audio/` kept those sounds but missed one camera's whine.

## Original audio on iPhone and iPad

Only the enhanced streams offer AAC. `_local` carries the camera's Opus, which the Frigate live view
on iPhone and iPad cannot play. Use the enhanced stream there, or add an `#audio=aac` FFmpeg source
in Frigate.

## Ambient engine limits (preview)

- It removes stationary and slowly changing sound it has learned as the camera's. A stationary room sound
  that sits at or below the camera's noise in the same bins is cut with it: a 50 Hz hum at the camera-noise
  level lost about 9 dB (13 to 15 dB in its main band), footsteps 1 to 2 dB (peaks 4.5 dB, up to 8 dB in one band), and ventilation about 2.5 dB overall (up to 17 dB in one band at 0 dB; 5.9 dB at +10). At 10 dB above the
  camera noise the overall losses are under 1.1 dB (single bands: ventilation 5.9 dB, footsteps 5 dB).
- Speech at normal level does not reach a correlation of 0.999: 0.9977 and 0.9970 above 40 Hz at +20 dB, and
  full band 0.9961. The 12 Hz high-pass shifts phase; higher cut-offs help quiet rooms and cost more here.
- On the reference quiet mixtures (0 dB, full band) Ambient reaches 0.8689 on Entrance against the offline
  reference's 0.9348, and 0.9101 on Living Room against 0.8244. Above 40 Hz it is below the reference on both
  (0.9565 and 0.9478 against 0.9761 and 0.9589). The reference uses 8 Hz bins and removes real room sounds as
  noise; Ambient has 62.5 Hz bins and keeps them.
- Confidence rises fast: Entrance went from 0.55 to 0.95 in 20 minutes of live learning. It measures how much
  quiet sound has been accepted and how well the tone and modulation evidence agrees, not how long the profile
  has held. It does not prove the fingerprint holds only camera noise: a steady hum or fan in the room is
  learned with it, and by then the bands are at or near their cut limit. On the live feed the level of the whole
  quiet floor fell 10 to 19 dB (median, 30 s) and 16 to 21 dB at its quietest moments. `maturity` is the slow
  measure (starting, provisional under 30 minutes of accepted sound, learning under 6 hours, established, then
  mature after 3 days). To cut less, lower the third control in the stream's `controls=` (now 30 dB; it was 20 dB until 2026-12-16); the limit is
  applied per band.
- The A/B player in the page switches between two live streams: they are not sample-aligned (typically tens of
  milliseconds apart). Volume is the same, but Voice Focus is louder than Ambient by its own make-up gain.
- `overruns` counts audio blocks whose processing took more than half their real-time length. It was 1 to 3
  per camera in the first 30 minutes on a busy host (load average above 7 on 4 CPUs). The ring never
  overflowed (`dropped_samples` stayed 0), but the effect of a slow block on the live stream's timing was not
  measured.
- The Forgejo copy of this repository is on a different history from the GitHub one used here; it has not
  been merged, so Forgejo does not yet carry this work.

## The 0.1.30 image cannot start its engine while another program publishes port 8554

Where a container publishes the engine's RTSP port on the host's LAN address (Frigate does, for Home Assistant),
0.1.30 refuses to start (`A saved connection port is occupied`). 0.1.31 probes only loopback for the two
loopback-only listeners. Roll Ambient back by keeping 0.1.31, never by returning to 0.1.30 on such a host.
HomeKit and WebRTC were not re-tested after the redeploy: ports 20001/udp, 20002 and 1986 are listening and the
Apple Home container was not restarted, but no iPhone stream was opened.
