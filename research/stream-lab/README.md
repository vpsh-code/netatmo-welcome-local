# Stream relay prototype

Run `research/stream-lab/run-offline.sh /path/to/disposable/go2rtc-checkout`.
The runner creates a private temporary module and removes it after testing;
the supplied checkout must be a disposable local patched go2rtc tree. It
uses the real `pkg/core` Receiver/Sender graph and cached Go modules only.

The prototype forwards video RTP through a direct Receiver-to-Sender edge and
routes audio through a separate transform callback before egress. Synthetic
packets check byte-identical video payload/header/timestamps, audio branch
isolation and timing preservation, and sender cleanup. The synthetic audio
transform is only a seam test: it is not the product enhancement implementation
and no physical camera, FFmpeg, encoder, or network transport is exercised.
