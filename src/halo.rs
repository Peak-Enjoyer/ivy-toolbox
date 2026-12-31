//! IVY Halo: the LED strip on the walls of the room, over Bluetooth Low Energy.
//!
//! This file works out what the strip is to show: looks, effects, presets, the colors a
//! damaged strip can still show evenly, and which bytes go out when. None of it needs the
//! strip, so all of it is tested. `ble.rs` finds the controller and carries the bytes.
use crate::ble;
use crate::color::*;
use crate::engine::Shared;
use crate::modes::{Audio, Screen, AUDIO, SCREEN};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

// ------------------------------------------------------------------ the bytes

/// Every command here was seen to work on the real strip (see TECHNICAL.md).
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

/// How the phone app's call begins, after the "no company" number FFFF. Then 1 for "I take the
/// strip" or 0 for "you can have it back", and two random bytes that change with every call.
pub const SIGNAL: [u8; 4] = *b"IVYH";

pub fn signal(b: &[u8]) -> Option<(bool, u16)> {
    let [a, b, c, d, what @ 0..=1, x, y] = *b else { return None };
    ([a, b, c, d] == SIGNAL).then(|| (what == 1, u16::from_be_bytes([x, y])))
}

/// A call is repeated many times a second for a while, but counts once: whoever takes the
/// strip back on the PC meanwhile keeps it.
#[derive(Default)]
pub struct Calls(Option<u16>);
impl Calls {
    /// Whether this PC is to have the strip, if that is news.
    pub fn hear(&mut self, (phone, id): (bool, u16)) -> Option<bool> {
        (self.0.replace(id) != Some(id)).then_some(!phone)
    }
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

/// Repair mode for a strip with LEDs whose red, green or blue part is dead.
#[derive(Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Damage {
    pub fix: bool,
    /// for red, green and blue: "mix" with the others, only "alone", or never ("out")
    pub parts: Vec<String>,
}
impl Default for Damage {
    /// As the user's strip is: red is fine, green is dead in three LEDs, blue in many spots.
    fn default() -> Self {
        Damage { fix: true, parts: ["mix", "mix", "alone"].map(String::from).to_vec() }
    }
}
impl Damage {
    fn tidy(&mut self) {
        let usual = Damage::default().parts;
        self.parts.resize(3, String::new());
        for (p, u) in self.parts.iter_mut().zip(usual) {
            if !["mix", "alone", "out"].contains(&p.as_str()) {
                *p = u;
            }
        }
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
        HaloCfg { link: true, on: true, look: Look::default(), preset: String::new(), mine: vec![], damage: Damage::default(), start: "last".into(), stop: "off".into(), key: "Alt+H".into(), address: String::new(), name: String::new() }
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
        self.damage.tidy();
        for (v, list) in [(&mut self.start, &["last", "on", "off"][..]), (&mut self.stop, &["off", "stay"][..])] {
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

// ------------------------------------------------------------------ sound and screen

/// What the engine hands over when a look asks for it.
#[derive(Clone, Default)]
pub struct Live {
    pub audio: Audio,
    pub screen: Arc<Screen>,
}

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

/// What can stand in for a color, as channels (1 red, 2 green, 4 blue): the ones that mix, or
/// one that is shown alone. `now` is what is showing; it stays while two are about even.
fn stand_in(v: [f32; 3], d: &Damage, now: Option<u8>) -> u8 {
    let is = |k: usize, what: &str| d.parts.get(k).is_some_and(|p| p == what);
    // With all three on "never" there would be no light at all: each alone, then.
    let none = (0..3).all(|k| is(k, "out"));
    let mix = (0..3).filter(|k| is(*k, "mix")).fold(0u8, |m, k| m | 1 << k);
    let can: Vec<u8> = [mix].into_iter().filter(|m| *m != 0).chain((0..3).filter(|k| none || is(*k, "alone")).map(|k| 1 << k)).collect();
    let sum = |m: u8| (0..3).filter(|k| m >> k & 1 == 1).map(|k| v[k]).sum::<f32>();
    let peak = v[0].max(v[1]).max(v[2]);
    let best = can.iter().copied().fold(0, |b, m| if b != 0 && sum(b) >= sum(m) { b } else { m });
    now.filter(|n| can.contains(n) && sum(*n) >= sum(best) - peak * 0.05).unwrap_or(best)
}

/// Repair mode. An LED with a dead part shows a wrong color only when that part is mixed with
/// another; alone, it is right or dark. Between two that do not mix it dips to dark.
#[derive(Default)]
pub struct Repair {
    now: Option<u8>,
    k: f32,
}
impl Repair {
    /// The color to show instead, and how much of the brightness.
    pub fn step(&mut self, c: C, d: &Damage, dt: f32) -> (C, f32) {
        if !d.fix {
            self.now = None;
            return (c, 1.0);
        }
        let c = c.clamp();
        let (v, peak) = ([c.0, c.1, c.2], c.peak());
        if peak <= 0.0 {
            return (BLACK, 1.0);
        }
        let want = stand_in(v, d, self.now);
        let step = dt / 0.15;
        match self.now {
            None => (self.now, self.k) = (Some(want), 1.0),
            Some(n) if n != want => {
                self.k -= step;
                if self.k <= 0.0 {
                    (self.now, self.k) = (Some(want), 0.0);
                }
            }
            Some(_) => self.k = (self.k + step).min(1.0),
        }
        let show = self.now.unwrap_or(want);
        let has = |k: usize| show >> k & 1 == 1;
        let mut out = [0, 1, 2].map(|k| if has(k) { v[k] } else { 0.0 });
        let top = out[0].max(out[1]).max(out[2]);
        if top > peak * 0.08 {
            // As bright as it was asked for.
            out = out.map(|x| x * peak / top);
        } else {
            // Nothing of the color is left: its neighbor on the color wheel.
            let main = (0..3).fold(0, |b, k| if v[k] > v[b] { k } else { b });
            let next = [[0, 1, 2], [1, 0, 2], [2, 1, 0]][main].into_iter().find(|k| has(*k)).unwrap_or(main);
            out = [0.0; 3];
            out[next] = peak;
        }
        (C(out[0], out[1], out[2]), self.k)
    }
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

    pub fn step(&mut self, look: &Look, live: &Live, soft: bool, dt: f32) -> (C, f32) {
        let name = look.effect.as_str();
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
            "sleep" => (first, 1.0 - (self.t / (look.minutes as f64 * 60.0)).min(1.0) as f32, 0.1),
            _ => (first, 1.0, 0.08),
        };
        let shown = match self.shown {
            Some(was) => {
                let f = follow(dt, tau);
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

/// What the engine has to provide for this.
pub fn needs(look: &Look) -> u8 {
    match look.effect.as_str() {
        "sound" => AUDIO,
        "screen" => SCREEN,
        _ => 0,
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
    /// it changed the settings itself: the window and the tray have to hear of it
    pub news: Arc<AtomicBool>,
    dark: Arc<(Mutex<bool>, Condvar)>,
}

/// Waits between tries, in seconds. With the window's page open it never waits long.
const PAUSES: [u64; 5] = [2, 5, 10, 20, 30];

impl Halo {
    pub fn start(sh: Arc<Shared>) -> Halo {
        let h = Halo { state: Arc::new(Mutex::new(State { link: "wait", ..Default::default() })), poke: Default::default(), news: Default::default(), dark: Default::default() };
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
        let (mut out, mut play, mut repair) = (Sender::default(), Play::default(), Repair::default());
        let (mut tries, mut retry) = (0usize, Instant::now());
        let (start, mut last, mut checked) = (Instant::now(), Instant::now(), Instant::now());
        let (mut ear, mut calls, mut ear_at): (Option<ble::Ear>, _, _) = (None, Calls::default(), Instant::now());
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

            // ---- the phone asks for the strip, or gives it back
            if !h.address.is_empty() && !quit && Instant::now() >= ear_at {
                ear_at = Instant::now() + Duration::from_secs(5);
                if !ear.as_ref().is_some_and(|e| e.alive()) {
                    ear = ble::Ear::new();
                }
            }
            if let Some(ours) = ear.as_ref().and_then(|e| e.take()).and_then(|s| calls.hear(s)) {
                if ours != h.link {
                    sh.change(|c| c.halo.link = ours);
                    self.news.store(true, Relaxed);
                    continue;
                }
            }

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
            let test = sh.halo_test.lock().unwrap().filter(|t| t.1 > Instant::now()).map(|t| t.0);
            let away = sh.away.load(Relaxed);
            let lit = !quit && !away && (h.on || test.is_some());
            let work = lit && (link.is_some() || viewed);
            sh.halo_needs.store(if work { needs(&h.look) } else { 0 }, Relaxed);
            if work {
                let live = sh.halo_live.lock().unwrap().clone();
                let (c, k) = play.step(&h.look, &live, cfg.gentle, dt);
                let (c, bytes) = match test {
                    Some(t) => (t, t.bytes()),
                    None => {
                        let (c, fade) = repair.step(c, &h.damage, dt);
                        (c, dim(c, h.look.bright * k * fade))
                    }
                };
                let left = play.left(&h.look);
                {
                    let mut s = self.state.lock().unwrap();
                    (s.now, s.lit, s.left) = (c.hex(), true, left.map(|l| (l / 60.0).ceil() as u32));
                    *sh.halo_now.lock().unwrap() = c;
                }
                if left == Some(0.0) && test.is_none() {
                    // Slept in. The next time it is switched on, it is a plain light.
                    sh.change(|c| {
                        c.halo.on = false;
                        c.halo.look.effect = "still".into();
                        c.halo.preset.clear();
                    });
                    self.news.store(true, Relaxed);
                    continue;
                }
                self.send(&mut link, &mut out, Goal::Show(bytes), start);
            } else {
                {
                    let mut s = self.state.lock().unwrap();
                    (s.lit, s.left) = (false, None);
                    *sh.halo_now.lock().unwrap() = BLACK;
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
        self.news.store(true, Relaxed);
    }
}

/// For the window: what never changes while the program runs.
pub fn about() -> Value {
    json!({ "ready": READY, "most": MOST_OWN })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parts(list: [&str; 3]) -> Damage {
        Damage { fix: true, parts: list.map(String::from).to_vec() }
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
    fn hears_the_phone_once_for_each_call() {
        assert_eq!(signal(b"IVYH\x01\x12\x34"), Some((true, 0x1234)));
        assert_eq!(signal(b"IVYH\x00\x00\x07"), Some((false, 7)));
        for bad in [&b""[..], b"IVYH", b"IVYH\x02\x00\x07", b"IVYX\x01\x00\x07", b"IVYH\x01\x00\x07\x00"] {
            assert_eq!(signal(bad), None);
        }
        let mut c = Calls::default();
        assert_eq!(c.hear((true, 5)), Some(false), "the phone takes it");
        assert_eq!(c.hear((true, 5)), None, "still the same call");
        assert_eq!(c.hear((false, 6)), Some(true), "and gives it back");
        assert_eq!(c.hear((true, 7)), Some(false));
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
    fn repair_mode_keeps_red_and_green_and_shows_blue_alone() {
        let d = Damage::default();
        let show = |c: C, d: &Damage| Repair::default().step(c, d, 0.025).0;
        for c in [C(1.0, 0.0, 0.0), C(1.0, 0.35, 0.0), C(1.0, 1.0, 0.0), C(0.4, 1.0, 0.0), C(0.0, 1.0, 0.0), C(0.0, 0.0, 1.0), C(0.0, 0.0, 0.3)] {
            assert_eq!(show(c, &d), c, "clean already");
        }
        assert_eq!(show(WHITE, &d), C(1.0, 1.0, 0.0), "white turns yellow");
        assert_eq!(show(C(0.0, 1.0, 1.0), &d), C(0.0, 1.0, 0.0), "cyan turns green");
        assert_eq!(show(C(1.0, 0.0, 1.0), &d), C(1.0, 0.0, 0.0), "magenta turns red");
        assert_eq!(show(C(0.4, 0.1, 1.0), &d), C(0.0, 0.0, 1.0), "purple turns blue");
        assert_eq!(show(C(0.5, 0.0, 0.4), &d), C(0.5, 0.0, 0.0), "as bright as asked for");
        // Every one alone, and a channel that is never used.
        assert_eq!(show(C(1.0, 0.35, 0.0), &parts(["mix", "alone", "alone"])), C(1.0, 0.0, 0.0));
        let no_blue = parts(["mix", "mix", "out"]);
        assert_eq!(show(C(0.0, 0.0, 1.0), &no_blue), C(0.0, 1.0, 0.0), "its neighbor");
        assert_eq!(show(C(0.0, 0.0, 1.0), &parts(["out", "out", "out"])), C(0.0, 0.0, 1.0), "never dark by mistake");
        // Switched off it changes nothing.
        assert_eq!(show(C(0.3, 0.5, 0.2), &Damage { fix: false, ..d }), C(0.3, 0.5, 0.2));
        assert_eq!(show(BLACK, &no_blue), BLACK);
    }

    #[test]
    fn repair_mode_never_mixes_what_must_not_mix() {
        // Every setting, with colors running around the wheel, also on the way from one to the next.
        let ways = ["mix", "alone", "out"];
        for n in 0..27 {
            let d = parts([ways[n % 3], ways[n / 3 % 3], ways[n / 9]]);
            let mut r = Repair::default();
            for i in 0..4000 {
                let (c, k) = r.step(hsv(i as f32 / 400.0, [1.0, 0.5, 0.05][i % 3], 1.0), &d, 0.025);
                let v = dim(c, 80.0 * k);
                let lit = v.iter().filter(|x| **x > 0).count();
                assert!((0.0..=1.0).contains(&k) && c.peak() > 0.99, "{:?}: {c:?}", d.parts);
                for (p, x) in d.parts.iter().zip(v) {
                    assert!(x == 0 || p == "mix" || lit == 1, "{:?}: {v:?}", d.parts);
                    assert!(x == 0 || p != "out" || n == 26, "{:?}: {v:?}", d.parts);
                }
            }
        }
    }

    #[test]
    fn repair_mode_changes_over_in_the_dark_and_does_not_flicker() {
        let d = Damage::default();
        let mut r = Repair::default();
        assert_eq!(r.step(C(1.0, 0.0, 0.0), &d, 0.025), (C(1.0, 0.0, 0.0), 1.0));
        let way: Vec<(C, f32)> = (0..20).map(|_| r.step(C(0.0, 0.0, 1.0), &d, 0.025)).collect();
        assert!(way.iter().any(|x| x.1 == 0.0) && way[19] == (C(0.0, 0.0, 1.0), 1.0), "{way:?}");
        // Red to yellow mixes, so there is no dip.
        let mut r = Repair::default();
        assert!((0..20).all(|i| r.step(C(1.0, i as f32 / 20.0, 0.0), &d, 0.025).1 == 1.0));
        // Two that are about even.
        let shown: Vec<C> = (0..100).map(|i| r.step(C(0.0, 0.99 + 0.01 * (i % 2) as f32, 1.0), &d, 0.025).0).collect();
        assert!(shown[20..].iter().all(|c| *c == shown[20]));
    }

    #[test]
    fn every_look_plays_without_nonsense() {
        let live = Live::default();
        for r in READY {
            let mut look = r.look();
            look.tidy();
            assert_eq!(look, r.look(), "{}: tidy as it comes", r.id);
            let mut p = Play::default();
            for _ in 0..3000 {
                let (c, k) = p.step(&look, &live, false, 0.05);
                assert!((0.0..=1.0).contains(&k) && [c.0, c.1, c.2].iter().all(|v| (0.0..=1.001).contains(v)), "{}: {c:?} {k}", r.id);
            }
        }
    }

    #[test]
    fn sleep_fades_to_nothing_in_its_time() {
        let look = Look { effect: "sleep".into(), minutes: 1.0, ..Default::default() };
        let mut p = Play::default();
        let mut was = 1.0;
        for _ in 0..1190 {
            let (_, k) = p.step(&look, &Live::default(), false, 0.05);
            assert!(k <= was);
            was = k;
        }
        assert!(was < 0.02 && p.left(&look).unwrap() > 0.0);
        for _ in 0..20 {
            p.step(&look, &Live::default(), false, 0.05);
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
            let (c, k) = p.step(&look, &Live::default(), false, 0.025);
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
        let c: crate::config::Config = serde_json::from_str(r##"{"halo":{"look":{"effect":"gone","colors":["nope","#éé00"],"bright":-5,"speed":900},"start":"x","stop":"","preset":"gone","address":"zz","mine":[{"name":"  "}],"damage":{"parts":["alone","pink"]}}}"##).unwrap();
        let h = c.tidy().halo;
        assert_eq!((h.look.effect.as_str(), h.look.colors.len(), h.look.bright, h.look.speed), ("still", 1, 1.0, 100.0));
        assert_eq!((h.start.as_str(), h.stop.as_str(), h.mine[0].name.as_str()), ("last", "off", "My look 1"));
        assert!(h.preset.is_empty() && h.address.is_empty() && h.damage.parts == ["alone", "mix", "alone"]);
        // Settings from before IVY Halo.
        let old: crate::config::Config = serde_json::from_str("{}").unwrap();
        assert!(old.halo.link && old.halo.damage.fix && old.halo.key == "Alt+H");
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
    fn nothing_else_in_the_program_touches_the_room() {
        let sh = Shared::default();
        sh.change(|c| {
            c.halo.on = false;
            c.halo.look = READY[3].look();
            // Left behind by the test version in which the room went along.
            c.sync.tweaks.entry("fire".into()).or_default().extend([("/halo/on".into(), json!(true)), ("/halo/look".into(), json!({})), ("/brightness".into(), json!(50))]);
        });
        let room = |sh: &Shared| serde_json::to_string(&sh.cfg.lock().unwrap().halo).unwrap();
        let start = room(&sh);
        for p in crate::presets::PRESETS {
            crate::presets::apply(&sh, p.id);
            crate::presets::edit(&sh, p.id, "/halo/on", json!(true));
            assert_eq!(room(&sh), start, "{}", p.id);
            crate::glow::toggle_ambience(&sh);
            assert_eq!(room(&sh), start);
            crate::glow::toggle_ambience(&sh);
        }
        crate::presets::stop(&sh);
        crate::glow::toggle_ambience(&sh);
        crate::glow::toggle_ambience(&sh);
        assert_eq!(room(&sh), start);
        // Personal places: the room keeps what it shows from one to the next.
        crate::mine::load(&sh, 0);
        crate::mine::load(&sh, 1);
        sh.change(|c| c.halo.look = READY[0].look());
        let start = room(&sh);
        crate::mine::load(&sh, 0);
        assert_eq!(room(&sh), start);
        let c = sh.cfg.lock().unwrap().clone().tidy();
        assert_eq!(c.sync.tweaks["fire"].keys().collect::<Vec<_>>(), ["/brightness"], "the old settings are cleared away");
    }
}
