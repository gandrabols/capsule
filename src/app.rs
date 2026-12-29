use crate::bus::*;
use crate::gfx::*;
use crate::icons::{self, Icon};
use crate::{audio, desk, media, sys};
use std::collections::HashMap;
use std::sync::mpsc::Sender;
use std::time::{Duration, Instant};
use windows::Win32::Graphics::Direct2D::ID2D1Bitmap1;

pub const WW: f32 = 900.;
pub const WH: f32 = 580.;
pub const TOP: f32 = 8.;

static MINUS: Icon = &[0., 5., 12., 1., 19., 12.];
static PLAY: Icon = &[0., 7.5, 5., 1., 18.5, 12., 1., 7.5, 19., 3.];
static NEXT: Icon = &[0., 3.5, 6.5, 1., 11.5, 12., 1., 3.5, 17.5, 3., 0., 12.5, 6.5, 1., 20.5, 12., 1., 12.5, 17.5, 3.];
static PREV: Icon = &[0., 20.5, 6.5, 1., 12.5, 12., 1., 20.5, 17.5, 3., 0., 11.5, 6.5, 1., 3.5, 12., 1., 11.5, 17.5, 3.];

#[derive(Clone, Copy)]
pub struct Spring { pub v: f32, pub d: f32, pub t: f32, w: f32, z: f32 }
impl Spring {
    fn new(v: f32, resp: f32, z: f32) -> Self { Spring { v, d: 0., t: v, w: std::f32::consts::TAU / resp, z } }
    fn set(&mut self, t: f32, resp: f32, z: f32) { self.t = t; self.w = std::f32::consts::TAU / resp; self.z = z; }
    fn step(&mut self, dt: f32, eps: f32) -> bool {
        let n = (dt / 0.004).ceil().max(1.) as i32; let h = dt / n as f32;
        for _ in 0..n { let a = self.w * self.w * (self.t - self.v) - 2. * self.z * self.w * self.d; self.d += a * h; self.v += self.d * h; }
        if (self.v - self.t).abs() < eps && self.d.abs() < eps * 12. { self.v = self.t; self.d = 0.; false } else { true }
    }
}
/// The wave of liquid glass that takes one tab away and brings the next: how far it is, which way, where it leads.
pub struct Wave { t: f32, dir: f32, y: f32 }
const WAVE: f32 = 0.62;
/// The timer's ball: how full it is (0..1), how its liquid leans, how much it is stirred, where its ripples are,
/// the hand on its level (the shift between the two), the last frame it was seen in, part of a turn of the wheel, a time not saved yet.
struct Ball { lv: Spring, lean: Spring, stir: f32, phase: f32, grab: Option<f32>, last: (f32, f32), seen: u64, roll: f32, unsaved: bool }
impl Default for Ball { fn default() -> Self { Ball { lv: Spring::new(0., 0.6, 1.), lean: Spring::new(0., 0.86, 0.30), stir: 0., phase: 0., grab: None, last: (0., 0.), seen: 0, roll: 0., unsaved: false } } }
impl Ball {
    /// The level that stands for a time while it is being set: an hour fills the ball, short times get more room.
    fn level(secs: f32) -> f32 { (secs / 3600.).clamp(0., 1.).sqrt() }
    /// The step of a time: finer when it is short.
    fn step(secs: i32) -> i32 { if secs < 60 { 10 } else if secs < 300 { 30 } else if secs < 3600 { 60 } else { 300 } }
    /// The next time up or down.
    fn next(secs: i32, up: bool) -> i32 { if up { let k = Self::step(secs); (secs / k + 1) * k } else { let k = Self::step(secs - 1); (secs - 1).div_euclid(k) * k } }
}
/// The capsule's body language, on top of its size and place: a pose that springs back (squash, hop, sway),
/// a shiver for errors, ripples on its surface, the inside lagging a little behind the glass.
#[derive(Default)]
pub struct Motion { sq: f32, sqv: f32, jy: f32, jyv: f32, jx: f32, jxv: f32, shake: f32, ripple: f32, lag: f32, lagv: f32, lean: f32, pulse: f32 }
pub enum Emote { Crouch, Gulp, Hop, Shake, Pulse, Ripple(f32) }
impl Motion {
    pub fn emote(&mut self, e: Emote) {
        match e {
            // anticipation: down a little before going out
            Emote::Crouch => { self.sq = -0.025; self.sqv = 0.; }
            // something went in: taller for a moment, then wobbles back
            Emote::Gulp => { self.sqv += 0.5; }
            Emote::Hop => { self.jyv -= 90.; self.sqv += 0.3; }
            Emote::Shake => { self.shake = 0.62; }
            Emote::Pulse => { self.sqv -= 0.45; }
            Emote::Ripple(a) => { self.ripple = self.ripple.max(a); }
        }
    }
    /// Steps the pose; true while anything still moves.
    fn step(&mut self, dt: f32, shell_vh: f32) -> bool {
        let n = (dt / 0.004).ceil().max(1.) as i32; let h = dt / n as f32;
        let (k, c) = ((std::f32::consts::TAU / 0.36).powi(2), 2. * 0.72 * std::f32::consts::TAU / 0.36);
        let (k2, c2) = ((std::f32::consts::TAU / 0.40).powi(2), 2. * 0.80 * std::f32::consts::TAU / 0.40);
        for _ in 0..n {
            self.sqv += (-k * self.sq - c * self.sqv) * h; self.sq += self.sqv * h;
            self.jyv += (-k * self.jy - c * self.jyv) * h; self.jy += self.jyv * h;
            self.jxv += (-k * self.jx - c * self.jxv) * h; self.jx += self.jxv * h;
            // the inside follows the glass on a softer spring: pushed by how fast the glass grows
            self.lagv += (-k2 * self.lag - c2 * self.lagv - shell_vh * 1.0) * h; self.lag += self.lagv * h;
        }
        self.lag = self.lag.clamp(-3., 3.);
        if self.shake > 0. { self.shake = (self.shake - dt).max(0.); }
        self.ripple *= (-dt * 3.2).exp(); if self.ripple < 0.01 { self.ripple = 0.; }
        if self.pulse > 0. { self.pulse -= dt; if self.pulse <= 0. { self.pulse = 1.1; self.emote(Emote::Pulse); } }
        let still = self.sq.abs() + self.sqv.abs() * 0.05 + self.jy.abs() + self.jyv.abs() * 0.02 + self.jx.abs() + self.lag.abs() + self.lagv.abs() * 0.02 < 0.004;
        if still { self.sq = 0.; self.sqv = 0.; self.jy = 0.; self.jyv = 0.; self.jx = 0.; self.jxv = 0.; self.lag = 0.; self.lagv = 0.; }
        !still || self.shake > 0. || self.ripple > 0. || self.pulse > 0.
    }
    /// Sideways shiver of an error: a quick "no-no" that dies away.
    fn shiver(&self) -> f32 { if self.shake <= 0. { 0. } else { let t = 0.62 - self.shake; 4. * (t * 26.).sin() * (-t * 8.).exp() } }
}
fn sm(a: f32, b: f32, x: f32) -> f32 { let t = ((x - a) / (b - a)).clamp(0., 1.); t * t * (3. - 2. * t) }
fn mix(a: f32, b: f32, t: f32) -> f32 { a + (b - a) * t }

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Tab { Home, Desk, Shelf, Tools, Friends, Set }
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Focus { Search, Task, City, Note, Tr, Name, Code, Msg, Calc }
#[derive(Clone, PartialEq, Debug)]
pub enum Toast { Poke(String, u8), Msg(String, String, String), Volume, Device(String), Lang(String, String), Battery(bool), Info(Icon, String), TimerDone, Note(String), Tip(u8), Update(String), Saved(String, String), DlFail(String) }

pub enum Act {
    Open, Close, Launch(Item), Menu(String), DockMenu(String), PickDock, PickShelf(bool), Drag(String), Url(&'static str), Copy(String), Translate(u64, String), CatchKey(Option<usize>), P2p(crate::p2p::Cmd), Lan(crate::lan::Cmd), ToBox(String), Sfx(crate::sfx::Sfx), Reveal(String), UpdCheck, Update(String, String), RunUpdate(String), Repo, Icons, Junk(Option<bool>), Autostart(bool), Capture, Quit, Beep, Save, Paste,
}

#[derive(Default)]
pub struct In { pub m: (f32, f32), pub inside: bool, pub down: bool, pub press: bool, pub release: bool, pub rclick: bool, pub wheel: f32, pub press_at: (f32, f32), pub own: bool, pub chars: Vec<char>, pub keys: Vec<u16> }

struct Hit { over: bool, h: f32, p: f32, click: bool, held: bool }

pub struct Cfg { pub city: String, pub autohide: bool, pub mouse: bool, pub lang: bool, pub visible: bool, pub tint: f32, pub tasks: Vec<(String, bool)>, pub shelf: Vec<String>, pub uses: HashMap<String, u32>, pub timer_s: u32, pub hid_icons: bool, pub notes: Vec<(String, String)>, pub dock: Option<Vec<(String, String)>>, pub stash: Vec<String>, pub stash_pos: Option<(i32, i32)>, pub shake: bool, pub keys: [u32; 2], pub sounds: bool, pub wave: bool, pub lan_mine: Vec<(String, String)> }
impl Cfg {
    fn path() -> std::path::PathBuf { std::path::PathBuf::from(std::env::var("APPDATA").unwrap_or(".".into())).join(crate::NAME).join("config.json") }
    /// settings from earlier versions, when the program was called Fuckin Island or Ostrov
    fn old() -> std::path::PathBuf {
        let d = std::path::PathBuf::from(std::env::var("APPDATA").unwrap_or(".".into()));
        let f = d.join("Fuckin Island").join("config.json");
        if f.exists() { f } else { d.join("Ostrov").join("config.json") }
    }
    pub fn exists() -> bool { Self::path().exists() || Self::old().exists() }
    pub fn load() -> Cfg {
        let v: serde_json::Value = std::fs::read(Self::path()).or_else(|_| std::fs::read(Self::old())).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
        let b = |k: &str, d: bool| v[k].as_bool().unwrap_or(d);
        Cfg {
            city: v["city"].as_str().unwrap_or("").into(), autohide: b("autohide", true), mouse: b("mouse", true), lang: b("lang", true), visible: b("visible", false), tint: v["tint"].as_f64().unwrap_or(0.5) as f32,
            tasks: v["tasks"].as_array().map(|a| a.iter().filter_map(|t| Some((t["t"].as_str()?.into(), t["d"].as_bool()?))).collect()).unwrap_or_default(),
            shelf: v["shelf"].as_array().map(|a| a.iter().filter_map(|t| t.as_str().map(String::from)).collect()).unwrap_or_default(),
            uses: v["uses"].as_object().map(|o| o.iter().map(|(k, v)| (k.clone(), v.as_u64().unwrap_or(0) as u32)).collect()).unwrap_or_default(),
            timer_s: v["timer_s"].as_u64().map(|x| x as u32).unwrap_or(v["timer"].as_u64().unwrap_or(25) as u32 * 60), hid_icons: b("hid_icons", false),
            dock: v["dock"].as_array().map(|a| a.iter().filter_map(|t| Some((t["n"].as_str()?.into(), t["p"].as_str()?.into()))).collect()),
            stash: v["stash"].as_array().map(|a| a.iter().filter_map(|t| t.as_str().map(String::from)).collect()).unwrap_or_default(),
            stash_pos: v["stash_pos"].as_array().and_then(|a| Some((a.first()?.as_i64()? as i32, a.get(1)?.as_i64()? as i32))), shake: b("shake", true), sounds: b("sounds", true), wave: b("wave", true),
            keys: { let mut k = crate::keys::DEFAULTS; if let Some(a) = v["keys"].as_array() { for (i, x) in a.iter().take(2).enumerate() { if let Some(x) = x.as_u64() { k[i] = x as u32; } } } k },
            lan_mine: v["lan_mine"].as_array().map(|a| a.iter().filter_map(|t| Some((t["k"].as_str()?.into(), t["a"].as_str().unwrap_or("").into()))).collect()).unwrap_or_default(),
            notes: v["notes"].as_array().map(|a| a.iter().filter_map(|t| Some((t["d"].as_str()?.into(), t["t"].as_str()?.into()))).collect()).unwrap_or_default(),
        }
    }
    pub fn save(&self) {
        let v = serde_json::json!({"city": self.city, "autohide": self.autohide, "mouse": self.mouse, "lang": self.lang, "visible": self.visible, "tint": self.tint,
            "tasks": self.tasks.iter().map(|t| serde_json::json!({"t": t.0, "d": t.1})).collect::<Vec<_>>(), "shelf": self.shelf, "uses": self.uses, "timer_s": self.timer_s, "hid_icons": self.hid_icons,
            "dock": self.dock.as_ref().map(|d| d.iter().map(|t| serde_json::json!({"n": t.0, "p": t.1})).collect::<Vec<_>>()),
            "notes": self.notes.iter().map(|t| serde_json::json!({"d": t.0, "t": t.1})).collect::<Vec<_>>(),
            "stash": self.stash, "stash_pos": self.stash_pos.map(|p| vec![p.0, p.1]), "shake": self.shake, "keys": self.keys, "sounds": self.sounds, "wave": self.wave,
            "lan_mine": self.lan_mine.iter().map(|t| serde_json::json!({"k": t.0, "a": t.1})).collect::<Vec<_>>()});
        let p = Self::path();
        let _ = std::fs::create_dir_all(p.parent().unwrap());
        let tmp = p.with_extension("tmp");
        if std::fs::write(&tmp, serde_json::to_vec_pretty(&v).unwrap_or_default()).is_ok() { let _ = std::fs::rename(tmp, p); }
    }
}

#[derive(Clone, Copy, Default)]
pub struct Now { pub y: i32, pub mo: u32, pub d: u32, pub wd: u32, pub h: u32, pub mi: u32 } // wd: 0 = Monday

pub struct Links { pub media: Option<Sender<media::Cmd>>, pub audio: Option<Sender<audio::Cmd>>, pub sys: Option<Sender<sys::Cmd>>, pub desk: Option<Sender<desk::Cmd>> }

/// The caret and selection of the focused text field (in characters), and a little undo.
#[derive(Default)]
struct Ed { foc: Option<Focus>, caret: usize, anchor: usize, len: usize, undo: Vec<(String, usize)>, undo_t: f32, last: (f32, usize), word: bool, tr_iw: f32 }
/// One line of a chat with a friend: mine or theirs, the text, and (for mine) whether it arrived.
#[derive(Clone)]
struct Line { mine: bool, text: String, ok: bool }

fn bi(s: &str, c: usize) -> usize { s.char_indices().nth(c).map(|x| x.0).unwrap_or(s.len()) }
fn u16i(s: &str, c: usize) -> usize { s.chars().take(c).map(|x| x.len_utf16()).sum() }
fn ci(s: &str, u: usize) -> usize { let mut n = 0; let mut k = 0; for ch in s.chars() { if n >= u { break } n += ch.len_utf16(); k += 1; } k }
fn word_l(s: &str, i: usize) -> usize { let c: Vec<char> = s.chars().collect(); let mut i = i.min(c.len()); while i > 0 && c[i - 1].is_whitespace() { i -= 1 } while i > 0 && !c[i - 1].is_whitespace() { i -= 1 } i }
fn word_r(s: &str, i: usize) -> usize { let c: Vec<char> = s.chars().collect(); let mut i = i.min(c.len()); while i < c.len() && !c[i].is_whitespace() { i += 1 } while i < c.len() && c[i].is_whitespace() { i += 1 } i }
fn maxlen(f: Focus) -> usize { match f { Focus::Tr => 5000, Focus::Code => 400, Focus::Msg => crate::p2p::MSG_TEXT, _ => 200 } }

pub struct App {
    pub g: Gfx, pub cfg: Cfg, pub l: Links, pub inp: In, pub acts: Vec<Act>,
    pub open: bool, pub tab: Tab, dir: f32,
    /// changing tabs: the running wave, the edges of the drop in the header, a change that waits for the end of the frame
    pub wave: Option<Wave>, tabs: (Spring, Spring), drawing: bool, go_next: Option<Tab>, go_focus: Option<Focus>,
    w: Spring, h: Spring, y: Spring, ot: Spring, tt: Spring, pk: Spring, bub: Spring, tst: Spring, drop_t: Spring, mo: Motion,
    pub hidden: bool, pub reveal: bool, pub keep: bool, day: Option<(i32, u32, u32)>, note_in: String, note_scroll: usize, note_shown: i32, no_click: bool, ball: Ball, rep: Option<(u64, Instant, u32)>, soon: Option<Instant>, dock_drag: Option<String>, shelf_drag: Option<String>, grid: (R, f32, f32), dock_rect: R, dock_off: f32, tab_rects: [R; 6], pub dropping: bool, me: String, friends: Vec<(String, String)>, fr_code: Option<String>, name_in: String, code_in: String, naming: bool, pub asks: Vec<Ask>, fr_send: Vec<String>, p2p_on: bool, poke_t: f32, fr_rm: Option<String>, ed: Ed, msg_in: String, fr_msg: Option<String>, chat: HashMap<String, Vec<Line>>, fr_rows: Vec<(String, R)>, lan: Vec<crate::lan::Dev>, fr_mode: u8, pub lan_alias: String, catching: Option<usize>, saved_lbl: &'static str,
    hover_since: Option<Instant>, peek: bool, job_info: bool,
    pub toast: Option<(Toast, Instant)>, toast_last: Toast,
    anim: HashMap<u64, (f32, f32, u64)>, active: u64, dragged: bool, frame: u64, dt: f32, busy: bool, live: bool, clip: Option<R>, pub cursor: u8,
    scroll: (f32, f32), cat: Option<Cat>, sel: usize, pub search: String, pub focus: Focus, task_in: String, calc_in: String, calc_done: bool, junk: Option<crate::clean::Junk>, junk_at: Option<Instant>, junk_busy: u8, junk_bin: bool, junk_freed: Option<u64>, city_in: String,
    pub media: Media, art: Option<ID2D1Bitmap1>, art_px: Option<(u32, u32, Vec<u8>)>, acc: [f32; 3], acc_v: [f32; 3], seek: Option<f32>, peak: f32, bars: [f32; 5], t: f32,
    pub audio: Audio, vol_drag: Option<f32>,
    pub stats: Stats, levels: [(f32, bool); 4], pub weather: Weather, pub desk: Vec<Item>, pub apps: Vec<Item>, icons: HashMap<String, Option<ID2D1Bitmap1>>,
    pub now: Now, cal_off: i32, pub clips: Vec<String>,
    timer_end: Option<Instant>, timer_left: f32, timer_total: f32,
    pub tr: Option<Tr>, tr_in: String, tr_id: u64,
    pub jobs: Vec<Job>,
    pub upd: Option<(String, String, String)>, pub upd_st: u8, upd_p: f32, upd_err: String, upd_told: String, pub tour: Option<u8>,
    pub autostart: bool, pub icons_on: bool, pub dark: bool, results: Vec<Item>, pub back_dirty: bool,
}

fn id(n: &str, i: usize) -> u64 { let mut h = 0xcbf29ce484222325u64 ^ (i as u64 + 1).wrapping_mul(0x9E3779B97F4A7C15); for b in n.bytes() { h = (h ^ b as u64).wrapping_mul(0x100000001b3); } h }

const MON: [&str; 12] = ["января", "февраля", "марта", "апреля", "мая", "июня", "июля", "августа", "сентября", "октября", "ноября", "декабря"];
const MONN: [&str; 12] = ["Январь", "Февраль", "Март", "Апрель", "Май", "Июнь", "Июль", "Август", "Сентябрь", "Октябрь", "Ноябрь", "Декабрь"];
const ORANGE: Col = rgb(0xFF9F0A);
const WDF: [&str; 7] = ["Понедельник", "Вторник", "Среда", "Четверг", "Пятница", "Суббота", "Воскресенье"];
fn dkey(y: i32, m: u32, d: u32) -> String { format!("{y:04}-{m:02}-{d:02}") }
fn shift_day((y, m, d): (i32, u32, u32), k: i32) -> (i32, u32, u32) {
    let mut d = d as i32 + k; let (mut y, mut m) = (y, m);
    while d < 1 { if m == 1 { m = 12; y -= 1 } else { m -= 1 } d += days_in(y, m) as i32; }
    while d > days_in(y, m) as i32 { d -= days_in(y, m) as i32; if m == 12 { m = 1; y += 1 } else { m += 1 } }
    (y, m, d as u32)
}
const WDS: [&str; 7] = ["пн", "вт", "ср", "чт", "пт", "сб", "вс"];
const T1: Col = white(0.96);
const T2: Col = white(0.62);
const T3: Col = white(0.42);

fn mixc(a: Col, b: Col, t: f32) -> Col { Col(mix(a.0, b.0, t), mix(a.1, b.1, t), mix(a.2, b.2, t), mix(a.3, b.3, t)) }
fn days_in(y: i32, m: u32) -> u32 { match m { 4 | 6 | 9 | 11 => 30, 2 => if y % 4 == 0 && (y % 100 != 0 || y % 400 == 0) { 29 } else { 28 }, _ => 31 } }
fn weekday(y: i32, m: u32, d: u32) -> u32 { let t = [0, 3, 2, 5, 0, 3, 5, 1, 4, 6, 2, 4]; let y = if m < 3 { y - 1 } else { y }; ((y + y / 4 - y / 100 + y / 400 + t[m as usize - 1] + d as i32) % 7 + 6) as u32 % 7 }
fn mmss(s: f64) -> String { let s = s.max(0.) as i64; if s >= 3600 { format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60) } else { format!("{}:{:02}", s / 60, s % 60) } }
fn deg(v: f32) -> String { let r = v.round() as i32; if r < 0 { format!("−{}°", -r) } else { format!("{r}°") } }
fn speed(b: f64) -> String { if b < 1000. { "0 КБ/с".into() } else if b < 1e6 { format!("{:.0} КБ/с", b / 1e3) } else { format!("{:.1} МБ/с", b / 1e6).replace('.', ",") } }
pub fn wicon(code: i32, day: bool) -> (Icon, Col, &'static str) {
    let sun = rgb(0xFFD257); let moon = rgb(0xBFD0FF); let rain = rgb(0x7CC4FF); let gr = rgb(0xD5DEEA);
    match code {
        0 => if day { (icons::SUN, sun, "Ясно") } else { (icons::MOON, moon, "Ясно") },
        1 | 2 => if day { (icons::CLOUD_SUN, sun, "Малооблачно") } else { (icons::CLOUD_MOON, moon, "Малооблачно") },
        3 => (icons::CLOUD, gr, "Пасмурно"),
        45 | 48 => (icons::CLOUD_FOG, gr, "Туман"),
        51..=57 => (icons::CLOUD_RAIN, rain, "Морось"),
        61..=67 | 80..=82 => (icons::CLOUD_RAIN, rain, "Дождь"),
        71..=77 | 85 | 86 => (icons::CLOUD_SNOW, white(0.95), "Снег"),
        95..=99 => (icons::CLOUD_LIGHTNING, sun, "Гроза"),
        _ => (icons::CLOUD, gr, ""),
    }
}
/// A file on its way to or from a friend or a device nearby (src 1 friends, 2 nearby).
pub struct Job { pub id: u64, pub title: String, pub p: f32, pub st: u8, pub src: u8 }
/// The first-start tips: icon, what, how.
const TIPS: [(Icon, &str, &str); 4] = [
    (icons::HOUSE, "Alt + Q — открыть остров", "плеер, рабочий стол, поиск и всё остальное"),
    (icons::LANGUAGES, "Alt + T — перевести", "выдели французский или английский текст где угодно"),
    (icons::PACKAGE, "Потряси файлы", "зажми их и потряси мышью вбок — появится контейнер"),
    (icons::INBOX, "Брось папку на остров", "она останется на полке, под рукой"),
];
/// The quick translation shown in the island.
/// "14 МБ"
fn human(b: u64) -> String { let f = b as f64; if f >= 1e11 { format!("{:.0} ГБ", f / 1e9) } else if f >= 1e9 { format!("{:.1} ГБ", f / 1e9).replace('.', ",") } else if f >= 1e6 { format!("{:.0} МБ", f / 1e6) } else if f >= 1e3 { format!("{:.0} КБ", f / 1e3) } else { format!("{b} Б") } }
/// A question from a friend that waits for a yes or no in the pill: a friend request (kind 0, by key) or a file (kind 1, by id).
#[derive(Clone)]
pub struct Ask { kind: u8, key: String, fid: u64, who: String, what: String }
pub struct Tr { pub src: String, pub out: String, pub from: String, pub to: String, pub busy: bool, pub err: String, pub h: f32 }
fn lang_ru(c: &str) -> String {
    let n = match c { "ru" => "Русский", "fr" => "Французский", "en" => "Английский", "de" => "Немецкий", "es" => "Испанский", "it" => "Итальянский", "uk" => "Украинский", "pt" => "Португальский", "ar" => "Арабский", "tr" => "Турецкий", "pl" => "Польский", "nl" => "Нидерландский", "" => "Текст", _ => "" };
    if n.is_empty() { c.to_uppercase() } else { n.into() }
}
pub fn cat_info(c: Cat) -> (&'static str, Icon) {
    match c {
        Cat::Shelf => ("Полка", icons::INBOX), Cat::Apps => ("Программы", icons::APP_WINDOW), Cat::Games => ("Игры", icons::GAMEPAD_2), Cat::Folders => ("Папки", icons::FOLDER),
        Cat::Docs => ("Документы", icons::FILE_TEXT), Cat::Design => ("Дизайн", icons::PALETTE), Cat::Images => ("Картинки", icons::IMAGE), Cat::Video => ("Видео", icons::FILM),
        Cat::Music => ("Музыка", icons::MUSIC), Cat::Code => ("Код", icons::CODE), Cat::Archives => ("Архивы", icons::ARCHIVE), Cat::System => ("Система", icons::MONITOR), Cat::Other => ("Прочее", icons::PACKAGE),
    }
}

impl App {
    pub fn new(g: Gfx, cfg: Cfg, l: Links) -> App {
        let m = cfg.timer_s as f32 / 60.;
        App {
            g, l, inp: In::default(), acts: vec![], open: false, tab: Tab::Home, dir: 1.,
            wave: None, tabs: (Spring::new(0., 0.3, 0.9), Spring::new(0., 0.3, 0.9)), drawing: false, go_next: None, go_focus: None,
            w: Spring::new(120., 0.4, 0.8), h: Spring::new(36., 0.4, 0.8), y: Spring::new(-60., 0.5, 0.8), ot: Spring::new(0., 0.4, 1.), tt: Spring::new(1., 0.35, 1.),
            pk: Spring::new(0., 0.35, 1.), bub: Spring::new(0., 0.45, 0.75), tst: Spring::new(0., 0.35, 1.), drop_t: Spring::new(0., 0.35, 1.), mo: Motion::default(),
            hidden: false, reveal: false, keep: false, day: None, note_in: String::new(), note_scroll: 0, note_shown: 0, no_click: false, ball: Ball::default(), rep: None, soon: None, dock_drag: None, shelf_drag: None, grid: (r(0., 0., 0., 0.), 1., 1.), dock_rect: r(0., 0., 0., 0.), dock_off: 0., tab_rects: [r(0., 0., 0., 0.); 6], dropping: false, me: String::new(), friends: vec![], fr_code: None, name_in: String::new(), code_in: String::new(), naming: false, asks: vec![], fr_send: vec![], p2p_on: false, poke_t: 0., fr_rm: None, ed: Ed::default(), msg_in: String::new(), fr_msg: None, chat: HashMap::new(), fr_rows: vec![], lan: vec![], fr_mode: 0, lan_alias: String::new(), catching: None, saved_lbl: "Скачано", hover_since: None, peek: false, job_info: false, toast: None, toast_last: Toast::Volume,
            anim: HashMap::new(), active: 0, dragged: false, frame: 0, dt: 0., busy: true, live: false, clip: None, cursor: 0,
            scroll: (0., 0.), cat: None, sel: 0, search: String::new(), focus: Focus::Search, task_in: String::new(), calc_in: String::new(), calc_done: false, junk: None, junk_at: None, junk_busy: 0, junk_bin: false, junk_freed: None, city_in: cfg.city.clone(),
            media: Media::default(), art: None, art_px: None, acc: [0.8, 0.85, 1.], acc_v: [0.8, 0.85, 1.], seek: None, peak: 0., bars: [0.; 5], t: 0.,
            audio: Audio::default(), vol_drag: None, stats: Stats::default(), levels: [(0., false); 4], weather: Weather::default(), desk: vec![], apps: vec![], icons: HashMap::new(),
            now: Now::default(), cal_off: 0, clips: vec![], timer_end: None, timer_left: m * 60., timer_total: m * 60., tr: None, tr_in: String::new(), tr_id: 0, jobs: vec![], upd: None, upd_st: 0, upd_p: 0., upd_err: String::new(), upd_told: String::new(), tour: None,
            autostart: false, icons_on: true, dark: true, results: vec![], back_dirty: true, cfg,
        }
    }

    // ---------- events ----------
    pub fn event(&mut self, e: Ev) -> bool {
        match e {
            Ev::P2p(p) => { self.p2p_event(p); true }
            Ev::Lan(e) => { self.lan_event(e); true }
            Ev::Junk(j) => { self.junk = Some(j); if self.junk_busy == 1 { self.junk_busy = 0; } self.open && self.tab == Tab::Tools }
            Ev::Cleaned(n) => { self.junk_busy = 0; self.junk_freed = Some(n); self.junk_at = Some(Instant::now()); self.toast(Toast::Info(icons::CHECK, if n > 0 { format!("Освобождено {}", human(n)) } else { "Уже чисто".into() }), 2.5); true }
            Ev::Upd(u) => {
                match u {
                    Some(x) => { if self.upd_told != x.0 && self.upd_st != 4 { self.upd_told = x.0.clone(); if self.tour.is_none() { self.toast(Toast::Update(x.0.clone()), 6.); } } self.upd = Some(x); if self.upd_st != 4 { self.upd_st = 3; } }
                    None => { self.upd = None; self.upd_st = 2; }
                }
                true
            }
            Ev::UpdProg(p) => { self.upd_p = p; self.open }
            Ev::UpdReady(p) => { self.upd_st = 5; self.toast(Toast::Info(icons::ARROW_DOWN, "Ставлю обновление, Capsule перезапустится".into()), 4.); self.acts.push(Act::RunUpdate(p)); true }
            Ev::UpdFail(e) => { if self.upd_st == 1 || self.upd_st == 4 { self.upd_st = 6; self.upd_err = e; } true }
            Ev::Tr(id, r) => {
                if id != self.tr_id { return false }
                if let Some(t) = &mut self.tr { t.busy = false; match r { Ok((o, f)) => { t.out = o; if !f.is_empty() { t.from = f; } } Err(e) => t.err = e } }
                true
            }
            Ev::Media(m) => { let re = m.title != self.media.title || m.playing != self.media.playing || m.on != self.media.on || self.open || self.peek; self.media = m; re }
            Ev::Art(_, a) => { match a { Some((w, h, px, c)) => { self.art = self.g.bitmap(w, h, &px); self.art_px = Some((w, h, px)); self.acc = c; } None => { self.art = None; self.art_px = None; self.acc = [0.8, 0.85, 1.]; } } true }
            Ev::Audio(a, ext) => { if self.vol_drag.is_none() { self.audio = a; } if ext && !self.open && !self.peek { self.toast(Toast::Volume, 1.6); } true }
            Ev::Device(n) => { if !n.is_empty() { self.toast(Toast::Device(n.split(" (").next().unwrap_or(&n).to_string()), 2.6); } true }
            // silence with the bars already down: nothing to redraw
            Ev::Peak(p) => { let still = p < 0.002 && self.peak < 0.002 && self.bars.iter().all(|b| *b < 0.02); self.peak = p; !still && self.meter() }
            Ev::Stats(s) => {
                if let (Some(a), Some(b)) = (s.bat, self.stats.bat) { if a.1 != b.1 { self.toast(Toast::Battery(a.1), 2.6); } else if !a.1 && a.0 <= 0.15 && b.0 > 0.15 { self.toast(Toast::Battery(false), 4.); } }
                // redrawn only when something that is on screen has changed
                let k = |s: &Stats| { let p = |v: f32| (v * 100.).round() as i32; (p(s.cpu), p(s.ram), p(s.disk), (s.disk_free * 10.) as i64, speed(s.down), speed(s.up), s.bat.map(|b| (p(b.0), b.1))) };
                let (a, b) = (k(&s), k(&self.stats)); self.stats = s; self.open && match self.tab { Tab::Home => a != b, Tab::Tools => a.3 != b.3, _ => false }
            }
            Ev::Weather(w) => { if w.ok || !self.weather.ok || w.err.contains("найден") { self.weather = w; } true }
            Ev::Desk(v) => {
                self.desk = v; self.refilter();
                // first start: the panel begins with the programs found on the desktop, from then on it is yours
                if self.cfg.dock.is_none() && !self.desk.is_empty() {
                    let mut a: Vec<&Item> = self.desk.iter().filter(|i| matches!(i.cat, Cat::Apps | Cat::Games)).collect();
                    a.sort_by_key(|i| (u32::MAX - self.cfg.uses.get(&i.path).copied().unwrap_or(0), i.path.to_lowercase().ends_with(".exe")));
                    self.cfg.dock = Some(a.into_iter().take(6).map(|i| (i.name.clone(), i.path.clone())).collect());
                    self.acts.push(Act::Save);
                }
                for i in self.desk.iter().filter(|i| !i.thumb) { if !self.icons.contains_key(&i.path) { self.icons.insert(i.path.clone(), None); if let Some(d) = &self.l.desk { let _ = d.send(desk::Cmd::Icon(i.path.clone(), (48. * self.g.s).ceil() as i32)); } } }
                self.open
            }
            Ev::Apps(v) => { self.apps = v; self.refilter(); self.open }
            Ev::Icon(p, px) => { let b = px.and_then(|(w, h, v)| self.g.bitmap(w, h, &v)); self.icons.insert(p, b); self.open }
            Ev::Shared(h) => { if !self.cfg.visible && self.g.open_shared(h).is_ok() { self.back_dirty = true; } true }
            Ev::Backdrop => { self.back_dirty = true; !self.tucked() }
            Ev::BackdropLost => false,
            Ev::Missing(p) => { let n = p.trim_end_matches('\\').rsplit('\\').next().unwrap_or("").to_string(); self.toast(Toast::Info(icons::X, format!("Не найдено: {n}")), 2.6); true }
        }
    }
    /// A sound, when sounds are on.
    pub fn sfx(&mut self, s: crate::sfx::Sfx) { if self.cfg.sounds { self.acts.push(Act::Sfx(s)); } }
    pub fn toast(&mut self, t: Toast, sec: f32) {
        {
            use crate::sfx::Sfx;
            let s = match &t { Toast::Saved(..) => Some(Sfx::Done), Toast::DlFail(_) => Some(Sfx::Error), Toast::Poke(..) | Toast::Msg(..) => Some(Sfx::Poke), Toast::Update(_) => Some(Sfx::Ask), Toast::Info(ic, _) if *ic == icons::COPY => Some(Sfx::Tick), _ => None };
            if let Some(s) = s { self.sfx(s); }
            match &t { Toast::Saved(..) => self.mo.emote(Emote::Gulp), Toast::DlFail(_) => self.mo.emote(Emote::Shake), Toast::Poke(..) | Toast::Msg(..) => self.mo.emote(Emote::Hop), Toast::TimerDone => { self.mo.emote(Emote::Pulse); self.mo.pulse = 1.1; } _ => {} }
        }
        if let Some((Toast::TimerDone, u)) = &self.toast { if *u > Instant::now() && t != Toast::TimerDone { return } }
        self.toast_last = t.clone();
        self.toast = Some((t, Instant::now() + Duration::from_secs_f32(sec)));
        self.busy = true;
    }
    pub fn set_open(&mut self, o: bool) {
        if o != self.open { self.sfx(if o { crate::sfx::Sfx::Open } else { crate::sfx::Sfx::Close }); if o { self.mo.emote(Emote::Crouch); } }
        if o == self.open { return }
        if self.catching.take().is_some() { self.acts.push(Act::CatchKey(None)); }
        self.open = o; self.peek = false; self.keep = false; self.day = None; self.note_in.clear(); self.dock_drag = None; self.hover_since = None; self.active = 0;
        if o {
            self.toast = None; self.job_info = false; self.search.clear(); self.focus = Focus::Search; self.tr = None; self.scroll = (0., 0.); self.sel = 0; self.cal_off = 0;
            self.icons_on = desk::icons_visible();
            if self.tab == Tab::Set { self.tab = Tab::Home; }
            self.tt.v = 1.; self.tt.t = 1.;
            let (w, h) = self.target();
            // the glass spreads first, then pours down, with a little give at the end
            self.w.set(w, 0.32, 0.90); self.h.set(h, 0.40, 0.88); self.ot.set(1., 0.32, 1.);
            self.acts.push(Act::Open);
        } else {
            self.ot.set(0., 0.22, 1.); self.reveal = false;
            self.inp.down = false; self.vol_drag = None; self.seek = None;
            let (w, h) = self.target();
            self.w.set(w, 0.30, 0.94); self.h.set(h, 0.26, 0.96);
            self.acts.push(Act::Close); self.acts.push(Act::Save);
        }
        self.tell();
        self.busy = true;
    }
    pub fn tell(&self) {
        if let Some(s) = &self.l.sys { let _ = s.send(sys::Cmd::Active(self.open)); }
    }
    pub fn go(&mut self, t: Tab) {
        if t == self.tab && self.search.is_empty() { return }
        // while a frame is being drawn the change waits for its end, so the old tab stays whole for the wave
        if self.drawing { self.go_next = Some(t); self.busy = true; return }
        self.dir = if (t as i32) > (self.tab as i32) { 1. } else { -1. };
        self.day = None; self.note_in.clear();
        self.tab = t; self.search.clear(); self.focus = Focus::Search; self.scroll = (0., 0.); self.sel = 0;
        if t == Tab::Friends { self.p2p_up(); if self.naming { self.focus = Focus::Name; } }
        // the drop in the header: the edge in front is the quick one
        let (q, l) = ((0.21, 0.92), (0.36, 0.94)); let (a, b) = if self.dir > 0. { (l, q) } else { (q, l) };
        let (x, y) = (self.tabs.0.t, self.tabs.1.t); self.tabs.0.set(x, a.0, a.1); self.tabs.1.set(y, b.0, b.1);
        self.tt = Spring::new(0., 0.28, 1.); self.tt.t = 1.;
        if self.cfg.wave && self.open && self.ot.v > 0.6 && self.g.keep(self.wave.is_some()) {
            let y = if self.inp.inside { self.inp.m.1 } else { self.y.v + 31. };
            self.wave = Some(Wave { t: 0., dir: self.dir, y }); self.tt.v = 1.;
        }
        let (w, h) = self.target(); self.w.set(w, 0.32, 0.76); self.h.set(h, 0.36, 0.70);
        self.busy = true;
    }
    fn media_c(&self) -> bool { self.media.on && (self.media.playing || self.media.at.map(|a| a.elapsed().as_secs() < 600).unwrap_or(false)) }
    fn toast_on(&self) -> bool { self.toast.as_ref().map(|t| t.1 > Instant::now()).unwrap_or(false) && !self.open }
    pub fn meter(&self) -> bool { self.media.on && self.media.playing && !self.tucked() && (!self.open || self.tab == Tab::Home) }
    fn timer_now(&self) -> f32 { self.timer_end.map(|e| e.saturating_duration_since(Instant::now()).as_secs_f32()).unwrap_or(self.timer_left) }
    fn target(&self) -> (f32, f32) {
        if self.open {
            if let Some(t) = &self.tr { return (640., t.h) }
            return if !self.search.is_empty() { (760., 470.) } else { match self.tab { Tab::Desk => (760., 488.), Tab::Shelf => (760., (self.shelf_rows() as f32 * 94. + 126.).clamp(314., 502.)), Tab::Tools => (760., 424.), Tab::Set => (760., 505.), Tab::Friends => (760., if self.fr_msg.is_some() { 500. } else { 422. }), _ => (760., 372.) } };
        }
        if self.dropping { return ([0., 0., 430., 600.][self.zones().len()], 104.) }
        if !self.asks.is_empty() && !self.toast_on() { return (if self.asks[0].kind == 2 { 540. } else { 460. }, 44.) }
        if self.toast_on() {
            return match &self.toast_last { Toast::Poke(..) => (330., 44.), Toast::Msg(_, w, t) => { let n = (w.chars().count() + t.chars().count()) as f32; if n > 48. { (520., 64.) } else { ((n * 7.4 + 96.).clamp(300., 520.), 44.) } } Toast::Info(_, s) => ((s.chars().count() as f32 * 7.2 + 72.).clamp(300., 520.), 42.), Toast::TimerDone => (340., 56.), Toast::Note(_) => (420., 46.), Toast::Tip(_) => (480., 66.), Toast::Update(_) => (360., 44.), Toast::Saved(..) => (460., 44.), Toast::DlFail(_) => (380., 44.), Toast::Volume => (270., 42.), Toast::Lang(..) => (176., 40.), _ => (300., 42.) };
        }
        if !self.jobs.is_empty() { return if self.job_info && !self.jobs.is_empty() { (420., 68.) } else { (380., 40.) } }
        if self.peek && self.media_c() { return (376., 72.) }
        let hv = if self.inp.inside { (10., 4.) } else { (0., 0.) };
        let b = if self.media_c() { 252. } else if self.weather.ok { 158. } else { 150. };
        (b + hv.0, 36. + hv.1)
    }
    /// island rect in window DIPs
    pub fn rect(&self) -> R { r(WW / 2. - self.w.v / 2., self.y.v, self.w.v, self.h.v) }
    /// where input must be accepted: settles instantly so clicks never go missing
    pub fn hit_rect(&self) -> R {
        let (w, h) = (self.w.t, self.h.t);
        let b = if self.bub.t > 0.5 { 8. + 36. } else { 0. };
        if self.open { r(WW / 2. - w / 2., TOP, w, h) } else if self.tucked() { r(WW / 2. - w / 2., 0., w, 0.) } else { r(WW / 2. - w / 2., 0., w + b, h + TOP) }
    }
    #[cfg(feature = "diag")] pub fn target_h(&self) -> f32 { self.h.t }
    #[cfg(feature = "diag")] pub fn target_y(&self) -> f32 { self.y.t }
    pub fn animating(&self) -> bool { self.busy }
    /// Should be out of sight right now: a full-screen app is running, or nobody called for the island.
    pub fn tucked(&self) -> bool { !self.open && (self.hidden || (self.cfg.autohide && !self.reveal && !self.toast_on() && !self.dropping && self.jobs.is_empty() && self.asks.is_empty())) }
    pub fn fully_hidden(&self) -> bool { self.tucked() && self.y.v < -self.h.v - 20. }
    /// A slow motion asked for its next frame, and this long is left until it.
    pub fn soon(&self) -> Option<u32> { self.soon.filter(|_| self.open).map(|t| t.saturating_duration_since(Instant::now()).as_millis() as u32) }
    pub fn next_wake(&self) -> u32 {
        // while it is out and may have to go back, the pointer is followed; tucked away, the mouse hook does the waking
        let mut ms = if self.cfg.autohide && self.reveal && !self.open && !self.hidden { 60. } else { 250. };
        if let Some((_, u)) = &self.toast { let d = u.saturating_duration_since(Instant::now()).as_secs_f32() * 1000.; if d > 0. { ms = f32::min(ms, d + 2.); } }
        if let Some(h) = self.hover_since { if !self.peek { ms = f32::min(ms, (130. - h.elapsed().as_millis() as f32).max(5.)); } }
        ms as u32
    }

    /// Called ~4 times a second; returns true if something visible changed.
    pub fn tick(&mut self, now: Now) -> bool {
        let mut ch = (now.mi, now.h, now.d) != (self.now.mi, self.now.h, self.now.d);
        self.now = now;
        // reminders for today: shown once when the program starts and once when the day begins
        let dk = now.y * 10000 + now.mo as i32 * 100 + now.d as i32;
        if now.mo > 0 && dk != self.note_shown {
            self.note_shown = dk;
            let k = dkey(now.y, now.mo, now.d);
            let v: Vec<&String> = self.cfg.notes.iter().filter(|x| x.0 == k).map(|x| &x.1).collect();
            if let Some(f) = v.first() { let t = if v.len() > 1 { format!("{f}  +{}", v.len() - 1) } else { f.to_string() }; self.toast(Toast::Note(t), 9.); ch = true; }
        }
        if let Some((_, u)) = &self.toast { if *u <= Instant::now() { self.toast = None; ch = true; } }
        if let Some(e) = self.timer_end {
            if Instant::now() >= e { self.timer_end = None; self.timer_total = self.cfg.timer_s as f32; self.timer_left = self.timer_total; self.toast(Toast::TimerDone, 60.); if self.open { self.set_open(false); self.toast(Toast::TimerDone, 60.); } self.acts.push(Act::Beep); }
            ch = true;
        }
        if self.open && self.media.playing { ch = true; }
        if self.hover_since.map(|h| h.elapsed().as_millis() >= 130).unwrap_or(false) && !self.peek && !self.open { self.peek = true; ch = true; }
        ch
    }
    pub fn mouse_in(&mut self, i: bool) {
        if i == self.inp.inside { return }
        self.inp.inside = i;
        if i && !self.open { self.hover_since = Some(Instant::now()); } else { self.hover_since = None; self.peek = false; }
        self.busy = true;
    }
    fn refilter(&mut self) {
        let q = self.search.trim().to_lowercase();
        self.results.clear();
        if q.is_empty() { return }
        // compare by keyboard keys too, so a wrong or mixed layout still finds the item
        let k = keys(&q);
        let score = |i: &Item| { let f = |n: &str, q: &str| if n.starts_with(q) { 0 } else if n.split(|c: char| !c.is_alphanumeric()).any(|w| w.starts_with(q)) { 1 } else if n.contains(q) { 2 } else { 9 }; f(&i.low, &q).min(f(&keys(&i.low), &k) + 3) };
        let mut v: Vec<(i32, u32, usize, &Item)> = self.desk.iter().map(|i| (0, i)).chain(self.apps.iter().map(|i| (1, i))).filter_map(|(k, i)| { let s = score(i); (s < 9).then(|| (s, u32::MAX - self.cfg.uses.get(&i.path).copied().unwrap_or(0), k, i)) }).collect();
        v.sort_by(|a, b| (a.0, a.1, a.2).cmp(&(b.0, b.1, b.2)).then(a.3.low.cmp(&b.3.low)));
        let mut seen = std::collections::HashSet::new();
        let mut paths = std::collections::HashSet::new();
        self.results = v.into_iter().filter(|x| paths.insert(x.3.path.clone())).filter(|x| x.3.cat != Cat::Apps || seen.insert(x.3.low.clone())).take(60).map(|x| x.3.clone()).collect();
    }
    /// Ctrl+V: the text goes where the caret is, over the selection. Only the translation field takes several lines.
    pub fn paste(&mut self, s: &str) {
        let s: String = if self.focus == Focus::Tr { s.replace("\r\n", "\n").chars().filter(|c| *c == '\n' || !c.is_control()).collect() }
            else { s.lines().next().unwrap_or("").chars().filter(|c| !c.is_control()).collect() };
        self.ed_replace(&s);
    }
    fn field(&mut self) -> &mut String { match self.focus { Focus::Search => &mut self.search, Focus::Task => &mut self.task_in, Focus::City => &mut self.city_in, Focus::Note => &mut self.note_in, Focus::Tr => &mut self.tr_in, Focus::Name => &mut self.name_in, Focus::Code => &mut self.code_in, Focus::Msg => &mut self.msg_in, Focus::Calc => &mut self.calc_in } }
    fn fstr(&self, f: Focus) -> &str { match f { Focus::Search => &self.search, Focus::Task => &self.task_in, Focus::City => &self.city_in, Focus::Note => &self.note_in, Focus::Tr => &self.tr_in, Focus::Name => &self.name_in, Focus::Code => &self.code_in, Focus::Msg => &self.msg_in, Focus::Calc => &self.calc_in } }

    // ---------- text editing: a caret that can go anywhere, selection, undo ----------
    /// The caret belongs to the focused field; a new field, or text changed from outside, puts it at the end.
    fn ed_sync(&mut self) {
        let n = self.fstr(self.focus).chars().count();
        if self.ed.foc != Some(self.focus) { self.ed.foc = Some(self.focus); self.ed.undo.clear(); self.ed.caret = n; self.ed.anchor = n; self.ed.word = false; }
        else if n != self.ed.len { self.ed.caret = n; self.ed.anchor = n; }
        self.ed.len = n;
    }
    fn ed_sel(&self) -> (usize, usize) { (self.ed.caret.min(self.ed.anchor), self.ed.caret.max(self.ed.anchor)) }
    /// Put `ins` in place of the selection (or at the caret).
    fn ed_replace(&mut self, ins: &str) {
        self.ed_sync();
        let f = self.focus; let (a, b) = self.ed_sel();
        let cur = self.fstr(f).chars().count();
        let room = maxlen(f).saturating_sub(cur - (b - a));
        let ins: String = ins.chars().take(room).collect();
        if a == b && ins.is_empty() { return }
        // one undo step per burst of typing
        if self.t - self.ed.undo_t > 0.8 || b - a > 1 || ins.chars().count() > 1 || ins == " " || self.ed.undo.is_empty() { self.ed.undo.push((self.fstr(f).to_string(), self.ed.caret)); if self.ed.undo.len() > 80 { self.ed.undo.remove(0); } }
        self.ed.undo_t = self.t;
        let st = self.field(); let (ba, bb) = (bi(st, a), bi(st, b)); st.replace_range(ba..bb, &ins);
        let k = a + ins.chars().count(); self.ed.caret = k; self.ed.anchor = k; self.ed.len = self.fstr(f).chars().count();
        self.edited();
    }
    fn edited(&mut self) { if self.focus == Focus::Tr { self.tr_edited() } else { self.typed() } }
    fn ed_to(&mut self, to: usize, extend: bool) { self.ed_sync(); self.ed.caret = to.min(self.ed.len); if !extend { self.ed.anchor = self.ed.caret; } self.ed.word = false; self.busy = true; }
    fn ed_undo(&mut self) {
        self.ed_sync();
        let Some((t, c)) = self.ed.undo.pop() else { return };
        *self.field() = t; let n = self.fstr(self.focus).chars().count();
        self.ed.len = n; self.ed.caret = c.min(n); self.ed.anchor = self.ed.caret; self.edited();
    }
    /// A press in a field at letter `p`: the caret goes there; a second press right after takes the whole word.
    fn ed_press(&mut self, p: usize) {
        let s = self.fstr(self.focus).to_string();
        let dbl = self.t - self.ed.last.0 < 0.4 && (self.ed.last.1 as isize - p as isize).abs() <= 1;
        self.ed.last = (self.t, p);
        if dbl {
            let c: Vec<char> = s.chars().collect(); let p = p.min(c.len());
            let (mut a, mut b) = (p, p);
            while a > 0 && !c[a - 1].is_whitespace() { a -= 1 } while b < c.len() && !c[b].is_whitespace() { b += 1 }
            self.ed.anchor = a; self.ed.caret = b; self.ed.word = true;
        } else { self.ed.caret = p; self.ed.anchor = p; self.ed.word = false; }
        self.busy = true;
    }
    /// The translation text: a line up or down, or the start or end of the line, by where the letters really are.
    fn tr_line(&mut self, dir: i32, extend: bool) {
        let s = self.tr_in.clone(); let iw = self.ed.tr_iw.max(10.);
        let (x, y, h) = self.g.pos_xy(&s, F::Reg, 13.5, iw, true, u16i(&s, self.ed.caret));
        let n = s.chars().count();
        let to = match dir {
            -1 => if y < h * 0.5 { 0 } else { ci(&s, self.g.hit_pos(&s, F::Reg, 13.5, iw, true, x, y - h * 0.5)) },
            1 => { let full = self.g.text_h(&s, F::Reg, 13.5, iw); if y + h * 1.5 > full { n } else { ci(&s, self.g.hit_pos(&s, F::Reg, 13.5, iw, true, x, y + h * 1.5)) } }
            2 => ci(&s, self.g.hit_pos(&s, F::Reg, 13.5, iw, true, -10., y + h * 0.5)),
            _ => ci(&s, self.g.hit_pos(&s, F::Reg, 13.5, iw, true, 99999., y + h * 0.5)),
        };
        self.ed_to(to, extend);
    }
    fn typed(&mut self) { if self.focus == Focus::Search { self.sel = 0; self.scroll = (0., 0.); self.refilter(); let (w, h) = self.target(); self.w.set(w, 0.32, 0.80); self.h.set(h, 0.34, 0.76); } self.busy = true; }
    fn cmd(&self, c: media::Cmd) { if let Some(m) = &self.l.media { let _ = m.send(c); } }
    fn aud(&self, c: audio::Cmd) { if let Some(m) = &self.l.audio { let _ = m.send(c); } }
    fn keyboard(&mut self) {
        let keys = std::mem::take(&mut self.inp.keys);
        let chars = std::mem::take(&mut self.inp.chars);
        if !self.open { return }
        let cols = 8usize;
        for k in keys {
            let (sh, ct) = (k & 0x100 != 0, k & 0x200 != 0);
            self.ed_sync();
            // the arrows edit text wherever there is text to edit; with an empty search they walk the grid
            let txt = self.focus != Focus::Search || !self.search.is_empty();
            let s = self.fstr(self.focus).to_string();
            match k & 0xFF {
                0x1B => if self.tr.is_some() { self.set_open(false) } else if self.day.is_some() { self.close_day() } else if self.focus == Focus::Msg { self.fr_msg = None; self.focus = Focus::Search } else if self.focus != Focus::Search { self.focus = Focus::Search } else if !self.search.is_empty() { self.search.clear(); self.typed() } else { self.set_open(false) },
                0x09 if self.tr.is_some() => {}
                0x09 => { let t = [Tab::Home, Tab::Desk, Tab::Shelf, Tab::Tools, Tab::Friends, Tab::Set]; let i = t.iter().position(|x| *x == self.tab).unwrap(); self.go(t[(i + 1) % 6]); }
                0x0D if sh && self.focus == Focus::Tr => self.ed_replace("\n"),
                0x0D => match self.focus {
                    Focus::Search => if let Some(i) = self.results.get(self.sel).cloned() { self.launch(i) },
                    Focus::Task => { let t = self.task_in.trim().to_string(); if !t.is_empty() { self.cfg.tasks.insert(0, (t, false)); self.task_in.clear(); self.acts.push(Act::Save); } }
                    Focus::City => self.set_city(),
                    Focus::Note => self.add_note(),
                    Focus::Tr => self.tr_go(),
                    Focus::Name => self.name_done(),
                    Focus::Code => self.code_go(),
                    Focus::Msg => self.msg_send(),
                    Focus::Calc => self.calc_key("="),
                },
                0x25 if txt => { let (a, _) = self.ed_sel(); let to = if ct { word_l(&s, self.ed.caret) } else if !sh && self.ed.caret != self.ed.anchor { a } else { self.ed.caret.saturating_sub(1) }; self.ed_to(to, sh) }
                0x27 if txt => { let (_, b) = self.ed_sel(); let to = if ct { word_r(&s, self.ed.caret) } else if !sh && self.ed.caret != self.ed.anchor { b } else { self.ed.caret + 1 }; self.ed_to(to, sh) }
                0x24 if txt => if self.focus == Focus::Tr && !ct { self.tr_line(2, sh) } else { self.ed_to(0, sh) },
                0x23 if txt => if self.focus == Focus::Tr && !ct { self.tr_line(3, sh) } else { let n = s.chars().count(); self.ed_to(n, sh) },
                0x26 if self.focus == Focus::Tr => self.tr_line(-1, sh),
                0x28 if self.focus == Focus::Tr => self.tr_line(1, sh),
                0x2E if txt => { if self.ed.caret == self.ed.anchor { self.ed.anchor = if ct { word_r(&s, self.ed.caret) } else { (self.ed.caret + 1).min(self.ed.len) }; } self.ed_replace("") }
                0x27 => self.sel = (self.sel + 1).min(self.results.len().saturating_sub(1)),
                0x25 => self.sel = self.sel.saturating_sub(1),
                0x28 => self.sel = (self.sel + cols).min(self.results.len().saturating_sub(1)),
                0x26 => self.sel = self.sel.saturating_sub(cols),
                _ => {}
            }
        }
        for c in chars {
            self.ed_sync();
            match c {
                '\u{8}' => { if self.ed.caret == self.ed.anchor { self.ed.anchor = self.ed.caret.saturating_sub(1); } self.ed_replace("") }
                '\u{7f}' => { if self.ed.caret == self.ed.anchor { self.ed.anchor = word_l(self.fstr(self.focus), self.ed.caret); } self.ed_replace("") }
                '\u{16}' => self.acts.push(Act::Paste),
                '\u{1}' => { self.ed.anchor = 0; self.ed.caret = self.ed.len; self.busy = true; }
                '\u{3}' | '\u{18}' => {
                    let (a, b) = self.ed_sel();
                    if a < b { let t: String = self.fstr(self.focus).chars().skip(a).take(b - a).collect(); self.acts.push(Act::Copy(t)); if c == '\u{18}' { self.ed_replace("") } }
                }
                '\u{1a}' => self.ed_undo(),
                ' ' if self.focus == Focus::Search && self.search.is_empty() => if self.media.on { self.cmd(media::Cmd::Toggle) },
                c if !c.is_control() => self.ed_replace(&c.to_string()),
                _ => {}
            }
        }
    }
    /// Opens the island on the translation of `text` (an empty text opens an empty field to type in).
    pub fn tr_open(&mut self, text: &str) {
        let t = text.trim().chars().take(5000).collect::<String>();
        self.set_open(true);
        self.tr = Some(Tr { src: String::new(), out: String::new(), from: String::new(), to: String::new(), busy: false, err: String::new(), h: 240. });
        self.tr_in = t; self.focus = Focus::Tr;
        if !self.tr_in.is_empty() { self.tr_go(); }
        let (w, h) = self.target(); self.w.set(w, 0.34, 0.74); self.h.set(h, 0.40, 0.66);
        self.busy = true;
    }
    /// Translates the field into Russian (French, English or whatever it is).
    fn tr_go(&mut self) {
        let src = self.tr_in.trim().to_string(); if src.is_empty() { return }
        self.tr_id += 1;
        if let Some(t) = &mut self.tr {
            t.src = src.clone(); t.to = "ru".into(); t.out.clear(); t.err.clear();
            // nothing to do for Russian
            if crate::tr::cyrillic(&src) { t.from = "ru".into(); t.busy = false; t.err = "Это уже по-русски".into(); self.busy = true; return }
            t.busy = true;
        }
        self.acts.push(Act::Translate(self.tr_id, src));
        self.busy = true;
    }
    fn tr_edited(&mut self) { self.busy = true; }
    /// The new keys for the action being set (u32::MAX: cancelled). Another action with the same keys gives them up.
    #[cfg(feature = "diag")] pub fn catch_start(&mut self, a: usize) { self.catching = Some(a); }
    pub fn key_caught(&mut self, b: u32) {
        let Some(a) = self.catching.take() else { return };
        if b != u32::MAX {
            for (i, x) in self.cfg.keys.iter_mut().enumerate() { if i != a && *x == b && b != 0 { *x = 0; } }
            self.cfg.keys[a] = b;
        }
        self.busy = true;
    }
    // ---------- friends ----------
    fn p2p_up(&mut self) { if !self.p2p_on { self.p2p_on = true; self.acts.push(Act::P2p(crate::p2p::Cmd::Start)); } }
    fn name_done(&mut self) {
        let n: String = self.name_in.trim().chars().take(40).collect();
        if !n.is_empty() { self.me = n.clone(); self.acts.push(Act::P2p(crate::p2p::Cmd::Rename(n))); }
        self.naming = false; self.focus = Focus::Search; self.busy = true;
    }
    fn code_go(&mut self) {
        let c = self.code_in.trim().to_string();
        if c.is_empty() { return }
        self.p2p_up(); self.acts.push(Act::P2p(crate::p2p::Cmd::Join(c))); self.code_in.clear(); self.focus = Focus::Search; self.busy = true;
    }
    /// Files dropped on "Другу": the tab opens and asks to whom.
    pub fn p2p_pick(&mut self, f: Vec<String>) { self.fr_send = f; self.set_open(true); self.go(Tab::Friends); self.busy = true; }
    /// Files dropped on a friend's row in the open tab (or a row clicked while files wait).
    pub fn friend_at(&self, m: (f32, f32)) -> Option<String> {
        if self.tab != Tab::Friends || !self.open { return None }
        self.fr_rows.iter().find(|(_, r)| r.has(m)).map(|(id, _)| id.clone())
    }
    /// The chat with a friend opens in their row, ready to type.
    fn chat_open(&mut self, id: String) { self.fr_msg = Some(id); self.fr_rm = None; self.msg_in.clear(); self.focus = Focus::Msg; self.busy = true; }
    fn chat_add(&mut self, id: &str, l: Line) { let v = self.chat.entry(id.to_string()).or_default(); v.push(l); if v.len() > 30 { v.remove(0); } }
    fn msg_send(&mut self) {
        let Some(id) = self.fr_msg.clone() else { return };
        let t = self.msg_in.trim().to_string();
        if t.is_empty() { return }
        self.p2p_up();
        self.acts.push(Act::P2p(crate::p2p::Cmd::Say(id.clone(), t.clone())));
        self.chat_add(&id, Line { mine: true, text: t, ok: false });
        self.msg_in.clear(); self.busy = true;
    }
    pub fn mouse(&self) -> (f32, f32) { self.inp.m }
    pub fn p2p_send(&mut self, id: String, f: Vec<String>) {
        if let Some(k) = id.strip_prefix("lan:") { if !f.is_empty() { self.acts.push(Act::Lan(crate::lan::Cmd::Send(k.to_string(), f))); } self.fr_send.clear(); self.busy = true; return }
        if !f.is_empty() { self.acts.push(Act::P2p(crate::p2p::Cmd::Send(id, f))); } self.fr_send.clear(); self.busy = true; }
    fn p2p_event(&mut self, e: crate::p2p::PEv) {
        use crate::p2p::PEv;
        match e {
            PEv::Me(n, set) => {
                self.me = n.clone(); if !set { self.naming = true; self.name_in = n.clone(); }
                // the name nearby devices see: the one friends see, plus where it is
                let a = format!("{n} · ПК"); if set && a != self.lan_alias { self.lan_alias = a.clone(); self.acts.push(Act::Lan(crate::lan::Cmd::Alias(a))); }
            }
            PEv::Friends(f) => { self.friends = f; if !self.friends.is_empty() { self.p2p_on = true; } }
            PEv::Code(c) => { self.fr_code = Some(c.clone()); self.acts.push(Act::Copy(c)); self.toast(Toast::Info(icons::COPY, "Код скопирован — отправь его другу".into()), 3.5); }
            PEv::Request(k, who) => { self.sfx(crate::sfx::Sfx::Ask); self.mo.emote(Emote::Hop); self.asks.retain(|a| a.key != k); self.asks.push(Ask { kind: 0, key: k, fid: 0, who, what: "хочет в друзья".into() }); self.toast = None; }
            PEv::Offer(fid, who, file, size) => { self.sfx(crate::sfx::Sfx::Ask); self.mo.emote(Emote::Hop); self.asks.push(Ask { kind: 1, key: String::new(), fid, who, what: format!("{file} · {}", human(size)) }); self.toast = None; }
            PEv::Poke(who, k) => { self.poke_t = 1.; self.toast(Toast::Poke(who, k), 3.5); }
            PEv::Msg(id, who, text) => {
                self.chat_add(&id, Line { mine: false, text: text.clone(), ok: true });
                // reading it right now in the open chat needs no toast, only the sound
                if self.open && self.fr_msg.as_deref() == Some(id.as_str()) && self.tab == Tab::Friends { self.sfx(crate::sfx::Sfx::Poke); }
                else { self.poke_t = 1.; self.toast(Toast::Msg(id, who, text), 8.); }
            }
            PEv::Said(id) => { if let Some(l) = self.chat.get_mut(&id).and_then(|v| v.iter_mut().rev().find(|l| l.mine && !l.ok)) { l.ok = true; } }
            PEv::Prog(fid, title, p, _in) => {
                if let Some(j) = self.jobs.iter_mut().find(|j| j.id == fid) { j.p = p; j.title = title; j.st = 1; j.src = 1; }
                else { self.jobs.push(Job { id: fid, title, p, st: 1, src: 1 }); }
            }
            PEv::Sent(fid, _) => { self.jobs.retain(|j| j.id != fid); }
            PEv::Got(fid, path) => {
                self.jobs.retain(|j| j.id != fid);
                if !path.is_empty() {
                    let t = std::path::Path::new(&path).file_name().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
                    self.acts.push(Act::ToBox(path.clone()));
                    self.saved_lbl = "Получено"; self.toast(Toast::Saved(t, path), 5.);
                }
            }
            PEv::Info(s) => self.toast(Toast::Info(icons::USERS, s), 3.5),
            PEv::Fail(s) => self.toast(Toast::DlFail(s), 4.),
        }
        self.busy = true;
    }
    fn lan_event(&mut self, e: crate::lan::LEv) {
        use crate::lan::LEv;
        match e {
            LEv::Devs(v) => { self.lan = v; }
            LEv::Ask(id, who, what) => { self.sfx(crate::sfx::Sfx::Ask); self.mo.emote(Emote::Hop); self.asks.push(Ask { kind: 2, key: id, fid: 0, who, what }); self.toast = None; }
            LEv::Text(who, t) => { self.acts.push(Act::Copy(t)); self.toast(Toast::Info(icons::COPY, format!("Текст с «{who}» в буфере — Ctrl+V")), 3.5); }
            LEv::Prog(fid, title, p, _in) => {
                if let Some(j) = self.jobs.iter_mut().find(|j| j.id == fid) { j.p = p; j.title = title; j.st = 1; j.src = 2; }
                else { self.jobs.push(Job { id: fid, title, p, st: 1, src: 2 }); }
            }
            LEv::Sent(fid, _) => { self.jobs.retain(|j| j.id != fid); }
            LEv::Got(fid, path) => {
                self.jobs.retain(|j| j.id != fid);
                if !path.is_empty() {
                    let t = std::path::Path::new(&path).file_name().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
                    self.acts.push(Act::ToBox(path.clone()));
                    self.saved_lbl = "Получено"; self.toast(Toast::Saved(t, path), 5.);
                }
            }
            LEv::Info(s) => self.toast(Toast::Info(icons::WIFI, s), 3.5),
            LEv::Fail(s) => self.toast(Toast::DlFail(s), 4.5),
        }
        self.busy = true;
    }
    /// My devices here now, for the box's send buttons: key, name, phone.
    pub fn my_devices(&self) -> Vec<(String, String, bool)> { self.lan.iter().filter(|d| d.mine && d.online).map(|d| (d.key.clone(), d.alias.clone(), d.phone)).collect() }
    /// Devices on the same Wi-Fi: mine first. Drop files on one to send; the clipboard button sends what's copied.
    fn nearby(&mut self, rt: R, y0: f32) {
        let blue = rgb(0x64D2FF); let gold = rgb(0xFFD60A);
        self.fr_rows.clear();
        let foot = format!("Этот ПК виден как «{}»", if self.lan_alias.is_empty() { "ПК" } else { &self.lan_alias });
        if self.lan.is_empty() {
            self.g.icon(icons::WIFI, rt.cx(), y0 + 80., 34., T3, 1.6, false);
            self.g.text("Рядом никого", r(rt.x, y0 + 110., rt.w, 22.), F::Med, 14., T2, Al::C);
            self.g.text("Открой LocalSend на телефоне или Маке\nв этой же Wi-Fi сети — они появятся здесь", r(rt.x + 16., y0 + 136., rt.w - 32., 40.), F::Reg, 12., T3, Al::C);
            self.g.text("LocalSend бесплатный: App Store, Google Play, localsend.org", r(rt.x + 16., y0 + 184., rt.w - 32., 18.), F::Reg, 11., T3, Al::C);
        }
        let mut y = y0; let mut act: Option<(String, u8)> = None;
        for (i, d) in self.lan.clone().into_iter().enumerate() {
            if y + 40. > rt.bottom() - 62. { break }
            let row = r(rt.x + 8., y, rt.w - 16., 40.); y += 44.;
            self.fr_rows.push((format!("lan:{}", d.key), row));
            let h = self.hit(id("lan", i), row);
            let hot = h.over && (self.dropping || !self.fr_send.is_empty());
            self.g.rrect(row, 14., if hot { blue.a(0.22) } else { white(0.05 * h.h) });
            let col = if d.online { T1 } else { T3 };
            self.g.icon(if d.phone { icons::SMARTPHONE } else { icons::LAPTOP }, row.x + 22., row.cy(), 17., col, 1.8, false);
            let sub = if !d.online { "не в сети".to_string() } else if !d.ok { "не проверено".to_string() } else if d.mine { "моё".to_string() } else { d.model.clone() };
            let tw = row.w - 44. - 50.;
            self.g.text(&d.alias, r(row.x + 44., row.y + 4., tw, 18.), F::Med, 13.5, col, Al::L);
            self.g.text(&sub, r(row.x + 44., row.y + 21., tw, 15.), F::Reg, 11., T3, Al::L);
            if !self.fr_send.is_empty() { if h.click { act = Some((d.key.clone(), 9)); } continue }
            let sb = r(row.right() - 38., row.cy() - 14., 28., 28.); let hs = self.hit(id("lanst", i), sb);
            self.g.orb(sb.cx(), sb.cy(), 14., if d.mine { gold.a(0.18 + 0.12 * hs.h) } else { white(0.05 + 0.1 * hs.h) }, KEY);
            self.g.icon(icons::STAR, sb.cx(), sb.cy(), 14., if d.mine { gold } else { T2.a(0.6 + 0.4 * hs.h) }, 1.8, false);
            if hs.click { act = Some((d.key.clone(), if d.mine { 0 } else { 1 })); }
            if hs.over { let t = if d.mine { "Убрать из моих" } else { "Моё — без вопросов, и в контейнере" }; self.g.text(t, r(row.x + 44., row.y + 21., tw, 15.), F::Reg, 11., blue, Al::L); }
        }
        if !self.lan.is_empty() { self.g.text("Отметь свои звёздочкой — потряси файл, он ляжет в контейнер, оттуда отправишь", r(rt.x + 16., rt.bottom() - 58., rt.w - 32., 32.), F::Reg, 11., T3, Al::C); }
        self.g.text(&foot, r(rt.x + 12., rt.bottom() - 22., rt.w - 24., 16.), F::Reg, 11., T3, Al::C);
        if let Some((k, a)) = act {
            match a {
                9 => { let f = std::mem::take(&mut self.fr_send); self.acts.push(Act::Lan(crate::lan::Cmd::Send(k, f))); }
                on => {
                    let on = on == 1;
                    if let Some(d) = self.lan.iter_mut().find(|d| d.key == k) {
                        if on && !d.ok { self.toast(Toast::Info(icons::STAR, "Устройство ещё не проверено — отправь на него что-нибудь, и отметь снова".into()), 4.); return }
                        d.mine = on;
                        self.cfg.lan_mine.retain(|x| x.0 != k);
                        if on { self.cfg.lan_mine.push((k.clone(), d.alias.clone())); }
                    }
                    self.acts.push(Act::Lan(crate::lan::Cmd::Mine(k, on))); self.acts.push(Act::Save);
                }
            }
        }
    }
    /// A yes or no to the first question in the pill.
    fn ask_answer(&mut self, yes: bool) { self.ask_answer_idx(0, yes); }
    fn ask_answer_idx(&mut self, idx: usize, yes: bool) {
        if idx >= self.asks.len() { return }
        let a = self.asks.remove(idx);
        if a.kind == 2 { self.acts.push(Act::Lan(crate::lan::Cmd::Answer(a.key, yes))); self.busy = true; return }
        self.acts.push(Act::P2p(if a.kind == 0 { crate::p2p::Cmd::Answer(a.key, yes) } else { crate::p2p::Cmd::Take(a.fid, yes) }));
        self.busy = true;
    }
    fn askpill(&mut self, rc: R) {
        let Some(a) = self.asks.first() else { return };
        let (who, what, kind) = (a.who.clone(), a.what.clone(), a.kind);
        let cy = rc.cy();
        self.avatar(&who, rc.x + 22., cy, 13.);
        let ww = self.g.width(&who, F::Semi, 13.5);
        let tx = rc.x + 44.;
        let right = rc.right() - 92.;
        self.g.text(&who, r(tx, rc.y, ww.min(right - tx) + 4., rc.h), F::Semi, 13.5, T1, Al::L);
        let lead = if kind == 1 { format!("кидает {what}") } else { what };
        self.g.text(&lead, r(tx + ww + 8., rc.y, (right - tx - ww - 8.).max(0.), rc.h), F::Reg, 12.5, T2, Al::L);
        let (yx, nx) = (rc.right() - 62., rc.right() - 24.);
        let m = self.inp.m; let over = |x: f32| self.inp.inside && (m.0 - x).abs() < 16. && (m.1 - cy).abs() < 16.;
        self.g.orb(yx, cy, 14., rgb(0x34C759).a(if over(yx) { 0.42 } else { 0.24 }), KEY); self.g.icon(icons::CHECK, yx, cy, 15., rgb(0x34C759), 2.4, false);
        self.g.orb(nx, cy, 14., white(if over(nx) { 0.22 } else { 0.12 }), KEY); self.g.icon(icons::X, nx, cy, 14., T1, 2.2, false);
        if self.asks.len() > 1 { self.g.text(&format!("+{}", self.asks.len() - 1), r(rc.right() - 130., rc.y, 30., rc.h), F::Med, 11.5, T2, Al::R); }
    }
    /// A round avatar: the first letter on a colour of its own for each name.
    fn avatar(&mut self, name: &str, cx: f32, cy: f32, rad: f32) {
        let h = name.bytes().fold(7u32, |a, b| a.wrapping_mul(31).wrapping_add(b as u32));
        let cols = [0x64D2FF, 0xFF9F0A, 0x30D158, 0xBF5AF2, 0xFF375F, 0xFFD60A, 0x5E5CE6, 0x66D4CF];
        let c = rgb(cols[(h % 8) as usize]);
        self.g.orb(cx, cy, rad, c.a(0.85), KEY);
        let l: String = name.chars().next().map(|c| c.to_uppercase().collect()).unwrap_or_default();
        self.g.text(&l, r(cx - rad, cy - rad, rad * 2., rad * 2.), F::Semi, rad * 0.95, rgb(0x15161A), Al::C);
    }
    fn friendst(&mut self, b: R) {
        let blue = rgb(0x64D2FF);
        // me: name, invite code, a code from a friend
        let l = r(b.x, b.y, 372., b.h); self.tile(l);
        self.avatar(&self.me.clone(), l.x + 38., l.y + 38., 22.);
        if self.naming || self.focus == Focus::Name {
            self.g.text("Как тебя называть?", r(l.x + 72., l.y + 10., 280., 20.), F::Med, 12.5, T2, Al::L);
            self.input("nm", r(l.x + 72., l.y + 30., 220., 32.), Focus::Name, "Имя для друзей", None);
            let ok = r(l.x + 298., l.y + 30., 60., 32.); let h = self.hit(id("nmok", 0), ok);
            self.g.glass(ok, 16., blue.a(0.25 + 0.15 * h.h), KEY); self.g.text("Готово", ok, F::Med, 12.5, T1, Al::C);
            if h.click { self.name_done(); }
            if self.focus != Focus::Name && !self.naming { self.naming = false; }
        } else {
            let nm = r(l.x + 72., l.y + 14., 280., 26.); let h = self.hit(id("nmed", 0), nm);
            self.g.text(&self.me.clone(), nm, F::Semi, 17., T1, Al::L);
            let w = self.g.width(&self.me.clone(), F::Semi, 17.);
            self.g.icon(icons::PENCIL, nm.x + w + 14., nm.cy(), 13., T2.a(0.5 + 0.5 * h.h), 1.8, false);
            self.g.text("это имя видят друзья", r(l.x + 72., l.y + 40., 280., 18.), F::Reg, 12., T2, Al::L);
            if h.click { self.name_in = self.me.clone(); self.naming = true; self.focus = Focus::Name; }
        }
        let y = l.y + 82.;
        self.g.text("Пригласить друга", r(l.x + 18., y, 300., 20.), F::Semi, 13.5, T1, Al::L);
        self.g.text("Код живёт 10 минут — отправь его другу.", r(l.x + 18., y + 20., 340., 34.), F::Reg, 12., T2, Al::L);
        let bt = r(l.x + 18., y + 58., 150., 34.); let h = self.hit(id("inv", 0), bt);
        self.g.glass(bt, 17., blue.a(0.25 + 0.15 * h.h), KEY); self.g.icon(icons::USER_PLUS, bt.x + 22., bt.cy(), 15., T1, 1.8, false);
        self.g.text(if self.fr_code.is_some() { "Новый код" } else { "Создать код" }, r(bt.x + 38., bt.y, bt.w - 44., bt.h), F::Med, 13., T1, Al::L);
        if h.click { self.p2p_up(); self.acts.push(Act::P2p(crate::p2p::Cmd::Invite)); }
        if let Some(c) = self.fr_code.clone() {
            let cb = r(bt.right() + 10., bt.y, l.right() - bt.right() - 28., 34.); let h = self.hit(id("cpy", 0), cb);
            self.g.glass(cb, 17., white(0.10 + 0.06 * h.h), KEY); self.g.icon(icons::COPY, cb.x + 20., cb.cy(), 14., T1, 1.8, false);
            self.g.text("Скопировать ещё раз", r(cb.x + 34., cb.y, cb.w - 40., cb.h), F::Med, 12.5, T1, Al::L);
            if h.click { self.acts.push(Act::Copy(c.clone())); self.toast(Toast::Info(icons::COPY, "Код скопирован".into()), 2.); }
            let short: String = c.chars().take(46).collect();
            self.g.text(&format!("{short}…"), r(l.x + 18., y + 98., 340., 18.), F::Reg, 11., T3, Al::L);
        }
        let y = l.y + 228.;
        self.g.text("Есть код от друга?", r(l.x + 18., y, 300., 20.), F::Semi, 13.5, T1, Al::L);
        self.input("code", r(l.x + 18., y + 28., 250., 34.), Focus::Code, "Вставь код CAPSULE-…", None);
        let ad = r(l.x + 276., y + 28., 78., 34.); let h = self.hit(id("join", 0), ad);
        self.g.glass(ad, 17., blue.a(0.25 + 0.15 * h.h), KEY); self.g.text("Добавить", ad, F::Med, 12.5, T1, Al::C);
        if h.click { self.code_go(); }
        self.g.text("Ctrl + V — вставить. Друг увидит запрос и примет его.", r(l.x + 18., y + 68., 340., 18.), F::Reg, 11.5, T3, Al::L);
        // friends
        let rt = r(b.x + 384., b.y, 340., b.h); self.tile(rt);
        let n = self.friends.len();
        // two lists in one place: friends anywhere, devices on this Wi-Fi
        let f_lbl = if !self.asks.is_empty() { format!("Друзья ({})", self.asks.len()) } else { "Друзья".into() };
        for (k, t) in [f_lbl.as_str(), "Рядом"].iter().enumerate() {
            let w = self.g.width(t, F::Semi, 13.5) + 26.;
            let px = r(rt.x + 10. + k as f32 * if !self.asks.is_empty() { 112. } else { 92. }, rt.y + 10., w, 28.); let h = self.hit(id("frm", k), px);
            let on = self.fr_mode as usize == k;
            self.pop(px, 14., 0.11, if on { 1. } else { h.h * 0.5 });
            self.g.text(t, px, F::Semi, 13.5, if on { T1 } else { T2 }, Al::C);
            if h.click && !on { self.fr_mode = k as u8; self.fr_msg = None; if k == 1 { self.acts.push(Act::Lan(crate::lan::Cmd::Scan)); } }
        }
        if self.fr_mode == 0 && n > 0 { self.g.text(&format!("{n}"), r(rt.right() - 60., rt.y + 12., 42., 24.), F::Med, 13., T2, Al::R); }
        if self.fr_mode == 1 {
            let rb = r(rt.right() - 40., rt.y + 10., 28., 28.); let h = self.hit(id("lanre", 0), rb);
            self.g.orb(rb.cx(), rb.cy(), 13., white(0.04 + 0.1 * h.h), KEY); self.g.icon(icons::ROTATE_CCW, rb.cx(), rb.cy(), 13., T2, 1.8, false);
            if h.click { self.acts.push(Act::Lan(crate::lan::Cmd::Scan)); }
        }
        let mut y0 = rt.y + 46.;
        if !self.fr_send.is_empty() {
            let f0 = std::path::Path::new(&self.fr_send[0]).file_name().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
            let t = if self.fr_send.len() > 1 { format!("Кому отправить {f0} и ещё {}?", self.fr_send.len() - 1) } else { format!("Кому отправить {f0}?") };
            self.g.text(&t, r(rt.x + 18., y0 - 2., rt.w - 64., 24.), F::Semi, 13., blue, Al::L);
            let xb = r(rt.right() - 40., y0 - 4., 28., 28.); let h = self.hit(id("frx", 0), xb);
            self.g.orb(xb.cx(), xb.cy(), 13., white(0.10 + 0.1 * h.h), KEY); self.g.icon(icons::X, xb.cx(), xb.cy(), 13., T1, 2., false);
            if h.click { self.fr_send.clear(); }
            y0 += 30.;
        }
        if self.fr_mode == 1 { self.nearby(rt, y0); return }
        if !self.asks.is_empty() {
            let mut ans: Option<(usize, bool)> = None;
            let asks_snap = self.asks.clone();
            for (ai, a) in asks_snap.into_iter().enumerate() {
                if y0 + 44. > rt.bottom() - 36. { break }
                let row = r(rt.x + 8., y0, rt.w - 16., 42.); y0 += 46.;
                self.g.rrect(row, 14., rgb(0x34C759).a(0.10));
                self.avatar(&a.who, row.x + 22., row.cy(), 13.);
                let sub = if a.kind == 1 { format!("кидает {}", a.what) } else { a.what.clone() };
                self.g.text(&a.who, r(row.x + 42., row.y + 4., row.w - 118., 17.), F::Semi, 12.5, T1, Al::L);
                self.g.text(&sub, r(row.x + 42., row.y + 21., row.w - 118., 16.), F::Reg, 11., T2, Al::L);
                let yb = r(row.right() - 68., row.cy() - 13., 26., 26.);
                let nb = r(row.right() - 36., row.cy() - 13., 26., 26.);
                let hy = self.hit(id("asky", ai), yb);
                let hn = self.hit(id("askn", ai), nb);
                self.g.orb(yb.cx(), yb.cy(), 12.5, rgb(0x34C759).a(0.24 + 0.18 * hy.h), KEY);
                self.g.icon(icons::CHECK, yb.cx(), yb.cy(), 13., rgb(0x34C759), 2.3, false);
                self.g.orb(nb.cx(), nb.cy(), 12.5, white(0.10 + 0.10 * hn.h), KEY);
                self.g.icon(icons::X, nb.cx(), nb.cy(), 12., T1, 2.1, false);
                if hy.click { ans = Some((ai, true)); }
                else if hn.click { ans = Some((ai, false)); }
            }
            if let Some((ai, yes)) = ans { self.ask_answer_idx(ai, yes); }
        }
        if n == 0 && self.asks.is_empty() {
            self.g.icon(icons::USERS, rt.cx(), y0 + 90., 34., T3, 1.6, false);
            self.g.text("Пока никого", r(rt.x, y0 + 120., rt.w, 22.), F::Med, 14., T2, Al::C);
            self.g.text("Создай код слева и отправь его другу.\nКогда он его вставит — примешь запрос.", r(rt.x + 20., y0 + 146., rt.w - 40., 40.), F::Reg, 12., T3, Al::C);
        }
        let drop_over = self.dropping;
        let kinds = [icons::HAND, icons::HEART, icons::FLAME, icons::THUMBS_UP];
        let mut act: Option<(usize, u8)> = None;
        if self.focus != Focus::Msg && self.msg_in.is_empty() { self.fr_msg = None; }
        if self.fr_msg.as_ref().map(|m| !self.friends.iter().any(|f| &f.0 == m)).unwrap_or(false) { self.fr_msg = None; }
        self.fr_rows.clear();
        let mut y = y0;
        let mut shown = 0;
        for (i, (fid, name)) in self.friends.clone().into_iter().enumerate() {
            let chat = self.fr_msg.as_deref() == Some(fid.as_str());
            // the open chat: the last lines that fit, newest at the bottom, then the field to type in
            let lines: Vec<Line> = if chat { self.chat.get(&fid).cloned().unwrap_or_default() } else { vec![] };
            let tw = rt.w - 16. - 40.;
            let mut lh = vec![]; let mut tot = 0.;
            for l in lines.iter().rev() { let h = self.g.text_h(&l.text, F::Reg, 12.5, tw - 26.).max(16.) + 10.; if tot + h > 150. { break } tot += h; lh.push((l.clone(), h)); }
            lh.reverse();
            let rh = if chat { 40. + tot + 44. } else { 40. };
            if y + rh > rt.bottom() - 30. { break }
            shown += 1;
            let row = r(rt.x + 8., y, rt.w - 16., rh);
            let top = r(row.x, row.y, row.w, 40.);
            self.fr_rows.push((fid.clone(), row));
            let h = self.hit(id("fr", i), top);
            let hot = h.over && (drop_over || !self.fr_send.is_empty());
            self.g.rrect(row, 14., if hot { blue.a(0.22) } else if chat { white(0.06) } else { white(0.05 * h.h) });
            self.avatar(&name, row.x + 22., top.cy(), 14.);
            y += rh + 4.;
            if !self.fr_send.is_empty() { self.g.text(&name, r(row.x + 44., row.y, 200., 40.), F::Med, 13.5, T1, Al::L); if h.click { act = Some((i, 9)); } continue }
            if chat {
                self.g.text(&name, r(row.x + 44., row.y, row.w - 90., 40.), F::Med, 13.5, T1, Al::L);
                let xb = r(row.right() - 36., top.cy() - 14., 28., 28.); let hx = self.hit(id("chx", i), xb);
                self.g.orb(xb.cx(), xb.cy(), 13., white(0.06 + 0.1 * hx.h), KEY); self.g.icon(icons::X, xb.cx(), xb.cy(), 12., T1, 2., false);
                if hx.click { self.fr_msg = None; self.msg_in.clear(); self.focus = Focus::Search; }
                let mut ly = row.y + 40.;
                if lh.is_empty() { }
                for (l, h) in &lh {
                    // mine on the right in blue, theirs on the left
                    let bw = (self.g.width(&l.text, F::Reg, 12.5) + 22.).min(tw);
                    let bx = if l.mine { row.right() - 12. - bw } else { row.x + 12. };
                    let b = r(bx, ly + 2., bw, h - 6.);
                    self.g.glass(b, 11., if l.mine { blue.a(if l.ok { 0.30 } else { 0.16 }) } else { white(0.10) }, KEY);
                    self.g.text2(&l.text, r(b.x + 11., b.y + 2., b.w - 18., b.h), F::Reg, 12.5, T1, Al::L, true);
                    ly += h;
                }
                let inp = r(row.x + 8., row.bottom() - 40., row.w - 56., 34.);
                self.input("msg", inp, Focus::Msg, &format!("Сообщение для {name}"), None);
                let sb = r(row.right() - 42., row.bottom() - 40., 34., 34.); let hs = self.hit(id("snd", i), sb);
                let can = !self.msg_in.trim().is_empty();
                self.g.orb(sb.cx(), sb.cy(), 17., if can { blue.a(0.35 + 0.2 * hs.h) } else { white(0.08) }, KEY);
                self.g.icon(icons::SEND, sb.cx() - 1., sb.cy() + 1., 15., if can { T1 } else { T3 }, 1.9, false);
                if hs.click { self.msg_send(); self.focus = Focus::Msg; }
                continue
            }
            self.g.text(&name, r(row.x + 44., row.y, row.w - 44. - 206., 40.), F::Med, 13.5, T1, Al::L);
            if self.fr_rm.as_deref() == Some(fid.as_str()) {
                // removing asks once more, right in the row
                let yb = r(row.right() - 168., top.cy() - 14., 92., 28.); let hy = self.hit(id("rmy", i), yb);
                self.g.glass(yb, 14., rgb(0xFF453A).a(0.25 + 0.2 * hy.h), KEY); self.g.text("Удалить", yb, F::Med, 12., rgb(0xFF6961), Al::C);
                let nb = r(row.right() - 70., top.cy() - 14., 62., 28.); let hn = self.hit(id("rmn", i), nb);
                self.g.glass(nb, 14., white(0.08 + 0.08 * hn.h), KEY); self.g.text("Нет", nb, F::Med, 12., T1, Al::C);
                if hy.click { act = Some((i, 8)); self.fr_rm = None; } if hn.click { self.fr_rm = None; }
                continue
            }
            // write a message, then the four quick reactions, then remove
            let mb = r(row.right() - 202., top.cy() - 14., 28., 28.); let hm = self.hit(id("msgb", i), mb);
            let unread = self.chat.get(&fid).and_then(|v| v.last()).map(|l| !l.mine).unwrap_or(false);
            self.g.orb(mb.cx(), mb.cy(), 14., blue.a(0.14 + 0.2 * hm.h), KEY); self.g.icon(icons::MESSAGE_CIRCLE, mb.cx(), mb.cy(), 14., if unread { blue } else { T1.a(0.7 + 0.3 * hm.h) }, 1.8, false);
            if hm.click || (h.click && h.over && self.inp.m.0 < mb.x) { self.chat_open(fid.clone()); }
            for (k, ic) in kinds.iter().enumerate() {
                let c = r(row.right() - 168. + k as f32 * 34., top.cy() - 14., 28., 28.); let hk = self.hit(id("pk", i * 8 + k), c);
                self.g.orb(c.cx(), c.cy(), 14., white(0.06 + 0.12 * hk.h), KEY); self.g.icon(*ic, c.cx(), c.cy(), 14., T1.a(0.6 + 0.4 * hk.h), 1.8, false);
                if hk.click { act = Some((i, k as u8)); }
            }
            let d = r(row.right() - 30., top.cy() - 14., 28., 28.); let hd = self.hit(id("frd", i), d);
            self.g.icon(icons::TRASH_2, d.cx(), d.cy(), 13., if hd.h > 0.5 { rgb(0xFF453A) } else { T3 }, 1.8, false);
            if hd.click { self.fr_rm = Some(fid.clone()); }
        }
        if n > shown { self.g.text(&format!("и ещё {}", n - shown), r(rt.x + 12., rt.bottom() - 26., rt.w - 24., 18.), F::Reg, 11.5, T3, Al::C); }
        else if n > 0 { self.g.text(if self.fr_send.is_empty() { "Перетащи файл на друга — он отправится ему" } else { "Нажми на друга" }, r(rt.x + 12., rt.bottom() - 26., rt.w - 24., 18.), F::Reg, 11., T3, Al::C); }
        if let Some((i, k)) = act {
            let fid = self.friends[i].0.clone();
            match k {
                9 => { let f = std::mem::take(&mut self.fr_send); self.p2p_send(fid, f); }
                8 => self.acts.push(Act::P2p(crate::p2p::Cmd::Remove(fid))),
                k => self.acts.push(Act::P2p(crate::p2p::Cmd::Poke(fid, k))),
            }
        }
    }
    /// A file on its way to or from a friend or a device nearby: its name and a ring that fills.
    fn jobpill(&mut self, rc: R) {
        let cy = rc.cy(); let blue = rgb(0x64D2FF);
        let expanded = self.job_info && !self.jobs.is_empty();
        let th = r(rc.x + 8., rc.y + if expanded { 12. } else { 6. }, if expanded { 44. } else { rc.h - 12. }, if expanded { 44. } else { rc.h - 12. });
        let Some(j) = self.jobs.first() else { return };
        let (title, p, st, more, kind_lbl) = (j.title.clone(), j.p, j.st, self.jobs.len() - 1, if j.src == 1 { "Друзья (P2P)" } else { "Локальная сеть" });
        self.g.rrect(th, th.h / 2., white(0.10)); self.g.icon(if j.src == 1 { icons::SEND } else { icons::ARROW_DOWN }, th.cx(), th.cy(), 14., T2, 1.8, false);
        let x = th.right() + 10.;
        let right = rc.right() - 44. - if more > 0 { 26. } else { 0. };
        if expanded {
            let pct = (p.clamp(0., 1.) * 100.).round() as i32;
            let stage = if st == 0 { "Подготовка…" } else { "Передача…" };
            self.g.text(&title, r(x, rc.y + 11., right - x, 20.), F::Semi, 13., T1, Al::L);
            self.g.text(&format!("{kind_lbl} · {stage} {pct}%"), r(x, rc.y + 32., right - x, 17.), F::Reg, 11.5, T2, Al::L);
            let pb = r(x, rc.bottom() - 11., (right - x).max(10.), 3.);
            self.g.rrect(pb, 1.5, white(0.14));
            self.g.rrect(r(pb.x, pb.y, pb.w * p.clamp(0.02, 1.), 3.), 1.5, blue);
        } else {
            self.g.text(&title, r(x, rc.y, right - x, rc.h), F::Med, 13., T1, Al::L);
        }
        if more > 0 { self.g.text(&format!("+{more}"), r(right + 2., rc.y, 24., rc.h), F::Semi, 12., T2, Al::C); }
        let (rx, hover) = (rc.right() - 22., self.inp.inside && self.inp.m.0 > rc.right() - 44. && !self.jobs.is_empty());
        if hover { self.g.circle(rx, cy, 12., white(0.14)); self.g.icon(icons::X, rx, cy, 13., T1, 2., false); }
        else if st == 2 { let a = 0.45 + 0.4 * (self.t * 4.).sin().abs(); self.g.ring(rx, cy, 9., 2.6, 1., blue.a(a), white(0.14)); self.busy = true; }
        else { let v = self.ease(id("dlp", 0), p, 6.); self.g.ring(rx, cy, 9., 2.6, v.max(0.02), blue, white(0.14)); }
    }
    pub fn timer_end_clear(&mut self) { self.timer_end = None; }
    pub fn demo_friends(&mut self, code: bool) {
        self.me = "Хасан".into(); self.naming = false;
        self.friends = vec![("a".into(), "Ваня".into()), ("b".into(), "Мама".into()), ("c".into(), "Amélie".into())];
        self.fr_code = if code { Some("CAPSULE-AGVRUN-SLLINV-5WPFUK-JYRCMW-IS63EN-EFV43R-HNLZZC-OGLRZI-IUE5TY".into()) } else { None };
    }
    pub fn demo_ask(&mut self, kind: u8) { self.asks.clear(); self.asks.push(Ask { kind, key: "a".into(), fid: 1, who: "Ваня".into(), what: if kind == 0 { "хочет в друзья".into() } else { "clip.mp4 · 14 МБ".into() } }); }
    /// Self-check of text editing: a scripted run of keys, and what the field holds after each step.
    pub fn demo_edit(&mut self) -> Vec<String> {
        let mut log = vec![];
        self.set_open(true); self.go(Tab::Friends); self.focus = Focus::Code; self.code_in.clear(); self.ed = Ed::default();
        let mut step = |a: &mut App, name: &str, keys: &[u16], chars: &str| {
            a.inp.keys.extend_from_slice(keys); a.inp.chars.extend(chars.chars()); a.keyboard();
            let (x, y) = a.ed_sel();
            log.push(format!("{name}: [{}] caret {} sel {x}..{y}", a.code_in, a.ed.caret));
        };
        step(self, "type", &[], "Привет мир");
        step(self, "ctrl+left, type", &[0x25 | 0x200], "добрый ");
        step(self, "home, type", &[0x24], "Ну, ");
        step(self, "right x2, delete", &[0x27, 0x27, 0x2E], "");
        step(self, "end, backspace x2", &[0x23], "\u{8}\u{8}");
        step(self, "ctrl+backspace", &[], "\u{7f}");
        step(self, "ctrl+z", &[], "\u{1a}");
        step(self, "shift+ctrl+left", &[0x25 | 0x300], "");
        step(self, "type over selection", &[], "МИР");
        step(self, "ctrl+a, type", &[], "\u{1}Ок");
        self.code_in = "Привет добрый мир".into(); self.ed = Ed::default();
        step(self, "fresh, shift+ctrl+left", &[0x25 | 0x300], "");
        let s = self.code_in.clone();
        let w7 = self.g.width("Привет ", F::Reg, 13.);
        log.push(format!("hit at width('Привет ')={w7:.1}: {} (want 7)", ci(&s, self.g.hit_pos(&s, F::Reg, 13., 0., false, w7 + 1., 0.))));
        log.push(format!("caret x at 7: {:.1}", self.g.pos_xy(&s, F::Reg, 13., 0., false, u16i(&s, 7)).0));
        log
    }
    /// A chat open with Ваня, a few lines back and forth, a reply half typed.
    pub fn demo_chat(&mut self) {
        self.chat.clear();
        for (m, t) in [(false, "Привет! Ты сегодня будешь?"), (true, "Да, часов в 7"), (false, "Отлично, захвати зарядку пожалуйста, моя сломалась 🙏"), (true, "Ок")] { self.chat_add("a", Line { mine: m, text: t.into(), ok: true }); }
        if let Some(l) = self.chat.get_mut("a").and_then(|v| v.last_mut()) { l.ok = false; }
        self.chat_add("b", Line { mine: false, text: "Позвони мне".into(), ok: true });
        self.fr_msg = Some("a".into()); self.focus = Focus::Msg; self.msg_in = "Конечно, возьму обе".into(); self.ed = Ed::default(); self.ed_sync();
        self.ed.caret = 9; self.ed.anchor = 17;
    }
    /// Nearby devices: my phone and Mac, a stranger's laptop; one asking to send.
    pub fn demo_lan(&mut self, ask: bool) {
        use crate::lan::Dev;
        self.lan = vec![
            Dev { key: "A".into(), alias: "Pixel 8 Хасана".into(), model: "Google".into(), phone: true, ok: true, mine: true, online: true, capsule: false },
            Dev { key: "B".into(), alias: "MacBook Air".into(), model: "macOS".into(), phone: false, ok: true, mine: true, online: false, capsule: true },
            Dev { key: "C".into(), alias: "Juicy Mango".into(), model: "Samsung".into(), phone: true, ok: true, mine: false, online: true, capsule: false },
            Dev { key: "D".into(), alias: "DESKTOP-7Q2 · ПК".into(), model: "Windows".into(), phone: false, ok: false, mine: false, online: true, capsule: true },
        ];
        self.lan_alias = "Хасан · ПК".into(); self.fr_mode = 1;
        self.asks.clear();
        if ask { self.asks.push(Ask { kind: 2, key: "x".into(), fid: 0, who: "Juicy Mango".into(), what: "кидает 3 файла · 12 МБ".into() }); }
    }
    pub fn fr_mode_reset(&mut self) { self.fr_mode = 0; }
    pub fn demo_tr_sel(&mut self) { self.ed_sync(); self.ed.anchor = 9; self.ed.caret = 33; }
    pub fn demo_naming(&mut self) { self.friends.clear(); self.naming = true; self.name_in = "Admin".into(); self.focus = Focus::Name; }
    /// A few words on what the island can do, the first time it starts.
    pub fn tour_start(&mut self) { self.tour = Some(0); self.toast(Toast::Tip(0), 6.5); }
    fn tour_next(&mut self) {
        let Some(i) = self.tour else { return };
        if (i as usize) + 1 < TIPS.len() { self.tour = Some(i + 1); self.toast(Toast::Tip(i + 1), 6.5); } else { self.tour = None; self.toast = None; self.busy = true; }
    }
    fn set_city(&mut self) {
        self.cfg.city = self.city_in.trim().to_string(); self.focus = Focus::Search; self.weather = Weather::default();
        if !self.cfg.city.is_empty() { self.weather.err = "Загружаю…".into(); }
        if let Some(s) = &self.l.sys { let _ = s.send(sys::Cmd::City(self.cfg.city.clone())); }
        self.acts.push(Act::Save);
    }
    fn launch(&mut self, i: Item) { *self.cfg.uses.entry(i.path.clone()).or_insert(0) += 1; self.acts.push(Act::Launch(i)); if !self.keep { self.set_open(false); } }

    // ---------- drawing helpers ----------
    fn ease(&mut self, k: u64, to: f32, sp: f32) -> f32 {
        let f = self.frame; let dt = self.dt;
        let e = self.anim.entry(k).or_insert((to, to, f));
        if e.2 + 2 < f { e.0 = to; }
        e.1 = to; e.2 = f; e.0 += (to - e.0) * (1. - (-dt * sp).exp());
        if (e.0 - to).abs() > 0.004 { self.busy = true; } else { e.0 = to; }
        e.0
    }
    fn hit(&mut self, k: u64, a: R) -> Hit {
        let over = self.live && self.inp.inside && a.has(self.inp.m) && self.clip.map(|c| c.has(self.inp.m)).unwrap_or(true);
        if over && self.inp.press { self.active = k; self.dragged = false; }
        let own = self.active == k;
        if over { self.cursor = 1; }
        let click = over && own && self.inp.release && !self.dragged;
        let held = own && self.inp.down;
        let h = self.ease(k, if over || held { 1. } else { 0. }, 16.);
        let p = self.ease(k ^ 0x55aa, if held && over { 1. } else { 0. }, 26.);
        Hit { over, h, p, click, held }
    }
    /// A pane that is there only as far as `k`: hovered rows, picked things.
    fn pop(&mut self, a: R, rad: f32, c: f32, k: f32) { if k > 0.01 { let o = self.g.op; self.g.op = o * k.min(1.); self.g.glass(a, rad, white(c), KEY); self.g.op = o; } }
    /// A card: its own piece of glass, a little thicker than the panel.
    fn tile(&self, a: R) { self.g.glass(a, 22., white(0.062), CARD); }
    fn rbtn(&mut self, n: &str, i: usize, ic: Icon, cx: f32, cy: f32, rad: f32, sz: f32, c: Col) -> bool {
        let h = self.hit(id(n, i), r(cx - rad, cy - rad, rad * 2., rad * 2.));
        if h.h > 0.01 { let q = rad * (1. - 0.06 * h.p); let o = self.g.op; self.g.op = o * h.h; self.g.glass(r(cx - q, cy - q, q * 2., q * 2.), q, white(0.13), KEY); self.g.op = o; }
        self.g.icon(ic, cx, cy, sz * (1. - 0.1 * h.p), c, 1.7, false);
        h.click
    }
    fn mbtn(&mut self, n: &str, ic: Icon, cx: f32, cy: f32, rad: f32, sz: f32, on: bool) -> bool {
        let h = self.hit(id(n, 0), r(cx - rad, cy - rad, rad * 2., rad * 2.));
        if h.h > 0.01 { let q = rad * (1. - 0.07 * h.p); let o = self.g.op; self.g.op = o * h.h; self.g.glass(r(cx - q, cy - q, q * 2., q * 2.), q, white(0.11), KEY); self.g.op = o; }
        let s = sz * (1. + 0.06 * h.h - 0.16 * h.p);
        if std::ptr::eq(ic, icons::PAUSE) {
            let (bw, bh) = (s * 0.23, s * 0.68);
            for k in [-1., 1.] { self.g.rrect(r(cx + k * s * 0.19 - bw / 2., cy - bh / 2., bw, bh), bw * 0.4, T1); }
        } else { self.g.icon(ic, cx, cy, s, T1.a(if on { 1. } else { 0.35 }), s * 0.085, true); }
        h.click && on
    }
    fn slider(&mut self, n: &str, a: R, v: f32, c: Col) -> (Option<f32>, bool) {
        let h = self.hit(id(n, 0), r(a.x - 4., a.y - 8., a.w + 8., a.h + 16.));
        // pulled past an end it stretches like rubber and gets thinner
        let pull = if h.held { let m = self.inp.m.0; let o = (m - a.right()).max(0.) - (a.x - m).max(0.); o.signum() * 9. * (1. - (-o.abs() / 70.).exp()) } else { 0. };
        let pull = self.ease(id(n, 2), pull, if h.held { 22. } else { 13. });
        let hh = (a.h + 3. * h.h) * (1. - pull.abs() * 0.022); let y = a.cy() - hh / 2.;
        let a = r(a.x + pull.min(0.), a.y, a.w + pull.abs(), a.h);
        self.g.rrect(r(a.x, y, a.w, hh), hh / 2., white(0.16));
        let v = if h.held { ((self.inp.m.0 - a.x) / a.w).clamp(0., 1.) } else { v.clamp(0., 1.) };
        if v > 0.002 { self.g.rrect(r(a.x, y, (a.w * v).max(hh), hh), hh / 2., c); }
        if self.g.layered && h.h > 0.02 {
            let (kw, kh) = (24. + 5. * h.p, 17. + 1.5 * h.p); let x = (a.x + a.w * v).clamp(a.x + kw * 0.35, a.right() - kw * 0.35);
            let o = self.g.op; self.g.op = o * h.h; self.g.drop(r(x - kw / 2., a.cy() - kh / 2., kw, kh), kh / 2., white(0.10), Cut { bevel: 8., bend: 9., ..DROP }); self.g.op = o;
        }
        (h.held.then_some(v), self.active == id(n, 0) && self.inp.release)
    }
    fn toggle(&mut self, n: &str, x: f32, y: f32, on: bool) -> bool {
        let a = r(x, y, 46., 28.);
        let h = self.hit(id(n, 0), a);
        let t = self.ease(id(n, 1), if on { 1. } else { 0. }, 18.);
        self.g.glass(a, 14., mixc(white(0.13), rgb(0x34C759).a(0.92), t), Cut { up: -1., rim: 0.7, ..WELL });
        let w = 24. + 4. * h.p;
        self.g.glass(r(mix(x + 2., x + 44. - w, t), y + 2., w, 24.), 12., white(0.97), Cut { shadow: 0.34, bevel: 7., bend: 6., rim: 0.6, ..KEY });
        h.click
    }
    fn input(&mut self, n: &str, a: R, f: Focus, hint: &str, ic: Option<Icon>) {
        let k = id(n, 0);
        let h = self.hit(k, a);
        if h.over { self.cursor = 2; }
        if (h.over && self.inp.press) || h.click { self.focus = f; }
        let on = self.focus == f;
        if on { self.ed_sync(); }
        // a field is carved into the glass
        if self.g.layered { self.g.glass(a, a.h / 2., rgb(0x05060A).a(0.22 - 0.05 * h.h - if on && f != Focus::Search { 0.05 } else { 0. }), WELL); }
        else { self.g.rrect(a, a.h / 2., white(0.09 + 0.04 * h.h + if on && f != Focus::Search { 0.05 } else { 0. })); }
        let mut x = a.x + 14.;
        if let Some(i) = ic { self.g.icon(i, a.x + 18., a.cy(), 15., T2, 1.8, false); x += 18.; }
        let s = self.fstr(f).to_string();
        let w = a.right() - x - 12.;
        let at = |g: &mut Gfx, c: usize| g.pos_xy(&s, F::Reg, 13., 0., false, u16i(&s, c)).0;
        // the text slides so the caret is always in view
        let cx = if on { at(&mut self.g, self.ed.caret) } else { 0. };
        let dx = (cx - w + 2.).max(0.);
        // a press puts the caret under the mouse, dragging selects, a double press takes the word
        if on && h.over && self.inp.press { let p = ci(&s, self.g.hit_pos(&s, F::Reg, 13., 0., false, self.inp.m.0 - (x - dx), 0.)); self.ed_press(p); }
        else if on && self.inp.down && self.active == k && !self.ed.word { let p = ci(&s, self.g.hit_pos(&s, F::Reg, 13., 0., false, self.inp.m.0 - (x - dx), 0.)); if p != self.ed.caret { self.ed.caret = p; self.busy = true; } }
        if s.is_empty() { self.g.text(hint, r(x, a.y, w, a.h), F::Reg, 13., T3, Al::L); }
        let tw = self.g.width(&s, F::Reg, 13.);
        self.g.clip(r(x - 1., a.y, w + 2., a.h));
        if on && self.ed.caret != self.ed.anchor {
            let (sa, sb) = self.ed_sel(); let (xa, xb) = (at(&mut self.g, sa), at(&mut self.g, sb));
            self.g.rrect(r(x - dx + xa, a.cy() - 9., xb - xa, 18.), 3., rgb(0x64D2FF).a(0.38));
        }
        if !s.is_empty() { self.g.text(&s, r(x - dx, a.y, tw + 20., a.h), F::Reg, 13., T1, Al::L); }
        let cx = if on { at(&mut self.g, self.ed.caret) } else { 0. };
        if on && (f != Focus::Search || !s.is_empty()) { self.g.rrect(r(x - dx + cx, a.cy() - 8., 1.5, 16.), 0.7, white(0.9)); }
        self.g.unclip();
    }
    fn art(&mut self, a: R, rad: f32) {
        if let Some(b) = self.art.clone() { self.g.image(&b, a, rad, true, 1.); self.g.rline(a, rad, white(0.10), 1.); }
        else { self.g.rrect(a, rad, white(0.12)); self.g.icon(icons::MUSIC, a.cx(), a.cy(), a.w * 0.46, T2, (a.w * 0.035).clamp(1.5, 3.), false); }
    }
    fn eq(&mut self, cx: f32, cy: f32, h: f32, n: usize) {
        let c = Col(self.acc_v[0], self.acc_v[1], self.acc_v[2], 1.);
        for i in 0..n { let bh = (3. + (h - 3.) * self.bars[i]).max(3.); self.g.rrect(r(cx + (i as f32 - (n as f32 - 1.) / 2.) * 4.6 - 1.4, cy - bh / 2., 2.8, bh), 1.4, c); }
    }

    // ---------- frame ----------
    pub fn frame(&mut self, dt: f32) -> windows::core::Result<()> {
        self.frame += 1; self.busy = false; self.soon = None;
        self.dt = dt.clamp(0.0005, 0.034); let dt = self.dt; self.t += dt;
        self.cursor = 0;
        if self.frame % 512 == 0 { let f = self.frame; self.anim.retain(|_, v| v.2 + 512 > f); }
        self.keyboard();
        // the first-start tips go on by themselves
        if self.tour.is_some() && !self.open && !self.toast.as_ref().map(|t| t.1 > Instant::now()).unwrap_or(false) { self.tour_next(); }
        if self.inp.down && !self.dragged && self.active != 0 { let (a, b) = (self.inp.m, self.inp.press_at); if (a.0 - b.0).abs() + (a.1 - b.1).abs() > 9. { /* decided by the item itself */ } }
        // targets
        let (tw, th) = self.target();
        if !self.open {
            if (tw, th) != (self.w.t, self.h.t) { let g = tw > self.w.t; self.w.set(tw, if g { 0.32 } else { 0.28 }, if g { 0.88 } else { 0.94 }); self.h.set(th, if g { 0.36 } else { 0.30 }, if g { 0.86 } else { 0.94 }); }
        } else { self.w.t = tw; self.h.t = th; }
        let ty = if self.tucked() { -th - 30. } else { TOP };
        if ty != self.y.t { self.y.set(ty, if ty == TOP { 0.36 } else { 0.30 }, if ty == TOP { 0.66 } else { 1. }); }
        self.pk.t = if self.peek && self.media_c() && !self.open && !self.toast_on() { 1. } else { 0. };
        self.tst.t = if self.toast_on() && !self.dropping { 1. } else { 0. };
        self.drop_t.t = if self.dropping && !self.open { 1. } else { 0. };
        self.bub.t = if self.timer_end.is_some() && !self.open && !self.toast_on() && self.pk.t < 0.5 && !self.dropping { 1. } else { 0. };
        let mut b = false;
        for (s, e) in [(&mut self.w, 0.05), (&mut self.h, 0.05), (&mut self.y, 0.05), (&mut self.ot, 0.002), (&mut self.tt, 0.002), (&mut self.pk, 0.002), (&mut self.bub, 0.002), (&mut self.tst, 0.002), (&mut self.drop_t, 0.002), (&mut self.tabs.0, 0.05), (&mut self.tabs.1, 0.05)] { b |= s.step(dt, e); }
        self.busy |= b;
        for i in 0..3 { self.acc_v[i] += (self.acc[i] - self.acc_v[i]) * (1. - (-dt * 5.).exp()); }
        // equaliser follows the real loudness
        let pl = if self.media.on && self.media.playing { self.peak.powf(0.6) } else { 0. };
        for i in 0..5 { let f = [3.1, 4.7, 2.6, 4.1, 3.5][i]; let k = 0.12 + 0.88 * (0.5 + 0.32 * (self.t * f + i as f32 * 2.1).sin() + 0.18 * (self.t * f * 2.7 + i as f32).sin()); let to = (pl * k * 1.15).min(1.); let v = self.bars[i]; self.bars[i] = v + (to - v) * (1. - (-dt * if to > v { 30. } else { 20. }).exp()); }
        if self.scroll.0 != self.scroll.1 { self.scroll.0 += (self.scroll.1 - self.scroll.0) * (1. - (-dt * 18.).exp()); if (self.scroll.0 - self.scroll.1).abs() < 0.3 { self.scroll.0 = self.scroll.1 } else { self.busy = true } }

        let rc0 = self.rect(); let s = self.g.s; let o = self.ot.v.clamp(0., 1.);
        // ---- motion: the glass keeps its volume like a drop, the inside follows on its own spring ----
        if self.timer_end.is_none() && self.toast_last == Toast::TimerDone && !self.toast_on() { self.mo.pulse = 0.; }
        if self.mo.step(dt, self.h.d) { self.busy = true; }
        // stretched along the way it moves, thinner across; and the pose on top (crouch, gulp, hop)
        let st = ((self.y.d + self.h.d) / 5200. - self.w.d / 9000.).clamp(-0.04, 0.05) * (1. - o * 0.5) + self.mo.sq;
        let (sy, sx) = (1. + st, 1. / (1. + st).max(0.5));
        let sx = 1. + (sx - 1.) * 0.7;
        // a hovered pill leans a little toward the pointer; an error shivers it sideways
        let lean_to = if self.inp.inside && !self.open { ((self.inp.m.0 - rc0.cx()) / (rc0.w / 2.).max(1.)).clamp(-1., 1.) * 2. } else { 0. };
        self.mo.lean += (lean_to - self.mo.lean) * (1. - (-dt * 10.).exp()); if (self.mo.lean - lean_to).abs() > 0.05 { self.busy = true; }
        let dx = self.mo.lean + self.mo.shiver() + self.mo.jx;
        let hh = rc0.h * sy; let ww = rc0.w * sx;
        let rc = r(rc0.cx() - ww / 2. + dx, rc0.y + self.mo.jy.min(0.) * 0.6 + (rc0.h - hh) * 0.15, ww, hh);
        let rad = (rc.h / 2.).min(mix(22., 38., o)).min(rc.w / 2.);
        let bt = self.bub.v; let br = 18. * bt.clamp(0., 1.2);
        let bx = mix(rc.right() - 20., rc.right() + 8. + 18., bt);
        let acc = if self.media.on && self.art.is_some() { (if self.media.playing { 0.26 } else { 0.12 }) * if self.open && self.tab != Tab::Home { 0.35 } else { 1. } } else { 0. };
        let acc = self.ease(id("acc", 0), acc, 6.);
        let light = self.ease(id("light", 0), if self.inp.inside { 1. } else { 0. }, 9.);
        let m = 46.;
        let has = self.g.backdrop.is_some() && !self.cfg.visible;
        // density: 0 is almost clear glass, 1 is nearly solid
        let dn = self.cfg.tint.clamp(0., 1.);
        let two = |a: f32, b: f32, c: f32| if dn < 0.5 { mix(a, b, dn * 2.) } else { mix(b, c, dn * 2. - 1.) };
        let body = if has { two(0., mix(0.48, 0.54, o), 0.97) } else { 0.82 };
        let g = Glass {
            dens: [mix(two(0., 0.30, 0.8), two(0.14, 1., 1.), o), two(0.64, mix(0.62, 0.78, o), 0.9), if has { 1. } else { two(0.60, 0.88, 1.) }, 0.],
            win: [self.g.w as f32, self.g.h as f32, s, (self.frame % 64) as f32],
            r0: [rc.cx() * s, rc.cy() * s, rc.w / 2. * s, rc.h / 2. * s],
            r1: [rad * s, bx * s, rc.cy() * s, if bt > 0.02 { br * s } else { 0. }],
            tint: [0.035, 0.038, 0.05, body],
            accent: [self.acc_v[0], self.acc_v[1], self.acc_v[2], acc],
            p: [mix(0.30, 1., o), mix(20., 34., o) * s, self.inp.m.0 * s, self.inp.m.1 * s],
            q: [light, 10. * s, 1., if has { 1. } else { 0. }],
            mo: {
                // bows ahead as it grows or falls, side bulges as it widens; the surface ripples with what happens
                let vy = ((self.h.d + self.y.d * 0.6) * 0.0018).clamp(-3., 4.);
                let vx = (self.w.d * 0.0012).clamp(-2.5, 3.);
                let rp = self.mo.ripple * 1.2;
                [vy * s, vx * s, rp * s, self.t]
            },
            mo2: {
                // a file held near pulls the glass toward it
                let pull = if self.dropping && !self.open { 5. } else { 0. };
                let dr = self.drop_r(rc, o);
                [pull * s, self.inp.m.0 * s, self.inp.m.1 * s, dr.2 * s]
            },
            mo3: { let dr = self.drop_r(rc, o); [dr.0 * s, dr.1 * s, 18. * s, 0.] },
            quad: [((rc.x - m - 12.) * s).max(0.), 0., ((rc.right() + m + 12. + 44. * bt.max(0.)) * s).min(self.g.w as f32), ((rc.bottom() + m + 44.) * s).min(self.g.h as f32)],
            ..Default::default()
        };
        if self.back_dirty { self.back_dirty = false; if has { self.g.blur(); } }
        let mut g = g;
        if let Some(w) = &mut self.wave {
            w.t += dt / WAVE; self.busy = true;
            let t = w.t.min(1.); let e = mix(t * t * (3. - 2. * t), 1. - (1. - t).powi(3), 0.45);
            let half = 80.; let lead = 58. * (std::f32::consts::PI * t).sin();
            let (a, b) = if w.dir > 0. { (rc.right() + half + 6., rc.x - half - 6.) } else { (rc.x - half - 6., rc.right() + half + 6.) };
            g.lay[1] = 1.;
            g.wv = [mix(a, b, e) * s, sm(0., 0.14, t) * (1. - sm(0.84, 1., t)), w.y * s, w.dir];
            g.wv2 = [lead * s, 5. * s, 1.3 + t * 5., half * s];
            g.wv3 = [17. * s, 34. * e * s, 48. * (1. - e) * s, (rc.y + 58.) * s];
            if w.t >= 1. { self.wave = None; g.lay[1] = 0.; }
        }
        if o > 0. { self.g.begin_layers(&g); } else { self.g.begin(&g); self.g.drop_layers(); self.wave = None; self.tabs.0.t = 0.; }
        self.drawing = true;
        self.g.clip(rc);
        let ca = 1. - sm(0., 0.35, o);
        self.live = !self.open && ca > 0.5;
        // the inside lags the glass by a few pixels and settles a beat later: there is weight in it
        let rcc = r(rc.x, rc.y + self.mo.lag, rc.w, rc.h);
        if ca > 0. { self.compact(rcc, ca); }
        if o > 0.2 { self.live = self.open && o > 0.55; self.opened(rcc, sm(0.35, 0.95, o)); }
        if !(self.tr.is_some() && o > 0.05) && self.jobs.is_empty() && self.asks.is_empty() { self.shared_art(rc, o, ca); }
        self.g.unclip();
        if bt > 0.3 {
            self.g.op = sm(0.4, 0.9, bt) * ca;
            let left = self.timer_now();
            self.g.ring(bx, rc.cy(), 12.5, 2.4, left / self.timer_total.max(1.), rgb(0xFF9F0A), white(0.14));
            let t = if left >= 60. { format!("{}", (left / 60.).ceil() as i32) } else { format!("{}", left.ceil() as i32) };
            self.g.text(&t, r(bx - 14., rc.cy() - 8., 28., 16.), F::Semi, 10., T1, Al::C);
            let save = self.live; self.live = !self.open; let h = self.hit(id("bub", 0), r(bx - 18., rc.cy() - 18., 36., 36.)); self.live = save;
            if h.click { self.tab = Tab::Tools; self.set_open(true); }
            self.g.op = 1.;
        }
        self.drawing = false;
        if let Some(t) = self.go_next.take() { self.go(t); if let Some(f) = self.go_focus.take() { self.focus = f; } self.busy = true; }
        // click on the pill itself
        if !self.open && self.inp.release && self.inp.own && self.active == 0 && self.inp.inside {
            let saved = if let (Toast::Saved(_, p), true) = (&self.toast_last, self.toast_on()) { Some(p.clone()) } else { None };
            let rc = self.rect();
            let ask = !self.toast_on() && !self.asks.is_empty() && self.inp.m.0 > rc.right() - 84.;
            let yes = self.inp.m.0 < rc.right() - 43.;
            let cancel = !ask && !self.toast_on() && self.asks.is_empty() && !self.jobs.is_empty() && self.inp.m.0 > rc.right() - 44.;
            let job_click = !ask && !cancel && !self.toast_on() && self.asks.is_empty() && !self.jobs.is_empty();
            let note = matches!(self.toast_last, Toast::Note(_)) && self.toast_on();
            let tip = matches!(self.toast_last, Toast::Tip(_)) && self.toast_on();
            let upd = matches!(self.toast_last, Toast::Update(_)) && self.toast_on();
            let reply = if let (Toast::Msg(id, ..), true) = (&self.toast_last, self.toast_on()) { Some(id.clone()) } else { None };
            if self.toast_last == Toast::TimerDone && self.toast_on() { self.toast = None; }
            // a finished download shows its file; the cross on a running one stops it
            if ask { self.ask_answer(yes); }
            else if !self.asks.is_empty() && !self.toast_on() { self.set_open(true); self.go(Tab::Friends); }
            else if let Some(p) = saved { self.acts.push(Act::Reveal(p)); self.toast = None; }
            else if let Some(id) = reply { self.toast = None; self.set_open(true); self.go(Tab::Friends); self.chat_open(id); }
            else if cancel {
                let j = self.jobs.remove(0);
                self.job_info = false;
                if j.src == 1 { self.acts.push(Act::P2p(crate::p2p::Cmd::Cancel(j.id))); }
                else { self.acts.push(Act::Lan(crate::lan::Cmd::Cancel(j.id))); }
                self.toast(Toast::Info(icons::X, "Отменено".into()), 1.8);
            }
            else if job_click { self.job_info = !self.job_info; self.busy = true; }
            else if tip { self.tour_next(); } else { self.set_open(true); }
            if upd && self.open { self.toast = None; self.go(Tab::Set); }
            if note && self.open { self.tab = Tab::Home; let n = self.now; self.open_day((n.y, n.mo, n.d)); }
        }
        if self.inp.release { self.inp.own = false; self.active = 0; self.dragged = false; }
        self.inp.press = false; self.inp.release = false; self.inp.rclick = false; self.inp.wheel = 0.;
        self.g.end()
    }

    /// Cover art flies between its three places instead of popping.
    /// The drop that leads the glass when it pours down open and trails it when it is drawn back up: (x, y, radius).
    fn drop_r(&self, _rc: R, _o: f32) -> (f32, f32, f32) {
        // (the pouring drop is gone: the glass changes shape as one body)
        if true { return (0., 0., 0.) }
        let rc = _rc;
        let v = self.h.d;
        if v.abs() < 60. || self.dropping { return (0., 0., 0.) }
        // a heavy drop that stays joined to the glass by a neck: never a separate dot
        let rad = ((v.abs() - 60.) * 0.012).clamp(0., 22.);
        if rad < 3. { return (0., 0., 0.) }
        let y = if v > 0. { rc.bottom() - rad * 0.35 + (v * 0.006).min(rad * 0.75) } else { rc.bottom() - rad * 0.2 + (-v * 0.008).min(rad * 0.9) };
        (rc.cx(), y, rad)
    }
    fn shared_art(&mut self, rc: R, o: f32, _ca: f32) {
        if !self.media.on { return }
        let pk = self.pk.v.clamp(0., 1.);
        let hidden = self.tst.v.max(self.drop_t.v).clamp(0., 1.) * (1. - o);
        let mut a = if self.media_c() { 1. - hidden } else { sm(0.4, 0.9, o) };
        let s0 = rc.h - 12.;
        let small = r(rc.x + 6., rc.y + 6., s0, s0).lerp(r(rc.x + 10., rc.y + 10., 52., 52.), pk);
        let home = r(rc.x + 18. + 14., rc.y + 60. + 14., 100., 100.);
        let e = sm(0.0, 0.95, o);
        let mut q = small.lerp(home, e);
        if self.tab != Tab::Home || !self.search.is_empty() { q = small; a *= 1. - sm(0., 0.3, o); }
        else if self.open { a *= self.tt.v.clamp(0., 1.); q.x += (1. - self.tt.v) * 26. * self.dir; }
        if a < 0.01 { return }
        self.g.op = a;
        // in the pill (and its hover view) the cover is a round disc, matching the pill's ends
        self.art(q, mix(mix(s0 * 0.5, 26., pk), 18., e));
        self.g.op = 1.;
    }

    fn compact(&mut self, rc: R, a: f32) {
        let (ts, pk, dr) = (self.tst.v.clamp(0., 1.), self.pk.v.clamp(0., 1.), self.drop_t.v.clamp(0., 1.));
        let base = a * (1. - sm(0., 0.5, ts)) * (1. - sm(0., 0.5, dr));
        let cy = rc.cy();
        let time = format!("{}:{:02}", self.now.h, self.now.mi);
        if !self.asks.is_empty() && !self.toast_on() {
            self.g.op = base;
            self.askpill(rc);
        } else if !self.jobs.is_empty() {
            self.g.op = base;
            self.jobpill(rc);
        } else if self.media_c() {
            let m = self.media.clone();
            self.g.op = base * (1. - sm(0., 0.5, pk));
            let x = rc.x + rc.h + 2.;
            self.g.text(&m.title, r(x, rc.y, rc.right() - x - 42., rc.h), F::Med, 13., T1, Al::L);
            if m.playing { self.eq(rc.right() - 24., cy, 17., 5); } else { self.g.icon(PLAY, rc.right() - 23., cy, 14., T2, 1., true); }
            if pk > 0.3 {
                self.g.op = base * sm(0.35, 1., pk);
                let x = rc.x + 74.;
                self.g.text(&m.title, r(x, rc.y + 14., rc.right() - x - 136., 22.), F::Semi, 14., T1, Al::L);
                let sub = if m.artist.is_empty() { m.app.clone() } else { m.artist.clone() };
                self.g.text(&sub, r(x, rc.y + 36., rc.right() - x - 136., 18.), F::Reg, 12.5, T2, Al::L);
                let live = self.live; self.live = live && pk > 0.6;
                self.controls(rc.right() - 76., cy, 16., 23.);
                self.live = live;
                if m.dur > 1. { let f = (self.pos() / m.dur) as f32; let w = rc.w - 60.; self.g.rrect(r(rc.x + 30., rc.bottom() - 5., w, 2.), 1., white(0.10)); self.g.rrect(r(rc.x + 30., rc.bottom() - 5., w * f, 2.), 1., white(0.6)); }
            }
        } else {
            self.g.op = base;
            self.g.text(&time, r(rc.x + 17., rc.y, 60., rc.h), F::Semi, 14.5, T1, Al::L);
            if self.weather.ok {
                let (ic, c, _) = wicon(self.weather.code, self.weather.day);
                let t = deg(self.weather.temp); let w = self.g.width(&t, F::Med, 13.5);
                self.g.text(&t, r(rc.right() - 16. - w - 4., rc.y, w + 4., rc.h), F::Med, 13.5, T1, Al::R);
                self.g.icon(ic, rc.right() - 16. - w - 16., cy, 17., c, 1.8, false);
            } else {
                let t = format!("{}, {}", WDS[self.now.wd as usize % 7], self.now.d);
                self.g.text(&t, r(rc.right() - 86., rc.y, 70., rc.h), F::Med, 13.5, T2, Al::R);
            }
        }
        if dr > 0.2 {
            self.g.op = a * sm(0.3, 1., dr);
            let all = [(icons::HOUSE, "На главную", "в панель ярлыков"), (icons::INBOX, "На полку", "ссылка останется там"), (icons::SEND, "Другу", "выберешь, кому")];
            let kinds = self.zones();
            let k = kinds.len() as f32; let w = (rc.w - 10. - 10. * k) / k; let z = self.drop_zone();
            for (i, &kd) in kinds.iter().enumerate() {
                let (ic, t, s) = all[kd];
                let on = z == kd;
                let a = r(rc.x + 10. + (w + 10.) * i as f32, rc.y + 10., w, rc.h - 20.);
                let k = self.ease(id("dz", i), if on { 1. } else { 0. }, 18.);
                self.g.rrect(a, 22., rgb(0x64D2FF).a(0.05 + 0.20 * k)); self.g.rline(a, 22., mixc(white(0.10), rgb(0x64D2FF).a(0.9), k), 1.5);
                self.g.icon(ic, a.cx(), a.y + 22., 21., mixc(T2, T1, k), 1.8, false);
                self.g.text(t, r(a.x, a.y + 37., a.w, 20.), F::Semi, 13.5, mixc(T2, T1, k), Al::C);
                self.g.text(s, r(a.x, a.y + 56., a.w, 16.), F::Reg, 11., T2, Al::C);
            }
        }
        if ts > 0.2 {
            self.g.op = a * sm(0.35, 1., ts) * (1. - dr);
            if let Some(j) = self.jobs.first() {
                let pb = r(rc.x + 20., rc.bottom() - 3.5, (rc.w - 40.).max(10.), 2.);
                self.g.rrect(pb, 1., white(0.12));
                self.g.rrect(r(pb.x, pb.y, pb.w * j.p.clamp(0.02, 1.), 2.), 1., rgb(0x64D2FF).a(0.9));
            }
            let t = self.toast_last.clone();
            let (ix, tx) = (rc.x + 23., rc.x + 42.);
            let full = r(tx, rc.y, rc.w - 58., rc.h);
            match t {
                Toast::Volume => {
                    let v = if self.audio.mute { 0. } else { self.audio.vol };
                    let v = self.ease(id("vol", 0), v, 18.);
                    let ic = if self.audio.mute || self.audio.vol < 0.005 { icons::VOLUME_X } else if self.audio.vol < 0.5 { icons::VOLUME_1 } else { icons::VOLUME_2 };
                    self.g.icon(ic, ix, cy, 18., T1, 1.8, false);
                    let w = rc.w - 42. - 58.;
                    self.g.rrect(r(tx, cy - 3., w, 6.), 3., white(0.18)); self.g.rrect(r(tx, cy - 3., (w * v).max(if v > 0.002 { 6. } else { 0. }), 6.), 3., T1);
                    self.g.text(&format!("{}", (self.audio.vol * 100.).round() as i32), r(rc.right() - 52., rc.y, 36., rc.h), F::Semi, 13., T1, Al::R);
                }
                Toast::Device(n) => { self.g.icon(icons::HEADPHONES, ix, cy, 18., rgb(0x64D2FF), 1.8, false); self.g.text(&n, full, F::Med, 13.5, T1, Al::L); }
                Toast::Lang(c, n) => {
                    let b = r(rc.x + 10., cy - 11., 34., 22.); self.g.rrect(b, 8., T1); self.g.text(&c, b, F::Semi, 12., rgb(0x15161A), Al::C);
                    self.g.text(&n, r(rc.x + 54., rc.y, rc.w - 64., rc.h), F::Med, 13.5, T1, Al::L);
                }
                Toast::Battery(ch) => {
                    let p = self.stats.bat.map(|b| b.0).unwrap_or(1.); let c = if ch { rgb(0x34C759) } else if p < 0.2 { rgb(0xFF453A) } else { T1 };
                    self.g.icon(if ch { icons::BATTERY_CHARGING } else { icons::BATTERY_LOW }, ix, cy, 20., c, 1.8, false);
                    self.g.text(if ch { "Заряжается" } else { "От батареи" }, full, F::Med, 13.5, T1, Al::L);
                    self.g.text(&format!("{} %", (p * 100.) as i32), full, F::Semi, 13.5, c, Al::R);
                }
                Toast::Note(s) => {
                    self.g.icon(icons::CALENDAR_DAYS, ix + 2., cy, 19., ORANGE, 1.9, false);
                    let w = self.g.width("Сегодня", F::Semi, 13.5);
                    self.g.text("Сегодня", r(tx + 4., rc.y, w + 4., rc.h), F::Semi, 13.5, ORANGE, Al::L);
                    self.g.text(&s, r(tx + 14. + w, rc.y, rc.right() - tx - w - 32., rc.h), F::Med, 13.5, T1, Al::L);
                }
                Toast::Info(ic, s) => { self.g.icon(ic, ix, cy, 18., rgb(0x64D2FF), 1.8, false); self.g.text(&s, full, F::Med, 13.5, T1, Al::L); }
                Toast::Poke(who, k) => {
                    // the icon jumps for a moment, like a tap on the shoulder
                    self.poke_t = (self.poke_t - 0.025).max(0.); if self.poke_t > 0. { self.busy = true; }
                    let j = (self.poke_t * 18.).sin() * self.poke_t;
                    let (ic, c, t) = [(icons::HAND, rgb(0xFFD60A), "машет тебе"), (icons::HEART, rgb(0xFF375F), "шлёт сердечко"), (icons::FLAME, rgb(0xFF9F0A), "говорит: огонь!"), (icons::THUMBS_UP, rgb(0x30D158), "показывает класс")][k.min(3) as usize];
                    self.g.circle(ix, cy, 14. + 3. * j.abs(), c.a(0.22));
                    self.g.icon(ic, ix, cy - 4. * j, 17. * (1. + 0.25 * j.abs()), c, 2., false);
                    let w = self.g.width(&who, F::Semi, 13.5);
                    self.g.text(&who, r(tx + 6., rc.y, w + 4., rc.h), F::Semi, 13.5, T1, Al::L);
                    self.g.text(t, r(tx + 14. + w, rc.y, rc.right() - tx - w - 30., rc.h), F::Reg, 13., T2, Al::L);
                }
                Toast::Msg(_, who, text) => {
                    self.poke_t = (self.poke_t - 0.025).max(0.); if self.poke_t > 0. { self.busy = true; }
                    let j = (self.poke_t * 18.).sin() * self.poke_t;
                    let c = rgb(0x64D2FF);
                    self.g.circle(ix, cy, 14. + 3. * j.abs(), c.a(0.22));
                    self.g.icon(icons::MESSAGE_CIRCLE, ix, cy - 3. * j, 16., c, 2., false);
                    let w = self.g.width(&who, F::Semi, 13.5);
                    if rc.h > 50. {
                        self.g.text(&who, r(tx + 6., rc.y + 9., rc.right() - tx - 30., 18.), F::Semi, 13., T1, Al::L);
                        self.g.text(&text, r(tx + 6., rc.y + 28., rc.right() - tx - 30., 24.), F::Reg, 13., T1, Al::L);
                    } else {
                        self.g.text(&who, r(tx + 6., rc.y, w + 4., rc.h), F::Semi, 13.5, T1, Al::L);
                        self.g.text(&text, r(tx + 14. + w, rc.y, rc.right() - tx - w - 30., rc.h), F::Reg, 13., T1, Al::L);
                    }
                }
                Toast::Saved(t, _) => {
                    self.g.circle(ix, cy, 12., rgb(0x34C759).a(0.2)); self.g.icon(icons::CHECK, ix, cy, 14., rgb(0x34C759), 2.4, false);
                    let w = self.g.width(self.saved_lbl, F::Semi, 13.5);
                    self.g.text(self.saved_lbl, r(tx, rc.y, w + 4., rc.h), F::Semi, 13.5, T1, Al::L);
                    let sw = self.g.width("Показать", F::Med, 12.);
                    let sx = rc.right() - 18. - sw;
                    self.g.text(&t, r(tx + w + 10., rc.y, (sx - 30.) - (tx + w + 10.), rc.h), F::Reg, 12.5, T2, Al::L);
                    self.g.icon(icons::FOLDER_SEARCH, sx - 12., cy, 14., rgb(0x64D2FF), 1.8, false);
                    self.g.text("Показать", r(sx, rc.y, sw + 4., rc.h), F::Med, 12., rgb(0x64D2FF), Al::L);
                }
                Toast::DlFail(e) => { self.g.icon(icons::X, ix, cy, 17., rgb(0xFF453A), 2.2, false); self.g.text(&e, full, F::Med, 13.5, T1, Al::L); }
                Toast::Update(v) => {
                    self.g.icon(icons::ARROW_DOWN, ix, cy, 18., rgb(0x64D2FF), 2., false);
                    self.g.text(&format!("Вышла версия {v}"), r(tx, rc.y, 170., rc.h), F::Semi, 13.5, T1, Al::L);
                    self.g.text("нажми, чтобы обновить", r(tx, rc.y, rc.right() - tx - 18., rc.h), F::Reg, 12.5, T2, Al::R);
                }
                Toast::Tip(i) => {
                    let (ic, t, s) = TIPS[(i as usize).min(TIPS.len() - 1)];
                    let c = rgb(0x64D2FF);
                    self.g.circle(rc.x + 33., cy, 19., c.a(0.16)); self.g.icon(ic, rc.x + 33., cy, 18., c, 1.9, false);
                    self.g.text(t, r(rc.x + 62., rc.y + 11., rc.w - 140., 22.), F::Semi, 14., T1, Al::L);
                    self.g.text(s, r(rc.x + 62., rc.y + 33., rc.w - 140., 20.), F::Reg, 12.5, T2, Al::L);
                    let mut dx = rc.right() - 66.; for k in 0..TIPS.len() { let on = k == i as usize; let w = if on { 16. } else { 6. }; self.g.rrect(r(dx, cy - 3., w, 6.), 3., white(if on { 0.9 } else { 0.28 })); dx += w + 5.; }
                }
                Toast::TimerDone => {
                    self.g.icon(icons::BELL, ix + 3., cy, 21., rgb(0xFF9F0A), 1.9, false);
                    self.g.text("Время вышло", r(tx + 6., rc.y, 140., rc.h), F::Semi, 14.5, T1, Al::L);
                    let b = r(rc.right() - 144., cy - 16., 82., 32.); let h = self.hit(id("t5", 0), b);
                    self.g.rrect(b, 16., white(0.14 + 0.08 * h.h)); self.g.text("+5 минут", b, F::Med, 12.5, T1, Al::C);
                    if h.click { self.timer_total = 300.; self.timer_end = Some(Instant::now() + Duration::from_secs(300)); self.toast = None; self.busy = true; }
                    let h = self.hit(id("tx", 0), r(rc.right() - 54., cy - 16., 44., 32.));
                    self.g.rrect(r(rc.right() - 54., cy - 16., 44., 32.), 16., rgb(0xFF9F0A).a(0.9 + 0.1 * h.h)); self.g.icon(icons::CHECK, rc.right() - 32., cy, 17., rgb(0x1A1206), 2.4, false);
                    if h.click { self.toast = None; self.busy = true; }
                }
            }
        }
        self.g.op = 1.;
    }
    fn pos(&self) -> f64 { let m = &self.media; let p = m.pos + if m.playing { m.at.map(|a| a.elapsed().as_secs_f64()).unwrap_or(0.) } else { 0. }; if m.dur > 0. { p.min(m.dur) } else { p } }
    fn controls(&mut self, cx: f32, cy: f32, rad: f32, big: f32) {
        let m = (self.media.can_prev, self.media.can_next, self.media.playing, self.media.on);
        let d = rad * 2.55;
        if self.mbtn("prev", PREV, cx - d, cy, rad, big * 0.86, m.0) { self.cmd(media::Cmd::Prev) }
        if self.mbtn("next", NEXT, cx + d, cy, rad, big * 0.86, m.1) { self.cmd(media::Cmd::Next) }
        if self.mbtn("play", if m.2 { icons::PAUSE } else { PLAY }, cx, cy, rad * 1.2, big * 1.12, m.3) { self.media.playing = !m.2; self.media.pos = self.pos(); self.media.at = Some(Instant::now()); self.cmd(media::Cmd::Toggle) }
    }

    fn opened(&mut self, rc: R, a: f32) {
        // content grows out of the pill
        let k = mix(0.93, 1., a);
        let (cx, top) = (rc.cx(), rc.y);
        self.g.xf(k, cx, top, 0., 0.);
        self.g.op = a;
        if self.tr.is_some() { self.trv(top); self.g.xf(1., 0., 0., 0., 0.); self.g.op = 1.; return }
        let x0 = WW / 2. - 380.; let y0 = top;
        self.header(x0, y0);
        let tt = self.tt.v.clamp(0., 1.);
        let body = r(x0 + 18., y0 + 60., 724., self.h.t - 78.);
        self.g.op = a * tt;
        self.g.xf(k, cx, top, (1. - tt) * 26. * self.dir, 0.);
        if !self.search.is_empty() { self.found(body) } else {
            match self.tab { Tab::Home => self.home(body), Tab::Desk => self.deskt(body), Tab::Shelf => self.shelf(body), Tab::Tools => self.tools(body), Tab::Friends => self.friendst(body), Tab::Set => self.settings(body) }
        }
        self.g.xf(1., 0., 0., 0., 0.);
        self.g.op = 1.;
    }
    /// The translation panel: languages, the text (editable), the Russian translation, copy.
    fn trv(&mut self, y0: f32) {
        let ww = 640.; let x0 = WW / 2. - ww / 2.; let pad = 20.;
        let Some(t) = self.tr.as_ref() else { return };
        let (from, busy, out, err, src) = (t.from.clone(), t.busy, t.out.clone(), t.err.clone(), t.src.clone());
        // languages
        let hy = y0 + 16.;
        self.g.icon(icons::LANGUAGES, x0 + pad + 9., hy + 15., 17., T1, 1.8, false);
        let fl = if !from.is_empty() { lang_ru(&from) } else if busy { "Определяю язык".into() } else { "Перевод".into() };
        let w1 = self.g.width(&fl, F::Semi, 14.);
        self.g.text(&fl, r(x0 + pad + 28., hy, w1 + 4., 30.), F::Semi, 14., T1, Al::L);
        self.g.icon(icons::ARROW_RIGHT, x0 + pad + 28. + w1 + 16., hy + 15., 15., T2, 1.8, false);
        self.g.text("Русский", r(x0 + pad + 28. + w1 + 30., hy, 120., 30.), F::Semi, 14., T1, Al::L);
        if self.rbtn("trx", 0, icons::X, x0 + ww - pad - 15., hy + 15., 15., 15., T2) { self.set_open(false); return }
        // the text itself, it can be edited or typed in
        let iw = ww - 2. * pad - 28.;
        let s = self.tr_in.clone();
        self.ed.tr_iw = iw;
        let full = if s.is_empty() { 18. } else { self.g.text_h(&s, F::Reg, 13.5, iw).max(18.) };
        let sh = full.clamp(18., 18. * 4. + 2.);
        let sa = r(x0 + pad, hy + 44., ww - 2. * pad, sh + 24.);
        let k = id("trin", 0);
        let h = self.hit(k, sa); if h.over { self.cursor = 2; } if (h.over && self.inp.press) || h.click { self.focus = Focus::Tr; }
        let on = self.focus == Focus::Tr;
        if on { self.ed_sync(); }
        self.g.glass(sa, 16., rgb(0x05060A).a(0.20 - 0.05 * h.h), WELL);
        let ta = r(sa.x + 14., sa.y + 12., iw, sh);
        if s.is_empty() {
            self.g.text("Вставь или напиши текст на французском или английском", ta, F::Reg, 13.5, T3, Al::L);
            if on { self.g.rrect(r(ta.x, ta.cy() - 8., 1.5, 16.), 0.7, white(0.9)); }
        } else {
            // a long text scrolls so the caret's line stays in the box
            let (_, cy, ch) = if on { self.g.pos_xy(&s, F::Reg, 13.5, iw, true, u16i(&s, self.ed.caret)) } else { (0., 0., 0.) };
            let oy = if on { (cy + ch - sh).max(0.).min((full - sh).max(0.)) } else { 0. };
            let under = |g: &mut Gfx, m: (f32, f32)| ci(&s, g.hit_pos(&s, F::Reg, 13.5, iw, true, m.0 - ta.x, m.1 - ta.y + oy));
            if on && h.over && self.inp.press { let p = under(&mut self.g, self.inp.m); self.ed_press(p); }
            else if on && self.inp.down && self.active == k && !self.ed.word { let p = under(&mut self.g, self.inp.m); if p != self.ed.caret { self.ed.caret = p; self.busy = true; } }
            self.g.clip(ta);
            if on && self.ed.caret != self.ed.anchor {
                let (a, b) = self.ed_sel();
                for q in self.g.range_rects(&s, F::Reg, 13.5, iw, true, u16i(&s, a), u16i(&s, b)) { self.g.rrect(r(ta.x + q.x, ta.y - oy + q.y, q.w, q.h), 3., rgb(0x64D2FF).a(0.38)); }
            }
            self.g.text2(&s, r(ta.x, ta.y - oy, ta.w, 4000.), F::Reg, 13.5, T2, Al::L, true);
            if on { let (cx, cy, ch) = self.g.pos_xy(&s, F::Reg, 13.5, iw, true, u16i(&s, self.ed.caret)); self.g.rrect(r(ta.x + cx, ta.y - oy + cy + 1., 1.5, ch - 2.), 0.7, white(0.9)); }
            self.g.unclip();
        }
        // the translation
        let ty = sa.bottom() + 16.; let ow = ww - 2. * pad - 8.;
        let th = if busy || out.is_empty() { 26. } else { self.g.text_h(&out, F::Med, 17., ow).clamp(24., 300.) };
        let tr = r(x0 + pad + 4., ty, ow, th);
        if busy { let p = 0.55 + 0.35 * (self.t * 5.).sin(); self.g.text("Перевожу…", tr, F::Med, 17., T2.a(p), Al::L); self.busy = true; }
        else if !err.is_empty() { self.g.text(&err, tr, F::Med, 15., T2, Al::L); }
        else if out.is_empty() { self.g.text("Перевод появится здесь", tr, F::Med, 15., T3, Al::L); }
        else { self.g.clip(tr); self.g.text2(&out, r(tr.x, tr.y, tr.w, 4000.), F::Med, 17., T1, Al::L, true); self.g.unclip(); }
        // copy, and translate again after an edit
        let by = ty + th + 18.;
        if !busy && !out.is_empty() {
            let a = r(x0 + pad, by, 142., 34.); let h = self.hit(id("trcp", 0), a);
            self.g.glass(a, 17., white(0.12 + 0.08 * h.h - 0.04 * h.p), KEY);
            self.g.icon(icons::COPY, a.x + 21., a.cy(), 15., T1, 1.8, false);
            self.g.text("Копировать", r(a.x + 36., a.y, a.w - 40., a.h), F::Med, 13., T1, Al::L);
            if h.click { self.acts.push(Act::Copy(out.clone())); self.set_open(false); self.toast(Toast::Info(icons::CHECK, "Перевод скопирован".into()), 1.4); return }
        }
        let edited = !s.trim().is_empty() && s.trim() != src;
        if edited {
            let a = r(x0 + ww - pad - 128., by, 128., 34.); let h = self.hit(id("trgo", 0), a);
            self.g.glass(a, 17., T1.a(0.88 + 0.12 * h.h), KEY); self.g.text("Перевести", a, F::Semi, 13., rgb(0x15161A), Al::C);
            if h.click { self.tr_go(); }
        } else { self.g.text("Alt + T  или  Ctrl + C дважды", r(x0 + ww - pad - 260., by, 260., 34.), F::Reg, 12., T3, Al::R); }
        let total = by + 34. + 18. - y0;
        if let Some(t) = &mut self.tr { if (t.h - total).abs() > 0.5 { t.h = total; self.busy = true; } }
    }
    fn header(&mut self, x0: f32, y0: f32) {
        let tabs = [(Tab::Home, icons::HOUSE, "Главная"), (Tab::Desk, icons::LAYOUT_GRID, "Рабочий стол"), (Tab::Shelf, icons::INBOX, "Полка"), (Tab::Tools, icons::TIMER, "Инструменты"), (Tab::Friends, icons::USERS, "Друзья"), (Tab::Set, icons::SETTINGS, "Настройки")];
        let mut x = x0 + 18.; let mut act = None;
        for (i, (t, ic, n)) in tabs.into_iter().enumerate() {
            let on = self.tab == t && self.search.is_empty();
            let s = self.ease(id("tabw", i), if on { 1. } else { 0. }, 14.);
            let tw = self.g.width(n, F::Med, 13.) + 8.;
            let a = r(x, y0 + 14., 36. + tw * s, 34.);
            let h = self.hit(id("tab", i), a);
            self.pop(a, 17., 0.09, h.h * (1. - s) * 0.5);
            if on { act = Some(a); }
            self.g.icon(ic, a.x + 18., a.cy(), 17., T1.a(mix(0.62 + 0.3 * h.h, 1., s)), 1.8, false);
            if s > 0.3 { let o = self.g.op; self.g.op = o * sm(0.4, 1., s); self.g.clip(a); self.g.text(n, r(a.x + 33., a.y, tw + 4., a.h), F::Med, 13., T1, Al::L); self.g.unclip(); self.g.op = o; }
            self.tab_rects[i] = a;
            if h.click { self.go(t) }
            x += a.w + 4.;
        }
        // its front edge hurries ahead and the back one follows, so it stretches on the way and gets thinner
        if let Some(a) = act {
            if self.tabs.0.t == 0. { self.tabs.0 = Spring::new(a.x, 0.3, 0.9); self.tabs.1 = Spring::new(a.right(), 0.3, 0.9); }
            self.tabs.0.t = a.x; self.tabs.1.t = a.right();
        }
        let q = self.ease(id("tabq", 0), if act.is_some() { 1. } else { 0. }, 14.);
        if q > 0.01 && self.tabs.0.t != 0. {
            let (l, rr) = (self.tabs.0.v, self.tabs.1.v.max(self.tabs.0.v + 26.)); let long = ((rr - l) - (self.tabs.1.t - self.tabs.0.t)).max(0.);
            let th = (long * 0.045).min(5.); let o = self.g.op; self.g.op = o * q;
            self.g.drop(r(l, y0 + 14. + th, rr - l, 34. - 2. * th), 17., white(0.10), DROP); self.g.op = o;
        }
        let n = self.now;
        // the search is as wide as the card under it (the calendar), the date and the clock stand over the middle of theirs (the weather)
        self.input("srch", r(x0 + 578., y0 + 14., 164., 34.), Focus::Search, "Начни печатать", Some(icons::SEARCH));
        let t = format!("{}:{:02}", n.h, n.mi); let d = format!("{}, {} {}", WDS[n.wd as usize % 7], n.d, &MON[(n.mo.max(1) - 1) as usize % 12]);
        let w = self.g.width(&t, F::Semi, 14.5); let dw = self.g.width(&d, F::Reg, 12.5); let cx = x0 + 484.;
        // the date gives way when the tabs need the room
        let all = dw + 9. + w; let full = cx - all / 2. > x + 4.;
        let l = if full { cx - all / 2. } else { cx - w / 2. };
        if full { self.g.text(&d, r(l, y0 + 14., dw + 4., 34.), F::Reg, 12.5, T2, Al::L); }
        self.g.text(&t, r(if full { l + dw + 9. } else { l }, y0 + 14., w + 4., 34.), F::Semi, 14.5, T1, Al::L);
    }

    fn home(&mut self, b: R) {
        // player
        let p = r(b.x, b.y, 372., 190.); self.tile(p);
        let m = self.media.clone();
        if m.on {
            let x = p.x + 130.; let w = p.right() - x - 16.;
            self.g.text(&m.app, r(x, p.y + 13., w - 34., 16.), F::Med, 11., T3, Al::L);
            self.eq(p.right() - 28., p.y + 22., 15., 5);
            self.g.text(&m.title, r(x, p.y + 30., w, 22.), F::Semi, 15.5, T1, Al::L);
            self.g.text(&m.artist, r(x, p.y + 51., w, 18.), F::Reg, 12.5, T2, Al::L);
            self.controls(x + w / 2. - 8., p.y + 93., 17., 25.);
            if m.sessions > 1 && self.rbtn("sess", 0, icons::ROTATE_CCW, p.right() - 24., p.y + 93., 13., 14., T2) { self.cmd(media::Cmd::Switch) }
            let pos = self.seek.map(|s| s as f64 * m.dur).unwrap_or(self.pos());
            let y = p.y + 133.;
            self.g.text(&mmss(pos), r(p.x + 14., y - 8., 44., 16.), F::Med, 11., T2, Al::L);
            self.g.text(&if m.dur > 1. { mmss(m.dur) } else { "эфир".into() }, r(p.right() - 60., y - 8., 46., 16.), F::Med, 11., T2, Al::R);
            let f = if m.dur > 1. { (pos / m.dur) as f32 } else { 0. };
            let c = Col(self.acc_v[0], self.acc_v[1], self.acc_v[2], 1.);
            let (v, up) = self.slider("seek", r(p.x + 62., y - 2., p.w - 124., 4.), f, c);
            if m.can_seek && m.dur > 1. {
                if v.is_some() { self.seek = v; }
                if up { if let Some(s) = self.seek.take() { let t = s as f64 * m.dur; self.media.pos = t; self.media.at = Some(Instant::now()); self.cmd(media::Cmd::Seek(t)); } }
            }
        } else {
            self.g.icon(icons::HEADPHONES, p.cx(), p.y + 48., 32., T3, 2., false);
            self.g.text("Сейчас тишина", r(p.x, p.y + 74., p.w, 22.), F::Semi, 14.5, T1, Al::C);
            self.g.text("Включи музыку или видео, и плеер появится здесь", r(p.x, p.y + 96., p.w, 18.), F::Reg, 12.5, T2, Al::C);
        }
        self.volume(r(p.x + 14., p.y + 152., p.w - 28., 28.));
        // weather
        // weather and calendar turn into the chosen day
        let dv = self.ease(id("dayv", 0), if self.day.is_some() { 1. } else { 0. }, 15.);
        let (op, live) = (self.g.op, self.live);
        if dv < 0.999 {
            self.g.op = op * (1. - dv); self.live = live && dv < 0.5;
            let w = r(b.x + 384., b.y, 164., 190.); self.tile(w); self.weather_tile(w);
            let c = r(b.x + 560., b.y, 164., 190.); self.tile(c); self.calendar(c);
        }
        if dv > 0.001 { self.g.op = op * dv; self.live = live && dv >= 0.5; self.day_card(r(b.x + 384. + 14. * (1. - dv), b.y, 340., 190.)); }
        self.g.op = op; self.live = live;
        // dock
        let d = r(b.x, b.y + 202., 372., 92.); self.dock(d);
        // system
        let s = r(b.x + 384., b.y + 202., 340., 92.); self.tile(s);
        let st = self.stats.clone(); let cw = s.w / 4.;
        let hue = |v: f32| if v > 0.9 { rgb(0xFF453A) } else if v > 0.75 { rgb(0xFF9F0A) } else { rgb(0x34C759) };
        for (i, (n, v)) in [("Процессор", st.cpu), ("Память", st.ram), ("Диск", st.disk)].into_iter().enumerate() {
            self.gauge(i, n, s.x + cw * (i as f32 + 0.5), s.y, cw, v, hue(v));
        }
        let x = s.x + cw * 3.5;
        if let Some((p, ch)) = st.bat {
            self.gauge(3, if ch { "Зарядка" } else { "Батарея" }, x, s.y, cw, p, if ch { rgb(0x34C759) } else if p < 0.2 { rgb(0xFF453A) } else { rgb(0x3FA9F5) });
        } else {
            for (i, (a, v)) in [("↓", st.down), ("↑", st.up)].into_iter().enumerate() {
                self.g.text(&format!("{a} {}", speed(v)), r(x - cw / 2. - 4., s.y + 19. + 18. * i as f32, cw + 4., 16.), F::Med, 11., if i == 0 { T1 } else { T2 }, Al::C);
            }
            self.g.text("Сеть", r(x - cw / 2., s.y + 66., cw, 16.), F::Reg, 11., T2, Al::C);
        }
    }
    /// One reading of the system, a little ball of liquid: x is the middle of its column, y the top of the card.
    /// The liquid stirs only while its level is on the way to a new one, so at rest it costs nothing.
    fn gauge(&mut self, i: usize, n: &str, x: f32, y: f32, cw: f32, v: f32, c: Col) {
        let v = ((v * 100.).round() / 100.).clamp(0., 1.); 
        // a load that wavers by a percent or two just moves there; only a real change flows (and takes frames)
        let was = self.levels[i]; if v != was.0 { self.levels[i] = (v, (v - was.0).abs() < 0.035); }
        let small = self.levels[i].1; let lv = self.ease(id("ring", i), v, if small { 45. } else { 7. }); let far = if small { 0. } else { v - lv };
        self.g.text(&format!("{}", (v * 100.).round() as i32), r(x - 24., y + 24., 48., 20.), F::Semi, 14., T1, Al::C);
        self.g.ball(x, y + 34., 25., c, Liquid { fill: lv, lean: (far * 0.5).clamp(-0.10, 0.10), stir: (far.abs() * 0.35).min(0.05), phase: self.t * 6. + i as f32, hover: 0., glow: 1. });
        self.g.text(n, r(x - cw / 2., y + 66., cw, 16.), F::Reg, 11., T2, Al::C);
    }
    fn volume(&mut self, a: R) {
        let v = self.vol_drag.unwrap_or(self.audio.vol);
        let ic = if self.audio.mute || v < 0.005 { icons::VOLUME_X } else if v < 0.5 { icons::VOLUME_1 } else { icons::VOLUME_2 };
        if self.rbtn("mute", 0, ic, a.x + 12., a.cy(), 14., 17., if self.audio.mute { rgb(0xFF453A) } else { T1 }) { self.aud(audio::Cmd::Mute); }
        let (n, up) = self.slider("vols", r(a.x + 36., a.cy() - 3., a.w - 78., 6.), if self.audio.mute { 0. } else { v }, T1);
        if let Some(n) = n { if self.vol_drag != Some(n) { self.vol_drag = Some(n); self.audio.vol = n; if n > 0. { self.audio.mute = false; } self.aud(audio::Cmd::Vol(n)); } }
        if up { self.vol_drag = None; }
        if self.live && self.inp.wheel != 0. && r(a.x, a.y - 6., a.w, a.h + 12.).has(self.inp.m) { let n = (v + self.inp.wheel * 0.02).clamp(0., 1.); self.audio.vol = n; self.aud(audio::Cmd::Vol(n)); self.busy = true; }
        self.g.text(&format!("{}", (v * 100.).round() as i32), r(a.right() - 36., a.y, 36., a.h), F::Semi, 12.5, T1, Al::R);
    }
    fn weather_tile(&mut self, w: R) {
        let wt = self.weather.clone();
        if !wt.ok {
            let h = self.hit(id("wset", 0), w);
            self.g.rrect(w, 22., white(0.05 * h.h));
            self.g.icon(icons::CLOUD_SUN, w.cx(), w.y + 58., 38., rgb(0xFFD257), 2., false);
            // "Нет связи: причина" — the reason goes on the second line in place of the city
            let (a, b) = if self.cfg.city.is_empty() { ("Укажи город", "и здесь будет погода") } else { wt.err.split_once(": ").unwrap_or((wt.err.as_str(), self.cfg.city.as_str())) };
            let (a, b) = (if a.is_empty() { "Загружаю…" } else { a }.to_string(), b.to_string());
            self.g.text(&a, r(w.x + 6., w.y + 92., w.w - 12., 22.), F::Semi, 14., T1, Al::C);
            self.g.text(&b, r(w.x + 6., w.y + 113., w.w - 12., 18.), F::Reg, 12., T2, Al::C);
            if h.click { self.go(Tab::Set); self.go_focus = Some(Focus::City); }
            return;
        }
        let (ic, c, d) = wicon(wt.code, wt.day);
        self.g.text(&wt.city, r(w.x + 15., w.y + 12., w.w - 30., 18.), F::Med, 12.5, T2, Al::L);
        self.g.text(&deg(wt.temp), r(w.x + 14., w.y + 30., 100., 42.), F::Disp, 36., T1, Al::L);
        self.g.icon(ic, w.right() - 34., w.y + 50., 32., c, 2., false);
        self.g.text(d, r(w.x + 15., w.y + 74., w.w - 24., 16.), F::Med, 11.5, T1, Al::L);
        self.g.text(&format!("ощущается {}", deg(wt.feels)), r(w.x + 15., w.y + 90., w.w - 24., 16.), F::Reg, 11.5, T2, Al::L);
        self.g.rect(r(w.x + 15., w.y + 115., w.w - 30., 1.), white(0.09));
        for (i, (dt, code, hi, lo)) in wt.days.iter().skip(1).take(3).enumerate() {
            let x = w.x + 10. + i as f32 * 48.;
            let p: Vec<i32> = dt.split('-').filter_map(|x| x.parse().ok()).collect();
            let wd = if p.len() == 3 { WDS[weekday(p[0], p[1].clamp(1, 12) as u32, p[2] as u32) as usize] } else { "" };
            let (ic, c, _) = wicon(*code, true);
            self.g.text(wd, r(x, w.y + 121., 48., 14.), F::Med, 11., T2, Al::C);
            self.g.icon(ic, x + 24., w.y + 147., 18., c, 1.8, false);
            self.g.text(&format!("{} {}", deg(*hi), deg(*lo)), r(x - 2., w.y + 163., 52., 14.), F::Med, 10.5, T1, Al::C);
        }
    }
    fn calendar(&mut self, c: R) {
        let n = self.now; if n.mo == 0 { return }
        if self.live && self.inp.wheel != 0. && c.has(self.inp.m) { self.cal_off += if self.inp.wheel > 0. { -1 } else { 1 }; }
        let tot = n.y * 12 + n.mo as i32 - 1 + self.cal_off; let (y, m) = (tot.div_euclid(12), tot.rem_euclid(12) as u32 + 1);
        let t = if y == n.y { MONN[m as usize - 1].to_string() } else { format!("{} {}", MONN[m as usize - 1], y) };
        // the month name brings you back to the current month
        let th = self.hit(id("calm", 0), r(c.x + 8., c.y + 8., 100., 26.));
        self.g.text(&t, r(c.x + 15., c.y + 11., 110., 20.), F::Semi, 13., T1.a(1. - 0.25 * th.h * (self.cal_off != 0) as i32 as f32), Al::L);
        if th.click && self.cal_off != 0 { self.cal_off = 0; self.busy = true; }
        if self.rbtn("cal", 0, icons::CHEVRON_LEFT, c.right() - 38., c.y + 21., 10., 13., T2) { self.cal_off -= 1; self.busy = true; }
        if self.rbtn("cal", 1, icons::CHEVRON_RIGHT, c.right() - 18., c.y + 21., 10., 13., T2) { self.cal_off += 1; self.busy = true; }
        let cw = (c.w - 22.) / 7.; let x0 = c.x + 11.;
        for i in 0..7 { self.g.text(WDS[i], r(x0 + cw * i as f32, c.y + 34., cw, 16.), F::Med, 9.5, T3, Al::C); }
        let off = weekday(y, m, 1);
        for d in 1..=days_in(y, m) {
            let k = d - 1 + off; let (cx, cy) = (x0 + cw * ((k % 7) as f32 + 0.5), c.y + 62. + 21. * (k / 7) as f32);
            let today = (y, m, d) == (n.y, n.mo, n.d);
            let has = self.has_notes(&dkey(y, m, d));
            let h = self.hit(id("cd", (y * 400 + m as i32 * 32 + d as i32) as usize), r(cx - cw / 2., cy - 10.5, cw, 21.));
            let r0 = 10. * (1. - 0.08 * h.p);
            if has { self.g.orb(cx, cy, r0, ORANGE, KEY); if today { self.g.ring(cx, cy, r0 + 1.6, 1.6, 0., T1, T1); } }
            else if today { self.g.orb(cx, cy, r0, T1, KEY); }
            else { self.g.circle(cx, cy, r0, white(0.15 * h.h)); }
            let col = if today || has { rgb(0x16120A) } else if k % 7 >= 5 { T2 } else { T1 };
            self.g.text(&d.to_string(), r(cx - 12., cy - 8., 24., 16.), if today || has { F::Semi } else { F::Reg }, 11., col, Al::C);
            if h.click { self.open_day((y, m, d)); }
        }
    }

    // ---------- reminders ----------
    fn has_notes(&self, k: &str) -> bool { self.cfg.notes.iter().any(|x| x.0 == k) }
    fn open_day(&mut self, d: (i32, u32, u32)) { self.day = Some(d); self.focus = Focus::Note; self.note_in.clear(); self.note_scroll = 0; self.busy = true; }
    fn close_day(&mut self) { self.day = None; if self.focus == Focus::Note { self.focus = Focus::Search; } self.note_in.clear(); self.busy = true; }
    fn add_note(&mut self) {
        let t: String = self.note_in.trim().to_string();
        if t.is_empty() { return }
        if let Some((y, m, d)) = self.day { self.cfg.notes.push((dkey(y, m, d), t)); self.note_in.clear(); self.acts.push(Act::Save); self.busy = true; }
    }
    fn day_title(&self, (y, m, d): (i32, u32, u32)) -> String {
        let n = self.now;
        let date = if y == n.y { format!("{} {}", d, MON[m as usize - 1]) } else { format!("{} {} {}", d, MON[m as usize - 1], y) };
        let (ty, tm, td) = shift_day((n.y, n.mo, n.d), 1);
        if (y, m, d) == (n.y, n.mo, n.d) { format!("Сегодня, {date}") }
        else if (y, m, d) == (ty, tm, td) { format!("Завтра, {date}") }
        else { format!("{}, {date}", WDF[weekday(y, m, d) as usize]) }
    }
    fn day_card(&mut self, a: R) {
        let Some(day) = self.day else { return };
        self.tile(a);
        let k = dkey(day.0, day.1, day.2);
        self.g.icon(icons::CALENDAR_DAYS, a.x + 23., a.y + 22., 16., ORANGE, 1.8, false);
        let t = self.day_title(day);
        self.g.text(&t, r(a.x + 39., a.y + 8., a.w - 128., 28.), F::Semi, 13.5, T1, Al::L);
        if self.rbtn("dnav", 0, icons::CHEVRON_LEFT, a.right() - 70., a.y + 22., 12., 14., T2) { self.open_day(shift_day(day, -1)); }
        if self.rbtn("dnav", 1, icons::CHEVRON_RIGHT, a.right() - 45., a.y + 22., 12., 14., T2) { self.open_day(shift_day(day, 1)); }
        if self.rbtn("dnav", 2, icons::X, a.right() - 20., a.y + 22., 12., 13., T2) { self.close_day(); return }
        // the list
        let list: Vec<(usize, String)> = self.cfg.notes.iter().enumerate().filter(|x| x.1 .0 == k).map(|x| (x.0, x.1 .1.clone())).collect();
        let v = r(a.x + 8., a.y + 42., a.w - 16., a.h - 92.);
        let rows = (v.h / 27.).floor() as usize;
        if self.live && self.inp.wheel != 0. && v.has(self.inp.m) && list.len() > rows { self.note_scroll = (self.note_scroll as i32 - self.inp.wheel.signum() as i32).clamp(0, (list.len() - rows) as i32) as usize; }
        self.note_scroll = self.note_scroll.min(list.len().saturating_sub(rows));
        if list.is_empty() {
            self.g.text("Тут пока пусто", r(v.x, v.y + 8., v.w, 20.), F::Med, 12.5, T2, Al::C);
            self.g.text("Впиши ниже, что нужно сделать", r(v.x, v.y + 27., v.w, 18.), F::Reg, 11.5, T3, Al::C);
        }
        let (mut del, mut edit) = (None, None);
        for (j, (i, s)) in list.iter().enumerate().skip(self.note_scroll).take(rows) {
            let row = r(v.x, v.y + 27. * (j - self.note_scroll) as f32, v.w, 26.);
            let h = self.hit(id("nt", *i) ^ id(s, 0), row);
            self.g.rrect(row, 10., white(0.07 * h.h));
            self.g.circle(row.x + 12., row.cy(), 3.2, ORANGE);
            let x = r(row.right() - 26., row.y, 26., 26.); let on_x = h.over && x.has(self.inp.m);
            self.g.text(s, r(row.x + 24., row.y, row.w - 24. - 26. * h.h.max(0.01).ceil(), row.h), F::Reg, 12.5, T1, Al::L);
            if h.h > 0.05 { self.g.icon(icons::X, x.cx(), x.cy(), 12., T1.a(h.h * if on_x { 1. } else { 0.45 }), 1.8, false); }
            if h.click { if on_x { del = Some(*i) } else { edit = Some(*i) } }
        }
        if list.len() > rows {
            let more = list.len() - rows - self.note_scroll;
            if more > 0 { self.g.text(&format!("ещё {more} ↓"), r(v.right() - 80., v.bottom() - 4., 74., 14.), F::Med, 10.5, T3, Al::R); }
        }
        if let Some(i) = edit { let (_, t) = self.cfg.notes.remove(i); self.note_in = t; self.focus = Focus::Note; self.acts.push(Act::Save); self.busy = true; }
        if let Some(i) = del { self.cfg.notes.remove(i); self.acts.push(Act::Save); self.busy = true; }
        // new reminder
        let inp = r(a.x + 10., a.bottom() - 44., a.w - 20. - 42., 34.);
        self.input("note", inp, Focus::Note, "Что нужно сделать в этот день", Some(icons::BELL));
        let ok = !self.note_in.trim().is_empty();
        let b = r(a.right() - 10. - 34., a.bottom() - 44., 34., 34.);
        let h = self.hit(id("nadd", 0), b);
        self.g.orb(b.cx(), b.cy(), 17. * (1. - 0.06 * h.p), if ok { ORANGE.a(0.9 + 0.1 * h.h) } else { white(0.10) }, KEY);
        self.g.icon(icons::PLUS, b.cx(), b.cy(), 16., if ok { rgb(0x16120A) } else { T3 }, 2.2, false);
        if h.click && ok { self.add_note(); self.focus = Focus::Note; }
    }
    /// One desktop item: icon, name, open / right-click / drag-out.
    fn cell(&mut self, n: &'static str, i: usize, it: &Item, a: R, isz: f32, lines: i32, sel: bool) {
        let h = self.hit(id(n, i) ^ id(&it.path, 0), a);
        self.pop(a.inset(2.), 16., 0.12, h.h.max(if sel { 1. } else { 0. }));
        let k = isz * (1. + 0.05 * h.h - 0.10 * h.p);
        let cy = a.y + 8. + isz / 2.;
        let ic = match self.icons.get(&it.path) {
            Some(x) => Some(x.clone()),
            None => { self.icons.insert(it.path.clone(), None); if let Some(d) = &self.l.desk { let _ = d.send(desk::Cmd::Icon(it.path.clone(), (48. * self.g.s).ceil() as i32)); } None }
        };
        match ic.flatten() {
            Some(b) => { let sz = unsafe { b.GetSize() }; let th = it.thumb && (sz.width - sz.height).abs() > 1.; self.g.image(&b, r(a.cx() - k / 2. - if th { 5. } else { 0. }, cy - k / 2., k + if th { 10. } else { 0. }, k), if th { 7. } else if it.thumb { 3. } else { 0. }, false, 1.); }
            None => { self.g.glass(r(a.cx() - k / 2., cy - k / 2., k, k), 12., white(0.08), KEY); self.g.icon(cat_info(it.cat).1, a.cx(), cy, 20., T2, 1.7, false); }
        }
        let ty = a.y + 8. + isz + 5.;
        if lines == 1 { self.g.text(&it.name, r(a.x + 3., ty, a.w - 6., 15.), F::Reg, 11., T1, Al::C); }
        else { self.g.text2(&it.name, r(a.x + 5., ty, a.w - 10., 29.), F::Reg, 11., T1, Al::C, true); }
        if h.click && !self.no_click { self.launch(it.clone()); }
        if h.over && self.inp.rclick { self.acts.push(match n { "dock" => Act::DockMenu(it.path.clone()), _ => Act::Menu(it.path.clone()) }); }
        if h.held && !self.dragged && (self.inp.m.0 - self.inp.press_at.0).abs() + (self.inp.m.1 - self.inp.press_at.1).abs() > 9. && (n == "dock" || n == "shelf" || !it.path.starts_with("shell:")) { self.dragged = true; match n { "dock" => self.dock_drag = Some(it.path.clone()), "shelf" => self.shelf_drag = Some(it.path.clone()), _ => self.acts.push(Act::Drag(it.path.clone())) } }
    }
    fn do_scroll(&mut self, v: R, total: f32) {
        if self.live && v.has(self.inp.m) && self.inp.wheel != 0. { self.scroll.1 -= self.inp.wheel * 96.; self.busy = true; }
        self.scroll.1 = self.scroll.1.clamp(0., (total - v.h).max(0.));
        if total > v.h + 1. {
            let th = (v.h * v.h / total).max(28.); let y = v.y + (v.h - th) * (self.scroll.0 / (total - v.h)).clamp(0., 1.);
            self.g.rrect(r(v.right() + 5., y, 3., th), 1.5, white(0.22));
        }
    }
    fn edge(&self, a: R, v: R) -> f32 { sm(v.y - a.h * 0.75, v.y + 4., a.y).min(1. - sm(v.bottom() - a.h * 0.75, v.bottom() - 4., a.y)) }

    fn deskt(&mut self, b: R) {
        let all: Vec<Item> = self.desk.clone();
        let mut cats: Vec<(Cat, usize)> = vec![];
        for i in &all { match cats.iter_mut().find(|c| c.0 == i.cat) { Some(c) => c.1 += 1, None => cats.push((i.cat, 1)) } }
        cats.sort_by_key(|c| c.0);
        // groups
        let sw = 164.; let rows = cats.len() + 1; let rh = ((b.h - 40.) / rows as f32).min(32.);
        for i in 0..rows {
            let (c, n, ic, cnt) = if i == 0 { (None, "Всё", icons::LAYOUT_GRID, self.desk.len()) } else { let (c, k) = cats[i - 1]; let (n, ic) = cat_info(c); (Some(c), n, ic, k) };
            let a = r(b.x, b.y + rh * i as f32, sw, rh - 2.);
            let on = self.cat == c; let h = self.hit(id("cat", i), a);
            let s = self.ease(id("cats", i), if on { 1. } else { 0. }, 16.);
            self.pop(a, 11., 0.05 + 0.08 * s, s.max(h.h * 0.7));
            self.g.icon(ic, a.x + 18., a.cy(), 15., T1.a(mix(0.65, 1., s)), 1.8, false);
            self.g.text(n, r(a.x + 35., a.y, 94., a.h), F::Med, 12.5, T1.a(mix(0.85, 1., s)), Al::L);
            self.g.text(&cnt.to_string(), r(a.right() - 44., a.y, 34., a.h), F::Med, 11., T3, Al::R);
            if h.click { self.cat = c; self.scroll = (0., 0.); self.busy = true; }
        }
        let a = r(b.x, b.bottom() - 32., sw, 32.); let h = self.hit(id("hideic", 0), a);
        self.g.glass(a, 16., white(0.09 + 0.06 * h.h), KEY);
        self.g.icon(if self.icons_on { icons::EYE_OFF } else { icons::EYE }, a.x + 19., a.cy(), 15., T1, 1.8, false);
        self.g.text(if self.icons_on { "Убрать значки" } else { "Вернуть значки" }, r(a.x + 35., a.y, 124., a.h), F::Med, 12., T1, Al::L);
        if h.click { self.icons_on = !self.icons_on; self.acts.push(Act::Icons); }
        // items
        let v = r(b.x + sw + 14., b.y - 2., b.w - sw - 22., b.h + 20.);
        let cols = 6; let cw = v.w / cols as f32; let ch = 94.;
        let groups: Vec<(Cat, Vec<&Item>)> = cats.iter().filter(|c| self.cat.map(|x| x == c.0).unwrap_or(c.1 > 0)).map(|c| (c.0, all.iter().filter(|i| i.cat == c.0).collect())).collect();
        let total: f32 = groups.iter().map(|g| 30. + (g.1.len() as f32 / cols as f32).ceil() * ch).sum::<f32>() + 10.;
        self.do_scroll(v, total);
        let op = self.g.op;
        self.g.clip(v); self.clip = Some(v);
        let mut y = v.y - self.scroll.0;
        for (gi, (c, items)) in groups.iter().enumerate() {
            let hr = r(v.x + 6., y, v.w - 12., 28.);
            if hr.bottom() > v.y && hr.y < v.bottom() {
                self.g.op = op * self.edge(hr, v);
                self.g.text(cat_info(*c).0, hr, F::Semi, 13., T1, Al::L);
            }
            y += 30.;
            for (i, it) in items.iter().enumerate() {
                let a = r(v.x + cw * (i % cols) as f32, y + ch * (i / cols) as f32, cw, ch - 4.);
                if a.bottom() < v.y || a.y > v.bottom() { continue }
                self.g.op = op * self.edge(a, v);
                self.cell("it", gi * 10000 + i, it, a, 44., 2, false);
            }
            y += (items.len() as f32 / cols as f32).ceil() * ch;
        }
        self.clip = None; self.g.unclip(); self.g.op = op;
    }
    fn found(&mut self, b: R) {
        let v = r(b.x, b.y - 2., b.w - 8., b.h + 20.); let cols = 8; let cw = v.w / cols as f32; let ch = 94.;
        let items = self.results.clone();
        if items.is_empty() {
            self.g.icon(icons::SEARCH, b.cx(), b.cy() - 34., 34., T3, 2., false);
            self.g.text("Ничего не нашлось", r(b.x, b.cy() - 6., b.w, 22.), F::Semi, 14.5, T1, Al::C);
            self.g.text("Ищу по рабочему столу и установленным программам", r(b.x, b.cy() + 16., b.w, 18.), F::Reg, 12.5, T2, Al::C);
            return;
        }
        self.do_scroll(v, (items.len() as f32 / cols as f32).ceil() * ch + 10.);
        let op = self.g.op; self.g.clip(v); self.clip = Some(v);
        for (i, it) in items.iter().enumerate() {
            let a = r(v.x + cw * (i % cols) as f32, v.y - self.scroll.0 + ch * (i / cols) as f32, cw, ch - 4.);
            if a.bottom() < v.y || a.y > v.bottom() { continue }
            self.g.op = op * self.edge(a, v);
            self.cell("fd", i, it, a, 44., 2, i == self.sel);
        }
        self.clip = None; self.g.unclip(); self.g.op = op;
    }

    // ---------- drag and drop ----------
    /// Which half of the drop area the pointer is over: 0 home panel, 1 shelf.
    /// The zones offered while files are held over the closed capsule: 0 home, 1 shelf, 2 a friend.
    fn zones(&self) -> Vec<usize> { let mut v = vec![0, 1]; if !self.friends.is_empty() { v.push(2); } v }
    /// Which zone (by kind, as in `zones`) is under the pointer.
    pub fn drop_zone(&self) -> usize {
        let z = self.zones();
        if self.open { return if self.inp.m.0 < WW / 2. { 0 } else { 1 } }
        let rc = self.rect();
        z[(((self.inp.m.0 - rc.x) / (rc.w / z.len() as f32)).floor().clamp(0., z.len() as f32 - 1.)) as usize]
    }
    pub fn over_tab(&self, t: Tab) -> bool { self.open && self.tab_rects[t as usize].inset(-6.).has(self.inp.m) }
    fn shelf_rows(&self) -> usize { (self.cfg.shelf.len() + 7) / 8 }
    /// Puts links on the shelf, at the drop point when it is over the grid; ones already there move.
    pub fn shelf_add(&mut self, v: Vec<String>) -> usize {
        let (g, cw, ch) = self.grid; let n = v.len();
        let mut at = 0;
        if self.open && self.tab == Tab::Shelf && g.w > 0. && g.has(self.inp.m) {
            let (c, l) = (((self.inp.m.0 - g.x) / cw) as usize, ((self.inp.m.1 - g.y + self.scroll.0) / ch) as usize);
            at = (l * 8 + c.min(7)).min(self.cfg.shelf.len());
        }
        for p in v.into_iter().rev() {
            if let Some(i) = self.cfg.shelf.iter().position(|x| x.eq_ignore_ascii_case(&p)) { self.cfg.shelf.remove(i); if i < at { at -= 1; } }
            at = at.min(self.cfg.shelf.len());
            self.cfg.shelf.insert(at, p);
        }
        self.acts.push(Act::Save); self.busy = true;
        n
    }
    pub fn unshelf(&mut self, p: &str) { self.cfg.shelf.retain(|x| !x.eq_ignore_ascii_case(p)); self.acts.push(Act::Save); self.busy = true; }
    fn shelf(&mut self, b: R) {
        let n = self.cfg.shelf.len();
        self.g.text("Полка", r(b.x + 6., b.y, 220., 30.), F::Semi, 14., T1, Al::L);
        // buttons on the right
        let kt = if self.keep { "Закреплён на экране" } else { "Не закрывать" };
        let kw = self.g.width(kt, F::Med, 12.) + 44.; let a = r(b.right() - kw, b.y, kw, 30.); let h = self.hit(id("keep", 0), a);
        let k = self.ease(id("keep", 1), if self.keep { 1. } else { 0. }, 16.);
        self.g.glass(a, 15., mixc(white(0.10 + 0.07 * h.h), white(0.92), k), KEY);
        let c = mixc(T1, rgb(0x15161A), k);
        self.g.icon(if self.keep { icons::PIN_OFF } else { icons::PIN }, a.x + 18., a.cy(), 14., c, 1.8, false); self.g.text(kt, r(a.x + 31., a.y, kw - 36., a.h), F::Med, 12., c, Al::L);
        if h.click { self.keep = !self.keep; self.busy = true; }
        let mut x = a.x;
        for (i, (t, ic)) in [("Папку", icons::FOLDER_PLUS), ("Файл", icons::FILE_TEXT)].into_iter().enumerate() {
            let aw = self.g.width(t, F::Med, 12.) + 44.; let a = r(x - aw - 8., b.y, aw, 30.); x = a.x; let h = self.hit(id("addsh", i), a);
            self.g.glass(a, 15., white(0.10 + 0.07 * h.h), KEY); self.g.icon(ic, a.x + 18., a.cy(), 15., T1, 1.8, false); self.g.text(t, r(a.x + 31., a.y, aw - 36., a.h), F::Med, 12., T1, Al::L);
            if h.click { self.acts.push(Act::PickShelf(i == 0)); }
        }
        let v = r(b.x, b.y + 38., b.w - 8., self.h.t - 60. - 38.);
        let dz = self.ease(id("pdz", 0), if self.dropping { 1. } else { 0. }, 16.);
        if dz > 0.01 { let a = r(b.x, b.y + 38., b.w, b.h - 38.); self.g.rrect(a, 22., rgb(0x64D2FF).a(0.12 * dz)); self.g.rline(a, 22., rgb(0x64D2FF).a(0.9 * dz), 1.5); }
        self.grid = (v, v.w / 8., 94.);
        if n == 0 {
            let y = v.y + 18.;
            self.g.icon(icons::INBOX, b.cx(), y + 34., 40., mixc(T3, rgb(0x64D2FF), dz), 2.2, false);
            self.g.text(if self.dropping { "Отпускай, положу на полку" } else { "Тут будут быстрые ссылки на папки и файлы" }, r(b.x, y + 66., b.w, 24.), F::Semi, 14.5, T1, Al::C);
            self.g.text("Возьми папку или файл мышкой и поднеси к верхнему краю экрана, остров выедет сам", r(b.x, y + 92., b.w, 18.), F::Reg, 12.5, T2, Al::C);
            self.g.text("Сами они останутся на своём месте, а ссылка — на полке, пока не уберёшь", r(b.x, y + 112., b.w, 18.), F::Reg, 12.5, T2, Al::C);
            return;
        }
        let (cw, ch) = (v.w / 8., 94.);
        self.do_scroll(v, self.shelf_rows() as f32 * ch + 14.);
        let op = self.g.op; self.g.clip(v); self.clip = Some(v);
        // dragging a link inside the grid changes the order, the rest make room
        if self.shelf_drag.is_some() && !self.inp.down { self.shelf_drag = None; self.acts.push(Act::Save); self.busy = true; }
        if let Some(p) = self.shelf_drag.clone() {
            let m = self.inp.m;
            let c = (((m.0 - v.x) / cw).max(0.) as usize).min(7); let l = ((m.1 - v.y + self.scroll.0) / ch).max(0.) as usize;
            let to = (l * 8 + c).min(n - 1);
            if let Some(i) = self.cfg.shelf.iter().position(|x| *x == p) { if i != to { let e = self.cfg.shelf.remove(i); self.cfg.shelf.insert(to, e); self.busy = true; } }
        }
        let mut del = None;
        for (i, p) in self.cfg.shelf.clone().into_iter().enumerate() {
            let mine = self.shelf_drag.as_ref() == Some(&p);
            let px = self.ease(id(&p, 8), cw * (i % 8) as f32, 16.); let py = self.ease(id(&p, 9), ch * (i / 8) as f32, 16.);
            let mut a = r(v.x + px, v.y + 2. - self.scroll.0 + py, cw, ch - 4.);
            if mine { a.x = (self.inp.m.0 - cw / 2.).clamp(v.x, v.right() - cw); a.y = (self.inp.m.1 - 36.).clamp(v.y - 6., v.bottom() - ch + 12.); }
            if a.bottom() < v.y || a.y > v.bottom() { continue }
            self.g.op = op * if mine { 0.85 } else { self.edge(a, v) };
            let x = r(a.right() - 27., a.y + 4., 22., 22.);
            self.no_click = x.has(self.inp.m) && self.live;
            let mut it = desk::shelf_item(&p); let t = it.thumb; it = desk::pin_item(&it.name, &p); it.thumb = t;
            self.cell("shelf", 0, &it, a, 44., 2, false);
            let over = self.live && self.inp.inside && a.has(self.inp.m) && v.has(self.inp.m);
            let hh = self.ease(id(&p, 7), if over { 1. } else { 0. }, 16.);
            if hh > 0.02 && self.shelf_drag.is_none() { self.g.circle(x.cx(), x.cy(), 9., mixc(rgb(0x2A2C33), rgb(0xFF453A), if self.no_click && over { 1. } else { 0. }).a(0.92 * hh)); self.g.icon(icons::X, x.cx(), x.cy(), 10.5, T1.a(hh), 1.8, false); }
            if self.no_click && over && self.inp.release && x.has(self.inp.press_at) && !self.dragged { del = Some(p.clone()); }
            self.no_click = false;
        }
        self.clip = None; self.g.unclip(); self.g.op = op;
        if let Some(p) = del { self.unshelf(&p); }
    }
    pub fn in_dock(&self, p: &str) -> bool { self.cfg.dock.as_ref().map(|d| d.iter().any(|x| x.1.eq_ignore_ascii_case(p))).unwrap_or(false) }
    /// Adds shortcuts to the home panel, at the drop point when it is over the panel.
    pub fn dock_add(&mut self, v: Vec<(String, String)>) {
        let d = self.dock_rect; let cw = (d.w - 16.) / 6.;
        let list = self.cfg.dock.get_or_insert_with(Vec::new);
        let mut at = list.len();
        if self.open && self.tab == Tab::Home && d.w > 0. && d.has(self.inp.m) { at = (((self.inp.m.0 - d.x - 8. + self.dock_off) / cw).max(0.) as usize).min(at); }
        for (name, p) in v.into_iter().rev() {
            let name = match list.iter().position(|x| x.1.eq_ignore_ascii_case(&p)) { Some(i) => { let o = list.remove(i); if i < at { at -= 1; } o.0 } None => name };
            at = at.min(list.len());
            list.insert(at, (name, p));
        }
        self.acts.push(Act::Save); self.busy = true;
    }
    pub fn undock(&mut self, p: &str) { if let Some(d) = self.cfg.dock.as_mut() { d.retain(|x| x.1 != p); } self.acts.push(Act::Save); self.busy = true; }
    fn dock(&mut self, d: R) {
        self.tile(d);
        self.dock_rect = d;
        let dz = self.ease(id("ddz", 0), if self.dropping && self.open && self.tab == Tab::Home { 1. } else { 0. }, 16.);
        if dz > 0.01 { self.g.rrect(d, 22., rgb(0x64D2FF).a(0.14 * dz)); self.g.rline(d, 22., rgb(0x64D2FF).a(0.9 * dz), 1.5); }
        let n = self.cfg.dock.as_ref().map(|x| x.len()).unwrap_or(0);
        let cw = (d.w - 16.) / 6.;
        let maxo = ((n as f32 + 1. - 6.) * cw).max(0.);
        if self.live && self.inp.wheel != 0. && d.has(self.inp.m) { self.dock_off = (self.dock_off - self.inp.wheel.signum() * cw).clamp(0., maxo); self.busy = true; }
        self.dock_off = self.dock_off.clamp(0., maxo);
        let off = self.ease(id("doff", 0), self.dock_off, 14.);
        // dragging inside the panel changes the order
        if self.dock_drag.is_some() && !self.inp.down { self.dock_drag = None; self.acts.push(Act::Save); self.busy = true; }
        if let Some(p) = self.dock_drag.clone() {
            let to = (((self.inp.m.0 - d.x - 8. + off) / cw).max(0.) as usize).min(n.saturating_sub(1));
            if let Some(v) = self.cfg.dock.as_mut() { if let Some(i) = v.iter().position(|x| x.1 == p) { if i != to { let e = v.remove(i); v.insert(to, e); self.busy = true; } } }
        }
        let inner = r(d.x + 4., d.y, d.w - 8., d.h);
        self.g.clip(inner); let pc = self.clip; self.clip = Some(inner);
        let mut del = None;
        for (i, (name, p)) in self.cfg.dock.clone().unwrap_or_default().into_iter().enumerate() {
            let mine = self.dock_drag.as_ref() == Some(&p);
            let px = self.ease(id(&p, 21), cw * i as f32, 16.);
            let mut a = r(d.x + 8. + px - off, d.y + 6., cw, 80.);
            if mine { a.x = (self.inp.m.0 - cw / 2.).clamp(d.x + 4., d.right() - cw - 4.); }
            if a.right() < d.x || a.x > d.right() { continue }
            let it = desk::pin_item(&name, &p);
            let x = r(a.cx() + 12., a.y + 1., 18., 18.);
            self.no_click = self.live && x.has(self.inp.m);
            let op = self.g.op; if mine { self.g.op = op * 0.85; }
            self.cell("dock", 0, &it, a, 40., 1, false);
            self.g.op = op;
            let over = self.live && self.inp.inside && a.has(self.inp.m) && inner.has(self.inp.m);
            let hh = self.ease(id(&p, 22), if over && self.dock_drag.is_none() { 1. } else { 0. }, 16.);
            if hh > 0.02 { self.g.circle(x.cx(), x.cy(), 8.5, mixc(rgb(0x2A2C33), rgb(0xFF453A), if self.no_click && over { 1. } else { 0. }).a(0.92 * hh)); self.g.icon(icons::X, x.cx(), x.cy(), 10., T1.a(hh), 1.8, false); }
            if self.no_click && over && self.inp.release && x.has(self.inp.press_at) && !self.dragged { del = Some(p.clone()); }
            self.no_click = false;
        }
        // the "+" slot always sits after the last one
        let a = r(d.x + 8. + cw * n as f32 - off, d.y + 6., cw, 80.);
        if a.x < d.right() {
            let h = self.hit(id("dplus", 0), a);
            let k = r(a.cx() - 20., a.y + 8., 40., 40.);
            self.g.glass(k, 12., white(0.04 + 0.09 * h.h), KEY);
            self.g.icon(icons::PLUS, k.cx(), k.cy(), 18. * (1. - 0.1 * h.p), T2.a(1. + 0.6 * h.h), 2., false);
            self.g.text("Добавить", r(a.x + 3., a.y + 53., a.w - 6., 15.), F::Reg, 11., T2, Al::C);
            if h.click { self.acts.push(Act::PickDock); }
            if n < 3 { let t = r(a.right() + 10., d.y + 24., d.right() - a.right() - 26., 44.); self.g.text2("Перетащи сюда любой ярлык, программу или папку. Убрать: крестик, порядок: просто тащи", t, F::Reg, 11.5, T3, Al::L, true); }
        }
        self.clip = pc; self.g.unclip();
        if maxo > 0. {
            // tiny page dots
            let pages = (maxo / cw).round() as i32 + 1; let cur = (off / cw).round() as i32;
            for i in 0..pages { let x = d.cx() + (i as f32 - (pages - 1) as f32 / 2.) * 9.; self.g.circle(x, d.bottom() - 6., 2.2, white(if i == cur { 0.7 } else { 0.22 })); }
        }
        if let Some(p) = del { self.undock(&p); }
    }

    /// Digits that stand still while they change: each one in a cell of its own.
    fn digits(&mut self, s: &str, cx: f32, cy: f32, size: f32, c: Col) {
        let (w, k) = (self.g.width("0", F::Disp, size).max(self.g.width("4", F::Disp, size)), self.g.width(":", F::Disp, size) + size * 0.05);
        let cell = |c: char| if c == ':' { k } else { w };
        let mut x = cx - s.chars().map(cell).sum::<f32>() / 2.;
        for ch in s.chars() { let cw = cell(ch); let up = if ch == ':' { size * 0.055 } else { 0. }; self.g.text(&ch.to_string(), r(x - 8., cy - size * 0.7 - up, cw + 16., size * 1.4), F::Disp, size, c, Al::C); x += cw; }
    }
    /// A round button that keeps going while it is held.
    fn step_btn(&mut self, n: &str, ic: Icon, cx: f32, cy: f32) -> bool {
        let k = id(n, 0); let q = 16.; let h = self.hit(k, r(cx - q, cy - q, q * 2., q * 2.));
        let q = q * (1. - 0.05 * h.p);
        self.g.orb(cx, cy, q, white(0.12 + 0.09 * h.h), KEY); self.g.icon(ic, cx, cy, 15., T1.a(0.85 + 0.15 * h.h), 1.9, false);
        let now = Instant::now();
        if h.over && self.inp.press { self.rep = Some((k, now + Duration::from_millis(380), 0)); return true }
        if h.held && h.over { if let Some((o, at, i)) = self.rep { if o == k { self.busy = true; if now >= at { self.rep = Some((k, now + Duration::from_millis(if i < 8 { 95 } else { 45 }), i + 1)); return true } } } }
        false
    }
    /// The timer: a glass ball with liquid in it. Its level is pulled to set the time; once started it runs out together with the time.
    fn timer(&mut self, t: R) {
        self.tile(t);
        let run = self.timer_end.is_some(); let left = self.timer_now();
        let paused = !run && (left - self.timer_total).abs() > 0.5;
        let edit = !run && !paused;
        let (cx, cy, rad) = (t.cx(), t.y + 86., 74.); let m = self.inp.m; let dt = self.dt;
        // where a level is on the screen, and the other way round (past the brim it goes on)
        let k = rad * BALL / BALL_COS; let y_of = |f: f32| cy - (f * (1. + BRIM) - 1.) * k; let f_of = |y: f32| ((cy - y) / k + 1.) / (1. + BRIM);
        // ---- the hand on the level
        let over = self.live && self.inp.inside && edit && (m.0 - cx).hypot(m.1 - cy) < rad;
        if over && self.inp.press {
            let y = y_of(self.ball.lv.v); self.ball.grab = Some(if (m.1 - y).abs() < 14. { y - m.1 } else { 0. }); self.ball.last = m;
            self.active = id("ball", 0); self.dragged = true;
        }
        let mut to = if run || paused { (left / self.timer_total.max(1.)).clamp(0., 1.) } else { Ball::level(self.cfg.timer_s as f32) };
        if let Some(o) = self.ball.grab {
            if !self.inp.down || !edit { self.ball.grab = None; self.ball.unsaved = true; }
            else {
                let f = f_of(m.1 + o);
                let s = if f < 1. { let s = 3600. * f.max(0.).powi(2); let q = if s < 60. { 10. } else if s < 300. { 30. } else if s < 1200. { 60. } else { 300. }; (s / q).round() * q }
                    else { 3600. + ((y_of(1.) - m.1 - o) / 5.).floor() * 300. };
                if (s as i32).max(10) != self.cfg.timer_s as i32 { self.set_secs(s as i32); }
                to = f.clamp(0., 1.);
                let d = (m.0 - self.ball.last.0, m.1 - self.ball.last.1); self.ball.last = m;
                self.ball.lean.d += (d.0 * 0.030 + d.1.abs() * 0.008 * (m.0 - cx).signum()).clamp(-0.8, 0.8); self.ball.stir = (self.ball.stir + (d.0.abs() + d.1.abs()) * 0.0011).min(0.045);
            }
        }
        let held = self.ball.grab.is_some();
        if over || held { self.cursor = 3; }
        if self.live && edit && self.inp.wheel != 0. && t.has(m) && !held {
            // a touchpad sends the wheel in small pieces
            self.ball.roll += self.inp.wheel; while self.ball.roll.abs() >= 0.99 { let u = self.ball.roll > 0.; self.nudge(u); self.ball.roll -= if u { 1. } else { -1. }; }
        }
        if self.ball.unsaved && !self.inp.down { self.ball.unsaved = false; self.acts.push(Act::Save); }
        // ---- the liquid: poured when the time jumps, at the hand while it is held, and otherwise simply running out
        let q = &mut self.ball;
        if q.seen + 2 < self.frame { q.lv = Spring::new(to, 0.6, 1.); q.lean = Spring::new(0., 0.86, 0.30); q.lean.d = 1.1 * self.dir; q.stir = 0.03; }
        q.seen = self.frame;
        if held { q.lv.set(to, 0.15, 1.); } else if (to - q.lv.t).abs() > 0.012 { let far = (to - q.lv.v).abs(); q.lv.set(to, 0.34 + 0.75 * far, 1.); q.stir = (q.stir + 0.05 * far.sqrt()).min(0.045); q.lean.d += 0.9 * far * if to > q.lv.v { 1. } else { -1. }; } else { q.lv.t = to; }
        let mut b = q.lv.step(dt, 0.0006); b |= q.lean.step(dt, 0.0012);
        q.stir *= (-dt * 1.7).exp(); if q.stir > 0.0022 { b = true; } else if !run { q.stir = 0.; }
        // while the time runs the surface is never quite still: slow enough to need few frames, and only when somebody may be looking
        let calm = if run { 0.0085 } else { 0. }; let amp = q.stir.max(calm);
        q.phase += dt * mix(1.3, 7.5, (q.stir / 0.03).min(1.));
        let lean = q.lean.v + if run { 0.022 * (self.t * 0.8).sin() } else { 0. };
        let liq = Liquid { fill: q.lv.v, lean, stir: amp, phase: q.phase, hover: 0., glow: 0. };
        if b { self.busy = true; } else if run && self.inp.inside { self.soon = Some(Instant::now() + Duration::from_millis(33)); }
        let hv = self.ease(id("ballh", 0), if over || held { 1. } else { 0. }, 12.); let glow = self.ease(id("ballg", 0), if paused { 0. } else { 1. }, 6.);
        let txt = mmss(if edit { self.cfg.timer_s as f64 } else { left.ceil() as f64 });
        self.digits(&txt, cx, cy, if txt.len() > 5 { 25. } else { 33. }, T1.a(mix(0.7, 1., glow)));
        self.g.ball(cx, cy, rad, ORANGE, Liquid { hover: hv, glow, ..liq });
        // ---- one row of buttons: less, start, more; once it runs the left one takes it back
        let y = t.bottom() - 14. - 16.; let sw = self.ease(id("tsw", 0), if edit { 0. } else { 1. }, 14.);
        let lx = t.x + 30.; let o = self.g.op;
        if self.step_btn("tless", if sw < 0.5 { MINUS } else { icons::ROTATE_CCW }, lx, y) { if edit { self.nudge(false); } else { self.timer_end = None; self.rep = None; self.set_secs(self.cfg.timer_s as i32); } }
        self.g.op = o;
        if self.step_btn("tmore", icons::PLUS, t.right() - 30., y) { if edit { self.nudge(true); } else { self.timer_total += 60.; self.timer_left += 60.; if let Some(e) = &mut self.timer_end { *e += Duration::from_secs(60); } self.busy = true; } }
        let a = r(t.x + 54., y - 16., t.w - 108., 32.); let h = self.hit(id("tgo", 0), a);
        self.g.glass(a, 16., white(0.17 + 0.09 * h.h), KEY);
        let s = if run { "Пауза" } else if paused { "Продолжить" } else { "Старт" }; let sz = if paused { 12.5 } else { 13. }; let w = self.g.width(s, F::Semi, sz); let x = a.cx() - (w + 16.) / 2.;
        if run { for k in [0., 5.5] { self.g.rrect(r(x + 0.5 + k, a.cy() - 5., 3., 10.), 1.2, ORANGE); } } else { self.g.icon(PLAY, x + 5., a.cy(), 14., ORANGE, 1.4, true); }
        self.g.text(s, r(x + 16., a.y, w + 6., a.h), F::Semi, sz, T1, Al::L);
        if h.click { if run { self.timer_left = left; self.timer_end = None; } else { self.timer_end = Some(Instant::now() + Duration::from_secs_f32(left)); } self.busy = true; }
    }
    /// A step up or down for the time that is being set.
    fn nudge(&mut self, up: bool) { self.ball.unsaved = true; self.set_secs(Ball::next(self.cfg.timer_s as i32, up)); }
    fn tools(&mut self, b: R) {
        self.timer(r(b.x, b.y, 220., 214.));
        // tasks
        let k = r(b.x + 232., b.y, 246., 214.); self.tile(k);
        self.input("task", r(k.x + 10., k.y + 10., k.w - 20., 32.), Focus::Task, "Новая задача", Some(icons::PLUS));
        if self.cfg.tasks.is_empty() { self.g.icon(icons::LIST_CHECKS, k.cx(), k.y + 106., 28., T3, 2., false); self.g.text("Запиши дело и нажми Enter", r(k.x, k.y + 128., k.w, 18.), F::Reg, 12.5, T2, Al::C); }
        let mut del = None; let mut tog = None;
        for (i, (s, d)) in self.cfg.tasks.clone().into_iter().take(6).enumerate() {
            let a = r(k.x + 8., k.y + 48. + 27. * i as f32, k.w - 16., 26.); let h = self.hit(id("tk", i), a);
            self.g.rrect(a, 10., white(0.07 * h.h));
            let t = self.ease(id("tkd", i), if d { 1. } else { 0. }, 18.);
            self.g.ring(a.x + 15., a.cy(), 7.5, 1.6, 0., T1, white(0.4)); if t > 0.02 { self.g.circle(a.x + 15., a.cy(), 8.3 * t, rgb(0x34C759)); if t > 0.5 { self.g.icon(icons::CHECK, a.x + 15., a.cy(), 11., white(1.), 1.8, false); } }
            self.g.text(&s, r(a.x + 31., a.y, a.w - 60., a.h), F::Reg, 12.5, T1.a(1. - 0.55 * t), Al::L);
            let x = r(a.right() - 26., a.y, 26., 26.); let on_x = h.over && x.has(self.inp.m);
            if h.h > 0.05 { self.g.icon(icons::X, x.cx(), x.cy(), 13., T1.a(h.h * if on_x { 1. } else { 0.45 }), 1.8, false); }
            if h.click { if on_x { del = Some(i) } else { tog = Some(i) } }
        }
        if let Some(i) = tog { self.cfg.tasks[i].1 ^= true; self.acts.push(Act::Save); self.busy = true; }
        if let Some(i) = del { self.cfg.tasks.remove(i); self.acts.push(Act::Save); self.busy = true; }
        // clipboard: the last three
        let c = r(b.x + 232., b.y + 226., 246., 120.); self.tile(c);
        self.g.text("Буфер обмена", r(c.x + 15., c.y + 6., 150., 24.), F::Semi, 13., T1, Al::L);
        if !self.clips.is_empty() { if self.rbtn("clr", 0, icons::TRASH_2, c.right() - 22., c.y + 18., 12., 13., T2) { self.clips.clear(); } }
        if self.clips.is_empty() { self.g.text("Скопированный текст будет тут", r(c.x, c.y + 54., c.w, 18.), F::Reg, 12., T2, Al::C); }
        for (i, s) in self.clips.clone().into_iter().take(3).enumerate() {
            let a = r(c.x + 8., c.y + 32. + 28. * i as f32, c.w - 16., 26.); let h = self.hit(id("cl", i), a);
            self.g.glass(a, 10., white(0.06 + 0.08 * h.h), KEY);
            let one: String = s.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(80).collect();
            self.g.text(&one, r(a.x + 10., a.y, a.w - 20. - 18. * h.h, a.h), F::Reg, 12., T1, Al::L);
            if h.h > 0.05 { self.g.icon(icons::COPY, a.right() - 14., a.cy(), 12., T1.a(h.h), 1.8, false); }
            if h.click { self.acts.push(Act::Copy(s)); self.set_open(false); self.toast(Toast::Info(icons::CHECK, "Скопировано".into()), 1.4); }
        }
        self.cleaner(r(b.x, b.y + 226., 220., 120.));
        self.calc(r(b.x + 490., b.y, 234., 346.));
    }
    /// Disk cleaning: what was found on the system drive, and one button.
    fn cleaner(&mut self, q: R) {
        self.tile(q);
        let stale = self.junk_at.map(|t| t.elapsed().as_secs() > 60).unwrap_or(true);
        if self.junk_busy == 0 && stale { self.junk_busy = 1; self.junk_at = Some(Instant::now()); self.acts.push(Act::Junk(None)); }
        self.g.icon(icons::TRASH_2, q.x + 24., q.y + 20., 15., rgb(0x64D2FF), 1.8, false);
        self.g.text("Очистка диска", r(q.x + 38., q.y + 8., 150., 24.), F::Semi, 13., T1, Al::L);
        let j = self.junk;
        if let Some(j) = j { if j.total > 0 { self.g.text(&format!("Свободно {} из {}", human(j.free), human(j.total)), r(q.x + 15., q.y + 30., q.w - 30., 16.), F::Reg, 11., T2, Al::L); } }
        match (self.junk_busy, j) {
            (2, _) => { self.g.text("Чищу…", r(q.x + 15., q.y + 52., q.w - 30., 20.), F::Med, 12.5, T1, Al::L); self.busy = true; }
            (_, None) => { self.g.text("Ищу мусор…", r(q.x + 15., q.y + 52., q.w - 30., 20.), F::Med, 12.5, T2, Al::L); }
            (_, Some(j)) => {
                self.g.text(&format!("Временные файлы · {}", human(j.temp)), r(q.x + 15., q.y + 46., q.w - 30., 18.), F::Reg, 12., T1, Al::L);
                // the Recycle Bin only when ticked: what is in it was put there by hand
                let a = r(q.x + 13., q.y + 64., q.w - 26., 20.); let h = self.hit(id("jbin", 0), a);
                let on = self.junk_bin;
                self.g.glass(r(a.x + 1., a.y + 3., 14., 14.), 4., if on { rgb(0x64D2FF) } else { white(0.12 + 0.1 * h.h) }, KEY);
                if on { self.g.icon(icons::CHECK, a.x + 8., a.y + 10., 11., rgb(0x0A0F14), 2.2, false); }
                self.g.text(&format!("и Корзина · {}", human(j.bin)), r(a.x + 22., a.y, a.w - 22., a.h), F::Reg, 12., if on { T1 } else { T2 }, Al::L);
                if h.click { self.junk_bin = !on; self.busy = true; }
            }
        }
        let n = j.map(|j| j.temp + if self.junk_bin { j.bin } else { 0 }).unwrap_or(0);
        let a = r(q.x + 10., q.bottom() - 32., q.w - 20., 24.);
        let can = self.junk_busy == 0 && n > 0;
        let h = self.hit(id("jgo", 0), a);
        let lbl = if let (Some(f), false) = (self.junk_freed, can) { if f > 0 { format!("Освобождено {}", human(f)) } else { "Уже чисто".into() } } else if n > 0 { format!("Очистить {}", human(n)) } else if j.is_some() { "Мусора нет".into() } else { "Очистить".into() };
        self.g.glass(a, 13., if can { rgb(0x64D2FF).a(0.85 + 0.15 * h.h) } else { white(0.08) }, KEY);
        self.g.text(&lbl, a, F::Semi, 12., if can { rgb(0x0A0F14) } else { T2 }, Al::C);
        if h.click && can { self.junk_busy = 2; self.junk_freed = None; self.acts.push(Act::Junk(Some(self.junk_bin))); self.busy = true; }
    }
    /// The calculator: a line that can be typed into, the answer under it, and the keys.
    fn calc(&mut self, q: R) {
        self.tile(q);
        let f = r(q.x + 12., q.y + 12., q.w - 24., 32.);
        self.input("calc", f, Focus::Calc, "12 × 3 + 15%", None);
        let shown = crate::calc::eval(&self.calc_in).map(crate::calc::show);
        let ra = r(q.x + 44., q.y + 50., q.w - 58., 36.);
        if let Some(s) = &shown {
            let size = if s.chars().count() > 11 { 17. } else { 24. };
            self.g.text(&format!("= {s}"), ra, F::Semi, size, T1, Al::R);
            if self.rbtn("calcc", 0, icons::COPY, q.x + 28., ra.cy(), 14., 14., T2) { self.calc_copy(); }
        }
        const KEYS: [&str; 20] = ["C", "⌫", "%", "÷", "7", "8", "9", "×", "4", "5", "6", "−", "1", "2", "3", "+", "( )", "0", ",", "="];
        let (top, gap) = (q.y + 96., 7.);
        let (w, h) = ((q.w - 24. - 3. * gap) / 4., (q.bottom() - 12. - top - 4. * gap) / 5.);
        let blue = rgb(0x64D2FF);
        for (i, k) in KEYS.iter().enumerate() {
            let a = r(q.x + 12. + (w + gap) * (i % 4) as f32, top + (h + gap) * (i / 4) as f32, w, h);
            let hh = self.hit(id("ck", i), a);
            let op = i % 4 == 3; let eq = i == 19; let fun = i < 3;
            let bg = if eq { blue.a(0.85 + 0.15 * hh.h) } else if op { blue.a(0.20 + 0.12 * hh.h) } else if fun { white(0.13 + 0.08 * hh.h) } else { white(0.07 + 0.08 * hh.h) };
            let a2 = a.inset(1.5 * hh.p);
            self.g.glass(a2, 12., bg, KEY);
            let col = if eq { rgb(0x0A0F14) } else if op { blue } else if i == 0 { rgb(0xFF9F0A) } else { T1 };
            if *k == "⌫" { self.g.icon(icons::ARROW_LEFT, a2.cx(), a2.cy(), 18., col, 2., false); } else { self.g.text(k, a2, if op || eq { F::Semi } else { F::Med }, if op || eq { 19. } else { 16. }, col, Al::C); }
            if hh.click { self.calc_key(k); }
        }
    }
    /// One key of the calculator.
    fn calc_key(&mut self, k: &str) {
        let s = &mut self.calc_in;
        let done = std::mem::take(&mut self.calc_done);
        let last = s.trim_end().chars().last();
        let is_op = |c: char| "+−-×÷*/".contains(c);
        match k {
            "C" => s.clear(),
            "⌫" => { let t = s.trim_end().to_string(); let mut c: Vec<char> = t.chars().collect(); c.pop(); *s = c.into_iter().collect::<String>().trim_end().to_string(); }
            "=" => { if let Some(v) = crate::calc::eval(s) { *s = crate::calc::plain(v); self.calc_done = true; } }
            "+" | "−" | "×" | "÷" => {
                // a second sign in a row replaces the first; a minus may start a number
                if last.map(is_op).unwrap_or(false) { let t = s.trim_end(); *s = t[..t.len() - last.unwrap().len_utf8()].trim_end().to_string(); }
                if !s.is_empty() || k == "−" { if !s.is_empty() { s.push(' '); } s.push_str(k); s.push(' '); }
            }
            "( )" => {
                let open = s.matches('(').count() > s.matches(')').count();
                let after_value = last.map(|c| c.is_ascii_digit() || c == ')' || c == '%').unwrap_or(false);
                if open && after_value { s.push(')'); } else { if done { s.clear(); } s.push('('); }
            }
            "%" => if last.map(|c| c.is_ascii_digit() || c == ')').unwrap_or(false) { s.push('%'); },
            "," => { if done { s.clear(); } let tail: String = s.chars().rev().take_while(|c| c.is_ascii_digit() || *c == ',').collect(); if !tail.contains(',') { if tail.is_empty() { s.push('0'); } s.push(','); } }
            d => { if done { s.clear(); } s.push_str(d); }
        }
        self.focus = Focus::Calc; self.ed.foc = None; self.busy = true;
    }
    pub fn demo_calc(&mut self, s: &str) { self.calc_in = s.into(); self.focus = Focus::Calc; self.ed.foc = None; }
    pub fn demo_junk(&mut self, j: crate::clean::Junk) { self.junk = Some(j); self.junk_at = Some(Instant::now()); self.junk_busy = 0; }
    /// The copy button: the answer goes to the clipboard.
    fn calc_copy(&mut self) {
        let Some(v) = crate::calc::eval(&self.calc_in) else { return };
        self.acts.push(Act::Copy(crate::calc::plain(v)));
        self.toast(Toast::Info(icons::CHECK, "Скопировано".into()), 1.2);
        self.busy = true;
    }
    fn set_secs(&mut self, s: i32) { let s = s.clamp(10, 180 * 60) as u32; self.cfg.timer_s = s; self.timer_total = s as f32; self.timer_left = self.timer_total; self.busy = true; }

    fn settings(&mut self, b: R) {
        let l = r(b.x, b.y, 372., 361.); self.tile(l);
        let rows: [(&'static str, &str, &str, bool); 8] = [
            ("s0", "Запускать вместе с Windows", "Остров появится сразу после входа", self.autostart),
            ("s1", "Прятать под край экрана", "Сам остров спрятан, пока не нужен", self.cfg.autohide),
            ("s5", "Выезжать от мыши", if self.cfg.mouse { "Когда мышь задержится у верхнего края" } else { "Выключено: открывается только по Alt + Q" }, self.cfg.mouse),
            ("s2", "Показывать раскладку", "Подсказка RU / EN / FR при переключении", self.cfg.lang),
            ("s3", "Виден на скриншотах и записи", "Но стекло станет без размытия", self.cfg.visible),
            ("s4", "Значки на рабочем столе", "Сами файлы остаются на своих местах", self.icons_on),
            ("s6", "Контейнер встряхиванием", "Зажми файлы и потряси мышью вбок", self.cfg.shake),
            ("s7", "Звуки", "Тихие звуки: открытие, готово, друзья", self.cfg.sounds)];
        for (i, (n, t, s, on)) in rows.into_iter().enumerate() {
            let y = l.y + 6. + 44. * i as f32;
            // the mouse switch only matters while the island hides
            let dim = if i == 2 && !self.cfg.autohide { 0.45 } else { 1. };
            self.g.text(t, r(l.x + 16., y + 3., 280., 20.), F::Med, 13.5, T1.a(dim), Al::L); self.g.text(s, r(l.x + 16., y + 20., 290., 17.), F::Reg, 11.5, T2.a(dim), Al::L);
            if i > 0 { self.g.rect(r(l.x + 16., y, l.w - 32., 1.), white(0.07)); }
            if self.toggle(n, l.right() - 62., y + 7., on) {
                match i { 0 => { self.autostart = !on; self.acts.push(Act::Autostart(!on)) } 1 => self.cfg.autohide = !on, 2 => self.cfg.mouse = !on, 3 => self.cfg.lang = !on, 4 => { self.cfg.visible = !on; self.acts.push(Act::Capture) } 5 => { self.icons_on = !on; self.acts.push(Act::Icons) } 6 => self.cfg.shake = !on, _ => { self.cfg.sounds = !on; if !on { self.acts.push(Act::Sfx(crate::sfx::Sfx::Tick)); } } }
                self.acts.push(Act::Save); self.busy = true;
            }
        }
        let c = r(b.x + 384., b.y, 340., 88.); self.tile(c);
        self.g.text("Город для погоды", r(c.x + 16., c.y + 10., 200., 20.), F::Med, 13.5, T1, Al::L);
        self.input("city", r(c.x + 14., c.y + 40., c.w - 14. - 108., 34.), Focus::City, "Например, Лион", Some(icons::MAP_PIN));
        let a = r(c.right() - 100., c.y + 40., 86., 34.); let h = self.hit(id("cok", 0), a);
        self.g.glass(a, 17., T1.a(0.88 + 0.12 * h.h), KEY); self.g.text("Готово", a, F::Semi, 13., rgb(0x15161A), Al::C); if h.click { self.set_city(); }
        if !self.cfg.city.is_empty() { let s = if self.weather.ok { format!("{}, {}", self.weather.city, deg(self.weather.temp)) } else { self.weather.err.split(": ").next().unwrap_or("").to_string() }; self.g.text(&s, r(c.right() - 176., c.y + 10., 160., 20.), F::Reg, 12., T2, Al::R); }
        let g = r(b.x + 384., b.y + 100., 340., 118.); self.tile(g);
        self.g.text("Плотность стекла", r(g.x + 16., g.y + 10., 200., 20.), F::Med, 13.5, T1, Al::L);
        self.g.icon(icons::DROPLET, g.x + 25., g.y + 50., 15., T2, 1.8, false);
        let (v, up) = self.slider("tint", r(g.x + 46., g.y + 47., g.w - 66., 6.), self.cfg.tint, T1);
        self.g.text(&format!("{} %", (self.cfg.tint * 100.).round() as i32), r(g.right() - 76., g.y + 10., 60., 20.), F::Semi, 12.5, T2, Al::R);
        if let Some(v) = v { self.cfg.tint = v; } if up { self.acts.push(Act::Save); }
        self.g.rect(r(g.x + 16., g.y + 71., g.w - 32., 1.), white(0.07));
        self.g.text("Волна между вкладками", r(g.x + 16., g.y + 76., 240., 20.), F::Med, 13.5, T1, Al::L); self.g.text("Жидкое стекло при переключении", r(g.x + 16., g.y + 93., 250., 17.), F::Reg, 11.5, T2, Al::L);
        if self.toggle("wave", g.right() - 62., g.y + 80., self.cfg.wave) { self.cfg.wave ^= true; self.acts.push(Act::Save); self.busy = true; }
        let k = r(b.x + 384., b.y + 230., 340., 131.); self.tile(k);
        // Capsule's keys: a click on one, then the new keys (Esc — keep, Backspace — turn off)
        let blue = rgb(0x64D2FF);
        self.g.text("Горячие клавиши", r(k.x + 16., k.y + 10., 220., 20.), F::Med, 13.5, T1, Al::L);
        self.g.text("нажми, чтобы поменять", r(k.x + 16., k.y + 29., 220., 16.), F::Reg, 11.5, T2, Al::L);
        for i in 0..2 {
            let y = k.y + 59. + 33. * i as f32; let kr = r(k.x + 16., y, 112., 24.);
            let h = self.hit(id("hk", i), kr); let on = self.catching == Some(i);
            let pulse = if on { 0.5 + 0.5 * (self.t * 5.).sin().abs() } else { 0. };
            self.g.glass(kr, 8., if on { blue.a(0.18 + 0.14 * pulse) } else { white(0.12 + 0.08 * h.h) }, KEY);
            if on { self.g.rline(kr, 8., blue.a(0.8), 1.2); self.busy = true; }
            let t = if on { "нажми клавиши…".to_string() } else { crate::keys::label(self.cfg.keys[i]) };
            self.g.text(&t, kr.inset(4.), F::Med, 11.5, if on { blue } else { T1 }, Al::C);
            let name = if on { "Esc — отмена · ⌫ — выключить" } else { crate::keys::NAMES[i] };
            self.g.text(name, r(k.x + 138., y, 190., 24.), F::Reg, 12., if on { blue } else { T2 }, Al::L);
            if h.click { let a = if on { None } else { Some(i) }; self.catching = a; self.acts.push(Act::CatchKey(a)); }
        }
        // updates
        let u = r(b.x, b.y + 373., 372., 54.); self.tile(u);
        let blue = rgb(0x64D2FF);
        self.g.icon(icons::ARROW_DOWN, u.x + 26., u.cy(), 17., if self.upd_st == 3 { blue } else { T2 }, 1.9, false);
        let ver = env!("CARGO_PKG_VERSION");
        let (t, s): (String, String) = match self.upd_st {
            1 => (format!("Capsule {ver}"), "Проверяю обновления…".into()),
            2 => (format!("Capsule {ver}"), "Это последняя версия".into()),
            3 => (format!("Вышла версия {}", self.upd.as_ref().map(|x| x.0.as_str()).unwrap_or("")), format!("сейчас стоит {ver}")),
            4 => ("Скачиваю обновление".into(), format!("{} %", (self.upd_p * 100.).round() as i32)),
            5 => ("Ставлю обновление".into(), "Capsule сейчас перезапустится".into()),
            6 => (format!("Capsule {ver}"), self.upd_err.clone()),
            _ => (format!("Capsule {ver}"), "Обновления проверяются сами".into()),
        };
        self.g.text(&t, r(u.x + 46., u.y + 8., 200., 20.), F::Med, 13.5, if self.upd_st == 3 { blue } else { T1 }, Al::L);
        self.g.text(&s, r(u.x + 46., u.y + 27., 200., 18.), F::Reg, 11.5, T2, Al::L);
        if self.upd_st == 4 { let pb = r(u.x + 46., u.bottom() - 8., u.w - 62., 3.); self.g.rrect(pb, 1.5, white(0.14)); self.g.rrect(r(pb.x, pb.y, pb.w * self.upd_p, 3.), 1.5, blue); }
        let (lbl, on) = match self.upd_st { 3 => ("Обновить", true), 1 | 4 | 5 => ("", false), 6 => ("Ещё раз", true), _ => ("Проверить", true) };
        if on {
            let a = r(u.right() - 110., u.cy() - 15., 96., 30.); let h = self.hit(id("upd", 0), a);
            if self.upd_st == 3 { self.g.glass(a, 15., T1.a(0.88 + 0.12 * h.h), KEY); self.g.text(lbl, a, F::Semi, 12.5, rgb(0x15161A), Al::C); }
            else { self.g.glass(a, 15., white(0.12 + 0.08 * h.h), KEY); self.g.text(lbl, a, F::Med, 12.5, T1, Al::C); }
            if h.click {
                if self.upd_st == 3 { if let Some((_, url, sha)) = self.upd.clone() { self.upd_st = 4; self.upd_p = 0.; self.acts.push(Act::Update(url, sha)); } }
                else { self.upd_st = 1; self.acts.push(Act::UpdCheck); }
                self.busy = true;
            }
        }
        // about: one row, level with the update tile
        let o = r(b.x + 384., b.y + 373., 340., 54.); self.tile(o);
        self.g.text("Открытый проект", r(o.x + 16., o.y + 8., 150., 20.), F::Med, 13.5, T1, Al::L);
        self.g.text("код и версии на GitHub", r(o.x + 16., o.y + 27., 150., 18.), F::Reg, 11.5, T2, Al::L);
        for (i, (n, t)) in [("repo", "GitHub"), ("tips", "Подсказки")].into_iter().enumerate() {
            let a = r(o.right() - 186. + 92. * i as f32, o.cy() - 15., 84., 30.); let h = self.hit(id(n, 0), a);
            self.g.glass(a, 15., white(0.12 + 0.08 * h.h), KEY); self.g.text(t, a, F::Med, 12., T1, Al::C);
            if h.click { if i == 0 { self.acts.push(Act::Repo); } else { self.set_open(false); self.tour_start(); } }
        }
    }

    /// Fills the app with made-up data and renders one state (self-check mode).
    pub fn demo_settle(&mut self) { for _ in 0..400 { let d = 0.03; for s in [&mut self.w, &mut self.h, &mut self.y, &mut self.ot, &mut self.tt, &mut self.pk, &mut self.bub, &mut self.tst, &mut self.drop_t] { s.step(d, 0.001); } } }
    pub fn demo_mouse(&mut self, x: f32, y: f32) { self.inp.m = (x, y); self.inp.inside = true; }
    pub fn demo_media(&mut self, peek: bool) { self.peek = peek; self.inp.inside = peek; self.peak = 0.6; for i in 0..5 { self.bars[i] = [0.5, 0.95, 0.65, 0.8, 0.35][i]; } }
    pub fn demo_timer(&mut self, left: f32) { self.timer_total = 1500.; self.timer_end = Some(Instant::now() + Duration::from_secs_f32(left)); }
    pub fn demo_day(&mut self, d: (i32, u32, u32)) { self.open_day(d); }
    /// The timer's liquid at rest where it belongs.
    pub fn demo_still(&mut self) { self.ball.seen = 0; self.dir = 0.; let _ = self.frame(0.001); self.ball.stir = 0.; self.ball.lean = Spring::new(0., 0.86, 0.30); }
    pub fn demo_pause(&mut self) { self.timer_left = self.timer_now(); self.timer_end = None; }
    pub fn demo_start(&mut self) { self.timer_end = Some(Instant::now() + Duration::from_secs_f32(self.timer_left)); }
    pub fn demo_secs(&mut self, s: i32) { self.timer_end = None; self.set_secs(s); }
    pub fn demo_search(&mut self, s: &str) { self.search = s.into(); self.refilter(); }
}

/// Russian letters as the Latin keys they sit on.
fn keys(s: &str) -> String {
    const E: &str = "qwertyuiop[]asdfghjkl;'zxcvbnm,.`"; const R: &str = "йцукенгшщзхъфывапролджэячсмитьбюё";
    s.chars().map(|c| R.chars().position(|x| x == c).and_then(|i| E.chars().nth(i)).unwrap_or(c)).collect()
}
impl App {
    pub fn show_shelf(&mut self) { self.go(Tab::Shelf); self.busy = true; }
    /// Swap in a fresh graphics device after a driver reset or monitor change.
    pub fn renew(&mut self, g: Gfx) { self.g = g; self.icons.clear(); self.art = self.art_px.as_ref().and_then(|a| self.g.bitmap(a.0, a.1, &a.2)); self.back_dirty = true; self.busy = true; }
}
