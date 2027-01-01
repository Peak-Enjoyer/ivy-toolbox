//! Looks that go with the sync presets: the theme of the window, the glass of the floating taskbar
//! and its Start menu change together with the preset.
//!
//! The user's own look is never written over. What a preset brings lies on top of it: `UiCfg::worn`
//! for the theme, `BarCfg::worn` for the bar. Taking it off is all it takes to have the own look
//! back, also after a crash, and the lights never hear of any of it.
use crate::bar::start::STYLES;
use crate::bar::{self, BarLook, Glass, StartLook, Worn};
use crate::config::Config;
use crate::engine::Shared;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::sync::atomic::Ordering::Relaxed;
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// Changes to the bar come from its own program, from the page here and from the presets. One at a
/// time, or a step of a slider would be lost in between.
static ONE: Mutex<()> = Mutex::new(());

/// Leave this part as it is
pub const NOT: &str = "-";
/// The glass or the fill was set by hand
const HAND: &str = "hand";

/// What the user chose for one preset. Empty: what is suggested for it.
#[derive(Clone, Default, PartialEq, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Choice {
    /// id of a theme
    pub theme: String,
    /// one of the ready-made glass looks, or "for:fire" for the one made for that preset
    pub bar: String,
    /// one of the layouts
    pub start: String,
    /// glass and fill set by hand, when `bar` and `start` say so
    pub glass: Option<BarLook>,
    pub begin: Option<StartLook>,
}

impl Choice {
    pub fn tidy(&mut self) {
        for v in [&mut self.theme, &mut self.bar, &mut self.start] {
            if v.len() > 40 || !v.bytes().all(|b| b.is_ascii_alphanumeric() || b == b':' || b == b'-') {
                v.clear();
            }
        }
        if let Some(g) = &mut self.glass {
            *g = g.clone().tidy();
        }
        if let Some(s) = &mut self.begin {
            *s = s.clone().tidy();
        }
    }
}

/// What to wear. None: one's own.
#[derive(Clone, Default, PartialEq, Debug)]
pub struct Outfit {
    /// the preset, or "mine:3" for a personal place, and its name
    pub id: String,
    pub name: String,
    pub theme: Option<String>,
    pub bar: Option<BarLook>,
    pub start: Option<StartLook>,
}

/// A suggestion: preset, name of its glass, theme, then the glass: blur, solid, colors behind it,
/// light, bend, edge, rainbow, rim, neon, shadow, grain, drifting; its three colors; roundness,
/// three drops; layout and fill of the Start menu.
type Row = (&'static str, &'static str, &'static str, [f32; 12], [&'static str; 3], f32, bool, &'static str, f32);

/// Every preset but Screen Ambience and PC Load & Heat: with those one sees one's own look, until
/// the user chooses another one for them.
const SETS: [Row; 25] = [
    ("storm", "Storm Glass", "storm", [40.0, 50.0, 120.0, -6.0, 70.0, 20.0, 45.0, 80.0, 30.0, 75.0, 10.0, 25.0], ["#232a4d", "#4a3a78", "#cfd8ff"], 80.0, false, "tiles", 62.0),
    ("rain", "Wet Window", "rainy", [46.0, 34.0, 125.0, -4.0, 85.0, 24.0, 35.0, 85.0, 0.0, 55.0, 8.0, 0.0], ["#1f3a56", "#46708f", "#ffffff"], 100.0, false, "slim", 60.0),
    ("fire", "Firelight", "ember", [34.0, 46.0, 165.0, 0.0, 55.0, 18.0, 25.0, 75.0, 45.0, 60.0, 0.0, 70.0], ["#7a1c08", "#d9640f", "#ff8a2b"], 70.0, false, "classic", 60.0),
    ("snow", "Fresh Snow", "cabin", [66.0, 34.0, 90.0, 6.0, 30.0, 16.0, 10.0, 95.0, 0.0, 40.0, 34.0, 0.0], ["#dfeaf6", "#b9cfe6", "#ffffff"], 100.0, false, "tiles", 60.0),
    ("aurora", "Polar Curtain", "aurora", [44.0, 42.0, 160.0, 0.0, 50.0, 18.0, 30.0, 65.0, 0.0, 50.0, 0.0, 100.0], ["#0c8f6c", "#6a35d8", "#ffffff"], 100.0, false, "spot", 56.0),
    ("ocean", "Sunlit Water", "ocean", [20.0, 30.0, 145.0, 0.0, 95.0, 28.0, 40.0, 90.0, 0.0, 50.0, 0.0, 45.0], ["#0a5f86", "#17b3b8", "#ffffff"], 100.0, false, "tiles", 58.0),
    ("galaxy", "Stardust", "galaxy", [38.0, 46.0, 160.0, 0.0, 60.0, 20.0, 60.0, 70.0, 0.0, 60.0, 14.0, 60.0], ["#3a1186", "#b02a86", "#ffffff"], 100.0, false, "spot", 58.0),
    ("lava", "Melted Wax", "lava", [54.0, 48.0, 170.0, 0.0, 90.0, 30.0, 15.0, 80.0, 0.0, 60.0, 0.0, 90.0], ["#8f1470", "#ff5a00", "#ffffff"], 100.0, true, "slim", 62.0),
    ("ivy", "Leaves", "ivy", [28.0, 40.0, 135.0, 0.0, 55.0, 18.0, 20.0, 70.0, 0.0, 50.0, 0.0, 0.0], ["#0f5b3c", "#5a9a3c", "#ffffff"], 100.0, false, "tiles", 58.0),
    ("fireworks", "Night Sparks", "midnight", [30.0, 54.0, 150.0, -4.0, 55.0, 18.0, 100.0, 80.0, 35.0, 60.0, 0.0, 0.0], ["#101a3c", "#3a1f66", "#ffd166"], 70.0, false, "spot", 62.0),
    ("party", "Disco Candy", "pinkie", [26.0, 42.0, 170.0, 0.0, 65.0, 20.0, 90.0, 90.0, 0.0, 50.0, 0.0, 100.0], ["#ff2f92", "#7a3ff2", "#ffffff"], 100.0, true, "tiles", 60.0),
    ("spin", "Turning Light", "spin", [30.0, 56.0, 145.0, 0.0, 50.0, 18.0, 20.0, 50.0, 70.0, 60.0, 0.0, 40.0], ["#1a0838", "#4a1496", "#9742ff"], 100.0, false, "spot", 62.0),
    ("stars", "Clear Night", "luna", [24.0, 50.0, 125.0, -4.0, 60.0, 20.0, 50.0, 80.0, 0.0, 60.0, 20.0, 0.0], ["#0d1436", "#2b2f6e", "#ffffff"], 100.0, false, "slim", 60.0),
    ("fireflies", "Summer Meadow", "fable", [36.0, 48.0, 135.0, 0.0, 50.0, 18.0, 20.0, 60.0, 28.0, 55.0, 0.0, 50.0], ["#14361f", "#5c6b16", "#d8f25a"], 100.0, false, "slim", 60.0),
    ("warp", "Light Streaks", "hyper", [16.0, 40.0, 140.0, 0.0, 100.0, 30.0, 100.0, 100.0, 40.0, 60.0, 0.0, 80.0], ["#0a1a4a", "#2f6bff", "#b9d6ff"], 40.0, false, "spot", 62.0),
    ("hole", "Event Horizon", "hole", [32.0, 69.0, 130.0, -10.0, 100.0, 34.0, 30.0, 30.0, 85.0, 80.0, 0.0, 0.0], ["#050303", "#140805", "#ff7a1a"], 100.0, false, "spot", 74.0),
    ("ice", "Cut Ice", "glacier", [10.0, 22.0, 115.0, 4.0, 100.0, 26.0, 75.0, 100.0, 0.0, 45.0, 0.0, 0.0], ["#bfeaff", "#6fb4ff", "#ffffff"], 25.0, false, "tiles", 60.0),
    ("code", "Terminal", "matrix", [28.0, 68.0, 110.0, -6.0, 30.0, 12.0, 0.0, 30.0, 60.0, 60.0, 12.0, 0.0], ["#03110a", "#052414", "#00ff66"], 15.0, false, "classic", 72.0),
    ("reactor", "Blue Core", "reactor", [30.0, 56.0, 150.0, 0.0, 70.0, 22.0, 20.0, 60.0, 75.0, 60.0, 0.0, 50.0], ["#04203c", "#0057c8", "#00e5ff"], 50.0, true, "tiles", 64.0),
    ("neon", "Bad Connection", "neon", [30.0, 60.0, 150.0, 0.0, 40.0, 16.0, 60.0, 30.0, 90.0, 60.0, 0.0, 0.0], ["#12061f", "#06202b", "#ff2bd6"], 45.0, false, "classic", 66.0),
    ("sunset", "Last Sun", "lagoon", [40.0, 42.0, 160.0, 2.0, 55.0, 18.0, 25.0, 80.0, 0.0, 50.0, 0.0, 30.0], ["#ff6a2b", "#c0136e", "#ffffff"], 100.0, false, "tiles", 62.0),
    ("rainbow", "Prism", "rainbow", [8.0, 10.0, 190.0, 0.0, 100.0, 32.0, 100.0, 100.0, 0.0, 45.0, 0.0, 0.0], ["#ffffff", "#cfeaff", "#ffffff"], 100.0, false, "tiles", 62.0),
    ("heart", "Pulse", "heart", [36.0, 54.0, 150.0, 0.0, 60.0, 20.0, 15.0, 70.0, 50.0, 60.0, 0.0, 45.0], ["#5a0616", "#b30f2e", "#ff2847"], 100.0, true, "slim", 64.0),
    ("sound", "Equalizer", "vinyl", [28.0, 48.0, 165.0, 0.0, 55.0, 18.0, 70.0, 75.0, 30.0, 55.0, 0.0, 80.0], ["#0a3a78", "#a02a90", "#05ece6"], 60.0, false, "classic", 62.0),
    ("mic", "Stage Curtain", "opus", [36.0, 52.0, 140.0, 0.0, 50.0, 18.0, 20.0, 80.0, 30.0, 60.0, 10.0, 0.0], ["#5c1019", "#8a5a14", "#ffcf6a"], 60.0, false, "classic", 64.0),
];

fn bar_of(r: &Row) -> BarLook {
    let [blur, solid, vivid, light, bend, edge, prism, rim, neon, shade, grain, flow] = r.3;
    BarLook { glass: Glass { live: true, blur, solid, vivid, light, bend, edge, prism, rim, neon, shade, grain, flow, tint: r.4[0].into(), tint2: r.4[1].into(), neon_color: r.4[2].into() }, round: r.5, split: r.6 }
}

/// What goes best with this preset.
pub fn suggested(id: &str) -> Option<Outfit> {
    SETS.iter().find(|r| r.0 == id).map(|r| Outfit { id: id.into(), name: String::new(), theme: Some(r.2.into()), bar: Some(bar_of(r)), start: Some(StartLook { style: r.7.into(), fill: r.8 }) })
}

/// A glass look by the name it has in the lists.
fn glass_called(id: &str) -> Option<BarLook> {
    match id.strip_prefix("for:") {
        Some(p) => SETS.iter().find(|r| r.0 == p).map(bar_of),
        None => bar::presets().into_iter().find(|p| p.id == id).map(|p| BarLook { glass: p.glass, round: p.shape.round, split: p.shape.split }),
    }
}

/// The suggestion with what the user chose put in.
fn with(choice: &Choice, base: Outfit) -> Outfit {
    let mut o = base;
    match choice.theme.as_str() {
        "" => {}
        NOT => o.theme = None,
        t => o.theme = Some(t.into()),
    }
    match choice.bar.as_str() {
        "" => {}
        NOT => o.bar = None,
        HAND if choice.glass.is_some() => o.bar = choice.glass.clone(),
        b => o.bar = glass_called(b).or(o.bar),
    }
    match choice.start.as_str() {
        "" => {}
        NOT => o.start = None,
        HAND if choice.begin.is_some() => o.start = choice.begin.clone(),
        s if STYLES.contains(&s) => o.start = Some(StartLook { style: s.into(), fill: o.start.map_or(60.0, |s| s.fill) }),
        _ => {}
    }
    o
}

/// The look a place begins with when it has none: what is seen otherwise. It is only kept in the
/// place once something about it is changed.
fn own_bar() -> (BarLook, StartLook) {
    let c = bar::BarCfg::load();
    (BarLook { glass: c.glass, round: c.shape.round, split: c.shape.split }, StartLook { style: c.start.style, fill: c.start.fill })
}

/// What is to be worn now. Empty: one's own look.
pub fn wanted(c: &Config) -> Outfit {
    if c.sync.own_look {
        return Outfit::default();
    }
    let none = Choice::default();
    // The ambience shortcut shows the screen, so it looks as Screen Ambience does.
    let on = if c.glow.before.is_some() { crate::presets::PRESETS.iter().find(|p| p.id == "screen") } else { crate::presets::active(c) };
    if let Some(p) = on {
        let o = with(c.sync.looks.get(p.id).unwrap_or(&none), suggested(p.id).unwrap_or(Outfit { id: p.id.into(), ..Default::default() }));
        // Without any part of its own it is the own look, and what is changed by hand belongs to that.
        return if o.theme.is_none() && o.bar.is_none() && o.start.is_none() { Outfit::default() } else { Outfit { name: p.name.into(), ..o } };
    }
    if let Some((i, p)) = c.mine.at.and_then(|i| c.mine.places.get(i).map(|p| (i, p))) {
        let name = if p.name.is_empty() { format!("My preset {}", i + 1) } else { p.name.clone() };
        return Outfit { name, ..with(&p.dress, Outfit { id: format!("mine:{i}"), ..Default::default() }) };
    }
    Outfit::default()
}

/// Where the choice for a preset is kept: "fire" or "mine:3".
fn choice<'a>(c: &'a mut Config, id: &str) -> Option<&'a mut Choice> {
    match id.strip_prefix("mine:") {
        Some(i) => c.mine.places.get_mut(i.parse::<usize>().ok()?).map(|p| &mut p.dress),
        None => crate::presets::PRESETS.iter().any(|p| p.id == id).then(|| c.sync.looks.entry(id.into()).or_default()),
    }
}

/// The user chose one part for a preset in its settings.
pub fn choose(sh: &Shared, id: &str, what: &str, v: &str) {
    sh.change(|c| {
        if let Some(k) = choice(c, id) {
            match what {
                "theme" => k.theme = v.into(),
                "bar" => (k.bar, k.glass) = (v.into(), None),
                "start" => (k.start, k.begin) = (v.into(), None),
                _ => {}
            }
            k.tidy();
        }
        c.sync.looks.retain(|_, k| *k != Choice::default());
    });
}

/// One setting of the taskbar or the Start menu, changed for a preset in its own settings. It is
/// kept there at once, as it is with its lights.
pub fn tune(sh: &Shared, id: &str, at: &str, v: &Value) {
    let own = bar::BarCfg::load();
    sh.change(|c| {
        let Some(k) = choice(c, id) else { return };
        let o = with(k, suggested(id).unwrap_or_default());
        // What the preset does not bring so far begins with one's own.
        let b = o.bar.unwrap_or(BarLook { glass: own.glass.clone(), round: own.shape.round, split: own.shape.split });
        let s = o.start.unwrap_or(StartLook { style: own.start.style.clone(), fill: own.start.fill });
        let mut all = bar::BarCfg { worn: Some(Worn { bar: Some(b), start: Some(s), ..Default::default() }), ..Default::default() };
        if !all.set(at, v) {
            return;
        }
        // Only what goes into what is worn belongs to a look.
        let Some(w) = all.worn.filter(|w| w.changed) else { return };
        if at.starts_with("/start/") {
            (k.start, k.begin) = (HAND.into(), w.start);
        } else {
            (k.bar, k.glass) = (HAND.into(), w.bar);
        }
    });
}

/// Back to what is suggested; for a personal place that is nothing.
pub fn reset(sh: &Shared, id: &str) {
    sh.change(|c| {
        if let Some(k) = choice(c, id) {
            *k = Choice::default();
            // Said, not only left empty: an empty one gets a look when it is used next.
            if id.starts_with("mine:") {
                (k.theme, k.bar, k.start) = ("-".into(), "-".into(), "-".into());
            }
        }
        c.sync.looks.retain(|_, k| *k != Choice::default());
    });
}

/// Another theme was put on by hand. While a preset has one of its own, it is only tried on until
/// the user says what it is for. False: nothing is worn, so it is simply the own one.
pub fn try_theme(sh: &Shared, theme: &str) -> bool {
    let mut tried = false;
    // A personal place takes it as it takes every change of a light.
    let id = wanted(&sh.cfg.lock().unwrap()).id;
    if id.starts_with("mine:") {
        choose(sh, &id, "theme", theme);
        return true;
    }
    sh.look(|u| {
        if u.worn.is_empty() {
            return;
        }
        (u.worn, u.tried, tried) = (theme.into(), true, true);
    });
    tried
}

/// Something about the bar or its Start menu was changed, there or on its page here. While a
/// personal place is on, the place keeps it. True: it did.
pub fn take_in(sh: &Shared) -> bool {
    let _one = ONE.lock().unwrap();
    take(sh)
}

fn take(sh: &Shared) -> bool {
    match bar::BarCfg::load().worn.filter(|w| w.changed && w.takes) {
        Some(w) => take_worn(sh, w),
        None => false,
    }
}

/// It goes into the place it was changed for, even when another one was put on right after.
fn take_worn(sh: &Shared, w: Worn) -> bool {
    let Some(i) = w.id.strip_prefix("mine:").and_then(|i| i.parse::<usize>().ok()) else { return false };
    let (own_b, own_s) = own_bar();
    let had = {
        let c = sh.cfg.lock().unwrap();
        // It may have been deleted meanwhile.
        let Some(p) = c.mine.places.get(i).filter(|p| p.look.is_some()) else { return false };
        with(&p.dress, Outfit::default())
    };
    let bar = w.bar.filter(|b| *b != had.bar.unwrap_or(own_b));
    let start = w.start.filter(|s| *s != had.start.unwrap_or(own_s));
    if bar.is_none() && start.is_none() {
        return false;
    }
    sh.change(|c| {
        let k = &mut c.mine.places[i].dress;
        if let Some(b) = bar.clone() {
            (k.bar, k.glass) = (HAND.into(), Some(b));
        }
        if let Some(s) = start.clone() {
            (k.start, k.begin) = (HAND.into(), Some(s));
        }
        k.tidy();
    });
    true
}

/// Something about the bar is changed by hand on its page here.
pub fn by_hand(sh: &Shared, f: impl FnOnce(&mut bar::BarCfg)) {
    let _one = ONE.lock().unwrap();
    bar::change(f);
    take(sh);
}

/// A place that never had a look gets one when it is first used, as it has its own lights: an empty
/// one what is seen now, an older one the own look.
pub fn begin(sh: &Shared, i: usize) {
    let (fresh, theme) = {
        let c = sh.cfg.lock().unwrap();
        let Some(p) = c.mine.places.get(i).filter(|p| p.dress == Choice::default()) else { return };
        (p.look.is_none(), c.ui.theme.clone())
    };
    if fresh {
        return store(sh, i);
    }
    let (b, s) = own_bar();
    sh.change(|c| c.mine.places[i].dress = Choice { theme: theme.clone(), bar: HAND.into(), start: HAND.into(), glass: Some(b.clone()), begin: Some(s.clone()) });
}

/// "Save what's on here": the look belongs to what is on.
pub fn store(sh: &Shared, i: usize) {
    let c = bar::BarCfg::load().shown();
    // What is worn follows a moment after the preset, so that one is asked, unless another was tried on.
    let theme = {
        let c = sh.cfg.lock().unwrap();
        if c.ui.tried { c.ui.shown().to_string() } else { wanted(&c).theme.unwrap_or_else(|| c.ui.theme.clone()) }
    };
    sh.change(|all| {
        if let Some(p) = all.mine.places.get_mut(i) {
            p.dress = Choice { theme, bar: HAND.into(), start: HAND.into(), glass: Some(BarLook { glass: c.glass, round: c.shape.round, split: c.shape.split }), begin: Some(StartLook { style: c.start.style, fill: c.start.fill }) };
        }
    });
}

/// "Done" with a personal place: everything stays as it is, the lights and the look alike. So what is
/// seen becomes the own look.
pub fn done(sh: &Shared) {
    let o = wanted(&sh.cfg.lock().unwrap());
    if !o.id.starts_with("mine:") {
        return;
    }
    if let Some(t) = o.theme {
        sh.look(|u| u.theme = t.clone());
    }
    if bar::BarCfg::load().worn.is_some_and(|w| w.id == o.id) {
        bar::change(|c| c.settle(true));
    }
}

/// The answer to "what is this for?", for all that was changed by hand: "preset", "own", or anything
/// else for only this once.
pub fn keep(sh: &Shared, what: &str) {
    let for_preset = what == "preset";
    let id = wanted(&sh.cfg.lock().unwrap()).id;
    let (worn, tried) = { let c = sh.cfg.lock().unwrap(); (c.ui.worn.clone(), c.ui.tried) };
    let on_bar = bar::BarCfg::load().worn.filter(|w| w.changed || w.keep);
    if for_preset {
        sh.change(|c| {
            if let Some(k) = choice(c, &id) {
                if tried {
                    k.theme = worn.clone();
                }
                if let Some(w) = &on_bar {
                    if let Some(b) = &w.bar {
                        (k.bar, k.glass) = (HAND.into(), Some(b.clone()));
                    }
                    if let Some(s) = &w.start {
                        (k.start, k.begin) = (HAND.into(), Some(s.clone()));
                    }
                }
                k.tidy();
            }
        });
    } else if tried && what == "own" {
        sh.look(|u| u.theme = worn.clone());
    }
    sh.look(|u| u.tried = false);
    if on_bar.is_some() {
        bar::change(|c| c.settle(what == "own"));
    }
}

/// What the page has to know about all this.
pub fn about() -> Value {
    json!({ "sets": SETS.iter().map(|r| json!({ "id": r.0, "name": r.1, "theme": r.2, "bar": bar_of(r), "start": { "style": r.7, "fill": r.8 } })).collect::<Vec<_>>(), "bars": bar::presets(), "styles": STYLES })
}

fn part(o: &Outfit) -> Value {
    json!({ "theme": o.theme, "bar": o.bar, "start": o.start })
}

/// How things stand, for the page: the theme that is shown and one's own, who brought it, and
/// whether something was changed by hand since.
pub fn state(c: &Config) -> Value {
    let o = wanted(c);
    let bar = bar::BarCfg::load().worn.is_some_and(|w| w.changed && !w.takes);
    let places: Vec<Value> = c.mine.places.iter().map(|p| json!(p.dress)).collect();
    // What each preset and each personal place wears, for the little pictures.
    let none = Choice::default();
    let mut all: serde_json::Map<String, Value> = crate::presets::PRESETS.iter().map(|p| (p.id.to_string(), part(&with(c.sync.looks.get(p.id).unwrap_or(&none), suggested(p.id).unwrap_or_default())))).collect();
    all.extend(c.mine.places.iter().enumerate().filter(|(_, p)| p.dress != none).map(|(i, p)| (format!("mine:{i}"), part(&with(&p.dress, Outfit::default())))));
    json!({ "all": all, "places": places, "theme": c.ui.shown(), "mine": c.ui.theme, "id": o.id, "name": o.name, "brings": o.theme.is_some(), "tried": c.ui.tried, "bar": bar, "off": c.sync.own_look })
}

/// Puts an outfit on, or takes it off.
fn put_on(sh: &Shared, o: &Outfit) {
    let _one = ONE.lock().unwrap();
    // What was changed in the bar a moment ago is kept before something else is put on.
    let anew = take(sh).then(|| wanted(&sh.cfg.lock().unwrap()));
    let o = anew.as_ref().unwrap_or(o);
    sh.look(|u| {
        u.worn = o.theme.clone().unwrap_or_default();
        u.tried = false;
        // The window may be closed: it opens in the right colors next time.
        if let Some((back, bar)) = crate::page::first_colors(u.shown(), u.day) {
            (u.back, u.bar) = (back, bar);
        }
    });
    // A personal place always has something on, be it only a copy of the own look: what is changed in
    // the bar then goes into the place.
    let takes = o.id.starts_with("mine:");
    let (mut b, mut s) = (o.bar.clone(), o.start.clone());
    if takes {
        let (own_b, own_s) = own_bar();
        (b, s) = (b.or(Some(own_b)), s.or(Some(own_s)));
    }
    let worn = (b.is_some() || s.is_some()).then(|| Worn { id: o.id.clone(), name: o.name.clone(), bar: b, start: s, takes, ..Default::default() });
    bar::dress(worn);
}

/// At the start, before the window opens: so it does not open in one theme and change to another.
pub fn at_start(sh: &Shared) {
    // Said in the bar while this program was not there.
    if bar::BarCfg::load().worn.is_some_and(|w| w.keep) {
        keep(sh, "preset");
    }
    take_in(sh);
    let at = sh.cfg.lock().unwrap().mine.at;
    if let Some(i) = at {
        begin(sh, i);
    }
    let o = wanted(&sh.cfg.lock().unwrap());
    sh.look(|u| (u.worn, u.tried) = (o.theme.clone().unwrap_or_default(), false));
    put_on(sh, &o);
}

/// Follows the presets, whoever starts them. `tell` is called when the window has to change.
pub fn run(sh: Arc<Shared>, tell: impl Fn() + Send + 'static) {
    let mut on = wanted(&sh.cfg.lock().unwrap());
    let mut seen = sh.rev.load(Relaxed);
    let _ = sh.dresser.set(std::thread::current());
    while !sh.quit.load(Relaxed) {
        std::thread::park_timeout(Duration::from_secs(2));
        if sh.rev.load(Relaxed) == seen {
            continue;
        }
        // One preset goes and the next comes in several steps. Only the last one counts, or the own
        // look would flash up in between.
        // While a slider is pulled there is no last one, so it does not wait for long.
        for _ in 0..3 {
            seen = sh.rev.load(Relaxed);
            std::thread::sleep(Duration::from_millis(50));
            if sh.rev.load(Relaxed) == seen {
                break;
            }
        }
        let now = wanted(&sh.cfg.lock().unwrap());
        if now != on {
            // The same thing, now chosen for good: nothing to change, only the question goes.
            put_on(&sh, &now);
            on = now;
            tell();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::presets::{self, PRESETS};

    fn shown(sh: &Shared) -> String {
        let o = wanted(&sh.cfg.lock().unwrap());
        sh.look(|u| u.worn = o.theme.clone().unwrap_or_default());
        let c = sh.cfg.lock().unwrap();
        c.ui.shown().to_string()
    }
    fn setup() -> Shared {
        let sh = Shared::default();
        sh.change(|c| c.mine.tidy());
        sh.look(|u| u.theme = "rarity".into());
        sh
    }

    #[test]
    fn every_preset_has_a_look_of_its_own() {
        for p in PRESETS {
            assert_eq!(suggested(p.id).is_none(), ["screen", "load"].contains(&p.id), "{}", p.id);
        }
        for r in &SETS {
            let b = bar_of(r);
            assert_eq!(b.clone().tidy(), b, "{} is out of range", r.0);
            assert!(STYLES.contains(&r.7) && (40.0..=80.0).contains(&r.8), "{}", r.0);
            assert!(crate::page::first_colors(r.2, false).is_some(), "{}: no theme {}", r.0, r.2);
            // Nobody else has the same one.
            assert!(SETS.iter().filter(|o| o.2 == r.2 || o.1 == r.1 || bar_of(o) == b).count() == 1, "{}", r.0);
        }
    }

    #[test]
    fn the_look_follows_and_ones_own_comes_back() {
        let sh = setup();
        assert_eq!(shown(&sh), "rarity");
        for p in PRESETS {
            presets::apply(&sh, p.id);
            let want = suggested(p.id).and_then(|o| o.theme).unwrap_or("rarity".into());
            assert_eq!(shown(&sh), want, "{}", p.id);
            assert_eq!(sh.cfg.lock().unwrap().ui.theme, "rarity", "the own one stays what it is");
        }
        presets::apply(&sh, "fire");
        // The shortcut for the screen's colors has no look as long as Screen Ambience has none.
        crate::glow::toggle_ambience(&sh);
        assert_eq!(shown(&sh), "rarity");
        crate::glow::toggle_ambience(&sh);
        assert_eq!(shown(&sh), "ember");
        sh.change(|c| c.sync.own_look = true);
        assert_eq!(shown(&sh), "rarity");
        sh.change(|c| c.sync.own_look = false);
        presets::stop(&sh);
        assert_eq!(shown(&sh), "rarity");
    }

    #[test]
    fn a_look_survives_a_restart() {
        let sh = setup();
        presets::apply(&sh, "ocean");
        shown(&sh);
        let text = serde_json::to_string(&*sh.cfg.lock().unwrap()).unwrap();
        let c = serde_json::from_str::<Config>(&text).unwrap().tidy();
        assert_eq!((c.ui.theme.as_str(), c.ui.shown(), wanted(&c).theme.as_deref()), ("rarity", "ocean", Some("ocean")));
    }

    #[test]
    fn what_is_chosen_counts() {
        let sh = setup();
        presets::apply(&sh, "fire");
        choose(&sh, "fire", "theme", "sunset");
        choose(&sh, "fire", "bar", "for:hole");
        choose(&sh, "fire", "start", NOT);
        let o = wanted(&sh.cfg.lock().unwrap());
        assert_eq!((o.theme.as_deref(), o.bar.clone(), o.start), (Some("sunset"), glass_called("for:hole"), None));
        choose(&sh, "fire", "theme", NOT);
        assert_eq!(shown(&sh), "rarity");
        // Another preset is not touched by it, and the lights never change.
        assert_eq!(sh.cfg.lock().unwrap().mode, "fire");
        presets::apply(&sh, "snow");
        assert_eq!(shown(&sh), "cabin");
        presets::apply(&sh, "fire");
        reset(&sh, "fire");
        assert_eq!(wanted(&sh.cfg.lock().unwrap()).theme.as_deref(), Some("ember"));
        assert!(sh.cfg.lock().unwrap().sync.looks.is_empty());
        choose(&sh, "nonsense", "theme", "sunset");
        assert!(sh.cfg.lock().unwrap().sync.looks.is_empty());
    }

    #[test]
    fn those_without_a_look_can_get_one() {
        let sh = setup();
        presets::apply(&sh, "screen");
        assert_eq!(wanted(&sh.cfg.lock().unwrap()), Outfit::default());
        // Each has its own, and only what was chosen is changed.
        choose(&sh, "screen", "theme", "sunset");
        choose(&sh, "load", "bar", "for:hole");
        assert_eq!(shown(&sh), "sunset");
        let o = wanted(&sh.cfg.lock().unwrap());
        assert_eq!((o.id.as_str(), o.bar, o.start), ("screen", None, None));
        presets::apply(&sh, "load");
        assert_eq!(shown(&sh), "rarity");
        assert_eq!(wanted(&sh.cfg.lock().unwrap()).bar, glass_called("for:hole"));
        // What is tuned begins with the own glass and stays.
        tune(&sh, "load", "/glass/blur", &json!(81));
        tune(&sh, "screen", "/start/fill", &json!(37));
        let text = serde_json::to_string(&*sh.cfg.lock().unwrap()).unwrap();
        let c = serde_json::from_str::<Config>(&text).unwrap().tidy();
        assert_eq!(wanted(&c).bar.unwrap().glass.blur, 81.0, "it is saved");
        // The shortcut for the screen's colors looks the same as Screen Ambience.
        presets::apply(&sh, "fire");
        crate::glow::toggle_ambience(&sh);
        assert_eq!(shown(&sh), "sunset");
        assert_eq!(wanted(&sh.cfg.lock().unwrap()).start.unwrap().fill, 37.0);
        crate::glow::toggle_ambience(&sh);
        assert_eq!(shown(&sh), "ember");
        presets::apply(&sh, "screen");
        reset(&sh, "screen");
        assert_eq!(shown(&sh), "rarity");
        presets::stop(&sh);
        assert_eq!(shown(&sh), "rarity");
    }

    #[test]
    fn a_preset_keeps_what_is_tuned() {
        let sh = setup();
        presets::apply(&sh, "fire");
        tune(&sh, "fire", "/glass/blur", &json!(80));
        tune(&sh, "fire", "/glass/neon_color", &json!("#00ff00"));
        tune(&sh, "fire", "/shape/split", &json!(true));
        tune(&sh, "fire", "/start/fill", &json!(33));
        let o = wanted(&sh.cfg.lock().unwrap());
        let (b, s) = (o.bar.unwrap(), o.start.unwrap());
        assert_eq!((b.glass.blur, b.glass.neon_color.as_str(), b.split, s.fill), (80.0, "#00ff00", true, 33.0));
        // The rest is as suggested, and the lights are not touched.
        assert_eq!((b.glass.tint.as_str(), b.round, s.style.as_str()), ("#7a1c08", 70.0, "classic"));
        // Icons and hiding belong to no preset.
        let was = wanted(&sh.cfg.lock().unwrap());
        for at in ["/shape/icon", "/shape/tall", "/hide", "/everywhere", "/start/cols", "/pins"] {
            tune(&sh, "fire", at, &json!(20));
        }
        assert_eq!(wanted(&sh.cfg.lock().unwrap()), was);
        crate::mine::load(&sh, 1);
        tune(&sh, "mine:1", "/glass/solid", &json!(9));
        assert_eq!(wanted(&sh.cfg.lock().unwrap()).bar.unwrap().glass.solid, 9.0);
        presets::apply(&sh, "fire");
        assert_eq!(wanted(&sh.cfg.lock().unwrap()), Outfit { name: "Fireplace".into(), ..was });
    }

    #[test]
    fn personal_places_begin_without_one() {
        let sh = setup();
        crate::mine::load(&sh, 3);
        // It takes what is there, so it stays as it is when the own look changes later.
        let o = wanted(&sh.cfg.lock().unwrap());
        assert_eq!((o.id.as_str(), o.name.as_str(), o.theme.as_deref(), o.bar.is_some(), o.start.is_some()), ("mine:3", "My preset 4", Some("rarity"), true, true));
        choose(&sh, "mine:3", "theme", "forest");
        choose(&sh, "mine:3", "bar", "aurora");
        assert_eq!(shown(&sh), "forest");
        // No look is a choice, too, and stays one.
        reset(&sh, "mine:3");
        crate::mine::load(&sh, 3);
        assert_eq!(shown(&sh), "rarity");
        choose(&sh, "mine:3", "theme", "forest");
        // The next empty one starts from what is seen.
        crate::mine::load(&sh, 4);
        assert_eq!(shown(&sh), "forest");
        try_theme(&sh, "rarity");
        // One from before there were looks starts from the own one.
        sh.change(|c| c.mine.places[6] = crate::mine::Place { look: c.mine.places[4].look.clone(), ..Default::default() });
        choose(&sh, "mine:4", "theme", "luna");
        crate::mine::load(&sh, 6);
        assert_eq!(shown(&sh), "rarity");
        // A ready-made preset in between, and back to the place.
        crate::mine::load(&sh, 3);
        presets::apply(&sh, "ice");
        assert_eq!(shown(&sh), "glacier");
        presets::stop(&sh);
        assert_eq!(shown(&sh), "forest");
        crate::mine::delete(&sh, 3);
        assert_eq!(shown(&sh), "rarity");
    }

    #[test]
    fn a_personal_place_takes_every_change() {
        let sh = setup();
        crate::mine::load(&sh, 2);
        // No question: the theme goes into the place, the own one stays.
        assert!(try_theme(&sh, "claude"));
        assert_eq!(shown(&sh), "claude");
        crate::mine::load(&sh, 3);
        assert_eq!(shown(&sh), "claude", "an empty one starts from what is on");
        try_theme(&sh, "ivy");
        presets::apply(&sh, "fire");
        assert_eq!(shown(&sh), "ember");
        crate::mine::load(&sh, 2);
        assert_eq!(shown(&sh), "claude", "it is still there after going round");
        // It is kept with the settings, so also after a restart.
        let text = serde_json::to_string(&*sh.cfg.lock().unwrap()).unwrap();
        let c = serde_json::from_str::<Config>(&text).unwrap().tidy();
        assert_eq!((wanted(&c).theme.as_deref(), c.ui.theme.as_str(), c.mine.places[3].dress.theme.as_str()), (Some("claude"), "rarity", "ivy"));
        // Done: everything stays as it is, and the place is let go of.
        done(&sh);
        crate::mine::done(&sh);
        assert_eq!(shown(&sh), "claude");
        assert_eq!(wanted(&sh.cfg.lock().unwrap()), Outfit::default());
        // And the place has it, too.
        sh.look(|u| u.theme = "luna".into());
        crate::mine::load(&sh, 2);
        assert_eq!(shown(&sh), "claude");
    }

    #[test]
    fn what_is_changed_in_the_bar_goes_into_its_place() {
        let sh = setup();
        crate::mine::load(&sh, 2);
        crate::mine::load(&sh, 3);
        let kept = |i: usize| sh.cfg.lock().unwrap().mine.places[i].dress.clone();
        let (b, s) = own_bar();
        let worn = |id: &str, b: &BarLook, s: &StartLook| Worn { id: id.into(), bar: Some(b.clone()), start: Some(s.clone()), changed: true, takes: true, ..Default::default() };
        // Nothing new is nothing to keep.
        assert!(!take_worn(&sh, worn("mine:3", &b, &s)));
        let other = BarLook { round: 12.0, split: !b.split, ..b.clone() };
        let menu = StartLook { style: "spot".into(), fill: 33.0 };
        assert!(take_worn(&sh, worn("mine:3", &other, &menu)));
        assert_eq!((kept(3).glass, kept(3).begin), (Some(other.clone()), Some(menu.clone())));
        assert_eq!(wanted(&sh.cfg.lock().unwrap()).bar, Some(other.clone()));
        // Said a moment too late: it still goes where it was meant to.
        assert!(take_worn(&sh, worn("mine:2", &b, &menu)));
        assert_eq!((kept(2).glass, kept(2).begin, kept(3).glass), (Some(b.clone()), Some(menu.clone()), Some(other.clone())));
        // A deleted one stays empty, and a ready-made preset still asks.
        crate::mine::delete(&sh, 2);
        assert!(!take_worn(&sh, worn("mine:2", &other, &s)) && !take_worn(&sh, worn("fire", &other, &s)));
        assert_eq!(kept(2), Choice::default());
    }

    #[test]
    fn a_theme_by_hand_is_only_tried_on() {
        let sh = setup();
        assert!(!try_theme(&sh, "luna"));
        presets::apply(&sh, "fire");
        shown(&sh);
        assert!(try_theme(&sh, "luna"));
        assert_eq!({ let c = sh.cfg.lock().unwrap(); (c.ui.theme.clone(), c.ui.shown().to_string()) }, ("rarity".into(), "luna".into()));
        keep(&sh, "preset");
        assert_eq!(wanted(&sh.cfg.lock().unwrap()).theme.as_deref(), Some("luna"));
        try_theme(&sh, "mint");
        keep(&sh, "once");
        assert_eq!(sh.cfg.lock().unwrap().ui.theme, "rarity");
        try_theme(&sh, "mint");
        keep(&sh, "own");
        assert_eq!(sh.cfg.lock().unwrap().ui.theme, "mint");
        assert_eq!(wanted(&sh.cfg.lock().unwrap()).theme.as_deref(), Some("luna"), "the preset keeps its own");
    }
}
