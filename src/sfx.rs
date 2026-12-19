// Small interface sounds: water drops. Each one is a physical model of an air bubble in water
// (its Minnaert pitch and the slight rise as it nears the surface), placed around the head binaurally
// and given a small room. Rendered by tools/sounds/pro.py into assets/sfx and played by Windows from memory.
use windows::core::PCWSTR;
use windows::Win32::Media::Audio::*;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Sfx { Open, Close, Done, Poke, Ask, Listen, Stop, Error, Tick }

#[allow(dead_code)]
const ALL: [Sfx; 9] = [Sfx::Open, Sfx::Close, Sfx::Done, Sfx::Poke, Sfx::Ask, Sfx::Listen, Sfx::Stop, Sfx::Error, Sfx::Tick];

/// WAV files kept 4-byte aligned so Windows can read them in place.
#[repr(C, align(4))]
struct Wav<const N: usize>([u8; N]);
macro_rules! wav { ($f:literal) => {{ static W: Wav<{ include_bytes!($f).len() }> = Wav(*include_bytes!($f)); &W.0 as &'static [u8] }}; }

fn bytes(s: Sfx) -> &'static [u8] {
    match s {
        Sfx::Open => wav!("../assets/sfx/open.wav"),
        Sfx::Close => wav!("../assets/sfx/close.wav"),
        Sfx::Done => wav!("../assets/sfx/done.wav"),
        Sfx::Poke => wav!("../assets/sfx/poke.wav"),
        Sfx::Ask => wav!("../assets/sfx/ask.wav"),
        Sfx::Listen => wav!("../assets/sfx/listen.wav"),
        Sfx::Stop => wav!("../assets/sfx/stop.wav"),
        Sfx::Error => wav!("../assets/sfx/error.wav"),
        Sfx::Tick => wav!("../assets/sfx/tick.wav"),
    }
}

pub fn play(s: Sfx) {
    unsafe { let _ = PlaySoundW(PCWSTR(bytes(s).as_ptr() as *const u16), None, SND_MEMORY | SND_ASYNC | SND_NODEFAULT); }
}

/// Self-check: every sound as a .wav file in `dir`.
#[cfg(feature = "diag")]
pub fn dump(dir: &str) { for s in ALL { let _ = std::fs::write(format!("{dir}\\{s:?}.wav"), bytes(s)); } }
