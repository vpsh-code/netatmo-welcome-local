#!/bin/sh
set -eu

repo=$(CDPATH= cd -- "$(dirname -- "$0")/../.." && pwd)
build_dir=$(mktemp -d "${TMPDIR:-/tmp}/welcome-size-lab.XXXXXX")
trap 'rm -rf -- "$build_dir"' EXIT HUP INT TERM
cd "$repo"

CARGO_TARGET_DIR="$build_dir/baseline" cargo build --release --locked --offline
CARGO_TARGET_DIR="$build_dir/abort" RUSTFLAGS='-C panic=abort' \
  cargo build --release --locked --offline

baseline="$build_dir/baseline/release/netatmo-local"
abort="$build_dir/abort/release/netatmo-local"
printf 'baseline_bytes=%s\n' "$(wc -c < "$baseline" | tr -d ' ')"
printf 'panic_abort_bytes=%s\n' "$(wc -c < "$abort" | tr -d ' ')"
printf 'baseline_sha256='
sha256sum "$baseline" | cut -d ' ' -f 1
printf 'panic_abort_sha256='
sha256sum "$abort" | cut -d ' ' -f 1
"$baseline" --help > "$build_dir/baseline-help"
"$abort" --help > "$build_dir/abort-help"
cmp "$build_dir/baseline-help" "$build_dir/abort-help"
printf 'help_output=identical\n'
