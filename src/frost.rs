//! IVY Frost: plays pictures and loops on the water cooler's screen.
use crate::cooler::{self, Cooler, SIDE};
use crate::color::{mix, C};
use crate::config::Config;
use crate::layout::Layout;
use crate::engine::Shared;
use crate::presets;
use crate::media;
use crate::overlay::{self, Item, Now, OverlayCfg, Painter};
use crate::video::{Img, Reader};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::Ordering::Relaxed;
use std::sync::mpsc::{channel, Receiver};
use std::sync::Arc;
use std::time::{Duration, Instant};

/// How one picture is shown. Kept for each picture on its own.
#[derive(Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Look {
    /// 1 = fills the screen
    pub zoom: f32,
    /// -1..1, which part is seen
    pub x: f32,
    pub y: f32,
    /// quarter turns, clockwise
    pub turn: u8,
    pub mirror: bool,
    pub flip: bool,
    /// what happens at the end: "auto", "plain", "blend" or "back"
    pub ends: String,
    pub speed: f32,
}
impl Default for Look {
    fn default() -> Self {
        Look { zoom: 1.0, x: 0.0, y: 0.0, turn: 0, mirror: false, flip: false, ends: "auto".into(), speed: 1.0 }
    }
}

#[derive(Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct FrostCfg {
    pub on: bool,
    pub item: String,
    pub looks: HashMap<String, Look>,
    /// quarter turns of the whole screen, for how the cooler is mounted
    pub mount: u8,
    /// 0..100
    pub brightness: f32,
    /// degrees
    pub hue: f32,
    /// 100 = as it is
    pub sat: f32,
    pub overlay: OverlayCfg,
    pub favs: Vec<String>,
    /// minutes, 0 = off
    pub shuffle: f32,
    /// how the live screen is shown, as IVY Glow's looks; empty = the same as IVY Glow
    pub screen_look: String,
    /// 0..100: how softly "Color, like the PC" follows the music
    pub calm: f32,
}
impl Default for FrostCfg {
    fn default() -> Self {
        FrostCfg { on: true, item: "ivy:ivy".into(), looks: HashMap::new(), mount: 0, brightness: 100.0, hue: 0.0, sat: 100.0, overlay: Default::default(), favs: vec![], shuffle: 0.0, screen_look: String::new(), calm: 50.0 }
    }
}

impl FrostCfg {
    /// How much longer the light of "Color, like the PC" takes to come up and to die away with
    /// this smoothing. At 20 it is as it was before there was a setting. Coming up is slowed down
    /// less, or a beat would be over before it is seen. Disco is not touched by this: the user
    /// finds it perfect as it is.
    pub fn slow(&self) -> (f32, f32) {
        if self.item == DISCO_ITEM {
            return (1.0, 1.0);
        }
        let slow = 2f32.powf((self.calm - 20.0) / 28.0);
        (slow.powf(0.7), slow)
    }

    pub fn tidy(&mut self) {
        self.calm = if self.calm.is_finite() { self.calm.clamp(0.0, 100.0) } else { 50.0 };
        self.mount %= 4;
        self.brightness = self.brightness.clamp(5.0, 100.0);
        self.hue = self.hue.clamp(-180.0, 180.0);
        self.sat = self.sat.clamp(0.0, 200.0);
        self.shuffle = self.shuffle.clamp(0.0, 240.0);
        self.overlay.items.truncate(40);
        for l in self.looks.values_mut() {
            l.zoom = l.zoom.clamp(0.3, 6.0);
            l.speed = l.speed.clamp(0.1, 4.0);
            (l.x, l.y, l.turn) = (l.x.clamp(-1.0, 1.0), l.y.clamp(-1.0, 1.0), l.turn % 4);
        }
        for i in &mut self.overlay.items {
            (i.x, i.y, i.size, i.thick) = (i.x.clamp(-40.0, 360.0), i.y.clamp(-40.0, 360.0), i.size.clamp(6.0, 320.0), i.thick.clamp(1.0, 60.0));
        }
    }
}

// ------------------------------------------------------------------ the library

#[derive(Clone, Serialize)]
pub struct Entry {
    pub id: String,
    pub name: String,
    pub group: &'static str,
    pub still: bool,
}

pub fn media_dir() -> PathBuf {
    let exe = std::env::current_exe().unwrap_or_default();
    let here = exe.parent().map(|p| p.join("media")).unwrap_or_default();
    // While developing, the program runs from target/<kind>/.
    if here.exists() { here } else { exe.ancestors().nth(3).map(|p| p.join("app/media")).unwrap_or(here) }
}
pub fn mine_dir() -> PathBuf {
    crate::config::dir().join("frost")
}

pub const GROUPS: &[(char, &str)] = &[('a', "Tech"), ('b', "Dials"), ('c', "Neon"), ('d', "Space & Nature"), ('e', "Dreamy"), ('y', "Plain Colors")];

/// Not a file: the colors of what is on the main monitor, live.
pub const SCREEN_ITEM: &str = "screen:ambience";
/// The screen is boiled down to this many colors each way for the cooler. Few is enough:
/// every one of them is already a wide, soft look at the screen.
pub const GRID: usize = 12;

/// Where those colors look on a screen of this shape. The same looks as IVY Glow's: the
/// whole picture, one color, or carrying on from the left or right edge like a gradient.
pub fn screen_places(look: &str, spread: f32, aspect: f32) -> Vec<((f32, f32), f32)> {
    let mid = |k: usize| (k as f32 + 0.5) / GRID as f32;
    (0..GRID * GRID).map(|k| crate::glow::screen_place(look, spread, aspect, (mid(k % GRID), mid(k / GRID)))).collect()
}

/// The few colors spread over the cooler as one soft wash. A cubic curve through four
/// neighbors, so no square, edge or bright spot of the small picture shows.
pub fn blow_up(grid: &[C]) -> Img {
    let n = SIDE;
    let mut px = vec![0u8; n * n * 3];
    if grid.len() == GRID * GRID {
        // For every pixel of a line: the four colors around it and their shares.
        let at: Vec<([usize; 4], [f32; 4])> = (0..n)
            .map(|i| {
                let p = ((i as f32 + 0.5) / n as f32 * GRID as f32 - 0.5).clamp(0.0, GRID as f32 - 1.0);
                let (k, t) = (p as usize, p.fract());
                let shares = [(1.0 - t).powi(3), 3.0 * t.powi(3) - 6.0 * t * t + 4.0, -3.0 * t.powi(3) + 3.0 * t * t + 3.0 * t + 1.0, t.powi(3)];
                (std::array::from_fn(|j| (k + j).saturating_sub(1).min(GRID - 1)), shares.map(|s| s / 6.0))
            })
            .collect();
        let mix = |c: [C; 4], s: &[f32; 4]| c[0] * s[0] + c[1] * s[1] + c[2] * s[2] + c[3] * s[3];
        // Sideways first, then downwards.
        let wide: Vec<C> = (0..GRID).flat_map(|r| at.iter().map(move |(i, s)| (r, i, s))).map(|(r, i, s)| mix(i.map(|i| grid[r * GRID + i]), s)).collect();
        for (y, (rows, s)) in at.iter().enumerate() {
            for x in 0..n {
                let c = mix(rows.map(|r| wide[r * n + x]), s).clamp();
                px[(y * n + x) * 3..][..3].copy_from_slice(&c.bytes());
            }
        }
    }
    Img { w: n, h: n, px }
}

/// Not a file either: the gauges of IVY Light's PC Load & Heat, with the numbers.
pub const LOAD_ITEM: &str = "screen:load";
/// Colors of one gauge, from bottom to top.
pub const BARS: usize = 48;

/// The two gauges as they stand on the strip: BARS colors of its left side from the
/// bottom up, then BARS of its right side.
pub fn gauge_bars(lay: &Layout, out: &[C]) -> Vec<C> {
    let mut all = Vec::with_capacity(2 * BARS);
    for right in [false, true] {
        let mut side: Vec<(f32, C)> = lay.pts.iter().zip(out).filter(|(p, _)| (p.t > 0.5) == right).map(|(p, c)| (1.0 - p.m, *c)).collect();
        side.sort_by(|a, b| a.0.total_cmp(&b.0));
        for j in 0..BARS {
            let h = (j as f32 + 0.5) / BARS as f32;
            let k = side.partition_point(|s| s.0 < h);
            let c = match (k.checked_sub(1).and_then(|k| side.get(k)), side.get(k)) {
                (Some(a), Some(b)) => mix(a.1, b.1, (h - a.0) / (b.0 - a.0).max(1e-4)),
                (Some(a), None) => a.1,
                (None, Some(b)) => b.1,
                (None, None) => C(0.0, 0.0, 0.0),
            };
            all.push(c.clamp());
        }
    }
    all
}

/// The picture behind the numbers: a gauge at each edge, as the strip stands at the sides
/// of the monitor, with a soft glow towards the middle.
pub fn gauge_picture(bars: &[C]) -> Img {
    let n = SIDE;
    let mut px = vec![0u8; n * n * 3];
    if bars.len() == 2 * BARS {
        // the bar: from y = TOP to y = END, this thick, round at both ends
        const TOP: f32 = 24.0;
        const END: f32 = 296.0;
        const R: f32 = 14.0;
        for y in 0..n {
            let fy = y as f32 + 0.5;
            let at = (((END - fy) / (END - TOP)) * BARS as f32 - 0.5).clamp(0.0, BARS as f32 - 1.0);
            let (lo, hi) = (at as usize, (at as usize + 1).min(BARS - 1));
            let past = fy - fy.clamp(TOP + R, END - R);
            for side in 0..2 {
                let col = mix(bars[side * BARS + lo], bars[side * BARS + hi], at.fract());
                let cx = if side == 0 { 12.0 + R } else { n as f32 - 12.0 - R };
                let half = n / 2;
                for x in side * half..(side + 1) * half {
                    let d = ((x as f32 + 0.5 - cx).powi(2) + past * past).sqrt() - R;
                    let on = (0.5 - d).clamp(0.0, 1.0);
                    let glow = 0.32 * (-d.max(0.0) / 36.0).exp();
                    // An empty gauge can still be seen.
                    let body = C(col.0.max(0.07), col.1.max(0.07), col.2.max(0.08));
                    let c = mix(col * glow, body, on).clamp();
                    px[(y * n + x) * 3..][..3].copy_from_slice(&c.bytes());
                }
            }
        }
    }
    Img { w: n, h: n, px }
}

/// PC Load & Heat once more, as nothing but color: green when cool or idle, red when hot
/// or busy, the same as the lights inside the PC.
pub const HEAT_ITEM: &str = "screen:heat";

/// The color filling the screen, a little deeper towards the corners.
pub fn heat_picture(colors: &[C]) -> Img {
    let n = SIDE;
    let mut px = vec![0u8; n * n * 3];
    if let Some(&col) = colors.first() {
        let mid = n as f32 / 2.0;
        for y in 0..n {
            for x in 0..n {
                let far = ((x as f32 + 0.5 - mid).powi(2) + (y as f32 + 0.5 - mid).powi(2)) / (2.0 * mid * mid);
                px[(y * n + x) * 3..][..3].copy_from_slice(&(col * (1.0 - 0.45 * far)).clamp().bytes());
            }
        }
    }
    Img { w: n, h: n, px }
}

/// The light of "Spin" on the cooler: one ring, turning in step with the fans.
pub const SPIN_ITEM: &str = "screen:spin";
/// What the lights in the PC show, as if the cooler's screen were one more of them: with
/// music in the colors of the screen, those colors in time with bass and treble.
pub const GLOW_ITEM: &str = "screen:glow";
/// Fog with laser beams behind it, in the same colors: see `disco.rs`.
pub const DISCO_ITEM: &str = "screen:disco";
/// Places around that ring. Their colors run into each other, so none can be seen.
pub const SPIN_PLACES: usize = 72;

pub fn spin_picture(ring: &[C]) -> Img {
    // Where every dot of the screen looks on the ring, and how much of its light it gets.
    static SPOTS: std::sync::OnceLock<Vec<(f32, f32)>> = std::sync::OnceLock::new();
    let n = SIDE;
    let spots = SPOTS.get_or_init(|| {
        let mid = n as f32 / 2.0;
        (0..n * n)
            .map(|k| {
                let (x, y) = ((k % n) as f32 + 0.5 - mid, (k / n) as f32 + 0.5 - mid);
                let r = x.hypot(y) / mid;
                // Clockwise from the top, like a clock.
                let turn = (x.atan2(-y) / std::f32::consts::TAU).rem_euclid(1.0);
                let glow = if r < 0.8 { 0.34 * (r / 0.8).powi(3) } else { 0.34 * (1.0 - (r - 0.8) / 0.5).max(0.0) };
                (turn, crate::color::bump(r - 0.8, 0.15).max(glow))
            })
            .collect()
    });
    let mut px = vec![0u8; n * n * 3];
    if !ring.is_empty() {
        for (p, &(turn, light)) in px.chunks_exact_mut(3).zip(spots) {
            let at = turn * ring.len() as f32;
            let (i, k) = (at as usize % ring.len(), at.fract());
            let col = ring[i] * (1.0 - k) + ring[(i + 1) % ring.len()] * k;
            p.copy_from_slice(&(col * light).clamp().bytes());
        }
    }
    Img { w: n, h: n, px }
}

/// The numbers that go with the gauges, after what IVY Light was told to show on each side.
pub fn load_overlay(c: &Config) -> OverlayCfg {
    let m = c.modes.get("load").cloned().unwrap_or_default();
    let Some(def) = crate::modes::def("load") else { return c.frost.overlay.clone() };
    let shows = |key: &str| m.vals.get(key).copied().or_else(|| def.params.iter().find(|p| p.key == key).map(|p| p.def)).unwrap_or(0.0) as usize;
    let color = |i: usize| m.colors.get(i).cloned().unwrap_or_else(|| def.colors[i].into());
    let mut items = vec![];
    // Both sides showing the same make one big readout in the middle.
    let one = shows("left") == shows("right");
    let sides: &[(&str, f32, &str)] = if one { &[("left", 160.0, "text")] } else { &[("left", 102.0, "cpu"), ("right", 218.0, "gpu")] };
    for &(key, x, ink) in sides {
        let size = if one { 1.6 } else { 1.0 };
        let (label, big, small) = match shows(key) {
            1 => ("CPU", "cpu_temp", "cpu"),
            0 | 2 => ("CPU", "cpu", "cpu_temp"),
            3 | 5 => ("GPU", "gpu", "gpu_temp"),
            4 => ("GPU", "gpu_temp", "gpu"),
            7 => ("VRAM", "vram", "vram_gb"),
            8 => ("VRAM", "vram_temp", "vram"),
            _ => ("MEM", "mem", "mem_gb"),
        };
        items.push(Item { text: label.into(), x, y: 90.0, size: 27.0 * size, color: ink.into(), ..Default::default() });
        items.push(Item { what: big.into(), x, y: 162.0, size: 46.0 * size, ..Default::default() });
        items.push(Item { what: small.into(), x, y: 232.0, size: 28.0 * size, bold: false, ..Default::default() });
    }
    OverlayCfg { on: true, items, frame: String::new(), cpu: color(0), gpu: color(1), dim: 0.0, preset: "load".into(), ..c.frost.overlay.clone() }
}

pub fn library() -> Vec<Entry> {
    let mut v: Vec<Entry> = crate::loops::LOOPS.iter().map(|l| Entry { id: format!("ivy:{}", l.id), name: l.name.into(), group: if l.id.starts_with("claude") { "Claude" } else { "IVY Loops" }, still: false }).filter(|e| path(&e.id).is_some()).collect();
    v.insert(0, Entry { id: SCREEN_ITEM.into(), name: "Screen Ambience".into(), group: "IVY Loops", still: false });
    v.insert(1, Entry { id: LOAD_ITEM.into(), name: "PC Load & Heat".into(), group: "IVY Loops", still: false });
    v.insert(2, Entry { id: HEAT_ITEM.into(), name: "PC Load & Heat 2".into(), group: "IVY Loops", still: false });
    v.insert(3, Entry { id: SPIN_ITEM.into(), name: "Spin".into(), group: "IVY Loops", still: false });
    v.insert(4, Entry { id: GLOW_ITEM.into(), name: "Color, like the PC".into(), group: "IVY Loops", still: false });
    v.insert(5, Entry { id: DISCO_ITEM.into(), name: "Disco".into(), group: "IVY Loops", still: false });
    let mut mine: Vec<Entry> = vec![];
    for f in std::fs::read_dir(mine_dir()).into_iter().flatten().flatten().map(|f| f.path()) {
        let ext = f.extension().map(|e| e.to_string_lossy().to_string()).unwrap_or_default();
        let stem = f.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
        if (ext == "mp4" || ext == "png") && !stem.ends_with(".part") {
            mine.push(Entry { id: format!("mine:{stem}"), name: stem, group: "My Files", still: ext == "png" });
        }
    }
    mine.sort_by_key(|e| e.name.to_lowercase());
    v.extend(mine);
    let mut trcc: Vec<String> = std::fs::read_dir(media_dir().join("trcc/videos")).into_iter().flatten().flatten().filter_map(|f| f.file_name().to_string_lossy().strip_suffix(".mp4").map(String::from)).collect();
    trcc.sort();
    for (c, group) in GROUPS {
        for (n, t) in trcc.iter().filter(|t| t.starts_with(*c)).enumerate() {
            v.push(Entry { id: format!("trcc:{t}"), name: format!("{} {}", group, n + 1), group, still: false });
        }
    }
    v
}

fn plain(n: &str) -> bool {
    !n.is_empty() && !n.contains(['/', '\\', ':', '\0']) && n != ".." && n != "."
}

/// The file behind an id.
pub fn path(id: &str) -> Option<PathBuf> {
    let (kind, n) = id.split_once(':')?;
    if !plain(n) {
        return None;
    }
    let p = match kind {
        "ivy" => media_dir().join(format!("ivy/{n}.mp4")),
        "trcc" => media_dir().join(format!("trcc/videos/{n}.mp4")),
        "mine" => [mine_dir().join(format!("{n}.mp4")), mine_dir().join(format!("{n}.png"))].into_iter().find(|p| p.exists())?,
        _ => return None,
    };
    p.exists().then_some(p)
}

pub fn thumb(id: &str) -> Option<PathBuf> {
    let (kind, n) = id.split_once(':')?;
    if !plain(n) {
        return None;
    }
    let p = match kind {
        "ivy" => media_dir().join(format!("ivy/{n}.jpg")),
        "trcc" => media_dir().join(format!("trcc/thumbs/{n}.png")),
        "frame" => media_dir().join(format!("trcc/frames/{n}.jpg")),
        "mine" => mine_dir().join(format!("{n}.jpg")),
        _ => return None,
    };
    p.exists().then_some(p)
}

pub fn frames() -> Vec<String> {
    let mut v: Vec<String> = std::fs::read_dir(media_dir().join("trcc/frames")).into_iter().flatten().flatten().filter_map(|f| f.file_name().to_string_lossy().strip_suffix(".json").map(String::from)).collect();
    v.sort();
    v
}

/// Copies the files into the library. Returns the ids that worked and what went wrong with the others.
pub fn add(files: Vec<PathBuf>, say: &dyn Fn(String, f32)) -> (Vec<String>, Vec<String>) {
    let _ = std::fs::create_dir_all(mine_dir());
    let (mut good, mut bad) = (vec![], vec![]);
    for (k, f) in files.iter().enumerate() {
        let name = f.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
        let head = if files.len() > 1 { format!("{} of {}: {name}", k + 1, files.len()) } else { name.clone() };
        say(head.clone(), 0.0);
        let to = media::free_name(&mine_dir(), f);
        match media::import(f, &to, &|p| say(head.clone(), p)) {
            Ok(_) => good.push(format!("mine:{}", to.file_name().unwrap().to_string_lossy())),
            Err(e) => {
                let _ = std::fs::remove_file(to.with_extension("part.mp4"));
                let _ = std::fs::remove_file(to.with_extension("jpg"));
                bad.push(format!("{name}: {e}"));
            }
        }
    }
    (good, bad)
}

/// Takes the library's own copy away. The file it came from is not touched.
pub fn remove(id: &str) {
    if let Some(n) = id.strip_prefix("mine:").filter(|n| plain(n)) {
        for e in ["mp4", "png", "jpg"] {
            let _ = std::fs::remove_file(mine_dir().join(format!("{n}.{e}")));
        }
    }
}

// ------------------------------------------------------------------ playing

pub enum Play {
    Still(Img),
    /// packed pictures with the time they end
    Clip(Vec<(Vec<u8>, f64)>),
    /// too long for memory: read as it goes, start over at the end
    Stream(Box<Reader>),
}

fn apart(a: &Img, b: &Img) -> f64 {
    if a.px.len() != b.px.len() {
        return 0.0;
    }
    a.px.iter().zip(&b.px).step_by(7).map(|(x, y)| (*x as f64 - *y as f64).abs()).sum::<f64>() / (a.px.len() as f64 / 7.0)
}

/// Pictures that jump where the loop starts over get their ends blended.
pub fn jumps(f: &[(Img, f64)]) -> bool {
    if f.len() < 12 {
        return false;
    }
    let usual = f.windows(2).step_by((f.len() / 40).max(1)).map(|w| apart(&w[0].0, &w[1].0)).collect::<Vec<_>>();
    let usual = usual.iter().sum::<f64>() / usual.len() as f64;
    let seam = apart(&f[0].0, &f[f.len() - 1].0);
    seam > 5.0 && seam > usual * 2.5
}

/// Applies the way the end meets the beginning. Pictures come with how long they stay.
pub fn close_loop(f: Vec<(Img, f64)>, ends: &str) -> Vec<(Img, f64)> {
    let n = f.len();
    let how = if ends == "auto" { if jumps(&f) { "blend" } else { "plain" } } else { ends };
    match how {
        "blend" if n >= 6 => {
            // About two thirds of a second, never more than a third of the clip.
            let step = f.iter().map(|x| x.1).sum::<f64>() / n as f64;
            let k = ((0.66 / step.max(0.005)) as usize).clamp(2, n / 3);
            let tail: Vec<Img> = f[n - k..].iter().map(|x| x.0.clone()).collect();
            let mut out: Vec<_> = f.into_iter().take(n - k).collect();
            for (i, t) in tail.iter().enumerate() {
                let w = crate::color::ease((i as f32 + 0.5) / k as f32);
                for (a, b) in out[i].0.px.iter_mut().zip(&t.px) {
                    *a = (*b as f32 * (1.0 - w) + *a as f32 * w + 0.5) as u8;
                }
            }
            out
        }
        "back" if n >= 3 => {
            let mut out = f;
            for i in (1..n - 1).rev() {
                out.push(out[i].clone());
            }
            out
        }
        _ => f,
    }
}

pub fn load(id: &str, ends: &str) -> Result<Play, String> {
    let p = path(id).ok_or("this picture is no longer there")?;
    if p.extension().is_some_and(|e| e == "png") {
        return media::load_still(&p).map(Play::Still);
    }
    let mut r = Reader::open(&p).map_err(|e| e.message())?;
    if r.length > 75.0 {
        return Ok(Play::Stream(Box::new(r)));
    }
    let mut f = vec![];
    while let Some(x) = r.next().map_err(|e| e.message())? {
        f.push((x.img, x.stay));
        if f.len() > 4600 {
            break;
        }
    }
    if f.is_empty() {
        return Err("this video has no pictures in it".into());
    }
    let mut at = 0.0;
    Ok(Play::Clip(
        close_loop(f, ends)
            .into_iter()
            .map(|(i, stay)| {
                at += stay;
                (media::jpeg(&i, 93), at)
            })
            .collect(),
    ))
}

/// Cuts, turns and colors the picture to the screen's size.
pub fn compose(src: &Img, l: &Look, c: &FrostCfg, layer: Option<&[[f32; 4]]>, out: &mut Vec<u8>) {
    const N: usize = SIDE;
    out.clear();
    out.resize(N * N * 3, 0);
    if src.w == 0 || src.h == 0 || src.px.len() < src.w * src.h * 3 {
        return;
    }
    // Turned by a quarter, width and height change places.
    let (w, h) = (src.w as f32, src.h as f32);
    let (vw, vh) = if l.turn % 2 == 1 { (h, w) } else { (w, h) };
    let s = vw.min(vh) / N as f32 / l.zoom.max(0.05);
    let half = N as f32 * s / 2.0;
    let (cx, cy) = (vw / 2.0 + l.x * (vw / 2.0 - half).max(0.0), vh / 2.0 + l.y * (vh / 2.0 - half).max(0.0));
    // Hue and saturation as one matrix.
    let (sn, cs) = c.hue.to_radians().sin_cos();
    let sat = c.sat / 100.0;
    let neutral = c.hue.abs() < 0.5 && (sat - 1.0).abs() < 0.005;
    let lum = [0.299f32, 0.587, 0.114];
    let q = 1.0 / 3f32.sqrt();
    let mut m = [[0.0f32; 3]; 3];
    for i in 0..3 {
        for j in 0..3 {
            let cross = match (i, j) { (0, 1) | (1, 2) | (2, 0) => -q, (0, 2) | (1, 0) | (2, 1) => q, _ => 0.0 };
            let turn = cs * (i == j) as u8 as f32 + (1.0 - cs) / 3.0 + sn * cross;
            m[i][j] = turn;
        }
    }
    let base = m;
    for i in 0..3 {
        for j in 0..3 {
            let grey: f32 = (0..3).map(|k| lum[k] * base[k][j]).sum();
            m[i][j] = grey + (base[i][j] - grey) * sat;
        }
    }
    let bright = c.brightness / 100.0;
    let dim = if layer.is_some() { 1.0 - c.overlay.dim / 100.0 * 0.92 } else { 1.0 };
    let one = (s - 1.0).abs() < 1e-3 && l.x == 0.0 && l.y == 0.0;
    for y in 0..N {
        for x in 0..N {
            let ux = if l.mirror { N - 1 - x } else { x } as f32 + 0.5;
            let uy = if l.flip { N - 1 - y } else { y } as f32 + 0.5;
            let (px, py) = (cx - half + ux * s, cy - half + uy * s);
            let (sx, sy) = match l.turn % 4 {
                1 => (py, h - px),
                2 => (w - px, h - py),
                3 => (w - py, px),
                _ => (px, py),
            };
            let o = (y * N + x) * 3;
            if sx >= 0.0 && sy >= 0.0 && sx < w && sy < h {
                let mut v = [0.0f32; 3];
                if one {
                    let i = (sy as usize * src.w + sx as usize) * 3;
                    v = [src.px[i] as f32, src.px[i + 1] as f32, src.px[i + 2] as f32];
                } else {
                    let (fx, fy) = ((sx - 0.5).max(0.0), (sy - 0.5).max(0.0));
                    let (x0, y0) = (fx as usize, fy as usize);
                    let (x1, y1) = ((x0 + 1).min(src.w - 1), (y0 + 1).min(src.h - 1));
                    let (kx, ky) = (fx - x0 as f32, fy - y0 as f32);
                    for (xx, yy, k) in [(x0, y0, (1.0 - kx) * (1.0 - ky)), (x1, y0, kx * (1.0 - ky)), (x0, y1, (1.0 - kx) * ky), (x1, y1, kx * ky)] {
                        let i = (yy * src.w + xx) * 3;
                        for n in 0..3 {
                            v[n] += src.px[i + n] as f32 * k;
                        }
                    }
                }
                if !neutral {
                    v = [0, 1, 2].map(|i| (m[i][0] * v[0] + m[i][1] * v[1] + m[i][2] * v[2]).clamp(0.0, 255.0));
                }
                for n in 0..3 {
                    out[o + n] = (v[n] * dim * bright + 0.5) as u8;
                }
            }
            if let Some(l) = layer {
                let a = l[y * N + x];
                if a[3] > 0.0 {
                    for n in 0..3 {
                        out[o + n] = (out[o + n] as f32 * (1.0 - a[3]) + a[n] * 255.0 * bright + 0.5).min(255.0) as u8;
                    }
                }
            }
        }
    }
}

/// A loop in the colors of the screen: it keeps its light and takes the color from the
/// same place of `colors`.
pub fn dyed(img: &Img, colors: &Img) -> Img {
    let mut out = img.clone();
    if img.w == 0 || img.h == 0 || colors.px.len() < colors.w * colors.h * 3 || colors.px.is_empty() {
        return out;
    }
    for (i, p) in out.px.chunks_exact_mut(3).enumerate() {
        let (x, y) = (i % img.w * colors.w / img.w, (i / img.w * colors.h / img.h).min(colors.h - 1));
        let c = &colors.px[(y * colors.w + x) * 3..][..3];
        let light = p[0].max(p[1]).max(p[2]) as u32;
        for n in 0..3 {
            p[n] = (c[n] as u32 * light / 255) as u8;
        }
    }
    out
}

/// Light thrown on the finished picture (0xRRGGBB), the way a flash would: it brightens,
/// never darkens, and leaves white as it is.
pub fn flash(px: &mut [u8], rgb: u32) {
    let k = [(rgb >> 16) & 255, (rgb >> 8) & 255, rgb & 255];
    for p in px.chunks_exact_mut(3) {
        for n in 0..3 {
            p[n] += ((255 - p[n] as u32) * k[n] / 255) as u8;
        }
    }
}

/// Quarter turns, clockwise, of the finished picture.
pub fn turned(px: &[u8], quarter: u8, out: &mut Vec<u8>) {
    const N: usize = SIDE;
    out.clear();
    out.reserve(px.len());
    for y in 0..N {
        for x in 0..N {
            let (sx, sy) = match quarter % 4 {
                1 => (y, N - 1 - x),
                2 => (N - 1 - x, N - 1 - y),
                3 => (N - 1 - y, x),
                _ => (x, y),
            };
            let i = (sy * N + sx) * 3;
            out.extend_from_slice(&px[i..i + 3]);
        }
    }
}

pub fn now() -> Now {
    let t = unsafe { windows::Win32::System::SystemInformation::GetLocalTime() };
    Now { year: t.wYear, month: t.wMonth, day: t.wDay, week: t.wDayOfWeek, hour: t.wHour, minute: t.wMinute }
}

/// Runs for as long as the program does.
pub fn run(sh: Arc<Shared>) {
    let mut dev: Option<Cooler> = None;
    let mut retry = Instant::now();
    let mut cfg = FrostCfg::default();
    let mut rev = u64::MAX;
    let mut have = (String::new(), String::new());
    let mut waiting: Option<Receiver<Result<Play, String>>> = None;
    let mut play = Play::Still(Img::default());
    let mut img = Img::default();
    let (mut at, mut shown) = (0.0f64, usize::MAX);
    let mut stream_next: Option<crate::video::Frame> = None;
    let mut painter = Painter::default();
    let mut smooth: HashMap<String, f32> = HashMap::new();
    let (mut frame_id, mut frame_png): (String, Option<image::RgbaImage>) = (String::new(), None);
    let (mut last, mut sent, mut drawn, mut turned_at) = (Instant::now(), Instant::now() - Duration::from_secs(9), Instant::now() - Duration::from_secs(9), Instant::now());
    let (mut px, mut dirs, mut pack) = (vec![], vec![], vec![]);
    let mut seen = (overlay::Stats::default(), Now::default());
    let (mut count, mut since) = (0u32, Instant::now());
    let mut washed = 0;
    let mut lit_grid: Vec<C> = vec![];
    // the loop takes its colors from the screen: these, blown up
    let mut lasers = crate::disco::Disco::default();
    let mut dye = false;
    let mut colors = Img::default();
    while !sh.quit.load(Relaxed) {
        let r = sh.rev.load(Relaxed);
        let mut fresh = false;
        if r != rev {
            rev = r;
            // PC Load & Heat brings its own numbers in place of the ones chosen for loops.
            let new = {
                let c = sh.cfg.lock().unwrap();
                let was = std::mem::replace(&mut dye, presets::dyes_cooler(&c));
                fresh = was != dye;
                let mut f = c.frost.clone();
                // The plain color is meant to stay plain.
                if f.item == HEAT_ITEM {
                    f.overlay.on = false;
                }
                if f.item == LOAD_ITEM {
                    f.overlay = load_overlay(&c);
                }
                f
            };
            fresh |= new != cfg;
            if new.shuffle != cfg.shuffle || new.item != cfg.item {
                turned_at = Instant::now();
            }
            cfg = new;
        }
        let (h, g) = if cfg.on { overlay::needs(&cfg.overlay) } else { (false, false) };
        sh.frost_heat.store(h, Relaxed);
        sh.frost_gpu.store(g, Relaxed);

        // ---- the cooler
        let other = sh.trcc.load(Relaxed);
        if (!cfg.on || other) && dev.is_some() {
            dev = None; // it goes back to its own logo by itself
        }
        if cfg.on && !other && dev.is_none() && Instant::now() >= retry {
            retry = Instant::now() + Duration::from_millis(2500);
            match Cooler::open() {
                Ok(c) => {
                    dev = Some(c);
                    sent = Instant::now() - Duration::from_secs(9);
                    *sh.frost_error.lock().unwrap() = None;
                }
                Err(e) => *sh.frost_error.lock().unwrap() = Some(if cooler::find().is_none() { "missing".into() } else { e.message() }),
            }
        }
        sh.frost_on.store(dev.is_some(), Relaxed);
        let view = sh.frost_view.load(Relaxed) && sh.window_open.load(Relaxed);
        // Showing the screen: the engine has to look at it for us.
        let (gauges, level, spin) = (cfg.item == LOAD_ITEM, cfg.item == HEAT_ITEM, cfg.item == SPIN_ITEM);
        // Both are a small picture of colors that is blown up.
        let (screen, disco) = (cfg.item == SCREEN_ITEM, cfg.item == DISCO_ITEM);
        let glow = disco || cfg.item == GLOW_ITEM;
        sh.frost_disco.store(disco, Relaxed);
        let live = screen || glow;
        sh.frost_live.store((screen || dye) && (dev.is_some() || view), Relaxed);
        sh.frost_glow.store(glow && (dev.is_some() || view), Relaxed);
        sh.frost_gauges.store(gauges && (dev.is_some() || view), Relaxed);
        sh.frost_level.store(level && (dev.is_some() || view), Relaxed);
        sh.frost_spin.store(spin && (dev.is_some() || view), Relaxed);
        if dev.is_none() && !view {
            last = Instant::now();
            std::thread::sleep(Duration::from_millis(150));
            continue;
        }

        // ---- the picture
        let look = cfg.looks.get(&cfg.item).cloned().unwrap_or_default();
        let want = (cfg.item.clone(), look.ends.clone());
        if (live || gauges || level || spin) && want != have {
            (have, waiting) = (want.clone(), None);
            (play, stream_next) = (Play::Still(Img::default()), None);
            lit_grid.clear();
            *sh.frost_note.lock().unwrap() = None;
        }
        if want != have {
            have = want.clone();
            let (tx, rx) = channel();
            std::thread::spawn(move || {
                let _ = tx.send(load(&want.0, &want.1));
            });
            waiting = Some(rx);
        }
        if let Some(Ok(p)) = waiting.as_ref().map(|w| w.try_recv()) {
            waiting = None;
            match p {
                Ok(p) => {
                    play = p;
                    (at, shown) = (0.0, usize::MAX);
                    stream_next = None;
                    *sh.frost_note.lock().unwrap() = None;
                }
                Err(e) => *sh.frost_note.lock().unwrap() = Some(e),
            }
        }
        let dt = last.elapsed().as_secs_f64().min(0.5);
        last = Instant::now();
        at += dt * look.speed as f64;
        let mut next = 0.05f64; // when something changes again
        let mut new = false;
        match &mut play {
            Play::Still(i) => {
                if shown != 0 {
                    img = i.clone();
                    shown = 0;
                    new = true;
                }
            }
            Play::Clip(f) => {
                let len = f.last().map(|l| l.1).unwrap_or(0.0).max(0.01);
                at %= len;
                let k = f.partition_point(|x| x.1 <= at).min(f.len() - 1);
                next = (f[k].1 - at) / look.speed.max(0.1) as f64;
                if k != shown {
                    shown = k;
                    if let Some(i) = media::unjpeg(&f[k].0) {
                        img = i;
                        new = true;
                    }
                }
            }
            Play::Stream(r) => {
                for _ in 0..4 {
                    if stream_next.is_none() {
                        match r.next() {
                            Ok(Some(f)) => stream_next = Some(f),
                            _ => {
                                let _ = r.rewind();
                                at = 0.0;
                                break;
                            }
                        }
                    }
                    let due = stream_next.as_ref().unwrap().at;
                    if due > at {
                        next = (due - at) / look.speed.max(0.1) as f64;
                        break;
                    }
                    img = stream_next.take().unwrap().img;
                    new = true;
                }
            }
        }

        if live || gauges || level || spin || dye {
            let grid = sh.frost_screen.lock().unwrap().clone();
            // Only when there is something to see, not for the last tiny steps of a fade.
            let moved = grid.len() != lit_grid.len() || grid.iter().zip(&lit_grid).any(|(a, b)| (a.0 - b.0).abs().max((a.1 - b.1).abs()).max((a.2 - b.2).abs()) > 0.002);
            if disco {
                let music = *sh.frost_music.lock().unwrap();
                img = lasers.draw(&grid, &music, dt as f32);
                new = true;
            } else if dye {
                if moved || fresh {
                    colors = blow_up(&grid);
                    lit_grid = grid;
                    new = true;
                }
            } else if moved || fresh {
                img = if live { blow_up(&grid) } else if gauges { gauge_picture(&grid) } else if spin { spin_picture(&grid) } else { heat_picture(&grid) };
                lit_grid = grid;
                new = true;
            }
            // What moves with music needs more pictures to look smooth. The screen takes eighty.
            next = if dye { next.min(0.033) } else if glow { 0.024 } else { 0.033 };
        }

        // ---- the numbers
        let s = *sh.stats.lock().unwrap();
        let n = now();
        let moves = cfg.overlay.on && Painter::glide(&mut smooth, &cfg.overlay, &s, dt as f32);
        let changed = n != seen.1 || format!("{s:?}") != format!("{:?}", seen.0);
        if fresh || (cfg.overlay.on && (moves && drawn.elapsed() > Duration::from_millis(60) || changed)) || drawn.elapsed() > Duration::from_secs(5) {
            if frame_id != cfg.overlay.frame {
                frame_id = cfg.overlay.frame.clone();
                frame_png = if plain(&frame_id) { image::open(media_dir().join(format!("trcc/frames/{frame_id}.png"))).ok().map(|i| i.to_rgba8()) } else { None };
            }
            painter.draw(&cfg.overlay, &s, &smooth, &n, frame_png.as_ref());
            seen = (s, n);
            drawn = Instant::now();
            new = true;
        }

        // ---- light from a sync preset (lightning, bursts)
        let wash = sh.frost_wash.load(Relaxed);
        if wash != washed {
            washed = wash;
            new = true;
        }

        // ---- out with it. Without news the screen would soon show its logo again.
        if new || fresh || sent.elapsed() > Duration::from_millis(300) {
            let in_color = dye.then(|| dyed(&img, &colors));
            compose(in_color.as_ref().unwrap_or(&img), &look, &cfg, cfg.overlay.on.then_some(&painter.layer[..]), &mut px);
            if wash != 0 {
                flash(&mut px, wash);
            }
            if let Some(d) = &dev {
                turned(&px, cfg.mount, &mut dirs);
                cooler::pack(&dirs, &mut pack);
                if d.show(&pack).is_err() {
                    dev = None;
                    retry = Instant::now() + Duration::from_millis(1200);
                } else {
                    count += 1;
                }
            }
            sent = Instant::now();
            if view {
                *sh.frost_preview.lock().unwrap() = media::jpeg(&Img { w: SIDE, h: SIDE, px: px.clone() }, 86);
            }
        }
        if since.elapsed() > Duration::from_secs(1) {
            sh.frost_fps.store((count as f32 / since.elapsed().as_secs_f32()).round() as u64, Relaxed);
            (count, since) = (0, Instant::now());
        }

        // ---- something else now and then
        // Not while a sync preset has chosen the picture.
        if cfg.shuffle >= 1.0 && turned_at.elapsed().as_secs_f32() > cfg.shuffle * 60.0 && presets::active(&sh.cfg.lock().unwrap()).is_none() {
            turned_at = Instant::now();
            let all = library();
            let group = all.iter().find(|e| e.id == cfg.item).map(|e| e.group);
            let pool: Vec<String> = if cfg.favs.len() > 1 { cfg.favs.clone() } else { all.iter().filter(|e| Some(e.group) == group && !e.id.starts_with("screen:")).map(|e| e.id.clone()).collect() };
            let k = pool.iter().position(|p| *p == cfg.item).map(|k| k + 1).unwrap_or(0);
            if let Some(id) = pool.get(k % pool.len().max(1)).cloned().filter(|i| path(i).is_some()) {
                sh.change(|c| c.frost.item = id);
                sh.frost_changed.store(true, Relaxed);
            }
        }
        let used = last.elapsed().as_secs_f64();
        std::thread::sleep(Duration::from_secs_f64((next - used).clamp(0.002, if moves { 0.03 } else { 0.05 })));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The second Load & Heat: the PC lights' color, following the same reading.
    #[test]
    fn the_cooler_takes_the_color_of_the_pc_lights() {
        let img = heat_picture(&[C(1.0, 0.0, 0.0)]);
        let at = |x: usize, y: usize| img.px[(y * SIDE + x) * 3];
        assert!(at(SIDE / 2, SIDE / 2) == 255 && at(0, 0) < 180 && at(0, 0) > 100);
        let mut c = Config::default();
        assert_eq!(crate::glow::cooler_reading(&c), "cpu_temp");
        c.glow.load.all.clear();
        assert_eq!(crate::glow::cooler_reading(&c), "gpu_temp");
        c.glow.load.shows.insert("cooler".into(), "vram".into());
        assert_eq!(crate::glow::cooler_reading(&c), "vram");
    }

    /// The strip's two sides become the cooler's two gauges, with numbers to match.
    #[test]
    fn the_gauges_reach_the_cooler() {
        let mut c = Config::default();
        let (lay, _) = crate::engine::layout(&c);
        let out: Vec<C> = lay.pts.iter().map(|p| if p.t <= 0.5 { C(1.0, 0.0, 0.0) } else if p.m > 0.5 { C(0.0, 1.0, 0.0) } else { C(0.0, 0.0, 0.0) }).collect();
        let bars = gauge_bars(&lay, &out);
        assert!(bars.len() == 2 * BARS && bars[BARS / 2] == C(1.0, 0.0, 0.0));
        // The right gauge is half full: lit below, dark above.
        assert!(bars[BARS + 2].1 > 0.9 && bars[2 * BARS - 3].1 < 0.1);
        let img = gauge_picture(&bars);
        let at = |x: usize, y: usize| &img.px[(y * SIDE + x) * 3..][..3];
        assert!(at(26, 160)[0] == 255 && at(26, 160)[1] < 30 && at(SIDE - 26, 260)[1] > 230 && at(SIDE - 26, 60)[1] < 40);
        assert!(at(160, 160)[0] < 20, "the middle stays dark for the numbers");
        let shown = |c: &Config| load_overlay(c).items.iter().filter(|i| i.what != "text").map(|i| i.what.clone()).collect::<Vec<_>>();
        assert_eq!(shown(&c), ["cpu", "cpu_temp", "gpu", "gpu_temp"]);
        c.modes.entry("load".into()).or_default().vals.insert("left".into(), 7.0);
        assert_eq!(shown(&c)[0], "vram");
    }

    /// The mountains keep their light and take the colors of the screen.
    #[test]
    fn a_loop_in_the_colors_of_the_screen() {
        let grid: Vec<C> = (0..GRID * GRID).map(|k| if k % GRID < GRID / 2 { C(1.0, 0.0, 0.0) } else { C(0.0, 0.0, 1.0) }).collect();
        let img = Img { w: 160, h: 160, px: (0..160 * 160).flat_map(|i| if i / 160 < 80 { [60, 120, 200] } else { [0, 0, 0] }).collect() };
        let out = dyed(&img, &blow_up(&grid));
        let at = |x: usize, y: usize| &out.px[(y * 160 + x) * 3..][..3];
        assert!(at(5, 20) == [200, 0, 0] && at(154, 20) == [0, 0, 200] && at(5, 120) == [0, 0, 0]);
        // Before the first look at the screen it stays as it is.
        assert_eq!(dyed(&img, &Img::default()).px, img.px);
    }

    /// Left red, right blue on the screen: the same on the cooler, with a soft middle.
    #[test]
    fn the_screen_fills_the_cooler() {
        let grid: Vec<C> = (0..GRID * GRID).map(|k| if k % GRID < GRID / 2 { C(1.0, 0.0, 0.0) } else { C(0.0, 0.0, 1.0) }).collect();
        let img = blow_up(&grid);
        let at = |x: usize| &img.px[(SIDE / 2 * SIDE + x) * 3..][..3];
        assert!(img.w == SIDE && at(5) == [255, 0, 0] && at(SIDE - 6) == [0, 0, 255]);
        let mid = at(SIDE / 2);
        assert!(mid[0] > 40 && mid[2] > 40);
        // No blocks and no edges: each pixel is close to the one beside it.
        let mid_line = &img.px[SIDE / 2 * SIDE * 3..][..SIDE * 3];
        assert!(mid_line.chunks(3).zip(mid_line.chunks(3).skip(1)).all(|(a, b)| a[0].abs_diff(b[0]) <= 8 && a[2].abs_diff(b[2]) <= 8));
        // Carrying on from a side: from that edge into the picture, softer further out.
        let (a, right) = (16.0 / 9.0, screen_places("right", 0.6, 16.0 / 9.0));
        let (near, far) = (right[0], right[GRID - 1]);
        assert!(right.len() == GRID * GRID && right.iter().all(|p| p.0 .0 > a / 2.0) && far.1 > near.1);
        assert!(screen_places("left", 0.6, a).iter().all(|p| p.0 .0 < a / 2.0));
    }
    fn flat(v: u8) -> Img {
        Img { w: 32, h: 32, px: vec![v; 32 * 32 * 3] }
    }
    #[test]
    fn a_jump_is_found_and_blended() {
        // Brighter and brighter, then suddenly dark again.
        let ramp: Vec<_> = (0..60).map(|i| (flat(i * 4), 1.0 / 30.0)).collect();
        assert!(jumps(&ramp));
        let out = close_loop(ramp.clone(), "auto");
        assert_eq!(out.len(), 41);
        let v: Vec<i32> = out.iter().map(|f| f.0.px[0] as i32).collect();
        let worst = (0..v.len()).map(|i| (v[i] - v[(i + 1) % v.len()]).abs()).max().unwrap();
        assert!(worst <= 24, "still jumps by {worst}: {v:?}");
        // One that closes by itself is left alone.
        let round: Vec<_> = (0..60).map(|i| (flat((128.0 + 100.0 * (i as f32 / 60.0 * std::f32::consts::TAU).sin()) as u8), 1.0 / 30.0)).collect();
        assert!(!jumps(&round));
        assert_eq!(close_loop(round, "auto").len(), 60);
        assert_eq!(close_loop(ramp.clone(), "plain").len(), 60);
        let back = close_loop(ramp, "back");
        assert_eq!((back.len(), back[59].0.px[0], back[60].0.px[0], back[117].0.px[0]), (118, 236, 232, 4));
    }
    /// Red top left, green top right, blue bottom left, white bottom right.
    fn four(w: usize, h: usize) -> Img {
        let mut px = vec![];
        for y in 0..h {
            for x in 0..w {
                px.extend_from_slice(match (x < w / 2, y < h / 2) { (true, true) => &[255, 0, 0], (false, true) => &[0, 255, 0], (true, false) => &[0, 0, 255], _ => &[255, 255, 255] });
            }
        }
        Img { w, h, px }
    }
    fn corners(px: &[u8]) -> String {
        [(40, 40), (280, 40), (40, 280), (280, 280)].iter().map(|(x, y)| { let i = (y * SIDE + x) * 3; match (px[i] > 128, px[i + 1] > 128, px[i + 2] > 128) { (true, false, false) => 'R', (false, true, false) => 'G', (false, false, true) => 'B', (true, true, true) => 'W', (false, false, false) => '.', _ => '?' } }).collect()
    }
    #[test]
    fn mirror_turn_and_cut() {
        let mut o = vec![];
        let c = FrostCfg::default();
        for size in [(320, 320), (640, 480), (200, 500)] {
            let i = four(size.0, size.1);
            let mut see = |l: Look| { compose(&i, &l, &c, None, &mut o); corners(&o) };
            assert_eq!(see(Look::default()), "RGBW", "{size:?}");
            assert_eq!(see(Look { mirror: true, ..Default::default() }), "GRWB");
            assert_eq!(see(Look { flip: true, ..Default::default() }), "BWRG");
            assert_eq!(see(Look { turn: 1, ..Default::default() }), "BRWG");
            assert_eq!(see(Look { turn: 2, ..Default::default() }), "WBGR");
            assert_eq!(see(Look { turn: 3, ..Default::default() }), "GWRB");
        }
        let wide = four(640, 320);
        compose(&wide, &Look { x: -1.0, ..Default::default() }, &c, None, &mut o);
        assert_eq!(corners(&o), "RRBB");
        compose(&wide, &Look { zoom: 0.5, ..Default::default() }, &c, None, &mut o);
        assert_eq!(corners(&o), "....", "the whole picture with black above and below");
        compose(&four(320, 320), &Look::default(), &c, None, &mut o);
        let mut t = vec![];
        turned(&o, 1, &mut t);
        assert_eq!(corners(&t), "BRWG");
        turned(&o, 3, &mut t);
        assert_eq!(corners(&t), "GWRB");
    }
    #[test]
    fn colors() {
        let mut o = vec![];
        let red = Img { w: 4, h: 4, px: [200u8, 20, 20].repeat(16) };
        let mut see = |c: FrostCfg| { compose(&red, &Look::default(), &c, None, &mut o); [o[0], o[1], o[2]] };
        assert_eq!(see(FrostCfg::default()), [200, 20, 20]);
        assert_eq!(see(FrostCfg { brightness: 50.0, ..Default::default() }), [100, 10, 10]);
        let g = see(FrostCfg { sat: 0.0, ..Default::default() });
        assert!(g[0] == g[1] && g[1] == g[2] && (70..78).contains(&g[0]), "{g:?}");
        let h = see(FrostCfg { hue: 120.0, ..Default::default() });
        assert!(h[1] > 180 && h[0] < 40 && h[2] < 40, "red turned by 120 is green: {h:?}");
    }
    /// The whole way: a wide video, a photo and rubbish come in, are listed, play and go again.
    #[test]
    fn files_come_and_go() {
        let d = std::env::temp_dir().join(format!("ivy-frost-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let video = d.join("Größe & Test (1).mp4");
        let mut w = crate::video::Writer::create(&video, 1280, 720, 30.0, 4_000_000).unwrap();
        for i in 0..45u8 {
            w.add(&[i * 5, 60, 200].repeat(1280 * 720), 1.0 / 30.0).unwrap();
        }
        w.finish().unwrap();
        image::RgbImage::from_pixel(900, 600, image::Rgb([10, 200, 90])).save(d.join("photo.jpg")).unwrap();
        std::fs::write(d.join("broken.mov"), [7u8; 5000]).unwrap();
        let (good, bad) = add(vec![video.clone(), d.join("photo.jpg"), d.join("broken.mov"), video.clone()], &|_, _| {});
        assert_eq!(good, ["mine:Größe _ Test (1)", "mine:photo", "mine:Größe _ Test (1) 2"]);
        assert!(bad.len() == 1 && bad[0].starts_with("broken.mov"), "{bad:?}");
        let list = library();
        for g in &good {
            assert!(list.iter().any(|e| e.id == *g) && thumb(g).is_some(), "{g}");
        }
        let Play::Clip(c) = load(&good[0], "auto").unwrap() else { panic!("a clip") };
        let one = media::unjpeg(&c[0].0).unwrap();
        assert_eq!((one.w, one.h), (854, 480));
        assert!((c.last().unwrap().1 - 1.5).abs() < 0.7, "{}", c.last().unwrap().1);
        assert!(matches!(load(&good[1], "auto").unwrap(), Play::Still(_)));
        for g in &good {
            remove(g);
            assert!(path(g).is_none() && thumb(g).is_none());
        }
        assert!(load(&good[0], "auto").is_err());
        assert!(video.exists(), "the original stays");
        // Long videos are not kept in memory, and start over at the end.
        let long = mine_dir().join("long.mp4");
        let mut w = crate::video::Writer::create(&long, 320, 320, 5.0, 500_000).unwrap();
        for i in 0..400u32 {
            w.add(&[(i / 2) as u8, 0, 0].repeat(320 * 320), 0.2).unwrap();
        }
        w.finish().unwrap();
        let Play::Stream(mut r) = load("mine:long", "auto").unwrap() else { panic!("a stream") };
        let n = std::iter::from_fn(|| r.next().unwrap()).count();
        r.rewind().unwrap();
        let first = r.next().unwrap().unwrap();
        assert!(n >= 399 && first.at < 0.01 && first.img.px[0] < 12, "{n} pictures, again from {} s", first.at);
        drop(r);
        std::fs::remove_file(long).unwrap();
        std::fs::remove_dir_all(d).unwrap();
    }
    #[test]
    fn names_cannot_leave_the_library() {
        for bad in ["mine:../config", "trcc:..\\x", "ivy:", "x:y", "mine:C:x", "nothing"] {
            assert!(path(bad).is_none() && thumb(bad).is_none(), "{bad}");
        }
    }
}
