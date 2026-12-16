#!/usr/bin/env bash
# Update Welcome Local to the newest version, however you run it. Your cameras are kept.
#   ./update.sh              update the helper scripts, then the app
#   ./update.sh --dry-run    show what it would do, change nothing
#   ./update.sh --scripts    only refresh these helper scripts (./pair.sh, ./doctor.sh, ...)
# It works out how Welcome runs here: native on a Mac, the one-container install (./install.sh),
# or Docker Compose (for example next to Frigate). It never touches Frigate or any other container.
# Optional environment: WELCOME_RAW (where the scripts come from), WELCOME_ENGINE (docker or podman)
set -euo pipefail
cd "$(dirname -- "$0")"
dry=no; only_scripts=no; scripts_done=no
for a in "$@"; do
  case "$a" in
    --dry-run) dry=yes ;;
    --scripts) only_scripts=yes ;;
    --scripts-done) scripts_done=yes ;;   # internal: the new copy of this script continues after a refresh
    --help|-h) sed -n '2,8p' "$0"; exit 0 ;;
    *) echo "Unknown option: $a (try --help)"; exit 2 ;;
  esac
done
say() { printf '%s\n' "$*"; }
run() { if [ "$dry" = yes ]; then say "  would run: $*"; else "$@"; fi; }
raw=${WELCOME_RAW:-https://raw.githubusercontent.com/vpsh-code/netatmo-welcome-local/main}
files="install.sh update.sh pair.sh doctor.sh stop.sh welcome.sh"

# 1. The helper scripts. A git clone pulls; a folder of copied files downloads them again.
if [ "$scripts_done" = no ]; then
  if git rev-parse --is-inside-work-tree >/dev/null 2>&1; then
    say "Updating the scripts with git (fast-forward only)..."
    if [ "$dry" = yes ]; then say "  would run: git pull --ff-only"
    else git pull --ff-only || { say "git could not fast-forward (you have local changes?). Resolve that, then run ./update.sh again."; exit 1; }; fi
  else
    say "Refreshing the scripts from $raw ..."
    tmp=$(mktemp -d); trap 'rm -rf "$tmp"' EXIT
    for f in $files; do
      if [ "$dry" = yes ]; then say "  would download: $f"; continue; fi
      curl -fsSL "$raw/$f" -o "$tmp/$f" || { say "Could not download $f. Check this computer's internet access."; exit 1; }
      bash -n "$tmp/$f" || { say "$f did not download correctly. Nothing was changed."; exit 1; }
    done
    if [ "$dry" = no ]; then for f in $files; do chmod +x "$tmp/$f"; mv -f "$tmp/$f" "./$f"; done; fi
  fi
  [ "$only_scripts" = yes ] && { say "Scripts are up to date."; exit 0; }
  # Continue with the new copy of this script (the old one may have changed under us).
  [ "$dry" = yes ] || exec ./update.sh --scripts-done
fi

# 2. The app.
os=$(uname -s)
if [ "$os" = Darwin ] && { [ -f "$HOME/Library/LaunchAgents/local.welcome.app.plist" ] || [ -d "$HOME/.welcome-local/current" ]; }; then
  say "Updating the Mac app..."
  [ "$dry" = yes ] && { say "  would run: ./install.sh --yes"; exit 0; }
  exec ./install.sh --yes
fi
engine=${WELCOME_ENGINE:-$(command -v docker || command -v podman || true)}
[ -n "$engine" ] || { say "Docker (or Podman) was not found."; exit 1; }
here=$(pwd -P)
id=""
for d in "$here" "$(pwd)"; do
  id=$("$engine" ps -a -q --filter "label=com.docker.compose.project.working_dir=$d" --filter "label=com.docker.compose.service=local" 2>/dev/null | head -1)
  [ -n "$id" ] && break
done
if [ -n "$id" ]; then
  # Docker Compose: reuse exactly the files this installation was started with.
  cfg=$("$engine" inspect -f '{{index .Config.Labels "com.docker.compose.project.config_files"}}' "$id")
  wd=$("$engine" inspect -f '{{index .Config.Labels "com.docker.compose.project.working_dir"}}' "$id")
  args=(--project-directory "$wd"); IFS=, read -ra list <<<"$cfg"
  for f in "${list[@]}"; do args+=(-f "$f"); done
  say "Updating the Docker Compose install in $wd ..."
  say "  (only Welcome's own containers are replaced; the camera storage is kept)"
  run "$engine" compose "${args[@]}" pull
  run "$engine" compose "${args[@]}" up -d
elif "$engine" ps -a --format '{{.Names}}' | grep -qx "${WELCOME_NAME:-welcome-local}"; then
  say "Updating the one-container install..."
  [ "$dry" = yes ] && { say "  would run: ./install.sh --yes"; exit 0; }
  exec ./install.sh --yes
else
  say "No Welcome install found here. Install it with ./install.sh"
  exit 1
fi
[ "$dry" = yes ] && { say "Dry run: nothing was changed."; exit 0; }
say "Updated. Check it with ./pair.sh --list (your cameras are kept)."
