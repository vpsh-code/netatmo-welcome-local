# Ambient: continuous self-noise cancellation for each camera

Ambient removes the noise a camera makes itself (sensor and power electronics: a steady whine, a 24 Hz throb,
broadband hiss) and keeps the sound of the room. It is not a speech enhancer: it has no voice detector and
never mutes, gates or rides the gain. DeepFilterNet stays as "Voice Focus".

The name: this is processed sound, so it is not called "natural". **Ambient** is what you hear (the room, with only the
camera's own noise taken out); the technique is **camera self-noise cancellation**. Inside the code and in saved
configurations the working name `natural` remains (`natural.c`, `natural_mono`, `*_natural` streams, `natural-enable`),
so nothing already set up needs to change. The picture of how it and Voice Focus work is in [Audio architecture](AUDIO-ARCHITECTURE.md).

Status: preview, off by default, added beside the existing streams. See [Known issues](KNOWN-ISSUES.md)
and the [validation record](AMBIENT-VALIDATION.md) for what it does not do.

## Three ways to listen

| | Original | Voice Focus | Ambient (preview) |
|---|---|---|---|
| What it is | The camera's own sound | [DeepFilterNet](https://github.com/Rikorose/DeepFilterNet), a neural network by Rikorose and others, plus a make-up gain and a compressor | This project's own algorithm, `audio/natural.c`: a statistical noise profile per camera, no neural network |
| What it keeps | Everything, including the camera's hiss | Voices. Everything else is turned down, steady noise to near silence | Everything except the sound it learned to be the camera's own |
| What it needs to know | nothing | nothing about your camera: it recognises voice | Your camera: it learns it from quiet moments, continuously |
| Sounds like | Hiss and a throb behind everything | Strong, bursty voice; silent between words | The room as it is, with the hiss much lower |
| Hear what is removed | not offered | what Voice Focus takes out | what Ambient takes out |

```mermaid
flowchart LR
    CAM["Camera audio<br/>(Opus, 16 kHz)"] --> ORIG["Original<br/>unchanged"]
    CAM --> VF["Voice Focus<br/>150 Hz high-pass, +20 dB,<br/>DeepFilterNet, compressor"]
    CAM --> NAT["Ambient<br/>noise profile + gentle Wiener gain<br/>+ cuts at the camera's own tones"]
    CAM -. "copy of the audio" .-> LRN["Learner (separate thread)<br/>keeps only quiet, steady 10 s stretches<br/>fast / slow / historical averages"]
    LRN <--> PROF[("Fingerprint<br/>5.7 KB per camera<br/>saved atomically")]
    PROF -- "what to cut" --> NAT
    ORIG --> OUT["Browser, Frigate, Apple Home"]
    VF --> OUT
    NAT --> OUT
    NAT -- "original minus Ambient" --> RN["Hear what is removed:<br/>only the camera's noise"]
    VF -- "original minus Voice Focus" --> RV["Hear what is removed:<br/>everything but voice"]
```

## What runs

`audio/natural.c` is one LADSPA plugin, about 1,100 lines of C with no dependencies beyond libm and pthreads.
`go2rtc` runs it inside the camera's `ffmpeg` process, so there is no extra process or socket and nothing
waits on the live path.

- **Live path** (16 kHz, 16 ms delay: 256-point square-root-Hann STFT, hop 64, overlap-add). A 2nd-order
  high-pass at 12 Hz, up to six cuts at tones the engine found (1 to 7.8 kHz, scaled by confidence; see below for depth and width), and a per-bin Wiener gain from the learned noise spectrum with decision-directed a priori SNR.
  The gain is raised to the power of the confidence, so an unproven fingerprint cuts little. The noise estimate is over-subtracted by 2 times. Tone cuts above 3.5 kHz are deep (up to 24 dB) and wide (Q 25); below it, where speech lives, they stay gentle (up to 12 dB, Q 60). The floor is 30 dB
  of cut (the third control); gains are smoothed in time (attack 0.5, release 0.15) and across three bins to avoid musical noise.
- **Learner** (separate thread, fed by a lock-free ring). It watches 10 s epochs and accepts only quiet,
  steady ones: it rejects speech and transients (a moving quiet-floor tracker plus a hold), clipping, digital
  silence and gaps. Per bin it uses a mean clamped to 8 times the median. It finds tones in a 1024-point
  spectrum (line at least 6 dB above its neighbours, tracked as it drifts) and cyclic modulation by complex
  demodulation of the 3 to 7.5 kHz envelope, and it only believes a candidate when the long-run profile agrees.
- **Throb canceller.** Some cameras pulse their hiss at a steady rate (the two here, at 24.0 Hz). Once the learner
  has confirmed a rate between 12 and 40 Hz with enough strength and confidence, the live path follows the pulse
  with a running complex demodulation of the 3 to 7.5 kHz energy (tracking time 6 s) and lets the noise estimate rise
  and fall with it, so the cut deepens at each peak. Energy well above the learned noise is clamped, so a real sound
  carries no 24 Hz structure into the estimate. Scaling its depth above 1 was unstable and is not used.
- **Three timescales**: fast (tau 20 s), slow (12 h, with a shorter constant while the profile is young) and
  historical (14 days), with `alpha = exp(-dt/tau)`. Epochs between 01:00 and 04:00 local time weigh 1.5 times
  more when they are also acoustically quiet. A sound is not called camera noise just because it persists:
  it must also match the tone and modulation evidence and the slow profile. An epoch off the slow profile in
  at least two of eight bands by more than 4 dB is rejected, and a long run of rejections flags a change, which
  is adopted only when the evidence supports it.
- **Confidence** = `(1 - exp(-slow_seconds/300)) * (0.35 + 0.65 * evidence)`, at most 0.95. It rises within
  minutes. `maturity` is the slower label: starting, provisional (under 30 minutes of accepted sound), learning
  (under 6 hours), established, mature (after 3 days of history).

## What is stored

One file per camera, `<data>/natural/<id>.prof`: 5,688 bytes, versioned, CRC-32, written to a temporary file,
`fsync`ed and renamed. No audio is stored. `<id>` is the low 24 bits of the camera's HomeKit device id (its
MAC address), so it does not change when the IP address does. A copy is kept at `.prev` and refreshed every
6 hours. A damaged or incompatible file is renamed `.corrupt-<time>`, never deleted, and the previous copy is
used, or a fresh start if that is unusable too. Only one process writes a camera's file (`flock`); the others
follow it. `<id>.status.json` (every 5 s) is what the page shows. `<id>.cmd` takes `reset` or `restore`.

## Rolling back

Keep the 0.1.31 image and take Ambient out: restore the saved `go2rtc.yaml` (or run `natural-disable`), then recreate `local`. Do not go back to the 0.1.30 image on a host where another program publishes the engine's RTSP port on the LAN address: that image will not start its engine there.

## Footprint (measured)

| | Target | Measured |
|---|---|---|
| Plugin binary | under 100 KB | 64,360 bytes, glibc 2.34 or newer symbols only |
| Working memory per camera | under 250 KB | 88,744 bytes of engine state (ring buffer included) plus 5,688 bytes of profile |
| CPU per camera | under 1% | 0.46% audio plus 0.17% learner on the Frigate host (engine's own timers); 0.35% offline benchmark including the learner |
| Latency | 8 to 20 ms, never over 30 | 16 ms (256 samples at 16 kHz) |
| Live path waiting | none | none: the learner runs on its own thread; the ring drops its oldest samples and resets the learner, never the audio |

The controller binary is 3.09 MB. The preview image grew from 19.3 MB to 20.9 MB (plugin, controller changes
and the new page).

## Turning it on and off

```
netatmo-local natural-enable --tz "CET-1CEST,M3.5.0,M10.5.0/3"   # add *_natural and *_natural_removed
netatmo-local natural-disable                                     # take them out again
```

`natural-enable` only adds streams (`<camera>_natural`, `<camera>_natural_removed`, `<camera>_natural_original`) and a `preload` so the
camera learns without a viewer. The original, `_local` and `_enhanced` streams and every recording path are
untouched. `--tz` is written to `natural/timezone` because the container runs in UTC.

The page has an audio selector (Original, Ambient, Voice Focus), an A/B toggle, a "Hear what is removed"
option, and a learning panel with samples used, accepted and rejected epochs, confidence history, estimated
cut by band (an estimate, not measured accuracy), tones, modulation, latency, CPU and overruns, with
`Restore previous` and `Reset` (each asks twice).

## Reproducing the numbers

```
python3 -I tests/test_natural.py                     # synthetic, stdlib only
NATURAL_FIXTURES=/dir/with/<camera>-{0,1,2}.wav \
  python3 -I research/natural/validate.py --speech clean.wav --dfn-image IMAGE
```

The recordings are private and stay outside Git and out of images. The harness builds the plugin with its
test hooks (simulated clock, learner run in step) and prints tables only.

## Monitoring

`scripts/natural/welcome-natural-report` keeps aggregate statistics only (the engine's status values and
level percentiles of the original and Ambient audio). `snapshot` runs every 30 minutes, `morning` at 06:30 UTC
compares with the baseline and writes `/var/lib/welcome-natural/latest.md`. Units are in `scripts/natural/`.

## Trying it from this branch

Until the branch is merged and an image is published, the Ambient plugin and the updated controller are built
from source and packaged on top of the released image:

```sh
scripts/build-natural.sh libnatural.so        # refuses a plugin that needs a newer glibc than 2.34
cargo build --release
scripts/package-natural.sh ghcr.io/vpsh-code/welcome-local:0.1.30-preview <your-tag> target/release/netatmo-local libnatural.so
```

`package-natural.sh` loads both plugins inside the finished image and removes the tag if either fails. Point the
install at the new tag with `WELCOME_IMAGE=<your-tag>`, then `./welcome.sh --ambient on`. The 0.1.30 image alone
cannot start its engine while another service publishes port 8554 on the same host (the 0.1.31 controller
fixes that), so do not use it as the base for a Frigate host.
