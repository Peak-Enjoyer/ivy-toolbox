#![windows_subsystem = "windows"]
//! The helper that may set the colors of the RAM sticks. See `src/ram.rs`.
//!   install  copies itself to Program Files, registers a task without a schedule and
//!            writes down what it finds on the sticks (needs administrator rights)
//!   remove   undoes exactly that
//!   run      shows the colors from shared memory while IVY Glow wants it
//!
//! What it can reach is fixed here and nowhere else: two SMBus addresses, the sticks'
//! own name has to match before anything is changed, and only the "show this color now"
//! registers are ever written. The register that saves to the stick is not one of them.
use ivy::ram::*;
use std::os::windows::process::CommandExt;
use std::time::{Duration, Instant};
use windows::core::{s, w, HSTRING, PCSTR};
use windows::Win32::Foundation::*;
use windows::Win32::Security::Authorization::{ConvertStringSecurityDescriptorToSecurityDescriptorW, SDDL_REVISION_1};
use windows::Win32::Security::{PSECURITY_DESCRIPTOR, SECURITY_ATTRIBUTES};
use windows::Win32::System::LibraryLoader::*;
use windows::Win32::System::Memory::*;
use windows::Win32::System::Threading::*;

/// Where this PC's two sticks answer (SignalRGB found them there).
const ADDRESSES: [u8; STICKS] = [0x71, 0x73];
/// The only kind of stick this knows how to drive.
const NAME: &str = "AUDA0-E6K5-0101";
const NAME_AT: u16 = 0x1000;
const CONFIG_AT: u16 = 0x1C00;
const DIRECT: u16 = 0x8020;
const SHOW: u16 = 0x802F;
const COLORS_AT: u16 = 0x8100;

/// PawnIO's signed module for AMD's SMBus, from namazso/PawnIO.Modules 0.2.12 (LGPL 2.1).
const MODULE: &[u8] = include_bytes!("../../assets/SmbusPIIX4.bin");

fn allowed_write(register: u16) -> bool {
    register == DIRECT || register == SHOW || (COLORS_AT..COLORS_AT + 3 * MAX as u16).contains(&register)
}

fn main() {
    let ok = match std::env::args().nth(1).as_deref() {
        Some("install") => install().is_ok(),
        Some("remove") => remove(),
        Some("run") => run().is_some(),
        _ => false,
    };
    std::process::exit(!ok as i32);
}

// ------------------------------------------------------------------ PawnIO

type Open = unsafe extern "system" fn(*mut HANDLE) -> i32;
type Load = unsafe extern "system" fn(HANDLE, *const u8, usize) -> i32;
type Execute = unsafe extern "system" fn(HANDLE, PCSTR, *const u64, usize, *mut u64, usize, *mut usize) -> i32;
type Close = unsafe extern "system" fn(HANDLE) -> i32;

struct Pawn {
    h: HANDLE,
    execute: Execute,
    close: Close,
}

impl Drop for Pawn {
    fn drop(&mut self) {
        unsafe {
            (self.close)(self.h);
        }
    }
}

impl Pawn {
    fn open() -> std::result::Result<Pawn, u32> {
        unsafe {
            let path = HSTRING::from(pawnio_dll().as_os_str());
            let lib = LoadLibraryExW(&path, None, LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR | LOAD_LIBRARY_SEARCH_SYSTEM32).map_err(|_| 1u32)?;
            let get = |name| GetProcAddress(lib, name).ok_or(1u32);
            let open: Open = std::mem::transmute(get(s!("pawnio_open"))?);
            let load: Load = std::mem::transmute(get(s!("pawnio_load"))?);
            let execute: Execute = std::mem::transmute(get(s!("pawnio_execute"))?);
            let close: Close = std::mem::transmute(get(s!("pawnio_close"))?);
            let mut h = HANDLE::default();
            if open(&mut h) < 0 {
                return Err(2);
            }
            let p = Pawn { h, execute, close };
            if load(h, MODULE.as_ptr(), MODULE.len()) < 0 {
                return Err(2);
            }
            Ok(p)
        }
    }

    fn call(&self, name: PCSTR, input: &[u64], out: &mut [u64]) -> Option<()> {
        let mut n = 0usize;
        let r = unsafe { (self.execute)(self.h, name, input.as_ptr(), input.len(), out.as_mut_ptr(), out.len(), &mut n) };
        (r >= 0).then_some(())
    }
}

// ------------------------------------------------------------------ the sticks

/// One SMBus transfer, only ever to one of the two sticks.
/// Protocols: 2 = byte, 3 = word, 5 = block.
fn xfer(p: &Pawn, address: u8, read: bool, command: u8, protocol: u64, data: &[u8]) -> Option<u8> {
    if !ADDRESSES.contains(&address) {
        return None;
    }
    let mut input = [0u64; 9];
    input[..4].copy_from_slice(&[address as u64, read as u64, command as u64, protocol]);
    let used = match protocol {
        3 => {
            input[4] = u16::from_le_bytes([data[0], data[1]]) as u64;
            5
        }
        5 => {
            // Length first, then the bytes, packed eight to a cell.
            let n = data.len().min(32);
            let mut bytes = [0u8; 40];
            bytes[0] = n as u8;
            bytes[1..1 + n].copy_from_slice(&data[..n]);
            for (cell, part) in input[4..].iter_mut().zip(bytes.chunks(8)) {
                *cell = u64::from_le_bytes(part.try_into().unwrap());
            }
            9
        }
        _ if read => 4,
        _ => {
            input[4] = data[0] as u64;
            5
        }
    };
    let mut out = [0u64; 5];
    p.call(s!("ioctl_smbus_xfer"), &input[..used], &mut out[..if read { 1 } else { 0 }])?;
    Some(out[0] as u8)
}

/// Tells the stick which of its registers comes next (high byte goes over the wire first).
fn point(p: &Pawn, a: u8, register: u16) -> Option<()> {
    xfer(p, a, false, 0x00, 3, &register.to_be_bytes()).map(|_| ())
}

fn read(p: &Pawn, a: u8, register: u16) -> Option<u8> {
    point(p, a, register)?;
    xfer(p, a, true, 0x81, 2, &[])
}

fn write(p: &Pawn, a: u8, register: u16, value: u8) -> Option<()> {
    if !allowed_write(register) {
        return None;
    }
    point(p, a, register)?;
    xfer(p, a, false, 0x01, 2, &[value]).map(|_| ())
}

fn name(p: &Pawn, a: u8) -> Option<String> {
    let mut s = String::new();
    for i in 0..16 {
        match read(p, a, NAME_AT + i)? {
            0 => break,
            c => s.push(c as char),
        }
    }
    Some(s)
}

/// How many LEDs a stick has, if it is one this program may write to.
fn identify(p: &Pawn, a: u8) -> Option<usize> {
    if name(p, a)? != NAME {
        return None;
    }
    let n = read(p, a, CONFIG_AT + 2)?.max(read(p, a, CONFIG_AT + 3)?) as usize;
    (1..=MAX).contains(&n).then_some(n)
}

/// `colors` are red, green, blue; the stick wants red, blue, green.
fn show(p: &Pawn, a: u8, colors: &[[u8; 3]]) -> Option<()> {
    let bytes: Vec<u8> = colors.iter().flat_map(|c| [c[0], c[2], c[1]]).collect();
    for (k, part) in bytes.chunks(15).enumerate() {
        let at = COLORS_AT + (k * 15) as u16;
        if !allowed_write(at) || !allowed_write(at + part.len() as u16 - 1) {
            return None;
        }
        point(p, a, at)?;
        xfer(p, a, false, 0x03, 5, part)?;
    }
    write(p, a, SHOW, 1)
}

/// Other programs that read sensors share this bus; everybody takes turns.
struct Turn(HANDLE);
impl Turn {
    fn take(mutex: HANDLE) -> Option<Turn> {
        let r = unsafe { WaitForSingleObject(mutex, 200) };
        (r == WAIT_OBJECT_0 || r == WAIT_ABANDONED).then_some(Turn(mutex))
    }
}
impl Drop for Turn {
    fn drop(&mut self) {
        unsafe {
            let _ = ReleaseMutex(self.0);
        }
    }
}

fn bus_mutex() -> Option<HANDLE> {
    unsafe { CreateMutexW(None, false, w!("Global\\Access_SMBUS.HTP.Method")).ok() }
}

/// Runs `f` with the bus to ourselves and set to the port the sticks are on.
fn on_bus<R>(p: &Pawn, mutex: HANDLE, f: impl FnOnce() -> R) -> Option<R> {
    let _turn = Turn::take(mutex)?;
    let mut was = [0u64; 1];
    p.call(s!("ioctl_piix4_port_sel"), &[0], &mut was)?;
    let r = f();
    if was[0] != 0 {
        let mut now = [0u64; 1];
        let _ = p.call(s!("ioctl_piix4_port_sel"), &[was[0]], &mut now);
    }
    Some(r)
}

// ------------------------------------------------------------------ running

fn run() -> Option<()> {
    unsafe {
        let _one = CreateMutexW(None, false, w!("Local\\IvyGlowRamRunning")).ok()?;
        if GetLastError() == ERROR_ALREADY_EXISTS {
            return Some(());
        }
        // Administrators may write, whoever sits at the PC may read.
        let mut sd = PSECURITY_DESCRIPTOR::default();
        ConvertStringSecurityDescriptorToSecurityDescriptorW(w!("D:P(A;;GA;;;SY)(A;;GA;;;BA)(A;;GR;;;IU)"), SDDL_REVISION_1, &mut sd, None).ok()?;
        let sa = SECURITY_ATTRIBUTES { nLength: std::mem::size_of::<SECURITY_ATTRIBUTES>() as u32, lpSecurityDescriptor: sd.0, bInheritHandle: false.into() };
        let map = CreateFileMappingW(INVALID_HANDLE_VALUE, Some(&sa), PAGE_READWRITE, 0, std::mem::size_of::<Report>() as u32, REPORT).ok()?;
        let view = MapViewOfFile(map, FILE_MAP_WRITE, 0, 0, 0);
        if view.Value.is_null() {
            return None;
        }
        let cell = view.Value as *mut Report;
        let mutex = bus_mutex()?;

        let mut report = Report::default();
        let mut pawn: Option<Pawn> = None;
        let mut colors: *const Colors = std::ptr::null();
        let (mut wished, mut told, mut looked) = (Instant::now(), Instant::now() - Duration::from_secs(9), Instant::now() - Duration::from_secs(9));
        let mut shown: [Option<[[u8; 3]; MAX]>; STICKS] = [None; STICKS];
        let mut bad = 0;
        // Nobody asked for a while: go away.
        while wished.elapsed() < Duration::from_secs(6) {
            if let Ok(h) = OpenEventW(SYNCHRONIZATION_SYNCHRONIZE, false, WISH) {
                let _ = CloseHandle(h);
                wished = Instant::now();
            }
            if pawn.is_none() {
                match Pawn::open() {
                    Ok(p) => pawn = Some(p),
                    Err(e) => report.error = e,
                }
            }
            // Which sticks are there, now and then again: after sleep they start afresh.
            if let Some(p) = &pawn {
                if looked.elapsed() > Duration::from_secs(8) {
                    looked = Instant::now();
                    on_bus(p, mutex, || {
                        for (k, a) in ADDRESSES.iter().enumerate() {
                            let found = identify(p, *a).filter(|_| write(p, *a, DIRECT, 1).is_some()).unwrap_or(0);
                            report.leds[k] = found as u32;
                        }
                    });
                    report.error = if report.leds == [0; STICKS] { 3 } else { 0 };
                    shown = [None; STICKS];
                }
            }
            if colors.is_null() {
                if let Ok(m) = OpenFileMappingW(FILE_MAP_READ.0, false, COLORS) {
                    let v = MapViewOfFile(m, FILE_MAP_READ, 0, 0, std::mem::size_of::<Colors>());
                    colors = v.Value as *const Colors;
                }
            }
            if let (Some(p), false) = (&pawn, colors.is_null()) {
                let want = colors.read_volatile();
                if want.magic == MAGIC {
                    let todo: Vec<usize> = (0..STICKS).filter(|&k| report.leds[k] > 0 && shown[k] != Some(want.leds[k])).collect();
                    if !todo.is_empty() {
                        on_bus(p, mutex, || {
                            for k in todo {
                                let n = (report.leds[k] as usize).min(MAX);
                                if show(p, ADDRESSES[k], &want.leds[k][..n]).is_some() {
                                    shown[k] = Some(want.leds[k]);
                                    bad = 0;
                                } else {
                                    bad += 1;
                                }
                            }
                        });
                    }
                }
            }
            // A stick that stopped answering is looked for again instead of being hammered.
            if bad > 8 {
                bad = 0;
                report.leds = [0; STICKS];
                report.error = 3;
                looked = Instant::now();
            }
            if told.elapsed() > Duration::from_millis(900) {
                told = Instant::now();
                report.beat = report.beat.wrapping_add(1).max(1);
                cell.write_volatile(report);
            }
            std::thread::sleep(Duration::from_millis(40));
        }
        Some(())
    }
}

// ------------------------------------------------------------------ setting up

fn schtasks(args: &[&str]) -> bool {
    std::process::Command::new("schtasks.exe").args(args).creation_flags(0x0800_0000).status().is_ok_and(|s| s.success())
}

fn install() -> std::io::Result<()> {
    let dir = ivy::heat::home();
    std::fs::create_dir_all(&dir)?;
    schtasks(&["/End", "/TN", TASK]);
    std::thread::sleep(Duration::from_millis(300));
    let exe = dir.join(EXE);
    std::fs::copy(std::env::current_exe()?, &exe)?;
    let user = format!("{}\\{}", std::env::var("USERDOMAIN").unwrap_or_default(), std::env::var("USERNAME").unwrap_or_default());
    let safe = |s: &str| s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;");
    // No trigger at all: it only ever starts when IVY Glow asks for it.
    let xml = format!(
        r#"<?xml version="1.0" encoding="UTF-16"?>
<Task version="1.2" xmlns="http://schemas.microsoft.com/windows/2004/02/mit/task">
  <RegistrationInfo><Description>Sets the colors of the RAM lights for IVY Glow, only while IVY Glow is on.</Description></RegistrationInfo>
  <Principals><Principal id="Author"><UserId>{}</UserId><LogonType>InteractiveToken</LogonType><RunLevel>HighestAvailable</RunLevel></Principal></Principals>
  <Settings><MultipleInstancesPolicy>IgnoreNew</MultipleInstancesPolicy><DisallowStartIfOnBatteries>false</DisallowStartIfOnBatteries><StopIfGoingOnBatteries>false</StopIfGoingOnBatteries><ExecutionTimeLimit>PT0S</ExecutionTimeLimit><AllowStartOnDemand>true</AllowStartOnDemand></Settings>
  <Actions Context="Author"><Exec><Command>"{}"</Command><Arguments>run</Arguments></Exec></Actions>
</Task>"#,
        safe(&user),
        safe(&exe.display().to_string())
    );
    let file = dir.join("ram-task.xml");
    let raw: Vec<u8> = [0xFFu8, 0xFE].into_iter().chain(xml.encode_utf16().flat_map(|c| c.to_le_bytes())).collect();
    std::fs::write(&file, raw)?;
    let ok = schtasks(&["/Create", "/TN", TASK, "/XML", &file.display().to_string(), "/F"]);
    let _ = std::fs::remove_file(&file);
    if !ok {
        let _ = std::fs::remove_file(&exe);
        return Err(std::io::Error::other("the task was refused"));
    }
    std::fs::write(dir.join("ram-check.txt"), check())
}

/// What answers at the two addresses. Only reads (it sets which register to read).
fn check() -> String {
    let mut out = String::new();
    let p = match Pawn::open() {
        Ok(p) => p,
        Err(1) => return "PawnIO is not installed\n".into(),
        Err(_) => return "PawnIO refused\n".into(),
    };
    let Some(mutex) = bus_mutex() else { return "no bus lock\n".into() };
    let done = on_bus(&p, mutex, || {
        for a in ADDRESSES {
            out += &format!("0x{a:02X}: name {:?}, LEDs it may drive {:?}\n", name(&p, a), identify(&p, a));
        }
    });
    if done.is_none() {
        out += "the bus was busy\n";
    }
    out
}

fn remove() -> bool {
    schtasks(&["/End", "/TN", TASK]);
    let ok = schtasks(&["/Delete", "/TN", TASK, "/F"]);
    std::thread::sleep(Duration::from_millis(400));
    // Only what `install` put there; the folder goes only if nothing else is in it.
    let gone = std::fs::remove_file(ivy::heat::home().join(EXE)).is_ok();
    let _ = std::fs::remove_file(ivy::heat::home().join("ram-check.txt"));
    let _ = std::fs::remove_dir(ivy::heat::home());
    ok && gone
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn nothing_that_saves_is_writable() {
        // 0x80A0 is "apply / save" on these sticks; 0x80F8 and 0x80F9 move a stick to another address.
        for bad in [0x80A0, 0x80F8, 0x80F9, 0x8000, 0x8021, 0x1000, 0x1C00, 0x0000] {
            assert!(!allowed_write(bad), "{bad:#06x}");
        }
        assert!(allowed_write(DIRECT) && allowed_write(SHOW) && allowed_write(COLORS_AT));
        assert!(ADDRESSES.iter().all(|a| !(0x50..=0x57).contains(a)), "never the memory's own settings chip");
    }
}
