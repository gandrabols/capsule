//! Disk cleaning in Tools: what Windows and programs leave behind on the system drive.
//! Only places that are pure leftovers: temporary files, crash dumps, error reports, graphics shader caches,
//! and (only when asked) the Recycle Bin. Browsers are never touched — not their caches, not their profiles —
//! so nobody gets signed out of a site. Anything in use is skipped, and fresh temporary files are left alone,
//! so a program that is installing right now is not disturbed.
use crate::bus::*;
use std::path::{Path, PathBuf};
use std::sync::mpsc::Sender;
use std::time::{Duration, SystemTime};

pub enum Cmd { Scan, Clean(bool) }

/// What was found: temporary files (bytes, count), the Recycle Bin (bytes, count), free space on the system drive, its size.
#[derive(Clone, Copy, Default, Debug)]
pub struct Junk { pub temp: u64, pub temp_n: u64, pub bin: u64, pub bin_n: u64, pub free: u64, pub total: u64 }

/// Names that belong to browsers: a folder with one of these in its path is never entered.
const BROWSERS: [&str; 22] = ["google", "chrome", "chromium", "mozilla", "firefox", "edge", "msedge", "yandex", "opera", "brave", "vivaldi", "arc", "thorium",
    "waterfox", "librewolf", "floorp", "zen", "tor browser", "maxthon", "ucbrowser", "webview", "ebwebview"];
/// Folder names that start with a browser maker's name ("BraveSoftware", "Opera Software", "YandexBrowser").
const PREFIX: [&str; 6] = ["brave", "opera", "yandex", "vivaldi", "chrome", "mozilla"];

fn env(k: &str) -> Option<PathBuf> { std::env::var_os(k).map(PathBuf::from).filter(|p| !p.as_os_str().is_empty()) }

/// The places, each with how old a file must be before it goes.
fn places() -> Vec<(PathBuf, Duration)> {
    let day = Duration::from_secs(24 * 3600); let hour = Duration::from_secs(3600);
    let mut v = vec![];
    if let Some(t) = env("TEMP") { v.push((t, day)); }
    if let Some(w) = env("SystemRoot") { v.push((w.join("Temp"), day)); }
    if let Some(l) = env("LOCALAPPDATA") {
        v.push((l.join("Temp"), day));
        v.push((l.join("CrashDumps"), hour));
        for d in ["ReportArchive", "ReportQueue", "Temp"] { v.push((l.join("Microsoft\\Windows\\WER").join(d), hour)); }
        // graphics drivers rebuild these on their own
        for d in ["D3DSCache", "NVIDIA\\DXCache", "NVIDIA\\GLCache", "NVIDIA Corporation\\NV_Cache", "AMD\\DxCache", "AMD\\DxcCache", "AMD\\VkCache", "Intel\\ShaderCache"] { v.push((l.join(d), hour)); }
    }
    if let Some(p) = env("ProgramData") { for d in ["ReportArchive", "ReportQueue", "Temp"] { v.push((p.join("Microsoft\\Windows\\WER").join(d), hour)); } }
    // the same folder can come twice (TEMP inside LOCALAPPDATA): once is enough
    let mut seen = std::collections::HashSet::new();
    v.retain(|(p, _)| seen.insert(p.to_string_lossy().to_lowercase()));
    v
}

fn browser(p: &Path) -> bool {
    p.to_string_lossy().to_lowercase().split(['\\', '/']).any(|s| { BROWSERS.iter().any(|b| s == *b || s.starts_with(&format!("{b} ")) || s.starts_with(&format!("{b}_")) || s.starts_with(&format!("{b}-")) || s.ends_with(&format!(" {b}"))) || PREFIX.iter().any(|b| s.starts_with(b)) })
}

/// Walks `dir` without following links or junctions; `f` gets each old enough file and its size.
fn walk(dir: &Path, age: Duration, depth: u32, f: &mut dyn FnMut(&Path, u64)) {
    if depth > 12 || browser(dir) { return }
    let Ok(rd) = std::fs::read_dir(dir) else { return };
    let now = SystemTime::now();
    for e in rd.flatten() {
        let p = e.path();
        let Ok(m) = std::fs::symlink_metadata(&p) else { continue };
        // a link or junction leads somewhere else: never follow it
        #[cfg(windows)] { use std::os::windows::fs::MetadataExt; if m.file_attributes() & 0x400 != 0 { continue } }
        if m.file_type().is_symlink() { continue }
        if m.is_dir() { walk(&p, age, depth + 1, f); continue }
        let old = m.modified().ok().and_then(|t| now.duration_since(t).ok()).map(|d| d >= age).unwrap_or(false);
        if old && !browser(&p) { f(&p, m.len()); }
    }
}
/// Empty folders left after cleaning go too (not the place itself).
fn prune(dir: &Path, top: bool) {
    if browser(dir) { return }
    let Ok(rd) = std::fs::read_dir(dir) else { return };
    for e in rd.flatten() {
        let p = e.path();
        if let Ok(m) = std::fs::symlink_metadata(&p) { if m.is_dir() && !m.file_type().is_symlink() { prune(&p, false); } }
    }
    if !top { let _ = std::fs::remove_dir(dir); }
}

fn sysdrive() -> String { format!("{}\\", std::env::var("SystemDrive").unwrap_or("C:".into())) }
fn space() -> (u64, u64) {
    let (mut free, mut total) = (0u64, 0u64);
    let d = wide(&sysdrive());
    unsafe { let _ = windows::Win32::Storage::FileSystem::GetDiskFreeSpaceExW(windows::core::PCWSTR(d.as_ptr()), None, Some(&mut total), Some(&mut free)); }
    (free, total)
}
fn bin() -> (u64, u64) {
    use windows::Win32::UI::Shell::*;
    let mut q = SHQUERYRBINFO { cbSize: std::mem::size_of::<SHQUERYRBINFO>() as u32, ..Default::default() };
    let d = wide(&sysdrive());
    if unsafe { SHQueryRecycleBinW(windows::core::PCWSTR(d.as_ptr()), &mut q) }.is_ok() { (q.i64Size.max(0) as u64, q.i64NumItems.max(0) as u64) } else { (0, 0) }
}

fn scan() -> Junk {
    let (mut temp, mut temp_n) = (0, 0);
    for (p, age) in places() { walk(&p, age, 0, &mut |_, n| { temp += n; temp_n += 1; }); }
    let (bin, bin_n) = bin();
    let (free, total) = space();
    Junk { temp, temp_n, bin, bin_n, free, total }
}

/// Cleans and says how much space came back.
fn clean(with_bin: bool) -> u64 {
    let before = space().0;
    for (p, age) in places() {
        walk(&p, age, 0, &mut |f, _| { let _ = std::fs::remove_file(f); });
        prune(&p, true);
    }
    if with_bin {
        use windows::Win32::UI::Shell::*;
        let d = wide(&sysdrive());
        unsafe { let _ = SHEmptyRecycleBinW(None, windows::core::PCWSTR(d.as_ptr()), (SHERB_NOCONFIRMATION | SHERB_NOPROGRESSUI | SHERB_NOSOUND) as u32); }
    }
    space().0.saturating_sub(before)
}

pub fn start(bus: Bus) -> Sender<Cmd> {
    let (tx, rx) = std::sync::mpsc::channel::<Cmd>();
    std::thread::spawn(move || {
        while let Ok(c) = rx.recv() {
            // several asks in a row: the last one counts
            let mut c = c; while let Ok(n) = rx.try_recv() { c = n; }
            match c {
                Cmd::Scan => bus.send(Ev::Junk(scan())),
                Cmd::Clean(b) => { let freed = clean(b); bus.send(Ev::Cleaned(freed)); bus.send(Ev::Junk(scan())); }
            }
        }
    });
    tx
}

#[cfg(test)]
mod t {
    use super::*;
    #[test]
    fn browsers_are_left_alone() {
        for p in ["C:\\Users\\a\\AppData\\Local\\Temp\\Google\\x", "C:\\T\\Mozilla Firefox\\y", "C:\\T\\Yandex\\YandexBrowser\\z", "C:\\T\\Opera Software\\q", "C:\\T\\Microsoft\\Edge\\c", "C:\\T\\chrome_drag1234\\f.png", "C:\\T\\BraveSoftware\\x"] {
            assert!(browser(Path::new(p)), "{p}");
        }
        for p in ["C:\\Users\\a\\AppData\\Local\\Temp\\setup123\\a.tmp", "C:\\Windows\\Temp\\x.log", "C:\\T\\NVIDIA\\DXCache\\a.bin"] { assert!(!browser(Path::new(p)), "{p}"); }
    }
}

/// Self-check: what would go, then clean (without the Recycle Bin), then look again; to clean.log beside the program.
#[cfg(feature = "diag")]
pub fn selftest() {
    let mut log = String::new();
    for (p, age) in places() { let mut n = 0u64; let mut k = 0u64; walk(&p, age, 0, &mut |f, s| { n += s; k += 1; log.push_str(&format!("  {}\n", f.display())); }); log.push_str(&format!("{} : {k} files {n} bytes\n", p.display())); }
    log.push_str(&format!("before {:?}\nfreed {}\nafter {:?}\n", scan(), clean(false), scan()));
    let _ = std::fs::write(std::env::current_exe().unwrap().with_file_name("clean.log"), log);
}
