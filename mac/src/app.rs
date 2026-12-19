//! The Mac side: a menu-bar icon with the devices nearby, and the box — shake a file while dragging it,
//! a glass box opens under the pointer, drop files in, press one of your devices to send them.
use crate::bus::{Bus, Ev};
use crate::cfg::Cfg;
use crate::lan::{Cmd, Dev, LEv};
use objc2_app_kit::{NSEvent, NSPasteboard, NSPasteboardTypeString};
use objc2_foundation::NSString;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tao::dpi::{LogicalPosition, LogicalSize};
use tao::event::{Event, StartCause};
use tao::event_loop::{ControlFlow, EventLoopBuilder, EventLoopProxy};
use tao::platform::macos::{ActivationPolicy, EventLoopExtMacOS};
use tao::window::{Window, WindowBuilder};
use tray_icon::menu::{CheckMenuItem, Menu, MenuEvent, MenuItem, PredefinedMenuItem, Submenu};
use tray_icon::{Icon, TrayIcon, TrayIconBuilder};
use wry::{DragDropEvent, WebView, WebViewBuilder};

const BOX_W: f64 = 300.;
const BOX_H: f64 = 360.;

#[allow(unused_unsafe)]
fn pb_set(t: &str) {
    let p = unsafe { NSPasteboard::generalPasteboard() };
    unsafe { p.clearContents(); let _ = p.setString_forType(&NSString::from_str(t), NSPasteboardTypeString); }
}
fn notify(title: &str, text: &str) {
    let q = |s: &str| s.replace('\\', "\\\\").replace('"', "\\\"");
    let _ = std::process::Command::new("osascript").arg("-e").arg(format!("display notification \"{}\" with title \"{}\"", q(text), q(title))).spawn();
}
fn computer_name() -> String {
    std::process::Command::new("scutil").args(["--get", "ComputerName"]).output().ok().and_then(|o| String::from_utf8(o.stdout).ok()).map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).unwrap_or_else(|| "Mac".into())
}
fn downloads() -> PathBuf { PathBuf::from(std::env::var("HOME").unwrap_or_default()).join("Downloads") }

/// The menu-bar icon: a small capsule outline (macOS tints it for light and dark menu bars).
fn icon() -> Icon {
    let (w, h) = (44u32, 32u32);
    let mut px = vec![0u8; (w * h * 4) as usize];
    let (cx, cy, rw, rh, t) = (22f32, 16f32, 17f32, 8f32, 2.6f32);
    for y in 0..h { for x in 0..w {
        let (dx, dy) = (((x as f32 + 0.5 - cx).abs() - (rw - rh)).max(0.), (y as f32 + 0.5 - cy).abs());
        let d = (dx * dx + dy * dy).sqrt() - rh;
        let a = 1. - ((d.abs() - t / 2.) * 1.2).clamp(0., 1.);
        px[((y * w + x) * 4 + 3) as usize] = (a * 255.) as u8;
    } }
    Icon::from_rgba(px, w, h).expect("icon")
}

/// Shake: the pointer, button held, turning back and forth three times within a moment.
struct Shake { down: bool, last: f64, dir: f64, ext: f64, turns: Vec<Instant>, fired: bool }
impl Shake {
    /// Fed the pointer often; true once per shake.
    fn feed(&mut self, held: bool, x: f64) -> bool {
        if !held { self.down = false; return false }
        if !self.down { *self = Shake { down: true, last: x, dir: 0., ext: x, turns: vec![], fired: false }; return false }
        if self.fired { return false }
        let dx = x - self.last;
        if dx.abs() < 2. { return false }
        let d = dx.signum();
        if d != self.dir {
            if self.dir != 0. && (self.last - self.ext).abs() >= 34. { self.turns.push(Instant::now()); }
            self.ext = self.last; self.dir = d;
        }
        self.last = x;
        self.turns.retain(|t| t.elapsed() < Duration::from_millis(900));
        if self.turns.len() >= 3 { self.fired = true; self.turns.clear(); return true }
        false
    }
}

/// What the box page and the webview tell the loop.
enum Ui { Js(Value), Enter, Leave, Drop(Vec<PathBuf>) }

struct App {
    lan: Sender<Cmd>, cfg: Cfg, devs: Vec<Dev>, tray: Option<TrayIcon>, acts: HashMap<String, (String, u8)>,
    boxw: Option<(Window, WebView)>, shown: bool, items: Vec<PathBuf>, over: bool, by_shake: bool, shake: Shake, hide_at: Option<Instant>,
    screen: (f64, f64),
}

impl App {
    fn menu(&mut self) -> Menu {
        let m = Menu::new(); self.acts.clear();
        let mut n = 0;
        let mut id = |acts: &mut HashMap<String, (String, u8)>, k: &str, a: u8| { n += 1; let s = format!("a{n}"); acts.insert(s.clone(), (k.to_string(), a)); s };
        let _ = m.append(&MenuItem::new("Capsule — рядом", false, None));
        if self.devs.is_empty() { let _ = m.append(&MenuItem::new("Никого рядом: открой Capsule на ПК в этой же сети", false, None)); }
        for d in self.devs.clone() {
            let title = format!("{}{}{}", if d.mine { "★ " } else { "" }, d.alias, if !d.online { " — не в сети" } else { "" });
            let sub = Submenu::new(title, true);
            let _ = sub.append(&MenuItem::with_id(id(&mut self.acts, &d.key, 1), "Отправить файлы…", d.online, None));
            let _ = sub.append(&CheckMenuItem::with_id(id(&mut self.acts, &d.key, 3), "Моё устройство — без вопросов, и в контейнере", d.ok, d.mine, None));
            let _ = m.append(&sub);
        }
        let _ = m.append(&PredefinedMenuItem::separator());
        let _ = m.append(&MenuItem::with_id(id(&mut self.acts, "", 5), "Открыть контейнер", true, None));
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
            3 => {
                let on = !self.cfg.mine.iter().any(|x| x.0 == k);
                self.cfg.mine.retain(|x| x.0 != k);
                if on { let a = self.devs.iter().find(|d| d.key == k).map(|d| d.alias.clone()).unwrap_or_default(); self.cfg.mine.push((k.clone(), a)); }
                let _ = self.lan.send(Cmd::Mine(k, on)); self.cfg.save();
            }
            5 => { self.by_shake = false; let c = (self.screen.0 / 2., self.screen.1 / 2.); self.show_box(c); if let Some((w, _)) = &self.boxw { w.set_focus(); } }
            7 => { let _ = std::process::Command::new("open").arg(downloads()).spawn(); }
            8 => { let _ = self.lan.send(Cmd::Scan); }
            9 => std::process::exit(0),
            _ => {}
        }
        self.refresh();
    }

    fn event(&mut self, e: LEv) {
        match e {
            LEv::Devs(v) => {
                let changed = v.iter().map(|d| (&d.key, d.online, d.mine, &d.alias)).ne(self.devs.iter().map(|d| (&d.key, d.online, d.mine, &d.alias)));
                self.devs = v; if changed { self.refresh(); self.render(); }
            }
            LEv::Ask(id, who, what) => {
                let r = rfd::MessageDialog::new().set_title("Capsule").set_description(format!("{who} {what}")).set_buttons(rfd::MessageButtons::OkCancelCustom("Принять".into(), "Нет".into())).show();
                let _ = self.lan.send(Cmd::Answer(id, matches!(r, rfd::MessageDialogResult::Custom(ref s) if s == "Принять") || matches!(r, rfd::MessageDialogResult::Ok)));
            }
            LEv::Text(who, t) => { pb_set(&t); notify("Capsule", &format!("Текст с «{who}» в буфере — ⌘V")); }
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

    // ---------- the box ----------
    fn mine_here(&self) -> Vec<&Dev> { self.devs.iter().filter(|d| d.mine && d.online).collect() }
    fn render(&self) {
        let Some((_, wv)) = &self.boxw else { return };
        let items: Vec<Value> = self.items.iter().map(|p| {
            let name = p.file_name().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
            let ext = p.extension().map(|s| s.to_string_lossy().to_lowercase()).unwrap_or_default();
            json!({"name": name, "ext": if p.is_dir() { "/".to_string() } else { ext }})
        }).collect();
        let devs: Vec<Value> = self.mine_here().iter().map(|d| json!({"key": d.key, "name": d.alias.split(" · ").next().unwrap_or(&d.alias), "phone": d.phone})).collect();
        let any_dev = !self.devs.is_empty();
        let _ = wv.evaluate_script(&format!("render({})", json!({"items": items, "devs": devs, "over": self.over, "anyDev": any_dev})));
    }
    /// Open the box centred on a point (screen points, top-left origin).
    fn show_box(&mut self, at: (f64, f64)) {
        let Some((w, _)) = &self.boxw else { return };
        let x = (at.0 - BOX_W / 2.).clamp(8., (self.screen.0 - BOX_W - 8.).max(8.));
        let y = (at.1 - BOX_H / 2.).clamp(30., (self.screen.1 - BOX_H - 8.).max(30.));
        w.set_outer_position(LogicalPosition::new(x, y));
        w.set_visible(true);
        self.shown = true; self.hide_at = None;
        self.render();
    }
    fn hide_box(&mut self) { if let Some((w, _)) = &self.boxw { w.set_visible(false); } self.shown = false; self.over = false; }
    fn from_page(&mut self, v: Value) {
        match v["t"].as_str().unwrap_or("") {
            "close" => { self.items.clear(); self.hide_box(); }
            "drag" => { if let Some((w, _)) = &self.boxw { let _ = w.drag_window(); } self.by_shake = false; }
            "rm" => { if let Some(i) = v["i"].as_u64() { if (i as usize) < self.items.len() { self.items.remove(i as usize); } } if self.items.is_empty() && self.by_shake { self.hide_box(); } else { self.render(); } }
            "open" => { if let Some(p) = v["i"].as_u64().and_then(|i| self.items.get(i as usize)) { let _ = std::process::Command::new("open").arg(p).spawn(); } }
            "send" => {
                let k = v["dev"].as_str().unwrap_or("").to_string();
                let picked: Vec<usize> = v["files"].as_array().map(|a| a.iter().filter_map(|x| x.as_u64().map(|x| x as usize)).collect()).unwrap_or_default();
                let idx: Vec<usize> = if picked.is_empty() { (0..self.items.len()).collect() } else { picked };
                let files: Vec<PathBuf> = idx.iter().filter_map(|&i| self.items.get(i).cloned()).collect();
                if files.is_empty() { return }
                let name = self.devs.iter().find(|d| d.key == k).map(|d| d.alias.clone()).unwrap_or_default();
                let n = files.len();
                let _ = self.lan.send(Cmd::Send(k, files.iter().map(|p| p.to_string_lossy().into_owned()).collect()));
                self.items.retain(|p| !files.contains(p));
                notify("Capsule", &if n == 1 { format!("Отправляю на «{name}»") } else { format!("Отправляю {n} на «{name}»") });
                if self.items.is_empty() { self.hide_box(); } else { self.render(); }
            }
            _ => {}
        }
    }
    fn ui(&mut self, m: Ui) {
        match m {
            Ui::Js(v) => self.from_page(v),
            Ui::Enter => { if !self.over { self.over = true; self.render(); } self.hide_at = None; }
            Ui::Leave => { self.over = false; self.render(); }
            Ui::Drop(paths) => {
                self.over = false;
                for p in paths { if !self.items.contains(&p) { self.items.push(p); } }
                // now it can take clicks right away
                if let Some((w, _)) = &self.boxw { w.set_focus(); }
                self.render();
            }
        }
    }
    /// The pointer, often: a shake while dragging opens the box; letting go over nothing closes an empty one.
    fn pointer(&mut self) -> bool {
        let held = NSEvent::pressedMouseButtons() & 1 != 0;
        let p = NSEvent::mouseLocation();
        if self.shake.feed(held, p.x) && !self.shown {
            self.by_shake = true;
            let at = (p.x, self.screen.1 - p.y);
            self.show_box(at);
        }
        if !held && self.shown && self.by_shake && self.items.is_empty() && !self.over {
            let t = *self.hide_at.get_or_insert_with(|| Instant::now() + Duration::from_millis(450));
            if Instant::now() >= t { self.hide_box(); self.hide_at = None; }
        }
        held
    }
}

/// The box: a page on glass. Files as tiles (click selects, double click opens, × removes), my devices as buttons.
const PAGE: &str = r#"<!doctype html><html><head><meta charset="utf-8"><style>
*{box-sizing:border-box;margin:0;padding:0;-webkit-user-select:none;cursor:default}
html,body{background:transparent;height:100%;font:13px -apple-system,BlinkMacSystemFont,sans-serif;color:#f5f5f7;overflow:hidden}
#c{position:absolute;inset:0;border-radius:18px;border:1px solid rgba(255,255,255,.16);background:rgba(30,30,34,.92);display:flex;flex-direction:column;padding:12px;transition:border-color .2s,box-shadow .2s}
#c.over{border-color:rgba(100,210,255,.9);box-shadow:inset 0 0 0 1px rgba(100,210,255,.5)}
h1{font-size:14px;font-weight:600;display:flex;align-items:center;gap:8px;height:28px;cursor:grab}
h1 .n{color:rgba(255,255,255,.45);font-weight:500}
h1 .x{margin-left:auto;width:26px;height:26px;border-radius:13px;background:rgba(255,255,255,.1);display:grid;place-items:center;font-size:12px}
h1 .x:hover{background:#ff453a}
#g{flex:1;overflow-y:auto;display:grid;grid-template-columns:repeat(3,1fr);grid-auto-rows:88px;gap:4px;margin:8px 0;align-content:start}
.t{border-radius:13px;display:flex;flex-direction:column;align-items:center;padding:8px 4px 0;position:relative}
.t:hover{background:rgba(255,255,255,.08)} .t.s{background:rgba(100,210,255,.2);box-shadow:inset 0 0 0 1.3px rgba(100,210,255,.75)}
.i{width:38px;height:38px;border-radius:10px;background:rgba(255,255,255,.1);display:grid;place-items:center;font-size:11px;font-weight:600;color:rgba(255,255,255,.75);text-transform:uppercase}
.nm{font-size:11px;text-align:center;margin-top:6px;line-height:1.2;max-height:2.4em;overflow:hidden;word-break:break-word}
.t .r{position:absolute;top:2px;right:4px;width:18px;height:18px;border-radius:9px;background:rgba(0,0,0,.5);font-size:10px;display:none;place-items:center}
.t:hover .r{display:grid}
#e{flex:1;display:flex;flex-direction:column;align-items:center;justify-content:center;gap:6px;color:rgba(255,255,255,.6)}
#e b{color:#f5f5f7;font-size:15px}
#l{font-size:11px;color:rgba(255,255,255,.6);margin:0 2px 6px}
#d{display:flex;gap:8px}
.b{flex:1;height:34px;border-radius:17px;background:rgba(100,210,255,.25);display:flex;align-items:center;justify-content:center;gap:6px;font-weight:500;white-space:nowrap;overflow:hidden;padding:0 10px}
.b:hover{background:rgba(100,210,255,.85)}
#h{font-size:11px;color:rgba(255,255,255,.55);text-align:center;line-height:1.35}
</style></head><body><div id="c"></div><script>
let S={items:[],devs:[],over:false,anyDev:false},sel=new Set();
const post=o=>window.ipc.postMessage(JSON.stringify(o));
const esc=s=>s.replace(/[&<>"]/g,c=>({'&':'&amp;','<':'&lt;','>':'&gt;','"':'&quot;'}[c]));
function render(s){S=s;sel=new Set([...sel].filter(i=>i<s.items.length));draw()}
function draw(){
 const c=document.getElementById('c');c.className=S.over?'over':'';
 if(!S.items.length){c.innerHTML=`<div id="e"><div style="font-size:30px">📦</div><b>${S.over?'Отпускай':'Бросай сюда'}</b><span>потом отправишь на своё устройство</span></div>`;return}
 const n=sel.size&&sel.size<S.items.length?sel.size:0;
 let h=`<h1>📦 Контейнер <span class="n">${S.items.length}</span><span class="x" onclick="post({t:'close'})">✕</span></h1><div id="g">`;
 S.items.forEach((it,i)=>{const e=it.ext==='/'?'📁':esc((it.ext||'·').slice(0,4));h+=`<div class="t${sel.has(i)?' s':''}" onclick="tog(${i})" ondblclick="post({t:'open',i:${i}})"><div class="i">${e}</div><div class="nm">${esc(it.name)}</div><span class="r" onclick="event.stopPropagation();post({t:'rm',i:${i}})">✕</span></div>`});
 h+='</div>';
 if(S.devs.length){h+=`<div id="l">${n?`Отправить выбранные (${n}) на:`:'Отправить на:'}</div><div id="d">`;
  S.devs.slice(0,3).forEach(d=>{h+=`<div class="b" onclick="send('${d.key}')">${d.phone?'📱':'💻'} ${esc(d.name)}</div>`});h+='</div>'}
 else h+=`<div id="h">${S.anyDev?'Отметь своё устройство в меню Capsule — оно появится здесь':'Открой Capsule на ПК в этой же сети'}</div>`;
 c.innerHTML=h}
function tog(i){sel.has(i)?sel.delete(i):sel.add(i);draw()}
function send(k){post({t:'send',dev:k,files:sel.size&&sel.size<S.items.length?[...sel]:[]});sel.clear()}
// drag the box by its top or empty space
document.addEventListener('mousedown',e=>{if(e.button===0&&(e.target.id==='c'||e.target.id==='e'||e.target.tagName==='H1'||e.target.id==='g'))post({t:'drag'})});
draw();
</script></body></html>"#;

pub fn run() {
    let mut el = EventLoopBuilder::<()>::with_user_event().build();
    // a menu-bar app: no Dock icon, no window in ⌘Tab
    el.set_activation_policy(ActivationPolicy::Accessory);
    let proxy: EventLoopProxy<()> = el.create_proxy();
    let wake: Arc<dyn Fn() + Send + Sync> = { let p = Mutex::new(proxy); Arc::new(move || { let _ = p.lock().unwrap().send_event(()); }) };
    let (tx, rx) = std::sync::mpsc::channel::<Ev>();
    let bus = Bus { tx, wake: Some(wake.clone()) };
    let cfg = Cfg::load();
    let lan = crate::lan::start(bus, format!("{} · Mac", computer_name()), cfg.mine.clone());
    let (utx, urx) = std::sync::mpsc::channel::<Ui>();
    let mut app = App { lan, cfg, devs: vec![], tray: None, acts: HashMap::new(), boxw: None, shown: false, items: vec![], over: false, by_shake: false,
        shake: Shake { down: false, last: 0., dir: 0., ext: 0., turns: vec![], fired: false }, hide_at: None, screen: (1440., 900.) };
    let mut held = false;
    el.run(move |event, target, cf| {
        // the pointer is watched closely only while the button is down
        *cf = ControlFlow::WaitUntil(Instant::now() + Duration::from_millis(if held { 16 } else { 120 }));
        if let Event::NewEvents(StartCause::Init) = event {
            let m = app.menu();
            app.tray = TrayIconBuilder::new().with_icon_templated(icon()).with_tooltip("Capsule").with_menu(Box::new(m)).build().ok();
            if let Some(mon) = target.primary_monitor() { let s = mon.scale_factor(); let z = mon.size(); app.screen = (z.width as f64 / s, z.height as f64 / s); }
            // the box: hidden until a shake
            if let Ok(w) = WindowBuilder::new().with_title("Контейнер").with_decorations(false).with_transparent(true).with_always_on_top(true)
                .with_visible_on_all_workspaces(true).with_focused(false).with_resizable(false).with_visible(false)
                .with_inner_size(LogicalSize::new(BOX_W, BOX_H)).build(target) {
                let _ = window_vibrancy::apply_vibrancy(&w, window_vibrancy::NSVisualEffectMaterial::HudWindow, Some(window_vibrancy::NSVisualEffectState::Active), Some(18.));
                let (u1, u2, w1, w2) = (utx.clone(), utx.clone(), wake.clone(), wake.clone());
                let wv = WebViewBuilder::new().with_html(PAGE).with_transparent(true)
                    .with_ipc_handler(move |r| { if let Ok(v) = serde_json::from_str::<Value>(r.body()) { let _ = u1.send(Ui::Js(v)); w1(); } })
                    .with_drag_drop_handler(move |e| {
                        let m = match e { DragDropEvent::Enter { .. } | DragDropEvent::Over { .. } => Ui::Enter, DragDropEvent::Leave => Ui::Leave, DragDropEvent::Drop { paths, .. } => Ui::Drop(paths), _ => return true };
                        let _ = u2.send(m); w2(); true
                    })
                    .build(&w);
                if let Ok(wv) = wv { app.boxw = Some((w, wv)); }
            }
        }
        while let Ok(Ev::Lan(e)) = rx.try_recv() { app.event(e); }
        while let Ok(m) = MenuEvent::receiver().try_recv() { app.act(&m.id.0); }
        while let Ok(m) = urx.try_recv() { app.ui(m); }
        held = app.pointer();
    });
}
