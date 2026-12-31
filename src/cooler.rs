//! Talks to the little screen on the water cooler (Thermalright, USB 87AD:70DB, WinUSB).
//!
//! After a 64-byte hello the screen tells what it is. Every picture is then a 64-byte header
//! followed by the pixels: 320 x 320, 16 bits each (5 red, 6 green, 5 blue), high byte first.
//! (Other models of this family take 480 x 480 JPEGs; this one, model 32, does not.)
//! If the whole is a multiple of 512 bytes, an empty packet ends it.
use windows::core::{Result, HSTRING, PCWSTR};
use windows::Win32::Devices::DeviceAndDriverInstallation::*;
use windows::Win32::Devices::Usb::*;
use windows::Win32::Foundation::*;
use windows::Win32::Storage::FileSystem::*;

const MAGIC: [u8; 4] = [0x12, 0x34, 0x56, 0x78];

#[derive(Clone, Debug, Default)]
pub struct Info {
    pub width: usize,
    pub height: usize,
    /// what the panel calls itself: main and sub model
    pub model: (u8, u8),
    pub raw: Vec<u8>,
}

pub fn find() -> Option<String> {
    unsafe {
        let guid = GUID_DEVINTERFACE_USB_DEVICE;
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
                if p.to_lowercase().contains("vid_87ad&pid_70db") {
                    found = Some(p);
                    break;
                }
            }
        }
        let _ = SetupDiDestroyDeviceInfoList(set);
        found
    }
}

pub struct Cooler {
    file: HANDLE,
    usb: WINUSB_INTERFACE_HANDLE,
    pub info: Info,
}
unsafe impl Send for Cooler {}

impl Drop for Cooler {
    fn drop(&mut self) {
        unsafe {
            let _ = WinUsb_Free(self.usb);
            let _ = CloseHandle(self.file);
        }
    }
}

/// Side of the square screen.
pub const SIDE: usize = 320;

/// Header of one picture.
pub fn header(w: usize, h: usize, len: usize) -> [u8; 64] {
    let mut b = [0u8; 64];
    b[..4].copy_from_slice(&MAGIC);
    b[4] = 3; // a picture, as plain pixels
    b[8..12].copy_from_slice(&(w as u32).to_le_bytes());
    b[12..16].copy_from_slice(&(h as u32).to_le_bytes());
    b[56] = 2;
    b[60..64].copy_from_slice(&(len as u32).to_le_bytes());
    b
}

impl Cooler {
    pub fn open() -> Result<Cooler> {
        unsafe {
            let path = find().ok_or_else(|| windows::core::Error::from_hresult(ERROR_DEVICE_NOT_CONNECTED.to_hresult()))?;
            let file = CreateFileW(&HSTRING::from(path), (GENERIC_READ | GENERIC_WRITE).0, FILE_SHARE_READ | FILE_SHARE_WRITE, None, OPEN_EXISTING, FILE_FLAG_OVERLAPPED, None)?;
            let mut usb = WINUSB_INTERFACE_HANDLE::default();
            if let Err(e) = WinUsb_Initialize(file, &mut usb) {
                let _ = CloseHandle(file);
                return Err(e);
            }
            let mut c = Cooler { file, usb, info: Info::default() };
            for (pipe, ms) in [(0x01u8, 1500u32), (0x81, 900)] {
                WinUsb_SetPipePolicy(usb, pipe, PIPE_TRANSFER_TIMEOUT, 4, &ms as *const u32 as *const _)?;
            }
            c.info = match c.hello().or_else(|_| c.hello()) {
                Ok(i) => i,
                Err(e) => {
                    c.unstick();
                    c.hello().map_err(|_| e)?
                }
            };
            Ok(c)
        }
    }

    /// A program that was stopped in the middle of a picture leaves the screen counting the
    /// pixels still to come, and it takes every greeting for some of them. Hand it the rest,
    /// as black; without a picture's header the screen makes nothing of what is left over.
    fn unstick(&self) {
        unsafe {
            let _ = WinUsb_ResetPipe(self.usb, 0x01);
            let _ = WinUsb_ResetPipe(self.usb, 0x81);
            let _ = WinUsb_FlushPipe(self.usb, 0x81);
        }
        let _ = self.write(&vec![0u8; SIDE * SIDE * 2]);
    }

    fn hello(&self) -> Result<Info> {
        let mut b = [0u8; 64];
        b[..4].copy_from_slice(&MAGIC);
        b[56] = 1;
        self.write(&b)?;
        let mut r = vec![0u8; 1024];
        let mut n = 0u32;
        unsafe { WinUsb_ReadPipe(self.usb, 0x81, Some(&mut r), Some(&mut n), None)? };
        r.truncate(n as usize);
        if r.len() < 60 || r[24] == 0 {
            return Err(windows::core::Error::new(E_FAIL, "the screen gave no proper answer"));
        }
        if r[24] != 32 {
            // Same family, another screen: better nothing than a wrong picture.
            return Err(windows::core::Error::new(E_FAIL, format!("this cooler's screen (model {}) is not known yet", r[24])));
        }
        Ok(Info { width: SIDE, height: SIDE, model: (r[24], r[36]), raw: r })
    }

    fn write(&self, b: &[u8]) -> Result<()> {
        let mut n = 0u32;
        unsafe { WinUsb_WritePipe(self.usb, 0x01, b, Some(&mut n), None) }
    }

    /// Pixels from `pack`.
    pub fn show(&self, pixels: &[u8]) -> Result<()> {
        let mut b = header(self.info.width, self.info.height, pixels.len()).to_vec();
        b.extend_from_slice(pixels);
        self.write(&b)?;
        if b.len() % 512 == 0 {
            self.write(&[])?;
        }
        Ok(())
    }
}

/// RGB pixels to what the screen wants. A fixed fine pattern hides the steps of 16-bit color.
pub fn pack(rgb: &[u8], out: &mut Vec<u8>) {
    const B: [[u8; 4]; 4] = [[0, 8, 2, 10], [12, 4, 14, 6], [3, 11, 1, 9], [15, 7, 13, 5]];
    out.clear();
    out.reserve(SIDE * SIDE * 2);
    for (i, p) in rgb.chunks_exact(3).enumerate() {
        let d = B[(i / SIDE) & 3][(i % SIDE) & 3] as u16;
        // Red and blue have 32 steps (8 apart), green has 64 (4 apart).
        let r = (p[0] as u16 + d / 2).min(255) >> 3;
        let g = (p[1] as u16 + d / 4).min(255) >> 2;
        let b = (p[2] as u16 + d / 2).min(255) >> 3;
        out.extend_from_slice(&(r << 11 | g << 5 | b).to_be_bytes());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn pixels() {
        let mut o = vec![];
        pack(&[255, 0, 0, 0, 255, 0, 0, 0, 255, 255, 255, 255, 0, 0, 0], &mut o);
        assert_eq!(o, [0xF8, 0, 0x07, 0xE0, 0, 0x1F, 0xFF, 0xFF, 0, 0]);
        // On average the pattern keeps the brightness.
        let flat = vec![100u8; SIDE * SIDE * 3];
        pack(&flat, &mut o);
        let avg = o.chunks(2).map(|c| ((u16::from_be_bytes([c[0], c[1]]) >> 11) as f32) * 8.0).sum::<f32>() / (SIDE * SIDE) as f32;
        assert!((avg - 100.0).abs() < 4.5, "{avg}");
    }
    #[test]
    fn header_as_the_original_sends_it() {
        let h = header(320, 320, 0x012345);
        assert_eq!(&h[..16], &[18, 52, 86, 120, 3, 0, 0, 0, 64, 1, 0, 0, 64, 1, 0, 0]);
        assert_eq!(&h[56..], &[2, 0, 0, 0, 0x45, 0x23, 0x01, 0]);
    }
}
