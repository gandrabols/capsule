// Keyboard shortcuts of the program in front: hold Ctrl + Alt for a second.
// Ready lists for popular programs (cheat.txt); for the rest, what their own menus say; Windows' own last.
use windows::core::PWSTR;
use windows::Win32::Foundation::*;
use windows::Win32::System::Threading::*;
use windows::Win32::UI::WindowsAndMessaging::*;

pub type Groups = Vec<(String, Vec<(String, String)>)>;

/// Capsule's own keys as they are set now.
fn own() -> Vec<(String, String)> {
    let names = ["Открыть остров", "Перевод", "Скачать видео", "Шпаргалка (держать)", "Голос (держать)"];
    (0..5).filter(|&i| crate::keys::get(i) != 0).map(|i| (crate::keys::label(crate::keys::get(i)), names[i].to_string())).collect()
}
fn db() -> Vec<(Vec<String>, String, Groups)> {
    let mut out: Vec<(Vec<String>, String, Groups)> = vec![];
    for l in include_str!("cheat.txt").lines() {
        let l = l.trim_end();
        if let Some(h) = l.strip_prefix('@') {
            let (exes, name) = h.split_once('|').unwrap_or((h, h));
            out.push((exes.split_whitespace().map(str::to_string).collect(), name.to_string(), vec![]));
        } else if let Some(g) = l.strip_prefix('#') {
            if let Some(a) = out.last_mut() { a.2.push((g.to_string(), vec![])); }
        } else if let Some((k, d)) = l.split_once('|') {
            if let Some(g) = out.last_mut().and_then(|a| a.2.last_mut()) { g.1.push((k.trim().to_string(), d.trim().to_string())); }
        }
    }
    for a in out.iter_mut() { for g in a.2.iter_mut() { if g.0 == "Capsule" { g.1 = own(); } } }
    out
}

fn exe_of(h: HWND) -> String {
    unsafe {
        let mut pid = 0; GetWindowThreadProcessId(h, Some(&mut pid));
        let Ok(p) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else { return String::new() };
        let mut b = [0u16; 512]; let mut n = b.len() as u32;
        let ok = QueryFullProcessImageNameW(p, PROCESS_NAME_WIN32, PWSTR(b.as_mut_ptr()), &mut n).is_ok();
        let _ = CloseHandle(p);
        if !ok { return String::new() }
        String::from_utf16_lossy(&b[..n as usize]).to_lowercase().rsplit('\\').next().unwrap_or("").to_string()
    }
}

/// Shortcuts written in a classic menu bar ("Сохранить\tCtrl+S"), menu by menu.
fn from_menu(h: HWND) -> Groups {
    unsafe {
        let m = GetMenu(h);
        if m.is_invalid() { return vec![] }
        let text = |m: HMENU, i: i32| { let mut b = [0u16; 256]; let n = GetMenuStringW(m, i as u32, Some(&mut b), MF_BYPOSITION); String::from_utf16_lossy(&b[..n.max(0) as usize]).replace('&', "") };
        let mut out = vec![];
        for i in 0..GetMenuItemCount(Some(m)).min(16) {
            let sub = GetSubMenu(m, i);
            if sub.is_invalid() { continue }
            let mut rows = vec![];
            for j in 0..GetMenuItemCount(Some(sub)).min(60) {
                let t = text(sub, j);
                if let Some((name, keys)) = t.split_once('\t') {
                    let (name, keys) = (name.trim().trim_end_matches("...").trim_end_matches('…').trim(), keys.trim());
                    if !name.is_empty() && !keys.is_empty() && rows.len() < 24 { rows.push((keys.to_string(), name.to_string())); }
                }
            }
            if !rows.is_empty() { out.push((text(m, i).trim().to_string(), rows)); }
        }
        out
    }
}

/// The name to show and the groups for the window `h`.
pub fn for_window(h: HWND) -> (String, Groups) {
    let exe = exe_of(h);
    #[cfg(feature = "diag")] crate::diag(&format!("cheat exe {exe:?} menu {}", unsafe { !GetMenu(h).is_invalid() }));
    let all = db();
    if let Some((_, name, g)) = all.iter().find(|a| a.0.iter().any(|e| *e == exe)) { return (name.clone(), g.clone()) }
    let win = all.iter().find(|a| a.0.iter().any(|e| e == "*")).map(|a| a.2.clone()).unwrap_or_default();
    let menu = from_menu(h);
    if menu.is_empty() { return ("Windows".into(), win) }
    // the program's own name from its window title ("Документ — Блокнот" → "Блокнот")
    let mut b = [0u16; 256];
    let n = unsafe { GetWindowTextW(h, &mut b) };
    let t = String::from_utf16_lossy(&b[..n.max(0) as usize]);
    let last = [" — ", " – ", " - "].iter().filter_map(|d| t.rsplit_once(d).map(|x| x.1)).min_by_key(|s| s.len()).unwrap_or(&t);
    let name = Some(last.trim().to_string()).filter(|s| !s.is_empty()).filter(|s| s.chars().count() <= 24).unwrap_or_else(|| exe.trim_end_matches(".exe").to_string());
    let mut g = menu; g.extend(win.into_iter().filter(|x| x.0 == "Окна" || x.0 == "Capsule"));
    (name, g)
}

/// Self-check: the ready list for one program by its exe name.
pub fn demo(exe: &str) -> (String, Groups) { db().into_iter().find(|a| a.0.iter().any(|e| e == exe)).map(|a| (a.1, a.2)).unwrap_or_default() }
