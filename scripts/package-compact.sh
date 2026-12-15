#!/usr/bin/env bash
# Build the compact single-layer scratch image from an explicit file list.
# Usage: package-compact.sh IMAGE_TAG CONTROLLER GO2RTC FFMPEG RUNTIME_ROOTFS
# RUNTIME_ROOTFS supplies only the pinned shared libraries and the DeepFilterNet LADSPA
# plugin (scripts/build-df-plugin.sh). No CA bundle: the only TLS client (check-updates) carries its own roots.
# Nothing is downloaded and no layer replaces another.
set -euo pipefail
set +x
[[ $# == 5 ]] || { echo "usage: $0 IMAGE CONTROLLER GO2RTC FFMPEG RUNTIME_ROOTFS" >&2; exit 2; }
image=$1; controller=$2; go2rtc=$3; ffmpeg=$4; base=$5
for f in "$controller" "$go2rtc" "$ffmpeg" \
  "$base/opt/netatmo-welcome-local/libdeep_filter_ladspa.so" \
  "$base/lib/x86_64-linux-gnu/libopus.so.0" "$base/lib/x86_64-linux-gnu/libc.so.6" \
  "$base/lib/x86_64-linux-gnu/libm.so.6" "$base/lib/x86_64-linux-gnu/libgcc_s.so.1" \
  "$base/lib64/ld-linux-x86-64.so.2"; do
  [[ -f $f ]] || { echo "missing input: $f" >&2; exit 1; }
done
ctx=$(mktemp -d); trap 'rm -rf "$ctx"' EXIT
root=$ctx/rootfs
install -d "$root/opt/netatmo-welcome-local" "$root/usr/bin" "$root/lib/x86_64-linux-gnu" \
  "$root/lib64" "$root/var/lib/netatmo-welcome-local"
install -m 0755 "$controller" "$root/opt/netatmo-welcome-local/netatmo-local"
install -m 0755 "$go2rtc" "$root/opt/netatmo-welcome-local/go2rtc"
install -m 0644 "$base/opt/netatmo-welcome-local/libdeep_filter_ladspa.so" "$root/opt/netatmo-welcome-local/"
install -m 0755 "$ffmpeg" "$root/usr/bin/ffmpeg"
install -d "$root/licenses"
install -m 0644 LICENSE LICENSE-MIT LICENSE-APACHE THIRD_PARTY_NOTICES.md "$root/licenses/"
if [[ -f $base/lib/x86_64-linux-gnu/COPYING.opus ]]; then
  install -m 0644 "$base/lib/x86_64-linux-gnu/COPYING.opus" "$root/licenses/"
fi
for lib in libopus.so.0 libc.so.6 libm.so.6 libgcc_s.so.1; do
  install -m 0755 "$base/lib/x86_64-linux-gnu/$lib" "$root/lib/x86_64-linux-gnu/$lib"
done
install -m 0755 "$base/lib64/ld-linux-x86-64.so.2" "$root/lib64/"
printf '%s\n' 'Persistent configuration is initialized on first start.' > "$root/var/lib/netatmo-welcome-local/.volume-marker"
chmod 0600 "$root/var/lib/netatmo-welcome-local/.volume-marker"
chmod 0700 "$root/var/lib/netatmo-welcome-local"
(cd "$root" && find . -type f -print0 | sort -z | xargs -0 sha256sum) > "$ctx/runtime.sha256"
cat > "$ctx/Dockerfile" <<'DOCKER'
FROM scratch
COPY --chown=0:0 rootfs/ /
COPY --chown=65532:65532 --chmod=0700 rootfs/var/lib/netatmo-welcome-local/ /var/lib/netatmo-welcome-local/
USER 65532:65532
WORKDIR /opt/netatmo-welcome-local
VOLUME ["/var/lib/netatmo-welcome-local"]
ENTRYPOINT ["/opt/netatmo-welcome-local/netatmo-local", "container"]
CMD ["gui"]
DOCKER
docker build --platform linux/amd64 --tag "$image" "$ctx" >/dev/null
# Without this FFmpeg cannot describe the H.264 it republishes, and iPhones cannot play it.
docker run --rm --network none --entrypoint /usr/bin/ffmpeg "$image" -hide_banner -bsfs | grep -qx extract_extradata
# iPhone and iPad live view needs AAC, which go2rtc reads from FFmpeg as ADTS.
docker run --rm --network none --read-only --cap-drop ALL --security-opt=no-new-privileges \
  --entrypoint /usr/bin/ffmpeg "$image" -v error -f lavfi -i sine=d=1 -c:a aac -f adts - >/dev/null
# Welcome's own camera check decodes the first audio track, which is AAC.
docker run --rm --network none --entrypoint /usr/bin/ffmpeg "$image" -hide_banner -decoders | grep -qE '^ A[^ ]* aac '
# Catch mismatched libc versions and missing encoder/plugin symbols offline.
docker run --rm --network none --read-only --cap-drop ALL --security-opt=no-new-privileges \
  --entrypoint /usr/bin/ffmpeg "$image" -v error -f lavfi -i sine=d=1 \
  -af 'aresample=48000,ladspa=file=/opt/netatmo-welcome-local/libdeep_filter_ladspa.so:plugin=deep_filter_mono:controls=100|-10|30|20|0|0.02' \
  -c:a libopus -f null -
echo "built $image"
total=$(find "$root" -type f -printf '%s\n' | awk '{s+=$1} END {print s}')
echo "installed bytes (uncompressed regular files): $total"
cp "$ctx/runtime.sha256" "${RUNTIME_MANIFEST_OUT:-/dev/null}" 2>/dev/null || true
