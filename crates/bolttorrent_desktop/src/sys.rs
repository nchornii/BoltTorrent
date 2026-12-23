//! System calls the window needs around GPUI: an invisible window for checks (`--offscreen`),
//! a picture of it (`--shot`), rounded corners, the Windows build (for Mica), one instance per
//! data folder, a console for messages and a box for fatal errors. Taken from the classic
//! window (crates/bolttorrent/src/sys.rs). What macOS and Linux do is in `sys/mac.rs` and
//! `sys/linux.rs`.

/// How a window takes another size (`fit_window`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(target_os = "linux", allow(dead_code))]
pub enum Grow {
    /// It comes up, in the middle of the screen the pointer is on.
    Open,
    /// Both ways from where it is.
    Middle,
    /// Upward: its foot, with the button under the pointer, stays.
    Foot,
    /// Out of everybody's sight, for a picture.
    Parked,
}

#[cfg(windows)]
mod imp {
    use std::{
        path::Path,
        sync::atomic::{AtomicUsize, Ordering},
    };

    use anyhow::{Context as _, bail};
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    use super::Grow;
    use windows_sys::Win32::{
        Foundation::{HWND, POINT, RECT},
        Graphics::{
            Dwm::{
                DWMWA_EXTENDED_FRAME_BOUNDS, DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND,
                DwmGetWindowAttribute, DwmSetWindowAttribute,
            },
            Gdi::{
                BI_RGB, BITMAPINFO, BITMAPINFOHEADER, CreateCompatibleDC, CreateDIBSection,
                DIB_RGB_COLORS, DeleteDC, DeleteObject, GetDC, GetMonitorInfoW,
                MONITOR_DEFAULTTONEAREST, MONITOR_DEFAULTTOPRIMARY, MONITORINFO, MonitorFromPoint,
                MonitorFromWindow, ReleaseDC, SelectObject,
            },
        },
        Storage::Xps::PrintWindow,
        System::{
            Console::{ATTACH_PARENT_PROCESS, AttachConsole},
            Registry::{HKEY_LOCAL_MACHINE, RRF_RT_REG_SZ, RegGetValueW},
        },
        UI::{
            HiDpi::{GetDpiForMonitor, GetDpiForWindow, MDT_EFFECTIVE_DPI},
            Input::KeyboardAndMouse::ReleaseCapture,
            WindowsAndMessaging::{
                GWL_EXSTYLE, GWL_STYLE, GetClientRect, GetCursorPos, GetWindowLongPtrW,
                GetWindowPlacement,
                GetWindowRect, IsWindow, IsWindowVisible, IsZoomed, SW_HIDE, SW_SHOWMINIMIZED, SW_SHOWNA,
                ShowWindow, WINDOWPLACEMENT, WPF_RESTORETOMAXIMIZED,
                HTCAPTION, HWND_BOTTOM, HWND_TOPMOST,
                LWA_ALPHA, MB_ICONERROR, MB_OK, MessageBoxW, PostMessageW, SC_MOVE,
                SWP_FRAMECHANGED, SWP_NOACTIVATE, SWP_NOSIZE, SWP_NOZORDER, SWP_SHOWWINDOW, SetLayeredWindowAttributes,
                SetWindowLongPtrW, SetWindowPos, WM_SYSCOMMAND, WS_EX_LAYERED, WS_EX_NOACTIVATE,
                WS_EX_TOOLWINDOW, WS_EX_TRANSPARENT, WS_POPUP,
            },
        },
    };

    /// Where `--offscreen` parks the window: far outside every screen.
    const PARK: i32 = -32000;
    /// PW_RENDERFULLCONTENT: also captures windows drawn by the GPU (DirectComposition).
    const PW_RENDERFULLCONTENT: u32 = 2;

    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }

    // Keep an integer copy so PrintWindow can run off the UI thread.
    #[derive(Clone, Copy)]
    pub struct WindowTarget(usize);

    pub fn window_target(window: &gpui_kit::Window) -> Option<WindowTarget> {
        let handle = HasWindowHandle::window_handle(window).ok()?;
        let RawWindowHandle::Win32(handle) = handle.as_raw() else {
            return None;
        };
        Some(WindowTarget(handle.hwnd.get() as usize))
    }

    impl WindowTarget {
        fn hwnd(self) -> HWND {
            self.0 as HWND
        }
    }

    /// The main window, for the tray's show and hide. Kept by its handle: its title changes
    /// («Show speed in title bar»), and other windows of the program have titles too.
    static MAIN: Kept = Kept(AtomicUsize::new(0));

    struct Kept(AtomicUsize);

    impl Kept {
        fn get(&self) -> Option<HWND> {
            let hwnd = self.0.load(Ordering::Relaxed) as HWND;
            (!hwnd.is_null() && unsafe { IsWindow(hwnd) } != 0).then_some(hwnd)
        }
    }

    pub fn set_main_window(target: WindowTarget) {
        MAIN.0.store(target.0, Ordering::Relaxed);
    }

    /// The main window while it exists.
    pub fn main_window() -> Option<HWND> {
        MAIN.get()
    }

    /// The main window is in the tray: hidden, not merely minimised.
    pub fn main_in_tray() -> bool {
        main_window().is_some_and(|hwnd| unsafe { IsWindowVisible(hwnd) } == 0)
    }

    /// Shows a window that was hidden, as it was and without giving it the focus, or hides it.
    pub fn set_window_shown(target: WindowTarget, shown: bool) {
        unsafe { ShowWindow(target.hwnd(), if shown { SW_SHOWNA } else { SW_HIDE }) };
    }

    pub fn frame_mini(target: WindowTarget) {
        // GPUI PopUp supplies TOOLWINDOW and TOPMOST. WS_POPUP removes the overlapped frame.
        unsafe { SetWindowLongPtrW(target.hwnd(), GWL_STYLE, WS_POPUP as isize) };
    }

    /// Make the hidden window transparent and untouchable before showing it outside the desktop.
    pub fn park_window(target: WindowTarget, (w, h): (f32, f32)) {
        let hwnd = target.hwnd();
        unsafe {
            let ex = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
            let wanted =
                (WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE) as isize;
            SetWindowLongPtrW(hwnd, GWL_EXSTYLE, ex | wanted);
            SetLayeredWindowAttributes(hwnd, 0, 0, LWA_ALPHA);
            let dpi = GetDpiForWindow(hwnd).max(96) as f32;
            SetWindowPos(
                hwnd,
                HWND_BOTTOM,
                PARK,
                PARK,
                (w * dpi / 96.).round() as i32,
                (h * dpi / 96.).round() as i32,
                SWP_NOACTIVATE | SWP_FRAMECHANGED | SWP_SHOWWINDOW,
            );
        }
    }

    pub fn show_mini(target: WindowTarget, (w, h): (f32, f32), position: Option<[i32; 2]>) {
        let hwnd = target.hwnd();
        unsafe {
            let [x, y] = position.unwrap_or([0, 0]);
            let monitor = MonitorFromPoint(POINT { x, y }, MONITOR_DEFAULTTOPRIMARY);
            let mut info = MONITORINFO {
                cbSize: std::mem::size_of::<MONITORINFO>() as u32,
                ..Default::default()
            };
            if GetMonitorInfoW(monitor, &mut info) == 0 {
                tracing::warn!("Could not find a monitor for the mini window");
                return;
            }
            let mut dpi = GetDpiForWindow(hwnd).max(96);
            let mut dpi_y = dpi;
            let _ = GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut dpi, &mut dpi_y);
            let w = (w * dpi as f32 / 96.).round() as i32;
            let h = (h * dpi as f32 / 96.).round() as i32;
            let work = info.rcWork;
            let bounds = info.rcMonitor;
            let (x, y) = if position.is_some()
                && x >= bounds.left
                && x < bounds.right
                && y >= bounds.top
                && y < bounds.bottom
            {
                (
                    x.clamp(work.left, (work.right - w).max(work.left)),
                    y.clamp(work.top, (work.bottom - h).max(work.top)),
                )
            } else {
                (
                    work.left + (work.right - work.left - w).max(0) / 2,
                    work.top + (work.bottom - work.top - h).max(0) / 2,
                )
            };
            round_window_corners(target);
            SetWindowPos(
                hwnd,
                HWND_TOPMOST,
                x,
                y,
                w,
                h,
                SWP_NOACTIVATE | SWP_FRAMECHANGED | SWP_SHOWWINDOW,
            );
        }
    }

    /// The screen the pointer is on, by the number GPUI knows it by.
    pub fn pointer_display() -> Option<u64> {
        let mut at = POINT { x: 0, y: 0 };
        let known = unsafe { GetCursorPos(&mut at) } != 0;
        known.then(|| unsafe { MonitorFromPoint(at, MONITOR_DEFAULTTOPRIMARY) } as u64)
    }

    /// Gives the add dialog's own window (`views::add_window`) this room for what is in it. Its
    /// frame, which Windows keeps outside of what is seen, comes on top.
    pub fn fit_window(target: WindowTarget, (w, h): (f32, f32), how: Grow) {
        let hwnd = target.hwnd();
        unsafe {
            if how != Grow::Parked && IsZoomed(hwnd) != 0 {
                return;
            }
            let mut at = POINT { x: 0, y: 0 };
            let monitor = if how == Grow::Open && GetCursorPos(&mut at) != 0 {
                MonitorFromPoint(at, MONITOR_DEFAULTTOPRIMARY)
            } else {
                MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST)
            };
            let mut info = MONITORINFO {
                cbSize: std::mem::size_of::<MONITORINFO>() as u32,
                ..Default::default()
            };
            if GetMonitorInfoW(monitor, &mut info) == 0 {
                tracing::warn!("Could not find a monitor for the add window");
                return;
            }
            let work = info.rcWork;
            if how == Grow::Open {
                // First over to its screen: on one of another scale Windows changes its size as it
                // comes there.
                let keep = SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE;
                SetWindowPos(hwnd, std::ptr::null_mut(), work.left, work.top, 0, 0, keep);
            }
            let (mut whole, mut inner) = (RECT::default(), RECT::default());
            GetWindowRect(hwnd, &mut whole);
            GetClientRect(hwnd, &mut inner);
            let (was_w, was_h) = (whole.right - whole.left, whole.bottom - whole.top);
            let scale = GetDpiForWindow(hwnd).max(96) as f32 / 96.;
            let w = (w * scale).round() as i32 + was_w - (inner.right - inner.left);
            let h = (h * scale).round() as i32 + was_h - (inner.bottom - inner.top);
            let (x, y) = match how {
                Grow::Parked => (PARK, PARK),
                Grow::Open => (
                    work.left + (work.right - work.left - w) / 2,
                    work.top + (work.bottom - work.top - h) / 2,
                ),
                Grow::Middle => (whole.left + (was_w - w) / 2, whole.top + (was_h - h) / 2),
                Grow::Foot => (whole.left + (was_w - w) / 2, whole.bottom - h),
            };
            let (x, y) = if how == Grow::Parked {
                (x, y)
            } else {
                (
                    x.min(work.right - w).max(work.left),
                    y.min(work.bottom - h).max(work.top),
                )
            };
            let show = if how == Grow::Open { SWP_SHOWWINDOW } else { 0 };
            let flags = SWP_NOZORDER | SWP_NOACTIVATE | show;
            SetWindowPos(hwnd, std::ptr::null_mut(), x, y, w, h, flags);
        }
    }

    /// Whether the main window is maximised, also while it is minimised (it comes back
    /// maximised) or hidden in the tray: for the next start.
    pub fn maximized(window: &gpui_kit::Window) -> Option<bool> {
        let hwnd = window_target(window)?.hwnd();
        let mut wp = WINDOWPLACEMENT {
            length: std::mem::size_of::<WINDOWPLACEMENT>() as u32,
            ..Default::default()
        };
        if unsafe { GetWindowPlacement(hwnd, &mut wp) } == 0 {
            return None;
        }
        let minimized = wp.showCmd == SW_SHOWMINIMIZED as u32;
        Some(
            unsafe { IsZoomed(hwnd) } != 0
                || (minimized && wp.flags & WPF_RESTORETOMAXIMIZED != 0),
        )
    }
    pub fn window_position(window: &gpui_kit::Window) -> Option<[i32; 2]> {
        let mut rect = RECT::default();
        let target = window_target(window)?;
        (unsafe { GetWindowRect(target.hwnd(), &mut rect) } != 0).then_some([rect.left, rect.top])
    }

    pub fn start_mini_move(window: &gpui_kit::Window) {
        if let Some(target) = window_target(window) {
            unsafe {
                ReleaseCapture();
                PostMessageW(
                    target.hwnd(),
                    WM_SYSCOMMAND,
                    (SC_MOVE | HTCAPTION) as usize,
                    0,
                );
            }
        }
    }

    pub fn round_window_corners(target: WindowTarget) {
        unsafe {
            let pref: i32 = DWMWCP_ROUND;
            DwmSetWindowAttribute(
                target.hwnd(),
                DWMWA_WINDOW_CORNER_PREFERENCE as u32,
                (&pref as *const i32).cast(),
                std::mem::size_of::<i32>() as u32,
            );
        }
    }

    /// Photographs our window into a PNG with PrintWindow, which works for hidden, parked and
    /// GPU-drawn windows without touching the screen. Returns the picture's size in pixels.
    pub fn capture_window(target: Option<WindowTarget>, out: &Path) -> anyhow::Result<(u32, u32)> {
        let (w, h, rgb) = grab_window(target)?;
        super::write_png(out, w, h, &rgb)?;
        Ok((w, h))
    }

    /// The window as it looks, RGB rows top to bottom, without its invisible borders.
    pub fn grab_window(target: Option<WindowTarget>) -> anyhow::Result<(u32, u32, Vec<u8>)> {
        let hwnd = target.context("the window was not found")?.hwnd();
        let mut r: RECT = unsafe { std::mem::zeroed() };
        unsafe { GetWindowRect(hwnd, &mut r) };
        let (w, h) = (r.right - r.left, r.bottom - r.top);
        if w <= 0 || h <= 0 {
            bail!("the window has no size");
        }
        let mut pixels = vec![0u8; (w * h * 4) as usize];
        let ok = unsafe {
            let screen = GetDC(std::ptr::null_mut());
            let mem = CreateCompatibleDC(screen);
            let mut info: BITMAPINFO = std::mem::zeroed();
            info.bmiHeader = BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: w,
                // Negative: rows top to bottom.
                biHeight: -h,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB,
                ..std::mem::zeroed()
            };
            let mut bits: *mut core::ffi::c_void = std::ptr::null_mut();
            let dib = CreateDIBSection(
                mem,
                &info,
                DIB_RGB_COLORS,
                &mut bits,
                std::ptr::null_mut(),
                0,
            );
            let ok = if dib.is_null() || bits.is_null() {
                false
            } else {
                let old = SelectObject(mem, dib);
                let ok = PrintWindow(hwnd, mem, PW_RENDERFULLCONTENT) != 0;
                std::ptr::copy_nonoverlapping(bits as *const u8, pixels.as_mut_ptr(), pixels.len());
                SelectObject(mem, old);
                DeleteObject(dib);
                ok
            };
            DeleteDC(mem);
            ReleaseDC(std::ptr::null_mut(), screen);
            ok
        };
        if !ok {
            bail!("PrintWindow failed");
        }
        // The window rectangle includes the invisible resize borders (left, right, bottom);
        // DWM's frame bounds are the window as it looks. Keep only those.
        let mut frame: RECT = unsafe { std::mem::zeroed() };
        let got = unsafe {
            DwmGetWindowAttribute(
                hwnd,
                DWMWA_EXTENDED_FRAME_BOUNDS as u32,
                (&mut frame as *mut RECT).cast(),
                std::mem::size_of::<RECT>() as u32,
            )
        };
        let (x0, y0, x1, y1) = if got == 0
            && frame.left >= r.left
            && frame.top >= r.top
            && frame.right <= r.right
            && frame.bottom <= r.bottom
            && frame.right > frame.left
            && frame.bottom > frame.top
        {
            (
                frame.left - r.left,
                frame.top - r.top,
                frame.right - r.left,
                frame.bottom - r.top,
            )
        } else {
            (0, 0, w, h)
        };
        // BGRA → RGB, cropped.
        let mut rgb = Vec::with_capacity(((x1 - x0) * (y1 - y0) * 3) as usize);
        for y in y0..y1 {
            let row = &pixels[(y * w * 4) as usize..((y + 1) * w * 4) as usize];
            for p in row.as_chunks::<4>().0[x0 as usize..x1 as usize].iter() {
                rgb.extend_from_slice(&[p[2], p[1], p[0]]);
            }
        }
        let (cw, ch) = ((x1 - x0) as u32, (y1 - y0) as u32);
        Ok((cw, ch, rgb))
    }

    /// Windows' «Show animations in Windows» (Accessibility → Visual effects). Read at most
    /// once a second: the window asks on every theme sync.
    pub fn animations_enabled() -> bool {
        use std::sync::Mutex;
        use std::time::{Duration, Instant};
        use windows_sys::Win32::UI::WindowsAndMessaging::{
            SPI_GETCLIENTAREAANIMATION, SystemParametersInfoW,
        };
        static LAST: Mutex<Option<(Instant, bool)>> = Mutex::new(None);
        let mut last = LAST.lock().unwrap_or_else(|e| e.into_inner());
        if let Some((at, on)) = *last
            && at.elapsed() < Duration::from_secs(1)
        {
            return on;
        }
        let mut on: i32 = 1;
        let ok = unsafe {
            SystemParametersInfoW(
                SPI_GETCLIENTAREAANIMATION,
                0,
                (&mut on as *mut i32).cast(),
                0,
            )
        } != 0;
        let on = !ok || on != 0;
        *last = Some((Instant::now(), on));
        on
    }

    /// Windows build number, e.g. 26100; 0 when it cannot be read.
    pub fn windows_build() -> u32 {
        let (k, v) = (
            wide("SOFTWARE\\Microsoft\\Windows NT\\CurrentVersion"),
            wide("CurrentBuildNumber"),
        );
        let mut buf = [0u16; 32];
        let mut len = std::mem::size_of_val(&buf) as u32;
        let status = unsafe {
            RegGetValueW(
                HKEY_LOCAL_MACHINE,
                k.as_ptr(),
                v.as_ptr(),
                RRF_RT_REG_SZ,
                std::ptr::null_mut(),
                buf.as_mut_ptr().cast(),
                &mut len,
            )
        };
        if status != 0 {
            return 0;
        }
        let n = (len as usize / 2).min(buf.len());
        String::from_utf16_lossy(&buf[..n])
            .trim_end_matches('\0')
            .trim()
            .parse()
            .unwrap_or(0)
    }

    pub fn fatal(text: &str) {
        let (t, c) = (wide(text), wide("BoltTorrent"));
        unsafe {
            MessageBoxW(
                std::ptr::null_mut(),
                t.as_ptr(),
                c.as_ptr(),
                MB_OK | MB_ICONERROR,
            );
        }
    }

    /// Lets `println!` reach the terminal this program was started from (release builds have
    /// no console of their own).
    pub fn attach_console() {
        unsafe {
            AttachConsole(ATTACH_PARENT_PROCESS);
        }
    }

    /// The tray finds the main window whatever its title is now («Show speed in title bar»).
    #[test]
    fn the_main_window_is_known_by_its_handle() {
        use windows_sys::Win32::UI::WindowsAndMessaging::{CreateWindowExW, DestroyWindow};
        let (class, title) = (wide("STATIC"), wide("[D: 1 MB/s, U: 2 MB/s] BoltTorrent"));
        // Never shown: no WS_VISIBLE, and nothing here shows it.
        let hwnd = unsafe {
            CreateWindowExW(
                0,
                class.as_ptr(),
                title.as_ptr(),
                0,
                0,
                0,
                0,
                0,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null(),
            )
        };
        assert!(!hwnd.is_null());
        let main = Kept(AtomicUsize::new(hwnd as usize));
        assert_eq!(main.get(), Some(hwnd));
        unsafe { DestroyWindow(hwnd) };
        assert_eq!(main.get(), None);
    }
}

#[cfg(target_os = "macos")]
#[path = "sys/mac.rs"]
mod imp;

#[cfg(target_os = "linux")]
#[path = "sys/linux.rs"]
mod imp;

pub use imp::*;

/// RGB rows, top to bottom, as a PNG.
pub fn write_png(out: &std::path::Path, cw: u32, ch: u32, rgb: &[u8]) -> anyhow::Result<()> {
    use anyhow::Context as _;
    if let Some(dir) = out.parent().filter(|d| !d.as_os_str().is_empty()) {
        std::fs::create_dir_all(dir)?;
    }
    let file = std::fs::File::create(out)
        .with_context(|| format!("could not write {}", out.display()))?;
    let mut enc = png::Encoder::new(std::io::BufWriter::new(file), cw, ch);
    enc.set_color(png::ColorType::Rgb);
    enc.set_depth(png::BitDepth::Eight);
    let mut writer = enc.write_header()?;
    writer.write_image_data(rgb)?;
    writer.finish()?;
    Ok(())
}

/// Later starts of BoltTorrent hand their files over to the open one (the server has it too).
pub use bolttorrent_services::launch::{LaunchServer, QUIT_WAIT, START_WAIT};
