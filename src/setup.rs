// Capsule's own installer (and uninstaller): the same glass as the island, one small window.
#![windows_subsystem = "windows"]
#[path = "gfx.rs"] mod gfx;
#[path = "icons.rs"] mod icons;

use gfx::*;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering::Relaxed};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::Com::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Registry::*;
use windows::Win32::UI::Controls::WM_MOUSELEAVE;
use windows::Win32::UI::HiDpi::*;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;

const APP: &str = "Capsule";
const OLD: &str = "Fuckin Island";
const VER: &str = env!("CARGO_PKG_VERSION");
static PAYLOAD: &[u8] = include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/target/payload/capsule.z"));
static LOGO: &[u8] = include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/target/payload/logo.bgra"));
static LICENSES: &[u8] = include_bytes!("../installer/Licenses.txt");
const UNKEY: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\";
const RUNKEY: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Run";

// window and card, in DIPs
const WW: f32 = 600.;
const WH: f32 = 470.;
const CW: f32 = 460.;
const T1: Col = white(0.95);
const T2: Col = white(0.62);
const T3: Col = white(0.40);

fn wide(s: &str) -> Vec<u16> { s.encode_utf16().chain(Some(0)).collect() }
fn mix(a: f32, b: f32, t: f32) -> f32 { a + (b - a) * t }
fn sm(a: f32, b: f32, x: f32) -> f32 { let t = ((x - a) / (b - a)).clamp(0., 1.); t * t * (3. - 2. * t) }

// ---------------------------------------------------------------- words
#[derive(Clone, Copy, PartialEq)]
enum Lang { Ru, En, Fr }
static mut LANG: Lang = Lang::Ru;
fn t(k: &str) -> &'static str {
    let l = unsafe { LANG };
    let v: [&str; 3] = match k {
        "title" => ["Стеклянный остров для Windows", "A glass island for Windows", "Un îlot de verre pour Windows"],
        "sub" => ["Плеер, рабочий стол, быстрый перевод, таймер и контейнер для файлов — в одной капсуле у верхнего края экрана.", "Player, desktop, quick translation, timer and a box for files — in one capsule at the top of the screen.", "Lecteur, bureau, traduction rapide, minuteur et boîte à fichiers — dans une capsule en haut de l'écran."],
        "upd" => ["Обновление до версии", "Update to version", "Mise à jour vers la version"],
        "desk" => ["Ярлык на рабочем столе", "Desktop shortcut", "Raccourci sur le bureau"],
        "auto" => ["Запускать вместе с Windows", "Start with Windows", "Démarrer avec Windows"],
        "install" => ["Установить", "Install", "Installer"],
        "update" => ["Обновить", "Update", "Mettre à jour"],
        "note" => ["Без прав администратора · версия", "No administrator rights · version", "Sans droits d'administrateur · version"],
        "working" => ["Устанавливаю…", "Installing…", "Installation…"],
        "s_close" => ["Закрываю открытую программу", "Closing the running app", "Fermeture du programme"],
        "s_copy" => ["Копирую файлы", "Copying files", "Copie des fichiers"],
        "s_links" => ["Создаю ярлыки", "Creating shortcuts", "Création des raccourcis"],
        "s_done" => ["Почти всё", "Almost there", "Presque fini"],
        "done" => ["Готово", "Done", "Terminé"],
        "done_x" => ["Капсула спрятана за верхним краем экрана. Подведи мышь к верху по центру или нажми Alt + Q.", "The capsule hides behind the top edge of the screen. Move the mouse to the top centre or press Alt + Q.", "La capsule se cache derrière le bord supérieur de l'écran. Amenez la souris en haut, au centre, ou appuyez sur Alt + Q."],
        "open" => ["Открыть Capsule", "Open Capsule", "Ouvrir Capsule"],
        "close" => ["Закрыть", "Close", "Fermer"],
        "fail" => ["Не получилось", "Something went wrong", "Un problème est survenu"],
        "retry" => ["Повторить", "Try again", "Réessayer"],
        "busy" => ["Не получилось заменить файл программы. Закрой Capsule и попробуй ещё раз.", "Could not replace the program file. Close Capsule and try again.", "Impossible de remplacer le programme. Fermez Capsule et réessayez."],
        "u_title" => ["Удалить Capsule?", "Remove Capsule?", "Supprimer Capsule ?"],
        "u_sub" => ["Программа и её ярлыки будут удалены. Твои файлы на рабочем столе и на полке останутся на месте.", "The program and its shortcuts will be removed. Your files on the desktop and on the shelf stay where they are.", "Le programme et ses raccourcis seront supprimés. Vos fichiers sur le bureau et l'étagère restent en place."],
        "u_wipe" => ["Удалить и настройки с заметками", "Also remove settings and notes", "Supprimer aussi réglages et notes"],
        "remove" => ["Удалить", "Remove", "Supprimer"],
        "cancel" => ["Отмена", "Cancel", "Annuler"],
        "u_working" => ["Удаляю…", "Removing…", "Suppression…"],
        "u_done" => ["Capsule удалён", "Capsule is removed", "Capsule est supprimé"],
        "u_done_x" => ["Всё убрано, панель задач и значки на месте.", "All cleaned up, the taskbar and icons are back.", "Tout est nettoyé, la barre des tâches et les icônes sont revenues."],
        "win_t" => ["Установка Capsule", "Capsule Setup", "Installation de Capsule"],
        _ => ["", "", ""],
    };
    v[match l { Lang::Ru => 0, Lang::En => 1, Lang::Fr => 2 }]
}

// ---------------------------------------------------------------- places
fn known(id: &GUID) -> PathBuf { unsafe { SHGetKnownFolderPath(id, KF_FLAG_DEFAULT, None).ok().and_then(|p| { let s = p.to_string().ok(); CoTaskMemFree(Some(p.0 as *const _)); s }).map(PathBuf::from).unwrap_or_default() } }
fn programs_dir() -> PathBuf { PathBuf::from(std::env::var("LOCALAPPDATA").unwrap_or_default()).join("Programs") }
fn install_dir() -> PathBuf { programs_dir().join(APP) }
fn exe_in(d: &Path) -> PathBuf { d.join(format!("{APP}.exe")) }

fn reg_set(key: &str, name: &str, v: &str) { unsafe { let (k, n, w) = (wide(key), wide(name), wide(v)); let _ = RegSetKeyValueW(HKEY_CURRENT_USER, PCWSTR(k.as_ptr()), PCWSTR(n.as_ptr()), REG_SZ.0, Some(w.as_ptr() as *const _), (w.len() * 2) as u32); } }
fn reg_dword(key: &str, name: &str, v: u32) { unsafe { let (k, n) = (wide(key), wide(name)); let _ = RegSetKeyValueW(HKEY_CURRENT_USER, PCWSTR(k.as_ptr()), PCWSTR(n.as_ptr()), REG_DWORD.0, Some(&v as *const u32 as *const _), 4); } }
fn reg_get(key: &str, name: &str) -> Option<String> {
    unsafe {
        let (k, n) = (wide(key), wide(name));
        let mut buf = [0u16; 1024]; let mut sz = (buf.len() * 2) as u32;
        if RegGetValueW(HKEY_CURRENT_USER, PCWSTR(k.as_ptr()), PCWSTR(n.as_ptr()), RRF_RT_REG_SZ, None, Some(buf.as_mut_ptr() as *mut _), Some(&mut sz)).is_err() { return None }
        let len = (sz as usize / 2).saturating_sub(1); Some(String::from_utf16_lossy(&buf[..len]))
    }
}
fn reg_del_value(key: &str, name: &str) { unsafe { let (k, n) = (wide(key), wide(name)); let _ = RegDeleteKeyValueW(HKEY_CURRENT_USER, PCWSTR(k.as_ptr()), PCWSTR(n.as_ptr())); } }
fn reg_del_key(key: &str) { unsafe { let k = wide(key); let _ = RegDeleteTreeW(HKEY_CURRENT_USER, PCWSTR(k.as_ptr())); let _ = RegDeleteKeyW(HKEY_CURRENT_USER, PCWSTR(k.as_ptr())); } }

fn shortcut(lnk: &Path, target: &Path) -> Result<()> {
    unsafe {
        let l: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
        let (tg, dir) = (wide(&target.to_string_lossy()), wide(&target.parent().unwrap_or(Path::new("")).to_string_lossy()));
        l.SetPath(PCWSTR(tg.as_ptr()))?;
        l.SetWorkingDirectory(PCWSTR(dir.as_ptr()))?;
        l.SetIconLocation(PCWSTR(tg.as_ptr()), 0)?;
        let pf: IPersistFile = l.cast()?;
        let p = wide(&lnk.to_string_lossy());
        pf.Save(PCWSTR(p.as_ptr()), true)
    }
}

/// Asks a running Capsule (or the same program under its old name) to save and quit.
fn close_app() {
    unsafe {
        for _ in 0..30 {
            let Ok(h) = FindWindowW(w!("OstrovInput"), None) else { break };
            if h.0.is_null() { break }
            let _ = SendMessageTimeoutW(h, WM_CLOSE, WPARAM(0), LPARAM(0), SMTO_ABORTIFHUNG, 2000, None);
            std::thread::sleep(Duration::from_millis(200));
        }
        std::thread::sleep(Duration::from_millis(350));
    }
}
fn write_retry(p: &Path, b: &[u8]) -> std::io::Result<()> {
    let mut last = Ok(());
    for _ in 0..15 { last = std::fs::write(p, b); if last.is_ok() { return last } std::thread::sleep(Duration::from_millis(300)); }
    last
}

// ---------------------------------------------------------------- the work itself
#[derive(Clone)]
struct Job { desk: bool, auto: bool, wipe: bool, dir: PathBuf }
type Done = Arc<Mutex<Option<std::result::Result<(), String>>>>;

fn install(j: &Job, step: &AtomicU32) -> std::result::Result<(), String> {
    let pause = |ms: u64| std::thread::sleep(Duration::from_millis(ms));
    step.store(1, Relaxed);
    close_app(); pause(250);
    step.store(2, Relaxed);
    let dir = install_dir();
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let exe = miniz_oxide::inflate::decompress_to_vec_zlib(PAYLOAD).map_err(|_| "payload".to_string())?;
    let tmp = dir.join(format!("{APP}.new"));
    std::fs::write(&tmp, &exe).map_err(|e| e.to_string())?;
    let target = exe_in(&dir);
    let mut ok = false;
    for _ in 0..15 { if std::fs::rename(&tmp, &target).is_ok() { ok = true; break } let _ = std::fs::remove_file(&target); std::thread::sleep(Duration::from_millis(300)); }
    if !ok { let _ = std::fs::remove_file(&tmp); return Err(t("busy").into()) }
    let _ = write_retry(&dir.join("Licenses.txt"), LICENSES);
    // the uninstaller is this very program
    if let Ok(me) = std::env::current_exe() { if me.parent() != Some(dir.as_path()) { let _ = std::fs::copy(&me, dir.join("Uninstall.exe")); } }
    pause(300);
    step.store(3, Relaxed);
    let start = known(&FOLDERID_Programs); let desk = known(&FOLDERID_Desktop);
    let _ = shortcut(&start.join(format!("{APP}.lnk")), &target);
    let dl = desk.join(format!("{APP}.lnk"));
    if j.desk { let _ = shortcut(&dl, &target); } else { let _ = std::fs::remove_file(&dl); }
    let q = format!("\"{}\"", target.display());
    if j.auto { reg_set(RUNKEY, APP, &q); } else { reg_del_value(RUNKEY, APP); }
    let k = format!("{UNKEY}{APP}");
    let un = dir.join("Uninstall.exe");
    reg_set(&k, "DisplayName", APP); reg_set(&k, "DisplayVersion", VER); reg_set(&k, "Publisher", APP);
    reg_set(&k, "DisplayIcon", &target.to_string_lossy()); reg_set(&k, "InstallLocation", &dir.to_string_lossy());
    reg_set(&k, "UninstallString", &format!("\"{}\" --uninstall", un.display())); reg_set(&k, "QuietUninstallString", &format!("\"{}\" --uninstall /S", un.display()));
    reg_dword(&k, "EstimatedSize", (exe.len() / 1024 + 200) as u32); reg_dword(&k, "NoModify", 1); reg_dword(&k, "NoRepair", 1);
    // the same program under its old name goes away; its settings are taken over by Capsule itself
    let od = programs_dir().join(OLD);
    for f in [format!("{OLD}.exe"), "Licenses.txt".into(), "Uninstall.exe".into()] { let _ = std::fs::remove_file(od.join(f)); }
    let _ = std::fs::remove_dir(&od);
    let _ = std::fs::remove_file(start.join(format!("{OLD}.lnk"))); let _ = std::fs::remove_file(desk.join(format!("{OLD}.lnk")));
    reg_del_key(&format!("{UNKEY}{OLD}")); reg_del_value(RUNKEY, OLD);
    unsafe { SHChangeNotify(SHCNE_ASSOCCHANGED, SHCNF_IDLIST, None, None); }
    pause(250);
    step.store(4, Relaxed);
    pause(250);
    Ok(())
}

fn uninstall(j: &Job, step: &AtomicU32) -> std::result::Result<(), String> {
    let pause = |ms: u64| std::thread::sleep(Duration::from_millis(ms));
    step.store(1, Relaxed);
    close_app();
    let target = exe_in(&j.dir);
    // the desktop icons and the taskbar come back the way they were
    if target.exists() { use std::os::windows::process::CommandExt; let _ = std::process::Command::new(&target).arg("--restore-icons").creation_flags(0x0800_0000).status(); }
    pause(200);
    step.store(2, Relaxed);
    for f in [format!("{APP}.exe"), format!("{APP}.new"), "Licenses.txt".into(), "Uninstall.exe".into()] { let p = j.dir.join(f); for _ in 0..10 { if std::fs::remove_file(&p).is_ok() || !p.exists() { break } std::thread::sleep(Duration::from_millis(250)); } }
    let _ = std::fs::remove_dir(&j.dir);
    pause(250);
    step.store(3, Relaxed);
    let _ = std::fs::remove_file(known(&FOLDERID_Programs).join(format!("{APP}.lnk")));
    let _ = std::fs::remove_file(known(&FOLDERID_Desktop).join(format!("{APP}.lnk")));
    reg_del_value(RUNKEY, APP);
    reg_del_key(&format!("{UNKEY}{APP}"));
    if j.wipe { let _ = std::fs::remove_dir_all(PathBuf::from(std::env::var("APPDATA").unwrap_or_default()).join(APP)); }
    unsafe { SHChangeNotify(SHCNE_ASSOCCHANGED, SHCNF_IDLIST, None, None); }
    pause(250);
    step.store(4, Relaxed);
    pause(200);
    Ok(())
}

// ---------------------------------------------------------------- the window
#[derive(Clone, Copy, PartialEq, Debug)]
enum Page { Welcome, Work, Done, Fail, UWelcome, UWork, UDone }

#[derive(Clone, Copy)]
struct Spring { v: f32, vel: f32, t: f32, resp: f32, damp: f32 }
impl Spring {
    fn new(v: f32, resp: f32, damp: f32) -> Spring { Spring { v, vel: 0., t: v, resp, damp } }
    fn step(&mut self, dt: f32) -> bool {
        let n = (dt / 0.004).ceil().max(1.) as i32; let h = dt / n as f32; let w0 = std::f32::consts::TAU / self.resp;
        for _ in 0..n { let a = w0 * w0 * (self.t - self.v) - 2. * self.damp * w0 * self.vel; self.vel += a * h; self.v += self.vel * h; }
        if (self.v - self.t).abs() < 0.0005 && self.vel.abs() < 0.002 { self.v = self.t; self.vel = 0.; false } else { true }
    }
}

struct Ui {
    hwnd: HWND, g: Option<Gfx>, s: f32, logo: Option<windows::Win32::Graphics::Direct2D::ID2D1Bitmap1>,
    page: Page, prev: Page, pt: f32, morph: Spring, ch: Spring, prog: f32, check: Spring,
    m: (f32, f32), inside: bool, down: bool, press: bool, release: bool, active: u64, anim: HashMap<u64, f32>,
    job: Job, step: Arc<AtomicU32>, done: Done, work_at: Instant, quitting: bool, upgrade: bool,
    t: f32, last: Instant, back_at: Instant, busy: bool, keys: Vec<u16>, fail: String,
}

fn id(n: &str, i: usize) -> u64 { let mut h = 1469598103934665603u64; for b in n.bytes() { h = (h ^ b as u64).wrapping_mul(1099511628211); } h ^ (i as u64 + 1).wrapping_mul(0x9E3779B97F4A7C15) }

impl Ui {
    fn page_h(p: Page) -> f32 { match p { Page::Welcome => 392., Page::Work | Page::UWork => 196., Page::Done => 290., Page::Fail => 270., Page::UWelcome => 322., Page::UDone => 250. } }
    fn card(&self) -> R {
        let k = sm(0., 1., self.morph.v.clamp(0., 1.2).min(1.));
        let full = r(WW / 2. - CW / 2., WH / 2. - self.ch.v / 2., CW, self.ch.v);
        let pill = r(WW / 2. - 116., WH / 2. - 33., 232., 66.);
        let a = pill; let b = full;
        let m = self.morph.v.max(0.);
        let _ = k;
        r(mix(a.x, b.x, m), mix(a.y, b.y, m), mix(a.w, b.w, m), mix(a.h, b.h, m))
    }
    fn go(&mut self, p: Page) { if p == self.page { return } dbg(&format!("page {:?} -> {:?}", self.page, p)); self.prev = self.page; self.page = p; self.pt = 0.; self.ch.t = Ui::page_h(p); self.busy = true; }
    fn ease(&mut self, k: u64, to: f32, sp: f32, dt: f32) -> f32 {
        let e = self.anim.entry(k).or_insert(to);
        *e += (to - *e) * (1. - (-dt * sp).exp());
        if (*e - to).abs() > 0.003 { self.busy = true; } else { *e = to; }
        *e
    }
    /// hover, press, click for a rectangle
    fn hit(&mut self, k: u64, a: R, dt: f32) -> (f32, f32, bool) {
        let over = self.inside && a.has(self.m) && !self.quitting;
        if over && self.press { self.active = k; }
        let click = over && self.release && self.active == k;
        let h = self.ease(k, if over { 1. } else { 0. }, 16., dt);
        let p = self.ease(k ^ 0x55, if over && self.down && self.active == k { 1. } else { 0. }, 24., dt);
        (h, p, click)
    }
    fn button(&mut self, n: &str, a: R, label: &str, kind: u8, dt: f32) -> bool {
        let (h, p, c) = self.hit(id(n, 0), a, dt);
        let g = self.g.as_mut().unwrap();
        let k = 1. - 0.03 * p;
        let a2 = r(a.cx() - a.w * k / 2., a.cy() - a.h * k / 2., a.w * k, a.h * k);
        match kind {
            0 => { g.rrect(a2, a2.h / 2., T1.a(0.9 + 0.1 * h)); g.text(label, a2, F::Semi, 14., rgb(0x15161A), Al::C); }
            1 => { g.rrect(a2, a2.h / 2., white(0.10 + 0.07 * h)); g.rline(a2, a2.h / 2., white(0.08), 1.); g.text(label, a2, F::Med, 14., T1, Al::C); }
            _ => { g.rrect(a2, a2.h / 2., rgb(0xFF453A).a(0.30 + 0.16 * h)); g.text(label, a2, F::Semi, 14., rgb(0xFFB4AE), Al::C); }
        }
        c
    }
    fn toggle(&mut self, n: &str, x: f32, y: f32, on: bool, dt: f32) -> bool {
        let a = r(x, y, 46., 28.);
        let (_, p, c) = self.hit(id(n, 0), a, dt);
        let tt = self.ease(id(n, 1), if on { 1. } else { 0. }, 18., dt);
        let g = self.g.as_mut().unwrap();
        g.rrect(a, 14., white(0.18)); g.rrect(a, 14., rgb(0x34C759).a(tt));
        let w = 24. + 4. * p;
        g.rrect(r(mix(x + 2., x + 44. - w, tt), y + 2., w, 24.), 12., white(1.));
        c
    }
    /// The screen behind the window, blurred by the glass (the window itself is left out of the picture).
    fn backdrop(&mut self) {
        self.back_at = Instant::now();
        let Some(g) = self.g.as_mut() else { return };
        unsafe {
            let mut rc = RECT::default(); let _ = GetWindowRect(self.hwnd, &mut rc);
            let (w, h) = (g.w as i32, g.h as i32);
            let sdc = GetDC(None); let mdc = CreateCompatibleDC(Some(sdc));
            let bi = BITMAPINFO { bmiHeader: BITMAPINFOHEADER { biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32, biWidth: w, biHeight: -h, biPlanes: 1, biBitCount: 32, biCompression: BI_RGB.0, ..Default::default() }, ..Default::default() };
            let mut bits = std::ptr::null_mut();
            if let Ok(bmp) = CreateDIBSection(Some(mdc), &bi, DIB_RGB_COLORS, &mut bits, None, 0) {
                let old = SelectObject(mdc, bmp.into());
                let _ = BitBlt(mdc, 0, 0, w, h, Some(sdc), rc.left, rc.top, SRCCOPY | CAPTUREBLT);
                let mut px = std::slice::from_raw_parts(bits as *const u8, (w * h * 4) as usize).to_vec();
                for a in px.iter_mut().skip(3).step_by(4) { *a = 255; }
                if g.set_backdrop_pixels(w as u32, h as u32, &px).is_ok() { g.blur(); }
                SelectObject(mdc, old); let _ = DeleteObject(bmp.into());
            }
            let _ = DeleteDC(mdc); ReleaseDC(None, sdc);
        }
    }
    fn start_work(&mut self) {
        let uninst = matches!(self.page, Page::UWelcome);
        self.go(if uninst { Page::UWork } else { Page::Work });
        self.step.store(0, Relaxed); *self.done.lock().unwrap() = None; self.prog = 0.; self.work_at = Instant::now();
        let (j, st, d) = (self.job.clone(), self.step.clone(), self.done.clone());
        std::thread::spawn(move || {
            unsafe { let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED); }
            let r = if uninst { uninstall(&j, &st) } else { install(&j, &st) };
            *d.lock().unwrap() = Some(r);
        });
    }
    fn quit(&mut self) { if !self.quitting { self.quitting = true; self.morph.t = -0.08; self.ch.t = Ui::page_h(self.page); self.busy = true; } }

    fn frame(&mut self) -> bool {
        let dt = self.last.elapsed().as_secs_f32().clamp(0.001, 0.05); self.last = Instant::now(); self.t += dt;
        self.busy = false;
        for s in [&mut self.morph, &mut self.ch, &mut self.check] { self.busy |= s.step(dt); }
        if self.pt < 1. { self.pt = (self.pt + dt / 0.32).min(1.); self.busy = true; }
        // work in progress: follow the steps smoothly, finish when the worker is done
        if matches!(self.page, Page::Work | Page::UWork) {
            self.busy = true;
            let st = self.step.load(Relaxed) as f32;
            let to = (st / 4.).min(1.);
            self.prog += (to - self.prog) * (1. - (-dt * 5.).exp());
            let res = self.done.lock().unwrap().clone();
            if let Some(r) = res {
                if self.prog > 0.97 && self.work_at.elapsed() > Duration::from_millis(1100) {
                    match r { Ok(()) => { self.go(if self.page == Page::UWork { Page::UDone } else { Page::Done }); self.check = Spring::new(0., 0.42, 0.5); self.check.t = 1.; } Err(e) => { self.fail = e; self.go(Page::Fail); } }
                }
                if res_is_err(&self.done) { self.prog = self.prog.max(0.98); }
            }
        }
        if self.quitting && self.morph.v < 0.02 { return false }
        if !self.quitting && self.back_at.elapsed() > Duration::from_millis(1500) { self.backdrop(); }
        self.draw(dt);
        self.press = false; self.release = false;
        true
    }

    fn draw(&mut self, dt: f32) {
        let rc = self.card();
        let m = self.morph.v.clamp(0., 1.);
        let light = self.ease(1, if self.inside { 1. } else { 0. }, 9., dt);
        let Some(g) = self.g.as_mut() else { return };
        let s = g.s; let has = g.backdrop.is_some();
        let rad = mix(rc.h / 2., 30., sm(0., 0.6, m)).min(rc.h / 2.);
        let gl = Glass {
            dens: [mix(0.3, 1., m), mix(0.64, 0.78, m), if has { 1. } else { 0.88 }, 0.],
            win: [g.w as f32, g.h as f32, s, (self.t * 60.) as u32 as f32 % 64.],
            r0: [rc.cx() * s, rc.cy() * s, rc.w / 2. * s, rc.h / 2. * s],
            r1: [rad * s, 0., 0., 0.],
            tint: [0.035, 0.038, 0.05, if has { mix(0.6, 0.56, m) } else { 0.82 }],
            accent: [0.8, 0.85, 1., 0.],
            p: [mix(0.4, 1., m), mix(20., 34., m) * s, self.m.0 * s, self.m.1 * s],
            q: [light, 10. * s, 1., if has { 1. } else { 0. }],
            quad: [0., 0., g.w as f32, g.h as f32],
            ..Default::default()
        };
        g.begin(&gl);
        // the logo: the whole capsule at first, then it settles into the header
        if let Some(b) = self.logo.clone() {
            let k = sm(0.05, 0.95, m);
            let lh = mix(56., 30., k); let lw = lh * 333. / 94.;
            let lx = mix(rc.cx() - lw / 2., rc.x + 24., k); let ly = mix(rc.cy() - lh / 2., rc.y + 22., k);
            g.image(&b, r(lx, ly, lw, lh), 0., false, 1.);
        }
        let ca = sm(0.55, 1., m);
        if ca <= 0.01 { let _ = g.end(); return }
        // close button
        let xr = r(rc.right() - 50., rc.y + 18., 34., 34.);
        let (xh, _, xc) = self.hit(id("x", 0), xr, dt);
        let busy_page = matches!(self.page, Page::Work | Page::UWork);
        { let g = self.g.as_mut().unwrap(); g.op = ca * if busy_page { 0.3 } else { 1. }; g.circle(xr.cx(), xr.cy(), 16., white(0.10 * xh)); g.icon(icons::X, xr.cx(), xr.cy(), 15., T2, 1.8, false); g.op = 1.; }
        if xc && !busy_page { self.quit(); }
        // the page, fading in after a change
        let f = sm(0., 1., self.pt);
        // laid out on the full card, shown through the card as it grows
        let full = r(WW / 2. - CW / 2., WH / 2. - self.ch.v / 2., CW, self.ch.v);
        let body = r(full.x + 28., full.y + 74., full.w - 56., full.h - 74. - 24.);
        self.g.as_mut().unwrap().clip(r(rc.x, (rc.y + 60.).max(full.y + 60.), rc.w, (rc.bottom() - (rc.y + 60.).max(full.y + 60.)).max(0.)));
        self.g.as_mut().unwrap().op = ca * f;
        self.g.as_mut().unwrap().xf(1., 0., 0., 0., (1. - f) * 10.);
        let p = self.page;
        self.page_ui(p, body, dt);
        let g = self.g.as_mut().unwrap();
        g.xf(1., 0., 0., 0., 0.); g.op = 1.; g.unclip();
        let _ = g.end();
    }

    fn page_ui(&mut self, p: Page, b: R, dt: f32) {
        let enter = std::mem::take(&mut self.keys).contains(&0x0D);
        match p {
            Page::Welcome | Page::UWelcome => {
                let u = p == Page::UWelcome;
                let title = if u { t("u_title").to_string() } else if self.upgrade { format!("{} {VER}", t("upd")) } else { t("title").to_string() };
                let sub = if u { t("u_sub") } else { t("sub") };
                let g = self.g.as_mut().unwrap();
                g.text(&title, r(b.x, b.y, b.w, 30.), F::Semi, 21., T1, Al::L);
                let sh = g.text_h(sub, F::Reg, 13.5, b.w);
                g.text2(sub, r(b.x, b.y + 38., b.w, sh + 4.), F::Reg, 13.5, T2, Al::L, true);
                let rows: Vec<(&str, &str, bool)> = if u { vec![("wipe", t("u_wipe"), self.job.wipe)] } else { vec![("desk", t("desk"), self.job.desk), ("auto", t("auto"), self.job.auto)] };
                let ty = b.y + 38. + sh + 20.;
                let tile = r(b.x, ty, b.w, 50. * rows.len() as f32);
                { let g = self.g.as_mut().unwrap(); g.rrect(tile, 20., white(0.07)); g.rline(tile, 20., white(0.06), 1.); }
                for (i, (n, label, on)) in rows.into_iter().enumerate() {
                    let y = tile.y + 50. * i as f32;
                    { let g = self.g.as_mut().unwrap(); if i > 0 { g.rect(r(tile.x + 16., y, tile.w - 32., 1.), white(0.07)); } g.text(label, r(tile.x + 18., y, tile.w - 90., 50.), F::Med, 13.5, T1, Al::L); }
                    if self.toggle(n, tile.right() - 62., y + 11., on, dt) { match n { "desk" => self.job.desk = !on, "auto" => self.job.auto = !on, _ => self.job.wipe = !on } }
                }
                let by = b.bottom() - 48. - if u { 0. } else { 26. };
                if u {
                    let w2 = (b.w - 12.) / 2.;
                    if self.button("cancel", r(b.x, by, w2, 48.), t("cancel"), 1, dt) { self.quit(); }
                    if self.button("go", r(b.x + w2 + 12., by, w2, 48.), t("remove"), 2, dt) || enter { self.start_work(); }
                } else {
                    let label = if self.upgrade { t("update") } else { t("install") };
                    if self.button("go", r(b.x, by, b.w, 48.), label, 0, dt) || enter { self.start_work(); }
                    let g = self.g.as_mut().unwrap();
                    g.text(&format!("{} {VER}", t("note")), r(b.x, by + 54., b.w, 20.), F::Reg, 11.5, T3, Al::C);
                }
            }
            Page::Work | Page::UWork => {
                let st = self.step.load(Relaxed);
                let label = match st { 0 | 1 => t("s_close"), 2 => t("s_copy"), 3 => t("s_links"), _ => t("s_done") };
                let label = if p == Page::UWork && st >= 2 { t("s_done") } else { label };
                let prog = self.prog; let tt = self.t;
                let g = self.g.as_mut().unwrap();
                g.text(if p == Page::UWork { t("u_working") } else { t("working") }, r(b.x, b.y + 4., b.w, 28.), F::Semi, 19., T1, Al::L);
                // a liquid capsule filling up
                let bar = r(b.x, b.y + 52., b.w, 14.);
                g.rrect(bar, 7., white(0.10));
                let fw = (bar.w * prog).max(14.);
                let fill = r(bar.x, bar.y, fw, bar.h);
                g.rrect(fill, 7., Col(0.80, 0.86, 1., 0.95));
                // a soft light running along the liquid
                let sx = bar.x + ((tt * 0.9).fract() * (fw + 80.)) - 40.;
                g.clip(fill); g.rrect(r(sx, bar.y, 40., bar.h), 7., white(0.55)); g.unclip();
                g.text(label, r(b.x, b.y + 76., b.w - 60., 20.), F::Reg, 12.5, T2, Al::L);
                g.text(&format!("{} %", (prog * 100.).round() as i32), r(b.right() - 60., b.y + 76., 60., 20.), F::Med, 12.5, T2, Al::R);
            }
            Page::Done | Page::UDone | Page::Fail => {
                let (ic, col, title, sub) = match p {
                    Page::Done => (icons::CHECK, rgb(0x34C759), t("done").to_string(), t("done_x").to_string()),
                    Page::UDone => (icons::CHECK, rgb(0x34C759), t("u_done").to_string(), t("u_done_x").to_string()),
                    _ => (icons::X, rgb(0xFF453A), t("fail").to_string(), self.fail.clone()),
                };
                let k = self.check.v;
                let g = self.g.as_mut().unwrap();
                let (cx, cy) = (b.x + 22., b.y + 20.);
                g.circle(cx, cy, 22. * k.max(0.), col.a(0.22)); g.icon(ic, cx, cy, 20. * k.clamp(0., 1.3), col, 2.4, false);
                g.text(&title, r(b.x + 58., b.y + 4., b.w - 58., 32.), F::Semi, 21., T1, Al::L);
                let sh = g.text_h(&sub, F::Reg, 13.5, b.w);
                g.text2(&sub, r(b.x, b.y + 58., b.w, sh + 4.), F::Reg, 13.5, T2, Al::L, true);
                let by = b.bottom() - 48.;
                match p {
                    Page::Done => {
                        let w2 = (b.w - 12.) / 2.;
                        if self.button("close2", r(b.x, by, w2, 48.), t("close"), 1, dt) { self.quit(); }
                        if self.button("open", r(b.x + w2 + 12., by, w2, 48.), t("open"), 0, dt) || enter {
                            let e = wide(&exe_in(&install_dir()).to_string_lossy());
                            unsafe { ShellExecuteW(None, w!("open"), PCWSTR(e.as_ptr()), None, None, SW_SHOWNORMAL); }
                            self.quit();
                        }
                    }
                    Page::Fail => {
                        let w2 = (b.w - 12.) / 2.;
                        if self.button("close3", r(b.x, by, w2, 48.), t("close"), 1, dt) { self.quit(); }
                        if self.button("retry", r(b.x + w2 + 12., by, w2, 48.), t("retry"), 0, dt) || enter { self.page = if self.prev == Page::UWork { Page::UWelcome } else { Page::Welcome }; self.start_work(); }
                    }
                    _ => { if self.button("close4", r(b.x, by, b.w, 48.), t("close"), 0, dt) || enter { self.quit(); } }
                }
            }
        }
    }
}
static DBG: AtomicBool = AtomicBool::new(false);
fn dbg(s: &str) { if DBG.load(Relaxed) { use std::io::Write; if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(std::env::temp_dir().join("capsule_setup.log")) { let _ = writeln!(f, "{s}"); } } }
fn res_is_err(d: &Done) -> bool { matches!(&*d.lock().unwrap(), Some(Err(_))) }

static mut UI: Option<Ui> = None;
fn ui() -> Option<&'static mut Ui> { unsafe { (*std::ptr::addr_of_mut!(UI)).as_mut() } }

extern "system" fn proc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    unsafe {
        let Some(u) = ui() else { return DefWindowProcW(h, m, w, l) };
        let pos = |l: LPARAM| (((l.0 & 0xffff) as i16 as f32) / u.s, (((l.0 >> 16) & 0xffff) as i16 as f32) / u.s);
        match m {
            WM_MOUSEMOVE => {
                if !u.inside { let mut t = TRACKMOUSEEVENT { cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: h, dwHoverTime: 0 }; let _ = TrackMouseEvent(&mut t); }
                u.inside = true; u.m = pos(l); u.busy = true;
            }
            WM_MOUSELEAVE => { u.inside = false; u.busy = true; }
            WM_LBUTTONDOWN => {
                u.m = pos(l); u.down = true; u.press = true; u.active = 0; u.busy = true;
                // drawing once tells whether the press landed on a control; anywhere else on the card drags the window
                let _ = u.frame();
                if u.active == 0 && u.card().has(u.m) { u.down = false; let _ = ReleaseCapture(); SendMessageW(h, WM_NCLBUTTONDOWN, Some(WPARAM(HTCAPTION as usize)), Some(LPARAM(0))); }
                else { SetCapture(h); }
            }
            WM_LBUTTONUP => { dbg(&format!("up {:?} page {:?}", pos(l), u.page)); let _ = ReleaseCapture(); u.m = pos(l); u.down = false; u.release = true; u.busy = true; }
            WM_KEYDOWN => { if w.0 == 0x1B { if !matches!(u.page, Page::Work | Page::UWork) { u.quit(); } } else { u.keys.push(w.0 as u16); } u.busy = true; }
            WM_EXITSIZEMOVE | WM_MOVE => { u.back_at = Instant::now() - Duration::from_secs(10); u.busy = true; }
            WM_SETCURSOR => { if let Ok(c) = LoadCursorW(None, IDC_ARROW) { SetCursor(Some(c)); } return LRESULT(1) }
            WM_PAINT => { let _ = ValidateRect(Some(h), None); }
            WM_CLOSE => { if !matches!(u.page, Page::Work | Page::UWork) { u.quit(); } }
            WM_DESTROY => PostQuitMessage(0),
            _ => return DefWindowProcW(h, m, w, l),
        }
        LRESULT(0)
    }
}

fn logo_bitmap(g: &Gfx) -> Option<windows::Win32::Graphics::Direct2D::ID2D1Bitmap1> {
    let w = u32::from_le_bytes(LOGO[0..4].try_into().ok()?); let h = u32::from_le_bytes(LOGO[4..8].try_into().ok()?);
    g.bitmap(w, h, &LOGO[8..])
}

fn main() {
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let l = windows::Win32::Globalization::GetUserDefaultUILanguage() & 0x3ff;
        LANG = match l { 0x19 | 0x22 | 0x23 => Lang::Ru, 0x0c => Lang::Fr, _ => Lang::En };
    }
    let args: Vec<String> = std::env::args().collect();
    let silent = args.iter().any(|a| a.eq_ignore_ascii_case("/S"));
    let uninst = args.iter().any(|a| a == "--uninstall");
    let dir_arg = args.iter().position(|a| a == "--dir").and_then(|i| args.get(i + 1)).map(PathBuf::from);
    if args.iter().any(|a| a == "--offscreen") { DBG.store(true, Relaxed); }
    if args.get(1).map(|s| s == "--shot").unwrap_or(false) { shot(&args[2]); return }
    let me = std::env::current_exe().unwrap_or_default();
    // an uninstaller cannot delete itself: it runs again from a copy in the temp folder
    if uninst && dir_arg.is_none() {
        let dir = me.parent().map(Path::to_path_buf).unwrap_or_else(install_dir);
        let tmp = std::env::temp_dir().join(format!("{APP} uninstall {}.exe", std::process::id()));
        if std::fs::copy(&me, &tmp).is_ok() {
            let mut c = std::process::Command::new(&tmp); c.arg("--uninstall").arg("--dir").arg(&dir); if silent { c.arg("/S"); } if args.iter().any(|a| a == "--offscreen") { c.arg("--offscreen"); }
            let _ = c.spawn();
        }
        return;
    }
    let dir = dir_arg.unwrap_or_else(install_dir);
    let installed = exe_in(&install_dir()).exists() || programs_dir().join(OLD).join(format!("{OLD}.exe")).exists();
    let auto_now = reg_get(RUNKEY, APP).is_some() || reg_get(RUNKEY, OLD).is_some();
    let desk_now = !installed || known(&FOLDERID_Desktop).join(format!("{APP}.lnk")).exists() || known(&FOLDERID_Desktop).join(format!("{OLD}.lnk")).exists();
    let job = Job { desk: desk_now, auto: auto_now, wipe: false, dir: dir.clone() };
    let cleanup = |me: &Path| {
        // the temporary uninstaller copy removes itself a moment after it closes
        if uninst && me.starts_with(std::env::temp_dir()) {
            use std::os::windows::process::CommandExt;
            let _ = std::process::Command::new("cmd.exe").args(["/c", "ping", "127.0.0.1", "-n", "3", ">", "nul", "&", "del", "/f", "/q"]).arg(me).creation_flags(0x0800_0000).spawn();
        }
    };
    if silent {
        let st = AtomicU32::new(0);
        let r = if uninst { uninstall(&job, &st) } else { install(&job, &st) };
        // an update from inside Capsule: start the new version right away
        if r.is_ok() && !uninst && args.iter().any(|a| a == "--relaunch") { let e = wide(&exe_in(&install_dir()).to_string_lossy()); unsafe { ShellExecuteW(None, w!("open"), PCWSTR(e.as_ptr()), None, None, SW_SHOWNORMAL); } }
        cleanup(&me);
        std::process::exit(if r.is_ok() { 0 } else { 1 });
    }
    unsafe {
        let hi: HINSTANCE = GetModuleHandleW(None).unwrap_or_default().into();
        let icon = LoadIconW(Some(hi), PCWSTR(1 as _)).unwrap_or_default();
        let wc = WNDCLASSW { hInstance: hi, lpszClassName: w!("CapsuleSetup"), lpfnWndProc: Some(proc), hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(), hIcon: icon, ..Default::default() };
        RegisterClassW(&wc);
        // centred on the screen with the pointer
        let mut c = POINT::default(); let _ = GetCursorPos(&mut c);
        let mon = MonitorFromPoint(c, MONITOR_DEFAULTTOPRIMARY);
        let (mut dx, mut dy) = (96, 96); let _ = GetDpiForMonitor(mon, MDT_EFFECTIVE_DPI, &mut dx, &mut dy);
        let s = dx as f32 / 96.;
        let mut mi = MONITORINFO { cbSize: std::mem::size_of::<MONITORINFO>() as u32, ..Default::default() }; let _ = GetMonitorInfoW(mon, &mut mi);
        let (w, h) = ((WW * s).round() as i32, (WH * s).round() as i32);
        let wa = mi.rcWork;
        let (x, y) = (wa.left + (wa.right - wa.left - w) / 2, wa.top + (wa.bottom - wa.top - h) / 2);
        let title = wide(t("win_t"));
        let Ok(hwnd) = CreateWindowExW(WS_EX_APPWINDOW | WS_EX_NOREDIRECTIONBITMAP, w!("CapsuleSetup"), PCWSTR(title.as_ptr()), WS_POPUP | WS_SYSMENU | WS_MINIMIZEBOX, x, y, w, h, None, None, Some(hi), None) else { return };
        let _ = SetWindowDisplayAffinity(hwnd, WDA_EXCLUDEFROMCAPTURE);
        let g = Gfx::new(Some(hwnd), w as u32, h as u32, s).ok()
            .or_else(|| if args.iter().any(|a| a == "--offscreen") { Gfx::new(None, w as u32, h as u32, s).ok() } else { None });
        // no glass on this machine: a plain question instead of an invisible window
        if g.is_none() {
            let _ = DestroyWindow(hwnd);
            let (q, done) = if uninst { (t("u_title").to_string(), t("u_done")) } else { (format!("{}\n\n{}", t("title"), t("sub")), t("done")) };
            let (qq, cap) = (wide(&q), wide(APP));
            if MessageBoxW(None, PCWSTR(qq.as_ptr()), PCWSTR(cap.as_ptr()), MB_OKCANCEL | MB_ICONQUESTION) != IDOK { cleanup(&me); return }
            let st = AtomicU32::new(0);
            let r = if uninst { uninstall(&job, &st) } else { install(&job, &st) };
            let m = wide(&match r { Ok(()) => if uninst { done.to_string() } else { format!("{done}\n\n{}", t("done_x")) }, Err(e) => e });
            MessageBoxW(None, PCWSTR(m.as_ptr()), PCWSTR(cap.as_ptr()), MB_OK);
            cleanup(&me); return
        }
        let logo = g.as_ref().and_then(logo_bitmap);
        let page = if uninst { Page::UWelcome } else { Page::Welcome };
        let mut morph = Spring::new(0., 0.55, 0.72); morph.t = 1.;
        UI = Some(Ui { hwnd, g, s, logo, page, prev: page, pt: 1., morph, ch: Spring::new(Ui::page_h(page), 0.38, 0.8), prog: 0., check: Spring::new(1., 0.4, 0.5),
            m: (0., 0.), inside: false, down: false, press: false, release: false, active: 0, anim: HashMap::new(),
            job, step: Arc::new(AtomicU32::new(0)), done: Arc::new(Mutex::new(None)), work_at: Instant::now(), quitting: false, upgrade: installed && !uninst,
            t: 0., last: Instant::now(), back_at: Instant::now(), busy: true, keys: vec![], fail: String::new() });
        let u = ui().unwrap();
        u.backdrop();
        // a short pause shows the capsule before it opens up
        u.morph.t = 0.; let held = Instant::now();
        let _ = ShowWindow(hwnd, SW_SHOW); let _ = SetForegroundWindow(hwnd);
        let mut msg = MSG::default();
        loop {
            while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                if msg.message == WM_QUIT { cleanup(&me); return }
                let _ = TranslateMessage(&msg); DispatchMessageW(&msg);
            }
            if !u.quitting && u.morph.t == 0. && held.elapsed() > Duration::from_millis(380) { u.morph.t = 1.; u.busy = true; }
            let anim = u.busy || matches!(u.page, Page::Work | Page::UWork) || held.elapsed() < Duration::from_millis(1500);
            if anim { if !u.frame() { let _ = DestroyWindow(hwnd); } }
            else { MsgWaitForMultipleObjects(None, false, 1000, QS_ALLINPUT); }
        }
    }
}

static SHOT_RUN: AtomicBool = AtomicBool::new(false);
/// Self-check: draws every page off screen.
fn shot(dir: &str) {
    SHOT_RUN.store(true, Relaxed);
    unsafe { LANG = Lang::Ru; }
    let s = 1.5;
    let (w, h) = ((WW * s) as u32, (WH * s) as u32);
    let Ok(mut g) = Gfx::new(None, w, h, s) else { return };
    // a colourful made-up desktop behind the glass
    let mut px = vec![0u8; (w * h * 4) as usize];
    for y in 0..h { for x in 0..w { let (fx, fy) = (x as f32 / w as f32, y as f32 / h as f32); let i = ((y * w + x) * 4) as usize;
        let b = (0.5 + 0.5 * (fx * 6. + fy * 3.).sin()) * 255.; let gg = (0.3 + 0.3 * (fy * 5.).cos()) * 255.; let rr = (0.6 + 0.4 * (fx * 4. - fy * 2.).cos()) * 255.;
        let sq = ((x / 120 + y / 120) % 2 == 0) as u8 as f32 * 40.;
        px[i] = (b * 0.8 + sq) as u8; px[i + 1] = (gg + sq) as u8; px[i + 2] = (rr * 0.9) as u8; px[i + 3] = 255; } }
    // a picture to sit on, when one is given
    if let Ok(b) = std::fs::read(format!("{dir}/bg.bgra")) { if b.len() == px.len() { px = b; } }
    let _ = g.set_backdrop_pixels(w, h, &px); g.blur();
    let logo = logo_bitmap(&g);
    let job = Job { desk: true, auto: false, wipe: false, dir: install_dir() };
    let mut u = Ui { hwnd: HWND::default(), g: Some(g), s, logo, page: Page::Welcome, prev: Page::Welcome, pt: 1., morph: Spring::new(1., 0.5, 0.7), ch: Spring::new(362., 0.4, 0.8), prog: 0., check: Spring::new(1., 0.4, 0.5),
        m: (0., 0.), inside: false, down: false, press: false, release: false, active: 0, anim: HashMap::new(), job, step: Arc::new(AtomicU32::new(0)), done: Arc::new(Mutex::new(None)), work_at: Instant::now(), quitting: false, upgrade: false,
        t: 0., last: Instant::now(), back_at: Instant::now() + Duration::from_secs(3600), busy: true, keys: vec![], fail: t("busy").into() };
    let save = |u: &mut Ui, name: &str| {
        for _ in 0..3 { u.last = Instant::now() - Duration::from_millis(16); u.pt = 1.; u.draw(0.016); }
        if let Ok(b) = u.g.as_ref().unwrap().readback() { let _ = std::fs::write(format!("{dir}/{name}_{w}x{h}.bgra"), b); }
    };
    for (p, n, up) in [(Page::Welcome, "s1_welcome", false), (Page::Welcome, "s2_update", true), (Page::Work, "s3_work", false), (Page::Done, "s4_done", false), (Page::Fail, "s5_fail", false), (Page::UWelcome, "s6_uninstall", false), (Page::UDone, "s7_udone", false)] {
        u.page = p; u.upgrade = up; u.ch = Spring::new(Ui::page_h(p), 0.4, 0.8); u.step.store(2, Relaxed); u.prog = 0.55; u.t = 1.3;
        save(&mut u, n);
    }
    // the opening: capsule, then the panel
    u.page = Page::Welcome; u.upgrade = false; u.ch = Spring::new(Ui::page_h(Page::Welcome), 0.4, 0.8);
    for (i, m) in [0., 0.3, 0.6, 0.85].into_iter().enumerate() { u.morph = Spring::new(m, 0.5, 0.7); save(&mut u, &format!("s8_open{i}")); }
}
