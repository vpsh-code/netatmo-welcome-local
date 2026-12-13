#!/usr/bin/env python3
"""Fingerprint a camera's own noise and write audio/noise_profile.h.

usage: make-noise-profile.py OUT.h CAMERA.wav [CAMERA.wav ...]
Each file is 48 kHz mono audio straight from one camera, a minute or more, mostly quiet.
The quietest-but-typical 3 seconds of each are measured (the 10th percentile by level, so a
dropout is not chosen), and for every frequency the loudest camera wins.
Needs numpy, scipy and soundfile.
"""
import sys

import numpy as np
import soundfile as sf
from scipy.signal import resample_poly

window = np.sqrt(np.hanning(513)[:-1])


def profile(path):
    x, rate = sf.read(path, dtype="float32")
    assert rate == 48000 and x.ndim == 1, "expected 48 kHz mono"
    x = resample_poly(x, 1, 3)[16000:]
    blocks = x[: len(x) // 48000 * 48000].reshape(-1, 48000)
    quiet = blocks[np.argsort((blocks**2).mean(1))[len(blocks) // 10]]
    frames = np.stack([quiet[i : i + 512] for i in range(0, len(quiet) - 512, 256)])
    return (np.abs(np.fft.rfft(frames * window)) ** 2).mean(0)


values = np.max([profile(p) for p in sys.argv[2:]], axis=0)
with open(sys.argv[1], "w") as f:
    f.write(
        "/* Netatmo Welcome (NSC01) self-noise fingerprint: mean power in 257 bins at 16 kHz.\n"
        " * For each bin, the loudest of the measured cameras, each over 3 quiet seconds.\n"
        " * Regenerate with scripts/make-noise-profile.py. */\n"
        "static const float NOISE[257] = {%s};\n" % ",".join("%.6ef" % v for v in values)
    )
