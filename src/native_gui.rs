//! Native Linux desktop preview. No Docker or privileged operations.
use super::*;
use std::{
    cell::RefCell,
    os::unix::fs::{DirBuilderExt, MetadataExt},
    process::Child,
};

const MARKER: &str = ".native-installation";
const MARKER_CONTENT: &str = "welcome-local-native-v1\n";

// Override only missing enhanced preloads for this process. Leave saved settings intact.
fn frigate_preloads(cfg: &Value) -> Result<Option<String>> {
    let mut add = serde_json::Map::new();
    for stream in get_map(cfg, "streams")?.keys().filter_map(Value::as_str) {
        if stream.strip_suffix("_enhanced").is_some_and(valid_name)
            && cfg.get("preload").and_then(|v| v.get(stream)).is_none()
        {
            add.insert(stream.to_owned(), json!(ENHANCED_PRELOAD));
        }
    }
    Ok((!add.is_empty()).then(|| json!({"preload":add}).to_string()))
}

/// Decode ~3 s of one stream kind ("v" or "a") with ffmpeg and report what was observed.
fn probe_media(url: &str, kind: &str) -> Option<Json> {
    let map = if kind == "v" { "0:v:0" } else { "0:a:0" };
    let mut child = Process::new("ffmpeg")
        .args([
            "-nostdin",
            "-v",
            "info",
            "-rtsp_transport",
            "tcp",
            "-i",
            url,
            "-t",
            "3",
            "-map",
            map,
            "-f",
            "null",
            "-",
            "-progress",
            "pipe:1",
        ])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .ok()?;
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(12);
    loop {
        match child.try_wait() {
            Ok(Some(_)) => break,
            Ok(None) if std::time::Instant::now() < deadline => {
                std::thread::sleep(std::time::Duration::from_millis(50));
            }
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return None;
            }
        }
    }
    let out = child.wait_with_output().ok()?;
    parse_probe(
        kind,
        &String::from_utf8_lossy(&out.stdout),
        &String::from_utf8_lossy(&out.stderr),
    )
}

fn parse_probe(kind: &str, progress: &str, log: &str) -> Option<Json> {
    let last = |key: &str| -> u64 {
        progress
            .lines()
            .filter_map(|l| l.strip_prefix(key))
            .filter_map(|v| v.trim().parse::<u64>().ok())
            .last()
            .unwrap_or(0)
    };
    let tag = if kind == "v" { "Video: " } else { "Audio: " };
    let line = log.lines().find(|l| l.contains(tag))?;
    let after = line.split(tag).nth(1)?;
    let codec = after.split([' ', ',', '(']).next()?.to_owned();
    if kind == "v" {
        let size = after.split([' ', ',', '[']).find(|t| {
            t.split_once('x')
                .is_some_and(|(w, h)| w.parse::<u32>().is_ok() && h.parse::<u32>().is_ok())
        })?;
        let (w, h) = size.split_once('x')?;
        let frames = last("frame=");
        (frames > 0).then(|| json!({"codec":codec,"width":w.parse::<u32>().ok(),"height":h.parse::<u32>().ok(),"frames":frames}))
    } else {
        let rate = after
            .split(',')
            .find_map(|t| t.trim().strip_suffix(" Hz")?.parse::<u32>().ok());
        let channels = after.split(',').map(str::trim).find_map(|t| match t {
            "mono" => Some(1u32),
            "stereo" => Some(2),
            _ => None,
        });
        // Opus frames are 20 ms: report decoded 20 ms frames derived from decoded duration.
        let frames = last("out_time_us=") / 20_000;
        (frames > 0).then(|| json!({"codec":codec,"rate":rate,"channels":channels,"frames":frames}))
    }
}

#[cfg(test)]
mod probe_tests {
    use super::*;
    const VIDEO_LOG: &str = "Input #0, rtsp, from 'rtsp://127.0.0.1:8554/x_local':\n  Stream #0:0: Video: h264 (High), yuv420p(progressive), 1920x1080, 25 fps, 25 tbr, 90k tbn\n  Stream #0:1: Audio: opus, 48000 Hz, mono, fltp\n";
    #[test]
    fn decoded_video_is_reported_only_with_frames() {
        let v = parse_probe("v", "frame=1\nframe=72\nprogress=end\n", VIDEO_LOG).unwrap();
        assert_eq!(v["codec"], "h264");
        assert_eq!(
            (
                v["width"].as_u64(),
                v["height"].as_u64(),
                v["frames"].as_u64()
            ),
            (Some(1920), Some(1080), Some(72))
        );
        assert!(
            parse_probe("v", "frame=0\nprogress=end\n", VIDEO_LOG).is_none(),
            "zero frames must not pass"
        );
        assert!(parse_probe("v", "frame=50\n", "no streams").is_none());
    }
    #[test]
    fn decoded_audio_uses_decoded_duration() {
        let a = parse_probe("a", "out_time_us=3000000\nprogress=end\n", VIDEO_LOG).unwrap();
        assert_eq!(
            (
                a["codec"].as_str(),
                a["rate"].as_u64(),
                a["channels"].as_u64(),
                a["frames"].as_u64()
            ),
            (Some("opus"), Some(48000), Some(1), Some(150))
        );
        assert!(parse_probe("a", "out_time_us=0\n", VIDEO_LOG).is_none());
    }
}

struct NativeController {
    dir: PathBuf,
    bin: PathBuf,
    child: RefCell<Option<Child>>,
    // The Apple Home pairing service: a second engine on its own config (apple.yaml).
    apple: RefCell<Option<Child>>,
    // Held for the entire browser-controller lifetime. Never adopt another engine.
    _session_lock: File,
    uid: u32,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct NativePair {
    name: String,
    ip: Ipv4Addr,
    pin: String,
    confirmed: bool,
    #[serde(default)]
    device_id: Option<String>,
    #[serde(default)]
    port: Option<u16>,
    #[serde(default)]
    from_discovery: bool,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct HomeKitImport {
    name: String,
    ip: Ipv4Addr,
    url: String,
    confirmed: bool,
}

/// Device identity (upper case) from a pairing record that is still only "prepared".
fn prepared_device_id(bytes: &[u8], id: &str) -> Option<String> {
    let j: Json = serde_json::from_slice(bytes).ok()?;
    if j["version"].as_u64() != Some(1)
        || j["stream"].as_str() != Some(id)
        || j["stage"].as_str() != Some("prepared")
    {
        return None;
    }
    let u = Url::parse(j["source"].as_str()?).ok()?;
    let (_, d) = u.query_pairs().find(|(k, _)| k == "device_id")?;
    valid_device_id(&d).then(|| d.to_ascii_uppercase())
}

#[cfg(test)]
mod stale_pairing_tests {
    use super::*;
    #[test]
    fn only_a_prepared_record_for_this_stream_gives_an_identity() {
        let r = br#"{"version":1,"stream":"cam_local","stage":"prepared","source":"homekit://10.0.0.5:5001?client_private=00&device_id=02%3A00%3A00%3A00%3A00%3A03"}"#;
        assert_eq!(
            prepared_device_id(r, "cam_local").as_deref(),
            Some("02:00:00:00:00:03")
        );
        assert_eq!(prepared_device_id(r, "other_local"), None);
        let a = String::from_utf8_lossy(r).replace("prepared", "authenticated");
        assert_eq!(prepared_device_id(a.as_bytes(), "cam_local"), None);
        assert_eq!(prepared_device_id(b"{", "cam_local"), None);
    }
}

fn owned_private(path: &Path, uid: u32, directory: bool) -> Result<()> {
    let m = fs::symlink_metadata(path)?;
    if m.uid() != uid
        || m.permissions().mode() & 0o077 != 0
        || (if directory {
            !m.is_dir()
        } else {
            !m.is_file() || m.nlink() != 1
        })
    {
        return Err(error(
            "Native data must be private, owned by this user, and not a symlink",
        ));
    }
    Ok(())
}
fn private_lock(path: &Path, uid: u32) -> Result<File> {
    // New files are created exclusively; existing files must be private regular files.
    let f = match OpenOptions::new()
        .read(true)
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(path)
    {
        Ok(f) => f,
        Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {
            owned_private(path, uid, false)?;
            OpenOptions::new().read(true).write(true).open(path)?
        }
        Err(e) => return Err(e.into()),
    };
    let a = f.metadata()?;
    let b = fs::symlink_metadata(path)?;
    if !a.is_file()
        || !b.is_file()
        || a.uid() != uid
        || a.nlink() != 1
        || a.permissions().mode() & 0o077 != 0
        || a.ino() != b.ino()
        || a.dev() != b.dev()
    {
        return Err(error("Unsafe native lock file"));
    }
    f.try_lock()
        .map_err(|_| error("Another Welcome Local operation is running"))?;
    Ok(f)
}

// macOS: ask the system's own lsof whether this exact child holds the loopback listener.
#[cfg(target_os = "macos")]
fn child_owns_api(pid: u32, port: u16) -> bool {
    std::process::Command::new("/usr/sbin/lsof")
        .args(["-nP", "-a", "-t", "-sTCP:LISTEN"])
        .arg("-p")
        .arg(pid.to_string())
        .arg(format!("-iTCP@127.0.0.1:{port}"))
        .output()
        .is_ok_and(|o| {
            o.status.success() && String::from_utf8_lossy(&o.stdout).trim() == pid.to_string()
        })
}

// Linux: prove the loopback listening socket is held by the child itself.
// A successful HTTP request alone is not proof of process ownership.
#[cfg(not(target_os = "macos"))]
fn child_owns_api(pid: u32, port: u16) -> bool {
    let root = PathBuf::from(format!("/proc/{pid}"));
    let addr = format!("0100007F:{port:04X}");
    let Ok(table) = fs::read_to_string(root.join("net/tcp")) else {
        return false;
    };
    let inodes: Vec<String> = table
        .lines()
        .filter_map(|line| {
            let fields: Vec<&str> = line.split_whitespace().collect();
            if fields.get(1) == Some(&addr.as_str()) && fields.get(3) == Some(&"0A") {
                fields.get(9).map(|i| format!("socket:[{i}]"))
            } else {
                None
            }
        })
        .collect();
    fs::read_dir(root.join("fd")).is_ok_and(|entries| {
        entries.flatten().any(|entry| {
            fs::read_link(entry.path())
                .is_ok_and(|target| inodes.iter().any(|i| target == Path::new(i)))
        })
    })
}

impl NativeController {
    fn new(requested: &Path) -> Result<Self> {
        if !cfg!(any(target_os = "linux", target_os = "macos")) {
            return Err(error("Native Welcome Local runs on Linux and macOS"));
        }
        let uid: u32 = numeric_id("-u")?.parse()?;
        if uid == 0 {
            return Err(error("Run Welcome Local as an ordinary user"));
        }
        let dir = native_data_dir(requested, uid)?;
        if !dir.is_absolute() {
            return Err(error("Native data path must be absolute"));
        }
        let exe = std::env::current_exe()?;
        let bin = exe
            .parent()
            .ok_or_else(|| error("Missing installation directory"))?
            .to_owned();
        if fs::symlink_metadata(&dir).is_err_and(|e| e.kind() == io::ErrorKind::NotFound) {
            fs::create_dir_all(dir.parent().ok_or_else(|| error("Invalid data path"))?)?;
            fs::DirBuilder::new().mode(0o700).create(&dir)?;
            let mut f = OpenOptions::new()
                .write(true)
                .create_new(true)
                .mode(0o600)
                .open(dir.join(MARKER))?;
            f.write_all(MARKER_CONTENT.as_bytes())?;
            f.sync_all()?;
        }
        owned_private(&dir, uid, true)?;
        let marker = dir.join(MARKER);
        // A fresh scratch-image volume contains only its packaging marker.
        if !marker.exists()
            && dir == Path::new(DATA)
            && bin == Path::new("/opt/netatmo-welcome-local")
        {
            let volume = dir.join(".volume-marker");
            if volume.exists() {
                owned_private(&volume, uid, false)?;
                let config = dir.join("go2rtc.yaml");
                if config.exists() {
                    owned_private(&config, uid, false)?;
                    load(&config)?;
                }
                let mut f = OpenOptions::new()
                    .write(true)
                    .create_new(true)
                    .mode(0o600)
                    .open(&marker)?;
                f.write_all(MARKER_CONTENT.as_bytes())?;
                f.sync_all()?;
            }
        }
        owned_private(&marker, uid, false).map_err(|_| error("Existing data directory is not a native installation. Choose a new directory; no data was adopted"))?;
        if fs::read_to_string(&marker)? != MARKER_CONTENT {
            return Err(error("Invalid native installation marker"));
        }
        let session = private_lock(&dir.join(".native-session.lock"), uid)?;
        {
            let _lock = private_lock(&dir.join(".management.lock"), uid)?;
            initialise_with_output(&dir, false)?;
            owned_private(&dir.join("go2rtc.yaml"), uid, false)?;
        }
        Ok(Self {
            dir,
            bin,
            child: RefCell::new(None),
            apple: RefCell::new(None),
            _session_lock: session,
            uid,
        })
    }
    fn path(&self) -> PathBuf {
        self.dir.join("go2rtc.yaml")
    }
    fn config(&self) -> Result<(Vec<u8>, Value)> {
        owned_private(&self.path(), self.uid, false)?;
        load(&self.path())
    }
    fn lock(&self) -> Result<File> {
        private_lock(&self.dir.join(".management.lock"), self.uid)
    }
    fn ports(&self) -> Result<Ports> {
        Ports::from_config(&self.config()?.1, false)
    }
    fn api(&self) -> Result<String> {
        local_api(&self.config()?.1)
    }
    fn ready(&self) -> bool {
        let Ok(ports) = self.ports() else {
            return false;
        };
        let mut slot = self.child.borrow_mut();
        let Some(child) = slot.as_mut() else {
            return false;
        };
        if !matches!(child.try_wait(), Ok(None)) {
            return false;
        }
        if !child_owns_api(child.id(), ports.api) {
            return false;
        }
        get_json_at(&format!("http://127.0.0.1:{}", ports.api), "/api/streams")
            .is_ok_and(|v| v.is_object())
    }
    fn require_ready(&self) -> Result<()> {
        if self.ready() {
            Ok(())
        } else {
            Err(error(
                "Camera service is not ready. Return to System and try again",
            ))
        }
    }
    fn ffmpeg_env(&self, cmd: &mut Process) -> Result<()> {
        let mut paths = vec![self.bin.clone()];
        paths.extend(std::env::split_paths(
            &std::env::var_os("PATH").unwrap_or_default(),
        ));
        let path =
            std::env::join_paths(paths).map_err(|_| error("Unsupported installation path"))?;
        cmd.env("PATH", path).env("LADSPA_PATH", &self.bin);
        Ok(())
    }
    /// The enhanced-audio recipe for a camera, or empty when the plugin is not installed.
    fn enhanced_recipe(&self, name: &str) -> Result<String> {
        if self.bin.join(crate::PLUGIN_FILE).is_file() {
            native_enhanced(name, &self.bin)
        } else {
            Ok(String::new())
        }
    }
    fn preflight(&self) -> Result<()> {
        if !self.bin.join("go2rtc").is_file() {
            return Err(error(
                "Required media components are missing. Reinstall Welcome Local",
            ));
        }
        // The enhanced-audio plugin is optional: without it cameras use the original audio only.
        if !self.bin.join(crate::PLUGIN_FILE).is_file() {
            return Ok(());
        }
        // Validate the exact enhancement recipe using the same environment as the engine.
        let filter = FILTER.replace(crate::PLUGIN_PATH, &native_plugin_path(&self.bin)?);
        let mut cmd = Process::new("ffmpeg");
        self.ffmpeg_env(&mut cmd)?;
        let status = cmd
            .args([
                "-nostdin",
                "-hide_banner",
                "-v",
                "error",
                "-f",
                "lavfi",
                "-i",
                "sine=frequency=440:sample_rate=48000",
                "-t",
                "1",
                "-af",
                &filter,
                "-ar",
                "48000",
                "-ac",
                "2",
                "-c:a",
                "libopus",
                "-f",
                "null",
                "-",
            ])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn();
        let mut child = status.map_err(|_| error("Cannot start audio compatibility check"))?;
        let deadline = std::time::Instant::now() + Duration::from_secs(30);
        let success = loop {
            if let Some(status) = child.try_wait()? {
                break status.success();
            }
            if std::time::Instant::now() >= deadline {
                child.kill()?;
                child.wait()?;
                break false;
            }
            thread::sleep(Duration::from_millis(100));
        };
        if !success {
            return Err(error(
                "Audio compatibility check failed. A compatible FFmpeg and audio plugin are required",
            ));
        }
        Ok(())
    }
    fn stop(&self) -> Result<()> {
        self.apple_stop()?;
        Self::terminate(&self.child)
    }
    fn terminate(slot: &RefCell<Option<Child>>) -> Result<()> {
        let mut slot = slot.borrow_mut();
        if let Some(child) = slot.as_mut() {
            if child.try_wait()?.is_none() {
                // The live Child handle prevents signalling a reused PID.
                unsafe extern "C" {
                    fn kill(pid: i32, sig: i32) -> i32;
                }
                // The unreaped child PID cannot be reused.
                let _ = unsafe { kill(child.id() as i32, 15) };
                for _ in 0..30 {
                    if child.try_wait()?.is_some() {
                        break;
                    }
                    thread::sleep(Duration::from_millis(100));
                }
                if child.try_wait()?.is_none() {
                    child.kill()?;
                    child.wait()?;
                }
            }
        }
        *slot = None;
        Ok(())
    }
    fn apple_path(&self) -> PathBuf {
        self.dir.join("apple.yaml")
    }
    fn apple_config(&self) -> Option<Value> {
        let p = self.apple_path();
        owned_private(&p, self.uid, false).ok()?;
        load(&p).ok().map(|(_, v)| v)
    }
    /// The pairing port once the saved setup is published for the network (`:PORT`).
    fn apple_port(cfg: &Value) -> Option<u16> {
        cfg["api"]["listen"]
            .as_str()?
            .strip_prefix(':')?
            .parse()
            .ok()
    }
    fn apple_listening(port: u16) -> bool {
        std::net::TcpStream::connect_timeout(
            &std::net::SocketAddr::from(([127, 0, 0, 1], port)),
            Duration::from_millis(300),
        )
        .is_ok()
    }
    fn apple_running(&self) -> bool {
        let Some(port) = self.apple_config().as_ref().and_then(Self::apple_port) else {
            return false;
        };
        let mut slot = self.apple.borrow_mut();
        let Some(child) = slot.as_mut() else {
            return false;
        };
        matches!(child.try_wait(), Ok(None)) && Self::apple_listening(port)
    }
    fn apple_stop(&self) -> Result<()> {
        Self::terminate(&self.apple)
    }
    /// Start the Apple Home service from apple.yaml. Refuses a port another program holds, and
    /// stops again unless only the pairing steps answer.
    fn apple_start(&self) -> Result<()> {
        if self.apple_running() {
            return Ok(());
        }
        self.apple_stop()?;
        let cfg = self
            .apple_config()
            .ok_or_else(|| error("Apple Home is not set up"))?;
        let port = Self::apple_port(&cfg)
            .ok_or_else(|| error("Apple Home is not prepared for the network yet"))?;
        if Self::apple_listening(port) {
            return Err(error(&format!(
                "Port {port} is already used by another Apple Home service (an apple container or netatmo-welcome-apple.service?). Stop it first"
            )));
        }
        let mut cmd = Process::new(self.bin.join("go2rtc"));
        self.ffmpeg_env(&mut cmd)?;
        let child = cmd
            .arg("-config")
            .arg(self.apple_path())
            .current_dir(&self.dir)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|_| error("Could not start the Apple Home service"))?;
        *self.apple.borrow_mut() = Some(child);
        for _ in 0..30 {
            if self.apple_running() {
                let code = agent()
                    .get(format!("http://127.0.0.1:{port}/api/config"))
                    .call()
                    .map(|r| r.status().as_u16())
                    .unwrap_or(0);
                if code == 404 {
                    return Ok(());
                }
                self.apple_stop()?;
                return Err(error(
                    "The Apple Home service answers more than pairing, so it was stopped",
                ));
            }
            thread::sleep(Duration::from_millis(200));
        }
        self.apple_stop()?;
        Err(error(
            "The Apple Home service did not start. Another program may use one of its ports",
        ))
    }
    /// After a restart: bring the service back if Apple Home was set up (best effort).
    fn apple_resume(&self) {
        let Some(cfg) = self.apple_config() else {
            return;
        };
        if Self::apple_port(&cfg).is_some() && get_map(&cfg, "homekit").is_ok_and(|m| !m.is_empty())
        {
            let _ = self.apple_start();
        }
    }
    /// Prepare one camera for Apple Home and make sure the service answers the iPhone.
    fn apple_prepare(&self, name: &str) -> Result<()> {
        check_name(name)?;
        let key_name = format!("{name}_enhanced");
        let enabled = self
            .apple_config()
            .and_then(|a| {
                get_map(&a, "homekit")
                    .ok()
                    .map(|m| m.contains_key(key(&key_name)))
            })
            .unwrap_or(false);
        // An already added camera is refused before anything is stopped.
        if enabled {
            apple_qr_data(&self.path(), name)?;
        }
        // The engine rewrites its file when it pairs: stop it while the setup changes.
        self.apple_stop()?;
        if !enabled {
            apple_enable(&self.path(), name)?;
        }
        // Every accessory needs its code saved before the port opens to the network.
        if let Some(a) = self.apple_config() {
            for k in get_map(&a, "homekit")?.keys().filter_map(Value::as_str) {
                if let Some(n) = k.strip_suffix("_enhanced") {
                    let _ = apple_qr_data(&self.path(), n);
                }
            }
        }
        apple_qr_data(&self.path(), name)?;
        apple_publish(&self.path())?;
        self.apple_start()
    }
    fn start(&self) -> Result<()> {
        if self.ready() {
            return Ok(());
        }
        self.stop()?;
        let _lock = self.lock()?;
        self.preflight()?;
        let (old, mut cfg) = self.config()?;
        let before = Ports::from_config(&cfg, false)?;
        let after = before.allocate(&[], false)?;
        if before != after {
            if !get_map(&cfg, "streams")?.is_empty() {
                return Err(error(
                    "A saved connection port is occupied. No configured stream ports were changed",
                ));
            }
            after.write(&mut cfg, false)?;
            save(&self.path(), &old, &cfg)?;
        }
        let mut cmd = Process::new(self.bin.join("go2rtc"));
        self.ffmpeg_env(&mut cmd)?;
        cmd.arg("-config").arg(self.path());
        if std::env::var("WELCOME_FRIGATE_PRELOAD").as_deref() == Ok("1")
            && let Some(extra) = frigate_preloads(&cfg)?
        {
            cmd.arg("-config").arg(extra);
        }
        let child = cmd
            .current_dir(&self.dir)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|_| error("Could not start the native media engine"))?;
        *self.child.borrow_mut() = Some(child);
        for _ in 0..30 {
            if self.ready() {
                return Ok(());
            }
            thread::sleep(Duration::from_millis(200));
        }
        self.stop()?;
        Err(error(
            "Native media engine did not establish its own local API listener",
        ))
    }
    /// Release a camera. The camera is asked to delete this computer's pairing (authenticated
    /// unpairing), so it becomes available to another controller without a factory reset. Only
    /// after the camera confirms is the entry forgotten here. With `force` (a camera that was
    /// reset, is off or is gone) the entry is removed without releasing. The pairing credentials
    /// are never discarded: they are written to a private backup first.
    fn remove_camera(&self, body: &[u8]) -> Result<Json> {
        #[derive(Deserialize)]
        #[serde(deny_unknown_fields)]
        struct Req {
            name: String,
            #[serde(default)]
            force: bool,
        }
        self.require_ready()?;
        let req: Req = serde_json::from_slice(body).map_err(|_| error("Invalid request"))?;
        let name = req.name;
        if name.is_empty()
            || name.len() > 40
            || !name
                .chars()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')
        {
            return Err(error("Invalid camera name"));
        }
        if !self.pending_pairings()?.is_empty() {
            return Err(error(
                "An unfinished pairing exists. Restart the camera service first",
            ));
        }
        let (raw, enhanced) = (format!("{name}_local"), format!("{name}_enhanced"));
        // 1. Private backup of the credentials, before anything else changes.
        let (backup, api, camera_ip) = {
            let _lock = self.lock()?;
            let (_, cfg) = self.config()?;
            let streams = get_map(&cfg, "streams")?;
            let Some(raw_value) = streams.get(key(&raw)).cloned() else {
                return Err(error("Camera not found"));
            };
            let mut saved = Mapping::new();
            saved.insert(key(&raw), raw_value.clone());
            if let Some(v) = streams.get(key(&enhanced)) {
                saved.insert(key(&enhanced), v.clone());
            }
            let camera_ip = raw_value
                .as_str()
                .or_else(|| {
                    raw_value
                        .as_sequence()
                        .and_then(|q| q.first())
                        .and_then(Value::as_str)
                })
                .and_then(|u| Url::parse(u).ok())
                .and_then(|u| u.host_str().map(str::to_owned));
            let dir = self.dir.join("removed");
            fs::create_dir_all(&dir)?;
            fs::set_permissions(&dir, fs::Permissions::from_mode(0o700))?;
            let stamp = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_secs())
                .unwrap_or(0);
            let backup = dir.join(format!("{name}-{stamp}.yaml"));
            let mut root = Mapping::new();
            root.insert(key("streams"), Value::Mapping(saved));
            let text = serde_yaml::to_string(&Value::Mapping(root))
                .map_err(|_| error("Cannot write backup"))?;
            let mut f = OpenOptions::new()
                .write(true)
                .create_new(true)
                .mode(0o600)
                .open(&backup)?;
            f.write_all(text.as_bytes())?;
            f.sync_all()?;
            (backup, self.api()?, camera_ip)
        };
        // 2. Release: the camera deletes this computer's pairing and confirms.
        let mut released = false;
        if !req.force {
            let answered = agent()
                .delete(format!("{api}/api/homekit?id={raw}"))
                .call()
                .is_ok_and(|r| r.status().is_success());
            // The engine may unpair and then fail to tidy its own configuration; the camera
            // advertising itself as unpaired is the real confirmation.
            released = answered
                || camera_ip.as_deref().is_some_and(|ip| {
                    discover_at(&api).is_ok_and(|list| {
                        list.iter().any(|s| {
                            validated_source(&s.url).is_ok_and(|(addr, available)| {
                                addr.to_string() == ip && available && s.location.trim().is_empty()
                            })
                        })
                    })
                });
            if !released {
                // Nothing changed: the credentials are still in the live configuration.
                let _ = fs::remove_file(&backup);
                return Err(error(
                    "The camera did not answer, so it was not released. It may be off, on another network, or already reset.",
                ));
            }
        }
        // 3. Forget the camera here.
        {
            let _lock = self.lock()?;
            let (old, mut cfg) = self.config()?;
            {
                let streams = get_map_mut(&mut cfg, "streams")?;
                streams.remove(key(&raw));
                streams.remove(key(&enhanced));
            }
            save(&self.path(), &old, &cfg)?;
        }
        self.restart()
            .map_err(|_| error("Removed, but restart failed. Use Restart service"))?;
        let mut state = self.state()?;
        if let Some(o) = state.as_object_mut() {
            o.insert("released".into(), json!(released));
        }
        Ok(state)
    }

    /// Start the camera session and the audio filter ahead of the browser, so the first
    /// view is not black. A short, copy-only consumer runs for a few seconds and ends.
    fn warm(&self, body: &[u8]) -> Result<Json> {
        let req: NameRequest =
            serde_json::from_slice(body).map_err(|_| error("Invalid camera name"))?;
        check_name(&req.name)?;
        self.require_ready()?;
        let ports = self.ports()?;
        let (_, cfg) = self.config()?;
        let streams = get_map(&cfg, "streams")?;
        let suffix = if streams.contains_key(key(&format!("{}_enhanced", req.name))) {
            "enhanced"
        } else {
            "local"
        };
        let url = format!("rtsp://127.0.0.1:{}/{}_{}", ports.rtsp, req.name, suffix);
        if let Ok(mut child) = Process::new("ffmpeg")
            .args([
                "-nostdin",
                "-v",
                "quiet",
                "-rtsp_transport",
                "tcp",
                "-i",
                &url,
                "-t",
                "6",
                "-map",
                "0",
                "-c",
                "copy",
                "-f",
                "null",
                "-",
            ])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
        {
            std::thread::spawn(move || {
                let deadline = std::time::Instant::now() + std::time::Duration::from_secs(15);
                while std::time::Instant::now() < deadline {
                    if matches!(child.try_wait(), Ok(Some(_))) {
                        return;
                    }
                    std::thread::sleep(std::time::Duration::from_millis(200));
                }
                let _ = child.kill();
                let _ = child.wait();
            });
        }
        Ok(json!({"warming":true}))
    }
    /// Pairings that were removed from the live config but kept in the private backup folder.
    fn backup_for(&self, device_id: &str) -> Option<(String, PathBuf)> {
        let mut best: Option<(String, PathBuf, std::time::SystemTime)> = None;
        for entry in fs::read_dir(self.dir.join("removed")).ok()?.flatten() {
            let path = entry.path();
            let Ok((_, cfg)) = load(&path) else { continue };
            let Ok(streams) = get_map(&cfg, "streams") else {
                continue;
            };
            for (k, v) in streams {
                let Some(name) = k.as_str().and_then(|k| k.strip_suffix("_local")) else {
                    continue;
                };
                let Some(url) = v.as_str().and_then(|u| Url::parse(u).ok()) else {
                    continue;
                };
                let same = url
                    .query_pairs()
                    .any(|(k, v)| k == "device_id" && v.eq_ignore_ascii_case(device_id));
                if !same {
                    continue;
                }
                let modified = entry
                    .metadata()
                    .and_then(|m| m.modified())
                    .unwrap_or(std::time::UNIX_EPOCH);
                if best.as_ref().is_none_or(|b| modified > b.2) {
                    best = Some((name.to_owned(), path.clone(), modified));
                }
            }
        }
        best.map(|b| (b.0, b.1))
    }

    /// Reconnect a camera that is still paired to this computer but is at a new address,
    /// or whose entry was removed. Credentials are reused; nothing is paired again.
    fn relink(&self, body: &[u8]) -> Result<Json> {
        #[derive(Deserialize)]
        #[serde(deny_unknown_fields)]
        struct Req {
            device_id: String,
            ip: Ipv4Addr,
            port: Option<u16>,
        }
        self.require_ready()?;
        let req: Req = serde_json::from_slice(body).map_err(|_| error("Invalid request"))?;
        if !valid_device_id(&req.device_id) {
            return Err(error("Invalid camera identity"));
        }
        if !self.pending_pairings()?.is_empty() {
            return Err(error(
                "An unfinished pairing exists. Restart the camera service first",
            ));
        }
        let port = req.port.unwrap_or(5001);
        // The camera must really be advertising this identity at this address.
        let mut seen = false;
        for source in discover_at(&self.api()?)? {
            let Ok((ip, _)) = validated_source(&source.url) else {
                continue;
            };
            let parsed = Url::parse(&source.url)?;
            let id = parsed
                .query_pairs()
                .find(|(k, _)| k == "device_id")
                .map(|(_, v)| v.into_owned());
            if ip == req.ip && id.is_some_and(|i| i.eq_ignore_ascii_case(&req.device_id)) {
                seen = true;
            }
        }
        if !seen {
            return Err(error("The camera could not be rediscovered. Find it again"));
        }
        let name;
        {
            let _lock = self.lock()?;
            let (old, mut cfg) = self.config()?;
            let rewrite = |value: &Value| -> Option<Value> {
                let mut url = Url::parse(value.as_str()?).ok()?;
                url.set_ip_host(std::net::IpAddr::V4(req.ip)).ok()?;
                url.set_port(Some(port)).ok()?;
                Some(Value::String(url.to_string()))
            };
            let matches_device = |value: &Value| {
                value
                    .as_str()
                    .and_then(|u| Url::parse(u).ok())
                    .is_some_and(|u| {
                        u.query_pairs().any(|(k, v)| {
                            k == "device_id" && v.eq_ignore_ascii_case(&req.device_id)
                        })
                    })
            };
            let existing = get_map(&cfg, "streams")?
                .iter()
                .find(|(k, v)| {
                    k.as_str().is_some_and(|k| k.ends_with("_local")) && matches_device(v)
                })
                .and_then(|(k, _)| k.as_str().map(str::to_owned));
            if let Some(key_name) = existing {
                name = key_name.trim_end_matches("_local").to_owned();
                let streams = get_map_mut(&mut cfg, "streams")?;
                let value = streams
                    .get(key(&key_name))
                    .and_then(&rewrite)
                    .ok_or_else(|| error("Cannot update the camera address"))?;
                streams.insert(key(&key_name), value);
            } else {
                let (backup_name, path) = self
                    .backup_for(&req.device_id)
                    .ok_or_else(|| error("No saved setup matches this camera"))?;
                name = backup_name;
                let (_, saved) = load(&path)?;
                let streams = get_map_mut(&mut cfg, "streams")?;
                if streams.contains_key(key(&format!("{name}_local"))) {
                    return Err(error("A camera with this name already exists"));
                }
                for (k, v) in get_map(&saved, "streams")? {
                    let v = if k.as_str().is_some_and(|k| k.ends_with("_local")) {
                        rewrite(v).ok_or_else(|| error("Cannot update the camera address"))?
                    } else {
                        v.clone()
                    };
                    streams.insert(k.clone(), v);
                }
            }
            save(&self.path(), &old, &cfg)?;
        }
        self.restart()
            .map_err(|_| error("Saved, but restart failed. Use Restart service"))?;
        Ok(json!({"name":name}))
    }

    /// Cheap reachability check of a configured camera's HomeKit control port.
    /// Sends one TCP connection attempt only; no credentials are used.
    fn reach(&self, body: &[u8]) -> Result<Json> {
        #[derive(Deserialize)]
        #[serde(deny_unknown_fields)]
        struct Req {
            name: String,
        }
        let req: Req = serde_json::from_slice(body).map_err(|_| error("Invalid request"))?;
        let (_, cfg) = self.config()?;
        let url = get_map(&cfg, "streams")?
            .get(key(&format!("{}_local", req.name)))
            .and_then(|v| v.as_str().or_else(|| v.as_sequence()?.first()?.as_str()))
            .and_then(|u| Url::parse(u).ok())
            .ok_or_else(|| error("Camera not found"))?;
        let ip: Ipv4Addr = url
            .host_str()
            .and_then(|h| h.parse().ok())
            .ok_or_else(|| error("Camera address is not an IPv4 address"))?;
        let port = url.port().unwrap_or(5001);
        let reachable = std::net::TcpStream::connect_timeout(
            &std::net::SocketAddr::from((ip, port)),
            std::time::Duration::from_millis(2500),
        )
        .is_ok();
        Ok(json!({"ip":ip.to_string(),"port":port,"reachable":reachable}))
    }

    fn restart(&self) -> Result<()> {
        self.stop()?;
        self.start()
    }
    fn pending_pairings(&self) -> Result<Vec<(String, bool)>> {
        let mut pending = Vec::new();
        for entry in fs::read_dir(&self.dir)? {
            let entry = entry?;
            let file = entry.file_name();
            let Some(id) = file
                .to_str()
                .and_then(|s| s.strip_prefix(".pairing-"))
                .and_then(|s| s.strip_suffix(".json"))
            else {
                continue;
            };
            let valid = id.strip_suffix("_local").is_some_and(valid_name);
            let path = entry.path();
            let authenticated = valid
                && owned_private(&path, self.uid, false).is_ok()
                && fs::metadata(&path).is_ok_and(|m| m.len() <= 16384)
                && fs::read(&path)
                    .ok()
                    .and_then(|b| serde_json::from_slice::<Json>(&b).ok())
                    .is_some_and(|j| {
                        j["version"].as_u64() == Some(1)
                            && j["stream"].as_str() == Some(id)
                            && j["stage"].as_str() == Some("authenticated")
                    });
            pending.push((id.to_owned(), authenticated));
        }
        Ok(pending)
    }
    /// A "prepared" pairing record means a pairing was started but the app cannot tell whether the
    /// camera accepted it, and while one exists no new pairing is allowed. If that camera is
    /// advertising itself as unpaired right now, with the same identity, it never accepted the
    /// pairing and the record is stale. Such a record is moved aside (never deleted) into
    /// `stale-pairing/`. A record younger than five minutes may belong to a pairing in progress and
    /// is left alone.
    fn clear_stale_prepared(&self) -> Result<usize> {
        let candidates: Vec<String> = self
            .pending_pairings()?
            .into_iter()
            .filter(|(_, authenticated)| !authenticated)
            .map(|(id, _)| id)
            .collect();
        if candidates.is_empty() {
            return Ok(0);
        }
        let mut unpaired = std::collections::HashSet::new();
        for source in discover_at(&self.api()?)? {
            let Ok((_, available)) = validated_source(&source.url) else {
                continue;
            };
            if !available {
                continue;
            }
            if let Some((_, id)) = Url::parse(&source.url)?
                .query_pairs()
                .find(|(k, _)| k == "device_id")
            {
                unpaired.insert(id.to_ascii_uppercase());
            }
        }
        let _lock = self.lock()?;
        let mut moved = 0;
        for id in candidates {
            let path = self.dir.join(format!(".pairing-{id}.json"));
            if owned_private(&path, self.uid, false).is_err() {
                continue;
            }
            let old_enough = fs::metadata(&path)
                .and_then(|m| m.modified())
                .ok()
                .and_then(|t| t.elapsed().ok())
                .is_some_and(|age| age.as_secs() >= 300);
            let device = fs::read(&path)
                .ok()
                .and_then(|b| prepared_device_id(&b, &id));
            if old_enough && device.is_some_and(|d| unpaired.contains(&d)) {
                let aside = self.dir.join("stale-pairing");
                fs::create_dir_all(&aside)?;
                fs::set_permissions(&aside, fs::Permissions::from_mode(0o700))?;
                let stamp = std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map(|d| d.as_secs())
                    .unwrap_or(0);
                fs::rename(&path, aside.join(format!("{id}-{stamp}.json")))?;
                moved += 1;
            }
        }
        Ok(moved)
    }
    fn recover(&self) -> Result<()> {
        self.require_ready()?;
        let mut changed = false;
        {
            let _lock = self.lock()?;
            for (id, authenticated) in self.pending_pairings()? {
                if !authenticated {
                    continue;
                }
                let result = agent()
                    .put(format!("{}/api/homekit?id={id}", self.api()?))
                    .send_empty();
                if result.is_ok_and(|r| r.status().is_success()) {
                    changed = true;
                }
            }
            // Repair a missing enhancement after a committed physical pairing.
            let (_, cfg) = self.config()?;
            let streams = get_map(&cfg, "streams")?;
            let names: Vec<String> = streams
                .iter()
                .filter_map(|(k, v)| {
                    let name = k.as_str()?.strip_suffix("_local")?;
                    if !valid_name(name) || streams.contains_key(key(&format!("{name}_enhanced"))) {
                        return None;
                    }
                    if !v.as_str().is_some_and(|s| s.starts_with("homekit://")) {
                        return None;
                    }
                    Some(name.to_owned())
                })
                .collect();
            for name in names {
                prepare_enhanced_recipe(&self.path(), &name, self.enhanced_recipe(&name)?)?;
                changed = true;
            }
        }
        if changed {
            self.restart()?;
        }
        Ok(())
    }
    fn start_and_recover(&self) -> Result<()> {
        self.start()?;
        self.recover()?;
        self.apple_resume();
        Ok(())
    }
    fn cameras(&self) -> Result<Json> {
        let (_, cfg) = self.config()?;
        let m = get_map(&cfg, "streams")?;
        let cameras: Vec<Json> = m.keys().filter_map(|k| {
            let n = k.as_str()?.strip_suffix("_local")?;
            if !valid_name(n) { return None; }
            Some(json!({"name":n,"enhanced":m.contains_key(key(&format!("{n}_enhanced"))),"imported":m.get(key(&format!("{n}_local"))).and_then(Value::as_str).is_some_and(|s|s.starts_with("rtsp://"))}))
        }).collect();
        Ok(json!(cameras))
    }
    fn onboarding_capabilities() -> Json {
        let container = std::env::var("NETATMO_INSTALLATION").as_deref() == Ok("container")
            || Path::new("/.dockerenv").exists()
            || Path::new("/run/.containerenv").exists();
        let adapter = match std::fs::read_dir("/sys/class/bluetooth") {
            Ok(entries) => {
                if entries
                    .filter_map(std::result::Result::ok)
                    .any(|e| e.file_name().to_string_lossy().starts_with("hci"))
                {
                    "present"
                } else if container {
                    "unknown"
                } else {
                    "absent"
                }
            }
            Err(_) => "unknown",
        };
        json!({"installation":if container {"container"} else {"native"},
            "adapter":adapter,"systemBusVisible":Path::new("/run/dbus/system_bus_socket").exists(),
            "helper":bluetooth_socket().exists(),"power":"unknown","access":"unverified","secureProvisioning":false,"usbProvisioning":false})
    }
    fn state(&self) -> Result<Json> {
        Ok(
            json!({"native":true,"onboarding":Self::onboarding_capabilities(),"architecture":std::env::consts::ARCH,"installed":true,
            "docker":false,"image":self.bin.join("go2rtc").is_file(),
            "running":self.ready(),"appleRunning":self.apple_running(),"applePublished":self.apple_config().as_ref().and_then(Self::apple_port).is_some(),
            "cameras":self.cameras()?,"pendingPairings":self.pending_pairings()?.len(),"release":"native-preview","publicReleaseBlocked":true,"ports":self.ports()?}),
        )
    }
    /// Observe real media: decoded video frames and decoded audio from the local RTSP stream.
    /// Pairing, configuration or a producer object alone never counts as success.
    /// Uses the bundled ffmpeg only; ffprobe is not shipped.
    fn verify_media(&self, body: &[u8]) -> Result<Json> {
        let req: NameRequest =
            serde_json::from_slice(body).map_err(|_| error("Invalid camera name"))?;
        check_name(&req.name)?;
        self.require_ready()?;
        let ports = self.ports()?;
        let url = format!("rtsp://127.0.0.1:{}/{}_local", ports.rtsp, req.name);
        let video = {
            let url = url.clone();
            std::thread::spawn(move || probe_media(&url, "v"))
        };
        let audio = probe_media(&url, "a");
        let video = video.join().unwrap_or(None);
        Ok(json!({"video":video,"audio":audio,"timedOut":video.is_none() && audio.is_none()}))
    }
    fn p010_light(&self, body: &[u8]) -> Result<Json> {
        #[derive(Deserialize)]
        #[serde(deny_unknown_fields)]
        struct LightRequest {
            name: String,
            enabled: Option<bool>,
        }
        let req: LightRequest =
            serde_json::from_slice(body).map_err(|_| error("Invalid monitoring light request"))?;
        check_name(&req.name)?;
        self.require_ready()?;
        let _lock = self.lock()?;
        let (_, cfg) = self.config()?;
        let stream = get_map(&cfg, "streams")?
            .get(key(&format!("{}_local", req.name)))
            .ok_or_else(|| error("Camera not configured"))?;
        let values: Vec<&str> = match stream {
            Value::String(s) => vec![s],
            Value::Sequence(s) => s.iter().filter_map(Value::as_str).collect(),
            _ => vec![],
        };
        let sources: Vec<&str> = values
            .iter()
            .copied()
            .filter(|s| s.starts_with("homekit://"))
            .collect();
        let op = match req.enabled {
            None => "get",
            Some(true) => "on",
            Some(false) => "off",
        };
        let (helper, input, remote) = if sources.len() == 1 {
            (self.bin.join("go2rtc").into_os_string(), sources[0], false)
        } else if sources.is_empty() && values.len() == 1 && values[0].starts_with("rtsp://") {
            (std::env::var_os("WELCOME_LOCAL_LED_ADAPTER").ok_or_else(|| error("Monitoring light is managed by the original controller; no control adapter configured"))?, values[0], true)
        } else {
            return Err(error("Camera control source is ambiguous"));
        };
        if !Path::new(&helper).is_absolute() {
            return Err(error("Camera control helper must use an absolute path"));
        }
        let mut command = Process::new(helper);
        if !remote {
            // The HomeKit light helper is a sub-command of the media engine binary.
            command.arg("camera-led");
        }
        command.arg(op);
        if remote {
            command.arg(&req.name);
        }
        let mut child = command
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|_| error("Camera control helper unavailable"))?;
        if let Some(mut stdin) = child.stdin.take() {
            stdin
                .write_all(input.as_bytes())
                .map_err(|_| error("Camera control input failed"))?;
        }
        // Bounded wait without an external timeout binary (absent from scratch images).
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(25);
        loop {
            match child.try_wait() {
                Ok(Some(_)) => break,
                Ok(None) if std::time::Instant::now() < deadline => {
                    std::thread::sleep(std::time::Duration::from_millis(50));
                }
                _ => {
                    let _ = child.kill();
                    let _ = child.wait();
                    return Err(error("Camera control timed out"));
                }
            }
        }
        let result = child
            .wait_with_output()
            .map_err(|_| error("Camera control failed"))?;
        let status = match result.stdout.as_slice() {
            b"0\n" => false,
            b"1\n" => true,
            _ => {
                return Err(error(
                    "Camera did not return a verified monitoring light state",
                ));
            }
        };
        if !result.status.success() || req.enabled.is_some_and(|v| v != status) {
            return Err(error("Camera did not confirm monitoring light change"));
        }
        Ok(json!({"enabled":status}))
    }
    fn reconnect(&self, body: &[u8]) -> Result<Json> {
        self.require_ready()?;
        let req: NameRequest =
            serde_json::from_slice(body).map_err(|_| error("Invalid camera selection"))?;
        check_name(&req.name)?;
        let raw = format!("{}_local", req.name);
        let lock = self.lock()?;
        let (old, mut cfg) = self.config()?;
        let discovered: Vec<_> = discover_at(&self.api()?)?
            .into_iter()
            .filter(|s| configured_device_name(&cfg, &s.url).as_deref() == Some(&req.name))
            .collect();
        let [camera] = discovered.as_slice() else {
            return Err(error(
                "Discovery did not identify one matching camera. Try Find cameras again",
            ));
        };
        let matches = |value: &Value| {
            value
                .as_str()
                .and_then(|url| relocated_homekit(url, &camera.url))
        };
        let stream = get_map_mut(&mut cfg, "streams")?
            .get_mut(key(&raw))
            .ok_or_else(|| error("Saved camera is missing"))?;
        let source = match stream {
            Value::Sequence(items) => {
                let mut candidates = items.iter_mut().filter(|v| matches(v).is_some());
                let candidate = candidates.next();
                if candidates.next().is_some() {
                    None
                } else {
                    candidate
                }
            }
            value => Some(value),
        }
        .ok_or_else(|| error("Saved camera authorization is ambiguous"))?;
        let relocated =
            matches(source).ok_or_else(|| error("Saved HomeKit authorization is incomplete"))?;
        let moved = source.as_str() != Some(&relocated);
        if moved {
            *source = key(&relocated);
            save(&self.path(), &old, &cfg)?;
        }
        drop(lock);
        self.activate_homekit(&raw, moved.then_some(old))?;
        self.state()
    }

    fn activate_homekit(&self, raw: &str, previous: Option<Vec<u8>>) -> Result<()> {
        let verified = (|| -> Result<bool> {
            if previous.is_some() {
                self.restart()?;
            }
            let response =
                get_json_at(&self.api()?, &format!("/api/homekit/accessories?id={raw}"))?;
            Ok(response["accessories"]
                .as_array()
                .is_some_and(|items| !items.is_empty()))
        })();
        if matches!(verified, Ok(true)) {
            return Ok(());
        }
        if let Some(old) = previous {
            let lock = self.lock()?;
            let (current, _) = self.config()?;
            let original = serde_yaml::from_slice(&old)?;
            save(&self.path(), &current, &original)?;
            drop(lock);
            self.restart().map_err(|_| {
                error("Previous configuration restored. Restart the camera service")
            })?;
        }
        Err(error(
            "Camera could not verify the supplied HomeKit authorization",
        ))
    }

    fn import_homekit(&self, body: &[u8]) -> Result<Json> {
        self.require_ready()?;
        let req: HomeKitImport =
            serde_json::from_slice(body).map_err(|_| error("Invalid HomeKit import request"))?;
        if !req.confirmed {
            return Err(error("Confirm permission to use this pairing"));
        }
        check_name(&req.name)?;
        let lock = self.lock()?;
        let (old, mut cfg) = self.config()?;
        let candidates: Vec<_> = discover_at(&self.api()?)?
            .into_iter()
            .filter(|s| {
                validated_source(&s.url).is_ok_and(|(ip, available)| ip == req.ip && !available)
            })
            .collect();
        let [camera] = candidates.as_slice() else {
            return Err(error(
                "Discovery did not identify one paired camera at that address",
            ));
        };
        if configured_device_name(&cfg, &camera.url).is_some() {
            return Err(error("This camera already has saved authorization"));
        }
        if req.url.len() > 1024 || req.url.chars().any(|c| c.is_whitespace() || c.is_control()) {
            return Err(error("Invalid authorized HomeKit source"));
        }
        let source = relocated_homekit(&req.url, &camera.url).ok_or_else(|| {
            error("Authorization must contain pairing keys for the selected camera")
        })?;
        let raw = format!("{}_local", req.name);
        let enhanced = format!("{}_enhanced", req.name);
        let streams = get_map_mut(&mut cfg, "streams")?;
        if [&req.name, &raw, &enhanced]
            .iter()
            .any(|name| streams.contains_key(key(name)))
        {
            return Err(error("Camera name already exists"));
        }
        streams.insert(key(&raw), key(&source));
        let recipe = self.enhanced_recipe(&req.name)?;
        if !recipe.is_empty() {
            streams.insert(key(&enhanced), key(&recipe));
        }
        save(&self.path(), &old, &cfg)?;
        drop(lock);
        self.activate_homekit(&raw, Some(old))?;
        self.state()
    }

    fn dispatch(&self, route: &str, body: &[u8]) -> Result<Json> {
        match route {
            "/api/bluetooth" => {
                use std::io::{BufRead, BufReader, Write};
                use std::os::unix::net::UnixStream;
                let request: Json = serde_json::from_slice(body)?;
                let mut socket = UnixStream::connect(bluetooth_socket())
                    .map_err(|_| error("Bluetooth host helper unavailable"))?;
                socket.set_read_timeout(Some(std::time::Duration::from_secs(200)))?;
                socket.set_write_timeout(Some(std::time::Duration::from_secs(5)))?;
                socket.write_all(serde_json::to_string(&request)?.as_bytes())?;
                socket.write_all(b"\n")?;
                let mut response = String::new();
                BufReader::new(socket).read_line(&mut response)?;
                let result: Json = serde_json::from_str(&response)?;
                if let Some(message) = result.get("error").and_then(serde_json::Value::as_str) {
                    return Err(error(message));
                }
                Ok(result)
            }
            "/api/remove" => self.remove_camera(body),
            "/api/reach" => self.reach(body),
            "/api/relink" => self.relink(body),
            "/api/warm" => self.warm(body),
            "/api/state" => self.state(),
            "/api/light" => self.p010_light(body),
            "/api/verify" => self.verify_media(body),
            "/api/host" => {
                // Route-selection only: connecting a UDP socket sends no packets.
                let ip = std::net::UdpSocket::bind("0.0.0.0:0")
                    .and_then(|s| s.connect("192.0.2.1:9").map(|_| s))
                    .and_then(|s| s.local_addr())
                    .map(|a| a.ip().to_string())
                    .ok();
                Ok(json!({"ip":ip}))
            }
            "/api/apple/state" => {
                let (_, cfg) = self.config()?;
                let apple = self.apple_config();
                let hk = apple
                    .as_ref()
                    .and_then(|a| a.get("homekit"))
                    .and_then(Value::as_mapping);
                let names: Vec<String> = get_map(&cfg, "streams")?
                    .keys()
                    .filter_map(Value::as_str)
                    .filter_map(|s| s.strip_suffix("_enhanced"))
                    .map(str::to_owned)
                    .collect();
                let rows: Vec<Json> = names
                    .iter()
                    .map(|n| {
                        let e = hk.and_then(|m| m.get(key(&format!("{n}_enhanced"))));
                        let paired = e
                            .and_then(|v| v.get("pairings"))
                            .and_then(Value::as_sequence)
                            .is_some_and(|p| !p.is_empty());
                        json!({"name":n,"enabled":e.is_some(),"paired":paired})
                    })
                    .collect();
                Ok(json!({"cameras":rows,"running":self.apple_running(),
                    "port":apple.as_ref().and_then(Self::apple_port)}))
            }
            "/api/apple/prepare" => {
                let req: NameRequest =
                    serde_json::from_slice(body).map_err(|_| error("Invalid camera name"))?;
                self.require_ready()?;
                let _lock = self.lock()?;
                let result = self.apple_prepare(&req.name);
                // Whatever happened, bring a service that was set up before back.
                self.apple_resume();
                result?;
                Ok(json!({"running":self.apple_running()}))
            }
            "/api/apple/qr" => {
                let req: NameRequest =
                    serde_json::from_slice(body).map_err(|_| error("Invalid camera name"))?;
                self.require_ready()?;
                let _lock = self.lock()?;
                let (uri, pin) = apple_qr_data(&self.path(), &req.name)?;
                let code = qrcode::QrCode::new(uri.as_bytes())?;
                let width = code.width();
                let pixels: Vec<bool> = code
                    .to_colors()
                    .iter()
                    .map(|c| *c == qrcode::Color::Dark)
                    .collect();
                Ok(json!({"width":width,"pixels":pixels,"pin":pin}))
            }
            "/api/versions" => Ok(json!({"versions":LOCK})),
            "/api/install" => {
                self.start_and_recover()?;
                self.state()
            }
            "/api/restart" => {
                self.restart()?;
                self.recover()?;
                self.state()
            }
            "/api/stop" => {
                self.stop()?;
                self.state()
            }
            "/api/upgrade-buffering" => Ok(json!({"updated":0})),
            "/api/reconnect" => self.reconnect(body),
            "/api/import-homekit" => self.import_homekit(body),
            "/api/discover" => {
                self.require_ready()?;
                // Hold the management lock only while reading the configuration. Network
                // discovery takes several seconds and must not block pairing or removal.
                let (cfg, api) = {
                    let _lock = self.lock()?;
                    let (_, cfg) = self.config()?;
                    (cfg, self.api()?)
                };
                let mut out = Vec::new();
                let catalog = existing_catalog();
                let own: Vec<String> = cfg
                    .get("homekit")
                    .and_then(Value::as_mapping)
                    .map(|m| {
                        m.values()
                            .filter_map(|v| v.get("device_id").and_then(Value::as_str))
                            .map(|d| d.to_ascii_uppercase())
                            .collect()
                    })
                    .unwrap_or_default();
                for s in discover_at(&api)? {
                    let Ok((ip, available)) = validated_source(&s.url) else {
                        continue;
                    };
                    let parsed = Url::parse(&s.url)?;
                    let device = parsed
                        .query_pairs()
                        .find(|(k, _)| k == "device_id")
                        .map(|(_, v)| v.into_owned());
                    if device
                        .as_deref()
                        .is_some_and(|d| own.contains(&d.to_ascii_uppercase()))
                    {
                        continue;
                    }
                    out.push(json!({
                        "name":s.name.chars().filter(|c|!c.is_control()).take(100).collect::<String>(),
                        "ip":ip,"deviceId":device,"port":parsed.port(),
                        "existing":existing_match(&s.url,&catalog).map(|(name,_)|name),
                        "configured":configured_device_name(&cfg,&s.url),
                        "moved":configured_device_name(&cfg,&s.url).is_some_and(|n| {
                            let stored = get_map(&cfg,"streams").ok()
                                .and_then(|m| m.get(key(&format!("{n}_local"))))
                                .and_then(|v| v.as_str())
                                .and_then(|u| Url::parse(u).ok())
                                .and_then(|u| u.host_str().map(str::to_owned));
                            stored.as_deref() != Some(ip.to_string().as_str())
                        }),
                        "backup":device.as_deref().and_then(|d| self.backup_for(d).map(|b| b.0)),
                        "available":available&&s.location.trim().is_empty(),"pairingStatus":if !s.location.trim().is_empty() { "unknown" } else if available { "ready" } else { "paired" }
                    }));
                }
                Ok(json!({"cameras":out}))
            }
            "/api/pair" => {
                self.require_ready()?;
                let req: NativePair =
                    serde_json::from_slice(body).map_err(|_| error("Invalid pairing request"))?;
                if !req.confirmed {
                    return Err(error("Confirm that this physical camera is ready to pair"));
                }
                let _ = self.clear_stale_prepared();
                if !self.pending_pairings()?.is_empty() {
                    return Err(error(
                        "Unfinished pairing exists. Restart the camera service to attempt recovery; do not pair again",
                    ));
                }
                {
                    let _lock = self.lock()?;
                    if req.from_discovery && req.device_id.is_none() {
                        return Err(error("Camera identity is missing. Find cameras again"));
                    }
                    if let Some(device) = req.device_id.as_deref() {
                        let mut matching = 0;
                        if !valid_device_id(device) || req.port == Some(0) {
                            return Err(error("Invalid camera identity or port"));
                        }
                        // Manual fallback must never contradict an available advertisement.
                        // When discovery finds nothing, the operator must confirm unpaired state.
                        for source in discover_at(&self.api()?)? {
                            let Ok((ip, available)) = validated_source(&source.url) else {
                                continue;
                            };
                            let parsed = Url::parse(&source.url)?;
                            let advertised = parsed
                                .query_pairs()
                                .find(|(k, _)| k == "device_id")
                                .map(|(_, v)| v.into_owned());
                            let same = advertised
                                .as_deref()
                                .is_some_and(|id| id.eq_ignore_ascii_case(device));
                            if same && ip == req.ip {
                                matching += 1;
                            }
                            if (same || ip == req.ip)
                                && (!same
                                    || ip != req.ip
                                    || parsed.port() != Some(req.port.unwrap_or(5001))
                                    || !available
                                    || !source.location.trim().is_empty())
                            {
                                return Err(error(
                                    "Manual details conflict with camera discovery, or the camera is already paired. No pairing attempted",
                                ));
                            }
                        }
                        if req.from_discovery && matching != 1 {
                            return Err(error(
                                "The selected camera could not be rediscovered. Find cameras again",
                            ));
                        }
                    }
                    pair_with_pin_recipe(
                        &self.path(),
                        &req.name,
                        Some(req.ip),
                        req.device_id,
                        req.port.unwrap_or(5001),
                        1,
                        1,
                        Some(&req.pin),
                        self.enhanced_recipe(&req.name)?,
                    )?;
                }
                self.restart().map_err(|_| error("Pairing was saved but restart failed. Do not pair again; use Restart service"))?;
                self.state()
            }
            "/api/import" => {
                let req: ImportRequest =
                    serde_json::from_slice(body).map_err(|_| error("Invalid import request"))?;
                self.import(req)
            }
            "/api/catalog-import" => {
                self.require_ready()?;
                let req: NameRequest =
                    serde_json::from_slice(body).map_err(|_| error("Invalid camera selection"))?;
                let catalog = existing_catalog();
                let (_, cfg) = self.config()?;
                let mut candidates = discover_at(&self.api()?)?
                    .into_iter()
                    .filter(|s| configured_device_name(&cfg, &s.url).is_none())
                    .filter_map(|s| existing_match(&s.url, &catalog))
                    .filter(|(name, _)| name == &req.name)
                    .filter(|(name, _)| {
                        !get_map(&cfg, "streams").is_ok_and(|streams| {
                            streams.contains_key(key(&format!("{name}_local")))
                        })
                    });
                let (name, url) = candidates
                    .next()
                    .ok_or_else(|| error("No authorized catalog stream matches discovery"))?;
                if candidates.next().is_some() {
                    return Err(error("Select one matching camera"));
                }
                self.import(ImportRequest {
                    name,
                    url,
                    confirmed: true,
                })
            }
            "/api/diagnostics" => {
                let running = self.ready();
                let streams = if running {
                    Controller::p010_stream_metrics(&get_json_at(&self.api()?, "/api/streams")?)
                } else {
                    vec![]
                };
                Ok(
                    json!({"native":true,"running":running,"streams":streams,"endToEndLatency":"Not measured"}),
                )
            }
            _ => Err(error("This operation is not enabled in the native preview")),
        }
    }

    fn import(&self, req: ImportRequest) -> Result<Json> {
        self.require_ready()?;
        if !req.confirmed {
            return Err(error("Confirm permission to view this stream"));
        }
        check_name(&req.name)?;
        let url = import_rtsp_url(&req.url)?;
        {
            let _lock = self.lock()?;
            let (old, mut cfg) = self.config()?;
            let streams = get_map_mut(&mut cfg, "streams")?;
            if [
                req.name.clone(),
                format!("{}_local", req.name),
                format!("{}_enhanced", req.name),
            ]
            .iter()
            .any(|n| streams.contains_key(key(n)))
            {
                return Err(error("Camera name already exists"));
            }
            streams.insert(key(&format!("{}_local", req.name)), key(&url));
            save(&self.path(), &old, &cfg)?;
        }
        self.restart()
            .map_err(|_| error("Stream saved; restart the camera service to use it"))?;
        self.state()
    }
}
impl Drop for NativeController {
    fn drop(&mut self) {
        let _ = self.stop();
    }
}

pub fn run_native(no_browser: bool, data: &Path) -> Result<()> {
    let controller = NativeController::new(data)?;
    if controller.start_and_recover().is_err() {
        eprintln!("Native compatibility or startup check failed. Open System and retry setup.");
    }
    serve(
        no_browser,
        |route, body| controller.dispatch(route, body),
        Some(&controller.dir),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn frigate_preloads_only_missing_enhanced_streams() {
        let mut cfg: Value = serde_yaml::from_str("streams: {door_local: raw, door_enhanced: filtered, room_enhanced: filtered}\npreload: {room_enhanced: audio}").unwrap();
        let extra: Json = serde_json::from_str(&frigate_preloads(&cfg).unwrap().unwrap()).unwrap();
        assert_eq!(
            extra,
            json!({"preload":{"door_enhanced":"video&audio=aac&audio"}})
        );
        cfg["preload"]["door_enhanced"] = key("audio");
        assert!(frigate_preloads(&cfg).unwrap().is_none());
    }
    #[test]
    fn native_recipe_has_no_system_install_path() {
        let recipe = native_enhanced("test", Path::new("/example/bin")).unwrap();
        assert!(recipe.contains(&format!("ladspa=file=/example/bin/{}:", crate::PLUGIN_FILE)));
        assert!(!recipe.contains("/opt/"));
        assert!(enhanced("test").contains("/opt/netatmo-welcome-local/"));
    }
    #[test]
    fn absent_process_cannot_own_api() {
        assert!(!child_owns_api(u32::MAX, 1984));
    }
    #[cfg(any(target_os = "linux", target_os = "macos"))]
    #[test]
    fn current_process_can_prove_owned_listener() {
        let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        assert!(child_owns_api(
            std::process::id(),
            listener.local_addr().unwrap().port()
        ));
    }
    #[test]
    fn private_lock_rejects_link_and_concurrent_owner() {
        use std::os::unix::fs::symlink;
        let dir = std::env::temp_dir().join(format!(
            "welcome-native-test-{}",
            hex(&random_bytes::<8>().unwrap())
        ));
        fs::DirBuilder::new().mode(0o700).create(&dir).unwrap();
        let uid = fs::metadata(&dir).unwrap().uid();
        let lock_path = dir.join("lock");
        let lock = private_lock(&lock_path, uid).unwrap();
        assert!(private_lock(&lock_path, uid).is_err());
        symlink(&lock_path, dir.join("link")).unwrap();
        assert!(private_lock(&dir.join("link"), uid).is_err());
        drop(lock);
        fs::remove_dir_all(dir).unwrap();
    }
}

/// Where the Bluetooth helper listens: a private per-user socket on macOS, a system path on Linux.
fn bluetooth_socket() -> std::path::PathBuf {
    if cfg!(target_os = "macos") {
        std::env::var_os("HOME")
            .map(std::path::PathBuf::from)
            .unwrap_or_default()
            .join(".welcome-local/run/bluetooth.sock")
    } else {
        std::path::PathBuf::from("/run/welcome-bluetooth/bluetooth.sock")
    }
}

#[cfg(test)]
mod apple_tests {
    use super::*;
    #[test]
    fn the_pairing_port_is_known_only_once_published() {
        let setup: Value = serde_yaml::from_str("api:\n  listen: \"127.0.0.1:1986\"\n").unwrap();
        let published: Value = serde_yaml::from_str("api:\n  listen: \":1986\"\n").unwrap();
        assert_eq!(NativeController::apple_port(&setup), None);
        assert_eq!(NativeController::apple_port(&published), Some(1986));
        assert!(!NativeController::apple_listening(1)); // nothing listens on port 1
    }
}
