// Nearby: files and text with phones, Macs and PCs on the same Wi-Fi, by the LocalSend protocol (v2).
// Anything running LocalSend (free, Android / iOS / macOS / Windows / Linux) sees this PC, and this PC sees it.
//
// - Finding each other: a small JSON "I'm here" on UDP multicast 224.0.0.167:53317; whoever hears it answers by
//   POST /api/localsend/v2/register over HTTPS.
// - Sending: POST /prepare-upload (who and what), the receiver answers with a token per file it takes,
//   then POST /upload with the bytes of each file. A single text file with a `preview` is a message: no upload.
// - Each device has a self-signed certificate; its SHA-256 (upper-case hex) is the device's fingerprint.
//   A device can't fake another's fingerprint: new LocalSend shows its certificate when sending (mutual TLS),
//   and for older ones Capsule connects back to the sender and looks at the certificate it shows there.
// - Devices marked as mine send without questions; the rest ask once.
use crate::bus::*;
use bytes::Bytes;
use http_body_util::{combinators::BoxBody, BodyExt, Full, Limited};
use hyper::body::{Frame, Incoming, SizeHint};
use hyper::{Method, Request, Response, StatusCode};
use hyper_util::rt::TokioIo;
use rustls::pki_types::{CertificateDer, PrivateKeyDer, PrivatePkcs8KeyDer, ServerName, UnixTime};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::path::{Path, PathBuf};
use std::pin::Pin;
use std::sync::{Arc, Mutex};
use std::task::{Context, Poll};
use std::time::{Duration, Instant};
use tokio::io::{AsyncRead, AsyncWrite, AsyncWriteExt};

const GROUP: Ipv4Addr = Ipv4Addr::new(224, 0, 0, 167);
const PORT: u16 = 53317;
const VERSION: &str = "2.1";
/// A device not heard from for this long is shown as away.
const AWAY: Duration = Duration::from_secs(300);

pub enum Cmd {
    /// the name others see
    Alias(String),
    /// mark a device (by fingerprint) as mine or not
    Mine(String, bool),
    /// say "I'm here" again
    Scan,
    Send(String, Vec<String>),
    Text(String, String),
    /// a question we asked: yes or no
    Answer(String, bool),
    /// something was copied here: share it with my Capsules (shared clipboard)
    Clip(String),
}

#[derive(Debug, Clone)]
pub struct Dev { pub key: String, pub alias: String, pub model: String, pub phone: bool, pub ok: bool, pub mine: bool, pub online: bool, pub capsule: bool }

#[derive(Debug)]
pub enum LEv {
    Devs(Vec<Dev>),
    /// question id, who, what (ready to show)
    Ask(String, String, String),
    /// text from one of my devices: who, the text
    Text(String, String),
    /// the shared clipboard: copied on one of my devices, to put in the clipboard here quietly
    Clip(String),
    Prog(u64, String, f32, bool),
    Got(u64, String),
    Sent(u64, String),
    Info(String),
    Fail(String),
}

struct Peer { alias: String, model: String, phone: bool, ip: IpAddr, port: u16, https: bool, ok: bool, seen: Instant, capsule: bool }
struct Sess { ip: IpAddr, who: String, files: HashMap<String, (String, String, u64, Option<String>, u64)> }
struct State {
    alias: String, fp: String, port: u16,
    mine: HashMap<String, String>,
    peers: HashMap<String, Peer>,
    sess: HashMap<String, Sess>,
    asks: HashMap<String, tokio::sync::oneshot::Sender<bool>>,
    /// the last shared-clipboard text, sent or received: never sent back
    last_clip: String,
}
type St = Arc<Mutex<State>>;
struct Ctx { st: St, bus: Bus, cert: CertificateDer<'static>, key: Vec<u8> }
type C = Arc<Ctx>;

fn rnd() -> u64 { let mut b = [0u8; 8]; let _ = getrandom::getrandom(&mut b); u64::from_le_bytes(b) }
fn hexid() -> String { format!("{:016x}{:016x}", rnd(), rnd()) }
fn fp_of(der: &[u8]) -> String { use sha2::Digest; sha2::Sha256::digest(der).iter().map(|b| format!("{b:02X}")).collect() }
/// Two copies on one machine (the self-check) each keep their own files.
fn home_override() -> Option<PathBuf> { if cfg!(feature = "diag") { std::env::var("CAP_HOME").ok().filter(|s| !s.is_empty()).map(PathBuf::from) } else { None } }
/// Where received files go: Capsule's box on Windows (they land in the container), Downloads elsewhere.
fn inbox() -> PathBuf {
    if let Some(h) = home_override() { return h.join("Inbox") }
    if cfg!(windows) { PathBuf::from(std::env::var("LOCALAPPDATA").unwrap_or(".".into())).join(crate::NAME).join("Inbox") }
    else { PathBuf::from(std::env::var("HOME").unwrap_or(".".into())).join("Downloads") }
}
/// Where the certificate is kept.
fn conf_dir() -> PathBuf {
    if let Some(h) = home_override() { return h }
    if cfg!(windows) { PathBuf::from(std::env::var("APPDATA").unwrap_or(".".into())).join(crate::NAME) }
    else if cfg!(target_os = "macos") { PathBuf::from(std::env::var("HOME").unwrap_or(".".into())).join("Library/Application Support").join(crate::NAME) }
    else { PathBuf::from(std::env::var("HOME").unwrap_or(".".into())).join(".config/capsule") }
}

// ---------- this computer's certificate: Windows keeps it under DPAPI, elsewhere a file only we can read ----------
fn identity() -> (CertificateDer<'static>, Vec<u8>) {
    let p = conf_dir().join("nearby.key");
    let split = |b: &[u8]| -> Option<(Vec<u8>, Vec<u8>)> { let n = u32::from_le_bytes(b.get(..4)?.try_into().ok()?) as usize; Some((b.get(4..4 + n)?.to_vec(), b.get(4 + n..)?.to_vec())) };
    if let Some((c, k)) = std::fs::read(&p).ok().and_then(|b| unseal(&b)).and_then(|v| split(&v)) { return (CertificateDer::from(c), k) }
    let kp = rcgen::KeyPair::generate().expect("key");
    let mut params = rcgen::CertificateParams::new(Vec::<String>::new()).expect("params");
    params.distinguished_name = rcgen::DistinguishedName::new();
    params.distinguished_name.push(rcgen::DnType::CommonName, "Capsule");
    let cert = params.self_signed(&kp).expect("cert");
    let (c, k) = (cert.der().to_vec(), kp.serialize_der());
    let mut blob = (c.len() as u32).to_le_bytes().to_vec(); blob.extend_from_slice(&c); blob.extend_from_slice(&k);
    if let Some(b) = seal(&blob) { let _ = std::fs::create_dir_all(p.parent().unwrap()); write_private(&p, &b); }
    (CertificateDer::from(c), k)
}
#[cfg(windows)]
fn seal(v: &[u8]) -> Option<Vec<u8>> {
    use windows::Win32::Security::Cryptography::*;
    unsafe {
        let mut v = v.to_vec();
        let inb = CRYPT_INTEGER_BLOB { cbData: v.len() as u32, pbData: v.as_mut_ptr() };
        let mut out = CRYPT_INTEGER_BLOB::default();
        CryptProtectData(&inb, windows::core::w!("Capsule nearby"), None, None, None, 0, &mut out).ok()?;
        let r = std::slice::from_raw_parts(out.pbData, out.cbData as usize).to_vec();
        let _ = windows::Win32::Foundation::LocalFree(Some(windows::Win32::Foundation::HLOCAL(out.pbData as _)));
        Some(r)
    }
}
#[cfg(windows)]
fn unseal(b: &[u8]) -> Option<Vec<u8>> {
    use windows::Win32::Security::Cryptography::*;
    unsafe {
        let inb = CRYPT_INTEGER_BLOB { cbData: b.len() as u32, pbData: b.as_ptr() as *mut u8 };
        let mut out = CRYPT_INTEGER_BLOB::default();
        CryptUnprotectData(&inb, None, None, None, None, 0, &mut out).ok()?;
        let r = std::slice::from_raw_parts(out.pbData, out.cbData as usize).to_vec();
        let _ = windows::Win32::Foundation::LocalFree(Some(windows::Win32::Foundation::HLOCAL(out.pbData as _)));
        Some(r)
    }
}
#[cfg(not(windows))] fn seal(v: &[u8]) -> Option<Vec<u8>> { Some(v.to_vec()) }
#[cfg(not(windows))] fn unseal(b: &[u8]) -> Option<Vec<u8>> { Some(b.to_vec()) }
fn write_private(p: &Path, b: &[u8]) {
    #[cfg(unix)] { use std::os::unix::fs::OpenOptionsExt; if let Ok(mut f) = std::fs::OpenOptions::new().write(true).create(true).truncate(true).mode(0o600).open(p) { use std::io::Write; let _ = f.write_all(b); } }
    #[cfg(not(unix))] { let _ = std::fs::write(p, b); }
}

// ---------- TLS: any self-signed certificate is fine, its fingerprint is what counts ----------
#[derive(Debug)]
struct AnyCert(Arc<rustls::crypto::CryptoProvider>);
impl rustls::client::danger::ServerCertVerifier for AnyCert {
    fn verify_server_cert(&self, _: &CertificateDer<'_>, _: &[CertificateDer<'_>], _: &ServerName<'_>, _: &[u8], _: UnixTime) -> Result<rustls::client::danger::ServerCertVerified, rustls::Error> { Ok(rustls::client::danger::ServerCertVerified::assertion()) }
    fn verify_tls12_signature(&self, m: &[u8], c: &CertificateDer<'_>, d: &rustls::DigitallySignedStruct) -> Result<rustls::client::danger::HandshakeSignatureValid, rustls::Error> { rustls::crypto::verify_tls12_signature(m, c, d, &self.0.signature_verification_algorithms) }
    fn verify_tls13_signature(&self, m: &[u8], c: &CertificateDer<'_>, d: &rustls::DigitallySignedStruct) -> Result<rustls::client::danger::HandshakeSignatureValid, rustls::Error> { rustls::crypto::verify_tls13_signature(m, c, d, &self.0.signature_verification_algorithms) }
    fn supported_verify_schemes(&self) -> Vec<rustls::SignatureScheme> { self.0.signature_verification_algorithms.supported_schemes() }
}
impl rustls::server::danger::ClientCertVerifier for AnyCert {
    fn offer_client_auth(&self) -> bool { true }
    fn client_auth_mandatory(&self) -> bool { false }
    fn root_hint_subjects(&self) -> &[rustls::DistinguishedName] { &[] }
    fn verify_client_cert(&self, _: &CertificateDer<'_>, _: &[CertificateDer<'_>], _: UnixTime) -> Result<rustls::server::danger::ClientCertVerified, rustls::Error> { Ok(rustls::server::danger::ClientCertVerified::assertion()) }
    fn verify_tls12_signature(&self, m: &[u8], c: &CertificateDer<'_>, d: &rustls::DigitallySignedStruct) -> Result<rustls::client::danger::HandshakeSignatureValid, rustls::Error> { rustls::crypto::verify_tls12_signature(m, c, d, &self.0.signature_verification_algorithms) }
    fn verify_tls13_signature(&self, m: &[u8], c: &CertificateDer<'_>, d: &rustls::DigitallySignedStruct) -> Result<rustls::client::danger::HandshakeSignatureValid, rustls::Error> { rustls::crypto::verify_tls13_signature(m, c, d, &self.0.signature_verification_algorithms) }
    fn supported_verify_schemes(&self) -> Vec<rustls::SignatureScheme> { self.0.signature_verification_algorithms.supported_schemes() }
}
fn provider() -> Arc<rustls::crypto::CryptoProvider> { Arc::new(rustls::crypto::ring::default_provider()) }
fn key_der(k: &[u8]) -> PrivateKeyDer<'static> { PrivateKeyDer::Pkcs8(PrivatePkcs8KeyDer::from(k.to_vec())) }

// ---------- the start ----------
pub fn start(bus: Bus, alias: String, mine: Vec<(String, String)>) -> std::sync::mpsc::Sender<Cmd> {
    let (tx, rx) = std::sync::mpsc::channel::<Cmd>();
    std::thread::spawn(move || {
        let rt = match tokio::runtime::Builder::new_multi_thread().worker_threads(2).enable_all().build() { Ok(r) => r, Err(e) => { eprintln!("lan: runtime {e}"); return } };
        rt.block_on(async move {
            let (cert, key) = identity();
            let fp = fp_of(&cert);
            let st: St = Arc::new(Mutex::new(State { alias, fp, port: PORT, mine: mine.into_iter().collect(), peers: HashMap::new(), sess: HashMap::new(), asks: HashMap::new(), last_clip: String::new() }));
            let c: C = Arc::new(Ctx { st, bus, cert, key });
            // HTTPS server: the usual port, or the next free one if LocalSend itself runs on this PC
            let mut listener = None;
            for p in PORT..PORT + 12 { if let Ok(l) = tokio::net::TcpListener::bind(("0.0.0.0", p)).await { c.st.lock().unwrap().port = p; listener = Some(l); break } }
            let Some(listener) = listener else { c.bus.send(Ev::Lan(LEv::Fail("Обмен по Wi-Fi не запустился: порт занят".into()))); return };
            { let (port, fp) = { let s = c.st.lock().unwrap(); (s.port, s.fp.clone()) }; crate::sys::netlog(&format!("nearby: https on {port}, me {fp}, networks {:?}", ipv4s())); }
            { let c = c.clone(); tokio::spawn(async move { serve(c, listener).await }); }
            // multicast
            let udp = match multicast() { Ok(u) => Arc::new(u), Err(e) => { crate::sys::netlog(&format!("nearby: multicast: {e}")); c.bus.send(Ev::Lan(LEv::Fail("Обмен по Wi-Fi: не слышно сеть".into()))); return } };
            { let (c, u) = (c.clone(), udp.clone()); tokio::spawn(async move { listen(c, u).await }); }
            // "I'm here" now and every minute; the list refreshes on its own
            { let (c, u) = (c.clone(), udp.clone()); tokio::spawn(async move { loop { announce(&c, &u, true).await; tokio::time::sleep(Duration::from_secs(60)).await; } }); }
            { let c = c.clone(); tokio::spawn(async move { loop { devs(&c); tokio::time::sleep(Duration::from_secs(20)).await; } }); }
            devs(&c);
            let (atx, mut arx) = tokio::sync::mpsc::unbounded_channel::<Cmd>();
            std::thread::spawn(move || { while let Ok(m) = rx.recv() { if atx.send(m).is_err() { break } } });
            while let Some(m) = arx.recv().await {
                let (c, u) = (c.clone(), udp.clone());
                tokio::spawn(async move { command(&c, &u, m).await });
            }
        });
    });
    tx
}

async fn command(c: &C, udp: &tokio::net::UdpSocket, m: Cmd) {
    match m {
        Cmd::Alias(a) => { c.st.lock().unwrap().alias = a; announce(c, udp, true).await; }
        Cmd::Mine(k, on) => {
            { let mut s = c.st.lock().unwrap(); if on { let a = s.peers.get(&k).map(|p| p.alias.clone()).unwrap_or_default(); s.mine.insert(k, a); } else { s.mine.remove(&k); } }
            devs(c);
        }
        Cmd::Scan => { c.st.lock().unwrap().peers.retain(|_, p| p.seen.elapsed() < AWAY); announce(c, udp, true).await; devs(c); }
        Cmd::Answer(id, yes) => { if let Some(t) = c.st.lock().unwrap().asks.remove(&id) { let _ = t.send(yes); } }
        Cmd::Send(k, files) => send_files(c, &k, files).await,
        Cmd::Text(k, t) => send_text(c, &k, t).await,
        Cmd::Clip(t) => {
            // only to my own Capsules that are here now, and never what just came from them
            let to: Vec<String> = {
                let mut s = c.st.lock().unwrap();
                if t.is_empty() || t == s.last_clip || t.len() > 1 << 20 { return }
                s.last_clip = t.clone();
                s.peers.iter().filter(|(k, p)| p.capsule && p.ok && p.seen.elapsed() < AWAY && s.mine.contains_key(*k)).map(|(k, _)| k.clone()).collect()
            };
            for k in to { let (c, t) = (c.clone(), t.clone()); tokio::spawn(async move { clip_to(&c, &k, t).await }); }
        }
    }
}

/// The list for the capsule: mine first, then whoever is here now.
fn devs(c: &C) {
    let s = c.st.lock().unwrap();
    let mut v: Vec<Dev> = s.peers.iter().map(|(k, p)| Dev { key: k.clone(), alias: p.alias.clone(), model: p.model.clone(), phone: p.phone, ok: p.ok, mine: s.mine.contains_key(k), online: p.seen.elapsed() < AWAY, capsule: p.capsule }).collect();
    for (k, a) in &s.mine { if !s.peers.contains_key(k) { v.push(Dev { key: k.clone(), alias: a.clone(), model: String::new(), phone: false, ok: true, mine: true, online: false, capsule: false }); } }
    v.retain(|d| d.mine || d.online);
    v.sort_by(|a, b| (!a.mine, !a.online, a.alias.to_lowercase()).cmp(&(!b.mine, !b.online, b.alias.to_lowercase())));
    c.bus.send(Ev::Lan(LEv::Devs(v)));
}

fn info(c: &C, announce: Option<bool>) -> Value {
    let s = c.st.lock().unwrap();
    let model = if cfg!(target_os = "macos") { "macOS" } else if cfg!(windows) { "Windows" } else { "Linux" };
    // "capsule": LocalSend ignores it; other Capsules know they can share the clipboard with us
    let mut v = json!({"alias": s.alias, "version": VERSION, "deviceModel": model, "deviceType": "desktop", "fingerprint": s.fp, "port": s.port, "protocol": "https", "download": false, "capsule": 1});
    if let Some(a) = announce { v["announce"] = json!(a); }
    v
}

/// Remember a device we heard from. `ok`: its certificate is proven to be the fingerprint it claims.
fn seen(c: &C, v: &Value, ip: IpAddr, ok: bool) -> Option<String> {
    let k = v["fingerprint"].as_str()?.to_string();
    if k.is_empty() || k == c.st.lock().unwrap().fp { return None }
    let alias: String = v["alias"].as_str().unwrap_or("Устройство").chars().filter(|c| !c.is_control()).take(40).collect();
    let port = v["port"].as_u64().map(|p| p as u16).unwrap_or(PORT);
    let https = v["protocol"].as_str() != Some("http");
    let mut s = c.st.lock().unwrap();
    let was = s.peers.get(&k).map(|p| p.ok && p.ip == ip).unwrap_or(false);
    let cap = v["capsule"].as_u64().is_some() || s.peers.get(&k).map(|p| p.capsule).unwrap_or(false);
    let p = Peer { alias: alias.clone(), model: v["deviceModel"].as_str().unwrap_or("").chars().take(30).collect(), phone: v["deviceType"].as_str() == Some("mobile"), ip, port, https, ok: ok || was, seen: Instant::now(), capsule: cap };
    if let Some(m) = s.mine.get_mut(&k) { if !alias.is_empty() { *m = alias; } }
    s.peers.insert(k.clone(), p);
    Some(k)
}

// ---------- multicast ----------
fn ipv4s() -> Vec<Ipv4Addr> {
    netdev::get_interfaces().into_iter().filter(|i| i.is_up() && !i.is_loopback()).flat_map(|i| i.ipv4.into_iter().map(|n| n.addr())).filter(|a| !a.is_link_local()).collect()
}
fn multicast() -> std::io::Result<tokio::net::UdpSocket> {
    use socket2::{Domain, Protocol, Socket, Type};
    let s = Socket::new(Domain::IPV4, Type::DGRAM, Some(Protocol::UDP))?;
    s.set_reuse_address(true)?;
    s.bind(&SocketAddr::from(([0, 0, 0, 0], PORT)).into())?;
    let mut joined = false;
    for ip in ipv4s() { if s.join_multicast_v4(&GROUP, &ip).is_ok() { joined = true; } }
    if !joined { s.join_multicast_v4(&GROUP, &Ipv4Addr::UNSPECIFIED)?; }
    s.set_nonblocking(true)?;
    tokio::net::UdpSocket::from_std(s.into())
}
async fn announce(c: &C, udp: &tokio::net::UdpSocket, ann: bool) {
    let b = serde_json::to_vec(&info(c, Some(ann))).unwrap_or_default();
    // once through every network this PC is on (Wi-Fi and cable can both be there)
    let ips = ipv4s();
    for ip in &ips {
        let _ = socket2::SockRef::from(udp).set_multicast_if_v4(ip);
        let _ = udp.send_to(&b, (GROUP, PORT)).await;
    }
    if ips.is_empty() { let _ = udp.send_to(&b, (GROUP, PORT)).await; }
}
async fn listen(c: C, udp: Arc<tokio::net::UdpSocket>) {
    let mut buf = vec![0u8; 8192];
    loop {
        let Ok((n, from)) = udp.recv_from(&mut buf).await else { tokio::time::sleep(Duration::from_millis(200)).await; continue };
        let Ok(v) = serde_json::from_slice::<Value>(&buf[..n]) else { continue };
        let Some(k) = seen(&c, &v, from.ip(), false) else { continue };
        devs(&c);
        if v["announce"].as_bool() == Some(true) {
            // answer over HTTPS: they learn about us, and we see their certificate
            let (c, u) = (c.clone(), udp.clone());
            tokio::spawn(async move {
                let me = serde_json::to_vec(&info(&c, None)).unwrap_or_default();
                match call(&c, &k, Method::POST, "/api/localsend/v2/register", Some(me), 6).await {
                    Ok((200, b, _)) => { if let Ok(v) = serde_json::from_slice::<Value>(&b) { if let Some(p) = c.st.lock().unwrap().peers.get_mut(&k) { if let Some(a) = v["alias"].as_str() { p.alias = a.chars().take(40).collect(); } } } devs(&c); }
                    _ => announce(&c, &u, false).await,
                }
            });
        }
    }
}

// ---------- client ----------
trait Io: AsyncRead + AsyncWrite + Unpin + Send {}
impl<T: AsyncRead + AsyncWrite + Unpin + Send> Io for T {}

/// A body streamed from a channel, its length known up front.
struct Chan { rx: tokio::sync::mpsc::Receiver<std::io::Result<Bytes>>, len: u64 }
impl hyper::body::Body for Chan {
    type Data = Bytes; type Error = std::io::Error;
    fn poll_frame(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Option<Result<Frame<Bytes>, std::io::Error>>> { self.rx.poll_recv(cx).map(|o| o.map(|r| r.map(Frame::data))) }
    fn size_hint(&self) -> SizeHint { SizeHint::with_exact(self.len) }
}
type B = BoxBody<Bytes, std::io::Error>;
fn full(b: Vec<u8>) -> B { Full::new(Bytes::from(b)).map_err(|e| match e {}).boxed() }

/// Connect to a device; with HTTPS, its certificate must be the fingerprint we know it by.
/// Returns the stream and the fingerprint it showed.
async fn connect(c: &C, ip: IpAddr, port: u16, https: bool) -> Result<(Box<dyn Io>, Option<String>), String> {
    let tcp = tokio::time::timeout(Duration::from_secs(4), tokio::net::TcpStream::connect((ip, port))).await.map_err(|_| "не отвечает".to_string())?.map_err(|e| format!("{e}"))?;
    let _ = tcp.set_nodelay(true);
    if !https { return Ok((Box::new(tcp), None)) }
    let pv = provider();
    let cfg = rustls::ClientConfig::builder_with_provider(pv.clone()).with_safe_default_protocol_versions().map_err(|e| e.to_string())?
        .dangerous().with_custom_certificate_verifier(Arc::new(AnyCert(pv))).with_client_auth_cert(vec![c.cert.clone()], key_der(&c.key)).map_err(|e| e.to_string())?;
    let tls = tokio::time::timeout(Duration::from_secs(6), tokio_rustls::TlsConnector::from(Arc::new(cfg)).connect(ServerName::IpAddress(ip.into()), tcp)).await.map_err(|_| "не отвечает".to_string())?.map_err(|e| format!("{e}"))?;
    let fp = tls.get_ref().1.peer_certificates().and_then(|v| v.first()).map(|d| fp_of(d));
    Ok((Box::new(tls), fp))
}

/// One request to a known device. Checks that the device really is the one with this fingerprint.
async fn call_body(c: &C, k: &str, m: Method, pq: &str, body: B, json_body: bool, secs: u64) -> Result<(u16, Bytes, String), String> {
    let (ip, port, https, alias) = { let s = c.st.lock().unwrap(); let p = s.peers.get(k).ok_or("устройства нет рядом")?; (p.ip, p.port, p.https, p.alias.clone()) };
    let (io, fp) = connect(c, ip, port, https).await?;
    if https {
        if fp.as_deref() != Some(k) { return Err(format!("«{alias}» показало чужой сертификат")) }
        if let Some(p) = c.st.lock().unwrap().peers.get_mut(k) { p.ok = true; p.seen = Instant::now(); }
    }
    let (mut tx, conn) = hyper::client::conn::http1::handshake::<_, B>(TokioIo::new(io)).await.map_err(|e| e.to_string())?;
    tokio::spawn(async move { let _ = conn.await; });
    let mut rq = Request::builder().method(m).uri(pq).header(hyper::header::HOST, format!("{ip}:{port}"));
    if json_body { rq = rq.header(hyper::header::CONTENT_TYPE, "application/json"); }
    let rq = rq.body(body).map_err(|e| e.to_string())?;
    let res = tokio::time::timeout(Duration::from_secs(secs), tx.send_request(rq)).await.map_err(|_| "не дождались ответа".to_string())?.map_err(|e| e.to_string())?;
    let code = res.status().as_u16();
    let b = Limited::new(res.into_body(), 4 << 20).collect().await.map(|x| x.to_bytes()).unwrap_or_default();
    Ok((code, b, alias))
}
async fn call(c: &C, k: &str, m: Method, pq: &str, body: Option<Vec<u8>>, secs: u64) -> Result<(u16, Bytes, String), String> {
    call_body(c, k, m, pq, full(body.unwrap_or_default()), true, secs).await
}

fn mime(name: &str) -> &'static str {
    let e = name.rsplit('.').next().unwrap_or("").to_lowercase();
    match e.as_str() {
        "jpg" | "jpeg" => "image/jpeg", "png" => "image/png", "gif" => "image/gif", "webp" => "image/webp", "heic" => "image/heic", "bmp" => "image/bmp",
        "mp4" => "video/mp4", "mov" => "video/quicktime", "mkv" => "video/x-matroska", "webm" => "video/webm", "avi" => "video/x-msvideo",
        "mp3" => "audio/mpeg", "wav" => "audio/wav", "m4a" => "audio/mp4", "ogg" => "audio/ogg", "flac" => "audio/flac",
        "pdf" => "application/pdf", "txt" | "md" | "log" | "csv" => "text/plain", "zip" => "application/zip", "apk" => "application/vnd.android.package-archive",
        _ => "application/octet-stream",
    }
}

fn says(code: u16, alias: &str) -> String {
    match code {
        403 => format!("«{alias}» отклонило"),
        401 => format!("На «{alias}» в LocalSend включён PIN — выключи его в настройках"),
        409 => format!("«{alias}» сейчас занято другой передачей"),
        429 => format!("«{alias}»: слишком много запросов, попробуй чуть позже"),
        c => format!("«{alias}» ответило ошибкой {c}"),
    }
}

async fn send_files(c: &C, k: &str, paths: Vec<String>) {
    let mut files = serde_json::Map::new(); let mut list = vec![];
    for p in paths {
        let path = PathBuf::from(&p);
        let Ok(m) = std::fs::metadata(&path) else { continue };
        if !m.is_file() { c.bus.send(Ev::Lan(LEv::Info("Папки пока не отправляются — только файлы".into()))); continue }
        let id = hexid(); let name = path.file_name().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
        files.insert(id.clone(), json!({"id": id, "fileName": name, "size": m.len(), "fileType": mime(&name)}));
        list.push((id, path, name, m.len(), rnd()));
    }
    if list.is_empty() { return }
    let first = list[0].4; let title = if list.len() > 1 { format!("{} и ещё {}", list[0].2, list.len() - 1) } else { list[0].2.clone() };
    c.bus.send(Ev::Lan(LEv::Prog(first, format!("Ждём ответа · {title}"), 0., false)));
    let body = serde_json::to_vec(&json!({"info": info(c, None), "files": files})).unwrap_or_default();
    let r = call(c, k, Method::POST, "/api/localsend/v2/prepare-upload", Some(body), 300).await;
    let (code, b, alias) = match r { Ok(x) => x, Err(e) => { c.bus.send(Ev::Lan(LEv::Sent(first, String::new()))); c.bus.send(Ev::Lan(LEv::Fail(format!("Не отправилось: {e}")))); return } };
    if code == 204 { c.bus.send(Ev::Lan(LEv::Sent(first, String::new()))); c.bus.send(Ev::Lan(LEv::Info(format!("Доставлено · {alias}")))); return }
    if code != 200 { c.bus.send(Ev::Lan(LEv::Sent(first, String::new()))); c.bus.send(Ev::Lan(LEv::Fail(says(code, &alias)))); return }
    let v: Value = serde_json::from_slice(&b).unwrap_or_default();
    let sid = v["sessionId"].as_str().unwrap_or("").to_string();
    let (mut ok, mut n) = (0, 0);
    for (id, path, name, size, job) in list {
        let Some(tok) = v["files"][&id].as_str().map(str::to_string) else { if job == first { c.bus.send(Ev::Lan(LEv::Sent(first, String::new()))); } continue };
        n += 1;
        let (tx, rx) = tokio::sync::mpsc::channel::<std::io::Result<Bytes>>(8);
        let (bus, nm) = (c.bus.clone(), name.clone());
        tokio::spawn(async move {
            use tokio::io::AsyncReadExt;
            let Ok(mut f) = tokio::fs::File::open(&path).await else { let _ = tx.send(Err(std::io::Error::other("open"))).await; return };
            let mut buf = vec![0u8; 256 * 1024]; let (mut done, mut last) = (0u64, Instant::now());
            loop {
                let r = f.read(&mut buf).await; let Ok(k) = r else { let _ = tx.send(Err(std::io::Error::other("read"))).await; return };
                if k == 0 { break }
                done += k as u64;
                if tx.send(Ok(Bytes::copy_from_slice(&buf[..k]))).await.is_err() { return }
                if last.elapsed() > Duration::from_millis(120) { last = Instant::now(); bus.send(Ev::Lan(LEv::Prog(job, nm.clone(), done as f32 / size.max(1) as f32, false))); }
            }
        });
        let pq = format!("/api/localsend/v2/upload?sessionId={sid}&fileId={id}&token={tok}");
        let r = call_body(c, k, Method::POST, &pq, Chan { rx, len: size }.boxed(), false, 24 * 3600).await;
        c.bus.send(Ev::Lan(LEv::Sent(job, String::new())));
        match r { Ok((200, ..)) | Ok((204, ..)) => ok += 1, Ok((code, _, a)) => c.bus.send(Ev::Lan(LEv::Fail(format!("{name}: {}", says(code, &a))))), Err(e) => c.bus.send(Ev::Lan(LEv::Fail(format!("{name} не дошёл: {e}")))) }
    }
    if ok > 0 { c.bus.send(Ev::Lan(LEv::Info(if n == 1 { format!("Доставлено · {title} → {alias}") } else { format!("Доставлено {ok} из {n} → {alias}") }))); }
}

async fn send_text(c: &C, k: &str, t: String) {
    let id = hexid(); let bytes = t.as_bytes().to_vec();
    let mut f = json!({"id": id, "fileName": format!("{id}.txt"), "size": bytes.len(), "fileType": "text/plain"});
    // short text goes as a message; a long one as a text file
    if bytes.len() <= 16 * 1024 { f["preview"] = json!(t); }
    let body = serde_json::to_vec(&json!({"info": info(c, None), "files": {id.clone(): f}})).unwrap_or_default();
    match call(c, k, Method::POST, "/api/localsend/v2/prepare-upload", Some(body), 300).await {
        Ok((204, _, a)) => c.bus.send(Ev::Lan(LEv::Info(format!("Буфер обмена отправлен → {a}")))),
        Ok((200, b, a)) => {
            let v: Value = serde_json::from_slice(&b).unwrap_or_default();
            let (sid, tok) = (v["sessionId"].as_str().unwrap_or(""), v["files"][&id].as_str().unwrap_or(""));
            let pq = format!("/api/localsend/v2/upload?sessionId={sid}&fileId={id}&token={tok}");
            match call_body(c, k, Method::POST, &pq, full(bytes), false, 60).await { Ok((200 | 204, ..)) => c.bus.send(Ev::Lan(LEv::Info(format!("Буфер обмена отправлен → {a}")))), _ => c.bus.send(Ev::Lan(LEv::Fail(format!("Не дошло до «{a}»")))) }
        }
        Ok((code, _, a)) => c.bus.send(Ev::Lan(LEv::Fail(says(code, &a)))),
        Err(e) => c.bus.send(Ev::Lan(LEv::Fail(format!("Не отправилось: {e}")))),
    }
}

/// The shared clipboard to one of my Capsules: a message marked "clip", taken without a question or a toast.
async fn clip_to(c: &C, k: &str, t: String) {
    let id = hexid();
    let mut me = info(c, None); me["clip"] = json!(true);
    let f = json!({"id": id, "fileName": format!("{id}.txt"), "size": t.len(), "fileType": "text/plain", "preview": t});
    let body = serde_json::to_vec(&json!({"info": me, "files": {id: f}})).unwrap_or_default();
    if let Err(e) = call(c, k, Method::POST, "/api/localsend/v2/prepare-upload", Some(body), 10).await { crate::sys::netlog(&format!("nearby: clipboard to {k}: {e}")); }
}

// ---------- server ----------
async fn serve(c: C, l: tokio::net::TcpListener) {
    let pv = provider();
    let cfg = match rustls::ServerConfig::builder_with_provider(pv.clone()).with_safe_default_protocol_versions().map_err(|e| e.to_string())
        .and_then(|b| b.with_client_cert_verifier(Arc::new(AnyCert(pv))).with_single_cert(vec![c.cert.clone()], key_der(&c.key)).map_err(|e| e.to_string())) {
        Ok(x) => x, Err(e) => { crate::sys::netlog(&format!("nearby: tls: {e}")); return }
    };
    let acc = tokio_rustls::TlsAcceptor::from(Arc::new(cfg));
    loop {
        let Ok((tcp, peer)) = l.accept().await else { tokio::time::sleep(Duration::from_millis(100)).await; continue };
        let (c, acc) = (c.clone(), acc.clone());
        tokio::spawn(async move {
            let Ok(Ok(tls)) = tokio::time::timeout(Duration::from_secs(8), acc.accept(tcp)).await else { return };
            // the sender's own certificate, when it shows one (new LocalSend does)
            let cfp = tls.get_ref().1.peer_certificates().and_then(|v| v.first()).map(|d| fp_of(d));
            let ip = peer.ip();
            let svc = hyper::service::service_fn(move |rq| { let (c, cfp) = (c.clone(), cfp.clone()); async move { Ok::<_, std::convert::Infallible>(handle(c, rq, ip, cfp).await) } });
            let _ = hyper::server::conn::http1::Builder::new().serve_connection(TokioIo::new(tls), svc).await;
        });
    }
}

fn reply(code: u16, v: Option<Value>) -> Response<Full<Bytes>> {
    let mut r = Response::new(Full::new(v.map(|v| Bytes::from(serde_json::to_vec(&v).unwrap_or_default())).unwrap_or_default()));
    *r.status_mut() = StatusCode::from_u16(code).unwrap_or(StatusCode::INTERNAL_SERVER_ERROR);
    r.headers_mut().insert(hyper::header::CONTENT_TYPE, hyper::header::HeaderValue::from_static("application/json"));
    r
}
fn query(q: &str) -> HashMap<String, String> { q.split('&').filter_map(|kv| { let (a, b) = kv.split_once('=')?; Some((a.to_string(), b.to_string())) }).collect() }

/// Who is this, really? The certificate it showed, or the one it shows when we call it back.
async fn prove(c: &C, v: &Value, ip: IpAddr, cfp: &Option<String>) -> bool {
    let claim = v["fingerprint"].as_str().unwrap_or("");
    if let Some(f) = cfp { return f.eq_ignore_ascii_case(claim) }
    if v["protocol"].as_str() == Some("http") { return false }
    let port = v["port"].as_u64().map(|p| p as u16).unwrap_or(PORT);
    matches!(connect(c, ip, port, true).await, Ok((_, Some(f))) if f.eq_ignore_ascii_case(claim))
}

async fn handle(c: C, rq: Request<Incoming>, ip: IpAddr, cfp: Option<String>) -> Response<Full<Bytes>> {
    let path = rq.uri().path().to_string(); let q = query(rq.uri().query().unwrap_or(""));
    let m = rq.method().clone();
    match (m, path.as_str()) {
        (Method::GET, "/api/localsend/v2/info") | (Method::GET, "/api/localsend/v1/info") => reply(200, Some(info(&c, None))),
        (Method::POST, "/api/localsend/v2/register") => {
            let Ok(b) = Limited::new(rq.into_body(), 64 << 10).collect().await else { return reply(400, None) };
            let Ok(v) = serde_json::from_slice::<Value>(&b.to_bytes()) else { return reply(400, None) };
            let ok = cfp.as_ref().map(|f| v["fingerprint"].as_str().map(|x| x.eq_ignore_ascii_case(f)).unwrap_or(false)).unwrap_or(false);
            seen(&c, &v, ip, ok); devs(&c);
            reply(200, Some(info(&c, None)))
        }
        (Method::POST, "/api/localsend/v2/prepare-upload") => prepare(&c, rq, ip, cfp).await,
        (Method::POST, "/api/localsend/v2/upload") => upload(&c, rq, ip, q).await,
        (Method::POST, "/api/localsend/v2/cancel") => {
            if let Some(s) = q.get("sessionId") { if let Some(x) = c.st.lock().unwrap().sess.remove(s) { for (_, (.., job)) in x.files { c.bus.send(Ev::Lan(LEv::Got(job, String::new()))); } c.bus.send(Ev::Lan(LEv::Info(format!("«{}» отменило передачу", x.who)))); } }
            reply(200, None)
        }
        _ => reply(404, None),
    }
}

async fn prepare(c: &C, rq: Request<Incoming>, ip: IpAddr, cfp: Option<String>) -> Response<Full<Bytes>> {
    let Ok(b) = Limited::new(rq.into_body(), 8 << 20).collect().await else { return reply(400, None) };
    let Ok(v) = serde_json::from_slice::<Value>(&b.to_bytes()) else { return reply(400, None) };
    let info = &v["info"];
    let ok = prove(c, info, ip, &cfp).await;
    let Some(k) = seen(c, info, ip, ok) else { return reply(400, None) };
    devs(c);
    let (who, mine) = { let s = c.st.lock().unwrap(); (s.peers.get(&k).map(|p| p.alias.clone()).unwrap_or_default(), ok && s.mine.contains_key(&k)) };
    let Some(files) = v["files"].as_object() else { return reply(400, None) };
    if files.is_empty() { return reply(204, None) }
    // a message: one text file with its text inside
    if files.len() == 1 {
        let f = files.values().next().unwrap();
        if f["fileType"].as_str().map(|t| t.starts_with("text/") || t == "text").unwrap_or(false) {
            if let Some(t) = f["preview"].as_str() {
                let t = t.to_string();
                if mine && info["clip"].as_bool() == Some(true) {
                    c.st.lock().unwrap().last_clip = t.clone();
                    c.bus.send(Ev::Lan(LEv::Clip(t))); return reply(204, None)
                }
                if mine || ask(c, &who, ok, format!("присылает текст: «{}»", t.chars().take(60).collect::<String>())).await { c.bus.send(Ev::Lan(LEv::Text(who, t))); return reply(204, None) }
                return reply(403, None)
            }
        }
    }
    let total: u64 = files.values().filter_map(|f| f["size"].as_u64()).sum();
    if !mine {
        let first = files.values().next().and_then(|f| f["fileName"].as_str()).unwrap_or("файл");
        let what = if files.len() == 1 { format!("кидает {} · {}", clean(first), human(total)) } else { format!("кидает {} · {}", files_n(files.len()), human(total)) };
        if !ask(c, &who, ok, what).await { return reply(403, None) }
    }
    let sid = hexid(); let mut toks = serde_json::Map::new(); let mut map = HashMap::new();
    for (id, f) in files {
        let tok = hexid();
        toks.insert(id.clone(), json!(tok));
        map.insert(id.clone(), (tok, clean(f["fileName"].as_str().unwrap_or("файл")), f["size"].as_u64().unwrap_or(0), f["sha256"].as_str().map(|s| s.to_lowercase()), rnd()));
    }
    c.st.lock().unwrap().sess.insert(sid.clone(), Sess { ip, who, files: map });
    reply(200, Some(json!({"sessionId": sid, "files": toks})))
}

fn files_n(n: usize) -> String { let w = if n % 10 == 1 && n % 100 != 11 { "файл" } else if (2..5).contains(&(n % 10)) && !(12..15).contains(&(n % 100)) { "файла" } else { "файлов" }; format!("{n} {w}") }
fn human(b: u64) -> String { let f = b as f64; if f >= 1e9 { format!("{:.1} ГБ", f / 1e9) } else if f >= 1e6 { format!("{:.0} МБ", f / 1e6) } else if f >= 1e3 { format!("{:.0} КБ", f / 1e3) } else { format!("{b} Б") } }

/// Only a file's own name: no folders, nothing Windows can't save.
fn clean(n: &str) -> String {
    let n: String = n.rsplit(['/', '\\']).next().unwrap_or("").chars().filter(|c| !c.is_control() && !"<>:\"|?*".contains(*c)).take(150).collect();
    let n = n.trim().trim_matches('.').to_string();
    if n.is_empty() { "файл".into() } else { n }
}

/// A question on the capsule; no answer in two minutes is a no.
async fn ask(c: &C, who: &str, ok: bool, what: String) -> bool {
    let id = hexid();
    let (tx, rx) = tokio::sync::oneshot::channel();
    c.st.lock().unwrap().asks.insert(id.clone(), tx);
    let who = if ok { who.to_string() } else { format!("{who} (не проверено)") };
    c.bus.send(Ev::Lan(LEv::Ask(id.clone(), who, what)));
    let r = tokio::time::timeout(Duration::from_secs(120), rx).await;
    c.st.lock().unwrap().asks.remove(&id);
    matches!(r, Ok(Ok(true)))
}

async fn upload(c: &C, rq: Request<Incoming>, ip: IpAddr, q: HashMap<String, String>) -> Response<Full<Bytes>> {
    let (Some(sid), Some(fid), Some(tok)) = (q.get("sessionId"), q.get("fileId"), q.get("token")) else { return reply(400, None) };
    let f = {
        let s = c.st.lock().unwrap();
        let Some(x) = s.sess.get(sid) else { return reply(403, None) };
        if x.ip != ip { return reply(403, None) }
        match x.files.get(fid) { Some(f) if &f.0 == tok => f.clone(), _ => return reply(403, None) }
    };
    let (_, name, size, sha, job) = f;
    let d = inbox(); let _ = std::fs::create_dir_all(&d);
    let part = d.join(format!("{job:016x}.part"));
    let r: Result<(), u16> = async {
        use sha2::Digest;
        let mut out = tokio::fs::File::create(&part).await.map_err(|_| 500u16)?;
        let mut h = sha2::Sha256::new();
        let (mut done, mut last) = (0u64, Instant::now());
        let mut body = rq.into_body();
        while let Some(fr) = body.frame().await {
            let fr = fr.map_err(|_| 500u16)?;
            let Ok(d) = fr.into_data() else { continue };
            done += d.len() as u64;
            if done > size { return Err(400) }
            if sha.is_some() { h.update(&d); }
            out.write_all(&d).await.map_err(|_| 500u16)?;
            if last.elapsed() > Duration::from_millis(120) { last = Instant::now(); c.bus.send(Ev::Lan(LEv::Prog(job, name.clone(), done as f32 / size.max(1) as f32, true))); }
        }
        out.flush().await.map_err(|_| 500u16)?;
        if done != size { return Err(400) }
        if let Some(want) = &sha { let got: String = h.finalize().iter().map(|b| format!("{b:02x}")).collect(); if &got != want { return Err(422) } }
        Ok(())
    }.await;
    let last = { let mut s = c.st.lock().unwrap(); if let Some(x) = s.sess.get_mut(sid) { x.files.remove(fid); x.files.is_empty() } else { false } };
    if last { c.st.lock().unwrap().sess.remove(sid); }
    match r {
        Ok(()) => { let to = free(&d, &name); let _ = std::fs::rename(&part, &to); c.bus.send(Ev::Lan(LEv::Got(job, to.to_string_lossy().into_owned()))); reply(200, None) }
        Err(code) => { let _ = std::fs::remove_file(&part); c.bus.send(Ev::Lan(LEv::Got(job, String::new()))); c.bus.send(Ev::Lan(LEv::Fail(format!("{name} не дошёл до конца")))); reply(code, None) }
    }
}
fn free(d: &Path, name: &str) -> PathBuf {
    let p = d.join(name); if !p.exists() { return p }
    let (stem, ext) = name.rsplit_once('.').map(|(a, b)| (a.to_string(), format!(".{b}"))).unwrap_or((name.to_string(), String::new()));
    (2..).map(|k| d.join(format!("{stem} ({k}){ext}"))).find(|p| !p.exists()).unwrap()
}

/// Self-check (diag builds): two copies on one machine; the sender marks the other as its own and sends a file and a text.
#[cfg(feature = "diag")]
pub fn bot(role: &str) {
    use std::io::Write;
    let home = PathBuf::from(std::env::var("CAP_HOME").expect("CAP_HOME"));
    let logf = home.join("lan.log");
    let log = move |s: &str| { if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(&logf) { let _ = writeln!(f, "{s}"); } };
    let _ = std::fs::create_dir_all(&home);
    let (btx, rx) = std::sync::mpsc::channel(); let bus = Bus { tx: btx, hwnd: 0 };
    let tx = start(bus, if role == "a" { "ПК А".into() } else { "Телефон Б".into() }, vec![]);
    let t = Instant::now(); let mut sent = false; let mut other: Option<String> = None;
    while t.elapsed() < Duration::from_secs(if role == "a" { 60 } else { 70 }) {
        if let Ok(Ev::Lan(e)) = rx.recv_timeout(Duration::from_millis(200)) {
            if !matches!(e, LEv::Prog(..)) { log(&format!("{e:?}")); }
            match e {
                LEv::Devs(v) => { if other.is_none() { other = v.iter().find(|d| d.online).map(|d| d.key.clone()); } }
                LEv::Ask(id, ..) => { let _ = tx.send(Cmd::Answer(id, true)); }
                _ => {}
            }
        }
        if role == "a" && !sent && t.elapsed() > Duration::from_secs(6) {
            if let Some(k) = other.clone() {
                sent = true;
                let f = home.join("photo.bin"); let _ = std::fs::write(&f, (0..900_000u32).map(|i| (i * 7 % 251) as u8).collect::<Vec<_>>());
                let _ = tx.send(Cmd::Send(k.clone(), vec![f.to_string_lossy().into_owned()]));
                std::thread::sleep(Duration::from_secs(4));
                let _ = tx.send(Cmd::Mine(k.clone(), true));
                let _ = tx.send(Cmd::Text(k, "Привет с ПК — это буфер обмена".into()));
            }
        }
    }
    log("done");
}
