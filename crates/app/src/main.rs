#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod api;
mod hub;
mod icons;
mod settings;
mod strings;
mod winapi;
mod winkey;

use global_hotkey::hotkey::{Code, HotKey, Modifiers};
use global_hotkey::{GlobalHotKeyEvent, GlobalHotKeyManager, HotKeyState};
use settings::Settings;
use slint::winit_030::{winit, EventResult, WinitWindowAccessor};
use slint::{ComponentHandle, Model, ModelRc, SharedPixelBuffer, SharedString, VecModel};
use spotlight_core::{calc, scan, store, Cmd, Hit, Index, Kind};
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use strings::Strings;

slint::include_modules!();

const WIDTH: f32 = 680.0;
const BAR: f32 = 64.0;
const HEADER_H: f32 = 30.0;
const ROW_H: f32 = 44.0;
const TOP_H: f32 = 58.0;
const LIST_MAX: f32 = 460.0;
const FOOTER_H: f32 = 30.0;

struct State {
    index: Arc<Mutex<Index>>,
    hits: Vec<Hit>,
    row_hit: Vec<Option<usize>>,   // row -> hit (None for group headers)
    row_path: Vec<Option<String>>, // row -> path, for the icon
    sel: usize,                    // selected hit
    icons: HashMap<String, slint::Image>,
    asked: std::collections::HashSet<String>,
    model: Rc<VecModel<Row>>,
    strings: &'static Strings,
    settings: Settings,
    visible: bool,
    shown_at: std::time::Instant,
    scanning: bool,
    data: std::path::PathBuf,
    api_enabled: Arc<AtomicBool>,
    api_strings: Arc<Mutex<&'static Strings>>,
    scanning_flag: Arc<AtomicBool>,
    count_flag: Arc<AtomicUsize>,
    api_token: String,
    api_port: u16,
    hub_url: String,
}

type Shared = Rc<RefCell<State>>;

fn main() {
    if !winapi::single_instance() {
        return;
    }
    // the OpenGL renderer would load the graphics driver (+100 MB): always the software renderer
    if std::env::var_os("SLINT_BACKEND").is_none() {
        std::env::set_var("SLINT_BACKEND", "winit-software");
    }
    settings::import_from_electron();
    let data = settings::data_dir();
    let settings = Settings::load();
    let strings = strings::by_code(&settings.lang);

    // index: what was saved last time, then a fresh scan in the background
    let items = store::load_index(&data.join("index.bin")).unwrap_or_default();
    let usage = store::load_usage(&data.join("usage.bin")).unwrap_or_default();
    let count_flag = Arc::new(AtomicUsize::new(items.len()));
    let index = Arc::new(Mutex::new(Index { items, usage }));
    let api_enabled = Arc::new(AtomicBool::new(settings.dynamic_bar));
    let api_strings = Arc::new(Mutex::new(strings));
    let scanning_flag = Arc::new(AtomicBool::new(false));

    let ui = Bar::new().unwrap();
    let model: Rc<VecModel<Row>> = Rc::new(VecModel::default());
    ui.set_rows(ModelRc::from(model.clone()));

    let state: Shared = Rc::new(RefCell::new(State {
        index: index.clone(),
        hits: Vec::new(),
        row_hit: Vec::new(),
        row_path: Vec::new(),
        sel: 0,
        icons: HashMap::new(),
        asked: Default::default(),
        model,
        strings,
        settings,
        visible: false,
        shown_at: std::time::Instant::now(),
        scanning: false,
        data: data.clone(),
        api_enabled: api_enabled.clone(),
        api_strings: api_strings.clone(),
        scanning_flag: scanning_flag.clone(),
        count_flag: count_flag.clone(),
        api_token: String::new(),
        api_port: 0,
        hub_url: String::new(),
    }));

    // ---- local API for Dynamic Bar (answers 403 while the integration is off)
    {
        let on_action: Arc<dyn Fn(api::Action) + Send + Sync> = Arc::new(|a| {
            let _ = slint::invoke_from_event_loop(move || {
                ACTIONS.with(|f| {
                    if let Some(f) = f.borrow().as_ref() {
                        f(a);
                    }
                });
            });
        });
        let api_ctx = api::Api {
            index: index.clone(),
            enabled: api_enabled.clone(),
            strings: api_strings.clone(),
            scanning: scanning_flag.clone(),
            count: count_flag.clone(),
            data: data.clone(),
            on_action,
        };
        API_CTX.with(|c| *c.borrow_mut() = Some(api_ctx.clone()));
        let started = api::start(api_ctx);
        if let Some((port, token)) = started {
            let mut s = state.borrow_mut();
            s.api_port = port;
            s.api_token = token.clone();
            if s.settings.dynamic_bar {
                api::write_link(port, &token);
            }
        }
        let (w, st) = (ui.as_weak(), state.clone());
        ACTIONS.with(|f| {
            *f.borrow_mut() = Some(Box::new(move |a| match a {
                api::Action::Quit => {
                    let _ = slint::quit_event_loop();
                }
                api::Action::Rescan => {
                    if let Some(ui) = w.upgrade() {
                        start_scan(&ui, &st);
                    }
                }
            }));
        });
    }

    // ---- settings page for Sentinel Hub (and the browser)
    {
        let handler: hub::Handler = Arc::new(|channel, arg| {
            let (tx, rx) = std::sync::mpsc::channel();
            let _ = slint::invoke_from_event_loop(move || {
                let v = HUB_RPC.with(|f| f.borrow().as_ref().map(|f| f(channel, arg)).unwrap_or(serde_json::Value::Null));
                let _ = tx.send(v);
            });
            rx.recv_timeout(std::time::Duration::from_secs(3)).unwrap_or(serde_json::Value::Null)
        });
        let ctx = API_CTX.with(|c| c.borrow().clone()).unwrap();
        if let Some((port, token)) = hub::start(env!("CARGO_PKG_VERSION"), handler, ctx) {
            state.borrow_mut().hub_url = hub::page_url(port, &token);
        }
        let (w, st) = (ui.as_weak(), state.clone());
        HUB_RPC.with(|f| {
            *f.borrow_mut() = Some(Box::new(move |channel, arg| match w.upgrade() {
                Some(ui) => hub_rpc(&ui, &st, &channel, &arg),
                None => serde_json::Value::Null,
            }));
        });
    }
    apply_strings(&ui, &state);

    // ---- icon loader: workers -> UI thread
    let loader = {
        let weak = ui.as_weak();
        let st_slot: Arc<Mutex<Option<()>>> = Arc::new(Mutex::new(None));
        let _ = st_slot;
        Arc::new(icons::IconLoader::new(move |path, _gen, px| {
            let weak = weak.clone();
            let _ = slint::invoke_from_event_loop(move || {
                if let Some(ui) = weak.upgrade() {
                    ICON_EVENT.with(|f| {
                        if let Some(f) = f.borrow().as_ref() {
                            f(&ui, path, px);
                        }
                    });
                }
            });
        }))
    };
    {
        let state = state.clone();
        let loader = loader.clone();
        ICON_EVENT.with(|f| {
            *f.borrow_mut() = Some(Box::new(move |ui, path, px| {
                let Some(px) = px else { return };
                let buf = SharedPixelBuffer::<slint::Rgba8Pixel>::clone_from_slice(&px.rgba, px.w, px.h);
                let img = slint::Image::from_rgba8_premultiplied(buf);
                let mut s = state.borrow_mut();
                if s.icons.len() > 300 {
                    s.icons.clear();
                    s.asked.clear();
                }
                s.icons.insert(path.clone(), img.clone());
                for (i, p) in s.row_path.iter().enumerate() {
                    if p.as_deref() == Some(path.as_str()) {
                        if let Some(mut r) = s.model.row_data(i) {
                            r.icon = img.clone();
                            r.has_icon = true;
                            s.model.set_row_data(i, r);
                        }
                    }
                }
                let _ = (ui, &loader);
            }));
        });
    }

    // ---- UI callbacks
    {
        let (weak, state, loader) = (ui.as_weak(), state.clone(), loader.clone());
        ui.on_edited(move |q| {
            if let Some(ui) = weak.upgrade() {
                do_search(&ui, &state, &loader, q.as_str());
            }
        });
    }
    {
        let (weak, state) = (ui.as_weak(), state.clone());
        ui.on_moved(move |row| {
            let mut s = state.borrow_mut();
            if let Some(Some(h)) = s.row_hit.get(row as usize).copied() {
                if s.sel != h {
                    s.sel = h;
                    drop(s);
                    if let Some(ui) = weak.upgrade() {
                        sync_selection(&ui, &state);
                    }
                }
            }
        });
    }
    {
        let (weak, state) = (ui.as_weak(), state.clone());
        ui.on_activate(move |row, mode| {
            let hit = state.borrow().row_hit.get(row as usize).copied().flatten();
            if let (Some(h), Some(ui)) = (hit, weak.upgrade()) {
                activate(&ui, &state, h, mode);
            }
        });
    }
    for dir in [-1i32, 1] {
        let (weak, state) = (ui.as_weak(), state.clone());
        let f = move || {
            let n = state.borrow().hits.len();
            if n == 0 {
                return;
            }
            {
                let mut s = state.borrow_mut();
                s.sel = ((s.sel as i32 + dir + n as i32) as usize) % n;
            }
            if let Some(ui) = weak.upgrade() {
                sync_selection(&ui, &state);
            }
        };
        if dir < 0 {
            ui.on_key_up(f);
        } else {
            ui.on_key_down(f);
        }
    }
    {
        let (weak, state) = (ui.as_weak(), state.clone());
        ui.on_key_enter(move |mode| {
            let (n, sel) = {
                let s = state.borrow();
                (s.hits.len(), s.sel)
            };
            if n > 0 {
                if let Some(ui) = weak.upgrade() {
                    activate(&ui, &state, sel, mode);
                }
            }
        });
    }
    {
        let (weak, state, loader) = (ui.as_weak(), state.clone(), loader.clone());
        ui.on_key_escape(move || {
            if let Some(ui) = weak.upgrade() {
                if !ui.get_query().is_empty() {
                    ui.set_query(SharedString::new());
                    do_search(&ui, &state, &loader, "");
                } else {
                    hide(&ui, &state);
                }
            }
        });
    }
    {
        let (weak, state) = (ui.as_weak(), state.clone());
        ui.on_key_quick(move |n| {
            let n = n as usize;
            let ok = n < state.borrow().hits.len();
            if let (true, Some(ui)) = (ok, weak.upgrade()) {
                activate(&ui, &state, n, 0);
            }
        });
    }

    // ---- hide when the window loses focus
    {
        let (weak, state) = (ui.as_weak(), state.clone());
        ui.window().on_winit_window_event(move |_w, e| {
            if let winit::event::WindowEvent::Focused(false) = e {
                let (vis, since) = {
                    let s = state.borrow();
                    (s.visible, s.shown_at.elapsed())
                };
                if vis && since > std::time::Duration::from_millis(250) {
                    if let Some(ui) = weak.upgrade() {
                        hide(&ui, &state);
                    }
                }
            }
            EventResult::Propagate
        });
    }

    // ---- hotkey
    let hotkeys = GlobalHotKeyManager::new().ok();
    if let Some(m) = &hotkeys {
        let first = HotKey::new(Some(Modifiers::ALT), Code::Space);
        if m.register(first).is_err() {
            let _ = m.register(HotKey::new(Some(Modifiers::CONTROL), Code::Space));
        }
    }
    {
        let (weak, state) = (ui.as_weak(), state.clone());
        let _ = (&weak, &state);
    }
    spawn_summon_thread(ui.as_weak(), state.clone(), loader.clone());

    if state.borrow().settings.win_key {
        winkey::set_enabled(true, post_summon);
    }

    // ---- tray
    let tray = build_tray(&ui, &state);

    // ---- scan in the background
    start_scan(&ui, &state);

    // development: open at once with a query (SP_SHOW=1 SP_QUERY=...)
    if std::env::var_os("SP_SHOW").is_some() {
        let (w, st, ld) = (ui.as_weak(), state.clone(), loader.clone());
        slint::Timer::single_shot(std::time::Duration::from_millis(1500), move || {
            if let Some(ui) = w.upgrade() {
                show(&ui, &st, &ld);
                if let Ok(q) = std::env::var("SP_QUERY") {
                    ui.set_query(q.as_str().into());
                    do_search(&ui, &st, &ld, &q);
                }
            }
        });
    }

    if let Some(n) = std::env::var("SP_LOOP").ok().and_then(|v| v.parse::<u32>().ok()) {
        let (w, st, ld) = (ui.as_weak(), state.clone(), loader.clone());
        let count = std::rc::Rc::new(std::cell::Cell::new(0u32));
        let timer = slint::Timer::default();
        timer.start(slint::TimerMode::Repeated, std::time::Duration::from_millis(1200), move || {
            if let Some(ui) = w.upgrade() {
                count.set(count.get() + 1);
                if count.get() > n * 2 {
                    let _ = slint::quit_event_loop();
                    return;
                }
                if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(std::env::temp_dir().join("sp-trace.txt")) {
                    use std::io::Write;
                    let wall = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() % 100000).unwrap_or(0);
                    let _ = writeln!(f, "[{:>5}] ---- toggle {}", wall, count.get());
                }
                toggle_bar(&ui, &st, &ld);
            }
        });
        std::mem::forget(timer);
    }

    slint::run_event_loop_until_quit().unwrap();
    api::remove_link();
    hub::remove_announcement();
    drop(tray);
    drop(hotkeys);
}

thread_local! {
    static ICON_EVENT: RefCell<Option<Box<dyn Fn(&Bar, String, Option<icons::Pixels>)>>> = RefCell::new(None);
    static SUMMON: RefCell<Option<Box<dyn Fn()>>> = RefCell::new(None);
    static SUMMON_SHOW: RefCell<Option<Box<dyn Fn()>>> = RefCell::new(None);
    static HUB_RPC: RefCell<Option<Box<dyn Fn(String, serde_json::Value) -> serde_json::Value>>> = RefCell::new(None);
    static API_CTX: RefCell<Option<api::Api>> = RefCell::new(None);
    static ACTIONS: RefCell<Option<Box<dyn Fn(api::Action)>>> = RefCell::new(None);
}

fn apply_strings(ui: &Bar, state: &Shared) {
    let s = state.borrow();
    ui.set_placeholder(s.strings.placeholder.into());
    let hints: Vec<Hint> = [("↵", s.strings.footer[0]), ("Ctrl+↵", s.strings.footer[1]), ("Ctrl+⇧+↵", s.strings.footer[4]), ("Alt+1-9", s.strings.footer[2]), ("Esc", s.strings.footer[3])]
        .iter()
        .map(|(k, t)| Hint { key: (*k).into(), text: (*t).into() })
        .collect();
    ui.set_hints(ModelRc::new(VecModel::from(hints)));
}

fn spawn_summon_thread(weak: slint::Weak<Bar>, state: Shared, loader: Arc<icons::IconLoader>) {
    // the UI objects are not Send: the threads only post a "toggle" and the UI thread does the work
    let _ = (&state, &loader);
    let toggle = {
        let weak = weak.clone();
        move || {
            let weak = weak.clone();
            let _ = slint::invoke_from_event_loop(move || {
                SUMMON.with(|f| {
                    if let Some(f) = f.borrow().as_ref() {
                        f();
                    }
                });
                let _ = &weak;
            });
        }
    };
    let t2 = toggle.clone();
    std::thread::spawn(move || {
        while let Ok(ev) = GlobalHotKeyEvent::receiver().recv() {
            if ev.state == HotKeyState::Pressed {
                t2();
            }
        }
    });
    winapi::wait_for_summons(toggle);
    if let Some(ui) = weak.upgrade() {
        let st = state.clone();
        let loader = loader.clone();
        let w = ui.as_weak();
        let (w2, st2, loader2) = (ui.as_weak(), state.clone(), loader.clone());
        SUMMON_SHOW.with(|f| {
            *f.borrow_mut() = Some(Box::new(move || {
                if let Some(ui) = w2.upgrade() {
                    show(&ui, &st2, &loader2);
                }
            }));
        });
        SUMMON.with(|f| {
            *f.borrow_mut() = Some(Box::new(move || {
                if let Some(ui) = w.upgrade() {
                    toggle_bar(&ui, &st, &loader);
                }
            }));
        });
    }
}

fn post_summon() {
    let _ = slint::invoke_from_event_loop(|| {
        SUMMON.with(|f| {
            if let Some(f) = f.borrow().as_ref() {
                f();
            }
        });
    });
}

fn toggle_bar_local(ui: &Bar, state: &Shared, loader: &Arc<icons::IconLoader>) {
    if state.borrow().visible {
        hide(ui, state);
    } else {
        show(ui, state, loader);
    }
}

fn toggle_bar(ui: &Bar, state: &Shared, loader: &Arc<icons::IconLoader>) {
    if state.borrow().visible {
        hide(ui, state);
        return;
    }
    let (dyn_on, token) = {
        let s = state.borrow();
        (s.settings.dynamic_bar, s.settings.dynamic_bar_token.clone())
    };
    if !dyn_on {
        show(ui, state, loader);
        return;
    }
    // Dynamic Bar first (like 1.x); when it does not answer, the normal bar opens
    std::thread::spawn(move || {
        let ok = matches!(api::dynbar_request("POST", "/search", Some("{\"mode\":\"toggle\"}"), &token, 600), Some((200, _)));
        if !ok {
            let _ = slint::invoke_from_event_loop(move || {
                SUMMON_SHOW.with(|f| {
                    if let Some(f) = f.borrow().as_ref() {
                        f();
                    }
                });
            });
        }
    });
}

fn trace(label: &str, t0: std::time::Instant) {
    if std::env::var_os("SP_TRACE").is_some() {
        use std::io::Write;
        if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(std::env::temp_dir().join("sp-trace.txt")) {
            let wall = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() % 100000).unwrap_or(0);
            let _ = writeln!(f, "[{:>5}] {:>7.2} ms  {}", wall, t0.elapsed().as_secs_f64() * 1000.0, label);
        }
    }
}

fn show(ui: &Bar, state: &Shared, _loader: &Arc<icons::IconLoader>) {
    let t0 = std::time::Instant::now();
    let dark = winapi::dark_theme();
    ui.set_dark(dark);
    ui.set_query(SharedString::new());
    {
        let mut s = state.borrow_mut();
        s.hits.clear();
        s.row_hit.clear();
        s.row_path.clear();
        s.sel = 0;
        s.model.set_vec(Vec::new());
        s.visible = true;
        s.shown_at = std::time::Instant::now();
    }
    ui.set_shown(0.0);
    ui.set_content_h(0.0);
    ui.set_scroll_y(0.0);

    let (wx, wy, ww, wh, scale) = winapi::work_area_at_cursor();
    let px = wx + ((ww as f32 - WIDTH * scale) / 2.0).round() as i32;
    let py = wy + (wh as f32 * 0.22).round() as i32;
    ui.window().set_position(slint::PhysicalPosition::new(px, py));
    ui.window().set_size(slint::LogicalSize::new(WIDTH, BAR));
    trace("before show", t0);
    ui.show().unwrap();
    trace("ui.show done", t0);
    ui.window().with_winit_window(|w: &winit::window::Window| {
        use winit::raw_window_handle::{HasWindowHandle, RawWindowHandle};
        if let Ok(h) = w.window_handle() {
            if let RawWindowHandle::Win32(h) = h.as_raw() {
                winapi::apply_backdrop(h.hwnd.get(), dark);
            }
        }
        w.focus_window();
    });
    trace("backdrop+focus done", t0);
    ui.set_shown(1.0);
    ui.invoke_focus_input();
    trace("show() end", t0);
}

fn hide(ui: &Bar, state: &Shared) {
    {
        let mut s = state.borrow_mut();
        if !s.visible {
            return;
        }
        s.visible = false;
    }
    // fade out (100 ms), then really hide and hand memory back
    ui.set_shown(0.0);
    let (w, st) = (ui.as_weak(), state.clone());
    slint::Timer::single_shot(std::time::Duration::from_millis(110), move || {
        if let Some(ui) = w.upgrade() {
            if !st.borrow().visible {
                let _ = ui.hide();
                slint::Timer::single_shot(std::time::Duration::from_millis(400), winapi::trim_memory);
            }
        }
    });
}

fn do_search(ui: &Bar, state: &Shared, loader: &Arc<icons::IconLoader>, q: &str) {
    let hits = {
        let s = state.borrow();
        let r = s.index.lock().unwrap().search(q);
        r
    };
    let mut rows: Vec<Row> = Vec::new();
    let mut row_hit = Vec::new();
    let mut row_path: Vec<Option<String>> = Vec::new();
    let mut want: Vec<String> = Vec::new();
    let mut y = 0.0f32;
    let mut last_group = String::new();
    {
        let s = state.borrow();
        let st = s.strings;
        let index = s.index.lock().unwrap();
        for (hi, h) in hits.iter().enumerate() {
            let (group, name, sub, kind_label, top, fallback, path): (String, String, String, String, bool, i32, Option<String>) = match h {
                Hit::Calc(v) => (st.group[8].into(), format!("= {}", calc::show(*v)), st.copy_hint.into(), st.kind_calc.into(), false, 3, None),
                Hit::Cmd(c) => (
                    st.group[9].into(),
                    (if *c == Cmd::Quit { st.cmd_quit } else { st.cmd_rescan }).into(),
                    String::new(),
                    st.kind_cmd.into(),
                    false,
                    5,
                    None,
                ),
                Hit::Web(q) => (st.group[10].into(), st.web_search.replace("{q}", q), String::new(), st.kind_web.into(), false, 4, None),
                Hit::Item { group, top, idx } => {
                    let it = &index.items[*idx];
                    let fb = match it.kind {
                        Kind::App => 2,
                        Kind::Folder => 1,
                        _ => 0,
                    };
                    (
                        st.group[strings::group_index(*group)].into(),
                        it.name.clone(),
                        it.sub().unwrap_or("").to_string(),
                        st.kind[strings::kind_index(it.kind)].into(),
                        *top,
                        fb,
                        Some(it.path.clone()),
                    )
                }
            };
            if group != last_group {
                rows.push(Row {
                    header: true,
                    group: group.as_str().into(),
                    name: SharedString::new(),
                    sub: SharedString::new(),
                    kind_label: SharedString::new(),
                    top: false,
                    fallback: 0,
                    icon: slint::Image::default(),
                    has_icon: false,
                    y,
                    h: HEADER_H,
                });
                row_hit.push(None);
                row_path.push(None);
                y += HEADER_H;
                last_group = group;
            }
            let h_px = if top { TOP_H } else { ROW_H };
            let (icon, has_icon) = match path.as_ref().and_then(|p| s.icons.get(p)) {
                Some(i) => (i.clone(), true),
                None => (slint::Image::default(), false),
            };
            if let Some(p) = &path {
                if !s.icons.contains_key(p) {
                    want.push(p.clone());
                }
            }
            rows.push(Row {
                header: false,
                group: SharedString::new(),
                name: name.as_str().into(),
                sub: sub.as_str().into(),
                kind_label: kind_label.as_str().into(),
                top,
                fallback,
                icon,
                has_icon,
                y,
                h: h_px,
            });
            row_hit.push(Some(hi));
            row_path.push(path);
            y += h_px;
        }
    }
    {
        let mut s = state.borrow_mut();
        s.hits = hits;
        s.row_hit = row_hit;
        s.row_path = row_path;
        s.sel = 0;
        s.model.set_vec(rows);
    }
    for p in want {
        let ask = state.borrow_mut().asked.insert(p.clone());
        if ask {
            loader.request(p, 0);
        }
    }
    let content = if state.borrow().hits.is_empty() { 0.0 } else { y + 8.0 };
    ui.set_content_h(content);
    ui.set_scroll_y(0.0);
    ui.set_selected(0);
    sync_selection(ui, state);
    resize(ui, content);
}

fn resize(ui: &Bar, content: f32) {
    let h = if content <= 0.0 { BAR } else { BAR + 0.5 + content.min(LIST_MAX) + FOOTER_H };
    ui.window().set_size(slint::LogicalSize::new(WIDTH, h));
}

/// Marks the selected row and scrolls it into view.
fn sync_selection(ui: &Bar, state: &Shared) {
    let s = state.borrow();
    let Some(row) = s.row_hit.iter().position(|h| *h == Some(s.sel)) else { return };
    ui.set_selected(row as i32);
    if let Some(r) = s.model.row_data(row) {
        let view_h = (ui.get_content_h() as f32).min(LIST_MAX);
        let mut sy = ui.get_scroll_y() as f32;
        // a group header right above the row stays visible when scrolling up
        let top_y = if row > 0 && s.row_hit[row - 1].is_none() { r.y as f32 - HEADER_H } else { r.y as f32 };
        if top_y < sy {
            sy = top_y;
        } else if r.y as f32 + r.h as f32 > sy + view_h - 8.0 {
            sy = r.y as f32 + r.h as f32 - view_h + 8.0;
        }
        ui.set_scroll_y(sy.max(0.0) as _);
    }
}

/// mode: 0 open, 1 show in folder, 2 run as administrator
fn activate(ui: &Bar, state: &Shared, hit: usize, mode: i32) {
    let h = state.borrow().hits.get(hit).cloned();
    let Some(h) = h else { return };
    hide(ui, state);
    match h {
        Hit::Calc(v) => {
            if let Ok(mut cb) = arboard::Clipboard::new() {
                let _ = cb.set_text(calc::show(v));
            }
        }
        Hit::Web(q) => winapi::shell_open(&format!("https://www.google.com/search?q={}", url_encode(&q))),
        Hit::Cmd(Cmd::Quit) => {
            let _ = slint::quit_event_loop();
        }
        Hit::Cmd(Cmd::Rescan) => start_scan(ui, state),
        Hit::Item { idx, .. } => {
            let (path, data) = {
                let s = state.borrow();
                let mut ix = s.index.lock().unwrap();
                let path = ix.items[idx].path.clone();
                if !path.starts_with("shell:") {
                    ix.record_open(&path);
                    let _ = store::save_usage(&s.data.join("usage.bin"), &ix.usage);
                }
                (path, s.data.clone())
            };
            let _ = data;
            if mode == 1 && !path.starts_with("shell:") {
                winapi::reveal(&path);
            } else if mode == 2 && !path.starts_with("shell:") {
                winapi::shell_runas(&path);
            } else {
                winapi::shell_open(&path);
            }
        }
    }
}

pub(crate) fn url_encode(s: &str) -> String {
    let mut out = String::new();
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => out.push(b as char),
            b' ' => out.push('+'),
            _ => out.push_str(&format!("%{:02X}", b)),
        }
    }
    out
}

fn start_scan(ui: &Bar, state: &Shared) {
    if state.borrow().scanning {
        return;
    }
    {
        let mut s = state.borrow_mut();
        s.scanning = true;
        s.scanning_flag.store(true, Ordering::Relaxed);
        ui.set_scanning(true);
        ui.set_status(s.strings.scanning.into());
    }
    let (index, data) = {
        let s = state.borrow();
        (s.index.clone(), s.data.clone())
    };
    let weak = ui.as_weak();
    std::thread::spawn(move || {
        let items = scan::scan();
        let n = items.len();
        let _ = store::save_index(&data.join("index.bin"), &items);
        index.lock().unwrap().items = items;
        let _ = slint::invoke_from_event_loop(move || {
            SCAN_DONE.with(|f| {
                if let Some(f) = f.borrow().as_ref() {
                    f(n);
                }
            });
            let _ = &weak;
        });
    });
    let (w2, st2) = (ui.as_weak(), state.clone());
    SCAN_DONE.with(|f| {
        *f.borrow_mut() = Some(Box::new(move |n| {
            let Some(ui) = w2.upgrade() else { return };
            let text = {
                let mut s = st2.borrow_mut();
                s.scanning = false;
                s.scanning_flag.store(false, Ordering::Relaxed);
                s.count_flag.store(n, Ordering::Relaxed);
                s.strings.items_ready.replace("{n}", &n.to_string())
            };
            ui.set_scanning(false);
            ui.set_status(text.as_str().into());
            slint::Timer::single_shot(std::time::Duration::from_millis(500), winapi::trim_memory);
            let w3 = ui.as_weak();
            slint::Timer::single_shot(std::time::Duration::from_millis(1800), move || {
                if let Some(ui) = w3.upgrade() {
                    ui.set_status(SharedString::new());
                }
            });
        }));
    });
}

thread_local! {
    static SCAN_DONE: RefCell<Option<Box<dyn Fn(usize)>>> = RefCell::new(None);
}

// ---- tray ---------------------------------------------------------------------------------------------------------

fn tray_icon_image() -> tray_icon::Icon {
    #[cfg(windows)]
    {
        if let Ok(i) = tray_icon::Icon::from_resource(1, Some((32, 32))) {
            return i;
        }
    }
    // a white magnifier on a blue rounded square, drawn by hand (32 x 32)
    let n = 32usize;
    let mut px = vec![0u8; n * n * 4];
    for y in 0..n {
        for x in 0..n {
            let (fx, fy) = (x as f32 + 0.5, y as f32 + 0.5);
            let i = (y * n + x) * 4;
            // rounded square
            let (dx, dy) = ((fx - 16.0).abs() - 11.0, (fy - 16.0).abs() - 11.0);
            let r = 5.0;
            let inside = dx.max(0.0).hypot(dy.max(0.0)) + dx.max(dy).min(0.0) < r;
            if inside {
                px[i..i + 4].copy_from_slice(&[10, 122, 255, 255]);
            }
            // lens ring
            let d = ((fx - 14.0).powi(2) + (fy - 14.0).powi(2)).sqrt();
            let ring = (d - 6.5).abs() < 1.2;
            // handle
            let t = ((fx - 18.5) * 0.7071 + (fy - 18.5) * 0.7071).clamp(0.0, 6.0);
            let (hx, hy) = (18.5 + t * 0.7071, 18.5 + t * 0.7071);
            let handle = ((fx - hx).powi(2) + (fy - hy).powi(2)).sqrt() < 1.4 && (fx + fy) > 37.0;
            if inside && (ring || handle) {
                px[i..i + 4].copy_from_slice(&[255, 255, 255, 255]);
            }
        }
    }
    tray_icon::Icon::from_rgba(px, n as u32, n as u32).unwrap()
}

struct Tray {
    _icon: tray_icon::TrayIcon,
}

fn build_tray(ui: &Bar, state: &Shared) -> Option<Tray> {
    use tray_icon::menu::{CheckMenuItem, Menu, MenuEvent, MenuItem, PredefinedMenuItem, Submenu};
    use tray_icon::{TrayIconBuilder, TrayIconEvent};

    let st = state.borrow().strings;
    let open = MenuItem::new(st.tray_open, true, None);
    let rescan = MenuItem::new(st.tray_rescan, true, None);
    let settings_item = MenuItem::new(st.tray_settings, true, None);
    let autostart = CheckMenuItem::new(st.tray_autostart, true, winapi::autostart_on(), None);
    let winkey_item = CheckMenuItem::new(st.tray_winkey, true, state.borrow().settings.win_key, None);
    let dyn_item = CheckMenuItem::new(st.tray_dynbar, true, state.borrow().settings.dynamic_bar, None);
    let lang = Submenu::new(st.tray_language, true);
    let langs: Vec<(CheckMenuItem, &'static Strings)> =
        strings::all().iter().map(|s| (CheckMenuItem::new(s.language_name, true, s.code == st.code, None), *s)).collect();
    for (m, _) in &langs {
        let _ = lang.append(m);
    }
    let quit = MenuItem::new(st.tray_quit, true, None);
    let menu = Menu::new();
    let _ = menu.append_items(&[&open, &settings_item, &PredefinedMenuItem::separator(), &rescan, &autostart, &winkey_item, &dyn_item, &lang, &PredefinedMenuItem::separator(), &quit]);

    let icon = TrayIconBuilder::new().with_menu(Box::new(menu)).with_tooltip(st.tooltip).with_icon(tray_icon_image()).build().ok()?;

    let ids = (open.id().clone(), rescan.id().clone(), autostart.id().clone(), quit.id().clone());
    let winkey_id = winkey_item.id().clone();
    let dyn_id = dyn_item.id().clone();
    let settings_id = settings_item.id().clone();
    let lang_ids: Vec<(tray_icon::menu::MenuId, &'static str)> = langs.iter().map(|(m, s)| (m.id().clone(), s.code)).collect();
    let weak = ui.as_weak();
    let toggle = Arc::new(Mutex::new(()));
    let _ = toggle;

    // menu clicks and tray clicks arrive on channels: forward to the UI thread
    std::thread::spawn(move || {
        let rx = MenuEvent::receiver();
        while let Ok(ev) = rx.recv() {
            let id = ev.id.clone();
            let weak = weak.clone();
            let ids = ids.clone();
            let lang_ids = lang_ids.clone();
            let winkey_id = winkey_id.clone();
            let dyn_id = dyn_id.clone();
            let settings_id = settings_id.clone();
            let _ = slint::invoke_from_event_loop(move || {
                let Some(ui) = weak.upgrade() else { return };
                if id == ids.0 {
                    SUMMON.with(|f| {
                        if let Some(f) = f.borrow().as_ref() {
                            f();
                        }
                    });
                } else if id == ids.1 {
                    MENU_ACTION.with(|f| {
                        if let Some(f) = f.borrow().as_ref() {
                            f(MenuAction::Rescan);
                        }
                    });
                } else if id == ids.2 {
                    MENU_ACTION.with(|f| {
                        if let Some(f) = f.borrow().as_ref() {
                            f(MenuAction::Autostart);
                        }
                    });
                } else if id == settings_id {
                    MENU_ACTION.with(|f| {
                        if let Some(f) = f.borrow().as_ref() {
                            f(MenuAction::OpenSettings);
                        }
                    });
                } else if id == dyn_id {
                    MENU_ACTION.with(|f| {
                        if let Some(f) = f.borrow().as_ref() {
                            f(MenuAction::DynBar);
                        }
                    });
                } else if id == winkey_id {
                    MENU_ACTION.with(|f| {
                        if let Some(f) = f.borrow().as_ref() {
                            f(MenuAction::WinKey);
                        }
                    });
                } else if id == ids.3 {
                    let _ = slint::quit_event_loop();
                } else if let Some((_, code)) = lang_ids.iter().find(|(i, _)| *i == id) {
                    let code = *code;
                    MENU_ACTION.with(|f| {
                        if let Some(f) = f.borrow().as_ref() {
                            f(MenuAction::Language(code));
                        }
                    });
                }
                let _ = ui;
            });
        }
    });
    let weak2 = ui.as_weak();
    std::thread::spawn(move || {
        while let Ok(ev) = TrayIconEvent::receiver().recv() {
            if let TrayIconEvent::Click { button: tray_icon::MouseButton::Left, button_state: tray_icon::MouseButtonState::Up, .. } = ev {
                let weak2 = weak2.clone();
                let _ = slint::invoke_from_event_loop(move || {
                    let _ = &weak2;
                    SUMMON.with(|f| {
                        if let Some(f) = f.borrow().as_ref() {
                            f();
                        }
                    });
                });
            }
        }
    });

    // menu actions that need the UI state
    {
        let (weak, state) = (ui.as_weak(), state.clone());
        let langs_items: Vec<(CheckMenuItem, &'static Strings)> = langs;
        let autostart_item = autostart;
        let winkey_item = winkey_item;
        let dyn_item = dyn_item;
        let open_item = open;
        let settings_item = settings_item;
        let rescan_item = rescan;
        let quit_item = quit;
        let lang_menu = lang;
        let tray_ref = icon.clone();
        MENU_ACTION.with(|f| {
            *f.borrow_mut() = Some(Box::new(move |a| {
                let Some(ui) = weak.upgrade() else { return };
                let a = match a {
                    MenuAction::Autostart => MenuAction::SetAuto(!winapi::autostart_on()),
                    MenuAction::DynBar => MenuAction::SetDyn(!state.borrow().settings.dynamic_bar),
                    MenuAction::WinKey => MenuAction::SetWin(!state.borrow().settings.win_key),
                    other => other,
                };
                match a {
                    MenuAction::Rescan => start_scan(&ui, &state),
                    MenuAction::OpenSettings => {
                        let url = state.borrow().hub_url.clone();
                        if !url.is_empty() {
                            winapi::shell_open(&url);
                        }
                    }
                    MenuAction::SetToken(t) => {
                        let mut st = state.borrow_mut();
                        st.settings.dynamic_bar_token = t.chars().take(200).collect();
                        st.settings.save();
                    }
                    MenuAction::SetAuto(on) => {
                        winapi::set_autostart(on);
                        autostart_item.set_checked(winapi::autostart_on());
                    }
                    MenuAction::SetDyn(on) => {
                        {
                            let mut st = state.borrow_mut();
                            st.settings.dynamic_bar = on;
                            st.settings.save();
                            st.api_enabled.store(on, Ordering::Relaxed);
                            if on && st.api_port != 0 {
                                api::write_link(st.api_port, &st.api_token);
                            } else {
                                api::remove_link();
                            }
                        }
                        dyn_item.set_checked(on);
                    }
                    MenuAction::SetWin(on) => {
                        let ok = winkey::set_enabled(on, post_summon);
                        let on = on && ok;
                        {
                            let mut st = state.borrow_mut();
                            st.settings.win_key = on;
                            st.settings.save();
                        }
                        winkey_item.set_checked(on);
                    }
                    MenuAction::Autostart | MenuAction::WinKey | MenuAction::DynBar => {}
                    MenuAction::Language(code) => {
                        let s = strings::by_code(code);
                        {
                            let mut st = state.borrow_mut();
                            st.strings = s;
                            *st.api_strings.lock().unwrap() = s;
                            st.settings.lang = code.to_string();
                            st.settings.save();
                        }
                        for (m, ls) in &langs_items {
                            m.set_checked(ls.code == code);
                        }
                        open_item.set_text(s.tray_open);
                        settings_item.set_text(s.tray_settings);
                        rescan_item.set_text(s.tray_rescan);
                        autostart_item.set_text(s.tray_autostart);
                        winkey_item.set_text(s.tray_winkey);
                        dyn_item.set_text(s.tray_dynbar);
                        lang_menu.set_text(s.tray_language);
                        quit_item.set_text(s.tray_quit);
                        let _ = tray_ref.set_tooltip(Some(s.tooltip));
                        apply_strings(&ui, &state);
                    }
                }
            }));
        });
    }
    Some(Tray { _icon: icon })
}

enum MenuAction {
    Rescan,
    Autostart,
    WinKey,
    DynBar,
    OpenSettings,
    SetAuto(bool),
    SetWin(bool),
    SetDyn(bool),
    SetToken(String),
    Language(&'static str),
}

thread_local! {
    static MENU_ACTION: RefCell<Option<Box<dyn Fn(MenuAction)>>> = RefCell::new(None);
}


// ---- settings page (runs on the UI thread) ----------------------------------------------------------------------------

fn hub_rpc(ui: &Bar, state: &Shared, channel: &str, arg: &serde_json::Value) -> serde_json::Value {
    let send = |a: MenuAction| MENU_ACTION.with(|f| {
        if let Some(f) = f.borrow().as_ref() {
            f(a);
        }
    });
    if channel == "cfg:set" {
        if let Some(c) = arg["lang"].as_str() {
            let code = strings::by_code(c).code;
            send(MenuAction::Language(code));
        }
        if let Some(b) = arg["autostart"].as_bool() {
            send(MenuAction::SetAuto(b));
        }
        if let Some(b) = arg["winKey"].as_bool() {
            send(MenuAction::SetWin(b));
        }
        if let Some(b) = arg["dynamicBar"].as_bool() {
            send(MenuAction::SetDyn(b));
        }
        if let Some(t) = arg["dynamicBarToken"].as_str() {
            send(MenuAction::SetToken(t.to_string()));
        }
    }
    let _ = ui;
    let s = state.borrow();
    serde_json::json!({
        "lang": s.settings.lang,
        "languages": strings::all().iter().map(|l| serde_json::json!({"code": l.code, "name": l.language_name})).collect::<Vec<_>>(),
        "autostart": winapi::autostart_on(),
        "winKey": s.settings.win_key,
        "winKeyActive": winkey::active(),
        "dynamicBar": s.settings.dynamic_bar,
        "dynamicBarToken": s.settings.dynamic_bar_token,
        "strings": strings::page(s.strings),
    })
}
