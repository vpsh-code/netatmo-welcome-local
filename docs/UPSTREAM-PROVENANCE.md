# Upstream Provenance

The DeepFilterNet entries below are part of the app again (the enhanced-audio plugin) and are used by the experiments under `research/`.

The exact upstream revisions are stored in:

- patches/go2rtc/upstream.commit
- patches/deepfilternet/upstream.commit

Apply the corresponding welcome-local.patch to each
clean checkout at its recorded revision.

The DeepFilterNet patch includes the tract-linalg
override source. A separate archived copy is retained
temporarily for provenance and recovery.

Experimental FFmpeg and OCI recipes are under build/.

Verify recorded patch and recipe hashes using:

    sha256sum -c upstream-artifacts.sha256

Complete clean-source reproduction remains an acceptance
requirement. Existing binary and release metadata must
not be treated as current merely because patches exist.

## macOS enhanced-audio inputs
- libopus 1.5.2, sha256 65c1d2f78b9f2fb20082c38cbe47c951ad5839345876e46941612ee87f9a7ce1 (static, BSD).
- ladspa.h from LADSPA SDK 1.17 (Debian orig tarball), sha256 d9d596171d93f9c226fcdb7e27c6f917422ac487efe2c05e0a18094df4268061 (header only, LGPL).
- Model weights `vendor-src/compact-audio/weights/*.bin`: derived from DeepFilterNet3 (MIT/Apache-2.0), hashes in `model.sha256`.
