#!/usr/bin/env bash
set -euo pipefail
umask 077

fail() { printf 'ERROR: %s\n' "$*" >&2; exit 1; }
usage() {
  cat <<'EOF'
Usage: packaging/native/build.sh --rootfs ROOTFS --manifest SHA256-MANIFEST --output DIR

Builds AMD64 DEB and standalone archive artifacts from a previously verified
integrated scratch runtime. It does not rebuild application dependencies.
EOF
}
rootfs=
manifest=
output=
while (($#)); do
  case "$1" in
    --rootfs) (($# >= 2)) || fail 'Missing --rootfs value'; rootfs=$2; shift 2 ;;
    --manifest) (($# >= 2)) || fail 'Missing --manifest value'; manifest=$2; shift 2 ;;
    --output) (($# >= 2)) || fail 'Missing --output value'; output=$2; shift 2 ;;
    -h|--help) usage; exit 0 ;;
    *) fail "Unknown argument: $1" ;;
  esac
done
[[ -n $rootfs && -n $manifest && -n $output ]] || { usage >&2; exit 2; }
[[ -d $rootfs && -f $manifest ]] || fail 'Rootfs or manifest does not exist.'
rootfs=$(realpath "$rootfs")
manifest=$(realpath "$manifest")
mkdir -p "$output"
output=$(realpath "$output")

repo=$(cd "$(dirname -- "$0")/../.." && pwd)
release=$(sed -n 's/^release=//p' "$repo/versions.lock")
[[ $release =~ ^([0-9]+\.[0-9]+\.[0-9]+)-private$ ]] || fail 'Expected numeric private release in versions.lock.'
locked_version=${BASH_REMATCH[1]}
[[ $(uname -m) == x86_64 ]] || fail 'This builder currently supports AMD64 only.'

# Verify the retained payload before copying anything.
(cd "$rootfs" && sha256sum --check --strict "$manifest")
for path in \
  opt/netatmo-welcome-local/netatmo-local \
  opt/netatmo-welcome-local/go2rtc \
  opt/netatmo-welcome-local/libcamnoise.so \
  usr/bin/ffmpeg usr/bin/ffprobe \
  lib/x86_64-linux-gnu/libc.so.6; do
  [[ -f "$rootfs/$path" ]] || fail "Required runtime file absent: $path"
done
rust_glibc=$(readelf --version-info "$rootfs/opt/netatmo-welcome-local/netatmo-local" | grep -oE 'GLIBC_[0-9.]+' | sort -Vu | tail -1 | cut -d_ -f2)
ffmpeg_glibc=$(readelf --version-info "$rootfs/usr/bin/ffmpeg" | grep -oE 'GLIBC_[0-9.]+' | sort -Vu | tail -1 | cut -d_ -f2)
plugin_glibc=$(readelf --version-info "$rootfs/opt/netatmo-welcome-local/libcamnoise.so" | grep -oE 'GLIBC_[0-9.]+' | sort -Vu | tail -1 | cut -d_ -f2)
[[ $rust_glibc == 2.34 && $ffmpeg_glibc == 2.35 && $(printf '%s\n' "$plugin_glibc" 2.35 | sort -V | tail -1) == 2.35 ]] || fail "Unexpected ABI requirements: app=$rust_glibc ffmpeg=$ffmpeg_glibc plugin=$plugin_glibc"
app_version=$("$rootfs/lib64/ld-linux-x86-64.so.2" --library-path "$rootfs/lib/x86_64-linux-gnu" "$rootfs/opt/netatmo-welcome-local/netatmo-local" --version | awk '{print $NF}')
[[ $app_version =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]] || fail "Could not identify payload version: $app_version"
version=$app_version

work=$(mktemp -d "$output/.native-build.XXXXXXXX")
cleanup() { rm -rf -- "$work"; }
trap cleanup EXIT
pkg="$work/deb"
install -d "$pkg/DEBIAN" "$pkg/opt/netatmo-welcome-local" "$pkg/usr/lib/systemd/system" "$pkg/usr/local/bin" "$pkg/usr/share/doc/netatmo-welcome-local"
install -m 0755 "$rootfs/opt/netatmo-welcome-local/netatmo-local" "$rootfs/opt/netatmo-welcome-local/go2rtc" "$rootfs/usr/bin/ffmpeg" "$rootfs/usr/bin/ffprobe" "$pkg/opt/netatmo-welcome-local/"
install -m 0644 "$rootfs/opt/netatmo-welcome-local/libcamnoise.so" "$pkg/opt/netatmo-welcome-local/"
install -m 0644 "$repo/config/netatmo-welcome-local.service" "$pkg/usr/lib/systemd/system/"
install -m 0644 "$repo/config/netatmo-welcome-apple.service" "$pkg/usr/lib/systemd/system/"
ln -s /opt/netatmo-welcome-local/netatmo-local "$pkg/usr/local/bin/netatmo-local"
install -m 0644 "$repo/LICENSE" "$pkg/usr/share/doc/netatmo-welcome-local/copyright"
install -m 0644 "$repo/THIRD_PARTY_NOTICES.md" "$pkg/usr/share/doc/netatmo-welcome-local/"
cat > "$pkg/usr/share/doc/netatmo-welcome-local/PROVENANCE.txt" <<EOF
Artifact version: ${version} (embedded application version)
Repository lock version at packaging time: ${locked_version}
Architecture: linux/amd64
Source checkout commit: $(git -C "$repo" rev-parse HEAD)
Runtime source: retained integrated scratch rootfs supplied for this task
Runtime manifest SHA-256: $(sha256sum "$manifest" | awk '{print $1}')
Full source rebuild: not performed; this is artifact reuse, not a reproducible source build.
EOF

cat > "$pkg/DEBIAN/control" <<EOF
Package: netatmo-welcome-local
Version: ${version}~private1
Section: video
Priority: optional
Architecture: amd64
Maintainer: Netatmo Welcome Local maintainers
Depends: libc6 (>= 2.35), libgcc-s1, libssl3 | libssl3t64, libopus0, zlib1g, libzstd1, systemd
Description: Local-first Netatmo Welcome camera companion
 Private testbed package built from the verified compact AMD64 runtime.
EOF
cat > "$pkg/DEBIAN/postinst" <<'EOF'
#!/bin/sh
set -e
case "${1:-configure}" in
  configure)
    if ! getent group netatmolocal >/dev/null; then addgroup --system netatmolocal; fi
    if ! getent passwd netatmolocal >/dev/null; then
      adduser --system --ingroup netatmolocal --no-create-home --home /var/lib/netatmo-welcome-local --shell /usr/sbin/nologin netatmolocal
    fi
    install -d -o netatmolocal -g netatmolocal -m 0700 /var/lib/netatmo-welcome-local
    if [ ! -e /var/lib/netatmo-welcome-local/go2rtc.yaml ]; then
      runuser -u netatmolocal -- /opt/netatmo-welcome-local/netatmo-local init
    fi
    if [ -d /run/systemd/system ]; then
      systemctl daemon-reload
      systemctl enable netatmo-welcome-local.service >/dev/null
      systemctl restart netatmo-welcome-local.service 2>/dev/null || systemctl start netatmo-welcome-local.service
    fi
    ;;
esac
exit 0
EOF
cat > "$pkg/DEBIAN/prerm" <<'EOF'
#!/bin/sh
set -e
case "${1:-}" in
  remove|deconfigure)
    if [ -d /run/systemd/system ]; then
      systemctl disable --now netatmo-welcome-local.service >/dev/null 2>&1 || true
      systemctl disable --now netatmo-welcome-apple.service >/dev/null 2>&1 || true
    fi
    ;;
esac
exit 0
EOF
cat > "$pkg/DEBIAN/postrm" <<'EOF'
#!/bin/sh
set -e
if [ -d /run/systemd/system ]; then systemctl daemon-reload || true; fi
# State and the service identity are intentionally preserved on remove/purge.
exit 0
EOF
chmod 0755 "$pkg/DEBIAN/postinst" "$pkg/DEBIAN/prerm" "$pkg/DEBIAN/postrm"

# The service resolves compact FFmpeg through PATH; expose it and retain the
# absolute LADSPA path expected by existing application configuration.
sed -i '/^WorkingDirectory=/a Environment="PATH=/opt/netatmo-welcome-local:/usr/local/sbin:/usr/local/bin:/usr/sbin:/usr/bin:/sbin:/bin"\nEnvironment="LADSPA_PATH=/opt/netatmo-welcome-local"' "$pkg/usr/lib/systemd/system/netatmo-welcome-local.service"
sed -i '/^WorkingDirectory=/a Environment="PATH=/opt/netatmo-welcome-local:/usr/local/sbin:/usr/local/bin:/usr/sbin:/usr/bin:/sbin:/bin"\nEnvironment="LADSPA_PATH=/opt/netatmo-welcome-local"' "$pkg/usr/lib/systemd/system/netatmo-welcome-apple.service"

deb="$output/netatmo-welcome-local_${version}~private1_amd64.deb"
dpkg-deb --build --root-owner-group "$pkg" "$deb" >/dev/null

# Standalone carries the complete verified scratch userspace (including its
# loader and shared libraries); DEB/RPM rely on declared host package deps.
tarball="$output/netatmo-welcome-local-${version}-private-linux-amd64-standalone.tar.gz"
standalone="$work/standalone/netatmo-welcome-local-${version}-private-linux-amd64"
mkdir -p "$standalone/rootfs"
cp -a "$rootfs"/. "$standalone/rootfs/"
install -m 0644 "$manifest" "$standalone/rootfs.sha256"
install -m 0644 "$repo/LICENSE" "$repo/THIRD_PARTY_NOTICES.md" "$standalone/"
install -m 0644 "$repo/config/netatmo-welcome-local.service" "$standalone/netatmo-welcome-local.service"
install -m 0644 "$repo/config/netatmo-welcome-apple.service" "$standalone/netatmo-welcome-apple.service"
cat > "$standalone/install.sh" <<'EOF'
#!/usr/bin/env bash
set -euo pipefail
[[ $EUID == 0 ]] || { echo 'Run with sudo: ./install.sh' >&2; exit 1; }
base=/opt/netatmo-welcome-local
data=/var/lib/netatmo-welcome-local
here=$(cd "$(dirname -- "$0")" && pwd)
[[ -d /run/systemd/system ]] || { echo 'A running systemd host is required' >&2; exit 1; }
[[ -d $here/rootfs && -f $here/rootfs.sha256 ]] || { echo 'Runtime payload or checksum manifest missing' >&2; exit 1; }
(cd "$here/rootfs" && sha256sum --check --strict "$here/rootfs.sha256")
if [[ -e $base && ! -f $base/.managed-by-netatmo-welcome-local ]]; then
  echo "Refusing to overwrite unmanaged $base" >&2; exit 1
fi
[[ $(uname -m) == x86_64 ]] || { echo 'AMD64 Linux required' >&2; exit 1; }
if ! getent group netatmolocal >/dev/null; then groupadd --system netatmolocal; fi
if ! id netatmolocal >/dev/null 2>&1; then
  useradd --system --gid netatmolocal --no-create-home --home-dir "$data" --shell /usr/sbin/nologin netatmolocal
fi
install -d -m 0755 "$base" "$base/runtime" "$data"
cp -a "$here/rootfs/." "$base/runtime/"
for name in go2rtc libcamnoise.so; do
  install -m 0644 "$here/rootfs/opt/netatmo-welcome-local/$name" "$base/$name"
done
install -m 0755 "$here/rootfs/opt/netatmo-welcome-local/go2rtc" "$base/go2rtc"
cat > "$base/netatmo-local" <<'WRAPPER'
#!/bin/sh
base=/opt/netatmo-welcome-local
exec "$base/runtime/lib64/ld-linux-x86-64.so.2" --library-path "$base/runtime/lib/x86_64-linux-gnu" "$base/runtime/opt/netatmo-welcome-local/netatmo-local" "$@"
WRAPPER
cat > "$base/ffmpeg" <<'WRAPPER'
#!/bin/sh
base=/opt/netatmo-welcome-local
exec "$base/runtime/lib64/ld-linux-x86-64.so.2" --library-path "$base/runtime/lib/x86_64-linux-gnu" "$base/runtime/usr/bin/ffmpeg" "$@"
WRAPPER
cat > "$base/ffprobe" <<'WRAPPER'
#!/bin/sh
base=/opt/netatmo-welcome-local
exec "$base/runtime/lib64/ld-linux-x86-64.so.2" --library-path "$base/runtime/lib/x86_64-linux-gnu" "$base/runtime/usr/bin/ffprobe" "$@"
WRAPPER
chmod 0755 "$base/netatmo-local" "$base/ffmpeg" "$base/ffprobe"
ln -sfn "$base/netatmo-local" /usr/local/bin/netatmo-local
for service in netatmo-welcome-local.service netatmo-welcome-apple.service; do
  install -m 0644 "$here/$service" "/usr/lib/systemd/system/$service"
done
for service in netatmo-welcome-local.service netatmo-welcome-apple.service; do
  sed -i '/^WorkingDirectory=/a Environment="PATH=/opt/netatmo-welcome-local:/usr/local/sbin:/usr/local/bin:/usr/sbin:/usr/bin:/sbin:/bin"\nEnvironment="LADSPA_PATH=/opt/netatmo-welcome-local"' "/usr/lib/systemd/system/$service"
done
chown netatmolocal:netatmolocal "$data"
chmod 0700 "$data"
if [[ ! -e $data/go2rtc.yaml ]]; then runuser -u netatmolocal -- "$base/netatmo-local" init; fi
printf '%s\n' 'standalone AMD64' > "$base/.managed-by-netatmo-welcome-local"
systemctl daemon-reload
systemctl enable --now netatmo-welcome-local.service
echo 'Installed. Pairing data remains in /var/lib/netatmo-welcome-local.'
EOF
cat > "$standalone/uninstall.sh" <<'EOF'
#!/usr/bin/env bash
set -euo pipefail
[[ $EUID == 0 ]] || { echo 'Run with sudo: ./uninstall.sh --keep-pairings' >&2; exit 1; }
[[ ${1:-} == --keep-pairings && $# == 1 ]] || { echo 'Usage: sudo ./uninstall.sh --keep-pairings' >&2; exit 2; }
base=/opt/netatmo-welcome-local
[[ -f $base/.managed-by-netatmo-welcome-local ]] || { echo 'Managed installation marker missing; refusing removal' >&2; exit 1; }
systemctl disable --now netatmo-welcome-local.service netatmo-welcome-apple.service 2>/dev/null || true
rm -f /usr/lib/systemd/system/netatmo-welcome-local.service /usr/lib/systemd/system/netatmo-welcome-apple.service
if [[ $(readlink /usr/local/bin/netatmo-local 2>/dev/null || true) == "$base/netatmo-local" ]]; then rm -f /usr/local/bin/netatmo-local; fi
rm -rf -- "$base"
systemctl daemon-reload
echo 'Software removed. /var/lib/netatmo-welcome-local and the service identity were preserved; no camera unpair or reset was performed.'
EOF
chmod 0755 "$standalone/install.sh" "$standalone/uninstall.sh"
cat > "$standalone/PROVENANCE.txt" <<EOF
Artifact version: ${version} (embedded application version)
Repository lock version at packaging time: ${locked_version}
Architecture: linux/amd64
Source checkout commit: $(git -C "$repo" rev-parse HEAD)
Source working tree: isolated packaging branch based on committed checkout
Runtime source: retained integrated scratch rootfs supplied for this task
Runtime manifest SHA-256: $(sha256sum "$manifest" | awk '{print $1}')
Full source rebuild: not performed; this is artifact reuse, not a reproducible source build.
EOF
cat > "$standalone/INSTALL.txt" <<'EOF'
Standalone AMD64 private testbed archive

Requirements: x86-64 Linux with systemd. The archive carries the complete
verified scratch userspace and calls its own loader for the Rust app and
compact FFmpeg. It does not replace host libraries. Install/uninstall scripts
require root and preserve /var/lib/netatmo-welcome-local on removal.

Install: sudo ./install.sh
Uninstall: sudo ./uninstall.sh --keep-pairings
EOF
tar --owner=0 --group=0 --numeric-owner --sort=name -czf "$tarball" -C "$work/standalone" "$(basename "$standalone")"

(cd "$output" && sha256sum "$(basename "$deb")" "$(basename "$tarball")" > SHA256SUMS)
printf 'Built %s\nBuilt %s\n' "$deb" "$tarball"
printf 'GLIBC requirements: app %s, FFmpeg/plugin %s\n' "$rust_glibc" "$ffmpeg_glibc"
