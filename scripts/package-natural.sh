#!/usr/bin/env bash
# Derive a Natural-engine image from an existing released image: only the Natural plugin and the
# controller are replaced. Nothing else in the image changes, and the base stays available for rollback.
# usage: package-natural.sh BASE_IMAGE NEW_TAG CONTROLLER_BINARY PLUGIN_SO
set -euo pipefail
base=${1:?base image} tag=${2:?new tag} controller=${3:?controller binary} plugin=${4:?plugin .so}
ctx=$(mktemp -d); trap 'rm -rf -- "$ctx"' EXIT
install -m 0755 "$controller" "$ctx/netatmo-local"
install -m 0755 "$plugin" "$ctx/libnatural.so"
cat > "$ctx/Dockerfile" <<DOCKER
FROM $base
COPY --chmod=0755 netatmo-local /opt/netatmo-welcome-local/netatmo-local
COPY --chmod=0755 libnatural.so /opt/netatmo-welcome-local/libnatural.so
DOCKER
docker build -q -t "$tag" "$ctx"
