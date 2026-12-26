//! Terminal client for the running app: everything the page does, from a terminal, on Linux and on a
//! Mac (including over SSH). It calls the page's own local API with the private session token, so it
//! gets the same safety checks as the page: the unfinished-pairing guard, stale-record handling,
//! authenticated release with a credential backup, and real video/audio verification.
use super::{
    Result, check_name, error, normalized_pin,
    wifi_setup::{Ask, Terminal},
};
use clap::{Args, Subcommand};
use serde_json::{Value, json};
use std::{
    io::Write,
    net::Ipv4Addr,
    path::{Path, PathBuf},
    time::{Duration, Instant},
};
use url::Url;

#[derive(Args, Clone, Default)]
pub struct Frigate {
    /// Address Frigate uses to reach Welcome (default: this computer, 127.0.0.1).
    #[arg(long)]
    pub host: Option<String>,
    /// Port Frigate uses (default: Welcome's own RTSP port).
    #[arg(long)]
    pub port: Option<u16>,
}

#[derive(Subcommand)]
pub enum Action {
    /// List the cameras in Welcome and the cameras seen on the network.
    List,
    /// Pair an unpaired camera: asks for its name and PIN (hidden), then checks real video.
    Pair {
        #[arg(long)]
        name: Option<String>,
        #[arg(long)]
        ip: Option<Ipv4Addr>,
        /// Do not ask "is the camera ready?" (the PIN is still asked).
        #[arg(long)]
        yes: bool,
        /// Keep looking for the camera for this many seconds (after Wi-Fi setup).
        #[arg(long, default_value_t = 0)]
        wait: u64,
        #[command(flatten)]
        frigate: Frigate,
    },
    /// Print the lines to paste into Frigate for the cameras in Welcome.
    Show {
        #[command(flatten)]
        frigate: Frigate,
    },
    /// Take over a camera that is already paired (for example by go2rtc), using keys from a file.
    Import {
        name: String,
        /// The go2rtc file that holds the pairing (`-` reads it from standard input).
        #[arg(long)]
        from: PathBuf,
        /// The stream key in that file (default: NAME_local).
        #[arg(long)]
        stream: Option<String>,
        #[arg(long)]
        ip: Option<Ipv4Addr>,
        #[arg(long)]
        yes: bool,
        #[command(flatten)]
        frigate: Frigate,
    },
    /// Ask a camera to forget this Welcome (authenticated unpairing; keys are backed up first).
    Release {
        name: String,
        /// Remove the entry without asking the camera (it was reset, is off or is gone).
        #[arg(long)]
        force: bool,
        #[arg(long)]
        yes: bool,
    },
    /// Restart the camera service.
    Restart,
}

pub struct Client {
    origin: String,
    token: String,
    agent: ureq::Agent,
}

impl Client {
    pub fn open(data_dir: &Path) -> Result<Self> {
        let link = super::gui::session_link(data_dir).map_err(|_| {
            error("Welcome is not running here (no private session found). Start it with ./install.sh, then try again.")
        })?;
        Self::from_link(&link)
    }

    pub fn from_link(link: &str) -> Result<Self> {
        let (origin, token) = link
            .split_once("/#")
            .ok_or_else(|| error("Invalid private session"))?;
        let agent: ureq::Agent = ureq::Agent::config_builder()
            .proxy(None)
            .max_redirects(0)
            .http_status_as_error(false)
            .timeout_global(Some(Duration::from_secs(240)))
            .build()
            .into();
        Ok(Self {
            origin: origin.to_owned(),
            token: token.to_owned(),
            agent,
        })
    }

    fn call(&self, route: &str, body: Option<&Value>) -> Result<Value> {
        let url = format!("{}{route}", self.origin);
        let sent = match body {
            None => self
                .agent
                .get(&url)
                .header("X-Netatmo-Session", &self.token)
                .call(),
            Some(b) => self
                .agent
                .post(&url)
                .header("Origin", &self.origin)
                .header("X-Netatmo-Session", &self.token)
                .content_type("application/json")
                .send(b.to_string().as_str()),
        };
        let mut response = sent.map_err(|_| {
            error("Could not reach Welcome. Is it running? (./install.sh starts it.)")
        })?;
        let status = response.status().as_u16();
        let text = response.body_mut().read_to_string().unwrap_or_default();
        let value: Value =
            serde_json::from_str(&text).map_err(|_| error("Welcome gave no usable answer."))?;
        if let Some(e) = value["error"].as_str() {
            return Err(error(e));
        }
        if status >= 400 {
            return Err(error(&format!("Welcome refused the request ({status}).")));
        }
        Ok(value)
    }
}

struct Seen {
    name: String,
    ip: Ipv4Addr,
    device_id: Option<String>,
    port: Option<u64>,
    available: bool,
    configured: Option<String>,
}

fn discover(client: &Client) -> Result<Vec<Seen>> {
    let reply = client.call("/api/discover", Some(&json!({})))?;
    Ok(reply["cameras"]
        .as_array()
        .map(|a| {
            a.iter()
                .filter_map(|c| {
                    Some(Seen {
                        name: c["name"].as_str()?.to_owned(),
                        ip: c["ip"].as_str()?.parse().ok()?,
                        device_id: c["deviceId"].as_str().map(str::to_owned),
                        port: c["port"].as_u64(),
                        available: c["available"].as_bool().unwrap_or(false),
                        configured: c["configured"].as_str().map(str::to_owned),
                    })
                })
                .collect()
        })
        .unwrap_or_default())
}

fn state_cameras(client: &Client) -> Result<(Vec<(String, bool)>, u64)> {
    let state = client.call("/api/state", None)?;
    let cams = state["cameras"]
        .as_array()
        .map(|a| {
            a.iter()
                .filter_map(|c| {
                    Some((
                        c["name"].as_str()?.to_owned(),
                        c["enhanced"].as_bool().unwrap_or(false),
                    ))
                })
                .collect()
        })
        .unwrap_or_default();
    Ok((cams, state["ports"]["rtsp"].as_u64().unwrap_or(8554)))
}

fn frigate_lines(
    out: &mut dyn Write,
    cams: &[(String, bool)],
    rtsp: u64,
    f: &Frigate,
) -> Result<()> {
    let host = f.host.clone().unwrap_or_else(|| "127.0.0.1".to_owned());
    let port = f.port.map(u64::from).unwrap_or(rtsp);
    writeln!(out, "go2rtc:\n  streams:")?;
    for (name, enhanced) in cams {
        let base = format!("rtsp://{host}:{port}/{name}");
        writeln!(out, "    {name}:")?;
        if *enhanced {
            let sources = include_str!("frigate-enhanced.yaml.in")
                .replace("{url}", &format!("{base}_enhanced"));
            write!(out, "{sources}")?;
        } else {
            writeln!(out, "      - {base}_local")?;
        }
    }
    writeln!(out, "cameras:")?;
    for (name, enhanced) in cams {
        writeln!(out, "  {name}:\n    ffmpeg:")?;
        if *enhanced {
            writeln!(
                out,
                "      output_args:\n        record: preset-record-generic-audio-copy"
            )?;
        }
        writeln!(
            out,
            "      inputs:\n        - path: rtsp://127.0.0.1:8554/{name}\n          input_args: preset-rtsp-restream\n          roles: [detect, record]"
        )?;
    }
    Ok(())
}

fn show(client: &Client, out: &mut dyn Write, f: &Frigate) -> Result<()> {
    let (cams, rtsp) = state_cameras(client)?;
    if cams.is_empty() {
        writeln!(out, "No cameras are in Welcome yet. Pair one first.")?;
        return Ok(());
    }
    writeln!(
        out,
        "Add this to Frigate's config.yml, then restart Frigate:"
    )?;
    frigate_lines(out, &cams, rtsp, f)?;
    writeln!(
        out,
        "\n(The address and port are the ones Frigate uses to reach Welcome: pass --host and --port if Frigate runs elsewhere, for example in Docker.)"
    )?;
    Ok(())
}

fn list(client: &Client, out: &mut dyn Write) -> Result<()> {
    let (cams, _) = state_cameras(client)?;
    writeln!(out, "In Welcome:")?;
    if cams.is_empty() {
        writeln!(out, "  (none)")?;
    }
    for (name, enhanced) in &cams {
        writeln!(
            out,
            "  {name}{}",
            if *enhanced { "  (enhanced audio)" } else { "" }
        )?;
    }
    writeln!(out, "Seen on the network:")?;
    for c in discover(client)? {
        let status = match (&c.configured, c.available) {
            (Some(n), _) => format!("in Welcome as {n}"),
            (None, true) => "unpaired, ready to pair".to_owned(),
            (None, false) => "paired to something else".to_owned(),
        };
        writeln!(out, "  {} | {} | {status}", c.name, c.ip)?;
    }
    Ok(())
}

fn verify(client: &Client, out: &mut dyn Write, name: &str) -> Result<()> {
    writeln!(out, "Checking real video and audio from the camera...")?;
    for _ in 0..6 {
        let r = client.call("/api/verify", Some(&json!({"name": name})))?;
        if !r["video"].is_null() {
            writeln!(
                out,
                "Video confirmed{}.",
                if r["audio"].is_null() {
                    " (no audio seen yet)"
                } else {
                    ", audio confirmed"
                }
            )?;
            return Ok(());
        }
        std::thread::sleep(Duration::from_secs(2));
    }
    Err(error(
        "The camera was saved, but no video was confirmed yet. Do not pair again: check ./doctor.sh, the camera's power and network, then run `list`.",
    ))
}

fn confirm(ask: &mut dyn Ask, yes: bool, prompt: &str) -> Result<bool> {
    if yes {
        return Ok(true);
    }
    Ok(matches!(ask.line(prompt)?.trim(), "y" | "Y"))
}

pub fn pair(
    client: &Client,
    ask: &mut dyn Ask,
    out: &mut dyn Write,
    name: Option<String>,
    ip: Option<Ipv4Addr>,
    yes: bool,
    wait: u64,
    f: &Frigate,
) -> Result<()> {
    let deadline = Instant::now() + Duration::from_secs(wait);
    let mut seen;
    loop {
        seen = discover(client)?;
        let ready = seen
            .iter()
            .any(|c| c.available && ip.is_none_or(|want| want == c.ip));
        if ready || Instant::now() >= deadline {
            break;
        }
        std::thread::sleep(Duration::from_secs(3));
    }
    let ready: Vec<&Seen> = seen
        .iter()
        .filter(|c| c.available && ip.is_none_or(|want| want == c.ip))
        .collect();
    let camera = match ready.as_slice() {
        [] => {
            let have: Vec<String> = seen.iter().filter_map(|c| c.configured.clone()).collect();
            return Err(error(&format!(
                "No unpaired camera found. It must be powered, on this network and not paired to anything else.{}",
                if have.is_empty() {
                    String::new()
                } else {
                    format!(
                        " Already in Welcome: {}. (`show` prints their Frigate lines.)",
                        have.join(", ")
                    )
                }
            )));
        }
        [one] => *one,
        many => {
            for (i, c) in many.iter().enumerate() {
                writeln!(out, "  {}  {} | {}", i + 1, c.name, c.ip)?;
            }
            loop {
                let n = ask.line("Which camera? ")?;
                if let Some(c) = n
                    .trim()
                    .parse::<usize>()
                    .ok()
                    .and_then(|n| n.checked_sub(1))
                    .and_then(|n| many.get(n))
                {
                    break *c;
                }
                writeln!(out, "  Type one of the numbers.")?;
            }
        }
    };
    writeln!(out, "Found: {} | {}", camera.name, camera.ip)?;
    let name = match name {
        Some(n) => {
            check_name(&n)?;
            n
        }
        None => loop {
            let n = ask.line("Name for this camera (for example door): ")?;
            if check_name(n.trim()).is_ok() {
                break n.trim().to_owned();
            }
            writeln!(
                out,
                "  Use lower-case letters, digits and underscore, starting with a letter."
            )?;
        },
    };
    if !confirm(
        ask,
        yes,
        "Pairing changes the camera's HomeKit state. Is it unpaired and ready? [y/N] ",
    )? {
        writeln!(out, "Nothing changed.")?;
        return Ok(());
    }
    let pin = normalized_pin(&ask.secret("PIN from the camera's label, 8 digits (hidden): ")?)?;
    writeln!(
        out,
        "Pairing {name} at {}. This takes a few seconds...",
        camera.ip
    )?;
    client.call(
        "/api/pair",
        Some(
            &json!({"name": name, "ip": camera.ip.to_string(), "pin": pin, "confirmed": true,
                     "device_id": camera.device_id, "port": camera.port, "from_discovery": true}),
        ),
    )?;
    writeln!(out, "Paired and saved.")?;
    verify(client, out, &name)?;
    show(client, out, f)
}

/// The `homekit://` source for `stream` in a go2rtc file (plain or quoted). Never printed.
pub fn homekit_url(text: &str, stream: &str) -> Option<String> {
    text.lines().find_map(|line| {
        let value = line
            .trim_start()
            .strip_prefix(stream)?
            .strip_prefix(':')?
            .trim();
        let value = value.trim_matches(['\'', '"']);
        let end = value.find(['\'', '"', ' ', '\t']).unwrap_or(value.len());
        value[..end]
            .starts_with("homekit://")
            .then(|| value[..end].to_owned())
    })
}

pub fn import(
    client: &Client,
    ask: &mut dyn Ask,
    out: &mut dyn Write,
    name: &str,
    from: &Path,
    stream: Option<&str>,
    ip: Option<Ipv4Addr>,
    yes: bool,
    f: &Frigate,
) -> Result<()> {
    check_name(name)?;
    // `--from -` reads the file from standard input (a container cannot see the host's files).
    let text = if from == Path::new("-") {
        let mut t = String::new();
        std::io::Read::read_to_string(&mut std::io::stdin(), &mut t)?;
        t
    } else {
        std::fs::read_to_string(from)
            .map_err(|_| error(&format!("Cannot read {} (check the path).", from.display())))?
    };
    let key = stream
        .map(str::to_owned)
        .unwrap_or_else(|| format!("{name}_local"));
    let url = homekit_url(&text, &key).ok_or_else(|| {
        error(&format!(
            "No homekit source named '{key}' in that file. Use --stream KEY."
        ))
    })?;
    let ip = match ip {
        Some(ip) => ip,
        None => Url::parse(&url)?.host_str().and_then(|h| h.parse().ok()).ok_or_else(|| error("The file's address is not an IPv4 address: give the camera's current one with --ip."))?,
    };
    let seen = discover(client)?;
    if !seen.iter().any(|c| c.ip == ip && !c.available) {
        let names: Vec<String> = seen
            .iter()
            .map(|c| format!("{} | {}", c.name, c.ip))
            .collect();
        return Err(error(&format!(
            "Welcome does not see a paired camera at {ip} (it saw: {}). The camera must be reachable and announced on this network (mDNS); give its current address with --ip.",
            if names.is_empty() {
                "none".to_owned()
            } else {
                names.join("; ")
            }
        )));
    }
    writeln!(
        out,
        "Found a paired camera at {ip}. The keys in {} will be used for '{name}'. The old setup keeps working; nothing is deleted.",
        from.display()
    )?;
    if !confirm(ask, yes, "Use this existing pairing? [y/N] ")? {
        writeln!(out, "Nothing changed.")?;
        return Ok(());
    }
    client.call(
        "/api/import-homekit",
        Some(&json!({"name": name, "ip": ip.to_string(), "url": url, "confirmed": true})),
    )?;
    writeln!(out, "Imported.")?;
    verify(client, out, name)?;
    show(client, out, f)
}

pub fn release(
    client: &Client,
    ask: &mut dyn Ask,
    out: &mut dyn Write,
    name: &str,
    force: bool,
    yes: bool,
) -> Result<()> {
    check_name(name)?;
    writeln!(
        out,
        "This tells the camera '{name}' to forget this Welcome. The camera confirms, the keys are backed up privately first, and it can then be paired again (here or anywhere) without a factory reset. Anything using '{name}' from Welcome (Frigate) stops getting video."
    )?;
    if !confirm(ask, yes, &format!("Release '{name}'? [y/N] "))? {
        writeln!(out, "Nothing changed.")?;
        return Ok(());
    }
    client.call("/api/remove", Some(&json!({"name": name, "force": force})))?;
    writeln!(
        out,
        "Released. '{name}' is unpaired and available. Pair it again with: pair --name {name}"
    )?;
    Ok(())
}

pub fn run(data_dir: &Path, action: &Action) -> Result<()> {
    let client = Client::open(data_dir)?;
    let (mut ask, mut out) = (Terminal, std::io::stdout());
    match action {
        Action::List => list(&client, &mut out),
        Action::Pair {
            name,
            ip,
            yes,
            wait,
            frigate,
        } => pair(
            &client,
            &mut ask,
            &mut out,
            name.clone(),
            *ip,
            *yes,
            *wait,
            frigate,
        ),
        Action::Show { frigate } => show(&client, &mut out, frigate),
        Action::Import {
            name,
            from,
            stream,
            ip,
            yes,
            frigate,
        } => import(
            &client,
            &mut ask,
            &mut out,
            name,
            from,
            stream.as_deref(),
            *ip,
            *yes,
            frigate,
        ),
        Action::Release { name, force, yes } => {
            release(&client, &mut ask, &mut out, name, *force, *yes)
        }
        Action::Restart => {
            client.call("/api/restart", Some(&json!({})))?;
            println!("Restarting the camera service.");
            Ok(())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{Arc, Mutex};
    use tiny_http::{Header, Response, Server};

    struct Script(Vec<String>);
    impl Ask for Script {
        fn line(&mut self, _: &str) -> Result<String> {
            if self.0.is_empty() {
                return Err(error("No answer was given"));
            }
            Ok(self.0.remove(0))
        }
        fn secret(&mut self, p: &str) -> Result<String> {
            self.line(p)
        }
    }
    fn script(a: &[&str]) -> Script {
        Script(a.iter().map(|s| s.to_string()).collect())
    }

    fn hv(r: &tiny_http::Request, n: &str) -> Option<String> {
        r.headers()
            .iter()
            .find(|x| x.field.to_string().eq_ignore_ascii_case(n))
            .map(|x| x.value.to_string())
    }

    /// A fake app: checks the session token and Origin like the real one and records requests.
    fn fake(discover: Value) -> (Client, Arc<Mutex<Vec<(String, Value)>>>) {
        let server = Server::http("127.0.0.1:0").unwrap();
        let port = server.server_addr().to_ip().unwrap().port();
        let seen = Arc::new(Mutex::new(Vec::new()));
        let log = seen.clone();
        std::thread::spawn(move || {
            for mut request in server.incoming_requests() {
                let token = hv(&request, "X-Netatmo-Session");
                let origin = hv(&request, "Origin");
                let origin_ok = request.method() == &tiny_http::Method::Get
                    || origin.as_deref() == Some(&format!("http://127.0.0.1:{port}"));
                let (code, reply) = if token.as_deref() != Some("tok") || !origin_ok {
                    (
                        403,
                        json!({"error": "Private setup session required. Reopen the launcher."}),
                    )
                } else {
                    let mut body = String::new();
                    request.as_reader().read_to_string(&mut body).unwrap();
                    let body: Value = serde_json::from_str(&body).unwrap_or(Value::Null);
                    let route = request.url().to_owned();
                    log.lock().unwrap().push((route.clone(), body));
                    (
                        200,
                        match route.as_str() {
                            "/api/state" => {
                                json!({"cameras": [{"name": "door", "enhanced": true}], "ports": {"rtsp": 8554}})
                            }
                            "/api/discover" => discover.clone(),
                            "/api/verify" => {
                                json!({"video": {"codec": "h264"}, "audio": {"codec": "opus"}, "timedOut": false})
                            }
                            _ => json!({"ok": true}),
                        },
                    )
                };
                let _ = request.respond(
                    Response::from_string(reply.to_string())
                        .with_status_code(code)
                        .with_header(
                            Header::from_bytes("Content-Type", "application/json").unwrap(),
                        ),
                );
            }
        });
        (
            Client::from_link(&format!("http://127.0.0.1:{port}/#tok")).unwrap(),
            seen,
        )
    }

    fn cams() -> Value {
        json!({"cameras": [
            {"name": "Netatmo-Welcome-a", "ip": "10.0.0.5", "deviceId": "02:00:00:00:00:01", "port": 5001, "available": true, "pairingStatus": "ready"},
            {"name": "Netatmo-Welcome-b", "ip": "10.0.0.6", "deviceId": "02:00:00:00:00:02", "port": 5001, "available": false, "configured": null, "pairingStatus": "paired"}]})
    }

    #[test]
    fn pair_sends_the_pin_only_to_the_app_verifies_media_and_prints_frigate_lines() {
        let (client, seen) = fake(cams());
        let mut out = Vec::new();
        pair(
            &client,
            &mut script(&["door2", "y", "1234-5678"]),
            &mut out,
            None,
            None,
            false,
            0,
            &Frigate {
                host: Some("172.18.0.1".into()),
                port: Some(18554),
            },
        )
        .unwrap();
        let out = String::from_utf8(out).unwrap();
        assert!(!out.contains("12345678") && !out.contains("1234-5678"));
        assert!(out.contains("Video confirmed, audio confirmed"));
        assert!(out.contains("rtsp://172.18.0.1:18554/door_enhanced"));
        let log = seen.lock().unwrap();
        let (_, body) = log.iter().find(|(r, _)| r == "/api/pair").unwrap();
        assert_eq!(body["pin"], "12345678");
        assert_eq!(body["name"], "door2");
        assert_eq!(body["ip"], "10.0.0.5");
        assert_eq!(body["device_id"], "02:00:00:00:00:01");
        assert_eq!(body["confirmed"], true);
        assert_eq!(body["from_discovery"], true);
        assert!(log.iter().any(|(r, _)| r == "/api/verify"));
    }

    #[test]
    fn declining_the_ready_question_changes_nothing() {
        let (client, seen) = fake(cams());
        let mut out = Vec::new();
        pair(
            &client,
            &mut script(&["door2", "n"]),
            &mut out,
            None,
            None,
            false,
            0,
            &Frigate::default(),
        )
        .unwrap();
        assert!(!seen.lock().unwrap().iter().any(|(r, _)| r == "/api/pair"));
    }

    #[test]
    fn no_unpaired_camera_gives_a_helpful_error() {
        let (client, _) = fake(
            json!({"cameras": [{"name": "x", "ip": "10.0.0.6", "available": false, "configured": "door"}]}),
        );
        let e = pair(
            &client,
            &mut script(&[]),
            &mut Vec::new(),
            Some("a".into()),
            None,
            true,
            0,
            &Frigate::default(),
        )
        .unwrap_err()
        .to_string();
        assert!(e.contains("No unpaired camera") && e.contains("door"));
    }

    #[test]
    fn a_wrong_token_is_refused_by_the_app() {
        let (good, _) = fake(cams());
        let bad = Client::from_link(&format!("{}/#wrong", good.origin)).unwrap();
        assert!(
            list(&bad, &mut Vec::new())
                .unwrap_err()
                .to_string()
                .contains("Private setup session")
        );
    }

    #[test]
    fn homekit_url_is_found_plain_or_quoted_and_only_for_the_named_stream() {
        let file = "streams:\n  a_local: 'homekit://10.0.0.6:5001?device_id=X&client_private=SECRET'\n  b_local: homekit://10.0.0.7:5001?device_id=Y\n  c: rtsp://x\n";
        assert!(homekit_url(file, "a_local").unwrap().contains("10.0.0.6"));
        assert!(
            homekit_url(file, "b_local")
                .unwrap()
                .ends_with("device_id=Y")
        );
        assert_eq!(homekit_url(file, "c"), None);
        assert_eq!(homekit_url(file, "missing"), None);
    }

    #[test]
    fn import_uses_the_files_keys_without_printing_them() {
        let (client, seen) = fake(cams());
        let file = std::env::temp_dir().join(format!("wl-import-{}.yaml", std::process::id()));
        std::fs::write(&file, "streams:\n  lr_local: 'homekit://10.0.0.6:5001?device_id=02:00:00:00:00:02&client_private=SECRET'\n").unwrap();
        let mut out = Vec::new();
        import(
            &client,
            &mut script(&["y"]),
            &mut out,
            "lr",
            &file,
            Some("lr_local"),
            None,
            false,
            &Frigate::default(),
        )
        .unwrap();
        let _ = std::fs::remove_file(&file);
        let out = String::from_utf8(out).unwrap();
        assert!(!out.contains("SECRET") && !out.contains("client_private"));
        let log = seen.lock().unwrap();
        let (_, body) = log
            .iter()
            .find(|(r, _)| r == "/api/import-homekit")
            .unwrap();
        assert_eq!(body["ip"], "10.0.0.6");
        assert!(body["url"].as_str().unwrap().contains("SECRET"));
        assert_eq!(body["confirmed"], true);
    }

    #[test]
    fn import_refuses_when_the_camera_is_not_seen_as_paired() {
        let (client, _) = fake(json!({"cameras": []}));
        let file = std::env::temp_dir().join(format!("wl-import2-{}.yaml", std::process::id()));
        std::fs::write(&file, "lr_local: homekit://10.0.0.9:5001?device_id=Z\n").unwrap();
        let e = import(
            &client,
            &mut script(&[]),
            &mut Vec::new(),
            "lr",
            &file,
            Some("lr_local"),
            None,
            true,
            &Frigate::default(),
        )
        .unwrap_err()
        .to_string();
        let _ = std::fs::remove_file(&file);
        assert!(e.contains("does not see a paired camera"));
    }

    #[test]
    fn release_asks_first_and_sends_the_name() {
        let (client, seen) = fake(cams());
        release(
            &client,
            &mut script(&["n"]),
            &mut Vec::new(),
            "door",
            false,
            false,
        )
        .unwrap();
        assert!(!seen.lock().unwrap().iter().any(|(r, _)| r == "/api/remove"));
        release(
            &client,
            &mut script(&["y"]),
            &mut Vec::new(),
            "door",
            false,
            false,
        )
        .unwrap();
        let log = seen.lock().unwrap();
        let (_, body) = log.iter().find(|(r, _)| r == "/api/remove").unwrap();
        assert_eq!(
            (body["name"].as_str(), body["force"].as_bool()),
            (Some("door"), Some(false))
        );
    }

    #[test]
    fn frigate_keeps_h264_out_of_the_audio_converter() {
        let mut out = Vec::new();
        frigate_lines(
            &mut out,
            &[("door".into(), true), ("room".into(), false)],
            8554,
            &Frigate::default(),
        )
        .unwrap();
        let yaml: serde_yaml::Value = serde_yaml::from_slice(&out).unwrap();
        let streams = &yaml["go2rtc"]["streams"];
        let door = streams["door"].as_sequence().unwrap();
        assert_eq!(door.len(), 2);
        assert_eq!(door[0], "rtsp://127.0.0.1:8554/door_enhanced?video");
        assert_eq!(
            door[1],
            "ffmpeg:rtsp://127.0.0.1:8554/door_enhanced?audio=opus#audio=aac#audio=opus#raw=-max_interleave_delta 20000 -flush_packets 1 -muxdelay 0"
        );
        assert_eq!(streams["room"][0], "rtsp://127.0.0.1:8554/room_local");
        let ffmpeg = &yaml["cameras"]["door"]["ffmpeg"];
        assert_eq!(ffmpeg["inputs"].as_sequence().unwrap().len(), 1);
        assert_eq!(
            ffmpeg["output_args"]["record"],
            "preset-record-generic-audio-copy"
        );
        assert!(
            yaml["cameras"]["room"]["ffmpeg"]
                .get("output_args")
                .is_none()
        );
    }

    #[test]
    fn show_prints_the_chosen_address_and_the_enhanced_stream() {
        let (client, _) = fake(cams());
        let mut out = Vec::new();
        show(
            &client,
            &mut out,
            &Frigate {
                host: Some("172.18.0.1".into()),
                port: Some(18554),
            },
        )
        .unwrap();
        assert!(
            String::from_utf8(out)
                .unwrap()
                .contains("rtsp://172.18.0.1:18554/door_enhanced?video")
        );
    }
}
