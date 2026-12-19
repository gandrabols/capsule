//! Capsule for Mac: a menu-bar icon, nothing else on screen.
//! Devices nearby (Capsule PCs, anything with LocalSend), files both ways, a shared clipboard with my own
//! devices, and a file held at the left or right screen edge for a second flies to the device set for that edge.
//! The network part is the same file the Windows Capsule uses (src/lan.rs).
#![cfg_attr(target_os = "macos", windows_subsystem = "windows")]

#[path = "../../src/lan.rs"]
mod lan;

pub const NAME: &str = "Capsule";

/// What lan.rs talks to: a channel, and a nudge for the UI loop.
pub mod bus {
    pub enum Ev { Lan(crate::lan::LEv) }
    #[derive(Clone)]
    pub struct Bus { pub tx: std::sync::mpsc::Sender<Ev>, pub wake: Option<std::sync::Arc<dyn Fn() + Send + Sync>> }
    impl Bus {
        pub fn send(&self, e: Ev) { let _ = self.tx.send(e); if let Some(w) = &self.wake { w() } }
    }
}

pub mod sys {
    /// A line in the log (~/Library/Logs/Capsule.log on a Mac), the end kept.
    pub fn netlog(line: &str) {
        let home = std::env::var("HOME").unwrap_or(".".into());
        let f = if cfg!(target_os = "macos") { std::path::PathBuf::from(&home).join("Library/Logs/Capsule.log") } else { std::path::PathBuf::from(&home).join(".config/capsule/capsule.log") };
        let _ = std::fs::create_dir_all(f.parent().unwrap());
        let mut old = std::fs::read_to_string(&f).unwrap_or_default();
        if old.len() > 100_000 { old = old[old.len() - 60_000..].split_once('\n').map(|x| x.1.to_string()).unwrap_or_default(); }
        let t = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
        let _ = std::fs::write(&f, format!("{old}{t} {line}\n"));
    }
}

/// Settings: my devices, the shared clipboard, which device each screen edge sends to.
pub mod cfg {
    use serde_json::{json, Value};
    #[derive(Default, Clone)]
    pub struct Cfg { pub mine: Vec<(String, String)>, pub sync: bool, pub side: Vec<(String, u8)> }
    fn path() -> std::path::PathBuf {
        let home = std::env::var("HOME").unwrap_or(".".into());
        if cfg!(target_os = "macos") { std::path::PathBuf::from(home).join("Library/Application Support/Capsule/mac.json") } else { std::path::PathBuf::from(home).join(".config/capsule/mac.json") }
    }
    impl Cfg {
        pub fn load() -> Cfg {
            let v: Value = std::fs::read(path()).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
            Cfg {
                mine: v["mine"].as_array().map(|a| a.iter().filter_map(|t| Some((t["k"].as_str()?.into(), t["a"].as_str().unwrap_or("").into()))).collect()).unwrap_or_default(),
                sync: v["sync"].as_bool().unwrap_or(false),
                side: v["side"].as_array().map(|a| a.iter().filter_map(|t| Some((t["k"].as_str()?.into(), t["s"].as_u64()? as u8))).collect()).unwrap_or_default(),
            }
        }
        pub fn save(&self) {
            let v = json!({"mine": self.mine.iter().map(|t| json!({"k": t.0, "a": t.1})).collect::<Vec<_>>(), "sync": self.sync, "side": self.side.iter().map(|t| json!({"k": t.0, "s": t.1})).collect::<Vec<_>>()});
            let p = path(); let _ = std::fs::create_dir_all(p.parent().unwrap());
            let _ = std::fs::write(p, serde_json::to_vec_pretty(&v).unwrap_or_default());
        }
        /// The device for the left (1) or right (2) edge: the one set for it, or my only device here now.
        pub fn side_dev(&self, devs: &[crate::lan::Dev], side: u8) -> Option<(String, String)> {
            let here: Vec<&crate::lan::Dev> = devs.iter().filter(|d| d.mine && d.online).collect();
            if let Some(d) = here.iter().find(|d| self.side.iter().any(|x| x.0 == d.key && x.1 == side)) { return Some((d.key.clone(), d.alias.clone())) }
            let set = here.iter().filter(|d| self.side.iter().any(|x| x.0 == d.key)).count();
            if here.len() == 1 && set == 0 { return Some((here[0].key.clone(), here[0].alias.clone())) }
            None
        }
    }
}

#[cfg(target_os = "macos")]
mod app;
#[cfg(not(target_os = "macos"))]
mod cli;

fn main() {
    #[cfg(target_os = "macos")]
    app::run();
    #[cfg(not(target_os = "macos"))]
    cli::run();
}
