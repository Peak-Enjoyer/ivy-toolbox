//! The Start menu of the bar: every app of the PC, the pages of Windows' settings, what is used
//! most, folders and the power buttons. The page (`ui/bar/start.js`) draws it in the same glass.
//!
//! Looking up apps and pictures takes time, so a thread of its own does it. What is opened how
//! often stays in `data/bar/used.json` on this PC.
use super::apps::{self, Known};
use super::Pin;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::sync::{mpsc, Arc, Mutex};
use windows::core::PWSTR;
use windows::Win32::Foundation::*;
use windows::Win32::System::Com::*;
use windows::Win32::System::Power::SetSuspendState;
use windows::Win32::System::Shutdown::LockWorkStation;
use windows::Win32::UI::Shell::*;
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

unsafe fn taken(p: windows::core::Result<PWSTR>) -> Option<String> {
    let p = p.ok()?;
    let s = p.to_string().ok().filter(|s| !s.is_empty());
    CoTaskMemFree(Some(p.0 as *const _));
    s
}

/// Is this something one opens, and not a manual or an uninstaller that lies in the same list?
fn is_app(key: &str, name: &str) -> bool {
    let (k, n) = (key.to_lowercase(), name.to_lowercase());
    !["uninstall", "désinstaller", "readme", "release notes"].iter().any(|w| n.starts_with(w)) && ![".url", ".txt", ".html", ".htm", ".chm", ".pdf", ".rtf"].iter().any(|e| k.ends_with(e)) && !k.starts_with("http") && !k.contains("unins000")
}

/// Every app in the list Windows itself uses for its Start menu, by name.
pub fn installed() -> Vec<(String, String)> {
    let mut all = vec![];
    unsafe {
        let Ok(folder) = SHGetKnownFolderItem::<IShellItem>(&FOLDERID_AppsFolder, KF_FLAG_DEFAULT, None) else { return all };
        let Ok(list) = folder.BindToHandler::<_, IEnumShellItems>(None, &BHID_EnumItems) else { return all };
        loop {
            let (mut one, mut got) = ([None], 0);
            if list.Next(&mut one, Some(&mut got)).is_err() || got == 0 {
                break;
            }
            let Some(i) = one[0].take() else { break };
            if let (Some(k), Some(n)) = (taken(i.GetDisplayName(SIGDN_PARENTRELATIVEPARSING)), taken(i.GetDisplayName(SIGDN_NORMALDISPLAY))) {
                if is_app(&k, &n) {
                    all.push((k, n));
                }
            }
        }
    }
    all.sort_by_key(|a| a.1.to_lowercase());
    all.dedup_by(|a, b| a.1 == b.1);
    all
}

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
}

pub struct Clerk {
    ask: mpsc::Sender<Job>,
    done: Arc<Mutex<Vec<Value>>>,
}

impl Clerk {
    /// `message` is sent to `desk` when something is done.
    pub fn start(desk: isize, message: u32) -> Clerk {
        let (ask, jobs) = mpsc::channel::<Job>();
        let done: Arc<Mutex<Vec<Value>>> = Default::default();
        let d = done.clone();
        std::thread::Builder::new()
            .name("start menu".into())
            .spawn(move || unsafe {
                let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
                let mut known = Known::default();
                while let Ok(j) = jobs.recv() {
                    let out = match j {
                        Job::All => json!({ "all": installed() }),
                        // Small portions, so the first pictures are there quickly.
                        Job::Icons(keys, pins) => json!({ "pics": keys.iter().take(24).map(|k| (k.clone(), known.icon(k, &pins, &[], 96).into())).collect::<serde_json::Map<_, _>>() }),
                    };
                    d.lock().unwrap().push(out);
                    let _ = PostMessageW(Some(HWND(desk as *mut _)), message, WPARAM(0), LPARAM(0));
                }
            })
            .unwrap();
        Clerk { ask, done }
    }
    pub fn ask(&self, j: Job) {
        let _ = self.ask.send(j);
    }
    pub fn done(&self) -> Vec<Value> {
        std::mem::take(&mut self.done.lock().unwrap())
    }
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

/// Opens what the page names: an app, a pin, a page of the settings or a folder.
pub fn address(key: &str, pins: &[Pin]) -> Option<String> {
    if let Some(p) = pins.iter().find(|p| p.key == key) {
        return Some(p.open.clone());
    }
    if let Some(s) = SETTINGS.iter().find(|s| s.2 == key) {
        return Some(s.2.into());
    }
    if let Some(p) = PLACES.iter().find(|p| p.0 == key) {
        return Some(p.2.into());
    }
    // Only what is in the list of apps: a path or a web address is not.
    (!key.is_empty() && !key.contains("://") && !key.contains(":\\") && !key.starts_with("ms-")).then(|| format!("shell:AppsFolder\\{key}"))
}

pub fn open(address: String) {
    std::thread::spawn(move || {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        }
        apps::open(&address);
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn manuals_are_no_apps() {
        assert!(is_app("Microsoft.WindowsCalculator_8wekyb3d8bbwe!App", "Calculator") && is_app("{6D809377}\\Git\\git-bash.exe", "Git Bash"));
        assert!(!is_app("{6D809377}\\Git\\ReleaseNotes.html", "Git Release Notes") && !is_app("x", "Uninstall Something") && !is_app("https://a.b", "Website"));
    }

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
        assert_eq!(address("c:\\x.exe", &pins).as_deref(), Some("c:\\x.lnk"));
        assert_eq!(address("ms-settings:display", &[]).as_deref(), Some("ms-settings:display"));
        assert_eq!(address("downloads", &[]).as_deref(), Some("shell:Downloads"));
        assert_eq!(address("A.B!App", &[]).as_deref(), Some("shell:AppsFolder\\A.B!App"));
        for bad in ["", "https://evil.example", "c:\\windows\\cmd.exe", "ms-something:x"] {
            assert_eq!(address(bad, &pins), None, "{bad}");
        }
    }

    #[test]
    fn settings_stay_in_bounds() {
        let mut c: StartCfg = serde_json::from_str(r#"{"cols":99,"size":2,"style":"cube","fill":-3}"#).unwrap();
        c.tidy();
        assert_eq!((c.cols, c.size, c.style.as_str(), c.fill), (10.0, 28.0, "tiles", 0.0));
    }

    /// Only looks: `cargo test --lib -- --ignored --nocapture real_start`
    #[test]
    #[ignore]
    fn real_start() {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        }
        let t = std::time::Instant::now();
        let all = installed();
        println!("{} apps in {} ms", all.len(), t.elapsed().as_millis());
        let t = std::time::Instant::now();
        let mut k = Known::default();
        let without = all.iter().take(40).filter(|a| k.icon(&a.0, &[], &[], 96).is_empty()).count();
        println!("40 pictures in {} ms, {without} without one", t.elapsed().as_millis());
        assert!(all.len() > 10);
    }
}
