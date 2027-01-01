//! Runs the two programs IVY Touch builds on, scrcpy and the adb that comes with it, and fetches them.
//!
//! Neither is part of IVY Toolbox. The official release is downloaded from its makers when it is
//! needed for the first time, and used only if every byte is the published one.
//! adb runs on a port of its own, so it never gets in the way of another adb on this PC, and
//! never touches a phone on a cable.
use std::io::{BufRead, BufReader, Read, Write};
use std::os::windows::io::AsRawHandle;
use std::os::windows::process::CommandExt;
use std::path::PathBuf;
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};
use windows::core::PCWSTR;
use windows::Win32::Foundation::HANDLE;
use windows::Win32::System::JobObjects::*;

pub const VERSION: &str = "5.2";
const URL: &str = "https://github.com/Genymobile/scrcpy/releases/download/v5.2/scrcpy-win64-v5.2.zip";
const SHA256: &str = "f5f70ed1f7fa09577f1b6d79743623bfd52f325c5e4d3c37eec6771d8234e0fa";
const BYTES: u64 = 11_573_683;
/// the usual one is 5037
const PORT: &str = "5137";
const NO_WINDOW: u32 = 0x0800_0000;

/// What belongs to the phone: the engine, and which phone it is. Never part of the project.
pub fn dir() -> PathBuf {
    crate::config::dir().join("touch")
}

fn engine() -> PathBuf {
    dir().join(format!("scrcpy-{VERSION}"))
}

pub fn ready() -> bool {
    ["scrcpy.exe", "adb.exe", "scrcpy-server"].iter().all(|f| engine().join(f).is_file())
}

fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

fn sha256(b: &[u8]) -> String {
    use windows::Win32::Security::Cryptography::{BCryptHash, BCRYPT_SHA256_ALG_HANDLE};
    let mut out = [0u8; 32];
    unsafe {
        let _ = BCryptHash(BCRYPT_SHA256_ALG_HANDLE, None, b, &mut out);
    }
    hex(&out)
}

fn windows_tool(name: &str) -> Command {
    let root = std::env::var_os("SystemRoot").map(PathBuf::from).unwrap_or_else(|| r"C:\Windows".into());
    let mut c = Command::new(root.join("System32").join(name));
    c.creation_flags(NO_WINDOW).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    c
}

/// Downloads the official release and unpacks it. `tell` hears how far it is, 0 to 100.
pub fn fetch(tell: impl Fn(u32)) -> Result<(), String> {
    let (dir, zip) = (dir(), dir().join("engine.zip"));
    std::fs::create_dir_all(&dir).map_err(|e| format!("The folder for it cannot be made: {e}"))?;
    let _ = std::fs::remove_file(&zip);
    let mut curl = windows_tool("curl.exe").args(["-fsSL", "--retry", "3", "--connect-timeout", "15", "--max-time", "600", "-o"]).arg(&zip).arg(URL).spawn().map_err(|e| format!("The download did not start: {e}"))?;
    let done = loop {
        if let Ok(Some(s)) = curl.try_wait() {
            break s.success();
        }
        tell((std::fs::metadata(&zip).map_or(0, |m| m.len()) * 95 / BYTES).min(95) as u32);
        std::thread::sleep(Duration::from_millis(150));
    };
    let result = (|| {
        if !done {
            return Err("The download did not work. Is the PC online? Try again in a moment.".to_string());
        }
        if std::fs::read(&zip).map(|b| sha256(&b)).unwrap_or_default() != SHA256 {
            return Err("The download is not the published file, so it was thrown away. Try again.".to_string());
        }
        let new = dir.join("new");
        let _ = std::fs::remove_dir_all(&new);
        std::fs::create_dir_all(&new).map_err(|e| e.to_string())?;
        let ok = windows_tool("tar.exe").arg("-xf").arg(&zip).arg("-C").arg(&new).status().is_ok_and(|s| s.success());
        let from = new.join(format!("scrcpy-win64-v{VERSION}"));
        if !ok || !from.join("scrcpy.exe").is_file() {
            return Err("The download could not be unpacked. Is the disk full?".to_string());
        }
        let _ = std::fs::remove_dir_all(engine());
        std::fs::rename(&from, engine()).map_err(|e| format!("It could not be put in its place: {e}"))?;
        let _ = std::fs::remove_dir_all(&new);
        tell(100);
        Ok(())
    })();
    let _ = std::fs::remove_file(&zip);
    result
}

/// Everything started here ends with IVY Toolbox, even if that ends badly.
fn tie(c: &Child) {
    static JOB: OnceLock<isize> = OnceLock::new();
    let job = *JOB.get_or_init(|| unsafe {
        let Ok(h) = CreateJobObjectW(None, PCWSTR::null()) else { return 0 };
        let mut i = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
        i.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
        let _ = SetInformationJobObject(h, JobObjectExtendedLimitInformation, &i as *const _ as *const _, std::mem::size_of_val(&i) as u32);
        h.0 as isize
    });
    if job != 0 {
        unsafe {
            let _ = AssignProcessToJobObject(HANDLE(job as *mut _), HANDLE(c.as_raw_handle()));
        }
    }
}

fn command(exe: &str) -> Command {
    let mut c = Command::new(engine().join(exe));
    c.current_dir(engine())
        .env("ANDROID_ADB_SERVER_PORT", PORT)
        .env("ADB", engine().join("adb.exe"))
        // We look for the phone ourselves, see mdns.rs.
        .env("ADB_MDNS_AUTO_CONNECT", "0")
        // No looking for emulators on this PC either.
        .env("ADB_LOCAL_TRANSPORT_MAX_PORT", "5554")
        .env_remove("ANDROID_SERIAL")
        .creation_flags(NO_WINDOW)
        .stdin(Stdio::null());
    c
}

/// Our own adb. It runs only while the phone is wanted.
#[derive(Default)]
pub struct Adb {
    server: Option<Child>,
}

impl Adb {
    pub fn running(&mut self) -> bool {
        self.server.as_mut().is_some_and(|s| matches!(s.try_wait(), Ok(None)))
    }

    pub fn start(&mut self) -> Result<(), String> {
        if self.running() {
            return Ok(());
        }
        // `--one-device` with a name no phone has: phones on a cable are left to others.
        let spawn = || command("adb.exe").args(["-L", &format!("tcp:localhost:{PORT}"), "--one-device", "ivy-touch-uses-no-cable", "server", "nodaemon"]).stdout(Stdio::null()).stderr(Stdio::null()).spawn();
        for _ in 0..2 {
            let c = spawn().map_err(|e| format!("adb does not start: {e}"))?;
            tie(&c);
            self.server = Some(c);
            let t = Instant::now();
            while t.elapsed() < Duration::from_secs(6) && self.running() {
                if std::net::TcpStream::connect_timeout(&([127, 0, 0, 1], 5137).into(), Duration::from_millis(200)).is_ok() {
                    return Ok(());
                }
                std::thread::sleep(Duration::from_millis(40));
            }
            // One left over from before may hold the port.
            self.stop();
            run(&["kill-server"], Duration::from_secs(4));
        }
        Err("adb does not start. A virus scanner may be holding it back.".into())
    }

    pub fn stop(&mut self) {
        if let Some(mut s) = self.server.take() {
            let _ = s.kill();
            let _ = s.wait();
        }
    }
}

impl Drop for Adb {
    fn drop(&mut self) {
        self.stop();
    }
}

/// One adb command: did it work, and what it said. It is ended when it takes too long.
pub fn run(args: &[&str], most: Duration) -> (bool, String) {
    let (ok, out) = run_raw(args, most);
    (ok, String::from_utf8_lossy(&out).trim().to_string())
}

pub fn run_raw(args: &[&str], most: Duration) -> (bool, Vec<u8>) {
    let Ok(mut c) = command("adb.exe").args(args).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn() else { return (false, vec![]) };
    tie(&c);
    let read = |r: Option<Box<dyn Read + Send>>| {
        std::thread::spawn(move || {
            let mut v = vec![];
            if let Some(mut r) = r {
                let _ = r.read_to_end(&mut v);
            }
            v
        })
    };
    let (out, err) = (read(c.stdout.take().map(|s| Box::new(s) as _)), read(c.stderr.take().map(|s| Box::new(s) as _)));
    let t = Instant::now();
    let ok = loop {
        match c.try_wait() {
            Ok(Some(s)) => break s.success(),
            Ok(None) if t.elapsed() < most => std::thread::sleep(Duration::from_millis(6)),
            _ => {
                let _ = c.kill();
                let _ = c.wait();
                break false;
            }
        }
    };
    let (mut o, e) = (out.join().unwrap_or_default(), err.join().unwrap_or_default());
    // What went wrong stands in the second one. A picture must stay clean.
    if !ok || o.is_empty() {
        o.extend(e);
    }
    (ok, o)
}

/// Says something to the phone's shell and hears the answer. It goes through the line, not the command line, where every program could read it.
pub fn tell(serial: &str, what: &str, most: Duration) -> String {
    let Ok(mut c) = command("adb.exe").args(["-s", serial, "shell"]).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn() else { return String::new() };
    tie(&c);
    if let Some(mut to) = c.stdin.take() {
        let _ = to.write_all(what.as_bytes());
    }
    let from = c.stdout.take();
    let said = std::thread::spawn(move || {
        let mut s = String::new();
        if let Some(mut f) = from {
            let _ = f.read_to_string(&mut s);
        }
        s
    });
    let t = Instant::now();
    while matches!(c.try_wait(), Ok(None)) {
        if t.elapsed() > most {
            let _ = c.kill();
        }
        std::thread::sleep(Duration::from_millis(15));
    }
    said.join().unwrap_or_default()
}

/// Starts scrcpy. Its words come line by line to `said`, then `ended` gets how it ended:
/// 0 closed, 1 did not start, 2 the phone was lost.
pub fn scrcpy(args: &[String], said: impl Fn(&str) + Send + 'static, ended: impl FnOnce(i32) + Send + 'static) -> Result<u32, String> {
    // Both ways of talking go into one, so nothing it says is lost or out of order.
    let (r, w) = std::io::pipe().map_err(|e| e.to_string())?;
    let mut c = command("scrcpy.exe").args(args).stdout(w.try_clone().map_err(|e| e.to_string())?).stderr(w).spawn().map_err(|e| format!("scrcpy does not start: {e}"))?;
    tie(&c);
    let id = c.id();
    std::thread::spawn(move || {
        for l in BufReader::new(r).split(b'\n').map_while(Result::ok) {
            said(String::from_utf8_lossy(&l).trim());
        }
    });
    std::thread::spawn(move || ended(c.wait().ok().and_then(|s| s.code()).unwrap_or(1)));
    Ok(id)
}

/// Asks a scrcpy without a window to finish its recording and close, as Ctrl+C would.
pub fn finish(pid: u32) -> bool {
    use windows::Win32::System::Console::*;
    unsafe {
        let _ = FreeConsole();
        if AttachConsole(pid).is_err() {
            return false;
        }
        // The same keys reach us too, for this moment.
        let _ = SetConsoleCtrlHandler(None, true);
        let ok = GenerateConsoleCtrlEvent(CTRL_C_EVENT, 0).is_ok();
        std::thread::sleep(Duration::from_millis(120));
        let _ = FreeConsole();
        let _ = SetConsoleCtrlHandler(None, false);
        ok
    }
}

pub fn end(pid: u32) {
    use windows::Win32::Foundation::CloseHandle;
    use windows::Win32::System::Threading::*;
    unsafe {
        if let Ok(h) = OpenProcess(PROCESS_TERMINATE, false, pid) {
            let _ = TerminateProcess(h, 1);
            let _ = CloseHandle(h);
        }
    }
}

/// Brings the light back after the phone's own screen was dark. Android switches the display on, but on phones by Xiaomi, OPPO
/// and vivo its light stays at nothing until the brightness changes, and Android does not know. So it is changed by one step
/// and put back. When the display is on is not asked: the service that knows also draws the picture, and every question
/// holds that up for 40 ms. Switching takes 0.2 to 0.3 seconds, so waiting half a second is enough.
const STEP: &str = "b=$(settings get system screen_brightness); case $b in \"\"|*[!0-9]*) ;; *) if [ $b -gt 100 ]; then n=$((b-1)); else n=$((b+1)); fi; \
settings put system screen_brightness $n; sleep 0.15; settings put system screen_brightness $b;; esac";

/// One at a time, or the second would take the step for the user's own brightness.
fn light(rests: &[&str]) -> String {
    let steps: Vec<String> = rests.iter().map(|r| format!("sleep {r}; {STEP}")).collect();
    format!("( flock 9; {} ) 9>/data/local/tmp/ivy_touch.lock", steps.join("; "))
}

/// Runs on the phone while its own screen is dark, `$0` being the shell of our line to it. When that shell is gone, scrcpy has
/// put the display on again and only the light is missing. When it is still there but the PC has given no sign of life for ten
/// seconds, the PC is gone without a word (switched off, asleep, out of the Wi-Fi), and Android would notice much later. Then
/// scrcpy's part on the phone is ended, which puts the display on.
/// The brackets keep the search from finding this very line.
fn guard() -> String {
    format!(
        "f=/data/local/tmp/ivy_touch.$0; while [ -d /proc/$0 ]; do sleep 2; \
        if [ $(($(date +%s)-$(stat -c %Y $f 2>/dev/null || date +%s))) -gt 10 ]; then pkill -f genymobile.[s]crcpy.Server; break; fi; done; rm -f $f; {}",
        light(&["1.5", "3"])
    )
}

/// A line to the phone that stays open: what is said into it happens at once, and how long an
/// answer takes tells how the connection is doing.
pub struct Line {
    child: Child,
    to: ChildStdin,
    asked: u64,
    at: Instant,
    /// number of the last answer, and how long it took in ms
    heard: Arc<(AtomicU64, AtomicU64)>,
    sent: Arc<std::sync::Mutex<Vec<(u64, Instant)>>>,
    guarded: bool,
}

impl Line {
    pub fn open(serial: &str) -> Option<Line> {
        let mut child = command("adb.exe").args(["-s", serial, "shell"]).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn().ok()?;
        tie(&child);
        let (to, from) = (child.stdin.take()?, child.stdout.take()?);
        let (heard, sent): (Arc<(AtomicU64, AtomicU64)>, Arc<std::sync::Mutex<Vec<(u64, Instant)>>>) = Default::default();
        {
            let (heard, sent) = (heard.clone(), sent.clone());
            std::thread::spawn(move || {
                for l in BufReader::new(from).lines().map_while(Result::ok) {
                    let Some(n) = l.trim().strip_prefix("ivy~").and_then(|n| n.parse::<u64>().ok()) else { continue };
                    let mut s = sent.lock().unwrap();
                    if let Some(i) = s.iter().position(|x| x.0 == n) {
                        heard.1.store(s[i].1.elapsed().as_millis() as u64, Relaxed);
                        s.drain(..=i);
                    }
                    heard.0.store(n, Relaxed);
                }
            });
        }
        Some(Line { child, to, asked: 0, at: Instant::now(), heard, sent, guarded: false })
    }

    pub fn say(&mut self, what: &str) -> bool {
        self.to.write_all(format!("{what}\n").as_bytes()).and_then(|_| self.to.flush()).is_ok()
    }

    /// Presses a key on the phone, by its Android name.
    pub fn key(&mut self, name: &str) -> bool {
        self.say(&format!("input keyevent {name} >/dev/null 2>&1"))
    }

    /// The phone's own screen was just switched on again: its light, too.
    pub fn light(&mut self) {
        self.say(&format!("{} >/dev/null 2>&1 &", light(&["0.5"])));
    }

    /// The phone's own screen is about to go dark. However this ends, the phone has to come back from it by itself.
    pub fn guard(&mut self) {
        if !std::mem::replace(&mut self.guarded, true) {
            self.say(&format!(": > /data/local/tmp/ivy_touch.$$; setsid nohup sh -c '{}' $$ >/dev/null 2>&1 </dev/null &", guard()));
        }
    }

    /// Asks for a sign of life. The answer goes into `delay`.
    pub fn ask(&mut self) {
        self.asked += 1;
        self.at = Instant::now();
        self.sent.lock().unwrap().push((self.asked, Instant::now()));
        let n = self.asked;
        // The phone's watcher sees from this file that the PC is still there.
        let alive = if self.guarded { "; : > /data/local/tmp/ivy_touch.$$" } else { "" };
        self.say(&format!("echo ivy~{n}{alive}"));
    }

    /// How long the last answer took. While one is overdue, how long we have been waiting.
    pub fn delay(&self) -> Option<Duration> {
        let waiting = self.sent.lock().unwrap().first().map(|s| s.1.elapsed());
        let last = (self.heard.0.load(Relaxed) > 0).then(|| Duration::from_millis(self.heard.1.load(Relaxed)));
        match (waiting, last) {
            (Some(w), Some(l)) => Some(w.max(l)),
            (w, l) => l.or(w),
        }
    }

    /// Nobody has answered for this long.
    pub fn silent(&self) -> Duration {
        self.sent.lock().unwrap().first().map_or(Duration::ZERO, |s| s.1.elapsed())
    }
}

impl Drop for Line {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// Is this PC in the 2.4 GHz part of the Wi-Fi? That one is slow and shared with Bluetooth and the
/// neighbours. Windows says it in its own language, but the number is the same in all.
pub fn slow_band() -> bool {
    let out = windows_tool("netsh.exe").args(["wlan", "show", "interfaces"]).stdout(Stdio::piped()).output();
    out.is_ok_and(|o| in_slow_band(&String::from_utf8_lossy(&o.stdout)))
}

fn in_slow_band(said: &str) -> bool {
    said.lines().any(|l| l.split_once(':').is_some_and(|(_, v)| matches!(v.trim(), "2.4 GHz" | "2,4 GHz")))
}

/// Where the engine is, for the page.
pub fn place() -> String {
    engine().display().to_string()
}


#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_light_can_be_said_in_one_line() {
        let l = light(&["0.5", "3"]);
        // It goes to the phone as one line, and once more inside single quotes.
        assert!(!l.contains('\n') && !l.contains('\''));
        assert_eq!(l.matches("screen_brightness $b;;").count(), 2);
        // Two of them belong to the cases, in each of the two steps.
        assert_eq!(l.matches('(').count() + 4, l.matches(')').count());
        assert!(!l.contains("dumpsys"), "that holds up the picture");
        let g = guard();
        assert!(!g.contains('\n') && !g.contains('\'') && !g.contains("scrcpy.Server") && g.contains("[s]crcpy.Server"));
    }

    #[test]
    fn the_fingerprint_is_right() {
        assert_eq!(sha256(b"abc"), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
        assert_eq!(SHA256.len(), 64);
        assert!(in_slow_band("    Band                   : 2.4 GHz\r\n") && !in_slow_band("    Band : 5 GHz\n    SSID : my 2.4 GHz net") && !in_slow_band(""));
        assert!(URL.contains(&format!("/v{VERSION}/")) && URL.starts_with("https://github.com/Genymobile/scrcpy/"));
    }

    /// `cargo test --lib -- --ignored --nocapture engine_works`: fetches it, starts our adb next to others and ends it.
    #[test]
    #[ignore]
    fn engine_works() {
        if !ready() {
            fetch(|p| print!("{p} ")).unwrap();
        }
        assert!(ready());
        let mut a = Adb::default();
        let t = Instant::now();
        a.start().unwrap();
        println!("\nadb is up after {:?}", t.elapsed());
        let (ok, s) = run(&["devices"], Duration::from_secs(4));
        assert!(ok && s.starts_with("List of devices"), "{s}");
        let (_, s) = run(&["host-features"], Duration::from_secs(4));
        println!("{s}");
        a.stop();
        assert!(!a.running());
    }
}
