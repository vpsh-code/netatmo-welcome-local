#!/usr/bin/env bash
# Installs a verified private native tarball on a clean Debian 12 amd64 machine.
set -euo pipefail
umask 077
fail(){ printf 'ERROR: %s\n' "$*" >&2; exit 1; }
[[ $EUID == 0 ]] || fail 'Run sudo bash install-native.sh from the extracted package.'
cd "$(dirname -- "$0")"
[[ ${1:-} == --private-baseline && $# == 1 ]] || fail 'Explicit --private-baseline required: historic FFmpeg has unresolved vulnerabilities.'
sha256sum --strict -c SHA256SUMS
[[ $(uname -m) == x86_64 ]] || fail 'x86-64 required.'
. /etc/os-release
expected_ffmpeg=$(sed -n 's/^ffmpeg_debian_version=//p' versions.lock)
[[ -n $expected_ffmpeg ]] || fail 'Missing pinned FFmpeg version.'
[[ $ID == debian && $VERSION_ID == 12 ]] || fail 'Native preview supports Debian 12 only. Use the container for other distributions.'
[[ -d /run/systemd/system ]] || fail 'systemd required.'
[[ $(dpkg-query -W -f='${Version}' ffmpeg 2>/dev/null || true) == "$expected_ffmpeg" ]] || fail 'Exact reference FFmpeg is not installed. No automatic downgrade; use the private container instead.'
for cmd in ffmpeg ffprobe ss runuser useradd systemctl ldd; do command -v "$cmd" >/dev/null || fail "$cmd required"; done
for path in /opt/netatmo-welcome-local /var/lib/netatmo-welcome-local /etc/systemd/system/netatmo-welcome-local.service /etc/systemd/system/netatmo-welcome-apple.service /usr/local/bin/netatmo-local; do
  [[ ! -e $path && ! -L $path ]] || fail "Existing path $path; use a clean test host. No overwrite."
done
! getent passwd netatmolocal >/dev/null || fail 'Existing netatmolocal user; use a clean host.'
if ss -H -ltnu | awk '$5 ~ /:(1984|1986|8554|8555|8558|8559|8443|8444)$/ {found=1} END{exit !found}'; then fail 'Required port already in use; no services changed.'; fi
for f in netatmo-local libdeep_filter_ladspa.so; do
  result=$(ldd "./$f") || fail "Cannot load $f"
  [[ $result != *'not found'* ]] || fail "Missing library for $f"
done
./netatmo-local --version
ffmpeg -hide_banner -v error -f lavfi -i 'anullsrc=r=48000:cl=mono' -t 1 -af "ladspa=file=./libdeep_filter_ladspa.so:plugin=deep_filter_mono:controls=100|-10|30|20|0|0.02" -f null - || fail 'DeepFilterNet load test failed'
useradd --system --user-group --no-create-home --shell /usr/sbin/nologin netatmolocal
install -d -m 0755 /opt/netatmo-welcome-local
install -m 0755 go2rtc netatmo-local /opt/netatmo-welcome-local/
install -m 0644 libdeep_filter_ladspa.so versions.lock THIRD_PARTY_NOTICES.md /opt/netatmo-welcome-local/
install -d -o netatmolocal -g netatmolocal -m 0700 /var/lib/netatmo-welcome-local
runuser -u netatmolocal -- /opt/netatmo-welcome-local/netatmo-local init
install -m 0644 netatmo-welcome-local.service netatmo-welcome-apple.service /etc/systemd/system/
ln -s /opt/netatmo-welcome-local/netatmo-local /usr/local/bin/netatmo-local
systemctl daemon-reload
systemctl enable --now netatmo-welcome-local.service
for _ in {1..15}; do
  if runuser -u netatmolocal -- /opt/netatmo-welcome-local/netatmo-local doctor >/dev/null 2>&1; then
    echo 'Standalone service ready. Use sudo -u netatmolocal netatmo-local discover.'; exit 0
  fi
  sleep 1
done
systemctl stop netatmo-welcome-local.service
fail 'Startup check failed. Service stopped, configuration preserved. Review systemctl status locally.'
