"""Probe active loopback relays. No writes to the production API or camera."""
import json
import re
import secrets
import subprocess as sp
import sys
from http.client import HTTPConnection
from pathlib import Path


def inventory(port):
    # Do not use environment proxies or follow redirects with local data.
    conn = HTTPConnection("127.0.0.1", port, timeout=3)
    try:
        conn.request("GET", "/api/streams")
        response = conn.getresponse()
        if response.status != 200:
            raise RuntimeError("local API unavailable")
        streams = json.loads(response.read(1024 * 1024))
    finally:
        conn.close()
    if not streams or not all(re.fullmatch(r"[a-zA-Z0-9_-]+", k) and
                              v.get("consumers") for k, v in streams.items()):
        raise RuntimeError("expected active streams")
    return set(streams)


def decode(args, source=None):
    cmd = ["ffprobe", "-v", "error", *args, "-count_frames",
           "-show_entries", "stream=codec_type,codec_name,nb_read_frames,width,height",
           "-of", "json"]
    result = sp.run(cmd, stdin=source, stdout=sp.PIPE, stderr=sp.DEVNULL, timeout=16)
    if result.returncode:
        raise RuntimeError("decoder failed")
    tracks = json.loads(result.stdout)["streams"]
    for kind in ("audio", "video"):
        if not any(t["codec_type"] == kind and int(t.get("nb_read_frames", 0)) > 1
                   for t in tracks):
            raise RuntimeError(f"missing decoded {kind}")
    print(tracks, flush=True)


def trial(image, url, recipe):
    name = "relay-check-" + secrets.token_hex(8)
    cmd = ["docker", "run", "--rm", "--pull=never", "--name", name,
           "--network=host", "--log-driver=none", "--read-only", "--cap-drop=ALL",
           "--security-opt=no-new-privileges", "--pids-limit=64", "--memory=160m",
           "--user=65532:65532", "--entrypoint=/usr/bin/ffmpeg", image,
           "-v", "error", "-nostdin", "-rtsp_transport", "tcp", "-timeout", "4000000",
           "-i", url, "-t", "6", "-map", "0:v:0", "-map", "0:a:0", "-c:v", "copy",
           "-af", recipe, "-ar", "48000", "-ac", "2", "-c:a", "libopus",
           "-max_interleave_delta", "100000", "-flush_packets", "1",
           "-muxdelay", "0", "-f", "mpegts", "pipe:1"]
    proc = sp.Popen(cmd, stdout=sp.PIPE, stderr=sp.DEVNULL)
    try:
        decode(["-i", "pipe:0"], proc.stdout)
        if proc.wait(timeout=3):
            raise RuntimeError("test encoder failed")
    finally:
        proc.stdout.close()
        if proc.poll() is None:
            sp.run(["docker", "rm", "-f", name], stdout=sp.DEVNULL,
                   stderr=sp.DEVNULL, timeout=5)
            proc.wait(timeout=3)


def main(api, rtsp, image):
    before = inventory(int(api))
    raw = sorted(k for k in before if k.endswith("_local"))
    if not raw or len(before) > 8 or not re.fullmatch("sha256:[0-9a-f]{64}", image):
        raise RuntimeError("check relay count or image digest")
    source = (Path(__file__).resolve().parents[1] / "src/main.rs").read_text()
    recipe = source.split('const FILTER: &str = "', 1)[1].split('"', 1)[0]
    if not recipe.startswith("aresample="):
        raise RuntimeError("missing filter")
    base = f"rtsp://127.0.0.1:{int(rtsp)}/"
    for index, key in enumerate(raw):
        print("Trial", index + 1, flush=True)
        try:
            trial(image, base + key, recipe)
        finally:
            if inventory(int(api)) != before:
                raise RuntimeError("inventory changed")
            for k in sorted(before):
                decode(["-rtsp_transport", "tcp", "-read_intervals", "%+3", base + k])
            print("Production streams decoded", flush=True)


if __name__ == "__main__":
    if len(sys.argv) != 4:
        sys.exit("Usage: relay-check.py API_PORT RTSP_PORT LOCAL_IMAGE_ID")
    try:
        main(*sys.argv[1:])
    except Exception as exc:
        sys.exit("Relay check failed: " + type(exc).__name__)
