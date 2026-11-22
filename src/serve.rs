//! Hosting the web version (web/dist): File > Open web version in browser (this computer only),
//! `wsplus --serve-web [folder] [port]`, and service mode, `wsplus --service [port] [folder]`,
//! which opens no window and can be reached from other computers on the network. Besides the
//! files it answers `/api/airport-events` with the FAA's airport delays, which a web page can't
//! fetch itself (the FAA allows no other sites, CORS); the web version asks this address instead.

use std::io::{BufRead, BufReader, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Component, Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, Instant};

/// The relay's address on the server (the web version asks it relative to its own page).
pub const AIRPORT_EVENTS: &str = crate::airports::RELAY;
/// How long one FAA answer is reused, so many viewers make one request.
const FAA_REUSE: Duration = Duration::from_secs(120);

fn content_type(p: &Path) -> &'static str {
    match p.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase().as_str() {
        "html" => "text/html; charset=utf-8",
        "js" => "text/javascript",
        "wasm" => "application/wasm",
        "json" => "application/json",
        "png" => "image/png",
        "zip" => "application/zip",
        _ => "application/octet-stream",
    }
}

static FAA_CACHE: Mutex<Option<(Instant, Vec<u8>)>> = Mutex::new(None);

/// The FAA's airport events, fetched with the system's TLS (the FAA's firewall refuses the
/// built-in one) and reused for two minutes.
fn faa_events() -> Result<Vec<u8>, String> {
    if let Ok(c) = FAA_CACHE.lock() {
        if let Some((at, body)) = c.as_ref() {
            if at.elapsed() < FAA_REUSE {
                return Ok(body.clone());
            }
        }
    }
    let agent = native_tls::TlsConnector::new()
        .map(|t| ureq::AgentBuilder::new().tls_connector(std::sync::Arc::new(t)))
        .unwrap_or_else(|_| ureq::AgentBuilder::new())
        .timeout(Duration::from_secs(20))
        .build();
    let resp = agent.get(crate::airports::FAA_EVENTS).set("User-Agent", "WeatherStarPlus/4.2 (service)").call().map_err(|e| e.to_string())?;
    let mut body = Vec::new();
    std::io::Read::read_to_end(&mut resp.into_reader(), &mut body).map_err(|e| e.to_string())?;
    if let Ok(mut c) = FAA_CACHE.lock() {
        *c = Some((Instant::now(), body.clone()));
    }
    Ok(body)
}

/// The weather relay: `/api/fetch?url=<address>` fetches the address for the page. Only the
/// services WeatherSTAR Plus uses are allowed, so it can't be used to reach anything else.
pub const FETCH: &str = "api/fetch";
const ALLOWED_HOSTS: [&str; 5] = ["api.weather.gov", "opengeo.ncep.noaa.gov", "gibs.earthdata.nasa.gov", "nowcoast.noaa.gov", "nasstatus.faa.gov"];
/// How long a relayed answer is reused (every viewer of the same place asks the same addresses).
const RELAY_REUSE: Duration = Duration::from_secs(60);

type Relayed = (Instant, u16, String, Vec<u8>);
static RELAY_CACHE: Mutex<Option<std::collections::HashMap<String, Relayed>>> = Mutex::new(None);

fn allowed(url: &str) -> bool {
    url.strip_prefix("https://").and_then(|r| r.split('/').next()).map(|host| ALLOWED_HOSTS.contains(&host)).unwrap_or(false)
}

/// %XX and + decoding for the relayed address.
fn decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        match b[i] {
            b'%' if i + 2 < b.len() => {
                match u8::from_str_radix(&s[i + 1..i + 3], 16) {
                    Ok(v) => {
                        out.push(v);
                        i += 3;
                        continue;
                    }
                    Err(_) => out.push(b'%'),
                }
            }
            b'+' => out.push(b' '),
            c => out.push(c),
        }
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Fetches one allowed address (system TLS, which the FAA also accepts), reusing a recent answer.
fn relay(url: &str, accept: Option<&str>) -> (u16, String, Vec<u8>) {
    let key = format!("{}|{url}", accept.unwrap_or(""));
    if let Ok(mut c) = RELAY_CACHE.lock() {
        let map = c.get_or_insert_with(Default::default);
        if let Some((at, code, kind, body)) = map.get(&key) {
            if at.elapsed() < RELAY_REUSE {
                return (*code, kind.clone(), body.clone());
            }
        }
    }
    static AGENT: std::sync::OnceLock<ureq::Agent> = std::sync::OnceLock::new();
    let agent = AGENT.get_or_init(|| {
        native_tls::TlsConnector::new()
            .map(|t| ureq::AgentBuilder::new().tls_connector(std::sync::Arc::new(t)))
            .unwrap_or_else(|_| ureq::AgentBuilder::new())
            .timeout(Duration::from_secs(20))
            .build()
    });
    let mut req = agent.get(url).set("User-Agent", "WeatherStarPlus/4.2 (service relay)");
    if let Some(a) = accept {
        req = req.set("Accept", a);
    }
    let (code, resp) = match req.call() {
        Ok(r) => (200, r),
        Err(ureq::Error::Status(code, r)) => (code, r),
        Err(e) => {
            log(&format!("relay {url}: {e}"));
            return (502, "text/plain".into(), e.to_string().into_bytes());
        }
    };
    let kind = resp.content_type().to_string();
    let mut body = Vec::new();
    if std::io::Read::read_to_end(&mut resp.into_reader(), &mut body).is_err() {
        return (502, "text/plain".into(), b"relay: read failed".to_vec());
    }
    if code == 200 {
        if let Ok(mut c) = RELAY_CACHE.lock() {
            let map = c.get_or_insert_with(Default::default);
            if map.len() > 400 {
                map.retain(|_, v| v.0.elapsed() < RELAY_REUSE);
            }
            map.insert(key, (Instant::now(), code, kind.clone(), body.clone()));
        }
    }
    (code, kind, body)
}

fn status_line(code: u16) -> String {
    let word = match code {
        200 => "OK",
        403 => "Forbidden",
        404 => "Not Found",
        502 => "Bad Gateway",
        _ => "Error",
    };
    format!("{code} {word}")
}

fn send(s: &mut TcpStream, status: &str, kind: &str, body: &[u8]) {
    // Any page may read the relay (a web version hosted elsewhere can point at this service).
    let head = format!("HTTP/1.1 {status}\r\nContent-Type: {kind}\r\nContent-Length: {}\r\nAccess-Control-Allow-Origin: *\r\nCache-Control: no-cache\r\nConnection: close\r\n\r\n", body.len());
    let _ = s.write_all(head.as_bytes()).and_then(|_| s.write_all(body));
}

fn answer(mut s: TcpStream, root: &Path) {
    // The request line and its headers (only Accept is used, for the relay).
    let mut line = String::new();
    let mut accept = None;
    {
        let mut reader = BufReader::new(&s);
        if reader.read_line(&mut line).is_err() {
            return;
        }
        let mut h = String::new();
        while reader.read_line(&mut h).map(|n| n > 0).unwrap_or(false) && h.trim() != "" {
            if let Some((k, v)) = h.split_once(':') {
                if k.trim().eq_ignore_ascii_case("accept") && v.trim() != "*/*" {
                    accept = Some(v.trim().to_string());
                }
            }
            h.clear();
        }
    }
    let target = line.split_whitespace().nth(1).unwrap_or("/");
    let rel = target.split(['?', '#']).next().unwrap_or("/").trim_start_matches('/');
    if rel == FETCH {
        let url = target.split_once("url=").map(|(_, u)| decode(u.split('&').next().unwrap_or(""))).unwrap_or_default();
        if !allowed(&url) {
            send(&mut s, &status_line(403), "text/plain", b"only the weather services WeatherSTAR Plus uses can be relayed");
            return;
        }
        let (code, kind, body) = relay(&url, accept.as_deref());
        send(&mut s, &status_line(code), &kind, &body);
        return;
    }
    if rel == AIRPORT_EVENTS {
        match faa_events() {
            Ok(body) => send(&mut s, "200 OK", "application/json", &body),
            Err(e) => {
                log(&format!("FAA: {e}"));
                send(&mut s, "502 Bad Gateway", "text/plain", format!("FAA: {e}").as_bytes());
            }
        }
        return;
    }
    let rel = if rel.is_empty() { "index.html" } else { rel };
    let rel = rel.replace("%20", " ");
    // Only files under the folder: no "..", no drive letters.
    let safe = Path::new(&rel).components().all(|c| matches!(c, Component::Normal(_)));
    let file = root.join(&rel);
    // Streamed, so the large datapacks aren't read into memory first.
    match (safe, std::fs::File::open(&file)) {
        (true, Ok(mut f)) => {
            let len = f.metadata().map(|m| m.len()).unwrap_or(0);
            let head = format!("HTTP/1.1 200 OK\r\nContent-Type: {}\r\nContent-Length: {len}\r\nCache-Control: no-cache\r\nConnection: close\r\n\r\n", content_type(&file));
            let _ = s.write_all(head.as_bytes()).and_then(|_| std::io::copy(&mut f, &mut s).map(|_| ()));
        }
        _ => send(&mut s, "404 Not Found", "text/plain", b"not found"),
    }
}

/// The built web version: web/dist next to the program or up to four folders above it (the
/// debug build is app/target/debug/wsplus.exe, so app/web/dist).
pub fn web_dir() -> Option<PathBuf> {
    let mut dirs: Vec<PathBuf> = std::env::current_exe().ok().map(|e| e.ancestors().skip(1).take(4).map(Path::to_path_buf).collect()).unwrap_or_default();
    dirs.push(PathBuf::from("."));
    dirs.into_iter().map(|d| d.join("web").join("dist")).find(|d| d.join("index.html").is_file())
}

/// Starts serving `root` in the background on the first free port from `port`; returns the port.
/// `public` listens on every network address (other computers can open it), otherwise only on
/// this computer.
pub fn start(root: PathBuf, port: u16, public: bool) -> Result<u16, String> {
    if !root.join("index.html").is_file() {
        return Err(format!("{} has no index.html; build it first with web/build-web.ps1", root.display()));
    }
    let host = if public { "0.0.0.0" } else { "127.0.0.1" };
    let (listener, port) = (port..port + 20)
        .find_map(|p| TcpListener::bind((host, p)).ok().map(|l| (l, p)))
        .ok_or_else(|| format!("no free port from {port}"))?;
    std::thread::spawn(move || {
        for s in listener.incoming().flatten() {
            let root = root.clone();
            std::thread::spawn(move || answer(s, &root));
        }
    });
    Ok(port)
}

/// Where service mode writes what it's doing (it has no window): service.log beside the settings.
pub fn log_path() -> PathBuf {
    crate::config::profile_path().with_file_name("service.log")
}

pub fn log(msg: &str) {
    let path = log_path();
    if let Some(d) = path.parent() {
        let _ = std::fs::create_dir_all(d);
    }
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(&path) {
        let _ = writeln!(f, "{} {msg}", chrono::Local::now().format("%Y-%m-%d %H:%M:%S"));
    }
}
