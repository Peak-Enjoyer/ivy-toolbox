//! IVY AI: the real Claude app, laid into the window of IVY Toolbox.
//!
//! Only the place of Claude's window is changed. Nothing in it is read, nothing is typed into it, and nothing about it is
//! kept: chats, account and sign-in stay between Claude and its user.
//!
//! Unlike the phone in `dock.rs`, Claude's window does not belong to ours. Windows destroys a window that does together with its
//! owner, so a crash here would take running chats along. Both are kept together by hand instead: when one
//! comes to the front, the other one comes right along.
use crate::dock::{above_at, aside, between, fills, glide, snap, frame_of, on_screen, rect_of};
use serde::{Deserialize, Serialize};
use std::cell::RefCell;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering::Relaxed};
use std::sync::Mutex;
use std::time::{Duration, Instant};
use windows::core::{w, BOOL, HSTRING, PCWSTR};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Dwm::*;
use windows::Win32::Graphics::Gdi::{MonitorFromRect, MONITOR_DEFAULTTONULL};
use windows::Win32::System::Com::{CoInitializeEx, COINIT_APARTMENTTHREADED};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::{GetCurrentProcessId, OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION};
use windows::Win32::UI::Accessibility::{SetWinEventHook, UnhookWinEvent, HWINEVENTHOOK};
use windows::Win32::UI::Shell::{DefSubclassProc, SetWindowSubclass, ShellExecuteW};
use windows::Win32::UI::WindowsAndMessaging::*;

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct AiCfg {
    /// Claude's window belongs into the page; otherwise it floats as usual
    pub inside: bool,
    /// opening the page opens Claude, too
    pub start: bool,
    /// it wears our theme and glass meanwhile, see wear.rs
    pub dress: bool,
}

impl Default for AiCfg {
    fn default() -> Self {
        AiCfg { inside: false, start: true, dress: false }
    }
}

/// What the page shows.
#[derive(Clone, Default, PartialEq, Debug, Serialize)]
pub struct State {
    /// "missing" (not installed), "closed", "starting", "out" (floats) or "in"
    pub step: &'static str,
    /// the place is too small: Claude needs this many pixels
    pub need: Option<[i32; 2]>,
    /// its user holds it over our window: let go, and it snaps in
    pub over: bool,
    /// how often it snapped in
    pub landed: u32,
}

pub enum News {
    State(State),
    /// the user pulled it out of our window, or made it big
    Left,
    /// and dropped it over ours: it belongs in here
    Came,
    /// the user asked for Claude elsewhere, such as at its icon beside the clock, while its page here is not open
    Called,
}

#[derive(Clone)]
struct Wish {
    home: isize,
    slot: Option<[i32; 4]>,
    inside: bool,
    /// the page is open
    look: bool,
    /// no flying, for people who like it still
    calm: bool,
}

static WISH: Mutex<Wish> = Mutex::new(Wish { home: 0, slot: None, inside: false, look: false, calm: false });
/// The worker's own window, which takes its orders.
static WORKER: AtomicIsize = AtomicIsize::new(0);
/// Claude's window while it is to be seen in ours.
static SHOWN: AtomicIsize = AtomicIsize::new(0);
/// It is in our care: in the page, or hidden because another page is open.
static HELD: AtomicBool = AtomicBool::new(false);

const WM_TEND: u32 = WM_APP + 1;
const WM_OPEN: u32 = WM_APP + 2;
const WM_RIDE: u32 = WM_APP + 3;
const WM_FRONT: u32 = WM_APP + 4;
const WM_CALLED: u32 = WM_APP + 5;
const WM_HELD: u32 = WM_APP + 6;
const WM_GRAB: u32 = WM_APP + 7;

/// How long opening Claude may take before the page stops waiting.
const PATIENCE: Duration = Duration::from_secs(40);
const PACKAGE: &str = "Claude_pzs8sxrjxfjjc";

fn post(m: u32, w: usize) {
    post_about(m, w, 0);
}

fn post_about(m: u32, w: usize, l: isize) {
    let h = WORKER.load(Relaxed);
    if h != 0 {
        unsafe {
            let _ = PostMessageW(Some(HWND(h as *mut _)), m, WPARAM(w), LPARAM(l));
        }
    }
}

// ---- what the rest of the program says

/// The place for Claude in this window, in real pixels. Nothing while something else is to be seen there.
pub fn slot(home: isize, slot: Option<[i32; 4]>, calm: bool) {
    {
        let mut w = WISH.lock().unwrap();
        (w.home, w.slot, w.calm) = (home, slot, calm);
    }
    post(WM_TEND, 0);
}

pub fn inside(v: bool) {
    WISH.lock().unwrap().inside = v;
    post(WM_TEND, 0);
}

/// The page is opened or left.
pub fn look(v: bool, open: bool) {
    let was = {
        let mut w = WISH.lock().unwrap();
        if !v {
            w.slot = None;
        }
        std::mem::replace(&mut w.look, v)
    };
    post(WM_TEND, 0);
    if v && !was && open {
        post(WM_OPEN, 0);
    }
}

/// Opens Claude, or brings it to the front.
pub fn open() {
    post(WM_OPEN, 1);
}

/// Our window closes: Claude goes back to where it was. Waits for that, as the program may end right after.
pub fn let_go() {
    {
        let mut w = WISH.lock().unwrap();
        (w.home, w.slot, w.look) = (0, None, false);
    }
    post(WM_TEND, 0);
    let start = Instant::now();
    while HELD.load(Relaxed) && start.elapsed() < Duration::from_millis(700) {
        std::thread::sleep(Duration::from_millis(4));
    }
}

/// Our window comes to the front with Claude before it, in the same step, so it never covers Claude for a moment.
/// To be called by the thread the window belongs to. From now on Claude can be dropped on it, too.
pub fn mind(home: isize) {
    WISH.lock().unwrap().home = home;
    unsafe {
        let _ = SetWindowSubclass(HWND(home as *mut _), Some(together), 1, 0);
    }
}

unsafe extern "system" fn together(h: HWND, m: u32, wp: WPARAM, lp: LPARAM, _: usize, _: usize) -> LRESULT {
    if m == WM_WINDOWPOSCHANGING {
        let (g, p) = (HWND(SHOWN.load(Relaxed) as *mut _), &mut *(lp.0 as *mut WINDOWPOS));
        let after = p.hwndInsertAfter;
        if !g.is_invalid() && !p.flags.contains(SWP_NOZORDER) && after != g {
            if after != HWND_TOPMOST && after != HWND_NOTOPMOST && !IsHungAppWindow(g).as_bool() {
                // Claude goes to where ours was about to go, and ours right behind it. Windows names the window in front of that
                // place, often one that always stays on top. Exactly there is right: HWND_TOP is refused to programs in the background.
                let _ = SetWindowPos(g, Some(after), 0, 0, 0, 0, STAY);
                p.hwndInsertAfter = g;
            }
        }
    }
    let r = DefSubclassProc(h, m, wp, lp);
    // Pinned or let go: Claude does the same.
    if m == WM_WINDOWPOSCHANGED {
        let g = HWND(SHOWN.load(Relaxed) as *mut _);
        if !g.is_invalid() && topmost(g) != topmost(h) {
            post(WM_FRONT, 0);
        }
    }
    r
}

// ---- finding and opening Claude

/// Claude as it comes from Microsoft's kind of package, or from its older installer.
fn installed() -> Option<HSTRING> {
    let local = PathBuf::from(std::env::var_os("LOCALAPPDATA")?);
    let old = local.join("AnthropicClaude").join("claude.exe");
    if local.join("Packages").join(PACKAGE).is_dir() {
        Some(HSTRING::from(format!("shell:AppsFolder\\{PACKAGE}!Claude")))
    } else {
        old.is_file().then(|| HSTRING::from(old.as_os_str()))
    }
}

/// Is this program the Claude app? Claude Code in a terminal is called claude.exe as well.
fn is_claude(path: &str) -> bool {
    let p = path.to_ascii_lowercase();
    p.ends_with("\\claude.exe") && (p.contains("\\windowsapps\\claude_") || p.contains("\\anthropicclaude\\"))
}

#[cfg(test)]
static STAND_IN: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

fn right_one(pid: u32) -> bool {
    #[cfg(test)]
    if STAND_IN.load(Relaxed) != 0 {
        return pid == STAND_IN.load(Relaxed);
    }
    unsafe {
        let Ok(p) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else { return false };
        let (mut b, mut n) = ([0u16; 600], 600u32);
        let ok = QueryFullProcessImageNameW(p, PROCESS_NAME_WIN32, windows::core::PWSTR(b.as_mut_ptr()), &mut n).is_ok();
        let _ = CloseHandle(p);
        ok && is_claude(&String::from_utf16_lossy(&b[..n as usize]))
    }
}

/// Is this Claude's main window?
unsafe fn is_main(h: HWND) -> bool {
    let (style, ex) = (GetWindowLongW(h, GWL_STYLE) as u32, GetWindowLongW(h, GWL_EXSTYLE) as u32);
    // Its main window has edges to pull at and no owner. Little helpers and hints do not.
    if !IsWindowVisible(h).as_bool() || style & WS_THICKFRAME.0 == 0 || ex & WS_EX_TOOLWINDOW.0 != 0 || GetWindow(h, GW_OWNER).is_ok_and(|o| !o.is_invalid()) {
        return false;
    }
    let (mut name, mut pid) = ([0u16; 32], 0);
    let n = GetClassNameW(h, &mut name) as usize;
    GetWindowThreadProcessId(h, Some(&mut pid));
    String::from_utf16_lossy(&name[..n]) == "Chrome_WidgetWin_1" && right_one(pid)
}

unsafe extern "system" fn seek(h: HWND, out: LPARAM) -> BOOL {
    if !is_main(h) {
        return TRUE;
    }
    *(out.0 as *mut HWND) = h;
    FALSE
}

fn find() -> Option<HWND> {
    let mut h = HWND::default();
    unsafe {
        let _ = EnumWindows(Some(seek), LPARAM(&mut h as *mut _ as isize));
    }
    (!h.is_invalid()).then_some(h)
}

// ---- the worker

struct Guest {
    h: HWND,
    hooks: Vec<HWINEVENTHOOK>,
    /// it lies in our window, or waits hidden until its page is open again
    docked: bool,
    /// we hid it, not its user
    hidden: bool,
    /// where it was before, and if it was maximized
    back: RECT,
    big: bool,
    /// its user moves it or pulls at its edges: where it was at the start
    hand: Option<RECT>,
    /// the smallest it can be
    least: (i32, i32),
    /// the place it was sent to last, and how often in this second
    sent: (RECT, u32, Instant),
}

/// Claude's window in its user's hand.
struct Drag {
    h: HWND,
    /// where it was when it was taken
    start: RECT,
    /// where it shall go when it is pulled out again one day
    from: RECT,
}

struct Work {
    win: HWND,
    guest: Option<Guest>,
    tell: Box<dyn Fn(News)>,
    now: State,
    drag: Option<Drag>,
    /// it was let go over our window, and flies to its place as soon as that is known
    came: Option<RECT>,
    said: Option<State>,
    starting: Option<Instant>,
    /// shown by its user while the page is not open yet
    called: Option<Instant>,
    /// our window is being moved: Windows paints Claude's picture into it meanwhile
    ride: Option<isize>,
    /// it was taken in hand here, and nobody knows yet if it will be moved or resized
    taken: Option<RECT>,
    dressed: bool,
}

thread_local! { static WORK: RefCell<Option<Work>> = const { RefCell::new(None) }; }

const STAY: SET_WINDOW_POS_FLAGS = SET_WINDOW_POS_FLAGS(SWP_NOMOVE.0 | SWP_NOSIZE.0 | SWP_NOACTIVATE.0);

fn size(r: &RECT) -> (i32, i32) {
    (r.right - r.left, r.bottom - r.top)
}

fn topmost(h: HWND) -> bool {
    unsafe { GetWindowLongW(h, GWL_EXSTYLE) as u32 & WS_EX_TOPMOST.0 != 0 }
}

/// Pulled somewhere else. Pulling at an edge or a corner leaves at least one side of each pair where it was.
fn carried(was: &RECT, now: &RECT) -> bool {
    let far = |a: i32, b: i32| (a - b).abs() > 24;
    far(was.left, now.left) && far(was.right, now.right) || far(was.top, now.top) && far(was.bottom, now.bottom)
}

/// The window around this visible part. Windows with edges to pull at have a few pixels more that cannot be seen.
fn around(h: HWND, r: &RECT) -> RECT {
    let (w, f) = (rect_of(h), frame_of(h));
    let edge = |a: i32| a.clamp(0, 40);
    RECT { left: r.left - edge(f.left - w.left), top: r.top - edge(f.top - w.top), right: r.right + edge(w.right - f.right), bottom: r.bottom + edge(w.bottom - f.bottom) }
}

fn smallest(h: HWND) -> (i32, i32) {
    let mut m = MINMAXINFO::default();
    unsafe {
        SendMessageTimeoutW(h, WM_GETMINMAXINFO, WPARAM(0), LPARAM(&mut m as *mut _ as isize), SMTO_ABORTIFHUNG, 300, None);
    }
    (m.ptMinTrackSize.x, m.ptMinTrackSize.y)
}

/// Right in front of our window, and behind everything that is in front of that.
unsafe fn above(g: HWND, home: HWND) {
    if topmost(home) {
        let _ = SetWindowPos(g, Some(HWND_TOPMOST), 0, 0, 0, 0, STAY);
        return;
    }
    if topmost(g) {
        let _ = SetWindowPos(g, Some(HWND_NOTOPMOST), 0, 0, 0, 0, STAY);
    }
    match GetWindow(home, GW_HWNDPREV) {
        Ok(p) if p == g => {}
        Ok(p) if !p.is_invalid() && !topmost(p) => {
            let _ = SetWindowPos(g, Some(p), 0, 0, 0, 0, STAY);
        }
        _ => {
            let _ = SetWindowPos(g, Some(HWND_TOP), 0, 0, 0, 0, STAY);
        }
    }
}

impl Guest {
    unsafe fn new(h: HWND) -> Guest {
        let (mut pid, me) = (0, GetCurrentProcessId());
        GetWindowThreadProcessId(h, Some(&mut pid));
        let mut hooks = vec![];
        for who in [pid, me] {
            for (a, z) in [(EVENT_SYSTEM_FOREGROUND, EVENT_SYSTEM_FOREGROUND), (EVENT_SYSTEM_MOVESIZESTART, EVENT_SYSTEM_MOVESIZEEND), (EVENT_SYSTEM_MINIMIZESTART, EVENT_SYSTEM_MINIMIZEEND), (EVENT_OBJECT_DESTROY, EVENT_OBJECT_HIDE), (EVENT_OBJECT_LOCATIONCHANGE, EVENT_OBJECT_LOCATIONCHANGE)] {
                hooks.push(SetWinEventHook(a, z, None, Some(happened), who, 0, WINEVENT_OUTOFCONTEXT));
            }
        }
        Guest { h, hooks, docked: false, hidden: false, back: RECT::default(), big: false, hand: None, least: smallest(h), sent: (RECT::default(), 0, Instant::now()) }
    }

    /// Lays its visible part exactly on this place.
    unsafe fn put(&mut self, r: &RECT) {
        // A second time, as another monitor may have another scaling and with it other edges.
        for _ in 0..2 {
            let want = around(self.h, r);
            if rect_of(self.h) == want {
                return;
            }
            // Should it not want to go there, it is not asked forever.
            if self.sent.0 != *r || self.sent.2.elapsed() > Duration::from_secs(1) {
                self.sent = (*r, 0, Instant::now());
            }
            self.sent.1 += 1;
            if self.sent.1 > 8 {
                return;
            }
            let (w, h) = size(&want);
            let _ = SetWindowPos(self.h, None, want.left, want.top, w, h, SWP_NOZORDER | SWP_NOACTIVATE);
        }
    }

    /// Flies to where its visible part shall lie. That place may move meanwhile.
    unsafe fn fly(&mut self, to: impl Fn() -> Option<RECT>, calm: bool) {
        let (from, start) = (rect_of(self.h), Instant::now());
        while !calm {
            let k = start.elapsed().as_secs_f32() / 0.34;
            let Some(r) = to().filter(|_| k < 1.0) else { break };
            let r = between(&from, &around(self.h, &r), snap(k), glide(k));
            let _ = SetWindowPos(self.h, None, r.left, r.top, size(&r).0, size(&r).1, SWP_NOZORDER | SWP_NOACTIVATE | SWP_ASYNCWINDOWPOS);
            // One step for a picture of the monitor, but not more than a browser can draw.
            let step = Instant::now();
            while step.elapsed() < Duration::from_millis(8) {
                if DwmFlush().is_err() {
                    std::thread::sleep(Duration::from_millis(8));
                }
            }
        }
    }

    unsafe fn hide(&mut self) {
        SHOWN.store(0, Relaxed);
        if !self.hidden {
            self.hidden = true;
            let _ = ShowWindow(self.h, SW_HIDE);
        }
    }
}

impl Drop for Guest {
    fn drop(&mut self) {
        for k in self.hooks.drain(..) {
            unsafe {
                let _ = UnhookWinEvent(k);
            }
        }
    }
}

impl Work {
    fn say(&mut self, step: &'static str, need: Option<[i32; 2]>) {
        (self.now.step, self.now.need) = (step, need);
        self.news();
    }

    fn news(&mut self) {
        let s = self.now.clone();
        if self.said.as_ref() != Some(&s) {
            self.said = Some(s.clone());
            (self.tell)(News::State(s));
        }
    }

    /// Claude lies in our window, or not any more: what it wears depends on that. While it does, that is said again and again.
    unsafe fn dress(&mut self, v: bool) {
        if std::mem::replace(&mut self.dressed, v) != v {
            crate::wear::inside(v);
            if v {
                SetTimer(Some(self.win), 4, 10_000, None);
            } else {
                let _ = KillTimer(Some(self.win), 4);
            }
        }
    }

    /// Claude's window is gone, or no longer our business.
    unsafe fn lose(&mut self) {
        self.dress(false);
        SHOWN.store(0, Relaxed);
        HELD.store(false, Relaxed);
        self.guest = None;
        if let Some(t) = self.ride.take() {
            let _ = DwmUnregisterThumbnail(t);
        }
    }

    /// Everything as it should be: does Claude have to come, go, move or hide?
    unsafe fn tend(&mut self) {
        let wish = WISH.lock().unwrap().clone();
        if let Some(g) = &mut self.guest {
            if !IsWindow(Some(g.h)).as_bool() {
                self.lose();
            } else if !g.hidden && !IsWindowVisible(g.h).as_bool() {
                // Closed by its user. It lives on beside the clock, and opens next time where it was before.
                if g.docked {
                    let _ = SetWindowPos(g.h, None, g.back.left, g.back.top, size(&g.back).0, size(&g.back).1, SWP_NOZORDER | SWP_NOACTIVATE | SWP_ASYNCWINDOWPOS);
                }
                self.lose();
            } else if !wish.look && !g.docked {
                self.lose();
            }
        }
        if self.guest.is_none() && wish.look {
            if let Some(h) = find() {
                self.guest = Some(Guest::new(h));
                self.starting = None;
            }
        }
        if self.starting.is_some_and(|s| s.elapsed() > PATIENCE) {
            self.starting = None;
        }
        // While there is no window yet, the page looks for one now and then. Otherwise events are enough.
        if self.guest.is_none() && (wish.look || self.starting.is_some()) {
            SetTimer(Some(self.win), 1, 500, None);
        } else {
            let _ = KillTimer(Some(self.win), 1);
        }
        let Some(docked) = self.guest.as_ref().map(|g| g.docked) else {
            let step = if self.starting.is_some() { "starting" } else if installed().is_some() { "closed" } else { "missing" };
            return self.say(step, None);
        };
        if docked && (!wish.inside || wish.home == 0) {
            self.leave(false);
            // The page may still be open beside it.
            return if wish.look { self.say("out", None) } else { self.lose() };
        }
        let place = wish.slot.filter(|_| wish.inside).and_then(|s| on_screen(wish.home, s));
        let home = HWND(wish.home as *mut _);
        let g = self.guest.as_mut().unwrap();
        // In its user's hand, or full screen: not now.
        if g.hand.is_some() || !g.hidden && fills(g.h) {
            return;
        }
        // Still in its user's hand: it comes when they let go.
        if !docked && self.drag.is_some() {
            return self.say("out", None);
        }
        if !docked {
            let Some(_) = place else { return self.say("out", None) };
            g.big = IsZoomed(g.h).as_bool();
            if g.big || IsIconic(g.h).as_bool() {
                let _ = ShowWindow(g.h, SW_SHOWNOACTIVATE);
            }
            // Dropped in by hand: where it was before that.
            g.back = self.came.unwrap_or_else(|| rect_of(g.h));
            g.docked = true;
            HELD.store(true, Relaxed);
            self.dress(true);
        } else if !g.hidden && IsZoomed(g.h).as_bool() {
            // Made big on purpose: it gets the whole monitor.
            self.leave(true);
            (self.tell)(News::Left);
            return self.say("out", None);
        } else if !g.hidden && IsIconic(g.h).as_bool() {
            // Its button for the taskbar: both go, as they are one.
            g.hide();
            if place.is_some() {
                let _ = PostMessageW(Some(home), WM_SYSCOMMAND, WPARAM(SC_MINIMIZE as usize), LPARAM(0));
            }
            return self.say("in", None);
        }
        // Moved, it rides along. Resized, it follows by itself: beside the monitors it may stop drawing, and would come back
        // with a picture of the wrong size.
        if let Some(from) = self.taken.filter(|_| self.ride.is_none()) {
            let now = rect_of(home);
            if now != from {
                self.taken = None;
                if size(&now) == size(&from) {
                    self.ride_on();
                }
            }
        }
        if let Some(t) = self.ride {
            self.ride_to(t, &wish, place);
            return;
        }
        let g = self.guest.as_mut().unwrap();
        let Some(r) = place else {
            // Another page is open there. Just asked for by its user, it waits for its page.
            if self.called.is_some_and(|c| c.elapsed() < Duration::from_secs(3)) {
                SetTimer(Some(self.win), 3, 3100, None);
            } else {
                g.hide();
            }
            return self.say("in", None);
        };
        self.called = None;
        let (edge, whole) = (around(g.h, &r), size(&r));
        let need = (g.least.0 - (size(&edge).0 - whole.0), g.least.1 - (size(&edge).1 - whole.1));
        if whole.0 < need.0 || whole.1 < need.1 {
            g.hide();
            return self.say("in", Some([need.0, need.1]));
        }
        if self.came.take().is_some() {
            // In front first, or it would fly behind our window.
            above(g.h, home);
            g.fly(|| wish_place(), wish.calm);
            self.now.landed += 1;
        }
        g.put(&r);
        if g.hidden || !IsWindowVisible(g.h).as_bool() {
            let _ = ShowWindow(g.h, SW_SHOWNOACTIVATE);
            g.hidden = false;
            g.put(&r);
        }
        if SHOWN.swap(g.h.0 as isize, Relaxed) == 0 {
            above(g.h, home);
        }
        self.say("in", None);
    }

    /// Held over our window or not? Only when it is carried: pulling at an edge is no dropping.
    unsafe fn hovers(&self) -> bool {
        let home = WISH.lock().unwrap().home;
        self.drag.as_ref().is_some_and(|d| home != 0 && carried(&d.start, &rect_of(d.h)) && above_at(d.h, home, pointer()))
    }

    unsafe fn hover(&mut self) {
        let over = self.hovers();
        if over != self.now.over {
            self.now.over = over;
            self.news();
        }
    }

    unsafe fn take(&mut self, d: Drag) {
        self.drag = Some(d);
        SetTimer(Some(self.win), 6, 30, None);
    }

    /// Let go. Was that over our window?
    unsafe fn drop_it(&mut self) -> Option<Drag> {
        let _ = KillTimer(Some(self.win), 6);
        let over = self.hovers();
        self.now.over = false;
        self.drag.take().filter(|_| over)
    }

    /// Out of our window again: where it is right now, or back to where it was before.
    unsafe fn leave(&mut self, stay: bool) {
        if let Some(t) = self.ride.take() {
            let _ = DwmUnregisterThumbnail(t);
        }
        SHOWN.store(0, Relaxed);
        self.dress(false);
        if let Some(g) = &mut self.guest {
            g.docked = false;
            if topmost(g.h) {
                let _ = SetWindowPos(g.h, Some(HWND_NOTOPMOST), 0, 0, 0, 0, STAY);
            }
            if !stay {
                let mut r = g.back;
                // The monitor it was on is gone.
                if MonitorFromRect(&RECT { bottom: r.top + 40, ..r }, MONITOR_DEFAULTTONULL).is_invalid() {
                    let (w, h) = size(&r);
                    r = RECT { left: 80, top: 80, right: 80 + w, bottom: 80 + h };
                }
                // By its button it flies back. When our window closes there is no time for that.
                let (calm, home) = { let w = WISH.lock().unwrap(); (w.calm, w.home) };
                if !calm && home != 0 && !g.hidden {
                    let (w, f) = (rect_of(g.h), frame_of(g.h));
                    let seen = RECT { left: r.left + f.left - w.left, top: r.top + f.top - w.top, right: r.right + f.right - w.right, bottom: r.bottom + f.bottom - w.bottom };
                    g.fly(|| Some(seen), false);
                }
                let _ = SetWindowPos(g.h, None, r.left, r.top, size(&r).0, size(&r).1, SWP_NOZORDER | SWP_NOACTIVATE);
                // Out of sight until now: it does not jump at its user, it waits in the taskbar.
                if g.hidden {
                    let _ = ShowWindow(g.h, SW_SHOWMINNOACTIVE);
                } else if g.big {
                    let _ = ShowWindow(g.h, SW_SHOWMAXIMIZED);
                }
            }
            g.hidden = false;
        }
        HELD.store(false, Relaxed);
    }

    /// Two windows of two programs never move in the same picture of the monitor. So while ours is moved, Windows paints Claude's
    /// live picture into it, and the real window waits beside the monitors, as with the phone.
    unsafe fn ride_on(&mut self) {
        let wish = WISH.lock().unwrap().clone();
        let Some(g) = self.guest.as_ref().filter(|g| g.docked && !g.hidden && self.ride.is_none() && !fills(g.h)) else { return };
        let Some(r) = wish.slot.and_then(|s| on_screen(wish.home, s)) else { return };
        let Ok(t) = DwmRegisterThumbnail(HWND(wish.home as *mut _), g.h) else { return };
        self.ride = Some(t);
        SHOWN.store(0, Relaxed);
        self.ride_to(t, &wish, Some(r));
        // The painted one has to be there before the real one goes.
        let _ = DwmFlush();
        let g = self.guest.as_ref().unwrap();
        let (x, y) = aside(&rect_of(g.h));
        let _ = SetWindowPos(g.h, None, x, y, 0, 0, SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_ASYNCWINDOWPOS);
    }

    unsafe fn ride_to(&mut self, t: isize, wish: &Wish, place: Option<RECT>) {
        let s = wish.slot.unwrap_or_default();
        let p = DWM_THUMBNAIL_PROPERTIES { dwFlags: DWM_TNP_RECTDESTINATION | DWM_TNP_VISIBLE | DWM_TNP_OPACITY | DWM_TNP_SOURCECLIENTAREAONLY, rcDestination: RECT { left: s[0], top: s[1], right: s[0] + s[2], bottom: s[1] + s[3] }, opacity: 255, fVisible: place.is_some().into(), fSourceClientAreaOnly: true.into(), ..Default::default() };
        let _ = DwmUpdateThumbnailProperties(t, &p);
        // The real one gets its new size meanwhile, so the painted one is not stretched for long.
        if let (Some(g), Some(r)) = (self.guest.as_ref(), place) {
            let (now, want) = (rect_of(g.h), size(&around(g.h, &r)));
            if size(&now) != want && want.0 >= g.least.0 && want.1 >= g.least.1 {
                let (x, y) = aside(&RECT { right: now.left + want.0, bottom: now.top + want.1, ..now });
                let _ = SetWindowPos(g.h, None, x, y, want.0, want.1, SWP_NOZORDER | SWP_NOACTIVATE | SWP_ASYNCWINDOWPOS);
            }
        }
    }

    unsafe fn ride_off(&mut self) {
        self.taken = None;
        let Some(t) = self.ride.take() else { return self.tend() };
        self.tend();
        // Until it has drawn itself in its new place, the painted one stays below it.
        for _ in 0..6 {
            let _ = DwmFlush();
        }
        let _ = DwmUnregisterThumbnail(t);
    }

    unsafe fn open(&mut self, asked: bool) {
        if let Some(h) = self.guest.as_ref().map(|g| g.h).or_else(find) {
            self.tend();
            // In its page or floating: ready to type into.
            if asked && !IsIconic(h).as_bool() && IsWindowVisible(h).as_bool() {
                let _ = SetForegroundWindow(h);
            }
            return;
        }
        if let Some(what) = installed() {
            let r = ShellExecuteW(None, w!("open"), &what, PCWSTR::null(), PCWSTR::null(), SW_SHOWNORMAL);
            self.starting = (r.0 as isize > 32).then(Instant::now);
        }
        self.tend();
    }

    /// Both windows come to the front together.
    unsafe fn front(&mut self) {
        let (g, home) = (HWND(SHOWN.load(Relaxed) as *mut _), HWND(WISH.lock().unwrap().home as *mut _));
        if g.is_invalid() || home.is_invalid() {
            return;
        }
        if GetForegroundWindow() == g && !topmost(home) && !topmost(g) {
            // Our window right behind Claude. Not waited for: the window's thread may be busy.
            let _ = SetWindowPos(home, Some(g), 0, 0, 0, 0, STAY | SWP_ASYNCWINDOWPOS);
        } else {
            above(g, home);
        }
    }
}

fn with(f: impl FnOnce(&mut Work)) {
    WORK.with(|b| {
        // Windows may call back in while we are at it; then the call under way does the work.
        if let Ok(mut b) = b.try_borrow_mut() {
            if let Some(b) = b.as_mut() {
                f(b);
            }
        }
    });
}

unsafe extern "system" fn proc(h: HWND, m: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match m {
        WM_TEND => with(|b| b.tend()),
        WM_OPEN => with(|b| b.open(wp.0 == 1)),
        WM_FRONT => with(|b| b.front()),
        WM_CALLED => with(|b| {
            if let Some(g) = b.guest.as_mut().filter(|g| g.docked && g.hidden && IsWindowVisible(g.h).as_bool()) {
                g.hidden = false;
                if WISH.lock().unwrap().slot.is_none() || IsIconic(HWND(WISH.lock().unwrap().home as *mut _)).as_bool() {
                    b.called = Some(Instant::now());
                    (b.tell)(News::Called);
                }
            }
            b.tend();
        }),
        // Its user takes it in hand, and lets go of it.
        WM_HELD => with(|b| {
            let Some(g) = b.guest.as_mut().filter(|g| g.docked) else { return };
            if wp.0 == 1 {
                let start = rect_of(g.h);
                g.hand = Some(start);
                let d = Drag { h: g.h, start, from: g.back };
                b.take(d);
            } else if let Some(was) = g.hand.take() {
                let back = b.drop_it();
                let g = b.guest.as_ref().unwrap();
                if let Some(d) = back.filter(|_| !IsZoomed(g.h).as_bool()) {
                    // Let go over our window: the magnet has it again.
                    b.came = Some(d.from);
                    b.tend();
                } else if carried(&was, &rect_of(g.h)) || IsZoomed(g.h).as_bool() {
                    b.leave(true);
                    (b.tell)(News::Left);
                    b.say("out", None);
                } else {
                    b.tend();
                }
            }
        }),
        // Claude's window is taken in hand somewhere, or let go.
        WM_GRAB => with(|b| {
            let g = HWND(lp.0 as *mut _);
            if b.guest.as_ref().is_some_and(|g| g.docked) || WISH.lock().unwrap().home == 0 {
                return;
            }
            if wp.0 == 1 {
                if is_main(g) {
                    let start = rect_of(g);
                    b.take(Drag { h: g, start, from: start });
                }
            } else if b.drag.as_ref().is_some_and(|d| d.h == g) {
                let Some(d) = b.drop_it() else { return b.news() };
                if b.guest.as_ref().is_none_or(|x| x.h != g) {
                    b.guest = Some(Guest::new(g));
                }
                b.came = Some(d.from);
                WISH.lock().unwrap().inside = true;
                (b.tell)(News::Came);
                b.tend();
                b.news();
            }
        }),
        WM_RIDE if wp.0 == 1 => {
            let _ = KillTimer(Some(h), 2);
            with(|b| b.taken = Some(rect_of(HWND(WISH.lock().unwrap().home as *mut _))));
        }
        // The page needs a moment for its last size.
        WM_RIDE => {
            SetTimer(Some(h), 2, 140, None);
        }
        WM_TIMER if wp.0 == 4 => crate::wear::inside(true),
        WM_TIMER if wp.0 == 6 => with(|b| b.hover()),
        WM_TIMER => {
            if wp.0 != 1 {
                let _ = KillTimer(Some(h), wp.0);
            }
            with(|b| if wp.0 == 2 { b.ride_off() } else { b.tend() });
        }
        _ => return DefWindowProcW(h, m, wp, lp),
    }
    LRESULT(0)
}

unsafe extern "system" fn happened(_: HWINEVENTHOOK, event: u32, h: HWND, object: i32, _: i32, _: u32, _: u32) {
    if object != OBJID_WINDOW.0 {
        return;
    }
    // Busy right now: nothing may get lost, so everything is looked at once more afterwards.
    let Some(known) = WORK.with(|b| b.try_borrow().ok().map(|b| b.as_ref().and_then(|b| b.guest.as_ref().map(|g| g.h == h)))) else { return post(WM_TEND, 0) };
    let Some(claude) = known else { return };
    if !claude && WISH.try_lock().is_ok_and(|w| w.home != h.0 as isize) {
        return;
    }
    match event {
        EVENT_SYSTEM_FOREGROUND => post(WM_FRONT, 0),
        EVENT_SYSTEM_MOVESIZESTART | EVENT_SYSTEM_MOVESIZEEND => post(if claude { WM_HELD } else { WM_RIDE }, (event == EVENT_SYSTEM_MOVESIZESTART) as usize),
        EVENT_OBJECT_SHOW if claude => post(WM_CALLED, 0),
        _ => {
            // Many of these come while a window moves; the newest place counts.
            let (mut m, me) = (MSG::default(), HWND(WORKER.load(Relaxed) as *mut _));
            while PeekMessageW(&mut m, Some(me), WM_TEND, WM_TEND, PM_REMOVE).as_bool() {}
            post(WM_TEND, 0);
            // Said when it begins. A second look when it is surely over.
            if event == EVENT_SYSTEM_MINIMIZESTART {
                SetTimer(Some(me), 5, 300, None);
            }
        }
    }
}

/// Some window is taken in hand, or let go. That is rare, so this may listen all the time.
unsafe extern "system" fn grabbed(_: HWINEVENTHOOK, event: u32, h: HWND, object: i32, _: i32, _: u32, _: u32) {
    if object == OBJID_WINDOW.0 {
        post_about(WM_GRAB, (event == EVENT_SYSTEM_MOVESIZESTART) as usize, h.0 as isize);
    }
}

#[cfg(test)]
static POINTER: Mutex<Option<(i32, i32)>> = Mutex::new(None);

fn pointer() -> POINT {
    #[cfg(test)]
    if let Some((x, y)) = *POINTER.lock().unwrap() {
        return POINT { x, y };
    }
    let mut p = POINT::default();
    unsafe {
        let _ = GetCursorPos(&mut p);
    }
    p
}

fn wish_place() -> Option<RECT> {
    let w = WISH.lock().unwrap();
    on_screen(w.home, w.slot?)
}

/// Starts the worker. It sleeps until the page is opened, or Claude's window is carried somewhere.
pub fn start(cfg: &AiCfg, tell: impl Fn(News) + Send + 'static) {
    WISH.lock().unwrap().inside = cfg.inside;
    let run = move || unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let inst: HINSTANCE = GetModuleHandleW(None).unwrap_or_default().into();
        let class = w!("IvyAiWorker");
        RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(proc), hInstance: inst, lpszClassName: class, ..Default::default() });
        let Ok(win) = CreateWindowExW(Default::default(), class, w!("IVY AI"), WS_POPUP, 0, 0, 0, 0, Some(HWND_MESSAGE), None, Some(inst), None) else { return };
        WORK.with(|b| *b.borrow_mut() = Some(Work { win, guest: None, tell: Box::new(tell), now: Default::default(), drag: None, came: None, said: None, starting: None, called: None, ride: None, taken: None, dressed: false }));
        WORKER.store(win.0 as isize, Relaxed);
        SetWinEventHook(EVENT_SYSTEM_MOVESIZESTART, EVENT_SYSTEM_MOVESIZEEND, None, Some(grabbed), 0, 0, WINEVENT_OUTOFCONTEXT);
        post(WM_TEND, 0);
        let mut m = MSG::default();
        while GetMessageW(&mut m, None, 0, 0).as_bool() {
            DispatchMessageW(&m);
        }
    };
    let _ = std::thread::Builder::new().name("claude".into()).spawn(run);
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{mpsc, Arc};

    #[test]
    fn knows_the_app_from_the_terminal() {
        assert!(is_claude(r"C:\Program Files\WindowsApps\Claude_20.1.0.0_x64__pzs8sxrjxfjjc\app\Claude.exe"));
        assert!(is_claude(r"C:\Users\x\AppData\Local\AnthropicClaude\app-1.2.3\claude.exe"));
        assert!(!is_claude(r"C:\Users\x\.local\bin\claude.exe"));
        assert!(!is_claude(r"C:\Users\x\AppData\Local\Claude-Data\claude_pzs8sxrjxfjjc\claude-code\2.1.0\claude.exe"));
        assert!(!is_claude(r"C:\Program Files\WindowsApps\Claude_20.1.0.0_x64__pzs8sxrjxfjjc\app\other.exe"));
    }

    #[test]
    fn pulled_out_or_only_resized() {
        let was = RECT { left: 100, top: 100, right: 900, bottom: 700 };
        assert!(!carried(&was, &was));
        // At an edge, and at a corner.
        assert!(!carried(&was, &RECT { right: 1200, ..was }));
        assert!(!carried(&was, &RECT { left: 20, top: 20, ..was }));
        // Carried away, also straight to the side, and thrown against the edge of the monitor.
        assert!(carried(&was, &RECT { left: 300, right: 1100, ..was }));
        assert!(carried(&was, &RECT { left: 0, top: 0, right: 1720, bottom: 1400 }));
        // A twitch of the hand is neither.
        assert!(!carried(&was, &RECT { left: 105, right: 905, top: 97, bottom: 697 }));
    }

    #[test]
    fn old_settings_know_nothing_of_it() {
        let c: crate::config::Config = serde_json::from_str("{}").unwrap();
        assert_eq!(c.ai, AiCfg { inside: false, start: true, dress: false });
    }

    /// The rehearsal measures places at once, so nothing flies there but where that is the point.
    const CALM: bool = true;

    unsafe extern "system" fn plain(h: HWND, m: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
        DefWindowProcW(h, m, wp, lp)
    }

    unsafe fn window(name: PCWSTR, x: i32, y: i32, w: i32, h: i32) -> HWND {
        let inst: HINSTANCE = GetModuleHandleW(None).unwrap().into();
        RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(plain), hInstance: inst, lpszClassName: w!("IvyAiTest"), hbrBackground: windows::Win32::Graphics::Gdi::HBRUSH(6 as *mut _), ..Default::default() });
        CreateWindowExW(Default::default(), w!("IvyAiTest"), name, WS_OVERLAPPEDWINDOW | WS_VISIBLE, x, y, w, h, None, None, Some(inst), None).unwrap()
    }

    unsafe fn pump(ms: u64) {
        let start = Instant::now();
        while start.elapsed() < Duration::from_millis(ms) {
            let mut m = MSG::default();
            while PeekMessageW(&mut m, None, 0, 0, PM_REMOVE).as_bool() {
                DispatchMessageW(&m);
            }
            std::thread::sleep(Duration::from_millis(2));
        }
    }

    unsafe fn until(what: &str, ms: u64, f: impl Fn() -> bool) {
        let start = Instant::now();
        while !f() {
            assert!(start.elapsed() < Duration::from_millis(ms), "not within {ms} ms: {what}");
            pump(4);
        }
        println!("{:>5} ms  {what}", start.elapsed().as_millis());
    }

    /// In front of which of these a window lies.
    unsafe fn before(a: HWND, b: HWND) -> bool {
        let mut h = a;
        while let Ok(n) = GetWindow(h, GW_HWNDNEXT) {
            if n == b {
                return true;
            }
            h = n;
        }
        false
    }

    unsafe fn title(h: HWND) -> String {
        let mut b = [0u16; 200];
        let n = GetWindowTextW(h, &mut b) as usize;
        String::from_utf16_lossy(&b[..n])
    }

    /// Everything with a stand-in: a window of Edge, which is built like Claude's.
    /// `IVY_EDGE=folder for its profile cargo test --lib -- --ignored --nocapture lies_in_ours`
    #[test]
    #[ignore]
    fn lies_in_ours() {
        let dir = std::env::var("IVY_EDGE").expect("IVY_EDGE");
        // Says in its title whether it is being drawn, how often it was not, and its longest pause in milliseconds.
        let page = "data:text/html,<body style='background:lavender;font:30px sans-serif'><p id=p></p><script>let n=0,l=performance.now(),g=0;document.onvisibilitychange=()=>{if(document.hidden)n++;};(function f(){const t=performance.now();g=Math.max(g,t-l);l=t;requestAnimationFrame(f)})();setInterval(()=>{document.title=p.textContent=document.visibilityState+' '+n+' '+Math.round(g);},50)</script>";
        let mut edge = std::process::Command::new(r"C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe").args([&format!("--user-data-dir={dir}"), "--no-first-run", "--no-default-browser-check", "--disable-extensions", "--window-position=900,200", "--window-size=900,700", &format!("--app={page}")]).spawn().unwrap();
        STAND_IN.store(edge.id(), Relaxed);
        let done = std::panic::catch_unwind(|| unsafe { rehearse() });
        let _ = std::process::Command::new("taskkill").args(["/T", "/F", "/PID", &edge.id().to_string()]).output();
        let _ = edge.wait();
        done.unwrap();
    }

    /// The real Claude, for four seconds in a stand-in for our window, and back to where it was. Nothing in it is touched.
    /// `cargo test --lib -- --ignored --nocapture the_real_one`
    #[test]
    #[ignore]
    fn the_real_one() {
        unsafe {
            let _ = windows::Win32::UI::HiDpi::SetProcessDpiAwarenessContext(windows::Win32::UI::HiDpi::DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
            let Some(g) = find() else { return println!("Claude is not open") };
            let (back, pid) = (rect_of(g), { let mut p = 0; GetWindowThreadProcessId(g, Some(&mut p)); p });
            println!("at {back:?}, seen {:?}, smallest {:?}, big {}", frame_of(g), smallest(g), IsZoomed(g).as_bool());
            let said: Arc<Mutex<Option<State>>> = Default::default();
            let said2 = said.clone();
            start(&AiCfg::default(), move |n| if let News::State(s) = n { *said2.lock().unwrap() = Some(s) });
            let home = window(w!("Stand-in for IVY Toolbox"), 300, 150, 1300, 900);
            mind(home.0 as isize);
            let place = [60, 50, 1160, 760];
            let fits = || on_screen(home.0 as isize, place).is_some_and(|r| frame_of(g) == r);
            look(true, false);
            inside(true);
            slot(home.0 as isize, Some(place), CALM);
            until("in its place", 2000, fits);
            until("in front of ours", 500, || before(g, home));
            pump(1500);
            assert!(fits(), "it stays there");
            let _ = SetWindowPos(home, None, 360, 190, 0, 0, SWP_NOSIZE | SWP_NOZORDER);
            until("follows", 800, fits);
            slot(home.0 as isize, None, CALM);
            until("hides", 800, || !IsWindowVisible(g).as_bool());
            pump(300);
            slot(home.0 as isize, Some(place), CALM);
            until("shows", 800, || IsWindowVisible(g).as_bool() && fits());
            pump(1200);
            let t = Instant::now();
            let_go();
            println!("{:>5} ms  let go", t.elapsed().as_millis());
            let _ = DestroyWindow(home);
            pump(200);
            assert!(rect_of(g) == back && IsWindowVisible(g).as_bool() && !topmost(g), "{:?}", rect_of(g));
            let mut now = 0;
            GetWindowThreadProcessId(g, Some(&mut now));
            assert_eq!(now, pid);
            println!("back where it was, the same program");
        }
    }

    unsafe fn rehearse() {
        let _ = windows::Win32::UI::HiDpi::SetProcessDpiAwarenessContext(windows::Win32::UI::HiDpi::DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        until("the stand-in is there", 15000, || find().is_some());
        let g = find().unwrap();
        pump(1200);
        let (send, news) = mpsc::channel();
        let said: Arc<Mutex<Option<State>>> = Default::default();
        let (said2, send) = (said.clone(), Mutex::new(send));
        start(&AiCfg::default(), move |n| match n {
            News::State(s) => *said2.lock().unwrap() = Some(s),
            News::Left => drop(send.lock().unwrap().send("left")),
            News::Called => drop(send.lock().unwrap().send("called")),
            News::Came => drop(send.lock().unwrap().send("came")),
        });
        let step = |s: &str| said.lock().unwrap().as_ref().is_some_and(|x| x.step == s);
        let home = window(w!("Stand-in for IVY Toolbox"), 300, 150, 1100, 800);
        mind(home.0 as isize);
        let place = [60, 50, 940, 660];
        let fits = |s: [i32; 4]| on_screen(home.0 as isize, s).is_some_and(|r| frame_of(g) == r);
        let back = rect_of(g);

        look(true, false);
        until("it is seen, and left alone", 1500, || step("out"));
        assert_eq!(rect_of(g), back);
        inside(true);
        slot(home.0 as isize, Some(place), CALM);
        until("it lies exactly in its place", 1500, || step("in") && fits(place));
        until("right in front of ours", 500, || before(g, home));
        println!("          edges {:?} around {:?}, smallest {:?}", rect_of(g), frame_of(g), smallest(g));

        // Another program in front of both, then ours comes to the front.
        let other = window(w!("Another program"), 500, 300, 700, 500);
        pump(150);
        assert!(before(g, home), "a new window of another program does not part them");
        // While somebody works in another window, Windows does not let a new one to the front by itself.
        above(other, g);
        assert!(before(other, g) && before(g, home));
        let _ = SetWindowPos(home, Some(HWND_TOP), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE);
        assert!(before(g, home) && before(home, other), "in the very same step: Claude, ours, the other one");
        println!("    0 ms  both come to the front in one step");
        let _ = SetWindowPos(other, Some(HWND_TOP), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE);
        pump(100);
        let _ = SetForegroundWindow(g);
        until("Claude to the front, ours right behind", 800, || GetForegroundWindow() != g || before(g, home) && before(home, other));
        println!("          (Windows let it to the front: {})", GetForegroundWindow() == g);
        let _ = DestroyWindow(other);

        let _ = SetWindowPos(home, None, 420, 210, 0, 0, SWP_NOSIZE | SWP_NOZORDER);
        until("ours moved by itself: it follows", 500, || fits(place));
        let bigger = [60, 50, 1000, 640];
        slot(home.0 as isize, Some(bigger), CALM);
        until("another size", 500, || fits(bigger));
        slot(home.0 as isize, Some(place), CALM);
        until("and back", 500, || fits(place));

        // Moved by hand.
        pump(400);
        println!("          drawn before: {}", title(g));
        post(WM_RIDE, 1);
        pump(30);
        assert!(fits(place), "only taken in hand: nothing happens yet");
        let _ = SetWindowPos(home, None, 424, 212, 0, 0, SWP_NOSIZE | SWP_NOZORDER);
        until("moved by hand: it waits beside the monitors", 800, || MonitorFromRect(&frame_of(g), MONITOR_DEFAULTTONULL).is_invalid());
        for i in 0..60 {
            let _ = SetWindowPos(home, None, 420 + i * 3, 210 + i, 0, 0, SWP_NOSIZE | SWP_NOZORDER);
            pump(8);
        }
        println!("          drawn meanwhile: {}", title(g));
        slot(home.0 as isize, Some(bigger), CALM);
        pump(200);
        assert_eq!(size(&frame_of(g)), (bigger[2], bigger[3]), "gets its new size meanwhile");
        post(WM_RIDE, 0);
        until("let go: back in its place", 800, || fits(bigger));
        let t = Instant::now();
        until("and drawn again", 1500, || title(g).starts_with("visible"));
        println!("          {} ms after it was back: {}", t.elapsed().as_millis(), title(g));
        // Resized by hand: it stays and follows.
        pump(400);
        post(WM_RIDE, 1);
        pump(30);
        for i in 1..50 {
            let _ = SetWindowPos(home, None, 0, 0, 1100 + i * 2, 800 + i, SWP_NOMOVE | SWP_NOZORDER);
            slot(home.0 as isize, Some([60, 50, 1000 + i * 2, 640 + i]), CALM);
            pump(10);
            assert!(!MonitorFromRect(&frame_of(g), MONITOR_DEFAULTTONULL).is_invalid(), "resized: stays in sight");
        }
        post(WM_RIDE, 0);
        until("resized by hand", 800, || fits([60, 50, 1098, 689]));
        println!("          drawn: {}", title(g));
        slot(home.0 as isize, Some(place), CALM);
        until("its usual place", 500, || fits(place));
        assert!(before(g, home));

        // Another page, and back.
        slot(home.0 as isize, None, CALM);
        until("another page: hidden", 500, || !IsWindowVisible(g).as_bool());
        pump(300);
        slot(home.0 as isize, Some(place), CALM);
        until("its page again: there", 500, || IsWindowVisible(g).as_bool() && fits(place) && before(g, home));

        slot(home.0 as isize, Some([60, 50, 120, 200]), CALM);
        until("too small: hidden, and the page knows", 500, || !IsWindowVisible(g).as_bool() && said.lock().unwrap().as_ref().unwrap().need.is_some());
        slot(home.0 as isize, Some(place), CALM);
        until("big enough again", 500, || IsWindowVisible(g).as_bool() && fits(place) && said.lock().unwrap().as_ref().unwrap().need.is_none());

        // Ours into the taskbar and back, then the same with Claude's own button.
        let _ = ShowWindow(home, SW_MINIMIZE);
        until("ours minimized: gone with it", 800, || !IsWindowVisible(g).as_bool());
        let _ = ShowWindow(home, SW_RESTORE);
        until("and back with it", 1000, || IsWindowVisible(g).as_bool() && fits(place) && before(g, home));
        // Several times, and at once after coming back: events may overtake each other.
        for i in 0..14 {
            pump(if i % 2 == 0 { 300 } else { i * 3 });
            let _ = PostMessageW(Some(g), WM_SYSCOMMAND, WPARAM(SC_MINIMIZE as usize), LPARAM(0));
            let start = Instant::now();
            while !(IsIconic(home).as_bool() && !IsWindowVisible(g).as_bool()) {
                assert!(start.elapsed() < Duration::from_millis(1500), "Claude's own button, round {i}: ours minimized {}, Claude minimized {} visible {} at {:?}, said {:?}", IsIconic(home).as_bool(), IsIconic(g).as_bool(), IsWindowVisible(g).as_bool(), rect_of(g), said.lock().unwrap());
                pump(4);
            }
            pump(if i % 3 == 0 { 300 } else { 10 });
            let _ = ShowWindow(home, SW_RESTORE);
            let start = Instant::now();
            while !(IsWindowVisible(g).as_bool() && !IsIconic(g).as_bool() && fits(place)) {
                assert!(start.elapsed() < Duration::from_millis(1500), "and back, round {i}: ours minimized {}, Claude minimized {} visible {} at {:?}, said {:?}", IsIconic(home).as_bool(), IsIconic(g).as_bool(), IsWindowVisible(g).as_bool(), rect_of(g), said.lock().unwrap());
                pump(4);
            }
        }
        println!("          Claude's own button: both minimized and both back, 14 times");

        // Its user calls it while another page is open.
        slot(home.0 as isize, None, CALM);
        until("another page", 500, || !IsWindowVisible(g).as_bool());
        pump(200);
        let _ = ShowWindow(g, SW_SHOWNOACTIVATE);
        until("called from elsewhere: the program hears of it", 800, || news.try_recv().is_ok_and(|n| n == "called"));
        slot(home.0 as isize, Some(place), CALM);
        until("and its page has it", 800, || IsWindowVisible(g).as_bool() && fits(place));

        // Made big.
        let _ = PostMessageW(Some(g), WM_SYSCOMMAND, WPARAM(SC_MAXIMIZE as usize), LPARAM(0));
        until("made big: it floats", 1500, || news.try_recv().is_ok_and(|n| n == "left"));
        inside(false);
        pump(300);
        assert!(IsZoomed(g).as_bool() && step("out"));
        inside(true);
        until("and in again", 1500, || fits(place) && !IsZoomed(g).as_bool());
        inside(false);
        until("out again, as big as it was", 1500, || IsZoomed(g).as_bool() && step("out"));
        let _ = ShowWindow(g, SW_RESTORE);
        let _ = SetWindowPos(g, None, back.left, back.top, size(&back).0, size(&back).1, SWP_NOZORDER);
        pump(300);

        // The magnet. Another page is open, Claude floats, and its user carries it over ours.
        let over = || said.lock().unwrap().as_ref().is_some_and(|s| s.over);
        let landed = || said.lock().unwrap().as_ref().map_or(0, |s| s.landed);
        let point = |x: i32, y: i32| *POINTER.lock().unwrap() = Some((x, y));
        let carry = |x: i32, y: i32| { let _ = SetWindowPos(g, None, x, y, 0, 0, SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE); };
        let middle = { let r = rect_of(home); ((r.left + r.right) / 2, (r.top + r.bottom) / 2) };
        let outside = { let r = rect_of(home); (r.right + 300, r.top + 40) };
        let _ = SetWindowPos(g, Some(HWND_TOP), 0, 0, 0, 0, STAY);
        above(g, home);
        for (calm, page) in [(true, false), (false, false), (false, true)] {
            slot(home.0 as isize, None, calm);
            look(page, false);
            pump(120);
            while news.try_recv().is_ok() {}
            let before_it = rect_of(g);
            let n = landed();
            // Only pulled at its edge, with the pointer over ours: that is no dropping.
            point(middle.0, middle.1);
            post_about(WM_GRAB, 1, g.0 as isize);
            pump(40);
            let _ = SetWindowPos(g, None, 0, 0, size(&before_it).0 + 90, size(&before_it).1, SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE);
            pump(120);
            assert!(!over());
            post_about(WM_GRAB, 0, g.0 as isize);
            pump(60);
            let _ = SetWindowPos(g, None, 0, 0, size(&before_it).0, size(&before_it).1, SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE);
            // Carried past it, and let go somewhere else.
            post_about(WM_GRAB, 1, g.0 as isize);
            pump(40);
            carry(before_it.left + 60, before_it.top + 40);
            until("over ours: the page hears of it", 400, over);
            point(outside.0, outside.1);
            until("and not any more", 400, || !over());
            post_about(WM_GRAB, 0, g.0 as isize);
            pump(150);
            assert!(news.try_recv().is_err() && rect_of(g).left == before_it.left + 60, "nothing happens");
            carry(before_it.left, before_it.top);
            // Dropped on it. The page opens meanwhile and says where the place is.
            post_about(WM_GRAB, 1, g.0 as isize);
            pump(40);
            carry(before_it.left + 120, before_it.top + 90);
            point(middle.0, middle.1);
            until("over ours again", 400, over);
            look(true, false);
            slot(home.0 as isize, Some(place), calm);
            pump(150);
            assert!(!fits(place), "as long as it is held, it stays in the hand");
            let t = Instant::now();
            post_about(WM_GRAB, 0, g.0 as isize);
            until("let go: it snaps in", 1200, || fits(place) && landed() == n + 1 && step("in") && !over());
            assert!(calm && t.elapsed() < Duration::from_millis(200) || !calm && t.elapsed() > Duration::from_millis(250), "flies, unless it shall be calm");
            assert!(news.try_recv().is_ok_and(|n| n == "came") && before(g, home));
            // Carried around inside: back into the place. Carried out: it floats there.
            post(WM_HELD, 1);
            pump(40);
            carry(rect_of(g).left + 80, rect_of(g).top + 70);
            until("lifted out of its place", 400, over);
            post(WM_HELD, 0);
            until("let go over ours: snaps back", 1200, || fits(place) && landed() == n + 2);
            inside(false);
            until("by the button: back to where it was before all that", 1200, || rect_of(g) == before_it && step("out"));
            inside(true);
            until("in", 1200, || fits(place));
            post(WM_HELD, 1);
            pump(40);
            let r = rect_of(g);
            carry(r.left + 400, r.top + 60);
            point(outside.0, outside.1);
            pump(80);
            post(WM_HELD, 0);
            until("carried out: it stays where it was let go", 800, || news.try_recv().is_ok_and(|n| n == "left") && rect_of(g).left == r.left + 400);
            inside(false);
            pump(100);
            carry(before_it.left, before_it.top);
        }
        // Windows itself says when a window is taken in hand.
        point(middle.0, middle.1);
        look(false, false);
        slot(home.0 as isize, None, CALM);
        pump(100);
        let _ = PostMessageW(Some(g), WM_SYSCOMMAND, WPARAM(SC_MOVE as usize), LPARAM(0));
        pump(300);
        carry(back.left + 50, back.top + 50);
        until("taken in hand for real", 800, over);
        let _ = PostMessageW(Some(g), WM_KEYDOWN, WPARAM(0x1B), LPARAM(1));
        until("and let go for real", 1500, || !over());
        *POINTER.lock().unwrap() = None;
        inside(false);
        look(true, false);
        slot(home.0 as isize, Some(place), CALM);
        pump(200);
        let _ = SetWindowPos(g, None, back.left, back.top, size(&back).0, size(&back).1, SWP_NOZORDER | SWP_NOACTIVATE);
        pump(100);

        inside(true);
        until("in", 1500, || fits(place));
        let t = Instant::now();
        let_go();
        println!("{:>5} ms  let go", t.elapsed().as_millis());
        assert_eq!(rect_of(g), back, "where it was before");
        assert!(IsWindowVisible(g).as_bool());

        // Ours crashes while Claude is in it: nobody lets go.
        look(true, false);
        slot(home.0 as isize, Some(place), CALM);
        until("in once more", 1500, || fits(place));
        let _ = DestroyWindow(home);
        pump(500);
        assert!(IsWindow(Some(g)).as_bool() && IsWindowVisible(g).as_bool(), "our window is gone, Claude is still there");
        println!("          ours destroyed: Claude lives on");

        let home = window(w!("Stand-in for IVY Toolbox"), 300, 150, 1100, 800);
        slot(home.0 as isize, Some(place), CALM);
        pump(400);
        // Closed by its user: Claude only hides then.
        let _ = ShowWindow(g, SW_HIDE);
        until("closed by its user", 800, || !step("in"));
        pump(700);
        assert!(!IsWindowVisible(g).as_bool(), "and it stays closed");
        let _ = ShowWindow(g, SW_SHOWNOACTIVATE);
        until("opened again: back in its place", 1500, || step("in") && on_screen(home.0 as isize, place).is_some_and(|r| frame_of(g) == r));
        let _ = DestroyWindow(home);
    }
}
