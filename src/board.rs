//! The language of the CIY X79 keyboard over its cable (USB 258A:0049, a SinoWealth chip).
//!
//! Many keyboards share this USB number and speak differently, so nothing is sent before all
//! channels have exactly the sizes known from this model. Only two reports are ever written,
//! both described in public notes about the X79: `0A` (effect) and `0B` (a color for every
//! key, kept in memory that forgets). `05` belongs to the firmware and is never touched;
//! `09` (key table) and `0C` are described nowhere and only looked at in size.
use crate::mouse::{channels, open, Handle};
use serde::{Deserialize, Serialize};
use std::time::Duration;
use windows::Win32::Devices::HumanInterfaceDevice::*;
use windows::Win32::Foundation::*;

pub const CABLE: &str = "vid_258a&pid_0049";
const LIGHT: (u8, usize) = (0x0A, 42);
const COLORS: (u8, usize) = (0x0B, 379);
/// Sizes of the settings channels of this very model.
const SIZES: [usize; 4] = [42, 379, 505, 1921];

/// Paths of the two channels that may be written, if this is the keyboard we know.
fn known() -> Option<[String; 2]> {
    let all = channels(CABLE);
    let at = |size: usize| {
        let mut fits = all.iter().filter(|(_, c)| c.FeatureReportByteLength as usize == size);
        // Two of the same size: not the keyboard from the notes.
        fits.next().filter(|_| fits.next().is_none()).map(|c| c.0.clone())
    };
    SIZES.iter().all(|s| at(*s).is_some()).then(|| Some([at(LIGHT.1)?, at(COLORS.1)?])).flatten()
}

/// One key: what it is called in `keys.rs`, the lamps under it, its row and place from the left
/// and its width, all in widths of a letter key. Taken from the key table the keyboard has.
pub struct Key {
    pub code: &'static str,
    pub lamps: &'static [u8],
    pub row: u8,
    pub x: f32,
    pub w: f32,
}
macro_rules! board {
    ($($code:literal [$($lamp:literal)*] $row:literal $x:literal $w:literal;)*) => { &[$(Key { code: $code, lamps: &[$($lamp),*], row: $row, x: $x, w: $w }),*] };
}
/// The French X79: 69 keys in five rows, 16 wide. `Fn` is done inside the keyboard and never
/// reaches the PC; which of the three free lamps is under it the key table does not say.
pub const KEYS: &[Key] = board![
    "Escape" [0 1] 0 0.0 1.0; "Digit1" [7] 0 1.0 1.0; "Digit2" [13] 0 2.0 1.0; "Digit3" [19] 0 3.0 1.0; "Digit4" [25] 0 4.0 1.0; "Digit5" [31] 0 5.0 1.0;
    "Digit6" [37] 0 6.0 1.0; "Digit7" [43] 0 7.0 1.0; "Digit8" [49] 0 8.0 1.0; "Digit9" [55] 0 9.0 1.0; "Digit0" [61] 0 10.0 1.0; "Minus" [67] 0 11.0 1.0;
    "Equal" [73] 0 12.0 1.0; "Backspace" [79] 0 13.0 2.0; "Backquote" [85] 0 15.0 1.0;
    "Tab" [2] 1 0.0 1.5; "KeyQ" [8] 1 1.5 1.0; "KeyW" [14] 1 2.5 1.0; "KeyE" [20] 1 3.5 1.0; "KeyR" [26] 1 4.5 1.0; "KeyT" [32] 1 5.5 1.0; "KeyY" [38] 1 6.5 1.0;
    "KeyU" [44] 1 7.5 1.0; "KeyI" [50] 1 8.5 1.0; "KeyO" [56] 1 9.5 1.0; "KeyP" [62] 1 10.5 1.0; "BracketLeft" [68] 1 11.5 1.0; "BracketRight" [74] 1 12.5 1.0;
    "Enter" [81] 1 13.5 1.5; "Delete" [86] 1 15.0 1.0;
    "CapsLock" [3] 2 0.0 1.75; "KeyA" [9] 2 1.75 1.0; "KeyS" [15] 2 2.75 1.0; "KeyD" [21] 2 3.75 1.0; "KeyF" [27] 2 4.75 1.0; "KeyG" [33] 2 5.75 1.0;
    "KeyH" [39] 2 6.75 1.0; "KeyJ" [45] 2 7.75 1.0; "KeyK" [51] 2 8.75 1.0; "KeyL" [57] 2 9.75 1.0; "Semicolon" [63] 2 10.75 1.0; "Quote" [69] 2 11.75 1.0;
    "Backslash" [75] 2 12.75 1.0; "PageUp" [87] 2 15.0 1.0;
    "ShiftLeft" [4] 3 0.0 1.25; "IntlBackslash" [76] 3 1.25 1.0; "KeyZ" [10] 3 2.25 1.0; "KeyX" [16] 3 3.25 1.0; "KeyC" [22] 3 4.25 1.0; "KeyV" [28] 3 5.25 1.0;
    "KeyB" [34] 3 6.25 1.0; "KeyN" [40] 3 7.25 1.0; "KeyM" [46] 3 8.25 1.0; "Comma" [52] 3 9.25 1.0; "Period" [58] 3 10.25 1.0; "Slash" [64] 3 11.25 1.0;
    "ShiftRight" [82] 3 12.25 1.75; "ArrowUp" [88] 3 14.0 1.0; "PageDown" [94] 3 15.0 1.0;
    "ControlLeft" [5] 4 0.0 1.25; "MetaLeft" [11] 4 1.25 1.25; "AltLeft" [17] 4 2.5 1.25; "Space" [35] 4 3.75 6.25; "AltRight" [53] 4 10.0 1.0;
    "Fn" [59 65 71] 4 11.0 1.0; "ControlRight" [77] 4 12.0 1.0; "ArrowLeft" [83] 4 13.0 1.0; "ArrowDown" [89] 4 14.0 1.0; "ArrowRight" [95] 4 15.0 1.0;
];
/// Width of the whole board, in letter keys.
pub const WIDE: f32 = 16.0;

/// What the keyboard plays by itself, as it says when asked.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Report {
    /// 0 off, 1 to 18 its own effects, `OWN` the colors sent to it
    pub mode: u8,
    /// which stored set of key colors belongs to it, from 1
    pub group: u8,
    /// 0 fastest to 4
    pub slow: u8,
    /// 0 to 5
    pub bright: u8,
    /// all colors in turn instead of one
    pub multi: bool,
    pub color: [u8; 3],
}
/// Its own effects as the maker's program calls them, and whether a color can be chosen.
pub const EFFECTS: [(u8, &str, bool); 18] = [
    (15, "Solid", true), (16, "Breathing", true), (18, "Breathing in all colors", false), (3, "Rainbow waves", false), (2, "Rainbow roulette", false), (1, "Neon stream", false),
    (4, "RGB diffusion", false), (11, "Starry night", true), (7, "Stormy weather", true), (14, "Sine wave", true), (5, "Ripple 1", true), (6, "Ripple 2", true), (17, "Ripple 3", true),
    (8, "Achilles arrow 1", true), (9, "Achilles arrow 2", true), (10, "Horse race", true), (12, "Rush hour", true), (13, "Ping pong", true),
];
/// The mode that shows the colors of report `0B`.
pub const OWN: u8 = 19;
impl Report {
    fn of(b: &[u8]) -> Option<Report> {
        if b.len() < 9 {
            return None;
        }
        let l = Report { mode: b[1], group: b[2], slow: b[3], bright: b[4], multi: b[5] == 8, color: [b[6], b[7], b[8]] };
        (b[0] == LIGHT.0 && l.fits()).then_some(l)
    }
    /// Only values the notes give a meaning. Anything else is neither believed nor sent.
    pub fn fits(&self) -> bool {
        self.mode <= OWN && self.group <= 10 && self.slow <= 4 && self.bright <= 5
    }
}

/// The message with a color for each key, in the order of `KEYS`: all reds, all greens, all
/// blues, 126 places each. A lamp's color sits one place after its number in the key table.
pub fn color_message(colors: &[[u8; 3]]) -> Vec<u8> {
    let mut b = vec![0u8; COLORS.1];
    b[0] = COLORS.0;
    for (k, c) in KEYS.iter().zip(colors) {
        for lamp in k.lamps {
            for (plane, v) in c.iter().enumerate() {
                b[1 + plane * 126 + *lamp as usize + 1] = *v;
            }
        }
    }
    b
}

pub struct Board {
    light: Handle,
    colors: Handle,
}
impl Board {
    pub fn connect() -> Option<Board> {
        let [light, colors] = known()?;
        let access = (GENERIC_READ | GENERIC_WRITE).0;
        let b = Board { light: open(&light, access)?, colors: open(&colors, access)? };
        // It has to answer the way the notes say.
        b.light().map(|_| b)
    }
    pub fn light(&self) -> Option<Report> {
        Report::of(&read(&self.light, LIGHT)?)
    }
    /// The rest of the report goes back exactly as it came.
    pub fn set_light(&self, l: Report) -> bool {
        let Some(mut b) = read(&self.light, LIGHT).filter(|b| l.fits() && Report::of(b).is_some()) else { return false };
        if Report::of(&b) == Some(l) {
            return true;
        }
        (b[1], b[2], b[3], b[4]) = (l.mode, l.group, l.slow, l.bright);
        // As the maker's program does it: 8 for all colors, else the color itself.
        b[5] = if l.multi { 8 } else { 0 };
        b[6..9].copy_from_slice(&l.color);
        let ok = write(&self.light, &b);
        // It gives the keyboard this long, too.
        std::thread::sleep(Duration::from_millis(100));
        ok
    }
    /// Colors in the order of `KEYS`. They go into memory that forgets, so often is fine.
    pub fn paint(&self, colors: &[[u8; 3]]) -> bool {
        write(&self.colors, &color_message(colors))
    }
}

fn write(h: &Handle, b: &[u8]) -> bool {
    unsafe { HidD_SetFeature(h.0, b.as_ptr() as *const _, b.len() as u32) }
}

fn read(h: &Handle, (id, size): (u8, usize)) -> Option<Vec<u8>> {
    let mut b = vec![0u8; size];
    b[0] = id;
    unsafe { HidD_GetFeature(h.0, b.as_mut_ptr() as *mut _, size as u32) }.then_some(b)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn the_layout_is_whole() {
        assert_eq!(KEYS.len(), 69);
        for r in 0..5u8 {
            let mut row: Vec<&Key> = KEYS.iter().filter(|k| k.row == r).collect();
            row.sort_by(|a, b| a.x.total_cmp(&b.x));
            for p in row.windows(2) {
                let gap = p[1].x - p[0].x - p[0].w;
                // Only the lower half of Enter leaves a hole in its row.
                assert!(gap == 0.0 || r == 2 && gap == 1.25, "{} {}", p[0].code, p[1].code);
            }
            assert_eq!(row.last().map(|k| k.x + k.w), Some(WIDE));
        }
        let mut lamps: Vec<u8> = KEYS.iter().flat_map(|k| k.lamps).copied().collect();
        lamps.sort();
        assert!(lamps.windows(2).all(|p| p[0] != p[1]) && *lamps.last().unwrap() < 125);
        for k in KEYS.iter().filter(|k| k.code != "Fn") {
            assert!(crate::keys::find(k.code).is_some(), "{}", k.code);
        }
    }
    #[test]
    fn colors_sit_in_three_planes() {
        let mut c = vec![[0u8; 3]; KEYS.len()];
        c[KEYS.iter().position(|k| k.code == "KeyW").unwrap()] = [1, 2, 3];
        let b = color_message(&c);
        assert_eq!((b.len(), b[0], b[1 + 15], b[1 + 126 + 15], b[1 + 252 + 15]), (379, 0x0B, 1, 2, 3));
        assert_eq!(b.iter().filter(|v| **v != 0).count(), 4);
        assert!(Report::of(&[0x0A, 11, 1, 3, 5, 8, 1, 2, 3, 0]).is_some_and(|l| l.bright == 5 && l.multi && l.color == [1, 2, 3]));
        assert!(Report::of(&[0x0A, 40, 1, 3, 5, 0, 0, 0, 0, 0]).is_none() && Report::of(&[0x0B, 1, 1, 3, 5, 0, 0, 0, 0, 0]).is_none() && Report::of(&[0x0A, 1]).is_none());
    }
    /// Changes the light of the real keyboard and puts it back:
    /// purple, green, only I V Y in red, a moving rainbow; round and round until the file named
    /// in IVY_STOP is there, or for four minutes.
    #[test]
    #[ignore]
    fn board_shows() {
        let b = Board::connect().expect("no keyboard");
        let was = b.light().unwrap();
        println!("before: {was:?}");
        let all = |c: [u8; 3]| vec![c; KEYS.len()];
        let ivy: Vec<[u8; 3]> = KEYS.iter().map(|k| if ["KeyI", "KeyV", "KeyY"].contains(&k.code) { [255, 0, 0] } else { [0; 3] }).collect();
        let (start, stop) = (std::time::Instant::now(), std::env::var("IVY_STOP").unwrap());
        let on = || start.elapsed().as_secs() < 240 && !std::path::Path::new(&stop).exists();
        let hold = |s: f32| (0..(s * 10.0) as u32).for_each(|_| if on() { std::thread::sleep(Duration::from_millis(100)) });
        assert!(b.paint(&all([140, 0, 255])));
        std::thread::sleep(Duration::from_millis(50));
        println!("own colors on: {}, it says {:?}", b.set_light(Report { mode: OWN, bright: 5, ..was }), b.light());
        let (mut frames, mut slowest) = (0, Duration::ZERO);
        while on() {
            b.paint(&all([140, 0, 255]));
            hold(4.0);
            b.paint(&all([0, 255, 0]));
            hold(4.0);
            b.paint(&ivy);
            hold(5.0);
            let t0 = std::time::Instant::now();
            while on() && t0.elapsed().as_secs_f32() < 6.0 {
                let t = t0.elapsed().as_secs_f32();
                let now = std::time::Instant::now();
                b.paint(&KEYS.iter().map(|k| crate::color::hsv(((k.x + k.w / 2.0) / WIDE - t * 0.3).rem_euclid(1.0), 1.0, 1.0).bytes()).collect::<Vec<_>>());
                (frames, slowest) = (frames + 1, slowest.max(now.elapsed()));
                std::thread::sleep(Duration::from_millis(50));
            }
        }
        println!("{frames} pictures, slowest took {slowest:?}");
        println!("put back: {}, it says {:?}", b.set_light(was), b.light());
    }
    /// How long a picture takes on its way, and whether the keyboard still answers right after:
    /// the same rainbow with different pauses. Puts the light back.
    #[test]
    #[ignore]
    fn board_speed() {
        let b = Board::connect().expect("no keyboard");
        let was = b.light().unwrap();
        b.paint(&vec![[0; 3]; KEYS.len()]);
        std::thread::sleep(Duration::from_millis(50));
        b.set_light(Report { mode: OWN, bright: 5, ..was });
        let start = std::time::Instant::now();
        for pause in [50u64, 30, 15, 5, 0] {
            let (t0, mut took) = (std::time::Instant::now(), vec![]);
            while t0.elapsed().as_secs() < 5 {
                let now = std::time::Instant::now();
                let t = start.elapsed().as_secs_f32();
                let ok = b.paint(&KEYS.iter().map(|k| crate::color::hsv(((k.x + k.w / 2.0) / WIDE - t * 0.3).rem_euclid(1.0), 1.0, 1.0).bytes()).collect::<Vec<_>>());
                assert!(ok);
                took.push(now.elapsed().as_secs_f32() * 1000.0);
                std::thread::sleep((now + Duration::from_millis(pause)).saturating_duration_since(std::time::Instant::now()));
            }
            took.sort_by(f32::total_cmp);
            println!("every {pause} ms: {:.0} pictures a second; one takes {:.1} ms, the slowest {:.1}", took.len() as f32 / 5.0, took[took.len() / 2], took[took.len() - 1]);
        }
        println!("put back: {}, it says {:?}", b.set_light(was), b.light());
    }
    /// What the keyboard answers after a few of its own effects were set. Puts the light back.
    #[test]
    #[ignore]
    fn board_answers() {
        let b = Board::connect().expect("no keyboard on the cable");
        let was = b.light().unwrap();
        println!("before: {was:?}");
        for r in [Report { mode: 15, group: 1, slow: 1, bright: 5, multi: false, color: [140, 0, 255] }, Report { mode: 16, group: 1, slow: 2, bright: 5, multi: false, color: [0, 120, 255] }] {
            let ok = b.set_light(r);
            let t = std::time::Instant::now();
            print!("set {r:?} ({ok}):");
            for ms in [60u64, 400, 1200, 3000] {
                std::thread::sleep(Duration::from_millis(ms).saturating_sub(t.elapsed()));
                let raw = read(&b.light, LIGHT).unwrap_or_default();
                print!("  {ms} ms {:?}", &raw[1..raw.len().min(9)]);
            }
            println!();
        }
        println!("put back: {} {:?}", b.set_light(was), b.light());
    }
    /// Only reads: `cargo test --lib -- --ignored --nocapture board_reads`
    #[test]
    #[ignore]
    fn board_reads() {
        for (_, c) in channels(CABLE) {
            println!("channel {:04X}:{:04X} in {} out {} feature {}", c.UsagePage, c.Usage, c.InputReportByteLength, c.OutputReportByteLength, c.FeatureReportByteLength);
        }
        let p = known().expect("not the keyboard we know");
        for _ in 0..2 {
            let h = open(&p[0], (GENERIC_READ | GENERIC_WRITE).0).expect("cannot open");
            println!("light: {:02X?}", read(&h, LIGHT).map(|b| b[..12].to_vec()));
        }
    }
}
