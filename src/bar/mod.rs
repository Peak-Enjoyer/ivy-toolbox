//! The floating taskbar: glass that hangs above the bottom of the monitor and shows, bent and
//! softened, what is behind it. It is a program of its own (`src/bin/ivy_bar.rs`), so nothing
//! of IVY Toolbox goes down with it, and the reverse.
//!
//! `glass.rs` draws the glass, `view.rs` lays the page (`ui/bar`) over it in the same window,
//! `apps.rs` knows the programs. Here are the settings, the ready-made looks and the way
//! IVY Toolbox talks to it.
//!
//! The settings hold which programs are pinned, so they have a file of their own that Git
//! ignores: never put them into `config.json`, that file is public.
pub mod apps;
pub mod glass;
pub mod start;
pub mod view;

use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::*;
use windows::Win32::System::DataExchange::COPYDATASTRUCT;
use windows::Win32::UI::WindowsAndMessaging::*;

/// What the glass is made of.
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Glass {
    /// Real glass that bends what is behind it. Off: the acrylic of Windows.
    pub live: bool,
    /// all 0 to 100 unless it says something else
    pub blur: f32,
    /// colors of the left and the right end
    pub tint: String,
    pub tint2: String,
    /// how much of the color covers what is behind: 0 is clear, 100 lets nothing through
    pub solid: f32,
    /// strength of the colors behind it, 100 is as they are, up to 200
    pub vivid: f32,
    /// darker or lighter, -50 to 50
    pub light: f32,
    /// how far the edge bends the picture
    pub bend: f32,
    /// how wide that edge is, in pixels
    pub edge: f32,
    /// rainbow in the bent edge
    pub prism: f32,
    /// light on the rim
    pub rim: f32,
    /// a shining line around it, and its color
    pub neon: f32,
    pub neon_color: String,
    pub shade: f32,
    pub grain: f32,
    /// the two colors drift along the bar
    pub flow: f32,
}

impl Default for Glass {
    fn default() -> Self {
        Glass { live: true, blur: 14.0, tint: "#ffffff".into(), tint2: "#ffffff".into(), solid: 12.0, vivid: 125.0, light: 0.0, bend: 60.0, edge: 18.0, prism: 30.0, rim: 70.0, neon: 0.0, neon_color: "#ffffff".into(), shade: 45.0, grain: 0.0, flow: 0.0 }
    }
}

/// How the bar is built.
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Shape {
    /// height in pixels, before scaling
    pub tall: f32,
    /// 0 is square, 100 a pill
    pub round: f32,
    /// as long as the monitor instead of as long as needed
    pub wide: bool,
    /// three drops instead of one piece
    pub split: bool,
    /// how much bigger the icons get under the pointer
    pub grow: f32,
    /// only the icons: no search, no volume, no date
    pub slim: bool,
    /// size of the icons, room between them and at the ends of the bar, in pixels
    pub icon: f32,
    pub space: f32,
    pub ends: f32,
    /// size of the mark under open programs, 0 is none
    pub dots: f32,
    /// size of the clock in percent
    pub clock: f32,
}

impl Default for Shape {
    fn default() -> Self {
        Shape { tall: 58.0, round: 100.0, wide: false, split: false, grow: 45.0, slim: false, icon: 38.0, space: 12.0, ends: 8.0, dots: 3.0, clock: 100.0 }
    }
}

/// A ready-made look.
#[derive(Clone, Serialize)]
pub struct Preset {
    pub id: &'static str,
    pub name: &'static str,
    pub about: &'static str,
    pub glass: Glass,
    pub shape: Shape,
}

/// All of them float and let something through; how much can be changed afterwards.
pub fn presets() -> Vec<Preset> {
    let g = Glass::default;
    let s = Shape::default;
    let both = |c: &str| (c.to_string(), c.to_string());
    let p = |id, name, about, glass, shape| Preset { id, name, about, glass, shape };
    vec![
        p("liquid", "Liquid Glass", "Clear glass that bends what is behind it", g(), s()),
        p("crystal", "Crystal", "Nearly invisible, with a rainbow in its edge", Glass { blur: 5.0, solid: 8.0, bend: 90.0, edge: 24.0, prism: 85.0, rim: 95.0, vivid: 115.0, ..g() }, Shape { tall: 62.0, icon: 41.0, ..s() }),
        p("frost", "Frosted", "Milky and soft, like a cold window", Glass { blur: 62.0, solid: 30.0, tint: "#f4f8ff".into(), tint2: "#e4ecfb".into(), bend: 30.0, edge: 14.0, prism: 8.0, rim: 60.0, grain: 22.0, ..g() }, s()),
        p("smoke", "Smoked Glass", "Dark glass, good above bright pictures", Glass { blur: 34.0, solid: 52.0, tint: "#101218".into(), tint2: "#191c26".into(), bend: 45.0, prism: 16.0, rim: 50.0, vivid: 140.0, shade: 60.0, ..g() }, s()),
        p("acrylic", "Acrylic", "The blur of Windows itself, lightest on the PC", { let (tint, tint2) = both("#20222c"); Glass { live: false, blur: 60.0, solid: 46.0, tint, tint2, bend: 0.0, prism: 0.0, rim: 38.0, grain: 18.0, ..g() } }, Shape { round: 42.0, grow: 0.0, ..s() }),
        p("drops", "Three Drops", "Three pieces that flow into each other", Glass { blur: 18.0, solid: 16.0, bend: 75.0, edge: 20.0, prism: 40.0, rim: 85.0, ..g() }, Shape { split: true, ..s() }),
        p("magic", "Magic", "Night violet and sky blue, like a cape with stars", Glass { blur: 30.0, solid: 44.0, tint: "#4a3596".into(), tint2: "#2f7fb8".into(), bend: 60.0, prism: 35.0, rim: 75.0, vivid: 140.0, flow: 30.0, ..g() }, s()),
        p("ivy", "Ivy", "Green glass, as if leaves grew behind it", Glass { blur: 26.0, solid: 38.0, tint: "#0f5b3c".into(), tint2: "#3d8f4f".into(), bend: 55.0, prism: 18.0, rim: 65.0, vivid: 130.0, ..g() }, s()),
        p("blossom", "Blossom", "Warm pink and peach", Glass { blur: 30.0, solid: 36.0, tint: "#ff9ec4".into(), tint2: "#ffd0a6".into(), bend: 55.0, prism: 25.0, rim: 80.0, light: 4.0, ..g() }, s()),
        p("aurora", "Aurora", "Green and violet light that drifts slowly", Glass { blur: 46.0, solid: 50.0, tint: "#15b58a".into(), tint2: "#7a3ff2".into(), bend: 50.0, prism: 30.0, rim: 60.0, vivid: 150.0, flow: 100.0, ..g() }, s()),
        p("neon", "Neon Edge", "Black glass with a shining line around it", Glass { blur: 30.0, solid: 64.0, tint: "#07070d".into(), tint2: "#0c0a18".into(), bend: 35.0, prism: 10.0, rim: 20.0, neon: 80.0, neon_color: "#4fd8ff".into(), ..g() }, Shape { round: 60.0, ..s() }),
        p("pebble", "Pebble", "Small and thick, only the icons", Glass { blur: 12.0, solid: 14.0, bend: 100.0, edge: 28.0, prism: 45.0, rim: 100.0, shade: 60.0, ..g() }, Shape { tall: 52.0, icon: 34.0, grow: 70.0, slim: true, ..s() }),
        p("shelf", "Glass Shelf", "From one side of the monitor to the other", Glass { blur: 24.0, solid: 20.0, bend: 50.0, edge: 14.0, rim: 65.0, ..g() }, Shape { tall: 52.0, icon: 34.0, round: 50.0, wide: true, grow: 20.0, ..s() }),
    ]
}

/// A program that is always in the bar.
#[derive(Clone, PartialEq, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Pin {
    /// what Windows calls the program, or the path of its file
    pub key: String,
    /// what is opened: a link, a file or an app
    pub open: String,
    pub name: String,
}

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct BarCfg {
    /// starts together with IVY Toolbox
    pub on: bool,
    pub preset: String,
    pub glass: Glass,
    pub shape: Shape,
    /// a bar on every monitor, not only on the main one
    pub everywhere: bool,
    /// "never", "overlap" or "always"
    pub hide: String,
    /// So close to the bottom of the monitor the pointer brings a hidden bar up, in pixels.
    pub reach: f32,
    /// So high above the bottom it floats, in pixels.
    pub gap: f32,
    /// how quickly it comes and goes, 0 to 100
    pub pace: f32,
    /// so long it stays after the pointer left it, in milliseconds
    pub linger: f32,
    pub start: start::StartCfg,
    /// Can be seen in screenshots. Real glass has to look past itself, so it cannot then.
    pub shots: bool,
    pub pins: Vec<Pin>,
    /// the pins of the Windows taskbar were taken over once
    pub asked: bool,
}

impl Default for BarCfg {
    fn default() -> Self {
        BarCfg { on: false, preset: "liquid".into(), glass: Glass::default(), shape: Shape::default(), everywhere: true, hide: "always".into(), reach: 44.0, gap: 64.0, pace: 50.0, linger: 400.0, start: Default::default(), shots: false, pins: vec![], asked: false }
    }
}

impl BarCfg {
    pub fn tidy(mut self) -> BarCfg {
        let d = Glass::default();
        let g = &mut self.glass;
        for (v, lo, hi, usual) in [(&mut g.blur, 0.0, 100.0, d.blur), (&mut g.solid, 0.0, 100.0, d.solid), (&mut g.vivid, 0.0, 200.0, d.vivid), (&mut g.light, -50.0, 50.0, d.light), (&mut g.bend, 0.0, 100.0, d.bend), (&mut g.edge, 4.0, 40.0, d.edge), (&mut g.prism, 0.0, 100.0, d.prism), (&mut g.rim, 0.0, 100.0, d.rim), (&mut g.neon, 0.0, 100.0, d.neon), (&mut g.shade, 0.0, 100.0, d.shade), (&mut g.grain, 0.0, 100.0, d.grain), (&mut g.flow, 0.0, 100.0, d.flow), (&mut self.shape.tall, 40.0, 88.0, 58.0), (&mut self.shape.round, 0.0, 100.0, 100.0), (&mut self.shape.grow, 0.0, 100.0, 45.0), (&mut self.shape.icon, 16.0, 80.0, 38.0), (&mut self.shape.space, 0.0, 40.0, 12.0), (&mut self.shape.ends, 0.0, 40.0, 8.0), (&mut self.shape.dots, 0.0, 8.0, 3.0), (&mut self.shape.clock, 60.0, 160.0, 100.0), (&mut self.reach, 2.0, 200.0, 44.0), (&mut self.gap, 0.0, 160.0, 64.0), (&mut self.pace, 0.0, 100.0, 50.0), (&mut self.linger, 0.0, 3000.0, 400.0)] {
            *v = if v.is_finite() { v.clamp(lo, hi) } else { usual };
        }
        for c in [&mut g.tint, &mut g.tint2, &mut g.neon_color] {
            if crate::config::rgb(c).is_none() {
                *c = "#ffffff".into();
            }
        }
        if !["never", "overlap", "always"].contains(&self.hide.as_str()) {
            self.hide = "always".into();
        }
        self.start.tidy();
        self.pins.retain(|p| !p.key.is_empty());
        self.pins.truncate(60);
        self
    }

    /// Puts a ready-made look on. False if there is no such look.
    pub fn wear(&mut self, id: &str) -> bool {
        let Some(p) = presets().into_iter().find(|p| p.id == id) else { return false };
        (self.preset, self.glass, self.shape) = (id.into(), p.glass, p.shape);
        true
    }

    /// Changes one setting by its place, such as "/glass/blur". Only what is there already can
    /// be changed, and only to something of the same kind.
    pub fn set(&mut self, at: &str, v: &serde_json::Value) -> bool {
        let allowed = at.starts_with("/glass/") || at.starts_with("/shape/") || at.starts_with("/start/") && at != "/start/pins" || ["/everywhere", "/hide", "/shots", "/on", "/reach", "/gap", "/pace", "/linger"].contains(&at);
        let Ok(mut all) = serde_json::to_value(&*self) else { return false };
        let Some(old) = all.pointer_mut(at).filter(|_| allowed) else { return false };
        if std::mem::discriminant(old) != std::mem::discriminant(v) {
            return false;
        }
        *old = v.clone();
        let Ok(new) = serde_json::from_value::<BarCfg>(all) else { return false };
        *self = new.tidy();
        true
    }

    pub fn load() -> BarCfg {
        let Ok(s) = std::fs::read_to_string(file()) else { return BarCfg::default() };
        match serde_json::from_str::<BarCfg>(&s) {
            Ok(c) => c.tidy(),
            // A broken file is kept, the pins in it may be worth saving.
            Err(_) => {
                let _ = std::fs::rename(file(), dir().join("bar.broken.json"));
                BarCfg::default()
            }
        }
    }

    pub fn save(&self) -> std::io::Result<()> {
        std::fs::create_dir_all(dir())?;
        let new = dir().join("bar.new");
        std::fs::write(&new, serde_json::to_string_pretty(self)?)?;
        std::fs::rename(new, file())
    }
}

pub fn dir() -> PathBuf {
    crate::config::dir().join("bar")
}
fn file() -> PathBuf {
    dir().join("bar.json")
}

// ---- the way in, for IVY Toolbox and for a second start of the program

/// Its hidden window that takes orders. A bar started for tests has another name (`IVY_BAR_TEST`),
/// so it never gives orders to the one that is in use, and both can run.
pub fn desk_name() -> PCWSTR {
    if std::env::var_os("IVY_BAR_TEST").is_some() { w!("IvyBarDeskTest") } else { w!("IvyBarDesk") }
}
pub const EXE: &str = "IVY Bar.exe";
const MARK: usize = 0x4956_5942;

pub fn desk() -> Option<HWND> {
    unsafe { FindWindowW(desk_name(), None).ok().filter(|h| !h.is_invalid()) }
}

/// Hands an order to the running bar. False if none runs or it does not answer.
pub fn tell(order: &serde_json::Value) -> bool {
    let Some(h) = desk() else { return false };
    let s = order.to_string();
    let d = COPYDATASTRUCT { dwData: MARK, cbData: s.len() as u32, lpData: s.as_ptr() as *mut _ };
    unsafe { SendMessageTimeoutW(h, WM_COPYDATA, WPARAM(0), LPARAM(&d as *const _ as isize), SMTO_ABORTIFHUNG, 800, None).0 != 0 }
}

/// What came in through `tell`.
///
/// # Safety
/// `lp` has to be that of a WM_COPYDATA message.
pub unsafe fn told(lp: LPARAM) -> Option<serde_json::Value> {
    let d = (lp.0 as *const COPYDATASTRUCT).as_ref().filter(|d| d.dwData == MARK && d.cbData < 1 << 20 && !d.lpData.is_null())?;
    serde_json::from_slice(std::slice::from_raw_parts(d.lpData as *const u8, d.cbData as usize)).ok()
}

/// Starts the bar next to this program, unless it runs already.
pub fn start() -> std::io::Result<()> {
    if desk().is_some() {
        return Ok(());
    }
    let exe = std::env::current_exe()?.with_file_name(EXE);
    std::process::Command::new(exe).spawn().map(|_| ())
}

pub fn stop() {
    tell(&serde_json::json!({ "cmd": "quit" }));
}

/// Changes the settings from outside, whether the bar runs or not.
pub fn change(f: impl FnOnce(&mut BarCfg)) {
    let mut c = BarCfg::load();
    f(&mut c);
    if c.save().is_ok() {
        tell(&serde_json::json!({ "cmd": "reload" }));
    }
}

/// The switch in IVY Toolbox.
pub fn turn(on: bool) -> std::io::Result<()> {
    change(|c| c.on = on);
    if on {
        return start();
    }
    stop();
    Ok(())
}

/// What the page of IVY Toolbox has to know.
pub fn about() -> serde_json::Value {
    let there = std::env::current_exe().is_ok_and(|e| e.with_file_name(EXE).exists());
    serde_json::json!({ "there": there, "runs": desk().is_some(), "cfg": BarCfg::load(), "presets": presets() })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn every_look_is_whole() {
        let all = presets();
        let mut ids: Vec<_> = all.iter().map(|p| p.id).collect();
        ids.sort();
        ids.dedup();
        assert!(ids.len() == all.len() && all.len() >= 10);
        for p in all {
            let mut c = BarCfg::default();
            assert!(c.wear(p.id));
            // Nothing in it is out of range, or tidying would change it.
            assert_eq!(c.clone().tidy(), c, "{}", p.id);
            assert!(p.glass.solid < 70.0, "{} lets nothing through", p.id);
        }
        assert!(!BarCfg::default().wear("nothing"));
    }

    #[test]
    fn settings_change_one_at_a_time() {
        let mut c = BarCfg::default();
        assert!(c.set("/glass/blur", &json!(40.0)) && c.glass.blur == 40.0);
        assert!(c.set("/glass/blur", &json!(900)) && c.glass.blur == 100.0);
        assert!(c.set("/glass/tint", &json!("#102030")) && c.glass.tint == "#102030");
        assert!(c.set("/glass/tint", &json!("red")) && c.glass.tint == "#ffffff");
        assert!(c.set("/hide", &json!("sideways")) && c.hide == "always");
        assert!(c.set("/reach", &json!(120)) && c.reach == 120.0 && c.set("/gap", &json!(-9)) && c.gap == 0.0);
        assert!(c.set("/start/style", &json!("slim")) && c.start.style == "slim" && c.set("/start/cols", &json!(7)) && c.start.cols == 7.0);
        assert!(!c.set("/start/pins", &json!([])));
        // Not what it is, not there, or none of the page's business.
        assert!(!c.set("/glass/blur", &json!("much")) && !c.set("/glass/nothing", &json!(1)) && !c.set("/pins", &json!([])));
    }

    #[test]
    fn nonsense_is_put_right() {
        let c: BarCfg = serde_json::from_str(r#"{"glass":{"solid":-5,"edge":4000},"shape":{"tall":1},"pins":[{"key":""},{"key":"a"}]}"#).unwrap();
        let c = c.tidy();
        assert_eq!((c.glass.solid, c.glass.edge, c.shape.tall, c.pins.len()), (0.0, 40.0, 40.0, 1));
    }
}
