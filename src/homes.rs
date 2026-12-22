//! What each theme draws in its own way: the panel, the header, the home tab, the closed pill, and the tab where themes
//! are chosen. Everything here is placed in the coordinates of the theme's drawing (themes::Lay), `enter` maps it to the window.
use super::*;
use std::f32::consts::TAU;

const MONS: [&str; 12] = ["янв", "фев", "мар", "апр", "мая", "июн", "июл", "авг", "сен", "окт", "ноя", "дек"];
const TABS: [(Tab, Icon, &str, &str); 7] = [(Tab::Home, icons::HOUSE, "Главная", "Главная"), (Tab::Desk, icons::LAYOUT_GRID, "Рабочий стол", "Стол"), (Tab::Shelf, icons::INBOX, "Полка", "Полка"), (Tab::Tools, icons::TIMER, "Инструменты", "Инструменты"), (Tab::Friends, icons::USERS, "Друзья", "Друзья"), (Tab::Themes, icons::PALETTE, "Темы", "Темы"), (Tab::Set, icons::SETTINGS, "Настройки", "Настройки")];

/// The cover as 8 × 6 cells of light, for the theme that has no pictures.
pub(super) fn letters(w: u32, h: u32, px: &[u8]) -> Vec<f32> {
    let mut v = vec![0f32; 48]; let mut n = vec![0u32; 48];
    for y in (0..h).step_by(3) { for x in (0..w).step_by(3) { let i = ((y * w + x) * 4) as usize; let c = (y * 6 / h * 8 + x * 8 / w) as usize; if i + 2 < px.len() && c < 48 { v[c] += (px[i] as f32 * 0.11 + px[i + 1] as f32 * 0.59 + px[i + 2] as f32 * 0.3) / 255.; n[c] += 1; } } }
    for (a, k) in v.iter_mut().zip(n) { *a /= k.max(1) as f32; }
    let (lo, hi) = v.iter().fold((1f32, 0f32), |m, a| (m.0.min(*a), m.1.max(*a)));
    v.iter().map(|a| (a - lo) / (hi - lo).max(0.05)).collect()
}

struct Save { m: (f32, f32), p: (f32, f32), vw: (f32, f32, f32) }
/// How the shortcuts look: a box for each, what it is painted with, where the icon and the name are.
#[derive(Clone, Copy)]
struct Dk { cell: (f32, f32), gap: f32, rad: f32, plate: Pl, icon: f32, iy: f32, label: Lb, size: f32, down: bool, wrap: bool }
#[derive(Clone, Copy, PartialEq)]
enum Pl { None, /// a faint circle or box
    Ink(f32), /// the colour of the program itself
    Own, /// only a line
    Line(f32), Pearl, Key }
#[derive(Clone, Copy, PartialEq)]
enum Lb { None, Below(f32), Inside, Right, /// the name is all there is, as wide as it needs, with this much air
    Only(f32), Text }

impl App {
    // ---------- coordinates ----------
    /// From here on everything is drawn and touched in a space `k` times the window's, with its corner at (x, y).
    fn enter(&mut self, k: f32, x: f32, y: f32) -> Save {
        let s = Save { m: self.inp.m, p: self.inp.press_at, vw: self.vw };
        let (g, cx, top, dx) = self.grow;
        self.g.xf(g * k, 0., 0., cx + (x - cx) * g + dx, top + (y - top) * g);
        self.inp.m = ((self.inp.m.0 - x) / k, (self.inp.m.1 - y) / k); self.inp.press_at = ((s.p.0 - x) / k, (s.p.1 - y) / k);
        self.vw = (k, x, y); s
    }
    fn leave(&mut self, s: Save) { self.inp.m = s.m; self.inp.press_at = s.p; self.vw = s.vw; let (g, cx, top, dx) = self.grow; self.g.xf(g, cx, top, dx, 0.); }
    /// The same box in the window's own coordinates.
    pub(super) fn out(&self, a: R) -> R { let (k, x, y) = self.vw; r(x + a.x * k, y + a.y * k, a.w * k, a.h * k) }
    fn light(&mut self, kind: u8, a: R) { let k = 1 << 40 | kind as u64; if !self.thumbs.contains_key(&k) { let n = [460, 96][kind as usize]; if let Some(b) = self.g.bitmap(n, n, &themes::round_light(kind, n)) { self.thumbs.insert(k, b); } } if let Some(b) = self.thumbs.get(&k).cloned() { let (r0, o) = (self.g.round, self.g.op); self.g.round = 1.; let sz = unsafe { b.GetSize() }; let _ = sz; self.g.stretch(&b, a); self.g.round = r0; self.g.op = o; } }
    fn raw(&mut self) -> (Fonts, f32) { let o = (self.g.fonts_now, self.g.round); self.g.fonts_now = o.0.raw(); self.g.round = 1.; o }
    fn unraw(&mut self, o: (Fonts, f32)) { self.g.fonts_now = o.0; self.g.round = o.1; self.g.pal = self.th().pal; }
    /// The other tabs: the size they are laid out in and how much larger they are shown.
    fn body_size(&self) -> (f32, f32, f32) {
        let l = self.th().lay; let aw = (l.w - l.m[0] - l.m[2]) * l.k; let ah = if l.fixed { (l.h - l.m[1] - l.m[3]) * l.k } else { 572. - (l.m[1] + l.m[3]) * l.k };
        let (flex, n) = if !self.search.is_empty() { (true, 392.) } else { match self.tab { Tab::Desk => (true, 420.), Tab::Shelf => (true, (self.shelf_rows() as f32 * 94. + 62.).clamp(240., 424.)), Tab::Themes => (true, 348.), Tab::Tools => (false, 346.), Tab::Set => (false, 407.), Tab::Friends => (false, if self.fr_msg.is_some() { 422. } else { 344. }), Tab::Home => (false, 300.) } };
        if flex { return (aw, if l.fixed { ah } else { f32::min(n, ah) }, 1.) }
        let e = (aw / 724.).min(ah / n).min(1.2);
        (724., if l.fixed && self.tab == Tab::Friends { ah / e } else { n }, e)
    }
    pub(super) fn panel_size(&self) -> (f32, f32) {
        let l = self.th().lay; let w = l.w * l.k;
        if l.fixed || (self.tab == Tab::Home && self.search.is_empty()) { return (w, l.h * l.k) }
        let (_, h, e) = self.body_size(); (w, (l.m[1] + l.m[3]) * l.k + h * e)
    }
    /// The clock theme has round ends on the home tab only: elsewhere they would cut the content.
    pub(super) fn ease_rad(&mut self) -> f32 {
        let l = self.th().lay; let to = if self.th().home == Home::Chrono && self.tab == Tab::Home && self.day.is_none() && self.search.is_empty() && self.tr.is_none() { l.h * l.k / 2. } else { self.th().rad };
        self.ease(id("prad", self.theme), to, 12.)
    }

    // ---------- the panel itself ----------
    pub(super) fn paint_scene(&mut self) {
        let t = self.th();
        let key = self.theme as u64;
        if self.scene.as_ref().map(|s| s.0 == key).unwrap_or(false) { return }
        // soft light needs few pixels; a circle needs all of them
        let k = match t.home { Home::Poster => (self.g.s * t.lay.k).min(1.8), _ => 0.3 };
        let (w, h) = ((t.lay.w * k) as u32, (t.lay.h * k) as u32);
        self.scene = self.g.bitmap(w, h, &themes::paint(self.theme, w, h)).map(|b| (key, b));
    }
    /// The body of a theme that is not glass, painted over the shape the shader has drawn.
    pub(super) fn panel(&mut self, rc: R, rad: f32, o: f32) {
        let t = self.th();
        let pts = outline(rc, rad); let op = self.g.op;
        self.g.op = op;
        self.g.poly(&pts, mixc(rgb(t.pill_bg.unwrap_or(0)), rgb(t.bg.unwrap_or(0)), o), None);
        if let (true, Some((_, b))) = (t.art && o > 0.02, self.scene.clone()) {
            let a = r(rc.cx() - t.lay.w * t.lay.k / 2., rc.y, t.lay.w * t.lay.k, t.lay.h * t.lay.k);
            let a = if matches!(t.home, Home::Radio | Home::Pearl) { r(a.x, a.y, a.w, rc.h) } else { a };
            self.g.op = op * sm(0.1, 0.8, o);
            // the device has a lit top edge and a shaded bottom one
            let pts = if t.home == Home::Radio { self.g.poly(&pts, rgb(0xBDBAAE), None); self.g.poly(&outline(r(rc.x, rc.y, rc.w, rc.h - 2.6), rad), pure(1.), None); outline(r(rc.x, rc.y + 1.6, rc.w, rc.h - 4.2), rad) } else { pts };
            self.g.poly(&pts, white(1.), Some((&b, a)));
            // mother-of-pearl shows only along the edge, the rest is veiled
            if t.home == Home::Pearl { let i = 2.3; self.g.poly(&outline(rc.inset(i), rad - i), Col(0.973, 0.969, 0.992, 0.74), None); }
        }
        self.g.op = op; self.g.pal = GLASS;
        let c = match t.home { Home::Graphite => rgb(0x2C2D31), Home::Terminal => rgb(0x2F8A52), Home::Chrono => rgb(0xEFE6CF).a(0.24), _ => white(0.) };
        if c.3 > 0.01 { self.g.poly_line(&outline(rc.inset(0.5), rad - 0.5), c, 1.); }
        self.g.pal = if o > 0.5 { t.pal } else { t.pill }; self.g.op = 1.;
    }
    /// The open panel: the drawing's own header around the home tab or around the other tabs.
    pub(super) fn opened_own(&mut self, top: f32, a: f32) {
        let l = self.th().lay; let px = WW / 2. - l.w * l.k / 2.; let hd = self.h.t / l.k;
        let tt = self.tt.v.clamp(0., 1.); let home = self.tab == Tab::Home && self.search.is_empty();
        self.grow.3 = (1. - tt) * 26. * self.dir;
        let dv = self.ease(id("dayv", 0), if home && self.day.is_some() { 1. } else { 0. }, 15.);
        self.cover_off = if self.th().home == Home::Glass { 0. } else { dv };
        let live = self.live;
        if home {
            self.g.op = a * tt * (1. - dv * (self.th().home != Home::Glass) as i32 as f32); self.live = live && dv < 0.5;
            if self.g.op > 0.004 { let s = self.enter(l.k, px, top); let o = self.raw(); self.home_own(dv); self.unraw(o); self.leave(s); }
        }
        if !home || (dv > 0.004 && self.th().home != Home::Glass) {
            self.live = live && (!home || dv >= 0.5); self.g.op = a * tt * if home { dv } else { 1. };
            let (w, h, e) = self.body_size(); let aw = (l.w - l.m[0] - l.m[2]) * l.k; let ah = if l.fixed || home { (l.h - l.m[1] - l.m[3]) * l.k } else { h * e };
            let s = self.enter(e, px + l.m[0] * l.k + (aw - w * e) / 2., top + l.m[1] * l.k + ((ah - h * e) / 2.).max(0.)); let b = r(0., 0., w, h);
            if !self.search.is_empty() { self.found(b) } else { match self.tab {
                Tab::Home => { let c = r(0., 0., 300., h); self.tile(c, 4, ""); self.calendar(c); self.day_card(r(312., 0., 412., h)); }
                Tab::Desk => self.deskt(b), Tab::Shelf => self.shelf(b), Tab::Tools => self.tools(b), Tab::Friends => self.friendst(b), Tab::Themes => self.themes_tab(b), Tab::Set => self.settings(b) } }
            self.g.pal = self.th().pal; self.leave(s);
        }
        self.live = live; self.grow.3 = 0.; self.g.op = a;
        let s = self.enter(l.k, px, top); let o = self.raw(); self.nav(hd, home && (self.day.is_none() || self.th().home == Home::Glass)); self.unraw(o); self.leave(s);
    }

    // ---------- header ----------
    fn tab_hit(&mut self, i: usize, a: R) -> (f32, f32) {
        let on = self.tab == TABS[i].0 && self.search.is_empty(); let s = self.ease(id("tabw", i), if on { 1. } else { 0. }, 14.);
        self.tab_rects[i] = self.out(a); let h = self.hit(id("tab", i), a);
        if h.click { self.go(TABS[i].0) }
        (s, h.h)
    }
    /// Tabs as words: `pad` around a word, `padon` around the chosen one; gives where they end.
    fn words(&mut self, x: f32, y: f32, h: f32, gap: f32, pad: f32, padon: f32, size: f32, fs: (F, F), short: bool, st: impl Fn(&mut App, R, f32, f32) -> (Col, Col)) -> f32 {
        let mut x = x;
        for i in 0..7 {
            let n = if short { TABS[i].3 } else { TABS[i].2 }; let on = self.tab == TABS[i].0 && self.search.is_empty();
            let s0 = self.ease(id("tabw", i), if on { 1. } else { 0. }, 14.);
            let w = self.g.width(n, if on { fs.1 } else { fs.0 }, size) + 2. * mix(pad, padon, s0); let a = r(x, y, w, h);
            let (s, hv) = self.tab_hit(i, a); let (c0, c1) = st(self, a, s, hv); let c = self.mx(c0, c1, s);
            self.g.text(n, a, if on { fs.1 } else { fs.0 }, size, c, Al::C); x += w + gap;
        }
        x - gap
    }
    /// Search behind a button: a press, or just typing, turns it into a field that grows to the left (or right).
    fn find(&mut self, c: (f32, f32), rad: f32, w: f32, right: bool, st: impl Fn(&mut App, R, f32)) {
        let on = self.finding || !self.search.is_empty(); let s = self.ease(id("find", 0), if on { 1. } else { 0. }, 16.);
        let ww = mix(rad * 2., w, s); let a = r(if right { c.0 - rad } else { c.0 + rad - ww }, c.1 - rad, ww, rad * 2.);
        let h = if on { 0. } else { let h = self.hit(id("findb", 0), a); if h.click { self.finding = true; self.focus = Focus::Search; self.busy = true; } h.h };
        st(self, a, h);
        if s > 0.6 { let o = self.g.op; self.g.op = o * sm(0.6, 1., s); self.input("srch", r(a.x + 4., a.cy() - 17., a.w - 8., 34.), Focus::Search, "Найти", Some(icons::SEARCH)); self.g.op = o; }
        else { self.g.icon(icons::SEARCH, c.0, c.1, rad * 0.86, T1, 1.9, false); }
    }
    fn date_short(&self) -> String { format!("{} {}.{:02}", WDS[self.now.wd as usize % 7], self.now.d, self.now.mo) }
    fn time(&self) -> String { format!("{}:{:02}", self.now.h, self.now.mi) }
    fn day_name(&self) -> String { let n = self.now; format!("{}, {} {}", WDF[n.wd as usize % 7], n.d, MON[(n.mo.max(1) - 1) as usize % 12]) }
    /// Words that open today's page.
    fn day_link(&mut self, n: usize, a: R) -> f32 { let h = self.hit(id("dlink", n), a); if h.click { let n = self.now; self.tab = Tab::Home; self.open_day((n.y, n.mo, n.d)); } h.h }
    fn noted(&self) -> bool { let n = self.now; self.has_notes(&dkey(n.y, n.mo, n.d)) }
    fn nav(&mut self, hd: f32, home: bool) {
        let th = self.th(); let n = self.now; let time = self.time();
        match th.home {
            Home::Glass => {
                let mut x = 21.;
                for i in 0..7 {
                    let on = self.tab == TABS[i].0 && self.search.is_empty(); let s0 = self.ease(id("tabw", i), if on { 1. } else { 0. }, 14.); let tw = self.g.width(TABS[i].2, F::Semi, 14.) + 20.;
                    let a = r(x, 21., 38. + tw * s0, 38.); let (s, h) = self.tab_hit(i, a);
                    self.g.rrect(a, 19., white(0.16 * s + 0.08 * h * (1. - s))); let c = T1.a(mix(0.68 + 0.25 * h, 1., s));
                    self.g.icon(TABS[i].1, a.x + 19. + 4. * s, a.cy(), 18., c, 1.9, false);
                    if s > 0.3 { let o = self.g.op; self.g.op = o * sm(0.4, 1., s); self.g.clip(a); self.g.text(TABS[i].2, r(a.x + 42., a.y, tw, a.h), F::Semi, 14., c, Al::L); self.g.unclip(); self.g.op = o; }
                    x += a.w + 4.;
                }
                self.input("srch", r(679., 21., 200., 38.), Focus::Search, "Поиск", Some(icons::SEARCH));
                let w = self.g.width(&time, F::Semi, 15.); self.g.at(&time, 663., 45.5, w + 4., F::Semi, 15., T1, Al::R);
                let (m, wd) = ((n.mo.max(1) - 1) as usize % 12, WDS[n.wd as usize % 7]);
                for d in [format!("{wd}, {} {}", n.d, MON[m]), format!("{wd}, {} {}", n.d, MONS[m])] { let dw = self.g.width(&d, F::Reg, 13.) + 4.; if 655. - w - dw > x + 6. { let h = self.day_link(0, r(651. - w - dw, 28., dw, 24.)); self.g.at(&d, 655. - w, 45., dw, F::Reg, 13., T1.a(0.7 + 0.3 * h), Al::R); break } }
            }
            Home::Graphite => {
                self.g.rect(r(0.5, 53., th.lay.w - 1., 1.), rgb(0x222327));
                self.words(12., 3., 48., 0., 11., 11., 13., (F::Reg, F::Semi), false, |p, a, s, h| { if s > 0.01 { p.g.rect(r(a.x + 11., a.bottom() - 1.5, (a.w - 22.) * s, 1.5), T1); } (rgb(0x8A8A8F).a(1. + 0.0 * h), T1) });
                let d = self.date_short(); let h = self.day_link(0, r(664., 14., 70., 26.)); self.g.at(&d, 727., 31., 90., F::Disp, 11.5, self.mx(rgb(0x8A8A8F), T1, h), Al::R);
                self.g.at(&time, 742., 31.5, 60., F::Disp, 13., T1, Al::L); if self.noted() { self.g.circle(733., 27., 2.2, T1); }
                let a = r(790., 12., 90., 30.); let on = self.finding || !self.search.is_empty(); let k = self.ease(id("find", 0), if on { 1. } else { 0. }, 16.); let a = r(a.x - 130. * k, a.y, a.w + 130. * k, a.h);
                let h = self.hit(id("findb", 0), a); if h.click { self.finding = true; self.focus = Focus::Search; self.busy = true; }
                self.g.rrect(a, 6., rgb(0x0E0E11)); self.g.rline(a, 6., self.mx(rgb(0x2C2D31), rgb(0x8A8A8F), h.h.max(k)), 1.);
                if k > 0.6 { self.input("srch", r(a.x + 1., a.y + 1., a.w - 2., 28.), Focus::Search, "Найти", Some(icons::SEARCH)); } else { self.g.icon(icons::SEARCH, a.x + 17., a.cy(), 12., rgb(0x8A8A8F), 2., false); self.g.text("Поиск", r(a.x + 30., a.y, 60., a.h), F::Reg, 12., rgb(0x8A8A8F), Al::L); }
            }
            Home::Terminal => {
                self.g.rect(r(0.5, 35., th.lay.w - 1., 1.), rgb(0x1F5D36));
                let mut x = 15.; const W: [&str; 7] = ["главная", "стол", "полка", "инстр", "друзья", "темы", "настр"];
                for i in 0..7 {
                    let on = self.tab == TABS[i].0 && self.search.is_empty(); let t = if on { format!("[{}] {}", i + 1, W[i].to_uppercase()) } else { format!("[{}] {}", i + 1, W[i]) }; let f = if on { F::Semi } else { F::Reg };
                    let w = self.g.width(&t, f, 12.) + 16.; let a = r(x, 8., w, 20.); let (_, h) = self.tab_hit(i, a);
                    if on { self.g.rect(a, rgb(0x4ADE80)); } self.g.text(&t, a, f, 12., if on { rgb(0x050807) } else { self.mx(rgb(0x5F8F6F), T1, h) }, Al::C); x += w + 1.;
                }
                let who = format!("capsule@{}", if self.lan_alias.is_empty() { "pc".into() } else { self.lan_alias.to_lowercase().replace(' ', "-") }); let who: String = who.chars().take(22).collect();
                self.g.at(&time, 887., 22., 60., F::Reg, 12., rgb(0x4ADE80), Al::R); if x < 640. { self.g.at(&who, 833., 22., 180., F::Reg, 12., T1, Al::R); }
                // the bottom line is a prompt
                let y = hd - 34.; self.g.rect(r(0.5, y, th.lay.w - 1., 1.), rgb(0x1F5D36)); self.g.at("$", 15., y + 21., 10., F::Reg, 12., rgb(0x4ADE80), Al::L);
                if !home { self.g.at("find", 33., y + 21., 60., F::Reg, 12., T1, Al::L); self.g.at("alt+q закрыть · tab вкладки", 870., y + 21., 240., F::Reg, 12., rgb(0x5F8F6F), Al::R); }
                self.g.round = 0.; self.input("srch", if home { r(660., y + 4., 226., 26.) } else { r(64., y + 4., 300., 26.) }, Focus::Search, "найти…", None);
            }
            Home::Chrono => {
                for i in 0..7 { let a = r(318. + 52. * i as f32, 484., 44., 44.); let (s, h) = self.tab_hit(i, a); self.g.circle(a.cx(), a.cy(), 22., white(0.10 * h * (1. - s))); if s > 0.01 { self.g.circle(a.cx(), a.cy(), 22. * (0.7 + 0.3 * s), rgb(0xEFE6CF).a(s)); } self.g.icon(TABS[i].1, a.cx(), a.cy(), 20., self.mx(self.mx(rgb(0xA9BCAE), T1, h), rgb(0x0D211B), s), 1.7, false); }
                self.find((704., 506.), 22., 210., true, |p, a, h| p.g.rrect(a, 22., white(0.10 * h + if a.w > 50. { 0.10 } else { 0. })));
                if !home { self.g.at(&time, 250., 513., 100., F::Med, 19., T1, Al::C); }
            }
            Home::Radio => {
                for i in 0..7 {
                    let a = r(32. + 66. * i as f32, 470., 58., 58.); let (s, h) = self.tab_hit(i, a); let q = r(a.x, a.y + 2. * s, a.w, a.h);
                    self.keycap(q, 12., None, 1. - s, h); self.g.rrect(r(q.cx() - 9., q.y + 13.5, 18., 4.), 2., self.mx(rgb(0xC9C6BB), rgb(0xFF5A1F), s)); self.g.icon(TABS[i].1, q.cx(), q.y + 34.5, 20., rgb(0x23231F), 1.7, false);
                }
                let a = r(506., 478., 158., 44.); self.g.rrect(a, 22., rgb(0xCFCCC1)); self.g.rline(a, 22., rgb(0x000000).a(0.10), 1.5); self.input("srch", r(a.x + 2., a.y + 5., a.w - 4., 34.), Focus::Search, "Поиск", Some(icons::SEARCH));
                if !home { let l = r(690., 474., 318., 52.); self.g.rrect(l, 14., rgb(0x17100C)); self.g.pal = themes::P_LCD; let d = format!("{} {} {}", WDS[n.wd as usize % 7], n.d, MONS[(n.mo.max(1) - 1) as usize % 12]).to_uppercase(); self.g.at(&d, l.x + 18., l.y + 34., 120., F::X, 21., T1, Al::L); self.g.at(&time, l.right() - 18., l.y + 38., 120., F::Disp, 34., T1, Al::R); self.g.pal = th.pal; }
            }
            Home::Poster => {
                let y = self.ease(id("ponav", 0), if home { 372. } else { 24. }, 14.);
                let e = self.words(20., y, 44., 0., 14., 18., 15., (F::Med, F::Med), false, |p, a, s, h| { p.g.rrect(a, 22., white(0.10 * h * (1. - s))); if s > 0.01 { p.g.rrect(a, 22., rgb(0x140B09).a(s)); } (rgb(0x140B09), rgb(0xF6EAD9)) });
                if home { self.volume(r(e + 14., y + 8., (950. - e - 14.).min(210.), 28.)); } else { self.g.trk(&time, 950., y + 32., F::Disp, 30., -0.05, T1, Al::R); }
                self.find((990., y + 22.), 22., 250., false, |p, a, h| { if a.w > 60. { p.g.rrect(a, 22., rgb(0xFF5A3E)); } p.g.rrect(a, 22., white(0.10 * h)); p.g.rline(a, 22., rgb(0x140B09), 2.); });
            }
            Home::Pearl => {
                let x0 = if home { 404. } else { 36. }; let x0 = self.ease(id("pnav", 0), x0, 14.);
                let b = r(x0, 478., 376., 60.); self.pearl(b, 30.); let mut x = b.x + 6.;
                for i in 0..7 {
                    let on = self.tab == TABS[i].0 && self.search.is_empty(); let s0 = self.ease(id("tabw", i), if on { 1. } else { 0. }, 14.); let name = TABS[i].3; let nw = self.g.width(name, F::Med, 15.);
                    let full = nw + 58.; let a = r(x, 484., mix((364. - full) / 6., full, s0), 48.); let (s, h) = self.tab_hit(i, a);
                    self.g.rrect(a, 24., white(0.08 * h * (1. - s))); if s > 0.01 { self.g.rrect(a, 24., rgb(0x23213B).a(s)); } let c = self.mx(T1, rgb(0xFFFFFE), s);
                    self.g.icon(TABS[i].1, mix(a.cx(), a.x + 25., s), a.cy(), 21., c, 1.7, false); if s > 0.4 { let o = self.g.op; self.g.op = o * sm(0.4, 1., s); self.g.clip(a); self.g.text(name, r(a.x + 42., a.y, nw + 8., a.h), F::Med, 15., c, Al::L); self.g.unclip(); self.g.op = o; }
                    x += a.w;
                }
                if home { self.find((976., 64.), 28., 260., false, |p, a, _| p.pearl(a, 28.)); }
                else { self.g.trk(&time, 760., 522., F::Disp, 40., -0.05, T1, Al::R); self.find((974., 508.), 30., 230., false, |p, a, _| p.pearl(a, 30.)); }
            }
        }
    }

    // ---------- pieces ----------
    fn seek_to(&mut self, held: Option<f32>, up: bool) {
        if !(self.media.can_seek && self.media.dur > 1.) { return }
        if held.is_some() { self.seek = held; }
        if up { if let Some(s) = self.seek.take() { let t = s as f64 * self.media.dur; self.media.pos = t; self.media.at = Some(Instant::now()); self.cmd(media::Cmd::Seek(t)); } }
    }
    fn played(&self) -> (f64, f32) { let d = self.media.dur; let p = self.seek.map(|s| s as f64 * d).unwrap_or(self.pos()); (p, if d > 1. && self.media.on { (p / d) as f32 } else { 0. }) }
    fn total(&self) -> String { if self.media.dur > 1. { mmss(self.media.dur) } else { "эфир".into() } }
    /// The bare line of the track, to be dragged.
    fn seek_bar(&mut self, a: R, c: Col) { let (_, f) = self.played(); let (v, up) = self.slider("seek", a, f, c); if self.media.on { self.seek_to(v, up); } }
    /// The same as a ring.
    fn seek_ring(&mut self, x: f32, y: f32, rad: f32, w: f32, c: Col, bg: Col, knob: Col) {
        let k = id("seekr", 0); let (dx, dy) = (self.inp.m.0 - x, self.inp.m.1 - y); let d = (dx * dx + dy * dy).sqrt();
        let near = self.media.on && (d - rad).abs() < 12. || self.active == k;
        let h = self.hit(k, if near { r(x - rad - 14., y - rad - 14., rad * 2. + 28., rad * 2. + 28.) } else { r(-9999., 0., 0., 0.) });
        self.seek_to(h.held.then_some((dx.atan2(-dy) / TAU).rem_euclid(1.)), self.active == k && self.inp.release);
        let (_, f) = self.played(); self.g.ring(x, y, rad, w + 1.5 * h.h, f, c, bg);
        if self.media.on { let a = f * TAU; self.g.circle(x + rad * a.sin(), y - rad * a.cos(), w * 1.3 + 1.3 + 1.5 * h.h, knob); }
    }
    /// Previous, play, next: centres on one line; `pad` is what the middle one stands on.
    fn transport(&mut self, cx: f32, cy: f32, d: f32, side: f32, big: f32, pad: Option<(f32, Col, Col)>, c: Col) {
        let m = (self.media.can_prev, self.media.can_next, self.media.playing, self.media.on);
        for (i, on) in [(-1f32, m.0), (1., m.1)] {
            let x = cx + d * i; let h = self.hit(id("tr", (i > 0.) as usize), r(x - 20., cy - 22., 40., 44.)); self.g.circle(x, cy, 20., c.a(0.12 * h.h));
            self.g.icon(if i < 0. { PREV } else { NEXT }, x, cy, side * (1. - 0.12 * h.p), c.a(if on { 1. } else { 0.4 }), side * 0.07, true);
            if h.click && on { self.cmd(if i < 0. { media::Cmd::Prev } else { media::Cmd::Next }) }
        }
        let (rad, bg, fg) = pad.unwrap_or((22., Col(0., 0., 0., 0.), c)); let h = self.hit(id("play", 0), r(cx - rad, cy - rad, rad * 2., rad * 2.));
        self.g.circle(cx, cy, rad * (1. + 0.03 * h.h - 0.05 * h.p), bg); if pad.is_none() { self.g.circle(cx, cy, rad, c.a(0.12 * h.h)); }
        self.play_mark(cx, cy, big, fg.a(if m.3 { 1. } else { 0.5 }));
        if h.click && m.3 { self.toggle_play(); }
    }
    fn toggle_play(&mut self) { let p = self.media.playing; self.media.pos = self.pos(); self.media.playing = !p; self.media.at = Some(Instant::now()); self.cmd(media::Cmd::Toggle); self.busy = true; }
    fn play_mark(&mut self, x: f32, y: f32, s: f32, c: Col) { if self.media.playing { for k in [-1., 1.] { self.g.rrect(r(x + k * s * 0.167 - s * 0.083, y - s * 0.31, s * 0.166, s * 0.625), s * 0.05, c); } } else { self.g.icon(PLAY, x + s * 0.03, y, s * 0.92, c, s * 0.06, true); } }
    fn sess(&mut self, x: f32, y: f32, c: Col) { if self.media.sessions > 1 { let h = self.hit(id("sess", 0), r(x - 13., y - 13., 26., 26.)); self.g.circle(x, y, 13., c.a(0.14 * h.h)); self.g.icon(icons::ROTATE_CCW, x, y, 14., c, 1.8, false); if h.click { self.cmd(media::Cmd::Switch) } } }
    fn song(&self) -> (String, String) { if self.media.on { (self.media.title.clone(), if self.media.artist.is_empty() { self.media.app.clone() } else { self.media.artist.clone() }) } else { ("Сейчас тишина".into(), "Включи музыку или видео".into()) } }
    /// Volume as a thin line with a speaker.
    fn vol_line(&mut self, x: f32, y: f32, w: f32, c: Col) {
        let v = self.vol_drag.unwrap_or(self.audio.vol); let mute = self.audio.mute || v < 0.005; let h = self.hit(id("mute", 0), r(x - 4., y - 12., 24., 24.));
        self.g.icon(if mute { icons::VOLUME_X } else if v < 0.5 { icons::VOLUME_1 } else { icons::VOLUME_2 }, x + 8., y, 16., c.a(0.75 + 0.25 * h.h), 1.8, false); if h.click { self.aud(audio::Cmd::Mute); }
        let (n, up) = self.slider("vols", r(x + 26., y - 2., w - 26., 4.), if self.audio.mute { 0. } else { v }, c); self.vol_set(n, up);
        if self.live && self.inp.wheel != 0. && r(x, y - 14., w, 28.).has(self.inp.m) { let n = (v + self.inp.wheel * 0.02).clamp(0., 1.); self.audio.vol = n; self.aud(audio::Cmd::Vol(n)); self.busy = true; }
    }
    fn vol_set(&mut self, n: Option<f32>, up: bool) { if let Some(n) = n { if self.vol_drag != Some(n) { self.vol_drag = Some(n); self.audio.vol = n; if n > 0. { self.audio.mute = false; } self.aud(audio::Cmd::Vol(n)); } } if up { self.vol_drag = None; } }
    /// Processor, memory, disk, going smoothly to what they are now, and the colour of each.
    fn sysv(&mut self) -> [(f32, i32, bool); 3] {
        let st = [self.stats.cpu, self.stats.ram, self.stats.disk]; let mut o = [(0., 0, false); 3];
        for i in 0..3 { let v = st[i]; let k = id("ring", i); if let Some(e) = self.anim.get_mut(&k) { if (e.0 - v).abs() < 0.08 { e.0 = v; } } o[i] = (self.ease(k, v, 10.).clamp(0., 1.), (v * 100.).round() as i32, v > 0.75); }
        o
    }
    /// The weather in words: degrees, what it is, how it feels, where. Without it, how to get it.
    fn sky(&self) -> (String, String, String, String) {
        let w = &self.weather;
        if w.ok { let (_, _, d) = wicon(w.code, w.day); (deg(w.temp), d.into(), format!("ощущается {}", deg(w.feels)), w.city.clone()) } else if self.cfg.city.is_empty() { ("–°".into(), "Укажи город".into(), "и здесь будет погода".into(), "Погода".into()) } else { ("–°".into(), if w.err.is_empty() { "Загружаю…".into() } else { w.err.split(": ").next().unwrap_or("").to_string() }, String::new(), self.cfg.city.clone()) }
    }
    fn sky_press(&mut self, a: R) { let h = self.hit(id("wset", 0), a); if h.click { self.go(Tab::Set); self.focus = Focus::City; } }
    fn next_days(&self) -> Vec<(String, String, String, String)> {
        self.weather.days.iter().skip(1).take(3).filter_map(|(dt, _, hi, lo)| { let p: Vec<i32> = dt.split('-').filter_map(|x| x.parse().ok()).collect(); (p.len() == 3).then(|| { let w = weekday(p[0], p[1].clamp(1, 12) as u32, p[2] as u32) as usize; (WDS[w].to_string(), WDF[w].to_string(), deg(*hi), deg(*lo)) }) }).collect()
    }
    /// A title on two lines at most.
    fn title2(&mut self, s: &str, x: f32, base: f32, w: f32, f: F, size: f32, lh: f32, c: Col) -> usize {
        let mut a = String::new(); let mut b = String::new();
        for word in s.split_whitespace() { if b.is_empty() { let t = if a.is_empty() { word.to_string() } else { format!("{a} {word}") }; if a.is_empty() || self.g.width(&t, f, size) <= w { a = t; continue } } if !b.is_empty() { b.push(' '); } b.push_str(word); }
        // a short word does not stay behind at the end of a line
        if !b.is_empty() { if let Some(i) = a.rfind(' ') { if a[i + 1..].chars().count() <= 3 { b = format!("{} {b}", &a[i + 1..]); a.truncate(i); } } }
        self.g.at(&a, x, base, w, f, size, c, Al::L); if b.is_empty() { return 1 } self.g.at(&b, x, base + lh, w, f, size, c, Al::L); 2
    }
    /// What is to be done: today's reminders, then the open tasks.
    fn todo(&self) -> Vec<String> { let n = self.now; let k = dkey(n.y, n.mo, n.d); self.cfg.notes.iter().filter(|x| x.0 == k).map(|x| x.1.clone()).chain(self.cfg.tasks.iter().filter(|t| !t.1).map(|t| t.0.clone())).collect() }
    fn pearl(&mut self, a: R, rad: f32) { self.g.shadow(a, rad, 8., 16., 0.055); self.g.rrect(a, rad, pure(0.62)); self.g.rline(a, rad, pure(0.75), 1.2); }
    /// A key of the radio: `up` is how far it stands out.
    fn keycap(&mut self, a: R, rad: f32, col: Option<(u32, u32)>, up: f32, h: f32) {
        self.g.shadow(r(a.x, a.y, a.w, a.h), rad, 2. + 3. * up, 5., 0.16); let (c, side) = col.map(|x| (rgb(x.0), rgb(x.1))).unwrap_or((rgb(0xF2EFE7), rgb(0xB9B6AB)));
        self.g.rrect(r(a.x, a.y + 1. + 2. * up, a.w, a.h), rad, side);
        if col.is_some() { self.g.rrect(a, rad, c); self.g.rrect(r(a.x + 4., a.y + 0.6, a.w - 8., 1.2), 0.6, pure(0.45)); } else { self.g.lgrad(a, rad, (a.x, a.y), (a.x, a.bottom()), &[(0., rgb(0xFBFAF7)), (1., rgb(0xE9E6DD))]); }
        self.g.rrect(a, rad, pure(0.12 * h));
    }
    /// The month as in the drawings: rows of days, today marked, days with reminders dotted.
    fn month(&mut self, x0: f32, head: f32, first: f32, cw: f32, rh: f32, size: f32, dim: Col, we: Option<Col>, today: (R, f32, Col, Col), title: (f32, f32, f32, F, Col), arrows: f32) {
        let n = self.now; if n.mo == 0 { return }
        let area = r(x0, head - 16., cw * 7., first - head + rh * 5.6); if self.live && self.inp.wheel != 0. && area.has(self.inp.m) { self.cal_off += if self.inp.wheel > 0. { -1 } else { 1 }; self.busy = true; }
        let tot = n.y * 12 + n.mo as i32 - 1 + self.cal_off; let (y, m) = (tot.div_euclid(12), tot.rem_euclid(12) as u32 + 1);
        if title.2 > 0. { let t = if y == n.y { MONN[m as usize - 1].to_string() } else { format!("{} {y}", MONN[m as usize - 1]) }; let h = self.hit(id("calm", 0), r(title.0 - 4., title.1 - 16., 120., 24.)); self.g.at(&t, title.0, title.1, 180., title.3, title.2, title.4, Al::L); if h.click && self.cal_off != 0 { self.cal_off = 0; self.busy = true; } }
        if arrows > 0. { for (i, (ic, dx)) in [(icons::CHEVRON_LEFT, -24.), (icons::CHEVRON_RIGHT, 0.)].into_iter().enumerate() { let (x, y) = (arrows + dx, title.1 - 4.5); let h = self.hit(id("cal", i), r(x - 11., y - 11., 22., 22.)); self.g.circle(x, y, 11., white(0.14 * h.h)); self.g.icon(ic, x, y, 14., dim, 1.9, false); if h.click { self.cal_off += if i == 0 { -1 } else { 1 }; self.busy = true; } } }
        for i in 0..7 { self.g.at(WDS[i], x0 + cw * (i as f32 + 0.5), head, cw, F::Reg, size, dim, Al::C); }
        let off = weekday(y, m, 1);
        for d in 1..=days_in(y, m) {
            let k = d - 1 + off; let (cx, b) = (x0 + cw * ((k % 7) as f32 + 0.5), first + rh * (k / 7) as f32); let cur = (y, m, d) == (n.y, n.mo, n.d); let has = self.has_notes(&dkey(y, m, d));
            let h = self.hit(id("cd", (y * 400 + m as i32 * 32 + d as i32) as usize), r(cx - cw / 2., b - rh * 0.68, cw, rh)); let q = r(cx + today.0.x, b + today.0.y, today.0.w, today.0.h);
            if cur { self.g.rrect(q, today.1, today.2); } else { self.g.rrect(q, today.1, white(0.14 * h.h)); }
            if has { self.g.circle(cx, q.bottom() + if cur { 1.5 } else { -0.5 }, 2., ORANGE); }
            self.g.at(&d.to_string(), cx, b, cw, if cur { F::Semi } else { F::Reg }, size, if cur { today.3 } else if k % 7 >= 5 { we.unwrap_or(T1) } else { T1 }, Al::C);
            if h.click { self.open_day((y, m, d)); }
        }
    }

    // ---------- the shortcuts ----------
    fn dock(&mut self, d: R, st: Dk) {
        self.dock_rect = self.out(d);
        let list = self.cfg.dock.clone().unwrap_or_default(); let n = list.len();
        let own = |s: Lb| if let Lb::Only(p) = s { Some(p) } else { None };
        // where each one goes; the last place is for the "+"
        let mut pos = vec![]; let (mut x, mut y) = (0., 0.);
        for i in 0..=n {
            let mut w = st.cell.0;
            if let Some(p) = own(st.label) { let t = if i < n { list[i].0.as_str() } else { "+ Добавить" }; w = self.g.width(t, F::Reg, st.size).min(130.) + 2. * p; }
            if st.label == Lb::Text { let t = if i < n { list[i].0.to_lowercase() } else { "+".into() }; w = self.g.width(&t, F::Reg, st.size).min(120.) + 6.; }
            if st.wrap && x > 0. && x + w > d.w + 0.5 { x = 0.; y += st.cell.1 + st.gap; }
            pos.push(r(x, y, w, st.cell.1)); if st.down { y += st.cell.1 + st.gap; } else { x += w + st.gap; }
        }
        // when not everything fits, the last visible place is always the "+", and the rest turn like pages
        let cols = ((d.w + st.gap + 0.5) / (st.cell.0 + st.gap)).floor().max(1.) as usize; let rows = if st.wrap { ((d.h + st.gap + 0.5) / (st.cell.1 + st.gap)).floor().max(1.) as usize } else { 1 }; let fit = cols * rows;
        let paged = st.cell.0 > 0. && !st.down && n + 1 > fit; let o0 = self.dock_off.round() as usize;
        if paged { let step = if st.wrap { cols } else { 1 }; let mo = n + 1 - fit; if self.live && self.inp.wheel != 0. && d.has(self.inp.m) { let t = o0 as i32 - self.inp.wheel.signum() as i32 * step as i32; self.dock_off = t.clamp(0, mo as i32) as f32; self.busy = true; } self.dock_off = self.dock_off.clamp(0., mo as f32); let o = self.dock_off as usize;
            for i in 0..=n { let k = if i == n { fit as i32 - 1 } else if i >= o + fit - 1 { i as i32 - o as i32 + 1000 } else if i < o { -1000 + i as i32 } else { (i - o) as i32 }; let far = k < 0 || k >= 1000; let k = if k >= 1000 { fit } else { k.max(0) as usize }; pos[i] = r((k % cols) as f32 * (st.cell.0 + st.gap) + if far && !st.wrap { if i < o { -30. } else { 0. } } else { 0. }, (k / cols) as f32 * (st.cell.1 + st.gap), if far { 0. } else { st.cell.0 }, st.cell.1); } }
        let last = pos[n]; let vert = st.down || st.wrap; let maxo = if paged { 0. } else if vert { (last.bottom() - d.h).max(0.) } else { (last.right() - d.w).max(0.) };
        if self.live && self.inp.wheel != 0. && d.has(self.inp.m) { self.dock_off = (self.dock_off - self.inp.wheel.signum() * (if vert { st.cell.1 } else { last.w } + st.gap)).clamp(0., maxo); self.busy = true; }
        if !paged { self.dock_off = self.dock_off.clamp(0., maxo); } let off = if paged { 0. } else { self.ease(id("doff", 0), self.dock_off, 14.) }; let (ox, oy) = if vert { (d.x, d.y - off) } else { (d.x - off, d.y) };
        let m = self.inp.m; let near = |lim: usize| (0..lim).filter(|i| pos[*i].w > 0.).min_by(|a, b| { let f = |i: usize| { let q = pos[i]; (ox + q.cx() - m.0).powi(2) + (oy + q.cy() - m.1).powi(2) }; f(*a).total_cmp(&f(*b)) }).unwrap_or(0);
        self.dock_at = near(n + 1);
        if self.dock_drag.is_some() && !self.inp.down { self.dock_drag = None; self.acts.push(Act::Save); self.busy = true; }
        if let Some(p) = self.dock_drag.clone() { let to = near(n.max(1)); if let Some(v) = self.cfg.dock.as_mut() { if let Some(i) = v.iter().position(|x| x.1 == p) { if i != to && to < v.len() { let e = v.remove(i); v.insert(to, e); self.busy = true; } } } }
        let clip = maxo > 0.; let area = r(d.x - 3., d.y - 6., d.w + 6., d.h + 12.); if clip { self.g.clip(area); } let pc = self.clip; if clip { self.clip = Some(area); }
        let mut del = None; let list = self.cfg.dock.clone().unwrap_or_default();
        for (i, (name, p)) in list.into_iter().enumerate() {
            let mine = self.dock_drag.as_ref() == Some(&p); let t = pos[i.min(n)]; let seen = self.ease(id(&p, 24), if t.w > 0. { 1. } else { 0. }, 18.); if seen < 0.02 { self.ease(id(&p, 21), t.x, 1000.); self.ease(id(&p, 23), t.y, 1000.); continue }
            let px = self.ease(id(&p, 21), t.x, 16.); let py = self.ease(id(&p, 23), t.y, 16.); let mut a = r(ox + px, oy + py, if t.w > 0. { t.w } else { st.cell.0 }, t.h);
            if mine { if st.down { a.y = m.1 - a.h / 2.; } else { a.x = m.0 - a.w / 2.; if st.wrap { a.y = m.1 - a.h / 2.; } } }
            if a.right() < d.x - 2. || a.x > d.right() + 2. || a.bottom() < d.y - 2. || a.y > d.bottom() + 2. { continue }
            let cross = r(a.right() - if matches!(st.label, Lb::Text) { 6. } else { 14. }, a.y - 5., 18., 18.); let on_x = self.live && self.inp.inside && cross.has(m);
            let h = self.hit(id("dock", 0) ^ id(&p, 0), a); let op = self.g.op; self.g.op = op * if mine { 0.85 } else { seen };
            self.dock_item(&name, &p, a, st, h.h, h.p); self.g.op = op;
            if h.click && !on_x { let it = desk::pin_item(&name, &p); self.launch(it); }
            if h.over && self.inp.rclick { self.acts.push(Act::DockMenu(p.clone())); }
            if h.held && !self.dragged && ((m.0 - self.inp.press_at.0).abs() + (m.1 - self.inp.press_at.1).abs()) * self.vw.0 > 9. { self.dragged = true; self.dock_drag = Some(p.clone()); }
            let hh = self.ease(id(&p, 22), if (h.over || on_x) && self.dock_drag.is_none() { 1. } else { 0. }, 16.);
            if hh > 0.02 { let c = self.mx(rgb(0x2A2C33), rgb(0xFF453A), if on_x { 1. } else { 0. }); self.g.circle(cross.cx(), cross.cy(), 8.5, c.a(0.95 * hh)); self.g.icon(icons::X, cross.cx(), cross.cy(), 10., if self.g.pal.light && on_x { pure(hh) } else { T1.a(hh) }, 2., false); }
            if on_x && self.inp.release && cross.has(self.inp.press_at) && !self.dragged { del = Some(p.clone()); }
        }
        // one more
        let a = r(ox + last.x, oy + last.y, last.w, last.h);
        if a.x < d.right() && a.y < d.bottom() {
            let h = self.hit(id("dplus", 0), a); let dz = if self.dropping && self.open { 1. } else { 0. };
            match st.label {
                Lb::Only(_) => { self.g.rline(a, st.rad, self.mx(rgb(0x3A3B40), T1, h.h.max(dz)), 1.); self.g.text("+ Добавить", a, F::Reg, st.size, rgb(0x8A8A8F), Al::C); }
                Lb::Text => self.g.text("+", a, F::Reg, st.size, self.mx(rgb(0x5F8F6F), T1, h.h.max(dz)), Al::C),
                Lb::Right => { self.g.rect(r(a.x, a.y, a.w, 2.), T1); self.g.icon(icons::PLUS, a.x + 11., a.y + 24., 20., T1, 2.2, false); self.g.text("Добавить", r(a.x + 34., a.y + 2., a.w - 34., a.h), F::Med, 16., T1.a(0.75 + 0.25 * h.h), Al::L); }
                _ => {
                    let q = self.dock_plate(a, st);
                    match st.plate { Pl::Ink(k) => self.g.rrect(q, st.rad, white(k * (1. + h.h))), Pl::Pearl => self.pearl(q, st.rad), Pl::Key => self.keycap(q, st.rad, None, 1. - h.p, h.h), Pl::Own if st.rad > 30. => self.g.rrect(q, st.rad, white(0.13 + 0.07 * h.h)), Pl::Line(k) => self.g.rline(q, st.rad, white(k * (1. + h.h)), 1.), _ => { self.g.rrect(q, st.rad, white(0.05 * h.h)); self.dashed(q, st.rad, white(0.34 + 0.3 * h.h)); } }
                    self.g.icon(icons::PLUS, q.cx(), if st.label == Lb::Inside { q.cy() } else { a.y + st.iy }, st.icon.min(26.) * 0.86, T1, 1.8, false);
                    if let Lb::Below(b) = st.label { self.g.at(if n == 0 { "Добавить" } else { "Ещё" }, a.cx(), a.y + b, a.w + st.gap, F::Reg, st.size, T2, Al::C); }
                }
            }
            if dz > 0. { self.g.rline(a.inset(-2.), st.rad + 2., rgb(0x64D2FF), 1.6); }
            if h.click { self.acts.push(Act::PickDock); }
        }
        if clip { self.clip = pc; self.g.unclip(); }
        if paged { let pages = if st.wrap { (n + 1 - fit + cols - 1) / cols + 1 } else { n + 2 - fit }; let cur = self.dock_off / if st.wrap { cols as f32 } else { 1. }; let y = d.bottom() + if st.wrap { 7. } else { 5. }; if pages <= 24 { for i in 0..pages { self.g.circle(d.cx() + (i as f32 - (pages - 1) as f32 / 2.) * 7., y, 1.7, white(if (i as f32 - cur).abs() < 0.6 { 0.8 } else { 0.25 })); } } }
        if let Some(p) = del { self.undock(&p); }
    }
    /// The box a shortcut stands on: the whole cell, or a square at its top when the name is below.
    fn dock_plate(&self, a: R, st: Dk) -> R { if let Lb::Below(_) = st.label { let h = st.iy * 2.; let w = if st.plate == Pl::Key { a.w } else { h }; r(a.cx() - w / 2., a.y, w, h) } else { a } }
    fn dashed(&self, a: R, rad: f32, c: Col) { let p = outline(a.inset(0.8), rad); let mut l = vec![]; let mut run = 0.; for i in 0..p.len() { let (s, e) = (p[i], p[(i + 1) % p.len()]); let len = ((e.0 - s.0).powi(2) + (e.1 - s.1).powi(2)).sqrt(); let mut t = 0.; while t < len { let ph = (run + t) % 8.; if ph < 4.5 { let q = (t + 4.5 - ph).min(len); let f = |k: f32| (s.0 + (e.0 - s.0) * k / len, s.1 + (e.1 - s.1) * k / len); l.push((f(t), f(q))); t = q + 0.01; } else { t += 8. - ph + 0.01; } } run += len; } self.g.strokes(&l, c, 1.3); }
    fn dock_item(&mut self, name: &str, p: &str, a: R, st: Dk, h: f32, pr: f32) {
        match st.label {
            Lb::Only(_) => { self.g.rrect(a, st.rad, white(0.08 * h)); self.g.rline(a, st.rad, self.mx(rgb(0x2C2D31), rgb(0x8A8A8F), h), 1.); self.g.text(name, a.inset(4.), F::Reg, st.size, T1, Al::C); return }
            Lb::Text => { self.g.text(&name.to_lowercase(), a, F::Reg, st.size, self.mx(rgb(0x5F8F6F), rgb(0x4ADE80), h), Al::L); return }
            _ => {}
        }
        let it = desk::pin_item(name, p); let q = self.dock_plate(a, st); let tint = self.tints.get(p).copied().unwrap_or([0.45, 0.5, 0.62]); let own = Col(tint[0], tint[1], tint[2], 1.);
        let lum = tint[0] * 0.3 + tint[1] * 0.59 + tint[2] * 0.11;
        let deep = Col(tint[0] * 0.8, tint[1] * 0.8, tint[2] * 0.8, 1.);
        match st.plate { Pl::None => self.g.rrect(q.inset(-3.), st.rad + 3., white(0.10 * h)), Pl::Ink(k) => self.g.rrect(q, st.rad, white(k * (1. + 0.8 * h))), Pl::Line(k) => { self.g.rrect(q, st.rad, white(0.08 * h)); self.g.rline(q, st.rad, white(k * (1. + h)), 1.) } Pl::Pearl => self.pearl(q, st.rad), Pl::Key => { let hex = |c: Col| ((c.0 * 255.) as u32) << 16 | ((c.1 * 255.) as u32) << 8 | (c.2 * 255.) as u32; self.keycap(r(q.x, q.y + 2. * pr, q.w, q.h), st.rad, Some((hex(deep), hex(Col(tint[0] * 0.5, tint[1] * 0.5, tint[2] * 0.5, 1.)))), 1. - pr, h) } Pl::Own => { self.g.rrect(q, st.rad, own); self.g.rrect(q, st.rad, pure(0.12 * h)); } }
        if st.label == Lb::Right { self.g.rect(r(a.x, a.y, a.w, 2.), T1); self.g.rrect(r(a.x, a.y + 2., a.w, a.h - 2.), 0., white(0.10 * h)); }
        let k = st.icon * (1. + 0.05 * h - 0.10 * pr); let (cx, cy) = if st.label == Lb::Right { (a.x + 11., a.y + 24.) } else { (q.cx(), a.y + st.iy + if st.plate == Pl::Key { 2. * pr } else { 0. }) };
        let ic = match self.icons.get(p) { Some(x) => Some(x.clone()), None => { self.icons.insert(p.to_string(), None); if let Some(d) = &self.l.desk { let _ = d.send(desk::Cmd::Icon(p.to_string(), (48. * self.g.s).ceil() as i32)); } None } };
        match ic.flatten() { Some(b) => self.g.image(&b, r(cx - k / 2., cy - k / 2., k, k), 0., false, 1.), None => self.g.icon(cat_info(it.cat).1, cx, cy, k * 0.72, if st.plate == Pl::Own || st.plate == Pl::Key { if lum > 0.55 { rgb(0x111113) } else { pure(1.) } } else { T1 }, 1.7, false) }
        match st.label {
            Lb::Below(b) => self.g.at(name, a.cx(), a.y + b, a.w + st.gap - 2., F::Reg, st.size, T1.a(0.92), Al::C),
            Lb::Inside => self.g.at(name, a.x + 10., a.bottom() - 13., a.w - 14., F::Med, st.size, if lum > 0.5 { rgb(0x0C1220) } else { pure(1.) }, Al::L),
            Lb::Right => self.g.text(name, r(a.x + 34., a.y + 2., a.w - 34., a.h), F::Med, 16., T1, Al::L), _ => {}
        }
    }

    // ---------- home ----------
    /// Where the cover lies on the home tab, in the drawing's coordinates, and how round it is.
    pub(super) fn art_home(&self) -> (R, f32) {
        match self.th().home {
            Home::Glass => (r(38., 92., 96., 96.), 18.), Home::Graphite => (r(23., 104., 84., 84.), 6.), Home::Chrono => (r(127., 141., 138., 138.), 69.),
            Home::Poster => (r(28., 428., 104., 104.), 18.), Home::Pearl => (r(424., 194., 84., 84.), 26.), _ => (r(0., 0., 0., 0.), 0.),
        }
    }
    /// How round the cover is in the pill, or none if the pill does not show it.
    pub(super) fn pill_cover(&self) -> Option<f32> { match self.th().home { Home::Glass | Home::Pearl => Some(0.5), _ => None } }
    fn home_own(&mut self, dv: f32) {
        match self.th().home {
            Home::Glass => self.h_glass(dv), Home::Graphite => self.h_graphite(), Home::Terminal => self.h_terminal(),
            Home::Chrono => self.h_chrono(), Home::Radio => self.h_radio(), Home::Poster => self.h_poster(), Home::Pearl => self.h_pearl(),
        }
    }
    fn quiet_cover(&mut self, a: R, rad: f32) { if !self.media.on { self.g.rrect(a, rad, white(0.10)); self.g.icon(icons::HEADPHONES, a.cx(), a.cy(), a.w * 0.36, T2, 1.8, false); } }

    fn h_glass(&mut self, dv: f32) {
        let t = |p: &mut App, a: R| { p.g.rrect(a, 22., white(0.08)); p.g.rline(a, 22., white(0.12), 1.); };
        let p = r(21., 75., 372., 190.); t(self, p); let (s, a) = self.song(); let m = self.media.clone(); self.quiet_cover(r(38., 92., 96., 96.), 18.);
        self.g.at(if m.on { &m.app } else { "Плеер" }, 148., 107., 180., F::Reg, 11., T1.a(0.6), Al::L); self.g.at(&s, 148., 129., 228., F::Semi, 16., T1, Al::L); self.g.at(&a, 148., 149., 228., F::Reg, 13., T1.a(0.7), Al::L);
        self.eq(372., 102., 15., 5); self.transport(209., 178., 45., 21., 27., None, T1); self.sess(362., 178., T2);
        let (q, _) = self.played(); self.g.at(&mmss(q), 38., 214., 40., F::Reg, 11., T1.a(0.75), Al::L); let tt = self.total(); self.g.at(&tt, 376., 214., 40., F::Reg, 11., T1.a(0.75), Al::R); let c = self.acol(); self.seek_bar(r(70., 208., 272., 4.), c);
        self.vol_line(36., 237., 316., T1); self.g.at(&format!("{}", (self.audio.vol * 100.).round() as i32), 376., 241., 30., F::Semi, 11., T1, Al::R);
        let (op, live) = (self.g.op, self.live);
        if dv < 0.999 {
            self.g.op = op * (1. - dv); self.live = live && dv < 0.5;
            let w = r(405., 75., 164., 190.); t(self, w); let (d, n, f, c) = self.sky(); if !self.weather.ok { self.sky_press(w); }
            self.g.at(&c, 422., 104., 130., F::Reg, 12., T1.a(0.7), Al::L); self.g.trk(&d, 420., 144., F::X, 42., -0.02, T1, Al::L); self.g.at(&n, 422., 165., 136., F::Med, 12., T1, Al::L); self.g.at(&f, 422., 181., 136., F::Reg, 11.5, T2, Al::L);
            if self.weather.ok { let (ic, col, _) = wicon(self.weather.code, self.weather.day); self.g.icon(ic, 534., 131., 32., col, 1.9, false); }
            for (i, (wd, _, hi, _)) in self.next_days().into_iter().enumerate() { let (ic, col, _) = wicon(self.weather.days[i + 1].1, true); let x = 437. + 50. * i as f32; self.g.icon(ic, x, 220., 17., col, 1.8, false); self.g.at(&format!("{wd} {hi}"), x, 245., 52., F::Reg, 11., T1.a(0.85), Al::C); }
            let c = r(581., 75., 298., 190.); t(self, c); self.month(598., 125., 143., 37.7, 18., 11., T1.a(0.8), Some(T2), (r(-18.8, -11., 37.7, 14.5), 10., T1, rgb(0x15161A)), (598., 103., 13., F::Semi, T1), 857.);
        }
        if dv > 0.001 { self.g.op = op * dv; self.live = live && dv >= 0.5; let f = self.g.fonts_now; self.day_card(r(405. + 14. * (1. - dv), 75., 474., 190.)); self.g.fonts_now = f; }
        self.g.op = op; self.live = live;
        let d = r(21., 281., 372., 98.); t(self, d); self.dock(r(d.x + 12., d.y + 17., d.w - 24., 70.), Dk { cell: (58., 66.), gap: 0., rad: 13., plate: Pl::None, icon: 44., iy: 22., label: Lb::Below(61.), size: 11., down: false, wrap: false });
        let s = r(405., 281., 474., 98.); t(self, s); let v = self.sysv();
        for (i, n) in ["Процессор", "Память", "Диск"].into_iter().enumerate() { let x = 465. + 118.4 * i as f32; self.g.at(&format!("{}%", v[i].1), x, 331., 100., F::Semi, 22., if v[i].2 { ORANGE } else { T1 }, Al::C); self.g.at(n, x, 347., 100., F::Reg, 11., T1.a(0.7), Al::C); }
        if let Some((p, ch)) = self.stats.bat { self.g.at(&format!("{}%", (p * 100.) as i32), 819., 331., 100., F::Semi, 22., T1, Al::C); self.g.at(if ch { "Зарядка" } else { "Батарея" }, 819., 347., 100., F::Reg, 11., T1.a(0.7), Al::C); }
        else { self.g.at(&format!("↓ {}", speed(self.stats.down)), 819., 319., 110., F::Semi, 14., T1, Al::C); self.g.at(&format!("↑ {}", speed(self.stats.up)), 819., 335., 110., F::Reg, 11.5, T1.a(0.8), Al::C); self.g.at("Сеть", 819., 352., 100., F::Reg, 11., T1.a(0.7), Al::C); }
    }
    fn h_graphite(&mut self) {
        let (dim, mid, ln) = (rgb(0x8A8A8F), rgb(0xB5B5BA), rgb(0x222327)); let hd = 471.; self.g.rect(r(363., 54., 1., hd - 54.), ln); self.g.rect(r(632., 54., 1., hd - 54.), ln);
        let (s, a) = self.song(); let m = self.media.clone(); self.quiet_cover(r(23., 104., 84., 84.), 6.);
        let cap = |p: &mut App, t: &str, x: f32, y: f32| { p.g.trk(&t.to_uppercase(), x, y, F::Reg, 10., 0.12, rgb(0x8A8A8F), Al::L); };
        cap(self, &if m.on { format!("Сейчас играет · {}", m.app) } else { "Плеер".into() }, 23., 86.); let n = self.title2(&s, 123., if s.chars().count() > 22 { 132. } else { 143. }, 218., F::Semi, 20., 23., T1); self.g.at(&a, 123., if n > 1 { 176. } else { 165. }, 218., F::Reg, 13., dim, Al::L); self.sess(330., 83., dim);
        let (q, _) = self.played(); self.g.at(&mmss(q), 23., 215., 60., F::Disp, 11., dim, Al::L); let t = self.total(); self.g.at(&t, 341., 215., 60., F::Disp, 11., dim, Al::R); self.seek_bar(r(60., 210., 243., 2.), T1);
        for (i, x, w) in [(0, 23., 46.), (1, 77., 60.), (2, 145., 46.)] {
            let b = r(x, 234., w, 37.); let h = self.hit(id("gb", i), b); let on = [m.can_prev, m.on, m.can_next][i];
            if i == 1 { self.g.rrect(b, 6., white(0.93 + 0.07 * h.h)); self.play_mark(b.cx(), b.cy(), 17., rgb(0x0E0E11)); } else { self.g.rrect(b, 6., white(0.08 * h.h)); self.g.rline(b, 6., rgb(0x2C2D31), 1.); self.g.icon(if i == 0 { PREV } else { NEXT }, b.cx(), b.cy(), 15., T1.a(if on { 1. } else { 0.4 }), 1., true); }
            if h.click && on { match i { 0 => self.cmd(media::Cmd::Prev), 1 => self.toggle_play(), _ => self.cmd(media::Cmd::Next) } }
        }
        self.vol_line(208., 252.5, 88., T1); self.g.at(&format!("{:>3}", (self.audio.vol * 100.).round() as i32), 341., 257., 50., F::Disp, 11., dim, Al::R);
        cap(self, "Закреплённые", 23., 367.); self.dock(r(23., 385., 326., 64.), Dk { cell: (0., 29.), gap: 6., rad: 6., plate: Pl::None, icon: 0., iy: 0., label: Lb::Only(11.), size: 12., down: false, wrap: true });
        // weather
        let (d, n, f, c) = self.sky(); if !self.weather.ok { self.sky_press(r(376., 66., 240., 130.)); } cap(self, &format!("Погода · {c}"), 385.7, 86.); self.g.trk(&d, 383., 149., F::X, 64., -0.04, T1, Al::L); let l = if f.is_empty() { n } else { format!("{n}, {f}") }; self.g.at(&l, 385.7, 177., 236., F::Reg, 13., mid, Al::L);
        let days = self.next_days(); for (i, (_, w, hi, lo)) in days.iter().enumerate() { let y = 204. + 36. * i as f32; self.g.rect(r(385.7, y, 223.7, 1.), ln); self.g.at(w, 385.7, y + 23., 120., F::Reg, 13., T1, Al::L); self.g.at(&format!("{hi} / {lo}"), 609.4, y + 23., 100., F::Disp, 12.5, mid, Al::R); } if !days.is_empty() { self.g.rect(r(385.7, 204. + 36. * days.len() as f32, 223.7, 1.), ln); }
        // system
        cap(self, "Система", 654.3, 86.); let v = self.sysv();
        for (i, n) in ["Процессор", "Память", "Диск"].into_iter().enumerate() { let y = 115. + 38. * i as f32; self.g.at(n, 654.3, y, 120., F::Reg, 13., T1, Al::L); self.g.at(&format!("{}%", v[i].1), 879., y, 60., F::Disp, 12.5, T1, Al::R); self.g.rect(r(654.3, y + 10., 224.7, 3.), rgb(0x2C2D31)); self.g.rect(r(654.3, y + 10., 224.7 * v[i].0, 3.), T1); }
        let (nm, nv) = if let Some((p, ch)) = self.stats.bat { (if ch { "Зарядка" } else { "Батарея" }, format!("{}%", (p * 100.) as i32)) } else { ("Сеть", format!("↓ {}", speed(self.stats.down))) }; self.g.at(nm, 654.3, 229., 100., F::Reg, 13., mid, Al::L); self.g.at(&nv, 879., 229., 140., F::Disp, 12.5, mid, Al::R);
        let h = self.day_link(1, r(648., 250., 236., 206.)); self.g.rrect(r(646., 250., 242., 150.), 6., white(0.05 * h)); cap(self, "Сегодня", 654.3, 265.);
        let td = self.todo(); if td.is_empty() { self.g.at("Дел нет", 654.3, 294., 200., F::Reg, 13., dim, Al::L); } for (i, t) in td.iter().take(5).enumerate() { let y = 294. + 25. * i as f32; self.g.at("—", 654.3, y, 14., F::Disp, 12.5, dim, Al::L); self.g.at(t, 672., y, 207., F::Reg, 13., if i == 0 { T1 } else { mid }, Al::L); }
    }
    fn h_terminal(&mut self) {
        let (g, d, ln) = (rgb(0x4ADE80), rgb(0x5F8F6F), rgb(0x1F5D36));
        let bx = |p: &mut App, a: R, t: &str| { p.g.rline(a, 0., rgb(0x1F5D36), 1.); let t = t.to_uppercase(); let w = p.g.trk(&t, a.x + 17., a.y + 4., F::Reg, 11., 0.08, Col(0., 0., 0., 0.004), Al::L); p.g.rect(r(a.x + 11., a.y - 2., w + 12., 5.), rgb(0x050806)); p.g.trk(&t, a.x + 17., a.y + 4., F::Reg, 11., 0.08, rgb(0x4ADE80), Al::L); };
        let blocks = |p: &mut App, x: f32, y: f32, n: usize, v: f32, c: Col| { let k = (n as f32 * v).round(); p.g.rect(r(x, y - 10.5, 7.8 * n as f32, 14.), c.a(0.20)); for i in 0..n { p.g.rect(r(x + 7.8 * i as f32 + 2.6, y - 8., 2.6, 2.6), c.a(0.22)); p.g.rect(r(x + 7.8 * i as f32 + 2.6, y - 2.2, 2.6, 2.6), c.a(0.22)); } p.g.rect(r(x, y - 10.5, 7.8 * k, 14.), c); };
        bx(self, r(17., 56., 480., 122.), "плеер"); let (s, a) = self.song(); let m = self.media.clone(); let asc = if m.on && self.ascii.len() == 48 { self.ascii.clone() } else { vec![0.25; 48] };
        for (i, v) in asc.iter().enumerate() { let q = [0.16, 0.36, 0.62, 1.][((v * 3.99) as usize).min(3)]; self.g.rect(r(32. + 5.42 * (i % 8) as f32, 74.5 + 9.45 * (i / 8) as f32, 5.45, 9.5), g.a(q)); }
        self.g.at(&s, 89.4, 88., 380., F::Semi, 13., pure(1.), Al::L); self.g.at(&if m.on { format!("{a} · {}.exe", m.app.to_lowercase()) } else { a }, 89.4, 109., 390., F::Reg, 13., d, Al::L);
        let (q, f) = self.played(); let two = |t: String| if t.len() < 5 { format!("0{t}") } else { t }; self.g.at(&two(mmss(q)), 89.4, 136., 60., F::Reg, 13., T1, Al::L); let l = r(136.2, 122., 187.2, 18.); let k = id("tseek", 0); let h = self.hit(k, l); let mx = self.inp.m.0; if m.on { self.seek_to(h.held.then_some(((mx - l.x) / l.w).clamp(0., 1.)), self.active == k && self.inp.release); }
        self.g.rect(r(l.x, 130.8, l.w, 1.), d); self.g.rect(r(l.x, 129.8, l.w * f, 3.), g); let t = self.total(); self.g.at(&if t.contains(':') { two(t) } else { t }, 331., 136., 60., F::Reg, 13., T1, Al::L);
        for (i, x, w, t) in [(0, 89.4, 31.2, "◀◀"), (1, 128.4, 74.5, ""), (2, 210.7, 31.2, "▶▶")] {
            let b = r(x, 147., w, 19.); let h = self.hit(id("gb", i), b); let on = [m.can_prev, m.on, m.can_next][i]; let _ = t;
            if i == 1 { self.g.rect(b, g.a(0.85 + 0.15 * h.h)); self.play_mark(b.x + 13., b.cy(), 12., rgb(0x050807)); self.g.at(if m.playing { "пауза" } else { "пуск" }, b.x + 24., 161., 50., F::Semi, 13., rgb(0x050807), Al::L); }
            else { self.g.at("[", b.x, 161., 10., F::Reg, 13., self.mx(d, g, h.h), Al::L); self.g.at("]", b.right(), 161., 10., F::Reg, 13., self.mx(d, g, h.h), Al::R); self.g.icon(if i == 0 { PREV } else { NEXT }, b.cx(), b.cy() + 0.5, 12., T1.a(if on { 1. } else { 0.4 }), 0.5, true); }
            if h.click && on { match i { 0 => self.cmd(media::Cmd::Prev), 1 => self.toggle_play(), _ => self.cmd(media::Cmd::Next) } }
        }
        let v = self.vol_drag.unwrap_or(self.audio.vol); let l = r(294., 147., 117., 19.); let h = self.hit(id("mute", 0), r(256., 147., 34., 19.)); if h.click { self.aud(audio::Cmd::Mute); } self.g.at("vol", 259.7, 161., 40., F::Reg, 13., if self.audio.mute { rgb(0xFF6B6B) } else { self.mx(d, g, h.h) }, Al::L);
        let h = self.hit(id("tvol", 0), l); let n = h.held.then_some(((mx - l.x) / l.w).clamp(0., 1.)); let up = self.active == id("tvol", 0) && self.inp.release; self.vol_set(n, up); if h.over && self.inp.wheel != 0. { let n = (v + self.inp.wheel * 0.02).clamp(0., 1.); self.audio.vol = n; self.aud(audio::Cmd::Vol(n)); self.busy = true; } blocks(self, l.x, 160.5, 15, if self.audio.mute { 0. } else { v }, d); self.g.at(&format!("{}%", (v * 100.).round() as i32), 419., 161., 50., F::Reg, 13., d, Al::L); self.sess(478., 82., d);
        bx(self, r(17., 196., 480., 228.), "система"); let v = self.sysv(); for (i, n) in ["cpu", "mem", "disk c:"].into_iter().enumerate() { let y = 228. + 24. * i as f32; let c = if v[i].2 { ORANGE } else { g }; self.g.at(n, 32., y, 90., F::Reg, 13., d, Al::L); blocks(self, 122., y, 38, v[i].0, c); self.g.at(&format!("{}%", v[i].1), 482.4, y, 60., F::Reg, 13., if v[i].2 { ORANGE } else { T1 }, Al::R); }
        self.g.at("net", 32., 300., 60., F::Reg, 13., d, Al::L); self.g.at(&format!("↓ {}  ↑ {}", speed(self.stats.down), speed(self.stats.up)), 122., 300., 300., F::Reg, 13., T1, Al::L); if let Some((p, ch)) = self.stats.bat { self.g.at("bat", 32., 324., 60., F::Reg, 13., d, Al::L); self.g.at(&format!("{}%{}", (p * 100.) as i32, if ch { " +" } else { "" }), 122., 324., 100., F::Reg, 13., T1, Al::L); }
        self.g.rect(r(32., 338., 450., 1.), ln.a(0.6)); self.g.at("todo", 32., 361., 60., F::Reg, 13., d, Al::L); let td = self.todo(); for (i, t) in td.iter().take(3).enumerate() { self.g.at(&format!("- {t}"), 122., 361. + 21. * i as f32, 360., F::Reg, 13., T1, Al::L); } if td.is_empty() { self.g.at("пусто", 122., 361., 100., F::Reg, 13., d, Al::L); }
        bx(self, r(515.4, 56., 369.6, 99.), "погода"); let (t, n, f, c) = self.sky(); if !self.weather.ok { self.sky_press(r(515., 56., 369., 99.)); } let w = self.g.trk(&format!("{t}{}", if self.weather.ok { "C" } else { "" }), 530.4, 111., F::Disp, 42., 0., pure(1.), Al::L); let x = 530.4 + w + 16.; self.g.at(&c.to_lowercase(), x, 92., 885. - x - 8., F::Reg, 13., T1, Al::L); self.g.at(&if f.is_empty() { n.to_lowercase() } else { format!("{} · {}", n.to_lowercase(), f.replace("ощущается", "ощ.")) }, x, 109., 885. - x - 8., F::Reg, 13., d, Al::L);
        let t = self.next_days().iter().map(|w| format!("{} {}/{}", w.0, w.2, w.3)).collect::<Vec<_>>().join("  "); self.g.at(&t, 530.4, 138., 350., F::Reg, 13., d, Al::L);
        let nn = self.now; let tot = nn.y * 12 + nn.mo.max(1) as i32 - 1 + self.cal_off; let t = format!("{} {}", MONN[tot.rem_euclid(12) as usize], tot.div_euclid(12)); bx(self, r(515.4, 173., 369.6, 251.), &t);
        self.month(526., 212., 244., 49.8, 31., 13., d, None, (r(-13., -15., 26., 20.), 0., g, rgb(0x050807)), (700., 182., 0., F::Reg, d), 866.);
        self.g.at("run", 33., 459., 40., F::Reg, 12., T1, Al::L); self.dock(r(66., 443., 580., 24.), Dk { cell: (0., 24.), gap: 14., rad: 0., plate: Pl::None, icon: 0., iy: 0., label: Lb::Text, size: 12., down: false, wrap: false });
    }
    fn dial(&mut self, x: f32, y: f32, rad: f32) {
        self.g.circle(x, y, rad + 7., rgb(0x07130F)); self.g.rim(x, y, rad + 7., 2.5, &[(0., rgb(0xFFF6DE)), (0.5, rgb(0x7D7358)), (1., rgb(0xE9DDBB))]);
        self.g.rgrad(x, y, rad, x, y - rad * 0.24, rad * 1.4, &[(0., rgb(0x1F5A45)), (0.7, rgb(0x103528)), (1., rgb(0x0A231A))]);
    }
    /// Marks between two angles, the first and the last included.
    fn marks(&self, x: f32, y: f32, r1: f32, len: f32, n: i32, a0: f32, a1: f32, c: Col, w: f32) { let full = a1 - a0 >= 359.9; let v: Vec<_> = (0..if full { n } else { n + 1 }).map(|i| { let a = (a0 + (a1 - a0) * i as f32 / n as f32).to_radians(); let (s, k) = (a.sin(), -a.cos()); ((x + (r1 - len) * s, y + (r1 - len) * k), (x + r1 * s, y + r1 * k)) }).collect(); self.g.strokes(&v, c, w); }
    fn h_chrono(&mut self) {
        let (cr, dim, or) = (rgb(0xEFE6CF), rgb(0xA9BCAE), rgb(0xFF7A3E)); let pol = |x: f32, y: f32, l: f32, a: f32| { let a = a.to_radians(); (x + l * a.sin(), y - l * a.cos()) };
        // the clock
        let (cx, cy, rd) = (520., 248., 184.); self.dial(cx, cy, rd); self.marks(cx, cy, rd - 8., 7., 300, 0., 360., cr, 0.6); self.marks(cx, cy, rd - 8., 12., 60, 0., 360., cr, 1.2);
        for i in 0..12 { if [3, 6, 9].contains(&i) { continue } let a = i as f32 * 30.; if i == 0 { for k in [-6., 6.] { self.g.rect(r(cx + k - 2.8, cy - rd + 24., 5.6, 32.), cr); } } else { let (s, k) = (a.to_radians().sin(), -a.to_radians().cos()); let (p, q) = ((cx + (rd - 26.) * s, cy + (rd - 26.) * k), (cx + (rd - 51.) * s, cy + (rd - 51.) * k)); self.g.line(p, q, cr, 5.6); } }
        let v = self.sysv();
        for (i, (dx, dy, n)) in [(-87., 0., "ЦП"), (87., 0., "ОЗУ"), (0., 87., "ДИСК")].into_iter().enumerate() {
            let (x, y) = (cx + dx, cy + dy); self.g.circle(x, y, 45., rgb(0x081A14)); self.g.ring(x, y, 45., 1., 0., cr, cr.a(0.35)); self.marks(x, y, 41., 5., 20, 0., 360., cr, 0.9);
            self.g.at(&format!("{}%", v[i].1), x, y + 20., 60., F::Med, 14.5, cr, Al::C); self.g.at(n, x, y + 34., 60., F::Med, 11., dim, Al::C); let a = -135. + 270. * v[i].0; self.g.line(pol(x, y, 9., a + 180.), pol(x, y, 35., a), or, 2.2); self.g.circle(x, y, 3.5, or);
        }
        self.g.at("Capsule", cx - 4., cy - 91., 120., F::Med, 18., cr, Al::C); let n = self.now;
        let h = self.day_link(1, r(cx - 60., cy - 109., 120., 58.)); let w = r(cx - 21. - h, cy - 80. - h, 34. + 2. * h, 24. + 2. * h); self.g.rrect(w, 4., cr); self.g.text(&n.d.to_string(), w, F::Semi, 18., rgb(0x0D211B), Al::C); if self.noted() { self.g.circle(w.right() + 1., w.y, 4., or); }
        let mi = n.mi as f32; let hand = |p: &App, a: f32, l: f32, w: f32, o: f32, c: Option<Col>| { let (s, k) = (a.to_radians().sin(), -a.to_radians().cos()); let q = (cx + l * 0.28 * s, cy + l * 0.28 * k + o); let e = (cx + l * s, cy + l * k + o); p.g.line((cx, cy + o), q, c.unwrap_or(cr), 4.); p.g.line(q, e, c.unwrap_or(cr), w); if c.is_none() { p.g.line(q, e, rgb(0x0D211B), w * 0.28); } };
        let (ha, ma) = ((n.h % 12) as f32 * 30. + mi * 0.5, mi * 6.); for (a, l, w) in [(ha, 100., 11.), (ma, 150., 9.)] { for o in [3., 6.] { hand(self, a, l, w, o, Some(rgb(0x000000).a(0.22))); } hand(self, a, l, w, 0., None); }
        // the thin hand shows how loud it is: drag it or turn the wheel over the clock
        let vol = if self.audio.mute { 0. } else { self.vol_drag.unwrap_or(self.audio.vol) }; let a = -150. + 300. * vol; self.g.line(pol(cx, cy, 44., a + 180.), pol(cx, cy, rd - 14., a), or, 2.); self.g.circle(cx, cy, 8., or); self.g.circle(cx, cy, 3., rgb(0x0D211B));
        let k = id("cvol", 0); let (dx, dy) = (self.inp.m.0 - cx, self.inp.m.1 - cy); let dd = (dx * dx + dy * dy).sqrt(); let e = pol(cx, cy, rd - 40., a); let near = ((self.inp.m.0 - e.0).powi(2) + (self.inp.m.1 - e.1).powi(2)).sqrt() < 26. || self.active == k;
        let h = self.hit(k, if near { r(cx - rd, cy - rd, rd * 2., rd * 2.) } else { r(-9999., 0., 0., 0.) }); let n = h.held.then(|| ((dx.atan2(-dy).to_degrees() + 150.) / 300.).clamp(0., 1.)); let up = self.active == k && self.inp.release; self.vol_set(n, up);
        if self.live && dd < rd && self.inp.wheel != 0. { let n = (vol + self.inp.wheel * 0.02).clamp(0., 1.); self.audio.vol = n; self.aud(audio::Cmd::Vol(n)); self.busy = true; }
        // the player
        let (x, y, rd) = (196., 210., 104.); self.dial(x, y, rd); self.marks(x, y, rd - 6., 7., 72, 0., 360., cr, 0.9); self.seek_ring(x, y, rd - 21., 4., or, cr.a(0.16), cr); if !self.media.on { self.g.circle(x, y, 69., rgb(0x081A14)); self.g.icon(icons::HEADPHONES, x, y, 44., dim, 1.8, false); }
        let (s, a) = self.song(); let (q, _) = self.played(); self.g.at(&s, x, 354., 226., F::Med, 19., cr, Al::C); self.g.at(&if self.media.on { format!("{a} · {}", mmss(q)) } else { a }, x, 377., 220., F::Reg, 15., dim, Al::C); self.transport(x, 419., 62., 20., 21., Some((26., cr, rgb(0x0D211B))), cr); self.sess(x + 100., 419., dim);
        self.vol_line(130., 465., 132., cr);
        // the thermometer
        let (x, y, rd) = (844., 210., 104.); self.dial(x, y, rd); self.marks(x, y, rd - 6., 11., 8, -120., 120., cr, 2.); self.marks(x, y, rd - 6., 6., 40, -120., 120., cr, 0.9); let (d, n, f, c) = self.sky(); if !self.weather.ok { self.sky_press(r(x - rd, y - rd, rd * 2., rd * 2. + 70.)); }
        let base = if self.weather.ok && self.weather.temp > 28. { 0. } else if self.weather.ok && self.weather.temp < -8. { -30. } else { -10. }; for i in 0..5 { let p = pol(x, y, rd - 29., -120. + 60. * i as f32); self.g.at(&format!("{}", base as i32 + 10 * i).replace('-', "−"), p.0, p.1 + 5., 40., F::Med, 13., dim, Al::C); }
        if self.weather.ok { let a = -120. + 240. * ((self.weather.temp - base) / 40.).clamp(0., 1.); self.g.line(pol(x, y, 51., a), pol(x, y, rd - 21., a), or, 4.); }
        self.g.at(&d, x + 5., y + 15., 130., F::Disp, 54., cr, Al::C); self.g.at(&c, x, y + 57., 130., F::Med, 14.5, dim, Al::C); self.g.at(&n, x, 354., 220., F::Med, 19., cr, Al::C); let t = self.next_days().iter().map(|w| format!("{} {}", w.0, w.2)).collect::<Vec<_>>().join(" · "); self.g.at(&if t.is_empty() { f } else { t }, x, 377., 220., F::Reg, 15., dim, Al::C);
        let cnt = self.cfg.dock.as_ref().map(|d| d.len()).unwrap_or(0) as f32 + 1.; let w = (cnt * 56. - 10.).min(214.); self.dock(r(x - w / 2., 396., w, 46.), Dk { cell: (46., 46.), gap: 10., rad: 23., plate: Pl::Line(0.3), icon: 26., iy: 23., label: Lb::None, size: 11., down: false, wrap: false });
    }
    /// A knob: how far it is turned, 0 to 1; gives where it is being turned to, and whether it was let go or just pressed.
    fn knob(&mut self, n: &str, x: f32, y: f32, rad: f32, v: f32) -> (Option<f32>, bool, bool) {
        let k = id(n, 0); let e = rad + 18.; let h = self.hit(k, r(x - e, y - e, e * 2., e * 2.)); let mut to = None;
        let moved = (self.inp.m.0 - self.inp.press_at.0).abs() + (self.inp.m.1 - self.inp.press_at.1).abs() > 3.;
        if h.held && (moved || rad > 50.) { let a = (self.inp.m.0 - x).atan2(y - self.inp.m.1).to_degrees(); to = Some(((a + 135.) / 270.).clamp(0., 1.)); } if h.over && self.inp.wheel != 0. { to = Some((v + self.inp.wheel * 0.02).clamp(0., 1.)); }
        let v = to.unwrap_or(v); self.marks(x, y, rad + 17., 7., 30, -135., 135., rgb(0x23231F), 1.3); self.g.shadow(r(x - rad, y - rad, rad * 2., rad * 2.), rad, 8., 12., 0.17);
        self.g.lgrad(r(x - rad, y - rad, rad * 2., rad * 2.), rad, (x, y - rad), (x, y + rad), &[(0., pure(1.)), (1., rgb(0xA9A69B))]); let q = rad * 0.84; self.g.lgrad(r(x - q, y - q, q * 2., q * 2.), q, (x, y - q), (x, y + q), &[(0., rgb(0xD9D6CB)), (1., rgb(0xF7F5EF))]);
        let a = (-135. + 270. * v).to_radians(); self.g.line((x + rad * 0.5 * a.sin(), y - rad * 0.5 * a.cos()), (x + rad * 0.76 * a.sin(), y - rad * 0.76 * a.cos()), rgb(0xFF5A1F), 5.);
        (to, self.active == k && self.inp.release, h.click && !moved)
    }
    fn h_radio(&mut self) {
        let m = self.media.clone(); let n = self.now; let ink = rgb(0x23231F); let s = r(32., 32., 632., 300.);
        self.g.rrect(r(s.x, s.y + 1.2, s.w, s.h), 22., pure(1.)); self.g.rrect(s, 22., rgb(0x17100C));
        let pal = self.g.pal; self.g.pal = themes::P_LCD; let l = T1; let lcd = l;
        let t = format!("{} {} {}", WDS[n.wd as usize % 7], n.d, MONS[(n.mo.max(1) - 1) as usize % 12]).to_uppercase(); let h = self.day_link(1, r(54., 52., 100., 30.)); self.g.at(&t, 60., 73., 150., F::X, 21., lcd, Al::L); if h > 0.02 { self.g.rect(r(60., 78., 64. * h, 1.5), lcd); } if self.noted() { self.g.circle(134., 67., 3.5, lcd); }
        let (d, w, _, c) = self.sky(); if !self.weather.ok { self.sky_press(r(230., 52., 160., 30.)); } self.g.at(&if self.weather.ok { format!("{} {}{d}", c, if self.weather.temp > 0. { "+" } else { "" }) } else { w.clone() }.to_uppercase(), 384., 73., 220., F::X, 21., lcd, Al::R);
        let t = self.time(); self.g.trk(&t, 58., 199., F::Disp, 150., -0.01, lcd, Al::L); let nd = self.next_days(); if self.weather.ok { self.g.at(&w.to_lowercase(), 384., 226., 150., F::X, 17., lcd.a(0.8), Al::R); if let Some(t) = nd.first() { self.g.at(&format!("завтра {} {}", t.2, t.3), 60., 226., 170., F::X, 17., lcd.a(0.8), Al::L); } }
        let v = self.sysv(); for (i, n) in ["Процессор", "Память", "Диск"].into_iter().enumerate() { let y = 254. + 26. * i as f32; self.g.at(n, 60., y, 100., F::X, 19., lcd, Al::L); for j in 0..20 { self.g.rect(r(162. + 8.6 * j as f32, y - 11., 6.6, 11.), lcd.a(if (j as f32) < v[i].0 * 20. { 1. } else { 0.15 })); } self.g.at(&format!("{}%", v[i].1), 384., y, 50., F::X, 19., lcd, Al::R); }
        self.g.rect(r(416., 54., 2., 256.), lcd.a(0.25)); let (so, ar) = self.song(); self.play_or(446., 66., m.playing, lcd); self.g.at(if !m.on { "ТИШИНА" } else if m.playing { "ИГРАЕТ" } else { "ПАУЗА" }, 462., 73., 120., F::X, 21., lcd, Al::L);
        let k = self.title2(&so, 446., 115., 192., F::Disp, 32., 34.6, lcd); self.g.at(&ar, 446., if k > 1 { 182. } else { 147. }, 190., F::X, 21., lcd, Al::L);
        for i in 0..12 { let q = if m.on { self.bars[i * 3 % 5] * (0.62 + 0.38 * (i as f32 * 1.9).sin()) } else { 0. }; let k = ((q * 11.).round() as i32).clamp(1, 11); for j in 0..11 { self.g.rect(r(446. + 16.3 * i as f32, 281. - 8. * j as f32, 11., 5.), lcd.a(if j < k { 1. } else { 0.13 })); } }
        let (q, f) = self.played(); self.g.at(&mmss(q), 446., 305., 60., F::X, 21., lcd, Al::L); let t = self.total(); self.g.at(&t, 636., 305., 60., F::X, 21., lcd, Al::R); self.g.pal = pal;
        // the knobs: loudness, the place in the track, the timer
        let vol = self.vol_drag.unwrap_or(self.audio.vol); let (to, up, _) = self.knob("kvol", 816., 168., 88., if self.audio.mute { 0. } else { vol }); self.vol_set(to, up); let hm = self.hit(id("mute", 0), r(750., 288., 130., 26.)); if hm.click { self.aud(audio::Cmd::Mute); }
        self.g.at(&if self.audio.mute { "Без звука".into() } else { format!("Громкость {}", (vol * 100.).round() as i32) }, 816., 304., 160., F::Reg, 14., if self.audio.mute { rgb(0xB83A08) } else { ink }, Al::C);
        let (to, up, _) = self.knob("kseek", 976., 90., 24., f); if m.on { self.seek_to(to, up); } self.g.at("Перемотка", 976., 144., 100., F::Reg, 13.5, ink, Al::C);
        let run = self.timer_end.is_some(); let left = self.timer_now(); let (to, up, tap) = self.knob("ktime", 976., 228., 24., (left / 3600.).min(1.)); if let (Some(v), false) = (to, run) { self.set_secs(((v * 60.).round() as i32) * 60); } if up && !tap && !run { self.acts.push(Act::Save); }
        if tap { if run { self.timer_left = left; self.timer_end = None; } else if left > 0.5 { self.timer_end = Some(Instant::now() + Duration::from_secs_f32(left)); } self.busy = true; } self.g.at(&if run { mmss(left.ceil() as f64) } else { format!("Таймер {}", (left / 60.).ceil() as i32) }, 976., 282., 100., F::Reg, 13.5, if run { rgb(0xB83A08) } else { ink }, Al::C);
        // the keys
        for (i, x, w) in [(0, 32., 76.), (1, 118., 122.), (2, 250., 76.)] {
            let b = r(x, 362., w, 64.); let h = self.hit(id("gb", i), b); let on = [m.can_prev, m.on, m.can_next][i]; let b = r(b.x, b.y + 2. * h.p, b.w, b.h); self.keycap(b, 12., if i == 1 { Some((0xFF5A20, 0xB33A0C)) } else { None }, 1. - h.p, h.h);
            if i == 1 { self.play_mark(b.cx(), b.cy(), 26., ink); } else { self.g.icon(if i == 0 { PREV } else { NEXT }, b.cx(), b.cy(), 21., ink.a(if on { 1. } else { 0.35 }), 1.5, true); } if h.click && on { match i { 0 => self.cmd(media::Cmd::Prev), 1 => self.toggle_play(), _ => self.cmd(media::Cmd::Next) } }
        }
        self.sess(348., 394., ink); self.dock(r(376., 362., 288., 88.), Dk { cell: (62., 84.), gap: 13., rad: 12., plate: Pl::Key, icon: 34., iy: 30., label: Lb::Below(81.), size: 12., down: false, wrap: false });
        for i in 0..19 { for j in 0..9 { self.g.circle(748. + 13. * i as f32, 404. + 13. * j as f32, 3.6, rgb(0x3A3933)); } }
    }
    fn play_or(&mut self, x: f32, y: f32, on: bool, c: Col) { if on { self.g.icon(PLAY, x + 6., y, 13., c, 0.5, true); } else { for k in [0., 6.] { self.g.rect(r(x + 1. + k, y - 5.5, 3.5, 11.), c); } } }
    fn h_poster(&mut self) {
        let k = rgb(0x140B09); let pa = rgb(0xF6EAD9); let t = self.time(); let n = self.now;
        // the time fills the sheet from edge to edge, however many digits it has
        let w = self.g.trk(&t, 0., 0., F::Disp, 100., -0.075, Col(0., 0., 0., 0.), Al::L) / 100.; let sz = (1010. / w.max(0.1)).min(411.); self.g.trk(&t, 520., 200. + sz * 0.3675, F::Disp, sz, -0.075, k, Al::C);
        let b = r(28., 428., 392., 104.); self.g.rrect(b, 18., k); let (s, a) = self.song(); let m = self.media.clone(); if !m.on { let p = self.g.pal; self.g.pal = themes::P_POSTER_IN; self.g.icon(icons::HEADPHONES, 80., 480., 44., pa, 2., false); self.g.pal = p; }
        let q = self.title2(&s, 148., if s.chars().count() < 13 { 474. } else { 460. }, 128., F::Semi, 18., 20., pa); self.g.at(&a, 148., if q > 1 { 503. } else { 496. }, 128., F::Reg, 14., rgb(0xCDBFAE), Al::L);
        let pal = self.g.pal; self.g.pal = themes::P_POSTER_IN; self.transport(345., 474., 46., 19., 20., Some((24., rgb(0xFF4327), k)), pa); self.seek_bar(r(148., 517., 254., 3.), rgb(0xFF4327)); self.sess(404., 442., pa); self.g.pal = pal;
        let v = self.sysv(); let (d, _, _, c) = self.sky(); let wd = WDF[n.wd as usize % 7]; let h = self.day_link(1, r(439., 428., 178., 50.)); self.g.rect(r(439., 430., 178., 46.), k.a(0.10 * h)); if !self.weather.ok { self.sky_press(r(439., 484., 178., 48.)); }
        for (x, y, l, val) in [(439., 428., wd.to_string(), n.d.to_string()), (439., 484., if c.is_empty() { "Погода".into() } else { c }, d), (636., 428., "Процессор, %".into(), v[0].1.to_string()), (636., 484., "Память, %".into(), v[1].1.to_string())] { self.g.rect(r(x, y, 178., 2.), k); self.g.at(&l, x, y + 43., 118., F::Med, 16., k, Al::L); self.g.trk(&val, x + 178., y + 43., F::Disp, 38., -0.04, k, Al::R); }
        if self.noted() { self.g.circle(444., 446., 4.5, k); }
        self.dock(r(833., 428., 178., 104.), Dk { cell: (178., 46.), gap: 12., rad: 0., plate: Pl::None, icon: 26., iy: 24., label: Lb::Right, size: 16., down: true, wrap: false });
    }
    fn h_pearl(&mut self) {
        let (t2, v2) = (rgb(0x5B5877), rgb(0x4B4868)); let n = self.now;
        // the pearl
        let (x, y, rd) = (208., 254., 148.); self.light(1, r(x - 165., 384., 330., 72.));
        self.light(0, r(x - rd, y - rd, rd * 2., rd * 2.));
        let (d, w, f, c) = self.sky(); if !self.weather.ok { self.sky_press(r(x - rd, y - rd, rd * 2., rd * 2.)); } self.g.trk(&d, x + 13., 267., F::Disp, 124., -0.05, T1, Al::C); self.g.at(&if self.weather.ok { format!("{c}, {}", w.to_lowercase()) } else { w }, x, 308., 260., F::Med, 16., T1, Al::C); self.g.at(&f.replace("ощущается ", "ощущается как "), x, 331., 240., F::Reg, 14., v2, Al::C);
        let nd = self.next_days().iter().map(|w| format!("{} {}", w.0, w.2)).collect::<Vec<_>>().join("   "); self.g.at(&nd, x, 478., 280., F::Med, 14., t2, Al::C);
        let t = self.time(); self.g.trk(&t, 400., 107., F::Disp, 92., -0.055, T1, Al::L); let t = self.day_name().to_lowercase(); let h = self.day_link(1, r(398., 126., 200., 28.)); self.g.at(&t, 404., 144.8, 260., F::Reg, 16., self.mx(t2, T1, h), Al::L);
        // the player
        let b = r(404., 174., 376., 190.); self.pearl(b, 38.); let (s, a) = self.song(); self.g.shadow(r(424., 194., 84., 84.), 26., 8., 10., 0.10); if !self.media.on { self.g.rrect(r(424., 194., 84., 84.), 26., rgb(0xE6E1F7)); self.g.icon(icons::HEADPHONES, 466., 236., 34., t2, 1.8, false); }
        self.g.at(&s, 526., 230.5, 232., F::Semi, 20., T1, Al::L); self.g.at(&a, 526., 255.5, 120., F::Reg, 15., t2, Al::L); self.vol_line(658., 250.5, 100., T1); self.sess(752., 204., t2);
        let (q, _) = self.played(); self.g.at(&mmss(q), 424., 324.5, 40., F::Reg, 13., t2, Al::L); let t = self.total(); self.g.at(&t, 632., 324.5, 40., F::Reg, 13., t2, Al::R); self.seek_bar(r(458., 317., 134., 6.), T1); self.transport(704., 320., 45., 18., 19., Some((24., rgb(0x23213B), rgb(0xFFFFFE))), T1);
        // the week
        self.pearl(r(404., 380., 376., 80.), 32.);
        for i in 0..7 { let d = shift_day((n.y, n.mo, n.d), i - n.wd as i32); let on = i == n.wd as i32; let a = r(412. + 51.4 * i as f32, 388., 51.4, 64.); let h = self.hit(id("wk", i as usize), a); if on { self.g.rrect(a, 22., rgb(0x23213B)); } else { self.g.rrect(a, 22., white(0.08 * h.h)); }
            self.g.at(WDS[i as usize], a.cx(), 410.5, 40., F::Reg, 12., if on { rgb(0xD6D3EE) } else { t2 }, Al::C); self.g.at(&d.2.to_string(), a.cx(), 435.5, 40., F::Med, 19., if on { rgb(0xFFFFFE) } else { T1 }, Al::C); if self.has_notes(&dkey(d.0, d.1, d.2)) { self.g.circle(a.cx(), 444.5, 2.4, ORANGE); } if h.click { self.open_day(d); } }
        // the tubes
        self.pearl(r(796., 174., 208., 286.), 38.); let v = self.sysv();
        for (i, (l, c0, c1)) in [("ЦП", 0xA8DCF5, 0x7CB8EE), ("Память", 0xD3C2FA, 0xA995EE), ("Диск", 0xFFD0BD, 0xF79C8D)].into_iter().enumerate() {
            let a = r(810. + 62. * i as f32, 202., 56., 204.); self.g.rrect(a, 28., rgb(0xEAE6F5)); self.g.rrect(r(a.x + 2., a.y + 4., a.w - 4., a.h - 5.), 26., pure(0.72)); self.g.rline(a, 28., pure(0.9), 1.); let h = (194. * v[i].0).max(46.); let q = r(a.x + 5., a.bottom() - 5. - h, 46., h); self.g.lgrad(q, 23., (q.x, q.y), (q.x, q.bottom()), &[(0., rgb(c0)), (1., rgb(c1))]); self.g.rrect(r(q.x + 4., q.y + 14., 5., (q.h - 28.).max(8.)), 2.5, pure(0.42)); self.g.rrect(r(q.right() - 7., q.y + 16., 4., (q.h - 32.).max(6.)), 2., rgb(0x463282).a(0.12));
            self.g.at(&v[i].1.to_string(), a.cx(), 383., 50., F::Semi, 16., T1, Al::C); self.g.at(l, a.cx(), 429., 62., F::Reg, 13., t2, Al::C);
        }
        self.dock(r(796., 478., 208., 60.), Dk { cell: (45.3, 60.), gap: 9., rad: 22.6, plate: Pl::Pearl, icon: 26., iy: 30., label: Lb::None, size: 11., down: false, wrap: false });
    }

    // ---------- the closed pill ----------
    pub(super) fn pill_own(&mut self, rc: R) {
        if self.g.op < 0.01 { return }
        let k = self.th().lay.k; let h = self.th().home; let w = rc.w / k; let ht = rc.h / k; let old = (self.g.fonts_now, self.g.round); self.raw(); let sv = (self.vw, self.grow); self.grow = (1., 0., 0., 0.); let s = self.enter(k, rc.x, rc.y); let cy = ht / 2.;
        let on = self.media_c(); let m = self.media.clone(); let t = self.time(); let n = self.now;
        // what stands at the right when nothing plays: the weather, or the day
        let side = if self.weather.ok { deg(self.weather.temp) } else { format!("{}, {}", WDS[n.wd as usize % 7], n.d) };
        let mid = |size: f32| cy + size * 0.355;
        match h {
            Home::Graphite => { if on { self.g.circle(17., cy, 3., T1); self.g.at(&m.title, 30., mid(12.5), w - 84., F::Med, 12.5, T1, Al::L); let (q, _) = self.played(); self.g.at(&mmss(q), w - 14., mid(11.), 50., F::Disp, 11., rgb(0x8A8A8F), Al::R); } else { self.g.at(&t, 16., mid(13.), 60., F::Disp, 13., T1, Al::L); self.g.at(&side, w - 16., mid(12.), 80., F::Disp, 12., rgb(0xB5B5BA), Al::R); } }
            Home::Terminal => { let g = rgb(0x4ADE80); if on { self.play_or(12., cy, m.playing, g); let (_, f) = self.played(); self.g.at("[", w - 96., mid(12.), 10., F::Reg, 12., rgb(0x5F8F6F), Al::L); self.g.at("]", w - 10., mid(12.), 10., F::Reg, 12., rgb(0x5F8F6F), Al::R); for i in 0..10 { self.g.rect(r(w - 88. + 7. * i as f32, cy - 6., 7.1, 12.), g.a(if (i as f32) < f * 10. { 0.8 } else { 0.2 })); } self.g.at(&m.title.to_lowercase(), 30., mid(12.), w - 134., F::Reg, 12., T1, Al::L); } else { self.g.at("$", 12., mid(12.), 10., F::Reg, 12., g, Al::L); self.g.at(&t, 26., mid(12.), 60., F::Reg, 12., T1, Al::L); self.g.at(&side, w - 12., mid(12.), 80., F::Reg, 12., g, Al::R); } }
            Home::Chrono => { let cr = rgb(0xEFE6CF); let x = ht / 2. + 0.5; self.g.circle(x, cy, 17., rgb(0x153A2D)); self.g.ring(x, cy, 17., 1., 0., cr, cr.a(0.6)); self.marks(x, cy, 15., 3., 12, 0., 360., cr, 1.); let mi = n.mi as f32; for (a, l, w) in [((n.h % 12) as f32 * 30. + mi * 0.5, 7.6, 2.5), (mi * 6., 11.6, 2.)] { let a = a.to_radians(); self.g.line((x, cy), (x + l * a.sin(), cy - l * a.cos()), cr, w); } self.g.circle(x, cy, 2., rgb(0xFF7A3E)); if on { self.g.at(&m.title, 54., mid(16.), w - 124., F::Med, 16., cr, Al::L); self.g.at(&t, w - 18., mid(17.), 60., F::Med, 17., cr, Al::R); } else { self.g.at(&t, 52., mid(17.), 60., F::Med, 17., cr, Al::L); self.g.at(&side, w - 18., mid(16.), 80., F::Reg, 16., cr, Al::R); } }
            Home::Radio => { let b = r(0., 0., w, ht); self.g.lgrad(b, ht / 2., (0., 0.), (0., ht), &[(0., rgb(0xF6F4EE)), (1., rgb(0xDEDBD1))]); self.g.rline(b, ht / 2., pure(0.7), 1.); self.g.rrect(b.inset(7.), 17., rgb(0x1C1410)); self.g.at(&if on { m.title.clone() } else { t.clone() }, 23., mid(20.), w - 90., F::Disp, 20., T1, Al::L); self.g.at(&if on { t } else { side }, w - 23., mid(20.), 70., F::Disp, 20., T1, Al::R); }
            Home::Poster => { let tw = self.g.trk(&t, 0., 0., F::Disp, 22., -0.03, Col(0., 0., 0., 0.), Al::L); let bw = tw + 38.; self.g.clip(r(0., 0., bw, ht)); self.g.rrect(r(0., 0., w, ht), ht / 2., rgb(0xFF4327)); self.g.unclip(); self.g.trk(&t, 20., mid(22.), F::Disp, 22., -0.03, rgb(0x140B09), Al::L); let x = bw + 16.; if on { self.g.at(&m.title, x, mid(15.), w - x - 18., F::Med, 15., T1, Al::L); } else { self.g.at(&side, x, mid(15.), w - x - 12., F::Med, 15., T1, Al::L); } }
            Home::Pearl => { if on { self.g.at(&m.title, 53., mid(15.), w - 124., F::Med, 15., T1, Al::L); self.g.at(&t, w - 18., mid(15.), 60., F::Med, 15., T1, Al::R); } else { self.g.at(&t, 20., mid(16.), 60., F::Med, 16., T1, Al::L); self.pill_sky(w - 20., cy, &side, F::Med, 15., T1); } }
            Home::Glass => {}
        }
        self.leave(s); (self.vw, self.grow) = sv; self.g.xf(1., 0., 0., 0., 0.); self.g.fonts_now = old.0; self.g.round = old.1; self.g.pal = self.th().pill;
    }
    fn pill_sky(&mut self, x: f32, cy: f32, t: &str, f: F, size: f32, c: Col) { let w = self.g.width(t, f, size); self.g.at(t, x, cy + size * 0.355, w + 6., f, size, c, Al::R); if self.weather.ok { let (ic, col, _) = wicon(self.weather.code, self.weather.day); self.g.icon(ic, x - w - 15., cy, 18., col, 1.8, false); } }

    // ---------- choosing a theme ----------
    /// Pictures for the list: the real home tab of every theme, with what is on it now, one per frame.
    pub(super) fn take_shots(&mut self) {
        let key = (self.scene.as_ref().map(|s| s.0 as usize).unwrap_or(0) * 0 + self.media.art_id as usize, self.now.h);
        if self.shot_for != key || self.shots.len() != themes::ALL.len() { self.shot_for = key; self.shots = vec![None; themes::ALL.len()]; }
        let Some(i) = self.shots.iter().position(|x| x.is_none()) else { return };
        let was = (self.theme, self.tab, self.live, self.scene.take(), self.tab_rects, self.dock_rect, self.dock_at, self.dock_off, self.vw, self.grow, self.g.op, self.day, self.busy);
        self.theme = i; self.tab = Tab::Home; self.live = false; self.day = None; self.making = true; self.dock_off = 0.; let anim = std::mem::take(&mut self.anim); let t = self.th(); self.g.fonts_now = t.fonts; self.g.round = t.round; self.g.pal = t.pal;
        let pad = 16.; let (w, h) = (t.lay.w * t.lay.k, t.lay.h * t.lay.k); let s = 0.46 * self.g.s.max(1.25); if t.art { self.paint_scene(); }
        if let Some((b, old)) = self.g.off_begin(((w + 2. * pad) * s) as u32, ((h + 2. * pad) * s) as u32, s) {
            let rc = r(pad, pad, w, h); let rad = if t.home == Home::Chrono { h / 2. } else { t.rad };
            if t.home == Home::Glass { self.g.pal = GLASS; let p = outline(rc, rad); self.g.poly(&p, rgb(0x2A3350), None); let (bw, bh) = (200, 100); if let Some(b) = self.g.bitmap(bw, bh, &themes::paint(i, bw, bh)) { self.g.poly(&p, white(1.), Some((&b, rc))); } self.g.poly_line(&outline(rc.inset(0.7), rad), white(0.34), 1.4); }
            else { self.panel(rc, rad, 1.); }
            self.g.pal = t.pal; self.grow = (1., 0., 0., 0.); self.vw = (1., 0., 0.); self.live = false;
            let sv = self.enter(t.lay.k, rc.x, rc.y); let o = self.raw(); self.home_own(0.); self.unraw(o); let (q, rd) = self.art_home(); if q.w > 1. && self.media.on { self.g.round = 1.; self.art(q, rd); self.g.round = t.round; } let o = self.raw(); self.nav(t.lay.h, true); self.unraw(o); self.leave(sv);
            if self.g.off_end(old) { self.shots[i] = Some(b); }
        }
        self.anim = anim; self.making = false; (self.theme, self.tab, self.live, self.scene, self.tab_rects, self.dock_rect, self.dock_at, self.dock_off, self.vw, self.grow, self.g.op, self.day, self.busy) = was; self.busy = true;
        let t = self.th(); self.g.fonts_now = t.fonts; self.g.round = t.round; self.g.pal = t.pal;
    }
    pub(super) fn themes_tab(&mut self, b: R) {
        let (gx, gy) = (12., 12.); let cw = (b.w - 3. * gx) / 4.; let ch = ((b.h - gy) / 2.).min(180.); let y0 = b.y + (b.h - 2. * ch - gy) / 2.; let n = themes::ALL.len(); let mut pick = None;
        for i in 0..n {
            // four in the first row, the rest in the middle of the second
            let t = &themes::ALL[i]; let k = i / 4; let c = (n - k * 4).min(4) as f32; let a = r(b.x + (b.w - c * cw - (c - 1.) * gx) / 2. + (cw + gx) * (i % 4) as f32, y0 + (ch + gy) * k as f32, cw, ch); let h = self.hit(id("theme", i), a); self.cards[i] = self.out(a); let on = self.theme == i; let s = self.ease(id("themes", i), if on { 1. } else { 0. }, 16.); let rd = self.th().tile_rad.min(20.);
            let (pal, tr) = (self.th().pal, rd); self.g.pal = pal; match self.th().tile { Tile::Solid(c, sh) => { if sh > 0. { self.g.shadow(a, tr, 4., 12., sh); } self.g.rrect(a, tr, rgb(c)); } Tile::Line => self.g.rline(a, tr, white(0.13), 1.), Tile::Soft => self.g.rrect(a, tr, white(0.075)) }
            self.g.rrect(a, tr, white(0.06 * h.h)); let q = r(a.x + 6., a.y + 6., a.w - 12., a.h - 44.);
            // a backdrop like a desktop, so that light, dark and see-through ones all read
            self.g.pal = GLASS; self.g.lgrad(q, (tr - 5.).max(0.), (q.x, q.y), (q.right(), q.bottom()), &[(0., rgb(0x8E9AC9)), (0.55, rgb(0xB59BC4)), (1., rgb(0x7C87B8))]); let k = if on { 1. } else { 0.97 + 0.03 * h.h };
            if let Some(Some(p)) = self.shots.get(i).cloned() { let z = q.inset(1.); let z = r(z.cx() - z.w * k / 2., z.cy() - z.h * k / 2., z.w * k, z.h * k); self.g.image(&p, z, 0., false, 1.); }
            self.g.pal = pal; self.g.text(t.name, r(a.x + 11., a.bottom() - 36., a.w - 40., 17.), F::Semi, 13., T1, Al::L); self.g.text(t.about, r(a.x + 11., a.bottom() - 20., a.w - 36., 14.), F::Reg, 10.5, T2, Al::L);
            if s > 0.02 { self.g.rline(a, tr, rgb(0x64D2FF).a(s), 2.); let (x, y) = (a.right() - 18., a.bottom() - 20.); self.g.circle(x, y, 9. * s, rgb(0x64D2FF)); self.g.icon(icons::CHECK, x, y, 11., rgb(0x0A0F14).a(s), 2.6, false); }
            if h.click { pick = Some(i); }
        }
        if let Some(i) = pick { self.set_theme(i); }
    }
}
