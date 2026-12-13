# Welcome relay experiment

On Linux amd64 with Go 1.27.5, run `research/relay-lab/measure.sh /path/to/patched-go2rtc`.
Use a trusted checkout prepared with the four patches and module update from
`scripts/build-go2rtc.sh`. Prime the Go dependency and test caches first.
The script works in a temporary copy with offline module resolution. It checks
that the baseline reproduces a queued-frame overwrite, then tests an experimental
fix and compares compiler options. It builds in isolation. The Linux amd64 packaging script applies the same patch.

## 2026-12-13 results

The baseline reuses the backing array of a multi-packet H.264 access unit.
A handler retaining a packet can see it change when the next frame arrives.
The regression test retained two access units and failed before the patch.
After the patch the queued data stayed intact and the H.264 package tests
passed. This synthetic test does not establish that a viewer saw corruption.

The second revision constructs the AVC length prefix in the fragment
assembly buffer. It avoids temporary copies of each completed FU-A NAL unit.
Single NAL units get one sized allocation. Aggregation still uses Pion.
The tests compare exact bytes on 2 through 125 fragments, including sequence
number wraparound and immediate reuse of input storage. Existing packet loss,
Opus timing, consumer cleanup and SRTP lifecycle tests passed.

| Variant | go2rtc bytes | Setup bytes | Single packet ns | 12 fragments ns | 12 fragments bytes allocated |
|---|---:|---:|---:|---:|---:|
| Original | 15,114,400 | 524,453 | 248.0 | 9,303 | 86,424 |
| Frame ownership and assembly | 15,118,496 | 180 | 170.3 | 3,530 | 54,160 |
| Same fix with 16-byte function alignment | 14,983,328 | 180 | 166.3 | 3,533 | 54,160 |

Medians of three 250 ms measurements on a Ryzen 7 250. An optional second
argument to measure.sh exports the aligned binary to a fresh absolute path.
Full inlining is enabled. No modules or error handling were removed.

The benchmark excludes encryption, I/O and rendering. Setup bytes are Go
heap allocations per instance. They do not measure resident memory. Access
units containing several distinct NAL units may incur extra allocations to
avoid overwriting retained data. Validate that workload, CPU behavior on
other hardware, sustained playback and actual latency before release.
