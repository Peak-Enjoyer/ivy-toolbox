//! Watches one monitor and keeps a small copy of it.
//! The graphics card does the shrinking, so a game hardly notices.
use crate::color::C;
use crate::modes::Screen;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use windows::core::{Interface, Result};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Direct3D::*;
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::Dxgi::Common::*;
use windows::Win32::Graphics::Dxgi::*;

#[derive(Clone, Debug)]
pub struct Display {
    pub name: String,
    pub rect: RECT,
    pub primary: bool,
}

pub fn displays() -> Vec<Display> {
    let mut v = vec![];
    unsafe {
        let Ok(f) = CreateDXGIFactory1::<IDXGIFactory1>() else { return v };
        for a in 0.. {
            let Ok(ad) = f.EnumAdapters1(a) else { break };
            for o in 0.. {
                let Ok(out) = ad.EnumOutputs(o) else { break };
                if let Ok(d) = out.GetDesc() {
                    if d.AttachedToDesktop.as_bool() {
                        let r = d.DesktopCoordinates;
                        v.push(Display { name: wide(&d.DeviceName), rect: r, primary: r.left == 0 && r.top == 0 });
                    }
                }
            }
        }
    }
    v.sort_by(|a, b| a.name.cmp(&b.name));
    v
}

fn wide(w: &[u16]) -> String {
    String::from_utf16_lossy(&w[..w.iter().position(|c| *c == 0).unwrap_or(w.len())])
}

/// The chosen monitor, or the main one if it is not there.
pub fn pick(name: &str) -> Option<Display> {
    let all = displays();
    all.iter().find(|d| d.name == name).or_else(|| all.iter().find(|d| d.primary)).or(all.first()).cloned()
}

pub struct Capture {
    pub want: Arc<AtomicBool>,
    pub display: Arc<Mutex<String>>,
    pub latest: Arc<Mutex<Arc<Screen>>>,
    pub error: Arc<Mutex<Option<String>>>,
}

impl Capture {
    pub fn start() -> Capture {
        let c = Capture { want: Default::default(), display: Default::default(), latest: Default::default(), error: Default::default() };
        let (want, display, latest, error) = (c.want.clone(), c.display.clone(), c.latest.clone(), c.error.clone());
        std::thread::Builder::new()
            .name("capture".into())
            .spawn(move || loop {
                if !want.load(Relaxed) {
                    std::thread::sleep(Duration::from_millis(60));
                    continue;
                }
                let name = display.lock().unwrap().clone();
                match Dup::open(&name) {
                    Ok(mut d) => {
                        *error.lock().unwrap() = None;
                        let changed = || *display.lock().unwrap() != name;
                        while want.load(Relaxed) && !changed() {
                            let t = Instant::now();
                            match d.grab() {
                                Ok(Some(s)) => *latest.lock().unwrap() = Arc::new(s),
                                Ok(None) => {}
                                Err(_) => {
                                    // Resolution change, game switching to full screen, lock screen: start over.
                                    std::thread::sleep(Duration::from_millis(150));
                                    break;
                                }
                            }
                            if let Some(left) = Duration::from_micros(15_500).checked_sub(t.elapsed()) {
                                std::thread::sleep(left);
                            }
                        }
                    }
                    Err(e) => {
                        *error.lock().unwrap() = Some(e.message());
                        std::thread::sleep(Duration::from_millis(700));
                    }
                }
            })
            .unwrap();
        c
    }
}

struct Dup {
    ctx: ID3D11DeviceContext,
    dev: ID3D11Device,
    dup: IDXGIOutputDuplication,
    small: Option<Small>,
    turn: DXGI_MODE_ROTATION,
}

struct Small {
    full: ID3D11Texture2D,
    view: ID3D11ShaderResourceView,
    stage: ID3D11Texture2D,
    mip: u32,
    w: usize,
    h: usize,
    hdr: bool,
    from: (u32, u32, DXGI_FORMAT),
}

impl Dup {
    fn open(name: &str) -> Result<Dup> {
        unsafe {
            let want = pick(name).ok_or_else(|| windows::core::Error::from_hresult(DXGI_ERROR_NOT_FOUND))?.name;
            let f: IDXGIFactory1 = CreateDXGIFactory1()?;
            for a in 0.. {
                let ad = f.EnumAdapters1(a)?;
                for o in 0.. {
                    let Ok(out) = ad.EnumOutputs(o) else { break };
                    if wide(&out.GetDesc()?.DeviceName) != want {
                        continue;
                    }
                    let (mut dev, mut ctx) = (None, None);
                    D3D11CreateDevice(&ad, D3D_DRIVER_TYPE_UNKNOWN, HMODULE::default(), D3D11_CREATE_DEVICE_BGRA_SUPPORT, None, D3D11_SDK_VERSION, Some(&mut dev), None, Some(&mut ctx))?;
                    let (dev, ctx) = (dev.unwrap(), ctx.unwrap());
                    if let Ok(d) = dev.cast::<IDXGIDevice>() {
                        let _ = d.SetGPUThreadPriority(5);
                    }
                    // Ask for the real thing on HDR monitors, ordinary colours otherwise.
                    let dup = match out.cast::<IDXGIOutput5>() {
                        Ok(o5) => o5.DuplicateOutput1(&dev, 0, &[DXGI_FORMAT_R16G16B16A16_FLOAT, DXGI_FORMAT_B8G8R8A8_UNORM]).or_else(|_| o5.DuplicateOutput(&dev))?,
                        Err(_) => out.cast::<IDXGIOutput1>()?.DuplicateOutput(&dev)?,
                    };
                    let turn = dup.GetDesc().Rotation;
                    return Ok(Dup { ctx, dev, dup, small: None, turn });
                }
            }
            unreachable!()
        }
    }

    fn prepare(&mut self, d: &D3D11_TEXTURE2D_DESC) -> Result<()> {
        if self.small.as_ref().is_some_and(|s| s.from == (d.Width, d.Height, d.Format)) {
            return Ok(());
        }
        let hdr = d.Format == DXGI_FORMAT_R16G16B16A16_FLOAT;
        // Shrink until it is about 100 pixels wide.
        let mut mip = 0;
        while (d.Width.max(d.Height) >> mip) > 150 {
            mip += 1;
        }
        let (w, h) = ((d.Width >> mip).max(1), (d.Height >> mip).max(1));
        let mut t = D3D11_TEXTURE2D_DESC {
            Width: d.Width,
            Height: d.Height,
            MipLevels: mip + 1,
            ArraySize: 1,
            // The sRGB flavour makes the shrinking average light instead of numbers.
            Format: if hdr { d.Format } else { DXGI_FORMAT_B8G8R8A8_UNORM_SRGB },
            SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
            Usage: D3D11_USAGE_DEFAULT,
            BindFlags: (D3D11_BIND_RENDER_TARGET | D3D11_BIND_SHADER_RESOURCE).0 as u32,
            CPUAccessFlags: 0,
            MiscFlags: D3D11_RESOURCE_MISC_GENERATE_MIPS.0 as u32,
        };
        unsafe {
            let (mut full, mut view, mut stage) = (None, None, None);
            self.dev.CreateTexture2D(&t, None, Some(&mut full))?;
            let full = full.unwrap();
            self.dev.CreateShaderResourceView(&full, None, Some(&mut view))?;
            t.Width = w;
            t.Height = h;
            t.MipLevels = 1;
            t.Usage = D3D11_USAGE_STAGING;
            t.BindFlags = 0;
            t.CPUAccessFlags = D3D11_CPU_ACCESS_READ.0 as u32;
            t.MiscFlags = 0;
            self.dev.CreateTexture2D(&t, None, Some(&mut stage))?;
            self.small = Some(Small { full, view: view.unwrap(), stage: stage.unwrap(), mip, w: w as usize, h: h as usize, hdr, from: (d.Width, d.Height, d.Format) });
        }
        Ok(())
    }

    fn grab(&mut self) -> Result<Option<Screen>> {
        unsafe {
            let (mut info, mut res) = (DXGI_OUTDUPL_FRAME_INFO::default(), None);
            match self.dup.AcquireNextFrame(120, &mut info, &mut res) {
                Err(e) if e.code() == DXGI_ERROR_WAIT_TIMEOUT => return Ok(None),
                r => r?,
            }
            // Only the pointer moved: the picture is the same.
            if info.LastPresentTime == 0 && self.small.is_some() {
                self.dup.ReleaseFrame()?;
                return Ok(None);
            }
            let tex: ID3D11Texture2D = res.unwrap().cast()?;
            let mut d = D3D11_TEXTURE2D_DESC::default();
            tex.GetDesc(&mut d);
            let made = self.prepare(&d);
            if made.is_ok() {
                let s = self.small.as_ref().unwrap();
                self.ctx.CopySubresourceRegion(&s.full, 0, 0, 0, 0, &tex, 0, None);
            }
            drop(tex);
            self.dup.ReleaseFrame()?;
            made?;
            let s = self.small.as_ref().unwrap();
            self.ctx.GenerateMips(&s.view);
            self.ctx.CopySubresourceRegion(&s.stage, 0, 0, 0, 0, &s.full, s.mip, None);
            let mut m = D3D11_MAPPED_SUBRESOURCE::default();
            self.ctx.Map(&s.stage, 0, D3D11_MAP_READ, 0, Some(&mut m))?;
            let mut px = Vec::with_capacity(s.w * s.h);
            for y in 0..s.h {
                let row = (m.pData as *const u8).add(y * m.RowPitch as usize);
                for x in 0..s.w {
                    px.push(if s.hdr {
                        let p = row.add(x * 8) as *const u16;
                        let f = |i: usize| tone(half(p.add(i).read_unaligned()));
                        C(f(0), f(1), f(2))
                    } else {
                        let p = row.add(x * 4);
                        C(*p.add(2) as f32 / 255.0, *p.add(1) as f32 / 255.0, *p as f32 / 255.0)
                    });
                }
            }
            self.ctx.Unmap(&s.stage, 0);
            Ok(Some(turned(Screen { w: s.w, h: s.h, px }, self.turn)))
        }
    }
}

/// Monitors that stand upright are captured lying down.
fn turned(s: Screen, r: DXGI_MODE_ROTATION) -> Screen {
    let (w, h) = (s.w, s.h);
    let (nw, nh) = if r == DXGI_MODE_ROTATION_ROTATE90 || r == DXGI_MODE_ROTATION_ROTATE270 { (h, w) } else { (w, h) };
    if r != DXGI_MODE_ROTATION_ROTATE90 && r != DXGI_MODE_ROTATION_ROTATE270 && r != DXGI_MODE_ROTATION_ROTATE180 {
        return s;
    }
    let mut px = Vec::with_capacity(w * h);
    for y in 0..nh {
        for x in 0..nw {
            let (sx, sy) = match r {
                DXGI_MODE_ROTATION_ROTATE90 => (y, h - 1 - x),
                DXGI_MODE_ROTATION_ROTATE270 => (w - 1 - y, x),
                _ => (w - 1 - x, h - 1 - y),
            };
            px.push(s.at(sx, sy));
        }
    }
    Screen { w: nw, h: nh, px }
}

fn half(h: u16) -> f32 {
    let (s, e, m) = ((h >> 15) as u32, ((h >> 10) & 31) as i32, (h & 1023) as f32);
    let v = if e == 0 { m * 2f32.powi(-24) } else if e == 31 { 0.0 } else { (1.0 + m / 1024.0) * 2f32.powi(e - 15) };
    if s == 1 { -v } else { v }
}

/// HDR light (1.0 = 80 nits) to an ordinary 0..1 value, bright parts rolled off.
fn tone(v: f32) -> f32 {
    let v = (v * 80.0 / 220.0).max(0.0);
    let v = if v > 0.7 { 0.7 + 0.3 * (1.0 - (-(v - 0.7) / 0.6).exp()) } else { v };
    v.powf(1.0 / 2.2)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn half_floats() {
        assert_eq!(half(0x3C00), 1.0);
        assert_eq!(half(0xC000), -2.0);
        assert_eq!(half(0x3800), 0.5);
        assert!(tone(0.0) == 0.0 && tone(100.0) <= 1.0);
    }
    #[test]
    fn upright_monitor() {
        // A 2x1 picture: red, green. Turned by 90 it becomes 1 wide, 2 high.
        let s = Screen { w: 2, h: 1, px: vec![C(1.0, 0.0, 0.0), C(0.0, 1.0, 0.0)] };
        let t = turned(s, DXGI_MODE_ROTATION_ROTATE90);
        assert_eq!((t.w, t.h), (1, 2));
        assert_eq!(t.px[0], C(1.0, 0.0, 0.0));
    }
}
