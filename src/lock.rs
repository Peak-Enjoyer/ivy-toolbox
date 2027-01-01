//! The lock screen of the phone: the power button beside the preview wakes the phone and opens it with its code.
//! Android hides the page for the code from the PC (it is black there), so nobody can type it in the preview.
//!
//! The code is typed once by the user, and kept encrypted by Windows for this Windows account on this PC, in
//! `data/touch`, which is never uploaded. It is in no settings, no state for the page, no command line and no log.
//! It is tried once: if the phone does not open, it is left alone until the user types the code again, or a few
//! wrong tries would lock the user out.
use crate::adb;
use std::path::PathBuf;
use std::time::Duration;
use windows::Win32::Foundation::{LocalFree, HLOCAL};
use windows::Win32::Security::Cryptography::{CryptProtectData, CryptUnprotectData, CRYPTPROTECT_UI_FORBIDDEN, CRYPT_INTEGER_BLOB};

/// A code in memory. It is wiped when it is not needed any more, and cannot be printed.
pub struct Code(Vec<u8>);

impl Code {
    /// Digits and plain letters only: it becomes part of a command on the phone.
    pub fn new(s: &str) -> Option<Code> {
        ((4..=32).contains(&s.len()) && s.bytes().all(|b| b.is_ascii_alphanumeric())).then(|| Code(s.as_bytes().to_vec()))
    }

    fn text(&self) -> &str {
        std::str::from_utf8(&self.0).unwrap_or("")
    }
}

impl Drop for Code {
    fn drop(&mut self) {
        for b in &mut self.0 {
            unsafe { std::ptr::write_volatile(b, 0) };
        }
    }
}

fn file() -> PathBuf {
    adb::dir().join("code.bin")
}

/// Is there while the code is being tried, and stays when it did not work.
fn tried() -> PathBuf {
    adb::dir().join("code.tried")
}

fn blob(b: &[u8]) -> CRYPT_INTEGER_BLOB {
    CRYPT_INTEGER_BLOB { cbData: b.len() as u32, pbData: b.as_ptr() as *mut u8 }
}

/// Windows' own encryption for this account. `phone` goes into it, so a code never fits another phone.
fn crypt(data: &[u8], phone: &str, lock: bool) -> Option<Vec<u8>> {
    let salt = format!("IVY Touch {phone}");
    let (i, s, mut o) = (blob(data), blob(salt.as_bytes()), CRYPT_INTEGER_BLOB::default());
    unsafe {
        if lock {
            CryptProtectData(&i, None, Some(&s), None, None, CRYPTPROTECT_UI_FORBIDDEN, &mut o).ok()?;
        } else {
            CryptUnprotectData(&i, None, Some(&s), None, None, CRYPTPROTECT_UI_FORBIDDEN, &mut o).ok()?;
        }
        let bytes = std::slice::from_raw_parts_mut(o.pbData, o.cbData as usize);
        let v = bytes.to_vec();
        for b in bytes {
            std::ptr::write_volatile(b, 0);
        }
        LocalFree(Some(HLOCAL(o.pbData as *mut _)));
        Some(v)
    }
}

pub fn save(c: &Code, phone: &str) -> bool {
    let _ = std::fs::remove_file(tried());
    crypt(&c.0, phone, true).is_some_and(|b| std::fs::write(file(), b).is_ok())
}

pub fn load(phone: &str) -> Option<Code> {
    crypt(&std::fs::read(file()).ok()?, phone, false).map(Code)
}

pub fn there() -> bool {
    file().is_file()
}

pub fn failed() -> bool {
    tried().is_file()
}

pub fn forget() {
    let _ = std::fs::remove_file(file());
    let _ = std::fs::remove_file(tried());
}

/// What came of it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Came {
    /// it was open and in use, so the button put it to sleep
    Asleep,
    /// it is open now
    Open,
    /// the code was given and it is still locked
    Closed,
    /// a call, an alarm or the camera lies in front of the lock screen; nothing was typed
    Covered,
    /// no answer
    Nothing,
}

/// The words every use of it begins with.
const LOOK: &str = "lk() { dumpsys window policy 2>/dev/null | grep -q -E '^ *showing=true'; }; \
    up() { dumpsys power 2>/dev/null | grep -m1 mWakefulness= | grep -q Awake; }; \
    cov() { dumpsys window policy 2>/dev/null | grep -q mKeyguardOccluded=true; }";

/// The power button, all in one go on the phone. The code is typed only when the lock screen is showing at that very moment:
/// anywhere else the digits would land in a message or a search.
fn script(code: &str) -> String {
    format!(
        "{LOOK}; if up && ! lk; then input keyevent POWER; echo ivy:asleep; exit; fi; \
        up || {{ input keyevent WAKEUP; sleep 0.6; }}; lk || {{ echo ivy:open; exit; }}; \
        if cov; then echo ivy:covered; exit; fi; wm dismiss-keyguard; sleep 0.9; lk || {{ echo ivy:open; exit; }}; \
        if cov; then echo ivy:covered; exit; fi; input text {code}; sleep 0.4; lk && input keyevent ENTER; \
        i=0; while [ $i -lt 14 ]; do lk || {{ echo ivy:open; exit; }}; sleep 0.25; i=$((i+1)); done; echo ivy:closed; exit\n"
    )
}

fn came(said: &str) -> Came {
    match said.lines().rev().find_map(|l| l.trim().strip_prefix("ivy:")) {
        Some("asleep") => Came::Asleep,
        Some("open") => Came::Open,
        Some("closed") => Came::Closed,
        Some("covered") => Came::Covered,
        _ => Came::Nothing,
    }
}

/// Presses the power button: an open phone goes to sleep, a sleeping or locked one is woken and opened.
pub fn press(serial: &str, c: &Code) -> Came {
    // Written down before, so that even a crash in the middle leaves it at one try.
    let _ = std::fs::write(tried(), b"");
    let r = came(&adb::tell(serial, &script(c.text()), Duration::from_secs(14)));
    if r != Came::Closed {
        let _ = std::fs::remove_file(tried());
    }
    r
}

/// Asks the phone whether this is its code, without opening it. Nothing: it cannot say.
pub fn right(serial: &str, c: &Code) -> Option<bool> {
    // What it answers may repeat the code, so it goes no further than this.
    let said = adb::tell(serial, &format!("cmd lock_settings verify --old {} 2>&1; exit\n", c.text()), Duration::from_secs(6)).to_lowercase();
    if said.contains("verified successfully") {
        Some(true)
    } else if said.contains("didn't match") || said.contains("did not match") || said.contains("incorrect") {
        Some(false)
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_codes_that_can_do_no_harm() {
        for good in ["0000", "000000", "abcD12"] {
            assert!(Code::new(good).is_some());
        }
        for bad in ["", "123", "12 34", "1234;reboot", "$(id)", "1234\n", "é1234", &"1".repeat(33)] {
            assert!(Code::new(bad).is_none(), "{bad}");
        }
    }

    #[test]
    fn windows_keeps_it() {
        let c = Code::new("000000").unwrap();
        let b = crypt(&c.0, "adb-one", true).unwrap();
        assert!(!b.windows(6).any(|w| w == b"000000"));
        assert_eq!(crypt(&b, "adb-one", false).unwrap(), b"000000");
        // For another phone it is of no use.
        assert!(crypt(&b, "adb-two", false).is_none() && crypt(b"nonsense", "adb-one", false).is_none());
    }

    #[test]
    fn typed_only_on_the_lock_screen() {
        let s = script("0000");
        assert_eq!(s.matches("input text").count(), 1);
        // The last thing before it is a look at what is showing and what lies in front of it.
        let before = s.split("input text").next().unwrap();
        assert!(before.trim_end().ends_with("if cov; then echo ivy:covered; exit; fi;") && before.contains("sleep 0.9; lk || { echo ivy:open; exit; }"));
        assert_eq!(s.lines().count(), 1);
    }

    #[test]
    fn reads_what_came_of_it() {
        assert_eq!(["ivy:open\r\n", "x\nivy:closed", "ivy:asleep", "ivy:covered\n", "error: device offline", ""].map(came), [Came::Open, Came::Closed, Came::Asleep, Came::Covered, Came::Nothing, Came::Nothing]);
    }

    /// `IVY_SERIAL=address cargo test --lib -- --ignored --nocapture rehearsal`: the real words on the real phone, but with every command that
    /// would do something replaced, so nothing is pressed or typed. What the lock screen says is played.
    #[test]
    #[ignore]
    fn rehearsal() {
        let Some(serial) = std::env::var_os("IVY_SERIAL").and_then(|s| s.into_string().ok()) else { return };
        let play = |awake: &str, showing: [&str; 2], covered: &str| {
            let stand_ins = format!(
                "n=/data/local/tmp/ivy_rehearsal; echo 0 > $n; input() {{ echo \"did: input $*\"; case \"$1\" in text) echo 1 > $n;; esac; }}; wm() {{ echo \"did: wm $*\"; }}; sleep() {{ :; }}; \
                dumpsys() {{ case \"$1\" in power) echo mWakefulness={awake};; *) if [ $(cat $n) = 0 ]; then echo ' showing={}'; else echo ' showing={}'; fi; echo mKeyguardOccluded={covered};; esac; }}; ",
                showing[0], showing[1]
            );
            let said = adb::tell(&serial, &(stand_ins + &script("0000")), Duration::from_secs(20));
            println!("{}", said.replace('\n', " | "));
            (came(&said), said.contains("did: input text"), said.contains("keyevent POWER"))
        };
        assert_eq!(play("Awake", ["false", "false"], "false"), (Came::Asleep, false, true));
        assert_eq!(play("Asleep", ["true", "false"], "false"), (Came::Open, true, false));
        assert_eq!(play("Awake", ["true", "true"], "false"), (Came::Closed, true, false));
        assert_eq!(play("Asleep", ["true", "true"], "true"), (Came::Covered, false, false));
        assert_eq!(play("Asleep", ["false", "false"], "false"), (Came::Open, false, false));
    }
}
