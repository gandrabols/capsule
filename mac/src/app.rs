//! The Mac side: a menu-bar icon with the devices nearby, the shared clipboard, and the screen edges.
use crate::bus::{Bus, Ev};
use crate::cfg::Cfg;
use crate::lan::{Cmd, Dev, LEv};
use objc2_app_kit::{NSPasteboard, NSPasteboardTypeString};
use objc2_foundation::NSString;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tao::dpi::{PhysicalPosition, PhysicalSize};
use tao::event::{Event, StartCause, WindowEvent};
use tao::event_loop::{ControlFlow, EventLoopBuilder};
use tao::platform::macos::{ActivationPolicy, EventLoopExtMacOS};
use tao::window::{Window, WindowBuilder, WindowId};
use tray_icon::menu::{CheckMenuItem, Menu, MenuEvent, MenuItem, PredefinedMenuItem, Submenu};
use tray_icon::{Icon, TrayIcon, TrayIconBuilder};

/// How long a file has to stay at the screen edge.
const HOLD: f32 = 1.0;

// ---------- clipboard (NSPasteboard) ----------
#[allow(unused_unsafe)]
fn pb_count() -> isize { unsafe { NSPasteboard::generalPasteboard().changeCount() } }
/// The copied text, unless a password manager marked it as secret or passing.
#[allow(unused_unsafe)]
fn pb_text() -> Option<String> {
    let p = unsafe { NSPasteboard::generalPasteboard() };
    if let Some(types) = unsafe { p.types() } {
        for t in types.iter() { let s = t.to_string(); if s.contains("org.nspasteboard.ConcealedType") || s.contains("org.nspasteboard.TransientType") || s.contains("com.agilebits.onepassword") { return None } }
    }
    unsafe { p.stringForType(NSPasteboardTypeString) }.map(|s| s.to_string())
}
#[allow(unused_unsafe)]
fn pb_set(t: &str) {
    let p = unsafe { NSPasteboard::generalPasteboard() };
    unsafe { p.clearContents(); }
    unsafe { let _ = p.setString_forType(&NSString::from_str(t), NSPasteboardTypeString); }
}

fn notify(title: &str, text: &str) {
    let q = |s: &str| s.replace('\\', "\\\\").replace('"', "\\\"");
    let _ = std::process::Command::new("osascript").arg("-e").arg(format!("display notification \"{}\" with title \"{}\"", q(text), q(title))).spawn();
}
fn computer_name() -> String {
    std::process::Command::new("scutil").args(["--get", "ComputerName"]).output().ok().and_then(|o| String::from_utf8(o.stdout).ok()).map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).unwrap_or_else(|| "Mac".into())
}

/// The menu-bar icon: a small capsule outline, drawn here (black on clear; macOS tints it).
fn icon() -> Icon {
    let (w, h) = (44u32, 32u32);
    let mut px = vec![0u8; (w * h * 4) as usize];
    let (cx, cy, rw, rh, t) = (22f32, 16f32, 17f32, 8f32, 2.6f32);
    for y in 0..h { for x in 0..w {
        // distance to a rounded rectangle (a pill) of half-size rw × rh
        let (dx, dy) = (((x as f32 + 0.5 - cx).abs() - (rw - rh)).max(0.), (y as f32 + 0.5 - cy).abs());
        let d = (dx * dx + dy * dy).sqrt() - rh;
        let a = (1. - ((d.abs() - t / 2.) * 1.2).clamp(0., 1.)).max(if d < -t { 0. } else { 0. });
        let o = ((y * w + x) * 4) as usize; px[o + 3] = (a * 255.) as u8;
    } }
    Icon::from_rgba(px, w, h).expect("icon")
}

struct Edge { win: Window, side: u8, shown: bool }
struct Hover { side: u8, files: Vec<PathBuf>, at: Instant, sent: bool }

struct App {
    lan: Sender<Cmd>, cfg: Cfg, devs: Vec<Dev>, tray: Option<TrayIcon>,
    pb: isize, pb_at: Instant, acts: HashMap<String, (String, u8)>,
    edges: Vec<Edge>, hover: Option<Hover>, drop: Vec<PathBuf>, drop_side: u8,
}

impl App {
    fn menu(&mut self) -> Menu {
        let m = Menu::new(); self.acts.clear();
        let mut n = 0;
        let mut id = |acts: &mut HashMap<String, (String, u8)>, k: &str, a: u8| { n += 1; let s = format!("a{n}"); acts.insert(s.clone(), (k.to_string(), a)); s };
        let _ = m.append(&MenuItem::new("Capsule — рядом", false, None));
        if self.devs.is_empty() { let _ = m.append(&MenuItem::new("Никого рядом: открой Capsule на ПК в этой же сети", false, None)); }
        for d in self.devs.clone() {
            let side = self.cfg.side.iter().find(|x| x.0 == d.key).map(|x| x.1).unwrap_or(0);
            let title = format!("{}{}{}", if d.mine { "★ " } else { "" }, d.alias, if !d.online { " — не в сети" } else { "" });
            let sub = Submenu::new(title, true);
            let _ = sub.append(&MenuItem::with_id(id(&mut self.acts, &d.key, 1), "Отправить файлы…", d.online, None));
            let _ = sub.append(&MenuItem::with_id(id(&mut self.acts, &d.key, 2), "Отправить буфер обмена", d.online, None));
            let _ = sub.append(&PredefinedMenuItem::separator());
            let _ = sub.append(&CheckMenuItem::with_id(id(&mut self.acts, &d.key, 3), "Моё устройство — без вопросов", d.ok, d.mine, None));
            if d.mine {
                let _ = sub.append(&CheckMenuItem::with_id(id(&mut self.acts, &d.key, 4), "Файл к левому краю экрана — сюда", true, side == 1, None));
                let _ = sub.append(&CheckMenuItem::with_id(id(&mut self.acts, &d.key, 5), "Файл к правому краю экрана — сюда", true, side == 2, None));
            }
            let _ = m.append(&sub);
        }
        let _ = m.append(&PredefinedMenuItem::separator());
        let _ = m.append(&CheckMenuItem::with_id(id(&mut self.acts, "", 6), "Общий буфер обмена с моими", true, self.cfg.sync, None));
        let _ = m.append(&MenuItem::with_id(id(&mut self.acts, "", 7), "Открыть «Загрузки»", true, None));
        let _ = m.append(&MenuItem::with_id(id(&mut self.acts, "", 8), "Обновить", true, None));
        let _ = m.append(&PredefinedMenuItem::separator());
        let _ = m.append(&MenuItem::with_id(id(&mut self.acts, "", 9), "Выйти", true, None));
        m
    }
    fn refresh(&mut self) { let m = self.menu(); if let Some(t) = &self.tray { t.set_menu(Some(Box::new(m))); } }

    fn act(&mut self, id: &str) {
        let Some((k, a)) = self.acts.get(id).cloned() else { return };
        match a {
            1 => if let Some(f) = rfd::FileDialog::new().set_title("Что отправить?").pick_files() {
                let _ = self.lan.send(Cmd::Send(k, f.into_iter().map(|p| p.to_string_lossy().into_owned()).collect()));
            },
            2 => match pb_text() { Some(t) if !t.trim().is_empty() => { let _ = self.lan.send(Cmd::Text(k, t)); } _ => notify("Capsule", "В буфере нет текста") },
            3 => {
                let on = !self.cfg.mine.iter().any(|x| x.0 == k);
                self.cfg.mine.retain(|x| x.0 != k);
                if on { let a = self.devs.iter().find(|d| d.key == k).map(|d| d.alias.clone()).unwrap_or_default(); self.cfg.mine.push((k.clone(), a)); }
                else { self.cfg.side.retain(|x| x.0 != k); }
                let _ = self.lan.send(Cmd::Mine(k, on)); self.cfg.save();
            }
            4 | 5 => {
                let s = a - 3; let cur = self.cfg.side.iter().find(|x| x.0 == k).map(|x| x.1).unwrap_or(0);
                // one device per edge; choosing the same edge again clears it
                self.cfg.side.retain(|x| x.0 != k && x.1 != s);
                if cur != s { self.cfg.side.push((k, s)); }
                self.cfg.save(); self.place_edges();
            }
            6 => { self.cfg.sync = !self.cfg.sync; self.cfg.save(); self.pb = pb_count(); }
            7 => { let _ = std::process::Command::new("open").arg(PathBuf::from(std::env::var("HOME").unwrap_or_default()).join("Downloads")).spawn(); }
            8 => { let _ = self.lan.send(Cmd::Scan); }
            9 => std::process::exit(0),
            _ => {}
        }
        self.refresh();
    }

    fn event(&mut self, e: LEv) {
        match e {
            LEv::Devs(v) => { let changed = v.iter().map(|d| (&d.key, d.online, d.mine, &d.alias)).ne(self.devs.iter().map(|d| (&d.key, d.online, d.mine, &d.alias))); self.devs = v; if changed { self.refresh(); self.place_edges(); } }
            LEv::Ask(id, who, what) => {
                let r = rfd::MessageDialog::new().set_title("Capsule").set_description(format!("{who} {what}")).set_buttons(rfd::MessageButtons::OkCancelCustom("Принять".into(), "Нет".into())).show();
                let _ = self.lan.send(Cmd::Answer(id, matches!(r, rfd::MessageDialogResult::Custom(ref s) if s == "Принять") || matches!(r, rfd::MessageDialogResult::Ok)));
            }
            LEv::Text(who, t) => { pb_set(&t); self.pb = pb_count(); notify("Capsule", &format!("Текст с «{who}» в буфере — ⌘V")); }
            LEv::Clip(t) => { pb_set(&t); self.pb = pb_count(); }
            LEv::Prog(_, _, p, _) => { if let Some(t) = &self.tray { t.set_title(Some(format!("{}%", (p * 100.) as i32))); } }
            LEv::Sent(..) => { if let Some(t) = &self.tray { t.set_title(None::<&str>); } }
            LEv::Got(_, path) => {
                if let Some(t) = &self.tray { t.set_title(None::<&str>); }
                if !path.is_empty() { let n = PathBuf::from(&path).file_name().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default(); notify("Получено", &format!("{n} — в «Загрузках»")); }
            }
            LEv::Info(s) => notify("Capsule", &s),
            LEv::Fail(s) => notify("Capsule", &s),
        }
    }

    /// Shared clipboard: something new was copied here — to my other devices.
    fn clipboard(&mut self) {
        if !self.cfg.sync || self.pb_at.elapsed() < Duration::from_millis(450) { return }
        self.pb_at = Instant::now();
        let c = pb_count();
        if c == self.pb { return }
        self.pb = c;
        if let Some(t) = pb_text() { if !t.trim().is_empty() { let _ = self.lan.send(Cmd::Clip(t)); } }
    }

    /// The thin strips at the left and right edges of the main screen: only where a device waits.
    fn place_edges(&mut self) {
        for i in 0..self.edges.len() {
            let on = self.cfg.side_dev(&self.devs, self.edges[i].side).is_some();
            if on != self.edges[i].shown { self.edges[i].win.set_visible(on); self.edges[i].shown = on; }
        }
    }
    fn hover_tick(&mut self) {
        let Some(h) = self.hover.as_mut() else { return };
        let p = (h.at.elapsed().as_secs_f32() / HOLD).min(1.);
        let side = h.side;
        // the strip fills with light as the second goes by
        if let Some(e) = self.edges.iter().find(|e| e.side == side) { e.win.set_background_color(Some((100, 210, 255, (40. + 200. * p) as u8))); }
        if p >= 1. && !h.sent {
            h.sent = true;
            let files = h.files.clone();
            self.send_side(side, files);
        }
    }
    fn send_side(&mut self, side: u8, files: Vec<PathBuf>) {
        if files.is_empty() { return }
        if let Some((k, name)) = self.cfg.side_dev(&self.devs, side) {
            let n = files.len();
            let _ = self.lan.send(Cmd::Send(k, files.into_iter().map(|p| p.to_string_lossy().into_owned()).collect()));
            notify("Capsule", &if n == 1 { format!("Летит на «{name}»") } else { format!("{n} файла летят на «{name}»") });
        }
    }
    fn edge_rest(&self, side: u8) { if let Some(e) = self.edges.iter().find(|e| e.side == side) { e.win.set_background_color(Some((0, 0, 0, 2))); } }
}

pub fn run() {
    let mut el = EventLoopBuilder::<()>::with_user_event().build();
    // a menu-bar app: no Dock icon, no window in ⌘Tab
    el.set_activation_policy(ActivationPolicy::Accessory);
    let proxy = Mutex::new(el.create_proxy());
    let (tx, rx) = std::sync::mpsc::channel::<Ev>();
    let bus = Bus { tx, wake: Some(Arc::new(move || { let _ = proxy.lock().unwrap().send_event(()); })) };
    let cfg = Cfg::load();
    let lan = crate::lan::start(bus, format!("{} · Mac", computer_name()), cfg.mine.clone());
    let mut app = App { lan, cfg, devs: vec![], tray: None, pb: pb_count(), pb_at: Instant::now(), acts: HashMap::new(), edges: vec![], hover: None, drop: vec![], drop_side: 0 };
    let mut ids: HashMap<WindowId, u8> = HashMap::new();
    el.run(move |event, target, cf| {
        *cf = ControlFlow::WaitUntil(Instant::now() + Duration::from_millis(if app.hover.is_some() { 30 } else { 500 }));
        match event {
            Event::NewEvents(StartCause::Init) => {
                let m = app.menu();
                app.tray = TrayIconBuilder::new().with_icon(icon()).with_icon_as_template(true).with_tooltip("Capsule").with_menu(Box::new(m)).build().ok();
                // the edges of the main screen: 3 pixels, almost invisible, there for files dragged onto them
                if let Some(mon) = target.primary_monitor() {
                    let (pos, size) = (mon.position(), mon.size());
                    for side in [1u8, 2] {
                        let w = 3u32;
                        let x = if side == 1 { pos.x } else { pos.x + size.width as i32 - w as i32 };
                        if let Ok(win) = WindowBuilder::new().with_title("Capsule").with_decorations(false).with_transparent(true).with_always_on_top(true)
                            .with_visible_on_all_workspaces(true).with_focused(false).with_resizable(false).with_visible(false)
                            .with_inner_size(PhysicalSize::new(w, size.height)).with_position(PhysicalPosition::new(x, pos.y))
                            .with_background_color((0, 0, 0, 2)).build(target) {
                            ids.insert(win.id(), side);
                            app.edges.push(Edge { win, side, shown: false });
                        }
                    }
                }
                app.place_edges();
            }
            Event::WindowEvent { window_id, event, .. } => {
                let side = ids.get(&window_id).copied().unwrap_or(0);
                match event {
                    WindowEvent::HoveredFile(p) => {
                        match app.hover.as_mut() { Some(h) if h.side == side => h.files.push(p), _ => app.hover = Some(Hover { side, files: vec![p], at: Instant::now(), sent: false }) }
                    }
                    WindowEvent::HoveredFileCancelled => { app.hover = None; app.edge_rest(side); }
                    // let go at the edge before the second was up: it goes right away
                    WindowEvent::DroppedFile(p) => { app.drop.push(p); app.drop_side = side; }
                    _ => {}
                }
            }
            _ => {}
        }
        if !app.drop.is_empty() {
            let files = std::mem::take(&mut app.drop);
            let sent = app.hover.as_ref().map(|h| h.sent).unwrap_or(false);
            if !sent { let s = app.drop_side; app.send_side(s, files); }
            app.hover = None; let s = app.drop_side; app.edge_rest(s);
        }
        while let Ok(Ev::Lan(e)) = rx.try_recv() { app.event(e); }
        while let Ok(m) = MenuEvent::receiver().try_recv() { app.act(&m.id.0); }
        app.hover_tick();
        app.clipboard();
    });
}
