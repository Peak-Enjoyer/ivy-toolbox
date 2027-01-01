//! The window's page: its frame, its styles, the themes and what it does, put together out of `ui/`.
use crate::config::UiCfg;
use serde_json::json;

const FRAME: &str = include_str!("../ui/index.html");
const STYLE: &str = include_str!("../ui/style.css");
const THEMES: &str = include_str!("../ui/themes.js");
use crate::bar::view::{LOOKS, LOOKS_STYLE};
const ART: &str = include_str!("../ui/art.js");
const GLASS: &str = include_str!("../ui/glass.js");
const GLASS_STYLE: &str = include_str!("../ui/glass.css");
const KEYS: &str = include_str!("../ui/keyboard.js");
const TOUCH: &str = include_str!("../ui/touch.js");
const AI: &str = include_str!("../ui/ai.js");
const AI_GLASS: &str = include_str!("../ui/aiglass.js");
const AI_STYLE: &str = include_str!("../ui/ai.css");
const SCRIPT: &str = include_str!("../ui/app.js");

/// The page in one piece.
pub fn html() -> String {
    FRAME.replacen("/*STYLE*/", &format!("{STYLE}{AI_STYLE}{GLASS_STYLE}{LOOKS_STYLE}"), 1).replacen("/*SCRIPT*/", &format!("\"use strict\";\n{LOOKS}{THEMES}\n{ART}\n{GLASS}\n{KEYS}\n{TOUCH}\n{AI_GLASS}\n{AI}\n{SCRIPT}"), 1)
}

/// The colors of the window and of its title bar before the page is there, out of the list of themes.
/// The page works them out more finely once it runs.
pub fn first_colors(theme: &str, day: bool) -> Option<(String, String)> {
    let t = THEMES.split_once(&format!("{{ id: \"{theme}\""))?.1;
    let c: Vec<&str> = t.split_once(if day { " d: \"" } else { " n: \"" })?.1.split('"').next()?.split(' ').collect();
    (c.len() == 9).then(|| (c[2].into(), c[0].into()))
}

/// What the page has to know before it draws anything, so it opens in the right colors.
pub fn look(u: &UiCfg, version: &str) -> String {
    let v = json!({ "theme": u.shown(), "mine": u.theme, "day": u.day, "zoom": u.zoom, "back": u.back, "bar": u.bar, "more": u.more, "version": version });
    format!("window.UI={v}")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Config;
    use crate::engine::Shared;
    use std::sync::atomic::Ordering::Relaxed;

    #[test]
    fn the_page_is_whole() {
        let h = html();
        assert!(!h.contains("/*STYLE*/") && !h.contains("/*SCRIPT*/"));
        assert!(h.contains("const THEMES") && h.contains("function drawHome") && h.contains("#menuback"));
        // One of these inside a script would end it in the middle.
        for part in [THEMES, ART, GLASS, KEYS, TOUCH, AI_GLASS, AI, SCRIPT] {
            assert!(!part.contains("</script"));
        }
        // What the page asks for by name has to be there.
        for id in SCRIPT.split("$(\"#").skip(1).chain(KEYS.split("$(\"#").skip(1)).chain(TOUCH.split("$(\"#").skip(1)).chain(AI.split("$(\"#").skip(1)).filter_map(|s| s.split('"').next()).filter(|s| s.bytes().all(|b| b.is_ascii_alphanumeric())) {
            assert!(FRAME.contains(&format!("id=\"{id}\"")) || SCRIPT.contains(&format!("id: \"{id}\"")) || KEYS.contains(&format!("id: \"{id}\"")) || TOUCH.contains(&format!("id: \"{id}\"")) || THEMES.contains(&format!("id: \"{id}\"")) || AI.contains(&format!("id: \"{id}\"")) || SCRIPT.contains(&format!("id = \"{id}\"")), "nothing is called {id}");
        }
    }

    /// All parts share one script: the same name twice at its top level would stop the whole page.
    #[test]
    fn no_name_is_used_twice() {
        let mut names: Vec<&str> = [THEMES, ART, GLASS, KEYS, TOUCH, AI_GLASS, AI, SCRIPT].iter().flat_map(|p| p.lines()).filter_map(|l| ["const ", "let ", "function ", "class "].iter().find_map(|k| l.strip_prefix(k))).filter_map(|l| l.split(|c: char| !(c.is_ascii_alphanumeric() || c == '_' || c == '$')).next()).filter(|n| !n.is_empty()).collect();
        let all = names.len();
        names.sort();
        let twice: Vec<_> = names.windows(2).filter(|w| w[0] == w[1]).map(|w| w[0]).collect();
        assert!(all > 300 && twice.is_empty(), "{twice:?}");
    }

    #[test]
    fn the_first_theme_is_a_real_one() {
        let u = UiCfg::default();
        assert!(THEMES.contains(&format!("id: \"{}\"", u.theme)));
        assert!(look(&u, "4.0.0").starts_with("window.UI={"));
    }

    /// Every theme has colors, drawings and a landscape that exist, and a name of its own.
    #[test]
    fn every_theme_is_whole() {
        let after = |l: &str, key: &str| l.split_once(&format!("{key}: \"")).and_then(|(_, r)| r.split_once('"')).map(|(v, _)| v.to_string());
        let list = THEMES.split_once("const THEMES = [").unwrap().1.split_once("\n];").unwrap().0;
        let motifs = THEMES.split_once("const MOTIF = {").unwrap().1.split_once("\n};").unwrap().0;
        let scenes = ART.split_once("const SCENES = {").unwrap().1.split_once("\n};").unwrap().0;
        let things = ART.split_once("const THINGS = {").unwrap().1;
        let mut ids = vec![];
        for t in list.split("{ id: ").skip(1).map(|t| format!("id: {t}")) {
            let id = after(&t, "id").unwrap();
            for k in ["n", "d"] {
                let c = after(&t, &format!(" {k}")).unwrap();
                assert_eq!(c.split(' ').filter(|c| crate::config::rgb(c).is_some()).count(), 9, "{id}: {c}");
            }
            assert!(motifs.contains(&format!("{}: [", after(&t, "motif").unwrap())), "{id}: no such drawings");
            if let Some(p) = after(&t, "pic") {
                assert!(crate::loops::LOOPS.iter().any(|l| p == format!("ivy:{}", l.id)), "{id}: no loop {p}");
            }
            let scene = after(scenes, &format!(" {id}")).unwrap_or_else(|| panic!("{id} has no landscape"));
            for w in scene.split(' ') {
                assert!(things.contains(&format!("\n  {}(g", w.split(':').next().unwrap())), "{id}: nobody paints {w}");
            }
            ids.push(id);
        }
        assert!(ids.len() >= 50);
        ids.sort();
        ids.dedup();
        assert_eq!(ids.len(), list.matches("{ id: ").count());
    }

    #[test]
    fn the_look_disturbs_no_light() {
        let sh = Shared::default();
        let rev = sh.rev.load(Relaxed);
        sh.look(|u| u.take(&json!({ "theme": "pinkie", "day": true, "back": "#fdeef4", "bar": "#f5b7d0", "more": { "card": 1.2 } })));
        assert_eq!((sh.rev.load(Relaxed), sh.look_rev.load(Relaxed)), (rev, 1));
        // The same again is no change.
        sh.look(|u| u.take(&json!({ "theme": "pinkie", "day": true })));
        assert_eq!(sh.look_rev.load(Relaxed), 1);
        let text = serde_json::to_string(&*sh.cfg.lock().unwrap()).unwrap();
        let back = serde_json::from_str::<Config>(&text).unwrap().tidy().ui;
        assert_eq!((back.theme.as_str(), back.day, back.more["card"].as_f64()), ("pinkie", true, Some(1.2)));
    }

    #[test]
    fn nonsense_is_put_right() {
        let mut u = UiCfg { theme: "<b>".into(), zoom: 99.0, back: "red".into(), w: f64::NAN, h: 3.0, ..Default::default() };
        u.more.insert("x".into(), json!("y".repeat(30_000)));
        u.tidy();
        assert_eq!((u.theme.as_str(), u.zoom, u.back.as_str(), u.w, u.h), ("trixie", 2.5, "#191237", 1280.0, 440.0));
        assert!(u.more.is_empty());
        // Settings from before this version have no look yet.
        assert_eq!(serde_json::from_str::<Config>("{}").unwrap().ui.theme, "trixie");
    }

    #[test]
    fn no_preset_changes_ones_own_look() {
        let sh = Shared::default();
        sh.change(|c| c.mine.tidy());
        crate::mine::load(&sh, 0);
        sh.look(|u| u.theme = "luna".into());
        crate::mine::load(&sh, 1);
        crate::mine::load(&sh, 0);
        crate::presets::apply(&sh, "fire");
        // What a preset brings lies over it (outfit.rs).
        assert_eq!(sh.cfg.lock().unwrap().ui.theme, "luna");
        assert_eq!(first_colors("trixie", false), Some(("#191237".into(), "#4a3596".into())));
        assert_eq!((first_colors("cotton", true), first_colors("own", true)), (Some(("#fff7fc".into(), "#ffcbe6".into())), None));
    }
}
