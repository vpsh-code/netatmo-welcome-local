"""Compare synthetic speech through the shipping recipe and the native prototype."""

import ctypes as C
import json
import struct
import subprocess as sp
import sys
import tempfile
from pathlib import Path

import numpy as np


def packets(path):
    meta = sp.check_output(
        [
            "ffprobe",
            "-v",
            "error",
            "-show_packets",
            "-show_entries",
            "packet=pos,size",
            "-of",
            "json",
            path,
        ]
    )
    data = path.read_bytes()
    for packet in json.loads(meta)["packets"]:
        start = int(packet["pos"])
        yield data[start : start + int(packet["size"])]


def decode(lib, frames):
    lib.opus_decoder_create.argtypes = [C.c_int, C.c_int, C.POINTER(C.c_int)]
    lib.opus_decoder_create.restype = C.c_void_p
    lib.opus_decode_float.argtypes = [
        C.c_void_p,
        C.c_char_p,
        C.c_int,
        C.c_void_p,
        C.c_int,
        C.c_int,
    ]
    lib.opus_decoder_destroy.argtypes = [C.c_void_p]
    lib.opus_decoder_destroy.restype = None
    error = C.c_int()
    d = lib.opus_decoder_create(48000, 2, C.byref(error))
    if error.value or not d:
        raise RuntimeError("decoder creation failed")
    pcm = []
    try:
        for frame in frames:
            block = np.empty((5760, 2), dtype=np.float32)
            n = lib.opus_decode_float(d, frame, len(frame), block.ctypes.data, 5760, 0)
            if n != 960:
                raise RuntimeError(f"unexpected decoded duration {n}")
            pcm.append(block[:n].copy())
    finally:
        lib.opus_decoder_destroy(d)
    return np.concatenate(pcm)


def unframe(path):
    with path.open("rb") as f:
        while header := f.read(2):
            size = struct.unpack(">H", header)[0]
            data = f.read(size)
            if not size or len(data) != size:
                raise ValueError("bad packet length")
            yield data


def main(root, ffmpeg, native, tmp):
    plugin = root / "opt/netatmo-welcome-local/libdeep_filter_ladspa.so"
    libdir = root / "lib/x86_64-linux-gnu"
    opus = libdir / "libopus.so.0"
    lib = C.CDLL(str(opus))
    recipe = (
        (Path(__file__).resolve().parents[2] / "src/main.rs")
        .read_text()
        .split('const FILTER: &str = "')[1]
        .split('"')[0]
    )
    recipe = recipe.replace(
        "/opt/netatmo-welcome-local/libdeep_filter_ladspa.so", str(plugin)
    )
    wav = sp.check_output(
        [
            "espeak-ng",
            "--stdout",
            "The quick brown fox jumps over the lazy dog. Please check the microphone.",
        ]
    )
    src, ref = tmp / "in.mp4", tmp / "ref.mp4"
    # MP4 is only the input container. Both branches receive the same Opus payloads.
    sp.run(
        [
            "ffmpeg",
            "-v",
            "error",
            "-i",
            "-",
            "-ac",
            "1",
            "-ar",
            "48000",
            "-c:a",
            "libopus",
            "-frame_duration",
            "20",
            src,
        ],
        input=wav,
        check=True,
    )
    incoming = tmp / "in.pkt"
    incoming.write_bytes(b"".join(struct.pack(">H", len(b)) + b for b in packets(src)))
    out = tmp / "out.pkt"
    sp.run(
        [
            native,
            "--opus",
            opus,
            "--plugin",
            plugin,
            "--input",
            incoming,
            "--output",
            out,
        ],
        check=True,
    )
    # The compact build can read MP4 but writes MPEG-TS. Remux only for packet extraction.
    ts = tmp / "ref.ts"
    sp.run(
        [
            root / "lib64/ld-linux-x86-64.so.2",
            "--library-path",
            libdir,
            ffmpeg,
            "-v",
            "error",
            "-ignore_editlist",
            "1",
            "-i",
            src,
            "-af",
            recipe,
            "-ac",
            "2",
            "-ar",
            "48000",
            "-c:a",
            "libopus",
            "-application:a",
            "lowdelay",
            "-f",
            "mpegts",
            ts,
        ],
        check=True,
    )
    sp.run(["ffmpeg", "-v", "error", "-i", ts, "-c", "copy", ref], check=True)
    a = decode(lib, packets(ref))
    b = decode(lib, unframe(out))
    for label, pcm in [("reference", a), ("native", b)]:
        rms = np.sqrt(np.mean(pcm**2, axis=0))
        if not np.all(np.isfinite(pcm)) or min(rms) < 1e-5:
            raise RuntimeError("silent or invalid speech")
        print(
            label,
            len(pcm),
            "samples/channel, RMS dBFS",
            20 * np.log10(rms),
            "peak",
            np.max(abs(pcm)),
        )
    x, y = a[:, 0].astype(float), b[:, 0].astype(float)
    n = 1 << (len(x) + len(y) - 1).bit_length()
    corr = np.fft.irfft(np.fft.rfft(x, n) * np.fft.rfft(y, n).conj(), n)
    lag = int(np.argmax(corr))
    if lag > n // 2:
        lag -= n
    x = x[max(lag, 0) :]
    y = y[max(-lag, 0) :]
    length = min(len(x), len(y))
    print(
        "alignment offset",
        lag,
        "samples, aligned correlation",
        round(np.corrcoef(x[:length], y[:length])[0, 1], 5),
    )


if __name__ == "__main__":
    with tempfile.TemporaryDirectory() as d:
        main(*(Path(p).resolve() for p in sys.argv[1:]), Path(d))
