//! The small amount of Windows-only code: monitors, opening things, theme, backdrop, autostart, single instance.

use windows::core::{w, PCWSTR, PWSTR};
use windows::Win32::Foundation::{CloseHandle, GetLastError, ERROR_ALREADY_EXISTS, HANDLE, HWND, POINT};
use windows::Win32::Graphics::Dwm::DwmSetWindowAttribute;
use windows::Win32::Graphics::Gdi::{GetMonitorInfoW, MonitorFromPoint, MONITORINFO, MONITOR_DEFAULTTONEAREST};
use windows::Win32::System::Registry::{
    RegCloseKey, RegDeleteValueW, RegOpenKeyExW, RegQueryValueExW, RegSetValueExW, HKEY, HKEY_CURRENT_USER, KEY_READ, KEY_SET_VALUE, REG_DWORD,
    REG_SZ,
};
use windows::Win32::System::Threading::{CreateEventW, CreateMutexW, OpenEventW, SetEvent, WaitForSingleObject, EVENT_MODIFY_STATE, INFINITE};
use windows::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
use windows::Win32::UI::Shell::ShellExecuteW;
use windows::Win32::UI::WindowsAndMessaging::{GetCursorPos, SW_SHOWNORMAL};

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

/// (x, y, width, height, scale) of the work area of the monitor under the mouse, in physical pixels.
pub fn work_area_at_cursor() -> (i32, i32, i32, i32, f32) {
    unsafe {
        let mut p = POINT::default();
        let _ = GetCursorPos(&mut p);
        let mon = MonitorFromPoint(p, MONITOR_DEFAULTTONEAREST);
        let mut mi = MONITORINFO { cbSize: std::mem::size_of::<MONITORINFO>() as u32, ..Default::default() };
        let _ = GetMonitorInfoW(mon, &mut mi);
        let (mut dx, mut dy) = (96u32, 96u32);
        let _ = GetDpiForMonitor(mon, MDT_EFFECTIVE_DPI, &mut dx, &mut dy);
        let r = mi.rcWork;
        (r.left, r.top, r.right - r.left, r.bottom - r.top, dx as f32 / 96.0)
    }
}

pub fn shell_open(target: &str) {
    unsafe {
        let t = wide(target);
        ShellExecuteW(None, w!("open"), PCWSTR(t.as_ptr()), PCWSTR::null(), PCWSTR::null(), SW_SHOWNORMAL);
    }
}

/// Opens with the "runas" verb: Windows shows the UAC prompt. Folders and non-launchable targets just open normally.
pub fn shell_runas(target: &str) {
    if std::path::Path::new(target).is_dir() {
        return shell_open(target);
    }
    unsafe {
        let t = wide(target);
        ShellExecuteW(None, w!("runas"), PCWSTR(t.as_ptr()), PCWSTR::null(), PCWSTR::null(), SW_SHOWNORMAL);
    }
}

pub fn reveal(path: &str) {
    unsafe {
        let args = wide(&format!("/select,\"{}\"", path));
        ShellExecuteW(None, w!("open"), w!("explorer.exe"), PCWSTR(args.as_ptr()), PCWSTR::null(), SW_SHOWNORMAL);
    }
}

/// true when apps should be dark (Windows setting "Choose your default app mode")
pub fn dark_theme() -> bool {
    unsafe {
        let mut key = HKEY::default();
        if RegOpenKeyExW(HKEY_CURRENT_USER, w!("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize"), None, KEY_READ, &mut key).is_err() {
            return true;
        }
        let mut v = 1u32;
        let mut n = 4u32;
        let ok = RegQueryValueExW(key, w!("AppsUseLightTheme"), None, None, Some(&mut v as *mut u32 as *mut u8), Some(&mut n)).is_ok();
        let _ = RegCloseKey(key);
        !ok || v == 0
    }
}

/// System acrylic behind the window, rounded corners, dark or light title colours (Windows 11).
pub fn apply_backdrop(hwnd: isize, dark: bool) {
    unsafe {
        let h = HWND(hwnd as *mut _);
        let dark_v: i32 = dark as i32;
        let backdrop: i32 = 3; // DWMSBT_TRANSIENTWINDOW = acrylic
        let corner: i32 = 2; // DWMWCP_ROUND
        let _ = DwmSetWindowAttribute(h, windows::Win32::Graphics::Dwm::DWMWINDOWATTRIBUTE(20), &dark_v as *const _ as *const _, 4);
        let _ = DwmSetWindowAttribute(h, windows::Win32::Graphics::Dwm::DWMWINDOWATTRIBUTE(38), &backdrop as *const _ as *const _, 4);
        let _ = DwmSetWindowAttribute(h, windows::Win32::Graphics::Dwm::DWMWINDOWATTRIBUTE(33), &corner as *const _ as *const _, 4);
    }
}

pub fn ui_language_is_turkish() -> bool {
    use windows::Win32::Globalization::GetUserDefaultLocaleName;
    let mut buf = [0u16; 85];
    let n = unsafe { GetUserDefaultLocaleName(&mut buf) };
    n > 0 && String::from_utf16_lossy(&buf[..n as usize - 1]).to_lowercase().starts_with("tr")
}

// ---- start with Windows -------------------------------------------------------------------------------------------

pub fn autostart_on() -> bool {
    unsafe {
        let mut key = HKEY::default();
        if RegOpenKeyExW(HKEY_CURRENT_USER, w!("Software\\Microsoft\\Windows\\CurrentVersion\\Run"), None, KEY_READ, &mut key).is_err() {
            return false;
        }
        let r = RegQueryValueExW(key, w!("Spotlight"), None, None, None, None).is_ok();
        let _ = RegCloseKey(key);
        r
    }
}

pub fn set_autostart(on: bool) {
    unsafe {
        let mut key = HKEY::default();
        if RegOpenKeyExW(HKEY_CURRENT_USER, w!("Software\\Microsoft\\Windows\\CurrentVersion\\Run"), None, KEY_SET_VALUE, &mut key).is_err() {
            return;
        }
        if on {
            if let Ok(exe) = std::env::current_exe() {
                let v = wide(&format!("\"{}\"", exe.display()));
                let bytes = std::slice::from_raw_parts(v.as_ptr() as *const u8, v.len() * 2);
                let _ = RegSetValueExW(key, w!("Spotlight"), None, REG_SZ, Some(bytes));
            }
        } else {
            let _ = RegDeleteValueW(key, w!("Spotlight"));
        }
        let _ = RegCloseKey(key);
    }
}

// ---- one instance only -----------------------------------------------------------------------------------------------

const EVENT_NAME: PCWSTR = w!("Local\\SpotlightRsSummon");
const MUTEX_NAME: PCWSTR = w!("Local\\SpotlightRsRunning");

/// `true` when this process is the only instance. Otherwise the running one is told to open and `false` is returned.
pub fn single_instance() -> bool {
    if std::env::var_os("SP_MULTI").is_some() {
        return true; // development: several copies side by side
    }
    unsafe {
        let m = CreateMutexW(None, true, MUTEX_NAME);
        let already = m.is_ok() && GetLastError() == ERROR_ALREADY_EXISTS;
        if already {
            if let Ok(ev) = OpenEventW(EVENT_MODIFY_STATE, false, EVENT_NAME) {
                let _ = SetEvent(ev);
                let _ = CloseHandle(ev);
            }
            return false;
        }
        std::mem::forget(m); // held until the process ends
        true
    }
}

/// Blocks until another launch asks this instance to open; calls `f` each time. Run it on its own thread.
pub fn wait_for_summons(f: impl Fn() + Send + 'static) {
    unsafe {
        let Ok(ev) = CreateEventW(None, false, false, EVENT_NAME) else { return };
        let ev = ev.0 as usize;
        std::thread::spawn(move || loop {
            let h = HANDLE(ev as *mut _);
            if WaitForSingleObject(h, INFINITE).0 != 0 {
                break;
            }
            f();
        });
    }
}

#[allow(dead_code)]
fn _unused(_: PWSTR) {}
#[allow(dead_code)]
const _D: u32 = REG_DWORD.0;

/// Gives the memory the process does not need right now back to Windows (the window is hidden most of the time).
pub fn trim_memory() {
    use windows::Win32::System::ProcessStatus::EmptyWorkingSet;
    use windows::Win32::System::Threading::GetCurrentProcess;
    unsafe {
        let _ = EmptyWorkingSet(GetCurrentProcess());
    }
}

/// Whether a process with this id is still running. A connection to a closed local port takes about 2 s to be refused on Windows,
/// so callers check this first instead of trying to connect.
pub fn process_alive(pid: u32) -> bool {
    use windows::Win32::System::Threading::{GetExitCodeProcess, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION};
    if pid == 0 {
        return false;
    }
    unsafe {
        let Ok(h) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else { return false };
        let mut code = 0u32;
        let ok = GetExitCodeProcess(h, &mut code).is_ok();
        let _ = CloseHandle(h);
        ok && code == 259 // STILL_ACTIVE
    }
}
