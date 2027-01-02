//! Settings, kept in `data/config.json` next to the program.
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::PathBuf;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ModeCfg {
    pub vals: HashMap<String, f32>,
    pub colors: Vec<String>,
}

/// Smallest and biggest size of everything in the window
pub const ZOOM: (f32, f32) = (0.5, 2.5);

/// How the window looks. It belongs to this PC, so no preset carries it.
#[derive(Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct UiCfg {
    pub theme: String,
    /// The theme a sync preset put over it, empty = none. See `outfit.rs`.
    pub worn: String,
    /// that one was changed by hand, and it is not decided yet what for
    pub tried: bool,
    pub day: bool,
    /// size of everything, 1 is 100 %
    pub zoom: f32,
    /// colors of the window before its page is there, and of its title bar
    pub back: String,
    pub bar: String,
    pub w: f64,
    pub h: f64,
    pub max: bool,
    /// what only the page needs: sizes of its parts, the user's own theme and the like
    pub more: serde_json::Map<String, serde_json::Value>,
}

impl Default for UiCfg {
    fn default() -> Self {
        UiCfg { theme: "trixie".into(), worn: String::new(), tried: false, day: false, zoom: 1.0, back: "#191237".into(), bar: "#4a3596".into(), w: 1280.0, h: 860.0, max: false, more: Default::default() }
    }
}

impl UiCfg {
    /// The theme that is to be seen.
    pub fn shown(&self) -> &str {
        if self.worn.is_empty() { &self.theme } else { &self.worn }
    }

    /// What the page sends when its look was changed.
    pub fn take(&mut self, v: &serde_json::Value) {
        for (to, key) in [(&mut self.theme, "theme"), (&mut self.back, "back"), (&mut self.bar, "bar")] {
            if let Some(s) = v[key].as_str() {
                *to = s.into();
            }
        }
        self.day = v["day"].as_bool().unwrap_or(self.day);
        if let Some(m) = v["more"].as_object() {
            self.more = m.clone();
        }
    }

    pub fn tidy(&mut self) {
        let d = UiCfg::default();
        let plain = |s: &str| !s.is_empty() && s.len() <= 24 && s.bytes().all(|b| b.is_ascii_alphanumeric());
        if !plain(&self.theme) {
            self.theme = d.theme;
        }
        if !plain(&self.worn) {
            (self.worn, self.tried) = (String::new(), false);
        }
        if rgb(&self.back).is_none() || rgb(&self.bar).is_none() {
            (self.back, self.bar) = (d.back, d.bar);
        }
        self.zoom = if self.zoom.is_finite() { self.zoom.clamp(ZOOM.0, ZOOM.1) } else { 1.0 };
        for (v, usual, least) in [(&mut self.w, d.w, 560.0), (&mut self.h, d.h, 440.0)] {
            *v = if v.is_finite() { v.clamp(least, 8000.0) } else { usual };
        }
        // A page gone wild must not fill the settings.
        if serde_json::to_string(&self.more).map_or(0, |s| s.len()) > 20_000 {
            self.more.clear();
        }
    }
}

/// "#rrggbb" as three numbers
pub fn rgb(s: &str) -> Option<[u8; 3]> {
    let h = s.strip_prefix('#').filter(|h| h.len() == 6 && h.is_ascii())?;
    let n = |i: usize| u8::from_str_radix(&h[i..i + 2], 16).ok();
    Some([n(0)?, n(2)?, n(4)?])
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    pub mode: String,
    pub on: bool,
    /// 0..100
    pub brightness: f32,
    pub modes: HashMap<String, ModeCfg>,
    pub favs: Vec<String>,
    /// one colour per lamp, in path order
    pub paint: Vec<String>,
    pub left: usize,
    pub top: usize,
    pub right: usize,
    pub bottom: usize,
    pub reverse: bool,
    pub wire: String,
    pub display: String,
    /// 0..100, how much darker dark colours get
    pub depth: f32,
    pub cal: [f32; 3],
    /// keep bright whites down for weak USB ports
    pub limit: bool,
    /// 0..100, how much every effect is smoothed against flicker
    pub calm: f32,
    /// soften hard flashes
    pub gentle: bool,
    pub lock_off: bool,
    pub hotkeys: bool,
    /// most colour segments sent in one frame
    pub max_segs: usize,
    pub side: crate::side::SideCfg,
    pub frost: crate::frost::FrostCfg,
    pub glow: crate::glow::GlowCfg,
    pub halo: crate::halo::HaloCfg,
    pub gear: crate::gear::GearCfg,
    pub keyboard: crate::keyboard::KeyboardCfg,
    pub sync: crate::presets::SyncCfg,
    /// IVY Bright: the brightness of the monitors themselves
    pub screen: crate::bright::ScreenCfg,
    pub volume: crate::scroll::VolumeCfg,
    /// what the lights listen to
    pub sound: crate::audio::SoundCfg,
    /// Taskbar Fix: a hidden taskbar opens sooner, comes and goes smoothly, without a jump
    pub taskbar: crate::taskbar::TaskbarCfg,
    /// IVY Touch: the phone in a window. Which phone it is stands elsewhere, see touch.rs
    pub touch: crate::touch::TouchCfg,
    /// IVY AI: the Claude app in this window. Nothing about chats or account is ever kept
    pub ai: crate::claude::AiCfg,
    /// personal sync presets
    pub mine: crate::mine::MineCfg,
    pub ui: UiCfg,
    /// shortcut that lays the side monitors' glow over the main monitor
    pub main_key: String,
    /// SyncLight's own start-with-Windows entry, kept so it can be put back
    pub old_start: Option<String>,
}

impl Default for Config {
    fn default() -> Self {
        Config {
            mode: "sync".into(),
            on: true,
            brightness: 100.0,
            modes: HashMap::new(),
            favs: vec![],
            paint: vec![],
            left: 15,
            top: 41,
            right: 15,
            bottom: 0,
            reverse: true,
            wire: "RGB".into(),
            display: String::new(),
            depth: 55.0,
            cal: [1.0; 3],
            limit: false,
            calm: 50.0,
            gentle: false,
            lock_off: true,
            hotkeys: false,
            max_segs: 254,
            side: Default::default(),
            frost: Default::default(),
            glow: Default::default(),
            halo: Default::default(),
            gear: Default::default(),
            keyboard: Default::default(),
            sync: Default::default(),
            screen: Default::default(),
            volume: Default::default(),
            sound: Default::default(),
            taskbar: Default::default(),
            touch: Default::default(),
            ai: Default::default(),
            mine: Default::default(),
            ui: Default::default(),
            main_key: "Alt+X".into(),
            old_start: None,
        }
    }
}

pub fn dir() -> PathBuf {
    let exe = std::env::current_exe().unwrap_or_default();
    exe.parent().map(|p| p.join("data")).unwrap_or_else(|| "data".into())
}

/// Lamps per side for the screen sizes SyncLight knows (its table for this strip).
pub fn lamps_for(inches: u64) -> Option<(usize, usize)> {
    match inches {
        24 => Some((26, 14)),
        27 => Some((31, 17)),
        32 => Some((37, 20)),
        34 => Some((41, 15)),
        _ => None,
    }
}

impl Config {
    pub fn load() -> Config {
        if let Ok(s) = std::fs::read_to_string(dir().join("config.json")) {
            match serde_json::from_str::<Config>(&s) {
                Ok(c) => return c.tidy(),
                // Never throw a broken file away, the paintings in it may be worth saving.
                Err(_) => {
                    let _ = std::fs::rename(dir().join("config.json"), dir().join("config.broken.json"));
                }
            }
        }
        let mut c = Config::default();
        if let Some(p) = std::env::var_os("APPDATA") {
            if let Ok(s) = std::fs::read_to_string(PathBuf::from(p).join("quiklight-desktop/config.json")) {
                c.take_over(&s);
            }
        }
        c.tidy()
    }

    /// Start from what was set up in SyncLight, so the strip fits right away.
    pub fn take_over(&mut self, json: &str) {
        let Ok(v) = serde_json::from_str::<serde_json::Value>(json) else { return };
        let Some(d) = v["devices"].as_array().and_then(|a| a.iter().find(|d| d["type"] == "hid" && d["productType"] == "light")) else { return };
        let total = d["lampsAmount"].as_u64().unwrap_or(0) as usize;
        let four = d["edgeNumber"].as_u64() == Some(4);
        if total > 0 {
            let (top, side) = match lamps_for(d["displaySize"].as_u64().unwrap_or(0)) {
                Some((t, s)) if t + 2 * s == total || (four && 2 * (t + s) == total) => (t, s),
                _ => {
                    let side = (total as f32 / if four { 2.0 * (1.0 + 1.78) } else { 1.78 + 2.0 }) as usize;
                    (if four { total / 2 - side } else { total - 2 * side }, side)
                }
            };
            (self.left, self.right, self.top) = (side, side, top);
            self.bottom = if four { total - top - 2 * side } else { 0 };
        }
        self.reverse = d["installationMethod"].as_u64() == Some(1);
        if let Some(w) = d["wireMap"].as_str() {
            self.wire = w.into();
        }
        if let Some(n) = d["displayId"].as_str() {
            self.display = n.into();
        }
        for (k, n) in ["r", "g", "b"].iter().enumerate() {
            self.cal[k] = d["colorCalibration"][n].as_f64().unwrap_or(255.0) as f32 / 255.0;
        }
        self.limit = v["isLightCompression"].as_u64().unwrap_or(1) == 1;
        if let Some(h) = d["hue"].as_str() {
            self.modes.entry("solid".into()).or_default().colors = vec![h.into()];
        }
    }

    pub fn tidy(mut self) -> Config {
        self.ui.tidy();
        if crate::modes::def(&self.mode).is_none() {
            self.mode = "sync".into();
        }
        for v in [&mut self.left, &mut self.top, &mut self.right, &mut self.bottom] {
            *v = (*v).min(120);
        }
        if self.left + self.top + self.right + self.bottom == 0 || self.lamps() > 254 {
            (self.left, self.top, self.right, self.bottom) = (15, 41, 15, 0);
        }
        self.brightness = self.brightness.clamp(1.0, 100.0);
        self.depth = self.depth.clamp(0.0, 100.0);
        self.calm = self.calm.clamp(0.0, 100.0);
        self.max_segs = self.max_segs.clamp(8, 254);
        self.cal = self.cal.map(|c| c.clamp(0.0, 1.0));
        for v in [&mut self.side.brightness, &mut self.side.vivid, &mut self.side.smooth, &mut self.side.spread] {
            *v = v.clamp(0.0, 100.0);
        }
        self.frost.tidy();
        self.glow.tidy();
        self.halo.tidy();
        self.gear.tidy();
        self.keyboard.tidy();
        self.touch.tidy();
        self.sound.tidy();

        self.taskbar.tidy();
        self.screen.level = self.screen.level.min(100);
        self.screen.own.retain(|k, v| (-100..=100).contains(v) && k.len() < 80);
        self.mine.tidy();
        self.sync.looks.values_mut().for_each(|k| k.tidy());
        // Settings a preset may no longer bring along.
        self.sync.tweaks.values_mut().for_each(|t| t.retain(|k, _| crate::presets::allowed(k) || k == crate::presets::SIDE_AUTO));
        // What the running preset has to give back: also the microphone, which no setting of a
        // preset can switch on.
        if let Some(b) = &mut self.sync.before {
            b.extra.retain(|k, _| crate::presets::allowed(k) || k == crate::presets::MIC);
        }
        self.favs.retain(|f| crate::modes::def(f).is_some());
        self
    }

    pub fn lamps(&self) -> usize {
        self.left + self.top + self.right + self.bottom
    }

    pub fn save(&self) -> std::io::Result<()> {
        let d = dir();
        std::fs::create_dir_all(&d)?;
        let tmp = d.join("config.new");
        std::fs::write(&tmp, serde_json::to_string_pretty(self)?)?;
        std::fs::rename(tmp, d.join("config.json"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn takes_over_synclight_settings() {
        let mut c = Config::default();
        c.take_over(r##"{"devices":[{"type":"hid","productType":"light","lampsAmount":71,"installationMethod":1,"edgeNumber":3,"displaySize":34,"wireMap":"GRB","displayId":"\\\\.\\DISPLAY1","hue":"#0300ff","colorCalibration":{"r":255,"g":128,"b":255}}],"isLightCompression":0}"##);
        assert_eq!((c.left, c.top, c.right, c.bottom), (15, 41, 15, 0));
        assert!(c.reverse && !c.limit && c.wire == "GRB" && c.display == r"\\.\DISPLAY1");
        assert!((c.cal[1] - 0.502).abs() < 0.01);
        // A size that is not in the table still adds up to the right number of lamps.
        let mut c = Config::default();
        c.take_over(r##"{"devices":[{"type":"hid","productType":"light","lampsAmount":60,"installationMethod":0,"edgeNumber":4,"displaySize":29}]}"##);
        assert_eq!(c.lamps(), 60);
        assert!(!c.reverse);
    }
    #[test]
    fn survives_nonsense() {
        let c: Config = serde_json::from_str(r#"{"mode":"gone","left":0,"top":0,"right":0,"bottom":0,"brightness":-4}"#).unwrap();
        let c = c.tidy();
        assert_eq!((c.mode.as_str(), c.lamps(), c.brightness), ("sync", 71, 1.0));
    }
}
