"""Compare two LADSPA builds on deterministic audio, without camera access."""
import hashlib
import math
from pathlib import Path
import random
import os
import re
import statistics
import struct
import subprocess
import sys
import tempfile
import wave


def run(ffmpeg, plugin, directory):
    recipe = (Path(__file__).resolve().parents[1] / "src/main.rs").read_text()
    recipe = recipe.split('const FILTER: &str = "', 1)[1].split('"', 1)[0]
    recipe = recipe.replace("/opt/netatmo-welcome-local/libdeep_filter_ladspa.so",
                            str(plugin.resolve()))
    output = directory / "out.wav"
    cmd = [ffmpeg, "-v", "error", "-y", "-i", directory / "in.wav",
           "-af", recipe, "-c:a", "pcm_s16le", output]
    # wait4 can include the Python parent's high-water mark on Linux.
    mac = sys.platform == "darwin"
    report = directory / "time.txt"
    timer = ["/usr/bin/time", "-o", report] + (["-l"] if mac else ["-f", "%M"])
    with subprocess.Popen(timer + cmd, env=dict(os.environ, LC_ALL="C")) as proc:
        _, status, usage = os.wait4(proc.pid, 0)
        proc.returncode = os.waitstatus_to_exitcode(status)
        if proc.returncode:
            raise RuntimeError("filter failed")
    with wave.open(str(output), "rb") as f:
        samples = f.readframes(f.getnframes())
    if len(samples) != 8 * 48000 * 2 or not any(samples):
        raise RuntimeError("empty or incomplete audio")
    text = report.read_text()
    rss = (int(re.search(r"(\d+)\s+maximum resident set size", text)[1])
           if mac else int(text.strip()) * 1024)
    return hashlib.sha256(samples).hexdigest(), usage.ru_utime + usage.ru_stime, rss


def main(ffmpeg, old, new):
    rng = random.Random(42)
    with tempfile.TemporaryDirectory() as tmp:
        directory = Path(tmp)
        with wave.open(str(directory / "in.wav"), "wb") as w:
            w.setparams((1, 2, 48000, 0, "NONE", ""))
            w.writeframes(b"".join(struct.pack("<h", 0 if i < 9600 else int(
                500 * math.sin(i * 0.045) + rng.gauss(0, 100)))
                for i in range(8 * 48000)))
        results = [[], []]
        for index in (0, 1, 1, 0, 0, 1):
            results[index].append(run(ffmpeg, (old, new)[index], directory))
        for label, rows in zip(("baseline", "candidate"), results):
            print(label, "median CPU seconds", statistics.median(r[1] for r in rows),
                  "median peak RSS bytes", statistics.median(r[2] for r in rows))
        if len({r[0] for rows in results for r in rows}) != 1:
            raise RuntimeError("PCM mismatch")
        print("All six decoded PCM streams match")


if __name__ == "__main__":
    main(*map(Path, sys.argv[1:]))
