# The camera-noise filter (not the default)

> **Status.** Since 0.1.30 (not yet released) the default is DeepFilterNet again. This filter
> let a whine at about 5.6 kHz through on one of two cameras, which, with all other noise cut, sounded
> like a cricket, and it is no longer shipped. Its source (`audio/`, `scripts/build-camnoise.sh`) stays
> for experiments. Releases 0.1.25 to 0.1.29 used it; saved settings move to DeepFilterNet at startup.

The Netatmo Welcome adds its own hiss and hum to everything its microphone records. Welcome Local
has a custom filter for exactly that: it **fingerprints the camera's own noise and cuts it**, and
leaves the rest of the room alone. A cricket, an alarm or breaking glass stays audible, because none
of them matches the fingerprint.

## Why not a general noise remover

Up to 0.1.24 the enhanced audio used DeepFilterNet, a good neural network for *voices*. Its job is
to keep speech and remove everything else, which is the wrong job for a home camera. In a test mix
on real camera noise it turned a cricket down by 21 dB, an alarm by 22 dB and breaking glass by
15 dB. The new filter left all three within 2 dB.

## How it works

1. **Fingerprint.** With the room quiet, what the camera sends is its own noise. Its average
   strength at 257 frequencies, measured over 3 seconds, is the fingerprint. Two cameras were
   measured and the stronger value kept at each frequency (`audio/noise_profile.h`).
2. **Compare.** Every 16 ms the incoming sound is split into the same frequencies (short-time
   Fourier transform).
3. **Cut.** Where a frequency holds nothing beyond the fingerprint, it is turned down by up to
   40 dB. Where something stands out, it passes. The gain is a Wiener filter with a
   decision-directed estimate (Ephraim and Malah, 1984) and a second pass that keeps short sounds
   intact (Plapous, Marro and Scalart, 2006).

4. **Check that the noise is really there.** The filter also tracks the quietest moment of each
   frequency over the last 6 seconds. It never cuts more than that shows: a camera with less noise,
   or none, is left alone.

The live audio can only lower the fingerprint, never raise it, so a sound that goes on for an hour
is never slowly learned as noise beyond what the fingerprint already holds. It is 14 KB of plain C (`audio/camnoise.c`), with no model
weights and no dependencies beyond the C library.

## What was measured

| | DeepFilterNet | Camera-noise filter |
|---|---:|---:|
| Filter plugin | 9,269,456 bytes | 14,336 bytes |
| Installed Linux image | 34.6 MB | 25.3 MB |
| Compressed image | about 19 MB | about 11 MB |
| CPU per camera, one core of an i5-6500T | 12 to 13% | 4.5% |
| Memory per audio process (PSS) | 13.9 MB | 7.7 MB |

- **Noise removed:** 38 to 39 dB in quiet moments on both cameras, using recordings made after the
  fingerprint and not used to build it.
- **A camera without the noise:** faint sounds (-60 dBFS) lose 0.3 dB, and 0.6 dB in the worst
  tenth of clips. Without step 4 (release 0.1.25) they lost 6 dB, and 30 dB in the worst tenth.
- **On the live feeds** after deployment, the quietest moment was about -50 dBFS from the camera and
  -69 dBFS enhanced, even though the enhanced stream was also boosted by 20 dB. Since 0.1.29 the
  enhanced stream is another 12 dB louder, so what noise is left is 12 dB louder too.
- **Other sounds:** kept within 0.6 dB on average across recordings of crickets, birds, rain,
  alarms, sirens, glass, footsteps, knocks, a dog and a crying baby mixed with camera noise.

## Settings

The enhanced stream runs `controls=80|6|12`, chosen by listening on the real cameras with
earphones, where the leftover noise of the first settings (`40|0`) was still audible.

| Setting | Now | What it does |
|---|---:|---|
| Depth | 80 | how far noise is turned down, in dB |
| Strength | 6 | how much above the fingerprint still counts as noise, in dB |
| Margin | 12 | how much more the check in step 4 trusts the fingerprint, in dB |

The price is paid by faint sounds. Mixed into camera noise, sounds no louder than the noise lose
about 2.5 dB (13 dB in the worst tenth of clips); clearly audible ones about 0.7 dB. On a camera
*without* this noise, a very faint sound (-60 dBFS) loses 4 dB, and 12 dB in the worst tenth.
If your camera is quiet, `40|0|0` in the stream recipe is gentler.

## Do other cameras have this noise?

The settings assume they do. This has been measured on two cameras only. Others have reported a hum
from the Welcome when turning up the volume in a quiet room, for example in this
[German HomeKit forum thread](https://forum.smartapfel.de/forum/thread/3048-netatmo-welcome-ger%C3%A4usche/)
(2019 and 2022, no cause or fix given). That is not proof it is the same noise on every unit.

## Limits

- DeepFilterNet was quieter in an empty room (near digital silence). This filter can leave a faint
  residue, the price of not deleting real sounds.
- A faint sound that never pauses, such as a steady tone quieter than the camera's noise, is cut
  as if it were noise.
- It removes the camera's noise only. A fan or an air conditioner is a real sound and stays.
- The fingerprint comes from two NSC01 cameras. They differed from each other by 3 to 4 dB per
  frequency, so a noisier unit keeps the excess.
- The camera sends nothing above 8 kHz, so the filter works at 16 kHz and adds 32 ms of delay.
- **Original** audio is always one click away.

## Fingerprinting your own camera

Record a few minutes straight from the camera (48 kHz mono, mostly quiet), then:

```sh
scripts/make-noise-profile.py audio/noise_profile.h camera1.wav camera2.wav
scripts/build-camnoise.sh libcamnoise.so
```

The script needs numpy, scipy and soundfile. There is no in-app calibration yet.

## Which releases have it

The filter is in `0.1.25-preview` and later, these settings are in `0.1.27-preview`; the check in step 4 is in `0.1.26-preview`. Releases up to `0.1.24-preview` use DeepFilterNet. Existing setups move to the new filter by themselves the first time the new
version starts; streams you edited by hand are not touched.
