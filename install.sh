#!/usr/bin/env bash
# Welcome Local installer: starts the app in Docker and, where this computer can,
# the small Bluetooth helper used for Wi-Fi setup. Safe to run again.
#   ./install.sh        start (or restart) and open in your browser
#   ./stop.sh           stop everything this installer started
#   ./install.sh --dry-run   show exactly what would happen, change nothing
#   ./install.sh --yes      do not ask for confirmation
#   ./install.sh --docker   on macOS, use Docker Desktop instead of the native app
#   ./install.sh --uninstall  remove the macOS app (your cameras are kept)
#   ./install.sh --update   update to the newest version; same as ./update.sh
#   ./install.sh --pair     pair a camera from the terminal (servers); same as ./pair.sh
# Optional environment: WELCOME_IMAGE, WELCOME_VOLUME, WELCOME_NAME,
#   WELCOME_PROVISION_SSIDS (comma-separated list restricting which Wi-Fi networks may be set up)
set -euo pipefail
cd "$(dirname -- "$0")"
if [ "${1:-}" = --pair ]; then shift; exec ./pair.sh "$@"; fi
if [ "${1:-}" = --update ]; then shift; exec ./update.sh "$@"; fi
yes=no; dry=no; docker_route=no; uninstall=no
for a in "$@"; do
  case "$a" in
    --docker) docker_route=yes ;;
    --uninstall) uninstall=yes ;;
    --yes|-y) yes=yes ;;
    --dry-run) dry=yes ;;
    --help|-h) sed -n '2,14p' "$0"; exit 0 ;;
    *) echo "Unknown option: $a (try --help)"; exit 2 ;;
  esac
done
image=${WELCOME_IMAGE:-ghcr.io/vpsh-code/welcome-local:preview}
volume=${WELCOME_VOLUME:-welcome-preview-data}
name=${WELCOME_NAME:-welcome-local}
state=${XDG_STATE_HOME:-$HOME/.local/state}/welcome-local
runtime=${XDG_RUNTIME_DIR:-/tmp/welcome-$(id -u)}/welcome-bluetooth
os=$(uname -s)
case "$os" in Darwin) osname=macOS ;; *) osname=$os ;; esac
say() { printf '%s\n' "$*"; }

# ---------------------------------------------------------------------------------------------
# macOS: the native app (no Docker). Downloads a ready-built package, checks its checksum,
# installs it in your home folder, adds an icon to Applications and starts it at login.
# ---------------------------------------------------------------------------------------------
macos_native() {
  version=${WELCOME_VERSION:-0.1.29-preview}
  case "$(uname -m)" in arm64) arch=arm64 ;; *) say "Welcome for Mac needs an Apple Silicon Mac (M1 or newer). This one is $(uname -m)."; exit 1 ;; esac
  base=${WELCOME_RELEASE_URL:-https://github.com/vpsh-code/netatmo-welcome-local/releases/download/v$version}
  pkg=welcome-local-$version-macos-$arch
  home_dir=$HOME/.welcome-local
  agent=$HOME/Library/LaunchAgents/local.welcome.app.plist
  btagent=$HOME/Library/LaunchAgents/local.welcome.bluetooth.plist
  app=$HOME/Applications/Welcome.app
  log=$HOME/Library/Logs/welcome-local.log
  uid=$(id -u)
  if [ "$uninstall" = yes ]; then
    launchctl bootout "gui/$uid" "$agent" >/dev/null 2>&1 || true
    launchctl bootout "gui/$uid" "$btagent" >/dev/null 2>&1 || true
    rm -rf "$home_dir" "$agent" "$btagent" "$app"
    say "Welcome was removed. Your cameras are kept in $HOME/.local/share/welcome-local-native; delete that folder to erase them."
    exit 0
  fi
  say "Welcome installer for macOS. This is what it will do:"
  say "  1. Download $pkg.tar.gz from $base and check its checksum."
  say "  2. Put the program in $home_dir (nothing outside your home folder)."
  say "  3. Add 'Welcome' to your Applications folder ($app). Opening it opens Welcome in your browser."
  say "  4. Start Welcome in the background now and every time you log in ($agent)."
  say "     It can be opened only from this Mac (http://127.0.0.1:1987/) and talks only to your cameras and your browser."
  say "  5. Open your browser. Nothing is sent to the internet except the download in step 1."
  say "  A second small background program talks to the camera over Bluetooth for Wi-Fi setup."
  say "  macOS will ask once to allow Bluetooth for it. Allow it, or add cameras with a network cable instead."
  say "To stop it: ./stop.sh. To remove it: ./install.sh --uninstall. Your cameras are kept in $HOME/.local/share/welcome-local-native."
if [ "$dry" = yes ]; then say "Dry run: nothing was changed."; exit 0; fi
  if [ "$yes" != yes ] && [ -t 0 ]; then
    printf 'Continue? [Y/n] '; read -r reply
    case "$reply" in n|N|no|NO) say "Cancelled. Nothing was changed."; exit 0 ;; esac
  fi
  tmp=$(mktemp -d); trap 'rm -rf "$tmp"' EXIT
  say "Downloading ..."
  curl -fL --retry 3 -sS -o "$tmp/$pkg.tar.gz" "$base/$pkg.tar.gz" || { say "Could not download $base/$pkg.tar.gz. Check your internet connection."; exit 1; }
  curl -fL --retry 3 -sS -o "$tmp/$pkg.tar.gz.sha256" "$base/$pkg.tar.gz.sha256" || { say "Could not download the checksum file."; exit 1; }
  (cd "$tmp" && shasum -a 256 -c "$pkg.tar.gz.sha256" >/dev/null) || { say "The download is damaged or was changed. Nothing was installed."; exit 1; }
  say "Checksum matches."
  launchctl bootout "gui/$uid" "$agent" >/dev/null 2>&1 || true
  launchctl bootout "gui/$uid" "$btagent" >/dev/null 2>&1 || true
  mkdir -p "$home_dir/versions" "$HOME/Library/LaunchAgents" "$HOME/Library/Logs" "$HOME/Applications"
  rm -rf "$home_dir/versions/$version"
  tar -xzf "$tmp/$pkg.tar.gz" -C "$tmp"
  mv "$tmp/$pkg" "$home_dir/versions/$version"
  ln -sfn "$home_dir/versions/$version" "$home_dir/current"
  xattr -dr com.apple.quarantine "$home_dir" >/dev/null 2>&1 || true
  for f in "$home_dir/versions/$version/bin/"*; do codesign --force -s - "$f" >/dev/null 2>&1 || true; done
  bin=$home_dir/current/bin
  cat >"$agent" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
  <key>Label</key><string>local.welcome.app</string>
  <key>ProgramArguments</key><array><string>$bin/netatmo-local</string><string>gui</string><string>--native</string><string>--no-browser</string></array>
  <key>EnvironmentVariables</key><dict><key>PATH</key><string>$bin:/usr/bin:/bin:/usr/sbin:/sbin</string></dict>
  <key>RunAtLoad</key><true/>
  <key>KeepAlive</key><true/>
  <key>ProcessType</key><string>Background</string>
  <key>StandardOutPath</key><string>/dev/null</string>
  <key>StandardErrorPath</key><string>$log</string>
</dict></plist>
PLIST
  chmod 0644 "$agent"
  if [ -x "$bin/welcome-bluetooth" ]; then
    cat >"$btagent" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
  <key>Label</key><string>local.welcome.bluetooth</string>
  <key>ProgramArguments</key><array><string>$bin/welcome-bluetooth</string></array>
  <key>RunAtLoad</key><true/>
  <key>KeepAlive</key><true/>
  <key>ProcessType</key><string>Background</string>
  <key>StandardOutPath</key><string>/dev/null</string>
  <key>StandardErrorPath</key><string>$HOME/Library/Logs/welcome-bluetooth.err</string>
</dict></plist>
PLIST
    chmod 0644 "$btagent"
  fi
  mkdir -p "$app/Contents/MacOS"
  cat >"$app/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
  <key>CFBundleName</key><string>Welcome</string>
  <key>CFBundleDisplayName</key><string>Welcome</string>
  <key>CFBundleIdentifier</key><string>local.welcome.app.launcher</string>
  <key>CFBundleExecutable</key><string>Welcome</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>CFBundleIconFile</key><string>Welcome</string>
  <key>CFBundleVersion</key><string>$version</string>
  <key>LSUIElement</key><true/>
  <key>NSLocalNetworkUsageDescription</key><string>Welcome talks to your cameras on your home network.</string>
  <key>NSBonjourServices</key><array><string>_hap._tcp</string></array>
</dict></plist>
PLIST
  cat >"$app/Contents/MacOS/Welcome" <<LAUNCHER
#!/bin/sh
uid=\$(id -u)
launchctl print "gui/\$uid/local.welcome.app" >/dev/null 2>&1 || launchctl bootstrap "gui/\$uid" "$agent" >/dev/null 2>&1
[ -f "$btagent" ] && { launchctl print "gui/\$uid/local.welcome.bluetooth" >/dev/null 2>&1 || launchctl bootstrap "gui/\$uid" "$btagent" >/dev/null 2>&1; }
for i in 1 2 3 4 5 6 7 8 9 10 11 12 13 14 15 16 17 18 19 20; do
  curl -fsS -m 2 -o /dev/null http://127.0.0.1:1987/ 2>/dev/null && break
  sleep 1
done
link=\$("$bin/netatmo-local" gui-link 2>/dev/null)
open "\${link:-http://127.0.0.1:1987/}"
LAUNCHER
  chmod 0755 "$app/Contents/MacOS/Welcome"
  # Same logo as the page header. The icon file ships ready-made in assets/ (no tools needed).
  here=$(cd "$(dirname "$0")" && pwd)
  mkdir -p "$app/Contents/Resources"
  if [ -f "$here/assets/Welcome.icns" ]; then
    cp "$here/assets/Welcome.icns" "$app/Contents/Resources/Welcome.icns"
  elif [ -f "$here/assets/welcome-icon.png" ] && command -v iconutil >/dev/null 2>&1 && command -v sips >/dev/null 2>&1; then
    iconset=$(mktemp -d)/Welcome.iconset; mkdir -p "$iconset"
    for sz in 16 32 128 256 512; do
      sips -z $sz $sz "$here/assets/welcome-icon.png" --out "$iconset/icon_${sz}x${sz}.png" >/dev/null 2>&1
      sips -z $((sz*2)) $((sz*2)) "$here/assets/welcome-icon.png" --out "$iconset/icon_${sz}x${sz}@2x.png" >/dev/null 2>&1
    done
    iconutil -c icns "$iconset" -o "$app/Contents/Resources/Welcome.icns" >/dev/null 2>&1 || true
  fi
  codesign --force -s - "$app" >/dev/null 2>&1 || true
  touch "$app"
  /System/Library/Frameworks/CoreServices.framework/Frameworks/LaunchServices.framework/Support/lsregister -f "$app" >/dev/null 2>&1 || true
  [ -f "$btagent" ] && launchctl bootstrap "gui/$uid" "$btagent" >/dev/null 2>&1 || true
  launchctl bootstrap "gui/$uid" "$agent" 2>/dev/null || launchctl kickstart -k "gui/$uid/local.welcome.app" >/dev/null 2>&1 || true
  up=no
  for _ in $(seq 1 40); do
    curl -fsS -m 2 -o /dev/null http://127.0.0.1:1987/ 2>/dev/null && { up=yes; break; }
    sleep 1
  done
  if [ "$up" != yes ]; then
    say "Welcome was installed but did not start. The last lines of $log:"
    tail -n 8 "$log" 2>/dev/null || true
    exit 1
  fi
  link=$("$bin/netatmo-local" gui-link 2>/dev/null || true)
  open "${link:-http://127.0.0.1:1987/}" >/dev/null 2>&1 || say "Open http://127.0.0.1:1987/ in your browser."
  say "Welcome is running. Open it any time from Applications > Welcome. Stop it with ./stop.sh."
}
if [ "$os" = Darwin ] && [ "$docker_route" != yes ]; then macos_native; exit 0; fi

# Which container tool is installed (override with WELCOME_ENGINE=podman).
engine=${WELCOME_ENGINE:-$(command -v docker || command -v podman || true)}
docker() { "$engine" "$@"; }
desktop_steps() {
  say "  1. Open Docker Desktop and wait until it says it is running."
  say "  2. Open Settings, then Resources, then Network."
  say "  3. Turn on 'Enable host networking' and 'Use kernel networking for UDP'."
  say "  4. Click 'Apply & restart', then run ./install.sh again."
}
if [ "$os" != Linux ] && [ "$(basename "${engine:-none}")" != docker ]; then
  say "Welcome needs Docker Desktop on this computer ($osname)."
  [ -n "$engine" ] && say "Podman does not work for Welcome here: it cannot share this computer's network with the camera."
  say "Install it from https://www.docker.com/products/docker-desktop/ , open it once, then:"
  desktop_steps
  exit 1
fi
[ -n "$engine" ] || { say "Welcome needs Docker. Install it from https://docs.docker.com/get-docker/ , start it, then run ./install.sh again."; exit 1; }

# Offer to install the Bluetooth tool Welcome uses for Wi-Fi setup, when this computer has a Bluetooth
# adapter but not the tool. Installing needs administrator rights, so it is never done silently: the
# exact command is shown and only run if you answer y. Your package manager pulls in what it needs.
offer_bluetooth_tools() {
  local tool=${1:-bluetoothctl} sysdir=${2:-/sys/class/bluetooth} pm="" cmd="" sudo="sudo "
  [ "$os" = Linux ] || return 0
  ls "$sysdir" 2>/dev/null | grep -q . || return 0      # no adapter: nothing to install it for
  command -v "$tool" >/dev/null && return 0
  [ "$(id -u)" = 0 ] && sudo=""
  if   command -v apt-get >/dev/null; then pm=apt;    cmd="apt-get install -y bluez"
  elif command -v dnf     >/dev/null; then pm=dnf;    cmd="dnf install -y bluez"
  elif command -v pacman  >/dev/null; then pm=pacman; cmd="pacman -S --noconfirm bluez bluez-utils"
  elif command -v zypper  >/dev/null; then pm=zypper; cmd="zypper --non-interactive install bluez"
  else
    say "This computer has a Bluetooth adapter but not '$tool'. Install your distribution's 'bluez' package for Wi-Fi setup, then run ./install.sh again."
    return 0
  fi
  local full="${sudo}${cmd} && ${sudo}systemctl enable --now bluetooth"
  say "This computer has a Bluetooth adapter but not '$tool', which Welcome uses for Wi-Fi setup."
  say "Your package manager ($pm) can install it and everything it needs:"
  say "    $full"
  if [ "$dry" = yes ]; then say "(Dry run: not installing.)"; return 0; fi
  if [ "$yes" = yes ] || [ ! -t 0 ]; then
    say "Not installing automatically (it needs administrator rights). Run the command above if you want Wi-Fi setup, then ./install.sh again. A network cable works without it."
    return 0
  fi
  local answer; read -r -p "Run it now? [y/N] " answer
  case "$answer" in
    y|Y) if sh -c "$full"; then say "Bluetooth tools installed."; else say "That did not finish. Wi-Fi setup stays off; a network cable still works."; fi ;;
    *)   say "Skipped. A network cable works without it." ;;
  esac
}

# What this will do, shown before anything changes.
bt_possible=no
[ "$os" = Linux ] && command -v bluetoothctl >/dev/null && ls /sys/class/bluetooth 2>/dev/null | grep -q . && bt_possible=yes
say "Welcome Local installer. This is what it will do:"
say "  1. Download the Welcome app ($image) with $(basename "$engine"), if you do not have it yet."
say "  2. Create one storage space named '$volume' that keeps your camera connections."
say "  3. Start the Welcome app. It can be opened only from this computer (http://127.0.0.1:1987/)"
say "     and talks only to your cameras and your browser."
if [ "$bt_possible" = yes ]; then
  say "  4. This computer has Bluetooth, so it also starts a small background program (Python) that lets"
  say "     Welcome send your Wi-Fi details to a camera over Bluetooth. Its files are in $state."
fi
say "  $([ "$bt_possible" = yes ] && echo 5 || echo 4). Open your browser. Nothing is sent to the internet except the app download."
say "To stop: ./stop.sh. To also erase your cameras: $(basename "$engine") volume rm $volume"
if [ "$os" != Linux ]; then
  say "Before this works, Docker Desktop needs to be running with these settings:"
  desktop_steps
  say "Wi-Fi setup over Bluetooth is not available on $osname yet; add a camera with a network cable."
fi
offer_bluetooth_tools
if [ "$dry" = yes ]; then say "Dry run: nothing was changed."; exit 0; fi
if [ "$yes" != yes ] && [ -t 0 ]; then
  printf 'Continue? [Y/n] '; read -r reply
  case "$reply" in n|N|no|NO) say "Cancelled. Nothing was changed."; exit 0 ;; esac
fi
docker info >/dev/null 2>&1 || { say "$(basename "$engine") is not running. Start it, wait until it says it is running, then run ./install.sh again."; exit 1; }

mkdir -p "$state"

# 1. The app image: pulled from the registry, or loaded from a tarball next to this script.
if ! docker image inspect "$image" >/dev/null 2>&1; then
  say "Downloading the app image ..."
  docker pull "$image" >/dev/null 2>&1 || true
fi
if ! docker image inspect "$image" >/dev/null 2>&1; then
  tarball=$(ls welcome-local-image*.tar.gz 2>/dev/null | head -1 || true)
  if [ -n "$tarball" ]; then
    say "Loading $tarball ..."
    docker load -i "$tarball" >/dev/null
    docker image inspect "$image" >/dev/null 2>&1 || docker tag welcome-local:preview "$image"
  else
    say "Could not download '$image'. Check your internet connection, or put welcome-local-image*.tar.gz next to this script and run it again."
    exit 1
  fi
fi
platform=()
case "$(uname -m)" in x86_64|amd64) ;; *) platform=(--platform linux/amd64) ;; esac

# 2. Bluetooth helper: only where this computer can reach a Bluetooth radio from a script.
bluetooth=no
if [ "$os" = Linux ] && command -v bluetoothctl >/dev/null && ls /sys/class/bluetooth 2>/dev/null | grep -q .; then
  if ! python3 - "$runtime/bluetooth.sock" <<'PY' 2>/dev/null
import socket, sys
s = socket.socket(socket.AF_UNIX); s.settimeout(1); s.connect(sys.argv[1])
PY
  then
    nohup python3 scripts/platform/bluetooth-helper.py "$runtime" >"$state/helper.log" 2>&1 &
    echo $! >"$state/helper.pid"
    sleep 1
  fi
  bluetooth=yes
else
  :
fi

# 3. One-time ownership fix: a new Docker volume belongs to root, the app does not.
docker run --rm "${platform[@]}" --user 0:0 --network none --read-only --cap-drop ALL \
  --cap-add CHOWN --cap-add DAC_OVERRIDE --cap-add FOWNER --security-opt no-new-privileges:true \
  -v "$volume":/var/lib/netatmo-welcome-local "$image" prepare >/dev/null

# 4. The app.
docker rm -f "$name" >/dev/null 2>&1 || true
mounts=(-v "$volume":/var/lib/netatmo-welcome-local)
[ "$bluetooth" = yes ] && mounts+=(-v "$runtime":/run/welcome-bluetooth:ro --group-add "$(id -g)")
docker run -d --name "$name" --restart unless-stopped --network host "${platform[@]}" \
  --read-only --cap-drop ALL --security-opt no-new-privileges:true \
  --user 65532:65532 --tmpfs /tmp -e NETATMO_INSTALLATION=container \
  "${mounts[@]}" "$image" >/dev/null

for _ in $(seq 1 40); do
  docker logs "$name" 2>&1 | grep -q "Private setup session running" && break
  sleep 1
done

# 5. Make sure the page is really reachable from this computer before saying so.
if ! curl -fsS -m 3 -o /dev/null http://127.0.0.1:1987/ 2>/dev/null; then
  docker rm -f "$name" >/dev/null 2>&1 || true
  if [ "$os" != Linux ]; then
    say "Welcome could not start on $osname yet."
    say "Docker Desktop and Podman run containers inside a hidden Linux machine, so the page and the camera"
    say "connection do not reach this computer. A native $osname version is needed; it is not available yet."
    case "$(basename "$engine")" in
      docker) say "Check these Docker Desktop settings, then run ./install.sh again:"; desktop_steps
              say "If the page still does not open, Docker Desktop cannot give Welcome access to your network on this computer." ;;
    esac
  else
    say "Welcome started but its page is not reachable at http://127.0.0.1:1987/. Run: $(basename "$engine") logs $name"
  fi
  exit 1
fi

# 6. Open the browser with this computer's private link (never printed).
link=$(docker exec "$name" /opt/netatmo-welcome-local/netatmo-local --data-dir /var/lib/netatmo-welcome-local gui-link 2>/dev/null || true)
[ -n "$link" ] || link="http://127.0.0.1:1987/"
case "$os" in
  Darwin) open "$link" >/dev/null 2>&1 || say "Open http://127.0.0.1:1987/ in your browser." ;;
  *) xdg-open "$link" >/dev/null 2>&1 || say "Open http://127.0.0.1:1987/ in your browser." ;;
esac
say "Welcome is running. The private link to the page is not printed here; to get it any time, even after clearing the screen: ./welcome.sh --url"
say "Stop it with ./stop.sh."
