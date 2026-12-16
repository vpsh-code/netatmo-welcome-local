# Netatmo Welcome Local

<img src="assets/welcome-icon.svg" width="72" align="right" alt="">

**Watch your Netatmo Welcome camera on your own computer. ⚡ Near real-time. 🔊 Cleaner sound. 🏠 No account, no cloud, no phone app.**

<sub>Unofficial and independent, not affiliated with Netatmo or Legrand. Early preview, tested on one camera model (Welcome, NSC01).</sub>

## 🤔 Why this exists

![The camera talks to a vendor server before the phone app](docs/images/problem.svg)

The official app reaches the camera through the vendor's servers. When that route has a bad day, streams stop and cameras show "unavailable", even though the camera is on your network ([Home Assistant](https://community.home-assistant.io/t/netatmo-integration-presence-camera-not-working/229528), [Homey](https://community.homey.app/t/netatmo-camera-connection-unavailable/162865.md), [the vendor's own note](https://support.legrand.com/hc/en-us/articles/33265526466322-What-to-do-if-our-servers-are-unavailable)). It's a design choice, not anyone's fault. This is a different one:

![Welcome Local connects your computer straight to the camera](docs/images/solution.svg)

The camera already speaks a local protocol (HomeKit). Welcome Local uses it. **Nothing leaves your home.**

## ✨ More than local

![A short path from camera to screen, and audio before and after noise removal](docs/images/benefits.svg)

- ⚡ **Near real-time.** Video comes straight from the camera and is not re-encoded. A network cable works best; Wi-Fi can occasionally stutter. <sub>Judged by eye; delay is not yet measured.</sub>
- 🔊 **Two ways to clean the camera's sound, plus the original.** **Voice Focus** is [DeepFilterNet](https://github.com/Rikorose/DeepFilterNet), a neural voice isolator by other people: it keeps voices and turns down everything else, so a cricket or breaking glass goes too. **Ambient** is this project's own algorithm (preview): it learns each camera's own hiss, whine and throb and takes out only that, so the rest of the room stays. **Original** is the camera unchanged. Sound works on iPhone, iPad, WebRTC and Apple Home. [How each is made, with diagrams](docs/AUDIO-ARCHITECTURE.md), and [which to use](docs/AMBIENT-ENGINE.md).
- 🪶 **Light.** About 20 MB to download (Linux), 17 MB on a Mac. On a 2016 desktop CPU (i5-6500T) the noise removal used about 12% of one core per camera, and the AAC track for iPhone and iPad 2 to 3%.
- 🔌 **Fits your setup.** Feeds [Frigate](#-use-it-with-frigate) and, experimentally, [Apple Home](#-add-a-camera-to-apple-home).

## 🚀 Start

You need an **Apple Silicon Mac** or a **Linux computer with Docker or Podman**.

```sh
git clone https://github.com/vpsh-code/netatmo-welcome-local
cd netatmo-welcome-local
./install.sh
```

It tells you what it will do and asks first. Then pick a way:

![Two ways to add a camera: the web page, or the terminal](docs/images/two-ways.svg)

| | 🖥 Web page | ⌨️ Terminal |
|---|---|---|
| For | Mac, Linux desktop | Servers with no screen |
| Wi-Fi setup | ✅ over Bluetooth | ✅ `--wifi` (needs a Bluetooth adapter), or skip it if the camera is already on the network |
| Add a camera | press **+** | `./pair.sh --name door` |
| PIN | typed in the page | typed in the terminal (hidden) |

### 🔗 After the install: the link, and Ambient

The private link to the page is **not printed** (it carries a key). Open it any time, even after clearing the screen:

```sh
./welcome.sh --url        # prints the link      ./welcome.sh --open   # opens it in the browser here
./welcome.sh --status     # running? which version? which cameras?
./welcome.sh --ambient on # adds the Ambient and Voice Focus listening options to every camera, restarts only Welcome
```

> **Preview:** these steps need an image that contains Ambient, and none is published yet. Until then build it from this branch: [Trying it from this branch](docs/AMBIENT-ENGINE.md#trying-it-from-this-branch).

| You are | Steps |
|---|---|
| New | `git clone`, `./install.sh`, `./welcome.sh --url`, add a camera on the page, then `./welcome.sh --ambient on` |
| Already running Welcome | `./update.sh` (keeps your cameras, restarts only Welcome), then `./welcome.sh --ambient on` |
| Next to Frigate (Compose) | `./update.sh`, then `WELCOME_TZ='your POSIX zone, e.g. CET-1CEST,M3.5.0,M10.5.0/3' ./welcome.sh --ambient on` (the container is found by itself; only Welcome restarts, Frigate reconnects once) |

Ambient starts nearly untouched and improves as it learns the camera: usable after a few hours, better after a night,
settled after about three days. It is a preview (see [Known issues](docs/KNOWN-ISSUES.md)); `./welcome.sh --ambient off` takes it away and keeps what it learned.

Stuck? 🩺 `./doctor.sh` explains in plain words. Its output has no keys, PINs or passwords, so it is safe to paste into a report.

## 🖥 Way 1: the web page

1. 📦 `./install.sh`. On a Mac this adds **Welcome** to Applications.
2. 🔌 Power the camera. Put it upright.
3. ➕ Press **+** and follow the screen.
4. 📶 Pick your Wi-Fi. The name and password go over an encrypted Bluetooth link.
5. 🔢 Type the 8-digit PIN from the camera label.
6. 🎥 Watch.

🔁 A camera already set up reconnects with one tap, even on another network. 🔓 **Release** tells the camera to forget this computer, so you can move it without a factory reset.

## ⌨️ Way 2: the terminal (servers, SSH, no screen)

```sh
./pair.sh --name door
```

With a Bluetooth adapter, add `--wifi` and it does the Wi-Fi setup first (`./pair.sh --wifi --name door`). It finds the camera, asks for the PIN (hidden, never logged), pairs, checks that **real video and audio** arrive, and prints the lines to paste into Frigate. It works the same on **Linux and Mac**, also over SSH: everything the page does is available here, through the same safety checks.

| Command | What it does |
|---|---|
| `./pair.sh` | Find an unpaired camera and pair it. |
| `./pair.sh --wifi` | 📶 First set up the camera's Wi-Fi over Bluetooth, all in the terminal: pick the network, type the password (hidden), then pair. Needs a Bluetooth adapter on the computer itself. `./install.sh` starts the small helper there (and offers to install `bluez` if it is missing); the container never touches the radio. If the computer cannot list Wi-Fi networks, you type the name. On a Mac it is the same command. |
| `./pair.sh --name NAME` | Name the camera (letters, digits, `_`). |
| `./pair.sh --ip ADDR` | Skip the search, use this address. |
| `./pair.sh --show` | 🔁 Print the Frigate lines again for paired cameras. |
| `./pair.sh --import NAME --from FILE` | 📥 Take over a camera that is **already paired** (for example by go2rtc). No PIN, no reset, the old setup keeps working. |
| `./pair.sh --release NAME` | 🔓 Ask the camera to forget Welcome (keys backed up first), so it can be paired again. |
| `./pair.sh --list` | 📋 The cameras in Welcome, and the cameras seen on the network (unpaired, in Welcome, or paired to something else). |
| `./pair.sh --release NAME --force` | Remove the entry **without asking the camera** (it was reset, is off or is gone). Keys are backed up first. |
| `./pair.sh --apple NAME` | 🍎 Add a paired camera to the Apple Home app: prints a QR code to scan with the iPhone. `--apple all` does every camera in one go (Linux/Docker, [details](#-add-a-camera-to-apple-home)). The page does the same under **Apple Home**. |
| `./pair.sh --update` | 🔄 Update Welcome and these scripts. |
| `./pair.sh --yes` | Skip the "are you sure?" questions (never the PIN). |

## 🎞 Use it with Frigate

On the same machine, with Frigate in Docker:

```sh
git clone https://github.com/vpsh-code/netatmo-welcome-local && cd netatmo-welcome-local
echo BRIDGE_IP=172.17.0.1 > .env      # your Frigate network's gateway
docker compose -f compose.yaml -f compose.frigate.yaml up -d
./pair.sh --name door                 # prints the Frigate lines
```

Paste what it prints into Frigate's `config.yml` and restart Frigate. 🔊 The enhanced stream offers both AAC (for iPhone and iPad) and Opus (for WebRTC and Apple Home). 🔒 A small forwarder listens **only** on the Docker bridge, so nothing is opened on your network. On a desktop, the page's **Frigate** panel shows the same lines with a Copy button. 🔁 Lost them? `./pair.sh --show`.

⏳ Frigate on a *different* machine needs a login on the stream. Not built yet.

## 🍎 Add a camera to Apple Home

The camera must already be paired with Welcome. There are two ways. Both give the same code, and you can use either, but not both at once.

**🖥 In the page (Linux and Mac):** open the camera, then **Apple Home → Add to Apple Home**. Welcome starts its Apple Home service and opens the pairing port (1986) on your home network. Then it shows a **QR code**. On the iPhone, on the same network: **Home → + → Add Accessory**, scan the code (or enter the 8-digit code under it). The service starts again by itself after a restart. The Mac runs the same code as Linux, but I have only checked it end to end on Linux. A Mac may ask once to allow incoming connections.

**⌨️ In the terminal (Linux with Docker):**

```sh
./pair.sh --apple door       # one camera
./pair.sh --apple all        # every camera: one restart, one QR code per camera
```

It prepares the camera (once), asks before it opens the pairing port, starts the Apple service as a Compose container and prints the QR code in the terminal.

- 🔒 The code is worked out from the saved setup, so it needs no running service and appears in no log. Treat it like a password: anyone with it can add the camera to *their* Home until you add it. After the iPhone has added the camera, the code no longer applies and Welcome says so.
- 🛡 Only the pairing steps are answered on the network. After it starts the service, Welcome asks the port itself (`/api/config` must return 404) and stops the service if anything else answers.
- 📷 **Several cameras** share the one pairing port. Scan the codes one at a time. Adding a camera later restarts the Apple service for a few seconds, which interrupts live views open in the Home app. Cameras already added to a Home are skipped.
- ⚠️ **Port 1986 busy?** Another Apple Home service (an older install, the other of these two ways) holds it. Welcome says so and changes nothing. Stop that one first.
- 🔁 Asking again before the iPhone has added the camera shows the same code.
- Behind the scenes: `netatmo-local apple-home-enable door`, `apple-home-qr door` and `apple-home-publish`, plus the Apple service (a Compose container, or a second engine started by the page).

This is **experimental**, and Apple Home does not work away from home ([see below](#-what-works)).

## 🔄 Update

```sh
./update.sh
```

One command for every setup: a Mac, the one-container install, or Docker Compose next to Frigate. It refreshes these scripts, pulls the newest app and restarts **only Welcome** (never Frigate). Your cameras are kept. `./update.sh --dry-run` shows what it would do first. Also available as `./pair.sh --update` and `./install.sh --update`.

## 🧪 Try it without touching your router

Want to see Wi-Fi setup work before you change anything at home? Use your phone as a throw-away network:

1. 📱 Turn on your phone's **Personal Hotspot**. On an iPhone, switch on **Maximize Compatibility**: the camera only speaks 2.4 GHz.
2. 💻 Join the hotspot from the computer you run Welcome on.
3. 🔌 Put the camera in setup mode (unpaired and not on a cable), then add it as usual: **+** in the page, or `./pair.sh --wifi`.
4. 🎉 It joins the hotspot, pairs, and plays.

⚠️ This is a **test**, not a way to live: the video can lag, and a phone hotspot sleeps. When you are done, **Release** the camera (or `./pair.sh --release NAME`) and add it to your real network. If the computer has left the hotspot first, use **Remove anyway**: it only clears this computer's entry and never touches the camera.

## ✅ What works

| | 🐧 Linux | 🍎 Apple Silicon |
|---|---|---|
| Camera on a cable | ✅ | ✅ |
| Wi-Fi setup over Bluetooth | ✅ | ✅ |
| Live video and sound | ✅ | ✅ |
| Enhanced (noise-reduced) audio | ✅ | ✅ |
| Camera on another network | ✅ with [router rules](#-camera-on-another-network) | ✅ |
| Add to Apple Home (QR code, [experimental](#-add-a-camera-to-apple-home)) | ✅ page and terminal, at home | page: same code, ⚠️ not yet checked on a Mac |

🚫 No Intel Macs and no Windows.

**❌ Not working yet:** Apple Home **over WireGuard** (away from home). It works on the home network. Through a tunnel, the TCP link works but the HomeKit video session never completes. We tried two WireGuard setups and several mDNS approaches. Evidence: [docs/RESEARCH-HOMEKIT-VPN.md](docs/RESEARCH-HOMEKIT-VPN.md). Found the missing piece? Tell us.

## 🌐 Camera on another network

Three things must cross between the networks. A guest or "client isolation" setting blocks all three, and the app says "Different networks" when it notices.

| | Port | Direction |
|---|---|---|
| 🔌 Control | TCP 5001 | computer → camera |
| 🎥 Video | UDP 8443 by default (Welcome picks another if that one is busy) | camera → computer |
| 🔎 Discovery | mDNS, UDP 5353 | both ways |

## 🧰 Commands

| | |
|---|---|
| `./install.sh` | Plan, ask, install, start. `--yes` skips the question, `--uninstall` removes it (cameras kept), `--pair` same as `./pair.sh`. |
| `./welcome.sh` | Everyday command: `--url` (the private link), `--open`, `--status`, `--ambient on|off`, `--start`, `--stop`, `--update`, `--doctor`, `--pair`. |
| `./stop.sh` | Stop Welcome and the Bluetooth helper. |
| `./doctor.sh` | All checks. Also: `log`, `network`, `app`, `bluetooth`, `blocker` (why can't the computer reach the camera). |

<details>
<summary>🔬 For tinkerers: the program's own commands and settings</summary>

| `netatmo-local` command | What it does |
|---|---|
| `serve` | Media service without a window. |
| `app list`, `app pair`, `app show`, `app import`, `app release`, `app restart` | What the page does, from a terminal, through the running app (Linux and Mac). `pair.sh` is a thin wrapper around these. |
| `wifi-setup` | Wi-Fi setup over Bluetooth from the terminal (Linux and Mac). `--socket PATH` picks the helper's socket. |
| `gui` / `gui-link` | Setup page / its private link. |
| `init` | Create a data folder (never replaces one). |
| `discover` | List cameras on the network. |
| `pair --name N --ip ADDR` | Pair. PIN asked on the terminal, never a flag. |
| `repair` | Add a missing enhanced stream without re-pairing. |
| `status`, `doctor` | Configured cameras (no keys) / config and engine check. |
| `check-updates`, `versions` | Upstream release data / pinned versions. |
| `apple-home-enable NAME`, `apple-home-qr NAME`, `apple-home-publish` | Experimental Apple Home sharing. `apple-home-qr` prints the QR from the saved setup (no service needed). `./pair.sh --apple NAME` runs all of it. |
| `--data-dir DIR` | Which data folder (any command). |

| Setting | Meaning |
|---|---|
| `WELCOME_VERSION`, `WELCOME_RELEASE_URL` | Which Mac release, and where from. |
| `WELCOME_IMAGE`, `WELCOME_NAME`, `WELCOME_VOLUME` | Linux image, container name, data volume. |
| `WELCOME_ENGINE` | `docker` or `podman`. |
| `BRIDGE_IP` | The Docker address Frigate uses (for `pair.sh`). |
| `WELCOME_BT_SOCKET` | Where the Bluetooth helper's socket is, if not the usual place. |

Mac extras in `~/.welcome-local/`: an empty file `debug-bluetooth` gives a detailed log, `wifi-power-no-saving` asks for lower Wi-Fi latency next setup.

</details>

## 🧩 How it works

![Browser page, controller, media engine, Bluetooth helper, camera](docs/images/architecture.svg)

| Part | Job | Where |
|---|---|---|
| 🖥 Page | The interface, on `127.0.0.1:1987` only | `ui/` |
| 🧠 Controller (Rust) | Setup, pairing, release, recovery | `src/` |
| 🎬 Media engine | [go2rtc](https://github.com/AlexxIT/go2rtc) with small patches | `patches/go2rtc/` |
| 🔊 Enhanced audio | FFmpeg + [DeepFilterNet](docs/CAMERA-NOISE-FILTER.md) | `build/ffmpeg/`, `vendor-src/compact-audio/`, `patches/deepfilternet/` |
| 📡 Bluetooth helper | Python (Linux), Swift (Mac) | `scripts/platform/`, `helper-macos/` |
| 🗝 Data folder | Camera keys, owner-only, backed up before any removal | your home folder |

🛡 The rules the code follows: a camera is never forgotten before it confirms the unpairing; pairing is never "done" until video really plays; your Wi-Fi password and PIN are never logged. More in [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md).

## 🛠 Help make it better

Everything to build it is here.

```sh
cargo test --locked                      # controller tests
(cd ui && npm ci && npm run build)       # the page
scripts/build-go2rtc.sh linux amd64 out  # the engine, from the pinned commit + patches
scripts/build-df-plugin.sh out.so         # the DeepFilterNet plugin (builds from the pinned commit)
```

🍎 Mac builds run on GitHub's free runners: **Actions → "macOS native build" → Run workflow**. `docs/` has the feature list, known problems and an engineering history that records failed experiments, so nobody repeats them.

💡 Good first ideas: enter a camera's address by hand, USB onboarding, a pairing page you can open from your phone, a login for Frigate on another machine.

## 📄 Licence and credits

MIT or Apache-2.0, your choice. Built on go2rtc, FFmpeg (LGPL), libopus and Svelte: [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md), [NOTICE.md](NOTICE.md). Security reports: [SECURITY.md](SECURITY.md).
