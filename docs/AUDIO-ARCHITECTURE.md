# Audio architecture: how Original, Ambient and Voice Focus are made

Three things can come out of a camera's microphone. Two of them are processed, by very different methods.

| | Original | **Ambient** | **Voice Focus** |
|---|---|---|---|
| Made by | the camera | **this project's own algorithm** (`audio/natural.c`, camera self-noise cancellation) | **[DeepFilterNet](https://github.com/Rikorose/DeepFilterNet)**, a neural network by Rikorose and others |
| Idea | nothing changes | remove only what the camera itself makes, keep the room | keep voices, turn down everything else |
| Needs to know | nothing | your camera (learns it, continuously) | voices (trained on speech, knows nothing of your camera) |
| Learns on your system | no | yes, a 5.7 KB fingerprint per camera | no, fixed model |
| Heavy parts | none | none: plain C, 64 KB | a neural network model and its runtime |
| Hear what is removed | not offered | the camera's own noise | everything that is not voice |

## From the camera to your ears

```mermaid
flowchart LR
    CAM["Camera<br/>(Netatmo Welcome)<br/>HomeKit, encrypted"] --> GO["go2rtc inside Welcome<br/>one stream per camera"]
    GO --> LOC["<b>Original</b><br/>_local"]
    GO --> AMB["<b>Ambient</b><br/>_natural<br/>(ffmpeg + natural.c)"]
    GO --> VF["<b>Voice Focus</b><br/>_enhanced<br/>(ffmpeg + DeepFilterNet)"]
    LOC --> OUT
    AMB --> OUT
    VF --> OUT
    OUT["Outputs<br/>RTSP, WebRTC, MSE, MP4 (AAC)"] --> GUI["Welcome page<br/>A/B compare, hear what is removed"]
    OUT --> FRI["Frigate / other recorders"]
    OUT --> APPLE["Apple Home (experimental)"]
```

Each version is its own stream, so you choose per use: for example Frigate records Voice Focus while the page lets
you listen to Ambient. Nothing is replaced, and turning Ambient on or off never touches the original stream.

## Voice Focus: a fixed neural network

```mermaid
flowchart LR
    A["Camera audio"] --> B["150 Hz high-pass"] --> C["+20 dB gain<br/>(and a hard limit)"] --> D["<b>DeepFilterNet</b><br/>neural network, fixed,<br/>decides per moment<br/>'is this voice?'"] --> E["-20 dB"] --> F["Voice Focus"]
    D -. "voice present?" .-> G["no voice: output is almost silent<br/>voice: it is passed on, boosted"]
```

DeepFilterNet was built to isolate speech. It was trained on voices mixed with noise, so it sorts sound into
"voice" and "not voice". The camera's whine disappears completely, but so do footsteps, alarms, rain and doors, and
speech comes in bursts because it opens and closes with each phrase. It has nothing in it that is about your camera.

## Ambient: a statistical fingerprint of the camera

```mermaid
flowchart TB
    subgraph LIVE["Live path: 16 ms delay, never waits"]
      direction LR
      IN["Camera audio"] --> STFT["Short-time Fourier transform<br/>256 points, hop 64"] --> CUT["Tone cuts at the camera's own whines"] --> W["Gentle Wiener gain per frequency<br/>(raised to the confidence)"] --> TH["Throb follower<br/>(the camera's 24 Hz pulsing)"] --> ISTFT["Inverse transform"] --> OUTA["Ambient"]
    end
    subgraph LEARN["Learner: a separate thread, keeps no audio"]
      direction LR
      RING["Copy of the audio<br/>(lock-free ring)"] --> GATE["Keep only quiet, steady<br/>10 s stretches.<br/>Reject speech, bangs, silence"] --> LONG["Three memories:<br/>fast 20 s, slow 12 h,<br/>historical 14 days<br/>(01:00 to 04:00 weighs more)"] --> FIND["Find tones and the<br/>modulation rate by themselves"]
    end
    IN -. "audio copy" .-> RING
    FIND --> FP[("Fingerprint<br/>5.7 KB per camera<br/>atomic, checksummed,<br/>previous copy kept")]
    FP -- "what to cut,<br/>how sure" --> CUT
    FP --> W
    FP --> TH
```

Ambient has no voice detector. It cuts only the part of the spectrum it has learned belongs to the camera, and it
cuts deeper as its confidence rises. A new camera starts nearly untouched and improves over hours and days. The
fingerprint is the only thing kept: no recording is ever stored by the learner.

## Where each piece lives

| Piece | File | Runs as |
|---|---|---|
| Ambient filter and learner | `audio/natural.c` | one LADSPA plugin loaded by the camera's ffmpeg inside Welcome |
| Voice Focus filter | DeepFilterNet's LADSPA plugin, wrapped for the "removed" sound by `audio/dfn_removed.h` | the same ffmpeg |
| Streams and switches | `src/main.rs` (`natural-enable`, `natural-disable`) | command line |
| Page: Original / Ambient / Voice Focus, A/B, learning panel | `ui/` (built into `src/ui2/`) | the Welcome page |
| Daily aggregate report | `scripts/natural/` | a systemd timer, optional |

More: [Ambient engine](AMBIENT-ENGINE.md) (design, footprint, rollback) and the
[validation record](AMBIENT-VALIDATION.md) (measured numbers and what it does not do).
