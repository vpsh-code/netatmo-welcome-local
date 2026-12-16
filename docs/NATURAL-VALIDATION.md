# Natural engine: validation record

Measured 2026-12-15 with `research/natural/validate.py` (training passes: 3, about 6 minutes of learning per
fold; clean speech file from the research archive; the environmental sounds are synthetic, see
`research/natural/fixtures.py`). The tables are aggregate numbers. No recording is stored in this repository.

How to read it:

- Leave-one-recording-out. For each camera, three 60 s recordings of that camera's own sound exist. The engine
  learns from two of them, is closed, and a new instance (a restart) loads the saved fingerprint and
  processes speech mixed into the third. It never receives the held-out recording separately.
- "orig" is the mixture unprocessed, "natural" is the engine, "dfn" is the production DeepFilterNet chain
  from the 0.1.30 image (150 Hz high-pass, +20 dB, limiter, DeepFilterNet, compressor), aligned by
  cross-correlation. Correlation and SI-SDR are against the clean speech. They reward a faithful linear
  waveform, which DeepFilterNet's compressor and 150 Hz high-pass are not trying to be.
- "alone" runs a component through the learned filter with learning frozen and no camera noise: it shows
  what the filter does to that sound. "mixed" adds the held-out camera noise.
- SNR is signal over camera noise, full band. Noise is the camera's own sound, which also contains the real
  room sounds of that recording. Estimates of suppression are not ground-truth accuracy.

## Summary (mean of 3 folds, full band, SI-SDR dB)

| SNR | entrance orig | entrance natural | living room orig | living room natural |
|---|---|---|---|---|
| +20 | 20.0 | 21.0 | 20.0 | 21.1 |
| +10 | 10.0 | 14.7 | 10.0 | 15.1 |
| 0 | 0.0 | 5.9 | 0.0 | 6.9 |
| -5 | -5.0 | 0.6 | -5.0 | 1.9 |

Above 40 Hz at +20 dB Natural is 2.6 dB (entrance) and 1.5 dB (living room) below the unprocessed mixture
(25.9 -> 23.3, 23.7 -> 22.2): the cost of the 12 Hz high-pass's phase shift and of the Wiener gain, at a
level where the camera noise hardly matters. It fails the "normal speech correlation of at least 0.999" target
on the >40 Hz band (0.9977 and 0.9970).

## Full tables


## entrance, held-out recording 0: trained on the other two; confidence 0.64, samples used 2,982,912, tones [1818, 5570, 6404], modulation 24.0 Hz

## entrance, held-out recording 1: trained on the other two; confidence 0.47, samples used 1,994,624, tones [1815, 5587, 6404], modulation 24.0 Hz

## entrance, held-out recording 2: trained on the other two; confidence 0.47, samples used 1,990,784, tones [1822, 5561, 6404], modulation 24.0 Hz

### entrance: speech at several SNRs (Pearson correlation and SI-SDR in dB, per held-out fold)

| camera | held | SNR dB | band | orig r | orig SI-SDR | natural r | natural SI-SDR | dfn r | dfn SI-SDR |
|---|---|---|---|---|---|---|---|---|---|
| entrance | 0 | +20 | full | 0.9950 | 20.0 | 0.9958 | 20.7 | 0.7191 | 0.3 |
| entrance | 0 | +20 | >40 Hz | 0.9989 | 26.5 | 0.9977 | 23.3 | 0.7194 | 0.3 |
| entrance | 0 | +10 | full | 0.9534 | 10.0 | 0.9803 | 13.9 | 0.7692 | 1.6 |
| entrance | 0 | +10 | >40 Hz | 0.9890 | 16.5 | 0.9931 | 18.6 | 0.7695 | 1.6 |
| entrance | 0 | +0 | full | 0.7065 | -0.0 | 0.8706 | 5.0 | 0.7699 | 1.6 |
| entrance | 0 | +0 | >40 Hz | 0.9039 | 6.5 | 0.9683 | 11.8 | 0.7702 | 1.6 |
| entrance | 0 | -5 | full | 0.4891 | -5.0 | 0.7061 | -0.0 | 0.7803 | 1.9 |
| entrance | 0 | -5 | >40 Hz | 0.7647 | 1.5 | 0.9291 | 8.0 | 0.7806 | 1.9 |
| entrance | 1 | +20 | full | 0.9950 | 20.0 | 0.9962 | 21.1 | 0.7204 | 0.3 |
| entrance | 1 | +20 | >40 Hz | 0.9986 | 25.6 | 0.9976 | 23.2 | 0.7207 | 0.3 |
| entrance | 1 | +10 | full | 0.9535 | 10.0 | 0.9849 | 15.1 | 0.7604 | 1.4 |
| entrance | 1 | +10 | >40 Hz | 0.9865 | 15.6 | 0.9919 | 17.8 | 0.7607 | 1.4 |
| entrance | 1 | +0 | full | 0.7070 | -0.0 | 0.9079 | 6.7 | 0.7631 | 1.4 |
| entrance | 1 | +0 | >40 Hz | 0.8852 | 5.6 | 0.9561 | 10.3 | 0.7634 | 1.5 |
| entrance | 1 | -5 | full | 0.4899 | -5.0 | 0.7540 | 1.2 | 0.7727 | 1.7 |
| entrance | 1 | -5 | >40 Hz | 0.7305 | 0.6 | 0.8939 | 6.0 | 0.7730 | 1.7 |
| entrance | 2 | +20 | full | 0.9950 | 20.0 | 0.9962 | 21.2 | 0.7208 | 0.3 |
| entrance | 2 | +20 | >40 Hz | 0.9986 | 25.7 | 0.9977 | 23.3 | 0.7211 | 0.3 |
| entrance | 2 | +10 | full | 0.9535 | 10.0 | 0.9845 | 15.0 | 0.7613 | 1.4 |
| entrance | 2 | +10 | >40 Hz | 0.9867 | 15.7 | 0.9923 | 18.1 | 0.7616 | 1.4 |
| entrance | 2 | +0 | full | 0.7073 | 0.0 | 0.8962 | 6.1 | 0.7626 | 1.4 |
| entrance | 2 | +0 | >40 Hz | 0.8872 | 5.7 | 0.9610 | 10.8 | 0.7629 | 1.4 |
| entrance | 2 | -5 | full | 0.4906 | -5.0 | 0.7340 | 0.7 | 0.7722 | 1.7 |
| entrance | 2 | -5 | >40 Hz | 0.7342 | 0.7 | 0.9059 | 6.6 | 0.7725 | 1.7 |

### entrance: each environmental sound through the learned filter (held-out recording 2); alone = learning frozen, no camera noise; mixed = with the held-out camera noise

| camera | sound | SNR dB | alone r | alone gain dB | worst band dB | peak dB | mixed r | mixed gain dB | dfn mixed r | dfn SI-SDR |
|---|---|---|---|---|---|---|---|---|---|---|
| entrance | cricket (4.6 kHz) | +10 | 0.9991 | -0.11 | -0.10 | +0.15 | 0.9903 | -0.09 | 0.0237 | -32.5 |
| entrance | cricket (4.6 kHz) | +0 | 0.9984 | -0.16 | -0.16 | -0.00 | 0.9269 | -0.14 | 0.0087 | -41.2 |
| entrance | alarm | +10 | 0.9996 | -0.06 | -0.14 | +0.00 | 0.9939 | -0.06 | 0.0000 | -120.0 |
| entrance | alarm | +0 | 0.9994 | -0.79 | -0.80 | -0.16 | 0.9477 | -0.56 | 0.0094 | -40.5 |
| entrance | rain | +10 | 0.9968 | -0.33 | -0.39 | -0.69 | 0.9880 | -0.30 | 0.0000 | -120.0 |
| entrance | rain | +0 | 0.9822 | -1.41 | -1.48 | -1.32 | 0.8927 | -1.44 | -0.0000 | -95.2 |
| entrance | footsteps | +10 | 0.9715 | -1.07 | -4.92 | -2.88 | 0.9606 | -0.94 | 0.0001 | -78.4 |
| entrance | footsteps | +0 | 0.9652 | -1.91 | -8.02 | -4.46 | 0.8576 | -1.56 | -0.0008 | -61.7 |
| entrance | refrigerator | +10 | 0.9614 | -0.69 | -0.74 | -0.57 | 0.9332 | -0.88 | 0.0023 | -52.9 |
| entrance | refrigerator | +0 | 0.9516 | -9.68 | -13.12 | -7.69 | 0.6971 | -5.84 | -0.0004 | -67.3 |
| entrance | ventilation | +10 | 0.9925 | -0.44 | -5.87 | -0.57 | 0.9826 | -0.42 | 0.0172 | -35.3 |
| entrance | ventilation | +0 | 0.9495 | -2.40 | -17.13 | -2.65 | 0.8868 | -2.08 | 0.0014 | -56.9 |
| entrance | whisper | +10 | 0.9989 | -0.11 | -0.50 | -0.01 | 0.9934 | -0.10 | 0.0017 | -55.2 |
| entrance | whisper | +0 | 0.9899 | -0.66 | -1.75 | -0.16 | 0.9302 | -0.59 | 0.0005 | -65.6 |

### entrance: all sounds at once plus speech, 5 dB above the camera noise

| camera | chain | r | SI-SDR dB | SNR dB |
|---|---|---|---|---|
| entrance | original | 0.8720 | 5.0 | 5.0 |
| entrance | natural | 0.9162 | 7.2 | 7.9 |
| entrance | deepfilternet | 0.0553 | -25.1 | -0.1 |

### entrance: camera noise alone, quiet-moment (20th percentile) reduction in dB per band, bands 0-40, 40-125, 125-250, 250-500, 500-1000, 1000-2000, 2000-3500, 3500-5500, 5500-8000

| camera | 0-40 | 40-125 | 125-250 | 250-500 | 500-1000 | 1000-2000 | 2000-3500 | 3500-5500 | 5500-8000 |
|---|---|---|---|---|---|---|---|---|---|
| entrance | 19.5 | 17.0 | 18.8 | 19.6 | 17.1 | 18.0 | 16.6 | 13.4 | 14.5 |

## living_room, held-out recording 0: trained on the other two; confidence 0.64, samples used 3,336,704, tones [1745], modulation 24.0 Hz

## living_room, held-out recording 1: trained on the other two; confidence 0.64, samples used 3,228,160, tones [1746], modulation 24.0 Hz

## living_room, held-out recording 2: trained on the other two; confidence 0.64, samples used 3,315,840, tones [1712, 1766], modulation 24.0 Hz

### living_room: speech at several SNRs (Pearson correlation and SI-SDR in dB, per held-out fold)

| camera | held | SNR dB | band | orig r | orig SI-SDR | natural r | natural SI-SDR | dfn r | dfn SI-SDR |
|---|---|---|---|---|---|---|---|---|---|
| living_room | 0 | +20 | full | 0.9950 | 20.0 | 0.9959 | 20.9 | 0.7343 | 0.7 |
| living_room | 0 | +20 | >40 Hz | 0.9979 | 23.8 | 0.9971 | 22.3 | 0.7345 | 0.7 |
| living_room | 0 | +10 | full | 0.9534 | 10.0 | 0.9817 | 14.3 | 0.7622 | 1.4 |
| living_room | 0 | +10 | >40 Hz | 0.9797 | 13.8 | 0.9886 | 16.3 | 0.7625 | 1.4 |
| living_room | 0 | +0 | full | 0.7069 | -0.0 | 0.8852 | 5.6 | 0.7694 | 1.6 |
| living_room | 0 | +0 | >40 Hz | 0.8393 | 3.8 | 0.9332 | 8.3 | 0.7697 | 1.6 |
| living_room | 0 | -5 | full | 0.4898 | -5.0 | 0.7347 | 0.7 | 0.7774 | 1.8 |
| living_room | 0 | -5 | >40 Hz | 0.6556 | -1.2 | 0.8335 | 3.6 | 0.7777 | 1.8 |
| living_room | 1 | +20 | full | 0.9950 | 20.0 | 0.9963 | 21.2 | 0.7428 | 0.9 |
| living_room | 1 | +20 | >40 Hz | 0.9974 | 22.8 | 0.9969 | 22.0 | 0.7431 | 0.9 |
| living_room | 1 | +10 | full | 0.9535 | 10.0 | 0.9864 | 15.6 | 0.7544 | 1.2 |
| living_room | 1 | +10 | >40 Hz | 0.9747 | 12.8 | 0.9880 | 16.1 | 0.7547 | 1.2 |
| living_room | 1 | +0 | full | 0.7070 | -0.0 | 0.9293 | 8.0 | 0.7760 | 1.8 |
| living_room | 1 | +0 | >40 Hz | 0.8097 | 2.8 | 0.9407 | 8.9 | 0.7763 | 1.8 |
| living_room | 1 | -5 | full | 0.4900 | -5.0 | 0.8214 | 3.2 | 0.7871 | 2.1 |
| living_room | 1 | -5 | >40 Hz | 0.6128 | -2.2 | 0.8605 | 4.6 | 0.7874 | 2.1 |
| living_room | 2 | +20 | full | 0.9950 | 20.0 | 0.9962 | 21.1 | 0.7318 | 0.6 |
| living_room | 2 | +20 | >40 Hz | 0.9983 | 24.6 | 0.9970 | 22.2 | 0.7321 | 0.6 |
| living_room | 2 | +10 | full | 0.9534 | 10.0 | 0.9858 | 15.4 | 0.7586 | 1.3 |
| living_room | 2 | +10 | >40 Hz | 0.9829 | 14.6 | 0.9902 | 17.0 | 0.7588 | 1.3 |
| living_room | 2 | +0 | full | 0.7064 | -0.0 | 0.9158 | 7.2 | 0.7712 | 1.7 |
| living_room | 2 | +0 | >40 Hz | 0.8603 | 4.5 | 0.9496 | 9.6 | 0.7715 | 1.7 |
| living_room | 2 | -5 | full | 0.4889 | -5.0 | 0.7796 | 1.9 | 0.7808 | 1.9 |
| living_room | 2 | -5 | >40 Hz | 0.6879 | -0.5 | 0.8749 | 5.1 | 0.7811 | 1.9 |

### living_room: each environmental sound through the learned filter (held-out recording 2); alone = learning frozen, no camera noise; mixed = with the held-out camera noise

| camera | sound | SNR dB | alone r | alone gain dB | worst band dB | peak dB | mixed r | mixed gain dB | dfn mixed r | dfn SI-SDR |
|---|---|---|---|---|---|---|---|---|---|---|
| living_room | cricket (4.6 kHz) | +10 | 0.9989 | -0.13 | -0.12 | +0.07 | 0.9935 | -0.12 | 0.0027 | -51.3 |
| living_room | cricket (4.6 kHz) | +0 | 0.9977 | -0.28 | -0.28 | -0.14 | 0.9476 | -0.26 | 0.0008 | -61.8 |
| living_room | alarm | +10 | 0.9996 | -0.07 | -0.19 | +0.01 | 0.9944 | -0.08 | 0.0024 | -52.5 |
| living_room | alarm | +0 | 0.9992 | -0.89 | -0.98 | -0.24 | 0.9471 | -0.69 | 0.0041 | -47.8 |
| living_room | rain | +10 | 0.9977 | -0.37 | -0.54 | -0.68 | 0.9875 | -0.34 | 0.0024 | -52.6 |
| living_room | rain | +0 | 0.9788 | -1.95 | -2.37 | -1.51 | 0.8863 | -1.98 | 0.0004 | -67.8 |
| living_room | footsteps | +10 | 0.9710 | -1.10 | -4.96 | -2.92 | 0.9631 | -1.06 | 0.0394 | -28.1 |
| living_room | footsteps | +0 | 0.9630 | -2.09 | -8.34 | -4.60 | 0.8842 | -1.96 | 0.0294 | -30.7 |
| living_room | refrigerator | +10 | 0.9611 | -0.76 | -1.02 | -0.71 | 0.9368 | -0.94 | 0.0311 | -30.1 |
| living_room | refrigerator | +0 | 0.9504 | -8.76 | -15.42 | -7.77 | 0.7140 | -6.13 | 0.0298 | -30.5 |
| living_room | ventilation | +10 | 0.9915 | -0.52 | -5.83 | -0.43 | 0.9809 | -0.49 | 0.0211 | -33.5 |
| living_room | ventilation | +0 | 0.9375 | -2.81 | -18.13 | -2.91 | 0.8666 | -2.44 | 0.0034 | -49.4 |
| living_room | whisper | +10 | 0.9991 | -0.11 | -0.31 | -0.02 | 0.9928 | -0.11 | 0.0094 | -40.6 |
| living_room | whisper | +0 | 0.9887 | -0.78 | -1.50 | -0.20 | 0.9331 | -0.69 | 0.0000 | -95.7 |

### living_room: all sounds at once plus speech, 5 dB above the camera noise

| camera | chain | r | SI-SDR dB | SNR dB |
|---|---|---|---|---|
| living_room | original | 0.8713 | 5.0 | 5.0 |
| living_room | natural | 0.9128 | 7.0 | 7.7 |
| living_room | deepfilternet | 0.0752 | -22.5 | -0.0 |

### living_room: camera noise alone, quiet-moment (20th percentile) reduction in dB per band, bands 0-40, 40-125, 125-250, 250-500, 500-1000, 1000-2000, 2000-3500, 3500-5500, 5500-8000

| camera | 0-40 | 40-125 | 125-250 | 250-500 | 500-1000 | 1000-2000 | 2000-3500 | 3500-5500 | 5500-8000 |
|---|---|---|---|---|---|---|---|---|---|
| living_room | 22.2 | 18.6 | 19.4 | 19.6 | 17.7 | 19.0 | 17.0 | 14.9 | 14.9 |

## Tuning run, 2026-12-16 (entrance, held-out recording 2, 3 training passes)

The tables above use the first defaults (cut limit 20 dB, noise estimate x1.0, tone cut 0.8 per dB of excess,
at most 12 dB, Q 60). After listening, the live Entrance output still held a 5.5 kHz whine and a 1 to 5 kHz hiss
cut by only 8 to 11 dB. Variants, with `natural_test_tune`:

| Variant | quiet cut dB 1-2k / 2-3.5k / 3.5-5k / 5-6k / 6-8k | SI-SDR full +20 / +10 / 0 dB | sounds alone at +10 (cricket, alarm, whisper, footsteps) |
|---|---|---|---|
| A first defaults | 11.4 / 9.4 / 7.7 / 7.2 / 8.6 | 20.9 / 13.8 / 5.5 | -0.11, -0.06, -0.09, -0.87 |
| B cap 30, tone 1.5/24/Q25 | 18.5 / 13.1 / 10.8 / 9.2 / 6.8 | 19.9 / 14.4 / 5.3 | -0.14, -0.11, -0.26, -0.93 |
| **C B + noise x1.5 (now live)** | 24.3 / 17.7 / 14.8 / 12.8 / 9.4 | 20.0 / 14.4 / 7.3 | -0.15, -0.14, -0.30, -0.97 |
| D B + noise x2.0 | 26.2 / 18.8 / 15.9 / 14.8 / 15.8 | 20.0 / 15.3 / 7.3 | -0.16, -0.16, -0.35, -1.01 |

C costs about 1 dB of SI-SDR above 40 Hz at +20 dB (23.2 to 21.4). D cuts more and gives up another 0.4 dB there.
Only the Entrance recording was used for this comparison.

### Second tuning run, 2026-12-16: the tone cut must stay gentle in the speech range

On the Living Room the deeper, wider tone cut lowered loud-speech SI-SDR from 21.1 to 17.4 dB, because its tone
is at 1.7 kHz, inside the voice. Turning the tone cuts off returned it to 19.8 dB. Cuts below 3.5 kHz now keep the
original gentle shape (up to 12 dB, Q 60); the deep, wide cut applies above it, where the whines are. Live default:
noise estimate x2.0 with that split. Held-out recording 2, 3 training passes:

| Camera | quiet cut dB 1-2k / 2-3.5k / 3.5-5k / 5-6k / 6-8k | SI-SDR full +20 / +10 / 0 dB (first defaults: Entrance 20.9 / 13.8 / 5.5, Living Room 21.1 / 15.6 / 7.4) | above 40 Hz at +20 dB (first defaults) |
|---|---|---|---|
| Entrance | 23.4 / 19.8 / 16.7 / 14.0 / 10.8 | 21.3 / 15.0 / 7.9 | 22.9 (23.2) |
| Living Room | 28.5 / 23.1 / 23.1 / 15.5 / 12.4 | 20.9 / 15.7 / 8.2 | 21.6 (22.1) |

So loud speech above 40 Hz costs 0.3 to 0.5 dB, and quiet-room speech improves. Not run on the Living Room's other
recordings or on the environmental fixtures beyond cricket, alarm, whisper and footsteps (within 1.1 dB).

## Voice Focus removed sound, 2026-12-16

`dfn_removed_mono` (in `audio/dfn_removed.h`) loads the DeepFilterNet plugin and subtracts its output from the
camera sound. The image's FFmpeg has no filter for that. The alignment delay was found by scanning: 958 to 959
samples at 48 kHz leaves 13.5% of the energy of the loudest 10% of a speech clip in the difference, 940 or 980
leave 82% and 184%. With the plugin's own DeepFilterNet output against the FFmpeg chain's, correlation is 0.995 at
that delay. In a quiet room the live Voice Focus stream sits at the floor (median -120 dBFS) and its removed stream
is about the original (-48 against -45 dBFS).

### Throb canceller, 2026-12-16

Absolute power of the 24 Hz line in the 3 to 7.5 kHz envelope, output against original, held-out recording 2:

| Camera | without | with, tracking 3 s | with, tracking 6 s (live) |
|---|---|---|---|
| Entrance | -10.4 dB | -14.4 dB | -15.7 dB |
| Living Room | -14.2 dB | -19.6 dB | -19.8 dB |

Speech SI-SDR changed by 0.2 dB or less. Live, 45 s of each camera's original and Natural stream at the same time:
the 24 Hz line is 20.9 dB (Entrance) and 20.2 dB (Living Room) below the original, the 3 to 7.5 kHz hiss 21.1 and
18.3 dB below, 1 to 3 kHz 16.8 and 16.3 dB below. One 45 s sample each; the room was not silent.
