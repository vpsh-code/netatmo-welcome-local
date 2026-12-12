#!/usr/bin/env bash
# Build the enhanced-audio (DeepFilterNet) LADSPA plugin from source for the machine running this script.
# Output: OUTFILE (libdeep_filter_ladspa.so on Linux, .dylib on macOS).
# Inputs: upstream commit and patch in patches/deepfilternet, the compact adapter, C kernels and graph
# in vendor-src/compact-audio, and the three weight files (hash-checked against model.sha256).
set -euo pipefail
cd "$(dirname -- "$0")/.."
repo=$PWD
out=${1:?usage: build-df-plugin.sh OUTFILE}
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
ca=$repo/vendor-src/compact-audio

( cd "$ca/weights" && for f in enc erb_dec df_dec; do
    want=$(awk -v n="$f.bin" '$2==n{print $1}' ../model.sha256)
    have=$( (sha256sum "$f.bin" 2>/dev/null || shasum -a 256 "$f.bin") | awk '{print $1}')
    [ "$want" = "$have" ] || { echo "weight file $f.bin does not match model.sha256" >&2; exit 1; }
  done )

git clone -q https://github.com/Rikorose/DeepFilterNet "$work/src"
git -C "$work/src" checkout -q "$(cat patches/deepfilternet/upstream.commit)"
git -C "$work/src" apply --whitespace=nowarn "$repo/patches/deepfilternet/welcome-local.patch"

# bitflags 0.8.2 (a dependency of the LADSPA crate) is vendored with two small build fixes.
want=$(sed -n 's/^bitflags_registry_sha256=//p' "$ca/dependency-provenance.txt")
curl -fsSL https://static.crates.io/crates/bitflags/bitflags-0.8.2.crate -o "$work/bitflags.crate"
have=$( (sha256sum "$work/bitflags.crate" 2>/dev/null || shasum -a 256 "$work/bitflags.crate") | awk '{print $1}')
[ "$want" = "$have" ] || { echo "bitflags crate hash mismatch" >&2; exit 1; }
mkdir -p "$work/src/compat" && tar -xzf "$work/bitflags.crate" -C "$work/src/compat"
mv "$work/src/compat/bitflags-0.8.2" "$work/src/compat/bitflags-0.8.2.tmp" && mv "$work/src/compat/bitflags-0.8.2.tmp" "$work/src/compat/bitflags-0.8.2"
for p in "$ca"/patches/bitflags-0.8.2-*.patch; do (cd "$work/src/compat/bitflags-0.8.2" && git apply --no-index -p1 "$p"); done
python3 - "$work/src/Cargo.toml" <<'PY'
import re, sys
p = sys.argv[1]; t = open(p).read()
if "exclude" not in t:
    t = re.sub(r"members = \[.*?\]", 'members = ["libDF", "ladspa"]\nexclude = ["pyDF", "pyDF-data", "demo"]', t, count=1, flags=re.S)
if "compat/bitflags" not in t:
    t = t.replace("[patch.crates-io]\n", '[patch.crates-io]\nbitflags = { path = "compat/bitflags-0.8.2" }\n', 1)
open(p, "w").write(t)
PY
# The plugin only runs one fixed real FFT size per frame. Without rustfft's SIMD variants the
# plugin is about 620 KB smaller; CPU time is unchanged (the FFT is a tiny share of the work).
python3 - "$work/src/libDF/Cargo.toml" <<'PY'
import sys
p = sys.argv[1]; t = open(p).read()
for name, version in (("rustfft", "^6.1.0"), ("realfft", "^3.1.0")):
    line = f'{name} = "{version}"\n'
    assert t.count(line) == 1, name
    t = t.replace(line, f'{name} = {{ version = "{version}", default-features = false }}\n')
open(p, "w").write(t)
PY

# The compact C kernels and the three network graphs, as a static library.
mkdir -p "$work/native"
for f in "$ca"/kernels/*.c "$ca"/graph/*.c; do
  cc -O3 -fPIC -c "$f" -o "$work/native/$(basename "${f%.c}").o"
done
ar rcs "$work/native/libcompact.a" "$work"/native/*.o

# The Rust adapter replaces the stock plugin sources.
cp "$ca/adapter/Cargo.toml" "$work/src/ladspa/Cargo.toml"
cp "$ca/adapter/lib.rs" "$ca/adapter/compact.rs" "$ca/adapter/compact_graph.rs.inc" "$work/src/ladspa/src/"
cp "$ca/weights/"*.bin "$work/src/ladspa/src/"
cp "$ca/Cargo.lock" "$work/src/Cargo.lock"

# On a newer Linux builder, link math functions against the runtime ABI.
if [[ -n ${WELCOME_RUNTIME_ROOTFS:-} ]]; then
  runtime=$(cd "$WELCOME_RUNTIME_ROOTFS" && pwd)
  libm=$runtime/lib/x86_64-linux-gnu/libm.so.6
  [[ -f $libm ]] || { echo "missing runtime libm" >&2; exit 1; }
  ln -s "$libm" "$work/native/libm.so"
fi
(
  cd "$work/src"
  export CARGO_PROFILE_RELEASE_LTO=fat CARGO_PROFILE_RELEASE_STRIP=symbols
  export CARGO_PROFILE_RELEASE_CODEGEN_UNITS=1
  RUSTFLAGS="-L native=$work/native" cargo build --release --locked -p deep-filter-ladspa
)
built=$(ls "$work"/src/target/release/libdeep_filter_ladspa.* | grep -E '\.(so|dylib)$' | head -1)
install -m 0755 "$built" "$out"
echo "built $out"
