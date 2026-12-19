#![windows_subsystem = "windows"]
#![allow(static_mut_refs)]
mod app; mod audio; mod bus; mod capture; mod desk; mod gfx; mod icons; mod media; mod shot; mod stash; mod dl; mod bg; mod cheat; mod voice; mod p2p; mod lan; mod side; mod sfx; mod keys; mod sys; mod tr; mod upd;
use app::*;
use bus::*;
use std::sync::atomic::Ordering::Relaxed;
use std::sync::mpsc::{channel, Receiver};
use std::time::Instant;
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::DataExchange::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Memory::*;
use windows::Win32::System::Ole::*;
use windows::Win32::System::Registry::*;
use windows::Win32::System::Shutdown::LockWorkStation;
use windows::Win32::System::SystemInformation::GetLocalTime;
use windows::Win32::System::Threading::*;
use windows::Win32::UI::Controls::WM_MOUSELEAVE;
use windows::Win32::UI::HiDpi::*;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;

const WM_SHOWUP: u32 = WM_APP + 2;
const WM_DESK: u32 = WM_APP + 3;
pub const NAME: &str = "Capsule";
const WNAME: PCWSTR = w!("Capsule");
// window class and mutex keep their first names so a new version can find and close an old one
const CLS: PCWSTR = w!("OstrovInput");

struct Ui {
    app: App, rx: Receiver<Ev>, bus: Bus, view: HWND, hit: HWND, scale: f32, vx: i32, dirty: bool, last: Instant, rect: (i32, i32, i32, i32), track: bool,
    stash: stash::Stash, st_last: Instant, st_busy: bool,
    prev: HWND, modal: bool, fg: (isize, u16), stop: std::sync::Arc<std::sync::atomic::AtomicBool>, meter: bool, broken: bool, tick_at: Instant, own_clip: u32, edge_at: Option<Instant>, focused: bool,
    grab: Option<(Instant, u8, u32)>, cc: Option<(Instant, String)>, probe: HWND, probe_at: Option<Instant>, upd_tx: std::sync::mpsc::Sender<upd::Cmd>, dl_tx: std::sync::mpsc::Sender<dl::Cmd>, bg_tx: std::sync::mpsc::Sender<bg::Cmd>, voice_tx: std::sync::mpsc::Sender<voice::Cmd>, voice_on: bool, p2p_tx: std::sync::mpsc::Sender<p2p::Cmd>, lan_tx: std::sync::mpsc::Sender<lan::Cmd>, side: Option<side::Side>, dgrab: Option<(Instant, u8, u32, String, bool)>,
}
static mut UI: Option<Ui> = None;
fn ui() -> Option<&'static mut Ui> { unsafe { (*std::ptr::addr_of_mut!(UI)).as_mut() } }

fn now() -> Now { let t = unsafe { GetLocalTime() }; Now { y: t.wYear as i32, mo: t.wMonth as u32, d: t.wDay as u32, wd: (t.wDayOfWeek as u32 + 6) % 7, h: t.wHour as u32, mi: t.wMinute as u32 } }

fn main() {
    let a: Vec<String> = std::env::args().collect();
    if a.get(1).map(|s| s == "--shot").unwrap_or(false) { shot::run(&a[2..]); return }
    #[cfg(feature = "diag")]
    if a.get(1).map(|s| s == "--dltest").unwrap_or(false) { dl::selftest(&a[2]); return }
    #[cfg(feature = "diag")]
    if a.get(1).map(|s| s == "--nettest").unwrap_or(false) { p2p::nettest(); return }
    #[cfg(feature = "diag")]
    if a.get(1).map(|s| s == "--bgtest").unwrap_or(false) { bg::selftest(&a[2]); return }
    #[cfg(feature = "diag")]
    if a.get(1).map(|s| s == "--p2pbot").unwrap_or(false) { p2p::bot(&a[2]); return }
    #[cfg(feature = "diag")]
    if a.get(1).map(|s| s == "--lanbot").unwrap_or(false) { lan::bot(&a[2]); return }
    #[cfg(feature = "diag")]
    if a.get(1).map(|s| s == "--sidetest").unwrap_or(false) { side::selftest(&a[2]); return }
    #[cfg(feature = "diag")]
    if a.get(1).map(|s| s == "--sfx").unwrap_or(false) { sfx::dump(&a[2]); return }
    #[cfg(feature = "diag")]
    if a.get(1).map(|s| s == "--typetest").unwrap_or(false) { std::thread::sleep(std::time::Duration::from_secs(2)); voice::type_text(&a[2]); return }
    // used by the uninstaller: nobody should be left with an empty desktop
    // 2.x put a dock in place of the Windows taskbar: give the taskbar back
    taskbar_back();
    if a.get(1).map(|s| s == "--restore-icons").unwrap_or(false) { if Cfg::load().hid_icons && !desk::icons_visible() { desk::toggle_icons(); } return }
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        // (diag builds can run twice, each with its own folders, to test friends on one machine)
        let name = if cfg!(feature = "diag") && std::env::var("CAP_MULTI").is_ok() { w!("Local\\OstrovTwin") } else { w!("Local\\OstrovSingleInstance") };
        let m = CreateMutexW(None, true, name);
        if m.is_ok() && GetLastError() == ERROR_ALREADY_EXISTS {
            if let Ok(h) = FindWindowW(CLS, None) { let mut p = 0; GetWindowThreadProcessId(h, Some(&mut p)); let _ = AllowSetForegroundWindow(p); let _ = PostMessageW(Some(h), WM_SHOWUP, WPARAM(0), LPARAM(0)); }
            return;
        }
        let _ = OleInitialize(None);
        if let Err(e) = run() {
            let t = wide(&format!("Не получилось запустить {NAME}.\n\n{}\nКод: {:#010x}", e.message(), e.code().0));
            MessageBoxW(None, PCWSTR(t.as_ptr()), WNAME, MB_ICONERROR);
        }
        let _ = m;
    }
}

unsafe fn place() -> (f32, i32, i32, i32) {
    // primary monitor always starts at 0,0
    let mon = MonitorFromPoint(POINT { x: 1, y: 1 }, MONITOR_DEFAULTTOPRIMARY);
    let (mut dx, mut dy) = (96, 96);
    let _ = GetDpiForMonitor(mon, MDT_EFFECTIVE_DPI, &mut dx, &mut dy);
    let mut mi = MONITORINFO { cbSize: std::mem::size_of::<MONITORINFO>() as u32, ..Default::default() };
    let _ = GetMonitorInfoW(mon, &mut mi);
    let sw = mi.rcMonitor.right - mi.rcMonitor.left;
    // keep it usable on small screens
    let s = (dx as f32 / 96.).min(sw as f32 / 800.).min((mi.rcMonitor.bottom - mi.rcMonitor.top) as f32 / 560.);
    let (w, h) = ((WW * s).round() as i32, (WH * s).round() as i32);
    (s, (sw - w) / 2, w, h)
}

unsafe fn run() -> Result<()> {
    let hi: HINSTANCE = GetModuleHandleW(None)?.into();
    let wc = |n: PCWSTR, p: WNDPROC| WNDCLASSW { hInstance: hi, lpszClassName: n, lpfnWndProc: p, hCursor: HCURSOR::default(), ..Default::default() };
    RegisterClassW(&wc(CLS, Some(proc)));
    RegisterClassW(&wc(w!("OstrovView"), Some(view_proc)));
    let (s, vx, w, h) = place();
    let view = CreateWindowExW(WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_NOREDIRECTIONBITMAP | WS_EX_TRANSPARENT | WS_EX_LAYERED, w!("OstrovView"), WNAME, WS_POPUP, vx, 0, w, h, None, None, Some(hi), None)?;
    let _ = SetLayeredWindowAttributes(view, COLORREF(0), 255, LWA_ALPHA);
    let hit = CreateWindowExW(WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_NOREDIRECTIONBITMAP, CLS, WNAME, WS_POPUP, vx, 0, 10, 10, None, None, Some(hi), None)?;
    // nearly invisible, but Windows still shows it a drag passing over it
    RegisterClassW(&wc(w!("OstrovProbe"), Some(probe_proc)));
    let probe = CreateWindowExW(WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_LAYERED, w!("OstrovProbe"), WNAME, WS_POPUP, 0, 0, 10, 10, None, None, Some(hi), None)?;
    let _ = SetLayeredWindowAttributes(probe, COLORREF(0), 1, LWA_ALPHA);
    let (tx, rx) = channel();
    let bus = Bus { tx, hwnd: hit.0 as isize };
    let fresh = !Cfg::exists();
    let cfg = Cfg::load();
    #[cfg(not(feature = "diag"))]
    let g = gfx::Gfx::new(Some(view), w as u32, h as u32, s)?;
    #[cfg(feature = "diag")]
    let g = gfx::Gfx::new(Some(view), w as u32, h as u32, s).or_else(|_| gfx::Gfx::new(None, w as u32, h as u32, s))?;
    let city = cfg.city.clone();
    let l = Links { media: Some(media::start(bus.clone())), audio: Some(audio::start(bus.clone())), sys: Some(sys::start(bus.clone(), city)), desk: Some(desk::start(bus.clone())) };
    let mut app = App::new(g, cfg, l);
    // autostart left by the old names moves over to the new one
    for old in [w!("Ostrov"), w!("Fuckin Island")] { if RegGetValueW(HKEY_CURRENT_USER, RUN_KEY, old, RRF_RT_REG_SZ, None, None, None).is_ok() { let _ = RegDeleteKeyValueW(HKEY_CURRENT_USER, RUN_KEY, old); autostart_set(true); } }
    app.autostart = autostart_get(); app.dark = theme_dark(); app.now = now(); app.icons_on = desk::icons_visible();
    let stash = stash::Stash::new(app.cfg.stash.clone(), app.cfg.stash_pos);
    let upd_tx = upd::start(bus.clone());
    let dl_tx = dl::start(bus.clone());
    let bg_tx = bg::start(bus.clone());
    let voice_tx = voice::start(bus.clone());
    let p2p_tx = p2p::start(bus.clone());
    // friends on file: listen for them from the start
    if p2p::any() { let _ = p2p_tx.send(p2p::Cmd::Start); }
    // nearby devices (LocalSend): always listening, so a phone on the same Wi-Fi can send right away
    let alias = format!("{} · ПК", std::env::var("COMPUTERNAME").unwrap_or("ПК".into()).to_lowercase().split('-').next().unwrap_or("ПК"));
    let lan_tx = lan::start(bus.clone(), alias.clone(), app.cfg.lan_mine.clone());
    app.lan_alias = alias;
    UI = Some(Ui { upd_tx, dl_tx, bg_tx, voice_tx, voice_on: false, p2p_tx, lan_tx, side: None, dgrab: None, probe, probe_at: None, grab: None, cc: None, stash, st_last: Instant::now(), st_busy: false, app, rx, bus, view, hit, scale: s, vx, dirty: true, last: Instant::now(), rect: (0, 0, 0, 0), track: false, prev: HWND::default(), modal: false, fg: (0, 0), stop: Default::default(), meter: false, broken: false, tick_at: Instant::now(), own_clip: 0, edge_at: None, focused: false });
    let u = ui().unwrap();
    u.affinity();
    u.start_capture();
    // Capsule's keys (Alt + Q, Alt + T and the rest) live in the keyboard hook, as set in Settings
    for (i, b) in u.app.cfg.keys.iter().enumerate() { keys::set(i, *b); }
    #[cfg(feature = "diag")] if let Some(n) = std::env::var("CAP_CATCH").ok().and_then(|v| v.parse::<usize>().ok()) { u.app.catch_start(n); keys::catch(Some(n)); }
    let _ = AddClipboardFormatListener(hit);
    desk::watch(hit, WM_DESK);
    let dt: IDropTarget = desk::Drop { on: Box::new(on_drop) }.into();
    let _rd = RegisterDragDrop(hit, &dt);
    let sdt: IDropTarget = desk::Drop { on: Box::new(on_stash_drop) }.into();
    let _ = RegisterDragDrop(u.stash.hwnd, &sdt);
    let pdt: IDropTarget = stash::Probe { target: hit.0 as isize }.into();
    let _ = RegisterDragDrop(probe, &pdt);
    u.side = side::Side::new(hit, s).ok();
    stash::watch(hit, s);
    keys::watch(hit);
    u.stash.tint = u.app.cfg.tint; u.stash.plain = u.app.cfg.visible;
    u.stash.restore(); u.st_busy = true;
    #[cfg(feature = "diag")] diag(&format!("dropreg {_rd:?}"));
    let _ = ShowWindow(view, SW_SHOWNOACTIVATE);
    let _ = ShowWindow(hit, SW_SHOWNOACTIVATE);
    u.tick();
    // the first start: a short tour of what the island can do
    if fresh { u.app.tour_start(); u.app.cfg.save(); }
    let mut m = MSG::default();
    loop {
        while PeekMessageW(&mut m, None, 0, 0, PM_REMOVE).as_bool() {
            if m.message == WM_QUIT { return Ok(()) }
            let _ = TranslateMessage(&m);
            DispatchMessageW(&m);
        }
        let u = ui().unwrap();
        if u.step() { continue }
        let ms = u.app.next_wake();
        MsgWaitForMultipleObjectsEx(None, ms, QS_ALLINPUT, MWMO_INPUTAVAILABLE);
    }
}

/// A foreground window somebody could actually be looking at (not "nobody" or the bare root window).
fn real(h: HWND) -> bool { !h.0.is_null() && unsafe { h != GetDesktopWindow() } }

fn on_stash_drop(e: desk::DropEv) {
    let Some(u) = ui() else { return };
    use desk::DropEv::*;
    match e {
        Enter(..) | Over(..) => { u.stash.over = true; u.stash.hide_at = None; }
        Leave => u.stash.over = false,
        Pictures(_) => {}
        Files(f) => {
            u.stash.over = false;
            // our own files coming back to where they were: nothing moves
            if u.stash.out { u.stash.self_drop = true; }
            else if !f.is_empty() { u.stash.add(f); u.save_stash(); }
            #[cfg(feature = "diag")] diag(&format!("stash has {:?}", u.stash.items));
        }
    }
    u.st_busy = true;
}

pub extern "system" fn stash_proc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    unsafe {
        let Some(u) = ui() else { return DefWindowProcW(h, m, w, l) };
        let x = (l.0 & 0xffff) as i16 as i32; let y = ((l.0 >> 16) & 0xffff) as i16 as i32;
        match m {
            WM_MOUSEACTIVATE => return LRESULT(MA_NOACTIVATE as isize),
            WM_PAINT => { let _ = ValidateRect(Some(h), None); return LRESULT(0) }
            WM_MOUSEMOVE => {
                let mut t = TRACKMOUSEEVENT { cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: h, dwHoverTime: 0 };
                let _ = TrackMouseEvent(&mut t);
                let d = u.stash.mouse(x, y); u.stash_do(d);
            }
            WM_MOUSELEAVE => { u.stash.leave(); u.st_busy = true; }
            WM_LBUTTONDOWN => { let d = u.stash.press(x, y, w.0 & 8 != 0); if !matches!(d, stash::Do::Move) { SetCapture(h); } u.stash_do(d); }
            WM_LBUTTONUP => { let _ = ReleaseCapture(); let d = u.stash.release(x, y, w.0 & 8 != 0, w.0 & 4 != 0); if !u.stash.shown || u.stash.items.is_empty() { u.save_stash(); } u.stash_do(d); }
            WM_LBUTTONDBLCLK => { let d = u.stash.dblclick(x, y); u.stash_do(d); }
            WM_RBUTTONUP => { let d = u.stash.rclick(x, y); u.stash_do(d); }
            WM_MOUSEWHEEL => { u.stash.wheel(((w.0 >> 16) & 0xffff) as i16 as f32 / 120.); u.st_busy = true; }
            WM_MOVE => { if u.stash.shown { u.stash.moved(); u.st_busy = true; } }
            WM_EXITSIZEMOVE => { u.stash.moved(); u.save_stash(); u.st_busy = true; }
            _ => return DefWindowProcW(h, m, w, l),
        }
        LRESULT(0)
    }
}

fn on_drop(e: desk::DropEv) {
    let Some(u) = ui() else { return };
    #[cfg(feature = "diag")] diag(&format!("drop {}", match &e { desk::DropEv::Enter(x, y) => format!("enter {x} {y}"), desk::DropEv::Over(x, y) => format!("over {x} {y}"), desk::DropEv::Leave => "leave".into(), desk::DropEv::Files(f) => format!("files {f:?}"), desk::DropEv::Pictures(b) => format!("pictures {b}") }));
    let own = u.modal; // something of ours is being dragged: it can only go to the home panel
    if own && !u.app.open { return }
    use desk::DropEv::*;
    match e {
        Enter(x, y) | Over(x, y) => {
            u.app.inp.m = ((x - u.vx) as f32 / u.scale, y as f32 / u.scale);
            // holding over a tab opens it; from outside, tabs that take nothing lead to the shelf
            if u.app.open {
                if u.app.tab != Tab::Home && u.app.over_tab(Tab::Home) { u.app.go(Tab::Home); }
                else if u.app.tab != Tab::Shelf && (u.app.over_tab(Tab::Shelf) || (!own && u.app.tab != Tab::Home)) { u.app.show_shelf(); }
            }
            u.app.dropping = !own || matches!(u.app.tab, Tab::Home | Tab::Shelf);
        }
        Leave => u.app.dropping = false,
        Pictures(b) => u.app.drop_pics = b && !own,
        Files(f) => {
            // on a friend in the open "Друзья" tab: straight to them
            if u.app.open && u.app.tab == Tab::Friends && !own {
                u.app.dropping = false;
                if let Some(id) = u.app.friend_at(u.app.mouse()) { u.app.p2p_send(id, f); } else if !f.is_empty() { u.app.p2p_pick(f); }
                return
            }
            let zone = if u.app.open { if u.app.tab == Tab::Home { 0 } else { 1 } } else { u.app.drop_zone() };
            u.app.dropping = false;
            let n = f.len();
            if zone == 2 { u.app.no_bg(f); }
            else if zone == 3 && n > 0 { u.app.p2p_pick(f); }
            else if n == 0 { if !own { u.app.toast(Toast::Info(icons::X, "Сюда только файлы и папки".into()), 2.); } }
            else if zone == 0 {
                u.add_dock(f);
                if !u.app.open { u.app.toast(Toast::Info(icons::HOUSE, if n == 1 { "Добавлено на главную".into() } else { format!("На главную: {n}") }), 1.8); }
            }
            else if !own || u.app.tab == Tab::Shelf {
                u.add_shelf(f);
                if u.app.open { u.app.show_shelf(); }
                u.app.toast(Toast::Info(icons::INBOX, if n == 1 { "На полке".into() } else { format!("На полке, файлов: {n}") }), 1.8);
            }
        }
    }
    u.dirty = true; u.sync();
}

#[cfg(feature = "diag")]
fn diag(s: &str) { use std::io::Write; let p = std::env::current_exe().unwrap().with_file_name("Остров").join("diag.txt"); if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(p) { let _ = writeln!(f, "{s}"); } }
#[cfg(feature = "diag")]
impl Ui {
    fn diag_frame(&mut self, ms: f32) {
        static mut ST: (u32, f32, f32, u32, Option<Instant>) = (0, 0., 0., 0, None);
        unsafe {
            ST.0 += 1; ST.1 += ms; ST.2 = ST.2.max(ms);
            if ST.4.map(|t: Instant| t.elapsed().as_millis() > 1500).unwrap_or(true) && !self.app.animating() {
                ST.4 = Some(Instant::now()); ST.3 += 1;
                diag(&format!("#{} frames {} avg {:.2}ms max {:.2}ms open {} tab {:?} rect {:?} back {} hidden {} visible {} media {:?} weather {:?} vol {} dev {} bat {:?} desk {} apps {}", ST.3, ST.0, ST.1 / ST.0 as f32, ST.2, self.app.open, self.app.tab, self.app.rect(), self.app.g.backdrop.is_some(), self.app.hidden, self.app.cfg.visible, self.app.media, self.app.weather, self.app.audio.vol, self.app.audio.device, self.app.stats.bat, self.app.desk.len(), self.app.apps.len()));
                ST.0 = 0; ST.1 = 0.; ST.2 = 0.;
                if let Ok(b) = self.app.g.readback() { let _ = std::fs::write(std::env::current_exe().unwrap().with_file_name("Остров").join(format!("frame{}_{}x{}.bgra", ST.3 % 6, self.app.g.w, self.app.g.h)), b); }
            }
        }
    }
}

impl Ui {
    fn add_dock(&mut self, f: Vec<String>) { let v = f.into_iter().map(|p| (desk::title(&p), p)).collect(); self.app.dock_add(v); self.app.cfg.save(); }
    fn add_shelf(&mut self, f: Vec<String>) {
        self.app.shelf_add(f); self.app.cfg.save(); self.dirty = true;
    }
    fn start_capture(&mut self) {
        capture::RUN.store(!self.app.cfg.visible, Relaxed);
        self.stop = Default::default();
        capture::start(self.bus.clone(), self.vx, 0, self.app.g.w, self.app.g.h, self.stop.clone());
    }
    fn affinity(&mut self) {
        unsafe {
            let ok = SetWindowDisplayAffinity(self.view, if self.app.cfg.visible { WDA_NONE } else { WDA_EXCLUDEFROMCAPTURE }).is_ok();
            // without exclusion the glass would film itself, so fall back to a solid look
            if !ok && !self.app.cfg.visible { let _ = SetWindowDisplayAffinity(self.view, WDA_NONE); self.app.cfg.visible = true; }
        }
    }
    /// One pass: events, timers, a frame when needed. true = keep going without sleeping.
    /// A shake while holding something: open the box under the pointer.
    fn shake(&mut self) {
        if !self.app.cfg.shake { return }
        unsafe {
            // shaking a window by its title, or resizing one, is not for us
            let mut g = GUITHREADINFO { cbSize: std::mem::size_of::<GUITHREADINFO>() as u32, ..Default::default() };
            if GetGUIThreadInfo(0, &mut g).is_ok() && g.flags.0 & GUI_INMOVESIZE.0 != 0 { return }
            let pr = stash::PRESS;
            let w = WindowFromPoint(pr);
            if w == self.stash.hwnd { return }
            if !w.0.is_null() && w != self.hit {
                let mut ht = 0usize;
                let lp = LPARAM(((pr.y as i16 as u16 as isize) << 16) | (pr.x as i16 as u16 as isize));
                if SendMessageTimeoutW(w, WM_NCHITTEST, WPARAM(0), lp, SMTO_ABORTIFHUNG, 80, Some(&mut ht)).0 != 0 && ht as u32 != HTCLIENT { return }
            }
            // open only if files are really being dragged: the probe under the pointer finds out
            self.probe_at = Some(Instant::now()); self.probe_move();
            SetTimer(Some(self.hit), 9, 15, None);
            #[cfg(feature = "diag")] diag("shake: probing");
        }
    }
    fn probe_move(&self) {
        unsafe {
            let mut p = POINT::default(); let _ = GetCursorPos(&mut p);
            let k = (110. * self.scale) as i32;
            let _ = SetWindowPos(self.probe, Some(HWND_TOPMOST), p.x - k, p.y - k, 2 * k, 2 * k, SWP_NOACTIVATE | SWP_SHOWWINDOW);
        }
    }
    fn probe_stop(&mut self) {
        self.probe_at = None;
        unsafe { let _ = KillTimer(Some(self.hit), 9); let _ = ShowWindow(self.probe, SW_HIDE); }
    }
    fn probe_tick(&mut self) {
        let Some(t) = self.probe_at else { return self.probe_stop() };
        let up = unsafe { GetAsyncKeyState(VK_LBUTTON.0 as i32) >= 0 && GetAsyncKeyState(VK_RBUTTON.0 as i32) >= 0 };
        if up || t.elapsed().as_millis() > 900 { #[cfg(feature = "diag")] diag("shake: nothing held"); if !up { stash::REARM.store(true, std::sync::atomic::Ordering::Relaxed); } return self.probe_stop() }
        self.probe_move();
    }
    /// The probe saw files in the hand: open the box right there.
    fn probe_ok(&mut self) {
        if self.probe_at.is_none() { return }
        self.probe_stop();
        let mut p = POINT::default(); unsafe { let _ = GetCursorPos(&mut p); }
        self.stash.tint = self.app.cfg.tint; self.stash.plain = self.app.cfg.visible;
        self.stash.show_at(p); self.st_busy = true;
        #[cfg(feature = "diag")] diag(&format!("shake at {} {}", p.x, p.y));
    }
    fn stash_do(&mut self, d: stash::Do) {
        use stash::Do::*;
        unsafe {
            match d {
                Nothing => return,
                Changed => {}
                Open(p) => desk::launch(&p, Some(self.bus.clone())),
                Move => { let _ = ReleaseCapture(); SendMessageW(self.stash.hwnd, WM_NCLBUTTONDOWN, Some(WPARAM(HTCAPTION as usize)), Some(LPARAM(0))); }
                Drag(v) => {
                    let _ = ReleaseCapture();
                    self.stash.out = true; self.stash.self_drop = false;
                    SetTimer(Some(self.hit), 1, 15, None);
                    let ok = stash::drag_out(self.stash.hwnd, &v);
                    let _ = KillTimer(Some(self.hit), 1);
                    self.stash.out = false; self.app.dropping = false; self.dirty = true;
                    #[cfg(feature = "diag")] diag(&format!("stash out {ok} self {} {v:?}", self.stash.self_drop));
                    if ok && !self.stash.self_drop { self.stash.remove(&v); self.save_stash(); } else { self.stash.sel = v; }
                    if let Some(d) = &self.app.l.desk { let _ = d.send(desk::Cmd::Refresh); }
                }
                Menu(v, x, y) => {
                    let Some(p) = v.first().cloned() else { return };
                    let n = v.len();
                    let rm = if n > 1 { format!("Убрать из контейнера ({n})") } else { "Убрать из контейнера".into() };
                    match desk::pin_menu(self.stash.hwnd, true, x, y, &rm) { 1 => for p in &v { desk::launch(p, Some(self.bus.clone())) }, 2 => desk::reveal(&p), 3 => { self.stash.remove(&v); self.save_stash(); } _ => {} }
                }
            }
        }
        self.st_busy = true;
    }
    fn save_stash(&mut self) { self.app.cfg.stash = self.stash.items.clone(); self.app.cfg.stash_pos = Some(self.stash.pos); self.app.cfg.save(); }
    fn step(&mut self) -> bool {
        while let Ok(e) = self.rx.try_recv() {
            if let Ev::Icon(p, Some(px)) = &e { if self.stash.shown { self.stash.icon(p, px); self.st_busy = true; } }
            // the words go to the program that has the keyboard (never to the capsule itself)
            if let Ev::VoiceDone(r) = &e {
                self.voice_on = false;
                #[cfg(feature = "diag")] diag(&format!("VOICE {r:?}"));
                if let Ok(t) = r { if unsafe { GetForegroundWindow() } != self.hit { voice::type_text(t); } }
            }
            if self.app.event(e) { self.dirty = true; }
        }
        if let Some(t) = self.stash.hide_at { if Instant::now() >= t { #[cfg(feature = "diag")] diag(&format!("hide_at over {} btn {}", self.stash.over, unsafe { GetAsyncKeyState(VK_LBUTTON.0 as i32) })); self.stash.hide_at = None; if self.stash.items.is_empty() && (!self.stash.over || unsafe { GetAsyncKeyState(VK_LBUTTON.0 as i32) >= 0 }) { self.stash.hide(); self.st_busy = true; } } }
        if self.stash.animating() && (self.st_busy || self.stash.stale()) {
            let dt = self.st_last.elapsed().as_secs_f32(); self.st_last = Instant::now();
            self.stash.tint = self.app.cfg.tint; self.stash.plain = self.app.cfg.visible;
            self.st_busy = self.stash.frame(if dt > 0.1 { 1. / 60. } else { dt }, self.app.l.desk.as_ref());
        } else { self.st_last = Instant::now(); }
        if self.tick_at.elapsed().as_millis() >= 240 || self.app.next_wake() <= 6 { self.tick(); }
        self.edge();
        #[cfg(feature = "diag")] { static mut P: String = String::new(); let n = format!("reveal {} tucked {} open {} inside {} hid {} peek_h {:.0} yt {:.0} hit {:?}", self.app.reveal, self.app.tucked(), self.app.open, self.app.inp.inside, self.app.hidden, self.app.target_h(), self.app.target_y(), self.rect); unsafe { if P != n { diag(&n); P = n; } } }
        if !(self.dirty || self.app.animating()) { return self.st_busy }
        if self.app.fully_hidden() && !self.app.animating() { self.dirty = false; return self.st_busy }
        if let Some(w) = self.app.g.wait { unsafe { WaitForSingleObjectEx(w, 60, false); } }
        let dt = self.last.elapsed().as_secs_f32(); self.last = Instant::now();
        let dt = if dt > 0.1 { 1. / 60. } else { dt };
        self.dirty = false;
        let t0 = Instant::now();
        if let Err(_e) = self.app.frame(dt) { #[cfg(feature = "diag")] diag(&format!("frame error {_e:?}")); self.rebuild(); return true }
        #[cfg(feature = "diag")] self.diag_frame(t0.elapsed().as_secs_f32() * 1000.);
        let _ = t0;
        self.sync();
        self.acts();
        // the box may still be animating too
        self.app.animating() || self.dirty || self.st_busy
    }
    /// Screen edges: keep the strip and the glow up to date; after a second at the edge the files go.
    fn side_poll(&mut self) {
        let Some(sd) = self.side.as_mut() else { return };
        let app = &self.app;
        let moving = sd.poll(&|s| app.side_dev(s).is_some());
        let due = sd.enter.is_some() && !sd.sent && sd.progress() >= 1.;
        unsafe { if moving { SetTimer(Some(self.hit), 16, 30, None); } else { let _ = KillTimer(Some(self.hit), 16); } }
        if due { self.side_send(); }
    }
    fn side_msg(&mut self, k: usize) {
        match k {
            9 => self.side_poll(),
            1 => {
                let Some(sd) = self.side.as_mut() else { return };
                if let Some((_, name)) = self.app.side_dev(sd.at) {
                    sd.entered();
                    self.app.toast(Toast::Info(icons::SEND, format!("Держи секунду — улетит на «{name}»")), 1.6);
                    unsafe { SetTimer(Some(self.hit), 16, 30, None); }
                    self.dirty = true;
                }
            }
            2 => { if let Some(sd) = self.side.as_mut() { if !sd.sent { sd.left(); self.app.toast = None; self.dirty = true; } } }
            3 => { if self.side.as_ref().map(|s| s.enter.is_some() && !s.sent).unwrap_or(false) { self.side_send(); } }
            _ => {}
        }
    }
    fn side_send(&mut self) {
        let Some(sd) = self.side.as_mut() else { return };
        let f = side::files();
        if let (false, Some((k, name))) = (f.is_empty(), self.app.side_dev(sd.at)) {
            sd.done();
            let n = f.len();
            let _ = self.lan_tx.send(lan::Cmd::Send(k, f));
            self.app.sfx(sfx::Sfx::Done);
            self.app.toast(Toast::Info(icons::SEND, if n == 1 { format!("Летит на «{name}»") } else { format!("{n} файла летят на «{name}»") }), 2.5);
            self.dirty = true;
        }
    }
    /// Auto-hide: the pointer resting at the top edge calls the island, moving away sends it back.
    fn edge(&mut self) {
        if !self.app.cfg.autohide || self.app.open || self.app.hidden || self.modal { self.edge_at = None; return }
        unsafe {
            let mut p = POINT::default(); if GetCursorPos(&mut p).is_err() { return }
            let (c, k) = (self.vx as f32 + WW / 2. * self.scale, self.scale);
            let held = GetAsyncKeyState(VK_LBUTTON.0 as i32) < 0;
            // pointer is already on it because of a hint such as volume: keep it until the pointer leaves
            if !self.app.reveal && !self.app.tucked() && self.app.inp.inside { self.app.reveal = true; }
            if !self.app.reveal {
                let at = p.y >= 0 && p.y <= 2 && (p.x as f32 - c).abs() < 150. * k;
                if !at { self.edge_at = None; return }
                // reveal by pointer is optional; carrying a file up there still works, that one is on purpose
                if !held && !self.app.cfg.mouse { self.edge_at = None; return }
                // holding the button there means a file on its way in, or a window being snapped: the latter is not for us
                if held {
                    let mut g = GUITHREADINFO { cbSize: std::mem::size_of::<GUITHREADINFO>() as u32, ..Default::default() };
                    if GetGUIThreadInfo(0, &mut g).is_ok() && g.flags.0 & GUI_INMOVESIZE.0 != 0 { self.edge_at = None; return }
                }
                let t = *self.edge_at.get_or_insert_with(Instant::now);
                if t.elapsed().as_millis() >= if held { 350 } else { 110 } { self.raise(); self.app.reveal = true; self.edge_at = None; self.dirty = true; capture::FPS.store(30, Relaxed); capture::KICK.store(true, Relaxed); }
            } else {
                let a = self.app.hit_rect(); let m = 14. * k;
                let (x, y) = ((p.x - self.vx) as f32, p.y as f32);
                if (x > a.x * k - m && x < a.right() * k + m && y < a.bottom() * k + m) || self.app.inp.down || self.app.dropping { self.edge_at = None; return }
                let t = *self.edge_at.get_or_insert_with(Instant::now);
                if t.elapsed().as_millis() >= 320 { self.app.reveal = false; self.app.mouse_in(false); self.track = false; self.edge_at = None; self.dirty = true; }
            }
        }
    }
    /// Puts both windows at the very top of the "always on top" group: picture first, the clickable layer above it.
    fn raise(&self) { self.raise_view(); unsafe { let _ = SetWindowPos(self.hit, Some(HWND_TOPMOST), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_NOOWNERZORDER); } }
    fn raise_view(&self) { unsafe { let _ = SetWindowPos(self.view, Some(HWND_TOPMOST), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_NOOWNERZORDER); } }
    /// Other programs can also be "always on top" and come up later. Look at what is really under the island
    /// and get back on top as soon as anything else is there.
    fn stay_on_top(&mut self) {
        unsafe {
            for h in [self.view, self.hit] { if GetWindowLongW(h, GWL_EXSTYLE) as u32 & WS_EX_TOPMOST.0 == 0 { self.raise(); return } }
            if self.app.fully_hidden() || self.rect.2 < 4 || self.rect.3 < 4 { return }
            let (x, y, w, h) = self.rect;
            let pts = [(x + w / 2, y + h / 2), (x + 10, y + h / 2), (x + w - 10, y + h / 2), (x + w / 2, y + h - 6), (x + w / 2, y + 3)];
            for p in pts {
                let t = WindowFromPoint(POINT { x: p.0, y: p.1 });
                if t.0.is_null() || t == self.hit { continue }
                // a menu or a drag of ours is fine; anything else sitting there means we are covered
                if self.modal { return }
                let root = GetAncestor(t, GA_ROOT);
                if root == self.hit { continue }
                #[cfg(feature = "diag")] { let mut c = [0u16; 64]; let n = GetClassNameW(root, &mut c) as usize; diag(&format!("RAISE over {}", String::from_utf16_lossy(&c[..n]))); }
                self.raise();
                return;
            }
        }
    }
    fn rebuild(&mut self) {
        // graphics driver restarted or monitor settings changed
        if self.broken { std::thread::sleep(std::time::Duration::from_millis(500)); }
        self.broken = true;
        unsafe {
            let (s, vx, w, h) = place();
            self.stop.store(true, Relaxed);
            let _ = SetWindowPos(self.view, Some(HWND_TOPMOST), vx, 0, w, h, SWP_NOACTIVATE);
            self.app.g.detach();
            if let Ok(g) = gfx::Gfx::new(Some(self.view), w as u32, h as u32, s) {
                self.app.renew(g); self.scale = s; self.vx = vx; self.rect = (0, 0, 0, 0); self.broken = false;
                self.start_capture(); self.dirty = true;
            }
        }
    }
    fn sync(&mut self) {
        let a = self.app.hit_rect(); let s = self.scale;
        let k = ((a.x * s) as i32 + self.vx, (a.y * s) as i32, (a.w * s).ceil() as i32, (a.h * s).ceil() as i32);
        if k != self.rect { self.rect = k; unsafe { self.raise_view(); let _ = SetWindowPos(self.hit, Some(HWND_TOPMOST), k.0, k.1, k.2, k.3, SWP_NOACTIVATE | SWP_NOCOPYBITS); } }
        let v = self.app.rect();
        for (i, x) in [v.x, v.y, v.w, v.h].into_iter().enumerate() { capture::REG[i].store((x * s) as i32, Relaxed); }
        capture::FPS.store(if self.app.open { 60 } else if self.app.tucked() { 8 } else { 30 }, Relaxed);
        capture::RUN.store(!self.app.cfg.visible && !(self.app.hidden && self.app.fully_hidden()), Relaxed);
        let m = self.app.meter();
        if m != self.meter { self.meter = m; if let Some(a) = &self.app.l.audio { let _ = a.send(audio::Cmd::Meter(m)); } }
    }
    fn tick(&mut self) {
        self.tick_at = Instant::now();
        unsafe {
            let f = GetForegroundWindow();
            let mut c = [0u16; 64]; let n = GetClassNameW(f, &mut c) as usize; let c = String::from_utf16_lossy(&c[..n]);
            let shell = f.0.is_null() || ["Progman", "WorkerW", "#32769", "Shell_TrayWnd", "XamlExplorerHostIslandWindow", "Windows.UI.Core.CoreWindow"].contains(&c.as_str()) || f == self.hit || f == self.view;
            let mut r = RECT::default(); let _ = GetWindowRect(f, &mut r);
            let (sw, sh) = (GetSystemMetrics(SM_CXSCREEN), GetSystemMetrics(SM_CYSCREEN));
            let full = !shell && r.left <= 0 && r.top <= 0 && r.right >= sw && r.bottom >= sh && !(GetWindowLongW(f, GWL_STYLE) as u32 & WS_CAPTION.0 == WS_CAPTION.0);
            if full != self.app.hidden { self.app.hidden = full && !self.app.open; self.dirty = true; }
            // layout hint
            let th = GetWindowThreadProcessId(f, None);
            let lang = (GetKeyboardLayout(th).0 as usize & 0xffff) as u16;
            if !f.0.is_null() && f != self.hit {
                if self.fg.0 == f.0 as isize && self.fg.1 != lang && lang != 0 && self.fg.1 != 0 && self.app.cfg.lang && !self.app.open && !full {
                    let (a, b) = lang_name(lang); self.app.toast(Toast::Lang(a, b), 1.1);
                }
                self.fg = (f.0 as isize, lang);
            }
            // stay above other always-on-top windows
            if !full { self.stay_on_top(); }
            if f == self.hit { self.focused = true; }
            if !self.app.open { self.focused = false; }
            // another window took over, or the user clicked elsewhere while Windows had not given us the focus
            if self.app.open && !self.modal && !self.app.keep && real(f) && f != self.hit && (self.focused || (!self.app.inp.inside && GetAsyncKeyState(VK_LBUTTON.0 as i32) != 0)) { #[cfg(feature = "diag")] diag(&format!("CLOSE tick fg {c} focused {}", self.focused)); self.app.set_open(false); self.dirty = true; }
        }
        if self.app.tick(now()) { self.dirty = true; }
    }
    fn acts(&mut self) {
        let list = std::mem::take(&mut self.app.acts);
        // whatever was just started should get the focus, not the previous window
        let started = list.iter().any(|a| matches!(a, Act::Launch(_) | Act::Url(_) | Act::Lock));
        for a in list {
            unsafe {
                match a {
                    Act::Open => { self.raise(); let f = GetForegroundWindow(); if f != self.hit { self.prev = f; } let _ = SetForegroundWindow(self.hit); let _ = SetFocus(Some(self.hit)); capture::KICK.store(true, Relaxed); }
                    Act::Close => { if !started && GetForegroundWindow() == self.hit && !self.prev.0.is_null() { let _ = SetForegroundWindow(self.prev); } }
                    Act::Launch(i) => { #[cfg(feature = "diag")] diag(&format!("LAUNCH {}", i.path)); desk::launch(&i.path, Some(self.bus.clone())) }
                    Act::Menu(p) => {
                        let mut c = POINT::default(); let _ = GetCursorPos(&mut c);
                        let mut ex = vec![];
                        if !self.app.in_dock(&p) { ex.push((0x7f01, "Закрепить на главной".to_string())); }
                        if self.app.cfg.shelf.iter().any(|x| x.eq_ignore_ascii_case(&p)) { ex.push((0x7f04, "Убрать с полки".to_string())); } else if !p.starts_with("shell:") && !p.starts_with("::") { ex.push((0x7f02, "Положить на полку".to_string())); }
                        self.modal = true; SetTimer(Some(self.hit), 1, 15, None);
                        let k = desk::menu(self.hit, &p, c.x, c.y, &ex);
                        let _ = KillTimer(Some(self.hit), 1); self.modal = false;
                        match k { Some(0x7f01) => self.add_dock(vec![p]), Some(0x7f02) => self.add_shelf(vec![p]), Some(0x7f04) => { self.app.unshelf(&p); self.app.cfg.save(); } Some(_) => self.app.set_open(false), None => {} }
                        self.dirty = true;
                    }
                    Act::DockMenu(p) => {
                        let mut c = POINT::default(); let _ = GetCursorPos(&mut c); self.modal = true; SetTimer(Some(self.hit), 1, 15, None);
                        let k = desk::pin_menu(self.hit, !(p.starts_with("::") || p.starts_with("shell:")), c.x, c.y, "Убрать с главной");
                        let _ = KillTimer(Some(self.hit), 1); self.modal = false; self.dirty = true;
                        match k { 1 => { desk::launch(&p, Some(self.bus.clone())); self.app.set_open(false); self.prev = HWND::default(); } 2 => { desk::reveal(&p); self.app.set_open(false); self.prev = HWND::default(); } 3 => { self.app.undock(&p); self.app.cfg.save(); } _ => {} }
                    }
                    Act::PickShelf(dir) => {
                        let f = if dir { desk::pick_folders() } else { desk::pick_any() };
                        if !f.is_empty() { self.add_shelf(f); }
                    }
                    Act::PickDock => {
                        let keep = self.app.keep;
                        self.app.set_open(false); self.modal = true; self.dirty = true; SetTimer(Some(self.hit), 1, 15, None);
                        let f = desk::pick_files();
                        let _ = KillTimer(Some(self.hit), 1); self.modal = false; self.app.acts.clear();
                        if !f.is_empty() { self.add_dock(f); }
                        self.app.set_open(true); self.app.keep = keep; self.dirty = true;
                    }
                    Act::Drag(p) => { self.modal = true; SetTimer(Some(self.hit), 1, 15, None); let _ = ReleaseCapture(); desk::drag(self.hit, &p); let _ = KillTimer(Some(self.hit), 1); self.modal = false; self.app.inp.down = false; self.app.inp.release = true; self.app.dropping = false; self.dirty = true; if let Some(d) = &self.app.l.desk { let _ = d.send(desk::Cmd::Refresh); } }
                    Act::Url(s) => desk::launch(s, None),
                    Act::Copy(s) => self.copy(&s),
                    Act::DlInfo(id, url) => { let _ = self.dl_tx.send(dl::Cmd::Info(id, url)); }
                    Act::DlStart(id, url, k) => { let _ = self.dl_tx.send(dl::Cmd::Start(id, url, k)); }
                    Act::DlCancel(id) => { let _ = self.dl_tx.send(dl::Cmd::Cancel(id)); }
                    Act::NoBg(id, p) => { let _ = self.bg_tx.send(bg::Cmd::Run(id, p)); }
                    Act::BgCancel(id) => { let _ = self.bg_tx.send(bg::Cmd::Cancel(id)); }
                    Act::Reveal(p) => { use std::os::windows::process::CommandExt; let _ = std::process::Command::new("explorer.exe").raw_arg(format!("/select,\"{p}\"")).spawn(); }
                    Act::UpdCheck => { let _ = self.upd_tx.send(upd::Cmd::Check); }
                    Act::Update(url, sha) => { let _ = self.upd_tx.send(upd::Cmd::Download(url, sha)); }
                    // the installer closes this copy, installs quietly and starts the new one
                    Act::RunUpdate(p) => { let _ = std::process::Command::new(&p).args(["/S", "--relaunch"]).spawn(); }
                    Act::Repo => { windows::Win32::UI::Shell::ShellExecuteW(None, w!("open"), w!("https://github.com/gandrabols/capsule"), None, None, SW_SHOWNORMAL); }
                    Act::Translate(id, s) => tr::run(self.bus.clone(), id, s),
                    Act::Paste => if let Some(s) = clip_text(self.hit) { self.app.paste(&s); self.dirty = true; },
                    Act::Lock => { let _ = LockWorkStation(); }
                    Act::Theme => { self.app.dark = !self.app.dark; theme_set(self.app.dark); self.dirty = true; }
                    Act::Icons => { desk::toggle_icons(); self.app.cfg.hid_icons = !self.app.icons_on; self.app.cfg.save(); }
                    Act::Autostart(b) => autostart_set(b),
                    Act::Capture => { self.affinity(); if self.app.cfg.visible { self.app.g.backdrop = None; } self.dirty = true; self.sync(); }
                    Act::Save => self.app.cfg.save(),
                    Act::Beep => { let _ = windows::Win32::Media::Audio::PlaySoundW(w!("Notification.Looping.Alarm2"), None, windows::Win32::Media::Audio::SND_ALIAS | windows::Win32::Media::Audio::SND_ASYNC); }
                    Act::CatchKey(a) => keys::catch(a),
                    Act::P2p(c) => { let _ = self.p2p_tx.send(c); }
                    Act::Lan(c) => { let _ = self.lan_tx.send(c); }
                    // the clipboard to a nearby device: copied files go as files, text as a message
                    Act::LanClip(k) => {
                        let f = clip_files(self.hit);
                        if !f.is_empty() { let _ = self.lan_tx.send(lan::Cmd::Send(k, f)); }
                        else if let Some(t) = clip_text(self.hit).filter(|t| !t.trim().is_empty()) { let _ = self.lan_tx.send(lan::Cmd::Text(k, t)); }
                        else { self.app.toast(Toast::Info(icons::CLIPBOARD, "В буфере нет текста или файлов".into()), 2.5); self.dirty = true; }
                    }
                    Act::Sfx(s) => sfx::play(s),
                    // a file from a friend lands in the box, ready to be dragged anywhere
                    Act::ToBox(p) => { self.stash.add(vec![p]); self.stash.restore(); self.st_busy = true; self.save_stash(); }
                    Act::Quit => { self.app.cfg.save(); PostQuitMessage(0); }
                }
            }
        }
    }
    fn copy(&mut self, s: &str) {
        unsafe {
            if OpenClipboard(Some(self.hit)).is_err() { return }
            let _ = EmptyClipboard();
            let w = wide(s);
            if let Ok(h) = GlobalAlloc(GMEM_MOVEABLE, w.len() * 2) { let p = GlobalLock(h) as *mut u16; if !p.is_null() { std::ptr::copy_nonoverlapping(w.as_ptr(), p, w.len()); let _ = GlobalUnlock(h); let _ = SetClipboardData(13, Some(HANDLE(h.0))); } }
            let _ = CloseClipboard();
            self.own_clip = GetClipboardSequenceNumber();
        }
    }
    fn clipboard(&mut self) {
        unsafe {
            // password managers mark their entries, those never get in
            for n in [w!("ExcludeClipboardContentFromMonitorProcessing"), w!("Clipboard Viewer Ignore")] { if IsClipboardFormatAvailable(RegisterClipboardFormatW(n)).is_ok() { return } }
            let hist = RegisterClipboardFormatW(w!("CanIncludeInClipboardHistory"));
            if IsClipboardFormatAvailable(hist).is_ok() && OpenClipboard(Some(self.hit)).is_ok() {
                let deny = GetClipboardData(hist).ok().map(|h| { let g = HGLOBAL(h.0); let p = GlobalLock(g) as *const u32; let d = !p.is_null() && GlobalSize(g) >= 4 && *p == 0; let _ = GlobalUnlock(g); d }).unwrap_or(false);
                let _ = CloseClipboard();
                if deny { return }
            }
            if let Some(s) = clip_text(self.hit) { let s = s.trim_end().to_string(); if !s.trim().is_empty() && s.len() < 200_000 {
                // Ctrl+C twice on the same text: translate it
                if self.grab.is_none() && self.dgrab.is_none() && GetAsyncKeyState(VK_CONTROL.0 as i32) < 0 && GetForegroundWindow() != self.hit {
                    let hit = self.cc.as_ref().map(|(t, p)| { let ms = t.elapsed().as_millis(); (70..700).contains(&ms) && *p == s }).unwrap_or(false);
                    #[cfg(feature = "diag")] diag(&format!("CC {hit} {s:?}"));
                    if hit { self.cc = None; self.app.tr_open(&s); self.acts(); self.dirty = true; } else { self.cc = Some((Instant::now(), s.clone())); }
                }
                // shared clipboard with my own Capsules nearby (password managers never got this far)
                if self.app.cfg.clip_sync { let _ = self.lan_tx.send(lan::Cmd::Clip(s.clone())); }
                self.app.clips.retain(|x| *x != s); self.app.clips.insert(0, s); self.app.clips.truncate(20); self.dirty |= self.app.open; } }
        }
    }
}
impl Ui {
    /// Alt+T: copy the selection of the window in front, then show its translation.
    fn grab_start(&mut self) {
        unsafe {
            let f = GetForegroundWindow();
            if f == self.hit || f.0.is_null() { self.app.tr_open(""); self.acts(); self.dirty = true; return }
            // a key in between keeps the app from opening its menu when Alt is let go
            key(0xE8, false); key(0xE8, true);
            self.grab = Some((Instant::now(), 0, GetClipboardSequenceNumber()));
            SetTimer(Some(self.hit), 7, 15, None);
        }
    }
    fn grab_step(&mut self) {
        unsafe {
            let Some((t, st, seq)) = self.grab else { let _ = KillTimer(Some(self.hit), 7); return };
            let ms = t.elapsed().as_millis();
            match st {
                0 => {
                    let held = keys::held(keys::TRANSLATE);
                    if !held || ms > 900 { for (k, up) in [(VK_CONTROL.0, false), (0x43, false), (0x43, true), (VK_CONTROL.0, true)] { key(k, up); } self.grab = Some((Instant::now(), 1, seq)); }
                }
                1 => if GetClipboardSequenceNumber() != seq { self.grab = Some((Instant::now(), 2, seq)); } else if ms > 450 { self.grab_done(String::new()); },
                _ => if ms > 40 { let s = clip_text(self.hit).unwrap_or_default(); self.grab_done(s); },
            }
        }
    }
    fn grab_done(&mut self, s: String) {
        unsafe { let _ = KillTimer(Some(self.hit), 7); }
        #[cfg(feature = "diag")] diag(&format!("GRAB {s:?}"));
        self.grab = None; self.app.hidden = false;
        self.app.tr_open(&s); self.acts(); self.dirty = true;
    }
}
fn key(vk: u16, up: bool) {
    unsafe {
        let i = INPUT { r#type: INPUT_KEYBOARD, Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: VIRTUAL_KEY(vk), wScan: 0, dwFlags: if up { KEYEVENTF_KEYUP } else { KEYBD_EVENT_FLAGS(0) }, time: 0, dwExtraInfo: 0 } } };
        SendInput(&[i], std::mem::size_of::<INPUT>() as i32);
    }
}
impl Ui {
    /// Alt + D: the selected video link; else, in a browser, the page's own; else the one already copied.
    fn dgrab_start(&mut self) {
        unsafe {
            let f = GetForegroundWindow();
            let prev = clip_text(self.hit).unwrap_or_default();
            if f == self.hit || f.0.is_null() { return self.dgrab_done(dl::find_link(&prev)) }
            self.dgrab = Some((Instant::now(), 0, GetClipboardSequenceNumber(), prev, is_browser(f)));
            SetTimer(Some(self.hit), 13, 15, None);
        }
    }
    fn dgrab_step(&mut self) {
        unsafe {
            let Some((t, st, seq, prev, browser)) = self.dgrab.clone() else { let _ = KillTimer(Some(self.hit), 13); return };
            let ms = t.elapsed().as_millis();
            let copy = || keys::send(&[(VK_CONTROL.0, false), (0x43, false), (0x43, true), (VK_CONTROL.0, true)]);
            let set = |u: &mut Ui, st: u8| { u.dgrab = Some((Instant::now(), st, GetClipboardSequenceNumber(), prev.clone(), browser)); };
            match st {
                // let go of Alt and D first, or the copy would be Ctrl + Alt + C
                0 => { let held = keys::held(keys::DOWNLOAD); if !held || ms > 900 { set(self, 1); self.dgrab.as_mut().unwrap().2 = seq; copy(); } }
                1 => if GetClipboardSequenceNumber() != seq { set(self, 2); } else if ms > 350 { set(self, 3); },
                2 => if ms > 40 { match clip_text(self.hit).as_deref().and_then(dl::find_link) { Some(u) => return self.dgrab_done(Some(u)), None => set(self, 3) } },
                // nothing selected: a browser's address bar holds the page's link
                3 => if browser { keys::send(&[(VK_MENU.0, false), (0x44, false), (0x44, true), (VK_MENU.0, true)]); set(self, 4); } else { return self.dgrab_done(dl::find_link(&prev)) },
                4 => if ms > 160 { set(self, 5); copy(); },
                5 => if GetClipboardSequenceNumber() != seq { set(self, 6); } else if ms > 400 { return self.dgrab_done(dl::find_link(&prev)) },
                _ => if ms > 40 { let u = clip_text(self.hit).as_deref().and_then(dl::find_link).or_else(|| dl::find_link(&prev)); return self.dgrab_done(u) },
            }
        }
    }
    /// Ctrl + Alt: held on their own, the shortcuts show after a second; let go, they close.
    fn cheat_key(&mut self, on: bool) {
        unsafe {
            if on { SetTimer(Some(self.hit), 14, 1000, None); return }
            let _ = KillTimer(Some(self.hit), 14);
        }
        if self.app.cheat.is_some() { self.app.set_open(false); self.acts(); self.dirty = true; }
    }
    /// Right Ctrl: held a moment on its own, Capsule listens; let go, it types what it heard; another key, nothing.
    fn voice_key(&mut self, w: usize) {
        unsafe {
            if w == 1 { SetTimer(Some(self.hit), 15, 300, None); return }
            let _ = KillTimer(Some(self.hit), 15);
        }
        if self.voice_on { let _ = self.voice_tx.send(if w == 0 { voice::Cmd::Stop } else { voice::Cmd::Cancel }); }
    }
    fn voice_go(&mut self) {
        unsafe {
            let _ = KillTimer(Some(self.hit), 15);
            if [VK_LBUTTON, VK_RBUTTON, VK_MBUTTON].iter().any(|v| GetAsyncKeyState(v.0 as i32) < 0) { return }
        }
        if self.voice_on { return }
        self.voice_on = true;
        // speak the language the keyboard is set to in the program in front
        unsafe {
            let f = GetForegroundWindow();
            let t = GetWindowThreadProcessId(f, None);
            let hkl = GetKeyboardLayout(t);
            voice::LANG.store(voice::lang_for((hkl.0 as usize & 0xFFFF) as u16), std::sync::atomic::Ordering::Relaxed);
        }
        let _ = self.voice_tx.send(voice::Cmd::Start);
    }
    fn cheat_show(&mut self) {
        unsafe {
            let _ = KillTimer(Some(self.hit), 14);
            // a click or a drag with Ctrl + Alt is something else
            if [VK_LBUTTON, VK_RBUTTON, VK_MBUTTON].iter().any(|v| GetAsyncKeyState(v.0 as i32) < 0) { return }
            let f = GetForegroundWindow();
            let f = if f == self.hit || f.0.is_null() { self.prev } else { f };
            let (name, groups) = cheat::for_window(f);
            #[cfg(feature = "diag")] diag(&format!("CHEAT {name} {}", groups.len()));
            self.app.hidden = false;
            self.app.cheat_open(name, groups);
        }
        self.acts(); self.dirty = true;
    }
    fn dgrab_done(&mut self, u: Option<String>) {
        #[cfg(feature = "diag")] diag(&format!("DGRAB {u:?}"));
        unsafe { let _ = KillTimer(Some(self.hit), 13); }
        self.dgrab = None; self.app.hidden = false;
        match u { Some(u) => self.app.dl_open(&u), None => self.app.toast(Toast::DlFail("Не нашёл ссылку на видео".into()), 3.) }
        self.acts(); self.dirty = true;
    }
}
/// Chrome, Edge, Firefox and the like: Alt + D there selects the address bar.
fn is_browser(h: HWND) -> bool {
    unsafe {
        let mut pid = 0; GetWindowThreadProcessId(h, Some(&mut pid));
        let Ok(p) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else { return false };
        let mut b = [0u16; 512]; let mut n = b.len() as u32;
        let ok = QueryFullProcessImageNameW(p, PROCESS_NAME_WIN32, PWSTR(b.as_mut_ptr()), &mut n).is_ok();
        let _ = CloseHandle(p);
        if !ok { return false }
        let s = String::from_utf16_lossy(&b[..n as usize]).to_lowercase();
        let exe = s.rsplit('\\').next().unwrap_or("");
        ["chrome.exe", "msedge.exe", "firefox.exe", "opera.exe", "brave.exe", "vivaldi.exe", "browser.exe", "arc.exe", "zen.exe", "librewolf.exe", "waterfox.exe", "floorp.exe", "chromium.exe"].contains(&exe)
    }
}
/// Files copied in Explorer (Ctrl+C on files).
fn clip_files(h: HWND) -> Vec<String> {
    use windows::Win32::UI::Shell::{DragQueryFileW, HDROP};
    unsafe {
        if IsClipboardFormatAvailable(15).is_err() || OpenClipboard(Some(h)).is_err() { return vec![] }
        let mut v = vec![];
        if let Ok(d) = GetClipboardData(15) {
            let hd = HDROP(d.0);
            let n = DragQueryFileW(hd, u32::MAX, None);
            for i in 0..n.min(200) { let mut b = vec![0u16; 1024]; let k = DragQueryFileW(hd, i, Some(&mut b)); if k > 0 { v.push(String::from_utf16_lossy(&b[..k as usize])); } }
        }
        let _ = CloseClipboard();
        v
    }
}
fn clip_text(h: HWND) -> Option<String> {
    unsafe {
        if IsClipboardFormatAvailable(13).is_err() || OpenClipboard(Some(h)).is_err() { return None }
        let r = GetClipboardData(13).ok().and_then(|d| { let g = HGLOBAL(d.0); let p = GlobalLock(g) as *const u16; if p.is_null() { return None } let n = GlobalSize(g) / 2; let v = std::slice::from_raw_parts(p, n); let e = v.iter().position(|c| *c == 0).unwrap_or(n); let s = String::from_utf16_lossy(&v[..e]); let _ = GlobalUnlock(g); Some(s) });
        let _ = CloseClipboard();
        r
    }
}
fn lang_name(l: u16) -> (String, String) {
    let t = [(0x19u16, "RU", "Русский"), (0x09, "EN", "English"), (0x0c, "FR", "Français"), (0x22, "UA", "Українська"), (0x07, "DE", "Deutsch"), (0x0a, "ES", "Español"), (0x15, "PL", "Polski"), (0x01, "AR", "العربية"), (0x10, "IT", "Italiano"), (0x13, "NL", "Nederlands"), (0x1f, "TR", "Türkçe"), (0x3f, "KZ", "Қазақша")];
    if let Some(x) = t.iter().find(|x| x.0 == l & 0x3ff) { return (x.1.into(), x.2.into()) }
    let g = |k: u32| unsafe { let mut b = [0u16; 64]; let n = windows::Win32::Globalization::GetLocaleInfoW(l as u32, k, Some(&mut b)) as usize; String::from_utf16_lossy(&b[..n.saturating_sub(1)]) };
    (g(0x59).to_uppercase(), g(0x4))
}

const RUN_KEY: PCWSTR = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Run");
const THEME: PCWSTR = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize");
fn autostart_get() -> bool { unsafe { RegGetValueW(HKEY_CURRENT_USER, RUN_KEY, WNAME, RRF_RT_REG_SZ, None, None, None).is_ok() } }
fn autostart_set(on: bool) {
    unsafe {
        if on {
            let p = std::env::current_exe().map(|p| p.to_string_lossy().to_string()).unwrap_or_default();
            let v = wide(&format!("\"{p}\""));
            let _ = RegSetKeyValueW(HKEY_CURRENT_USER, RUN_KEY, WNAME, REG_SZ.0, Some(v.as_ptr() as *const _), (v.len() * 2) as u32);
        } else { let _ = RegDeleteKeyValueW(HKEY_CURRENT_USER, RUN_KEY, WNAME); }
    }
}
fn theme_dark() -> bool { unsafe { let mut v = 1u32; let mut n = 4u32; let _ = RegGetValueW(HKEY_CURRENT_USER, THEME, w!("AppsUseLightTheme"), RRF_RT_REG_DWORD, None, Some(&mut v as *mut _ as *mut _), Some(&mut n)); v == 0 } }
fn theme_set(dark: bool) {
    unsafe {
        let v: u32 = if dark { 0 } else { 1 };
        for k in [w!("AppsUseLightTheme"), w!("SystemUsesLightTheme")] { let _ = RegSetKeyValueW(HKEY_CURRENT_USER, THEME, k, REG_DWORD.0, Some(&v as *const _ as *const _), 4); }
        std::thread::spawn(|| { let s = wide("ImmersiveColorSet"); SendMessageTimeoutW(HWND_BROADCAST, WM_SETTINGCHANGE, WPARAM(0), LPARAM(s.as_ptr() as isize), SMTO_ABORTIFHUNG, 300, None); });
    }
}

extern "system" fn view_proc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT { unsafe { match m { WM_NCHITTEST => LRESULT(HTTRANSPARENT as isize), WM_PAINT => { let _ = ValidateRect(Some(h), None); LRESULT(0) } _ => DefWindowProcW(h, m, w, l) } } }

extern "system" fn proc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    unsafe {
        let Some(u) = ui() else { return DefWindowProcW(h, m, w, l) };
        let pos = |l: LPARAM| ((l.0 & 0xffff) as i16 as i32, ((l.0 >> 16) & 0xffff) as i16 as i32);
        let local = |u: &Ui, p: (i32, i32)| ((p.0 + u.rect.0 - u.vx) as f32 / u.scale, (p.1 + u.rect.1) as f32 / u.scale);
        match m {
            WM_WAKE => {}
            WM_TIMER => { match w.0 { 16 => u.side_poll(), 7 => u.grab_step(), 9 => u.probe_tick(), 13 => u.dgrab_step(), 14 => u.cheat_show(), 15 => u.voice_go(), _ => u.tick_modal() } }
            keys::WM_HOLD if w.0 >> 4 == keys::CHEAT => u.cheat_key(w.0 & 15 == 1),
            keys::WM_HOLD if w.0 >> 4 == keys::VOICE => u.voice_key(w.0 & 15),
            stash::WM_PROBE => u.probe_ok(),
            // screen edges: 9 the pointer is near one, 1 a file arrived on the strip, 2 it left, 3 it was let go there
            side::WM_SIDE => u.side_msg(w.0),
            WM_MOUSEMOVE => {
                if !u.track { u.track = true; let mut t = TRACKMOUSEEVENT { cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: h, dwHoverTime: 0 }; let _ = TrackMouseEvent(&mut t); u.app.mouse_in(true); }
                let p = local(u, pos(l)); if p != u.app.inp.m { u.app.inp.m = p; u.dirty = true; }
            }
            WM_MOUSELEAVE => { u.track = false; if !u.app.inp.down { u.app.mouse_in(false); } u.dirty = true; }
            WM_LBUTTONDOWN => { #[cfg(feature = "diag")] diag(&format!("down {:?}", pos(l))); if u.app.open && GetForegroundWindow() != h { let _ = SetForegroundWindow(h); } SetCapture(h); u.app.inp.m = local(u, pos(l)); u.app.inp.down = true; u.app.inp.press = true; u.app.inp.own = true; u.app.inp.press_at = u.app.inp.m; u.dirty = true; }
            WM_LBUTTONUP => { #[cfg(feature = "diag")] diag(&format!("up {:?}", pos(l))); let _ = ReleaseCapture(); u.app.inp.m = local(u, pos(l)); u.app.inp.down = false; u.app.inp.release = true; if !u.track { u.app.mouse_in(u.app.rect().has(u.app.inp.m)); } u.dirty = true; }
            WM_CAPTURECHANGED => { u.app.inp.down = false; }
            WM_RBUTTONUP => { if u.app.open { u.app.inp.m = local(u, pos(l)); u.app.inp.rclick = true; } else { u.app.set_open(true); u.app.go(Tab::Set); } u.dirty = true; }
            WM_MOUSEWHEEL => { u.app.inp.wheel += ((w.0 >> 16) & 0xffff) as i16 as f32 / 120.; u.dirty = true; }
            WM_MOUSEACTIVATE => return LRESULT(MA_NOACTIVATE as isize),
            WM_SETCURSOR => { let c = match u.app.cursor { 1 => IDC_HAND, 2 => IDC_IBEAM, _ => IDC_ARROW }; if let Ok(c) = LoadCursorW(None, c) { SetCursor(Some(c)); } return LRESULT(1) }
            #[cfg(feature = "diag")]
            WM_KEYDOWN if { diag(&format!("key {}", w.0)); false } => {}
            WM_KEYDOWN | WM_SYSKEYDOWN if [0x1B, 9, 0x0D, 0x25, 0x26, 0x27, 0x28, 0x24, 0x23, 0x2E].contains(&w.0) => {
                // Shift and Ctrl ride along: 0x100 Shift (select), 0x200 Ctrl (by words)
                let down = |k: VIRTUAL_KEY| GetKeyState(k.0 as i32) < 0;
                let k = w.0 as u16 | if down(VK_SHIFT) { 0x100 } else { 0 } | if down(VK_CONTROL) { 0x200 } else { 0 };
                u.app.inp.keys.push(k); u.dirty = true;
            }
            WM_CHAR => {
                let c = w.0 as u32;
                if !(c == 9 || c == 13 || c == 27) { if (0xD800..0xE000).contains(&c) { return LRESULT(0) } if let Some(c) = char::from_u32(c) { u.app.inp.chars.push(c); u.dirty = true; } }
            }
            WM_ACTIVATE => {
                // Windows may take the focus for a moment and give it to nobody; only a real other window closes the panel
                let f = GetForegroundWindow();
                if w.0 & 0xffff != 0 { u.focused = true; } else if u.app.open && !u.modal && !u.app.keep && real(f) && f != h { #[cfg(feature = "diag")] diag("CLOSE activate"); u.app.set_open(false); u.dirty = true; }
            }
            keys::WM_ACT if w.0 == keys::TRANSLATE => u.grab_start(),
            keys::WM_ACT if w.0 == keys::DOWNLOAD => u.dgrab_start(),
            keys::WM_CAUGHT => { u.app.key_caught(w.0 as u32); for (i, b) in u.app.cfg.keys.iter().enumerate() { keys::set(i, *b); } u.app.cfg.save(); u.dirty = true; }
            keys::WM_ACT | WM_SHOWUP => { u.app.hidden = false; let o = m == WM_SHOWUP || !u.app.open; u.app.set_open(o); u.acts(); u.dirty = true; }
            stash::WM_SHAKE => u.shake(),
            stash::WM_BTNUP => { u.side_poll(); #[cfg(feature = "diag")] diag(&format!("btnup shown {} n {} over {}", u.stash.shown, u.stash.items.len(), u.stash.over)); if u.stash.shown && u.stash.items.is_empty() { u.stash.hide_at = Some(Instant::now() + std::time::Duration::from_millis(450)); } }
            WM_CLIPBOARDUPDATE => { if GetClipboardSequenceNumber() != u.own_clip || u.own_clip == 0 { u.clipboard(); } }
            WM_DESK => { desk::watch_free(w, l); if let Some(d) = &u.app.l.desk { let _ = d.send(desk::Cmd::Refresh); } }
            WM_DISPLAYCHANGE | WM_DPICHANGED => { u.rebuild(); }
            WM_PAINT => { let _ = ValidateRect(Some(h), None); }
            WM_ERASEBKGND => return LRESULT(1),
            WM_CLOSE | WM_ENDSESSION => { u.app.cfg.save(); if m == WM_CLOSE { PostQuitMessage(0); } }
            _ => return DefWindowProcW(h, m, w, l),
        }
        LRESULT(0)
    }
}
impl Ui {
    /// Keeps animations alive while a system menu or a drag owns the message loop.
    fn tick_modal(&mut self) {
        if !self.modal && !self.stash.out { return }
        while let Ok(e) = self.rx.try_recv() { if self.app.event(e) { self.dirty = true; } }
        // a file on its way out of the box may be heading for the island
        if self.stash.out { self.edge(); self.sync(); }
        if self.dirty || self.app.animating() { let a = std::mem::take(&mut self.app.acts); self.dirty = false; let _ = self.app.frame(1. / 60.); self.app.acts = a; }
    }
}

/// Brings back the Windows taskbar that the 2.x dock hid, with the auto-hide state it had before.
fn taskbar_back() {
    use windows::Win32::UI::Shell::*;
    unsafe {
        let Ok(t) = FindWindowW(w!("Shell_TrayWnd"), None) else { return };
        if t.0.is_null() { return }
        let d = std::path::PathBuf::from(std::env::var("APPDATA").unwrap_or(".".into()));
        let p = [d.join(NAME), d.join("Fuckin Island")].into_iter().map(|x| x.join("config.json")).find(|x| x.exists()).unwrap_or_else(|| d.join(NAME).join("config.json"));
        let st = std::fs::read_to_string(&p).ok().and_then(|s| serde_json::from_str::<serde_json::Value>(&s).ok()).and_then(|v| v["tb_state"].as_u64());
        if let Some(st) = st {
            let mut a = APPBARDATA { cbSize: std::mem::size_of::<APPBARDATA>() as u32, hWnd: t, lParam: LPARAM((st as u32 & ABS_AUTOHIDE) as isize), ..Default::default() };
            SHAppBarMessage(ABM_SETSTATE, &mut a);
            // forget it, so a later change by the user is left alone
            if let Ok(s) = std::fs::read_to_string(&p) { if let Ok(mut v) = serde_json::from_str::<serde_json::Value>(&s) { if let Some(o) = v.as_object_mut() { for k in ["tb_state", "taskbar", "dock_hide"] { o.remove(k); } } let _ = std::fs::write(&p, v.to_string()); } }
        }
        if !IsWindowVisible(t).as_bool() { let _ = ShowWindow(t, SW_SHOW); }
    }
}

extern "system" fn probe_proc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    unsafe { if m == WM_MOUSEACTIVATE { return LRESULT(MA_NOACTIVATE as isize) } DefWindowProcW(h, m, w, l) }
}
