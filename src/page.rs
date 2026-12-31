//! The window's page: its frame, its styles, the themes and what it does, put together out of `ui/`.
use crate::config::UiCfg;
use serde_json::json;

const FRAME: &str = include_str!("../ui/index.html");
const STYLE: &str = include_str!("../ui/style.css");
const THEMES: &str = include_str!("../ui/themes.js");
const KEYS: &str = include_str!("../ui/keyboard.js");
const TOUCH: &str = include_str!("../ui/touch.js");
const SCRIPT: &str = include_str!("../ui/app.js");

/// The page in one piece.
pub fn html() -> String {
    FRAME.replacen("/*STYLE*/", STYLE, 1).replacen("/*SCRIPT*/", &format!("\"use strict\";\n{THEMES}\n{KEYS}\n{TOUCH}\n{SCRIPT}"), 1)
}

/// What the page has to know before it draws anything, so it opens in the right colors.
pub fn look(u: &UiCfg, version: &str) -> String {
    let v = json!({ "theme": u.theme, "day": u.day, "zoom": u.zoom, "back": u.back, "bar": u.bar, "more": u.more, "version": version });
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
        for part in [THEMES, KEYS, TOUCH, SCRIPT] {
            assert!(!part.contains("</script"));
        }
        // What the page asks for by name has to be there.
        for id in SCRIPT.split("$(\"#").skip(1).chain(KEYS.split("$(\"#").skip(1)).chain(TOUCH.split("$(\"#").skip(1)).filter_map(|s| s.split('"').next()).filter(|s| s.bytes().all(|b| b.is_ascii_alphanumeric())) {
            assert!(FRAME.contains(&format!("id=\"{id}\"")) || SCRIPT.contains(&format!("id: \"{id}\"")) || KEYS.contains(&format!("id: \"{id}\"")) || TOUCH.contains(&format!("id: \"{id}\"")) || THEMES.contains(&format!("id: \"{id}\"")) || SCRIPT.contains(&format!("id = \"{id}\"")), "nothing is called {id}");
        }
    }

    #[test]
    fn the_first_theme_is_a_real_one() {
        let u = UiCfg::default();
        assert!(THEMES.contains(&format!("id: \"{}\"", u.theme)));
        assert!(look(&u, "4.0.0").starts_with("window.UI={"));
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
    fn no_preset_carries_the_look() {
        let sh = Shared::default();
        sh.change(|c| c.mine.tidy());
        crate::mine::load(&sh, 0);
        sh.look(|u| u.theme = "luna".into());
        crate::mine::load(&sh, 1);
        crate::mine::load(&sh, 0);
        crate::presets::apply(&sh, "fire");
        assert_eq!(sh.cfg.lock().unwrap().ui.theme, "luna");
    }
}
