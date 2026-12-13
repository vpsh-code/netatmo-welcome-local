# Compact audio 1x1 convolution candidate

This microbenchmark compares the pinned `conv-depthwise.c` 1x1 path with
`conv-candidate.c`. The candidate keeps the same output/channel/input/pixel
accumulation order and marks input, weights, bias, and output as non-aliasing
(`restrict`). The compact graphs store these as separate tensors. GCC otherwise
emits a runtime alias check and a versioned vector loop in the reference.

Run from the repository root:

```sh
gcc -O3 -march=native -ffp-contract=off -o /tmp/conv-ab research/native-audio/bench-conv.c
/tmp/conv-ab
```

The harness compares output bytes before timing, then reports median of 31
paired runs. A local x86_64 run showed bit-identical output for each shape and
the following representative results (speed varies with CPU state):

| Input channels | Output channels | Plane | Candidate speedup |
|---:|---:|---:|---:|
| 64 | 64 | 96 | 1.05x |
| 64 | 64 | 16 | 3.68x |
| 10 | 10 | 96 | 2.02x |
| 32 | 64 | 1024 | 1.61x |
| 64 | 64 | 4096 | 1.34x |

This is a kernel microbenchmark, not a whole-model result. The candidate only
handles non-transposed, ungrouped, stride-1, unpadded 1x1 convolutions; callers
must dispatch only those shapes and ensure the four buffers do not overlap.
It has not been integrated into the model or validated on other architectures.
