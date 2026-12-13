// Package streamlab prototypes a low-latency split for a shared camera source:
// raw video RTP goes directly to an egress sender; audio goes through an
// explicitly supplied enhancement function before its own egress sender.
package streamlab

import "github.com/AlexxIT/go2rtc/pkg/core"

type EnhanceAudio func(*core.Packet) *core.Packet

type Relay struct {
	VideoOut       *core.Sender
	AudioOut       *core.Sender
	AudioTransform *core.Receiver
}

// New connects independent go2rtc source receivers to two egress senders.
// The video edge has no transform. Audio transforms are isolated to the audio
// branch. Caller owns the source receivers and should close them after Close.
func New(videoIn, audioIn *core.Receiver, videoOut, audioOut *core.Sender, enhance EnhanceAudio) *Relay {
	videoOut.WithParent(videoIn)
	videoOut.Start()
	audioTransform := core.NewReceiver(audioIn.Media, audioIn.Codec)
	audioTransform.Input = func(packet *core.Packet) {
		if enhance != nil {
			packet = enhance(packet)
		}
		if packet != nil {
			audioOut.Input(packet)
		}
	}
	audioTransform.Node.WithParent(&audioIn.Node)
	audioOut.WithParent(audioTransform)
	audioOut.Start()
	return &Relay{VideoOut: videoOut, AudioOut: audioOut, AudioTransform: audioTransform}
}

// Close disconnects the outputs and drains queued packets.
func (r *Relay) Close() {
	r.VideoOut.Close()
	r.AudioOut.Close()
	r.VideoOut.Wait()
	r.AudioOut.Wait()
}
