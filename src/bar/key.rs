//! The Windows key on its own opens the Start menu of the bar instead of the one of Windows.
//!
//! A low-level keyboard hook, on a thread of its own, only looks at whether anything else is pressed
//! while the key is down. So Win+E, Win+L and all the others stay what they are, and nothing typed is
//! kept. When the key was pressed alone, a key that does not exist (`GHOST`) is pressed before it is
//! let go: Windows then takes it for a shortcut and leaves its menu closed. That shortcut is ours
//! (`RegisterHotKey`), and being called by it is what allows the bar to take the keyboard.
//!
//! The hook is not there while something is full screen: a game gets its keys untouched.
use std::cell::Cell;
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};
use std::sync::Arc;
use windows::Win32::Foundation::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::GetCurrentThreadId;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;

/// No keyboard has this key, and Windows gives it to nobody.
pub const GHOST: u16 = 0xE8;
/// On keys that this program presses itself: they are let through without a look.
pub const OURS: usize = 0x4956_594B;
const SET: u32 = WM_APP + 1;
const ALONE: u32 = WM_APP + 2;

/// Decides without Windows, so it can be tested.
#[derive(Default, Debug)]
struct Alone {
    down: bool,
    /// nothing else was pressed since
    clean: bool,
}

impl Alone {
    /// A key goes down or up. `win`: it is the Windows key. `held`: Windows had it for pressed before.
    /// True: it was pressed alone and is let go now.
    fn step(&mut self, win: bool, down: bool, held: bool) -> bool {
        match (win, down) {
            (true, true) => {
                // Held down it comes again and again. But after Win+L nobody heard it go up.
                if !self.down || !held {
                    (self.down, self.clean) = (true, true);
                }
                false
            }
            (true, false) => {
                // `held` is false when somebody else swallowed it, like the game mode of IVY Keyboard.
                let alone = self.down && self.clean && held;
                (self.down, self.clean) = (false, false);
                alone
            }
            (false, true) => {
                self.clean = false;
                false
            }
            _ => false,
        }
    }
}

thread_local! {
    static STATE: Cell<(bool, bool)> = const { Cell::new((false, false)) };
}

unsafe extern "system" fn hook(code: i32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    if code == HC_ACTION as i32 {
        let k = &*(lp.0 as *const KBDLLHOOKSTRUCT);
        if k.dwExtraInfo != OURS {
            let win = k.vkCode == VK_LWIN.0 as u32 || k.vkCode == VK_RWIN.0 as u32;
            let down = k.flags.0 & LLKHF_UP.0 == 0;
            let held = win && GetAsyncKeyState(k.vkCode as i32) < 0;
            let (d, c) = STATE.get();
            let mut a = Alone { down: d, clean: c };
            let alone = a.step(win, down, held);
            STATE.set((a.down, a.clean));
            if alone {
                // It is let go a moment later, by this thread: a hook has to be quick.
                let _ = PostThreadMessageW(GetCurrentThreadId(), ALONE, WPARAM(k.vkCode as usize), LPARAM(0));
                return LRESULT(1);
            }
        }
    }
    CallNextHookEx(None, code, wp, lp)
}

/// One key for `SendInput`, marked as ours.
pub fn press(key: u16, up: bool) -> INPUT {
    // Without this mark Windows takes the key for the one on the number pad.
    let more = if key == VK_LWIN.0 || key == VK_RWIN.0 { KEYEVENTF_EXTENDEDKEY } else { KEYBD_EVENT_FLAGS(0) };
    INPUT { r#type: INPUT_KEYBOARD, Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: VIRTUAL_KEY(key), dwFlags: if up { more | KEYEVENTF_KEYUP } else { more }, dwExtraInfo: OURS, ..Default::default() } } }
}

pub struct WinKey {
    thread: Arc<AtomicU32>,
    on: Cell<bool>,
}

impl WinKey {
    pub fn start() -> WinKey {
        let thread: Arc<AtomicU32> = Default::default();
        let id = thread.clone();
        std::thread::Builder::new()
            .name("windows key".into())
            .spawn(move || unsafe {
                let mut m = MSG::default();
                // So the queue is there before anybody writes to it.
                let _ = PeekMessageW(&mut m, None, 0, 0, PM_NOREMOVE);
                id.store(GetCurrentThreadId(), Relaxed);
                let mut h: Option<HHOOK> = None;
                while GetMessageW(&mut m, None, 0, 0).as_bool() {
                    match m.message {
                        SET => {
                            let want = m.wParam.0 != 0;
                            if want && h.is_none() {
                                STATE.set((false, false));
                                h = GetModuleHandleW(None).ok().and_then(|i| SetWindowsHookExW(WH_KEYBOARD_LL, Some(hook), Some(i.into()), 0).ok());
                            } else if let Some(x) = h.take_if(|_| !want) {
                                let _ = UnhookWindowsHookEx(x);
                            }
                        }
                        ALONE => {
                            let win = m.wParam.0 as u16;
                            SendInput(&[press(GHOST, false), press(GHOST, true), press(win, true)], std::mem::size_of::<INPUT>() as i32);
                        }
                        _ => {}
                    }
                }
            })
            .unwrap();
        WinKey { thread, on: Cell::new(false) }
    }

    /// Listens, or does not. Only a change costs something.
    pub fn set(&self, on: bool) {
        let id = self.thread.load(Relaxed);
        if id != 0 && self.on.get() != on && unsafe { PostThreadMessageW(id, SET, WPARAM(on as usize), LPARAM(0)) }.is_ok() {
            self.on.set(on);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_pressed_alone() {
        let mut a = Alone::default();
        assert!(!a.step(true, true, false) && a.step(true, false, true));
        // Held down it repeats.
        assert!(!a.step(true, true, false) && !a.step(true, true, true) && a.step(true, false, true));
        // Win+E is not the key alone, whichever goes up first.
        a.step(true, true, false);
        a.step(false, true, false);
        a.step(false, false, false);
        assert!(!a.step(true, false, true));
        // Something was held before: Ctrl, then Win, as with Ctrl+Win+Left.
        a.step(false, true, false);
        a.step(true, true, false);
        a.step(false, true, false);
        assert!(!a.step(true, false, true));
        // After Win+L the key going up is never heard of. The next press counts all the same.
        a.step(true, true, false);
        a.step(false, true, false);
        assert!(!a.step(true, true, false) && a.step(true, false, true));
        // Swallowed by somebody else: then it is not for us either.
        a.step(true, true, false);
        assert!(!a.step(true, false, false));
        // Let go without ever having gone down here.
        assert!(!a.step(true, false, true));
    }
}
