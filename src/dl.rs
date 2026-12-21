// Video downloads from YouTube and other sites: yt-dlp does the work, FFmpeg joins and converts. Both are fetched once, on first use.
use crate::bus::*;
use std::collections::HashMap;
use std::io::{BufRead, BufReader};
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, SystemTime};

const NO_WINDOW: u32 = 0x0800_0000;
const YTDLP: &str = "https://github.com/yt-dlp/yt-dlp/releases/latest/download/yt-dlp.exe";
/// YouTube now hands out JavaScript puzzles; yt-dlp solves them with a small JS engine next to it.
const QJS: &str = "https://github.com/quickjs-ng/quickjs/releases/latest/download/qjs-windows-x86_64.exe";
const FFMPEG: &str = "https://github.com/yt-dlp/FFmpeg-Builds/releases/download/latest/ffmpeg-master-latest-win64-gpl.zip";

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Kind { V1080, V1440, Mp3, Wav, NoBg, P2p }
impl Kind {
    pub fn label(self) -> &'static str { match self { Kind::V1080 => "Видео", Kind::V1440 => "Видео 2K", Kind::Mp3 => "MP3", Kind::Wav => "WAV", Kind::NoBg => "Без фона", Kind::P2p => "Другу" } }
    fn args(self) -> Vec<&'static str> {
        match self {
            // the highest up to 1080p (so less, when the video has no 1080p), H.264 when there is a choice: plays anywhere
            Kind::V1080 => vec!["-f", "bv*[height<=1080]+ba/b[height<=1080]/bv*+ba/b", "-S", "res,vcodec:h264,acodec:m4a", "--merge-output-format", "mp4"],
            Kind::V1440 => vec!["-f", "bv*[height<=1440]+ba/b[height<=1440]/bv*+ba/b", "-S", "res,vcodec:h264,acodec:m4a", "--merge-output-format", "mp4"],
            Kind::Mp3 => vec!["-f", "ba/b", "-x", "--audio-format", "mp3", "--audio-quality", "320K", "--embed-thumbnail", "--embed-metadata"],
            Kind::Wav => vec!["-f", "ba/b", "-x", "--audio-format", "wav"],
            Kind::NoBg | Kind::P2p => vec![],
        }
    }
}

pub enum Cmd { Info(u64, String), Start(u64, String, Kind), Cancel(u64) }

/// The 11-character video id in any YouTube link.
pub fn video_id(u: &str) -> Option<String> {
    let ok = |s: &str| { let s: String = s.chars().take_while(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_').collect(); if s.len() == 11 { Some(s) } else { None } };
    for k in ["v=", "youtu.be/", "/shorts/", "/live/", "/embed/"] { if let Some(i) = u.find(k) { if let Some(x) = ok(&u[i + k.len()..]) { return Some(x) } } }
    None
}
/// Video sites people use most, with the names the capsule shows. yt-dlp knows many more.
const SITES: &[(&str, &str)] = &[
    ("youtube.com", "YouTube"), ("youtu.be", "YouTube"), ("tiktok.com", "TikTok"), ("instagram.com", "Instagram"),
    ("vk.com", "VK"), ("vk.ru", "VK"), ("vkvideo.ru", "VK Видео"), ("x.com", "X"), ("twitter.com", "X"),
    ("twitch.tv", "Twitch"), ("reddit.com", "Reddit"), ("redd.it", "Reddit"), ("facebook.com", "Facebook"), ("fb.watch", "Facebook"),
    ("vimeo.com", "Vimeo"), ("dailymotion.com", "Dailymotion"), ("soundcloud.com", "SoundCloud"), ("rutube.ru", "Rutube"),
    ("ok.ru", "Одноклассники"), ("bilibili.com", "Bilibili"), ("pinterest.com", "Pinterest"), ("pin.it", "Pinterest"),
    ("threads.net", "Threads"), ("threads.com", "Threads"), ("bsky.app", "Bluesky"), ("kick.com", "Kick"), ("streamable.com", "Streamable"),
];
fn host(u: &str) -> String {
    let h = u.split("://").nth(1).unwrap_or(u).split(['/', '?', '#']).next().unwrap_or("").to_lowercase();
    h.trim_start_matches("www.").trim_start_matches("m.").to_string()
}
fn known(h: &str) -> Option<&'static str> { SITES.iter().find(|(d, _)| h == *d || h.ends_with(&format!(".{d}"))).map(|x| x.1) }
/// Where a link leads, as the capsule names it: "TikTok", or the site's own address.
pub fn site(u: &str) -> String { let h = host(u); known(&h).map(str::to_string).unwrap_or(h) }
/// The link to download in a piece of text: one from a known video site first, else any web link (yt-dlp knows about 1800 sites).
pub fn find_link(t: &str) -> Option<String> {
    let links: Vec<String> = t.split(|c: char| c.is_whitespace() || c == '"' || c == '<' || c == '>' || c == '\'' || c == '(' || c == ')')
        .map(|w| w.trim_end_matches(|c: char| ".,;!?»".contains(c)))
        .filter_map(|w| {
            let l = w.to_lowercase();
            if l.starts_with("http://") || l.starts_with("https://") { Some(w.to_string()) }
            else if known(&host(&format!("https://{w}"))).is_some() && w.contains('/') { Some(format!("https://{w}")) }
            else { None }
        })
        .filter(|w| host(w).contains('.'))
        .collect();
    let yt = |w: &String| { let h = host(w); h != "youtube.com" && h != "youtu.be" || video_id(w).is_some() };
    links.iter().find(|w| known(&host(w)).is_some() && yt(w)).or_else(|| links.iter().find(|w| known(&host(w)).is_none())).cloned()
}

fn tools() -> PathBuf { PathBuf::from(std::env::var("LOCALAPPDATA").unwrap_or(".".into())).join(crate::NAME).join("tools") }
pub fn downloads() -> PathBuf {
    unsafe {
        use windows::Win32::UI::Shell::*;
        SHGetKnownFolderPath(&FOLDERID_Downloads, KF_FLAG_DEFAULT, None).ok().and_then(|p| { let s = p.to_string().ok(); windows::Win32::System::Com::CoTaskMemFree(Some(p.0 as *const _)); s }).map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from(std::env::var("USERPROFILE").unwrap_or_default()).join("Downloads"))
    }
}

pub fn start(bus: Bus) -> std::sync::mpsc::Sender<Cmd> {
    let (tx, rx) = std::sync::mpsc::channel::<Cmd>();
    let kids: Arc<Mutex<HashMap<u64, Child>>> = Arc::default();
    let ready = Arc::new(Mutex::new(()));
    std::thread::spawn(move || {
        while let Ok(c) = rx.recv() {
            match c {
                Cmd::Info(id, url) => { thumb(&bus, id, &url); let (b, r) = (bus.clone(), ready.clone()); std::thread::spawn(move || { if prepare(&b, &r).is_ok() { info(&b, id, &url); } else { b.send(Ev::DlInfo(id, Err("Не получилось подготовить загрузчик".into()))) } }); }
                Cmd::Start(id, url, k) => { let (b, r, ks) = (bus.clone(), ready.clone(), kids.clone()); std::thread::spawn(move || { let res = prepare(&b, &r).and_then(|_| run(&b, &ks, id, &url, k)); b.send(Ev::DlDone(id, res)); }); }
                Cmd::Cancel(id) => { if let Some(mut c) = kids.lock().unwrap().remove(&id) { let _ = c.kill(); } }
            }
        }
    });
    tx
}

/// yt-dlp and FFmpeg next to Capsule's settings; fetched the first time, yt-dlp kept fresh (YouTube changes often).
fn prepare(bus: &Bus, lock: &Mutex<()>) -> Result<(), String> {
    let _g = lock.lock().unwrap();
    let d = tools(); std::fs::create_dir_all(&d).map_err(|e| e.to_string())?;
    let y = d.join("yt-dlp.exe");
    if !y.exists() {
        bus.send(Ev::DlPrep(0., "Скачиваю загрузчик (один раз)".into()));
        crate::upd::get_file(YTDLP, &y, &mut |p| bus.send(Ev::DlPrep(p * 0.2, "Скачиваю загрузчик (один раз)".into())))?;
    } else if std::fs::metadata(&y).and_then(|m| m.modified()).map(|t| SystemTime::now().duration_since(t).unwrap_or_default() > Duration::from_secs(3 * 86400)).unwrap_or(false) {
        // older than three days: let it update itself; the time stamp moves on either way
        let _ = Command::new(&y).arg("-U").creation_flags(NO_WINDOW).stdout(Stdio::null()).stderr(Stdio::null()).status();
        let _ = std::fs::File::options().append(true).open(&y).and_then(|f| f.set_modified(SystemTime::now()));
    }
    let j = d.join("qjs.exe");
    if !j.exists() {
        bus.send(Ev::DlPrep(0.2, "Скачиваю загрузчик (один раз)".into()));
        crate::upd::get_file(QJS, &j, &mut |_| {})?;
    }
    if !d.join("ffmpeg.exe").exists() {
        let z = d.join("ffmpeg.zip");
        bus.send(Ev::DlPrep(0.2, "Скачиваю FFmpeg (один раз)".into()));
        crate::upd::get_file(FFMPEG, &z, &mut |p| bus.send(Ev::DlPrep(0.2 + p * 0.75, "Скачиваю FFmpeg (один раз)".into())))?;
        bus.send(Ev::DlPrep(0.96, "Распаковываю FFmpeg".into()));
        let x = d.join("ffx"); let _ = std::fs::remove_dir_all(&x); std::fs::create_dir_all(&x).map_err(|e| e.to_string())?;
        // Windows 10 and 11 come with tar, which also reads zip
        let ok = Command::new("tar").arg("-xf").arg(&z).arg("-C").arg(&x).creation_flags(NO_WINDOW).status().map(|s| s.success()).unwrap_or(false);
        let bin = find(&x, "ffmpeg.exe").and_then(|f| f.parent().map(Path::to_path_buf));
        if let (true, Some(bin)) = (ok, bin) { for n in ["ffmpeg.exe", "ffprobe.exe"] { let _ = std::fs::rename(bin.join(n), d.join(n)); } }
        let _ = std::fs::remove_dir_all(&x); let _ = std::fs::remove_file(&z);
        if !d.join("ffmpeg.exe").exists() { return Err("Не получилось распаковать FFmpeg".into()) }
    }
    bus.send(Ev::DlPrep(1., String::new()));
    Ok(())
}
/// Point yt-dlp at the JavaScript engine it needs for YouTube.
fn js() -> Vec<String> { vec!["--encoding".into(), "utf-8".into(), "--js-runtimes".into(), format!("quickjs:{}", tools().join("qjs.exe").display())] }
fn find(d: &Path, name: &str) -> Option<PathBuf> {
    for e in std::fs::read_dir(d).ok()?.flatten() { let p = e.path(); if p.is_dir() { if let Some(f) = find(&p, name) { return Some(f) } } else if p.file_name().map(|n| n.eq_ignore_ascii_case(name)).unwrap_or(false) { return Some(p) } }
    None
}

/// Title and the best height on offer.
/// Ways to ask YouTube, tried in turn when it takes us for a bot. The one that worked is tried first next time.
static WAY: AtomicUsize = AtomicUsize::new(0);
fn ways() -> Vec<Vec<&'static str>> {
    let mut w = vec![
        vec![],
        vec!["-4", "--extractor-args", "youtube:player_client=tv,web_safari,mweb"],
        vec!["-4", "--extractor-args", "youtube:player_client=default,tv_downgraded,web_embedded,mweb,android_vr"],
    ];
    // Firefox is the one browser whose sign-in yt-dlp can still read on Windows
    if PathBuf::from(std::env::var("APPDATA").unwrap_or_default()).join("Mozilla").join("Firefox").join("Profiles").exists() { w.push(vec!["--cookies-from-browser", "firefox"]); }
    w
}
fn order() -> Vec<usize> { let n = ways().len(); let f = WAY.load(Ordering::Relaxed).min(n - 1); std::iter::once(f).chain((0..n).filter(|&i| i != f)).collect() }
fn bot(e: &str) -> bool { let l = e.to_lowercase(); l.contains("sign in") || l.contains("confirm you") || l.contains("not a bot") || l.contains("page needs to be reloaded") || l.contains("login required") || l.contains("log in") || l.contains("cookies") }
/// What yt-dlp said, for when something goes wrong: %LOCALAPPDATA%\Capsule\dl.log
fn log(what: &str, text: &str) {
    use std::io::Write;
    let p = tools().with_file_name("dl.log");
    if std::fs::metadata(&p).map(|m| m.len() > 300_000).unwrap_or(false) { let _ = std::fs::remove_file(&p); }
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(&p) {
        let t = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
        let _ = writeln!(f, "--- {t} {what} (Capsule {})\n{}", env!("CARGO_PKG_VERSION"), text.trim());
    }
}

fn info(bus: &Bus, id: u64, url: &str) {
    let mut r = Err("Не получилось скачать".to_string());
    for w in order() {
        let out = Command::new(tools().join("yt-dlp.exe")).args(["-J", "--no-playlist", "--skip-download"]).args(js()).args(&ways()[w]).arg(url).creation_flags(NO_WINDOW).output();
        let bad = match &out { Ok(o) if !o.status.success() => { let e = String::from_utf8_lossy(&o.stderr).to_string(); log(&format!("info way {w} {url}"), &e); bot(&e) } _ => false };
        r = info_of(out, url);
        if r.is_ok() { WAY.store(w, Ordering::Relaxed); log(&format!("info way {w} ok"), ""); break }
        if !bad { break }
    }
    if let Some(t) = THUMB.with(|c| c.borrow_mut().take()) {
        let b = bus.clone();
        std::thread::spawn(move || {
            let _ = unsafe { windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_MULTITHREADED) };
            let rest = &t["https://".len()..]; let (h, p) = rest.split_at(rest.find('/').unwrap_or(rest.len()));
            if let Some(bytes) = crate::sys::http(h, if p.is_empty() { "/" } else { p }) { if let Ok((w, h, px)) = crate::media::decode(&bytes, 180) { b.send(Ev::DlThumb(id, w, h, px)); } }
        });
    }
    bus.send(Ev::DlInfo(id, r));
}
thread_local!(static THUMB: std::cell::RefCell<Option<String>> = const { std::cell::RefCell::new(None) });
fn info_of(out: std::io::Result<std::process::Output>, url: &str) -> Result<(String, u32), String> {
    match out {
        Ok(o) if o.status.success() => match serde_json::from_slice::<serde_json::Value>(&o.stdout) {
            Ok(v) => {
                let fs = v["formats"].as_array().cloned().unwrap_or_else(|| vec![v.clone()]);
                let h = fs.iter().filter(|x| x["vcodec"].as_str().map(|c| c != "none").unwrap_or(false)).filter_map(|x| x["height"].as_u64()).max().unwrap_or(0);
                // a picture is there but no site said how tall: 9999 offers both qualities; 0 means sound only (SoundCloud and such)
                let h = if h == 0 && fs.iter().any(|x| x["vcodec"].as_str() != Some("none")) { 9999 } else { h };
                // YouTube pictures come straight from its image server; for the rest yt-dlp knows the address
                if video_id(url).is_none() { if let Some(t) = v["thumbnail"].as_str().filter(|t| t.starts_with("https://")) { THUMB.with(|c| *c.borrow_mut() = Some(t.to_string())); } }
                Ok((v["title"].as_str().unwrap_or("").to_string(), h as u32))
            }
            Err(_) => Err("YouTube ответил непонятно".into()),
        },
        Ok(o) => Err(friendly(&String::from_utf8_lossy(&o.stderr), url)),
        Err(_) => Err("Не запустился загрузчик".into()),
    }
}
fn thumb(bus: &Bus, id: u64, url: &str) {
    let Some(v) = video_id(url) else { return };
    let b = bus.clone();
    std::thread::spawn(move || {
        let _ = unsafe { windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_MULTITHREADED) };
        if let Some(bytes) = crate::sys::http("i.ytimg.com", &format!("/vi/{v}/mqdefault.jpg")) { if let Ok((w, h, px)) = crate::media::decode(&bytes, 180) { b.send(Ev::DlThumb(id, w, h, px)); } }
    });
}

fn run(bus: &Bus, kids: &Mutex<HashMap<u64, Child>>, id: u64, url: &str, k: Kind) -> Result<String, String> {
    let mut last = Err("Не получилось скачать".to_string());
    for w in order() {
        match run_way(bus, kids, id, url, k, w) {
            Ok(p) => { WAY.store(w, Ordering::Relaxed); log(&format!("{k:?} way {w} ok"), &p); return Ok(p) }
            Err((e, true)) => last = Err(e),
            Err((e, false)) => return Err(e),
        }
    }
    last
}
/// One try; the error says whether another way of asking might help.
fn run_way(bus: &Bus, kids: &Mutex<HashMap<u64, Child>>, id: u64, url: &str, k: Kind, w: usize) -> Result<String, (String, bool)> {
    let d = tools();
    let mut c = Command::new(d.join("yt-dlp.exe"));
    c.args(["--no-playlist", "--no-warnings", "--newline", "--no-mtime", "--continue", "--retries", "10", "--fragment-retries", "10", "--retry-sleep", "2", "--progress", "--progress-template", "download:[cap] %(progress._percent_str)s", "--print", "after_move:filepath"])
        .args(js()).args(&ways()[w]).arg("--ffmpeg-location").arg(&d).arg("-P").arg(downloads()).args(["-o", "%(title).180B.%(ext)s"]).args(k.args()).arg(url)
        .creation_flags(NO_WINDOW).stdout(Stdio::piped()).stderr(Stdio::piped()).stdin(Stdio::null());
    let mut ch = c.spawn().map_err(|_| ("Не запустился загрузчик".to_string(), false))?;
    let (out, err) = (ch.stdout.take().unwrap(), ch.stderr.take().unwrap());
    kids.lock().unwrap().insert(id, ch);
    let et = std::thread::spawn(move || { let mut s = String::new(); for l in lossy_lines(err) { s.push_str(&l); s.push('\n'); } s });
    // video comes as picture then sound: the first stream is most of the size
    let (mut stream, mut last, mut path) = (0, 0f32, String::new());
    let two = matches!(k, Kind::V1080 | Kind::V1440);
    for l in lossy_lines(out) {
        if let Some(p) = l.strip_prefix("[cap]") {
            let p = p.trim().trim_end_matches('%').trim().parse::<f32>().unwrap_or(0.) / 100.;
            if p + 0.2 < last { stream += 1; }
            last = p;
            let all = if two { if stream == 0 { p * 0.9 } else { 0.9 + p * 0.08 } } else { p * 0.95 };
            bus.send(Ev::DlProg(id, all.min(0.98), if p >= 0.999 && (!two || stream > 0) { 2 } else { 1 }));
        } else if !l.trim().is_empty() { path = l.trim().to_string(); bus.send(Ev::DlProg(id, 0.99, 2)); }
    }
    let ch = kids.lock().unwrap().remove(&id);
    let Some(mut ch) = ch else { return Err(("Отменено".into(), false)) };
    let st = ch.wait().map(|s| s.success()).unwrap_or(false);
    let e = et.join().unwrap_or_default();
    if st && !path.is_empty() { return Ok(path) }
    log(&format!("{k:?} way {w} {url}"), &e);
    // nothing written yet and YouTube took us for a bot: worth asking another way
    Err((friendly(&e, url), bot(&e) && last < 0.01))
}

/// Lines of a pipe, never stopping at a byte that isn't UTF-8 (a stray Windows code page character used to end the reading).
fn lossy_lines(r: impl std::io::Read) -> impl Iterator<Item = String> {
    BufReader::new(r).split(b'\n').map_while(Result::ok).map(|b| String::from_utf8_lossy(&b).trim_end_matches('\r').to_string())
}
fn friendly(e: &str, url: &str) -> String {
    let l = e.to_lowercase(); let s = site(url);
    if l.contains("unsupported url") || l.contains("no video formats") || l.contains("no video could be found") { "Здесь нет видео, которое можно скачать".into() }
    else if l.contains("not a bot") || l.contains("confirm you") { format!("{s} принял за бота — попробуй позже") }
    else if bot(e) { format!("{s} просит войти — войди в Firefox") }
    else if l.contains("private") { "Это закрытое видео".into() }
    else if l.contains("unavailable") || l.contains("not available") { "Видео недоступно".into() }
    else if l.contains("unable to download") || l.contains("getaddrinfo") || l.contains("timed out") { format!("Нет связи с {s}") }
    else { "Не получилось скачать".into() }
}

/// Test hook (diag builds): one download without the window, result written next to the log.
#[cfg(feature = "diag")]
pub fn selftest(url: &str) {
    let (tx, rx) = std::sync::mpsc::channel();
    let bus = Bus { tx, hwnd: 0 };
    info(&bus, 1, url);
    WAY.store(0, Ordering::Relaxed); // run on its own, as when a choice is made before the info is in
    let kids = Mutex::new(HashMap::new());
    let r = run(&bus, &kids, 1, url, Kind::Mp3);
    let evs = rx.try_iter().filter_map(|e| match e { Ev::DlInfo(_, r) => Some(format!("info {r:?}")), _ => None }).collect::<Vec<_>>();
    log("selftest", &format!("{evs:?} run {r:?} way {}", WAY.load(Ordering::Relaxed)));
}
