// Now-playing through the Windows media session API: works with browsers, Spotify, players, Telegram etc.
use crate::bus::*;
use std::sync::mpsc::{channel, RecvTimeoutError, Sender};
use std::time::{Duration, Instant};
use windows::Foundation::TypedEventHandler;
use windows::Media::Control::*;
use windows::Storage::Streams::DataReader;
use windows::Win32::Graphics::Imaging::*;
use windows::Win32::System::Com::*;
use windows::Win32::System::SystemInformation::GetSystemTimeAsFileTime;
use windows::core::Result;

pub enum Cmd { Toggle, Next, Prev, Seek(f64), Switch, Changed }

pub fn start(bus: Bus) -> Sender<Cmd> {
    let (tx, rx) = channel();
    let tx2 = tx.clone();
    std::thread::spawn(move || {
        unsafe { let _ = CoInitializeEx(None, COINIT_MULTITHREADED); }
        let mgr = loop {
            match GlobalSystemMediaTransportControlsSessionManager::RequestAsync().and_then(|o| o.get()) {
                Ok(m) => break m,
                Err(_) => std::thread::sleep(Duration::from_secs(10)),
            }
        };
        let t = tx2.clone();
        let _ = mgr.SessionsChanged(&TypedEventHandler::new(move |_, _| { let _ = t.send(Cmd::Changed); Ok(()) }));
        let t = tx2.clone();
        let _ = mgr.CurrentSessionChanged(&TypedEventHandler::new(move |_, _| { let _ = t.send(Cmd::Changed); Ok(()) }));
        let mut pinned: Option<String> = None;
        let mut hooked: Option<(String, GlobalSystemMediaTransportControlsSession, i64, i64)> = None;
        let mut last = Media::default();
        let mut key = String::new();
        let mut art_tries = 0u32;
        let mut art_at = Instant::now();
        let mut art_id = 0u64;
        let mut next_id = 1u64;
        let mut first = true;
        let mut held: Option<Cmd> = None;
        loop {
            // changes arrive as events; this is only a check that none was missed
            let wait = if last.playing { 2000 } else { 8000 };
            let wait = if art_tries > 0 { 350 } else { wait };
            let cmd = if let Some(c) = held.take() { Some(c) } else if first { None } else {
                match rx.recv_timeout(Duration::from_millis(wait)) { Ok(c) => Some(c), Err(RecvTimeoutError::Timeout) => None, Err(_) => return }
            };
            first = false;
            // players report one change as a burst of events: take them together
            if matches!(cmd, Some(Cmd::Changed)) {
                std::thread::sleep(Duration::from_millis(40));
                while let Ok(c) = rx.try_recv() { if !matches!(c, Cmd::Changed) { held = Some(c); break } }
            }
            let list: Vec<_> = mgr.GetSessions().map(|v| v.into_iter().collect()).unwrap_or_default();
            let id = |s: &GlobalSystemMediaTransportControlsSession| s.SourceAppUserModelId().map(|h| h.to_string()).unwrap_or_default();
            let playing = |s: &GlobalSystemMediaTransportControlsSession| s.GetPlaybackInfo().and_then(|p| p.PlaybackStatus()).map(|x| x == GlobalSystemMediaTransportControlsSessionPlaybackStatus::Playing).unwrap_or(false);
            if let Some(Cmd::Switch) = cmd {
                if !list.is_empty() {
                    let cur = list.iter().position(|s| id(s) == last_app(&hooked)).unwrap_or(0);
                    pinned = Some(id(&list[(cur + 1) % list.len()]));
                }
            }
            let mut ses = pinned.as_ref().and_then(|p| list.iter().find(|s| &id(s) == p).cloned());
            if ses.is_none() { pinned = None; }
            // a paused pinned source gives way to one that is actually playing
            if ses.is_none() { ses = mgr.GetCurrentSession().ok().filter(|s| playing(s)); }
            if ses.is_none() { ses = list.iter().find(|s| playing(s)).cloned(); }
            if ses.is_none() { ses = mgr.GetCurrentSession().ok(); }
            let Some(s) = ses else {
                if last.on || hooked.is_none() && key != "-" { last = Media::default(); key = "-".into(); hooked = None; bus.send(Ev::Media(last.clone())); }
                continue;
            };
            let sid = id(&s);
            if hooked.as_ref().map(|h| h.0 != sid).unwrap_or(true) {
                if let Some(h) = hooked.take() { let _ = h.1.RemovePlaybackInfoChanged(h.2); let _ = h.1.RemoveMediaPropertiesChanged(h.3); }
                let t = tx2.clone();
                let a = s.PlaybackInfoChanged(&TypedEventHandler::new(move |_, _| { let _ = t.send(Cmd::Changed); Ok(()) })).unwrap_or(0);
                let t = tx2.clone();
                let b = s.MediaPropertiesChanged(&TypedEventHandler::new(move |_, _| { let _ = t.send(Cmd::Changed); Ok(()) })).unwrap_or(0);
                hooked = Some((sid.clone(), s.clone(), a, b));
            }
            match cmd {
                Some(Cmd::Toggle) => { let _ = s.TryTogglePlayPauseAsync().and_then(|o| o.get()); std::thread::sleep(Duration::from_millis(140)); }
                Some(Cmd::Next) => { let _ = s.TrySkipNextAsync().and_then(|o| o.get()); }
                Some(Cmd::Prev) => { let _ = s.TrySkipPreviousAsync().and_then(|o| o.get()); }
                Some(Cmd::Seek(p)) => { let _ = s.TryChangePlaybackPositionAsync((p * 1e7) as i64).and_then(|o| o.get()); }
                _ => {}
            }
            let mut m = Media { on: true, app: pretty(&sid), sessions: list.len(), ..Default::default() };
            m.playing = playing(&s);
            if let Ok(c) = s.GetPlaybackInfo().and_then(|p| p.Controls()) {
                m.can_next = c.IsNextEnabled().unwrap_or(false);
                m.can_prev = c.IsPreviousEnabled().unwrap_or(false);
                m.can_seek = c.IsPlaybackPositionEnabled().unwrap_or(false);
            }
            if let Ok(t) = s.GetTimelineProperties() {
                let sec = |x: windows::core::Result<windows::Foundation::TimeSpan>| x.map(|d| d.Duration as f64 / 1e7).unwrap_or(0.);
                let st = sec(t.StartTime());
                m.dur = sec(t.EndTime()) - st;
                m.pos = sec(t.Position()) - st;
                if m.playing {
                    if let Ok(u) = t.LastUpdatedTime() {
                        let f = unsafe { GetSystemTimeAsFileTime() };
                        let now = ((f.dwHighDateTime as i64) << 32) | f.dwLowDateTime as i64;
                        let d = (now - u.UniversalTime) as f64 / 1e7;
                        if d > 0. && d < 86400. { m.pos += d; }
                    }
                }
                m.pos = m.pos.clamp(0., m.dur.max(0.));
                m.at = Some(Instant::now());
            }
            let props = s.TryGetMediaPropertiesAsync().and_then(|o| o.get());
            if let Ok(p) = &props {
                m.title = p.Title().map(|h| h.to_string()).unwrap_or_default();
                m.artist = p.Artist().map(|h| h.to_string()).unwrap_or_default();
                if m.artist.is_empty() { m.artist = p.AlbumTitle().map(|h| h.to_string()).unwrap_or_default(); }
            }
            if m.title.is_empty() { m.title = m.app.clone(); }
            let k = format!("{sid}|{}|{}", m.title, m.artist);
            if k != key { key = k; art_tries = 6; art_at = Instant::now(); art_id = 0; }
            // covers often arrive a moment after the title
            if art_tries > 0 && (art_tries == 6 || art_at.elapsed() > Duration::from_millis(300)) {
                art_tries -= 1; art_at = Instant::now();
                if let Some(a) = props.ok().and_then(|p| cover(&p).ok()) {
                    let mut sum = 1469598103934665603u64;
                    for b in a.2.iter().step_by(97) { sum = (sum ^ *b as u64).wrapping_mul(1099511628211); }
                    if sum != art_id { art_id = sum; next_id += 1; bus.send(Ev::Art(sum, Some(a))); }
                    if art_tries > 2 { art_tries = 2; }
                } else if art_tries == 0 && art_id == 0 { bus.send(Ev::Art(0, None)); }
            }
            let _ = next_id;
            m.art_id = art_id;
            bus.send(Ev::Media(m.clone()));
            last = m;
        }
    });
    tx
}
fn last_app(h: &Option<(String, GlobalSystemMediaTransportControlsSession, i64, i64)>) -> String { h.as_ref().map(|x| x.0.clone()).unwrap_or_default() }

fn pretty(id: &str) -> String {
    let l = id.to_lowercase();
    for (k, v) in [("chrome", "Chrome"), ("msedge", "Edge"), ("firefox", "Firefox"), ("308046b0af4a39cb", "Firefox"), ("opera", "Opera"), ("yandex.music", "Яндекс Музыка"), ("яндекс", "Яндекс Музыка"), ("browser", "Яндекс Браузер"), ("brave", "Brave"), ("spotify", "Spotify"),
        ("telegram", "Telegram"), ("vlc", "VLC"), ("zunemusic", "Медиаплеер"), ("zunevideo", "Кино и ТВ"), ("vk", "VK"), ("discord", "Discord"), ("aimp", "AIMP"), ("itunes", "iTunes"), ("applemusic", "Apple Music")] {
        if l.contains(k) { return v.into() }
    }
    let s = id.rsplit('\\').next().unwrap_or(id).split('!').next().unwrap_or(id);
    s.trim_end_matches(".exe").to_string()
}

fn cover(p: &GlobalSystemMediaTransportControlsSessionMediaProperties) -> Result<(u32, u32, Vec<u8>, [f32; 3])> {
    let st = p.Thumbnail()?.OpenReadAsync()?.get()?;
    let n = st.Size()? as u32;
    if n == 0 || n > 30_000_000 { return Err(windows::core::Error::empty()) }
    let rd = DataReader::CreateDataReader(&st.GetInputStreamAt(0)?)?;
    let n = rd.LoadAsync(n)?.get()?;
    let mut b = vec![0u8; n as usize];
    rd.ReadBytes(&mut b)?;
    let (w, h, px) = decode(&b, 256)?;
    let acc = accent(&px);
    Ok((w, h, px, acc))
}

/// Decode any image to premultiplied BGRA, limiting the short side.
pub fn decode(b: &[u8], lim: u32) -> Result<(u32, u32, Vec<u8>)> {
    unsafe {
        let f: IWICImagingFactory = CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)?;
        let s = f.CreateStream()?;
        s.InitializeFromMemory(b)?;
        let d = f.CreateDecoderFromStream(&s, std::ptr::null(), WICDecodeMetadataCacheOnDemand)?;
        let fr = d.GetFrame(0)?;
        let (mut w, mut h) = (0, 0);
        fr.GetSize(&mut w, &mut h)?;
        let c = f.CreateFormatConverter()?;
        c.Initialize(&fr, &GUID_WICPixelFormat32bppPBGRA, WICBitmapDitherTypeNone, None, 0., WICBitmapPaletteTypeCustom)?;
        let m = w.min(h);
        let mut src: IWICBitmapSource = windows::core::Interface::cast(&c)?;
        if m > lim {
            w = (w * lim / m).max(1); h = (h * lim / m).max(1);
            let sc = f.CreateBitmapScaler()?;
            sc.Initialize(&c, w, h, WICBitmapInterpolationModeFant)?;
            src = windows::core::Interface::cast(&sc)?;
        }
        let mut o = vec![0u8; (w * h * 4) as usize];
        src.CopyPixels(std::ptr::null(), w * 4, &mut o)?;
        Ok((w, h, o))
    }
}

/// Most characterful colour of a cover, lifted so it reads on dark glass.
pub fn accent(px: &[u8]) -> [f32; 3] {
    let mut bins = [[0f32; 4]; 12];
    for p in px.chunks_exact(4).step_by(7) {
        let (b, g, r) = (p[0] as f32 / 255., p[1] as f32 / 255., p[2] as f32 / 255.);
        let (mx, mn) = (r.max(g).max(b), r.min(g).min(b));
        let d = mx - mn;
        if mx < 0.12 || d < 0.08 { continue }
        let h = if mx == r { ((g - b) / d).rem_euclid(6.) } else if mx == g { (b - r) / d + 2. } else { (r - g) / d + 4. };
        let k = ((h * 2.) as usize).min(11);
        let w = d * d / mx;
        for (i, v) in [r * w, g * w, b * w, w].into_iter().enumerate() { bins[k][i] += v; }
    }
    let m = bins.iter().max_by(|a, b| a[3].total_cmp(&b[3])).unwrap();
    if m[3] < 0.5 { return [0.82, 0.86, 0.95] }
    let mut c = [m[0] / m[3], m[1] / m[3], m[2] / m[3]];
    let l = c[0] * 0.3 + c[1] * 0.59 + c[2] * 0.11;
    if l < 0.55 { let t = (0.55 - l) / (1. - l); for v in &mut c { *v += (1. - *v) * t; } }
    c
}
