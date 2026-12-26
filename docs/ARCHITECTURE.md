# Architecture

## Product boundary

Welcome Local is a local-first camera companion.
Normal operation must not require a Netatmo account,
cloud API or proprietary application.

## Media pipeline

[Frigate](FRIGATE.md) takes H.264 and DeepFilterNet audio from separate readers of the enhanced stream. The Frigate overlay adds missing preloads at startup. Other installs can save one per camera.

Physical Netatmo camera
  -> authenticated HomeKit connection
  -> encrypted local media transport
  -> go2rtc original stream
  -> FFmpeg video passthrough and audio enhancement
  -> DeepFilterNet noise removal (see CAMERA-NOISE-FILTER.md)
  -> enhanced stream
  -> browser, RTSP consumers or virtual Apple Home camera

## Onboarding

Ethernet:
Power and Ethernet -> DHCP -> discovery -> sticker PIN
-> durable authentication -> verified video and audio.

Wi-Fi target:
Power -> local wireless provisioning -> 2.4 GHz Wi-Fi
-> DHCP -> same discovery and pairing workflow.

The wireless provisioning protocol is not yet validated.

## Shared implementation

Retain one common camera-management and media engine.
Native platform adapters handle service lifecycle,
installation, networking and Bluetooth access.

Docker desktop platforms may require host adapters for
discovery and Bluetooth. Do not assume Linux host
network behavior applies to every Docker platform.

### Private AMD64 packaging

Linux Docker packaging consumes the verified scratch rootfs and runs the
shared Rust service plus go2rtc directly, with no shell in the runtime image.
Native DEB/RPM installers use host system libraries; the standalone archive
carries the compact runtime loader and libraries. All variants keep pairing
configuration in a separate private data directory. These packaging paths
reuse retained binaries until a clean, traceable source rebuild is completed.

## Credentials and lifecycle

Physical camera identities and virtual Apple Home
identities are independent.

Keep runtime data private and separate from software.
Do not persist setup PINs in recovery journals.

Distinguish:
- restarting the application;
- releasing a physical camera pairing;
- resetting a virtual Apple Home connection;
- physically factory-resetting a camera.

Factory reset is a last resort and requires an explicit
warning about loss of configuration and SD card data.

## 2026-12-09 — Validated wireless onboarding path

Bluetooth discovery -> SDP UUID resolution -> RFCOMM -> Netcom
session -> Wi-Fi scan -> WPA2-AES join -> DHCP -> HomeKit discovery.

Ethernet and Wi-Fi converge on the same HomeKit media engine.
Physical camera identity must be confirmed after network discovery.


## HAP characteristic error propagation

The authenticated client validates characteristic response
status before consuming values. Endpoint diagnostics identify
the rejected operation without including cryptographic values.
Existing producer URL logging still requires hardening.

### Engineering lifecycle architecture

The testbed controller coordinates deployment-specific
infrastructure through local manifests and persistent
recovery state.

Keep infrastructure drivers, camera provisioning,
streaming implementations, experiment runners and
media verification independently testable.

The controller orchestrates existing product components
rather than maintaining a separate streaming stack.

See TESTBED.md and TESTBED-CLI.md.

### Shared Linux connection controller

The scratch entrypoint runs the same native controller used by the Linux artifact. It starts one owned go2rtc process with private config and direct loopback media endpoints. A per-process browser session key authorizes management requests and disappears from the private session file on clean shutdown. The controller checks the Host header and checks the Origin and JSON body on writes.

Existing HomeKit authorization is selected by advertised device identity. A changed address updates host and port while preserving controller and accessory keys. The controller verifies the HAP accessories response before returning success and restores the previous configuration on failure. New Ethernet pairing uses the existing recovery journal and optimized enhancement recipe. Successful operations open the selected camera's existing player.

Bluetooth framing is exercised in source tests. Bluetooth and USB are capability gates in the GUI until their credential transports meet the required evidence.
