//! IVY Touch: the phone in a window on the PC, over Android's wireless debugging.
//!
//! scrcpy shows the phone and passes on mouse and keyboard (`adb.rs`). What is here: pairing once,
//! finding the phone whatever its address is today, getting it back when it is gone, watching how
//! the connection is doing, and saying plainly what is wrong.
//!
//! One thread does all of it. While the phone's window is closed and its page is not open, that
//! thread sleeps, and neither adb nor scrcpy runs.
use crate::adb::{self, Adb, Line};
use crate::dock::{self, Card, Dock, Look, Place, Wish};
use crate::engine::Shared;
use crate::lock::{self, Came, Code};
use crate::mdns::{self, Found};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::net::{Ipv4Addr, SocketAddrV4};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::mpsc::{channel, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const CONNECT: &str = "_adb-tls-connect._tcp";
const PAIRING: &str = "_adb-tls-pairing._tcp";

/// No answer for this long means the phone is gone, whatever adb still believes.
const GONE: Duration = Duration::from_millis(5500);
/// Answers slower than this mean the picture is too much for the connection.
const SLOW: Duration = Duration::from_millis(280);

// ---- settings

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct TouchCfg {
    /// "auto" or one of LEVELS
    pub quality: String,
    /// longest side of the picture: 0 = by quality, 1 = as the phone has it
    pub size: u32,
    /// pictures per second at most, 0 = by quality
    pub fps: u32,
    /// in front of other windows: the phone's window while it floats, and ours while the phone sits in it
    pub top: bool,
    pub front: bool,
    pub full: bool,
    /// remember size and position
    pub keep: bool,
    /// inside of the phone's window while the phone is upright; no height = not known yet
    pub x: i32,
    pub y: i32,
    pub h: i32,
    /// the bar with the buttons
    pub bar: bool,
    /// the phone sits inside the window of IVY Toolbox, on this side: "left", "mid" or "right"
    pub inside: bool,
    pub side: String,
    /// the phone's own screen stays dark
    pub dark: bool,
    /// how bright its picture here is, in percent
    pub bright: u8,
    pub awake: bool,
    /// its sound comes out of the PC
    pub sound: bool,
    /// how much is kept in reserve against pauses of the Wi-Fi: "quick", "steady" or "film"
    pub flow: String,
    /// "text" (letters are sent as text) or "keys" (like a keyboard on the phone)
    pub typing: String,
    /// what is held for scrcpy's own shortcuts: "rctrl" or "lalt"
    pub hold: String,
    /// opens and closes the phone's window from anywhere
    pub key: String,
}

impl Default for TouchCfg {
    fn default() -> Self {
        TouchCfg { quality: "auto".into(), size: 0, fps: 0, top: false, front: false, full: false, keep: true, x: 0, y: 0, h: 0, bar: true, inside: false, side: "right".into(), dark: false, bright: 100, awake: true, sound: true, flow: "steady".into(), typing: "text".into(), hold: "rctrl".into(), key: "Alt+T".into() }
    }
}

impl TouchCfg {
    pub fn tidy(&mut self) {
        let d = TouchCfg::default();
        if self.quality != "auto" && level_of(&self.quality).is_none() {
            self.quality = d.quality;
        }
        if ![0, 1, 1024, 1280, 1600, 1920, 2400].contains(&self.size) {
            self.size = 0;
        }
        if ![0, 30, 60, 90, 120].contains(&self.fps) {
            self.fps = 0;
        }
        if !["quick", "steady", "film"].contains(&self.flow.as_str()) {
            self.flow = d.flow;
        }
        if !["text", "keys"].contains(&self.typing.as_str()) {
            self.typing = d.typing;
        }
        if !["rctrl", "lalt"].contains(&self.hold.as_str()) {
            self.hold = d.hold;
        }
        self.bright = self.bright.clamp(dock::DARKEST, 100);
        if !SIDES.contains(&self.side.as_str()) {
            self.side = d.side;
        }
        if !self.key.is_empty() && crate::sys::parse_key(&self.key).is_none() {
            self.key = d.key;
        }
        if !(200..=8000).contains(&self.h) || self.x.abs() > 40_000 || self.y.abs() > 40_000 {
            (self.x, self.y, self.h) = (0, 0, 0);
        }
    }

    /// The same phone window has to be opened anew for these.
    fn needs_restart(&self, was: &TouchCfg) -> bool {
        let k = |c: &TouchCfg| (c.quality.clone(), c.size, c.fps, c.awake, c.sound, c.flow.clone(), c.typing.clone(), c.hold.clone());
        k(self) != k(was)
    }
}

/// Where the phone can sit in our window
const SIDES: [&str; 3] = ["left", "mid", "right"];

fn side_of(name: &str) -> u8 {
    SIDES.iter().position(|s| *s == name).map_or(3, |i| i as u8 + 1)
}

/// Name, longest side (1 = the phone's own), megabits a second, pictures a second
/// for H.265, which needs about a third less than H.264 for the same picture.
pub const LEVELS: [(&str, u32, u32, u32); 5] = [("light", 1024, 3, 60), ("fair", 1280, 6, 120), ("good", 1600, 9, 120), ("fine", 1920, 15, 120), ("best", 1, 28, 120)];

fn level_of(name: &str) -> Option<usize> {
    LEVELS.iter().position(|l| l.0 == name)
}

/// The best level a connection of so many megabits a second carries with ease. What is left over is needed after every pause,
/// to catch up before one notices.
fn level_for(mbps: f32) -> usize {
    LEVELS.iter().rposition(|l| mbps >= l.2 as f32 * 3.2).unwrap_or(0)
}

/// What scrcpy is told.
fn arguments(c: &TouchCfg, level: usize, serial: &str, name: &str, rate: u32, place: Option<Place>, plain: bool) -> Vec<String> {
    let (_, size, mbps, fps) = LEVELS[level.min(LEVELS.len() - 1)];
    let size = if c.size > 0 { c.size } else { size };
    // More pictures than the monitor shows would be for nothing.
    let fps = if c.fps > 0 { c.fps } else { fps.min(rate) };
    let mut a: Vec<String> = vec![format!("--serial={serial}"), format!("--window-title={name}"), format!("--video-bit-rate={mbps}M"), format!("--max-fps={fps}"), format!("--shortcut-mod={}", c.hold), "--no-terminal-title".into()];
    if size > 1 {
        a.push(format!("--max-size={size}"));
    }
    // Not every phone can do it. Then the usual H.264 has to do.
    if !plain {
        a.push("--video-codec=h265".into());
    }
    a.push(if c.typing == "keys" { "--keyboard=uhid" } else { "--keyboard=sdk" }.into());
    // scrcpy keeps 50 ms of sound. When the Wi-Fi pauses for longer, the sound runs dry, and then it is played faster or slower
    // to get back to those 50 ms, which one hears as distortion. With 200 ms neither happens.
    if c.sound && c.flow != "quick" {
        a.push("--audio-buffer=200".into());
    }
    // For films the picture waits for the sound. Taps are seen later then.
    if c.flow == "film" {
        a.push("--video-buffer=150".into());
    }
    for (on, what) in [(!c.sound, "--no-audio"), (c.dark, "--turn-screen-off"), (c.awake, "--keep-active"), (c.top, "--always-on-top"), (c.full && !c.inside, "--fullscreen")] {
        if on {
            a.push(what.into());
        }
    }
    if let Some(p) = place.filter(|_| c.keep) {
        // The width follows from the shape of the phone.
        a.extend([format!("--window-x={}", p.x), format!("--window-y={}", p.y), format!("--window-height={}", p.h)]);
    }
    a
}

// ---- which phone it is

/// Kept next to the engine, never in the settings: those are uploaded with the project.
#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
struct Phone {
    /// what it calls itself on the network, the same for good
    guid: String,
    name: String,
    ip: Option<Ipv4Addr>,
    /// changes only when wireless debugging is switched off and on
    port: u16,
    android: String,
    /// the quality that worked here last, for "auto"
    level: Option<usize>,
}

impl Phone {
    fn file() -> PathBuf {
        adb::dir().join("phone.json")
    }
    fn load() -> Option<Phone> {
        serde_json::from_slice::<Phone>(&std::fs::read(Phone::file()).ok()?).ok().filter(|p| !p.guid.is_empty())
    }
    fn save(&self) {
        let _ = std::fs::create_dir_all(adb::dir());
        let _ = std::fs::write(Phone::file(), serde_json::to_vec_pretty(self).unwrap_or_default());
    }
}

// ---- what the page gets to know

#[derive(Clone, Default, PartialEq, Serialize)]
pub struct Pairing {
    pub on: bool,
    /// the code to scan: its size, and its dark squares as one line of a drawing
    pub qr: (i32, String),
    /// the phone shows its six digits right now
    pub seen: bool,
    pub busy: bool,
    pub error: String,
}

#[derive(Clone, Default, PartialEq, Serialize)]
pub struct State {
    /// scrcpy is there; while it is fetched, how far
    pub engine: bool,
    pub load: Option<u32>,
    /// a phone is paired
    pub paired: bool,
    pub name: String,
    pub android: String,
    /// "closed", "looking", "connecting", "open"
    pub step: String,
    /// "", "debug_off", "gone", "offline", "refused", "strange", "engine"
    pub trouble: String,
    pub detail: String,
    /// seen on the network a moment ago; nothing while nobody looks
    pub here: Option<bool>,
    pub pair: Pairing,
    /// the quality in use, and that it was lowered or should be
    pub level: String,
    pub picture: String,
    pub lowered: bool,
    pub slow: bool,
    /// how long the phone takes to answer, in ms
    pub delay: Option<u32>,
    pub recording: bool,
    /// the phone lets the PC press things; false = Xiaomi's second switch is off
    pub input: Option<bool>,
    /// a code for the lock screen is kept. What it is, nobody gets to know
    pub code: bool,
    /// how the last press of the power button or the saving went: "", "none" (no code is kept), "wrong", "closed", "covered", "saved", "unsure", "odd"
    pub lock: String,
    /// a file that was just made, and a number that goes up with each
    pub made: (u32, String),
    /// the phone sits in the window of IVY Toolbox, or should
    pub inside: bool,
    pub side: String,
    pub top: bool,
    pub front: bool,
    pub dark: bool,
    /// how bright its picture here is, in percent
    pub bright: u8,
    /// its window is held over ours right now: 1 left, 2 middle, 3 right
    pub over: u8,
    /// goes up when it arrives somewhere
    pub landed: u32,
    /// shape of its picture, width by height in thousandths
    pub shape: u32,
    /// this PC is in the slow 2.4 GHz part of the Wi-Fi
    pub slow_band: bool,
}

/// What is wrong, in one line, and what to do about it: for the card in place of the phone.
fn words(trouble: &str, name: &str) -> (String, String) {
    let name = if name.is_empty() { "your phone" } else { name };
    match trouble {
        "debug_off" => ("Wireless debugging is off".into(), format!("Turn it on again on {name}: Developer options, Wireless debugging. The window comes back by itself. Click here for the steps.")),
        "gone" => (format!("Cannot find {name}"), "Is it switched on and in the same Wi-Fi as this PC? The window comes back by itself. Click here for help.".into()),
        "offline" => ("This PC has no network".into(), "The window comes back by itself once the PC is in your Wi-Fi again.".into()),
        _ => (format!("Looking for {name}…"), "The connection was lost. The window comes back by itself.".into()),
    }
}

pub enum Cmd {
    Fetch,
    PairStart,
    PairStop,
    /// the six digits, and the address if it had to be typed too
    PairCode(String, Option<SocketAddrV4>),
    Open,
    Close,
    Toggle,
    Key(String),
    Shot,
    Record,
    Forget,
    /// the code of the lock screen, typed by the user; nothing takes it away
    Code(Option<Code>),
    Lock(Came),
    /// the settings or the look of the window changed
    Changed,
    /// its page is open
    View(bool),
    Bar(dock::News, u64),
    /// our window, and the place for the phone in it
    Slot(isize, Option<[i32; 4]>, [i32; 2]),
    /// put it inside on this side
    Inside(String),
    /// let it float; true when it is pulled out with the mouse
    Float(bool),
    /// our window closes
    HomeGone,
    Wheel(i32),
    Bright(u32),
    Band(bool),
    Ended(u64, i32),
    RecordEnded(i32),
    Made(Option<PathBuf>, &'static str),
    /// Windows wakes up or gets a network again
    Wake,
    Quit(Sender<()>),
}

/// The rest of the program holds on to this.
#[derive(Clone)]
pub struct Touch {
    pub state: Arc<Mutex<State>>,
    /// the window of IVY Toolbox is asked for
    pub help: Arc<AtomicBool>,
    to: Sender<Cmd>,
}

impl Touch {
    pub fn start(sh: Arc<Shared>, wake: impl Fn() + Send + 'static) -> Touch {
        let (to, from) = channel();
        let t = Touch { state: Default::default(), help: Default::default(), to: to.clone() };
        let (state, help) = (t.state.clone(), t.help.clone());
        std::thread::Builder::new().name("touch".into()).spawn(move || Worker::new(sh, state, help, to, wake).run(from)).unwrap();
        t
    }

    pub fn send(&self, c: Cmd) {
        let _ = self.to.send(c);
    }

    /// Closes the phone's window and finishes a recording before the program ends.
    pub fn stop(&self) {
        let (a, b) = channel();
        self.send(Cmd::Quit(a));
        let _ = b.recv_timeout(Duration::from_secs(3));
    }

    /// What the page asks for.
    pub fn page(&self, what: &str, arg: &str, at: &str) {
        self.send(match what {
            "fetch" => Cmd::Fetch,
            "pair" => Cmd::PairStart,
            "pair_stop" => Cmd::PairStop,
            "code" => Cmd::PairCode(arg.into(), at.trim().parse().ok()),
            "open" => Cmd::Open,
            "close" => Cmd::Close,
            "key" => Cmd::Key(arg.into()),
            "shot" => Cmd::Shot,
            "record" => Cmd::Record,
            "wheel" => Cmd::Wheel(arg.parse().unwrap_or(0)),
            "bright" => Cmd::Bright(arg.parse().unwrap_or(50)),
            "in" => Cmd::Inside(arg.into()),
            "out" => Cmd::Float(arg == "pull"),
            "forget" => Cmd::Forget,
            "code_save" => match Code::new(arg) {
                Some(c) => Cmd::Code(Some(c)),
                None => {
                    self.state.lock().unwrap().lock = "odd".into();
                    Cmd::Changed
                }
            },
            "code_forget" => Cmd::Code(None),
            _ => return,
        });
    }
}

// ---- the thread that does it

/// The phone's window while it is open.
struct Run {
    id: u64,
    pid: u32,
    serial: String,
    line: Line,
    dock: Dock,
    since: Instant,
    shown: bool,
    level: usize,
    slow: u32,
    /// since when there was no hitch
    smooth: Instant,
    asked: Instant,
}

struct Recording {
    pid: u32,
    file: PathBuf,
}

struct Secret {
    name: String,
    word: String,
    /// where the phone waits for the six digits
    at: Option<SocketAddrV4>,
    /// phones we have knocked at already
    tried: Vec<String>,
    since: Instant,
}

struct Worker {
    sh: Arc<Shared>,
    state: Arc<Mutex<State>>,
    help: Arc<AtomicBool>,
    to: Sender<Cmd>,
    wake: Box<dyn Fn() + Send>,
    adb: Adb,
    phone: Option<Phone>,
    cfg: TouchCfg,
    /// the phone's window is wanted
    want: bool,
    run: Option<Run>,
    ids: u64,
    /// looking since, and when the phone was last asked for in other ways
    lost: Option<Instant>,
    checked: Option<Instant>,
    fails: u32,
    card: Option<Card>,
    secret: Option<Secret>,
    view: bool,
    recording: Option<Recording>,
    level: Option<usize>,
    /// the last error scrcpy spoke of
    said: Arc<Mutex<String>>,
    last_place: Option<Place>,
    /// the connection was lost and came back then
    back: Option<Instant>,
    /// it is being looked for after it was there
    again: bool,
    /// when to say once more that the phone's own screen stays dark
    darken: Option<Instant>,
    used: Instant,
    /// our window and the place in it
    slot: (isize, Option<[i32; 4]>, [i32; 2]),
    /// this phone does not manage H.265
    plain: bool,
}

impl Worker {
    fn new(sh: Arc<Shared>, state: Arc<Mutex<State>>, help: Arc<AtomicBool>, to: Sender<Cmd>, wake: impl Fn() + Send + 'static) -> Worker {
        let cfg = sh.cfg.lock().unwrap().touch.clone();
        let phone = Phone::load();
        let w = Worker { sh, state, help, to, wake: Box::new(wake), adb: Adb::default(), phone, cfg, want: false, run: None, ids: 0, lost: None, checked: None, fails: 0, card: None, secret: None, view: false, recording: None, level: None, said: Default::default(), last_place: None, back: None, again: false, darken: None, used: Instant::now(), slot: (0, None, [0; 2]), plain: false };
        w.tell(|s| {
            s.engine = adb::ready();
            s.step = "closed".into();
            s.code = lock::there();
            if lock::failed() {
                s.lock = "closed".into();
            }
            (s.inside, s.side, s.shape, s.top, s.front, s.dark, s.bright) = (w.cfg.inside, w.cfg.side.clone(), 460, w.cfg.top, w.cfg.front, w.cfg.dark, w.cfg.bright);
        });
        w.tell_phone();
        w
    }

    fn tell(&self, f: impl FnOnce(&mut State)) {
        let changed = {
            let mut s = self.state.lock().unwrap();
            let was = s.clone();
            f(&mut s);
            *s != was
        };
        if changed {
            (self.wake)();
        }
    }

    fn tell_phone(&self) {
        let p = self.phone.clone().unwrap_or_default();
        self.tell(|s| (s.paired, s.name, s.android) = (!p.guid.is_empty(), p.name, p.android));
    }

    fn name(&self) -> String {
        self.phone.as_ref().map(|p| p.name.clone()).filter(|n| !n.is_empty()).unwrap_or_else(|| "Phone".into())
    }

    /// How long nothing has to be done. Nothing at all to do: until somebody asks for something.
    fn pause(&mut self) -> Option<Duration> {
        let ms = Duration::from_millis;
        if self.secret.is_some() {
            Some(ms(60))
        } else if self.run.is_some() {
            Some(ms(1000))
        } else if self.want {
            // At once at first, then with rests; one small packet a time.
            Some(ms(match self.lost.map_or(0, |l| l.elapsed().as_secs()) {
                0..=60 => 250,
                61..=600 => 2000,
                _ => 6000,
            }))
        } else if self.view && self.phone.is_some() {
            Some(ms(3500))
        } else if self.adb.running() {
            Some(ms(5000))
        } else {
            None
        }
    }

    fn run(mut self, from: Receiver<Cmd>) {
        loop {
            let got = match self.pause() {
                Some(p) => from.recv_timeout(p),
                None => from.recv().map_err(|_| RecvTimeoutError::Disconnected),
            };
            match got {
                Ok(Cmd::Quit(done)) => {
                    self.want = false;
                    self.shut();
                    let _ = done.send(());
                    return;
                }
                Ok(c) => self.obey(c),
                Err(RecvTimeoutError::Timeout) => self.tick(),
                Err(RecvTimeoutError::Disconnected) => return,
            }
        }
    }

    fn obey(&mut self, c: Cmd) {
        self.used = Instant::now();
        match c {
            Cmd::Fetch => self.fetch(),
            Cmd::PairStart => self.pair_start(),
            Cmd::PairStop => {
                self.secret = None;
                self.tell(|s| s.pair = Pairing::default());
            }
            Cmd::PairCode(code, at) => self.pair_code(&code, at),
            Cmd::Open => self.open(),
            Cmd::Close => self.close(),
            Cmd::Toggle => {
                if self.want {
                    self.close()
                } else if self.phone.is_some() && adb::ready() {
                    self.open()
                } else {
                    // Nothing to open yet: the page explains.
                    self.ask_help()
                }
            }
            Cmd::Key(k) => self.press(&k),
            Cmd::Shot => self.shot(),
            Cmd::Record => self.record(),
            Cmd::Forget => {
                self.close();
                self.phone = None;
                self.level = None;
                let _ = std::fs::remove_file(Phone::file());
                lock::forget();
                self.tell(|s| *s = State { engine: s.engine, step: "closed".into(), made: std::mem::take(&mut s.made), inside: s.inside, side: s.side.clone(), top: s.top, front: s.front, dark: s.dark, bright: s.bright, landed: s.landed, shape: s.shape, ..Default::default() });
            }
            Cmd::Changed => {
                (self.wake)();
                self.changed()
            }
            Cmd::Code(c) => self.code(c),
            Cmd::Lock(r) => {
                // Waking switched the phone's own screen on as well.
                if r != Came::Asleep && self.cfg.dark {
                    self.darken = Some(Instant::now() + Duration::from_millis(700));
                }
                self.tell(|s| s.lock = match r { Came::Closed => "closed", Came::Covered => "covered", _ => "" }.into());
            }
            Cmd::View(v) => {
                self.view = v;
                if v {
                    self.tick();
                } else {
                    self.secret = None;
                    self.tell(|s| (s.here, s.pair) = (None, Pairing::default()));
                }
            }
            Cmd::Bar(n, id) => match n {
                dock::News::Window => self.shown(id),
                dock::News::Press("help") => self.ask_help(),
                dock::News::Press("stop") => self.close(),
                dock::News::Press(b) => self.press(b),
                dock::News::Wheel(n) => self.volume(n),
                dock::News::Bright(p) => self.bright(p),
                dock::News::Over(v) => self.tell(|s| s.over = v),
                dock::News::Drop => {
                    let over = self.state.lock().unwrap().over;
                    self.inside(true, false, SIDES.get((over as usize).wrapping_sub(1)).copied())
                }
                dock::News::Landed(_) => self.tell(|s| (s.over, s.landed) = (0, s.landed + 1)),
                dock::News::Turned(a) => self.tell(|s| s.shape = (a.clamp(0.2, 5.0) * 1000.0).round() as u32),
            },
            Cmd::Slot(home, slot, zones) => {
                self.slot = (home, slot, zones);
                if let Some(r) = &self.run {
                    r.dock.place_at(|w| (w.home, w.slot, w.zones) = (home, slot, zones));
                }
            }
            Cmd::Inside(side) => self.inside(true, false, SIDES.iter().find(|s| **s == side).copied()),
            Cmd::Float(pull) => self.inside(false, pull, None),
            Cmd::HomeGone => {
                self.slot = (0, None, [0; 2]);
                // It lives in there, so it goes along.
                if self.run.as_ref().is_some_and(|r| r.dock.docked()) {
                    self.close();
                } else if let Some(r) = &self.run {
                    r.dock.place_at(|w| (w.home, w.slot) = (0, None));
                }
            }
            Cmd::Bright(p) => self.bright(p.min(100) as u8),
            Cmd::Wheel(n) => self.volume(n.clamp(-20, 20)),
            Cmd::Band(v) => self.tell(|s| s.slow_band = v),
            Cmd::Ended(id, code) => self.ended(id, code),
            Cmd::RecordEnded(code) => {
                if let Some(r) = self.recording.take() {
                    let ok = std::fs::metadata(&r.file).is_ok_and(|m| m.len() > 0);
                    let _ = code;
                    self.made(ok.then_some(r.file), "record");
                }
                self.tell(|s| s.recording = false);
                if let Some(r) = &self.run {
                    r.dock.change(|w| w.recording = false);
                }
            }
            Cmd::Made(file, button) => self.made(file, button),
            Cmd::Wake => {
                if self.want && self.run.is_none() {
                    self.lost = Some(Instant::now());
                    self.tick();
                }
            }
            Cmd::Quit(_) => {}
        }
    }

    fn ask_help(&self) {
        self.help.store(true, Relaxed);
        (self.wake)();
    }

    fn fetch(&mut self) {
        self.tell(|s| (s.load, s.trouble, s.detail) = (Some(0), String::new(), String::new()));
        let r = adb::fetch(|p| self.tell(|s| s.load = Some(p)));
        self.tell(|s| {
            (s.load, s.engine) = (None, adb::ready());
            if let Err(e) = r {
                (s.trouble, s.detail) = ("engine".into(), e);
            }
        });
    }

    fn tick(&mut self) {
        if self.secret.is_some() {
            return self.pair_look();
        }
        if self.run.is_some() {
            return self.watch();
        }
        if self.want {
            return self.seek();
        }
        if self.view && self.phone.is_some() {
            let here = self.find(Duration::from_millis(900)).is_some();
            // One lost packet is no news.
            let here = here || self.find(Duration::from_millis(900)).is_some();
            self.tell(|s| {
                s.here = Some(here);
                if here && ["debug_off", "gone", "offline"].contains(&s.trouble.as_str()) {
                    s.trouble.clear();
                }
            });
            if !here {
                self.explain();
            }
        }
        // Nobody has needed it for a while: then it does not run.
        if self.adb.running() && self.used.elapsed() > Duration::from_secs(if self.view { 60 } else { 15 }) {
            self.adb.stop();
        }
    }

    // ---- finding and connecting

    /// Where the phone is right now.
    fn find(&self, wait: Duration) -> Option<SocketAddrV4> {
        let p = self.phone.as_ref()?;
        mdns::ask(&[CONNECT], p.ip, wait, |f| f.iter().any(|f| f.name == p.guid)).into_iter().find(|f| f.name == p.guid).map(|f| f.at)
    }

    /// The phone does not answer: why? Looked into now and then only.
    fn explain(&mut self) {
        if self.checked.is_some_and(|c| c.elapsed() < Duration::from_secs(4)) {
            return;
        }
        self.checked = Some(Instant::now());
        let why = if mdns::addresses().is_empty() {
            "offline"
        } else if self.phone.as_ref().and_then(|p| p.ip).is_some_and(mdns::there) {
            // It is there, it only offers nothing.
            "debug_off"
        } else {
            "gone"
        };
        self.tell(|s| s.trouble = why.into());
    }

    fn open(&mut self) {
        if let Some(r) = &self.run {
            return r.dock.front();
        }
        if !adb::ready() || self.phone.is_none() {
            return;
        }
        self.secret = None;
        (self.want, self.fails, self.checked) = (true, 0, None);
        self.lost = Some(Instant::now());
        self.tell(|s| (s.step, s.trouble, s.detail, s.pair, s.lowered, s.slow) = ("looking".into(), String::new(), String::new(), Pairing::default(), false, false));
        self.seek();
    }

    /// Looks for the phone once and goes on from there.
    fn seek(&mut self) {
        // Mostly it is where it was. That door is quicker than any search.
        let old = self.phone.as_ref().and_then(|p| Some(SocketAddrV4::new(p.ip?, p.port))).filter(|a| a.port() > 0);
        if let Some(at) = old.filter(|a| mdns::open(*a, Duration::from_millis(600))) {
            if let Ok(serial) = self.connect(at) {
                return self.launch(serial);
            }
            // Somebody else lives there now. So look for it properly.
            if let Some(p) = self.phone.as_mut() {
                p.port = 0;
            }
        }
        if let Some(at) = self.find(Duration::from_millis(1100)) {
            self.checked = None;
            match self.connect(at) {
                Ok(serial) => return self.launch(serial),
                Err(e) => {
                    self.fails += 1;
                    if e == "refused" || self.fails >= 4 {
                        self.want = false;
                        self.card = None;
                        let refused = e == "refused";
                        return self.tell(|s| (s.step, s.trouble, s.detail) = ("closed".into(), if refused { "refused" } else { "strange" }.into(), if refused { String::new() } else { e }));
                    }
                }
            }
            return;
        }
        let lost = self.lost.get_or_insert_with(Instant::now).elapsed();
        if lost > Duration::from_secs(3600) {
            // An hour is enough. The page still says why.
            return self.close();
        }
        // Right after a hiccup the phone needs a moment to offer itself again.
        if lost > Duration::from_secs(4) {
            self.explain();
        }
        self.show_card();
    }

    fn show_card(&mut self) {
        // Only in place of a window that was there. Before that, the page tells it.
        let Some(p) = self.last_place.filter(|_| !self.cfg.inside || self.slot.1.is_none()) else { return };
        let (title, text) = words(&self.state.lock().unwrap().trouble, &self.name());
        match &self.card {
            Some(c) => c.say(&title, &text),
            None => {
                let (to, ui) = (self.to.clone(), self.sh.cfg.lock().unwrap().ui.clone());
                self.card = Some(Card::show(Some(p), Look::of(&ui.bar), ui.zoom, &title, &text, move |n| {
                    let _ = to.send(Cmd::Bar(n, 0));
                }));
            }
        }
    }

    /// "refused" when the phone does not know this PC any more, otherwise what adb said.
    fn connect(&mut self, at: SocketAddrV4) -> Result<String, String> {
        self.tell(|s| s.step = "connecting".into());
        self.adb.start()?;
        let serial = at.to_string();
        let alive = |s: &str| adb::run(&["-s", s, "get-state"], Duration::from_secs(3)) == (true, "device".to_string());
        if !alive(&serial) {
            // What is left of an earlier connection would only be in the way.
            adb::run(&["disconnect"], Duration::from_secs(3));
            let (_, said) = adb::run(&["connect", &serial], Duration::from_secs(9));
            if said.contains("authenticate") || said.contains("unauthorized") {
                return Err("refused".into());
            }
            let t = Instant::now();
            while !alive(&serial) {
                if !said.contains("connected to") || t.elapsed() > Duration::from_secs(4) {
                    return Err(if said.is_empty() { "The phone did not answer adb.".into() } else { said });
                }
                std::thread::sleep(Duration::from_millis(60));
            }
        }
        self.learn(&serial, at);
        Ok(serial)
    }

    /// Name, version, and whether the phone lets us press things.
    fn learn(&mut self, serial: &str, at: SocketAddrV4) {
        let ask = "for p in ro.product.marketname ro.product.model ro.build.version.release ro.product.manufacturer persist.security.adbinput; do echo \"$p=$(getprop $p)\"; done";
        let (ok, out) = adb::run(&["-s", serial, "shell", ask], Duration::from_secs(5));
        let get = |k: &str| out.lines().find_map(|l| l.trim().strip_prefix(k)?.strip_prefix('=')).unwrap_or("").to_string();
        let mut p = self.phone.clone().unwrap_or_default();
        (p.ip, p.port) = (Some(*at.ip()), at.port());
        if ok {
            p.name = [get("ro.product.marketname"), get("ro.product.model")].into_iter().find(|n| !n.is_empty()).unwrap_or(p.name);
            p.android = get("ro.build.version.release");
            let input = allows_input(&get("ro.product.manufacturer"), &get("persist.security.adbinput"));
            self.tell(|s| s.input = Some(input));
        }
        p.save();
        self.phone = Some(p);
        self.tell_phone();
    }

    /// Which quality to start with: the one that worked last time. Only a new phone is measured, twice, because one that
    /// was just woken up is slow at first.
    fn choose_level(&mut self, serial: &str) -> usize {
        if let Some(l) = level_of(&self.cfg.quality) {
            return l;
        }
        if let Some(l) = self.level.or(self.phone.as_ref().and_then(|p| p.level)).filter(|l| *l < LEVELS.len()) {
            self.level = Some(l);
            return l;
        }
        let l = (0..2).map(|_| self.speed(serial)).fold(0.0, f32::max);
        let l = level_for(l).max(1);
        self.keep_level(l);
        l
    }

    /// For this time and the next.
    fn keep_level(&mut self, l: usize) {
        self.level = Some(l);
        if let Some(p) = self.phone.as_mut().filter(|p| p.level != Some(l)) {
            p.level = Some(l);
            p.save();
        }
    }

    /// Megabits a second from the phone to here.
    fn speed(&self, serial: &str) -> f32 {
        let t = Instant::now();
        let (_, b) = adb::run_raw(&["-s", serial, "exec-out", "head -c 4000000 /dev/zero"], Duration::from_millis(1500));
        // Starting it takes a moment that has nothing to do with the way.
        let took = (t.elapsed().as_secs_f32() - 0.06).max(0.01);
        b.len() as f32 * 8.0 / 1e6 / took
    }

    fn launch(&mut self, serial: String) {
        let level = self.choose_level(&serial);
        let c = self.cfg.clone();
        let place = self.last_place.or((c.h > 0).then_some(Place { x: c.x, y: c.y, w: c.h * 46 / 100, h: c.h })).filter(dock::on_a_monitor);
        let args = arguments(&c, level, &serial, &self.name(), dock::monitor_rate(), place, self.plain);
        self.ids += 1;
        let id = self.ids;
        let Some(line) = Line::open(&serial) else { return };
        let (said, to) = (self.said.clone(), self.to.clone());
        said.lock().unwrap().clear();
        let to2 = to.clone();
        let hear = move |l: &str| {
            if let Some(e) = l.strip_prefix("ERROR:") {
                let mut s = said.lock().unwrap();
                // The first one names the reason, the ones after it only follow.
                if s.is_empty() {
                    *s = e.trim().into();
                }
            }
        };
        match adb::scrcpy(&args, hear, move |code| {
            let _ = to2.send(Cmd::Ended(id, code));
        }) {
            Ok(pid) => {
                let ui = self.sh.cfg.lock().unwrap().ui.clone();
                let calm = ui.more.get("still").and_then(|v| v.as_bool()).unwrap_or(false);
                let wish = Wish { bar: c.bar, recording: self.recording.is_some(), inside: c.inside, home: self.slot.0, slot: self.slot.1, side: side_of(&c.side), zones: self.slot.2, free: place, top: c.top, dark: c.dark, bright: c.bright, calm, ..Wish::new(Look::of(&ui.bar), ui.zoom) };
                let dock = Dock::follow(pid, wish, move |n| {
                    let _ = to.send(Cmd::Bar(n, id));
                });
                self.run = Some(Run { id, pid, serial, line, dock, since: Instant::now(), shown: false, level, slow: 0, smooth: Instant::now(), asked: Instant::now() });
                let (_, size, mbps, fps) = LEVELS[level];
                let (size, fps) = (if c.size > 0 { c.size } else { size }, if c.fps > 0 { c.fps } else { fps.min(dock::monitor_rate()) });
                let picture = format!("{}, {mbps} Mbit/s, up to {fps} pictures a second", if size > 1 { format!("{size} pixels") } else { "The phone's own pixels".into() });
                self.tell(|s| (s.level, s.picture) = (LEVELS[level].0.into(), picture));
            }
            Err(e) => {
                self.want = false;
                self.tell(|s| (s.step, s.trouble, s.detail) = ("closed".into(), "strange".into(), e));
            }
        }
    }

    /// The phone's window is there.
    fn shown(&mut self, id: u64) {
        let Some(r) = self.run.as_mut().filter(|r| r.id == id) else { return };
        (r.shown, r.since) = (true, Instant::now());
        if self.cfg.dark {
            r.line.guard();
        }
        self.back = (self.fails == 0 && self.again).then(Instant::now).or(self.back);
        self.again = false;
        // The window before this one puts the phone's screen on again when it goes, a moment after this one put it out.
        self.darken = self.cfg.dark.then(|| Instant::now() + Duration::from_millis(1800));
        let to = self.to.clone();
        std::thread::spawn(move || {
            let _ = to.send(Cmd::Band(adb::slow_band()));
        });
        (self.lost, self.fails, self.card) = (None, 0, None);
        self.tell(|s| (s.step, s.trouble, s.detail, s.here) = ("open".into(), String::new(), String::new(), Some(true)));
    }

    // ---- while the window is open

    fn watch(&mut self) {
        let Some(r) = self.run.as_mut() else { return };
        if r.asked.elapsed() >= Duration::from_millis(1900) {
            r.asked = Instant::now();
            r.line.ask();
        }
        if self.darken.is_some_and(|t| t <= Instant::now()) {
            self.darken = None;
            r.dock.dark(true, &self.cfg.hold);
        }
        if r.line.silent() > GONE {
            return self.dropped();
        }
        if !r.shown && r.since.elapsed() > Duration::from_secs(22) {
            // It runs, but its window never came. Ended by us it counts as a start that failed.
            return adb::end(r.pid);
        }
        if let Some(p) = r.dock.place() {
            // Turned on its side it has another shape; the upright one is the one to remember.
            self.last_place = Some(if p.h >= p.w { p } else { Place { h: self.last_place.map_or(p.w, |l| l.h), ..p } });
        }
        let delay = r.line.delay();
        // Opening takes all the phone has for a moment, and after a lost connection it has a lot to catch up on. That is not the connection's fault.
        if r.shown && settled(r.since.elapsed(), self.back.map(|b| b.elapsed())) {
            r.slow = if delay.is_some_and(|d| d > SLOW) { r.slow + 1 } else { r.slow.saturating_sub(1) };
        }
        let (tired, level) = (r.slow >= 6, r.level);
        r.smooth = if r.slow == 0 { r.smooth } else { Instant::now() };
        // Minutes without a hitch: next time it may be one better. Not the very best, which is for the fastest Wi-Fi only.
        if self.cfg.quality == "auto" && r.shown && r.smooth.elapsed() > Duration::from_secs(240) && level < 3 {
            if let Some(p) = self.phone.as_mut().filter(|p| p.level != Some(level + 1)) {
                p.level = Some(level + 1);
                p.save();
            }
        }
        self.tell(|s| s.delay = delay.map(|d| (d.as_millis() as u32).div_ceil(10) * 10));
        self.keep_place();
        if tired {
            if self.cfg.quality == "auto" && level > 0 {
                self.keep_level(level - 1);
                self.tell(|s| s.lowered = true);
                self.again();
            } else {
                self.tell(|s| s.slow = level > 0);
            }
        } else if self.run.as_ref().is_some_and(|r| r.slow == 0) {
            self.tell(|s| s.slow = false);
        }
    }

    /// Writes size and position into the settings once they have settled.
    fn keep_place(&mut self) {
        let Some(p) = self.last_place else { return };
        if self.cfg.keep && (p.x, p.y, p.h) != (self.cfg.x, self.cfg.y, self.cfg.h) {
            (self.cfg.x, self.cfg.y, self.cfg.h) = (p.x, p.y, p.h);
            self.sh.aside(|c| (c.touch.x, c.touch.y, c.touch.h) = (p.x, p.y, p.h));
        }
    }

    /// The phone is gone although nobody said so: Wi-Fi off, or out of reach.
    fn dropped(&mut self) {
        if let Some(r) = self.run.take() {
            adb::end(r.pid);
            // Knocking at the old address would only take time.
            adb::run(&["disconnect", &r.serial], Duration::from_secs(2));
        }
        self.look_again();
    }

    fn look_again(&mut self) {
        self.again = true;
        (self.lost, self.checked) = (Some(Instant::now()), None);
        self.tell(|s| (s.step, s.delay, s.slow) = ("looking".into(), None, false));
        self.show_card();
    }

    fn ended(&mut self, id: u64, code: i32) {
        let Some(r) = self.run.take_if(|r| r.id == id) else { return };
        if !self.want {
            return self.shut();
        }
        let shown = r.shown;
        drop(r);
        if code == 0 && shown {
            // Closed with its cross.
            self.want = false;
            return self.shut();
        }
        if !shown {
            self.fails += 1;
            self.plain = true;
            if self.fails >= 3 {
                self.want = false;
                self.shut();
                let e = self.said.lock().unwrap().clone();
                return self.tell(|s| (s.trouble, s.detail) = ("strange".into(), e));
            }
        }
        self.look_again();
    }

    /// Ends the window in good order and waits for it, so scrcpy can put the phone back as it was.
    fn end_run(&mut self) {
        let Some(r) = self.run.take() else { return };
        if r.dock.close() {
            let t = Instant::now();
            while t.elapsed() < Duration::from_millis(1800) && alive(r.pid) {
                std::thread::sleep(Duration::from_millis(20));
            }
        }
        adb::end(r.pid);
    }

    /// The same window anew, with other settings.
    fn again(&mut self) {
        let Some(serial) = self.run.as_ref().map(|r| r.serial.clone()) else { return };
        self.end_run();
        self.launch(serial);
    }

    fn close(&mut self) {
        self.want = false;
        self.end_run();
        self.shut();
    }

    /// Everything that belongs to an open window goes.
    fn shut(&mut self) {
        self.stop_recording();
        self.end_run();
        self.keep_place();
        (self.card, self.lost, self.level, self.last_place) = (None, None, None, None);
        self.used = Instant::now();
        self.tell(|s| (s.step, s.delay, s.slow, s.lowered, s.recording) = ("closed".into(), None, false, false, false));
    }

    fn changed(&mut self) {
        let (new, ui) = {
            let c = self.sh.cfg.lock().unwrap();
            (c.touch.clone(), c.ui.clone())
        };
        let was = std::mem::replace(&mut self.cfg, new);
        if was.quality != self.cfg.quality {
            self.level = None;
            self.tell(|s| (s.lowered, s.slow) = (false, false));
        }
        if self.cfg.needs_restart(&was) {
            return self.again();
        }
        let Some(r) = &mut self.run else { return };
        if was.top != self.cfg.top {
            r.dock.on_top(self.cfg.top);
        }
        let (bar, top, calm) = (self.cfg.bar, self.cfg.top, ui.more.get("still").and_then(|v| v.as_bool()).unwrap_or(false));
        r.dock.change(|w| (w.bar, w.look, w.zoom, w.top, w.calm) = (bar, Look::of(&ui.bar), ui.zoom, top, calm));
    }

    /// Into the window of IVY Toolbox or out of it. It stays like that the next time.
    fn inside(&mut self, v: bool, pull: bool, side: Option<&str>) {
        self.cfg.inside = v;
        if let Some(s) = side {
            self.cfg.side = s.into();
        }
        let side = self.cfg.side.clone();
        self.sh.aside(|c| (c.touch.inside, c.touch.side) = (v, side.clone()));
        // Held over our window until now: the page makes the place, and it flies in.
        self.tell(|s| (s.inside, s.side, s.over) = (v, side.clone(), 0));
        let free = self.last_place.or((self.cfg.h > 0).then_some(Place { x: self.cfg.x, y: self.cfg.y, w: self.cfg.h * 46 / 100, h: self.cfg.h })).filter(dock::on_a_monitor);
        if let Some(r) = &self.run {
            r.dock.place_at(|w| {
                (w.inside, w.side, w.pull, w.free) = (v, side_of(&side), pull, free);
                // The old place is not the new one. The page tells it in a moment.
                if !v {
                    w.slot = None;
                }
            });
        }
    }

    /// The phone's own screen goes dark or comes back, at once and without opening the window anew.
    fn dark(&mut self) {
        let v = !self.cfg.dark;
        self.cfg.dark = v;
        self.darken = None;
        self.sh.aside(|c| c.touch.dark = v);
        if let Some(r) = &mut self.run {
            if v {
                r.line.guard();
            }
            r.dock.dark(v, &self.cfg.hold);
            if !v {
                r.line.light();
            }
            r.dock.change(|w| w.dark = v);
        }
        self.tell(|s| s.dark = v);
    }

    /// Keeps the code of the lock screen, if the phone agrees that it is the right one.
    fn code(&mut self, c: Option<Code>) {
        let Some(c) = c else {
            lock::forget();
            return self.tell(|s| (s.code, s.lock) = (false, String::new()));
        };
        let Some(guid) = self.phone.as_ref().map(|p| p.guid.clone()) else { return };
        let right = self.run.as_ref().and_then(|r| lock::right(&r.serial, &c));
        if right == Some(false) {
            return self.tell(|s| s.lock = "wrong".into());
        }
        let ok = lock::save(&c, &guid);
        self.tell(|s| (s.code, s.lock) = (ok, if right.is_some() { "saved" } else { "unsure" }.into()));
    }

    /// The power button with a code: wakes and opens the phone, or puts it to sleep. False: an ordinary press will do.
    fn power(&mut self) -> bool {
        let (Some(r), Some(p)) = (&self.run, &self.phone) else { return false };
        if lock::failed() {
            return false;
        }
        let Some(c) = lock::load(&p.guid) else { return false };
        let (serial, to) = (r.serial.clone(), self.to.clone());
        std::thread::spawn(move || {
            let _ = to.send(Cmd::Lock(lock::press(&serial, &c)));
        });
        true
    }

    /// In front of other windows, or not any more: what the phone is in right now, its own window or ours.
    fn pin(&mut self) {
        if self.run.as_ref().map_or(self.cfg.inside, |r| r.dock.docked()) {
            self.cfg.front = !self.cfg.front;
        } else {
            self.cfg.top = !self.cfg.top;
        }
        let (top, front) = (self.cfg.top, self.cfg.front);
        self.sh.aside(|c| (c.touch.top, c.touch.front) = (top, front));
        if let Some(r) = &self.run {
            r.dock.on_top(top);
            r.dock.change(|w| w.top = top);
        }
        self.tell(|s| (s.top, s.front) = (top, front));
    }

    // ---- buttons, pictures and films

    /// How bright the picture of the phone is here. The phone itself does not change.
    fn bright(&mut self, p: u8) {
        let p = p.clamp(dock::DARKEST, 100);
        self.cfg.bright = p;
        self.sh.aside(|c| c.touch.bright = p);
        if let Some(r) = &self.run {
            r.dock.change(|w| w.bright = p);
        }
        self.tell(|s| s.bright = p);
    }

    /// The phone's own volume, one step for every notch.
    fn volume(&mut self, n: i32) {
        if let Some(r) = self.run.as_mut().filter(|_| n != 0) {
            let key = if n > 0 { " VOLUME_UP" } else { " VOLUME_DOWN" };
            r.line.say(&format!("input keyevent{} >/dev/null 2>&1", key.repeat(n.unsigned_abs() as usize)));
        }
    }

    fn press(&mut self, b: &str) {
        match b {
            "shot" => return self.shot(),
            "record" => return self.record(),
            "pin" => return self.pin(),
            "dark" => return self.dark(),
            "power" if self.power() => return,
            "full" => {
                if let Some(r) = &self.run {
                    r.dock.full();
                }
                return;
            }
            _ => {}
        }
        let key = match b {
            "back" => "BACK",
            "home" => "HOME",
            "recent" => "APP_SWITCH",
            "louder" => "VOLUME_UP",
            "quieter" => "VOLUME_DOWN",
            "power" => "POWER",
            _ => return,
        };
        if let Some(r) = self.run.as_mut() {
            r.line.key(key);
        }
    }

    fn made(&mut self, file: Option<PathBuf>, button: &'static str) {
        if let Some(r) = self.run.as_ref().filter(|_| file.is_some()) {
            r.dock.change(|w| w.done = Some((button, Instant::now())));
        }
        self.tell(|s| s.made = (s.made.0 + 1, file.and_then(|f| Some(f.file_name()?.to_string_lossy().to_string())).unwrap_or_default()));
    }

    fn shot(&mut self) {
        let Some(serial) = self.run.as_ref().map(|r| r.serial.clone()) else { return };
        let to = self.to.clone();
        std::thread::spawn(move || {
            let (ok, b) = adb::run_raw(&["-s", &serial, "exec-out", "screencap", "-p"], Duration::from_secs(12));
            // Some phones say a word before the picture.
            let start = b.windows(8).take(4096).position(|w| w == b"\x89PNG\r\n\x1a\n");
            let file = start.filter(|_| ok).and_then(|i| {
                let f = new_file("Pictures", "png")?;
                std::fs::write(&f, &b[i..]).ok().map(|_| f)
            });
            let _ = to.send(Cmd::Made(file, "shot"));
        });
    }

    fn record(&mut self) {
        if self.recording.is_some() {
            return self.stop_recording();
        }
        let Some(r) = &self.run else { return };
        let Some(file) = new_file("Videos", "mp4") else { return self.made(None, "record") };
        // A second scrcpy without a window, so the picture on the PC goes on as it is. In H.264, which every player knows.
        let (_, size, mbps, _) = LEVELS[r.level];
        let mut a: Vec<String> = vec![format!("--serial={}", r.serial), "--no-window".into(), "--no-playback".into(), "--no-control".into(), "--no-terminal-title".into(), format!("--record={}", file.display()), format!("--video-bit-rate={}M", (mbps * 3 / 2).max(8)), "--max-fps=60".into()];
        if size > 1 {
            a.push(format!("--max-size={size}"));
        }
        if !self.cfg.sound {
            a.push("--no-audio".into());
        }
        let to = self.to.clone();
        if let Ok(pid) = adb::scrcpy(&a, |_| {}, move |code| {
            let _ = to.send(Cmd::RecordEnded(code));
        }) {
            self.recording = Some(Recording { pid, file });
            r.dock.change(|w| w.recording = true);
            self.tell(|s| s.recording = true);
        }
    }

    /// The end of the film is written after this; `RecordEnded` comes when it is whole.
    fn stop_recording(&mut self) {
        if let Some(r) = &self.recording {
            adb::finish(r.pid);
        }
    }

    // ---- pairing

    fn pair_start(&mut self) {
        if !adb::ready() {
            return;
        }
        let (a, b) = (random(6), random(12));
        let name = format!("ivy-{a}");
        let qr = qr(&format!("WIFI:T:ADB;S:{name};P:{b};;"));
        self.secret = Some(Secret { name, word: b, at: None, tried: vec![], since: Instant::now() });
        self.tell(|s| {
            s.pair = Pairing { on: true, qr, ..Default::default() };
            s.trouble.clear();
        });
    }

    fn pair_look(&mut self) {
        let Some(s) = &self.secret else { return };
        if s.since.elapsed() > Duration::from_secs(900) {
            return self.obey(Cmd::PairStop);
        }
        let (name, word) = (s.name.clone(), s.word.clone());
        let known: Vec<String> = s.tried.clone();
        let all = mdns::ask(&[PAIRING, CONNECT], None, Duration::from_millis(1000), |f| f.iter().any(|f| f.service == PAIRING));
        // Our own code was scanned: the phone waits for us under the name in it.
        if let Some(f) = all.iter().find(|f| f.service == PAIRING && f.name == name) {
            return self.pair(f.at, &word);
        }
        let at = all.iter().find(|f| f.service == PAIRING).map(|f| f.at);
        if let Some(s) = self.secret.as_mut() {
            s.at = at;
        }
        self.tell(|s| s.pair.seen = at.is_some());
        // Paired with this PC long ago, by whatever program: then nothing has to be done.
        if at.is_none() {
            if let Some(f) = all.into_iter().find(|f| f.service == CONNECT && !known.contains(&f.name)) {
                if let Some(s) = self.secret.as_mut() {
                    s.tried.push(f.name.clone());
                }
                self.adopt(f);
            }
        }
    }

    /// Tries a phone that is there. If it lets us in, it is ours.
    fn adopt(&mut self, f: Found) {
        let was = self.phone.replace(Phone { guid: f.name, ..Default::default() });
        match self.connect(f.at) {
            Ok(_) => {
                self.secret = None;
                self.tell(|s| (s.pair, s.step, s.here) = (Pairing::default(), "closed".into(), Some(true)));
            }
            Err(_) => {
                self.phone = was;
                self.tell(|s| s.step = "closed".into());
                self.tell_phone();
            }
        }
    }

    fn pair_code(&mut self, code: &str, at: Option<SocketAddrV4>) {
        let code: String = code.chars().filter(char::is_ascii_digit).collect();
        if code.len() != 6 {
            return self.tell(|s| s.pair.error = "The code has six digits.".into());
        }
        self.tell(|s| (s.pair.busy, s.pair.error) = (true, String::new()));
        let at = at.or_else(|| mdns::ask(&[PAIRING], None, Duration::from_secs(4), |f| !f.is_empty()).first().map(|f| f.at)).or(self.secret.as_ref().and_then(|s| s.at));
        match at {
            Some(at) => self.pair(at, &code),
            None => self.tell(|s| (s.pair.busy, s.pair.error) = (false, "The phone's code is not on the network. Is the window with the six digits still open on the phone? Then type the address below it too.".into())),
        }
    }

    fn pair(&mut self, at: SocketAddrV4, word: &str) {
        self.tell(|s| (s.pair.busy, s.pair.error) = (true, String::new()));
        let said = match self.adb.start() {
            Ok(()) => adb::run(&["pair", &at.to_string(), word], Duration::from_secs(20)).1,
            Err(e) => e,
        };
        let Some(guid) = guid(&said) else {
            // The phone made up a new code by now, and so do we.
            self.pair_start();
            let e = if said.contains("Wrong password") || said.contains("dropped") { "The code did not match. The phone shows a new one each time: open it again and take that.".to_string() } else { format!("Pairing did not work: {}", said.trim_start_matches("Failed: ").trim_start_matches("error: ")) };
            return self.tell(|s| s.pair.error = e);
        };
        self.secret = None;
        self.phone = Some(Phone { guid, ip: Some(*at.ip()), ..Default::default() });
        if let Some(p) = &self.phone {
            p.save();
        }
        // It offers its connection a moment later.
        for _ in 0..3 {
            if let Some(at) = self.find(Duration::from_secs(3)) {
                if self.connect(at).is_ok() {
                    break;
                }
            }
        }
        self.tell_phone();
        self.tell(|s| (s.pair, s.step, s.trouble, s.here) = (Pairing::default(), "closed".into(), String::new(), Some(true)));
    }
}

/// Has the picture run long enough to judge the connection by it?
fn settled(open: Duration, back: Option<Duration>) -> bool {
    open > Duration::from_secs(8) && back.is_none_or(|b| b > Duration::from_secs(25))
}

/// "Successfully paired to 192.168.1.20:41235 [guid=adb-1234-abcd]"
fn guid(said: &str) -> Option<String> {
    let g = said.split_once("guid=")?.1.split([']', ' ', '\r', '\n']).next()?.trim();
    (said.contains("uccessfully paired") && !g.is_empty()).then(|| g.to_string())
}

/// Phones by Xiaomi have a second switch, "USB debugging (Security settings)". Without it they show
/// their picture and ignore every touch.
fn allows_input(maker: &str, switch: &str) -> bool {
    !maker.eq_ignore_ascii_case("xiaomi") || switch.trim() == "1"
}

fn alive(pid: u32) -> bool {
    use windows::Win32::Foundation::{CloseHandle, WAIT_TIMEOUT};
    use windows::Win32::System::Threading::*;
    unsafe {
        let Ok(h) = OpenProcess(PROCESS_SYNCHRONIZE, false, pid) else { return false };
        let w = WaitForSingleObject(h, 0);
        let _ = CloseHandle(h);
        w == WAIT_TIMEOUT
    }
}

/// Letters nobody can guess.
fn random(n: usize) -> String {
    use windows::Win32::Security::Cryptography::{BCryptGenRandom, BCRYPT_USE_SYSTEM_PREFERRED_RNG};
    const ABC: &[u8] = b"abcdefghijkmnpqrstuvwxyzABCDEFGHJKLMNPQRSTUVWXYZ23456789";
    let mut b = vec![0u8; n];
    unsafe {
        let _ = BCryptGenRandom(None, &mut b, BCRYPT_USE_SYSTEM_PREFERRED_RNG);
    }
    b.iter().map(|x| ABC[*x as usize % ABC.len()] as char).collect()
}

fn qr(text: &str) -> (i32, String) {
    let Ok(q) = qrcodegen::QrCode::encode_text(text, qrcodegen::QrCodeEcc::Medium) else { return Default::default() };
    let mut d = String::new();
    for y in 0..q.size() {
        for x in (0..q.size()).filter(|&x| q.get_module(x, y)) {
            d += &format!("M{x} {y}h1v1h-1z");
        }
    }
    (q.size(), d)
}

/// "Pictures" or "Videos" as Windows knows them.
pub fn folder(kind: &str) -> PathBuf {
    use windows::Win32::System::Com::CoTaskMemFree;
    use windows::Win32::UI::Shell::*;
    let id = if kind == "Videos" { FOLDERID_Videos } else { FOLDERID_Pictures };
    let base = unsafe {
        SHGetKnownFolderPath(&id, KF_FLAG_DEFAULT, None).ok().and_then(|p| {
            let s = p.to_string().ok();
            CoTaskMemFree(Some(p.0 as *const _));
            s
        })
    };
    base.map(PathBuf::from).unwrap_or_else(|| Path::new(&std::env::var_os("USERPROFILE").unwrap_or_default()).join(kind)).join("IVY Touch")
}

fn new_file(kind: &str, ending: &str) -> Option<PathBuf> {
    let (d, t) = (folder(kind), unsafe { windows::Win32::System::SystemInformation::GetLocalTime() });
    std::fs::create_dir_all(&d).ok()?;
    let name = format!("Phone {}-{:02}-{:02} {:02}.{:02}.{:02}", t.wYear, t.wMonth, t.wDay, t.wHour, t.wMinute, t.wSecond);
    (1..100).map(|n| d.join(if n == 1 { format!("{name}.{ending}") } else { format!("{name} ({n}).{ending}") })).find(|f| !f.exists())
}

/// What the page has to know about it once.
pub fn about() -> Value {
    json!({ "scrcpy": adb::VERSION, "levels": LEVELS.iter().map(|l| json!([l.0, l.1, l.2, l.3])).collect::<Vec<_>>(), "rate": dock::monitor_rate() })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(f: impl FnOnce(&mut TouchCfg), level: usize, place: Option<Place>) -> String {
        let mut c = TouchCfg::default();
        f(&mut c);
        c.tidy();
        arguments(&c, level, "192.168.1.20:41235", "POCO X8 Pro", 144, place, false).join(" ")
    }

    #[test]
    fn scrcpy_is_told_the_settings() {
        let a = args(|_| {}, 3, None);
        for x in ["--serial=192.168.1.20:41235", "--window-title=POCO X8 Pro", "--video-bit-rate=15M", "--max-fps=120", "--max-size=1920", "--video-codec=h265", "--keep-active", "--keyboard=sdk", "--shortcut-mod=rctrl", "--audio-buffer=200"] {
            assert!(a.contains(x), "{x} in {a}");
        }
        for x in ["--no-audio", "--turn-screen-off", "--always-on-top", "--fullscreen", "--window-x"] {
            assert!(!a.contains(x), "{x} in {a}");
        }
        let a = args(|c| (c.sound, c.dark, c.top, c.full, c.awake, c.typing, c.fps, c.size) = (false, true, true, true, false, "keys".into(), 90, 1), 0, Some(Place { x: -900, y: 40, w: 460, h: 1000 }));
        for x in ["--no-audio", "--turn-screen-off", "--always-on-top", "--fullscreen", "--keyboard=uhid", "--max-fps=90", "--window-x=-900", "--window-y=40", "--window-height=1000"] {
            assert!(a.contains(x), "{x} in {a}");
        }
        assert!(!a.contains("--max-size") && !a.contains("--keep-active"));
        assert!(!args(|c| c.keep = false, 0, Some(Place { x: 1, y: 1, w: 460, h: 1000 })).contains("--window-x"));
        // The phone's own size and pace at the best level, but no more than the monitor shows.
        let a = arguments(&TouchCfg::default(), 4, "a:1", "b", 100, None, true).join(" ");
        assert!(a.contains("--max-fps=100") && !a.contains("--max-size") && !a.contains("h265"));
        assert!(!args(|c| c.flow = "quick".into(), 2, None).contains("-buffer") && args(|c| c.flow = "film".into(), 2, None).contains("--video-buffer=150"));
        assert!(!args(|c| c.sound = false, 2, None).contains("-buffer"));
        // Inside our window there is no full screen to start in.
        assert!(!args(|c| (c.full, c.inside) = (true, true), 2, None).contains("--fullscreen"));
    }

    #[test]
    fn the_quality_fits_the_connection() {
        assert_eq!([2.0, 9.0, 14.0, 26.0, 41.0, 80.0, 600.0].map(level_for), [0, 0, 0, 1, 2, 3, 4]);
        assert!(LEVELS.windows(2).all(|l| l[0].2 < l[1].2));
    }

    #[test]
    fn nonsense_is_put_right() {
        let mut c: TouchCfg = serde_json::from_str(r#"{"quality":"huge","size":77,"fps":9999,"typing":"x","hold":"q","side":"up","flow":"away","key":"T","h":-4,"x":99999999}"#).unwrap();
        c.tidy();
        assert_eq!(c, TouchCfg::default());
        c.key.clear();
        c.tidy();
        assert_eq!(c.key, "");
    }

    #[test]
    fn small_changes_leave_the_window_alone() {
        let c = TouchCfg::default();
        assert!(!TouchCfg { top: true, bar: false, dark: true, x: 5, h: 900, full: true, keep: false, ..c.clone() }.needs_restart(&c));
        assert!(TouchCfg { sound: false, ..c.clone() }.needs_restart(&c) && TouchCfg { fps: 30, ..c.clone() }.needs_restart(&c));
    }

    /// `IVY_PHONE=path of phone.json cargo test --lib -- --ignored --nocapture three_ways`: how long each way to the real phone takes right now.
    #[test]
    #[ignore]
    fn three_ways() {
        let Some(p) = std::env::var_os("IVY_PHONE").and_then(|f| serde_json::from_slice::<Phone>(&std::fs::read(f).ok()?).ok()) else { return };
        let mine = |f: &[Found]| f.iter().any(|f| f.name == p.guid);
        for _ in 0..3 {
            // Everybody first: the other two would wake it.
            let t = Instant::now();
            let all = mine(&mdns::ask(&[CONNECT], None, Duration::from_secs(4), mine));
            println!("asked everybody: {all} after {} ms", t.elapsed().as_millis());
            let t = Instant::now();
            let near = mdns::ask(&[CONNECT], p.ip, Duration::from_secs(4), mine);
            println!("asked itself: {} after {} ms", mine(&near), t.elapsed().as_millis());
            if let Some(f) = near.iter().find(|f| f.name == p.guid) {
                let t = Instant::now();
                let open = mdns::open(f.at, Duration::from_secs(2));
                println!("its door: {open} after {} ms", t.elapsed().as_millis());
            }
        }
    }

    #[test]
    fn nobody_is_judged_too_soon() {
        let s = Duration::from_secs;
        assert!(!settled(s(5), None) && settled(s(9), None));
        // Back from a lost connection it gets more time.
        assert!(!settled(s(20), Some(s(20))) && settled(s(26), Some(s(26))) && settled(s(9), Some(s(300))));
    }

    #[test]
    fn sides_have_numbers() {
        assert_eq!(SIDES.map(side_of), [1, 2, 3]);
        assert_eq!(side_of("elsewhere"), 3);
    }

    #[test]
    fn reads_what_adb_says() {
        assert_eq!(guid("Successfully paired to 192.168.1.86:38069 [guid=adb-0A1B2C3D-x4Yz5a]").as_deref(), Some("adb-0A1B2C3D-x4Yz5a"));
        for bad in ["Failed: Wrong password or connection was dropped.", "", "guid=", "Successfully paired to x"] {
            assert_eq!(guid(bad), None);
        }
    }

    #[test]
    fn xiaomis_second_switch() {
        assert!(!allows_input("Xiaomi", "") && !allows_input("xiaomi", "0") && allows_input("Xiaomi", "1\r") && allows_input("Google", ""));
    }

    #[test]
    fn the_code_to_scan() {
        let (n, d) = qr("WIFI:T:ADB;S:ivy-abcdef;P:0123456789ab;;");
        assert!(n >= 25 && d.starts_with("M0 0h1v1h-1z"));
        let (a, b) = (random(12), random(12));
        assert!(a != b && a.len() == 12 && a.bytes().all(|c| c.is_ascii_alphanumeric()));
    }

    #[test]
    fn every_trouble_has_words() {
        let all = ["", "debug_off", "gone", "offline"].map(|t| words(t, "POCO X8 Pro"));
        assert!(all.iter().enumerate().all(|(i, a)| !a.1.is_empty() && all[..i].iter().all(|b| b.0 != a.0)));
        assert!(words("gone", "").0.contains("your phone"));
    }

    #[test]
    fn no_phone_in_the_settings() {
        // They are uploaded with the project: nothing in them may say which phone it is or where.
        let t = serde_json::to_string(&TouchCfg::default()).unwrap();
        assert!(!t.contains("guid") && !t.contains("ip") && !t.contains("serial"));
        assert!(Phone::file().ends_with(Path::new("touch").join("phone.json")));
    }
}
