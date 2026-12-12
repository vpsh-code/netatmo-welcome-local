// Run inside a disposable Welcome Local container on the fixture bridge.
// The fixture must advertise "Netatmo-Welcome-Fixture" with PIN 285-31-407.
package main

import (
	"bytes"
	"context"
	"encoding/json"
	"fmt"
	"net/http"
	"os"
	"os/exec"
	"path/filepath"
	"regexp"
	"strings"
	"syscall"
	"time"
)

const app = "/opt/netatmo-welcome-local/netatmo-local"

type camera struct {
	Name       string
	IP         string
	DeviceID   string
	Port       int
	Available  bool
	Configured string
}

type state struct {
	Running bool
	Cameras []camera
	Ports   struct{ API, RTSP int }
}

var client = &http.Client{Timeout: 75 * time.Second}

func check(ok bool, message string) {
	if !ok {
		fmt.Fprintln(os.Stderr, message)
		os.Exit(1)
	}
}

func request(origin, token, method, path, source string, body any, status int, result any) {
	payload, err := json.Marshal(body)
	check(err == nil, "Could not encode test request")
	req, err := http.NewRequest(method, origin+path, bytes.NewReader(payload))
	check(err == nil, "Could not create test request")
	req.Header.Set("X-Netatmo-Session", token)
	req.Header.Set("Origin", source)
	req.Header.Set("Content-Type", "application/json")
	resp, err := client.Do(req)
	check(err == nil, "Controller request failed")
	defer resp.Body.Close()
	check(resp.StatusCode == status, fmt.Sprintf("%s returned %d, expected %d", path, resp.StatusCode, status))
	if result != nil {
		check(json.NewDecoder(resp.Body).Decode(result) == nil, "Invalid controller response")
	}
}

func main() {
	data, err := exec.Command(app, "gui-link").Output()
	check(err == nil, "Built-in GUI link unavailable")
	link := strings.SplitN(strings.TrimSpace(string(data)), "/#", 2)
	check(len(link) == 2 && strings.HasPrefix(link[0], "http://127.0.0.1:") && len(link[1]) == 64, "Invalid private loopback session link")
	origin, token := link[0], link[1]
	var current state
	request(origin, "", "GET", "/api/state", origin, nil, 403, nil)
	request(origin, token, "GET", "/", origin, nil, 200, nil)
	request(origin, token, "GET", "/api/state", origin, nil, 200, &current)
	check(current.Running && len(current.Cameras) == 0, "Test requires a fresh running instance")
	request(origin, token, "POST", "/api/discover", "http://example.invalid", struct{}{}, 403, nil)
	// Bluetooth setup exists but has no helper in this container; USB is not built.
	request(origin, token, "POST", "/api/bluetooth", origin, struct{}{}, 409, nil)
	request(origin, token, "POST", "/api/usb", origin, struct{}{}, 404, nil)
	var discovery struct{ Cameras []camera }
	request(origin, token, "POST", "/api/discover", origin, struct{}{}, 200, &discovery)
	var fixture camera
	for _, found := range discovery.Cameras {
		if found.Name == "Netatmo-Welcome-Fixture" {
			check(fixture.IP == "", "Fixture identity is ambiguous")
			fixture = found
		}
	}
	check(fixture.IP != "" && fixture.Available && fixture.DeviceID != "" && fixture.Port > 0, "Synthetic HomeKit camera was not discovered")
	pair := map[string]any{"name": "fixture", "ip": fixture.IP, "pin": "285-31-407", "confirmed": false,
		"device_id": fixture.DeviceID, "port": fixture.Port, "from_discovery": true}
	request(origin, token, "POST", "/api/pair", origin, pair, 409, nil)
	pair["confirmed"] = true
	pair["device_id"] = "02:00:00:00:00:01"
	request(origin, token, "POST", "/api/pair", origin, pair, 409, nil)
	pair["device_id"] = fixture.DeviceID
	request(origin, token, "POST", "/api/pair", origin, pair, 200, &current)
	check(len(current.Cameras) == 1 && current.Cameras[0].Name == "fixture", "Pairing did not persist")
	pair["name"] = "second_controller"
	request(origin, token, "POST", "/api/pair", origin, pair, 409, nil)
	request(origin, token, "POST", "/api/reconnect", origin, map[string]string{"name": "fixture"}, 200, &current)
	probe(current.Ports.RTSP, "fixture_local")
	probe(current.Ports.RTSP, "fixture_enhanced")
	importHomeKit(fixture.IP)
	source := fmt.Sprintf("rtsp://%s:8554/smoke", fixture.IP)
	request(origin, token, "POST", "/api/import", origin, map[string]any{"name": "imported", "url": source, "confirmed": true}, 200, &current)
	probe(current.Ports.RTSP, "imported_local")
	fmt.Println("PASS: browser HTTP authorization, safe transport gating, mDNS, synthetic HomeKit pairing and verification, HomeKit and RTSP import, decoded original and enhanced media")
}

// Test transfer of a synthetic pairing into a separate private configuration.
func importHomeKit(ip string) {
	config, err := os.ReadFile("/var/lib/netatmo-welcome-local/go2rtc.yaml")
	check(err == nil, "Could not read synthetic source fixture")
	saved := regexp.MustCompile(`(?m)^\s+fixture_local: ['"]?(homekit://[^\s'"]+)`).FindSubmatch(config)
	check(len(saved) == 2, "Synthetic HomeKit pairing was not saved")
	root, err := os.MkdirTemp("/tmp", "onboard-import-")
	check(err == nil, "Could not create independent test configuration")
	defer os.RemoveAll(root)
	data := filepath.Join(root, "data")
	ctl := exec.Command(app, "--data-dir", data, "gui", "--no-browser")
	check(ctl.Start() == nil, "Independent HomeKit import controller failed to start")
	defer func() {
		_ = ctl.Process.Signal(syscall.SIGTERM)
		_ = ctl.Wait()
	}()
	var link []string
	for i := 0; i < 30; i++ {
		value, err := exec.Command(app, "--data-dir", data, "gui-link").Output()
		if err == nil {
			link = strings.SplitN(strings.TrimSpace(string(value)), "/#", 2)
			break
		}
		time.Sleep(200 * time.Millisecond)
	}
	check(len(link) == 2, "Independent controller private browser link is unavailable")
	origin, token := link[0], link[1]
	var result state
	body := map[string]any{"name": "transfer", "ip": ip, "url": string(saved[1]), "confirmed": false}
	request(origin, token, "POST", "/api/import-homekit", origin, body, 409, nil)
	body["confirmed"] = true
	request(origin, token, "POST", "/api/import-homekit", origin, body, 200, &result)
	check(len(result.Cameras) == 1 && result.Cameras[0].Name == "transfer", "HomeKit transfer did not persist")
	probe(result.Ports.RTSP, "transfer_local")
}

func probe(port int, name string) {
	url := fmt.Sprintf("rtsp://127.0.0.1:%d/%s", port, name)
	ctx, cancel := context.WithTimeout(context.Background(), 20*time.Second)
	defer cancel()
	cmd := exec.CommandContext(ctx, "/usr/bin/ffprobe", "-v", "error", "-rtsp_transport", "tcp",
		"-read_intervals", "%+3", "-show_frames", "-show_entries", "frame=media_type",
		"-of", "csv=p=0", url)
	frames, err := cmd.Output()
	check(err == nil && bytes.Count(frames, []byte("video")) >= 5 && bytes.Count(frames, []byte("audio")) >= 5,
		"Both media tracks must decode through the running service: "+name)
}
