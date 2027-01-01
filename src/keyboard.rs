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
    /// Colors move. The keyboard blinks with every picture it gets, so this flickers.
    pub moving: bool,
}
impl Default for Light {
    fn default() -> Self {
        Light { on: true, show: "light".into(), effect: "rainbow".into(), sets: HashMap::new(), keys: BTreeMap::new(), base: "#7a2cff".into(), bright: 100.0, moving: false }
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
    /// IVY Keyboard is there at all. Off until the user switches it on in the settings: then it is not
    /// in the menu, nothing listens to keys and nothing talks to the keyboard.
    pub active: bool,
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
        KeyboardCfg { active: false, on: false, light: Light::default(), own: None, remap: true, profile: 0, profiles: vec![remap::Profile { name: "Profile 1".into(), ..Default::default() }], by_app: false, game: Default::default() }
    }
}
impl KeyboardCfg {
    pub fn tidy(&mut self) {
        self.light.tidy();
        self.own = self.own.filter(|r| r.fits() && r.mode != board::OWN).map(|mut r| {
            r.group = r.group.max(1);
            // From before colors were known: black would be no light at all.
            if r.color == [0; 3] {
                (r.color, r.multi) = ([122, 44, 255], r.multi || r.mode != 15);
            }
            r
        });
        // Every picture may go into memory that wears out, so there is no stream of them.
        self.light.moving = false;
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
    /// everything a still picture depends on, whether that is new, and how old the picture is
    stamp: String,
    new: bool,
    age: f32,
    pub out: Vec<C>,
}

/// While the keys stand still, colors that depend on the screen or the heat go along this
/// often (seconds), and only if they changed clearly.
const STILL: f32 = 10.0;

/// The effect behind what the keys follow, with its settings; `None` = no effect.
fn effect_of(c: &Config) -> Option<(&str, ModeCfg)> {
    let l = &c.keyboard.light;
    match l.show.as_str() {
        "effect" => Some((&l.effect, settings(c, &l.effect))),
        "light" => Some((&c.mode, c.modes.get(&c.mode).cloned().unwrap_or_default())),
        "glow" => {
            let id = glow::plays(c);
            Some((id, if glow::follows_strip(c) { None } else { c.glow.modes.get(id) }.or_else(|| c.modes.get(id)).cloned().unwrap_or_default()))
        }
        _ => None,
    }
}

/// A still picture of an effect: its colors from one side to the other, flames from below. `None`
/// when they are not known beforehand.
fn still(c: &Config) -> Option<Vec<C>> {
    let (id, m) = effect_of(c)?;
    let d = def(id)?;
    if crate::gear::is_live(d, &m) {
        return None;
    }
    let upwards = matches!(id, "fire" | "bassfire");
    let bright = |c: C| c * (1.0 / c.peak().max(0.01));
    let list: Vec<C> = match crate::gear::typical(id, &m) {
        crate::gear::Follow::Colors(p, one) => {
            // Nearly black ones are the background of an effect, not a color of its own.
            let p: Vec<C> = p.into_iter().filter(|c| c.peak() > 0.25).map(bright).collect();
            if p.is_empty() { vec![bright(one)] } else { p }
        }
        _ => (0..7).map(|k| hsv(k as f32 / 7.0, 1.0, 1.0)).collect(),
    };
    Some(KEYS.iter().map(|k| { let (x, y) = spot(k); bright(ramp(&list, if upwards { y } else { x })) }).collect())
}

/// The keys follow an effect whose colors are known beforehand.
fn known(c: &Config) -> bool {
    effect_of(c).is_some_and(|(id, m)| def(id).is_some_and(|d| !crate::gear::is_live(d, &m)))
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
    // Music in the colors of the screen: the keys cannot dance, so they show the colors.
    let screen = |id: &str, m: &ModeCfg| id == glow::AMBIENCE || modes::mixes(id, m);
    let effect = |id: &'_ str, m: ModeCfg| if screen(id, &m) { From::Screen } else if is_field(id) { From::Effect(def(id).map_or("fire", |d| d.id), m) } else { From::Picture(true) };
    match l.show.as_str() {
        "effect" if screen(&l.effect, &settings(c, &l.effect)) => From::Screen,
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
        // Whatever changes the picture, but not how bright it is.
        let look = Light { bright: 0.0, ..l.clone() };
        let stamp = serde_json::to_string(&(&look, &effect_of(c), c.on, c.glow.on, &c.halo.look, c.halo.on)).unwrap_or_default();
        self.new |= stamp != self.stamp;
        self.stamp = stamp;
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
                        p.tune(m, None);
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
        if !c.keyboard.light.moving && known(c) {
            return 0;
        }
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
        if !l.moving {
            return self.stand(c, lay, strip, pc, room, mouse, inp, dt, lit);
        }
        let goal = if lit && l.on { 1.0 } else { 0.0 };
        self.master = if self.master < goal { (self.master + dt / 0.4).min(goal) } else { (self.master - dt / 0.4).max(goal) };
        let now = self.picture(c, lay, strip, pc, room, mouse, inp, dt);
        self.fade = (self.fade + dt / 0.4).min(1.0);
        let mut now = now;
        if self.fade < 1.0 && self.old.len() == now.len() {
            let k = ease(self.fade);
            now.iter_mut().zip(&self.old).for_each(|(a, o)| *a = mix(*o, *a, k));
        }
        // Three pictures a second, softly blended: of all ways to move, the user liked this one best.
        let k = follow(dt, 0.5);
        if self.out.len() != now.len() {
            self.out = vec![BLACK; now.len()];
        }
        self.out.iter_mut().zip(&now).for_each(|(a, b)| *a = *a * (1.0 - k) + b.clamp() * k);
    }

    /// The keys stand still: another picture only when something else is to be shown.
    #[allow(clippy::too_many_arguments)]
    fn stand(&mut self, c: &Config, lay: &Layout, strip: &[C], pc: &[C], room: C, mouse: &[C], inp: &Inputs, dt: f32, lit: bool) {
        self.age += dt;
        let on = lit && c.keyboard.light.on;
        self.new |= on != (self.master > 0.0) || self.out.len() != KEYS.len();
        self.master = if on { 1.0 } else { 0.0 };
        let dark = matches!(source(c), From::Dark);
        if let Some(p) = if dark { Some(vec![BLACK; KEYS.len()]) } else { still(c).filter(|_| self.new) } {
            if self.new {
                (self.out, self.new, self.age) = (p, false, 0.0);
            }
            return;
        }
        if known(c) {
            return;
        }
        // What cannot be known beforehand is watched. Half a second is enough for it to arrive.
        let now: Vec<C> = self.picture(c, lay, strip, pc, room, mouse, inp, dt).iter().map(|c| c.clamp()).collect();
        let far = |by: f32| self.out.iter().zip(&now).any(|(a, b)| (a.0 - b.0).abs().max((a.1 - b.1).abs()).max((a.2 - b.2).abs()) > by);
        let at_once = matches!(c.keyboard.light.show.as_str(), "keys" | "mouse");
        if self.out.len() != now.len() || at_once && (self.new || far(0.02)) || self.new && self.age > 0.5 || far(0.2) && self.age > STILL {
            (self.out, self.age) = (now, 0.0);
            // The first look may have come before the colors did.
            self.new = false;
        }
    }

    /// The colors of this moment, as they are.
    #[allow(clippy::too_many_arguments)]
    fn picture(&mut self, c: &Config, lay: &Layout, strip: &[C], pc: &[C], room: C, mouse: &[C], inp: &Inputs, dt: f32) -> Vec<C> {
        let l = &c.keyboard.light;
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
        now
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
    json!({ "keys": KEYS.iter().map(|k| json!([k.code, k.row, k.x, k.w])).collect::<Vec<_>>(), "wide": WIDE, "layers": remap::LAYERS, "effects": board::EFFECTS, "profiles": remap::MOST_PROFILES })
}

// ------------------------------------------------------------------ to the keyboard

#[derive(Default)]
pub struct Slot {
    frame: Option<Vec<[u8; 3]>>,
    seq: u64,
    stop: bool,
    done: bool,
    /// goes up when the part is switched on or off
    poke: u64,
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
    /// IVY Keyboard was switched on or off.
    pub fn wake(&self) {
        self.0.lock().unwrap().poke += 1;
        self.1.notify_all();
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
    /// what it said about its own light last
    pub own: Option<Report>,
    /// the light was changed with the Fn keys, so it is left alone
    pub by_hand: bool,
    /// changed keys, layers and game mode
    pub keys: remap::State,
}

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
                // Like the real one: another effect comes with the colors it had last time.
                s.0 = if r.mode == s.0.mode { r } else { Report { mode: r.mode, bright: r.bright, slow: 1, ..Default::default() } };
                s.1.push(format!("{} {} {}", r.mode, r.slow, r.bright));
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
    let mut waits: (Option<Vec<[u8; 3]>>, Instant) = (None, Instant::now());
    let mut dev: Option<Dev> = None;
    let mut searched: Option<Instant> = None;
    // the last report sent, and when; the picture it has
    let (mut set, mut set_at): (Option<Report>, Instant) = (None, Instant::now());
    let mut sent: Option<Vec<[u8; 3]>> = None;
    // The keyboard has said once that it took over the last report, and how often it was asked to.
    let (mut agreed, mut tries) = (false, 0);
    let (mut checked, mut odd) = (Instant::now(), 0);
    let (mut seq, mut rev) = (0u64, u64::MAX);
    let mut cfg = KeyboardCfg::default();
    let mut changed_at = Instant::now();
    let mut by_hand = false;
    let mut poke = 0u64;
    loop {
        // It works through a picture after it has got it, reds first and from the left. Another
        // one during that time leaves it with pieces of both.
        let rest = if cfg.light.moving && cfg.light.show != "keys" { REST * 5 } else { REST };
        std::thread::sleep(rest.saturating_sub(painted.elapsed()));
        let (frame, stop) = {
            let g = sh.board.0.lock().unwrap();
            let (g, _) = sh.board.1.wait_timeout_while(g, Duration::from_millis(250), |s| s.seq == seq && !s.stop).unwrap();
            seq = g.seq;
            (g.frame.clone(), g.stop)
        };
        if stop {
            if let (Some(d), Some(own), true) = (&dev, cfg.own, cfg.on && !by_hand) {
                d.set(own);
                // See below: the first one may only bring the effect.
                std::thread::sleep(Duration::from_millis(80));
                if d.light() != Some(own) {
                    d.set(own);
                }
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
        if !cfg.active {
            // The keyboard gets its own light back when it is let go of.
            if let (Some(d), Some(own), Some(board::OWN)) = (&dev, cfg.own, set.map(|s| s.mode)) {
                d.set(own);
            }
            (dev, set, sent) = (None, None, None);
            sh.board_want.store(false, Relaxed);
            sh.board_found.store(false, Relaxed);
            state.lock().unwrap().found = false;
            // Wakes up when a setting changes or the program ends, not before.
            let g = sh.board.0.lock().unwrap();
            let _g = sh.board.1.wait_while(g, |s| !s.stop && s.poke == poke).unwrap();
            poke = _g.poke;
            continue;
        }
        if dev.is_none() && searched.is_none_or(|t| t.elapsed() > Duration::from_secs(if viewed { 2 } else { 8 })) {
            searched = Some(Instant::now());
            dev = Dev::connect();
            (set, sent, by_hand, checked, odd) = (None, None, false, Instant::now(), 0);
            let own = dev.as_ref().and_then(|d| d.light());
            // What it played before anybody touched it is what it goes back to.
            if let Some(o) = own.filter(|o| cfg.own.is_none() && o.mode != board::OWN) {
                sh.change(|c| c.keyboard.own = Some(o));
                cfg.own = Some(o);
                news.store(true, Relaxed);
            }
            let mut st = state.lock().unwrap();
            (st.found, st.own, st.by_hand) = (dev.is_some(), own.or(st.own), false);
            sh.board_found.store(st.found, Relaxed);
        }
        let live = cfg.on && cfg.light.show != "own" && !by_hand;
        // The window draws the keys also while no keyboard is there.
        sh.board_want.store(live && dev.is_some() || viewed && cfg.light.show != "own", Relaxed);
        let Some(d) = &dev else { continue };
        let mut ok = true;
        if live {
            // A still picture waits until nobody moves a slider any more, for every one makes the
            // keyboard blink. After the mode was set it goes out once more: it stays, so it has to be right.
            if frame != waits.0 {
                waits = (frame.clone(), Instant::now());
            }
            let rested = cfg.light.moving || waits.1.elapsed() > Duration::from_millis(200);
            if let Some(f) = frame.filter(|f| rested && (sent.as_ref() != Some(f) || !sure && painted.elapsed() > REST * 3)) {
                sure |= sent.as_ref() == Some(&f);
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
                (agreed, tries) = (false, 1);
            }
        }
        // It remembers colors and speed for each of its effects. A report that changes the effect
        // brings the remembered ones back, so it is sent again until the keyboard agrees.
        if let Some(s) = set.filter(|s| ok && !agreed && !live && s.mode != board::OWN && set_at.elapsed() > Duration::from_millis(600)) {
            if d.light() == Some(s) {
                agreed = true;
            } else if tries < 3 {
                ok = d.set(s);
                (set_at, tries) = (Instant::now(), tries + 1);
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
                    let other = cfg.on && set.is_some_and(|s| if live { now.mode != board::OWN } else { agreed && s != now });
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
            sh.board_found.store(false, Relaxed);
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
                c.keyboard.light = Light { show: "effect".into(), effect: d.id.into(), moving: true, ..Default::default() };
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
            c.keyboard.light = Light { show: "effect".into(), effect: d.id.into(), moving: true, ..Default::default() };
            // The strip does something else, or is off.
            c.on = false;
            let (mut show, mut most) = (Show::default(), 0u8);
            for _ in 0..8 {
                step(&c, &mut show, 30, &[]);
                most = most.max(show.wire(&c).into_iter().flatten().max().unwrap_or(0));
            }
            assert!(most > 25, "{}: {most}", d.id);
        }
    }

    /// Without moving colors the keyboard gets one picture for a preset and then peace.
    #[test]
    fn the_keys_stand_still() {
        let count = |c: &Config, show: &mut Show, seconds: usize, strip: &[C]| {
            let (mut n, mut last) = (0, show.wire(c));
            for _ in 0..seconds * 10 {
                step(c, show, 6, strip);
                let now = show.wire(c);
                n += (now != last) as usize;
                last = now;
            }
            n
        };
        let mut c = Config::default();
        c.mode = "lava".into();
        c.modes.insert("lava".into(), ModeCfg { colors: ["#9742ff", "#cfa8ff", "#7300ff"].map(String::from).to_vec(), ..Default::default() });
        let (strip, mut show) = (vec![C(0.5, 0.2, 1.0); 71], Show::default());
        assert_eq!(count(&c, &mut show, 20, &strip), 1);
        assert!(show.wire(&c).iter().all(|k| k[2] > 200 && k[2] > k[1]), "purple everywhere: {:?}", show.wire(&c)[0]);
        // Another preset, brightness, off and on again: one picture each.
        c.mode = "rainbow".into();
        assert_eq!(count(&c, &mut show, 20, &strip), 1);
        let full = show.wire(&c)[0].iter().max().copied();
        c.keyboard.light.bright = 50.0;
        assert_eq!(count(&c, &mut show, 5, &strip), 0);
        assert!(show.wire(&c)[0].iter().max().copied() < full);
        c.on = false;
        assert_eq!(count(&c, &mut show, 5, &strip), 1);
        assert!(show.wire(&c).iter().all(|k| *k == [0; 3]));
        c.on = true;
        assert_eq!(count(&c, &mut show, 5, &strip), 1);
        // Something else in the settings is none of its business.
        c.frost.brightness = 40.0;
        assert_eq!(count(&c, &mut show, 5, &strip), 0);
        // Music effects show their colors although nothing plays, and no effect is dark.
        c.keyboard.light.bright = 100.0;
        for d in modes::MODES.iter().filter(|d| !on_chip(d.id) && !crate::gear::is_live(d, &Default::default())) {
            c.mode = d.id.into();
            c.modes.clear();
            count(&c, &mut show, 1, &strip);
            assert!(show.wire(&c).iter().all(|k| k.iter().max() > Some(&60)), "{}", d.id);
        }
        // The heat: shown soon, then every ten seconds at most, however much the strip changes.
        c.mode = "temp".into();
        let mut n = 0;
        for k in 0..60 {
            n += count(&c, &mut show, 1, &vec![if k % 2 == 0 { C(1.0, 0.0, 0.0) } else { C(0.0, 1.0, 0.0) }; 71]);
        }
        assert!((4..=7).contains(&n), "{n}");
    }

    #[test]
    fn what_it_follows() {
        let red = vec![C(1.0, 0.0, 0.0); 71];
        let mut c = Config::default();
        c.mode = "solid".into();
        c.keyboard.light.moving = true;
        let mut show = Show::default();
        let near = |a: C, b: [f32; 3]| (a.0 - b[0]).abs() < 0.03 && (a.1 - b[1]).abs() < 0.03 && (a.2 - b[2]).abs() < 0.03;
        step(&c, &mut show, 240, &red);
        assert!(show.out.iter().all(|c| near(*c, [1.0, 0.0, 0.0])));
        c.on = false;
        step(&c, &mut show, 240, &red);
        assert!(show.out.iter().all(|c| near(*c, [0.0, 0.0, 0.0])), "the strip is off, so are the keys");
        c.keyboard.light.show = "mouse".into();
        step(&c, &mut show, 240, &red);
        assert!(show.out.iter().all(|c| near(*c, [0.0, 0.0, 1.0])));
        c.keyboard.light = Light { show: "keys".into(), base: "#00ff00".into(), keys: BTreeMap::from([("KeyW".to_string(), "#ff0000".to_string())]), ..Default::default() };
        step(&c, &mut show, 240, &red);
        let w = KEYS.iter().position(|k| k.code == "KeyW").unwrap();
        assert!(near(show.out[w], [1.0, 0.0, 0.0]) && near(show.out[0], [0.0, 1.0, 0.0]));
        // Half as bright, and off.
        c.keyboard.light.bright = 50.0;
        assert!((126..=128).contains(&show.preview(&c)[1]));
        c.keyboard.light.on = false;
        step(&c, &mut show, 240, &red);
        assert!(show.wire(&c).iter().all(|k| *k == [0; 3]));
    }

    #[test]
    fn flames_rise_from_below_and_drops_fall() {
        let mut c = Config::default();
        c.keyboard.light = Light { show: "effect".into(), effect: "fire".into(), moving: true, ..Default::default() };
        let mut show = Show::default();
        let (mut low, mut high) = (0.0, 0.0);
        for _ in 0..40 {
            step(&c, &mut show, 10, &[]);
            low += show.out.iter().zip(KEYS).filter(|(_, k)| k.row == 4).map(|(c, _)| c.luma()).sum::<f32>() / 10.0;
            high += show.out.iter().zip(KEYS).filter(|(_, k)| k.row == 0).map(|(c, _)| c.luma()).sum::<f32>() / 15.0;
        }
        assert!(low > high * 2.0, "{low} {high}");
    }

    /// Which way of sending flickers? Four versions, eight seconds each, over and over; the white number
    /// key says which one runs. Until the file in IVY_STOP is there. The light is put back.
    #[test]
    #[ignore]
    fn board_flicker() {
        let b = Board::connect().expect("no keyboard");
        let was = b.light().unwrap();
        println!("before: {was:?}");
        let mut c: Config = serde_json::from_slice(&std::fs::read("app/data/config.json").unwrap()).unwrap();
        c.keyboard.light = Light { show: "effect".into(), effect: "lava".into(), moving: true, ..Default::default() };
        c.modes.insert("lava".into(), ModeCfg { vals: HashMap::from([("size".to_string(), 56.0), ("speed".to_string(), 100.0)]), colors: ["#9742ff", "#cfa8ff", "#7300ff"].map(String::from).to_vec() });
        let mut show = Show::default();
        step(&c, &mut show, 60, &[]);
        let still = vec![[90u8, 20, 255]; KEYS.len()];
        b.paint(&still);
        std::thread::sleep(Duration::from_millis(60));
        b.set_light(Report { mode: board::OWN, bright: 5, ..was });
        std::thread::sleep(Duration::from_millis(60));
        let (start, stop) = (Instant::now(), std::env::var("IVY_STOP").unwrap());
        let on = || start.elapsed().as_secs() < 260 && !std::path::Path::new(&stop).exists();
        while on() {
            // (moves, further blending in seconds, ms from picture to picture)
            for (n, (moves, calm, every)) in [(false, 0.0, 112u64), (true, 0.0, 112), (true, 0.5, 112), (true, 0.5, 300)].into_iter().enumerate() {
                let (t, mut soft): (_, Vec<C>) = (Instant::now(), show.out.clone());
                while on() && t.elapsed().as_secs() < 8 {
                    let at = Instant::now();
                    let steps = every / 16;
                    for _ in 0..steps {
                        step(&c, &mut show, 1, &[]);
                        let k = follow(1.0 / 60.0, calm);
                        soft.iter_mut().zip(&show.out).for_each(|(a, b)| *a = mix(*a, *b, k));
                    }
                    show.out.clone_from(&soft);
                    let mut f = if moves { show.wire(&c) } else { still.clone() };
                    f[n + 1] = [255; 3];
                    b.paint(&f);
                    std::thread::sleep(Duration::from_millis(every).saturating_sub(at.elapsed()));
                }
            }
        }
        std::thread::sleep(Duration::from_millis(100));
        println!("put back: {} {:?}", b.set_light(was), b.light());
    }

    /// The whole way with a stand-in for the keyboard: nothing is sent before the user says so,
    /// its own light is remembered, colors come, and at the end everything is as it was.
    #[test]
    fn the_keyboard_is_left_as_it_was_found() {
        let first = Report { mode: 11, group: 1, slow: 3, bright: 5, multi: true, color: [9, 8, 7] };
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
        // Switched off: not even looked for.
        sh.board_view.store(true, Relaxed);
        std::thread::sleep(Duration::from_millis(600));
        assert!(!state.lock().unwrap().found && log().is_empty() && !sh.board_found.load(Relaxed));
        sh.change(|c| c.keyboard.active = true);
        sh.board.wake();
        wait("found", &|| state.lock().unwrap().found);
        wait("its light is remembered", &|| sh.cfg.lock().unwrap().keyboard.own == Some(first));
        std::thread::sleep(Duration::from_millis(400));
        assert!(log().is_empty(), "{:?}", log());
        // Switched on: the picture first, then the mode that shows it.
        sh.change(|c| c.keyboard.on = true);
        sh.board.put(vec![[7, 8, 9]; 69]);
        wait("colors", &|| log().len() >= 2);
        assert_eq!(log()[..2], ["keys [7, 8, 9]".to_string(), "19 3 5".into()]);
        // Moving colors: every picture counts.
        sh.change(|c| c.keyboard.light.moving = true);
        for k in 0..20u8 {
            sh.board.put(vec![[k, 0, 0]; 69]);
            std::thread::sleep(Duration::from_millis(17));
        }
        wait("the last picture", &|| log().last().is_some_and(|l| l == "keys [19, 0, 0]"));
        assert_eq!(log().iter().filter(|l| !l.starts_with("keys")).count(), 1, "its memory is written once, and no picture comes too early: {:?}", log());
        // Standing still: many in a row, as from a slider, become one.
        sh.change(|c| c.keyboard.light.moving = false);
        // The first one after the mode was set goes out twice.
        wait("twice", &|| log().iter().filter(|l| *l == "keys [19, 0, 0]").count() == 2);
        std::thread::sleep(Duration::from_millis(400));
        let n = log().len();
        for k in 0..30u8 {
            sh.board.put(vec![[0, k, 0]; 69]);
            std::thread::sleep(Duration::from_millis(17));
        }
        wait("the last one", &|| log().last().is_some_and(|l| l == "keys [0, 29, 0]"));
        std::thread::sleep(Duration::from_millis(500));
        assert_eq!(log().len(), n + 1, "{:?}", log());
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
        // Another of its effects in another color: it takes a second try, and the choice stays.
        let pick = Report { mode: 15, group: 1, slow: 2, bright: 5, multi: false, color: [140, 0, 255] };
        sh.change(|c| c.keyboard.own = Some(pick));
        wait("the chosen color", &|| STAND_IN.lock().unwrap().as_ref().unwrap().0 == pick);
        std::thread::sleep(Duration::from_millis(6000));
        assert_eq!(sh.cfg.lock().unwrap().keyboard.own, Some(pick));
        // With the Fn keys: that is taken over.
        let by_fn = Report { color: [0, 255, 0], ..pick };
        STAND_IN.lock().unwrap().as_mut().unwrap().0 = by_fn;
        wait("taken over", &|| sh.cfg.lock().unwrap().keyboard.own == Some(by_fn));
        sh.change(|c| c.keyboard.own = Some(first));
        wait("the first one", &|| STAND_IN.lock().unwrap().as_ref().unwrap().0 == first);
        sh.change(|c| c.keyboard.light.show = "light".into());
        sh.board.put(vec![[4, 4, 4]; 69]);
        wait("colors again", &|| STAND_IN.lock().unwrap().as_ref().unwrap().0.mode == board::OWN);
        // Switched off as a whole: its own light back, and hands off.
        sh.change(|c| c.keyboard.active = false);
        sh.board.wake();
        wait("let go", &|| !sh.board_found.load(Relaxed) && STAND_IN.lock().unwrap().as_ref().unwrap().0.mode == first.mode);
        STAND_IN.lock().unwrap().as_mut().unwrap().0 = first;
        let n = log().len();
        sh.board.put(vec![[5, 5, 5]; 69]);
        std::thread::sleep(Duration::from_millis(500));
        assert_eq!(log().len(), n);
        sh.board.stop();
        t.join().unwrap();
        assert_eq!(STAND_IN.lock().unwrap().take().unwrap().0, first);
    }
}
