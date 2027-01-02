//! The icons next to the clock, in glass. Programs hand them to the window named `Shell_TrayWnd`
//! that Windows finds first. A window of ours with that name lies above the one of Explorer and
//! hands everything on to it, so Explorer keeps all of its icons. If this program ends, or
//! crashes, Windows finds the one of Explorer again and nothing is missing.
//!
//! It only stands there while a taskbar of Explorer does: Explorer must never find it while it starts.
use super::quick::Tell;
use serde_json::{json, Value};
use std::sync::atomic::{AtomicBool, AtomicIsize, AtomicU32, Ordering::Relaxed};
use std::sync::Mutex;
use std::time::{Duration, Instant};
use windows::core::{w, BOOL, PCWSTR};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::DataExchange::COPYDATASTRUCT;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::*;
use windows::Win32::UI::WindowsAndMessaging::*;

const NAME: PCWSTR = w!("Shell_TrayWnd");
const SIGN: u32 = 0x3475_3423;
/// Explorer has to have run so long before anything of ours stands next to it.
const SETTLED: u64 = 25;

/// What a program says about its icon.
#[derive(Clone, Debug, Default, PartialEq)]
struct Said {
    what: u32,
    win: isize,
    id: u32,
    flags: u32,
    call: u32,
    icon: isize,
    tip: String,
    state: u32,
    mask: u32,
    version: u32,
    guid: [u8; 16],
}

const ADD: u32 = 0;
const CHANGE: u32 = 1;
const DELETE: u32 = 2;
const VERSION: u32 = 4;

/// The message a program sends, as it lies in memory: always with handles of 32 bits.
fn read(b: &[u8]) -> Option<Said> {
    let n = |at: usize| b.get(at..at + 4).map(|b| u32::from_le_bytes(b.try_into().unwrap()));
    if n(0)? != SIGN {
        return None;
    }
    let d = 8;
    let tip = b.get(d + 24..d + 280)?.chunks(2).map(|c| u16::from_le_bytes([c[0], c[1]])).take_while(|c| *c != 0).collect::<Vec<_>>();
    Some(Said {
        what: n(4)?,
        win: n(d + 4)? as i32 as isize,
        id: n(d + 8)?,
        flags: n(d + 12)?,
        call: n(d + 16)?,
        icon: n(d + 20)? as i32 as isize,
        tip: String::from_utf16_lossy(&tip),
        state: n(d + 280).unwrap_or(0),
        mask: n(d + 284).unwrap_or(0),
        version: n(d + 800).unwrap_or(0),
        guid: b.get(d + 936..d + 952).map(|g| g.try_into().unwrap()).unwrap_or_default(),
    })
}

/// An icon as it is kept here.
#[derive(Debug, Default)]
struct Icon {
    /// our number for it
    no: u32,
    win: isize,
    id: u32,
    guid: [u8; 16],
    call: u32,
    version: u32,
    tip: String,
    hidden: bool,
    /// a copy, as the program may throw its own away
    icon: Copy,
    pic: Option<String>,
}

#[derive(Debug, Default)]
struct Copy(isize);

impl Drop for Copy {
    fn drop(&mut self) {
        if self.0 != 0 {
            let _ = unsafe { DestroyIcon(HICON(self.0 as *mut _)) };
        }
    }
}

#[derive(Default)]
struct Shelf {
    icons: Vec<Icon>,
    count: u32,
}

impl Shelf {
    fn at(&self, s: &Said) -> Option<usize> {
        let named = s.flags & 0x20 != 0 && s.guid != [0; 16];
        self.icons.iter().position(|i| if named { i.guid == s.guid } else { i.win == s.win && i.id == s.id && i.guid == [0; 16] })
    }

    /// Takes in what a program said. True if something is to be seen of it. `copy` keeps a picture.
    fn take(&mut self, s: &Said, copy: impl Fn(isize) -> isize) -> bool {
        let at = self.at(s);
        match s.what {
            DELETE => at.map(|i| self.icons.remove(i)).is_some(),
            VERSION => {
                if let Some(i) = at {
                    self.icons[i].version = s.version;
                }
                false
            }
            ADD | CHANGE => {
                let i = at.unwrap_or_else(|| {
                    self.count += 1;
                    self.icons.push(Icon { no: self.count, guid: if s.flags & 0x20 != 0 { s.guid } else { [0; 16] }, ..Default::default() });
                    self.icons.len() - 1
                });
                let o = &mut self.icons[i];
                (o.win, o.id) = (s.win, s.id);
                if s.flags & 1 != 0 {
                    o.call = s.call;
                }
                if s.flags & 2 != 0 {
                    let new = copy(s.icon);
                    if new != 0 {
                        (o.icon, o.pic) = (Copy(new), None);
                    }
                }
                if s.flags & 4 != 0 {
                    o.tip = s.tip.clone();
                }
                if s.flags & 8 != 0 && s.mask & 1 != 0 {
                    o.hidden = s.state & 1 != 0;
                }
                true
            }
            _ => false,
        }
    }
}

static SHELF: Mutex<Shelf> = Mutex::new(Shelf { icons: vec![], count: 0 });
static OPEN: AtomicBool = AtomicBool::new(false);
static DIRTY: AtomicBool = AtomicBool::new(false);
static OURS: AtomicIsize = AtomicIsize::new(0);
/// Grows with every start and stop, so an old thread knows that it is over.
static TURN: AtomicU32 = AtomicU32::new(0);

/// The taskbar of Explorer.
pub fn of_explorer() -> Option<HWND> {
    let mut h = HWND::default();
    unsafe {
        while let Ok(n) = FindWindowExW(None, Some(h), NAME, None) {
            if n.is_invalid() {
                break;
            }
            if n.0 as isize != OURS.load(Relaxed) && super::apps::file_of(pid(n)).to_lowercase().ends_with("\\explorer.exe") {
                return Some(n);
            }
            h = n;
        }
    }
    None
}

fn pid(h: HWND) -> u32 {
    let mut p = 0;
    unsafe { GetWindowThreadProcessId(h, Some(&mut p)) };
    p
}

/// How many seconds a process has been running.
fn age(pid: u32) -> u64 {
    unsafe {
        let Ok(p) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else { return 0 };
        let (mut a, mut b, mut c, mut d) = Default::default();
        let ok = GetProcessTimes(p, &mut a, &mut b, &mut c, &mut d).is_ok();
        let _ = CloseHandle(p);
        let n = windows::Win32::System::SystemInformation::GetSystemTimeAsFileTime();
        let t = |f: FILETIME| (f.dwHighDateTime as u64) << 32 | f.dwLowDateTime as u64;
        if ok { t(n).saturating_sub(t(a)) / 10_000_000 } else { 0 }
    }
}

thread_local!(static THEIRS: std::cell::Cell<isize> = const { std::cell::Cell::new(0) });

unsafe extern "system" fn proc(h: HWND, m: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    let pass = |lp: LPARAM| {
        let (to, mut r) = (HWND(THEIRS.get() as *mut _), 0usize);
        if !to.is_invalid() {
            SendMessageTimeoutW(to, m, wp, lp, SMTO_ABORTIFHUNG, 4000, Some(&mut r));
        }
        LRESULT(r as isize)
    };
    match m {
        WM_COPYDATA => {
            let Some(d) = (lp.0 as *const COPYDATASTRUCT).as_ref() else { return LRESULT(0) };
            let said = (d.dwData == 1 && !d.lpData.is_null() && (300..4096).contains(&d.cbData)).then(|| std::slice::from_raw_parts(d.lpData as *const u8, d.cbData as usize).to_vec());
            let mut r = pass(lp);
            if let Some((mut b, s)) = said.and_then(|b| read(&b).map(|s| (b, s))) {
                // Programs say all of it again when we arrive. Explorer has the icon already and
                // would call that a mistake, so for it the icon is only changed.
                if s.what == ADD && r.0 == 0 {
                    b[4] = CHANGE as u8;
                    let again = COPYDATASTRUCT { dwData: d.dwData, cbData: d.cbData, lpData: b.as_ptr() as *mut _ };
                    r = pass(LPARAM(&again as *const _ as isize));
                }
                let copy = |i: isize| CopyIcon(HICON(i as *mut _)).map_or(0, |i| i.0 as isize);
                if SHELF.lock().unwrap().take(&s, copy) {
                    DIRTY.store(true, Relaxed);
                }
            }
            r
        }
        WM_COMMAND => pass(lp),
        m if m >= WM_USER => pass(lp),
        _ => DefWindowProcW(h, m, wp, lp),
    }
}

unsafe extern "system" fn ask(h: HWND, lp: LPARAM) -> BOOL {
    let (made, skip) = *(lp.0 as *const (u32, [u32; 2]));
    if !skip.contains(&pid(h)) {
        let _ = PostMessageW(Some(h), made, WPARAM(0), LPARAM(0));
    }
    true.into()
}

/// Stands there with the name of the taskbar. Runs until `stop`.
pub fn start(tell: Tell) {
    let mine = TURN.fetch_add(1, Relaxed) + 1;
    let _ = std::thread::Builder::new().name("tray".into()).spawn(move || unsafe {
        let Ok(inst) = GetModuleHandleW(None) else { return };
        RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(proc), hInstance: inst.into(), lpszClassName: NAME, ..Default::default() });
        let made = RegisterWindowMessageW(w!("TaskbarCreated"));
        let mut ours = HWND::default();
        let (mut said, mut told) = (Value::Null, Instant::now());
        while TURN.load(Relaxed) == mine {
            // Messages are answered at once; everything else four times a second.
            MsgWaitForMultipleObjectsEx(None, 250, QS_ALLINPUT, MWMO_INPUTAVAILABLE);
            let mut m = MSG::default();
            while PeekMessageW(&mut m, None, 0, 0, PM_REMOVE).as_bool() {
                DispatchMessageW(&m);
            }
            if told.elapsed() < Duration::from_millis(200) {
                continue;
            }
            told = Instant::now();
            let old = HWND(THEIRS.get() as *mut _);
            if old.is_invalid() || !IsWindow(Some(old)).as_bool() {
                // Explorer is gone or starts anew: out of its way at once.
                if !ours.is_invalid() {
                    OURS.store(0, Relaxed);
                    let _ = DestroyWindow(ours);
                    ours = HWND::default();
                }
                THEIRS.set(0);
                match of_explorer().filter(|h| age(pid(*h)) >= SETTLED) {
                    Some(h) => THEIRS.set(h.0 as isize),
                    None => continue,
                }
            }
            if ours.is_invalid() {
                let Ok(h) = CreateWindowExW(WS_EX_TOOLWINDOW | WS_EX_TOPMOST | WS_EX_NOACTIVATE, NAME, PCWSTR::null(), WS_POPUP, 0, 0, 0, 0, None, None, Some(inst.into()), None) else { return };
                ours = h;
                OURS.store(h.0 as isize, Relaxed);
                // Also programs with fewer rights may show their icon, as with Explorer.
                let _ = ChangeWindowMessageFilterEx(h, WM_COPYDATA, MSGFLT_ALLOW, None);
                let _ = SetWindowPos(h, Some(HWND_TOPMOST), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
                // Everybody says once more which icons they have. Not Explorer: it would make its
                // taskbar anew.
                let who = (made, [pid(HWND(THEIRS.get() as *mut _)), std::process::id()]);
                let _ = EnumWindows(Some(ask), LPARAM(&who as *const _ as isize));
            }
            if FindWindowW(NAME, None).is_ok_and(|h| h != ours) {
                let _ = SetWindowPos(ours, Some(HWND_TOPMOST), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
            }
            if OPEN.load(Relaxed) {
                let v = list();
                if v != said || DIRTY.swap(false, Relaxed) {
                    tell(json!({ "tray": v }));
                    said = v;
                }
            } else {
                said = Value::Null;
            }
        }
        if !ours.is_invalid() {
            let _ = OURS.compare_exchange(ours.0 as isize, 0, Relaxed, Relaxed);
            let _ = DestroyWindow(ours);
        }
    });
}

pub fn stop() {
    TURN.fetch_add(1, Relaxed);
}

/// The panel opened or closed.
pub fn look(open: bool) {
    DIRTY.store(open, Relaxed);
    OPEN.store(open, Relaxed);
}

fn list() -> Value {
    let mut s = SHELF.lock().unwrap();
    // A program that crashed took its window along, but nobody took back its icon.
    s.icons.retain(|i| unsafe { IsWindow(Some(HWND(i.win as *mut _))).as_bool() });
    let mut all = vec![];
    for i in s.icons.iter_mut().filter(|i| !i.hidden && i.icon.0 != 0) {
        if i.pic.is_none() {
            i.pic = Some(unsafe { png(HICON(i.icon.0 as *mut _)) }.unwrap_or_default());
        }
        all.push(json!({ "id": i.no, "tip": i.tip, "pic": i.pic }));
    }
    Value::Array(all)
}

/// For tests: where we stand, and which icons there are.
pub fn report() -> Value {
    let first = unsafe { FindWindowW(NAME, None) }.map_or(0, |h| h.0 as isize);
    let s = SHELF.lock().unwrap();
    json!({ "first": first != 0 && first == OURS.load(Relaxed), "explorer": of_explorer().is_some(), "icons": s.icons.iter().map(|i| json!([i.no, i.tip, i.hidden, i.icon.0 != 0, i.version, i.call != 0, super::apps::stem(&super::apps::file_of(pid(HWND(i.win as *mut _))))])).collect::<Vec<_>>() })
}

/// The messages a program gets for a click: what goes into `wParam` and `lParam`.
fn click(what: &str, version: u32, id: u32, x: i32, y: i32) -> Vec<(usize, isize)> {
    let select = WM_USER;
    let list: &[u32] = match what {
        "right" => &[WM_RBUTTONDOWN, WM_RBUTTONUP, WM_CONTEXTMENU],
        "double" => &[WM_LBUTTONDBLCLK, WM_LBUTTONUP],
        "middle" => &[WM_MBUTTONDOWN, WM_MBUTTONUP],
        "over" => &[WM_MOUSEMOVE],
        _ => &[WM_LBUTTONDOWN, WM_LBUTTONUP, WM_USER],
    };
    // The last one of these is only known to programs that asked for the newer way.
    list.iter().filter(|m| version >= 3 || ![WM_CONTEXTMENU, select].contains(m)).map(|m| if version >= 4 { ((y as u16 as usize) << 16 | x as u16 as usize, ((id as u16 as isize) << 16) | *m as isize) } else { (id as usize, *m as isize) }).collect()
}

/// Hands a click on to the program of an icon.
pub fn press(no: u32, what: &str) {
    let Some((win, id, call, version)) = SHELF.lock().unwrap().icons.iter().find(|i| i.no == no).map(|i| (i.win, i.id, i.call, i.version)) else { return };
    if call == 0 {
        // Windows Security does not say what it wants to hear; it has a page of its own.
        if super::apps::file_of(pid(HWND(win as *mut _))).to_lowercase().ends_with("\\securityhealthsystray.exe") && what != "over" {
            super::start::open("windowsdefender:".into());
        }
        return;
    }
    let (x, y) = crate::sys::pointer();
    unsafe {
        let h = HWND(win as *mut _);
        // Its menu may come to the front, or it would never close again.
        let _ = AllowSetForegroundWindow(pid(h));
        for (wp, lp) in click(what, version, id, x, y) {
            let _ = PostMessageW(Some(h), call, WPARAM(wp), LPARAM(lp));
        }
    }
}

/// The picture of an icon for the page. Old ones have no alpha, only a mask.
unsafe fn png(i: HICON) -> Option<String> {
    let mut info = ICONINFO::default();
    GetIconInfo(i, &mut info).ok()?;
    let grab = |b: HBITMAP| -> Option<(usize, usize, Vec<u8>)> {
        let mut m = BITMAP::default();
        if b.is_invalid() || GetObjectW(b.into(), size_of::<BITMAP>() as i32, Some(&mut m as *mut _ as *mut _)) == 0 || !(1..=512).contains(&m.bmWidth) || !(1..=1024).contains(&m.bmHeight) {
            return None;
        }
        let (w, h) = (m.bmWidth as usize, m.bmHeight as usize);
        let mut px = vec![0u8; w * h * 4];
        let mut head = BITMAPINFO { bmiHeader: BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: w as i32, biHeight: -(h as i32), biPlanes: 1, biBitCount: 32, ..Default::default() }, ..Default::default() };
        let dc = GetDC(None);
        let got = GetDIBits(dc, b, 0, h as u32, Some(px.as_mut_ptr() as *mut _), &mut head, DIB_RGB_COLORS);
        ReleaseDC(None, dc);
        (got != 0).then_some((w, h, px))
    };
    let (color, mask) = (grab(info.hbmColor), grab(info.hbmMask));
    let _ = DeleteObject(info.hbmColor.into());
    let _ = DeleteObject(info.hbmMask.into());
    let (w, h, px) = join(color, mask)?;
    let mut out = std::io::Cursor::new(vec![]);
    image::RgbaImage::from_raw(w as u32, h as u32, px)?.write_to(&mut out, image::ImageFormat::Png).ok()?;
    Some(format!("data:image/png;base64,{}", super::apps::base64(&out.into_inner())))
}

type Px = (usize, usize, Vec<u8>);

/// Color and mask (both as blue, green, red, alpha) become one picture.
fn join(color: Option<Px>, mask: Option<Px>) -> Option<Px> {
    let (w, h, mut px) = match color {
        Some((w, h, mut px)) => {
            if px.chunks(4).all(|p| p[3] == 0) {
                for (k, p) in px.chunks_mut(4).enumerate() {
                    p[3] = if mask.as_ref().is_some_and(|m| m.2.get(k * 4).is_some_and(|v| *v != 0)) { 0 } else { 255 };
                }
            }
            (w, h, px)
        }
        // Black and white: the upper half says where it is, the lower one what color.
        None => {
            let (w, h, m) = mask?;
            let n = w * (h / 2) * 4;
            let px = (0..n / 4).flat_map(|k| { let c = m[n + k * 4]; [c, c, c, if m[k * 4] != 0 && c == 0 { 0 } else { 255 }] }).collect();
            (w, h / 2, px)
        }
    };
    px.chunks_mut(4).for_each(|p| p.swap(0, 2));
    (w > 0 && h > 0).then_some((w, h, px))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn message(what: u32, win: u32, id: u32, flags: u32, tip: &str) -> Vec<u8> {
        let mut b = vec![0u8; 964];
        let mut put = |at: usize, v: u32| b[at..at + 4].copy_from_slice(&v.to_le_bytes());
        for (at, v) in [(0, SIGN), (4, what), (8, 956), (12, win), (16, id), (20, flags), (24, 0x8001), (28, 77), (808, 4)] {
            put(at, v);
        }
        for (i, c) in tip.encode_utf16().enumerate() {
            b[32 + i * 2..34 + i * 2].copy_from_slice(&c.to_le_bytes());
        }
        b
    }

    #[test]
    fn what_programs_say_is_understood() {
        let s = read(&message(ADD, 0x10203, 9, 7, "Héllo")).unwrap();
        assert_eq!((s.what, s.win, s.id, s.flags, s.call, s.icon, s.tip.as_str(), s.version), (ADD, 0x10203, 9, 7, 0x8001, 77, "Héllo", 4));
        assert!(read(&[0; 964]).is_none() && read(&message(ADD, 1, 1, 7, "")[..100]).is_none() && read(&[]).is_none());
    }

    #[test]
    fn icons_come_change_and_go() {
        let mut s = Shelf::default();
        let say = |what, win, id, flags, tip: &str| read(&message(what, win, id, flags, tip)).unwrap();
        assert!(s.take(&say(ADD, 1, 1, 7, "one"), |_| 0) && s.take(&say(ADD, 1, 2, 7, "two"), |_| 0));
        // The same one again is not a second one.
        assert!(s.take(&say(ADD, 1, 1, 7, "uno"), |_| 0));
        assert_eq!(s.icons.iter().map(|i| (i.no, i.tip.as_str())).collect::<Vec<_>>(), [(1, "uno"), (2, "two")]);
        s.take(&say(VERSION, 1, 2, 0, ""), |_| 0);
        assert_eq!((s.icons[0].version, s.icons[1].version), (0, 4));
        // Without the flag the words are left alone.
        s.take(&say(CHANGE, 1, 2, 1, "x"), |_| 0);
        assert_eq!(s.icons[1].tip, "two");
        assert!(s.take(&say(DELETE, 1, 1, 0, ""), |_| 0) && !s.take(&say(DELETE, 1, 1, 0, ""), |_| 0));
        assert_eq!(s.icons.len(), 1);
    }

    #[test]
    fn an_icon_can_be_hidden() {
        let (mut s, mut b) = (Shelf::default(), message(ADD, 1, 1, 15, "a"));
        (b[288], b[292]) = (1, 1);
        s.take(&read(&b).unwrap(), |_| 0);
        assert!(s.icons[0].hidden);
        b[288] = 0;
        s.take(&read(&b).unwrap(), |_| 0);
        assert!(!s.icons[0].hidden);
    }

    #[test]
    fn clicks_are_said_the_way_the_program_wants() {
        assert_eq!(click("left", 0, 5, 10, 20), [(5, 0x201), (5, 0x202)]);
        assert_eq!(click("left", 3, 5, 10, 20), [(5, 0x201), (5, 0x202), (5, 0x400)]);
        assert_eq!(click("right", 4, 5, -3, 20), [(20 << 16 | 0xfffd, 5 << 16 | 0x204), (20 << 16 | 0xfffd, 5 << 16 | 0x205), (20 << 16 | 0xfffd, 5 << 16 | 0x7b)]);
    }

    #[test]
    fn old_pictures_get_their_shape_from_the_mask() {
        let (_, _, px) = join(Some((2, 1, vec![1, 2, 3, 0, 4, 5, 6, 0])), Some((2, 1, vec![0, 0, 0, 0, 255, 255, 255, 0]))).unwrap();
        assert_eq!(px, [3, 2, 1, 255, 6, 5, 4, 0]);
        let (w, h, px) = join(None, Some((1, 2, vec![0, 0, 0, 0, 255, 255, 255, 0]))).unwrap();
        assert_eq!((w, h, px), (1, 1, vec![255, 255, 255, 255]));
    }
}
