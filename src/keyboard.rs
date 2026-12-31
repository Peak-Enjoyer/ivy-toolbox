//! IVY Keyboard: the light of the user's keyboard. `board.rs` knows the bytes, `remap.rs` what
//! keys do; this file knows the settings, works out a color for every key and decides what is
//! sent when.
//!
//! The effects are those of IVY Light. The keys lie in front of the monitor, so each one takes
//! the color of the place of the strip above it, fanned out from the middle of the desk. A few
//! effects are drawn for a field of keys instead: flames, rain, snow and the equalizer.
use crate::board::{self, Board, Report, KEYS, WIDE};
use crate::color::*;
use crate::config::{Config, ModeCfg};
use crate::engine::Shared;
use crate::glow;
use crate::layout::Layout;
use crate::modes::{self, def, on_chip};
use crate::output::{self, Look};
use crate::player::{Inputs, Player};
use crate::remap;
use crate::side;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

// ------------------------------------------------------------------ settings

/// Where the light of the keys comes from.
pub const SHOWS: [&str; 7] = ["light", "glow", "halo", "mouse", "effect", "keys", "own"];

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Light {
    pub on: bool,
    /// one of `SHOWS`: like the light strip, the PC, the room or the mouse; an effect; a color
    /// for every key; or what the keyboard plays by itself
    pub show: String,
    pub effect: String,
    /// settings of effects that differ from IVY Light's
    pub sets: HashMap<String, ModeCfg>,
    /// colors of single keys, and of all the others
    pub keys: BTreeMap<String, String>,
    pub base: String,
    /// 0..100
    pub bright: f32,
}
impl Default for Light {
    fn default() -> Self {
        Light { on: true, show: "light".into(), effect: "rainbow".into(), sets: HashMap::new(), keys: BTreeMap::new(), base: "#7a2cff".into(), bright: 100.0 }
    }
}
impl Light {
    pub fn tidy(&mut self) {
        if !SHOWS.contains(&self.show.as_str()) {
            self.show = "light".into();
        }
        if def(&self.effect).is_none_or(|d| on_chip(d.id) || d.id == "paint") {
            self.effect = "rainbow".into();
        }
        self.sets.retain(|id, _| def(id).is_some());
        let good = |c: &str| c.is_ascii() && from_hex(c).is_some();
        self.keys.retain(|k, c| KEYS.iter().any(|b| b.code == k) && good(c));
        // The first version began with a color far too dark for the keys.
        if !good(&self.base) || self.base == "#2a1a5e" {
            self.base = Light::default().base;
        }
        self.bright = if self.bright.is_finite() { self.bright.clamp(1.0, 100.0) } else { 100.0 };
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct KeyboardCfg {
    /// IVY Toolbox looks after the light. Off until the user says so: nothing is sent.
    pub on: bool,
    pub light: Light,
    /// what the keyboard plays by itself, also while IVY Toolbox is closed; `None` until it
    /// has been asked for the first time
    pub own: Option<Report>,
    /// keys do what the profile says
    pub remap: bool,
    pub profile: usize,
    pub profiles: Vec<remap::Profile>,
    pub by_app: bool,
    pub game: remap::Game,
}
impl Default for KeyboardCfg {
    fn default() -> Self {
        KeyboardCfg { on: false, light: Light::default(), own: None, remap: true, profile: 0, profiles: vec![remap::Profile { name: "Profile 1".into(), ..Default::default() }], by_app: false, game: Default::default() }
    }
}
impl KeyboardCfg {
    pub fn tidy(&mut self) {
        self.light.tidy();
        self.own = self.own.filter(|r| r.fits() && r.mode != board::OWN);
        if self.profiles.is_empty() {
            self.profiles.push(Default::default());
        }
        self.profiles.truncate(remap::MOST_PROFILES);
        self.profiles.iter_mut().enumerate().for_each(|(i, p)| p.tidy(i));
        self.profile = self.profile.min(self.profiles.len() - 1);
    }
}

// ------------------------------------------------------------------ colors for the keys

/// Middle of a key: from the left 0..1, from the top 0..1.
fn spot(k: &board::Key) -> (f32, f32) {
    // Enter reaches over two rows.
    let y = if k.code == "Enter" { 2.0 } else { k.row as f32 + 0.5 };
    ((k.x + k.w / 2.0) / WIDE, y / 5.0)
}

/// Where on the strip a key looks: the strip's two ends lie at the lower corners.
fn place(x: f32, y: f32) -> f32 {
    const AT: f32 = 0.6;
    let across = (x - 0.5) * WIDE / 5.0;
    let most = (0.5 * WIDE / 5.0).atan2(AT);
    (0.5 + across.atan2(1.0 + AT - y) / most / 2.0).clamp(0.0, 1.0)
}

/// Effects that look best drawn for a field of keys.
fn is_field(id: &str) -> bool {
    matches!(id, "fire" | "bassfire" | "rain" | "snow" | "eq")
}

struct Drop {
    x: f32,
    y: f32,
    speed: f32,
    col: C,
}

/// The state of an effect drawn on the keys themselves.
struct Field {
    ph: f64,
    drops: Vec<Drop>,
    bands: [f32; 24],
    beat: f32,
    rng: Rng,
}
impl Default for Field {
    fn default() -> Self {
        Field { ph: 0.0, drops: vec![], bands: [0.0; 24], beat: 0.0, rng: Rng::new(77) }
    }
}
impl Field {
    fn step(&mut self, id: &str, m: &ModeCfg, inp: &Inputs, dt: f32, out: &mut [C]) {
        let Some(d) = def(id) else { return };
        let raw = |key: &str| m.vals.get(key).copied().or_else(|| d.params.iter().find(|p| p.key == key).map(|p| p.def));
        let p = |key: &str| raw(key).unwrap_or(50.0) / 100.0;
        let mut pal: Vec<C> = m.colors.iter().filter_map(|c| from_hex(c)).collect();
        if pal.is_empty() {
            pal = d.colors.iter().filter_map(|c| from_hex(c)).collect();
        }
        let dt = dt * raw("speed").map(modes::pace).unwrap_or(1.0);
        self.ph += dt as f64;
        match id {
            "fire" | "bassfire" => {
                let tall = if id == "fire" {
                    0.35 + p("height") * 0.75
                } else {
                    let v = (inp.audio.bass * 0.8 + inp.audio.level * 0.3) * (0.6 + p("sense") * 0.9);
                    self.beat += (v - self.beat) * follow(dt, if v > self.beat { 0.02 } else { 0.22 });
                    0.15 + self.beat
                };
                for (k, a) in KEYS.iter().zip(out) {
                    let (x, y) = spot(k);
                    let up = 1.0 - y;
                    // Tongues that climb, each a little different.
                    let lick = cloud(x as f64 * 7.0, y as f64 * 1.6 + self.ph * 1.5);
                    let sway = 0.75 + 0.5 * noise(x as f64 * 3.0 + 9.0, self.ph * 0.8);
                    let heat = ((1.05 - up / (tall * sway).max(0.05)) * 0.8 + (lick - 0.4) * 0.8).clamp(0.0, 1.0);
                    let k = heat.max(0.14 * cloud(x as f64 * 9.0, self.ph * 0.4));
                    *a = ramp(&pal, k) * (k * 1.8).min(1.0);
                }
            }
            "eq" => {
                let g = 0.6 + p("sense") * 0.8;
                for (a, b) in self.bands.iter_mut().zip(&inp.audio.bands) {
                    let w = (b * g).min(1.0);
                    *a += (w - *a) * follow(dt, if w > *a { 0.01 } else { 0.13 });
                }
                let back = m.vals.get("flip").is_some_and(|v| *v > 0.5);
                for (k, a) in KEYS.iter().zip(out) {
                    let (x, y) = spot(k);
                    let u = if back { 1.0 - x } else { x };
                    let at = u * 22.99;
                    let (i, f) = (at as usize, at.fract());
                    let v = ((self.bands[i] * (1.0 - f) + self.bands[i + 1] * f - 0.2) / 0.8).clamp(0.0, 1.0);
                    let on = ((v - (1.0 - y)) * 5.0 + 0.5).clamp(0.0, 1.0);
                    *a = ramp(&pal, u) * (0.05 + p("base") * 0.3 + (0.95 - p("base") * 0.3) * on);
                }
            }
            _ => {
                let snow = id == "snow";
                let rate = if snow { 1.5 + p("rate").powi(2) * 16.0 } else { 3.0 + p("rate").powi(2) * 34.0 };
                if self.rng.chance(rate, dt) && self.drops.len() < 40 {
                    let speed = if snow { self.rng.range(0.22, 0.4) } else { self.rng.range(1.1, 1.9) };
                    self.drops.push(Drop { x: self.rng.f() * WIDE, y: -0.1, speed, col: self.rng.pick(&pal) * self.rng.range(0.55, 1.0) });
                }
                self.drops.iter_mut().for_each(|f| f.y += f.speed * dt);
                self.drops.retain(|f| f.y < 1.5);
                let back = if snow { C(0.02, 0.035, 0.07) } else { ramp(&pal, 0.0) * 0.07 };
                for (k, a) in KEYS.iter().zip(out) {
                    let y = k.row as f32 / 5.0 + 0.1;
                    *a = back;
                    for f in &self.drops {
                        let sway = if snow { ((f.y * 5.0 + f.x) as f64 + self.ph * 0.6).sin() as f32 * 0.5 } else { 0.0 };
                        let x = f.x + sway;
                        let off = (k.x - x).max(x - k.x - k.w).max(0.0);
                        // A tail above, hardly anything below.
                        let d = f.y - y;
                        let v = if d >= 0.0 { bump(d, if snow { 0.2 } else { 0.42 }) } else { bump(d, 0.13) };
                        *a = a.max(f.col * (v * bump(off, 0.55)));
                    }
                }
            }
        }
    }
}

/// Works out the colors of all keys, inside the light engine.
#[derive(Default)]
pub struct Show {
    own: Option<Player>,
    field: Field,
    screen: side::Ambient,
    /// what is shown, so another source melts in
    of: String,
    old: Vec<C>,
    fade: f32,
    /// the light being switched on or off
    master: f32,
    seed: u64,
    t: f64,
    pub out: Vec<C>,
}

/// What stands behind a source: which effect, and its settings.
enum From<'a> {
    Effect(&'a str, ModeCfg),
    Screen,
    /// The strip's or the PC's own picture of this moment
    Picture(bool),
    /// one color for everything, such as a temperature
    Plain,
    Dark,
}

fn settings(c: &Config, id: &str) -> ModeCfg {
    c.keyboard.light.sets.get(id).or_else(|| c.modes.get(id)).cloned().unwrap_or_default()
}

fn source(c: &Config) -> From<'_> {
    let l = &c.keyboard.light;
    let effect = |id: &'_ str, m: ModeCfg| if id == glow::AMBIENCE { From::Screen } else if is_field(id) { From::Effect(def(id).map_or("fire", |d| d.id), m) } else { From::Picture(true) };
    match l.show.as_str() {
        "effect" if l.effect == glow::AMBIENCE => From::Screen,
        "effect" => From::Effect(&l.effect, settings(c, &l.effect)),
        "light" if !c.on => From::Dark,
        "light" => effect(&c.mode, c.modes.get(&c.mode).cloned().unwrap_or_default()),
        "glow" if !c.glow.on => From::Dark,
        "glow" => {
            let id = glow::plays(c);
            if id == "load" && c.glow.load.look != "strip" {
                return From::Plain;
            }
            match effect(id, if glow::follows_strip(c) { None } else { c.glow.modes.get(id) }.or_else(|| c.modes.get(id)).cloned().unwrap_or_default()) {
                From::Picture(_) => From::Picture(false),
                x => x,
            }
        }
        "halo" if !(c.halo.link && c.halo.on) => From::Dark,
        _ => From::Plain,
    }
}

impl Show {
    /// After any change of the settings.
    pub fn tune(&mut self, c: &Config) {
        self.screen.forget();
        let l = &c.keyboard.light;
        // Colors of single keys being picked should show at once; another source melts in.
        let of = format!("{} {}", l.show, match l.show.as_str() { "effect" => &l.effect, "light" => &c.mode, "glow" => glow::plays(c), _ => "" });
        if of != self.of {
            (self.of, self.old, self.fade) = (of, self.out.clone(), 0.0);
            self.field = Field::default();
        }
        match source(c) {
            From::Effect(id, m) if !is_field(id) => {
                let p = match self.own.take() {
                    Some(mut p) if p.def.id == id => {
                        p.vals = m.vals;
                        p.set_colors(&m.colors);
                        p
                    }
                    _ => {
                        self.seed += 1;
                        Player::new(def(id).unwrap_or(&modes::MODES[0]), m.vals, &m.colors, 400 + self.seed)
                    }
                };
                self.own = Some(p);
            }
            _ => self.own = None,
        }
    }

    /// What has to be measured or listened to.
    pub fn needs(&self, c: &Config) -> u8 {
        match source(c) {
            From::Effect(id, m) => def(id).map_or(0, |d| modes::needs(d, &m.vals)),
            From::Screen => modes::SCREEN,
            From::Plain if c.keyboard.light.show == "glow" => glow::reading_needs(glow::cooler_reading(c)),
            _ => 0,
        }
    }

    /// `strip` and `pc`: their pictures now, as far as they are lit. `room` and `mouse`: colors.
    #[allow(clippy::too_many_arguments)]
    pub fn step(&mut self, c: &Config, lay: &Layout, strip: &[C], pc: &[C], room: C, mouse: &[C], inp: &Inputs, dt: f32, lit: bool) {
        let l = &c.keyboard.light;
        let goal = if lit && l.on { 1.0 } else { 0.0 };
        self.master = if self.master < goal { (self.master + dt / 0.4).min(goal) } else { (self.master - dt / 0.4).max(goal) };
        self.t += dt as f64;
        let mut now = vec![BLACK; KEYS.len()];
        let fan = |picture: &[C], now: &mut [C]| {
            for (k, a) in KEYS.iter().zip(now) {
                let (x, y) = spot(k);
                *a = glow::sample(picture, place(x, y));
            }
        };
        match source(c) {
            From::Dark => {}
            From::Effect(id, m) if is_field(id) => self.field.step(id, &m, inp, dt, &mut now),
            From::Effect(..) => {
                if let Some(p) = &mut self.own {
                    p.step(lay, inp, dt);
                    fan(&p.out, &mut now);
                }
            }
            From::Screen => {
                let spread = c.side.spread / 100.0;
                let points = || KEYS.iter().map(|k| { let (x, y) = spot(k); glow::screen_place("picture", spread, lay.aspect, (x, y)) }).collect();
                self.screen.step(&inp.screen, lay.aspect, points, c.side.vivid, c.side.smooth, dt);
                now.iter_mut().zip(&self.screen.soft).for_each(|(a, b)| *a = *b);
            }
            From::Picture(strips) => {
                // What the light's own chip plays cannot be seen from here: a rainbow stands for it.
                if strips && on_chip(&c.mode) {
                    KEYS.iter().zip(&mut now).for_each(|(k, a)| *a = hsv((spot(k).0 as f64 - self.t * 0.12).rem_euclid(1.0) as f32, 1.0, 1.0));
                } else {
                    fan(if strips { strip } else { pc }, &mut now);
                }
            }
            From::Plain => match l.show.as_str() {
                "keys" => {
                    let base = from_hex(&l.base).unwrap_or(BLACK);
                    KEYS.iter().zip(&mut now).for_each(|(k, a)| *a = l.keys.get(k.code).and_then(|c| from_hex(c)).unwrap_or(base));
                }
                "halo" => now.fill(room),
                "mouse" => KEYS.iter().zip(&mut now).for_each(|(k, a)| *a = ramp(mouse, spot(k).0)),
                "glow" => now.fill(match glow::reading_level(c, glow::cooler_reading(c), inp) {
                    Some(v) => ramp(&glow::gauge_scale(c), v),
                    None => C(0.05, 0.07, 0.14),
                }),
                _ => {}
            },
        }
        self.fade = (self.fade + dt / 0.4).min(1.0);
        if self.fade < 1.0 && self.old.len() == now.len() {
            let k = ease(self.fade);
            now.iter_mut().zip(&self.old).for_each(|(a, o)| *a = mix(*o, *a, k));
        }
        // The keyboard takes nine pictures a second. What happens in between is not lost but
        // blended in, which looks smoother than single steps.
        let k = follow(dt, 0.12);
        if self.out.len() != now.len() {
            self.out = vec![BLACK; now.len()];
        }
        self.out.iter_mut().zip(&now).for_each(|(a, b)| *a = *a * (1.0 - k) + b.clamp() * k);
    }

    /// How bright it is altogether, 0..1.
    fn level(&self, c: &Config) -> f32 {
        ease(self.master) * c.keyboard.light.bright / 100.0
    }

    /// As the keyboard is to be told. Its lamps are far brighter in the middle of their range
    /// than a monitor, which the curve makes up for.
    pub fn wire(&self, c: &Config) -> Vec<[u8; 3]> {
        // Steeper, and dark colors fall apart into single dots of red, green or blue.
        let gamma = 1.5;
        let look = Look { brightness: 1.0, gamma, cal: [1.0; 3], limit: false, wire: output::wire("RGB") };
        let v = self.level(c);
        self.out.iter().map(|c| output::lamp(*c * v, &look)).collect()
    }

    /// As it looks, for the picture in the window.
    pub fn preview(&self, c: &Config) -> Vec<u8> {
        let v = self.level(c);
        self.out.iter().flat_map(|c| (*c * v).bytes()).collect()
    }
}

/// What the page has to know about the keyboard and never changes.
pub fn about() -> serde_json::Value {
    use serde_json::json;
    json!({ "keys": KEYS.iter().map(|k| json!([k.code, k.row, k.x, k.w])).collect::<Vec<_>>(), "wide": WIDE, "layers": remap::LAYERS, "profiles": remap::MOST_PROFILES })
}

// ------------------------------------------------------------------ to the keyboard

#[derive(Default)]
pub struct Slot {
    frame: Option<Vec<[u8; 3]>>,
    seq: u64,
    stop: bool,
    done: bool,
}
/// The newest picture on its way from the light engine to the keyboard.
#[derive(Default)]
pub struct Frames(Mutex<Slot>, Condvar);
impl Frames {
    pub fn put(&self, f: Vec<[u8; 3]>) {
        let mut s = self.0.lock().unwrap();
        if s.frame.as_ref() != Some(&f) {
            s.frame = Some(f);
            s.seq += 1;
            self.1.notify_all();
        }
    }
    /// The keyboard's own light back on, then done.
    pub fn stop(&self) {
        let mut s = self.0.lock().unwrap();
        s.stop = true;
        self.1.notify_all();
        let _ = self.1.wait_timeout_while(s, Duration::from_millis(700), |s| !s.done);
    }
}

#[derive(Clone, Default, PartialEq, Serialize)]
pub struct State {
    /// on its cable
    pub found: bool,
    /// its receiver is plugged in, so it is used without the cable
    pub wireless: bool,
    /// what it said about its own light last
    pub own: Option<Report>,
    /// the light was changed with the Fn keys, so it is left alone
    pub by_hand: bool,
    /// changed keys, layers and game mode
    pub keys: remap::State,
}

const RECEIVER: &str = "vid_25a7&pid_fa70";

/// A stand-in for the tests: pictures and reports it was sent.
#[cfg(test)]
pub static STAND_IN: Mutex<Option<(Report, Vec<String>)>> = Mutex::new(None);

enum Dev {
    #[cfg_attr(test, allow(dead_code))]
    Real(Board),
    #[cfg(test)]
    Stand,
}
impl Dev {
    fn connect() -> Option<Dev> {
        #[cfg(test)]
        return STAND_IN.lock().unwrap().is_some().then_some(Dev::Stand);
        #[cfg(not(test))]
        Board::connect().map(Dev::Real)
    }
    fn light(&self) -> Option<Report> {
        match self {
            Dev::Real(b) => b.light(),
            #[cfg(test)]
            Dev::Stand => STAND_IN.lock().unwrap().as_ref().map(|s| s.0),
        }
    }
    fn set(&self, r: Report) -> bool {
        match self {
            Dev::Real(b) => b.set_light(r),
            #[cfg(test)]
            Dev::Stand => STAND_IN.lock().unwrap().as_mut().is_some_and(|s| {
                s.0 = r;
                s.1.push(format!("{} {} {} {}", r.mode, r.palette, r.slow, r.bright));
                true
            }),
        }
    }
    fn paint(&self, f: &[[u8; 3]]) -> bool {
        match self {
            Dev::Real(b) => b.paint(f),
            #[cfg(test)]
            Dev::Stand => {
                static LAST: Mutex<Option<Instant>> = Mutex::new(None);
                let early = LAST.lock().unwrap().is_some_and(|t| t.elapsed() < Duration::from_millis(50));
                std::thread::sleep(Duration::from_millis(52));
                *LAST.lock().unwrap() = Some(Instant::now());
                STAND_IN.lock().unwrap().as_mut().is_some_and(|s| {
                    if early {
                        s.1.push("too early".into());
                    }
                    s.1.push(format!("keys {:?}", f[0]));
                    true
                })
            }
        }
    }
}

/// Looks after the keyboard's light. Asleep while there is nothing to do.
pub fn tend(sh: Arc<Shared>, state: Arc<Mutex<State>>, news: Arc<AtomicBool>) {
    /// a slider someone may still be moving; its own settings go into the keyboard's memory
    const SETTLED: Duration = Duration::from_millis(500);
    const CHECK: Duration = Duration::from_millis(2500);
    /// what the notes about this keyboard ask for after every picture, and a little more
    const REST: Duration = Duration::from_millis(60);
    let (mut painted, mut sure) = (Instant::now(), true);
    let mut dev: Option<Dev> = None;
    let mut searched: Option<Instant> = None;
    // the last report sent, and when; the picture it has
    let (mut set, mut set_at): (Option<Report>, Instant) = (None, Instant::now());
    let mut sent: Option<Vec<[u8; 3]>> = None;
    let (mut checked, mut odd) = (Instant::now(), 0);
    let (mut seq, mut rev) = (0u64, u64::MAX);
    let mut cfg = KeyboardCfg::default();
    let mut changed_at = Instant::now();
    let mut by_hand = false;
    loop {
        // It works through a picture after it has got it, reds first and from the left. Another
        // one during that time leaves it with pieces of both.
        std::thread::sleep(REST.saturating_sub(painted.elapsed()));
        let (frame, stop) = {
            let g = sh.board.0.lock().unwrap();
            let (g, _) = sh.board.1.wait_timeout_while(g, Duration::from_millis(250), |s| s.seq == seq && !s.stop).unwrap();
            seq = g.seq;
            (g.frame.clone(), g.stop)
        };
        if stop {
            if let (Some(d), Some(own), true) = (&dev, cfg.own, cfg.on && !by_hand) {
                d.set(own);
            }
            sh.board.0.lock().unwrap().done = true;
            sh.board.1.notify_all();
            return;
        }
        let r = sh.rev.load(Relaxed);
        if r != rev {
            rev = r;
            let new = sh.cfg.lock().unwrap().keyboard.clone();
            if (new.on, &new.light, new.own) != (cfg.on, &cfg.light, cfg.own) {
                changed_at = Instant::now();
                // Whoever sets something here wants to see it.
                by_hand = false;
            }
            cfg = new;
        }
        if sh.board_again.swap(false, Relaxed) {
            (by_hand, set, sent, odd) = (false, None, None, 0);
        }
        let viewed = sh.board_view.load(Relaxed);
        if !cfg.on && !viewed {
            // The keyboard gets its own light back when it is let go of.
            if let (Some(d), Some(own), Some(board::OWN)) = (&dev, cfg.own, set.map(|s| s.mode)) {
                d.set(own);
            }
            (dev, set, sent) = (None, None, None);
            sh.board_want.store(false, Relaxed);
            std::thread::sleep(Duration::from_millis(250));
            continue;
        }
        if dev.is_none() && searched.is_none_or(|t| t.elapsed() > Duration::from_secs(if viewed { 2 } else { 8 })) {
            searched = Some(Instant::now());
            dev = Dev::connect();
            (set, sent, by_hand, checked, odd) = (None, None, false, Instant::now(), 0);
            let wireless = dev.is_none() && !crate::mouse::channels(RECEIVER).is_empty();
            let own = dev.as_ref().and_then(|d| d.light());
            // What it played before anybody touched it is what it goes back to.
            if let Some(o) = own.filter(|o| cfg.own.is_none() && o.mode != board::OWN) {
                sh.change(|c| c.keyboard.own = Some(o));
                cfg.own = Some(o);
                news.store(true, Relaxed);
            }
            let mut st = state.lock().unwrap();
            (st.found, st.wireless, st.own, st.by_hand) = (dev.is_some(), wireless, own.or(st.own), false);
        }
        let live = cfg.on && cfg.light.show != "own" && !by_hand;
        // The window draws the keys also while no keyboard is there.
        sh.board_want.store(live && dev.is_some() || viewed && cfg.light.show != "own", Relaxed);
        let Some(d) = &dev else { continue };
        let mut ok = true;
        if live {
            // The last picture goes out twice: it stays, so it has to be right.
            if let Some(f) = frame.filter(|f| sent.as_ref() != Some(f) || !sure && painted.elapsed() > REST * 3) {
                sure = sent.as_ref() == Some(&f);
                ok = d.paint(&f);
                (sent, painted) = (Some(f), Instant::now());
            }
            if ok && sent.is_some() && set.is_none_or(|s| s.mode != board::OWN) {
                std::thread::sleep(Duration::from_millis(50));
                let now = d.light().unwrap_or_default();
                let r = Report { mode: board::OWN, bright: 5, ..now };
                ok = d.set(r);
                (set, set_at, sure) = (Some(r), Instant::now(), false);
                painted = Instant::now();
            }
        } else if cfg.on && !by_hand {
            let own = cfg.own.map(|o| if cfg.light.on { o } else { Report { mode: 0, ..o } });
            if let Some(own) = own.filter(|o| set != Some(*o) && changed_at.elapsed() > SETTLED) {
                ok = d.set(own);
                (set, set_at, sent) = (Some(own), Instant::now(), None);
            }
        }
        // Somebody may use the Fn keys. The keyboard answers a little late, so it has to say
        // the same twice.
        if ok && checked.elapsed() > CHECK && set_at.elapsed() > CHECK {
            checked = Instant::now();
            match d.light() {
                None => ok = false,
                Some(now) => {
                    // While its keys are colored from here, brighter and darker by hand is fine.
                    let other = cfg.on && set.is_some_and(|s| if live { now.mode != board::OWN } else { s != now });
                    odd = if other { odd + 1 } else { 0 };
                    if odd == 2 {
                        odd = 0;
                        if live {
                            by_hand = true;
                        } else if now.mode != board::OWN {
                            if cfg.light.on {
                                sh.change(|c| c.keyboard.own = Some(now));
                                cfg.own = Some(now);
                            }
                            news.store(true, Relaxed);
                        }
                        set = Some(now);
                    }
                    let mut st = state.lock().unwrap();
                    (st.own, st.by_hand) = (Some(now), by_hand);
                }
            }
        }
        if !ok {
            dev = None;
            searched = None;
            state.lock().unwrap().found = false;
        } else {
            let mut st = state.lock().unwrap();
            st.by_hand = by_hand;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn step(c: &Config, show: &mut Show, n: usize, strip: &[C]) {
        let (lay, _) = crate::engine::layout(c);
        show.tune(c);
        for k in 0..n {
            show.step(c, &lay, strip, strip, C(1.0, 0.0, 0.0), &[C(0.0, 0.0, 1.0)], &crate::player::demo_inputs(k as f64 / 60.0, &[]), 1.0 / 60.0, true);
        }
    }

    #[test]
    fn keys_look_at_the_strip_above_them() {
        let at = |code: &str| { let (x, y) = spot(KEYS.iter().find(|k| k.code == code).unwrap()); place(x, y) };
        assert!(at("ControlLeft") < 0.05 && at("ArrowRight") > 0.95);
        assert!((at("KeyY") - 0.5).abs() < 0.08);
        assert!(at("ControlLeft") < at("Escape") && at("Escape") < at("Digit5") && at("Digit9") < at("Backquote") && at("Backquote") < at("ArrowRight"));
    }

    /// Every effect, on the keys, with every slider at its end: colors, and no nonsense.
    #[test]
    fn every_effect_fits_the_keys() {
        for d in modes::MODES.iter().filter(|d| !on_chip(d.id)) {
            for end in 0..2 {
                let mut c = Config::default();
                c.keyboard.light = Light { show: "effect".into(), effect: d.id.into(), ..Default::default() };
                let vals = d.params.iter().map(|p| (p.key.to_string(), match p.kind { modes::Kind::Slider => end as f32 * 100.0, modes::Kind::Toggle => end as f32, modes::Kind::Range(a, b) => if end == 0 { a as f32 } else { b as f32 }, modes::Kind::Choice(l) => if end == 0 { 0.0 } else { l.len() as f32 - 1.0 } })).collect();
                c.keyboard.light.sets.insert(d.id.into(), ModeCfg { vals, colors: vec![] });
                let mut show = Show::default();
                step(&c, &mut show, 90, &[]);
                assert_eq!(show.out.len(), 69);
                assert!(show.out.iter().all(|c| [c.0, c.1, c.2].iter().all(|v| (0.0..=1.0).contains(v))), "{}", d.id);
                assert!(show.wire(&c).len() == 69 && show.preview(&c).len() == 69 * 3);
            }
        }
    }

    /// Every effect that needs nothing from outside lights the keys.
    #[test]
    fn no_effect_stays_dark() {
        for d in modes::MODES.iter().filter(|d| !on_chip(d.id) && d.id != "paint" && d.needs & modes::AUDIO == 0) {
            let mut c = Config::default();
            c.keyboard.light = Light { show: "effect".into(), effect: d.id.into(), ..Default::default() };
            // The strip does something else, or is off.
            c.on = false;
            let (mut show, mut most) = (Show::default(), 0u8);
            for _ in 0..8 {
                step(&c, &mut show, 30, &[]);
                most = most.max(show.wire(&c).into_iter().flatten().max().unwrap_or(0));
            }
            assert!(most > 40, "{}: {most}", d.id);
        }
    }

    #[test]
    fn what_it_follows() {
        let red = vec![C(1.0, 0.0, 0.0); 71];
        let mut c = Config::default();
        c.mode = "solid".into();
        let mut show = Show::default();
        let near = |a: C, b: [f32; 3]| (a.0 - b[0]).abs() < 0.03 && (a.1 - b[1]).abs() < 0.03 && (a.2 - b[2]).abs() < 0.03;
        step(&c, &mut show, 60, &red);
        assert!(show.out.iter().all(|c| near(*c, [1.0, 0.0, 0.0])));
        c.on = false;
        step(&c, &mut show, 60, &red);
        assert!(show.out.iter().all(|c| near(*c, [0.0, 0.0, 0.0])), "the strip is off, so are the keys");
        c.keyboard.light.show = "mouse".into();
        step(&c, &mut show, 60, &red);
        assert!(show.out.iter().all(|c| near(*c, [0.0, 0.0, 1.0])));
        c.keyboard.light = Light { show: "keys".into(), base: "#00ff00".into(), keys: BTreeMap::from([("KeyW".to_string(), "#ff0000".to_string())]), ..Default::default() };
        step(&c, &mut show, 60, &red);
        let w = KEYS.iter().position(|k| k.code == "KeyW").unwrap();
        assert!(near(show.out[w], [1.0, 0.0, 0.0]) && near(show.out[0], [0.0, 1.0, 0.0]));
        // Half as bright, and off.
        c.keyboard.light.bright = 50.0;
        assert!((126..=128).contains(&show.preview(&c)[1]));
        c.keyboard.light.on = false;
        step(&c, &mut show, 60, &red);
        assert!(show.wire(&c).iter().all(|k| *k == [0; 3]));
    }

    #[test]
    fn flames_rise_from_below_and_drops_fall() {
        let mut c = Config::default();
        c.keyboard.light = Light { show: "effect".into(), effect: "fire".into(), ..Default::default() };
        let mut show = Show::default();
        let (mut low, mut high) = (0.0, 0.0);
        for _ in 0..40 {
            step(&c, &mut show, 10, &[]);
            low += show.out.iter().zip(KEYS).filter(|(_, k)| k.row == 4).map(|(c, _)| c.luma()).sum::<f32>() / 10.0;
            high += show.out.iter().zip(KEYS).filter(|(_, k)| k.row == 0).map(|(c, _)| c.luma()).sum::<f32>() / 15.0;
        }
        assert!(low > high * 2.0, "{low} {high}");
    }

    /// The whole way with a stand-in for the keyboard: nothing is sent before the user says so,
    /// its own light is remembered, colors come, and at the end everything is as it was.
    #[test]
    fn the_keyboard_is_left_as_it_was_found() {
        let first = Report { mode: 11, palette: 1, slow: 3, bright: 5 };
        *STAND_IN.lock().unwrap() = Some((first, vec![]));
        let sh = Arc::new(Shared::default());
        let (state, news): (Arc<Mutex<State>>, Arc<AtomicBool>) = Default::default();
        let t = { let (a, b, c) = (sh.clone(), state.clone(), news.clone()); std::thread::spawn(move || tend(a, b, c)) };
        let log = || STAND_IN.lock().unwrap().as_ref().unwrap().1.clone();
        let wait = |what: &str, ok: &dyn Fn() -> bool| {
            let t = Instant::now();
            while !ok() {
                assert!(t.elapsed() < Duration::from_secs(12), "{what}: {:?}", log());
                std::thread::sleep(Duration::from_millis(20));
            }
        };
        // Only looked at.
        sh.board_view.store(true, Relaxed);
        wait("found", &|| state.lock().unwrap().found);
        wait("its light is remembered", &|| sh.cfg.lock().unwrap().keyboard.own == Some(first));
        std::thread::sleep(Duration::from_millis(400));
        assert!(log().is_empty(), "{:?}", log());
        // Switched on: the picture first, then the mode that shows it.
        sh.change(|c| c.keyboard.on = true);
        sh.board.put(vec![[7, 8, 9]; 69]);
        wait("colors", &|| log().len() >= 2);
        assert_eq!(log()[..2], ["keys [7, 8, 9]".to_string(), "19 1 3 5".into()]);
        for k in 0..20u8 {
            sh.board.put(vec![[k, 0, 0]; 69]);
            std::thread::sleep(Duration::from_millis(17));
        }
        wait("the last picture", &|| log().last().is_some_and(|l| l == "keys [19, 0, 0]"));
        assert_eq!(log().iter().filter(|l| !l.starts_with("keys")).count(), 1, "its memory is written once, and no picture comes too early: {:?}", log());
        let same = || log().iter().filter(|l| *l == "keys [19, 0, 0]").count();
        wait("the last one twice", &|| same() == 2);
        std::thread::sleep(Duration::from_millis(500));
        assert_eq!(same(), 2);
        // Somebody turns the light off with the Fn keys: left alone until something is set here.
        STAND_IN.lock().unwrap().as_mut().unwrap().0.mode = 0;
        wait("by hand", &|| state.lock().unwrap().by_hand);
        let n = log().len();
        sh.board.put(vec![[1, 2, 3]; 69]);
        std::thread::sleep(Duration::from_millis(300));
        assert_eq!(log().len(), n);
        sh.change(|c| c.keyboard.light.bright = 60.0);
        wait("back", &|| STAND_IN.lock().unwrap().as_ref().unwrap().0.mode == board::OWN);
        // Its own effect instead, and the way it is left at the end.
        sh.change(|c| c.keyboard.light.show = "own".into());
        wait("its own", &|| STAND_IN.lock().unwrap().as_ref().unwrap().0 == first);
        sh.change(|c| c.keyboard.light.show = "light".into());
        sh.board.put(vec![[4, 4, 4]; 69]);
        wait("colors again", &|| STAND_IN.lock().unwrap().as_ref().unwrap().0.mode == board::OWN);
        sh.board.stop();
        t.join().unwrap();
        assert_eq!(STAND_IN.lock().unwrap().take().unwrap().0, first);
    }
}
