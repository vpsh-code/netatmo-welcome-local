"""The Natural engine learns a camera's own noise, keeps its fingerprint across restarts, and leaves other sound alone.

Uses only synthetic sound and the standard library. The plugin is compiled with its test hooks (a simulated
clock and a learner that runs in step with the audio), so minutes of learning replay in a few seconds."""
import array
import ctypes
import json
import math
import os
from pathlib import Path
import random
import subprocess
import tempfile
import unittest

ROOT = Path(__file__).resolve().parents[1]
RATE = 16000
DELAY = 256
FLOAT = ctypes.c_float
DATA = ctypes.POINTER(FLOAT)
NOISE_TONE = 3187.0   # the made-up camera's whine; the engine is never told it


class Descriptor(ctypes.Structure):
    _fields_ = [("UniqueID", ctypes.c_ulong), ("Label", ctypes.c_char_p), ("Properties", ctypes.c_int),
                ("Name", ctypes.c_char_p), ("Maker", ctypes.c_char_p), ("Copyright", ctypes.c_char_p),
                ("PortCount", ctypes.c_ulong), ("PortDescriptors", ctypes.c_void_p),
                ("PortNames", ctypes.c_void_p), ("PortRangeHints", ctypes.c_void_p),
                ("ImplementationData", ctypes.c_void_p),
                ("instantiate", ctypes.CFUNCTYPE(ctypes.c_void_p, ctypes.c_void_p, ctypes.c_ulong)),
                ("connect_port", ctypes.CFUNCTYPE(None, ctypes.c_void_p, ctypes.c_ulong, DATA)),
                ("activate", ctypes.CFUNCTYPE(None, ctypes.c_void_p)),
                ("run", ctypes.CFUNCTYPE(None, ctypes.c_void_p, ctypes.c_ulong)),
                ("run_adding", ctypes.c_void_p), ("set_run_adding_gain", ctypes.c_void_p),
                ("deactivate", ctypes.c_void_p),
                ("cleanup", ctypes.CFUNCTYPE(None, ctypes.c_void_p))]


def build(directory):
    out = Path(directory) / "natural-test.so"
    subprocess.run([os.environ.get("CC", "cc"), "-O2", "-fPIC", "-shared", "-Wall", "-Wextra",
                    str(ROOT / "audio/natural.c"), "-o", str(out), "-lm", "-lpthread"], check=True)
    return out


class Engine:
    def __init__(self, so, camera, directory, start=1.8e9, mode=0):
        os.environ["NATURAL_DIR"] = str(directory)
        os.environ["TZ"] = "UTC"
        self.lib = ctypes.CDLL(str(so))
        self.lib.ladspa_descriptor.restype = ctypes.POINTER(Descriptor)
        self.lib.natural_test_set_time.argtypes = [ctypes.c_double]
        self.lib.natural_test_set_sync.argtypes = [ctypes.c_int]
        self.lib.natural_test_status.argtypes = [ctypes.c_void_p, ctypes.c_char_p, ctypes.c_int]
        self.lib.natural_test_set_sync(1)
        self.now = start
        self.lib.natural_test_set_time(self.now)
        self.desc = self.lib.ladspa_descriptor(0)
        d = self.desc.contents
        self.handle = d.instantiate(self.desc, RATE)
        self.controls = [FLOAT(camera), FLOAT(mode), FLOAT(20), FLOAT(12)]
        self.inbuf, self.outbuf = (FLOAT * 4096)(), (FLOAT * 4096)()
        d.connect_port(self.handle, 0, self.inbuf)
        d.connect_port(self.handle, 1, self.outbuf)
        for i, c in enumerate(self.controls):
            d.connect_port(self.handle, 2 + i, ctypes.pointer(c))
        d.activate(self.handle)

    def process(self, samples, block=1024):
        out = array.array("f")
        run = self.desc.contents.run
        for i in range(0, len(samples), block):
            chunk = samples[i:i + block]
            self.inbuf[:len(chunk)] = chunk
            self.now += len(chunk) / RATE
            self.lib.natural_test_set_time(self.now)
            run(self.handle, len(chunk))
            out.extend(self.outbuf[:len(chunk)])
        return out

    def status(self):
        buf = ctypes.create_string_buffer(16384)
        self.lib.natural_test_status(self.handle, buf, 16384)
        return json.loads(buf.value.decode())

    def close(self):
        self.desc.contents.cleanup(self.handle)


def camera_noise(seconds, seed=1, tone=True):
    """Broadband hiss that is stronger at high frequency, a steady whine and a slow 24 Hz throb."""
    rng = random.Random(seed)
    n = int(seconds * RATE)
    out = array.array("f", bytes(4 * n))
    last = 0.0
    for i in range(n):
        white = rng.gauss(0, 1)
        last = 0.6 * last + white * 0.4           # tilt: more energy at the top, like a sensor
        t = i / RATE
        v = 0.0008 * (white - 0.5 * last)
        if tone:
            v += 0.0006 * math.sin(2 * math.pi * NOISE_TONE * t) * (1 + 0.5 * math.sin(2 * math.pi * 24 * t))
        out[i] = v
    return out


def goertzel(samples, freq):
    w = 2 * math.pi * freq / RATE
    c = 2 * math.cos(w)
    a = b = 0.0
    for v in samples:
        a, b = v + c * a - b, a
    return (a * a + b * b - c * a * b) / max(len(samples), 1) ** 2


def tone(freq, seconds, amp):
    n = int(seconds * RATE)
    return array.array("f", (amp * math.sin(2 * math.pi * freq * i / RATE) for i in range(n)))


class NaturalTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.tmp = tempfile.TemporaryDirectory()
        cls.so = build(cls.tmp.name)
        cls.noise = camera_noise(20)

    @classmethod
    def tearDownClass(cls):
        cls.tmp.cleanup()

    def fresh(self, name):
        directory = Path(self.tmp.name) / name
        directory.mkdir(mode=0o700)
        return directory

    def learn(self, engine, seconds):
        for _ in range(int(seconds / 20)):
            engine.process(self.noise)

    def test_bypass_is_the_input_delayed_by_sixteen_milliseconds(self):
        engine = Engine(self.so, 77, self.fresh("bypass"), mode=2)
        x = tone(440, 1, 0.3)
        y = engine.process(x)
        engine.close()
        error = max(abs(y[i + DELAY] - x[i]) for i in range(len(x) - DELAY))
        self.assertLess(error, 1e-6)

    def test_it_finds_the_cameras_whine_and_throb_without_being_told(self):
        directory = self.fresh("discover")
        engine = Engine(self.so, 1001, directory)
        self.learn(engine, 300)
        status = engine.status()
        engine.close()
        active = [t["hz"] for t in status["tones"] if t["active"]]
        self.assertTrue(any(abs(f - NOISE_TONE) < 40 for f in active), active)
        self.assertAlmostEqual(status["modulation_hz"], 24.0, delta=1.0)
        self.assertGreater(status["confidence"], 0.3)
        self.assertEqual(status["dropped_samples"], 0)

    def test_the_whine_is_reduced_but_the_rest_of_the_sound_is_kept(self):
        directory = self.fresh("reduce")
        engine = Engine(self.so, 1002, directory)
        self.learn(engine, 300)
        noise = self.noise
        # Whine alone against whine plus an unrelated 700 Hz tone, after learning.
        out = engine.process(noise)[RATE * 5:RATE * 15]
        before = goertzel(noise[RATE * 5 - DELAY:RATE * 15 - DELAY], NOISE_TONE)
        after = goertzel(out, NOISE_TONE)
        self.assertGreater(10 * math.log10(before / after), 6.0)
        probe = tone(700, 3, 0.02)
        mixed = array.array("f", (a + b for a, b in zip(noise[:len(probe)], probe)))
        y = engine.process(mixed)[RATE:]
        reference = goertzel(probe[RATE - DELAY:len(probe) - DELAY], 700)
        kept = goertzel(y[:len(y) - DELAY], 700)
        engine.close()
        self.assertGreater(10 * math.log10(kept / reference), -1.5)

    def test_the_fingerprint_survives_a_restart_and_is_small(self):
        directory = self.fresh("restart")
        engine = Engine(self.so, 1003, directory)
        self.learn(engine, 200)
        before = engine.status()
        engine.close()
        files = list(directory.glob("*.prof"))
        self.assertEqual(len(files), 1)
        self.assertLess(files[0].stat().st_size, 30_000)
        self.assertEqual(files[0].stat().st_mode & 0o777, 0o600)
        again = Engine(self.so, 1003, directory, start=1.8e9 + 4000)
        status = again.status()
        again.close()
        self.assertEqual(status["created"], before["created"])
        self.assertGreater(status["confidence"], 0.8 * before["confidence"])

    def test_a_damaged_file_is_set_aside_and_the_last_checkpoint_is_used(self):
        directory = self.fresh("corrupt")
        engine = Engine(self.so, 1004, directory)
        self.learn(engine, 100)
        engine.close()
        path = next(directory.glob("*.prof"))
        self.assertTrue(Path(str(path) + ".prev").exists())
        data = bytearray(path.read_bytes())
        data[len(data) // 2] ^= 0xFF
        path.write_bytes(bytes(data))
        again = Engine(self.so, 1004, directory, start=1.8e9 + 4000)
        status = again.status()
        again.close()
        self.assertEqual(status["restores"], 1)
        self.assertTrue(list(directory.glob("*.prof.corrupt-*")))

    def test_with_nothing_usable_left_the_camera_starts_over(self):
        directory = self.fresh("corrupt-both")
        engine = Engine(self.so, 1008, directory)
        self.learn(engine, 100)
        engine.close()
        path = next(directory.glob("*.prof"))
        for file in (path, Path(str(path) + ".prev")):
            data = bytearray(file.read_bytes())
            data[len(data) // 2] ^= 0xFF
            file.write_bytes(bytes(data))
        again = Engine(self.so, 1008, directory, start=1.8e9 + 4000)
        status = again.status()
        again.process(self.noise)
        again.close()
        self.assertEqual(status["confidence"], 0.0)
        self.assertEqual(status["restores"], 0)

    def test_silence_and_a_loud_burst_do_not_unlearn_the_fingerprint(self):
        directory = self.fresh("restore")
        engine = Engine(self.so, 1005, directory)
        self.learn(engine, 200)
        engine.close()
        # A bad stretch must not be allowed to rewrite what was learned.
        again = Engine(self.so, 1005, directory, start=1.8e9 + 4000)
        before = again.status()["confidence"]
        again.process(array.array("f", bytes(4 * RATE * 30)))
        loud = array.array("f", (0.9 * math.sin(i * 0.05) for i in range(RATE * 10)))
        again.process(loud)
        after = again.status()
        again.close()
        self.assertGreaterEqual(after["confidence"], 0.9 * before)
        self.assertGreater(after["epochs_rejected"], 0)

    def test_digital_silence_is_never_learned_as_noise(self):
        directory = self.fresh("silence")
        engine = Engine(self.so, 1006, directory)
        engine.process(array.array("f", bytes(4 * RATE * 120)))
        status = engine.status()
        engine.close()
        self.assertEqual(status["samples_used"], 0)
        self.assertEqual(status["confidence"], 0.0)

    def test_reset_ignores_names_and_only_reads_known_commands(self):
        directory = self.fresh("cmd")
        engine = Engine(self.so, 1007, directory)
        self.learn(engine, 100)
        (directory / f"{1007:06x}.cmd").write_text("../../etc/passwd")
        engine.process(self.noise)
        self.assertGreater(engine.status()["confidence"], 0.0)
        (directory / f"{1007:06x}.cmd").write_text("reset")
        engine.process(self.noise)
        status = engine.status()
        engine.close()
        self.assertEqual(status["resets"], 1)


if __name__ == "__main__":
    unittest.main()
