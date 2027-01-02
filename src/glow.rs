//! IVY Glow: the colors of the PC itself - mainboard, what hangs on its headers (fans,
//! strips, pump, graphics card) and the RAM.
//!
//! It runs inside the light engine and uses the same effects. Every effect is worked out
//! on the layout of the light strip; each LED of the PC then takes the color of the place
//! it has in the picture. So one effect runs across everything as one setup.
//!
//! The screen is the exception: the PC does not copy the strip's edge colors. It shows the
//! screen's ambience, worked out the way the side monitors do it (`side.rs`).
use crate::color::*;
use crate::config::{Config, ModeCfg};
use crate::disco::Swell;
use crate::engine::Shared;
use crate::fusion::{self, Fusion};
use crate::layout::Layout;
use crate::modes::{self, def, on_chip, MODES};
use crate::output::{self, Look};
use crate::player::{Inputs, Player};
use crate::presets;
use crate::side;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};
use std::sync::atomic::Ordering::Relaxed;
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

/// Width to height of the picture of the PC.
pub const ASPECT: f32 = 1.6;
/// Outputs a part can hang on, and how many LEDs each one has at most.
pub const CHANNELS: [(&str, usize); 5] = [("header1", fusion::HEADER_LEDS), ("header2", fusion::HEADER_LEDS), ("board", fusion::ZONES), ("ram1", crate::ram::MAX), ("ram2", crate::ram::MAX)];
/// What a part can show instead of an effect.
pub const SHOWS: [&str; 8] = ["", "cpu_temp", "cpu", "gpu_temp", "gpu", "mem", "vram", "vram_temp"];
const KINDS: [&str; 6] = ["fan", "pump", "strip", "gpu", "board", "ram"];

/// One thing with lights in the PC.
#[derive(Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Part {
    pub id: String,
    pub name: String,
    /// "fan", "pump", "strip", "gpu", "board" or "ram": how it is drawn
    pub kind: String,
    /// where it is plugged in, see `CHANNELS`
    pub channel: String,
    /// its first LED on that output, counting from 0
    pub first: usize,
    pub count: usize,
    /// middle of the part in the picture, 0..1
    pub x: f32,
    pub y: f32,
    /// length or width of the part, as a share of the picture's width
    pub size: f32,
    /// degrees
    pub turn: f32,
    pub on: bool,
    /// 0..100
    pub bright: f32,
    /// the other way round
    pub flip: bool,
    /// its own effect, empty = the same as everything
    pub mode: String,
    /// its own colors, empty = the effect's
    pub colors: Vec<String>,
    /// its own speed, 0..100
    pub speed: Option<f32>,
    /// "" or one of `SHOWS`
    pub shows: String,
    /// shows the whole effect along itself instead of its slice of the picture
    pub alone: bool,
    /// "Spin": how many LEDs make one circle, such as those of a single fan; 0 = guess
    pub ring: usize,
}

impl Default for Part {
    fn default() -> Self {
        Part { id: String::new(), name: "New part".into(), kind: "strip".into(), channel: "header1".into(), first: 0, count: 12, x: 0.5, y: 0.5, size: 0.2, turn: 0.0, on: true, bright: 100.0, flip: false, mode: String::new(), colors: vec![], speed: None, shows: String::new(), alone: false, ring: 0 }
    }
}

/// Points and colors of the temperature and load displays. Empty means: as in "PC Load & Heat".
#[derive(Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Gauge {
    pub vals: HashMap<String, f32>,
    /// cool, warm, hot
    pub colors: Vec<String>,
}

/// How "PC Load & Heat" shows on the PC.
#[derive(Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct LoadLook {
    /// "parts": every part one steady color for a reading. "strip": the strip's
    /// gauges, spread over the picture.
    pub look: String,
    /// the one reading every part shows; empty = each part its own
    pub all: String,
    /// with `all` empty: what a part shows, by its id; else what suits its kind
    pub shows: BTreeMap<String, String>,
}
impl Default for LoadLook {
    fn default() -> Self {
        LoadLook { look: "parts".into(), all: "cpu_temp".into(), shows: Default::default() }
    }
}

/// What a part is best at showing.
fn suits(p: &Part) -> &'static str {
    match p.kind.as_str() {
        "gpu" | "pump" => "gpu_temp",
        "board" => "cpu",
        "ram" => "mem",
        _ => "cpu_temp",
    }
}

/// The reading a part shows while the PC plays "PC Load & Heat" one color per part.
fn load_reading<'a>(c: &'a Config, p: &Part) -> &'a str {
    if !c.glow.load.all.is_empty() {
        return &c.glow.load.all;
    }
    c.glow.load.shows.get(&p.id).map(String::as_str).unwrap_or_else(|| suits(p))
}

/// Where a reading stands between cool (or idle) and hot (or busy), 0..1.
pub fn reading_level(c: &Config, reading: &str, inp: &Inputs) -> Option<f32> {
    let share = |t: f32, green: &str, red: &str| {
        let (a, b) = (gauge_point(c, green), gauge_point(c, red));
        ((t - a) / (b - a).max(1.0)).clamp(0.0, 1.0)
    };
    match reading {
        "cpu_temp" => inp.temp.map(|t| share(t, "cgreen", "cred")),
        "cpu" => Some(inp.cpu),
        "gpu_temp" => inp.gpu.map(|g| share(g.temp, "ggreen", "gred")),
        "gpu" => inp.gpu.map(|g| g.busy),
        "mem" => Some(inp.mem),
        "vram" => inp.gpu.and_then(|g| g.vram),
        "vram_temp" => inp.gpu.and_then(|g| g.vram_temp).map(|t| share(t, "mgreen", "mred")),
        _ => None,
    }
}

/// What has to be measured for a reading.
pub fn reading_needs(reading: &str) -> u8 {
    match reading {
        "cpu_temp" => modes::HEAT,
        "cpu" | "mem" => modes::LOAD,
        "gpu_temp" | "gpu" | "vram" | "vram_temp" => modes::GPU,
        _ => 0,
    }
}

/// The reading the cooler's own lights show: the screen on it shows the same.
pub fn cooler_reading(c: &Config) -> &str {
    match c.glow.parts.iter().find(|p| p.kind == "pump") {
        Some(p) => load_reading(c, p),
        None if !c.glow.load.all.is_empty() => &c.glow.load.all,
        None => "cpu_temp",
    }
}

fn on_parts(c: &Config, p: &Part) -> bool {
    c.glow.load.look != "strip" && playing(c, p) == "load"
}

/// How things were before the one shortcut turned the ambience on.
#[derive(Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct Before {
    pub mode: String,
    pub on: bool,
    pub glow_on: bool,
    pub side_called: bool,
    pub side_dismissed: bool,
    /// what the cooler was doing
    pub cooler_on: bool,
    pub cooler_item: String,
    /// the side monitors' look; empty = noted by an older version, or a preset looks after it
    pub side_style: String,

    /// the sync preset that was running, to put back on again
    pub preset: String,
}

/// How the PC shows the screen. A value left empty is taken from the side monitors.
#[derive(Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Ambience {
    /// "picture" (a soft copy of the screen), "one" (one color), "left" or "right"
    /// (carries on from that side, like a side monitor there)
    pub look: String,
    /// 0..100
    pub spread: Option<f32>,
    pub vivid: Option<f32>,
    pub smooth: Option<f32>,
}
impl Default for Ambience {
    fn default() -> Self {
        Ambience { look: "picture".into(), spread: None, vivid: None, smooth: None }
    }
}
const LOOKS: [&str; 4] = ["picture", "one", "left", "right"];

#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct GlowCfg {
    pub on: bool,
    /// 0..100
    pub bright: f32,
    /// the PC shows the same effect as the light strip
    pub together: bool,
    /// the PC's own effect when it is not
    pub mode: String,
    /// settings of effects that differ from IVY Light's
    pub modes: HashMap<String, ModeCfg>,
    /// left and right swapped, for everything
    pub flip: bool,
    pub ambience: Ambience,
    pub parts: Vec<Part>,
    /// order the headers want the colors in
    pub order: [String; 2],
    pub gauge: Gauge,
    pub load: LoadLook,
    /// the one shortcut for all the ambience
    pub key: String,
    pub before: Option<Before>,
    /// SignalRGB's own start-with-Windows entry, kept so it can be put back
    pub their_start: Option<String>,
}

fn part(id: &str, name: &str, kind: &str, channel: &str, count: usize, x: f32, y: f32, size: f32, turn: f32) -> Part {
    Part { id: id.into(), name: name.into(), kind: kind.into(), channel: channel.into(), count, x, y, size, turn, ..Default::default() }
}

pub fn default_parts() -> Vec<Part> {
    vec![
        // As found in this PC: the fans on header 1; the cooler and the graphics card on header 2.
        part("fans", "Fans", "strip", "header1", fusion::HEADER_LEDS, 0.5, 0.1, 0.62, 0.0),
        part("cooler", "Cooler", "pump", "header2", fusion::HEADER_LEDS, 0.36, 0.45, 0.17, 0.0),
        part("gpu", "Graphics card", "gpu", "header2", fusion::HEADER_LEDS, 0.5, 0.78, 0.6, 0.0),
        part("board", "Motherboard", "board", "board", fusion::ZONES, 0.16, 0.45, 0.14, 0.0),
        part("ram1", "RAM 1", "ram", "ram1", 8, 0.63, 0.42, 0.22, 90.0),
        part("ram2", "RAM 2", "ram", "ram2", 8, 0.72, 0.42, 0.22, 90.0),
    ]
}

impl Default for GlowCfg {
    fn default() -> Self {
        // The colors of the SignalRGB effect this takes over from ("Pastel Dream").
        let dream = ModeCfg { vals: HashMap::new(), colors: vec!["#f200ff".into(), "#5200ff".into(), "#0d80f2".into()] };
        GlowCfg { on: true, bright: 100.0, together: false, mode: "aurora".into(), modes: HashMap::from([("aurora".to_string(), dream)]), flip: false, ambience: Ambience::default(), parts: default_parts(), order: ["GRB".into(), "GRB".into()], gauge: Gauge::default(), load: LoadLook::default(), key: "Alt+C".into(), before: None, their_start: None }
    }
}

impl GlowCfg {
    pub fn tidy(&mut self) {
        self.bright = self.bright.clamp(1.0, 100.0);
        if def(&self.mode).is_none_or(|d| on_chip(d.id)) {
            self.mode = "aurora".into();
        }
        if !LOOKS.contains(&self.ambience.look.as_str()) {
            self.ambience.look = "picture".into();
        }
        for v in [&mut self.ambience.spread, &mut self.ambience.vivid, &mut self.ambience.smooth] {
            *v = v.map(|v| v.clamp(0.0, 100.0));
        }
        if self.load.look != "strip" {
            self.load.look = "parts".into();
        }
        if !SHOWS.contains(&self.load.all.as_str()) {
            self.load.all = "cpu_temp".into();
        }
        self.load.shows.retain(|_, v| !v.is_empty() && SHOWS.contains(&v.as_str()));
        self.parts.truncate(32);
        let mut seen: Vec<String> = vec![];
        for (i, p) in self.parts.iter_mut().enumerate() {
            if p.id.is_empty() || seen.contains(&p.id) {
                p.id = format!("part{i}");
            }
            seen.push(p.id.clone());
            let cap = CHANNELS.iter().find(|c| c.0 == p.channel).map(|c| c.1);
            if cap.is_none() {
                p.channel = "header1".into();
            }
            let cap = cap.unwrap_or(fusion::HEADER_LEDS);
            p.first = p.first.min(cap - 1);
            p.count = p.count.clamp(1, cap - p.first);
            if !KINDS.contains(&p.kind.as_str()) {
                p.kind = "strip".into();
            }
            if !SHOWS.contains(&p.shows.as_str()) {
                p.shows.clear();
            }
            if !p.mode.is_empty() && def(&p.mode).is_none_or(|d| on_chip(d.id)) {
                p.mode.clear();
            }
            p.x = p.x.clamp(0.0, 1.0);
            p.y = p.y.clamp(0.0, 1.0);
            p.size = p.size.clamp(0.02, 1.0);
            p.turn = p.turn.rem_euclid(360.0);
            p.bright = p.bright.clamp(0.0, 100.0);
            p.ring = p.ring.min(cap);
            p.speed = p.speed.map(|s| s.clamp(0.0, 100.0));
        }
    }
}

/// Two parts that hang on some of the same LEDs.
pub fn shares(a: &Part, b: &Part) -> bool {
    a.channel == b.channel && a.first < b.first + b.count && b.first < a.first + a.count
}

/// LEDs of one fan, as long as nobody has said how many there are. Rather too few than too
/// many: a light sent to LEDs that are not there leaves the fan dark for a moment.
const FAN: usize = 8;

/// How many LEDs a light takes for one circle in this part; None = it is a row, where
/// the light runs there and back: memory, graphics card, mainboard.
pub fn circle(p: &Part) -> Option<usize> {
    // A header that nobody has measured holds a chain of fans, not one with 60 lights.
    let guess = if p.count >= fusion::HEADER_LEDS { FAN } else { p.count };
    match p.kind.as_str() {
        "ram" | "gpu" | "board" => None,
        "strip" if p.ring == 0 && p.count < fusion::HEADER_LEDS => None,
        _ => Some(if p.ring > 0 { p.ring } else { guess }),
    }
}

// ------------------------------------------------------------------ geometry

/// Where each LED of a part sits in the picture (x of its width, y of its height).
pub fn spots(p: &Part) -> Vec<(f32, f32)> {
    let n = p.count.max(1);
    let (sin, cos) = p.turn.to_radians().sin_cos();
    // Turns a point given in widths around the part's middle.
    let at = |dx: f32, dy: f32| ((p.x + dx * cos - dy * sin).clamp(0.0, 1.0), (p.y + (dx * sin + dy * cos) * ASPECT).clamp(0.0, 1.0));
    (0..n)
        .map(|i| match p.kind.as_str() {
            "fan" | "pump" => {
                let a = i as f32 / n as f32 * std::f32::consts::TAU - std::f32::consts::FRAC_PI_2;
                at(a.cos() * p.size / 2.0, a.sin() * p.size / 2.0)
            }
            "board" => {
                let cols = n.div_ceil(2).max(1);
                let (c, r) = (i % cols, i / cols);
                at(((c as f32 + 0.5) / cols as f32 - 0.5) * p.size, (r as f32 - 0.5) * p.size * 0.3)
            }
            _ => at(((i as f32 + 0.5) / n as f32 - 0.5) * p.size, 0.0),
        })
        .collect()
}

/// Where on the strip a spot of the picture looks: up the left side, over the top, down the right.
pub fn place(x: f32, y: f32) -> f32 {
    let a = ((x - 0.5) * ASPECT).atan2(0.62 - y);
    (0.5 + a / (1.5 * std::f32::consts::PI)).clamp(0.0, 1.0)
}

/// As `sample`, for a row of numbers.
fn between(row: &[f32], t: f32) -> f32 {
    let x = t.clamp(0.0, 1.0) * row.len().saturating_sub(1) as f32;
    let at = |i: usize| row.get(i.min(row.len().saturating_sub(1))).copied().unwrap_or(0.0);
    at(x as usize) * (1.0 - x.fract()) + at(x as usize + 1) * x.fract()
}

pub fn sample(frame: &[C], t: f32) -> C {
    match frame.len() {
        0 => BLACK,
        1 => frame[0],
        n => {
            let x = t.clamp(0.0, 1.0) * (n - 1) as f32;
            let i = (x as usize).min(n - 2);
            let k = x - i as f32;
            frame[i] * (1.0 - k) + frame[i + 1] * k
        }
    }
}

// ------------------------------------------------------------------ colors

/// What goes to the hardware.
#[derive(Clone, Default, PartialEq, Debug)]
pub struct Wire {
    pub header: [Vec<[u8; 3]>; 2],
    pub zones: [[u8; 3]; fusion::ZONES],
    /// red, green, blue; the helper knows the order the sticks want
    pub ram: [Vec<[u8; 3]>; 2],
}

#[derive(Default)]
pub struct Glow {
    all: Option<Player>,
    own: HashMap<String, Player>,
    level: HashMap<String, f32>,
    master: f32,
    t: f64,
    seed: u64,
    /// what the screen's ambience is at every LED, all parts one after another
    screen: side::Ambient,
    /// where the light of "Spin" is, for everything and for parts with a speed of their own
    pub turn: f64,
    turns: HashMap<String, f64>,
    /// colors of every part, in the order of the settings
    pub parts: Vec<Vec<C>>,
    /// parts that take their light from the music and their colors from the screen
    mix: Vec<bool>,
    /// that light along the strip, when its effect is such a one
    pub beat: Vec<f32>,
    /// which lamps of the strip each place of the cooler's screen is near to
    near: Option<side::Lens>,
    /// its colors at full strength, and the light on them
    pub cooler: Vec<C>,
    swell: Vec<Swell>,
}

/// The PC takes its picture from the strip's effect. Never for the screen: see `AMBIENCE`.
pub fn follows_strip(c: &Config) -> bool {
    c.glow.before.is_none() && c.glow.together && !on_chip(&c.mode) && c.mode != AMBIENCE
}

/// The effect that, on the PC, means the ambience of the screen.
pub const AMBIENCE: &str = "sync";

/// What a part is playing; empty while it shows a temperature or load.
fn playing<'a>(c: &'a Config, p: &'a Part) -> &'a str {
    if c.glow.before.is_some() {
        AMBIENCE
    } else if !p.shows.is_empty() {
        ""
    } else if !p.mode.is_empty() && presets::active(c).is_none() {
        &p.mode
    } else {
        plays(c)
    }
}

/// Where a place in front of the PC (x and y, 0..1) looks on the screen, in heights of the
/// screen (x 0..aspect, y 0..1), and how blurred. `look` as in `Ambience`, `spread` 0..1.
pub fn screen_place(look: &str, spread: f32, aspect: f32, (x, y): (f32, f32)) -> ((f32, f32), f32) {
    match look {
        "one" => ((aspect / 2.0, 0.5), 50.0),
        // Like a side monitor on that side: from the edge a little way into the picture,
        // softer the further the place is from the screen.
        side @ ("left" | "right") => {
            let out = if side == "left" { 1.0 - x } else { x } * 0.5;
            let blur = 0.09 + 0.10 * spread + 0.22 * out;
            let inwards = blur * 0.8;
            ((if side == "left" { inwards } else { aspect - inwards }, y), blur)
        }
        _ => ((x * aspect, y), 0.05 + 0.28 * spread),
    }
}

/// Every LED's place on the screen.
fn looks(c: &Config, aspect: f32) -> Vec<((f32, f32), f32)> {
    let a = &c.glow.ambience;
    let spread = a.spread.unwrap_or(c.side.spread) / 100.0;
    c.glow.parts.iter().flat_map(|p| spots(p).into_iter().map(|(x, y)| screen_place(&a.look, spread, aspect, (if c.glow.flip { 1.0 - x } else { x }, y)))).collect()
}

/// Settings of an effect as the PC plays it: its own, else those IVY Light uses.
fn settings(c: &Config, id: &str) -> ModeCfg {
    c.glow.modes.get(id).or_else(|| c.modes.get(id)).cloned().unwrap_or_default()
}

/// The effect the PC shows, apart from parts with an own one.
pub fn plays(c: &Config) -> &str {
    if c.glow.before.is_some() {
        AMBIENCE
    } else if c.glow.together && !on_chip(&c.mode) {
        &c.mode
    } else {
        &c.glow.mode
    }
}

/// Most of the lights show something of their own, so the common effect says little.
pub fn mostly_own(c: &Config) -> bool {
    let (mut own, mut all) = (0, 0);
    for p in c.glow.parts.iter().filter(|p| p.on) {
        all += p.count;
        own += if playing(c, p).is_empty() || wants_own(c, p) { p.count } else { 0 };
    }
    own * 2 > all
}

/// A part with its own effect, colors or speed needs its own player.
fn wants_own(c: &Config, p: &Part) -> bool {
    // A sync preset is meant to run through every part, so their own wishes wait.
    presets::active(c).is_none() && !matches!(playing(c, p), "" | AMBIENCE) && (!p.mode.is_empty() || !p.colors.is_empty() || p.speed.is_some())
}

/// Music in the colors of the screen: on the PC these are those of its ambience.
fn mixes(c: &Config, p: &Part) -> bool {
    let id = playing(c, p);
    if wants_own(c, p) {
        modes::mixes(id, &own_settings(c, p).1)
    } else if follows_strip(c) {
        c.modes.get(id).is_some_and(|m| modes::mixes(id, m))
    } else {
        modes::mixes(id, &settings(c, id))
    }
}

/// For `on_cooler`, the ambience of the screen is needed.
pub fn cooler_looks(c: &Config) -> bool {
    [(plays(c), settings(c, plays(c))), (&c.mode, c.modes.get(&c.mode).cloned().unwrap_or_default())].iter().any(|(id, m)| *id == AMBIENCE || modes::mixes(id, m))
}

/// The effect of a part with wishes of its own, and its settings.
fn own_settings<'a>(c: &'a Config, p: &'a Part) -> (&'a str, ModeCfg) {
    let id = if p.mode.is_empty() { plays(c) } else { &p.mode };
    let mut m = if p.mode.is_empty() && follows_strip(c) { c.modes.get(id).cloned().unwrap_or_default() } else { settings(c, id) };
    if !p.colors.is_empty() {
        m.colors = p.colors.clone();
    }
    if let Some(s) = p.speed {
        m.vals.insert("speed".into(), s);
    }
    (id, m)
}

/// "Spin" as it is set for everything in the PC.
fn spin_settings(c: &Config) -> ModeCfg {
    if follows_strip(c) || plays(c) != "spin" { c.modes.get("spin").cloned().unwrap_or_default() } else { settings(c, "spin") }
}

/// Color, tail and glow of a "Spin", and how many turns it makes a second.
fn spin_look(m: &ModeCfg) -> (C, f32, f32, f64) {
    let d = def("spin").unwrap_or(&MODES[0]);
    let v = |key: &str| m.vals.get(key).copied().or_else(|| d.params.iter().find(|p| p.key == key).map(|p| p.def)).unwrap_or(50.0);
    let col = m.colors.first().map(String::as_str).or(d.colors.first().copied()).and_then(from_hex).unwrap_or(WHITE);
    (col, v("tail") / 100.0, v("base") / 100.0, modes::pace(v("speed")) as f64 * modes::SPIN_TURNS)
}

fn player_for(old: Option<Player>, id: &str, m: ModeCfg, seed: u64) -> Player {
    match old {
        Some(mut p) if p.def.id == id => {
            p.tune(m, None);
            p
        }
        _ => Player::new(def(id).unwrap_or(&MODES[0]), m.vals, &m.colors, seed),
    }
}

/// The points of a gauge: the PC's own, else those of "PC Load & Heat".
pub fn gauge_point(c: &Config, key: &str) -> f32 {
    let load = def("load").unwrap_or(&MODES[0]);
    c.glow.gauge.vals.get(key).or_else(|| c.modes.get("load").and_then(|m| m.vals.get(key))).copied().unwrap_or_else(|| load.params.iter().find(|p| p.key == key).map(|p| p.def).unwrap_or(60.0))
}

pub fn gauge_scale(c: &Config) -> Vec<C> {
    let own: Vec<C> = c.glow.gauge.colors.iter().filter_map(|s| from_hex(s)).collect();
    if own.len() == 3 {
        return own;
    }
    let theirs: Vec<C> = c.modes.get("load").map(|m| m.colors.iter().filter_map(|s| from_hex(s)).collect()).unwrap_or_default();
    modes::gauge_colors(&theirs).2
}

impl Glow {
    /// After any change of the settings.
    pub fn tune(&mut self, c: &Config) {
        self.screen.forget();
        self.near = None;
        self.mix = c.glow.parts.iter().map(|p| mixes(c, p)).collect();
        self.all = if follows_strip(c) || plays(c) == AMBIENCE {
            None
        } else {
            self.seed += 1;
            Some(player_for(self.all.take(), &c.glow.mode, settings(c, &c.glow.mode), 100 + self.seed))
        };
        let mut old = std::mem::take(&mut self.own);
        for (i, p) in c.glow.parts.iter().enumerate().filter(|(_, p)| wants_own(c, p)) {
            let (id, m) = own_settings(c, p);
            let was = old.remove(&p.id);
            self.own.insert(p.id.clone(), player_for(was, id, m, 200 + i as u64));
        }
    }

    /// What the effects and displays of the PC have to know.
    pub fn needs(&self, c: &Config) -> u8 {
        let mut n = self.all.iter().chain(self.own.values()).fold(0, |n, p| n | modes::needs(p.def, &p.vals));
        for p in c.glow.parts.iter().filter(|p| p.on) {
            if playing(c, p) == AMBIENCE {
                n |= modes::SCREEN;
            } else if c.glow.before.is_none() {
                let shows = if p.shows.is_empty() && on_parts(c, p) { load_reading(c, p) } else { p.shows.as_str() };
                n |= reading_needs(shows);
            }
        }
        n
    }

    /// The PC's effect as it runs along the strip, for others who want to look like the PC.
    pub fn picture<'a>(&'a self, strip: &'a [C]) -> &'a [C] {
        self.all.as_ref().map_or(strip, |p| &p.out)
    }

    /// What the lights in the PC show, as a soft picture for the cooler: `frost::GRID` colors each
    /// way. `strip` and `screen`: the strip's picture, and the ambience at those places.
    ///
    /// Every place looks at the lamps around it, as if the strip ran round the cooler's screen, so
    /// bass swells from below and treble from above. Giving each place the one lamp an LED there
    /// has (`place`) draws hard rays round the middle.
    ///
    /// Music comes up and dies away more softly than in the lamps: a whole screen that changes
    /// by half from one picture to the next looks broken.
    #[allow(clippy::too_many_arguments)]
    pub fn on_cooler(&mut self, c: &Config, lay: &Layout, dt: f32, lit: bool, strip: &[C], screen: &[C], main: C) -> Vec<C> {
        // While the lights in the PC are off, the strip says what is played.
        let own = self.all.as_ref().filter(|_| lit);
        let (frame, beat) = own.map_or((strip, &self.beat), |p| (&p.out[..], &p.beat));
        let id = if lit || c.glow.before.is_some() { plays(c) } else { &c.mode };
        let n = crate::frost::GRID;
        let here = |k: usize| screen.get(k).copied().unwrap_or(BLACK);
        let mid = |k: usize| (k as f32 + 0.5) / n as f32;
        let near = self.near.get_or_insert_with(|| {
            let places: Vec<_> = (0..n * n).map(|k| ((if c.glow.flip { 1.0 - mid(k % n) } else { mid(k % n) }, mid(k / n)), 0.3)).collect();
            side::Lens::of_points(&places, &lay.pts.iter().map(|p| (p.x, p.y)).collect::<Vec<_>>())
        });
        let (to, light): (Vec<C>, Vec<f32>) = if id == AMBIENCE || !beat.is_empty() {
            ((0..n * n).map(|k| dye(here(k), main)).collect(), if beat.is_empty() { vec![1.0; n * n] } else { near.light(beat).collect() })
        } else if frame.len() == lay.n {
            // The brighter lamps decide on the color, all of them on how bright it is.
            let colors = near.look(&frame.iter().map(|c| (C(c.0 * c.0, c.1 * c.1, c.2 * c.2), 0.02 + c.peak())).collect::<Vec<_>>(), 0.0, 1.0);
            let peaks: Vec<f32> = frame.iter().map(|c| c.peak()).collect();
            (colors.iter().map(|c| *c * (1.0 / c.peak().max(0.001))).collect(), near.light(&peaks).collect())
        } else {
            (vec![BLACK; n * n], vec![0.0; n * n])
        };
        // Another cover or another scene glides in.
        let musical = def(id).is_some_and(|d| d.needs & modes::AUDIO != 0);
        let slow = c.frost.slow();
        let pace = follow(dt, if musical || id == AMBIENCE { 0.35 * slow.0.max(1.0) } else { 0.05 * slow.1 });
        if self.cooler.len() != to.len() {
            self.cooler = to;
            self.swell = vec![Swell::default(); n * n];
        } else {
            self.cooler.iter_mut().zip(&to).for_each(|(a, b)| *a = mix(*a, *b, pace));
        }
        let (rise, fall) = if musical { (0.038, 0.11) } else { (0.02, 0.02) };
        let lit: Vec<f32> = self.swell.iter_mut().zip(&light).map(|(s, b)| s.step(*b, rise * slow.0, fall * slow.1, dt)).collect();
        if id == AMBIENCE {
            return (0..n * n).map(here).collect();
        }
        self.cooler.iter().zip(lit).map(|(c, b)| *c * b).collect()
    }

    /// True while there is light, or it is still fading out.
    pub fn busy(&self, lit: bool) -> bool {
        lit || self.master > 0.0
    }

    /// Moves the light of "Spin" on. Also while only the cooler's screen shows it.
    pub fn spin(&mut self, c: &Config, dt: f32) {
        self.turn = (self.turn + dt as f64 * spin_look(&spin_settings(c)).3).fract();
        for (id, at) in &mut self.turns {
            if let Some(p) = c.glow.parts.iter().find(|p| p.id == *id) {
                *at = (*at + dt as f64 * spin_look(&own_settings(c, p).1).3).fract();
            }
        }
    }

    /// A circle of `n` places for the cooler's screen, in step with the PC.
    pub fn spin_ring(&self, c: &Config, n: usize) -> Vec<C> {
        let (col, tail, base, _) = spin_look(&spin_settings(c));
        (0..n).map(|i| modes::spin_color(col, modes::spin_light(i, n, self.turn as f32, tail), base)).collect()
    }

    /// Works out every LED. `strip` is the light strip's picture of this moment.
    pub fn step(&mut self, c: &Config, lay: &Layout, strip: &[C], inp: &Inputs, dt: f32, lit: bool, find: Option<&str>) {
        let goal = if lit { 1.0 } else { 0.0 };
        self.master = if self.master < goal { (self.master + dt / 0.5).min(goal) } else { (self.master - dt / 0.5).max(goal) };
        self.t += dt as f64;
        self.parts.resize_with(c.glow.parts.len(), Vec::new);
        if self.master <= 0.0 && find.is_none() {
            for (out, p) in self.parts.iter_mut().zip(&c.glow.parts) {
                out.clear();
                out.resize(p.count, BLACK);
            }
            return;
        }
        if let Some(p) = &mut self.all {
            p.step(lay, inp, dt);
        }
        for p in self.own.values_mut() {
            p.step(lay, inp, dt);
        }
        if c.glow.parts.iter().enumerate().any(|(k, p)| p.on && (playing(c, p) == AMBIENCE || self.mix.get(k) == Some(&true))) {
            let a = &c.glow.ambience;
            self.screen.step(&inp.screen, lay.aspect, || looks(c, lay.aspect), a.vivid.unwrap_or(c.side.vivid), a.smooth.unwrap_or(c.side.smooth), dt);
        }
        let found = find.and_then(|id| c.glow.parts.iter().find(|p| p.id == id));
        let m = ease(self.master);
        let mut led = 0;
        for (k, p) in c.glow.parts.iter().enumerate() {
            let mut out = std::mem::take(&mut self.parts[k]);
            out.clear();
            out.resize(p.count, BLACK);
            if p.on {
                if playing(c, p) == AMBIENCE {
                    // Nothing yet means no picture of the screen has arrived.
                    for (a, col) in out.iter_mut().zip(self.screen.soft.iter().skip(led)) {
                        *a = *col;
                    }
                } else if !p.shows.is_empty() {
                    // A load fills a part that has room for it; a temperature colors all of it.
                    self.gauge(c, p, &p.shows, !p.shows.ends_with("temp") && p.count >= 4, inp, dt, &mut out);
                } else if on_parts(c, p) {
                    self.gauge(c, p, load_reading(c, p), false, inp, dt, &mut out);
                } else if playing(c, p) == "spin" {
                    let own = wants_own(c, p);
                    let (col, tail, base, _) = spin_look(&if own { own_settings(c, p).1 } else { spin_settings(c) });
                    // Without a speed of its own a part stays in step with the others.
                    let turn = if own && p.speed.is_some() { *self.turns.entry(p.id.clone()).or_insert(self.turn) } else { self.turn } as f32;
                    let n = out.len();
                    for (i, a) in out.iter_mut().enumerate() {
                        *a = modes::spin_color(col, match circle(p) {
                            Some(r) => modes::spin_light(i % r.max(1), r, turn, tail),
                            None => modes::sweep_light(i, n, turn, tail),
                        }, base);
                    }
                } else {
                    let (frame, beat) = match (self.own.get(&p.id), &self.all) {
                        (Some(own), _) => (&own.out[..], &own.beat),
                        (None, Some(all)) => (&all.out[..], &all.beat),
                        (None, None) => (strip, &self.beat),
                    };
                    let mixed = self.mix.get(k) == Some(&true);
                    let spots = if p.alone { vec![] } else { spots(p) };
                    for (i, a) in out.iter_mut().enumerate() {
                        let t = match spots.get(i) {
                            Some(&(x, y)) => place(if c.glow.flip { 1.0 - x } else { x }, y),
                            None => (i as f32 + 0.5) / p.count as f32,
                        };
                        *a = if mixed {
                            dye(self.screen.soft.get(led + i).copied().unwrap_or(BLACK), inp.main) * between(beat, t)
                        } else {
                            sample(frame, t)
                        };
                    }
                }
                if p.flip {
                    out.reverse();
                }
                let b = p.bright / 100.0 * c.glow.bright / 100.0 * m;
                for a in &mut out {
                    *a = a.clamp() * b;
                }
            }
            // "Find it": the part blinks white, so it can be told apart.
            if find.is_some() {
                let white = if (self.t * 3.0) as u64 % 2 == 0 { 0.7 } else { 0.0 };
                let v = if found.is_some_and(|f| f.id == p.id || shares(f, p)) { WHITE * white } else { BLACK };
                out.iter_mut().for_each(|a| *a = v);
            }
            self.parts[k] = out;
            led += p.count;
        }
        // Parts on the same wires can only show the same: the one that comes first decides.
        for k in 1..c.glow.parts.len() {
            let p = &c.glow.parts[k];
            let (first, rest) = self.parts.split_at_mut(k);
            for (o, theirs) in c.glow.parts[..k].iter().zip(first.iter()).rev().filter(|(o, _)| shares(o, p)) {
                for (i, a) in rest[0].iter_mut().enumerate() {
                    if let Some(col) = (p.first + i).checked_sub(o.first).and_then(|j| theirs.get(j)) {
                        *a = *col;
                    }
                }
            }
        }
    }

    fn gauge(&mut self, c: &Config, p: &Part, shows: &str, fill: bool, inp: &Inputs, dt: f32, out: &mut [C]) {
        let now = reading_level(c, shows, inp);
        let Some(now) = now else {
            // No reading: a slow dim blue, never a color that means something.
            let v = C(0.35, 0.55, 1.0) * (0.12 + 0.08 * (self.t as f32 * 1.6).sin());
            out.iter_mut().for_each(|a| *a = v);
            return;
        };
        let level = self.level.entry(p.id.clone()).or_insert(now);
        *level += (now - *level) * follow(dt, 0.5);
        let col = ramp(&gauge_scale(c), *level);
        let n = out.len();
        // Either the whole part in the level's color, or filled up to the level.
        if !fill {
            out.iter_mut().for_each(|a| *a = col);
        } else {
            for (i, a) in out.iter_mut().enumerate() {
                let k = (*level * n as f32 - i as f32).clamp(0.0, 1.0);
                *a = col * (0.1 + 0.9 * k);
            }
        }
    }

    /// The colors as each output wants to hear them.
    pub fn wire(&self, c: &Config, gamma: f32) -> Wire {
        let mut chan: [Vec<C>; 5] = std::array::from_fn(|i| vec![BLACK; CHANNELS[i].1]);
        for (p, cols) in c.glow.parts.iter().zip(&self.parts) {
            if let Some(k) = CHANNELS.iter().position(|x| x.0 == p.channel) {
                for (i, col) in cols.iter().enumerate() {
                    if let Some(a) = chan[k].get_mut(p.first + i) {
                        *a = *col;
                    }
                }
            }
        }
        let look = |wire: &str| Look { brightness: 1.0, gamma, cal: [1.0; 3], limit: false, wire: output::wire(wire) };
        let lamps = |v: &[C], wire: &str| {
            let l = look(wire);
            v.iter().map(|c| output::lamp(*c, &l)).collect::<Vec<_>>()
        };
        let mut zones = [[0; 3]; fusion::ZONES];
        for (i, z) in zones.iter_mut().enumerate() {
            // The 12 V headers take red first, the lights on the board blue first.
            *z = output::lamp(chan[2][i], &look(if i == 1 || i == 4 { "RGB" } else { "BGR" }));
        }
        Wire { header: [lamps(&chan[0], &c.glow.order[0]), lamps(&chan[1], &c.glow.order[1])], zones, ram: [lamps(&chan[3], "RGB"), lamps(&chan[4], "RGB")] }
    }
}

// ------------------------------------------------------------------ the one shortcut

/// On: side monitors, Screen Sync on the strip and on the PC, and the screen's colors on
/// the cooler, together. Again: everything back exactly as it was.
///
/// The screen is a sync preset itself: while another one runs, it takes over as a
/// preset does, and the other one is put back on afterwards.
pub fn toggle_ambience(sh: &Shared) {
    let (called, dismissed) = (sh.side_called.load(Relaxed), sh.side_dismissed.load(Relaxed));
    let (before, running) = {
        let c = sh.cfg.lock().unwrap();
        (c.glow.before.clone(), crate::presets::active(&c).map(|p| p.id))
    };
    let Some(b) = before else {
        sh.change(|c| c.glow.before = Some(Before { mode: c.mode.clone(), on: c.on, glow_on: c.glow.on, side_called: called, side_dismissed: dismissed, cooler_on: c.frost.on, cooler_item: c.frost.item.clone(), side_style: if running.is_some() { String::new() } else { c.side.style.clone() }, preset: running.unwrap_or("").into() }));
        if running.is_some() {
            crate::presets::apply(sh, "screen");
        } else {
            sh.change(|c| {
                c.mode = "sync".into();
                c.on = true;
                c.glow.on = true;
                c.frost.on = true;
                c.frost.item = crate::frost::SCREEN_ITEM.into();

                // A personal preset may have left them following the strip.
                c.side.style = crate::presets::screen_style(c);
            });
        }
        let along = crate::presets::screen_side(&sh.cfg.lock().unwrap());
        crate::presets::side(sh, along);
        return;
    };
    if !b.preset.is_empty() {
        crate::presets::apply(sh, &b.preset);
    }
    sh.change(|c| {
        c.glow.before = None;
        if b.preset.is_empty() {
            c.mode = b.mode;
            c.on = b.on;
        }
        if !b.side_style.is_empty() {
            c.side.style = b.side_style;
        }
        c.glow.on = b.glow_on;
        // Empty: noted by an older version, which left the cooler alone.
        if !b.cooler_item.is_empty() {
            c.frost.on = b.cooler_on;
            c.frost.item = b.cooler_item;
        }

    });
    sh.side_called.store(b.side_called, Relaxed);
    sh.side_dismissed.store(b.side_dismissed, Relaxed);
}

// ------------------------------------------------------------------ to the hardware

enum Job {
    /// leave the hardware alone
    Nothing,
    Show(Wire),
}

#[derive(Default, Clone)]
pub struct State {
    /// name of the lighting controller, if it answers
    pub board: Option<String>,
}

struct Slot {
    job: Job,
    seq: u64,
    stop: bool,
    reopen: bool,
}

/// Owns the mainboard's lighting controller and sends it what changed.
#[derive(Clone)]
pub struct Output {
    slot: Arc<(Mutex<Slot>, Condvar)>,
    pub state: Arc<Mutex<State>>,
    done: Arc<(Mutex<bool>, Condvar)>,
}

/// Time between two updates. A header takes the controller about 14 ms.
const FRAME: Duration = Duration::from_millis(32);

impl Output {
    /// Takes everything and lights nothing.
    #[cfg(test)]
    pub fn none() -> Output {
        Output { slot: Arc::new((Mutex::new(Slot { job: Job::Nothing, seq: 0, stop: false, reopen: false }), Condvar::new())), state: Default::default(), done: Default::default() }
    }

    pub fn start() -> Output {
        let o = Output { slot: Arc::new((Mutex::new(Slot { job: Job::Nothing, seq: 0, stop: false, reopen: false }), Condvar::new())), state: Default::default(), done: Default::default() };
        let me = o.clone();
        std::thread::Builder::new().name("glow".into()).spawn(move || me.run()).unwrap();
        o
    }

    /// The newest colors, or None to leave the hardware alone.
    pub fn put(&self, w: Option<Wire>) {
        let mut s = self.slot.0.lock().unwrap();
        s.job = w.map_or(Job::Nothing, Job::Show);
        s.seq += 1;
        self.slot.1.notify_one();
    }

    /// After sleep the controller may have gone back to its own effect.
    pub fn reopen(&self) {
        self.slot.0.lock().unwrap().reopen = true;
    }

    /// Lights out, then done.
    pub fn stop(&self) {
        {
            let mut s = self.slot.0.lock().unwrap();
            s.stop = true;
            self.slot.1.notify_one();
        }
        let g = self.done.0.lock().unwrap();
        let _ = self.done.1.wait_timeout_while(g, Duration::from_millis(900), |d| !*d);
    }

    fn run(&self) {
        let mut dev: Option<Fusion> = None;
        let mut sent: Option<Wire> = None;
        let (mut retry, mut at, mut full) = (Instant::now(), Instant::now(), Instant::now());
        let mut seen = 0u64;
        loop {
            {
                let g = self.slot.0.lock().unwrap();
                let _ = self.slot.1.wait_timeout_while(g, Duration::from_millis(500), |s| s.seq == seen && !s.stop).unwrap();
            }
            // An even pace looks smoother than "as fast as it goes".
            std::thread::sleep(FRAME.saturating_sub(at.elapsed()));
            let (wire, stop, reopen) = {
                let mut g = self.slot.0.lock().unwrap();
                seen = g.seq;
                let wire = match &g.job {
                    Job::Show(w) => Some(w.clone()),
                    Job::Nothing => None,
                };
                (wire, g.stop, std::mem::take(&mut g.reopen))
            };
            at = Instant::now();
            if stop {
                if let Some(d) = &dev {
                    let _ = send(d, &Wire { header: std::array::from_fn(|_| vec![[0; 3]; fusion::HEADER_LEDS]), ..Default::default() }, None);
                }
                *self.done.0.lock().unwrap() = true;
                self.done.1.notify_all();
                return;
            }
            if reopen || wire.is_none() {
                dev = None;
                sent = None;
            }
            let Some(wire) = wire else { continue };
            if dev.is_none() {
                if Instant::now() < retry {
                    continue;
                }
                retry = Instant::now() + Duration::from_secs(3);
                dev = Fusion::open().filter(|d| d.take_over().is_ok());
                self.state.lock().unwrap().board = dev.as_ref().map(|d| d.name.clone());
                sent = None;
            }
            let Some(d) = &dev else { continue };
            // Now and then everything is sent again, in case something got lost.
            if full.elapsed() > Duration::from_secs(3) {
                full = Instant::now();
                sent = None;
            }
            if send(d, &wire, sent.as_ref()).is_ok() {
                sent = Some(wire);
            } else {
                dev = None;
                self.state.lock().unwrap().board = None;
            }
        }
    }
}

/// Sends the parts of `w` that differ from what the controller already shows.
fn send(d: &Fusion, w: &Wire, old: Option<&Wire>) -> Result<(), ()> {
    for h in 0..fusion::HEADERS {
        for (k, part) in w.header[h].chunks(fusion::CHUNK).enumerate() {
            let first = k * fusion::CHUNK;
            let same = old.is_some_and(|o| o.header[h].get(first..first + part.len()) == Some(part));
            if !same {
                d.header(h, first, part)?;
            }
        }
    }
    let changed: Vec<usize> = (0..fusion::ZONES).filter(|&z| old.is_none_or(|o| o.zones[z] != w.zones[z])).collect();
    if !changed.is_empty() {
        for z in changed {
            d.zone(z, w.zones[z])?;
        }
        d.apply()?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::modes::Screen;

    #[test]
    fn load_and_heat_keeps_every_part_lit_in_its_own_color() {
        let mut c = Config::default();
        (c.mode, c.glow.together) = ("load".into(), true);
        c.glow.load.all.clear();
        let (lay, _) = crate::engine::layout(&c);
        let card = crate::modes::Card { busy: 0.0, temp: 30.0, mhz: 0.0, vram: None, gb: None, vram_temp: None };
        let inp = Inputs { temp: Some(90.0), gpu: Some(card), ..Default::default() };
        let mut g = Glow::default();
        g.tune(&c);
        assert!(g.needs(&c) & (modes::HEAT | modes::GPU) == modes::HEAT | modes::GPU);
        let strip = vec![BLACK; lay.n];
        for _ in 0..90 {
            g.step(&c, &lay, &strip, &inp, 1.0 / 60.0, true, None);
        }
        let of = |g: &Glow, id: &str| g.parts[c.glow.parts.iter().position(|p| p.id == id).unwrap()].clone();
        // A hot processor: the fans all red. A cool, idle card: all green. Nothing dark.
        assert!(of(&g, "fans").iter().all(|a| a.0 > 0.8 && a.1 < 0.3));
        assert!(of(&g, "gpu").iter().all(|a| a.1 > 0.7 && a.0 < 0.2));
        assert!(of(&g, "board").iter().all(|a| a.peak() > 0.5), "idle is not dark");
        // One reading for everything: the cooler and the card follow the fans.
        c.glow.load.all = "cpu_temp".into();
        g.tune(&c);
        for _ in 0..90 {
            g.step(&c, &lay, &strip, &inp, 1.0 / 60.0, true, None);
        }
        for id in ["cooler", "gpu", "board"] {
            assert!(of(&g, id).iter().all(|a| a.0 > 0.8 && a.1 < 0.3), "{id} is red like the fans");
        }
    }

    #[test]
    fn places_go_round_the_screen() {
        assert!(place(0.02, 0.9) < 0.1 && place(0.98, 0.9) > 0.9);
        assert!((place(0.5, 0.1) - 0.5).abs() < 0.001);
        assert!(place(0.2, 0.5) < place(0.5, 0.3) && place(0.5, 0.3) < place(0.8, 0.5));
    }

    #[test]
    fn parts_stay_in_the_picture_and_on_their_output() {
        let mut g = GlowCfg { parts: vec![Part { channel: "nowhere".into(), first: 900, count: 900, size: 9.0, x: 1.0, kind: "ufo".into(), ..Default::default() }], ..Default::default() };
        g.tidy();
        let p = &g.parts[0];
        assert!(p.channel == "header1" && p.first + p.count <= fusion::HEADER_LEDS && p.kind == "strip");
        for p in default_parts().iter().chain([p]) {
            assert_eq!(spots(p).len(), p.count);
            assert!(spots(p).iter().all(|s| (0.0..=1.0).contains(&s.0) && (0.0..=1.0).contains(&s.1)));
        }
    }

    #[test]
    fn a_part_reaches_its_leds() {
        let mut c = Config::default();
        c.glow.parts = vec![Part { id: "a".into(), channel: "header2".into(), first: 10, count: 5, shows: "mem".into(), ..Default::default() }];
        let mut g = Glow::default();
        g.tune(&c);
        let lay = Layout::new(15, 41, 15, 0, true, 2.39);
        for _ in 0..90 {
            g.step(&c, &lay, &[], &Inputs { mem: 1.0, ..Default::default() }, 1.0 / 60.0, true, None);
        }
        let w = g.wire(&c, 2.0);
        assert!(w.header[0].iter().all(|x| *x == [0; 3]));
        let lit: Vec<usize> = (0..60).filter(|&i| w.header[1][i] != [0; 3]).collect();
        assert_eq!(lit, (10..15).collect::<Vec<_>>());
    }

    #[test]
    fn parts_on_the_same_wires_show_the_same() {
        let mut c = Config::default();
        c.glow.parts = vec![
            Part { id: "a".into(), channel: "header2".into(), count: 10, shows: "mem".into(), ..Default::default() },
            Part { id: "b".into(), channel: "header2".into(), first: 4, count: 10, mode: "static".into(), colors: vec!["#00ff00".into()], ..Default::default() },
        ];
        let mut g = Glow::default();
        g.tune(&c);
        let lay = Layout::new(15, 41, 15, 0, true, 2.39);
        for _ in 0..90 {
            g.step(&c, &lay, &[], &Inputs { mem: 1.0, ..Default::default() }, 1.0 / 60.0, true, None);
        }
        assert_eq!(g.parts[0][4..], g.parts[1][..6]);
        // Blinking one of them blinks what hangs on the same wires, and only that.
        g.step(&c, &lay, &[], &Inputs::default(), 1.0 / 60.0, true, Some("b"));
        assert_eq!(g.parts[0][4..], g.parts[1][..6]);
    }

    #[test]
    fn shortcut_puts_everything_back() {
        let sh = Shared::default();
        sh.change(|c| {
            c.mode = "aurora".into();
            c.on = false;
            c.glow.on = false;
        });
        sh.side_dismissed.store(true, Relaxed);
        toggle_ambience(&sh);
        {
            let c = sh.cfg.lock().unwrap();
            assert!(c.mode == "sync" && c.on && c.glow.on && !follows_strip(&c));
            assert!(c.glow.parts.iter().all(|p| playing(&c, p) == AMBIENCE));
        }
        assert!(sh.side_called.load(Relaxed) && !sh.side_dismissed.load(Relaxed));
        toggle_ambience(&sh);
        let c = sh.cfg.lock().unwrap();
        assert!(c.mode == "aurora" && !c.on && !c.glow.on && c.glow.before.is_none());
        assert!(!sh.side_called.load(Relaxed) && sh.side_dismissed.load(Relaxed));
    }

    #[test]
    fn spin_turns_in_every_fan_and_runs_along_the_rest() {
        let mut c = Config::default();
        c.glow.on = true;
        c.glow.mode = "spin".into();
        c.glow.modes.insert("spin".into(), ModeCfg { colors: vec!["#ff0000".into()], ..Default::default() });
        c.glow.parts[0].ring = 10;
        let lay = Layout::new(c.left, c.top, c.right, c.bottom, c.reverse, 2.39);
        let mut g = Glow::default();
        g.tune(&c);
        // Follows the brightest LED of the first two fans and of a memory stick for a while.
        let top = |v: &[C]| (0..v.len()).max_by(|a, b| v[*a].0.total_cmp(&v[*b].0)).unwrap();
        let (mut fan, mut ram) = (vec![], vec![]);
        for _ in 0..240 {
            g.spin(&c, 0.016);
            g.step(&c, &lay, &[], &Inputs::default(), 0.016, true, None);
            let f = &g.parts[0];
            assert!(f.iter().all(|c| c.1 == 0.0 && c.2 == 0.0), "only the chosen color");
            assert_eq!(top(&f[..10]), top(&f[10..20]), "every fan turns alike");
            fan.push(top(&f[..10]));
            ram.push(top(&g.parts[4]));
        }
        let mut steps: Vec<_> = fan.windows(2).filter(|w| w[0] != w[1]).map(|w| (w[1] + 10 - w[0]) % 10).collect();
        assert!(steps.len() > 15, "it turns");
        steps.retain(|s| *s != 1);
        assert!(steps.is_empty(), "round in one direction, LED by LED: {steps:?}");
        // The stick: up to one end and back down to the other.
        assert!(ram.contains(&0) && ram.contains(&7));
        assert!(ram.windows(2).all(|w| w[0].abs_diff(w[1]) <= 1), "no jumps: {ram:?}");
        assert!(ram.windows(2).any(|w| w[1] > w[0]) && ram.windows(2).any(|w| w[1] < w[0]));
    }

    #[test]
    fn the_shortcut_takes_over_from_a_preset_and_gives_back() {
        let sh = Shared::default();
        crate::presets::apply(&sh, "lava");
        let now = || {
            let c = sh.cfg.lock().unwrap();
            (c.mode.clone(), c.frost.item.clone(), crate::presets::active(&c).map(|p| p.id))
        };
        let lava = now();
        assert_eq!(lava, ("lava".into(), "ivy:lava".into(), Some("lava")));
        toggle_ambience(&sh);
        assert_eq!(now(), ("sync".into(), crate::frost::SCREEN_ITEM.into(), Some("screen")));
        toggle_ambience(&sh);
        assert_eq!(now(), lava);
        assert!(!sh.side_called.load(Relaxed));
        // "Back to how it was" still leads to before the first preset.
        crate::presets::stop(&sh);
        assert_eq!(now().2, None);
        assert_eq!(sh.cfg.lock().unwrap().frost.item, Config::default().frost.item);

        // Without a preset the cooler follows the screen as well, and goes back.
        let item = sh.cfg.lock().unwrap().frost.item.clone();
        toggle_ambience(&sh);
        assert_eq!(sh.cfg.lock().unwrap().frost.item, crate::frost::SCREEN_ITEM);
        toggle_ambience(&sh);
        assert_eq!(sh.cfg.lock().unwrap().frost.item, item);
    }

    #[test]
    fn music_reaches_the_pc_in_the_colors_of_the_screen() {
        let screen = Screen { w: 80, h: 36, px: (0..80 * 36).map(|i| if i % 80 < 40 { C(1.0, 0.0, 0.0) } else { C(0.0, 0.0, 1.0) }).collect() };
        let inp = Inputs { main: modes::main_color(&screen), screen: std::sync::Arc::new(screen), ..Default::default() };
        let mut c = Config::default();
        (c.mode, c.glow.together) = ("eq".into(), true);
        c.modes.insert("eq".into(), ModeCfg { vals: HashMap::from([("screen".to_string(), 1.0)]), colors: vec![] });
        c.glow.parts = vec![
            Part { id: "l".into(), channel: "header1".into(), count: 6, x: 0.1, size: 0.1, ..Default::default() },
            Part { id: "r".into(), channel: "header2".into(), count: 6, x: 0.9, size: 0.1, ..Default::default() },
        ];
        let lay = Layout::new(15, 41, 15, 0, true, 2.39);
        let green = vec![C(0.0, 1.0, 0.0); lay.n];
        let mut g = Glow::default();
        g.tune(&c);
        // Loud on the left end of the strip, silent on the right one.
        g.beat = (0..lay.n).map(|i| if i < lay.n / 2 { 1.0 } else { 0.0 }).collect();
        let run = |g: &mut Glow, c: &Config| (0..200).for_each(|_| g.step(c, &lay, &green, &inp, 1.0 / 60.0, true, None));
        run(&mut g, &c);
        assert!(g.parts[0].iter().all(|a| a.0 > 0.7 && a.1 < 0.2 && a.2 < 0.4), "{:?}", g.parts[0][0]);
        assert!(g.parts[1].iter().all(|a| a.peak() < 0.05), "silent: {:?}", g.parts[1][0]);
        g.beat = vec![1.0; lay.n];
        run(&mut g, &c);
        assert!(g.parts[1].iter().all(|a| a.2 > 0.7 && a.1 < 0.2 && a.0 < 0.4), "{:?}", g.parts[1][0]);
        // Without the switch it is the strip's picture, as ever.
        c.modes.clear();
        g.tune(&c);
        run(&mut g, &c);
        assert!(g.parts.iter().flatten().all(|a| a.1 > 0.9 && a.0 < 0.1));
    }

    /// The user likes how bass and treble move, and only wants other colors: every light is as
    /// bright as before, with the strip's Equalizer as well as with IVY Glow's own.
    #[test]
    fn the_screen_changes_the_colors_of_music_not_its_movement() {
        let screen = Screen { w: 80, h: 36, px: vec![C(0.5, 0.1, 0.8); 80 * 36] };
        let mut inp = Inputs { main: modes::main_color(&screen), screen: std::sync::Arc::new(screen), ..Default::default() };
        let lay = Layout::new(15, 41, 15, 0, true, 2.39);
        for together in [true, false] {
            let run = |inp: &mut Inputs, on: f32| {
                let set = ModeCfg { vals: HashMap::from([("screen".to_string(), on), ("feel".to_string(), 1.0)]), colors: vec!["#800000".into()] };
                let mut c = Config::default();
                (c.mode, c.glow.mode, c.glow.together) = ("eq".into(), "eq".into(), together);
                c.modes.insert("eq".into(), set.clone());
                let mut strip = Player::new(def("eq").unwrap(), set.vals, &set.colors, 1);
                let mut g = Glow::default();
                g.tune(&c);
                assert_eq!(g.all.is_some(), !together);
                assert_eq!(on > 0.5 && !together, g.needs(&c) & modes::SCREEN != 0);
                let mut seen = vec![];
                for f in 0..240 {
                    // A tone that wanders from the bass to the treble, never loud enough to turn white.
                    inp.audio.bands = std::array::from_fn(|b| 0.75 * bump(b as f32 - f as f32 / 10.0, 5.0));
                    strip.step(&lay, inp, 1.0 / 60.0);
                    g.beat.clone_from(&strip.beat);
                    g.step(&c, &lay, &strip.out, inp, 1.0 / 60.0, true, None);
                    seen.push(g.parts.concat());
                }
                seen
            };
            let (red, mixed) = (run(&mut inp, 0.0), run(&mut inp, 1.0));
            let mut most = 0.0f32;
            for (a, b) in red.iter().zip(&mixed).skip(60).flat_map(|(a, b)| a.iter().zip(b)) {
                // The plain color is half as strong as a full one.
                assert!((a.0 / (128.0 / 255.0) - b.peak()).abs() < 0.02, "{a:?} {b:?}");
                assert!(b.peak() < 0.05 || b.2 > b.0 && b.0 > b.1 * 2.0, "the screen's violet: {b:?}");
                most = most.max(b.peak());
            }
            assert!(most > 0.5);
        }
    }

    /// The cooler's screen goes with the lights of the PC: the same colors, as bright as they are,
    /// with music in the screen's colors, in its own ones, and with the screen alone. And it is
    /// soft: no rays round its middle, which the first version had.
    #[test]
    fn the_cooler_shows_what_the_lights_show() {
        let (n, aspect) = (crate::frost::GRID, 2.39);
        let screen = Screen { w: 80, h: 36, px: (0..80 * 36).map(|i| if i % 80 < 40 { C(0.9, 0.1, 0.1) } else { C(0.07, 0.07, 0.07) }).collect() };
        let mut inp = Inputs { main: modes::main_color(&screen), screen: std::sync::Arc::new(screen), ..Default::default() };
        inp.audio.bands = [0.7; 24];
        let lay = Layout::new(15, 41, 15, 0, true, aspect);
        for (mode, on, together) in [("eq", 1.0, true), ("eq", 0.0, true), ("eq", 1.0, false), ("sync", 0.0, true)] {
            let set = ModeCfg { vals: HashMap::from([("screen".to_string(), on), ("feel".to_string(), 1.0)]), colors: vec!["#d6ff0a".into()] };
            let mut c = Config::default();
            (c.mode, c.glow.mode, c.glow.together, c.glow.ambience.look) = (mode.into(), mode.into(), together, "right".into());
            c.modes.insert("eq".into(), set.clone());
            let cells = [0, 5, 40, 66, 100, 132, 143];
            c.glow.parts = cells.iter().enumerate().map(|(i, k)| Part { id: format!("p{k}"), count: 1, first: i, x: ((k % n) as f32 + 0.5) / n as f32, y: ((k / n) as f32 + 0.5) / n as f32, ..Default::default() }).collect();
            assert_eq!(cooler_looks(&c), on > 0.5 || mode == "sync");
            let mut strip = Player::new(def(mode).unwrap(), set.vals, &set.colors, 1);
            let (mut g, mut soft) = (Glow::default(), side::Ambient::default());
            g.tune(&c);
            let mut run = |bands: [f32; 24], lit: bool| {
                inp.audio.bands = bands;
                let mut all = vec![];
                for _ in 0..240 {
                    strip.step(&lay, &inp, 1.0 / 60.0);
                    g.beat.clone_from(&strip.beat);
                    g.step(&c, &lay, &strip.out, &inp, 1.0 / 60.0, true, None);
                    soft.step(&inp.screen, aspect, || crate::frost::screen_places("right", c.side.spread / 100.0, aspect), c.side.vivid, c.side.smooth, 1.0 / 60.0);
                    all = g.on_cooler(&c, &lay, 1.0 / 60.0, lit, &strip.out, &soft.soft, inp.main);
                }
                (all, g.parts.concat())
            };
            // Everything equally loud: the same as an LED at every place.
            let (all, leds) = run([0.7; 24], true);
            assert_eq!(all.len(), n * n);
            // With the PC's lights switched off, it goes by the strip.
            if together {
                let (off, _) = run([0.7; 24], false);
                assert!(off.iter().zip(&all).all(|(a, b)| (a.0 - b.0).abs().max((a.1 - b.1).abs()).max((a.2 - b.2).abs()) < 0.01));
            }
            for (k, b) in cells.iter().zip(&leds) {
                let a = all[*k].clamp();
                assert!((a.0 - b.0).abs().max((a.1 - b.1).abs()).max((a.2 - b.2).abs()) < 0.02, "{mode} {on} {together}, place {k}: {a:?} {b:?}");
            }
            if mode != "eq" {
                continue;
            }
            // Bass only is light from below, treble only light from above.
            let (bass, _) = run(std::array::from_fn(|b| if b < 9 { 1.0 } else { 0.0 }), true);
            let (treble, _) = run(std::array::from_fn(|b| if b > 14 { 1.0 } else { 0.0 }), true);
            let (top, low) = (n / 2, n * (n - 1) + n / 2);
            assert!(bass[low].peak() > 0.5 && bass[top].peak() < 0.2, "{:?} {:?}", bass[low], bass[top]);
            assert!(treble[top].peak() > 0.5 && treble[low].peak() < 0.2, "{:?} {:?}", treble[top], treble[low]);
            // A single tone: places side by side are about as bright, also round the middle.
            for band in [2, 8, 14, 20] {
                let (one, _) = run(std::array::from_fn(|b| if b == band { 1.0 } else { 0.0 }), true);
                for k in (0..n * n).filter(|k| k % n < n - 1 && k / n < n - 1) {
                    for o in [k + 1, k + n] {
                        assert!((one[k].peak() - one[o].peak()).abs() < 0.12, "tone {band}, places {k} and {o}: {:?} {:?}", one[k], one[o]);
                    }
                }
            }
        }
    }

    /// Smoothing is for "Color, like the PC". Disco, which the user finds perfect, gets the same
    /// colors at the same pace whatever the slider says.
    #[test]
    fn smoothing_leaves_disco_alone() {
        let lay = Layout::new(15, 41, 15, 0, true, 2.39);
        let run = |item: &str, calm: f32| {
            let mut c = Config::default();
            (c.mode, c.glow.together, c.frost.item, c.frost.calm) = ("eq".into(), true, item.into(), calm);
            c.modes.insert("eq".into(), ModeCfg { vals: HashMap::from([("screen".to_string(), 1.0)]), colors: vec![] });
            let mut g = Glow::default();
            g.tune(&c);
            g.beat = vec![1.0; lay.n];
            let strip = vec![BLACK; lay.n];
            let mut out = vec![];
            for f in 0..30 {
                let col = if f < 10 { C(1.0, 0.1, 0.1) } else { C(0.1, 0.1, 1.0) };
                out = g.on_cooler(&c, &lay, 1.0 / 60.0, true, &strip, &[col; 144], col);
            }
            (g.cooler.clone(), out)
        };
        assert_eq!(run(crate::frost::DISCO_ITEM, 0.0), run(crate::frost::DISCO_ITEM, 100.0));
        assert_ne!(run(crate::frost::GLOW_ITEM, 0.0), run(crate::frost::GLOW_ITEM, 100.0));
    }

    /// The cooler with loud techno in the wilder styles: it goes along clearly, but never jumps.
    /// It jumped by half its brightness from one picture to the next before. More smoothing
    /// means smaller steps, up to a screen that hardly moves.
    #[test]
    fn the_cooler_swells_and_never_jumps() {
        use crate::audio::{tests::techno, Analyser};
        let lay = Layout::new(15, 41, 15, 0, true, 2.39);
        let col = C(0.3, 0.1, 1.0);
        let mut last = 1.0;
        for (feel, calm, most, least) in [(2.0, 20.0, 0.09, 0.2), (3.0, 20.0, 0.09, 0.3), (4.0, 20.0, 0.10, 0.33), (4.0, 50.0, 0.045, 0.12), (4.0, 75.0, 0.025, 0.04), (4.0, 100.0, 0.015, 0.0)] {
            let mut c = Config::default();
            c.frost.calm = calm;
            (c.mode, c.glow.together) = ("eq".into(), true);
            let set = ModeCfg { vals: HashMap::from([("screen".to_string(), 1.0), ("feel".to_string(), feel)]), colors: vec![] };
            c.modes.insert("eq".into(), set.clone());
            let (mut an, mut strip, mut g, mut i) = (Analyser::new(48000.0), Player::new(def("eq").unwrap(), set.vals, &[], 1), Glow::default(), 0usize);
            g.tune(&c);
            let mut all = vec![];
            for f in 0..900 {
                for _ in 0..800 {
                    let v = techno(i as f32 / 48000.0);
                    an.push(v, v);
                    i += 1;
                }
                an.analyse(1.0 / 60.0);
                let inp = Inputs { audio: an.out.clone(), main: col, ..Default::default() };
                strip.step(&lay, &inp, 1.0 / 60.0);
                g.beat.clone_from(&strip.beat);
                let now = g.on_cooler(&c, &lay, 1.0 / 60.0, true, &strip.out, &[col; 144], col);
                if f > 400 {
                    all.push(now.iter().map(|c| c.peak()).sum::<f32>() / now.len() as f32);
                }
            }
            let jump = all.windows(2).map(|w| (w[0] - w[1]).abs()).fold(0.0, f32::max);
            all.sort_by(f32::total_cmp);
            let swing = all[all.len() * 9 / 10] - all[all.len() / 10];
            assert!(jump < most && swing > least, "style {feel}, smoothing {calm}: jump {jump}, swing {swing}");
            if feel == 4.0 {
                assert!(jump < last);
                last = jump;
            }
        }
    }

    #[test]
    fn a_change_of_settings_keeps_running_players() {
        let mut c = Config::default();
        c.mode = "rainbow".into();
        c.glow.parts[0].mode = "fire".into();
        let mut g = Glow::default();
        g.tune(&c);
        assert!(g.all.is_some() && g.own.len() == 1);
        c.glow.together = true;
        g.tune(&c);
        assert!(g.all.is_none() && g.own.len() == 1);
    }

    #[test]
    fn the_screen_reaches_the_pc_as_ambience_not_as_the_strip() {
        // Red on the left half of the screen, blue on the right; the strip itself shows green.
        let screen = Screen { w: 80, h: 36, px: (0..80 * 36).map(|i| if i % 80 < 40 { C(1.0, 0.0, 0.0) } else { C(0.0, 0.0, 1.0) }).collect() };
        let inp = Inputs { screen: std::sync::Arc::new(screen), ..Default::default() };
        let mut c = Config::default();
        c.mode = "sync".into();
        c.glow.together = true;
        c.glow.parts = vec![
            Part { id: "l".into(), channel: "header1".into(), count: 6, x: 0.1, size: 0.1, ..Default::default() },
            Part { id: "r".into(), channel: "header2".into(), count: 6, x: 0.9, size: 0.1, ..Default::default() },
        ];
        let mut g = Glow::default();
        g.tune(&c);
        assert!(g.needs(&c) & modes::SCREEN != 0);
        let lay = Layout::new(15, 41, 15, 0, true, 2.39);
        let green = vec![C(0.0, 1.0, 0.0); lay.pts.len()];
        for _ in 0..200 {
            g.step(&c, &lay, &green, &inp, 1.0 / 60.0, true, None);
        }
        assert!(g.parts[0].iter().all(|a| a.0 > 0.6 && a.1 < 0.2 && a.2 < 0.4), "left is red");
        assert!(g.parts[1].iter().all(|a| a.2 > 0.6 && a.1 < 0.2 && a.0 < 0.4), "right is blue");
        // One color for the whole screen: both parts the same.
        c.glow.ambience.look = "one".into();
        g.tune(&c);
        for _ in 0..200 {
            g.step(&c, &lay, &green, &inp, 1.0 / 60.0, true, None);
        }
        assert!((g.parts[0][0].0 - g.parts[1][0].0).abs() < 0.01 && g.parts[0][0].1 < 0.2);
    }
}
