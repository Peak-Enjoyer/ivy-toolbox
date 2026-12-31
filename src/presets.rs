//! Sync presets: one click sets the light strip, the PC's lights and the cooler screen to
//! go together. The strip's effect runs on across the PC (IVY Glow's "strip and PC as
//! one"), and the cooler shows a loop that goes with it.
use crate::config::Config;
use serde::{Deserialize, Serialize};

#[derive(Serialize)]
pub struct Preset {
    pub id: &'static str,
    pub name: &'static str,
    pub about: &'static str,
    /// the light effect, on the strip and across the PC
    pub mode: &'static str,
    /// a loop made for IVY Frost
    pub cooler: &'static str,
    /// sudden light (lightning, bursts, beats) also flashes the cooler screen
    pub flash: bool,
}

macro_rules! presets {
    ($($id:literal, $name:literal, $mode:literal, $cooler:literal, $flash:literal, $about:literal;)*) => {
        &[$(Preset { id: $id, name: $name, mode: $mode, cooler: $cooler, flash: $flash, about: $about }),*]
    };
}

pub const PRESETS: &[Preset] = presets![
    "storm", "Thunderstorm", "storm", "ripples", true, "Dark clouds, and lightning that hits the strip, the PC and the cooler at once.";
    "rain", "Rainy Night", "rain", "ripples", false, "Drops running down, and rings on water on the cooler.";
    "fire", "Fireplace", "fire", "fire", false, "Warm flames everywhere.";
    "snow", "Snowfall", "snow", "snow", false, "Flakes drifting down and settling.";
    "aurora", "Northern Lights", "aurora", "aurora", false, "Slow curtains of green and violet.";
    "ocean", "Ocean", "ocean", "water", false, "Rolling waves and sunlit water.";
    "galaxy", "Galaxy", "galaxy", "galaxy", false, "Deep clouds of color drifting through space.";
    "lava", "Lava Lamp", "lava", "lava", false, "Slow blobs that rise, sink and melt together.";
    "ivy", "Ivy & Butterflies", "ivy", "ivy", false, "Vines and butterflies.";
    "fireworks", "Fireworks", "fireworks", "kaleido", true, "Rockets and bursts; the cooler lights up with every one.";
    "party", "Party", "dance", "pulse", true, "Colors that jump with your music.";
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

pub fn apply(c: &mut Config, id: &str) {
    let Some(p) = PRESETS.iter().find(|p| p.id == id) else { return };
    // Going from one preset to the next keeps what was there before the first.
    if active(c).is_none() {
        c.sync.before = Some(Before { mode: c.mode.clone(), on: c.on, glow_on: c.glow.on, together: c.glow.together, cooler_on: c.frost.on, cooler_item: c.frost.item.clone() });
    }
    c.sync.preset = p.id.into();
    c.mode = p.mode.into();
    c.on = true;
    c.glow.on = true;
    c.glow.together = true;
    c.frost.on = true;
    c.frost.item = format!("ivy:{}", p.cooler);
}

/// Back to how it was.
pub fn stop(c: &mut Config) {
    if let Some(b) = c.sync.before.take() {
        c.mode = b.mode;
        c.on = b.on;
        c.glow.on = b.glow_on;
        c.glow.together = b.together;
        c.frost.on = b.cooler_on;
        c.frost.item = b.cooler_item;
    }
    c.sync.preset.clear();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_preset_uses_things_that_exist() {
        for p in PRESETS {
            assert!(crate::modes::def(p.mode).is_some_and(|d| !crate::modes::on_chip(d.id)), "{}: effect", p.id);
            assert!(crate::loops::LOOPS.iter().any(|l| l.id == p.cooler), "{}: cooler loop", p.id);
        }
    }

    #[test]
    fn a_preset_runs_and_goes_back() {
        let mut c = Config::default();
        c.mode = "solid".into();
        c.on = false;
        c.frost.on = false;
        let item = c.frost.item.clone();
        apply(&mut c, "storm");
        apply(&mut c, "fire");
        assert!(active(&c).is_some_and(|p| p.id == "fire") && c.frost.item == "ivy:fire" && c.glow.together);
        stop(&mut c);
        assert!(c.mode == "solid" && !c.on && !c.frost.on && !c.glow.together && c.frost.item == item && active(&c).is_none());
    }
}
