//! Bluetooth Low Energy for IVY Halo, through Windows' own API: finds the strip's
//! controller, connects without pairing, carries bytes there and back.
//!
//! Everything here may take seconds, so it is only ever called from the "halo" thread.
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::mpsc::{channel, Receiver};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use windows::core::{Ref, Result, RuntimeType};
use windows::Devices::Bluetooth::Advertisement::*;
use windows::Devices::Bluetooth::GenericAttributeProfile::*;
use windows::Devices::Bluetooth::*;
use windows::Devices::Radios::RadioState;
use windows::Foundation::TypedEventHandler;
use windows::Storage::Streams::{DataReader, DataWriter, IBuffer};
use windows_future::{AsyncStatus, IAsyncOperation};

/// What these controllers call themselves.
const NAMES: [&str; 3] = ["QHM-", "Triones", "LEDBLE"];
const SERVICES: [u32; 2] = [0xFFD5, 0xFFD0];
const WRITE: u32 = 0xFFD9;
const ANSWERS: u32 = 0xFFD4;

/// "AA2A88009A1C"
pub fn address(s: &str) -> Option<u64> {
    if s.len() != 12 || !s.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    u64::from_str_radix(s, 16).ok()
}

pub fn is_ours(name: &str) -> bool {
    NAMES.iter().any(|n| name.get(..n.len()).is_some_and(|s| s.eq_ignore_ascii_case(n)))
}

/// Waits for Windows, but never for good.
fn wait<T: RuntimeType + 'static>(op: IAsyncOperation<T>, seconds: f32) -> Result<T> {
    let end = Instant::now() + Duration::from_secs_f32(seconds);
    while op.Status()? == AsyncStatus::Started {
        if Instant::now() > end {
            let _ = op.Cancel();
            return Err(windows::core::Error::from_hresult(windows::Win32::Foundation::ERROR_TIMEOUT.to_hresult()));
        }
        std::thread::sleep(Duration::from_millis(2));
    }
    op.GetResults()
}

fn bytes(b: &IBuffer) -> Result<Vec<u8>> {
    let mut v = vec![0u8; b.Length()? as usize];
    DataReader::FromBuffer(b)?.ReadBytes(&mut v)?;
    Ok(v)
}

pub struct Link {
    dev: BluetoothLEDevice,
    services: Vec<GattDeviceService>,
    out: GattCharacteristic,
    ears: Option<GattCharacteristic>,
    pub address: String,
    pub name: String,
}

impl Drop for Link {
    fn drop(&mut self) {
        // Windows keeps the connection until every one of these is closed, and as long as
        // it does, the phone cannot have the strip.
        for s in &self.services {
            let _ = s.Close();
        }
        let _ = self.dev.Close();
    }
}

impl Link {
    pub fn alive(&self) -> bool {
        self.dev.ConnectionStatus().is_ok_and(|s| s == BluetoothConnectionStatus::Connected)
    }

    /// `sure`: the strip has to say that it got it.
    pub fn write(&self, b: &[u8], sure: bool) -> bool {
        let go = || -> Result<GattCommunicationStatus> {
            let w = DataWriter::new()?;
            w.WriteBytes(b)?;
            let how = if sure { GattWriteOption::WriteWithResponse } else { GattWriteOption::WriteWithoutResponse };
            wait(self.out.WriteValueWithOptionAsync(&w.DetachBuffer()?, how)?, 3.0)
        };
        go().is_ok_and(|s| s == GattCommunicationStatus::Success)
    }

    /// Asks something and waits a moment for the answer.
    pub fn ask(&self, question: &[u8]) -> Option<Vec<u8>> {
        let ears = self.ears.as_ref()?;
        let (tx, rx): (_, Receiver<Vec<u8>>) = channel();
        let token = ears
            .ValueChanged(&TypedEventHandler::new(move |_, e: Ref<GattValueChangedEventArgs>| {
                let _ = tx.send(bytes(&e.ok()?.CharacteristicValue()?)?);
                Ok(())
            }))
            .ok()?;
        let listen = |v| ears.WriteClientCharacteristicConfigurationDescriptorAsync(v).and_then(|op| wait(op, 2.0));
        let heard = listen(GattClientCharacteristicConfigurationDescriptorValue::Notify).ok().and_then(|_| self.write(question, false).then(|| rx.recv_timeout(Duration::from_millis(800)).ok())?);
        let _ = listen(GattClientCharacteristicConfigurationDescriptorValue::None);
        let _ = ears.RemoveValueChanged(token);
        heard
    }
}

/// Hears the phone app ask for the strip or give it back. The phone calls out a few bytes
/// (`halo::signal`); nothing is connected or paired, and Windows sorts out everything else.
pub struct Ear {
    w: BluetoothLEAdvertisementWatcher,
    heard: Arc<Mutex<Option<(bool, u16)>>>,
}
impl Drop for Ear {
    fn drop(&mut self) {
        let _ = self.w.Stop();
    }
}
impl Ear {
    pub fn new() -> Option<Ear> {
        let go = || -> Result<Ear> {
            let data = DataWriter::new()?;
            data.WriteBytes(&[&[0xFF, 0xFF][..], &crate::halo::SIGNAL].concat())?;
            let only = BluetoothLEAdvertisementFilter::new()?;
            only.BytePatterns()?.Append(&BluetoothLEAdvertisementBytePattern::Create(0xFF, 0, &data.DetachBuffer()?)?)?;
            let w = BluetoothLEAdvertisementWatcher::Create(&only)?;
            w.SetScanningMode(BluetoothLEScanningMode::Passive)?;
            let heard: Arc<Mutex<Option<(bool, u16)>>> = Default::default();
            let h = heard.clone();
            w.Received(&TypedEventHandler::new(move |_, e: Ref<BluetoothLEAdvertisementReceivedEventArgs>| {
                for m in e.ok()?.Advertisement()?.ManufacturerData()? {
                    if let Some(s) = crate::halo::signal(&bytes(&m.Data()?)?) {
                        *h.lock().unwrap() = Some(s);
                    }
                }
                Ok(())
            }))?;
            w.Start()?;
            Ok(Ear { w, heard })
        };
        go().ok()
    }
    /// Still listening? Bluetooth switched off, or sleep, ends it.
    pub fn alive(&self) -> bool {
        self.w.Status().is_ok_and(|s| s == BluetoothLEAdvertisementWatcherStatus::Started || s == BluetoothLEAdvertisementWatcherStatus::Created)
    }
    pub fn take(&self) -> Option<(bool, u16)> {
        self.heard.lock().unwrap().take()
    }
}

struct Found {
    address: u64,
    kind: BluetoothAddressType,
    name: String,
}

/// Listens until the strip shows up. `known` = 0 looks for any that has the right name.
fn listen(known: u64, seconds: f32, stop: &AtomicBool) -> Result<Option<Found>> {
    let hit: Arc<Mutex<Option<Found>>> = Default::default();
    let w = BluetoothLEAdvertisementWatcher::new()?;
    // Asking for the name takes a question to every device around; not needed for one we know.
    w.SetScanningMode(if known == 0 { BluetoothLEScanningMode::Active } else { BluetoothLEScanningMode::Passive })?;
    let h = hit.clone();
    let token = w.Received(&TypedEventHandler::new(move |_, e: Ref<BluetoothLEAdvertisementReceivedEventArgs>| {
        let e = e.ok()?;
        let a = e.BluetoothAddress()?;
        let name = e.Advertisement()?.LocalName()?.to_string();
        if if known == 0 { is_ours(&name) } else { a == known } {
            h.lock().unwrap().get_or_insert(Found { address: a, kind: e.BluetoothAddressType()?, name });
        }
        Ok(())
    }))?;
    w.Start()?;
    let end = Instant::now() + Duration::from_secs_f32(seconds);
    while Instant::now() < end && !stop.load(Relaxed) && hit.lock().unwrap().is_none() {
        std::thread::sleep(Duration::from_millis(40));
    }
    let _ = w.Stop();
    let _ = w.RemoveReceived(token);
    let found = hit.lock().unwrap().take();
    Ok(found)
}

fn open(address: u64, kind: BluetoothAddressType, name: &str) -> Result<Option<Link>> {
    let dev = wait(BluetoothLEDevice::FromBluetoothAddressWithBluetoothAddressTypeAsync(address, kind)?, 5.0)?;
    let mut services = vec![];
    let (mut out, mut ears) = (None, None);
    let mut look = || -> Result<()> {
        let r = wait(dev.GetGattServicesWithCacheModeAsync(BluetoothCacheMode::Uncached)?, 12.0)?;
        if r.Status()? != GattCommunicationStatus::Success {
            return Ok(());
        }
        for s in r.Services()? {
            let wanted = SERVICES.contains(&s.Uuid()?.data1);
            services.push(s.clone());
            if !wanted {
                continue;
            }
            let r = wait(s.GetCharacteristicsWithCacheModeAsync(BluetoothCacheMode::Uncached)?, 6.0)?;
            if r.Status()? != GattCommunicationStatus::Success {
                continue;
            }
            for c in r.Characteristics()? {
                match c.Uuid()?.data1 {
                    WRITE => out = Some(c),
                    ANSWERS => ears = Some(c),
                    _ => {}
                }
            }
        }
        Ok(())
    };
    let went = look();
    let known = if name.is_empty() { dev.Name().map(|n| n.to_string()).unwrap_or_default() } else { name.to_string() };
    match (went, out) {
        (Ok(()), Some(out)) => Ok(Some(Link { dev, services, out, ears, address: format!("{address:012X}"), name: known })),
        (went, _) => {
            for s in &services {
                let _ = s.Close();
            }
            let _ = dev.Close();
            went.map(|_| None)
        }
    }
}

/// Finds and connects. The error is the word for the window:
/// "nobt" no Bluetooth, "off" switched off, "missing" not seen, "busy" seen but no connection.
pub fn connect(known: &str, stop: &AtomicBool) -> std::result::Result<Link, &'static str> {
    let radio = || -> Result<(bool, RadioState)> {
        let a = wait(BluetoothAdapter::GetDefaultAsync()?, 5.0)?;
        let low = a.IsLowEnergySupported()? && a.IsCentralRoleSupported()?;
        Ok((low, wait(a.GetRadioAsync()?, 5.0)?.State()?))
    };
    match radio() {
        Ok((true, RadioState::On)) => {}
        Ok((true, _)) => return Err("off"),
        _ => return Err("nobt"),
    }
    let known = address(known).unwrap_or(0);
    let found = listen(known, if known == 0 { 8.0 } else { 5.0 }, stop).map_err(|_| "off")?;
    if stop.load(Relaxed) {
        return Err("wait");
    }
    match found {
        Some(f) => open(f.address, f.kind, &f.name).ok().flatten().ok_or("busy"),
        // A strip that is still connected to this PC does not call out; right after the
        // program was ended by force, Windows holds on to it for a moment.
        None if known != 0 => {
            let held = || -> Result<bool> {
                let d = wait(BluetoothLEDevice::FromBluetoothAddressAsync(known)?, 3.0)?;
                let on = d.ConnectionStatus()? == BluetoothConnectionStatus::Connected;
                d.Close()?;
                Ok(on)
            };
            if held().unwrap_or(false) { open(known, BluetoothAddressType::Public, "").ok().flatten().ok_or("busy") } else { Err("missing") }
        }
        None => Err("missing"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn addresses_and_names() {
        assert_eq!(address("AA2A88009A1C"), Some(0xAA2A_8800_9A1C));
        for bad in ["", "AA:2A:88:00:9A:1C", "+A2A88009A1C", "AA2A88009A1", "zzzzzzzzzzzz"] {
            assert_eq!(address(bad), None, "{bad}");
        }
        assert!(is_ours("QHM-9A1C") && is_ours("Triones-01") && is_ours("ledble-7"));
        assert!(!is_ours("") && !is_ours("QHM") && !is_ours("Xbox Wireless Controller") && !is_ours("ééé"));
    }
}
