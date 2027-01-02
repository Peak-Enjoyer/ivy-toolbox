//! IVY AI: Claude wears the theme and the liquid glass of this window while it lies in it.
//!
//! Claude Code lets small add-ons ("mods") set its colors and what is drawn behind it. Ours is in `assets/claude-mod`, and is
//! only put into the user's folder for such add-ons when they switch it on. We write two files for it into `data/claude`:
//! `look.json`, what Claude shall wear (made by `ui/aiglass.js`), and `now.json`, whether it lies in our window right now.
//! Nothing comes back.
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

const FILES: [(&str, &str); 6] = [
    (".claude-plugin/plugin.json", include_str!("../assets/claude-mod/.claude-plugin/plugin.json")),
    ("hooks/hooks.json", include_str!("../assets/claude-mod/hooks/hooks.json")),
    ("hooks/register.tsx", include_str!("../assets/claude-mod/hooks/register.tsx")),
    ("hooks/water.ts", include_str!("../assets/claude-mod/hooks/water.ts")),
    ("hooks/make-colors.js", include_str!("../assets/claude-mod/hooks/make-colors.js")),
    ("hooks/make-colors.d.ts", include_str!("../assets/claude-mod/hooks/make-colors.d.ts")),
];
const WHERE: &str = "where.json";

/// Claude lies in our window, the switch is on, and which look it is.
static NOW: Mutex<(bool, bool, u64)> = Mutex::new((false, false, 0));

fn folder() -> PathBuf {
    crate::config::dir().join("claude")
}

/// Where Claude Code looks for the user's own add-ons. Only this one folder in there is ours.
fn home() -> Option<PathBuf> {
    let claude = std::env::var_os("CLAUDE_CONFIG_DIR").map(PathBuf::from).or_else(|| Some(PathBuf::from(std::env::var_os("USERPROFILE")?).join(".claude")))?;
    Some(claude.join("skills").join("ivy-look"))
}

fn millis() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64)
}

/// Never half a file: written beside it first.
fn put(to: &Path, text: &str) -> std::io::Result<()> {
    if let Some(d) = to.parent() {
        std::fs::create_dir_all(d)?;
    }
    let new = to.with_extension("new");
    std::fs::write(&new, text)?;
    std::fs::rename(new, to)
}

fn tell(at: &Path, inside: bool, rev: u64) {
    let _ = put(&at.join("now.json"), &json!({ "inside": inside, "rev": rev.to_string(), "beat": millis() }).to_string());
}

/// Claude came into our window or left it; also every few seconds while it is there, so a crash here is noticed there.
pub fn inside(v: bool) {
    let mut n = NOW.lock().unwrap();
    let was = n.0 && n.1;
    n.0 = v;
    if n.0 && n.1 || was {
        tell(&folder(), n.0 && n.1 && n.2 != 0, n.2);
    }
}

/// What Claude shall wear.
pub fn look(v: &Value) {
    let mut n = NOW.lock().unwrap();
    if v.is_object() && put(&folder().join("look.json"), &v.to_string()).is_ok() {
        n.2 = millis().max(n.2 + 1);
        tell(&folder(), n.0 && n.1, n.2);
    }
}

/// The switch. On: our add-on is laid into its folder, or brought up to date. Off: Claude undresses, but the add-on stays, so
/// that on again works at once in every open chat; a chat only takes on an add-on when it starts.
pub fn switch(v: bool) -> std::io::Result<()> {
    let to = home().ok_or(std::io::ErrorKind::NotFound)?;
    let done = if v { lay(&to, &folder()) } else { Ok(()) };
    let mut n = NOW.lock().unwrap();
    n.1 = v && done.is_ok();
    tell(&folder(), n.0 && n.1 && n.2 != 0, n.2);
    done
}

/// At the start of the program. With the switch on, our add-on is brought up to date; what was said before a crash is taken back.
pub fn begin(on: bool) {
    if on {
        let _ = switch(true);
    } else {
        if installed() {
            let _ = lay(&home().unwrap_or_default(), &folder());
        }
        if folder().join("now.json").is_file() {
            tell(&folder(), false, 0);
        }
    }
}

/// Is our add-on in its folder?
pub fn installed() -> bool {
    home().is_some_and(|h| h.join("hooks/register.tsx").is_file())
}

/// Takes our add-on out again.
pub fn remove() -> std::io::Result<()> {
    switch(false)?;
    clear(&home().ok_or(std::io::ErrorKind::NotFound)?)
}

fn lay(to: &Path, look: &Path) -> std::io::Result<()> {
    let at = json!({ "folder": look.to_string_lossy().replace('\\', "/") }).to_string();
    for (name, text) in FILES.iter().map(|(n, t)| (*n, *t)).chain([(WHERE, at.as_str())]) {
        let f = to.join(name);
        // Untouched if it is the same already: Claude loads an add-on again when one of its files is written.
        if std::fs::read_to_string(&f).ok().as_deref() != Some(text) {
            put(&f, text)?;
        }
    }
    Ok(())
}

/// Takes away what `lay` put there and nothing else. A folder with something else in it stays.
fn clear(to: &Path) -> std::io::Result<()> {
    for name in FILES.iter().map(|f| f.0).chain([WHERE]) {
        match std::fs::remove_file(to.join(name)) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(e),
            _ => {}
        }
    }
    for d in ["hooks", ".claude-plugin", ""] {
        let _ = std::fs::remove_dir(to.join(d));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn comes_and_goes_without_a_trace() {
        let base = std::env::temp_dir().join(format!("ivy-wear-{}", std::process::id()));
        let to = base.join("ivy-look");
        lay(&to, Path::new(r"C:\a b\data\claude")).unwrap();
        let at: Value = serde_json::from_str(&std::fs::read_to_string(to.join(WHERE)).unwrap()).unwrap();
        assert_eq!(at["folder"], "C:/a b/data/claude");
        assert!(FILES.iter().all(|(n, t)| std::fs::read_to_string(to.join(n)).unwrap() == *t));
        // Once more: nothing is written anew.
        let when = || std::fs::metadata(to.join("hooks/water.ts")).unwrap().modified().unwrap();
        let was = when();
        std::thread::sleep(std::time::Duration::from_millis(30));
        lay(&to, Path::new(r"C:\a b\data\claude")).unwrap();
        assert_eq!(when(), was);
        // Something of the user's own in there is left alone.
        std::fs::write(to.join("mine.txt"), "x").unwrap();
        clear(&to).unwrap();
        assert!(to.join("mine.txt").is_file() && !to.join("hooks").exists());
        std::fs::remove_file(to.join("mine.txt")).unwrap();
        clear(&to).unwrap();
        assert!(!to.exists());
        let _ = std::fs::remove_dir(&base);
    }

    #[test]
    fn says_how_it_is() {
        let at = std::env::temp_dir().join(format!("ivy-now-{}", std::process::id()));
        tell(&at, true, 7);
        let v: Value = serde_json::from_str(&std::fs::read_to_string(at.join("now.json")).unwrap()).unwrap();
        assert!(v["inside"] == true && v["rev"] == "7" && v["beat"].as_u64().unwrap() > 1_700_000_000_000);
        std::fs::remove_dir_all(&at).unwrap();
    }
}
