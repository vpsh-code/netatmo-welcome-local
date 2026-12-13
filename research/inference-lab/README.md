# Offline compact inference candidate evaluation

Run from the repository root:

```sh
python3 research/inference-lab/evaluate.py
```

The script builds temporary reference and candidate shared objects from the
pinned `vendor-src/compact-audio/graph/*.c`, `kernels/*.c`, and the three
vendored `.bin` weight files. A C driver feeds 256 deterministic stateful
hops through the encoder, ERB decoder, and deep-filter decoder, compares every
float from all graph outputs byte-for-byte, and measures five alternating CPU
runs. The candidate dispatches only supported ungrouped 1x1 convolutions to
the `restrict` kernel; all other geometries call the pinned reference kernel.

Three local runs on x86_64 showed 1.069–1.082x whole-inference speedups,
with zero mismatches across 3,006,976 output floats. The candidate shared
object was 4,224 bytes larger (50,232 vs 46,008 bytes); the pinned weights
remain 8,461,384 bytes. That first experiment used `-O3 -march=native -ffp-contract=off`.

This evaluates neural graph inference only. Features are synthetic arrays of
the exact graph input dimensions; analysis/synthesis DSP, live scheduling,
other architectures, and end-to-end audio quality are outside this result.

## Single-kernel revision

The current evaluator also tests one implementation with an output-only
`restrict` qualifier. It checks the generated graph for separate output
arrays before compiling the candidate. This avoids shipping a second
implementation. It now uses generic x86-64 compilation without
`-march=native`. On this workstation the single-kernel run took 0.214865
CPU seconds versus 0.221633 for the reference. All 3,006,976 values matched
and the library was eight bytes smaller. The size of an isolated library
does not predict the final plugin size. Repeat measurements on target CPUs.

`build-plugin.sh` prepares a disposable build using the original pinned
upstream sources and weights. It checks the LADSPA 0.3.4 archive against
the existing Cargo checksum, explicitly borrows its descriptor vector for
Rust compatibility and reclaims the descriptor box after field cleanup.
Use the runtime root and the same toolchain as the baseline.

```sh
work=$(mktemp -d)
WELCOME_RUNTIME_ROOTFS="$ROOTFS" research/inference-lab/build-plugin.sh "$work/candidate.so"
python3 tests/audio-parity.py "$FFMPEG" "$ROOTFS/opt/netatmo-welcome-local/libdeep_filter_ladspa.so" "$work/candidate.so"
```
