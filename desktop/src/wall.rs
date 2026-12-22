//! Desktop wallpaper: Memory draws this month and what's coming up, and sets it as the Windows
//! wallpaper. A small background mode (`memory.exe --background`, started with Windows) keeps it
//! current: it redraws when notes or calendars change (on this PC or from the phone, through the
//! Gist), when the day changes, and every 15 minutes. No window, no GPU: the image is drawn in
//! software and set with SystemParametersInfo, so it works on every Windows version.
#![cfg_attr(not(windows), allow(dead_code))] // the Windows glue is stubbed elsewhere (tests)

use crate::cal::CalStore;
use crate::model::{data_dir, write_atomic, Note};
#[cfg(windows)]
use crate::model::Store;
use crate::settings::{Settings, ThemeChoice};
use crate::time::now_ms;
#[cfg(windows)]
use crate::time::local;
use ab_glyph::{point, Font, FontVec, PxScale, ScaleFont};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

/* ---------------- canvas ---------------- */

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Rgb(pub u8, pub u8, pub u8);

#[derive(Clone)]
pub struct Canvas {
    pub w: u32,
    pub h: u32,
    pub px: Vec<u8>,
    /// Screen position of pixel (0, 0): lets a small canvas draw with screen coordinates.
    pub ox: i32,
    pub oy: i32,
    /// Multiplies everything drawn (fades).
    pub alpha: f32,
    /// Screen-space clip (x, y, w, h).
    pub clip: Option<(f32, f32, f32, f32)>,
    /// A second, outer fade (cross-fading whole views whose parts set `alpha` themselves).
    pub fade: f32,
}

impl Canvas {
    pub fn new(w: u32, h: u32, bg: Rgb) -> Self {
        Self::region(0, 0, w, h, bg)
    }

    /// A canvas for the screen rectangle (x, y, w, h).
    pub fn region(x: i32, y: i32, w: u32, h: u32, bg: Rgb) -> Self {
        let mut px = vec![0u8; (w * h * 3) as usize];
        for p in px.chunks_exact_mut(3) {
            p.copy_from_slice(&[bg.0, bg.1, bg.2]);
        }
        Canvas { w, h, px, ox: x, oy: y, alpha: 1.0, clip: None, fade: 1.0 }
    }

    pub fn screen_rect(&self) -> (i32, i32, u32, u32) {
        (self.ox, self.oy, self.w, self.h)
    }

    /// Writes a pixel at screen (x, y), no blending.
    pub fn set(&mut self, x: i32, y: i32, c: Rgb) {
        let (x, y) = (x - self.ox, y - self.oy);
        if x < 0 || y < 0 || x >= self.w as i32 || y >= self.h as i32 {
            return;
        }
        let i = ((y as u32 * self.w + x as u32) * 3) as usize;
        self.px[i..i + 3].copy_from_slice(&[c.0, c.1, c.2]);
    }

    /// Blends a colour into screen pixel (x, y) with coverage `a`.
    #[allow(dead_code)]
    pub fn blend_at(&mut self, x: i32, y: i32, c: Rgb, a: f32) {
        self.blend(x, y, c, a);
    }

    fn blend(&mut self, x: i32, y: i32, c: Rgb, a: f32) {
        let a = a * self.alpha * self.fade;
        if a <= 0.0 {
            return;
        }
        if let Some((cx, cy, cw, ch)) = self.clip {
            if (x as f32) < cx || (y as f32) < cy || (x as f32) >= cx + cw || (y as f32) >= cy + ch {
                return;
            }
        }
        let (x, y) = (x - self.ox, y - self.oy);
        if x < 0 || y < 0 || x >= self.w as i32 || y >= self.h as i32 {
            return;
        }
        let i = ((y as u32 * self.w + x as u32) * 3) as usize;
        let a = a.min(1.0);
        let mix = |d: u8, s: u8| (d as f32 + (s as f32 - d as f32) * a).round() as u8;
        self.px[i] = mix(self.px[i], c.0);
        self.px[i + 1] = mix(self.px[i + 1], c.1);
        self.px[i + 2] = mix(self.px[i + 2], c.2);
    }

    /// Screen-space bounds worth visiting for a shape: its box ∩ this canvas.
    fn span(&self, x0: f32, y0: f32, x1: f32, y1: f32) -> (i32, i32, i32, i32) {
        let ax = (x0.floor() as i32).max(self.ox);
        let ay = (y0.floor() as i32).max(self.oy);
        let bx = (x1.ceil() as i32).min(self.ox + self.w as i32);
        let by = (y1.ceil() as i32).min(self.oy + self.h as i32);
        (ax, ay, bx, by)
    }

    /// Anti-aliased rectangle (sub-pixel edges), e.g. hairlines.
    pub fn rect(&mut self, x: f32, y: f32, w: f32, h: f32, c: Rgb) {
        let (x1, y1) = (x + w, y + h);
        let (ax, ay, bx, by) = self.span(x, y, x1, y1);
        for py in ay..by {
            let cy = (y1.min(py as f32 + 1.0) - y.max(py as f32)).clamp(0.0, 1.0);
            for px in ax..bx {
                let cx = (x1.min(px as f32 + 1.0) - x.max(px as f32)).clamp(0.0, 1.0);
                self.blend(px, py, c, cx * cy);
            }
        }
    }

    pub fn round_rect(&mut self, x: f32, y: f32, w: f32, h: f32, r: f32, c: Rgb) {
        let r = r.min(w / 2.0).min(h / 2.0);
        let (ax, ay, bx, by) = self.span(x, y, x + w, y + h);
        let (cx, cy) = (x + w / 2.0, y + h / 2.0);
        for py in ay..by {
            for px in ax..bx {
                let qx = ((px as f32 + 0.5 - cx).abs() - (w / 2.0 - r)).max(0.0);
                let qy = ((py as f32 + 0.5 - cy).abs() - (h / 2.0 - r)).max(0.0);
                let d = (qx * qx + qy * qy).sqrt() - r;
                let edge_x = ((px as f32 + 0.5 - cx).abs() - w / 2.0).max((py as f32 + 0.5 - cy).abs() - h / 2.0);
                let dd = if qx > 0.0 && qy > 0.0 { d } else { edge_x };
                self.blend(px, py, c, (0.5 - dd).clamp(0.0, 1.0));
            }
        }
    }

    pub fn circle(&mut self, cx: f32, cy: f32, r: f32, c: Rgb) {
        let (ax, ay, bx, by) = self.span(cx - r - 1.0, cy - r - 1.0, cx + r + 1.0, cy + r + 1.0);
        for py in ay..by {
            for px in ax..bx {
                let d = ((px as f32 + 0.5 - cx).powi(2) + (py as f32 + 0.5 - cy).powi(2)).sqrt();
                self.blend(px, py, c, (r + 0.5 - d).clamp(0.0, 1.0));
            }
        }
    }

    /// Anti-aliased line segment with round caps.
    pub fn line(&mut self, x0: f32, y0: f32, x1: f32, y1: f32, width: f32, c: Rgb) {
        let hw = width / 2.0;
        let (ax, ay, bx, by) = self.span(x0.min(x1) - hw - 1.0, y0.min(y1) - hw - 1.0, x0.max(x1) + hw + 1.0, y0.max(y1) + hw + 1.0);
        let (dx, dy) = (x1 - x0, y1 - y0);
        let len2 = (dx * dx + dy * dy).max(1e-6);
        for py in ay..by {
            for px in ax..bx {
                let (qx, qy) = (px as f32 + 0.5 - x0, py as f32 + 0.5 - y0);
                let t = ((qx * dx + qy * dy) / len2).clamp(0.0, 1.0);
                let d = ((qx - t * dx).powi(2) + (qy - t * dy).powi(2)).sqrt();
                self.blend(px, py, c, (hw + 0.5 - d).clamp(0.0, 1.0));
            }
        }
    }

    /// One scale of 青海波 (seigaiha): a paper disc with concentric wave rings.
    pub fn seigaiha(&mut self, cx: f32, cy: f32, r: f32, fill: Rgb, ring: Rgb, width: f32) {
        let (ax, ay, bx, by) = self.span(cx - r - 1.0, cy - r - 1.0, cx + r + 1.0, cy + r + 1.0);
        let rings = [r - width / 2.0, r * 0.76, r * 0.52, r * 0.28];
        for py in ay..by {
            for px in ax..bx {
                let d = ((px as f32 + 0.5 - cx).powi(2) + (py as f32 + 0.5 - cy).powi(2)).sqrt();
                let inside = (r + 0.5 - d).clamp(0.0, 1.0);
                if inside <= 0.0 {
                    continue;
                }
                self.blend(px, py, fill, inside);
                let k = rings.iter().map(|&rr| (width / 2.0 + 0.5 - (d - rr).abs()).clamp(0.0, 1.0)).fold(0.0, f32::max);
                self.blend(px, py, ring, k * inside);
            }
        }
    }

    pub fn save_png(&self, path: &Path) -> Result<(), String> {
        let tmp = path.with_extension("tmp");
        {
            let f = std::fs::File::create(&tmp).map_err(|e| e.to_string())?;
            let mut enc = png::Encoder::new(std::io::BufWriter::new(f), self.w, self.h);
            enc.set_color(png::ColorType::Rgb);
            enc.set_depth(png::BitDepth::Eight);
            enc.set_compression(png::Compression::Fast);
            let mut wr = enc.write_header().map_err(|e| e.to_string())?;
            wr.write_image_data(&self.px).map_err(|e| e.to_string())?;
        }
        std::fs::rename(&tmp, path).map_err(|e| e.to_string())
    }
}

/* ---------------- text ---------------- */

pub struct Fonts {
    #[allow(dead_code)] // kept for lighter display text
    pub light: FontVec,
    pub regular: FontVec,
    pub bold: FontVec,
    /// CJK serif (Mincho / Ming) first, then CJK sans, in order of preference.
    pub serif: Vec<FontVec>,
    pub serif_bold: Vec<FontVec>,
}

fn load_font(p: &Path) -> Option<FontVec> {
    let b = std::fs::read(p).ok()?;
    let ext = p.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
    if ext == "ttc" || ext == "otc" { FontVec::try_from_vec_and_index(b, 0).ok() } else { FontVec::try_from_vec(b).ok() }
}

impl Fonts {
    /// Windows' own fonts (Segoe UI + whichever Japanese / Chinese fonts are installed).
    /// Tests: `MEMORY_FONTS` = "light;regular;bold", `MEMORY_CJK` = "serif;…|bold;…".
    pub fn load() -> Option<Fonts> {
        let dir = PathBuf::from(std::env::var("WINDIR").unwrap_or_else(|_| "C:\\Windows".into())).join("Fonts");
        let latin: Vec<PathBuf> = match std::env::var("MEMORY_FONTS") {
            Ok(v) => v.split(';').map(PathBuf::from).collect(),
            Err(_) => ["segoeuil.ttf", "segoeui.ttf", "seguisb.ttf"].iter().map(|f| dir.join(f)).collect(),
        };
        let (serif, bold): (Vec<PathBuf>, Vec<PathBuf>) = match std::env::var("MEMORY_CJK") {
            Ok(v) => {
                let (a, b) = v.split_once('|').unwrap_or((&v, ""));
                (a.split(';').filter(|x| !x.is_empty()).map(PathBuf::from).collect(), b.split(';').filter(|x| !x.is_empty()).map(PathBuf::from).collect())
            }
            Err(_) => (
                // Yu Mincho / MS Mincho (Japanese), MingLiU / SimSun (Chinese serif), then the sans fonts every Windows has.
                ["yumin.ttf", "YuMincho.ttc", "msmincho.ttc", "mingliu.ttc", "simsun.ttc", "msjh.ttc", "YuGothR.ttc", "msyh.ttc"].iter().map(|f| dir.join(f)).collect(),
                ["yumindb.ttf", "msjhbd.ttc", "YuGothB.ttc", "msyhbd.ttc"].iter().map(|f| dir.join(f)).collect(),
            ),
        };
        let regular = load_font(latin.get(1)?)?;
        let light = latin.first().and_then(|p| load_font(p)).unwrap_or_else(|| load_font(&latin[1]).unwrap());
        let bold_l = latin.get(2).and_then(|p| load_font(p)).unwrap_or_else(|| load_font(&latin[1]).unwrap());
        Some(Fonts {
            light,
            regular,
            bold: bold_l,
            serif: serif.iter().filter_map(|p| load_font(p)).collect(),
            serif_bold: bold.iter().filter_map(|p| load_font(p)).collect(),
        })
    }
}

pub fn measure(f: &FontVec, size: f32, s: &str) -> f32 {
    let sf = f.as_scaled(PxScale::from(size));
    let mut x = 0.0;
    let mut last = None;
    for ch in s.chars() {
        let id = sf.glyph_id(ch);
        if let Some(p) = last {
            x += sf.kern(p, id);
        }
        x += sf.h_advance(id);
        last = Some(id);
    }
    x
}

/// Draws `s` with its baseline at `y`; returns the advance width.
pub fn text(cv: &mut Canvas, f: &FontVec, size: f32, x: f32, y: f32, s: &str, c: Rgb) -> f32 {
    let sf = f.as_scaled(PxScale::from(size));
    let mut cx = x;
    let mut last = None;
    for ch in s.chars() {
        let id = sf.glyph_id(ch);
        if let Some(p) = last {
            cx += sf.kern(p, id);
        }
        let g = id.with_scale_and_position(PxScale::from(size), point(cx, y));
        if let Some(o) = f.outline_glyph(g) {
            let b = o.px_bounds();
            o.draw(|gx, gy, cov| cv.blend(b.min.x as i32 + gx as i32, b.min.y as i32 + gy as i32, c, cov));
        }
        cx += sf.h_advance(id);
        last = Some(id);
    }
    cx - x
}

/// Shortens `s` with an ellipsis so it fits in `max` px.
pub fn fit(f: &FontVec, size: f32, s: &str, max: f32) -> String {
    if measure(f, size, s) <= max {
        return s.to_string();
    }
    let mut chars: Vec<char> = s.chars().collect();
    while !chars.is_empty() {
        chars.pop();
        let t: String = chars.iter().collect::<String>().trim_end().to_string() + "…";
        if measure(f, size, &t) <= max {
            return t;
        }
    }
    "…".into()
}

/* ---------------- Windows glue ---------------- */

#[cfg(windows)]
pub(crate) mod win {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Foundation::*;
    use windows_sys::Win32::Graphics::Gdi::{EnumDisplaySettingsW, DEVMODEW, ENUM_CURRENT_SETTINGS};
    use windows_sys::Win32::System::Registry::*;
    use windows_sys::Win32::System::Threading::*;
    use windows_sys::Win32::UI::WindowsAndMessaging::*;

    pub fn wide(s: &str) -> Vec<u16> {
        std::ffi::OsStr::new(s).encode_wide().chain(Some(0)).collect()
    }

    pub fn screen() -> (u32, u32) {
        unsafe {
            let mut dm: DEVMODEW = std::mem::zeroed();
            dm.dmSize = std::mem::size_of::<DEVMODEW>() as u16;
            if EnumDisplaySettingsW(std::ptr::null(), ENUM_CURRENT_SETTINGS, &mut dm) != 0 && dm.dmPelsWidth > 0 {
                return (dm.dmPelsWidth, dm.dmPelsHeight);
            }
            ((GetSystemMetrics(SM_CXSCREEN)).max(800) as u32, (GetSystemMetrics(SM_CYSCREEN)).max(600) as u32)
        }
    }

    fn reg_set_str(root: HKEY, key: &str, name: &str, val: &str) -> bool {
        let v = wide(val);
        unsafe { RegSetKeyValueW(root, wide(key).as_ptr(), wide(name).as_ptr(), REG_SZ, v.as_ptr() as _, (v.len() * 2) as u32) == 0 }
    }

    fn reg_get_dword(root: HKEY, key: &str, name: &str) -> Option<u32> {
        let mut v: u32 = 0;
        let mut n = 4u32;
        let ok = unsafe { RegGetValueW(root, wide(key).as_ptr(), wide(name).as_ptr(), RRF_RT_REG_DWORD, std::ptr::null_mut(), &mut v as *mut u32 as _, &mut n) };
        (ok == 0).then_some(v)
    }

    pub fn system_dark() -> bool {
        reg_get_dword(HKEY_CURRENT_USER, "Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize", "AppsUseLightTheme") == Some(0)
    }

    fn reg_get_str(root: HKEY, key: &str, name: &str) -> Option<String> {
        let mut buf = [0u16; 64];
        let mut n = (buf.len() * 2) as u32;
        let ok = unsafe { RegGetValueW(root, wide(key).as_ptr(), wide(name).as_ptr(), RRF_RT_REG_SZ, std::ptr::null_mut(), buf.as_mut_ptr() as _, &mut n) };
        (ok == 0).then(|| String::from_utf16_lossy(&buf[..(n as usize / 2).saturating_sub(1)]))
    }

    /// (WallpaperStyle, TileWallpaper) as the user had them.
    pub fn wallpaper_style() -> Option<(String, String)> {
        Some((reg_get_str(HKEY_CURRENT_USER, "Control Panel\\Desktop", "WallpaperStyle")?, reg_get_str(HKEY_CURRENT_USER, "Control Panel\\Desktop", "TileWallpaper").unwrap_or_else(|| "0".into())))
    }

    /// Windows re-saves wallpapers as a lossy JPEG, which left a faint box where the live card (exact
    /// pixels) meets the paper around it. Full quality while Memory's wallpaper is on.
    pub fn full_quality(on: bool) {
        const KEY: &str = "Control Panel\\Desktop";
        const NAME: &str = "JPEGImportQuality";
        unsafe {
            if on {
                let v = 100u32;
                RegSetKeyValueW(HKEY_CURRENT_USER, wide(KEY).as_ptr(), wide(NAME).as_ptr(), REG_DWORD, &v as *const u32 as _, 4);
            } else if reg_get_dword(HKEY_CURRENT_USER, KEY, NAME) == Some(100) {
                RegDeleteKeyValueW(HKEY_CURRENT_USER, wide(KEY).as_ptr(), wide(NAME).as_ptr());
            }
        }
    }

    pub fn set_wallpaper(path: &str) -> bool {
        // Fill the screen (no tiling / letterboxing on other monitors).
        set_wallpaper_styled(path, Some(("10".into(), "0".into())))
    }

    pub fn set_wallpaper_styled(path: &str, style: Option<(String, String)>) -> bool {
        if let Some((st, tile)) = style {
            reg_set_str(HKEY_CURRENT_USER, "Control Panel\\Desktop", "WallpaperStyle", &st);
            reg_set_str(HKEY_CURRENT_USER, "Control Panel\\Desktop", "TileWallpaper", &tile);
        }
        let p = wide(path);
        unsafe { SystemParametersInfoW(SPI_SETDESKWALLPAPER, 0, p.as_ptr() as _, SPIF_UPDATEINIFILE | SPIF_SENDWININICHANGE) != 0 }
    }

    pub fn current_wallpaper() -> String {
        let mut buf = [0u16; 1024];
        unsafe { SystemParametersInfoW(SPI_GETDESKWALLPAPER, buf.len() as u32, buf.as_mut_ptr() as _, 0) };
        let n = buf.iter().position(|&c| c == 0).unwrap_or(0);
        String::from_utf16_lossy(&buf[..n])
    }

    const RUN: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Run";
    const RUN_NAME: &str = "Memory Wallpaper";

    pub fn set_autostart(cmd: Option<&str>) {
        match cmd {
            Some(c) => {
                reg_set_str(HKEY_CURRENT_USER, RUN, RUN_NAME, c);
            }
            None => unsafe {
                RegDeleteKeyValueW(HKEY_CURRENT_USER, wide(RUN).as_ptr(), wide(RUN_NAME).as_ptr());
            },
        }
    }

    const MUTEX: &str = "Local\\MemoryWallpaper";
    const QUIT: &str = "Local\\MemoryWallpaperQuit";

    /// Holds the single-instance mutex for the life of the process; None if one is already running.
    /// If one is on its way out (just turned off, or an older version being replaced), waits for it.
    pub fn single_instance() -> Option<HANDLE> {
        for _ in 0..40 {
            unsafe {
                let h = CreateMutexW(std::ptr::null(), 0, wide(MUTEX).as_ptr());
                if h.is_null() {
                    return None;
                }
                if GetLastError() != ERROR_ALREADY_EXISTS {
                    return Some(h);
                }
                CloseHandle(h);
            }
            std::thread::sleep(std::time::Duration::from_millis(250));
        }
        None
    }

    pub fn quit_event() -> HANDLE {
        unsafe {
            let h = CreateEventW(std::ptr::null(), 1, 0, wide(QUIT).as_ptr());
            ResetEvent(h);
            h
        }
    }

    /// Sleeps up to `ms`; true if asked to quit.
    pub fn wait_quit(h: HANDLE, ms: u32) -> bool {
        unsafe { WaitForSingleObject(h, ms) == WAIT_OBJECT_0 }
    }

    pub fn signal_quit() {
        unsafe {
            let h = OpenEventW(EVENT_MODIFY_STATE, 0, wide(QUIT).as_ptr());
            if !h.is_null() {
                SetEvent(h);
                CloseHandle(h);
            }
        }
    }

    /// Primary monitor scale (1.0 = 96 dpi), before any window exists.
    pub fn system_scale() -> f32 {
        unsafe { windows_sys::Win32::UI::HiDpi::GetDpiForSystem() as f32 / 96.0 }.max(1.0)
    }

    /// The window that holds the desktop icons: Progman on Windows 11 24H2+, else a WorkerW.
    fn desktop_host() -> HWND {
        unsafe {
            let progman = FindWindowW(wide("Progman").as_ptr(), std::ptr::null());
            if !FindWindowExW(progman, std::ptr::null_mut(), wide("SHELLDLL_DefView").as_ptr(), std::ptr::null()).is_null() {
                return progman;
            }
            unsafe extern "system" fn find(h: HWND, out: LPARAM) -> windows_sys::core::BOOL {
                let dv = unsafe { FindWindowExW(h, std::ptr::null_mut(), wide("SHELLDLL_DefView").as_ptr(), std::ptr::null()) };
                if !dv.is_null() {
                    unsafe { *(out as *mut HWND) = h };
                    return 0;
                }
                1
            }
            let mut host: HWND = std::ptr::null_mut();
            EnumWindows(Some(find), &mut host as *mut HWND as LPARAM);
            if host.is_null() { progman } else { host }
        }
    }

    static OLD_PROC: std::sync::atomic::AtomicIsize = std::sync::atomic::AtomicIsize::new(0);

    /// No window chrome at all, so the card is just pixels on the desktop: Windows 11 otherwise
    /// adds a drop shadow, a grey border and rounded corners (egui turns the shadow on for every
    /// borderless window, which also leaves a 1px frame strip along the top).
    unsafe fn frameless(hwnd: HWND) {
        use windows_sys::Win32::Graphics::Dwm::*;
        unsafe extern "system" fn proc(h: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
            if msg == WM_NCCALCSIZE && wp != 0 {
                return 0; // the whole window is client area
            }
            if msg == WM_NCPAINT {
                return 0;
            }
            if msg == WM_NCACTIVATE {
                return 1; // never paint a caption
            }
            // Always behind every other window: whatever asks to move the card up the stack (a click,
            // Windows restoring windows, Show desktop, another app), it stays at the bottom.
            if msg == WM_WINDOWPOSCHANGING && lp != 0 {
                let wp = unsafe { &mut *(lp as *mut WINDOWPOS) };
                if wp.flags & SWP_NOZORDER == 0 {
                    match slot(h) {
                        Some(after) => wp.hwndInsertAfter = after,
                        None => wp.flags |= SWP_NOZORDER, // already in its place
                    }
                }
            }
            if msg == WM_MOUSEACTIVATE {
                return MA_NOACTIVATE as LRESULT; // a click never brings it forward
            }
            let old = OLD_PROC.load(std::sync::atomic::Ordering::Relaxed);
            unsafe { CallWindowProcW(std::mem::transmute::<isize, WNDPROC>(old), h, msg, wp, lp) }
        }
        unsafe {
            if OLD_PROC.load(std::sync::atomic::Ordering::Relaxed) == 0 {
                let old = SetWindowLongPtrW(hwnd, GWLP_WNDPROC, proc as *const () as isize);
                OLD_PROC.store(old, std::sync::atomic::Ordering::Relaxed);
            }
            let set = |attr: i32, v: u32| {
                DwmSetWindowAttribute(hwnd, attr as u32, &v as *const u32 as *const core::ffi::c_void, 4);
            };
            set(DWMWA_NCRENDERING_POLICY, DWMNCRP_DISABLED as u32);
            set(DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_DONOTROUND as u32);
            set(DWMWA_BORDER_COLOR, DWMWA_COLOR_NONE);
            let st = GetWindowLongPtrW(hwnd, GWL_STYLE);
            SetWindowLongPtrW(hwnd, GWL_STYLE, st & !((WS_CAPTION | WS_THICKFRAME | WS_BORDER | WS_DLGFRAME) as isize));
        }
    }

    static CARD: std::sync::atomic::AtomicIsize = std::sync::atomic::AtomicIsize::new(0);

    static HOST: std::sync::atomic::AtomicIsize = std::sync::atomic::AtomicIsize::new(0);

    /// Where the card belongs: directly above the desktop and under everything else. Returns the window
    /// to go beneath, or None when the card is already there. ("The very bottom" isn't the same place:
    /// that can be under the desktop itself, where the card disappears.)
    fn slot(card: HWND) -> Option<HWND> {
        unsafe {
            let mut host = HOST.load(std::sync::atomic::Ordering::Relaxed) as HWND;
            // (Windows can move the icons to another window, e.g. when the wallpaper changes)
            if host.is_null() || FindWindowExW(host, std::ptr::null_mut(), wide("SHELLDLL_DefView").as_ptr(), std::ptr::null()).is_null() {
                host = desktop_host();
                HOST.store(host as isize, std::sync::atomic::Ordering::Relaxed);
            }
            if host.is_null() {
                return Some(HWND_BOTTOM);
            }
            let above = GetWindow(host, GW_HWNDPREV);
            if above == card {
                None
            } else if above.is_null() {
                Some(HWND_TOP) // the desktop is in front (Show desktop): stay visible on it
            } else {
                Some(above)
            }
        }
    }

    /// Back to its place, without moving, resizing or activating it. Does nothing when it's there
    /// already, so windows, menus and tooltips opening don't make the card redraw.
    fn sink() {
        let h = CARD.load(std::sync::atomic::Ordering::Relaxed) as HWND;
        if h.is_null() {
            return;
        }
        if let Some(after) = slot(h) {
            unsafe { SetWindowPos(h, after, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_NOOWNERZORDER) };
        }
    }

    /// The card's window is gone: Windows removes it when Explorer restarts.
    pub fn card_lost() -> bool {
        let h = CARD.load(std::sync::atomic::Ordering::Relaxed) as HWND;
        !h.is_null() && unsafe { IsWindow(h) } == 0
    }

    /// Some windows appear or come forward without the card being asked to move (installers,
    /// admin windows, windows that place themselves at the bottom), which could leave them under
    /// the card. Whenever any window comes forward, appears or is restored, the card sinks again.
    unsafe fn keep_at_bottom(hwnd: HWND) {
        use windows_sys::Win32::UI::Accessibility::*;
        unsafe extern "system" fn hook(_: HWINEVENTHOOK, _ev: u32, h: HWND, obj: i32, _child: i32, _: u32, _: u32) {
            let card = CARD.load(std::sync::atomic::Ordering::Relaxed);
            if obj != OBJID_WINDOW || h.is_null() || h as isize == card {
                return;
            }
            // only top-level windows matter
            if unsafe { GetAncestor(h, GA_ROOT) } != h {
                return;
            }
            sink();
        }
        if CARD.swap(hwnd as isize, std::sync::atomic::Ordering::Relaxed) != 0 {
            return; // hooks already in place
        }
        unsafe {
            for (a, b) in [(EVENT_SYSTEM_FOREGROUND, EVENT_SYSTEM_FOREGROUND), (EVENT_SYSTEM_MINIMIZEEND, EVENT_SYSTEM_MINIMIZEEND), (EVENT_OBJECT_SHOW, EVENT_OBJECT_SHOW)] {
                SetWinEventHook(a, b, std::ptr::null_mut(), Some(hook), 0, 0, WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS);
            }
        }
    }

    /// Puts the card on the desktop layer: owned by the desktop (so it survives Win+D), never
    /// activated by clicks, out of the taskbar and Alt+Tab, at the bottom of the window stack.
    pub fn pin(hwnd: isize, x: i32, y: i32, w: i32, h: i32) {
        let hwnd = hwnd as HWND;
        unsafe {
            frameless(hwnd);
            keep_at_bottom(hwnd);
            let host = desktop_host();
            HOST.store(host as isize, std::sync::atomic::Ordering::Relaxed);
            SetWindowLongPtrW(hwnd, GWLP_HWNDPARENT, host as isize);
            let ex = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
            SetWindowLongPtrW(hwnd, GWL_EXSTYLE, ex | (WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE) as isize);
            SetWindowPos(hwnd, HWND_BOTTOM, x, y, w, h, SWP_NOACTIVATE | SWP_FRAMECHANGED | SWP_SHOWWINDOW);
        }
    }

    pub fn place(hwnd: isize, x: i32, y: i32, w: i32, h: i32) {
        unsafe { SetWindowPos(hwnd as HWND, HWND_BOTTOM, x, y, w, h, SWP_NOACTIVATE) };
    }

    /// Only this part of the window (window pixels) shows and takes clicks; `None` = all of it.
    /// The window itself never moves, so nothing jumps when a page needs room to fall.
    pub fn region(hwnd: isize, r: Option<(i32, i32, i32, i32)>) {
        use windows_sys::Win32::Graphics::Gdi::{CreateRectRgn, SetWindowRgn};
        unsafe {
            match r {
                Some((x, y, w, h)) => {
                    let rg = CreateRectRgn(x, y, x + w, y + h);
                    SetWindowRgn(hwnd as HWND, rg, 1); // the system owns the region now
                }
                None => {
                    SetWindowRgn(hwnd as HWND, std::ptr::null_mut(), 1);
                }
            }
        }
    }

    /// Someone is at the PC: it's unlocked and was used in the last few seconds.
    pub fn user_present() -> bool {
        use windows_sys::Win32::System::StationsAndDesktops::{CloseDesktop, OpenInputDesktop, SwitchDesktop, DESKTOP_SWITCHDESKTOP};
        use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetLastInputInfo, LASTINPUTINFO};
        unsafe {
            // The lock screen is a different input desktop: we can't switch to ours while it's up.
            let d = OpenInputDesktop(0, 0, DESKTOP_SWITCHDESKTOP);
            if d.is_null() {
                return false;
            }
            let unlocked = SwitchDesktop(d) != 0;
            CloseDesktop(d);
            if !unlocked {
                return false;
            }
            let mut li = LASTINPUTINFO { cbSize: std::mem::size_of::<LASTINPUTINFO>() as u32, dwTime: 0 };
            if GetLastInputInfo(&mut li) == 0 {
                return true;
            }
            let idle = windows_sys::Win32::System::SystemInformation::GetTickCount().wrapping_sub(li.dwTime);
            idle < 4000
        }
    }

    pub fn running() -> bool {
        unsafe {
            let h = OpenMutexW(SYNCHRONIZATION_SYNCHRONIZE, 0, wide(MUTEX).as_ptr());
            if h.is_null() {
                return false;
            }
            CloseHandle(h);
            true
        }
    }
}

#[cfg(not(windows))]
pub(crate) mod win {
    pub fn screen() -> (u32, u32) {
        (1920, 1080)
    }
    pub fn system_dark() -> bool {
        true
    }
    pub fn set_wallpaper(_: &str) -> bool {
        false
    }
    pub fn set_wallpaper_styled(_: &str, _: Option<(String, String)>) -> bool {
        false
    }
    pub fn full_quality(_: bool) {}
    pub fn wallpaper_style() -> Option<(String, String)> {
        None
    }
    pub fn current_wallpaper() -> String {
        String::new()
    }
    pub fn set_autostart(_: Option<&str>) {}
    pub fn system_scale() -> f32 {
        1.0
    }
    pub fn pin(_: isize, _: i32, _: i32, _: i32, _: i32) {}
    pub fn place(_: isize, _: i32, _: i32, _: i32, _: i32) {}
    pub fn region(_: isize, _: Option<(i32, i32, i32, i32)>) {}
    pub fn user_present() -> bool {
        true
    }
    pub fn signal_quit() {}
    pub fn running() -> bool {
        false
    }
}

/* ---------------- control (from the app) ---------------- */

fn exe() -> String {
    std::env::current_exe().map(|p| p.display().to_string()).unwrap_or_default()
}

/// Turn the wallpaper on: start the background mode now and with Windows.
pub fn enable() {
    win::set_autostart(Some(&format!("\"{}\" --background", exe())));
    // Still running an older version (it stays open through updates)? Let this one take over.
    let current = std::fs::read_to_string(version_path()).is_ok_and(|v| v.trim() == env!("CARGO_PKG_VERSION"));
    if win::running() && !current {
        win::signal_quit();
    }
    // If one is running it keeps going and this one leaves; if it's just closing, this one waits for it.
    let _ = std::process::Command::new(exe()).arg("--background").spawn();
}

fn version_path() -> PathBuf {
    data_dir().join("desk-version.txt")
}

/// Turn it off (after saving the setting): the background mode puts your previous wallpaper back and exits.
pub fn disable() {
    win::set_autostart(None);
    win::signal_quit();
}

pub fn is_running() -> bool {
    win::running()
}

/* ---------------- background mode ---------------- */

#[derive(serde::Serialize, serde::Deserialize, Default)]
struct WallState {
    /// The wallpaper (and its Fill/Fit/Tile style) to put back when this is turned off.
    #[serde(default)]
    previous: String,
    #[serde(default)]
    style: Option<(String, String)>,
}

fn state_path() -> PathBuf {
    data_dir().join("wallpaper.json")
}
fn image_path(n: u8) -> PathBuf {
    data_dir().join(format!("wallpaper-{n}.png"))
}

fn is_ours(p: &str) -> bool {
    let p = p.to_lowercase();
    p.contains("\\memory\\wallpaper-") && p.ends_with(".png")
}

fn remember_previous() {
    let known = state_path().exists();
    let cur = win::current_wallpaper();
    // A picture you picked, also one picked while Memory's was on. An empty answer (a plain colour, or
    // Windows still switching) never replaces a picture we know about.
    if !is_ours(&cur) && (!cur.is_empty() || !known) {
        let _ = write_atomic(&state_path(), &serde_json::to_vec(&WallState { previous: cur, style: win::wallpaper_style() }).unwrap_or_default());
    }
}

fn restore_previous() {
    let st: WallState = std::fs::read(state_path()).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
    if is_ours(&win::current_wallpaper()) {
        // "" = a plain colour. A picture that has since been deleted: Windows' own, rather than black.
        let gone = !st.previous.is_empty() && !Path::new(&st.previous).exists();
        let path = if gone { default_picture() } else { st.previous.clone() };
        win::set_wallpaper_styled(&path, st.style.clone());
    }
    win::full_quality(false);
}

fn default_picture() -> String {
    let w = std::env::var("WINDIR").unwrap_or_else(|_| "C:\\Windows".into());
    PathBuf::from(w).join("Web\\Wallpaper\\Windows\\img0.jpg").display().to_string()
}

fn mtime(p: &Path) -> Option<SystemTime> {
    std::fs::metadata(p).ok().and_then(|m| m.modified().ok())
}

pub fn dark_for(theme: ThemeChoice) -> bool {
    match theme {
        ThemeChoice::Dark => true,
        ThemeChoice::Light => false,
        ThemeChoice::System => win::system_dark(),
    }
}

/// Renders the current wallpaper image once (also used for previews). Returns its path.
pub fn render_now(notes: &[&Note], cal: &mut CalStore, settings: &Settings, slot: u8) -> Result<PathBuf, String> {
    let cv = draw(notes, cal, settings)?;
    let path = image_path(slot);
    cv.save_png(&path)?;
    Ok(path)
}

fn draw(notes: &[&Note], cal: &mut CalStore, settings: &Settings) -> Result<Canvas, String> {
    let fonts = Fonts::load().ok_or("Couldn't load Segoe UI from Windows\\Fonts")?;
    let (w, h) = win::screen();
    let mut data = crate::desk::Data { notes, cal };
    crate::tradition::set(&settings.cal_style);
    Ok(crate::desk::wallpaper(w, h, dark_for(settings.theme), &fonts, &mut data, settings.week_start.min(1), now_ms()))
}

fn hash(px: &[u8]) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    px.hash(&mut h);
    h.finish()
}

/// Close, putting your own wallpaper back only if Memory's was turned off (not when a newer version
/// is taking over).
#[cfg(windows)]
fn stop() -> ! {
    if !Settings::load().wallpaper {
        restore_previous();
    }
    std::process::exit(0);
}

/// Start again in a fresh process (Explorer restarted and took the card's window with it).
#[cfg(windows)]
fn respawn() -> ! {
    std::thread::sleep(std::time::Duration::from_secs(4)); // the new desktop needs a moment
    let _ = std::process::Command::new(exe()).arg("--background").spawn();
    std::process::exit(0);
}

/// `memory.exe --background`: keeps the wallpaper current until it's turned off, and shows the
/// live month card on the desktop.
#[cfg(windows)]
pub fn run_background() {
    use crate::deskapp::Shared;
    use std::sync::{Arc, Mutex};
    let Some(_mutex) = win::single_instance() else { return };
    let quit = win::quit_event() as usize;
    let _ = std::fs::write(version_path(), env!("CARGO_PKG_VERSION"));
    win::full_quality(true);
    let settings = Settings::load();
    let shared = Arc::new(Mutex::new(Shared { notes: Store::load().notes, cal: CalStore::load(), settings, rev: 0 }));
    let ctx_slot: Arc<Mutex<Option<eframe::egui::Context>>> = Arc::new(Mutex::new(None));
    {
        let (shared, ctx_slot) = (shared.clone(), ctx_slot.clone());
        std::thread::spawn(move || worker(shared, ctx_slot));
    }
    // Turning it off works at once, even while the worker is busy with the network.
    std::thread::spawn(move || loop {
        if win::wait_quit(quit as windows_sys::Win32::Foundation::HANDLE, 2000) {
            stop();
        }
        if win::card_lost() {
            respawn();
        }
    });
    // The live card. Without a GPU/OpenGL the wallpaper still updates from the worker.
    if crate::deskapp::run(shared, ctx_slot).is_err() {
        loop {
            std::thread::sleep(std::time::Duration::from_secs(3600));
        }
    }
    respawn(); // the card's window was closed from outside
}

#[cfg(windows)]
fn worker(shared: std::sync::Arc<std::sync::Mutex<crate::deskapp::Shared>>, ctx_slot: std::sync::Arc<std::sync::Mutex<Option<eframe::egui::Context>>>) {
    let notes_path = data_dir().join("notes.json");
    let watched = [notes_path.clone(), data_dir().join("calendars.json"), crate::cal::cache_path()];
    let mut remote: (Vec<Note>, Vec<crate::cal::Source>) = (vec![], vec![]);
    let mut remote_rev = 0u64;
    let mut last_pull: i64 = 0;
    let mut last_fetch: i64 = 0;
    let mut last_key = String::new();
    let mut slot = 0u8;
    let mut shown = 0u64;

    loop {
        let settings = Settings::load();
        if !settings.wallpaper {
            stop();
        }
        let now = now_ms();

        // Phone changes arrive through sync (Google Drive or the Gist), even while the app is closed.
        if settings.sync_on() && now - last_pull > 5 * 60_000 {
            last_pull = now;
            if let Ok(r) = crate::sync::pull(&settings.sync_job()) {
                // Redraw only when something on the phone actually changed.
                let fp = |r: &(Vec<Note>, Vec<crate::cal::Source>)| (r.0.len(), r.0.iter().map(|n| n.updated).max(), r.1.len(), r.1.iter().map(|s| s.updated).max());
                if fp(&r) != fp(&remote) {
                    remote_rev += 1;
                }
                remote = r;
            }
        }
        // Calendars: refetch every 15 minutes (the app does the same while it's open).
        if now - last_fetch > 15 * 60_000 {
            last_fetch = now;
            let mut cal = CalStore::load();
            cal.merge(remote.1.clone());
            let agent = crate::ai::agent();
            for s in cal.needs_fetch(10 * 60_000) {
                let res = crate::cal::fetch(&s, &agent);
                cal.apply(&s.id, res);
            }
        }

        let stamp: Vec<Option<SystemTime>> = watched.iter().map(|p| mtime(p)).collect();
        let (w, h) = win::screen();
        let key = format!(
            "{:?}|{}|{}|{}x{}|{}|{}|{}",
            stamp,
            remote_rev,
            local(now).format("%Y-%m-%d"),
            w,
            h,
            dark_for(settings.theme),
            settings.week_start,
            now / (15 * 60_000) // past items fade, the stamp moves on
        );
        if key != last_key {
            let mut store = Store::load();
            store.merge(remote.0.clone()); // in memory only: the app owns notes.json
            let mut cal = CalStore::load();
            cal.merge(remote.1.clone());
            {
                let notes = store.live();
                if let Ok(cv) = draw(&notes, &mut cal, &settings) {
                    // Setting a wallpaper makes Windows redraw the whole desktop (a flicker on every
                    // screen): only when the picture is really different.
                    let picture = hash(&cv.px);
                    if picture == shown {
                        last_key = key;
                    } else {
                        slot ^= 1; // alternate files so Windows always notices the change
                        let p = image_path(slot);
                        remember_previous();
                        if cv.save_png(&p).is_ok() && win::set_wallpaper(&p.display().to_string()) {
                            shown = picture;
                            last_key = key;
                        }
                    }
                }
            }
            // Hand the same data to the live card.
            if let Ok(mut sh) = shared.lock() {
                sh.notes = store.notes;
                sh.cal = cal;
                sh.settings = settings;
                sh.rev += 1;
            }
            if let Some(ctx) = ctx_slot.lock().ok().and_then(|c| c.clone()) {
                ctx.request_repaint();
            }
        }
        std::thread::sleep(std::time::Duration::from_secs(3));
    }
}

#[cfg(not(windows))]
pub fn run_background() {}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cal::{add_days, day_start};
    use crate::time::local;
    use crate::model::{Item, Kind, Repeat};

    #[test]
    fn renders_a_wallpaper() {
        let Some(fonts) = Fonts::load() else {
            eprintln!("no fonts: set MEMORY_FONTS=light;regular;bold");
            return;
        };
        std::env::set_var("TZ", "Australia/Sydney");
        let dir = std::env::temp_dir().join(format!("memwall-{}", crate::model::uid()));
        std::fs::create_dir_all(&dir).unwrap();
        std::env::set_var("APPDATA", &dir);
        let now = chrono::NaiveDate::from_ymd_opt(2026, 12, 18).unwrap().and_hms_opt(15, 10, 0).unwrap();
        let now = crate::time::from_local(now);
        let at = |d: i64, h: u32| crate::time::from_local(local(add_days(day_start(now), d)).date_naive().and_hms_opt(h, 0, 0).unwrap());
        let notes = vec![
            Note { id: "a".into(), title: "Call mum".into(), due: Some(at(1, 10)), important: true, created: 1, updated: 1, ..Default::default() },
            Note {
                id: "b".into(),
                title: "Groceries".into(),
                kind: Kind::Check,
                items: vec![Item { id: "i".into(), text: "Eggs".into(), due: Some(at(0, 17)), ..Default::default() }],
                created: 1,
                updated: 1,
                ..Default::default()
            },
            Note { id: "c".into(), title: "Bins out".into(), due: Some(at(-4, 19)), repeat: Repeat::Week, created: 1, updated: 1, ..Default::default() },
            Note { id: "d".into(), title: "Day 6 (Dec 18) — Linear Relationships Pt 1: Gradient and intercepts".into(), due: Some(at(0, 9)), color: Some("indigo".into()), created: 1, updated: 1, ..Default::default() },
            Note { id: "e".into(), title: "Gym".into(), due: Some(at(0, 19)), slot: Some("evening".into()), color: Some("green".into()), created: 1, updated: 1, ..Default::default() },
            Note { id: "s1".into(), title: "Learn to make dumplings".into(), spare: true, color: Some("gold".into()), created: 1, updated: 1, ..Default::default() },
            Note { id: "s2".into(), title: "Fix the bike light".into(), spare: true, created: 1, updated: 1, ..Default::default() },
            Note {
                id: "ev".into(),
                title: "Dentist".into(),
                body: "Bring the referral letter".into(),
                event: Some(crate::model::EventLink { src: "f".into(), uid: "dentist".into(), start: chrono::DateTime::parse_from_rfc3339("2026-12-18T03:30:00Z").unwrap().timestamp_millis(), title: "Dentist".into() }),
                created: 1,
                updated: 1,
                ..Default::default()
            },
        ];
        let refs: Vec<&Note> = notes.iter().collect();
        let mut cal = CalStore::load();
        cal.put(crate::cal::Source { id: "f".into(), kind: "file".into(), name: "Personal".into(), ics: Some(include_str!("../testdata/sample.ics").into()), ..Default::default() });
        let out = std::env::var("WALL_OUT").map(PathBuf::from).unwrap_or_else(|_| dir.clone());
        let mut data = crate::desk::Data { notes: &refs, cal: &mut cal };
        for (name, w, h, dark) in [("light-1080p", 1920, 1080, false), ("dark-1440p", 2560, 1440, true), ("light-4k", 3840, 2160, false), ("dark-4k", 3840, 2160, true)] {
            let cv = crate::desk::wallpaper(w, h, dark, &fonts, &mut data, 0, now);
            cv.save_png(&out.join(format!("wall-{name}.png"))).unwrap();
        }
        // The live calendar: Month tab mid-slide, and Day tab with a page tearing off.
        // CARD_W=3840 renders the live card and the tear at 4K (for close-ups)
        let cw: u32 = std::env::var("CARD_W").ok().and_then(|v| v.parse().ok()).unwrap_or(1920);
        let lay = crate::desk::Layout::new(cw, cw * 9 / 16);
        let mut st = crate::desk::CardState {
            tab: crate::desk::Tab::Month,
            day: day_start(now),
            tab_fade: None,
            rip: None,
            month: (2027, 1),
            sel: add_days(day_start(now), 4),
            hover: Some(crate::desk::Hit::Next),
            slide: Some(((2026, 12), 1.0, 0.45)),
            glide: None,
            week_start: 0,
            live: true,
        };
        let (cv, hits) = crate::desk::desk_canvas(&lay, lay.card_window(), false, &fonts, &mut data, &st, now);
        assert!(hits.areas.iter().any(|(_, h)| matches!(h, crate::desk::Hit::Day(_))));
        cv.save_png(&out.join("card-month.png")).unwrap();
        let still = crate::desk::CardState { slide: None, hover: None, month: (2026, 12), ..st.clone() };
        let (cv, _) = crate::desk::desk_canvas(&lay, lay.card_window(), false, &fonts, &mut data, &still, now);
        cv.save_png(&out.join("card-month-still.png")).unwrap();
        st.tab = crate::desk::Tab::Day;
        st.slide = None;
        st.hover = Some(crate::desk::Hit::TabMonth);
        let (cv, hits) = crate::desk::desk_canvas(&lay, lay.card_window(), false, &fonts, &mut data, &st, now);
        assert!(hits.areas.iter().any(|(_, h)| matches!(h, crate::desk::Hit::Note(_))), "today's notes are clickable on the page");
        cv.save_png(&out.join("card-day.png")).unwrap();
        // the rip: yesterday's page over today's
        let yesterday = add_days(day_start(now), -1);
        let sprite = crate::desk::page_sprite(&lay, false, &fonts, &mut data, yesterday, now);
        st.hover = None;
        let win = lay.rip_window();
        let (base, _) = crate::desk::desk_canvas(&lay, win, false, &fonts, &mut data, &st, now);
        let t0 = std::time::Instant::now();
        for (i, p) in [0.0f32, 0.18, 0.32, 0.5, 0.7, 0.9].into_iter().enumerate() {
            let mut f = base.clone();
            crate::desk::rip_frame(&mut f, &sprite, p, lay.s);
            f.save_png(&out.join(format!("rip-{i}.png"))).unwrap();
        }
        eprintln!("6 rip frames in {:?}", t0.elapsed());
        // what a hover / click costs now: the calendar over cached paper
        let win = lay.card_window();
        let t1 = std::time::Instant::now();
        let paper = crate::desk::paper_canvas(&lay, win, false);
        let t_paper = t1.elapsed();
        let t2 = std::time::Instant::now();
        for tab in [crate::desk::Tab::Day, crate::desk::Tab::Month, crate::desk::Tab::Day, crate::desk::Tab::Month] {
            st.tab = tab;
            let _ = crate::desk::desk_on(&paper, &lay, false, &fonts, &mut data, &st, now);
        }
        eprintln!("paper once: {:?}; one calendar frame: {:?}", t_paper, t2.elapsed() / 4);
        if std::env::var("RIP_FRAMES").is_ok() {
            std::fs::create_dir_all(out.join("frames")).unwrap();
            let n: usize = std::env::var("RIP_N").ok().and_then(|v| v.parse().ok()).unwrap_or(48);
            for i in 0..=n + 8 {
                let mut f = base.clone();
                let p = i as f32 / n as f32;
                if p < 1.0 {
                    crate::desk::rip_frame(&mut f, &sprite, p, lay.s);
                }
                f.save_png(&out.join(format!("frames/{i:03}.png"))).unwrap();
            }
        }
    }
}
