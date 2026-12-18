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
        let (mut pn, mut pnt) = (net(), Instant::now());
        let mut city = city;
        let mut wt: Option<Instant> = None;
        let mut wlast = Duration::from_secs(0);
        let mut active = false;
        let mut first = true;
        loop {
            match rx.recv_timeout(Duration::from_millis(if first { 1 } else if active { 1000 } else { 10000 })) {
                Ok(Cmd::City(c)) => { city = c; wt = None; }
                Ok(Cmd::Active(a)) => { active = a; if !a { continue } }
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
            let n = net(); let dt = pnt.elapsed().as_secs_f64().max(0.05);
            s.down = n.0.saturating_sub(pn.0) as f64 / dt; s.up = n.1.saturating_sub(pn.1) as f64 / dt; pn = n; pnt = Instant::now();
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
                            None => { if k == 0 { b.send(Ev::Weather(Weather { err: "Нет связи".into(), city: c.clone(), ..Default::default() })); } std::thread::sleep(Duration::from_secs(20 * (k + 1))); }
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

pub(crate) fn http(host: &str, path: &str) -> Option<Vec<u8>> {
    unsafe {
        let s = WinHttpOpen(w!("Capsule/1.0"), WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, None, None, 0);
        if s.is_null() { return None }
        let _ = WinHttpSetTimeouts(s, 6000, 6000, 8000, 8000);
        let (h, p) = (wide(host), wide(path));
        let c = WinHttpConnect(s, PCWSTR(h.as_ptr()), 443, 0);
        let q = if c.is_null() { c } else { WinHttpOpenRequest(c, w!("GET"), PCWSTR(p.as_ptr()), None, None, std::ptr::null(), WINHTTP_FLAG_SECURE) };
        let mut out = None;
        if !q.is_null() && WinHttpSendRequest(q, None, None, 0, 0, 0).is_ok() && WinHttpReceiveResponse(q, std::ptr::null_mut()).is_ok() {
            let mut b = Vec::new(); let mut buf = [0u8; 8192];
            loop {
                let mut n = 0;
                if WinHttpReadData(q, buf.as_mut_ptr() as *mut _, 8192, &mut n).is_err() || n == 0 || b.len() > 2_000_000 { break }
                b.extend_from_slice(&buf[..n as usize]);
            }
            out = Some(b);
        }
        for x in [q, c, s] { if !x.is_null() { let _ = WinHttpCloseHandle(x); } }
        out
    }
}
