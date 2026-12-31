//! IVY Halo: the LED strip on the walls of the room, over Bluetooth Low Energy.
//!
//! This file works out what the strip is to show: looks, effects, presets, the colors a
//! damaged strip can still show evenly, and which bytes go out when. None of it needs the
//! strip, so all of it is tested. `ble.rs` finds the controller and carries the bytes.
use crate::ble;
use crate::color::*;
use crate::config::Config;
use crate::engine::Shared;
use crate::modes::{Audio, Screen, AUDIO, SCREEN};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

// ------------------------------------------------------------------ the bytes

/// Every command here was seen to work on the real strip (see README.md).
pub fn power(on: bool) -> Vec<u8> {
    vec![0xCC, if on { 0x23 } else { 0x24 }, 0x33]
}

pub fn color(c: [u8; 3]) -> Vec<u8> {
    vec![0x56, c[0], c[1], c[2], 0x00, 0xF0, 0xAA]
}

/// "What are you showing?" The answer comes as a notification.
pub const ASK: [u8; 3] = [0xEF, 0x01, 0x77];

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Answer {
    pub on: bool,
    /// one fixed color, not one of the controller's own effects
    pub still: bool,
    pub color: [u8; 3],
}

/// `66 kind power mode run speed R G B W version 99`
pub fn answer(b: &[u8]) -> Option<Answer> {
    (b.len() == 12 && b[0] == 0x66 && b[11] == 0x99).then(|| Answer { on: b[2] == 0x23, still: b[3] == 0x41, color: [b[6], b[7], b[8]] })
}

// ------------------------------------------------------------------ settings

pub const EFFECTS: [&str; 8] = ["still", "drift", "cycle", "breathe", "jump", "sound", "screen", "sleep"];

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Look {
    /// one of `EFFECTS`
    pub effect: String,
    pub colors: Vec<String>,
    /// 0..100
    pub bright: f32,
    pub speed: f32,
    /// how long "sleep" takes to fade out
    pub minutes: f32,
}
impl Default for Look {
    fn default() -> Self {
        Look { effect: "still".into(), colors: vec!["#ff7a1e".into()], bright: 80.0, speed: 30.0, minutes: 20.0 }
    }
}
impl Look {
    fn tidy(&mut self) {
        if !EFFECTS.contains(&self.effect.as_str()) {
            self.effect = "still".into();
        }
        self.colors.retain(|c| c.is_ascii() && from_hex(c).is_some());
        self.colors.truncate(8);
        if self.colors.is_empty() {
            self.colors = Look::default().colors;
        }
        self.bright = sane(self.bright, 1.0, 100.0);
        self.speed = sane(self.speed, 0.0, 100.0);
        self.minutes = sane(self.minutes, 1.0, 120.0);
    }
    fn palette(&self) -> Vec<C> {
        self.colors.iter().filter_map(|c| from_hex(c)).collect()
    }
}

fn sane(v: f32, lo: f32, hi: f32) -> f32 {
    if v.is_finite() { v.clamp(lo, hi) } else { hi }
}

#[derive(Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Own {
    pub name: String,
    pub look: Look,
}

pub const MOST_OWN: usize = 30;
/// The colors of the test for a damaged strip, and the channels each one uses (1 red, 2 green, 4 blue).
pub const TESTS: [(&str, u8); 7] = [("red", 1), ("green", 2), ("blue", 4), ("white", 7), ("yellow", 3), ("cyan", 6), ("magenta", 5)];

#[derive(Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Damage {
    /// keep to colors that look even
    pub on: bool,
    /// "out" leaves a bad channel out, "low" turns it down
    pub how: String,
    /// names of `TESTS` that looked patchy
    pub patchy: Vec<String>,
}
impl Default for Damage {
    fn default() -> Self {
        Damage { on: false, how: "out".into(), patchy: vec![] }
    }
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct HaloCfg {
    /// off = the strip is left to the phone
    pub link: bool,
    pub on: bool,
    pub look: Look,
    /// the ready-made look it came from, empty = changed since
    pub preset: String,
    pub mine: Vec<Own>,
    /// goes with the sync presets and the ambience shortcut
    pub along: bool,
    /// its own look although a sync preset runs, until the next one is started
    pub free: bool,
    /// brightness while it goes along
    pub follow: f32,
    pub damage: Damage,
    /// at program start: "last", "on" or "off"
    pub start: String,
    /// when the program or the PC stops: "off" or "stay"
    pub stop: String,
    pub key: String,
    /// the strip found the first time
    pub address: String,
    pub name: String,
}
impl Default for HaloCfg {
    fn default() -> Self {
        HaloCfg { link: true, on: true, look: Look::default(), preset: String::new(), mine: vec![], along: true, free: true, follow: 80.0, damage: Damage::default(), start: "last".into(), stop: "off".into(), key: "Alt+H".into(), address: String::new(), name: String::new() }
    }
}
impl HaloCfg {
    pub fn tidy(&mut self) {
        self.look.tidy();
        self.mine.truncate(MOST_OWN);
        for (i, m) in self.mine.iter_mut().enumerate() {
            m.look.tidy();
            m.name = m.name.trim().chars().take(40).collect();
            if m.name.is_empty() {
                m.name = format!("My look {}", i + 1);
            }
        }
        self.follow = sane(self.follow, 1.0, 100.0);
        self.damage.patchy.retain(|p| TESTS.iter().any(|t| t.0 == p));
        for (v, list) in [(&mut self.damage.how, &["out", "low"][..]), (&mut self.start, &["last", "on", "off"][..]), (&mut self.stop, &["off", "stay"][..])] {
            if !list.contains(&v.as_str()) {
                *v = list[0].into();
            }
        }
        if !self.preset.is_empty() && !READY.iter().any(|r| r.id == self.preset) {
            self.preset.clear();
        }
        if ble::address(&self.address).is_none() {
            self.address.clear();
        }
    }
    /// What "at program start" asks for.
    pub fn begin(&mut self) {
        match self.start.as_str() {
            "on" => self.on = true,
            "off" => self.on = false,
            _ => {}
        }
    }
}

#[derive(Serialize)]
pub struct Ready {
    pub id: &'static str,
    pub name: &'static str,
    pub about: &'static str,
    pub effect: &'static str,
    pub colors: &'static [&'static str],
    pub bright: u8,
    pub speed: u8,
}
macro_rules! ready {
    ($($id:literal, $name:literal, $effect:literal, [$($c:literal),*], $bright:literal, $speed:literal, $about:literal;)*) => {
        &[$(Ready { id: $id, name: $name, effect: $effect, colors: &[$($c),*], bright: $bright, speed: $speed, about: $about }),*]
    };
}
pub const READY: &[Ready] = ready![
    "warm", "Warm night", "still", ["#ff5a0a"], 55, 30, "A cozy orange.";
    "reading", "Reading", "still", ["#ffa850"], 100, 30, "Bright warm white.";
    "focus", "Focus", "still", ["#d8e8ff"], 100, 30, "Bright cool white.";
    "ocean", "Ocean", "drift", ["#0030ff", "#0090ff", "#00ffb0"], 80, 25, "Blue and turquoise, slowly rolling.";
    "forest", "Forest", "drift", ["#20ff00", "#70ff00", "#00ff40"], 70, 20, "Greens moving into each other.";
    "sunset", "Sunset", "drift", ["#ff2a00", "#ff7000", "#ff0048"], 75, 20, "Orange, red and pink.";
    "gaming", "Gaming", "screen", ["#7a3cff"], 100, 30, "The room takes the color of your screen.";
    "movie", "Movie", "still", ["#ff4a08"], 15, 30, "Very dim and warm.";
    "party", "Party", "sound", ["#ff0040", "#ff9000", "#00ff50", "#0060ff", "#b000ff"], 100, 60, "Jumps with your music.";
    "rainbow", "Rainbow", "cycle", ["#ff0000"], 90, 25, "All the colors, one after the other.";
    "breathe", "Breathing", "breathe", ["#7a20ff"], 80, 30, "Slowly up and down.";
    "sleep", "Sleep", "sleep", ["#ff4006"], 40, 30, "Fades out in 20 minutes, then switches off.";
];

impl Ready {
    pub fn look(&self) -> Look {
        Look { effect: self.effect.into(), colors: self.colors.iter().map(|c| c.to_string()).collect(), bright: self.bright as f32, speed: self.speed as f32, ..Default::default() }
    }
}

// ------------------------------------------------------------------ going along with the rest

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Follow {
    Screen,
    Strip,
}

/// What the room goes along with right now, if anything.
pub fn following(c: &Config) -> Option<Follow> {
    if !c.halo.along || c.halo.free {
        return None;
    }
    if c.glow.before.is_some() {
        return Some(Follow::Screen);
    }
    crate::presets::active(c).map(|p| if p.mode == "sync" { Follow::Screen } else { Follow::Strip })
}

/// The room's part of a personal sync preset.
#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Kept {
    pub on: bool,
    pub look: Look,
    pub preset: String,
}
pub fn kept(c: &HaloCfg) -> Kept {
    Kept { on: c.on, look: c.look.clone(), preset: c.preset.clone() }
}
pub fn put_back(c: &mut HaloCfg, k: &Kept) {
    if c.along {
        (c.on, c.look, c.preset) = (k.on, k.look.clone(), k.preset.clone());
    }
}

/// What the engine hands over when it is asked to.
#[derive(Clone, Default)]
pub struct Live {
    pub audio: Audio,
    pub screen: Arc<Screen>,
    /// the light strip behind the monitor, boiled down to one color
    pub strip: C,
}
/// For `Shared::halo_needs`, next to `AUDIO` and `SCREEN`.
pub const LAMPS: u8 = 128;

/// Many colors as one. The bright ones count most, so a colorful picture does not turn
/// grey, and a few lights in the dark stay a dim room.
pub fn boil<'a>(px: impl Iterator<Item = &'a C>) -> C {
    let (mut sum, mut weight, mut n) = (BLACK, 0.0f32, 0u32);
    for c in px {
        let c = c.clamp();
        let w = c.peak() * c.peak() * (0.25 + c.peak() - c.0.min(c.1).min(c.2));
        sum += c * w;
        weight += w;
        n += 1;
    }
    if n == 0 || weight < 1e-5 {
        return BLACK;
    }
    let c = sum * (1.0 / weight);
    c * (weight / n as f32).clamp(0.0, 1.0).powf(0.25)
}

/// From colors for the eye to the plain amounts of light the strip wants.
fn light(c: C) -> C {
    let c = c.clamp();
    C(c.0 * c.0, c.1 * c.1, c.2 * c.2)
}

// ------------------------------------------------------------------ a damaged strip

/// The nearest color that looks even. Leaves out (or turns down) the channels whose LEDs are partly dead.
pub fn even(c: C, d: &Damage) -> C {
    let v = [c.0.max(0.0), c.1.max(0.0), c.2.max(0.0)];
    let peak = c.peak();
    if !d.on || d.patchy.is_empty() || peak <= 0.0 {
        return c;
    }
    let bad = |mask: u8| TESTS.iter().any(|t| t.1 == mask && d.patchy.iter().any(|p| p == t.0));
    let has = |mask: u8, k: usize| mask >> k & 1 == 1;
    let single = |k: usize| bad(1 << k);
    let sum = |mask: u8| (0..3).filter(|k| has(mask, *k)).map(|k| v[k]).sum::<f32>();
    // A trace of a channel does not make another color of it.
    let mask = (0..3).filter(|k| v[*k] > peak * 0.08).fold(0u8, |m, k| m | 1 << k);
    // Channels that spoil this color: those bad by themselves; if there is none and the mix
    // still looked patchy, the weakest one.
    let mut spoil: Vec<usize> = (0..3).filter(|k| single(*k)).collect();
    if bad(mask) && !spoil.iter().any(|k| has(mask, *k)) {
        spoil.extend((0..3).filter(|k| has(mask, *k)).min_by(|a, b| v[*a].total_cmp(&v[*b])));
    }
    let mut out = v;
    if d.how == "low" {
        // All of it bad: turning everything down only makes the room darker.
        if (0..3).all(|k| !has(mask, k) || spoil.contains(&k)) {
            return c;
        }
        for k in spoil {
            out[k] *= 0.15;
        }
    } else {
        for k in &spoil {
            out[*k] = 0.0;
        }
        let left = (0..3).filter(|k| out[*k] > peak * 0.08).fold(0u8, |m, k| m | 1 << k);
        if left == 0 || bad(left) {
            // Nothing of this color is left: the best part of it, or the nearest other one.
            let part = (1..8u8).filter(|m| m & !mask == 0 && !bad(*m)).max_by(|a, b| sum(*a).total_cmp(&sum(*b)));
            let main = (0..3).max_by(|a, b| v[*a].total_cmp(&v[*b])).unwrap_or(0);
            let next: [u8; 6] = [[2, 3, 4, 5, 6, 7], [1, 3, 4, 6, 5, 7], [2, 6, 1, 5, 3, 7]][main];
            let Some(m) = part.or_else(|| next.into_iter().find(|m| !bad(*m))) else { return c };
            for k in 0..3 {
                out[k] = if !has(m, k) { 0.0 } else if part.is_some() { v[k] } else { peak };
            }
        }
    }
    // As bright as it was asked for.
    let k = peak / out[0].max(out[1]).max(out[2]).max(1e-6);
    C(out[0] * k, out[1] * k, out[2] * k)
}

/// Brightness as it feels, by scaling the color: the controller has no command for it.
/// The dimmest step still shows something.
pub fn dim(c: C, bright: f32) -> [u8; 3] {
    let c = c.clamp();
    let peak = c.peak() * 255.0;
    if peak < 0.5 || bright <= 0.0 {
        return [0; 3];
    }
    let k = (bright / 100.0).min(1.0).powf(1.8).max((3.0 / peak).min(1.0));
    C(c.0 * k, c.1 * k, c.2 * k).bytes()
}

// ------------------------------------------------------------------ effects

/// Runs a look. Gives the color in plain amounts of light, and how much of the brightness.
#[derive(Default)]
pub struct Play {
    effect: String,
    /// seconds, and turns of the palette
    t: f64,
    ph: f64,
    beat: Option<u32>,
    at: f32,
    quiet: f32,
    shown: Option<C>,
}

impl Play {
    /// Starts over, which is how the sleep timer is rewound.
    pub fn restart(&mut self) {
        *self = Play { shown: self.shown, ..Default::default() };
    }

    /// Seconds until "sleep" is out.
    pub fn left(&self, look: &Look) -> Option<f64> {
        (look.effect == "sleep").then(|| (look.minutes as f64 * 60.0 - self.t).max(0.0))
    }

    pub fn step(&mut self, look: &Look, follow: Option<Follow>, live: &Live, soft: bool, dt: f32) -> (C, f32) {
        let name = match follow {
            Some(Follow::Screen) => "screen",
            Some(Follow::Strip) => "along",
            None => look.effect.as_str(),
        };
        if name != self.effect {
            self.restart();
            self.effect = name.into();
        }
        self.t += dt as f64;
        // From a minute for all the colors down to three seconds.
        self.ph += dt as f64 / (60.0 * 0.05f64.powf(look.speed as f64 / 100.0));
        let pal = look.palette();
        let first = pal.first().copied().unwrap_or(WHITE);
        let (goal, k, tau) = match name {
            "drift" => (ring(&pal, self.ph as f32), 1.0, 0.1),
            "cycle" => (hsv(self.ph.fract() as f32, 1.0, 1.0), 1.0, 0.1),
            "breathe" => {
                let turn = self.ph * 6.0;
                let up = 0.5 - 0.5 * (turn * std::f64::consts::TAU).cos() as f32;
                (pal.get(turn as usize % pal.len().max(1)).copied().unwrap_or(first), 0.06 + 0.94 * ease(up), 0.1)
            }
            "jump" => (pal.get((self.ph * 12.0) as usize % pal.len().max(1)).copied().unwrap_or(first), 1.0, if soft { 0.5 } else { 0.06 }),
            "sound" => {
                let a = &live.audio;
                if self.beat.replace(a.beat_id).is_some_and(|b| b != a.beat_id) {
                    self.at += 1.0;
                }
                self.quiet = if a.level > 0.02 { 0.0 } else { self.quiet + dt };
                if self.quiet > 2.0 {
                    // Silence: a calm drift until the music goes on.
                    (ring(&pal, self.ph as f32 * 0.3), 0.5, 0.6)
                } else {
                    let hit = a.bass.max(a.beat).clamp(0.0, 1.0);
                    (pal.get(self.at as usize % pal.len().max(1)).copied().unwrap_or(first), 0.35 + 0.65 * hit, if soft { 0.3 } else { 0.06 })
                }
            }
            "screen" if live.screen.ok() => (light(boil(live.screen.px.iter()).vivid(0.4)), 1.0, 0.35),
            "screen" => (first, 1.0, 0.35),
            "along" => (light(live.strip.vivid(0.3)), 1.0, if soft { 0.35 } else { 0.12 }),
            "sleep" => (first, 1.0 - (self.t / (look.minutes as f64 * 60.0)).min(1.0) as f32, 0.1),
            _ => (first, 1.0, 0.08),
        };
        let shown = match self.shown {
            Some(was) => {
                let f = follow_(dt, tau);
                was * (1.0 - f) + goal * f
            }
            None => goal,
        };
        // Close enough: stop there, so a still color goes out once and not forever.
        let near = (shown.0 - goal.0).abs().max((shown.1 - goal.1).abs()).max((shown.2 - goal.2).abs()) < 0.004;
        self.shown = Some(if near { goal } else { shown });
        (self.shown.unwrap_or(goal), k)
    }
}
use crate::color::follow as follow_;

/// What the engine has to provide for this.
pub fn needs(look: &Look, follow: Option<Follow>) -> u8 {
    match follow {
        Some(Follow::Screen) => SCREEN,
        Some(Follow::Strip) => LAMPS,
        None if look.effect == "sound" => AUDIO,
        None if look.effect == "screen" => SCREEN,
        None => 0,
    }
}

// ------------------------------------------------------------------ what goes out, and when

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Goal {
    Off,
    Show([u8; 3]),
}

/// At most this many colors a second: more would queue up and make the light lag behind.
const GAP: f64 = 0.05;

/// Remembers what the strip was told, so only the newest color goes out and nothing twice.
#[derive(Default)]
pub struct Sender {
    power: Option<bool>,
    color: Option<[u8; 3]>,
    /// the color was sent once more, with an answer
    sure: bool,
    at: f64,
}
impl Sender {
    /// The next command at time `now` (seconds), and whether the strip has to confirm it.
    pub fn next(&mut self, goal: Goal, now: f64) -> Option<(Vec<u8>, bool)> {
        match goal {
            Goal::Off => {
                (self.color, self.sure) = (None, false);
                (self.power.replace(false) != Some(false)).then(|| (power(false), true))
            }
            Goal::Show(_) if self.power != Some(true) => {
                self.power = Some(true);
                Some((power(true), true))
            }
            Goal::Show(c) if self.color != Some(c) => {
                if now - self.at < GAP {
                    return None;
                }
                (self.color, self.sure, self.at) = (Some(c), false, now);
                Some((color(c), false))
            }
            // It has settled: once more, this time making sure it arrived.
            Goal::Show(c) if !self.sure && now - self.at > 0.3 => {
                (self.sure, self.at) = (true, now);
                Some((color(c), true))
            }
            Goal::Show(_) => None,
        }
    }
    /// Dark, and nothing left to say.
    pub fn is_off(&self) -> bool {
        self.power == Some(false)
    }
}

// ------------------------------------------------------------------ the thread

#[derive(Clone, Default, PartialEq, Serialize)]
pub struct State {
    /// "wait", "released", "nobt", "off", "search", "missing", "busy" or "on"
    pub link: &'static str,
    /// the color that is out, without the brightness, for the picture in the window
    pub now: String,
    pub lit: bool,
    /// minutes until "sleep" is out
    pub left: Option<u32>,
}

#[derive(Clone)]
pub struct Halo {
    pub state: Arc<Mutex<State>>,
    /// look for the strip right away: after sleep, or asked for in the window
    pub poke: Arc<AtomicBool>,
    dark: Arc<(Mutex<bool>, Condvar)>,
}

/// Waits between tries, in seconds. With the window's page open it never waits long.
const PAUSES: [u64; 5] = [2, 5, 10, 20, 30];

impl Halo {
    pub fn start(sh: Arc<Shared>) -> Halo {
        let h = Halo { state: Arc::new(Mutex::new(State { link: "wait", ..Default::default() })), poke: Default::default(), dark: Default::default() };
        let me = h.clone();
        let _ = std::thread::Builder::new().name("halo".into()).spawn(move || me.run(sh));
        h
    }

    /// Waits a moment until the strip has gone dark, if it is to. For sleep and shutdown.
    pub fn settle(&self) {
        if self.state.lock().unwrap().link != "on" {
            return;
        }
        *self.dark.0.lock().unwrap() = false;
        let g = self.dark.0.lock().unwrap();
        let _ = self.dark.1.wait_timeout_while(g, Duration::from_millis(700), |d| !*d);
    }

    fn settled(&self) {
        *self.dark.0.lock().unwrap() = true;
        self.dark.1.notify_all();
    }

    fn say(&self, link: &'static str) {
        self.state.lock().unwrap().link = link;
    }

    fn run(&self, sh: Arc<Shared>) {
        let mut rev = u64::MAX;
        let mut cfg = sh.cfg.lock().unwrap().clone();
        let mut link: Option<ble::Link> = None;
        let (mut out, mut play) = (Sender::default(), Play::default());
        let (mut tries, mut retry) = (0usize, Instant::now());
        let (start, mut last, mut checked) = (Instant::now(), Instant::now(), Instant::now());
        loop {
            std::thread::sleep(Duration::from_millis(if link.is_some() { 25 } else { 100 }));
            let r = sh.rev.load(Relaxed);
            if r != rev {
                rev = r;
                cfg = sh.cfg.lock().unwrap().clone();
            }
            let h = &cfg.halo;
            let quit = sh.quit.load(Relaxed);
            let viewed = sh.halo_view.load(Relaxed);

            // ---- the connection
            if self.poke.swap(false, Relaxed) {
                // After sleep the old connection may look alive and carry nothing, so the
                // strip has to answer. What it shows is said again in any case.
                if !link.as_ref().is_some_and(|l| l.alive() && l.write(&ASK, true)) {
                    link = None;
                }
                out = Sender::default();
                (tries, retry) = (0, Instant::now());
            }
            if !h.link || quit && link.is_none() {
                link = None;
                sh.halo_needs.store(0, Relaxed);
                self.say("released");
                self.settled();
                if quit {
                    return;
                }
                (tries, retry) = (0, Instant::now());
                continue;
            }
            if checked.elapsed() > Duration::from_secs(1) {
                checked = Instant::now();
                if link.as_ref().is_some_and(|l| !l.alive()) {
                    link = None;
                    (tries, retry) = (0, Instant::now() + Duration::from_millis(500));
                    self.say("search");
                }
            }
            if link.is_none() {
                self.settled();
                // With no strip known there may be none: looked for a few times, then only from its page.
                let known = !h.address.is_empty();
                if viewed {
                    retry = retry.min(Instant::now() + Duration::from_secs(3));
                }
                if Instant::now() >= retry && (known || viewed || tries < 3) {
                    if tries == 0 {
                        self.say("search");
                    }
                    match ble::connect(&h.address, &sh.quit) {
                        Ok(l) => {
                            if !known {
                                self.first_time(&sh, &l);
                            }
                            link = Some(l);
                            out = Sender::default();
                            tries = 0;
                            self.say("on");
                        }
                        Err(why) => {
                            self.say(why);
                            retry = Instant::now() + Duration::from_secs(PAUSES[tries.min(PAUSES.len() - 1)]);
                            tries += 1;
                        }
                    }
                    last = Instant::now();
                    continue;
                }
            }

            // ---- the color
            let dt = last.elapsed().as_secs_f32().min(0.25);
            last = Instant::now();
            if sh.halo_again.swap(false, Relaxed) {
                play.restart();
            }
            let follow = following(&cfg);
            let test = sh.halo_test.lock().unwrap().filter(|t| t.1 > Instant::now()).map(|t| t.0);
            let away = sh.away.load(Relaxed);
            let lit = !quit && !away && (h.on || test.is_some());
            let work = lit && (link.is_some() || viewed);
            sh.halo_needs.store(if work { needs(&h.look, follow) } else { 0 }, Relaxed);
            if work {
                let live = sh.halo_live.lock().unwrap().clone();
                let (c, k) = play.step(&h.look, follow, &live, cfg.gentle, dt);
                let bright = if follow.is_some() { h.follow } else { h.look.bright };
                let (c, bytes) = match test {
                    Some(t) => (t, t.bytes()),
                    None => {
                        let c = even(c, &h.damage);
                        (c, dim(c, bright * k))
                    }
                };
                let left = if follow.is_none() { play.left(&h.look) } else { None };
                {
                    let mut s = self.state.lock().unwrap();
                    (s.now, s.lit, s.left) = (c.hex(), true, left.map(|l| (l / 60.0).ceil() as u32));
                }
                if left == Some(0.0) && test.is_none() {
                    // Slept in. The next time it is switched on, it is a plain light.
                    sh.change(|c| {
                        c.halo.on = false;
                        c.halo.look.effect = "still".into();
                        c.halo.preset.clear();
                    });
                    continue;
                }
                self.send(&mut link, &mut out, Goal::Show(bytes), start);
            } else {
                {
                    let mut s = self.state.lock().unwrap();
                    (s.lit, s.left) = (false, None);
                }
                // Told to stay lit when the program goes: just let go of it.
                if quit && h.stop == "stay" {
                    link = None;
                    continue;
                }
                self.send(&mut link, &mut out, Goal::Off, start);
                if out.is_off() {
                    self.settled();
                    if quit {
                        link = None;
                    }
                }
            }
        }
    }

    fn send(&self, link: &mut Option<ble::Link>, out: &mut Sender, goal: Goal, start: Instant) {
        let Some(l) = link else { return };
        while let Some((bytes, sure)) = out.next(goal, start.elapsed().as_secs_f64()) {
            if !l.write(&bytes, sure) {
                *link = None;
                *out = Sender::default();
                self.say("search");
                return;
            }
        }
    }

    /// The first meeting: remember the strip, and start from what it shows so nothing jumps.
    fn first_time(&self, sh: &Shared, l: &ble::Link) {
        let now = l.ask(&ASK).as_deref().and_then(answer);
        sh.change(|c| {
            c.halo.address = l.address.clone();
            c.halo.name = l.name.clone();
            if let Some(a) = now {
                c.halo.on = a.on;
                if a.still && a.color != [0; 3] {
                    c.halo.look = Look { colors: vec![C(a.color[0] as f32 / 255.0, a.color[1] as f32 / 255.0, a.color[2] as f32 / 255.0).hex()], bright: 100.0, ..Default::default() };
                }
            }
        });
    }
}

/// For the window: what never changes while the program runs.
pub fn about() -> Value {
    json!({ "ready": READY, "tests": TESTS.iter().map(|t| t.0).collect::<Vec<_>>(), "most": MOST_OWN })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn patchy(how: &str, list: &[&str]) -> Damage {
        Damage { on: true, how: how.into(), patchy: list.iter().map(|s| s.to_string()).collect() }
    }

    #[test]
    fn bytes_are_the_ones_the_strip_knows() {
        assert_eq!(power(true), [0xCC, 0x23, 0x33]);
        assert_eq!(power(false), [0xCC, 0x24, 0x33]);
        assert_eq!(color([1, 2, 3]), [0x56, 1, 2, 3, 0, 0xF0, 0xAA]);
    }

    #[test]
    fn reads_what_the_real_strip_answered() {
        let real = [0x66, 0xE3, 0x23, 0x41, 0x20, 0x01, 0x00, 0x00, 0xFF, 0x00, 0x03, 0x99];
        assert_eq!(answer(&real), Some(Answer { on: true, still: true, color: [0, 0, 255] }));
        assert_eq!(answer(&real[..11]), None);
        assert_eq!(answer(&[0; 12]), None);
        assert_eq!(answer(&[]), None);
    }

    #[test]
    fn dragging_sends_only_the_newest_color_and_no_more_than_twenty_a_second() {
        let mut s = Sender::default();
        assert_eq!(s.next(Goal::Show([9, 9, 9]), 1.0).unwrap().0, power(true));
        // A slider moved a thousand times in a second.
        let mut sent = vec![];
        for i in 0..1000u32 {
            let c = [(i / 4) as u8, 0, 0];
            sent.extend(s.next(Goal::Show(c), 1.0 + i as f64 / 1000.0));
        }
        assert!((15..=21).contains(&sent.len()), "{}", sent.len());
        assert!(sent.iter().all(|x| !x.1), "no waiting for answers while dragging");
        // Let go: the last one always arrives, once more with an answer, then silence.
        let end = Goal::Show([249, 0, 0]);
        let mut rest = vec![];
        for i in 0..200 {
            rest.extend(s.next(end, 2.06 + i as f64 / 40.0));
        }
        assert_eq!(rest.last(), Some(&(color([249, 0, 0]), true)));
        assert!(rest.len() <= 2);
    }

    #[test]
    fn off_and_on_again_brings_the_color_back() {
        let mut s = Sender::default();
        let all = |s: &mut Sender, g: Goal, from: f64| (0..40).filter_map(|i| s.next(g, from + i as f64 / 20.0)).map(|x| x.0).collect::<Vec<_>>();
        let red = Goal::Show([255, 0, 0]);
        assert_eq!(all(&mut s, red, 1.0), [power(true), color([255, 0, 0]), color([255, 0, 0])]);
        assert_eq!(all(&mut s, Goal::Off, 10.0), [power(false)]);
        assert!(s.is_off());
        assert_eq!(all(&mut s, red, 20.0), [power(true), color([255, 0, 0]), color([255, 0, 0])]);
        // A new connection knows nothing: everything is said again.
        assert_eq!(Sender::default().next(Goal::Off, 0.0).unwrap().0, power(false));
    }

    #[test]
    fn brightness_keeps_the_color_and_never_goes_out_by_accident() {
        assert_eq!(dim(C(1.0, 0.0, 0.0), 100.0), [255, 0, 0]);
        assert_eq!(dim(C(1.0, 1.0, 1.0), 0.0), [0, 0, 0]);
        let mut was = 0;
        for b in 1..=100 {
            let v = dim(C(1.0, 0.5, 0.0), b as f32);
            assert!(v[0] >= was && v[0] >= 3 && v[2] == 0, "{b}: {v:?}");
            assert!((v[1] as f32 - v[0] as f32 / 2.0).abs() <= 1.0);
            was = v[0];
        }
        assert_eq!(dim(BLACK, 100.0), [0; 3]);
        assert_eq!(dim(C(f32::NAN, 0.0, 0.0), 50.0), [0; 3]);
    }

    #[test]
    fn a_damaged_strip_keeps_to_even_colors() {
        // Blue is dead in places: everything with blue in it looks patchy.
        let d = patchy("out", &["blue", "white", "cyan", "magenta"]);
        assert_eq!(even(C(1.0, 0.0, 0.0), &d), C(1.0, 0.0, 0.0));
        assert_eq!(even(C(1.0, 1.0, 0.0), &d), C(1.0, 1.0, 0.0));
        assert_eq!(even(C(0.0, 1.0, 1.0), &d), C(0.0, 1.0, 0.0), "cyan turns green");
        assert_eq!(even(C(1.0, 1.0, 1.0), &d), C(1.0, 1.0, 0.0), "white turns yellow");
        assert_eq!(even(C(0.0, 0.0, 1.0), &d), C(0.0, 1.0, 0.0), "blue has nothing left, so the nearest");
        assert_eq!(even(C(0.5, 0.0, 1.0), &d), C(1.0, 0.0, 0.0), "as bright as asked for");
        // Turned down instead of left out.
        let low = even(C(0.0, 1.0, 1.0), &patchy("low", &["blue"]));
        assert!(low.1 == 1.0 && (low.2 - 0.15).abs() < 1e-6);
        assert_eq!(even(C(0.0, 0.0, 1.0), &patchy("low", &["blue"])), C(0.0, 0.0, 1.0));
        // Only red is left.
        let d = patchy("out", &["green", "blue", "white", "yellow", "cyan", "magenta"]);
        for c in [C(0.0, 1.0, 0.0), C(0.0, 0.0, 1.0), C(1.0, 1.0, 1.0), C(0.0, 1.0, 1.0)] {
            assert_eq!(even(c, &d), C(1.0, 0.0, 0.0));
        }
        // Switched off, nothing marked, or nothing usable: left as it is.
        let c = C(0.2, 0.4, 0.9);
        assert_eq!(even(c, &Damage { on: false, ..d }), c);
        assert_eq!(even(c, &patchy("out", &[])), c);
        let all: Vec<&str> = TESTS.iter().map(|t| t.0).collect();
        assert_eq!(even(c, &patchy("out", &all)), c);
    }

    #[test]
    fn no_marked_color_ever_reaches_the_strip() {
        // Every way of marking the seven colors, with colors from all over the wheel.
        for bits in 0..128u32 {
            let list: Vec<&str> = TESTS.iter().enumerate().filter(|(i, _)| bits >> i & 1 == 1).map(|(_, t)| t.0).collect();
            let d = patchy("out", &list);
            for k in 0..60 {
                for s in [1.0, 0.6, 0.0] {
                    let c = even(hsv(k as f32 / 60.0, s, 1.0), &d);
                    let v = [c.0, c.1, c.2];
                    assert!(v.iter().all(|x| x.is_finite() && *x >= 0.0) && c.peak() > 0.99);
                    if bits != 127 {
                        for t in TESTS.iter().filter(|t| list.contains(&t.0)) {
                            let mask = (0..3).filter(|k| v[*k] > c.peak() * 0.08).fold(0u8, |m, k| m | 1 << k);
                            assert_ne!(mask, t.1, "{list:?}: {c:?}");
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn every_look_plays_without_nonsense() {
        let live = Live { strip: C(0.2, 0.9, 0.4), ..Default::default() };
        for r in READY {
            let mut look = r.look();
            look.tidy();
            assert_eq!(look, r.look(), "{}: tidy as it comes", r.id);
            for follow in [None, Some(Follow::Screen), Some(Follow::Strip)] {
                let mut p = Play::default();
                for _ in 0..3000 {
                    let (c, k) = p.step(&look, follow, &live, false, 0.05);
                    assert!((0.0..=1.0).contains(&k) && [c.0, c.1, c.2].iter().all(|v| (0.0..=1.001).contains(v)), "{}: {c:?} {k}", r.id);
                }
            }
        }
    }

    #[test]
    fn sleep_fades_to_nothing_in_its_time() {
        let look = Look { effect: "sleep".into(), minutes: 1.0, ..Default::default() };
        let mut p = Play::default();
        let mut was = 1.0;
        for _ in 0..1190 {
            let (_, k) = p.step(&look, None, &Live::default(), false, 0.05);
            assert!(k <= was);
            was = k;
        }
        assert!(was < 0.02 && p.left(&look).unwrap() > 0.0);
        for _ in 0..20 {
            p.step(&look, None, &Live::default(), false, 0.05);
        }
        assert_eq!(p.left(&look), Some(0.0));
        p.restart();
        assert_eq!(p.left(&look), Some(60.0));
    }

    #[test]
    fn a_still_color_settles() {
        let (mut p, mut s) = (Play::default(), Sender::default());
        let mut sent = 0;
        let mut look = Look::default();
        for i in 0..600 {
            if i == 100 {
                look.colors = vec!["#0000ff".into()];
            }
            let (c, k) = p.step(&look, None, &Live::default(), false, 0.025);
            sent += s.next(Goal::Show(dim(c, look.bright * k)), i as f64 * 0.025).is_some() as u32;
        }
        assert!(sent < 40, "a still light keeps quiet: {sent}");
    }

    #[test]
    fn many_colors_become_one_that_is_not_grey() {
        let c = boil([C(1.0, 0.0, 0.0), C(0.05, 0.05, 0.05), C(0.05, 0.05, 0.05)].iter());
        assert!(c.0 > 0.5 && c.1 < 0.1);
        assert_eq!(boil([].iter()), BLACK);
        assert_eq!(boil([BLACK; 9].iter()), BLACK);
        let few: Vec<C> = (0..100).map(|i| if i == 0 { WHITE } else { BLACK }).collect();
        assert!(boil(few.iter()).peak() < 0.5);
    }

    #[test]
    fn broken_settings_are_mended() {
        let c: Config = serde_json::from_str(r##"{"halo":{"look":{"effect":"gone","colors":["nope","#éé00"],"bright":-5,"speed":900},"follow":0,"start":"x","stop":"","preset":"gone","address":"zz","mine":[{"name":"  "}],"damage":{"how":"?","patchy":["blue","pink"]}}}"##).unwrap();
        let h = c.tidy().halo;
        assert_eq!((h.look.effect.as_str(), h.look.colors.len(), h.look.bright, h.look.speed), ("still", 1, 1.0, 100.0));
        assert_eq!((h.start.as_str(), h.stop.as_str(), h.damage.how.as_str(), h.mine[0].name.as_str()), ("last", "off", "out", "My look 1"));
        assert!(h.preset.is_empty() && h.address.is_empty() && h.damage.patchy == ["blue"]);
        // Settings from before IVY Halo.
        let old: Config = serde_json::from_str("{}").unwrap();
        assert!(old.halo.link && old.halo.free && old.halo.key == "Alt+H");
    }

    #[test]
    fn at_program_start() {
        for (start, was, now) in [("last", true, true), ("last", false, false), ("on", false, true), ("off", true, false)] {
            let mut h = HaloCfg { start: start.into(), on: was, ..Default::default() };
            h.begin();
            assert_eq!(h.on, now, "{start}");
        }
    }

    #[test]
    fn the_room_goes_along_with_sync_presets_and_back() {
        let sh = Shared::default();
        sh.change(|c| {
            c.halo.on = false;
            c.halo.look.colors = vec!["#123456".into()];
        });
        let now = |sh: &Shared| {
            let c = sh.cfg.lock().unwrap();
            (c.halo.on, following(&c))
        };
        assert_eq!(now(&sh), (false, None));
        crate::presets::apply(&sh, "fire");
        assert_eq!(now(&sh), (true, Some(Follow::Strip)));
        crate::presets::apply(&sh, "screen");
        assert_eq!(now(&sh), (true, Some(Follow::Screen)));
        // Its own look for a while; the next preset takes it along again.
        sh.change(|c| c.halo.free = true);
        assert_eq!(now(&sh).1, None);
        crate::presets::apply(&sh, "ocean");
        assert_eq!(now(&sh), (true, Some(Follow::Strip)));
        // The ambience shortcut on top, and off again.
        crate::glow::toggle_ambience(&sh);
        assert_eq!(now(&sh), (true, Some(Follow::Screen)));
        crate::glow::toggle_ambience(&sh);
        assert_eq!(now(&sh), (true, Some(Follow::Strip)));
        crate::presets::stop(&sh);
        assert_eq!(now(&sh), (false, None));
        assert_eq!(sh.cfg.lock().unwrap().halo.look.colors, ["#123456"]);
        crate::glow::toggle_ambience(&sh);
        assert_eq!(now(&sh), (true, Some(Follow::Screen)));
        crate::glow::toggle_ambience(&sh);
        assert_eq!(now(&sh), (false, None));
        // Told not to go along: nothing touches it.
        sh.change(|c| c.halo.along = false);
        crate::presets::apply(&sh, "fire");
        assert_eq!(now(&sh), (false, None));
        crate::presets::stop(&sh);
        assert_eq!(now(&sh), (false, None));
    }

    #[test]
    fn personal_places_keep_the_room_too() {
        let sh = Shared::default();
        sh.change(|c| c.halo.look = READY[0].look());
        crate::mine::load(&sh, 0);
        sh.change(|c| c.halo.look = READY[3].look());
        crate::mine::load(&sh, 1);
        sh.change(|c| {
            c.halo.on = false;
            c.halo.key = "F9".into();
        });
        crate::mine::load(&sh, 0);
        let c = sh.cfg.lock().unwrap();
        assert!(c.halo.on && c.halo.look == READY[3].look() && c.halo.key == "F9");
    }
}
