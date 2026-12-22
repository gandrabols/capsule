// Friends: Capsule to Capsule over iroh (QUIC + TLS 1.3, both ends proven by their Ed25519 keys).
// No accounts: a friend is a public key. One adds another with an invite code that is good for 10 minutes;
// after that only friends can reach us at all. Pokes and files go straight between computers, through a relay
// only when the routers will not let them meet. The network runs on its own thread; the capsule hears of it
// through the bus like everything else.
use crate::bus::*;
use iroh::endpoint::{presets, Connection};
use iroh::{Endpoint, EndpointAddr, EndpointId, SecretKey, TransportAddr};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tokio::io::AsyncWriteExt;

const ALPN: &[u8] = b"/capsule/friends/1";
const INVITE_LIFE: Duration = Duration::from_secs(600);
const MSG_MAX: usize = 64 * 1024;

#[derive(Clone, Debug)]
pub struct Friend { pub id: String, pub name: String, addrs: Vec<SocketAddr>, relay: Option<String> }

pub enum Cmd {
    /// make sure the network is up (opening the tab, or friends on file)
    Start,
    Rename(String),
    Invite,
    Join(String),
    /// someone asked to be a friend: yes or no
    Answer(String, bool),
    Poke(String, u8),
    /// a short text message to a friend
    Say(String, String),
    Send(String, Vec<String>),
    /// a file offered to us: take it or not
    Take(u64, bool),
    /// cancel an active send or receive transfer
    Cancel(u64),
    Remove(String),
}

/// What the capsule hears from the friends thread.
#[derive(Debug)]
pub enum PEv {
    /// our name, and whether the person has ever chosen it
    Me(String, bool),
    Friends(Vec<(String, String)>),
    Code(String),
    Request(String, String),
    Poke(String, u8),
    /// a message from a friend: their id, name, the text
    Msg(String, String, String),
    /// our message reached them: their id
    Said(String),
    Offer(u64, String, String, u64),
    Prog(u64, String, f32, bool),
    Got(u64, String),
    Sent(u64, String),
    Info(String),
    Fail(String),
}

struct State {
    name: String,
    friends: Vec<Friend>,
    invites: Vec<(u64, Instant)>,
    /// we sent a code to these: their "welcome" or "no" may come in
    joining: HashMap<EndpointId, Instant>,
    /// they asked us; the person has not answered yet
    asking: HashMap<EndpointId, (String, Vec<SocketAddr>, Option<String>)>,
    /// files we offered: id → (friend, path, size)
    out: HashMap<u64, (EndpointId, PathBuf, u64)>,
    /// files offered to us: id → (friend, file name, size)
    inc: HashMap<u64, (EndpointId, String, u64, bool)>,
    conns: HashMap<EndpointId, Connection>,
}
type St = Arc<Mutex<State>>;

fn home_override() -> Option<PathBuf> { if cfg!(feature = "diag") { std::env::var("CAP_HOME").ok().filter(|s| !s.is_empty()).map(PathBuf::from) } else { None } }
fn dir() -> PathBuf { home_override().unwrap_or_else(|| PathBuf::from(std::env::var("APPDATA").unwrap_or(".".into())).join(crate::NAME)) }
/// Files from friends go straight into Downloads (they also show in the box).
fn inbox() -> PathBuf { home_override().map(|h| h.join("Inbox")).unwrap_or_else(crate::sys::downloads) }
fn rnd64() -> u64 { let mut b = [0u8; 8]; random(&mut b); u64::from_le_bytes(b) }
fn random(b: &mut [u8]) {
    use windows::Win32::Security::Cryptography::*;
    unsafe { let _ = BCryptGenRandom(None, b, BCRYPT_USE_SYSTEM_PREFERRED_RNG); }
}

/// The secret key, kept under Windows' own protection for this user (DPAPI).
fn identity() -> SecretKey {
    use windows::Win32::Security::Cryptography::*;
    let p = dir().join("identity.key");
    unsafe {
        if let Ok(b) = std::fs::read(&p) {
            let inb = CRYPT_INTEGER_BLOB { cbData: b.len() as u32, pbData: b.as_ptr() as *mut u8 };
            let mut out = CRYPT_INTEGER_BLOB::default();
            if CryptUnprotectData(&inb, None, None, None, None, 0, &mut out).is_ok() && out.cbData == 32 {
                let mut k = [0u8; 32]; k.copy_from_slice(std::slice::from_raw_parts(out.pbData, 32));
                let _ = windows::Win32::Foundation::LocalFree(Some(windows::Win32::Foundation::HLOCAL(out.pbData as _)));
                return SecretKey::from_bytes(&k);
            }
        }
        let mut k = [0u8; 32]; random(&mut k);
        let inb = CRYPT_INTEGER_BLOB { cbData: 32, pbData: k.as_mut_ptr() };
        let mut out = CRYPT_INTEGER_BLOB::default();
        if CryptProtectData(&inb, windows::core::w!("Capsule"), None, None, None, 0, &mut out).is_ok() {
            let _ = std::fs::create_dir_all(dir());
            let _ = std::fs::write(&p, std::slice::from_raw_parts(out.pbData, out.cbData as usize));
            let _ = windows::Win32::Foundation::LocalFree(Some(windows::Win32::Foundation::HLOCAL(out.pbData as _)));
        }
        SecretKey::from_bytes(&k)
    }
}

fn load() -> (String, Vec<Friend>) { let (a, b, _) = load3(); (a, b) }
fn load3() -> (String, Vec<Friend>, bool) {
    let v: Value = std::fs::read(dir().join("friends.json")).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or(Value::Null);
    let me = v["name"].as_str().map(str::to_string).unwrap_or_else(|| std::env::var("USERNAME").unwrap_or("Я".into()));
    let fr = v["friends"].as_array().map(|a| a.iter().filter_map(|f| Some(Friend {
        id: f["id"].as_str()?.to_string(), name: f["name"].as_str().unwrap_or("Друг").to_string(),
        addrs: f["addrs"].as_array().map(|x| x.iter().filter_map(|s| s.as_str()?.parse().ok()).collect()).unwrap_or_default(),
        relay: f["relay"].as_str().map(str::to_string),
    })).collect()).unwrap_or_default();
    (me, fr, v["name"].is_string())
}
fn save(s: &State) {
    let fr: Vec<Value> = s.friends.iter().map(|f| json!({"id": f.id, "name": f.name, "addrs": f.addrs.iter().map(|a| a.to_string()).collect::<Vec<_>>(), "relay": f.relay})).collect();
    let _ = std::fs::create_dir_all(dir());
    let _ = std::fs::write(dir().join("friends.json"), serde_json::to_vec_pretty(&json!({"name": s.name, "friends": fr})).unwrap_or_default());
}
/// Whether anyone is on file: then the network starts with Capsule.
pub fn any() -> bool { !load().1.is_empty() }

// ---------- invite codes: CAPSULE-…, base32 of id, nonce, relay and addresses ----------
const B32: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZ234567";
fn b32(b: &[u8]) -> String {
    let (mut o, mut acc, mut n) = (String::new(), 0u32, 0);
    for &x in b { acc = acc << 8 | x as u32; n += 8; while n >= 5 { n -= 5; o.push(B32[(acc >> n & 31) as usize] as char); } }
    if n > 0 { o.push(B32[(acc << (5 - n) & 31) as usize] as char); }
    o
}
fn unb32(s: &str) -> Option<Vec<u8>> {
    let (mut o, mut acc, mut n) = (vec![], 0u32, 0);
    for c in s.bytes() { let v = B32.iter().position(|&x| x == c)? as u32; acc = acc << 5 | v; n += 5; if n >= 8 { n -= 8; o.push((acc >> n) as u8); } }
    Some(o)
}
fn encode(id: &EndpointId, nonce: u64, relay: Option<String>, addrs: &[SocketAddr]) -> String {
    let mut b = vec![1u8]; b.extend_from_slice(id.as_bytes()); b.extend_from_slice(&nonce.to_le_bytes());
    let r = relay.unwrap_or_default(); b.push(r.len().min(200) as u8); b.extend_from_slice(&r.as_bytes()[..r.len().min(200)]);
    let a: Vec<&SocketAddr> = addrs.iter().take(6).collect();
    b.push(a.len() as u8);
    for x in a { match x { SocketAddr::V4(v) => { b.push(4); b.extend_from_slice(&v.ip().octets()); } SocketAddr::V6(v) => { b.push(6); b.extend_from_slice(&v.ip().octets()); } } b.extend_from_slice(&x.port().to_le_bytes()); }
    // a group every 6 letters, to read it out loud if need be
    let s = b32(&b);
    format!("CAPSULE-{}", s.as_bytes().chunks(6).map(|c| std::str::from_utf8(c).unwrap()).collect::<Vec<_>>().join("-"))
}
fn decode(code: &str) -> Option<(EndpointId, u64, Option<String>, Vec<SocketAddr>)> {
    let s: String = code.trim().to_uppercase().trim_start_matches("CAPSULE").chars().filter(|c| c.is_ascii_alphanumeric()).collect();
    let b = unb32(&s)?;
    if b.first() != Some(&1) || b.len() < 43 { return None }
    let id = EndpointId::from_bytes(b[1..33].try_into().ok()?).ok()?;
    let nonce = u64::from_le_bytes(b[33..41].try_into().ok()?);
    let rl = b[41] as usize; let relay = String::from_utf8(b.get(42..42 + rl)?.to_vec()).ok().filter(|s| !s.is_empty());
    let mut i = 42 + rl; let n = *b.get(i)? as usize; i += 1;
    let mut addrs = vec![];
    for _ in 0..n {
        let k = *b.get(i)?; i += 1;
        let ip: std::net::IpAddr = if k == 4 { let o: [u8; 4] = b.get(i..i + 4)?.try_into().ok()?; i += 4; o.into() } else { let o: [u8; 16] = b.get(i..i + 16)?.try_into().ok()?; i += 16; o.into() };
        let port = u16::from_le_bytes(b.get(i..i + 2)?.try_into().ok()?); i += 2;
        addrs.push(SocketAddr::new(ip, port));
    }
    Some((id, nonce, relay, addrs))
}

fn addr_of(id: EndpointId, addrs: &[SocketAddr], relay: &Option<String>) -> EndpointAddr {
    let mut a = EndpointAddr::new(id);
    for x in addrs { a = a.with_ip_addr(*x); }
    if let Some(u) = relay.as_ref().and_then(|r| r.parse().ok()) { a = a.with_addrs([TransportAddr::Relay(u)]); }
    a
}
/// Our own addresses to give out: the relay we use and the addresses found for us (this machine's, at the least).
fn my_addr(ep: &Endpoint) -> (Option<String>, Vec<SocketAddr>) {
    let a = ep.addr();
    let relay = a.relay_urls().next().map(|u| u.to_string());
    let mut ips: Vec<SocketAddr> = a.ip_addrs().copied().collect();
    if ips.is_empty() { for mut s in ep.bound_sockets() { if s.ip().is_unspecified() && s.is_ipv4() { s.set_ip([127, 0, 0, 1].into()); ips.push(s); } } }
    (relay, ips)
}

pub fn start(bus: Bus) -> std::sync::mpsc::Sender<Cmd> {
    let (tx, rx) = std::sync::mpsc::channel::<Cmd>();
    std::thread::spawn(move || {
        let _ = unsafe { windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_MULTITHREADED) };
        let (name, friends, set) = load3();
        bus.send(Ev::P2p(PEv::Me(name.clone(), set)));
        bus.send(Ev::P2p(PEv::Friends(friends.iter().map(|f| (f.id.clone(), f.name.clone())).collect())));
        // nothing happens on the network until friends are wanted
        let mut pending = vec![];
        loop {
            match rx.recv() { Ok(Cmd::Start) => break, Ok(Cmd::Rename(n)) => { let (_, f) = load(); save(&State { name: n.clone(), friends: f, invites: vec![], joining: Default::default(), asking: Default::default(), out: Default::default(), inc: Default::default(), conns: Default::default() }); bus.send(Ev::P2p(PEv::Me(n, true))); } Ok(c) => { pending.push(c); break } Err(_) => return }
        }
        let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().expect("runtime");
        rt.block_on(async move {
            let (name, friends) = load();
            let st: St = Arc::new(Mutex::new(State { name, friends, invites: vec![], joining: Default::default(), asking: Default::default(), out: Default::default(), inc: Default::default(), conns: Default::default() }));
            // Windows' own certificate store (antivirus HTTPS scanning installs its roots there) and the proxy
            // a VPN or bypass tool set for Windows: through it the relay is reachable where direct traffic is blocked
            let px = crate::sys::sysproxy();
            crate::sys::netlog(&format!("friends: start, proxy {px:?}"));
            let ep = match endpoint(Some(identity()), px.clone(), true).await {
                Ok(e) => e,
                Err(e) => {
                    crate::sys::netlog(&format!("friends: with Windows certificates: {e:#}"));
                    match endpoint(Some(identity()), px, false).await {
                        Ok(e) => e,
                        Err(e) => { crate::sys::netlog(&format!("friends: bind failed: {e:#}")); bus.send(Ev::P2p(PEv::Fail("Сеть для друзей не запустилась".into()))); return }
                    }
                }
            };
            { let ep = ep.clone(); tokio::spawn(async move { let r = ready(&ep, 20).await; crate::sys::netlog(&format!("friends: relay {:?}, me {}", r, ep.id())); }); }
            // incoming
            { let (ep, st, bus) = (ep.clone(), st.clone(), bus.clone()); tokio::spawn(async move {
                while let Some(inc) = ep.accept().await {
                    let (ep, st, bus) = (ep.clone(), st.clone(), bus.clone());
                    tokio::spawn(async move { if let Ok(c) = inc.await { serve(&ep, &st, &bus, c).await; } });
                }
            }); }
            // commands from the capsule (a blocking channel, looked at often)
            let (atx, mut arx) = tokio::sync::mpsc::unbounded_channel::<Cmd>();
            for c in pending { let _ = atx.send(c); }
            std::thread::spawn(move || { while let Ok(c) = rx.recv() { if atx.send(c).is_err() { break } } });
            while let Some(c) = arx.recv().await {
                let (ep, st, bus) = (ep.clone(), st.clone(), bus.clone());
                tokio::spawn(async move { command(&ep, &st, &bus, c).await; });
            }
        });
    });
    tx
}

fn friends_ev(st: &St, bus: &Bus) {
    let v = st.lock().unwrap().friends.iter().map(|f| (f.id.clone(), f.name.clone())).collect();
    bus.send(Ev::P2p(PEv::Friends(v)));
}
fn friend(st: &St, id: &EndpointId) -> Option<Friend> { st.lock().unwrap().friends.iter().find(|f| f.id == id.to_string()).cloned() }
fn name_of(st: &St, id: &EndpointId) -> String { friend(st, id).map(|f| f.name).unwrap_or_else(|| "Друг".into()) }

/// Our endpoint. `system`: trust Windows' certificate store (antivirus HTTPS scanning puts its roots there);
/// otherwise the built-in Mozilla list. `proxy`: the proxy a VPN or bypass tool set for Windows.
async fn endpoint(key: Option<SecretKey>, proxy: Option<String>, system: bool) -> Result<Endpoint, String> {
    let mut b = Endpoint::builder(presets::N0).alpns(vec![ALPN.to_vec()]);
    if let Some(k) = key { b = b.secret_key(k); }
    if system { b = b.ca_tls_config(iroh::tls::CaTlsConfig::system()); }
    if let Some(u) = proxy.and_then(|p| format!("http://{p}").parse().ok()) { b = b.proxy_url(u); }
    b.bind().await.map_err(|e| format!("{e:#}"))
}

/// Wait until we hold a connection to our relay (the meeting point that works through any router), up to `secs`.
/// Err carries the reason in plain words.
async fn ready(ep: &Endpoint, secs: u64) -> Result<(), String> {
    use iroh::Watcher;
    if offline_test() { return Ok(()) }
    let t = Instant::now();
    loop {
        let v = ep.home_relay_status().get();
        if v.iter().any(|r| r.is_connected()) { return Ok(()) }
        if t.elapsed() > Duration::from_secs(secs) {
            let e = v.iter().find_map(|r| r.last_error().map(|e| format!("{e:#}"))).unwrap_or_else(|| "нет ответа".into());
            crate::sys::netlog(&format!("friends: relay not reached: {e}"));
            return Err(e)
        }
        tokio::time::sleep(Duration::from_millis(250)).await;
    }
}
/// Two copies on one machine without internet (the self-check): no relay to wait for.
fn offline_test() -> bool { cfg!(feature = "diag") && std::env::var("CAP_NORELAY").is_ok() }
/// Messages are short: a line or two.
pub const MSG_TEXT: usize = 300;
const NO_RELAY: &str = "Нет связи с сервером друзей — включи VPN или разреши Capsule в антивирусе";

/// A connection to a friend: the one we have if it is alive, else a new one (15 s to find them).
async fn conn(ep: &Endpoint, st: &St, bus: &Bus, id: EndpointId, addr: Option<EndpointAddr>) -> Option<Connection> {
    if let Some(c) = st.lock().unwrap().conns.get(&id).cloned() { if c.close_reason().is_none() { return Some(c) } }
    let addr = addr.or_else(|| friend(st, &id).map(|f| addr_of(id, &f.addrs, &f.relay))).unwrap_or_else(|| EndpointAddr::new(id));
    let c = match tokio::time::timeout(Duration::from_secs(30), ep.connect(addr, ALPN)).await {
        Ok(Ok(c)) => c,
        Ok(Err(e)) => { crate::sys::netlog(&format!("friends: connect {}: {e:#}", id.fmt_short())); return None }
        Err(_) => { crate::sys::netlog(&format!("friends: connect {}: timed out", id.fmt_short())); return None }
    };
    st.lock().unwrap().conns.insert(id, c.clone());
    // the other side may speak first on this connection too
    { let (ep, st, bus, c) = (ep.clone(), st.clone(), bus.clone(), c.clone()); tokio::spawn(async move { serve(&ep, &st, &bus, c).await; }); }
    Some(c)
}
/// One message there and its answer back.
async fn ask(c: &Connection, m: Value) -> Option<Value> {
    let (mut s, mut r) = c.open_bi().await.ok()?;
    s.write_all(&serde_json::to_vec(&m).ok()?).await.ok()?; s.finish().ok()?;
    let b = tokio::time::timeout(Duration::from_secs(20), r.read_to_end(MSG_MAX)).await.ok()?.ok()?;
    serde_json::from_slice(&b).ok()
}
async fn tell(ep: &Endpoint, st: &St, bus: &Bus, id: EndpointId, m: Value) -> bool {
    let Some(c) = conn(ep, st, bus, id, None).await else { return false };
    ask(&c, m).await.map(|v| v["ok"].as_bool().unwrap_or(false)).unwrap_or(false)
}

async fn command(ep: &Endpoint, st: &St, bus: &Bus, c: Cmd) {
    let me = || st.lock().unwrap().name.clone();
    match c {
        Cmd::Start => {}
        Cmd::Rename(n) => {
            let ids: Vec<String> = { let mut s = st.lock().unwrap(); s.name = n.clone(); save(&s); s.friends.iter().map(|f| f.id.clone()).collect() };
            bus.send(Ev::P2p(PEv::Me(n.clone(), true)));
            for id in ids.iter().filter_map(|i| i.parse().ok()) { let _ = tell(ep, st, bus, id, json!({"t": "rename", "name": n})).await; }
        }
        Cmd::Invite => {
            // a code is only good if it names a relay we are really connected to
            if ready(ep, 12).await.is_err() { bus.send(Ev::P2p(PEv::Fail(NO_RELAY.into()))); return }
            let _ = tokio::time::timeout(Duration::from_secs(3), ep.online()).await;
            let nonce = rnd64();
            { let mut s = st.lock().unwrap(); s.invites.retain(|x| x.1.elapsed() < INVITE_LIFE); s.invites.push((nonce, Instant::now())); }
            let (relay, ips) = my_addr(ep);
            bus.send(Ev::P2p(PEv::Code(encode(&ep.id(), nonce, relay, &ips))));
        }
        Cmd::Join(code) => {
            let Some((id, nonce, relay, addrs)) = decode(&code) else { bus.send(Ev::P2p(PEv::Fail("Это не код приглашения".into()))); return };
            if id == ep.id() { bus.send(Ev::P2p(PEv::Fail("Это твой собственный код".into()))); return }
            if friend(st, &id).is_some() { bus.send(Ev::P2p(PEv::Info("Вы уже друзья".into()))); return }
            st.lock().unwrap().joining.insert(id, Instant::now());
            if ready(ep, 12).await.is_err() { bus.send(Ev::P2p(PEv::Fail(NO_RELAY.into()))); return }
            if relay.is_none() && !offline_test() { bus.send(Ev::P2p(PEv::Fail("В этом коде нет сервера связи — пусть друг обновит Capsule и создаст новый код".into()))); return }
            let Some(c) = conn(ep, st, bus, id, Some(addr_of(id, &addrs, &relay))).await else { bus.send(Ev::P2p(PEv::Fail("Не получилось связаться — у друга открыт Capsule?".into()))); return };
            let (my_relay, my_ips) = my_addr(ep);
            let r = ask(&c, json!({"t": "join", "nonce": nonce, "name": me(), "addrs": my_ips.iter().map(|a| a.to_string()).collect::<Vec<_>>(), "relay": my_relay})).await;
            // remember how we found them, for when the welcome comes
            st.lock().unwrap().asking.insert(id, (String::new(), addrs, relay));
            match r.as_ref().and_then(|v| v["ok"].as_bool()) {
                Some(true) => bus.send(Ev::P2p(PEv::Info("Запрос отправлен — ждём ответа друга".into()))),
                _ => bus.send(Ev::P2p(PEv::Fail("Код устарел или уже использован".into()))),
            }
        }
        Cmd::Answer(ids, yes) => {
            let Ok(id) = ids.parse::<EndpointId>() else { return };
            let Some((name, addrs, relay)) = st.lock().unwrap().asking.remove(&id) else { return };
            if yes {
                { let mut s = st.lock().unwrap(); s.friends.retain(|f| f.id != ids); s.friends.push(Friend { id: ids.clone(), name: name.clone(), addrs, relay }); save(&s); }
                friends_ev(st, bus);
                let (my_relay, my_ips) = my_addr(ep);
                if !tell(ep, st, bus, id, json!({"t": "welcome", "name": me(), "addrs": my_ips.iter().map(|a| a.to_string()).collect::<Vec<_>>(), "relay": my_relay})).await {
                    bus.send(Ev::P2p(PEv::Info(format!("{name} в друзьях — узнает, когда будет в сети"))));
                }
            } else { let _ = tell(ep, st, bus, id, json!({"t": "no"})).await; }
        }
        Cmd::Say(ids, text) => {
            let Ok(id) = ids.parse::<EndpointId>() else { return };
            let text: String = text.chars().take(MSG_TEXT).collect();
            if tell(ep, st, bus, id, json!({"t": "msg", "text": text})).await { bus.send(Ev::P2p(PEv::Said(ids))); }
            else if ready(ep, 0).await.is_err() { bus.send(Ev::P2p(PEv::Fail(NO_RELAY.into()))); }
            else { bus.send(Ev::P2p(PEv::Fail(format!("{} не в сети — сообщение не ушло", name_of(st, &id))))); }
        }
        Cmd::Poke(ids, k) => {
            let Ok(id) = ids.parse::<EndpointId>() else { return };
            if tell(ep, st, bus, id, json!({"t": "poke", "k": k})).await { bus.send(Ev::P2p(PEv::Info(format!("Доставлено · {}", name_of(st, &id))))); }
            else if ready(ep, 0).await.is_err() { bus.send(Ev::P2p(PEv::Fail(NO_RELAY.into()))); }
            else { bus.send(Ev::P2p(PEv::Fail(format!("{} не в сети", name_of(st, &id))))); }
        }
        Cmd::Send(ids, files) => {
            let Ok(id) = ids.parse::<EndpointId>() else { return };
            for p in files {
                let path = PathBuf::from(&p);
                let Ok(m) = std::fs::metadata(&path) else { continue };
                if !m.is_file() { bus.send(Ev::P2p(PEv::Fail("Папки пока не отправляются — только файлы".into()))); continue }
                let fid = rnd64(); let size = m.len();
                let fname = path.file_name().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
                st.lock().unwrap().out.insert(fid, (id, path, size));
                bus.send(Ev::P2p(PEv::Prog(fid, format!("Ждём ответа · {fname}"), 0., false)));
                if !tell(ep, st, bus, id, json!({"t": "offer", "id": fid, "file": fname, "size": size})).await {
                    st.lock().unwrap().out.remove(&fid);
                    bus.send(Ev::P2p(PEv::Sent(fid, String::new())));
                    bus.send(Ev::P2p(PEv::Fail(format!("{} не в сети", name_of(st, &id)))));
                }
            }
        }
        Cmd::Take(fid, yes) => {
            let Some((id, _, _, _)) = st.lock().unwrap().inc.get(&fid).cloned() else { return };
            if yes { if let Some(x) = st.lock().unwrap().inc.get_mut(&fid) { x.3 = true; } } else { st.lock().unwrap().inc.remove(&fid); }
            let _ = tell(ep, st, bus, id, json!({"t": "answer", "id": fid, "yes": yes})).await;
        }
        Cmd::Cancel(fid) => {
            cancelled().lock().unwrap().insert(fid);
            st.lock().unwrap().out.remove(&fid);
            st.lock().unwrap().inc.remove(&fid);
        }
        Cmd::Remove(ids) => {
            let Ok(id) = ids.parse::<EndpointId>() else { return };
            let _ = tell(ep, st, bus, id, json!({"t": "bye"})).await;
            { let mut s = st.lock().unwrap(); s.friends.retain(|f| f.id != ids); s.conns.remove(&id); save(&s); }
            friends_ev(st, bus);
        }
    }
}

/// Someone reached us. Only friends are heard — and, with a fresh code, someone asking to be one.
async fn serve(ep: &Endpoint, st: &St, bus: &Bus, c: Connection) {
    let who = c.remote_id();
    loop {
        tokio::select! {
            b = c.accept_bi() => {
                let Ok((mut s, mut r)) = b else { break };
                let Ok(Ok(raw)) = tokio::time::timeout(Duration::from_secs(20), r.read_to_end(MSG_MAX)).await else { break };
                let m: Value = serde_json::from_slice(&raw).unwrap_or(Value::Null);
                let ok = message(ep, st, bus, &c, who, &m).await;
                if ok.is_none() { c.close(1u32.into(), b"not a friend"); return }
                let _ = s.write_all(&serde_json::to_vec(&json!({"ok": ok.unwrap()})).unwrap()).await; let _ = s.finish();
            }
            u = c.accept_uni() => {
                let Ok(r) = u else { break };
                if friend(st, &who).is_none() { c.close(1u32.into(), b"not a friend"); return }
                receive(st, bus, who, r).await;
            }
        }
    }
}

/// One message; None means "not allowed at all".
async fn message(ep: &Endpoint, st: &St, bus: &Bus, c: &Connection, who: EndpointId, m: &Value) -> Option<bool> {
    let t = m["t"].as_str().unwrap_or("");
    let addrs = |m: &Value| -> Vec<SocketAddr> { m["addrs"].as_array().map(|a| a.iter().filter_map(|s| s.as_str()?.parse().ok()).take(8).collect()).unwrap_or_default() };
    let clean = |s: &str| -> String { s.chars().filter(|c| !c.is_control()).take(40).collect::<String>().trim().to_string() };
    let is_friend = friend(st, &who).is_some();
    match t {
        "join" => {
            let nonce = m["nonce"].as_u64()?;
            let fresh = { let mut s = st.lock().unwrap(); s.invites.retain(|x| x.1.elapsed() < INVITE_LIFE); let k = s.invites.iter().position(|x| x.0 == nonce); if let Some(k) = k { s.invites.remove(k); } k.is_some() };
            if !fresh { return Some(false) }
            let name = { let n = clean(m["name"].as_str().unwrap_or("")); if n.is_empty() { "Друг".to_string() } else { n } };
            st.lock().unwrap().asking.insert(who, (name.clone(), addrs(m), m["relay"].as_str().map(str::to_string)));
            st.lock().unwrap().conns.insert(who, c.clone());
            bus.send(Ev::P2p(PEv::Request(who.to_string(), name)));
            Some(true)
        }
        "welcome" | "no" => {
            if st.lock().unwrap().joining.remove(&who).is_none() { return None }
            let (_, my_addrs, my_relay) = st.lock().unwrap().asking.remove(&who).unwrap_or_default();
            if t == "no" { bus.send(Ev::P2p(PEv::Info("Приглашение отклонили".into()))); return Some(true) }
            let name = { let n = clean(m["name"].as_str().unwrap_or("")); if n.is_empty() { "Друг".to_string() } else { n } };
            let mut a = addrs(m); if a.is_empty() { a = my_addrs; }
            let relay = m["relay"].as_str().map(str::to_string).or(my_relay);
            { let mut s = st.lock().unwrap(); let ids = who.to_string(); s.friends.retain(|f| f.id != ids); s.friends.push(Friend { id: ids, name: name.clone(), addrs: a, relay }); save(&s); s.conns.insert(who, c.clone()); }
            friends_ev(st, bus);
            bus.send(Ev::P2p(PEv::Info(format!("{name} теперь в друзьях"))));
            Some(true)
        }
        _ if !is_friend => None,
        "msg" => {
            let text: String = m["text"].as_str().unwrap_or("").chars().map(|c| if c.is_control() { ' ' } else { c }).take(MSG_TEXT).collect();
            let text = text.trim().to_string(); if text.is_empty() { return Some(false) }
            bus.send(Ev::P2p(PEv::Msg(who.to_string(), name_of(st, &who), text))); Some(true)
        }
        "poke" => { bus.send(Ev::P2p(PEv::Poke(name_of(st, &who), m["k"].as_u64().unwrap_or(0).min(3) as u8))); Some(true) }
        "rename" => {
            let n = clean(m["name"].as_str().unwrap_or(""));
            if !n.is_empty() { let mut s = st.lock().unwrap(); let ids = who.to_string(); if let Some(f) = s.friends.iter_mut().find(|f| f.id == ids) { f.name = n; } save(&s); }
            friends_ev(st, bus); Some(true)
        }
        "bye" => { { let mut s = st.lock().unwrap(); let ids = who.to_string(); s.friends.retain(|f| f.id != ids); save(&s); } friends_ev(st, bus); Some(true) }
        "offer" => {
            let fid = m["id"].as_u64()?; let size = m["size"].as_u64()?;
            // only the file's own name, never a path
            let file: String = m["file"].as_str().unwrap_or("файл").rsplit(['/', '\\']).next().unwrap_or("файл").chars().filter(|c| !c.is_control() && !"<>:\"|?*".contains(*c)).take(120).collect();
            let file = if file.trim_matches('.').is_empty() { "файл".to_string() } else { file };
            st.lock().unwrap().inc.insert(fid, (who, file.clone(), size, false));
            bus.send(Ev::P2p(PEv::Offer(fid, name_of(st, &who), file, size)));
            Some(true)
        }
        "answer" => {
            let fid = m["id"].as_u64()?;
            let Some((to, path, size)) = st.lock().unwrap().out.remove(&fid) else { return Some(false) };
            if to != who { return Some(false) }
            let fname = path.file_name().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
            if !m["yes"].as_bool().unwrap_or(false) {
                bus.send(Ev::P2p(PEv::Sent(fid, String::new())));
                bus.send(Ev::P2p(PEv::Info(format!("{} не принимает {fname}", name_of(st, &who)))));
                return Some(true)
            }
            let (c, bus, st) = (c.clone(), bus.clone(), st.clone());
            let _ = ep;
            tokio::spawn(async move { send_file(&st, &bus, &c, who, fid, path, size, fname).await; });
            Some(true)
        }
        _ => Some(false),
    }
}

fn cancelled() -> &'static Mutex<std::collections::HashSet<u64>> {
    static C: std::sync::OnceLock<Mutex<std::collections::HashSet<u64>>> = std::sync::OnceLock::new();
    C.get_or_init(|| Mutex::new(Default::default()))
}
fn is_cancelled(fid: u64) -> bool { cancelled().lock().unwrap().contains(&fid) }
fn take_cancelled(fid: u64) -> bool { cancelled().lock().unwrap().remove(&fid) }

async fn send_file(st: &St, bus: &Bus, c: &Connection, who: EndpointId, fid: u64, path: PathBuf, size: u64, fname: String) {
    use tokio::io::AsyncReadExt;
    let r = async {
        let mut s = c.open_uni().await.ok()?;
        s.write_all(&fid.to_le_bytes()).await.ok()?;
        let mut f = tokio::fs::File::open(&path).await.ok()?;
        let mut buf = vec![0u8; 64 * 1024]; let (mut done, mut last) = (0u64, Instant::now());
        loop {
            if is_cancelled(fid) { return None }
            let n = f.read(&mut buf).await.ok()?;
            if n == 0 { break }
            s.write_all(&buf[..n]).await.ok()?; done += n as u64;
            if last.elapsed() > Duration::from_millis(120) { last = Instant::now(); bus.send(Ev::P2p(PEv::Prog(fid, fname.clone(), done as f32 / size.max(1) as f32, false))); }
        }
        s.finish().ok()?; let _ = s.stopped().await;
        Some(())
    }.await;
    let was_cancel = take_cancelled(fid);
    bus.send(Ev::P2p(PEv::Sent(fid, if r.is_some() { fname.clone() } else { String::new() })));
    if r.is_some() { bus.send(Ev::P2p(PEv::Info(format!("Доставлено · {fname} → {}", name_of(st, &who))))); }
    else if was_cancel { bus.send(Ev::P2p(PEv::Info(format!("Передача отменена · {fname}")))); }
    else { bus.send(Ev::P2p(PEv::Fail(format!("Не получилось отправить {fname}")))); }
}

async fn receive(st: &St, bus: &Bus, who: EndpointId, mut r: iroh::endpoint::RecvStream) {
    let mut idb = [0u8; 8];
    if r.read_exact(&mut idb).await.is_err() { return }
    let fid = u64::from_le_bytes(idb);
    // only a file we said yes to, from the one who offered it
    let Some((from, name, size, yes)) = st.lock().unwrap().inc.remove(&fid) else { return };
    if from != who || !yes { return }
    let d = inbox(); let _ = std::fs::create_dir_all(&d);
    let part = d.join(format!("{name}.{fid:08x}.part"));
    let ok = async {
        let mut f = tokio::fs::File::create(&part).await.ok()?;
        let (mut done, mut last) = (0u64, Instant::now());
        while let Some(ch) = r.read_chunk(256 * 1024).await.ok()? {
            if is_cancelled(fid) { return None }
            done += ch.len() as u64;
            if done > size { return None }
            f.write_all(&ch).await.ok()?;
            if last.elapsed() > Duration::from_millis(120) { last = Instant::now(); bus.send(Ev::P2p(PEv::Prog(fid, name.clone(), done as f32 / size.max(1) as f32, true))); }
        }
        f.flush().await.ok()?;
        (done == size).then_some(())
    }.await;
    let was_cancel = take_cancelled(fid);
    if ok.is_none() {
        let _ = std::fs::remove_file(&part);
        bus.send(Ev::P2p(PEv::Got(fid, String::new())));
        if was_cancel { bus.send(Ev::P2p(PEv::Info(format!("Передача отменена · {name}")))); }
        else { bus.send(Ev::P2p(PEv::Fail(format!("{name} не дошёл до конца")))); }
        return;
    }
    let to = free(&d, &name);
    let _ = std::fs::rename(&part, &to);
    bus.send(Ev::P2p(PEv::Got(fid, to.to_string_lossy().into_owned())));
}
fn free(d: &Path, name: &str) -> PathBuf {
    let p = d.join(name); if !p.exists() { return p }
    let (stem, ext) = name.rsplit_once('.').map(|(a, b)| (a.to_string(), format!(".{b}"))).unwrap_or((name.to_string(), String::new()));
    (2..).map(|k| d.join(format!("{stem} ({k}){ext}"))).find(|p| !p.exists()).unwrap()
}

/// Test hook (diag builds): two copies talk on one machine, by a script. Each writes what it hears to bot.log in CAP_HOME.
#[cfg(feature = "diag")]
/// Self-check of the network path: which proxy Windows gives, the weather through it, and our relay.
#[cfg(feature = "diag")]
pub fn nettest() {
    println!("proxy: {:?}", crate::sys::sysproxy());
    let w = crate::sys::weather("Paris");
    println!("weather: {:?} / why: {}", w.map(|w| (w.ok, w.temp, w.err)), crate::sys::why());
    let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
    rt.block_on(async {
        let px = crate::sys::sysproxy();
        let ep = match endpoint(None, px.clone(), true).await { Ok(e) => Ok(e), Err(e) => { println!("system certs: {e:#}"); endpoint(None, px, false).await } };
        match ep {
            Ok(ep) => println!("relay: {:?}", ready(&ep, 15).await),
            Err(e) => println!("bind: {e:#}"),
        }
    });
}

pub fn bot(role: &str) {
    use std::io::Write;
    let home = home_override().expect("CAP_HOME");
    let _ = std::fs::create_dir_all(&home);
    let logf = home.join("bot.log");
    let log = move |s: &str| { if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(&logf) { let _ = writeln!(f, "{s}"); } };
    let (tx, rx) = std::sync::mpsc::channel();
    let bus = Bus { tx, hwnd: 0 };
    let p = start(bus);
    let wait = |rx: &std::sync::mpsc::Receiver<Ev>, log: &dyn Fn(&str), what: &str, secs: u64| -> Option<PEv> {
        let t = Instant::now();
        while t.elapsed() < Duration::from_secs(secs) {
            if let Ok(Ev::P2p(e)) = rx.recv_timeout(Duration::from_millis(200)) {
                log(&format!("ev {e:?}"));
                if format!("{e:?}").starts_with(what) { return Some(e) }
            }
        }
        log(&format!("timeout waiting for {what}")); None
    };
    let shared = home.parent().unwrap().join("code.txt");
    let _ = p.send(Cmd::Rename(if role == "host" { "Алиса".into() } else { "Боб".into() }));
    let _ = p.send(Cmd::Start);
    if role == "host" {
        let _ = std::fs::remove_file(&shared);
        let _ = p.send(Cmd::Invite);
        if let Some(PEv::Code(c)) = wait(&rx, &log, "Code", 20) { let _ = std::fs::write(&shared, c); }
        if let Some(PEv::Request(id, _)) = wait(&rx, &log, "Request", 60) { let _ = p.send(Cmd::Answer(id, true)); }
        wait(&rx, &log, "Poke", 60);
        if let Some(PEv::Msg(id, _, _)) = wait(&rx, &log, "Msg", 60) { let _ = p.send(Cmd::Say(id, "Привет, Боб! Всё дошло 👍".into())); }
        if let Some(PEv::Offer(fid, ..)) = wait(&rx, &log, "Offer", 60) { let _ = p.send(Cmd::Take(fid, true)); }
        wait(&rx, &log, "Got", 60);
    } else {
        let t = Instant::now();
        let code = loop { if let Ok(c) = std::fs::read_to_string(&shared) { break c } if t.elapsed() > Duration::from_secs(40) { log("no code"); return } std::thread::sleep(Duration::from_millis(300)); };
        let _ = p.send(Cmd::Join(code));
        let id = loop { match wait(&rx, &log, "Friends", 60) { Some(PEv::Friends(f)) if !f.is_empty() => break f[0].0.clone(), Some(_) => continue, None => return } };
        let _ = p.send(Cmd::Poke(id.clone(), 1));
        let _ = p.send(Cmd::Say(id.clone(), "Привет, Алиса! Это сообщение".into()));
        wait(&rx, &log, "Said", 60);
        wait(&rx, &log, "Msg", 60);
        let f = home.join("hello.txt"); let _ = std::fs::write(&f, "Привет от Боба!\n".repeat(20000));
        let _ = p.send(Cmd::Send(id, vec![f.to_string_lossy().into_owned()]));
        wait(&rx, &log, "Sent", 60);
        std::thread::sleep(Duration::from_secs(1));
    }
    log("done");
}

#[cfg(test)]
mod t {
    #[test] fn b32_roundtrip() { let v: Vec<u8> = (0..77).collect(); assert_eq!(super::unb32(&super::b32(&v)).unwrap(), v); }
}
