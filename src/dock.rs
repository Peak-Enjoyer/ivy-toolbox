//! What IVY Touch puts next to scrcpy's window: a slim bar with the phone's buttons that follows
//! the window around, and a card in its place while the phone is being looked for.
//!
//! Both are drawn only when something about them changes, and exist only while they are needed.
use std::cell::RefCell;
use std::sync::atomic::{AtomicIsize, Ordering::Relaxed};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use windows::core::{w, BOOL, PCWSTR, PWSTR};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Dwm::{DwmGetWindowAttribute, DWMWA_EXTENDED_FRAME_BOUNDS};
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Accessibility::{SetWinEventHook, UnhookWinEvent, HWINEVENTHOOK};
use windows::Win32::UI::Controls::*;
use windows::Win32::UI::HiDpi::GetDpiForWindow;
use windows::Win32::UI::Input::KeyboardAndMouse::{TrackMouseEvent, TME_LEAVE, TRACKMOUSEEVENT, VK_F11};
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
}

/// Name, what the tooltip says, and whether a gap comes before it.
const BUTTONS: &[(&str, &str, bool)] = &[
    ("back", "Back (or right-click on the phone)", false),
    ("home", "Home (or press the wheel)", false),
    ("recent", "Recent apps", false),
    ("louder", "Louder", true),
    ("quieter", "Quieter", false),
    ("power", "Power button", false),
    ("shot", "Screenshot", true),
    ("record", "Record the screen; again to stop", false),
    ("full", "Full screen (F11)", false),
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
        "louder" => vec![speaker, vec![(17.5, 9.0), (17.5, 15.0)], vec![(14.5, 12.0), (20.5, 12.0)]],
        "quieter" => vec![speaker, vec![(14.5, 12.0), (20.5, 12.0)]],
        "power" => vec![arc((12.0, 12.8), 6.4, 38.0, 322.0), vec![(12.0, 4.4), (12.0, 11.4)]],
        "shot" => vec![vec![(4.0, 8.2), (7.6, 8.2), (9.2, 5.8), (14.8, 5.8), (16.4, 8.2), (20.0, 8.2), (20.0, 18.2), (4.0, 18.2), (4.0, 8.2)], arc((12.0, 13.0), 2.9, 0.0, 360.0)],
        "record" if on => vec![vec![(8.6, 8.6), (15.4, 8.6), (15.4, 15.4), (8.6, 15.4), (8.6, 8.6)], vec![(9.6, 10.5), (14.4, 10.5)], vec![(9.6, 12.0), (14.4, 12.0)], vec![(9.6, 13.5), (14.4, 13.5)]],
        "record" => vec![arc((12.0, 12.0), 7.4, 0.0, 360.0), arc((12.0, 12.0), 2.6, 0.0, 360.0), arc((12.0, 12.0), 1.0, 0.0, 360.0)],
        "done" => vec![vec![(5.5, 12.5), (10.0, 17.0), (18.5, 7.5)]],
        _ => vec![vec![(9.0, 4.8), (4.8, 4.8), (4.8, 9.0)], vec![(15.0, 4.8), (19.2, 4.8), (19.2, 9.0)], vec![(19.2, 15.0), (19.2, 19.2), (15.0, 19.2)], vec![(9.0, 19.2), (4.8, 19.2), (4.8, 15.0)]],
    }
}

// ---- where the bar goes

/// How big a button is and where each one starts, for a bar that is at most `most` high.
fn sizes(scale: f32, most: i32) -> (f32, Vec<f32>, i32, i32) {
    let gaps = BUTTONS.iter().filter(|b| b.2).count() as f32;
    let high = |s: f32| 12.0 * s + BUTTONS.len() as f32 * 38.0 * s + gaps * 11.0 * s;
    let s = if high(scale) > most as f32 { (scale * most as f32 / high(scale)).max(scale * 0.62) } else { scale };
    let mut y = 6.0 * s;
    let tops = BUTTONS
        .iter()
        .map(|b| {
            y += if b.2 { 11.0 * s } else { 0.0 };
            let t = y;
            y += 38.0 * s;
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
    wish: Arc<Mutex<Wish>>,
    tell: Box<dyn Fn(News)>,
    /// button under the pointer, and the one held down
    over: Option<usize>,
    held: Option<usize>,
    /// size it was drawn for: scale, tops, width, height
    size: (f32, Vec<f32>, i32, i32),
    at: (i32, i32),
    drawn: Option<(Wish, Option<usize>, Option<usize>, i32, i32)>,
    aspect: f32,
}

/// What the rest of the program wants from the bar.
#[derive(Clone, PartialEq)]
pub struct Wish {
    pub look: Look,
    pub zoom: f32,
    pub bar: bool,
    pub recording: bool,
    /// a tick on this button for a moment
    pub done: Option<(&'static str, Instant)>,
}

thread_local! { static BAR: RefCell<Option<Bar>> = const { RefCell::new(None) }; }

const CLASS: PCWSTR = w!("IvyTouchBar");
const WM_LOOK: u32 = WM_APP + 1;
const WM_FOLLOW: u32 = WM_APP + 2;

fn frame_of(h: HWND) -> RECT {
    let mut r = RECT::default();
    unsafe {
        if DwmGetWindowAttribute(h, DWMWA_EXTENDED_FRAME_BOUNDS, &mut r as *mut _ as *mut _, 16).is_err() {
            let _ = GetWindowRect(h, &mut r);
        }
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

fn fills(h: HWND) -> bool {
    let (mut r, m) = (RECT::default(), monitor_of(h).rcMonitor);
    unsafe {
        let _ = GetWindowRect(h, &mut r);
        let framed = GetWindowLongW(h, GWL_STYLE) as u32 & WS_CAPTION.0 == WS_CAPTION.0;
        !framed && r.left <= m.left && r.top <= m.top && r.right >= m.right && r.bottom >= m.bottom
    }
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

impl Bar {
    fn fit(&mut self) {
        let wish = self.wish.lock().unwrap().clone();
        unsafe {
            if !wish.bar || IsIconic(self.phone).as_bool() || !IsWindowVisible(self.phone).as_bool() {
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
            let k = if self.held == Some(i) { 0.3 } else if self.over == Some(i) { 0.16 } else { 0.0 };
            c.block(5.0 * s, y + 1.0, 38.0 * s, 38.0 * s - 2.0, 9.0 * s, ink, k);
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
            let mut info = TTTOOLINFOW { cbSize: std::mem::size_of::<TTTOOLINFOW>() as u32, uFlags: TTF_SUBCLASS, hwnd: self.win, uId: i, rect: RECT { left: 0, top: y, right: self.size.2, bottom: y + (38.0 * self.size.0) as i32 }, lpszText: PWSTR(t.as_mut_ptr()), ..Default::default() };
            let p = Some(LPARAM(&mut info as *mut _ as isize));
            SendMessageW(self.tip, TTM_DELTOOLW, None, p);
            SendMessageW(self.tip, TTM_ADDTOOLW, None, p);
        }
    }

    fn button(&self, y: i32) -> Option<usize> {
        self.size.1.iter().position(|t| (y as f32) >= *t && (y as f32) < t + 38.0 * self.size.0)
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
            b.fit();
        }),
        WM_LBUTTONUP => with(|b| {
            let hit = b.held.take().filter(|i| b.button(y) == Some(*i));
            b.fit();
            if let Some(i) = hit {
                (b.tell)(News::Press(BUTTONS[i].0));
            }
        }),
        WM_LOOK => {
            with(|b| b.fit());
            // Take the tick away again.
            SetTimer(Some(h), 1, DONE.as_millis() as u32 + 60, None);
        }
        WM_TIMER => {
            let _ = KillTimer(Some(h), 1);
            with(|b| {
                b.wish.lock().unwrap().done = None;
                b.fit();
            });
        }
        WM_FOLLOW => with(|b| {
            if let Some(p) = inside(b.phone) {
                b.aspect = p.w as f32 / p.h as f32;
            }
            b.fit();
        }),
        WM_DESTROY => PostQuitMessage(0),
        _ => return DefWindowProcW(h, m, wp, lp),
    }
    LRESULT(0)
}

unsafe extern "system" fn moved(_: HWINEVENTHOOK, event: u32, h: HWND, object: i32, _: i32, _: u32, _: u32) {
    if object != OBJID_WINDOW.0 {
        return;
    }
    let win = BAR.with(|b| b.try_borrow().ok().and_then(|b| b.as_ref().filter(|b| b.phone == h).map(|b| b.win)));
    if let Some(w) = win {
        if event == EVENT_OBJECT_DESTROY {
            let _ = PostMessageW(Some(w), WM_CLOSE, WPARAM(0), LPARAM(0));
        } else {
            // Many of these come while it is dragged; the newest place counts.
            let mut m = MSG::default();
            while PeekMessageW(&mut m, Some(w), WM_FOLLOW, WM_FOLLOW, PM_REMOVE).as_bool() {}
            let _ = PostMessageW(Some(w), WM_FOLLOW, WPARAM(0), LPARAM(0));
        }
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

/// The bar of one phone window. It goes when the window does, or when this is dropped.
pub struct Dock {
    win: Arc<AtomicIsize>,
    phone: Arc<AtomicIsize>,
    pub wish: Arc<Mutex<Wish>>,
}

impl Dock {
    /// Waits for the window of this scrcpy and stays with it.
    pub fn follow(pid: u32, wish: Wish, tell: impl Fn(News) + Send + 'static) -> Dock {
        let d = Dock { win: Default::default(), phone: Default::default(), wish: Arc::new(Mutex::new(wish)) };
        let (win, phone, wish) = (d.win.clone(), d.phone.clone(), d.wish.clone());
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
            tell(News::Window);
            let inst = class(CLASS, Some(proc));
            // It belongs to the phone's window: always in front of it, minimized and closed with it.
            let Ok(h) = CreateWindowExW(WS_EX_LAYERED | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE, CLASS, w!("IVY Touch buttons"), WS_POPUP, 0, 0, 0, 0, Some(found), None, Some(inst), None) else { return };
            let _ = InitCommonControlsEx(&INITCOMMONCONTROLSEX { dwSize: 8, dwICC: ICC_BAR_CLASSES });
            let tip = CreateWindowExW(WS_EX_TOPMOST, w!("tooltips_class32"), PCWSTR::null(), WS_POPUP | WINDOW_STYLE(TTS_ALWAYSTIP | TTS_NOPREFIX), 0, 0, 0, 0, Some(h), None, Some(inst), None).unwrap_or_default();
            let aspect = inside(found).map_or(0.46, |p| p.w as f32 / p.h as f32);
            BAR.with(|b| *b.borrow_mut() = Some(Bar { phone: found, win: h, tip, wish, tell: Box::new(tell), over: None, held: None, size: (1.0, vec![], 0, 0), at: (0, 0), drawn: None, aspect }));
            let hooks = [(EVENT_OBJECT_LOCATIONCHANGE, EVENT_OBJECT_LOCATIONCHANGE), (EVENT_SYSTEM_MINIMIZESTART, EVENT_SYSTEM_MINIMIZEEND), (EVENT_OBJECT_DESTROY, EVENT_OBJECT_HIDE)].map(|(a, z)| SetWinEventHook(a, z, None, Some(moved), pid, 0, WINEVENT_OUTOFCONTEXT));
            win.store(h.0 as isize, Relaxed);
            let _ = PostMessageW(Some(h), WM_FOLLOW, WPARAM(0), LPARAM(0));
            let mut m = MSG::default();
            while GetMessageW(&mut m, None, 0, 0).as_bool() {
                let _ = TranslateMessage(&m);
                DispatchMessageW(&m);
            }
            win.store(0, Relaxed);
            for k in hooks {
                let _ = UnhookWinEvent(k);
            }
            BAR.with(|b| b.borrow_mut().take());
        };
        let _ = std::thread::Builder::new().name("touch bar".into()).spawn(run);
        d
    }

    fn phone(&self) -> Option<HWND> {
        let h = self.phone.load(Relaxed);
        (h > 0).then_some(HWND(h as *mut _)).filter(|h| unsafe { IsWindow(Some(*h)) }.as_bool())
    }

    /// Draws the bar anew after `wish` was changed.
    pub fn refresh(&self) {
        let h = self.win.load(Relaxed);
        if h != 0 {
            unsafe {
                let _ = PostMessageW(Some(HWND(h as *mut _)), WM_LOOK, WPARAM(0), LPARAM(0));
            }
        }
    }

    pub fn change(&self, f: impl FnOnce(&mut Wish)) {
        f(&mut self.wish.lock().unwrap());
        self.refresh();
    }

    pub fn place(&self) -> Option<Place> {
        inside(self.phone()?)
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
        if let Some(h) = self.phone() {
            unsafe {
                let _ = SetWindowPos(h, Some(if v { HWND_TOPMOST } else { HWND_NOTOPMOST }), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
            }
        }
    }

    /// Presses F11 for the phone's window.
    pub fn full(&self) {
        if let Some(h) = self.phone() {
            unsafe {
                let _ = PostMessageW(Some(h), WM_KEYDOWN, WPARAM(VK_F11.0 as usize), LPARAM(0x0057_0001));
                let _ = PostMessageW(Some(h), WM_KEYUP, WPARAM(VK_F11.0 as usize), LPARAM(0xC057_0001u32 as i32 as isize));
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
        let h = self.win.load(Relaxed);
        if h != 0 {
            unsafe {
                let _ = PostMessageW(Some(HWND(h as *mut _)), WM_CLOSE, WPARAM(0), LPARAM(0));
            }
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
        assert!(s == 1.0 && tops.len() == BUTTONS.len() && h < 400);
        let (s2, _, _, h2) = sizes(1.0, 300);
        assert!(s2 < s && h2 <= 301);
        assert!(sizes(1.0, 50).0 >= 0.62);
        // No button lies on another.
        assert!(tops.windows(2).all(|t| t[1] - t[0] >= 37.9));
    }

    #[test]
    fn every_button_has_a_picture() {
        for (n, tip, _) in BUTTONS {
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
            let wish = Wish { look: Look::of("#4a3596"), zoom: 1.0, bar: true, recording: true, done: None };
            let d = Dock::follow(std::process::id(), wish, move |n| to.send(n).unwrap());
            pump(500);
            assert!(matches!(from.try_recv(), Ok(News::Window)));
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
}
