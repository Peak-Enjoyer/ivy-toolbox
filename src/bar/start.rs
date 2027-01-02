//! The Start menu of the bar: every app of the PC, the pages of Windows' settings, what is used
//! most, folders and the power buttons. The page (`ui/bar/start.js`) draws it in the same glass.
//!
//! Looking up apps and pictures takes time, so a thread of its own does it. What is opened how
//! often stays in `data/bar/used.json` on this PC.
use super::apps::Known;
use super::find::{self, Entry, Finder, Found};
use super::Pin;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};
use std::sync::{mpsc, Arc, Mutex};
use windows::Win32::Foundation::*;
use windows::Win32::System::Com::*;
use windows::Win32::System::Power::SetSuspendState;
use windows::Win32::System::Shutdown::LockWorkStation;
use windows::Win32::UI::WindowsAndMessaging::PostMessageW;

/// The ways it can be laid out.
pub const STYLES: [&str; 4] = ["tiles", "classic", "spot", "slim"];

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct StartCfg {
    /// Off: the button opens the Start menu of Windows.
    pub on: bool,
    pub style: String,
    /// The Windows key opens it, too.
    pub key: bool,
    /// in the middle of the monitor instead of above its button
    pub middle: bool,
    /// icons in a row, and how big they are in pixels
    pub cols: f32,
    pub size: f32,
    /// how much lies between the writing and what is behind: 0 is as clear as the bar, 100 is solid
    pub fill: f32,
    pub names: bool,
    pub used: bool,
    pub places: bool,
    pub power: bool,
    pub pins: Vec<Pin>,
    /// the pins of the bar were taken over once
    pub ready: bool,
}

impl Default for StartCfg {
    fn default() -> Self {
        StartCfg { on: true, key: true, style: "tiles".into(), middle: false, cols: 6.0, size: 44.0, fill: 58.0, names: true, used: true, places: true, power: true, pins: vec![], ready: false }
    }
}

impl StartCfg {
    pub fn tidy(&mut self) {
        let d = StartCfg::default();
        for (v, lo, hi, usual) in [(&mut self.cols, 3.0, 10.0, d.cols), (&mut self.size, 28.0, 72.0, d.size), (&mut self.fill, 0.0, 100.0, d.fill)] {
            *v = if v.is_finite() { v.clamp(lo, hi) } else { usual };
        }
        self.cols = self.cols.round();
        if !STYLES.contains(&self.style.as_str()) {
            self.style = d.style;
        }
        self.pins.retain(|p| !p.key.is_empty());
        self.pins.truncate(80);
    }
}

/// Pages of Windows' settings: name, other words for them, address.
pub const SETTINGS: [(&str, &str, &str); 30] = [
    ("Settings", "windows options control panel", "ms-settings:"),
    ("Display", "screen monitor resolution scale hdr", "ms-settings:display"),
    ("Night light", "blue warm evening", "ms-settings:nightlight"),
    ("Sound", "audio speaker volume microphone", "ms-settings:sound"),
    ("Volume mixer", "audio per app output", "ms-settings:apps-volume"),
    ("Notifications", "do not disturb banner", "ms-settings:notifications"),
    ("Power", "sleep energy battery", "ms-settings:powersleep"),
    ("Storage", "disk space drive clean", "ms-settings:storagesense"),
    ("Clipboard", "copy paste history", "ms-settings:clipboard"),
    ("About this PC", "system name version processor ram", "ms-settings:about"),
    ("Bluetooth and devices", "headphones pair", "ms-settings:bluetooth"),
    ("Printers and scanners", "print", "ms-settings:printers"),
    ("Mouse", "pointer speed scroll", "ms-settings:mousetouchpad"),
    ("Wi-Fi", "network wireless internet wlan", "ms-settings:network-wifi"),
    ("Network", "internet ethernet ip", "ms-settings:network"),
    ("VPN", "network private", "ms-settings:network-vpn"),
    ("Background", "wallpaper picture desktop", "ms-settings:personalization-background"),
    ("Colors", "accent dark light mode transparency", "ms-settings:colors"),
    ("Taskbar", "task bar hide", "ms-settings:taskbar"),
    ("Themes", "look style", "ms-settings:themes"),
    ("Installed apps", "uninstall remove programs", "ms-settings:appsfeatures"),
    ("Default apps", "browser open with", "ms-settings:defaultapps"),
    ("Startup apps", "autostart boot", "ms-settings:startupapps"),
    ("Your account", "user picture name", "ms-settings:yourinfo"),
    ("Sign-in options", "pin password hello", "ms-settings:signinoptions"),
    ("Date and time", "clock time zone", "ms-settings:dateandtime"),
    ("Language and region", "keyboard layout", "ms-settings:regionlanguage"),
    ("Game Mode", "gaming", "ms-settings:gaming-gamemode"),
    ("Graphics", "gpu card hags", "ms-settings:display-advancedgraphics"),
    ("Windows Update", "patch new version", "ms-settings:windowsupdate"),
];

/// Folders at the bottom: id, name, what Windows calls them.
pub const PLACES: [(&str, &str, &str); 5] = [("docs", "Documents", "shell:Personal"), ("downloads", "Downloads", "shell:Downloads"), ("pictures", "Pictures", "shell:My Pictures"), ("music", "Music", "shell:My Music"), ("settings", "Settings", "ms-settings:")];

// ---- what is used most

/// How often each app was opened. Every time counts less the longer it is ago.
#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Used(HashMap<String, (f32, String)>);

impl Used {
    fn file() -> std::path::PathBuf {
        super::dir().join("used.json")
    }
    pub fn load() -> Used {
        std::fs::read(Used::file()).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
    }
    pub fn save(&self) {
        let _ = std::fs::create_dir_all(super::dir());
        let _ = std::fs::write(Used::file(), serde_json::to_vec(self).unwrap_or_default());
    }
    pub fn count(&mut self, key: &str, name: &str) {
        self.0.values_mut().for_each(|v| v.0 *= 0.985);
        self.0.retain(|_, v| v.0 > 0.15);
        let v = self.0.entry(key.into()).or_insert((0.0, name.into()));
        v.0 += 1.0;
        if !name.is_empty() {
            v.1 = name.into();
        }
    }
    /// Keys that are written differently now.
    pub fn rename(&mut self, new: impl Fn(&str) -> Option<String>) {
        let old: Vec<(String, String)> = self.0.keys().filter_map(|k| new(k).filter(|n| n != k).map(|n| (k.clone(), n))).collect();
        for (k, n) in old {
            if let Some(v) = self.0.remove(&k) {
                self.0.entry(n).and_modify(|e| e.0 += v.0).or_insert(v);
            }
        }
    }
    pub fn forget(&mut self, key: &str) {
        self.0.remove(key);
    }
    /// The ones used most, as key and name.
    pub fn best(&self, n: usize) -> Vec<(String, String)> {
        let mut v: Vec<_> = self.0.iter().collect();
        v.sort_by(|a, b| b.1 .0.total_cmp(&a.1 .0).then(a.0.cmp(b.0)));
        v.into_iter().take(n).map(|(k, v)| (k.clone(), v.1.clone())).collect()
    }
}

// ---- the thread that looks things up

pub enum Job {
    /// every app
    All,
    /// pictures of these, with the pins that say where some of them lie
    Icons(Vec<String>, Vec<Pin>),
    /// what can be done with this one
    Offers(String, Vec<Pin>),
    /// files with these words in their name
    Files(String),
    /// uninstall this one: the user said yes
    Remove(String),
}

pub struct Clerk {
    tell: Arc<dyn Fn(Value) + Send + Sync>,
    ask: mpsc::Sender<Job>,
    seek: mpsc::Sender<String>,
    done: Arc<Mutex<Vec<Value>>>,
    /// every app that was found
    all: Arc<Mutex<Vec<Entry>>>,
    /// files that were shown lately: only these can be opened
    shown: Arc<Mutex<HashSet<String>>>,
}

impl Clerk {
    /// `message` is sent to `desk` when something is done.
    pub fn start(desk: isize, message: u32) -> Clerk {
        let (ask, jobs) = mpsc::channel::<Job>();
        let (seek, words) = mpsc::channel::<String>();
        let done: Arc<Mutex<Vec<Value>>> = Default::default();
        let all: Arc<Mutex<Vec<Entry>>> = Default::default();
        let shown: Arc<Mutex<HashSet<String>>> = Default::default();
        let tell = {
            let d = done.clone();
            move |v: Value| {
                d.lock().unwrap().push(v);
                let _ = unsafe { PostMessageW(Some(HWND(desk as *mut _)), message, WPARAM(0), LPARAM(0)) };
            }
        };
        let (a, t) = (all.clone(), tell.clone());
        std::thread::Builder::new()
            .name("start menu".into())
            .spawn(move || {
                let _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
                let mut known = Known::default();
                while let Ok(j) = jobs.recv() {
                    t(match j {
                        Job::All => {
                            let list = find::everything();
                            let v = json!({ "all": list.iter().map(|e| json!([e.key, e.name, e.words, e.quiet as u8])).collect::<Vec<_>>() });
                            *a.lock().unwrap() = list;
                            v
                        }
                        // Small portions, so the first pictures are there quickly.
                        Job::Icons(keys, pins) => {
                            let from: Vec<(String, String)> = { let all = a.lock().unwrap(); keys.iter().take(24).map(|k| (k.clone(), find::named(&all, k).map(|e| if e.pic.is_empty() { e.open.clone() } else { e.pic.clone() }).unwrap_or_default())).collect() };
                            json!({ "pics": from.into_iter().map(|(k, at)| { let p = known.icon_at(&k, &at, &pins, 96); (k, p.into()) }).collect::<serde_json::Map<_, _>>() })
                        }
                        _ => continue,
                    });
                }
            })
            .unwrap();
        let after = Arc::new(tell.clone());
        let s = shown.clone();
        std::thread::Builder::new()
            .name("files".into())
            .spawn(move || {
                let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
                let mut finder = Finder::default();
                loop {
                    let q = match words.recv_timeout(std::time::Duration::from_secs(120)) {
                        Ok(q) => q,
                        Err(mpsc::RecvTimeoutError::Timeout) => {
                            finder.rest();
                            // Nobody searches: sleep until somebody does.
                            match words.recv() {
                                Ok(q) => q,
                                Err(_) => break,
                            }
                        }
                        Err(_) => break,
                    };
                    // While it looked somebody typed on: only the last one counts.
                    let q = words.try_iter().last().unwrap_or(q);
                    let list: Vec<Found> = finder.find(&q, 16);
                    {
                        let mut s = s.lock().unwrap();
                        if s.len() > 600 {
                            s.clear();
                        }
                        s.extend(list.iter().map(|f| f.path.clone()));
                    }
                    tell(json!({ "files": { "q": q, "list": list.iter().map(|f| json!([f.path, f.path.rsplit('\\').next().unwrap_or(""), find::lies_in(&f.path), f.dir as u8])).collect::<Vec<_>>() } }));
                }
            })
            .unwrap();
        Clerk { tell: after, ask, seek, done, all, shown }
    }
    pub fn ask(&self, j: Job) {
        match j {
            Job::Files(q) => drop(self.seek.send(q)),
            // Not behind the pictures of a long list: somebody waits for this menu.
            Job::Offers(key, pins) => {
                let (e, t, s) = (self.entry(&key, &pins), self.tell.clone(), self.shown.clone());
                away(move || {
                    let o = e.map(|e| find::offers(&e)).unwrap_or(find::Offers { key, ..Default::default() });
                    s.lock().unwrap().extend(o.recent.iter().map(|r| r.0.clone()));
                    t(json!({ "offers": o }));
                });
            }
            // That can take long, and the menu goes on meanwhile.
            Job::Remove(key) => {
                let (e, t) = (self.entry(&key, &[]), self.tell.clone());
                away(move || {
                    let r = e.map(|e| find::remove(&e)).unwrap_or(Err("This app is not there any more.".into()));
                    t(json!({ "removed": { "key": key, "gone": r == Ok(true), "said": r.err().unwrap_or_default() } }));
                });
            }
            j => drop(self.ask.send(j)),
        }
    }
    pub fn done(&self) -> Vec<Value> {
        std::mem::take(&mut self.done.lock().unwrap())
    }
    /// What the page calls by this key.
    pub fn entry(&self, key: &str, pins: &[Pin]) -> Option<Entry> {
        entry(&self.all.lock().unwrap(), key, pins)
    }
    /// A file the page may open: one it was shown.
    pub fn file(&self, path: &str) -> Option<String> {
        self.shown.lock().unwrap().get(path).cloned()
    }
}

/// An app by its key. Pinned ones are known too while the list is not there yet, or when the
/// program is in no list at all.
fn entry(all: &[Entry], key: &str, pins: &[Pin]) -> Option<Entry> {
    find::named(all, key).cloned().or_else(|| {
        let p = pins.iter().find(|p| p.key == key)?;
        let file = if p.open.to_lowercase().ends_with(".exe") { p.open.clone() } else { String::new() };
        Some(Entry { key: p.key.clone(), name: p.name.clone(), open: p.open.clone(), file, ..Default::default() })
    })
}

/// The power buttons. The page asks twice before the last two.
pub fn power(what: &str) {
    let shutdown = |how: &str| {
        let _ = std::process::Command::new("shutdown.exe").args([how, "/t", "0"]).spawn();
    };
    match what {
        "lock" => {
            let _ = unsafe { LockWorkStation() };
        }
        "sleep" => {
            // It returns when the PC wakes up, so not in the thread of the window.
            std::thread::spawn(|| unsafe { SetSuspendState(false, false, false) });
        }
        "restart" => shutdown("/r"),
        "off" => shutdown("/s"),
        _ => {}
    }
}

/// Pages of the settings that the glass panels lead to, for what only Windows can do.
const PANEL_PAGES: [&str; 8] = ["ms-settings:", "ms-settings:network-wifi", "ms-settings:bluetooth", "ms-settings:sound", "ms-settings:powersleep", "ms-settings:notifications", "ms-settings:privacy-location", "ms-settings:dateandtime"];

/// Opens what the page names: an app, a pin, a page of the settings or a folder.
pub fn address(key: &str, pins: &[Pin], clerk: Option<&Clerk>) -> Option<String> {
    if let Some(p) = pins.iter().find(|p| p.key == key) {
        return Some(p.open.clone());
    }
    if let Some(s) = SETTINGS.iter().find(|s| s.2 == key) {
        return Some(s.2.into());
    }
    if PANEL_PAGES.contains(&key) {
        return Some(key.into());
    }
    if let Some(p) = PLACES.iter().find(|p| p.0 == key) {
        return Some(p.2.into());
    }
    if let Some(e) = clerk.and_then(|c| c.entry(key, &[])) {
        return Some(e.open);
    }
    // Only what is in the list of apps: a path or a web address is not.
    (!key.is_empty() && !key.contains("://") && !key.contains(":\\") && !key.starts_with("ms-")).then(|| format!("shell:AppsFolder\\{key}"))
}

/// Does something that may take a moment, away from the thread of the window.
pub fn away<T>(f: impl FnOnce() -> T + Send + 'static) {
    std::thread::spawn(move || {
        let _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
        f();
    });
}

pub fn open(address: String) {
    away(move || find::launch(&address, ""));
}

/// The other things the menu of an app can do. `what` is one of the words of the page.
pub fn act(e: Entry, what: &str) {
    match what {
        "admin" => away(move || find::launch(&e.open, "runas")),
        "window" => away(move || find::launch(&e.open, "opennewwindow")),
        "folder" => away(move || {
            if !find::reveal(&e.file) {
                find::launch(&e.place, "");
            }
        }),
        "settings" => drop(find::settings_page(&e.key).map(open)),
        "store" => drop(find::store_page(&e.key, false).map(open)),
        "review" => drop(find::store_page(&e.key, true).map(open)),
        _ => {}
    }
}

/// And with a file that was found.
pub fn file(path: String, what: &str) {
    match what {
        "open" => open(path),
        "with" => away(move || find::launch(&path, "openas")),
        "admin" => away(move || find::launch(&path, "runas")),
        "folder" => away(move || find::reveal(&path)),
        "props" => away(move || find::properties(&path)),
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_used_most_comes_first() {
        let mut u = Used::default();
        for _ in 0..3 {
            u.count("b", "B");
        }
        u.count("a", "A");
        assert_eq!(u.best(5).iter().map(|x| x.0.as_str()).collect::<Vec<_>>(), ["b", "a"]);
        // Long not used, something new passes it.
        for _ in 0..400 {
            u.count("c", "");
        }
        assert_eq!(u.best(5).len(), 1);
    }

    #[test]
    fn only_known_things_are_opened() {
        let pins = [Pin { key: "c:\\x.exe".into(), open: "c:\\x.lnk".into(), name: "X".into() }];
        assert_eq!(address("c:\\x.exe", &pins, None).as_deref(), Some("c:\\x.lnk"));
        assert_eq!(address("ms-settings:display", &[], None).as_deref(), Some("ms-settings:display"));
        assert_eq!(address("downloads", &[], None).as_deref(), Some("shell:Downloads"));
        assert_eq!(address("A.B!App", &[], None).as_deref(), Some("shell:AppsFolder\\A.B!App"));
        for bad in ["", "https://evil.example", "c:\\windows\\cmd.exe", "ms-something:x"] {
            assert_eq!(address(bad, &pins, None), None, "{bad}");
        }
    }

    #[test]
    fn settings_stay_in_bounds() {
        let mut c: StartCfg = serde_json::from_str(r#"{"cols":99,"size":2,"style":"cube","fill":-3}"#).unwrap();
        c.tidy();
        assert_eq!((c.cols, c.size, c.style.as_str(), c.fill), (10.0, 28.0, "tiles", 0.0));
    }
}
