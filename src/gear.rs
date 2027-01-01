//! IVY Gear: the user's own mouse (and later the keyboard). `mouse.rs` knows the bytes; this
//! file knows the settings, profiles, actions and macros, and decides what is sent when.
//!
//! What a button does is kept in the mouse whenever the mouse can do it by itself. For the
//! rest the button sends one of four media codes nobody uses in a game ("mail",
//! "calculator" and so on), which Windows hands to this program as a shortcut. No keyboard
//! hook is needed for any of it, and nothing that is typed passes through here.
use crate::color::*;
use crate::config::Config;
use crate::engine::Shared;
use crate::keys;
use crate::mouse::{self, Block, Mouse, Run};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

// ------------------------------------------------------------------ settings

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Action {
    /// one of `ACTIONS`, empty = nothing chosen
    pub id: String,
    /// keys, a macro, a file, a preset, whatever the action needs
    pub arg: String,
    /// rapid fire: pause in ms, and how many clicks (0 = as long as it is held)
    pub every: u8,
    pub times: u8,
}
impl Default for Action {
    fn default() -> Self {
        Action { id: String::new(), arg: String::new(), every: 50, times: 0 }
    }
}
impl Action {
    fn of(id: &str) -> Action {
        Action { id: id.into(), ..Default::default() }
    }
    fn with(id: &str, arg: impl Into<String>) -> Action {
        Action { id: id.into(), arg: arg.into(), ..Default::default() }
    }
    pub fn none(&self) -> bool {
        self.id.is_empty()
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Button {
    pub press: Action,
    pub double: Action,
    pub hold: Action,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Stage {
    pub dpi: u32,
    pub color: String,
}
impl Default for Stage {
    fn default() -> Self {
        Stage { dpi: 800, color: "#ffffff".into() }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Profile {
    pub name: String,
    /// program that brings this profile along when it is in front, such as "GTA6.exe"
    pub app: String,
    pub stages: Vec<Stage>,
    pub stage: usize,
    /// in the order of `mouse::BUTTONS`
    pub buttons: Vec<Button>,
    pub rate: u16,
    pub lift: u8,
    pub debounce: u8,
    pub sleep: u8,
    pub dark: bool,
    pub wake: bool,
}
impl Default for Profile {
    /// As the mouse comes out of its box.
    fn default() -> Self {
        let stages = [(500, "#ff0000"), (900, "#0000ff"), (1300, "#00ff00"), (1700, "#ffff00"), (2700, "#00ffff"), (3400, "#ff00ff")];
        Profile {
            name: String::new(),
            app: String::new(),
            stages: stages.map(|(dpi, c)| Stage { dpi, color: c.into() }).to_vec(),
            stage: 1,
            buttons: usual_buttons(),
            rate: 500,
            lift: 2,
            debounce: 12,
            sleep: 6,
            dark: false,
            wake: true,
        }
    }
}

fn usual_buttons() -> Vec<Button> {
    ["left", "right", "middle", "forward", "back", "dpi_loop"].map(|id| Button { press: Action::of(id), ..Default::default() }).to_vec()
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Light {
    /// one of `mouse::EFFECTS`
    pub effect: String,
    pub colors: Vec<String>,
    pub speed: u8,
    pub bright: u8,
    /// Color Stream runs the other way
    pub back: bool,
    /// "own", or take the color of "light" (IVY Light and its presets), "glow", "halo" or "keys"
    pub follow: String,
}
impl Default for Light {
    fn default() -> Self {
        Light { effect: "breathe".into(), colors: vec!["#0000ff".into()], speed: 1, bright: 1, back: false, follow: "own".into() }
    }
}
impl Light {
    pub fn tidy(&mut self) {
        if !mouse::EFFECTS.iter().any(|e| e.id == self.effect) {
            self.effect = "steady".into();
        }
        self.colors.retain(|c| c.is_ascii() && from_hex(c).is_some());
        self.colors.truncate(7);
        if self.colors.is_empty() {
            self.colors = Light::default().colors;
        }
        self.speed = self.speed.min(2);
        self.bright = self.bright.min(3);
        if !["own", "light", "glow", "halo", "keys"].contains(&self.follow.as_str()) {
            self.follow = "own".into();
        }
    }
}

/// How dark the mouse shows its colors. An LED shows half of a color far brighter than a
/// monitor does, which makes colors pale and too bright. `curve` makes up for that and
/// keeps mixed colors right (orange stays orange); `level` then takes the whole down.
pub struct Tone {
    pub id: &'static str,
    pub name: &'static str,
    pub about: &'static str,
    curve: f32,
    level: f32,
}
const fn tone(id: &'static str, name: &'static str, about: &'static str, curve: f32, level: f32) -> Tone {
    Tone { id, name, about, curve, level }
}
pub const TONES: &[Tone] = &[
    tone("soft", "Soft", "A little darker", 1.4, 0.75),
    tone("natural", "Natural", "Like on your screen", 1.8, 0.5),
    tone("dim", "Dim", "Calm, for the evening", 2.2, 0.32),
    tone("deep", "Deep", "Dark and rich", 2.2, 0.18),
    tone("night", "Night", "Just a glimmer", 2.2, 0.08),
    tone("full", "Full", "As bright as it can", 1.0, 1.0),
];

fn toned(c: C, id: &str) -> C {
    let Some(t) = TONES.iter().find(|t| t.id == id) else { return c };
    let on = |v: f32| v.clamp(0.0, 1.0).powf(t.curve) * t.level;
    let d = C(on(c.0), on(c.1), on(c.2));
    // Dark is not off, but never brighter than the color itself.
    let least = c.peak().min(4.0 / 255.0);
    if c.peak() > 0.0 && d.peak() < least { d * (least / d.peak().max(1e-12)) } else { d }
}

pub const MOST_PROFILES: usize = 12;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct GearCfg {
    /// IVY Toolbox looks after the mouse. Off until the user says so: nothing is sent.
    pub mouse: bool,
    pub profile: usize,
    pub profiles: Vec<Profile>,
    /// change profiles with the program in front
    pub by_app: bool,
    /// one for all profiles, so the presets can take it along
    pub mouse_light: Light,
    /// one of `TONES`, for every color the mouse shows, wherever it comes from
    pub mouse_tone: String,
    /// actions that need the Toolbox wait
    pub paused: bool,
}
impl Default for GearCfg {
    fn default() -> Self {
        GearCfg { mouse: false, profile: 0, profiles: vec![Profile { name: "Profile 1".into(), ..Default::default() }], by_app: false, mouse_light: Light::default(), mouse_tone: "natural".into(), paused: false }
    }
}

impl Profile {
    pub fn tidy(&mut self, i: usize) {
        self.name = self.name.trim().chars().take(40).collect();
        if self.name.is_empty() {
            self.name = format!("Profile {}", i + 1);
        }
        self.app = Path::new(self.app.trim()).file_name().map(|f| f.to_string_lossy().chars().take(120).collect()).unwrap_or_default();
        if self.stages.is_empty() {
            self.stages = Profile::default().stages;
        }
        self.stages.truncate(mouse::STAGES);
        let values = mouse::dpi_values();
        for s in &mut self.stages {
            s.dpi = values[mouse::dpi_step(s.dpi)];
            if !s.color.is_ascii() || from_hex(&s.color).is_none() {
                s.color = "#ffffff".into();
            }
        }
        self.stage = self.stage.min(self.stages.len() - 1);
        let usual = usual_buttons();
        let had = self.buttons.len();
        self.buttons.resize(usual.len(), Button::default());
        for (k, b) in self.buttons.iter_mut().enumerate() {
            if k >= had {
                *b = usual[k].clone();
            }
            for a in [&mut b.press, &mut b.double, &mut b.hold] {
                if !on_mouse(&a.id) {
                    *a = Action::default();
                }
                a.every = a.every.max(5);
                a.arg = a.arg.chars().take(1000).collect();
            }
            // Clicks have to feel like clicks: these two never wait for a second press.
            if k < 2 {
                (b.double, b.hold) = Default::default();
                if def(&b.press.id).is_none_or(|d| d.needs_us()) && b.press.id != "macro" {
                    *b = usual[k].clone();
                }
            }
        }
        // Never without a left click.
        if !self.buttons.iter().any(|b| b.press.id == "left" && b.double.none() && b.hold.none()) {
            self.buttons[0] = usual[0].clone();
        }
        if !mouse::RATES.contains(&self.rate) {
            self.rate = 1000;
        }
        self.lift = self.lift.clamp(1, 2);
        self.debounce = self.debounce.min(30) & !1;
        self.sleep = self.sleep.clamp(1, 10);
    }
}

impl GearCfg {
    pub fn tidy(&mut self) {
        if self.profiles.is_empty() {
            self.profiles.push(Profile::default());
        }
        self.profiles.truncate(MOST_PROFILES);
        self.profiles.iter_mut().enumerate().for_each(|(i, p)| p.tidy(i));
        self.profile = self.profile.min(self.profiles.len() - 1);
        self.mouse_light.tidy();
        if !TONES.iter().any(|t| t.id == self.mouse_tone) {
            self.mouse_tone = "natural".into();
        }
    }
}

// ------------------------------------------------------------------ what a button can do

pub struct Def {
    pub id: &'static str,
    pub group: &'static str,
    pub name: &'static str,
    /// what the page asks for: "", "keys", "macro", "dpi", "fire", "open", "preset", "mine", "level", "profile"
    pub asks: &'static str,
    how: How,
}
#[derive(Clone, Copy)]
enum How {
    /// the mouse does it by itself
    Code([u8; 3]),
    /// a shortcut the mouse types: modifiers, and the letter or the key
    Letter(u8, char),
    Combo(u8, u8),
    Keys,
    Fire,
    Dpi,
    Macro,
    /// only while IVY Toolbox runs
    Us,
}
impl Def {
    fn needs_us(&self) -> bool {
        matches!(self.how, How::Us)
    }
}
const fn d(group: &'static str, id: &'static str, name: &'static str, how: How) -> Def {
    Def { id, group, name, asks: "", how }
}
const fn ask(group: &'static str, id: &'static str, name: &'static str, asks: &'static str, how: How) -> Def {
    Def { id, group, name, asks, how }
}
const CTRL: u8 = 1;
const SHIFT: u8 = 2;
const ALT: u8 = 4;
const WIN: u8 = 8;
use How::*;
pub const ACTIONS: &[Def] = &[
    d("Mouse", "left", "Left click", Code([0x10, 0x01, 0])),
    d("Mouse", "right", "Right click", Code([0x10, 0x02, 0])),
    d("Mouse", "middle", "Middle click", Code([0x10, 0x04, 0])),
    d("Mouse", "forward", "Forward", Code([0x10, 0x10, 0])),
    d("Mouse", "back", "Back", Code([0x10, 0x08, 0])),
    d("Mouse", "triple", "Triple click", Code([0x30, 50, 3])),
    ask("Mouse", "fire", "Rapid fire", "fire", Fire),
    d("Mouse", "off", "Nothing", Code([0, 0, 0])),
    d("DPI", "dpi_loop", "Next DPI, round and round", Code([0x40, 1, 0])),
    d("DPI", "dpi_up", "DPI up", Code([0x40, 2, 0])),
    d("DPI", "dpi_down", "DPI down", Code([0x40, 3, 0])),
    ask("DPI", "dpi_lock", "One DPI while held", "dpi", Dpi),
    ask("Keyboard", "keys", "Key or shortcut", "keys", Keys),
    ask("Keyboard", "macro", "Macro", "macro", Macro),
    d("Media", "play", "Play / pause", Code([0x80, 0xCD, 0])),
    d("Media", "next", "Next track", Code([0x80, 0xB5, 0])),
    d("Media", "previous", "Previous track", Code([0x80, 0xB6, 0])),
    d("Media", "stop", "Stop", Code([0x80, 0xB7, 0])),
    d("Media", "louder", "Volume up", Code([0x80, 0xE9, 0])),
    d("Media", "quieter", "Volume down", Code([0x80, 0xEA, 0])),
    d("Media", "mute", "Mute", Code([0x80, 0xE2, 0])),
    d("Windows", "copy", "Copy", Letter(CTRL, 'C')),
    d("Windows", "paste", "Paste", Letter(CTRL, 'V')),
    d("Windows", "cut", "Cut", Letter(CTRL, 'X')),
    d("Windows", "undo", "Undo", Letter(CTRL, 'Z')),
    d("Windows", "all", "Select all", Letter(CTRL, 'A')),
    d("Windows", "save", "Save", Letter(CTRL, 'S')),
    d("Windows", "close", "Close window", Combo(ALT, 0x3D)),
    d("Windows", "minimize", "Make window smaller", Combo(WIN, 0x51)),
    d("Windows", "maximize", "Make window bigger", Combo(WIN, 0x52)),
    d("Windows", "tasks", "Show all windows", Combo(WIN, 0x2B)),
    d("Windows", "desktop", "Show desktop", Letter(WIN, 'D')),
    d("Windows", "files", "File Explorer", Letter(WIN, 'E')),
    d("Windows", "run", "Run window", Letter(WIN, 'R')),
    d("Windows", "shot", "Screenshot", Letter(WIN | SHIFT, 'S')),
    d("Windows", "lock", "Lock PC", Letter(WIN, 'L')),
    ask("Open", "open", "Program, file or website", "open", Us),
    ask("IVY Toolbox", "preset", "Sync preset on / off", "preset", Us),
    ask("IVY Toolbox", "mine", "Personal preset", "mine", Us),
    d("IVY Toolbox", "mine_next", "Next personal preset", Us),
    d("IVY Toolbox", "bright_up", "Screens brighter", Us),
    d("IVY Toolbox", "bright_down", "Screens darker", Us),
    ask("IVY Toolbox", "bright", "Screens at a brightness", "level", Us),
    d("IVY Toolbox", "lights", "Lights on / off", Us),
    d("IVY Toolbox", "halo", "Room lights on / off", Us),
    d("IVY Toolbox", "sides", "Side monitors on / off", Us),
    d("IVY Toolbox", "screens_off", "Turn off screens", Us),
    d("IVY Toolbox", "profile_next", "Next mouse profile", Us),
    ask("IVY Toolbox", "profile", "A mouse profile", "profile", Us),
    d("IVY Toolbox", "gear_pause", "Pause / resume these actions", Us),
    d("IVY Toolbox", "game", "Game mode on / off", Us),
    d("IVY Toolbox", "board_light", "Keyboard light on / off", Us),
    d("IVY Toolbox", "board_next", "Next keyboard profile", Us),
    ask("Layers", "layer", "Another layer while held", "layer", Us),
    ask("Layers", "layer_lock", "To another layer and back", "layer", Us),
];
/// Can a key of the keyboard do this? A mouse cannot change layers, a key has no DPI of its own.
pub fn on_keys(id: &str) -> bool {
    def(id).is_some_and(|d| d.id != "dpi_lock")
}
fn on_mouse(id: &str) -> bool {
    def(id).is_some_and(|d| d.asks != "layer")
}
/// The keys behind an action that only types, in USB numbers: modifiers and the key.
pub fn typed(a: &Action) -> Option<(u8, u8)> {
    match def(&a.id)?.how {
        Letter(m, c) => Some((m, keys::typing(c).usb)),
        Combo(m, k) => Some((m, k)),
        _ => None,
    }
}
fn def(id: &str) -> Option<&'static Def> {
    ACTIONS.iter().find(|a| a.id == id)
}

/// Media codes no game listens to, and what Windows calls the key each one arrives as.
pub const CARRIERS: [([u8; 3], u16); 4] = [([0x80, 0x8A, 1], 0xB4), ([0x80, 0x83, 1], 0xB5), ([0x80, 0x94, 1], 0xB6), ([0x80, 0x92, 1], 0xB7)];
/// The first two buttons are always done by the mouse itself.
const FIRST_CARRIED: usize = 2;

// ------------------------------------------------------------------ macros

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct MacroStep {
    /// a key as in `keys.rs`, or "left", "right", "middle", "back", "forward"
    pub what: String,
    pub down: bool,
    /// ms to wait afterwards
    pub wait: u32,
}
impl Default for MacroStep {
    fn default() -> Self {
        MacroStep { what: String::new(), down: true, wait: 0 }
    }
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct MacroDef {
    pub id: String,
    pub name: String,
    pub steps: Vec<MacroStep>,
    /// "once", "times", "held" or "again" (until the button is pressed once more)
    pub run: String,
    pub times: u8,
}
impl Default for MacroDef {
    fn default() -> Self {
        MacroDef { id: String::new(), name: String::new(), steps: vec![], run: "once".into(), times: 2 }
    }
}
pub const MOST_MACROS: usize = 60;
const LONGEST: usize = 1000;
const CLICKS: [(&str, u8); 5] = [("left", 1), ("right", 2), ("middle", 4), ("back", 8), ("forward", 16)];

impl MacroDef {
    fn tidy(&mut self) {
        self.id.retain(|c| c.is_ascii_alphanumeric());
        self.id.truncate(24);
        self.name = self.name.trim().chars().take(40).collect();
        if self.name.is_empty() {
            self.name = "Macro".into();
        }
        self.steps.retain(|s| keys::find(&s.what).is_some() || CLICKS.iter().any(|c| c.0 == s.what));
        self.steps.truncate(LONGEST);
        self.steps.iter_mut().for_each(|s| s.wait = s.wait.min(60_000));
        self.times = self.times.max(1);
        if !["once", "times", "held", "again"].contains(&self.run.as_str()) {
            self.run = "once".into();
        }
    }
    fn run(&self) -> Run {
        match self.run.as_str() {
            "held" => Run::Held,
            "again" => Run::UntilAgain,
            "times" => Run::Times(self.times),
            _ => Run::Times(1),
        }
    }
    /// As the mouse can keep it; not if it is too long or waits longer than the mouse can.
    fn in_mouse(&self, slot: u8) -> Option<Block> {
        let steps: Option<Vec<_>> = self
            .steps
            .iter()
            .map(|s| {
                let what = match CLICKS.iter().find(|c| c.0 == s.what) {
                    Some(c) => mouse::Step::Click(c.1),
                    None => mouse::Step::Key(keys::find(&s.what)?.usb),
                };
                (s.wait <= 0xFFF).then_some((what, s.down, s.wait as u16))
            })
            .collect();
        // Keys left down at the end would stay down.
        mouse::makro(slot, &steps?).filter(|_| self.leaves_nothing_down())
    }
    fn leaves_nothing_down(&self) -> bool {
        let mut down: Vec<&str> = vec![];
        for s in &self.steps {
            down.retain(|d| *d != s.what);
            if s.down {
                down.push(&s.what);
            }
        }
        down.is_empty()
    }
}

/// Macros have a file of their own that is never uploaded: people record passwords.
#[derive(Default)]
pub struct Macros(Vec<MacroDef>);
fn macro_file() -> PathBuf {
    crate::config::dir().join("macros.json")
}
impl Macros {
    pub fn load() -> Macros {
        let mut m = Macros(std::fs::read(macro_file()).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default());
        m.tidy();
        m
    }
    pub fn set(&mut self, list: Vec<MacroDef>) {
        self.0 = list;
        self.tidy();
        write_file(&macro_file(), &self.0);
    }
    fn tidy(&mut self) {
        self.0.truncate(MOST_MACROS);
        self.0.iter_mut().for_each(MacroDef::tidy);
        let mut seen: Vec<String> = vec![];
        self.0.retain(|m| !m.id.is_empty() && !seen.contains(&m.id) && { seen.push(m.id.clone()); true });
    }
    pub fn list(&self) -> &[MacroDef] {
        &self.0
    }
    fn get(&self, id: &str) -> Option<&MacroDef> {
        self.0.iter().find(|m| m.id == id)
    }
}

fn write_file(to: &Path, v: &impl Serialize) -> bool {
    let tmp = to.with_extension("new");
    std::fs::create_dir_all(to.parent().unwrap_or(Path::new("."))).is_ok() && std::fs::write(&tmp, serde_json::to_vec_pretty(v).unwrap_or_default()).is_ok() && std::fs::rename(tmp, to).is_ok()
}

// ------------------------------------------------------------------ what the mouse is told

/// What the mouse does by itself for this action, with the macro it needs for that.
fn native(a: &Action, slot: u8, macros: &Macros) -> Option<([u8; 3], Option<Block>)> {
    let keys = |(mods, key): (u8, u8)| Some(([0x70, mods, key], None));
    match def(&a.id)?.how {
        Code(c) => Some((c, None)),
        Letter(m, c) => keys((m, keys::typing(c).usb)),
        Combo(m, k) => keys((m, k)),
        Keys => keys(keys::combo(&a.arg)?),
        Fire => Some(([0x30, a.every, a.times], None)),
        // Steps of 100 from 200 to 1200.
        Dpi => Some(([0x50, (a.arg.parse::<u32>().unwrap_or(400).clamp(200, 1200) / 100 - 1) as u8, 0], None)),
        Macro => {
            let m = macros.get(&a.arg)?;
            m.in_mouse(slot).map(|b| (mouse::macro_button(slot, m.run()), Some(b)))
        }
        Us => None,
    }
}

/// How each button is done: by the mouse, or through which carrier.
pub fn plan(p: &Profile, macros: &Macros) -> (Vec<Block>, [Option<usize>; 6]) {
    let (mut blocks, mut carried) = (vec![], [None; 6]);
    for (i, b) in p.buttons.iter().enumerate().take(6) {
        let empty = b.press.none() && b.double.none() && b.hold.none();
        let by_itself = if empty { Some(([0, 0, 0], None)) } else if b.double.none() && b.hold.none() { native(&b.press, i as u8 + 1, macros) } else { None };
        let code = match by_itself {
            Some((code, m)) => {
                blocks.extend(m);
                code
            }
            None if i >= FIRST_CARRIED => {
                carried[i] = Some(i - FIRST_CARRIED);
                CARRIERS[i - FIRST_CARRIED].0
            }
            // A macro that is gone or too long: the button stays what it is.
            None => [0x10, 1 << i, 0],
        };
        blocks.push(mouse::button(i, code));
    }
    (blocks, carried)
}

/// What the mouse is to show when it follows another light.
#[derive(Clone, Debug, PartialEq)]
pub enum Follow {
    /// nothing to follow: its own light
    Own,
    Off,
    /// the colors of the effect, and the one that stands for it
    Colors(Vec<C>, C),
    /// all colors at once, so the mouse plays its own rainbow
    Colorful,
    /// depends on the screen, the heat or the hour: what shines right now. 1 = strip, 2 = PC,
    /// 3 = the keyboard
    Live(u8),
}

/// The effects whose color cannot be known beforehand.
pub fn is_live(d: &crate::modes::ModeDef, set: &crate::config::ModeCfg) -> bool {
    use crate::modes::*;
    needs(d, &set.vals) & (SCREEN | HEAT | GPU | LOAD) != 0 || ["sky", "day", "timer", "paint"].contains(&d.id)
}

/// Plays an effect for two minutes in no time and looks which color it shows most. That is
/// closer to the real light than its list of colors: Galaxy has blue in it, but looks violet.
pub fn typical(id: &str, set: &crate::config::ModeCfg) -> Follow {
    use crate::{modes, player};
    static KNOWN: Mutex<Vec<(String, Follow)>> = Mutex::new(vec![]);
    let Some(d) = modes::def(id) else { return Follow::Own };
    if modes::on_chip(id) {
        return Follow::Colorful;
    }
    let key = format!("{id} {:?} {:?}", set.colors, set.vals.iter().collect::<BTreeMap<_, _>>());
    if let Some((_, f)) = KNOWN.lock().unwrap().iter().find(|k| k.0 == key) {
        return f.clone();
    }
    let palette = |list: &mut dyn Iterator<Item = &str>| list.filter_map(from_hex).collect::<Vec<C>>();
    let mut p = palette(&mut set.colors.iter().map(|s| s.as_str()));
    if p.is_empty() {
        p = palette(&mut d.colors.iter().copied());
    }
    let lay = crate::layout::Layout::new(15, 41, 15, 0, true, 2.39);
    let mut play = player::Player::new(d, set.vals.clone(), &set.colors, 11);
    let mut hues = Hues::default();
    for k in 0..1200 {
        play.step(&lay, &player::demo_inputs(k as f64 / 10.0, &[]), 0.1);
        play.out.iter().for_each(|c| hues.add(*c));
    }
    let f = match hues.main() {
        Some((c, share)) if share > 0.3 => Follow::Colors(if p.is_empty() { vec![c] } else { p }, c),
        Some(_) => Follow::Colorful,
        None => p.iter().copied().max_by(|a, b| a.peak().total_cmp(&b.peak())).map_or(Follow::Own, |c| Follow::Colors(p.clone(), c)),
    };
    let mut known = KNOWN.lock().unwrap();
    // Colors being dragged about would fill it up.
    if known.len() > 60 {
        known.clear();
    }
    known.push((key, f.clone()));
    f
}

fn followed(c: &Config) -> Follow {
    let plain = crate::config::ModeCfg::default();
    let effect = |id: &str, set: Option<&crate::config::ModeCfg>, who: u8| match crate::modes::def(id) {
        Some(d) if is_live(d, set.unwrap_or(&plain)) => Follow::Live(who),
        _ => typical(id, set.unwrap_or(&plain)),
    };
    // Following the keyboard means what the keyboard follows; the two of them after each other go nowhere.
    let kb = &c.keyboard.light;
    let to = match c.gear.mouse_light.follow.as_str() {
        "keys" => match kb.show.as_str() {
            _ if !(c.keyboard.active && c.keyboard.on) => "own",
            _ if !kb.on => return Follow::Off,
            "effect" => return effect(&kb.effect, kb.sets.get(&kb.effect).or_else(|| c.modes.get(&kb.effect)), 3),
            "keys" => {
                let p: Vec<C> = std::iter::once(&kb.base).chain(kb.keys.values()).filter_map(|c| from_hex(c)).collect();
                return main_color(&p).map_or(Follow::Off, |one| Follow::Colors(p, one));
            }
            "own" | "mouse" => "own",
            other => other,
        },
        to => to,
    };
    match to {
        "light" if !c.on => Follow::Off,
        "light" => effect(&c.mode, c.modes.get(&c.mode), 1),
        "glow" if !c.glow.on => Follow::Off,
        "glow" if crate::glow::mostly_own(c) => Follow::Live(2),
        "glow" => {
            let id = crate::glow::plays(c);
            let set = if crate::glow::follows_strip(c) { None } else { c.glow.modes.get(id) };
            effect(id, set.or_else(|| c.modes.get(id)), 2)
        }
        "halo" if !(c.halo.link && c.halo.on) => Follow::Off,
        "halo" => {
            let p: Vec<C> = c.halo.look.colors.iter().filter_map(|c| from_hex(c)).collect();
            main_color(&p).map_or(Follow::Own, |one| Follow::Colors(p, one))
        }
        _ => Follow::Own,
    }
}

/// The color that stands for a list of colors: the brightest, most colorful one.
fn main_color(list: &[C]) -> Option<C> {
    let rank = |c: &C| {
        let (_, s, v) = hue_sat_val(*c);
        v * (0.35 + s)
    };
    list.iter().copied().filter(|c| c.peak() > 0.05).max_by(|a, b| rank(a).total_cmp(&rank(b)))
}

/// The colors of a followed light, made for an effect of the mouse. `one` stands for them all.
fn fit(effect: &str, p: &[C], one: C) -> Vec<C> {
    let apart = |a: C, b: C| (a.0 - b.0).abs().max((a.1 - b.1).abs()).max((a.2 - b.2).abs());
    // Colors nearly black are there for the background of an effect.
    let mut bright: Vec<C> = vec![];
    for c in p.iter().filter(|c| c.peak() > 0.25) {
        if bright.iter().all(|b| apart(*b, *c) > 0.1) {
            bright.push(*c);
        }
    }
    match effect {
        "breathe" if bright.len() > 1 => bright,
        // Between two colors that differ, else between bright and nearly dark.
        "flicker" => {
            let far = bright.iter().copied().max_by(|a, b| apart(*a, one).total_cmp(&apart(*b, one))).filter(|c| apart(*c, one) > 0.35);
            vec![one, far.unwrap_or(one * 0.12)]
        }
        "bands" if bright.len() > 1 => bright,
        // One color: seven shades of it, or there would be no bands to see.
        "bands" => {
            let (h, s, v) = hue_sat_val(one);
            [(0.0, 1.0), (-0.05, 0.4), (0.04, 0.8), (0.0, 0.2), (-0.03, 1.0), (0.05, 0.4), (0.0, 0.65)].map(|(turn, k): (f32, f32)| hsv((h + turn).rem_euclid(1.0), s, v * k)).to_vec()
        }
        _ => vec![one],
    }
}

/// Effect and colors for the mouse, before they are made darker. `live` is what the strip or
/// the PC shows; `None` while that is still unknown.
fn shown(c: &Config, live: Option<C>) -> Option<(&str, Vec<C>)> {
    let l = &c.gear.mouse_light;
    // Effects with colors of their own would show nothing of what they follow.
    let id = mouse::EFFECTS.iter().find(|e| e.id == l.effect && e.colors > 0).map_or("steady", |e| e.id);
    Some(match followed(c) {
        Follow::Own => (l.effect.as_str(), l.colors.iter().filter_map(|c| from_hex(c)).collect()),
        Follow::Off => ("off", vec![]),
        Follow::Colorful => ("stream", vec![]),
        Follow::Colors(p, one) => (id, fit(id, &p, one)),
        Follow::Live(_) => (id, fit(id, &[], live?)),
    })
}

/// The light as the mouse should have it. Nothing is sent while the color is unknown.
fn light_block(c: &Config, live: Option<C>) -> Option<Block> {
    let l = &c.gear.mouse_light;
    let (id, p) = shown(c, live)?;
    let p: Vec<C> = p.into_iter().map(|one| toned(one, &c.gear.mouse_tone)).collect();
    Some(mouse::light(id, &p, l.speed, l.bright, l.back))
}

/// Lets a live color through to the mouse only when it is worth it. Every change is written
/// into the mouse's memory, which does not last forever.
struct Pace {
    /// what the mouse has, and the new color with how long it has been there
    has: Option<C>,
    next: Option<(C, f32)>,
    /// how many changes may still be made
    left: f32,
}
impl Pace {
    /// a color this different counts as a new one (0..1 of the strongest part)
    const STEP: f32 = 0.22;
    const STAYS: f32 = 3.0;
    const MOST: f32 = 6.0;
    /// one more change every two minutes
    const REFILL: f32 = 120.0;

    fn new() -> Pace {
        Pace { has: None, next: None, left: Self::MOST }
    }
    /// Another preset or effect: its first color goes through at once.
    fn fresh(&mut self) {
        (self.has, self.next) = (None, None);
    }
    /// `true` when `has` is a new color to send.
    fn look(&mut self, c: Option<C>, dt: f32) -> bool {
        self.left = (self.left + dt / Self::REFILL).min(Self::MOST);
        let Some(c) = c else { return false };
        let far = |a: C, b: C| (a.0 - b.0).abs().max((a.1 - b.1).abs()).max((a.2 - b.2).abs()) >= Self::STEP;
        let Some(has) = self.has else {
            self.has = Some(c);
            return true;
        };
        if !far(c, has) {
            self.next = None;
            return false;
        }
        let since = match self.next {
            Some((n, t)) if !far(c, n) => t + dt,
            _ => 0.0,
        };
        // The first color of the wait stays the measure, so a slow drift comes through too.
        self.next = Some((self.next.filter(|(n, _)| !far(c, *n)).map_or(c, |n| n.0), since));
        if since < Self::STAYS || self.left < 1.0 {
            return false;
        }
        self.left -= 1.0;
        (self.has, self.next) = (Some(c), None);
        true
    }
}

/// Everything the mouse should have in its memory. Macros come before the buttons that use them.
fn wanted(c: &Config, profile: usize, macros: &Macros, live: Option<C>) -> (Vec<Block>, [Option<usize>; 6]) {
    let Some(p) = c.gear.profiles.get(profile).or_else(|| c.gear.profiles.first()) else { return (vec![], [None; 6]) };
    let (mut v, carried) = plan(p, macros);
    let colors: Vec<C> = p.stages.iter().map(|s| toned(from_hex(&s.color).unwrap_or_default(), &c.gear.mouse_tone)).collect();
    v.push(mouse::dpi(&p.stages.iter().map(|s| s.dpi).collect::<Vec<_>>(), p.stage));
    v.extend([mouse::dpi_colors(&colors), mouse::rate(p.rate), mouse::lift(p.lift), mouse::debounce(p.debounce), mouse::sleep(p.sleep, p.dark), mouse::wake(p.wake)]);
    v.extend(light_block(c, live));
    (v, carried)
}

// ------------------------------------------------------------------ press, press twice, hold

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Gesture {
    Press,
    Double,
    Hold,
}
const HOLD: Duration = Duration::from_millis(350);
const AGAIN: Duration = Duration::from_millis(250);
const LOOK: Duration = Duration::from_millis(8);

/// Called when the button went down. Decides at once if there is nothing to tell apart.
fn gesture(double: bool, hold: bool, down: &dyn Fn() -> bool, wait: &dyn Fn(Duration)) -> Gesture {
    let mut t = Duration::ZERO;
    if !double && !hold {
        return Gesture::Press;
    }
    while down() {
        if hold && t >= HOLD {
            return Gesture::Hold;
        }
        wait(LOOK);
        t += LOOK;
    }
    if double {
        t = Duration::ZERO;
        while t < AGAIN {
            if down() {
                return Gesture::Double;
            }
            wait(LOOK);
            t += LOOK;
        }
    }
    Gesture::Press
}

fn is_down(key: u16) -> bool {
    unsafe { windows::Win32::UI::Input::KeyboardAndMouse::GetAsyncKeyState(key as i32) < 0 }
}

pub fn step(what: &str, down: bool) {
    use windows::Win32::UI::Input::KeyboardAndMouse::*;
    if let Some(k) = keys::find(what) {
        return keys::send(k, down);
    }
    let (flags, data) = match (what, down) {
        ("left", true) => (MOUSEEVENTF_LEFTDOWN, 0),
        ("left", false) => (MOUSEEVENTF_LEFTUP, 0),
        ("right", true) => (MOUSEEVENTF_RIGHTDOWN, 0),
        ("right", false) => (MOUSEEVENTF_RIGHTUP, 0),
        ("middle", true) => (MOUSEEVENTF_MIDDLEDOWN, 0),
        ("middle", false) => (MOUSEEVENTF_MIDDLEUP, 0),
        ("back", d) => (if d { MOUSEEVENTF_XDOWN } else { MOUSEEVENTF_XUP }, 1),
        ("forward", d) => (if d { MOUSEEVENTF_XDOWN } else { MOUSEEVENTF_XUP }, 2),
        _ => return,
    };
    let i = INPUT { r#type: INPUT_MOUSE, Anonymous: INPUT_0 { mi: MOUSEINPUT { dwFlags: flags, mouseData: data, ..Default::default() } } };
    unsafe {
        SendInput(&[i], std::mem::size_of::<INPUT>() as i32);
    }
}

/// Plays a macro on the PC. `go` says whether to carry on; whatever happens, nothing stays down.
fn play(m: &MacroDef, go: &dyn Fn() -> bool, act: &dyn Fn(&str, bool), wait: &dyn Fn(Duration)) {
    let rounds = match m.run.as_str() {
        "once" => 1,
        "times" => m.times as usize,
        _ => usize::MAX,
    };
    let mut held: Vec<&str> = vec![];
    // Even an empty round takes a moment, or a loop would eat the processor.
    let whole: u32 = m.steps.iter().map(|s| s.wait).sum();
    'all: for _ in 0..rounds {
        for s in &m.steps {
            if !go() {
                break 'all;
            }
            act(&s.what, s.down);
            held.retain(|h| *h != s.what);
            if s.down {
                held.push(&s.what);
            }
            let mut left = s.wait as u64;
            while left > 0 && go() {
                let now = left.min(20);
                wait(Duration::from_millis(now));
                left -= now;
            }
        }
        if whole < 10 {
            wait(Duration::from_millis(10));
        }
        if !go() {
            break;
        }
    }
    held.iter().rev().for_each(|h| act(h, false));
}

// ------------------------------------------------------------------ the running part

#[derive(Clone, Default, PartialEq, Serialize)]
pub struct State {
    pub found: bool,
    pub battery: Option<u8>,
    pub charging: bool,
    pub full: bool,
    /// the original program runs and would write over everything
    pub other: bool,
    /// bits of settings not yet in the mouse
    pub waiting: usize,
    pub error: bool,
    /// it sleeps or is switched off: things wait until it moves
    pub asleep: bool,
    /// the profile in use, which the program in front may have brought
    pub profile: usize,
    /// for each button: does it need IVY Toolbox?
    pub ours: [bool; 6],
    /// another program holds one of the media codes these buttons use
    pub taken: bool,
    /// the colors it takes from the light it follows, before they are made darker
    pub shows: Vec<String>,
    /// what the buttons sent through the Toolbox lately, to try them out
    pub last: Option<(usize, String)>,
}

#[derive(Clone)]
pub struct Gear {
    pub state: Arc<Mutex<State>>,
    pub macros: Arc<Mutex<Macros>>,
    /// the settings changed here, so the window has to hear
    pub news: Arc<AtomicBool>,
    /// send everything once more
    pub again: Arc<AtomicBool>,
    /// put the mouse back as it came
    pub reset: Arc<AtomicBool>,
    /// ask for the battery now
    pub look: Arc<AtomicBool>,
    sh: Arc<Shared>,
    /// a macro that runs until the button is pressed again
    running: Arc<Mutex<HashMap<String, Arc<AtomicBool>>>>,
    busy: Arc<[AtomicBool; 4]>,
    act: Arc<dyn Fn(Action) + Send + Sync>,
}

const OTHER: &str = "Inphic IN9 GM.exe";

/// What was sent is kept, so a restart of the PC does not write it all into the mouse again.
fn sent_file() -> PathBuf {
    crate::config::dir().join("mouse.json")
}

/// The program in front, as "GTA6.exe".
pub fn in_front() -> Option<String> {
    use windows::Win32::Foundation::CloseHandle;
    use windows::Win32::System::Threading::*;
    use windows::Win32::UI::WindowsAndMessaging::*;
    unsafe {
        let mut id = 0u32;
        GetWindowThreadProcessId(GetForegroundWindow(), Some(&mut id));
        let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, id).ok()?;
        let (mut b, mut n) = ([0u16; 1024], 1024u32);
        let ok = QueryFullProcessImageNameW(h, PROCESS_NAME_WIN32, windows::core::PWSTR(b.as_mut_ptr()), &mut n).is_ok();
        let _ = CloseHandle(h);
        ok.then(|| String::from_utf16_lossy(&b[..n as usize]).rsplit('\\').next().unwrap_or("").to_string())
    }
}

/// The profile for the program in front, else the one that was picked.
fn right_profile(g: &GearCfg, front: Option<&str>) -> usize {
    let for_it = front.filter(|_| g.by_app).and_then(|f| g.profiles.iter().position(|p| !p.app.is_empty() && p.app.eq_ignore_ascii_case(f)));
    for_it.unwrap_or(g.profile)
}

impl Gear {
    /// `act` gets the actions only the rest of the program can do.
    pub fn start(sh: Arc<Shared>, act: impl Fn(Action) + Send + Sync + 'static) -> Gear {
        let g = Gear { state: Default::default(), macros: Arc::new(Mutex::new(Macros::load())), news: Default::default(), again: Default::default(), reset: Default::default(), look: Default::default(), sh, running: Default::default(), busy: Default::default(), act: Arc::new(act) };
        let me = g.clone();
        std::thread::Builder::new().name("mouse".into()).spawn(move || me.tend()).unwrap();
        let me = g.clone();
        std::thread::Builder::new().name("mouse ear".into()).spawn(move || loop {
            if me.sh.cfg.lock().unwrap().gear.mouse {
                mouse::listen(|stage| me.stage_is(stage));
            }
            std::thread::sleep(Duration::from_secs(5));
        }).unwrap();
        g
    }

    /// Only the part that sends, for tests with the stand-in.
    #[cfg(test)]
    pub fn sender(sh: Arc<Shared>) -> std::thread::JoinHandle<()> {
        let _ = std::fs::remove_file(sent_file());
        let g = Gear { state: Default::default(), macros: Default::default(), news: Default::default(), again: Default::default(), reset: Default::default(), look: Default::default(), sh, running: Default::default(), busy: Default::default(), act: Arc::new(|_| {}) };
        std::thread::spawn(move || g.tend())
    }

    /// The DPI button was pressed: the settings follow, and nothing has to be sent.
    fn stage_is(&self, stage: usize) {
        let at = self.state.lock().unwrap().profile;
        let known = |c: &Config| c.gear.profiles.get(at).is_some_and(|p| stage < p.stages.len() && p.stage != stage);
        if known(&self.sh.cfg.lock().unwrap()) {
            self.sh.change(|c| c.gear.profiles[at].stage = stage);
            self.news.store(true, Relaxed);
        }
    }

    /// Once a second: is there something to send? Costs nothing when nothing changed.
    /// Keeps the mouse as it should be. Looks up 20 times a second whether a setting changed,
    /// which costs nothing, and does the rest only twice a second or when there is something to do.
    fn tend(&self) {
        /// from a new preset, effect or darkness until it goes to the mouse: enough for the few
        /// changes that belong together to arrive
        const SOON: Duration = Duration::from_millis(100);
        /// a color or slider someone may still be moving
        const SETTLED: Duration = Duration::from_millis(350);
        /// everything that is not light
        const REST: Duration = Duration::from_millis(800);
        /// between two lights
        const GAP: Duration = Duration::from_millis(200);

        let mut sent: BTreeMap<String, String> = std::fs::read(sent_file()).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
        let mut dev: Option<Mouse> = None;
        let (mut searched, mut asked) = (None::<Instant>, None::<Instant>);
        let (mut rev, mut on, mut by_app, mut watched) = (u64::MAX, false, false, false);
        let (mut blocks, mut carried, mut profile) = (Vec::<Block>::new(), [None; 6], usize::MAX);
        let mut front = (None, 0);
        // from when on the light and the rest may go
        let mut from = (Instant::now(), Instant::now());
        let (mut light_at, mut asleep, mut naps, mut other) = (None::<Instant>, false, 0, false);
        let mut keys_set = [None; 6];
        // The light it follows, since which state of the settings, and when it was last looked at.
        let (mut pace, mut source, mut since, mut paced) = (Pace::new(), Follow::Own, 0, Instant::now());
        let mut config = Config::default();
        let (mut slow, mut other_at) = (None::<Instant>, None::<Instant>);
        while !self.sh.quit.load(Relaxed) {
            std::thread::sleep(Duration::from_millis(if on || watched { 50 } else { 500 }));
            let past = |t: Option<Instant>, ms: u64| t.is_none_or(|t| t.elapsed() >= Duration::from_millis(ms));
            let r = self.sh.rev.load(Relaxed);
            let (changed, tick) = (r != rev, past(slow, 500));
            let live = self.sh.gear_ask.load(Relaxed) != 0 && paced.elapsed() >= Duration::from_millis(100);
            let differs = |b: &Block, sent: &BTreeMap<String, String>| sent.get(&b.id) != Some(&b.mark());
            let ready = |b: &Block, (light, rest): (Instant, Instant), light_at: Option<Instant>| if b.id == "light" { Instant::now() >= light && past(light_at, GAP.as_millis() as u64) } else { Instant::now() >= rest };
            // Nothing can be sent now: then twice a second is enough.
            let able = dev.is_some() && !other && !(asleep && !past(asked, 400));
            if !(changed || tick || live || on && able && blocks.iter().any(|b| differs(b, &sent) && ready(b, from, light_at))) {
                continue;
            }
            if tick {
                slow = Some(Instant::now());
            }
            if changed || tick {
                watched = self.sh.gear_view.load(Relaxed);
                let c = self.sh.cfg.lock().unwrap();
                (on, by_app) = (c.gear.mouse, c.gear.by_app);
            }
            if !on && !watched {
                if keys_set != [None; 6] {
                    keys_set = [None; 6];
                    crate::sys::carriers(0);
                }
                rev = u64::MAX;
                dev = None;
                self.sh.gear_ask.store(0, Relaxed);
                continue;
            }
            // Switching with programs: only once one has been in front for two looks.
            if by_app && tick {
                let now = in_front();
                front = if front.0 == now { (now, 1) } else { (now, 0) };
            }
            let now = if changed || tick { right_profile(&self.sh.cfg.lock().unwrap().gear, front.0.as_deref()) } else { profile };
            if changed || (now != profile && (front.1 == 1 || !by_app)) {
                rev = r;
                if front.1 == 1 || !by_app || profile == usize::MAX {
                    profile = now;
                }
                let old = std::mem::replace(&mut config, self.sh.cfg.lock().unwrap().clone());
                // Something else to follow: its first color counts at once.
                let to = followed(&config);
                let look = |c: &Config| (c.mode.clone(), c.modes.get(&c.mode).map(|m| (m.colors.clone(), m.vals.clone())), c.glow.mode.clone(), c.glow.together, c.sync.preset.clone(), c.mine.at);
                if to != source || matches!(to, Follow::Live(_)) && look(&old) != look(&config) {
                    (source, since) = (to, r);
                    pace.fresh();
                }
                self.sh.gear_ask.store(if let (Follow::Live(who), true) = (&source, on) { *who } else { 0 }, Relaxed);
                let was = std::mem::take(&mut blocks);
                (blocks, carried) = wanted(&config, profile, &self.macros.lock().unwrap(), pace.has);
                // Only what really became different waits again.
                let new = |b: &&Block| !was.contains(b);
                if blocks.iter().filter(new).any(|b| b.id == "light") {
                    let (a, b) = (&old.gear.mouse_light, &config.gear.mouse_light);
                    let moving = look(&old) == look(&config) && (&a.colors, a.speed, a.bright) != (&b.colors, b.speed, b.bright);
                    from.0 = Instant::now() + if moving { SETTLED } else { SOON };
                }
                if blocks.iter().filter(new).any(|b| b.id != "light") {
                    from.1 = Instant::now() + REST;
                }
            }
            if self.sh.gear_ask.load(Relaxed) != 0 {
                let dt = std::mem::replace(&mut paced, Instant::now()).elapsed().as_secs_f32().min(2.0);
                let shines = self.sh.gear_live.lock().unwrap().filter(|l| l.0 >= since).map(|l| l.1);
                if pace.look(shines, dt) {
                    blocks.retain(|b| b.id != "light");
                    blocks.extend(light_block(&config, pace.has));
                    from.0 = Instant::now();
                }
            }
            if on && carried != keys_set {
                keys_set = carried;
                crate::sys::carriers(carried.iter().flatten().fold(0, |m, k| m | 1 << k));
            }
            if dev.is_none() && past(searched, if watched || on && blocks.iter().any(|b| differs(b, &sent)) { 2000 } else { 10_000 }) {
                searched = Some(Instant::now());
                dev = Mouse::connect();
            }
            if self.again.swap(false, Relaxed) {
                sent.clear();
            }
            let mut due = on && (self.reset.load(Relaxed) || blocks.iter().any(|b| differs(b, &sent) && ready(b, from, light_at)));
            // Never beside the original program: looked up every time before something is sent.
            // One that sleeps is asked more often at first, since it is mostly about to be moved.
            let nap = if naps < 20 { 400 } else { 2000 };
            due &= dev.is_some() && (!asleep || past(asked, nap));
            if (due || watched) && past(other_at, if other { 1000 } else if due { 0 } else { 2000 }) {
                other_at = Some(Instant::now());
                other = !crate::sys::find_processes(OTHER).is_empty();
            }
            due &= !other;
            let mut lost = false;
            let mut battery = None;
            if let Some(m) = &mut dev {
                // The battery: every five minutes, each minute while someone looks. And before
                // sending: what is sent to a sleeping mouse is lost.
                let wait = match (due, asleep) {
                    (true, true) => nap,
                    (true, false) => 3000,
                    _ => if watched { 60_000 } else { 300_000 },
                };
                if self.look.swap(false, Relaxed) || past(asked, wait) {
                    asked = Some(Instant::now());
                    match m.status() {
                        Ok(s) => {
                            asleep = s.is_none();
                            naps = if asleep { naps + 1 } else { 0 };
                            battery = s;
                        }
                        Err(()) => lost = true,
                    }
                }
                due &= !lost && !asleep;
                if due && self.reset.swap(false, Relaxed) {
                    let ok = m.send(&Block { id: "reset".into(), command: 0x0F, parts: vec![vec![1, 1, 0xFF]] });
                    std::thread::sleep(Duration::from_millis(500));
                    sent.clear();
                    lost = !ok;
                }
                if due && !lost {
                    // The light first: that is what someone is waiting to see.
                    let mut now: Vec<&Block> = blocks.iter().filter(|b| differs(b, &sent) && ready(b, from, light_at)).collect();
                    now.sort_by_key(|b| b.id != "light");
                    for b in now {
                        // Forgotten first: a message that got lost halfway is sent again.
                        let was = sent.remove(&b.id);
                        let first = if b.id == "light" { mouse::light_before(b, was.as_ref()) } else { None };
                        if !first.is_none_or(|f| m.send(&f)) || !m.send(b) {
                            lost = true;
                            break;
                        }
                        if b.id == "light" {
                            light_at = Some(Instant::now());
                        }
                        sent.insert(b.id.clone(), b.mark());
                        write_file(&sent_file(), &sent);
                    }
                }
            }
            if lost {
                dev = None;
            }
            let shows = match shown(&config, pace.has) {
                _ if source == Follow::Own => vec![],
                Some(("stream", _)) => ["#ff0000", "#ffd500", "#00ff40", "#00b0ff", "#b000ff"].map(String::from).to_vec(),
                Some((_, p)) => p.iter().map(|c| c.hex()).collect(),
                None => vec![],
            };
            let mut st = self.state.lock().unwrap();
            if let Some(s) = battery {
                (st.battery, st.charging, st.full) = (Some(s.battery), s.charging, s.full);
            }
            (st.found, st.error, st.other, st.asleep) = (dev.is_some(), lost, other, asleep);
            st.profile = if profile == usize::MAX { 0 } else { profile };
            st.waiting = if on { blocks.iter().filter(|b| differs(b, &sent)).count() } else { 0 };
            st.ours = carried.map(|k| k.is_some());
            st.taken = !crate::sys::CARRIERS_OK.load(Relaxed);
            if st.shows != shows || changed {
                // The keyboard may shine like the mouse.
                let own = || config.gear.mouse_light.colors.clone();
                let list = if !shows.is_empty() { shows.clone() } else if source == Follow::Off { vec![] } else { own() };
                *self.sh.mouse_now.lock().unwrap() = list.iter().filter_map(|c| from_hex(c)).collect();
            }
            st.shows = shows;
        }
    }

    /// A button that needs the Toolbox went down. Returns at once.
    pub fn pressed(&self, carrier: usize) {
        if carrier >= 4 || self.busy[carrier].swap(true, Relaxed) {
            return;
        }
        let me = self.clone();
        std::thread::spawn(move || {
            me.answer(carrier);
            me.busy[carrier].store(false, Relaxed);
        });
    }

    /// Something a key of the keyboard asks for.
    pub fn for_key(&self, a: &Action, down: &dyn Fn() -> bool) {
        self.run(a, down);
    }

    fn answer(&self, carrier: usize) {
        let i = carrier + FIRST_CARRIED;
        let at = self.state.lock().unwrap().profile;
        let (b, paused) = {
            let c = self.sh.cfg.lock().unwrap();
            (c.gear.profiles.get(at).and_then(|p| p.buttons.get(i)).cloned().unwrap_or_default(), c.gear.paused)
        };
        let key = CARRIERS[carrier].1;
        let down = || is_down(key);
        let g = gesture(!b.double.none(), !b.hold.none(), &down, &std::thread::sleep);
        let a = match g {
            Gesture::Press => b.press,
            Gesture::Double => b.double,
            Gesture::Hold => b.hold,
        };
        self.state.lock().unwrap().last = Some((i, match g { Gesture::Press => "press", Gesture::Double => "double", Gesture::Hold => "hold" }.into()));
        // Resuming has to work while paused.
        if a.none() || paused && a.id != "gear_pause" {
            return;
        }
        self.run(&a, &down);
    }

    fn run(&self, a: &Action, down: &dyn Fn() -> bool) {
        let tap = |mods: u8, key: u8| {
            let list: Vec<&keys::Key> = keys::KEYS.iter().filter(|k| k.modifier().is_some_and(|m| m & mods != 0)).chain(keys::KEYS.iter().filter(|k| key != 0 && k.usb == key)).collect();
            list.iter().for_each(|k| keys::send(k, true));
            std::thread::sleep(Duration::from_millis(30));
            list.iter().rev().for_each(|k| keys::send(k, false));
        };
        let click = |what: &str| {
            step(what, true);
            std::thread::sleep(Duration::from_millis(20));
            step(what, false);
        };
        let Some(d) = def(&a.id) else { return };
        match d.how {
            Letter(m, c) => tap(m, keys::typing(c).usb),
            Combo(m, k) => tap(m, k),
            Keys => {
                if let Some((m, k)) = keys::combo(&a.arg) {
                    tap(m, k)
                }
            }
            Macro => self.play_macro(&a.arg, down),
            Fire => {
                for n in 0u32.. {
                    if a.times > 0 && n >= a.times as u32 || a.times == 0 && !down() && n > 0 {
                        break;
                    }
                    click("left");
                    std::thread::sleep(Duration::from_millis(a.every as u64));
                }
            }
            Code([0x10, ..]) => click(d.id),
            Code([0x30, ..]) => (0..3).for_each(|_| {
                click("left");
                std::thread::sleep(Duration::from_millis(50));
            }),
            // Media keys Windows knows by number.
            Code([0x80, usage, _]) => {
                let vk = match usage { 0xCD => 0xB3, 0xB5 => 0xB0, 0xB6 => 0xB1, 0xB7 => 0xB2, 0xE9 => 0xAF, 0xEA => 0xAE, _ => 0xAD };
                crate::sys::tap(vk);
            }
            Us if d.id == "open" => open(&a.arg),
            // DPI from here means another stage, which goes the way of any other setting.
            Code([0x40, ..]) => self.other_stage(d.id),
            Dpi | Code(_) => {}
            Us => (self.act)(a.clone()),
        }
    }

    fn other_stage(&self, how: &str) {
        let at = self.state.lock().unwrap().profile;
        self.sh.change(|c| {
            if let Some(p) = c.gear.profiles.get_mut(at) {
                let n = p.stages.len();
                p.stage = match how {
                    "dpi_up" => (p.stage + 1).min(n - 1),
                    "dpi_down" => p.stage.saturating_sub(1),
                    _ => (p.stage + 1) % n,
                };
            }
        });
        self.news.store(true, Relaxed);
    }

    fn play_macro(&self, id: &str, down: &dyn Fn() -> bool) {
        let Some(m) = self.macros.lock().unwrap().get(id).cloned() else { return };
        if m.run != "again" {
            let held = m.run == "held";
            let paused = || self.sh.quit.load(Relaxed);
            return play(&m, &|| !paused() && (!held || down()), &step, &std::thread::sleep);
        }
        let mut all = self.running.lock().unwrap();
        if let Some(stop) = all.remove(id) {
            stop.store(true, Relaxed);
            return;
        }
        let stop = Arc::new(AtomicBool::new(false));
        all.insert(id.into(), stop.clone());
        let me = self.clone();
        std::thread::spawn(move || {
            play(&m, &|| !stop.load(Relaxed) && !me.sh.quit.load(Relaxed), &step, &std::thread::sleep);
        });
    }

    /// Stops every macro that is still going round.
    pub fn stop_macros(&self) {
        self.running.lock().unwrap().drain().for_each(|(_, s)| s.store(true, Relaxed));
    }
}

/// Opens a program, file, folder or website the way a double-click would.
fn open(what: &str) {
    use windows::core::{w, HSTRING, PCWSTR};
    let what = what.trim().trim_matches('"');
    if what.is_empty() {
        return;
    }
    let site = !what.contains(['\\', ':', ' ']) && what.contains('.') && !Path::new(what).exists();
    let target = if site { format!("https://{what}") } else { what.to_string() };
    let folder = Path::new(&target).parent().filter(|p| p.is_dir()).map(|p| HSTRING::from(p.as_os_str())).unwrap_or_default();
    unsafe {
        windows::Win32::UI::Shell::ShellExecuteW(None, w!("open"), &HSTRING::from(&target), PCWSTR::null(), if folder.is_empty() { PCWSTR::null() } else { PCWSTR(folder.as_ptr()) }, windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL);
    }
}

// ------------------------------------------------------------------ files

/// A profile as a file, with the macros its buttons use.
#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Export {
    /// "IVY Mouse profile" or "IVY macros"
    pub kind: String,
    pub profile: Option<Profile>,
    /// a profile of the keyboard
    pub keys: Option<crate::remap::Profile>,
    pub macros: Vec<MacroDef>,
}
pub fn export_profile(p: &Profile, macros: &Macros) -> Export {
    let used = |m: &&MacroDef| p.buttons.iter().flat_map(|b| [&b.press, &b.double, &b.hold]).any(|a| a.id == "macro" && a.arg == m.id);
    Export { kind: "IVY Mouse profile".into(), profile: Some(p.clone()), macros: macros.0.iter().filter(used).cloned().collect(), ..Default::default() }
}
pub fn export_keys(p: &crate::remap::Profile, macros: &Macros) -> Export {
    let used = |m: &&MacroDef| p.layers.iter().flat_map(|l| l.keys.values()).flat_map(|b| [&b.press, &b.double, &b.hold]).any(|a| a.id == "macro" && a.arg == m.id);
    Export { kind: "IVY Keyboard profile".into(), keys: Some(p.clone()), macros: macros.0.iter().filter(used).cloned().collect(), ..Default::default() }
}
pub fn save_export(to: &Path, e: &Export) -> bool {
    write_file(to, e)
}

/// Reads one of our files, or a profile of the original program.
pub fn read_file(p: &Path) -> Option<Export> {
    let b = std::fs::read(p).ok().filter(|b| b.len() < 4_000_000)?;
    if b.starts_with(&[0xFF, 0xFE]) {
        let (profile, _) = original(&utf16(&b))?;
        return Some(Export { profile: Some(profile), ..Default::default() });
    }
    let e: Export = serde_json::from_slice(&b).ok()?;
    e.kind.starts_with("IVY").then_some(e)
}

fn utf16(b: &[u8]) -> String {
    String::from_utf16_lossy(&b.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect::<Vec<_>>())
}

/// A profile out of the original program's own file, and the light that was in it.
fn original(text: &str) -> Option<(Profile, Light)> {
    let get = |k: &str| text.lines().find_map(|l| l.trim().strip_prefix(k)?.strip_prefix('=').map(str::trim));
    let hex = |k: &str| get(k).and_then(|v| u32::from_str_radix(v, 16).ok());
    let num = |k: &str| get(k).and_then(|v| v.parse::<u32>().ok());
    let mask = hex("DPIOffOnFlagValue")?;
    let values = mouse::dpi_values();
    let usual = Profile::default();
    let stages: Vec<Stage> = (0..mouse::STAGES)
        .filter(|i| mask >> i & 1 == 1)
        .map(|i| Stage {
            dpi: hex(&format!("XYSetting{}Value", i + 1)).and_then(|v| values.get(v as usize).copied()).unwrap_or(800),
            color: get(&format!("DPILevelIndication{i}Valuer")).map(|c| format!("#{}", c.to_lowercase())).unwrap_or_default(),
        })
        .collect();
    let buttons = (0..6)
        .map(|i| {
            let code = hex(&format!("Key{i}Value")).map(|v| [(v >> 16) as u8, (v >> 8) as u8, v as u8]);
            Button { press: code.and_then(from_code).unwrap_or_else(|| usual.buttons[i].press.clone()), ..Default::default() }
        })
        .collect();
    let mut p = Profile {
        name: get("ProfileName").unwrap_or("").into(),
        stages,
        stage: hex("CurrentDPILevelValue").unwrap_or(0) as usize,
        buttons,
        rate: match hex("PollingRateValue").map(|v| v >> 16) { Some(0) => 125, Some(1) => 250, Some(2) => 500, _ => 1000 },
        lift: num("LiftDetectionHeight").unwrap_or(2) as u8,
        debounce: num("KeyDebounce").unwrap_or(12) as u8,
        sleep: num("PowerDownTime").unwrap_or(6) as u8,
        dark: num("MoveLightingOnOffMode") == Some(1),
        wake: num("MotionWakeup") != Some(0),
        ..Default::default()
    };
    p.tidy(0);
    let mode = hex("Lighting1ModeValue").map_or(2, |v| v >> 16) as usize;
    let nth = |k: &str| get(k).and_then(|v| v.split('|').nth(mode)?.parse::<u8>().ok()).unwrap_or(1);
    let row = |k: &str| get(k).and_then(|v| v.split(';').nth(mode)).unwrap_or("").split('|').map(String::from).collect::<Vec<_>>();
    let chosen = row("Lighting1ColorSelected");
    let mut l = Light {
        effect: mouse::EFFECTS.iter().find(|e| e.mode as usize == mode).map_or("breathe", |e| e.id).into(),
        colors: row("Lighting1FixedColor").iter().zip(&chosen).filter(|(c, on)| on.as_str() == "01" && c.as_str() != "000000").map(|(c, _)| format!("#{}", c.to_lowercase())).collect(),
        speed: nth("Lighting1Speed"),
        bright: nth("Lighting1Brightness"),
        back: nth("Lighting1Direction") == 0 && mode == 1,
        follow: "own".into(),
    };
    l.colors.dedup();
    l.tidy();
    Some((p, l))
}

fn from_code(c: [u8; 3]) -> Option<Action> {
    if let Some(d) = ACTIONS.iter().find(|d| match d.how {
        Code(k) => k == c,
        Combo(m, k) => [0x70, m, k] == c,
        _ => false,
    }) {
        return Some(Action::of(d.id));
    }
    match c {
        [0x30, every, times] => Some(Action { every, times, ..Action::of("fire") }),
        [0x50, k, _] => Some(Action::with("dpi_lock", (((k as u32) + 1) * 100).to_string())),
        [0x70, m, k] => keys::combo_name(m, k).map(|s| Action::with("keys", s)),
        [0x80, 0x92, 1] => Some(Action::with("open", "calc.exe")),
        [0x80, 0x94, 1] => Some(Action::of("files")),
        _ => None,
    }
}

/// The profiles the original program shows, the one in use first in line to be used here too.
pub fn from_original() -> Option<(Vec<Profile>, usize, Light)> {
    let base = PathBuf::from(std::env::var_os("APPDATA")?);
    let dir = std::fs::read_dir(base).ok()?.flatten().map(|e| e.path()).find(|p| p.file_name().is_some_and(|n| n.to_string_lossy().starts_with("GamingMouseData")))?.join("config");
    let ini = std::fs::read(dir.join("config.ini")).ok()?;
    let ini = if ini.starts_with(&[0xFF, 0xFE]) { utf16(&ini) } else { String::from_utf8_lossy(&ini).into() };
    let num = |k: &str| ini.lines().find_map(|l| l.trim().strip_prefix(k)?.strip_prefix('=')?.trim().parse::<usize>().ok());
    let at = num("CurrentProfile").unwrap_or(0);
    let all: Vec<(Profile, Light)> = (0..num("ProfileShowCount").unwrap_or(5).clamp(1, 5)).filter_map(|i| original(&utf16(&std::fs::read(dir.join(format!("default{i}.psf"))).ok()?))).collect();
    let at = at.min(all.len().checked_sub(1)?);
    let light = all[at].1.clone();
    Some((all.into_iter().map(|p| p.0).collect(), at, light))
}

/// What the page has to know about the mouse and never changes.
pub fn about() -> &'static Value {
    static ABOUT: std::sync::OnceLock<Value> = std::sync::OnceLock::new();
    ABOUT.get_or_init(|| json!({
        "actions": ACTIONS.iter().map(|a| json!({ "id": a.id, "group": a.group, "name": a.name, "asks": a.asks, "ours": a.needs_us(), "mouse": on_mouse(a.id), "keys": on_keys(a.id) })).collect::<Vec<_>>(),
        "effects": mouse::EFFECTS.iter().map(|e| json!({ "id": e.id, "name": e.name, "colors": e.colors, "speed": e.speed })).collect::<Vec<_>>(),
        "tones": TONES.iter().map(|t| json!({ "id": t.id, "name": t.name, "about": t.about, "curve": t.curve, "level": t.level })).collect::<Vec<_>>(),
        "dpi": mouse::dpi_values(), "rates": mouse::RATES, "keys": keys::about(), "most": { "profiles": MOST_PROFILES, "macros": MOST_MACROS, "steps": mouse::MOST_STEPS },
        "original": from_original().is_some(),
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::{Cell, RefCell};

    fn cfg() -> Config {
        let mut c = Config::default();
        c.gear.tidy();
        c
    }
    fn codes(c: &Config, m: &Macros) -> Vec<[u8; 3]> {
        let (v, _) = wanted(c, c.gear.profile, m, None);
        (0..6).map(|i| { let b = &v.iter().find(|b| b.id == format!("button{i}")).unwrap().parts[0]; [b[3], b[4], b[5]] }).collect()
    }

    #[test]
    fn the_usual_mouse() {
        let c = cfg();
        assert_eq!(codes(&c, &Macros::default()), [[0x10, 1, 0], [0x10, 2, 0], [0x10, 4, 0], [0x10, 0x10, 0], [0x10, 8, 0], [0x40, 1, 0]]);
        assert!(!c.gear.mouse, "nothing is sent until the user says so");
    }

    #[test]
    fn never_without_a_left_click() {
        let mut c = cfg();
        let p = &mut c.gear.profiles[0];
        for a in ["off", "open", "right", "macro", "", "nonsense"] {
            p.buttons[0].press = Action::of(a);
            p.tidy(0);
            assert_eq!(p.buttons[0].press.id, "left", "{a}");
        }
        // Left-handed is fine.
        (p.buttons[0].press, p.buttons[1].press) = (Action::of("right"), Action::of("left"));
        p.tidy(0);
        assert_eq!((p.buttons[0].press.id.as_str(), p.buttons[1].press.id.as_str()), ("right", "left"));
        // A left click that waits for a double press does not count.
        p.buttons[1] = Button { press: Action::of("right"), ..Default::default() };
        p.buttons[2] = Button { press: Action::of("left"), hold: Action::of("mute"), ..Default::default() };
        p.tidy(0);
        assert_eq!(p.buttons[0].press.id, "left");
        // And whatever the file says, one of the codes sent is a left click.
        for text in [r#"{"buttons":[]}"#, r#"{"buttons":[{"press":{"id":"off"}},{"press":{"id":"off"}}]}"#, r#"{"buttons":[{"press":{"id":"left"},"hold":{"id":"off"}}]}"#] {
            let mut p: Profile = serde_json::from_str(text).unwrap();
            p.tidy(0);
            c.gear.profiles[0] = p;
            assert!(codes(&c, &Macros::default()).contains(&[0x10, 1, 0]), "{text}");
        }
    }

    #[test]
    fn the_mouse_does_what_it_can_and_the_rest_comes_to_us() {
        let mut c = cfg();
        let mut m = Macros(vec![MacroDef { id: "a".into(), steps: vec![MacroStep { what: "KeyE".into(), down: true, wait: 30 }, MacroStep { what: "KeyE".into(), down: false, wait: 0 }], ..Default::default() }]);
        m.tidy();
        let b = &mut c.gear.profiles[0].buttons;
        b[2].press = Action::with("macro", "a");
        b[3].press = Action::with("open", "notepad.exe");
        b[4].press = Action::with("keys", "ControlLeft+KeyC");
        b[5] = Button { press: Action::of("play"), double: Action::of("next"), hold: Action::default() };
        let (v, carried) = wanted(&c, 0, &m, None);
        assert_eq!(carried, [None, None, None, Some(1), None, Some(3)]);
        let at = |id: &str| v.iter().position(|b| b.id == id).unwrap();
        assert!(at("macro3") < at("button2"), "the macro is there before its button");
        let k = codes(&c, &m);
        assert_eq!((k[2], k[3], k[4], k[5]), ([0x90, 0x23, 1], CARRIERS[1].0, [0x70, 1, 6], CARRIERS[3].0));
        // Without its macro the button still comes to us, and a first button stays a click.
        m.set_for_test(vec![]);
        c.gear.profiles[0].buttons[1].press = Action::with("macro", "a");
        assert_eq!(codes(&c, &m)[1], [0x10, 2, 0]);
    }

    #[test]
    fn a_macro_the_mouse_cannot_keep_is_played_here() {
        let s = |what: &str, down, wait| MacroStep { what: what.into(), down, wait };
        let ok = MacroDef { steps: vec![s("KeyA", true, 10), s("KeyA", false, 4095)], ..Default::default() };
        assert!(ok.in_mouse(1).is_some());
        for steps in [vec![s("KeyA", true, 10)], vec![s("KeyA", true, 1), s("KeyA", false, 5000)], vec![], (0..126).map(|i| s("KeyA", i % 2 == 0, 1)).collect()] {
            assert!(MacroDef { steps, ..Default::default() }.in_mouse(1).is_none());
        }
    }

    #[test]
    fn a_macro_never_leaves_a_key_down() {
        let s = |what: &str, down, wait| MacroStep { what: what.into(), down, wait };
        let m = MacroDef { steps: vec![s("ShiftLeft", true, 50), s("KeyA", true, 50), s("KeyA", false, 0)], run: "held".into(), ..Default::default() };
        for stop_after in 0..12 {
            let (left, log) = (Cell::new(stop_after), RefCell::new(BTreeMap::new()));
            play(&m, &|| { left.set(left.get() - 1); left.get() > 0 }, &|w, d| { log.borrow_mut().insert(w.to_string(), d); }, &|_| {});
            assert!(log.borrow().values().all(|d| !d), "{stop_after}: {log:?}");
        }
        let n = Cell::new(0);
        play(&MacroDef { run: "times".into(), times: 3, steps: vec![s("left", true, 0), s("left", false, 0)], ..Default::default() }, &|| true, &|_, _| n.set(n.get() + 1), &|_| {});
        assert_eq!(n.get(), 6);
    }

    #[test]
    fn press_double_press_and_hold() {
        // Pressed and let go at these moments, in ms.
        let try_it = |double, hold, times: &[(u64, u64)]| {
            let t = Cell::new(0u64);
            let g = gesture(double, hold, &|| times.iter().any(|(a, b)| (*a..*b).contains(&t.get())), &|d| t.set(t.get() + d.as_millis() as u64));
            (g, t.get())
        };
        assert_eq!(try_it(false, false, &[(0, 900)]), (Gesture::Press, 0), "no waiting if there is only one action");
        assert_eq!(try_it(true, true, &[(0, 80)]).0, Gesture::Press);
        assert_eq!(try_it(true, true, &[(0, 80), (200, 260)]).0, Gesture::Double);
        assert_eq!(try_it(true, true, &[(0, 900)]).0, Gesture::Hold);
        assert_eq!(try_it(true, false, &[(0, 900)]).0, Gesture::Press);
        let (g, t) = try_it(false, true, &[(0, 80)]);
        assert!(g == Gesture::Press && t < 100, "without a double press it acts on letting go");
    }

    #[test]
    fn the_light_follows_the_others() {
        let mut c = cfg();
        c.gear.mouse_tone = "full".into();
        c.gear.mouse_light = Light { effect: "steady".into(), colors: vec!["#00ff00".into()], ..Default::default() };
        let color = |c: &Config| { let b = light_block(c, None).unwrap().parts[0].clone(); (b[2], [b[4], b[5], b[6]]) };
        assert_eq!(color(&c), (3, [0, 255, 0]));
        c.gear.mouse_light.follow = "light".into();
        c.mode = "solid".into();
        c.modes.entry("solid".into()).or_default().colors = vec!["#0a0002".into(), "#ff5a00".into()];
        assert_eq!(color(&c), (3, [10, 0, 2]), "One Color shows only the first");
        c.mode = "galaxy".into();
        c.modes.entry("galaxy".into()).or_default().colors = vec!["#0a0002".into(), "#ff5a00".into()];
        let (_, [r, g, b]) = color(&c);
        assert!(r > 240 && (70..150).contains(&g) && b < 60, "the color that stands out, not the dark one: {r} {g} {b}");
        c.on = false;
        assert_eq!(light_block(&c, None).unwrap().parts[0][2], 0);
        c.gear.mouse_light.follow = "halo".into();
        c.halo.look.colors = vec!["#ff0000".into()];
        assert_eq!(color(&c), (3, [255, 0, 0]));
        // The live screen: nothing is made up before it is known.
        c.on = true;
        c.gear.mouse_light.follow = "light".into();
        c.mode = "sync".into();
        assert!(light_block(&c, None).is_none());
        assert_eq!(light_block(&c, Some(C(0.0, 0.0, 1.0))).unwrap().parts[0][2..7], [3, 0x22, 0, 0, 255]);
    }

    /// Every ready-made preset, with the mouse following the strip and following the PC, and with
    /// its own effect switched off: it always shines, and in the color of the preset.
    #[test]
    fn it_follows_every_preset() {
        for p in crate::presets::PRESETS {
            let sh = Shared::default();
            sh.change(|c| (c.gear.mouse_light.effect, c.gear.mouse_tone) = ("off".into(), "full".into()));
            crate::presets::apply(&sh, p.id);
            let mut got = vec![];
            for (who, name) in [(1, "light"), (2, "glow")] {
                sh.change(|c| c.gear.mouse_light.follow = name.into());
                let c = sh.cfg.lock().unwrap().clone();
                let f = followed(&c);
                assert!(!matches!(f, Follow::Own | Follow::Off), "{} {name}", p.id);
                let live = ["screen", "load"].contains(&p.id);
                assert_eq!(live, f == Follow::Live(who), "{} {name}", p.id);
                let b = light_block(&c, Some(C(0.0, 1.0, 0.0))).unwrap().parts[0].clone();
                assert!(b[2] != 0, "{} {name}: dark", p.id);
                got.push(if live { b[4..7].to_vec() } else { b });
            }
            assert_eq!(got[0], got[1], "{}: strip and PC show the same", p.id);
        }
    }

    #[test]
    fn the_typical_color_is_the_one_you_see() {
        let hue = |id: &str, colors: &[&str]| match typical(id, &crate::config::ModeCfg { colors: colors.iter().map(|s| s.to_string()).collect(), ..Default::default() }) {
            Follow::Colors(_, c) => (hue_sat_val(c).0 * 360.0) as i32,
            f => panic!("{id}: {f:?}"),
        };
        assert!((10..40).contains(&hue("fire", &[])));
        assert!((255..320).contains(&hue("galaxy", &[])), "violet, although blue is in its list");
        assert!((190..230).contains(&hue("ocean", &[])));
        assert_eq!(hue("spin", &["#00ff00"]), 120);
        assert_eq!(typical("rainbow", &Default::default()), Follow::Colorful);
        assert_eq!(typical("chip", &Default::default()), Follow::Colorful);
        // A dark color someone picked stays dark.
        let Follow::Colors(_, c) = typical("solid", &crate::config::ModeCfg { colors: vec!["#400000".into()], ..Default::default() }) else { panic!() };
        assert!(c.peak() < 0.3);
    }

    #[test]
    fn a_live_color_comes_through_but_is_not_written_all_the_time() {
        let (green, yellow, red) = (C(0.1, 1.0, 0.0), C(1.0, 0.85, 0.0), C(1.0, 0.1, 0.2));
        let mut p = Pace::new();
        // The first one quickly, then nothing as long as it is about the same.
        assert_eq!((0..10).filter(|_| p.look(Some(green), 0.5)).count(), 1);
        assert!(!(0..200).any(|k| p.look(Some(C(0.1 + (k % 5) as f32 * 0.03, 1.0, 0.0)), 0.5)));
        // A short flash is not worth it, a color that stays is.
        assert!(!(0..4).any(|_| p.look(Some(red), 0.5)) && !p.look(Some(green), 0.5));
        assert_eq!((0..10).position(|_| p.look(Some(yellow), 0.5)), Some(6));
        // Another preset: at once again.
        p.fresh();
        assert!(p.look(Some(red), 0.1));
        // A slow drift from green to red arrives in the end.
        p.fresh();
        for k in 0..2400 {
            p.look(Some(mix(green, red, k as f32 / 2399.0)), 0.5);
        }
        assert!((p.has.unwrap().0 - red.0).abs() < 0.23 && (p.has.unwrap().1 - red.1).abs() < 0.23);
        // A wild screen for five hours: at most the six in hand and thirty an hour.
        let mut p = Pace::new();
        let n = (0..36000).filter(|k| p.look(Some([green, red, C(0.0, 0.0, 1.0)][k / 9 % 3]), 0.5)).count();
        assert!((100..=158).contains(&n), "{n}");
        assert!(!p.look(None, 0.5));
    }

    #[test]
    fn every_tone_is_darker_than_the_last_and_keeps_the_color() {
        let order = ["full", "soft", "natural", "dim", "deep", "night"];
        assert!(order.len() == TONES.len() && order.iter().all(|o| TONES.iter().any(|t| t.id == *o)));
        for hex in ["#ff0000", "#ff7b00", "#ffffff", "#9742ff", "#123456", "#010000"] {
            let c = from_hex(hex).unwrap();
            let all: Vec<C> = order.iter().map(|o| toned(c, o)).collect();
            assert_eq!(all[0].bytes(), c.bytes());
            for w in all.windows(2) {
                assert!(w[1].peak() < w[0].peak() || c.peak() < 0.05, "{hex}");
            }
            // The strongest part stays the strongest, and it never goes out.
            for d in &all {
                assert!(d.peak() * 255.0 > 0.9 && (c.0 - c.2) * (d.0 - d.2) >= 0.0 && (c.1 - c.2) * (d.1 - d.2) >= 0.0, "{hex}");
            }
        }
        assert_eq!(toned(C(0.0, 0.0, 0.0), "night").peak(), 0.0);
    }

    #[test]
    fn the_tone_reaches_every_color_the_mouse_shows() {
        let mut c = cfg();
        assert_eq!(c.gear.mouse_tone, "natural");
        for follow in ["own", "light", "glow", "halo"] {
            for effect in ["steady", "breathe"] {
                c.mode = "lava".into();
                c.gear.mouse_light = Light { effect: effect.into(), follow: follow.into(), colors: vec!["#ff7b00".into()], ..Default::default() };
                let peak = |c: &Config| { let b = light_block(c, None).unwrap().parts[0].clone(); *b[if effect == "steady" { 4 } else { 5 }..].iter().max().unwrap() };
                c.gear.mouse_tone = "full".into();
                let full = peak(&c);
                c.gear.mouse_tone = "dim".into();
                assert!(peak(&c) < full / 2 && peak(&c) > 0, "{follow} {effect}");
            }
        }
        let dpi = |c: &Config| wanted(c, 0, &Macros::default(), None).0.iter().find(|b| b.id == "dpi_colors").unwrap().parts[0][2];
        assert!(dpi(&c) < 100);
    }

    #[test]
    fn the_program_in_front_brings_its_profile() {
        let mut g = GearCfg { profiles: vec![Profile::default(), Profile { app: r"C:\Games\GTA6.exe".into(), ..Default::default() }], ..Default::default() };
        g.tidy();
        assert_eq!(g.profiles[1].app, "GTA6.exe");
        assert_eq!(right_profile(&g, Some("gta6.exe")), 0, "only if switched on");
        g.by_app = true;
        assert_eq!((right_profile(&g, Some("gta6.exe")), right_profile(&g, Some("notepad.exe")), right_profile(&g, None)), (1, 0, 0));
    }

    #[test]
    fn reads_the_original_programs_profiles() {
        let text = "\u{feff}[Setting]\r\nProfileName=Profile1\r\nMoveLightingOnOffMode=0\r\nPowerDownTime=6\r\nLiftDetectionHeight=2\r\nKeyDebounce=12\r\nMotionWakeup=1\r\nDPIOffOnFlagValue=06\r\n\tXYSetting1Value=0006\r\n\tXYSetting2Value=0030\r\n\tXYSetting3Value=0004\r\n\tCurrentDPILevelValue=00\r\n\tDPILevelIndication1Valuer=FF0000\r\n\tDPILevelIndication2Valuer=00FF00\r\n\tPollingRateValue=03438B\r\n\tLighting1ModeValue=020000\r\n\tLighting1Speed=01|01|00|01\r\n\tLighting1Brightness=01|01|01|03\r\n\tLighting1ColorSelected=00;00;01|01|00\r\n\tLighting1FixedColor=000000;000000;0000FF|0000FF|FF0000\r\n\tKey0Value=100100\r\n\tKey1Value=100200\r\n\tKey2Value=100400\r\n\tKey3Value=80B500\r\n\tKey4Value=80B600\r\n\tKey5Value=80CD00\r\n";
        let (p, l) = original(text).unwrap();
        assert_eq!(p.stages.iter().map(|s| (s.dpi, s.color.as_str())).collect::<Vec<_>>(), [(5000, "#ff0000"), (600, "#00ff00")]);
        assert_eq!((p.rate, p.stage, p.sleep, p.lift, p.debounce, p.wake, p.dark), (1000, 0, 6, 2, 12, true, false));
        assert_eq!(p.buttons.iter().map(|b| b.press.id.as_str()).collect::<Vec<_>>(), ["left", "right", "middle", "next", "previous", "play"]);
        assert_eq!((l.effect.as_str(), l.colors, l.speed, l.bright), ("breathe", vec!["#0000ff".to_string()], 0, 1));
        assert!(original("something else").is_none());
    }

    #[test]
    fn what_goes_out_comes_back() {
        for a in ACTIONS.iter().filter(|a| matches!(a.how, Code(_) | Combo(..)) && a.id != "triple") {
            let (code, _) = native(&Action::of(a.id), 1, &Macros::default()).unwrap();
            assert_eq!(from_code(code).unwrap().id, a.id);
        }
        assert_eq!(native(&Action::with("dpi_lock", "400"), 1, &Macros::default()).unwrap().0, [0x50, 3, 0]);
        assert_eq!(from_code([0x50, 3, 0]).unwrap().arg, "400");
        // No shortcut a button can be given is mistaken for one of our own.
        for a in ACTIONS.iter().filter(|a| !a.needs_us()) {
            if let Some((code, _)) = native(&Action::of(a.id), 1, &Macros::default()) {
                assert!(CARRIERS.iter().all(|c| c.0 != code));
            }
        }
    }

    /// Presses the four media keys the way the mouse does. Needs a desktop, and no other copy
    /// holding them: `cargo test --lib -- --ignored carriers`
    #[test]
    #[ignore]
    fn carriers_arrive_with_their_release() {
        use std::sync::mpsc::channel;
        use windows::Win32::UI::Input::KeyboardAndMouse::*;
        let (tx, rx) = channel();
        let tx = Mutex::new(tx);
        crate::sys::listen(Box::new(move |n| {
            let _ = tx.lock().unwrap().send(n);
        }));
        std::thread::sleep(Duration::from_millis(300));
        crate::sys::carriers(0b1111);
        std::thread::sleep(Duration::from_millis(200));
        assert!(crate::sys::CARRIERS_OK.load(Relaxed), "another program holds one of the keys");
        let key = |vk: u16, up: bool| unsafe {
            let i = INPUT { r#type: INPUT_KEYBOARD, Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: VIRTUAL_KEY(vk), dwFlags: if up { KEYEVENTF_KEYUP } else { KEYBD_EVENT_FLAGS(0) }, ..Default::default() } } };
            SendInput(&[i], std::mem::size_of::<INPUT>() as i32);
        };
        for (i, (_, vk)) in CARRIERS.iter().enumerate() {
            key(*vk, false);
            assert_eq!(rx.recv_timeout(Duration::from_secs(1)), Ok(crate::sys::News::Mouse(i)));
            std::thread::sleep(Duration::from_millis(60));
            assert!(is_down(*vk), "held is seen");
            key(*vk, true);
            std::thread::sleep(Duration::from_millis(30));
            assert!(!is_down(*vk), "letting go is seen");
        }
        crate::sys::carriers(0);
        std::thread::sleep(Duration::from_millis(100));
    }

    /// Not a check: writes what the window gets, to look at the page in a browser.
    /// `IVY_SAMPLE=file cargo test --lib -- --ignored sample`, with `IVY_VIEW=bar` for another page.
    #[test]
    #[ignore]
    fn sample() {
        let Some(to) = std::env::var_os("IVY_SAMPLE") else { return };
        // The settings of this copy, so the pictures show what the user sees.
        let mut c = std::fs::read("app/data/config.json").ok().and_then(|b| serde_json::from_slice::<Config>(&b).ok()).unwrap_or_else(cfg).tidy();
        let c_ui = c.ui.clone();
        let mine = crate::mine::summary(&c);
        c.mine = Default::default();
        c.gear.mouse = std::env::var_os("IVY_NEW").is_none();
        let p = c.gear.profile;
        let b = &mut c.gear.profiles[p].buttons;
        b[3].press = Action::with("macro", "a");
        b[4] = Button { press: Action::of("play"), double: Action::of("next"), hold: Action::with("preset", "fire") };
        let m = MacroDef { id: "a".into(), name: "Reload and run".into(), steps: vec![MacroStep { what: "KeyR".into(), down: true, wait: 40 }, MacroStep { what: "KeyR".into(), down: false, wait: 200 }], ..Default::default() };
        let library: Vec<Value> = crate::loops::LOOPS.iter().map(|l| json!({ "id": format!("ivy:{}", l.id), "name": l.name, "group": if l.id.starts_with("claude") { "Claude" } else { "IVY Loops" }, "still": false })).collect();
        c.keyboard.on = std::env::var_os("IVY_NEW").is_none();
        c.keyboard.active = true;
        c.keyboard.own = Some(crate::board::Report { mode: 16, group: 1, slow: 3, bright: 5, multi: false, color: [122, 44, 255] });
        let key = |press: Action, hold: Action| Button { press, hold, ..Default::default() };
        let layer = |name: &str, keys: Vec<(&str, Button)>| crate::remap::Layer { name: name.into(), keys: keys.into_iter().map(|(k, b)| (k.to_string(), b)).collect() };
        c.keyboard.profiles[0].layers = vec![layer("Normal", vec![("CapsLock", key(Action::with("keys", "Escape"), Action::with("layer", "1"))), ("Backquote", key(Action::with("macro", "a"), Default::default())), ("PageUp", key(Action::of("louder"), Default::default()))]), layer("Arrows", vec![("KeyI", key(Action::with("keys", "ArrowUp"), Default::default()))])];
        let v = json!({ "keyboard": crate::keyboard::about(), "board": crate::keyboard::State { found: true, ..Default::default() }, "gear": about(), "macros": [m], "mouse": State { found: true, battery: Some(85), ..Default::default() }, "presets_sync": crate::presets::PRESETS, "mine": mine, "modes": crate::modes::about(), "view": std::env::var("IVY_VIEW").unwrap_or("home".into()), "dress": crate::outfit::state(&{ let mut c = c.clone(); c.mine.tidy(); c }), "outfits": crate::outfit::about(), "bar": { "there": true, "runs": true, "cfg": crate::bar::BarCfg { on: true, ..Default::default() }, "presets": crate::bar::presets() },
            "displays": [{ "name": "a", "primary": true, "x": 0, "y": 0, "w": 3440, "h": 1440, "label": "1: 3440 × 1440, main" }, { "name": "b", "primary": false, "x": -1440, "y": -500, "w": 1440, "h": 2560, "label": "2: 1440 × 2560" }, { "name": "c", "primary": false, "x": 3440, "y": 0, "w": 2560, "h": 1440, "label": "3: 2560 × 1440" }],
            "screens": [{ "name": "Main monitor", "real": true }, { "name": "Second monitor", "real": true }, { "name": "Third monitor", "real": false }], "auto": true, "theirs": false, "touch": crate::touch::State { engine: true, paired: true, name: "POCO X8 Pro".into(), step: "closed".into(), here: Some(true), input: Some(true), ..Default::default() }, "touch_about": crate::touch::about(), "rgb_auto": false,
            "strip": { "connected": true, "lamps": 71, "waited": true, "heat": true, "temp": 47, "gpu": { "busy": 0.31, "temp": 52, "vram": 0.4, "gb": 9.6, "vram_temp": 60 }, "load": [18, 42], "key_ok": true, "main_key_ok": true, "side": true, "pc": { "board": true, "ram_helper": true, "pawnio": true, "key_ok": true, "ram": { "leds": [10, 10] } } },
            "library": library, "frames": [], "presets": crate::overlay::PRESETS.iter().map(|p| json!({ "id": p.0, "name": p.1, "items": crate::overlay::preset(p.0) })).collect::<Vec<_>>(), "fonts": crate::overlay::FONTS.iter().map(|f| json!([f.0, f.1])).collect::<Vec<_>>(),
            "cool": { "on": true, "heat": true }, "spots": c.glow.parts.iter().map(crate::glow::spots).collect::<Vec<_>>(), "rings": c.glow.parts.iter().map(crate::glow::circle).collect::<Vec<_>>(), "halo": crate::halo::about(), "room": { "link": "on", "lit": true, "now": "#9742ff", "key_ok": true }, "aspect": 2.39,
            "gauge": { "vals": (["cgreen", "cred", "ggreen", "gred", "mgreen", "mred"].iter().map(|k| (k.to_string(), crate::glow::gauge_point(&c, k))).collect::<std::collections::HashMap<_, _>>()), "colors": crate::glow::gauge_scale(&c).iter().map(|c| c.hex()).collect::<Vec<_>>() }, "cfg": c });
        std::fs::write(&to, v.to_string()).unwrap();
        // The whole page with it, to open in a browser.
        let ui = c_ui;
        let page = crate::page::html().replacen("<script>", &format!("<script>window.ipc={{postMessage(){{}}}};{}</script><script>", crate::page::look(&ui, "sample")), 1).replacen("</body>", &format!("<script>ivy.state({v});</script></body>"), 1);
        std::fs::write(std::path::Path::new(&to).with_extension("html"), page).unwrap();
    }

    #[test]
    fn files_take_their_macros_along() {
        let mut m = Macros(vec![MacroDef { id: "a".into(), ..Default::default() }, MacroDef { id: "b".into(), ..Default::default() }, MacroDef { id: "a".into(), ..Default::default() }]);
        m.tidy();
        assert_eq!(m.list().len(), 2);
        let mut p = Profile::default();
        p.buttons[5].hold = Action::with("macro", "b");
        let e = export_profile(&p, &m);
        assert_eq!(e.macros.iter().map(|m| m.id.as_str()).collect::<Vec<_>>(), ["b"]);
        let f = std::env::temp_dir().join("ivy_gear_test.json");
        assert!(save_export(&f, &e));
        let back = read_file(&f).unwrap();
        let _ = std::fs::remove_file(&f);
        assert_eq!(back.profile, Some(p));
        std::fs::write(&f, "{}").unwrap();
        assert!(read_file(&f).is_none());
        let _ = std::fs::remove_file(&f);
    }

    impl Macros {
        fn set_for_test(&mut self, l: Vec<MacroDef>) {
            self.0 = l;
        }
    }
}
#[cfg(test)]
mod look {
    use super::*;
    /// `cargo test --lib -- --ignored --nocapture preset_colors` lists what the mouse shows with each preset.
    #[test]
    #[ignore]
    fn preset_colors() {
        let t = Instant::now();
        for p in crate::presets::PRESETS {
            let sh = Shared::default();
            sh.change(|c| c.gear.mouse_light.follow = "light".into());
            crate::presets::apply(&sh, p.id);
            let f = followed(&sh.cfg.lock().unwrap());
            println!("preset {:<10} {}", p.id, match f { Follow::Colors(_, c) => c.hex(), f => format!("{f:?}") });
        }
        println!("preset all: {} ms", t.elapsed().as_millis());
        // The user's own places, from the settings of this copy.
        let Some(c) = std::fs::read("app/data/config.json").ok().and_then(|b| serde_json::from_slice::<Config>(&b).ok()) else { return };
        for i in 0..c.mine.places.len() {
            let sh = Shared::default();
            *sh.cfg.lock().unwrap() = c.clone();
            if c.mine.places[i].look.is_none() { continue }
            crate::mine::load(&sh, i);
            let c = sh.cfg.lock().unwrap();
            println!("preset place {i} {} follows {}: {}", c.mine.places[i].name, c.gear.mouse_light.follow, match followed(&c) { Follow::Colors(_, c) => c.hex(), f => format!("{f:?}") });
        }
    }
}
