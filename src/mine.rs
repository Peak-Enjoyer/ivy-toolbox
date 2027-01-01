//! Personal sync presets: fifteen places of one's own. A place keeps how all the apps
//! look: the strip's effect, the side monitors, the cooler screen and the PC's lights.
//! While a place is in use, whatever is changed in the apps is saved into it.
//!
//! What belongs to the PC itself stays as it is when a place is loaded: which LEDs sit
//! where, color order, how the cooler is mounted, shortcuts.
use crate::config::{Config, ModeCfg};
use crate::engine::Shared;
use crate::frost::FrostCfg;
use crate::glow::GlowCfg;
use crate::side::SideCfg;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::sync::atomic::Ordering::Relaxed;

pub const PLACES: usize = 15;

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Look {
    pub mode: String,
    pub on: bool,
    pub brightness: f32,
    pub modes: HashMap<String, ModeCfg>,
    pub paint: Vec<String>,
    pub side: SideCfg,
    pub frost: FrostCfg,
    pub glow: GlowCfg,

    /// brightness of the monitors, if the places take it along
    pub level: Option<u32>,
    /// the light of the mouse; places from before IVY Gear have none
    pub mouse_light: Option<crate::gear::Light>,
    /// the light of the keyboard; places from before IVY Keyboard have none
    pub keyboard_light: Option<crate::keyboard::Light>,
    /// it listens to the microphone
    pub mic: bool,
}

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Place {
    /// empty = "My preset" and its number
    pub name: String,
    pub look: Option<Look>,
    /// the theme and the taskbar that go with it
    pub dress: crate::outfit::Choice,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct MineCfg {
    pub places: Vec<Place>,
    /// the place in use
    pub at: Option<usize>,
    /// how it looked before the first place was loaded
    pub before: Option<Box<Look>>,
    /// the places keep the brightness of the monitors as well
    pub level: bool,
}
impl Default for MineCfg {
    fn default() -> Self {
        MineCfg { places: vec![Place::default(); PLACES], at: None, before: None, level: false }
    }
}

impl MineCfg {
    pub fn tidy(&mut self) {
        self.places.resize_with(PLACES, Default::default);
        self.places.iter_mut().for_each(|p| p.dress.tidy());
        self.at = self.at.filter(|&i| i < PLACES && self.places[i].look.is_some());
    }
}

fn snapshot(c: &Config) -> Look {
    let mut glow = c.glow.clone();
    (glow.before, glow.their_start) = (None, None);
    Look { mode: c.mode.clone(), on: c.on, brightness: c.brightness, modes: c.modes.clone(), paint: c.paint.clone(), side: c.side.clone(), frost: c.frost.clone(), glow, level: c.mine.level.then_some(c.screen.level), mouse_light: Some(c.gear.mouse_light.clone()), keyboard_light: Some(c.keyboard.light.clone()), mic: c.sound.mic }
}

fn put(c: &mut Config, l: &Look) {
    (c.mode, c.on, c.brightness, c.modes, c.paint) = (l.mode.clone(), l.on, l.brightness, l.modes.clone(), l.paint.clone());
    let key = std::mem::take(&mut c.side.key);
    // How bright they are is one choice for everything.
    c.side = SideCfg { key, brightness: c.side.brightness, ..l.side.clone() };
    let (mount, favs) = (c.frost.mount, std::mem::take(&mut c.frost.favs));
    c.frost = FrostCfg { mount, favs, ..l.frost.clone() };
    let mut glow = l.glow.clone();
    let mine = &mut c.glow;
    (glow.key, glow.before, glow.their_start) = (mine.key.clone(), mine.before.take(), mine.their_start.take());
    glow.order = mine.order.clone();
    // The parts stay where they are in this PC; only how each one shines comes along.
    let mut parts = std::mem::take(&mut mine.parts);
    for p in &mut parts {
        if let Some(s) = l.glow.parts.iter().find(|s| s.id == p.id) {
            (p.on, p.bright, p.flip, p.mode, p.colors, p.speed, p.shows, p.alone) = (s.on, s.bright, s.flip, s.mode.clone(), s.colors.clone(), s.speed, s.shows.clone(), s.alone);
        }
    }
    glow.parts = parts;
    c.glow = glow;

    if let Some(v) = l.level.filter(|_| c.mine.level) {
        c.screen.level = v;
    }
    if let Some(m) = &l.mouse_light {
        c.gear.mouse_light = m.clone();
    }
    c.sound.mic = l.mic;
    if let Some(k) = &l.keyboard_light {
        c.keyboard.light = k.clone();
    }
    *c = std::mem::take(c).tidy();
}

/// Writes how it looks now into the place in use. Not while the ambience shortcut or a
/// ready-made preset has taken over for a while.
pub fn keep(c: &mut Config) {
    let Some(i) = c.mine.at else { return };
    if c.glow.before.is_some() || crate::presets::active(c).is_some() {
        return;
    }
    let look = snapshot(c);
    if let Some(p) = c.mine.places.get_mut(i) {
        p.look = Some(look);
    }
}

/// A ready-made preset takes over: the place keeps its look and is let go of.
pub fn leave(c: &mut Config) -> Option<usize> {
    keep(c);
    c.mine.at.take()
}

/// Back to a place after a ready-made preset.
pub fn back_to(c: &mut Config, i: usize) {
    if let Some(l) = c.mine.places.get(i).and_then(|p| p.look.clone()) {
        put(c, &l);
        c.mine.at = Some(i);
    }
}

/// What is on now, side monitors that were called up included.
fn now(sh: &Shared, c: &Config) -> Look {
    let mut l = snapshot(c);
    if sh.side_called.load(Relaxed) && l.side.when == "off" {
        l.side.when = "on".into();
    }
    l
}

/// The ambience shortcut and a ready-made preset give back what they took.
fn clear_the_way(sh: &Shared) {
    if sh.cfg.lock().unwrap().glow.before.is_some() {
        crate::glow::toggle_ambience(sh);
    }
    let running = crate::presets::active(&sh.cfg.lock().unwrap()).is_some();
    if running {
        crate::presets::stop(sh);
    }
}

/// Puts a place on. An empty one starts from what is on now.
pub fn load(sh: &Shared, i: usize) {
    if i >= PLACES {
        return;
    }
    crate::outfit::begin(sh, i);
    let start = {
        let c = sh.cfg.lock().unwrap();
        c.mine.places.get(i).is_some_and(|p| p.look.is_none()).then(|| now(sh, &c))
    };
    clear_the_way(sh);
    sh.change(|c| {
        c.mine.tidy();
        if leave(c).is_none() {
            c.mine.before = Some(Box::new(snapshot(c)));
        }
        if let Some(l) = start {
            c.mine.places[i].look = Some(l);
        }
        (c.sync.preset, c.sync.before) = (String::new(), None);
        back_to(c, i);
    });
    // The side monitors go by what the place says.
    sh.side_called.store(false, Relaxed);
    sh.side_dismissed.store(false, Relaxed);
}

/// The next place that has something in it, round and round. Empty ones are skipped: a press
/// on a button never makes a new one.
pub fn next(sh: &Shared) {
    if sh.cfg.lock().unwrap().mine.places.iter().all(|p| p.look.is_none()) {
        return;
    }
    // First, so that it goes on from the place a ready-made preset was started from.
    clear_the_way(sh);
    let to = {
        let c = sh.cfg.lock().unwrap();
        let first = c.mine.at.map_or(0, |i| i + 1);
        (0..PLACES).map(|k| (first + k) % PLACES).find(|&i| c.mine.places.get(i).is_some_and(|p| p.look.is_some())).filter(|&i| c.mine.at != Some(i))
    };
    if let Some(i) = to {
        load(sh, i);
    }
}

/// One setting of a place, changed on its page. It is put on first if it is not; the rest is what
/// happens to every change while a place is on. False: this is nothing a place may change.
pub fn edit(sh: &Shared, i: usize, key: &str, v: &Value) -> bool {
    const MORE: [&str; 5] = ["/mode", "/on", "/side/when", "/glow/together", "/glow/mode"];
    let may = crate::presets::allowed(key) || MORE.contains(&key) || key.strip_prefix("/glow/modes/").is_some_and(|m| crate::modes::def(m).is_some());
    if !may || i >= PLACES {
        return false;
    }
    if sh.cfg.lock().unwrap().mine.at != Some(i) {
        load(sh, i);
    }
    sh.change(|c| {
        crate::presets::write(c, key, v);
    });
    true
}

/// Overwrites a place with what is on now, and uses it.
pub fn save(sh: &Shared, i: usize) {
    if i >= PLACES {
        return;
    }
    let look = now(sh, &sh.cfg.lock().unwrap());
    sh.change(|c| {
        c.mine.tidy();
        // Otherwise the look that is leaving would be written over the one just taken.
        if c.mine.at == Some(i) {
            c.mine.at = None;
        }
        c.mine.places[i].look = Some(look);
    });
    load(sh, i);
}

/// Stays as it looks, and changes are no longer saved.
pub fn done(sh: &Shared) {
    sh.change(|c| {
        leave(c);
        c.mine.before = None;
    });
}

/// Back to how it looked before the first place was loaded.
pub fn back(sh: &Shared) {
    clear_the_way(sh);
    sh.change(|c| {
        leave(c);
        if let Some(l) = c.mine.before.take() {
            put(c, &l);
        }
    });
    sh.side_called.store(false, Relaxed);
    sh.side_dismissed.store(false, Relaxed);
}

pub fn rename(sh: &Shared, i: usize, name: &str) {
    sh.change(|c| {
        if let Some(p) = c.mine.places.get_mut(i) {
            p.name = name.trim().chars().take(40).collect();
        }
    });
}

pub fn delete(sh: &Shared, i: usize) {
    sh.change(|c| {
        if c.mine.at == Some(i) {
            c.mine.at = None;
        }
        if let Some(p) = c.mine.places.get_mut(i) {
            *p = Place::default();
        }
    });
}

/// A picture was removed from the cooler's library.
pub fn forget_item(c: &mut Config, id: &str, instead: &str) {
    for l in c.mine.places.iter_mut().filter_map(|p| p.look.as_mut()) {
        l.frost.looks.remove(id);
        if l.frost.item == id {
            l.frost.item = instead.into();
        }
    }
}

/// What the window shows of each place.
pub fn summary(c: &Config) -> Value {
    let places: Vec<Value> = c
        .mine
        .places
        .iter()
        .map(|p| match &p.look {
            None => json!({ "name": p.name, "dress": p.dress }),
            Some(l) => {
                let def = crate::modes::def(&l.mode);
                let own = l.modes.get(&l.mode).map(|m| m.colors.clone()).filter(|c| !c.is_empty());
                let colors = own.unwrap_or_else(|| def.map(|d| d.colors.iter().map(|c| c.to_string()).collect()).unwrap_or_default());
                json!({ "name": p.name, "dress": p.dress, "used": true, "effect": def.map(|d| d.name), "colors": colors, "cooler": l.frost.on.then_some(&l.frost.item) })
            }
        })
        .collect();
    json!({ "at": c.mine.at, "back": c.mine.before.is_some(), "level": c.mine.level, "places": places })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn setup(f: impl FnOnce(&mut Config)) -> Shared {
        let sh = Shared::default();
        sh.change(|c| {
            c.mine.tidy();
            f(c);
        });
        sh
    }
    fn look(sh: &Shared) -> (String, Option<usize>) {
        let c = sh.cfg.lock().unwrap();
        (c.mode.clone(), c.mine.at)
    }

    #[test]
    fn a_place_is_edited_like_a_preset() {
        let sh = setup(|c| c.mode = "solid".into());
        load(&sh, 1);
        load(&sh, 2);
        // Another one is on: it is put on first.
        assert!(edit(&sh, 1, "/mode", &json!("lava")) && edit(&sh, 1, "/frost/item", &json!("ivy:fire")) && edit(&sh, 1, "/glow/together", &json!(false)) && edit(&sh, 1, "/glow/mode", &json!("ocean")));
        edit(&sh, 1, "/glow/modes/ocean", &json!({ "vals": { "speed": 12.0 }, "colors": ["#102030"] }));
        crate::outfit::choose(&sh, "mine:1", "theme", "claude");
        // Neither what belongs to the PC nor nonsense.
        assert!(!edit(&sh, 1, "/ui/theme", &json!("x")) && !edit(&sh, 1, "/glow/order", &json!([])) && !edit(&sh, 99, "/mode", &json!("lava")));
        edit(&sh, 1, "/brightness", &json!("bright"));
        load(&sh, 2);
        assert_eq!(look(&sh), ("solid".into(), Some(2)), "the other one is as it was");
        load(&sh, 1);
        let c = sh.cfg.lock().unwrap();
        // All of it is under the one preset.
        assert_eq!((c.mode.as_str(), c.frost.item.as_str(), c.glow.together, c.glow.mode.as_str(), c.glow.modes["ocean"].vals["speed"]), ("lava", "ivy:fire", false, "ocean", 12.0));
        assert_eq!((crate::outfit::wanted(&c).theme.as_deref(), c.brightness), (Some("claude"), 100.0));
    }

    #[test]
    fn fifteen_places_each_keep_their_own_changes() {
        let sh = setup(|c| c.mode = "solid".into());
        load(&sh, 0);
        sh.change(|c| {
            c.mode = "aurora".into();
            c.modes.entry("aurora".into()).or_default().colors = vec!["#ff0000".into()];
            c.glow.parts[0].colors = vec!["#00ff00".into()];
        });
        load(&sh, 14);
        assert_eq!(look(&sh), ("aurora".into(), Some(14)), "an empty place starts from what is on");
        sh.change(|c| {
            c.mode = "fire".into();
            c.glow.parts[0].colors.clear();
        });
        load(&sh, 0);
        {
            let c = sh.cfg.lock().unwrap();
            assert_eq!((c.mode.as_str(), c.modes["aurora"].colors[0].as_str(), c.glow.parts[0].colors[0].as_str()), ("aurora", "#ff0000", "#00ff00"));
        }
        // Changed again, saved again.
        sh.change(|c| c.modes.entry("aurora".into()).or_default().colors = vec!["#0000ff".into()]);
        load(&sh, 14);
        assert_eq!(look(&sh).0, "fire");
        load(&sh, 0);
        assert_eq!(sh.cfg.lock().unwrap().modes["aurora"].colors[0], "#0000ff");
        back(&sh);
        assert_eq!(look(&sh), ("solid".into(), None));
        load(&sh, PLACES);
        assert_eq!(look(&sh), ("solid".into(), None), "there is no sixteenth place");
    }

    #[test]
    fn next_goes_round_the_filled_places_and_makes_no_new_ones() {
        let sh = setup(|c| c.mode = "solid".into());
        next(&sh);
        assert_eq!(look(&sh), ("solid".into(), None), "nothing saved yet: nothing happens");
        for (i, m) in [(1, "aurora"), (4, "fire"), (14, "lava")] {
            load(&sh, i);
            sh.change(|c| c.mode = m.into());
        }
        let mut seen = vec![];
        for _ in 0..4 {
            next(&sh);
            seen.push(look(&sh));
        }
        assert_eq!(seen, [("aurora".to_string(), Some(1)), ("fire".into(), Some(4)), ("lava".into(), Some(14)), ("aurora".into(), Some(1))]);
        assert_eq!(sh.cfg.lock().unwrap().mine.places.iter().filter(|p| p.look.is_some()).count(), 3);
        // A ready-made preset or the ambience shortcut in between: it goes on from where it was.
        crate::presets::apply(&sh, "spin");
        next(&sh);
        assert_eq!(look(&sh), ("fire".into(), Some(4)));
        crate::glow::toggle_ambience(&sh);
        next(&sh);
        assert_eq!(look(&sh), ("lava".into(), Some(14)));
        // After "Done" it starts with the first, and a single one just stays.
        done(&sh);
        next(&sh);
        assert_eq!(look(&sh).1, Some(1));
        delete(&sh, 4);
        delete(&sh, 14);
        next(&sh);
        assert_eq!(look(&sh), ("aurora".into(), Some(1)));
    }

    #[test]
    fn what_belongs_to_the_pc_stays() {
        let sh = setup(|_| {});
        load(&sh, 1);
        done(&sh);
        sh.change(|c| {
            c.frost.mount = 3;
            c.glow.parts[0].count = 7;
            c.side.key = "F9".into();
        });
        load(&sh, 1);
        let c = sh.cfg.lock().unwrap();
        assert_eq!((c.frost.mount, c.glow.parts[0].count, c.side.key.as_str()), (3, 7, "F9"));
    }

    #[test]
    fn other_presets_and_the_shortcut_do_not_write_into_a_place() {
        let sh = setup(|c| c.mode = "aurora".into());
        load(&sh, 2);
        crate::glow::toggle_ambience(&sh);
        assert_eq!(look(&sh).0, "sync");
        crate::glow::toggle_ambience(&sh);
        assert_eq!(look(&sh), ("aurora".into(), Some(2)));
        crate::presets::apply(&sh, "lava");
        assert_eq!(look(&sh), ("lava".into(), None));
        sh.change(|c| c.brightness = 20.0);
        crate::presets::stop(&sh);
        assert_eq!(look(&sh), ("aurora".into(), Some(2)));
        assert_eq!(sh.cfg.lock().unwrap().brightness, 100.0);
        // Loading a place while a ready-made preset runs gives that one up first.
        crate::presets::apply(&sh, "fire");
        load(&sh, 2);
        assert_eq!(look(&sh), ("aurora".into(), Some(2)));
        assert!(sh.cfg.lock().unwrap().sync.before.is_none());
        // What a ready-made preset shows can be saved into a place.
        crate::presets::apply(&sh, "snow");
        save(&sh, 3);
        assert_eq!(look(&sh), ("snow".into(), Some(3)));
        assert_eq!(sh.cfg.lock().unwrap().frost.item, "ivy:snow");
    }

    #[test]
    fn places_take_the_brightness_of_the_monitors_along_if_told_to() {
        let sh = setup(|c| c.screen.level = 80);
        load(&sh, 0);
        sh.change(|c| c.screen.level = 40);
        load(&sh, 1);
        load(&sh, 0);
        assert_eq!(sh.cfg.lock().unwrap().screen.level, 40, "left alone");
        sh.change(|c| c.mine.level = true);
        load(&sh, 1);
        sh.change(|c| c.screen.level = 90);
        load(&sh, 0);
        assert_eq!(sh.cfg.lock().unwrap().screen.level, 40);
        load(&sh, 1);
        assert_eq!(sh.cfg.lock().unwrap().screen.level, 90);
    }

    #[test]
    fn places_have_names_and_can_be_emptied() {
        let sh = setup(|_| {});
        load(&sh, 4);
        rename(&sh, 4, "  Movie night  ");
        {
            let c = sh.cfg.lock().unwrap();
            let v = summary(&c);
            assert_eq!(v["places"][4]["name"], "Movie night");
            assert_eq!(v["places"].as_array().unwrap().len(), PLACES);
        }
        delete(&sh, 4);
        let c = sh.cfg.lock().unwrap();
        assert!(c.mine.places[4].look.is_none() && c.mine.at.is_none());
    }
}
