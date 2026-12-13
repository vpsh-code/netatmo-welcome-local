"""Offline ABI, feature and media comparison with a trusted compact runtime."""
from pathlib import Path
import re
import statistics
import subprocess as sp
import sys

root, original, candidate, frame = map(Path, sys.argv[1:])
loader = root / 'lib64/ld-linux-x86-64.so.2'
lib = root / 'lib/x86_64-linux-gnu'
plugin = root / 'opt/netatmo-welcome-local/libdeep_filter_ladspa.so'
recipe = (Path(__file__).resolve().parents[2] / 'src/main.rs').read_text().split('const FILTER: &str = "')[1].split('"')[0]
recipe = recipe.replace('/opt/netatmo-welcome-local/libdeep_filter_ladspa.so', str(plugin.resolve()))


def run(binary, args, data=None):
    cmd = [loader, '--library-path', lib, binary, '-hide_banner', '-nostats', *args]
    p = sp.run(cmd, input=data, capture_output=True, timeout=30)
    if p.returncode:
        raise RuntimeError(p.stderr.decode()[-500:])
    return p.stdout, p.stderr.decode()


def compare(args, data=None):
    a, b = [run(binary, args, data)[0] for binary in (original, candidate)]
    if not a or a != b:
        raise RuntimeError(f'empty or different outputs for {args[0]}')
    print(args[0], len(a), 'bytes identical')
    return a


for option in ('-protocols', '-filters', '-encoders', '-decoders', '-muxers', '-demuxers', '-bsfs'):
    compare([option])
for size in ('320:180', '640:360', '1280:720'):
    jpeg = compare(['-i', '-', '-vf', 'scale=' + size, '-c:v', 'mjpeg', '-f', 'mjpeg', '-'], frame.read_bytes())
    if not (jpeg.startswith(b'\xff\xd8') and jpeg.endswith(b'\xff\xd9')):
        raise RuntimeError('invalid JPEG markers')
audio = ['-f', 'lavfi', '-i', 'sine=frequency=445:sample_rate=48000:duration=12',
         '-af', recipe, '-ar', '48000', '-ac', '2']
compare(audio + ['-c:a', 'pcm_s16le', '-f', 'wav', '-'])
opus = audio + ['-c:a', 'libopus', '-f', 'mpegts', '-']
compare(opus)
results = [[], []]
for index in [0,1,1,0,0,1,1,0,0,1]:
    _, log = run((original, candidate)[index], ['-benchmark', *opus])
    user, system, rss = re.search(r'utime=([.0-9]+)s stime=([.0-9]+)s.*?maxrss=(\d+)KiB', log, re.S).groups()
    results[index].append((float(user)+float(system), int(rss)))
for binary, rows in zip((original, candidate), results):
    print(binary.stat().st_size, 'bytes, median CPU seconds and peak KiB', *map(statistics.median, zip(*rows)))
