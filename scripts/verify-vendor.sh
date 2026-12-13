#!/usr/bin/env bash
set -euo pipefail

cd "$(dirname -- "$0")/.."

verify() {
    local key="$1" file="$2" hash

    hash=$(sed -n "s/^${key}=//p" versions.lock)
    [[ "$hash" =~ ^[0-9a-f]{64}$ ]]

    printf '%s  %s\n' "$hash" "$file" |
        sha256sum --strict -c -
}

verify go2rtc_sha256 .build/vendor/go2rtc
