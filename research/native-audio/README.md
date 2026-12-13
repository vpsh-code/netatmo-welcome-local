# Audio experiments

Run `python3 research/native-audio/benchmark.py` with FFmpeg on PATH to
compare stereo filtering and the mono front end on distinct tones.
Run `python3 research/native-audio/ladspa_benchmark.py /path/to/trusted/libdeep_filter_ladspa.so 2`
on Linux to drive the stereo plugin directly without FFmpeg. Use only a
trusted build. This loads native code into the Python process.

On 2026-12-13 the trial C plugin took a median 0.70 ms per 10 ms block at
48 kHz on the workstation. All 200 calls finished within the block budget.
The first nonzero output was at 10.06 ms. The synthetic 997 Hz and 181 Hz
mixture was completely suppressed. Swapping the inputs swapped the output
RMS values as expected. This verifies channel routing on the fixture.
It does not measure speech quality, actual device latency or dropouts.

The deployed Netatmo sources provide mono. The current recipe filters in
mono then encodes two-channel Opus. A stereo source needs independent
channel preservation. This prototype excludes Opus, transport, gain,
limiters, high-pass and compression around the plugin.

In isolated containers on the relay host, three 12-second 445 Hz synthetic
trials per image used the full production filter, 48 kHz stereo libopus and
a null output. Median FFmpeg CPU time was 1.314 s on 0.1.24-preview and
1.343 s on trial C. Peak RSS medians were 15,992 and 16,472 KiB. No CPU
or memory improvement was established. Repeat with representative speech,
silence and transients before making performance claims.
