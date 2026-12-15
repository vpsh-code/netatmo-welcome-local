#!/usr/bin/env python3
"""Leave-one-recording-out validation of the Natural engine, with the existing DeepFilterNet chain
as a comparison. Needs numpy, scipy, a C compiler and, for the DeepFilterNet column, Docker.

  NATURAL_FIXTURES=/path/with/recordings python3 -I validate.py [--speech speech.wav] [--dfn-image IMAGE] [--reps 3]

The fixtures directory holds <camera>-0.wav, <camera>-1.wav, <camera>-2.wav (60 s, 16 kHz, mono) for each
camera, as supplied recordings of the camera's own sound. They are private household audio: keep them
outside Git and outside images. Nothing is written back; only the aggregate tables are printed.

For each camera and each held-out recording the engine is trained on the OTHER recordings only
(a fresh engine, accelerated clock), is closed, and a new engine instance loads the saved fingerprint,
as after a restart. It never receives the test background separately."""
import argparse, os, subprocess, sys, tempfile, wave
import numpy as np
from scipy.io import wavfile
from scipy.signal import butter, sosfiltfilt, resample_poly, stft

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from nlib import Engine, R
import fixtures as fx

D = 256  # added DSP delay in samples (16 ms)
ROOT = os.path.abspath(os.path.join(os.path.dirname(__file__), "..", ".."))
TZ = "CET-1CEST,M3.5.0,M10.5.0/3"
EDGES = [0, 40, 125, 250, 500, 1000, 2000, 3500, 5500, 8000]

def rd(p):
    r, x = wavfile.read(p)
    assert r == R
    return x.astype(np.float64) / (2 ** 31 if x.dtype == np.int32 else 32768.0)

def strip_silence(x, min_run=8000):
    """Digital silence (a long run of exact zeros) is invalid audio and is not used."""
    z = x == 0
    keep = np.ones(len(x), bool); j = 0
    while j < len(x):
        if z[j]:
            k = j
            while k < len(x) and z[k]:
                k += 1
            if k - j >= min_run:
                keep[j:k] = False
            j = k
        else:
            j += 1
    return x[keep]

def hp40(x):
    return sosfiltfilt(butter(4, 40, fs=R, btype="high", output="sos"), x)

def build(path):
    """The test hooks (simulated clock, synchronous learner) are not exported by the production build,
    so the harness compiles the same source with default symbol visibility."""
    subprocess.run([os.environ.get("CC", "cc"), "-O3", "-fno-math-errno", "-fPIC", "-shared", "-Wall", "-Wextra",
                    os.path.join(ROOT, "audio/natural.c"), "-o", path, "-lm", "-lpthread"], check=True)

class Cam:
    def __init__(self, so, cam_dir, name, held, reps):
        self.so, self.name, self.held = so, name, held
        self.cam_id = {"entrance": 0x0A0001, "living_room": 0x0A0002}.get(name, 0x123456)
        self.dir = tempfile.mkdtemp(prefix="natural-val-")
        e = Engine(so, cam=self.cam_id, ndir=self.dir, t0=1.8e9, tz=TZ)
        for _ in range(reps):
            for i in range(3):
                if i != held:
                    e.process(strip_silence(rd(f"{cam_dir}/{name}-{i}.wav")))
        self.trained = e.status()
        e.close()
        self.noise = strip_silence(rd(f"{cam_dir}/{name}-{held}.wav"))

    def run(self, x, frozen=False, t0=1.8e9 + 20000):
        """New engine instance (a restart) that loads the saved fingerprint. frozen=True keeps learning
        off by letting another instance own the fingerprint, which is what a second viewer does."""
        holder = Engine(self.so, cam=self.cam_id, ndir=self.dir, t0=t0, tz=TZ) if frozen else None
        e = Engine(self.so, cam=self.cam_id, ndir=self.dir, t0=t0 + 1, tz=TZ)
        y = e.process(np.concatenate([x, np.zeros(D)]))[D:]
        e.close()
        if holder:
            holder.close()
        return y

def dfn(image, x):
    """The production DeepFilterNet chain from the given image. Output is brought back to 16 kHz and
    aligned by cross-correlation; its absolute level (it adds make-up gain and a compressor) is not used."""
    if not image:
        return None
    d = tempfile.mkdtemp(prefix="natural-dfn-"); os.chmod(d, 0o777)
    w = wave.open(f"{d}/in.wav", "wb"); w.setnchannels(1); w.setsampwidth(2); w.setframerate(R)
    w.writeframes((np.clip(x, -1, 1) * 32767).astype("<i2").tobytes()); w.close()
    chain = ("aresample=48000,aformat=channel_layouts=mono,highpass=f=150,volume=20dB,alimiter=limit=0.9:level=0,"
             "ladspa=file=/opt/netatmo-welcome-local/libdeep_filter_ladspa.so:plugin=deep_filter_mono:controls=100|-10|30|20|0|0.02,"
             "acompressor=threshold=0.035:ratio=4:attack=5:release=200:makeup=8,alimiter=limit=0.9:level=0")
    subprocess.run(["docker", "run", "--rm", "-v", f"{d}:/data", "--entrypoint", "/usr/bin/ffmpeg", image, "-hide_banner", "-v", "error",
                    "-y", "-i", "/data/in.wav", "-af", chain, "-ar", "48000", "/data/out.wav"], check=True)
    r, y = wavfile.read(f"{d}/out.wav")
    y = resample_poly(y.astype(np.float64) / 32768.0, 1, 3)[: len(x)]
    if np.abs(y).max() < 2e-5:
        return np.zeros(len(x))
    n = min(len(x), len(y), 16 * R)
    c = np.fft.irfft(np.fft.rfft(x[:n], 2 * n) * np.conj(np.fft.rfft(y[:n], 2 * n)))
    lag = np.argmax(np.r_[c[-3 * R // 5:], c[:3 * R // 5]]) - 3 * R // 5   # +-0.6 s
    y = np.roll(y, lag)
    return y

def table(title, header, rows):
    print(f"\n### {title}\n")
    print("| " + " | ".join(header) + " |")
    print("|" + "|".join("---" for _ in header) + "|")
    for r in rows:
        print("| " + " | ".join(r) + " |")

def band_gain(s, y):
    """Projected gain of the clean component in the output per band, in dB. Bands holding under 1% of the
    component's energy are left out (nan): a ratio of two tiny numbers says nothing."""
    out = []
    total = (s ** 2).sum()
    for lo, hi in zip(EDGES[:-1], EDGES[1:]):
        hi = min(hi, 7990); lo = max(lo, 20)
        sos = butter(4, [lo, hi], fs=R, btype="band", output="sos")
        a, b = sosfiltfilt(sos, s), sosfiltfilt(sos, y)
        out.append(20 * np.log10(max((b @ a) / (a @ a), 1e-6)) if (a ** 2).sum() >= 0.01 * total else float("nan"))
    return out

def quiet_reduction(x, y, q=20):
    f, t, A = stft(x, R, nperseg=2000, noverlap=1000)
    _, _, B = stft(y, R, nperseg=2000, noverlap=1000)
    pa, pb = np.abs(A) ** 2, np.abs(B) ** 2
    out = []
    for lo, hi in zip(EDGES[:-1], EDGES[1:]):
        m = (f >= lo) & (f < hi)
        out.append(10 * np.log10(np.percentile(pa[m].sum(0), q) / max(np.percentile(pb[m].sum(0), q), 1e-30)))
    return out

def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--fixtures", default=os.environ.get("NATURAL_FIXTURES"))
    ap.add_argument("--speech")
    ap.add_argument("--dfn-image")
    ap.add_argument("--reps", type=int, default=3, help="passes over the two training recordings (3 is about 6 min of learning)")
    ap.add_argument("--cameras", default="entrance,living_room")
    a = ap.parse_args()
    if not a.fixtures:
        sys.exit("Set NATURAL_FIXTURES to a folder of <camera>-<0|1|2>.wav recordings (kept outside Git).")
    so = os.path.join(tempfile.mkdtemp(prefix="natural-so-"), "libnatural.so"); build(so)
    speech = rd(a.speech) if a.speech else fx.speech_like(R * 40)
    print(f"# Natural engine validation (training passes: {a.reps}; speech: {'supplied file' if a.speech else 'synthetic stand-in'})")
    for name in a.cameras.split(","):
        sp_rows, env_rows, mix_rows = [], [], []
        qrows = []
        for held in range(3):
            cam = Cam(so, a.fixtures, name, held, a.reps)
            st = cam.trained
            print(f"\n## {name}, held-out recording {held}: trained on the other two; confidence {st['confidence']:.2f}, "
                  f"samples used {st['samples_used']:,}, tones {[round(t['hz']) for t in st['tones'] if t['active']]}, "
                  f"modulation {st['modulation_hz']:.1f} Hz")
            n = cam.noise; L = min(len(n), len(speech)); n0, sp = n[:L], speech[:L]
            for snr in (20, 10, 0, -5):
                s, m = fx.mix_at(sp, n0, snr)
                y = cam.run(m); yd = dfn(a.dfn_image, m)
                for band, f in (("full", lambda v: v), (">40 Hz", hp40)):
                    row = [name, str(held), f"{snr:+d}", band]
                    for lab, sig in (("orig", m), ("natural", y), ("dfn", yd)):
                        if sig is None:
                            row += ["-", "-"]; continue
                        mm = fx.metrics(f(s), f(sig), f(n0)); row += [f"{mm['corr']:.4f}", f"{mm['sisdr']:.1f}"]
                    sp_rows.append(row)
            if held == 2:
                for cname, gen in fx.COMPONENTS.items():
                    comp = gen(L)
                    for snr in (10, 0):
                        s, m = fx.mix_at(comp, n0, snr)
                        alone = cam.run(s, frozen=True); mixed = cam.run(m); yd = dfn(a.dfn_image, m)
                        ma = fx.metrics(s, alone); mm = fx.metrics(s, mixed, n0)
                        bg = band_gain(s, alone)
                        worst = max((v for v in bg if v == v), key=abs)
                        # transient preservation: ratio of the largest 5 ms peak, alone through the filter
                        pk = lambda v: np.max(np.abs(v))
                        dd = fx.metrics(s, yd) if yd is not None else None
                        env_rows.append([name, cname, f"{snr:+d}", f"{ma['corr']:.4f}", f"{ma['gain_db']:+.2f}", f"{worst:+.2f}",
                                         f"{20 * np.log10(pk(alone) / pk(s)):+.2f}", f"{mm['corr']:.4f}", f"{mm['gain_db']:+.2f}",
                                         f"{dd['corr']:.4f}" if dd else "-", f"{dd['sisdr']:.1f}" if dd else "-"])
                # everything at once
                parts = [gen(L) for gen in fx.COMPONENTS.values()] + [sp]
                comp = sum(p / np.sqrt(len(parts)) for p in parts)
                s, m = fx.mix_at(comp, n0, 5)
                y = cam.run(m); yd = dfn(a.dfn_image, m)
                for lab, sig in (("original", m), ("natural", y), ("deepfilternet", yd)):
                    if sig is None: continue
                    mm = fx.metrics(s, sig, n0)
                    mix_rows.append([name, lab, f"{mm['corr']:.4f}", f"{mm['sisdr']:.1f}", f"{mm['snr']:.1f}"])
                y = cam.run(n0)
                qrows.append([name] + [f"{v:.1f}" for v in quiet_reduction(n0, y)])
        table(f"{name}: speech at several SNRs (correlation, SI-SDR dB; mean over held-out folds below)",
              ["camera", "held", "SNR dB", "band", "orig r", "orig SI-SDR", "natural r", "natural SI-SDR", "dfn r", "dfn SI-SDR"], sp_rows)
        table(f"{name}: each environmental sound through the learned filter (held-out recording 2); "
              "alone = learning frozen, no camera noise; mixed = with the held-out camera noise",
              ["camera", "sound", "SNR dB", "alone r", "alone gain dB", "worst band dB", "peak dB", "mixed r", "mixed gain dB", "dfn mixed r", "dfn SI-SDR"], env_rows)
        table(f"{name}: all sounds at once plus speech, 5 dB above the camera noise", ["camera", "chain", "r", "SI-SDR dB", "SNR dB"], mix_rows)
        table(f"{name}: camera noise alone, quiet-moment (20th percentile) reduction in dB per band, bands "
              + ", ".join(f"{lo}-{hi}" for lo, hi in zip(EDGES[:-1], EDGES[1:])), ["camera"] + [f"{lo}-{hi}" for lo, hi in zip(EDGES[:-1], EDGES[1:])], qrows)

if __name__ == "__main__":
    main()
