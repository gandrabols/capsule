//! Without a Mac (Linux): the same network part in a terminal, to check it against Capsule on Windows.
//!   Capsule recv <secs>          take everything offered, print what happens
//!   Capsule send <file> <secs>   send the file and a text to the first device found, then mark it mine and share the clipboard
use crate::bus::{Bus, Ev};
use crate::lan::{Cmd, LEv};
use std::time::{Duration, Instant};

pub fn run() {
    let a: Vec<String> = std::env::args().collect();
    let mode = a.get(1).cloned().unwrap_or_default();
    let secs: u64 = a.last().and_then(|s| s.parse().ok()).unwrap_or(60);
    let (tx, rx) = std::sync::mpsc::channel();
    let bus = Bus { tx, wake: None };
    let lan = crate::lan::start(bus, format!("Linux {mode}"), vec![]);
    let t = Instant::now(); let mut other: Option<String> = None; let mut sent = false;
    while t.elapsed() < Duration::from_secs(secs) {
        if let Ok(Ev::Lan(e)) = rx.recv_timeout(Duration::from_millis(200)) {
            if !matches!(e, LEv::Prog(..)) { println!("{e:?}"); }
            match e {
                LEv::Devs(v) => {
                    if other.is_none() { other = v.iter().find(|d| d.online && d.ok).map(|d| d.key.clone()); if mode == "mine" { if let Some(k) = &other { let _ = lan.send(Cmd::Mine(k.clone(), true)); } } }
                }
                LEv::Ask(id, ..) => { let _ = lan.send(Cmd::Answer(id, true)); }
                _ => {}
            }
        }
        if mode == "send" && !sent && t.elapsed() > Duration::from_secs(5) {
            if let Some(k) = other.clone() {
                sent = true;
                let _ = lan.send(Cmd::Send(k.clone(), vec![a[2].clone()]));
                std::thread::sleep(Duration::from_secs(3));
                let _ = lan.send(Cmd::Text(k.clone(), "Текст с Linux".into()));
                std::thread::sleep(Duration::from_secs(2));
                let _ = lan.send(Cmd::Mine(k.clone(), true));
                std::thread::sleep(Duration::from_millis(500));
                let _ = lan.send(Cmd::Clip("Общий буфер с Linux".into()));
            }
        }
    }
    println!("done");
}
