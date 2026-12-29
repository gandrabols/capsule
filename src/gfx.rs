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

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub enum F { Reg, Med, Semi, Disp }
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub enum Al { L, C, R }

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct Glass {
    pub win: [f32; 4], pub r0: [f32; 4], pub r1: [f32; 4], pub tint: [f32; 4],
    pub accent: [f32; 4], pub p: [f32; 4], pub q: [f32; 4], pub quad: [f32; 4], pub dens: [f32; 4],
    pub bump: [[f32; 4]; 12], pub nb: [f32; 4],
    pub mo: [f32; 4], pub mo2: [f32; 4], pub mo3: [f32; 4],
    pub lay: [f32; 4], pub wv: [f32; 4], pub wv2: [f32; 4], pub wv3: [f32; 4],
}

/// A card, a button or a field cut from its own piece of glass; `lens` ones are clear drops that lie on top of everything.
#[repr(C)]
#[derive(Clone, Copy, Default)]
struct PaneCb { quad: [f32; 4], r0: [f32; 4], k: [f32; 4], c: [f32; 4], clip: [f32; 4], e: [f32; 4] }
/// What a pane is: a card or a button under what is written on it, a clear drop over it, a ball with liquid around it.
#[derive(Clone, Copy, PartialEq)]
enum Kind { Pane = 3, Drop = 4, Ball = 7 }
/// The liquid in a glass ball: how full it is (0..1), how its surface leans, how high its ripples are and where they are now, a pointer over it.
#[derive(Clone, Copy, Default)]
pub struct Liquid { pub fill: f32, pub lean: f32, pub stir: f32, pub phase: f32, pub hover: f32, pub glow: f32 }
/// The inside of the ball against its outside, and how high a full one is filled.
pub const BALL: f32 = 0.945;
pub const BRIM: f32 = 0.84;
/// How much the ball is seen from above: the cosine of it.
pub const BALL_COS: f32 = 0.956;
/// How much the pieces of glass stand out from the panel they lie on: their light, shadow and fill.
const SOFT: f32 = 0.7;
/// How a pane is cut: bevel and bending in DIPs, shadow, rim, raised (+1) or carved in (-1), glare.
#[derive(Clone, Copy)]
pub struct Cut { pub bevel: f32, pub bend: f32, pub shadow: f32, pub rim: f32, pub up: f32, pub glare: f32 }
pub const CARD: Cut = Cut { bevel: 15., bend: 20., shadow: 0.20, rim: 0.85, up: 1., glare: 0.045 };
pub const KEY: Cut = Cut { bevel: 9., bend: 12., shadow: 0.16, rim: 0.80, up: 1., glare: 0.05 };
pub const WELL: Cut = Cut { bevel: 7., bend: 8., shadow: 0., rim: 0.62, up: -1., glare: 0. };
pub const DROP: Cut = Cut { bevel: 9., bend: 9., shadow: 0.26, rim: 0.85, up: 1., glare: 0.05 };

/// The textures the open panel is put together from.
struct Layer { bmp: ID2D1Bitmap1, tex: ID3D11Texture2D, rtv: ID3D11RenderTargetView, srv: ID3D11ShaderResourceView }
struct Layers { draw: Layer, now: Layer, old: Layer, spare: Layer }

type LKey = (u64, F, u32, u32, u32, Al, bool);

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
    round: ID2D1StrokeStyle,
    dw: IDWriteFactory,
    fonts: Option<IDWriteFontCollection>,
    _loader: Option<IDWriteInMemoryFontFileLoader>,
    fmts: HashMap<(F, u32), IDWriteTextFormat>,
    layouts: HashMap<LKey, (IDWriteTextLayout, u64)>,
    geoms: HashMap<(usize, bool), ID2D1PathGeometry1>,
    frame: u64,
    pub op: f32,
    tf: Matrix3x2,
    sh: [Option<ID3D11PixelShader>; 8],
    vs: [Option<ID3D11VertexShader>; 3],
    cb: ID3D11Buffer, cbk: ID3D11Buffer,
    layers: Option<Layers>, glass: Glass,
    /// the panel is being drawn in layers: panes are real glass
    pub layered: bool,
    panes: std::cell::RefCell<Vec<(PaneCb, Kind)>>, clips: std::cell::RefCell<Vec<[f32; 4]>>,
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
            // while a shader is being worked on, it is read from a folder instead of being built in
            #[cfg(feature = "diag")] let ball = std::env::var("CAP_BALL").ok().and_then(|f| std::fs::read(f).ok()).unwrap_or(include_bytes!("../assets/ps_ball.cso").to_vec());
            #[cfg(not(feature = "diag"))] let ball = include_bytes!("../assets/ps_ball.cso");
            let vs = [vs(include_bytes!("../assets/vs_full.cso"))?, vs(include_bytes!("../assets/vs_quad.cso"))?, vs(include_bytes!("../assets/vs_pane.cso"))?];
            let sh = [ps(include_bytes!("../assets/ps_down.cso"))?, ps(include_bytes!("../assets/ps_up.cso"))?, ps(include_bytes!("../assets/ps_glass.cso"))?,
                ps(include_bytes!("../assets/ps_pane.cso"))?, ps(include_bytes!("../assets/ps_lens.cso"))?, ps(include_bytes!("../assets/ps_copy.cso"))?, ps(include_bytes!("../assets/ps_mix.cso"))?, ps(&ball[..])?];
            let bd = D3D11_BUFFER_DESC { ByteWidth: std::mem::size_of::<Glass>() as u32, Usage: D3D11_USAGE_DEFAULT, BindFlags: D3D11_BIND_CONSTANT_BUFFER.0 as u32, ..Default::default() };
            let mut cb = None; dev.CreateBuffer(&bd, None, Some(&mut cb))?;
            let bd = D3D11_BUFFER_DESC { ByteWidth: std::mem::size_of::<PaneCb>() as u32, Usage: D3D11_USAGE_DEFAULT, BindFlags: D3D11_BIND_CONSTANT_BUFFER.0 as u32, ..Default::default() };
            let mut cbk = None; dev.CreateBuffer(&bd, None, Some(&mut cbk))?;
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
                dev, ctx, w, h, s, swap, wait, _dcomp: dcomp, tex, rtv: rtv.unwrap(), d2f, dc, target, brush, round, dw, fonts, _loader: loader, fmts: HashMap::new(), layouts: HashMap::new(),
                geoms: HashMap::new(), frame: 0, op: 1., tf: Matrix3x2::identity(), sh, vs, cb: cb.unwrap(), cbk: cbk.unwrap(), layers: None, glass: Glass::default(), layered: false, panes: Default::default(), clips: Default::default(), samp: samp.unwrap(), ras: ras.unwrap(), blend, backdrop: None,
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
        c.VSSetConstantBuffers(0, Some(&[Some(self.cb.clone()), Some(self.cbk.clone())]));
        c.PSSetConstantBuffers(0, Some(&[Some(self.cb.clone()), Some(self.cbk.clone())]));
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
        self.frame += 1; self.layered = false; self.panes.borrow_mut().clear(); self.clips.borrow_mut().clear();
        unsafe {
            let c = &self.ctx;
            self.states();
            c.PSSetShaderResources(0, Some(&[None, None, None, None]));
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
    unsafe fn layer(&self) -> Result<Layer> {
        let d = D3D11_TEXTURE2D_DESC { Width: self.w, Height: self.h, MipLevels: 1, ArraySize: 1, Format: DXGI_FORMAT_B8G8R8A8_UNORM, SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
            Usage: D3D11_USAGE_DEFAULT, BindFlags: (D3D11_BIND_RENDER_TARGET.0 | D3D11_BIND_SHADER_RESOURCE.0) as u32, ..Default::default() };
        let (mut t, mut rtv, mut srv) = (None, None, None);
        self.dev.CreateTexture2D(&d, None, Some(&mut t))?; let tex = t.unwrap();
        self.dev.CreateRenderTargetView(&tex, None, Some(&mut rtv))?; self.dev.CreateShaderResourceView(&tex, None, Some(&mut srv))?;
        let bp = D2D1_BITMAP_PROPERTIES1 { pixelFormat: D2D1_PIXEL_FORMAT { format: DXGI_FORMAT_B8G8R8A8_UNORM, alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED }, dpiX: 96., dpiY: 96.,
            bitmapOptions: D2D1_BITMAP_OPTIONS_TARGET | D2D1_BITMAP_OPTIONS_CANNOT_DRAW, colorContext: std::mem::ManuallyDrop::new(None) };
        let surf: IDXGISurface = tex.cast()?; let bmp = self.dc.CreateBitmapFromDxgiSurface(&surf, Some(&bp))?;
        Ok(Layer { bmp, tex, rtv: rtv.unwrap(), srv: srv.unwrap() })
    }
    /// The open panel: what lies on the glass is drawn into its own texture first, so the glass can bend it and the panes under it are real.
    pub fn begin_layers(&mut self, g: &Glass) {
        if self.layers.is_none() {
            let l = unsafe { (|| -> Result<Layers> { Ok(Layers { draw: self.layer()?, now: self.layer()?, old: self.layer()?, spare: self.layer()? }) })() };
            match l { Ok(l) => self.layers = Some(l), Err(_) => return self.begin(g) }
        }
        self.frame += 1; self.layered = true; self.glass = *g; self.glass.lay[0] = 1.;
        self.panes.borrow_mut().clear(); self.clips.borrow_mut().clear();
        unsafe {
            self.dc.SetTarget(&self.layers.as_ref().unwrap().draw.bmp);
            self.dc.BeginDraw(); self.dc.SetTransform(&Matrix3x2::identity()); self.dc.Clear(Some(&D2D1_COLOR_F::default()));
        }
        self.xf(1., 0., 0., 0., 0.); self.op = 1.;
        if self.frame % 256 == 0 { let f = self.frame; self.layouts.retain(|_, v| v.1 + 256 > f); }
    }
    /// Keep what the last frame showed as the old side of a wave. `mid`: a wave was still running, the new one starts on top of it.
    pub fn keep(&mut self, mid: bool) -> bool {
        if !self.layered { return false }
        let Some(l) = &mut self.layers else { return false };
        if !mid { std::mem::swap(&mut l.now, &mut l.old); return true }
        if self.glass.lay[1] < 0.5 { return true } // the wave has not shown a frame yet: the old side is still right
        let g = self.glass;
        let l = self.layers.as_ref().unwrap();
        unsafe {
            self.states(); let c = &self.ctx;
            c.UpdateSubresource(&self.cb, 0, None, &g as *const _ as *const _, 0, 0);
            self.whole(&l.spare, 6, [None, None, Some(l.now.srv.clone()), Some(l.old.srv.clone())], true);
            c.OMSetRenderTargets(None, None);
        }
        let l = self.layers.as_mut().unwrap(); std::mem::swap(&mut l.spare, &mut l.old); true
    }
    /// Let go of the textures of the open panel: the pill has no use for them.
    pub fn drop_layers(&mut self) { if self.layers.is_some() && !self.layered { self.layers = None; } }
    unsafe fn target(&self, rtv: &ID3D11RenderTargetView, clear: bool) {
        let c = &self.ctx;
        c.PSSetShaderResources(0, Some(&[None, None, None, None]));
        c.OMSetRenderTargets(Some(&[Some(rtv.clone())]), None);
        if clear { c.ClearRenderTargetView(rtv, &[0., 0., 0., 0.]); }
        c.RSSetViewports(Some(&[D3D11_VIEWPORT { TopLeftX: 0., TopLeftY: 0., Width: self.w as f32, Height: self.h as f32, MinDepth: 0., MaxDepth: 1. }]));
    }
    unsafe fn whole(&self, to: &Layer, ps: usize, tex: [Option<ID3D11ShaderResourceView>; 4], clear: bool) {
        self.target(&to.rtv, clear); let c = &self.ctx;
        c.IASetPrimitiveTopology(D3D_PRIMITIVE_TOPOLOGY_TRIANGLELIST);
        c.VSSetShader(self.vs[0].as_ref(), None); c.PSSetShader(self.sh[ps].as_ref(), None);
        c.PSSetShaderResources(0, Some(&tex)); c.Draw(3, 0);
    }
    /// Panes, then what was drawn, then the drops; and all of it into the glass.
    unsafe fn compose(&self) {
        let Some(l) = &self.layers else { return };
        let c = &self.ctx; self.states();
        let g = &self.glass; c.UpdateSubresource(&self.cb, 0, None, g as *const _ as *const _, 0, 0);
        let back = [Some(self.light.srv.clone()), Some(self.up[0].srv.clone())];
        let panes = self.panes.borrow();
        let put = |over: bool, under: Option<ID3D11ShaderResourceView>| {
            c.IASetPrimitiveTopology(D3D_PRIMITIVE_TOPOLOGY_TRIANGLESTRIP);
            c.VSSetShader(self.vs[2].as_ref(), None);
            c.PSSetShaderResources(0, Some(&[back[0].clone(), back[1].clone(), under, None]));
            let mut now = 0;
            for p in panes.iter().filter(|p| (p.1 != Kind::Pane) == over) {
                if now != p.1 as usize { now = p.1 as usize; c.PSSetShader(self.sh[now].as_ref(), None); }
                c.UpdateSubresource(&self.cbk, 0, None, &p.0 as *const _ as *const _, 0, 0); c.Draw(4, 0);
            }
        };
        self.target(&l.now.rtv, true);
        c.OMSetBlendState(self.blend.as_ref(), None, 0xffffffff);
        put(false, None);
        self.whole(&l.now, 5, [None, None, Some(l.draw.srv.clone()), None], false);
        if panes.iter().any(|p| p.1 != Kind::Pane) {
            c.OMSetRenderTargets(None, None);
            c.CopyResource(&l.spare.tex, &l.now.tex);
            self.target(&l.now.rtv, false);
            put(true, Some(l.spare.srv.clone()));
        }
        c.OMSetBlendState(None, None, 0xffffffff);
        self.target(&self.rtv, true);
        c.IASetPrimitiveTopology(D3D_PRIMITIVE_TOPOLOGY_TRIANGLESTRIP);
        c.VSSetShader(self.vs[1].as_ref(), None); c.PSSetShader(self.sh[2].as_ref(), None);
        c.PSSetShaderResources(0, Some(&[back[0].clone(), back[1].clone(), Some(l.now.srv.clone()), Some(l.old.srv.clone())]));
        c.Draw(4, 0);
        c.PSSetShaderResources(0, Some(&[None, None, None, None]));
        c.OMSetRenderTargets(None, None);
    }
    fn pane(&self, a: R, rad: f32, c: Col, k: Cut, kind: Kind) {
        if self.op < 0.004 || a.w < 1. || a.h < 1. { return }
        let (m, s) = (self.tf.M11, self.s);
        let (x, y, w, h) = (a.x * m + self.tf.M31, a.y * m + self.tf.M32, a.w * m, a.h * m);
        let rad = (rad * m).min(w / 2.).min(h / 2.); let pad = 22. * s;
        let clip = self.clips.borrow().last().copied().unwrap_or([0., 0., self.w as f32, self.h as f32]);
        let q = [(x - pad).max(clip[0]), (y - pad).max(clip[1]), (x + w + pad).min(clip[2]), (y + h + pad).min(clip[3])];
        if q[2] <= q[0] || q[3] <= q[1] { return }
        self.panes.borrow_mut().push((PaneCb { quad: q, r0: [x + w / 2., y + h / 2., w / 2., h / 2.], k: [rad, (k.bevel * s).min(h * 0.46).min(w * 0.46), k.bend * s, self.op.min(1.)],
            // a colour that says something (a green switch, the orange "start") keeps its strength
            c: [c.0, c.1, c.2, if c.3 < 0.5 { c.3 * SOFT } else { c.3 }], clip, e: [k.shadow * SOFT, k.rim * SOFT, k.up, k.glare * SOFT] }, kind));
    }
    /// A raised or carved piece of glass. Off the layered panel (the pill, the box) it is a plain shape.
    pub fn glass(&self, a: R, rad: f32, c: Col, k: Cut) {
        if self.layered { self.pane(a, rad, c, k, Kind::Pane) } else { self.rrect(a, rad, c) }
    }
    /// A round piece of glass.
    pub fn orb(&self, x: f32, y: f32, rad: f32, c: Col, k: Cut) { if self.layered { self.pane(r(x - rad, y - rad, rad * 2., rad * 2.), rad, c, k, Kind::Pane) } else { self.circle(x, y, rad, c) } }
    /// A clear drop over what is already drawn: it bends what is under it.
    pub fn drop(&self, a: R, rad: f32, c: Col, k: Cut) {
        if self.layered { self.pane(a, rad, c, k, Kind::Drop) } else { self.rrect(a, rad, c) }
    }
    /// A ball of glass with liquid in it. What is already drawn in the middle of it stands inside: the liquid colours it and bends it.
    pub fn ball(&self, x: f32, y: f32, rad: f32, c: Col, q: Liquid) {
        if self.op < 0.004 { return }
        if !self.layered { // no glass to be had: a plain disc, full to its level
            let y0 = y + rad - 2. * rad * q.fill; self.circle(x, y, rad, white(0.10));
            unsafe { self.dc.PushAxisAlignedClip(&r(x - rad, y0, rad * 2., rad * 2.).f(), D2D1_ANTIALIAS_MODE_PER_PRIMITIVE); } self.circle(x, y, rad, c.a(0.5)); unsafe { self.dc.PopAxisAlignedClip(); }
            return
        }
        let (m, s) = (self.tf.M11, self.s); let (x, y, rad) = (x * m + self.tf.M31, y * m + self.tf.M32, rad * m); let pad = rad + 30. * s;
        let clip = self.clips.borrow().last().copied().unwrap_or([0., 0., self.w as f32, self.h as f32]);
        let b = [(x - pad).max(clip[0]), (y - pad).max(clip[1]), (x + pad).min(clip[2]), (y + pad).min(clip[3])];
        if b[2] <= b[0] || b[3] <= b[1] { return }
        self.panes.borrow_mut().push((PaneCb { quad: b, r0: [x, y, rad, rad], k: [BALL, q.fill * (1. + BRIM) - 1., q.phase, self.op.min(1.)], c: [c.0, c.1, c.2, c.3], clip, e: [q.lean, q.stir, q.hover, q.glow] }, Kind::Ball));
    }
    pub fn end(&mut self) -> Result<()> {
        unsafe {
            self.dc.EndDraw(None, None)?;
            if self.layered { self.compose(); }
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
    pub fn clip(&self, a: R) {
        let (m, t) = (self.tf.M11, self.tf); let mut q = [a.x * m + t.M31, a.y * m + t.M32, a.right() * m + t.M31, a.bottom() * m + t.M32];
        let mut c = self.clips.borrow_mut(); if let Some(l) = c.last() { q = [q[0].max(l[0]), q[1].max(l[1]), q[2].min(l[2]), q[3].min(l[3])]; } c.push(q); drop(c);
        unsafe { self.dc.PushAxisAlignedClip(&a.f(), D2D1_ANTIALIAS_MODE_PER_PRIMITIVE) }
    }
    pub fn unclip(&self) { self.clips.borrow_mut().pop(); unsafe { self.dc.PopAxisAlignedClip() } }
    fn br(&self, c: Col) -> &ID2D1SolidColorBrush { unsafe { self.brush.SetColor(&c.f(self.op)) }; &self.brush }
    pub fn rect(&self, a: R, c: Col) { unsafe { self.dc.FillRectangle(&a.f(), self.br(c)) } }
    pub fn rrect(&self, a: R, rad: f32, c: Col) {
        if c.3 * self.op < 0.002 { return }
        let rad = rad.min(a.h / 2.).min(a.w / 2.).max(0.);
        unsafe { self.dc.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: a.f(), radiusX: rad, radiusY: rad }, self.br(c)) }
    }
    pub fn rline(&self, a: R, rad: f32, c: Col, w: f32) {
        let b = a.inset(w / 2.);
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
            if k.Close().is_ok() { self.dc.DrawGeometry(&g, self.br(c), w, &self.round); }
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
            self.dc.DrawGeometry(g, self.br(c), stroke / k, &self.round);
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
                if rad > 0. { self.dc.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: o.f(), radiusX: rad, radiusY: rad }, &br); }
                else { self.dc.FillRectangle(&o.f(), &br); }
            }
        }
    }
    fn fmt(&mut self, f: F, size: f32) -> Option<IDWriteTextFormat> {
        let key = (f, (size * 8.) as u32);
        if let Some(x) = self.fmts.get(&key) { return Some(x.clone()) }
        unsafe {
            let (n, wt) = if self.fonts.is_some() {
                (match f { F::Reg => w!("OsR"), F::Med => w!("OsM"), F::Semi => w!("OsS"), F::Disp => w!("OsD") }, DWRITE_FONT_WEIGHT_NORMAL)
            } else {
                (w!("Segoe UI"), match f { F::Reg => DWRITE_FONT_WEIGHT_NORMAL, F::Med => DWRITE_FONT_WEIGHT_MEDIUM, _ => DWRITE_FONT_WEIGHT_SEMI_BOLD })
            };
            let t = self.dw.CreateTextFormat(n, self.fonts.as_ref(), wt, DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_STRETCH_NORMAL, size, w!("ru-ru")).ok()?;
            self.fmts.insert(key, t.clone());
            Some(t)
        }
    }
    pub fn layout(&mut self, s: &str, f: F, size: f32, w: f32, h: f32, al: Al, wrap: bool) -> Option<IDWriteTextLayout> {
        use std::hash::{Hash, Hasher};
        let mut hs = std::collections::hash_map::DefaultHasher::new();
        s.hash(&mut hs);
        let key = (hs.finish(), f, (size * 8.) as u32, (w * 4.) as u32, (h * 4.) as u32, al, wrap);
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
    for d in [&include_bytes!("../assets/OsR.otf")[..], include_bytes!("../assets/OsM.otf"), include_bytes!("../assets/OsS.otf"), include_bytes!("../assets/OsD.otf")] {
        let ff = l.CreateInMemoryFontFileReference(&f, d.as_ptr() as *const _, d.len() as u32, None)?;
        b.AddFontFile(&ff)?;
    }
    let set = b.CreateFontSet()?;
    let c = f.CreateFontCollectionFromFontSet(&set)?;
    Ok((c.cast()?, l))
}
