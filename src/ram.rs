//! The lights on the RAM sticks.
//!
//! They sit on the mainboard's internal SMBus, which only a kernel driver can reach. So a
//! small helper (`src/bin/ivy_ram.rs`) runs with administrator rights, talks through the
//! signed PawnIO driver and does nothing except set colors on the two sticks. This file is
//! the other end: the colors and the wish go into shared memory, the helper's report comes
//! back the same way. The helper runs only while the wish exists, and stops soon after.
use std::os::windows::process::CommandExt;
use std::path::PathBuf;
use std::time::{Duration, Instant};
use windows::core::{w, HSTRING, PCWSTR};
use windows::Win32::Foundation::*;
use windows::Win32::System::Memory::*;
use windows::Win32::System::Threading::CreateEventW;
use windows::Win32::UI::Shell::ShellExecuteW;
use windows::Win32::UI::WindowsAndMessaging::SW_HIDE;

pub const TASK: &str = "IVY Glow Memory";
pub const EXE: &str = "IVY Glow Memory.exe";
pub const COLORS: PCWSTR = w!("Local\\IvyGlowRam");
pub const REPORT: PCWSTR = w!("Local\\IvyGlowRamReport");
pub const WISH: PCWSTR = w!("Local\\IvyGlowWantsRam");
/// Most LEDs on one stick.
pub const MAX: usize = 16;
pub const STICKS: usize = 2;
pub const MAGIC: u32 = 0x4956_4731;

/// What the program asks for.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct Colors {
    pub magic: u32,
    pub seq: u32,
    /// red, green, blue
    pub leds: [[[u8; 3]; MAX]; STICKS],
}

/// What the helper says back.
#[repr(C)]
#[derive(Clone, Copy, Default, serde::Serialize)]
pub struct Report {
    /// goes up while it runs
    pub beat: u32,
    /// LEDs on each stick, 0 = no stick that may be written to
    pub leds: [u32; STICKS],
    /// 0 fine, 1 no driver, 2 the driver refused, 3 no stick answered as expected
    pub error: u32,
}

/// Only administrators can write here, so nobody can swap the helper for something else.
pub fn installed() -> bool {
    crate::heat::home().join(EXE).exists()
}

/// Where PawnIO puts its library. Loaded by full path, from a folder only administrators write to.
pub fn pawnio_dll() -> PathBuf {
    PathBuf::from(std::env::var_os("ProgramFiles").unwrap_or_else(|| r"C:\Program Files".into())).join("PawnIO").join("PawnIOLib.dll")
}

/// Windows asks the user. False if they said no or the helper is missing.
pub fn ask(what: &str) -> bool {
    let exe = std::env::current_exe().unwrap_or_default().with_file_name(EXE);
    let r = unsafe { ShellExecuteW(None, w!("runas"), &HSTRING::from(exe.as_os_str()), &HSTRING::from(what), None, SW_HIDE) };
    r.0 as isize > 32
}

/// The colors, written by the light engine.
pub struct Link {
    cell: *mut Colors,
    last: [[[u8; 3]; MAX]; STICKS],
    at: Instant,
}

/// The way to the sticks is slow, and the helper keeps a processor busy for as long as it takes.
/// So they get fifteen pictures a second, and differences nobody can see have to wait.
const PACE: Duration = Duration::from_millis(66);
const FAINT: u8 = 5;
const LATER: Duration = Duration::from_millis(400);

fn worth_it(last: &[[[u8; 3]; MAX]; STICKS], now: &[[[u8; 3]; MAX]; STICKS], since: Duration) -> bool {
    if now == last {
        return false;
    }
    // Dark is dark: the last picture of a fade must never get lost.
    if now.iter().flatten().flatten().all(|v| *v == 0) {
        return true;
    }
    let far = last.iter().flatten().flatten().zip(now.iter().flatten().flatten()).map(|(a, b)| a.abs_diff(*b)).max().unwrap_or(0);
    since >= if far > FAINT { PACE } else { LATER }
}

unsafe impl Send for Link {}

impl Link {
    pub fn open() -> Option<Link> {
        unsafe {
            let map = CreateFileMappingW(INVALID_HANDLE_VALUE, None, PAGE_READWRITE, 0, std::mem::size_of::<Colors>() as u32, COLORS).ok()?;
            let view = MapViewOfFile(map, FILE_MAP_WRITE, 0, 0, std::mem::size_of::<Colors>());
            if view.Value.is_null() {
                return None;
            }
            let cell = view.Value as *mut Colors;
            (&raw mut (*cell).magic).write_volatile(MAGIC);
            Some(Link { cell, last: [[[0; 3]; MAX]; STICKS], at: Instant::now() })
        }
    }

    pub fn put(&mut self, sticks: &[Vec<[u8; 3]>; STICKS]) {
        let mut now = [[[0u8; 3]; MAX]; STICKS];
        for (n, s) in now.iter_mut().zip(sticks) {
            for (a, b) in n.iter_mut().zip(s) {
                *a = *b;
            }
        }
        if !worth_it(&self.last, &now, self.at.elapsed()) {
            return;
        }
        (self.last, self.at) = (now, Instant::now());
        unsafe {
            (&raw mut (*self.cell).leds).write_volatile(now);
            let seq = (&raw const (*self.cell).seq).read_volatile();
            (&raw mut (*self.cell).seq).write_volatile(seq.wrapping_add(1));
        }
    }
}

/// Keeps the helper running while wanted and reads what it reports.
#[derive(Default)]
pub struct Client {
    wish: Option<isize>,
    seen: u32,
    fresh: Option<Instant>,
    started: Option<Instant>,
    last: Report,
}

impl Client {
    /// Call about once a second.
    pub fn tend(&mut self, want: bool) -> Option<Report> {
        unsafe {
            if !want || !installed() {
                if let Some(h) = self.wish.take() {
                    let _ = CloseHandle(HANDLE(h as *mut _));
                }
                *self = Client::default();
                return None;
            }
            if self.wish.is_none() {
                self.wish = CreateEventW(None, true, false, WISH).ok().map(|h| h.0 as isize);
            }
            if let Ok(m) = OpenFileMappingW(FILE_MAP_READ.0, false, REPORT) {
                let v = MapViewOfFile(m, FILE_MAP_READ, 0, 0, std::mem::size_of::<Report>());
                if !v.Value.is_null() {
                    let r = (v.Value as *const Report).read_volatile();
                    if r.beat != self.seen {
                        self.seen = r.beat;
                        self.last = r;
                        self.fresh = Some(Instant::now());
                    }
                    let _ = UnmapViewOfFile(v);
                }
                let _ = CloseHandle(m);
            }
            if self.fresh.is_some_and(|t| t.elapsed() < Duration::from_secs(5)) {
                return Some(self.last);
            }
            // Not running yet, or gone: start it, but do not hammer.
            if self.started.is_none_or(|t| t.elapsed() > Duration::from_secs(6)) {
                self.started = Some(Instant::now());
                let _ = std::process::Command::new("schtasks.exe").args(["/Run", "/TN", TASK]).creation_flags(0x0800_0000).status();
            }
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn the_sticks_get_what_can_be_seen() {
        let one = |v: u8| { let mut a = [[[0u8; 3]; MAX]; STICKS]; a[0][0][0] = v; a };
        let ms = Duration::from_millis;
        assert!(!worth_it(&one(9), &one(9), ms(9999)));
        assert!(!worth_it(&one(9), &one(200), ms(30)) && worth_it(&one(9), &one(200), ms(70)));
        // A faint change waits, but comes.
        assert!(!worth_it(&one(100), &one(103), ms(300)) && worth_it(&one(100), &one(103), ms(400)));
        assert!(worth_it(&one(2), &one(0), ms(1)), "the end of a fade");
    }
}
