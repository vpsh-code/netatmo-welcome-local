# Frigate with DeepFilterNet

Use a controller built from this source and a runtime with the DeepFilterNet
plugin. An older image stays on its own defaults even if the scripts are
newer. The source change does not publish an image.

## Setup

1. Set the Frigate Docker gateway in `BRIDGE_IP`. Preserve existing settings
   in `.env`, including any pinned `NETATMO_IMAGE`.
2. Run `docker compose -f compose.yaml -f compose.frigate.yaml up -d`.
   The Frigate overlay keeps enhanced audio ready for each camera. This
   uses CPU while nobody is watching. Set `WELCOME_FRIGATE_PRELOAD=0` to
   disable automatic preloading. Saved per-camera preloads take precedence.
3. For an existing camera, run `./pair.sh --show`. Merge its entries into
   the existing `go2rtc.streams` and `cameras` sections. Keep any existing
   camera names, detection settings, audio roles and recording policies.
   On a desktop, use the Frigate panel and check the address from Frigate.
4. Validate the configuration with Frigate before restarting it. Check the
   actual recorder tracks after reconnecting and after a cold start.

For a setup without the Compose overlay, run
`netatmo-local preload-enhanced door` with the controller's data directory
and restart Welcome Local. Use `--off` to remove that saved preload.

## Why the two sources matter

The following example assumes a camera named `door`. Substitute the gateway
and port that Frigate uses to reach the bridge.

```yaml
go2rtc:
  streams:
    door:
      - "rtsp://BRIDGE_IP:18554/door_enhanced?video"
      - "ffmpeg:rtsp://BRIDGE_IP:18554/door_enhanced?audio=opus#audio=aac#audio=opus#raw=-max_interleave_delta 20000 -flush_packets 1 -muxdelay 0"

cameras:
  door:
    ffmpeg:
      output_args:
        record: preset-record-generic-audio-copy
      inputs:
        - path: rtsp://127.0.0.1:8554/door
          input_args: preset-rtsp-restream
          roles: [detect, record]
```

Frigate relays H.264 directly. Its audio worker takes DeepFilterNet's Opus
track and serves AAC and Opus. Both sources use the same enhanced stream
so a video-only reader cannot start the original feed without sound.
Keep one recorder input. Use audio copy only after verifying that it gets
AAC. The enhancement chain already sets the gain.

A combined conversion can hold video while waiting for audio. An unprepared
audio source can leave a recorder with video alone. Keep both safeguards
when updating. A healthy container alone cannot confirm either one.

## Checks after an update

- Check both AAC and Opus with live readers. Inspect a new recording for
  H.264 and AAC, and look for timestamp errors or capture restarts.
- Compare complete H.264 slices from the raw RTSP feed and the browser's
  MSE stream on the same host. Sample after startup and again several minutes
  later. Check frame gaps and decoding separately.
- A sub-second relay measurement excludes camera capture, delivery to the
  device and browser buffering. Check visible delay on the intended device.
