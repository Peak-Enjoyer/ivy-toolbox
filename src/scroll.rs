//! IVY Volume: the mouse wheel at the bottom edge of any monitor turns the volume, 2 steps
//! a notch. The place counts, not the window there, so it also works where Windows shows no
//! taskbar and while something full screen covers it. A game that keeps the pointer to itself
//! never lets it reach the edge: there it is Alt and the wheel.
//! Over the brightness icon next to the clock it changes the brightness instead.
//!
//! One thread holds a low-level mouse hook. The hook only looks and notes; the work
//! happens after it has returned, so the pointer never waits.
use serde::{Deserialize, Serialize};
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::Mutex;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::Media::Audio::Endpoints::IAudioEndpointVolume;
use windows::Win32::Media::Audio::*;
use windows::Win32::System::Com::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::{GetCurrentThread, GetCurrentThreadId, SetThreadPriority, THREAD_PRIORITY_TIME_CRITICAL};
use windows::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;

#[derive(Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct VolumeCfg {
    pub on: bool,
    pub ctrl_mute: bool,
    /// The bottom edge of every monitor counts, not only a taskbar.
    pub edges: bool,
    /// Alt and the wheel while a game keeps the pointer to itself.
    pub alt: bool,
}
impl Default for VolumeCfg {
    fn default() -> Self {
        VolumeCfg { on: true, ctrl_mute: true, edges: true, alt: true }
    }
}

pub fn apply(c: &VolumeCfg) {
    VOLUME.store(c.on, Relaxed);
    CTRL_MUTE.store(c.ctrl_mute, Relaxed);
    EDGES.store(c.edges, Relaxed);
    ALT.store(c.alt, Relaxed);
}

/// Scrolling on the taskbar changes the volume.
pub static VOLUME: AtomicBool = AtomicBool::new(true);
/// With Ctrl held, down mutes and up unmutes.
pub static CTRL_MUTE: AtomicBool = AtomicBool::new(true);
pub static EDGES: AtomicBool = AtomicBool::new(true);
pub static ALT: AtomicBool = AtomicBool::new(true);
/// As high as the Windows 11 taskbar, before scaling.
const EDGE: i32 = 48;
/// Where the brightness icon is, while the pointer is on it.
static ICON: Mutex<Option<RECT>> = Mutex::new(None);

const TURN_VOLUME: u32 = WM_APP + 1;
const TURN_BRIGHT: u32 = WM_APP + 2;

pub fn over_icon(r: Option<RECT>) {
    *ICON.lock().unwrap() = r;
}

/// Whole notches out of the wheel's movement. Fine wheels and touchpads send small
/// pieces, which add up.
fn notches(rest: &mut i32, delta: i32) -> i32 {
    // Turning back drops what was left over from the other way.
    if (*rest > 0) != (delta > 0) {
        *rest = 0;
    }
    *rest += delta;
    let n = *rest / 120;
    *rest -= n * 120;
    n
}

fn is_taskbar(class: &str) -> bool {
    class == "Shell_TrayWnd" || class == "Shell_SecondaryTrayWnd"
}

/// The hidden icons that open above the taskbar.
fn is_flyout(class: &str) -> bool {
    class == "TopLevelWindowForOverflowXamlIsland" || class == "NotifyIconOverflowWindow"
}

unsafe fn class_at(p: POINT) -> String {
    let w = GetAncestor(WindowFromPoint(p), GA_ROOT);
    let mut name = [0u16; 64];
    let n = GetClassNameW(w, &mut name) as usize;
    String::from_utf16_lossy(&name[..n])
}

fn in_edge(p: POINT, screen: RECT, dpi: u32) -> bool {
    p.y >= screen.bottom - EDGE * dpi as i32 / 96
}

unsafe fn screen_of(m: HMONITOR) -> Option<RECT> {
    let mut i = MONITORINFO { cbSize: std::mem::size_of::<MONITORINFO>() as u32, ..Default::default() };
    GetMonitorInfoW(m, &mut i).as_bool().then_some(i.rcMonitor)
}

/// Is the pointer at the bottom of the monitor it is on?
unsafe fn at_edge(p: POINT) -> bool {
    let m = MonitorFromPoint(p, MONITOR_DEFAULTTONEAREST);
    let (mut x, mut y) = (96, 96);
    let _ = GetDpiForMonitor(m, MDT_EFFECTIVE_DPI, &mut x, &mut y);
    screen_of(m).is_some_and(|r| in_edge(p, r, y))
}

unsafe fn pointer_hidden() -> bool {
    let mut c = CURSORINFO { cbSize: std::mem::size_of::<CURSORINFO>() as u32, ..Default::default() };
    GetCursorInfo(&mut c).is_ok() && c.flags.0 == 0
}

/// Is the pointer locked into a part of the desktop?
unsafe fn pointer_caged() -> bool {
    let mut r = RECT::default();
    GetClipCursor(&mut r).is_ok() && (r.right - r.left < GetSystemMetrics(SM_CXVIRTUALSCREEN) || r.bottom - r.top < GetSystemMetrics(SM_CYVIRTUALSCREEN))
}

/// Does the window in front fill its monitor?
unsafe fn full_screen() -> bool {
    let w = GetForegroundWindow();
    let mut r = RECT::default();
    GetWindowRect(w, &mut r).is_ok()
        && screen_of(MonitorFromWindow(w, MONITOR_DEFAULTTONEAREST)).is_some_and(|s| r.left <= s.left && r.top <= s.top && r.right >= s.right && r.bottom >= s.bottom)
}

/// Does this turn of the wheel, away from a taskbar, belong to the volume?
unsafe fn for_volume(p: POINT) -> bool {
    let hidden = pointer_hidden();
    // A hidden pointer in a cage is a game being played: its wheel picks weapons, wherever
    // the unseen pointer happens to be.
    if EDGES.load(Relaxed) && at_edge(p) && !(hidden && pointer_caged()) {
        return true;
    }
    ALT.load(Relaxed) && hidden && GetAsyncKeyState(VK_MENU.0 as i32) < 0 && (pointer_caged() || full_screen())
}

unsafe extern "system" fn hook(code: i32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    if code == HC_ACTION as i32 && wp.0 as u32 == WM_MOUSEWHEEL {
        let m = &*(lp.0 as *const MSLLHOOKSTRUCT);
        let delta = (m.mouseData >> 16) as u16 as i16 as i32;
        let class = class_at(m.pt);
        let (bar, flyout) = (is_taskbar(&class), is_flyout(&class));
        let volume = VOLUME.load(Relaxed) && !flyout && (bar || for_volume(m.pt));
        if bar || flyout || volume {
            let on_icon = (bar || flyout) && ICON.try_lock().ok().and_then(|r| *r).is_some_and(|r| m.pt.x >= r.left && m.pt.x < r.right && m.pt.y >= r.top && m.pt.y < r.bottom);
            let what = if on_icon { Some(TURN_BRIGHT) } else if volume { Some(TURN_VOLUME) } else { None };
            if let Some(what) = what {
                let _ = PostThreadMessageW(GetCurrentThreadId(), what, WPARAM(0), LPARAM(delta as isize));
                // Nobody else gets this turn of the wheel.
                return LRESULT(1);
            }
        }
    }
    CallNextHookEx(None, code, wp, lp)
}

/// Presses a volume key, so Windows shows its own volume bar.
unsafe fn press(key: VIRTUAL_KEY) {
    let one = |flags| INPUT { r#type: INPUT_KEYBOARD, Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: key, dwFlags: flags, ..Default::default() } } };
    SendInput(&[one(KEYBD_EVENT_FLAGS(0)), one(KEYEVENTF_KEYUP)], std::mem::size_of::<INPUT>() as i32);
}

/// Is the default speaker muted?
unsafe fn muted() -> Option<bool> {
    let all: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL).ok()?;
    let speaker = all.GetDefaultAudioEndpoint(eRender, eMultimedia).ok()?;
    let volume: IAudioEndpointVolume = speaker.Activate(CLSCTX_ALL, None).ok()?;
    Some(volume.GetMute().ok()?.as_bool())
}

/// `bright` gets the notches turned over the brightness icon.
pub fn start(bright: impl Fn(i32) + Send + 'static) {
    std::thread::Builder::new()
        .name("wheel".into())
        .spawn(move || unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            let inst = GetModuleHandleW(None).unwrap_or_default();
            // Every move of the mouse passes through here, so nothing may hold it up.
            let _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_TIME_CRITICAL);
            let listen = || SetWindowsHookExW(WH_MOUSE_LL, Some(hook), Some(inst.into()), 0);
            let mut ear = listen().ok();
            // Windows drops a listener without a word if the PC was too busy to let it answer.
            // Games do that often, so listen anew every few seconds.
            SetTimer(None, 0, 10_000, None);
            let (mut volume, mut light) = (0, 0);
            let mut m = MSG::default();
            while GetMessageW(&mut m, None, 0, 0).as_bool() {
                match m.message {
                    WM_TIMER => {
                        if let Ok(new) = listen() {
                            if let Some(old) = ear.replace(new) {
                                let _ = UnhookWindowsHookEx(old);
                            }
                        }
                    }
                    TURN_BRIGHT => {
                        let n = notches(&mut light, m.lParam.0 as i32);
                        if n != 0 {
                            bright(n);
                        }
                    }
                    TURN_VOLUME => {
                        let n = notches(&mut volume, m.lParam.0 as i32);
                        if n == 0 {
                            continue;
                        }
                        if CTRL_MUTE.load(Relaxed) && GetAsyncKeyState(VK_CONTROL.0 as i32) < 0 {
                            if muted() == Some(n > 0) {
                                press(VK_VOLUME_MUTE);
                            }
                        } else {
                            // Each press is 2 of 100.
                            for _ in 0..n.abs().min(10) {
                                press(if n > 0 { VK_VOLUME_UP } else { VK_VOLUME_DOWN });
                            }
                        }
                    }
                    _ => {
                        DispatchMessageW(&m);
                    }
                }
            }
        })
        .unwrap();
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn wheel_pieces_add_up() {
        let mut r = 0;
        assert_eq!(notches(&mut r, 120), 1);
        assert_eq!(notches(&mut r, -240), -2);
        assert_eq!((notches(&mut r, 40), notches(&mut r, 40), notches(&mut r, 40)), (0, 0, 1));
        assert_eq!((notches(&mut r, 100), notches(&mut r, -100), notches(&mut r, -20)), (0, 0, -1));
    }
    #[test]
    fn finds_the_bottom_edge() {
        // Left of the main monitor and hanging lower; below it, at 125 %.
        let (left, below) = (RECT { left: -1080, top: 101, right: 0, bottom: 2021 }, RECT { left: 1077, top: 1440, right: 2997, bottom: 2520 });
        let at = |x, y| POINT { x, y };
        assert!(in_edge(at(-500, 2020), left, 96) && in_edge(at(-500, 1973), left, 96) && !in_edge(at(-500, 1972), left, 96));
        assert!(in_edge(at(2000, 2460), below, 120) && !in_edge(at(2000, 2459), below, 120));
    }
    #[test]
    fn old_settings_get_the_new_switches() {
        let c: VolumeCfg = serde_json::from_str(r#"{"on":true,"ctrl_mute":false}"#).unwrap();
        assert!(c.on && !c.ctrl_mute && c.edges && c.alt);
    }
    #[test]
    fn knows_the_taskbar() {
        assert!(is_taskbar("Shell_TrayWnd") && is_taskbar("Shell_SecondaryTrayWnd"));
        assert!(!is_taskbar("Chrome_WidgetWin_1") && !is_taskbar("TopLevelWindowForOverflowXamlIsland"));
        assert!(is_flyout("TopLevelWindowForOverflowXamlIsland"));
    }
}
