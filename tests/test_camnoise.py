"""The camera-noise filter cuts its fingerprint and leaves a camera without that noise alone."""
import ctypes
import math
from pathlib import Path
import random
import re
import shutil
import subprocess
import tempfile
import unittest

ROOT = Path(__file__).resolve().parents[1]
RATE = 16000
FLOAT = ctypes.c_float
DATA = ctypes.POINTER(FLOAT)


class Descriptor(ctypes.Structure):
    _fields_ = [("UniqueID", ctypes.c_ulong), ("Label", ctypes.c_char_p),
                ("Properties", ctypes.c_int), ("Name", ctypes.c_char_p),
                ("Maker", ctypes.c_char_p), ("Copyright", ctypes.c_char_p),
                ("PortCount", ctypes.c_ulong), ("PortDescriptors", ctypes.c_void_p),
                ("PortNames", ctypes.c_void_p), ("PortRangeHints", ctypes.c_void_p),
                ("ImplementationData", ctypes.c_void_p),
                ("instantiate", ctypes.CFUNCTYPE(ctypes.c_void_p, ctypes.c_void_p, ctypes.c_ulong)),
                ("connect_port", ctypes.CFUNCTYPE(None, ctypes.c_void_p, ctypes.c_ulong, DATA)),
                ("activate", ctypes.c_void_p),
                ("run", ctypes.CFUNCTYPE(None, ctypes.c_void_p, ctypes.c_ulong))]


def camera_noise(seconds):
    """Noise with the fingerprint's spectrum, built from blocks with random phases."""
    header = (ROOT / "audio/noise_profile.h").read_text()
    profile = [float(v.rstrip("f")) for v in re.search(r"\{(.*)\}", header)[1].split(",")]
    rng = random.Random(7)
    table = [math.cos(2 * math.pi * i / 512) for i in range(512)]
    # The fingerprint is |FFT|^2 under a square-root Hann window, whose energy is 256.
    size = [math.sqrt(2 * p / 256 / 512) for p in profile]
    blocks = []
    for _ in range(24):
        block = [0.0] * 512
        for k in range(1, 256):
            amplitude, phase = size[k] * math.hypot(rng.gauss(0, 1), rng.gauss(0, 1)) / math.sqrt(2), rng.randrange(512)
            for n in range(512):
                block[n] += amplitude * table[(k * n + phase) % 512]
        blocks.append(block)
    out, previous = [], blocks[0]
    while len(out) < seconds * RATE:
        block = blocks[rng.randrange(len(blocks))]
        out += [previous[256 + i] * math.cos(math.pi * i / 512) + block[i] * math.sin(math.pi * i / 512)
                for i in range(256)]
        previous = block
    return out[: int(seconds * RATE)]


def rms_db(samples):
    return 10 * math.log10(sum(v * v for v in samples) / len(samples) + 1e-20)


@unittest.skipUnless(shutil.which("cc"), "needs a C compiler")
class CameraNoiseFilter(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.tmp = tempfile.TemporaryDirectory()
        plugin = Path(cls.tmp.name) / "camnoise.so"
        subprocess.run([ROOT / "scripts/build-camnoise.sh", plugin], check=True)
        library = ctypes.CDLL(str(plugin))
        library.ladspa_descriptor.restype = ctypes.POINTER(Descriptor)
        cls.library, cls.descriptor = library, library.ladspa_descriptor(0)
        cls.noise = camera_noise(12)

    @classmethod
    def tearDownClass(cls):
        cls.tmp.cleanup()

    def filtered(self, samples):
        d = self.descriptor.contents
        handle = d.instantiate(self.descriptor, RATE)
        source, target = (FLOAT * len(samples))(*samples), (FLOAT * len(samples))()
        controls = (FLOAT(40), FLOAT(0), FLOAT(0))
        for port, buffer in enumerate((source, target)):
            d.connect_port(handle, port, buffer)
        for port, value in enumerate(controls, 2):
            d.connect_port(handle, port, ctypes.pointer(value))
        d.run(handle, len(samples))
        return list(target)[512:]  # 32 ms delay

    def test_cuts_camera_noise(self):
        out = self.filtered(self.noise)
        self.assertGreater(rms_db(self.noise[2 * RATE:]) - rms_db(out[2 * RATE:]), 25)
        # also from the start, before it has had time to listen
        self.assertGreater(rms_db(self.noise[RATE:3 * RATE]) - rms_db(out[RATE:3 * RATE]), 25)

    def test_keeps_cutting_after_a_dropout(self):
        samples = self.noise[: 8 * RATE] + [0.0] * (2 * RATE) + self.noise[8 * RATE:]
        out = self.filtered(samples)
        after = slice(int(10.1 * RATE), 12 * RATE)
        self.assertGreater(rms_db(samples[after]) - rms_db(out[after]), 25)

    def test_leaves_faint_sound_alone_without_camera_noise(self):
        # A quieter camera (its hiss 30 dB lower) hearing short chirps that are fainter than
        # this camera's noise.
        samples = [0.03 * self.noise[i] + (3e-4 * math.sin(2 * math.pi * 4200 * i / RATE) if i % 8000 < 2400 else 0.0)
                   for i in range(8 * RATE)]
        out = self.filtered(samples)
        chirps = [i for i in range(2 * RATE, len(out)) if 200 < i % 8000 < 2200]
        change = rms_db([out[i] for i in chirps]) - rms_db([samples[i] for i in chirps])
        self.assertGreater(change, -6)  # a filter that assumes the noise is there removes 40 dB


if __name__ == "__main__":
    unittest.main()
