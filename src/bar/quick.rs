//! What the glass panels show and do: radios, networks, sound, music, power, brightness
//! (`Quick`), notifications, "do not disturb" and the focus timer (`Notes`). Each has a thread of
//! its own, which sleeps while its panel is closed, so nothing here can hold up the bar.
use super::notes;
use super::sound;
use super::wifi::{Net, Wifi};
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::sync::Arc;
use std::time::{Duration, Instant};
use windows::core::{interface, s, w, IUnknown, IUnknown_Vtbl, GUID, HRESULT, HSTRING};
use windows::Devices::Bluetooth::{BluetoothConnectionStatus, BluetoothDevice, BluetoothLEDevice};
use windows::Devices::Enumeration::DeviceInformation;
use windows::Devices::Radios::{Radio, RadioAccessStatus, RadioKind, RadioState};
use windows::Media::Control::{GlobalSystemMediaTransportControlsSession as Session, GlobalSystemMediaTransportControlsSessionManager as Sessions, GlobalSystemMediaTransportControlsSessionPlaybackStatus as Playing};
use windows::Storage::Streams::{Buffer, DataReader, IRandomAccessStreamReference, InputStreamOptions};
use windows::Win32::Foundation::{LocalFree, ERROR_SUCCESS, HLOCAL};
use windows::Win32::System::Com::*;
use windows::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};
use windows::Win32::System::Power::*;

/// Airplane mode. Windows has no open way to it; this is the one its own panel uses.
#[interface("db3afbfb-08e6-46c6-aa70-bf9a34c30ab7")]
unsafe trait IRadioManager: IUnknown {
    unsafe fn supported(&self, n: *mut u32) -> HRESULT;
    unsafe fn instances(&self, p: *mut *mut core::ffi::c_void) -> HRESULT;
    unsafe fn state(&self, on: *mut i32, p2: *mut i32, why: *mut i32) -> HRESULT;
    unsafe fn set_state(&self, on: i32) -> HRESULT;
}
const RADIOS: GUID = GUID::from_u128(0x581333f6_28db_41be_bc7a_ff201f12f3f6);

/// How a thread tells the page something.
pub type Tell = Arc<dyn Fn(Value) + Send + Sync>;

pub(super) enum Ask {
    /// a panel is open and shows this part of it; None: it is closed
    Look(Option<String>),
    Do(Value),
}

/// A thread behind a panel.
pub struct Panel(mpsc::Sender<Ask>);

impl Panel {
    pub fn quick(tell: Tell) -> Panel {
        Panel::start("quick", move |rx| Quick::new(tell).run(rx))
    }

    pub fn notes(tell: Tell) -> Panel {
        Panel::start("notes", move |rx| notes::run(tell, rx))
    }

    fn start(name: &str, f: impl FnOnce(mpsc::Receiver<Ask>) + Send + 'static) -> Panel {
        let (tx, rx) = mpsc::channel();
        let _ = std::thread::Builder::new().name(name.into()).spawn(move || {
            let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
            f(rx)
        });
        Panel(tx)
    }

    pub fn look(&self, part: Option<&str>) {
        let _ = self.0.send(Ask::Look(part.map(String::from)));
    }

    pub fn order(&self, v: Value) {
        let _ = self.0.send(Ask::Do(v));
    }
}

// ---- power

/// The three modes of the "balanced" plan. They mean nothing in the other plans.
const MODES: [(&str, &str, u128); 3] = [("saver", "Best power efficiency", 0x961cc777_2547_4f9d_8174_7d86181b8a7a), ("balanced", "Balanced", 0), ("fast", "Best performance", 0xded574b5_45a0_4f42_8737_46345c09c238)];
const BALANCED: u128 = 0x381b4222_f694_41f0_9685_ff5bb260df2e;

fn overlay(name: windows::core::PCSTR) -> Option<unsafe extern "system" fn() -> isize> {
    unsafe { GetProcAddress(LoadLibraryW(w!("powrprof.dll")).ok()?, name) }
}

fn mode() -> Option<u128> {
    let f = overlay(s!("PowerGetEffectiveOverlayScheme"))?;
    let f: unsafe extern "system" fn(*mut GUID) -> u32 = unsafe { std::mem::transmute(f) };
    let mut g = GUID::zeroed();
    (unsafe { f(&mut g) } == 0).then(|| g.to_u128())
}

fn plan() -> Option<u128> {
    unsafe {
        let mut p = std::ptr::null_mut();
        if PowerGetActiveScheme(None, &mut p) != ERROR_SUCCESS || p.is_null() {
            return None;
        }
        let g = (*p).to_u128();
        LocalFree(Some(HLOCAL(p as *mut _)));
        Some(g)
    }
}

fn plans() -> Vec<(u128, String)> {
    let mut list = vec![];
    for i in 0..32 {
        unsafe {
            let (mut g, mut size) = (GUID::zeroed(), 16u32);
            if PowerEnumerate(None, None, None, ACCESS_SCHEME, i, Some(&mut g as *mut _ as *mut u8), &mut size) != ERROR_SUCCESS {
                break;
            }
            let (mut name, mut size) = ([0u16; 256], 512u32);
            if PowerReadFriendlyName(None, Some(&g), None, None, Some(name.as_mut_ptr() as *mut u8), &mut size) == ERROR_SUCCESS {
                list.push((g.to_u128(), String::from_utf16_lossy(&name[..name.iter().position(|c| *c == 0).unwrap_or(0)])));
            }
        }
    }
    list
}

/// What can be chosen for the power: the modes if the balanced plan is on, then the plans.
fn power() -> Value {
    let (now, all) = (plan(), plans());
    let mut list = vec![];
    if now == Some(BALANCED) {
        let m = mode();
        list.extend(MODES.iter().map(|(id, name, g)| json!({ "id": id, "name": name, "on": m == Some(*g) })));
    }
    let modes = list.len();
    if all.len() > 1 {
        list.extend(all.iter().map(|(g, name)| json!({ "id": format!("{g:032x}"), "name": name, "on": now == Some(*g), "plan": true })));
    }
    let name = list[..modes].iter().chain(&list[modes..]).find(|v| v["on"] == true).map(|v| v["name"].clone()).unwrap_or_default();
    json!({ "name": name, "list": list })
}

fn set_power(id: &str) -> bool {
    if let Some(m) = MODES.iter().find(|m| m.0 == id) {
        let Some(f) = overlay(s!("PowerSetActiveOverlayScheme")) else { return false };
        let f: unsafe extern "system" fn(GUID) -> u32 = unsafe { std::mem::transmute(f) };
        return unsafe { f(GUID::from_u128(m.2)) } == 0;
    }
    // Only a plan that is really there.
    let Some(g) = plans().iter().map(|p| p.0).find(|g| format!("{g:032x}") == id) else { return false };
    unsafe { PowerSetActiveScheme(None, Some(&GUID::from_u128(g))) == ERROR_SUCCESS }
}

// ---- pictures from Windows

/// The square around what is drawn: left, top and size.
fn filled(p: &image::RgbaImage) -> Option<(u32, u32, u32)> {
    let (w, h) = p.dimensions();
    let (mut l, mut t, mut r, mut b) = (w, h, 0, 0);
    for (x, y, c) in p.enumerate_pixels().filter(|p| p.2[3] > 16) {
        (l, t, r, b) = (l.min(x), t.min(y), r.max(x + 1), b.max(y + 1));
        let _ = c;
    }
    if r <= l || b <= t {
        return None;
    }
    let n = (r - l).max(b - t).min(w).min(h);
    let at = |a: u32, z: u32, all: u32| ((a + z) / 2).saturating_sub(n / 2).min(all - n);
    Some((at(l, r, w), at(t, b, h), n))
}

/// A picture that Windows hands out as a stream, small enough for the page.
pub(super) fn picture(r: &IRandomAccessStreamReference, logo: bool) -> Option<String> {
    let s = r.OpenReadAsync().ok()?.join().ok()?;
    let n = s.Size().ok()?.min(8 << 20) as u32;
    if n == 0 {
        return None;
    }
    let b = s.ReadAsync(&Buffer::Create(n).ok()?, n, InputStreamOptions::None).ok()?.join().ok()?;
    let mut bytes = vec![0u8; b.Length().ok()? as usize];
    DataReader::FromBuffer(&b).ok()?.ReadBytes(&mut bytes).ok()?;
    let img = image::load_from_memory(&bytes).ok()?;
    // Logos often have a wide empty rim, which makes them tiny.
    let img = match logo.then(|| filled(&img.to_rgba8())).flatten() {
        Some((x, y, n)) => img.crop_imm(x, y, n, n),
        None => img,
    };
    let img = if img.width().max(img.height()) > 176 { img.thumbnail(176, 176) } else { img };
    let mut out = std::io::Cursor::new(vec![]);
    img.write_to(&mut out, image::ImageFormat::Png).ok()?;
    Some(format!("data:image/png;base64,{}", super::apps::base64(&out.into_inner())))
}

// ---- Bluetooth

fn radio(all: &[Radio], kind: RadioKind) -> Option<&Radio> {
    all.iter().find(|r| r.Kind().is_ok_and(|k| k == kind))
}

fn is_on(r: &Radio) -> bool {
    r.State().is_ok_and(|s| s == RadioState::On)
}

/// The paired devices by name, and if each is connected. A phone stands in both lists of Windows.
fn paired() -> Vec<(String, bool)> {
    let mut all: Vec<(String, bool)> = vec![];
    let mut add = |name: HSTRING, on: bool| {
        let name = name.to_string_lossy();
        match all.iter_mut().find(|d| d.0 == name) {
            Some(d) => d.1 |= on,
            None if !name.trim().is_empty() => all.push((name, on)),
            None => {}
        }
    };
    let list = |sel: windows::core::Result<HSTRING>| sel.and_then(|s| DeviceInformation::FindAllAsyncAqsFilter(&s)).and_then(|a| a.join()).into_iter().flatten();
    for i in list(BluetoothDevice::GetDeviceSelectorFromPairingState(true)) {
        let on = i.Id().and_then(|id| BluetoothDevice::FromIdAsync(&id)).and_then(|a| a.join()).and_then(|d| d.ConnectionStatus()).is_ok_and(|s| s == BluetoothConnectionStatus::Connected);
        add(i.Name().unwrap_or_default(), on);
    }
    for i in list(BluetoothLEDevice::GetDeviceSelectorFromPairingState(true)) {
        let on = i.Id().and_then(|id| BluetoothLEDevice::FromIdAsync(&id)).and_then(|a| a.join()).and_then(|d| d.ConnectionStatus()).is_ok_and(|s| s == BluetoothConnectionStatus::Connected);
        add(i.Name().unwrap_or_default(), on);
    }
    all.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.to_lowercase().cmp(&b.0.to_lowercase())));
    all
}

// ---- the thread

/// A network that is being joined.
struct Joining {
    name: String,
    since: Instant,
    /// its profile was made for this and goes again if it fails
    fresh: bool,
}

struct Quick {
    tell: Tell,
    part: Option<String>,
    radios: Vec<Radio>,
    manager: Option<IRadioManager>,
    wifi: Option<Wifi>,
    nets: Vec<Net>,
    joining: Option<Joining>,
    devices: Vec<(String, bool)>,
    music: Option<Sessions>,
    /// the cover of each song that was sent, and how often it was looked for in vain
    covers: HashSet<String>,
    missed: HashMap<String, u8>,
    names: HashMap<String, String>,
    said: Value,
    turn: u32,
}

impl Quick {
    fn new(tell: Tell) -> Quick {
        Quick { tell, part: None, radios: vec![], manager: None, wifi: None, nets: vec![], joining: None, devices: vec![], music: None, covers: HashSet::new(), missed: HashMap::new(), names: HashMap::new(), said: Value::Null, turn: 0 }
    }

    fn run(mut self, rx: mpsc::Receiver<Ask>) {
        loop {
            let ask = if self.part.is_some() || self.joining.is_some() {
                match rx.recv_timeout(Duration::from_millis(700)) {
                    Ok(a) => Some(a),
                    Err(RecvTimeoutError::Timeout) => None,
                    Err(_) => return,
                }
            } else {
                match rx.recv() {
                    Ok(a) => Some(a),
                    Err(_) => return,
                }
            };
            // A slider sends many orders: only the last one of its kind counts.
            let mut asks: Vec<Ask> = ask.into_iter().chain(rx.try_iter()).collect();
            for i in (1..asks.len()).rev() {
                let same = |a: &Ask, b: &Ask| matches!((a, b), (Ask::Do(a), Ask::Do(b)) if a["do"] == b["do"] && a["id"] == b["id"] && ["light", "voice"].contains(&a["do"].as_str().unwrap_or("")));
                if same(&asks[i - 1], &asks[i]) {
                    asks.remove(i - 1);
                }
            }
            for a in asks {
                match a {
                    Ask::Look(p) => self.look(p),
                    Ask::Do(v) => self.act(&v),
                }
            }
            self.follow();
            if self.part.is_some() {
                self.turn += 1;
                self.show();
            }
        }
    }

    fn look(&mut self, part: Option<String>) {
        let fresh = self.part.is_none() && part.is_some();
        self.part = part;
        if fresh {
            // The page may be a new one that knows nothing yet.
            (self.said, self.turn) = (Value::Null, 0);
            self.covers.clear();
            self.missed.clear();
        }
        match self.part.as_deref() {
            Some("wifi") => {
                if let Some(w) = &self.wifi {
                    w.scan();
                }
                self.turn = 0;
            }
            Some(_) => self.turn = 0,
            None => {
                // Closed: nothing is held on to.
                (self.radios, self.manager, self.music) = (vec![], None, None);
                if self.joining.is_none() {
                    self.wifi = None;
                }
            }
        }
    }

    fn says(&self, text: &str) {
        (self.tell)(json!({ "quick_says": text }));
    }

    fn hands(&mut self) {
        if self.radios.is_empty() {
            let may = Radio::RequestAccessAsync().and_then(|a| a.join()).is_ok_and(|a| a == RadioAccessStatus::Allowed);
            if may {
                self.radios = Radio::GetRadiosAsync().and_then(|a| a.join()).into_iter().flatten().collect();
            }
        }
        if self.manager.is_none() {
            self.manager = unsafe { CoCreateInstance(&RADIOS, None, CLSCTX_LOCAL_SERVER) }.ok();
        }
        if self.wifi.is_none() {
            self.wifi = Wifi::open();
        }
        if self.music.is_none() {
            self.music = Sessions::RequestAsync().and_then(|a| a.join()).ok();
        }
    }

    /// True while airplane mode is on.
    fn flying(&self) -> Option<bool> {
        let (mut on, mut b, mut c) = (0, 0, 0);
        unsafe { self.manager.as_ref()?.state(&mut on, &mut b, &mut c) }.is_ok().then_some(on == 0)
    }

    fn songs(&mut self) -> Vec<Value> {
        let Some(m) = &self.music else { return vec![] };
        let first = m.GetCurrentSession().and_then(|s| s.SourceAppUserModelId()).unwrap_or_default();
        let mut all: Vec<Session> = m.GetSessions().into_iter().flatten().collect();
        all.sort_by_key(|s| s.SourceAppUserModelId().is_ok_and(|a| a != first));
        let mut list = vec![];
        for s in all.iter().take(4) {
            let (Ok(app), Ok(p)) = (s.SourceAppUserModelId(), s.TryGetMediaPropertiesAsync().and_then(|a| a.join())) else { continue };
            let text = |t: windows::core::Result<HSTRING>| t.map(|t| t.to_string_lossy()).unwrap_or_default();
            let (app, title, artist) = (app.to_string_lossy(), text(p.Title()), text(p.Artist()));
            if title.is_empty() && artist.is_empty() {
                continue;
            }
            let info = s.GetPlaybackInfo().ok();
            let can = info.as_ref().and_then(|i| i.Controls().ok());
            let cover = format!("{app}\n{title}\n{artist}");
            // The picture often comes a moment after the title.
            if !self.covers.contains(&cover) && self.missed.get(&cover).is_none_or(|n| *n < 8) {
                match p.Thumbnail().ok().and_then(|t| picture(&t, false)) {
                    Some(pic) => {
                        (self.tell)(json!({ "cover": [cover, pic] }));
                        self.covers.insert(cover.clone());
                    }
                    None => *self.missed.entry(cover.clone()).or_default() += 1,
                }
            }
            list.push(json!({ "app": app, "title": title, "artist": artist, "cover": cover,
                "playing": info.as_ref().is_some_and(|i| i.PlaybackStatus().is_ok_and(|s| s == Playing::Playing)),
                "next": can.as_ref().is_some_and(|c| c.IsNextEnabled().unwrap_or(false)), "prev": can.as_ref().is_some_and(|c| c.IsPreviousEnabled().unwrap_or(false)) }));
        }
        list
    }

    fn show(&mut self) {
        self.hands();
        let part = self.part.clone().unwrap_or_default();
        let (wifi, blue) = (radio(&self.radios, RadioKind::WiFi), radio(&self.radios, RadioKind::Bluetooth));
        let (wifi_on, blue_on) = (wifi.map(is_on), blue.map(is_on));
        if self.turn == 1 || self.turn % if part == "bt" { 4 } else { 12 } == 0 {
            self.devices = if blue_on == Some(true) { paired() } else { vec![] };
        }
        let mut near = Value::Null;
        if part == "wifi" {
            if let Some(w) = &self.wifi {
                if self.turn % 14 == 0 {
                    w.scan();
                }
                near = match w.list() {
                    Ok(l) => {
                        let v = json!(l);
                        self.nets = l;
                        v
                    }
                    Err(5) => "location".into(),
                    Err(_) => json!([]),
                };
            }
        }
        let now = self.wifi.as_ref().and_then(|w| w.now());
        let music = self.songs();
        let v = json!({
            "part": part,
            "wifi": wifi_on.map(|on| json!({ "on": on, "name": now.as_ref().map(|n| &n.0), "bars": now.as_ref().map(|n| n.1) })),
            "nets": near,
            "joining": self.joining.as_ref().map(|j| &j.name),
            "bt": blue_on.map(|on| json!({ "on": on, "list": self.devices })),
            "air": self.flying(),
            "quiet": notes::quiet(),
            "captions": super::apps::runs("LiveCaptions.exe"),
            "power": power(),
            "light": crate::sys::ask_light(),
            "music": music,
            "outs": sound::outs(),
            "voices": if part == "sound" { json!(sound::voices(&mut self.names)) } else { Value::Null },
        });
        if v != self.said {
            (self.tell)(json!({ "quick": v }));
            self.said = v;
        }
    }

    /// Did joining a network work?
    fn follow(&mut self) {
        let Some(j) = &self.joining else { return };
        if self.wifi.as_ref().and_then(|w| w.now()).is_some_and(|n| n.0 == j.name) {
            self.joining = None;
        } else if j.since.elapsed() > Duration::from_secs(18) {
            if let (true, Some(w)) = (j.fresh, &self.wifi) {
                // A password that did not work is not kept.
                w.forget(&j.name);
            }
            self.says(if j.fresh { "Could not connect. Is the password right?" } else { "Could not connect to this network." });
            self.joining = None;
        }
    }

    fn act(&mut self, m: &Value) {
        self.hands();
        let (on, id) = (m["v"].as_bool().unwrap_or(false), m["id"].as_str().unwrap_or(""));
        let turn = |r: Option<&Radio>| r.and_then(|r| r.SetStateAsync(if on { RadioState::On } else { RadioState::Off }).ok()).and_then(|a| a.join().ok()).is_some_and(|a| a == RadioAccessStatus::Allowed);
        let ok = match m["do"].as_str().unwrap_or("") {
            "wifi" => turn(radio(&self.radios, RadioKind::WiFi)),
            "bt" => turn(radio(&self.radios, RadioKind::Bluetooth)),
            "air" => self.manager.as_ref().is_some_and(|r| unsafe { r.set_state(!on as i32) }.is_ok()),
            "quiet" => notes::set_quiet(on),
            "power" => set_power(id),
            "out" => sound::choose(id),
            "voice" => {
                sound::set(id, m["v"].as_f64().unwrap_or(100.0) as f32, m["mute"].as_bool().unwrap_or(false));
                true
            }
            "light" => crate::sys::set_light(m["v"].as_u64().unwrap_or(100).min(100) as u32),
            "music" => {
                let s = self.music.as_ref().and_then(|m| m.GetSessions().ok()).into_iter().flatten().find(|s| s.SourceAppUserModelId().is_ok_and(|a| a == id));
                // A player that does not answer is not worth a message.
                if let Some(s) = s {
                    let _ = match m["what"].as_str().unwrap_or("") {
                        "next" => s.TrySkipNextAsync(),
                        "prev" => s.TrySkipPreviousAsync(),
                        _ => s.TryTogglePlayPauseAsync(),
                    }
                    .and_then(|a| a.join());
                }
                true
            }
            "join" => {
                let Some((w, n)) = self.wifi.as_ref().zip(self.nets.iter().find(|n| n.name == id)) else { return };
                match w.join(n, m["pass"].as_str()) {
                    Ok(fresh) => self.joining = Some(Joining { name: n.name.clone(), since: Instant::now(), fresh }),
                    Err(e) => self.says(e),
                }
                true
            }
            "leave" => {
                self.joining = None;
                self.wifi.iter().for_each(|w| w.leave());
                true
            }
            "forget" => self.wifi.as_ref().zip(self.nets.iter().find(|n| n.name == id && n.known)).is_some_and(|(w, n)| w.forget(&n.profile)),
            _ => true,
        };
        if !ok {
            self.says("Windows did not allow this.");
        }
        // Shown anew in any case, also if nothing came of it: the page has already moved its switch.
        self.said = Value::Null;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn heard() -> (Tell, Arc<std::sync::Mutex<Vec<Value>>>) {
        let all: Arc<std::sync::Mutex<Vec<Value>>> = Default::default();
        let a = all.clone();
        (Arc::new(move |v| a.lock().unwrap().push(v)), all)
    }

    #[test]
    fn a_logo_loses_its_empty_rim() {
        let mut p = image::RgbaImage::new(64, 64);
        assert_eq!(filled(&p), None);
        (20..40).for_each(|x| (25..35).for_each(|y| p.put_pixel(x, y, image::Rgba([1, 2, 3, 255]))));
        assert_eq!(filled(&p), Some((20, 20, 20)));
        p.put_pixel(63, 0, image::Rgba([1, 2, 3, 255]));
        assert_eq!(filled(&p).map(|f| f.2), Some(44));
    }

    /// Everything the panel shows, read from this PC. What is switched is only set to what it is.
    #[test]
    #[ignore]
    fn real_quick() {
        let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
        let (tell, all) = heard();
        let mut q = Quick::new(tell);
        for part in ["main", "main", "wifi", "bt", "sound", "power"] {
            let t = Instant::now();
            q.look(Some(part.into()));
            q.turn += 1;
            q.show();
            println!("{part}: {} ms", t.elapsed().as_millis());
        }
        let v = q.said.clone();
        let wifi = &v["wifi"];
        println!("wifi on {} named {} bars {}; bt {} with {}; air {}; quiet {}; captions {}; light {}", wifi["on"], wifi["name"].is_string(), wifi["bars"], v["bt"]["on"], v["bt"]["list"].as_array().map_or(0, |l| l.len()), v["air"], v["quiet"], v["captions"], v["light"]);
        println!("power {}", v["power"]);
        println!("music {} covers {} outs {} voices {}", v["music"].as_array().map_or(0, |l| l.len()), q.covers.len(), v["outs"].as_array().map_or(0, |l| l.len()), v["voices"].as_array().map_or(0, |l| l.len()));
        // Radios are on, so switching them on changes nothing, but shows that we may.
        for (what, now) in [("wifi", v["wifi"]["on"].as_bool()), ("bt", v["bt"]["on"].as_bool()), ("air", v["air"].as_bool())] {
            let before = all.lock().unwrap().len();
            if now == Some(what != "air") {
                q.act(&json!({ "do": what, "v": now }));
            }
            println!("{what}: refused {}", all.lock().unwrap()[before..].iter().any(|v| !v["quick_says"].is_null()));
        }
        let id = v["power"]["list"].as_array().unwrap().iter().find(|p| p["on"] == true).unwrap()["id"].as_str().unwrap().to_string();
        assert!(set_power(&id) && !set_power("nonsense"));
        assert_eq!(power(), v["power"]);
    }
}
