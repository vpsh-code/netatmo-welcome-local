#!/usr/bin/env bash
set -euo pipefail
[[ $EUID == 0 && ${1:-} == --keep-pairings && $# == 1 ]] || { echo 'Usage: sudo bash uninstall-native.sh --keep-pairings'; exit 1; }
for name in netatmo-welcome-apple.service netatmo-welcome-local.service; do
  if [[ -f /etc/systemd/system/$name ]]; then
    systemctl disable --now "$name"
    rm -- "/etc/systemd/system/$name"
  fi
done
systemctl daemon-reload
if [[ -L /usr/local/bin/netatmo-local && $(readlink /usr/local/bin/netatmo-local) == /opt/netatmo-welcome-local/netatmo-local ]]; then rm -- /usr/local/bin/netatmo-local; fi
for f in go2rtc netatmo-local libdeep_filter_ladspa.so libcamnoise.so versions.lock THIRD_PARTY_NOTICES.md; do rm -f -- "/opt/netatmo-welcome-local/$f"; done
rmdir /opt/netatmo-welcome-local 2>/dev/null || true
printf '%s\n' 'Services removed. Data directory and dedicated user preserved. No camera unpair or reset performed.'
