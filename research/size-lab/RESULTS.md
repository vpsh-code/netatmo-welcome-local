# Offline controller size experiment

Run `sh research/size-lab/measure-controller.sh` from any location in this
checkout. It uses Cargo's offline mode, keeps all build output in a fresh
private directory under `${TMPDIR:-/tmp}`, removes it on exit, and does not
change the source tree. No services or network endpoints are contacted.

Measured on 2026-12-13 with the checked-in locked dependency graph and release
profile (`opt-level=z`, fat LTO, one codegen unit, symbols stripped):

| Build | Bytes | Change |
|---|---:|---:|
| Current release profile | 3,049,376 | — |
| Same build with `RUSTFLAGS=-C panic=abort` | 2,764,800 | −284,576 (−9.33%) |

Both artifacts ran `--help`; their output was byte-for-byte identical. The
variant retains the same dependencies, TLS provider, application features,
and compiled source. SHA-256 differs, as expected from the panic strategy.

This is a candidate, not an adopted production setting. `panic=abort` removes
unwind behavior: an unexpected Rust panic terminates the controller instead
of unwinding. That changes failure handling and may bypass cleanup. The help
smoke check does not exercise APIs, pairing, camera control, or panic recovery.
Adoption should follow review of panic sites and suitable functional/runtime
verification. No project configuration was changed in this experiment.

## Unwind-preserving profile and linker probes

On the same checkout/toolchain, keeping normal panic unwinding and all Cargo
features, these offline probes did not find a smaller artifact:

| Probe | Bytes | Change vs baseline | Help output |
|---|---:|---:|---|
| `-C opt-level=s` | 3,165,752 | +116,376 (+3.82%) | identical |
| `-Wl,--icf=safe` (GNU ld) | 3,049,376 | 0 | identical |
| release LTO `thin` | 3,556,416 | +507,040 (+16.63%) | identical |

The current `z` + fat-LTO + one-codegen-unit profile remains smallest among
these unwind-preserving variants. `clap`'s default feature set includes help,
usage, error context, color and suggestions in addition to `derive`; those
affect the shipped CLI interface, so they were not removed as a supposedly
unused-feature optimization. No dependency or profile changes were made.

## Reusing the TLS dependency for the Apple setup ID

In a disposable copy of the Linux source, run
`git apply research/size-lab/shared-digest.patch` and
`cargo test --locked --offline`. Compare identical release profiles using
`cargo build --locked --release --offline` before and after the patch.

The patch removes the local SHA-512 implementation and uses the existing
ring version with no additional features. It extends the digest checks
to full output including the 112-byte padding boundary. On Linux amd64
the two release builds measured 3,049,376 and 3,048,336 bytes. All 66
tests passed, including setup ID and QR checks. Help text was identical
with the same executable name. No changes were made to panic handling.
This is a research patch. The deployed controller has not changed.
