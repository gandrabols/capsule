// Small interface sounds, made here rather than shipped. Short and soft, in the low middle of the range:
// a warm tone with a quick pitch settle (like a marimba or a glass tapped with a finger), a breath of filtered
// air for movement, and a short room tail so nothing ends dry. Played by Windows from memory, quietly.
use std::sync::OnceLock;
use windows::core::PCWSTR;
use windows::Win32::Media::Audio::*;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Sfx { Open, Close, Done, Poke, Ask, Listen, Stop, Error, Tick }

const RATE: u32 = 44100;

/// A tapped tone: start s, pitch Hz, how much the pitch settles from above (ratio), length s, loudness, wood (0 glass … 1 marimba).
struct Tone { at: f32, f: f32, bend: f32, len: f32, amp: f32, wood: f32 }
/// A breath of air: start s, length s, loudness, brightness 0..1, rising (true) or falling.
struct Air { at: f32, len: f32, amp: f32, bright: f32, up: bool }

fn recipe(s: Sfx) -> (Vec<Tone>, Vec<Air>) {
    let t = |at, f, bend, len, amp, wood| Tone { at, f, bend, len, amp, wood };
    let a = |at, len, amp, bright, up| Air { at, len, amp, bright, up };
    match s {
        // a soft lift: air rising under a low warm tap
        Sfx::Open => (vec![t(0.018, 587.3, 1.06, 0.11, 0.20, 0.6)], vec![a(0., 0.09, 0.10, 0.35, true)]),
        Sfx::Close => (vec![t(0.0, 440.0, 1.04, 0.10, 0.17, 0.6)], vec![a(0., 0.08, 0.08, 0.25, false)]),
        // two wooden notes, a fifth apart, the second one rounder
        Sfx::Done => (vec![t(0.0, 659.3, 1.02, 0.16, 0.30, 0.8), t(0.075, 987.8, 1.02, 0.22, 0.26, 0.7)], vec![]),
        Sfx::Poke => (vec![t(0.0, 523.3, 0.82, 0.13, 0.30, 0.9)], vec![]),
        // a light glass knock, twice
        Sfx::Ask => (vec![t(0.0, 880.0, 1.01, 0.18, 0.20, 0.2), t(0.11, 1174.7, 1.01, 0.26, 0.18, 0.2)], vec![]),
        Sfx::Listen => (vec![t(0.0, 783.99, 1.03, 0.06, 0.16, 0.5)], vec![]),
        Sfx::Stop => (vec![t(0.0, 587.3, 1.03, 0.06, 0.15, 0.5)], vec![]),
        // a muted low knock, down a step
        Sfx::Error => (vec![t(0.0, 329.6, 1.05, 0.09, 0.30, 1.0), t(0.085, 293.7, 1.05, 0.12, 0.28, 1.0)], vec![]),
        Sfx::Tick => (vec![t(0.0, 1318.5, 1.0, 0.025, 0.10, 0.3)], vec![]),
    }
}

fn wav(s: Sfx) -> Vec<u8> {
    let (tones, airs) = recipe(s);
    let end = tones.iter().map(|t| t.at + t.len).chain(airs.iter().map(|a| a.at + a.len)).fold(0., f32::max);
    let n = ((end + 0.12) * RATE as f32) as usize;
    let mut buf = vec![0f32; n];
    let dt = 1. / RATE as f32;
    for t in tones {
        let (i0, m) = ((t.at * RATE as f32) as usize, (t.len * RATE as f32) as usize);
        let (mut ph, mut ph2) = (0f32, 0f32);
        for k in 0..m {
            let x = k as f32 * dt;
            // the pitch settles in the first 25 ms, as a struck bar does
            let f = t.f * (1. + (t.bend - 1.) * (-x / 0.025).exp());
            ph += std::f32::consts::TAU * f * dt; ph2 += std::f32::consts::TAU * f * 3.98 * dt;
            let env = (x / 0.003).min(1.) * (-x * 5.0 / t.len).exp() * (1. - (k as f32 / m as f32).powi(6));
            // the wooden overtone dies fast; glass keeps a faint second partial
            let over = t.wood * 0.22 * (-x / 0.018).exp() * ph2.sin() + (1. - t.wood) * 0.12 * (2. * ph).sin();
            if let Some(o) = buf.get_mut(i0 + k) { *o += t.amp * env * (ph.sin() + over); }
        }
    }
    // air: white noise through a soft low-pass whose opening moves up or down
    let mut seed = 0x2545F491u32;
    for a in airs {
        let (i0, m) = ((a.at * RATE as f32) as usize, (a.len * RATE as f32) as usize);
        let mut lp = 0f32;
        for k in 0..m {
            seed ^= seed << 13; seed ^= seed >> 17; seed ^= seed << 5;
            let w = (seed as f32 / u32::MAX as f32) * 2. - 1.;
            let p = k as f32 / m as f32;
            let cut = 0.02 + a.bright * 0.10 * if a.up { p } else { 1. - p };
            lp += (w - lp) * cut;
            let env = (p * std::f32::consts::PI).sin().powf(1.6);
            if let Some(o) = buf.get_mut(i0 + k) { *o += a.amp * env * lp * 3.; }
        }
    }
    // a small room: a few short echoes, low and soft, so the sound does not stop dead
    let dry = buf.clone();
    for (d, g) in [(0.011, 0.16), (0.017, 0.12), (0.029, 0.09), (0.043, 0.06)] {
        let off = (d * RATE as f32) as usize;
        let mut lp = 0f32;
        for k in off..n { lp += (dry[k - off] - lp) * 0.35; buf[k] += lp * g; }
    }
    let peak = buf.iter().fold(0f32, |m, x| m.max(x.abs())).max(1e-6);
    let norm = (0.42 / peak).min(1.);
    let data = (n * 2) as u32;
    let mut b = Vec::with_capacity(44 + n * 2);
    b.extend_from_slice(b"RIFF"); b.extend_from_slice(&(36 + data).to_le_bytes()); b.extend_from_slice(b"WAVEfmt ");
    b.extend_from_slice(&16u32.to_le_bytes()); b.extend_from_slice(&1u16.to_le_bytes()); b.extend_from_slice(&1u16.to_le_bytes());
    b.extend_from_slice(&RATE.to_le_bytes()); b.extend_from_slice(&(RATE * 2).to_le_bytes()); b.extend_from_slice(&2u16.to_le_bytes()); b.extend_from_slice(&16u16.to_le_bytes());
    b.extend_from_slice(b"data"); b.extend_from_slice(&data.to_le_bytes());
    // each sound keeps its own loudness relative to the others; none gets louder than a quiet tap
    let level = match s { Sfx::Open | Sfx::Close | Sfx::Tick | Sfx::Listen | Sfx::Stop => 0.55, _ => 0.8 };
    for x in buf { b.extend_from_slice(&(((x * norm * level).clamp(-1., 1.) * 32767.) as i16).to_le_bytes()); }
    b
}

static BANK: OnceLock<Vec<Vec<u8>>> = OnceLock::new();
const ALL: [Sfx; 9] = [Sfx::Open, Sfx::Close, Sfx::Done, Sfx::Poke, Sfx::Ask, Sfx::Listen, Sfx::Stop, Sfx::Error, Sfx::Tick];

pub fn play(s: Sfx) {
    let bank = BANK.get_or_init(|| ALL.iter().map(|&x| wav(x)).collect());
    let i = ALL.iter().position(|&x| x == s).unwrap_or(0);
    unsafe { let _ = PlaySoundW(PCWSTR(bank[i].as_ptr() as *const u16), None, SND_MEMORY | SND_ASYNC | SND_NODEFAULT); }
}

/// Self-check: every sound as a .wav file in `dir`.
#[cfg(feature = "diag")]
pub fn dump(dir: &str) { for s in ALL { let _ = std::fs::write(format!("{dir}\\{s:?}.wav"), wav(s)); } }
