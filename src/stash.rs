//! Container: shake files while dragging them and a glass box opens under the pointer.
//! Drop them in, take them out later; taking out moves the files, like cut and paste.
use crate::bus::*;
use crate::gfx::*;
use crate::icons;
use std::collections::HashMap;
use std::sync::atomic::{AtomicIsize, Ordering::Relaxed};
use std::time::{Duration, Instant};
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Direct2D::ID2D1Bitmap1;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::Com::*;
use windows::Win32::System::DataExchange::RegisterClipboardFormatW;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Memory::*;
use windows::Win32::System::Ole::*;
use windows::Win32::UI::HiDpi::*;
use windows::Win32::UI::Shell::Common::ITEMIDLIST;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;

pub const WM_SHAKE: u32 = WM_APP + 7;
pub const WM_BTNUP: u32 = WM_APP + 8;
// window size in DIPs: the card plus room for its shadow
const M: f32 = 22.;
/// How often the box looks at what is behind it.
const BACK: Duration = Duration::from_millis(1500);
const CW: f32 = 264.;
const CH: f32 = 290.;
const WW: f32 = CW + 2. * M;
const WH: f32 = CH + 2. * M;
const T1: Col = white(0.96);
const T2: Col = white(0.62);
const T3: Col = white(0.42);
const BLUE: Col = rgb(0x64D2FF);

fn sm(a: f32, b: f32, x: f32) -> f32 { let t = ((x - a) / (b - a)).clamp(0., 1.); t * t * (3. - 2. * t) }
fn mix(a: f32, b: f32, t: f32) -> f32 { a + (b - a) * t }

#[derive(Clone, Copy, PartialEq, Debug)]
enum Hit { None, Tile(usize), All, Close, Grid, Dev(usize) }

pub enum Do { Nothing, Open(String), Drag(Vec<String>), Menu(Vec<String>, i32, i32), Move, Changed, Send(String, String, Vec<String>) }

pub struct Stash {
    pub hwnd: HWND, g: Option<Gfx>, s: f32, pub items: Vec<String>, icons: HashMap<String, Option<ID2D1Bitmap1>>,
    /// my devices nearby to send to: key, name, phone
    pub devs: Vec<(String, String, bool)>,
    pub shown: bool, show: (f32, f32), sh2: (f32, f32), pulse: (f32, f32), last_n: usize, fill: f32, pub pos: (i32, i32), pub over: bool, m: (f32, f32), inside: bool, down: Option<(Hit, (f32, f32))>, pub sel: Vec<String>, anchor: usize, band: Option<((f32, f32), Vec<String>)>,
    scroll: f32, anim: HashMap<u64, f32>, back_at: Instant, back_sum: u64, back_new: bool, pub hide_at: Option<Instant>, pub out: bool, pub self_drop: bool, pub theme: usize, pub tint: f32, pub plain: bool, t: f32,
}

impl Stash {
    pub fn new(items: Vec<String>, pos: Option<(i32, i32)>) -> Stash {
        unsafe {
            let hi: HINSTANCE = GetModuleHandleW(None).unwrap_or_default().into();
            let wc = WNDCLASSW { style: CS_DBLCLKS, hInstance: hi, lpszClassName: w!("OstrovStash"), lpfnWndProc: Some(crate::stash_proc), hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(), ..Default::default() };
            RegisterClassW(&wc);
            let hwnd = CreateWindowExW(WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_NOREDIRECTIONBITMAP, w!("OstrovStash"), w!("Контейнер"), WS_POPUP, 0, 0, 10, 10, None, None, Some(hi), None).unwrap_or_default();
            let _ = SetWindowDisplayAffinity(hwnd, WDA_EXCLUDEFROMCAPTURE);
            Stash { hwnd, g: None, s: 1., items, icons: HashMap::new(), devs: vec![], shown: false, show: (0., 0.), sh2: (0., 0.), pulse: (0., 0.), last_n: 0, fill: 0., pos: pos.unwrap_or((-1, -1)), over: false, m: (0., 0.), inside: false, down: None, sel: vec![], anchor: 0, band: None,
                scroll: 0., anim: HashMap::new(), back_at: Instant::now(), back_sum: 0, back_new: false, hide_at: None, out: false, self_drop: false, theme: 0, tint: 0.5, plain: false, t: 0. }
        }
    }
    /// Shown, or still on screen while it closes (the window goes away only at the very end).
    pub fn animating(&self) -> bool { self.shown || unsafe { IsWindowVisible(self.hwnd).as_bool() } }
    /// The picture behind it is old: time to look again.
    pub fn stale(&self) -> bool { self.shown && !self.plain && self.back_at.elapsed() > BACK }
    /// Looks behind the box again; true when that changed and the box must be redrawn.
    pub fn look(&mut self) -> bool { self.back_new = false; self.backdrop(); std::mem::take(&mut self.back_new) }
    /// Self-check: renders the box off screen.
    pub fn demo(&mut self, s: f32, bg: Option<&(u32, u32, Vec<u8>)>) -> Option<(u32, u32, Vec<u8>)> {
        let (w, h) = ((WW * s) as u32, (WH * s) as u32);
        self.g = Gfx::new(None, w, h, s).ok(); self.s = s;
        if let (Some(g), Some(b)) = (self.g.as_mut(), bg) { if g.set_backdrop_pixels(b.0, b.1, &b.2).is_ok() { g.blur(); } }
        self.shown = true; self.show = (1., 0.); self.sh2 = (1., 0.); self.pulse = (0., 0.); self.fill = if self.items.is_empty() { 0. } else { 1. }; self.last_n = self.items.len(); self.plain = true; self.anim.clear();
        for _ in 0..30 { self.frame(0.03, None); }
        self.g.as_ref().and_then(|g| g.readback().ok()).map(|p| (w, h, p))
    }
    /// Opens the box so that the pointer is over it.
    pub fn show_at(&mut self, p: POINT) {
        let s = scale_at(p);
        let (w, h) = ((WW * s).round() as i32, (WH * s).round() as i32);
        let wa = work_area(p);
        let x = (p.x - w / 2).clamp(wa.left, (wa.right - w).max(wa.left));
        let y = (p.y - h / 2).clamp(wa.top, (wa.bottom - h).max(wa.top));
        self.place(x, y, s);
    }
    /// Brings back a box that still holds files, where it was.
    pub fn restore(&mut self) {
        if self.items.is_empty() { return }
        let p = if self.pos.0 == -1 { let mut c = POINT::default(); unsafe { let _ = GetCursorPos(&mut c); } c } else { POINT { x: self.pos.0 + 10, y: self.pos.1 + 10 } };
        let s = scale_at(p);
        let wa = work_area(p);
        let (w, h) = ((WW * s).round() as i32, (WH * s).round() as i32);
        let (x, y) = if self.pos.0 == -1 { (wa.right - w - 20, wa.bottom - h - 20) } else { (self.pos.0.clamp(wa.left, wa.right - w), self.pos.1.clamp(wa.top, wa.bottom - h)) };
        self.place(x, y, s);
    }
    fn place(&mut self, x: i32, y: i32, s: f32) {
        let (w, h) = ((WW * s).round() as i32, (WH * s).round() as i32);
        unsafe {
            let _ = SetWindowPos(self.hwnd, Some(HWND_TOPMOST), x, y, w, h, SWP_NOACTIVATE);
            if self.g.is_none() || (self.s - s).abs() > 0.01 { self.g = None; self.icons.clear(); self.g = Gfx::new(Some(self.hwnd), w as u32, h as u32, s).ok(); self.s = s; }
        }
        self.pos = (x, y);
        self.backdrop();
        if !self.shown { self.show = (0., 0.); self.sh2 = (0., 0.); }
        self.shown = true; self.hide_at = None;
        unsafe { let _ = ShowWindow(self.hwnd, SW_SHOWNOACTIVATE); }
    }
    pub fn hide(&mut self) { self.shown = false; self.over = false; self.down = None; }
    pub fn moved(&mut self) { let mut rc = RECT::default(); unsafe { let _ = GetWindowRect(self.hwnd, &mut rc); } self.pos = (rc.left, rc.top); self.backdrop(); }
    /// What is behind the box, blurred. Taken again now and then: the box itself is not in screen captures.
    pub fn backdrop(&mut self) {
        self.back_at = Instant::now();
        let Some(g) = self.g.as_mut() else { return };
        if self.plain { g.backdrop = None; return }
        let (w, h) = (g.w as i32, g.h as i32);
        unsafe {
            let sdc = GetDC(None);
            let mdc = CreateCompatibleDC(Some(sdc));
            let bi = BITMAPINFO { bmiHeader: BITMAPINFOHEADER { biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32, biWidth: w, biHeight: -h, biPlanes: 1, biBitCount: 32, biCompression: BI_RGB.0, ..Default::default() }, ..Default::default() };
            let mut bits = std::ptr::null_mut();
            if let Ok(bmp) = CreateDIBSection(Some(mdc), &bi, DIB_RGB_COLORS, &mut bits, None, 0) {
                let old = SelectObject(mdc, bmp.into());
                let _ = BitBlt(mdc, 0, 0, w, h, Some(sdc), self.pos.0, self.pos.1, SRCCOPY | CAPTUREBLT);
                let mut px = std::slice::from_raw_parts(bits as *const u8, (w * h * 4) as usize).to_vec();
                for a in px.iter_mut().skip(3).step_by(4) { *a = 255; }
                // the same picture as last time needs no new blur
                let sum = px.chunks_exact(8).fold(0xcbf29ce484222325u64, |k, c| (k ^ u64::from_le_bytes(c.try_into().unwrap())).wrapping_mul(0x100000001b3)) ^ ((w as u64) << 32 | h as u64);
                if (sum != self.back_sum || g.backdrop.is_none()) && g.set_backdrop_pixels(w as u32, h as u32, &px).is_ok() { g.blur(); self.back_sum = sum; self.back_new = true; }
                SelectObject(mdc, old);
                let _ = DeleteObject(bmp.into());
            }
            let _ = DeleteDC(mdc);
            ReleaseDC(None, sdc);
        }
    }
    pub fn icon(&mut self, p: &str, px: &(u32, u32, Vec<u8>)) {
        if !self.icons.contains_key(p) { return }
        let b = self.g.as_ref().and_then(|g| g.bitmap(px.0, px.1, &px.2));
        self.icons.insert(p.to_string(), b);
    }
    pub fn add(&mut self, f: Vec<String>) { for p in f { if !self.items.iter().any(|x| x.eq_ignore_ascii_case(&p)) { self.items.push(p); } } }
    pub fn remove(&mut self, f: &[String]) { self.items.retain(|x| !f.contains(x)); self.sel.retain(|x| !f.contains(x)); if self.items.is_empty() { self.hide(); } }

    // ---------- layout ----------
    fn card(&self) -> R {
        let full = r(M, M, CW, CH);
        let small = r(M + 14., M + (CH - 156.) / 2., CW - 28., 156.);
        let base = small.lerp(full, self.fill);
        let c = (base.cx(), base.cy());
        // width and height settle at their own pace, and a drop of files makes it quiver: liquid, not a box
        let (ow, oh) = (self.show.0.clamp(0., 1.12), self.sh2.0.clamp(0., 1.12));
        let p = self.pulse.0;
        let (w, h) = (mix(40., base.w, ow) * (1. + p * 0.55), mix(40., base.h, oh) * (1. - p * 0.35));
        r(c.0 - w / 2., c.1 - h / 2., w, h)
    }
    /// The row of my devices takes room above the button when there are any.
    fn dev_h(&self) -> f32 { if self.devs.is_empty() { 0. } else { 60. } }
    fn grid(&self) -> R { let c = r(M, M, CW, CH); r(c.x + 10., c.y + 48., c.w - 20., c.h - 48. - 52. - self.dev_h()) }
    fn dev_btn(&self, i: usize) -> R {
        let c = r(M, M, CW, CH); let n = self.devs.len().min(3) as f32;
        let w = (c.w - 24. - 8. * (n - 1.)) / n;
        r(c.x + 12. + i as f32 * (w + 8.), c.bottom() - 46. - 42., w, 34.)
    }
    fn tile(&self, i: usize) -> R { let g = self.grid(); let cw = g.w / 3.; r(g.x + cw * (i % 3) as f32, g.y + 92. * (i / 3) as f32 - self.scroll, cw, 90.) }
    fn all_btn(&self) -> R { let c = r(M, M, CW, CH); r(c.x + 12., c.bottom() - 46., c.w - 24., 34.) }
    fn close_btn(&self) -> R { let c = r(M, M, CW, CH); r(c.right() - 40., c.y + 10., 28., 28.) }
    fn hit(&self, m: (f32, f32)) -> Hit {
        if self.items.is_empty() { return Hit::None }
        if self.close_btn().has(m) { return Hit::Close }
        if self.all_btn().has(m) { return Hit::All }
        for i in 0..self.devs.len().min(3) { if self.dev_btn(i).has(m) { return Hit::Dev(i) } }
        if self.grid().has(m) { for i in 0..self.items.len() { if self.tile(i).inset(3.).has(m) { return Hit::Tile(i) } } return Hit::Grid }
        Hit::None
    }

    // ---------- input (DIPs inside the window) ----------
    fn is_sel(&self, i: usize) -> bool { self.sel.contains(&self.items[i]) }
    /// What a drag takes: the selection when the grabbed file is part of it.
    fn picked(&self) -> Vec<String> { self.items.iter().filter(|x| self.sel.contains(x)).cloned().collect() }
    pub fn mouse(&mut self, x: i32, y: i32) -> Do {
        self.m = (x as f32 / self.s, y as f32 / self.s); self.inside = true;
        if let Some((a, base)) = self.band.clone() {
            // rubber band: everything it touches is selected
            let (x0, y0, x1, y1) = (a.0.min(self.m.0), a.1.min(self.m.1), a.0.max(self.m.0), a.1.max(self.m.1));
            let mut v = base;
            for i in 0..self.items.len() { let t = self.tile(i).inset(3.); if t.x < x1 && t.right() > x0 && t.y < y1 && t.bottom() > y0 && !v.contains(&self.items[i]) { v.push(self.items[i].clone()); } }
            self.sel = v;
            return Do::Changed
        }
        if let Some((h, p)) = self.down {
            if (self.m.0 - p.0).abs() + (self.m.1 - p.1).abs() > 7. {
                self.down = None;
                return match h {
                    Hit::Tile(i) => { if !self.is_sel(i) { self.sel = vec![self.items[i].clone()]; self.anchor = i; } Do::Drag(self.picked()) }
                    Hit::All => Do::Drag(if !self.sel.is_empty() && self.sel.len() < self.items.len() { self.picked() } else { self.items.clone() }),
                    _ => Do::Nothing,
                };
            }
        }
        Do::Changed
    }
    pub fn leave(&mut self) { self.inside = false; }
    pub fn press(&mut self, x: i32, y: i32, ctrl: bool) -> Do {
        self.m = (x as f32 / self.s, y as f32 / self.s);
        let h = self.hit(self.m);
        match h {
            Hit::None => return Do::Move,
            Hit::Grid => { self.band = Some((self.m, if ctrl { self.sel.clone() } else { vec![] })); if !ctrl { self.sel.clear(); } return Do::Changed }
            _ => {}
        }
        self.down = Some((h, self.m)); Do::Changed
    }
    pub fn release(&mut self, x: i32, y: i32, ctrl: bool, shift: bool) -> Do {
        self.m = (x as f32 / self.s, y as f32 / self.s);
        if self.band.take().is_some() { return Do::Changed }
        let Some((h, _)) = self.down.take() else { return Do::Changed };
        if self.hit(self.m) != h { return Do::Changed }
        match h {
            Hit::Tile(i) => {
                let p = self.items[i].clone();
                if ctrl { if self.is_sel(i) { self.sel.retain(|x| *x != p); } else { self.sel.push(p); } self.anchor = i; }
                else if shift { let (a, b) = (self.anchor.min(i), self.anchor.max(i).min(self.items.len() - 1)); self.sel = self.items[a..=b].to_vec(); }
                else { self.sel = vec![p]; self.anchor = i; }
                Do::Changed
            }
            Hit::Close => { self.items.clear(); self.sel.clear(); self.hide(); Do::Changed }
            // the chosen files, or all of them, to that device
            Hit::Dev(i) => {
                let v = if !self.sel.is_empty() && self.sel.len() < self.items.len() { self.picked() } else { self.items.clone() };
                let (k, n, _) = self.devs[i].clone();
                Do::Send(k, n, v)
            }
            _ => Do::Changed,
        }
    }
    pub fn dblclick(&mut self, x: i32, y: i32) -> Do {
        self.m = (x as f32 / self.s, y as f32 / self.s); self.down = None;
        match self.hit(self.m) { Hit::Tile(i) => Do::Open(self.items[i].clone()), Hit::None => Do::Move, _ => Do::Changed }
    }
    pub fn rclick(&mut self, x: i32, y: i32) -> Do {
        self.m = (x as f32 / self.s, y as f32 / self.s);
        match self.hit(self.m) {
            Hit::Tile(i) => {
                if !self.is_sel(i) { self.sel = vec![self.items[i].clone()]; self.anchor = i; }
                let mut p = POINT { x, y }; unsafe { let _ = ClientToScreen(self.hwnd, &mut p); }
                Do::Menu(self.picked(), p.x, p.y)
            }
            _ => Do::Nothing,
        }
    }
    pub fn wheel(&mut self, d: f32) { let rows = (self.items.len() + 2) / 3; let max = (rows as f32 * 92. - self.grid().h).max(0.); self.scroll = (self.scroll - d * 46.).clamp(0., max); }

    fn ease(&mut self, k: u64, to: f32, sp: f32, dt: f32) -> f32 {
        let e = self.anim.entry(k).or_insert(to);
        *e += (to - *e) * (1. - (-dt * sp).exp());
        if (*e - to).abs() < 0.004 { *e = to; }
        *e
    }

    /// Draws a frame; returns true while something still moves.
    pub fn frame(&mut self, dt: f32, desk: Option<&std::sync::mpsc::Sender<crate::desk::Cmd>>) -> bool {
        let dt = dt.clamp(0.0005, 0.034); self.t += dt;
        // spring for appearing / leaving
        let to = if self.shown { 1. } else { 0. };
        let n = (dt / 0.004).ceil().max(1.) as i32; let hs = dt / n as f32;
        if self.items.len() != self.last_n { self.pulse.1 += if self.items.len() > self.last_n { 1.6 } else { -1.1 }; self.last_n = self.items.len(); }
        let spring = |v: &mut (f32, f32), to: f32, resp: f32, z: f32| { let w0 = std::f32::consts::TAU / resp; for _ in 0..n { let a = w0 * w0 * (to - v.0) - 2. * z * w0 * v.1; v.1 += a * hs; v.0 += v.1 * hs; } (v.0 - to).abs() > 0.002 || v.1.abs() > 0.02 };
        let mut busy = spring(&mut self.show, to, if self.shown { 0.30 } else { 0.20 }, if self.shown { 0.62 } else { 1. });
        busy |= spring(&mut self.sh2, to, if self.shown { 0.38 } else { 0.24 }, if self.shown { 0.55 } else { 1. });
        busy |= spring(&mut self.pulse, 0., 0.32, 0.38);
        let ft = if self.items.is_empty() { 0. } else { 1. };
        self.fill += (ft - self.fill) * (1. - (-dt * 16.).exp()); if (self.fill - ft).abs() < 0.003 { self.fill = ft; } else { busy = true; }
        if !self.shown && !busy { self.show = (0., 0.); unsafe { let _ = ShowWindow(self.hwnd, SW_HIDE); } #[cfg(feature = "diag")] crate::diag("stash hidden"); return false }
        if self.shown && !self.plain && self.back_at.elapsed() > BACK && self.down.is_none() { self.backdrop(); }
        // icons come from the same workers as the island's
        for p in self.items.clone() { if !self.icons.contains_key(&p) { self.icons.insert(p.clone(), None); if let Some(d) = desk { let _ = d.send(crate::desk::Cmd::Icon(p, (40. * self.s).ceil() as i32)); } } }
        let rc = self.card(); let o = self.show.0.clamp(0., 1.);
        let over = self.ease(1, if self.over { 1. } else { 0. }, 16., dt);
        let light = self.ease(2, if self.inside { 1. } else { 0. }, 9., dt);
        busy |= (over - if self.over { 1. } else { 0. }).abs() > 0.004;
        let items = self.items.clone();
        let mut hov = [0f32; 64];
        let hit = if self.inside { self.hit(self.m) } else { Hit::None };
        for i in 0..items.len().min(64) { hov[i] = self.ease(100 + i as u64, if hit == Hit::Tile(i) { 1. } else { 0. }, 16., dt); }
        let hall = self.ease(3, if hit == Hit::All { 1. } else { 0. }, 16., dt);
        let hcl = self.ease(4, if hit == Hit::Close { 1. } else { 0. }, 16., dt);
        let mut hdev = [0f32; 3];
        for i in 0..3 { hdev[i] = self.ease(20 + i as u64, if hit == Hit::Dev(i) { 1. } else { 0. }, 16., dt); }
        let devs = self.devs.clone(); let dbtn: Vec<R> = (0..devs.len().min(3)).map(|i| self.dev_btn(i)).collect(); let dh = self.dev_h();
        let Some(g) = self.g.as_mut() else { return busy };
        let s = g.s;
        let has = g.backdrop.is_some();
        let dn = self.tint.clamp(0., 1.);
        let two = |a: f32, b: f32, c: f32| if dn < 0.5 { mix(a, b, dn * 2.) } else { mix(b, c, dn * 2. - 1.) };
        let th = &crate::themes::ALL[self.theme]; g.pal = th.pal; g.fonts_now = th.fonts; g.round = th.round;
        let solid = th.bg.filter(|_| !th.glassy()); let pearl = th.pal.light && solid.is_none();
        let tc = solid.map(|v| rgb(v)).unwrap_or(if pearl { Col(0.955, 0.95, 0.985, 1.) } else { Col(0.035, 0.038, 0.05, 1.) });
        let has = has && solid.is_none();
        let rad = (rc.h / 2.).min(th.rad.min(26.)).min(rc.w / 2.);
        let gl = Glass {
            dens: [two(0.14, 1., 1.), two(0.64, 0.78, 0.9), if has || solid.is_some() || pearl { 1. } else { two(0.60, 0.88, 1.) }, 0.],
            win: [g.w as f32, g.h as f32, s, 0.],
            r0: [rc.cx() * s, rc.cy() * s, rc.w / 2. * s, rc.h / 2. * s],
            r1: [rad * s, 0., 0., 0.],
            tint: [tc.0, tc.1, tc.2, if solid.is_some() { 1. } else if pearl { if has { two(0.80, 0.88, 0.98) } else { 0.98 } } else if has { two(0., 0.54, 0.97) } else { 0.82 }],
            accent: [0.39, 0.82, 1., 0.22 * over],
            p: [1., 34. * s, self.m.0 * s, self.m.1 * s],
            q: [if self.theme == 0 { light } else { 0. }, 10. * s, 1., if has { 1. } else { 0. }],
            quad: [0., 0., g.w as f32, g.h as f32],
            ..Default::default()
        };
        g.begin(&gl);
        if solid.is_some() { let o = outline(rc, rad); g.poly(&o, tc, None); if !th.pal.light { g.poly_line(&outline(rc.inset(0.5), rad), white(0.14), 1.); } }
        let a = sm(0.45, 1., o);
        g.op = a;
        g.clip(rc);
        if items.is_empty() {
            let c = rc;
            g.rline(c.inset(9.), 18., mix_c(g.map(white(0.16)), g.map(BLUE.a(0.9)), over), 1.5);
            g.icon(icons::PACKAGE, c.cx(), c.y + 50., 28., mix_c(g.map(T2), g.map(BLUE), over), 1.8, false);
            g.text(if self.over { "Отпускай" } else { "Бросай сюда" }, r(c.x, c.y + 74., c.w, 22.), F::Semi, 15., T1, Al::C);
            g.text("заберёшь, когда понадобятся", r(c.x + 10., c.y + 98., c.w - 20., 18.), F::Reg, 11.5, T2, Al::C);
        } else {
            let c = r(M, M, CW, CH);
            g.icon(icons::PACKAGE, c.x + 26., c.y + 24., 17., BLUE, 1.9, false);
            g.text("Контейнер", r(c.x + 42., c.y + 10., 120., 28.), F::Semi, 14., T1, Al::L);
            let tw = g.width("Контейнер", F::Semi, 14.);
            g.text(&items.len().to_string(), r(c.x + 50. + tw, c.y + 10., 40., 28.), F::Med, 13., T3, Al::L);
            let x = self_close(c);
            g.circle(x.cx(), x.cy(), 13., mix_c(g.map(white(0.10)), g.map(rgb(0xFF453A)), hcl));
            g.icon(icons::X, x.cx(), x.cy(), 13., T1, 2., false);
            let gr = r(c.x + 10., c.y + 48., c.w - 20., c.h - 48. - 52. - dh);
            g.clip(gr);
            let cw = gr.w / 3.;
            for (i, p) in items.iter().enumerate() {
                let t = r(gr.x + cw * (i % 3) as f32, gr.y + 92. * (i / 3) as f32 - self.scroll, cw, 90.);
                if t.bottom() < gr.y || t.y > gr.bottom() { continue }
                let h = hov[i.min(63)];
                let on = self.sel.contains(p);
                if on { g.rrect(t.inset(3.), 14., BLUE.a(0.20 + 0.06 * h)); g.rline(t.inset(3.), 14., BLUE.a(0.75), 1.3); } else { g.rrect(t.inset(3.), 14., white(0.09 * h)); }
                let k = 40. * (1. + 0.06 * h);
                let cy = t.y + 30.;
                match self.icons.get(p).cloned().flatten() {
                    Some(b) => g.image(&b, r(t.cx() - k / 2., cy - k / 2., k, k), 0., false, 1.),
                    None => { g.rrect(r(t.cx() - k / 2., cy - k / 2., k, k), 11., white(0.08)); g.icon(icons::FILE_TEXT, t.cx(), cy, 18., T2, 1.7, false); }
                }
                let n = p.trim_end_matches('\\').rsplit('\\').next().unwrap_or(p);
                g.text2(n, r(t.x + 5., t.y + 54., t.w - 10., 30.), F::Reg, 11., T1, Al::C, true);
            }
            if let Some((a0, _)) = &self.band { let (x0, y0) = (a0.0.min(self.m.0), a0.1.min(self.m.1)); let bx = r(x0, y0, (a0.0 - self.m.0).abs(), (a0.1 - self.m.1).abs()); g.rrect(bx, 6., BLUE.a(0.14)); g.rline(bx, 6., BLUE.a(0.7), 1.); }
            g.unclip();
            // send to one of my devices: a button each
            let ns0 = items.iter().filter(|x| self.sel.contains(x)).count();
            for (i, (_, name, phone)) in devs.iter().take(3).enumerate() {
                let b = dbtn[i]; let h = hdev[i];
                g.rrect(b, 17., BLUE.a(0.22 + 0.4 * h));
                let ic = if *phone { icons::SMARTPHONE } else { icons::LAPTOP };
                let short: String = name.split(" · ").next().unwrap_or(name).chars().take(18).collect();
                let lw = g.width(&short, F::Med, 12.).min(b.w - 34.);
                g.icon(ic, b.cx() - lw / 2. - 9., b.cy(), 14., T1, 1.8, false);
                g.text(&short, r(b.cx() - lw / 2. + 3., b.y, lw + 6., b.h), F::Med, 12., T1, Al::L);
            }
            if !devs.is_empty() { let t = if ns0 > 0 && ns0 < items.len() { format!("Отправить выбранные ({ns0}) на:") } else { "Отправить на:".to_string() }; g.text(&t, r(c.x + 14., dbtn[0].y - 18., c.w - 28., 15.), F::Reg, 11., T2, Al::L); }
            let b = r(c.x + 12., c.bottom() - 46., c.w - 24., 34.);
            g.rrect(b, 17., mix_c(g.map(white(0.10)), g.map(BLUE.a(0.45)), hall));
            let ns = items.iter().filter(|x| self.sel.contains(x)).count();
            let lbl = if items.len() == 1 { "Тяни, куда нужно".to_string() } else if ns > 0 && ns < items.len() { format!("Взять выбранные · {ns}") } else { format!("Взять все · {}", items.len()) };
            let lw = g.width(&lbl, F::Med, 12.5);
            g.icon(icons::GRIP_VERTICAL, b.cx() - lw / 2. - 10., b.cy(), 14., T1, 1.8, false);
            g.text(&lbl, r(b.cx() - lw / 2. + 4., b.y, lw + 8., b.h), F::Med, 12.5, T1, Al::L);
            if over > 0.01 { g.op = a * over; g.rline(c.inset(2.), 24., BLUE.a(0.9), 1.8); }
        }
        g.unclip();
        g.op = 1.;
        let _ = g.end();
        busy || self.down.is_some() || self.band.is_some()
    }
}
fn self_close(c: R) -> R { r(c.right() - 40., c.y + 10., 28., 28.) }
fn mix_c(a: Col, b: Col, t: f32) -> Col { Col(mix(a.0, b.0, t), mix(a.1, b.1, t), mix(a.2, b.2, t), mix(a.3, b.3, t)) }

fn scale_at(p: POINT) -> f32 {
    unsafe {
        let mon = MonitorFromPoint(p, MONITOR_DEFAULTTONEAREST);
        let (mut dx, mut dy) = (96, 96);
        let _ = GetDpiForMonitor(mon, MDT_EFFECTIVE_DPI, &mut dx, &mut dy);
        dx as f32 / 96.
    }
}
fn work_area(p: POINT) -> RECT {
    unsafe {
        let mon = MonitorFromPoint(p, MONITOR_DEFAULTTONEAREST);
        let mut mi = MONITORINFO { cbSize: std::mem::size_of::<MONITORINFO>() as u32, ..Default::default() };
        let _ = GetMonitorInfoW(mon, &mut mi);
        mi.rcWork
    }
}

#[implement(IDropSource)]
struct Src { last: std::cell::Cell<u32>, dropped: std::rc::Rc<std::cell::Cell<bool>> }
impl IDropSource_Impl for Src_Impl {
    fn QueryContinueDrag(&self, esc: BOOL, keys: windows::Win32::System::SystemServices::MODIFIERKEYS_FLAGS) -> HRESULT {
        if esc.as_bool() { return DRAGDROP_S_CANCEL }
        if keys.0 & 1 == 0 { self.dropped.set(self.last.get() != 0); return DRAGDROP_S_DROP }
        S_OK
    }
    fn GiveFeedback(&self, e: DROPEFFECT) -> HRESULT { self.last.set(e.0); DRAGDROP_S_USEDEFAULTCURSORS }
}
/// Drags files out; the files are offered as "move", so Explorer moves them like cut and paste.
/// Returns true when they landed somewhere that took them.
pub fn drag_out(hwnd: HWND, paths: &[String]) -> bool {
    let dropped = std::rc::Rc::new(std::cell::Cell::new(false));
    let src: IDropSource = Src { last: Default::default(), dropped: dropped.clone() }.into();
    let r = data(paths).and_then(|d| unsafe { SHDoDragDrop(Some(hwnd), &d, &src, DROPEFFECT_COPY | DROPEFFECT_MOVE) });
    if r.is_err() { return false }
    #[cfg(feature = "diag")] crate::diag(&format!("drag_out {:?}", r));
    let _ = r;
    drop(src);
    dropped.get()
}
/// Drag data for files that may sit in different folders, marked "move".
pub fn data(paths: &[String]) -> Result<IDataObject> {
    unsafe {
        let pidls: Vec<*mut ITEMIDLIST> = paths.iter().map(|p| { let w = wide(p); ILCreateFromPathW(PCWSTR(w.as_ptr())) }).filter(|p| !p.is_null()).collect();
        if pidls.is_empty() { return Err(Error::empty()) }
        let consts: Vec<*const ITEMIDLIST> = pidls.iter().map(|p| *p as *const _).collect();
        // a list of shell items gives full drag data (file paths, shell ids); SHCreateDataObject with full ids comes out empty
        let d = SHCreateShellItemArrayFromIDLists(&consts).and_then(|a: IShellItemArray| a.BindToHandler::<_, IDataObject>(None, &BHID_DataObject))
            .or_else(|_| -> Result<IDataObject> {
                // files from one folder: ask that folder, the way Explorer itself does
                let mut kids = vec![]; let mut folder: Option<IShellFolder> = None;
                for p in &consts { let mut last = std::ptr::null_mut(); let f: IShellFolder = SHBindToParent(*p, Some(&mut last))?; kids.push(last as *const ITEMIDLIST); folder = Some(f); }
                let par = |p: &String| p.rsplit_once('\\').map(|x| x.0.to_lowercase());
                if paths.iter().any(|p| par(p) != par(&paths[0])) { return Err(Error::empty()) }
                folder.ok_or(Error::empty())?.GetUIObjectOf(HWND::default(), &kids, None)
            });
        for p in pidls { ILFree(Some(p)); }
        let d = d?;
        let cf = RegisterClipboardFormatW(w!("Preferred DropEffect"));
        if let Ok(hg) = GlobalAlloc(GMEM_MOVEABLE, 4) {
            let p = GlobalLock(hg) as *mut u32; if !p.is_null() { *p = DROPEFFECT_MOVE.0; let _ = GlobalUnlock(hg); }
            let f = FORMATETC { cfFormat: cf as u16, ptd: std::ptr::null_mut(), dwAspect: DVASPECT_CONTENT.0, lindex: -1, tymed: TYMED_HGLOBAL.0 as u32 };
            let m = STGMEDIUM { tymed: TYMED_HGLOBAL.0 as u32, u: STGMEDIUM_0 { hGlobal: hg }, pUnkForRelease: std::mem::ManuallyDrop::new(None) };
            let _ = d.SetData(&f, &m, true);
        }
        Ok(d)
    }
}

// ---------------------------------------------------------------- shake
static TARGET: AtomicIsize = AtomicIsize::new(0);
static TURN: AtomicIsize = AtomicIsize::new(30);
/// The strip at the top of the screen that calls the island (left, right), and whether the pointer is in it.
static ZONE: [std::sync::atomic::AtomicI32; 2] = [const { std::sync::atomic::AtomicI32::new(0) }; 2];
static IN_ZONE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
pub fn edge_zone(l: i32, r: i32) { ZONE[0].store(l, Relaxed); ZONE[1].store(r, Relaxed); }
struct Sh { down: bool, last: i32, dir: i32, ext: i32, turns: Vec<Instant>, fired: bool, at: POINT }
static mut SH: Sh = Sh { down: false, last: 0, dir: 0, ext: 0, turns: vec![], fired: false, at: POINT { x: 0, y: 0 } };
pub static mut PRESS: POINT = POINT { x: 0, y: 0 };
/// Set when a shake turned out empty-handed: the next shake in the same press counts again.
pub static REARM: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

extern "system" fn ll(code: i32, w: WPARAM, l: LPARAM) -> LRESULT {
    unsafe {
        if code >= 0 {
            let m = &*(l.0 as *const MSLLHOOKSTRUCT);
            let st = &mut *std::ptr::addr_of_mut!(SH);
            let post = |msg: u32, p: POINT| { let h = TARGET.load(Relaxed); if h != 0 { let _ = PostMessageW(Some(HWND(h as *mut _)), msg, WPARAM(p.x as u32 as usize), LPARAM(p.y as isize)); } };
            if w.0 as u32 == WM_MOUSEMOVE {
                // one message as the pointer comes to the top edge, not one per move
                let at = m.pt.y <= 2 && m.pt.x > ZONE[0].load(Relaxed) && m.pt.x < ZONE[1].load(Relaxed);
                if IN_ZONE.swap(at, Relaxed) != at && at { post(WM_WAKE, m.pt); }
            }
            match w.0 as u32 {
                WM_LBUTTONDOWN => { st.down = true; st.fired = false; st.turns.clear(); st.dir = 0; st.last = m.pt.x; st.ext = m.pt.x; st.at = m.pt; PRESS = m.pt; }
                WM_LBUTTONUP => { if st.down { post(WM_BTNUP, m.pt); } st.down = false; }
                WM_MOUSEMOVE if st.down && st.fired && REARM.swap(false, Relaxed) => { st.fired = false; st.turns.clear(); st.dir = 0; st.last = m.pt.x; st.ext = m.pt.x; }
                WM_MOUSEMOVE if st.down && !st.fired => {
                    let dx = m.pt.x - st.last;
                    if dx.abs() >= 2 {
                        let d = dx.signum();
                        if d != st.dir {
                            // a turn counts when the hand really went somewhere before it
                            if st.dir != 0 && (st.last - st.ext).abs() >= TURN.load(Relaxed) as i32 { st.turns.push(Instant::now()); }
                            st.ext = st.last; st.dir = d;
                        }
                        st.last = m.pt.x;
                        st.turns.retain(|t| t.elapsed() < Duration::from_millis(900));
                        if st.turns.len() >= 3 { st.fired = true; st.turns.clear(); post(WM_SHAKE, m.pt); }
                    }
                }
                _ => {}
            }
        }
        CallNextHookEx(None, code, w, l)
    }
}
/// Watches the mouse on its own thread, so a busy frame never makes Windows drop the hook.
pub fn watch(target: HWND, scale: f32) {
    TARGET.store(target.0 as isize, Relaxed);
    TURN.store((34. * scale) as isize, Relaxed);
    std::thread::spawn(|| unsafe {
        let hi: HINSTANCE = GetModuleHandleW(None).unwrap_or_default().into();
        let _h = SetWindowsHookExW(WH_MOUSE_LL, Some(ll), Some(hi), 0);
        let mut m = MSG::default();
        while GetMessageW(&mut m, None, 0, 0).as_bool() { let _ = TranslateMessage(&m); DispatchMessageW(&m); }
    });
}

// ---------------------------------------------------------------- probe
/// An invisible spot under the pointer after a shake: Windows only tells it about a drag when
/// something is really being dragged, so a shake with an empty hand opens nothing.
pub const WM_PROBE: u32 = WM_APP + 9;
#[windows::core::implement(windows::Win32::System::Ole::IDropTarget)]
pub struct Probe { pub target: isize }
impl windows::Win32::System::Ole::IDropTarget_Impl for Probe_Impl {
    fn DragEnter(&self, d: windows::core::Ref<'_, windows::Win32::System::Com::IDataObject>, _k: windows::Win32::System::SystemServices::MODIFIERKEYS_FLAGS, _p: &POINTL, e: *mut windows::Win32::System::Ole::DROPEFFECT) -> windows::core::Result<()> {
        unsafe {
            // files only: plain text or a picture from a browser is not for the box
            let has = d.as_ref().map(|d| {
                let f = |cf: u16| FORMATETC { cfFormat: cf, ptd: std::ptr::null_mut(), dwAspect: DVASPECT_CONTENT.0, lindex: -1, tymed: TYMED_HGLOBAL.0 as u32 };
                let ids = RegisterClipboardFormatW(w!("Shell IDList Array")) as u16;
                d.QueryGetData(&f(15)).is_ok() || d.QueryGetData(&f(ids)).is_ok()
            }).unwrap_or(false);
            if has { let _ = PostMessageW(Some(HWND(self.target as *mut _)), WM_PROBE, WPARAM(0), LPARAM(0)); }
            *e = windows::Win32::System::Ole::DROPEFFECT_NONE;
        }
        Ok(())
    }
    fn DragOver(&self, _k: windows::Win32::System::SystemServices::MODIFIERKEYS_FLAGS, _p: &POINTL, e: *mut windows::Win32::System::Ole::DROPEFFECT) -> windows::core::Result<()> { unsafe { *e = windows::Win32::System::Ole::DROPEFFECT_NONE; } Ok(()) }
    fn DragLeave(&self) -> windows::core::Result<()> { Ok(()) }
    fn Drop(&self, _d: windows::core::Ref<'_, windows::Win32::System::Com::IDataObject>, _k: windows::Win32::System::SystemServices::MODIFIERKEYS_FLAGS, _p: &POINTL, e: *mut windows::Win32::System::Ole::DROPEFFECT) -> windows::core::Result<()> { unsafe { *e = windows::Win32::System::Ole::DROPEFFECT_NONE; } Ok(()) }
}
