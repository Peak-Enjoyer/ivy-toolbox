//! Talks to the Robobloq / SyncLight USB controller (HID 1A86:FE07, interface 0).
//!
//! Commands are plain packets cut into 64-byte HID reports:
//!   "RB" len id cmd payload.. checksum          (short commands)
//!   "SC" lenHi lenLo id 0x80 segments.. checksum (live frames)
//! A segment is: first lamp (1-based), R, G, B, last lamp.
//! The checksum is the byte sum of everything before it, modulo 256.

use std::sync::mpsc::{channel, Receiver};
use std::sync::Arc;
use std::time::{Duration, Instant};

use windows::core::{PCWSTR, HSTRING};
use windows::Win32::Devices::DeviceAndDriverInstallation::*;
use windows::Win32::Devices::HumanInterfaceDevice::HidD_GetHidGuid;
use windows::Win32::Foundation::*;
use windows::Win32::Storage::FileSystem::*;
use windows::Win32::System::IO::CancelIoEx;

pub const VID_PID: &str = "vid_1a86&pid_fe07";

#[derive(Clone, Debug, Default)]
pub struct DeviceInfo {
    pub id: String,
    pub firmware: String,
    pub lamps: u8,
    pub inches: u8,
}

pub fn checksum(p: &[u8]) -> u8 {
    p.iter().fold(0u8, |a, b| a.wrapping_add(*b))
}

/// Short "RB" command.
pub fn command(id: u8, cmd: u8, payload: &[u8]) -> Vec<u8> {
    let mut p = vec![b'R', b'B', (6 + payload.len()) as u8, id, cmd];
    p.extend_from_slice(payload);
    p.push(checksum(&p));
    p
}

/// Live frame from (first, r, g, b, last) segments.
pub fn frame(id: u8, segs: &[[u8; 5]]) -> Vec<u8> {
    let len = 7 + segs.len() * 5;
    let mut p = Vec::with_capacity(len);
    p.extend_from_slice(&[b'S', b'C', (len >> 8) as u8, len as u8, id, 0x80]);
    for s in segs {
        p.extend_from_slice(s);
    }
    p.push(checksum(&p));
    p
}

pub fn find_path() -> Option<String> {
    unsafe {
        let guid = HidD_GetHidGuid();
        let set = SetupDiGetClassDevsW(Some(&guid), PCWSTR::null(), None, DIGCF_PRESENT | DIGCF_DEVICEINTERFACE).ok()?;
        let mut found = None;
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
                if l.contains(VID_PID) && l.contains("mi_00") {
                    found = Some(p);
                    break;
                }
            }
        }
        let _ = SetupDiDestroyDeviceInfoList(set);
        found
    }
}

struct Handle(HANDLE);
unsafe impl Send for Handle {}
unsafe impl Sync for Handle {}
impl Drop for Handle {
    fn drop(&mut self) {
        unsafe {
            let _ = CloseHandle(self.0);
        }
    }
}

fn open(path: &str) -> windows::core::Result<Handle> {
    unsafe {
        CreateFileW(
            &HSTRING::from(path),
            (GENERIC_READ | GENERIC_WRITE).0,
            FILE_SHARE_READ | FILE_SHARE_WRITE,
            None,
            OPEN_EXISTING,
            FILE_FLAGS_AND_ATTRIBUTES(0),
            None,
        )
        .map(Handle)
    }
}

pub struct Device {
    write: Handle,
    read: Arc<Handle>,
    pub rx: Receiver<Vec<u8>>,
    id: u8,
    pub info: DeviceInfo,
}

impl Drop for Device {
    fn drop(&mut self) {
        unsafe {
            let _ = CancelIoEx(self.read.0, None);
        }
    }
}

impl Device {
    pub fn connect() -> Option<Device> {
        let path = find_path()?;
        let write = open(&path).ok()?;
        // A second handle for reading, so a waiting read never holds up a write.
        let read = Arc::new(open(&path).ok()?);
        let (tx, rx) = channel();
        let r = read.clone();
        std::thread::spawn(move || {
            let mut buf = [0u8; 65];
            loop {
                let mut n = 0u32;
                let ok = unsafe { ReadFile(r.0, Some(&mut buf), Some(&mut n), None) };
                if ok.is_err() || n == 0 {
                    break;
                }
                if tx.send(buf[1..n as usize].to_vec()).is_err() {
                    break;
                }
            }
        });
        let mut d = Device { write, read, rx, id: 0, info: DeviceInfo::default() };
        d.info = d.read_info().or_else(|| d.read_info()).unwrap_or_default();
        Some(d)
    }

    pub fn next_id(&mut self) -> u8 {
        self.id = if self.id >= 254 { 1 } else { self.id + 1 };
        self.id
    }

    pub fn write_raw(&self, packet: &[u8]) -> bool {
        for part in packet.chunks(64) {
            let mut rep = [0u8; 65];
            rep[1..1 + part.len()].copy_from_slice(part);
            let mut n = 0u32;
            if unsafe { WriteFile(self.write.0, Some(&rep), Some(&mut n), None) }.is_err() {
                return false;
            }
        }
        true
    }

    pub fn send(&mut self, cmd: u8, payload: &[u8]) -> bool {
        let id = self.next_id();
        self.write_raw(&command(id, cmd, payload))
    }

    pub fn send_frame(&mut self, segs: &[[u8; 5]]) -> bool {
        let id = self.next_id();
        self.write_raw(&frame(id, segs))
    }

    /// Sends a command and waits for the reply that carries the same id.
    pub fn ask(&mut self, cmd: u8, payload: &[u8], wait_ms: u64) -> Option<Vec<u8>> {
        let id = self.next_id();
        while self.rx.try_recv().is_ok() {}
        if !self.write_raw(&command(id, cmd, payload)) {
            return None;
        }
        let end = Instant::now() + Duration::from_millis(wait_ms);
        while let Some(left) = end.checked_duration_since(Instant::now()) {
            let r = self.rx.recv_timeout(left).ok()?;
            if r.len() > 5 && &r[..2] == b"RB" && r[3] == id && r[4] == cmd {
                return Some(r);
            }
        }
        None
    }

    pub fn read_info(&mut self) -> Option<DeviceInfo> {
        let r = self.ask(0x82, &[], 400)?;
        if r.len() < 24 {
            return None;
        }
        Some(DeviceInfo {
            id: format!("{:02x}{:02x}{:02x}", r[5], r[6], r[7]),
            inches: r[8],
            lamps: r[11],
            firmware: format!("{}.{}.{}", r[21], r[22], r[23]),
        })
    }
}
