mod app_cli;
#[cfg(test)]
mod bluetooth;
mod gui;
mod wifi_setup;

use clap::{Parser, Subcommand};
use serde::Deserialize;
use serde_json::Value as Json;
use serde_yaml::{Mapping, Value};
use std::{
    error::Error,
    fs::{self, File, OpenOptions},
    io::{self, Read, Write},
    net::Ipv4Addr,
    os::unix::fs::{OpenOptionsExt, PermissionsExt},
    path::{Path, PathBuf},
    process::ExitCode,
    time::Duration,
};
use url::Url;

type Result<T> = std::result::Result<T, Box<dyn Error>>;
/// File name of the DeepFilterNet LADSPA plugin next to the executable.
pub const PLUGIN_FILE: &str = if cfg!(target_os = "macos") {
    "libdeep_filter_ladspa.dylib"
} else {
    "libdeep_filter_ladspa.so"
};
/// Where the container and Linux packages install it.
pub const PLUGIN_PATH: &str = "/opt/netatmo-welcome-local/libdeep_filter_ladspa.so";
// DeepFilterNet keeps voices and removes the camera's hiss and whine on every unit, without a
// fingerprint of one camera. Make-up gain 8 (up from 2 before 0.1.29) suits phone speakers.
const FILTER: &str = "aresample=48000,aformat=channel_layouts=mono,highpass=f=150,volume=20dB,alimiter=limit=0.9:level=0,ladspa=file=/opt/netatmo-welcome-local/libdeep_filter_ladspa.so:plugin=deep_filter_mono:controls=100|-10|30|20|0|0.02,acompressor=threshold=0.035:ratio=4:attack=5:release=200:makeup=8,alimiter=limit=0.9:level=0";
const INITIAL: &str = include_str!("../config/initial.yaml");
const LOCK: &str = include_str!("../versions.lock");

#[derive(Parser)]
#[command(
    version,
    about = "Local Netatmo Welcome camera management (private preview)"
)]
struct Cli {
    #[arg(long, default_value = "/var/lib/netatmo-welcome-local")]
    data_dir: PathBuf,
    #[command(subcommand)]
    command: Command,
}
#[derive(Subcommand)]
enum Command {
    /// Container entrypoint: `gui` (browser controller), `main` (media only) or `apple`.
    #[command(hide = true)]
    Container {
        #[arg(default_value = "gui")]
        mode: String,
    },
    /// Start the standalone media service without a shell.
    Serve {
        /// Start the separate Apple Home service.
        #[arg(long)]
        apple: bool,
    },
    /// Open the optional private graphical setup controller on this Linux desktop.
    Gui {
        /// Return the private session URL for the local Tauri shell instead of opening a browser.
        #[arg(long)]
        no_browser: bool,
        /// Select the direct local Linux backend.
        #[arg(long)]
        native: bool,
        /// Run the legacy isolated container preview controller.
        #[arg(long, conflicts_with = "native")]
        container_preview: bool,
    },
    /// Print the current private loopback browser URL on explicit request.
    GuiLink,
    /// Do what the page does from a terminal, on Linux and Mac (also over SSH): list, pair, show, import, release.
    App {
        #[command(subcommand)]
        action: app_cli::Action,
    },
    /// Set up a camera's Wi-Fi over Bluetooth from the terminal (Linux and Mac), before pairing.
    WifiSetup {
        /// The Bluetooth helper's socket (found automatically; also WELCOME_BT_SOCKET).
        #[arg(long)]
        socket: Option<PathBuf>,
    },
    /// Initialise a new private data directory; never replace an existing config.
    Init,
    /// Discover eligible Netatmo cameras on the local network.
    Discover,
    /// Pair an unpaired physical camera. PIN is read from the terminal.
    Pair {
        #[arg(long)]
        name: String,
        #[arg(long)]
        ip: Option<Ipv4Addr>,
        /// Fallback only when discovery fails; requires the camera's advertised HAP ID.
        #[arg(long, requires = "ip")]
        device_id: Option<String>,
        #[arg(long, default_value_t = 5001)]
        port: u16,
        #[arg(long, default_value_t = 1)]
        status: u8,
        #[arg(long, default_value_t = 1)]
        feature: u8,
    },
    /// Add a missing enhanced stream without re-pairing (restart required).
    Repair { name: String },
    /// Update only unmodified legacy enhancement recipes; restart service afterwards.
    UpgradeBuffering,
    /// Add the Natural self-noise evaluation streams beside the existing ones; restart afterwards.
    NaturalEnable {
        /// POSIX timezone for the 01:00-04:00 night window, e.g. CET-1CEST,M3.5.0,M10.5.0/3
        #[arg(long)]
        tz: Option<String>,
    },
    /// Remove the Natural evaluation streams (learned fingerprints are kept); restart afterwards.
    NaturalDisable,
    /// List configured cameras without displaying private pairing URLs.
    Status,
    /// Check config and whether the local engine API is reachable.
    Doctor,
    /// Prepare a unique Apple Home accessory for an enhanced stream; restart required.
    AppleHomeEnable { name: String },
    /// Render a private Apple Home pairing QR in the terminal (after restart).
    AppleHomeQr { name: String },
    /// Switch the experimental Apple accessory service to HAP-only LAN access.
    AppleHomePublish,
    /// Query upstream release metadata (internet required); never install updates.
    CheckUpdates,
    /// Show the exact reference versions and hashes. No network request.
    Versions,
}

#[derive(Deserialize)]
struct Source {
    name: String,
    #[serde(default)]
    info: String,
    url: String,
    #[serde(default)]
    location: String,
}
fn error(s: &str) -> Box<dyn Error> {
    io::Error::other(s.to_owned()).into()
}
fn agent() -> ureq::Agent {
    ureq::Agent::config_builder()
        .proxy(None)
        .max_redirects(0)
        .http_status_as_error(false)
        .timeout_global(Some(Duration::from_secs(60)))
        .build()
        .into()
}
fn get_json_at(base: &str, path: &str) -> Result<Json> {
    let mut res = agent().get(format!("{base}{path}")).call().map_err(|_| {
        error("Local go2rtc API request failed; check the service. No response body printed.")
    })?;
    if res.status().as_u16() == 404 && path == "/api/discovery/homekit" {
        return Ok(serde_json::json!({"sources":[]}));
    }
    if res.status().as_u16() != 200 {
        return Err(error("Unexpected local API status"));
    }
    let body = res
        .body_mut()
        .read_to_string()
        .map_err(|_| error("Cannot read local API response"))?;
    serde_json::from_str(&body).map_err(|_| error("Unexpected local API response format"))
}
fn listen_port(v: &Value, section: &str, prefix: &str) -> Result<u16> {
    v[section]["listen"]
        .as_str()
        .and_then(|s| s.strip_prefix(prefix))
        .and_then(|s| s.parse::<u16>().ok())
        .filter(|p| *p >= 1024)
        .ok_or_else(|| error("Invalid or unsafe local listener configuration"))
}
fn local_api(v: &Value) -> Result<String> {
    Ok(format!(
        "http://127.0.0.1:{}",
        listen_port(v, "api", "127.0.0.1:")?
    ))
}
fn local_rtsp(v: &Value) -> Result<String> {
    Ok(format!(
        "rtsp://127.0.0.1:{}",
        listen_port(v, "rtsp", "127.0.0.1:")?
    ))
}
// Use the host's DNS-SD daemon when available. This avoids dependence on
// the media engine's multicast interface selection. No camera is contacted
// for pairing here, and irrelevant TXT values are never retained or logged.
fn parse_avahi_sources(output: &str) -> Vec<Source> {
    let mut found = std::collections::BTreeMap::<String, Source>::new();
    for line in output.lines() {
        let fields: Vec<&str> = line.splitn(10, ';').collect();
        if fields.len() != 10 || fields[0] != "=" || fields[2] != "IPv4" || fields[4] != "_hap._tcp"
        {
            continue;
        }
        let name = fields[3];
        let identity = name.to_ascii_lowercase();
        if !identity.contains("netatmo") || name.len() > 200 {
            continue;
        }
        let Ok(ip) = fields[7].parse::<Ipv4Addr>() else {
            continue;
        };
        let Ok(port) = fields[8].parse::<u16>() else {
            continue;
        };
        // avahi-browse's parsable output contains quoted TXT strings.
        // Reject repeated relevant keys rather than choosing an ambiguous value.
        let mut txt = std::collections::BTreeMap::<&str, &str>::new();
        let mut ambiguous = false;
        for (i, part) in fields[9].split('"').enumerate() {
            if i % 2 == 0 {
                continue;
            }
            if let Some((k, v)) = part.split_once('=') {
                if matches!(k, "ci" | "md" | "id" | "ff" | "sf") && txt.insert(k, v).is_some() {
                    ambiguous = true;
                }
            }
        }
        if ambiguous || txt.get("ci") != Some(&"17") {
            continue;
        }
        let (Some(model), Some(id), Some(feature), Some(status)) =
            (txt.get("md"), txt.get("id"), txt.get("ff"), txt.get("sf"))
        else {
            continue;
        };
        let model_lower = model.to_ascii_lowercase();
        if !model_lower.contains("welcome") && !model_lower.contains("nsc01") {
            continue;
        }
        if !valid_device_id(id) || feature.parse::<u8>().is_err() || status.parse::<u8>().is_err() {
            continue;
        }
        let url = format!("homekit://{ip}:{port}?device_id={id}&feature={feature}&status={status}");
        let Ok((_, available)) = validated_source(&url) else {
            continue;
        };
        let candidate = Source {
            name: name.to_owned(),
            info: (*model).to_owned(),
            url,
            location: String::new(),
        };
        let id = id.to_ascii_uppercase();
        // Multiple interfaces may report the same device. Prefer a paired
        // advertisement if flags disagree, so it cannot be selected to pair.
        match found.entry(id) {
            std::collections::btree_map::Entry::Vacant(e) => {
                e.insert(candidate);
            }
            std::collections::btree_map::Entry::Occupied(mut e) => {
                if !available {
                    e.insert(candidate);
                }
            }
        }
    }
    found.into_values().collect()
}
fn discover_via_avahi() -> Vec<Source> {
    let result = std::process::Command::new("timeout")
        .args([
            "--kill-after=1s",
            "8s",
            "avahi-browse",
            "-r",
            "-t",
            "-p",
            "-k",
            "_hap._tcp",
        ])
        .env("LC_ALL", "C")
        .stdin(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .output();
    match result {
        Ok(out) if out.status.success() || out.status.code() == Some(124) => {
            parse_avahi_sources(&String::from_utf8_lossy(&out.stdout))
        }
        _ => Vec::new(), // optional host utility; retain engine fallback
    }
}
// ---- macOS discovery through the system's own mDNS service (dns-sd) -------------------------
// A background program may be refused multicast access on macOS, while the system service the
// `dns-sd` tool talks to is not. The output is converted to the avahi-style lines parsed below,
// so every validation rule applies equally.
fn dns_sd_tokens(line: &str) -> Vec<String> {
    let (mut out, mut cur, mut chars) = (Vec::new(), String::new(), line.chars());
    while let Some(c) = chars.next() {
        match c {
            '\\' => {
                if let Some(n) = chars.next() {
                    cur.push(n);
                }
            }
            c if c.is_whitespace() => {
                if !cur.is_empty() {
                    out.push(std::mem::take(&mut cur));
                }
            }
            c => cur.push(c),
        }
    }
    if !cur.is_empty() {
        out.push(cur);
    }
    out
}
/// Instance names from `dns-sd -B _hap._tcp local.` output.
fn parse_dns_sd_browse(output: &str) -> Vec<String> {
    let mut names = Vec::new();
    for line in output.lines() {
        if !line.contains(" Add ") {
            continue;
        }
        let Some((_, rest)) = line.split_once("_hap._tcp.") else {
            continue;
        };
        let name = rest.trim();
        if !name.is_empty() && name.len() <= 200 && !names.iter().any(|n| n == name) {
            names.push(name.to_owned());
        }
    }
    names
}
/// (host, port, TXT map) from `dns-sd -L <name> _hap._tcp local.` output.
fn parse_dns_sd_lookup(
    output: &str,
) -> Option<(String, u16, std::collections::BTreeMap<String, String>)> {
    let mut target = None;
    let mut txt = std::collections::BTreeMap::new();
    for line in output.lines() {
        if let Some((_, rest)) = line.split_once("can be reached at ") {
            let hostport = rest.split(" (interface").next()?.trim();
            let (host, port) = hostport.rsplit_once(':')?;
            target = Some((host.to_owned(), port.parse::<u16>().ok()?));
        } else if line.starts_with(' ') || line.starts_with('\t') {
            for token in dns_sd_tokens(line) {
                if let Some((k, v)) = token.split_once('=') {
                    if matches!(k, "ci" | "md" | "id" | "ff" | "sf") {
                        txt.insert(k.to_owned(), v.to_owned());
                    }
                }
            }
        }
    }
    let (host, port) = target?;
    Some((host, port, txt))
}
/// First IPv4 address from `dns-sd -G v4 <host>` output.
fn parse_dns_sd_address(output: &str) -> Option<Ipv4Addr> {
    output
        .lines()
        .filter(|l| l.contains(" Add "))
        .find_map(|l| {
            l.split_whitespace()
                .find_map(|t| t.parse::<Ipv4Addr>().ok())
        })
}
fn dns_sd_avahi_line(
    name: &str,
    host: &str,
    ip: Ipv4Addr,
    port: u16,
    txt: &std::collections::BTreeMap<String, String>,
) -> String {
    let mut line = format!("=;en0;IPv4;{name};_hap._tcp;local;{host};{ip};{port};");
    for (k, v) in txt {
        if !v.contains('"') {
            line.push_str(&format!("\"{k}={v}\" "));
        }
    }
    line
}
#[cfg(target_os = "macos")]
fn dns_sd_run(args: &[&str], seconds: u64) -> String {
    use std::io::Read;
    let Ok(mut child) = std::process::Command::new("/usr/bin/dns-sd")
        .args(args)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::null())
        .spawn()
    else {
        return String::new();
    };
    let mut pipe = child.stdout.take();
    let reader = std::thread::spawn(move || {
        let mut buf = String::new();
        if let Some(p) = pipe.as_mut() {
            let mut bytes = Vec::new();
            let _ = p.read_to_end(&mut bytes);
            buf = String::from_utf8_lossy(&bytes).into_owned();
        }
        buf
    });
    std::thread::sleep(std::time::Duration::from_secs(seconds));
    let _ = child.kill();
    let _ = child.wait();
    reader.join().unwrap_or_default()
}
#[cfg(target_os = "macos")]
fn discover_via_dns_sd() -> Vec<Source> {
    let browse = dns_sd_run(&["-B", "_hap._tcp", "local."], 3);
    let names: Vec<String> = parse_dns_sd_browse(&browse)
        .into_iter()
        .filter(|n| n.to_ascii_lowercase().contains("netatmo"))
        .take(8)
        .collect();
    eprintln!(
        "discovery (dns-sd): {} Netatmo name(s) announced",
        names.len()
    );
    let workers: Vec<_> = names
        .into_iter()
        .map(|name| {
            std::thread::spawn(move || {
                let lookup = dns_sd_run(&["-L", &name, "_hap._tcp", "local."], 2);
                let (host, port, txt) = parse_dns_sd_lookup(&lookup)?;
                let address = dns_sd_run(&["-G", "v4", &host], 2);
                let ip = parse_dns_sd_address(&address)?;
                Some(dns_sd_avahi_line(&name, &host, ip, port, &txt))
            })
        })
        .collect();
    let text: Vec<String> = workers
        .into_iter()
        .filter_map(|w| w.join().ok().flatten())
        .collect();
    let cameras = parse_avahi_sources(&text.join("\n"));
    eprintln!(
        "discovery (dns-sd): {} resolved, {} accepted as Welcome cameras",
        text.len(),
        cameras.len()
    );
    cameras
}
#[cfg(not(target_os = "macos"))]
fn discover_via_dns_sd() -> Vec<Source> {
    Vec::new()
}
fn discover_at(base: &str) -> Result<Vec<Source>> {
    let mut local = discover_via_avahi();
    if local.is_empty() {
        local = discover_via_dns_sd();
    }
    if !local.is_empty() {
        return Ok(local);
    }
    let data = get_json_at(base, "/api/discovery/homekit")?;
    let sources: Vec<Source> = serde_json::from_value(
        data.get("sources")
            .cloned()
            .ok_or_else(|| error("Missing discovery sources"))?,
    )
    .map_err(|_| error("Unexpected discovery response"))?;
    Ok(sources
        .into_iter()
        .filter(|s| {
            let identity = format!("{} {}", s.name, s.info).to_ascii_lowercase();
            identity.contains("netatmo")
                && (identity.contains("welcome") || identity.contains("nsc01"))
                && validated_source(&s.url).is_ok()
        })
        .collect())
}
#[cfg(test)]
mod dns_sd_tests {
    use super::*;
    const BROWSE: &str = "Browsing for _hap._tcp.local.\nDATE: ---Fri 11 Dec 2026---\n10:00:00.123  ...STARTING...\nTimestamp     A/R    Flags  if Domain               Service Type         Instance Name\n10:00:00.456  Add        2   4 local.               _hap._tcp.           Netatmo Welcome G000001\n10:00:00.457  Add        2   4 local.               _hap._tcp.           Philips hue - 1A2B3C\n10:00:00.458  Add        2   5 local.               _hap._tcp.           Netatmo Welcome G000001\n";
    const LOOKUP: &str = "Lookup Netatmo Welcome G000001._hap._tcp.local\nDATE: ---x---\n10:00:01.000  Netatmo\\ Welcome\\ G000001._hap._tcp.local. can be reached at G000001.local.:5001 (interface 4)\n c#=4 ff=0 id=02:00:00:00:00:02 md=Netatmo\\ Welcome pv=1.1 s#=1 sf=1 ci=17\n";
    const ADDRESS: &str = "DATE: ---x---\nTimestamp     A/R    Flags if Hostname                  Address                                      TTL\n10:00:01.500  Add     40000  4 G000001.local.           192.168.1.100                                120\n";
    #[test]
    fn dns_sd_output_becomes_a_validated_camera() {
        let names = parse_dns_sd_browse(BROWSE);
        assert_eq!(names, ["Netatmo Welcome G000001", "Philips hue - 1A2B3C"]);
        let (host, port, txt) = parse_dns_sd_lookup(LOOKUP).unwrap();
        assert_eq!((host.as_str(), port), ("G000001.local.", 5001));
        assert_eq!(txt.get("md").map(String::as_str), Some("Netatmo Welcome"));
        let ip = parse_dns_sd_address(ADDRESS).unwrap();
        assert_eq!(ip, Ipv4Addr::new(192, 168, 1, 100));
        let line = dns_sd_avahi_line(&names[0], &host, ip, port, &txt);
        let cameras = parse_avahi_sources(&line);
        assert_eq!(cameras.len(), 1);
        assert!(
            cameras[0]
                .url
                .starts_with("homekit://192.168.1.100:5001?device_id=02:00:00:00:00:02")
        );
        assert!(cameras[0].url.contains("status=1"));
    }
    #[test]
    fn dns_sd_garbage_is_ignored() {
        assert!(parse_dns_sd_browse("nothing useful").is_empty());
        assert!(parse_dns_sd_lookup("nothing").is_none());
        assert!(parse_dns_sd_address("no address").is_none());
    }
}
#[cfg(test)]
mod avahi_discovery_tests {
    use super::*;
    #[test]
    fn displays_paired_and_unpaired_welcome_cameras_only() {
        let output = r#"+;eth0;IPv4;Netatmo-Welcome-demo1;_hap._tcp;local
=;eth0;IPv4;Netatmo-Welcome-demo1;_hap._tcp;local;camera-one.local;192.168.1.101;5001;"ci=17" "id=02:00:00:00:00:01" "md=Welcome" "sf=0" "ff=1"
=;wlan0;IPv4;Netatmo-Welcome-demo1;_hap._tcp;local;camera-one.local;192.168.1.101;5001;"ci=17" "id=02:00:00:00:00:01" "md=Welcome" "sf=0" "ff=1"
=;eth0;IPv4;Netatmo-Welcome-demo2;_hap._tcp;local;camera-two.local;192.168.1.102;5001;"ci=17" "id=02:00:00:00:00:02" "md=Welcome" "sf=3" "ff=1"
=;eth0;IPv4;Other-device;_hap._tcp;local;other.local;192.168.1.103;8080;"ci=2" "id=02:00:00:00:00:03" "md=Other" "sf=0" "ff=1""#;
        let cameras = parse_avahi_sources(output);
        assert_eq!(cameras.len(), 2);
        assert!(!validated_source(&cameras[0].url).unwrap().1);
        assert!(validated_source(&cameras[1].url).unwrap().1);
    }
    #[test]
    fn rejects_incomplete_and_duplicate_txt_metadata() {
        let output = r#"=;eth0;IPv4;Netatmo-Welcome-demo;_hap._tcp;local;camera.local;192.168.1.101;5001;"ci=17" "id=02:00:00:00:00:01" "md=Welcome" "sf=0" "sf=1" "ff=1""#;
        assert!(parse_avahi_sources(output).is_empty());
        assert!(parse_avahi_sources("invalid record").is_empty());
    }
}

fn valid_name(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 40
        && s.as_bytes()[0].is_ascii_lowercase()
        && s.bytes()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'_')
        && !s.ends_with("_local")
        && !s.ends_with("_enhanced")
}
fn check_name(s: &str) -> Result<()> {
    if valid_name(s) {
        Ok(())
    } else {
        Err(error(
            "Use a lowercase camera name of 1–40 letters, digits or underscores, starting with a letter; no reserved suffix.",
        ))
    }
}
fn valid_device_id(s: &str) -> bool {
    s.split(':').count() == 6
        && s.split(':')
            .all(|p| p.len() == 2 && p.bytes().all(|b| b.is_ascii_hexdigit()))
}
fn validated_source(raw: &str) -> Result<(Ipv4Addr, bool)> {
    let u = Url::parse(raw).map_err(|_| error("Invalid camera URL"))?;
    if u.scheme() != "homekit"
        || !u.username().is_empty()
        || u.password().is_some()
        || u.fragment().is_some()
        || !matches!(u.path(), "" | "/")
        || u.port().is_none_or(|p| p == 0)
    {
        return Err(error("Unsupported camera address"));
    }
    let ip: Ipv4Addr = u
        .host_str()
        .ok_or_else(|| error("Missing IP"))?
        .parse()
        .map_err(|_| error("Only IPv4 is supported in this preview"))?;
    if !ip.is_private() && !ip.is_link_local() {
        return Err(error(
            "Camera must use a private or link-local IPv4 address",
        ));
    }
    let mut id = false;
    let mut feature = false;
    let mut status = None;
    for (k, v) in u.query_pairs() {
        match k.as_ref() {
            "device_id" if !id && valid_device_id(&v) => id = true,
            "feature" if !feature && v.parse::<u8>().is_ok() => feature = true,
            "status" if status.is_none() => {
                status = Some(v.parse::<u8>().map_err(|_| error("Invalid HAP status"))?)
            }
            _ => return Err(error("Unexpected discovery URL field")),
        }
    }
    if !id || !feature || status.is_none() {
        return Err(error("Incomplete HomeKit discovery metadata"));
    }
    Ok((ip, status.unwrap() & 1 != 0))
}
fn normalized_pin(s: &str) -> Result<String> {
    let p: String = s.trim().chars().filter(|c| *c != '-').collect();
    if p.len() != 8 || !p.bytes().all(|b| b.is_ascii_digit()) {
        return Err(error("PIN must contain eight digits"));
    }
    Ok(p)
}
fn key(k: &str) -> Value {
    Value::String(k.to_owned())
}
fn get_map<'a>(v: &'a Value, k: &str) -> Result<&'a Mapping> {
    // The engine rewrites its file after an unpair and leaves an emptied section as null.
    static EMPTY: std::sync::OnceLock<Mapping> = std::sync::OnceLock::new();
    match v.get(k) {
        Some(Value::Null) => Ok(EMPTY.get_or_init(Mapping::new)),
        other => other
            .and_then(Value::as_mapping)
            .ok_or_else(|| error("Invalid local configuration mapping")),
    }
}
fn get_map_mut<'a>(v: &'a mut Value, k: &str) -> Result<&'a mut Mapping> {
    let m = v
        .as_mapping_mut()
        .ok_or_else(|| error("Invalid config root"))?;
    let slot = m
        .entry(key(k))
        .or_insert_with(|| Value::Mapping(Mapping::new()));
    if slot.is_null() {
        *slot = Value::Mapping(Mapping::new());
    }
    slot.as_mapping_mut()
        .ok_or_else(|| error("Invalid configuration section"))
}
fn load(path: &Path) -> Result<(Vec<u8>, Value)> {
    let m = fs::symlink_metadata(path)?;
    if !m.file_type().is_file() || m.permissions().mode() & 0o077 != 0 {
        return Err(error("Configuration must be a regular private file (0600)"));
    }
    let b = fs::read(path)?;
    let v = serde_yaml::from_slice(&b)
        .map_err(|_| error("Cannot parse private YAML; contents suppressed"))?;
    Ok((b, v))
}
fn save(path: &Path, old: &[u8], v: &Value) -> Result<()> {
    let parent = path
        .parent()
        .ok_or_else(|| error("Missing data directory"))?;
    let tmp = parent.join(".config-write.tmp");
    let bytes = serde_yaml::to_string(v).map_err(|_| error("Cannot serialise configuration"))?;
    let mut f = OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(&tmp)?;
    let result: Result<()> = (|| {
        f.write_all(bytes.as_bytes())?;
        f.sync_all()?;
        if fs::read(path)? != old {
            return Err(error("Configuration changed concurrently; no update made"));
        }
        fs::rename(&tmp, path)?;
        File::open(parent)?.sync_all()?;
        Ok(())
    })();
    if result.is_err() {
        let _ = fs::remove_file(tmp);
    }
    result
}
fn enhanced(name: &str) -> String {
    format!(
        "ffmpeg:{name}_local#video=copy#audio=opus#raw=-af {FILTER} -ar 48000 -ac 2 -max_interleave_delta 100000 -flush_packets 1 -muxdelay 0"
    )
}
/// AAC beside the Opus track, encoded only while a player asks for it. iPhone and iPad live view in
/// Frigate cannot use Opus; WebRTC and Apple Home need it.
fn aac(name: &str) -> String {
    format!("ffmpeg:{name}_enhanced#audio=aac")
}
/// The Natural camera self-noise engine (Linux container path; see docs/AMBIENT-ENGINE.md).
pub const NATURAL_PLUGIN_PATH: &str = "/opt/netatmo-welcome-local/libnatural.so";
const NATURAL_SUFFIX: &str = "_natural";
const NATURAL_REMOVED_SUFFIX: &str = "_natural_removed";
/// The camera through the same path as Natural but unprocessed (same delay, codec and gain), for fair A/B.
const NATURAL_ORIGINAL_SUFFIX: &str = "_natural_original";
/// What Voice Focus (DeepFilterNet) takes out: the camera minus its output, made by `dfn_removed_mono`.
/// What `natural-enable` keeps connected on a Voice Focus stream (the engine's own default query).
const ENHANCED_PRELOAD: &str = "video&audio=aac&audio";
const ENHANCED_REMOVED_SUFFIX: &str = "_enhanced_removed";
/// DeepFilterNet's own latency in the Voice Focus chain at 48 kHz, found by scanning for the alignment that
/// leaves the least of a voice in the difference (958 to 959 samples; 940 or 980 are clearly worse).
const DFN_ALIGN_SAMPLES: u32 = 959;
/// A stable 24-bit camera identity: the low three bytes of the HomeKit device id (a MAC address)
/// when the source carries one, otherwise a hash of the stream name. Never an IP address.
/// The id the plugin will really see. A LADSPA control is a 32-bit float and the plugin rounds it with
/// `+ 0.5`; from 2^23 up a float cannot hold the half, so an odd id comes back one higher. Making the id
/// even there keeps the recipe, the plugin's file names and the page in agreement.
pub fn natural_camera_id(name: &str, source: &str) -> u32 {
    let id = natural_camera_id_raw(name, source);
    if id >= 1 << 23 && id & 1 == 1 { id + 1 } else { id }
}
fn natural_camera_id_raw(name: &str, source: &str) -> u32 {
    let hex: String = source
        .split("device_id=")
        .nth(1)
        .and_then(|s| s.split(['&', ' ']).next())
        .unwrap_or("")
        .chars()
        .filter(char::is_ascii_hexdigit)
        .collect();
    if hex.len() >= 6
        && let Ok(v) = u32::from_str_radix(&hex[hex.len() - 6..], 16)
        && v != 0
    {
        return v;
    }
    let mut h: u32 = 0x811c9dc5;
    for b in name.bytes() {
        h = (h ^ u32::from(b)).wrapping_mul(0x0100_0193);
    }
    (h & 0x00ff_ffff) | 1
}
/// Natural audio at the camera's own level: 16 kHz in, no gain, no compressor, no high-pass beyond
/// the plugin's own subsonic filter. Controls: camera id, mode (0 natural, 1 removed noise), maximum
/// attenuation (dB), subsonic cutoff (Hz).
fn natural_recipe(name: &str, id: u32, mode: u8) -> String {
    format!(
        "ffmpeg:{name}_local#video=copy#audio=opus#raw=-af aresample=16000,aformat=channel_layouts=mono,ladspa=file={NATURAL_PLUGIN_PATH}:plugin=natural_mono:controls={id}|{mode}|30|12,aresample=48000 -ar 48000 -ac 2 -max_interleave_delta 100000 -flush_packets 1 -muxdelay 0"
    )
}
fn enhanced_removed_recipe(name: &str) -> String {
    format!(
        "ffmpeg:{name}_local#video=copy#audio=opus#raw=-af aresample=48000,aformat=channel_layouts=mono,ladspa=file={NATURAL_PLUGIN_PATH}:plugin=dfn_removed_mono:controls=20|150|{DFN_ALIGN_SAMPLES} -ar 48000 -ac 2 -max_interleave_delta 100000 -flush_packets 1 -muxdelay 0"
    )
}
fn local_source(v: &Value) -> Option<&str> {
    match v {
        Value::Sequence(seq) => seq.first().and_then(Value::as_str),
        other => other.as_str(),
    }
}
/// Add the evaluation streams `<name>_natural` (with AAC beside Opus), the diagnostic
/// `<name>_natural_removed` and the unprocessed `<name>_natural_original` (both with AAC, so a page can play them), and keep each `_natural` stream connected so it learns without a
/// viewer. Existing streams are never touched. Restart the service to apply.
pub fn natural_enable(path: &Path, tz: Option<&str>) -> Result<usize> {
    let (old, mut cfg) = load(path)?;
    let mut cams = Vec::new();
    for (k, v) in get_map(&cfg, "streams")? {
        if let Some(n) = k.as_str().and_then(|s| s.strip_suffix("_local"))
            && valid_name(n)
            && let Some(src) = local_source(v)
        {
            cams.push((n.to_owned(), natural_camera_id(n, src)));
        }
    }
    let mut has_enhanced = Vec::new();
    {
        let streams = get_map_mut(&mut cfg, "streams")?;
        for (n, id) in &cams {
            if streams.contains_key(key(&format!("{n}_enhanced"))) {
                has_enhanced.push(n.clone());
            }
            streams.insert(
                key(&format!("{n}{NATURAL_SUFFIX}")),
                Value::Sequence(vec![
                    key(&natural_recipe(n, *id, 0)),
                    key(&format!("ffmpeg:{n}{NATURAL_SUFFIX}#audio=aac")),
                ]),
            );
            streams.insert(
                key(&format!("{n}{NATURAL_REMOVED_SUFFIX}")),
                Value::Sequence(vec![
                    key(&natural_recipe(n, *id, 1)),
                    key(&format!("ffmpeg:{n}{NATURAL_REMOVED_SUFFIX}#audio=aac")),
                ]),
            );
            if streams.contains_key(key(&format!("{n}_enhanced"))) {
                streams.insert(
                    key(&format!("{n}{ENHANCED_REMOVED_SUFFIX}")),
                    Value::Sequence(vec![
                        key(&enhanced_removed_recipe(n)),
                        key(&format!("ffmpeg:{n}{ENHANCED_REMOVED_SUFFIX}#audio=aac")),
                    ]),
                );
            }
            streams.insert(
                key(&format!("{n}{NATURAL_ORIGINAL_SUFFIX}")),
                Value::Sequence(vec![
                    key(&natural_recipe(n, *id, 2)),
                    key(&format!("ffmpeg:{n}{NATURAL_ORIGINAL_SUFFIX}#audio=aac")),
                ]),
            );
        }
    }
    let root = cfg.as_mapping_mut().ok_or_else(|| error("Invalid configuration"))?;
    if !root.get(key("preload")).is_some_and(Value::is_mapping) {
        root.insert(key("preload"), Value::Mapping(Mapping::new()));
    }
    if let Some(pre) = root.get_mut(key("preload")).and_then(Value::as_mapping_mut) {
        for (n, _) in &cams {
            pre.insert(key(&format!("{n}{NATURAL_SUFFIX}")), key("audio"));
        }
        // Keep each Voice Focus stream running with its AAC leg, so a viewer who connects (iPhone and iPad
        // can only play the AAC) never waits for the converter to start and gets a player without sound.
        for (n, _) in &cams {
            if has_enhanced.contains(n) {
                pre.insert(key(&format!("{n}_enhanced")), key(ENHANCED_PRELOAD));
            }
        }
    }
    if let Some(dir) = path.parent() {
        let nd = dir.join("natural");
        fs::create_dir_all(&nd)?;
        fs::set_permissions(&nd, fs::Permissions::from_mode(0o700))?;
        if let Some(tz) = tz {
            fs::write(nd.join("timezone"), format!("{tz}\n"))?;
        }
    }
    save(path, &old, &cfg)?;
    Ok(cams.len())
}
/// Remove everything `natural_enable` added. Learned fingerprints stay on disk.
pub fn natural_disable(path: &Path) -> Result<usize> {
    let (old, mut cfg) = load(path)?;
    let mut count = 0;
    for table in ["streams", "preload"] {
        if let Some(m) = cfg.get_mut(table).and_then(Value::as_mapping_mut) {
            let drop: Vec<Value> = m
                .keys()
                .filter(|k| {
                    k.as_str()
                        .is_some_and(|s| {
                        s.ends_with(NATURAL_SUFFIX)
                            || s.ends_with(NATURAL_REMOVED_SUFFIX)
                            || s.ends_with(NATURAL_ORIGINAL_SUFFIX)
                            || s.ends_with(ENHANCED_REMOVED_SUFFIX)
                    })
                })
                .cloned()
                .collect();
            for k in drop {
                m.remove(&k);
                count += 1;
            }
        }
    }
    // The Voice Focus preload that `natural_enable` adds is ours only while it has exactly our value.
    if let Some(m) = cfg.get_mut("preload").and_then(Value::as_mapping_mut) {
        let ours: Vec<Value> = m
            .iter()
            .filter(|(k, v)| {
                k.as_str().is_some_and(|s| s.ends_with("_enhanced")) && v.as_str() == Some(ENHANCED_PRELOAD)
            })
            .map(|(k, _)| k.clone())
            .collect();
        for k in ours {
            m.remove(&k);
            count += 1;
        }
    }
    if cfg.get("preload").and_then(Value::as_mapping).is_some_and(|m| m.is_empty())
        && let Some(root) = cfg.as_mapping_mut()
    {
        root.remove(key("preload"));
    }
    if count > 0 {
        save(path, &old, &cfg)?;
    }
    Ok(count)
}
/// What a plain RTSP address hands out: AAC first, then any other track (Opus).
const RTSP_QUERY: &str = "video&audio=aac&audio";
/// Give saved setups the AAC track. Only streams this app wrote are changed, and a saved
/// `default_query` is left alone.
fn upgrade_audio(path: &Path) -> Result<usize> {
    let (old, mut cfg) = load(path)?;
    let mut count = 0;
    if let Some(rtsp) = cfg.get_mut("rtsp").and_then(Value::as_mapping_mut)
        && !rtsp.contains_key(key("default_query"))
    {
        rtsp.insert(key("default_query"), key(RTSP_QUERY));
        count += 1;
    }
    if let Some(streams) = cfg.get_mut("streams").and_then(Value::as_mapping_mut) {
        for (k, v) in streams.iter_mut() {
            let Some(name) = k.as_str().and_then(|s| s.strip_suffix("_enhanced")) else {
                continue;
            };
            if !valid_name(name) {
                continue;
            }
            let recipe = match &*v {
                Value::Sequence(seq) if seq.len() == 1 => seq[0].as_str(),
                other => other.as_str(),
            };
            let Some(recipe) = recipe.filter(|r| {
                r.split_once("ladspa=file=")
                    .and_then(|(_, rest)| rest.split_once(":plugin=deep_filter_mono:"))
                    .is_some_and(|(plugin, _)| *r == enhanced(name).replace(PLUGIN_PATH, plugin))
            }) else {
                continue;
            };
            *v = Value::Sequence(vec![key(recipe), key(&aac(name))]);
            count += 1;
        }
    }
    if count > 0 {
        save(path, &old, &cfg)?;
    }
    Ok(count)
}
fn upgrade_buffering(path: &Path) -> Result<usize> {
    let (old, mut cfg) = load(path)?;
    let streams = get_map_mut(&mut cfg, "streams")?;
    let mut count = 0;
    for (k, v) in streams.iter_mut() {
        let Some(name) = k.as_str().and_then(|s| s.strip_suffix("_enhanced")) else {
            continue;
        };
        if !valid_name(name) {
            continue;
        }
        let new = enhanced(name);
        let previous = new
            .strip_suffix(" -max_interleave_delta 100000 -flush_packets 1 -muxdelay 0")
            .unwrap();
        if v.as_str() == Some(previous) {
            *v = key(&new);
            count += 1;
        } else if let Some(seq) = v.as_sequence_mut() {
            for item in seq {
                if item.as_str() == Some(previous) {
                    *item = key(&new);
                    count += 1;
                }
            }
        }
    }
    if count > 0 {
        save(path, &old, &cfg)?;
    }
    Ok(count)
}
/// The plugin named by a recipe an earlier version of this app wrote, whatever its settings: the
/// DeepFilterNet chain (0.1.24 to 0.1.29 gain) or the camera-noise chain of 0.1.25 to 0.1.29.
fn earlier_plugin<'a>(recipe: &'a str, name: &str) -> Option<&'a str> {
    let rest = recipe.strip_prefix(&format!(
        "ffmpeg:{name}_local#video=copy#audio=opus#raw=-af "
    ))?;
    let buffered = " -max_interleave_delta 100000 -flush_packets 1 -muxdelay 0";
    let compressor = ",acompressor=threshold=0.035:ratio=4:attack=5:release=200:makeup=";
    let limiter = ",alimiter=limit=0.9:level=0";
    let plain = |t: &str, extra: &str| {
        !t.is_empty() && t.chars().all(|c| c.is_ascii_digit() || extra.contains(c))
    };
    let tail = |r: &str| {
        let (gain, r) = r.strip_prefix(compressor)?.split_once(limiter)?;
        (matches!(gain, "2" | "8") && r.strip_suffix(buffered).unwrap_or(r) == " -ar 48000 -ac 2")
            .then_some(())
    };
    if let Some(r) = rest.strip_prefix("aformat=channel_layouts=mono,aresample=16000,ladspa=file=")
    {
        let (plugin, r) = r.split_once(":plugin=camnoise_mono:controls=")?;
        let (controls, r) =
            r.split_once(",aresample=48000,highpass=f=150,volume=20dB,alimiter=limit=0.9:level=0")?;
        return (plain(controls, "|.-") && tail(r).is_some()).then_some(plugin);
    }
    let r = rest.strip_prefix("aresample=48000,aformat=channel_layouts=mono,highpass=f=150,volume=20dB,alimiter=limit=0.9:level=0,ladspa=file=")?;
    let (plugin, r) = r.split_once(":plugin=deep_filter_mono:controls=100|-10|30|20|0|0.02")?;
    tail(r).map(|_| plugin)
}
/// Move saved streams to the current recipe (DeepFilterNet, current gain). Only a recipe this app
/// wrote is replaced, and only when the DeepFilterNet plugin is in place.
fn upgrade_filter(path: &Path, installed: impl Fn(&str) -> bool) -> Result<usize> {
    let (old, mut cfg) = load(path)?;
    let Some(streams) = cfg.get_mut("streams").and_then(Value::as_mapping_mut) else {
        return Ok(0);
    };
    let mut count = 0;
    for (k, v) in streams.iter_mut() {
        let Some(name) = k.as_str().and_then(|s| s.strip_suffix("_enhanced")) else {
            continue;
        };
        if !valid_name(name) {
            continue;
        }
        let replacement = |recipe: &str| {
            let plugin = earlier_plugin(recipe, name)?;
            let plugin = Path::new(plugin).with_file_name(PLUGIN_FILE);
            let plugin = plugin.to_str()?;
            let new = enhanced(name).replace(PLUGIN_PATH, plugin);
            (new != recipe && installed(plugin)).then_some(new)
        };
        let items = match v {
            Value::Sequence(seq) => seq.iter_mut().collect(),
            other => vec![other],
        };
        for item in items {
            if let Some(new) = item.as_str().and_then(&replacement) {
                *item = key(&new);
                count += 1;
            }
        }
    }
    if count > 0 {
        save(path, &old, &cfg)?;
    }
    Ok(count)
}
fn native_plugin_path(bin: &Path) -> Result<String> {
    let path = bin.join(PLUGIN_FILE);
    let path = path
        .to_str()
        .ok_or_else(|| error("Unsupported audio plugin path"))?;
    if !path.starts_with('/')
        || !path
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '/' | '.' | '_' | '-'))
    {
        return Err(error(
            "Install Welcome Local in a path without spaces or special characters",
        ));
    }
    Ok(path.to_owned())
}
fn native_enhanced(name: &str, bin: &Path) -> Result<String> {
    Ok(enhanced(name).replace(PLUGIN_PATH, &native_plugin_path(bin)?))
}
fn prepare_enhanced(path: &Path, name: &str) -> Result<()> {
    prepare_enhanced_recipe(path, name, enhanced(name))
}
fn prepare_enhanced_recipe(path: &Path, name: &str, recipe: String) -> Result<()> {
    if recipe.is_empty() {
        return Ok(()); // no enhanced-audio plugin on this system: original audio only
    }
    let (b, mut cfg) = load(path)?;
    let raw = format!("{name}_local");
    let out = format!("{name}_enhanced");
    let m = get_map_mut(&mut cfg, "streams")?;
    if !m.contains_key(key(&raw)) {
        return Err(error(
            "Paired raw stream is missing; preserve pairing data and investigate",
        ));
    }
    let value = Value::Sequence(vec![key(&recipe), key(&aac(name))]);
    if let Some(existing) = m.get(key(&out))
        && existing != &Value::Sequence(vec![key(&recipe)])
    {
        if existing == &value {
            return Ok(());
        }
        return Err(error(
            "Enhanced stream already exists with different settings",
        ));
    }
    m.insert(key(&out), value);
    save(path, &b, &cfg)
}
fn pair(
    path: &Path,
    name: &str,
    ip: Option<Ipv4Addr>,
    device: Option<String>,
    port: u16,
    status: u8,
    feature: u8,
) -> Result<()> {
    pair_with_pin(path, name, ip, device, port, status, feature, None)
}
fn pair_with_pin(
    path: &Path,
    name: &str,
    ip: Option<Ipv4Addr>,
    device: Option<String>,
    port: u16,
    status: u8,
    feature: u8,
    pin_input: Option<&str>,
) -> Result<()> {
    pair_with_pin_recipe(
        path,
        name,
        ip,
        device,
        port,
        status,
        feature,
        pin_input,
        enhanced(name),
    )
}
fn pair_with_pin_recipe(
    path: &Path,
    name: &str,
    ip: Option<Ipv4Addr>,
    device: Option<String>,
    port: u16,
    status: u8,
    feature: u8,
    pin_input: Option<&str>,
    recipe: String,
) -> Result<()> {
    check_name(name)?;
    let (_, cfg) = load(path)?;
    let api = local_api(&cfg)?;
    let rtsp = local_rtsp(&cfg)?;
    let m = get_map(&cfg, "streams")?;
    let raw = format!("{name}_local");
    if m.contains_key(key(&raw)) || m.contains_key(key(&format!("{name}_enhanced"))) {
        return Err(error(
            "Name already configured. Never overwrite or re-pair an existing camera.",
        ));
    }
    let source = if let Some(device) = device {
        if !valid_device_id(&device) {
            return Err(error("Invalid HAP device ID"));
        }
        format!(
            "homekit://{}:{port}?device_id={device}&feature={feature}&status={status}",
            ip.ok_or_else(|| error("IP required"))?
        )
    } else {
        let found: Vec<_> = discover_at(&api)?
            .into_iter()
            .filter(|s| {
                validated_source(&s.url).is_ok_and(|(addr, _)| ip.is_none_or(|want| want == addr))
            })
            .collect();
        if found.len() != 1 {
            return Err(error(
                "Discovery did not select exactly one camera. Run discover and use --ip; manual fallback requires --device-id.",
            ));
        }
        if !found[0].location.trim().is_empty() {
            return Err(error("Camera already belongs to a configured stream"));
        }
        found[0].url.clone()
    };
    let (addr, unpaired) = validated_source(&source)?;
    if !unpaired {
        return Err(error(
            "The camera is already paired in HomeKit. Use an existing authorized connection.",
        ));
    }
    // Compare the advertised device ID to every existing raw source before pairing.
    let u = Url::parse(&source)?;
    let device_id = u
        .query_pairs()
        .find(|(k, _)| k == "device_id")
        .map(|(_, v)| v.into_owned())
        .ok_or_else(|| error("Missing device ID"))?;
    for v in m.values() {
        let urls: Vec<&str> = match v {
            Value::String(s) => vec![s.as_str()],
            Value::Sequence(seq) => seq.iter().filter_map(Value::as_str).collect(),
            _ => vec![],
        };
        for s in urls {
            if let Ok(u) = Url::parse(s) {
                if u.scheme() == "homekit"
                    && u.query_pairs()
                        .any(|(k, v)| k == "device_id" && v.eq_ignore_ascii_case(&device_id))
                {
                    return Err(error("This device is already present in the configuration"));
                }
            }
        }
    }
    eprintln!(
        "Pairing {name} at {addr}. This changes the physical camera's HomeKit pairing state."
    );
    let pin = match pin_input {
        Some(value) => normalized_pin(value)?,
        None => normalized_pin(&rpassword::prompt_password("Physical HomeKit PIN: ")?)?,
    };
    let mut res=agent().post(format!("{api}/api/homekit")).send_form([("id",raw.as_str()),("src",source.as_str()),("pin",pin.as_str())]).map_err(|_| error("Pairing API failed. The camera may have paired before a persistence error; do not reset or retry blindly."))?;
    if !res.status().is_success() {
        return Err(error(
            "Pairing incomplete or refused. Check recovery status before retrying",
        ));
    }
    // Do not display the API response or the paired URL.
    let _ = res.body_mut().read_to_string();
    prepare_enhanced_recipe(path, name, recipe)?;
    println!(
        "Paired {name}. Restart this standalone service once to activate its enhanced stream."
    );
    println!("RTSP (local): {rtsp}/{name}_enhanced");
    Ok(())
}
fn random_bytes<const N: usize>() -> Result<[u8; N]> {
    let mut b = [0; N];
    File::open("/dev/urandom")?.read_exact(&mut b)?;
    Ok(b)
}
fn hex(b: &[u8]) -> String {
    b.iter().map(|v| format!("{v:02x}")).collect()
}
const APPLE_INITIAL: &str = include_str!("../config/apple-initial.yaml");
fn apple_enable(path: &Path, name: &str) -> Result<()> {
    check_name(name)?;
    let (_, main) = load(path)?;
    let stream = format!("{name}_enhanced");
    let main_streams = get_map(&main, "streams")?;
    let input = if main_streams.contains_key(key(&stream)) {
        stream.clone()
    } else if main_streams.contains_key(key(&format!("{name}_local"))) {
        format!("{name}_local")
    } else {
        return Err(error("Camera stream not configured"));
    };
    let apple = path.with_file_name("apple.yaml");
    if !apple.exists() {
        let mut f = OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(&apple)?;
        f.write_all(APPLE_INITIAL.as_bytes())?;
        f.sync_all()?;
    }
    let (b, mut cfg) = load(&apple)?;
    // Setup mode (loopback API) or already published (LAN pairing port): both only need this file
    // edited. Stop the Apple service first (./pair.sh --apple does), or the engine may rewrite it.
    let published = cfg["api"]["listen"]
        .as_str()
        .is_some_and(|l| l.starts_with(':'));
    if local_api(&cfg).is_err() && !published {
        return Err(error("Unexpected Apple service listener configuration"));
    }
    let m = get_map_mut(&mut cfg, "homekit")?;
    if m.contains_key(key(&stream)) {
        return Err(error(
            "Apple Home accessory already configured; credentials preserved",
        ));
    }
    let pin = loop {
        let n = u32::from_le_bytes(random_bytes::<4>()?) % 100_000_000;
        let s = format!("{n:08}");
        if n != 12_345_678 && n != 87_654_321 && !s.bytes().all(|c| c == s.as_bytes()[0]) {
            break s;
        }
    };
    let mut device_bytes = random_bytes::<6>()?;
    device_bytes[0] = (device_bytes[0] & 0xFC) | 0x02;
    let device = device_bytes
        .iter()
        .map(|b| format!("{b:02X}"))
        .collect::<Vec<_>>()
        .join(":");
    let private = hex(&random_bytes::<32>()?);
    let mut conf = Mapping::new();
    conf.insert(key("pin"), key(&pin));
    conf.insert(key("name"), key(name));
    conf.insert(key("device_id"), key(&device));
    conf.insert(key("device_private"), key(&private));
    conf.insert(key("category_id"), serde_yaml::to_value(17u64)?);
    m.insert(key(&stream), Value::Mapping(conf));
    get_map_mut(&mut cfg, "streams")?.insert(
        key(&stream),
        key(&format!("{}/{input}", local_rtsp(&main)?)),
    );
    save(&apple, &b, &cfg)?;
    println!(
        "Apple accessory prepared. Show its setup code with: apple-home-qr {name} (or ./pair.sh --apple {name} to do everything)."
    );
    Ok(())
}
fn base36(mut n: u64) -> String {
    let mut out = Vec::new();
    loop {
        out.push(b"0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZ"[(n % 36) as usize]);
        n /= 36;
        if n == 0 {
            break;
        }
    }
    out.reverse();
    String::from_utf8(out).expect("ASCII")
}
fn setup_uri(category: u64, pin: &str, id: &str) -> Result<String> {
    if category > 255
        || category == 0
        || id.len() != 4
        || !id
            .bytes()
            .all(|c| c.is_ascii_uppercase() || c.is_ascii_digit())
    {
        return Err(error("Unexpected HomeKit setup fields"));
    }
    let n: u64 = normalized_pin(pin)?.parse()?;
    let payload = (category << 31) | (2u64 << 27) | n;
    Ok(format!("X-HM://{:0>9}{id}", base36(payload)))
}
// SHA-512 (FIPS 180-4), only to derive the HomeKit setup ID exactly as the pinned engine does
// (`calcSetupID`): no extra dependency for one hash of a short name.
fn sha512(data: &[u8]) -> [u8; 64] {
    const K: [u64; 80] = [
        0x428a2f98d728ae22,
        0x7137449123ef65cd,
        0xb5c0fbcfec4d3b2f,
        0xe9b5dba58189dbbc,
        0x3956c25bf348b538,
        0x59f111f1b605d019,
        0x923f82a4af194f9b,
        0xab1c5ed5da6d8118,
        0xd807aa98a3030242,
        0x12835b0145706fbe,
        0x243185be4ee4b28c,
        0x550c7dc3d5ffb4e2,
        0x72be5d74f27b896f,
        0x80deb1fe3b1696b1,
        0x9bdc06a725c71235,
        0xc19bf174cf692694,
        0xe49b69c19ef14ad2,
        0xefbe4786384f25e3,
        0x0fc19dc68b8cd5b5,
        0x240ca1cc77ac9c65,
        0x2de92c6f592b0275,
        0x4a7484aa6ea6e483,
        0x5cb0a9dcbd41fbd4,
        0x76f988da831153b5,
        0x983e5152ee66dfab,
        0xa831c66d2db43210,
        0xb00327c898fb213f,
        0xbf597fc7beef0ee4,
        0xc6e00bf33da88fc2,
        0xd5a79147930aa725,
        0x06ca6351e003826f,
        0x142929670a0e6e70,
        0x27b70a8546d22ffc,
        0x2e1b21385c26c926,
        0x4d2c6dfc5ac42aed,
        0x53380d139d95b3df,
        0x650a73548baf63de,
        0x766a0abb3c77b2a8,
        0x81c2c92e47edaee6,
        0x92722c851482353b,
        0xa2bfe8a14cf10364,
        0xa81a664bbc423001,
        0xc24b8b70d0f89791,
        0xc76c51a30654be30,
        0xd192e819d6ef5218,
        0xd69906245565a910,
        0xf40e35855771202a,
        0x106aa07032bbd1b8,
        0x19a4c116b8d2d0c8,
        0x1e376c085141ab53,
        0x2748774cdf8eeb99,
        0x34b0bcb5e19b48a8,
        0x391c0cb3c5c95a63,
        0x4ed8aa4ae3418acb,
        0x5b9cca4f7763e373,
        0x682e6ff3d6b2b8a3,
        0x748f82ee5defb2fc,
        0x78a5636f43172f60,
        0x84c87814a1f0ab72,
        0x8cc702081a6439ec,
        0x90befffa23631e28,
        0xa4506cebde82bde9,
        0xbef9a3f7b2c67915,
        0xc67178f2e372532b,
        0xca273eceea26619c,
        0xd186b8c721c0c207,
        0xeada7dd6cde0eb1e,
        0xf57d4f7fee6ed178,
        0x06f067aa72176fba,
        0x0a637dc5a2c898a6,
        0x113f9804bef90dae,
        0x1b710b35131c471b,
        0x28db77f523047d84,
        0x32caab7b40c72493,
        0x3c9ebe0a15c9bebc,
        0x431d67c49c100d4c,
        0x4cc5d4becb3e42b6,
        0x597f299cfc657e2a,
        0x5fcb6fab3ad6faec,
        0x6c44198c4a475817,
    ];
    let mut h: [u64; 8] = [
        0x6a09e667f3bcc908,
        0xbb67ae8584caa73b,
        0x3c6ef372fe94f82b,
        0xa54ff53a5f1d36f1,
        0x510e527fade682d1,
        0x9b05688c2b3e6c1f,
        0x1f83d9abfb41bd6b,
        0x5be0cd19137e2179,
    ];
    let mut msg = data.to_vec();
    msg.push(0x80);
    while msg.len() % 128 != 112 {
        msg.push(0);
    }
    msg.extend_from_slice(&((data.len() as u128) * 8).to_be_bytes());
    for block in msg.chunks_exact(128) {
        let mut w = [0u64; 80];
        for (i, c) in block.chunks_exact(8).enumerate() {
            w[i] = u64::from_be_bytes(c.try_into().expect("8 bytes"));
        }
        for i in 16..80 {
            let s0 = w[i - 15].rotate_right(1) ^ w[i - 15].rotate_right(8) ^ (w[i - 15] >> 7);
            let s1 = w[i - 2].rotate_right(19) ^ w[i - 2].rotate_right(61) ^ (w[i - 2] >> 6);
            w[i] = w[i - 16]
                .wrapping_add(s0)
                .wrapping_add(w[i - 7])
                .wrapping_add(s1);
        }
        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut hh] = h;
        for i in 0..80 {
            let s1 = e.rotate_right(14) ^ e.rotate_right(18) ^ e.rotate_right(41);
            let ch = (e & f) ^ (!e & g);
            let t1 = hh
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(K[i])
                .wrapping_add(w[i]);
            let s0 = a.rotate_right(28) ^ a.rotate_right(34) ^ a.rotate_right(39);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let t2 = s0.wrapping_add(maj);
            hh = g;
            g = f;
            f = e;
            e = d.wrapping_add(t1);
            d = c;
            c = b;
            b = a;
            a = t1.wrapping_add(t2);
        }
        for (x, y) in h.iter_mut().zip([a, b, c, d, e, f, g, hh]) {
            *x = x.wrapping_add(y);
        }
    }
    let mut out = [0u8; 64];
    for (i, v) in h.iter().enumerate() {
        out[i * 8..i * 8 + 8].copy_from_slice(&v.to_be_bytes());
    }
    out
}
/// The engine derives the HomeKit setup ID from the accessory's stream name alone.
fn setup_id_for(stream: &str) -> String {
    let h = sha512(stream.as_bytes());
    format!("{:02X}{:02X}", h[44], h[46])
}
/// The pairing code is computed from `apple.yaml` (PIN, accessory name, category), so it needs no
/// running service and still works once the service is published (its API then only answers the
/// pairing paths). An accessory already paired with a Home has no valid code.
fn apple_qr_data(path: &Path, name: &str) -> Result<(String, String)> {
    check_name(name)?;
    let sibling = path.with_file_name("apple.yaml");
    let apple = if sibling.exists() {
        sibling
    } else {
        path.to_path_buf()
    };
    let (_, cfg) = load(&apple)?;
    let stream = format!("{name}_enhanced");
    let acc = get_map(&cfg, "homekit")?
        .get(key(&stream))
        .ok_or_else(|| error("Accessory not configured"))?;
    if acc
        .get("pairings")
        .and_then(Value::as_sequence)
        .is_some_and(|p| !p.is_empty())
    {
        return Err(error(
            "Already added to a Home: no setup code applies. Remove the accessory in the Home app, then reset it here.",
        ));
    }
    let pin = normalized_pin(
        acc.get("pin")
            .and_then(Value::as_str)
            .ok_or_else(|| error("No setup PIN for this accessory"))?,
    )?;
    let cat = match acc.get("category_id") {
        None => 17,
        Some(v) => v
            .as_u64()
            .or_else(|| v.as_str()?.parse().ok())
            .ok_or_else(|| error("Missing category ID"))?,
    };
    let id = setup_id_for(&stream);
    let uri = setup_uri(cat, &pin, &id)?;
    let obj = serde_json::json!({"setup_code": pin, "setup_id": id, "category_id": cat});
    let cache = path.with_file_name(format!("apple-qr-{name}.json"));
    if cache.exists() {
        let m = fs::symlink_metadata(&cache)?;
        if !m.is_file() || m.permissions().mode() & 0o077 != 0 {
            return Err(error("QR metadata must be private"));
        }
        let old: Json = serde_json::from_slice(&fs::read(&cache)?)
            .map_err(|_| error("Invalid saved QR data"))?;
        let same = old
            .get("setup_code")
            .and_then(Json::as_str)
            .and_then(|p| normalized_pin(p).ok())
            .as_deref()
            == Some(pin.as_str())
            && old.get("setup_id") == obj.get("setup_id")
            && old
                .get("category_id")
                .and_then(|v| v.as_u64().or_else(|| v.as_str()?.parse().ok()))
                == Some(cat);
        if !same {
            return Err(error(
                "Accessory identity changed; existing QR metadata preserved",
            ));
        }
    } else {
        let mut f = OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(&cache)?;
        f.write_all(serde_json::to_string(&obj)?.as_bytes())?;
        f.sync_all()?;
    }
    Ok((uri, format!("{}-{}-{}", &pin[..3], &pin[3..5], &pin[5..])))
}

/// Single-engine Apple Home accessory (native mode). Adds a HomeKit accessory entry
/// to the main engine config; the engine API stays on loopback and only the HAP
/// endpoint is reachable on the LAN. Restart the engine to activate.
fn apple_enable_native(path: &Path, name: &str) -> Result<()> {
    check_name(name)?;
    let (b, mut cfg) = load(path)?;
    let stream = format!("{name}_enhanced");
    if !get_map(&cfg, "streams")?.contains_key(key(&stream)) {
        return Err(error("Enhanced stream is not configured for this camera"));
    }
    if cfg.get("homekit").is_none() {
        if let Some(root) = cfg.as_mapping_mut() {
            root.insert(key("homekit"), Value::Mapping(Mapping::new()));
        }
    }
    let m = get_map_mut(&mut cfg, "homekit")?;
    if m.contains_key(key(&stream)) {
        return Err(error(
            "Apple Home accessory already configured; credentials preserved",
        ));
    }
    let pin = loop {
        let n = u32::from_le_bytes(random_bytes::<4>()?) % 100_000_000;
        let s = format!("{n:08}");
        if n != 12_345_678 && n != 87_654_321 && !s.bytes().all(|c| c == s.as_bytes()[0]) {
            break s;
        }
    };
    let mut device_bytes = random_bytes::<6>()?;
    device_bytes[0] = (device_bytes[0] & 0xFC) | 0x02;
    let device = device_bytes
        .iter()
        .map(|b| format!("{b:02X}"))
        .collect::<Vec<_>>()
        .join(":");
    let mut conf = Mapping::new();
    conf.insert(key("pin"), key(&pin));
    conf.insert(key("name"), key(name));
    conf.insert(key("device_id"), key(&device));
    conf.insert(key("device_private"), key(&hex(&random_bytes::<32>()?)));
    conf.insert(key("category_id"), serde_yaml::to_value(17u64)?);
    m.insert(key(&stream), Value::Mapping(conf));
    save(path, &b, &cfg)?;
    Ok(())
}
fn apple_qr(path: &Path, name: &str) -> Result<()> {
    let (uri, p) = apple_qr_data(path, name)?;
    let code = qrcode::QrCode::new(uri.as_bytes())?;
    println!("Private enrollment code for {name}. Do not share or log it.");
    println!(
        "{}",
        code.render::<qrcode::render::unicode::Dense1x2>()
            .quiet_zone(true)
            .build()
    );
    println!("Manual setup code: {p}");
    Ok(())
}
fn apple_publish(path: &Path) -> Result<()> {
    let apple = path.with_file_name("apple.yaml");
    let (b, mut cfg) = load(&apple)?;
    // Run twice, nothing changes: already published means a LAN listener with only the pairing paths.
    if let Some(port) = cfg["api"]["listen"]
        .as_str()
        .and_then(|l| l.strip_prefix(':'))
        .and_then(|p| p.parse::<u16>().ok())
        && cfg["api"]["allow_paths"]
            .as_sequence()
            .is_some_and(|p| p.len() == 2)
    {
        println!("Already prepared for the LAN (port {port}, pairing paths only).");
        return Ok(());
    }
    let port = listen_port(&cfg, "api", "127.0.0.1:")?;
    let cameras = get_map(&cfg, "homekit")?;
    if cameras.is_empty() {
        return Err(error("No Apple accessories"));
    }
    for k in cameras.keys() {
        let n = k
            .as_str()
            .and_then(|v| v.strip_suffix("_enhanced"))
            .ok_or_else(|| error("Unexpected accessory name"))?;
        check_name(n)?;
        let cache = path.with_file_name(format!("apple-qr-{n}.json"));
        let m = fs::symlink_metadata(&cache)
            .map_err(|_| error("Generate each accessory QR in setup mode first"))?;
        if !m.is_file() || m.permissions().mode() & 0o077 != 0 {
            return Err(error("QR metadata must be private"));
        }
    }
    let api = get_map_mut(&mut cfg, "api")?;
    api.insert(key("listen"), key(&format!(":{port}")));
    api.insert(
        key("allow_paths"),
        Value::Sequence(vec![key("/pair-setup"), key("/pair-verify")]),
    );
    save(&apple, &b, &cfg)?;
    println!(
        "HAP-only LAN configuration prepared. Restart the separate Apple service. Verify from a second LAN device that /api/config and /api/streams return 404 before pairing. Do not expose port {port} to the internet."
    );
    Ok(())
}
fn initialise(dir: &Path) -> Result<()> {
    initialise_with_output(dir, true)
}
fn initialise_with_output(dir: &Path, verbose: bool) -> Result<()> {
    if !dir.exists() {
        fs::create_dir(dir)?;
        fs::set_permissions(dir, fs::Permissions::from_mode(0o700))?;
    }
    let m = fs::symlink_metadata(dir)?;
    if !m.is_dir() || m.permissions().mode() & 0o077 != 0 {
        return Err(error(
            "Data directory must be private (0700), not a symlink",
        ));
    }
    let path = dir.join("go2rtc.yaml");
    if path.exists() {
        load(&path)?;
        upgrade_filter(&path, |plugin| Path::new(plugin).is_file())?;
        upgrade_audio(&path)?;
        if verbose {
            println!("Existing configuration preserved.");
        }
        return Ok(());
    }
    let mut f = OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(path)?;
    f.write_all(INITIAL.as_bytes())?;
    f.sync_all()?;
    if verbose {
        println!("Private configuration initialised.");
    }
    Ok(())
}
fn check_updates() -> Result<()> {
    // The only TLS user; ignore the error if a provider is already installed.
    let _ = rustls::crypto::ring::default_provider().install_default();
    let a: ureq::Agent = ureq::Agent::config_builder()
        .proxy(None)
        .max_redirects(0)
        .timeout_global(Some(Duration::from_secs(15)))
        .build()
        .into();
    let mut failed = false;
    for (name, endpoint, pinned) in [
        (
            "go2rtc",
            "https://api.github.com/repos/AlexxIT/go2rtc/releases/latest",
            "v1.10.0 + pinned audio patch",
        ),
        (
            "DeepFilterNet",
            "https://api.github.com/repos/Rikorose/DeepFilterNet/releases/latest",
            "0.5.6",
        ),
    ] {
        let result: Result<String> = (|| {
            let mut res = a
                .get(endpoint)
                .header("User-Agent", "netatmo-welcome-local/0.1.0-private")
                .header("Accept", "application/vnd.github+json")
                .call()
                .map_err(|_| error("Upstream unavailable"))?;
            let body = res
                .body_mut()
                .read_to_string()
                .map_err(|_| error("Upstream response unavailable"))?;
            let j: Json =
                serde_json::from_str(&body).map_err(|_| error("Unexpected upstream response"))?;
            let tag = j
                .get("tag_name")
                .and_then(Json::as_str)
                .ok_or_else(|| error("Missing release tag"))?;
            if tag.len() > 80
                || !tag
                    .bytes()
                    .all(|c| c.is_ascii_alphanumeric() || b"._+-".contains(&c))
            {
                return Err(error("Unexpected release tag"));
            }
            Ok(tag.to_owned())
        })();
        match result {
            Ok(tag) => println!(
                "{name}: baseline {pinned}; upstream release {tag}. Any different build is UNTESTED."
            ),
            Err(_) => {
                failed = true;
                println!("{name}: upstream version unavailable. Baseline unchanged.");
            }
        }
    }
    println!(
        "FFmpeg: 7.1.6 built from source with only the parts Welcome uses (build/ffmpeg/build-compact.sh). Check https://ffmpeg.org/security.html for later fixes. Automated FFmpeg release lookup is not yet implemented."
    );
    println!("No components downloaded or changed.");
    if failed {
        return Err(error("Some update metadata could not be retrieved"));
    }
    Ok(())
}
fn service_config(dir: &Path, apple: bool) -> Result<PathBuf> {
    if !dir.is_absolute() {
        return Err(error("Data directory must be absolute"));
    }
    if !apple {
        initialise_with_output(dir, false)?;
    }
    let meta = fs::symlink_metadata(dir)?;
    if !meta.is_dir() || meta.permissions().mode() & 0o077 != 0 {
        return Err(error("Service data directory must be private"));
    }
    let path = dir.join(if apple { "apple.yaml" } else { "go2rtc.yaml" });
    let meta = fs::symlink_metadata(&path)?;
    if !meta.is_file() || meta.permissions().mode() & 0o077 != 0 {
        return Err(error(
            "Service configuration must be a private regular file",
        ));
    }
    load(&path)?;
    Ok(path)
}

#[cfg(target_os = "linux")]
fn serve(dir: &Path, apple: bool) -> Result<()> {
    use std::os::unix::process::CommandExt;

    let path = service_config(dir, apple)?;
    let executable = std::env::current_exe()?;
    let engine = executable
        .parent()
        .ok_or_else(|| error("Cannot locate media engine"))?
        .join("go2rtc");

    let meta = fs::symlink_metadata(&engine)?;
    if !meta.is_file() || meta.permissions().mode() & 0o022 != 0 {
        return Err(error("Unsafe media engine executable"));
    }

    Err(std::process::Command::new(engine)
        .arg("-config")
        .arg(path)
        .exec()
        .into())
}

#[cfg(not(target_os = "linux"))]
fn serve(_dir: &Path, _apple: bool) -> Result<()> {
    Err(error(
        "Standalone service startup is not supported on this platform",
    ))
}

/// Replaces the former separate `container-init` binary. Signals from the container
/// runtime go straight to the selected process because it replaces this one (exec).
fn container_entry(mode: &str, default_dir: &Path) -> Result<()> {
    use std::os::unix::process::CommandExt;
    let dir = std::env::var_os("NETATMO_DATA_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| default_dir.to_path_buf());
    let media = Path::new("/opt/netatmo-welcome-local/go2rtc");
    let config = match mode {
        // One-time step, run as root with only the capabilities to change ownership: a new
        // Docker volume starts owned by root, but the app itself runs unprivileged.
        "prepare" => return prepare_volume(&dir),
        "gui" => return gui::run_native(true, &dir),
        "main" => {
            initialise(&dir)?;
            dir.join("go2rtc.yaml")
        }
        "apple" => {
            let apple = dir.join("apple.yaml");
            if !apple.exists() {
                return Err(error("Apple configuration is missing"));
            }
            apple
        }
        _ => return Err(error("Unsupported container mode")),
    };
    let err = std::process::Command::new(media)
        .arg("-config")
        .arg(config)
        .exec();
    Err(error(&format!(
        "Cannot start media server ({})",
        err.kind()
    )))
}

fn prepare_volume(dir: &Path) -> Result<()> {
    use std::os::unix::fs::{PermissionsExt, chown};
    const APP: u32 = 65532;
    if !dir.is_dir() || fs::symlink_metadata(dir)?.file_type().is_symlink() {
        return Err(error("Data directory is not a plain directory"));
    }
    fn walk(path: &Path) -> Result<()> {
        for entry in fs::read_dir(path)? {
            let entry = entry?;
            let kind = entry.file_type()?;
            if kind.is_symlink() {
                continue; // never follow links out of the volume
            }
            chown(entry.path(), Some(APP), Some(APP))?;
            if kind.is_dir() {
                walk(&entry.path())?;
            }
        }
        Ok(())
    }
    chown(dir, Some(APP), Some(APP))?;
    fs::set_permissions(dir, fs::Permissions::from_mode(0o700))?;
    walk(dir)
}

fn run() -> Result<()> {
    let Cli { data_dir, command } = Cli::parse();
    if let Command::Container { mode } = &command {
        return container_entry(mode, &data_dir);
    }
    if let Command::Serve { apple } = &command {
        return serve(&data_dir, *apple);
    }
    if let Command::Gui {
        no_browser,
        native,
        container_preview,
    } = &command
    {
        if *container_preview && !*native {
            return gui::run(*no_browser);
        }
        return gui::run_native(*no_browser, &data_dir);
    }
    if matches!(&command, Command::GuiLink) {
        println!("{}", gui::session_link(&data_dir)?);
        return Ok(());
    }
    if let Command::App { action } = &command {
        return app_cli::run(&data_dir, action);
    }
    if let Command::WifiSetup { socket } = &command {
        return wifi_setup::run(socket.clone());
    }
    if matches!(&command, Command::Versions) {
        print!("{LOCK}");
        return Ok(());
    }
    if matches!(&command, Command::CheckUpdates) {
        return check_updates();
    }
    if matches!(&command, Command::Init) {
        return initialise(&data_dir);
    }
    if !data_dir.is_absolute() {
        return Err(error("Data directory must be an absolute path"));
    }
    let meta = fs::symlink_metadata(&data_dir)?;
    if !meta.is_dir() || meta.permissions().mode() & 0o077 != 0 {
        return Err(error("Data directory must be private (0700)"));
    }
    let path = data_dir.join("go2rtc.yaml");
    let config_meta = fs::symlink_metadata(&path)?;
    if !config_meta.is_file() || config_meta.permissions().mode() & 0o077 != 0 {
        return Err(error("Configuration must be a private regular file"));
    }
    let lock_path = data_dir.join(".management.lock");
    if let Ok(lock_meta) = fs::symlink_metadata(&lock_path) {
        if !lock_meta.is_file() || lock_meta.permissions().mode() & 0o077 != 0 {
            return Err(error("Management lock must be a private regular file"));
        }
    }
    let lock = OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .mode(0o600)
        .open(data_dir.join(".management.lock"))?;
    lock.try_lock()
        .map_err(|_| error("Another management command is running"))?;
    match command {
        Command::Discover => {
            for s in discover_at(&local_api(&load(&path)?.1)?)? {
                let (ip, available) = validated_source(&s.url)?;
                println!(
                    "{} | {} | {}",
                    s.name.replace(|c: char| c.is_control(), "?"),
                    ip,
                    if available && s.location.trim().is_empty() {
                        "available"
                    } else {
                        "paired"
                    }
                );
            }
        }
        Command::Pair {
            name,
            ip,
            device_id,
            port,
            status,
            feature,
        } => pair(&path, &name, ip, device_id, port, status, feature)?,
        Command::Repair { name } => {
            check_name(&name)?;
            prepare_enhanced(&path, &name)?;
            println!("Enhanced config ready; restart standalone service.");
        }
        Command::UpgradeBuffering => {
            println!(
                "Updated {} enhancement sources; restart service to apply.",
                upgrade_buffering(&path)?
            );
        }
        Command::NaturalEnable { tz } => {
            println!(
                "Natural streams ready for {} cameras; restart service to apply.",
                natural_enable(&path, tz.as_deref())?
            );
        }
        Command::NaturalDisable => {
            println!(
                "Removed {} Natural entries; restart service to apply.",
                natural_disable(&path)?
            );
        }
        Command::Status => {
            let (_, v) = load(&path)?;
            for k in get_map(&v, "streams")?.keys() {
                if let Some(n) = k.as_str() {
                    if n.ends_with("_local") && check_name(n.trim_end_matches("_local")).is_ok() {
                        println!("{} | configured", n.trim_end_matches("_local"));
                    }
                }
            }
        }
        Command::Doctor => {
            let (_, cfg) = load(&path)?;
            get_json_at(&local_api(&cfg)?, "/api/streams")?;
            println!(
                "Private config and local API OK. This does not verify video, audio or remote connectivity."
            );
        }
        Command::AppleHomeEnable { name } => apple_enable(&path, &name)?,
        Command::AppleHomeQr { name } => apple_qr(&path, &name)?,
        Command::AppleHomePublish => apple_publish(&path)?,
        _ => unreachable!(),
    }
    Ok(())
}
fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("Error: {e}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn natural_streams_are_added_beside_and_removed_cleanly() {
        let dir = std::env::temp_dir().join(format!("natural-test-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("go2rtc.yaml");
        let local = "homekit://192.0.2.9:5001?device_id=02:00:5E:12:34:56&device_public=aa";
        let doc = format!(
            "api:\n  listen: \"127.0.0.1:1984\"\nstreams:\n  door_local: {local}\n  door_enhanced: ffmpeg:door_local\n  odd_local: rtsp://x/y\n"
        );
        fs::write(&path, &doc).unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o600)).unwrap();
        fs::set_permissions(&dir, fs::Permissions::from_mode(0o700)).unwrap();
        assert_eq!(natural_camera_id("door", local), 0x123456);
        // Above 2^23 an odd id would be rounded up by the plugin's float handling; it is made even up front.
        for id in [0xF7_75FDu32, 0xBD_8CFE, 0x80_0001, 0x7F_FFFF, 0xFF_FFFF] {
            let source = format!("homekit://192.0.2.9:5001?device_id=02:00:5E:{:02X}:{:02X}:{:02X}", id >> 16, (id >> 8) & 255, id & 255);
            let seen = natural_camera_id("x", &source);
            assert_eq!(((seen as f32) + 0.5) as u32, seen, "{id:06x}");
        }
        assert_eq!(natural_enable(&path, Some("CET-1CEST,M3.5.0,M10.5.0/3")).unwrap(), 2);
        assert_eq!(natural_enable(&path, None).unwrap(), 2); // repeatable
        let (_, v) = load(&path).unwrap();
        let streams = get_map(&v, "streams").unwrap();
        assert_eq!(streams.get(key("door_enhanced")).and_then(Value::as_str), Some("ffmpeg:door_local"));
        let rec = streams.get(key("door_natural")).unwrap()[0].as_str().unwrap().to_owned();
        assert!(rec.contains("plugin=natural_mono:controls=1193046|0|30|12"), "{rec}");
        assert!(!rec.contains("volume") && !rec.contains("highpass") && !rec.contains("acompressor"));
        assert!(streams.get(key("door_natural_removed")).unwrap()[0].as_str().unwrap().contains("|1|30|12"));
        // The page plays these over MP4, which needs AAC; the original is the same path with the filter bypassed.
        for suffix in ["natural", "natural_removed", "natural_original"] {
            let entry = streams.get(key(&format!("door_{suffix}"))).unwrap();
            assert!(entry.as_sequence().unwrap().iter().any(|e| e.as_str() == Some(&format!("ffmpeg:door_{suffix}#audio=aac"))));
        }
        let vf = streams.get(key("door_enhanced_removed")).unwrap()[0].as_str().unwrap().to_owned();
        assert!(vf.contains("plugin=dfn_removed_mono:controls=20|150|959"), "{vf}");
        assert!(streams.get(key("odd_enhanced_removed")).is_none(), "only where Voice Focus exists");
        assert!(streams.get(key("door_natural_original")).unwrap()[0].as_str().unwrap().contains("|2|30|12"));
        assert_eq!(v["preload"]["door_natural"].as_str(), Some("audio"));
        // Voice Focus stays connected with its AAC leg, only where it exists.
        assert_eq!(v["preload"]["door_enhanced"].as_str(), Some(ENHANCED_PRELOAD));
        assert!(v["preload"].get("odd_enhanced").is_none());
        assert!(fs::read_to_string(dir.join("natural/timezone")).unwrap().starts_with("CET-1CEST"));
        assert_eq!(natural_disable(&path).unwrap(), 10);
        let (_, v) = load(&path).unwrap();
        assert!(v.get("preload").is_none());
        let streams = get_map(&v, "streams").unwrap();
        assert_eq!(streams.len(), 3);
        assert!(streams.contains_key(key("door_enhanced")));
        fs::remove_dir_all(&dir).unwrap();
    }
    #[test]
    fn names() {
        assert!(valid_name("front_door2"));
        for bad in ["", "../../x", "A", "a;sh", "a_local", "a_enhanced", "a b"] {
            assert!(!valid_name(bad));
        }
    }
    #[test]
    fn discovery_flags() {
        for (flags, expected) in [(0, false), (1, true), (2, false), (3, true)] {
            let u = format!(
                "homekit://192.168.1.100:5001?device_id=AA:BB:CC:DD:EE:FF&feature=1&status={flags}"
            );
            assert_eq!(validated_source(&u).unwrap().1, expected);
        }
    }
    #[test]
    fn rejects_bad_sources() {
        for s in [
            "http://192.168.1.100:5001",
            "homekit://127.0.0.1:5001?device_id=AA:BB:CC:DD:EE:FF&feature=1&status=1",
            "homekit://192.168.1.100:5001?device_id=AA:BB:CC:DD:EE:FF&feature=1&status=1&pin=12345678",
        ] {
            assert!(validated_source(s).is_err());
        }
    }
    #[test]
    fn pins() {
        assert_eq!(normalized_pin("012-34-567").unwrap(), "01234567");
        assert!(normalized_pin("bad").is_err());
    }
    #[test]
    fn qr() {
        let uri = setup_uri(17, "123-45-678", "ABCD").unwrap();
        assert_eq!(uri.len(), 20);
        assert!(uri.starts_with("X-HM://"));
        assert!(uri.ends_with("ABCD"));
        assert!(setup_uri(17, "bad", "ABCD").is_err());
    }
    #[test]
    fn sha512_matches_the_standard_vectors() {
        let h = |d: &[u8]| hex(&sha512(d))[..32].to_owned();
        assert_eq!(h(b"abc"), "ddaf35a193617abacc417349ae204131");
        assert_eq!(h(&[b'a'; 200]), "4b11459c33f52a22ee8236782714c150");
        assert_eq!(h(&[b'a'; 112]).len(), 32); // padding boundary must not panic
    }
    #[test]
    fn setup_id_matches_the_engine() {
        // Values from the engine's calcSetupID (sha512 bytes 44 and 46 of the stream name).
        assert_eq!(setup_id_for("entrance_enhanced"), "F0B2");
        assert_eq!(setup_id_for("room_enhanced"), "C110");
    }
    #[test]
    fn audio() {
        assert!(enhanced("entrance").contains("#video=copy#audio=opus#raw=-af"));
        assert!(FILTER.contains(PLUGIN_PATH));
        assert!(FILTER.contains("plugin=deep_filter_mono:controls=100|-10|30|20|0|0.02,"));
        assert!(
            enhanced("entrance")
                .ends_with("-max_interleave_delta 100000 -flush_packets 1 -muxdelay 0")
        );
    }
    #[test]
    fn native_apple_accessory_is_enabled_once_with_strong_credentials() {
        let dir = std::env::temp_dir().join(format!(
            "netatmo-apple-{}",
            hex(&random_bytes::<8>().unwrap())
        ));
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("go2rtc.yaml");
        fs::write(
            &path,
            "api:\n  listen: \"127.0.0.1:1984\"\nstreams:\n  door_local: rtsp://x\n  door_enhanced: ffmpeg:door_local\n",
        )
        .unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o600)).unwrap();

        assert!(apple_enable_native(&path, "missing").is_err());
        apple_enable_native(&path, "door").unwrap();
        let (_, cfg) = load(&path).unwrap();
        let entry = get_map(&cfg, "homekit")
            .unwrap()
            .get(key("door_enhanced"))
            .unwrap();
        let pin = entry.get("pin").and_then(Value::as_str).unwrap();
        assert_eq!(pin.len(), 8);
        assert!(pin.bytes().all(|c| c.is_ascii_digit()));
        assert!(pin != "12345678" && pin != "87654321");
        assert_eq!(entry.get("category_id").and_then(Value::as_u64), Some(17));
        assert!(
            entry
                .get("device_private")
                .and_then(Value::as_str)
                .is_some_and(|k| k.len() == 64)
        );
        // A second call must preserve the first accessory identity.
        let before = fs::read(&path).unwrap();
        assert!(apple_enable_native(&path, "door").is_err());
        assert_eq!(fs::read(&path).unwrap(), before);
        fs::remove_dir_all(&dir).unwrap();
    }
    #[test]
    fn service_startup_preserves_configuration() {
        let dir = std::env::temp_dir().join(format!(
            "netatmo-serve-{}",
            hex(&random_bytes::<8>().unwrap())
        ));
        let path = service_config(&dir, false).unwrap();
        let original = fs::read(&path).unwrap();

        assert_eq!(service_config(&dir, false).unwrap(), path);
        assert_eq!(fs::read(&path).unwrap(), original);
        assert!(service_config(&dir, true).is_err());
        assert!(service_config(Path::new("relative"), false).is_err());

        fs::set_permissions(&path, fs::Permissions::from_mode(0o644)).unwrap();
        assert!(service_config(&dir, false).is_err());
        fs::set_permissions(&path, fs::Permissions::from_mode(0o600)).unwrap();

        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn safe_defaults() {
        let v: Value = serde_yaml::from_str(INITIAL).unwrap();
        assert_eq!(v["api"]["listen"].as_str(), Some("127.0.0.1:1984"));
        assert_eq!(v["rtsp"]["listen"].as_str(), Some("127.0.0.1:8554"));
        assert!(v["webrtc"]["ice_servers"].as_sequence().unwrap().is_empty());
    }
    #[test]
    fn p010_migration_preserves_custom_recipes() {
        let dir = std::env::temp_dir().join(format!(
            "netatmo-buffer-{}",
            hex(&random_bytes::<8>().unwrap())
        ));
        initialise(&dir).unwrap();
        let path = dir.join("go2rtc.yaml");
        let (old, mut cfg) = load(&path).unwrap();
        let streams = get_map_mut(&mut cfg, "streams").unwrap();
        let new = enhanced("room");
        let legacy = new
            .strip_suffix(" -max_interleave_delta 100000 -flush_packets 1 -muxdelay 0")
            .unwrap();
        streams.insert(key("room_enhanced"), Value::Sequence(vec![key(legacy)]));
        streams.insert(key("custom_enhanced"), key("custom recipe"));
        save(&path, &old, &cfg).unwrap();
        assert_eq!(upgrade_buffering(&path).unwrap(), 1);
        assert_eq!(upgrade_buffering(&path).unwrap(), 0);
        let (_, updated) = load(&path).unwrap();
        assert_eq!(
            updated["streams"]["room_enhanced"][0].as_str(),
            Some(new.as_str())
        );
        assert_eq!(
            updated["streams"]["custom_enhanced"].as_str(),
            Some("custom recipe")
        );
        fs::remove_dir_all(dir).unwrap();
    }
    #[test]
    fn aac_upgrade() {
        let dir = std::env::temp_dir().join(format!(
            "netatmo-aac-{}",
            hex(&random_bytes::<8>().unwrap())
        ));
        initialise(&dir).unwrap();
        let path = dir.join("go2rtc.yaml");
        let (old, mut cfg) = load(&path).unwrap();
        cfg["rtsp"]
            .as_mapping_mut()
            .unwrap()
            .remove(key("default_query"));
        let streams = get_map_mut(&mut cfg, "streams").unwrap();
        streams.insert(key("room_local"), key("homekit://x"));
        streams.insert(
            key("room_enhanced"),
            Value::Sequence(vec![key(&enhanced("room"))]),
        );
        streams.insert(key("hall_enhanced"), key(&enhanced("hall")));
        streams.insert(key("custom_enhanced"), key("custom recipe"));
        let tuned = enhanced("attic").replace("makeup=8,", "makeup=3,");
        streams.insert(key("attic_enhanced"), key(&tuned));
        save(&path, &old, &cfg).unwrap();
        assert_eq!(upgrade_audio(&path).unwrap(), 3);
        assert_eq!(upgrade_audio(&path).unwrap(), 0);
        let (_, new) = load(&path).unwrap();
        assert_eq!(new["rtsp"]["default_query"].as_str(), Some(RTSP_QUERY));
        for name in ["room", "hall"] {
            let item = &new["streams"][format!("{name}_enhanced").as_str()];
            assert_eq!(item[0].as_str(), Some(enhanced(name).as_str()));
            assert_eq!(item[1].as_str(), Some(aac(name).as_str()));
        }
        assert_eq!(new["streams"]["room_local"].as_str(), Some("homekit://x"));
        assert_eq!(
            new["streams"]["custom_enhanced"].as_str(),
            Some("custom recipe")
        );
        assert_eq!(
            new["streams"]["attic_enhanced"].as_str(),
            Some(tuned.as_str())
        );
        let fresh: Value = serde_yaml::from_str(INITIAL).unwrap();
        assert_eq!(fresh["rtsp"]["default_query"].as_str(), Some(RTSP_QUERY));
        fs::remove_dir_all(dir).unwrap();
    }
    #[test]
    fn filter_upgrade() {
        let dir = std::env::temp_dir().join(format!(
            "netatmo-filter-{}",
            hex(&random_bytes::<8>().unwrap())
        ));
        initialise(&dir).unwrap();
        let path = dir.join("go2rtc.yaml");
        let (old, mut cfg) = load(&path).unwrap();
        let folder = "/opt/netatmo-welcome-local";
        let wrap = |name: &str, chain: String, buffered: bool| {
            let tail = if buffered {
                " -max_interleave_delta 100000 -flush_packets 1 -muxdelay 0"
            } else {
                ""
            };
            format!(
                "ffmpeg:{name}_local#video=copy#audio=opus#raw=-af {chain} -ar 48000 -ac 2{tail}"
            )
        };
        let df = |name: &str, makeup: u32, buffered: bool| {
            wrap(
                name,
                FILTER.replace("makeup=8,", &format!("makeup={makeup},")),
                buffered,
            )
        };
        let cam = |name: &str, controls: &str, makeup: u32| {
            wrap(
                name,
                format!(
                    "aformat=channel_layouts=mono,aresample=16000,ladspa=file={folder}/libcamnoise.so:plugin=camnoise_mono:controls={controls},aresample=48000,highpass=f=150,volume=20dB,alimiter=limit=0.9:level=0,acompressor=threshold=0.035:ratio=4:attack=5:release=200:makeup={makeup},alimiter=limit=0.9:level=0"
                ),
                true,
            )
        };
        let streams = get_map_mut(&mut cfg, "streams").unwrap();
        // 0.1.24: DeepFilterNet, gain 2, without and with the buffering flags.
        streams.insert(key("a_enhanced"), key(&df("a", 2, false)));
        streams.insert(
            key("b_enhanced"),
            Value::Sequence(vec![key(&df("b", 2, true))]),
        );
        // 0.1.25 to 0.1.29: the camera-noise filter, any settings, with the AAC item beside it.
        streams.insert(
            key("c_enhanced"),
            Value::Sequence(vec![key(&cam("c", "80|6|12", 8)), key(&aac("c"))]),
        );
        streams.insert(key("d_enhanced"), key(&cam("d", "40|0", 2)));
        streams.insert(key("e_enhanced"), key(&cam("e", "60|3", 2)));
        // Already current, and hand-written recipes, stay as they are.
        let current = enhanced("f").replace(PLUGIN_PATH, &format!("{folder}/{PLUGIN_FILE}"));
        streams.insert(key("f_enhanced"), key(&current));
        streams.insert(key("g_enhanced"), key("custom recipe"));
        let edited = enhanced("h").replace("makeup=8,", "makeup=3,");
        streams.insert(key("h_enhanced"), key(&edited));
        save(&path, &old, &cfg).unwrap();
        assert_eq!(upgrade_filter(&path, |_| false).unwrap(), 0);
        assert_eq!(upgrade_filter(&path, |_| true).unwrap(), 5);
        assert_eq!(upgrade_filter(&path, |_| true).unwrap(), 0);
        let (_, updated) = load(&path).unwrap();
        // The new plugin keeps the old one's folder; its file name depends on the platform.
        let migrated = |name: &str| {
            let plugin = format!("{folder}/{PLUGIN_FILE}");
            enhanced(name).replace(PLUGIN_PATH, &plugin)
        };
        let streams = &updated["streams"];
        assert_eq!(streams["a_enhanced"].as_str(), Some(migrated("a").as_str()));
        assert_eq!(
            streams["b_enhanced"][0].as_str(),
            Some(migrated("b").as_str())
        );
        assert_eq!(
            streams["c_enhanced"][0].as_str(),
            Some(migrated("c").as_str())
        );
        assert_eq!(streams["c_enhanced"][1].as_str(), Some(aac("c").as_str()));
        assert_eq!(streams["d_enhanced"].as_str(), Some(migrated("d").as_str()));
        assert_eq!(streams["e_enhanced"].as_str(), Some(migrated("e").as_str()));
        assert_eq!(streams["f_enhanced"].as_str(), Some(current.as_str()));
        assert_eq!(streams["g_enhanced"].as_str(), Some("custom recipe"));
        assert_eq!(streams["h_enhanced"].as_str(), Some(edited.as_str()));
        fs::remove_dir_all(dir).unwrap();
    }
    #[test]
    fn config_persistence() {
        let dir = std::env::temp_dir().join(format!(
            "netatmo-test-{}-{}",
            std::process::id(),
            hex(&random_bytes::<8>().unwrap())
        ));
        initialise(&dir).unwrap();
        let path = dir.join("go2rtc.yaml");
        let (b, mut v) = load(&path).unwrap();
        get_map_mut(&mut v, "streams")
            .unwrap()
            .insert(key("test_local"), key("test-source"));
        save(&path, &b, &v).unwrap();
        prepare_enhanced(&path, "test").unwrap();
        prepare_enhanced(&path, "test").unwrap();
        initialise(&dir).unwrap();
        apple_enable(&path, "test").unwrap();
        assert!(apple_enable(&path, "test").is_err());
        let (_, v) = load(&path.with_file_name("apple.yaml")).unwrap();
        assert!(
            get_map(&v, "homekit")
                .unwrap()
                .contains_key(key("test_enhanced"))
        );
        assert!(apple_publish(&path).is_err());
        fs::remove_dir_all(dir).unwrap();
    }
}

#[cfg(test)]
#[test]
fn p008_imported_stream_can_be_exported() {
    let dir = std::env::temp_dir().join(format!(
        "netatmo-apple-test-{}-{}",
        std::process::id(),
        hex(&random_bytes::<8>().unwrap())
    ));
    initialise(&dir).unwrap();
    let path = dir.join("go2rtc.yaml");
    let (old, mut cfg) = load(&path).unwrap();
    get_map_mut(&mut cfg, "streams")
        .unwrap()
        .insert(key("room_local"), key("rtsp://192.0.2.10:8556/room"));
    save(&path, &old, &cfg).unwrap();
    let upstream = local_rtsp(&cfg).unwrap();
    apple_enable(&path, "room").unwrap();
    let (_, apple) = load(&path.with_file_name("apple.yaml")).unwrap();
    assert_eq!(
        get_map(&apple, "streams")
            .unwrap()
            .get(key("room_enhanced"))
            .and_then(Value::as_str),
        Some(format!("{upstream}/room_local").as_str())
    );
    assert!(
        get_map(&apple, "homekit")
            .unwrap()
            .contains_key(key("room_enhanced"))
    );
    fs::remove_dir_all(dir).unwrap();
}

#[cfg(test)]
mod null_section_tests {
    use super::*;
    #[test]
    fn an_emptied_streams_section_is_an_empty_mapping() {
        let mut v: Value = serde_yaml::from_str("streams:\napi:\n  listen: x\n").unwrap();
        assert!(get_map(&v, "streams").unwrap().is_empty());
        get_map_mut(&mut v, "streams")
            .unwrap()
            .insert(key("a"), key("b"));
        assert_eq!(get_map(&v, "streams").unwrap().len(), 1);
        assert!(
            get_map(
                &serde_yaml::from_str::<Value>("streams: 3").unwrap(),
                "streams"
            )
            .is_err()
        );
    }
}

#[cfg(test)]
#[test]
fn apple_qr_is_computed_offline_and_refuses_a_paired_accessory() {
    let dir = std::env::temp_dir().join(format!(
        "netatmo-apple-qr-{}-{}",
        std::process::id(),
        hex(&random_bytes::<8>().unwrap())
    ));
    initialise(&dir).unwrap();
    let path = dir.join("go2rtc.yaml");
    let (old, mut cfg) = load(&path).unwrap();
    get_map_mut(&mut cfg, "streams")
        .unwrap()
        .insert(key("room_local"), key("rtsp://192.0.2.10:8556/room"));
    save(&path, &old, &cfg).unwrap();
    apple_enable(&path, "room").unwrap();
    // No service is running: the code still comes from the file.
    let (uri, code) = apple_qr_data(&path, "room").unwrap();
    assert!(uri.starts_with("X-HM://") && uri.ends_with("C110") && uri.len() == 20);
    assert_eq!(code.len(), 10);
    // Same answer again (and the saved copy must agree), also after publishing.
    assert_eq!(apple_qr_data(&path, "room").unwrap().0, uri);
    apple_publish(&path).unwrap();
    apple_publish(&path).unwrap(); // idempotent
    assert_eq!(apple_qr_data(&path, "room").unwrap().0, uri);
    // A second camera can be added after publishing; its code works and the first one is unchanged.
    let (old2, mut cfg2) = load(&path).unwrap();
    get_map_mut(&mut cfg2, "streams")
        .unwrap()
        .insert(key("door_local"), key("rtsp://192.0.2.11:8556/door"));
    save(&path, &old2, &cfg2).unwrap();
    apple_enable(&path, "door").unwrap();
    apple_publish(&path).unwrap();
    let (uri2, _) = apple_qr_data(&path, "door").unwrap();
    assert!(uri2 != uri);
    assert_eq!(apple_qr_data(&path, "room").unwrap().0, uri);
    assert!(apple_qr_data(&path, "other").is_err());
    // Once a Home has paired, the engine records it and there is no code to show.
    let apple = path.with_file_name("apple.yaml");
    let (b, mut a) = load(&apple).unwrap();
    get_map_mut(&mut a, "homekit")
        .unwrap()
        .get_mut(key("room_enhanced"))
        .unwrap()
        .as_mapping_mut()
        .unwrap()
        .insert(
            key("pairings"),
            Value::Sequence(vec![key("client_id=x&client_public=y&permissions=1")]),
        );
    save(&apple, &b, &a).unwrap();
    assert!(apple_qr_data(&path, "room").is_err());
    fs::remove_dir_all(dir).unwrap();
}
