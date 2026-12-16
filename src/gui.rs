//! Local desktop/browser controller for a separate, private container installation.
//! No Docker socket is mounted into a container. No shell is invoked by HTTP input.
use super::*;
#[path = "native_gui.rs"]
mod native_gui;
pub use native_gui::run_native;
use serde_json::json;
use std::{
    net::{TcpListener, UdpSocket},
    process::{Command as Process, Stdio},
    thread,
};
use tiny_http::{Header, Method, Request, Response, Server, StatusCode};

const IMAGE: &str = "netatmo-welcome-local:0.1.0-private";
const MAIN: &str = "netatmo-welcome-local-ui-preview";
const APPLE: &str = "netatmo-welcome-local-ui-apple-preview";
const DATA: &str = "/var/lib/netatmo-welcome-local";
const OWNER_LABEL: &str = "org.netatmo-welcome-local.preview.owner";
const ROLE_LABEL: &str = "org.netatmo-welcome-local.preview.role";
const HTML: &str = include_str!("ui2/index.html");
const CSS: &str = include_str!("ui2/style.css");
const JS: &str = include_str!("ui2/app.js");

#[derive(Deserialize, serde::Serialize)]
struct Installation {
    owner: String,
    image: String,
}
struct Controller {
    dir: PathBuf,
    uid: String,
    gid: String,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct PairRequest {
    name: String,
    ip: Ipv4Addr,
    pin: String,
    confirmed: bool,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct NameRequest {
    name: String,
}

// Match a physical camera by its stable HomeKit identity, not its DHCP address.
fn configured_device_name(cfg: &Value, discovery: &str) -> Option<String> {
    let target = Url::parse(discovery)
        .ok()?
        .query_pairs()
        .find(|(k, _)| k == "device_id")?
        .1
        .into_owned();
    let streams = get_map(cfg, "streams").ok()?;
    let mut matched = Vec::new();
    for (k, v) in streams {
        let Some(name) = k.as_str().and_then(|s| s.strip_suffix("_local")) else {
            continue;
        };
        if !valid_name(name) {
            continue;
        }
        let urls: Vec<&str> = match v {
            Value::String(s) => vec![s.as_str()],
            Value::Sequence(seq) => seq.iter().filter_map(Value::as_str).collect(),
            _ => Vec::new(),
        };
        if urls.into_iter().any(|s| {
            Url::parse(s).is_ok_and(|u| {
                u.scheme() == "homekit"
                    && u.query_pairs()
                        .any(|(k, v)| k == "device_id" && v.eq_ignore_ascii_case(&target))
            })
        }) {
            matched.push(name.to_owned());
        }
    }
    if matched.len() == 1 {
        matched.pop()
    } else {
        None
    }
}
// Use only the freshly discovered address and port. Retain the saved pairing identity and keys.
fn relocated_homekit(saved: &str, advertised: &str) -> Option<String> {
    validated_source(advertised).ok()?;
    let target = Url::parse(advertised).ok()?;
    let mut source = Url::parse(saved).ok()?;
    let id = target.query_pairs().find(|(k, _)| k == "device_id")?.1;
    let fields = source.query_pairs().collect::<Vec<_>>();
    if fields.iter().any(|(k, _)| {
        !matches!(
            k.as_ref(),
            "device_id" | "device_public" | "client_id" | "client_private"
        )
    }) {
        return None;
    }
    for (field, length) in [("device_public", 64), ("client_private", 128)] {
        let mut values = fields.iter().filter(|(k, _)| k == field);
        if !values
            .next()
            .is_some_and(|(_, value)| valid_hash(value, length))
            || values.next().is_some()
        {
            return None;
        }
    }
    let ids = fields
        .iter()
        .filter(|(k, _)| k == "device_id")
        .collect::<Vec<_>>();
    if source.scheme() != "homekit"
        || !source.username().is_empty()
        || source.password().is_some()
        || source.fragment().is_some()
        || !matches!(source.path(), "" | "/")
        || ids.len() != 1
        || !ids[0].1.eq_ignore_ascii_case(&id)
        || fields.iter().filter(|(k, _)| k == "client_id").count() != 1
        || !fields
            .iter()
            .any(|(k, v)| k == "client_id" && !v.is_empty())
    {
        return None;
    }
    drop(fields);
    source.set_host(target.host_str()).ok()?;
    source.set_port(target.port()).ok()?;
    Some(source.into())
}

#[cfg(test)]
#[test]
fn relocation_preserves_authorization_and_rejects_other_devices() {
    let source = format!(
        "homekit://192.168.1.10:5001?device_id=02:00:00:00:00:01&client_id=test&client_private={}&device_public={}",
        "ab".repeat(64),
        "cd".repeat(32)
    );
    let target = "homekit://192.168.1.20:5002?device_id=02:00:00:00:00:01&feature=1&status=0";
    assert_eq!(
        relocated_homekit(&source, target).unwrap(),
        source.replace("192.168.1.10:5001", "192.168.1.20:5002")
    );
    assert!(relocated_homekit(&source, &target.replace(":01&", ":02&")).is_none());
    assert!(relocated_homekit(&source, &target.replace("192.168.1.20", "8.8.8.8")).is_none());
    assert!(relocated_homekit(&source.replace("client_private", "pin"), target).is_none());
}

#[cfg(test)]
#[test]
fn camera_identity_survives_dhcp_change() {
    let cfg: Value = serde_yaml::from_str(
        "streams:\n  room_local: 'homekit://192.168.1.10:5001?device_id=02:00:00:00:00:01'\n",
    )
    .unwrap();
    assert_eq!(
        configured_device_name(
            &cfg,
            "homekit://192.168.1.20:5001?device_id=02:00:00:00:00:01"
        ),
        Some("room".into())
    );
    assert_eq!(
        configured_device_name(
            &cfg,
            "homekit://192.168.1.10:5001?device_id=02:00:00:00:00:02"
        ),
        None
    );
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ExistingAssociation {
    device_id: String,
    name: String,
    url: String,
}
fn existing_catalog() -> Vec<ExistingAssociation> {
    std::env::var("WELCOME_LOCAL_STREAM_CATALOG")
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}
fn existing_match(source: &str, catalog: &[ExistingAssociation]) -> Option<(String, String)> {
    let id = Url::parse(source)
        .ok()?
        .query_pairs()
        .find(|(k, _)| k == "device_id")?
        .1
        .into_owned();
    let mut matches = catalog
        .iter()
        .filter(|x| x.device_id.eq_ignore_ascii_case(&id));
    let item = matches.next()?;
    if matches.next().is_some() || !valid_name(&item.name) {
        return None;
    }
    Some((item.name.clone(), import_rtsp_url(&item.url).ok()?))
}
#[cfg(test)]
#[test]
fn p007_matches_identity_not_address() {
    let catalog = vec![ExistingAssociation {
        device_id: "02:00:00:00:00:01".into(),
        name: "room".into(),
        url: "rtsp://192.168.1.10:8556/room".into(),
    }];
    assert!(
        existing_match(
            "homekit://192.168.1.20:5001?device_id=02:00:00:00:00:01",
            &catalog
        )
        .is_some()
    );
    assert!(
        existing_match(
            "homekit://192.168.1.20:5001?device_id=02:00:00:00:00:02",
            &catalog
        )
        .is_none()
    );
}

fn import_rtsp_url(input: &str) -> Result<String> {
    if input.len() > 512 || input.chars().any(|c| c.is_control() || c.is_whitespace()) {
        return Err(error(
            "Enter a local RTSP address without credentials or options",
        ));
    }
    let url = Url::parse(input).map_err(|_| error("Invalid RTSP address"))?;
    let ip = url
        .host_str()
        .and_then(|s| s.parse::<Ipv4Addr>().ok())
        .ok_or_else(|| error("Use a private IPv4 address for the existing camera service"))?;
    if url.scheme() != "rtsp"
        || !ip.is_private()
        || !url.username().is_empty()
        || url.password().is_some()
        || url.query().is_some()
        || url.fragment().is_some()
        || url.port() == Some(0)
        || url.path().len() < 2
        || !url
            .path()
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'/' | b'_' | b'-' | b'.'))
    {
        return Err(error(
            "Use a private RTSP address with a simple stream path and no credentials",
        ));
    }
    Ok(url.to_string())
}
#[cfg(test)]
#[test]
fn import_restricts_sources() {
    assert!(import_rtsp_url("rtsp://192.168.1.10:8556/front_enhanced").is_ok());
    for input in [
        "file:///etc/passwd",
        "rtsp://8.8.8.8/camera",
        "rtsp://127.0.0.1/camera",
        "rtsp://user:pass@192.168.1.10/camera",
        "rtsp://192.168.1.10/camera#raw=x",
        "rtsp://192.168.1.10/camera?token=x",
    ] {
        assert!(import_rtsp_url(input).is_err());
    }
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ImportRequest {
    name: String,
    url: String,
    confirmed: bool,
}

fn command(args: &[&str]) -> Result<String> {
    // Never print stderr/stdout from Docker: errors may contain local paths or details.
    let out = Process::new("timeout")
        .arg("90s")
        .arg("docker")
        .args(args)
        .stdin(Stdio::null())
        .output()
        .map_err(|_| error("Docker or the timeout utility is unavailable"))?;
    if !out.status.success() {
        return Err(error(
            "Docker operation failed. No automatic cleanup or reset was attempted.",
        ));
    }
    String::from_utf8(out.stdout).map_err(|_| error("Invalid Docker response"))
}
fn local_docker() -> Result<()> {
    if let Some(host) = std::env::var_os("DOCKER_HOST") {
        if !host.to_string_lossy().starts_with("unix://") {
            return Err(error("Remote Docker endpoints are not supported"));
        }
    }
    let endpoint = command(&[
        "context",
        "inspect",
        "--format",
        "{{.Endpoints.docker.Host}}",
    ])?;
    if !endpoint.trim().starts_with("unix://") {
        return Err(error(
            "Only a local Unix-socket Docker context is supported",
        ));
    }
    command(&["info", "--format", "{{.ServerVersion}}"]).map(|_| ())
}
fn numeric_id(flag: &str) -> Result<String> {
    let field = match flag {
        "-u" => "Uid:",
        "-g" => "Gid:",
        _ => return Err(error("Unsupported identity query")),
    };
    #[cfg(target_os = "macos")]
    {
        // No /proc on macOS: ask the system's id tool for this process's own identity.
        let out = std::process::Command::new("/usr/bin/id")
            .arg(if flag == "-u" { "-u" } else { "-g" })
            .output()?;
        let value = String::from_utf8_lossy(&out.stdout).trim().to_owned();
        return if out.status.success()
            && !value.is_empty()
            && value.bytes().all(|b| b.is_ascii_digit())
        {
            Ok(value)
        } else {
            Err(error("Cannot determine local user identity"))
        };
    }
    #[cfg(not(target_os = "macos"))]
    let status = fs::read_to_string("/proc/self/status")?;
    #[cfg(not(target_os = "macos"))]
    status
        .lines()
        .find_map(|line| line.strip_prefix(field))
        .and_then(|line| line.split_whitespace().nth(1))
        .filter(|value| !value.is_empty() && value.bytes().all(|b| b.is_ascii_digit()))
        .map(str::to_owned)
        .ok_or_else(|| error("Cannot determine local user identity"))
}
fn valid_hash(s: &str, n: usize) -> bool {
    s.len() == n && s.bytes().all(|b| b.is_ascii_hexdigit())
}
fn valid_image(s: &str) -> bool {
    s.strip_prefix("sha256:").is_some_and(|v| valid_hash(v, 64))
}
fn private_dir(p: &Path) -> Result<()> {
    let m = fs::symlink_metadata(p)?;
    if !m.is_dir() || m.permissions().mode() & 0o077 != 0 {
        return Err(error(
            "Preview data directory must be a private, real directory",
        ));
    }
    Ok(())
}
fn private_file(p: &Path) -> Result<()> {
    let m = fs::symlink_metadata(p)?;
    if !m.is_file() || m.permissions().mode() & 0o077 != 0 {
        return Err(error("Preview ownership marker must be private"));
    }
    Ok(())
}
fn image_id() -> Result<String> {
    let s = command(&["image", "inspect", "--format", "{{.Id}}", IMAGE])?
        .trim()
        .to_owned();
    if !valid_image(&s) {
        return Err(error("Invalid local image identity"));
    }
    Ok(s)
}
// Keep protocol roles distinct; probe both transports and IPv4/IPv6 before selecting.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize)]
struct Ports {
    api: u16,
    rtsp: u16,
    webrtc: u16,
    srtp: u16,
}
impl Ports {
    fn from_config(v: &Value, apple: bool) -> Result<Self> {
        let p = Self {
            api: if apple && p008_is_published(v) {
                listen_port(v, "api", ":")?
            } else {
                listen_port(v, "api", "127.0.0.1:")?
            },
            rtsp: listen_port(v, "rtsp", "127.0.0.1:")?,
            webrtc: listen_port(v, "webrtc", if apple { "127.0.0.1:" } else { ":" })?,
            srtp: listen_port(v, "srtp", ":")?,
        };
        let a = p.values();
        if a.iter().enumerate().any(|(i, x)| a[..i].contains(x)) {
            return Err(error("Media ports must be distinct"));
        }
        Ok(p)
    }
    fn values(self) -> [u16; 4] {
        [self.api, self.rtsp, self.webrtc, self.srtp]
    }
    fn allocate(self, reserved: &[u16]) -> Result<Self> {
        let mut used = reserved.to_vec();
        let mut chosen = [0; 4];
        // Reserve the currently configured ports of later roles as well, so a fallback
        // cannot steal a free preferred port from another role.
        for (i, p) in self.values().iter().copied().enumerate() {
            let pick=std::iter::once(p).chain(20000..30000)
                .find(|candidate| !used.contains(candidate) &&
                    (*candidate==p || !self.values().contains(candidate)) && if i < 2 { port_free_loopback(*candidate) } else { port_free(*candidate) })
                .ok_or_else(||error("No free connection ports found. Close an unused application and try again."))?;
            chosen[i] = pick;
            used.push(pick);
        }
        Ok(Self {
            api: chosen[0],
            rtsp: chosen[1],
            webrtc: chosen[2],
            srtp: chosen[3],
        })
    }
    fn write(self, v: &mut Value, apple: bool) -> Result<()> {
        for (section, host, port) in [
            (
                "api",
                if apple && p008_is_published(v) {
                    ":"
                } else {
                    "127.0.0.1:"
                },
                self.api,
            ),
            ("rtsp", "127.0.0.1:", self.rtsp),
            (
                "webrtc",
                if apple { "127.0.0.1:" } else { ":" },
                self.webrtc,
            ),
            ("srtp", ":", self.srtp),
        ] {
            get_map_mut(v, section)?.insert(key("listen"), key(&format!("{host}{port}")));
        }
        Ok(())
    }
}
fn ipv6_probe<T>(result: io::Result<T>) -> bool {
    match result {
        Ok(_) => true,
        Err(e) => {
            matches!(
                e.kind(),
                io::ErrorKind::AddrNotAvailable | io::ErrorKind::Unsupported
            ) || e.raw_os_error() == Some(97)
        }
    }
}
/// (camera name, stable 24-bit id) for every camera that has a Natural stream.
pub(crate) fn natural_cameras_in(cfg: &Value) -> Result<Vec<(String, u32)>> {
    let m = get_map(cfg, "streams")?;
    let mut out = Vec::new();
    for (k, val) in m {
        if let Some(n) = k.as_str().and_then(|s| s.strip_suffix("_local"))
            && valid_name(n)
            && m.contains_key(key(&format!("{n}_natural")))
            && let Some(src) = match val {
                serde_yaml::Value::Sequence(q) => q.first().and_then(serde_yaml::Value::as_str),
                other => other.as_str(),
            }
        {
            out.push((n.to_owned(), natural_camera_id(n, src)));
        }
    }
    Ok(out)
}
/// Learning status written by each camera's engine, read as is. The page labels estimates as such:
/// they are not measured ground-truth accuracy.
pub(crate) fn natural_state_in(dir: &Path, cams: &[(String, u32)]) -> Json {
    let dir = dir.join("natural");
    let mut out = serde_json::Map::new();
    for (name, id) in cams {
        let file = dir.join(format!("{id:06x}.status.json"));
        let age = fs::metadata(&file)
            .and_then(|m| m.modified())
            .ok()
            .and_then(|t| t.elapsed().ok())
            .map(|d| d.as_secs());
        let status = fs::read_to_string(&file)
            .ok()
            .and_then(|t| serde_json::from_str::<Json>(&t).ok());
        out.insert(
            name.clone(),
            match status {
                Some(mut v) => {
                    v["status_age_s"] = json!(age);
                    v
                }
                None => json!({"engine":"natural","waiting":true}),
            },
        );
    }
    json!({"cameras":out})
}
/// Ask a camera's engine to start over or to bring back the previous fingerprint.
pub(crate) fn natural_command_in(dir: &Path, cams: &[(String, u32)], body: &[u8]) -> Result<Json> {
    #[derive(serde::Deserialize)]
    struct Req {
        name: String,
        command: String,
    }
    let req: Req = serde_json::from_slice(body).map_err(|_| error("Invalid request"))?;
    if !matches!(req.command.as_str(), "reset" | "restore") {
        return Err(error("Unknown command"));
    }
    let Some((_, id)) = cams.iter().find(|(n, _)| *n == req.name) else {
        return Err(error("This camera has no Natural stream"));
    };
    let dir = dir.join("natural");
    fs::create_dir_all(&dir)?;
    fs::write(dir.join(format!("{id:06x}.cmd")), &req.command)?;
    Ok(json!({"ok":true,"command":req.command}))
}
/// A port the engine will bind on 127.0.0.1 only (its API and RTSP listeners) is free when nothing
/// holds it on loopback. Another program bound to a different address of this machine (for example a
/// published container port on the LAN address) does not stop that, and must not stop the engine.
fn port_free_loopback(p: u16) -> bool {
    if std::net::TcpStream::connect_timeout(
        &std::net::SocketAddr::from(([127, 0, 0, 1], p)),
        std::time::Duration::from_millis(200),
    )
    .is_ok()
    {
        return false;
    }
    TcpListener::bind(("127.0.0.1", p)).is_ok() && UdpSocket::bind(("127.0.0.1", p)).is_ok()
}
fn port_free(p: u16) -> bool {
    // BSD-derived systems (macOS) let a wildcard bind succeed beside a loopback listener, so
    // also see whether anything already answers on the loopback address.
    if std::net::TcpStream::connect_timeout(
        &std::net::SocketAddr::from(([127, 0, 0, 1], p)),
        std::time::Duration::from_millis(200),
    )
    .is_ok()
    {
        return false;
    }
    // Each probe closes before the next, avoiding a dual-stack self-conflict.
    if TcpListener::bind(("0.0.0.0", p)).is_err() {
        return false;
    }
    if UdpSocket::bind(("0.0.0.0", p)).is_err() {
        return false;
    }
    if !ipv6_probe(TcpListener::bind((std::net::Ipv6Addr::UNSPECIFIED, p))) {
        return false;
    }
    ipv6_probe(UdpSocket::bind((std::net::Ipv6Addr::UNSPECIFIED, p)))
}
// Confirm the listener is actually owned by PID 1 of the inspected go2rtc
// container, not another host-network application that acquired the port.
const CHECK_SOCKET: &str = r#"set -eu
inode=$(awk -v addr="$1" '$2 == addr && $4 == "0A" {print $10; exit}' /proc/1/net/tcp)
test -n "$inode"
for fd in /proc/1/fd/*; do
    if [ "$(readlink "$fd" 2>/dev/null || true)" = "socket:[$inode]" ]; then exit 0; fi
done
exit 1"#;
fn owns_socket(id: &str, p: u16) -> bool {
    command(&[
        "exec",
        id,
        "/bin/sh",
        "-c",
        CHECK_SOCKET,
        "check-socket",
        &format!("0100007F:{p:04X}"),
    ])
    .is_ok()
}

fn p008_hap_paths() -> Value {
    Value::Sequence(vec![key("/pair-setup"), key("/pair-verify")])
}
fn p008_is_published(v: &Value) -> bool {
    v["api"]["allow_paths"] == p008_hap_paths() && listen_port(v, "api", ":").is_ok()
}
// Check the wildcard TCP listener against PID 1's actual socket descriptors.
// A different application on the same host port cannot satisfy this check.
const P008_CHECK_WILDCARD: &str = r#"set -eu
for inode in $(awk -v port="$1" '$4 == "0A" && ($2 == "00000000:" port || $2 == "00000000000000000000000000000000:" port) {print $10}' /proc/1/net/tcp /proc/1/net/tcp6 2>/dev/null); do
    for fd in /proc/1/fd/*; do
        if [ "$(readlink "$fd" 2>/dev/null || true)" = "socket:[$inode]" ]; then exit 0; fi
    done
done
exit 1"#;
fn p008_restricted_ready(id: &str, port: u16, published: bool) -> bool {
    let owned = if published {
        command(&[
            "exec",
            id,
            "/bin/sh",
            "-c",
            P008_CHECK_WILDCARD,
            "check-socket",
            &format!("{port:04X}"),
        ])
        .is_ok()
    } else {
        owns_socket(id, port)
    };
    if !owned {
        return false;
    }
    [
        "/api",
        "/api/config",
        "/api/streams",
        "/api/homekit",
        "/api/homekit/accessories",
        "/api/log",
        "/api/frame.jpeg",
        "/api/webrtc",
    ]
    .iter()
    .all(|route| {
        agent()
            .get(format!("http://127.0.0.1:{port}{route}"))
            .call()
            .is_ok_and(|res| res.status().as_u16() == 404)
    })
}
fn p008_wait_restricted(id: &str, port: u16, published: bool) -> Result<()> {
    for _ in 0..10 {
        if p008_restricted_ready(id, port, published) {
            return Ok(());
        }
        thread::sleep(Duration::from_secs(1));
    }
    Err(error("Apple Home listener or private API checks failed"))
}
fn p012_paired(path: &Path, name: &str) -> Result<bool> {
    let (_, cfg) = load(&path.with_file_name("apple.yaml"))?;
    Ok(
        cfg["homekit"][format!("{name}_enhanced").as_str()]["pairings"]
            .as_sequence()
            .is_some_and(|p| !p.is_empty()),
    )
}
fn p008_code(path: &Path, name: &str) -> Result<Json> {
    if p012_paired(path, name)? {
        return Ok(json!({"name":name,"paired":true}));
    }
    let (uri, pin) = apple_qr_data(path, name)?;
    let code = qrcode::QrCode::new(uri.as_bytes())?;
    let width = code.width();
    let pixels: Vec<bool> = code
        .to_colors()
        .iter()
        .map(|c| *c == qrcode::Color::Dark)
        .collect();
    Ok(json!({"name":name,"width":width,"pixels":pixels,"pin":pin}))
}
#[cfg(test)]
#[test]
fn p008_published_requires_hap_only() {
    let mut cfg: Value = serde_yaml::from_str(
        "api:\n  listen: ':1986'\n  allow_paths: [/pair-setup, /pair-verify]\n",
    )
    .unwrap();
    assert!(p008_is_published(&cfg));
    get_map_mut(&mut cfg, "api").unwrap().insert(
        key("allow_paths"),
        Value::Sequence(vec![key("/api/config")]),
    );
    assert!(!p008_is_published(&cfg));
}

impl Controller {
    fn new() -> Result<Self> {
        let uid = numeric_id("-u")?;
        let gid = numeric_id("-g")?;
        if uid == "0" {
            return Err(error(
                "Run the setup interface as an ordinary desktop user, never root",
            ));
        }
        let home = std::env::var_os("HOME").ok_or_else(|| error("HOME is not set"))?;
        let dir = PathBuf::from(home).join(".local/share/netatmo-welcome-local-ui-preview");
        if !dir.is_absolute() {
            return Err(error("Expected an absolute home directory"));
        }
        let text = dir.to_str().ok_or_else(|| error("Unsupported data path"))?;
        if text.contains(':') || text.contains(',') || text.chars().any(char::is_control) {
            return Err(error("Unsupported data path"));
        }
        Ok(Self { dir, uid, gid })
    }
    fn marker(&self) -> PathBuf {
        self.dir.join(".ui-installation.json")
    }
    fn installation(&self) -> Result<Option<Installation>> {
        if !self.dir.exists() && fs::symlink_metadata(&self.dir).is_err() {
            return Ok(None);
        }
        private_dir(&self.dir)?;
        private_file(&self.marker()).map_err(|_| error("Existing preview directory has no valid ownership marker. No data will be adopted or overwritten."))?;
        let i: Installation = serde_json::from_slice(&fs::read(self.marker())?)
            .map_err(|_| error("Invalid preview ownership marker"))?;
        if !valid_hash(&i.owner, 64) || !valid_image(&i.image) {
            return Err(error("Invalid preview ownership metadata"));
        }
        Ok(Some(i))
    }
    fn create_installation(&self) -> Result<Installation> {
        if let Some(i) = self.installation()? {
            return Ok(i);
        }
        let image = image_id().map_err(|_| {
            error("The pinned private image is not loaded. Build or load it before installing.")
        })?;
        fs::create_dir_all(
            self.dir
                .parent()
                .ok_or_else(|| error("Invalid data path"))?,
        )?;
        // create_dir fails on a concurrent creation or symlink; never adopt it.
        use std::os::unix::fs::DirBuilderExt;
        fs::DirBuilder::new().mode(0o700).create(&self.dir)?;
        let i = Installation {
            owner: hex(&random_bytes::<32>()?),
            image,
        };
        let mut f = OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(self.marker())?;
        f.write_all(serde_json::to_string(&i)?.as_bytes())?;
        f.sync_all()?;
        Ok(i)
    }
    fn inspect(&self, name: &str, i: &Installation, role: &str) -> Result<Option<(String, bool)>> {
        // Listing exact container name distinguishes absent from daemon failure.
        let listing = command(&[
            "ps",
            "-a",
            "--filter",
            &format!("name=^/{name}$"),
            "--format",
            "{{.ID}}",
        ])?;
        if listing.trim().is_empty() {
            return Ok(None);
        }
        let raw = command(&[
            "inspect",
            "--type",
            "container",
            "--format",
            "{{json .}}",
            name,
        ])?;
        let v: Json =
            serde_json::from_str(&raw).map_err(|_| error("Invalid container metadata"))?;
        let labels = &v["Config"]["Labels"];
        let mount = v["Mounts"].as_array().is_some_and(|ms| {
            ms.iter().any(|m| {
                m["Type"] == "bind"
                    && m["Destination"] == DATA
                    && m["Source"].as_str().is_some_and(|s| {
                        fs::canonicalize(s).ok() == fs::canonicalize(&self.dir).ok()
                    })
            })
        });
        let expected_user = format!("{}:{}", self.uid, self.gid);
        if labels[OWNER_LABEL].as_str() != Some(i.owner.as_str())
            || labels[ROLE_LABEL].as_str() != Some(role)
            || v["Image"].as_str() != Some(i.image.as_str())
            || v["Config"]["User"].as_str() != Some(expected_user.as_str())
            || v["HostConfig"]["NetworkMode"] != "host"
            || v["HostConfig"]["Privileged"] != false
            || !mount
        {
            return Err(error(
                "A container with this name does not belong to this preview. It will not be modified.",
            ));
        }
        let id = v["Id"]
            .as_str()
            .filter(|s| valid_hash(s, 64))
            .ok_or_else(|| error("Invalid container ID"))?
            .to_owned();
        let running = v["State"]["Running"]
            .as_bool()
            .ok_or_else(|| error("Unknown container state"))?;
        Ok(Some((id, running)))
    }
    fn config_path(&self, apple: bool) -> PathBuf {
        self.dir
            .join(if apple { "apple.yaml" } else { "go2rtc.yaml" })
    }
    fn ports(&self, apple: bool) -> Result<Ports> {
        Ports::from_config(&load(&self.config_path(apple))?.1, apple)
    }
    fn allocate_ports(&self, i: &Installation, apple: bool) -> Result<()> {
        let path = self.config_path(apple);
        if !apple {
            initialise(&self.dir)?;
        }
        let (old, mut cfg) = load(&path)?;
        let before = Ports::from_config(&cfg, apple)?;
        let other_path = self.config_path(!apple);
        let reserved = if other_path.exists() {
            self.ports(!apple)?.values().to_vec()
        } else {
            vec![]
        };
        let after = before.allocate(&reserved)?;
        if before == after {
            return Ok(());
        }
        // Preserve the saved camera and accessory identities. If the main RTSP
        // port changes, keep the separate Apple export's local upstream links correct.
        if !apple && before.rtsp != after.rtsp && other_path.exists() {
            if self
                .inspect(APPLE, i, "apple")?
                .is_some_and(|(_, running)| running)
            {
                return Err(error(
                    "Stop the Apple Home preview before changing the local video connection.",
                ));
            }
            let (bytes, mut v) = load(&other_path)?;
            let m = get_map_mut(&mut v, "streams")?;
            for (name, source) in m.iter_mut() {
                let n = name
                    .as_str()
                    .and_then(|s| s.strip_suffix("_enhanced"))
                    .filter(|s| valid_name(s))
                    .ok_or_else(|| error("Unexpected Apple stream; no automatic change made"))?;
                let suffix = if [before.rtsp, after.rtsp].iter().any(|p| {
                    source.as_str() == Some(format!("rtsp://127.0.0.1:{p}/{n}_local").as_str())
                }) {
                    "local"
                } else {
                    "enhanced"
                };
                let old_url = format!("rtsp://127.0.0.1:{}/{n}_{suffix}", before.rtsp);
                let new_url = format!("rtsp://127.0.0.1:{}/{n}_{suffix}", after.rtsp);
                if source.as_str() != Some(old_url.as_str())
                    && source.as_str() != Some(new_url.as_str())
                {
                    return Err(error(
                        "Unexpected Apple stream source; no automatic change made",
                    ));
                }
                *source = key(&new_url);
            }
            // Both writes use private atomic replacement; if the second write
            // fails, attempt to restore the previous Apple configuration.
            let original: Value =
                serde_yaml::from_slice(&bytes).map_err(|_| error("Invalid Apple configuration"))?;
            save(&other_path, &bytes, &v)?;
            after.write(&mut cfg, apple)?;
            if let Err(e) = save(&path, &old, &cfg) {
                if let Ok((current, _)) = load(&other_path) {
                    let _ = save(&other_path, &current, &original);
                }
                return Err(e);
            }
        } else {
            after.write(&mut cfg, apple)?;
            save(&path, &old, &cfg)?;
        }
        Ok(())
    }
    fn api_ready(&self, id: &str, apple: bool) -> bool {
        let Ok(p) = self.ports(apple) else {
            return false;
        };
        if apple && load(&self.config_path(true)).is_ok_and(|(_, v)| p008_is_published(&v)) {
            return p008_restricted_ready(id, p.api, true);
        }

        owns_socket(id, p.api)
            && get_json_at(
                &format!("http://127.0.0.1:{}", p.api),
                if apple {
                    "/api/homekit"
                } else {
                    "/api/streams"
                },
            )
            .is_ok()
    }
    fn require_ready(&self, apple: bool) -> Result<(Installation, String)> {
        let (i, id) = self.require_running(apple)?;
        if !self.api_ready(&id, apple) {
            return Err(error(
                "Camera service is not ready. Return to System and try again.",
            ));
        }
        Ok((i, id))
    }
    fn ensure(&self, i: &Installation, apple: bool) -> Result<()> {
        let (name, role) = if apple {
            (APPLE, "apple")
        } else {
            (MAIN, "main")
        };
        if let Some((id, running)) = self.inspect(name, i, role)? {
            if !running {
                let _lock = self.lock()?;
                self.allocate_ports(i, apple)?;
                command(&["start", &id])?;
            }
            return Ok(());
        }
        let _lock = self.lock()?;
        self.allocate_ports(i, apple)?;
        let volume = format!(
            "{}:{DATA}:rw,z",
            self.dir
                .to_str()
                .ok_or_else(|| error("Invalid data path"))?
        );
        let user = format!("{}:{}", self.uid, self.gid);
        let owner = format!("{OWNER_LABEL}={}", i.owner);
        let role_label = format!("{ROLE_LABEL}={role}");
        let mut args = vec![
            "run",
            "-d",
            "--pull",
            "never",
            "--name",
            name,
            "--label",
            &owner,
            "--label",
            &role_label,
            "--network",
            "host",
            "--user",
            &user,
            "--read-only",
            "--cap-drop",
            "ALL",
            "--security-opt",
            "no-new-privileges",
            "--tmpfs",
            "/tmp:rw,noexec,nosuid,nodev,size=64m",
            "--restart",
            "unless-stopped",
            "-v",
            &volume,
            &i.image,
        ];
        if apple && self.dir.join("apple-go2rtc").is_file() {
            args.extend([
                "/var/lib/netatmo-welcome-local/apple-go2rtc",
                "-config",
                "/var/lib/netatmo-welcome-local/apple.yaml",
            ]);
        } else {
            args.push(role);
        }
        command(&args)?;
        if self.inspect(name, i, role)?.is_none() {
            return Err(error("Preview container not found after start"));
        }
        Ok(())
    }
    fn require_running(&self, apple: bool) -> Result<(Installation, String)> {
        local_docker()?;
        let i = self
            .installation()?
            .ok_or_else(|| error("Install the standalone preview first"))?;
        let (name, role) = if apple {
            (APPLE, "apple")
        } else {
            (MAIN, "main")
        };
        let (id, running) = self
            .inspect(name, &i, role)?
            .ok_or_else(|| error("Preview service is not installed"))?;
        if !running {
            return Err(error("Preview service is stopped"));
        }
        Ok((i, id))
    }
    fn lock(&self) -> Result<File> {
        let lock = OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .mode(0o600)
            .open(self.dir.join(".management.lock"))?;
        lock.try_lock()
            .map_err(|_| error("Another camera operation is running"))?;
        Ok(lock)
    }
    fn wait_ready(&self, apple: bool) -> Result<()> {
        for _ in 0..15 {
            if let Ok((_, id)) = self.require_running(apple) {
                if self.api_ready(&id, apple) {
                    return Ok(());
                }
            }
            thread::sleep(Duration::from_secs(1));
        }
        Err(error(
            "The camera service did not become ready. No camera data or other application was changed. Check technical details and try again.",
        ))
    }
    fn cameras(&self) -> Result<Json> {
        if self.installation()?.is_none() || !self.dir.join("go2rtc.yaml").exists() {
            return Ok(json!([]));
        }
        let (_, v) = load(&self.dir.join("go2rtc.yaml"))?;
        let m = get_map(&v, "streams")?;
        let mut list = Vec::new();
        for k in m.keys() {
            if let Some(n) = k.as_str().and_then(|s| s.strip_suffix("_local")) {
                if valid_name(n) {
                    list.push(json!({"name":n,"enhanced":m.contains_key(key(&format!("{n}_enhanced"))),"natural":m.contains_key(key(&format!("{n}_natural"))),"enhanced_removed":m.contains_key(key(&format!("{n}_enhanced_removed"))),"imported":m.get(key(&format!("{n}_local"))).and_then(Value::as_str).is_some_and(|s|s.starts_with("rtsp://"))}));
                }
            }
        }
        Ok(json!(list))
    }
    fn natural_cameras(&self) -> Result<Vec<(String, u32)>> {
        let path = self.dir.join("go2rtc.yaml");
        if !path.exists() {
            return Ok(Vec::new());
        }
        natural_cameras_in(&load(&path)?.1)
    }
    fn natural_state(&self) -> Result<Json> {
        Ok(natural_state_in(&self.dir, &self.natural_cameras()?))
    }
    fn natural_command(&self, body: &[u8]) -> Result<Json> {
        natural_command_in(&self.dir, &self.natural_cameras()?, body)
    }
    fn state(&self) -> Result<Json> {
        let docker = local_docker().is_ok();
        let image = docker && image_id().is_ok();
        let mut running = false;
        let mut installed = false;
        let mut apple = false;
        if let Some(i) = self.installation()? {
            installed = true;
            if docker {
                running = self
                    .inspect(MAIN, &i, "main")?
                    .is_some_and(|(id, r)| r && self.api_ready(&id, false));
                apple = self
                    .inspect(APPLE, &i, "apple")?
                    .is_some_and(|(id, r)| r && self.api_ready(&id, true));
            }
        }
        Ok(
            json!({"docker":docker,"image":image,"installed":installed,"running":running,"appleRunning":apple,"applePublished":load(&self.config_path(true)).is_ok_and(|(_,v)|p008_is_published(&v)),"cameras":self.cameras()?,"architecture":std::env::consts::ARCH,"release":"0.1.0-private","publicReleaseBlocked":true,"ports":self.ports(false).ok(),"applePorts":self.ports(true).ok()}),
        )
    }
    fn import_rtsp(&self, body: &[u8]) -> Result<Json> {
        let req: ImportRequest =
            serde_json::from_slice(body).map_err(|_| error("Invalid import request"))?;
        if !req.confirmed {
            return Err(error("Confirm you have permission to view this stream"));
        }
        check_name(&req.name)?;
        let url = import_rtsp_url(&req.url)?;
        let (_, id) = self.require_ready(false)?;
        let path = self.config_path(false);
        {
            let _lock = self.lock()?;
            let (old, mut cfg) = load(&path)?;
            let streams = get_map_mut(&mut cfg, "streams")?;
            let raw = format!("{}_local", req.name);
            let enhanced = format!("{}_enhanced", req.name);
            if streams.contains_key(key(&raw))
                || streams.contains_key(key(&enhanced))
                || streams.contains_key(key(&req.name))
            {
                return Err(error(
                    "A camera with that name already exists. Choose another name.",
                ));
            }
            streams.insert(key(&raw), key(&url));
            save(&path, &old, &cfg)?;
            command(&["restart", &id])
                .map_err(|_| error("Stream saved. Restart the local camera service to use it."))?;
        }
        self.wait_ready(false)?;
        self.state()
    }
    fn bulk_existing(&self) -> Result<Json> {
        let (_, id) = self.require_ready(false)?;
        let catalog = existing_catalog();
        let sources = discover_at(&format!("http://127.0.0.1:{}", self.ports(false)?.api))?;
        let path = self.config_path(false);
        let mut added = 0;
        {
            let _lock = self.lock()?;
            let (old, mut cfg) = load(&path)?;
            let mut candidates = Vec::new();
            for s in sources {
                if configured_device_name(&cfg, &s.url).is_some() {
                    continue;
                }
                if let Some(pair) = existing_match(&s.url, &catalog) {
                    candidates.push(pair);
                }
            }
            let streams = get_map_mut(&mut cfg, "streams")?;
            for (name, url) in candidates {
                let raw = format!("{name}_local");
                let enhanced = format!("{name}_enhanced");
                if streams.contains_key(key(&raw))
                    || streams.contains_key(key(&enhanced))
                    || streams.contains_key(key(&name))
                {
                    continue;
                }
                if streams.values().any(|v| v.as_str() == Some(url.as_str())) {
                    continue;
                }
                streams.insert(key(&raw), key(&url));
                added += 1;
            }
            if added > 0 {
                save(&path, &old, &cfg)?;
                command(&["restart", &id]).map_err(|_| {
                    error("Streams saved; restart the local camera service to use them.")
                })?;
            }
        }
        self.wait_ready(false)?;
        self.state()
    }

    fn p008_apple_all(&self) -> Result<Json> {
        let (i, _) = self.require_ready(false)?;
        let main_path = self.config_path(false);
        let apple_path = self.config_path(true);
        let cameras = self.cameras()?;
        let names: Vec<String> = cameras
            .as_array()
            .ok_or_else(|| error("Camera list unavailable"))?
            .iter()
            .filter_map(|c| {
                c["name"]
                    .as_str()
                    .filter(|n| valid_name(n))
                    .map(str::to_owned)
            })
            .collect();
        if names.is_empty() {
            return Err(error("Connect a camera first"));
        }
        let mut changed = false;
        {
            let _lock = self.lock()?;
            for name in &names {
                let already = if apple_path.exists() {
                    let (_, cfg) = load(&apple_path)?;
                    let exists =
                        get_map(&cfg, "homekit")?.contains_key(key(&format!("{name}_enhanced")));
                    if p008_is_published(&cfg) && !exists {
                        return Err(error(
                            "Return Apple Home to local setup mode before adding more cameras",
                        ));
                    }
                    exists
                } else {
                    false
                };
                if !already {
                    apple_enable(&main_path, name)?;
                    changed = true;
                }
            }
        }
        if let Some((id, true)) = self.inspect(APPLE, &i, "apple")? {
            if changed {
                let _lock = self.lock()?;
                command(&["restart", &id])?;
            }
        } else {
            self.ensure(&i, true)?;
        }
        self.wait_ready(true)?;
        let _lock = self.lock()?;
        let mut codes = Vec::new();
        for name in names {
            codes.push(p008_code(&main_path, &name)?);
        }
        Ok(json!({"codes":codes}))
    }
    fn p008_apple_publish(&self) -> Result<Json> {
        let (_, id) = self.require_ready(true)?;
        let _lock = self.lock()?;
        let path = self.config_path(true);
        let (old, original) = load(&path)?;
        if p008_is_published(&original) {
            return Ok(json!({"published":true}));
        }
        let port = listen_port(&original, "api", "127.0.0.1:")?;
        let names = get_map(&original, "homekit")?;
        if names.is_empty() {
            return Err(error("Prepare camera setup codes first"));
        }
        for k in names.keys() {
            let name = k
                .as_str()
                .and_then(|v| v.strip_suffix("_enhanced"))
                .filter(|v| valid_name(v))
                .ok_or_else(|| error("Unexpected Apple camera identity"))?;
            // Validate and cache every setup code while management is local.
            if !p012_paired(&self.config_path(false), name)? {
                apple_qr_data(&self.config_path(false), name)?;
            }
        }
        let mut staged = original.clone();
        get_map_mut(&mut staged, "api")?.insert(key("allow_paths"), p008_hap_paths());
        // First verify the pinned binary honors the allowlist on loopback.
        // Do not open the LAN listener if the local negative tests fail.
        let result = (|| -> Result<()> {
            save(&path, &old, &staged)?;
            command(&["restart", &id])?;
            p008_wait_restricted(&id, port, false)?;
            let (bytes, mut live) = load(&path)?;
            get_map_mut(&mut live, "api")?.insert(key("listen"), key(&format!(":{port}")));
            save(&path, &bytes, &live)?;
            command(&["restart", &id])?;
            p008_wait_restricted(&id, port, true)?;
            Ok(())
        })();
        if result.is_err() {
            // Fail closed: stop only the owned Apple accessory container,
            // restore the loopback configuration, then restart in local mode.
            let stopped = command(&["stop", &id]).is_ok();
            let restored = load(&path)
                .and_then(|(current, _)| save(&path, &current, &original))
                .is_ok();
            if stopped && restored {
                let _ = command(&["start", &id]);
                return Err(error(
                    "Apple Home publication failed safety checks. Local setup configuration restored.",
                ));
            }
            return Err(error(
                "Apple Home safety check failed and automatic recovery was incomplete. Stop the Welcome Local Apple accessory service before continuing.",
            ));
        }
        Ok(json!({"published":true}))
    }
    fn p008_apple_local(&self) -> Result<Json> {
        let (_, id) = self.require_running(true)?;
        let _lock = self.lock()?;
        let path = self.config_path(true);
        let (old, mut cfg) = load(&path)?;
        if p008_is_published(&cfg) {
            let port = listen_port(&cfg, "api", ":")?;
            command(&["stop", &id])?;
            let api = get_map_mut(&mut cfg, "api")?;
            api.insert(key("listen"), key(&format!("127.0.0.1:{port}")));
            api.remove(key("allow_paths"));
            save(&path, &old, &cfg)?;
            command(&["start", &id])?;
        }
        self.wait_ready(true)?;
        Ok(json!({"published":false}))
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
        self.require_ready(false)?;
        let _lock = self.lock()?;
        let (_, cfg) = load(&self.config_path(false))?;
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
            (
                std::env::var_os("WELCOME_LOCAL_LED_HELPER")
                    .ok_or_else(|| error("Local camera control helper is not installed"))?,
                sources[0],
                false,
            )
        } else if sources.is_empty() && values.len() == 1 && values[0].starts_with("rtsp://") {
            (std::env::var_os("WELCOME_LOCAL_LED_ADAPTER").ok_or_else(|| error("Monitoring light is managed by the original controller; no control adapter configured"))?, values[0], true)
        } else {
            return Err(error("Camera control source is ambiguous"));
        };
        if !Path::new(&helper).is_absolute() {
            return Err(error("Camera control helper must use an absolute path"));
        }
        let mut command = Process::new("timeout");
        command.args(["25s"]).arg(helper).arg(op);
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
    fn p010_stream_metrics(data: &Json) -> Vec<Json> {
        let mut rows = Vec::new();
        if let Some(map) = data.as_object() {
            for (name, stream) in map {
                if !name
                    .strip_suffix("_local")
                    .or_else(|| name.strip_suffix("_enhanced"))
                    .is_some_and(valid_name)
                {
                    continue;
                }
                let mut roles = Vec::new();
                for role in ["producers", "consumers"] {
                    if let Some(items) = stream[role].as_array() {
                        for item in items.iter().take(32) {
                            let mut safe = serde_json::Map::new();
                            safe.insert("role".into(), json!(role));
                            for field in [
                                "bytes_recv",
                                "bytes_send",
                                "packets_recv",
                                "packets_send",
                                "packets_lost",
                                "fps",
                            ] {
                                if let Some(n) = item[field].as_u64() {
                                    safe.insert(field.into(), json!(n));
                                }
                            }
                            for field in ["format_name", "protocol"] {
                                if let Some(s) = item[field].as_str().filter(|s| {
                                    matches!(
                                        *s,
                                        "rtsp"
                                            | "rtsp+tcp"
                                            | "rtsp+udp"
                                            | "homekit"
                                            | "udp"
                                            | "tcp"
                                            | "webrtc"
                                            | "ws"
                                            | "mse"
                                            | "http"
                                    )
                                }) {
                                    safe.insert(field.into(), json!(s));
                                }
                            }
                            roles.push(json!(safe));
                        }
                    }
                }
                rows.push(json!({"stream":name,"connections":roles}));
                if rows.len() >= 64 {
                    break;
                }
            }
        }
        rows
    }
    fn p010_diagnostics(&self) -> Result<Json> {
        let state = self.state()?;
        let mut rows = Vec::new();
        let mut available = false;
        if state["running"] == true {
            if let Ok(data) = get_json_at(
                &format!("http://127.0.0.1:{}", self.ports(false)?.api),
                "/api/streams",
            ) {
                available = true;
                rows = Self::p010_stream_metrics(&data);
            }
        }
        let mut upstream = Json::Null;
        if let Some(adapter) =
            std::env::var_os("WELCOME_LOCAL_LED_ADAPTER").filter(|p| Path::new(p).is_absolute())
        {
            if let Ok(out) = Process::new("timeout")
                .arg("12s")
                .arg(adapter)
                .arg("diagnostics")
                .stdin(Stdio::null())
                .stderr(Stdio::null())
                .output()
            {
                if out.status.success() && out.stdout.len() <= 262144 {
                    if let Ok(data) = serde_json::from_slice::<Json>(&out.stdout) {
                        let mut resources = serde_json::Map::new();
                        for field in ["MemoryCurrent", "CPUUsageNSec", "NRestarts"] {
                            if let Some(n) = data["resources"][field].as_u64() {
                                resources.insert(field.into(), json!(n));
                            }
                        }
                        upstream = json!({"streams":Self::p010_stream_metrics(&data["streams"]),"resources":resources});
                    }
                }
            }
        }
        Ok(
            json!({"release":"P011","running":state["running"],"appleRunning":state["appleRunning"],"applePublished":state["applePublished"],"cameraCount":state["cameras"].as_array().map_or(0,Vec::len),"streamApiAvailable":available,"streams":rows,"upstream":upstream,"endToEndLatency":"Not measured"}),
        )
    }
    fn dispatch(&self, route: &str, body: &[u8]) -> Result<Json> {
        match route {
            "/api/state" => self.state(),
            "/api/natural" => self.natural_state(),
            "/api/natural/command" => self.natural_command(body),
            "/api/light" => self.p010_light(body),
            "/api/diagnostics" => self.p010_diagnostics(),
            "/api/upgrade-buffering" => {
                let (_, id) = self.require_ready(false)?;
                let _lock = self.lock()?;
                let count = upgrade_buffering(&self.config_path(false))?;
                if count > 0 {
                    command(&["restart", &id])
                        .map_err(|_| error("Settings saved; restart camera service to apply"))?;
                }
                Ok(json!({"updated":count}))
            }
            "/api/install" => {
                if std::env::consts::ARCH != "x86_64" {
                    return Err(error("The private baseline requires Linux x86-64"));
                }
                local_docker().map_err(|_| {
                    error("Local Docker is not accessible to this user. No sudo was attempted.")
                })?;
                let i = self.create_installation()?;
                self.ensure(&i, false)?;
                self.wait_ready(false)?;
                self.state()
            }
            "/api/discover" => {
                self.require_ready(false)?;
                let _lock = self.lock()?;
                let mut out = Vec::new();
                for s in discover_at(&format!("http://127.0.0.1:{}", self.ports(false)?.api))? {
                    let (ip, available) = validated_source(&s.url)?;
                    out.push(json!({"name":s.name.chars().filter(|c|!c.is_control()).take(100).collect::<String>(),"ip":ip,"existing":existing_match(&s.url,&existing_catalog()).map(|(name,_)|name),"configured":configured_device_name(&load(&self.config_path(false))?.1,&s.url),"available":available&&s.location.trim().is_empty()}));
                }
                Ok(json!({"cameras":out}))
            }
            "/api/pair" => {
                let req: PairRequest =
                    serde_json::from_slice(body).map_err(|_| error("Invalid pairing request"))?;
                if !req.confirmed {
                    return Err(error(
                        "Explicit permission to pair this physical camera is required",
                    ));
                }
                let (_, id) = self.require_ready(false)?;
                {
                    let _lock = self.lock()?;
                    pair_with_pin(
                        &self.dir.join("go2rtc.yaml"),
                        &req.name,
                        Some(req.ip),
                        None,
                        5001,
                        1,
                        1,
                        Some(&req.pin),
                    )?;
                }
                command(&["restart",&id]).map_err(|_|error("Pairing was saved, but restart failed. Do not pair again; use Restart service."))?;
                self.wait_ready(false)?;
                self.state()
            }
            "/api/restart" => {
                let (_, id) = self.require_running(false)?;
                {
                    let _lock = self.lock()?;
                    command(&["restart", &id])?;
                }
                self.wait_ready(false)?;
                self.state()
            }
            "/api/bulk-existing" => self.bulk_existing(),
            "/api/import" => self.import_rtsp(body),
            "/api/stop" => {
                let (i, id) = self.require_running(false)?;
                let _lock = self.lock()?;
                if let Some((apple_id, true)) = self.inspect(APPLE, &i, "apple")? {
                    command(&["stop", &apple_id])?;
                }
                command(&["stop", &id])?;
                self.state()
            }
            "/api/apple/all" => self.p008_apple_all(),
            "/api/apple/publish" => self.p008_apple_publish(),
            "/api/apple/local" => self.p008_apple_local(),
            "/api/apple/prepare" => {
                let req: NameRequest =
                    serde_json::from_slice(body).map_err(|_| error("Invalid camera name"))?;
                let (i, _) = self.require_ready(false)?;
                {
                    let _lock = self.lock()?;
                    check_name(&req.name)?;
                    let apple_path = self.dir.join("apple.yaml");
                    let already = if apple_path.exists() {
                        let (_, cfg) = load(&apple_path)?;
                        if local_api(&cfg).is_err() {
                            return Err(error("This UI only supports local Apple setup mode"));
                        }
                        get_map(&cfg, "homekit")?
                            .contains_key(key(&format!("{}_enhanced", req.name)))
                    } else {
                        false
                    };
                    if !already {
                        apple_enable(&self.dir.join("go2rtc.yaml"), &req.name)?;
                    }
                }
                if let Some((id, true)) = self.inspect(APPLE, &i, "apple")? {
                    command(&["restart", &id])?;
                } else {
                    self.ensure(&i, true)?;
                }
                self.wait_ready(true)?;
                Ok(
                    json!({"message":"Experimental accessory prepared in local setup mode. Generate its QR after the Apple service is ready."}),
                )
            }
            "/api/apple/qr" => {
                let req: NameRequest =
                    serde_json::from_slice(body).map_err(|_| error("Invalid camera name"))?;
                self.require_ready(true)?;
                let _lock = self.lock()?;
                let (uri, pin) = apple_qr_data(&self.dir.join("go2rtc.yaml"), &req.name)?;
                let code = qrcode::QrCode::new(uri.as_bytes())?;
                let width = code.width();
                let pixels: Vec<bool> = code
                    .to_colors()
                    .iter()
                    .map(|c| *c == qrcode::Color::Dark)
                    .collect();
                Ok(json!({"width":width,"pixels":pixels,"pin":pin,"experimental":true}))
            }
            "/api/versions" => Ok(json!({"versions":LOCK})),
            _ => Err(error("Unknown action")),
        }
    }
}
fn header<'a>(r: &'a Request, name: &'static str) -> Option<&'a str> {
    let mut h = r.headers().iter().filter(|h| h.field.equiv(name));
    let value = h.next()?.value.as_str();
    if h.next().is_some() {
        None
    } else {
        Some(value)
    }
}
fn secure_eq(a: &str, b: &str) -> bool {
    a.len() == b.len()
        && a.bytes()
            .zip(b.bytes())
            .fold(0u8, |acc, (x, y)| acc | (x ^ y))
            == 0
}
fn respond(r: Request, status: u16, kind: &str, body: String) {
    let mut res = Response::from_string(body).with_status_code(StatusCode(status));
    for (n, v) in [
        ("Content-Type", kind),
        ("Cache-Control", "no-store"),
        ("X-Content-Type-Options", "nosniff"),
        ("Referrer-Policy", "no-referrer"),
        ("Cross-Origin-Resource-Policy", "same-origin"),
        (
            "Content-Security-Policy",
            "default-src 'none'; script-src 'self'; style-src 'self'; img-src 'self' data:; connect-src 'self'; frame-src http://127.0.0.1:*; media-src http://127.0.0.1:*; frame-ancestors 'none'; base-uri 'none'; form-action 'none'",
        ),
        ("X-Frame-Options", "DENY"),
    ] {
        res = res.with_header(
            Header::from_bytes(n.as_bytes(), v.as_bytes()).expect("fixed HTTP header"),
        );
    }
    let _ = r.respond(res);
}
fn api_response(r: Request, status: u16, j: Json) {
    respond(r, status, "application/json; charset=utf-8", j.to_string())
}
// "Approve this browser": a new browser shows a short code; a browser that is already
// trusted shows the same code and the owner allows it. No key is ever typed or copied.
struct JoinRequest {
    id: String,
    code: String,
    created: std::time::Instant,
    decision: Option<bool>,
}
static JOIN: std::sync::Mutex<Option<JoinRequest>> = std::sync::Mutex::new(None);
// Once any browser has been trusted, new browsers need approval. Before that, the first one
// to connect is trusted (like the first device that sets up a home hub).
static TRUSTED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
static TRUST_FILE: std::sync::OnceLock<PathBuf> = std::sync::OnceLock::new();

fn mark_trusted() {
    use std::sync::atomic::Ordering;
    if TRUSTED.swap(true, Ordering::SeqCst) {
        return;
    }
    if let Some(path) = TRUST_FILE.get() {
        let _ = OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(true)
            .mode(0o600)
            .open(path);
    }
}
const JOIN_TTL: Duration = Duration::from_secs(120);

fn join_live(slot: &mut Option<JoinRequest>) {
    if slot
        .as_ref()
        .is_some_and(|j| j.created.elapsed() > JOIN_TTL)
    {
        *slot = None;
    }
}

fn join_unauthenticated(route: &str, body: &[u8], token: &str) -> Result<Json> {
    let mut slot = JOIN.lock().map_err(|_| error("Unavailable"))?;
    join_live(&mut slot);
    match route {
        "/api/join/request" => {
            if slot
                .as_ref()
                .is_some_and(|j| j.created.elapsed() < Duration::from_secs(3))
            {
                return Err(error("Wait a moment and try again"));
            }
            let first = !TRUSTED.load(std::sync::atomic::Ordering::SeqCst);
            let id = hex(&random_bytes::<16>()?);
            let n = u32::from_be_bytes(random_bytes::<4>()?) % 1_000_000;
            let code = format!("{:03} {:03}", n / 1000, n % 1000);
            let decision = if first { Some(true) } else { None };
            if first {
                mark_trusted();
            }
            *slot = Some(JoinRequest {
                id: id.clone(),
                code: code.clone(),
                created: std::time::Instant::now(),
                decision,
            });
            Ok(json!({"id":id,"code":code,"expiresIn":JOIN_TTL.as_secs()}))
        }
        "/api/join/status" => {
            #[derive(Deserialize)]
            struct Req {
                id: String,
            }
            let req: Req = serde_json::from_slice(body).map_err(|_| error("Invalid request"))?;
            match slot.as_ref() {
                Some(j) if secure_eq(&j.id, &req.id) => match j.decision {
                    None => Ok(json!({"state":"pending"})),
                    Some(false) => {
                        *slot = None;
                        Ok(json!({"state":"denied"}))
                    }
                    Some(true) => {
                        *slot = None;
                        Ok(json!({"state":"approved","key":token}))
                    }
                },
                _ => Ok(json!({"state":"expired"})),
            }
        }
        _ => Err(error("Unknown endpoint")),
    }
}

fn join_authenticated(route: &str, body: &[u8]) -> Result<Json> {
    let mut slot = JOIN.lock().map_err(|_| error("Unavailable"))?;
    join_live(&mut slot);
    match route {
        "/api/join/pending" => Ok(match slot.as_ref().filter(|j| j.decision.is_none()) {
            Some(j) => json!({"request":{"code":j.code,"age":j.created.elapsed().as_secs()}}),
            None => json!({"request":null}),
        }),
        "/api/join/decide" => {
            #[derive(Deserialize)]
            struct Req {
                code: String,
                allow: bool,
            }
            let req: Req = serde_json::from_slice(body).map_err(|_| error("Invalid request"))?;
            match slot.as_mut() {
                Some(j) if j.decision.is_none() && j.code == req.code => {
                    j.decision = Some(req.allow);
                    Ok(json!({"ok":true}))
                }
                _ => Err(error("That request is no longer waiting")),
            }
        }
        _ => Err(error("Unknown endpoint")),
    }
}

fn request(
    mut r: Request,
    dispatch: &impl Fn(&str, &[u8]) -> Result<Json>,
    token: &str,
    host: &str,
    origin: &str,
) {
    if header(&r, "Host") != Some(host) {
        return api_response(r, 403, json!({"error":"Invalid host"}));
    }
    let route = r.url().to_owned();
    let method = r.method().clone();
    if method == Method::Get {
        match route.as_str() {
            "/" => return respond(r, 200, "text/html; charset=utf-8", HTML.to_owned()),
            "/style.css" => return respond(r, 200, "text/css; charset=utf-8", CSS.to_owned()),
            "/app.js" => {
                return respond(
                    r,
                    200,
                    "application/javascript; charset=utf-8",
                    JS.to_owned(),
                );
            }
            _ => {}
        }
    }
    if method == Method::Post && matches!(route.as_str(), "/api/join/request" | "/api/join/status")
    {
        if header(&r, "Origin") != Some(origin)
            || !header(&r, "Content-Type")
                .is_some_and(|v| v == "application/json" || v.starts_with("application/json;"))
        {
            return api_response(
                r,
                403,
                json!({"error":"Invalid request origin or content type"}),
            );
        }
        let mut body = Vec::new();
        if r.as_reader().take(513).read_to_end(&mut body).is_err() || body.len() > 512 {
            return api_response(r, 400, json!({"error":"Invalid request body"}));
        }
        return match join_unauthenticated(&route, &body, token) {
            Ok(j) => api_response(r, 200, j),
            Err(e) => api_response(r, 409, json!({"error":e.to_string()})),
        };
    }
    if header(&r, "X-Netatmo-Session").is_some_and(|s| secure_eq(s, token)) {
        mark_trusted();
    } else {
        return api_response(
            r,
            403,
            json!({"error":"Private setup session required. Reopen the launcher."}),
        );
    }
    let get = method == Method::Get
        && matches!(
            route.as_str(),
            "/api/state" | "/api/versions" | "/api/diagnostics"
        );
    let post = method == Method::Post
        && matches!(
            route.as_str(),
            "/api/install"
                | "/api/discover"
                | "/api/bulk-existing"
                | "/api/import"
                | "/api/reconnect"
                | "/api/catalog-import"
                | "/api/import-homekit"
                | "/api/bluetooth"
                | "/api/pair"
                | "/api/restart"
                | "/api/stop"
                | "/api/apple/all"
                | "/api/apple/publish"
                | "/api/apple/local"
                | "/api/apple/prepare"
                | "/api/apple/state"
                | "/api/apple/qr"
                | "/api/light"
                | "/api/verify"
                | "/api/remove"
                | "/api/reach"
                | "/api/warm"
                | "/api/relink"
                | "/api/join/pending"
                | "/api/join/decide"
                | "/api/host"
                | "/api/upgrade-buffering"
                | "/api/natural"
                | "/api/natural/command"
        );
    if !get && !post {
        return api_response(r, 404, json!({"error":"Unknown endpoint"}));
    }
    let mut body = Vec::new();
    if post {
        if header(&r, "Origin") != Some(origin)
            || !header(&r, "Content-Type")
                .is_some_and(|v| v == "application/json" || v.starts_with("application/json;"))
        {
            return api_response(
                r,
                403,
                json!({"error":"Invalid request origin or content type"}),
            );
        }
        let Some(n) = r.body_length() else {
            return api_response(r, 411, json!({"error":"Content length required"}));
        };
        if n > 8192 {
            return api_response(r, 413, json!({"error":"Request too large"}));
        }
        if r.as_reader().take(8193).read_to_end(&mut body).is_err() || body.len() != n {
            return api_response(r, 400, json!({"error":"Invalid request body"}));
        }
    }
    if route.starts_with("/api/join/") {
        return match join_authenticated(&route, &body) {
            Ok(j) => api_response(r, 200, j),
            Err(e) => api_response(r, 409, json!({"error":e.to_string()})),
        };
    }
    // Error messages from the existing CLI may contain system paths. Do not forward arbitrary errors.
    match dispatch(&route, &body) {
        Ok(j) => api_response(r, 200, j),
        Err(e) => {
            let message = e.to_string();
            let safe = if message.len() < 300
                && !message.contains("homekit://")
                && !message.contains("rtsp://")
                && !message.contains("client_private")
                && !message.contains("X-HM://")
                && !message.contains("/home/")
                && !message.contains("\n")
            {
                message
            } else {
                "Operation failed; private details suppressed.".to_owned()
            };
            api_response(r, 409, json!({"error":safe}));
        }
    }
    // The request and PIN are not retained, persisted or logged by this controller.
    body.fill(0);
}
pub fn run(no_browser: bool) -> Result<()> {
    let controller = Controller::new()?;
    serve(
        no_browser,
        |route, body| controller.dispatch(route, body),
        None,
    )
}
fn serve(
    no_browser: bool,
    dispatch: impl Fn(&str, &[u8]) -> Result<Json>,
    session_dir: Option<&Path>,
) -> Result<()> {
    let server = Server::http(("127.0.0.1", 1987))
        .or_else(|_| Server::http(("127.0.0.1", 0)))
        .map_err(|_| error("Could not open a local setup connection"))?;
    let addr = server
        .server_addr()
        .to_ip()
        .ok_or_else(|| error("Expected a loopback setup socket"))?;
    let host = addr.to_string();
    let origin = format!("http://{host}");
    let token = match session_dir {
        Some(dir) => persistent_token(dir)?,
        None => hex(&random_bytes::<32>()?),
    };
    let launch = format!("{origin}/#{token}");
    if let Some(dir) = session_dir {
        let trust = dir.join(".gui-trusted");
        if trust.is_file() {
            TRUSTED.store(true, std::sync::atomic::Ordering::SeqCst);
        }
        let _ = TRUST_FILE.set(trust);
        write_session_url(dir, &launch)?;
    }
    if no_browser && session_dir.is_some() {
        eprintln!(
            "Welcome Local GUI: {origin}/
Open this address or retrieve the private browser link with the built-in gui-link command."
        );
    } else if no_browser {
        // This first line is consumed privately by the optional legacy desktop shell.
        println!("{launch}");
        io::stdout().flush()?;
    } else {
        Process::new(if cfg!(target_os = "macos") {
            "open"
        } else {
            "xdg-open"
        })
        .arg(&launch)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|_| {
            error(
                "Cannot open browser; use gui --no-browser and keep its private session URL secret",
            )
        })?;
    }
    eprintln!("Private setup session running on loopback. Keep the launcher running during use.");
    if session_dir.is_some() {
        use std::sync::atomic::{AtomicBool, Ordering};
        static STOP: AtomicBool = AtomicBool::new(false);
        extern "C" fn stop(_: i32) {
            STOP.store(true, Ordering::Relaxed);
        }
        unsafe extern "C" {
            fn signal(sig: i32, handler: extern "C" fn(i32)) -> usize;
        }
        unsafe {
            signal(15, stop);
            signal(2, stop);
        }
        while !STOP.load(Ordering::Relaxed) {
            if let Some(r) = server.recv_timeout(Duration::from_millis(200))? {
                request(r, &dispatch, &token, &host, &origin);
            }
        }
        if let Some(dir) = session_dir {
            fs::remove_file(dir.join(".gui-session"))?;
        }
    } else {
        for r in server.incoming_requests() {
            request(r, &dispatch, &token, &host, &origin);
        }
    }
    Ok(())
}

/// The browser key survives restarts so a browser that was opened once through the launcher
/// stays trusted (like a remembered device). It lives in the private data directory, mode 0600.
fn persistent_token(dir: &Path) -> Result<String> {
    use std::os::unix::fs::MetadataExt;
    let path = dir.join(".gui-token");
    if let Ok(meta) = fs::symlink_metadata(&path) {
        if meta.is_file()
            && meta.permissions().mode() & 0o077 == 0
            && meta.uid() == unsafe { geteuid() }
        {
            if let Ok(value) = fs::read_to_string(&path) {
                let value = value.trim();
                if value.len() == 64 && value.bytes().all(|b| b.is_ascii_hexdigit()) {
                    return Ok(value.to_owned());
                }
            }
        }
        fs::remove_file(&path)?;
    }
    let token = hex(&random_bytes::<32>()?);
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(&path)?;
    file.write_all(token.as_bytes())?;
    file.sync_all()?;
    Ok(token)
}
unsafe extern "C" {
    fn geteuid() -> u32;
}

fn write_session_url(dir: &Path, url: &str) -> Result<()> {
    let temp = dir.join(format!(".gui-session-{}.tmp", std::process::id()));
    let target = dir.join(".gui-session");
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(&temp)?;
    file.write_all(url.as_bytes())?;
    file.write_all(b"\n")?;
    file.sync_all()?;
    fs::rename(&temp, &target)?;
    Ok(())
}

fn native_data_dir(requested: &Path, uid: u32) -> Result<PathBuf> {
    use std::os::unix::fs::MetadataExt;
    let is_owned_private_dir = fs::metadata(requested)
        .is_ok_and(|m| m.is_dir() && m.uid() == uid && m.permissions().mode() & 0o077 == 0);
    if requested != Path::new(DATA) || is_owned_private_dir {
        return Ok(requested.to_owned());
    }
    let home = PathBuf::from(std::env::var_os("HOME").ok_or_else(|| error("HOME is not set"))?);
    let base = std::env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .unwrap_or_else(|| home.join(".local/share"));
    Ok(base.join("welcome-local-native"))
}

pub fn session_link(data_dir: &Path) -> Result<String> {
    use std::os::unix::fs::MetadataExt;
    let uid: u32 = numeric_id("-u")?.parse()?;
    let dir = native_data_dir(data_dir, uid)?;
    let path = dir.join(".gui-session");
    let meta = fs::symlink_metadata(&path)?;
    if !meta.is_file() || meta.uid() != uid || meta.permissions().mode() & 0o077 != 0 {
        return Err(error("Private setup session is unavailable"));
    }
    let value = fs::read_to_string(path)?;
    let value = value.trim_end_matches('\n');
    let Some((origin, token)) = value.split_once("/#") else {
        return Err(error("Private setup session is invalid"));
    };
    if !(origin.starts_with("http://127.0.0.1:") || origin.starts_with("http://localhost:"))
        || token.len() != 64
        || !token.bytes().all(|b| b.is_ascii_hexdigit())
    {
        return Err(error("Private setup session is invalid"));
    }
    Ok(value.to_owned())
}
#[cfg(test)]
mod join_tests {
    use super::*;
    static SERIAL: std::sync::Mutex<()> = std::sync::Mutex::new(());
    #[test]
    fn approval_flow_returns_the_key_once_and_only_after_allow() {
        let _serial = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
        TRUSTED.store(true, std::sync::atomic::Ordering::SeqCst);
        let token = "a".repeat(64);
        *JOIN.lock().unwrap() = None;
        let r = join_unauthenticated("/api/join/request", b"", &token).unwrap();
        let (id, code) = (
            r["id"].as_str().unwrap().to_owned(),
            r["code"].as_str().unwrap().to_owned(),
        );
        assert_eq!(code.len(), 7);
        let status = |id: &str| {
            join_unauthenticated(
                "/api/join/status",
                format!(r#"{{"id":"{id}"}}"#).as_bytes(),
                &token,
            )
            .unwrap()
        };
        assert_eq!(status(&id)["state"], "pending");
        assert!(status(&id).get("key").is_none());
        assert_eq!(
            join_authenticated("/api/join/pending", b"").unwrap()["request"]["code"],
            code.as_str()
        );
        assert!(
            join_authenticated("/api/join/decide", br#"{"code":"000 000","allow":true}"#).is_err()
        );
        assert_eq!(status("wrong")["state"], "expired");
        join_authenticated(
            "/api/join/decide",
            format!(r#"{{"code":"{code}","allow":true}}"#).as_bytes(),
        )
        .unwrap();
        assert_eq!(status(&id)["key"], token.as_str());
        assert_eq!(
            status(&id)["state"],
            "expired",
            "the key is handed over once"
        );
    }
    #[test]
    fn first_browser_is_trusted_then_approval_is_required() {
        let _serial = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
        let token = "c".repeat(64);
        *JOIN.lock().unwrap() = None;
        TRUSTED.store(false, std::sync::atomic::Ordering::SeqCst);
        let r = join_unauthenticated("/api/join/request", b"", &token).unwrap();
        let id = r["id"].as_str().unwrap().to_owned();
        let out = join_unauthenticated(
            "/api/join/status",
            format!(r#"{{"id":"{id}"}}"#).as_bytes(),
            &token,
        )
        .unwrap();
        assert_eq!(
            out["state"], "approved",
            "the very first browser is trusted"
        );
        assert!(TRUSTED.load(std::sync::atomic::Ordering::SeqCst));
        *JOIN.lock().unwrap() = None;
        let r = join_unauthenticated("/api/join/request", b"", &token).unwrap();
        let id = r["id"].as_str().unwrap().to_owned();
        let out = join_unauthenticated(
            "/api/join/status",
            format!(r#"{{"id":"{id}"}}"#).as_bytes(),
            &token,
        )
        .unwrap();
        assert_eq!(out["state"], "pending", "later browsers need approval");
    }

    #[test]
    fn denied_requests_never_return_the_key() {
        let _serial = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
        TRUSTED.store(true, std::sync::atomic::Ordering::SeqCst);
        let token = "b".repeat(64);
        *JOIN.lock().unwrap() = None;
        let r = join_unauthenticated("/api/join/request", b"", &token).unwrap();
        let code = r["code"].as_str().unwrap_or("").to_owned();
        let id = r["id"].as_str().unwrap_or("").to_owned();
        join_authenticated(
            "/api/join/decide",
            format!(r#"{{"code":"{code}","allow":false}}"#).as_bytes(),
        )
        .unwrap();
        let out = join_unauthenticated(
            "/api/join/status",
            format!(r#"{{"id":"{id}"}}"#).as_bytes(),
            &token,
        )
        .unwrap();
        assert_eq!(out["state"], "denied");
        assert!(out.get("key").is_none());
    }
}

#[cfg(test)]
mod token_tests {
    use super::*;
    #[test]
    fn browser_key_survives_restart_and_rejects_bad_files() {
        let dir = std::env::temp_dir().join(format!("welcome-token-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let first = persistent_token(&dir).unwrap();
        assert_eq!(first.len(), 64);
        assert_eq!(
            persistent_token(&dir).unwrap(),
            first,
            "same key after restart"
        );
        let path = dir.join(".gui-token");
        assert_eq!(
            fs::metadata(&path).unwrap().permissions().mode() & 0o777,
            0o600
        );
        fs::write(&path, "not-a-key").unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o600)).unwrap();
        let replaced = persistent_token(&dir).unwrap();
        assert_ne!(replaced, "not-a-key");
        fs::set_permissions(&path, fs::Permissions::from_mode(0o644)).unwrap();
        assert_ne!(
            persistent_token(&dir).unwrap(),
            replaced,
            "group/world-readable key is discarded"
        );
        fs::remove_dir_all(&dir).unwrap();
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn loopback_ports_ignore_a_listener_on_another_address() {
        // A published container port on the LAN address must not block the loopback-only engine.
        let held = TcpListener::bind(("127.0.0.2", 0)).unwrap();
        let port = held.local_addr().unwrap().port();
        assert!(!port_free(port), "the wildcard probe sees the other address");
        assert!(port_free_loopback(port));
        let on_loopback = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        assert!(!port_free_loopback(on_loopback.local_addr().unwrap().port()));
    }
    #[test]
    fn p010_diagnostics_redacts_arbitrary_fields() {
        let data = json!({"room_local":{"producers":[{"url":"private source","protocol":"rtsp+tcp","bytes_recv":42,"medias":["private text"]}]}});
        let result = Controller::p010_stream_metrics(&data);
        let encoded = json!(result).to_string();
        assert!(encoded.contains("42"));
        assert!(encoded.contains("rtsp+tcp"));
        assert!(!encoded.contains("private"));
        assert!(!encoded.contains("url"));
    }
    #[test]
    fn session_tokens() {
        assert!(secure_eq("abc", "abc"));
        assert!(!secure_eq("abc", "abd"));
        assert!(!secure_eq("abc", "ab"));
    }
    #[test]
    fn occupied_ports_fall_back() {
        let tcp = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let blocked = tcp.local_addr().unwrap().port();
        let udp = UdpSocket::bind(("127.0.0.1", 0)).unwrap();
        let blocked_udp = udp.local_addr().unwrap().port();
        let mut cfg: Value = serde_yaml::from_str(INITIAL).unwrap();
        let p = Ports {
            api: blocked,
            rtsp: blocked_udp,
            webrtc: 8555,
            srtp: 8443,
        };
        let next = p.allocate(&[1987]).unwrap();
        assert!(!next.values().contains(&blocked));
        assert!(!next.values().contains(&blocked_udp));
        assert!(!next.values().contains(&1987));
        next.write(&mut cfg, false).unwrap();
        assert_eq!(Ports::from_config(&cfg, false).unwrap(), next);
        assert!(local_api(&cfg).unwrap().ends_with(&next.api.to_string()));
        assert!(local_rtsp(&cfg).unwrap().ends_with(&next.rtsp.to_string()));
        assert_eq!(next.allocate(&[1987]).unwrap(), next);
    }
    #[test]
    fn image_identity() {
        assert!(valid_image(&format!("sha256:{}", "a".repeat(64))));
        assert!(!valid_image("latest"));
    }
}
