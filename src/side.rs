//! Screen edges: a file carried to the very left or right edge of the screen and held there for a second
//! flies to my device set for that edge (Mac, another PC).
//!
//! Nothing waits at the edges in normal use. Only while the left button is held near an edge does a
//! 2-pixel strip appear right at it; Windows tells that strip when a file is dragged onto it (OLE).
//! A glow beside it grows for a second, then the files go.
use std::sync::atomic::{AtomicIsize, Ordering::Relaxed};
use std::sync::Mutex;
use std::time::Instant;
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::Com::IDataObject;
use windows::Win32::System::Ole::*;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;

pub const WM_SIDE: u32 = WM_APP + 31;
/// How long a file has to stay at the edge.
pub const HOLD: f32 = 1.0;

static TARGET: AtomicIsize = AtomicIsize::new(0);
static FILES: Mutex<Vec<String>> = Mutex::new(Vec::new());

#[implement(IDropTarget)]
struct EdgeDrop;
impl IDropTarget_Impl for EdgeDrop_Impl {
    fn DragEnter(&self, d: Ref<'_, IDataObject>, _k: windows::Win32::System::SystemServices::MODIFIERKEYS_FLAGS, _p: &POINTL, e: *mut DROPEFFECT) -> Result<()> {
        let f = d.as_ref().map(crate::desk::files).unwrap_or_default();
        let has = !f.is_empty();
        *FILES.lock().unwrap() = f;
        post(if has { 1 } else { 0 });
        unsafe { *e = if has { DROPEFFECT_COPY } else { DROPEFFECT_NONE }; }
        Ok(())
    }
    fn DragOver(&self, _k: windows::Win32::System::SystemServices::MODIFIERKEYS_FLAGS, _p: &POINTL, e: *mut DROPEFFECT) -> Result<()> {
        unsafe { *e = if FILES.lock().unwrap().is_empty() { DROPEFFECT_NONE } else { DROPEFFECT_COPY }; }
        Ok(())
    }
    fn DragLeave(&self) -> Result<()> { post(2); Ok(()) }
    fn Drop(&self, _d: Ref<'_, IDataObject>, _k: windows::Win32::System::SystemServices::MODIFIERKEYS_FLAGS, _p: &POINTL, e: *mut DROPEFFECT) -> Result<()> {
        // a copy, never a move: the file stays where it was
        unsafe { *e = if FILES.lock().unwrap().is_empty() { DROPEFFECT_NONE } else { DROPEFFECT_COPY }; }
        post(3); Ok(())
    }
}
extern "system" fn wp(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT { unsafe { DefWindowProcW(h, m, w, l) } }
fn post(k: usize) { let h = TARGET.load(Relaxed); if h != 0 { unsafe { let _ = PostMessageW(Some(HWND(h as *mut _)), WM_SIDE, WPARAM(k), LPARAM(0)); } } }
pub fn files() -> Vec<String> { FILES.lock().unwrap().clone() }

pub struct Side {
    hit: HWND, glow: HWND,
    /// the edge the strip is at now: 0 none, 1 left, 2 right
    pub at: u8,
    mon: RECT,
    /// a file is over the strip since then
    pub enter: Option<Instant>,
    pub sent: bool,
    /// where the glow is: 0..1 while holding, then the flash after sending
    flash: Option<Instant>,
    scale: f32,
}

impl Side {
    pub fn new(target: HWND, scale: f32) -> Result<Side> {
        TARGET.store(target.0 as isize, Relaxed);
        unsafe {
            let hi: HINSTANCE = windows::Win32::System::LibraryLoader::GetModuleHandleW(None)?.into();
            let wc = WNDCLASSW { lpfnWndProc: Some(wp), hInstance: hi, lpszClassName: w!("CapsuleEdge"), ..Default::default() };
            RegisterClassW(&wc);
            let hit = CreateWindowExW(WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_LAYERED, w!("CapsuleEdge"), w!(""), WS_POPUP, 0, 0, 2, 10, None, None, Some(hi), None)?;
            // nearly invisible, still there for the mouse and for Windows' drag and drop
            let _ = SetLayeredWindowAttributes(hit, COLORREF(0), 1, LWA_ALPHA);
            let glow = CreateWindowExW(WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_LAYERED | WS_EX_TRANSPARENT, w!("CapsuleEdge"), w!(""), WS_POPUP, 0, 0, 10, 10, None, None, Some(hi), None)?;
            let dt: IDropTarget = EdgeDrop.into();
            let _ = RegisterDragDrop(hit, &dt);
            Ok(Side { hit, glow, at: 0, mon: RECT::default(), enter: None, sent: false, flash: None, scale })
        }
    }

    /// Called often. `want(side)` says whether that edge has a device to go to.
    /// Returns true while something is moving (so the caller keeps ticking).
    pub fn poll(&mut self, want: &dyn Fn(u8) -> bool) -> bool {
        unsafe {
            let held = GetAsyncKeyState(VK_LBUTTON.0 as i32) < 0;
            let mut p = POINT::default(); let _ = GetCursorPos(&mut p);
            if !held {
                if self.at != 0 && self.flash.map(|t| t.elapsed().as_secs_f32() > 0.7).unwrap_or(true) { self.hide(); }
                return self.flash.is_some()
            }
            // a window being moved or resized is not a file
            let mut g = GUITHREADINFO { cbSize: std::mem::size_of::<GUITHREADINFO>() as u32, ..Default::default() };
            if GetGUIThreadInfo(0, &mut g).is_ok() && g.flags.0 & GUI_INMOVESIZE.0 != 0 { if self.at != 0 { self.hide(); } return false }
            let (x0, w) = (GetSystemMetrics(SM_XVIRTUALSCREEN), GetSystemMetrics(SM_CXVIRTUALSCREEN));
            let near = (80. * self.scale) as i32;
            let side = if p.x <= x0 + near { 1 } else if p.x >= x0 + w - 1 - near { 2 } else { 0 };
            if side != 0 && want(side) {
                if self.at != side {
                    let mut mi = MONITORINFO { cbSize: std::mem::size_of::<MONITORINFO>() as u32, ..Default::default() };
                    let _ = GetMonitorInfoW(MonitorFromPoint(p, MONITOR_DEFAULTTONEAREST), &mut mi);
                    self.mon = mi.rcMonitor;
                    let x = if side == 1 { x0 } else { x0 + w - 2 };
                    let _ = SetWindowPos(self.hit, Some(HWND_TOPMOST), x, self.mon.top, 2, self.mon.bottom - self.mon.top, SWP_NOACTIVATE | SWP_SHOWWINDOW);
                    self.at = side; self.enter = None; self.sent = false;
                }
            } else if self.at != 0 && self.enter.is_none() && side != self.at { self.hide(); }
            if self.enter.is_some() || self.flash.is_some() { self.draw(); return true }
            false
        }
    }
    /// 0 none, 1..: progress of the hold, past 1 the flash after sending.
    pub fn progress(&self) -> f32 { self.enter.map(|t| (t.elapsed().as_secs_f32() / HOLD).min(1.)).unwrap_or(0.) }
    pub fn entered(&mut self) { self.enter = Some(Instant::now()); self.sent = false; self.flash = None; self.draw(); }
    pub fn left(&mut self) { if !self.sent { self.enter = None; self.flash = None; unsafe { let _ = ShowWindow(self.glow, SW_HIDE); } } }
    pub fn done(&mut self) { self.sent = true; self.flash = Some(Instant::now()); }
    pub fn hide(&mut self) {
        unsafe { let _ = ShowWindow(self.hit, SW_HIDE); let _ = ShowWindow(self.glow, SW_HIDE); }
        self.at = 0; self.enter = None; self.sent = false; self.flash = None;
    }

    /// The glow: soft blue light along the edge, brighter as the second goes by; a white pulse when it's sent.
    fn draw(&mut self) {
        let gw = (64. * self.scale) as i32; let h = self.mon.bottom - self.mon.top;
        if h <= 0 { return }
        let (p, f) = (self.progress(), self.flash.map(|t| t.elapsed().as_secs_f32()).unwrap_or(-1.));
        let k = if f >= 0. { (1. - f / 0.7).max(0.) } else { 0.25 + 0.75 * p };
        let white = if f >= 0. { (1. - f / 0.35).max(0.) } else { 0. };
        // a column of light that fills from the middle out as the second goes by
        let fill = if f >= 0. { 1. } else { p };
        let mut px = vec![0u32; (gw * h) as usize];
        for y in 0..h {
            let dy = ((y as f32 / h as f32) - 0.5).abs() * 2.;
            let along = (1. - ((dy - fill).max(0.) * 6.).min(1.)) * (1. - dy * dy * 0.6);
            for x in 0..gw {
                let d = if self.at == 1 { x } else { gw - 1 - x } as f32 / gw as f32;
                let a = (k * along * (-d * 4.2).exp() * 0.9).clamp(0., 1.);
                let (r, g, b) = (0.39 + 0.61 * white, 0.82 + 0.18 * white, 1.0);
                let pa = (a * 255.) as u32;
                px[(y * gw + x) as usize] = (pa << 24) | (((r * a * 255.) as u32) << 16) | (((g * a * 255.) as u32) << 8) | ((b * a * 255.) as u32);
            }
        }
        unsafe {
            let dc = GetDC(None); let mdc = CreateCompatibleDC(Some(dc));
            let bi = BITMAPINFO { bmiHeader: BITMAPINFOHEADER { biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32, biWidth: gw, biHeight: -h, biPlanes: 1, biBitCount: 32, biCompression: BI_RGB.0, ..Default::default() }, ..Default::default() };
            let mut bits = std::ptr::null_mut();
            if let Ok(bmp) = CreateDIBSection(Some(mdc), &bi, DIB_RGB_COLORS, &mut bits, None, 0) {
                std::ptr::copy_nonoverlapping(px.as_ptr() as *const u8, bits as *mut u8, px.len() * 4);
                let old = SelectObject(mdc, bmp.into());
                let x = if self.at == 1 { self.mon.left } else { self.mon.right - gw };
                let (pt, sz, src) = (POINT { x, y: self.mon.top }, SIZE { cx: gw, cy: h }, POINT::default());
                let bf = BLENDFUNCTION { BlendOp: 0, BlendFlags: 0, SourceConstantAlpha: 255, AlphaFormat: 1 };
                let _ = UpdateLayeredWindow(self.glow, Some(dc), Some(&pt), Some(&sz), Some(mdc), Some(&src), COLORREF(0), Some(&bf), ULW_ALPHA);
                let _ = SetWindowPos(self.glow, Some(HWND_TOPMOST), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW);
                SelectObject(mdc, old); let _ = DeleteObject(bmp.into());
            }
            let _ = DeleteDC(mdc); ReleaseDC(None, dc);
        }
    }
}

/// Self-check (diag builds): the glow at the right edge, half way through the second, then sent.
#[cfg(feature = "diag")]
pub fn selftest(stage: &str) {
    unsafe {
        let _ = OleInitialize(None);
        let Ok(mut s) = Side::new(HWND::default(), 1.) else { return };
        let mut mi = MONITORINFO { cbSize: std::mem::size_of::<MONITORINFO>() as u32, ..Default::default() };
        let _ = GetMonitorInfoW(MonitorFromPoint(POINT { x: 10, y: 10 }, MONITOR_DEFAULTTONEAREST), &mut mi);
        s.mon = mi.rcMonitor; s.at = if stage == "left" { 1 } else { 2 };
        s.entered();
        let t = Instant::now();
        while t.elapsed().as_secs_f32() < if stage == "sent" { 1.15 } else { 0.55 } {
            if stage == "sent" && s.progress() >= 1. && !s.sent { s.done(); }
            s.draw(); std::thread::sleep(std::time::Duration::from_millis(30));
        }
        std::thread::sleep(std::time::Duration::from_secs(3));
    }
}
