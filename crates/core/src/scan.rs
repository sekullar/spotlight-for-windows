//! Disk scan. Same roots, depths and skip rules as `scan()` / `walk()` in the 1.x JavaScript (Windows part).

use crate::kind::Kind;
use crate::search::Item;
use crate::text::norm;
use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Clone, Copy, PartialEq)]
enum Mode {
    Apps,
    Files,
}

struct Sink {
    items: Vec<Item>,
    seen_apps: HashSet<String>,
}

impl Sink {
    fn push(&mut self, name: String, path: String, kind: Kind) {
        let it = Item::new(name, path, kind);
        if kind == Kind::App {
            if !self.seen_apps.insert(it.n.clone()) {
                return;
            }
        }
        self.items.push(it);
    }
}

fn walk(dir: &Path, depth: u32, mode: Mode, sink: &mut Sink) {
    let Ok(rd) = fs::read_dir(dir) else { return };
    for e in rd.flatten() {
        let name_os = e.file_name();
        let Some(name) = name_os.to_str() else { continue };
        if name.starts_with('.') || name == "node_modules" || name == "$RECYCLE.BIN" {
            continue;
        }
        let Ok(ft) = e.file_type() else { continue };
        let p = e.path();
        if ft.is_dir() {
            if mode == Mode::Files {
                sink.push(name.to_string(), p.to_string_lossy().into_owned(), Kind::Folder);
            }
            if depth > 0 {
                walk(&p, depth - 1, mode, sink);
            }
        } else if ft.is_file() {
            let (base, ext) = match name.rfind('.') {
                Some(i) if i > 0 => (&name[..i], name[i + 1..].to_lowercase()),
                _ => (name, String::new()),
            };
            let path = p.to_string_lossy().into_owned();
            match mode {
                Mode::Apps => {
                    let lb = base.to_lowercase();
                    let skip = ["uninstall", "readme", "license", "help"].iter().any(|w| lb.contains(w));
                    if ext == "lnk" && !skip {
                        sink.push(base.to_string(), path, Kind::App);
                    }
                }
                Mode::Files => {
                    if ext == "lnk" || ext == "url" {
                        sink.push(base.to_string(), path, Kind::App); // desktop / game shortcuts
                    } else {
                        sink.push(name.to_string(), path, Kind::from_ext(&ext));
                    }
                }
            }
        }
    }
}

fn env_dir(var: &str, fallback: &str) -> PathBuf {
    std::env::var_os(var).map(PathBuf::from).unwrap_or_else(|| PathBuf::from(fallback))
}

/// Start menu shortcuts first, then the user folders, then every app the Start menu lists (Store apps included).
pub fn scan() -> Vec<Item> {
    let mut sink = Sink { items: Vec::new(), seen_apps: HashSet::new() };

    let app_roots = [
        env_dir("ProgramData", "C:\\ProgramData").join(["Microsoft", "Windows", "Start Menu", "Programs"].iter().collect::<PathBuf>()),
        env_dir("APPDATA", "").join(["Microsoft", "Windows", "Start Menu", "Programs"].iter().collect::<PathBuf>()),
    ];
    for r in &app_roots {
        walk(r, 5, Mode::Apps, &mut sink);
    }

    let mut roots: Vec<PathBuf> = [
        dirs::desktop_dir(),
        dirs::document_dir(),
        dirs::download_dir(),
        dirs::picture_dir(),
        dirs::audio_dir(),
        dirs::video_dir(),
        Some(env_dir("PUBLIC", "C:\\Users\\Public").join("Desktop")),
    ]
    .into_iter()
    .flatten()
    .collect();
    let mut seen = HashSet::new();
    roots.retain(|r| seen.insert(r.clone()));
    for r in &roots {
        walk(r, 4, Mode::Files, &mut sink);
    }

    for (name, path) in crate::startapps::list() {
        sink.push(name, path, Kind::App);
    }
    sink.items
}

/// Used by tests: the same dedup key the scan uses.
pub fn app_key(name: &str) -> String {
    norm(name)
}
