//! Shell icons for results. Loaded on two small worker threads (COM apartment each), handed to the UI as raw pixels.

use std::sync::mpsc::{channel, Sender};
use std::sync::{Arc, Mutex};

pub struct Pixels {
    pub w: u32,
    pub h: u32,
    /// premultiplied RGBA
    pub rgba: Vec<u8>,
}

#[cfg(windows)]
pub fn load_pixels(path: &str) -> Option<Pixels> {
    use windows::core::PCWSTR;
    use windows::Win32::Foundation::SIZE;
    use windows::Win32::Graphics::Gdi::{
        DeleteObject, GetDC, GetDIBits, GetObjectW, ReleaseDC, BITMAP, BITMAPINFO, BITMAPINFOHEADER, BI_RGB, DIB_RGB_COLORS, HGDIOBJ,
    };
    use windows::Win32::UI::Shell::{IShellItemImageFactory, SHCreateItemFromParsingName, SIIGBF_BIGGERSIZEOK, SIIGBF_ICONONLY};

    unsafe {
        let wide: Vec<u16> = path.encode_utf16().chain(std::iter::once(0)).collect();
        let item: IShellItemImageFactory = SHCreateItemFromParsingName(PCWSTR(wide.as_ptr()), None).ok()?;
        let hbmp = item.GetImage(SIZE { cx: 64, cy: 64 }, SIIGBF_ICONONLY | SIIGBF_BIGGERSIZEOK).ok()?;
        let mut bm = BITMAP::default();
        if GetObjectW(HGDIOBJ(hbmp.0), std::mem::size_of::<BITMAP>() as i32, Some(&mut bm as *mut _ as *mut _)) == 0 {
            let _ = DeleteObject(HGDIOBJ(hbmp.0));
            return None;
        }
        let (w, h) = (bm.bmWidth as u32, bm.bmHeight as u32);
        let mut bi = BITMAPINFO::default();
        bi.bmiHeader = BITMAPINFOHEADER {
            biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: w as i32,
            biHeight: -(h as i32), // top-down
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        };
        let mut buf = vec![0u8; (w * h * 4) as usize];
        let dc = GetDC(None);
        let lines = GetDIBits(dc, hbmp, 0, h, Some(buf.as_mut_ptr() as *mut _), &mut bi, DIB_RGB_COLORS);
        ReleaseDC(None, dc);
        let _ = DeleteObject(HGDIOBJ(hbmp.0));
        if lines == 0 {
            return None;
        }
        // BGRA -> RGBA (the shell hands over premultiplied alpha)
        for px in buf.chunks_exact_mut(4) {
            px.swap(0, 2);
        }
        Some(Pixels { w, h, rgba: buf })
    }
}

#[cfg(not(windows))]
pub fn load_pixels(_path: &str) -> Option<Pixels> {
    None
}

type Job = (String, u64);

pub struct IconLoader {
    tx: Sender<Job>,
}

impl IconLoader {
    /// `done(path, generation, pixels)` runs on a worker thread; hop to the UI thread inside it.
    pub fn new(done: impl Fn(String, u64, Option<Pixels>) + Send + Sync + 'static) -> IconLoader {
        let (tx, rx) = channel::<Job>();
        let rx = Arc::new(Mutex::new(rx));
        let done = Arc::new(done);
        for _ in 0..2 {
            let rx = rx.clone();
            let done = done.clone();
            std::thread::spawn(move || {
                #[cfg(windows)]
                unsafe {
                    let _ = windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_APARTMENTTHREADED);
                }
                loop {
                    let job = { rx.lock().unwrap().recv() };
                    let Ok((path, gen)) = job else { break };
                    let px = load_pixels(&path);
                    done(path, gen, px);
                }
            });
        }
        IconLoader { tx }
    }

    pub fn request(&self, path: String, generation: u64) {
        let _ = self.tx.send((path, generation));
    }
}
