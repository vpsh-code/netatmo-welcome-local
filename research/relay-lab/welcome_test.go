package h264

import (
	"bytes"
	"github.com/AlexxIT/go2rtc/pkg/core"
	"github.com/pion/rtp"
	"testing"
)

// A downstream queue can still hold the previous access unit.
func TestWelcomeRetainedFrame(t *testing.T) {
	var saved [][]byte
	recv := RTPDepay(&core.Codec{}, func(p *rtp.Packet) { saved = append(saved, p.Payload) })
	send := func(value byte) {
		recv(&rtp.Packet{Payload: []byte{0x61, value}})
		recv(&rtp.Packet{Header: rtp.Header{Marker: true}, Payload: []byte{0x61, value}})
	}
	send(1)
	if len(saved) != 1 {
		t.Fatal("missing initial frame")
	}
	first := bytes.Clone(saved[0])
	send(2)
	if len(saved) != 2 || !bytes.Equal(saved[0], first) || bytes.Equal(saved[0], saved[1]) {
		t.Fatal("later access unit overwrote queued frame")
	}
}

var welcomeSink core.HandlerFunc

func BenchmarkWelcomeSetup(b *testing.B) {
	b.ReportAllocs()
	for b.Loop() {
		welcomeSink = RTPDepay(&core.Codec{}, func(*rtp.Packet) {})
	}
}

func BenchmarkWelcomeVideo(b *testing.B) {
	count := 0
	recv := RTPDepay(&core.Codec{}, func(*rtp.Packet) { count++ })
	p := &rtp.Packet{Header: rtp.Header{Marker: true}, Payload: make([]byte, 1200)}
	p.Payload[0] = 0x61
	b.ReportAllocs()
	for b.Loop() {
		recv(p)
	}
	if count != b.N {
		b.Fatal(count)
	}
}

func TestWelcomeFragmentParity(t *testing.T) {
	for _, n := range []int{2, 3, 7, 30, 125} {
		var got [][]byte
		recv := RTPDepay(&core.Codec{}, func(p *rtp.Packet) { got = append(got, p.Payload) })
		for frame := 0; frame < 3; frame++ {
			want := []byte{0x61}
			for i := 0; i < n; i++ {
				data := bytes.Repeat([]byte{byte(frame + i)}, 1+(i*113)%1198)
				want = append(want, data...)
				header := byte(1)
				if i == 0 {
					header |= 0x80
				}
				if i == n-1 {
					header |= 0x40
				}
				p := &rtp.Packet{Header: rtp.Header{SequenceNumber: uint16(65534 + frame*n + i), Marker: i == n-1}, Payload: append([]byte{0x7c, header}, data...)}
				recv(p)
				clear(p.Payload)
			}
			if len(got) != frame+1 || !bytes.Equal(got[frame], JoinNALU(want)) {
				t.Fatalf("bad frame %d, %d fragments", frame, n)
			}
		}
	}
}

func BenchmarkWelcomeFragmented(b *testing.B) {
	count := 0
	recv := RTPDepay(&core.Codec{}, func(p *rtp.Packet) {
		if len(p.Payload) != 5+12*1198 {
			b.Fatal("length")
		}
		count++
	})
	p := &rtp.Packet{Payload: make([]byte, 1200)}
	p.Payload[0] = 0x7c
	b.ReportAllocs()
	for b.Loop() {
		for i := 0; i < 12; i++ {
			p.SequenceNumber++
			p.Marker = i == 11
			p.Payload[1] = 1
			if i == 0 {
				p.Payload[1] |= 0x80
			}
			if i == 11 {
				p.Payload[1] |= 0x40
			}
			recv(p)
		}
	}
	if count != b.N {
		b.Fatal(count)
	}
}
