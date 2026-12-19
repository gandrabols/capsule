// Capsule's own keys, watched with a low-level keyboard hook so any of them can be changed in Settings.
// Press keys (open, translate, download) act on the key itself; hold keys (shortcuts sheet, voice) act on
// what is held on its own for a moment. A browser's own Alt + D is pressed by Capsule when it needs the link.
use std::sync::atomic::{AtomicBool, AtomicIsize, AtomicU32, AtomicUsize, Ordering::Relaxed};
use windows::Win32::Foundation::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;

/// A press key fired: wParam is the action (0 open, 1 translate, 2 download).
pub const WM_ACT: u32 = WM_APP + 21;
/// A hold key: wParam = action << 4 | state (1 held on its own, 0 let go, 2 joined by another key).
pub const WM_HOLD: u32 = WM_APP + 22;
/// While setting a key in Settings: wParam is the new binding (packed), or u32::MAX for "cancelled".
pub const WM_CAUGHT: u32 = WM_APP + 23;

pub const OPEN: usize = 0; pub const TRANSLATE: usize = 1; pub const DOWNLOAD: usize = 2; pub const CHEAT: usize = 3; pub const VOICE: usize = 4;
pub const NAMES: [&str; 5] = ["открыть остров", "перевести выделенное", "скачать видео", "держать: шпаргалка", "держать: голос"];
// modifier bits
const C: u32 = 1; const A: u32 = 2; const S: u32 = 4; const W: u32 = 8;
/// Packed as mods << 16 | key; key 0 means "these modifiers on their own"; 0 altogether means "off".
pub const DEFAULTS: [u32; 5] = [A << 16 | 0x51, A << 16 | 0x54, A << 16 | 0x44, (C | A) << 16, 0xA3];

static BINDS: [AtomicU32; 5] = [AtomicU32::new(DEFAULTS[0]), AtomicU32::new(DEFAULTS[1]), AtomicU32::new(DEFAULTS[2]), AtomicU32::new(DEFAULTS[3]), AtomicU32::new(DEFAULTS[4])];
static TARGET: AtomicIsize = AtomicIsize::new(0);
pub static ON: AtomicBool = AtomicBool::new(true);
/// Keys we swallowed on the way down: their way up is swallowed too.
static EATEN: AtomicU32 = AtomicU32::new(0);
/// Modifiers held right now (our own count, from the events).
static MODS: AtomicU32 = AtomicU32::new(0);
/// Hold keys: armed (held alone), spoilt (something else came in since).
static ARMED: [AtomicBool; 2] = [AtomicBool::new(false), AtomicBool::new(false)];
static SPOILT: [AtomicBool; 2] = [AtomicBool::new(false), AtomicBool::new(false)];
/// Setting a key: 0 none, else action + 1; and what was held so far for a hold key.
static CATCH: AtomicUsize = AtomicUsize::new(0);
static CAUGHT_MODS: AtomicU32 = AtomicU32::new(0);
static CAUGHT_KEY: AtomicU32 = AtomicU32::new(0);

pub fn get(a: usize) -> u32 { BINDS[a].load(Relaxed) }
pub fn set(a: usize, b: u32) { BINDS[a].store(b, Relaxed); }
pub fn catch(a: Option<usize>) { CATCH.store(a.map(|a| a + 1).unwrap_or(0), Relaxed); CAUGHT_MODS.store(0, Relaxed); CAUGHT_KEY.store(0, Relaxed); }
pub fn is_hold(a: usize) -> bool { a >= CHEAT }

fn modbit(vk: u32) -> u32 { match vk { 0x11 | 0xA2 | 0xA3 => C, 0x12 | 0xA4 | 0xA5 => A, 0x10 | 0xA0 | 0xA1 => S, 0x5B | 0x5C => W, _ => 0 } }
fn post(m: u32, w: usize) { unsafe { let _ = PostMessageW(Some(HWND(TARGET.load(Relaxed) as *mut _)), m, WPARAM(w), LPARAM(0)); } }

/// "Ctrl + Alt + Q", "Правый Ctrl", "выкл.".
pub fn label(b: u32) -> String {
    if b == 0 { return "выкл.".into() }
    let (m, k) = (b >> 16, b & 0xFFFF);
    let mut p: Vec<String> = vec![];
    for (bit, n) in [(C, "Ctrl"), (A, "Alt"), (S, "Shift"), (W, "Win")] { if m & bit != 0 { p.push(n.into()); } }
    if k != 0 { p.push(key_name(k)); }
    p.join(" + ")
}
fn key_name(k: u32) -> String {
    match k {
        0xA2 => "Левый Ctrl".into(), 0xA3 => "Правый Ctrl".into(), 0xA4 => "Левый Alt".into(), 0xA5 => "Правый Alt".into(),
        0xA0 => "Левый Shift".into(), 0xA1 => "Правый Shift".into(), 0x5B | 0x5C => "Win".into(),
        0x14 => "CapsLock".into(), 0x20 => "Пробел".into(), 0x0D => "Enter".into(), 0x09 => "Tab".into(), 0x2D => "Insert".into(), 0x2E => "Delete".into(),
        0x24 => "Home".into(), 0x23 => "End".into(), 0x21 => "PgUp".into(), 0x22 => "PgDn".into(), 0x13 => "Pause".into(), 0x91 => "ScrollLock".into(),
        0x25 => "←".into(), 0x26 => "↑".into(), 0x27 => "→".into(), 0x28 => "↓".into(), 0xC0 => "`".into(),
        0x70..=0x87 => format!("F{}", k - 0x6F),
        0x30..=0x39 | 0x41..=0x5A => char::from_u32(k).unwrap().to_string(),
        0x60..=0x69 => format!("Num {}", k - 0x60),
        _ => {
            // whatever the keyboard layout calls it
            let sc = unsafe { MapVirtualKeyW(k, MAPVK_VK_TO_VSC) };
            let mut b = [0u16; 32];
            let n = unsafe { GetKeyNameTextW(((sc as i32) << 16) as i32, &mut b) };
            if n > 0 { String::from_utf16_lossy(&b[..n as usize]) } else { format!("#{k}") }
        }
    }
}
/// Press keys need a modifier unless they are keys nobody types with (F-keys and the like).
fn lonely_ok(k: u32) -> bool { matches!(k, 0x70..=0x87 | 0x13 | 0x91 | 0x2D | 0x14) }

pub fn watch(target: HWND) {
    TARGET.store(target.0 as isize, Relaxed);
    std::thread::spawn(|| unsafe {
        let hi: HINSTANCE = GetModuleHandleW(None).unwrap_or_default().into();
        let _h = SetWindowsHookExW(WH_KEYBOARD_LL, Some(ll), Some(hi), 0);
        let mut m = MSG::default();
        while GetMessageW(&mut m, None, 0, 0).as_bool() { let _ = TranslateMessage(&m); DispatchMessageW(&m); }
    });
}

unsafe extern "system" fn ll(code: i32, w: WPARAM, l: LPARAM) -> LRESULT {
    unsafe {
        if code == HC_ACTION as i32 {
            let k = &*(l.0 as *const KBDLLHOOKSTRUCT);
            if k.flags.0 & LLKHF_INJECTED.0 == 0 {
                // some systems report the plain Ctrl/Alt/Shift codes with the "extended" flag for the right ones
                let ext = k.flags.0 & LLKHF_EXTENDED.0 != 0;
                let vk = match k.vkCode { 0x11 => if ext { 0xA3 } else { 0xA2 }, 0x12 => if ext { 0xA5 } else { 0xA4 }, 0x10 => if k.scanCode == 0x36 { 0xA1 } else { 0xA0 }, v => v };
                let down = matches!(w.0 as u32, WM_KEYDOWN | WM_SYSKEYDOWN);
                if CATCH.load(Relaxed) != 0 { if catching(vk, down) { return LRESULT(1) } }
                else if ON.load(Relaxed) && event(vk, down) { return LRESULT(1) }
            }
        }
        CallNextHookEx(None, code, w, l)
    }
}

/// One key event; true when Capsule keeps it to itself.
fn event(vk: u32, down: bool) -> bool {
    let bit = modbit(vk);
    let was = MODS.load(Relaxed);
    if bit != 0 { if down { MODS.store(was | bit, Relaxed); } else { MODS.store(was & !bit, Relaxed); } }
    let mods = MODS.load(Relaxed);
    // the way up of a key we kept
    if !down && EATEN.load(Relaxed) == vk { EATEN.store(0, Relaxed); return true }
    // hold keys
    let mut eat = false;
    for (i, a) in [CHEAT, VOICE].into_iter().enumerate() {
        let b = get(a); if b == 0 { continue }
        let (bm, bk) = (b >> 16, b & 0xFFFF);
        let send = |st: usize| post(WM_HOLD, a << 4 | st);
        if bk == 0 {
            // modifiers on their own
            if bit != 0 {
                if down && mods == bm && !SPOILT[i].load(Relaxed) && !ARMED[i].swap(true, Relaxed) { send(1); }
                if !down {
                    if ARMED[i].swap(false, Relaxed) { send(0); }
                    if mods == 0 { SPOILT[i].store(false, Relaxed); }
                }
            } else if down && mods != 0 { SPOILT[i].store(true, Relaxed); if ARMED[i].swap(false, Relaxed) { send(2); } }
        } else {
            // one key held on its own
            if vk == bk || (bk == 0xA3 && vk == 0xA3) {
                if down { if mods & !bit == 0 && !ARMED[i].swap(true, Relaxed) { send(1); } }
                else if ARMED[i].swap(false, Relaxed) { send(0); }
                // a key that is not a modifier belongs to Capsule now
                if bit == 0 { eat = true; }
            } else if down && ARMED[i].swap(false, Relaxed) { send(2); }
        }
    }
    if eat { return true }
    // press keys
    if down && bit == 0 {
        for a in [OPEN, TRANSLATE, DOWNLOAD] {
            let b = get(a);
            if b == 0 || b & 0xFFFF != vk || b >> 16 != mods { continue }
            // a key held down repeats: one press is one press
            if EATEN.swap(vk, Relaxed) != vk { post(WM_ACT, a); }
            // a key in between keeps Alt from opening the app's menu when it is let go
            if mods & A != 0 { mask(); }
            return true
        }
    }
    false
}

/// Settings is waiting for a new key: press keys take the first real key with its modifiers; hold keys take
/// what was held once everything is let go. Esc cancels, Backspace turns the key off.
fn catching(vk: u32, down: bool) -> bool {
    let a = CATCH.load(Relaxed) - 1;
    let bit = modbit(vk);
    let mods = { let m = MODS.load(Relaxed); if bit != 0 { if down { m | bit } else { m & !bit } } else { m } };
    MODS.store(mods, Relaxed);
    let done = |b: u32| { CATCH.store(0, Relaxed); post(WM_CAUGHT, b as usize); };
    if down && bit == 0 && vk == 0x1B { done(u32::MAX); return true }
    if down && bit == 0 && vk == 0x08 && mods == 0 { done(0); return true }
    if !is_hold(a) {
        if down && bit == 0 {
            if mods == 0 && !lonely_ok(vk) { return true }
            EATEN.store(vk, Relaxed);
            done(mods << 16 | vk);
        }
        return true
    }
    if down {
        CAUGHT_MODS.fetch_or(bit, Relaxed);
        if CAUGHT_KEY.load(Relaxed) == 0 { CAUGHT_KEY.store(vk, Relaxed); }
        else if bit == 0 || CAUGHT_KEY.load(Relaxed) != vk { CAUGHT_KEY.store(u32::MAX, Relaxed); }
    } else if mods == 0 {
        // everything let go: one key alone, or two or more modifiers together
        let (k, m) = (CAUGHT_KEY.load(Relaxed), CAUGHT_MODS.load(Relaxed));
        CAUGHT_KEY.store(0, Relaxed); CAUGHT_MODS.store(0, Relaxed);
        if k != u32::MAX && k != 0 && (bit == 0 || k == vk) && (modbit(k) == 0 || m.count_ones() == 1) { done(k); }
        else if m.count_ones() >= 2 { done(m << 16); }
    }
    true
}

/// Whether any of the keys of `a` (or any modifier) is still down: a copy sent now would mix with them.
pub fn held(a: usize) -> bool {
    let k = get(a) & 0xFFFF;
    unsafe { [VK_CONTROL.0 as u32, VK_MENU.0 as u32, VK_SHIFT.0 as u32, VK_LWIN.0 as u32, VK_RWIN.0 as u32, k].iter().any(|&v| v != 0 && GetAsyncKeyState(v as i32) < 0) }
}

fn mask() { send(&[(0xE8, false), (0xE8, true)]); }
pub fn send(keys: &[(u16, bool)]) {
    let v: Vec<INPUT> = keys.iter().map(|&(vk, up)| INPUT { r#type: INPUT_KEYBOARD, Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: VIRTUAL_KEY(vk), wScan: 0, dwFlags: if up { KEYEVENTF_KEYUP } else { KEYBD_EVENT_FLAGS(0) }, time: 0, dwExtraInfo: 0 } } }).collect();
    unsafe { SendInput(&v, std::mem::size_of::<INPUT>() as i32); }
}
