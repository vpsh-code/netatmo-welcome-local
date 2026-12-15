"""Deterministic, synthetic household sounds for the Natural engine. Nothing here is recorded audio.
Every generator returns float64 mono at 16 kHz with unit RMS, so the caller sets the level."""
import numpy as np
R = 16000

def _unit(x):
    return x / (np.sqrt((x ** 2).mean()) + 1e-30)

def _bandnoise(rng, n, lo, hi):
    F = np.fft.rfft(rng.standard_normal(n))
    f = np.fft.rfftfreq(n, 1 / R)
    F[(f < lo) | (f > hi)] = 0
    return np.fft.irfft(F, n)

def cricket(n, f=4603.0, seed=1):
    rng = np.random.default_rng(seed); t = np.arange(n) / R
    chirp = (np.sin(2 * np.pi * 3.3 * t) > 0.2) * (0.5 + 0.5 * np.sin(2 * np.pi * 36 * t))   # pulse trains
    return _unit(np.sin(2 * np.pi * f * t + 0.3 * np.sin(2 * np.pi * 5 * t)) * chirp + 0.002 * rng.standard_normal(n))

def alarm(n, seed=2):
    t = np.arange(n) / R
    gate = ((t % 1.0) < 0.5).astype(float)
    return _unit((np.sin(2 * np.pi * 2900 * t) + 0.4 * np.sin(2 * np.pi * 5800 * t)) * gate)

def rain(n, seed=3):
    rng = np.random.default_rng(seed); out = np.zeros(n)
    hit = rng.random(n) < 150 / R
    for i in np.flatnonzero(hit):
        L = min(n - i, 200); out[i:i + L] += rng.random() * np.exp(-np.arange(L) / 25) * rng.standard_normal(L)
    F = np.fft.rfft(out); f = np.fft.rfftfreq(n, 1 / R); F[f < 1200] = 0
    return _unit(np.fft.irfft(F, n))

def footsteps(n, seed=4):
    rng = np.random.default_rng(seed); out = np.zeros(n); i = int(0.3 * R)
    while i < n - 3000:
        k = np.arange(3000)
        out[i:i + 3000] += np.exp(-k / 500) * np.sin(2 * np.pi * 110 * k / R) + 0.3 * np.exp(-k / 60) * rng.standard_normal(3000)
        i += int((0.5 + 0.25 * rng.random()) * R)
    return _unit(out)

def refrigerator(n, seed=5):
    rng = np.random.default_rng(seed); t = np.arange(n) / R
    hum = sum(a * np.sin(2 * np.pi * f * t + p) for f, a, p in [(50, 1, 0.1), (100, 0.7, 1.2), (150, 0.4, 2.0), (200, 0.2, 0.5)])
    return _unit(hum + 0.8 * _bandnoise(rng, n, 80, 500))

def ventilation(n, seed=6):
    rng = np.random.default_rng(seed)
    return _unit(_bandnoise(rng, n, 80, 400) + 0.5 * _bandnoise(rng, n, 1500, 5000))

def whisper(n, seed=7):
    rng = np.random.default_rng(seed); t = np.arange(n) / R
    env = np.clip(np.sin(2 * np.pi * 3.1 * t) * np.sin(2 * np.pi * 0.7 * t + 1) + 0.2, 0, None)
    return _unit(_bandnoise(rng, n, 1000, 5500) * env)

def speech_like(n, seed=8):
    """Harmonic, syllable-modulated voice stand-in, used when no real speech file is supplied."""
    rng = np.random.default_rng(seed); t = np.arange(n) / R
    f0 = 120 + 25 * np.sin(2 * np.pi * 0.4 * t)
    ph = 2 * np.pi * np.cumsum(f0) / R
    v = sum(np.sin(h * ph) / h for h in range(1, 30))
    env = np.clip(np.sin(2 * np.pi * 3.5 * t) + 0.3, 0, None) * (np.sin(2 * np.pi * 0.35 * t) > -0.3)
    return _unit(v * env + 0.05 * _bandnoise(rng, n, 2000, 6000) * env)

COMPONENTS = {
    "cricket (4.6 kHz)": cricket, "alarm": alarm, "rain": rain, "footsteps": footsteps,
    "refrigerator": refrigerator, "ventilation": ventilation, "whisper": whisper,
}

def mix_at(clean, noise, snr_db):
    """a = RMS(noise) * 10^(SNR/20) / RMS(clean); mixture = a*clean + noise."""
    a = np.sqrt((noise ** 2).mean()) * 10 ** (snr_db / 20) / np.sqrt((clean ** 2).mean())
    return a * clean, a * clean + noise

def metrics(s, y, n=None):
    """Pearson correlation, reconstruction SNR, SI-SDR, error power reduction (vs the noise), gain in dB."""
    if not np.any(y):                                   # a chain that outputs exact silence
        return {"corr": 0.0, "snr": -120.0, "sisdr": -120.0, "err_red": float("nan"), "gain_db": -120.0}
    e = y - s
    r = np.corrcoef(s, y)[0, 1]
    snr = 10 * np.log10((s ** 2).sum() / max((e ** 2).sum(), 1e-30))
    st = (y @ s) / (s @ s) * s
    sisdr = 10 * np.log10((st ** 2).sum() / max(((y - st) ** 2).sum(), 1e-30))
    red = 100 * (1 - (e ** 2).sum() / (n ** 2).sum()) if n is not None else float("nan")
    gain = 20 * np.log10(max((y @ s) / (s @ s), 1e-9))
    return {"corr": r, "snr": snr, "sisdr": sisdr, "err_red": red, "gain_db": gain}
