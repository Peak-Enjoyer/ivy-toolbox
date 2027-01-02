#![windows_subsystem = "windows"]
//! The floating taskbar as a program of its own. It reads which windows are open, tells its page,
//! and does what is clicked there. While it runs the taskbars of Windows are out of sight; a second
//! copy of it (`--guard`) watches over that and gives them back if this one crashes.
//!
//! `--quit` ends the running one. Always set `IVY_BAR_TEST=1` for tests, or the orders go to the
//! bar that is in use. for tests: `--stay` never hides it, `--seen` lets the bar be photographed, `--for 20`
//! ends it after so many seconds, `--say {"cmd":"look","id":"frost"}` gives the running one an order,
//! `--look frost` starts with another look without saving it.
use ivy::bar::apps::{self, Click, Known, Win};
use ivy::bar::glass::{seen_light, Piece};
use ivy::bar::key::{press, WinKey, GHOST};
use ivy::bar::quick::{Panel, Tell};
use ivy::bar::start::{self, Clerk, Job, Used};
use ivy::bar::tray;
use ivy::bar::view::{self, Place, Stage, View};
use ivy::bar::{self, BarCfg};
use ivy::sys;
use ivy::taskbar::Curtain;
use serde_json::{json, Value};
use std::cell::Cell;
use std::collections::{HashMap, HashSet};
use std::rc::Rc;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use windows::core::{w, PCWSTR};
use windows::Networking::Connectivity::NetworkInformation;
use windows::Win32::Foundation::*;
use windows::Win32::Media::Audio::Endpoints::IAudioEndpointVolume;
use windows::Win32::Media::Audio::{eMultimedia, eRender, IMMDeviceEnumerator, MMDeviceEnumerator};
use windows::Win32::System::Com::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::CreateMutexW;
use windows::Win32::UI::Accessibility::{SetWinEventHook, HWINEVENTHOOK};
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;

const LOOK: usize = 1;
/// the shortcut that keeps the bar on the screen
const STAY: usize = 2;
const TURN: usize = 2;
const WINDOWS_CHANGED: u32 = WM_APP + 1;
const SENSED: u32 = WM_APP + 2;
const LOOKED_UP: u32 = WM_APP + 3;

thread_local! {
    static DIRTY: Cell<bool> = const { Cell::new(true) };
    static MOVED: Cell<bool> = const { Cell::new(false) };
    static DESK: Cell<isize> = const { Cell::new(0) };
    static HOOK: Cell<u32> = const { Cell::new(0) };
    /// Explorer says this when it has made its taskbars, also after a restart
    static MADE: Cell<u32> = const { Cell::new(0) };
    static FLASH: std::cell::RefCell<Vec<isize>> = const { std::cell::RefCell::new(vec![]) };
}

/// Volume and network, looked at away from the window.
#[derive(Clone, Default, PartialEq)]
struct Sense {
    volume: f32,
    mute: bool,
    net: &'static str,
    bars: u8,
}

struct Ears {
    now: Arc<Mutex<Sense>>,
    want: Arc<Mutex<Option<(f32, bool)>>>,
    thread: std::thread::Thread,
}

impl Ears {
    fn start(desk: isize) -> Ears {
        let (now, want): (Arc<Mutex<Sense>>, Arc<Mutex<Option<(f32, bool)>>>) = Default::default();
        let (n, w) = (now.clone(), want.clone());
        let t = std::thread::Builder::new()
            .name("sense".into())
            .spawn(move || unsafe {
                let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
                let en: Option<IMMDeviceEnumerator> = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL).ok();
                let mut turn = 0u32;
                loop {
                    let mut s = n.lock().unwrap().clone();
                    // The default speaker can change at any time, so it is asked for anew.
                    if let Some(v) = en.as_ref().and_then(|e| e.GetDefaultAudioEndpoint(eRender, eMultimedia).ok()).and_then(|d| d.Activate::<IAudioEndpointVolume>(CLSCTX_ALL, None).ok()) {
                        if let Some((to, mute)) = w.lock().unwrap().take() {
                            let _ = v.SetMasterVolumeLevelScalar(to.clamp(0.0, 1.0), std::ptr::null());
                            let _ = v.SetMute(mute, std::ptr::null());
                        }
                        s.volume = (v.GetMasterVolumeLevelScalar().unwrap_or(0.0) * 100.0).round();
                        s.mute = v.GetMute().is_ok_and(|m| m.as_bool());
                    }
                    if turn % 10 == 0 {
                        (s.net, s.bars) = network();
                    }
                    turn += 1;
                    if *n.lock().unwrap() != s {
                        *n.lock().unwrap() = s;
                        let _ = PostMessageW(Some(HWND(desk as *mut _)), SENSED, WPARAM(0), LPARAM(0));
                    }
                    std::thread::park_timeout(Duration::from_millis(600));
                }
            })
            .unwrap();
        Ears { now, want, thread: t.thread().clone() }
    }

    fn set(&self, volume: f32, mute: bool) {
        *self.want.lock().unwrap() = Some((volume, mute));
        self.thread.unpark();
    }
}

fn network() -> (&'static str, u8) {
    let Ok(p) = NetworkInformation::GetInternetConnectionProfile() else { return ("none", 0) };
    if p.IsWlanConnectionProfile().unwrap_or(false) {
        ("wifi", p.GetSignalBars().and_then(|b| b.Value()).unwrap_or(4))
    } else {
        ("wire", 4)
    }
}

/// Presses these keys together, the last one only for a moment.
fn chord(keys: &[VIRTUAL_KEY]) {
    let all: Vec<INPUT> = keys.iter().map(|k| press(k.0, false)).chain(keys.iter().rev().map(|k| press(k.0, true))).collect();
    unsafe { SendInput(&all, std::mem::size_of::<INPUT>() as i32) };
}

/// A bar and what it was told last.
struct Bar {
    v: Rc<View>,
    ready: bool,
    icons: HashSet<String>,
    /// a menu is open or something is being dragged
    busy: bool,
    /// around the bar itself, in pixels of the monitor
    hull: Option<RECT>,
    on: bool,
    /// the Windows key called for its Start menu: it comes up for that
    called: Option<Instant>,
    left: Instant,
    sinking: Option<Instant>,
    /// dark writing: left, middle, right
    ink: [bool; 3],
    born: Instant,
    /// so often the page moved the glass
    moved: u32,
}

struct App {
    desk: HWND,
    cfg: BarCfg,
    stage: Stage,
    bars: Vec<Bar>,
    known: Known,
    wins: Vec<Win>,
    front: isize,
    /// the window of each program that was in front last
    last: HashMap<String, isize>,
    ears: Ears,
    /// for the Start menu: who looks things up, what was found, what is used most
    clerk: Clerk,
    /// behind the glass panels: what they said since the last time
    quick: Panel,
    notes: Panel,
    heard: Arc<Mutex<Vec<Value>>>,
    /// a page that is new has to hear these two: something new at the clock, and the focus timer
    dot: Value,
    focus: Value,
    /// we stand next to Explorer and hear of the icons at the clock
    tray: bool,
    all: Value,
    all_at: Option<Instant>,
    used: Used,
    /// the window that had the keyboard before the Start menu
    before: isize,
    seen: bool,
    save: Option<Instant>,
    fast: bool,
    places: Option<Instant>,
    /// keeps the taskbars of Windows out of sight, and who watches over that
    curtain: Option<Curtain>,
    guard: Option<std::process::Child>,
    key: WinKey,
    /// Windows let us have the shortcut that calls for the Start menu
    key_ok: bool,
    /// the shortcut for staying, as Windows has it from us
    stay_key: String,
    turns: u32,
    /// a page is gone, so its browser part has to be new as well
    anew: bool,
    quit: bool,
}

impl App {
    fn open_bars(&mut self) {
        for b in self.bars.drain(..) {
            b.v.close();
        }
        if std::mem::take(&mut self.anew) {
            if let Err(e) = self.stage.renew() {
                eprintln!("the page: {e}");
                (self.anew, self.places) = (true, Some(Instant::now()));
                return;
            }
        }
        for p in view::places().into_iter().filter(|p| p.main || self.cfg.everywhere) {
            match View::open(&self.stage, &p, &self.cfg.shown(), self.seen) {
                Ok(v) => self.bars.push(Bar { v, ready: false, icons: HashSet::new(), busy: false, hull: None, on: false, called: None, left: Instant::now(), sinking: None, ink: [false; 3], born: Instant::now(), moved: 0 }),
                Err(e) => {
                    eprintln!("{}: {e}", p.name);
                    (self.anew, self.places) = (true, Some(Instant::now()));
                }
            }
        }
    }

    fn settings(&self) -> Value {
        let mut c = serde_json::to_value(self.cfg.shown()).unwrap_or_default();
        c["worn"] = self.cfg.worn.as_ref().map(|w| json!({ "name": w.name, "changed": w.changed && !w.takes, "takes": w.takes })).unwrap_or_default();
        // What is pinned the page hears with the programs.
        c.as_object_mut().map(|c| c.remove("pins"));
        c["start"].as_object_mut().map(|c| c.remove("pins"));
        c
    }

    /// What stands in the Start menu, besides all the apps.
    fn begin(&self) -> Value {
        json!({ "pins": self.cfg.start.pins.iter().map(|p| json!([p.key, p.name])).collect::<Vec<_>>(), "best": self.used.best(14) })
    }

    fn tell_all(&self, v: &Value) {
        self.bars.iter().filter(|b| b.ready).for_each(|b| b.v.tell(v));
    }

    /// Pins and counts from before the list of apps was there, or from an older version, get the
    /// key the app has in the list, so each is known as pinned everywhere.
    fn same_keys(&mut self) {
        let clerk = &self.clerk;
        let new = |k: &str| clerk.entry(k, &[]).map(|e| e.key);
        self.used.rename(new);
        let mut other = false;
        for list in [&mut self.cfg.start.pins, &mut self.cfg.pins] {
            for p in list.iter_mut() {
                if let Some(n) = new(&p.key).filter(|n| *n != p.key) {
                    (p.key, other) = (n, true);
                }
            }
            let mut seen = HashSet::new();
            list.retain(|p| seen.insert(p.key.clone()));
        }
        if other {
            self.save = Some(Instant::now());
            self.refresh();
        }
        self.tell_all(&json!({ "begin": self.begin() }));
    }

    fn looked_up(&mut self) {
        for d in self.clerk.done() {
            if !d["all"].is_null() {
                self.all = d["all"].clone();
                self.same_keys();
            }
            self.tell_all(&d);
        }
        let heard = std::mem::take(&mut *self.heard.lock().unwrap());
        for v in heard {
            for (k, at) in [("dot", &mut self.dot), ("focus", &mut self.focus)] {
                if let Some(n) = v.get(k) {
                    *at = n.clone();
                }
            }
            self.tell_all(&v);
        }
    }

    fn slow(&self) -> f32 {
        2f32.powf((50.0 - self.cfg.pace) / 28.0)
    }

    fn sense(&self) -> Value {
        let s = self.ears.now.lock().unwrap();
        json!({ "volume": s.volume, "mute": s.mute, "net": s.net, "bars": s.bars })
    }

    /// Reads the windows again and tells every bar.
    fn refresh(&mut self) {
        DIRTY.set(false);
        self.wins = self.known.windows();
        for h in FLASH.take() {
            if h != self.front && !self.known.calls.contains(&h) {
                self.known.calls.push(h);
            }
        }
        let f = unsafe { GetForegroundWindow() }.0 as isize;
        // A menu or the Start menu in front: the program behind it keeps its mark.
        if self.wins.iter().any(|w| w.h == f) || apps::class_of(HWND(f as *mut _)) == "Progman" {
            self.front = f;
        }
        if let Some(w) = self.wins.iter().find(|w| w.h == self.front) {
            self.last.insert(w.key.clone(), w.h);
        }
        self.last.retain(|_, h| self.wins.iter().any(|w| w.h == *h));
        let list = self.known.apps(&self.wins, &self.cfg.pins, self.front);
        #[cfg(debug_assertions)]
        {
            let now: Vec<String> = list.iter().map(|a| format!("{}{}{}", a.name, if a.wins.is_empty() { "" } else { "*" }, if a.calls { "!" } else { "" })).collect();
            thread_local!(static WAS: std::cell::RefCell<Vec<String>> = const { std::cell::RefCell::new(vec![]) });
            WAS.with_borrow_mut(|w| {
                if *w != now {
                    eprintln!("apps +{:?} -{:?}", now.iter().filter(|a| !w.contains(a)).collect::<Vec<_>>(), w.iter().filter(|a| !now.contains(a)).collect::<Vec<_>>());
                    *w = now;
                }
            });
        }
        for b in self.bars.iter_mut().filter(|b| b.ready) {
            let mut icons = serde_json::Map::new();
            for a in &list {
                if b.icons.insert(a.key.clone()) {
                    icons.insert(a.key.clone(), self.known.icon(&a.key, &self.cfg.pins, &self.wins, 96).into());
                }
            }
            b.icons.retain(|k| list.iter().any(|a| a.key == *k));
            b.v.tell(&json!({ "apps": list, "icons": icons }));
        }
    }

    fn changed(&mut self) {
        let shown = self.cfg.shown();
        for b in &self.bars {
            b.v.wear(&shown, self.seen);
            b.v.tell(&json!({ "cfg": self.settings() }));
        }
        self.save = Some(Instant::now());
    }

    fn order(&mut self, from: isize, m: Value) {
        let key = m["key"].as_str().unwrap_or("").to_string();
        let win = m["win"].as_i64().unwrap_or(0) as isize;
        let real = |w: isize, me: &App| me.wins.iter().any(|x| x.h == w);
        match m["cmd"].as_str().unwrap_or("") {
            "ready" => {
                let set = self.settings();
                let (sense, main, begin, all) = (self.sense(), bar::presets(), self.begin(), self.all.clone());
                let (pages, places): (Vec<_>, Vec<_>) = (start::SETTINGS.iter().collect(), start::PLACES.iter().map(|p| (p.0, p.1)).collect());
                if let Some(b) = self.bars.iter_mut().find(|b| b.v.win.0 as isize == from) {
                    b.ready = true;
                    eprintln!("{}: ready after {} ms", b.v.place.name, b.born.elapsed().as_millis());
                    b.icons.clear();
                    b.v.tell(&json!({ "cfg": set, "presets": main, "sense": sense, "ink": b.ink, "begin": begin, "all": all, "pages": pages, "places": places, "dot": self.dot, "focus": self.focus }));
                }
                self.refresh();
            }
            "pieces" => {
                let read = |k: &str| serde_json::from_value::<Vec<Piece>>(m[k].clone()).unwrap_or_default();
                let (p, more) = (read("list"), read("solid"));
                if let Some(b) = self.bars.iter_mut().find(|b| b.v.win.0 as isize == from) {
                    let (s, a) = (b.v.place.scale, b.v.area);
                    b.hull = p.iter().filter(|p| p.bar).map(|p| RECT { left: a.left + (p.x * s) as i32, top: a.top + (p.y * s) as i32, right: a.left + ((p.x + p.w) * s) as i32, bottom: a.top + ((p.y + p.h) * s) as i32 }).reduce(|a, b| RECT { left: a.left.min(b.left), top: a.top.min(b.top), right: a.right.max(b.right), bottom: a.bottom.max(b.bottom) });
                    b.moved += 1;
                    // Its first sign of life. If it is not wanted now, it goes to sleep.
                    if b.moved == 1 && !b.v.is_up() {
                        b.sinking = Some(Instant::now());
                    }
                    b.busy = m["busy"].as_bool().unwrap_or(false);
                    b.v.pieces(p, more);
                }
            }
            "thumbs" => {
                let list: Vec<(isize, Piece)> = m["list"].as_array().into_iter().flatten().filter_map(|v| Some((v["win"].as_i64()? as isize, serde_json::from_value(v.clone()).ok()?))).filter(|t| real(t.0, self)).collect();
                if let Some(b) = self.bars.iter().find(|b| b.v.win.0 as isize == from) {
                    b.v.thumbs(&list);
                }
            }
            "click" => {
                let mine: Vec<(isize, bool)> = { let mut v: Vec<_> = self.wins.iter().filter(|w| w.key == key).map(|w| (w.h, unsafe { IsIconic(HWND(w.h as *mut _)).as_bool() })).collect(); v.sort(); v };
                let front = unsafe { GetForegroundWindow() }.0 as isize;
                match apps::click(&mine, front, self.last.get(&key).copied()) {
                    Click::Open => self.launch(&key),
                    Click::Show(h) => apps::show(h),
                    Click::Minimize(h) => apps::minimize(h),
                }
            }
            "new" => self.launch(&key),
            "show" if real(win, self) => apps::show(win),
            "close" if real(win, self) => apps::close(win),
            "close_all" => self.wins.iter().filter(|w| w.key == key).for_each(|w| apps::close(w.h)),
            "end" => {
                let wins: Vec<isize> = self.wins.iter().filter(|w| w.key == key).map(|w| w.h).collect();
                if !wins.is_empty() && !apps::end(&key, &wins) {
                    self.bars.iter().for_each(|b| b.v.tell(&json!({ "cannot": key })));
                }
            }
            "pin" => {
                if let Some(k) = self.cfg.pins.iter().position(|p| p.key == key) {
                    self.cfg.pins.remove(k);
                } else if let Some(p) = apps::pin_of(&key, m["name"].as_str().unwrap_or(""), &self.wins) {
                    self.cfg.pins.push(p);
                }
                self.save = Some(Instant::now());
                self.refresh();
            }
            "order" => {
                let keys: Vec<&str> = m["keys"].as_array().into_iter().flatten().filter_map(|k| k.as_str()).collect();
                let at = |k: &str| keys.iter().position(|x| *x == k).unwrap_or(usize::MAX);
                self.cfg.pins.sort_by_key(|p| at(&p.key));
                self.save = Some(Instant::now());
                self.refresh();
            }
            // The icons next to the clock of Windows: its own taskbar, for a moment.
            "tray" => {
                if let Some(c) = &mut self.curtain {
                    c.peek();
                }
            }
            "start" => chord(&[VK_LWIN]),
            "power_menu" => chord(&[VK_LWIN, VK_X]),
            // The Start menu opened or closed on this monitor.
            "focus" => {
                let f = unsafe { GetForegroundWindow() }.0 as isize;
                let ours = self.bars.iter().any(|b| b.v.win.0 as isize == f);
                if m["v"].as_bool() == Some(true) {
                    if !ours {
                        self.before = f;
                    }
                    if let Some(b) = self.bars.iter().find(|b| b.v.win.0 as isize == from && !self.seen) {
                        // Not while it is being photographed: somebody may be typing elsewhere.
                        b.v.take_keys();
                    }
                    // New programs show up at the latest when it is opened a minute later.
                    if self.all_at.is_none_or(|t| t.elapsed() > Duration::from_secs(60)) {
                        self.all_at = Some(Instant::now());
                        self.clerk.ask(Job::All);
                    }
                } else if ours && unsafe { IsWindow(Some(HWND(self.before as *mut _))).as_bool() } {
                    let _ = unsafe { SetForegroundWindow(HWND(self.before as *mut _)) };
                }
            }
            "away" => {
                if let Some(b) = self.bars.iter().find(|b| b.v.win.0 as isize == from) {
                    b.v.tell(&json!({ "away": true }));
                }
            }
            "pics" => {
                let keys: Vec<String> = m["keys"].as_array().into_iter().flatten().filter_map(|k| k.as_str()).map(String::from).collect();
                let pins = self.cfg.start.pins.iter().chain(&self.cfg.pins).cloned().collect();
                self.clerk.ask(Job::Icons(keys, pins));
            }
            "go" => {
                let pins: Vec<_> = self.cfg.start.pins.iter().chain(&self.cfg.pins).cloned().collect();
                if let Some(a) = start::address(&key, &pins, Some(&self.clerk)) {
                    if !a.starts_with("shell:") || a.starts_with("shell:AppsFolder") {
                        self.count(&key, m["name"].as_str().unwrap_or(""));
                    }
                    start::open(a);
                }
            }
            "files" => {
                // Windows' own search for files, in a window of the Explorer.
                let words: String = m["words"].as_str().unwrap_or("").chars().filter(|c| c.is_alphanumeric() || " .-_".contains(*c)).take(80).collect();
                start::open(format!("search-ms:query={}", words.replace(' ', "%20")));
            }
            // Files by name, while somebody types.
            "seek" => self.clerk.ask(Job::Files(m["words"].as_str().unwrap_or("").chars().take(120).collect())),
            "file" => {
                let what = m["what"].as_str().unwrap_or("open");
                if let Some(f) = self.clerk.file(m["at"].as_str().unwrap_or("")) {
                    start::file(f, what);
                }
            }
            // The menu of an app in the Start menu: what it offers, and what was picked.
            "offers" => {
                let pins = self.cfg.start.pins.iter().chain(&self.cfg.pins).cloned().collect();
                self.clerk.ask(Job::Offers(key, pins));
            }
            "act" => {
                let pins: Vec<_> = self.cfg.start.pins.iter().chain(&self.cfg.pins).cloned().collect();
                if let Some(e) = self.clerk.entry(&key, &pins) {
                    let what = m["what"].as_str().unwrap_or("");
                    if ["admin", "window"].contains(&what) {
                        self.count(&key, &e.name);
                    }
                    start::act(e, what);
                }
            }
            "remove" => {
                self.clerk.ask(Job::Remove(key));
                // The list is read anew the next time the menu opens.
                self.all_at = None;
            }
            "forget" => {
                self.used.forget(&key);
                self.used.save();
                self.tell_all(&json!({ "begin": self.begin() }));
            }
            "start_first" => {
                if let Some(k) = self.cfg.start.pins.iter().position(|p| p.key == key) {
                    let p = self.cfg.start.pins.remove(k);
                    self.cfg.start.pins.insert(0, p);
                    self.save = Some(Instant::now());
                    self.tell_all(&json!({ "begin": self.begin() }));
                }
            }
            "power" => start::power(m["what"].as_str().unwrap_or("")),
            "start_pin" => {
                let name = m["name"].as_str().unwrap_or("");
                if let Some(k) = self.cfg.start.pins.iter().position(|p| p.key == key) {
                    self.cfg.start.pins.remove(k);
                } else if let Some(open) = start::address(&key, &self.cfg.pins, Some(&self.clerk)) {
                    self.cfg.start.pins.push(bar::Pin { key: key.clone(), open, name: name.into() });
                }
                self.save = Some(Instant::now());
                self.tell_all(&json!({ "begin": self.begin() }));
            }
            "start_order" => {
                let keys: Vec<&str> = m["keys"].as_array().into_iter().flatten().filter_map(|k| k.as_str()).collect();
                self.cfg.start.pins.sort_by_key(|p| keys.iter().position(|x| *x == p.key).unwrap_or(usize::MAX));
                self.save = Some(Instant::now());
                self.tell_all(&json!({ "begin": self.begin() }));
            }
            // From the Start menu into the bar.
            "bar_pin" => {
                if !self.cfg.pins.iter().any(|p| p.key == key) {
                    if let Some(open) = start::address(&key, &self.cfg.start.pins, Some(&self.clerk)) {
                        self.cfg.pins.push(bar::Pin { key: key.clone(), open, name: m["name"].as_str().unwrap_or("").into() });
                        self.save = Some(Instant::now());
                        self.refresh();
                    }
                }
            }
            "search" => chord(&[VK_LWIN, VK_S]),
            // A glass panel opened, shows another part of itself, or closed.
            "panel" => {
                let (which, part) = (m["which"].as_str().unwrap_or(""), m["part"].as_str().unwrap_or("main"));
                self.quick.look((which == "quick").then_some(part));
                if which == "notes" || m["was"] == "notes" {
                    self.notes.look((which == "notes").then_some(part));
                }
                tray::look(which == "tray");
            }
            "quick" if m["do"] == "captions" => chord(&[VK_LWIN, VK_LCONTROL, VK_L]),
            "quick" => self.quick.order(m),
            "notes" => self.notes.order(m),
            "tray_report" => {
                let _ = std::fs::write(bar::dir().join("tray.json"), tray::report().to_string());
            }
            "tray_press" => tray::press(m["id"].as_u64().unwrap_or(0) as u32, m["what"].as_str().unwrap_or("")),
            "volume" => {
                let now = self.ears.now.lock().unwrap().clone();
                let v = (m["to"].as_f64().map_or(now.volume, |t| t as f32) + m["by"].as_f64().unwrap_or(0.0) as f32).clamp(0.0, 100.0);
                let mute = if m["mute"].as_bool() == Some(true) { !now.mute } else { now.mute && v <= now.volume };
                (self.ears.now.lock().unwrap().volume, self.ears.now.lock().unwrap().mute) = (v, mute);
                self.ears.set(v / 100.0, mute);
                let s = self.sense();
                self.bars.iter().for_each(|b| b.v.tell(&json!({ "sense": s })));
            }
            "look" => {
                if self.cfg.wear(m["id"].as_str().unwrap_or("")) {
                    self.changed();
                }
            }
            "stay" => self.stay(m["v"].as_bool().unwrap_or(!self.cfg.stay)),
            "set" => {
                let all = self.cfg.everywhere;
                if self.cfg.set(m["at"].as_str().unwrap_or(""), &m["v"]) {
                    self.changed();
                    if all != self.cfg.everywhere {
                        // The page that asked is still talking; the bars are made anew a moment later.
                        self.places = Some(Instant::now());
                    }
                }
            }
            "wrong" => eprintln!("the page: {}", m["what"]),
            "where" => self.bars.iter().for_each(|b| b.v.tell(&json!({ "test": "where" }))),
            "test" => self.bars.iter().filter(|b| b.v.place.main).for_each(|b| b.v.tell(&json!({ "test": m["what"] }))),
            "broken" => (self.anew, self.places) = (true, Some(Instant::now())),
            // IVY Toolbox changed the settings. What is pinned is only ever changed here.
            "reload" => {
                let all = self.cfg.everywhere;
                let (pins, mine) = (std::mem::take(&mut self.cfg.pins), std::mem::take(&mut self.cfg.start.pins));
                self.cfg = BarCfg { pins, ..BarCfg::load() };
                self.cfg.start.pins = mine;
                self.changed();
                self.save = None;
                if all != self.cfg.everywhere {
                    self.places = Some(Instant::now());
                }
            }
            // What was changed by hand while a sync preset has its look on: for that preset, which
            // IVY Toolbox keeps, for oneself, or only until the next one.
            "keep" => {
                match m["for"].as_str() {
                    Some("own") => self.cfg.settle(true),
                    Some("preset") => {
                        if let Some(w) = &mut self.cfg.worn {
                            (w.keep, w.changed) = (true, false);
                        }
                    }
                    _ => self.cfg.settle(false),
                }
                self.changed();
                if !self.seen {
                    self.save = None;
                    let _ = self.cfg.save();
                    bar::call_toolbox();
                }
            }
            "quit" => {
                // Closed by its own menu it stays closed; IVY Toolbox only sends it home.
                if from != 0 {
                    (self.cfg.on, self.save) = (false, Some(Instant::now()));
                }
                self.quit = true;
            }
            _ => {}
        }
    }

    fn launch(&mut self, key: &str) {
        let pin = self.cfg.pins.iter().find(|p| p.key == key).cloned().or_else(|| apps::pin_of(key, "", &self.wins));
        if let Some(p) = pin {
            self.count(key, &p.name);
            // Some programs take their time to start, and the bar must not wait for them.
            start::open(p.open);
        }
    }

    fn count(&mut self, key: &str, name: &str) {
        self.used.count(key, name);
        if !self.seen {
            self.used.save();
        }
        self.tell_all(&json!({ "begin": self.begin() }));
    }

    /// Where the pointer is: for clicks that go through, and for a hidden bar.
    fn look(&mut self) {
        let (x, y) = sys::pointer();
        let gone = Duration::from_millis((260.0 * self.slow().max(0.6)) as u64);
        let mut near = false;
        for b in &mut self.bars {
            b.on = b.v.look(x, y);
            let a = b.v.area;
            near |= x >= a.left && x < a.right && y >= a.top && y < a.bottom && b.v.is_up();
            if b.sinking.is_some_and(|t| t.elapsed() > gone) {
                b.sinking = None;
                b.v.sunk();
            }
        }
        // Quick eyes only while the pointer could reach the bar.
        if near != self.fast {
            self.fast = near;
            unsafe { SetTimer(Some(self.desk), LOOK, if near { 12 } else { 50 }, None) };
        }
        for i in 0..self.bars.len() {
            self.decide(i, x, y);
        }
    }

    /// Should it be up?
    fn decide(&mut self, i: usize, x: i32, y: i32) {
        let b = &self.bars[i];
        let (Some(hull), r, s) = (b.hull.filter(|_| b.ready), b.v.place.rect, b.v.place.scale) else { return };
        let here = x >= r.left && x < r.right && y >= r.top && y < r.bottom;
        let full = sys::full_screen_on(&r);
        let more = (26.0 * s) as i32;
        let by_hand = b.on || b.busy || b.called.is_some_and(|t| t.elapsed() < Duration::from_millis(900)) || here && if b.v.is_up() { y >= hull.top - more && x >= hull.left - more && x < hull.right + more } else { y >= r.bottom - (self.cfg.reach * s).max(2.0) as i32 };
        let want = !full && (by_hand || self.cfg.stay || match self.cfg.hide.as_str() {
            "never" => true,
            "always" => false,
            _ => !self.covered(&hull),
        });
        let (slow, linger) = (self.slow(), Duration::from_millis(self.cfg.linger as u64));
        let b = &mut self.bars[i];
        if want || full {
            b.left = Instant::now();
        }
        // It does not run away the moment the pointer leaves it.
        let up = want || !full && b.v.is_up() && b.left.elapsed() < linger;
        if up != b.v.is_up() {
            b.sinking = (!up).then(Instant::now);
            b.v.rise(up, slow);
        }
    }

    fn covered(&self, hull: &RECT) -> bool {
        self.wins.iter().any(|w| unsafe {
            let h = HWND(w.h as *mut _);
            let mut r = RECT::default();
            // Windows have a border of some pixels that cannot be seen.
            !IsIconic(h).as_bool() && IsWindowVisible(h).as_bool() && GetWindowRect(h, &mut r).is_ok() && r.left + 9 < hull.right && hull.left < r.right - 9 && r.top < hull.bottom && hull.top < r.bottom - 9
        })
    }

    /// Stays on the screen, or hides by itself again.
    fn stay(&mut self, on: bool) {
        self.cfg.stay = on;
        self.changed();
        // The monitor with the pointer says it in words, as the key may be pressed anywhere.
        self.bars.iter().for_each(|b| b.v.tell(&json!({ "stays": on })));
    }

    /// Asks Windows for the shortcut, when another one was chosen.
    fn take_key(&mut self) {
        let want = if self.quit || std::env::var_os("IVY_BAR_TEST").is_some() { "" } else { self.cfg.stay_key.as_str() };
        if want == self.stay_key {
            return;
        }
        unsafe {
            let _ = UnregisterHotKey(Some(self.desk), STAY as i32);
            let ok = want.is_empty() || sys::parse_key(want).is_some_and(|(mods, key)| RegisterHotKey(Some(self.desk), STAY as i32, HOT_KEY_MODIFIERS(mods) | MOD_NOREPEAT, key).is_ok());
            let _ = if ok { RemovePropW(self.desk, bar::NO_KEY).map(|_| ()) } else { SetPropW(self.desk, bar::NO_KEY, Some(HANDLE(1 as *mut _))) };
        }
        self.stay_key = want.to_string();
    }

    /// Stands in for the taskbars of Windows, or gives them back.
    fn stand_in(&mut self) {
        // Never for a test: there it would be the one in use that loses its curtain afterwards.
        let want = self.cfg.alone && !self.quit && std::env::var_os("IVY_BAR_TEST").is_none();
        if !want {
            if self.curtain.take().is_some() {
                let _ = unsafe { RemovePropW(self.desk, bar::HOLDS) };
                Curtain::lift();
            }
            return;
        }
        // Somebody has to be there who gives them back if this program cannot.
        if self.guard.as_mut().is_none_or(|g| !matches!(g.try_wait(), Ok(None))) {
            self.guard = std::env::current_exe().ok().and_then(|e| std::process::Command::new(e).args(["--guard", &std::process::id().to_string()]).spawn().ok());
            if self.guard.is_none() {
                return;
            }
        }
        let search = self.turns % 4 == 0;
        match &mut self.curtain {
            Some(c) => c.hold(search),
            // First it is only announced: Taskbar Fix has to let go of them before.
            None => {
                if unsafe { SetPropW(self.desk, bar::HOLDS, Some(HANDLE(1 as *mut _))) }.is_ok() {
                    std::thread::sleep(Duration::from_millis(380));
                    self.curtain = Some(Curtain::default());
                }
            }
        }
    }

    /// The Windows key was pressed alone: the Start menu where one is working, or away with it.
    fn call_start(&mut self) {
        let f = unsafe { GetForegroundWindow() };
        // An open one is closed, wherever the pointer is.
        let open = self.bars.iter().position(|b| b.v.win == f);
        let (x, y) = sys::pointer();
        let under = self.bars.iter().position(|b| { let r = b.v.place.rect; x >= r.left && x < r.right && y >= r.top && y < r.bottom });
        let Some(i) = open.or(under).or_else(|| self.bars.iter().position(|b| b.v.place.main)).filter(|i| self.bars[*i].ready) else { return };
        self.bars[i].called = Some(Instant::now());
        self.decide(i, x, y);
        self.bars[i].v.tell(&json!({ "call": true }));
    }

    /// Four times a second: what can wait.
    fn turn(&mut self) {
        self.turns = self.turns.wrapping_add(1);
        // Only while the taskbar of Windows is away, and never for a test: that would take the icons
        // from the bar in use.
        let tray = self.cfg.alone && !self.quit && std::env::var_os("IVY_BAR_TEST").is_none();
        if tray != self.tray {
            self.tray = tray;
            if tray { tray::start(teller(&self.heard, self.desk)) } else { tray::stop() }
        }
        self.stand_in();
        // Not in a game, and not in a test: there it would be taken from the bar in use.
        let f = unsafe { GetForegroundWindow() };
        let full = self.bars.iter().any(|b| sys::full_screen_on(&b.v.place.rect)) && !self.bars.iter().any(|b| b.v.win == f);
        self.take_key();
        self.key.set(self.key_ok && self.cfg.start.on && self.cfg.start.key && !full && !self.quit);
        let shown = self.cfg.shown().glass;
        for b in self.bars.iter_mut().filter(|b| b.ready) {
            let g = &shown;
            let light = if g.live && !self.cfg.shots { b.v.bright() } else { [seen_light(0.45, g); 3] };
            // Between the two it stays as it is, so the writing does not flicker.
            let ink = std::array::from_fn(|i| if light[i] > 0.56 { true } else if light[i] < 0.49 { false } else { b.ink[i] });
            if ink != b.ink {
                b.ink = ink;
                b.v.day(ink[1]);
                b.v.tell(&json!({ "ink": ink }));
            }
            b.v.backs_follow();
        }
        // A page that does not answer never will: it was made while another one was just ending.
        if self.bars.iter().any(|b| !b.ready && b.born.elapsed() > Duration::from_secs(4)) && self.places.is_none() {
            (self.anew, self.places) = (true, Some(Instant::now()));
        }
        if self.bars.iter().any(|b| b.v.broken()) && self.places.is_none() {
            self.places = Some(Instant::now());
        }
        if self.save.is_some_and(|t| t.elapsed() > Duration::from_millis(300)) {
            self.save = None;
            if !self.seen {
                let _ = self.cfg.save();
                if self.cfg.worn.as_ref().is_some_and(|w| w.changed) {
                    bar::call_toolbox();
                }
            }
        }
        if MOVED.take() {
            self.places = Some(Instant::now());
        }
        // Monitors come and go in several steps: wait until it is quiet.
        if self.places.is_some_and(|t| t.elapsed() > Duration::from_millis(700)) {
            self.places = None;
            let now: Vec<Place> = view::places().into_iter().filter(|p| p.main || self.cfg.everywhere).collect();
            if self.anew || now.len() != self.bars.len() || self.bars.iter().any(|b| !now.contains(&b.v.place) || b.v.broken()) {
                self.open_bars();
            }
        }
    }
}

/// For the threads behind the panels: what they say is kept, and the window is woken for it.
fn teller(heard: &Arc<Mutex<Vec<Value>>>, desk: HWND) -> Tell {
    let (h, d) = (heard.clone(), desk.0 as isize);
    Arc::new(move |v| {
        h.lock().unwrap().push(v);
        let _ = unsafe { PostMessageW(Some(HWND(d as *mut _)), LOOKED_UP, WPARAM(0), LPARAM(0)) };
    })
}

unsafe extern "system" fn desk(h: HWND, m: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match m {
        WM_COPYDATA => match bar::told(lp) {
            Some(v) => {
                view::say(0, v);
                let _ = PostMessageW(Some(h), WM_NULL, WPARAM(0), LPARAM(0));
                return LRESULT(1);
            }
            None => return LRESULT(0),
        },
        WM_DISPLAYCHANGE | WM_DPICHANGED => MOVED.set(true),
        m if m == MADE.get() && m != 0 => {
            let _ = PostMessageW(Some(h), WM_TIMER, WPARAM(TURN), LPARAM(0));
        }
        WM_ENDSESSION if wp.0 != 0 => PostQuitMessage(0),
        // HSHELL_FLASH: a program wants to be looked at.
        m if m == HOOK.get() && m != 0 && wp.0 == 0x8006 => {
            FLASH.with_borrow_mut(|f| f.push(lp.0));
            let _ = PostMessageW(Some(h), WINDOWS_CHANGED, WPARAM(0), LPARAM(0));
        }
        _ => return DefWindowProcW(h, m, wp, lp),
    }
    LRESULT(0)
}

/// Something about a window changed. Many of these come at once, so one message stands for all.
unsafe extern "system" fn event(_: HWINEVENTHOOK, _: u32, h: HWND, object: i32, child: i32, _: u32, _: u32) {
    if object == 0 && child == 0 && !h.is_invalid() && !DIRTY.replace(true) {
        let _ = PostMessageW(Some(HWND(DESK.get() as *mut _)), WINDOWS_CHANGED, WPARAM(0), LPARAM(0));
    }
}

fn main() -> windows::core::Result<()> {
    sys::real_pixels();
    let args: Vec<String> = std::env::args().collect();
    let after = |k: &str| args.iter().position(|a| a == k).and_then(|i| args.get(i + 1)).cloned();
    if let Some(pid) = after("--guard").and_then(|p| p.parse().ok()) {
        bar::guard(pid);
        return Ok(());
    }
    if args.iter().any(|a| a == "--quit") {
        bar::stop();
        return Ok(());
    }
    if let Some(o) = after("--say").and_then(|s| serde_json::from_str(&s).ok()) {
        bar::tell(&o);
        return Ok(());
    }
    unsafe {
        let _one = CreateMutexW(None, false, if std::env::var_os("IVY_BAR_TEST").is_some() { w!("Local\\IvyBarTesting") } else { w!("Local\\IvyBarRunning") });
        if GetLastError() == ERROR_ALREADY_EXISTS {
            return Ok(());
        }
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let seen = args.iter().any(|a| a == "--seen");
        let end = after("--for").and_then(|s| s.parse().ok()).map(|s| Instant::now() + Duration::from_secs(s));
        let mut cfg = BarCfg::load();
        if !cfg.asked {
            // The first time it starts with what is pinned in the Windows taskbar.
            (cfg.pins, cfg.asked) = (apps::windows_pins(), true);
            if !seen {
                let _ = cfg.save();
            }
        }
        if seen || args.iter().any(|a| a == "--stay") {
            cfg.hide = "never".into();
        }
        if !cfg.start.ready {
            // The Start menu begins with what is pinned in the bar.
            (cfg.start.pins, cfg.start.ready) = (cfg.pins.clone(), true);
            if !seen {
                let _ = cfg.save();
            }
        }
        if let Some(l) = after("--look") {
            cfg.wear(&l);
        }
        let inst: HINSTANCE = GetModuleHandleW(None)?.into();
        RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(desk), hInstance: inst, lpszClassName: bar::desk_name(), ..Default::default() });
        let h = CreateWindowExW(WS_EX_TOOLWINDOW, bar::desk_name(), PCWSTR::null(), WS_POPUP, 0, 0, 0, 0, None, None, Some(inst), None)?;
        DESK.set(h.0 as isize);
        HOOK.set(RegisterWindowMessageW(w!("SHELLHOOK")));
        MADE.set(RegisterWindowMessageW(w!("TaskbarCreated")));
        let _ = RegisterShellHookWindow(h);
        for (a, z) in [(EVENT_SYSTEM_FOREGROUND, EVENT_SYSTEM_FOREGROUND), (EVENT_SYSTEM_MINIMIZESTART, EVENT_SYSTEM_MINIMIZEEND), (EVENT_OBJECT_CREATE, EVENT_OBJECT_HIDE), (EVENT_OBJECT_NAMECHANGE, EVENT_OBJECT_NAMECHANGE), (EVENT_OBJECT_CLOAKED, EVENT_OBJECT_UNCLOAKED)] {
            SetWinEventHook(a, z, None, Some(event), 0, 0, WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS);
        }
        let stage = Stage::new()?;
        let heard: Arc<Mutex<Vec<Value>>> = Default::default();
        let tell = teller(&heard, h);
        let mut app = App { desk: h, quick: Panel::quick(tell.clone()), notes: Panel::notes(tell), heard, dot: Value::Null, focus: Value::Null, tray: false, cfg, stage, bars: vec![], known: Known::default(), wins: vec![], front: 0, last: HashMap::new(), ears: Ears::start(h.0 as isize), clerk: Clerk::start(h.0 as isize, LOOKED_UP), all: Value::Null, all_at: Some(Instant::now()), used: Used::load(), before: 0, seen, save: None, fast: false, places: None, curtain: None, guard: None, key: WinKey::start(), key_ok: false, stay_key: String::new(), turns: 0, anew: false, quit: false };
        // So the Start menu is filled when it is opened for the first time.
        app.clerk.ask(Job::All);
        app.open_bars();
        app.key_ok = std::env::var_os("IVY_BAR_TEST").is_none() && RegisterHotKey(Some(h), 1, MOD_WIN | MOD_NOREPEAT, GHOST as u32).is_ok();
        SetTimer(Some(h), LOOK, 50, None);
        SetTimer(Some(h), TURN, 250, None);
        let mut fresh = Instant::now();
        let mut m = MSG::default();
        while GetMessageW(&mut m, None, 0, 0).as_bool() {
            let _ = TranslateMessage(&m);
            DispatchMessageW(&m);
            for (from, v) in view::said() {
                app.order(from, v);
            }
            if m.hwnd == h {
                match (m.message, m.wParam.0) {
                    (WM_TIMER, LOOK) => app.look(),
                    // What was looked up is fetched here as well: a message that comes while the
                    // bars are being made is gone.
                    (WM_TIMER, TURN) => {
                        app.turn();
                        app.looked_up();
                        if app.known.soon {
                            DIRTY.set(true);
                        }
                    }
                    (WM_HOTKEY, 1) => app.call_start(),
                    (WM_HOTKEY, STAY) => app.stay(!app.cfg.stay),
                    (LOOKED_UP, _) => app.looked_up(),
                    (SENSED, _) => {
                        let s = app.sense();
                        app.bars.iter().for_each(|b| b.v.tell(&json!({ "sense": s })));
                    }
                    _ => {}
                }
            }
            // At most twenty times a second, however much goes on.
            if (DIRTY.get() || !FLASH.with_borrow(|f| f.is_empty())) && fresh.elapsed() > Duration::from_millis(50) {
                fresh = Instant::now();
                app.refresh();
            }
            if app.quit || end.is_some_and(|e| Instant::now() > e) {
                break;
            }
        }
        if !app.seen && app.save.is_some() {
            let _ = app.cfg.save();
        }
        app.quit = true;
        tray::stop();
        app.stand_in();
        for b in app.bars.drain(..) {
            let (all, fresh) = b.v.drawn();
            eprintln!("{}: the glass was drawn {all} times, {fresh} of them for what is behind it; the page moved it {} times", b.v.place.name, b.moved);
            b.v.close();
        }
        let _ = DestroyWindow(h);
    }
    Ok(())
}
