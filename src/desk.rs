// Everything that lives on the desktop: listing, sorting into groups, icons, opening, context menu, drag-out.
use crate::bus::*;
use std::sync::mpsc::{channel, RecvTimeoutError, Sender};
use std::time::Duration;
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::Com::*;
use windows::Win32::System::Ole::*;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::Shell::Common::COMDLG_FILTERSPEC;
use windows::Win32::UI::WindowsAndMessaging::*;

pub enum Cmd { Refresh, Icon(String, i32) }

pub fn start(bus: Bus) -> Sender<Cmd> {
    let (tx, rx) = channel::<Cmd>();
    let t2 = tx.clone();
    std::thread::spawn(move || unsafe {
        let _ = OleInitialize(None);
        let mut last = String::new();
        let mut list = |bus: &Bus| {
            let v = desktop();
            let sig: String = v.iter().map(|i| i.path.as_str()).collect::<Vec<_>>().join("|");
            if sig != last { last = sig; bus.send(Ev::Desk(v)); }
        };
        list(&bus);
        // icons go to separate workers: big PSD/AI/video thumbnails may be slow
        let (itx, irx) = channel::<(String, i32)>();
        let irx = std::sync::Arc::new(std::sync::Mutex::new(irx));
        for _ in 0..4 {
            let (b, q) = (bus.clone(), irx.clone());
            std::thread::spawn(move || {
                let _ = OleInitialize(None);
                loop {
                    let Ok((p, s)) = ({ let g = q.lock().unwrap(); g.recv() }) else { return };
                    // Windows answers "still working on it" for icons it has not prepared yet
                    let mut px = None;
                    for n in 0..5 { px = icon(&p, s, n == 4); if px.is_some() { break } std::thread::sleep(Duration::from_millis(120 + 180 * n)); }
                    b.send(Ev::Icon(p, px));
                }
            });
        }
        let b2 = bus.clone();
        std::thread::spawn(move || { let _ = OleInitialize(None); b2.send(Ev::Apps(apps())); });
        let _keep = t2;
        loop {
            match rx.recv_timeout(Duration::from_secs(60)) {
                Ok(Cmd::Icon(p, s)) => { let _ = itx.send((p, s)); }
                Ok(Cmd::Refresh) => { std::thread::sleep(Duration::from_millis(150)); list(&bus) }
                Err(RecvTimeoutError::Timeout) => list(&bus),
                Err(_) => return,
            }
        }
    });
    tx
}

unsafe fn name(i: &IShellItem, k: SIGDN) -> Option<String> {
    let p = i.GetDisplayName(k).ok()?;
    let s = p.to_string().ok();
    CoTaskMemFree(Some(p.0 as *const _));
    s
}
unsafe fn children(f: &IShellItem) -> Vec<IShellItem> {
    let mut o = vec![];
    if let Ok(e) = f.BindToHandler::<_, IEnumShellItems>(None, &BHID_EnumItems) {
        loop {
            let mut a = [None]; let mut n = 0;
            if e.Next(&mut a, Some(&mut n)).is_err() || n == 0 { break }
            if let Some(x) = a[0].take() { o.push(x) }
        }
    }
    o
}
fn ext(p: &str) -> String { let f = p.rsplit('\\').next().unwrap_or(""); f.rsplit_once('.').map(|x| x.1.to_lowercase()).unwrap_or_default() }

pub fn category(path: &str, folder: bool, target: &str) -> (Cat, bool) {
    if path.starts_with("::") { return (Cat::System, false) }
    let e = ext(path);
    let game = |t: &str| { let t = t.to_lowercase(); ["steam://", "steamapps", "epicgames", "epic games\\", "com.epicgames", "riot games", "battle.net", "ubisoft", "gog games", "\\games\\", "geforce now", "xbox", "roblox", "minecraft"].iter().any(|k| t.contains(k)) };
    match e.as_str() {
        "lnk" => {
            if game(target) || game(path) { (Cat::Games, false) }
            else if !target.is_empty() && std::path::Path::new(target).is_dir() { (Cat::Folders, false) }
            else { match category_ext(&ext(target)) { (Cat::Apps, _) | (Cat::Other, _) => (Cat::Apps, false), c => (c.0, false) } }
        }
        "url" => if game(target) { (Cat::Games, false) } else { (Cat::Apps, false) },
        "zip" | "cab" if folder => (Cat::Archives, false),
        _ if folder => (Cat::Folders, false),
        _ => category_ext(&e),
    }
}
fn category_ext(e: &str) -> (Cat, bool) {
    match e {
        "exe" | "msi" | "bat" | "cmd" | "appref-ms" | "msix" => (Cat::Apps, false),
        "psd" | "psb" | "ai" | "eps" | "svg" | "cdr" | "indd" | "fig" | "sketch" | "xd" | "dxf" | "dwg" | "blend" | "obj" | "fbx" | "stl" | "ttf" | "otf" => (Cat::Design, true),
        "jpg" | "jpeg" | "png" | "webp" | "gif" | "bmp" | "heic" | "heif" | "avif" | "tif" | "tiff" | "ico" | "raw" | "cr2" | "nef" | "jfif" => (Cat::Images, true),
        "mp4" | "mkv" | "mov" | "avi" | "webm" | "wmv" | "m4v" | "flv" | "ts" => (Cat::Video, true),
        "mp3" | "wav" | "flac" | "ogg" | "m4a" | "aac" | "wma" | "opus" | "mid" | "aup3" => (Cat::Music, false),
        "pdf" | "doc" | "docx" | "txt" | "md" | "rtf" | "odt" | "xls" | "xlsx" | "csv" | "ppt" | "pptx" | "epub" | "fb2" | "djvu" | "log" => (Cat::Docs, e == "pdf"),
        "zip" | "rar" | "7z" | "tar" | "gz" | "iso" | "xz" | "bz2" => (Cat::Archives, false),
        "html" | "htm" | "js" | "css" | "py" | "rs" | "c" | "cpp" | "h" | "cs" | "java" | "json" | "xml" | "yml" | "yaml" | "ps1" | "sh" | "php" | "jsx" | "tsx" | "sql" | "ahk" | "lua" => (Cat::Code, false),
        _ => (Cat::Other, false),
    }
}

fn target(path: &str) -> String {
    unsafe {
        let go = || -> Result<String> {
            if ext(path) == "url" {
                let t = std::fs::read(path).unwrap_or_default();
                let t = String::from_utf8_lossy(&t);
                return Ok(t.lines().find_map(|l| l.strip_prefix("URL=")).unwrap_or("").trim().to_string());
            }
            let l: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
            let w = wide(path);
            l.cast::<IPersistFile>()?.Load(PCWSTR(w.as_ptr()), STGM_READ)?;
            let mut b = [0u16; 1024]; let mut a = [0u16; 1024];
            let _ = l.GetPath(&mut b, std::ptr::null_mut(), 0);
            let _ = l.GetArguments(&mut a);
            let s = |b: &[u16]| String::from_utf16_lossy(&b[..b.iter().position(|c| *c == 0).unwrap_or(0)]);
            let (p, ar) = (s(&b), s(&a));
            Ok(if ar.contains("steam://") || ar.contains("com.epicgames") { ar } else { p })
        };
        go().unwrap_or_default()
    }
}

fn desktop() -> Vec<Item> {
    unsafe {
        let mut o: Vec<Item> = vec![];
        for p in ["::{20D04FE0-3AEA-1069-A2D8-08002B30309D}", "::{645FF040-5081-101B-9F08-00AA002F954E}"] { // This PC, Recycle Bin
            if let Some(n) = item(p).ok().and_then(|i| name(&i, SIGDN_NORMALDISPLAY)) { o.push(Item { low: n.to_lowercase(), name: n, path: p.into(), cat: Cat::System, thumb: false }); }
        }
        for f in [&FOLDERID_Desktop, &FOLDERID_PublicDesktop] {
            let Ok(d) = SHGetKnownFolderPath(f, KF_FLAG_DEFAULT, None) else { continue };
            let dir = d.to_string().unwrap_or_default(); CoTaskMemFree(Some(d.0 as *const _));
            let Ok(rd) = std::fs::read_dir(&dir) else { continue };
            for e in rd.flatten() {
                use std::os::windows::fs::MetadataExt;
                let n = e.file_name().to_string_lossy().to_string();
                let Ok(m) = e.metadata() else { continue };
                if m.file_attributes() & 2 != 0 || n.eq_ignore_ascii_case("desktop.ini") || n.starts_with("~$") { continue }
                let p = format!("{dir}\\{n}"); let x = ext(&p);
                let link = x == "lnk" || x == "url";
                let t = if link { target(&p) } else { String::new() };
                let (cat, thumb) = category(&p, m.is_dir() || m.file_attributes() & 16 != 0, &t);
                let n = if link { n[..n.len() - 4].to_string() } else { n };
                if link && o.iter().any(|i| i.name == n && ext(&i.path) == x) { continue } // same shortcut for "all users"
                o.push(Item { low: n.to_lowercase(), name: n, path: p, cat, thumb });
            }
        }
        o.sort_by(|a, b| a.cat.cmp(&b.cat).then(a.low.cmp(&b.low)));
        o
    }
}
fn apps() -> Vec<Item> {
    unsafe {
        let Ok(f) = SHGetKnownFolderItem::<IShellItem>(&FOLDERID_AppsFolder, KF_FLAG_DEFAULT, None) else { return vec![] };
        let mut o: Vec<Item> = children(&f).iter().filter_map(|i| {
            let n = name(i, SIGDN_NORMALDISPLAY)?;
            let p = name(i, SIGDN_PARENTRELATIVEPARSING)?;
            if p.starts_with("http") || p.to_lowercase().contains("uninstall") { return None }
            Some(Item { low: n.to_lowercase(), name: n, path: format!("shell:AppsFolder\\{p}"), cat: Cat::Apps, thumb: false })
        }).collect();
        o.sort_by(|a, b| a.low.cmp(&b.low));
        o
    }
}

pub fn item(path: &str) -> Result<IShellItem> { let w = wide(path); unsafe { SHCreateItemFromParsingName(PCWSTR(w.as_ptr()), None) } }

fn icon(path: &str, size: i32, last: bool) -> Option<(u32, u32, Vec<u8>)> {
    unsafe {
        let sz = SIZE { cx: size, cy: size };
        if let Some(f) = item(path).ok().and_then(|i| i.cast::<IShellItemImageFactory>().ok()) {
            for flag in [SIIGBF_RESIZETOFIT, SIIGBF_ICONONLY] {
                if let Ok(bm) = f.GetImage(sz, flag) { let px = pixels(bm); let _ = DeleteObject(bm.into()); if px.is_some() { return px } }
            }
        }
        if !last { return None }
        // shortcuts with a broken icon: take it from the program itself, then whatever Explorer shows
        if ext(path) == "lnk" { let t = target(path); if !t.is_empty() && ext(&t) != "lnk" { if let Some(p) = icon(&t, size, true) { return Some(p) } } }
        let w = wide(path); let mut i = SHFILEINFOW::default();
        if SHGetFileInfoW(PCWSTR(w.as_ptr()), Default::default(), Some(&mut i), std::mem::size_of::<SHFILEINFOW>() as u32, SHGFI_ICON | SHGFI_LARGEICON) == 0 { return None }
        let mut ii = ICONINFO::default(); let mut px = None;
        if GetIconInfo(i.hIcon, &mut ii).is_ok() { px = pixels(ii.hbmColor); let _ = DeleteObject(ii.hbmColor.into()); let _ = DeleteObject(ii.hbmMask.into()); }
        let _ = DestroyIcon(i.hIcon);
        px
    }
}
unsafe fn pixels(bm: HBITMAP) -> Option<(u32, u32, Vec<u8>)> {
    let mut b = BITMAP::default();
    if GetObjectW(bm.into(), std::mem::size_of::<BITMAP>() as i32, Some(&mut b as *mut _ as *mut _)) == 0 { return None }
    let (w, h) = (b.bmWidth, b.bmHeight.abs());
    if w < 8 || h < 8 || w > 2048 || h > 2048 { return None }
    let mut bi = BITMAPINFO { bmiHeader: BITMAPINFOHEADER { biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32, biWidth: w, biHeight: -h, biPlanes: 1, biBitCount: 32, biCompression: BI_RGB.0, ..Default::default() }, ..Default::default() };
    let mut v = vec![0u8; (w * h * 4) as usize];
    let dc = GetDC(None);
    let n = GetDIBits(dc, bm, 0, h as u32, Some(v.as_mut_ptr() as *mut _), &mut bi, DIB_RGB_COLORS);
    ReleaseDC(None, dc);
    if n == 0 { return None }
    if v.chunks_exact(4).all(|p| p[3] == 0) { for p in v.chunks_exact_mut(4) { p[3] = 255 } }
    else { for p in v.chunks_exact_mut(4) { let a = p[3]; for k in 0..3 { p[k] = p[k].min(a) } } }
    Some((w as u32, h as u32, v))
}

/// Opens anything. Runs aside, because a disconnected network drive may take seconds to answer.
pub fn launch(path: &str, bus: Option<Bus>) {
    let real = !(path.starts_with("::") || path.starts_with("shell:") || path.starts_with("ms-") || path == "taskmgr.exe");
    let orig = path.to_string();
    let p = if path.starts_with("::") { format!("shell:{path}") } else { path.to_string() };
    std::thread::spawn(move || unsafe {
        if real && !std::path::Path::new(&orig).exists() { if let Some(b) = bus { b.send(Ev::Missing(orig)); } return }
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let w = wide(&p);
        let d = std::path::Path::new(&p).parent().map(|d| d.to_string_lossy().to_string()).unwrap_or_default();
        let d = wide(if p.starts_with("shell:") || p.contains("://") || p.starts_with("ms-") { "" } else { &d });
        ShellExecuteW(None, None, PCWSTR(w.as_ptr()), None, if d.len() > 1 { PCWSTR(d.as_ptr()) } else { PCWSTR::null() }, SW_SHOWNORMAL);
        std::thread::sleep(Duration::from_millis(300));
    });
}

/// The real Explorer context menu. Returns true when a command was run.
/// Explorer's own menu with our items on top. Some(0) a menu command ran, Some(id) one of ours was picked.
pub fn menu(hwnd: HWND, path: &str, x: i32, y: i32, extra: &[(u32, String)]) -> Option<u32> {
    unsafe {
        let go = || -> Result<Option<u32>> {
            let cm: IContextMenu = item(path)?.BindToHandler(None, &BHID_SFUIObject)?;
            let m = CreatePopupMenu()?;
            cm.QueryContextMenu(m, 0, 1, 0x7eff, CMF_NORMAL).ok()?;
            for (i, (k, t)) in extra.iter().enumerate() { let w = wide(t); let _ = InsertMenuW(m, i as u32, MF_BYPOSITION | MF_STRING, *k as usize, PCWSTR(w.as_ptr())); }
            if !extra.is_empty() { let _ = InsertMenuW(m, extra.len() as u32, MF_BYPOSITION | MF_SEPARATOR, 0, PCWSTR::null()); }
            let c = TrackPopupMenuEx(m, (TPM_RETURNCMD | TPM_RIGHTBUTTON).0, x, y, hwnd, None).0;
            if c >= 0x7f00 { let _ = DestroyMenu(m); return Ok(Some(c as u32)) }
            if c > 0 {
                let ci = CMINVOKECOMMANDINFO { cbSize: std::mem::size_of::<CMINVOKECOMMANDINFO>() as u32, hwnd, lpVerb: PCSTR((c - 1) as usize as *const u8), nShow: SW_SHOWNORMAL.0, ..Default::default() };
                cm.InvokeCommand(&ci)?;
            }
            let _ = DestroyMenu(m);
            Ok((c > 0).then_some(0))
        };
        go().unwrap_or(None)
    }
}
pub fn drag(hwnd: HWND, path: &str) {
    unsafe {
        if let Ok(d) = item(path).and_then(|i| i.BindToHandler::<_, IDataObject>(None, &BHID_DataObject)) {
            let _ = SHDoDragDrop(Some(hwnd), &d, None, DROPEFFECT_COPY | DROPEFFECT_MOVE | DROPEFFECT_LINK);
        }
    }
}

fn defview() -> Option<HWND> {
    unsafe {
        if let Ok(p) = FindWindowW(w!("Progman"), None) { if let Ok(v) = FindWindowExW(Some(p), None, w!("SHELLDLL_DefView"), None) { return Some(v) } }
        let mut w = None;
        while let Ok(x) = FindWindowExW(None, w, w!("WorkerW"), None) { if let Ok(v) = FindWindowExW(Some(x), None, w!("SHELLDLL_DefView"), None) { return Some(v) } w = Some(x); }
        None
    }
}
pub fn icons_visible() -> bool { unsafe { defview().and_then(|v| FindWindowExW(Some(v), None, w!("SysListView32"), None).ok()).map(|l| IsWindowVisible(l).as_bool()).unwrap_or(true) } }
/// Same switch as "View > Show desktop icons" in the desktop menu. Files are not touched.
pub fn toggle_icons() { if let Some(v) = defview() { unsafe { let _ = SendMessageTimeoutW(v, WM_COMMAND, WPARAM(0x7402), LPARAM(0), SMTO_ABORTIFHUNG, 500, None); } } }

pub fn watch(hwnd: HWND, msg: u32) {
    unsafe {
        for f in [&FOLDERID_Desktop, &FOLDERID_PublicDesktop] {
            if let Ok(p) = SHGetKnownFolderIDList(f, 0, None) {
                let e = SHChangeNotifyEntry { pidl: p, fRecursive: false.into() };
                SHChangeNotifyRegister(hwnd, SHCNRF_SOURCE(0x8003), (SHCNE_CREATE.0 | SHCNE_DELETE.0 | SHCNE_RENAMEITEM.0 | SHCNE_MKDIR.0 | SHCNE_RMDIR.0 | SHCNE_RENAMEFOLDER.0 | SHCNE_UPDATEDIR.0) as i32, msg, 1, &e);
            }
        }
    }
}
pub fn watch_free(w: WPARAM, l: LPARAM) { unsafe { let mut e = 0i32; let h = SHChangeNotification_Lock(HANDLE(w.0 as *mut _), l.0 as u32, None, Some(&mut e)); if !h.0.is_null() { let _ = SHChangeNotification_Unlock(h); } } }

/// Accepts files dropped on the island and puts references on the shelf.
#[implement(IDropTarget)]
pub struct Drop { pub on: Box<dyn Fn(DropEv)> }
pub enum DropEv { Enter(i32, i32), Over(i32, i32), Leave, Files(Vec<String>), Pictures(bool) }
fn effect(e: *mut DROPEFFECT) { unsafe { let a = (*e).0; #[cfg(feature = "diag")] crate::diag(&format!("effect {a}")); *e = if a & 4 != 0 { DROPEFFECT_LINK } else { DROPEFFECT(a & 1) } } }
pub fn files(d: &IDataObject) -> Vec<String> {
    unsafe {
        let f = FORMATETC { cfFormat: 15, ptd: std::ptr::null_mut(), dwAspect: DVASPECT_CONTENT.0, lindex: -1, tymed: TYMED_HGLOBAL.0 as u32 };
        let Ok(mut m) = d.GetData(&f) else {
            // places without a disk path: This PC, libraries, a phone
            let Ok(a) = SHCreateShellItemArrayFromDataObject::<_, IShellItemArray>(d) else { return vec![] };
            return (0..a.GetCount().unwrap_or(0).min(50)).filter_map(|i| a.GetItemAt(i).ok().and_then(|x| name(&x, SIGDN_DESKTOPABSOLUTEPARSING))).filter(|p| p.starts_with("::") || p.contains(":\\") || p.starts_with("\\\\")).collect();
        };
        let h = HDROP(m.u.hGlobal.0);
        let n = DragQueryFileW(h, u32::MAX, None);
        let v = (0..n).map(|i| { let l = DragQueryFileW(h, i, None) as usize; let mut b = vec![0u16; l + 1]; DragQueryFileW(h, i, Some(&mut b)); String::from_utf16_lossy(&b[..l]) }).collect();
        ReleaseStgMedium(&mut m);
        v
    }
}
impl IDropTarget_Impl for Drop_Impl {
    fn DragEnter(&self, d: Ref<'_, IDataObject>, _k: windows::Win32::System::SystemServices::MODIFIERKEYS_FLAGS, p: &POINTL, e: *mut DROPEFFECT) -> Result<()> {
        // only pictures: the capsule also offers to take their background away
        let f = d.as_ref().map(files).unwrap_or_default();
        (self.on)(DropEv::Pictures(!f.is_empty() && f.len() <= 20 && f.iter().all(|p| crate::bg::is_image(p))));
        (self.on)(DropEv::Enter(p.x, p.y)); effect(e); Ok(())
    }
    fn DragOver(&self, _k: windows::Win32::System::SystemServices::MODIFIERKEYS_FLAGS, p: &POINTL, e: *mut DROPEFFECT) -> Result<()> { (self.on)(DropEv::Over(p.x, p.y)); effect(e); Ok(()) }
    fn DragLeave(&self) -> Result<()> { (self.on)(DropEv::Leave); Ok(()) }
    fn Drop(&self, d: Ref<'_, IDataObject>, _k: windows::Win32::System::SystemServices::MODIFIERKEYS_FLAGS, p: &POINTL, e: *mut DROPEFFECT) -> Result<()> {
        (self.on)(DropEv::Over(p.x, p.y));
        if let Some(d) = d.as_ref() { (self.on)(DropEv::Files(files(d))); }
        effect(e);
        Ok(())
    }
}
pub fn title(p: &str) -> String {
    unsafe { item(p).ok().and_then(|i| name(&i, SIGDN_NORMALDISPLAY)) }.unwrap_or_else(|| p.trim_end_matches('\\').rsplit('\\').next().unwrap_or(p).to_string())
}
pub fn pin_item(name: &str, p: &str) -> Item {
    let c = if p.starts_with("::") { Cat::System } else if ext(p).is_empty() || ext(p).len() > 5 { Cat::Folders } else { match category_ext(&ext(p)) { (Cat::Other, _) => Cat::Folders, c => c.0 } };
    Item { low: name.to_lowercase(), name: name.into(), path: p.into(), cat: c, thumb: false }
}
pub fn reveal(path: &str) {
    let w = wide(&format!("/select,\"{path}\""));
    unsafe { ShellExecuteW(None, None, w!("explorer.exe"), PCWSTR(w.as_ptr()), None, SW_SHOWNORMAL); }
}
/// Own short menu for links: nothing here can touch the folder itself. 1 open, 2 show location, 3 unpin
pub fn pin_menu(hwnd: HWND, disk: bool, x: i32, y: i32, remove: &str) -> i32 {
    unsafe {
        let Ok(m) = CreatePopupMenu() else { return 0 };
        let _ = AppendMenuW(m, MF_STRING, 1, w!("Открыть"));
        if disk { let _ = AppendMenuW(m, MF_STRING, 2, w!("Показать, где лежит")); }
        let _ = AppendMenuW(m, MF_SEPARATOR, 0, None);
        let rw = wide(remove);
        let _ = AppendMenuW(m, MF_STRING, 3, PCWSTR(rw.as_ptr()));
        let c = TrackPopupMenuEx(m, (TPM_RETURNCMD | TPM_RIGHTBUTTON).0, x, y, hwnd, None).0;
        let _ = DestroyMenu(m);
        c
    }
}
/// File picker for the home panel: shortcuts stay shortcuts.
pub fn pick_files() -> Vec<String> {
    unsafe {
        let go = || -> Result<Vec<String>> {
            let d: IFileOpenDialog = CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER)?;
            d.SetOptions(d.GetOptions()? | FOS_ALLOWMULTISELECT | FOS_NODEREFERENCELINKS | FOS_FORCEFILESYSTEM)?;
            let (a, b, c, e) = (wide("Ярлыки и программы"), wide("*.lnk;*.exe;*.url;*.bat;*.cmd;*.appref-ms"), wide("Все файлы"), wide("*.*"));
            d.SetFileTypes(&[COMDLG_FILTERSPEC { pszName: PCWSTR(a.as_ptr()), pszSpec: PCWSTR(b.as_ptr()) }, COMDLG_FILTERSPEC { pszName: PCWSTR(c.as_ptr()), pszSpec: PCWSTR(e.as_ptr()) }])?;
            d.SetTitle(w!("Что добавить на главную"))?;
            d.SetOkButtonLabel(w!("Добавить"))?;
            if let Ok(f) = SHGetKnownFolderItem::<IShellItem>(&FOLDERID_Desktop, KF_FLAG_DEFAULT, None) { let _ = d.SetFolder(&f); }
            d.Show(None)?;
            let a = d.GetResults()?;
            Ok((0..a.GetCount()?).filter_map(|i| a.GetItemAt(i).ok().and_then(|x| name(&x, SIGDN_FILESYSPATH))).collect())
        };
        go().unwrap_or_default()
    }
}
pub fn pick_folders() -> Vec<String> { pick(true) }
pub fn pick_any() -> Vec<String> { pick(false) }
fn pick(dirs: bool) -> Vec<String> {
    unsafe {
        let go = || -> Result<Vec<String>> {
            let d: IFileOpenDialog = CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER)?;
            d.SetOptions(d.GetOptions()? | if dirs { FOS_PICKFOLDERS } else { FOS_NODEREFERENCELINKS } | FOS_ALLOWMULTISELECT | FOS_FORCEFILESYSTEM)?;
            d.SetTitle(if dirs { w!("Какие папки положить на полку") } else { w!("Какие файлы положить на полку") })?;
            d.SetOkButtonLabel(w!("На полку"))?;
            d.Show(None)?;
            let a = d.GetResults()?;
            Ok((0..a.GetCount()?).filter_map(|i| a.GetItemAt(i).ok().and_then(|x| name(&x, SIGDN_FILESYSPATH))).collect())
        };
        go().unwrap_or_default()
    }
}
pub fn shelf_item(p: &str) -> Item {
    let n = p.trim_end_matches('\\').rsplit('\\').next().unwrap_or(p).to_string();
    Item { low: n.to_lowercase(), name: n, path: p.into(), cat: Cat::Shelf, thumb: category(p, false, "").1 }
}
