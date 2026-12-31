//! Numbers, rings, bars and a clock on top of the picture.
use crate::color::{from_hex, mix, C};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

pub const N: usize = 320;

/// Everything that can be shown, measured once a second.
#[derive(Clone, Copy, Debug, Default, Serialize)]
pub struct Stats {
    /// shares are 0..100
    pub cpu: Option<f32>,
    pub cpu_temp: Option<f32>,
    pub cpu_mhz: Option<f32>,
    pub gpu: Option<f32>,
    pub gpu_temp: Option<f32>,
    pub vram_temp: Option<f32>,
    pub gpu_mhz: Option<f32>,
    pub vram: Option<f32>,
    pub vram_gb: Option<f32>,
    pub mem: Option<f32>,
    pub mem_gb: Option<f32>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Now {
    pub year: u16,
    pub month: u16,
    pub day: u16,
    pub week: u16,
    pub hour: u16,
    pub minute: u16,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Item {
    /// cpu_temp, cpu, cpu_mhz, gpu_temp, gpu, gpu_mhz, vram, vram_gb, mem, mem_gb, time, time12, date, weekday, text
    pub what: String,
    /// "text", "ring" or "bar"
    pub style: String,
    /// middle of the thing, 0..320
    pub x: f32,
    pub y: f32,
    /// height of the letters, radius of a ring, length of a bar
    pub size: f32,
    /// "#rrggbb", or "cpu", "gpu", "text" for the three colors of the overlay
    pub color: String,
    pub unit: bool,
    pub text: String,
    pub bold: bool,
    /// thickness of a ring or bar
    pub thick: f32,
    /// date: 0 = 2026/12/31, 1 = 31/12/2026, 2 = 12/31, 3 = 31/12
    pub form: u8,
}
impl Default for Item {
    fn default() -> Self {
        Item { what: "text".into(), style: "text".into(), x: 160.0, y: 160.0, size: 40.0, color: "text".into(), unit: true, text: String::new(), bold: true, thick: 10.0, form: 1 }
    }
}

#[derive(Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct OverlayCfg {
    pub on: bool,
    pub items: Vec<Item>,
    /// one of TRCC's 120 frames, or empty
    pub frame: String,
    pub cpu: String,
    pub gpu: String,
    pub text: String,
    /// 0..100, how much the picture behind is darkened
    pub dim: f32,
    pub font: String,
    pub shadow: bool,
    /// temperatures turn red when they are high
    pub heat: bool,
    /// name of the layout it started from
    pub preset: String,
}
impl Default for OverlayCfg {
    fn default() -> Self {
        OverlayCfg { on: true, items: preset("duo"), frame: String::new(), cpu: "#5cf2ff".into(), gpu: "#ff7ac8".into(), text: "#ffffff".into(), dim: 25.0, font: "bahn".into(), shadow: true, heat: true, preset: "duo".into() }
    }
}

pub const PRESETS: &[(&str, &str)] = &[("duo", "Side by side"), ("ring", "Big ring"), ("rings", "Four rings"), ("clock", "Clock"), ("bars", "Bars"), ("corners", "Corners"), ("line", "One line"), ("full", "Everything")];
pub const FONTS: &[(&str, &str, &str, &str)] = &[
    ("bahn", "Technical", "bahnschrift.ttf", "bahnschrift.ttf"),
    ("segoe", "Clean", "seguisb.ttf", "segoeuib.ttf"),
    ("mono", "Terminal", "consola.ttf", "consolab.ttf"),
    ("impact", "Poster", "impact.ttf", "impact.ttf"),
    ("round", "Comic", "comic.ttf", "comicbd.ttf"),
    ("serif", "Classic", "georgia.ttf", "georgiab.ttf"),
];

pub fn preset(id: &str) -> Vec<Item> {
    let t = |what: &str, x: f32, y: f32, size: f32, color: &str| Item { what: what.into(), x, y, size, color: color.into(), ..Default::default() };
    let l = |text: &str, x: f32, y: f32, size: f32, color: &str| Item { text: text.into(), x, y, size, color: color.into(), ..Default::default() };
    let r = |what: &str, x: f32, y: f32, size: f32, thick: f32, color: &str| Item { what: what.into(), style: "ring".into(), x, y, size, thick, color: color.into(), ..Default::default() };
    let b = |what: &str, x: f32, y: f32, size: f32, thick: f32, color: &str| Item { what: what.into(), style: "bar".into(), x, y, size, thick, color: color.into(), ..Default::default() };
    match id {
        "duo" => vec![l("CPU", 84.0, 96.0, 26.0, "text"), t("cpu_temp", 84.0, 146.0, 62.0, "cpu"), t("cpu", 84.0, 196.0, 30.0, "text"), b("cpu", 84.0, 224.0, 104.0, 8.0, "cpu"), l("GPU", 236.0, 96.0, 26.0, "text"), t("gpu_temp", 236.0, 146.0, 62.0, "gpu"), t("gpu", 236.0, 196.0, 30.0, "text"), b("gpu", 236.0, 224.0, 104.0, 8.0, "gpu")],
        "ring" => vec![r("cpu", 160.0, 160.0, 138.0, 16.0, "cpu"), r("gpu", 160.0, 160.0, 114.0, 10.0, "gpu"), l("CPU", 160.0, 92.0, 24.0, "text"), t("cpu_temp", 160.0, 144.0, 78.0, "cpu"), l("GPU", 122.0, 208.0, 22.0, "text"), t("gpu_temp", 184.0, 208.0, 34.0, "gpu")],
        "rings" => vec![r("cpu", 86.0, 86.0, 62.0, 11.0, "cpu"), t("cpu", 86.0, 80.0, 34.0, "text"), l("CPU", 86.0, 110.0, 19.0, "cpu"), r("cpu_temp", 234.0, 86.0, 62.0, 11.0, "cpu"), t("cpu_temp", 234.0, 80.0, 34.0, "text"), l("CPU", 234.0, 110.0, 19.0, "cpu"), r("gpu", 86.0, 234.0, 62.0, 11.0, "gpu"), t("gpu", 86.0, 228.0, 34.0, "text"), l("GPU", 86.0, 258.0, 19.0, "gpu"), r("gpu_temp", 234.0, 234.0, 62.0, 11.0, "gpu"), t("gpu_temp", 234.0, 228.0, 34.0, "text"), l("GPU", 234.0, 258.0, 19.0, "gpu")],
        "clock" => vec![t("time", 160.0, 132.0, 104.0, "text"), Item { form: 3, ..t("date", 104.0, 200.0, 28.0, "text") }, t("weekday", 212.0, 200.0, 28.0, "text"), t("cpu_temp", 104.0, 254.0, 38.0, "cpu"), t("gpu_temp", 216.0, 254.0, 38.0, "gpu")],
        "bars" => ["cpu", "gpu", "mem", "vram"].iter().enumerate().flat_map(|(i, w)| {
            let y = 62.0 + i as f32 * 62.0;
            let col = if i % 2 == 0 { "cpu" } else { "gpu" };
            [l(["CPU", "GPU", "RAM", "VRAM"][i], 62.0, y, 26.0, "text"), t(w, 262.0, y, 30.0, "text"), b(w, 160.0, y + 25.0, 264.0, 10.0, col)]
        }).collect(),
        "corners" => vec![t("cpu_temp", 62.0, 42.0, 42.0, "cpu"), l("CPU", 62.0, 72.0, 19.0, "text"), t("gpu_temp", 258.0, 42.0, 42.0, "gpu"), l("GPU", 258.0, 72.0, 19.0, "text"), t("cpu", 62.0, 284.0, 32.0, "cpu"), t("gpu", 258.0, 284.0, 32.0, "gpu")],
        "line" => vec![l("CPU", 40.0, 288.0, 20.0, "text"), t("cpu_temp", 102.0, 286.0, 34.0, "cpu"), l("GPU", 200.0, 288.0, 20.0, "text"), t("gpu_temp", 264.0, 286.0, 34.0, "gpu")],
        "full" => vec![t("time", 160.0, 38.0, 46.0, "text"), l("CPU", 84.0, 82.0, 22.0, "cpu"), t("cpu_temp", 84.0, 120.0, 48.0, "cpu"), t("cpu", 84.0, 162.0, 28.0, "text"), Item { unit: true, ..t("cpu_mhz", 84.0, 194.0, 20.0, "text") }, l("GPU", 236.0, 82.0, 22.0, "gpu"), t("gpu_temp", 236.0, 120.0, 48.0, "gpu"), t("gpu", 236.0, 162.0, 28.0, "text"), t("gpu_mhz", 236.0, 194.0, 20.0, "text"), l("RAM", 48.0, 242.0, 20.0, "text"), b("mem", 180.0, 243.0, 168.0, 10.0, "cpu"), l("VRAM", 48.0, 278.0, 20.0, "text"), b("vram", 180.0, 279.0, 168.0, 10.0, "gpu")],
        _ => vec![],
    }
}

/// What an item needs measured: (processor temperature, graphics card).
pub fn needs(o: &OverlayCfg) -> (bool, bool) {
    if !o.on {
        return (false, false);
    }
    (o.items.iter().any(|i| i.what == "cpu_temp"), o.items.iter().any(|i| i.what.starts_with("gpu") || i.what.starts_with("vram")))
}

impl Stats {
    fn get(&self, what: &str) -> Option<f32> {
        match what {
            "cpu" => self.cpu,
            "cpu_temp" => self.cpu_temp,
            "cpu_mhz" => self.cpu_mhz,
            "gpu" => self.gpu,
            "gpu_temp" => self.gpu_temp,
            "vram_temp" => self.vram_temp,
            "gpu_mhz" => self.gpu_mhz,
            "vram" => self.vram,
            "vram_gb" => self.vram_gb,
            "mem" => self.mem,
            "mem_gb" => self.mem_gb,
            _ => None,
        }
    }
    /// How far a ring or bar is filled.
    fn share(&self, what: &str) -> f32 {
        let v = self.get(what).unwrap_or(0.0);
        (match what {
            "cpu_temp" | "gpu_temp" => (v - 25.0) / 70.0,
            "vram_temp" => (v - 30.0) / 80.0,
            "cpu_mhz" => v / 5700.0,
            "gpu_mhz" => v / 3200.0,
            "mem_gb" => v / 64.0,
            "vram_gb" => v / 16.0,
            _ => v / 100.0,
        })
        .clamp(0.0, 1.0)
    }
}

pub fn words(i: &Item, s: &Stats, n: &Now) -> String {
    let num = |unit: &str| s.get(&i.what).map(|v| format!("{}{}", if unit.trim() == "GB" { format!("{v:.1}") } else { format!("{v:.0}") }, if i.unit { unit } else { "" })).unwrap_or_else(|| "--".into());
    match i.what.as_str() {
        "cpu_temp" | "gpu_temp" | "vram_temp" => num("°"),
        "cpu" | "gpu" | "mem" | "vram" => num("%"),
        "cpu_mhz" | "gpu_mhz" => num(" MHz"),
        "mem_gb" | "vram_gb" => num(" GB"),
        "time" => format!("{:02}:{:02}", n.hour, n.minute),
        "time12" => format!("{}:{:02} {}", (n.hour + 11) % 12 + 1, n.minute, if n.hour < 12 { "AM" } else { "PM" }),
        "weekday" => ["SUN", "MON", "TUE", "WED", "THU", "FRI", "SAT"][n.week as usize % 7].into(),
        "date" => match i.form {
            0 => format!("{}/{:02}/{:02}", n.year, n.month, n.day),
            1 => format!("{:02}/{:02}/{}", n.day, n.month, n.year),
            2 => format!("{:02}/{:02}", n.month, n.day),
            _ => format!("{:02}/{:02}", n.day, n.month),
        },
        _ => i.text.clone(),
    }
}

pub struct Painter {
    fonts: HashMap<(String, bool), Option<fontdue::Font>>,
    /// red, green, blue, cover; colors already multiplied with cover
    pub layer: Vec<[f32; 4]>,
}

impl Default for Painter {
    fn default() -> Self {
        Painter { fonts: HashMap::new(), layer: vec![[0.0; 4]; N * N] }
    }
}

impl Painter {
    fn over(&mut self, x: i32, y: i32, c: C, a: f32) {
        if a <= 0.0 || !(0..N as i32).contains(&x) || !(0..N as i32).contains(&y) {
            return;
        }
        let p = &mut self.layer[y as usize * N + x as usize];
        let k = 1.0 - a;
        *p = [p[0] * k + c.0 * a, p[1] * k + c.1 * a, p[2] * k + c.2 * a, p[3] * k + a];
    }

    fn font(&mut self, id: &str, bold: bool) -> Option<&fontdue::Font> {
        self.fonts
            .entry((id.to_string(), bold))
            .or_insert_with(|| {
                let f = FONTS.iter().find(|f| f.0 == id).unwrap_or(&FONTS[0]);
                let dir = std::path::PathBuf::from(std::env::var_os("WINDIR").unwrap_or_else(|| r"C:\Windows".into())).join("Fonts");
                [if bold { f.3 } else { f.2 }, "segoeuib.ttf", "arialbd.ttf"].iter().find_map(|n| fontdue::Font::from_bytes(std::fs::read(dir.join(n)).ok()?, fontdue::FontSettings { scale: 80.0, ..Default::default() }).ok())
            })
            .as_ref()
    }

    /// Letters around their own middle. Returns the width.
    fn letters(&mut self, s: &str, font: &str, bold: bool, x: f32, y: f32, size: f32, c: C, a: f32) -> f32 {
        let Some(f) = self.font(font, bold) else { return 0.0 };
        // The height of a capital letter decides where the middle is, so numbers sit steady.
        let cap = f.metrics('H', size).height as f32;
        let chars: Vec<char> = s.chars().collect();
        // All digits get the same room, or the text would twitch with every change.
        let digit = f.metrics('0', size).advance_width;
        let wide: Vec<f32> = chars.iter().map(|c| if c.is_ascii_digit() { digit } else { f.metrics(*c, size).advance_width }).collect();
        let total: f32 = wide.iter().sum();
        // A degree sign hangs off to the side instead of pushing the number off its middle.
        let seen = if s.ends_with('°') { total - wide.last().unwrap() } else { total };
        let mut at = x - seen / 2.0;
        let base = y + cap / 2.0;
        let mut dots = vec![];
        for (ch, w) in chars.iter().zip(&wide) {
            let (m, bits) = f.rasterize(*ch, size);
            let px = at + (w - m.advance_width) / 2.0 + m.xmin as f32;
            let py = base - m.ymin as f32 - m.height as f32;
            let (fx, fy) = (px.floor(), py.floor());
            let (rx, ry) = (px - fx, py - fy);
            for (i, v) in bits.iter().enumerate().filter(|(_, v)| **v > 0) {
                let (dx, dy, v) = ((i % m.width) as i32 + fx as i32, (i / m.width) as i32 + fy as i32, *v as f32 / 255.0);
                // Between two pixels: share it, so sliding text does not hop.
                for (ox, oy, k) in [(0, 0, (1.0 - rx) * (1.0 - ry)), (1, 0, rx * (1.0 - ry)), (0, 1, (1.0 - rx) * ry), (1, 1, rx * ry)] {
                    if k > 0.004 {
                        dots.push((dx + ox, dy + oy, v * k));
                    }
                }
            }
            at += w;
        }
        // Shares of the same pixel belong together before they cover anything.
        dots.sort_unstable_by_key(|d| (d.1, d.0));
        let mut i = 0;
        while i < dots.len() {
            let (x, y, mut v) = dots[i];
            i += 1;
            while i < dots.len() && (dots[i].0, dots[i].1) == (x, y) {
                v += dots[i].2;
                i += 1;
            }
            self.over(x, y, c, v.min(1.0) * a);
        }
        total
    }

    fn ring(&mut self, i: &Item, share: f32, c: C, a: f32, back: f32) {
        let (rad, th) = (i.size, i.thick.max(2.0) / 2.0);
        let r = (rad + th + 2.0) as i32;
        // Open at the bottom: from half past seven round to half past four.
        let (from, span) = (-0.75 * std::f32::consts::PI, 1.5 * std::f32::consts::PI);
        for dy in -r..=r {
            for dx in -r..=r {
                let (x, y) = (i.x.floor() + dx as f32 + 0.5 - i.x, i.y.floor() + dy as f32 + 0.5 - i.y);
                let d = x.hypot(y);
                if (d - rad).abs() > th + 1.5 {
                    continue;
                }
                let an = x.atan2(-y); // 0 = up, clockwise
                let cover = |upto: f32| {
                    let mid = an.clamp(from, from + span * upto);
                    // Round ends.
                    let (ex, ey) = (rad * mid.sin(), -rad * mid.cos());
                    (th + 0.5 - (x - ex).hypot(y - ey)).clamp(0.0, 1.0)
                };
                let (px, py) = (i.x.floor() as i32 + dx, i.y.floor() as i32 + dy);
                self.over(px, py, C(1.0, 1.0, 1.0), cover(1.0) * back * a);
                if share > 0.002 {
                    self.over(px, py, c, cover(share) * a);
                }
            }
        }
    }

    fn bar(&mut self, i: &Item, share: f32, c: C, a: f32, back: f32) {
        let (l, th) = (i.size / 2.0, i.thick.max(2.0) / 2.0);
        for y in (i.y - th - 1.0) as i32..=(i.y + th + 1.0) as i32 {
            for x in (i.x - l - 1.0) as i32..=(i.x + l + 1.0) as i32 {
                let (u, v) = (x as f32 + 0.5 - i.x, y as f32 + 0.5 - i.y);
                let cover = |to: f32| {
                    let end = (-l + th + (2.0 * l - 2.0 * th) * to).max(-l + th);
                    (th + 0.5 - (u - u.clamp(-l + th, end)).hypot(v)).clamp(0.0, 1.0)
                };
                self.over(x, y, C(1.0, 1.0, 1.0), cover(1.0) * back * a);
                if share > 0.002 {
                    self.over(x, y, c, cover(share) * a);
                }
            }
        }
    }

    /// Draws everything anew. `frame`: a picture with its own transparency that goes under the numbers.
    pub fn draw(&mut self, o: &OverlayCfg, s: &Stats, smooth: &HashMap<String, f32>, n: &Now, frame: Option<&image::RgbaImage>) {
        self.layer.iter_mut().for_each(|p| *p = [0.0; 4]);
        if !o.on {
            return;
        }
        if let Some(f) = frame {
            let (ox, oy) = ((N as i32 - f.width() as i32) / 2, (N as i32 - f.height() as i32) / 2);
            for (x, y, p) in f.enumerate_pixels() {
                self.over(x as i32 + ox, y as i32 + oy, C(p[0] as f32 / 255.0, p[1] as f32 / 255.0, p[2] as f32 / 255.0), p[3] as f32 / 255.0);
            }
        }
        for i in &o.items {
            let own = |c: &str| from_hex(match c { "cpu" => &o.cpu, "gpu" => &o.gpu, "text" => &o.text, c => c }).unwrap_or(C(1.0, 1.0, 1.0));
            let mut c = own(&i.color);
            if o.heat && i.what.ends_with("_temp") {
                let t = s.get(&i.what).unwrap_or(0.0);
                c = mix(c, C(1.0, 0.16, 0.10), ((t - 72.0) / 14.0).clamp(0.0, 1.0));
            }
            let share = smooth.get(&i.what).copied().unwrap_or_else(|| s.share(&i.what));
            match i.style.as_str() {
                "ring" => self.ring(i, share, c, 1.0, 0.20),
                "bar" => self.bar(i, share, c, 1.0, 0.20),
                _ => {
                    let t = words(i, s, n);
                    if t.is_empty() {
                        continue;
                    }
                    let size = i.size.clamp(8.0, 260.0);
                    if o.shadow {
                        let d = (size * 0.035).clamp(1.0, 3.0);
                        for (dx, dy, a) in [(0.0, d, 0.55), (d, 0.0, 0.28), (-d, 0.0, 0.28), (0.0, -d, 0.28)] {
                            self.letters(&t, &o.font, i.bold, i.x + dx, i.y + dy, size, C(0.0, 0.0, 0.0), a);
                        }
                    }
                    self.letters(&t, &o.font, i.bold, i.x, i.y, size, c, 1.0);
                }
            }
        }
    }

    /// Bars and rings glide to their new value. Returns true while something still moves.
    pub fn glide(smooth: &mut HashMap<String, f32>, o: &OverlayCfg, s: &Stats, dt: f32) -> bool {
        let mut moves = false;
        for i in o.items.iter().filter(|i| i.style != "text") {
            let to = s.share(&i.what);
            let v = smooth.entry(i.what.clone()).or_insert(to);
            if (*v - to).abs() > 0.002 {
                *v += (to - *v) * (1.0 - (-dt / 0.35f32).exp());
                moves = true;
            } else {
                *v = to;
            }
        }
        moves
    }
}

// ------------------------------------------------------------------ TRCC's own frames

/// Reads the text positions out of one of TRCC's theme files.
pub fn from_trcc(b: &[u8]) -> Option<Vec<Item>> {
    struct R<'a>(&'a [u8], usize);
    impl<'a> R<'a> {
        fn u8(&mut self) -> Option<u8> {
            self.1 += 1;
            self.0.get(self.1 - 1).copied()
        }
        fn i32(&mut self) -> Option<i32> {
            Some(i32::from_le_bytes([self.u8()?, self.u8()?, self.u8()?, self.u8()?]))
        }
        fn str(&mut self) -> Option<String> {
            let (mut n, mut k) = (0usize, 0);
            loop {
                let b = self.u8()?;
                n |= ((b & 127) as usize) << k;
                k += 7;
                if b < 128 {
                    break;
                }
            }
            let s = self.0.get(self.1..self.1 + n)?;
            self.1 += n;
            Some(String::from_utf8_lossy(s).into())
        }
        /// font name, size, style, unit, character set, color -> (pixels, bold, color)
        fn font(&mut self) -> Option<(f32, bool, String)> {
            self.str()?;
            let size = f32::from_bits(self.i32()? as u32);
            let (style, unit) = (self.u8()?, self.u8()?);
            self.u8()?;
            self.u8()?;
            let c = [self.u8()?, self.u8()?, self.u8()?];
            // 3 = points, at 96 dots an inch
            Some((if unit == 3 { size * 96.0 / 72.0 } else { size }, style & 1 == 1, format!("#{:02x}{:02x}{:02x}", c[0], c[1], c[2])))
        }
    }
    fn put(out: &mut Vec<Item>, mode: i32, sub: i32, x: i32, y: i32, main: i32, val: i32, f: (f32, bool, String), text: &str) {
        let what = match (mode, main, val) {
            (0, 0, 1) => "cpu_temp",
            (0, 0, 2) => "cpu",
            (0, 0, 3) => "cpu_mhz",
            (0, 1, 1) => "gpu_temp",
            (0, 1, 2) => "gpu",
            (0, 1, 3) => "gpu_mhz",
            (0, 2, 2) => "mem",
            (1, ..) => if sub == 1 { "time12" } else { "time" },
            (2, ..) => "weekday",
            (3, ..) => "date",
            (4, ..) => "text",
            _ => return,
        };
        let text = match text { "星期" => "", t => t };
        out.push(Item { what: what.into(), style: "text".into(), x: x as f32, y: y as f32, size: f.0, color: f.2, unit: mode != 0 || sub == 1, text: text.into(), bold: f.1, thick: 10.0, form: match sub { 2 => 1, 3 => 2, 4 => 3, _ => 0 } });
    }
    let mut r = R(b, 0);
    let mut out = vec![];
    match r.u8()? {
        0xDD => {
            r.u8()?;
            for _ in 0..r.i32()?.clamp(0, 100) {
                let v = [r.i32()?, r.i32()?, r.i32()?, r.i32()?, r.i32()?, r.i32()?];
                let f = r.font()?;
                let text = r.str()?;
                put(&mut out, v[0], v[1], v[2], v[3], v[4], v[5], f, &text);
            }
        }
        0xDC => {
            (r.i32()?, r.i32()?);
            let text_on = r.u8()? != 0;
            r.u8()?;
            let on: Vec<bool> = (0..6).map(|_| r.u8().map(|b| b != 0)).collect::<Option<_>>()?;
            r.i32()?;
            let text = r.str()?;
            let fonts: Vec<_> = (0..13).map(|_| r.font()).collect::<Option<_>>()?;
            (r.u8()?, r.u8()?, r.i32()?, r.i32()?);
            let at: Vec<(i32, i32)> = (0..13).map(|_| Some((r.i32()?, r.i32()?))).collect::<Option<_>>()?;
            r.str()?;
            let unit = (r.u8()? != 0) as i32;
            (r.i32()?, r.u8()?, r.i32()?, r.i32()?, r.i32()?, r.i32()?, r.u8()?, r.i32()?, r.i32()?);
            if text_on && !text.is_empty() {
                put(&mut out, 4, 0, at[0].0, at[0].1, 0, 0, fonts[0].clone(), &text);
            }
            // value and name in turn: CPU heat, clock, load, then the same for the GPU
            for (k, (main, val)) in [(0, 1), (0, 3), (0, 2), (1, 1), (1, 3), (1, 2)].into_iter().enumerate() {
                if on[k] {
                    let (v, n) = (1 + k * 2, 2 + k * 2);
                    put(&mut out, 0, unit, at[v].0, at[v].1, main, val, fonts[v].clone(), "");
                    put(&mut out, 4, 0, at[n].0, at[n].1, 0, 0, fonts[n].clone(), if main == 0 { "CPU" } else { "GPU" });
                }
            }
            // date, weekday, time
            // Older files end here; that is fine.
            let mut more = || {
                let (any, date, clock) = (r.u8()? != 0, r.u8()? != 0, r.u8()? != 0);
                let (date_form, clock_form) = (r.i32()?, r.i32()?);
                let (d, c) = ((r.i32()?, r.i32()?), (r.i32()?, r.i32()?));
                let (df, cf) = (r.font()?, r.font()?);
                let (week, wx, wy, wf) = (r.u8()? != 0, r.i32()?, r.i32()?, r.font()?);
                if any && date {
                    put(&mut out, 3, date_form, d.0, d.1, 0, 0, df, "");
                }
                if any && clock {
                    put(&mut out, 1, clock_form, c.0, c.1, 0, 0, cf, "");
                }
                if any && week {
                    put(&mut out, 2, 0, wx, wy, 0, 0, wf, "");
                }
                Some(())
            };
            more();
        }
        _ => return None,
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn now() -> Now {
        Now { year: 2026, month: 12, day: 31, week: 4, hour: 21, minute: 5 }
    }
    #[test]
    fn words_say_what_is_measured() {
        let s = Stats { cpu_temp: Some(61.6), cpu: Some(7.2), vram_gb: Some(2.44), ..Default::default() };
        let w = |what: &str, unit: bool, form: u8| words(&Item { what: what.into(), unit, form, ..Default::default() }, &s, &now());
        assert_eq!([w("cpu_temp", true, 0), w("cpu_temp", false, 0), w("cpu", true, 0), w("vram_gb", true, 0), w("gpu", true, 0)], ["62°", "62", "7%", "2.4 GB", "--"]);
        assert_eq!([w("time", true, 0), w("time12", true, 0), w("weekday", true, 0), w("date", true, 0), w("date", true, 3)], ["21:05", "9:05 PM", "THU", "2026/12/31", "31/12"]);
    }
    #[test]
    fn every_layout_stays_on_the_screen() {
        let s = Stats { cpu: Some(100.0), cpu_temp: Some(100.0), cpu_mhz: Some(5225.0), gpu: Some(100.0), gpu_temp: Some(100.0), vram_temp: Some(100.0), gpu_mhz: Some(3100.0), vram: Some(100.0), vram_gb: Some(15.9), mem: Some(100.0), mem_gb: Some(63.9) };
        for (id, _) in PRESETS {
            let mut p = Painter::default();
            let o = OverlayCfg { items: preset(id), shadow: false, ..Default::default() };
            assert!(!o.items.is_empty());
            p.draw(&o, &s, &HashMap::new(), &now(), None);
            let lit = p.layer.iter().filter(|c| c[3] > 0.5).count();
            assert!(lit > 900, "{id} shows almost nothing: {lit}");
            // The panel has rounded corners and a rim: keep three pixels free all around.
            let rim = (0..N).any(|k| [k, (N - 1) * N + k, k * N, k * N + N - 1, 2 * N + k, k * N + 2, (N - 3) * N + k, k * N + N - 3].iter().any(|i| p.layer[*i][3] > 0.1));
            assert!(!rim, "{id} touches the edge");
        }
    }
    #[test]
    fn off_means_nothing() {
        let mut p = Painter::default();
        p.draw(&OverlayCfg { on: false, ..Default::default() }, &Stats::default(), &HashMap::new(), &now(), None);
        assert!(p.layer.iter().all(|c| c[3] == 0.0));
        assert_eq!(needs(&OverlayCfg { on: false, ..Default::default() }), (false, false));
        assert_eq!(needs(&OverlayCfg::default()), (true, true));
    }
}
