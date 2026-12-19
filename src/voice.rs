// Voice typing: hold the right Ctrl, speak, let go — the words are typed where the cursor is.
// Recognition runs on this computer: whisper.cpp (carried inside Capsule) with the Whisper "small" model, tuned
// for speed (one pass, no retries, a listening window as long as the phrase), downloaded once on first use and checked against its published SHA-1. The language is the one the
// keyboard is set to in the program being typed into (Russian layout → Russian), so Whisper does not have to guess.
use crate::bus::*;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};
use std::sync::mpsc::{Receiver, Sender};
use std::time::{Duration, Instant};
use windows::Win32::Media::Audio::*;
use windows::Win32::System::Threading::*;

const MODEL: &str = "https://huggingface.co/ggerganov/whisper.cpp/resolve/main/ggml-small.bin";
const MODEL_SHA1: &str = "55356645c2b361a969dfd0ef2c5a50d530afd8d5";
const MODEL_FILE: &str = "ggml-small.bin";
/// Languages by keyboard layout (primary language id), with a line of ordinary text that sets Whisper's tone and punctuation.
pub const LANGS: [(u16, &str, &str, &str); 7] = [
    (0x19, "ru", "RU", "Привет! Это обычный текст, с запятыми, точками и вопросами?"),
    (0x0C, "fr", "FR", "Bonjour ! Voici un texte normal, avec des virgules et des points."),
    (0x09, "en", "EN", "Hello! This is normal text, with commas, periods and questions?"),
    (0x22, "uk", "UK", "Привіт! Це звичайний текст, з комами та крапками."),
    (0x07, "de", "DE", "Hallo! Das ist ein normaler Text, mit Kommas und Punkten."),
    (0x0A, "es", "ES", "¡Hola! Este es un texto normal, con comas y puntos."),
    (0x10, "it", "IT", "Ciao! Questo è un testo normale, con virgole e punti."),
];
/// The language of the current dictation (index into LANGS).
pub static LANG: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
/// The language for a keyboard layout id; Russian when it is none of ours.
pub fn lang_for(layout: u16) -> usize { LANGS.iter().position(|l| l.0 == layout & 0x3FF).unwrap_or(0) }
static AVX2: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/wcli-avx2.z"));
static BASE: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/wcli-base.z"));
const RATE: u32 = 16000;
const NO_WINDOW: u32 = 0x0800_0000;

/// How loud the microphone is right now, 0..1 (f32 bits), for the bars in the capsule.
pub static LEVEL: AtomicU32 = AtomicU32::new(0);
pub fn level() -> f32 { f32::from_bits(LEVEL.load(Relaxed)) }

pub enum Cmd { Start, Stop, Cancel }

fn tools() -> PathBuf { PathBuf::from(std::env::var("LOCALAPPDATA").unwrap_or(".".into())).join(crate::NAME).join("tools") }

pub fn start(bus: Bus) -> Sender<Cmd> {
    let (tx, rx) = std::sync::mpsc::channel::<Cmd>();
    std::thread::spawn(move || loop {
        match rx.recv() {
            Ok(Cmd::Start) => {}
            Ok(_) => continue,
            Err(_) => return,
        }
        if let Err(e) = prepare(&bus) { bus.send(Ev::DlPrep(1., String::new())); bus.send(Ev::VoiceDone(Err(e))); while rx.try_recv().is_ok() {} continue }
        // the key may have been let go while the model was downloading: then there is nothing to listen to
        if rx.try_iter().any(|c| !matches!(c, Cmd::Start)) { bus.send(Ev::VoiceDone(Err(String::new()))); continue }
        bus.send(Ev::Voice(0));
        let r = record(&rx);
        LEVEL.store(0, Relaxed);
        let res = match r {
            Ok(Some(pcm)) => { bus.send(Ev::Voice(1)); recognize(&pcm) }
            Ok(None) => Err(String::new()),
            Err(e) => Err(e),
        };
        bus.send(Ev::VoiceDone(res));
    });
    tx
}

fn prepare(bus: &Bus) -> Result<(), String> {
    let d = tools(); std::fs::create_dir_all(&d).map_err(|e| e.to_string())?;
    let exe = d.join("whisper-cli.exe");
    // written again when Capsule carries a newer build than the one on disk
    if std::fs::metadata(&exe).map(|m| m.len()).unwrap_or(0) != unpacked_len() {
        // AVX2 when the processor has it (almost all since 2013), else the plain build
        let avx2 = unsafe { windows::Win32::System::Threading::IsProcessorFeaturePresent(PROCESSOR_FEATURE_ID(40)).as_bool() };
        let packed = if avx2 && !AVX2.is_empty() { AVX2 } else { BASE };
        if packed.is_empty() { return Err("В этой сборке нет голосового ввода".into()) }
        let raw = miniz_oxide::inflate::decompress_to_vec_zlib(packed).map_err(|_| "Не получилось распаковать распознавание".to_string())?;
        std::fs::write(&exe, raw).map_err(|e| e.to_string())?;
    }
    let m = d.join(MODEL_FILE);
    if !m.exists() {
        let part = d.join("ggml-small.download");
        let msg = "Скачиваю модель для голоса (один раз)";
        bus.send(Ev::DlPrep(0.01, msg.into()));
        crate::upd::get_file(MODEL, &part, &mut |p| bus.send(Ev::DlPrep(0.01 + p * 0.97, msg.into())))?;
        if sha1_file(&part).as_deref() != Some(MODEL_SHA1) { let _ = std::fs::remove_file(&part); return Err("Модель пришла повреждённой".into()) }
        std::fs::rename(&part, &m).map_err(|e| e.to_string())?;
        // the big slow model of an earlier version is no longer needed
        let _ = std::fs::remove_file(d.join("ggml-large-v3-turbo-q5_0.bin"));
        bus.send(Ev::DlPrep(1., String::new()));
    }
    Ok(())
}

/// Size of the build Capsule carries.
fn unpacked_len() -> u64 {
    let avx2 = unsafe { windows::Win32::System::Threading::IsProcessorFeaturePresent(PROCESSOR_FEATURE_ID(40)).as_bool() };
    let packed = if avx2 && !AVX2.is_empty() { AVX2 } else { BASE };
    miniz_oxide::inflate::decompress_to_vec_zlib(packed).map(|v| v.len() as u64).unwrap_or(0)
}
fn sha1_file(p: &std::path::Path) -> Option<String> {
    use std::io::Read;
    use windows::Win32::Security::Cryptography::*;
    let mut f = std::fs::File::open(p).ok()?;
    unsafe {
        let mut h = BCRYPT_HASH_HANDLE::default();
        if BCryptCreateHash(BCRYPT_SHA1_ALG_HANDLE, &mut h, None, None, 0).is_err() { return None }
        let mut buf = vec![0u8; 1 << 20];
        loop { let n = f.read(&mut buf).ok()?; if n == 0 { break } let _ = BCryptHashData(h, &buf[..n], 0); }
        let mut out = [0u8; 20];
        let ok = BCryptFinishHash(h, &mut out, 0).is_ok();
        let _ = BCryptDestroyHash(h);
        ok.then(|| out.iter().map(|x| format!("{x:02x}")).collect())
    }
}

/// Microphone, 16 kHz mono, until Stop (Some(samples)) or Cancel (None); two minutes at most.
fn record(rx: &Receiver<Cmd>) -> Result<Option<Vec<i16>>, String> {
    unsafe {
        let ev = CreateEventW(None, false, false, None).map_err(|_| "Микрофон недоступен".to_string())?;
        let fmt = WAVEFORMATEX { wFormatTag: 1, nChannels: 1, nSamplesPerSec: RATE, nAvgBytesPerSec: RATE * 2, nBlockAlign: 2, wBitsPerSample: 16, cbSize: 0 };
        let mut wi = HWAVEIN::default();
        if waveInOpen(Some(&mut wi), WAVE_MAPPER, &fmt, Some(ev.0 as usize), None, CALLBACK_EVENT) != 0 { let _ = windows::Win32::Foundation::CloseHandle(ev); return Err("Микрофон не найден".into()) }
        const N: usize = 3200; // 0.2 s per buffer
        let mut bufs: Vec<Vec<i16>> = (0..6).map(|_| vec![0i16; N]).collect();
        let mut hdrs: Vec<WAVEHDR> = bufs.iter_mut().map(|b| WAVEHDR { lpData: windows::core::PSTR(b.as_mut_ptr() as *mut u8), dwBufferLength: (N * 2) as u32, ..Default::default() }).collect();
        let sz = std::mem::size_of::<WAVEHDR>() as u32;
        for h in hdrs.iter_mut() { waveInPrepareHeader(wi, h, sz); waveInAddBuffer(wi, h, sz); }
        waveInStart(wi);
        let (mut pcm, t0) = (Vec::<i16>::new(), Instant::now());
        let mut end: Option<bool> = None; // Some(true) keep, Some(false) drop
        let take = |h: &mut WAVEHDR, b: &Vec<i16>, pcm: &mut Vec<i16>| {
            let n = (h.dwBytesRecorded / 2) as usize;
            if n > 0 {
                pcm.extend_from_slice(&b[..n]);
                let rms = (b[..n].iter().map(|&s| (s as f32 / 32768.).powi(2)).sum::<f32>() / n as f32).sqrt();
                LEVEL.store((rms * 6.).min(1.).to_bits(), Relaxed);
            }
        };
        loop {
            WaitForSingleObject(ev, 60);
            for c in rx.try_iter() { match c { Cmd::Stop => end = Some(true), Cmd::Cancel => end = Some(false), Cmd::Start => {} } }
            if end.is_none() && t0.elapsed() > Duration::from_secs(120) { end = Some(true); }
            // a click while the key is held: that was Ctrl + click, not speech
            { use windows::Win32::UI::Input::KeyboardAndMouse::*; if [VK_LBUTTON, VK_RBUTTON, VK_MBUTTON].iter().any(|v| GetAsyncKeyState(v.0 as i32) < 0) { end = Some(false); } }
            if end.is_some() { break }
            for (h, b) in hdrs.iter_mut().zip(bufs.iter()) {
                if h.dwFlags & WHDR_DONE != 0 { take(h, b, &mut pcm); h.dwFlags &= !WHDR_DONE; h.dwBytesRecorded = 0; waveInAddBuffer(wi, h, sz); }
            }
        }
        // the last bits of sound still in the buffers
        waveInReset(wi);
        for (h, b) in hdrs.iter_mut().zip(bufs.iter()) { if h.dwFlags & WHDR_DONE != 0 && h.dwBytesRecorded > 0 { take(h, b, &mut pcm); } waveInUnprepareHeader(wi, h, sz); }
        waveInClose(wi);
        let _ = windows::Win32::Foundation::CloseHandle(ev);
        if end == Some(false) || pcm.len() < (RATE as usize * 4 / 10) { return Ok(None) }
        // nothing but silence: Whisper would make something up
        let peak = pcm.iter().map(|s| s.unsigned_abs()).max().unwrap_or(0);
        if peak < 600 { return Err("Не слышно — проверь микрофон".into()) }
        Ok(Some(pcm))
    }
}

fn recognize(pcm: &[i16]) -> Result<String, String> {
    let d = tools();
    // a quiet microphone is brought up to a clear level (at most 8 times louder)
    let peak = pcm.iter().map(|s| s.unsigned_abs()).max().unwrap_or(1).max(1) as f32;
    let gain = (29000. / peak).clamp(1., 8.);
    let pcm: Vec<i16> = pcm.iter().map(|&s| (s as f32 * gain).clamp(-32767., 32767.) as i16).collect();
    let pcm = &pcm[..];
    let (_, code, _, prompt) = LANGS[LANG.load(Relaxed).min(LANGS.len() - 1)];
    let wav = std::env::temp_dir().join("capsule-voice.wav");
    let mut b = Vec::with_capacity(44 + pcm.len() * 2);
    let data = (pcm.len() * 2) as u32;
    for (k, v) in [(b"RIFF", 36 + data), (b"WAVE", 0), (b"fmt ", 16)] { b.extend_from_slice(k); if k != b"WAVE" { b.extend_from_slice(&v.to_le_bytes()); } }
    b.extend_from_slice(&1u16.to_le_bytes()); b.extend_from_slice(&1u16.to_le_bytes()); b.extend_from_slice(&RATE.to_le_bytes()); b.extend_from_slice(&(RATE * 2).to_le_bytes());
    b.extend_from_slice(&2u16.to_le_bytes()); b.extend_from_slice(&16u16.to_le_bytes());
    b.extend_from_slice(b"data"); b.extend_from_slice(&data.to_le_bytes());
    for s in pcm { b.extend_from_slice(&s.to_le_bytes()); }
    std::fs::write(&wav, &b).map_err(|e| e.to_string())?;
    let threads = std::thread::available_parallelism().map(|n| n.get().min(8)).unwrap_or(4);
    // Whisper hears 30 s at a time; a short phrase only needs its own length (50 steps a second), which is most of the speed
    let secs = pcm.len() as f32 / RATE as f32;
    let ctx = (((secs + 1.5) * 50.) as u32).div_ceil(64).saturating_mul(64).clamp(256, 1500);
    use std::os::windows::process::CommandExt;
    let out = std::process::Command::new(d.join("whisper-cli.exe"))
        .arg("-m").arg(d.join(MODEL_FILE)).arg("-f").arg(&wav)
        .args(["-l", code, "--prompt", prompt, "-bs", "1", "-bo", "1", "-nf", "-ac", &ctx.to_string(), "-nt", "-np", "-t", &threads.to_string()])
        .creation_flags(NO_WINDOW).output().map_err(|_| "Не запустилось распознавание".to_string())?;
    let _ = std::fs::remove_file(&wav);
    let text = clean(&String::from_utf8_lossy(&out.stdout));
    if text.is_empty() { return Err("Не разобрал — попробуй ещё раз".into()) }
    Ok(text)
}

/// One line of text, without what Whisper adds on its own ([музыка], "Продолжение следует…").
fn clean(s: &str) -> String {
    let mut t = String::new();
    for l in s.lines() {
        let mut l = l.trim().to_string();
        while let (Some(a), Some(b)) = (l.find(['[', '(']), l.find([']', ')'])) { if b > a { l.replace_range(a..=b, ""); } else { break } }
        let l = l.trim();
        if l.is_empty() { continue }
        if !t.is_empty() { t.push(' '); }
        t.push_str(l);
    }
    let low = t.to_lowercase();
    let junk = ["продолжение следует", "субтитры сделал", "субтитры создавал", "субтитры подогнал", "спасибо за просмотр", "редактор субтитров", "sous-titres", "thank you for watching", "thanks for watching"];
    if junk.iter().any(|j| low.starts_with(j)) && t.chars().count() < 60 { return String::new() }
    t
}

/// Types `s` into whatever has the keyboard, letter by letter (any language, no clipboard).
pub fn type_text(s: &str) {
    use windows::Win32::UI::Input::KeyboardAndMouse::*;
    let v: Vec<INPUT> = s.encode_utf16().flat_map(|u| [false, true].map(move |up| INPUT { r#type: INPUT_KEYBOARD, Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: VIRTUAL_KEY(0), wScan: u, dwFlags: KEYEVENTF_UNICODE | if up { KEYEVENTF_KEYUP } else { KEYBD_EVENT_FLAGS(0) }, time: 0, dwExtraInfo: 0 } } })).collect();
    for c in v.chunks(200) { unsafe { SendInput(c, std::mem::size_of::<INPUT>() as i32); } std::thread::sleep(Duration::from_millis(5)); }
}
