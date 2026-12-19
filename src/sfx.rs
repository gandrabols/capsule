// Small interface sounds, made here rather than shipped: soft sine tones with a quick attack and a gentle
// fall, a touch of the octave for a glassy ring. Played by Windows from memory, never louder than a whisper.
use std::sync::OnceLock;
use windows::core::PCWSTR;
use windows::Win32::Media::Audio::*;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Sfx { Open, Close, Done, Poke, Ask, Listen, Stop, Error, Tick }

const RATE: u32 = 44100;

/// Notes as (start s, frequency Hz, length s, loudness 0..1).
fn notes(s: Sfx) -> Vec<(f32, f32, f32, f32)> {
    match s {
        Sfx::Open => vec![(0.0, 1046.5, 0.09, 0.16), (0.035, 1568.0, 0.11, 0.12)],
        Sfx::Close => vec![(0.0, 1318.5, 0.08, 0.13), (0.03, 880.0, 0.11, 0.11)],
        Sfx::Done => vec![(0.0, 1046.5, 0.22, 0.30), (0.11, 1568.0, 0.34, 0.30)],
        Sfx::Poke => vec![(0.0, 784.0, 0.10, 0.30), (0.09, 1174.7, 0.10, 0.30), (0.18, 1568.0, 0.20, 0.26)],
        Sfx::Ask => vec![(0.0, 659.3, 0.18, 0.28), (0.12, 784.0, 0.18, 0.28), (0.24, 1046.5, 0.36, 0.28)],
        Sfx::Listen => vec![(0.0, 1318.5, 0.07, 0.22)],
        Sfx::Stop => vec![(0.0, 987.8, 0.07, 0.20)],
        Sfx::Error => vec![(0.0, 523.3, 0.14, 0.26), (0.11, 392.0, 0.24, 0.26)],
        Sfx::Tick => vec![(0.0, 2093.0, 0.03, 0.12)],
    }
}

fn wav(s: Sfx) -> Vec<u8> {
    let ns = notes(s);
    let len = ns.iter().map(|n| n.0 + n.2).fold(0., f32::max) + 0.02;
    let n = (len * RATE as f32) as usize;
    let mut buf = vec![0f32; n];
    for (t0, f, d, a) in ns {
        let (i0, m) = ((t0 * RATE as f32) as usize, (d * RATE as f32) as usize);
        for k in 0..m {
            let t = k as f32 / RATE as f32;
            // 4 ms in, then an exponential fall that reaches silence at the end of the note
            let env = (t / 0.004).min(1.) * (-5.5 * t / d).exp() * (1. - (k as f32 / m as f32).powi(8));
            let w = std::f32::consts::TAU * f * t;
            if let Some(x) = buf.get_mut(i0 + k) { *x += a * env * (w.sin() + 0.18 * (2. * w).sin() + 0.05 * (3. * w).sin()); }
        }
    }
    let data = (n * 2) as u32;
    let mut b = Vec::with_capacity(44 + n * 2);
    b.extend_from_slice(b"RIFF"); b.extend_from_slice(&(36 + data).to_le_bytes()); b.extend_from_slice(b"WAVEfmt ");
    b.extend_from_slice(&16u32.to_le_bytes()); b.extend_from_slice(&1u16.to_le_bytes()); b.extend_from_slice(&1u16.to_le_bytes());
    b.extend_from_slice(&RATE.to_le_bytes()); b.extend_from_slice(&(RATE * 2).to_le_bytes()); b.extend_from_slice(&2u16.to_le_bytes()); b.extend_from_slice(&16u16.to_le_bytes());
    b.extend_from_slice(b"data"); b.extend_from_slice(&data.to_le_bytes());
    for x in buf { b.extend_from_slice(&((x.clamp(-1., 1.) * 32767. * 0.8) as i16).to_le_bytes()); }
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
