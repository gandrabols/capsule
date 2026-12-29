// Self-check: renders every state of the island to raw images without opening a window.
use crate::app::*; use crate::bus::*; use crate::gfx::*; use crate::{icons, media};
use windows::Win32::System::Com::*;

pub fn run(a: &[String]) {
    unsafe { let _ = CoInitializeEx(None, COINIT_MULTITHREADED); }
    let dir = &a[0]; let s: f32 = a.get(2).and_then(|x| x.parse().ok()).unwrap_or(1.5);
    let (w, h) = ((WW * s) as u32, (WH * s) as u32);
    let log = |m: String| { use std::io::Write; if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(format!("{dir}/log.txt")) { let _ = writeln!(f, "{m}"); } };
    let mut g = match Gfx::new(None, w, h, s) { Ok(g) => g, Err(e) => { log(format!("gfx: {e:?}")); return } };
    if let Ok((bw, bh, px)) = std::fs::read(&a[1]).map_err(|_| windows::core::Error::empty()).and_then(|b| media::decode(&b, 4000)) { if let Err(e) = g.set_backdrop_pixels(bw, bh, &px) { log(format!("bg {e:?}")); } }
    let cfg = Cfg { lan_mine: vec![], keys: crate::keys::DEFAULTS, city: "Лион".into(), autohide: true, mouse: false, lang: true, visible: false, tint: 0.5, tasks: vec![("Позвонить в сервис".into(), false), ("Купить билеты на поезд".into(), false), ("Разобрать папку Загрузки".into(), true)], shelf: vec![], uses: Default::default(), timer_s: 25 * 60, hid_icons: false, dock: None, stash: vec![], stash_pos: None, shake: true, sounds: true, wave: true, notes: vec![("2026-12-18".into(), "Префектура, к 10:00, взять паспорт".into()), ("2026-12-18".into(), "Забрать посылку на почте".into()), ("2026-12-24".into(), "Купить подарки".into()), ("2026-12-30".into(), "Позвонить врачу".into())] };
    let mut cfg = cfg; if a.get(3).map(|x| x == "mk").unwrap_or(false) { cfg.autohide = false; }
    let mut p = App::new(g, cfg, Links { media: None, audio: None, sys: None, desk: None });
    p.now = Now { y: 2026, mo: 12, d: 17, wd: 3, h: 22, mi: 9 };
    p.audio = Audio { vol: 0.62, has_mic: true, device: "Наушники".into(), ..Default::default() };
    p.stats = Stats { cpu: 0.23, ram: 0.58, disk: 0.81, down: 2.4e6, up: 180e3, ..Default::default() };
    p.weather = Weather { ok: true, city: "Лион".into(), temp: 6.4, feels: 3.8, code: 2, day: false, days: vec![("2026-12-17".into(), 2, 8., 2.), ("2026-12-18".into(), 61, 9., 4.), ("2026-12-19".into(), 3, 7., 1.), ("2026-12-20".into(), 71, 2., -3.)], err: String::new() };
    let mk = |n: &str, c: Cat| Item { name: n.into(), low: n.to_lowercase(), path: format!("C:\\{n}"), cat: c, thumb: matches!(c, Cat::Images | Cat::Design | Cat::Video) };
    let mut v = vec![];
    for n in ["Discord", "Photoshop", "Illustrator", "Sublime Text", "CapCut", "Zoom Workplace", "Microsoft Edge", "PDF Editor"] { v.push(mk(n, Cat::Apps)) }
    for n in ["GeForce NOW", "Minecraft"] { v.push(mk(n, Cat::Games)) }
    for n in ["Французский", "ролики", "фильмы", "Новая папка", "Telegram", "TempProjects", "EnglishGame"] { v.push(mk(n, Cat::Folders)) }
    for n in ["Тетрадь.pdf", "Книга.pdf", "Французский 30 дней.pdf", "Новый текстовый документ.txt"] { v.push(mk(n, Cat::Docs)) }
    for n in ["Flowers.psd", "Обложка.ai"] { v.push(mk(n, Cat::Design)) }
    for n in ["1.jpg", "HOLO.png", "Закат на море.heic"] { v.push(mk(n, Cat::Images)) }
    for n in ["клип.mp4"] { v.push(mk(n, Cat::Video)) }
    for n in ["index.html"] { v.push(mk(n, Cat::Code)) }
    for n in ["Архив.zip"] { v.push(mk(n, Cat::Archives)) }
    for n in ["Этот компьютер", "Корзина"] { v.push(mk(n, Cat::System)) }
    p.desk = v;
    // made-up colourful icons
    for (i, it) in p.desk.clone().iter().enumerate() { if i % 5 != 4 { let t = i as f32 * 1.3; let (iw, ih) = if it.thumb { (96, 64) } else { (96, 96) }; let mut px = vec![0u8; iw * ih * 4]; for y in 0..ih { for x in 0..iw { let c = |k: f32| ((0.5 + 0.45 * (t + k + y as f32 / 70.).sin()) * 255.) as u8; let (dx, dy) = ((x as f32 - 47.5).abs() - 28., (y as f32 - 47.5).abs() - 28.); let d = (dx.max(0.).powi(2) + dy.max(0.).powi(2)).sqrt(); let o = if it.thumb || d < 19. { 255 } else { 0 }; if o > 0 { let q = (y * iw + x) * 4; px[q] = c(0.); px[q + 1] = c(2.1); px[q + 2] = c(4.2); px[q + 3] = 255; } } } p.event(Ev::Icon(it.path.clone(), Some((iw as u32, ih as u32, px)))); } }
    if a.get(3).map(|x| x == "live").unwrap_or(false) {
        // real services, no window
        let (tx, rx) = std::sync::mpsc::channel(); let bus = Bus { tx, hwnd: 0 };
        p.l = Links { media: None, audio: Some(crate::audio::start(bus.clone())), sys: Some(crate::sys::start(bus.clone(), "Лион".into())), desk: Some(crate::desk::start(bus.clone())) };
        p.desk.clear(); p.set_open(true); p.go(Tab::Desk); p.demo_settle();
        let t = std::time::Instant::now();
        while t.elapsed().as_secs() < 9 {
            while let Ok(e) = rx.recv_timeout(std::time::Duration::from_millis(30)) {
                match &e { Ev::Desk(v) => for i in v { log(format!("{:?} {} <- {}", i.cat, i.name, i.path)) }, Ev::Apps(v) => log(format!("apps {}", v.len())), Ev::Stats(s) => log(format!("cpu {:.2} ram {:.2} disk {:.2} net {:.0}", s.cpu, s.ram, s.disk, s.down)), Ev::Weather(w) => log(format!("{w:?}")), Ev::Icon(n, i) => log(format!("icon {n} {:?}", i.as_ref().map(|x| (x.0, x.1)))), Ev::Audio(a, _) => log(format!("vol {} {}", a.vol, a.device)), _ => {} }
                p.event(e);
            }
            let _ = p.frame(0.03);
        }
        if let Ok(b) = p.g.readback() { let _ = std::fs::write(format!("{dir}/live_{w}x{h}.bgra"), b); }
        return;
    }
    let mut n = 0;
    let mut save = |p: &mut App, name: &str| {
        p.demo_settle(); let mut t = 0.;
        for _ in 0..40 { if let Err(e) = p.frame(0.03) { log(format!("{name}: {e:?}")); return } t += 0.03; } let _ = t;
        match p.g.readback() { Ok(b) => { let _ = std::fs::write(format!("{dir}/{n:02}_{name}_{w}x{h}.bgra", n = n), b); } Err(e) => log(format!("{name}: {e:?}")) }
        n += 1; log(format!("{name} ok"));
    };
    save(&mut p, "idle");
    p.demo_timer(734.); save(&mut p, "idle_timer"); 
    let mut art = vec![0u8; 256 * 256 * 4];
    for y in 0..256usize { for x in 0..256usize { let (fx, fy) = (x as f32 / 255., y as f32 / 255.); let d = ((fx - 0.62).powi(2) + (fy - 0.42).powi(2)).sqrt(); let s = (1. - (d - 0.2) * 60.).clamp(0., 1.); let o = (y * 256 + x) * 4; let m = |a: f32, b: f32| ((a + (b - a) * s) * 255.) as u8; art[o] = m(0.35 + 0.3 * fy, 0.55); art[o + 1] = m(0.12 + 0.2 * fx, 0.78); art[o + 2] = m(0.45 + 0.5 * fy, 1.0); art[o + 3] = 255; } }
    let acc = media::accent(&art);
    p.event(Ev::Art(1, Some((256, 256, art, acc))));
    p.media = Media { on: true, playing: true, title: "Ночной поезд на юг".into(), artist: "Тихий Берег".into(), app: "Spotify".into(), pos: 91., dur: 214., at: Some(std::time::Instant::now()), can_seek: true, can_next: true, can_prev: true, sessions: 2, art_id: 1 };
    if a.get(3).map(|x| x.starts_with("wave")).unwrap_or(false) {
        // stills of the wave between tabs; "wave:n" keeps every n-th frame of 60 a second
        let step: usize = a[3].split(':').nth(1).and_then(|x| x.parse().ok()).unwrap_or(5);
        p.timer_end_clear(); p.set_open(true); p.demo_settle(); p.demo_mouse(170., 40.); for _ in 0..30 { let _ = p.frame(0.03); }
        let put = |p: &App, n: &str| if let Ok(b) = p.g.readback() { let _ = std::fs::write(format!("{dir}/{n}_{w}x{h}.bgra"), b); };
        put(&p, "w0_000");
        for (k, t) in [Tab::Desk, Tab::Tools, Tab::Home].into_iter().enumerate() {
            p.go(t); let mut i = 0;
            loop { let _ = p.frame(1. / 60.); i += 1; if i % step == 0 { put(&p, &format!("w{}_{i:03}", k + 1)); } if p.wave.is_none() && i > 45 { break } }
            for _ in 0..30 { let _ = p.frame(0.03); } put(&p, &format!("w{}_end", k + 1));
        }
        // tabs changed before the last wave has finished
        for (k, (t, n)) in [(Tab::Desk, 9), (Tab::Friends, 7), (Tab::Set, 14), (Tab::Desk, 5), (Tab::Home, 12)].into_iter().enumerate() { p.go(t); for i in 0..n { let _ = p.frame(1. / 60.); if i + 1 == n || i == 0 { put(&p, &format!("x{k}_{i:02}")); } } }
        for _ in 0..60 { let _ = p.frame(1. / 60.); } put(&p, "x_end");
        // closed in the middle of a wave, then opened again
        p.go(Tab::Tools); for _ in 0..12 { let _ = p.frame(1. / 60.); } p.set_open(false); for i in 0..40 { let _ = p.frame(1. / 60.); if i % 6 == 0 { put(&p, &format!("y_{i:02}")); } }
        p.set_open(true); for i in 0..60 { let _ = p.frame(1. / 60.); if i % 8 == 0 { put(&p, &format!("z_{i:02}")); } } put(&p, "z_end");
        // the wave switched off in settings
        p.cfg.wave = false; p.go(Tab::Home); for i in 0..24 { let _ = p.frame(1. / 60.); if i % 3 == 0 { put(&p, &format!("n_{i:02}")); } }
        log("wave ok".into()); return;
    }
    if a.get(3).map(|x| x == "gauges").unwrap_or(false) {
        // the load of the system: calm, busy, on battery, on the way to a new level
        p.set_open(true); p.go(Tab::Home); p.demo_settle();
        let mut put = |p: &mut App, n: &str, k: usize| { for _ in 0..k { let _ = p.frame(1. / 60.); } if let Ok(b) = p.g.readback() { let _ = std::fs::write(format!("{dir}/{n}_{w}x{h}.bgra"), b); } };
        let st = |cpu, ram, disk, bat| Stats { cpu, ram, disk, down: 2.4e6, up: 180e3, bat, ..Default::default() };
        p.stats = st(0.23, 0.64, 0.81, None); put(&mut p, "a", 90);
        p.stats = st(1.0, 0.93, 0.5, Some((0.76, false))); for i in 0..5 { put(&mut p, &format!("b{i}"), 5); } put(&mut p, "c", 90);
        p.stats = st(0.02, 0.36, 0.97, Some((0.14, false))); put(&mut p, "d", 120); p.stats.bat = Some((1.0, true)); put(&mut p, "e", 120);
        log("gauges ok".into()); return;
    }
    if a.get(3).map(|x| x.starts_with("ball")).unwrap_or(false) {
        // the timer: how it looks at several levels, running, paused, being poured
        p.timer_end_clear(); p.clips = vec!["https://example.com/статья".into(), "Адрес: 12 rue de la Paix".into()]; p.demo_secs(600); p.set_open(true); p.go(Tab::Tools); p.demo_settle();
        let only = a[3].split(':').nth(1).unwrap_or("").to_string();
        let mut put = |p: &mut App, n: &str, k: usize| { if !only.is_empty() && !only.contains(&n[..1]) { return } for _ in 0..k { let _ = p.frame(1. / 60.); } if let Ok(b) = p.g.readback() { let _ = std::fs::write(format!("{dir}/{n}_{w}x{h}.bgra"), b); } };
        let c = (450. - 380. + 18. + 110., 60. + 8. + 86.);
        for _ in 0..12 { let _ = p.frame(0.034); }
        for (n, t) in [("a_10", 600), ("b_05", 300), ("c_25", 1500), ("d_45", 2700), ("e_60", 3600), ("f_85", 5100)] { p.demo_secs(t); p.demo_still(); put(&mut p, n, 8); }
        p.demo_secs(1500);
        for (n, t) in [("g_run", 1494.), ("h_half", 734.), ("i_low", 190.)] { p.demo_timer(t); p.demo_still(); put(&mut p, n, 8); }
        p.demo_pause(); p.demo_still(); put(&mut p, "n_pause", 20);
        // pulled by hand: up, sideways, let go
        p.demo_secs(600); p.demo_still(); p.inp.inside = true; p.inp.m = (c.0 + 10., c.1 + 20.); put(&mut p, "j_1", 10);
        p.inp.down = true; p.inp.press = true; p.inp.press_at = p.inp.m; put(&mut p, "k", 1);
        for i in 0..14 { p.inp.m = (c.0 + 10. + 1.5 * i as f32, c.1 + 20. - 4. * i as f32); put(&mut p, &format!("k_{i:02}"), 1); }
        p.inp.down = false; p.inp.release = true; for i in 0..12 { put(&mut p, &format!("l_{i:02}"), 6); }
        p.inp.inside = false; p.demo_start(); for i in 0..16 { put(&mut p, &format!("m_{i:02}"), 5); }
        log("ball ok".into()); return;
    }
    if a.get(3).map(|x| x == "film").unwrap_or(false) {
        // a short film of the capsule moving: frames cropped to the top of the screen
        p.timer_end_clear();
        let (cw, chh) = ((800. * s) as usize, (520. * s) as usize); let x0 = ((WW - 800.) / 2. * s) as usize;
        let mut k = 0;
        let mut shoot = |p: &mut App, secs: f32, k: &mut usize| {
            let n = (secs * 30.) as usize;
            for _ in 0..n {
                let _ = p.frame(1. / 30.);
                if let Ok(b) = p.g.readback() {
                    let mut o = Vec::with_capacity(cw * chh * 4);
                    for y in 0..chh { let r0 = (y * w as usize + x0) * 4; o.extend_from_slice(&b[r0..r0 + cw * 4]); }
                    let _ = std::fs::write(format!("{dir}/f{:04}_{cw}x{chh}.bgra", *k), o);
                }
                *k += 1;
            }
        };
        let cx = WW / 2.;
        p.demo_media(false); p.demo_settle();
        shoot(&mut p, 0.4, &mut k);
        p.inp.inside = true; p.inp.m = (cx + 70., 20.); shoot(&mut p, 0.6, &mut k);
        p.inp.m = (cx - 90., 20.); shoot(&mut p, 0.5, &mut k);
        p.set_open(true); p.acts.clear(); shoot(&mut p, 1.1, &mut k);
        p.inp.inside = false; p.set_open(false); p.acts.clear(); shoot(&mut p, 0.9, &mut k);
        p.toast(Toast::Saved("Отчёт.pdf".into(), String::new()), 1.4); p.acts.clear(); shoot(&mut p, 1.7, &mut k);
        p.toast(Toast::Poke("Ваня".into(), 1), 1.4); p.acts.clear(); shoot(&mut p, 1.7, &mut k);
        p.dropping = true; p.inp.inside = true;
        for i in 0..24 { p.inp.m = (cx - 260. + i as f32 * 14., 60. - (i as f32 * 0.25).sin() * 20.); shoot(&mut p, 1. / 30., &mut k); }
        shoot(&mut p, 0.4, &mut k);
        p.dropping = false; p.inp.inside = false; p.toast(Toast::Info(icons::INBOX, "На полке".into()), 1.2); p.acts.clear(); shoot(&mut p, 1.4, &mut k);
        log(format!("film {k} frames"));
        return
    }
    p.demo_media(false); save(&mut p, "media_timer");
    p.demo_media(true); save(&mut p, "peek"); p.demo_media(false);
    p.toast(Toast::Volume, 100.); save(&mut p, "volume");
    p.toast(Toast::Lang("RU".into(), "Русский".into()), 100.); save(&mut p, "lang");
    p.toast(Toast::Device("AirPods Pro".into()), 100.); save(&mut p, "device");
    p.dropping = true; p.inp.m = (300., 40.); save(&mut p, "drop"); p.dropping = false;
    p.toast(Toast::TimerDone, 100.); save(&mut p, "done");
    p.cfg.dock = Some(p.desk.iter().take(4).map(|i| (i.name.clone(), i.path.clone())).collect());
    p.set_open(true); save(&mut p, "home");
    p.dropping = true; p.inp.m = (200., 300.); save(&mut p, "home_drop"); p.dropping = false;
    p.cfg.dock = Some(p.desk.iter().take(9).map(|i| (i.name.clone(), i.path.clone())).collect()); save(&mut p, "home_full"); p.cfg.dock = Some(p.desk.iter().take(4).map(|i| (i.name.clone(), i.path.clone())).collect());
    p.demo_day((2026, 12, 18)); save(&mut p, "day"); p.demo_day((2026, 12, 22)); save(&mut p, "day_empty"); p.set_open(false); p.toast(Toast::Note("Префектура, к 10:00, взять паспорт  +1".into()), 100.); save(&mut p, "note_toast"); p.set_open(true);
    p.go(Tab::Desk); save(&mut p, "desk");
    let sh = p.cfg.shelf.clone(); p.cfg.shelf.clear(); p.go(Tab::Shelf); save(&mut p, "shelf_empty");
    p.dropping = true; save(&mut p, "shelf_drop"); p.dropping = false;
    p.cfg.shelf = vec![r"C:\Users\Admin\Documents\Работа".into(), r"C:\Users\Admin\Downloads".into(), r"D:\Фото\2026".into(), r"C:\Users\Admin\Documents\Счёт EDF.pdf".into(), r"C:\Users\Admin\Desktop\Проекты".into(), r"C:\Users\Admin\Music".into(), r"E:\Игры".into(), r"C:\Users\Admin\Documents\Резюме.docx".into(), r"C:\Users\Admin\Videos\Отпуск.mp4".into(), r"C:\Users\Admin\Documents\Французский".into()];
    p.go(Tab::Shelf); save(&mut p, "shelf"); p.cfg.shelf = sh;
    p.clips = vec!["https://example.com/статья".into(), "Адрес: 12 rue de la Paix".into(), "Встреча в четверг в 18:30".into()];
    p.demo_secs(12 * 60 + 35); p.go(Tab::Tools); save(&mut p, "tools"); p.demo_junk(crate::clean::Junk { temp: 2_340_000_000, temp_n: 1832, bin: 1_120_000_000, bin_n: 41, free: 61_400_000_000, total: 476_000_000_000 }); p.demo_calc("1 250 × 3 + 15%"); save(&mut p, "tools_calc"); p.demo_calc("");
    p.demo_secs(83 * 60 + 5); p.inp.m = (450. - 380. + 18. + 110. + 30., 60. + 8. + 79. - 52.); p.inp.inside = true; save(&mut p, "tools_hover"); p.inp.inside = false;
    p.demo_secs(25 * 60); p.demo_timer(734.); save(&mut p, "tools_run"); p.demo_secs(25 * 60);
    p.go(Tab::Set); save(&mut p, "settings");
    {
        // a made-up video picture: warm sunset bands
        let (w, h) = (320u32, 180u32); let mut px = vec![0u8; (w * h * 4) as usize];
        for y in 0..h { for x in 0..w { let i = ((y * w + x) * 4) as usize; let t = y as f32 / h as f32; let sun = (((x as f32 - 210.).powi(2) + (y as f32 - 70.).powi(2)).sqrt() < 34.) as u8 as f32;
            let r = 250. - 120. * t + sun * 5.; let g = 120. + 60. * (1. - t) + sun * 120.; let b = 90. + 120. * t; px[i] = b.min(255.) as u8; px[i + 1] = g.min(255.) as u8; px[i + 2] = r.min(255.) as u8; px[i + 3] = 255; } }
        let _ = (w, h, px);
        p.set_open(false); p.demo_friends(true); p.set_open(true); p.go(Tab::Friends); p.acts.clear(); save(&mut p, "friends");
        p.set_open(false); p.demo_naming(); p.set_open(true); p.go(Tab::Friends); p.demo_naming(); p.acts.clear(); save(&mut p, "friends_new");
        p.set_open(false); p.demo_friends(false); p.demo_ask(0); save(&mut p, "ask_friend");
        p.demo_ask(1); save(&mut p, "ask_file"); p.asks.clear();
        p.toast(Toast::Poke("Ваня".into(), 1), 100.); save(&mut p, "poke"); p.toast = None;
        p.toast(Toast::Msg("a".into(), "Ваня".into(), "Ты где? Мы уже у входа".into()), 100.); save(&mut p, "msg_short");
        p.toast(Toast::Msg("a".into(), "Мама".into(), "Не забудь купить хлеб и молоко по дороге домой, и позвони бабушке".into()), 100.); save(&mut p, "msg_long"); p.toast = None;
        p.set_open(false); p.demo_friends(false); p.set_open(true); p.go(Tab::Friends); p.demo_chat(); p.acts.clear(); save(&mut p, "chat");
        p.set_open(false); p.demo_friends(false); p.set_open(true); p.go(Tab::Friends); p.demo_lan(false); p.acts.clear(); save(&mut p, "nearby");
        p.set_open(false); p.fr_mode_reset(); p.demo_lan(true); p.set_open(false); save(&mut p, "nearby_ask"); p.asks.clear(); p.fr_mode_reset();
        p.set_open(false); p.demo_friends(false); for l in p.demo_edit() { log(l); } p.acts.clear(); save(&mut p, "edit_code");
        p.set_open(false); p.tr_open(""); p.paste("Bonjour, je voudrais réserver une table pour deux personnes ce soir vers vingt heures, si possible près de la fenêtre. Merci beaucoup et à bientôt !"); p.demo_tr_sel(); p.acts.clear(); save(&mut p, "tr_edit"); p.set_open(false);
        p.set_open(true); p.go(Tab::Set);
    }
    p.upd = Some(("2.9.0".into(), "https://x/Capsule-Setup.exe".into(), String::new())); p.upd_st = 3; save(&mut p, "settings_upd");
    p.upd_st = 2; p.upd = None; p.set_open(false);
    for i in 0..4u8 { p.tour = Some(i); p.toast(Toast::Tip(i), 100.); save(&mut p, &format!("tip{i}")); }
    p.tour = None; p.toast(Toast::Update("2.7.0".into()), 100.); save(&mut p, "upd_toast"); p.toast = None; p.go(Tab::Set);
    p.tr_open("Votre rendez-vous à la préfecture est confirmé pour le lundi 22 décembre à 10h. Merci de vous présenter avec votre passeport et un justificatif de domicile.");
    p.acts.clear();
    if let Some(t) = &mut p.tr { t.busy = false; t.from = "fr".into(); t.out = "Ваша запись в префектуру подтверждена на понедельник, 22 декабря, в 10:00. Пожалуйста, приходите с паспортом и подтверждением адреса проживания.".into(); }
    save(&mut p, "translate");
    if let Some(t) = &mut p.tr { t.busy = true; t.out.clear(); } save(&mut p, "translate_busy");
    p.set_open(false); p.tr_open(""); p.acts.clear(); save(&mut p, "translate_empty"); p.set_open(false);
    for (v, n) in [(0., "d0"), (0.1, "d10"), (0.5, "d50"), (1., "d100")] { p.cfg.tint = v; save(&mut p, n); }
    p.cfg.visible = true; p.cfg.tint = 0.1; save(&mut p, "solid10"); p.cfg.visible = false; p.cfg.tint = 0.5;
    // motion: frames of opening and of coming out from under the edge
    {
        p.go(Tab::Home); p.set_open(false); p.demo_settle();
        p.set_open(true);
        for i in 0..14 { let _ = p.frame(1. / 60.); let _ = p.frame(1. / 60.); if let Ok(b) = p.g.readback() { let _ = std::fs::write(format!("{dir}/m{i:02}_open_{w}x{h}.bgra"), b); } }
        p.set_open(false); p.media = Media::default(); p.reveal = false; let _ = p.frame(0.016); p.demo_settle(); let _ = p.frame(0.016); p.demo_settle(); p.reveal = true;
        for i in 0..14 { let _ = p.frame(1. / 60.); let _ = p.frame(1. / 60.); if let Ok(b) = p.g.readback() { let _ = std::fs::write(format!("{dir}/n{i:02}_drop_{w}x{h}.bgra"), b); } }
        log("motion ok".into());
    }
    p.set_open(true); p.demo_settle(); p.demo_search("фр"); save(&mut p, "search");
    p.demo_search(""); p.media = Media::default(); p.weather = Weather::default(); p.cfg.city.clear(); p.clips.clear(); p.cfg.tasks.clear(); p.go(Tab::Home); save(&mut p, "home_empty");
    let _ = icons::X;
    // the container
    let bgp = std::fs::read(&a[1]).ok().and_then(|b| media::decode(&b, 4000).ok());
    let mut st = crate::stash::Stash::new(vec![], None);
    let two: Vec<String> = vec![r"C:\Users\Admin\Desktop\Договор аренды.pdf".into(), r"C:\Users\Admin\Desktop\фото паспорта.jpg".into()];
    let many: Vec<String> = ["Отчёт.docx", "Фото 1.jpg", "Фото 2.jpg", "Проект.psd", "Музыка", "Архив.zip", "Видео.mp4"].iter().map(|n| format!("C:\\Users\\Admin\\Desktop\\{n}")).collect();
    let mut k = 90;
    for (name, items, over) in [("stash_empty", vec![], false), ("stash_over", vec![], true), ("stash_two", two.clone(), false), ("stash_many", many, false), ("stash_add", two, true), ("stash_sel", vec![], false)] {
        if name == "stash_sel" { st.items = ["Отчёт.docx", "Фото 1.jpg", "Фото 2.jpg", "Проект.psd", "Музыка"].iter().map(|n| format!("C:\\{n}")).collect(); st.sel = vec![st.items[1].clone(), st.items[2].clone()]; st.over = false; } else {
        st.items = items; st.over = over; st.sel.clear(); }
        // my devices nearby: buttons in the box
        st.devs = if name == "stash_many" || name == "stash_sel" { vec![("A".into(), "MacBook Air · Mac".into(), false), ("B".into(), "Pixel 8".into(), true)] } else if name == "stash_two" { vec![("A".into(), "MacBook Air · Mac".into(), false)] } else { vec![] };
        match st.demo(s, bgp.as_ref()) { Some((w, h, px)) => { let _ = std::fs::write(format!("{dir}/{k:02}_{name}_{w}x{h}.bgra"), px); log(format!("{name} ok")); } None => log(format!("{name} failed")) }
        k += 1;
    }
}
