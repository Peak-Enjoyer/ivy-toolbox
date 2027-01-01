//! Taskbar Fix: a taskbar that hides by itself opens as soon as the pointer is near the bottom
//! of the main monitor, not only on its very last line, which is easy to miss when another
//! monitor is right below.
//!
//! It also takes away the jump after opening. A hidden taskbar hangs below the edge, so on the
//! monitor below. If that one has another scaling, Windows draws the taskbar in that size, and
//! draws it anew in the right size once it is up, in plain sight. Here it opens unseen, already
//! while the pointer comes near, and is shown when Windows is done with it.
//!
//! One thread looks where the pointer is. `step` decides, `Bar` does.
use crate::sys;
use serde::{Deserialize, Serialize};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering::Relaxed};
use std::time::{Duration, Instant};
use windows::core::w;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::UI::HiDpi::{GetDpiForMonitor, GetDpiForWindow, MDT_EFFECTIVE_DPI};
use windows::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_LWIN, VK_RWIN};
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;

/// Smallest and biggest distance from the bottom, in pixels
pub const REACH: (u32, u32) = (2, 150);

#[derive(Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct TaskbarCfg {
    pub on: bool,
    /// So many pixels from the bottom the taskbar opens.
    pub reach: u32,
    /// Show it only once Windows has drawn it in the right size.
    pub steady: bool,
}
impl Default for TaskbarCfg {
    fn default() -> Self {
        TaskbarCfg { on: true, reach: 10, steady: true }
    }
}
impl TaskbarCfg {
    pub fn tidy(&mut self) {
        self.reach = self.reach.clamp(REACH.0, REACH.1);
    }
}

static ON: AtomicBool = AtomicBool::new(false);
static STEADY: AtomicBool = AtomicBool::new(true);
static REACHES: AtomicU32 = AtomicU32::new(10);
static QUIT: AtomicBool = AtomicBool::new(false);

pub fn apply(c: &TaskbarCfg) {
    REACHES.store(c.reach.clamp(REACH.0, REACH.1), Relaxed);
    STEADY.store(c.steady, Relaxed);
    ON.store(c.on, Relaxed);
}

/// What the page needs to know: does Windows hide the taskbar at all?
pub fn about() -> serde_json::Value {
    serde_json::json!({ "hides": hides(), "least": REACH.0, "most": REACH.1 })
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
/// Windows closes a used taskbar by itself. If not, this does.
const FORGOTTEN: u64 = 1500;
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
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum State {
    /// Windows does as it likes
    Rest,
    /// open, but not to be seen
    Ready { since: u64, wish: Option<u64>, forced: bool, near: u64 },
    Shown { used: bool, needed: u64 },
    /// on its way down, not to be seen
    Closing { since: u64 },
    Sulk { since: u64 },
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Do {
    Veil,
    Unveil,
    Open,
    Close,
}

/// `armed`: the pointer was away from the bottom since the taskbar was last shown.
fn step(s: State, v: &Seen, armed: bool) -> (State, &'static [Do]) {
    use Do::*;
    let ready = |wish, forced| State::Ready { since: v.now, wish, forced, near: v.now };
    match s {
        // Windows opens it by itself, for the Start menu or a program that calls. That goes over a game too.
        State::Rest if v.rising && v.jumpy => (ready(None, true), &[Veil, Open]),
        State::Rest if v.key && v.place == Place::Hidden && v.jumpy => (ready(None, false), &[Veil, Open]),
        State::Rest if v.barred || v.place == Place::Open => (s, &[]),
        State::Rest if v.reached && armed => {
            if v.jumpy {
                (ready(Some(v.now), false), &[Veil, Open])
            } else {
                (State::Shown { used: false, needed: v.now }, &[Open])
            }
        }
        State::Rest if v.place == Place::Hidden && v.near && !v.held && v.jumpy => (ready(None, false), &[Veil, Open]),
        State::Rest => (s, &[]),

        State::Ready { since, .. } if v.place != Place::Open && v.now - since > 200 => (State::Sulk { since: v.now }, &[Unveil]),
        // The Start menu needs a moment to come to the front after its key.
        State::Ready { forced: false, near, .. } if v.barred && !v.key && v.now - near >= WISH => (State::Closing { since: v.now }, &[Close]),
        State::Ready { since, wish, forced, near } => {
            let fresh = wish.is_some_and(|w| v.now - w < WISH);
            let wish = if v.shell || !v.barred && (v.reached && armed || fresh && v.on_bar) { Some(v.now) } else { wish };
            let wanted = forced || wish.is_some_and(|w| v.now - w < WISH);
            let near = if v.near && !v.barred || v.key || wanted { v.now } else { near };
            if wanted && v.now - since >= SETTLE {
                (State::Shown { used: false, needed: v.now }, &[Unveil])
            } else if v.now - near >= PATIENCE {
                (State::Closing { since: v.now }, &[Close])
            } else {
                (State::Ready { since, wish, forced, near }, &[])
            }
        }

        State::Shown { .. } if v.place == Place::Hidden => (State::Rest, &[]),
        State::Shown { used, needed } => {
            let used = used || v.on_bar;
            let needed = if v.on_bar || v.reached || v.shell || v.held || v.place != Place::Open { v.now } else { needed };
            if v.now - needed >= if used { FORGOTTEN } else { LINGER } {
                (State::Rest, &[Close])
            } else {
                (State::Shown { used, needed }, &[])
            }
        }

        // Below the edge nobody sees it, so the veil can go.
        State::Closing { since } if v.place == Place::Hidden && v.now - since > 50 => (State::Rest, &[Unveil]),
        State::Closing { .. } if !v.barred && (v.shell || v.reached && armed) => (ready(Some(v.now), false), &[Open]),
        State::Closing { since } if v.now - since > 2500 => (State::Rest, &[Unveil]),
        State::Closing { .. } => (s, &[]),

        State::Sulk { since } if v.now - since > SULK => (State::Rest, &[]),
        State::Sulk { .. } => (s, &[]),
    }
}

/// The taskbar of the main monitor.
struct Bar(HWND);

/// Windows keeps the taskbar behind the other windows while something is full screen on its
/// monitor, even when that is covered by now. Brought to the front here, it goes back later.
static RAISED: AtomicBool = AtomicBool::new(false);

/// How Explorer tells its own taskbar to open (1, with the monitor) or close (0). Not in
/// Microsoft's papers, but the same since Windows 10.
const TELL: u32 = 0x05D1;

impl Bar {
    fn find() -> Option<Bar> {
        unsafe { FindWindowW(w!("Shell_TrayWnd"), None).ok().filter(|h| !h.is_invalid()).map(Bar) }
    }

    fn rect(&self) -> Option<RECT> {
        let mut r = RECT::default();
        unsafe { GetWindowRect(self.0, &mut r).ok().map(|_| r) }
    }

    fn style(&self) -> u32 {
        unsafe { GetWindowLongPtrW(self.0, GWL_EXSTYLE) as u32 }
    }

    fn set_style(&self, s: u32) {
        if s != self.style() {
            unsafe { SetWindowLongPtrW(self.0, GWL_EXSTYLE, s as isize) };
        }
    }

    fn layer(&self, after: HWND) {
        let _ = unsafe { SetWindowPos(self.0, Some(after), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE) };
    }

    fn act(&self, d: Do) {
        unsafe {
            match d {
                Do::Veil => {
                    // Clicks go through to what is behind it.
                    self.set_style(self.style() | WS_EX_LAYERED.0 | WS_EX_TRANSPARENT.0);
                    let _ = SetLayeredWindowAttributes(self.0, COLORREF(0), 0, LWA_ALPHA);
                }
                Do::Unveil => {
                    let _ = SetLayeredWindowAttributes(self.0, COLORREF(0), 255, LWA_ALPHA);
                    self.set_style(self.style() & !(WS_EX_LAYERED.0 | WS_EX_TRANSPARENT.0));
                }
                Do::Open => {
                    if self.style() & WS_EX_TOPMOST.0 == 0 {
                        self.layer(HWND_TOPMOST);
                        RAISED.store(true, Relaxed);
                    }
                    let main = MonitorFromPoint(POINT::default(), MONITOR_DEFAULTTOPRIMARY);
                    let _ = PostMessageW(Some(self.0), TELL, WPARAM(1), LPARAM(main.0 as isize));
                }
                Do::Close => {
                    let _ = PostMessageW(Some(self.0), TELL, WPARAM(0), LPARAM(0));
                }
            }
        }
    }

    fn veiled(&self) -> bool {
        let (mut alpha, mut how) = (255u8, LAYERED_WINDOW_ATTRIBUTES_FLAGS(0));
        self.style() & WS_EX_LAYERED.0 != 0 && unsafe { GetLayeredWindowAttributes(self.0, None, Some(&mut alpha), Some(&mut how)).is_ok() } && how.contains(LWA_ALPHA) && alpha == 0
    }

    /// Whatever happened, nobody is left without a taskbar.
    fn free(&self) {
        if self.veiled() {
            self.act(Do::Unveil);
            self.act(Do::Close);
        }
    }
}

/// Is Windows set to hide the taskbar?
fn hides() -> bool {
    let mut d = APPBARDATA { cbSize: std::mem::size_of::<APPBARDATA>() as u32, ..Default::default() };
    unsafe { SHAppBarMessage(ABM_GETSTATE, &mut d) as u32 & ABS_AUTOHIDE != 0 }
}

fn main_dpi() -> u32 {
    let (mut x, mut y) = (96, 96);
    unsafe {
        let _ = GetDpiForMonitor(MonitorFromPoint(POINT::default(), MONITOR_DEFAULTTOPRIMARY), MDT_EFFECTIVE_DPI, &mut x, &mut y);
    }
    x
}

/// Where the taskbar is, if it lies at the bottom of the main monitor.
fn place(r: &RECT, m: &RECT) -> Option<Place> {
    let tall = r.bottom - r.top;
    if r.right - r.left < (m.right - m.left) / 2 || tall <= 0 || tall > (m.bottom - m.top) / 4 || r.top < m.bottom - tall - 2 {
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
    ["Shell_TrayWnd", "Windows.UI.Core.CoreWindow", "XamlExplorerHostIslandWindow", "TopLevelWindowForOverflowXamlIsland", "NotifyIconOverflowWindow", "Xaml_WindowedPopupClass", "TaskListThumbnailWnd", "ControlCenterWindow", "#32768"].contains(&class)
}

fn class_of(h: HWND) -> String {
    let mut name = [0u16; 64];
    let n = unsafe { GetClassNameW(h, &mut name) } as usize;
    String::from_utf16_lossy(&name[..n])
}

/// Is a part of the taskbar in use, in front or under the pointer?
fn shell_busy(p: POINT, bar: HWND) -> bool {
    unsafe {
        let (front, under) = (GetForegroundWindow(), GetAncestor(WindowFromPoint(p), GA_ROOT));
        front != bar && of_shell(&class_of(front)) || under != bar && of_shell(&class_of(under))
    }
}

/// Is the window under the pointer full screen? It need not be the one in use, with more than
/// one monitor.
fn covers(p: POINT, m: &RECT) -> bool {
    unsafe {
        let h = GetAncestor(WindowFromPoint(p), GA_ROOT);
        let mut r = RECT::default();
        let framed = GetWindowLongPtrW(h, GWL_STYLE) as u32 & WS_CAPTION.0 == WS_CAPTION.0;
        let class = class_of(h);
        !framed && !of_shell(&class) && !["Progman", "WorkerW", "IvyLightSide"].contains(&class.as_str()) && GetWindowRect(h, &mut r).is_ok() && r.left <= m.left && r.top <= m.top && r.right >= m.right && r.bottom >= m.bottom
    }
}

fn run() {
    let begin = Instant::now();
    let (mut state, mut armed, mut before) = (State::Rest, true, None);
    let (mut asked, mut hiding, mut dpi) = (None::<Instant>, false, 96);
    // While hidden it had the size of another monitor. Windows changes that within a
    // millisecond of opening it, so it has to be known before.
    let mut sunk = false;
    if let Some(b) = Bar::find() {
        // Left unseen by a program that was ended in the middle of it.
        b.free();
    }
    while !QUIT.load(Relaxed) {
        // Both change only when somebody changes the settings of Windows.
        if asked.is_none_or(|t| t.elapsed() > Duration::from_secs(2)) {
            (hiding, dpi, asked) = (hides(), main_dpi(), Some(Instant::now()));
        }
        let m = sys::main_screen();
        let found = Bar::find().and_then(|b| b.rect().and_then(|r| place(&r, &m)).map(|p| (b, p)));
        let Some((bar, at)) = found.filter(|_| ON.load(Relaxed) && hiding) else {
            if state != State::Rest {
                if let Some(b) = Bar::find() {
                    b.free();
                }
                state = State::Rest;
            }
            before = None;
            std::thread::sleep(Duration::from_millis(200));
            continue;
        };
        let (x, y) = sys::pointer();
        let inside = x >= m.left && x < m.right && y >= m.top && y < m.bottom;
        let up = m.bottom - y;
        let held = sys::mouse_buttons().contains(&true);
        // Selecting text down there must not call it, carrying a file to it may.
        let reach = if held { REACH.0 } else { REACHES.load(Relaxed) } as i32;
        let key = unsafe { GetAsyncKeyState(VK_LWIN.0 as i32) < 0 || GetAsyncKeyState(VK_RWIN.0 as i32) < 0 };
        let near = inside && up as f32 <= (m.bottom - m.top) as f32 * NEAR;
        let other = unsafe { GetDpiForWindow(bar.0) } != dpi;
        if at == Place::Hidden {
            sunk = other;
        }
        let rising = before == Some(Place::Hidden) && at != Place::Hidden;
        let calm = state == State::Rest && !near && !key && at != Place::Moving && before == Some(at);
        let r = bar.rect().unwrap_or_default();
        let v = Seen {
            now: begin.elapsed().as_millis() as u64,
            place: at,
            rising,
            near,
            key,
            reached: inside && up <= reach,
            on_bar: inside && up <= r.bottom - r.top,
            shell: !calm && shell_busy(POINT { x, y }, bar.0),
            held,
            barred: !calm && (sys::full_screen_on(&m) || inside && covers(POINT { x, y }, &m)),
            jumpy: STEADY.load(Relaxed) && (other || rising && sunk),
        };
        before = Some(at);
        if state == State::Rest && at == Place::Hidden && RAISED.swap(false, Relaxed) {
            bar.layer(HWND_NOTOPMOST);
        }
        if !v.reached {
            armed = true;
        }
        let (next, todo) = step(state, &v, armed);
        for d in todo {
            bar.act(*d);
        }
        if matches!(next, State::Shown { .. }) {
            armed = false;
        }
        state = next;
        std::thread::sleep(Duration::from_millis(if near || state != State::Rest { 5 } else { 10 }));
    }
    if let Some(b) = Bar::find() {
        b.free();
    }
}

pub fn start() {
    QUIT.store(false, Relaxed);
    std::thread::Builder::new().name("taskbar".into()).spawn(run).unwrap();
}

/// Before the program ends. It does not wait for the thread, so the taskbar is set free here too.
pub fn stop() {
    QUIT.store(true, Relaxed);
    std::thread::sleep(Duration::from_millis(15));
    if let Some(b) = Bar::find() {
        b.free();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const SCREEN: RECT = RECT { left: 0, top: 0, right: 3440, bottom: 1440 };
    fn seen(now: u64, place: Place) -> Seen {
        Seen { now, place, rising: false, near: false, key: false, reached: false, on_bar: false, shell: false, held: false, barred: false, jumpy: true }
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
        assert_eq!(d, [Do::Unveil]);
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
        assert_eq!(step(s, &at(1000 + SETTLE, Place::Open), true).1, [Do::Unveil]);
    }

    #[test]
    fn passing_through_to_the_monitor_below_shows_nothing() {
        let (mut s, _) = step(State::Rest, &Seen { near: true, reached: true, ..seen(1000, Place::Hidden) }, true);
        let mut closed = false;
        for t in (1005..4000).step_by(5) {
            let (n, d) = step(s, &seen(t, if closed { Place::Hidden } else { Place::Open }), true);
            assert!(!d.contains(&Do::Unveil) || closed, "seen at {t}");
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
        assert!(!step(State::Rest, &v, false).1.contains(&Do::Unveil));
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
        assert_eq!(step(s, &Seen { shell: true, ..seen(1000 + SETTLE, Place::Open) }, true).1, [Do::Unveil]);
        // Another shortcut with that key: it goes again unseen.
        let (s, _) = step(State::Rest, &Seen { key: true, ..seen(1000, Place::Hidden) }, true);
        assert_eq!(step(s, &seen(1000 + PATIENCE, Place::Open), true).1, [Do::Close]);
    }

    #[test]
    fn the_start_menu_brings_it_without_a_jump() {
        let (s, d) = step(State::Rest, &Seen { rising: true, ..seen(1000, Place::Moving) }, true);
        assert_eq!(d, [Do::Veil, Do::Open]);
        assert_eq!(step(s, &seen(1000 + SETTLE, Place::Open), true).1, [Do::Unveil]);
    }

    #[test]
    fn goes_again_when_nobody_uses_it() {
        let shown = State::Shown { used: false, needed: 1000 };
        assert!(step(shown, &seen(1000 + LINGER - 1, Place::Open), true).1.is_empty());
        assert_eq!(step(shown, &seen(1000 + LINGER, Place::Open), true).1, [Do::Close]);
        // Not while its menu is open.
        assert!(step(shown, &Seen { shell: true, ..seen(9000, Place::Open) }, true).1.is_empty());
    }

    #[test]
    fn gives_up_when_windows_does_not_listen() {
        let (s, _) = step(State::Rest, &Seen { near: true, ..seen(1000, Place::Hidden) }, true);
        let (s, d) = step(s, &Seen { near: true, ..seen(1201, Place::Hidden) }, true);
        assert_eq!(d, [Do::Unveil]);
        assert!(step(s, &Seen { near: true, reached: true, ..seen(3000, Place::Hidden) }, true).1.is_empty());
    }

    #[test]
    fn settings_stay_in_bounds() {
        let mut c: TaskbarCfg = serde_json::from_str(r#"{"reach":9000}"#).unwrap();
        c.tidy();
        assert!(c.on && c.steady && c.reach == REACH.1);
    }

    /// A maximized window in front on the main monitor, so nothing full screen is in the way.
    /// It goes away with the test.
    fn own_window() {
        use windows::Win32::UI::Input::KeyboardAndMouse::*;
        std::thread::spawn(|| unsafe {
            let h = CreateWindowExW(WS_EX_TOPMOST, w!("STATIC"), w!("Taskbar Fix test"), WS_OVERLAPPEDWINDOW | WS_VISIBLE | WS_MAXIMIZE, 0, 0, 900, 600, None, None, None, None).unwrap();
            let _ = SetForegroundWindow(h);
            OWN.store(h.0 as isize, Relaxed);
            let mut m = MSG::default();
            while GetMessageW(&mut m, None, 0, 0).as_bool() {
                DispatchMessageW(&m);
            }
        });
        std::thread::sleep(Duration::from_millis(300));
        // Windows lets a program come to the front only after a click on it.
        unsafe {
            let _ = SetCursorPos(900, 10);
            let one = |flags| INPUT { r#type: INPUT_MOUSE, Anonymous: INPUT_0 { mi: MOUSEINPUT { dwFlags: flags, ..Default::default() } } };
            SendInput(&[one(MOUSEEVENTF_LEFTDOWN), one(MOUSEEVENTF_LEFTUP)], std::mem::size_of::<INPUT>() as i32);
        }
        std::thread::sleep(Duration::from_millis(300));
        // In front of the other windows, but not of the taskbar.
        unsafe {
            let _ = SetWindowPos(HWND(OWN.load(Relaxed) as *mut _), Some(HWND_NOTOPMOST), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE);
        }
        std::thread::sleep(Duration::from_millis(700));
        println!("in front: {}, taskbar on top: {}", class_of(unsafe { GetForegroundWindow() }), Bar::find().unwrap().style() & WS_EX_TOPMOST.0 != 0);
    }
    static OWN: std::sync::atomic::AtomicIsize = std::sync::atomic::AtomicIsize::new(0);

    /// On the real taskbar. It takes the pointer for about twenty seconds:
    /// cargo test --lib real_taskbar -- --ignored --nocapture
    #[test]
    #[ignore]
    fn real_taskbar() {
        sys::real_pixels();
        assert!(hides(), "Windows is not set to hide the taskbar");
        let b = Bar::find().unwrap();
        let m = sys::main_screen();
        let go = |x: i32, y: i32| unsafe {
            let _ = SetCursorPos(x, y);
        };
        let wait = |ms| std::thread::sleep(Duration::from_millis(ms));
        let open = || place(&b.rect().unwrap(), &m) == Some(Place::Open) && !b.veiled();
        let until = |want: bool, ms: u64| {
            let t = Instant::now();
            while t.elapsed() < Duration::from_millis(ms) {
                if open() == want {
                    return Some(t.elapsed().as_millis());
                }
                wait(2);
            }
            None
        };
        let old = sys::pointer();
        own_window();
        apply(&TaskbarCfg::default());
        start();
        let (x, begin) = (m.right / 2, Instant::now());
        let mut bad = vec![];
        let mut check = |what: &str, good: bool, more: String| {
            println!("{:5} ms {} {what} {more}", begin.elapsed().as_millis(), if good { "ok  " } else { "FAIL" });
            if !good {
                bad.push(what.to_string());
            }
        };
        go(x, 300);
        let t = until(false, 4000);
        check("starts hidden", t.is_some(), String::new());
        wait(900);
        go(x, m.bottom - 60);
        wait(600);
        check("60 pixels up: not shown", !open(), format!("(unseen and ready: {})", b.veiled()));
        let under = unsafe { class_of(GetAncestor(WindowFromPoint(POINT { x, y: m.bottom - 20 }), GA_ROOT)) };
        check("clicks go through while unseen", under != "Shell_TrayWnd", format!("({under})"));
        go(x, m.bottom - 9);
        let t = until(true, 1500);
        check("9 pixels up: shown", t.is_some(), format!("after {t:?} ms"));
        let width = unsafe { GetDpiForWindow(b.0) };
        check("in the size of the main monitor", width == main_dpi(), format!("({width} dpi)"));
        go(x, 300);
        let t = until(false, 5000);
        check("goes when the pointer leaves", t.is_some(), format!("after {t:?} ms"));
        wait(900);
        go(x, m.bottom - 9);
        let t = until(true, 1500);
        check("straight to the bottom: shown", t.is_some(), format!("after {t:?} ms"));
        go(x, 300);
        until(false, 5000);
        wait(900);
        go(x, m.bottom - 5);
        wait(40);
        go(x, m.bottom + 300);
        let t = until(true, 1200);
        check("on the way to the monitor below: not shown", t.is_none(), format!("{t:?}"));
        wait(900);
        stop();
        wait(700);
        check("nothing left behind", !b.veiled() && b.style() & (WS_EX_LAYERED.0 | WS_EX_TRANSPARENT.0) == 0, format!("(style {:#x})", b.style()));
        go(old.0, old.1);
        assert!(bad.is_empty(), "{bad:?}");
    }

    /// What watching costs: cargo test --lib real_cost -- --ignored --nocapture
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
        println!("pointer at {:?}: {share:.2} % of one core", sys::pointer());
        assert!(share < 3.0);
    }

    /// The Start key opens it too: never to be seen in the wrong size. Presses the key twice.
    #[test]
    #[ignore]
    fn real_start_key() {
        use windows::Win32::UI::Input::KeyboardAndMouse::*;
        sys::real_pixels();
        let (b, m, right) = (Bar::find().unwrap(), sys::main_screen(), main_dpi());
        let press = || unsafe {
            let n = std::mem::size_of::<INPUT>() as i32;
            let one = |flags| INPUT { r#type: INPUT_KEYBOARD, Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: VK_LWIN, dwFlags: flags, ..Default::default() } } };
            SendInput(&[one(KEYEVENTF_EXTENDEDKEY)], n);
            std::thread::sleep(Duration::from_millis(70));
            SendInput(&[one(KEYEVENTF_EXTENDEDKEY | KEYEVENTF_KEYUP)], n);
        };
        let old = sys::pointer();
        own_window();
        unsafe { let _ = SetCursorPos(m.right / 2, 300); }
        apply(&TaskbarCfg::default());
        start();
        std::thread::sleep(Duration::from_millis(1500));
        press();
        let (t, mut last, mut wrong, mut shown) = (Instant::now(), None, 0, None);
        while t.elapsed() < Duration::from_millis(1500) {
            let now = (place(&b.rect().unwrap(), &m), b.veiled(), unsafe { GetDpiForWindow(b.0) });
            if last != Some(now) {
                println!("{:4} ms {now:?}", t.elapsed().as_millis());
                last = Some(now);
            }
            if now.0 == Some(Place::Open) && !now.1 {
                shown = shown.or(Some(t.elapsed().as_millis()));
                wrong += (now.2 != right) as u32;
            }
            std::thread::sleep(Duration::from_millis(1));
        }
        press();
        std::thread::sleep(Duration::from_millis(1800));
        let gone = place(&b.rect().unwrap(), &m) == Some(Place::Hidden);
        stop();
        unsafe { let _ = SetCursorPos(old.0, old.1); }
        println!("shown after {shown:?} ms, in the wrong size {wrong} times, hidden again: {gone}");
        assert!(shown.is_some() && wrong == 0 && gone);
    }
}
