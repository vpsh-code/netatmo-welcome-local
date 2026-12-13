# Native Opus and DeepFilter prototype

This offline Linux prototype reads length-prefixed Opus packets, decodes stereo
at 48 kHz, downmixes to mono, runs the actual deep_filter_mono LADSPA plugin,
duplicates the result to stereo, and encodes new Opus packets. FFmpeg is not
loaded or executed by this path. The default Opus library is libopus.so.0;
paths can be overridden for isolated testing.

Build:

```sh
cc -std=c11 -O2 -Wall -Wextra -Werror research/opus-lab/opus-ladspa.c \
  -ldl -lm -o /tmp/opus-ladspa
```

Run a deterministic one-second synthetic Opus source through the full path:

```sh
/tmp/opus-ladspa --plugin /path/to/libdeep_filter_ladspa.so \
  --opus /path/to/libopus.so.0 --synthetic 1 --output /tmp/filtered.opus-packets
```

Process a packet fixture using the same output path:

```sh
/tmp/opus-ladspa --plugin /path/to/libdeep_filter_ladspa.so \
  --opus /path/to/libopus.so.0 --input /path/to/input.opus-packets \
  --output /tmp/filtered.opus-packets
```

Packet files are a sequence of unsigned 16-bit big-endian byte lengths followed
by raw Opus packets. The decoder requests two channels at 48 kHz. Input packets must
decode to multiples of 20 ms. Output packets are stereo Opus using the
restricted-low-delay application setting. They contain duplicated mono audio.

The LADSPA mono descriptor is validated by label and port count; controls match
the current src/main.rs values. Processing uses 480-sample plugin blocks. It
includes a 150 Hz two-pole high-pass, 20 dB gain, two look-ahead limiters and an RMS compressor
around DeepFilterNet. This is not a sample-accurate port of FFmpeg's
look-ahead limiter or compressor, and it does not carry timestamps, video, or
transport. It is an offline integration prototype, not a relay-ready pipeline.

## Local verification

The prototype was compiled with GCC 16 using -Wall -Wextra -Werror, then ran
the synthetic one-second path. It reported 50 output packets and 48,000
samples. An independent libopus decoder read all 50 packets as 960-frame
packets with finite samples. A one-byte truncated input header returned exit
status 2 with a clear error.

With the original plugin, LeakSanitizer reported 152 bytes retained by
the LADSPA descriptor after unload. After the [descriptor lifetime
fix](../inference-lab/README.md) a disposable Linux build of the C host with
AddressSanitizer and UndefinedBehaviorSanitizer ran three seconds of audio
without a diagnostic. The Rust plugin itself was built in release mode.

The synthetic speech check returned 228 packets, 218,880 samples per channel
and 0.97232 aligned correlation with the production filter. The reference
peak was 0.322 and the native peak was 0.279. Keep this prototype isolated
until level, timing and perceptual differences are resolved. It downmixes
input and must not replace an independent stereo path.
