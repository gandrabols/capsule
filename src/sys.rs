use crate::bus::*;
use std::sync::mpsc::{channel, RecvTimeoutError, Sender};
use std::time::{Duration, Instant};
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::Networking::WinHttp::*;
use windows::Win32::NetworkManagement::IpHelper::*;
use windows::Win32::Storage::FileSystem::GetDiskFreeSpaceExW;
use windows::Win32::System::Power::*;
use windows::Win32::System::SystemInformation::*;
use windows::Win32::System::Threading::GetSystemTimes;

pub enum Cmd { City(String), Active(bool) }

fn ft(f: FILETIME) -> u64 { ((f.dwHighDateTime as u64) << 32) | f.dwLowDateTime as u64 }
fn net() -> (u64, u64) {
    unsafe {
        let mut t: *mut MIB_IF_TABLE2 = std::ptr::null_mut();
        if GetIfTable2(&mut t).is_err() || t.is_null() { return (0, 0) }
        let rows = std::slice::from_raw_parts((*t).Table.as_ptr(), (*t).NumEntries as usize);
        // physical adapters only, otherwise virtual ones are counted twice
        let s = rows.iter().filter(|r| r.InterfaceAndOperStatusFlags._bitfield & 1 == 1).fold((0, 0), |a, r| (a.0 + r.InOctets, a.1 + r.OutOctets));
        FreeMibTable(t as *const _);
        s
    }
}

pub fn start(bus: Bus, city: String) -> Sender<Cmd> {
    let (tx, rx) = channel();
    std::thread::spawn(move || unsafe {
        let (mut pi, mut pt) = (0u64, 0u64);
        let (mut pn, mut pnt) = ((0u64, 0u64), Instant::now());
        let mut city = city;
        let mut wt: Option<Instant> = None;
        let mut wlast = Duration::from_secs(0);
        let mut active = false;
        let mut first = true;
        loop {
            match rx.recv_timeout(Duration::from_millis(if first { 1 } else if active { 2000 } else { 30000 })) {
                Ok(Cmd::City(c)) => { city = c; wt = None; }
                Ok(Cmd::Active(a)) => { active = a; if !a { continue } pn = net(); pnt = Instant::now(); }
                Err(RecvTimeoutError::Timeout) => {}
                Err(_) => return,
            }
            first = false;
            let mut s = Stats::default();
            let (mut i, mut k, mut u) = (FILETIME::default(), FILETIME::default(), FILETIME::default());
            if GetSystemTimes(Some(&mut i), Some(&mut k), Some(&mut u)).is_ok() {
                let (id, tot) = (ft(i), ft(k) + ft(u));
                if pt != 0 && tot > pt { s.cpu = (1. - (id - pi) as f32 / (tot - pt) as f32).clamp(0., 1.); }
                pi = id; pt = tot;
            }
            let mut m = MEMORYSTATUSEX { dwLength: std::mem::size_of::<MEMORYSTATUSEX>() as u32, ..Default::default() };
            if GlobalMemoryStatusEx(&mut m).is_ok() {
                s.ram = m.dwMemoryLoad as f32 / 100.; s.ram_total = m.ullTotalPhys as f32 / 1073741824.; s.ram_used = s.ram_total - m.ullAvailPhys as f32 / 1073741824.;
            }
            let (mut fr, mut tt) = (0u64, 0u64);
            let drv = wide(&format!("{}\\", std::env::var("SystemDrive").unwrap_or("C:".into())));
            if GetDiskFreeSpaceExW(PCWSTR(drv.as_ptr()), None, Some(&mut tt), Some(&mut fr)).is_ok() && tt > 0 { s.disk = 1. - fr as f32 / tt as f32; s.disk_free = fr as f32 / 1073741824.; }
            // the list of adapters is slow to get: only while somebody looks at the speed
            if active && pnt.elapsed().as_millis() > 200 {
                let n = net(); let dt = pnt.elapsed().as_secs_f64();
                s.down = n.0.saturating_sub(pn.0) as f64 / dt; s.up = n.1.saturating_sub(pn.1) as f64 / dt; pn = n; pnt = Instant::now();
            }
            let mut p = SYSTEM_POWER_STATUS::default();
            if GetSystemPowerStatus(&mut p).is_ok() && p.BatteryFlag & 128 == 0 && p.BatteryLifePercent <= 100 { s.bat = Some((p.BatteryLifePercent as f32 / 100., p.ACLineStatus == 1)); }
            bus.send(Ev::Stats(s));
            if !city.trim().is_empty() && wt.map(|t| t.elapsed() > wlast).unwrap_or(true) {
                wt = Some(Instant::now());
                // network calls live on their own thread so the gauges never stall
                wlast = Duration::from_secs(1200);
                let (b, c) = (bus.clone(), city.clone());
                std::thread::spawn(move || {
                    for k in 0..4 {
                        match weather(&c) {
                            Some(w) => { b.send(Ev::Weather(w)); return }
                            None => { if k == 0 { { let r = why(); b.send(Ev::Weather(Weather { err: if r.is_empty() { "Нет связи".into() } else { format!("Нет связи: {r}") }, city: c.clone(), ..Default::default() })); } } std::thread::sleep(Duration::from_secs(20 * (k + 1))); }
                        }
                    }
                });
            }
        }
    });
    tx
}

pub fn weather(city: &str) -> Option<Weather> {
    let g = http("geocoding-api.open-meteo.com", &format!("/v1/search?name={}&count=1&language=ru", enc(city.trim())))?;
    let g: serde_json::Value = serde_json::from_slice(&g).ok()?;
    let Some(r) = g["results"].get(0) else { return Some(Weather { err: "Город не найден".into(), city: city.into(), ..Default::default() }) };
    let w = http("api.open-meteo.com", &format!("/v1/forecast?latitude={}&longitude={}&current=temperature_2m,apparent_temperature,weather_code,is_day&daily=weather_code,temperature_2m_max,temperature_2m_min&timezone=auto&forecast_days=4", r["latitude"], r["longitude"]))?;
    let w: serde_json::Value = serde_json::from_slice(&w).ok()?;
    let c = &w["current"]; let d = &w["daily"];
    let f = |v: &serde_json::Value| v.as_f64().unwrap_or(0.) as f32;
    let days = (0..4).filter_map(|i| Some((d["time"][i].as_str()?.to_string(), d["weather_code"][i].as_i64()? as i32, f(&d["temperature_2m_max"][i]), f(&d["temperature_2m_min"][i])))).collect();
    Some(Weather { ok: c["temperature_2m"].is_number(), city: r["name"].as_str().unwrap_or(city).into(), temp: f(&c["temperature_2m"]), feels: f(&c["apparent_temperature"]), code: c["weather_code"].as_i64().unwrap_or(0) as i32, day: c["is_day"].as_i64() == Some(1), days, err: String::new() })
}
pub(crate) fn enc(s: &str) -> String { s.bytes().map(|b| if b.is_ascii_alphanumeric() { (b as char).to_string() } else { format!("%{b:02X}") }).collect() }

static LAST: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

/// The proxy Windows is set to use for https (VPN apps and bypass tools usually set one): "host:port".
/// Explicit settings first, then a PAC script or auto-detection, asked for this very host.
pub fn sysproxy() -> Option<String> {
    unsafe {
        // what VPN apps and bypass tools write: ProxyEnable / ProxyServer under Internet Settings
        if let Some(p) = reg_proxy() { return Some(p) }
        let mut c = WINHTTP_CURRENT_USER_IE_PROXY_CONFIG::default();
        if WinHttpGetIEProxyConfigForCurrentUser(&mut c).is_err() { return None }
        let take = |p: PWSTR| -> Option<String> { if p.is_null() { return None } let s = p.to_string().ok(); let _ = GlobalFree(Some(HGLOBAL(p.0 as _))); s };
        let (list, pac, auto) = (take(c.lpszProxy), take(c.lpszAutoConfigUrl), c.fAutoDetect.as_bool());
        let _ = take(c.lpszProxyBypass);
        if let Some(p) = list.as_deref().and_then(pick) { return Some(p) }
        if pac.is_none() && !auto { return None }
        let s = WinHttpOpen(w!("Capsule/1.0"), WINHTTP_ACCESS_TYPE_NO_PROXY, None, None, 0);
        if s.is_null() { return None }
        let pacw = pac.as_deref().map(wide);
        let mut o = WINHTTP_AUTOPROXY_OPTIONS { fAutoLogonIfChallenged: true.into(), ..Default::default() };
        if let Some(u) = &pacw { o.dwFlags = WINHTTP_AUTOPROXY_CONFIG_URL; o.lpszAutoConfigUrl = PCWSTR(u.as_ptr()); }
        else { o.dwFlags = WINHTTP_AUTOPROXY_AUTO_DETECT; o.dwAutoDetectFlags = WINHTTP_AUTO_DETECT_TYPE_DHCP | WINHTTP_AUTO_DETECT_TYPE_DNS_A; }
        let mut info = WINHTTP_PROXY_INFO::default();
        let r = WinHttpGetProxyForUrl(s, w!("https://api.open-meteo.com/"), &mut o, &mut info).is_ok();
        let _ = WinHttpCloseHandle(s);
        let p = take(info.lpszProxy); let _ = take(info.lpszProxyBypass);
        if r { p.as_deref().and_then(pick) } else { None }
    }
}
fn reg_proxy() -> Option<String> {
    use windows::Win32::System::Registry::*;
    unsafe {
        let key = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Internet Settings");
        let mut on = 0u32; let mut n = 4u32;
        if RegGetValueW(HKEY_CURRENT_USER, key, w!("ProxyEnable"), RRF_RT_REG_DWORD, None, Some(&mut on as *mut u32 as *mut _), Some(&mut n)).is_err() || on == 0 { return None }
        let mut buf = vec![0u16; 1024]; let mut n = (buf.len() * 2) as u32;
        if RegGetValueW(HKEY_CURRENT_USER, key, w!("ProxyServer"), RRF_RT_REG_SZ, None, Some(buf.as_mut_ptr() as *mut _), Some(&mut n)).is_err() { return None }
        let s = String::from_utf16_lossy(&buf[..(n as usize / 2)]); pick(s.trim_end_matches('\0'))
    }
}

/// From "1.2.3.4:8080" or "http=a:1;https=b:2;socks=c:3" the one an https request would use. SOCKS is left out.
fn pick(list: &str) -> Option<String> {
    let items: Vec<&str> = list.split([';', ' ']).map(str::trim).filter(|x| !x.is_empty()).collect();
    let by = |k: &str| items.iter().find_map(|x| x.strip_prefix(k)).map(str::to_string);
    let p = by("https=").or_else(|| by("http=")).or_else(|| items.iter().find(|x| !x.contains('=')).map(|x| x.to_string()))?;
    let p = p.trim_start_matches("http://").trim_start_matches("https://").trim_end_matches('/').to_string();
    if p.is_empty() { None } else { Some(p) }
}

/// What went wrong with the last web request, in plain words.
pub fn why() -> String {
    match LAST.load(std::sync::atomic::Ordering::Relaxed) {
        12007 => "нет интернета".into(),
        12029 | 12030 | 12031 => "не пускает VPN или антивирус".into(),
        12002 => "сеть не отвечает".into(),
        12175 | 12157 | 12045 | 12038 | 12037 | 12169 => "проверь дату и время".into(),
        0 => String::new(),
        n if n > 100_000 => format!("сайт ответил {}", n - 100_000),
        n => format!("ошибка {n}"),
    }
}

/// A line in %LOCALAPPDATA%\Capsule\net.log, to see later why the network didn't work. Small, keeps the end.
pub fn netlog(line: &str) {
    let d = std::path::PathBuf::from(std::env::var("LOCALAPPDATA").unwrap_or(".".into())).join(crate::NAME);
    let _ = std::fs::create_dir_all(&d); let f = d.join("net.log");
    let mut old = std::fs::read_to_string(&f).unwrap_or_default();
    if old.len() > 100_000 { old = old[old.len() - 60_000..].split_once('\n').map(|x| x.1.to_string()).unwrap_or_default(); }
    let t = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
    let _ = std::fs::write(&f, format!("{old}{t} {line}\n"));
}

/// GET over https. Windows' own proxy rules first; then the proxy a VPN or bypass tool set; then straight out.
pub(crate) fn http(host: &str, path: &str) -> Option<Vec<u8>> {
    let px = sysproxy();
    let mut ways: Vec<Option<Option<&str>>> = vec![None];              // None = automatic
    if let Some(p) = px.as_deref() { ways.push(Some(Some(p))); }        // that proxy by name
    ways.push(Some(None));                                              // no proxy
    let mut errs = vec![];
    for w in ways {
        if let Some(b) = http1(host, path, w) { LAST.store(0, std::sync::atomic::Ordering::Relaxed); return Some(b) }
        errs.push(LAST.load(std::sync::atomic::Ordering::Relaxed));
    }
    // when a VPN's proxy is set, its answer is the one that tells what is wrong
    if px.is_some() { LAST.store(errs[1], std::sync::atomic::Ordering::Relaxed); }
    netlog(&format!("http {host}: {} (proxy {:?})", why(), px));
    None
}
fn http1(host: &str, path: &str, way: Option<Option<&str>>) -> Option<Vec<u8>> {
    unsafe {
        let pw = way.flatten().map(wide);
        let s = match (way, &pw) {
            (None, _) => WinHttpOpen(w!("Capsule/1.0"), WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, None, None, 0),
            (Some(Some(_)), Some(p)) => WinHttpOpen(w!("Capsule/1.0"), WINHTTP_ACCESS_TYPE_NAMED_PROXY, PCWSTR(p.as_ptr()), w!("<local>"), 0),
            _ => WinHttpOpen(w!("Capsule/1.0"), WINHTTP_ACCESS_TYPE_NO_PROXY, None, None, 0),
        };
        if s.is_null() { LAST.store(GetLastError().0, std::sync::atomic::Ordering::Relaxed); return None }
        let _ = WinHttpSetTimeouts(s, 6000, 6000, 8000, 8000);
        let (h, p) = (wide(host), wide(path));
        let c = WinHttpConnect(s, PCWSTR(h.as_ptr()), 443, 0);
        let q = if c.is_null() { c } else { WinHttpOpenRequest(c, w!("GET"), PCWSTR(p.as_ptr()), None, None, std::ptr::null(), WINHTTP_FLAG_SECURE) };
        let mut out = None;
        if !q.is_null() && WinHttpSendRequest(q, None, None, 0, 0, 0).is_ok() && WinHttpReceiveResponse(q, std::ptr::null_mut()).is_ok() {
            let mut code = 0u32; let mut n = 4u32;
            let _ = WinHttpQueryHeaders(q, WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER, PCWSTR::null(), Some(&mut code as *mut u32 as *mut _), &mut n, std::ptr::null_mut());
            let mut b = Vec::new(); let mut buf = [0u8; 8192];
            loop {
                let mut n = 0;
                if WinHttpReadData(q, buf.as_mut_ptr() as *mut _, 8192, &mut n).is_err() || n == 0 || b.len() > 2_000_000 { break }
                b.extend_from_slice(&buf[..n as usize]);
            }
            // a proxy or a block page answering instead of the site is not an answer
            if (200..300).contains(&code) { out = Some(b) } else { LAST.store(100_000 + code, std::sync::atomic::Ordering::Relaxed); }
        } else { LAST.store(GetLastError().0, std::sync::atomic::Ordering::Relaxed); }
        for x in [q, c, s] { if !x.is_null() { let _ = WinHttpCloseHandle(x); } }
        out
    }
}

/// The Downloads folder: received files go there.
pub fn downloads() -> std::path::PathBuf {
    use std::path::PathBuf;
    unsafe {
        use windows::Win32::UI::Shell::*;
        SHGetKnownFolderPath(&FOLDERID_Downloads, KF_FLAG_DEFAULT, None).ok().and_then(|p| { let s = p.to_string().ok(); windows::Win32::System::Com::CoTaskMemFree(Some(p.0 as *const _)); s }).map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from(std::env::var("USERPROFILE").unwrap_or_default()).join("Downloads"))
    }
}
