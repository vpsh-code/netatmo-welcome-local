#!/usr/bin/env python3
"""Offline FFmpeg audio-path benchmark and stereo-preservation probe.

Generates deterministic, deliberately different left/right audio, then times
the production-like mono front-end and a stereo-preserving filter chain.
This isolates per-stream FFmpeg/filter overhead; it does not benchmark the
DeepFilterNet LADSPA plugin (which must be available separately).
"""

import hashlib
import math
import statistics
import struct
import subprocess
import tempfile
import time
import wave
from pathlib import Path

RATE = 48000
SECONDS = 12
ROUNDS = 5


def make_input(path):
    with wave.open(str(path), "wb") as w:
        w.setparams((2, 2, RATE, 0, "NONE", ""))
        frames = bytearray()
        for i in range(RATE * SECONDS):
            # Distinct tones make accidental mono duplication obvious.
            left = int(6000 * math.sin(2 * math.pi * 440 * i / RATE))
            right = int(6000 * math.sin(2 * math.pi * 997 * i / RATE))
            frames.extend(struct.pack("<hh", left, right))
        w.writeframes(frames)


def run(ffmpeg, input_path, output_path, filters):
    cmd = [
        ffmpeg,
        "-hide_banner",
        "-v",
        "error",
        "-y",
        "-i",
        str(input_path),
        "-af",
        filters,
        "-c:a",
        "pcm_s16le",
        str(output_path),
    ]
    start = time.perf_counter()
    subprocess.run(cmd, check=True, stdout=subprocess.DEVNULL)
    elapsed = time.perf_counter() - start
    with wave.open(str(output_path), "rb") as w:
        assert w.getnchannels() == 2 and w.getframerate() == RATE
        data = w.readframes(w.getnframes())
    # RMS for each channel: a stereo-preserving path should keep both active.
    samples = struct.iter_unpack("<hh", data)
    sums = [0, 0]
    count = 0
    for l, r in samples:
        sums[0] += l * l
        sums[1] += r * r
        count += 1
    rms = [math.sqrt(v / count) for v in sums]
    return elapsed, hashlib.sha256(data).hexdigest(), rms


def main(ffmpeg):
    with tempfile.TemporaryDirectory() as td:
        root = Path(td)
        inp = root / "stereo.wav"
        make_input(inp)
        cases = {
            "mono-front-end (downmix + HPF + gain + compressor)": "aformat=channel_layouts=mono,highpass=f=150,volume=20dB,"
            "acompressor=threshold=0.035:ratio=4:attack=5:release=200:makeup=2,"
            "aformat=channel_layouts=stereo",
            "stereo path (independent L/R filters, channels retained)": "aformat=channel_layouts=stereo,highpass=f=150,volume=20dB,"
            "acompressor=threshold=0.035:ratio=4:attack=5:release=200:makeup=2",
        }
        for label, filters in cases.items():
            times = []
            observed = None
            for n in range(ROUNDS):
                elapsed, digest, rms = run(ffmpeg, inp, root / f"out-{n}.wav", filters)
                times.append(elapsed)
                observed = (digest, rms)
            print(
                f"{label}: median={statistics.median(times):.3f}s for {SECONDS}s audio; "
                f"left/right RMS={observed[1][0]:.1f}/{observed[1][1]:.1f}; "
                f"PCM sha256={observed[0]}"
            )
            if min(observed[1]) < 100:
                raise RuntimeError("one output channel is silent")
        print(
            f"FFmpeg: {subprocess.check_output([ffmpeg, '-version'], text=True).splitlines()[0]}"
        )


if __name__ == "__main__":
    import sys

    main(sys.argv[1] if len(sys.argv) > 1 else "ffmpeg")
