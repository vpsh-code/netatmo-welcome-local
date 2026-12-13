# Linux media regression suite

Run from the repository root with a local compact image and a patched go2rtc
source tree matching the pinned Go modules. The media tests use Docker with
networking disabled, a synthetic OpenH264 and Opus fixture, and a loopback
Pion receiver. They need a host FFmpeg with libopenh264, FFprobe, Python 3.10+,
Go with modules cached, Rust with locked dependencies cached, and Docker.

```sh
research/acceptance/regress.sh "$IMAGE" "$GO2RTC_SRC"
```

The runner exercises the locked controller tests including QR and Apple
setup, Bluetooth and Wi-Fi, relay recovery, installer and updater dry runs,
and rejection of empty monitoring-light input. It never writes to a camera.

The combined fixture sends both tracks through the enhancement worker.
The split fixture supplies raw video independently and requests only audio
from the worker. Both fixtures must deliver H.264 and two-channel 48 kHz
Opus over RTSP. The check compares decoded picture hashes in order, rejects
audio silence and large timestamp gaps, then connects a WebRTC receiver
and checks for sequence discontinuities. The receiver uses synthetic
loopback candidates only. Production listeners remain unchanged.

On the deployed build both modes produced 192 consecutive matching 1080p pictures and 400 Opus
packets in eight seconds. WebRTC received both tracks with no detected
sequence discontinuity. Tests cover transport and decoded RTSP pictures.
They cannot establish rendered latency, lip sync, physical controls or
end-device playback.

## Synthetic speech comparison

Build the [native audio prototype](../opus-lab/README.md) and supply a
trusted compact root filesystem, the matching compact FFmpeg binary and
the prototype. This check also requires NumPy and espeak-ng.

```sh
python3 research/acceptance/speech.py "$ROOTFS" "$FFMPEG" "$NATIVE"
```

The reference and candidate use the same encoded speech packets. The
script reports RMS, peak and correlation after compensating for sample
offset. Container priming can affect that offset. This comparison is
diagnostic. It does not certify subjective quality or actual stream delay.
