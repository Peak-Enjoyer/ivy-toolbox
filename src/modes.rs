//! The list of light modes and what each one does.
use crate::color::*;
use crate::layout::{Layout, Side};
use std::collections::HashMap;

pub const SCREEN: u8 = 1;
pub const AUDIO: u8 = 2;
pub const MOUSE: u8 = 4;
pub const LOAD: u8 = 8;
pub const HEAT: u8 = 16;
pub const GPU: u8 = 32;
/// Light from the music, colors from the screen: its main color is needed, too.
pub const MIX: u8 = 64;

pub struct P {
    pub key: &'static str,
    pub label: &'static str,
    pub kind: Kind,
    pub def: f32,
}
#[derive(Clone, Copy, PartialEq)]
pub enum Kind {
    /// 0..100
    Slider,
    Toggle,
    /// whole number between the two
    Range(u16, u16),
    /// one of these, saved as its number
    Choice(&'static [&'static str]),
}

pub struct ModeDef {
    pub id: &'static str,
    pub name: &'static str,
    pub group: &'static str,
    pub about: &'static str,
    pub needs: u8,
    pub params: &'static [P],
    /// default palette; empty means the mode picks its own colours
    pub colors: &'static [&'static str],
}

const fn s(key: &'static str, label: &'static str, def: f32) -> P {
    P { key, label, kind: Kind::Slider, def }
}
const fn t(key: &'static str, label: &'static str, on: bool) -> P {
    P { key, label, kind: Kind::Toggle, def: if on { 1.0 } else { 0.0 } }
}
const fn r(key: &'static str, label: &'static str, lo: u16, hi: u16, def: f32) -> P {
    P { key, label, kind: Kind::Range(lo, hi), def }
}

const fn c(key: &'static str, label: &'static str, list: &'static [&'static str], def: f32) -> P {
    P { key, label, kind: Kind::Choice(list), def }
}

/// What one side of the PC mode can show.
pub const GAUGES: &[&str] = &["CPU usage", "CPU temperature", "CPU usage, colored by heat", "GPU usage", "GPU temperature", "GPU usage, colored by heat", "Memory in use", "VRAM in use", "VRAM temperature"];

/// Styles of the Equalizer, from calm to wild.
pub const FEELS: &[&str] = &["Smooth", "Classic", "Dynamic", "Big bass", "Techno"];

/// What a style means. All shares are 0..1, times in seconds.
pub struct Feel {
    /// how much a sound has to stand out of its own last seconds, instead of just being loud
    contrast: f32,
    /// how much of a hit of the bass reaches every light, wherever it is
    hit: f32,
    /// the higher, the more only real kicks count and not the bass rolling between them
    power: f32,
    /// how much everything else steps back between the hits
    duck: f32,
    /// how fast sounds and hits come up and die away
    rise: f32,
    fall: f32,
    tail: f32,
    /// share of the setting against flicker
    pub calm: f32,
}

/// The style set for the Equalizer. Number 1 is how it was before there were styles.
pub fn feel(vals: &HashMap<String, f32>) -> Feel {
    let f = |contrast, hit, power, duck, rise, fall, tail, calm| Feel { contrast, hit, power, duck, rise, fall, tail, calm };
    match vals.get("feel").copied().unwrap_or(2.0) as usize {
        0 => f(0.35, 0.3, 1.3, 0.0, 0.05, 0.40, 0.45, 1.5),
        1 => f(0.0, 0.0, 1.0, 0.0, 0.01, 0.11, 0.1, 1.0),
        3 => f(0.9, 1.0, 2.4, 0.72, 0.008, 0.08, 0.16, 0.15),
        4 => f(1.0, 1.0, 3.0, 0.95, 0.006, 0.07, 0.13, 0.0),
        _ => f(0.8, 0.85, 2.0, 0.5, 0.008, 0.10, 0.18, 0.3),
    }
}

/// How wild the style is, 0..1.
pub fn wild(vals: &HashMap<String, f32>) -> f32 {
    [0.1, 0.5, 0.6, 0.85, 1.0][(vals.get("feel").copied().unwrap_or(2.0) as usize).min(4)]
}

/// The side monitors may not blur the hits of these away.
pub fn quick(id: &str, m: &crate::config::ModeCfg) -> bool {
    id == "eq" && m.vals.get("feel").copied().unwrap_or(2.0) >= 2.0
}

macro_rules! modes {
    ($( $id:literal, $name:literal, $group:literal, $needs:expr, $about:literal, [$($p:expr),*], [$($c:literal),*]; )*) => {
        &[ $( ModeDef { id: $id, name: $name, group: $group, about: $about, needs: $needs, params: &[$($p),*], colors: &[$($c),*] } ),* ]
    };
}

pub static MODES: &[ModeDef] = modes![
    // ---- Screen
    "sync", "Screen Sync", "Screen", SCREEN, "Every lamp copies the bit of screen in front of it.",
        [s("smooth", "Smoothness", 25.0), s("vivid", "Vividness", 35.0), s("depth", "How far in it looks", 25.0), t("bars", "Ignore black bars", true)], [];
    "cinema", "Cinema", "Screen", SCREEN, "Slow and soft for films, with a faint glow in dark scenes.",
        [s("smooth", "Smoothness", 60.0), s("vivid", "Vividness", 20.0), s("bias", "Glow in dark scenes", 25.0), t("bars", "Ignore black bars", true)], ["#ffb070"];
    "mood", "Color Mood", "Screen", SCREEN, "Finds the strongest colors on screen and lets them drift around.",
        [s("speed", "Drift speed", 35.0), s("smooth", "Smoothness", 55.0), s("vivid", "Vividness", 50.0)], [];
    "impact", "Impact", "Screen", SCREEN, "Screen Sync, but explosions and flashes burst along the strip.",
        [s("sense", "Sensitivity", 55.0), s("punch", "Burst strength", 70.0), s("vivid", "Vividness", 40.0), t("bars", "Ignore black bars", true)], [];
    "beatscreen", "Screen + Bass", "Screen", SCREEN | AUDIO, "Screen colors that jump with the bass of whatever is playing.",
        [s("punch", "Bass strength", 65.0), s("vivid", "Vividness", 45.0), s("smooth", "Smoothness", 25.0)], [];
    // ---- Music
    "eq", "Equalizer", "Music", AUDIO, "Bass at the bottom, treble at the top, both sides alike.",
        [t("screen", "Colors of your screen", false), c("feel", "How it moves", FEELS, 2.0), s("sense", "Sensitivity", 50.0), s("base", "Background glow", 10.0), t("flip", "Bass at the top", false)], ["#ff1744", "#ff6d00", "#ffd600", "#00e676", "#00b0ff", "#7c4dff"];
    "vu", "Sound Towers", "Music", AUDIO, "Left and right volume climb the sides and meet at the top.",
        [s("sense", "Sensitivity", 50.0), s("fall", "Fall speed", 50.0), t("dot", "Peak dot", true)], ["#00e676", "#c6ff00", "#ffc400", "#ff1744"];
    "shock", "Shockwave", "Music", AUDIO, "Each kick drum sends a ring out from the top centre.",
        [s("speed", "Wave speed", 50.0), s("size", "Wave width", 45.0), s("base", "Bass glow", 35.0)], ["#7c4dff", "#ff2bd6", "#00e5ff"];
    "river", "Sound River", "Music", AUDIO, "The sound starts in the middle and flows out to both ends.",
        [s("speed", "Flow speed", 50.0), s("sense", "Sensitivity", 50.0), s("vary", "Color change", 40.0)], ["#ff0055", "#ff7a00", "#00d4ff", "#8a2be2"];
    "notes", "Melody", "Music", AUDIO, "Every note has its own color and its own place on the strip.",
        [s("sense", "Sensitivity", 50.0), s("smooth", "Hold", 45.0)], [];
    "dance", "Dance Floor", "Music", AUDIO, "Blocks of color that change places on every beat.",
        [r("blocks", "Blocks", 3, 24, 11.0), s("fall", "Fade between beats", 45.0)], ["#ff0066", "#00e5ff", "#ffe600", "#7dff00", "#9d4dff"];
    "bassfire", "Bass Fire", "Music", AUDIO, "Flames on both sides that leap with the bass.",
        [s("sense", "Sensitivity", 55.0), s("speed", "Flicker speed", 55.0)], ["#5a0000", "#ff2a00", "#ff7000", "#ffa812"];
    // ---- Scenes
    "ivy", "Ivy & Butterflies", "Scenes", 0, "Vines grow up both sides while butterflies flutter between the leaves.",
        [s("speed", "Speed", 45.0), r("count", "Butterflies", 0, 8, 3.0)], ["#06401c", "#12913a", "#8fe04a", "#bff4ff"];
    "aurora", "Aurora", "Scenes", 0, "Northern lights, slow curtains of green and violet.",
        [s("speed", "Speed", 45.0), s("contrast", "Contrast", 55.0)], ["#00ff87", "#00d9c0", "#3a7bff", "#a020f0"];
    "fire", "Fireplace", "Scenes", 0, "Flames climb both sides, embers glow along the top.",
        [s("speed", "Speed", 50.0), s("height", "Flame height", 55.0)], ["#5a0000", "#ff2a00", "#ff7000", "#ffa812"];
    "ocean", "Ocean", "Scenes", 0, "Rolling waves with bright foam.",
        [s("speed", "Speed", 40.0), s("foam", "Foam", 45.0)], ["#001a66", "#0060c8", "#00c8d8"];
    "storm", "Thunderstorm", "Scenes", 0, "Dark, drifting clouds and sudden lightning.",
        [s("rate", "How often it strikes", 45.0), s("speed", "Cloud speed", 40.0)], ["#0a1030", "#26305e", "#4a3a78"];
    "rain", "Rain", "Scenes", 0, "Drops run down both sides and splash at the bottom.",
        [s("rate", "Amount", 50.0), s("speed", "Speed", 50.0)], ["#2f7bff", "#46d0ff", "#9fe8ff"];
    "snow", "Snowfall", "Scenes", 0, "Flakes drift down, settle and slowly melt away.",
        [s("rate", "Amount", 45.0), s("speed", "Speed", 40.0)], ["#dfefff", "#a8ccff"];
    "stars", "Night Sky", "Scenes", 0, "Twinkling stars and now and then a shooting one.",
        [s("density", "Stars", 45.0), s("speed", "Twinkle speed", 40.0), s("shoot", "Shooting stars", 40.0)], ["#050a2a", "#ffffff", "#9fc4ff", "#ffd9a0"];
    "galaxy", "Galaxy", "Scenes", 0, "Deep clouds of color drifting through space.",
        [s("speed", "Speed", 40.0), s("sparkle", "Sparkle", 40.0)], ["#1a0050", "#7a00c8", "#ff2f92", "#0077ff"];
    "lava", "Lava Lamp", "Scenes", 0, "Slow blobs rise, sink and melt together.",
        [s("speed", "Speed", 40.0), s("size", "Blob size", 50.0)], ["#2a0040", "#ff3c00", "#ffb000"];
    "sky", "Day in a Minute", "Scenes", 0, "Sunrise, noon, sunset and moonlight, over and over.",
        [s("speed", "Speed", 45.0), t("sun", "Show the sun and moon", true)], [];
    "candle", "Candlelight", "Scenes", 0, "Two warm candles, one on each side.",
        [s("flicker", "Flicker", 45.0), s("spread", "Glow size", 55.0)], ["#ff8a2a"];
    "fireflies", "Fireflies", "Scenes", 0, "A few soft lights that wander and fade.",
        [r("count", "Fireflies", 2, 24, 9.0), s("speed", "Speed", 40.0)], ["#c8ff3a", "#7dff6a", "#ffe45a"];
    // ---- Motion
    "rainbow", "Rainbow", "Motion", 0, "The classic, as wide or as tight as you like.",
        [s("speed", "Speed", 45.0), s("spread", "Colors at once", 45.0), t("mirror", "Mirror from the centre", false), t("back", "Other direction", false)], [];
    "comet", "Comets", "Motion", 0, "Bright heads with long glowing tails.",
        [s("speed", "Speed", 50.0), r("count", "Comets", 1, 8, 3.0), s("tail", "Tail length", 50.0), t("back", "Other direction", false)], ["#00e5ff", "#ff2bd6", "#ffb300"];
    "spin", "Spin", "Motion", 0, "One light turning round and round. Inside the PC it circles in every fan and runs along everything else.",
        [s("speed", "Speed", 50.0), s("tail", "Tail length", 60.0), s("base", "Glow behind it", 0.0)], ["#0050ff"];
    "scanner", "Scanner", "Motion", 0, "One eye that sweeps from end to end.",
        [s("speed", "Speed", 50.0), s("tail", "Tail length", 45.0), s("size", "Eye size", 35.0)], ["#ff0010"];
    "fireworks", "Fireworks", "Motion", 0, "Rockets climb the sides and burst over the top.",
        [s("rate", "How many", 50.0), s("size", "Burst size", 50.0)], ["#ff3355", "#ffd500", "#33ddff", "#b05cff", "#5cff7a"];
    "bounce", "Bouncing Balls", "Motion", 0, "Balls thrown up both sides, with real gravity.",
        [r("count", "Balls", 1, 10, 6.0), s("speed", "Gravity", 45.0)], ["#ff3b30", "#34c759", "#0a84ff", "#ffd60a", "#ff2bd6", "#00e5ff"];
    "police", "Pursuit", "Motion", 0, "Police lights: red on one side, blue on the other.",
        [s("speed", "Speed", 45.0), t("white", "White flashes", true), t("sweep", "Sweeping instead of flashing", false)], ["#ff0018", "#0030ff"];
    "neon", "Neon Glitch", "Motion", 0, "Two neon signs with a bad connection.",
        [s("rate", "Glitches", 45.0), s("speed", "Drift", 35.0)], ["#ff2bd6", "#00e5ff"];
    "duel", "Tug of War", "Motion", 0, "Two colors push each other back and forth.",
        [s("speed", "Speed", 50.0), s("sparks", "Sparks", 55.0)], ["#ff2a00", "#0066ff"];
    "snake", "Snake", "Motion", 0, "Plays itself: eats, grows and starts over.",
        [s("speed", "Speed", 50.0)], ["#4cff4c", "#ff2d55"];
    "confetti", "Confetti", "Motion", 0, "Little pops of color everywhere.",
        [s("rate", "Amount", 50.0), s("fade", "Fade time", 45.0)], ["#ff3355", "#ffd500", "#33ddff", "#b05cff", "#5cff7a"];
    "plasma", "Plasma", "Motion", 0, "Liquid colors folding into each other.",
        [s("speed", "Speed", 45.0), s("scale", "Pattern size", 50.0)], ["#ff0066", "#6a00ff", "#00c8ff", "#00ff9d"];
    "breathe", "Breathing", "Motion", 0, "The whole strip breathes from color to color.",
        [s("speed", "Speed", 40.0), s("wave", "Ripple", 25.0)], ["#ff5fa2", "#6a7bff", "#2fe0c0"];
    "heart", "Heartbeat", "Motion", 0, "Two beats and a pause, spreading from the centre.",
        [r("bpm", "Beats per minute", 40, 160, 64.0), s("base", "Glow between beats", 20.0)], ["#ff0033"];
    // ---- Useful
    "mouse", "Follow the Mouse", "Useful", MOUSE, "Glows nearest your pointer. Clicks send out ripples.",
        [s("size", "Glow size", 45.0), s("base", "Background glow", 15.0), t("ripple", "Click ripples", true)], ["#00d4ff", "#ff3df0", "#ffb300"];
    "timer", "Focus Timer", "Useful", 0, "Runs down as time passes, then pulses when it is up.",
        [r("minutes", "Minutes", 1, 120, 25.0)], ["#ff2a2a", "#ffb000", "#22e07a"];
    "day", "Daylight", "Useful", 0, "White that follows the clock: crisp at noon, warm at night.",
        [s("night", "Night brightness", 45.0), s("warm", "Night warmth", 60.0)], [];
    "load", "PC Load & Heat", "Useful", LOAD, "A gauge on each side for your processor or graphics card. You choose what they show.",
        [c("left", "Left side", GAUGES, 0.0), c("right", "Right side", GAUGES, 3.0), t("heat", "Green to red instead", false), t("fill", "Fill up like a gauge", true),
         r("cgreen", "CPU counts as cool at", 20, 95, 45.0), r("cred", "CPU counts as hot at", 25, 100, 75.0), r("ggreen", "GPU counts as cool at", 20, 95, 50.0), r("gred", "GPU counts as hot at", 25, 110, 80.0),
         r("mgreen", "VRAM counts as cool at", 20, 100, 60.0), r("mred", "VRAM counts as hot at", 30, 115, 90.0),
         s("base", "Background glow", 10.0)], ["#2f6bff", "#ff7a1f", "#00e0a0", "#ffc400", "#ff1f3d"];
    "temp", "CPU Temperature", "Useful", HEAT, "Cool is green, hot is red. You choose where each one starts.",
        [r("green", "Green up to", 20, 95, 40.0), r("red", "Red from", 25, 100, 60.0), t("fill", "Fill up like a thermometer", false)], ["#00e05a", "#ffc800", "#ff1a1a"];
    // ---- My colors
    "solid", "One Color", "My Colors", 0, "One steady color.",
        [s("wave", "Soft shimmer", 0.0)], ["#ff7a2f"];
    "drift", "Two-Color Drift", "My Colors", 0, "Two colors slowly glide from side to side and melt into each other.",
        [s("speed", "Speed", 30.0), s("blend", "Softness of the blend", 100.0), t("back", "Other direction", false)], ["#ff2f8e", "#2f6bff"];
    "gradient", "Gradient", "My Colors", 0, "Your own colors blended across the strip.",
        [s("flow", "Movement", 0.0), t("mirror", "Mirror from the centre", false)], ["#ff2bd6", "#7a3cff", "#00c8ff"];
    "paint", "Paint", "My Colors", 0, "Drag over the strip in the picture above to paint each lamp.",
        [s("wave", "Soft shimmer", 0.0)], [];
    // ---- Built into the controller
    "chip", "Built-in Animations", "Original", 0, "The seven animations stored in the light itself.",
        [r("which", "Animation", 1, 7, 1.0), s("speed", "Speed", 50.0)], [];
    "chipmic", "Built-in Sound", "Original", 0, "The seven sound animations that use the light's own microphone.",
        [r("which", "Animation", 1, 7, 1.0), s("sense", "Sensitivity", 50.0)], [];
];

/// Every mode with its settings, for the window.
pub fn about() -> Vec<serde_json::Value> {
    use serde_json::json;
    let param = |p: &P| {
        let (kind, lo, hi) = match p.kind {
            Kind::Slider => ("slider", 0, 100),
            Kind::Toggle => ("toggle", 0, 1),
            Kind::Range(a, b) => ("range", a, b),
            Kind::Choice(l) => ("choice", 0, l.len() as u16 - 1),
        };
        let list = if let Kind::Choice(l) = p.kind { l } else { &[] };
        json!({ "list": list, "key": p.key, "label": p.label, "kind": kind, "min": lo, "max": hi, "def": p.def })
    };
    MODES.iter().map(|m| json!({ "id": m.id, "name": m.name, "group": m.group, "about": m.about, "needs": m.needs, "params": m.params.iter().map(param).collect::<Vec<_>>(), "colors": m.colors })).collect()
}

pub fn def(id: &str) -> Option<&'static ModeDef> {
    MODES.iter().find(|m| m.id == id)
}

/// Colors of the gauges: left side, right side, and the ones from cool to hot.
/// Two colors alone are the two sides; three or four are an older cool-to-hot list.
pub fn gauge_colors(p: &[C]) -> (C, C, Vec<C>) {
    let own: Vec<C> = def("load").map(|d| d.colors.iter().filter_map(|c| from_hex(c)).collect()).unwrap_or_default();
    match p.len() {
        0 => (own[0], own[1], own[2..].to_vec()),
        1 | 2 => (p[0], p.get(1).copied().unwrap_or(own[1]), own[2..].to_vec()),
        3 | 4 => (own[0], own[1], p.to_vec()),
        _ => (p[0], p[1], p[2..].to_vec()),
    }
}

/// What a mode has to know with these settings. The gauges only need what they show.
pub fn needs(d: &ModeDef, vals: &HashMap<String, f32>) -> u8 {
    let mut n = d.needs;
    if d.id == "load" {
        for p in d.params.iter().filter(|p| p.key == "left" || p.key == "right") {
            n |= match vals.get(p.key).copied().unwrap_or(p.def) as usize {
                1 | 2 => HEAT,
                3..=5 | 7 | 8 => GPU,
                _ => 0,
            };
        }
    }
    if d.id == "eq" && vals.get("screen").is_some_and(|v| *v > 0.5) {
        n |= SCREEN | MIX;
    }
    n
}

/// With these settings the effect takes its light from the music and its colors from the screen.
pub fn mixes(id: &str, m: &crate::config::ModeCfg) -> bool {
    def(id).is_some_and(|d| needs(d, &m.vals) & MIX != 0)
}

/// Modes that the controller plays by itself.
pub fn on_chip(id: &str) -> bool {
    id == "chip" || id == "chipmic"
}

// ------------------------------------------------------------------ inputs

/// The graphics card right now.
#[derive(Clone, Copy, Debug, serde::Serialize)]
pub struct Card {
    /// share in use, 0..1
    pub busy: f32,
    pub temp: f32,
    /// of the video memory, if the card tells
    pub vram_temp: Option<f32>,
    /// clock in megahertz, 0 if unknown
    pub mhz: f32,
    /// memory in use, as a share and in gigabytes, if known
    pub vram: Option<f32>,
    pub gb: Option<f32>,
}

#[derive(Clone)]
pub struct Audio {
    pub left: f32,
    pub right: f32,
    pub level: f32,
    pub bass: f32,
    pub bands: [f32; 24],
    pub chroma: [f32; 12],
    /// 0 = dark sound, 1 = bright sound
    pub bright: f32,
    pub beat_id: u32,
    pub beat: f32,
    /// how hard the bass hits right now, measured against its own last seconds
    pub punch: f32,
}
impl Default for Audio {
    fn default() -> Self {
        Audio { left: 0.0, right: 0.0, level: 0.0, bass: 0.0, bands: [0.0; 24], chroma: [0.0; 12], bright: 0.4, beat_id: 0, beat: 0.0, punch: 0.0 }
    }
}

/// A small copy of the screen.
#[derive(Clone, Default)]
pub struct Screen {
    pub w: usize,
    pub h: usize,
    pub px: Vec<C>,
}
impl Screen {
    pub fn at(&self, x: usize, y: usize) -> C {
        self.px[y.min(self.h - 1) * self.w + x.min(self.w - 1)]
    }
    pub fn ok(&self) -> bool {
        self.w > 0 && self.h > 0 && self.px.len() == self.w * self.h
    }
}

pub struct Ctx<'a> {
    /// seconds since the mode was chosen
    pub t: f64,
    pub dt: f32,
    /// time that runs at the speed of the "speed" slider
    pub ph: f64,
    /// dt at that speed
    pub sdt: f32,
    pub lay: &'a Layout,
    pub def: &'static ModeDef,
    pub vals: &'a HashMap<String, f32>,
    pub pal: &'a [C],
    pub audio: &'a Audio,
    pub screen: &'a Screen,
    pub mouse: Option<(f32, f32)>,
    pub clicks: &'a [(f32, f32)],
    pub hour: f32,
    pub cpu: f32,
    pub mem: f32,
    /// degrees Celsius of the processor, if known
    pub temp: Option<f32>,
    /// the graphics card, if it can be read
    pub gpu: Option<Card>,
    pub paint: &'a [C],
}

impl Ctx<'_> {
    pub fn raw(&self, key: &str) -> f32 {
        if let Some(v) = self.vals.get(key) {
            return *v;
        }
        self.def.params.iter().find(|p| p.key == key).map(|p| p.def).unwrap_or(50.0)
    }
    /// Slider as 0..1
    pub fn p(&self, key: &str) -> f32 {
        self.raw(key) / 100.0
    }
    pub fn on(&self, key: &str) -> bool {
        self.raw(key) > 0.5
    }
}

/// 0..100 slider -> time factor, 50 = normal speed.
pub fn pace(v: f32) -> f32 {
    2f32.powf((v - 50.0) / 22.0)
}

/// Turns a second of the light in "Spin", at the middle of its speed slider.
pub const SPIN_TURNS: f64 = 0.75;

/// How bright place `i` of `n` in a circle is while a light goes round: `turn` is where its
/// head is, 0..1, and `tail` how much of the circle it draws behind it, 0..1.
pub fn spin_light(i: usize, n: usize, turn: f32, tail: f32) -> f32 {
    let n = n.max(1) as f32;
    let behind = (turn - i as f32 / n).rem_euclid(1.0);
    let long = (0.12 + 0.88 * tail).max(1.5 / n);
    let trail = (1.0 - behind / long).max(0.0).powi(2);
    // The next light comes up as the head draws near, so it glides instead of hopping.
    let ahead = (1.0 - (1.0 - behind) * n).max(0.0);
    trail.max(ahead)
}

/// The same for things in a row: there and back, with the tail following round the turn.
pub fn sweep_light(i: usize, n: usize, turn: f32, tail: f32) -> f32 {
    let all = 2 * n.max(1);
    spin_light(i, all, turn, tail * 0.5).max(spin_light(all - 1 - i, all, turn, tail * 0.5))
}

pub fn spin_color(col: C, light: f32, base: f32) -> C {
    col * (light + (1.0 - light) * base * 0.4)
}

pub trait Fx: Send {
    fn step(&mut self, c: &Ctx, o: &mut [C]);
}
impl<F: FnMut(&Ctx, &mut [C]) + Send> Fx for F {
    fn step(&mut self, c: &Ctx, o: &mut [C]) {
        self(c, o)
    }
}
fn fx(f: impl FnMut(&Ctx, &mut [C]) + Send + 'static) -> Box<dyn Fx> {
    Box::new(f)
}

// ------------------------------------------------------------------ screen helpers

/// Black bars around a film. Only believed once they have been there for a while,
/// so a dark scene does not move the picture about.
#[derive(Default, Clone)]
pub struct Bars {
    pub cur: [usize; 4],
    want: [usize; 4],
    since: f32,
}
impl Bars {
    pub fn update(&mut self, s: &Screen, dt: f32) {
        if !s.ok() {
            return;
        }
        let dark = |c: C| c.peak() < 0.045;
        let row = |y: usize| (0..s.w).all(|x| dark(s.at(x, y)));
        let col = |x: usize| (0..s.h).all(|y| dark(s.at(x, y)));
        let (mh, mw) = (s.h * 3 / 10, s.w * 3 / 10);
        let top = (0..mh).take_while(|y| row(*y)).count();
        let bot = (0..mh).take_while(|y| row(s.h - 1 - *y)).count();
        let lef = (0..mw).take_while(|x| col(*x)).count();
        let rig = (0..mw).take_while(|x| col(s.w - 1 - *x)).count();
        // Real bars come in equal pairs. A black screen says nothing.
        let pair = |a: usize, b: usize, m: usize| if a.abs_diff(b) <= 1 && a.max(b) < m { a.max(b) } else { 0 };
        let blank = top >= mh && bot >= mh;
        let now = if blank { self.cur } else { let (v, h) = (pair(top, bot, mh), pair(lef, rig, mw)); [v, v, h, h] };
        if now == self.cur {
            self.since = 0.0;
        } else if now == self.want {
            self.since += dt;
            // Letting go of bars is quick, believing in new ones is slow.
            let smaller = now.iter().zip(&self.cur).all(|(a, b)| a <= b);
            if self.since > if smaller { 0.12 } else { 1.5 } {
                self.cur = now;
                self.since = 0.0;
            }
        } else {
            self.want = now;
            self.since = 0.0;
        }
    }
}

/// Average colour of the screen area in front of each lamp.
fn edge(s: &Screen, lay: &Layout, depth: f32, bars: [usize; 4], out: &mut Vec<C>) {
    out.clear();
    if !s.ok() {
        out.resize(lay.n, BLACK);
        return;
    }
    let (x0, y0) = (bars[2] as f32, bars[0] as f32);
    let (w, h) = ((s.w - bars[2] - bars[3]) as f32, (s.h - bars[0] - bars[1]) as f32);
    let dep = depth * s.h as f32;
    for p in &lay.pts {
        let (hw, hh) = match p.side {
            Side::Left | Side::Right => (0.0, h / lay.left.max(lay.right).max(1) as f32 * 0.75),
            _ => (w / lay.top.max(lay.bottom).max(1) as f32 * 0.75, 0.0),
        };
        let (cx, cy) = (x0 + p.x * w, y0 + p.y * h);
        let (ax, bx, ay, by) = match p.side {
            Side::Left => (x0, x0 + dep, cy - hh, cy + hh),
            Side::Right => (x0 + w - dep, x0 + w, cy - hh, cy + hh),
            Side::Top => (cx - hw, cx + hw, y0, y0 + dep),
            Side::Bottom => (cx - hw, cx + hw, y0 + h - dep, y0 + h),
        };
        let ix = |v: f32, lo: f32, hi: f32, m: usize| (v.clamp(lo, hi) as usize).min(m - 1);
        let (ax, bx) = (ix(ax, x0, x0 + w - 1.0, s.w), ix(bx, x0, x0 + w - 1.0, s.w));
        let (ay, by) = (ix(ay, y0, y0 + h - 1.0, s.h), ix(by, y0, y0 + h - 1.0, s.h));
        let (mut sum, mut tot) = (BLACK, 0.0f32);
        for y in ay..=by {
            for x in ax..=bx {
                let c = s.at(x, y);
                // Pixels at the very edge count most, and colour counts more than grey.
                let d = match p.side {
                    Side::Left => (x - ax) as f32,
                    Side::Right => (bx - x) as f32,
                    Side::Top => (y - ay) as f32,
                    Side::Bottom => (by - y) as f32,
                } / dep.max(1.0);
                let mn = c.0.min(c.1).min(c.2);
                let k = (1.0 - 0.7 * d.min(1.0)) * (0.35 + (c.peak() - mn) + 0.35 * c.peak());
                sum += C(c.0 * c.0, c.1 * c.1, c.2 * c.2) * k;
                tot += k;
            }
        }
        let k = 1.0 / tot.max(1e-4);
        out.push(C((sum.0 * k).sqrt(), (sum.1 * k).sqrt(), (sum.2 * k).sqrt()));
    }
}

/// Very dark greys become off, so a black screen gives a black wall.
fn clean(c: C) -> C {
    let k = ((c.peak() - 0.03) / 0.05).clamp(0.0, 1.0);
    c * k
}

fn blur(v: &mut [C], radius: usize) {
    for _ in 0..radius {
        let old = v.to_vec();
        for i in 0..v.len() {
            let a = old[i.saturating_sub(1)];
            let b = old[(i + 1).min(old.len() - 1)];
            v[i] = a * 0.25 + old[i] * 0.5 + b * 0.25;
        }
    }
}

/// Moves `cur` towards `to`: small changes glide, big ones arrive at once.
pub fn glide(cur: &mut Vec<C>, to: &[C], dt: f32, tau: f32) {
    if cur.len() != to.len() {
        *cur = to.to_vec();
        return;
    }
    for (a, b) in cur.iter_mut().zip(to) {
        let d = (a.0 - b.0).abs().max((a.1 - b.1).abs()).max((a.2 - b.2).abs());
        let k = follow(dt, tau / (1.0 + 5.0 * d * d));
        *a = *a * (1.0 - k) + *b * k;
    }
}

/// The one color that stands for the whole screen. Colorful places count, grey ones hardly,
/// and the strongest hue wins: a red cover beside a blue one is red or blue, not pink.
pub fn main_color(s: &Screen) -> C {
    // Twelve hues, and what has none.
    let mut bins = [(0.0f32, BLACK); 13];
    for c in &s.px {
        let (h, _, _) = hue_sat_val(*c);
        let strong = (c.peak() - c.0.min(c.1).min(c.2)).powi(2);
        let light = C(c.0 * c.0, c.1 * c.1, c.2 * c.2);
        for (b, k) in [((h * 12.0) as usize % 12, strong), (12, 0.0005)] {
            bins[b].0 += k;
            bins[b].1 += light * k;
        }
    }
    let most = bins.iter().map(|b| b.0).fold(1e-9, f32::max);
    let (mut sum, mut all) = (BLACK, 1e-9f32);
    for (k, light) in bins {
        // No sudden switch when two hues are about as strong.
        let wins = (k / most).powi(3);
        sum += light * (wins / k.max(1e-9));
        all += wins;
    }
    let c = sum * (1.0 / all);
    C(c.0.sqrt(), c.1.sqrt(), c.2.sqrt())
}

/// The strongest colours on screen.
fn dominant(s: &Screen) -> Vec<C> {
    if !s.ok() {
        return vec![];
    }
    let mut bins = [(0.0f32, BLACK); 24];
    for c in &s.px {
        let (h, sat, val) = hue_sat_val(*c);
        let w = sat * sat * val;
        let b = &mut bins[(h * 24.0) as usize % 24];
        b.0 += w;
        b.1 += *c * w;
    }
    let total: f32 = bins.iter().map(|b| b.0).sum();
    if total < s.px.len() as f32 * 0.004 {
        let mut a = BLACK;
        for c in &s.px {
            a += *c;
        }
        return vec![a * (1.0 / s.px.len() as f32)];
    }
    let mut res = vec![];
    for _ in 0..3 {
        let (i, b) = bins.iter().enumerate().max_by(|a, b| a.1 .0.total_cmp(&b.1 .0)).map(|(i, b)| (i, *b)).unwrap();
        if b.0 < total * 0.06 {
            break;
        }
        let c = b.1 * (1.0 / b.0);
        res.push(c * (0.9 / c.peak().max(0.3)));
        for d in [23, 0, 1, 2, 22] {
            bins[(i + d) % 24].0 = 0.0;
        }
    }
    res
}

/// Soft light at position `at` (in lamps).
fn dab(o: &mut [C], at: f32, w: f32, c: C) {
    let r = (w * 2.0).ceil() as i32;
    let m = at.round() as i32;
    for i in (m - r).max(0)..=(m + r).min(o.len() as i32 - 1) {
        let k = bump(i as f32 - at, w);
        o[i as usize] = o[i as usize].max(c * k);
    }
}

// ------------------------------------------------------------------ the modes

struct Spark {
    pos: f32,
    vel: f32,
    life: f32,
    max: f32,
    col: C,
}

pub fn make(id: &str, seed: u64) -> Box<dyn Fx> {
    let mut rng = Rng::new(seed ^ 0xA5A5_1234);
    match id {
        // ------------------------------------------------ Screen
        "sync" => {
            let (mut bars, mut to, mut cur) = (Bars::default(), vec![], vec![]);
            fx(move |c, o| {
                bars.update_if(c, "bars");
                edge(c.screen, c.lay, 0.04 + c.p("depth") * 0.6, bars.cur, &mut to);
                blur(&mut to, 1);
                glide(&mut cur, &to, c.dt, c.p("smooth").powi(2) * 1.6);
                for (a, b) in o.iter_mut().zip(&cur) {
                    *a = clean(b.vivid(c.p("vivid") * 1.6));
                }
            })
        }
        "cinema" => {
            let (mut bars, mut to, mut cur) = (Bars::default(), vec![], vec![]);
            fx(move |c, o| {
                bars.update_if(c, "bars");
                edge(c.screen, c.lay, 0.45, bars.cur, &mut to);
                blur(&mut to, 6);
                if cur.len() != to.len() {
                    cur = to.clone();
                }
                let k = follow(c.dt, 0.15 + c.p("smooth") * 1.8);
                let warm = c.pal.first().copied().unwrap_or(C(1.0, 0.7, 0.45)) * (c.p("bias") * 0.45);
                for i in 0..o.len() {
                    cur[i] = cur[i] * (1.0 - k) + to[i] * k;
                    o[i] = (cur[i].vivid(c.p("vivid") * 1.4) * 0.9).max(warm);
                }
            })
        }
        "mood" => {
            let mut cur: Vec<C> = vec![C(0.3, 0.3, 0.35); 3];
            let mut wait = 0.0f32;
            let mut to = cur.clone();
            fx(move |c, o| {
                wait -= c.dt;
                if wait <= 0.0 {
                    wait = 0.15;
                    let found = dominant(c.screen);
                    if !found.is_empty() {
                        // Each slot takes the nearest new colour, so colours do not swap places.
                        let mut left = found.clone();
                        for t in to.iter_mut() {
                            if left.is_empty() {
                                left = found.clone();
                            }
                            let (h, ..) = hue_sat_val(*t);
                            let near = |x: &C| { let d = (hue_sat_val(*x).0 - h).abs(); d.min(1.0 - d) };
                            let i = (0..left.len()).min_by(|a, b| near(&left[*a]).total_cmp(&near(&left[*b]))).unwrap();
                            *t = left.remove(i);
                        }
                    }
                }
                let k = follow(c.dt, 0.1 + c.p("smooth") * 2.0);
                for (a, b) in cur.iter_mut().zip(&to) {
                    *a = mix(*a, *b, k);
                }
                for (i, a) in o.iter_mut().enumerate() {
                    let u = c.lay.pts[i].t as f64;
                    let sway = noise(u * 2.0, c.ph * 0.3) as f64 * 0.3;
                    *a = ring(&cur, (u * 0.9 + c.ph * 0.05 + sway) as f32).vivid(c.p("vivid") * 1.5);
                }
            })
        }
        "impact" => {
            struct Hit {
                at: f32,
                age: f32,
                col: C,
                k: f32,
            }
            let (mut bars, mut to, mut cur, mut slow) = (Bars::default(), vec![], vec![], Vec::<f32>::new());
            let mut deep = vec![];
            let mut hits: Vec<Hit> = vec![];
            let mut calm = 0.5f32;
            fx(move |c, o| {
                bars.update_if(c, "bars");
                edge(c.screen, c.lay, 0.25, bars.cur, &mut to);
                blur(&mut to, 1);
                glide(&mut cur, &to, c.dt, 0.09);
                // Explosions happen in the middle of the picture too, so look further in for those.
                edge(c.screen, c.lay, 0.8, bars.cur, &mut deep);
                blur(&mut deep, 2);
                if slow.len() != deep.len() {
                    slow = deep.iter().map(|x| x.luma()).collect();
                }
                calm -= c.dt;
                let (mut best, mut at) = (0.0f32, 0usize);
                for i in 0..deep.len() {
                    let l = deep[i].luma();
                    let d = l - slow[i];
                    if d > best {
                        best = d;
                        at = i;
                    }
                    slow[i] += d * follow(c.dt, if d > 0.0 { 0.35 } else { 0.12 });
                }
                if calm <= 0.0 && best > 0.40 - 0.34 * c.p("sense") && c.t > 0.4 {
                    hits.push(Hit { at: at as f32, age: 0.0, col: mix(deep[at] * (1.0 / deep[at].peak().max(0.2)), WHITE, 0.2), k: (0.35 + best * 1.8).min(1.0) });
                    calm = 0.34;
                }
                for (a, b) in o.iter_mut().zip(&cur) {
                    *a = clean(b.vivid(c.p("vivid") * 1.6)) * 0.85;
                }
                for h in hits.iter_mut() {
                    h.age += c.dt;
                    let r = h.age * 85.0;
                    let fade = (1.0 - h.age / 0.7).max(0.0).powi(2) * h.k * (0.4 + c.p("punch"));
                    for (i, a) in o.iter_mut().enumerate() {
                        let d = (i as f32 - h.at).abs();
                        *a += h.col * (fade * (bump(d - r, 7.0) + if d < r { 0.35 } else { 0.0 }));
                    }
                }
                hits.retain(|h| h.age < 0.7);
            })
        }
        "beatscreen" => {
            let (mut bars, mut to, mut cur) = (Bars::default(), vec![], vec![]);
            let mut env = 0.0f32;
            fx(move |c, o| {
                bars.update(c.screen, c.dt);
                edge(c.screen, c.lay, 0.25, bars.cur, &mut to);
                blur(&mut to, 1);
                glide(&mut cur, &to, c.dt, c.p("smooth").powi(2) * 1.6);
                let want = c.audio.bass.powf(1.3).max(c.audio.beat);
                env += (want - env) * follow(c.dt, if want > env { 0.012 } else { 0.16 });
                let p = c.p("punch");
                for (i, a) in o.iter_mut().enumerate() {
                    let m = c.lay.pts[i].m;
                    let k = 1.0 - p * 0.85 + p * 1.15 * env * (1.0 - 0.25 * m);
                    *a = clean(cur[i].vivid(c.p("vivid") * 1.6)) * k;
                }
            })
        }
        // ------------------------------------------------ Music
        "eq" => {
            let mut lv = [0.0f32; 24];
            // the loudest and quietest every band has been lately, and the hit of the bass
            let (mut hi, mut lo, mut hit) = ([0.0f32; 24], [0.0f32; 24], 0.0f32);
            fx(move |c, o| {
                let feel = feel(c.vals);
                let g = 0.6 + c.p("sense") * 0.8;
                for (k, b) in c.audio.bands.iter().enumerate() {
                    hi[k] = (hi[k] + (b - hi[k]) * follow(c.dt, 3.0)).max(*b);
                    lo[k] += (b - lo[k]) * follow(c.dt, if *b < lo[k] { 0.08 } else { 2.0 });
                    // Faint sounds stay faint, however much they move.
                    let out = ((b - lo[k]) / (hi[k] - lo[k]).max(0.22)).clamp(0.0, 1.0) * ease((hi[k] - 0.2) / 0.35);
                    // Put on the scale of plain loudness, which starts at a quarter.
                    let out = 0.25 + 0.75 * (out * (0.5 + g * 0.5)).min(1.0);
                    let w = (b * g).min(1.0) * (1.0 - feel.contrast) + out * feel.contrast;
                    lv[k] += (w - lv[k]) * follow(c.dt, if w > lv[k] { feel.rise } else { feel.fall });
                }
                // Sensitivity lifts weak hits; the strongest are at the top anyway.
                let now = c.audio.punch.powf(feel.power * (1.25 - c.p("sense") * 0.5)).max(c.audio.beat * ease(c.audio.punch * 1.6));
                hit += (now - hit) * follow(c.dt, if now > hit { feel.rise } else { feel.tail });
                for (i, a) in o.iter_mut().enumerate() {
                    let mut u = 1.0 - c.lay.pts[i].m;
                    if c.on("flip") {
                        u = 1.0 - u;
                    }
                    let x = u * 23.0;
                    let (k, f) = (x as usize, x.fract());
                    let v = lv[k] * (1.0 - f) + lv[(k + 1).min(23)] * f;
                    let v = ((v - 0.25) / 0.75).clamp(0.0, 1.0).powf(1.3);
                    // A hit lights up everything, in the milder styles the far end a little less.
                    let far = if c.on("flip") { c.lay.pts[i].m } else { u };
                    let v = (v * (1.0 - feel.duck * (1.0 - hit))).max(hit * feel.hit * (1.0 - (1.0 - feel.hit) * far));
                    let col = ramp(c.pal, u);
                    *a = mix(col, WHITE, (v - 0.8).max(0.0) * 1.2) * (c.p("base") * 0.5 + v * (1.0 - c.p("base") * 0.5));
                }
            })
        }
        "vu" => {
            let (mut lv, mut pk, mut hold) = ([0.0f32; 2], [0.0f32; 2], [0.0f32; 2]);
            fx(move |c, o| {
                let g = 0.55 + c.p("sense") * 0.9;
                let fall = 0.25 * pace(100.0 * c.p("fall"));
                for (k, v) in [c.audio.left, c.audio.right].into_iter().enumerate() {
                    let v = (v * g).min(1.0);
                    lv[k] += (v - lv[k]) * follow(c.dt, if v > lv[k] { 0.015 } else { 0.05 / fall });
                    hold[k] -= c.dt;
                    if lv[k] >= pk[k] {
                        pk[k] = lv[k];
                        hold[k] = 0.45;
                    } else if hold[k] < 0.0 {
                        pk[k] = (pk[k] - c.dt * fall * 2.0).max(lv[k]);
                    }
                }
                let half = c.lay.n as f32 / 2.0;
                for (i, a) in o.iter_mut().enumerate() {
                    let p = &c.lay.pts[i];
                    let k = (p.t > 0.5) as usize;
                    let u = 1.0 - p.m;
                    let on = ((lv[k] - u) * half + 0.5).clamp(0.0, 1.0);
                    let col = ramp(c.pal, u);
                    *a = col * (0.04 + 0.96 * on);
                    if c.on("dot") && pk[k] > 0.03 {
                        *a = a.max(mix(col, WHITE, 0.5) * bump((pk[k] - u) * half, 0.9));
                    }
                }
            })
        }
        "shock" => {
            struct Wave {
                r: f32,
                col: C,
                k: f32,
            }
            let mut waves: Vec<Wave> = vec![];
            let (mut last, mut turn, mut env) = (u32::MAX, 0usize, 0.0f32);
            fx(move |c, o| {
                if last != u32::MAX && c.audio.beat_id != last {
                    let col = if c.pal.is_empty() { WHITE } else { c.pal[turn % c.pal.len()] };
                    waves.push(Wave { r: 0.0, col, k: 0.6 + 0.4 * c.audio.beat });
                    turn += 1;
                }
                last = c.audio.beat_id;
                env += (c.audio.bass - env) * follow(c.dt, if c.audio.bass > env { 0.015 } else { 0.14 });
                let half = c.lay.n as f32 / 2.0;
                let w = 1.5 + c.p("size") * 9.0;
                for x in waves.iter_mut() {
                    x.r += c.sdt * 48.0;
                }
                waves.retain(|x| x.r < half + w * 2.0);
                let base = if c.pal.is_empty() { WHITE } else { c.pal[(turn + c.pal.len() - 1) % c.pal.len()] };
                for (i, a) in o.iter_mut().enumerate() {
                    let d = c.lay.pts[i].m * half;
                    *a = base * (c.p("base") * env * (1.0 - 0.55 * c.lay.pts[i].m) * 0.8);
                    for x in &waves {
                        let b = if d > x.r { bump(d - x.r, w * 0.5) } else { bump(d - x.r, w) };
                        *a = a.max(x.col * (b * x.k * (1.0 - 0.6 * x.r / half).max(0.0)));
                    }
                }
            })
        }
        "river" => {
            // Newest colour first, one entry per 1/60 s.
            let mut hist: std::collections::VecDeque<C> = std::collections::VecDeque::new();
            let (mut acc, mut hue) = (0.0f32, 0.0f32);
            fx(move |c, o| {
                acc += c.dt * 60.0;
                hue += c.dt * (0.02 + 0.25 * c.p("vary") * c.audio.level) + if c.audio.beat > 0.97 { 0.05 * c.p("vary") } else { 0.0 };
                let v = ((c.audio.level * 0.55 + c.audio.bass * 0.6) * (0.55 + c.p("sense") * 0.9) - 0.12).clamp(0.0, 1.0);
                let col = ring(c.pal, hue + c.audio.bright * 0.5) * v.powf(1.4);
                while acc >= 1.0 {
                    hist.push_front(col);
                    acc -= 1.0;
                }
                hist.truncate(600);
                let speed = 45.0 * pace(c.raw("speed"));
                for (i, a) in o.iter_mut().enumerate() {
                    let d = c.lay.pts[i].m * c.lay.n as f32 / 2.0;
                    let x = d / speed * 60.0 + acc;
                    let k = x as usize;
                    let g = |k: usize| hist.get(k).copied().unwrap_or(BLACK);
                    *a = mix(g(k), g(k + 1), x.fract()) * (1.0 - 0.45 * c.lay.pts[i].m);
                }
            })
        }
        "notes" => {
            let mut lv = [0.0f32; 12];
            fx(move |c, o| {
                let g = 0.6 + c.p("sense") * 0.9;
                for (a, b) in lv.iter_mut().zip(&c.audio.chroma) {
                    let w = (b * g).min(1.0).powf(1.6);
                    *a += (w - *a) * follow(c.dt, if w > *a { 0.04 } else { 0.06 + c.p("smooth") * 0.7 });
                }
                for (i, a) in o.iter_mut().enumerate() {
                    let x = c.lay.pts[i].t * 12.0 - 0.5;
                    *a = BLACK;
                    for (k, v) in lv.iter().enumerate() {
                        *a = a.max(hsv(k as f32 / 12.0, 1.0, *v) * bump(x - k as f32, 0.85));
                    }
                }
            })
        }
        "dance" => {
            let mut cols: Vec<C> = vec![];
            let (mut last, mut env, mut idle) = (u32::MAX, 0.0f32, 0.0f32);
            fx(move |c, o| {
                let n = c.raw("blocks").round().max(1.0) as usize;
                idle += c.dt;
                if cols.len() != n || c.audio.beat_id != last || idle > 3.0 {
                    let old = std::mem::take(&mut cols);
                    for i in 0..n {
                        let mut x = rng.pick(c.pal);
                        for _ in 0..6 {
                            if Some(&x) != cols.last() && Some(&x) != old.get(i) {
                                break;
                            }
                            x = rng.pick(c.pal);
                        }
                        cols.push(x);
                    }
                    last = c.audio.beat_id;
                    env = 1.0;
                    idle = 0.0;
                }
                env -= env * follow(c.dt, 0.9 - 0.8 * c.p("fall"));
                for (i, a) in o.iter_mut().enumerate() {
                    let x = c.lay.pts[i].t * n as f32;
                    let k = (x as usize).min(n - 1);
                    let edge = ((x - k as f32).min(k as f32 + 1.0 - x) * c.lay.n as f32 / n as f32 + 0.35).min(1.0);
                    *a = cols[k] * ((0.16 + 0.84 * env) * edge);
                }
            })
        }
        "bassfire" => {
            let mut env = 0.0f32;
            fx(move |c, o| {
                let v = (c.audio.bass * 0.8 + c.audio.level * 0.3) * (0.6 + c.p("sense") * 0.9);
                env += (v - env) * follow(c.dt, if v > env { 0.02 } else { 0.22 });
                flames(c, o, 0.12 + env * 0.95);
            })
        }
        // ------------------------------------------------ Scenes
        "ivy" => {
            struct Fly {
                pos: f32,
                to: f32,
                rest: f32,
                seed: f64,
            }
            let mut flies: Vec<Fly> = vec![];
            let mut grown = 0.3f32;
            fx(move |c, o| {
                let n = o.len() as f32;
                let half = n / 2.0;
                grown = (grown + c.sdt / 16.0).min(1.08);
                // The last color belongs to the butterflies, the others to the leaves.
                let (wings, leaves) = match c.pal {
                    [l @ .., w] if !l.is_empty() => (*w, l),
                    p => (C(0.75, 0.95, 1.0), p),
                };
                for (i, a) in o.iter_mut().enumerate() {
                    let u = 1.0 - c.lay.pts[i].m;
                    let sway = (c.ph * 0.5 + u as f64 * 5.0).sin() * 0.35;
                    let leaf = cloud(i as f64 * 0.42 + sway, 3.0 + c.ph * 0.07);
                    let tone = cloud(i as f64 * 0.23 - sway, 60.0 + c.ph * 0.05);
                    let on = ((grown - u) * half * 0.6 + 0.5).clamp(0.0, 1.0);
                    let tip = if grown < 1.0 { bump((grown - u) * half, 2.2) * 0.5 } else { 0.0 };
                    *a = ramp(leaves, tone * 0.85 + tip) * (on * (0.22 + 0.78 * leaf.powf(1.3)) + tip);
                }
                let want = c.raw("count").round() as usize;
                flies.truncate(want);
                while flies.len() < want {
                    flies.push(Fly { pos: rng.f() * n, to: rng.f() * n, rest: rng.f() * 3.0, seed: rng.f() as f64 * 500.0 });
                }
                for f in flies.iter_mut() {
                    let sitting = (f.to - f.pos).abs() < 1.0;
                    if sitting {
                        f.rest -= c.sdt;
                        if f.rest < 0.0 {
                            f.rest = rng.range(1.0, 5.0);
                            f.to = (f.pos + rng.range(-0.45, 0.45) * n).clamp(1.0, (n - 2.0).max(1.0));
                        }
                    } else {
                        // Never in a straight line.
                        let wobble = (noise(c.ph * 2.6, f.seed) - 0.5) * 34.0;
                        f.pos += ((f.to - f.pos).signum() * 7.0 + wobble) * c.sdt;
                        f.pos = f.pos.clamp(0.0, n - 1.0);
                    }
                    let flap = ((c.ph * if sitting { 2.4 } else { 11.0 } + f.seed).sin() * 0.5 + 0.5) as f32;
                    let glow = wings * (0.6 + 0.4 * flap);
                    for wing in [-1.0, 1.0] {
                        dab(o, f.pos + wing * (0.35 + 1.1 * flap), 0.95, glow);
                    }
                }
            })
        }
        "aurora" => fx(move |c, o| {
            for (i, a) in o.iter_mut().enumerate() {
                let p = &c.lay.pts[i];
                let u = p.t as f64;
                let warp = noise(u * 2.0 + c.ph * 0.07, 40.0) as f64 * 1.6;
                let curtain = cloud(u * 7.0 + warp + c.ph * 0.22, c.ph * 0.16);
                let fold = cloud(u * 2.4 - c.ph * 0.09, 9.0 + c.ph * 0.07);
                let k = (curtain * (0.35 + 0.9 * fold)).powf(0.8 + c.p("contrast") * 1.8) * 1.45;
                let hue = cloud(u * 1.8 + c.ph * 0.05, 70.0 + c.ph * 0.05);
                *a = ramp(c.pal, hue) * (k.min(1.0) * (0.55 + 0.45 * p.h));
            }
        }),
        "fire" => fx(move |c, o| flames(c, o, 0.25 + c.p("height") * 0.9)),
        "ocean" => fx(move |c, o| {
            for (i, a) in o.iter_mut().enumerate() {
                let p = &c.lay.pts[i];
                let x = (p.x + if p.side == Side::Right { p.y } else { -p.y } * 0.35) as f64;
                let w = |f: f64, s: f64, q: f64| ((x * f + c.ph * s + q).sin() * 0.5 + 0.5) as f32;
                let swell = w(5.0, 0.55, 0.0) * 0.5 + w(9.0, -0.38, 2.0) * 0.3 + noise(x * 4.0, c.ph * 0.35) * 0.4;
                let k = (swell / 1.2).clamp(0.0, 1.0);
                let foam = ((w(11.0, 0.9, 1.0) * noise(x * 9.0 - c.ph * 0.5, c.ph * 0.5) - 0.62 + 0.25 * c.p("foam")) * 5.0).clamp(0.0, 1.0);
                let sea = ramp(c.pal, k) * (0.35 + 0.65 * k);
                *a = mix(sea, C(0.75, 1.0, 1.0), foam * c.p("foam") * 1.1);
            }
        }),
        "storm" => {
            struct Bolt {
                at: f32,
                wide: f32,
                age: f32,
                hits: [f32; 3],
            }
            let mut bolts: Vec<Bolt> = vec![];
            let mut next = 1.0f32;
            fx(move |c, o| {
                for (i, a) in o.iter_mut().enumerate() {
                    let u = c.lay.pts[i].t as f64;
                    let k = cloud(u * 4.0 + c.ph * 0.14, c.ph * 0.1);
                    *a = ramp(c.pal, cloud(u * 2.5 - c.ph * 0.08, 33.0)) * (0.25 + 0.75 * k);
                }
                next -= c.dt;
                if next <= 0.0 {
                    let mean = 9.0 * (1.0 - c.p("rate")).powi(2) + 1.2;
                    next = mean * rng.range(0.4, 1.7);
                    let second = rng.range(0.09, 0.16);
                    bolts.push(Bolt {
                        at: rng.f() * c.lay.n as f32,
                        wide: rng.range(5.0, c.lay.n as f32 * 0.35),
                        age: 0.0,
                        hits: [0.0, second, if rng.f() < 0.5 { second + rng.range(0.1, 0.25) } else { 9.0 }],
                    });
                }
                for b in bolts.iter_mut() {
                    b.age += c.dt;
                    let mut k = 0.0f32;
                    for (j, h) in b.hits.iter().enumerate() {
                        if b.age >= *h {
                            k = k.max((-(b.age - h) * [16.0, 11.0, 6.0][j]).exp() * [0.7, 1.0, 0.8][j]);
                        }
                    }
                    for (i, a) in o.iter_mut().enumerate() {
                        let d = i as f32 - b.at;
                        let l = k * (bump(d, b.wide) + 0.12);
                        *a = mix(*a, C(0.82, 0.88, 1.0), l.min(1.0)) + C(0.4, 0.45, 0.6) * (k * bump(d, 2.5));
                    }
                }
                bolts.retain(|b| b.age < 1.6);
            })
        }
        "rain" => {
            let mut drops: Vec<Spark> = vec![];
            let mut splash: Vec<Spark> = vec![];
            let mut wet = vec![0.0f32; 0];
            fx(move |c, o| {
                let n = o.len();
                wet.resize(n, 0.0);
                let half = n as f32 / 2.0;
                if rng.chance(1.0 + c.p("rate").powi(2) * 26.0, c.dt) && drops.len() < 60 {
                    // Most drops start on the top edge and roll to the nearer corner.
                    let side = if rng.f() < 0.5 { -1.0 } else { 1.0 };
                    let from = rng.f().sqrt() * half * 0.75;
                    drops.push(Spark { pos: half + side * from, vel: side * 6.0, life: 0.0, max: 9.0, col: rng.pick(c.pal) * rng.range(0.5, 1.0) });
                }
                for d in drops.iter_mut() {
                    let i = (d.pos.round().max(0.0) as usize).min(n - 1);
                    let falling = c.lay.pts[i].side != Side::Top;
                    let top = if falling { 58.0 } else { 16.0 };
                    let dir = d.vel.signum();
                    d.vel += dir * c.sdt * if falling { 70.0 } else { 14.0 };
                    d.vel = dir * d.vel.abs().min(top);
                    d.pos += d.vel * c.sdt;
                    if d.pos < 0.0 || d.pos > n as f32 - 1.0 {
                        d.life = d.max;
                        splash.push(Spark { pos: d.pos.clamp(0.0, n as f32 - 1.0), vel: 0.0, life: 0.0, max: 0.35, col: d.col });
                    } else {
                        wet[i] = wet[i].max(0.22);
                    }
                }
                drops.retain(|d| d.life < d.max);
                let film = ramp(c.pal, 0.0);
                for (a, w) in o.iter_mut().zip(wet.iter_mut()) {
                    *w -= *w * follow(c.dt, 0.7);
                    *a = film * (0.05 + *w);
                }
                for d in &drops {
                    let len = 1.0 + d.vel.abs() * 0.07;
                    for k in 0..6 {
                        let f = k as f32 / 6.0;
                        dab(o, d.pos - d.vel.signum() * f * len, 0.8, d.col * (1.0 - f).powi(2));
                    }
                }
                for s in splash.iter_mut() {
                    s.life += c.dt;
                    let k = 1.0 - s.life / s.max;
                    let dir = if s.pos < half { 1.0 } else { -1.0 };
                    dab(o, s.pos + dir * s.life * 10.0, 1.0, mix(s.col, WHITE, 0.5) * k.max(0.0));
                }
                splash.retain(|s| s.life < s.max);
            })
        }
        "snow" => {
            let mut flakes: Vec<Spark> = vec![];
            let mut pile = [0.0f32; 2];
            fx(move |c, o| {
                let n = o.len();
                let half = n as f32 / 2.0;
                if rng.chance(0.6 + c.p("rate").powi(2) * 14.0, c.dt) && flakes.len() < 50 {
                    let side = if rng.f() < 0.5 { -1.0 } else { 1.0 };
                    flakes.push(Spark { pos: half + side * rng.f().sqrt() * half * 0.7, vel: side * rng.range(3.0, 6.0), life: rng.f() * 6.0, max: 1.0, col: rng.pick(c.pal) * rng.range(0.45, 1.0) });
                }
                for a in o.iter_mut() {
                    *a = C(0.02, 0.035, 0.07);
                }
                for p in pile.iter_mut() {
                    *p = (*p - c.dt * 0.10).max(0.0);
                }
                for f in flakes.iter_mut() {
                    f.life += c.sdt;
                    f.pos += (f.vel + (f.life * 1.7).sin() * 2.0) * c.sdt;
                    let (k, h) = if f.vel < 0.0 { (0, f.pos) } else { (1, n as f32 - 1.0 - f.pos) };
                    if h <= pile[k] {
                        pile[k] = (pile[k] + 0.55).min(c.lay.left.max(4) as f32 * 0.8);
                        f.max = -1.0;
                    }
                    dab(o, f.pos, 0.85, f.col);
                }
                flakes.retain(|f| f.max > 0.0);
                let white = ramp(c.pal, 0.0);
                for i in 0..n {
                    let (k, h) = if i < n / 2 { (0, i as f32) } else { (1, (n - 1 - i) as f32) };
                    let v = (pile[k] - h).clamp(0.0, 1.0);
                    o[i] = o[i].max(white * (v * 0.6));
                }
            })
        }
        "stars" => {
            let mut stars: Vec<(f32, f32, f32, usize)> = vec![];
            let mut shot: Option<(f32, f32, f32)> = None;
            fx(move |c, o| {
                let n = o.len();
                if stars.len() != n {
                    stars = (0..n).map(|_| (rng.f() * 100.0, rng.range(0.4, 1.4), rng.f(), rng.below(64))).collect();
                }
                let night = c.pal.first().copied().unwrap_or(C(0.02, 0.04, 0.16));
                let suns = if c.pal.len() > 1 { &c.pal[1..] } else { &[WHITE][..] };
                for i in 0..n {
                    let (ph, rate, dice, pick) = stars[i];
                    let sky = cloud(c.lay.pts[i].t as f64 * 3.0, c.ph * 0.05);
                    o[i] = night * (0.4 + 0.6 * sky);
                    if dice < 0.1 + c.p("density") * 0.75 {
                        let w = ((c.ph as f32 * rate * 1.3 + ph).sin() * 0.5 + 0.5).powi(5);
                        o[i] = o[i].max(suns[pick % suns.len()] * (0.10 + 0.9 * w));
                    }
                }
                if shot.is_none() && rng.chance(c.p("shoot").powi(2) * 0.6, c.dt) {
                    let dir = if rng.f() < 0.5 { 1.0 } else { -1.0 };
                    shot = Some((rng.range(0.2, 0.8) * n as f32, dir * rng.range(45.0, 80.0), 0.0));
                }
                if let Some((pos, vel, age)) = &mut shot {
                    *pos += *vel * c.dt;
                    *age += c.dt;
                    let fade = (1.0 - *age / 0.8).max(0.0);
                    for k in 0..14 {
                        let f = k as f32 / 14.0;
                        dab(o, *pos - vel.signum() * f * 13.0, 0.9, C(0.9, 0.96, 1.0) * ((1.0 - f).powi(2) * fade));
                    }
                    if *age > 0.8 {
                        shot = None;
                    }
                }
            })
        }
        "galaxy" => {
            let mut glint = vec![0.0f32; 0];
            fx(move |c, o| {
                glint.resize(o.len(), 0.0);
                let n = o.len();
                if rng.chance(c.p("sparkle").powi(2) * 16.0, c.dt) {
                    glint[rng.below(n)] = 1.0;
                }
                for (i, a) in o.iter_mut().enumerate() {
                    let u = c.lay.pts[i].t as f64;
                    let hue = cloud(u * 2.6 + c.ph * 0.06, c.ph * 0.05);
                    let k = cloud(u * 5.0 - c.ph * 0.1, 50.0 + c.ph * 0.09);
                    glint[i] -= glint[i] * follow(c.dt, 0.22);
                    *a = ramp(c.pal, hue) * (0.18 + 0.82 * k.powf(1.5)) + WHITE * (glint[i] * 0.9);
                }
            })
        }
        "lava" => fx(move |c, o| {
            let size = 0.10 + c.p("size") * 0.22;
            for (i, a) in o.iter_mut().enumerate() {
                let p = &c.lay.pts[i];
                let (x, y) = (p.x * c.lay.aspect, p.y);
                let mut f = 0.0f32;
                for b in 0..8 {
                    let q = b as f64;
                    let bx = c.lay.aspect * (0.5 + 0.56 * ((q * 2.39996 + c.ph * 0.05 * (1.0 + q * 0.13)).sin() as f32));
                    let by = 0.5 + 0.62 * ((c.ph * (0.16 + 0.03 * (q * 1.7).sin()) + q * 1.9).sin() as f32);
                    let r = size * (0.8 + 0.5 * ((q * 3.1).sin() as f32).abs());
                    f += r * r / ((x - bx).powi(2) + (y - by).powi(2) + 0.004);
                }
                *a = ramp(c.pal, ease((f - 0.42) / 0.95));
            }
        }),
        "sky" => fx(move |c, o| {
            // time, horizon, zenith
            let keys: [(f32, C, C); 8] = [
                (0.00, C(0.03, 0.05, 0.16), C(0.01, 0.02, 0.10)),
                (0.16, C(0.45, 0.14, 0.32), C(0.06, 0.06, 0.28)),
                (0.23, C(1.00, 0.45, 0.12), C(0.30, 0.25, 0.60)),
                (0.33, C(0.75, 0.80, 0.85), C(0.20, 0.55, 1.00)),
                (0.58, C(0.70, 0.85, 1.00), C(0.12, 0.50, 1.00)),
                (0.70, C(1.00, 0.55, 0.12), C(0.40, 0.30, 0.65)),
                (0.77, C(1.00, 0.16, 0.10), C(0.35, 0.06, 0.45)),
                (0.87, C(0.12, 0.07, 0.30), C(0.02, 0.03, 0.16)),
            ];
            let day = ((c.ph / 60.0 + 0.18) % 1.0) as f32;
            let k = (0..8).rev().find(|k| keys[*k].0 <= day).unwrap_or(0);
            let (a0, b0) = (keys[k], keys[(k + 1) % 8]);
            let end = if k == 7 { 1.0 } else { b0.0 };
            let f = ease((day - a0.0) / (end - a0.0));
            let (hor, zen) = (mix(a0.1, b0.1, f), mix(a0.2, b0.2, f));
            let body = |from: f32, to: f32| {
                let u = (day - from).rem_euclid(1.0) / (to - from).rem_euclid(1.0);
                (u < 1.0).then_some(u)
            };
            for (i, a) in o.iter_mut().enumerate() {
                let p = &c.lay.pts[i];
                *a = mix(hor, zen, p.h * 0.9);
                if c.on("sun") {
                    if let Some(u) = body(0.18, 0.79) {
                        let low = 1.0 - (u * std::f32::consts::PI).sin();
                        let col = mix(C(1.0, 0.95, 0.75), C(1.0, 0.42, 0.05), low * 1.2);
                        let d = (p.t - u) * c.lay.n as f32;
                        *a = mix(*a, col, bump(d, 9.0) * 0.55).max(col * bump(d, 3.5));
                    }
                    if let Some(u) = body(0.84, 0.16) {
                        *a = a.max(C(0.75, 0.85, 1.0) * (bump((p.t - u) * c.lay.n as f32, 2.4) * 0.8));
                    }
                }
            }
        }),
        "candle" => {
            let mut lv = [0.8f32; 2];
            fx(move |c, o| {
                let col = c.pal.first().copied().unwrap_or(C(1.0, 0.54, 0.16));
                let fl = c.p("flicker");
                for (k, l) in lv.iter_mut().enumerate() {
                    let q = k as f64 * 71.0;
                    let gust = (cloud(c.t * 0.45, q) - 0.62).max(0.0) * 2.2;
                    let w = 1.0 - fl * (0.35 * noise(c.t * 2.2, q + 3.0) + gust * noise(c.t * 9.0, q + 9.0));
                    *l += (w.clamp(0.1, 1.0) - *l) * follow(c.dt, 0.05);
                }
                let reach = 0.25 + c.p("spread") * 0.9;
                for (i, a) in o.iter_mut().enumerate() {
                    let mut v = BLACK;
                    for (k, x) in [0.0f32, 1.0].into_iter().enumerate() {
                        let d = c.lay.dist(i, x, 0.62) / (reach * (0.7 + 0.3 * lv[k]));
                        let b = lv[k] / (1.0 + d * d * 3.0);
                        // Further out the light gets redder.
                        v += C(col.0, col.1 * (0.55 + 0.45 * b), col.2 * b) * b;
                    }
                    *a = v.clamp();
                }
            })
        }
        "fireflies" => {
            struct Fly {
                pos: f32,
                seed: f64,
                life: f32,
                max: f32,
                col: C,
            }
            let mut flies: Vec<Fly> = vec![];
            fx(move |c, o| {
                let n = o.len() as f32;
                let want = c.raw("count") as usize;
                flies.truncate(want);
                if flies.len() < want && rng.chance(2.5, c.dt) {
                    flies.push(Fly { pos: rng.f() * n, seed: rng.f() as f64 * 999.0, life: 0.0, max: rng.range(2.5, 6.5), col: rng.pick(c.pal) });
                }
                for a in o.iter_mut() {
                    *a = C(0.004, 0.014, 0.012);
                }
                for f in flies.iter_mut() {
                    f.life += c.sdt;
                    f.pos += (noise(c.ph * 0.6, f.seed) - 0.5) * 16.0 * c.sdt;
                    let u = f.life / f.max;
                    let k = (u * std::f32::consts::PI).sin().max(0.0).powf(0.7) * (0.55 + 0.45 * (f.life * 3.0).sin());
                    dab(o, f.pos, 1.7, f.col * k);
                }
                flies.retain(|f| f.life < f.max && f.pos > -4.0 && f.pos < n + 4.0);
            })
        }
        // ------------------------------------------------ Motion
        "rainbow" => fx(move |c, o| {
            let turns = 0.2 + c.p("spread").powi(2) * 4.0;
            let dir = if c.on("back") { -1.0 } else { 1.0 };
            for (i, a) in o.iter_mut().enumerate() {
                let p = &c.lay.pts[i];
                let u = if c.on("mirror") { p.m * 0.5 } else { p.t };
                *a = hsv(((c.ph * 0.16 * -dir) % 1.0) as f32 + u * turns, 1.0, 1.0);
            }
        }),
        "comet" => fx(move |c, o| {
            let n = o.len() as f32;
            let count = c.raw("count").round().max(1.0);
            let tail = 3.0 + c.p("tail").powi(2) * n * 0.8;
            let loop_len = n + tail * 1.2;
            for (i, a) in o.iter_mut().enumerate() {
                let x = if c.on("back") { n - 1.0 - i as f32 } else { i as f32 };
                *a = BLACK;
                for k in 0..count as usize {
                    let head = ((c.ph * 24.0).rem_euclid(loop_len as f64) as f32 + k as f32 * loop_len / count).rem_euclid(loop_len);
                    let d = (head - x).rem_euclid(loop_len);
                    let col = if c.pal.is_empty() { hsv(k as f32 / count, 1.0, 1.0) } else { c.pal[k % c.pal.len()] };
                    let ahead = loop_len - d;
                    let v = if ahead < 1.0 { 1.0 - ahead } else { (-d / tail * 3.2).exp() };
                    *a = a.max(mix(col, WHITE, (1.0 - d / 2.0).max(0.0) * 0.6) * v);
                }
            }
        }),
        "spin" => fx(move |c, o| {
            let n = o.len();
            let col = c.pal.first().copied().unwrap_or(WHITE);
            for (i, a) in o.iter_mut().enumerate() {
                *a = spin_color(col, spin_light(i, n, (c.ph * SPIN_TURNS).fract() as f32, c.p("tail")), c.p("base"));
            }
        }),
        "scanner" => {
            let mut buf: Vec<C> = vec![];
            let mut prev = 0.0f32;
            fx(move |c, o| {
                buf.resize(o.len(), BLACK);
                let k = follow(c.dt, 0.04 + c.p("tail").powi(2) * 1.1);
                for b in buf.iter_mut() {
                    *b = *b * (1.0 - k);
                }
                let turn = (c.ph * 0.42) % 2.0;
                let u = if turn < 1.0 { turn } else { 2.0 - turn } as f32;
                let at = (u * 0.65 + ease(u) * 0.35) * (o.len() - 1) as f32;
                let col = c.pal[(c.ph * 0.42) as usize % c.pal.len().max(1)];
                let w = 0.8 + c.p("size") * 5.0;
                let steps = ((at - prev).abs() as usize).clamp(1, 12);
                for s in 1..=steps {
                    dab(&mut buf, prev + (at - prev) * s as f32 / steps as f32, w, col);
                }
                prev = at;
                o.copy_from_slice(&buf);
                dab(o, at, w * 0.45, mix(col, WHITE, 0.55));
            })
        }
        "fireworks" => {
            let mut rockets: Vec<(f32, f32, f32, C)> = vec![];
            let mut sparks: Vec<Spark> = vec![];
            let mut next = 0.2f32;
            fx(move |c, o| {
                let n = o.len() as f32;
                next -= c.dt;
                if next <= 0.0 {
                    next = (2.6 - 2.2 * c.p("rate")) * rng.range(0.5, 1.4);
                    let left = rng.f() < 0.5;
                    let start = if left { 0.0 } else { n - 1.0 };
                    let goal = if left { rng.range(0.30, 0.62) } else { rng.range(0.38, 0.70) } * n;
                    rockets.push((start, start, goal, rng.pick(c.pal)));
                }
                for a in o.iter_mut() {
                    *a = BLACK;
                }
                for (pos, start, goal, col) in rockets.iter_mut() {
                    let u = (*pos - *start) / (*goal - *start);
                    let dir = (*goal - *start).signum();
                    *pos += dir * (62.0 * (1.0 - u * 0.8) + 4.0) * c.dt;
                    dab(o, *pos, 0.8, C(1.0, 0.9, 0.7));
                    for k in 1..7 {
                        dab(o, *pos - dir * k as f32, 0.7, C(1.0, 0.6, 0.25) * (0.5 / k as f32));
                    }
                    if u >= 0.97 {
                        let big = 10.0 + c.p("size") * 44.0;
                        for _ in 0..26 {
                            sparks.push(Spark { pos: *goal, vel: rng.range(-1.0, 1.0) * big, life: 0.0, max: rng.range(0.7, 1.7), col: mix(*col, WHITE, rng.f() * 0.25) });
                        }
                        sparks.push(Spark { pos: *goal, vel: 0.0, life: 0.0, max: 0.25, col: WHITE });
                        *start = f32::NAN;
                    }
                }
                rockets.retain(|r| !r.1.is_nan());
                for s in sparks.iter_mut() {
                    s.life += c.dt;
                    s.pos += s.vel * c.dt;
                    s.vel -= s.vel * follow(c.dt, 0.4);
                    let k = (1.0 - s.life / s.max).max(0.0);
                    let twinkle = if k < 0.5 { 0.45 + 0.55 * rng.f() } else { 1.0 };
                    dab(o, s.pos, 0.95, s.col * (k * twinkle));
                }
                sparks.retain(|s| s.life < s.max);
            })
        }
        "bounce" => {
            let mut balls: Vec<(f32, f32)> = vec![];
            fx(move |c, o| {
                let n = o.len();
                let half = n as f32 / 2.0;
                let want = c.raw("count").round() as usize;
                balls.truncate(want);
                while balls.len() < want {
                    balls.push((rng.f() * half * 0.5, 0.0));
                }
                let g = 34.0 * pace(c.raw("speed"));
                for a in o.iter_mut() {
                    *a = BLACK;
                }
                for (k, (h, v)) in balls.iter_mut().enumerate() {
                    *v -= g * c.dt;
                    *h += *v * c.dt;
                    if *h <= 0.0 {
                        *h = 0.0;
                        *v = -*v * 0.86;
                        if *v < (g * 2.4).sqrt() {
                            // Thrown up again, sometimes right across the middle.
                            *v = (2.0 * g * half * rng.range(0.45, 1.15)).sqrt();
                        }
                    }
                    let at = if k % 2 == 0 { *h } else { n as f32 - 1.0 - *h };
                    let col = if c.pal.is_empty() { hsv(k as f32 / want as f32, 1.0, 1.0) } else { c.pal[k % c.pal.len()] };
                    let dir = if k % 2 == 0 { v.signum() } else { -v.signum() };
                    for j in 1..5 {
                        dab(o, at - dir * j as f32 * v.abs() * 0.012, 0.8, col * (0.32 / j as f32));
                    }
                    dab(o, at, 1.15, col);
                }
            })
        }
        "police" => fx(move |c, o| {
            let (a0, b0) = (c.pal.first().copied().unwrap_or(C(1.0, 0.0, 0.1)), c.pal.get(1).copied().unwrap_or(C(0.0, 0.2, 1.0)));
            // One full round per second at normal speed keeps each side under three flashes a second.
            let cyc = (c.ph * 1.0) % 1.0;
            for (i, a) in o.iter_mut().enumerate() {
                let p = &c.lay.pts[i];
                let right = p.t > 0.5;
                if c.on("sweep") {
                    let w = ((p.t as f64 * 2.0 - c.ph * 1.0) * std::f64::consts::TAU).sin() as f32;
                    *a = if w > 0.0 { a0 * w.powf(0.6) } else { b0 * (-w).powf(0.6) };
                    continue;
                }
                let local = ((cyc + if right { 0.5 } else { 0.0 }) % 1.0) as f32;
                // Two quick flashes, then dark while the other side goes.
                let flash = |at: f32| { let d = local - at; if d < 0.0 { 0.0 } else { (1.0 - (d / 0.15).powi(4)).max(0.0) } };
                let k = flash(0.02).max(flash(0.24));
                *a = if right { b0 } else { a0 } * (0.03 + 0.97 * k);
                if c.on("white") {
                    let w = ((c.ph * 0.5) % 1.0) as f32;
                    let on = (1.0 - ((w - 0.49) / 0.045).powi(2)).max(0.0);
                    *a = a.max(WHITE * (on * bump(p.m * o_half(c), 6.0)));
                }
            }
        }),
        "neon" => {
            struct Glitch {
                at: f32,
                len: f32,
                life: f32,
                kind: usize,
            }
            let mut gl: Vec<Glitch> = vec![];
            let mut sag = 0.0f32;
            fx(move |c, o| {
                let n = o.len();
                if rng.chance(c.p("rate").powi(2) * 7.0, c.dt) && gl.len() < 6 {
                    gl.push(Glitch { at: rng.f() * n as f32, len: rng.range(3.0, 16.0), life: rng.range(0.06, 0.35), kind: rng.below(3) });
                }
                if rng.chance(c.p("rate") * 0.35, c.dt) {
                    sag = 0.4;
                }
                sag = (sag - c.dt).max(0.0);
                let drift = ((c.ph * 0.25).sin() * 0.12) as f32;
                let buzz = 0.93 + 0.07 * noise(c.t * 24.0, 1.0);
                for i in 0..n {
                    let u = c.lay.pts[i].t + drift;
                    let side = ((u - 0.5) * 9.0).clamp(-0.5, 0.5) + 0.5;
                    let mut col = mix(c.pal[0], *c.pal.last().unwrap(), side) * buzz;
                    if sag > 0.0 && side < 0.5 {
                        col = col * (0.15 + 0.85 * (noise(c.t * 17.0, 5.0) > 0.45) as u8 as f32);
                    }
                    for g in &gl {
                        if (i as f32 - g.at).abs() < g.len / 2.0 {
                            col = match g.kind {
                                0 => col * 0.04,
                                1 => mix(*c.pal.last().unwrap(), c.pal[0], side),
                                _ => mix(col, WHITE, 0.75),
                            };
                        }
                    }
                    o[i] = col;
                }
                for g in gl.iter_mut() {
                    g.life -= c.dt;
                }
                gl.retain(|g| g.life > 0.0);
            })
        }
        "duel" => {
            let (mut pos, mut vel) = (0.5f32, 0.0f32);
            let mut sparks: Vec<Spark> = vec![];
            fx(move |c, o| {
                let n = o.len() as f32;
                let push = (cloud(c.ph * 0.55, 3.0) - 0.5) * 2.6 - (pos - 0.5) * 1.5;
                vel += (push - vel) * follow(c.sdt, 0.25);
                pos = (pos + vel * c.sdt * 0.5).clamp(0.06, 0.94);
                let at = pos * (n - 1.0);
                if rng.chance(c.p("sparks") * 40.0, c.dt) && sparks.len() < 60 {
                    sparks.push(Spark { pos: at, vel: rng.range(-26.0, 26.0), life: 0.0, max: rng.range(0.2, 0.6), col: WHITE });
                }
                let (a0, b0) = (c.pal[0], *c.pal.last().unwrap());
                for (i, a) in o.iter_mut().enumerate() {
                    let d = i as f32 - at;
                    let (col, s) = if d < 0.0 { (a0, 1.0) } else { (b0, -1.0) };
                    // Ripples run towards the fight.
                    let w = ((i as f64 * 0.42 * s - c.ph * 5.0).sin() * 0.5 + 0.5) as f32;
                    *a = col * (0.38 + 0.4 * w + 0.35 * bump(d, 6.0));
                    *a = mix(*a, WHITE, bump(d, 1.4));
                }
                for s in sparks.iter_mut() {
                    s.life += c.dt;
                    s.pos += s.vel * c.dt;
                    dab(o, s.pos, 0.7, s.col * (1.0 - s.life / s.max).max(0.0));
                }
                sparks.retain(|s| s.life < s.max);
            })
        }
        "snake" => {
            let mut body: std::collections::VecDeque<f32> = std::collections::VecDeque::from(vec![4.0; 1]);
            let (mut len, mut food, mut acc, mut boom) = (4.0f32, 30.0f32, 0.0f32, 0.0f32);
            fx(move |c, o| {
                let n = o.len() as f32;
                let (skin, meal) = (c.pal[0], *c.pal.last().unwrap());
                for a in o.iter_mut() {
                    *a = BLACK;
                }
                if boom > 0.0 {
                    // Full: flash away from the middle and start small.
                    boom -= c.dt;
                    let k = (boom / 1.2).max(0.0);
                    for (i, a) in o.iter_mut().enumerate() {
                        *a = mix(skin, WHITE, k) * (k * bump(c.lay.pts[i].m - (1.0 - k), 0.35));
                    }
                    if boom <= 0.0 {
                        len = 4.0;
                        body = std::collections::VecDeque::from(vec![0.0]);
                    }
                    return;
                }
                acc += c.sdt * 17.0;
                while acc >= 1.0 {
                    acc -= 1.0;
                    let head = body[0];
                    let next = head + (food - head).signum();
                    body.push_front(next);
                    if (next - food).abs() < 0.6 {
                        len += 3.0;
                        while (food - next).abs() < 8.0 {
                            food = rng.below(o.len()) as f32;
                        }
                    }
                    body.truncate(len as usize);
                }
                if len > n * 0.62 {
                    boom = 1.2;
                }
                dab(o, food, 0.9, meal * (0.6 + 0.4 * ((c.t * 6.0).sin() as f32)));
                let m = body.len() as f32;
                for (k, p) in body.iter().enumerate().rev() {
                    let i = (p.round().max(0.0) as usize).min(o.len() - 1);
                    let stripe = if k % 4 < 2 { 1.0 } else { 0.7 };
                    o[i] = skin * (stripe * (1.0 - 0.75 * k as f32 / m));
                }
                let h = (body[0].max(0.0) as usize).min(o.len() - 1);
                o[h] = mix(skin, WHITE, 0.6);
            })
        }
        "confetti" => {
            let mut pops: Vec<Spark> = vec![];
            fx(move |c, o| {
                let n = o.len();
                let mut rate = 2.0 + c.p("rate").powi(2) * 90.0;
                while rate > 0.0 && pops.len() < 160 {
                    if rng.chance(rate.min(30.0), c.dt) {
                        pops.push(Spark { pos: rng.below(n) as f32, vel: 0.0, life: 0.0, max: (0.2 + c.p("fade") * 1.8) * rng.range(0.6, 1.4), col: rng.pick(c.pal) });
                    }
                    rate -= 30.0;
                }
                for a in o.iter_mut() {
                    *a = BLACK;
                }
                for p in pops.iter_mut() {
                    p.life += c.dt;
                    let u = p.life / p.max;
                    let k = (u * 9.0).min(1.0) * (1.0 - u).max(0.0).powf(1.4);
                    dab(o, p.pos, 0.75, p.col * k);
                }
                pops.retain(|p| p.life < p.max);
            })
        }
        "plasma" => fx(move |c, o| {
            let z = 5.5 - c.p("scale") * 4.6;
            for (i, a) in o.iter_mut().enumerate() {
                let p = &c.lay.pts[i];
                let (x, y) = ((p.x * c.lay.aspect * z) as f64, (p.y * z) as f64);
                let v = (x + c.ph * 0.6).sin() + ((y + x) * 0.7 - c.ph * 0.45).sin() + ((x * x + y * y + 1.0).sqrt() - c.ph * 0.8).sin();
                *a = ring(c.pal, (v * 0.16 + c.ph * 0.04) as f32) * (0.72 + 0.28 * ((v * 2.0).sin() as f32));
            }
        }),
        "breathe" => fx(move |c, o| {
            for (i, a) in o.iter_mut().enumerate() {
                let q = c.ph * 0.28 - (c.lay.pts[i].m * c.p("wave")) as f64 * 0.8;
                let k = q.div_euclid(1.0);
                let u = q.rem_euclid(1.0) as f32;
                let col = c.pal[(k.max(0.0) as usize) % c.pal.len().max(1)];
                // In a little faster than out.
                let b = if u < 0.42 { ease(u / 0.42) } else { 1.0 - ease((u - 0.42) / 0.58) };
                *a = col * (0.03 + 0.97 * b);
            }
        }),
        "heart" => fx(move |c, o| {
            let col = c.pal.first().copied().unwrap_or(C(1.0, 0.0, 0.2));
            let beat = (c.t * c.raw("bpm") as f64 / 60.0).rem_euclid(1.0) as f32;
            let sec = 60.0 / c.raw("bpm").max(1.0);
            for (i, a) in o.iter_mut().enumerate() {
                let late = c.lay.pts[i].m * 0.16 / sec;
                let u = (beat - late).rem_euclid(1.0);
                let th = |at: f32, k: f32| { let d = (u - at).rem_euclid(1.0) * sec; if d < 0.05 { d / 0.05 * k } else { (-(d - 0.05) * 9.0).exp() * k } };
                let v = th(0.0, 1.0).max(th(0.26, 0.62));
                *a = mix(col * (c.p("base") * 0.6), col, v) + WHITE * ((v - 0.85).max(0.0) * 0.5);
            }
        }),
        // ------------------------------------------------ Useful
        "mouse" => {
            let mut ripples: Vec<(f32, f32, f32)> = vec![];
            let (mut at, mut still) = ((0.5f32, 0.2f32), 0.0f32);
            fx(move |c, o| {
                if let Some(m) = c.mouse {
                    if (m.0 - at.0).abs() + (m.1 - at.1).abs() > 0.002 {
                        still = 0.0;
                    }
                    let k = follow(c.dt, 0.05);
                    at = (at.0 + (m.0 - at.0) * k, at.1 + (m.1 - at.1) * k);
                }
                still += c.dt;
                if c.on("ripple") {
                    ripples.extend(c.clicks.iter().map(|p| (p.0, p.1, 0.0)));
                }
                let rest = 1.0 - 0.6 * ease((still - 6.0) / 4.0);
                let size = 0.18 + c.p("size") * 0.9;
                for (i, a) in o.iter_mut().enumerate() {
                    let col = ring(c.pal, c.lay.pts[i].t * 0.6 + (c.t * 0.03) as f32);
                    let near = bump(c.lay.dist(i, at.0, at.1), size);
                    *a = col * (c.p("base") * 0.5 + near * rest);
                    for r in &ripples {
                        let d = c.lay.dist(i, r.0, r.1) - r.2 * 1.9;
                        *a += mix(col, WHITE, 0.6) * (bump(d, 0.13) * (1.0 - r.2 / 1.3).max(0.0));
                    }
                }
                for r in ripples.iter_mut() {
                    r.2 += c.dt;
                }
                ripples.retain(|r| r.2 < 1.3);
            })
        }
        "timer" => fx(move |c, o| {
            let total = c.raw("minutes").max(1.0) as f64 * 60.0;
            let left = (1.0 - c.t / total) as f32;
            let half = o_half(c);
            if left <= 0.0 {
                let over = c.t - total;
                let col = ramp(c.pal, 0.0);
                let k = if over < 30.0 { ((over * 3.0).sin() * 0.5 + 0.5) as f32 } else { 0.18 + 0.1 * (over * 0.8).sin() as f32 };
                for a in o.iter_mut() {
                    *a = col * k;
                }
                return;
            }
            let col = ramp(c.pal, left);
            let secs = left as f64 * total;
            let last = if secs < 10.0 { 0.6 + 0.4 * (secs * std::f64::consts::TAU).cos() as f32 } else { 1.0 };
            for (i, a) in o.iter_mut().enumerate() {
                // Runs down both sides at once; the last light is at the bottom.
                let u = 1.0 - c.lay.pts[i].m;
                let on = ((left - u) * half + 0.5).clamp(0.0, 1.0);
                *a = col * (0.03 + 0.8 * on * last);
                *a = a.max(mix(col, WHITE, 0.5) * bump((left - u) * half, 0.9));
            }
        }),
        "day" => fx(move |c, o| {
            // 1 at midday, 0 at night
            let h = c.hour;
            let up = ease((h - 6.0) / 3.5) * (1.0 - ease((h - 17.0) / 4.5));
            let night_k = 3400.0 - c.p("warm") * 1800.0;
            let k = night_k + (6400.0 - night_k) * up;
            let v = c.p("night") + (1.0 - c.p("night")) * up;
            for a in o.iter_mut() {
                *a = kelvin(k) * v.max(0.03);
            }
        }),
        "load" => {
            // For each side: how high it stands, how hot it looks, and whether that is known.
            let mut lv = [(0.0f32, 0.0f32); 2];
            let mut known = [false; 2];
            fx(move |c, o| {
                let share = |t: f32, green: &str, red: &str| ((t - c.raw(green)) / (c.raw(red) - c.raw(green)).max(1.0)).clamp(0.0, 1.0);
                let cpu_hot = c.temp.map(|t| share(t, "cgreen", "cred"));
                let gpu_hot = c.gpu.map(|g| share(g.temp, "ggreen", "gred"));
                let gpu = c.gpu.map(|g| g.busy);
                for (k, key) in ["left", "right"].into_iter().enumerate() {
                    // A cold gauge still shows a little, so it can be seen that it is on.
                    let heat = |h: Option<f32>| h.map(|h| (h.max(0.08), h));
                    let to = match c.raw(key) as usize {
                        0 => Some((c.cpu, c.cpu)),
                        1 => heat(cpu_hot),
                        2 => cpu_hot.map(|h| (c.cpu, h)),
                        3 => gpu.map(|g| (g, g)),
                        4 => heat(gpu_hot),
                        5 => gpu.zip(gpu_hot),
                        7 => c.gpu.and_then(|g| g.vram).map(|v| (v, v)),
                        8 => heat(c.gpu.and_then(|g| g.vram_temp).map(|t| share(t, "mgreen", "mred"))),
                        _ => Some((c.mem, c.mem)),
                    };
                    let k0 = if known[k] { follow(c.dt, 0.5) } else { 1.0 };
                    known[k] = to.is_some();
                    if let Some(to) = to {
                        lv[k].0 += (to.0 - lv[k].0) * k0;
                        lv[k].1 += (to.1 - lv[k].1) * k0;
                    }
                }
                let half = o_half(c);
                let (left, right, scale) = gauge_colors(c.pal);
                for (i, a) in o.iter_mut().enumerate() {
                    let p = &c.lay.pts[i];
                    let k = (p.t > 0.5) as usize;
                    // A small dark gap at the top keeps the two sides apart, even when both are full.
                    if c.lay.n >= 20 && p.m * half < 1.6 {
                        *a = BLACK;
                        continue;
                    }
                    if !known[k] {
                        *a = C(0.35, 0.55, 1.0) * (0.12 + 0.08 * (c.t * 1.6).sin() as f32);
                        continue;
                    }
                    let (v, hot) = lv[k];
                    let u = 1.0 - p.m;
                    // "Colored by heat" is what it says; everything else wears the color of its side.
                    let by_heat = c.on("heat") || matches!(c.raw(["left", "right"][k]) as usize, 2 | 5);
                    let col = if by_heat { ramp(&scale, hot) } else { [left, right][k] };
                    let on = if c.on("fill") { ((v - u) * half + 0.5).clamp(0.0, 1.0) } else if by_heat { 1.0 } else { 0.25 + 0.75 * v };
                    let flow = 0.85 + 0.15 * ((u as f64 * 18.0 - c.t * (1.0 + 5.0 * v as f64)).sin() as f32);
                    *a = col * (c.p("base") * 0.4 + on * flow).min(1.0);
                }
            })
        }
        "temp" => {
            let mut now: Option<f32> = None;
            fx(move |c, o| {
                let Some(t) = c.temp else {
                    // Not known (yet): a quiet blue that cannot be mistaken for a temperature.
                    now = None;
                    let k = 0.12 + 0.08 * (c.t * 1.6).sin() as f32;
                    for a in o.iter_mut() {
                        *a = C(0.35, 0.55, 1.0) * k;
                    }
                    return;
                };
                // The sensor jumps in whole degrees once a second; the light glides.
                let n = now.get_or_insert(t);
                *n += (t - *n) * follow(c.dt, 0.9);
                let (lo, hi) = (c.raw("green"), c.raw("red"));
                let u = ((*n - lo) / (hi - lo).max(1.0)).clamp(0.0, 1.0);
                let col = ramp(c.pal, u);
                for (i, a) in o.iter_mut().enumerate() {
                    let up = 1.0 - c.lay.pts[i].m;
                    let on = if c.on("fill") { ((u.max(0.06) - up) * o_half(c) + 0.5).clamp(0.05, 1.0) } else { 1.0 };
                    *a = col * on;
                }
            })
        }
        // ------------------------------------------------ My colours
        "drift" => fx(move |c, o| {
            let (a0, b0) = (c.pal[0], *c.pal.last().unwrap());
            // Left and right always show opposite colors; one full round takes 24 s at normal speed.
            let turn = c.ph / 24.0 * if c.on("back") { -1.0 } else { 1.0 };
            let hard = 1.0 + (1.0 - c.p("blend")).powi(2) * 9.0;
            for (i, a) in o.iter_mut().enumerate() {
                let w = -((c.lay.pts[i].x as f64 * 0.5 - turn) * std::f64::consts::TAU).cos() as f32;
                *a = mix(a0, b0, (w * hard).clamp(-1.0, 1.0) * 0.5 + 0.5);
            }
        }),
        "gradient" => {
            let mut at = 0.0f32;
            fx(move |c, o| {
                let f = c.p("flow");
                at = (at + c.dt * f * f * 0.6).rem_euclid(1.0);
                for (i, a) in o.iter_mut().enumerate() {
                    let p = &c.lay.pts[i];
                    let u = if c.on("mirror") { p.m } else { p.t };
                    // Standing still it runs from the first colour to the last. Moving, it has to close up.
                    *a = if f < 0.005 { ramp(c.pal, u) } else { ring(c.pal, u * 0.8 - at) };
                }
            })
        }
        "paint" => fx(move |c, o| {
            for (i, a) in o.iter_mut().enumerate() {
                *a = c.paint.get(i).copied().unwrap_or(BLACK) * shimmer(c, i);
            }
        }),
        _ => fx(move |c, o| {
            let col = c.pal.first().copied().unwrap_or(BLACK);
            for (i, a) in o.iter_mut().enumerate() {
                *a = col * shimmer(c, i);
            }
        }),
    }
}

fn shimmer(c: &Ctx, i: usize) -> f32 {
    1.0 - c.p("wave") * 0.85 * cloud(c.lay.pts[i].t as f64 * 6.0 + c.t * 0.12, c.t * 0.35)
}

fn o_half(c: &Ctx) -> f32 {
    c.lay.n as f32 / 2.0
}

/// Fire up both sides. `tall`: 0 = embers, 1 = flames reach the top edge.
fn flames(c: &Ctx, o: &mut [C], tall: f32) {
    for (i, a) in o.iter_mut().enumerate() {
        let p = &c.lay.pts[i];
        let right = (p.t > 0.5) as u8 as f64 * 50.0;
        // Distance from the bottom, along the strip, in screen heights.
        let up = p.h + if p.side == Side::Top { p.x.min(1.0 - p.x) * c.lay.aspect } else { 0.0 };
        // Slow enough to read as flames; quicker or harder looks like a fault on lamps.
        let lick = cloud(right + up as f64 * 3.2 - c.ph * 1.6, c.ph * 0.6 + right);
        let sway = noise(c.ph * 1.1, right + 7.0) * 0.35 + 0.8;
        let reach = (tall * 1.25 * sway).max(0.05);
        let heat = (1.05 - up / reach) * 0.75 + (lick - 0.42) * 0.75;
        let ember = 0.16 * cloud(p.t as f64 * 14.0, c.ph * 0.45) * tall.min(1.0);
        let k = heat.max(ember).clamp(0.0, 1.0);
        *a = ramp(c.pal, k) * (k * 1.8).min(1.0);
    }
}

impl Bars {
    fn update_if(&mut self, c: &Ctx, key: &str) {
        if c.on(key) && c.screen.ok() {
            self.update(c.screen, c.dt);
        } else {
            self.cur = [0; 4];
        }
    }
}

// ------------------------------------------------------------------ made-up input for the little previews

pub fn demo_audio(t: f64) -> Audio {
    let beat = (t * 2.0).rem_euclid(1.0) as f32;
    let kick = (-beat * 5.0).exp();
    let mut a = Audio { beat_id: (t * 2.0) as u32, beat: (-beat * 8.0).exp(), bass: 0.25 + 0.75 * kick, punch: kick, ..Default::default() };
    for (i, b) in a.bands.iter_mut().enumerate() {
        let hi = i as f32 / 23.0;
        *b = (kick * (1.0 - hi).powi(2) + 0.85 * noise(t * 5.0, i as f64 * 1.3) * (0.5 + 0.5 * hi)).min(1.0);
    }
    for (i, b) in a.chroma.iter_mut().enumerate() {
        *b = ((noise(t * 1.6, i as f64 * 9.7) - 0.45) * 2.4).clamp(0.0, 1.0);
    }
    a.level = 0.45 + 0.35 * kick + 0.2 * noise(t * 3.0, 4.0);
    a.left = (a.level * (0.7 + 0.5 * noise(t * 2.0, 1.0))).min(1.0);
    a.right = (a.level * (0.7 + 0.5 * noise(t * 2.0, 2.0))).min(1.0);
    a.bright = noise(t * 0.7, 8.0);
    a
}

pub fn demo_screen(t: f64) -> Screen {
    let (w, h) = (32usize, 14usize);
    let flash = (1.0 - (t % 2.6) as f32 / 0.35).max(0.0);
    let fx = 0.2 + 0.6 * noise((t / 2.6).floor() * 7.0, 3.0);
    let mut px = Vec::with_capacity(w * h);
    for y in 0..h {
        for x in 0..w {
            let (u, v) = (x as f32 / w as f32, y as f32 / h as f32);
            let sky = mix(C(0.05, 0.2, 0.65), C(1.0, 0.45, 0.15), v * 0.9 + 0.35 * noise(u as f64 * 3.0 + t * 0.35, v as f64 * 2.0));
            let land = mix(C(0.1, 0.45, 0.2), C(0.55, 0.1, 0.5), noise(u as f64 * 4.0 - t * 0.5, 9.0));
            let c = if v > 0.55 + 0.12 * noise(u as f64 * 5.0 + t * 0.3, 2.0) { land } else { sky };
            px.push(mix(c, C(1.0, 0.85, 0.5), flash * bump(((u - fx) * 2.0).hypot(v - 0.4), 0.5)));
        }
    }
    Screen { w, h, px }
}
