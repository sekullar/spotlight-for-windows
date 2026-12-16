//! Windows key pressed and released on its own opens Spotlight instead of the Start menu. Port of `winkey.js` (1.x).
//!
//! A low-level keyboard hook (WH_KEYBOARD_LL) sees every key. Rules, unchanged from 1.x:
//!  - the Windows key going down is always passed on; if another key goes down while it is held (Win+E, Win+Shift+S ...)
//!    it is a combination and nothing is touched;
//!  - when it is released with no other key in between it is a "tap". The Start menu opens on that release, so the real
//!    release is swallowed and replaced by one SendInput call [dummy key down, dummy key up, Windows key up]; with another
//!    key in between, Start does not open;
//!  - our own events carry `dwExtraInfo = MARK` and are ignored by the hook (no loop);
//!  - if SendInput does not send all 3 events, the real release goes through untouched (the key can never stay stuck).

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::OnceLock;
use windows::Win32::Foundation::{LPARAM, LRESULT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Input::KeyboardAndMouse::{SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYBD_EVENT_FLAGS, KEYEVENTF_KEYUP, VIRTUAL_KEY};
use windows::Win32::UI::WindowsAndMessaging::{CallNextHookEx, GetMessageW, SetWindowsHookExW, KBDLLHOOKSTRUCT, MSG, WH_KEYBOARD_LL};

const MARK: usize = 0x5350_4c54; // 'SPLT'
const VK_LWIN: u32 = 0x5b;
const VK_RWIN: u32 = 0x5c;
const VK_DUMMY: u16 = 0xe8; // unassigned virtual key

static ENABLED: AtomicBool = AtomicBool::new(false);
static WIN_DOWN: AtomicBool = AtomicBool::new(false);
static COMBO: AtomicBool = AtomicBool::new(false);
static ON_TAP: OnceLock<Box<dyn Fn() + Send + Sync>> = OnceLock::new();
static STARTED: AtomicBool = AtomicBool::new(false);

fn key(vk: u16, flags: KEYBD_EVENT_FLAGS) -> INPUT {
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: VIRTUAL_KEY(vk), wScan: 0, dwFlags: flags, time: 0, dwExtraInfo: MARK } },
    }
}

fn swallow_tap(vk: u32) -> bool {
    let inputs = [key(VK_DUMMY, KEYBD_EVENT_FLAGS(0)), key(VK_DUMMY, KEYEVENTF_KEYUP), key(vk as u16, KEYEVENTF_KEYUP)];
    unsafe { SendInput(&inputs, std::mem::size_of::<INPUT>() as i32) == 3 }
}

unsafe extern "system" fn proc(code: i32, w: WPARAM, l: LPARAM) -> LRESULT {
    if code == 0 && ENABLED.load(Ordering::Relaxed) {
        let e = &*(l.0 as *const KBDLLHOOKSTRUCT);
        if e.dwExtraInfo != MARK {
            let down = w.0 == 0x100 || w.0 == 0x104;
            let up = w.0 == 0x101 || w.0 == 0x105;
            if e.vkCode == VK_LWIN || e.vkCode == VK_RWIN {
                if down {
                    if !WIN_DOWN.swap(true, Ordering::Relaxed) {
                        COMBO.store(false, Ordering::Relaxed);
                    }
                } else if up {
                    let tap = WIN_DOWN.swap(false, Ordering::Relaxed) && !COMBO.load(Ordering::Relaxed);
                    if tap && swallow_tap(e.vkCode) {
                        if let Some(f) = ON_TAP.get() {
                            f();
                        }
                        return LRESULT(1);
                    }
                }
            } else if WIN_DOWN.load(Ordering::Relaxed) && down {
                COMBO.store(true, Ordering::Relaxed);
            }
        }
    }
    CallNextHookEx(None, code, w, l)
}

/// Turns the feature on or off. The hook thread starts the first time it is turned on and then stays (it passes
/// everything through while off). `on_tap` runs on the hook thread: only post a message from it.
pub fn set_enabled(on: bool, on_tap: impl Fn() + Send + Sync + 'static) -> bool {
    if on && !STARTED.swap(true, Ordering::SeqCst) {
        let _ = ON_TAP.set(Box::new(on_tap));
        std::thread::spawn(|| unsafe {
            let hmod = GetModuleHandleW(None).ok();
            let hook = SetWindowsHookExW(WH_KEYBOARD_LL, Some(proc), hmod.map(|m| m.into()), 0);
            if hook.is_err() {
                STARTED.store(false, Ordering::SeqCst);
                return;
            }
            let mut msg = MSG::default();
            while GetMessageW(&mut msg, None, 0, 0).as_bool() {}
        });
    }
    ENABLED.store(on, Ordering::Relaxed);
    WIN_DOWN.store(false, Ordering::Relaxed);
    COMBO.store(false, Ordering::Relaxed);
    on == ENABLED.load(Ordering::Relaxed) && (!on || STARTED.load(Ordering::SeqCst))
}

/// true while the hook is installed and switched on
pub fn active() -> bool {
    ENABLED.load(Ordering::Relaxed) && STARTED.load(Ordering::SeqCst)
}
