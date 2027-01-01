//! Draws the glass. What is on the monitor is copied by the graphics card, softened, bent at the
//! edges of the glass and drawn again in its place. The window leaves itself out of that copy
//! (`WDA_EXCLUDEFROMCAPTURE`), or the glass would mirror itself without an end.
//!
//! One thread for each bar. It draws only when something behind the glass changed or the glass
//! itself moves; while the bar is hidden it does not look at the monitor at all.
use super::Glass;
use crate::config::rgb;
use serde::Deserialize;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering::Relaxed};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use windows::core::{s, Interface, Result, PCSTR};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Direct3D::Fxc::D3DCompile;
use windows::Win32::Graphics::Direct3D::*;
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::Dxgi::Common::*;
use windows::Win32::Graphics::Dxgi::*;

/// So many pieces of glass at once: three drops, a name, a menu, previews, the gallery and Start.
pub const MOST: usize = 8;
/// So long what is behind the glass is left alone after a look. With the wait for the next picture of the monitor that
/// makes about sixty looks a second.
const BEHIND: Duration = Duration::from_micros(10_500);
/// The same when nothing has changed for a while, although Windows says so all the time. A moving
/// wallpaper does that to the whole monitor.
const CALM: Duration = Duration::from_millis(33);
/// The softened pictures get half as big so many times.
const DEEP: usize = 5;

/// One piece of glass, in pixels of the window.
#[derive(Clone, Copy, Debug, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct Piece {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    pub r: f32,
    /// 0 is not there, 1 is there
    pub a: f32,
    /// a part of the bar itself, not a menu above it
    pub bar: bool,
    /// how much it is filled, so small writing can be read on it: 0 to 1
    pub fill: f32,
}

/// What is to be drawn. The page moves the pieces, the settings change the glass.
#[derive(Clone, Default, PartialEq)]
pub struct Wish {
    pub pieces: Vec<Piece>,
    pub glass: Glass,
    pub shown: bool,
    /// dark writing stands on it, so menus are filled with white
    pub day: bool,
    /// scaling of the monitor
    pub scale: f32,
}

/// Numbers for measuring and for the page.
#[derive(Default)]
pub struct Told {
    /// how bright it is where the writing stands, 0 to 1000: the left end, the middle, the right end
    pub bright: [AtomicU32; 3],
    pub drawn: AtomicU32,
    /// so many of these because something behind the glass changed
    pub fresh: AtomicU32,
    /// the monitor cannot be looked at just now, so Windows' acrylic stands in
    pub blind: AtomicBool,
}

pub struct Pane {
    pub chain: IDXGISwapChain1,
    wish: Arc<Mutex<Wish>>,
    pub told: Arc<Told>,
    quit: Arc<AtomicBool>,
    thread: Option<std::thread::JoinHandle<()>>,
}

struct Card {
    dev: ID3D11Device,
    ctx: ID3D11DeviceContext,
    out: IDXGIOutput,
}

const SHADER: &str = r#"
cbuffer B : register(b0) {
  float2 size; float time; float count;
  float4 rect[8]; float4 more[8];
  float4 tint; float4 tint2; float4 neon;
  float4 lens;  // how far it bends, how wide the edge is, rainbow, light on the rim
  float4 look;  // how much of the soft picture, strength of colors, lighter or darker, shadow
  float4 rest;  // grain, 1 when it sees through by itself, scaling, drifting
  float4 turn;  // how the copy lies: picks x and y
  float4 from;  // where the copy is taken from: left, top, width, height in the whole picture
  float4 hop;   // size of one pixel of the source, spread, unused
};
Texture2D sharp : register(t0);
Texture2D soft : register(t1);
SamplerState smp : register(s0);
struct V { float4 pos : SV_Position; float2 uv : TEXCOORD; };
V vs(uint i : SV_VertexID) { V v; v.uv = float2((i << 1) & 2, i & 2); v.pos = float4(v.uv * float2(2, -2) + float2(-1, 1), 0, 1); return v; }

// The part of the monitor behind the window, turned upright.
float4 copy(V v) : SV_Target {
  float2 p = from.xy + v.uv * from.zw, c = p - 0.5;
  float2 q = float2(dot(c, turn.xy), dot(c, turn.zw)) + 0.5;
  return float4(sharp.Sample(smp, q).rgb, 1);
}
// Smaller and smaller, then bigger again: a wide soft blur out of few looks.
float4 down(V v) : SV_Target {
  float2 h = hop.xy * 0.5 * hop.z;
  float3 c = sharp.Sample(smp, v.uv).rgb * 4;
  c += sharp.Sample(smp, v.uv - h).rgb + sharp.Sample(smp, v.uv + h).rgb + sharp.Sample(smp, v.uv + float2(h.x, -h.y)).rgb + sharp.Sample(smp, v.uv + float2(-h.x, h.y)).rgb;
  return float4(c / 8, 1);
}
float4 up(V v) : SV_Target {
  float2 h = hop.xy * 0.5 * hop.z;
  float3 c = sharp.Sample(smp, v.uv + float2(-h.x * 2, 0)).rgb + sharp.Sample(smp, v.uv + float2(h.x * 2, 0)).rgb + sharp.Sample(smp, v.uv + float2(0, h.y * 2)).rgb + sharp.Sample(smp, v.uv + float2(0, -h.y * 2)).rgb;
  c += 2 * (sharp.Sample(smp, v.uv + float2(-h.x, h.y)).rgb + sharp.Sample(smp, v.uv + h).rgb + sharp.Sample(smp, v.uv + float2(h.x, -h.y)).rgb + sharp.Sample(smp, v.uv - h).rgb);
  return float4(c / 12, 1);
}

// Draws nothing at all where the new picture is the same as the old one.
float4 differ(V v) : SV_Target {
  int3 p = int3(int2(v.pos.xy) * 2, 0); float3 d = 0;
  [unroll] for (int i = 0; i < 4; i++) { int3 q = p + int3(i & 1, i >> 1, 0); d = max(d, abs(sharp.Load(q).rgb - soft.Load(q).rgb)); }
  clip(max(d.r, max(d.g, d.b)) - 1.5 / 255);
  return 1;
}

float box(float2 p, float4 r, float round) {
  float2 half_ = r.zw * 0.5, q = abs(p - r.xy - half_) - half_ + round;
  return min(max(q.x, q.y), 0) + length(max(q, 0)) - round;
}
// How far it is to the glass, less than nothing inside. Pieces close to each other flow together.
float away(float2 p) {
  float d = 1e5, k = 16 * rest.z;
  [loop] for (int i = 0; i < (int)count; i++) {
    float e = box(p, rect[i], more[i].x) + (1 - more[i].y) * 2;
    float h = max(k - abs(d - e), 0) / k;
    d = min(d, e) - h * h * h * k / 6;
  }
  return d;
}
float there(float2 p) { float a = 0; [loop] for (int i = 0; i < (int)count; i++) a = max(a, more[i].y * (1 - smoothstep(20 * rest.z, 58 * rest.z, box(p, rect[i], more[i].x)))); return a; }
float hash(float2 p) { float3 q = frac(float3(p.xyx) * 0.1031); q += dot(q, q.yzx + 33.33); return frac((q.x + q.y) * q.z); }

float4 glass(V v) : SV_Target {
  float2 p = v.pos.xy; float s = rest.z, d = away(p), a = there(p);
  // Nothing of the glass, its shadow or its light comes this far.
  if (d > 60 * s || a <= 0.001) return 0;
  float2 e = float2(0.75, 0);
  float2 n = float2(away(p + e.xy) - away(p - e.xy), away(p + e.yx) - away(p - e.yx));
  n = length(n) > 1e-4 ? normalize(n) : float2(0, -1);
  float inside = saturate(0.5 - d), edge = lens.y * s, t = saturate(-d / edge), r = 1 - t;

  // Glass that is round at its edge: flat in the middle, steep outside.
  float m = (1 - sqrt(saturate(1 - r * r))) * lens.x * s;
  float2 uv = p / size, back = n * m / size;
  float drift = 0.5 + 0.5 * sin(uv.x * 5.2 + time * 0.35 + 1.4 * sin(uv.x * 2.1 - time * 0.21));
  float3 color = lerp(tint.rgb, tint2.rgb, drift);
  if (rest.w <= 0.001) {
    // From the left end of the glass to the right one, however long it is.
    float l = 1e5, z = -1e5; [loop] for (int i = 0; i < (int)count; i++) if (more[i].z > 0.5) { l = min(l, rect[i].x); z = max(z, rect[i].x + rect[i].z); }
    color = lerp(tint.rgb, tint2.rgb, smoothstep(0, 1, saturate((p.x - l) / max(z - l, 1))));
  }
  float3 c; float cover;
  if (rest.y > 0.5) {
    float w = lens.z * 0.34;
    float2 ur = uv - back * (1 + w), ug = uv - back, ub = uv - back * (1 - w);
    float3 x = float3(sharp.Sample(smp, ur).r, sharp.Sample(smp, ug).g, sharp.Sample(smp, ub).b);
    float3 y = float3(soft.Sample(smp, ur).r, soft.Sample(smp, ug).g, soft.Sample(smp, ub).b);
    c = lerp(x, y, look.x);
    float g = dot(c, float3(0.2126, 0.7152, 0.0722));
    c = saturate(lerp(g.xxx, c, look.y) + look.z);
    c = lerp(c, color, tint.a);
    cover = 1;
  } else {
    // Windows' acrylic lies below; here only its color.
    c = color * tint.a; cover = tint.a;
  }
  // Menus are filled, so small writing can be read whatever is behind them.
  float full = 0; [loop] for (int j = 0; j < (int)count; j++) full = max(full, more[j].w * smoothstep(0, 10 * s, -box(p, rect[j], more[j].x)));
  // In the color of the glass, so a menu belongs to its bar.
  float3 hue = color - dot(color, float3(0.2126, 0.7152, 0.0722));
  float3 wall = tint2.a > 0.5 ? saturate(float3(0.965, 0.972, 0.985) + hue * 0.16) : saturate(float3(0.068, 0.072, 0.10) + hue * 0.22);
  c = lerp(c, wall, full); cover = lerp(cover, 1, full);
  float3 add = 0;
  // Light from the top left runs along the rim and comes out again on the other side.
  float l = dot(n, normalize(float2(-0.55, -1)));
  float line_ = smoothstep(-1.9 * s, -0.5 * s, d) * inside;
  float shine = pow(saturate(l), 1.6) + 0.55 * pow(saturate(-l), 2.2) + 0.16;
  add += line_ * shine * lens.w * 0.85;
  add += r * r * r * (0.35 + 0.65 * saturate(l)) * lens.w * 0.16;
  // A thin dark line inside keeps the edge visible on white.
  float dark = smoothstep(-3.4 * s, -1.8 * s, d) * (1 - smoothstep(-1.8 * s, -0.6 * s, d)) * 0.10 * lens.w;
  c *= 1 - dark; cover = max(cover, dark);
  add += (hash(p) - 0.5) * rest.x * 0.07;
  c = c + add; cover = saturate(cover + max(add.g, 0));

  float under = away(p - float2(0, 5 * s)), wide = 15 * s;
  float shadow = look.w * 0.42 * exp(-max(under, 0) * max(under, 0) / (2 * wide * wide));
  float3 rgb_ = max(c, 0) * inside; float al = cover * inside + shadow * (1 - inside);
  // The shining line adds light, it covers nothing.
  float ring = exp(-abs(d + 1.2 * s) / (1.1 * s)) + 0.42 * exp(-abs(d) / (9 * s));
  rgb_ += neon.rgb * ring * neon.a;
  return saturate(float4(rgb_, al)) * a;
}
"#;

#[repr(C)]
#[derive(Clone, Copy)]
struct Num {
    size: [f32; 2],
    time: f32,
    count: f32,
    rect: [[f32; 4]; MOST],
    more: [[f32; 4]; MOST],
    tint: [f32; 4],
    tint2: [f32; 4],
    neon: [f32; 4],
    lens: [f32; 4],
    look: [f32; 4],
    rest: [f32; 4],
    turn: [f32; 4],
    from: [f32; 4],
    pass: [f32; 4],
}

fn compile(entry: PCSTR, target: PCSTR) -> Result<Vec<u8>> {
    let (mut b, mut wrong) = (None, None);
    unsafe {
        if let Err(e) = D3DCompile(SHADER.as_ptr() as *const _, SHADER.len(), None, None, None, entry, target, 0, 0, &mut b, Some(&mut wrong)) {
            if let Some(w) = wrong {
                eprintln!("{}", String::from_utf8_lossy(std::slice::from_raw_parts(w.GetBufferPointer() as *const u8, w.GetBufferSize())));
            }
            return Err(e);
        }
        let b = b.unwrap();
        Ok(std::slice::from_raw_parts(b.GetBufferPointer() as *const u8, b.GetBufferSize()).to_vec())
    }
}

/// A picture on the card that can be drawn into and looked at.
struct Sheet {
    tex: ID3D11Texture2D,
    target: ID3D11RenderTargetView,
    view: ID3D11ShaderResourceView,
    w: u32,
    h: u32,
}

impl Sheet {
    fn new(dev: &ID3D11Device, w: u32, h: u32) -> Result<Sheet> {
        let (w, h) = (w.max(1), h.max(1));
        let d = D3D11_TEXTURE2D_DESC { Width: w, Height: h, MipLevels: 1, ArraySize: 1, Format: DXGI_FORMAT_B8G8R8A8_UNORM, SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 }, Usage: D3D11_USAGE_DEFAULT, BindFlags: (D3D11_BIND_RENDER_TARGET | D3D11_BIND_SHADER_RESOURCE).0 as u32, ..Default::default() };
        let (mut tex, mut target, mut view) = (None, None, None);
        unsafe {
            dev.CreateTexture2D(&d, None, Some(&mut tex))?;
            let tex = tex.unwrap();
            dev.CreateRenderTargetView(&tex, None, Some(&mut target))?;
            dev.CreateShaderResourceView(&tex, None, Some(&mut view))?;
            Ok(Sheet { tex, target: target.unwrap(), view: view.unwrap(), w, h })
        }
    }
}

struct Press {
    card: Card,
    chain: IDXGISwapChain1,
    /// the window, and where it lies on its monitor
    area: RECT,
    screen: RECT,
    num: ID3D11Buffer,
    copy: ID3D11PixelShader,
    down: ID3D11PixelShader,
    up: ID3D11PixelShader,
    glass: ID3D11PixelShader,
    differ: ID3D11PixelShader,
    count: ID3D11Query,
    /// what is behind the window, then half as big again and again, on the way down and up
    behind: Sheet,
    /// the next picture of it, until it is known whether anything changed
    next: Sheet,
    downs: Vec<Sheet>,
    ups: Vec<Sheet>,
    peek: ID3D11Texture2D,
    peeking: Option<Instant>,
    back: ID3D11RenderTargetView,
    begun: Instant,
    /// Another look does not jump: these are on their way to what is wished for.
    eased: Option<(Num, f32)>,
    settled: bool,
    drawn: Instant,
}

/// The graphics card a monitor is plugged into.
fn card(name: &str) -> Result<Card> {
    unsafe {
        let f: IDXGIFactory1 = CreateDXGIFactory1()?;
        for a in 0.. {
            let ad = f.EnumAdapters1(a)?;
            for o in 0.. {
                let Ok(out) = ad.EnumOutputs(o) else { break };
                let n = out.GetDesc()?.DeviceName;
                if String::from_utf16_lossy(&n[..n.iter().position(|c| *c == 0).unwrap_or(n.len())]) != name {
                    continue;
                }
                let (mut dev, mut ctx) = (None, None);
                D3D11CreateDevice(&ad, D3D_DRIVER_TYPE_UNKNOWN, HMODULE::default(), D3D11_CREATE_DEVICE_BGRA_SUPPORT, None, D3D11_SDK_VERSION, Some(&mut dev), None, Some(&mut ctx))?;
                let (dev, ctx): (ID3D11Device, _) = (dev.unwrap(), ctx.unwrap());
                if let Ok(d) = dev.cast::<IDXGIDevice1>() {
                    let _ = d.SetMaximumFrameLatency(1);
                }
                return Ok(Card { dev, ctx, out });
            }
        }
        unreachable!()
    }
}

impl Press {
    fn new(name: &str, area: RECT, screen: RECT) -> Result<Press> {
        let card = card(name)?;
        let (w, h) = ((area.right - area.left) as u32, (area.bottom - area.top) as u32);
        unsafe {
            let f: IDXGIFactory2 = card.dev.cast::<IDXGIDevice>()?.GetAdapter()?.GetParent()?;
            let desc = DXGI_SWAP_CHAIN_DESC1 { Width: w, Height: h, Format: DXGI_FORMAT_B8G8R8A8_UNORM, SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 }, BufferUsage: DXGI_USAGE_RENDER_TARGET_OUTPUT, BufferCount: 2, SwapEffect: DXGI_SWAP_EFFECT_FLIP_SEQUENTIAL, AlphaMode: DXGI_ALPHA_MODE_PREMULTIPLIED, ..Default::default() };
            let chain = f.CreateSwapChainForComposition(&card.dev, &desc, None)?;
            let (dev, ctx) = (&card.dev, &card.ctx);
            let mut vs = None;
            dev.CreateVertexShader(&compile(s!("vs"), s!("vs_5_0"))?, None, Some(&mut vs))?;
            let pixel = |entry| -> Result<ID3D11PixelShader> {
                let mut p = None;
                dev.CreatePixelShader(&compile(entry, s!("ps_5_0"))?, None, Some(&mut p))?;
                Ok(p.unwrap())
            };
            let (copy, down, up, glass, differ) = (pixel(s!("copy"))?, pixel(s!("down"))?, pixel(s!("up"))?, pixel(s!("glass"))?, pixel(s!("differ"))?);
            let mut count = None;
            dev.CreateQuery(&D3D11_QUERY_DESC { Query: D3D11_QUERY_OCCLUSION, MiscFlags: 0 }, Some(&mut count))?;
            let (mut num, mut smp, mut cut) = (None, None, None);
            dev.CreateBuffer(&D3D11_BUFFER_DESC { ByteWidth: std::mem::size_of::<Num>() as u32, Usage: D3D11_USAGE_DEFAULT, BindFlags: D3D11_BIND_CONSTANT_BUFFER.0 as u32, ..Default::default() }, None, Some(&mut num))?;
            // Past the edge of the monitor the picture is mirrored, so no line shows there.
            dev.CreateSamplerState(&D3D11_SAMPLER_DESC { Filter: D3D11_FILTER_MIN_MAG_MIP_LINEAR, AddressU: D3D11_TEXTURE_ADDRESS_MIRROR, AddressV: D3D11_TEXTURE_ADDRESS_MIRROR, AddressW: D3D11_TEXTURE_ADDRESS_MIRROR, MaxLOD: f32::MAX, ..Default::default() }, Some(&mut smp))?;
            dev.CreateRasterizerState(&D3D11_RASTERIZER_DESC { FillMode: D3D11_FILL_SOLID, CullMode: D3D11_CULL_NONE, ScissorEnable: true.into(), DepthClipEnable: true.into(), ..Default::default() }, Some(&mut cut))?;
            let num = num.unwrap();
            ctx.IASetPrimitiveTopology(D3D11_PRIMITIVE_TOPOLOGY_TRIANGLELIST);
            ctx.VSSetShader(&vs.unwrap(), None);
            ctx.PSSetSamplers(0, Some(&[smp]));
            ctx.PSSetConstantBuffers(0, Some(&[Some(num.clone())]));
            ctx.RSSetState(&cut.unwrap());
            let (behind, next) = (Sheet::new(dev, w, h)?, Sheet::new(dev, w, h)?);
            let size = |k: usize| (w.div_ceil(2 << k), h.div_ceil(2 << k));
            let downs = (0..DEEP).map(|k| Sheet::new(dev, size(k).0, size(k).1)).collect::<Result<Vec<_>>>()?;
            let ups = (0..DEEP - 1).map(|k| Sheet::new(dev, size(k).0, size(k).1)).collect::<Result<Vec<_>>>()?;
            let last = downs.last().unwrap();
            let mut peek = None;
            dev.CreateTexture2D(&D3D11_TEXTURE2D_DESC { Width: last.w, Height: last.h, MipLevels: 1, ArraySize: 1, Format: DXGI_FORMAT_B8G8R8A8_UNORM, SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 }, Usage: D3D11_USAGE_STAGING, CPUAccessFlags: D3D11_CPU_ACCESS_READ.0 as u32, ..Default::default() }, None, Some(&mut peek))?;
            let mut back = None;
            dev.CreateRenderTargetView(&chain.GetBuffer::<ID3D11Texture2D>(0)?, None, Some(&mut back))?;
            Ok(Press { card, chain, area, screen, num, copy, down, up, glass, differ, count: count.unwrap(), behind, next, downs, ups, peek: peek.unwrap(), peeking: None, back: back.unwrap(), begun: Instant::now(), eased: None, settled: true, drawn: Instant::now() })
        }
    }

    /// One pass: this shader, from these pictures into that one, only inside `cut`.
    unsafe fn run(&self, how: &ID3D11PixelShader, from: &[Option<ID3D11ShaderResourceView>], to: &ID3D11RenderTargetView, w: u32, h: u32, cut: RECT, n: &Num) {
        let c = &self.card.ctx;
        c.PSSetShaderResources(0, Some(&[None, None]));
        c.OMSetRenderTargets(Some(&[Some(to.clone())]), None);
        c.UpdateSubresource(&self.num, 0, None, n as *const _ as *const _, 0, 0);
        c.RSSetViewports(Some(&[D3D11_VIEWPORT { Width: w as f32, Height: h as f32, MaxDepth: 1.0, ..Default::default() }]));
        c.RSSetScissorRects(Some(&[cut]));
        c.PSSetShader(how, None);
        c.PSSetShaderResources(0, Some(from));
        c.Draw(3, 0);
    }

    /// Takes over what is on the monitor behind the window. False if it is what was there before:
    /// Windows also counts it as a change of the monitor when the glass itself was drawn.
    unsafe fn take(&mut self, screen: &ID3D11Texture2D, turned: DXGI_MODE_ROTATION, cut: RECT, first: bool) -> Result<bool> {
        let mut view = None;
        self.card.dev.CreateShaderResourceView(screen, None, Some(&mut view))?;
        let (sw, sh) = ((self.screen.right - self.screen.left) as f32, (self.screen.bottom - self.screen.top) as f32);
        let mut n = self.num(&Wish::default());
        n.from = [(self.area.left - self.screen.left) as f32 / sw, (self.area.top - self.screen.top) as f32 / sh, self.behind.w as f32 / sw, self.behind.h as f32 / sh];
        n.turn = upright(turned);
        self.run(&self.copy, &[view, None], &self.next.target, self.next.w, self.next.h, cut, &n);
        // Compared at half the size. Where nothing differs nothing is drawn, so the picture used
        // for that stays as it is; otherwise it is made anew right after this.
        let d = &self.downs[0];
        self.card.ctx.Begin(&self.count);
        self.run(&self.differ, &[Some(self.next.view.clone()), Some(self.behind.view.clone())], &d.target, d.w, d.h, smaller(cut, 1), &n);
        self.card.ctx.End(&self.count);
        self.card.ctx.PSSetShaderResources(0, Some(&[None, None]));
        let (mut many, asked) = (0u64, Instant::now());
        while !first {
            // Called like this because "not yet" (S_FALSE) has to be told from an answer.
            let c = &self.card.ctx;
            match (Interface::vtable(c).GetData)(c.as_raw(), self.count.as_raw(), &mut many as *mut _ as *mut _, 8, 0) {
                S_OK => break,
                e if e.is_err() || asked.elapsed() > Duration::from_millis(5) => {
                    many = 1;
                    break;
                }
                // Asking without a rest cost more than everything else together.
                _ => std::thread::sleep(Duration::from_micros(250)),
            }
        }
        if first || many != 0 {
            std::mem::swap(&mut self.behind, &mut self.next);
            return Ok(true);
        }
        Ok(false)
    }

    fn num(&self, w: &Wish) -> Num {
        let g = &w.glass;
        let color = |s: &str, a: f32| { let c = rgb(s).unwrap_or([255; 3]).map(|v| v as f32 / 255.0); [c[0], c[1], c[2], a] };
        let mut n = Num {
            size: [self.behind.w as f32, self.behind.h as f32],
            time: self.begun.elapsed().as_secs_f32() % 3600.0,
            count: w.pieces.len().min(MOST) as f32,
            rect: [[0.0; 4]; MOST],
            more: [[0.0; 4]; MOST],
            tint: color(&g.tint, g.solid / 100.0),
            tint2: color(&g.tint2, w.day as u32 as f32),
            neon: color(&g.neon_color, g.neon / 100.0),
            lens: [g.bend * 0.62, g.edge, g.prism / 100.0, g.rim / 100.0],
            look: [(g.blur / 10.0).min(1.0), g.vivid / 100.0, g.light / 100.0, g.shade / 100.0],
            rest: [g.grain / 100.0, g.live as u32 as f32, w.scale.max(0.5), (g.flow / 100.0).min(1.0)],
            turn: [1.0, 0.0, 0.0, 1.0],
            from: [0.0, 0.0, 1.0, 1.0],
            pass: [0.0; 4],
        };
        for (k, p) in w.pieces.iter().take(MOST).enumerate() {
            n.rect[k] = [p.x, p.y, p.w, p.h];
            n.more[k] = [p.r.min(p.w / 2.0).min(p.h / 2.0).max(0.0), p.a.clamp(0.0, 1.0), p.bar as u32 as f32, p.fill.clamp(0.0, 1.0)];
        }
        n
    }

    /// The numbers of the glass for this picture: a part of the way from the last look to the new one.
    fn glide(&mut self, w: &Wish) -> (Num, f32) {
        let (mut n, mut blur) = (self.num(w), w.glass.blur);
        let dt = self.drawn.elapsed().as_secs_f32().min(0.05);
        self.drawn = Instant::now();
        let mut far = 0.0f32;
        if let Some((was, b)) = self.eased.filter(|_| w.shown) {
            let k = 1.0 - (-dt / 0.13).exp();
            let mut go = |from: f32, to: &mut f32, size: f32| {
                let d = *to - from;
                far = far.max(d.abs() / size);
                *to = from + d * k;
            };
            go(b, &mut blur, 100.0);
            for i in 0..4 {
                go(was.tint[i], &mut n.tint[i], 1.0);
                go(was.neon[i], &mut n.neon[i], 1.0);
                go(was.look[i], &mut n.look[i], 1.0);
                go(was.lens[i], &mut n.lens[i], if i < 2 { 40.0 } else { 1.0 });
            }
            // The fourth one is no color but says whether the writing is dark.
            for i in 0..3 {
                go(was.tint2[i], &mut n.tint2[i], 1.0);
            }
            go(was.rest[0], &mut n.rest[0], 1.0);
            go(was.rest[3], &mut n.rest[3], 1.0);
        }
        self.settled = far < 0.004;
        if self.settled {
            (n, blur) = (self.num(w), w.glass.blur);
        }
        n.look[0] = (blur / 10.0).min(1.0);
        self.eased = Some((n, blur));
        (n, blur)
    }

    unsafe fn draw(&mut self, w: &Wish, fresh: bool) -> Result<()> {
        let (mut n, blur) = self.glide(w);
        let (sw, sh) = (self.behind.w, self.behind.h);
        let cut = around(&w.pieces, 70.0 * w.scale.max(0.5), sw as i32, sh as i32);
        let (deep, spread) = depth(blur * w.scale.max(0.5));
        if w.glass.live && (fresh || !self.settled) {
            // All the way down, because the smallest one also tells how bright it is.
            let mut from = (self.behind.view.clone(), sw, sh);
            for (k, d) in self.downs.iter().enumerate() {
                n.pass = [1.0 / from.1 as f32, 1.0 / from.2 as f32, if k < deep { spread } else { 1.0 }, 0.0];
                self.run(&self.down, &[Some(from.0), None], &d.target, d.w, d.h, smaller(cut, k + 1), &n);
                from = (d.view.clone(), d.w, d.h);
            }
            let mut from = (self.downs[deep - 1].view.clone(), self.downs[deep - 1].w, self.downs[deep - 1].h);
            for k in (0..deep - 1).rev() {
                let u = &self.ups[k];
                n.pass = [1.0 / from.1 as f32, 1.0 / from.2 as f32, spread, 0.0];
                self.run(&self.up, &[Some(from.0), None], &u.target, u.w, u.h, smaller(cut, k + 1), &n);
                from = (u.view.clone(), u.w, u.h);
            }
        }
        let soft = if deep == 1 { &self.downs[0] } else { &self.ups[0] };
        self.card.ctx.ClearRenderTargetView(&self.back, &[0.0; 4]);
        self.run(&self.glass, &[Some(self.behind.view.clone()), Some(soft.view.clone())], &self.back, sw, sh, cut, &n);
        self.chain.Present(0, DXGI_PRESENT(0)).ok()
    }

    /// How bright it is behind the first piece of glass, a few times a second. The card is asked
    /// in one round and answers in a later one, so nobody waits.
    unsafe fn brightness(&mut self, w: &Wish, told: &Told) {
        let last = self.downs.last().unwrap();
        match self.peeking {
            None => {
                self.card.ctx.CopyResource(&self.peek, &last.tex);
                self.peeking = Some(Instant::now());
            }
            Some(t) if t.elapsed() > Duration::from_millis(120) => {
                let mut m = D3D11_MAPPED_SUBRESOURCE::default();
                if self.card.ctx.Map(&self.peek, 0, D3D11_MAP_READ, D3D11_MAP_FLAG_DO_NOT_WAIT.0 as u32, Some(&mut m)).is_ok() {
                    let k = (1 << DEEP) as f32;
                    let (mut sum, mut many) = ([0.0f32; 3], [0.0f32; 3]);
                    let ends = w.pieces.iter().filter(|p| p.bar && p.a > 0.5).fold((f32::MAX, 0.0f32), |e, p| (e.0.min(p.x), e.1.max(p.x + p.w)));
                    for p in w.pieces.iter().filter(|p| p.bar && p.a > 0.5) {
                        for y in (p.y / k) as u32..=((p.y + p.h) / k) as u32 {
                            for x in (p.x / k) as u32..=((p.x + p.w) / k) as u32 {
                                if x < last.w && y < last.h {
                                    let c = (m.pData as *const u8).add((y * m.RowPitch + x * 4) as usize);
                                    let t = ((x as f32 + 0.5) * k - ends.0) / (ends.1 - ends.0).max(1.0);
                                    let part = if t < 0.11 { 0 } else if t < 0.84 { 1 } else { 2 };
                                    sum[part] += (*c.add(2) as f32 * 0.2126 + *c.add(1) as f32 * 0.7152 + *c as f32 * 0.0722) / 255.0;
                                    many[part] += 1.0;
                                }
                            }
                        }
                    }
                    self.card.ctx.Unmap(&self.peek, 0);
                    for i in 0..3 {
                        if many[i] > 0.0 {
                            told.bright[i].store((seen_light(sum[i] / many[i], &w.glass) * 1000.0) as u32, Relaxed);
                        }
                    }
                    self.peeking = None;
                }
            }
            _ => {}
        }
    }
}

/// How bright the glass itself looks with this behind it.
pub fn seen_light(behind: f32, g: &Glass) -> f32 {
    let c = |s: &str| { let c = rgb(s).unwrap_or([255; 3]).map(|v| v as f32 / 255.0); c[0] * 0.2126 + c[1] * 0.7152 + c[2] * 0.0722 };
    let s = g.solid / 100.0;
    ((behind + g.light / 100.0).clamp(0.0, 1.0) * (1.0 - s) + (c(&g.tint) + c(&g.tint2)) / 2.0 * s).clamp(0.0, 1.0)
}

/// A monitor that stands upright is copied lying down.
fn upright(r: DXGI_MODE_ROTATION) -> [f32; 4] {
    match r {
        DXGI_MODE_ROTATION_ROTATE90 => [0.0, 1.0, -1.0, 0.0],
        DXGI_MODE_ROTATION_ROTATE180 => [-1.0, 0.0, 0.0, -1.0],
        DXGI_MODE_ROTATION_ROTATE270 => [0.0, -1.0, 1.0, 0.0],
        _ => [1.0, 0.0, 0.0, 1.0],
    }
}

/// How many times smaller the picture has to get for this much blur, and how far each look goes.
fn depth(blur: f32) -> (usize, f32) {
    let b = blur.clamp(0.0, 200.0);
    let (k, from, to) = match b {
        b if b <= 8.0 => (1, 0.0, 8.0),
        b if b <= 22.0 => (2, 8.0, 22.0),
        b if b <= 48.0 => (3, 22.0, 48.0),
        _ => (4, 48.0, 110.0),
    };
    (k, 1.0 + ((b - from) / (to - from)).clamp(0.0, 1.0) * 0.9)
}

fn around(p: &[Piece], more: f32, w: i32, h: i32) -> RECT {
    let p = || p.iter().filter(|p| p.a > 0.0);
    let (l, t) = p().fold((f32::MAX, f32::MAX), |a, p| (a.0.min(p.x), a.1.min(p.y)));
    let (r, b) = p().fold((0.0f32, 0.0f32), |a, p| (a.0.max(p.x + p.w), a.1.max(p.y + p.h)));
    if l > r {
        return RECT::default();
    }
    RECT { left: ((l - more) as i32).clamp(0, w), top: ((t - more) as i32).clamp(0, h), right: ((r + more) as i32).clamp(0, w), bottom: ((b + more) as i32).clamp(0, h) }
}

fn smaller(r: RECT, k: usize) -> RECT {
    RECT { left: (r.left >> k) - 2, top: (r.top >> k) - 2, right: (r.right >> k) + 3, bottom: (r.bottom >> k) + 3 }
}

fn meet(a: &RECT, b: &RECT) -> bool {
    a.left < b.right && b.left < a.right && a.top < b.bottom && b.top < a.bottom
}

/// Where on the monitor something changed since the last look. None: anywhere.
unsafe fn changes(dup: &IDXGIOutputDuplication, info: &DXGI_OUTDUPL_FRAME_INFO) -> Option<Vec<RECT>> {
    let mut all = vec![];
    if info.TotalMetadataBufferSize == 0 {
        return Some(all);
    }
    let bytes = info.TotalMetadataBufferSize as usize;
    let mut moves = vec![DXGI_OUTDUPL_MOVE_RECT::default(); bytes / std::mem::size_of::<DXGI_OUTDUPL_MOVE_RECT>() + 1];
    let mut got = 0;
    dup.GetFrameMoveRects((moves.len() * std::mem::size_of::<DXGI_OUTDUPL_MOVE_RECT>()) as u32, moves.as_mut_ptr(), &mut got).ok()?;
    all.extend(moves[..got as usize / std::mem::size_of::<DXGI_OUTDUPL_MOVE_RECT>()].iter().map(|m| m.DestinationRect));
    let mut dirty = vec![RECT::default(); bytes / std::mem::size_of::<RECT>() + 1];
    dup.GetFrameDirtyRects((dirty.len() * std::mem::size_of::<RECT>()) as u32, dirty.as_mut_ptr(), &mut got).ok()?;
    all.extend_from_slice(&dirty[..got as usize / std::mem::size_of::<RECT>()]);
    Some(all)
}

/// The same place in the picture as it is copied: lying down for an upright monitor.
fn lying(r: RECT, turned: DXGI_MODE_ROTATION, w: i32, h: i32) -> RECT {
    match turned {
        DXGI_MODE_ROTATION_ROTATE90 => RECT { left: r.top, top: w - r.right, right: r.bottom, bottom: w - r.left },
        DXGI_MODE_ROTATION_ROTATE180 => RECT { left: w - r.right, top: h - r.bottom, right: w - r.left, bottom: h - r.top },
        DXGI_MODE_ROTATION_ROTATE270 => RECT { left: h - r.bottom, top: r.left, right: h - r.top, bottom: r.right },
        _ => r,
    }
}

impl Pane {
    /// `name` is the monitor, `area` the window on it. `frozen` looks at the monitor only once, for tests.
    pub fn new(name: &str, area: RECT, screen: RECT, frozen: bool) -> Result<Pane> {
        let press = Press::new(name, area, screen)?;
        let (wish, told, quit): (Arc<Mutex<Wish>>, Arc<Told>, Arc<AtomicBool>) = Default::default();
        let chain = press.chain.clone();
        let (w, t, q) = (wish.clone(), told.clone(), quit.clone());
        let thread = std::thread::Builder::new().name("glass".into()).spawn(move || work(press, w, t, q, frozen)).ok();
        Ok(Pane { chain, wish, told, quit, thread })
    }

    pub fn change(&self, f: impl FnOnce(&mut Wish)) {
        f(&mut self.wish.lock().unwrap());
        if let Some(t) = &self.thread {
            t.thread().unpark();
        }
    }

    /// The thread is gone: the card was taken away. The bar has to be made anew.
    pub fn broken(&self) -> bool {
        self.thread.as_ref().is_none_or(|t| t.is_finished())
    }
}

impl Drop for Pane {
    fn drop(&mut self) {
        self.quit.store(true, Relaxed);
        if let Some(t) = self.thread.take() {
            t.thread().unpark();
            let _ = t.join();
        }
    }
}

fn work(mut press: Press, wish: Arc<Mutex<Wish>>, told: Arc<Told>, quit: Arc<AtomicBool>, frozen: bool) {
    let mut dup: Option<(IDXGIOutputDuplication, DXGI_MODE_ROTATION)> = None;
    let (mut before, mut retry) = (Wish::default(), Instant::now());
    let (mut have, mut flowed, mut looked, mut same) = (false, Instant::now(), Instant::now(), 0u32);
    let (w, h) = (press.screen.right - press.screen.left, press.screen.bottom - press.screen.top);
    while !quit.load(Relaxed) {
        let now = wish.lock().unwrap().clone();
        if !now.shown {
            // Hidden: nobody looks at the monitor.
            if !frozen {
                (dup, have) = (None, false);
            }
            before = now;
            // When it comes back it has its new look at once.
            press.eased = None;
            std::thread::park_timeout(Duration::from_secs(5));
            continue;
        }
        let mut fresh = false;
        if now.glass.live && !(frozen && have) {
            if dup.is_none() && retry.elapsed() > Duration::from_millis(if told.blind.load(Relaxed) { 500 } else { 0 }) {
                retry = Instant::now();
                dup = unsafe { press.card.out.cast::<IDXGIOutput1>().and_then(|o| o.DuplicateOutput(&press.card.dev)).ok().map(|d| { let r = d.GetDesc().Rotation; (d, r) }) };
                told.blind.store(dup.is_none(), Relaxed);
            }
            let mut lost = false;
            // What is behind it is looked at about sixty times a second, on a fast monitor too. What
            // changes meanwhile adds up, so nothing is missed. The glass itself moves as fast as it can.
            if let Some(rest) = (if same > 40 { CALM } else { BEHIND }).checked_sub(looked.elapsed()).filter(|_| have && now == before && press.settled) {
                std::thread::park_timeout(rest);
                continue;
            }
            if let Some((d, turned)) = &dup {
                let (mut info, mut res) = (DXGI_OUTDUPL_FRAME_INFO::default(), None);
                // While the glass moves nobody waits for the monitor.
                let wait = if now != before || !press.settled { 0 } else { 15 };
                match unsafe { d.AcquireNextFrame(wait, &mut info, &mut res) } {
                    Ok(()) => {
                        let cut = around(&now.pieces, 70.0 * now.scale.max(0.5), press.behind.w as i32, press.behind.h as i32);
                        let (dx, dy) = (press.area.left - press.screen.left, press.area.top - press.screen.top);
                        let place = lying(RECT { left: cut.left + dx, top: cut.top + dy, right: cut.right + dx, bottom: cut.bottom + dy }, *turned, w, h);
                        // The very first copy can be empty: one that was never shown does not count.
                        let real = info.LastPresentTime != 0 || have;
                        let touched = real && (!have || now.pieces != before.pieces || info.LastPresentTime != 0 && unsafe { changes(d, &info) }.is_none_or(|c| c.iter().any(|r| meet(r, &place))));
                        if let Some(t) = res.filter(|_| touched).and_then(|r| r.cast::<ID3D11Texture2D>().ok()) {
                            // The whole window the first time, then only around the glass.
                            let all = RECT { left: 0, top: 0, right: press.behind.w as i32, bottom: press.behind.h as i32 };
                            let whole = !have || now.pieces != before.pieces;
                            if let Ok(new) = unsafe { press.take(&t, *turned, if whole { all } else { cut }, whole) } {
                                (fresh, have, looked) = (new, true, Instant::now());
                                same = if new { 0 } else { same.saturating_add(1) };
                            }
                        }
                        lost = unsafe { d.ReleaseFrame() }.is_err();
                    }
                    Err(e) if e.code() == DXGI_ERROR_WAIT_TIMEOUT => {}
                    // Resolution change, a game going full screen, the lock screen: start over.
                    Err(_) => lost = true,
                }
            } else {
                std::thread::sleep(Duration::from_millis(15));
            }
            if lost {
                dup = None;
            }
        } else if now == before && press.settled {
            std::thread::park_timeout(Duration::from_millis(if now.glass.flow > 0.0 { 30 } else { 400 }));
        }
        let drifts = now.glass.flow > 0.0 && flowed.elapsed() > Duration::from_millis(33);
        if fresh || drifts || now != before || !press.settled {
            let mut see = now.clone();
            // Nothing to look through yet: let the acrylic below show.
            see.glass.live = now.glass.live && have && !told.blind.load(Relaxed);
            // The soft picture is made anew only when what it is made of has changed.
            let soft = fresh || now.glass.blur != before.glass.blur || now.pieces != before.pieces || !before.shown;
            if unsafe { press.draw(&see, soft) }.is_err() {
                return;
            }
            told.drawn.fetch_add(1, Relaxed);
            told.fresh.fetch_add(fresh as u32, Relaxed);
            flowed = Instant::now();
            before = now.clone();
            if !press.settled {
                // One step for each picture of this monitor.
                let _ = unsafe { press.card.out.WaitForVBlank() };
            }
        }
        if now.glass.live && have {
            unsafe { press.brightness(&now, &told) };
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_shaders_are_right() {
        for e in [s!("copy"), s!("down"), s!("up"), s!("glass"), s!("differ")] {
            assert!(compile(e, s!("ps_5_0")).is_ok());
        }
        assert!(compile(s!("vs"), s!("vs_5_0")).is_ok());
        assert_eq!(std::mem::size_of::<Num>() % 16, 0);
    }

    #[test]
    fn more_blur_never_gets_sharper() {
        let mut before = 0.0;
        for b in 0..=110 {
            let (k, s) = depth(b as f32);
            assert!(k >= 1 && k < DEEP && (1.0..=1.9).contains(&s));
            let reach = (1 << k) as f32 * s;
            assert!(reach >= before * 0.95, "{b}");
            before = reach;
        }
    }

    #[test]
    fn upright_monitors() {
        // The bottom strip of an upright 1080 x 1920 monitor lies at the side of the copied picture.
        let r = RECT { left: 0, top: 1800, right: 1080, bottom: 1920 };
        for t in [DXGI_MODE_ROTATION_ROTATE90, DXGI_MODE_ROTATION_ROTATE270] {
            let l = lying(r, t, 1080, 1920);
            assert!(l.right - l.left == 120 && l.bottom - l.top == 1080 && l.left >= 0 && l.right <= 1920 && l.top >= 0, "{l:?}");
            // The shader looks at the same place.
            let m = upright(t);
            let c = [0.5f32 - 0.5, 1860.0 / 1920.0 - 0.5];
            let q = [(c[0] * m[0] + c[1] * m[1] + 0.5) * 1920.0, (c[0] * m[2] + c[1] * m[3] + 0.5) * 1080.0];
            assert!(q[0] >= l.left as f32 && q[0] <= l.right as f32 && q[1] >= l.top as f32 && q[1] <= l.bottom as f32, "{q:?} {l:?}");
        }
    }

    #[test]
    fn writing_fits_the_glass() {
        let p = |id: &str| super::super::presets().into_iter().find(|p| p.id == id).unwrap().glass;
        assert!(seen_light(1.0, &p("liquid")) > 0.9 && seen_light(0.0, &p("liquid")) < 0.2);
        assert!(seen_light(0.5, &p("neon")) < 0.3);
    }
}
