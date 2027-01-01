//! IVY Bright: one brightness for every monitor.
//!
//! Monitors that listen over their cable (DDC/CI) get their real backlight turned.
//! A monitor that does not is darkened with a see-through black window that lets every
//! click through.
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::atomic::{AtomicIsize, AtomicU32, Ordering::Relaxed};
use std::sync::{Mutex, OnceLock};
use std::thread::Thread;
use std::time::{Duration, Instant};
use windows::core::{w, BOOL, PCWSTR};
use windows::Win32::Devices::Display::*;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::WindowsAndMessaging::*;

#[derive(Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ScreenCfg {
    /// 0..100, the brightness of all monitors
    pub level: u32,
    /// how much brighter or darker than that a single monitor is, by its name from Windows
    pub own: std::collections::BTreeMap<String, i32>,
}
impl Default for ScreenCfg {
    fn default() -> Self {
        ScreenCfg { level: 100, own: Default::default() }
    }
}

/// What the menus offer.
pub const STEPS: [u32; 5] = [100, 60, 30, 10, 0];
/// One notch of the wheel.
const NOTCH: i32 = 5;

/// A monitor as the window shows it.
#[derive(Clone, Serialize)]
pub struct Seen {
    pub id: String,
    /// its brightness now
    pub level: u32,
    pub name: String,
    /// its backlight is turned; if not, a dark layer is laid over it
    pub real: bool,
}

type Tell = Box<dyn Fn(u32) + Send + Sync>;
static TELL: OnceLock<Tell> = OnceLock::new();
static LEVEL: AtomicU32 = AtomicU32::new(100);
static CONTROL: AtomicIsize = AtomicIsize::new(0);
static SEEN: Mutex<Vec<Seen>> = Mutex::new(vec![]);
/// The dark layers, each with the monitor it belongs to and how dark it is just now.
static VEILS: Mutex<Vec<(isize, String, f32)>> = Mutex::new(vec![]);
/// What single monitors differ from `LEVEL`, and a number that grows with every change of it.
static OWN: Mutex<std::collections::BTreeMap<String, i32>> = Mutex::new(std::collections::BTreeMap::new());
static TURN: AtomicU32 = AtomicU32::new(0);
static FADE: OnceLock<Thread> = OnceLock::new();

const APPLY: u32 = WM_APP + 1;
const RESCAN: u32 = WM_APP + 2;
const OFF: u32 = WM_APP + 3;

pub fn level() -> u32 {
    LEVEL.load(Relaxed)
}

pub fn monitors() -> Vec<Seen> {
    SEEN.lock().unwrap().iter().map(|s| Seen { level: level_of(&s.id), ..s.clone() }).collect()
}

fn post(message: u32) {
    let w = CONTROL.load(Relaxed);
    if w != 0 {
        unsafe {
            let _ = PostMessageW(Some(HWND(w as *mut _)), message, WPARAM(0), LPARAM(0));
        }
    }
}

fn sum(level: u32, more: i32) -> u32 {
    (level as i32 + more).clamp(0, 100) as u32
}

/// The brightness of one monitor.
fn level_of(id: &str) -> u32 {
    sum(level(), OWN.lock().unwrap().get(id).copied().unwrap_or(0))
}

/// Takes over what single monitors differ.
pub fn set_own(own: &std::collections::BTreeMap<String, i32>) {
    if *OWN.lock().unwrap() != *own {
        *OWN.lock().unwrap() = own.clone();
        TURN.fetch_add(1, Relaxed);
        noted(level());
        post(APPLY);
    }
}

fn noted(v: u32) {
    LEVEL.store(v, Relaxed);
    wake();
    if let Some(f) = TELL.get() {
        f(v);
    }
}

/// The dark layers have something new to glide to.
fn wake() {
    if let Some(t) = FADE.get() {
        t.unpark();
    }
}

/// One step of the glide, `dt` seconds long: most of the way there in a fifth of a second.
fn glide(now: f32, to: f32, dt: f32) -> f32 {
    let next = now + (to - now) * (1.0 - (-dt / 0.09).exp());
    if (to - next).abs() < 0.5 {
        to
    } else {
        next
    }
}

/// Moves the dark layers, on a thread of its own: talking to a monitor takes long
/// enough to make them stutter.
fn fade() {
    let mut last = Instant::now();
    loop {
        let dt = last.elapsed().as_secs_f32().min(0.02);
        last = Instant::now();
        let mut still = true;
        for (w, id, shade) in VEILS.lock().unwrap().iter_mut() {
            let to = veil_alpha(level_of(id)) as f32;
            *shade = glide(*shade, to, dt);
            still &= *shade == to;
            let h = HWND(*w as *mut _);
            unsafe {
                let _ = SetLayeredWindowAttributes(h, COLORREF(0), shade.round() as u8, LWA_ALPHA);
                let _ = ShowWindowAsync(h, if *shade > 0.0 { SW_SHOWNOACTIVATE } else { SW_HIDE });
            }
        }
        if still {
            std::thread::park();
            last = Instant::now() - Duration::from_millis(8);
        } else {
            std::thread::sleep(Duration::from_millis(8));
        }
    }
}

pub fn set(v: u32) {
    noted(v.min(100));
    post(APPLY);
}

fn stepped(from: u32, notches: i32) -> u32 {
    (from as i32 + notches * NOTCH).clamp(0, 100) as u32
}

pub fn step(notches: i32) {
    set(stepped(level(), notches));
}

/// After monitors were plugged in, or the PC woke up.
pub fn rescan() {
    post(RESCAN);
}

/// All screens dark until the mouse or a key is touched.
pub fn turn_off() {
    post(OFF);
}

/// The dark layers climb back above whatever just came to the front.
pub fn raise() {
    for (w, _, _) in VEILS.lock().unwrap().iter() {
        unsafe {
            let _ = SetWindowPos(HWND(*w as *mut _), Some(HWND_TOPMOST), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_ASYNCWINDOWPOS);
        }
    }
}

/// How solid the dark layer is. Never fully black, so the screen stays usable.
fn veil_alpha(level: u32) -> u8 {
    ((100 - level.min(100)) * 225 / 100) as u8
}

struct Mon {
    id: String,
    /// what it was told last
    told: Option<u32>,
    /// the handle for DDC/CI and the value that means 100 %
    hard: Option<(HANDLE, u32)>,
    veil: Option<HWND>,
    /// what the monitor itself said when it was found
    now: Option<u32>,
    primary: bool,
}

impl Drop for Mon {
    fn drop(&mut self) {
        unsafe {
            if let Some((h, _)) = self.hard {
                let _ = DestroyPhysicalMonitor(h);
            }
            if let Some(v) = self.veil {
                let _ = DestroyWindow(v);
            }
        }
    }
}

unsafe extern "system" fn collect(m: HMONITOR, _: HDC, _: *mut RECT, out: LPARAM) -> BOOL {
    (*(out.0 as *mut Vec<HMONITOR>)).push(m);
    true.into()
}

/// The physical monitor behind a screen, and what it says its brightness is.
unsafe fn ddc(m: HMONITOR) -> (Option<HANDLE>, Option<(u32, u32)>) {
    let mut n = 0;
    if GetNumberOfPhysicalMonitorsFromHMONITOR(m, &mut n).is_err() || n == 0 {
        return (None, None);
    }
    let mut list = vec![PHYSICAL_MONITOR::default(); n as usize];
    if GetPhysicalMonitorsFromHMONITOR(m, &mut list).is_err() {
        return (None, None);
    }
    for extra in &list[1..] {
        let _ = DestroyPhysicalMonitor(extra.hPhysicalMonitor);
    }
    let h = list[0].hPhysicalMonitor;
    for _ in 0..3 {
        let (mut now, mut max) = (0, 0);
        if GetVCPFeatureAndVCPFeatureReply(h, 0x10, None, &mut now, Some(&mut max)) != 0 && max > 0 {
            return (Some(h), Some((now, max)));
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    (Some(h), None)
}

const CLASS: PCWSTR = w!("IvyBright");

unsafe extern "system" fn proc(h: HWND, m: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    DefWindowProcW(h, m, wp, lp)
}

/// A black window over one monitor that the mouse goes straight through.
unsafe fn veil(r: RECT) -> Option<HWND> {
    let inst: HINSTANCE = GetModuleHandleW(None).ok()?.into();
    let h = CreateWindowExW(
        WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
        CLASS,
        w!("IVY Bright dark layer"),
        WS_POPUP,
        r.left,
        r.top,
        r.right - r.left,
        r.bottom - r.top,
        None,
        None,
        Some(inst),
        None,
    )
    .ok()?;
    // Screenshots and recordings stay as bright as ever.
    let _ = SetWindowDisplayAffinity(h, WDA_EXCLUDEFROMCAPTURE);
    // Tells the taskbar this is not a full-screen program to make room for.
    let _ = SetPropW(h, w!("NonRudeHWND"), Some(HANDLE(1 as *mut _)));
    Some(h)
}

/// `had`: monitors that have answered before, and what 100 % means to them. One that is
/// only asleep must not get a layer.
unsafe fn scan(had: &mut HashMap<String, u32>) -> Vec<Mon> {
    let mut found: Vec<HMONITOR> = vec![];
    let _ = EnumDisplayMonitors(None, None, Some(collect), LPARAM(&mut found as *mut _ as isize));
    let text = |w: &[u16]| String::from_utf16_lossy(&w[..w.iter().position(|c| *c == 0).unwrap_or(w.len())]);
    let (mut mons, mut seen) = (vec![], vec![]);
    let mut ids: Vec<String> = vec![];
    for m in found {
        let mut info = MONITORINFOEXW::default();
        info.monitorInfo.cbSize = std::mem::size_of::<MONITORINFOEXW>() as u32;
        if !GetMonitorInfoW(m, &mut info.monitorInfo).as_bool() {
            continue;
        }
        let mut dev = DISPLAY_DEVICEW { cb: std::mem::size_of::<DISPLAY_DEVICEW>() as u32, ..Default::default() };
        let _ = EnumDisplayDevicesW(PCWSTR(info.szDevice.as_ptr()), 0, &mut dev, 0);
        // "MONITOR\ABC1234\{..}\0003": the part that names the monitor itself.
        let id = text(&dev.DeviceID).split('\\').take(2).collect::<Vec<_>>().join("\\");
        // Two of the same kind are told apart by their order.
        let twins = ids.iter().filter(|x| **x == id).count();
        ids.push(id.clone());
        let name = if twins > 0 { format!("{id}#{}", twins + 1) } else { id.clone() };
        let r = info.monitorInfo.rcMonitor;
        let primary = info.monitorInfo.dwFlags & MONITORINFOF_PRIMARY != 0;
        let (handle, says) = ddc(m);
        let (mut hard, mut now) = (None, None);
        match (handle, says) {
            (Some(h), Some((v, max))) => {
                had.insert(id, max);
                (hard, now) = (Some((h, max)), Some((v * 100 + max / 2) / max));
            }
            (Some(h), None) if had.contains_key(&id) => hard = Some((h, had[&id])),
            (Some(h), None) => {
                let _ = DestroyPhysicalMonitor(h);
            }
            _ => {}
        }
        let veil = if hard.is_none() { veil(r) } else { None };
        seen.push(Seen { id: name.clone(), level: 100, name: format!("{} × {}{}", r.right - r.left, r.bottom - r.top, if primary { ", main" } else { "" }), real: hard.is_some() });
        mons.push(Mon { id: name, told: None, hard, veil, now, primary });
    }
    *SEEN.lock().unwrap() = seen;
    *VEILS.lock().unwrap() = mons.iter().filter_map(|m| m.veil.map(|v| (v.0 as isize, m.id.clone(), 0.0))).collect();
    mons
}

/// Turns the monitors' own backlights. False if one of them no longer takes commands.
unsafe fn apply(mons: &mut [Mon]) -> bool {
    let mut all = true;
    for m in mons {
        let (Some((h, max)), want) = (m.hard, level_of(&m.id)) else { continue };
        // One that is right already is not spoken to: the cable is slow.
        if m.told == Some(want) {
            continue;
        }
        let ok = (0..3).any(|_| {
            let ok = SetVCPFeature(h, 0x10, (want * max + 50) / 100) != 0;
            if !ok {
                std::thread::sleep(Duration::from_millis(60));
            }
            ok
        });
        m.told = ok.then_some(want);
        all &= ok;
    }
    all
}

/// Looks for the monitors again. The old dark layers go only when the new ones lie there,
/// so a dimmed screen does not flash.
unsafe fn renew(mons: &mut Vec<Mon>, had: &mut HashMap<String, u32>) {
    let old = std::mem::replace(mons, scan(had));
    wake();
    if old.iter().any(|m| m.veil.is_some()) {
        std::thread::sleep(Duration::from_millis(60));
    }
}

/// `saved` is used if no monitor can say how bright it is. `tell` hears every change.
pub fn start(saved: u32, tell: impl Fn(u32) + Send + Sync + 'static) {
    let _ = TELL.set(Box::new(tell));
    LEVEL.store(saved.min(100), Relaxed);
    if let Ok(t) = std::thread::Builder::new().name("fade".into()).spawn(fade) {
        let _ = FADE.set(t.thread().clone());
    }
    std::thread::Builder::new()
        .name("bright".into())
        .spawn(|| unsafe {
            let inst = GetModuleHandleW(None).unwrap_or_default();
            let wc = WNDCLASSW { lpfnWndProc: Some(proc), hInstance: inst.into(), lpszClassName: CLASS, hbrBackground: HBRUSH(GetStockObject(BLACK_BRUSH).0), ..Default::default() };
            RegisterClassW(&wc);
            let Ok(control) = CreateWindowExW(WS_EX_TOOLWINDOW, CLASS, w!("IVY Bright"), WS_POPUP, 0, 0, 0, 0, None, None, Some(inst.into()), None) else { return };
            // From here on a change of the level is heard, even while the monitors are looked for.
            CONTROL.store(control.0 as isize, Relaxed);
            let asked = level();
            let mut had = HashMap::new();
            let mut mons = scan(&mut had);
            // The monitors remember their brightness themselves: believe the main one, unless
            // somebody has just asked for another.
            // The common level a monitor stands for, without what it differs by.
            let plain = |m: &Mon| m.now.map(|v| sum(v, -OWN.lock().unwrap().get(&m.id).copied().unwrap_or(0)));
            let mut done = mons.iter().find(|m| m.primary).and_then(plain).or_else(|| mons.iter().find_map(plain)).unwrap_or(asked);
            let mut turn = TURN.load(Relaxed);
            if level() == asked {
                noted(done);
            }
            wake();
            raise();
            SetTimer(Some(control), 1, 500, None);
            // Right after Windows has started, a monitor may be too slow to answer.
            let mut again = mons.iter().any(|m| m.veil.is_some()).then(|| Instant::now() + Duration::from_secs(20));
            let mut looked = Instant::now();
            let mut m = MSG::default();
            while GetMessageW(&mut m, None, 0, 0).as_bool() {
                match m.message {
                    APPLY => {
                        // Turning the wheel sends many of these; only the newest level counts.
                        while (level(), TURN.load(Relaxed)) != (done, turn) {
                            (done, turn) = (level(), TURN.load(Relaxed));
                            // A handle goes stale when the graphics driver restarts.
                            if !apply(&mut mons) && looked.elapsed() > Duration::from_secs(30) {
                                post(RESCAN);
                            }
                        }
                    }
                    RESCAN => {
                        // Windows reports a change before the monitor is ready to answer.
                        std::thread::sleep(Duration::from_secs(2));
                        let mut more = MSG::default();
                        while PeekMessageW(&mut more, Some(control), RESCAN, RESCAN, PM_REMOVE).as_bool() {}
                        renew(&mut mons, &mut had);
                        looked = Instant::now();
                        done = level();
                        apply(&mut mons);
                        // The window lists the monitors.
                        noted(done);
                    }
                    OFF => {
                        // The click that asked for this must be over, or it wakes them again.
                        std::thread::sleep(Duration::from_millis(700));
                        DefWindowProcW(control, WM_SYSCOMMAND, WPARAM(SC_MONITORPOWER as usize), LPARAM(2));
                    }
                    WM_TIMER => {
                        if VEILS.lock().unwrap().iter().any(|v| v.2 > 0.0) {
                            raise();
                        }
                        if again.is_some_and(|t| Instant::now() > t) {
                            again = None;
                            let layers = |mons: &[Mon]| mons.iter().filter(|m| m.veil.is_some()).count();
                            let before = layers(&mons);
                            renew(&mut mons, &mut had);
                            if layers(&mons) < before {
                                apply(&mut mons);
                                noted(level());
                            }
                        }
                    }
                    _ => {
                        DispatchMessageW(&m);
                    }
                }
            }
        })
        .unwrap();
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn one_monitor_differs_from_the_rest() {
        // It keeps its distance, and stays within what there is.
        assert_eq!((sum(80, -30), sum(20, -30), sum(90, 30), sum(100, 0)), (50, 0, 100, 100));
    }

    #[test]
    fn steps_and_layers() {
        assert_eq!((stepped(100, 1), stepped(100, -1), stepped(3, -1), stepped(50, 3)), (100, 95, 0, 65));
        assert_eq!((veil_alpha(100), veil_alpha(0)), (0, 225));
        assert!(veil_alpha(50) > veil_alpha(60));
    }
    #[test]
    fn the_layer_glides_and_arrives() {
        let (mut a, mut steps, mut biggest) = (0.0f32, 0, 0.0f32);
        while a != 225.0 {
            let next = glide(a, 225.0, 0.008);
            assert!(next > a && next <= 225.0);
            (biggest, a, steps) = (biggest.max(next - a), next, steps + 1);
        }
        // Many small steps, over within a second.
        assert!(steps > 30 && steps < 125 && biggest < 20.0, "{steps} steps, biggest {biggest}");
    }
}
