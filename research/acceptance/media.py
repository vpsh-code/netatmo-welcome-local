"""Validate decoded pictures, frame cadence, enhancement and Opus continuity."""

import itertools
import json
import subprocess as sp
import sys


def run(*args):
    return sp.check_output(args, timeout=45)


def pictures(path):
    data = run(
        "ffmpeg",
        "-v",
        "error",
        "-xerror",
        "-i",
        path,
        "-map",
        "0:v:0",
        "-fps_mode",
        "passthrough",
        "-f",
        "framemd5",
        "-",
    )
    return [
        row.split(b",")[-1].strip()
        for row in data.splitlines()
        if row and row[:1] != b"#"
    ]


def check(source, dest):
    meta = json.loads(
        run(
            "ffprobe",
            "-v",
            "error",
            "-show_streams",
            "-show_packets",
            "-show_entries",
            "stream=index,codec_name,channels,sample_rate,width,height:packet=stream_index,pts_time",
            "-of",
            "json",
            dest,
        )
    )
    v, a = meta["streams"]
    if (v["codec_name"], v["width"], v["height"]) != ("h264", 1920, 1080):
        raise ValueError("video format changed")
    if (a["codec_name"], a["sample_rate"], a["channels"]) != ("opus", "48000", 2):
        raise ValueError("audio format changed")
    for s, hz in ((v, 24), (a, 50)):
        pts = [
            float(p["pts_time"])
            for p in meta["packets"]
            if p["stream_index"] == s["index"]
        ]
        if len(pts) < hz * 7:
            raise ValueError("short capture")
        gaps = [y - x for x, y in itertools.pairwise(pts)]
        if min(gaps) <= 0 or max(gaps) > 1.5 / hz:
            raise ValueError(f"{s['codec_name']} gap range {min(gaps)} to {max(gaps)}")
        print(
            s["codec_name"], len(pts), "packets, max gap ms", round(1000 * max(gaps), 2)
        )
    ref = pictures(source)
    got = pictures(dest)
    if (
        not ref
        or len(got) < 168
        or not any(
            all(h == ref[(start + i) % len(ref)] for i, h in enumerate(got))
            for start in range(len(ref))
        )
    ):
        raise ValueError("decoded picture sequence diverged")
    print(len(got), "consecutive decoded pictures identical")
    pcm = run(
        "ffmpeg",
        "-v",
        "error",
        "-xerror",
        "-i",
        dest,
        "-map",
        "0:a:0",
        "-f",
        "s16le",
        "-",
    )
    if len(pcm) < 7 * 48000 * 4 or not any(pcm):
        raise ValueError("audio silent or incomplete")


if __name__ == "__main__":
    check(*sys.argv[1:])
