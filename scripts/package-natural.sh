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
# Gate: both plugins must load and run inside the image they ship in (glibc and library mismatches show up
# only here). A failure removes the tag so the image cannot be deployed by mistake.
le32() { printf "$(printf '\\x%02x\\x%02x\\x%02x\\x%02x' $(($1 & 255)) $(($1 >> 8 & 255)) $(($1 >> 16 & 255)) $(($1 >> 24 & 255)))"; }
wav_silence() { # rate: two seconds of 16-bit mono silence as a WAV stream (the image's FFmpeg reads WAV, not raw)
    local n=$(( $1 * 2 * 2 ))
    printf 'RIFF'; le32 $((36 + n)); printf 'WAVEfmt '; le32 16; printf '\x01\x00\x01\x00'; le32 "$1"; le32 $(( $1 * 2 )); printf '\x02\x00\x10\x00data'; le32 "$n"
    head -c "$n" /dev/zero
}
smoke() { # label plugin controls rate
    wav_silence "$4" | docker run --rm -i --entrypoint /usr/bin/ffmpeg "$tag" -hide_banner -v error \
        -i - -af "ladspa=file=/opt/netatmo-welcome-local/libnatural.so:plugin=$2:controls=$3" -f null - >/dev/null 2>&1 || {
        echo "error: $1 does not load in $tag; removing the tag" >&2; docker rmi "$tag" >/dev/null 2>&1; exit 1; }
}
smoke natural natural_mono "1|0|30|12" 16000
smoke voice-focus-removed dfn_removed_mono "20|150|959" 48000
echo "smoke test passed: natural_mono and dfn_removed_mono load and run in $tag" >&2
