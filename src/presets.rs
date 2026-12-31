//! Sync presets: one click sets the light strip, the PC's lights and the cooler screen to
//! go together. The strip's effect runs on across the PC (IVY Glow's "strip and PC as
//! one"), and the cooler shows a loop that goes with it, or the screen itself.
use crate::config::Config;
use crate::engine::Shared;
use serde::{Deserialize, Serialize};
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
}

macro_rules! presets {
    ($($id:literal, $name:literal, $mode:literal, $cooler:expr, $flash:literal, $side:literal, $about:literal;)*) => {
        &[$(Preset { id: $id, name: $name, mode: $mode, cooler: $cooler, flash: $flash, side: $side, about: $about }),*]
    };
}

pub const PRESETS: &[Preset] = presets![
    "screen", "Screen Ambience", "sync", crate::frost::SCREEN_ITEM, false, true, "The colors of your screen on the strip, the PC, the cooler and the side monitors.";
    "load", "PC Load & Heat", "load", crate::frost::LOAD_ITEM, false, false, "Your processor and graphics card as gauges on the strip and the PC, with the bars and live numbers on the cooler.";
    "storm", "Thunderstorm", "storm", "ivy:ripples", true, false, "Dark clouds, and lightning that hits the strip, the PC and the cooler at once.";
    "rain", "Rainy Night", "rain", "ivy:ripples", false, false, "Drops running down, and rings on water on the cooler.";
    "fire", "Fireplace", "fire", "ivy:fire", false, false, "Warm flames everywhere.";
    "snow", "Snowfall", "snow", "ivy:snow", false, false, "Flakes drifting down and settling.";
    "aurora", "Northern Lights", "aurora", "ivy:aurora", false, false, "Slow curtains of green and violet.";
    "ocean", "Ocean", "ocean", "ivy:water", false, false, "Rolling waves and sunlit water.";
    "galaxy", "Galaxy", "galaxy", "ivy:galaxy", false, false, "Deep clouds of color drifting through space.";
    "lava", "Lava Lamp", "lava", "ivy:lava", false, false, "Slow blobs that rise, sink and melt together.";
    "ivy", "Ivy & Butterflies", "ivy", "ivy:ivy", false, false, "Vines and butterflies.";
    "fireworks", "Fireworks", "fireworks", "ivy:kaleido", true, false, "Rockets and bursts; the cooler lights up with every one.";
    "party", "Party", "dance", "ivy:pulse", true, false, "Colors that jump with your music.";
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
    pub side_called: bool,
    pub side_dismissed: bool,
}

#[derive(Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SyncCfg {
    /// the preset chosen last, empty = none
    pub preset: String,
    pub before: Option<Before>,
}

/// The preset that is running: still chosen, and the lights still doing what it set.
pub fn active(c: &Config) -> Option<&'static Preset> {
    PRESETS.iter().find(|p| p.id == c.sync.preset && c.mode == p.mode && c.on && c.glow.on && c.glow.together)
}

pub fn apply(sh: &Shared, id: &str) {
    let Some(p) = PRESETS.iter().find(|p| p.id == id) else { return };
    let (side_called, side_dismissed) = (sh.side_called.load(Relaxed), sh.side_dismissed.load(Relaxed));
    sh.change(|c| {
        let running = active(c);
        // Going from one preset to the next keeps what was there before the first.
        if running.is_none() {
            c.sync.before = Some(Before { mode: c.mode.clone(), on: c.on, glow_on: c.glow.on, together: c.glow.together, cooler_on: c.frost.on, cooler_item: c.frost.item.clone(), side_called, side_dismissed });
        }
        c.sync.preset = p.id.into();
        c.mode = p.mode.into();
        c.on = true;
        c.glow.on = true;
        c.glow.together = true;
        c.frost.on = true;
        c.frost.item = p.cooler.into();
        if p.side {
            sh.side_called.store(true, Relaxed);
            sh.side_dismissed.store(false, Relaxed);
        } else if running.is_some_and(|r| r.side) {
            side_as_before(sh, c.sync.before.as_ref());
        }
    });
}

fn side_as_before(sh: &Shared, b: Option<&Before>) {
    if let Some(b) = b {
        sh.side_called.store(b.side_called, Relaxed);
        sh.side_dismissed.store(b.side_dismissed, Relaxed);
    }
}

/// Back to how it was.
pub fn stop(sh: &Shared) {
    sh.change(|c| {
        if PRESETS.iter().any(|p| p.side && p.id == c.sync.preset) {
            side_as_before(sh, c.sync.before.as_ref());
        }
        if let Some(b) = c.sync.before.take() {
            c.mode = b.mode;
            c.on = b.on;
            c.glow.on = b.glow_on;
            c.glow.together = b.together;
            c.frost.on = b.cooler_on;
            c.frost.item = b.cooler_item;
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
            assert!(p.cooler == crate::frost::SCREEN_ITEM || p.cooler == crate::frost::LOAD_ITEM || crate::loops::LOOPS.iter().any(|l| p.cooler == format!("ivy:{}", l.id)), "{}: cooler", p.id);
        }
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
}
