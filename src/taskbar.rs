//! Taskbar Fix: a taskbar that hides by itself opens as soon as the pointer is near the bottom
//! of a monitor, not only on its very last line, which is easy to miss when another monitor is
//! right below. Every monitor with a taskbar is looked after, all with the same settings.
//!
//! It also takes away the jump after opening. A hidden taskbar hangs below the edge, so on the
//! monitor below. If that one has another scaling, Windows draws the taskbar in that size, and
//! draws it anew in the right size once it is up, in plain sight. Here it opens unseen, already
//! while the pointer comes near, and is shown when Windows is done with it.
//!
//! It can also glide up, and sink and fade when it goes: a picture of the unseen taskbar moves,
//! and the real one takes its place, or has left it, while they cannot be told apart.
//!
//! One thread looks where the pointer is. `step` decides for each taskbar, `Bar` does.
use crate::sys;
use serde::{Deserialize, Serialize};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering::Relaxed};
use std::time::{Duration, Instant};
use windows::core::{w, BOOL};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Dwm::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Registry::*;
use windows::Win32::UI::HiDpi::{GetDpiForMonitor, GetDpiForWindow, MDT_EFFECTIVE_DPI};
use windows::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_LWIN, VK_RWIN};
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;

/// Smallest and biggest distance from the bottom, in pixels
pub const REACH: (u32, u32) = (2, 150);
/// Longest way up or down, in milliseconds
pub const GLIDE: u32 = 800;

#[derive(Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct TaskbarCfg {
    pub on: bool,
    /// So many pixels from the bottom the taskbar opens.
    pub reach: u32,
    /// Show it only once Windows has drawn it in the right size.
    pub steady: bool,
    /// So many milliseconds it glides up. 0: it is there at once.
    pub glide: u32,
    /// So many milliseconds it sinks and fades. 0: Windows closes it its own way.
    pub fade: u32,
}
impl Default for TaskbarCfg {
    fn default() -> Self {
        TaskbarCfg { on: true, reach: 10, steady: true, glide: 250, fade: 250 }
    }
}
impl TaskbarCfg {
    pub fn tidy(&mut self) {
        self.reach = self.reach.clamp(REACH.0, REACH.1);
        self.glide = self.glide.min(GLIDE);
        self.fade = self.fade.min(GLIDE);
    }
}

static ON: AtomicBool = AtomicBool::new(false);
static STEADY: AtomicBool = AtomicBool::new(true);
static REACHES: AtomicU32 = AtomicU32::new(10);
static GLIDES: AtomicU32 = AtomicU32::new(0);
static FADES: AtomicU32 = AtomicU32::new(0);
static QUIT: AtomicBool = AtomicBool::new(false);

pub fn apply(c: &TaskbarCfg) {
    REACHES.store(c.reach.clamp(REACH.0, REACH.1), Relaxed);
    STEADY.store(c.steady, Relaxed);
    GLIDES.store(c.glide.min(GLIDE), Relaxed);
    FADES.store(c.fade.min(GLIDE), Relaxed);
    ON.store(c.on, Relaxed);
}

/// What the page needs to know: does Windows hide the taskbar at all, and where is one?
pub fn about() -> serde_json::Value {
    serde_json::json!({ "hides": hides(), "least": REACH.0, "most": REACH.1, "glide": GLIDE, "all": everywhere(), "monitors": unsafe { GetSystemMetrics(SM_CMONITORS) } })
}

/// How long Windows slides the icons about after a change of size (measured: 596 to 612 ms,
/// unseen or not), in milliseconds like all times here
const SETTLE: u64 = 620;
/// The pointer is near: in this share of the monitor, from the bottom. Big, because a quick
/// hand needs less than half a second from the middle down.
const NEAR: f32 = 0.6;
/// So long an unseen taskbar waits for a pointer that went away again
const PATIENCE: u64 = 800;
/// So long a wish to see it stays good
const WISH: u64 = 250;
/// Opened and not used: it goes again after this
const LINGER: u64 = 400;
/// Left alone after use. Short, because Windows waits half a second of its own after being
/// told, as it does on the other monitors
const FORGOTTEN: u64 = 60;
/// The same when it fades: before Windows begins to close it, which is 220 ms at the earliest
const HOLD: u64 = 200;
/// Windows needs up to so long to do what it is told
const SLOW: u64 = 200;
/// It does not always listen right after it closed: ask so often, then give up
const TRIES: u8 = 4;
/// Just closed, it may not listen yet
const DEAF: u64 = 40;
/// Windows did not open it when asked: leave it alone for a while
const SULK: u64 = 5000;

#[derive(Clone, Copy, PartialEq, Debug)]
enum Place {
    Hidden,
    Moving,
    Open,
}

/// What can be seen at one moment.
#[derive(Clone, Copy, Debug)]
struct Seen {
    now: u64,
    place: Place,
    /// it was hidden a moment ago and is not now
    rising: bool,
    near: bool,
    /// the Windows key is down; the Start menu opens when it is let go
    key: bool,
    reached: bool,
    on_bar: bool,
    /// the Start menu, a preview or something else that belongs to the taskbar is in use
    shell: bool,
    held: bool,
    /// something full screen is in use, or under the pointer
    barred: bool,
    /// opening it now would make it jump
    jumpy: bool,
    /// it glides up, so it has to be unseen first
    glides: bool,
    /// how long it fades, all in all; 0: not at all
    fades: u64,
    /// Windows holds it open unasked, so it can get ready before it is needed
    early: bool,
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum State {
    /// Windows does as it likes
    Rest,
    /// open, but not to be seen
    Ready { since: u64, wish: Option<u64>, forced: bool, near: u64, settle: u64, tries: u8 },
    /// `since`: when it was last told to open, `tries`: how often in vain
    Shown { since: u64, used: bool, needed: u64, tries: u8 },
    /// told to close, or closing by itself, and still to be seen. `back`: the pointer came
    /// back meanwhile. `down`: since when it is gone.
    Leaving { since: u64, back: bool, down: Option<u64> },
    /// sinking and fading, and still open underneath
    Fading { since: u64 },
    /// on its way down, not to be seen. `kept`: it was seen just now, so coming back to its
    /// place is enough. `back`, `down`: as above.
    Closing { since: u64, kept: bool, back: bool, down: Option<u64> },
    Sulk { since: u64 },
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Do {
    Veil,
    Unveil,
    /// let it be seen, gliding if that is wanted
    Show,
    /// let it sink and fade
    Hide,
    Open,
    Close,
}

/// `armed`: the pointer was away from the bottom since the taskbar was last shown.
fn step(s: State, v: &Seen, armed: bool) -> (State, &'static [Do]) {
    use Do::*;
    let ready = |wish, forced| State::Ready { since: v.now, wish, forced, near: v.now, settle: if v.jumpy { SETTLE } else { 0 }, tries: 0 };
    let veil = v.jumpy || v.glides || v.fades > 0;
    let closing = |kept, back| State::Closing { since: v.now, kept, back, down: None };
    let early = v.jumpy && v.early;
    let leaving = State::Leaving { since: v.now, back: false, down: None };
    let shown = |used| State::Shown { since: v.now, used, needed: v.now, tries: 0 };
    match s {
        // Windows opens it by itself, for the Start menu or a program that calls. That goes over a game too.
        State::Rest if v.rising && veil => (ready(None, true), &[Veil, Open]),
        State::Rest if v.key && v.place == Place::Hidden && early => (ready(None, false), &[Veil, Open]),
        State::Rest if v.barred || v.place == Place::Open => (s, &[]),
        State::Rest if v.reached && armed => {
            if veil {
                (ready(Some(v.now), false), &[Veil, Open])
            } else {
                (shown(false), &[Open])
            }
        }
        State::Rest if v.place == Place::Hidden && v.near && !v.held && early => (ready(None, false), &[Veil, Open]),
        State::Rest => (s, &[]),

        State::Ready { since, .. } if v.place == Place::Moving && v.now - since > SLOW => (s, &[]),
        State::Ready { since, wish, forced, near, settle, tries } if v.place == Place::Hidden && v.now - since > SLOW => {
            if !(v.near || v.key) || v.barred {
                (State::Rest, &[Unveil])
            } else if tries < TRIES {
                (State::Ready { since: v.now, wish, forced, near, settle, tries: tries + 1 }, &[Open])
            } else {
                (State::Sulk { since: v.now }, &[Unveil])
            }
        }
        // The Start menu needs a moment to come to the front after its key.
        State::Ready { forced: false, near, .. } if v.barred && !v.key && v.now - near >= WISH => (closing(false, false), &[Close]),
        State::Ready { since, wish, forced, near, settle, tries } => {
            let fresh = wish.is_some_and(|w| v.now - w < WISH);
            let wish = if v.shell || !v.barred && (v.reached && armed || fresh && v.on_bar) { Some(v.now) } else { wish };
            let wanted = forced || wish.is_some_and(|w| v.now - w < WISH);
            let near = if v.near && !v.barred || v.key || wanted { v.now } else { near };
            if wanted && v.place == Place::Open && v.now - since >= settle {
                (shown(false), &[Show])
            } else if v.now - near >= PATIENCE {
                (closing(false, false), &[Close])
            } else {
                (State::Ready { since, wish, forced, near, settle, tries }, &[])
            }
        }

        // Asked and nothing came, with the pointer still on its place.
        State::Shown { since, used, needed, tries } if v.place == Place::Hidden && v.now - since > SLOW && v.now - since < 2 * SLOW && v.on_bar && !v.barred && tries < TRIES => (State::Shown { since: v.now, used, needed, tries: tries + 1 }, &[Open]),
        // Windows begins to close it: that can be done more nicely.
        State::Shown { .. } if v.place == Place::Moving && v.fades > 0 => (State::Fading { since: v.now }, &[Hide]),
        State::Shown { since, .. } if v.place != Place::Open && v.now - since > SLOW => (leaving, &[]),
        State::Shown { since, used, needed, tries } => {
            let used = used || v.on_bar;
            let needed = if v.on_bar || v.reached || v.shell || v.held || v.place != Place::Open { v.now } else { needed };
            let wait = if !used { LINGER } else if v.fades > 0 { HOLD } else { FORGOTTEN };
            if v.now - needed >= wait && v.fades > 0 {
                (State::Fading { since: v.now }, &[Hide])
            } else if v.now - needed >= wait {
                (leaving, &[Close])
            } else {
                (State::Shown { since, used, needed, tries }, &[])
            }
        }

        // Told to close, Windows waits a little, and does not if the pointer is back.
        State::Leaving { .. } if v.place == Place::Open && v.on_bar => (shown(true), &[]),
        State::Leaving { since, .. } if v.place == Place::Open && v.now - since > 2500 => (State::Rest, &[]),
        State::Leaving { .. } if v.place == Place::Open => (s, &[]),
        // While it slides down it does not listen. Back on it in that time, it comes up again after.
        State::Leaving { since, .. } if v.place == Place::Moving => (State::Leaving { since, back: v.on_bar && !v.barred, down: None }, &[]),
        State::Leaving { back: false, .. } => (State::Rest, &[]),
        State::Leaving { .. } if !v.on_bar => (State::Rest, &[]),
        State::Leaving { since, back, down } if v.now - down.unwrap_or(v.now) < DEAF => (State::Leaving { since, back, down: down.or(Some(v.now)) }, &[]),
        State::Leaving { .. } if veil => (ready(Some(v.now), false), &[Veil, Open]),
        State::Leaving { .. } => (shown(true), &[Open]),

        // The pointer is back, or the Start menu opens: up again from where it is.
        State::Fading { .. } if !v.barred && (v.on_bar || v.shell) && v.place == Place::Open => (shown(true), &[Show]),
        State::Fading { .. } if !v.barred && v.on_bar => (closing(true, true), &[]),
        State::Fading { since } if v.now - since >= v.fades => (closing(true, false), &[Close]),
        State::Fading { .. } => (s, &[]),

        State::Closing { kept: true, .. } if v.place == Place::Open && v.on_bar && !v.barred => (shown(true), &[Show]),
        State::Closing { since, kept: true, down, .. } if v.on_bar && !v.barred && v.place == Place::Moving => (State::Closing { since, kept: true, back: true, down }, &[]),
        State::Closing { since, kept, back: true, down } if v.place == Place::Hidden && v.on_bar && !v.barred => {
            if v.now - down.unwrap_or(v.now) < DEAF {
                (State::Closing { since, kept, back: true, down: down.or(Some(v.now)) }, &[])
            } else {
                (ready(Some(v.now), false), &[Open])
            }
        }
        // Below the edge nobody sees it, so the veil can go.
        State::Closing { since, .. } if v.place == Place::Hidden && v.now - since > 50 => (State::Rest, &[Unveil]),
        State::Closing { .. } if !v.barred && (v.shell || v.reached && armed) => (ready(Some(v.now), false), &[Open]),
        State::Closing { since, .. } if v.now - since > 2500 => (State::Rest, &[Unveil]),
        State::Closing { .. } => (s, &[]),

        State::Sulk { since } if v.now - since > SULK => (State::Rest, &[]),
        State::Sulk { .. } => (s, &[]),
    }
}

/// One taskbar and the monitor it belongs to.
#[derive(Clone, Copy)]
struct Bar {
    h: HWND,
    /// Explorer's first taskbar. It takes the messages for all of them.
    chief: HWND,
    monitor: HMONITOR,
    screen: RECT,
    /// scaling of its monitor
    dpi: u32,
}

/// How Explorer tells its taskbars to open and close, with the monitor. Not in Microsoft's
/// papers, but the same since Windows 10. For the main monitor 1 opens and 0 closes. For the
/// others 1 takes the taskbar away and 0 brings it back; then Windows closes it by itself
/// half a second after the pointer left it.
const TELL: u32 = 0x05D1;

unsafe extern "system" fn collect_bars(h: HWND, to: LPARAM) -> BOOL {
    if class_of(h) == "Shell_SecondaryTrayWnd" {
        (*(to.0 as *mut Vec<HWND>)).push(h);
    }
    true.into()
}

unsafe extern "system" fn collect_monitors(m: HMONITOR, _: HDC, _: *mut RECT, to: LPARAM) -> BOOL {
    (*(to.0 as *mut Vec<HMONITOR>)).push(m);
    true.into()
}

/// Every monitor: what it is called, where it is, its scaling.
fn monitors() -> Vec<(HMONITOR, RECT, u32)> {
    let mut all: Vec<HMONITOR> = vec![];
    unsafe {
        let _ = EnumDisplayMonitors(None, None, Some(collect_monitors), LPARAM(&mut all as *mut _ as isize));
        all.into_iter()
            .filter_map(|m| {
                let mut i = MONITORINFO { cbSize: std::mem::size_of::<MONITORINFO>() as u32, ..Default::default() };
                let (mut x, mut y) = (96, 96);
                let _ = GetDpiForMonitor(m, MDT_EFFECTIVE_DPI, &mut x, &mut y);
                GetMonitorInfoW(m, &mut i).as_bool().then_some((m, i.rcMonitor, x))
            })
            .collect()
    }
}

fn rect_of(h: HWND) -> Option<RECT> {
    let mut r = RECT::default();
    unsafe { GetWindowRect(h, &mut r).ok().map(|_| r) }
}

/// The monitor whose bottom edge this taskbar lies on. Windows itself names the one below for
/// a hidden taskbar, because most of it hangs there.
fn home(r: &RECT, screens: impl Iterator<Item = RECT>) -> Option<usize> {
    screens.enumerate().find(|(_, m)| r.left < m.right && r.right > m.left && place(r, m).is_some()).map(|(i, _)| i)
}

impl Bar {
    /// Every taskbar there is. Windows leaves one out of its list of windows for some seconds after
    /// it was opened, so they are looked for in two ways, and the `known` ones stay as long as they exist.
    fn handles(known: &[HWND]) -> Vec<HWND> {
        // Not simply the first of that name: the floating taskbar has a window called the same.
        let Some(chief) = crate::bar::tray::of_explorer() else { return vec![] };
        const OTHER: windows::core::PCWSTR = w!("Shell_SecondaryTrayWnd");
        let mut seen = vec![chief];
        seen.extend(known.iter().filter(|h| unsafe { IsWindow(Some(**h)).as_bool() } && class_of(**h) == "Shell_SecondaryTrayWnd"));
        unsafe {
            let _ = EnumWindows(Some(collect_bars), LPARAM(&mut seen as *mut _ as isize));
            // Their order changes when one opens, so this could go in circles without an end.
            let mut last = None;
            for _ in 0..16 {
                let Ok(h) = FindWindowExW(None, last, OTHER, None) else { break };
                if h.is_invalid() {
                    break;
                }
                seen.push(h);
                last = Some(h);
            }
        }
        let mut found: Vec<HWND> = vec![];
        for h in seen {
            if !found.contains(&h) {
                found.push(h);
            }
        }
        found
    }

    /// Those that lie at the bottom of a monitor, the first one of Explorer in front.
    fn all(known: &[HWND]) -> Vec<Bar> {
        let found = Bar::handles(known);
        let Some(&chief) = found.first() else { return vec![] };
        let screens = monitors();
        found
            .into_iter()
            .filter_map(|h| {
                let (monitor, screen, dpi) = screens[home(&rect_of(h)?, screens.iter().map(|s| s.1))?];
                Some(Bar { h, chief, monitor, screen, dpi })
            })
            .collect()
    }

    fn main(&self) -> bool {
        self.h == self.chief
    }

    fn place(&self) -> Option<Place> {
        place(&rect_of(self.h)?, &self.screen)
    }

    fn style(&self) -> u32 {
        unsafe { GetWindowLongPtrW(self.h, GWL_EXSTYLE) as u32 }
    }

    fn set_style(&self, s: u32) {
        if s != self.style() {
            unsafe { SetWindowLongPtrW(self.h, GWL_EXSTYLE, s as isize) };
        }
    }

    fn on_top(&self) -> bool {
        self.style() & WS_EX_TOPMOST.0 != 0
    }

    fn layer(&self, after: HWND) {
        let _ = unsafe { SetWindowPos(self.h, Some(after), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE) };
    }

    fn alpha(&self, a: u8) {
        let _ = unsafe { SetLayeredWindowAttributes(self.h, COLORREF(0), a, LWA_ALPHA) };
    }

    fn tell(&self, what: usize) {
        let _ = unsafe { PostMessageW(Some(self.chief), TELL, WPARAM(what), LPARAM(self.monitor.0 as isize)) };
    }

    fn veil(&self) {
        // Clicks go through to what is behind it.
        self.set_style(self.style() | WS_EX_LAYERED.0 | WS_EX_TRANSPARENT.0);
        self.alpha(0);
    }

    fn unveil(&self) {
        if self.style() & WS_EX_LAYERED.0 != 0 {
            self.alpha(255);
        }
        self.set_style(self.style() & !(WS_EX_LAYERED.0 | WS_EX_TRANSPARENT.0));
    }

    /// It is all there. It stays layered, because making it so again would let it blink.
    fn reveal(&self) {
        if self.style() & WS_EX_LAYERED.0 != 0 {
            self.alpha(255);
        }
        self.set_style(self.style() & !WS_EX_TRANSPARENT.0);
    }

    fn open(&self) {
        self.tell(1);
        if !self.main() {
            self.tell(0);
        }
    }

    fn close(&self) {
        // The others close by themselves.
        if self.main() {
            self.tell(0);
        }
    }

    fn veiled(&self) -> bool {
        let (mut alpha, mut how) = (255u8, LAYERED_WINDOW_ATTRIBUTES_FLAGS(0));
        self.style() & WS_EX_LAYERED.0 != 0 && unsafe { GetLayeredWindowAttributes(self.h, None, Some(&mut alpha), Some(&mut how)).is_ok() } && how.contains(LWA_ALPHA) && alpha < 255
    }

    /// Whatever happened, nobody is left without a taskbar.
    fn free(&self) {
        if self.veiled() {
            self.unveil();
            self.close();
        }
    }
}

/// Keeps the taskbars of Windows out of sight while the floating one stands in for them. They go on
/// working unseen, so the Windows key, Win+X and the like do what they always do; clicks go through
/// them. Nothing of this outlives the floating bar: it lifts the curtain when it ends, its watchdog
/// does when it crashed, and so does `run` here when it finds one that nobody holds.
#[derive(Default)]
pub struct Curtain {
    known: Vec<HWND>,
    /// The main taskbar is shown for a moment, on request. Since when nobody uses it.
    peek: Option<Instant>,
}

impl Curtain {
    fn one(h: HWND) -> Bar {
        Bar { h, chief: h, monitor: HMONITOR::default(), screen: RECT::default(), dpi: 96 }
    }

    /// To be called again and again: Explorer makes taskbars anew when it restarts or a monitor comes.
    /// `search`: look for new ones, too.
    pub fn hold(&mut self, search: bool) {
        if search || self.known.is_empty() {
            self.known = Bar::handles(&self.known);
        }
        if self.peeking() {
            return;
        }
        for b in self.known.iter().map(|h| Curtain::one(*h)) {
            if !b.veiled() || b.style() & WS_EX_TRANSPARENT.0 == 0 {
                b.veil();
            }
        }
    }

    /// Shows the main taskbar with the icons next to its clock, until the pointer has left it.
    pub fn peek(&mut self) {
        if let Some(b) = Bar::all(&self.known).into_iter().find(Bar::main) {
            b.unveil();
            b.layer(HWND_TOPMOST);
            b.open();
            // Time to get there with the pointer.
            self.peek = Some(Instant::now() + Duration::from_millis(2500));
        }
    }

    fn peeking(&mut self) -> bool {
        let Some(since) = self.peek else { return false };
        let Some(b) = Bar::all(&self.known).into_iter().find(Bar::main) else {
            self.peek = None;
            return false;
        };
        let (x, y) = sys::pointer();
        let p = POINT { x, y };
        let used = rect_of(b.h).is_some_and(|r| x >= r.left && x < r.right && y >= r.top - 4 && y < r.bottom) || shell_busy(p, &b);
        if used {
            self.peek = Some(Instant::now());
        } else if since.elapsed() > Duration::from_millis(700) {
            self.peek = None;
            b.close();
        }
        self.peek.is_some()
    }

    /// Gives all of them back.
    pub fn lift() {
        for b in Bar::handles(&[]).into_iter().map(Curtain::one) {
            if b.veiled() {
                b.unveil();
            }
        }
    }
}

/// How far up it is after this share of the time: quick at first, soft at the end.
fn ease(x: f32) -> f32 {
    1.0 - (1.0 - x.clamp(0.0, 1.0)).powi(3)
}

/// Slow, quick, slow.
fn swing(x: f32) -> f32 {
    let x = x.clamp(0.0, 1.0);
    x * x * (3.0 - 2.0 * x)
}

/// The real taskbar comes in behind its picture, then the picture goes. The icons are the same
/// in both, only the blur behind them is missing in the picture.
const BLEND: (f32, f32) = (90.0, 80.0);
/// How far up the picture is, and how much of it and of the real taskbar can be seen, all 0 to 1
#[derive(Clone, Copy, PartialEq, Debug)]
struct Look {
    up: f32,
    picture: f32,
    real: f32,
}
const GONE: Look = Look { up: 0.0, picture: 0.0, real: 0.0 };
/// A picture that stands in for the real one
const THERE: Look = Look { up: 1.0, picture: 1.0, real: 0.0 };

/// The share of a stretch of time that is over
fn part(ms: f32, from: f32, len: f32) -> f32 {
    ((ms - from) / len.max(0.001)).clamp(0.0, 1.0)
}

/// On the way up, from where it was. `live`: a live picture has no blur and needs the blending,
/// a still one is the same as the real taskbar. None: the real one can stand alone.
fn rise(ms: f32, long: f32, from: Look, live: bool) -> Option<Look> {
    let way = long * (1.0 - from.up);
    let e = ease(part(ms, 0.0, way));
    let (real, gone) = (part(ms, way, BLEND.0), part(ms, way + BLEND.0, BLEND.1));
    let mix = |a: f32, x: f32| a + (1.0 - a) * x;
    (gone < 1.0 && (live || ms < way)).then(|| Look { up: mix(from.up, e), picture: mix(from.picture, (e * 1.6).min(1.0)) * (1.0 - gone), real: mix(from.real, real) })
}

/// On the way down, from where it was. None: it is gone.
fn sink(ms: f32, long: f32, from: Look) -> Option<Look> {
    let x = part(ms, 0.0, long * from.up);
    let e = swing(x);
    (x < 1.0).then(|| Look { up: from.up * (1.0 - e), picture: from.picture * (1.0 - e), real: 0.0 })
}

/// What is shown while the taskbar itself is unseen
enum Kind {
    /// A live picture, by the window manager. Good for the way up, when the taskbar is open but
    /// was never to be seen. Windows trims a taskbar that it closes, and this with it.
    Live(isize),
    /// A still one, taken from the screen with blur and all. Good for the way down.
    Still(HDC, HBITMAP),
}

/// A picture of a taskbar that moves while the taskbar itself is unseen.
struct Picture {
    win: HWND,
    kind: Kind,
    /// left and top of the open taskbar
    at: (i32, i32),
    size: (i32, i32),
    begin: Instant,
    long: f32,
    down: bool,
    from: Look,
    look: Look,
}

unsafe extern "system" fn picture_proc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    DefWindowProcW(h, m, w, l)
}

/// What is on the screen here
unsafe fn photo(at: (i32, i32), size: (i32, i32)) -> Option<(HDC, HBITMAP)> {
    let screen = GetDC(None);
    let dc = CreateCompatibleDC(Some(screen));
    let map = CreateCompatibleBitmap(screen, size.0, size.1);
    SelectObject(dc, map.into());
    let good = BitBlt(dc, 0, 0, size.0, size.1, Some(screen), at.0, at.1, SRCCOPY).is_ok();
    ReleaseDC(None, screen);
    if !good {
        let _ = DeleteDC(dc);
        let _ = DeleteObject(map.into());
    }
    good.then_some((dc, map))
}

impl Picture {
    /// `live`: the kind for the way up, unseen at first. Otherwise it takes the place of a
    /// taskbar that can be seen. It does not move before `head`.
    fn new(bar: &Bar, live: bool) -> Option<Picture> {
        const CLASS: windows::core::PCWSTR = w!("IvyTaskbarPicture");
        let r = rect_of(bar.h)?;
        let size = (r.right - r.left, r.bottom - r.top);
        // Where it is when open, whatever Windows does with it just now.
        let at = (r.left, bar.screen.bottom - size.1);
        let look = if live { GONE } else { THERE };
        unsafe {
            let inst = GetModuleHandleW(None).ok()?;
            // Registering it again does nothing.
            RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(picture_proc), hInstance: inst.into(), lpszClassName: CLASS, ..Default::default() });
            // The photo first, before there is anything of ours to be seen on it.
            let still = if live { None } else { Some(photo(at, size)?) };
            let style = WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_TRANSPARENT | WS_EX_LAYERED | if live { WS_EX_NOREDIRECTIONBITMAP } else { WINDOW_EX_STYLE(0) };
            let win = CreateWindowExW(style, CLASS, w!(""), WS_POPUP, at.0, at.1, size.0, size.1, None, None, Some(inst.into()), None).ok();
            let kind = match (still, win) {
                (Some((dc, map)), _) => Kind::Still(dc, map),
                (None, Some(win)) => {
                    let _ = SetLayeredWindowAttributes(win, COLORREF(0), 255, LWA_ALPHA);
                    match DwmRegisterThumbnail(win, bar.h) {
                        Ok(thumb) => Kind::Live(thumb),
                        Err(_) => {
                            let _ = DestroyWindow(win);
                            return None;
                        }
                    }
                }
                (None, None) => return None,
            };
            let p = Picture { win: win.unwrap_or_default(), kind, at, size, begin: Instant::now(), long: 0.0, down: !live, from: look, look };
            if p.win.is_invalid() {
                return None;
            }
            p.draw();
            let _ = SetWindowPos(p.win, Some(HWND_TOPMOST), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW);
            Some(p)
        }
    }

    /// It ends where the monitor ends, so nothing shows on the one below.
    fn draw(&self) {
        let (w, h) = self.size;
        let (y, opacity) = (((1.0 - self.look.up) * h as f32).round() as i32, (255.0 * self.look.picture) as u8);
        match self.kind {
            Kind::Live(thumb) => {
                let p = DWM_THUMBNAIL_PROPERTIES { dwFlags: DWM_TNP_RECTDESTINATION | DWM_TNP_OPACITY | DWM_TNP_VISIBLE | DWM_TNP_SOURCECLIENTAREAONLY, rcDestination: RECT { left: 0, top: y, right: w, bottom: y + h }, opacity, fVisible: true.into(), fSourceClientAreaOnly: false.into(), ..Default::default() };
                let _ = unsafe { DwmUpdateThumbnailProperties(thumb, &p) };
            }
            Kind::Still(dc, _) => {
                let (to, size) = (POINT { x: self.at.0, y: self.at.1 + y }, SIZE { cx: w, cy: (h - y).max(1) });
                let blend = BLENDFUNCTION { BlendOp: AC_SRC_OVER as u8, SourceConstantAlpha: opacity, ..Default::default() };
                let _ = unsafe { UpdateLayeredWindow(self.win, None, Some(&to), Some(&size), Some(dc), Some(&POINT::default()), COLORREF(0), Some(&blend), ULW_ALPHA) };
            }
        }
    }

    /// Turns round at any moment, from where it is.
    fn head(&mut self, down: bool, long: f32) {
        (self.down, self.long, self.from, self.begin) = (down, long, self.look, Instant::now());
    }

    /// One more picture. False: it is at the end of its way.
    fn go(&mut self, bar: &Bar) -> bool {
        let ms = self.begin.elapsed().as_secs_f32() * 1000.0;
        let Some(look) = (if self.down { sink(ms, self.long, self.from) } else { rise(ms, self.long, self.from, matches!(self.kind, Kind::Live(_))) }) else { return false };
        self.look = look;
        self.draw();
        // Going up it takes clicks from the start, and for that it must not be wholly unseen.
        let real = (255.0 * look.real) as u8;
        bar.alpha(if self.down { real } else { real.max(1) });
        true
    }
}

impl Drop for Picture {
    fn drop(&mut self) {
        unsafe {
            match self.kind {
                Kind::Live(thumb) => {
                    let _ = DwmUnregisterThumbnail(thumb);
                }
                Kind::Still(dc, map) => {
                    let _ = DeleteDC(dc);
                    let _ = DeleteObject(map.into());
                }
            }
            let _ = DestroyWindow(self.win);
        }
    }
}

/// Is Windows set to hide the taskbar?
fn hides() -> bool {
    let mut d = APPBARDATA { cbSize: std::mem::size_of::<APPBARDATA>() as u32, ..Default::default() };
    unsafe { SHAppBarMessage(ABM_GETSTATE, &mut d) as u32 & ABS_AUTOHIDE != 0 }
}

const ADVANCED: windows::core::PCWSTR = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\Advanced");

/// Does Windows show a taskbar on every monitor?
pub fn everywhere() -> bool {
    let (mut v, mut len) = (0u32, 4u32);
    unsafe { RegGetValueW(HKEY_CURRENT_USER, ADVANCED, w!("MMTaskbarEnabled"), RRF_RT_REG_DWORD, None, Some(&mut v as *mut _ as *mut _), Some(&mut len)).is_ok() && v != 0 }
}

/// The switch "Show my taskbar on all displays" in the settings of Windows.
pub fn set_everywhere(on: bool) {
    let v = on as u32;
    unsafe {
        let _ = RegSetKeyValueW(HKEY_CURRENT_USER, ADVANCED, w!("MMTaskbarEnabled"), REG_DWORD.0, Some(&v as *const _ as *const _), 4);
    }
    // Explorer looks at it when told. Somebody may be slow to answer, so not in the window's thread.
    std::thread::spawn(|| unsafe {
        let _ = SendMessageTimeoutW(HWND_BROADCAST, WM_SETTINGCHANGE, WPARAM(0), LPARAM(w!("TraySettings").as_ptr() as isize), SMTO_ABORTIFHUNG, 500, None);
    });
}

/// Where the taskbar is, if it lies at the bottom of this monitor.
fn place(r: &RECT, m: &RECT) -> Option<Place> {
    let tall = r.bottom - r.top;
    if r.right - r.left < (m.right - m.left) / 2 || tall <= 0 || tall > (m.bottom - m.top) / 4 || r.top < m.bottom - tall - 2 || r.top > m.bottom + 2 {
        return None;
    }
    Some(if r.top >= m.bottom - 3 {
        Place::Hidden
    } else if r.top <= m.bottom - tall {
        Place::Open
    } else {
        Place::Moving
    })
}

/// Windows that belong to the taskbar: menus, previews, hidden icons.
fn of_shell(class: &str) -> bool {
    ["Shell_TrayWnd", "Shell_SecondaryTrayWnd", "Windows.UI.Core.CoreWindow", "XamlExplorerHostIslandWindow", "TopLevelWindowForOverflowXamlIsland", "NotifyIconOverflowWindow", "Xaml_WindowedPopupClass", "TaskListThumbnailWnd", "ControlCenterWindow", "#32768"].contains(&class)
}

fn class_of(h: HWND) -> String {
    let mut name = [0u16; 64];
    let n = unsafe { GetClassNameW(h, &mut name) } as usize;
    String::from_utf16_lossy(&name[..n])
}

/// Is a part of this taskbar in use, in front or under the pointer?
fn shell_busy(p: POINT, bar: &Bar) -> bool {
    unsafe {
        // The menu of an icon next to the clock belongs to its program, not to the taskbar.
        let mut g = GUITHREADINFO { cbSize: std::mem::size_of::<GUITHREADINFO>() as u32, ..Default::default() };
        if GetGUIThreadInfo(0, &mut g).is_ok() && (g.flags & (GUI_INMENUMODE | GUI_POPUPMENUMODE)).0 != 0 && MonitorFromWindow(g.hwndMenuOwner, MONITOR_DEFAULTTONEAREST) == bar.monitor {
            return true;
        }
        [GetForegroundWindow(), GetAncestor(WindowFromPoint(p), GA_ROOT)].into_iter().any(|h| {
            let class = class_of(h);
            // A taskbar itself is no menu, whichever it is.
            !class.ends_with("TrayWnd") && of_shell(&class) && MonitorFromWindow(h, MONITOR_DEFAULTTONEAREST) == bar.monitor
        })
    }
}

/// Is the window under the pointer full screen? It need not be the one in use, with more than
/// one monitor.
fn covers(p: POINT, m: &RECT) -> bool {
    unsafe {
        let h = GetAncestor(WindowFromPoint(p), GA_ROOT);
        let framed = GetWindowLongPtrW(h, GWL_STYLE) as u32 & WS_CAPTION.0 == WS_CAPTION.0;
        let class = class_of(h);
        !framed && !of_shell(&class) && !["Progman", "WorkerW", "IvyLightSide", "IvyTaskbarPicture"].contains(&class.as_str()) && rect_of(h).is_some_and(|r| r.left <= m.left && r.top <= m.top && r.right >= m.right && r.bottom >= m.bottom)
    }
}

/// Where the pointer is and what is pressed, the same for all taskbars.
struct Hand {
    at: POINT,
    held: bool,
    key: bool,
}

/// One taskbar and what was seen of it so far.
struct Watch {
    bar: Bar,
    state: State,
    armed: bool,
    before: Option<Place>,
    /// While hidden it had the size of another monitor. Windows changes that within a
    /// millisecond of opening it, so it has to be known before.
    sunk: bool,
    was_on_bar: bool,
    /// Windows keeps the taskbar behind the other windows while something is full screen on its
    /// monitor, even when that is covered by now. Brought to the front here, it goes back later.
    raised: bool,
    /// it was made layered here
    dressed: bool,
    /// Windows keeps the blur of a taskbar until something about it changes, and with it the
    /// colors of a picture that stood behind it and is gone. So its alpha changes a little,
    /// so many more times.
    polish: u8,
    picture: Option<Picture>,
}

impl Watch {
    fn new(bar: Bar) -> Watch {
        Watch { bar, state: State::Rest, armed: true, before: None, sunk: false, was_on_bar: false, raised: false, dressed: false, polish: 0, picture: None }
    }

    /// Looks once and does what is to do. Returns whether it should look again soon.
    fn look(&mut self, now: u64, hand: &Hand) -> bool {
        let (bar, m) = (self.bar, self.bar.screen);
        let (Some(at), Some(r)) = (bar.place(), rect_of(bar.h)) else { return false };
        let p = hand.at;
        let inside = p.x >= m.left && p.x < m.right && p.y >= m.top && p.y < m.bottom;
        let up = m.bottom - p.y;
        // Selecting text down there must not call it, carrying a file to it may.
        let reach = if hand.held { REACH.0 } else { REACHES.load(Relaxed) } as i32;
        let near = inside && up as f32 <= (m.bottom - m.top) as f32 * NEAR;
        let other = unsafe { GetDpiForWindow(bar.h) } != bar.dpi;
        if at == Place::Hidden {
            self.sunk = other;
        }
        let rising = self.before == Some(Place::Hidden) && at != Place::Hidden;
        let calm = self.state == State::Rest && !near && !hand.key && at != Place::Moving && self.before == Some(at);
        let on_bar = inside && up <= r.bottom - r.top;
        let v = Seen {
            now,
            place: at,
            rising,
            near,
            key: hand.key,
            reached: inside && up <= reach,
            on_bar,
            shell: !calm && shell_busy(p, &bar),
            held: hand.held,
            barred: !calm && (sys::full_screen_on(&m) || inside && covers(p, &m)),
            jumpy: STEADY.load(Relaxed) && (other || rising && self.sunk),
            glides: GLIDES.load(Relaxed) > 0,
            fades: FADES.load(Relaxed) as u64,
            early: bar.main(),
        };
        self.before = Some(at);
        if self.state == State::Rest && at == Place::Hidden && std::mem::take(&mut self.raised) {
            bar.layer(HWND_NOTOPMOST);
        }
        if self.state == State::Rest && at == Place::Hidden && std::mem::take(&mut self.dressed) {
            bar.unveil();
        }
        // Opened from far up it may have closed again before the pointer got there.
        if !v.reached || on_bar && !self.was_on_bar {
            self.armed = true;
        }
        self.was_on_bar = on_bar;
        let (next, todo) = step(self.state, &v, self.armed);
        for d in todo {
            self.act(*d);
        }
        if matches!(next, State::Shown { .. }) {
            self.armed = false;
        }
        self.state = next;
        if self.polish > 0 && self.picture.is_none() {
            self.polish -= 1;
            if !matches!(self.state, State::Shown { .. }) {
                self.polish = 0;
            } else {
                bar.alpha(if self.polish % 2 == 1 { 254 } else { 255 });
            }
        }
        if let Some(pic) = &mut self.picture {
            let moving = pic.go(&bar);
            if pic.down && !moving {
                // Unseen until Windows has put it away.
                bar.alpha(0);
                self.picture = None;
            } else if !pic.down && (!moving || at != Place::Open) {
                // Or Windows closes it already: no more show. The picture is made unseen and the
                // taskbar seen in the same moment; only after that the picture goes.
                pic.look.picture = 0.0;
                pic.draw();
                bar.reveal();
                unsafe {
                    let _ = DwmFlush();
                }
                bar.alpha(254);
                self.picture = None;
                self.polish = 5;
            }
        }
        near || self.state != State::Rest
    }

    fn act(&mut self, d: Do) {
        let bar = self.bar;
        match d {
            Do::Veil => {
                self.picture = None;
                self.dressed = true;
                bar.veil();
            }
            Do::Unveil => {
                bar.unveil();
                self.dressed = false;
                self.picture = None;
            }
            Do::Show => {
                let long = GLIDES.load(Relaxed);
                if long > 0 && self.picture.is_none() {
                    self.picture = Picture::new(&bar, true);
                }
                match &mut self.picture {
                    Some(p) if long > 0 => {
                        p.head(false, long as f32);
                        // As good as unseen, but clicks are for the taskbar from now on.
                        bar.alpha(((255.0 * p.look.real) as u8).max(1));
                        bar.set_style(bar.style() & !WS_EX_TRANSPARENT.0);
                    }
                    _ => {
                        bar.reveal();
                        self.picture = None;
                    }
                }
            }
            Do::Hide => {
                // Still on its way up it turns round. Otherwise a still picture takes its place.
                if !self.picture.as_ref().is_some_and(|p| p.look.up < 1.0) {
                    self.picture = Picture::new(&bar, false);
                }
                // In the same moment, so there is never none or both of them.
                self.dressed = true;
                bar.veil();
                if let Some(p) = &mut self.picture {
                    p.head(true, FADES.load(Relaxed) as f32);
                }
            }
            Do::Open => {
                if !bar.on_top() {
                    bar.layer(HWND_TOPMOST);
                    self.raised = true;
                }
                bar.open();
            }
            Do::Close => bar.close(),
        }
    }

    fn free(&mut self) {
        self.picture = None;
        self.bar.free();
        if std::mem::take(&mut self.dressed) {
            self.bar.unveil();
        }
        self.state = State::Rest;
        self.before = None;
    }
}

fn run() {
    let begin = Instant::now();
    // Left unseen by a program that was ended in the middle of it.
    if !crate::bar::stands_in() {
        Bar::all(&[]).iter().for_each(Bar::free);
    }
    let (mut stands_in, mut looked) = (false, None::<Instant>);
    let mut watches: Vec<Watch> = vec![];
    let (mut asked, mut hiding) = (None::<Instant>, false);
    while !QUIT.load(Relaxed) {
        // While the floating taskbar stands in for them, nothing is done here: only one of the two.
        if looked.is_none_or(|t| t.elapsed() > Duration::from_millis(150)) {
            (stands_in, looked) = (crate::bar::stands_in(), Some(Instant::now()));
        }
        if stands_in {
            watches.iter_mut().filter(|w| w.state != State::Rest || w.picture.is_some() || w.dressed).for_each(Watch::free);
            (watches, asked) = (vec![], None);
            std::thread::sleep(Duration::from_millis(100));
            continue;
        }
        // All this changes only when somebody changes the settings of Windows or plugs in a monitor.
        let idle = watches.iter().all(|w| w.state == State::Rest && w.picture.is_none());
        if asked.is_none_or(|t| t.elapsed() > Duration::from_secs(if idle { 1 } else { 10 })) {
            (hiding, asked) = (hides(), Some(Instant::now()));
            let now = Bar::all(&watches.iter().map(|w| w.bar.h).collect::<Vec<_>>());
            watches.retain_mut(|w| {
                let there = now.iter().any(|b| b.h == w.bar.h);
                if !there {
                    w.free();
                }
                there
            });
            for b in now {
                match watches.iter_mut().find(|w| w.bar.h == b.h) {
                    // Unseen although nobody here did that: left over from a floating bar that crashed.
                    Some(w) if w.state == State::Rest && w.picture.is_none() && b.veiled() => {
                        w.bar = b;
                        b.free();
                    }
                    Some(w) => w.bar = b,
                    None => watches.push(Watch::new(b)),
                }
            }
        }
        if !ON.load(Relaxed) || !hiding || watches.is_empty() {
            // Once, and only what was touched here: switched off means hands off.
            watches.iter_mut().filter(|w| w.state != State::Rest || w.picture.is_some()).for_each(Watch::free);
            std::thread::sleep(Duration::from_millis(200));
            continue;
        }
        let (x, y) = sys::pointer();
        let hand = Hand {
            at: POINT { x, y },
            held: sys::mouse_buttons().contains(&true),
            key: unsafe { GetAsyncKeyState(VK_LWIN.0 as i32) < 0 || GetAsyncKeyState(VK_RWIN.0 as i32) < 0 },
        };
        let now = begin.elapsed().as_millis() as u64;
        let mut soon = false;
        for w in &mut watches {
            soon |= w.look(now, &hand);
        }
        if watches.iter().any(|w| w.picture.is_some()) {
            unsafe {
                let mut m = MSG::default();
                while PeekMessageW(&mut m, None, 0, 0, PM_REMOVE).as_bool() {
                    DispatchMessageW(&m);
                }
                // In step with the monitor, so it glides evenly.
                if DwmFlush().is_err() {
                    std::thread::sleep(Duration::from_millis(5));
                }
            }
        } else {
            std::thread::sleep(Duration::from_millis(if soon { 5 } else { 10 }));
        }
    }
    watches.iter_mut().for_each(Watch::free);
}

pub fn start() {
    QUIT.store(false, Relaxed);
    std::thread::Builder::new().name("taskbar".into()).spawn(run).unwrap();
}

/// Before the program ends. It does not wait for the thread, so the taskbars are set free here too.
pub fn stop() {
    QUIT.store(true, Relaxed);
    std::thread::sleep(Duration::from_millis(25));
    if !crate::bar::stands_in() {
        Bar::all(&[]).iter().for_each(Bar::free);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const SCREEN: RECT = RECT { left: 0, top: 0, right: 3440, bottom: 1440 };
    fn seen(now: u64, place: Place) -> Seen {
        Seen { now, place, rising: false, near: false, key: false, reached: false, on_bar: false, shell: false, held: false, barred: false, jumpy: true, glides: false, fades: 0, early: true }
    }
    fn bar(top: i32) -> RECT {
        RECT { left: 0, top, right: 3440, bottom: top + 48 }
    }

    #[test]
    fn knows_where_it_is() {
        assert_eq!(place(&bar(1438), &SCREEN), Some(Place::Hidden));
        assert_eq!(place(&bar(1392), &SCREEN), Some(Place::Open));
        assert_eq!(place(&bar(1410), &SCREEN), Some(Place::Moving));
        // At the top or at the side it is not ours.
        assert_eq!(place(&bar(0), &SCREEN), None);
        assert_eq!(place(&RECT { left: 0, top: 0, right: 60, bottom: 1440 }, &SCREEN), None);
    }

    #[test]
    fn opens_unseen_and_shows_when_settled() {
        let (s, d) = step(State::Rest, &Seen { near: true, ..seen(1000, Place::Hidden) }, true);
        assert_eq!(d, [Do::Veil, Do::Open]);
        // Near but not there yet: nothing to see, however long it takes.
        let (s, d) = step(s, &Seen { near: true, ..seen(3000, Place::Open) }, true);
        assert!(d.is_empty());
        // Reached: there at once, because everything is done.
        let (s, d) = step(s, &Seen { near: true, reached: true, on_bar: true, ..seen(3005, Place::Open) }, true);
        assert_eq!(d, [Do::Show]);
        assert!(matches!(s, State::Shown { .. }));
    }

    #[test]
    fn a_fast_pointer_waits_only_for_the_rest() {
        let at = |now, place| Seen { near: true, reached: true, on_bar: true, ..seen(now, place) };
        let (mut s, d) = step(State::Rest, &at(1000, Place::Hidden), true);
        assert_eq!(d, [Do::Veil, Do::Open]);
        for t in (1005..1000 + SETTLE).step_by(5) {
            let (n, d) = step(s, &at(t, Place::Open), true);
            assert!(d.is_empty(), "at {t}");
            s = n;
        }
        assert_eq!(step(s, &at(1000 + SETTLE, Place::Open), true).1, [Do::Show]);
    }

    #[test]
    fn passing_through_to_the_monitor_below_shows_nothing() {
        let (mut s, _) = step(State::Rest, &Seen { near: true, reached: true, ..seen(1000, Place::Hidden) }, true);
        let mut closed = false;
        for t in (1005..4000).step_by(5) {
            let (n, d) = step(s, &seen(t, if closed { Place::Hidden } else { Place::Open }), true);
            assert!(!d.contains(&Do::Show) || closed, "seen at {t}");
            closed |= d.contains(&Do::Close);
            s = n;
        }
        assert!(closed && s == State::Rest);
    }

    #[test]
    fn without_a_jump_it_opens_straight_away() {
        let plain = Seen { jumpy: false, near: true, ..seen(1000, Place::Hidden) };
        assert!(step(State::Rest, &plain, true).1.is_empty());
        let (s, d) = step(State::Rest, &Seen { reached: true, ..plain }, true);
        assert_eq!(d, [Do::Open]);
        assert!(matches!(s, State::Shown { .. }));
    }

    #[test]
    fn stays_away_from_games_and_from_a_pointer_that_never_left() {
        let v = Seen { near: true, reached: true, ..seen(1000, Place::Hidden) };
        assert_eq!(step(State::Rest, &Seen { barred: true, ..v }, true), (State::Rest, &[][..]));
        assert!(!step(State::Rest, &v, false).1.contains(&Do::Show));
        // The Start key over a game: Windows opens it, so it must not jump there either.
        let (s, d) = step(State::Rest, &Seen { barred: true, rising: true, ..seen(1000, Place::Moving) }, true);
        assert_eq!(d, [Do::Veil, Do::Open]);
        assert!(step(s, &Seen { barred: true, ..seen(1100, Place::Open) }, true).1.is_empty());
        // A game comes to the front while it waits unseen.
        let (s, _) = step(State::Rest, &v, true);
        assert_eq!(step(s, &Seen { barred: true, ..seen(1000 + WISH, Place::Open) }, true).1, [Do::Close]);
    }

    #[test]
    fn gets_ready_while_the_windows_key_is_down() {
        // Also over a game, and the menu takes a moment to come.
        let game = |now, place| Seen { barred: true, ..seen(now, place) };
        let (s, d) = step(State::Rest, &Seen { key: true, ..game(1000, Place::Hidden) }, true);
        assert_eq!(d, [Do::Veil, Do::Open]);
        let (s, _) = step(s, &Seen { key: true, ..game(1080, Place::Open) }, true);
        let (s, d) = step(s, &game(1200, Place::Open), true);
        assert!(d.is_empty());
        let (s, d) = step(s, &Seen { shell: true, ..seen(1250, Place::Open) }, true);
        assert!(d.is_empty());
        assert_eq!(step(s, &Seen { shell: true, ..seen(1000 + SETTLE, Place::Open) }, true).1, [Do::Show]);
        // Another shortcut with that key: it goes again unseen.
        let (s, _) = step(State::Rest, &Seen { key: true, ..seen(1000, Place::Hidden) }, true);
        assert_eq!(step(s, &seen(1000 + PATIENCE, Place::Open), true).1, [Do::Close]);
    }

    #[test]
    fn the_start_menu_brings_it_without_a_jump() {
        let (s, d) = step(State::Rest, &Seen { rising: true, ..seen(1000, Place::Moving) }, true);
        assert_eq!(d, [Do::Veil, Do::Open]);
        assert_eq!(step(s, &seen(1000 + SETTLE, Place::Open), true).1, [Do::Show]);
    }

    #[test]
    fn goes_again_when_nobody_uses_it() {
        let shown = State::Shown { since: 500, used: false, needed: 1000, tries: 0 };
        assert!(step(shown, &seen(1000 + LINGER - 1, Place::Open), true).1.is_empty());
        assert_eq!(step(shown, &seen(1000 + LINGER, Place::Open), true).1, [Do::Close]);
        let used = State::Shown { since: 500, used: true, needed: 1000, tries: 0 };
        assert!(step(used, &seen(1000 + FORGOTTEN - 1, Place::Open), true).1.is_empty());
        assert_eq!(step(used, &seen(1000 + FORGOTTEN, Place::Open), true).1, [Do::Close]);
        // Not while its menu is open.
        assert!(step(shown, &Seen { shell: true, ..seen(9000, Place::Open) }, true).1.is_empty());
    }

    #[test]
    fn coming_back_in_time_keeps_it() {
        let shown = State::Shown { since: 500, used: true, needed: 1000, tries: 0 };
        // Windows closes it, and the pointer comes back while it slides down.
        let (s, d) = step(shown, &Seen { jumpy: false, ..seen(1100, Place::Moving) }, true);
        assert!(d.is_empty());
        let back = |now, place| Seen { on_bar: true, ..seen(now, place) };
        let (s, d) = step(s, &back(1150, Place::Moving), true);
        assert!(d.is_empty());
        let (s, d) = step(s, &back(1200, Place::Hidden), true);
        assert!(d.is_empty());
        // Down and listening again: up it comes, unseen first where it would jump.
        assert_eq!(step(s, &back(1200 + DEAF, Place::Hidden), true).1, [Do::Veil, Do::Open]);
        assert_eq!(step(s, &Seen { jumpy: false, ..back(1200 + DEAF, Place::Hidden) }, true).1, [Do::Open]);
        // Gone once more: then it stays down.
        assert_eq!(step(s, &seen(1210, Place::Hidden), true), (State::Rest, &[][..]));
        // Told to close and not begun yet: nothing to do but go on.
        let (s, d) = step(shown, &seen(1000 + FORGOTTEN, Place::Open), true);
        assert_eq!(d, [Do::Close]);
        let (s, d) = step(s, &Seen { on_bar: true, ..seen(1300, Place::Open) }, true);
        assert!(d.is_empty() && matches!(s, State::Shown { used: true, .. }));
    }

    #[test]
    fn waits_for_windows_to_open_it() {
        let v = Seen { jumpy: false, reached: true, near: true, ..seen(1000, Place::Hidden) };
        let (s, _) = step(State::Rest, &v, true);
        // Still hidden a moment later: that does not mean it closed again.
        let (s, _) = step(s, &Seen { now: 1006, ..v }, false);
        assert!(matches!(s, State::Shown { .. }));
    }

    #[test]
    fn gives_up_when_windows_does_not_listen() {
        let at = |now| Seen { near: true, reached: true, on_bar: true, ..seen(now, Place::Hidden) };
        let (mut s, _) = step(State::Rest, &at(1000), true);
        let (mut asked, mut now) = (1, 1000);
        while !matches!(s, State::Sulk { .. }) {
            now += 5;
            let (n, d) = step(s, &at(now), true);
            asked += d.contains(&Do::Open) as u8;
            // Nobody is left with a taskbar that cannot be seen.
            assert_eq!(matches!(n, State::Sulk { .. }), d == [Do::Unveil]);
            s = n;
        }
        assert_eq!((asked, now < 2100), (TRIES + 1, true));
        assert!(step(s, &at(now + 1000), true).1.is_empty());
    }

    #[test]
    fn settings_stay_in_bounds() {
        let mut c: TaskbarCfg = serde_json::from_str(r#"{"reach":9000}"#).unwrap();
        c.tidy();
        assert!(c.on && c.steady && c.reach == REACH.1);
    }

    /// No step bigger than a picture a millisecond later may have
    fn smooth(a: Look, b: Look) -> bool {
        (a.up - b.up).abs() < 0.03 && (a.picture - b.picture).abs() < 0.04 && (a.real - b.real).abs() < 0.03
    }

    #[test]
    fn glides_up_and_hands_over() {
        let mut was = rise(0.0, 250.0, GONE, true).unwrap();
        assert_eq!(was, GONE);
        for ms in 1..420 {
            let now = rise(ms as f32, 250.0, GONE, true).unwrap();
            assert!(now.up >= was.up && now.real >= was.real && smooth(was, now), "at {ms}: {now:?}");
            // Never a hole: the picture goes only when the real one is all there.
            assert!(ms < 200 || now.picture == 1.0 || now.real == 1.0, "at {ms}: {now:?}");
            was = now;
        }
        assert_eq!((was.up, was.real), (1.0, 1.0));
        assert_eq!(rise(421.0, 250.0, GONE, true), None);
    }

    #[test]
    fn sinks_and_fades_without_a_step() {
        let mut was = sink(0.0, 250.0, THERE).unwrap();
        assert_eq!(was, THERE);
        for ms in 1..250 {
            let now = sink(ms as f32, 250.0, THERE).unwrap();
            assert!(now.up <= was.up && now.real == 0.0 && smooth(was, now), "at {ms}: {now:?}");
            was = now;
        }
        assert!(was.up < 0.01 && was.picture < 0.01);
        assert_eq!(sink(250.0, 250.0, THERE), None);
    }

    #[test]
    fn turns_round_at_any_moment() {
        for at in [0, 30, 60, 100, 130, 200, 249] {
            let half = sink(at as f32, 250.0, THERE).unwrap();
            if at > 0 {
                assert!(smooth(half, rise(0.0, 250.0, half, false).unwrap()), "up at {at}: {half:?}");
            }
            // All the way up again the still picture is as the real one: no blending.
            assert_eq!(rise(250.0, 250.0, half, false), None);
            let half = rise(at as f32, 250.0, GONE, true).unwrap();
            assert!(smooth(half, sink(0.0, 250.0, half).unwrap()), "down at {at}: {half:?}");
        }
    }

    #[test]
    fn fades_and_comes_back() {
        let v = |now, place| Seen { jumpy: false, fades: 250, ..seen(now, place) };
        let used = State::Shown { since: 500, used: true, needed: 1000, tries: 0 };
        assert!(step(used, &v(1000 + HOLD - 1, Place::Open), true).1.is_empty());
        let (s, d) = step(used, &v(1000 + HOLD, Place::Open), true);
        assert_eq!(d, [Do::Hide]);
        // Back in time: up again from where it is.
        let (again, d) = step(s, &Seen { on_bar: true, ..v(1300, Place::Open) }, true);
        assert!(d == [Do::Show] && matches!(again, State::Shown { used: true, .. }));
        // Not back: closed when nobody sees it any more, and the veil goes last.
        let (s, d) = step(s, &v(1000 + HOLD + 250, Place::Open), true);
        assert_eq!(d, [Do::Close]);
        assert!(step(s, &v(1900, Place::Moving), true).1.is_empty());
        assert_eq!(step(s, &v(2000, Place::Hidden), true), (State::Rest, &[Do::Unveil][..]));
        // Back while Windows puts it away: as soon as it listens.
        let back = |now, place| Seen { on_bar: true, ..v(now, place) };
        let (s, _) = step(s, &back(1900, Place::Moving), true);
        let (s, d) = step(s, &back(2000, Place::Hidden), true);
        assert!(d.is_empty());
        assert_eq!(step(s, &back(2000 + DEAF, Place::Hidden), true).1, [Do::Open]);
        // Windows was quicker than we are.
        assert_eq!(step(used, &v(1050, Place::Moving), true).1, [Do::Hide]);
    }

    #[test]
    fn a_gliding_taskbar_is_opened_unseen_and_not_kept_waiting() {
        let v = Seen { jumpy: false, glides: true, early: false, near: true, ..seen(1000, Place::Hidden) };
        // Near is not enough where nothing has to settle.
        assert!(step(State::Rest, &v, true).1.is_empty());
        let (s, d) = step(State::Rest, &Seen { reached: true, ..v }, true);
        assert_eq!(d, [Do::Veil, Do::Open]);
        let at = Seen { reached: true, on_bar: true, now: 1010, ..v };
        let (s, d) = step(s, &at, true);
        assert!(d.is_empty());
        assert_eq!(step(s, &Seen { place: Place::Open, ..at }, true).1, [Do::Show]);
    }

    #[test]
    fn each_taskbar_finds_its_monitor() {
        // Main, one on the left that hangs lower, one below.
        let all = [SCREEN, RECT { left: -1080, top: 101, right: 0, bottom: 2021 }, RECT { left: 862, top: 1440, right: 2782, bottom: 2520 }];
        let at = |l, t, r, tall| home(&RECT { left: l, top: t, right: r, bottom: t + tall }, all.into_iter());
        // Hidden, open, and taken away altogether.
        assert_eq!((at(0, 1438, 3440, 48), at(0, 1392, 3440, 48)), (Some(0), Some(0)));
        assert_eq!((at(-1080, 2019, 0, 48), at(-1080, 1973, 0, 48), at(-1080, 2021, 0, 48)), (Some(1), Some(1), Some(1)));
        assert_eq!((at(862, 2518, 2782, 60), at(862, 2460, 2782, 60), at(862, 2520, 2782, 60)), (Some(2), Some(2), Some(2)));
        assert_eq!(at(0, 0, 3440, 48), None);
    }

    static OWN: std::sync::atomic::AtomicIsize = std::sync::atomic::AtomicIsize::new(0);

    /// A maximized window in front on this monitor, so nothing full screen is in the way.
    /// It goes away with the test.
    fn own_window(m: RECT) {
        use windows::Win32::UI::Input::KeyboardAndMouse::*;
        std::thread::spawn(move || unsafe {
            let h = CreateWindowExW(WS_EX_TOPMOST, w!("STATIC"), w!("Taskbar Fix test"), WS_OVERLAPPEDWINDOW | WS_VISIBLE, m.left + 40, m.top + 40, 800, 600, None, None, None, None).unwrap();
            let _ = ShowWindow(h, SW_SHOWMAXIMIZED);
            OWN.store(h.0 as isize, Relaxed);
            let mut m = MSG::default();
            while GetMessageW(&mut m, None, 0, 0).as_bool() {
                DispatchMessageW(&m);
            }
        });
        std::thread::sleep(Duration::from_millis(300));
        // Windows lets a program come to the front only after a click on it.
        unsafe {
            let _ = SetCursorPos(m.left + 500, m.top + 10);
            let one = |flags| INPUT { r#type: INPUT_MOUSE, Anonymous: INPUT_0 { mi: MOUSEINPUT { dwFlags: flags, ..Default::default() } } };
            SendInput(&[one(MOUSEEVENTF_LEFTDOWN), one(MOUSEEVENTF_LEFTUP)], std::mem::size_of::<INPUT>() as i32);
        }
        std::thread::sleep(Duration::from_millis(250));
        // In front of the other windows, but not of the taskbar.
        unsafe {
            let _ = SetWindowPos(HWND(OWN.load(Relaxed) as *mut _), Some(HWND_NOTOPMOST), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE);
        }
        std::thread::sleep(Duration::from_millis(250));
    }

    fn until(ms: u64, mut good: impl FnMut() -> bool) -> Option<u128> {
        let t = Instant::now();
        while t.elapsed() < Duration::from_millis(ms) {
            if good() {
                return Some(t.elapsed().as_millis());
            }
            std::thread::sleep(Duration::from_millis(1));
        }
        None
    }

    fn ms_of(name: &str) -> u32 {
        std::env::var(name).ok().and_then(|v| v.parse().ok()).unwrap_or(0)
    }

    fn go(x: i32, y: i32) {
        unsafe {
            let _ = SetCursorPos(x, y);
        }
    }

    /// On every real taskbar, each with the same settings. It takes the pointer for about ten
    /// seconds a monitor. GLIDE_MS sets how long they glide.
    #[test]
    #[ignore]
    fn real_taskbars() {
        sys::real_pixels();
        assert!(hides(), "Windows is not set to hide the taskbar");
        let (long, fade) = (ms_of("GLIDE_MS"), ms_of("FADE_MS"));
        let wait = |ms| std::thread::sleep(Duration::from_millis(ms));
        let (old, all) = (sys::pointer(), Bar::all(&[]));
        let mut bad = vec![];
        let begin = Instant::now();
        apply(&TaskbarCfg { glide: long, fade, ..Default::default() });
        // OTHERS=1 leaves the main monitor out.
        let skip = std::env::var("OTHERS").is_ok() as usize;
        if skip == 0 {
            own_window(all[0].screen);
        }
        start();
        println!("{} taskbars, glide {long} ms, fade {fade} ms", all.len());
        for (i, b) in all.iter().enumerate().skip(skip) {
            let m = b.screen;
            let x = (m.left + m.right) / 2;
            let mut check = |what: &str, good: bool, more: String| {
                println!("{:5} ms  {} monitor {} ({} dpi): {what} {more}", begin.elapsed().as_millis(), if good { "ok  " } else { "FAIL" }, i + 1, b.dpi);
                if !good {
                    bad.push(format!("{i}: {what}"));
                }
            };
            let seen = || b.place() == Some(Place::Open) && !b.veiled();
            let gone = || b.place() == Some(Place::Hidden);
            go(x, m.top + 200);
            check("hidden at first", until(4000, gone).is_some(), String::new());
            wait(500);
            go(x, m.bottom - 90);
            wait(700);
            check("90 pixels up: not shown", !seen(), String::new());
            go(x, m.bottom - 9);
            // The first sign of it, then all of it.
            let first = until(1500, || b.place() == Some(Place::Open) && (!b.veiled() || b.style() & WS_EX_TRANSPARENT.0 == 0));
            let t = until(2500, seen);
            check("9 pixels up: shown", first.is_some() && t.is_some(), format!("starts after {first:?} ms, done after {t:?} more"));
            check("clicks reach it", class_of(unsafe { GetAncestor(WindowFromPoint(POINT { x, y: m.bottom - 9 }), GA_ROOT) }).ends_with("TrayWnd"), String::new());
            check("in the size of its monitor", unsafe { GetDpiForWindow(b.h) } == b.dpi, String::new());
            wait(900);
            check("stays while the pointer is on it", seen(), String::new());
            go(x, m.bottom - 200);
            wait(250);
            go(x, m.bottom - 30);
            wait(1100);
            check("stays when the pointer comes right back", seen(), String::new());
            go(x, m.top + 200);
            let t = until(5000, gone);
            check("goes when the pointer leaves", t.is_some(), format!("after {t:?} ms"));
            wait(700);
        }
        stop();
        wait(700);
        for (i, b) in all.iter().enumerate() {
            let good = !b.veiled() && b.style() & (WS_EX_LAYERED.0 | WS_EX_TRANSPARENT.0) == 0;
            println!("{} monitor {}: nothing left behind (style {:#x})", if good { "ok  " } else { "FAIL" }, i + 1, b.style());
            if !good {
                bad.push(format!("{i}: left behind"));
            }
        }
        go(old.0, old.1);
        assert!(bad.is_empty(), "{bad:?}");
    }

    /// Slipping off a taskbar and coming right back must not close it, however long it was away.
    #[test]
    #[ignore]
    fn real_return() {
        sys::real_pixels();
        let wait = |ms| std::thread::sleep(Duration::from_millis(ms));
        let (old, all) = (sys::pointer(), Bar::all(&[]));
        let (long, fade) = (ms_of("GLIDE_MS"), ms_of("FADE_MS"));
        apply(&TaskbarCfg { glide: long, fade, ..Default::default() });
        own_window(all[0].screen);
        start();
        let mut bad = 0;
        for b in &all {
            let m = b.screen;
            let x = (m.left + m.right) / 2;
            for away in [200, 300, 400, 550] {
                go(x, m.top + 200);
                until(4000, || b.place() == Some(Place::Hidden));
                wait(400);
                go(x, m.bottom - 9);
                wait(600);
                go(x, m.bottom - 200);
                wait(away);
                go(x, m.bottom - 30);
                let t = Instant::now();
                let mut off = 0;
                while t.elapsed() < Duration::from_millis(1100) {
                    off += (b.place() != Some(Place::Open) || b.veiled()) as u32;
                    wait(2);
                }
                let left = b.place() != Some(Place::Open) || b.veiled();
                let p = sys::pointer();
                let moved = p != (x, m.bottom - 30);
                println!("{} dpi at {}: away {away} ms, {}, not fully open for about {} ms{}", b.dpi, m.left, if left { "CLOSED" } else { "open" }, off * 2, if moved { format!(", but somebody moved the pointer to {p:?} by {} ms", t.elapsed().as_millis()) } else { String::new() });
                bad += (left && !moved) as u32;
            }
        }
        stop();
        go(old.0, old.1);
        assert_eq!(bad, 0);
    }

    /// The Start key opens it too: never to be seen in the wrong size. Presses the key twice.
    #[test]
    #[ignore]
    fn real_start_key() {
        use windows::Win32::UI::Input::KeyboardAndMouse::*;
        sys::real_pixels();
        let b = Bar::all(&[])[0];
        let press = || unsafe {
            let n = std::mem::size_of::<INPUT>() as i32;
            let one = |flags| INPUT { r#type: INPUT_KEYBOARD, Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: VK_LWIN, dwFlags: flags, ..Default::default() } } };
            SendInput(&[one(KEYEVENTF_EXTENDEDKEY)], n);
            std::thread::sleep(Duration::from_millis(70));
            SendInput(&[one(KEYEVENTF_EXTENDEDKEY | KEYEVENTF_KEYUP)], n);
        };
        let old = sys::pointer();
        own_window(b.screen);
        go(b.screen.right / 2, 300);
        apply(&TaskbarCfg::default());
        start();
        std::thread::sleep(Duration::from_millis(1500));
        press();
        let (t, mut last, mut wrong, mut shown) = (Instant::now(), None, 0, None);
        while t.elapsed() < Duration::from_millis(1800) {
            let now = (b.place(), b.veiled(), unsafe { GetDpiForWindow(b.h) });
            if last != Some(now) {
                println!("{:4} ms {now:?}", t.elapsed().as_millis());
                last = Some(now);
            }
            if now.0 == Some(Place::Open) && !now.1 {
                shown = shown.or(Some(t.elapsed().as_millis()));
                wrong += (now.2 != b.dpi) as u32;
            }
            std::thread::sleep(Duration::from_millis(1));
        }
        press();
        let gone = until(3000, || b.place() == Some(Place::Hidden)).is_some();
        stop();
        go(old.0, old.1);
        println!("shown after {shown:?} ms, in the wrong size {wrong} times, hidden again: {gone}");
        assert!(shown.is_some() && wrong == 0 && gone);
    }

    /// What watching costs, with the pointer where it is.
    #[test]
    #[ignore]
    fn real_cost() {
        use windows::Win32::System::Threading::*;
        sys::real_pixels();
        let used = || unsafe {
            let (mut a, mut b, mut k, mut u) = Default::default();
            GetProcessTimes(GetCurrentProcess(), &mut a, &mut b, &mut k, &mut u).unwrap();
            let n = |f: FILETIME| (f.dwHighDateTime as u64) << 32 | f.dwLowDateTime as u64;
            (n(k) + n(u)) as f64 / 1e7
        };
        apply(&TaskbarCfg::default());
        start();
        let (t, was) = (Instant::now(), used());
        std::thread::sleep(Duration::from_secs(6));
        let share = (used() - was) / t.elapsed().as_secs_f64() * 100.0;
        stop();
        println!("{} taskbars, pointer at {:?}: {share:.2} % of one core", Bar::all(&[]).len(), sys::pointer());
        assert!(share < 4.0);
    }
}
