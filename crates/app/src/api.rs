//! Local API for Dynamic Bar. Same protocol as `startApi()` in the 1.x `main.js`, so Dynamic Bar needs no change:
//!   link file `~/.dynbar-ecosystem/spotlight.json` = { app, port, token, pid }, written while the integration is on;
//!   `Authorization: Bearer <token>`, Host must be 127.0.0.1 / localhost, no Origin header;
//!   GET /status, GET /search?q=, GET /icon?id=, POST /open {id, mode}.
//! Results are numbered when they are handed out and /open only accepts such a number (never a path from the wire).

use crate::strings::{self, Strings};
use spotlight_core::{calc, Cmd, Hit, Index, Kind};
use std::collections::HashMap;
use std::io::Read;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

pub enum Action {
    Quit,
    Rescan,
}

#[derive(Clone)]
enum Issued {
    Calc(f64),
    Cmd(Cmd),
    Web(String),
    Item(usize, String), // index, path (checked again when opened)
}

#[derive(Clone)]
pub struct Api {
    pub index: Arc<Mutex<Index>>,
    pub enabled: Arc<AtomicBool>,
    pub strings: Arc<Mutex<&'static Strings>>,
    pub scanning: Arc<AtomicBool>,
    pub count: Arc<AtomicUsize>,
    pub data: PathBuf,
    pub on_action: Arc<dyn Fn(Action) + Send + Sync>,
}

pub fn link_dir() -> PathBuf {
    std::env::var_os("USERPROFILE").map(PathBuf::from).unwrap_or_else(|| PathBuf::from(".")).join(".dynbar-ecosystem")
}

fn link_file() -> PathBuf {
    link_dir().join("spotlight.json")
}

fn token() -> String {
    // 16 random bytes from the system clock mixed with the process id and a stack address; only has to be unguessable by
    // other local programs for the life of the process, like the 1.x `crypto.randomBytes(16)`
    use std::collections::hash_map::RandomState;
    use std::hash::{BuildHasher, Hasher};
    let mut out = String::new();
    for i in 0..2u64 {
        let mut h = RandomState::new().build_hasher();
        h.write_u64(i);
        h.write_u32(std::process::id());
        out.push_str(&format!("{:016x}", h.finish()));
    }
    out
}

pub fn write_link(port: u16, token: &str) {
    let _ = std::fs::create_dir_all(link_dir());
    let j = format!("{{\"app\":\"spotlight-clone\",\"port\":{},\"token\":\"{}\",\"pid\":{}}}", port, token, std::process::id());
    let _ = std::fs::write(link_file(), j);
}

pub fn remove_link() {
    if let Ok(b) = std::fs::read(link_file()) {
        if let Ok(v) = serde_json::from_slice::<serde_json::Value>(&b) {
            if v["pid"].as_u64() == Some(std::process::id() as u64) {
                let _ = std::fs::remove_file(link_file());
            }
        }
    }
}

fn json_header() -> tiny_http::Header {
    tiny_http::Header::from_bytes(&b"Content-Type"[..], &b"application/json; charset=utf-8"[..]).unwrap()
}

fn reply(req: tiny_http::Request, code: u16, v: serde_json::Value) {
    let _ = req.respond(tiny_http::Response::from_string(v.to_string()).with_status_code(code).with_header(json_header()));
}

fn query_param(url: &str, key: &str) -> Option<String> {
    let q = url.split_once('?')?.1;
    for pair in q.split('&') {
        let (k, v) = pair.split_once('=').unwrap_or((pair, ""));
        if k == key {
            return Some(percent_decode(v));
        }
    }
    None
}

fn percent_decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        match b[i] {
            b'+' => out.push(b' '),
            b'%' if i + 2 < b.len() => {
                if let Ok(v) = u8::from_str_radix(&s[i + 1..i + 3], 16) {
                    out.push(v);
                    i += 2;
                } else {
                    out.push(b'%');
                }
            }
            c => out.push(c),
        }
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn host_ok(h: &str) -> bool {
    let host = h.split(':').next().unwrap_or("").to_ascii_lowercase();
    host == "127.0.0.1" || host == "localhost"
}

/// Starts the server on a free port. Returns (port, token). The thread lives until the process ends.
pub fn start(api: Api) -> Option<(u16, String)> {
    let server = tiny_http::Server::http("127.0.0.1:0").ok()?;
    let port = server.server_addr().to_ip()?.port();
    let tok = token();
    let tok2 = tok.clone();
    std::thread::spawn(move || {
        let issued: Mutex<(u64, HashMap<u64, Issued>)> = Mutex::new((1, HashMap::new()));
        for mut req in server.incoming_requests() {
            let mut host = String::new();
            let mut auth = String::new();
            let mut origin = false;
            for h in req.headers() {
                let n = h.field.as_str().as_str().to_ascii_lowercase();
                match n.as_str() {
                    "host" => host = h.value.as_str().to_string(),
                    "authorization" => auth = h.value.as_str().to_string(),
                    "origin" => origin = true,
                    _ => {}
                }
            }
            if origin || !host_ok(&host) {
                reply(req, 403, serde_json::json!({"error": "forbidden"}));
                continue;
            }
            if !api.enabled.load(Ordering::Relaxed) {
                reply(req, 403, serde_json::json!({"error": "integration off"}));
                continue;
            }
            if auth != format!("Bearer {}", tok2) {
                reply(req, 401, serde_json::json!({"error": "unauthorized"}));
                continue;
            }
            let url = req.url().to_string();
            let path = url.split('?').next().unwrap_or("").to_string();
            let method = req.method().as_str().to_string();
            let st: &'static Strings = *api.strings.lock().unwrap();

            match (method.as_str(), path.as_str()) {
                ("GET", "/status") => {
                    reply(
                        req,
                        200,
                        serde_json::json!({
                            "app": "spotlight-clone",
                            "version": env!("CARGO_PKG_VERSION"),
                            "scanning": api.scanning.load(Ordering::Relaxed),
                            "count": api.count.load(Ordering::Relaxed),
                            "strings": {
                                "placeholder": st.placeholder,
                                "scanning": st.scanning,
                                "itemsReady": st.items_ready,
                                "footer": {"open": st.footer[0], "reveal": st.footer[1], "quick": st.footer[2], "close": st.footer[3], "admin": st.footer[4]},
                                "locale": st.locale,
                            }
                        }),
                    );
                }
                ("GET", "/search") => {
                    let q = query_param(&url, "q").unwrap_or_default();
                    let (hits, items): (Vec<Hit>, Vec<(String, String, Kind)>) = {
                        let ix = api.index.lock().unwrap();
                        let hits = ix.search(&q);
                        let items = hits
                            .iter()
                            .map(|h| match h {
                                Hit::Item { idx, .. } => (ix.items[*idx].name.clone(), ix.items[*idx].path.clone(), ix.items[*idx].kind),
                                _ => (String::new(), String::new(), Kind::Other),
                            })
                            .collect();
                        (hits, items)
                    };
                    let mut out = Vec::new();
                    let mut iss = issued.lock().unwrap();
                    for (i, h) in hits.iter().take(40).enumerate() {
                        let id = iss.0;
                        iss.0 += 1;
                        let (name, it_path, it_kind) = &items[i];
                        let (group, kind, name, sub, top, has_icon, rec) = match h {
                            Hit::Calc(v) => (st.group[8].to_string(), "calc", format!("= {}", calc::show(*v)), Some(st.copy_hint.to_string()), false, false, Issued::Calc(*v)),
                            Hit::Cmd(c) => (
                                st.group[9].to_string(),
                                "cmd",
                                (if *c == Cmd::Quit { st.cmd_quit } else { st.cmd_rescan }).to_string(),
                                None,
                                false,
                                false,
                                Issued::Cmd(*c),
                            ),
                            Hit::Web(w) => (st.group[10].to_string(), "web", st.web_search.replace("{q}", w), None, false, false, Issued::Web(w.clone())),
                            Hit::Item { group, top, idx } => {
                                let sub = if *it_kind == Kind::App { None } else { dirname(it_path) };
                                (st.group[strings::group_index(*group)].to_string(), it_kind.as_str(), name.clone(), sub, *top, true, Issued::Item(*idx, it_path.clone()))
                            }
                        };
                        let kind_label = match kind {
                            "calc" => st.kind_calc.to_string(),
                            "web" => st.kind_web.to_string(),
                            "cmd" => st.kind_cmd.to_string(),
                            k => st.kind[strings::kind_index(Kind::parse(k))].to_string(),
                        };
                        let mut o = serde_json::json!({"id": id, "group": group, "kind": kind, "kindLabel": kind_label, "name": name, "top": top, "icon": has_icon});
                        if let Some(s) = sub {
                            o["sub"] = serde_json::Value::String(s);
                        }
                        iss.1.insert(id, rec);
                        if iss.1.len() > 400 {
                            if let Some(&old) = iss.1.keys().min() {
                                iss.1.remove(&old);
                            }
                        }
                        out.push(o);
                    }
                    drop(iss);
                    reply(
                        req,
                        200,
                        serde_json::json!({"results": out, "scanning": api.scanning.load(Ordering::Relaxed), "count": api.count.load(Ordering::Relaxed)}),
                    );
                }
                ("GET", "/icon") => {
                    let id: u64 = query_param(&url, "id").and_then(|v| v.parse().ok()).unwrap_or(0);
                    let rec = issued.lock().unwrap().1.get(&id).cloned();
                    match rec {
                        Some(Issued::Item(_, p)) => match icon_data_url(&p) {
                            Some(u) => reply(req, 200, serde_json::json!({"icon": u})),
                            None => reply(req, 200, serde_json::json!({"icon": null})),
                        },
                        _ => reply(req, 404, serde_json::json!({"error": "not found"})),
                    }
                }
                ("POST", "/open") => {
                    let mut body = String::new();
                    let _ = req.as_reader().take(4096).read_to_string(&mut body);
                    let v: serde_json::Value = serde_json::from_str(&body).unwrap_or(serde_json::Value::Null);
                    let id = v["id"].as_u64().unwrap_or(0);
                    let reveal = v["mode"].as_str() == Some("reveal");
                    let rec = issued.lock().unwrap().1.get(&id).cloned();
                    match rec {
                        None => reply(req, 404, serde_json::json!({"error": "unknown result"})),
                        Some(r) => {
                            open_issued(&api, r, reveal);
                            reply(req, 200, serde_json::json!({"ok": true}));
                        }
                    }
                }
                _ => reply(req, 404, serde_json::json!({"error": "not found"})),
            }
        }
    });
    Some((port, tok))
}

fn dirname(p: &str) -> Option<String> {
    let cut = p.rfind(['\\', '/'])?;
    if cut == 2 && p.as_bytes().get(1) == Some(&b':') {
        return Some(p[..3].to_string());
    }
    Some(p[..cut].to_string())
}

fn open_issued(api: &Api, r: Issued, reveal: bool) {
    match r {
        Issued::Calc(v) => {
            if let Ok(mut cb) = arboard::Clipboard::new() {
                let _ = cb.set_text(calc::show(v));
            }
        }
        Issued::Web(q) => crate::winapi::shell_open(&format!("https://www.google.com/search?q={}", crate::url_encode(&q))),
        Issued::Cmd(Cmd::Quit) => (api.on_action)(Action::Quit),
        Issued::Cmd(Cmd::Rescan) => (api.on_action)(Action::Rescan),
        Issued::Item(_, path) => {
            if !path.starts_with("shell:") {
                let mut ix = api.index.lock().unwrap();
                ix.record_open(&path);
                let _ = spotlight_core::store::save_usage(&api.data.join("usage.bin"), &ix.usage);
            }
            if reveal && !path.starts_with("shell:") {
                crate::winapi::reveal(&path);
            } else {
                crate::winapi::shell_open(&path);
            }
        }
    }
}

/// PNG of the shell icon as a data URL (what the Electron version returned from `getFileIcon`).
fn icon_data_url(path: &str) -> Option<String> {
    use base64::Engine;
    // the request thread has no COM apartment yet
    #[cfg(windows)]
    unsafe {
        let _ = windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_APARTMENTTHREADED);
    }
    let px = crate::icons::load_pixels(path)?;
    // premultiplied -> straight alpha for PNG
    let mut rgba = px.rgba;
    for p in rgba.chunks_exact_mut(4) {
        let a = p[3] as u32;
        if a != 0 && a != 255 {
            for c in &mut p[..3] {
                *c = ((*c as u32 * 255 + a / 2) / a).min(255) as u8;
            }
        }
    }
    let mut png_bytes = Vec::new();
    {
        let mut enc = png::Encoder::new(&mut png_bytes, px.w, px.h);
        enc.set_color(png::ColorType::Rgba);
        enc.set_depth(png::BitDepth::Eight);
        let mut w = enc.write_header().ok()?;
        w.write_image_data(&rgba).ok()?;
    }
    Some(format!("data:image/png;base64,{}", base64::engine::general_purpose::STANDARD.encode(png_bytes)))
}

// ---- calling Dynamic Bar --------------------------------------------------------------------------------------------

#[derive(serde::Deserialize)]
struct DynLink {
    app: String,
    port: u16,
    #[serde(default)]
    token: String,
    #[serde(default)]
    pid: u32,
}

fn dynbar_link() -> Option<DynLink> {
    let b = std::fs::read(link_dir().join("dynamic-bar.json")).ok()?;
    let l: DynLink = serde_json::from_slice(&b).ok()?;
    (l.app == "dynamic-bar").then_some(l)
}

/// One small HTTP request to Dynamic Bar (127.0.0.1 only). Returns (status, body); `None` when nobody answers.
pub fn dynbar_request(method: &str, path: &str, body: Option<&str>, user_token: &str, timeout_ms: u64) -> Option<(u16, String)> {
    use std::io::Write;
    use std::net::{SocketAddr, TcpStream};
    use std::time::Duration;
    let link = dynbar_link();
    // no link file, or the process that wrote it is gone: nobody to ask (a refused local connection takes ~2 s on Windows)
    if !link.as_ref().is_some_and(|l| crate::winapi::process_alive(l.pid)) {
        return None;
    }
    let port = link.as_ref().map(|l| l.port).unwrap_or(47800);
    let token = if !user_token.is_empty() { user_token.to_string() } else { link.map(|l| l.token).unwrap_or_default() };
    let addr: SocketAddr = format!("127.0.0.1:{}", port).parse().ok()?;
    let t = Duration::from_millis(timeout_ms);
    let mut s = TcpStream::connect_timeout(&addr, t).ok()?;
    s.set_read_timeout(Some(t)).ok()?;
    s.set_write_timeout(Some(t)).ok()?;
    let body = body.unwrap_or("");
    let mut head = format!("{} {} HTTP/1.1\r\nHost: 127.0.0.1:{}\r\nConnection: close\r\nContent-Type: application/json\r\n", method, path, port);
    if !token.is_empty() {
        head.push_str(&format!("Authorization: Bearer {}\r\n", token));
    }
    head.push_str(&format!("Content-Length: {}\r\n\r\n{}", body.len(), body));
    s.write_all(head.as_bytes()).ok()?;
    let mut buf = Vec::new();
    let _ = s.take(8192).read_to_end(&mut buf);
    let text = String::from_utf8_lossy(&buf).into_owned();
    let (h, b) = text.split_once("\r\n\r\n")?;
    let code: u16 = h.split_whitespace().nth(1)?.parse().ok()?;
    Some((code, b.to_string()))
}

pub fn dynbar_running(user_token: &str) -> bool {
    matches!(dynbar_request("GET", "/", None, user_token, 500), Some((200, b)) if b == "dynamic-bar")
}


// ---- the older "page" shape: what Sentinel Hub's Spotlight view asks for (channels search / open / state / strings / icon) ----

/// Results as the 1.x main process returned them: [{group, kind, name, path?, sub?, top?, value?, action?, url?}]
pub fn js_search(api: &Api, q: &str) -> serde_json::Value {
    let st: &'static Strings = *api.strings.lock().unwrap();
    let ix = api.index.lock().unwrap();
    let mut out = Vec::new();
    for h in ix.search(q) {
        out.push(match h {
            Hit::Calc(v) => serde_json::json!({"group": st.group[8], "kind": "calc", "name": format!("= {}", calc::show(v)), "value": v, "sub": st.copy_hint}),
            Hit::Cmd(c) => serde_json::json!({
                "group": st.group[9], "kind": "cmd",
                "name": if c == Cmd::Quit { st.cmd_quit } else { st.cmd_rescan },
                "action": if c == Cmd::Quit { "quit" } else { "rescan" }
            }),
            Hit::Web(w) => serde_json::json!({
                "group": st.group[10], "kind": "web", "name": st.web_search.replace("{q}", &w),
                "url": format!("https://www.google.com/search?q={}", crate::url_encode(&w))
            }),
            Hit::Item { group, top, idx } => {
                let it = &ix.items[idx];
                let mut o = serde_json::json!({
                    "group": st.group[strings::group_index(group)], "kind": it.kind.as_str(), "name": it.name, "path": it.path, "top": top
                });
                if let Some(s) = it.sub() {
                    o["sub"] = serde_json::Value::String(s.to_string());
                }
                o
            }
        });
    }
    serde_json::Value::Array(out)
}

/// Opens one result handed in by the page. Only things this index knows (or the web / calculator / command kinds) are acted on.
pub fn js_open(api: &Api, r: &serde_json::Value, reveal: bool) {
    match r["kind"].as_str().unwrap_or("") {
        "calc" => {
            if let Some(v) = r["value"].as_f64() {
                open_issued(api, Issued::Calc(v), false);
            }
        }
        "web" => {
            let u = r["url"].as_str().unwrap_or("");
            if u.starts_with("https://www.google.com/search?q=") {
                crate::winapi::shell_open(u);
            }
        }
        "cmd" => match r["action"].as_str() {
            Some("quit") => (api.on_action)(Action::Quit),
            Some("rescan") => (api.on_action)(Action::Rescan),
            _ => {}
        },
        _ => {
            if let Some(p) = r["path"].as_str() {
                let known = p.starts_with("shell:") && api.index.lock().unwrap().items.iter().any(|i| i.path == p)
                    || api.index.lock().unwrap().items.iter().any(|i| i.path == p);
                if known {
                    open_issued(api, Issued::Item(0, p.to_string()), reveal);
                }
            }
        }
    }
}

pub fn js_strings(api: &Api) -> serde_json::Value {
    let st: &'static Strings = *api.strings.lock().unwrap();
    serde_json::json!({
        "placeholder": st.placeholder, "scanning": st.scanning, "itemsReady": st.items_ready, "copyHint": st.copy_hint,
        "locale": st.locale, "cmdQuit": st.cmd_quit, "cmdRescan": st.cmd_rescan,
        "footer": {"open": st.footer[0], "reveal": st.footer[1], "quick": st.footer[2], "close": st.footer[3], "admin": st.footer[4]},
    })
}

pub fn icon_for(path: &str) -> Option<String> {
    icon_data_url(path)
}
