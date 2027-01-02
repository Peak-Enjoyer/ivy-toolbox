//! The small bits of Windows: pointer, load, other programs, lock, sleep, shutdown, start-up.
use std::sync::atomic::{AtomicIsize, Ordering::Relaxed};
use std::sync::OnceLock;
use windows::core::{w, HSTRING, PCWSTR};
use windows::Win32::Foundation::*;
use windows::Win32::System::Diagnostics::ToolHelp::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Registry::*;
use windows::Win32::System::RemoteDesktop::*;
use windows::Win32::System::SystemInformation::*;
use windows::Win32::System::Threading::*;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;

pub fn pointer() -> (i32, i32) {
    let mut p = POINT::default();
    unsafe {
        let _ = GetCursorPos(&mut p);
    }
    (p.x, p.y)
}

pub fn mouse_buttons() -> [bool; 2] {
    unsafe { [GetAsyncKeyState(VK_LBUTTON.0 as i32) < 0, GetAsyncKeyState(VK_RBUTTON.0 as i32) < 0] }
}

pub fn hour() -> f32 {
    let t = unsafe { GetLocalTime() };
    t.wHour as f32 + t.wMinute as f32 / 60.0
}

/// Is something full screen on this monitor and in use? A maximized window is not.
pub fn full_screen_on(m: &RECT) -> bool {
    unsafe {
        let h = GetForegroundWindow();
        if h.is_invalid() {
            return false;
        }
        let mut name = [0u16; 64];
        let n = GetClassNameW(h, &mut name) as usize;
        let class = String::from_utf16_lossy(&name[..n]);
        if ["Progman", "WorkerW", "Shell_TrayWnd", "XamlExplorerHostIslandWindow", "Windows.UI.Core.CoreWindow", "IvyLightSide"].contains(&class.as_str()) {
            return false;
        }
        let mut r = RECT::default();
        if GetWindowRect(h, &mut r).is_err() {
            return false;
        }
        let framed = GetWindowLongW(h, GWL_STYLE) as u32 & WS_CAPTION.0 == WS_CAPTION.0;
        !framed && r.left <= m.left && r.top <= m.top && r.right >= m.right && r.bottom >= m.bottom
    }
}

/// The main monitor.
pub fn main_screen() -> RECT {
    unsafe { RECT { left: 0, top: 0, right: GetSystemMetrics(SM_CXSCREEN), bottom: GetSystemMetrics(SM_CYSCREEN) } }
}

/// Real pixels on every monitor, whatever its scaling. Has to come before anything else.
pub fn real_pixels() {
    use windows::Win32::UI::HiDpi::*;
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    }
}

/// Share of the processor in use since the last call, and share of memory in use.
#[derive(Default)]
pub struct Load(u64, u64);
impl Load {
    pub fn read(&mut self) -> (f32, f32) {
        let n = |f: FILETIME| (f.dwHighDateTime as u64) << 32 | f.dwLowDateTime as u64;
        let (mut i, mut k, mut u) = Default::default();
        let mut m = MEMORYSTATUSEX { dwLength: std::mem::size_of::<MEMORYSTATUSEX>() as u32, ..Default::default() };
        unsafe {
            let _ = GetSystemTimes(Some(&mut i), Some(&mut k), Some(&mut u));
            let _ = GlobalMemoryStatusEx(&mut m);
        }
        let (idle, all) = (n(i), n(k) + n(u));
        let (di, da) = (idle.saturating_sub(self.0), all.saturating_sub(self.1));
        *self = Load(idle, all);
        (if da > 0 { 1.0 - di as f32 / da as f32 } else { 0.0 }, m.dwMemoryLoad as f32 / 100.0)
    }
}

/// Gigabytes of memory in use.
pub fn memory_gb() -> f32 {
    let mut m = MEMORYSTATUSEX { dwLength: std::mem::size_of::<MEMORYSTATUSEX>() as u32, ..Default::default() };
    unsafe {
        let _ = GlobalMemoryStatusEx(&mut m);
    }
    (m.ullTotalPhys - m.ullAvailPhys) as f32 / 1073741824.0
}

/// The processor's real speed: Windows tells it in percent of the speed on the box.
pub struct Clock {
    query: windows::Win32::System::Performance::PDH_HQUERY,
    counter: windows::Win32::System::Performance::PDH_HCOUNTER,
    base: f32,
}
impl Clock {
    pub fn open() -> Option<Clock> {
        use windows::Win32::System::Performance::*;
        unsafe {
            let (mut mhz, mut len) = (0u32, 4u32);
            RegGetValueW(HKEY_LOCAL_MACHINE, w!("HARDWARE\\DESCRIPTION\\System\\CentralProcessor\\0"), w!("~MHz"), RRF_RT_REG_DWORD, None, Some(&mut mhz as *mut _ as *mut _), Some(&mut len)).ok().ok()?;
            let (mut query, mut counter) = Default::default();
            if PdhOpenQueryW(None, 0, &mut query) != 0 || PdhAddEnglishCounterW(query, w!("\\Processor Information(_Total)\\% Processor Performance"), 0, &mut counter) != 0 {
                return None;
            }
            PdhCollectQueryData(query);
            Some(Clock { query, counter, base: mhz as f32 })
        }
    }
    pub fn mhz(&self) -> Option<f32> {
        use windows::Win32::System::Performance::*;
        unsafe {
            PdhCollectQueryData(self.query);
            let mut v = PDH_FMT_COUNTERVALUE::default();
            (PdhGetFormattedCounterValue(self.counter, PDH_FMT_DOUBLE, None, &mut v) == 0 && v.Anonymous.doubleValue > 1.0).then(|| v.Anonymous.doubleValue as f32 / 100.0 * self.base)
        }
    }
}

/// The usual window for choosing files.
pub fn pick_files(title: &str, endings: &[&str]) -> Vec<std::path::PathBuf> {
    use windows::Win32::System::Com::*;
    use windows::Win32::UI::Shell::Common::COMDLG_FILTERSPEC;
    use windows::Win32::UI::Shell::*;
    let ask = || -> windows::core::Result<Vec<std::path::PathBuf>> {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
            let d: IFileOpenDialog = CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER)?;
            d.SetTitle(&HSTRING::from(title))?;
            d.SetOptions(d.GetOptions()? | FOS_ALLOWMULTISELECT | FOS_FILEMUSTEXIST | FOS_FORCEFILESYSTEM)?;
            let list = HSTRING::from(endings.iter().map(|e| format!("*.{e}")).collect::<Vec<_>>().join(";"));
            d.SetFileTypes(&[COMDLG_FILTERSPEC { pszName: w!("Pictures, GIFs and videos"), pszSpec: PCWSTR(list.as_ptr()) }, COMDLG_FILTERSPEC { pszName: w!("All files"), pszSpec: w!("*.*") }])?;
            d.Show(Some(GetForegroundWindow()))?;
            let r = d.GetResults()?;
            (0..r.GetCount()?)
                .map(|i| {
                    let p = r.GetItemAt(i)?.GetDisplayName(SIGDN_FILESYSPATH)?;
                    let s = p.to_string().unwrap_or_default();
                    CoTaskMemFree(Some(p.0 as *const _));
                    Ok(s.into())
                })
                .collect()
        }
    };
    ask().unwrap_or_default()
}

/// The usual window for choosing one file.
pub fn pick_file(title: &str, kind: &str, endings: &[&str]) -> Option<std::path::PathBuf> {
    use windows::Win32::System::Com::*;
    use windows::Win32::UI::Shell::*;
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let d: IFileOpenDialog = CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER).ok()?;
        d.SetOptions(d.GetOptions().ok()? | FOS_FILEMUSTEXIST | FOS_FORCEFILESYSTEM | FOS_NODEREFERENCELINKS).ok()?;
        ask_file(&d.into(), title, kind, endings)
    }
}

/// The usual window for saving a file.
pub fn save_file(title: &str, name: &str, ending: &str) -> Option<std::path::PathBuf> {
    use windows::Win32::System::Com::*;
    use windows::Win32::UI::Shell::*;
    let name: String = name.chars().map(|c| if r#"\/:*?"<>|"#.contains(c) { '-' } else { c }).collect();
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let d: IFileSaveDialog = CoCreateInstance(&FileSaveDialog, None, CLSCTX_INPROC_SERVER).ok()?;
        d.SetFileName(&HSTRING::from(name)).ok()?;
        d.SetDefaultExtension(&HSTRING::from(ending)).ok()?;
        ask_file(&d.into(), title, "IVY file", &[ending])
    }
}

unsafe fn ask_file(d: &windows::Win32::UI::Shell::IFileDialog, title: &str, kind: &str, endings: &[&str]) -> Option<std::path::PathBuf> {
    use windows::Win32::UI::Shell::Common::COMDLG_FILTERSPEC;
    use windows::Win32::UI::Shell::SIGDN_FILESYSPATH;
    d.SetTitle(&HSTRING::from(title)).ok()?;
    let (kind, list) = (HSTRING::from(kind), HSTRING::from(endings.iter().map(|e| format!("*.{e}")).collect::<Vec<_>>().join(";")));
    d.SetFileTypes(&[COMDLG_FILTERSPEC { pszName: PCWSTR(kind.as_ptr()), pszSpec: PCWSTR(list.as_ptr()) }]).ok()?;
    d.Show(Some(GetForegroundWindow())).ok()?;
    let p = d.GetResult().ok()?.GetDisplayName(SIGDN_FILESYSPATH).ok()?;
    let s = p.to_string().unwrap_or_default();
    windows::Win32::System::Com::CoTaskMemFree(Some(p.0 as *const _));
    Some(s.into())
}

/// Which of these programs run. One look at the list of programs for all of them.
pub fn running<const N: usize>(names: [&str; N]) -> [bool; N] {
    let mut found = [false; N];
    unsafe {
        let Ok(s) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else { return found };
        let mut e = PROCESSENTRY32W { dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
        let mut ok = Process32FirstW(s, &mut e).is_ok();
        while ok {
            for (f, name) in found.iter_mut().zip(names) {
                // Without making a text of every name on the PC.
                *f |= name.len() < 260 && e.szExeFile[name.len()] == 0 && name.bytes().zip(e.szExeFile).all(|(a, b)| b < 128 && a.eq_ignore_ascii_case(&(b as u8)));
            }
            ok = Process32NextW(s, &mut e).is_ok();
        }
        let _ = CloseHandle(s);
    }
    found
}

pub fn find_processes(name: &str) -> Vec<u32> {
    let mut v = vec![];
    unsafe {
        let Ok(s) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else { return v };
        let mut e = PROCESSENTRY32W { dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
        let mut ok = Process32FirstW(s, &mut e).is_ok();
        while ok {
            let n = &e.szExeFile[..e.szExeFile.iter().position(|c| *c == 0).unwrap_or(0)];
            if String::from_utf16_lossy(n).eq_ignore_ascii_case(name) {
                v.push(e.th32ProcessID);
            }
            ok = Process32NextW(s, &mut e).is_ok();
        }
        let _ = CloseHandle(s);
    }
    v
}

pub fn end_processes(name: &str) -> bool {
    let list = find_processes(name);
    for id in &list {
        unsafe {
            if let Ok(h) = OpenProcess(PROCESS_TERMINATE, false, *id) {
                let _ = TerminateProcess(h, 0);
                let _ = CloseHandle(h);
            }
        }
    }
    !list.is_empty()
}

// ---- start with Windows

const RUN: PCWSTR = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Run");
pub const MINE: &str = "IVY Toolbox";
/// what the program was called at first
pub const MINE_BEFORE: &str = "IVY Light";
pub const THEIRS: &str = "electron.app.SyncLight";
pub const SIGNALRGB: &str = "SignalRgb";

pub fn run_entry(name: &str) -> Option<String> {
    unsafe {
        let mut len = 0u32;
        let n = HSTRING::from(name);
        RegGetValueW(HKEY_CURRENT_USER, RUN, &n, RRF_RT_REG_SZ, None, None, Some(&mut len)).ok().ok()?;
        let mut b = vec![0u16; len as usize / 2 + 1];
        len = b.len() as u32 * 2;
        RegGetValueW(HKEY_CURRENT_USER, RUN, &n, RRF_RT_REG_SZ, None, Some(b.as_mut_ptr() as *mut _), Some(&mut len)).ok().ok()?;
        Some(String::from_utf16_lossy(&b[..b.iter().position(|c| *c == 0).unwrap_or(b.len())]))
    }
}

pub fn set_run_entry(name: &str, cmd: Option<&str>) -> bool {
    unsafe {
        let n = HSTRING::from(name);
        match cmd {
            Some(c) => {
                let v: Vec<u16> = c.encode_utf16().chain([0]).collect();
                RegSetKeyValueW(HKEY_CURRENT_USER, RUN, &n, REG_SZ.0, Some(v.as_ptr() as *const _), v.len() as u32 * 2).is_ok()
            }
            None => RegDeleteKeyValueW(HKEY_CURRENT_USER, RUN, &n).is_ok(),
        }
    }
}

// ---- one copy only, and news from Windows

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum News {
    /// screen locked or PC going to sleep
    Away,
    Back,
    /// Windows is shutting down; we have a moment
    Ending,
    /// somebody started the program a second time
    Show,
    /// key 1: on/off, 2: next favourite, 3: brighter, 4: darker, 5: side monitors, 6: all the
    /// ambience, 7: the glow over the main monitor, 8: the strip in the room, 9: the phone
    Key(usize),
    /// a mouse button that needs this program, by its carrier
    Mouse(usize),
    ScreensChanged,
    /// the floating taskbar: its look was changed by hand, or it was decided what for
    Bar,
}

type Handler = Box<dyn Fn(News) + Send + Sync>;
static HANDLER: OnceLock<Handler> = OnceLock::new();
static WINDOW: AtomicIsize = AtomicIsize::new(0);
const CLASS: PCWSTR = w!("IvyLightNews");
const WM_SHOW: u32 = WM_APP + 1;
const WM_KEYS: u32 = WM_APP + 2;
const WM_SIDE: u32 = WM_APP + 3;
const WM_GLOW: u32 = WM_APP + 4;
const WM_MAIN: u32 = WM_APP + 5;
const WM_HALO: u32 = WM_APP + 6;
const WM_CARRIERS: u32 = WM_APP + 7;
const WM_TOUCH: u32 = WM_APP + 8;
const WM_BAR: u32 = WM_APP + 9;
const WM_LIGHT: u32 = WM_APP + 10;
const CARRIER: usize = 20;
/// False while another program holds one of the media keys the mouse buttons use.
pub static CARRIERS_OK: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(true);
/// False while another program holds the shortcut for the side monitors.
pub static SIDE_KEY_OK: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(true);
/// The same for the glow over the main monitor, and for all the ambience.
pub static MAIN_KEY_OK: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(true);
pub static GLOW_KEY_OK: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(true);
pub static HALO_KEY_OK: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(true);
pub static TOUCH_KEY_OK: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(true);

/// "Alt+W" -> what Windows wants to hear. A plain letter alone is refused: it would be lost for typing.
pub fn parse_key(s: &str) -> Option<(u32, u32)> {
    let (mut mods, mut key) = (0u32, None);
    for p in s.split('+').map(str::trim) {
        match p {
            "Ctrl" => mods |= MOD_CONTROL.0,
            "Alt" => mods |= MOD_ALT.0,
            "Shift" => mods |= MOD_SHIFT.0,
            "Win" => mods |= MOD_WIN.0,
            _ if key.is_some() => return None,
            _ => {
                let b = p.as_bytes();
                key = Some(match p {
                    "Space" => 0x20,
                    "PageUp" => 0x21,
                    "PageDown" => 0x22,
                    "End" => 0x23,
                    "Home" => 0x24,
                    "Left" => 0x25,
                    "Up" => 0x26,
                    "Right" => 0x27,
                    "Down" => 0x28,
                    "Insert" => 0x2D,
                    "Delete" => 0x2E,
                    _ if b.len() == 1 && (b[0].is_ascii_uppercase() || b[0].is_ascii_digit()) => b[0] as u32,
                    _ if b.first() == Some(&b'F') => 0x6F + p[1..].parse::<u32>().ok().filter(|n| (1..=24).contains(n))?,
                    _ => return None,
                });
            }
        }
    }
    let key = key?;
    (mods & !MOD_SHIFT.0 != 0 || (0x70..=0x87).contains(&key)).then_some((mods, key))
}

/// Sets the shortcut for the side monitors, or takes it away.
pub fn side_key(s: &str) {
    post_key(WM_SIDE, s);
}

/// Sets the shortcut for all the ambience at once, or takes it away.
pub fn glow_key(s: &str) {
    post_key(WM_GLOW, s);
}

/// Sets the shortcut for the glow over the main monitor.
pub fn main_key(s: &str) {
    post_key(WM_MAIN, s);
}

/// Sets the shortcut for the strip in the room.
pub fn halo_key(s: &str) {
    post_key(WM_HALO, s);
}

/// Sets the shortcut that opens and closes the phone.
pub fn touch_key(s: &str) {
    post_key(WM_TOUCH, s);
}

fn post_key(message: u32, s: &str) {
    let (m, k) = parse_key(s).unwrap_or((0, 0));
    post(message, k as usize, m as isize);
}

fn post(message: u32, wp: usize, lp: isize) {
    std::thread::spawn(move || {
        // At program start the hidden window may not be there yet.
        for _ in 0..40 {
            let w = WINDOW.load(Relaxed);
            if w != 0 {
                unsafe {
                    let _ = PostMessageW(Some(HWND(w as *mut _)), message, WPARAM(wp), LPARAM(lp));
                }
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(100));
        }
    });
}

/// Listens for these of the media keys that mouse buttons send when they need this program.
pub fn carriers(which: u32) {
    post(WM_CARRIERS, which as usize, 0);
}

/// Presses a key by its Windows number.
pub fn tap(key: u16) {
    let one = |flags| INPUT { r#type: INPUT_KEYBOARD, Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: VIRTUAL_KEY(key), dwFlags: flags, ..Default::default() } } };
    unsafe {
        SendInput(&[one(KEYBD_EVENT_FLAGS(0)), one(KEYEVENTF_KEYUP)], std::mem::size_of::<INPUT>() as i32);
    }
}

/// True if we are the first. Otherwise the running copy is asked to show itself.
pub fn first_copy() -> bool {
    unsafe {
        let _ = CreateMutexW(None, false, w!("Local\\IvyLightRunning"));
        if GetLastError() == ERROR_ALREADY_EXISTS {
            if let Ok(h) = FindWindowW(CLASS, PCWSTR::null()) {
                let _ = AllowSetForegroundWindow(ASFW_ANY);
                let _ = PostMessageW(Some(h), WM_SHOW, WPARAM(0), LPARAM(0));
            }
            return false;
        }
        true
    }
}

/// Called by the floating taskbar, which is a program of its own. Nothing happens if this one does not run.
pub fn bar_calls() {
    unsafe {
        if let Ok(h) = FindWindowW(CLASS, PCWSTR::null()) {
            let _ = PostMessageW(Some(h), WM_BAR, WPARAM(0), LPARAM(0));
        }
    }
}

fn light(what: usize, v: u32) -> Option<u32> {
    unsafe {
        let h = FindWindowW(CLASS, PCWSTR::null()).ok()?;
        let mut r = 0usize;
        SendMessageTimeoutW(h, WM_LIGHT, WPARAM(what), LPARAM(v as isize), SMTO_ABORTIFHUNG, 300, Some(&mut r));
        // An older IVY Toolbox answers nothing.
        (1..=101).contains(&r).then(|| r as u32 - 1)
    }
}

/// How bright the monitors are, asked by the floating taskbar. None if IVY Toolbox does not run.
pub fn ask_light() -> Option<u32> {
    light(0, 0)
}

pub fn set_light(v: u32) -> bool {
    light(1, v).is_some()
}

pub fn listen(h: Handler) {
    let _ = HANDLER.set(h);
    std::thread::Builder::new()
        .name("news".into())
        .spawn(|| unsafe {
            let inst = GetModuleHandleW(None).unwrap_or_default();
            let wc = WNDCLASSW { lpfnWndProc: Some(proc), hInstance: inst.into(), lpszClassName: CLASS, ..Default::default() };
            RegisterClassW(&wc);
            // A real (hidden) window: message-only windows do not hear about sleep and shutdown.
            let Ok(win) = CreateWindowExW(WS_EX_TOOLWINDOW, CLASS, w!("IVY Light"), WS_POPUP, 0, 0, 0, 0, None, None, Some(inst.into()), None) else { return };
            WINDOW.store(win.0 as isize, Relaxed);
            let _ = WTSRegisterSessionNotification(win, NOTIFY_FOR_THIS_SESSION);
            let mut m = MSG::default();
            while GetMessageW(&mut m, None, 0, 0).as_bool() {
                DispatchMessageW(&m);
            }
        })
        .unwrap();
}

/// The title bar in a color of the theme, with writing that can be read on it. Windows 10 has no such colors and keeps its own.
pub fn frame_color(window: isize, color: &str, day: bool) {
    use windows::Win32::Graphics::Dwm::*;
    let Some([r, g, b]) = crate::config::rgb(color) else { return };
    let bar = u32::from_le_bytes([r, g, b, 0]);
    let light = 0.2126 * (r as f32 / 255.0).powf(2.2) + 0.7152 * (g as f32 / 255.0).powf(2.2) + 0.0722 * (b as f32 / 255.0).powf(2.2);
    let ink: u32 = if light > 0.32 { 0x0020_1818 } else { 0x00ff_ffff };
    let dark = i32::from(!day);
    unsafe {
        for (what, value) in [(DWMWA_CAPTION_COLOR, bar), (DWMWA_BORDER_COLOR, bar), (DWMWA_TEXT_COLOR, ink), (DWMWA_USE_IMMERSIVE_DARK_MODE, dark as u32)] {
            let _ = DwmSetWindowAttribute(HWND(window as *mut _), what, &value as *const u32 as *const _, 4);
        }
    }
}

/// Ctrl+Alt+Shift with L, N, Up and Down.
pub fn hotkeys(on: bool) {
    let w = WINDOW.load(Relaxed);
    if w != 0 {
        unsafe {
            let _ = PostMessageW(Some(HWND(w as *mut _)), WM_KEYS, WPARAM(on as usize), LPARAM(0));
        }
    }
}

unsafe extern "system" fn proc(h: HWND, m: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    let tell = |n: News| {
        if let Some(f) = HANDLER.get() {
            f(n)
        }
    };
    match m {
        WM_POWERBROADCAST => match wp.0 as u32 {
            PBT_APMSUSPEND => tell(News::Away),
            PBT_APMRESUMEAUTOMATIC | PBT_APMRESUMESUSPEND => tell(News::Back),
            _ => {}
        },
        WM_WTSSESSION_CHANGE => match wp.0 as u32 {
            WTS_SESSION_LOCK => tell(News::Away),
            WTS_SESSION_UNLOCK => tell(News::Back),
            _ => {}
        },
        WM_QUERYENDSESSION => return LRESULT(1),
        WM_ENDSESSION if wp.0 != 0 => tell(News::Ending),
        WM_DISPLAYCHANGE => tell(News::ScreensChanged),
        WM_SHOW => tell(News::Show),
        WM_BAR => tell(News::Bar),
        // The floating taskbar asks how bright the monitors are (0), or sets it (1).
        WM_LIGHT => {
            if wp.0 == 1 {
                crate::bright::set(lp.0.clamp(0, 100) as u32);
            }
            return LRESULT(crate::bright::level() as isize + 1);
        }
        WM_HOTKEY if wp.0 >= CARRIER => tell(News::Mouse(wp.0 - CARRIER)),
        WM_HOTKEY => tell(News::Key(wp.0)),
        WM_CARRIERS => {
            let mut ok = true;
            for (i, (_, key)) in crate::gear::CARRIERS.iter().enumerate() {
                let id = (CARRIER + i) as i32;
                let _ = UnregisterHotKey(Some(h), id);
                if wp.0 >> i & 1 == 1 {
                    ok &= RegisterHotKey(Some(h), id, MOD_NOREPEAT, *key as u32).is_ok();
                }
            }
            CARRIERS_OK.store(ok, Relaxed);
        }
        WM_KEYS => {
            for (i, k) in [VK_L, VK_N, VK_UP, VK_DOWN].into_iter().enumerate() {
                let _ = UnregisterHotKey(Some(h), i as i32 + 1);
                if wp.0 != 0 {
                    let _ = RegisterHotKey(Some(h), i as i32 + 1, MOD_CONTROL | MOD_ALT | MOD_SHIFT, k.0 as u32);
                }
            }
        }
        WM_SIDE | WM_GLOW | WM_MAIN | WM_HALO | WM_TOUCH => {
            let (id, state) = match m {
                WM_SIDE => (5, &SIDE_KEY_OK),
                WM_GLOW => (6, &GLOW_KEY_OK),
                WM_HALO => (8, &HALO_KEY_OK),
                WM_TOUCH => (9, &TOUCH_KEY_OK),
                _ => (7, &MAIN_KEY_OK),
            };
            let _ = UnregisterHotKey(Some(h), id);
            let ok = wp.0 == 0 || RegisterHotKey(Some(h), id, HOT_KEY_MODIFIERS(lp.0 as u32) | MOD_NOREPEAT, wp.0 as u32).is_ok();
            state.store(ok, Relaxed);
        }
        _ => return DefWindowProcW(h, m, wp, lp),
    }
    LRESULT(0)
}

/// Nothing of this window can be seen: at every place of a grid over it, up to its edges, another window lies on top.
/// Windows one can see through do not count.
pub fn covered(win: isize) -> bool {
    unsafe {
        let (me, mut r) = (HWND(win as *mut _), RECT::default());
        if GetWindowRect(me, &mut r).is_err() {
            return false;
        }
        (0..144).all(|i| {
            // The outermost places lie just inside, so a strip that looks out at the side counts as seen.
            let at = |from: i32, to: i32, k: i32| from + 12 + (to - from - 24).max(0) * k / 11;
            let p = POINT { x: at(r.left, r.right, i % 12), y: at(r.top, r.bottom, i / 12) };
            // Outside of every monitor there is nothing to see either.
            let over = GetAncestor(WindowFromPoint(p), GA_ROOT);
            over.is_invalid() || over != me && GetWindowLongW(over, GWL_EXSTYLE) as u32 & WS_EX_LAYERED.0 == 0
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn shortcuts() {
        assert_eq!(parse_key("Alt+W"), Some((1, 0x57)));
        assert_eq!(parse_key("Ctrl+Shift+F5"), Some((6, 0x74)));
        assert_eq!(parse_key("F9"), Some((0, 0x78)));
        for bad in ["", "W", "Shift+W", "Alt", "Alt+W+Q", "Alt+F99", "Alt+é"] {
            assert_eq!(parse_key(bad), None, "{bad}");
        }
    }
    #[test]
    fn one_look_finds_what_many_did() {
        let me = std::env::current_exe().unwrap().file_name().unwrap().to_string_lossy().to_string();
        assert_eq!(running([&me.to_uppercase(), "explorer.exe", "explorer.ex", "no such program.exe"]), [true, !find_processes("explorer.exe").is_empty(), false, false]);
    }
    #[test]
    fn load_is_a_share() {
        let mut l = Load::default();
        l.read();
        std::thread::sleep(std::time::Duration::from_millis(120));
        let (c, m) = l.read();
        assert!((0.0..=1.0).contains(&c) && (0.01..=1.0).contains(&m));
        assert!((0.0..24.0).contains(&hour()));
    }
}
