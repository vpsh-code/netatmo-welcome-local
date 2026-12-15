#!/usr/bin/env bash
set -euo pipefail
umask 077
die() { echo "ERROR: $*" >&2; exit 1; }
rootfs= manifest= output=
while (($#)); do
  case "$1" in
    --rootfs) (($# >= 2)) || die 'Missing --rootfs'; rootfs=$2; shift 2 ;;
    --manifest) (($# >= 2)) || die 'Missing --manifest'; manifest=$2; shift 2 ;;
    --output) (($# >= 2)) || die 'Missing --output'; output=$2; shift 2 ;;
    *) die "Unknown argument: $1" ;;
  esac
done
[[ -d $rootfs && -f $manifest && -n $output ]] || die 'Pass --rootfs, --manifest and --output.'
[[ $(uname -m) == x86_64 ]] || die 'AMD64 host required.'
rootfs=$(realpath "$rootfs"); manifest=$(realpath "$manifest"); mkdir -p "$output"; output=$(realpath "$output")
(cd "$rootfs" && sha256sum --check --strict "$manifest")
for path in opt/netatmo-welcome-local/netatmo-local opt/netatmo-welcome-local/go2rtc opt/netatmo-welcome-local/libdeep_filter_ladspa.so usr/bin/ffmpeg usr/bin/ffprobe; do
  [[ -f $rootfs/$path ]] || die "Missing payload: $path"
done
appver=$("$rootfs/lib64/ld-linux-x86-64.so.2" --library-path "$rootfs/lib/x86_64-linux-gnu" "$rootfs/opt/netatmo-welcome-local/netatmo-local" --version | awk '{print $NF}')
[[ $appver =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]] || die "Invalid app version: $appver"
script_dir=$(cd "$(dirname -- "$0")" && pwd)
rpm_dir="$script_dir/rpm"
work=$(mktemp -d "$output/.rpm-build.XXXXXXXX")
image="netatmo-native-rpm-builder:${appver}-$$"
container=
cleanup() {
  [[ -z $container ]] || docker rm -f "$container" >/dev/null 2>&1 || true
  docker image rm "$image" >/dev/null 2>&1 || true
  rm -rf -- "$work"
}
trap cleanup EXIT
ctx="$work/context"
mkdir -p "$ctx/payload/opt/netatmo-welcome-local" "$ctx/payload/usr/lib/systemd/system" "$ctx/payload/usr/local/bin" "$ctx/payload/usr/share/doc/netatmo-welcome-local"
install -m 0755 "$rootfs/opt/netatmo-welcome-local/netatmo-local" "$rootfs/opt/netatmo-welcome-local/go2rtc" "$rootfs/usr/bin/ffmpeg" "$rootfs/usr/bin/ffprobe" "$ctx/payload/opt/netatmo-welcome-local/"
install -m 0644 "$rootfs/opt/netatmo-welcome-local/libdeep_filter_ladspa.so" "$ctx/payload/opt/netatmo-welcome-local/"
install -m 0644 "$script_dir/../../LICENSE" "$ctx/payload/usr/share/doc/netatmo-welcome-local/copyright"
install -m 0644 "$script_dir/../../THIRD_PARTY_NOTICES.md" "$ctx/payload/usr/share/doc/netatmo-welcome-local/"
install -m 0644 "$script_dir/../../config/netatmo-welcome-local.service" "$ctx/payload/usr/lib/systemd/system/"
install -m 0644 "$script_dir/../../config/netatmo-welcome-apple.service" "$ctx/payload/usr/lib/systemd/system/"
for unit in "$ctx/payload/usr/lib/systemd/system/"*.service; do
  sed -i '/^WorkingDirectory=/a Environment="PATH=/opt/netatmo-welcome-local:/usr/local/sbin:/usr/local/bin:/usr/sbin:/usr/bin:/sbin:/bin"\nEnvironment="LADSPA_PATH=/opt/netatmo-welcome-local"' "$unit"
done
ln -s /opt/netatmo-welcome-local/netatmo-local "$ctx/payload/usr/local/bin/netatmo-local"
tar --owner=0 --group=0 --numeric-owner -czf "$ctx/payload.tar.gz" -C "$ctx/payload" .
install -m 0644 "$rpm_dir/netatmo-welcome-local.spec" "$ctx/"
install -m 0644 "$rpm_dir/Dockerfile" "$ctx/"
docker build --platform linux/amd64 --build-arg "PACKAGE_VERSION=$appver" --build-arg PACKAGE_RELEASE=1.private -t "$image" "$ctx"
container=$(docker create "$image")
rpm_name="netatmo-welcome-local-${appver}-1.private.x86_64.rpm"
docker cp "$container:/out/$rpm_name" "$output/$rpm_name"
docker rm "$container" >/dev/null; container=
if [[ -f $output/netatmo-welcome-local_"$appver"~private1_amd64.deb && -f $output/netatmo-welcome-local-"$appver"-private-linux-amd64-standalone.tar.gz ]]; then
  (cd "$output" && sha256sum "netatmo-welcome-local_""$appver""~private1_amd64.deb" "netatmo-welcome-local-""$appver""-private-linux-amd64-standalone.tar.gz" "$rpm_name" > SHA256SUMS)
fi
printf 'RPM output:\n'; find "$output" -maxdepth 1 -type f -name '*.rpm' -printf '%f %s bytes\n'
