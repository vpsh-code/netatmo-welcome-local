#!/usr/bin/env python3
"""Direct offline LADSPA benchmark for DeepFilterNet, without FFmpeg.

Run with: python3 research/native-audio/ladspa_benchmark.py PLUGIN.so [seconds]
The benchmark invokes the plugin at 48 kHz on deterministic stereo float audio.
It reports per-call time and the number of blocks that would miss a real-time
deadline at each block size. It is not a hardware capture/playback test.
"""

import ctypes as C
import hashlib
import math
import statistics
import sys
import time

RATE = 48000


class RangeHint(C.Structure):
    _fields_ = [
        ("HintDescriptor", C.c_ulong),
        ("LowerBound", C.c_float),
        ("UpperBound", C.c_float),
    ]


class Descriptor(C.Structure):
    pass


Handle = C.c_void_p
Descriptor._fields_ = [
    ("UniqueID", C.c_ulong),
    ("Label", C.c_char_p),
    ("Properties", C.c_ulong),
    ("Name", C.c_char_p),
    ("Maker", C.c_char_p),
    ("Copyright", C.c_char_p),
    ("PortCount", C.c_ulong),
    ("PortDescriptors", C.POINTER(C.c_ulong)),
    ("PortNames", C.POINTER(C.c_char_p)),
    ("PortRangeHints", C.POINTER(RangeHint)),
    ("ImplementationData", C.c_void_p),
    ("instantiate", C.CFUNCTYPE(Handle, C.POINTER(Descriptor), C.c_ulong)),
    ("connect_port", C.CFUNCTYPE(None, Handle, C.c_ulong, C.POINTER(C.c_float))),
    ("activate", C.CFUNCTYPE(None, Handle)),
    ("run", C.CFUNCTYPE(None, Handle, C.c_ulong)),
    ("run_adding", C.c_void_p),
    ("set_run_adding_gain", C.c_void_p),
    ("deactivate", C.CFUNCTYPE(None, Handle)),
    ("cleanup", C.CFUNCTYPE(None, Handle)),
]


def input_block(offset, frames):
    left = (C.c_float * frames)()
    right = (C.c_float * frames)()
    for i in range(frames):
        n = offset + i
        left[i] = 0.16 * math.sin(2 * math.pi * 440 * n / RATE) + 0.025 * math.sin(
            2 * math.pi * 73 * n / RATE
        )
        right[i] = 0.13 * math.sin(2 * math.pi * 997 * n / RATE) + 0.02 * math.sin(
            2 * math.pi * 181 * n / RATE
        )
    return left, right


def bench(lib, seconds, block, swap=False):
    # LADSPA standard entrypoint. Plugin index 1 is deep_filter_stereo.
    get_descriptor = lib.ladspa_descriptor
    get_descriptor.argtypes = [C.c_ulong]
    get_descriptor.restype = C.POINTER(Descriptor)
    dp = get_descriptor(1)
    if not dp:
        raise RuntimeError("stereo LADSPA descriptor index 1 unavailable")
    d = dp.contents
    name = d.Name.decode(errors="replace")
    if d.Label != b"deep_filter_stereo" or d.PortCount != 10:
        raise RuntimeError(f"expected 10 stereo ports, got {d.PortCount}")
    handle = d.instantiate(dp, RATE)
    if not handle:
        raise RuntimeError("LADSPA instantiate failed")
    count = int(seconds * RATE / block)
    if count < 1:
        d.cleanup(handle)
        raise ValueError("duration shorter than one block")
    controls = [C.c_float(x) for x in (100, -10, 30, 20, 0, 0.02)]
    durations = []
    digest = hashlib.sha256()
    square = [0.0, 0.0]
    nout = 0
    onset = None
    deadline = block / RATE
    try:
        for port in range(4, 10):
            d.connect_port(handle, port, C.pointer(controls[port - 4]))
        for b in range(count):
            ins = input_block(b * block, block)
            if swap:
                ins = ins[::-1]
            outs = (C.c_float * block)(), (C.c_float * block)()
            for port, arr in enumerate((*ins, *outs)):
                d.connect_port(handle, port, arr)
            if b == 0 and d.activate:
                d.activate(handle)
            t0 = time.perf_counter()
            d.run(handle, block)
            elapsed = time.perf_counter() - t0
            durations.append(elapsed)
            for channel, arr in enumerate(outs):
                for i, value in enumerate(arr):
                    square[channel] += value * value
                    if abs(value) > 1e-7 and (onset is None or nout + i < onset):
                        onset = nout + i
                digest.update(bytes(arr))
            nout += block
        if d.deactivate:
            d.deactivate(handle)
    finally:
        d.cleanup(handle)
    ordered = sorted(durations)
    p95 = ordered[min(len(ordered) - 1, int(0.95 * len(ordered)))]
    rms = [math.sqrt(x / nout) for x in square]
    misses = sum(t > deadline for t in durations)
    onset_ms = None if onset is None else onset * 1000 / RATE
    return (
        name,
        len(durations),
        statistics.median(durations),
        p95,
        max(durations),
        misses,
        rms,
        digest.hexdigest(),
        onset_ms,
    )


def main(path, seconds):
    lib = C.CDLL(path)
    print(f"plugin: {path}; sample rate: {RATE} Hz; audio duration: {seconds}s")
    for block in (256, 480, 960, 1920):
        name, calls, med, p95, worst, misses, rms, sha, onset_ms = bench(
            lib, seconds, block
        )
        onset = (
            "no output above 1e-7"
            if onset_ms is None
            else f"first output={onset_ms:.2f}ms"
        )
        print(
            f"{name}; block={block} ({1000 * block / RATE:.1f}ms), calls={calls}; "
            f"median/p95/max={1000 * med:.2f}/{1000 * p95:.2f}/{1000 * worst:.2f}ms; "
            f"deadline misses={misses}/{calls}; {onset}; RMS L/R={rms[0]:.7g}/{rms[1]:.7g}; sha256={sha}"
        )

    # Distinguish frequency-selective suppression from a broken right channel.
    swapped = bench(lib, seconds, 480, swap=True)[6]
    original = bench(lib, seconds, 480)[6]
    print(f"480-frame channel swap: {original} -> {swapped}")
    if max(original) < 1e-7 or not all(
        math.isclose(a, b, rel_tol=1e-4, abs_tol=1e-8)
        for a, b in zip(original, reversed(swapped))
    ):
        raise RuntimeError("stereo channel swap failed")


if __name__ == "__main__":
    main(sys.argv[1], float(sys.argv[2]) if len(sys.argv) > 2 else 4.0)
