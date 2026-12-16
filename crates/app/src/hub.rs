//! Sentinel Hub page. Hub already shows the pages that apps announce in `%APPDATA%\SentinelHub\bridge\<appId>.json`
//! (the 1.x Electron version did the same through `hubbridge.js`), so Hub needs no change: Spotlight serves its own small
//! settings page on 127.0.0.1, protected by a random token in the URL path, and writes the announcement file.
//! The same page opens in the browser from the tray menu ("Settings...") when Hub is not around.

use serde_json::{json, Value};
use std::io::Read;
use std::path::PathBuf;
use std::sync::Arc;

const PAGE: &str = include_str!("../assets/settings.html");

/// (channel, argument) -> result, answered on the UI thread by the caller
pub type Handler = Arc<dyn Fn(String, Value) -> Value + Send + Sync>;

fn bridge_file() -> PathBuf {
    let base = std::env::var_os("APPDATA").map(PathBuf::from).unwrap_or_else(|| PathBuf::from("."));
    base.join("SentinelHub").join("bridge").join("spotlight.json")
}

pub fn page_url(port: u16, token: &str) -> String {
    format!("http://127.0.0.1:{}/{}/settings/", port, token)
}

pub fn remove_announcement() {
    if let Ok(b) = std::fs::read(bridge_file()) {
        if let Ok(v) = serde_json::from_slice::<Value>(&b) {
            if v["pid"].as_u64() == Some(std::process::id() as u64) {
                let _ = std::fs::remove_file(bridge_file());
            }
        }
    }
}

fn random_token() -> String {
    use std::collections::hash_map::RandomState;
    use std::hash::{BuildHasher, Hasher};
    let mut out = String::new();
    for i in 0..2u64 {
        let mut h = RandomState::new().build_hasher();
        h.write_u64(i ^ 0x9e37_79b9);
        h.write_u32(std::process::id());
        out.push_str(&format!("{:016x}", h.finish()));
    }
    out
}

fn respond(req: tiny_http::Request, code: u16, ctype: &str, body: String) {
    let h = tiny_http::Header::from_bytes(&b"Content-Type"[..], ctype.as_bytes()).unwrap();
    let c = tiny_http::Header::from_bytes(&b"Cache-Control"[..], &b"no-store"[..]).unwrap();
    let _ = req.respond(tiny_http::Response::from_string(body).with_status_code(code).with_header(h).with_header(c));
}

/// Starts the server. Returns (port, token).
pub fn start(version: &'static str, handler: Handler, api: crate::api::Api) -> Option<(u16, String)> {
    let server = tiny_http::Server::http("127.0.0.1:0").ok()?;
    let port = server.server_addr().to_ip()?.port();
    let token = random_token();

    let info = json!({
        "appId": "spotlight",
        "title": "Spotlight",
        "version": version,
        "pid": std::process::id(),
        "port": port,
        "token": token,
        "pages": [{"id": "settings", "title": "Spotlight", "url": page_url(port, &token), "width": 460, "height": 520}],
    });
    if let Some(dir) = bridge_file().parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    let _ = std::fs::write(bridge_file(), info.to_string());

    let tok = token.clone();
    std::thread::spawn(move || {
        for mut req in server.incoming_requests() {
            let mut host = String::new();
            let mut origin = String::new();
            for h in req.headers() {
                match h.field.as_str().as_str().to_ascii_lowercase().as_str() {
                    "host" => host = h.value.as_str().to_string(),
                    "origin" => origin = h.value.as_str().to_string(),
                    _ => {}
                }
            }
            let host_ok = host == format!("127.0.0.1:{}", port) || host == format!("localhost:{}", port);
            if !host_ok {
                respond(req, 403, "text/plain", String::new());
                continue;
            }
            let url = req.url().to_string();
            let path = url.split('?').next().unwrap_or("");
            let parts: Vec<&str> = path.split('/').filter(|s| !s.is_empty()).collect();
            if parts.first().copied() != Some(tok.as_str()) {
                respond(req, 404, "text/plain", String::new());
                continue;
            }
            let method = req.method().as_str().to_string();
            match (method.as_str(), parts.get(1).copied()) {
                ("GET", Some("settings")) => respond(req, 200, "text/html; charset=utf-8", PAGE.to_string()),
                ("POST", Some("rpc")) => {
                    let own = [format!("http://127.0.0.1:{}", port), format!("http://localhost:{}", port)];
                    if !origin.is_empty() && !own.contains(&origin) {
                        respond(req, 403, "text/plain", String::new());
                        continue;
                    }
                    let mut body = String::new();
                    let _ = req.as_reader().take(64 * 1024).read_to_string(&mut body);
                    let v: Value = serde_json::from_str(&body).unwrap_or(Value::Null);
                    let channel = v["channel"].as_str().unwrap_or("").to_string();
                    let arg = v["args"].get(0).cloned().unwrap_or(Value::Null);
                    let out = match channel.as_str() {
                        "cfg:get" | "cfg:set" => json!({"ok": true, "result": handler(channel, arg)}),
                        "state" => json!({"ok": true, "result": {
                            "scanning": api.scanning.load(std::sync::atomic::Ordering::Relaxed),
                            "count": api.count.load(std::sync::atomic::Ordering::Relaxed)
                        }}),
                        "strings" => json!({"ok": true, "result": crate::api::js_strings(&api)}),
                        "search" => json!({"ok": true, "result": crate::api::js_search(&api, arg.as_str().unwrap_or(""))}),
                        "icon" => json!({"ok": true, "result": arg.as_str().and_then(crate::api::icon_for)}),
                        "open" => {
                            let item = v["args"].get(0).cloned().unwrap_or(Value::Null);
                            let reveal = v["args"].get(1).and_then(|m| m.as_str()) == Some("reveal");
                            crate::api::js_open(&api, &item, reveal);
                            json!({"ok": true, "result": Value::Null})
                        }
                        "resize" | "hide" => json!({"ok": true, "result": Value::Null}),
                        "cfg:probe" => {
                            let cur = handler("cfg:get".into(), Value::Null);
                            let token = cur["dynamicBarToken"].as_str().unwrap_or("").to_string();
                            json!({"ok": true, "result": crate::api::dynbar_running(&token)})
                        }
                        _ => json!({"ok": false, "error": "unknown channel"}),
                    };
                    respond(req, 200, "application/json", out.to_string());
                }
                _ => respond(req, 404, "text/plain", String::new()),
            }
        }
    });
    Some((port, token))
}
