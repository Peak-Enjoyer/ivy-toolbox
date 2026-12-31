//! Gigabyte RGB Fusion 2: the lighting controller on the mainboard (ITE IT5701/5702, USB 048D:5702).
//!
//! It is a plain HID device, so no administrator rights and no driver are needed.
//! Only commands that change what the lights show *right now* are ever sent. The
//! controller can also save to its flash memory; those commands are not on the
//! list below, and `send` refuses everything that is not on it.
use std::time::Duration;
use windows::core::PCWSTR;
use windows::Win32::Devices::DeviceAndDriverInstallation::*;
use windows::Win32::Devices::HumanInterfaceDevice::*;
use windows::Win32::Foundation::*;
use windows::Win32::Storage::FileSystem::*;

const VID: u16 = 0x048D;
const PID: u16 = 0x5702;
const USAGE_PAGE: u16 = 0xFF89;
const USAGE: u16 = 0x00CC;
const LEN: usize = 64;
const ID: u8 = 0xCC;

/// Onboard lights and 12 V headers: one color each.
pub const ZONES: usize = 8;
/// The two addressable headers that can be given a color per LED.
pub const HEADERS: usize = 2;
/// LEDs driven on each addressable header, as SignalRGB was set up.
pub const HEADER_LEDS: usize = 60;
/// LEDs in one report.
pub const CHUNK: usize = 19;

/// The only commands this program ever sends.
/// 0x20..0x27 color of an onboard zone, 0x28 show the zone colors, 0x32 the built-in
/// effect of the headers, 0x34 LED counts, 0x58/0x59 colors for a header, 0x60 who are you.
/// Never on this list: 0x5E (save to flash) and 0x33 (calibration, also flash).
pub fn allowed(command: u8) -> bool {
    matches!(command, 0x20..=0x28 | 0x32 | 0x34 | 0x58 | 0x59 | 0x60)
}

pub fn report(command: u8, rest: &[(usize, u8)]) -> [u8; LEN] {
    let mut r = [0u8; LEN];
    r[0] = ID;
    r[1] = command;
    for &(at, v) in rest {
        r[at] = v;
    }
    r
}

/// Colors for part of a header. `first` counts LEDs, colors are in wire order.
pub fn header_report(header: usize, first: usize, leds: &[[u8; 3]]) -> [u8; LEN] {
    let n = leds.len().min(CHUNK);
    let at = first * 3;
    let mut r = report(if header == 0 { 0x58 } else { 0x59 }, &[(2, at as u8), (3, (at >> 8) as u8), (4, (n * 3) as u8)]);
    for (i, c) in leds.iter().take(n).enumerate() {
        r[5 + i * 3..8 + i * 3].copy_from_slice(c);
    }
    r
}

/// A steady color for one onboard zone. Colors are in wire order.
pub fn zone_report(zone: usize, c: [u8; 3]) -> [u8; LEN] {
    let z = zone.min(ZONES - 1);
    // 1 = steady, 0x5A = the controller's full brightness.
    report(0x20 + z as u8, &[(2, 1 << z), (11, 1), (12, 0x5A), (14, c[0]), (15, c[1]), (16, c[2])])
}

pub struct Fusion {
    h: HANDLE,
    pub name: String,
}

unsafe impl Send for Fusion {}

impl Drop for Fusion {
    fn drop(&mut self) {
        unsafe {
            let _ = CloseHandle(self.h);
        }
    }
}

impl Fusion {
    pub fn open() -> Option<Fusion> {
        let h = unsafe { find()? };
        let mut f = Fusion { h, name: String::new() };
        // Ask who it is; the answer carries the controller's name.
        f.send(&report(0x60, &[])).ok()?;
        let mut r = [0u8; LEN];
        r[0] = ID;
        if unsafe { HidD_GetFeature(f.h, r.as_mut_ptr() as *mut _, LEN as u32) } {
            f.name = r[12..40].iter().take_while(|c| **c != 0).map(|c| *c as char).collect();
        }
        Some(f)
    }

    fn send(&self, r: &[u8; LEN]) -> Result<(), ()> {
        if r[0] != ID || !allowed(r[1]) {
            return Err(());
        }
        let ok = unsafe { HidD_SetFeature(self.h, r.as_ptr() as *const _, LEN as u32) };
        ok.then_some(()).ok_or(())
    }

    /// From now on the headers show what we send instead of their built-in effect.
    pub fn take_over(&self) -> Result<(), ()> {
        // Both headers have room for up to 64 LEDs (code 1 each).
        self.send(&report(0x34, &[(2, 0x11)]))?;
        self.send(&report(0x32, &[(2, 0x03)]))?;
        std::thread::sleep(Duration::from_millis(20));
        Ok(())
    }

    pub fn header(&self, header: usize, first: usize, leds: &[[u8; 3]]) -> Result<(), ()> {
        self.send(&header_report(header, first, leds))
    }

    pub fn zone(&self, zone: usize, c: [u8; 3]) -> Result<(), ()> {
        self.send(&zone_report(zone, c))
    }

    /// Shows the zone colors sent since the last time.
    pub fn apply(&self) -> Result<(), ()> {
        self.send(&report(0x28, &[(2, 0xFF)]))
    }
}

/// The controller's lighting interface among all HID devices.
unsafe fn find() -> Option<HANDLE> {
    let guid = HidD_GetHidGuid();
    let set = SetupDiGetClassDevsW(Some(&guid), PCWSTR::null(), None, DIGCF_PRESENT | DIGCF_DEVICEINTERFACE).ok()?;
    let mut found = None;
    for i in 0.. {
        let mut it = SP_DEVICE_INTERFACE_DATA { cbSize: std::mem::size_of::<SP_DEVICE_INTERFACE_DATA>() as u32, ..Default::default() };
        if SetupDiEnumDeviceInterfaces(set, None, &guid, i, &mut it).is_err() {
            break;
        }
        let mut need = 0u32;
        let _ = SetupDiGetDeviceInterfaceDetailW(set, &it, None, 0, Some(&mut need), None);
        if need == 0 {
            continue;
        }
        let mut buf = vec![0u64; (need as usize).div_ceil(8)];
        let detail = buf.as_mut_ptr() as *mut SP_DEVICE_INTERFACE_DETAIL_DATA_W;
        (*detail).cbSize = std::mem::size_of::<SP_DEVICE_INTERFACE_DETAIL_DATA_W>() as u32;
        if SetupDiGetDeviceInterfaceDetailW(set, &it, Some(detail), need, None, None).is_err() {
            continue;
        }
        let path = PCWSTR((&raw const (*detail).DevicePath) as *const u16);
        let Ok(h) = CreateFileW(path, GENERIC_READ.0 | GENERIC_WRITE.0, FILE_SHARE_READ | FILE_SHARE_WRITE, None, OPEN_EXISTING, FILE_FLAGS_AND_ATTRIBUTES(0), None) else { continue };
        let mut a = HIDD_ATTRIBUTES { Size: std::mem::size_of::<HIDD_ATTRIBUTES>() as u32, ..Default::default() };
        let mut ours = HidD_GetAttributes(h, &mut a) && a.VendorID == VID && a.ProductID == PID;
        if ours {
            let mut p = PHIDP_PREPARSED_DATA::default();
            ours = HidD_GetPreparsedData(h, &mut p);
            if ours {
                let mut caps = HIDP_CAPS::default();
                ours = HidP_GetCaps(p, &mut caps) == HIDP_STATUS_SUCCESS && caps.UsagePage == USAGE_PAGE && caps.Usage == USAGE && caps.FeatureReportByteLength as usize == LEN;
                let _ = HidD_FreePreparsedData(p);
            }
        }
        if ours {
            found = Some(h);
            break;
        }
        let _ = CloseHandle(h);
    }
    let _ = SetupDiDestroyDeviceInfoList(set);
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn never_writes_to_flash() {
        for bad in [0x5E, 0x33, 0x47, 0x48, 0x00, 0x29, 0x31, 0x5F, 0xFF] {
            assert!(!allowed(bad), "{bad:#04x} must be refused");
        }
    }

    #[test]
    fn packets_look_like_signalrgb_sends_them() {
        let r = header_report(1, 19, &[[1, 2, 3], [4, 5, 6]]);
        assert_eq!(&r[..11], &[0xCC, 0x59, 57, 0, 6, 1, 2, 3, 4, 5, 6]);
        // Never more than one report holds.
        assert_eq!(header_report(0, 0, &[[9; 3]; 40])[4], 57);
        let z = zone_report(2, [10, 20, 30]);
        assert_eq!((z[1], z[2], z[11], z[12], z[13]), (0x22, 4, 1, 0x5A, 0));
        assert_eq!(&z[14..17], &[10, 20, 30]);
        assert!(allowed(r[1]) && allowed(z[1]));
    }
}
