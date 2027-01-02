//! What IVY Touch puts next to scrcpy's window: a slim bar with the phone's buttons that follows
//! the window around, and a card in its place while the phone is being looked for.
//!
//! Both are drawn only when something about them changes, and exist only while they are needed.
use std::cell::RefCell;
use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering::Relaxed};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use windows::core::{w, BOOL, PCWSTR, PWSTR};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Dwm::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::{AttachThreadInput, GetCurrentThreadId};
use windows::Win32::UI::Accessibility::{SetWinEventHook, UnhookWinEvent, HWINEVENTHOOK};
use windows::Win32::UI::Controls::*;
use windows::Win32::UI::HiDpi::{AdjustWindowRectExForDpi, GetDpiForWindow};
use windows::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, ReleaseCapture, SetCapture, GetKeyboardState, SetKeyboardState, TrackMouseEvent, TME_LEAVE, TRACKMOUSEEVENT, VK_F11, VK_LBUTTON, VK_RBUTTON};
use windows::Win32::UI::WindowsAndMessaging::*;

/// Colors out of the theme of the window.
#[derive(Clone, Copy, PartialEq)]
pub struct Look {
    pub ground: [u8; 3],
    pub ink: [u8; 3],
}

impl Look {
    pub fn of(bar: &str) -> Look {
        let ground = crate::config::rgb(bar).unwrap_or([74, 53, 150]);
        let l = |v: u8| (v as f32 / 255.0).powf(2.2);
        let light = 0.2126 * l(ground[0]) + 0.7152 * l(ground[1]) + 0.0722 * l(ground[2]);
        Look { ground, ink: if light > 0.32 { [24, 24, 32] } else { [255; 3] } }
    }
}

/// Where the phone's picture is: the inside of its window, in pixels.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Place {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

pub enum News {
    /// scrcpy's window is there
    Window,
    Press(&'static str),
    /// the wheel was turned over the bar, up or down
    Wheel(i32),
    /// the picture of the phone here shall be this bright, in percent
    Bright(u8),
    /// the phone's window is held over ours: 1 left, 2 middle, 3 right, 0 not any more
    Over(u8),
    /// and let go there
    Drop,
    /// it arrived: in our window, or outside
    Landed(bool),
    /// the shape of its picture, width by height
    Turned(f32),
}

/// Name, what the tooltip says, and whether a gap comes before it.
const BUTTONS: &[(&str, &str, bool)] = &[
    ("back", "Back (or right-click on the phone)", false),
    ("home", "Home (or press the wheel)", false),
    ("recent", "Recent apps", false),
    ("volume", "Turn the wheel anywhere on this bar: the phone's volume", true),
    ("power", "Power button", true),
    ("dark", "The phone's own screen dark; again to switch it on", false),
    ("bright", "How bright this picture is", false),
    ("shot", "Screenshot", false),
    ("record", "Record the screen; again to stop", false),
    ("full", "Full screen (F11)", false),
    ("pin", "Keep in front of other windows; again to let go", false),
];

// ---- drawing

/// A small picture with see-through parts, for a layered window.
struct Canvas {
    w: i32,
    h: i32,
    dc: HDC,
    bmp: HBITMAP,
    old: HGDIOBJ,
    px: *mut u32,
}

impl Canvas {
    unsafe fn new(w: i32, h: i32) -> Option<Canvas> {
        let i = BITMAPINFO { bmiHeader: BITMAPINFOHEADER { biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32, biWidth: w, biHeight: -h, biPlanes: 1, biBitCount: 32, ..Default::default() }, ..Default::default() };
        let mut px = std::ptr::null_mut();
        let bmp = CreateDIBSection(None, &i, DIB_RGB_COLORS, &mut px, None, 0).ok()?;
        let dc = CreateCompatibleDC(None);
        let old = SelectObject(dc, bmp.into());
        Some(Canvas { w, h, dc, bmp, old, px: px as *mut u32 })
    }

    fn pixels(&mut self) -> &mut [u32] {
        unsafe { std::slice::from_raw_parts_mut(self.px, (self.w * self.h) as usize) }
    }

    /// Lays a color over a pixel, `a` 0..1.
    fn dab(&mut self, x: i32, y: i32, c: [u8; 3], a: f32) {
        if a <= 0.0 || x < 0 || y < 0 || x >= self.w || y >= self.h {
            return;
        }
        let i = (y * self.w + x) as usize;
        let old = self.pixels()[i].to_le_bytes();
        let a = a.min(1.0);
        let m = |new: u8, old: u8| (new as f32 * a + old as f32 * (1.0 - a)).round() as u8;
        self.pixels()[i] = u32::from_le_bytes([m(c[2], old[0]), m(c[1], old[1]), m(c[0], old[2]), m(255, old[3])]);
    }

    /// A box with round corners.
    fn block(&mut self, x: f32, y: f32, w: f32, h: f32, r: f32, c: [u8; 3], a: f32) {
        for py in y.floor() as i32..(y + h).ceil() as i32 {
            for px in x.floor() as i32..(x + w).ceil() as i32 {
                let (dx, dy) = ((px as f32 + 0.5 - x - w / 2.0).abs() - w / 2.0 + r, (py as f32 + 0.5 - y - h / 2.0).abs() - h / 2.0 + r);
                let d = dx.max(0.0).hypot(dy.max(0.0)) + dx.max(dy).min(0.0) - r;
                self.dab(px, py, c, (0.5 - d).clamp(0.0, 1.0) * a);
            }
        }
    }

    /// Lines with round ends through these points, `t` thick.
    fn strokes(&mut self, lines: &[Vec<(f32, f32)>], at: (f32, f32), k: f32, t: f32, c: [u8; 3]) {
        let n = (24.0 * k).ceil() as i32;
        for py in 0..n {
            for px in 0..n {
                let p = ((px as f32 + 0.5) / k, (py as f32 + 0.5) / k);
                let d = lines.iter().flat_map(|l| l.windows(2)).map(|s| to_line(p, s[0], s[1])).fold(f32::MAX, f32::min);
                self.dab(at.0 as i32 + px, at.1 as i32 + py, c, (t / 2.0 - d) * k + 0.5);
            }
        }
    }

    unsafe fn show(&self, h: HWND, x: i32, y: i32) {
        let (at, size, from) = (POINT { x, y }, SIZE { cx: self.w, cy: self.h }, POINT::default());
        let mix = BLENDFUNCTION { BlendOp: AC_SRC_OVER as u8, SourceConstantAlpha: 255, AlphaFormat: AC_SRC_ALPHA as u8, ..Default::default() };
        let _ = UpdateLayeredWindow(h, None, Some(&at), Some(&size), Some(self.dc), Some(&from), COLORREF(0), Some(&mix), ULW_ALPHA);
    }
}

impl Drop for Canvas {
    fn drop(&mut self) {
        unsafe {
            SelectObject(self.dc, self.old);
            let _ = DeleteObject(self.bmp.into());
            let _ = DeleteDC(self.dc);
        }
    }
}

fn to_line(p: (f32, f32), a: (f32, f32), b: (f32, f32)) -> f32 {
    let (vx, vy) = (b.0 - a.0, b.1 - a.1);
    let t = (((p.0 - a.0) * vx + (p.1 - a.1) * vy) / (vx * vx + vy * vy).max(1e-6)).clamp(0.0, 1.0);
    (p.0 - a.0 - t * vx).hypot(p.1 - a.1 - t * vy)
}

fn arc(c: (f32, f32), r: f32, from: f32, to: f32) -> Vec<(f32, f32)> {
    (0..=28).map(|i| (from + (to - from) * i as f32 / 28.0).to_radians()).map(|a| (c.0 + r * a.sin(), c.1 - r * a.cos())).collect()
}

/// The pictures on the buttons, in a field of 24 x 24.
fn drawing(name: &str, on: bool) -> Vec<Vec<(f32, f32)>> {
    let speaker = vec![(4.0, 9.8), (7.2, 9.8), (11.4, 6.2), (11.4, 17.8), (7.2, 14.2), (4.0, 14.2), (4.0, 9.8)];
    match name {
        "back" => vec![vec![(14.5, 5.5), (8.0, 12.0), (14.5, 18.5)]],
        "home" => vec![arc((12.0, 12.0), 6.6, 0.0, 360.0)],
        "recent" => vec![vec![(6.2, 6.2), (17.8, 6.2), (17.8, 17.8), (6.2, 17.8), (6.2, 6.2)]],
        "volume" => vec![speaker, arc((11.0, 12.0), 4.4, 50.0, 130.0), vec![(17.2, 8.4), (19.3, 6.2), (21.4, 8.4)], vec![(17.2, 15.6), (19.3, 17.8), (21.4, 15.6)]],
        "power" => vec![arc((12.0, 12.8), 6.4, 38.0, 322.0), vec![(12.0, 4.4), (12.0, 11.4)]],
        "shot" => vec![vec![(4.0, 8.2), (7.6, 8.2), (9.2, 5.8), (14.8, 5.8), (16.4, 8.2), (20.0, 8.2), (20.0, 18.2), (4.0, 18.2), (4.0, 8.2)], arc((12.0, 13.0), 2.9, 0.0, 360.0)],
        "record" if on => vec![vec![(8.6, 8.6), (15.4, 8.6), (15.4, 15.4), (8.6, 15.4), (8.6, 8.6)], vec![(9.6, 10.5), (14.4, 10.5)], vec![(9.6, 12.0), (14.4, 12.0)], vec![(9.6, 13.5), (14.4, 13.5)]],
        "record" => vec![arc((12.0, 12.0), 7.4, 0.0, 360.0), arc((12.0, 12.0), 2.6, 0.0, 360.0), arc((12.0, 12.0), 1.0, 0.0, 360.0)],
        "dark" => vec![arc((11.86, 12.14), 8.0, 107.0, 343.0), arc((17.14, 6.86), 8.0, 163.0, 287.0)],
        "pin" => vec![vec![(9.0, 4.2), (15.0, 4.2), (14.0, 10.0), (17.2, 13.2), (6.8, 13.2), (10.0, 10.0), (9.0, 4.2)], vec![(12.0, 13.2), (12.0, 20.0)]],
        "done" => vec![vec![(5.5, 12.5), (10.0, 17.0), (18.5, 7.5)]],
        _ => vec![vec![(9.0, 4.8), (4.8, 4.8), (4.8, 9.0)], vec![(15.0, 4.8), (19.2, 4.8), (19.2, 9.0)], vec![(19.2, 15.0), (19.2, 19.2), (15.0, 19.2)], vec![(9.0, 19.2), (4.8, 19.2), (4.8, 15.0)]],
    }
}

// ---- where the bar goes

/// The slider takes more room than a button.
fn tall(name: &str) -> f32 {
    if name == "bright" { 104.0 } else { 38.0 }
}

/// The picture never goes quite black, or one would look for the phone in vain.
pub const DARKEST: u8 = 15;

/// How far up the slider a brightness stands, 0 to 1, and back.
fn along(p: u8) -> f32 {
    (p.clamp(DARKEST, 100) - DARKEST) as f32 / (100 - DARKEST) as f32
}

fn level(k: f32) -> u8 {
    (DARKEST as f32 + k.clamp(0.0, 1.0) * (100 - DARKEST) as f32).round() as u8
}

/// Where the track of the slider begins and ends, from the top of its place.
const TRACK: (f32, f32) = (34.0, 94.0);

/// How big a button is and where each one starts, for a bar that is at most `most` high.
fn sizes(scale: f32, most: i32) -> (f32, Vec<f32>, i32, i32) {
    let gaps = BUTTONS.iter().filter(|b| b.2).count() as f32;
    let high = |s: f32| 12.0 * s + BUTTONS.iter().map(|b| tall(b.0)).sum::<f32>() * s + gaps * 11.0 * s;
    let s = if high(scale) > most as f32 { (scale * most as f32 / high(scale)).max(scale * 0.62) } else { scale };
    let mut y = 6.0 * s;
    let tops = BUTTONS
        .iter()
        .map(|b| {
            y += if b.2 { 11.0 * s } else { 0.0 };
            let t = y;
            y += tall(b.0) * s;
            t
        })
        .collect();
    (s, tops, (48.0 * s).round() as i32, high(s).round() as i32)
}

/// Right of the phone, or left of it where there is no room, or else on its edge.
fn beside(phone: &RECT, room: &RECT, w: i32, h: i32, gap: i32) -> (i32, i32) {
    let x = if phone.right + gap + w <= room.right {
        phone.right + gap
    } else if phone.left - gap - w >= room.left {
        phone.left - gap - w
    } else {
        phone.right.min(room.right) - w - gap
    };
    let top = phone.top + ((phone.bottom - phone.top - h) / 2).max(0);
    (x, top.min(room.bottom - h).max(room.top))
}

/// Next to the phone's picture in the middle of a monitor it fills.
fn in_full(mon: &RECT, aspect: f32, w: i32, gap: i32) -> i32 {
    let (mw, mh) = ((mon.right - mon.left) as f32, (mon.bottom - mon.top) as f32);
    let half = (mh * aspect).min(mw) / 2.0;
    (((mon.left + mon.right) as f32 / 2.0 + half) as i32 + gap).min(mon.right - w - gap)
}

// ---- the bar

struct Bar {
    phone: HWND,
    win: HWND,
    tip: HWND,
    /// a dark layer over the picture, which the mouse goes through
    veil: HWND,
    wish: Arc<Mutex<Wish>>,
    tell: Box<dyn Fn(News)>,
    docked: Arc<AtomicBool>,
    /// button under the pointer, and the one held down
    over: Option<usize>,
    held: Option<usize>,
    /// parts of a notch of the wheel that are not a whole one yet
    wheel: i32,
    /// the slider is held, and when it last told
    slide: Option<Instant>,
    /// size it was drawn for: scale, tops, width, height
    size: (f32, Vec<f32>, i32, i32),
    at: (i32, i32),
    drawn: Option<(Wish, Option<usize>, Option<usize>, i32, i32)>,
    aspect: f32,
    /// the user is moving the phone's window: how big it was at the start
    dragged: Option<(i32, i32)>,
    /// and is over the window of IVY Toolbox with it: 1 left, 2 middle, 3 right
    home: u8,
    /// the side it sits on
    side: u8,
    /// its frame, kept while it has none
    frame: isize,
    /// our window is being moved or resized: Windows paints the phone's picture into it meanwhile
    ride: Option<isize>,
}

/// What the rest of the program wants from the bar and the phone's window.
#[derive(Clone, PartialEq)]
pub struct Wish {
    pub look: Look,
    pub zoom: f32,
    pub bar: bool,
    pub recording: bool,
    /// a tick on this button for a moment
    pub done: Option<(&'static str, Instant)>,
    /// the phone belongs inside the window of IVY Toolbox: which one that is, and the place for it there
    pub inside: bool,
    pub home: isize,
    pub slot: Option<[i32; 4]>,
    /// which side that is, and where the middle one begins and ends
    pub side: u8,
    pub zones: [i32; 2],
    /// it is pulled out with the mouse right now
    pub pull: bool,
    /// where it floats when it is not inside
    pub free: Option<Place>,
    pub top: bool,
    /// the phone's own screen is dark
    pub dark: bool,
    /// how bright the picture here is, in percent; 100 = as the phone sends it
    pub bright: u8,
    /// no flying, for people who like it still
    pub calm: bool,
}

impl Wish {
    pub fn new(look: Look, zoom: f32) -> Wish {
        Wish { look, zoom, bar: true, recording: false, done: None, inside: false, home: 0, slot: None, side: 3, zones: [0; 2], pull: false, free: None, top: false, dark: false, bright: 100, calm: false }
    }
}

thread_local! { static BAR: RefCell<Option<Bar>> = const { RefCell::new(None) }; }

const CLASS: PCWSTR = w!("IvyTouchBar");
const VEIL: PCWSTR = w!("IvyTouchVeil");
const WM_LOOK: u32 = WM_APP + 1;
const WM_FOLLOW: u32 = WM_APP + 2;
const WM_DRAG: u32 = WM_APP + 3;
const WM_RIDE: u32 = WM_APP + 4;

/// The phone's window while it belongs to ours. Windows would destroy it together with ours.
static OWNED: AtomicIsize = AtomicIsize::new(0);

/// The phone's place in our window goes straight to the bar that is there, not through the thread that talks to the phone.
static NOW: Mutex<Option<(Arc<Mutex<Wish>>, Arc<AtomicIsize>)>> = Mutex::new(None);

pub fn slot(home: isize, slot: Option<[i32; 4]>, zones: [i32; 2]) {
    if let Some((wish, win)) = &*NOW.lock().unwrap() {
        {
            let mut w = wish.lock().unwrap();
            (w.home, w.slot, w.zones) = (home, slot, zones);
        }
        let h = win.load(Relaxed);
        if h != 0 {
            unsafe {
                let _ = PostMessageW(Some(HWND(h as *mut _)), WM_FOLLOW, WPARAM(0), LPARAM(0));
            }
        }
    }
}

/// A place beside all monitors for a window of this size, as near to the monitor it is on as it can be. Near another
/// one with another scaling it would be told to change its size.
pub(crate) unsafe fn aside(r: &RECT) -> (i32, i32) {
    let all = [SM_XVIRTUALSCREEN, SM_YVIRTUALSCREEN, SM_CXVIRTUALSCREEN, SM_CYVIRTUALSCREEN].map(|m| GetSystemMetrics(m));
    let (w, h) = (r.right - r.left, r.bottom - r.top);
    let mine = MonitorFromRect(r, MONITOR_DEFAULTTONEAREST);
    let list = [(r.left, all[1] - h - 8), (r.left, all[1] + all[3] + 8), (all[0] + all[2] + 8, r.top), (all[0] - w - 8, r.top)];
    list.into_iter().find(|(x, y)| MonitorFromRect(&RECT { left: *x, top: *y, right: x + w, bottom: y + h }, MONITOR_DEFAULTTONEAREST) == mine).unwrap_or(list[0])
}

/// Lets go of the phone's window at once, before ours is closed.
pub fn let_go() {
    let h = OWNED.swap(0, Relaxed);
    if h != 0 {
        unsafe {
            let h = HWND(h as *mut _);
            let _ = ShowWindowAsync(h, SW_HIDE);
            SetWindowLongPtrW(h, GWLP_HWNDPARENT, 0);
        }
    }
}

pub(crate) fn frame_of(h: HWND) -> RECT {
    let mut r = RECT::default();
    unsafe {
        if DwmGetWindowAttribute(h, DWMWA_EXTENDED_FRAME_BOUNDS, &mut r as *mut _ as *mut _, 16).is_err() {
            let _ = GetWindowRect(h, &mut r);
        }
    }
    r
}

pub(crate) fn rect_of(h: HWND) -> RECT {
    let mut r = RECT::default();
    unsafe {
        let _ = GetWindowRect(h, &mut r);
    }
    r
}

fn monitor_of(h: HWND) -> MONITORINFO {
    let mut i = MONITORINFO { cbSize: std::mem::size_of::<MONITORINFO>() as u32, ..Default::default() };
    unsafe {
        let _ = GetMonitorInfoW(MonitorFromWindow(h, MONITOR_DEFAULTTONEAREST), &mut i);
    }
    i
}

fn framed(h: HWND) -> bool {
    unsafe { GetWindowLongW(h, GWL_STYLE) as u32 & WS_CAPTION.0 == WS_CAPTION.0 }
}

/// Full screen, on purpose: not just big.
pub(crate) fn fills(h: HWND) -> bool {
    let (r, m) = (rect_of(h), monitor_of(h).rcMonitor);
    !framed(h) && r.left <= m.left && r.top <= m.top && r.right >= m.right && r.bottom >= m.bottom
}

/// The inside of the phone's window, unless it is full screen, maximized or minimized.
fn inside(h: HWND) -> Option<Place> {
    unsafe {
        if IsIconic(h).as_bool() || IsZoomed(h).as_bool() || fills(h) {
            return None;
        }
        let (mut r, mut p) = (RECT::default(), POINT::default());
        GetClientRect(h, &mut r).ok()?;
        let _ = ClientToScreen(h, &mut p);
        (r.right > 40 && r.bottom > 40).then_some(Place { x: p.x, y: p.y, w: r.right, h: r.bottom })
    }
}

/// A place inside our window, as it lies on the screen. Nothing when that window is not to be seen.
pub(crate) fn on_screen(home: isize, slot: [i32; 4]) -> Option<RECT> {
    let h = HWND(home as *mut _);
    unsafe {
        if home == 0 || !IsWindow(Some(h)).as_bool() || IsIconic(h).as_bool() {
            return None;
        }
        let mut p = POINT { x: slot[0], y: slot[1] };
        let _ = ClientToScreen(h, &mut p);
        Some(RECT { left: p.x, top: p.y, right: p.x + slot[2], bottom: p.y + slot[3] })
    }
}

fn holds(r: &RECT, p: POINT) -> bool {
    p.x >= r.left && p.x < r.right && p.y >= r.top && p.y < r.bottom
}

/// Left, middle or right (1 to 3), for a pointer this far into our window.
fn side_at(x: i32, wide: i32, zones: [i32; 2]) -> u8 {
    // Before the page has said where its middle is, thirds will do.
    let [a, b] = if zones[0] > 0 && zones[1] > zones[0] && zones[1] < wide { zones } else { [wide * 42 / 100, wide * 71 / 100] };
    1 + (x >= a) as u8 + (x >= b) as u8
}

/// Over which side of our window the pointer is, with nothing but the phone in between. 0: not over it.
unsafe fn over_home(phone: HWND, home: isize, zones: [i32; 2]) -> u8 {
    if !above_home(phone, home) {
        return 0;
    }
    let (h, mut p, mut r) = (HWND(home as *mut _), POINT::default(), RECT::default());
    let _ = GetCursorPos(&mut p);
    let _ = ScreenToClient(h, &mut p);
    let _ = GetClientRect(h, &mut r);
    side_at(p.x, r.right, zones)
}

unsafe fn above_home(phone: HWND, home: isize) -> bool {
    let mut p = POINT::default();
    let _ = GetCursorPos(&mut p);
    above_at(phone, home, p)
}

/// The same for any window that is carried, and any place of the pointer.
pub(crate) unsafe fn above_at(phone: HWND, home: isize, p: POINT) -> bool {
    let target = HWND(home as *mut _);
    if home == 0 || !IsWindowVisible(target).as_bool() || IsIconic(target).as_bool() || !holds(&frame_of(target), p) {
        return false;
    }
    let mut h = phone;
    for _ in 0..400 {
        h = match GetWindow(h, GW_HWNDNEXT) {
            Ok(n) => n,
            Err(_) => return false,
        };
        if h == target {
            return true;
        }
        let ex = GetWindowLongW(h, GWL_EXSTYLE) as u32;
        let mut cloaked = 0u32;
        let _ = DwmGetWindowAttribute(h, DWMWA_CLOAKED, &mut cloaked as *mut _ as *mut _, 4);
        // Windows the mouse goes through, and our own bar, are not in the way.
        if IsWindowVisible(h).as_bool() && cloaked == 0 && ex & (WS_EX_TRANSPARENT.0 | WS_EX_NOACTIVATE.0) == 0 && holds(&frame_of(h), p) {
            return false;
        }
    }
    false
}

/// Comes in fast, goes a little too far and settles, as if a magnet caught it.
pub(crate) fn snap(k: f32) -> f32 {
    let (k, c) = (k.clamp(0.0, 1.0) - 1.0, 1.35);
    1.0 + (c + 1.0) * k * k * k + c * k * k
}

pub(crate) fn glide(k: f32) -> f32 {
    1.0 - (1.0 - k.clamp(0.0, 1.0)).powi(3)
}

pub(crate) fn between(a: &RECT, b: &RECT, place: f32, size: f32) -> RECT {
    let m = |a: i32, b: i32, k: f32| (a as f32 + (b - a) as f32 * k).round() as i32;
    let (w, h) = (m(a.right - a.left, b.right - b.left, size).max(40), m(a.bottom - a.top, b.bottom - b.top, size).max(40));
    // The middle flies, so growing and shrinking looks even on all sides.
    let (x, y) = (m(a.left + a.right, b.left + b.right, place) / 2, m(a.top + a.bottom, b.top + b.bottom, place) / 2);
    RECT { left: x - w / 2, top: y - h / 2, right: x - w / 2 + w, bottom: y - h / 2 + h }
}

const FRAME: u32 = WS_CAPTION.0 | WS_THICKFRAME.0 | WS_SYSMENU.0 | WS_MINIMIZEBOX.0 | WS_MAXIMIZEBOX.0;

impl Bar {
    unsafe fn put(&self, r: &RECT, more: SET_WINDOW_POS_FLAGS) {
        let _ = SetWindowPos(self.phone, None, r.left, r.top, r.right - r.left, r.bottom - r.top, SWP_NOZORDER | SWP_NOACTIVATE | SWP_NOOWNERZORDER | more);
    }

    fn slot(&self) -> Option<RECT> {
        let w = self.wish.lock().unwrap();
        on_screen(w.home, w.slot?)
    }

    /// Flies to where `to` says, which may move meanwhile.
    unsafe fn fly(&self, to: impl Fn() -> Option<RECT>, calm: bool) {
        let (from, start) = (rect_of(self.phone), Instant::now());
        while !calm {
            let k = start.elapsed().as_secs_f32() / 0.34;
            let Some(r) = to().filter(|_| k < 1.0) else { break };
            self.put(&between(&from, &r, snap(k), glide(k)), SWP_ASYNCWINDOWPOS);
            // One step for every picture of the monitor.
            if DwmFlush().is_err() {
                std::thread::sleep(Duration::from_millis(8));
            }
        }
        if let Some(r) = to() {
            self.put(&r, Default::default());
        }
    }

    unsafe fn strip(&mut self) {
        let s = GetWindowLongPtrW(self.phone, GWL_STYLE);
        if s as u32 & WS_CAPTION.0 == WS_CAPTION.0 {
            self.frame = s;
            // The picture stays where it is, only the frame around it goes.
            let at = inside(self.phone);
            SetWindowLongPtrW(self.phone, GWL_STYLE, s & !(FRAME as isize) | WS_POPUP.0 as isize);
            let r = at.map_or_else(|| rect_of(self.phone), |p| RECT { left: p.x, top: p.y, right: p.x + p.w, bottom: p.y + p.h });
            self.put(&r, SWP_FRAMECHANGED);
            let round = DWMWCP_ROUND;
            let _ = DwmSetWindowAttribute(self.phone, DWMWA_WINDOW_CORNER_PREFERENCE, &round as *const _ as *const _, 4);
        }
    }

    /// Into our window: the frame goes, and the place there catches it.
    unsafe fn enter(&mut self, wish: &Wish) {
        if IsZoomed(self.phone).as_bool() || IsIconic(self.phone).as_bool() {
            let _ = ShowWindow(self.phone, SW_SHOWNOACTIVATE);
        }
        let _ = ShowWindow(self.win, SW_HIDE);
        self.drawn = None;
        self.strip();
        // From now on it stays in front of our window, goes along with it, and is no window of its own in the taskbar.
        let _ = SetWindowPos(self.phone, Some(HWND_NOTOPMOST), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
        SetWindowLongPtrW(self.phone, GWLP_HWNDPARENT, wish.home);
        OWNED.store(self.phone.0 as isize, Relaxed);
        let top = GetWindowLongW(HWND(wish.home as *mut _), GWL_EXSTYLE) as u32 & WS_EX_TOPMOST.0 != 0;
        let _ = SetWindowPos(self.phone, Some(if top { HWND_TOPMOST } else { HWND_TOP }), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
        self.docked.store(true, Relaxed);
        self.side = wish.side;
        self.fly(|| self.slot(), wish.calm);
        (self.tell)(News::Landed(true));
    }

    /// Out of it again, by itself or in the user's hand.
    unsafe fn leave(&mut self, wish: &Wish) {
        let was = rect_of(self.phone);
        OWNED.store(0, Relaxed);
        SetWindowLongPtrW(self.phone, GWLP_HWNDPARENT, 0);
        let _ = ShowWindow(self.phone, SW_SHOWNOACTIVATE);
        self.docked.store(false, Relaxed);
        if self.frame != 0 {
            SetWindowLongPtrW(self.phone, GWL_STYLE, self.frame);
        }
        let _ = SetWindowPos(self.phone, Some(if wish.top { HWND_TOPMOST } else { HWND_TOP }), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_FRAMECHANGED);
        // As big as it was when it floated last, with its frame around it.
        let p = wish.free.unwrap_or(Place { x: was.left - 60, y: was.top + 40, w: was.right - was.left, h: was.bottom - was.top });
        let mut f = RECT { left: 0, top: 0, right: (p.h as f32 * self.aspect).round() as i32, bottom: p.h };
        let _ = AdjustWindowRectExForDpi(&mut f, WINDOW_STYLE(GetWindowLongW(self.phone, GWL_STYLE) as u32), false, WINDOW_EX_STYLE(GetWindowLongW(self.phone, GWL_EXSTYLE) as u32), GetDpiForWindow(self.phone).max(96));
        let (w, h) = (f.right - f.left, f.bottom - f.top);
        if wish.pull {
            self.carry(&was, w, h, wish);
        } else {
            let to = RECT { left: p.x + f.left, top: p.y + f.top, right: p.x + f.left + w, bottom: p.y + f.top + h };
            self.fly(|| Some(to), wish.calm);
            (self.tell)(News::Landed(false));
        }
    }

    /// Hangs on the pointer until the button is let go.
    unsafe fn carry(&mut self, was: &RECT, w: i32, h: i32, wish: &Wish) {
        let button = if GetSystemMetrics(SM_SWAPBUTTON) != 0 { VK_RBUTTON } else { VK_LBUTTON };
        let start = Instant::now();
        let mut over = 0;
        loop {
            let mut p = POINT::default();
            let _ = GetCursorPos(&mut p);
            // Held at the middle of its title bar.
            let hang = RECT { left: p.x - w / 2, top: p.y - 16, right: p.x - w / 2 + w, bottom: p.y - 16 + h };
            let k = if wish.calm { 1.0 } else { glide(start.elapsed().as_secs_f32() / 0.2) };
            self.put(&between(was, &hang, k, k), SWP_ASYNCWINDOWPOS);
            let (home, zones) = { let w = self.wish.lock().unwrap(); (w.home, w.zones) };
            let now = over_home(self.phone, home, zones);
            if now != over {
                over = now;
                (self.tell)(News::Over(over));
            }
            if GetAsyncKeyState(button.0 as i32) >= 0 || start.elapsed() > Duration::from_secs(60) {
                self.put(&hang, Default::default());
                break;
            }
            if DwmFlush().is_err() {
                std::thread::sleep(Duration::from_millis(8));
            }
        }
        (self.tell)(if over > 0 { News::Drop } else { News::Landed(false) });
    }

    /// Our window starts to move or to change its size. Two windows of two programs never move in the same picture of the
    /// monitor, so one would always trail behind. Until it is over, Windows itself paints the phone's live picture into our
    /// window, where it cannot come apart, and the real one waits beside the monitors.
    unsafe fn ride_on(&mut self) {
        let wish = self.wish.lock().unwrap().clone();
        let Some(r) = self.slot().filter(|_| self.docked.load(Relaxed) && self.ride.is_none() && !fills(self.phone)) else { return };
        let Ok(t) = DwmRegisterThumbnail(HWND(wish.home as *mut _), self.phone) else { return };
        self.ride = Some(t);
        self.ride_to(&wish);
        // It has to be there before the other one goes.
        let _ = DwmFlush();
        let (x, y) = aside(&r);
        let _ = SetWindowPos(self.phone, None, x, y, 0, 0, SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_NOOWNERZORDER | SWP_ASYNCWINDOWPOS);
    }

    unsafe fn ride_to(&self, wish: &Wish) {
        if let Some(t) = self.ride {
            let s = wish.slot.unwrap_or_default();
            let p = DWM_THUMBNAIL_PROPERTIES { dwFlags: DWM_TNP_RECTDESTINATION | DWM_TNP_VISIBLE | DWM_TNP_OPACITY | DWM_TNP_SOURCECLIENTAREAONLY, rcDestination: RECT { left: s[0], top: s[1], right: s[0] + s[2], bottom: s[1] + s[3] }, opacity: (wish.bright.max(DARKEST) as f32 * 2.55).round() as u8, fVisible: wish.slot.is_some().into(), fSourceClientAreaOnly: true.into(), ..Default::default() };
            let _ = DwmUpdateThumbnailProperties(t, &p);
        }
    }

    /// Over: the real window comes back below the painted one, which goes when that has drawn itself in its new size.
    unsafe fn ride_off(&mut self) {
        let Some(t) = self.ride.take() else { return };
        if let Some(r) = self.slot() {
            self.put(&r, Default::default());
        }
        for _ in 0..3 {
            let _ = DwmFlush();
        }
        let _ = DwmUnregisterThumbnail(t);
    }

    /// The phone's window in ours: does it have to come, go or move?
    unsafe fn settle(&mut self, wish: &Wish) -> bool {
        if !self.docked.load(Relaxed) {
            if wish.inside && self.dragged.is_none() && self.slot().is_some() && !fills(self.phone) {
                self.enter(wish);
            }
            return self.docked.load(Relaxed);
        }
        if !wish.inside {
            self.ride_off();
            self.leave(wish);
            return false;
        }
        if self.ride.is_some() {
            self.ride_to(wish);
            return true;
        }
        let Some(r) = self.slot() else {
            // Another page is open there.
            let _ = ShowWindow(self.phone, SW_HIDE);
            return true;
        };
        if !fills(self.phone) {
            let now = rect_of(self.phone);
            if framed(self.phone) {
                // Coming back from full screen it has put its frame on again.
                self.strip();
            }
            let shape = |r: &RECT| (r.right - r.left) as f32 / (r.bottom - r.top).max(1) as f32;
            // To another side: it flies there, as soon as the page has made the place.
            if wish.side != self.side {
                if now != r {
                    self.side = wish.side;
                    self.fly(|| self.slot(), wish.calm);
                    (self.tell)(News::Landed(true));
                }
            } else if now != r {
                if (shape(&now) > 1.0) != (shape(&r) > 1.0) {
                    // The phone was turned: the place has to get another shape.
                    self.aspect = shape(&now);
                    (self.tell)(News::Turned(self.aspect));
                }
                self.put(&r, Default::default());
            }
        }
        if !IsWindowVisible(self.phone).as_bool() {
            let _ = ShowWindow(self.phone, SW_SHOWNOACTIVATE);
        }
        true
    }

    /// Lays the dark layer exactly over the picture, or takes it away.
    unsafe fn shade(&self, wish: &Wish) {
        let (mut r, mut p) = (RECT::default(), POINT::default());
        // While our window is moved, Windows paints the picture itself, and darker.
        let show = wish.bright < 100 && self.ride.is_none() && IsWindowVisible(self.phone).as_bool() && !IsIconic(self.phone).as_bool() && GetClientRect(self.phone, &mut r).is_ok();
        if show {
            let _ = ClientToScreen(self.phone, &mut p);
            let _ = SetLayeredWindowAttributes(self.veil, COLORREF(0), 255 - (wish.bright.max(DARKEST) as f32 * 2.55).round() as u8, LWA_ALPHA);
            let _ = SetWindowPos(self.veil, None, p.x, p.y, r.right, r.bottom, SWP_NOZORDER | SWP_NOACTIVATE | SWP_NOOWNERZORDER | SWP_SHOWWINDOW);
        } else {
            let _ = ShowWindow(self.veil, SW_HIDE);
        }
    }

    fn fit(&mut self) {
        let wish = self.wish.lock().unwrap().clone();
        unsafe {
            let inside = self.settle(&wish);
            self.shade(&wish);
            if inside || !wish.bar || IsIconic(self.phone).as_bool() || !IsWindowVisible(self.phone).as_bool() {
                let _ = ShowWindow(self.win, SW_HIDE);
                self.drawn = None;
                return;
            }
            let (f, m) = (frame_of(self.phone), monitor_of(self.phone));
            let scale = GetDpiForWindow(self.phone).max(96) as f32 / 96.0 * wish.zoom.clamp(0.8, 1.6);
            let full = fills(self.phone);
            let room = if full { m.rcMonitor } else { m.rcWork };
            // A small phone window gets small buttons, down to a point.
            let most = (f.bottom - f.top).max((300.0 * scale) as i32).min(room.bottom - room.top - 8);
            self.size = sizes(scale, most);
            let (_, _, w, h) = self.size;
            let gap = (8.0 * scale) as i32;
            self.at = if full { (in_full(&m.rcMonitor, self.aspect, w, gap), (room.top + room.bottom - h) / 2) } else { beside(&f, &room, w, h, gap) };
            let key = (wish, self.over, self.held, w, h);
            if self.drawn.as_ref() == Some(&key) {
                let _ = SetWindowPos(self.win, None, self.at.0, self.at.1, 0, 0, SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_NOOWNERZORDER);
                return;
            }
            let grown = self.drawn.as_ref().is_none_or(|d| (d.3, d.4) != (w, h));
            self.draw(&key.0);
            self.drawn = Some(key);
            if grown {
                self.tips();
            }
            let _ = ShowWindow(self.win, SW_SHOWNOACTIVATE);
        }
    }

    unsafe fn draw(&self, wish: &Wish) {
        let (s, tops, w, h) = &self.size;
        let Some(mut c) = Canvas::new(*w, *h) else { return };
        let Look { ground, ink } = wish.look;
        c.block(0.0, 0.0, *w as f32, *h as f32, 12.0 * s, ground, 1.0);
        for (i, (name, _, gap)) in BUTTONS.iter().enumerate() {
            let y = tops[i];
            if *gap {
                c.block(12.0 * s, y - 6.0 * s, *w as f32 - 24.0 * s, 1.0f32.max(*s), 0.0, ink, 0.22);
            }
            // Pinned, or dark: the button stays pressed.
            let held = if *name == "pin" && wish.top || *name == "dark" && wish.dark { 0.34 } else { 0.0 };
            let k: f32 = if ["volume", "bright"].contains(name) { 0.0 } else if self.held == Some(i) { 0.3 } else if self.over == Some(i) { 0.16 } else { 0.0 };
            c.block(5.0 * s, y + 1.0, 38.0 * s, 38.0 * s - 2.0, 9.0 * s, ink, k.max(held));
            if *name == "bright" {
                let (x, top, end) = (*w as f32 / 2.0, y + TRACK.0 * s, y + TRACK.1 * s);
                let rays = (0..8).map(|i| (i as f32 * 45.0).to_radians()).map(|a| vec![(12.0 + 6.4 * a.sin(), 12.0 - 6.4 * a.cos()), (12.0 + 8.6 * a.sin(), 12.0 - 8.6 * a.cos())]);
                c.strokes(&rays.chain([arc((12.0, 12.0), 3.4, 0.0, 360.0)]).collect::<Vec<_>>(), ((*w as f32 - 23.0 * s) / 2.0, y + 6.0 * s), 23.0 / 24.0 * s, 1.8, ink);
                let at = end - (end - top) * along(wish.bright);
                c.block(x - 2.0 * s, top, 4.0 * s, end - top, 2.0 * s, ink, 0.28);
                c.block(x - 2.0 * s, at, 4.0 * s, end - at, 2.0 * s, ink, 1.0);
                let r = if self.slide.is_some() || self.over == Some(i) { 7.5 } else { 6.0 } * s;
                c.block(x - r, at - r, r * 2.0, r * 2.0, r, ink, 1.0);
                continue;
            }
            let on = *name == "record" && wish.recording;
            let done = wish.done.is_some_and(|d| d.0 == *name && d.1.elapsed() < DONE);
            let color = if on { [255, 84, 84] } else { ink };
            c.strokes(&drawing(if done { "done" } else { name }, on), ((*w as f32 - 23.0 * s) / 2.0, y + 7.5 * s), 23.0 / 24.0 * s, 1.8, color);
        }
        c.show(self.win, self.at.0, self.at.1);
    }

    /// Tells the tooltips where the buttons are.
    unsafe fn tips(&self) {
        for (i, (_, text, _)) in BUTTONS.iter().enumerate() {
            let mut t: Vec<u16> = text.encode_utf16().chain([0]).collect();
            let y = self.size.1[i] as i32;
            let mut info = TTTOOLINFOW { cbSize: std::mem::size_of::<TTTOOLINFOW>() as u32, uFlags: TTF_SUBCLASS, hwnd: self.win, uId: i, rect: RECT { left: 0, top: y, right: self.size.2, bottom: y + (tall(BUTTONS[i].0) * self.size.0) as i32 }, lpszText: PWSTR(t.as_mut_ptr()), ..Default::default() };
            let p = Some(LPARAM(&mut info as *mut _ as isize));
            SendMessageW(self.tip, TTM_DELTOOLW, None, p);
            SendMessageW(self.tip, TTM_ADDTOOLW, None, p);
        }
    }

    fn button(&self, y: i32) -> Option<usize> {
        self.size.1.iter().zip(BUTTONS).position(|(t, b)| (y as f32) >= *t && (y as f32) < t + tall(b.0) * self.size.0)
    }

    /// The slider follows the pointer. The phone is told ten times a second at most, and in the end.
    fn slid(&mut self, y: i32, last: bool) {
        let (Some(told), Some(i)) = (self.slide, BUTTONS.iter().position(|b| b.0 == "bright")) else { return };
        let Some(top) = self.size.1.get(i) else { return };
        let (a, z) = (top + TRACK.0 * self.size.0, top + TRACK.1 * self.size.0);
        let p = level((z - y as f32) / (z - a));
        self.wish.lock().unwrap().bright = p;
        if last || told.elapsed() > Duration::from_millis(100) {
            self.slide = Some(Instant::now());
            (self.tell)(News::Bright(p));
        }
        self.fit();
    }

    /// Whole notches of the wheel. Touchpads and fine wheels send parts of one.
    fn notches(&mut self, delta: i32) -> i32 {
        if (delta > 0) != (self.wheel > 0) {
            self.wheel = 0;
        }
        self.wheel += delta;
        let n = self.wheel / 120;
        self.wheel -= n * 120;
        n
    }
}

const DONE: Duration = Duration::from_millis(1400);

fn with(f: impl FnOnce(&mut Bar)) {
    BAR.with(|b| {
        // Windows may call back in while we are at it; then the call under way does the work.
        if let Ok(mut b) = b.try_borrow_mut() {
            if let Some(b) = b.as_mut() {
                f(b);
            }
        }
    });
}

unsafe extern "system" fn proc(h: HWND, m: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    let y = (lp.0 >> 16) as i16 as i32;
    match m {
        WM_MOUSEACTIVATE => return LRESULT(MA_NOACTIVATE as isize),
        WM_MOUSEMOVE => with(|b| {
            if b.slide.is_some() {
                return b.slid(y, false);
            }
            let over = b.button(y);
            if b.over.is_none() {
                let mut t = TRACKMOUSEEVENT { cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: h, dwHoverTime: 0 };
                let _ = TrackMouseEvent(&mut t);
            }
            if b.over != over {
                b.over = over;
                b.fit();
            }
        }),
        // WM_MOUSELEAVE
        0x02A3 => with(|b| {
            (b.over, b.held) = (None, None);
            b.fit();
        }),
        WM_LBUTTONDOWN => with(|b| {
            b.held = b.button(y);
            if b.held.is_some_and(|i| BUTTONS[i].0 == "bright") {
                // Held on to, also when the pointer leaves the narrow bar.
                SetCapture(h);
                (b.held, b.slide) = (None, Instant::now().checked_sub(Duration::from_secs(1)).or(Some(Instant::now())));
                return b.slid(y, false);
            }
            b.fit();
        }),
        WM_LBUTTONUP => with(|b| {
            if b.slide.is_some() {
                b.slid(y, true);
                b.slide = None;
                let _ = ReleaseCapture();
                return b.fit();
            }
            let hit = b.held.take().filter(|i| b.button(y) == Some(*i) && BUTTONS[*i].0 != "volume");
            b.fit();
            if let Some(i) = hit {
                (b.tell)(News::Press(BUTTONS[i].0));
            }
        }),
        // Anywhere on the bar: the phone's volume.
        WM_MOUSEWHEEL => with(|b| {
            let n = b.notches((wp.0 >> 16) as i16 as i32);
            if n != 0 {
                (b.tell)(News::Wheel(n));
            }
        }),
        WM_LOOK => {
            with(|b| b.fit());
            // Take the tick away again.
            SetTimer(Some(h), 1, DONE.as_millis() as u32 + 60, None);
        }
        WM_TIMER if wp.0 == 2 => {
            let _ = KillTimer(Some(h), 2);
            with(|b| {
                b.ride_off();
                b.fit();
            });
        }
        WM_TIMER => {
            let _ = KillTimer(Some(h), 1);
            with(|b| {
                b.wish.lock().unwrap().done = None;
                b.fit();
            });
        }
        WM_FOLLOW => with(|b| {
            if let Some(p) = inside(b.phone).filter(|_| !b.docked.load(Relaxed)) {
                b.aspect = p.w as f32 / p.h as f32;
            }
            // Moved by hand, not pulled at its edges: does it come to our window?
            if let Some(size) = b.dragged {
                let (r, (home, zones)) = (rect_of(b.phone), { let w = b.wish.lock().unwrap(); (w.home, w.zones) });
                let over = if (r.right - r.left, r.bottom - r.top) == size { over_home(b.phone, home, zones) } else { 0 };
                if over != b.home {
                    b.home = over;
                    (b.tell)(News::Over(over));
                }
            }
            b.fit();
        }),
        // The user starts or stops moving the phone's window.
        WM_DRAG => with(|b| {
            let r = rect_of(b.phone);
            b.dragged = (wp.0 == 1 && !b.docked.load(Relaxed)).then_some((r.right - r.left, r.bottom - r.top));
            if wp.0 == 0 && std::mem::take(&mut b.home) > 0 {
                (b.tell)(News::Drop);
            }
        }),
        WM_RIDE if wp.0 == 1 => {
            let _ = KillTimer(Some(h), 2);
            with(|b| b.ride_on());
        }
        // The page needs a moment for its last size.
        WM_RIDE => {
            SetTimer(Some(h), 2, 140, None);
        }
        WM_DESTROY => PostQuitMessage(0),
        _ => return DefWindowProcW(h, m, wp, lp),
    }
    LRESULT(0)
}

unsafe extern "system" fn moved(_: HWINEVENTHOOK, event: u32, h: HWND, object: i32, _: i32, _: u32, _: u32) {
    if object != OBJID_WINDOW.0 {
        return;
    }
    let found = BAR.with(|b| b.try_borrow().ok().and_then(|b| b.as_ref().map(|b| (b.win, b.phone == h, b.wish.try_lock().is_ok_and(|w| w.home == h.0 as isize)))));
    let Some((w, phone, home)) = found.filter(|f| f.1 || f.2) else { return };
    match event {
        EVENT_OBJECT_DESTROY if phone => {
            let _ = PostMessageW(Some(w), WM_CLOSE, WPARAM(0), LPARAM(0));
        }
        EVENT_SYSTEM_MOVESIZESTART | EVENT_SYSTEM_MOVESIZEEND if phone => {
            let _ = PostMessageW(Some(w), WM_DRAG, WPARAM((event == EVENT_SYSTEM_MOVESIZESTART) as usize), LPARAM(0));
        }
        EVENT_SYSTEM_MOVESIZESTART | EVENT_SYSTEM_MOVESIZEEND => {
            let _ = PostMessageW(Some(w), WM_RIDE, WPARAM((event == EVENT_SYSTEM_MOVESIZESTART) as usize), LPARAM(0));
        }
        _ if phone || home => {
            // Many of these come while it is dragged; the newest place counts.
            let mut m = MSG::default();
            while PeekMessageW(&mut m, Some(w), WM_FOLLOW, WM_FOLLOW, PM_REMOVE).as_bool() {}
            let _ = PostMessageW(Some(w), WM_FOLLOW, WPARAM(0), LPARAM(0));
        }
        _ => {}
    }
}

unsafe extern "system" fn seek(h: HWND, out: LPARAM) -> BOOL {
    let o = &mut *(out.0 as *mut (u32, HWND));
    let mut pid = 0;
    GetWindowThreadProcessId(h, Some(&mut pid));
    let mut name = [0u16; 32];
    let n = GetClassNameW(h, &mut name) as usize;
    if pid == o.0 && IsWindowVisible(h).as_bool() && String::from_utf16_lossy(&name[..n]).starts_with("SDL") {
        o.1 = h;
        return FALSE;
    }
    TRUE
}

fn window_of(pid: u32) -> Option<HWND> {
    let mut o = (pid, HWND::default());
    unsafe {
        let _ = EnumWindows(Some(seek), LPARAM(&mut o as *mut _ as isize));
    }
    (!o.1.is_invalid()).then_some(o.1)
}

unsafe fn class(name: PCWSTR, f: WNDPROC) -> HINSTANCE {
    let inst: HINSTANCE = GetModuleHandleW(None).unwrap_or_default().into();
    RegisterClassW(&WNDCLASSW { lpfnWndProc: f, hInstance: inst, lpszClassName: name, hCursor: LoadCursorW(None, IDC_HAND).unwrap_or_default(), ..Default::default() });
    inst
}

unsafe extern "system" fn veil_proc(h: HWND, m: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    DefWindowProcW(h, m, wp, lp)
}

/// A plain black class for the layer.
unsafe fn class_named(name: PCWSTR, inst: HINSTANCE) -> PCWSTR {
    RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(veil_proc), hInstance: inst, lpszClassName: name, hbrBackground: HBRUSH(GetStockObject(BLACK_BRUSH).0), ..Default::default() });
    name
}

/// The bar of one phone window. It goes when the window does, or when this is dropped.
pub struct Dock {
    win: Arc<AtomicIsize>,
    phone: Arc<AtomicIsize>,
    docked: Arc<AtomicBool>,
    pub wish: Arc<Mutex<Wish>>,
}

impl Dock {
    /// Waits for the window of this scrcpy and stays with it.
    pub fn follow(pid: u32, wish: Wish, tell: impl Fn(News) + Send + 'static) -> Dock {
        let d = Dock { win: Default::default(), phone: Default::default(), docked: Default::default(), wish: Arc::new(Mutex::new(wish)) };
        *NOW.lock().unwrap() = Some((d.wish.clone(), d.win.clone()));
        let (win, phone, docked, wish) = (d.win.clone(), d.phone.clone(), d.docked.clone(), d.wish.clone());
        let run = move || unsafe {
            let start = Instant::now();
            let found = loop {
                if let Some(h) = window_of(pid) {
                    break h;
                }
                if start.elapsed() > Duration::from_secs(25) || phone.load(Relaxed) < 0 {
                    return;
                }
                std::thread::sleep(Duration::from_millis(30));
            };
            phone.store(found.0 as isize, Relaxed);
            // Its title bar in the color of the theme, like our own.
            let Look { ground: [r, g, b], ink } = wish.lock().unwrap().look;
            crate::sys::frame_color(found.0 as isize, &format!("#{r:02x}{g:02x}{b:02x}"), ink[0] < 128);
            let inst = class(CLASS, Some(proc));
            // It belongs to the phone's window: always in front of it, minimized and closed with it.
            let Ok(h) = CreateWindowExW(WS_EX_LAYERED | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE, CLASS, w!("IVY Touch buttons"), WS_POPUP, 0, 0, 0, 0, Some(found), None, Some(inst), None) else { return };
            let _ = InitCommonControlsEx(&INITCOMMONCONTROLSEX { dwSize: 8, dwICC: ICC_BAR_CLASSES });
            let tip = CreateWindowExW(WS_EX_TOPMOST, w!("tooltips_class32"), PCWSTR::null(), WS_POPUP | WINDOW_STYLE(TTS_ALWAYSTIP | TTS_NOPREFIX), 0, 0, 0, 0, Some(h), None, Some(inst), None).unwrap_or_default();
            let veil = CreateWindowExW(WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE, class_named(VEIL, inst), w!("IVY Touch dark layer"), WS_POPUP, 0, 0, 0, 0, Some(found), None, Some(inst), None).unwrap_or_default();
            let aspect = inside(found).map_or(0.46, |p| p.w as f32 / p.h as f32);
            tell(News::Turned(aspect));
            tell(News::Window);
            BAR.with(|b| *b.borrow_mut() = Some(Bar { phone: found, win: h, tip, veil, wish, tell: Box::new(tell), docked, over: None, held: None, wheel: 0, slide: None, size: (1.0, vec![], 0, 0), at: (0, 0), drawn: None, aspect, dragged: None, home: 0, side: 0, frame: 0, ride: None }));
            let me = windows::Win32::System::Threading::GetCurrentProcessId();
            let hooks = [(EVENT_OBJECT_LOCATIONCHANGE, EVENT_OBJECT_LOCATIONCHANGE, pid), (EVENT_SYSTEM_MOVESIZESTART, EVENT_SYSTEM_MOVESIZEEND, pid), (EVENT_SYSTEM_MINIMIZESTART, EVENT_SYSTEM_MINIMIZEEND, pid), (EVENT_OBJECT_DESTROY, EVENT_OBJECT_HIDE, pid), (EVENT_OBJECT_LOCATIONCHANGE, EVENT_OBJECT_LOCATIONCHANGE, me), (EVENT_SYSTEM_MOVESIZESTART, EVENT_SYSTEM_MOVESIZEEND, me)]
                .map(|(a, z, who)| SetWinEventHook(a, z, None, Some(moved), who, 0, WINEVENT_OUTOFCONTEXT));
            win.store(h.0 as isize, Relaxed);
            let _ = PostMessageW(Some(h), WM_FOLLOW, WPARAM(0), LPARAM(0));
            let mut m = MSG::default();
            while GetMessageW(&mut m, None, 0, 0).as_bool() {
                let _ = TranslateMessage(&m);
                DispatchMessageW(&m);
            }
            win.store(0, Relaxed);
            let _ = OWNED.compare_exchange(found.0 as isize, 0, Relaxed, Relaxed);
            for k in hooks {
                let _ = UnhookWinEvent(k);
            }
            // What Windows painted for it goes with it.
            if let Some(t) = BAR.with(|b| b.borrow_mut().take()).and_then(|b| b.ride) {
                let _ = DwmUnregisterThumbnail(t);
            }
        };
        let _ = std::thread::Builder::new().name("touch bar".into()).spawn(run);
        d
    }

    fn phone(&self) -> Option<HWND> {
        let h = self.phone.load(Relaxed);
        (h > 0).then_some(HWND(h as *mut _)).filter(|h| unsafe { IsWindow(Some(*h)) }.as_bool())
    }

    /// It sits in the window of IVY Toolbox.
    pub fn docked(&self) -> bool {
        self.docked.load(Relaxed)
    }

    fn post(&self, m: u32) {
        let h = self.win.load(Relaxed);
        if h != 0 {
            unsafe {
                let _ = PostMessageW(Some(HWND(h as *mut _)), m, WPARAM(0), LPARAM(0));
            }
        }
    }

    #[cfg(test)]
    fn post2(&self, m: u32, w: usize) {
        unsafe {
            let _ = PostMessageW(Some(HWND(self.win.load(Relaxed) as *mut _)), m, WPARAM(w), LPARAM(0));
        }
    }

    /// Draws the bar anew after `wish` was changed.
    pub fn change(&self, f: impl FnOnce(&mut Wish)) {
        f(&mut self.wish.lock().unwrap());
        self.post(WM_LOOK);
    }

    /// The same for everything about places, which comes often and needs no drawing.
    pub fn place_at(&self, f: impl FnOnce(&mut Wish)) {
        f(&mut self.wish.lock().unwrap());
        self.post(WM_FOLLOW);
    }

    /// Where it floats; nothing while it sits in our window.
    pub fn place(&self) -> Option<Place> {
        inside(self.phone()?).filter(|_| !self.docked())
    }

    /// Asks the phone's window to close, as its own cross would.
    pub fn close(&self) -> bool {
        self.phone().is_some_and(|h| unsafe { PostMessageW(Some(h), WM_CLOSE, WPARAM(0), LPARAM(0)) }.is_ok())
    }

    pub fn front(&self) {
        if let Some(h) = self.phone() {
            unsafe {
                if IsIconic(h).as_bool() {
                    let _ = ShowWindow(h, SW_RESTORE);
                }
                let _ = SetForegroundWindow(h);
            }
        }
    }

    pub fn on_top(&self, v: bool) {
        if let Some(h) = self.phone().filter(|_| !self.docked()) {
            unsafe {
                let _ = SetWindowPos(h, Some(if v { HWND_TOPMOST } else { HWND_NOTOPMOST }), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
            }
        }
    }

    /// Presses these keys for the phone's window, the first ones held: Windows number and place on the keyboard.
    fn keys(&self, list: &[(u16, u32)]) {
        if let Some(h) = self.phone() {
            let at = |place: u32| (place & 0xff) << 16 | (place >> 8 & 1) << 24 | 1;
            unsafe {
                for (key, place) in list {
                    let _ = PostMessageW(Some(h), WM_KEYDOWN, WPARAM(*key as usize), LPARAM(at(*place) as isize));
                }
                for (key, place) in list.iter().rev() {
                    let _ = PostMessageW(Some(h), WM_KEYUP, WPARAM(*key as usize), LPARAM((at(*place) | 0xC000_0000) as i32 as isize));
                }
            }
        }
    }

    pub fn full(&self) {
        self.keys(&[(VK_F11.0, 0x57)]);
    }

    /// The phone's own screen dark or on again, by scrcpy's own shortcut. So scrcpy knows, and puts the screen on again
    /// in the end, whatever happens. `hold` is the key it listens to.
    pub fn dark(&self, v: bool, hold: &str) {
        let hold = if hold == "lalt" { (0xA4, 0x38) } else { (0xA3, 0x11d) };
        let o = (0x4F, 0x18);
        if v {
            return self.keys(&[hold, o]);
        }
        // SDL lets go of a Shift that Windows does not know to be down. So for a moment Windows does.
        let Some(h) = self.phone() else { return };
        unsafe {
            let (me, its) = (GetCurrentThreadId(), GetWindowThreadProcessId(h, None));
            let together = AttachThreadInput(me, its, true).as_bool();
            let shift = |down: u8| {
                let mut s = [0u8; 256];
                if GetKeyboardState(&mut s).is_ok() {
                    (s[0x10], s[0xA0]) = (down, down);
                    let _ = SetKeyboardState(&s);
                }
            };
            shift(0x80);
            self.keys(&[hold, (0xA0, 0x2a), o]);
            std::thread::sleep(Duration::from_millis(60));
            shift(0);
            if together {
                let _ = AttachThreadInput(me, its, false);
            }
        }
    }
}

impl Drop for Dock {
    fn drop(&mut self) {
        // Still waiting for the window: stop that.
        if self.phone.load(Relaxed) == 0 {
            self.phone.store(-1, Relaxed);
        }
        self.post(WM_CLOSE);
        let mut now = NOW.lock().unwrap();
        if now.as_ref().is_some_and(|n| Arc::ptr_eq(&n.0, &self.wish)) {
            *now = None;
        }
    }
}

/// Is this place still on one of the monitors? At least a good piece of its top has to be.
pub fn on_a_monitor(p: &Place) -> bool {
    let r = RECT { left: p.x + p.w / 4, top: p.y - 20, right: p.x + p.w * 3 / 4, bottom: p.y + 20 };
    unsafe { !MonitorFromRect(&r, MONITOR_DEFAULTTONULL).is_invalid() }
}

/// How often the main monitor shows a new picture, per second.
pub fn monitor_rate() -> u32 {
    let mut m = DEVMODEW { dmSize: std::mem::size_of::<DEVMODEW>() as u16, ..Default::default() };
    unsafe {
        let _ = EnumDisplaySettingsW(PCWSTR::null(), ENUM_CURRENT_SETTINGS, &mut m);
    }
    m.dmDisplayFrequency.max(60)
}

// ---- the card while the phone is away

struct Note {
    text: Arc<Mutex<(String, String)>>,
    look: Look,
    tell: Box<dyn Fn(News)>,
    scale: f32,
    close: RECT,
}

thread_local! { static NOTE: RefCell<Option<Note>> = const { RefCell::new(None) }; }

const CARD: PCWSTR = w!("IvyTouchCard");

impl Note {
    unsafe fn draw(&mut self, h: HWND) {
        let (s, Look { ground, ink }) = (self.scale, self.look);
        let (title, text) = self.text.lock().unwrap().clone();
        let mut at = RECT::default();
        let _ = GetWindowRect(h, &mut at);
        let (w, tall) = (at.right - at.left, at.bottom - at.top);
        let Some(mut c) = Canvas::new(w, tall) else { return };
        // Windows writes without caring for see-through pixels, so the ground is laid first and the corners cut last.
        let solid = u32::from_le_bytes([ground[2], ground[1], ground[0], 255]);
        c.pixels().fill(solid);
        let rgb = |a: f32| {
            let m = |i: usize| (ink[i] as f32 * a + ground[i] as f32 * (1.0 - a)) as u32;
            COLORREF(m(0) | m(1) << 8 | m(2) << 16)
        };
        SetBkMode(c.dc, TRANSPARENT);
        let pad = (20.0 * s) as i32;
        let write = |text: &str, size: f32, weight: i32, color: COLORREF, r: &mut RECT| {
            let f = CreateFontW(-(size * s) as i32, 0, 0, 0, weight, 0, 0, 0, DEFAULT_CHARSET, OUT_DEFAULT_PRECIS, CLIP_DEFAULT_PRECIS, CLEARTYPE_QUALITY, 0, w!("Segoe UI"));
            let old = SelectObject(c.dc, f.into());
            SetTextColor(c.dc, color);
            let mut t: Vec<u16> = text.encode_utf16().collect();
            let mut need = *r;
            let high = DrawTextW(c.dc, &mut t, &mut need, DT_WORDBREAK | DT_NOPREFIX | DT_CALCRECT);
            DrawTextW(c.dc, &mut t, r, DT_WORDBREAK | DT_NOPREFIX);
            SelectObject(c.dc, old);
            let _ = DeleteObject(f.into());
            high
        };
        let mut r = RECT { left: pad, top: (16.0 * s) as i32, right: w - pad - (26.0 * s) as i32, bottom: tall };
        let high = write(&title, 16.0, 600, rgb(1.0), &mut r);
        let mut r = RECT { left: pad, top: r.top + high + (6.0 * s) as i32, right: w - pad, bottom: tall - pad / 2 };
        write(&text, 13.5, 400, rgb(0.86), &mut r);
        let _ = GdiFlush();
        let k = 18.0 * s / 24.0;
        self.close = RECT { left: w - (40.0 * s) as i32, top: 0, right: w, bottom: (40.0 * s) as i32 };
        c.strokes(&[vec![(6.0, 6.0), (18.0, 18.0)], vec![(18.0, 6.0), (6.0, 18.0)]], (w as f32 - 32.0 * s, 13.0 * s), k, 2.0, ink);
        let (rad, fw, fh) = (14.0 * s, w as f32, tall as f32);
        for y in 0..tall {
            for x in 0..w {
                let (dx, dy) = ((x as f32 + 0.5 - fw / 2.0).abs() - fw / 2.0 + rad, (y as f32 + 0.5 - fh / 2.0).abs() - fh / 2.0 + rad);
                let a = (0.5 - (dx.max(0.0).hypot(dy.max(0.0)) + dx.max(dy).min(0.0) - rad)).clamp(0.0, 1.0);
                let p = &mut c.pixels()[(y * w + x) as usize];
                let b = p.to_le_bytes();
                let m = |v: u8| (v as f32 * a) as u8;
                *p = u32::from_le_bytes([m(b[0]), m(b[1]), m(b[2]), (a * 255.0) as u8]);
            }
        }
        c.show(h, at.left, at.top);
    }
}

unsafe extern "system" fn card_proc(h: HWND, m: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match m {
        WM_MOUSEACTIVATE => return LRESULT(MA_NOACTIVATE as isize),
        WM_LOOK | WM_LBUTTONUP => NOTE.with(|n| {
            if let Ok(mut n) = n.try_borrow_mut() {
                if let Some(n) = n.as_mut() {
                    if m == WM_LOOK {
                        n.draw(h);
                    } else {
                        let (x, y) = (lp.0 as i16 as i32, (lp.0 >> 16) as i16 as i32);
                        (n.tell)(News::Press(if x >= n.close.left && y < n.close.bottom { "stop" } else { "help" }));
                    }
                }
            }
        }),
        WM_DESTROY => PostQuitMessage(0),
        _ => return DefWindowProcW(h, m, wp, lp),
    }
    LRESULT(0)
}

/// Says in the place of the phone's window what is going on. A click asks for help, its cross gives up.
pub struct Card {
    win: Arc<AtomicIsize>,
    text: Arc<Mutex<(String, String)>>,
}

impl Card {
    pub fn show(place: Option<Place>, look: Look, zoom: f32, title: &str, text: &str, tell: impl Fn(News) + Send + 'static) -> Card {
        let c = Card { win: Default::default(), text: Arc::new(Mutex::new((title.into(), text.into()))) };
        let (win, text) = (c.win.clone(), c.text.clone());
        let run = move || unsafe {
            let inst = class(CARD, Some(card_proc));
            let Ok(h) = CreateWindowExW(WS_EX_LAYERED | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_TOPMOST, CARD, w!("IVY Touch"), WS_POPUP, place.map_or(0, |p| p.x), place.map_or(0, |p| p.y), 10, 10, None, None, Some(inst), None) else { return };
            let s = GetDpiForWindow(h).max(96) as f32 / 96.0 * zoom.clamp(0.8, 1.6);
            let (w, tall, r) = ((348.0 * s) as i32, (148.0 * s) as i32, monitor_of(h).rcWork);
            let p = place.unwrap_or(Place { x: r.left, y: r.top, w: r.right - r.left, h: r.bottom - r.top });
            let (x, y) = ((p.x + (p.w - w) / 2).clamp(r.left, (r.right - w).max(r.left)), (p.y + (p.h - tall) / 2).clamp(r.top, (r.bottom - tall).max(r.top)));
            let _ = SetWindowPos(h, None, x, y, w, tall, SWP_NOZORDER | SWP_NOACTIVATE);
            NOTE.with(|n| *n.borrow_mut() = Some(Note { text, look, tell: Box::new(tell), scale: s, close: RECT::default() }));
            // Taken back before it was even there.
            if win.compare_exchange(0, h.0 as isize, Relaxed, Relaxed).is_err() {
                let _ = DestroyWindow(h);
                return;
            }
            SendMessageW(h, WM_LOOK, None, None);
            let _ = ShowWindow(h, SW_SHOWNOACTIVATE);
            let mut m = MSG::default();
            while GetMessageW(&mut m, None, 0, 0).as_bool() {
                DispatchMessageW(&m);
            }
            NOTE.with(|n| n.borrow_mut().take());
        };
        let _ = std::thread::Builder::new().name("touch card".into()).spawn(run);
        c
    }

    pub fn say(&self, title: &str, text: &str) {
        let new = (title.to_string(), text.to_string());
        let mut t = self.text.lock().unwrap();
        if *t != new {
            *t = new;
            drop(t);
            self.post(WM_LOOK);
        }
    }

    fn post(&self, m: u32) {
        let h = self.win.load(Relaxed);
        if h > 0 {
            unsafe {
                let _ = PostMessageW(Some(HWND(h as *mut _)), m, WPARAM(0), LPARAM(0));
            }
        }
    }
}

impl Drop for Card {
    fn drop(&mut self) {
        if self.win.compare_exchange(0, -1, Relaxed, Relaxed).is_err() {
            self.post(WM_CLOSE);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ROOM: RECT = RECT { left: 0, top: 0, right: 3440, bottom: 1400 };

    #[test]
    fn the_bar_finds_room() {
        let at = |l: i32, r: i32| beside(&RECT { left: l, top: 100, right: r, bottom: 1100 }, &ROOM, 48, 400, 8);
        assert_eq!(at(1000, 1500), (1508, 400));
        // At the right edge it changes sides, and where there is no side left it stays on the picture.
        assert_eq!(at(2940, 3430).0, 2940 - 56);
        assert_eq!(at(10, 3430).0, 3430 - 56);
        // A window pulled half off the monitor keeps its buttons in reach.
        let (_, y) = beside(&RECT { left: 100, top: 1200, right: 500, bottom: 2200 }, &ROOM, 48, 400, 8);
        assert_eq!(y, 1000);
        // Full screen: right beside the upright picture, and still on the monitor when the picture is wide.
        assert_eq!(in_full(&ROOM, 0.5, 48, 8), 1720 + 350 + 8);
        assert_eq!(in_full(&ROOM, 2.4, 48, 8), 3440 - 56);
    }

    #[test]
    fn small_windows_get_small_buttons() {
        let (s, tops, _, h) = sizes(1.0, 2000);
        assert!(s == 1.0 && tops.len() == BUTTONS.len() && h < 540);
        let (s2, _, _, h2) = sizes(1.0, 300);
        assert!(s2 < s && h2 <= 330);
        assert!(sizes(1.0, 50).0 >= 0.62);
        // No button lies on another.
        assert!(tops.windows(2).all(|t| t[1] - t[0] >= 37.9));
    }

    #[test]
    fn every_button_has_a_picture() {
        for (n, tip, _) in BUTTONS {
            if *n == "bright" {
                continue;
            }
            let d = drawing(n, false);
            assert!(!tip.is_empty() && !d.is_empty() && d.iter().flatten().all(|p| (2.0..=22.0).contains(&p.0) && (2.0..=22.0).contains(&p.1)), "{n}");
        }
    }

    #[test]
    fn ink_can_be_read() {
        assert_eq!(Look::of("#4a3596").ink, [255; 3]);
        assert_eq!(Look::of("#f5b7d0").ink, [24, 24, 32]);
        assert_eq!(Look::of("what").ground, [74, 53, 150]);
    }
    /// `IVY_SHOT=folder cargo test --lib -- --ignored bar_shows`: a stand-in for scrcpy's window with the real bar and
    /// card, and pictures of them. Shows itself for two seconds.
    #[test]
    #[ignore]
    fn bar_shows() {
        unsafe extern "system" fn plain(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
            DefWindowProcW(h, m, w, l)
        }
        unsafe fn pump(ms: u64) {
            let (t, mut m) = (Instant::now(), MSG::default());
            while t.elapsed() < Duration::from_millis(ms) {
                while PeekMessageW(&mut m, None, 0, 0, PM_REMOVE).as_bool() {
                    DispatchMessageW(&m);
                }
                std::thread::sleep(Duration::from_millis(5));
            }
        }
        unsafe fn shot(r: RECT, name: &str) {
            let Some(dir) = std::env::var_os("IVY_SHOT") else { return };
            let (w, h) = (r.right - r.left, r.bottom - r.top);
            let mut c = Canvas::new(w, h).unwrap();
            let screen = GetDC(None);
            let _ = BitBlt(c.dc, 0, 0, w, h, Some(screen), r.left, r.top, SRCCOPY);
            ReleaseDC(None, screen);
            let px: Vec<u8> = c.pixels().iter().flat_map(|p| [(p >> 16) as u8, (p >> 8) as u8, *p as u8]).collect();
            image::RgbImage::from_raw(w as u32, h as u32, px).unwrap().save(std::path::Path::new(&dir).join(name)).unwrap();
        }
        crate::sys::real_pixels();
        unsafe {
            let inst = class(w!("SDL_stand_in"), Some(plain));
            let phone = CreateWindowExW(WS_EX_NOACTIVATE | WS_EX_TOPMOST, w!("SDL_stand_in"), w!("Stand-in"), WS_OVERLAPPEDWINDOW, 300, 200, 420, 760, None, None, Some(inst), None).unwrap();
            let _ = ShowWindow(phone, SW_SHOWNOACTIVATE);
            let (to, from) = std::sync::mpsc::channel();
            let wish = Wish { recording: true, ..Wish::new(Look::of("#4a3596"), 1.0) };
            let d = Dock::follow(std::process::id(), wish, move |n| to.send(n).unwrap());
            pump(500);
            assert!(from.try_iter().any(|n| matches!(n, News::Window)));
            let bar = HWND(d.win.load(Relaxed) as *mut _);
            let (mut a, mut b) = (RECT::default(), RECT::default());
            GetWindowRect(bar, &mut a).unwrap();
            let f = frame_of(phone);
            shot(RECT { left: f.right - 120, top: f.top, right: a.right + 10, bottom: f.bottom }, "bar.png");
            assert!(a.left >= f.right && a.top >= f.top && IsWindowVisible(bar).as_bool());
            // It goes where the window goes.
            SetWindowPos(phone, None, 500, 260, 0, 0, SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE).unwrap();
            pump(200);
            GetWindowRect(bar, &mut b).unwrap();
            assert_eq!((b.left - a.left, b.top - a.top), (200, 60));
            // A click arrives as the button it was on, without taking the keyboard away from the phone.
            let y = |i: usize| BAR_HEIGHT * i as i32 + 25;
            const BAR_HEIGHT: i32 = 38;
            let front = GetForegroundWindow();
            let at = |v: i32| LPARAM(((v as isize) << 16) | 20);
            SendMessageW(bar, WM_LBUTTONDOWN, None, Some(at(y(0))));
            SendMessageW(bar, WM_LBUTTONUP, None, Some(at(y(0))));
            pump(60);
            assert!(matches!(from.try_recv(), Ok(News::Press("back"))));
            assert_eq!(front, GetForegroundWindow());
            let p = d.place().unwrap();
            assert!(p.h > 600 && p.w > 300);
            // The dark layer lies exactly on the picture, and the mouse goes through it.
            d.change(|w| w.bright = 40);
            pump(80);
            let veil = FindWindowW(VEIL, PCWSTR::null()).unwrap();
            let r = rect_of(veil);
            assert!(IsWindowVisible(veil).as_bool() && (r.left, r.top, r.right - r.left, r.bottom - r.top) == (p.x, p.y, p.w, p.h));
            assert_eq!(GetAncestor(WindowFromPoint(POINT { x: p.x + 50, y: p.y + 300 }), GA_ROOT), phone);
            d.change(|w| w.bright = 100);
            pump(80);
            assert!(!IsWindowVisible(veil).as_bool());
            d.change(|w| w.bar = false);
            pump(100);
            assert!(!IsWindowVisible(bar).as_bool());
            let c = Card::show(Some(p), Look::of("#4a3596"), 1.0, "Wireless debugging is off", "Turn it on again on POCO X8 Pro: Developer options, Wireless debugging. The window comes back by itself. Click here for the steps.", |_| {});
            pump(400);
            GetWindowRect(HWND(c.win.load(Relaxed) as *mut _), &mut a).unwrap();
            shot(a, "card.png");
            drop(c);
            // The bar goes with its window.
            DestroyWindow(phone).unwrap();
            pump(250);
            assert!(!IsWindow(Some(bar)).as_bool() && d.win.load(Relaxed) == 0);
        }
    }
    /// `cargo test --lib -- --ignored snaps_in`: two stand-ins, one for the phone's window and one for ours. Shows itself for three seconds.
    #[test]
    #[ignore]
    fn snaps_in() {
        unsafe extern "system" fn plain(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
            DefWindowProcW(h, m, w, l)
        }
        unsafe fn pump(ms: u64) {
            let (t, mut m) = (Instant::now(), MSG::default());
            while t.elapsed() < Duration::from_millis(ms) {
                while PeekMessageW(&mut m, None, 0, 0, PM_REMOVE).as_bool() {
                    DispatchMessageW(&m);
                }
                std::thread::sleep(Duration::from_millis(3));
            }
        }
        crate::sys::real_pixels();
        unsafe {
            let inst = class(w!("SDL_stand_in_2"), Some(plain));
            class(w!("IvyStandInHome"), Some(plain));
            let make = |name, title, x, y, w, h| {
                let win = CreateWindowExW(WS_EX_NOACTIVATE | WS_EX_TOPMOST, name, title, WS_OVERLAPPEDWINDOW, x, y, w, h, None, None, Some(inst), None).unwrap();
                let _ = ShowWindow(win, SW_SHOWNOACTIVATE);
                win
            };
            let home = make(w!("IvyStandInHome"), w!("Stand-in for IVY Toolbox"), 700, 150, 1000, 760);
            let phone = make(w!("SDL_stand_in_2"), w!("Stand-in"), 200, 250, 380, 760);
            let (to, from) = std::sync::mpsc::channel();
            let free = inside(phone).unwrap();
            let d = Dock::follow(std::process::id(), Wish { free: Some(free), ..Wish::new(Look::of("#4a3596"), 1.0) }, move |n| to.send(n).unwrap());
            pump(400);
            let heard = |want: fn(&News) -> bool| from.try_iter().any(|n| want(&n));
            assert!(heard(|n| matches!(n, News::Window)));
            let start = rect_of(phone);
            // In: it flies to its place, without a frame, and belongs to our window.
            let slot = [640, 40, 300, 600];
            let t = Instant::now();
            d.place_at(|w| (w.inside, w.home, w.slot) = (true, home.0 as isize, Some(slot)));
            while !d.docked() && t.elapsed() < Duration::from_secs(2) {
                pump(5);
            }
            pump(120);
            let half = rect_of(phone);
            assert!(half != start && half != on_screen(home.0 as isize, slot).unwrap(), "no flight");
            pump(500);
            assert!(heard(|n| matches!(n, News::Landed(true))));
            assert_eq!(rect_of(phone), on_screen(home.0 as isize, slot).unwrap());
            assert!(!framed(phone) && GetWindow(phone, GW_OWNER).unwrap() == home && d.place().is_none());
            // Our window moves, and it goes along.
            SetWindowPos(home, None, 760, 190, 0, 0, SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE).unwrap();
            pump(150);
            assert_eq!(rect_of(phone), on_screen(home.0 as isize, slot).unwrap());
            // Something else wants to change its size: it stays in its place. Turned on its side, that is reported.
            SetWindowPos(phone, None, 0, 0, 600, 280, SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE).unwrap();
            pump(150);
            assert_eq!(rect_of(phone), on_screen(home.0 as isize, slot).unwrap());
            assert!(heard(|n| matches!(n, News::Turned(a) if *a > 1.5)));
            SetWindowPos(phone, None, 0, 0, 290, 610, SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE).unwrap();
            pump(100);
            // To the other side: the page makes a new place, and it flies there.
            let left = [40, 40, 300, 600];
            d.place_at(|w| w.side = 1);
            pump(80);
            assert_eq!(rect_of(phone), on_screen(home.0 as isize, slot).unwrap());
            d.place_at(|w| w.slot = Some(left));
            pump(90);
            assert!(rect_of(phone) != on_screen(home.0 as isize, left).unwrap(), "no flight");
            pump(450);
            assert_eq!(rect_of(phone), on_screen(home.0 as isize, left).unwrap());
            assert!(heard(|n| matches!(n, News::Landed(true))));
            d.place_at(|w| (w.side, w.slot) = (3, Some(slot)));
            pump(500);
            // Another page: it hides, and comes back.
            d.place_at(|w| w.slot = None);
            pump(120);
            assert!(!IsWindowVisible(phone).as_bool());
            d.place_at(|w| w.slot = Some(slot));
            pump(120);
            assert!(IsWindowVisible(phone).as_bool());
            // Out again: with its frame, as big as before, where it was before.
            d.place_at(|w| w.inside = false);
            pump(700);
            assert!(heard(|n| matches!(n, News::Landed(false))) && framed(phone) && GetWindow(phone, GW_OWNER).is_err());
            let p = d.place().unwrap();
            assert!((p.h - free.h).abs() < 3 && (p.x - free.x).abs() < 3 && (p.y - free.y).abs() < 3, "{p:?} {free:?}");
            // Our window closes with the phone in it: the phone's window lives on, for scrcpy to end in good order.
            d.place_at(|w| (w.inside, w.calm) = (true, true));
            pump(200);
            assert!(d.docked());
            let_go();
            DestroyWindow(home).unwrap();
            pump(150);
            assert!(IsWindow(Some(phone)).as_bool() && !IsWindowVisible(phone).as_bool());
            DestroyWindow(phone).unwrap();
            pump(150);
        }
    }

    /// `cargo test --lib -- --ignored --nocapture sticks`: our window with a real page in it is moved, and how far the phone's picture
    /// trails behind is measured on the screen, the plain way and painted by Windows. Shows itself for four seconds.
    #[test]
    #[ignore]
    fn sticks() {
        use tao::event_loop::{ControlFlow, EventLoopBuilder};
        use tao::platform::run_return::EventLoopExtRunReturn;
        use tao::platform::windows::{EventLoopBuilderExtWindows, WindowExtWindows};
        unsafe extern "system" fn red(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
            if m == WM_PAINT {
                let mut p = PAINTSTRUCT::default();
                let dc = BeginPaint(h, &mut p);
                let b = CreateSolidBrush(COLORREF(0x0000ff));
                FillRect(dc, &RECT { left: 0, top: 0, right: 4000, bottom: 4000 }, b);
                let _ = DeleteObject(b.into());
                let _ = EndPaint(h, &p);
                return LRESULT(0);
            }
            // As long as scrcpy takes when it has to wait for its picture.
            if m == WM_WINDOWPOSCHANGED {
                std::thread::sleep(Duration::from_millis(7));
            }
            DefWindowProcW(h, m, w, l)
        }
        /// On one picture of the screen: how far the phone is from its place in our window, whose page is blue.
        unsafe fn off(home: isize, slot: [i32; 4]) -> i32 {
            let r = on_screen(home, [0, slot[1], 1000, slot[3]]).unwrap();
            let w = r.right - r.left + 200;
            let mut c = Canvas::new(w, 1).unwrap();
            let screen = GetDC(None);
            let _ = BitBlt(c.dc, 0, 0, w, 1, Some(screen), r.left - 100, (r.top + r.bottom) / 2, SRCCOPY);
            ReleaseDC(None, screen);
            let first = |c: &mut Canvas, color: u32| c.pixels().iter().position(|p| p & 0xffffff == color).map(|x| x as i32);
            let (Some(page), Some(phone)) = (first(&mut c, 0x0000ff), first(&mut c, 0xff0000)) else { return 999 };
            (phone - page - slot[0]).abs()
        }
        crate::sys::real_pixels();
        let phone = std::sync::mpsc::channel();
        std::thread::spawn(move || unsafe {
            let inst = class(w!("SDL_stand_in_3"), Some(red));
            let h = CreateWindowExW(WS_EX_NOACTIVATE | WS_EX_TOPMOST, w!("SDL_stand_in_3"), w!("Stand-in"), WS_OVERLAPPEDWINDOW, 200, 250, 380, 760, None, None, Some(inst), None).unwrap();
            let _ = ShowWindow(h, SW_SHOWNOACTIVATE);
            phone.0.send(h.0 as isize).unwrap();
            let mut m = MSG::default();
            while GetMessageW(&mut m, None, 0, 0).as_bool() {
                DispatchMessageW(&m);
            }
        });
        let h = phone.1.recv().unwrap();
        let mut ev = EventLoopBuilder::<()>::with_user_event().with_any_thread(true).build();
        let win = tao::window::WindowBuilder::new().with_inner_size(tao::dpi::PhysicalSize::new(1000, 760)).with_position(tao::dpi::PhysicalPosition::new(700, 150)).with_always_on_top(true).with_focused(false).build(&ev).unwrap();
        let page = wry::WebViewBuilder::new().with_html("<body style='background:#00f'>").build(&win).unwrap();
        let home = win.hwnd() as isize;
        let t = std::thread::spawn(move || unsafe {
            let slot_at = [640, 40, 300, 600];
            let d = Dock::follow(std::process::id(), Wish { inside: true, home, slot: Some(slot_at), calm: true, ..Wish::new(Look::of("#4a3596"), 1.0) }, |_| {});
            std::thread::sleep(Duration::from_millis(1500));
            assert!(d.docked());
            let mut ways = vec![];
            for painted in [false, true] {
                if painted {
                    d.post2(WM_RIDE, 1);
                    std::thread::sleep(Duration::from_millis(150));
                    assert!(rect_of(HWND(h as *mut _)) != on_screen(home, slot_at).unwrap(), "the real one is still there");
                }
                let mut far = vec![];
                // Like a hand on the mouse: it never waits for anybody.
                let go = Arc::new(AtomicBool::new(true));
                let hand = {
                    let go = go.clone();
                    std::thread::spawn(move || {
                        let t = Instant::now();
                        while go.load(Relaxed) {
                            let a = t.elapsed().as_secs_f32() * 7.0;
                            let _ = SetWindowPos(HWND(home as *mut _), None, 850 + (a.sin() * 220.0) as i32, 180, 0, 0, SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE);
                            std::thread::sleep(Duration::from_millis(1));
                        }
                    })
                };
                for _ in 0..60 {
                    far.push(off(home, slot_at));
                }
                go.store(false, Relaxed);
                hand.join().unwrap();
                far.sort();
                println!("{}: half of the time up to {} pixels behind, at worst {}", if painted { "painted by Windows" } else { "moved after it" }, far[30], far[59]);
                ways.push(far[54]);
                if painted {
                    // Another size in the middle of it.
                    slot(home, Some([500, 60, 400, 640]), [0; 2]);
                    std::thread::sleep(Duration::from_millis(60));
                    assert!(off(home, [500, 60, 400, 640]) <= 1);
                    d.post2(WM_RIDE, 0);
                }
                std::thread::sleep(Duration::from_millis(450));
            }
            // Over: the real window is back in its place.
            assert_eq!(rect_of(HWND(h as *mut _)), on_screen(home, [500, 60, 400, 640]).unwrap());
            drop(d);
            let _ = PostMessageW(Some(HWND(h as *mut _)), WM_CLOSE, WPARAM(0), LPARAM(0));
            ways
        });
        let end = Instant::now() + Duration::from_secs(12);
        ev.run_return(|_, _, flow| *flow = if t.is_finished() || Instant::now() > end { ControlFlow::Exit } else { ControlFlow::WaitUntil(Instant::now() + Duration::from_millis(5)) });
        drop(page);
        let ways = t.join().unwrap();
        assert!(ways[1] <= 2, "{ways:?}");
    }

    #[test]
    fn the_slider_goes_back_and_forth() {
        assert_eq!((level(0.0), level(1.0), level(9.0), level(-1.0)), (DARKEST, 100, 100, DARKEST));
        assert!((DARKEST..=100).all(|p| level(along(p)) == p));
    }

    #[test]
    fn three_sides() {
        assert_eq!([230, 560, 561, 900, 901, 1279].map(|x| side_at(x, 1280, [561, 901])), [1, 1, 2, 2, 3, 3]);
        // Not told yet, or nonsense: thirds of what is right of the menu.
        assert_eq!([300, 700, 1200].map(|x| side_at(x, 1280, [0, 0])), [1, 2, 3]);
        assert_eq!([300, 700, 1200].map(|x| side_at(x, 1280, [900, 100])), [1, 2, 3]);
    }

    #[test]
    fn the_magnet_arrives() {
        assert!(snap(0.0).abs() < 1e-3 && (snap(1.0) - 1.0).abs() < 1e-3 && snap(2.0) == snap(1.0));
        let most = (0..=100).map(|i| snap(i as f32 / 100.0)).fold(0.0, f32::max);
        assert!((1.02..1.15).contains(&most), "a little too far, not more: {most}");
        let (a, b) = (RECT { left: 0, top: 0, right: 400, bottom: 800 }, RECT { left: 1000, top: 100, right: 1300, bottom: 700 });
        assert_eq!(between(&a, &b, 0.0, 0.0), a);
        assert_eq!(between(&a, &b, 1.0, 1.0), b);
    }
}
