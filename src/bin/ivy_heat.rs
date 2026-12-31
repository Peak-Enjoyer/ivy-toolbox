#![windows_subsystem = "windows"]
//! The helper that may read the processor's temperature. See `src/heat.rs`.
//!   install  copies itself to Program Files and registers a task without a schedule (needs administrator rights)
//!   remove   undoes exactly that
//!   run      writes the temperature into shared memory once a second while IVY Light wants it
use ivy::heat::*;
use std::os::windows::process::CommandExt;
use std::time::{Duration, Instant};
use windows::core::{w, Result, BSTR};
use windows::Win32::Foundation::*;
use windows::Win32::Security::Authorization::{ConvertStringSecurityDescriptorToSecurityDescriptorW, SDDL_REVISION_1};
use windows::Win32::Security::{PSECURITY_DESCRIPTOR, SECURITY_ATTRIBUTES};
use windows::Win32::System::Com::*;
use windows::Win32::System::Memory::*;
use windows::Win32::System::Threading::{CreateMutexW, OpenEventW, SYNCHRONIZATION_SYNCHRONIZE};
use windows::Win32::System::Variant::VARIANT;
use windows::Win32::System::Wmi::*;

/// Which of the board's sensors sits in the processor. Found by loading it: only this one moved, 44 to 72 degrees.
const SENSOR: u8 = 2;

fn main() {
    let ok = match std::env::args().nth(1).as_deref() {
        Some("install") => install().is_ok(),
        Some("remove") => remove(),
        Some("run") => run().is_ok(),
        _ => false,
    };
    std::process::exit(!ok as i32);
}

fn schtasks(args: &[&str]) -> bool {
    std::process::Command::new("schtasks.exe").args(args).creation_flags(0x0800_0000).status().is_ok_and(|s| s.success())
}

fn install() -> std::io::Result<()> {
    let dir = home();
    std::fs::create_dir_all(&dir)?;
    schtasks(&["/End", "/TN", TASK]);
    std::thread::sleep(Duration::from_millis(300));
    let exe = dir.join(EXE);
    std::fs::copy(std::env::current_exe()?, &exe)?;
    let user = format!("{}\\{}", std::env::var("USERDOMAIN").unwrap_or_default(), std::env::var("USERNAME").unwrap_or_default());
    let safe = |s: &str| s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;");
    // No trigger at all: it only ever starts when IVY Light asks for it.
    let xml = format!(
        r#"<?xml version="1.0" encoding="UTF-16"?>
<Task version="1.2" xmlns="http://schemas.microsoft.com/windows/2004/02/mit/task">
  <RegistrationInfo><Description>Reads the processor temperature for IVY Light, only while its CPU Temperature mode is on.</Description></RegistrationInfo>
  <Principals><Principal id="Author"><UserId>{}</UserId><LogonType>InteractiveToken</LogonType><RunLevel>HighestAvailable</RunLevel></Principal></Principals>
  <Settings><MultipleInstancesPolicy>IgnoreNew</MultipleInstancesPolicy><DisallowStartIfOnBatteries>false</DisallowStartIfOnBatteries><StopIfGoingOnBatteries>false</StopIfGoingOnBatteries><ExecutionTimeLimit>PT0S</ExecutionTimeLimit><AllowStartOnDemand>true</AllowStartOnDemand></Settings>
  <Actions Context="Author"><Exec><Command>"{}"</Command><Arguments>run</Arguments></Exec></Actions>
</Task>"#,
        safe(&user),
        safe(&exe.display().to_string())
    );
    let file = dir.join("task.xml");
    let raw: Vec<u8> = [0xFFu8, 0xFE].into_iter().chain(xml.encode_utf16().flat_map(|c| c.to_le_bytes())).collect();
    std::fs::write(&file, raw)?;
    let ok = schtasks(&["/Create", "/TN", TASK, "/XML", &file.display().to_string(), "/F"]);
    let _ = std::fs::remove_file(&file);
    if !ok {
        let _ = std::fs::remove_file(&exe);
        return Err(std::io::Error::other("the task was refused"));
    }
    Ok(())
}

fn remove() -> bool {
    schtasks(&["/End", "/TN", TASK]);
    let ok = schtasks(&["/Delete", "/TN", TASK, "/F"]);
    std::thread::sleep(Duration::from_millis(400));
    // Only what `install` put there; the folder goes only if nothing else is in it.
    let gone = std::fs::remove_file(home().join(EXE)).is_ok();
    let _ = std::fs::remove_dir(home());
    ok && gone
}

struct Board {
    wmi: IWbemServices,
    path: BSTR,
    ask: IWbemClassObject,
}

impl Board {
    fn open() -> Result<Board> {
        unsafe {
            CoInitializeEx(None, COINIT_MULTITHREADED).ok()?;
            let loc: IWbemLocator = CoCreateInstance(&WbemLocator, None, CLSCTX_INPROC_SERVER)?;
            let none = BSTR::new();
            let wmi = loc.ConnectServer(&BSTR::from("root\\WMI"), &none, &none, &none, 0, &none, None)?;
            CoSetProxyBlanket(&wmi, 10, 0, None, RPC_C_AUTHN_LEVEL_CALL, RPC_C_IMP_LEVEL_IMPERSONATE, None, EOAC_NONE)?;
            let list = wmi.ExecQuery(&BSTR::from("WQL"), &BSTR::from("SELECT * FROM GSA1_ACPIMethod"), WBEM_FLAG_FORWARD_ONLY | WBEM_FLAG_RETURN_IMMEDIATELY, None)?;
            let (mut row, mut n) = ([None], 0u32);
            list.Next(5000, &mut row, &mut n).ok()?;
            let row = row[0].take().ok_or_else(|| windows::core::Error::from_hresult(E_FAIL))?;
            let mut v = VARIANT::default();
            row.Get(w!("__RELPATH"), 0, &mut v, None, None)?;
            let path = BSTR::try_from(&v)?;
            let mut class = None;
            wmi.GetObject(&BSTR::from("GSA1_ACPIMethod"), WBEM_GENERIC_FLAG_TYPE(0), None, Some(&mut class), None)?;
            let mut shape = None;
            class.unwrap().GetMethod(w!("ZFCGetCurrentTemp"), 0, &mut shape, std::ptr::null_mut())?;
            let ask = shape.unwrap().SpawnInstance(0)?;
            ask.Put(w!("id"), 0, &VARIANT::from(SENSOR), 0)?;
            Ok(Board { wmi, path, ask })
        }
    }

    fn degrees(&self) -> Result<f32> {
        unsafe {
            let mut out = None;
            self.wmi.ExecMethod(&self.path, &BSTR::from("ZFCGetCurrentTemp"), WBEM_GENERIC_FLAG_TYPE(0), None, &self.ask, Some(&mut out), None)?;
            let out = out.ok_or_else(|| windows::core::Error::from_hresult(E_FAIL))?;
            let mut v = VARIANT::default();
            out.Get(w!("value"), 0, &mut v, None, None)?;
            Ok(i32::try_from(&v).or_else(|_| u32::try_from(&v).map(|x| x as i32)).or_else(|_| u16::try_from(&v).map(|x| x as i32))? as f32)
        }
    }
}

fn run() -> Result<()> {
    unsafe {
        let _one = CreateMutexW(None, false, w!("Local\\IvyLightHeatRunning"))?;
        if GetLastError() == ERROR_ALREADY_EXISTS {
            return Ok(());
        }
        let board = Board::open()?;
        // Administrators may write, whoever sits at the PC may read.
        let mut sd = PSECURITY_DESCRIPTOR::default();
        ConvertStringSecurityDescriptorToSecurityDescriptorW(w!("D:P(A;;GA;;;SY)(A;;GA;;;BA)(A;;GR;;;IU)"), SDDL_REVISION_1, &mut sd, None)?;
        let sa = SECURITY_ATTRIBUTES { nLength: std::mem::size_of::<SECURITY_ATTRIBUTES>() as u32, lpSecurityDescriptor: sd.0, bInheritHandle: false.into() };
        let map = CreateFileMappingW(INVALID_HANDLE_VALUE, Some(&sa), PAGE_READWRITE, 0, std::mem::size_of::<Reading>() as u32, MAP)?;
        let view = MapViewOfFile(map, FILE_MAP_WRITE, 0, 0, 0);
        if view.Value.is_null() {
            return Err(windows::core::Error::from_thread());
        }
        let cell = view.Value as *mut Reading;
        let (mut count, mut wished, mut bad) = (0u32, Instant::now(), 0);
        // Nobody asked for a while: go away.
        while wished.elapsed() < Duration::from_secs(6) {
            if let Ok(h) = OpenEventW(SYNCHRONIZATION_SYNCHRONIZE, false, WISH) {
                let _ = CloseHandle(h);
                wished = Instant::now();
            }
            match board.degrees() {
                Ok(t) if (1.0..125.0).contains(&t) => {
                    bad = 0;
                    count = count.wrapping_add(1).max(1);
                    (&raw mut (*cell).tenths).write_volatile((t * 10.0) as i32);
                    (&raw mut (*cell).count).write_volatile(count);
                }
                r => {
                    bad += 1;
                    if bad > 10 {
                        r?;
                        break;
                    }
                }
            }
            std::thread::sleep(Duration::from_millis(1000));
        }
        Ok(())
    }
}

