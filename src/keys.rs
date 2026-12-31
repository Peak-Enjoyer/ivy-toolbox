//! The keys of a keyboard by their place, as the page names them ("KeyQ" is the key left of
//! "KeyW", whatever is printed on it): the number USB uses for each, and the one Windows uses.
//! What is printed on them comes from the keyboard layout in use, so AZERTY reads as AZERTY.
use serde_json::{json, Value};
use windows::Win32::UI::Input::KeyboardAndMouse::*;

pub struct Key {
    pub code: &'static str,
    /// USB usage on the keyboard page
    pub usb: u8,
    /// what Windows calls a scan code; E0xx for the extended ones
    pub scan: u16,
    /// empty = whatever the layout prints on it
    pub name: &'static str,
}

macro_rules! keys {
    ($($code:literal $usb:literal $scan:literal $name:literal;)*) => { &[$(Key { code: $code, usb: $usb, scan: $scan, name: $name }),*] };
}

pub const KEYS: &[Key] = keys![
    "KeyA" 0x04 0x1E ""; "KeyB" 0x05 0x30 ""; "KeyC" 0x06 0x2E ""; "KeyD" 0x07 0x20 ""; "KeyE" 0x08 0x12 ""; "KeyF" 0x09 0x21 "";
    "KeyG" 0x0A 0x22 ""; "KeyH" 0x0B 0x23 ""; "KeyI" 0x0C 0x17 ""; "KeyJ" 0x0D 0x24 ""; "KeyK" 0x0E 0x25 ""; "KeyL" 0x0F 0x26 "";
    "KeyM" 0x10 0x32 ""; "KeyN" 0x11 0x31 ""; "KeyO" 0x12 0x18 ""; "KeyP" 0x13 0x19 ""; "KeyQ" 0x14 0x10 ""; "KeyR" 0x15 0x13 "";
    "KeyS" 0x16 0x1F ""; "KeyT" 0x17 0x14 ""; "KeyU" 0x18 0x16 ""; "KeyV" 0x19 0x2F ""; "KeyW" 0x1A 0x11 ""; "KeyX" 0x1B 0x2D "";
    "KeyY" 0x1C 0x15 ""; "KeyZ" 0x1D 0x2C "";
    "Digit1" 0x1E 0x02 ""; "Digit2" 0x1F 0x03 ""; "Digit3" 0x20 0x04 ""; "Digit4" 0x21 0x05 ""; "Digit5" 0x22 0x06 "";
    "Digit6" 0x23 0x07 ""; "Digit7" 0x24 0x08 ""; "Digit8" 0x25 0x09 ""; "Digit9" 0x26 0x0A ""; "Digit0" 0x27 0x0B "";
    "Enter" 0x28 0x1C "Enter"; "Escape" 0x29 0x01 "Esc"; "Backspace" 0x2A 0x0E "Backspace"; "Tab" 0x2B 0x0F "Tab"; "Space" 0x2C 0x39 "Space";
    "Minus" 0x2D 0x0C ""; "Equal" 0x2E 0x0D ""; "BracketLeft" 0x2F 0x1A ""; "BracketRight" 0x30 0x1B ""; "Backslash" 0x31 0x2B "";
    "Semicolon" 0x33 0x27 ""; "Quote" 0x34 0x28 ""; "Backquote" 0x35 0x29 ""; "Comma" 0x36 0x33 ""; "Period" 0x37 0x34 ""; "Slash" 0x38 0x35 "";
    "CapsLock" 0x39 0x3A "Caps Lock";
    "F1" 0x3A 0x3B "F1"; "F2" 0x3B 0x3C "F2"; "F3" 0x3C 0x3D "F3"; "F4" 0x3D 0x3E "F4"; "F5" 0x3E 0x3F "F5"; "F6" 0x3F 0x40 "F6";
    "F7" 0x40 0x41 "F7"; "F8" 0x41 0x42 "F8"; "F9" 0x42 0x43 "F9"; "F10" 0x43 0x44 "F10"; "F11" 0x44 0x57 "F11"; "F12" 0x45 0x58 "F12";
    "PrintScreen" 0x46 0xE037 "Print Screen"; "ScrollLock" 0x47 0x46 "Scroll Lock"; "Pause" 0x48 0x45 "Pause";
    "Insert" 0x49 0xE052 "Insert"; "Home" 0x4A 0xE047 "Home"; "PageUp" 0x4B 0xE049 "Page Up"; "Delete" 0x4C 0xE053 "Delete";
    "End" 0x4D 0xE04F "End"; "PageDown" 0x4E 0xE051 "Page Down";
    "ArrowRight" 0x4F 0xE04D "Right"; "ArrowLeft" 0x50 0xE04B "Left"; "ArrowDown" 0x51 0xE050 "Down"; "ArrowUp" 0x52 0xE048 "Up";
    "NumLock" 0x53 0xE045 "Num Lock"; "NumpadDivide" 0x54 0xE035 "Num /"; "NumpadMultiply" 0x55 0x37 "Num *"; "NumpadSubtract" 0x56 0x4A "Num -";
    "NumpadAdd" 0x57 0x4E "Num +"; "NumpadEnter" 0x58 0xE01C "Num Enter"; "Numpad1" 0x59 0x4F "Num 1"; "Numpad2" 0x5A 0x50 "Num 2";
    "Numpad3" 0x5B 0x51 "Num 3"; "Numpad4" 0x5C 0x4B "Num 4"; "Numpad5" 0x5D 0x4C "Num 5"; "Numpad6" 0x5E 0x4D "Num 6"; "Numpad7" 0x5F 0x47 "Num 7";
    "Numpad8" 0x60 0x48 "Num 8"; "Numpad9" 0x61 0x49 "Num 9"; "Numpad0" 0x62 0x52 "Num 0"; "NumpadDecimal" 0x63 0x53 "Num .";
    "IntlBackslash" 0x64 0x56 ""; "ContextMenu" 0x65 0xE05D "Menu";
    "ControlLeft" 0xE0 0x1D "Ctrl"; "ShiftLeft" 0xE1 0x2A "Shift"; "AltLeft" 0xE2 0x38 "Alt"; "MetaLeft" 0xE3 0xE05B "Win";
    "ControlRight" 0xE4 0xE01D "Right Ctrl"; "ShiftRight" 0xE5 0x36 "Right Shift"; "AltRight" 0xE6 0xE038 "Alt Gr"; "MetaRight" 0xE7 0xE05C "Right Win";
];

pub fn find(code: &str) -> Option<&'static Key> {
    KEYS.iter().find(|k| k.code == code)
}

impl Key {
    /// Ctrl, Shift, Alt and Win: the bit USB keeps for each.
    pub fn modifier(&self) -> Option<u8> {
        (self.usb >= 0xE0).then(|| 1 << (self.usb & 7))
    }
    /// What is printed on it.
    pub fn label(&self) -> String {
        if !self.name.is_empty() {
            return self.name.into();
        }
        printed(self.scan).map(String::from).unwrap_or_else(|| self.code.trim_start_matches("Key").trim_start_matches("Digit").into())
    }
}

fn printed(scan: u16) -> Option<char> {
    unsafe {
        let layout = GetKeyboardLayout(0);
        let vk = MapVirtualKeyExW(scan as u32, MAPVK_VSC_TO_VK_EX, Some(layout));
        // The top bit marks a dead key such as ^ on a French keyboard.
        let c = MapVirtualKeyExW(vk, MAPVK_VK_TO_CHAR, Some(layout)) & 0x7FFF_FFFF;
        char::from_u32(c).filter(|c| !c.is_control() && !c.is_whitespace() && *c != '\0')
    }
}

/// The key that types this letter here: on AZERTY, "A" is "KeyQ".
pub fn typing(letter: char) -> &'static Key {
    KEYS.iter().find(|k| k.name.is_empty() && printed(k.scan) == Some(letter)).or_else(|| find(&format!("Key{letter}"))).unwrap_or(&KEYS[0])
}

/// "ControlLeft+KeyC" to the modifiers and the one key USB wants. A modifier alone is fine.
pub fn combo(s: &str) -> Option<(u8, u8)> {
    let (mut mods, mut key) = (0u8, None);
    for p in s.split('+').filter(|p| !p.is_empty()) {
        let k = find(p)?;
        match k.modifier() {
            Some(m) => mods |= m,
            None if key.is_some() => return None,
            None => key = Some(k.usb),
        }
    }
    (mods != 0 || key.is_some()).then_some((mods, key.unwrap_or(0)))
}

/// The other way round, for profiles of the mouse's original program.
pub fn combo_name(mods: u8, key: u8) -> Option<String> {
    let mut v: Vec<&str> = KEYS.iter().filter(|k| k.modifier().is_some_and(|m| mods & m != 0)).map(|k| k.code).collect();
    if key != 0 {
        v.push(KEYS.iter().find(|k| k.usb == key)?.code);
    }
    (!v.is_empty()).then(|| v.join("+"))
}

/// Presses or lets go of a key the way a keyboard would, so games notice it as well.
pub fn send(k: &Key, down: bool) {
    let mut flags = KEYEVENTF_SCANCODE;
    if k.scan > 0xFF {
        flags |= KEYEVENTF_EXTENDEDKEY;
    }
    if !down {
        flags |= KEYEVENTF_KEYUP;
    }
    // By its place alone Windows would take Pause for Num Lock.
    let ki = if k.scan == 0x45 { KEYBDINPUT { wVk: VK_PAUSE, wScan: 0x45, dwFlags: flags & !KEYEVENTF_SCANCODE, ..Default::default() } } else { KEYBDINPUT { wScan: k.scan & 0xFF, dwFlags: flags, ..Default::default() } };
    let i = INPUT { r#type: INPUT_KEYBOARD, Anonymous: INPUT_0 { ki } };
    unsafe {
        SendInput(&[i], std::mem::size_of::<INPUT>() as i32);
    }
}

pub fn about() -> Value {
    KEYS.iter().map(|k| json!([k.code, k.label()])).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn every_key_is_there_once() {
        for (i, a) in KEYS.iter().enumerate() {
            for b in &KEYS[i + 1..] {
                assert!(a.code != b.code && a.usb != b.usb && a.scan != b.scan, "{} {}", a.code, b.code);
            }
            assert!(!a.label().is_empty());
        }
    }
    #[test]
    fn combinations() {
        assert_eq!(combo("ControlLeft+KeyC"), Some((1, 6)));
        assert_eq!(combo("AltLeft+F4"), Some((4, 0x3D)));
        assert_eq!(combo("MetaLeft"), Some((8, 0)));
        for bad in ["", "KeyA+KeyB", "Nonsense", "F13"] {
            assert_eq!(combo(bad), None, "{bad}");
        }
        assert_eq!(combo_name(1, 6).as_deref(), Some("ControlLeft+KeyC"));
        assert_eq!(combo_name(0, 0), None);
    }
    #[test]
    fn letters_are_found_where_the_layout_has_them() {
        for c in ['A', 'C', 'Z', 'V'] {
            assert_eq!(typing(c).label(), c.to_string());
        }
    }
}
