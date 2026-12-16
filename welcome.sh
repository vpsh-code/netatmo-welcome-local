#!/usr/bin/env bash
# Welcome Local: one command for everyday use. Works for the one-container install (./install.sh), for
# Docker Compose (for example next to Frigate) and for the native Mac app.
#   ./welcome.sh --url            print the private link to the page (it is not shown anywhere else)
#   ./welcome.sh --open           open the page in this computer's browser
#   ./welcome.sh --status         is it running, which version, which cameras
#   ./welcome.sh --ambient on     add the Ambient and Voice Focus listening options to every camera (restarts Welcome)
#   ./welcome.sh --ambient off    take them away again (what was learned is kept)
#   ./welcome.sh --start | --stop | --update | --doctor | --pair [pair.sh options]
# Optional environment: WELCOME_NAME (container name, default welcome-local), WELCOME_ENGINE (docker or podman),
# WELCOME_TZ (POSIX time zone for the quiet-night window, for example CET-1CEST,M3.5.0,M10.5.0/3).
set -uo pipefail
cd "$(dirname -- "$0")"
os=$(uname -s)
engine=${WELCOME_ENGINE:-$(command -v docker || command -v podman || true)}
mac_bin=$HOME/.welcome-local/current/bin
datadir=/var/lib/netatmo-welcome-local
say() { printf '%s\n' "$*"; }
die() { say "$*" >&2; exit 1; }

# Where does Welcome run? Sets how="mac" or how="container" and name.
locate() {
  if [ "$os" = Darwin ] && [ -x "$mac_bin/netatmo-local" ]; then how=mac; return 0; fi
  [ -n "$engine" ] || die "Neither docker nor podman was found, and this is not the Mac app. Run ./install.sh first."
  name=${WELCOME_NAME:-}
  if [ -z "$name" ]; then
    # The one-container install is called welcome-local; the Compose setup next to Frigate is welcome-local-local-1.
    for c in welcome-local welcome-local-local-1; do
      if "$engine" ps --format '{{.Names}}' 2>/dev/null | grep -qx "$c"; then name=$c; break; fi
    done
  fi
  [ -n "$name" ] || die "Welcome is not running. Start it with ./welcome.sh --start (or ./install.sh the first time)."
  "$engine" ps --format '{{.Names}}' 2>/dev/null | grep -qx "$name" || die "The container '$name' is not running. Start it with ./welcome.sh --start."
  how=container
}

# Run the program's own command wherever it lives.
app() {
  if [ "$how" = mac ]; then "$mac_bin/netatmo-local" "$@"
  else "$engine" exec "$name" /opt/netatmo-welcome-local/netatmo-local --data-dir "$datadir" "$@"; fi
}

# The time zone rule for the quiet-night window (01:00 to 04:00 local). WELCOME_TZ wins; otherwise the full rule
# (with summer time) is read from this computer's zone file. A computer on UTC gives nothing: the engine then keeps
# whatever zone it already has instead of being reset to UTC.
posix_tz() {
  [ -n "${WELCOME_TZ:-}" ] && { say "$WELCOME_TZ"; return; }
  local r; r=$(tail -n1 /etc/localtime 2>/dev/null | tr -d '\r')
  case "$r" in UTC0|UTC|GMT0|"") return 0 ;; esac
  case "$r" in [A-Za-z\<]*[0-9]*) say "$r" ;; esac
}

cmd=${1:-help}; [ $# -gt 0 ] && shift
case "$cmd" in
  --url|-u|url)
    locate; link=$(app gui-link 2>/dev/null) || link=""
    [ -n "$link" ] || die "Could not get the link. Is Welcome fully started? Try ./doctor.sh"
    say "$link"
    say "(Keep this link to yourself: anyone who can open it on this computer can use the page. It only works on this computer;" >&2
    say " from another one, forward the port first: ssh -L 1987:127.0.0.1:1987 <this-computer>, then open the link there.)" >&2 ;;
  --open|open)
    locate; link=$(app gui-link 2>/dev/null) || link=""
    [ -n "$link" ] || die "Could not get the link. Try ./doctor.sh"
    if [ "$os" = Darwin ]; then open "$link" >/dev/null 2>&1 || say "Could not open a browser. Use: ./welcome.sh --url"
    else xdg-open "$link" >/dev/null 2>&1 || say "No desktop browser here. Use: ./welcome.sh --url"; fi ;;
  --status|-s|status)
    locate
    if [ "$how" = mac ]; then say "Running as the Mac app."
    else say "Running: container $name ($("$engine" inspect -f '{{.Config.Image}}' "$name" 2>/dev/null))"; fi
    say "Page: http://127.0.0.1:1987/   (the private link: ./welcome.sh --url)"
    say "Cameras:"; app status 2>/dev/null | sed 's/^/  /' || say "  (could not read the list)" ;;
  --ambient)
    locate; [ "$how" = container ] || die "Ambient and Voice Focus need the container install on Linux."
    case "${1:-}" in
      on)  tz=$(posix_tz)
           say "Adding the listening options${tz:+ (quiet-night window: $tz)}..."
           if [ -n "$tz" ]; then app natural-enable --tz "$tz"; else app natural-enable; fi || die "That did not work; nothing was restarted."
           "$engine" restart "$name" >/dev/null && say "Welcome restarted. Cameras reconnect in a few seconds; reload the page. Learning needs a few hours and gets better over days." ;;
      off) app natural-disable || die "That did not work; nothing was restarted."
           "$engine" restart "$name" >/dev/null && say "Taken away. What it learned stays on disk, so turning it on again continues where it left off." ;;
      *)   die "Use: ./welcome.sh --ambient on   or   ./welcome.sh --ambient off" ;;
    esac ;;
  --start|start)
    if [ "$os" != Darwin ] && [ -n "$engine" ] && "$engine" ps -a --format '{{.Names}}' 2>/dev/null | grep -qx welcome-local-local-1 && [ -z "${WELCOME_NAME:-}" ]; then
      "$engine" start welcome-local-local-1 >/dev/null && say "Started welcome-local-local-1 (the Compose setup). Use docker compose to change it."
    else exec ./install.sh --yes; fi ;;
  --stop|stop)
    if [ "$os" != Darwin ] && [ -n "$engine" ] && "$engine" ps --format '{{.Names}}' 2>/dev/null | grep -qx "${WELCOME_NAME:-welcome-local-local-1}" && ! "$engine" ps --format '{{.Names}}' 2>/dev/null | grep -qx welcome-local; then
      "$engine" stop "${WELCOME_NAME:-welcome-local-local-1}" >/dev/null && say "Stopped ${WELCOME_NAME:-welcome-local-local-1} (the Compose setup). Frigate is untouched."
    else exec ./stop.sh; fi ;;
  --update|update) exec ./update.sh "$@" ;;
  --doctor|doctor) exec ./doctor.sh "$@" ;;
  --pair|pair) exec ./pair.sh "$@" ;;
  help|--help|-h|*) sed -n '2,11p' "$0"; [ "$cmd" = help ] || [ "$cmd" = --help ] || [ "$cmd" = -h ] || exit 2 ;;
esac
