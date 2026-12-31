//! What the keys of a keyboard do instead of what is printed on them: other keys, shortcuts,
//! layers, macros, and a game mode that switches a few accidents off.
//!
//! The keyboard itself has a table for this, but nobody has written down how to change it, so
//! it is left alone. Windows hands every key to a listener first (a low-level keyboard hook).
//! It is only there while a key is changed or game mode is on. It looks which key it is, and
//! forgets it: nothing that is typed is kept, counted or sent anywhere.
//!
//! `Machine` decides, without Windows, so the tests can try everything. Keys without a change
//! pass through untouched. Holding Esc for five seconds switches it all off, whatever is set.
use crate::gear::{self, Action, Button};
use crate::keys::{self, Key, KEYS};
use serde::{Deserialize, Serialize};
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering::Relaxed};
use std::sync::mpsc::{channel, Sender};
use std::sync::{Arc, Mutex, OnceLock};

pub const MOST_PROFILES: usize = 12;
/// The normal one and three more.
pub const LAYERS: usize = 4;
/// Key down this long means "hold" (ms), a second press has to come this soon, and Esc this
/// long is the way out.
const HOLD: u64 = 300;
const AGAIN: u64 = 250;
const WAY_OUT: u64 = 5000;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Layer {
    pub name: String,
    /// by the names in `keys.rs`; a key that is not here does what is printed on it
    pub keys: BTreeMap<String, Button>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Profile {
    pub name: String,
    /// program that brings this profile along when it is in front
    pub app: String,
    /// the first one is the normal one
    pub layers: Vec<Layer>,
}
impl Default for Profile {
    fn default() -> Self {
        Profile { name: String::new(), app: String::new(), layers: vec![Layer { name: "Normal".into(), ..Default::default() }] }
    }
}

/// What game mode keeps from happening.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Game {
    pub on: bool,
    /// by itself while something is full screen
    pub auto: bool,
    pub win: bool,
    pub menu: bool,
    pub alt_tab: bool,
    pub alt_f4: bool,
    /// Ctrl+Esc and Alt+Esc
    pub esc: bool,
    pub caps: bool,
}
impl Default for Game {
    fn default() -> Self {
        Game { on: false, auto: false, win: true, menu: true, alt_tab: true, alt_f4: false, esc: true, caps: false }
    }
}

fn number(code: &str) -> Option<usize> {
    KEYS.iter().position(|k| k.code == code)
}

impl Profile {
    pub fn tidy(&mut self, i: usize) {
        self.name = self.name.trim().chars().take(40).collect();
        if self.name.is_empty() {
            self.name = format!("Profile {}", i + 1);
        }
        self.app = std::path::Path::new(self.app.trim()).file_name().map(|f| f.to_string_lossy().chars().take(120).collect()).unwrap_or_default();
        self.layers.truncate(LAYERS);
        if self.layers.is_empty() {
            self.layers = Profile::default().layers;
        }
        let n = self.layers.len();
        for (l, layer) in self.layers.iter_mut().enumerate() {
            layer.name = layer.name.trim().chars().take(24).collect();
            if l == 0 || layer.name.is_empty() {
                layer.name = if l == 0 { "Normal".into() } else { format!("Layer {l}") };
            }
            layer.keys.retain(|code, _| number(code).is_some());
            for b in layer.keys.values_mut() {
                for a in [&mut b.press, &mut b.double, &mut b.hold] {
                    a.arg = a.arg.chars().take(1000).collect();
                    a.every = a.every.max(5);
                    let there = a.arg.parse::<usize>().is_ok_and(|to| (1..n).contains(&to));
                    if !gear::on_keys(&a.id) || a.id.starts_with("layer") && !there {
                        *a = Action::default();
                    }
                }
                // A key that brings a layer while held needs that for itself.
                if b.press.id == "layer" {
                    (b.double, b.hold) = Default::default();
                }
            }
            layer.keys.retain(|_, b| *b != Button::default());
        }
        // The key that switched to a layer also leads back out of it.
        let doors: Vec<(String, usize)> = self.layers.iter().flat_map(|l| &l.keys).flat_map(|(k, b)| [&b.press, &b.double, &b.hold].into_iter().filter(|a| a.id == "layer_lock").filter_map(|a| Some((k.clone(), a.arg.parse().ok()?))).collect::<Vec<_>>()).collect();
        for (code, to) in doors {
            self.layers[to].keys.remove(&code);
        }
    }

    /// Letters, digits and the like that no key types any more, so the page can say so.
    pub fn lost(&self) -> Vec<&'static str> {
        let base = &self.layers[0].keys;
        let typed = |code: &str| {
            let own = base.get(code).is_none_or(|b| b.press.id.is_empty());
            own || self.layers.iter().flat_map(|l| l.keys.values()).any(|b| [&b.press, &b.double, &b.hold].iter().any(|a| a.id == "keys" && a.arg == code))
        };
        KEYS.iter().filter(|k| (0x04..=0x2C).contains(&k.usb)).filter(|k| !typed(k.code)).map(|k| k.code).collect()
    }
}

// ------------------------------------------------------------------ the plan

/// What one press leads to.
#[derive(Clone, Debug, PartialEq)]
enum Job {
    /// these keys, for as long as the key is down
    Keys(Vec<&'static Key>),
    Click(&'static str),
    /// another layer while it is held
    Layer(usize),
    /// to the layer and back
    Lock(usize),
    Off,
    /// something the rest of the program does; `true` = again and again while held
    Act(Action, bool),
}
impl PartialEq for Key {
    fn eq(&self, o: &Key) -> bool {
        self.code == o.code
    }
}
impl std::fmt::Debug for Key {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.write_str(self.code)
    }
}

fn job(a: &Action) -> Option<Job> {
    Some(match a.id.as_str() {
        "" => return None,
        "off" => Job::Off,
        "layer" => Job::Layer(a.arg.parse().ok()?),
        "layer_lock" => Job::Lock(a.arg.parse().ok()?),
        "keys" => {
            // Modifiers first, so "C + Ctrl" works as well.
            let mut v: Vec<&'static Key> = a.arg.split('+').filter_map(keys::find).collect();
            v.sort_by_key(|k| k.modifier().is_none());
            if v.is_empty() {
                return None;
            }
            Job::Keys(v)
        }
        id => match ["left", "right", "middle", "back", "forward"].iter().find(|c| **c == id) {
            Some(c) => Job::Click(c),
            None => match gear::typed(a) {
                Some((mods, key)) => Job::Keys(KEYS.iter().filter(|k| k.usb < 0xE4 && k.modifier().is_some_and(|m| m & mods != 0)).chain(KEYS.iter().filter(|k| key != 0 && k.usb == key)).collect()),
                None => Job::Act(a.clone(), matches!(id, "louder" | "quieter" | "bright_up" | "bright_down" | "dpi_up" | "dpi_down")),
            },
        },
    })
}

#[derive(Debug, PartialEq)]
struct Keyed {
    press: Job,
    double: Option<Job>,
    hold: Option<Job>,
}
impl Keyed {
    /// Another key goes down meanwhile: then this one is being held, however short.
    fn holds_for_others(&self) -> bool {
        match &self.hold {
            Some(Job::Layer(_)) => true,
            Some(Job::Keys(v)) => v.iter().all(|k| k.modifier().is_some()),
            _ => false,
        }
    }
}

#[derive(Clone, Default, PartialEq, Debug)]
pub struct Plan {
    layers: Vec<Vec<Option<Arc<Keyed>>>>,
    game: Option<Game>,
}
impl Plan {
    pub fn of(p: Option<&Profile>, game: Option<&Game>) -> Plan {
        let layers = p.map_or(vec![], |p| {
            p.layers
                .iter()
                .map(|l| {
                    KEYS.iter()
                        .map(|k| {
                            let b = l.keys.get(k.code)?;
                            // Nothing chosen for a single press: what is printed on it.
                            Some(Arc::new(Keyed { press: job(&b.press).unwrap_or(Job::Keys(vec![k])), double: job(&b.double), hold: job(&b.hold) }))
                        })
                        .collect()
                })
                .collect()
        });
        Plan { layers, game: game.cloned() }
    }
    pub fn changes_keys(&self) -> bool {
        self.layers.iter().flatten().any(|k| k.is_some())
    }
    /// Does anybody have to listen at all?
    pub fn is_empty(&self) -> bool {
        !self.changes_keys() && self.game.is_none()
    }
}

// ------------------------------------------------------------------ the machine

#[derive(Clone, Debug, PartialEq)]
enum Out {
    Key(&'static Key, bool),
    Click(&'static str, bool),
    /// an action, by the number of the key that asked for it
    Act(Action, usize),
    /// that key was let go
    End(usize),
    Layer(usize),
    WayOut,
}

#[derive(Clone, Debug, PartialEq)]
enum Held {
    /// left as it is
    Pass,
    /// kept away from everybody
    Eaten,
    Doing(Job),
}

struct Pending {
    key: usize,
    what: Arc<Keyed>,
    /// since when it is down, or up again
    since: u64,
    up: bool,
}

struct Machine {
    plan: Plan,
    held: Vec<Option<Held>>,
    pending: Option<Pending>,
    /// layers whose keys are held, the last one counts
    stack: Vec<(usize, usize)>,
    lock: usize,
    fake_ctrl: bool,
    esc: Option<u64>,
    out: Vec<Out>,
}

impl Machine {
    fn new() -> Machine {
        Machine { plan: Plan::default(), held: vec![None; KEYS.len()], pending: None, stack: vec![], lock: 0, fake_ctrl: false, esc: None, out: vec![] }
    }

    fn layer(&self) -> usize {
        self.stack.last().map_or(self.lock, |l| l.1)
    }

    /// The change for this key, on the layer in use, else on the normal one.
    fn change(&self, k: usize) -> Option<Arc<Keyed>> {
        let on = |l: usize| self.plan.layers.get(l)?.get(k)?.clone();
        on(self.layer()).or_else(|| on(0))
    }

    fn set(&mut self, p: Plan) {
        // Keys that are down keep what they started with until they are let go.
        if self.lock >= p.layers.len().max(1) {
            self.lock = 0;
            self.out.push(Out::Layer(0));
        }
        if self.pending.is_some() {
            self.settle(false);
        }
        self.plan = p;
    }

    /// Lets go of everything, for when the keyboard goes out of sight (locked, listener gone).
    fn release(&mut self) {
        self.pending = None;
        for k in 0..self.held.len() {
            if let Some(Held::Doing(j)) = self.held[k].take() {
                self.end(k, &j);
            }
        }
        self.stack.clear();
        (self.lock, self.esc, self.fake_ctrl) = (0, None, false);
        self.out.push(Out::Layer(0));
    }

    fn begin(&mut self, k: usize, j: &Job) {
        match j {
            Job::Keys(v) => self.out.extend(v.iter().map(|k| Out::Key(k, true))),
            Job::Click(c) => self.out.push(Out::Click(c, true)),
            Job::Layer(n) => {
                self.stack.push((k, *n));
                self.out.push(Out::Layer(self.layer()));
            }
            Job::Lock(n) => {
                self.lock = if self.lock == *n { 0 } else { *n };
                self.out.push(Out::Layer(self.layer()));
            }
            Job::Off => {}
            Job::Act(a, _) => self.out.push(Out::Act(a.clone(), k)),
        }
    }

    fn end(&mut self, k: usize, j: &Job) {
        match j {
            Job::Keys(v) => self.out.extend(v.iter().rev().map(|k| Out::Key(k, false))),
            Job::Click(c) => self.out.push(Out::Click(c, false)),
            Job::Layer(_) => {
                self.stack.retain(|s| s.0 != k);
                self.out.push(Out::Layer(self.layer()));
            }
            Job::Act(..) => self.out.push(Out::End(k)),
            Job::Lock(_) | Job::Off => {}
        }
    }

    /// Begins a job for a key that is still down.
    fn hold(&mut self, k: usize, j: Job) {
        self.begin(k, &j);
        self.held[k] = Some(Held::Doing(j));
    }

    /// Decides the key that waited: a hold, or a plain press.
    fn settle(&mut self, hold: bool) {
        let Some(p) = self.pending.take() else { return };
        // Its layer was put on right away, and the press may be another thing.
        let layered = matches!(p.what.hold, Some(Job::Layer(_))) && !p.up;
        let j = if hold { p.what.hold.clone().unwrap_or_else(|| p.what.press.clone()) } else { p.what.press.clone() };
        if p.up {
            self.begin(p.key, &j);
            self.end(p.key, &j);
        } else if layered && hold {
            self.held[p.key] = Some(Held::Doing(j));
        } else {
            if layered {
                self.stack.retain(|s| s.0 != p.key);
                self.out.push(Out::Layer(self.layer()));
            }
            self.hold(p.key, j);
        }
    }

    /// Is this modifier down, as far as programs can tell?
    fn modifier(&self, name: &str) -> bool {
        self.held.iter().enumerate().any(|(i, h)| match h {
            Some(Held::Pass) => KEYS[i].code.starts_with(name),
            Some(Held::Doing(Job::Keys(v))) => v.iter().any(|k| k.code.starts_with(name)),
            _ => false,
        })
    }

    fn blocked(&self, k: usize) -> bool {
        let Some(g) = &self.plan.game else { return false };
        let (ctrl, alt, shift) = (self.modifier("Control"), self.modifier("Alt"), self.modifier("Shift"));
        match KEYS[k].code {
            "MetaLeft" | "MetaRight" => g.win,
            "ContextMenu" => g.menu,
            "CapsLock" => g.caps,
            "Tab" => g.alt_tab && alt,
            "F4" => g.alt_f4 && alt,
            // Ctrl+Shift+Esc stays: the Task Manager is a way out, too.
            "Escape" => g.esc && (alt || ctrl && !shift),
            _ => false,
        }
    }

    /// A key went down or up. `true` = nobody else gets it.
    fn key(&mut self, now: u64, k: usize, down: bool) -> bool {
        self.tick(now);
        if KEYS[k].code == "Escape" {
            self.esc = down.then(|| self.esc.unwrap_or(now));
        }
        if !down {
            if self.pending.as_ref().is_some_and(|p| p.key == k && !p.up) {
                let p = self.pending.as_mut().unwrap();
                if matches!(p.what.hold, Some(Job::Layer(_))) {
                    self.stack.retain(|s| s.0 != k);
                    self.out.push(Out::Layer(self.layer()));
                }
                let p = self.pending.as_mut().unwrap();
                (p.up, p.since) = (true, now);
                self.held[k] = None;
                // Nothing more can come: done at once.
                if p.what.double.is_none() {
                    self.settle(false);
                }
                return true;
            }
            return match self.held[k].take() {
                None | Some(Held::Pass) => false,
                Some(Held::Eaten) => true,
                Some(Held::Doing(j)) => {
                    self.end(k, &j);
                    true
                }
            };
        }
        // Down again without having been up: the keyboard repeats.
        match &self.held[k] {
            Some(Held::Pass) => return false,
            Some(Held::Eaten) => return true,
            Some(Held::Doing(j)) => {
                match j {
                    Job::Keys(v) => self.out.extend(v.last().filter(|k| k.modifier().is_none()).map(|k| Out::Key(k, true))),
                    Job::Act(a, true) => self.out.push(Out::Act(a.clone(), k)),
                    _ => {}
                }
                return true;
            }
            None => {}
        }
        if let Some(p) = &self.pending {
            if p.key == k && p.up {
                // The second press.
                let j = p.what.double.clone().unwrap_or(Job::Off);
                self.pending = None;
                self.hold(k, j);
                return true;
            }
            if p.key == k {
                return true;
            }
            // Another key: first comes first.
            let hold = !p.up && p.what.holds_for_others();
            self.settle(hold);
        }
        let Some(what) = self.change(k) else {
            let b = self.blocked(k);
            self.held[k] = Some(if b { Held::Eaten } else { Held::Pass });
            return b;
        };
        if what.double.is_none() && what.hold.is_none() {
            self.hold(k, what.press.clone());
            return true;
        }
        if let Some(Job::Layer(n)) = what.hold {
            self.stack.push((k, n));
            self.out.push(Out::Layer(n));
        }
        self.pending = Some(Pending { key: k, what, since: now, up: false });
        true
    }

    /// AltGr comes as a made-up Ctrl and Alt. If AltGr is changed, that Ctrl must not stay.
    fn made_up_ctrl(&mut self, down: bool) -> bool {
        if down {
            let k = number("AltRight").unwrap_or(0);
            self.fake_ctrl = match &self.held[k] {
                None => self.change(k).is_some(),
                Some(h) => *h != Held::Pass,
            };
            return self.fake_ctrl;
        }
        std::mem::take(&mut self.fake_ctrl)
    }

    /// Time passes.
    fn tick(&mut self, now: u64) {
        if let Some(p) = &self.pending {
            let t = now.saturating_sub(p.since);
            if p.up && t >= AGAIN {
                self.settle(false);
            } else if !p.up && t >= HOLD {
                self.settle(p.what.hold.is_some());
            }
        }
        if self.esc.is_some_and(|t| now.saturating_sub(t) >= WAY_OUT) && !self.plan.is_empty() {
            self.release();
            self.plan = Plan::default();
            self.out.push(Out::WayOut);
        }
    }

    /// When to look again without any key, in ms from now.
    fn next(&self, now: u64) -> Option<u64> {
        let p = self.pending.as_ref().map(|p| p.since + if p.up { AGAIN } else { HOLD });
        let e = self.esc.filter(|_| !self.plan.is_empty()).map(|t| t + WAY_OUT);
        [p, e].into_iter().flatten().min().map(|t| t.saturating_sub(now))
    }
}

// ------------------------------------------------------------------ Windows

#[derive(Clone, Default, PartialEq, Serialize)]
pub struct State {
    /// the listener is there
    pub listens: bool,
    pub layer: usize,
    /// the profile in use, which the program in front may have brought
    pub profile: usize,
    pub game: bool,
    /// the way out was taken
    pub out: bool,
    /// the changed key pressed last and how often one was, to try them out. Other keys never count.
    pub last: Option<&'static str>,
    pub times: u32,
}
pub static STATE: Mutex<State> = Mutex::new(State { listens: false, layer: 0, profile: 0, game: false, out: false, last: None, times: 0 });

static NEXT: Mutex<Option<Plan>> = Mutex::new(None);
static THREAD: AtomicU32 = AtomicU32::new(0);
/// A key is being chosen or recorded in the window: there it counts by its place.
static CAPTURE: AtomicBool = AtomicBool::new(false);
type Doer = Arc<dyn Fn(Action, &dyn Fn() -> bool) + Send + Sync>;
static DOER: OnceLock<Doer> = OnceLock::new();
static DOWN: [AtomicBool; 128] = [const { AtomicBool::new(false) }; 128];

const PLAN: u32 = windows::Win32::UI::WindowsAndMessaging::WM_APP + 1;
const RELEASE: u32 = PLAN + 1;

thread_local! {
    static MACHINE: RefCell<Machine> = RefCell::new(Machine::new());
    static WORK: RefCell<Option<Sender<(Action, usize)>>> = const { RefCell::new(None) };
}

/// `act` does what is not a key, and is told how to see whether the key is still down.
pub fn doer(act: impl Fn(Action, &dyn Fn() -> bool) + Send + Sync + 'static) {
    let _ = DOER.set(Arc::new(act));
}

pub fn capture(on: bool) {
    CAPTURE.store(on, Relaxed);
}

/// Lets go of all keys, for example when the PC gets locked.
pub fn release() {
    post(RELEASE);
}

fn post(m: u32) {
    use windows::Win32::Foundation::{LPARAM, WPARAM};
    let t = THREAD.load(Relaxed);
    if t != 0 {
        unsafe {
            let _ = windows::Win32::UI::WindowsAndMessaging::PostThreadMessageW(t, m, WPARAM(0), LPARAM(0));
        }
    }
}

/// From now on keys do this. The listener is started the first time it is needed.
pub fn set(p: Plan) {
    let empty = p.is_empty();
    *NEXT.lock().unwrap() = Some(p);
    if THREAD.load(Relaxed) != 0 {
        return post(PLAN);
    }
    if !empty {
        listen();
    }
}

fn now() -> u64 {
    unsafe { windows::Win32::System::SystemInformation::GetTickCount64() }
}

/// Which key, as in `keys::KEYS`, by the number Windows gives its place.
fn by_scan(scan: u32, extended: bool) -> Option<usize> {
    static MAP: OnceLock<[u8; 512]> = OnceLock::new();
    let map = MAP.get_or_init(|| {
        let mut m = [255u8; 512];
        for (i, k) in KEYS.iter().enumerate() {
            m[(k.scan & 0xFF) as usize + if k.scan > 0xFF { 256 } else { 0 }] = i as u8;
        }
        m
    });
    (scan < 256).then(|| map[scan as usize + if extended { 256 } else { 0 }]).filter(|i| *i != 255).map(|i| i as usize)
}

/// Does what the machine decided. The machine must not be borrowed: what is sent here comes
/// past the listener as well.
fn carry_out(list: Vec<Out>) {
    for o in list {
        match o {
            Out::Key(k, down) => keys::send(k, down),
            Out::Click(what, down) => gear::step(what, down),
            Out::Act(a, k) => {
                DOWN[k].store(true, Relaxed);
                WORK.with_borrow(|w| w.as_ref().map(|w| w.send((a, k))));
            }
            Out::End(k) => DOWN[k].store(false, Relaxed),
            Out::Layer(n) => STATE.lock().unwrap().layer = n,
            Out::WayOut => {
                STATE.lock().unwrap().out = true;
                // To be heard, whatever is in front.
                unsafe {
                    let _ = windows::Win32::System::Diagnostics::Debug::MessageBeep(windows::Win32::UI::WindowsAndMessaging::MB_ICONASTERISK);
                }
            }
        }
    }
}

fn with_machine(f: impl FnOnce(&mut Machine, u64) -> bool) -> bool {
    use windows::Win32::UI::WindowsAndMessaging::{KillTimer, SetTimer};
    thread_local! { static TIMER: std::cell::Cell<usize> = const { std::cell::Cell::new(0) }; }
    let t = now();
    let (eaten, out, next) = MACHINE.with_borrow_mut(|m| (f(m, t), std::mem::take(&mut m.out), m.next(t)));
    carry_out(out);
    unsafe {
        let old = TIMER.get();
        match next {
            Some(ms) => TIMER.set(SetTimer(None, old, (ms as u32).max(10), None)),
            None if old != 0 => {
                let _ = KillTimer(None, old);
                TIMER.set(0);
            }
            None => {}
        }
    }
    eaten
}

/// Marks what the test types, so it counts like a real key.
const TAG: usize = 0x1F1;

unsafe extern "system" fn hook(code: i32, wp: windows::Win32::Foundation::WPARAM, lp: windows::Win32::Foundation::LPARAM) -> windows::Win32::Foundation::LRESULT {
    use windows::Win32::Foundation::LRESULT;
    use windows::Win32::UI::WindowsAndMessaging::*;
    if code == HC_ACTION as i32 {
        let k = &*(lp.0 as *const KBDLLHOOKSTRUCT);
        // What programs type, this one included, stays as it is.
        if !k.flags.contains(LLKHF_INJECTED) || cfg!(test) && k.dwExtraInfo == TAG {
            let down = !k.flags.contains(LLKHF_UP);
            let eaten = if k.scanCode == 0x21D {
                MACHINE.with_borrow_mut(|m| m.made_up_ctrl(down))
            } else {
                by_scan(k.scanCode, k.flags.contains(LLKHF_EXTENDED)).is_some_and(|i| with_machine(|m, t| {
                    if CAPTURE.load(Relaxed) && down && m.held[i].is_none() && ours_in_front() {
                        m.held[i] = Some(Held::Pass);
                    }
                    m.key(t, i, down)
                }))
            };
            if eaten {
                if let Some(i) = by_scan(k.scanCode, k.flags.contains(LLKHF_EXTENDED)).filter(|_| down) {
                    // Never waits: the key matters more than the note about it.
                    if let Ok(mut s) = STATE.try_lock() {
                        (s.last, s.times) = (Some(KEYS[i].code), s.times.wrapping_add(1));
                    }
                }
                return LRESULT(1);
            }
        }
    }
    CallNextHookEx(None, code, wp, lp)
}

unsafe fn ours_in_front() -> bool {
    use windows::Win32::UI::WindowsAndMessaging::*;
    let mut id = 0u32;
    GetWindowThreadProcessId(GetForegroundWindow(), Some(&mut id));
    id == std::process::id()
}

fn listen() {
    use windows::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows::Win32::System::Threading::*;
    use windows::Win32::UI::WindowsAndMessaging::*;
    let (told, ready) = channel();
    std::thread::Builder::new()
        .name("keys".into())
        .spawn(move || unsafe {
            // Every key passes through here, so nothing may hold it up.
            let _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_TIME_CRITICAL);
            let (work, jobs) = channel::<(Action, usize)>();
            WORK.set(Some(work));
            std::thread::spawn(move || {
                for (a, k) in jobs {
                    let Some(act) = DOER.get().cloned() else { continue };
                    std::thread::spawn(move || act(a, &|| DOWN[k].load(Relaxed)));
                }
            });
            let mut m = MSG::default();
            // Asking for a message makes the queue others can post to.
            let _ = PeekMessageW(&mut m, None, 0, 0, PM_NOREMOVE);
            THREAD.store(GetCurrentThreadId(), Relaxed);
            let _ = told.send(());
            let inst = GetModuleHandleW(None).unwrap_or_default();
            let mut ear: Option<HHOOK> = None;
            // Windows drops a listener without a word if the PC was too busy to let it answer.
            let again = SetTimer(None, 0, 10_000, None);
            let _ = PostThreadMessageW(GetCurrentThreadId(), PLAN, Default::default(), Default::default());
            while GetMessageW(&mut m, None, 0, 0).as_bool() {
                let fresh = m.message == WM_TIMER && m.wParam.0 == again && ear.is_some();
                match m.message {
                    PLAN => {
                        if let Some(p) = NEXT.lock().unwrap().take() {
                            with_machine(|m, _| { m.set(p); false });
                        }
                    }
                    RELEASE => {
                        with_machine(|m, _| { m.release(); false });
                    }
                    WM_TIMER if !fresh => {
                        with_machine(|m, t| { m.tick(t); false });
                    }
                    _ => {}
                }
                let wanted = MACHINE.with_borrow(|m| !m.plan.is_empty());
                if wanted && (ear.is_none() || fresh) {
                    if let Ok(new) = SetWindowsHookExW(WH_KEYBOARD_LL, Some(hook), Some(inst.into()), 0) {
                        if let Some(old) = ear.replace(new) {
                            let _ = UnhookWindowsHookEx(old);
                        }
                    }
                } else if !wanted {
                    if let Some(old) = ear.take() {
                        // Nobody will hear those keys come up any more.
                        with_machine(|m, _| { m.release(); false });
                        let _ = UnhookWindowsHookEx(old);
                    }
                }
                STATE.lock().unwrap().listens = ear.is_some();
            }
        })
        .unwrap();
    let _ = ready.recv_timeout(std::time::Duration::from_secs(2));
}

// ------------------------------------------------------------------ which plan, when

/// Looks which profile and whether game mode belong to what is going on. Wakes up four times a
/// second, which costs nothing, and only looks at the program in front if somebody asked for it.
pub fn tend(sh: Arc<crate::engine::Shared>, news: Arc<AtomicBool>) {
    use std::time::Duration;
    let mut rev = u64::MAX;
    let mut plan = Plan::default();
    let mut cfg = crate::keyboard::KeyboardCfg::default();
    let mut turn = 0u32;
    let (mut front, mut full): (Option<String>, bool) = (None, false);
    let mut there = false;
    while !sh.quit.load(Relaxed) {
        let r = sh.rev.load(Relaxed);
        turn = turn.wrapping_add(1);
        let look = there && turn % 2 == 0 && (cfg.by_app && cfg.remap || cfg.game.auto);
        let here = cfg.active && sh.board_found.load(Relaxed);
        let came = std::mem::replace(&mut there, here) != here;
        if std::mem::take(&mut STATE.lock().unwrap().out) {
            // The way out: everything off, and it stays off until somebody switches it on.
            sh.change(|c| (c.keyboard.remap, c.keyboard.game.on, c.keyboard.game.auto) = (false, false, false));
            sh.board_out.store(true, Relaxed);
            news.store(true, Relaxed);
        }
        if look {
            front = if cfg.by_app { gear::in_front() } else { None };
            full = cfg.game.auto && crate::sys::full_screen_on(&crate::sys::main_screen());
        }
        if r != rev || look || came {
            if r != rev {
                rev = r;
                cfg = sh.cfg.lock().unwrap().keyboard.clone();
            }
            let at = front.as_deref().filter(|_| cfg.by_app).and_then(|f| cfg.profiles.iter().position(|p| !p.app.is_empty() && p.app.eq_ignore_ascii_case(f))).unwrap_or(cfg.profile);
            let game = cfg.game.on || cfg.game.auto && full;
            there = cfg.active && sh.board_found.load(Relaxed);
            let new = if there { Plan::of(cfg.profiles.get(at).filter(|_| cfg.remap), Some(&cfg.game).filter(|_| game)) } else { Plan::default() };
            if new != plan {
                set(new.clone());
                plan = new;
            }
            let mut s = STATE.lock().unwrap();
            (s.profile, s.game) = (at, game);
        }
        std::thread::sleep(Duration::from_millis(if cfg.active { 250 } else { 1000 }));
    }
    set(Plan::default());
}

#[cfg(test)]
mod tests {
    use super::*;

    fn does(id: &str, arg: &str) -> Action {
        Action { id: id.into(), arg: arg.into(), ..Default::default() }
    }
    fn button(press: Action, double: Action, hold: Action) -> Button {
        Button { press, double, hold }
    }
    fn only(press: Action) -> Button {
        button(press, Default::default(), Default::default())
    }
    fn profile(layers: &[&[(&str, Button)]]) -> Profile {
        let mut p = Profile { layers: layers.iter().map(|l| Layer { name: String::new(), keys: l.iter().map(|(k, b)| (k.to_string(), b.clone())).collect() }).collect(), ..Default::default() };
        p.tidy(0);
        p
    }
    /// Types on a machine and writes down what programs would get: "+KeyA -KeyA".
    struct Desk {
        m: Machine,
        t: u64,
        got: Vec<String>,
    }
    impl Desk {
        fn new(p: Profile, g: Option<Game>) -> Desk {
            let mut m = Machine::new();
            m.set(Plan::of(Some(&p), g.as_ref()));
            Desk { m, t: 1000, got: vec![] }
        }
        fn note(&mut self) {
            for o in std::mem::take(&mut self.m.out) {
                match o {
                    Out::Key(k, d) => self.got.push(format!("{}{}", if d { "+" } else { "-" }, k.code)),
                    Out::Click(c, d) => self.got.push(format!("{}{c} click", if d { "+" } else { "-" })),
                    Out::Act(a, _) => self.got.push(format!("do {}", a.id)),
                    Out::End(_) => self.got.push("end".into()),
                    Out::WayOut => self.got.push("way out".into()),
                    Out::Layer(_) => {}
                }
            }
        }
        /// "a" presses, "/a" lets go, a number waits that many ms.
        fn play(&mut self, s: &str) -> String {
            for w in s.split_whitespace() {
                if let Ok(ms) = w.parse::<u64>() {
                    // As the timer would: at the moment it asked for.
                    let end = self.t + ms;
                    while let Some(n) = self.m.next(self.t).filter(|n| self.t + n <= end) {
                        self.t += n.max(1);
                        self.m.tick(self.t);
                        self.note();
                    }
                    self.t = end;
                    continue;
                }
                let (code, down) = w.strip_prefix('/').map_or((w, true), |c| (c, false));
                let k = number(code).unwrap();
                let eaten = self.m.key(self.t, k, down);
                self.note();
                if !eaten {
                    self.got.push(format!("{}{code}", if down { "+" } else { "-" }));
                }
                self.t += 5;
            }
            std::mem::take(&mut self.got).join(" ")
        }
    }

    #[test]
    fn untouched_keys_pass() {
        let mut d = Desk::new(profile(&[&[("KeyA", only(does("keys", "KeyQ")))]]), None);
        assert_eq!(d.play("KeyB KeyB KeyB /KeyB ShiftLeft KeyC /KeyC /ShiftLeft"), "+KeyB +KeyB +KeyB -KeyB +ShiftLeft +KeyC -KeyC -ShiftLeft");
        assert_eq!(d.play("KeyA KeyA /KeyA"), "+KeyQ +KeyQ -KeyQ", "changed, and it repeats like a key");
        assert_eq!(d.play("/KeyZ"), "-KeyZ", "was down before the listener came");
    }
    #[test]
    fn a_key_can_be_a_shortcut_a_click_or_nothing() {
        let mut d = Desk::new(profile(&[&[("F1", only(does("keys", "KeyC+ControlLeft"))), ("F2", only(does("left", ""))), ("F3", only(does("off", ""))), ("F4", only(does("copy", ""))), ("F5", only(does("louder", ""))), ("F6", only(does("lights", "")))]]), None);
        assert_eq!(d.play("F1 F1 /F1"), "+ControlLeft +KeyC +KeyC -KeyC -ControlLeft");
        assert_eq!(d.play("F2 F2 /F2"), "+left click -left click");
        assert_eq!(d.play("F3 F3 /F3"), "");
        assert_eq!(d.play("F4 /F4"), "+ControlLeft +KeyC -KeyC -ControlLeft");
        assert_eq!(d.play("F5 F5 /F5 F6 F6 /F6"), "do louder do louder end do lights end");
    }
    #[test]
    fn layers() {
        let p = profile(&[&[("CapsLock", only(does("layer", "1"))), ("F1", only(does("layer_lock", "2")))], &[("KeyI", only(does("keys", "ArrowUp"))), ("KeyK", only(does("off", "")))], &[("KeyI", only(does("keys", "F9"))), ("F1", only(does("keys", "KeyX")))]]);
        assert!(!p.layers[2].keys.contains_key("F1"), "the door out of a layer stays a door");
        let mut d = Desk::new(p, None);
        assert_eq!(d.play("CapsLock KeyI KeyI /KeyI KeyK /KeyK KeyA /KeyA /CapsLock KeyI /KeyI"), "+ArrowUp +ArrowUp -ArrowUp +KeyA -KeyA +KeyI -KeyI");
        // Let go of the layer first: the arrow still comes up as the arrow.
        assert_eq!(d.play("CapsLock KeyI /CapsLock KeyI /KeyI KeyI /KeyI"), "+ArrowUp +ArrowUp -ArrowUp +KeyI -KeyI");
        assert_eq!(d.play("F1 /F1 KeyI /KeyI F1 /F1 KeyI /KeyI"), "+F9 -F9 +KeyI -KeyI");
    }
    #[test]
    fn tap_or_hold_without_losing_the_order() {
        let mut d = Desk::new(profile(&[&[("CapsLock", button(does("keys", "Escape"), Default::default(), does("keys", "ControlLeft"))), ("KeyF", button(Default::default(), Default::default(), does("lights", ""))), ("Tab", button(Default::default(), Default::default(), does("layer", "1")))], &[("KeyJ", only(does("keys", "Digit4")))]]), None);
        assert_eq!(d.play("CapsLock 80 /CapsLock"), "+Escape -Escape");
        assert_eq!(d.play("CapsLock 400 KeyC /KeyC /CapsLock"), "+ControlLeft +KeyC -KeyC -ControlLeft");
        assert_eq!(d.play("CapsLock KeyC /KeyC /CapsLock"), "+ControlLeft +KeyC -KeyC -ControlLeft", "quick shortcuts work, too");
        assert_eq!(d.play("KeyF 50 /KeyF"), "+KeyF -KeyF");
        assert_eq!(d.play("KeyF 500 /KeyF"), "do lights end");
        // Typed fast, one key over the other: nothing changes places.
        assert_eq!(d.play("KeyF KeyU /KeyF KeyN /KeyU /KeyN"), "+KeyF +KeyU -KeyF +KeyN -KeyU -KeyN");
        assert_eq!(d.play("Tab /Tab"), "+Tab -Tab");
        assert_eq!(d.play("Tab KeyJ /KeyJ /Tab KeyJ /KeyJ"), "+Digit4 -Digit4 +KeyJ -KeyJ");
        assert_eq!(d.play("Tab 600 /Tab KeyJ /KeyJ"), "+KeyJ -KeyJ", "held for nothing: nothing");
    }
    #[test]
    fn twice() {
        let mut d = Desk::new(profile(&[&[("F8", button(does("play", ""), does("next", ""), does("previous", ""))), ("KeyE", button(Default::default(), does("shot", ""), Default::default()))]]), None);
        assert_eq!(d.play("F8 /F8 300"), "do play end");
        assert_eq!(d.play("F8 /F8 90 F8 /F8 400"), "do next end");
        assert_eq!(d.play("F8 400 /F8 300"), "do previous end");
        assert_eq!(d.play("KeyE /KeyE KeyR /KeyR"), "+KeyE -KeyE +KeyR -KeyR", "the next key brings it at once");
        assert_eq!(d.play("KeyE 400 KeyE KeyE /KeyE"), "+KeyE +KeyE +KeyE -KeyE", "held it repeats");
        assert!(d.play("KeyE /KeyE 60 KeyE /KeyE 400").contains("+KeyS"));
    }
    #[test]
    fn game_mode() {
        let mut d = Desk::new(Profile::default(), Some(Game::default()));
        assert_eq!(d.play("MetaLeft MetaLeft /MetaLeft KeyW /KeyW"), "+KeyW -KeyW");
        assert_eq!(d.play("AltLeft Tab /Tab /AltLeft Tab /Tab"), "+AltLeft -AltLeft +Tab -Tab");
        assert_eq!(d.play("ControlLeft Escape /Escape /ControlLeft"), "+ControlLeft -ControlLeft");
        assert_eq!(d.play("ControlLeft ShiftLeft Escape /Escape /ShiftLeft /ControlLeft"), "+ControlLeft +ShiftLeft +Escape -Escape -ShiftLeft -ControlLeft", "Task Manager");
        assert_eq!(d.play("AltLeft F4 /F4 /AltLeft CapsLock /CapsLock"), "+AltLeft +F4 -F4 -AltLeft +CapsLock -CapsLock", "only what is switched on");
    }
    #[test]
    fn there_is_always_a_way_out() {
        // The worst: every key switched off, and Esc as well.
        let all: Vec<(&str, Button)> = KEYS.iter().map(|k| (k.code, only(does("off", "")))).collect();
        let mut p = profile(&[&all]);
        assert_eq!(p.lost().len(), 0x2C - 0x04 + 1);
        p.layers[0].keys.insert("KeyB".into(), only(does("keys", "KeyA")));
        assert!(!p.lost().contains(&"KeyA"));
        let mut d = Desk::new(p, Some(Game::default()));
        assert_eq!(d.play("KeyA /KeyA Escape 4900"), "");
        assert_eq!(d.play("200 /Escape KeyA /KeyA"), "way out -Escape +KeyA -KeyA");
        // Nothing stays down when it happens in the middle of something.
        let mut d = Desk::new(profile(&[&[("KeyG", only(does("keys", "ShiftLeft")))]]), None);
        assert_eq!(d.play("KeyG Escape 5100"), "+ShiftLeft +Escape -ShiftLeft way out");
    }
    #[test]
    fn alt_gr() {
        let mut d = Desk::new(profile(&[&[("AltRight", only(does("keys", "Delete")))]]), None);
        assert!(d.m.made_up_ctrl(true));
        assert_eq!(d.play("AltRight"), "+Delete");
        assert!(d.m.made_up_ctrl(false));
        assert_eq!(d.play("/AltRight"), "-Delete");
        let mut d = Desk::new(profile(&[&[("KeyA", only(does("off", "")))]]), None);
        assert!(!d.m.made_up_ctrl(true) && !d.m.made_up_ctrl(false));
    }
    #[test]
    fn nothing_stays_down_whatever_happens() {
        // Pressed at random, with every kind of change and changes of the plan in between.
        let a = profile(&[&[("KeyA", only(does("keys", "ControlLeft+KeyC"))), ("KeyB", button(does("keys", "KeyX"), does("right", ""), does("layer", "1"))), ("KeyC", only(does("layer_lock", "2"))), ("KeyD", button(Default::default(), does("keys", "F5"), Default::default())), ("CapsLock", button(Default::default(), Default::default(), does("keys", "ShiftLeft")))], &[("KeyA", only(does("left", ""))), ("KeyE", only(does("off", "")))], &[("KeyD", only(does("keys", "AltLeft+Tab")))]]);
        let list = ["KeyA", "KeyB", "KeyC", "KeyD", "KeyE", "CapsLock", "Escape", "MetaLeft", "AltLeft", "Tab"];
        let mut rng = crate::color::Rng::new(5);
        for round in 0..400 {
            let mut d = Desk::new(a.clone(), (round % 3 == 0).then(Game::default));
            let mut down: Vec<&str> = vec![];
            let mut log = String::new();
            for _ in 0..60 {
                let k = list[rng.below(list.len())];
                let s = if down.contains(&k) && rng.f() < 0.7 { down.retain(|d| *d != k); format!("/{k}") } else { if !down.contains(&k) { down.push(k); } k.into() };
                log += &format!(" {}", d.play(&s));
                log += &format!(" {}", d.play(&rng.below(400).to_string()));
                if rng.f() < 0.03 {
                    d.m.set(Plan::of((rng.f() < 0.5).then_some(&a), None));
                }
            }
            for k in std::mem::take(&mut down) {
                log += &format!(" {}", d.play(&format!("/{k}")));
            }
            log += &format!(" {}", d.play("1000"));
            let mut open: std::collections::HashSet<String> = Default::default();
            for w in log.replace(" click", "~click").split_whitespace() {
                match w.split_at(1) {
                    ("+", k) => { open.insert(k.into()); }
                    ("-", k) => { open.remove(k); }
                    _ => {}
                }
            }
            assert!(open.is_empty(), "{open:?} stayed down:{log}");
            assert!(d.m.held.iter().all(|h| h.is_none()) && d.m.stack.is_empty() && d.m.pending.is_none());
        }
    }
    #[test]
    fn nonsense_is_put_right() {
        let mut p: Profile = serde_json::from_str(r#"{"app":"C:\\x\\Game.exe","layers":[{"keys":{"Fn":{"press":{"id":"off"}},"KeyA":{"press":{"id":"layer","arg":"9"}},"KeyB":{"press":{"id":"dpi_lock"}},"KeyC":{"press":{"id":"nonsense"}},"KeyD":{"hold":{"id":"layer","arg":"1"}}}},{},{},{},{},{}]}"#).unwrap();
        p.tidy(2);
        assert_eq!((p.name.as_str(), p.app.as_str(), p.layers.len()), ("Profile 3", "Game.exe", LAYERS));
        assert_eq!(p.layers[0].keys.keys().collect::<Vec<_>>(), ["KeyD"]);
        let mut p = Profile { layers: vec![], ..Default::default() };
        p.tidy(0);
        assert!(p.layers.len() == 1 && p.lost().is_empty() && Plan::of(Some(&p), None).is_empty());
    }
    /// What the settings of this copy lead to: `-- --ignored --nocapture my_plan`
    #[test]
    #[ignore]
    fn my_plan() {
        let c: crate::config::Config = serde_json::from_slice(&std::fs::read("app/data/config.json").unwrap()).unwrap();
        let k = &c.keyboard;
        // As the page sends it back.
        let v = serde_json::to_value(k).unwrap();
        println!("comes back whole: {:?}", serde_json::from_value::<crate::keyboard::KeyboardCfg>(v).map(|b| b == *k));
        for (i, l) in Plan::of(k.profiles.get(k.profile), None).layers.iter().enumerate() {
            l.iter().enumerate().filter_map(|(n, j)| Some((KEYS[n].code, j.as_ref()?))).for_each(|j| println!("layer {i}: {j:?}"));
        }
    }
    /// Watches how P, Page Up, Esc and what becomes of them (Win, E, volume) arrive, for a minute or until
    /// the file in IVY_STOP is there. Nothing else is looked at.
    #[test]
    #[ignore]
    fn how_keys_arrive() {
        use windows::Win32::Foundation::*;
        use windows::Win32::UI::WindowsAndMessaging::*;
        static SEEN: Mutex<Vec<String>> = Mutex::new(vec![]);
        unsafe extern "system" fn ear(code: i32, wp: WPARAM, lp: LPARAM) -> LRESULT {
            let k = &*(lp.0 as *const KBDLLHOOKSTRUCT);
            if code == 0 {
                let name = match (k.scanCode, k.flags.contains(LLKHF_EXTENDED), k.vkCode) { (0x19, false, _) => "P", (0x49, true, _) => "PgUp", (0x01, false, _) => "Esc", (0x5B, true, _) => "Win", (_, _, 0xAF) => "louder", (_, _, 0xAE) => "quieter", (0x12, false, _) if k.flags.contains(LLKHF_INJECTED) => "E typed by a program", _ => "" };
                if !name.is_empty() {
                    SEEN.lock().unwrap().push(format!("{name} flags {:02x} scan {:x} vk {:x} extra {:x} front {:?}", k.flags.0, k.scanCode, k.vkCode, k.dwExtraInfo, gear::in_front()));
                }
            }
            CallNextHookEx(None, code, wp, lp)
        }
        let stop = std::env::var("IVY_STOP").unwrap();
        unsafe {
            let h = SetWindowsHookExW(WH_KEYBOARD_LL, Some(ear), None, 0).unwrap();
            SetTimer(None, 0, 200, None);
            let (t, mut m) = (now(), MSG::default());
            while GetMessageW(&mut m, None, 0, 0).as_bool() && now() - t < 50_000 && !std::path::Path::new(&stop).exists() {}
            let _ = UnhookWindowsHookEx(h);
        }
        let mut last = (String::new(), 0);
        for s in SEEN.lock().unwrap().iter().chain([&String::new()]) {
            if *s == last.0 { last.1 += 1; continue; }
            if last.1 > 0 { println!("seen {}x {}", last.1, last.0); }
            last = (s.clone(), 1);
        }
    }
    /// The real listener in the real Windows: Scroll Lock is made into Shift, which disturbs nobody.
    /// `cargo test --lib -- --ignored --nocapture real_listener`
    #[test]
    #[ignore]
    fn real_listener() {
        use windows::Win32::UI::Input::KeyboardAndMouse::*;
        let press = |scan: u16, down: bool| unsafe {
            let ki = KEYBDINPUT { wScan: scan, dwFlags: if down { KEYEVENTF_SCANCODE } else { KEYEVENTF_SCANCODE | KEYEVENTF_KEYUP }, dwExtraInfo: TAG, ..Default::default() };
            SendInput(&[INPUT { r#type: INPUT_KEYBOARD, Anonymous: INPUT_0 { ki } }], std::mem::size_of::<INPUT>() as i32);
            std::thread::sleep(std::time::Duration::from_millis(60));
        };
        let is = |vk: VIRTUAL_KEY| unsafe { GetAsyncKeyState(vk.0 as i32) < 0 };
        let p = profile(&[&[("ScrollLock", only(does("keys", "ShiftLeft")))]]);
        set(Plan::of(Some(&p), None));
        std::thread::sleep(std::time::Duration::from_millis(500));
        println!("listens: {}", STATE.lock().unwrap().listens);
        press(0x46, true);
        println!("down: shift {} scroll {}", is(VK_LSHIFT), is(VK_SCROLL));
        press(0x46, false);
        println!("up: shift {} scroll {}", is(VK_LSHIFT), is(VK_SCROLL));
        set(Plan::default());
        std::thread::sleep(std::time::Duration::from_millis(300));
        println!("listens: {}", STATE.lock().unwrap().listens);
    }
    #[test]
    fn keys_are_known_by_their_place() {
        for (i, k) in KEYS.iter().enumerate() {
            assert_eq!(by_scan((k.scan & 0xFF) as u32, k.scan > 0xFF), Some(i), "{}", k.code);
        }
        assert_eq!((by_scan(0x21D, false), by_scan(0x7F, false)), (None, None));
    }
}
