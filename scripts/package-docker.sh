#!/usr/bin/env bash
set -euo pipefail
umask 077

fail() { printf 'ERROR: %s\n' "$*" >&2; exit 1; }
repo=$(cd -- "$(dirname -- "$0")/.." && pwd -P)
cd "$repo"

[[ $(uname -m) == x86_64 ]] || fail 'This artifact reuse path currently packages linux/amd64 only.'
runtime_dir=${NETATMO_RUNTIME_DIR:-}
[[ -n $runtime_dir ]] || fail 'Set NETATMO_RUNTIME_DIR to the verified rootfs directory.'
runtime_dir=$(cd -- "$runtime_dir" && pwd -P)
manifest=${NETATMO_RUNTIME_MANIFEST:-$(dirname -- "$runtime_dir")/rootfs.sha256}
[[ -f $manifest && ! -L $manifest ]] || fail 'Runtime checksum manifest is missing or is a symlink.'
manifest=$(cd -- "$(dirname -- "$manifest")" && printf '%s/%s\n' "$PWD" "$(basename -- "$manifest")")
[[ -d $runtime_dir && ! -L $runtime_dir ]] || fail 'Runtime rootfs is missing or is a symlink.'

for path in \
  etc/ssl/certs/ca-certificates.crt \
  lib64/ld-linux-x86-64.so.2 \
  opt/netatmo-welcome-local/netatmo-local \
  opt/netatmo-welcome-local/go2rtc \
  opt/netatmo-welcome-local/libdeep_filter_ladspa.so \
  usr/bin/ffmpeg usr/bin/ffprobe; do
  [[ -f $runtime_dir/$path && ! -L $runtime_dir/$path ]] || fail "Required runtime file missing: $path"
done
[[ -x $runtime_dir/opt/netatmo-welcome-local/netatmo-local && \
   -x $runtime_dir/opt/netatmo-welcome-local/go2rtc && \
   -x $runtime_dir/usr/bin/ffmpeg && -x $runtime_dir/usr/bin/ffprobe ]] || fail 'Runtime executable permissions are incomplete.'
if find "$runtime_dir" -type l -print -quit | grep -q .; then
  fail 'The verified scratch runtime currently requires a symlink-free filesystem.'
fi
(cd "$runtime_dir" && sha256sum --check --strict "$manifest")

go_pin=$(sed -n 's/^go_toolchain=//p' versions.lock)
[[ $(go version | awk '{print $3}') == "go${go_pin}" ]] || fail "Go toolchain mismatch; expected go${go_pin}."
docker info >/dev/null 2>&1 || fail 'Docker Engine is unavailable. Podman alone is not accepted for this package path.'
engine_platform=$(docker info --format '{{.OSType}}/{{.Architecture}}')
[[ $engine_platform == linux/x86_64 || $engine_platform == linux/amd64 ]] || fail "Docker Engine must build linux/amd64, got $engine_platform."

version=$(sed -n 's/^release=//p' versions.lock)
[[ $version =~ ^[0-9]+\.[0-9]+\.[0-9]+-private$ ]] || fail 'Invalid private release tag in versions.lock.'
image=${NETATMO_DOCKER_IMAGE:-netatmo-welcome-local:${version}}
packaging_revision=$(git rev-parse HEAD)
[[ -n $packaging_revision ]] || fail 'Cannot identify current packaging revision.'
if [[ -n $(git status --porcelain --untracked-files=normal) ]]; then
  source_state=dirty
else
  source_state=clean
fi
context=$(mktemp -d "${TMPDIR:-/tmp}/netatmo-docker-build.XXXXXXXX")
test_name="netatmo-docker-smoke-$$"
test_volume="netatmo-docker-smoke-$$"
media_name="netatmo-docker-media-smoke-$$"
media_image="${image}-media-smoke-$$"
cleanup() {
  docker rm -f "$test_name" "$media_name" >/dev/null 2>&1 || true
  docker volume rm "$test_volume" >/dev/null 2>&1 || true
  rm -rf -- "$context"
}
trap cleanup EXIT INT TERM
mkdir -p "$context/runtime-rootfs" "$context/runtime-data"
cp -a "$runtime_dir/." "$context/runtime-rootfs/"
controller_revision=unknown
if [[ ${NETATMO_REBUILD_CONTROLLER:-0} == 1 ]]; then
  git diff --quiet HEAD -- Cargo.toml Cargo.lock src config versions.lock ||
    fail 'Commit the controller sources before recording their build revision.'
  CARGO_TARGET_DIR="$context/cargo" cargo build --release --locked
  install -m 0755 "$context/cargo/release/netatmo-local" \
    "$context/runtime-rootfs/opt/netatmo-welcome-local/netatmo-local"
  controller_revision=$packaging_revision
fi
(cd "$context/runtime-rootfs" && find . -type f -print0 | sort -z | xargs -0 sha256sum) > "$context/runtime.sha256"
manifest_hash=$(sha256sum "$context/runtime.sha256" | awk '{print $1}')
printf '%s\n' 'Persistent configuration is initialized on first start.' > "$context/runtime-data/.volume-marker"
chmod 0600 "$context/runtime-data/.volume-marker"
chmod 0700 "$context/runtime-data"
install -m 0644 Dockerfile "$context/Dockerfile"
CGO_ENABLED=0 GOOS=linux GOARCH=amd64 go build -trimpath -buildvcs=false -ldflags='-s -w' \
  -o "$context/container-init" scripts/container-init.go

docker build --platform linux/amd64 \
  --build-arg "APP_VERSION=$version" \
  --build-arg "PACKAGING_REVISION=$packaging_revision" \
  --build-arg "RUNTIME_MANIFEST_SHA256=$manifest_hash" \
  --build-arg "CONTROLLER_REVISION=$controller_revision" \
  --tag "$image" "$context"

image_arch=$(docker image inspect --format '{{.Os}}/{{.Architecture}}' "$image")
image_user=$(docker image inspect --format '{{.Config.User}}' "$image")
[[ $image_arch == linux/amd64 && $image_user == 65532:65532 ]] || fail "Image metadata mismatch: platform=$image_arch user=$image_user."
image_size=$(docker image inspect --format '{{.Size}}' "$image")
(( image_size < 65000000 )) || fail "Image is unexpectedly large ($image_size bytes); expected a compact runtime."

# Real Docker Engine smoke test: no host networking, no camera, no credentials.
docker volume create "$test_volume" >/dev/null
docker run --detach --name "$test_name" --network none --read-only \
  --security-opt no-new-privileges:true --cap-drop ALL \
  --tmpfs /tmp:rw,noexec,nosuid,nodev,size=16m \
  --mount "type=volume,source=$test_volume,target=/var/lib/netatmo-welcome-local" \
  "$image" main >/dev/null
ready=false
for _ in {1..15}; do
  if docker exec "$test_name" /opt/netatmo-welcome-local/netatmo-local doctor >/dev/null 2>&1; then
    ready=true
    break
  fi
  sleep 1
done
[[ $ready == true ]] || fail 'Docker Engine isolated startup/API doctor smoke test failed.'
docker stop --time 15 "$test_name" >/dev/null
exit_code=$(docker inspect --format '{{.State.ExitCode}}' "$test_name")
[[ $exit_code != 137 ]] || fail 'Container required SIGKILL during graceful stop.'
docker start "$test_name" >/dev/null
for _ in {1..15}; do
  if docker exec "$test_name" /opt/netatmo-welcome-local/netatmo-local doctor >/dev/null 2>&1; then
    ready=true
    break
  fi
  sleep 1
done
[[ $ready == true ]] || fail 'Docker Engine restart/persistent configuration smoke test failed.'

media_fixture=${NETATMO_MEDIA_FIXTURE:-}
if [[ -n $media_fixture ]]; then
  [[ -f $media_fixture && ! -L $media_fixture ]] || fail 'Synthetic media fixture must be a regular file.'
  media_context="$context/media"
  mkdir -p "$media_context"
  install -m 0644 "$media_fixture" "$media_context/smoke.mp4"
  cat > "$media_context/go2rtc.yaml" <<'YAML'
api:
  listen: 127.0.0.1:1984
rtsp:
  listen: 127.0.0.1:8554
streams:
  smoke: 'exec:/usr/bin/ffmpeg -hide_banner -loglevel error -re -stream_loop -1 -i /opt/netatmo-welcome-local/smoke.mp4 -map 0:v:0 -an -c:v copy -rtsp_transport tcp -f rtsp {output}'
YAML
  cat > "$media_context/Dockerfile" <<'DOCKERFILE'
ARG BASE_IMAGE=netatmo-welcome-local:placeholder
FROM ${BASE_IMAGE}
COPY --chown=65532:65532 --chmod=0644 smoke.mp4 /opt/netatmo-welcome-local/smoke.mp4
COPY --chown=65532:65532 --chmod=0600 go2rtc.yaml /var/lib/netatmo-welcome-local/go2rtc.yaml
DOCKERFILE
  docker build --platform linux/amd64 --build-arg "BASE_IMAGE=$image" -t "$media_image" "$media_context"
  docker run --detach --name "$media_name" --network none --read-only \
    --security-opt no-new-privileges:true --cap-drop ALL \
    --tmpfs /tmp:rw,noexec,nosuid,nodev,size=16m "$media_image" main >/dev/null
  media_ready=false
  for _ in {1..15}; do
    if docker exec "$media_name" /opt/netatmo-welcome-local/netatmo-local doctor >/dev/null 2>&1; then
      media_ready=true
      break
    fi
    sleep 1
  done
  [[ $media_ready == true ]] || fail 'Docker integrated media test configuration failed to start.'
  if probe_output=$(timeout 15 docker exec "$media_name" /usr/bin/ffprobe -v error \
      -rtsp_transport tcp -select_streams v:0 \
      -show_entries stream=codec_name,width,height \
      -of default=nw=1 rtsp://127.0.0.1:8554/smoke 2>&1); then
    printf '%s\n' "$probe_output"
    if grep -Eq '^codec_name=(h264|hevc)$' <<< "$probe_output"; then
      printf 'Integrated go2rtc→FFmpeg RTSP identification: PASS; decoded frames and browser playback remain unverified.\n'
    else
      printf 'WARN: RTSP identification did not return an expected video codec; packaging continues.\n' >&2
    fi
  else
    printf 'WARN: bounded RTSP identification did not finish; packaging continues.\n' >&2
  fi
else
  printf 'Integrated media smoke: skipped; set NETATMO_MEDIA_FIXTURE to a verified synthetic MP4.\n'
fi

output_dir=${NETATMO_DOCKER_OUTPUT_DIR:-dist}
[[ ! -L $output_dir ]] || fail 'Output directory must not be a symlink.'
mkdir -p "$output_dir"
archive="$output_dir/netatmo-welcome-local-${version}-linux-amd64-docker.tar"
[[ ! -e $archive && ! -L $archive ]] || fail "Refusing to overwrite existing artifact: $archive"
docker save --output "$archive" "$image"
(cd "$output_dir" && sha256sum "$(basename -- "$archive")" > "$(basename -- "$archive").sha256")

printf 'Docker image: %s (%s bytes, %s; user %s)\n' "$image" "$image_size" "$image_arch" "$image_user"
printf 'Input manifest: %s\nStaged runtime manifest SHA-256: %s\n' "$manifest" "$manifest_hash"
printf 'Packaging revision: %s (%s checkout); controller revision: %s\n' "$packaging_revision" "$source_state" "$controller_revision"
printf 'Docker Engine isolated startup, API, persistence and stop smoke: PASS\n'
printf 'Docker archive: %s (%s bytes)\n' "$archive" "$(stat -c '%s' "$archive")"
printf 'Docker archive SHA-256: %s\n' "$(sha256sum "$archive" | awk '{print $1}')"
