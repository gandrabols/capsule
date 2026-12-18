// Live picture of what is behind the island, taken on the GPU. Sleeps while the screen does not change.
use crate::bus::*;
use crate::gfx::{make_device, primary_adapter};
use std::sync::atomic::{AtomicBool, AtomicI32, Ordering::Relaxed};
use std::time::{Duration, Instant};
use windows::core::*;
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::Dxgi::Common::*;
use windows::Win32::Graphics::Dxgi::*;

pub static RUN: AtomicBool = AtomicBool::new(false);
pub static FPS: AtomicI32 = AtomicI32::new(30);
pub static REG: [AtomicI32; 4] = [const { AtomicI32::new(0) }; 4]; // island bounds inside the window, px
pub static REG2: [AtomicI32; 4] = [const { AtomicI32::new(0) }; 4]; // the dock's
pub static KICK: AtomicBool = AtomicBool::new(false);
const N: u32 = 24;

/// ox,oy: window origin relative to the primary monitor; w,h: window size in px
pub fn start(bus: Bus, ox: i32, oy: i32, w: u32, h: u32, stop: std::sync::Arc<AtomicBool>) {
    std::thread::spawn(move || {
        while !stop.load(Relaxed) {
            if !RUN.load(Relaxed) { std::thread::sleep(Duration::from_millis(60)); continue }
            let r = run(&bus, ox, oy, w, h, &stop);
            if r.is_err() { std::thread::sleep(Duration::from_millis(700)); }
        }
    });
}

fn run(bus: &Bus, ox: i32, oy: i32, w: u32, h: u32, stop: &AtomicBool) -> Result<()> {
    unsafe {
        let (ad, out) = primary_adapter().ok_or(Error::empty())?;
        let (dev, ctx) = make_device(Some(&ad))?;
        let dup = out.DuplicateOutput(&dev)?;
        let dd = dup.GetDesc();
        if dd.Rotation != DXGI_MODE_ROTATION_IDENTITY && dd.Rotation != DXGI_MODE_ROTATION_UNSPECIFIED { std::thread::sleep(Duration::from_secs(5)); return Err(Error::empty()) }
        let (sw, sh) = (dd.ModeDesc.Width as i32, dd.ModeDesc.Height as i32);
        let td = D3D11_TEXTURE2D_DESC { Width: w, Height: h, MipLevels: 1, ArraySize: 1, Format: DXGI_FORMAT_B8G8R8A8_UNORM, SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
            Usage: D3D11_USAGE_DEFAULT, BindFlags: (D3D11_BIND_SHADER_RESOURCE.0 | D3D11_BIND_RENDER_TARGET.0) as u32, CPUAccessFlags: 0, MiscFlags: D3D11_RESOURCE_MISC_SHARED.0 as u32 };
        let mut t = None; dev.CreateTexture2D(&td, None, Some(&mut t))?; let tex = t.unwrap();
        let sd = D3D11_TEXTURE2D_DESC { Height: N, Usage: D3D11_USAGE_STAGING, BindFlags: 0, MiscFlags: 0, CPUAccessFlags: D3D11_CPU_ACCESS_READ.0 as u32, ..td };
        let mut t = None; dev.CreateTexture2D(&sd, None, Some(&mut t))?; let stg = t.unwrap();
        bus.send(Ev::Shared(tex.cast::<IDXGIResource>()?.GetSharedHandle()?.0 as isize));
        let (x0, y0) = (ox.max(0), oy.max(0));
        let (x1, y1) = ((ox + w as i32).min(sw), (oy + h as i32).min(sh));
        let mut last = 0u64; let mut first = true;
        while RUN.load(Relaxed) && !stop.load(Relaxed) {
            let t0 = Instant::now();
            let mut inf = DXGI_OUTDUPL_FRAME_INFO::default();
            let mut res = None;
            match dup.AcquireNextFrame(300, &mut inf, &mut res) {
                Ok(_) => {}
                Err(e) if e.code() == DXGI_ERROR_WAIT_TIMEOUT => { if KICK.swap(false, Relaxed) { bus.send(Ev::Backdrop); } continue }
                Err(e) => { bus.send(Ev::BackdropLost); return Err(e) }
            }
            let mut wake = false;
            if first || inf.LastPresentTime != 0 {
                if inf.LastPresentTime != 0 { first = false; }
                if let Some(src) = res.as_ref().and_then(|r| r.cast::<ID3D11Texture2D>().ok()) {
                    let mut d = D3D11_TEXTURE2D_DESC::default(); src.GetDesc(&mut d);
                    if d.Format == DXGI_FORMAT_B8G8R8A8_UNORM {
                        let b = D3D11_BOX { left: x0 as u32, top: y0 as u32, front: 0, right: x1 as u32, bottom: y1 as u32, back: 1 };
                        ctx.CopySubresourceRegion(&tex, 0, (x0 - ox) as u32, (y0 - oy) as u32, 0, &src, 0, Some(&b));
                        // sparse scanlines tell whether anything under the glass (island, dock) really changed
                        let mut k = 0xcbf29ce484222325u64;
                        for reg in [&REG, &REG2] {
                            let g: Vec<i32> = reg.iter().map(|a| a.load(Relaxed)).collect();
                            if g[2] < 2 || g[3] < 2 || g[1] >= h as i32 { continue }
                            let (gx, gy, gw, gh) = (g[0].clamp(0, w as i32 - 1), g[1].clamp(0, h as i32 - 1), g[2].max(1), g[3].max(1));
                            let (gr, gb) = ((gx + gw).min(w as i32), (gy + gh).min(h as i32));
                            for i in 0..N {
                                let y = gy as u32 + (gb - gy) as u32 * i / N;
                                let b = D3D11_BOX { left: gx as u32, top: y, front: 0, right: gr as u32, bottom: y + 1, back: 1 };
                                ctx.CopySubresourceRegion(&stg, 0, 0, i, 0, &tex, 0, Some(&b));
                            }
                            let mut m = D3D11_MAPPED_SUBRESOURCE::default();
                            if ctx.Map(&stg, 0, D3D11_MAP_READ, 0, Some(&mut m)).is_ok() {
                                for i in 0..N { let l = std::slice::from_raw_parts((m.pData as *const u8).add((i * m.RowPitch) as usize) as *const u32, (gr - gx) as usize); for v in l.iter().step_by(2) { k = (k ^ *v as u64).wrapping_mul(0x100000001b3); } }
                                ctx.Unmap(&stg, 0);
                            }
                        }
                        wake = k != last; last = k;
                        ctx.Flush();
                    }
                }
            }
            let _ = dup.ReleaseFrame();
            if KICK.swap(false, Relaxed) || wake { bus.send(Ev::Backdrop); }
            let min = Duration::from_secs_f32(1. / FPS.load(Relaxed).max(1) as f32);
            if let Some(d) = min.checked_sub(t0.elapsed()) { std::thread::sleep(d); }
        }
        bus.send(Ev::BackdropLost);
        Ok(())
    }
}
