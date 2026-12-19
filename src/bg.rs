// Removing the background from pictures, on this computer: the ISNet model run by ONNX Runtime.
// Both are fetched once, on first use, and checked against their known fingerprints before use.
use crate::bus::*;
use std::ffi::c_void;
use std::path::{Path, PathBuf};
use windows::core::{PCSTR, PCWSTR};
use windows::Win32::Graphics::Imaging::*;
use windows::Win32::System::Com::*;

const MODEL: &str = "https://github.com/danielgatis/rembg/releases/download/v0.0.0/isnet-general-use.onnx";
const MODEL_SHA: &str = "60920e99c45464f2ba57bee2ad08c919a52bbf852739e96947fbb4358c0d964a";
/// Only onnxruntime.dll is taken out of Microsoft's 80 MB archive, by asking for its bytes alone.
const ORT_ZIP: &str = "https://github.com/microsoft/onnxruntime/releases/download/v1.29.0/onnxruntime-win-x64-1.29.0.zip";
const ORT_AT: u64 = 212379;
const ORT_PACKED: u64 = 5786267;
const ORT_SHA: &str = "69d8e6d3879a3b4001cdc74c8ed9ccc7e7f799a5b847059738323404519ec471";
const SIDE: usize = 1024;

pub enum Cmd { Run(u64, String), Cancel(u64) }

fn tools() -> PathBuf { PathBuf::from(std::env::var("LOCALAPPDATA").unwrap_or(".".into())).join(crate::NAME).join("tools") }
pub fn is_image(p: &str) -> bool {
    let e = p.rsplit('.').next().unwrap_or("").to_lowercase();
    p.contains('.') && matches!(e.as_str(), "png" | "jpg" | "jpeg" | "jfif" | "webp" | "bmp" | "gif" | "tif" | "tiff" | "heic" | "heif" | "avif")
}

pub fn start(bus: Bus) -> std::sync::mpsc::Sender<Cmd> {
    let (tx, rx) = std::sync::mpsc::channel::<Cmd>();
    std::thread::spawn(move || {
        let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
        let mut net: Option<Net> = None;
        let mut queue: std::collections::VecDeque<(u64, String)> = Default::default();
        loop {
            // take whatever is waiting; cancels drop their pictures from the queue
            let first = if queue.is_empty() { match rx.recv() { Ok(c) => Some(c), Err(_) => return } } else { None };
            for c in first.into_iter().chain(rx.try_iter()) {
                match c { Cmd::Run(id, p) => queue.push_back((id, p)), Cmd::Cancel(id) => { queue.retain(|x| x.0 != id); bus.send(Ev::DlDone(id, Err("Отменено".into()))); } }
            }
            let Some((id, path)) = queue.pop_front() else { continue };
            let r = (|| {
                if net.is_none() { prepare(&bus, id)?; net = Some(Net::load(&tools())?); }
                cut(&bus, id, net.as_ref().unwrap(), Path::new(&path))
            })();
            if let Err(e) = &r { log(&path, e); bus.send(Ev::DlPrep(1., String::new())); }
            bus.send(Ev::DlDone(id, r));
        }
    });
    tx
}

fn log(what: &str, e: &str) {
    use std::io::Write;
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(tools().with_file_name("bg.log")) { let _ = writeln!(f, "{what}: {e}"); }
}

fn prepare(bus: &Bus, id: u64) -> Result<(), String> {
    let d = tools(); std::fs::create_dir_all(&d).map_err(|e| e.to_string())?;
    let dll = d.join("onnxruntime.dll");
    if !dll.exists() {
        bus.send(Ev::DlPrep(0.01, "Скачиваю движок для фона (один раз)".into()));
        let b = crate::upd::get_range(ORT_ZIP, ORT_AT, ORT_PACKED + 1024)?;
        // a zip entry: 30-byte header, its name, extra bytes, then the packed data
        if b.len() < 30 || &b[..4] != b"PK\x03\x04" { return Err("Не получилось скачать движок".into()) }
        let skip = 30 + u16::from_le_bytes([b[26], b[27]]) as usize + u16::from_le_bytes([b[28], b[29]]) as usize;
        let packed = b.get(skip..skip + ORT_PACKED as usize).ok_or("Не получилось скачать движок")?;
        let raw = miniz_oxide::inflate::decompress_to_vec(packed).map_err(|_| "Не получилось распаковать движок")?;
        if crate::upd::sha256(&raw) != ORT_SHA { return Err("Движок пришёл повреждённым".into()) }
        std::fs::write(&dll, raw).map_err(|e| e.to_string())?;
    }
    let m = d.join("isnet.onnx");
    if !m.exists() {
        let part = d.join("isnet.download");
        crate::upd::get_file(MODEL, &part, &mut |p| bus.send(Ev::DlPrep(0.03 + p * 0.95, "Скачиваю модель для фона (один раз)".into())))?;
        let ok = std::fs::read(&part).map(|b| crate::upd::sha256(&b) == MODEL_SHA).unwrap_or(false);
        if !ok { let _ = std::fs::remove_file(&part); return Err("Модель пришла повреждённой".into()) }
        std::fs::rename(&part, &m).map_err(|e| e.to_string())?;
    }
    bus.send(Ev::DlPrep(1., String::new()));
    let _ = id;
    Ok(())
}

/// The picture with its own alpha: PNG next to the original ("… без фона.png"), or in Downloads when that folder is closed to us.
fn cut(bus: &Bus, id: u64, net: &Net, p: &Path) -> Result<String, String> {
    let (w, h, mut px) = decode_full(p).map_err(|_| "Не получилось открыть картинку".to_string())?;
    bus.send(Ev::DlThumb(id, w, h, thumb(w, h, &px)));
    bus.send(Ev::DlProg(id, 0.35, 1));
    // the model sees a 1024 × 1024 copy, values centred on zero
    let (s, n) = (SIDE, SIDE * SIDE);
    let mut x = vec![0f32; 3 * n];
    for y in 0..s {
        let sy = ((y as f32 + 0.5) * h as f32 / s as f32 - 0.5).clamp(0., h as f32 - 1.);
        for xx in 0..s {
            let sx = ((xx as f32 + 0.5) * w as f32 / s as f32 - 0.5).clamp(0., w as f32 - 1.);
            let c = bilinear(&px, w, h, sx, sy);
            for k in 0..3 { x[k * n + y * s + xx] = c[2 - k] / 255. - 0.5; }
        }
    }
    let out = net.run(&x)?;
    let (lo, hi) = out.iter().fold((f32::MAX, f32::MIN), |(a, b), &v| (a.min(v), b.max(v)));
    let span = (hi - lo).max(1e-6);
    // back to the picture's size; faint haze to nothing, near-certain to solid
    for y in 0..h as usize {
        let my = ((y as f32 + 0.5) * s as f32 / h as f32 - 0.5).clamp(0., s as f32 - 1.);
        for xx in 0..w as usize {
            let mx = ((xx as f32 + 0.5) * s as f32 / w as f32 - 0.5).clamp(0., s as f32 - 1.);
            let a = ((sample(&out, s, mx, my) - lo) / span - 0.02) / 0.96;
            let i = (y * w as usize + xx) * 4;
            px[i + 3] = (a.clamp(0., 1.) * 255. + 0.5) as u8;
        }
    }
    bus.send(Ev::DlProg(id, 0.98, 2));
    let png = png(w, h, &px);
    let stem = p.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or("картинка".into());
    let name = format!("{stem} без фона.png");
    let free = |dir: &Path| { let mut t = dir.join(&name); let mut k = 2; while t.exists() { t = dir.join(format!("{stem} без фона ({k}).png")); k += 1; } t };
    let mut to = free(p.parent().unwrap_or(Path::new(".")));
    if std::fs::write(&to, &png).is_err() { to = free(&crate::dl::downloads()); std::fs::write(&to, &png).map_err(|e| e.to_string())?; }
    Ok(to.to_string_lossy().into_owned())
}

fn bilinear(px: &[u8], w: u32, h: u32, x: f32, y: f32) -> [f32; 3] {
    let (x0, y0) = (x as usize, y as usize); let (x1, y1) = ((x0 + 1).min(w as usize - 1), (y0 + 1).min(h as usize - 1));
    let (fx, fy) = (x - x0 as f32, y - y0 as f32);
    let g = |xx: usize, yy: usize, k: usize| px[(yy * w as usize + xx) * 4 + k] as f32;
    let mut c = [0f32; 3];
    for k in 0..3 { c[k] = (g(x0, y0, k) * (1. - fx) + g(x1, y0, k) * fx) * (1. - fy) + (g(x0, y1, k) * (1. - fx) + g(x1, y1, k) * fx) * fy; }
    c
}
fn sample(m: &[f32], s: usize, x: f32, y: f32) -> f32 {
    let (x0, y0) = (x as usize, y as usize); let (x1, y1) = ((x0 + 1).min(s - 1), (y0 + 1).min(s - 1));
    let (fx, fy) = (x - x0 as f32, y - y0 as f32);
    (m[y0 * s + x0] * (1. - fx) + m[y0 * s + x1] * fx) * (1. - fy) + (m[y1 * s + x0] * (1. - fx) + m[y1 * s + x1] * fx) * fy
}
fn thumb(w: u32, h: u32, px: &[u8]) -> Vec<u8> {
    // what the progress pill shows: a small premultiplied copy, cut to its shape later only in the file
    let (tw, th) = (if w >= h { 180 } else { 180 * w / h.max(1) }.max(1), if h >= w { 180 } else { 180 * h / w.max(1) }.max(1));
    let mut o = vec![0u8; (tw * th * 4) as usize];
    for y in 0..th { for x in 0..tw {
        let (sx, sy) = ((x * w / tw).min(w - 1), (y * h / th).min(h - 1));
        let (i, j) = (((y * tw + x) * 4) as usize, ((sy * w + sx) * 4) as usize);
        o[i..i + 3].copy_from_slice(&px[j..j + 3]); o[i + 3] = 255;
    } }
    let _ = (tw, th);
    o
}

/// Full-size BGRA, straight alpha, turned the way the camera meant (EXIF orientation).
fn decode_full(p: &Path) -> windows::core::Result<(u32, u32, Vec<u8>)> {
    unsafe {
        let f: IWICImagingFactory = CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)?;
        let wp: Vec<u16> = p.as_os_str().to_string_lossy().encode_utf16().chain([0]).collect();
        let d = f.CreateDecoderFromFilename(PCWSTR(wp.as_ptr()), None, windows::Win32::Foundation::GENERIC_READ, WICDecodeMetadataCacheOnDemand)?;
        let fr = d.GetFrame(0)?;
        let mut rot = WICBitmapTransformRotate0;
        if let Ok(q) = fr.GetMetadataQueryReader() {
            for key in [windows::core::w!("/app1/ifd/{ushort=274}"), windows::core::w!("/ifd/{ushort=274}")] {
                let mut v = windows::Win32::System::Com::StructuredStorage::PROPVARIANT::default();
                if q.GetMetadataByName(key, &mut v).is_ok() {
                    let o = &v.Anonymous.Anonymous;
                    if o.vt.0 == 18 { rot = match o.Anonymous.uiVal { 2 => WICBitmapTransformFlipHorizontal, 3 => WICBitmapTransformRotate180, 4 => WICBitmapTransformFlipVertical, 5 => WICBitmapTransformOptions(WICBitmapTransformRotate90.0 | WICBitmapTransformFlipHorizontal.0), 6 => WICBitmapTransformRotate90, 7 => WICBitmapTransformOptions(WICBitmapTransformRotate270.0 | WICBitmapTransformFlipHorizontal.0), 8 => WICBitmapTransformRotate270, _ => WICBitmapTransformRotate0 }; break }
                }
            }
        }
        let c = f.CreateFormatConverter()?;
        c.Initialize(&fr, &GUID_WICPixelFormat32bppBGRA, WICBitmapDitherTypeNone, None, 0., WICBitmapPaletteTypeCustom)?;
        let mut src: IWICBitmapSource = windows::core::Interface::cast(&c)?;
        if rot != WICBitmapTransformRotate0 { let r = f.CreateBitmapFlipRotator()?; r.Initialize(&src, rot)?; src = windows::core::Interface::cast(&r)?; }
        let (mut w, mut h) = (0, 0); src.GetSize(&mut w, &mut h)?;
        // very large photos are brought down to 6000 px on the long side: plenty, and the memory stays sane
        let m = w.max(h);
        if m > 6000 { let (nw, nh) = ((w as u64 * 6000 / m as u64) as u32, (h as u64 * 6000 / m as u64) as u32); let sc = f.CreateBitmapScaler()?; sc.Initialize(&src, nw, nh, WICBitmapInterpolationModeFant)?; src = windows::core::Interface::cast(&sc)?; w = nw; h = nh; }
        let mut o = vec![0u8; (w * h * 4) as usize];
        src.CopyPixels(std::ptr::null(), w * 4, &mut o)?;
        Ok((w, h, o))
    }
}

/// A plain RGBA PNG from BGRA pixels.
fn png(w: u32, h: u32, bgra: &[u8]) -> Vec<u8> {
    let mut raw = Vec::with_capacity((w * h * 4 + h) as usize);
    for y in 0..h as usize {
        raw.push(0);
        for p in bgra[y * w as usize * 4..(y + 1) * w as usize * 4].chunks_exact(4) { raw.extend_from_slice(&[p[2], p[1], p[0], p[3]]); }
    }
    let z = miniz_oxide::deflate::compress_to_vec_zlib(&raw, 6);
    let mut o = b"\x89PNG\r\n\x1a\n".to_vec();
    let mut chunk = |t: &[u8; 4], d: &[u8]| {
        o.extend_from_slice(&(d.len() as u32).to_be_bytes());
        let mut c = t.to_vec(); c.extend_from_slice(d);
        o.extend_from_slice(&c); o.extend_from_slice(&crc(&c).to_be_bytes());
    };
    let mut ih = Vec::new(); ih.extend_from_slice(&w.to_be_bytes()); ih.extend_from_slice(&h.to_be_bytes()); ih.extend_from_slice(&[8, 6, 0, 0, 0]);
    chunk(b"IHDR", &ih); chunk(b"IDAT", &z); chunk(b"IEND", &[]);
    o
}
fn crc(b: &[u8]) -> u32 {
    let mut c = 0xFFFF_FFFFu32;
    for &x in b { c ^= x as u32; for _ in 0..8 { c = if c & 1 != 0 { 0xEDB8_8320 ^ (c >> 1) } else { c >> 1 }; } }
    !c
}

// ---------- ONNX Runtime through its C interface (a table of functions; positions from onnxruntime_c_api.h) ----------
type St = *mut c_void;
struct Net { api: *const *const c_void, sess: *mut c_void, mem: *mut c_void, _lib: windows::Win32::Foundation::HMODULE }
unsafe impl Send for Net {}
macro_rules! f { ($s:expr, $i:expr, $t:ty) => { std::mem::transmute::<*const c_void, $t>(*$s.api.add($i)) } }
impl Net {
    fn ok(&self, s: St) -> Result<(), String> {
        if s.is_null() { return Ok(()) }
        unsafe {
            let msg: extern "system" fn(St) -> *const i8 = f!(self, 2, _);
            let t = std::ffi::CStr::from_ptr(msg(s)).to_string_lossy().into_owned();
            let rel: extern "system" fn(St) = f!(self, 93, _); rel(s);
            Err(t)
        }
    }
    fn load(dir: &Path) -> Result<Net, String> {
        unsafe {
            use windows::Win32::System::LibraryLoader::*;
            let p: Vec<u16> = dir.join("onnxruntime.dll").to_string_lossy().encode_utf16().chain([0]).collect();
            let lib = LoadLibraryExW(PCWSTR(p.as_ptr()), None, LOAD_WITH_ALTERED_SEARCH_PATH)
                .map_err(|_| "Нужен Microsoft Visual C++ (бесплатный пакет с сайта Microsoft)".to_string())?;
            let base = GetProcAddress(lib, PCSTR(b"OrtGetApiBase\0".as_ptr())).ok_or("Движок не подошёл")?;
            let base: extern "system" fn() -> *const *const c_void = std::mem::transmute(base);
            let get: extern "system" fn(u32) -> *const *const c_void = std::mem::transmute(*base());
            let api = get(16);
            if api.is_null() { return Err("Движок не подошёл".into()) }
            let mut n = Net { api, sess: std::ptr::null_mut(), mem: std::ptr::null_mut(), _lib: lib };
            let mut env = std::ptr::null_mut();
            let create_env: extern "system" fn(i32, *const i8, *mut *mut c_void) -> St = f!(n, 3, _);
            n.ok(create_env(3, b"capsule\0".as_ptr() as _, &mut env))?;
            let no_tel: extern "system" fn(*mut c_void) -> St = f!(n, 6, _); let _ = n.ok(no_tel(env));
            let mut opt = std::ptr::null_mut();
            let mk_opt: extern "system" fn(*mut *mut c_void) -> St = f!(n, 10, _); n.ok(mk_opt(&mut opt))?;
            let lvl: extern "system" fn(*mut c_void, i32) -> St = f!(n, 23, _); let _ = n.ok(lvl(opt, 99));
            let m: Vec<u16> = dir.join("isnet.onnx").to_string_lossy().encode_utf16().chain([0]).collect();
            let mk_sess: extern "system" fn(*mut c_void, *const u16, *mut c_void, *mut *mut c_void) -> St = f!(n, 7, _);
            let mut s = std::ptr::null_mut();
            let r = n.ok(mk_sess(env, m.as_ptr(), opt, &mut s));
            let rel_opt: extern "system" fn(*mut c_void) = f!(n, 100, _); rel_opt(opt);
            r?; n.sess = s;
            let mk_mem: extern "system" fn(i32, i32, *mut *mut c_void) -> St = f!(n, 69, _);
            let mut mem = std::ptr::null_mut(); n.ok(mk_mem(1, 0, &mut mem))?; n.mem = mem;
            Ok(n)
        }
    }
    /// 1 × 3 × 1024 × 1024 in, the 1024 × 1024 mask out.
    fn run(&self, x: &[f32]) -> Result<Vec<f32>, String> {
        unsafe {
            let shape = [1i64, 3, SIDE as i64, SIDE as i64];
            let mk_t: extern "system" fn(*mut c_void, *mut c_void, usize, *const i64, usize, i32, *mut *mut c_void) -> St = f!(self, 49, _);
            let mut inp = std::ptr::null_mut();
            self.ok(mk_t(self.mem, x.as_ptr() as *mut c_void, x.len() * 4, shape.as_ptr(), 4, 1, &mut inp))?;
            let run: extern "system" fn(*mut c_void, *const c_void, *const *const i8, *const *mut c_void, usize, *const *const i8, usize, *mut *mut c_void) -> St = f!(self, 9, _);
            let (iname, oname) = (b"input_image\0".as_ptr() as *const i8, b"output_image\0".as_ptr() as *const i8);
            let mut out = std::ptr::null_mut();
            let r = self.ok(run(self.sess, std::ptr::null(), &iname, &inp, 1, &oname, 1, &mut out));
            let rel_v: extern "system" fn(*mut c_void) = f!(self, 96, _);
            rel_v(inp); r?;
            let data: extern "system" fn(*mut c_void, *mut *mut c_void) -> St = f!(self, 51, _);
            let mut p = std::ptr::null_mut();
            let r = self.ok(data(out, &mut p)).map(|_| std::slice::from_raw_parts(p as *const f32, SIDE * SIDE).to_vec());
            rel_v(out);
            r
        }
    }
}

/// Test hook (diag builds): cut one picture without the window.
#[cfg(feature = "diag")]
pub fn selftest(p: &str) {
    let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
    let (tx, _rx) = std::sync::mpsc::channel();
    let bus = Bus { tx, hwnd: 0 };
    let t = std::time::Instant::now();
    let r = prepare(&bus, 1).and_then(|_| Net::load(&tools())).and_then(|n| cut(&bus, 1, &n, Path::new(p)));
    log("selftest", &format!("{r:?} in {:.1}s", t.elapsed().as_secs_f32()));
}
