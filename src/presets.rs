//! Sync presets: one click sets the light strip, the PC's lights and the cooler screen to
//! go together. The strip's effect runs on across the PC (IVY Glow's "strip and PC as
//! one"), and the cooler shows a loop that goes with it, or the screen itself.
use crate::config::Config;
use crate::engine::Shared;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::sync::atomic::Ordering::Relaxed;

#[derive(Serialize)]
pub struct Preset {
    pub id: &'static str,
    pub name: &'static str,
    pub about: &'static str,
    /// the light effect, on the strip and across the PC
    pub mode: &'static str,
    /// what IVY Frost plays: one of its loops, or the live screen
    pub cooler: &'static str,
    /// sudden light (lightning, bursts, beats) also flashes the cooler screen
    pub flash: bool,
    /// the side monitors glow along
    pub side: bool,
    /// a palette of its own for that effect; empty = the usual one
    pub colors: &'static [&'static str],
}

macro_rules! presets {
    ($($id:literal, $name:literal, $mode:literal, $cooler:expr, $flash:literal, $side:literal, [$($color:literal),*], $about:literal;)*) => {
        &[$(Preset { id: $id, name: $name, mode: $mode, cooler: $cooler, flash: $flash, side: $side, colors: &[$($color),*], about: $about }),*]
    };
}

pub const PRESETS: &[Preset] = presets![
    "screen", "Screen Ambience", "sync", crate::frost::SCREEN_ITEM, false, true, [], "The colors of your screen on the strip, the PC, the cooler and the side monitors.";
    "load", "PC Load & Heat", "load", crate::frost::LOAD_ITEM, false, false, [], "One reading, such as processor temperature, on the strip, the PC and the cooler at once.";
    "storm", "Thunderstorm", "storm", "ivy:ripples", true, false, [], "Dark clouds, and lightning that hits the strip, the PC and the cooler at once.";
    "rain", "Rainy Night", "rain", "ivy:ripples", false, false, [], "Drops running down, and rings on water on the cooler.";
    "fire", "Fireplace", "fire", "ivy:fire", false, false, [], "Warm flames everywhere.";
    "snow", "Snowfall", "snow", "ivy:snow", false, false, [], "Flakes drifting down and settling.";
    "aurora", "Northern Lights", "aurora", "ivy:aurora", false, false, [], "Slow curtains of green and violet.";
    "ocean", "Ocean", "ocean", "ivy:water", false, false, [], "Rolling waves and sunlit water.";
    "galaxy", "Galaxy", "galaxy", "ivy:galaxy", false, false, [], "Deep clouds of color drifting through space.";
    "lava", "Lava Lamp", "lava", "ivy:lava", false, false, [], "Slow blobs that rise, sink and melt together.";
    "ivy", "Ivy & Butterflies", "ivy", "ivy:ivy", false, false, [], "Vines and butterflies.";
    "fireworks", "Fireworks", "fireworks", "ivy:kaleido", true, false, [], "Rockets and bursts; the cooler lights up with every one.";
    "party", "Party", "dance", "ivy:pulse", true, false, [], "Colors that jump with your music.";
    "spin", "Spin", "spin", crate::frost::SPIN_ITEM, false, false, [], "One light in your color, turning in every fan, on the cooler and round the screen.";
    "stars", "Starry Night", "stars", "ivy:orbits", false, false, [], "Twinkling stars, now and then a shooting one.";
    "fireflies", "Firefly Night", "fireflies", "ivy:claude-ivy", false, false, [], "A few soft lights wandering between the leaves.";
    "warp", "Hyperspace", "comet", "ivy:warp", false, false, ["#ffffff", "#8fc0ff", "#2f6bff"], "White and blue streaks shooting past.";
    "hole", "Black Hole", "galaxy", "ivy:blackhole", false, false, ["#0a0002", "#ff5a00", "#ffb347", "#5a1200"], "Glowing orange dust circling the dark.";
    "ice", "Deep Freeze", "aurora", "ivy:frost", false, false, ["#dff8ff", "#6fd8ff", "#2f7bff", "#b9ecff"], "Pale blue light moving slowly through ice.";
    "code", "Code Rain", "rain", "ivy:code", false, false, ["#00ff66", "#00a844", "#b6ffce"], "Green drops running down like lines of code.";
    "reactor", "Reactor", "breathe", "ivy:reactor", false, false, ["#00e5ff", "#0057ff"], "A blue core that breathes.";
    "neon", "Neon City", "neon", "ivy:synth", false, false, [], "Pink and blue signs with a bad connection.";
    "sunset", "Sunset", "drift", "ivy:liquid", false, false, ["#ff6a2b", "#c0136e"], "Orange and pink melting into each other.";
    "rainbow", "Rainbow", "rainbow", "ivy:tunnel", false, false, [], "All the colors, going round everything.";
    "heart", "Heartbeat", "heart", "ivy:pulse", true, false, [], "Two red beats and a pause, felt everywhere.";
    "sound", "Sound Mountains", "eq", "ivy:ridges", false, false, [], "Your music as colored towers: bass below, treble on top.";
    "mic", "Sound Mountains Mic", "eq", "ivy:ridges", false, false, [], "The same with your microphone: your voice, an instrument, music in the room.";
];

/// How things were before a preset was chosen.
#[derive(Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Before {
    pub mode: String,
    pub on: bool,
    pub glow_on: bool,
    pub together: bool,
    pub cooler_on: bool,
    pub cooler_item: String,
    pub side_dismissed: bool,
    /// what the preset's own settings replaced
    pub extra: Tweaks,

    /// the personal preset that was in use
    pub mine: Option<usize>,
}

/// Settings a preset brings along, each named by where it sits in the settings file
/// ("/side/style"). Whether the side monitors are on is not among them, see `side_along`.
pub type Tweaks = BTreeMap<String, Value>;

#[derive(Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SyncCfg {
    /// the preset chosen last, empty = none
    pub preset: String,
    pub before: Option<Before>,
    /// what was changed for each preset in its own settings
    pub tweaks: BTreeMap<String, Tweaks>,
    /// The window and the taskbar keep their own look, whatever preset runs.
    pub own_look: bool,
    /// what the user chose for presets instead of the suggested look, see `outfit.rs`
    pub looks: BTreeMap<String, crate::outfit::Choice>,
}

impl SyncCfg {
    /// When it is first used, the one for the microphone is a copy of Sound Mountains as the
    /// user has set it. It goes its own way from there.
    fn copy_for(&mut self, id: &str) {
        if id == "mic" && !self.tweaks.contains_key("mic") {
            if let Some(t) = self.tweaks.get("sound").cloned() {
                self.tweaks.insert("mic".into(), t);
            }
        }
    }
}

/// The lights listen to the microphone: only while its preset runs, or a personal one that was
/// made from it. Whatever else listens to music never hears it.
pub fn hears_mic(c: &Config) -> bool {
    c.sound.mic && c.glow.before.is_none() && active(c).map_or(c.mine.at.is_some(), |p| p.id == "mic")
}

/// The preset that is running: still chosen, and the lights still doing what it set.
pub fn active(c: &Config) -> Option<&'static Preset> {
    PRESETS.iter().find(|p| p.id == c.sync.preset && c.mode == p.mode && c.on && c.glow.together)
}

/// How the side monitors look while everything shows the screen: out of the game, unless
/// Screen Ambience's own settings say otherwise. Never what happened to be on before.
pub fn screen_style(c: &Config) -> String {
    c.sync.tweaks.get("screen").and_then(|t| t.get("/side/style")).and_then(Value::as_str).unwrap_or("flow").into()
}

/// The preset's effect takes its light from the music and its colors from the screen.
fn mixes(c: &Config, p: &Preset, own: Option<&Tweaks>) -> bool {
    match own.and_then(|o| o.get(&format!("/modes/{}", p.mode))) {
        Some(v) => serde_json::from_value(v.clone()).is_ok_and(|m| crate::modes::mixes(p.mode, &m)),
        None => c.modes.get(p.mode).is_some_and(|m| crate::modes::mixes(p.mode, m)),
    }
}

/// Then the loop of the preset on the cooler takes the colors of the screen, too. Not a
/// picture the user chose instead of it.
pub fn dyes_cooler(c: &Config) -> bool {
    active(c).is_some_and(|p| p.cooler == c.frost.item && p.cooler.starts_with("ivy:") && mixes(c, p, None))
}

/// Whether the running preset has the side monitors on; `None` = no preset runs. Only Screen Ambience
/// does. With every other one they are off until their shortcut is pressed, and that is not remembered.
pub fn side_along(c: &Config) -> Option<bool> {
    active(c).map(|p| p.side && screen_side(c))
}

/// A setting of Screen Ambience alone: the side monitors come on with it. On unless it was switched off
/// in its settings. ("/side_on" of older versions was written by the shortcut, too, and counts no more.)
pub const SIDE_AUTO: &str = "/side_auto";

pub fn screen_side(c: &Config) -> bool {
    c.sync.tweaks.get("screen").and_then(|t| t.get(SIDE_AUTO)).and_then(Value::as_bool).unwrap_or(true)
}

/// What Screen Ambience lends to a preset that mixes with it, so both show the same colors.
const LENT: [&str; 9] = [
    "/modes/sync", "/side/vivid", "/side/smooth", "/side/spread", "/frost/screen_look",
    "/glow/ambience/look", "/glow/ambience/spread", "/glow/ambience/vivid", "/glow/ambience/smooth",
];

/// Whether the lights listen to the microphone. Only the preset for it sets this, and it is not
/// among its settings, so nothing else can bring it along.
pub const MIC: &str = "/sound/mic";

/// What a preset may bring along: how things look, nothing about the hardware.
pub fn allowed(key: &str) -> bool {
    const KEYS: &[&str] = &[
        "/brightness", "/side/style", "/side/vivid", "/side/smooth", "/side/spread",
        "/frost/on", "/frost/item", "/frost/brightness", "/frost/screen_look", "/frost/calm",
        "/glow/on", "/glow/bright", "/glow/flip", "/glow/ambience/look", "/glow/ambience/spread", "/glow/ambience/vivid", "/glow/ambience/smooth",
        "/glow/load/look", "/glow/load/all", "/glow/load/shows", "/glow/gauge/vals", "/glow/gauge/colors",
        "/screen/level", "/gear/mouse_light", "/keyboard/light",
    ];
    KEYS.contains(&key) || key.strip_prefix("/modes/").is_some_and(|m| crate::modes::def(m).is_some())
}

/// The number of a reading among the gauges of "PC Load & Heat" on the strip.
fn gauge_of(reading: &str) -> Option<u8> {
    ["cpu", "cpu_temp", "", "gpu", "gpu_temp", "", "mem", "vram", "vram_temp"].iter().position(|r| !r.is_empty() && *r == reading).map(|k| k as u8)
}

/// PC Load & Heat as a sync preset: one reading on both sides of the strip, on every PC
/// part and on the cooler, all in the strip's colors and temperature limits.
fn one_reading(c: &Config, own: &mut Tweaks) {
    own.entry("/glow/gauge/vals".into()).or_insert_with(|| json!({}));
    own.entry("/glow/gauge/colors".into()).or_insert_with(|| json!([]));
    let all = own.get("/glow/load/all").and_then(Value::as_str).unwrap_or(&c.glow.load.all);
    let Some(k) = gauge_of(all) else { return };
    let mut fx = own.get("/modes/load").cloned().unwrap_or_else(|| serde_json::to_value(c.modes.get("load").cloned().unwrap_or_default()).unwrap_or_default());
    for side in ["left", "right"] {
        fx["vals"][side] = json!(k);
    }
    fx["vals"]["heat"] = json!(1);
    own.insert("/modes/load".into(), fx);
}

/// Writes one setting by its place and hands back what was there.
pub(crate) fn write(c: &mut Config, key: &str, v: &Value) -> Value {
    let (Ok(mut all), Some((parent, name))) = (serde_json::to_value(&*c), key.rsplit_once('/')) else { return Value::Null };
    let Some(map) = all.pointer_mut(parent).and_then(Value::as_object_mut) else { return Value::Null };
    let old = map.get(name).cloned().unwrap_or(Value::Null);
    // An effect nobody has tuned has no entry at all.
    if v.is_null() && parent == "/modes" {
        map.remove(name);
    } else {
        map.insert(name.into(), v.clone());
    }
    // A value that does not fit is left out.
    if let Ok(n) = serde_json::from_value::<Config>(all) {
        *c = n.tidy();
    }
    old
}

/// Takes back the running preset's own settings.
fn release(c: &mut Config) {
    let extra = c.sync.before.as_mut().map(|b| std::mem::take(&mut b.extra)).unwrap_or_default();
    for (key, old) in extra {
        write(c, &key, &old);
    }
}

pub fn side(sh: &Shared, on: bool) {
    sh.side_called.store(on, Relaxed);
    sh.side_dismissed.store(!on, Relaxed);
}

pub fn apply(sh: &Shared, id: &str) {
    let Some(p) = PRESETS.iter().find(|p| p.id == id) else { return };
    let side_dismissed = sh.side_dismissed.load(Relaxed);
    sh.change(|c| {
        let running = active(c).is_some();
        // Put on once more after one of its settings changed: nothing was switched.
        let again = active(c).is_some_and(|r| r.id == p.id);
        // The last preset's settings go first, so they do not carry over.
        release(c);
        // A personal preset in use keeps its look and is picked up again afterwards.
        let mine = crate::mine::leave(c);
        // Going from one preset to the next keeps what was there before the first.
        if !running || c.sync.before.is_none() {
            c.sync.before = Some(Before { mode: c.mode.clone(), on: c.on, glow_on: c.glow.on, together: c.glow.together, cooler_on: c.frost.on, cooler_item: c.frost.item.clone(), side_dismissed, mine, ..Default::default() });
        }
        c.sync.preset = p.id.into();
        c.mode = p.mode.into();
        c.on = true;
        c.glow.on = true;
        c.glow.together = true;
        c.frost.on = true;
        c.frost.item = p.cooler.into();
        c.sync.copy_for(p.id);
        let mut own = c.sync.tweaks.get(p.id).cloned().unwrap_or_default();
        own.retain(|key, _| allowed(key));
        if p.id == "mic" {
            own.insert(MIC.into(), json!(true));
        }
        let mixed = mixes(c, p, Some(&own));
        if mixed {
            let screen = c.sync.tweaks.get("screen");
            for key in LENT {
                if let Some(v) = screen.and_then(|t| t.get(key)) {
                    own.entry(key.into()).or_insert_with(|| v.clone());
                }
            }
            own.entry("/side/style".into()).or_insert_with(|| json!(screen_style(c)));
        }
        if !p.colors.is_empty() {
            let mut fx = crate::config::ModeCfg::default();
            fx.colors = p.colors.iter().map(|c| c.to_string()).collect();
            own.entry(format!("/modes/{}", p.mode)).or_insert_with(|| json!(fx));
        }
        if p.id == "screen" {
            own.insert("/side/style".into(), json!(screen_style(c)));
        }
        if p.id == "load" {
            one_reading(c, &mut own);
        }
        for (key, v) in own {
            let old = write(c, &key, &v);
            if let Some(b) = &mut c.sync.before {
                b.extra.insert(key, old);
            }
        }
        if p.side || !again {
            side(sh, p.side && screen_side(c));
        }
    });
}

/// Changes one of a preset's own settings; while it runs, the change shows at once.
/// An empty value goes back to the usual one. True when other settings changed with it.
pub fn edit(sh: &Shared, id: &str, key: &str, v: Value) -> bool {
    let Some(p) = PRESETS.iter().find(|p| p.id == id) else { return false };
    if key == SIDE_AUTO && p.side {
        sh.change(|c| {
            c.sync.tweaks.entry(p.id.into()).or_default().insert(key.into(), json!(v != false));
            if active(c).is_some_and(|r| r.id == p.id) {
                side(sh, screen_side(c));
            }
        });
        return false;
    }
    if !allowed(key) {
        return false;
    }
    // Another reading for everything changes the strip too, and the colors of the screen change
    // all the lights: the whole preset is put on again.
    let whole = {
        let mut c = sh.cfg.lock().unwrap();
        c.sync.copy_for(p.id);
        let was = mixes(&c, p, c.sync.tweaks.get(p.id));
        let now = if key == format!("/modes/{}", p.mode) { mixes(&c, p, Some(&Tweaks::from([(key.into(), v.clone())]))) } else { was };
        let whole = key == "/glow/load/all" || was != now;
        if whole {
            let own = c.sync.tweaks.entry(p.id.into()).or_default();
            own.insert(key.into(), v.clone());
            // With the screen's colors the side monitors take theirs out of the screen, too.
            // What is forgotten here is how they are without them anyway.
            if now && !was {
                own.retain(|k, v| !(k == "/side/style" && v == "strip"));
            }
        }
        whole.then(|| active(&c).is_some_and(|r| r.id == p.id))
    };
    if let Some(running) = whole {
        if running {
            apply(sh, id);
        } else {
            sh.change(|_| {});
        }
        return true;
    }
    sh.change(|c| {
        let own = c.sync.tweaks.entry(p.id.into()).or_default();
        if v.is_null() {
            own.remove(key);
        } else {
            own.insert(key.into(), v.clone());
        }
        if active(c).is_none_or(|r| r.id != p.id) || c.sync.before.is_none() {
            return;
        }
        if !v.is_null() {
            let old = write(c, key, &v);
            if let Some(b) = &mut c.sync.before {
                b.extra.entry(key.into()).or_insert(old);
            }
        } else if key == "/side/style" && p.id == "screen" {
            c.side.style = screen_style(c);
        } else if let Some(old) = c.sync.before.as_mut().and_then(|b| b.extra.remove(key)) {
            write(c, key, &old);
        }
    });
    false
}

/// Forgets what was changed for a preset.
pub fn reset(sh: &Shared, id: &str) {
    let running = {
        let mut c = sh.cfg.lock().unwrap();
        c.sync.tweaks.remove(id);
        active(&c).is_some_and(|p| p.id == id)
    };
    if running {
        apply(sh, id);
    } else {
        sh.change(|_| {});
    }
}

/// Back to how it was.
pub fn stop(sh: &Shared) {
    sh.change(|c| {
        release(c);
        if let Some(b) = c.sync.before.take() {
            // Off, or as their own setting says. They do not come on by themselves.
            sh.side_called.store(false, Relaxed);
            sh.side_dismissed.store(b.side_dismissed, Relaxed);
            c.mode = b.mode;
            c.on = b.on;
            c.glow.on = b.glow_on;
            c.glow.together = b.together;
            c.frost.on = b.cooler_on;
            c.frost.item = b.cooler_item;

            if let Some(i) = b.mine {
                crate::mine::back_to(c, i);
            }
        }
        c.sync.preset.clear();
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_preset_uses_things_that_exist() {
        for p in PRESETS {
            assert!(crate::modes::def(p.mode).is_some_and(|d| !crate::modes::on_chip(d.id)), "{}: effect", p.id);
            assert!(p.cooler == crate::frost::SCREEN_ITEM || p.cooler == crate::frost::LOAD_ITEM || p.cooler == crate::frost::SPIN_ITEM || crate::loops::LOOPS.iter().any(|l| p.cooler == format!("ivy:{}", l.id)), "{}: cooler", p.id);
        }
    }

    /// The user's rule: switching a preset never leaves the side monitors on. Only Screen Ambience has them on.
    #[test]
    fn only_screen_ambience_brings_the_side_monitors() {
        let sh = Shared::default();
        let on = || { let c = sh.cfg.lock().unwrap(); !sh.side_dismissed.load(Relaxed) && (sh.side_called.load(Relaxed) || c.side.when == "on") };
        let press = || { sh.side_showing.store(on(), Relaxed); crate::side::toggle(&sh) };
        // What older versions remembered counts no more, neither for nor against.
        sh.change(|c| {
            for p in PRESETS {
                c.sync.tweaks.entry(p.id.into()).or_default().insert("/side_on".into(), json!(p.id != "screen"));
            }
            c.mine.tidy();
            for (i, when) in ["on", "off"].into_iter().enumerate() {
                let mut l: crate::mine::Look = serde_json::from_value(json!({})).unwrap();
                l.side.when = when.into();
                c.mine.places[i].look = Some(l);
            }
        });
        for p in PRESETS {
            for press_first in [false, true] {
                if press_first && !on() {
                    press();
                }
                apply(&sh, p.id);
                assert_eq!(on(), p.id == "screen", "{} after the shortcut: {press_first}", p.id);
                // The shortcut works with every one, both ways, and the next preset knows nothing of it.
                let was = on();
                press();
                assert_eq!(on(), !was, "{}", p.id);
                apply(&sh, if p.id == "fire" { "snow" } else { "fire" });
                assert!(!on(), "after {}", p.id);
                // The shortcut for the screen has them on, too, and gives back what was.
                crate::glow::toggle_ambience(&sh);
                assert!(on(), "{}", p.id);
                crate::glow::toggle_ambience(&sh);
                assert!(!on(), "{}", p.id);
            }
        }
        // Switched off in the settings of Screen Ambience, they stay off with it; the shortcut still works.
        apply(&sh, "screen");
        edit(&sh, "screen", SIDE_AUTO, json!(false));
        assert!(!on());
        apply(&sh, "fire");
        apply(&sh, "screen");
        assert!(!on() && side_along(&sh.cfg.lock().unwrap()) == Some(false));
        press();
        assert!(on());
        let kept = serde_json::to_string(&*sh.cfg.lock().unwrap()).unwrap();
        assert!(!screen_side(&serde_json::from_str::<Config>(&kept).unwrap().tidy()), "also after a restart");
        edit(&sh, "screen", SIDE_AUTO, json!(true));
        apply(&sh, "fire");
        apply(&sh, "screen");
        assert!(on());
        // Another setting of the one that runs is no switching.
        apply(&sh, "load");
        press();
        edit(&sh, "load", "/glow/load/all", json!("gpu_temp"));
        assert!(on());
        // Personal presets: the same, whatever is noted in them.
        for i in [0, 1, 0] {
            press();
            crate::mine::load(&sh, i);
            assert!(!on(), "place {i}");
            press();
            assert!(on());
        }
        crate::mine::next(&sh);
        assert!(!on());
        apply(&sh, "screen");
        assert!(on());
        stop(&sh);
        assert!(!on(), "back in the personal preset");
        apply(&sh, "screen");
        crate::mine::load(&sh, 0);
        assert!(!on());
        press();
        crate::mine::back(&sh);
        assert!(!on());
    }

    #[test]
    fn a_preset_runs_and_goes_back() {
        let sh = Shared::default();
        sh.change(|c| {
            c.mode = "solid".into();
            c.on = false;
            c.frost.on = false;
        });
        let item = sh.cfg.lock().unwrap().frost.item.clone();
        apply(&sh, "screen");
        assert!(sh.side_called.load(Relaxed) && active(&sh.cfg.lock().unwrap()).is_some_and(|p| p.id == "screen"));
        apply(&sh, "fire");
        {
            let c = sh.cfg.lock().unwrap();
            assert!(active(&c).is_some_and(|p| p.id == "fire") && c.frost.item == "ivy:fire" && c.glow.together);
        }
        assert!(!sh.side_called.load(Relaxed), "the side monitors went back");
        stop(&sh);
        let c = sh.cfg.lock().unwrap();
        assert!(c.mode == "solid" && !c.on && !c.frost.on && !c.glow.together && c.frost.item == item && active(&c).is_none());
    }

    #[test]
    fn a_preset_brings_its_own_settings_and_takes_them_back() {
        
        let sh = Shared::default();
        sh.change(|c| c.brightness = 80.0);
        let settings = |sh: &Shared| {
            let mut v = serde_json::to_value(&*sh.cfg.lock().unwrap()).unwrap();
            v.as_object_mut().unwrap().remove("sync");
            v
        };
        let start = settings(&sh);
        edit(&sh, "fire", "/brightness", json!(40));
        edit(&sh, "fire", "/side/style", json!("strip"));
        edit(&sh, "fire", "/modes/fire", json!({ "vals": { "speed": 20 }, "colors": ["#ff0000"] }));
        edit(&sh, "fire", "/old_start", json!("not a setting of a preset"));
        assert_eq!(settings(&sh), start, "nothing changes until the preset runs");
        apply(&sh, "fire");
        {
            let c = sh.cfg.lock().unwrap();
            assert!(c.brightness == 40.0 && c.side.style == "strip" && c.modes["fire"].vals["speed"] == 20.0 && c.old_start.is_none());
        }
        assert!(!sh.side_called.load(Relaxed));
        // While it runs, a change shows at once, and another preset does not inherit it.
        edit(&sh, "fire", "/glow/on", json!(false));
        assert!(!sh.cfg.lock().unwrap().glow.on && active(&sh.cfg.lock().unwrap()).is_some());
        apply(&sh, "snow");
        {
            let c = sh.cfg.lock().unwrap();
            assert!(c.brightness == 80.0 && c.side.style != "strip" && !c.modes.contains_key("fire") && c.glow.on);
        }
        assert!(!sh.side_called.load(Relaxed));
        apply(&sh, "fire");
        assert_eq!(sh.cfg.lock().unwrap().brightness, 40.0);
        reset(&sh, "fire");
        assert!(sh.cfg.lock().unwrap().brightness == 80.0 && !sh.side_called.load(Relaxed));
        edit(&sh, "fire", "/brightness", json!(30));
        stop(&sh);
        assert_eq!(settings(&sh), start);
    }

    #[test]
    fn the_side_monitors_keep_their_level_whatever_runs() {
        let sh = Shared::default();
        // As older settings had it.
        sh.change(|c| {
            for p in PRESETS {
                c.sync.tweaks.entry(p.id.into()).or_default().insert("/side/brightness".into(), json!(100));
            }
        });
        for level in [0.0, 37.0, 50.0, 100.0] {
            sh.change(|c| c.side.brightness = level);
            let same = |what: &str| assert_eq!(sh.cfg.lock().unwrap().side.brightness, level, "{what}");
            for p in PRESETS {
                apply(&sh, p.id);
                same(p.id);
                edit(&sh, p.id, "/side/brightness", json!(100));
                same("its settings");
                crate::side::toggle(&sh);
                same("Alt+W");
                crate::side::toggle(&sh);
                crate::glow::toggle_ambience(&sh);
                same("Alt+C");
                crate::glow::toggle_ambience(&sh);
                same("Alt+C again");
            }
            reset(&sh, "fire");
            stop(&sh);
            same("back to how it was");
            crate::glow::toggle_ambience(&sh);
            crate::glow::toggle_ambience(&sh);
            same("Alt+C alone");
        }
        // Personal places: changed in one, it holds in the others and after leaving them.
        crate::mine::load(&sh, 0);
        crate::mine::load(&sh, 1);
        sh.change(|c| c.side.brightness = 20.0);
        crate::mine::load(&sh, 0);
        assert_eq!(sh.cfg.lock().unwrap().side.brightness, 20.0);
        apply(&sh, "fire");
        stop(&sh);
        let c = sh.cfg.lock().unwrap().clone();
        assert_eq!(c.side.brightness, 20.0);
        // And after a restart.
        let again: Config = serde_json::from_str::<Config>(&serde_json::to_string(&c).unwrap()).unwrap().tidy();
        assert_eq!(again.side.brightness, 20.0);
        assert!(again.sync.tweaks.values().all(|t| !t.contains_key("/side/brightness")));

    }

    #[test]
    fn a_preset_may_bring_the_brightness_of_the_monitors() {
        let sh = Shared::default();
        sh.change(|c| c.screen.level = 60);
        let now = |sh: &Shared| sh.cfg.lock().unwrap().screen.level;
        apply(&sh, "ocean");
        assert_eq!(now(&sh), 60, "left alone unless asked for");
        edit(&sh, "fire", "/screen/level", json!(20));
        assert_eq!(now(&sh), 60, "nothing changes until the preset runs");
        apply(&sh, "fire");
        assert_eq!(now(&sh), 20);
        // Changed while it runs, and given up again.
        edit(&sh, "fire", "/screen/level", json!(30));
        assert_eq!(now(&sh), 30);
        edit(&sh, "fire", "/screen/level", Value::Null);
        assert_eq!(now(&sh), 60);
        edit(&sh, "fire", "/screen/level", json!(10));
        apply(&sh, "ocean");
        assert_eq!(now(&sh), 60);
        apply(&sh, "fire");
        assert_eq!(now(&sh), 10);
        stop(&sh);
        assert_eq!(now(&sh), 60);
    }

    #[test]
    fn a_palette_comes_and_goes_with_its_preset() {
        let sh = Shared::default();
        let colors = |mode: &str| sh.cfg.lock().unwrap().modes.get(mode).map(|m| m.colors.clone()).unwrap_or_default();
        apply(&sh, "ice");
        assert_eq!(colors("aurora")[0], "#dff8ff");
        apply(&sh, "aurora");
        assert!(colors("aurora").is_empty(), "Northern Lights stays green and violet");
        edit(&sh, "ice", "/modes/aurora", json!({ "vals": {}, "colors": ["#123456"] }));
        apply(&sh, "ice");
        assert_eq!(colors("aurora"), ["#123456"]);
        stop(&sh);
        assert!(colors("aurora").is_empty());
    }

    #[test]
    fn sound_mountains_mix_with_the_screen() {
        let sh = Shared::default();
        let settings = |sh: &Shared| {
            let mut v = serde_json::to_value(&*sh.cfg.lock().unwrap()).unwrap();
            v.as_object_mut().unwrap().remove("sync");
            v
        };
        let start = settings(&sh);
        edit(&sh, "screen", "/glow/ambience/look", json!("right"));
        edit(&sh, "screen", "/modes/sync", json!({ "vals": { "depth": 65 }, "colors": [] }));
        edit(&sh, "screen", "/brightness", json!(30));
        edit(&sh, "sound", "/side/style", json!("strip"));
        apply(&sh, "sound");
        assert!(!sh.side_called.load(Relaxed) && !dyes_cooler(&sh.cfg.lock().unwrap()));
        let mut plain = settings(&sh);
        // The switch: the looks of Screen Ambience come along, not its brightness.
        let on = json!({ "vals": { "screen": 1, "base": 20 }, "colors": ["#d6ff0a"] });
        assert!(edit(&sh, "sound", "/modes/eq", on.clone()), "the page has to hear of the rest");
        {
            let c = sh.cfg.lock().unwrap();
            assert!(active(&c).is_some_and(|p| p.id == "sound") && c.frost.item == "ivy:ridges" && dyes_cooler(&c));
            assert!(c.glow.ambience.look == "right" && c.modes["sync"].vals["depth"] == 65.0 && c.brightness == 100.0);
            assert!(c.side.style == "flow" && side_along(&c) == Some(false));
        }
        assert!(!sh.side_called.load(Relaxed));
        // Another slider is only that.
        assert!(!edit(&sh, "sound", "/modes/eq", json!({ "vals": { "screen": 1, "base": 30 }, "colors": [] })));
        // Another picture on the cooler keeps its own colors.
        edit(&sh, "sound", "/frost/item", json!("ivy:fire"));
        assert!(!dyes_cooler(&sh.cfg.lock().unwrap()));
        // Or it shows what the lights in the PC show.
        for item in [crate::frost::GLOW_ITEM, crate::frost::DISCO_ITEM] {
            edit(&sh, "sound", "/frost/item", json!(item));
            let c = sh.cfg.lock().unwrap();
            assert!(active(&c).is_some() && c.frost.item == item && !dyes_cooler(&c) && crate::glow::cooler_looks(&c));
        }
        edit(&sh, "sound", "/frost/item", Value::Null);
        // Off again: as it was, and everything back at the end.
        assert!(edit(&sh, "sound", "/modes/eq", json!({ "vals": {}, "colors": [] })));
        {
            let c = sh.cfg.lock().unwrap();
            assert!(c.glow.ambience.look == "picture" && !c.modes.contains_key("sync") && !dyes_cooler(&c));
        }
        // Only the colors picked along the way are new.
        plain["modes"] = settings(&sh)["modes"].clone();
        plain["side"]["style"] = json!("flow");
        assert_eq!(settings(&sh), plain);
        assert!(!sh.side_called.load(Relaxed), "the side monitors are off again");
        stop(&sh);
        assert_eq!(settings(&sh), start);
    }

    /// The twin of Sound Mountains: it starts with the same settings, listens to the microphone
    /// only while it runs, and the two do not disturb each other.
    #[test]
    fn the_microphone_is_only_for_its_own_preset() {
        let sh = Shared::default();
        let hears = || hears_mic(&sh.cfg.lock().unwrap());
        edit(&sh, "sound", "/modes/eq", json!({ "vals": { "screen": 1, "feel": 3, "sense": 30 }, "colors": ["#d6ff0a"] }));
        edit(&sh, "sound", "/frost/item", json!("screen:disco"));
        apply(&sh, "sound");
        assert!(!hears());
        apply(&sh, "mic");
        {
            let c = sh.cfg.lock().unwrap();
            assert!(active(&c).is_some_and(|p| p.id == "mic") && c.frost.item == "screen:disco");
            assert!(c.modes["eq"].vals["feel"] == 3.0 && c.modes["eq"].vals["sense"] == 30.0 && crate::modes::mixes("eq", &c.modes["eq"]));
        }
        assert!(hears());
        // Its own settings from here on.
        edit(&sh, "mic", "/modes/eq", json!({ "vals": { "screen": 1, "feel": 4 }, "colors": [] }));
        assert_eq!(sh.cfg.lock().unwrap().sync.tweaks["sound"]["/modes/eq"]["vals"]["feel"], 3);
        // Nobody else can switch it on.
        assert!(!allowed(MIC));
        edit(&sh, "fire", MIC, json!(true));
        for id in ["sound", "fire", "party"] {
            apply(&sh, "mic");
            assert!(hears());
            apply(&sh, id);
            assert!(!hears() && !sh.cfg.lock().unwrap().sound.mic, "{id}");
        }
        // Alt+C takes over for a while.
        apply(&sh, "mic");
        crate::glow::toggle_ambience(&sh);
        assert!(!hears());
        crate::glow::toggle_ambience(&sh);
        assert!(hears());
        // Another effect picked by hand, and the end of it.
        sh.change(|c| c.mode = "vu".into());
        assert!(!hears(), "only the preset may listen");
        sh.change(|c| c.mode = "eq".into());
        stop(&sh);
        assert!(!hears() && !sh.cfg.lock().unwrap().sound.mic);
        // A personal preset made from it keeps listening, the others do not.
        sh.change(|c| c.mine.tidy());
        apply(&sh, "mic");
        crate::mine::save(&sh, 0);
        assert!(hears());
        crate::mine::load(&sh, 1);
        sh.change(|c| c.sound.mic = false);
        crate::mine::load(&sh, 0);
        assert!(hears());
        crate::mine::load(&sh, 1);
        assert!(!hears());
    }

    #[test]
    fn load_and_heat_shows_one_reading_everywhere() {
        let sh = Shared::default();
        let start = serde_json::to_value(&sh.cfg.lock().unwrap().modes).unwrap();
        apply(&sh, "load");
        let strip = || {
            let c = sh.cfg.lock().unwrap();
            let v = &c.modes["load"].vals;
            (v["left"], v["right"], v["heat"], c.glow.load.all.clone())
        };
        assert_eq!(strip(), (1.0, 1.0, 1.0, "cpu_temp".into()));
        edit(&sh, "load", "/glow/load/all", json!("vram_temp"));
        assert_eq!(strip(), (8.0, 8.0, 1.0, "vram_temp".into()));
        stop(&sh);
        assert_eq!(serde_json::to_value(&sh.cfg.lock().unwrap().modes).unwrap(), start);
    }
}
