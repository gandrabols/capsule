//! The looks of Capsule. A theme is a palette for the pill and one for the open panel, a set of fonts, the shape of
//! tiles and buttons, a background, and which arrangement the home tab has (homes.rs draws those).
use crate::gfx::*;

/// Which home tab, header and pill: each theme has its own.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Home { Glass, Graphite, Terminal, Chrono, Radio, Poster, Pearl }
/// The drawing a theme comes from: size of its panel, how much smaller it is on screen, where the content of the other
/// tabs lies in it (left, top, right, bottom margins), and whether the panel keeps one height on all tabs.
#[derive(Clone, Copy)]
pub struct Lay { pub w: f32, pub h: f32, pub k: f32, pub m: [f32; 4], pub fixed: bool, /// width and height of the pill with a song in it
    pub pill: (f32, f32) }
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Tile { /// a faint sheet of ink
    Soft, /// a colour of its own, maybe with a soft shadow
    Solid(u32, f32), /// only an outline
    Line }

pub struct Theme {
    pub key: &'static str, pub name: &'static str, pub about: &'static str,
    /// None: real glass with the screen behind it; otherwise the solid colour
    pub pill_bg: Option<u32>, pub pill: Pal, pub bg: Option<u32>, pub pal: Pal,
    pub rad: f32, pub pill_rad: f32, pub tile: Tile, pub tile_rad: f32, pub tile_line: f32, pub round: f32,
    pub fonts: Fonts, pub home: Home, pub lay: Lay,
    /// the colour of the cover is used for accents; a painted background
    pub album: bool, pub art: bool,
}
impl Theme {
    pub fn glassy(&self) -> bool { self.pill_bg.is_none() || self.bg.is_none() }
}

const fn dark(ink: u32, paper: u32, acc: u32, acc_ink: u32, warm: u32) -> Pal { Pal { ink, paper, acc, acc_ink, warm, warm_ink: 0x16120B, ok: 0x35C75A, bad: 0xFF5A4E, fill: 1., lift: 0.04, light: false, mono: false } }
const fn light(ink: u32, paper: u32, acc: u32, acc_ink: u32, warm: u32) -> Pal { Pal { ink, paper, acc, acc_ink, warm, warm_ink: 0xFFFFFE, ok: 0x1F7D3A, bad: 0xB3261E, fill: 0.72, lift: 0.45, light: true, mono: false } }
const fn fonts(id: u8, r: &'static str, m: &'static str, s: &'static str, d: &'static str, x: &'static str, k: f32, kd: f32) -> Fonts { Fonts { id, fam: [r, m, s, d, x], k, kd } }

const F_GRAPH: Fonts = fonts(1, "ItR", "ItM", "ItS", "JbM", "ItL", 1.02, 0.9);
const F_TERM: Fonts = fonts(4, "JbR", "JbM", "JbS", "JbX", "JbX", 0.88, 0.9);
const F_CHRONO: Fonts = fonts(6, "JoR", "JoM", "JoS", "JoL", "JoL", 1.08, 1.1);
const F_RADIO: Fonts = fonts(8, "GoR", "GoM", "GoS", "HjM", "HjR", 0.97, 1.3);
const F_POSTER: Fonts = fonts(9, "ItM", "ItS", "ItB", "ItX", "ItX", 1.01, 1.);
const F_PEARL: Fonts = fonts(10, "OnR", "OnM", "OnS", "OnL", "OnL", 0.99, 1.04);

pub static FONT_FILES: [&[u8]; 23] = [
    include_bytes!("../assets/themes/ItL.ttf"),
    include_bytes!("../assets/themes/ItR.ttf"),
    include_bytes!("../assets/themes/ItM.ttf"),
    include_bytes!("../assets/themes/ItS.ttf"),
    include_bytes!("../assets/themes/ItB.ttf"),
    include_bytes!("../assets/themes/ItX.ttf"),
    include_bytes!("../assets/themes/JbR.ttf"),
    include_bytes!("../assets/themes/JbM.ttf"),
    include_bytes!("../assets/themes/JbS.ttf"),
    include_bytes!("../assets/themes/JbX.ttf"),
    include_bytes!("../assets/themes/OnL.ttf"),
    include_bytes!("../assets/themes/OnR.ttf"),
    include_bytes!("../assets/themes/OnM.ttf"),
    include_bytes!("../assets/themes/OnS.ttf"),
    include_bytes!("../assets/themes/GoR.ttf"),
    include_bytes!("../assets/themes/GoM.ttf"),
    include_bytes!("../assets/themes/GoS.ttf"),
    include_bytes!("../assets/themes/JoL.ttf"),
    include_bytes!("../assets/themes/JoR.ttf"),
    include_bytes!("../assets/themes/JoM.ttf"),
    include_bytes!("../assets/themes/JoS.ttf"),
    include_bytes!("../assets/themes/HjR.ttf"),
    include_bytes!("../assets/themes/HjM.ttf"),
];

const P_GRAPH: Pal = Pal { ok: 0xEDEDEF, warm: 0xEDEDEF, warm_ink: 0x0E0E10, ..dark(0xEDEDEF, 0x0E0E10, 0xEDEDEF, 0x0E0E10, 0xEDEDEF) };
const P_TERM: Pal = Pal { ok: 0x4ADE80, bad: 0xFF6B6B, warm: 0xFACC15, fill: 0.85, lift: 0.1, ..dark(0xC8F5D4, 0x050806, 0x4ADE80, 0x050806, 0xFACC15) };
const P_CHRONO: Pal = Pal { ok: 0xFF7A3D, ..dark(0xEFE6CF, 0x0D211A, 0xFF8A50, 0x0D211A, 0xFF8A50) };
const P_RADIO: Pal = Pal { ok: 0xE8501A, ..light(0x23231F, 0xFBFAF6, 0xB83A08, 0xFFFFFE, 0xB83A08) };
/// the amber screen of the radio
pub const P_LCD: Pal = Pal { ok: 0xFF8A3C, warm: 0xFF8A3C, mono: true, lift: 0.2, ..dark(0xFF8A3C, 0x17100C, 0xFF8A3C, 0x17100C, 0xFF8A3C) };
const P_POSTER: Pal = Pal { ok: 0x140B08, bad: 0x140B08, warm: 0xF6EAD8, warm_ink: 0x140B0A, fill: 1.15, lift: 0.75, mono: true, ..light(0x140B08, 0xF6EAD8, 0x140B08, 0xF6EAD8, 0xF6EAD8) };
/// black on the poster
pub const P_POSTER_IN: Pal = dark(0xF6EAD8, 0x140B08, 0xFF5A3C, 0x140B08, 0xFFB21F);
const P_PEARL: Pal = Pal { ok: 0x6D5BD0, ..light(0x23213A, 0xFFFFFE, 0x5B46C4, 0xFFFFFE, 0xB4506E) };
pub static ALL: [Theme; 7] = [
    Theme { key: "glass", name: "Жидкое стекло", about: "прозрачное, с размытием", pill_bg: None, pill: GLASS, bg: None, pal: GLASS, rad: 34., pill_rad: 22., tile: Tile::Soft, tile_rad: 22., tile_line: 0.06, round: 1., fonts: INTER, home: Home::Glass, lay: Lay { w: 900., h: 400., k: 0.94, m: [20., 76., 20., 20.], fixed: false, pill: (252., 36.) }, album: true, art: false },
    Theme { key: "graphite", name: "Графит", about: "строгий, тонкие линии", pill_bg: Some(0x0A0A0B), pill: P_GRAPH, bg: Some(0x0E0E10), pal: P_GRAPH, rad: 17., pill_rad: 22., tile: Tile::Line, tile_rad: 14., tile_line: 0.13, round: 0.5, fonts: F_GRAPH, home: Home::Graphite, lay: Lay { w: 902., h: 472., k: 0.92, m: [22., 72., 22., 22.], fixed: false, pill: (238., 32.) }, album: false, art: false },
    Theme { key: "terminal", name: "Терминал", about: "зелёный на чёрном", pill_bg: Some(0x050806), pill: P_TERM, bg: Some(0x050806), pal: P_TERM, rad: 1., pill_rad: 3., tile: Tile::Line, tile_rad: 0., tile_line: 0.30, round: 0., fonts: F_TERM, home: Home::Terminal, lay: Lay { w: 902., h: 472., k: 0.92, m: [17., 54., 17., 50.], fixed: false, pill: (296., 32.) }, album: false, art: false },
    Theme { key: "chrono", name: "Хронограф", about: "часовые циферблаты", pill_bg: Some(0x0B1B15), pill: P_CHRONO, bg: Some(0x0F2A20), pal: P_CHRONO, rad: 56., pill_rad: 24., tile: Tile::Line, tile_rad: 26., tile_line: 0.20, round: 1., fonts: F_CHRONO, home: Home::Chrono, lay: Lay { w: 1040., h: 560., k: 0.9, m: [60., 38., 60., 86.], fixed: true, pill: (268., 44.) }, album: false, art: true },
    Theme { key: "radio", name: "Приёмник", about: "экран, крутилка, клавиши", pill_bg: Some(0x1C1410), pill: P_LCD, bg: Some(0xE8E5DC), pal: P_RADIO, rad: 36., pill_rad: 22., tile: Tile::Solid(0xF6F4EE, 0.16), tile_rad: 18., tile_line: 0., round: 0.8, fonts: F_RADIO, home: Home::Radio, lay: Lay { w: 1040., h: 560., k: 0.9, m: [32., 30., 32., 104.], fixed: true, pill: (274., 44.) }, album: false, art: true },
    Theme { key: "poster", name: "Афиша", about: "время во всю ширину", pill_bg: Some(0x140B08), pill: P_POSTER_IN, bg: Some(0xFF4326), pal: P_POSTER, rad: 32., pill_rad: 24., tile: Tile::Soft, tile_rad: 18., tile_line: 0., round: 1., fonts: F_POSTER, home: Home::Poster, lay: Lay { w: 1040., h: 560., k: 0.9, m: [28., 88., 28., 28.], fixed: false, pill: (288., 44.) }, album: false, art: true },
    Theme { key: "pearl", name: "Перламутр", about: "светлый, как жемчуг", pill_bg: Some(0xF8F6FD), pill: P_PEARL, bg: Some(0xF5F3FC), pal: P_PEARL, rad: 50., pill_rad: 24., tile: Tile::Solid(0xFFFFFE, 0.07), tile_rad: 28., tile_line: 0., round: 1., fonts: F_PEARL, home: Home::Pearl, lay: Lay { w: 1040., h: 560., k: 0.9, m: [36., 34., 36., 96.], fixed: true, pill: (278., 44.) }, album: false, art: true },
];
pub fn by_key(k: &str) -> usize { ALL.iter().position(|t| t.key == k).unwrap_or(0) }

fn mix3(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] { [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, a[2] + (b[2] - a[2]) * t] }
fn h3(v: u32) -> [f32; 3] { let c = rgb(v); [c.0, c.1, c.2] }
fn step(a: f32, b: f32, x: f32) -> f32 { let t = ((x - a) / (b - a)).clamp(0., 1.); t * t * (3. - 2. * t) }
fn hash(a: f32, b: f32) -> f32 { let v = (a * 127.1 + b * 311.7).sin() * 43758.547; v - v.floor() }
/// The same colour turned around the wheel, kept bright.
pub fn turn(c: [f32; 3], deg: f32) -> [f32; 3] {
    let (mx, mn) = (c[0].max(c[1]).max(c[2]), c[0].min(c[1]).min(c[2])); let d = (mx - mn).max(1e-4);
    let h = if mx == c[0] { ((c[1] - c[2]) / d).rem_euclid(6.) } else if mx == c[1] { (c[2] - c[0]) / d + 2. } else { (c[0] - c[1]) / d + 4. };
    let h = (h * 60. + deg).rem_euclid(360.) / 60.; let s = (d / mx.max(1e-4)).max(0.62); let v = mx.max(0.92); let k = |n: f32| { let q = (n + h).rem_euclid(6.); v - v * s * q.min(4. - q).clamp(0., 1.) }; [k(5.), k(3.), k(1.)]
}
/// The painted background of theme `i`, as premultiplied BGRA of `w` × `h`, in the coordinates of the theme's drawing.
pub fn paint(i: usize, w: u32, h: u32) -> Vec<u8> {
    let t = &ALL[i]; let base = h3(t.bg.unwrap_or(0x1A1026)); let (dw, dh) = (t.lay.w, t.lay.h);
    let mut o = vec![255u8; (w * h * 4) as usize]; let mut b = vec![base; (w * h) as usize]; let px = dw / w as f32;
    let (a1, a2, a3) = (turn([0.35, 0.5, 1.], 0.), turn([0.35, 0.5, 1.], -70.), turn([0.35, 0.5, 1.], 52.));
    for y in 0..h { for x in 0..w {
        let (fx, fy) = ((x as f32 + 0.5) * px, (y as f32 + 0.5) / h as f32 * dh); let c = &mut b[(y * w + x) as usize];
        let glow = |cx: f32, cy: f32, rx: f32, ry: f32| { let d = ((fx - cx) / rx).powi(2) + ((fy - cy) / ry).powi(2); (-d * 1.5).exp() };
        match t.home {
            // glass has nothing behind it in the list of themes: three soft lights stand in for the desktop
            Home::Glass => { *c = mix3(*c, a1, 0.55 * glow(190., 100., 400., 350.)); *c = mix3(*c, a2, 0.5 * glow(640., 20., 370., 340.)); *c = mix3(*c, a3, 0.33 * glow(780., 270., 290., 260.)); }
            Home::Chrono => { let d = (((fx - 520.) / 700.).powi(2) + ((fy - 248.) / 420.).powi(2)).sqrt(); *c = mix3(h3(0x16392D), h3(0x0C211A), d.min(1.)); }
            Home::Radio => { *c = mix3(h3(0xF0EEE7), h3(0xDCD9CF), fy / dh); }
            Home::Poster => { let d = ((fx - 870.).powi(2) + (fy - 60.).powi(2)).sqrt() - 300.; *c = mix3(h3(0xFFB21F), base, step(-0.7 * px, 0.7 * px, d)); }
            Home::Pearl => { let v = ((fx * 0.7071 + fy * 0.7071) / ((dw + dh) * 0.7071)).clamp(0., 1.); let p = [0., 0.3, 0.55, 0.75, 1.]; let s = [0xFFD9EC, 0xD6E6FF, 0xFFF6DA, 0xD9F5EA, 0xE9D5FF]; for q in 0..4 { if v <= p[q + 1] { *c = mix3(h3(s[q]), h3(s[q + 1]), (v - p[q]) / (p[q + 1] - p[q])); break } } }
            _ => {}
        }
    } }
    for (i, c) in b.iter().enumerate() {
        // a grain too fine to see keeps soft gradients from showing bands
        let g = (hash((i as u32 % w) as f32, (i as u32 / w) as f32) - 0.5) / 255. * 1.4;
        for j in 0..3 { o[i * 4 + 2 - j] = ((c[j] + g).clamp(0., 1.) * 255. + 0.5) as u8; }
    }
    o
}

/// Small round pictures with soft light, premultiplied BGRA, `n` × `n`: 0 the pearl, 1 its shadow.
pub fn round_light(kind: u8, n: u32) -> Vec<u8> {
    let mut o = vec![0u8; (n * n * 4) as usize]; let s = [0xFFFFFF, 0xFFE3EC, 0xD5DCFF, 0xB8E4F2, 0xD9BFF2, 0xFFC7B0].map(h3); let p = [0., 0.28, 0.5, 0.7, 0.86, 1.];
    for y in 0..n { for x in 0..n {
        let (u, v) = ((x as f32 + 0.5) / n as f32, (y as f32 + 0.5) / n as f32); let d = ((u - 0.5).powi(2) + (v - 0.5).powi(2)).sqrt() * 2.;
        let (c, a) = match kind {
            0 => {
                let q = (((u - 0.34).powi(2) + (v - 0.26).powi(2)).sqrt() / 0.85).min(1.); let mut c = s[5]; for i in 0..5 { if q <= p[i + 1] { c = mix3(s[i], s[i + 1], (q - p[i]) / (p[i + 1] - p[i])); break } }
                let e = if d < 0.78 { 0. } else if d < 0.97 { 0.75 * (d - 0.78) / 0.19 } else { 0.75 - 0.55 * ((d - 0.97) / 0.03).min(1.) }; c = mix3(c, [1., 1., 1.], e);
                // a gleam along the top left edge
                let an = (u - 0.5).atan2(0.5 - v).to_degrees(); let g = (1. - ((d - 0.835).abs() / 0.045).min(1.)).powf(0.8) * step(-68., -50., an) * (1. - step(-28., -8., an)); c = mix3(c, [1., 1., 1.], 0.85 * g);
                (c, 1. - step(1. - 2.6 / n as f32, 1., d))
            }
            _ => (h3(0x6B5AA8), 0.32 * (-(d * d) * 3.2).exp() * (1. - step(0.85, 1., d))),
        };
        let k = ((y * n + x) * 4) as usize; for j in 0..3 { o[k + 2 - j] = (c[j] * a * 255. + 0.5) as u8; } o[k + 3] = (a * 255. + 0.5) as u8;
    } }
    o
}
