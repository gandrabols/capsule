// Alt + D: download from YouTube. The key is Capsule's everywhere; for a browser's own Alt + D (address bar)
// Capsule presses it itself when it needs the page's link.
use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering::Relaxed};
use windows::Win32::Foundation::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;

pub const WM_DD: u32 = WM_APP + 21;
static TARGET: AtomicIsize = AtomicIsize::new(0);
static HELD: AtomicBool = AtomicBool::new(false);
pub static ON: AtomicBool = AtomicBool::new(true);
const VK_D: u32 = 0x44;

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
        if code == HC_ACTION as i32 && ON.load(Relaxed) {
            let k = &*(l.0 as *const KBDLLHOOKSTRUCT);
            let injected = k.flags.0 & LLKHF_INJECTED.0 != 0;
            if k.vkCode == VK_D && !injected {
                let down = matches!(w.0 as u32, WM_KEYDOWN | WM_SYSKEYDOWN);
                let alt = k.flags.0 & LLKHF_ALTDOWN.0 != 0 || GetAsyncKeyState(VK_MENU.0 as i32) < 0;
                let other = [VK_CONTROL, VK_SHIFT, VK_LWIN, VK_RWIN].iter().any(|v| GetAsyncKeyState(v.0 as i32) < 0);
                if down && alt && !other {
                    // a key held down repeats: one press is one press
                    if HELD.swap(true, Relaxed) { return LRESULT(1) }
                    let _ = PostMessageW(Some(HWND(TARGET.load(Relaxed) as *mut _)), WM_DD, WPARAM(0), LPARAM(0));
                    // a key in between keeps Alt from opening the app's menu when it is let go
                    mask();
                    return LRESULT(1)
                }
                if !down && HELD.swap(false, Relaxed) { return LRESULT(1) }
            }
        }
        CallNextHookEx(None, code, w, l)
    }
}

fn mask() { send(&[(0xE8, false), (0xE8, true)]); }
pub fn send(keys: &[(u16, bool)]) {
    let v: Vec<INPUT> = keys.iter().map(|&(vk, up)| INPUT { r#type: INPUT_KEYBOARD, Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: VIRTUAL_KEY(vk), wScan: 0, dwFlags: if up { KEYEVENTF_KEYUP } else { KEYBD_EVENT_FLAGS(0) }, time: 0, dwExtraInfo: 0 } } }).collect();
    unsafe { SendInput(&v, std::mem::size_of::<INPUT>() as i32); }
}
