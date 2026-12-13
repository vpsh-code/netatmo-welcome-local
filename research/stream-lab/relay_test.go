package streamlab

import (
	"bytes"
	"testing"
	"time"

	"github.com/AlexxIT/go2rtc/pkg/core"
	"github.com/pion/rtp"
)

func receive(t *testing.T, ch <-chan *core.Packet) *core.Packet {
	t.Helper()
	select {
	case p := <-ch:
		return p
	case <-time.After(time.Second):
		t.Fatal("timed out waiting for RTP packet")
		return nil
	}
}

func TestRawVideoAndSeparateEnhancedAudio(t *testing.T) {
	videoCodec := &core.Codec{Name: core.CodecH264, ClockRate: 90000, PayloadType: 96}
	audioCodec := &core.Codec{Name: core.CodecOpus, ClockRate: 48000, Channels: 2, PayloadType: 111}
	videoIn := core.NewReceiver(&core.Media{Kind: core.KindVideo, Direction: core.DirectionRecvonly}, videoCodec)
	audioIn := core.NewReceiver(&core.Media{Kind: core.KindAudio, Direction: core.DirectionRecvonly}, audioCodec)
	videoOut := core.NewSender(&core.Media{Kind: core.KindVideo, Direction: core.DirectionSendonly}, videoCodec)
	audioOut := core.NewSender(&core.Media{Kind: core.KindAudio, Direction: core.DirectionSendonly}, audioCodec)
	videoPackets, audioPackets := make(chan *core.Packet, 4), make(chan *core.Packet, 4)
	videoOut.Handler = func(p *core.Packet) { videoPackets <- p }
	audioOut.Handler = func(p *core.Packet) { audioPackets <- p }
	enhanceCalls := 0
	New(videoIn, audioIn, videoOut, audioOut, func(in *core.Packet) *core.Packet {
		enhanceCalls++
		out := *in
		out.Payload = append([]byte(nil), in.Payload...)
		out.Payload[0] ^= 0x01 // synthetic transform; preserves RTP timing/header
		return &out
	})
	t.Cleanup(func() { videoIn.Close(); audioIn.Close() })
	t.Cleanup(func() { videoOut.Close(); audioOut.Close(); videoOut.Wait(); audioOut.Wait() })

	video := &rtp.Packet{Header: rtp.Header{Version: 2, PayloadType: 96, SequenceNumber: 65530, Timestamp: 0xfffffff0, SSRC: 9, Marker: true}, Payload: []byte{0x65, 1, 2, 3}}
	audio := &rtp.Packet{Header: rtp.Header{Version: 2, PayloadType: 111, SequenceNumber: 8, Timestamp: 48000, SSRC: 10}, Payload: []byte{0xf8, 0x11, 0x22}}
	videoIn.Input(video)
	audioIn.Input(audio)
	gotV, gotA := receive(t, videoPackets), receive(t, audioPackets)
	if gotV != video || gotV.Timestamp != video.Timestamp || gotV.SequenceNumber != video.SequenceNumber || !bytes.Equal(gotV.Payload, video.Payload) {
		t.Fatalf("video RTP was not passed through unchanged: got=%+v", gotV)
	}
	if gotA.Timestamp != audio.Timestamp || gotA.SequenceNumber != audio.SequenceNumber || !bytes.Equal(gotA.Payload, []byte{0xf9, 0x11, 0x22}) {
		t.Fatalf("audio branch lost RTP timing or transform: got=%+v", gotA)
	}
	if !bytes.Equal(audio.Payload, []byte{0xf8, 0x11, 0x22}) || enhanceCalls != 1 {
		t.Fatal("audio transform mutated camera packet or wrong call count")
	}
}

func TestCloseDisconnectsRelay(t *testing.T) {
	c := &core.Codec{Name: core.CodecH264, ClockRate: 90000}
	in := core.NewReceiver(&core.Media{Kind: core.KindVideo, Direction: core.DirectionRecvonly}, c)
	out := core.NewSender(&core.Media{Kind: core.KindVideo, Direction: core.DirectionSendonly}, c)
	r := New(in, core.NewReceiver(&core.Media{}, &core.Codec{}), out,
		core.NewSender(&core.Media{}, &core.Codec{}), nil)
	r.Close()
	in.Input(&rtp.Packet{Payload: []byte{1}}) // must not panic or enqueue after close
	if out.State() != "closed" {
		t.Fatalf("sender state after close = %q", out.State())
	}
}
