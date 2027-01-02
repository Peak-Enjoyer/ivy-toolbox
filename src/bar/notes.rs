//! Notifications, "do not disturb" and the focus timer for the glass panel of the clock.
//! What stands in the notifications stays in this program: it is never written down.
use super::quick::{picture, Ask, Tell};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use windows::core::{interface, w, Interface, IUnknown, IUnknown_Vtbl, GUID, HRESULT, HSTRING, PCWSTR, PWSTR};
use windows::Foundation::Size;
use windows::Storage::Streams::IRandomAccessStreamReference;
use windows::Win32::Media::Audio::{PlaySoundW, SND_ALIAS, SND_ASYNC, SND_NODEFAULT};
use windows::Win32::System::Com::*;
use windows::UI::Notifications::Management::{UserNotificationListener, UserNotificationListenerAccessStatus};
use windows::UI::Notifications::{NotificationKinds, UserNotification};

/// "Do not disturb". Windows has no open way to it; this is the one its own panel uses.
#[interface("6bff4732-81ec-4ffb-ae67-b6c1bc29631f")]
unsafe trait IQuietHoursSettings: IUnknown {
    unsafe fn profile(&self, p: *mut PWSTR) -> HRESULT;
    unsafe fn set_profile(&self, p: PCWSTR) -> HRESULT;
}
const QUIET: GUID = GUID::from_u128(0xf53321fa_34f8_4b7f_b9a3_361877cb94cf);

fn settings() -> Option<IQuietHoursSettings> {
    unsafe { CoCreateInstance(&QUIET, None, CLSCTX_LOCAL_SERVER) }.ok()
}

/// None if Windows does not say.
pub fn quiet() -> Option<bool> {
    unsafe {
        let mut p = PWSTR::null();
        settings()?.profile(&mut p).ok().ok()?;
        if p.is_null() {
            return None;
        }
        let s = p.to_string().unwrap_or_default();
        CoTaskMemFree(Some(p.0 as *const _));
        Some(!s.ends_with(".Unrestricted"))
    }
}

pub fn set_quiet(on: bool) -> bool {
    let name = if on { w!("Microsoft.QuietHoursProfile.PriorityOnly") } else { w!("Microsoft.QuietHoursProfile.Unrestricted") };
    settings().is_some_and(|s| unsafe { s.set_profile(name) }.is_ok())
}

fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0)
}

/// Windows counts tenths of microseconds since 1601.
fn since_1970(t: i64) -> u64 {
    (t / 10_000 - 11_644_473_600_000).max(0) as u64
}

// ---- the focus timer

/// A running focus time. It is kept in a file, so "do not disturb" goes off again at its end even
/// if the bar was closed meanwhile.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
struct Focus {
    from: u64,
    until: u64,
    /// "do not disturb" was on before, so it stays on afterwards
    quiet: bool,
}

fn file() -> PathBuf {
    super::dir().join("focus.json")
}

fn keep(f: Option<Focus>) {
    match f {
        Some(f) => {
            let _ = std::fs::create_dir_all(super::dir());
            let _ = std::fs::write(file(), serde_json::to_string(&f).unwrap_or_default());
        }
        None => {
            let _ = std::fs::remove_file(file());
        }
    }
}

// ---- the thread

#[derive(Clone, Debug, PartialEq, Serialize)]
struct Note {
    id: u32,
    title: String,
    text: String,
    at: u64,
}

/// The notifications of one app, the newest first.
#[derive(Clone, Debug, PartialEq, Serialize)]
struct Group {
    app: String,
    name: String,
    notes: Vec<Note>,
}

fn add(all: &mut Vec<Group>, app: String, name: String, n: Note) {
    match all.iter_mut().find(|g| g.app == app && g.name == name) {
        Some(g) => g.notes.push(n),
        None => all.push(Group { app, name, notes: vec![n] }),
    }
}

fn in_order(all: &mut [Group]) {
    all.iter_mut().for_each(|g| g.notes.sort_by(|a, b| b.at.cmp(&a.at)));
    all.sort_by_key(|g| std::cmp::Reverse(g.notes.first().map_or(0, |n| n.at)));
}

fn read(n: &UserNotification) -> Option<Note> {
    let t = n.Notification().and_then(|n| n.Visual()).and_then(|v| v.GetBinding(&HSTRING::from("ToastGeneric"))).and_then(|b| b.GetTextElements()).ok()?;
    let mut lines = t.into_iter().filter_map(|t| t.Text().ok()).map(|t| t.to_string_lossy().trim().to_string()).filter(|t| !t.is_empty());
    let title = lines.next()?;
    Some(Note { id: n.Id().ok()?, title, text: lines.collect::<Vec<_>>().join("\n").chars().take(600).collect(), at: since_1970(n.CreationTime().ok()?.UniversalTime) })
}

struct Notes {
    tell: Tell,
    ear: Option<UserNotificationListener>,
    open: bool,
    /// apps whose picture the page has
    pics: HashSet<String>,
    /// what was read already, as Windows takes its time: app, name, notification
    known: HashMap<(u32, i64), Option<(String, String, Note)>>,
    /// notifications from before this moment have been looked at
    looked: u64,
    said: Value,
    dot: Option<bool>,
    focus: Option<Focus>,
}

pub(super) fn run(tell: Tell, rx: Receiver<Ask>) {
    let focus = std::fs::read(file()).ok().and_then(|b| serde_json::from_slice(&b).ok());
    let mut n = Notes { tell, ear: None, open: false, pics: HashSet::new(), known: HashMap::new(), looked: now(), said: Value::Null, dot: None, focus };
    if let Ok(l) = UserNotificationListener::Current() {
        if l.GetAccessStatus().is_ok_and(|a| a == UserNotificationListenerAccessStatus::Allowed) || l.RequestAccessAsync().and_then(|a| a.join()).is_ok_and(|a| a == UserNotificationListenerAccessStatus::Allowed) {
            n.ear = Some(l);
        }
    }
    loop {
        n.tick();
        if n.open {
            n.show();
        } else {
            n.peek();
        }
        // Closed it only looks now and then, for the dot at the clock.
        let mut wait = Duration::from_millis(if n.open { 900 } else { 5000 });
        if let Some(f) = n.focus {
            wait = wait.min(Duration::from_millis(f.until.saturating_sub(now()).max(50)));
        }
        let first = match rx.recv_timeout(wait) {
            Ok(a) => Some(a),
            Err(RecvTimeoutError::Timeout) => None,
            Err(_) => return,
        };
        for a in first.into_iter().chain(rx.try_iter()) {
            match a {
                Ask::Look(p) => {
                    n.open = p.is_some();
                    // The page may be a new one; and what is open has been seen.
                    (n.said, n.looked, n.dot) = (Value::Null, now(), None);
                    n.pics.clear();
                }
                Ask::Do(v) => n.act(&v),
            }
        }
    }
}

impl Notes {
    fn all(&self) -> Vec<UserNotification> {
        self.ear.as_ref().and_then(|l| l.GetNotificationsAsync(NotificationKinds::Toast).ok()).and_then(|a| a.join().ok()).into_iter().flatten().collect()
    }

    fn peek(&mut self) {
        let new = self.all().iter().any(|n| n.CreationTime().is_ok_and(|t| since_1970(t.UniversalTime) > self.looked));
        if self.dot != Some(new) {
            self.dot = Some(new);
            (self.tell)(json!({ "dot": new, "focus": self.timer() }));
        }
    }

    fn timer(&self) -> Value {
        self.focus.map_or(Value::Null, |f| json!({ "from": f.from, "until": f.until }))
    }

    fn show(&mut self) {
        let mut list: Vec<Group> = vec![];
        let mut known = HashMap::new();
        for n in self.all() {
            let (Ok(id), Ok(at)) = (n.Id(), n.CreationTime()) else { continue };
            let key = (id, at.UniversalTime);
            let it = self.known.remove(&key).unwrap_or_else(|| {
                let look = n.AppInfo().ok();
                let app = look.as_ref().and_then(|i| i.AppUserModelId().ok()).map(|a| a.to_string_lossy()).unwrap_or_default();
                let name = look.and_then(|i| i.DisplayInfo().ok()).and_then(|d| d.DisplayName().ok()).map(|n| n.to_string_lossy()).unwrap_or_default();
                read(&n).map(|note| (app, name, note))
            });
            if let Some((app, name, note)) = &it {
                if !app.is_empty() && self.pics.insert(app.clone()) {
                    let logo = n.AppInfo().and_then(|i| i.DisplayInfo()).and_then(|d| d.GetLogo(Size { Width: 64.0, Height: 64.0 }));
                    if let Some(pic) = logo.ok().and_then(|r| r.cast::<IRandomAccessStreamReference>().ok()).and_then(|r| picture(&r, true)) {
                        (self.tell)(json!({ "note_pic": [app, pic] }));
                    }
                }
                add(&mut list, app.clone(), name.clone(), note.clone());
            }
            known.insert(key, it);
        }
        self.known = known;
        in_order(&mut list);
        let v = json!({ "allowed": self.ear.is_some(), "list": list, "quiet": quiet(), "focus": self.timer() });
        if v != self.said {
            (self.tell)(json!({ "notes": v, "dot": false }));
            self.said = v;
        }
    }

    fn tick(&mut self) {
        if self.focus.is_some_and(|f| now() >= f.until) {
            // One that ended while the bar was closed is not rung for any more.
            let late = self.focus.is_some_and(|f| now() > f.until + 60_000);
            self.end();
            if !late {
                unsafe {
                    let _ = PlaySoundW(w!("Notification.Default"), None, SND_ALIAS | SND_ASYNC | SND_NODEFAULT);
                }
                (self.tell)(json!({ "focus_done": true }));
            }
        }
    }

    fn end(&mut self) {
        if let Some(f) = self.focus.take() {
            if !f.quiet && quiet() == Some(true) {
                set_quiet(false);
            }
        }
        keep(None);
        self.said = Value::Null;
        (self.tell)(json!({ "focus": null }));
    }

    fn act(&mut self, m: &Value) {
        let id = m["id"].as_u64().unwrap_or(0) as u32;
        match m["do"].as_str().unwrap_or("") {
            "quiet" => {
                set_quiet(m["v"].as_bool().unwrap_or(false));
            }
            "away" => {
                if let Some(l) = &self.ear {
                    let _ = l.RemoveNotification(id);
                }
            }
            // Only what is on the page is taken away, not what came in this very moment.
            "away_all" => {
                for id in m["ids"].as_array().into_iter().flatten().filter_map(|i| i.as_u64()) {
                    if let Some(l) = &self.ear {
                        let _ = l.RemoveNotification(id as u32);
                    }
                }
            }
            "focus" => {
                let min = m["min"].as_u64().unwrap_or(30).clamp(1, 240);
                let was = self.focus.map_or_else(|| quiet().unwrap_or(false), |f| f.quiet);
                self.focus = Some(Focus { from: now(), until: now() + min * 60_000, quiet: was });
                keep(self.focus);
                set_quiet(true);
                (self.tell)(json!({ "focus": self.timer() }));
            }
            "focus_end" => self.end(),
            _ => {}
        }
        self.said = Value::Null;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn notes_stand_with_their_app_and_the_newest_first() {
        let n = |id, at| Note { id, title: "t".into(), text: String::new(), at };
        let mut all = vec![];
        for (app, id, at) in [("a", 1, 10), ("b", 2, 30), ("a", 3, 20), ("", 4, 5)] {
            add(&mut all, app.into(), app.to_uppercase(), n(id, at));
        }
        in_order(&mut all);
        assert_eq!(all.iter().map(|g| (g.app.as_str(), g.notes.iter().map(|n| n.id).collect::<Vec<_>>())).collect::<Vec<_>>(), [("b", vec![2]), ("a", vec![3, 1]), ("", vec![4])]);
    }

    #[test]
    fn the_time_of_windows() {
        assert_eq!(since_1970(133_485_408_000_000_000), 1_704_067_200_000);
        assert_eq!(since_1970(0), 0);
    }

    /// Reads the notifications (only how many, never what) and switches "do not disturb" once and back.
    #[test]
    #[ignore]
    fn real_notes() {
        let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
        let all: std::sync::Arc<std::sync::Mutex<Vec<Value>>> = Default::default();
        let a = all.clone();
        let mut n = Notes { tell: std::sync::Arc::new(move |v| a.lock().unwrap().push(v)), ear: UserNotificationListener::Current().ok(), open: true, pics: HashSet::new(), known: HashMap::new(), looked: 0, said: Value::Null, dot: None, focus: None };
        for _ in 0..2 {
            let t = std::time::Instant::now();
            n.show();
            println!("shown in {} ms", t.elapsed().as_millis());
        }
        let t = std::time::Instant::now();
        n.peek();
        println!("looked in {} ms", t.elapsed().as_millis());
        let l = n.said["list"].as_array().cloned().unwrap_or_default();
        println!("{} from Windows, {} shown, {} apps, {} without a name, {} without an id, {} pictures", n.all().len(), l.iter().map(|g| g["notes"].as_array().unwrap().len()).sum::<usize>(), l.len(), l.iter().filter(|g| g["name"] == "").count(), l.iter().filter(|g| g["app"] == "").count(), all.lock().unwrap().iter().filter(|v| !v["note_pic"].is_null()).count());
        let was = quiet().expect("Windows does not say");
        assert!(set_quiet(!was));
        std::thread::sleep(Duration::from_millis(400));
        let other = quiet();
        assert!(set_quiet(was));
        std::thread::sleep(Duration::from_millis(400));
        println!("quiet {was}, switched to {other:?}, and back to {:?}", quiet());
        assert_eq!((other, quiet()), (Some(!was), Some(was)));
    }
}
