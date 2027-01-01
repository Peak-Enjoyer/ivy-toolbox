//! Ambience for the monitors next to the main one: they carry on its colors.
//!
//! One thread works out a tiny, very soft picture for every side monitor. Each monitor
//! has its own thread with a borderless window that blows that picture up on the
//! graphics card the monitor is plugged into.
use crate::capture::{self, Display};
use crate::color::*;
use crate::engine::Shared;
use crate::modes::{glide, Bars, Screen};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use windows::core::{w, Interface, Result, PCSTR, PCWSTR};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Direct3D::Fxc::D3DCompile;
use windows::Win32::Graphics::Direct3D::*;
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::Dxgi::Common::*;
use windows::Win32::Graphics::Dxgi::*;
use windows::Win32::Graphics::Gdi::{GetStockObject, BLACK_BRUSH, HBRUSH};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::WindowsAndMessaging::*;

#[derive(Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SideCfg {
    /// "off", "auto" (while something is full screen on the main monitor) or "on"
    pub when: String,
    /// "flow", "picture", "one" or "strip"
    pub style: String,
    /// monitors to leave alone
    pub skip: Vec<String>,
    /// 0..100; the user's own choice, which no preset or shortcut changes
    pub brightness: f32,
    pub vivid: f32,
    pub smooth: f32,
    pub spread: f32,
    /// shortcut that turns it on and off
    pub key: String,
}

impl Default for SideCfg {
    fn default() -> Self {
        SideCfg { when: "auto".into(), style: "flow".into(), skip: vec![], brightness: 70.0, vivid: 40.0, smooth: 45.0, spread: 60.0, key: "Alt+W".into() }
    }
}

/// A small picture, one color per cell.
#[derive(Clone, Default)]
pub struct Grid {
    pub w: usize,
    pub h: usize,
    pub px: Vec<C>,
}
pub type Grids = Arc<Mutex<HashMap<String, Grid>>>;

// The main monitor is boiled down to this many cells first.
pub(crate) const SW: usize = 40;
pub(crate) const SH: usize = 18;

/// The part of the screen inside the black bars, in SW x SH cells (as light, plus a weight).
pub(crate) fn boil(s: &Screen, bars: [usize; 4]) -> Vec<(C, f32)> {
    let (x0, y0) = (bars[2], bars[0]);
    let (w, h) = (s.w - bars[2] - bars[3], s.h - bars[0] - bars[1]);
    let mut out = Vec::with_capacity(SW * SH);
    for y in 0..SH {
        for x in 0..SW {
            let (xa, xb) = (x0 + x * w / SW, x0 + ((x + 1) * w).div_ceil(SW).max(x * w / SW + 1));
            let (ya, yb) = (y0 + y * h / SH, y0 + ((y + 1) * h).div_ceil(SH).max(y * h / SH + 1));
            let (mut c, mut n) = (BLACK, 0.0f32);
            for yy in ya..yb {
                for xx in xa..xb {
                    let p = s.at(xx, yy);
                    c += C(p.0 * p.0, p.1 * p.1, p.2 * p.2);
                    n += 1.0;
                }
            }
            let c = c * (1.0 / n);
            // Color counts for more than grey, so a small neon sign still shows.
            let mn = c.0.min(c.1).min(c.2);
            out.push((c, 0.25 + (c.peak().sqrt() - mn.sqrt()) + 0.3 * c.peak().sqrt()));
        }
    }
    out
}

/// Where the cells of the boiled-down picture are, in heights of the main monitor.
pub(crate) fn cell_spots(aspect: f32) -> Vec<(f32, f32)> {
    (0..SW * SH).map(|k| (((k % SW) as f32 + 0.5) / SW as f32 * aspect, ((k / SW) as f32 + 0.5) / SH as f32)).collect()
}

/// For every cell of a side monitor: which spots (cells or lamps) it looks at, and how bright it is.
pub struct Lens {
    pub w: usize,
    pub h: usize,
    /// how many spots it was made for
    spots: usize,
    cells: Vec<(Vec<(u16, f32)>, f32)>,
}

/// The spots a place looks at, the nearest counting most, and their shares.
fn gather(at: (f32, f32), blur: f32, spots: &[(f32, f32)]) -> Vec<(u16, f32)> {
    let far = |s: &(f32, f32)| ((s.0 - at.0).powi(2) + (s.1 - at.1).powi(2)) / (2.0 * blur * blur);
    // Measured against the nearest spot, so there is always something to look at.
    let near = spots.iter().map(far).fold(f32::MAX, f32::min);
    let mut list = vec![];
    let mut sum = 0.0f32;
    for (i, s) in spots.iter().enumerate() {
        let k = (near - far(s)).exp();
        if k > 0.01 {
            list.push((i as u16, k));
            sum += k;
        }
    }
    for l in &mut list {
        l.1 /= sum;
    }
    list
}

impl Lens {
    pub fn new(main: &RECT, side: &RECT, style: &str, spread: f32, spots: &[(f32, f32)]) -> Lens {
        let size = |r: &RECT| ((r.right - r.left).max(1) as f32, (r.bottom - r.top).max(1) as f32);
        let ((mw, mh), (sw, sh)) = (size(main), size(side));
        let (w, h) = if sw >= sh { (28, ((28.0 * sh / sw).round() as usize).max(4)) } else { (((28.0 * sw / sh).round() as usize).max(4), 28) };
        let aspect = mw / mh;
        let mut cells = Vec::with_capacity(w * h);
        for y in 0..h {
            for x in 0..w {
                let (u, v) = ((x as f32 + 0.5) / w as f32, (y as f32 + 0.5) / h as f32);
                // Everything below is in heights of the main monitor, its top left corner is 0,0.
                let (at, blur, bright) = match style {
                    "one" => ((aspect / 2.0, 0.5), 50.0, 1.0),
                    "picture" => ((u * aspect, v), 0.05 + 0.28 * spread, 1.0),
                    _ => {
                        let p = ((side.left as f32 + u * sw - main.left as f32) / mh, (side.top as f32 + v * sh - main.top as f32) / mh);
                        let q = (p.0.clamp(0.0, aspect), p.1.clamp(0.0, 1.0));
                        let (dx, dy) = (q.0 - p.0, q.1 - p.1);
                        let d = dx.hypot(dy);
                        let blur = 0.09 + 0.10 * spread + 0.22 * d;
                        // Look a little way into the picture, not just at its rim. Lamps sit on the rim.
                        let k = if d > 1e-4 && style != "strip" { blur * 0.8 / d } else { 0.0 };
                        let reach = 0.25 + 2.2 * spread.powf(1.5);
                        ((q.0 + dx * k, q.1 + dy * k), blur, 1.0 / (1.0 + (d / reach).powi(2)))
                    }
                };
                cells.push((gather(at, blur, spots), bright));
            }
        }
        Lens { w, h, spots: spots.len(), cells }
    }

    /// For the glow over the main monitor itself: a grid of its own shape, every cell
    /// looking softly at what is around its own place.
    fn whole(aspect: f32, blur: f32, spots: &[(f32, f32)]) -> Lens {
        let (w, h) = (28, ((28.0 / aspect).round() as usize).max(4));
        let cells = (0..w * h).map(|k| (gather((((k % w) as f32 + 0.5) / w as f32 * aspect, ((k / w) as f32 + 0.5) / h as f32), blur, spots), 1.0)).collect();
        Lens { w, h, spots: spots.len(), cells }
    }

    /// The same soft look for single lights: each one says where it looks and how blurred.
    pub(crate) fn of_points(points: &[((f32, f32), f32)], spots: &[(f32, f32)]) -> Lens {
        Lens { w: points.len(), h: 1, spots: spots.len(), cells: points.iter().map(|&(at, blur)| (gather(at, blur, spots), 1.0)).collect() }
    }

    pub(crate) fn look(&self, src: &[(C, f32)], vivid: f32, gain: f32) -> Vec<C> {
        self.colors(src, vivid).map(|(c, bright)| c * (bright * gain)).collect()
    }

    /// The color of every cell, and how bright it is.
    fn colors<'a>(&'a self, src: &'a [(C, f32)], vivid: f32) -> impl Iterator<Item = (C, f32)> + 'a {
        self.cells.iter().map(move |(list, bright)| {
            let (mut c, mut n) = (BLACK, 1e-6f32);
            for (i, k) in list {
                let (p, q) = src[*i as usize];
                c += p * (k * q);
                n += k * q;
            }
            let c = c * (1.0 / n);
            (C(c.0.sqrt(), c.1.sqrt(), c.2.sqrt()).vivid(vivid), *bright)
        })
    }

    /// The same look at the screen, in time with the music: `lamps` looks at the light `beat`
    /// gives the lamps next to each cell, `main` is the main color of the screen.
    fn dance(&self, src: &[(C, f32)], vivid: f32, gain: f32, lamps: &Lens, beat: &[f32], main: C) -> Vec<C> {
        self.colors(src, vivid).zip(lamps.light(beat)).map(|((c, bright), b)| dye(c, main) * (bright * gain * b)).collect()
    }

    /// The light of the lamps around every cell.
    pub(crate) fn light<'a>(&'a self, beat: &'a [f32]) -> impl Iterator<Item = f32> + 'a {
        self.cells.iter().map(|(list, _)| list.iter().map(|(i, k)| beat.get(*i as usize).copied().unwrap_or(0.0) * k).sum())
    }
}

/// The same method for any set of places, kept running from picture to picture:
/// what IVY Glow and the cooler screen show of the main monitor.
#[derive(Default)]
pub struct Ambient {
    lens: Option<(Lens, f32)>,
    bars: Bars,
    /// one color per place
    pub soft: Vec<C>,
}

impl Ambient {
    /// After the places or their blur changed.
    pub fn forget(&mut self) {
        self.lens = None;
    }

    /// `points`: where each place looks, in heights of the screen, and how blurred.
    /// `vivid` and `smooth` as on the page of the side monitors, 0..100.
    pub fn step(&mut self, scr: &Screen, aspect: f32, points: impl FnOnce() -> Vec<((f32, f32), f32)>, vivid: f32, smooth: f32, dt: f32) {
        if !scr.ok() {
            return;
        }
        self.bars.update(scr, dt);
        // The bars were measured on a picture of another size: wait for them to catch up.
        let fits = self.bars.cur[0] + self.bars.cur[1] < scr.h && self.bars.cur[2] + self.bars.cur[3] < scr.w;
        let src = boil(scr, if fits { self.bars.cur } else { [0; 4] });
        if self.lens.as_ref().is_none_or(|l| l.1 != aspect) {
            self.lens = Some((Lens::of_points(&points(), &cell_spots(aspect)), aspect));
        }
        let Some((lens, _)) = &self.lens else { return };
        let to = lens.look(&src, vivid / 100.0 * 1.6, 1.0);
        glide(&mut self.soft, &to, dt, (smooth / 100.0).powi(2) * 2.0);
    }
}

/// The side monitors as they are to look right now. While a sync preset with an effect of
/// its own runs, they carry on that effect from the light strip, not the screen.
fn shown(c: &crate::config::Config) -> SideCfg {
    let mut side = c.side.clone();
    // The same for a personal preset whose effect is not made of the screen, unless it
    // picked a look of its own for the side monitors.
    let mine = c.mine.at.is_some() && c.glow.before.is_none() && side.style == "flow" && crate::modes::def(&c.mode).is_some_and(|d| crate::modes::needs(d, &c.modes.get(&c.mode).cloned().unwrap_or_default().vals) & crate::modes::SCREEN == 0);
    // A look chosen in a ready-made preset's own settings counts, too.
    let ready = crate::presets::active(c).is_some_and(|p| p.mode != "sync" && !mixes(c) && !c.sync.tweaks.get(p.id).is_some_and(|t| t.contains_key("/side/style")));
    if mine || ready {
        side.style = "strip".into();
    }
    side
}

/// The strip plays music in the colors of the screen.
fn mixes(c: &crate::config::Config) -> bool {
    c.modes.get(&c.mode).is_some_and(|m| crate::modes::mixes(&c.mode, m))
}

/// Then a preset has the side monitors dance along, whatever they show of the screen.
fn dances(c: &crate::config::Config) -> bool {
    c.glow.before.is_none() && (c.mine.at.is_some() || crate::presets::active(c).is_some()) && mixes(c)
}

/// Where the lamps are, in heights of the main monitor.
fn lamp_spots(sh: &Shared, aspect: f32) -> Vec<(f32, f32)> {
    let c = sh.cfg.lock().unwrap().clone();
    crate::engine::layout(&c).0.pts.iter().map(|p| (p.x * aspect, p.y)).collect()
}

/// The shortcut: away with it if it shows, up with it if it does not. While a sync preset
/// runs, it is that preset's own "Glow with this preset" switch and is remembered with it.
/// Otherwise the setting itself stays as it is.
pub fn toggle(sh: &Shared) {
    let on = sh.side_showing.load(Relaxed);
    let (preset, place) = {
        let c = sh.cfg.lock().unwrap();
        // The ambience shortcut is only for a while, so nothing is remembered then.
        let free = c.glow.before.is_none();
        (crate::presets::active(&c).filter(|_| free).map(|p| p.id), free && c.mine.at.is_some() && c.side.when != "auto")
    };
    if let Some(id) = preset {
        crate::presets::edit(sh, id, "/side_on", serde_json::json!(!on));
    } else if place {
        sh.change(|c| c.side.when = if on { "off" } else { "on" }.into());
    }
    sh.side_called.store(!on, Relaxed);
    sh.side_dismissed.store(on, Relaxed);
}

struct Win {
    live: Arc<AtomicBool>,
    rect: RECT,
    thread: std::thread::JoinHandle<()>,
}

/// Runs for as long as the program does.
pub fn run(sh: Arc<Shared>, latest: Arc<Mutex<Arc<Screen>>>, grids: Grids) {
    let mut wins: HashMap<String, Win> = HashMap::new();
    let mut lenses: HashMap<String, Lens> = HashMap::new();
    // which lamps the cells of each monitor are next to, and whether they dance with them
    let mut near: HashMap<String, Lens> = HashMap::new();
    let mut dance = false;
    // the strip's music has hits that must not be smoothed away
    let mut quick = false;
    let mut soft: HashMap<String, Vec<C>> = HashMap::new();
    let (mut cfg, mut main_name) = (SideCfg::default(), String::new());
    let (mut rev, mut screens) = (u64::MAX, u64::MAX);
    let mut all: Vec<Display> = vec![];
    let mut main: Option<Display> = None;
    let mut bars = Bars::default();
    let (mut full, mut misses, mut looked) = (false, 0, Instant::now() - Duration::from_secs(9));
    let mut last = Instant::now();
    let mut tended = Instant::now() - Duration::from_secs(9);
    while !sh.quit.load(Relaxed) {
        // ---- settings and monitors
        let (r, s) = (sh.rev.load(Relaxed), sh.screens.load(Relaxed));
        if r != rev || s != screens {
            let (new, name) = { let c = sh.cfg.lock().unwrap(); dance = dances(&c); quick = c.modes.get(&c.mode).map_or(c.mode == "eq", |m| crate::modes::quick(&c.mode, m)); (shown(&c), c.display.clone()) };
            near.clear();
            if s != screens || name != main_name {
                all = capture::displays();
                main = all.iter().find(|d| d.name == name).or_else(|| all.iter().find(|d| d.primary)).cloned();
                lenses.clear();
            }
            // Following the strip, the lamps may have been moved to other sides.
            if new.style != cfg.style || new.spread != cfg.spread || new.style == "strip" {
                lenses.clear();
            }
            // Not on the first look: the program may have started with the ambience already on.
            if rev != u64::MAX && new.when != cfg.when {
                sh.side_dismissed.store(false, Relaxed);
                sh.side_called.store(false, Relaxed);
            }
            (cfg, main_name, rev, screens) = (new, name, r, s);
        }
        let Some(m) = &main else {
            std::thread::sleep(Duration::from_millis(300));
            continue;
        };

        // ---- should it be showing?
        if cfg.when == "auto" && looked.elapsed() > Duration::from_millis(400) {
            looked = Instant::now();
            if crate::sys::full_screen_on(&m.rect) {
                full = true;
                misses = 0;
            } else {
                misses += 1;
                if misses >= 3 {
                    full = false;
                    sh.side_dismissed.store(false, Relaxed);
                }
            }
        }
        let show = !sh.away.load(Relaxed) && !sh.side_dismissed.load(Relaxed) && (sh.side_called.load(Relaxed) || cfg.when == "on" || cfg.when == "auto" && full);
        let view = sh.side_view.load(Relaxed) && sh.window_open.load(Relaxed);
        // The main monitor has a switch of its own, and a picture of its own.
        let over = !sh.away.load(Relaxed) && sh.main_glow.load(Relaxed);
        let over_name = format!("{}*", m.name);
        sh.side_showing.store(show, Relaxed);
        sh.side_want.store(show || view || over, Relaxed);

        // ---- one window per monitor
        if tended.elapsed() > Duration::from_millis(150) {
            tended = Instant::now();
            wins.retain(|_, w| !w.thread.is_finished());
            let sides = all.iter().filter(|d| d.name != m.name).map(|d| (d.name.clone(), d, show && !cfg.skip.contains(&d.name)));
            for (name, d, want) in sides.chain([(over_name.clone(), m, over)]) {
                match wins.get(&name) {
                    Some(w) if !want || w.rect != d.rect => w.live.store(false, Relaxed),
                    None if want => {
                        let live = Arc::new(AtomicBool::new(true));
                        let (l, g, sh, d2, key, main) = (live.clone(), grids.clone(), sh.clone(), d.clone(), name.clone(), name == over_name);
                        let thread = std::thread::Builder::new().name("side window".into()).spawn(move || {
                            if window(&d2, &key, main, &l, &g, &sh).is_err() {
                                // Not again at once, in case the graphics driver is restarting.
                                std::thread::sleep(Duration::from_secs(2));
                            }
                        });
                        if let Ok(thread) = thread {
                            wins.insert(name, Win { live, rect: d.rect, thread });
                        }
                    }
                    _ => {}
                }
            }
            for (n, w) in &wins {
                if *n != over_name && !all.iter().any(|d| d.name == *n && d.name != m.name) {
                    w.live.store(false, Relaxed);
                }
            }
        }
        if !show && !view && !over && wins.is_empty() {
            last = Instant::now();
            soft.clear();
            std::thread::sleep(Duration::from_millis(80));
            continue;
        }

        // ---- the colors
        let dt = last.elapsed().as_secs_f32().min(0.2);
        last = Instant::now();
        let scr = latest.lock().unwrap().clone();
        let lamps: Vec<(C, f32)> = if cfg.style == "strip" { sh.lamps.lock().unwrap().iter().map(|c| (C(c.0 * c.0, c.1 * c.1, c.2 * c.2), 0.2 + c.peak())).collect() } else { vec![] };
        // How long the colors take. What dances has its own rise and fall already.
        let calm = (cfg.smooth / 100.0).powi(2) * 2.0;
        let pace = |strip: bool| if quick && (strip || dance) { calm.min(0.05) } else { calm };
        let (beat, tone) = if dance && lamps.is_empty() { sh.beat.lock().unwrap().clone() } else { Default::default() };
        let aspect = (m.rect.right - m.rect.left) as f32 / (m.rect.bottom - m.rect.top).max(1) as f32;
        if scr.ok() || !lamps.is_empty() {
            bars.update(&scr, dt);
            // The bars were measured on a picture of another size: wait for them to catch up.
            let fits = bars.cur[0] + bars.cur[1] < scr.h && bars.cur[2] + bars.cur[3] < scr.w;
            let src = if scr.ok() { boil(&scr, if fits { bars.cur } else { [0; 4] }) } else { vec![(BLACK, 1.0); SW * SH] };
            let mut res = HashMap::new();
            for d in all.iter() {
                let own = d.name == m.name;
                let strip = !own && !lamps.is_empty();
                let from = if strip { &lamps } else { &src };
                if lenses.get(&d.name).is_some_and(|l| l.spots != from.len()) {
                    lenses.remove(&d.name);
                }
                let lens = lenses.entry(d.name.clone()).or_insert_with(|| {
                    if own {
                        Lens::new(&m.rect, &m.rect, "picture", 0.0, &cell_spots(aspect))
                    } else if strip {
                        Lens::new(&m.rect, &d.rect, "strip", cfg.spread / 100.0, &lamp_spots(&sh, aspect))
                    } else {
                        Lens::new(&m.rect, &d.rect, &cfg.style, cfg.spread / 100.0, &cell_spots(aspect))
                    }
                });
                if lens.spots != from.len() {
                    continue; // the number of lamps is being changed right now
                }
                let (vivid, gain) = (if own || strip { 0.0 } else { cfg.vivid / 100.0 * 1.6 }, if own { 1.0 } else { cfg.brightness / 100.0 });
                let to = if own || beat.is_empty() {
                    lens.look(from, vivid, gain)
                } else {
                    let by = near.entry(d.name.clone()).or_insert_with(|| Lens::new(&m.rect, &d.rect, "strip", cfg.spread / 100.0, &lamp_spots(&sh, aspect)));
                    if by.spots != beat.len() {
                        near.clear();
                        continue;
                    }
                    lens.dance(from, vivid, gain, by, &beat, tone)
                };
                let cur = soft.entry(d.name.clone()).or_default();
                glide(cur, &to, dt, if own { calm } else { pace(strip) });
                res.insert(d.name.clone(), Grid { w: lens.w, h: lens.h, px: cur.clone() });
            }
            if over || wins.contains_key(&over_name) {
                let strip = !lamps.is_empty();
                let from = if strip { &lamps } else { &src };
                if lenses.get(&over_name).is_some_and(|l| l.spots != from.len()) {
                    lenses.remove(&over_name);
                }
                let spread = cfg.spread / 100.0;
                let round = || Lens::whole(aspect, 0.2 + 0.2 * spread, &lamp_spots(&sh, aspect));
                let lens = lenses.entry(over_name.clone()).or_insert_with(|| {
                    if strip {
                        round()
                    } else {
                        let blur = if cfg.style == "one" { 50.0 } else { 0.08 + 0.28 * spread };
                        Lens::whole(aspect, blur, &cell_spots(aspect))
                    }
                });
                let by = (!beat.is_empty()).then(|| &*near.entry(over_name.clone()).or_insert_with(round));
                if lens.spots == from.len() && by.is_none_or(|b| b.spots == beat.len()) {
                    let (vivid, gain) = (if strip { 0.0 } else { cfg.vivid / 100.0 * 1.6 }, cfg.brightness / 100.0);
                    let to = match by {
                        Some(by) => lens.dance(from, vivid, gain, by, &beat, tone),
                        None => lens.look(from, vivid, gain),
                    };
                    let cur = soft.entry(over_name.clone()).or_default();
                    glide(cur, &to, dt, pace(strip));
                    res.insert(over_name.clone(), Grid { w: lens.w, h: lens.h, px: cur.clone() });
                }
            }
            *grids.lock().unwrap() = res;
        }
        std::thread::sleep(Duration::from_micros(15_800).saturating_sub(last.elapsed()));
    }
    for w in wins.values() {
        w.live.store(false, Relaxed);
    }
}

// ------------------------------------------------------------------ the window

const CLASS: PCWSTR = w!("IvyLightSide");

const SHADER: &str = r#"
cbuffer B : register(b0) { float2 size; float gain; float seed; };
Texture2D<float4> tex : register(t0);
SamplerState smp : register(s0);
struct V { float4 pos : SV_Position; float2 uv : TEXCOORD; };
V vs(uint i : SV_VertexID) { V v; v.uv = float2((i << 1) & 2, i & 2); v.pos = float4(v.uv * float2(2, -2) + float2(-1, 1), 0, 1); return v; }
float hash(float2 p) { float3 q = frac(float3(p.xyx) * 0.1031); q += dot(q, q.yzx + 33.33); return frac((q.x + q.y) * q.z); }
// Smooth in both directions, so the cells of the small picture cannot be seen.
float3 soft(float2 uv) {
  float2 p = uv * size - 0.5, f = frac(p), b = p - f;
  float2 f2 = f * f, f3 = f2 * f;
  float2 w0 = (1 - f) * (1 - f) * (1 - f) / 6, w1 = (4 - 6 * f2 + 3 * f3) / 6, w2 = (1 + 3 * f + 3 * f2 - 3 * f3) / 6, w3 = f3 / 6;
  float2 g0 = w0 + w1, g1 = w2 + w3;
  float2 a = (b - 0.5 + w1 / g0) / size, c = (b + 1.5 + w3 / g1) / size;
  return g0.y * (g0.x * tex.Sample(smp, a).rgb + g1.x * tex.Sample(smp, float2(c.x, a.y)).rgb)
       + g1.y * (g0.x * tex.Sample(smp, float2(a.x, c.y)).rgb + g1.x * tex.Sample(smp, c).rgb);
}
float4 ps(V v) : SV_Target {
  float3 c = soft(v.uv) * gain;
  // A grain finer than one step of brightness hides the bands that dark blends would show.
  float2 q = v.pos.xy + seed * 61.7;
  float3 n = float3(hash(q) + hash(q + 17.3), hash(q + 5.1) + hash(q + 29.9), hash(q + 11.7) + hash(q + 41.3)) - 1;
  return float4(c + n / 255.0 * saturate(c * 60), 1);
}
"#;

fn compile(entry: PCSTR, target: PCSTR) -> Result<ID3DBlob> {
    let mut b = None;
    unsafe { D3DCompile(SHADER.as_ptr() as *const _, SHADER.len(), None, None, None, entry, target, 0, 0, &mut b, None)? };
    Ok(b.unwrap())
}

fn wide(w: &[u16]) -> String {
    String::from_utf16_lossy(&w[..w.iter().position(|c| *c == 0).unwrap_or(w.len())])
}

thread_local! {
    static DOUBLE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

unsafe extern "system" fn proc(h: HWND, m: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match m {
        // Clicking it must never take the keyboard away from the game.
        WM_MOUSEACTIVATE => LRESULT(MA_NOACTIVATE as isize),
        WM_LBUTTONDBLCLK => {
            DOUBLE.set(true);
            LRESULT(0)
        }
        WM_CLOSE => LRESULT(0),
        _ => DefWindowProcW(h, m, wp, lp),
    }
}

struct Closer(HWND);
impl Drop for Closer {
    fn drop(&mut self) {
        unsafe {
            let _ = DestroyWindow(self.0);
        }
    }
}

/// `key` is its picture among `grids`; `main` for the one over the main monitor.
fn window(d: &Display, key: &str, main: bool, live: &AtomicBool, grids: &Grids, sh: &Shared) -> Result<()> {
    unsafe {
        // ---- the graphics card this monitor is plugged into
        let f: IDXGIFactory2 = CreateDXGIFactory1()?;
        let mut card = None;
        'find: for a in 0.. {
            let Ok(ad) = f.EnumAdapters1(a) else { break };
            for o in 0.. {
                let Ok(out) = ad.EnumOutputs(o) else { break };
                if wide(&out.GetDesc()?.DeviceName) == d.name {
                    card = Some(ad.clone());
                    break 'find;
                }
            }
        }
        let card = card.ok_or_else(|| windows::core::Error::from_hresult(DXGI_ERROR_NOT_FOUND))?;
        let (mut dev, mut ctx) = (None, None);
        D3D11CreateDevice(&card, D3D_DRIVER_TYPE_UNKNOWN, HMODULE::default(), D3D11_CREATE_DEVICE_BGRA_SUPPORT, None, D3D11_SDK_VERSION, Some(&mut dev), None, Some(&mut ctx))?;
        let (dev, ctx) = (dev.unwrap(), ctx.unwrap());
        if let Ok(x) = dev.cast::<IDXGIDevice1>() {
            // The game comes first.
            let _ = x.SetGPUThreadPriority(-2);
            let _ = x.SetMaximumFrameLatency(1);
        }

        // ---- the window
        let inst: HINSTANCE = GetModuleHandleW(None)?.into();
        let wc = WNDCLASSW { style: CS_DBLCLKS, lpfnWndProc: Some(proc), hInstance: inst, lpszClassName: CLASS, hbrBackground: HBRUSH(GetStockObject(BLACK_BRUSH).0), hCursor: LoadCursorW(None, IDC_ARROW)?, ..Default::default() };
        RegisterClassW(&wc);
        let (rw, rh) = (d.rect.right - d.rect.left, d.rect.bottom - d.rect.top);
        let win = Closer(CreateWindowExW(WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE, CLASS, w!("IVY Light side monitor"), WS_POPUP, d.rect.left, d.rect.top, rw, rh, None, None, Some(inst), None)?);
        if main {
            // The capture must go on seeing the game behind it, not the glow itself.
            SetWindowDisplayAffinity(win.0, WDA_EXCLUDEFROMCAPTURE)?;
        }
        let desc = DXGI_SWAP_CHAIN_DESC1 {
            Width: rw as u32,
            Height: rh as u32,
            Format: DXGI_FORMAT_B8G8R8A8_UNORM,
            SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
            BufferUsage: DXGI_USAGE_RENDER_TARGET_OUTPUT,
            BufferCount: 2,
            SwapEffect: DXGI_SWAP_EFFECT_FLIP_DISCARD,
            ..Default::default()
        };
        let chain = f.CreateSwapChainForHwnd(&dev, win.0, &desc, None, None)?;
        let _ = f.MakeWindowAssociation(win.0, DXGI_MWA_NO_ALT_ENTER);
        let back: ID3D11Texture2D = chain.GetBuffer(0)?;
        let mut target = None;
        dev.CreateRenderTargetView(&back, None, Some(&mut target))?;

        // ---- what draws the small picture large
        let (vb, pb) = (compile(windows::core::s!("vs"), windows::core::s!("vs_4_0"))?, compile(windows::core::s!("ps"), windows::core::s!("ps_4_0"))?);
        let code = |b: &ID3DBlob| std::slice::from_raw_parts(b.GetBufferPointer() as *const u8, b.GetBufferSize());
        let (mut vs, mut ps) = (None, None);
        dev.CreateVertexShader(code(&vb), None, Some(&mut vs))?;
        dev.CreatePixelShader(code(&pb), None, Some(&mut ps))?;
        let mut smp = None;
        dev.CreateSamplerState(&D3D11_SAMPLER_DESC { Filter: D3D11_FILTER_MIN_MAG_MIP_LINEAR, AddressU: D3D11_TEXTURE_ADDRESS_CLAMP, AddressV: D3D11_TEXTURE_ADDRESS_CLAMP, AddressW: D3D11_TEXTURE_ADDRESS_CLAMP, MaxLOD: f32::MAX, ..Default::default() }, Some(&mut smp))?;
        let mut cb = None;
        dev.CreateBuffer(&D3D11_BUFFER_DESC { ByteWidth: 16, Usage: D3D11_USAGE_DEFAULT, BindFlags: D3D11_BIND_CONSTANT_BUFFER.0 as u32, ..Default::default() }, None, Some(&mut cb))?;
        let cb = cb.unwrap();
        ctx.IASetPrimitiveTopology(D3D11_PRIMITIVE_TOPOLOGY_TRIANGLELIST);
        ctx.VSSetShader(&vs.unwrap(), None);
        ctx.PSSetShader(&ps.unwrap(), None);
        ctx.PSSetSamplers(0, Some(&[smp]));
        ctx.PSSetConstantBuffers(0, Some(&[Some(cb.clone())]));
        ctx.RSSetViewports(Some(&[D3D11_VIEWPORT { Width: rw as f32, Height: rh as f32, MaxDepth: 1.0, ..Default::default() }]));

        let mut tex: Option<(ID3D11Texture2D, usize, usize)> = None;
        let _ = ShowWindow(win.0, SW_SHOWNOACTIVATE);
        let (mut gain, mut last, mut top) = (0.0f32, Instant::now(), Instant::now());
        let (mut mouse, mut moved, mut hidden) = ((0, 0), Instant::now(), false);
        let mut n = 0u32;
        loop {
            let mut m = MSG::default();
            while PeekMessageW(&mut m, None, 0, 0, PM_REMOVE).as_bool() {
                DispatchMessageW(&m);
            }
            if DOUBLE.take() {
                if main {
                    sh.main_glow.store(false, Relaxed);
                } else {
                    sh.side_called.store(false, Relaxed);
                    sh.side_dismissed.store(true, Relaxed);
                }
            }
            let dt = last.elapsed().as_secs_f32().min(0.1);
            last = Instant::now();
            let on = live.load(Relaxed) && !sh.quit.load(Relaxed);
            gain = if on { (gain + dt / 0.8).min(1.0) } else { gain - dt / 0.35 };
            if gain <= 0.0 && !on {
                return Ok(());
            }
            // Other always-on-top things, the taskbar above all, like to climb back up.
            if top.elapsed() > Duration::from_secs(1) {
                top = Instant::now();
                let _ = SetWindowPos(win.0, Some(HWND_TOPMOST), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
                // A monitor dimmed by a dark layer stays dimmed.
                crate::bright::raise();
            }
            // A pointer left lying on it disappears after a moment.
            let p = crate::sys::pointer();
            if p != mouse {
                (mouse, moved) = (p, Instant::now());
            }
            let here = p.0 >= d.rect.left && p.0 < d.rect.right && p.1 >= d.rect.top && p.1 < d.rect.bottom;
            let hide = here && moved.elapsed() > Duration::from_millis(2500);
            if hide != hidden && here {
                SetCursor(if hide { None } else { LoadCursorW(None, IDC_ARROW).ok() });
            }
            hidden = hide;

            let g = grids.lock().unwrap().get(key).cloned();
            if let Some(g) = g.filter(|g| g.w * g.h > 0 && g.px.len() == g.w * g.h) {
                if tex.as_ref().is_none_or(|t| (t.1, t.2) != (g.w, g.h)) {
                    let td = D3D11_TEXTURE2D_DESC { Width: g.w as u32, Height: g.h as u32, MipLevels: 1, ArraySize: 1, Format: DXGI_FORMAT_R16G16B16A16_UNORM, SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 }, Usage: D3D11_USAGE_DEFAULT, BindFlags: D3D11_BIND_SHADER_RESOURCE.0 as u32, ..Default::default() };
                    let (mut t, mut v) = (None, None);
                    dev.CreateTexture2D(&td, None, Some(&mut t))?;
                    let t = t.unwrap();
                    dev.CreateShaderResourceView(&t, None, Some(&mut v))?;
                    ctx.PSSetShaderResources(0, Some(&[v]));
                    tex = Some((t, g.w, g.h));
                }
                let f = |v: f32| (v.clamp(0.0, 1.0) * 65535.0) as u16;
                let raw: Vec<[u16; 4]> = g.px.iter().map(|c| [f(c.0), f(c.1), f(c.2), 65535]).collect();
                ctx.UpdateSubresource(&tex.as_ref().unwrap().0, 0, None, raw.as_ptr() as *const _, g.w as u32 * 8, 0);
                n = (n + 1) % 64;
                let k = [g.w as f32, g.h as f32, ease(gain), n as f32];
                ctx.UpdateSubresource(&cb, 0, None, k.as_ptr() as *const _, 0, 0);
                ctx.OMSetRenderTargets(Some(&[target.clone()]), None);
                ctx.Draw(3, 0);
            } else {
                ctx.ClearRenderTargetView(target.as_ref().unwrap(), &[0.0, 0.0, 0.0, 1.0]);
            }
            chain.Present(1, DXGI_PRESENT(0)).ok()?;
            // Fast monitors do not need more than this either.
            std::thread::sleep(Duration::from_millis(14).saturating_sub(last.elapsed()));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn r(l: i32, t: i32, w: i32, h: i32) -> RECT {
        RECT { left: l, top: t, right: l + w, bottom: t + h }
    }
    /// Left half red, right half blue, green stripe along the bottom right.
    fn game() -> Screen {
        let (w, h) = (107, 45);
        let px = (0..w * h).map(|i| { let (x, y) = (i % w, i / w); if x < w / 2 { C(1.0, 0.0, 0.0) } else if y > 32 { C(0.0, 1.0, 0.0) } else { C(0.0, 0.0, 1.0) } }).collect();
        Screen { w, h, px }
    }
    fn see(style: &str, side: RECT) -> (Lens, Vec<C>) {
        let l = Lens::new(&r(0, 0, 3440, 1440), &side, style, 0.6, &cell_spots(3440.0 / 1440.0));
        let v = l.look(&boil(&game(), [0; 4]), 0.0, 1.0);
        (l, v)
    }
    #[test]
    fn colors_flow_from_the_nearest_edge() {
        // The user's desk: an upright monitor on the left, a flat one below.
        let (l, v) = see("flow", r(-1080, 101, 1080, 1920));
        assert!(l.h > l.w);
        for c in &v {
            assert!(c.0 > 0.3 && c.2 < 0.1, "left monitor should be red: {c:?}");
        }
        // Next to the game it is brighter than far away from it.
        assert!(v[5 * l.w + l.w - 1].0 > v[5 * l.w].0 + 0.05);
        let (l, v) = see("flow", r(862, 1440, 1920, 1080));
        let (a, b) = (v[0], v[l.w - 1]);
        assert!(a.0 > 0.4 && a.0 > a.1 * 2.0, "bottom left should be red: {a:?}");
        assert!(b.1 > 0.4 && b.1 > b.0 * 2.0, "bottom right should be green: {b:?}");
    }
    #[test]
    fn follows_the_strip() {
        // Left lamps yellow, the rest blue: the left monitor turns yellow, and nothing stays black.
        let lay = crate::layout::Layout::new(15, 41, 15, 0, true, 3440.0 / 1440.0);
        let spots: Vec<_> = lay.pts.iter().map(|p| (p.x * lay.aspect, p.y)).collect();
        let lamps: Vec<_> = (0..71).map(|i| (if i < 15 { C(1.0, 0.8, 0.0) } else { C(0.0, 0.0, 1.0) }, 1.0)).collect();
        let main = r(0, 0, 3440, 1440);
        let l = Lens::new(&main, &r(-1080, 101, 1080, 1920), "strip", 0.6, &spots);
        let v = l.look(&lamps, 0.0, 1.0);
        assert!(v.iter().skip(l.w * 6).all(|c| c.0 > 0.3 && c.0 > c.2), "{:?}", v[l.w * 6]);
        let l = Lens::new(&main, &r(862, 1440, 1920, 1080), "strip", 0.6, &spots);
        assert!(l.look(&lamps, 0.0, 1.0).iter().all(|c| c.peak() > 0.2));
    }
    #[test]
    fn other_styles() {
        let (_, v) = see("one", r(-1080, 101, 1080, 1920));
        assert!(v.iter().all(|c| (c.0 - v[0].0).abs() < 0.01 && (c.2 - v[0].2).abs() < 0.01));
        let (l, v) = see("picture", r(-1080, 101, 1080, 1920));
        assert!(v[0].0 > 0.8 && v[l.w - 1].2 > 0.8, "a small copy keeps left and right");
    }
    #[test]
    fn a_preset_lends_its_colors() {
        let sh = Shared::default();
        let style = || shown(&sh.cfg.lock().unwrap()).style;
        assert_eq!(style(), "flow");
        crate::presets::apply(&sh, "lava");
        assert_eq!(style(), "strip");
        // Switching the glow on and off leaves the preset alone.
        toggle(&sh);
        assert!(crate::presets::active(&sh.cfg.lock().unwrap()).is_some_and(|p| p.id == "lava"));
        crate::presets::apply(&sh, "screen");
        assert_eq!(style(), "flow");
        crate::presets::stop(&sh);
        assert_eq!(style(), "flow");
    }
    #[test]
    fn the_ambience_always_flows_out_of_the_screen() {
        let sh = Shared::default();
        let style = || shown(&sh.cfg.lock().unwrap()).style;
        // Whatever ran before: a personal preset that follows the strip ...
        sh.change(|c| {
            c.mine.tidy();
            c.mode = "gradient".into();
            c.side.style = "strip".into();
        });
        crate::mine::load(&sh, 2);
        for _ in 0..3 {
            crate::glow::toggle_ambience(&sh);
            assert_eq!(style(), "flow");
            crate::glow::toggle_ambience(&sh);
            assert_eq!(style(), "strip", "the personal preset has its own look back");
        }
        assert_eq!(sh.cfg.lock().unwrap().mine.places[2].look.as_ref().unwrap().side.style, "strip");
        // ... a ready-made one, or a detour over others.
        crate::presets::edit(&sh, "fire", "/side/style", serde_json::json!("strip"));
        crate::presets::apply(&sh, "fire");
        crate::glow::toggle_ambience(&sh);
        assert_eq!(style(), "flow");
        crate::glow::toggle_ambience(&sh);
        assert_eq!(style(), "strip");
        crate::presets::apply(&sh, "screen");
        assert_eq!(style(), "flow");
        crate::presets::apply(&sh, "lava");
        crate::presets::apply(&sh, "screen");
        assert_eq!(style(), "flow");
        // Another look is there only for who picks it in Screen Ambience itself.
        crate::presets::edit(&sh, "screen", "/side/style", serde_json::json!("picture"));
        assert_eq!(style(), "picture");
        crate::presets::edit(&sh, "screen", "/side/style", serde_json::Value::Null);
        assert_eq!(style(), "flow");
        crate::presets::stop(&sh);
        assert_eq!(style(), "strip", "back in the personal preset");
        crate::presets::edit(&sh, "screen", "/side/style", serde_json::json!("picture"));
        crate::glow::toggle_ambience(&sh);
        assert_eq!(style(), "picture");
        crate::glow::toggle_ambience(&sh);
        assert_eq!(style(), "strip");
    }
    #[test]
    fn they_dance_in_the_colors_of_the_screen() {
        let aspect = 3440.0 / 1440.0;
        let (main, side) = (r(0, 0, 3440, 1440), r(-1080, 101, 1080, 1920));
        let (l, _) = see("flow", side);
        let lay = crate::layout::Layout::new(15, 41, 15, 0, true, aspect);
        let spots: Vec<_> = lay.pts.iter().map(|p| (p.x * aspect, p.y)).collect();
        let near = Lens::new(&main, &side, "strip", 0.6, &spots);
        let src = boil(&game(), [0; 4]);
        let (loud, quiet) = (l.dance(&src, 0.0, 1.0, &near, &[1.0; 71], BLACK), l.dance(&src, 0.0, 1.0, &near, &[0.0; 71], BLACK));
        assert!(loud.iter().all(|c| c.0 > 0.3 && c.2 < 0.1) && quiet.iter().all(|c| c.peak() == 0.0));
        // Only the lamps beside the monitor count: the right side of the strip is far away.
        let right: Vec<f32> = (0..71).map(|i| if i > 55 { 1.0 } else { 0.0 }).collect();
        assert!(l.dance(&src, 0.0, 1.0, &near, &right, BLACK).iter().all(|c| c.peak() < 0.05));
    }
    #[test]
    fn the_shortcut_is_the_presets_own_switch() {
        let sh = Shared::default();
        crate::presets::apply(&sh, "lava");
        let kept = |id: &str| sh.cfg.lock().unwrap().sync.tweaks.get(id).and_then(|t| t.get("/side_on").cloned());
        toggle(&sh);
        assert!(sh.side_called.load(Relaxed) && kept("lava") == Some(true.into()));
        // It comes back with the preset.
        crate::presets::apply(&sh, "snow");
        assert!(!sh.side_called.load(Relaxed) && kept("snow").is_none());
        crate::presets::apply(&sh, "lava");
        assert!(sh.side_called.load(Relaxed));
        // While the ambience shortcut has taken over, nothing is remembered.
        crate::glow::toggle_ambience(&sh);
        sh.side_showing.store(true, Relaxed);
        toggle(&sh);
        assert!(sh.side_dismissed.load(Relaxed) && kept("screen").is_none());
        // A look picked in the preset's own settings is the one that shows.
        crate::glow::toggle_ambience(&sh);
        crate::presets::edit(&sh, "lava", "/side/style", serde_json::json!("picture"));
        assert_eq!(shown(&sh.cfg.lock().unwrap()).style, "picture");
    }
    #[test]
    fn the_main_monitor_glows_in_the_same_colors() {
        let aspect = 3440.0 / 1440.0;
        let l = Lens::whole(aspect, 0.3, &cell_spots(aspect));
        let v = l.look(&boil(&game(), [0; 4]), 0.0, 1.0);
        assert_eq!(v.len(), l.w * l.h);
        assert!(l.w > l.h && v[0].0 > 0.8 && v[l.w - 1].2 > 0.8, "left stays red, right blue");
    }
    #[test]
    fn black_bars_are_left_out() {
        let mut s = game();
        for x in 0..s.w { for y in 0..6 { s.px[y * s.w + x] = BLACK; s.px[(s.h - 1 - y) * s.w + x] = BLACK; } }
        let src = boil(&s, [6, 6, 0, 0]);
        assert_eq!(src.len(), SW * SH);
        assert!(src.iter().all(|c| c.0.peak() > 0.5));
    }
}
