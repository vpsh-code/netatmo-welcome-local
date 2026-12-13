#!/bin/bash
# Keep all RTSP and media traffic inside a disposable, offline container.
set -euo pipefail
cd "$(dirname "$0")/../.."
image=${1:?pass local image tag}
work=$(mktemp -d)
name="welcome-lab-$$"
cleanup() {
  docker rm -fv "$name" >/dev/null 2>&1 || true
  rm -rf -- "$work"
}
trap cleanup EXIT
chmod 755 "$work"
ffmpeg -v error -f lavfi -i testsrc2=s=1920x1080:r=24 -f lavfi -i sine=frequency=445:sample_rate=48000 -t 4 -c:v libopenh264 -b:v 3M -g 24 -c:a libopus -ac 1 "$work/sample.mp4"
filter=$(sed -n 's/^const FILTER: \&str = "\(.*\)";/\1/p' src/main.rs)
test -n "$filter"
cat > "$work/lab.yaml" <<YAML
api:
  listen: "127.0.0.1:1984"
rtsp:
  listen: "127.0.0.1:8554"
webrtc:
  listen: "127.0.0.1:8555/udp"
  filters:
    loopback: true
  candidates: ["127.0.0.1:8555"]
  ice_servers: []
streams:
  fixture_local: 'exec:/usr/bin/ffmpeg -hide_banner -loglevel error -re -stream_loop -1 -i /lab/sample.mp4 -map 0:v:0 -map 0:a:0 -c copy -rtsp_transport tcp -f rtsp {output}'
  fixture_enhanced: 'ffmpeg:fixture_local#video=copy#audio=opus#raw=-af $filter -ar 48000 -ac 2 -max_interleave_delta 100000 -flush_packets 1 -muxdelay 0'
YAML
case ${2:-combined} in
  combined) ;;
  split)
    sed -i "s|^  fixture_enhanced: 'ffmpeg:fixture_local#video=copy#|  fixture_enhanced:\n    - 'rtsp://127.0.0.1:8554/fixture_local?video'\n    - 'ffmpeg:fixture_local#|" "$work/lab.yaml"
    ;;
  *) exit 2 ;;
esac
chmod 644 "$work"/*
if [[ -n ${3:-} ]]; then
  receiver=$PWD/research/acceptance/receiver.go
  (cd "$3" && CGO_ENABLED=0 GOPROXY=off go build -mod=readonly -trimpath -o "$work/receiver" "$receiver")
fi
docker run -d --name "$name" --pull never --network none --read-only --cap-drop ALL --security-opt no-new-privileges \
  -v "$work:/lab:ro" --entrypoint /opt/netatmo-welcome-local/go2rtc "$image" -config /lab/lab.yaml >/dev/null
sleep 1
timeout 35 docker exec "$name" /usr/bin/ffmpeg -v error -rtsp_transport tcp -i rtsp://127.0.0.1:8554/fixture_enhanced -t 8 -map 0:v -map 0:a -c copy -f mpegts pipe:1 > "$work/output.ts"
python3 research/acceptance/media.py "$work/sample.mp4" "$work/output.ts"
if [[ -x "$work/receiver" ]]; then
  timeout 30 docker exec "$name" /lab/receiver
fi
