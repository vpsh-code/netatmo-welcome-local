#!/bin/bash
# Run against a local image, a trusted patched go2rtc checkout and synthetic media.
set -euo pipefail
cd "$(dirname "$0")/../.."
image=${1:?local image}
source_tree=${2:?patched go2rtc checkout}
cargo fmt --all -- --check
cargo test --locked --offline
python3 -m unittest scripts/platform/test_bluetooth_helper.py
python3 -m unittest discover -s tests -p test_relay.py
./scripts/test-install-dry-run.sh
./scripts/test-update-dry-run.sh
# Reject bogus input locally, before any camera connection.
for op in get on off; do
  if result=$(docker run --rm --pull never --network none --read-only --cap-drop ALL \
    --security-opt no-new-privileges --entrypoint /opt/netatmo-welcome-local/go2rtc \
    "$image" camera-led "$op" </dev/null 2>&1); then exit 1; fi
  case "$result" in *'Monitoring light operation failed'*) ;; *) echo 'LED input check failed' >&2; exit 1 ;; esac
done
for mode in combined split; do
  research/acceptance/compare.sh "$image" "$mode" "$source_tree"
done
