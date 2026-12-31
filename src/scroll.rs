//! IVY Volume: the mouse wheel over the taskbar turns the volume, 2 steps a notch.
//! Over the brightness icon next to the clock it changes the brightness instead.
//!
//! One thread holds a low-level mouse hook. The hook only looks and notes; the work
//! happens after it has returned, so the pointer never waits.
use serde::{Deserialize, Serialize};
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::Mutex;
use windows::Win32::Foundation::*;
use windows::Win32::Media::Audio::Endpoints::IAudioEndpointVolume;
use windows::Win32::Media::Audio::*;
use windows::Win32::System::Com::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::{GetCurrentThread, GetCurrentThreadId, SetThreadPriority, THREAD_PRIORITY_TIME_CRITICAL};
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;

#[derive(Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct VolumeCfg {
    pub on: bool,
    pub ctrl_mute: bool,
}
impl Default for VolumeCfg {
    fn default() -> Self {
        VolumeCfg { on: true, ctrl_mute: true }
    }
}

pub fn apply(c: &VolumeCfg) {
    VOLUME.store(c.on, Relaxed);
    CTRL_MUTE.store(c.ctrl_mute, Relaxed);
}

/// Scrolling on the taskbar changes the volume.
pub static VOLUME: AtomicBool = AtomicBool::new(true);
/// With Ctrl held, down mutes and up unmutes.
pub static CTRL_MUTE: AtomicBool = AtomicBool::new(true);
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

unsafe extern "system" fn hook(code: i32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    if code == HC_ACTION as i32 && wp.0 as u32 == WM_MOUSEWHEEL {
        let m = &*(lp.0 as *const MSLLHOOKSTRUCT);
        let delta = (m.mouseData >> 16) as u16 as i16 as i32;
        let class = class_at(m.pt);
        let (bar, flyout) = (is_taskbar(&class), is_flyout(&class));
        if bar || flyout {
            let on_icon = ICON.try_lock().ok().and_then(|r| *r).is_some_and(|r| m.pt.x >= r.left && m.pt.x < r.right && m.pt.y >= r.top && m.pt.y < r.bottom);
            let what = if on_icon { Some(TURN_BRIGHT) } else if bar && VOLUME.load(Relaxed) { Some(TURN_VOLUME) } else { None };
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
            SetTimer(None, 0, 60_000, None);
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
    fn knows_the_taskbar() {
        assert!(is_taskbar("Shell_TrayWnd") && is_taskbar("Shell_SecondaryTrayWnd"));
        assert!(!is_taskbar("Chrome_WidgetWin_1") && !is_taskbar("TopLevelWindowForOverflowXamlIsland"));
        assert!(is_flyout("TopLevelWindowForOverflowXamlIsland"));
    }
}
