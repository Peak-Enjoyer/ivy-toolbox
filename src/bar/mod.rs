//! The floating taskbar: glass that hangs above the bottom of the monitor and shows, bent and
//! softened, what is behind it. It is a program of its own (`src/bin/ivy_bar.rs`), so nothing
//! of IVY Toolbox goes down with it, and the reverse.
//!
//! `glass.rs` draws the glass, `view.rs` lays the page (`ui/bar`) over it in the same window,
//! `apps.rs` knows the programs. Here are the settings, the ready-made looks and the way
//! IVY Toolbox talks to it.
//!
//! The settings hold which programs are pinned, so they have a file of their own that Git
//! ignores: never put them into `config.json`, that file is public.
pub mod apps;
pub mod find;
pub mod glass;
pub mod key;
pub mod notes;
pub mod quick;
pub mod sound;
pub mod start;
pub mod tray;
pub mod view;
pub mod wifi;

use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::*;
use windows::Win32::System::DataExchange::COPYDATASTRUCT;
use windows::Win32::UI::WindowsAndMessaging::*;

/// What the glass is made of.
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Glass {
    /// Real glass that bends what is behind it. Off: the acrylic of Windows.
    pub live: bool,
    /// all 0 to 100 unless it says something else
    pub blur: f32,
    /// colors of the left and the right end
    pub tint: String,
    pub tint2: String,
    /// how much of the color covers what is behind: 0 is clear, 100 lets nothing through
    pub solid: f32,
    /// strength of the colors behind it, 100 is as they are, up to 200
    pub vivid: f32,
    /// darker or lighter, -50 to 50
    pub light: f32,
    /// how far the edge bends the picture
    pub bend: f32,
    /// how wide that edge is, in pixels
    pub edge: f32,
    /// rainbow in the bent edge
    pub prism: f32,
    /// light on the rim
    pub rim: f32,
    /// a shining line around it, and its color
    pub neon: f32,
    pub neon_color: String,
    pub shade: f32,
    pub grain: f32,
    /// the two colors drift along the bar
    pub flow: f32,
}

impl Default for Glass {
    fn default() -> Self {
        Glass { live: true, blur: 14.0, tint: "#ffffff".into(), tint2: "#ffffff".into(), solid: 12.0, vivid: 125.0, light: 0.0, bend: 60.0, edge: 18.0, prism: 30.0, rim: 70.0, neon: 0.0, neon_color: "#ffffff".into(), shade: 45.0, grain: 0.0, flow: 0.0 }
    }
}

/// How the bar is built.
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Shape {
    /// height in pixels, before scaling
    pub tall: f32,
    /// 0 is square, 100 a pill
    pub round: f32,
    /// as long as the monitor instead of as long as needed
    pub wide: bool,
    /// three drops instead of one piece
    pub split: bool,
    /// how much bigger the icons get under the pointer
    pub grow: f32,
    /// only the icons: no search, no volume, no date
    pub slim: bool,
    /// size of the icons, room between them and at the ends of the bar, in pixels
    pub icon: f32,
    pub space: f32,
    pub ends: f32,
    /// size of the mark under open programs, 0 is none
    pub dots: f32,
    /// size of the clock in percent
    pub clock: f32,
}

impl Default for Shape {
    fn default() -> Self {
        Shape { tall: 58.0, round: 100.0, wide: false, split: false, grow: 45.0, slim: false, icon: 38.0, space: 12.0, ends: 8.0, dots: 3.0, clock: 100.0 }
    }
}

/// What a look changes of the bar: never the size of the icons, their places or when it hides.
#[derive(Clone, PartialEq, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct BarLook {
    pub glass: Glass,
    pub round: f32,
    pub split: bool,
}

impl BarLook {
    pub fn tidy(self) -> BarLook {
        let c = BarCfg { glass: self.glass, shape: Shape { round: self.round, split: self.split, ..Default::default() }, ..Default::default() }.tidy();
        BarLook { glass: c.glass, round: c.shape.round, split: c.shape.split }
    }
}

/// The same for the Start menu.
#[derive(Clone, PartialEq, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct StartLook {
    pub style: String,
    pub fill: f32,
}

impl StartLook {
    pub fn tidy(self) -> StartLook {
        let mut c = start::StartCfg { style: self.style, fill: self.fill, ..Default::default() };
        c.tidy();
        StartLook { style: c.style, fill: c.fill }
    }
}

/// A look that lies over the own one for a while, because a sync preset brought it.
#[derive(Clone, PartialEq, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Worn {
    /// of the preset, "fire" or "mine:3"
    pub id: String,
    pub name: String,
    pub bar: Option<BarLook>,
    pub start: Option<StartLook>,
    /// the ready-made glass look that was put on over it by hand
    pub look: String,
    /// changed by hand: it is not decided yet what for
    pub changed: bool,
    /// A personal place is on. It takes every change by itself, so nobody is asked.
    pub takes: bool,
    /// the answer, given in the bar: it is for the preset. IVY Toolbox takes it from there.
    pub keep: bool,
}

/// A ready-made look.
#[derive(Clone, Serialize)]
pub struct Preset {
    pub id: &'static str,
    pub name: &'static str,
    pub about: &'static str,
    pub glass: Glass,
    pub shape: Shape,
}

/// All of them float and let something through; how much can be changed afterwards.
pub fn presets() -> Vec<Preset> {
    let g = Glass::default;
    let s = Shape::default;
    let both = |c: &str| (c.to_string(), c.to_string());
    let p = |id, name, about, glass, shape| Preset { id, name, about, glass, shape };
    vec![
        p("liquid", "Liquid Glass", "Clear glass that bends what is behind it", g(), s()),
        p("crystal", "Crystal", "Nearly invisible, with a rainbow in its edge", Glass { blur: 5.0, solid: 8.0, bend: 90.0, edge: 24.0, prism: 85.0, rim: 95.0, vivid: 115.0, ..g() }, Shape { tall: 62.0, icon: 41.0, ..s() }),
        p("frost", "Frosted", "Milky and soft, like a cold window", Glass { blur: 62.0, solid: 30.0, tint: "#f4f8ff".into(), tint2: "#e4ecfb".into(), bend: 30.0, edge: 14.0, prism: 8.0, rim: 60.0, grain: 22.0, ..g() }, s()),
        p("smoke", "Smoked Glass", "Dark glass, good above bright pictures", Glass { blur: 34.0, solid: 52.0, tint: "#101218".into(), tint2: "#191c26".into(), bend: 45.0, prism: 16.0, rim: 50.0, vivid: 140.0, shade: 60.0, ..g() }, s()),
        p("acrylic", "Acrylic", "The blur of Windows itself, lightest on the PC", { let (tint, tint2) = both("#20222c"); Glass { live: false, blur: 60.0, solid: 46.0, tint, tint2, bend: 0.0, prism: 0.0, rim: 38.0, grain: 18.0, ..g() } }, Shape { round: 42.0, grow: 0.0, ..s() }),
        p("drops", "Three Drops", "Three pieces that flow into each other", Glass { blur: 18.0, solid: 16.0, bend: 75.0, edge: 20.0, prism: 40.0, rim: 85.0, ..g() }, Shape { split: true, ..s() }),
        p("magic", "Magic", "Night violet and sky blue, like a cape with stars", Glass { blur: 30.0, solid: 44.0, tint: "#4a3596".into(), tint2: "#2f7fb8".into(), bend: 60.0, prism: 35.0, rim: 75.0, vivid: 140.0, flow: 30.0, ..g() }, s()),
        p("ivy", "Ivy", "Green glass, as if leaves grew behind it", Glass { blur: 26.0, solid: 38.0, tint: "#0f5b3c".into(), tint2: "#3d8f4f".into(), bend: 55.0, prism: 18.0, rim: 65.0, vivid: 130.0, ..g() }, s()),
        p("blossom", "Blossom", "Warm pink and peach", Glass { blur: 30.0, solid: 36.0, tint: "#ff9ec4".into(), tint2: "#ffd0a6".into(), bend: 55.0, prism: 25.0, rim: 80.0, light: 4.0, ..g() }, s()),
        p("aurora", "Aurora", "Green and violet light that drifts slowly", Glass { blur: 46.0, solid: 50.0, tint: "#15b58a".into(), tint2: "#7a3ff2".into(), bend: 50.0, prism: 30.0, rim: 60.0, vivid: 150.0, flow: 100.0, ..g() }, s()),
        p("claude", "Claude", "Warm terracotta with a cream edge", Glass { blur: 32.0, solid: 50.0, tint: "#c8603c".into(), tint2: "#e59a76".into(), bend: 58.0, prism: 14.0, rim: 85.0, vivid: 130.0, neon: 20.0, neon_color: "#f7e7d4".into(), ..g() }, s()),
        p("opal", "Opal", "Milky pearl whose colors drift", Glass { blur: 42.0, solid: 36.0, tint: "#ffc9e6".into(), tint2: "#b5ecff".into(), bend: 85.0, edge: 24.0, prism: 100.0, rim: 100.0, vivid: 110.0, light: 3.0, flow: 100.0, ..g() }, s()),
        p("gold", "Black & Gold", "Black glass with a thin golden line", Glass { blur: 30.0, solid: 66.0, tint: "#0a0907".into(), tint2: "#1f170a".into(), bend: 40.0, prism: 8.0, rim: 45.0, neon: 48.0, neon_color: "#f0bd4a".into(), shade: 65.0, ..g() }, Shape { round: 70.0, ..s() }),
        p("honey", "Honey", "Thick and golden, light falls through it", Glass { blur: 26.0, solid: 44.0, tint: "#e8920c".into(), tint2: "#ffcf5c".into(), bend: 90.0, edge: 28.0, prism: 20.0, rim: 95.0, vivid: 155.0, ..g() }, s()),
        p("mint", "Mint Soda", "Fresh, clear and a little fizzy", Glass { blur: 12.0, solid: 30.0, tint: "#4fd8b0".into(), tint2: "#b8f5df".into(), bend: 90.0, edge: 24.0, prism: 45.0, rim: 95.0, vivid: 130.0, ..g() }, s()),
        p("berry", "Berry Night", "Raspberry that runs into deep blue", Glass { blur: 34.0, solid: 54.0, tint: "#8c1450".into(), tint2: "#2b1d78".into(), bend: 55.0, prism: 25.0, rim: 70.0, vivid: 150.0, flow: 35.0, shade: 55.0, ..g() }, s()),
        p("neon", "Neon Edge", "Black glass with a shining line around it", Glass { blur: 30.0, solid: 64.0, tint: "#07070d".into(), tint2: "#0c0a18".into(), bend: 35.0, prism: 10.0, rim: 20.0, neon: 80.0, neon_color: "#4fd8ff".into(), ..g() }, Shape { round: 60.0, ..s() }),
        p("pebble", "Pebble", "Small and thick, only the icons", Glass { blur: 12.0, solid: 14.0, bend: 100.0, edge: 28.0, prism: 45.0, rim: 100.0, shade: 60.0, ..g() }, Shape { tall: 52.0, icon: 34.0, grow: 70.0, slim: true, ..s() }),
        p("shelf", "Glass Shelf", "From one side of the monitor to the other", Glass { blur: 24.0, solid: 20.0, bend: 50.0, edge: 14.0, rim: 65.0, ..g() }, Shape { tall: 52.0, icon: 34.0, round: 50.0, wide: true, grow: 20.0, ..s() }),
    ]
}

/// A program that is always in the bar.
#[derive(Clone, PartialEq, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Pin {
    /// what Windows calls the program, or the path of its file
    pub key: String,
    /// what is opened: a link, a file or an app
    pub open: String,
    pub name: String,
}

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct BarCfg {
    /// starts together with IVY Toolbox
    pub on: bool,
    pub preset: String,
    pub glass: Glass,
    pub shape: Shape,
    /// a bar on every monitor, not only on the main one
    pub everywhere: bool,
    /// "never", "overlap" or "always"
    pub hide: String,
    /// Stays on the screen whatever `hide` says, until it is switched off again.
    pub stay: bool,
    /// the shortcut that switches `stay`; empty: none
    pub stay_key: String,
    /// So close to the bottom of the monitor the pointer brings a hidden bar up, in pixels.
    pub reach: f32,
    /// So high above the bottom it floats, in pixels.
    pub gap: f32,
    /// how quickly it comes and goes, 0 to 100
    pub pace: f32,
    /// so long it stays after the pointer left it, in milliseconds
    pub linger: f32,
    pub start: start::StartCfg,
    /// What a sync preset puts over `glass`, the shape and the Start menu. See `outfit.rs`.
    pub worn: Option<Worn>,
    /// The taskbars of Windows stay out of sight as long as this one is there.
    pub alone: bool,
    /// Can be seen in screenshots. Real glass has to look past itself, so it cannot then.
    pub shots: bool,
    pub pins: Vec<Pin>,
    /// the pins of the Windows taskbar were taken over once
    pub asked: bool,
}

impl Default for BarCfg {
    fn default() -> Self {
        BarCfg { on: false, preset: "liquid".into(), glass: Glass::default(), shape: Shape::default(), everywhere: true, hide: "always".into(), stay: false, stay_key: "Ctrl+Alt+B".into(), reach: 44.0, gap: 64.0, pace: 50.0, linger: 400.0, start: Default::default(), worn: None, alone: true, shots: false, pins: vec![], asked: false }
    }
}

impl BarCfg {
    pub fn tidy(mut self) -> BarCfg {
        let d = Glass::default();
        let g = &mut self.glass;
        for (v, lo, hi, usual) in [(&mut g.blur, 0.0, 100.0, d.blur), (&mut g.solid, 0.0, 100.0, d.solid), (&mut g.vivid, 0.0, 200.0, d.vivid), (&mut g.light, -50.0, 50.0, d.light), (&mut g.bend, 0.0, 100.0, d.bend), (&mut g.edge, 4.0, 40.0, d.edge), (&mut g.prism, 0.0, 100.0, d.prism), (&mut g.rim, 0.0, 100.0, d.rim), (&mut g.neon, 0.0, 100.0, d.neon), (&mut g.shade, 0.0, 100.0, d.shade), (&mut g.grain, 0.0, 100.0, d.grain), (&mut g.flow, 0.0, 100.0, d.flow), (&mut self.shape.tall, 40.0, 88.0, 58.0), (&mut self.shape.round, 0.0, 100.0, 100.0), (&mut self.shape.grow, 0.0, 100.0, 45.0), (&mut self.shape.icon, 16.0, 80.0, 38.0), (&mut self.shape.space, 0.0, 40.0, 12.0), (&mut self.shape.ends, 0.0, 40.0, 8.0), (&mut self.shape.dots, 0.0, 8.0, 3.0), (&mut self.shape.clock, 60.0, 160.0, 100.0), (&mut self.reach, 2.0, 200.0, 44.0), (&mut self.gap, 0.0, 160.0, 64.0), (&mut self.pace, 0.0, 100.0, 50.0), (&mut self.linger, 0.0, 3000.0, 400.0)] {
            *v = if v.is_finite() { v.clamp(lo, hi) } else { usual };
        }
        for c in [&mut g.tint, &mut g.tint2, &mut g.neon_color] {
            if crate::config::rgb(c).is_none() {
                *c = "#ffffff".into();
            }
        }
        if !self.stay_key.is_empty() && crate::sys::parse_key(&self.stay_key).is_none() {
            self.stay_key = BarCfg::default().stay_key;
        }
        if !["never", "overlap", "always"].contains(&self.hide.as_str()) {
            self.hide = "always".into();
        }
        self.start.tidy();
        if let Some(w) = self.worn.take() {
            self.worn = Some(Worn { bar: w.bar.map(BarLook::tidy), start: w.start.map(StartLook::tidy), ..w });
        }
        self.pins.retain(|p| !p.key.is_empty());
        self.pins.truncate(60);
        self
    }

    /// As it is to be seen: what is worn lies over one's own.
    pub fn shown(&self) -> BarCfg {
        let mut c = self.clone();
        let Some(w) = c.worn.take() else { return c };
        if let Some(b) = w.bar {
            // A copy of a ready-made look is still that look, so its card stays marked.
            let named = |id: &str, p: &Preset| (id.is_empty() || p.id == id) && p.glass == b.glass && p.shape.round == b.round && p.shape.split == b.split;
            let look = if w.look.is_empty() { presets().iter().find(|p| named(&c.preset, p)).or(presets().iter().find(|p| named("", p))).map(|p| p.id.to_string()).unwrap_or_default() } else { w.look };
            (c.glass, c.shape.round, c.shape.split, c.preset) = (b.glass, b.round, b.split, look);
        }
        if let Some(s) = w.start {
            (c.start.style, c.start.fill) = (s.style, s.fill);
        }
        c
    }

    /// It was decided what the changes are for. `mine`: they are the own look from now on.
    pub fn settle(&mut self, mine: bool) {
        if mine {
            let (c, worn) = (self.shown(), self.worn.take());
            *self = BarCfg { worn, ..c };
        }
        if let Some(w) = &mut self.worn {
            (w.changed, w.keep) = (false, false);
        }
    }

    /// Puts a ready-made look on. False if there is no such look.
    pub fn wear(&mut self, id: &str) -> bool {
        let Some(p) = presets().into_iter().find(|p| p.id == id) else { return false };
        if let Some(w) = self.worn.as_mut().filter(|w| w.bar.is_some()) {
            (w.bar, w.look, w.changed) = (Some(BarLook { glass: p.glass, round: p.shape.round, split: p.shape.split }), id.into(), true);
            return true;
        }
        (self.preset, self.glass, self.shape) = (id.into(), p.glass, p.shape);
        true
    }

    /// Changes one setting by its place, such as "/glass/blur". Only what is there already can
    /// be changed, and only to something of the same kind.
    pub fn set(&mut self, at: &str, v: &serde_json::Value) -> bool {
        let allowed = at.starts_with("/glass/") || at.starts_with("/shape/") || at.starts_with("/start/") && at != "/start/pins" || ["/everywhere", "/stay", "/stay_key", "/hide", "/alone", "/shots", "/on", "/reach", "/gap", "/pace", "/linger"].contains(&at);
        // What a preset brought is changed there, not in one's own look.
        let of_bar = at.starts_with("/glass/") || ["/shape/round", "/shape/split"].contains(&at);
        let of_start = ["/start/style", "/start/fill"].contains(&at);
        if self.worn.as_ref().is_some_and(|w| of_bar && w.bar.is_some() || of_start && w.start.is_some()) {
            let mut c = self.shown();
            if !c.set(at, v) {
                return false;
            }
            let w = self.worn.as_mut().unwrap();
            if of_bar {
                w.bar = Some(BarLook { glass: c.glass, round: c.shape.round, split: c.shape.split });
            } else {
                w.start = Some(StartLook { style: c.start.style, fill: c.start.fill });
            }
            w.changed = true;
            return true;
        }
        let Ok(mut all) = serde_json::to_value(&*self) else { return false };
        let Some(old) = all.pointer_mut(at).filter(|_| allowed) else { return false };
        if std::mem::discriminant(old) != std::mem::discriminant(v) {
            return false;
        }
        *old = v.clone();
        let Ok(new) = serde_json::from_value::<BarCfg>(all) else { return false };
        *self = new.tidy();
        true
    }

    pub fn load() -> BarCfg {
        let Ok(s) = std::fs::read_to_string(file()) else { return BarCfg::default() };
        match serde_json::from_str::<BarCfg>(&s) {
            Ok(c) => c.tidy(),
            // A broken file is kept, the pins in it may be worth saving.
            Err(_) => {
                let _ = std::fs::rename(file(), dir().join("bar.broken.json"));
                BarCfg::default()
            }
        }
    }

    pub fn save(&self) -> std::io::Result<()> {
        std::fs::create_dir_all(dir())?;
        let new = dir().join("bar.new");
        std::fs::write(&new, serde_json::to_string_pretty(self)?)?;
        std::fs::rename(new, file())
    }
}

pub fn dir() -> PathBuf {
    crate::config::dir().join("bar")
}
fn file() -> PathBuf {
    dir().join("bar.json")
}

// ---- the way in, for IVY Toolbox and for a second start of the program

/// Its hidden window that takes orders. A bar started for tests has another name (`IVY_BAR_TEST`),
/// so it never gives orders to the one that is in use, and both can run.
pub fn desk_name() -> PCWSTR {
    if std::env::var_os("IVY_BAR_TEST").is_some() { w!("IvyBarDeskTest") } else { w!("IvyBarDesk") }
}
pub const EXE: &str = "IVY Bar.exe";
const MARK: usize = 0x4956_5942;

pub fn desk() -> Option<HWND> {
    unsafe { FindWindowW(desk_name(), None).ok().filter(|h| !h.is_invalid()) }
}

/// On that window while the taskbars of Windows are kept out of sight.
pub const HOLDS: PCWSTR = w!("IvyHolds");

/// Does the floating taskbar stand in for the ones of Windows right now?
pub fn stands_in() -> bool {
    desk().is_some_and(|h| unsafe { !GetPropW(h, HOLDS).is_invalid() })
}

/// On that window while the shortcut for staying belongs to somebody else.
pub const NO_KEY: PCWSTR = w!("IvyNoKey");

/// The watchdog: a second copy of the program without a window. It waits for the bar `pid` to end, in
/// whatever way, and gives the taskbars of Windows back. Also when the bar does not answer any more.
pub fn guard(pid: u32) {
    use windows::Win32::System::Threading::{OpenProcess, WaitForSingleObject, PROCESS_SYNCHRONIZE};
    let Ok(p) = (unsafe { OpenProcess(PROCESS_SYNCHRONIZE, false, pid) }) else { return crate::taskbar::Curtain::lift() };
    let mut deaf = 0;
    loop {
        if unsafe { WaitForSingleObject(p, 1000) } != WAIT_TIMEOUT {
            break;
        }
        let answers = desk().is_none_or(|h| unsafe { SendMessageTimeoutW(h, WM_NULL, WPARAM(0), LPARAM(0), SMTO_ABORTIFHUNG, 1500, None).0 != 0 });
        deaf = if answers { 0 } else { deaf + 1 };
        // Frozen for good. If it comes round after all, it takes them again.
        if deaf >= 3 {
            crate::taskbar::Curtain::lift();
        }
    }
    unsafe {
        let _ = CloseHandle(p);
    }
    // Another one may have taken its place already, as after an update.
    if !stands_in() {
        crate::taskbar::Curtain::lift();
    }
}

/// Hands an order to the running bar. False if none runs or it does not answer.
pub fn tell(order: &serde_json::Value) -> bool {
    let Some(h) = desk() else { return false };
    let s = order.to_string();
    let d = COPYDATASTRUCT { dwData: MARK, cbData: s.len() as u32, lpData: s.as_ptr() as *mut _ };
    unsafe { SendMessageTimeoutW(h, WM_COPYDATA, WPARAM(0), LPARAM(&d as *const _ as isize), SMTO_ABORTIFHUNG, 800, None).0 != 0 }
}

/// What came in through `tell`.
///
/// # Safety
/// `lp` has to be that of a WM_COPYDATA message.
pub unsafe fn told(lp: LPARAM) -> Option<serde_json::Value> {
    let d = (lp.0 as *const COPYDATASTRUCT).as_ref().filter(|d| d.dwData == MARK && d.cbData < 1 << 20 && !d.lpData.is_null())?;
    serde_json::from_slice(std::slice::from_raw_parts(d.lpData as *const u8, d.cbData as usize)).ok()
}

/// Starts the bar next to this program, unless it runs already.
pub fn start() -> std::io::Result<()> {
    if desk().is_some() {
        return Ok(());
    }
    let exe = std::env::current_exe()?.with_file_name(EXE);
    std::process::Command::new(exe).spawn().map(|_| ())
}

pub fn stop() {
    tell(&serde_json::json!({ "cmd": "quit" }));
}

/// Changes the settings from outside, whether the bar runs or not.
pub fn change(f: impl FnOnce(&mut BarCfg)) {
    let mut c = BarCfg::load();
    f(&mut c);
    if c.save().is_ok() {
        tell(&serde_json::json!({ "cmd": "reload" }));
    }
}

/// A sync preset brings a look for the bar, or takes it away again. Nothing is written for somebody
/// who never used the bar.
pub fn dress(worn: Option<Worn>) {
    // What was just changed in the bar and taken over is there already.
    let plain = |w: &Worn| Worn { look: String::new(), changed: false, keep: false, ..w.clone() };
    if file().exists() && BarCfg::load().worn.as_ref().map(plain) != worn.as_ref().map(plain) {
        change(|c| c.worn = worn);
    }
}

/// Tells IVY Toolbox that something about the look was changed or decided in the bar.
pub fn call_toolbox() {
    crate::sys::bar_calls();
}

/// The switch in IVY Toolbox.
pub fn turn(on: bool) -> std::io::Result<()> {
    change(|c| c.on = on);
    if on {
        return start();
    }
    stop();
    Ok(())
}

/// What the page of IVY Toolbox has to know.
pub fn about() -> serde_json::Value {
    let there = std::env::current_exe().is_ok_and(|e| e.with_file_name(EXE).exists());
    let c = BarCfg::load();
    serde_json::json!({ "there": there, "runs": desk().is_some(), "key_ok": desk().is_none_or(|h| unsafe { GetPropW(h, NO_KEY).is_invalid() }), "cfg": c.shown(), "worn": c.worn.map(|w| serde_json::json!({ "name": w.name, "changed": w.changed })), "presets": presets() })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn every_look_is_whole() {
        let all = presets();
        let mut ids: Vec<_> = all.iter().map(|p| p.id).collect();
        ids.sort();
        ids.dedup();
        assert!(ids.len() == all.len() && all.len() >= 10);
        for p in all {
            let mut c = BarCfg::default();
            assert!(c.wear(p.id));
            // Nothing in it is out of range, or tidying would change it.
            assert_eq!(c.clone().tidy(), c, "{}", p.id);
            assert!(p.glass.solid < 70.0, "{} lets nothing through", p.id);
        }
        assert!(!BarCfg::default().wear("nothing"));
    }

    #[test]
    fn settings_change_one_at_a_time() {
        let mut c = BarCfg::default();
        assert!(c.set("/glass/blur", &json!(40.0)) && c.glass.blur == 40.0);
        assert!(c.set("/glass/blur", &json!(900)) && c.glass.blur == 100.0);
        assert!(c.set("/glass/tint", &json!("#102030")) && c.glass.tint == "#102030");
        assert!(c.set("/glass/tint", &json!("red")) && c.glass.tint == "#ffffff");
        assert!(c.set("/hide", &json!("sideways")) && c.hide == "always");
        assert!(c.set("/stay", &json!(true)) && c.stay && c.hide == "always", "how it hides is kept for later");
        assert!(c.set("/stay_key", &json!("Ctrl+Shift+F8")) && c.stay_key == "Ctrl+Shift+F8");
        assert!(c.set("/stay_key", &json!("")) && c.stay_key.is_empty());
        assert!(c.set("/stay_key", &json!("B")) && c.stay_key == "Ctrl+Alt+B", "a key alone would be lost for typing");
        assert!(c.alone && c.set("/alone", &json!(false)) && !c.alone);
        assert!(c.set("/reach", &json!(120)) && c.reach == 120.0 && c.set("/gap", &json!(-9)) && c.gap == 0.0);
        assert!(c.set("/start/style", &json!("slim")) && c.start.style == "slim" && c.set("/start/cols", &json!(7)) && c.start.cols == 7.0);
        assert!(!c.set("/start/pins", &json!([])));
        // Not what it is, not there, or none of the page's business.
        assert!(!c.set("/glass/blur", &json!("much")) && !c.set("/glass/nothing", &json!(1)) && !c.set("/pins", &json!([])));
    }

    #[test]
    fn a_worn_look_lies_over_ones_own() {
        let mut c = BarCfg::default();
        c.shape.icon = 50.0;
        c.wear("neon");
        c.shape.icon = 50.0;
        let own = c.clone();
        let fire = BarLook { glass: Glass { blur: 77.0, ..Default::default() }, round: 20.0, split: true };
        c.worn = Some(Worn { name: "Fireplace".into(), bar: Some(fire.clone()), ..Default::default() });
        let s = c.shown();
        // Glass and shape change; icons, layout and what hides it do not.
        assert!(s.glass == fire.glass && s.shape.split && s.shape.icon == 50.0 && s.start == own.start && s.hide == own.hide);
        // A change by hand lands in what is worn.
        assert!(c.set("/glass/blur", &json!(10.0)) && c.glass == own.glass && c.shown().glass.blur == 10.0 && c.worn.as_ref().unwrap().changed);
        // The Start menu is not worn, so that is the own one.
        assert!(c.set("/start/style", &json!("slim")) && c.start.style == "slim");
        assert!(c.wear("aurora") && c.preset == "neon" && c.shown().preset == "aurora");
        let mut mine = c.clone();
        mine.settle(true);
        assert!(mine.glass == c.shown().glass && mine.preset == "aurora" && !mine.worn.as_ref().unwrap().changed && mine.shape.icon == 50.0);
        c.settle(false);
        c.worn = None;
        assert!(c.glass == own.glass && c.shape == own.shape && c.preset == "neon");
    }

    #[test]
    fn nonsense_is_put_right() {
        let c: BarCfg = serde_json::from_str(r#"{"glass":{"solid":-5,"edge":4000},"shape":{"tall":1},"pins":[{"key":""},{"key":"a"}]}"#).unwrap();
        let c = c.tidy();
        assert_eq!((c.glass.solid, c.glass.edge, c.shape.tall, c.pins.len()), (0.0, 40.0, 40.0, 1));
    }
}
