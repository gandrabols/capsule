use std::sync::mpsc::Sender;
use windows::Win32::Foundation::*;
use windows::Win32::UI::WindowsAndMessaging::*;

#[derive(Clone, Default, Debug)]
pub struct Media {
    pub on: bool, pub playing: bool, pub title: String, pub artist: String, pub app: String,
    pub pos: f64, pub dur: f64, pub at: Option<std::time::Instant>,
    pub can_seek: bool, pub can_next: bool, pub can_prev: bool, pub sessions: usize, pub art_id: u64,
}
#[derive(Clone, Default)]
pub struct Audio { pub vol: f32, pub mute: bool, pub mic_mute: bool, pub has_mic: bool, pub device: String }
#[derive(Clone, Default)]
pub struct Stats { pub cpu: f32, pub ram: f32, pub ram_used: f32, pub ram_total: f32, pub disk: f32, pub disk_free: f32, pub down: f64, pub up: f64, pub bat: Option<(f32, bool)> }
#[derive(Clone, Default, Debug)]
pub struct Weather { pub ok: bool, pub city: String, pub temp: f32, pub feels: f32, pub code: i32, pub day: bool, pub days: Vec<(String, i32, f32, f32)>, pub err: String }
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, PartialOrd, Ord)]
pub enum Cat { Shelf, Apps, Games, Folders, Docs, Design, Images, Video, Music, Code, Archives, System, Other }
#[derive(Clone, Debug)]
pub struct Item { pub name: String, pub low: String, pub path: String, pub cat: Cat, pub thumb: bool }

pub enum Ev {
    Media(Media),
    Art(u64, Option<(u32, u32, Vec<u8>, [f32; 3])>),
    Audio(Audio, bool),
    Device(String),
    Peak(f32),
    Stats(Stats),
    Weather(Weather),
    Desk(Vec<Item>),
    Apps(Vec<Item>),
    Icon(String, Option<(u32, u32, Vec<u8>)>),
    Shared(isize),
    Backdrop,
    BackdropLost,
    Missing(String),
    /// a translation: (text, detected language) or what went wrong
    Tr(u64, Result<(String, String), String>),
    /// a newer release: (version, download link, sha256) or None when this one is the latest
    Upd(Option<(String, String, String)>),
    UpdProg(f32),
    UpdReady(String),
    UpdFail(String),
    /// YouTube: title and best height, or what went wrong
    DlInfo(u64, Result<(String, u32), String>),
    DlThumb(u64, u32, u32, Vec<u8>),
    /// progress 0..1 and stage (1 downloading, 2 joining or converting)
    DlProg(u64, f32, u8),
    DlDone(u64, Result<String, String>),
    /// getting yt-dlp and FFmpeg ready the first time
    DlPrep(f32, String),
    /// friends (p2p.rs)
    P2p(crate::p2p::PEv),
    /// devices on the same Wi-Fi (lan.rs)
    Lan(crate::lan::LEv),
    /// voice typing: 0 listening, 1 recognising
    Voice(u8),
    /// the words heard, or what went wrong (empty: nothing to say)
    VoiceDone(Result<String, String>),
}
pub const WM_WAKE: u32 = WM_APP + 1;

#[derive(Clone)]
pub struct Bus { pub tx: Sender<Ev>, pub hwnd: isize }
unsafe impl Send for Bus {}
impl Bus {
    pub fn send(&self, e: Ev) {
        let _ = self.tx.send(e);
        if self.hwnd != 0 { unsafe { let _ = PostMessageW(Some(HWND(self.hwnd as *mut _)), WM_WAKE, WPARAM(0), LPARAM(0)); } }
    }
}
pub fn wide(s: &str) -> Vec<u16> { s.encode_utf16().chain(Some(0)).collect() }
