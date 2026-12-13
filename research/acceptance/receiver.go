// Offline fixture receiver. No STUN servers or external signalling.
package main

import (
	"fmt"
	"io"
	"net/http"
	"strings"
	"sync/atomic"
	"time"

	"github.com/pion/webrtc/v4"
)

func check(err error) {
	if err != nil {
		panic(err)
	}
}
func main() {
	var se webrtc.SettingEngine
	se.SetIncludeLoopbackCandidate(true)
	se.SetNetworkTypes([]webrtc.NetworkType{webrtc.NetworkTypeUDP4})
	pc, err := webrtc.NewAPI(webrtc.WithSettingEngine(se)).NewPeerConnection(webrtc.Configuration{})
	check(err)
	defer pc.Close()
	for _, kind := range []webrtc.RTPCodecType{webrtc.RTPCodecTypeVideo, webrtc.RTPCodecTypeAudio} {
		_, err = pc.AddTransceiverFromKind(kind, webrtc.RTPTransceiverInit{Direction: webrtc.RTPTransceiverDirectionRecvonly})
		check(err)
	}
	var video, audio, loss atomic.Int64
	pc.OnTrack(func(track *webrtc.TrackRemote, _ *webrtc.RTPReceiver) {
		var previous uint16
		first := true
		for {
			p, _, e := track.ReadRTP()
			if e != nil {
				return
			}
			if !first && p.SequenceNumber != previous+1 {
				loss.Add(1)
			}
			previous = p.SequenceNumber
			first = false
			switch strings.ToLower(track.Codec().MimeType) {
			case "video/h264":
				if p.Marker {
					video.Add(1)
				}
			case "audio/opus":
				audio.Add(1)
			}
		}
	})
	offer, err := pc.CreateOffer(nil)
	check(err)
	done := webrtc.GatheringCompletePromise(pc)
	check(pc.SetLocalDescription(offer))
	<-done
	client := http.Client{Timeout: 12 * time.Second}
	res, err := client.Post("http://127.0.0.1:1984/api/webrtc?src=fixture_enhanced", "application/sdp", strings.NewReader(pc.LocalDescription().SDP))
	check(err)
	defer res.Body.Close()
	if res.StatusCode/100 != 2 {
		panic(res.Status)
	}
	sdp, err := io.ReadAll(io.LimitReader(res.Body, 65536))
	check(err)
	check(pc.SetRemoteDescription(webrtc.SessionDescription{Type: webrtc.SDPTypeAnswer, SDP: string(sdp)}))
	stop := time.Now().Add(10 * time.Second)
	for time.Now().Before(stop) && (video.Load() < 96 || audio.Load() < 200) {
		time.Sleep(50 * time.Millisecond)
	}
	fmt.Printf("WebRTC %s, H264 markers %d, Opus packets %d, sequence discontinuities %d\n", pc.ConnectionState(), video.Load(), audio.Load(), loss.Load())
	if video.Load() < 96 || audio.Load() < 200 || loss.Load() != 0 {
		panic("WebRTC continuity check failed")
	}
}
