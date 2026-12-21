// Updates: the latest release on GitHub, downloaded, checked against its SHA-256 and installed quietly.
use crate::bus::*;
use std::sync::mpsc::{channel, RecvTimeoutError, Sender};
use std::time::{Duration, Instant};
use windows::core::*;
use windows::Win32::Networking::WinHttp::*;
use windows::Win32::Security::Cryptography::*;

pub const REPO: &str = "gandrabols/capsule";
pub enum Cmd { Check, Download(String, String) }

/// "2.10.1" > "2.9.0"
pub fn newer(a: &str, b: &str) -> bool {
    let p = |s: &str| s.trim_start_matches('v').split(['.', '-']).take(3).map(|x| x.parse::<u32>().unwrap_or(0)).collect::<Vec<_>>();
    p(a) > p(b)
}

pub fn start(bus: Bus) -> Sender<Cmd> {
    let (tx, rx) = channel();
    std::thread::spawn(move || {
        // the first look a little after start, then twice a day
        let mut next = Instant::now() + Duration::from_secs(25);
        loop {
            let wait = next.saturating_duration_since(Instant::now());
            match rx.recv_timeout(wait) {
                Ok(Cmd::Check) => { check(&bus); next = Instant::now() + Duration::from_secs(12 * 3600); }
                Ok(Cmd::Download(url, sha)) => match download(&bus, &url, &sha) { Ok(p) => bus.send(Ev::UpdReady(p)), Err(e) => bus.send(Ev::UpdFail(e)) },
                Err(RecvTimeoutError::Timeout) => { check(&bus); next = Instant::now() + Duration::from_secs(12 * 3600); }
                Err(_) => return,
            }
        }
    });
    tx
}

fn check(bus: &Bus) {
    let Some((_, b)) = get("api.github.com", &format!("/repos/{REPO}/releases/latest"), 1 << 20, &mut |_| {}) else { bus.send(Ev::UpdFail("Нет связи с GitHub".into())); return };
    let Ok(v) = serde_json::from_slice::<serde_json::Value>(&b) else { bus.send(Ev::UpdFail("GitHub ответил непонятно".into())); return };
    let tag = v["tag_name"].as_str().unwrap_or("").trim_start_matches('v').to_string();
    if tag.is_empty() { bus.send(Ev::Upd(None)); return }
    let asset = v["assets"].as_array().and_then(|a| a.iter().find(|x| x["name"].as_str().map(|n| n.ends_with("Setup.exe")).unwrap_or(false)).cloned());
    match asset {
        Some(a) if newer(&tag, env!("CARGO_PKG_VERSION")) => {
            let url = a["browser_download_url"].as_str().unwrap_or("").to_string();
            let sha = a["digest"].as_str().unwrap_or("").trim_start_matches("sha256:").to_lowercase();
            bus.send(Ev::Upd(Some((tag, url, sha))));
        }
        _ => bus.send(Ev::Upd(None)),
    }
}

fn download(bus: &Bus, url: &str, sha: &str) -> std::result::Result<String, String> {
    let rest = url.strip_prefix("https://").ok_or("Странная ссылка")?;
    let (host, path) = rest.split_once('/').map(|(h, p)| (h, format!("/{p}"))).ok_or("Странная ссылка")?;
    let mut last = 0.;
    let (code, b) = get(host, &path, 200 << 20, &mut |p| { if p - last > 0.02 { last = p; bus.send(Ev::UpdProg(p)); } }).ok_or("Не получилось скачать")?;
    if code != 200 || b.len() < 300_000 || &b[..2] != b"MZ" { return Err("Скачалось что-то не то".into()) }
    // the file must be exactly the one GitHub lists for this release
    if !sha.is_empty() && sha256(&b) != sha { return Err("Контрольная сумма не совпала".into()) }
    let p = std::env::temp_dir().join("Capsule-Setup.exe");
    std::fs::write(&p, &b).map_err(|e| e.to_string())?;
    Ok(p.to_string_lossy().into_owned())
}

pub fn sha256(b: &[u8]) -> String {
    let mut out = [0u8; 32];
    unsafe { let _ = BCryptHash(BCRYPT_SHA256_ALG_HANDLE, None, b, &mut out); }
    out.iter().map(|x| format!("{x:02x}")).collect()
}

/// GET over HTTPS (redirects followed), at most `max` bytes; reports progress 0..1 when the size is known.
fn get(host: &str, path: &str, max: usize, prog: &mut dyn FnMut(f32)) -> Option<(u32, Vec<u8>)> {
    unsafe {
        let s = WinHttpOpen(w!("Capsule-Updater"), WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, None, None, 0);
        if s.is_null() { return None }
        let _ = WinHttpSetTimeouts(s, 8000, 8000, 15000, 30000);
        let (h, p) = (wide(host), wide(path));
        let c = WinHttpConnect(s, PCWSTR(h.as_ptr()), 443, 0);
        let q = if c.is_null() { c } else { WinHttpOpenRequest(c, w!("GET"), PCWSTR(p.as_ptr()), None, None, std::ptr::null(), WINHTTP_FLAG_SECURE) };
        let mut out = None;
        let hdr = wide("Accept: application/vnd.github+json\r\nX-GitHub-Api-Version: 2022-11-28\r\n");
        if !q.is_null() && WinHttpSendRequest(q, Some(&hdr[..hdr.len() - 1]), None, 0, 0, 0).is_ok() && WinHttpReceiveResponse(q, std::ptr::null_mut()).is_ok() {
            let num = |flag: u32| { let mut v = 0u32; let mut n = 4u32; if WinHttpQueryHeaders(q, flag | WINHTTP_QUERY_FLAG_NUMBER, PCWSTR::null(), Some(&mut v as *mut u32 as *mut _), &mut n, std::ptr::null_mut()).is_ok() { v } else { 0 } };
            let code = num(WINHTTP_QUERY_STATUS_CODE); let total = num(WINHTTP_QUERY_CONTENT_LENGTH) as usize;
            let mut b = Vec::with_capacity(total.min(max)); let mut buf = vec![0u8; 64 * 1024];
            loop {
                let mut n = 0;
                if WinHttpReadData(q, buf.as_mut_ptr() as *mut _, buf.len() as u32, &mut n).is_err() || n == 0 { break }
                b.extend_from_slice(&buf[..n as usize]);
                if total > 0 { prog(b.len() as f32 / total as f32); }
                if b.len() > max { b.clear(); break }
            }
            if total == 0 || b.len() == total { out = Some((code, b)); }
        }
        for x in [q, c, s] { if !x.is_null() { let _ = WinHttpCloseHandle(x); } }
        out
    }
}

/// Downloads `url` straight into a file (for big ones such as FFmpeg), with progress 0..1 and HTTP Range resume.
pub fn get_file(url: &str, to: &std::path::Path, prog: &mut dyn FnMut(f32)) -> std::result::Result<(), String> {
    use std::io::{Seek, SeekFrom, Write};
    let rest = url.strip_prefix("https://").ok_or("Странная ссылка")?;
    let (host, path) = rest.split_once('/').map(|(h, p)| (h, format!("/{p}"))).ok_or("Странная ссылка")?;
    let tmp = to.with_extension("part");
    let mut ok = false;
    for attempt in 0..3 {
        let mut have = std::fs::metadata(&tmp).map(|m| m.len()).unwrap_or(0);
        let res = unsafe {
            let s = WinHttpOpen(w!("Capsule"), WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, None, None, 0);
            let (h, p) = (wide(host), wide(&path));
            let c = if s.is_null() { s } else { let _ = WinHttpSetTimeouts(s, 10000, 10000, 20000, 60000); WinHttpConnect(s, PCWSTR(h.as_ptr()), 443, 0) };
            let q = if c.is_null() { c } else { WinHttpOpenRequest(c, w!("GET"), PCWSTR(p.as_ptr()), None, None, std::ptr::null(), WINHTTP_FLAG_SECURE) };
            let hdr_str = if have > 0 { format!("Range: bytes={have}-\r\n") } else { String::new() };
            let hdr_w = if !hdr_str.is_empty() { Some(wide(&hdr_str)) } else { None };
            let hdr_slice = hdr_w.as_ref().map(|v| &v[..v.len() - 1]);
            let mut done_ok = false;
            if !q.is_null() && WinHttpSendRequest(q, hdr_slice, None, 0, 0, 0).is_ok() && WinHttpReceiveResponse(q, std::ptr::null_mut()).is_ok() {
                let num = |flag: u32| { let mut v = 0u32; let mut n = 4u32; if WinHttpQueryHeaders(q, flag | WINHTTP_QUERY_FLAG_NUMBER, PCWSTR::null(), Some(&mut v as *mut u32 as *mut _), &mut n, std::ptr::null_mut()).is_ok() { v } else { 0 } };
                let (code, clen) = (num(WINHTTP_QUERY_STATUS_CODE), num(WINHTTP_QUERY_CONTENT_LENGTH) as u64);
                if code == 200 || code == 206 || code == 416 {
                    if code == 416 {
                        done_ok = true;
                    } else {
                        let f_res = if code == 206 && have > 0 {
                            std::fs::OpenOptions::new().create(true).write(true).open(&tmp).and_then(|mut f| { f.seek(SeekFrom::Start(have))?; Ok(f) })
                        } else {
                            have = 0;
                            std::fs::File::create(&tmp)
                        };
                        if let Ok(mut f) = f_res {
                            let total = if clen > 0 { have + clen } else { 0 };
                            let (mut got, mut buf, mut last) = (have, vec![0u8; 256 * 1024], 0f32);
                            loop {
                                let mut n = 0;
                                if WinHttpReadData(q, buf.as_mut_ptr() as *mut _, buf.len() as u32, &mut n).is_err() { break }
                                if n == 0 { done_ok = total == 0 || got == total; break }
                                if f.write_all(&buf[..n as usize]).is_err() { break }
                                got += n as u64;
                                if total > 0 { let p = got as f32 / total as f32; if p - last > 0.01 { last = p; prog(p); } }
                            }
                            let _ = f.flush();
                        }
                    }
                }
            }
            for x in [q, c, s] { if !x.is_null() { let _ = WinHttpCloseHandle(x); } }
            done_ok
        };
        if res { ok = true; break; }
        if attempt < 2 { std::thread::sleep(Duration::from_millis(600)); }
    }
    if !ok { return Err("Не получилось скачать (попробуй ещё раз для докачки)".into()) }
    let _ = std::fs::remove_file(to);
    std::fs::rename(&tmp, to).map_err(|e| e.to_string())
}

/// Just `len` bytes of `url`, from `from` on (HTTP range), redirects followed.
pub fn get_range(url: &str, from: u64, len: u64) -> std::result::Result<Vec<u8>, String> {
    let rest = url.strip_prefix("https://").ok_or("Странная ссылка")?;
    let (host, path) = rest.split_once('/').map(|(h, p)| (h, format!("/{p}"))).ok_or("Странная ссылка")?;
    unsafe {
        let s = WinHttpOpen(w!("Capsule"), WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, None, None, 0);
        let (h, p) = (wide(host), wide(&path));
        let c = if s.is_null() { s } else { let _ = WinHttpSetTimeouts(s, 10000, 10000, 20000, 60000); WinHttpConnect(s, PCWSTR(h.as_ptr()), 443, 0) };
        let q = if c.is_null() { c } else { WinHttpOpenRequest(c, w!("GET"), PCWSTR(p.as_ptr()), None, None, std::ptr::null(), WINHTTP_FLAG_SECURE) };
        let hdr = wide(&format!("Range: bytes={}-{}\r\n", from, from + len - 1));
        let mut out = Err("Не получилось скачать".to_string());
        if !q.is_null() && WinHttpSendRequest(q, Some(&hdr[..hdr.len() - 1]), None, 0, 0, 0).is_ok() && WinHttpReceiveResponse(q, std::ptr::null_mut()).is_ok() {
            let mut v = 0u32; let mut n = 4u32;
            let code = if WinHttpQueryHeaders(q, WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER, PCWSTR::null(), Some(&mut v as *mut u32 as *mut _), &mut n, std::ptr::null_mut()).is_ok() { v } else { 0 };
            let mut b = Vec::with_capacity(len as usize); let mut buf = vec![0u8; 256 * 1024];
            // a server that ignores ranges sends everything: then read up to the end of the part we need
            let want = if code == 206 { len } else { from + len };
            loop {
                let mut k = 0;
                if WinHttpReadData(q, buf.as_mut_ptr() as *mut _, buf.len() as u32, &mut k).is_err() || k == 0 { break }
                b.extend_from_slice(&buf[..k as usize]);
                if b.len() as u64 >= want { break }
            }
            if code == 206 { out = Ok(b) } else if code == 200 && b.len() as u64 > from { out = Ok(b[from as usize..].to_vec()) }
        }
        for x in [q, c, s] { if !x.is_null() { let _ = WinHttpCloseHandle(x); } }
        out
    }
}
