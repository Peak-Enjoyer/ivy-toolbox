//! The language of the Inphic IN9 mouse (USB 248A:5B2F, its receiver).
//!
//! Everything here is what the mouse's original program sends, read out of that program;
//! nothing is guessed, and its firmware commands are not here at all. A message is a HID
//! feature report of 33 bytes: `0C 01 command 00 counter` and then the contents, mostly
//! `01 length data`. The program waits 60 ms after each one, and so does this.
//! The mouse keeps what it is told in its own memory and cannot be asked for it.
use crate::color::C;
use std::time::Duration;
use windows::core::{HSTRING, PCWSTR};
use windows::Win32::Devices::DeviceAndDriverInstallation::*;
use windows::Win32::Devices::HumanInterfaceDevice::*;
use windows::Win32::Foundation::*;
use windows::Win32::Storage::FileSystem::*;

pub const RECEIVER: &str = "vid_248a&pid_5b2f";
pub const SIZE: usize = 33;
/// The buttons in the order of the settings; the mouse itself has the two at the thumb the
/// other way round.
pub const BUTTONS: [&str; 6] = ["left", "right", "middle", "forward", "back", "dpi"];
const PLACE: [u8; 6] = [0, 1, 2, 4, 3, 5];

/// DPI the sensor can do, in steps of 50.
const STEPS: [u16; 59] = [
    4, 6, 8, 10, 12, 14, 16, 18, 20, 22, 24, 26, 28, 30, 32, 34, 36, 38, 40, 42, 44, 46, 48, 50, 52, 54, 56, 58, 60, 62, 64, 66, 68, 70, 72, 74, 76, 78, 80, 82, 84, 86, 88, 90, 92, 94, 96, 98, 100, 110, 120, 128, 140,
    150, 160, 170, 180, 190, 200,
];
pub const STAGES: usize = 6;

pub fn dpi_values() -> Vec<u32> {
    STEPS.iter().map(|s| *s as u32 * 50).collect()
}
/// The nearest value the mouse can do, as its place in the list.
pub fn dpi_step(dpi: u32) -> usize {
    (0..STEPS.len()).min_by_key(|&i| (STEPS[i] as u32 * 50).abs_diff(dpi)).unwrap_or(0)
}

/// One thing the mouse is to remember. Sent when it differs from what was sent before.
#[derive(Clone, Debug, PartialEq)]
pub struct Block {
    pub id: String,
    pub command: u8,
    /// more than one for a macro, which goes in parts
    pub parts: Vec<Vec<u8>>,
}

fn block(id: impl Into<String>, command: u8, body: Vec<u8>) -> Block {
    Block { id: id.into(), command, parts: vec![body] }
}

impl Block {
    /// To compare with what was sent, also after a restart.
    pub fn mark(&self) -> String {
        self.parts.iter().flatten().map(|b| format!("{b:02x}")).collect()
    }
}

pub fn packet(command: u8, counter: u8, body: &[u8]) -> [u8; SIZE] {
    let mut p = [0u8; SIZE];
    p[..5].copy_from_slice(&[0x0C, 0x01, command, 0x00, counter]);
    p[5..5 + body.len()].copy_from_slice(body);
    p
}

pub fn button(i: usize, code: [u8; 3]) -> Block {
    block(format!("button{i}"), 0x04, vec![1, 4, PLACE[i], code[0], code[1], code[2]])
}

/// `at` counts the stages from 0. All of them are in use; the rest of the six stay off.
pub fn dpi(stages: &[u32], at: usize) -> Block {
    let n = stages.len().clamp(1, STAGES);
    let mut b = vec![1, 0x12, (at.min(n - 1) as u8 + 1) << 4 | n as u8, (1u8 << n) - 1];
    for i in 0..STAGES {
        let v = dpi_step(stages.get(i).copied().unwrap_or(800)) as u16 + 1;
        b.extend(v.to_le_bytes());
    }
    b.resize(20, 0);
    block("dpi", 0x05, b)
}

pub fn dpi_colors(colors: &[C]) -> Block {
    let mut b = vec![1, 0x18];
    for i in 0..8 {
        b.extend(colors.get(i).copied().unwrap_or(C(1.0, 1.0, 1.0)).bytes());
    }
    block("dpi_colors", 0x06, b)
}

pub const RATES: [u16; 4] = [125, 250, 500, 1000];
pub fn rate(hz: u16) -> Block {
    block("rate", 0x07, vec![1, 1, match hz { 125 => 8, 250 => 4, 500 => 2, _ => 1 }])
}
/// How high the mouse may be lifted and still move the pointer: 1 or 2 mm.
pub fn lift(mm: u8) -> Block {
    block("lift", 0x09, vec![1, 2, mm.clamp(1, 2)])
}
/// How long a button has to rest before the next click counts: 0 to 30 ms in steps of 2.
pub fn debounce(ms: u8) -> Block {
    block("debounce", 0x0A, vec![1, 1, ms.min(30) & !1])
}
pub fn sleep(minutes: u8, dark_while_moving: bool) -> Block {
    block("sleep", 0x0B, vec![1, 2, minutes.clamp(1, 10), dark_while_moving as u8])
}
pub fn wake(by_moving: bool) -> Block {
    block("wake", 0x0C, vec![1, 1, by_moving as u8])
}

pub struct Effect {
    pub id: &'static str,
    pub name: &'static str,
    pub mode: u8,
    /// most colors it takes; 0 = it has its own
    pub colors: usize,
    pub speed: bool,
}
const fn effect(id: &'static str, name: &'static str, mode: u8, colors: usize, speed: bool) -> Effect {
    Effect { id, name, mode, colors, speed }
}
pub const EFFECTS: &[Effect] = &[
    effect("off", "Off", 0, 0, false),
    effect("steady", "Steady", 3, 1, false),
    effect("breathe", "Breathing", 2, 7, true),
    effect("stream", "Color Stream", 1, 0, true),
    effect("neon", "Neon", 4, 0, true),
    effect("bands", "Color Bands", 6, 7, false),
    effect("flicker", "Flicker", 7, 2, true),
    effect("snake", "Snake", 5, 0, true),
    effect("stars", "Twinkling Stars", 8, 0, true),
    effect("wave", "Wave", 9, 0, true),
];

/// `speed` 0 to 2, `bright` 0 to 3.
pub fn light(id: &str, colors: &[C], speed: u8, bright: u8, back: bool) -> Block {
    let e = EFFECTS.iter().find(|e| e.id == id).unwrap_or(&EFFECTS[0]);
    let mut data = vec![e.mode, (bright.min(3) + 1) << 4 | (speed.min(2) + 1)];
    // Black means "not chosen" to the mouse.
    let mut list: Vec<[u8; 3]> = colors.iter().map(|c| c.bytes()).filter(|c| *c != [0; 3]).take(e.colors).collect();
    if list.is_empty() {
        list.push([0xFF; 3]);
    }
    match e.mode {
        1 => data.push(!back as u8),
        2 => {
            // One color goes into all seven places, as the original does it.
            let n = if list.len() == 1 { e.colors } else { list.len() };
            data.push(n as u8);
            (0..n).for_each(|i| data.extend(list[i % list.len()]));
        }
        3 | 6 | 7 => (0..e.colors).for_each(|i| data.extend(list[i % list.len()])),
        _ => {}
    }
    let mut b = vec![1, data.len() as u8];
    b.extend(data);
    block("light", 0x08, b)
}

/// What has to go before a light when the effect changes. The mouse keeps a color for every
/// effect: a message with another effect brings that old color back and its own color is
/// ignored. Only the next message with the same effect changes the color. `was` is the light
/// sent last, as `Block::mark` writes it. The colors differ by a hair, so that the mouse does
/// not take the second message for a repetition.
pub fn light_before(b: &Block, was: Option<&String>) -> Option<Block> {
    let p = b.parts.first().filter(|p| p.len() > 6 && [2, 3, 6, 7].contains(&p[2]))?;
    if was.and_then(|w| w.get(4..6)).and_then(|m| u8::from_str_radix(m, 16).ok()) == Some(p[2]) {
        return None;
    }
    let mut p = p.clone();
    *p.last_mut()? ^= 1;
    Some(Block { parts: vec![p], ..b.clone() })
}

/// One step of a macro as the mouse keeps it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Step {
    /// USB number of a key
    Key(u8),
    /// left 1, right 2, middle 4, back 8, forward 16
    Click(u8),
}
/// The original program numbers the parts in half a byte, which makes 15 parts at most.
pub const MOST_STEPS: usize = 125;

/// `(what, pressed, wait after it in ms)`; slots are numbered from 1.
pub fn makro(slot: u8, steps: &[(Step, bool, u16)]) -> Option<Block> {
    if steps.is_empty() || steps.len() > MOST_STEPS || !(1..=15).contains(&slot) {
        return None;
    }
    let mut data = vec![];
    for &(what, down, wait) in steps {
        let wait = wait.min(0xFFF);
        let (kind, code) = match what {
            Step::Key(k @ 0xE0..) => (0x20, 1 << (k & 7)),
            Step::Key(k) => (0x30, k),
            Step::Click(b) => (0x10, b),
        };
        data.extend([kind | if down { 0 } else { 0x80 } | (wait >> 8) as u8, wait as u8, code]);
    }
    let total = data.len().div_ceil(25) as u8;
    let parts = data
        .chunks(25)
        .enumerate()
        .map(|(i, c)| {
            let mut p = vec![(i as u8) << 4 | total, c.len() as u8 + 1, slot];
            p.extend(c);
            p
        })
        .collect();
    Some(Block { id: format!("macro{slot}"), command: 0x0E, parts })
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Run {
    Held,
    UntilAgain,
    Times(u8),
}
pub fn macro_button(slot: u8, run: Run) -> [u8; 3] {
    let (kind, n) = match run {
        Run::Held => (1, 0),
        Run::UntilAgain => (4, 0),
        Run::Times(n) => (2, n.max(1)),
    };
    [0x90, kind << 4 | slot & 15, n]
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Status {
    pub battery: u8,
    pub charging: bool,
    pub full: bool,
}
pub fn status(r: &[u8]) -> Option<Status> {
    (r.len() >= 20 && r[..3] == [0x0C, 0x01, 0x20] && r[6] != 0 && r[6] != 0xFF && r[18] <= 100).then(|| Status { battery: r[18], charging: r[19] == 1, full: r[19] == 2 })
}

/// The mouse tells when its DPI button was pressed: which stage it is on now, from 0.
pub fn stage_news(r: &[u8]) -> Option<usize> {
    (r.len() > 4 && r[0] == 5 && r[1] == 6 && (1..=STAGES as u8).contains(&r[4])).then(|| r[4] as usize - 1)
}

// ------------------------------------------------------------------ the wire

pub(crate) struct Handle(pub(crate) HANDLE);
unsafe impl Send for Handle {}
impl Drop for Handle {
    fn drop(&mut self) {
        unsafe {
            let _ = CloseHandle(self.0);
        }
    }
}

pub(crate) fn open(path: &str, access: u32) -> Option<Handle> {
    unsafe { CreateFileW(&HSTRING::from(path), access, FILE_SHARE_READ | FILE_SHARE_WRITE, None, OPEN_EXISTING, FILE_FLAGS_AND_ATTRIBUTES(0), None).ok().map(Handle) }
}

fn caps(h: &Handle) -> Option<HIDP_CAPS> {
    unsafe {
        let mut p = PHIDP_PREPARSED_DATA::default();
        if !HidD_GetPreparsedData(h.0, &mut p) {
            return None;
        }
        let mut c = HIDP_CAPS::default();
        let ok = HidP_GetCaps(p, &mut c) == HIDP_STATUS_SUCCESS;
        let _ = HidD_FreePreparsedData(p);
        ok.then_some(c)
    }
}

/// The mouse's channel with these sizes. It has others, one of which is for firmware:
/// those are never opened for writing.
fn find(fits: impl Fn(&HIDP_CAPS) -> bool) -> Option<String> {
    channels(RECEIVER).into_iter().find(|(_, c)| fits(c)).map(|c| c.0)
}

/// All channels of a device's second interface, looked at without opening them for anything.
pub(crate) fn channels(device: &str) -> Vec<(String, HIDP_CAPS)> {
    let mut found = vec![];
    unsafe {
        let guid = HidD_GetHidGuid();
        let set = SetupDiGetClassDevsW(Some(&guid), PCWSTR::null(), None, DIGCF_PRESENT | DIGCF_DEVICEINTERFACE);
        let Ok(set) = set else { return found };
        for i in 0.. {
            let mut itf = SP_DEVICE_INTERFACE_DATA { cbSize: std::mem::size_of::<SP_DEVICE_INTERFACE_DATA>() as u32, ..Default::default() };
            if SetupDiEnumDeviceInterfaces(set, None, &guid, i, &mut itf).is_err() {
                break;
            }
            let mut need = 0u32;
            let _ = SetupDiGetDeviceInterfaceDetailW(set, &itf, None, 0, Some(&mut need), None);
            if need == 0 {
                continue;
            }
            let mut buf = vec![0u64; (need as usize).div_ceil(8) + 1];
            let det = buf.as_mut_ptr() as *mut SP_DEVICE_INTERFACE_DETAIL_DATA_W;
            (*det).cbSize = std::mem::size_of::<SP_DEVICE_INTERFACE_DETAIL_DATA_W>() as u32;
            if SetupDiGetDeviceInterfaceDetailW(set, &itf, Some(det), need, None, None).is_ok() {
                let p = PCWSTR(std::ptr::addr_of!((*det).DevicePath) as *const u16).to_string().unwrap_or_default();
                let l = p.to_lowercase();
                if l.contains(device) && l.contains("mi_01") {
                    found.extend(open(&p, 0).and_then(|h| caps(&h)).map(|c| (p, c)));
                }
            }
        }
        let _ = SetupDiDestroyDeviceInfoList(set);
    }
    found
}

/// A stand-in for the tests: what it was sent, and when.
#[cfg(test)]
pub static STAND_IN: std::sync::Mutex<Option<Vec<(std::time::Instant, Block)>>> = std::sync::Mutex::new(None);

pub struct Mouse {
    /// `None` = the stand-in
    h: Option<Handle>,
    counter: u8,
}

impl Mouse {
    pub fn connect() -> Option<Mouse> {
        #[cfg(test)]
        if STAND_IN.lock().unwrap().is_some() {
            return Some(Mouse { h: None, counter: 0 });
        }
        let path = find(|c| c.UsagePage == 0xFF00 && c.Usage == 1 && c.FeatureReportByteLength as usize == SIZE)?;
        Some(Mouse { h: Some(open(&path, (GENERIC_READ | GENERIC_WRITE).0)?), counter: 0 })
    }

    fn put(&mut self, command: u8, body: &[u8]) -> bool {
        let p = packet(command, self.counter, body);
        self.counter = self.counter.wrapping_add(1);
        let Some(h) = &self.h else { return true };
        unsafe { HidD_SetFeature(h.0, p.as_ptr() as *const _, SIZE as u32) }
    }

    pub fn send(&mut self, b: &Block) -> bool {
        #[cfg(test)]
        if let (None, Some(l)) = (&self.h, &mut *STAND_IN.lock().unwrap()) {
            l.push((std::time::Instant::now(), b.clone()));
        }
        b.parts.iter().all(|p| {
            let ok = self.put(b.command, p);
            std::thread::sleep(Duration::from_millis(60));
            ok
        })
    }

    /// Battery. Changes nothing in the mouse. `Err` = the receiver is gone, `Ok(None)` = the
    /// mouse is asleep or off.
    pub fn status(&mut self) -> Result<Option<Status>, ()> {
        if self.h.is_none() {
            std::thread::sleep(Duration::from_millis(70));
            return Ok(Some(Status { battery: 85, ..Default::default() }));
        }
        for _ in 0..2 {
            if !self.put(0x20, &[]) {
                return Err(());
            }
            std::thread::sleep(Duration::from_millis(10));
            let mut r = [0xFFu8; SIZE];
            r[0] = 0x0C;
            if !self.h.as_ref().is_some_and(|h| unsafe { HidD_GetFeature(h.0, r.as_mut_ptr() as *mut _, SIZE as u32) }) {
                return Err(());
            }
            std::thread::sleep(Duration::from_millis(60));
            if let Some(s) = status(&r) {
                return Ok(Some(s));
            }
        }
        Ok(None)
    }
}

/// Waits for the mouse to say that its DPI changed. Only listens, and sleeps in between.
/// Returns when the receiver is gone.
pub fn listen(heard: impl Fn(usize)) {
    let Some(h) = find(|c| c.UsagePage == 1 && c.InputReportByteLength as usize == SIZE).and_then(|p| open(&p, GENERIC_READ.0)) else { return };
    let mut r = [0u8; SIZE];
    loop {
        let mut n = 0u32;
        if unsafe { ReadFile(h.0, Some(&mut r), Some(&mut n), None) }.is_err() || n == 0 {
            return;
        }
        if let Some(s) = stage_news(&r[..n as usize]) {
            heard(s);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::color::from_hex;

    #[test]
    fn a_message_looks_like_the_original_programs() {
        let p = packet(0x04, 7, &button(0, [0x10, 1, 0]).parts[0]);
        assert_eq!(p[..11], [0x0C, 1, 4, 0, 7, 1, 4, 0, 0x10, 1, 0]);
        assert_eq!(p[11..], [0; 22]);
    }
    #[test]
    fn the_thumb_buttons_sit_the_other_way_round() {
        assert_eq!(button(3, [0x10, 0x10, 0]).parts[0][2], 4);
        assert_eq!(button(4, [0x10, 0x08, 0]).parts[0][2], 3);
        let mut p = PLACE;
        p.sort();
        assert_eq!(p, [0, 1, 2, 3, 4, 5]);
    }
    #[test]
    fn dpi_stages() {
        assert_eq!((dpi_values()[0], *dpi_values().last().unwrap(), dpi_values().len()), (200, 10000, 59));
        // The user's own two: 5000 is step 0x30 and 600 is step 4, each sent one higher.
        let b = dpi(&[5000, 600], 1);
        assert_eq!(b.parts[0][..8], [1, 0x12, 0x22, 0b11, 0x31, 0, 5, 0]);
        assert_eq!(b.parts[0].len(), 20);
        for (list, at) in [(vec![], 9), (vec![800; 9], 99)] {
            let b = &dpi(&list, at).parts[0];
            assert!(b[2] >> 4 <= b[2] & 15 && b[2] & 15 >= 1 && b[2] & 15 <= 6 && b[3] != 0);
        }
        assert_eq!(dpi_step(1250), dpi_step(1200));
        assert_eq!(dpi_colors(&[from_hex("#ff8001").unwrap()]).parts[0][..5], [1, 0x18, 0xFF, 0x80, 1]);
    }
    #[test]
    fn performance() {
        assert_eq!([125, 250, 500, 1000].map(|h| rate(h).parts[0][2]), [8, 4, 2, 1]);
        assert_eq!(lift(9).parts[0], [1, 2, 2]);
        assert_eq!((debounce(12).parts[0][2], debounce(13).parts[0][2], debounce(200).parts[0][2]), (12, 12, 30));
        assert_eq!(sleep(6, false).parts[0], [1, 2, 6, 0]);
        assert_eq!(wake(true).parts[0], [1, 1, 1]);
    }
    #[test]
    fn lights() {
        let (red, blue) = (C(1.0, 0.0, 0.0), C(0.0, 0.0, 1.0));
        assert_eq!(light("off", &[], 1, 1, false).parts[0], [1, 2, 0, 0x22]);
        assert_eq!(light("steady", &[red], 0, 3, false).parts[0], [1, 5, 3, 0x41, 255, 0, 0]);
        let b = light("breathe", &[red, C(0.0, 0.0, 0.0), blue], 2, 0, false).parts[0].clone();
        assert_eq!(b, [1, 9, 2, 0x13, 2, 255, 0, 0, 0, 0, 255], "black left out");
        assert_eq!(light("breathe", &[blue], 2, 0, false).parts[0][5..], [0, 0, 255].repeat(7));
        assert_eq!(light("stream", &[], 1, 1, false).parts[0], [1, 3, 1, 0x22, 1]);
        assert_eq!(light("bands", &[red, blue], 1, 1, false).parts[0][1], 0x17);
        assert_eq!(light("flicker", &[], 1, 1, false).parts[0][1], 8);
        for e in EFFECTS {
            assert!(light(e.id, &[red; 12], 9, 9, true).parts[0].len() <= SIZE - 5, "{}", e.id);
        }
    }
    #[test]
    fn macros() {
        let b = makro(1, &[(Step::Key(0xE0), true, 0x123), (Step::Key(6), true, 9), (Step::Key(6), false, 5000), (Step::Click(1), false, 0)]).unwrap();
        assert_eq!(b.parts, [vec![0x01, 13, 1, 0x21, 0x23, 1, 0x30, 9, 6, 0xBF, 0xFF, 6, 0x90, 0, 1]]);
        let long = makro(2, &[(Step::Key(4), true, 1); MOST_STEPS]).unwrap();
        assert_eq!((long.parts.len(), long.parts[14][0], long.parts[0][1]), (15, 0xEF, 0x1A));
        assert!(long.parts.iter().all(|p| p.len() <= SIZE - 5));
        assert!(makro(1, &[]).is_none() && makro(0, &[(Step::Key(4), true, 1)]).is_none() && makro(1, &[(Step::Key(4), true, 1); MOST_STEPS + 1]).is_none());
        assert_eq!(macro_button(3, Run::Held), [0x90, 0x13, 0]);
        assert_eq!(macro_button(3, Run::UntilAgain), [0x90, 0x43, 0]);
        assert_eq!(macro_button(3, Run::Times(5)), [0x90, 0x23, 5]);
    }
    /// Asks the real mouse for its battery, which changes nothing in it:
    /// `cargo test --lib -- --ignored --nocapture real_mouse`
    #[test]
    #[ignore]
    fn real_mouse() {
        let mut m = Mouse::connect().expect("the receiver is not plugged in");
        println!("status: {:?}", m.status());
        let ear = find(|c| c.UsagePage == 1 && c.InputReportByteLength as usize == SIZE);
        println!("DPI news channel: {}", ear.and_then(|p| open(&p, GENERIC_READ.0)).is_some());
    }
    #[test]
    fn answers() {
        // As the user's mouse answered.
        let r = [0x0C, 1, 0x20, 0, 1, 1, 0x10, 0, 0x4D, 0x39, 0x30, 0x39, 0x32, 1, 0, 0x25, 0x12, 0xFF, 0x55, 0, 0xFF, 1];
        assert_eq!(status(&r), Some(Status { battery: 85, charging: false, full: false }));
        assert_eq!(status(&[0xFF; 33]), None);
        assert_eq!(stage_news(&[5, 6, 0, 1, 2, 0]), Some(1));
        assert_eq!(stage_news(&[5, 7, 0, 1, 2, 0]), None);
        assert_eq!(stage_news(&[5, 6, 0, 1, 0]), None);
    }
}
