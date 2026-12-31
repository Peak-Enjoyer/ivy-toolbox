//! The processor's temperature.
//!
//! The mainboard (Gigabyte) measures it and hands it out through its BIOS, but only to
//! administrators. So a tiny helper (`src/bin/ivy_heat.rs`) runs with those rights and does
//! nothing except write that one number into shared memory. This file is the other end.
//! The helper runs only while `Wish` exists, and stops by itself soon after.
use std::os::windows::process::CommandExt;
use std::path::PathBuf;
use std::time::{Duration, Instant};
use windows::core::{w, HSTRING, PCWSTR};
use windows::Win32::Foundation::*;
use windows::Win32::System::Memory::*;
use windows::Win32::System::Threading::CreateEventW;
use windows::Win32::UI::Shell::ShellExecuteW;
use windows::Win32::UI::WindowsAndMessaging::SW_HIDE;

pub const TASK: &str = "IVY Light Temperature";
pub const EXE: &str = "IVY Light Temperature.exe";
pub const MAP: PCWSTR = w!("Local\\IvyLightHeat");
pub const WISH: PCWSTR = w!("Local\\IvyLightWantsHeat");

/// What the helper writes: a counter that goes up with every reading, and tenths of a degree.
#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct Reading {
    pub count: u32,
    pub tenths: i32,
}

/// Only administrators can write here, so nobody can swap the helper for something else.
pub fn home() -> PathBuf {
    PathBuf::from(std::env::var_os("ProgramFiles").unwrap_or_else(|| r"C:\Program Files".into())).join("IVY Light")
}

pub fn installed() -> bool {
    home().join(EXE).exists()
}

/// Windows asks the user. False if they said no or the helper is missing.
pub fn ask(what: &str) -> bool {
    let exe = std::env::current_exe().unwrap_or_default().with_file_name(EXE);
    let r = unsafe { ShellExecuteW(None, w!("runas"), &HSTRING::from(exe.as_os_str()), &HSTRING::from(what), None, SW_HIDE) };
    r.0 as isize > 32
}

#[derive(Default)]
pub struct Client {
    wish: Option<isize>,
    seen: u32,
    fresh: Option<Instant>,
    started: Option<Instant>,
    last: f32,
}

impl Client {
    /// Call about once a second. Degrees Celsius while the helper delivers.
    pub fn tend(&mut self, want: bool) -> Option<f32> {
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
            if let Ok(m) = OpenFileMappingW(FILE_MAP_READ.0, false, MAP) {
                let v = MapViewOfFile(m, FILE_MAP_READ, 0, 0, std::mem::size_of::<Reading>());
                if !v.Value.is_null() {
                    let r = (v.Value as *const Reading).read_volatile();
                    if r.count != self.seen {
                        self.seen = r.count;
                        self.last = r.tenths as f32 / 10.0;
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
