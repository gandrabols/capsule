use std::collections::HashMap;
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Direct2D::Common::*;
use windows::Win32::Graphics::Direct2D::*;
use windows::Win32::Graphics::Direct3D::*;
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::DirectComposition::*;
use windows::Win32::Graphics::DirectWrite::*;
use windows::Win32::Graphics::Dxgi::Common::*;
use windows::Win32::Graphics::Dxgi::*;
use windows_numerics::{Matrix3x2, Vector2};

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct R { pub x: f32, pub y: f32, pub w: f32, pub h: f32 }
pub fn r(x: f32, y: f32, w: f32, h: f32) -> R { R { x, y, w, h } }
impl R {
    pub fn has(&self, p: (f32, f32)) -> bool { p.0 >= self.x && p.1 >= self.y && p.0 < self.x + self.w && p.1 < self.y + self.h }
    pub fn cx(&self) -> f32 { self.x + self.w / 2. }
    pub fn cy(&self) -> f32 { self.y + self.h / 2. }
    pub fn right(&self) -> f32 { self.x + self.w }
    pub fn bottom(&self) -> f32 { self.y + self.h }
    pub fn inset(&self, d: f32) -> R { r(self.x + d, self.y + d, self.w - 2. * d, self.h - 2. * d) }
    pub fn lerp(&self, o: R, t: f32) -> R {
        let l = |a: f32, b: f32| a + (b - a) * t;
        r(l(self.x, o.x), l(self.y, o.y), l(self.w, o.w), l(self.h, o.h))
    }
    fn f(&self) -> D2D_RECT_F { D2D_RECT_F { left: self.x, top: self.y, right: self.x + self.w, bottom: self.y + self.h } }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Col(pub f32, pub f32, pub f32, pub f32);
impl Col {
    pub fn a(self, k: f32) -> Col { Col(self.0, self.1, self.2, self.3 * k) }
    fn f(self, op: f32) -> D2D1_COLOR_F { D2D1_COLOR_F { r: self.0, g: self.1, b: self.2, a: (self.3 * op).clamp(0., 1.) } }
}
pub const fn white(a: f32) -> Col { Col(1., 1., 1., a) }
pub const fn rgb(v: u32) -> Col { Col(((v >> 16) & 255) as f32 / 255., ((v >> 8) & 255) as f32 / 255., (v & 255) as f32 / 255., 1.) }

/// The colours a theme draws with. The interface is written in white on dark with a few accents;
/// these say what each of them becomes: `ink` for white, `paper` for text on solid ink, and so on.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Pal {
    pub ink: u32, pub paper: u32, pub acc: u32, pub acc_ink: u32, pub warm: u32, pub warm_ink: u32, pub ok: u32, pub bad: u32,
    /// faint white (tiles, buttons) times this; how far half-seen text moves toward full strength
    pub fill: f32, pub lift: f32, pub light: bool, pub mono: bool,
}
pub const GLASS: Pal = Pal { ink: 0xFFFFFF, paper: 0x15161A, acc: 0x64D2FF, acc_ink: 0x0A0F14, warm: 0xFF9F0A, warm_ink: 0x16120A, ok: 0x34C759, bad: 0xFF453A, fill: 1., lift: 0., light: false, mono: false };
/// White that stays white in every theme (switch knobs, text on pictures).
pub const fn pure(a: f32) -> Col { Col(0.998, 0.998, 0.998, a) }
/// Fonts of the themes, handed over by the program (the installer does without).
pub static EXTRA_FONTS: std::sync::OnceLock<&'static [&'static [u8]]> = std::sync::OnceLock::new();
/// A set of font families: regular, medium, semibold, display; and how much to scale text and display sizes.
#[derive(Clone, Copy, PartialEq)]
pub struct Fonts { pub id: u8, pub fam: [&'static str; 5], pub k: f32, pub kd: f32 }
pub const INTER: Fonts = Fonts { id: 0, fam: ["OsR", "OsM", "OsS", "OsD", "ItL"], k: 1., kd: 1. };
impl Fonts { /// Sizes exactly as asked, with no per-theme correction.
    pub fn raw(self) -> Fonts { Fonts { id: self.id | 64, k: 1., kd: 1., ..self } } }

/// The outline of the glass (the same rounding as in glass.hlsl), for painting a panel over it.
pub fn outline(a: R, rad: f32) -> Vec<(f32, f32)> {
    let rad = rad.min(a.h / 2.).min(a.w / 2.).max(0.5); let n = 2. + 0.5 * ((a.h / 2. - rad) / (rad + 1.) * 2.).clamp(0., 1.); let mut v = Vec::with_capacity(60);
    for q in 0..4 { for i in 0..=14 {
        let t = i as f32 / 14. * std::f32::consts::FRAC_PI_2; let (u, w) = (t.sin().max(0.).powf(2. / n), t.cos().max(0.).powf(2. / n));
        // clockwise from the top right corner
        let (x, y) = match q { 0 => (u, -w), 1 => (w, u), 2 => (-u, w), _ => (-w, -u) };
        let (cx, cy) = (if q < 2 { a.right() - rad } else { a.x + rad }, if q == 0 || q == 3 { a.y + rad } else { a.bottom() - rad });
        v.push((cx + x * rad, cy + y * rad));
    } }
    v
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub enum F { Reg, Med, Semi, Disp, X }
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub enum Al { L, C, R }

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct Glass {
    pub win: [f32; 4], pub r0: [f32; 4], pub r1: [f32; 4], pub tint: [f32; 4],
    pub accent: [f32; 4], pub p: [f32; 4], pub q: [f32; 4], pub quad: [f32; 4], pub dens: [f32; 4],
    pub bump: [[f32; 4]; 12], pub nb: [f32; 4],
    pub mo: [f32; 4], pub mo2: [f32; 4], pub mo3: [f32; 4],
}

type LKey = (u64, F, u32, u32, u32, Al, bool, u8);

struct Pass { rtv: ID3D11RenderTargetView, srv: ID3D11ShaderResourceView, w: u32, h: u32 }

pub struct Gfx {
    pub dev: ID3D11Device,
    pub ctx: ID3D11DeviceContext,
    pub w: u32, pub h: u32, pub s: f32,
    swap: Option<IDXGISwapChain1>,
    pub wait: Option<HANDLE>,
    _dcomp: Option<(IDCompositionDevice, IDCompositionTarget, IDCompositionVisual)>,
    pub tex: ID3D11Texture2D,
    rtv: ID3D11RenderTargetView,
    d2f: ID2D1Factory1,
    pub dc: ID2D1DeviceContext,
    target: ID2D1Bitmap1,
    brush: ID2D1SolidColorBrush,
    round_stroke: ID2D1StrokeStyle,
    dw: IDWriteFactory,
    fonts: Option<IDWriteFontCollection>,
    _loader: Option<IDWriteInMemoryFontFileLoader>,
    fmts: HashMap<(F, u32, u8), IDWriteTextFormat>,
    /// what the current theme draws with
    pub pal: Pal, pub fonts_now: Fonts, pub round: f32, bases: HashMap<(F, u32, u8), (f32, f32)>,
    layouts: HashMap<LKey, (IDWriteTextLayout, u64)>,
    geoms: HashMap<(usize, bool), ID2D1PathGeometry1>,
    frame: u64,
    pub op: f32,
    tf: Matrix3x2,
    sh: [Option<ID3D11PixelShader>; 3],
    vs: [Option<ID3D11VertexShader>; 2],
    cb: ID3D11Buffer,
    samp: ID3D11SamplerState,
    ras: ID3D11RasterizerState,
    blend: Option<ID3D11BlendState>,
    down: Vec<Pass>, up: Vec<Pass>, light: Pass,
    pub backdrop: Option<ID3D11ShaderResourceView>,
}

/// Adapter that drives the primary monitor (screen capture only works on that one).
pub fn primary_adapter() -> Option<(IDXGIAdapter1, IDXGIOutput1)> {
    unsafe {
        let f: IDXGIFactory1 = CreateDXGIFactory1().ok()?;
        let mut i = 0;
        while let Ok(a) = f.EnumAdapters1(i) {
            let mut j = 0;
            while let Ok(o) = a.EnumOutputs(j) {
                if let Ok(d) = o.GetDesc() {
                    if d.AttachedToDesktop.as_bool() && d.DesktopCoordinates.left == 0 && d.DesktopCoordinates.top == 0 {
                        if let Ok(o1) = o.cast::<IDXGIOutput1>() { return Some((a, o1)); }
                    }
                }
                j += 1;
            }
            i += 1;
        }
        None
    }
}

pub fn make_device(ad: Option<&IDXGIAdapter1>) -> Result<(ID3D11Device, ID3D11DeviceContext)> {
    unsafe {
        let lv = [D3D_FEATURE_LEVEL_11_0, D3D_FEATURE_LEVEL_10_1, D3D_FEATURE_LEVEL_10_0];
        let go = |a: Option<&IDXGIAdapter>, t: D3D_DRIVER_TYPE| -> Result<(ID3D11Device, ID3D11DeviceContext)> {
            let (mut d, mut c) = (None, None);
            D3D11CreateDevice(a, t, HMODULE::default(), D3D11_CREATE_DEVICE_BGRA_SUPPORT, Some(&lv), D3D11_SDK_VERSION, Some(&mut d), None, Some(&mut c))?;
            Ok((d.unwrap(), c.unwrap()))
        };
        if let Some(a) = ad {
            let a: IDXGIAdapter = a.cast()?;
            if let Ok(x) = go(Some(&a), D3D_DRIVER_TYPE_UNKNOWN) { return Ok(x); }
        }
        go(None, D3D_DRIVER_TYPE_HARDWARE).or_else(|_| go(None, D3D_DRIVER_TYPE_WARP))
    }
}

unsafe fn pass(dev: &ID3D11Device, w: u32, h: u32) -> Result<Pass> {
    let (w, h) = (w.max(1), h.max(1));
    let d = D3D11_TEXTURE2D_DESC { Width: w, Height: h, MipLevels: 1, ArraySize: 1, Format: DXGI_FORMAT_R8G8B8A8_UNORM, SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
        Usage: D3D11_USAGE_DEFAULT, BindFlags: (D3D11_BIND_RENDER_TARGET.0 | D3D11_BIND_SHADER_RESOURCE.0) as u32, CPUAccessFlags: 0, MiscFlags: 0 };
    let (mut t, mut rtv, mut srv) = (None, None, None);
    dev.CreateTexture2D(&d, None, Some(&mut t))?;
    let t = t.unwrap();
    dev.CreateRenderTargetView(&t, None, Some(&mut rtv))?;
    dev.CreateShaderResourceView(&t, None, Some(&mut srv))?;
    Ok(Pass { rtv: rtv.unwrap(), srv: srv.unwrap(), w, h })
}

impl Gfx {
    pub fn new(hwnd: Option<HWND>, w: u32, h: u32, s: f32) -> Result<Gfx> {
        unsafe {
            let ad = primary_adapter();
            let (dev, ctx) = make_device(ad.as_ref().map(|a| &a.0))?;
            let dxdev: IDXGIDevice1 = dev.cast()?;
            let mut swap = None; let mut wait = None; let mut dcomp = None;
            let tex: ID3D11Texture2D;
            if let Some(hw) = hwnd {
                let fac: IDXGIFactory2 = dxdev.GetAdapter()?.GetParent()?;
                let d = DXGI_SWAP_CHAIN_DESC1 { Width: w, Height: h, Format: DXGI_FORMAT_B8G8R8A8_UNORM, SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
                    BufferUsage: DXGI_USAGE_RENDER_TARGET_OUTPUT, BufferCount: 2, Scaling: DXGI_SCALING_STRETCH, SwapEffect: DXGI_SWAP_EFFECT_FLIP_SEQUENTIAL,
                    AlphaMode: DXGI_ALPHA_MODE_PREMULTIPLIED, Flags: DXGI_SWAP_CHAIN_FLAG_FRAME_LATENCY_WAITABLE_OBJECT.0 as u32, ..Default::default() };
                let sc = fac.CreateSwapChainForComposition(&dev, &d, None)?;
                if let Ok(s2) = sc.cast::<IDXGISwapChain2>() { let _ = s2.SetMaximumFrameLatency(1); wait = Some(s2.GetFrameLatencyWaitableObject()); }
                let dd: IDCompositionDevice = DCompositionCreateDevice(&dxdev)?;
                let t = dd.CreateTargetForHwnd(hw, true)?;
                let v = dd.CreateVisual()?;
                v.SetContent(&sc)?; t.SetRoot(&v)?; dd.Commit()?;
                tex = sc.GetBuffer(0)?;
                swap = Some(sc); dcomp = Some((dd, t, v));
            } else {
                let d = D3D11_TEXTURE2D_DESC { Width: w, Height: h, MipLevels: 1, ArraySize: 1, Format: DXGI_FORMAT_B8G8R8A8_UNORM, SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
                    Usage: D3D11_USAGE_DEFAULT, BindFlags: (D3D11_BIND_RENDER_TARGET.0 | D3D11_BIND_SHADER_RESOURCE.0) as u32, ..Default::default() };
                let mut t = None; dev.CreateTexture2D(&d, None, Some(&mut t))?; tex = t.unwrap();
            }
            let mut rtv = None; dev.CreateRenderTargetView(&tex, None, Some(&mut rtv))?;
            let d2f: ID2D1Factory1 = D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)?;
            let d2d = d2f.CreateDevice(&dxdev)?;
            let dc = d2d.CreateDeviceContext(D2D1_DEVICE_CONTEXT_OPTIONS_NONE)?;
            let surf: IDXGISurface = tex.cast()?;
            let bp = D2D1_BITMAP_PROPERTIES1 { pixelFormat: D2D1_PIXEL_FORMAT { format: DXGI_FORMAT_B8G8R8A8_UNORM, alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED }, dpiX: 96., dpiY: 96.,
                bitmapOptions: D2D1_BITMAP_OPTIONS_TARGET | D2D1_BITMAP_OPTIONS_CANNOT_DRAW, colorContext: std::mem::ManuallyDrop::new(None) };
            let target = dc.CreateBitmapFromDxgiSurface(&surf, Some(&bp))?;
            dc.SetTarget(&target);
            dc.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
            let brush = dc.CreateSolidColorBrush(&white(1.).f(1.), None)?;
            let ss = D2D1_STROKE_STYLE_PROPERTIES { startCap: D2D1_CAP_STYLE_ROUND, endCap: D2D1_CAP_STYLE_ROUND, dashCap: D2D1_CAP_STYLE_ROUND, lineJoin: D2D1_LINE_JOIN_ROUND, miterLimit: 10., dashStyle: D2D1_DASH_STYLE_SOLID, dashOffset: 0. };
            let d2f0: ID2D1Factory = d2f.cast()?;
            let round = d2f0.CreateStrokeStyle(&ss, None)?;
            let dw: IDWriteFactory = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)?;
            let (fonts, loader) = match load_fonts(&dw) { Ok((a, b)) => (Some(a), Some(b)), Err(_) => (None, None) };
            let vs = |b: &[u8]| -> Result<Option<ID3D11VertexShader>> { let mut o = None; dev.CreateVertexShader(b, None, Some(&mut o))?; Ok(o) };
            let ps = |b: &[u8]| -> Result<Option<ID3D11PixelShader>> { let mut o = None; dev.CreatePixelShader(b, None, Some(&mut o))?; Ok(o) };
            let vs = [vs(include_bytes!("../assets/vs_full.cso"))?, vs(include_bytes!("../assets/vs_quad.cso"))?];
            let sh = [ps(include_bytes!("../assets/ps_down.cso"))?, ps(include_bytes!("../assets/ps_up.cso"))?, ps(include_bytes!("../assets/ps_glass.cso"))?];
            let bd = D3D11_BUFFER_DESC { ByteWidth: std::mem::size_of::<Glass>() as u32, Usage: D3D11_USAGE_DEFAULT, BindFlags: D3D11_BIND_CONSTANT_BUFFER.0 as u32, ..Default::default() };
            let mut cb = None; dev.CreateBuffer(&bd, None, Some(&mut cb))?;
            let sd = D3D11_SAMPLER_DESC { Filter: D3D11_FILTER_MIN_MAG_MIP_LINEAR, AddressU: D3D11_TEXTURE_ADDRESS_CLAMP, AddressV: D3D11_TEXTURE_ADDRESS_CLAMP, AddressW: D3D11_TEXTURE_ADDRESS_CLAMP, MaxLOD: f32::MAX, ComparisonFunc: D3D11_COMPARISON_NEVER, ..Default::default() };
            let mut samp = None; dev.CreateSamplerState(&sd, Some(&mut samp))?;
            let rd = D3D11_RASTERIZER_DESC { FillMode: D3D11_FILL_SOLID, CullMode: D3D11_CULL_NONE, DepthClipEnable: true.into(), ..Default::default() };
            let mut ras = None; dev.CreateRasterizerState(&rd, Some(&mut ras))?;
            // a second shape (a hint above the dock) goes over the first one, premultiplied
            let mut bd = D3D11_BLEND_DESC::default();
            bd.RenderTarget[0] = D3D11_RENDER_TARGET_BLEND_DESC { BlendEnable: true.into(), SrcBlend: D3D11_BLEND_ONE, DestBlend: D3D11_BLEND_INV_SRC_ALPHA, BlendOp: D3D11_BLEND_OP_ADD,
                SrcBlendAlpha: D3D11_BLEND_ONE, DestBlendAlpha: D3D11_BLEND_INV_SRC_ALPHA, BlendOpAlpha: D3D11_BLEND_OP_ADD, RenderTargetWriteMask: 0xF };
            let mut blend = None; let _ = dev.CreateBlendState(&bd, Some(&mut blend));
            Ok(Gfx {
                down: (1..=5).map(|i| pass(&dev, w >> i, h >> i)).collect::<Result<_>>()?, up: (2..=4).map(|i| pass(&dev, w >> i, h >> i)).collect::<Result<_>>()?, light: pass(&dev, w / 2, h / 2)?,
                dev, ctx, w, h, s, swap, wait, _dcomp: dcomp, tex, rtv: rtv.unwrap(), d2f, dc, target, brush, round_stroke: round, dw, fonts, _loader: loader, fmts: HashMap::new(), pal: GLASS, fonts_now: INTER, round: 1., bases: HashMap::new(), layouts: HashMap::new(),
                geoms: HashMap::new(), frame: 0, op: 1., tf: Matrix3x2::identity(), sh, vs, cb: cb.unwrap(), samp: samp.unwrap(), ras: ras.unwrap(), blend, backdrop: None,
            })
        }
    }

    /// Let go of the window so a new swap chain can attach to it.
    pub fn detach(&mut self) { unsafe { self.dc.SetTarget(None); if let Some(w) = self.wait.take() { let _ = CloseHandle(w); } } self._dcomp = None; self.swap = None; }
    unsafe fn blit(&self, ps: usize, src: &ID3D11ShaderResourceView, dst: &Pass) {
        let c = &self.ctx;
        c.PSSetShaderResources(0, Some(&[None, None]));
        c.OMSetRenderTargets(Some(&[Some(dst.rtv.clone())]), None);
        c.RSSetViewports(Some(&[D3D11_VIEWPORT { TopLeftX: 0., TopLeftY: 0., Width: dst.w as f32, Height: dst.h as f32, MinDepth: 0., MaxDepth: 1. }]));
        c.VSSetShader(self.vs[0].as_ref(), None);
        c.PSSetShader(self.sh[ps].as_ref(), None);
        c.PSSetShaderResources(0, Some(&[Some(src.clone())]));
        c.Draw(3, 0);
    }
    unsafe fn states(&self) {
        let c = &self.ctx;
        c.IASetInputLayout(None);
        c.RSSetState(&self.ras);
        c.OMSetBlendState(None, None, 0xffffffff);
        c.PSSetSamplers(0, Some(&[Some(self.samp.clone())]));
        c.VSSetConstantBuffers(0, Some(&[Some(self.cb.clone())]));
        c.PSSetConstantBuffers(0, Some(&[Some(self.cb.clone())]));
        c.GSSetShader(None, None);
    }
    /// Re-blur what is behind the island.
    pub fn blur(&self) {
        let Some(b) = &self.backdrop else { return };
        unsafe {
            self.states();
            self.ctx.IASetPrimitiveTopology(D3D_PRIMITIVE_TOPOLOGY_TRIANGLELIST);
            // dual-Kawase: a light level for the pill, a wide one for the open panel
            self.blit(0, b, &self.down[0]);
            for i in 1..self.down.len() { self.blit(0, &self.down[i - 1].srv, &self.down[i]); }
            self.blit(1, &self.down[1].srv, &self.light);
            self.blit(1, &self.down[4].srv, &self.up[2]);
            self.blit(1, &self.up[2].srv, &self.up[1]);
            self.blit(1, &self.up[1].srv, &self.up[0]);
        }
    }
    pub fn begin(&mut self, g: &Glass) { self.begin_n(g, &[]) }
    /// The island plus more glass shapes (the dock, a popup above it), drawn over each other.
    pub fn begin_n(&mut self, g: &Glass, more: &[Glass]) {
        self.frame += 1;
        unsafe {
            let c = &self.ctx;
            self.states();
            c.PSSetShaderResources(0, Some(&[None, None]));
            c.OMSetRenderTargets(Some(&[Some(self.rtv.clone())]), None);
            c.ClearRenderTargetView(&self.rtv, &[0., 0., 0., 0.]);
            c.UpdateSubresource(&self.cb, 0, None, g as *const _ as *const _, 0, 0);
            c.IASetPrimitiveTopology(D3D_PRIMITIVE_TOPOLOGY_TRIANGLESTRIP);
            c.RSSetViewports(Some(&[D3D11_VIEWPORT { TopLeftX: 0., TopLeftY: 0., Width: self.w as f32, Height: self.h as f32, MinDepth: 0., MaxDepth: 1. }]));
            c.VSSetShader(self.vs[1].as_ref(), None);
            c.PSSetShader(self.sh[2].as_ref(), None);
            c.PSSetShaderResources(0, Some(&[Some(self.light.srv.clone()), Some(self.up[0].srv.clone())]));
            c.Draw(4, 0);
            if !more.is_empty() {
                c.OMSetBlendState(self.blend.as_ref(), None, 0xffffffff);
                for g2 in more { c.UpdateSubresource(&self.cb, 0, None, g2 as *const _ as *const _, 0, 0); c.Draw(4, 0); }
                c.OMSetBlendState(None, None, 0xffffffff);
            }
            c.OMSetRenderTargets(None, None);
            self.dc.SetTarget(&self.target);
            self.dc.BeginDraw();
            self.xf(1., 0., 0., 0., 0.);
            self.op = 1.;
        }
        if self.frame % 256 == 0 { let f = self.frame; self.layouts.retain(|_, v| v.1 + 256 > f); }
    }
    pub fn end(&mut self) -> Result<()> {
        unsafe {
            self.dc.EndDraw(None, None)?;
            if let Some(s) = &self.swap { s.Present(1, DXGI_PRESENT(0)).ok()?; }
        }
        Ok(())
    }
    /// scale k around (cx,cy), then shift by (dx,dy) — in DIPs
    pub fn xf(&mut self, k: f32, cx: f32, cy: f32, dx: f32, dy: f32) {
        let s = self.s;
        self.tf = Matrix3x2 { M11: k * s, M12: 0., M21: 0., M22: k * s, M31: (cx - cx * k + dx) * s, M32: (cy - cy * k + dy) * s };
        unsafe { self.dc.SetTransform(&self.tf) };
    }
    pub fn clip(&self, a: R) { unsafe { self.dc.PushAxisAlignedClip(&a.f(), D2D1_ANTIALIAS_MODE_PER_PRIMITIVE) } }
    pub fn unclip(&self) { unsafe { self.dc.PopAxisAlignedClip() } }
    /// A colour as the current theme shows it.
    pub fn map(&self, c: Col) -> Col {
        let p = &self.pal;
        if *p == GLASS { return c }
        let is = |v: u32| { let k = rgb(v); (c.0 - k.0).abs() < 0.0012 && (c.1 - k.1).abs() < 0.0012 && (c.2 - k.2).abs() < 0.0012 };
        let to = |v: u32, a: f32| { let k = rgb(v); Col(k.0, k.1, k.2, a) };
        if is(0xFFFFFF) { return to(p.ink, if c.3 < 0.31 { c.3 * p.fill } else { c.3 + (1. - c.3) * p.lift }) }
        for (k, v) in [(0x15161A, p.paper), (0x64D2FF, p.acc), (0x0A0F14, p.acc_ink), (0xFF9F0A, p.warm), (0x16120A, p.warm_ink), (0x1A1206, p.warm_ink), (0x34C759, p.ok), (0xFF453A, p.bad), (0xFF6961, p.bad)] { if is(k) { return to(v, c.3) } }
        if is(0xFFD60A) { return if p.light { to(p.warm, c.3) } else { c } }
        if is(0x2A2C33) && p.light { return to(p.paper, c.3) }
        // weather
        for (k, l) in [(0xFFD257, 0xB87400), (0xBFD0FF, 0x5563B8), (0x7CC4FF, 0x1F6FB2), (0xD5DEEA, 0x64707F)] { if is(k) { return if p.mono { to(p.ink, c.3) } else if p.light { to(l, c.3) } else { c } } }
        c
    }
    fn br(&self, c: Col) -> &ID2D1SolidColorBrush { let c = self.map(c); unsafe { self.brush.SetColor(&c.f(self.op)) }; &self.brush }
    /// A filled outline (the body of a panel): a colour, or a picture stretched over `pic`.
    pub fn poly(&self, pts: &[(f32, f32)], c: Col, pic: Option<(&ID2D1Bitmap1, R)>) {
        unsafe {
            let Some(g) = self.path(pts, true) else { return };
            match pic {
                None => self.dc.FillGeometry(&g, self.br(c), None),
                Some((b, a)) => {
                    let sz = b.GetSize();
                    let m = Matrix3x2 { M11: a.w / sz.width, M12: 0., M21: 0., M22: a.h / sz.height, M31: a.x, M32: a.y };
                    let bb = D2D1_BITMAP_BRUSH_PROPERTIES1 { extendModeX: D2D1_EXTEND_MODE_CLAMP, extendModeY: D2D1_EXTEND_MODE_CLAMP, interpolationMode: D2D1_INTERPOLATION_MODE_LINEAR };
                    let p = D2D1_BRUSH_PROPERTIES { opacity: self.op, transform: m };
                    if let Ok(br) = self.dc.CreateBitmapBrush(b, Some(&bb), Some(&p)) { self.dc.FillGeometry(&g, &br, None); }
                }
            }
        }
    }
    pub fn poly_line(&self, pts: &[(f32, f32)], c: Col, w: f32) { unsafe { if let Some(g) = self.path(pts, true) { self.dc.DrawGeometry(&g, self.br(c), w, None); } } }
    unsafe fn path(&self, pts: &[(f32, f32)], close: bool) -> Option<ID2D1PathGeometry1> {
        unsafe {
            let g = self.d2f.CreatePathGeometry().ok()?; let k = g.Open().ok()?;
            let v = |p: (f32, f32)| Vector2 { X: p.0, Y: p.1 };
            k.BeginFigure(v(*pts.first()?), if close { D2D1_FIGURE_BEGIN_FILLED } else { D2D1_FIGURE_BEGIN_HOLLOW });
            for p in &pts[1..] { k.AddLine(v(*p)); }
            k.EndFigure(if close { D2D1_FIGURE_END_CLOSED } else { D2D1_FIGURE_END_OPEN });
            k.Close().ok()?; Some(g)
        }
    }
    /// Separate strokes in one go (the marks of a dial).
    pub fn strokes(&self, l: &[((f32, f32), (f32, f32))], c: Col, w: f32) {
        unsafe {
            let Ok(g) = self.d2f.CreatePathGeometry() else { return }; let Ok(k) = g.Open() else { return };
            for (a, b) in l { k.BeginFigure(Vector2 { X: a.0, Y: a.1 }, D2D1_FIGURE_BEGIN_HOLLOW); k.AddLine(Vector2 { X: b.0, Y: b.1 }); k.EndFigure(D2D1_FIGURE_END_OPEN); }
            if k.Close().is_ok() { self.dc.DrawGeometry(&g, self.br(c), w, &self.round_stroke); }
        }
    }
    pub fn line(&self, a: (f32, f32), b: (f32, f32), c: Col, w: f32) { unsafe { self.dc.DrawLine(Vector2 { X: a.0, Y: a.1 }, Vector2 { X: b.0, Y: b.1 }, self.br(c), w, &self.round_stroke) } }
    /// An open arc, degrees clockwise from the top.
    pub fn arc(&self, x: f32, y: f32, rad: f32, w: f32, a0: f32, a1: f32, c: Col) {
        if a1 - a0 < 0.5 { return }
        let n = ((a1 - a0) / 4.).ceil().max(2.) as i32;
        let p: Vec<(f32, f32)> = (0..=n).map(|i| { let a = (a0 + (a1 - a0) * i as f32 / n as f32).to_radians(); (x + rad * a.sin(), y - rad * a.cos()) }).collect();
        unsafe { if let Some(g) = self.path(&p, false) { self.dc.DrawGeometry(&g, self.br(c), w, &self.round_stroke); } }
    }
    /// A rounded box filled from the top colour to the bottom one.
    pub fn vgrad(&self, a: R, rad: f32, c0: Col, c1: Col) {
        unsafe {
            let (c0, c1) = (self.map(c0), self.map(c1));
            let st = [D2D1_GRADIENT_STOP { position: 0., color: c0.f(self.op) }, D2D1_GRADIENT_STOP { position: 1., color: c1.f(self.op) }];
            let rt: &ID2D1RenderTarget = &self.dc;
            let Ok(gs) = rt.CreateGradientStopCollection(&st, D2D1_GAMMA_2_2, D2D1_EXTEND_MODE_CLAMP) else { return };
            let p = D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES { startPoint: Vector2 { X: a.x, Y: a.y }, endPoint: Vector2 { X: a.x, Y: a.bottom() } };
            let Ok(b) = self.dc.CreateLinearGradientBrush(&p, None, &gs) else { return };
            let rad = (rad * self.round).min(a.h / 2.).min(a.w / 2.).max(0.);
            self.dc.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: a.f(), radiusX: rad, radiusY: rad }, &b);
        }
    }
    /// A soft shadow under a box.
    pub fn shadow(&self, a: R, rad: f32, dy: f32, spread: f32, k: f32) {
        for i in 0..5 { let e = spread * (i as f32 + 0.5) / 5.; self.rrect(r(a.x - e, a.y - e + dy, a.w + 2. * e, a.h + 2. * e), rad + e, Col(0., 0., 0., k * (1. - i as f32 / 5.) / 3.)); }
    }
    pub fn rect(&self, a: R, c: Col) { unsafe { self.dc.FillRectangle(&a.f(), self.br(c)) } }
    pub fn rrect(&self, a: R, rad: f32, c: Col) {
        if c.3 * self.op < 0.002 { return }
        let rad = (rad * self.round).min(a.h / 2.).min(a.w / 2.).max(0.);
        unsafe { self.dc.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: a.f(), radiusX: rad, radiusY: rad }, self.br(c)) }
    }
    pub fn rline(&self, a: R, rad: f32, c: Col, w: f32) {
        let b = a.inset(w / 2.); let rad = (rad * self.round).min(a.h / 2.).min(a.w / 2.).max(w / 2.);
        unsafe { self.dc.DrawRoundedRectangle(&D2D1_ROUNDED_RECT { rect: b.f(), radiusX: rad - w / 2., radiusY: rad - w / 2. }, self.br(c), w, None) }
    }
    pub fn circle(&self, x: f32, y: f32, rad: f32, c: Col) { unsafe { self.dc.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: x, Y: y }, radiusX: rad, radiusY: rad }, self.br(c)) } }
    /// Progress ring, t in 0..1 clockwise from the top
    pub fn ring(&self, x: f32, y: f32, rad: f32, w: f32, t: f32, c: Col, bg: Col) {
        unsafe {
            self.dc.DrawEllipse(&D2D1_ELLIPSE { point: Vector2 { X: x, Y: y }, radiusX: rad, radiusY: rad }, self.br(bg), w, None);
            let t = t.clamp(0., 1.);
            if t < 0.004 { return }
            let Ok(g) = self.d2f.CreatePathGeometry() else { return };
            let Ok(k) = g.Open() else { return };
            let n = (t * 40.).ceil().max(2.) as i32;
            let pt = |i: i32| { let a = t * i as f32 / n as f32 * std::f32::consts::TAU; Vector2 { X: x + rad * a.sin(), Y: y - rad * a.cos() } };
            // smooth arc from short cubic pieces
            let da = t * std::f32::consts::TAU / n as f32;
            let h = 4. / 3. * (da / 4.).tan() * rad;
            k.BeginFigure(pt(0), D2D1_FIGURE_BEGIN_HOLLOW);
            for i in 0..n {
                let (a0, a1) = (da * i as f32, da * (i + 1) as f32);
                let (p0, p1) = (pt(i), pt(i + 1));
                k.AddBezier(&D2D1_BEZIER_SEGMENT { point1: Vector2 { X: p0.X + h * a0.cos(), Y: p0.Y + h * a0.sin() }, point2: Vector2 { X: p1.X - h * a1.cos(), Y: p1.Y - h * a1.sin() }, point3: p1 });
            }
            k.EndFigure(D2D1_FIGURE_END_OPEN);
            if k.Close().is_ok() { self.dc.DrawGeometry(&g, self.br(c), w, &self.round_stroke); }
        }
    }
    /// Vector icon from a 24x24 grid. fill=true also fills the closed outline.
    pub fn icon(&mut self, ic: crate::icons::Icon, cx: f32, cy: f32, size: f32, c: Col, stroke: f32, fill: bool) {
        unsafe {
            let key = (ic.as_ptr() as usize, fill);
            if !self.geoms.contains_key(&key) {
                let Ok(g) = self.d2f.CreatePathGeometry() else { return };
                let Ok(k) = g.Open() else { return };
                let (mut i, mut open) = (0, false);
                let v = |x: f32, y: f32| Vector2 { X: x, Y: y };
                let begin = if fill { D2D1_FIGURE_BEGIN_FILLED } else { D2D1_FIGURE_BEGIN_HOLLOW };
                while i < ic.len() {
                    match ic[i] as i32 {
                        0 => { if open { k.EndFigure(D2D1_FIGURE_END_OPEN) } k.BeginFigure(v(ic[i + 1], ic[i + 2]), begin); open = true; i += 3; }
                        1 => { k.AddLine(v(ic[i + 1], ic[i + 2])); i += 3; }
                        2 => { k.AddBezier(&D2D1_BEZIER_SEGMENT { point1: v(ic[i + 1], ic[i + 2]), point2: v(ic[i + 3], ic[i + 4]), point3: v(ic[i + 5], ic[i + 6]) }); i += 7; }
                        _ => { if open { k.EndFigure(D2D1_FIGURE_END_CLOSED) } open = false; i += 1; }
                    }
                }
                if open { k.EndFigure(D2D1_FIGURE_END_OPEN) }
                if k.Close().is_err() { return }
                self.geoms.insert(key, g);
            }
            let g = &self.geoms[&key];
            let k = size / 24.;
            let o = self.tf;
            let (x, y) = (cx - size / 2., cy - size / 2.);
            let m = Matrix3x2 { M11: o.M11 * k, M12: 0., M21: 0., M22: o.M22 * k, M31: o.M31 + x * o.M11, M32: o.M32 + y * o.M22 };
            self.dc.SetTransform(&m);
            if fill { self.dc.FillGeometry(g, self.br(c), None); }
            self.dc.DrawGeometry(g, self.br(c), stroke / k, &self.round_stroke);
            self.dc.SetTransform(&o);
        }
    }
    pub fn bitmap(&self, w: u32, h: u32, px: &[u8]) -> Option<ID2D1Bitmap1> {
        if w == 0 || h == 0 || px.len() < (w * h * 4) as usize { return None }
        unsafe {
            let bp = D2D1_BITMAP_PROPERTIES1 { pixelFormat: D2D1_PIXEL_FORMAT { format: DXGI_FORMAT_B8G8R8A8_UNORM, alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED }, dpiX: 96., dpiY: 96., ..Default::default() };
            self.dc.CreateBitmap(D2D_SIZE_U { width: w, height: h }, Some(px.as_ptr() as *const _), w * 4, &bp).ok()
        }
    }
    /// cover=true crops to fill, otherwise fits inside
    pub fn image(&self, b: &ID2D1Bitmap1, a: R, rad: f32, cover: bool, op: f32) {
        unsafe {
            let sz = b.GetSize();
            let k = if cover { (a.w / sz.width).max(a.h / sz.height) } else { (a.w / sz.width).min(a.h / sz.height) };
            let (w, h) = (sz.width * k, sz.height * k);
            let o = if cover { a } else { r(a.cx() - w / 2., a.cy() - h / 2., w, h) };
            let m = Matrix3x2 { M11: k, M12: 0., M21: 0., M22: k, M31: a.cx() - w / 2., M32: a.cy() - h / 2. };
            // icons and pictures without rounded corners: the best scaling there is, so they stay sharp
            if rad <= 0. && !cover {
                self.dc.DrawBitmap(b, Some(&o.f()), self.op * op, D2D1_INTERPOLATION_MODE_HIGH_QUALITY_CUBIC, None, None);
                return;
            }
            let bb = D2D1_BITMAP_BRUSH_PROPERTIES1 { extendModeX: D2D1_EXTEND_MODE_CLAMP, extendModeY: D2D1_EXTEND_MODE_CLAMP, interpolationMode: D2D1_INTERPOLATION_MODE_HIGH_QUALITY_CUBIC };
            let p = D2D1_BRUSH_PROPERTIES { opacity: self.op * op, transform: m };
            if let Ok(br) = self.dc.CreateBitmapBrush(b, Some(&bb), Some(&p)) {
                if rad > 0. { let rad = rad * self.round; self.dc.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: o.f(), radiusX: rad, radiusY: rad }, &br); }
                else { self.dc.FillRectangle(&o.f(), &br); }
            }
        }
    }
    pub fn stretch(&self, b: &ID2D1Bitmap1, a: R) { unsafe { self.dc.DrawBitmap(b, Some(&a.f()), self.op, D2D1_INTERPOLATION_MODE_LINEAR, None, None) } }
    fn fmt(&mut self, f: F, size: f32) -> Option<IDWriteTextFormat> {
        let ft = self.fonts_now; let size = size * if f == F::Disp { ft.kd } else { ft.k };
        let key = (f, (size * 8.) as u32, ft.id);
        if let Some(x) = self.fmts.get(&key) { return Some(x.clone()) }
        unsafe {
            let (n, wt) = if self.fonts.is_some() {
                (ft.fam[match f { F::Reg => 0, F::Med => 1, F::Semi => 2, F::Disp => 3, F::X => 4 }], DWRITE_FONT_WEIGHT_NORMAL)
            } else {
                ("Segoe UI", match f { F::Reg => DWRITE_FONT_WEIGHT_NORMAL, F::Med => DWRITE_FONT_WEIGHT_MEDIUM, _ => DWRITE_FONT_WEIGHT_SEMI_BOLD })
            };
            let n: Vec<u16> = n.encode_utf16().chain(Some(0)).collect();
            let t = self.dw.CreateTextFormat(PCWSTR(n.as_ptr()), self.fonts.as_ref(), wt, DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_STRETCH_NORMAL, size, w!("ru-ru")).ok()?;
            self.fmts.insert(key, t.clone());
            Some(t)
        }
    }
    pub fn layout(&mut self, s: &str, f: F, size: f32, w: f32, h: f32, al: Al, wrap: bool) -> Option<IDWriteTextLayout> {
        use std::hash::{Hash, Hasher};
        let mut hs = std::collections::hash_map::DefaultHasher::new();
        s.hash(&mut hs);
        let key = (hs.finish(), f, (size * 8.) as u32, (w * 4.) as u32, (h * 4.) as u32, al, wrap, self.fonts_now.id);
        let fr = self.frame;
        if let Some(l) = self.layouts.get_mut(&key) { l.1 = fr; return Some(l.0.clone()) }
        let t = self.fmt(f, size)?;
        unsafe {
            let u: Vec<u16> = s.encode_utf16().collect();
            let l = self.dw.CreateTextLayout(&u, &t, w.max(1.), h.max(1.)).ok()?;
            let _ = l.SetWordWrapping(if wrap { DWRITE_WORD_WRAPPING_WRAP } else { DWRITE_WORD_WRAPPING_NO_WRAP });
            let _ = l.SetTextAlignment(match al { Al::L => DWRITE_TEXT_ALIGNMENT_LEADING, Al::C => DWRITE_TEXT_ALIGNMENT_CENTER, Al::R => DWRITE_TEXT_ALIGNMENT_TRAILING });
            let _ = l.SetParagraphAlignment(if wrap { DWRITE_PARAGRAPH_ALIGNMENT_NEAR } else { DWRITE_PARAGRAPH_ALIGNMENT_CENTER });
            if let Ok(e) = self.dw.CreateEllipsisTrimmingSign(&t) {
                let _ = l.SetTrimming(&DWRITE_TRIMMING { granularity: DWRITE_TRIMMING_GRANULARITY_CHARACTER, delimiter: 0, delimiterCount: 0 }, &e);
            }
            self.layouts.insert(key, (l.clone(), fr));
            Some(l)
        }
    }
    /// Single line is centred vertically in the rect; wrapped text starts at the top.
    pub fn text(&mut self, s: &str, a: R, f: F, size: f32, c: Col, al: Al) { self.text2(s, a, f, size, c, al, false) }
    pub fn text2(&mut self, s: &str, a: R, f: F, size: f32, c: Col, al: Al, wrap: bool) {
        if c.3 * self.op < 0.004 || s.is_empty() { return }
        if let Some(l) = self.layout(s, f, size, a.w, a.h, al, wrap) {
            unsafe { self.dc.DrawTextLayout(Vector2 { X: a.x, Y: a.y }, &l, self.br(c), if wrap { D2D1_DRAW_TEXT_OPTIONS_CLIP } else { D2D1_DRAW_TEXT_OPTIONS_NONE } | D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT); }
        }
    }
    /// Text by its baseline, the way drawings give it. `x` is the left edge, the middle or the right edge, by `al`.
    pub fn at(&mut self, s: &str, x: f32, base: f32, w: f32, f: F, size: f32, c: Col, al: Al) {
        let key = (f, (size * 8.) as u32, self.fonts_now.id);
        let (lh, bl) = match self.bases.get(&key) { Some(v) => *v, None => {
            let mut v = (size * 1.2, size * 0.93);
            if let Some(l) = self.layout("Hg", f, size, 400., size * 2., Al::L, false) { unsafe { let mut m = [DWRITE_LINE_METRICS::default(); 1]; let mut n = 0; if l.GetLineMetrics(Some(&mut m), &mut n).is_ok() && m[0].height > 0. { v = (m[0].height, m[0].baseline); } } }
            self.bases.insert(key, v); v } };
        let h = size * 2.; let y = base - bl - (h - lh) / 2.;
        let x = match al { Al::L => x, Al::C => x - w / 2., Al::R => x - w };
        self.text(s, r(x, y, w, h), f, size, c, al);
    }
    /// A line with letters set closer (or wider) by `ls` of the size; gives its width.
    pub fn trk(&mut self, s: &str, x: f32, base: f32, f: F, size: f32, ls: f32, c: Col, al: Al) -> f32 {
        let v: Vec<(String, f32)> = s.chars().map(|ch| { let t = ch.to_string(); let w = self.width(&t, f, size); (t, w) }).collect();
        let tw: f32 = v.iter().map(|x| x.1 + ls * size).sum::<f32>() - ls * size;
        let mut x = match al { Al::L => x, Al::C => x - tw / 2., Al::R => x - tw };
        for (t, w) in v { self.at(&t, x, base, w + size, f, size, c, Al::L); x += w + ls * size; }
        tw
    }
    unsafe fn stops(&self, st: &[(f32, Col)]) -> Option<ID2D1GradientStopCollection> {
        let v: Vec<_> = st.iter().map(|(p, c)| D2D1_GRADIENT_STOP { position: *p, color: self.map(*c).f(self.op) }).collect();
        let rt: &ID2D1RenderTarget = &self.dc; unsafe { rt.CreateGradientStopCollection(&v, D2D1_GAMMA_2_2, D2D1_EXTEND_MODE_CLAMP).ok() }
    }
    /// A circle filled with light from the point (cx, cy) spreading over `rr`.
    pub fn rgrad(&self, x: f32, y: f32, rad: f32, cx: f32, cy: f32, rr: f32, st: &[(f32, Col)]) {
        unsafe {
            let Some(gs) = self.stops(st) else { return };
            let p = D2D1_RADIAL_GRADIENT_BRUSH_PROPERTIES { center: Vector2 { X: cx, Y: cy }, gradientOriginOffset: Vector2 { X: 0., Y: 0. }, radiusX: rr, radiusY: rr };
            if let Ok(b) = self.dc.CreateRadialGradientBrush(&p, None, &gs) { self.dc.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: x, Y: y }, radiusX: rad, radiusY: rad }, &b); }
        }
    }
    /// A rounded box (radius as is) filled along the line from `a` to `b`.
    pub fn lgrad(&self, q: R, rad: f32, a: (f32, f32), b: (f32, f32), st: &[(f32, Col)]) {
        unsafe {
            let Some(gs) = self.stops(st) else { return };
            let p = D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES { startPoint: Vector2 { X: a.0, Y: a.1 }, endPoint: Vector2 { X: b.0, Y: b.1 } };
            let rad = rad.min(q.h / 2.).min(q.w / 2.);
            if let Ok(br) = self.dc.CreateLinearGradientBrush(&p, None, &gs) { self.dc.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: q.f(), radiusX: rad, radiusY: rad }, &br); }
        }
    }
    /// A circle's edge drawn with a gradient from its top left to its bottom right (a metal rim).
    pub fn rim(&self, x: f32, y: f32, rad: f32, w: f32, st: &[(f32, Col)]) {
        unsafe {
            let Some(gs) = self.stops(st) else { return };
            let p = D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES { startPoint: Vector2 { X: x - rad, Y: y - rad }, endPoint: Vector2 { X: x + rad, Y: y + rad } };
            if let Ok(br) = self.dc.CreateLinearGradientBrush(&p, None, &gs) { self.dc.DrawEllipse(&D2D1_ELLIPSE { point: Vector2 { X: x, Y: y }, radiusX: rad, radiusY: rad }, &br, w, None); }
        }
    }
    /// Drawing into a picture of its own, between frames: `s` pixels to a unit.
    pub fn off_begin(&mut self, w: u32, h: u32, s: f32) -> Option<(ID2D1Bitmap1, f32)> {
        unsafe {
            let bp = D2D1_BITMAP_PROPERTIES1 { pixelFormat: D2D1_PIXEL_FORMAT { format: DXGI_FORMAT_B8G8R8A8_UNORM, alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED }, dpiX: 96., dpiY: 96., bitmapOptions: D2D1_BITMAP_OPTIONS_TARGET, ..Default::default() };
            let b = self.dc.CreateBitmap(D2D_SIZE_U { width: w, height: h }, None, 0, &bp).ok()?;
            self.dc.SetTarget(&b); self.dc.BeginDraw(); self.dc.SetTransform(&Matrix3x2 { M11: 1., M12: 0., M21: 0., M22: 1., M31: 0., M32: 0. }); self.dc.Clear(Some(&D2D1_COLOR_F { r: 0., g: 0., b: 0., a: 0. }));
            let old = self.s; self.s = s; self.xf(1., 0., 0., 0., 0.); self.op = 1.; Some((b, old))
        }
    }
    pub fn off_end(&mut self, old: f32) -> bool { self.s = old; unsafe { let ok = self.dc.EndDraw(None, None).is_ok(); self.dc.SetTarget(None); ok } }
    /// Height of `s` wrapped to `w`.
    pub fn text_h(&mut self, s: &str, f: F, size: f32, w: f32) -> f32 {
        let Some(l) = self.layout(s, f, size, w, 4000., Al::L, true) else { return 0. };
        unsafe { let mut m = DWRITE_TEXT_METRICS::default(); let _ = l.GetMetrics(&mut m); m.height }
    }
    pub fn width(&mut self, s: &str, f: F, size: f32) -> f32 {
        let Some(l) = self.layout(s, f, size, 2000., 40., Al::L, false) else { return 0. };
        unsafe { let mut m = DWRITE_TEXT_METRICS::default(); let _ = l.GetMetrics(&mut m); m.widthIncludingTrailingWhitespace }
    }

    // ---- text editing: where a caret sits, which letter is under the mouse, what a selection covers ----
    // Single lines are measured on the same layout `width` uses; wrapped text on the one `text2` draws at (w, 4000).
    fn edit_layout(&mut self, s: &str, f: F, size: f32, w: f32, wrap: bool) -> Option<IDWriteTextLayout> {
        if wrap { self.layout(s, f, size, w, 4000., Al::L, true) } else { self.layout(s, f, size, 2000., 40., Al::L, false) }
    }
    /// The UTF-16 position nearest to (x, y), measured from the text's top left.
    pub fn hit_pos(&mut self, s: &str, f: F, size: f32, w: f32, wrap: bool, x: f32, y: f32) -> usize {
        if s.is_empty() { return 0 }
        let Some(l) = self.edit_layout(s, f, size, w, wrap) else { return 0 };
        let yy = if wrap { y } else { 20. };
        unsafe {
            let (mut tr, mut ins) = (windows_core::BOOL(0), windows_core::BOOL(0)); let mut m = DWRITE_HIT_TEST_METRICS::default();
            if l.HitTestPoint(x, yy, &mut tr, &mut ins, &mut m).is_ok() { return m.textPosition as usize + if tr.as_bool() { m.length as usize } else { 0 } }
        }
        // no hit-testing in this DirectWrite (Wine): measure the letters ourselves
        let lines = self.fb_lines(s, f, size, w, wrap);
        let lh = self.fb_lh(f, size);
        let k = if wrap { ((y / lh).floor().max(0.) as usize).min(lines.len() - 1) } else { 0 };
        let (a, b) = lines[k];
        let chars: Vec<char> = s.chars().collect();
        let (mut best, mut bd) = (a, f32::MAX);
        for i in a..=b {
            let px: String = chars[a..i].iter().collect();
            let d = (self.width(&px, f, size) - x).abs();
            if d < bd { bd = d; best = i; }
        }
        chars[..best].iter().map(|c| c.len_utf16()).sum()
    }
    fn fb_lh(&mut self, f: F, size: f32) -> f32 { self.text_h("Ag", f, size, 1000.).max(size) }
    /// Lines as (first char, end char), breaking at spaces like DirectWrite would, and at line breaks.
    fn fb_lines(&mut self, s: &str, f: F, size: f32, w: f32, wrap: bool) -> Vec<(usize, usize)> {
        let c: Vec<char> = s.chars().collect();
        if !wrap { return vec![(0, c.len())] }
        let mut out = vec![]; let mut st = 0; let mut i = 0; let mut last_sp = None;
        while i < c.len() {
            if c[i] == '\n' { out.push((st, i)); st = i + 1; i += 1; last_sp = None; continue }
            if c[i] == ' ' { last_sp = Some(i); }
            let seg: String = c[st..=i].iter().collect();
            if self.width(seg.trim_end(), f, size) > w && i > st {
                let br = last_sp.filter(|&k| k > st).map(|k| k + 1).unwrap_or(i);
                out.push((st, br)); st = br; last_sp = None; i = br; continue
            }
            i += 1;
        }
        out.push((st, c.len()));
        out
    }
    /// Caret place for UTF-16 position `p`: x, top, line height.
    pub fn pos_xy(&mut self, s: &str, f: F, size: f32, w: f32, wrap: bool, p: usize) -> (f32, f32, f32) {
        let n = s.encode_utf16().count();
        if n == 0 { return (0., 0., size * 1.33) }
        let Some(l) = self.edit_layout(s, f, size, w, wrap) else { return (0., 0., size * 1.33) };
        unsafe {
            let (mut x, mut y) = (0f32, 0f32); let mut m = DWRITE_HIT_TEST_METRICS::default();
            let r = if p >= n { l.HitTestTextPosition((n - 1) as u32, true, &mut x, &mut y, &mut m) } else { l.HitTestTextPosition(p as u32, false, &mut x, &mut y, &mut m) };
            if r.is_err() {
                let lines = self.fb_lines(s, f, size, w, wrap); let lh = self.fb_lh(f, size);
                let chars: Vec<char> = s.chars().collect();
                let cp = { let mut u = 0; let mut k = 0; for ch in &chars { if u >= p { break } u += ch.len_utf16(); k += 1; } k };
                let li = lines.iter().rposition(|&(a, _)| a <= cp).unwrap_or(0);
                let px: String = chars[lines[li].0..cp.max(lines[li].0)].iter().collect();
                let y = if wrap { li as f32 * lh } else { 0. };
                return (self.width(&px, f, size), y, lh)
            }
            // a caret after a line break belongs at the start of the next line
            if p >= n && s.ends_with('\n') { return (0., m.top + m.height, m.height) }
            (x, m.top, m.height)
        }
    }
    /// The boxes a selection of UTF-16 positions a..b covers, relative to the text's top left.
    pub fn range_rects(&mut self, s: &str, f: F, size: f32, w: f32, wrap: bool, a: usize, b: usize) -> Vec<R> {
        if b <= a || s.is_empty() { return vec![] }
        let Some(l) = self.edit_layout(s, f, size, w, wrap) else { return vec![] };
        unsafe {
            let mut v = vec![DWRITE_HIT_TEST_METRICS::default(); 64]; let mut n = 0u32;
            if l.HitTestTextRange(a as u32, (b - a) as u32, 0., 0., Some(&mut v), &mut n).is_err() {
                // measured by hand: one box per line the selection touches
                let lines = self.fb_lines(s, f, size, w, wrap); let lh = self.fb_lh(f, size);
                let chars: Vec<char> = s.chars().collect();
                let to_c = |p: usize| { let mut u = 0; let mut k = 0; for ch in &chars { if u >= p { break } u += ch.len_utf16(); k += 1; } k };
                let (ca, cb) = (to_c(a), to_c(b));
                let mut out = vec![];
                for (li, &(la, lb)) in lines.iter().enumerate() {
                    let (x0, x1) = (ca.max(la), cb.min(lb)); if x0 >= x1 { continue }
                    let w0 = { let t: String = chars[la..x0].iter().collect(); self.width(&t, f, size) };
                    let w1 = { let t: String = chars[la..x1].iter().collect(); self.width(&t, f, size) };
                    out.push(R { x: w0, y: if wrap { li as f32 * lh } else { 0. }, w: (w1 - w0).max(3.), h: lh });
                }
                return out
            }
            v.truncate(n as usize);
            v.iter().map(|m| R { x: m.left, y: m.top, w: m.width.max(3.), h: m.height }).collect()
        }
    }

    /// Read the rendered frame back as RGBA-premultiplied rows (used by the self-check mode).
    pub fn readback(&self) -> Result<Vec<u8>> {
        unsafe {
            let mut d = D3D11_TEXTURE2D_DESC::default();
            self.tex.GetDesc(&mut d);
            d.Usage = D3D11_USAGE_STAGING; d.BindFlags = 0; d.MiscFlags = 0; d.CPUAccessFlags = D3D11_CPU_ACCESS_READ.0 as u32;
            let mut t = None; self.dev.CreateTexture2D(&d, None, Some(&mut t))?; let t = t.unwrap();
            self.ctx.CopyResource(&t, &self.tex);
            let mut m = D3D11_MAPPED_SUBRESOURCE::default();
            self.ctx.Map(&t, 0, D3D11_MAP_READ, 0, Some(&mut m))?;
            let mut o = Vec::with_capacity((self.w * self.h * 4) as usize);
            for y in 0..self.h { o.extend_from_slice(std::slice::from_raw_parts((m.pData as *const u8).add((y * m.RowPitch) as usize), (self.w * 4) as usize)); }
            self.ctx.Unmap(&t, 0);
            Ok(o)
        }
    }
    pub fn set_backdrop_pixels(&mut self, w: u32, h: u32, px: &[u8]) -> Result<()> {
        unsafe {
            let d = D3D11_TEXTURE2D_DESC { Width: w, Height: h, MipLevels: 1, ArraySize: 1, Format: DXGI_FORMAT_B8G8R8A8_UNORM, SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
                Usage: D3D11_USAGE_DEFAULT, BindFlags: D3D11_BIND_SHADER_RESOURCE.0 as u32, ..Default::default() };
            let i = D3D11_SUBRESOURCE_DATA { pSysMem: px.as_ptr() as *const _, SysMemPitch: w * 4, SysMemSlicePitch: 0 };
            let mut t = None; self.dev.CreateTexture2D(&d, Some(&i), Some(&mut t))?;
            let mut s = None; self.dev.CreateShaderResourceView(&t.unwrap(), None, Some(&mut s))?;
            self.backdrop = s;
            Ok(())
        }
    }
    pub fn open_shared(&mut self, h: isize) -> Result<()> {
        unsafe {
            let mut t: Option<ID3D11Texture2D> = None;
            self.dev.OpenSharedResource(HANDLE(h as *mut _), &mut t)?;
            let mut s = None; self.dev.CreateShaderResourceView(&t.unwrap(), None, Some(&mut s))?;
            self.backdrop = s;
            Ok(())
        }
    }
}

unsafe fn load_fonts(dw: &IDWriteFactory) -> Result<(IDWriteFontCollection, IDWriteInMemoryFontFileLoader)> {
    let f: IDWriteFactory5 = dw.cast()?;
    let l = f.CreateInMemoryFontFileLoader()?;
    f.RegisterFontFileLoader(&l)?;
    let b: IDWriteFontSetBuilder1 = f.CreateFontSetBuilder()?;
    for d in [&include_bytes!("../assets/OsR.otf")[..], include_bytes!("../assets/OsM.otf"), include_bytes!("../assets/OsS.otf"), include_bytes!("../assets/OsD.otf")].into_iter().chain(EXTRA_FONTS.get().map(|x| x.iter().copied()).into_iter().flatten()) {
        let ff = l.CreateInMemoryFontFileReference(&f, d.as_ptr() as *const _, d.len() as u32, None)?;
        b.AddFontFile(&ff)?;
    }
    let set = b.CreateFontSet()?;
    let c = f.CreateFontCollectionFromFontSet(&set)?;
    Ok((c.cast()?, l))
}
