//! The programs in the bar: which are open, which are pinned, their pictures and names, and
//! what a click does to their windows.
use super::Pin;
use serde::Serialize;
use std::collections::HashMap;
use std::time::{Duration, Instant};
use windows::core::{w, Interface, BOOL, HSTRING, PCWSTR, PWSTR};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Dwm::{DwmGetWindowAttribute, DWMWA_CLOAKED};
use windows::Win32::Graphics::Gdi::{DeleteObject, GetDC, GetDIBits, GetObjectW, ReleaseDC, BITMAP, BITMAPINFO, BITMAPINFOHEADER, DIB_RGB_COLORS, HBITMAP};
use windows::Win32::Storage::EnhancedStorage::{PKEY_AppUserModel_ID, PKEY_FileDescription};
use windows::Win32::Storage::Packaging::Appx::GetApplicationUserModelId;
use windows::Win32::System::Com::*;
use windows::Win32::System::Registry::*;
use windows::Win32::System::Threading::*;
use windows::Win32::UI::Shell::PropertiesSystem::{IPropertyStore, SHGetPropertyStoreForWindow};
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;

/// Explorer calls itself this in links, but its windows say nothing.
const EXPLORER: &str = "Microsoft.Windows.Explorer";

/// An open window.
#[derive(Clone, Debug, PartialEq)]
pub struct Win {
    pub h: isize,
    pub title: String,
    pub key: String,
    /// its file, to open another one and for the picture
    pub exe: String,
}

/// A program as the page shows it.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct App {
    pub key: String,
    pub name: String,
    pub pinned: bool,
    /// handle, title, minimized
    pub wins: Vec<(isize, String, bool)>,
    pub active: bool,
    /// wants to be looked at
    pub calls: bool,
}

fn text(f: impl FnOnce(&mut [u16]) -> i32) -> String {
    let mut b = [0u16; 512];
    let n = f(&mut b).max(0) as usize;
    String::from_utf16_lossy(&b[..n.min(512)])
}

pub fn class_of(h: HWND) -> String {
    text(|b| unsafe { GetClassNameW(h, b) })
}

pub(super) unsafe fn taken(p: PWSTR) -> Option<String> {
    let s = p.to_string().ok().filter(|s| !s.is_empty());
    CoTaskMemFree(Some(p.0 as *const _));
    s
}

/// The name Windows groups this window under, if it has one.
fn model(h: HWND, pid: u32) -> Option<String> {
    unsafe {
        if let Ok(s) = SHGetPropertyStoreForWindow::<IPropertyStore>(h) {
            if let Ok(v) = s.GetValue(&PKEY_AppUserModel_ID) {
                let v = v.to_string();
                if !v.is_empty() {
                    return Some(v);
                }
            }
        }
        name_of_process(pid)
    }
}

fn name_of_process(pid: u32) -> Option<String> {
    unsafe {
        let p = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let (mut n, mut b) = (260u32, [0u16; 260]);
        let r = GetApplicationUserModelId(p, &mut n, Some(PWSTR(b.as_mut_ptr())));
        let _ = CloseHandle(p);
        (r == ERROR_SUCCESS && n > 1).then(|| String::from_utf16_lossy(&b[..n as usize - 1]))
    }
}

pub(super) fn file_of(pid: u32) -> String {
    unsafe {
        let Ok(p) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else { return String::new() };
        let (mut n, mut b) = (1024u32, [0u16; 1024]);
        let ok = QueryFullProcessImageNameW(p, PROCESS_NAME_WIN32, PWSTR(b.as_mut_ptr()), &mut n).is_ok();
        let _ = CloseHandle(p);
        if ok { String::from_utf16_lossy(&b[..n as usize]) } else { String::new() }
    }
}

/// Does this window belong in a taskbar? The same rules as in Windows.
fn belongs(h: HWND) -> bool {
    unsafe {
        if !IsWindowVisible(h).as_bool() {
            return false;
        }
        let ex = GetWindowLongPtrW(h, GWL_EXSTYLE) as u32;
        let wants = ex & WS_EX_APPWINDOW.0 != 0;
        if !wants && (ex & (WS_EX_TOOLWINDOW.0 | WS_EX_NOACTIVATE.0) != 0 || GetWindow(h, GW_OWNER).is_ok_and(|o| !o.is_invalid())) {
            return false;
        }
        let mut hidden = 0u32;
        let _ = DwmGetWindowAttribute(h, DWMWA_CLOAKED, &mut hidden as *mut _ as *mut _, 4);
        if hidden != 0 || GetWindowTextLengthW(h) == 0 || !GetPropW(h, w!("ITaskList_Deleted")).is_invalid() {
            return false;
        }
        !["Progman", "WorkerW", "Shell_TrayWnd", "Shell_SecondaryTrayWnd", "Windows.UI.Core.CoreWindow"].contains(&class_of(h).as_str())
    }
}

unsafe extern "system" fn collect(h: HWND, to: LPARAM) -> BOOL {
    (*(to.0 as *mut Vec<HWND>)).push(h);
    true.into()
}

/// Every window, the front one first.
pub fn every() -> Vec<HWND> {
    let mut all: Vec<HWND> = vec![];
    unsafe {
        let _ = EnumWindows(Some(collect), LPARAM(&mut all as *mut _ as isize));
    }
    all
}

/// What is known about programs, so each is looked up once.
#[derive(Default)]
pub struct Known {
    /// window and process to program and file
    keys: HashMap<(isize, u32), (String, String)>,
    names: HashMap<String, String>,
    icons: HashMap<String, String>,
    /// windows that blink
    pub calls: Vec<isize>,
    /// programs in the order they came, so none jumps about
    order: Vec<String>,
    steady: Steady<Win>,
    /// something came or went just now: look again in a moment
    pub soon: bool,
}

/// Windows that only flash up for a moment get no icon, and a program that closes one window and
/// opens the next, as at its start, keeps the one it has.
struct Steady<T> {
    /// handle, when it came, when it was last there
    seen: Vec<(isize, Instant, Instant, T)>,
    begun: bool,
}

impl<T> Default for Steady<T> {
    fn default() -> Self {
        Steady { seen: vec![], begun: false }
    }
}

const COMES: Duration = Duration::from_millis(260);
const GOES: Duration = Duration::from_millis(420);

impl<T: Clone> Steady<T> {
    /// What is to be shown, and whether that will change without anything new happening.
    fn pass(&mut self, now: Instant, list: Vec<(isize, T)>) -> (Vec<T>, bool) {
        // What was there from the beginning is shown at once.
        let born = if self.begun { now } else { now - COMES };
        self.begun = true;
        let mut out = vec![];
        for (h, t) in &list {
            match self.seen.iter_mut().find(|s| s.0 == *h) {
                Some(s) => (s.2, s.3) = (now, t.clone()),
                None => self.seen.push((*h, born, now, t.clone())),
            }
        }
        self.seen.retain(|s| now - s.2 < GOES && (s.2 == now || s.2 - s.1 >= COMES));
        let mut soon = false;
        // In the order of Windows, then the ones that just went.
        for s in list.iter().filter_map(|l| self.seen.iter().find(|s| s.0 == l.0)).chain(self.seen.iter().filter(|s| s.2 != now)) {
            if now - s.1 >= COMES {
                out.push(s.3.clone());
            }
            soon |= now - s.1 < COMES || s.2 != now;
        }
        (out, soon)
    }
}

impl Known {
    pub fn windows(&mut self) -> Vec<Win> {
        let list: Vec<(HWND, u32)> = every().into_iter().filter(|h| belongs(*h)).map(|h| { let mut pid = 0; unsafe { GetWindowThreadProcessId(h, Some(&mut pid)) }; (h, pid) }).collect();
        self.keys.retain(|(h, p), _| list.iter().any(|(a, b)| a.0 as isize == *h && b == p));
        self.calls.retain(|h| list.iter().any(|(a, _)| a.0 as isize == *h));
        let all = list
            .into_iter()
            .map(|(h, pid)| {
                let id = (h.0 as isize, pid);
                if !self.keys.contains_key(&id) {
                    let exe = file_of(pid);
                    let key = match model(h, pid) {
                        Some(m) => m,
                        None if exe.to_lowercase().ends_with("\\explorer.exe") => EXPLORER.into(),
                        // A program with administrator rights keeps its path to itself.
                        None if exe.is_empty() => format!("process {pid}"),
                        None => exe.to_lowercase(),
                    };
                    self.keys.insert(id, (key, exe));
                }
                let (key, exe) = self.keys[&id].clone();
                (id.0, Win { h: id.0, title: text(|b| unsafe { GetWindowTextW(h, b) }), key, exe })
            })
            .collect();
        let (wins, soon) = self.steady.pass(Instant::now(), all);
        self.soon = soon;
        wins
    }

    /// Pinned ones first, in their order, then the others as they came.
    pub fn apps(&mut self, wins: &[Win], pins: &[Pin], front: isize) -> Vec<App> {
        self.calls.retain(|h| *h != front);
        self.order.retain(|k| wins.iter().any(|w| w.key == *k));
        // The front window is listed first, so a new program is found from the back.
        for w in wins.iter().rev() {
            if !self.order.contains(&w.key) {
                self.order.push(w.key.clone());
            }
        }
        let keys: Vec<(String, bool)> = pins.iter().map(|p| (p.key.clone(), true)).chain(self.order.iter().filter(|k| !pins.iter().any(|p| p.key == **k)).map(|k| (k.clone(), false))).collect();
        keys.into_iter()
            .map(|(key, pinned)| {
                let mut mine: Vec<&Win> = wins.iter().filter(|w| w.key == key).collect();
                mine.sort_by_key(|w| w.h);
                let name = match pins.iter().find(|p| p.key == key) {
                    Some(p) if !p.name.is_empty() => p.name.clone(),
                    _ => self.name(&key, mine.first().map(|w| w.exe.as_str()).unwrap_or(""), mine.first().map(|w| w.title.as_str()).unwrap_or("")),
                };
                App {
                    name,
                    pinned,
                    active: mine.iter().any(|w| w.h == front),
                    calls: mine.iter().any(|w| self.calls.contains(&w.h)),
                    wins: mine.iter().map(|w| (w.h, w.title.clone(), unsafe { IsIconic(HWND(w.h as *mut _)).as_bool() })).collect(),
                    key,
                }
            })
            .collect()
    }

    fn name(&mut self, key: &str, exe: &str, title: &str) -> String {
        if let Some(n) = self.names.get(key) {
            return n.clone();
        }
        let n = item(key).and_then(|i| unsafe { i.GetDisplayName(SIGDN_NORMALDISPLAY).ok().and_then(|p| taken(p)) }).or_else(|| described(exe)).or_else(|| stem(exe)).unwrap_or_else(|| title.to_string());
        if self.names.len() > 300 {
            self.names.clear();
        }
        self.names.insert(key.into(), n.clone());
        n
    }

    /// Its picture as PNG in text, `size` pixels wide.
    pub fn icon(&mut self, key: &str, pins: &[Pin], wins: &[Win], size: i32) -> String {
        if let Some(i) = self.icons.get(key) {
            return i.clone();
        }
        let open = pins.iter().find(|p| p.key == key).map(|p| p.open.clone()).unwrap_or_default();
        let win = wins.iter().find(|w| w.key == key);
        let exe = win.map(|w| w.exe.clone()).unwrap_or_default();
        let i = [item(key), path_item(&open), path_item(&exe)].into_iter().flatten().find_map(|i| picture(&i, size).or_else(|| picture(&i, 48)).or_else(|| picture(&i, 32))).unwrap_or_default();
        // Programs come and go; the pictures of those that went are let go of.
        if self.icons.len() > 200 {
            self.icons.clear();
        }
        self.icons.insert(key.into(), i.clone());
        i
    }

    /// The picture of something that lies at `at`, an address or a file, or else like `icon`.
    pub fn icon_at(&mut self, key: &str, at: &str, pins: &[Pin], size: i32) -> String {
        if let Some(i) = self.icons.get(key) {
            return i.clone();
        }
        // Files the page asks for have no address but their own.
        let at = if at.is_empty() && key.contains(":\\") { key } else { at };
        let low = at.to_lowercase();
        let photo = [".png", ".jpg", ".jpeg", ".webp", ".bmp", ".gif"].iter().any(|e| low.ends_with(e)) && key == at;
        let shell = (!at.is_empty()).then(|| unsafe { SHCreateItemFromParsingName::<_, _, IShellItem>(&HSTRING::from(at), None).ok() }).flatten();
        let found = shell.and_then(|i| if photo { photograph(&i, size) } else { None }.or_else(|| picture(&i, size)).or_else(|| picture(&i, 48)).or_else(|| picture(&i, 32)));
        match found {
            Some(p) => {
                if self.icons.len() > 200 {
                    self.icons.clear();
                }
                self.icons.insert(key.into(), p.clone());
                p
            }
            None => self.icon(key, pins, &[], size),
        }
    }
}

pub(super) fn stem(path: &str) -> Option<String> {
    std::path::Path::new(path).file_stem().map(|s| s.to_string_lossy().to_string()).filter(|s| !s.is_empty())
}

/// An app Windows knows by this name.
fn item(key: &str) -> Option<IShellItem> {
    if key.contains(":\\") || key.starts_with("process ") {
        return None;
    }
    unsafe { SHCreateItemFromParsingName(&HSTRING::from(format!("shell:AppsFolder\\{key}")), None).ok() }
}

pub(super) fn path_item(path: &str) -> Option<IShellItem> {
    if path.is_empty() || path.starts_with("shell:") {
        return None;
    }
    unsafe { SHCreateItemFromParsingName(&HSTRING::from(path), None).ok() }
}

pub(super) fn described(exe: &str) -> Option<String> {
    unsafe { taken(path_item(exe)?.cast::<IShellItem2>().ok()?.GetString(&PKEY_FileDescription).ok()?).map(|s| s.trim().to_string()).filter(|s| !s.is_empty()) }
}

pub(super) fn picture(i: &IShellItem, size: i32) -> Option<String> {
    unsafe {
        let b = i.cast::<IShellItemImageFactory>().ok()?.GetImage(SIZE { cx: size, cy: size }, SIIGBF_ICONONLY | SIIGBF_BIGGERSIZEOK).ok()?;
        let png = png(b);
        let _ = DeleteObject(b.into());
        png
    }
}

/// A photo itself, small, instead of the icon of its program.
fn photograph(i: &IShellItem, size: i32) -> Option<String> {
    unsafe {
        let b = i.cast::<IShellItemImageFactory>().ok()?.GetImage(SIZE { cx: size, cy: size }, SIIGBF_THUMBNAILONLY).ok()?;
        let png = png(b);
        let _ = DeleteObject(b.into());
        png
    }
}

/// A picture of Windows as PNG in text. Its colors are multiplied with how solid they are.
unsafe fn png(b: HBITMAP) -> Option<String> {
    let mut m = BITMAP::default();
    if GetObjectW(b.into(), std::mem::size_of::<BITMAP>() as i32, Some(&mut m as *mut _ as *mut _)) == 0 || m.bmWidth <= 0 || m.bmHeight <= 0 || m.bmWidth > 512 || m.bmHeight > 512 {
        return None;
    }
    let (w, h) = (m.bmWidth as usize, m.bmHeight as usize);
    let mut px = vec![0u8; w * h * 4];
    let mut info = BITMAPINFO { bmiHeader: BITMAPINFOHEADER { biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32, biWidth: w as i32, biHeight: -(h as i32), biPlanes: 1, biBitCount: 32, ..Default::default() }, ..Default::default() };
    let dc = GetDC(None);
    let got = GetDIBits(dc, b, 0, h as u32, Some(px.as_mut_ptr() as *mut _), &mut info, DIB_RGB_COLORS);
    ReleaseDC(None, dc);
    if got == 0 {
        return None;
    }
    let solid = px.chunks(4).all(|p| p[3] == 0);
    for p in px.chunks_mut(4) {
        p.swap(0, 2);
        let a = p[3] as u32;
        if solid {
            p[3] = 255;
        } else if a > 0 {
            for c in &mut p[..3] {
                *c = ((*c as u32 * 255 + a / 2) / a).min(255) as u8;
            }
        }
    }
    if framed(&px, w, h) {
        return None;
    }
    let img = image::RgbaImage::from_raw(w as u32, h as u32, px)?;
    let mut out = std::io::Cursor::new(vec![]);
    img.write_to(&mut out, image::ImageFormat::Png).ok()?;
    Some(format!("data:image/png;base64,{}", base64(&out.into_inner())))
}

/// Programs without a big picture get their small one in the middle of a thin frame, which looks
/// lost in a bar. Such a one is asked for again in its own size.
fn framed(px: &[u8], w: usize, h: usize) -> bool {
    let a = |x: usize, y: usize| px[(y * w + x) * 4 + 3] > 8;
    let k = w.min(h) / 8;
    let ring = |d: usize| (d..w - d).filter(|x| a(*x, d)).count() + (d..w - d).filter(|x| a(*x, h - 1 - d)).count() + (d..h - d).filter(|y| a(d, *y)).count() + (d..h - d).filter(|y| a(w - 1 - d, *y)).count();
    k >= 4 && (0..3).any(|d| ring(d) > (w + h) * 3 / 2) && ring(k) == 0
}

pub(super) fn base64(b: &[u8]) -> String {
    const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut s = String::with_capacity(b.len() * 4 / 3 + 4);
    for c in b.chunks(3) {
        let n = (c[0] as u32) << 16 | (*c.get(1).unwrap_or(&0) as u32) << 8 | *c.get(2).unwrap_or(&0) as u32;
        for k in 0..4 {
            s.push(if k <= c.len() { T[(n >> (18 - 6 * k)) as usize & 63] as char } else { '=' });
        }
    }
    s
}

// ---- pins

/// The programs pinned to the Windows taskbar, in their order. Only read, never changed.
pub fn windows_pins() -> Vec<Pin> {
    let Some(data) = std::env::var_os("APPDATA") else { return vec![] };
    let at = std::path::PathBuf::from(data).join("Microsoft\\Internet Explorer\\Quick Launch\\User Pinned\\TaskBar");
    let Ok(dir) = std::fs::read_dir(at) else { return vec![] };
    // Windows keeps the order in a list of its own, in which the names of the links stand.
    let mut list = vec![0u8; 1 << 18];
    let mut len = list.len() as u32;
    let ok = unsafe { RegGetValueW(HKEY_CURRENT_USER, w!("Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\Taskband"), w!("Favorites"), RRF_RT_REG_BINARY, None, Some(list.as_mut_ptr() as *mut _), Some(&mut len)).is_ok() };
    list.truncate(if ok { len as usize } else { 0 });
    let mut all: Vec<(usize, Pin)> = dir
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|x| x.eq_ignore_ascii_case("lnk")))
        .filter_map(|p| {
            let name: Vec<u8> = p.file_name()?.to_string_lossy().encode_utf16().flat_map(|c| c.to_le_bytes()).collect();
            let place = list.windows(name.len()).position(|w| w == name).unwrap_or(usize::MAX);
            let open = p.to_string_lossy().to_string();
            Some((place, Pin { key: key_of_link(&open)?, open, name: stem(&p.to_string_lossy())? }))
        })
        .collect();
    all.sort_by(|a, b| a.0.cmp(&b.0).then(a.1.name.cmp(&b.1.name)));
    let mut out: Vec<Pin> = vec![];
    for (_, p) in all {
        if !out.iter().any(|o| o.key == p.key) {
            out.push(p);
        }
    }
    out
}

/// What the windows of the program behind a link will be called.
pub(super) fn key_of_link(path: &str) -> Option<String> {
    unsafe {
        let l: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).ok()?;
        l.cast::<IPersistFile>().ok()?.Load(&HSTRING::from(path), STGM_READ).ok()?;
        if let Some(id) = l.cast::<IPropertyStore>().ok().and_then(|s| s.GetValue(&PKEY_AppUserModel_ID).ok()).map(|v| v.to_string()).filter(|s| !s.is_empty()) {
            return Some(id);
        }
        let mut b = [0u16; 1024];
        l.GetPath(&mut b, std::ptr::null_mut(), 0).ok()?;
        let p = String::from_utf16_lossy(&b[..b.iter().position(|c| *c == 0).unwrap_or(0)]).to_lowercase();
        if p.ends_with("\\explorer.exe") { Some(EXPLORER.into()) } else { Some(p).filter(|p| !p.is_empty()) }
    }
}

/// How to open this program again.
pub fn pin_of(key: &str, name: &str, wins: &[Win]) -> Option<Pin> {
    let open = if item(key).is_some() { format!("shell:AppsFolder\\{key}") } else { wins.iter().find(|w| w.key == key).map(|w| w.exe.clone()).filter(|e| !e.is_empty())? };
    Some(Pin { key: key.into(), open, name: name.into() })
}

// ---- doing things

pub fn open(what: &str) -> bool {
    // Started by Windows itself, so it gets the folder and the rights it would get from the desktop.
    unsafe { ShellExecuteW(None, w!("open"), &HSTRING::from(what), PCWSTR::null(), PCWSTR::null(), SW_SHOWNORMAL).0 as isize > 32 }
}

pub fn show(h: isize) {
    let h = HWND(h as *mut _);
    unsafe {
        if IsIconic(h).as_bool() {
            let _ = ShowWindowAsync(h, SW_RESTORE);
        }
        // A dialog in front of it is what wants an answer.
        let top = GetLastActivePopup(h);
        let _ = SetForegroundWindow(if top.is_invalid() { h } else { top });
    }
}

pub fn minimize(h: isize) {
    let _ = unsafe { ShowWindowAsync(HWND(h as *mut _), SW_MINIMIZE) };
}

pub fn close(h: isize) {
    let _ = unsafe { PostMessageW(Some(HWND(h as *mut _)), WM_SYSCOMMAND, WPARAM(SC_CLOSE as usize), LPARAM(0)) };
}

/// A process: its number, the one that started it, and its file.
#[derive(Clone, Debug, PartialEq)]
struct Proc {
    id: u32,
    by: u32,
    exe: String,
}

fn processes() -> Vec<Proc> {
    use windows::Win32::System::Diagnostics::ToolHelp::*;
    let mut all = vec![];
    unsafe {
        let Ok(s) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else { return all };
        let mut e = PROCESSENTRY32W { dwSize: size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
        let mut more = Process32FirstW(s, &mut e).is_ok();
        while more {
            let n = e.szExeFile.iter().position(|c| *c == 0).unwrap_or(0);
            all.push(Proc { id: e.th32ProcessID, by: e.th32ParentProcessID, exe: String::from_utf16_lossy(&e.szExeFile[..n]).to_lowercase() });
            more = Process32NextW(s, &mut e).is_ok();
        }
        let _ = CloseHandle(s);
    }
    all
}

/// Is a program with this file name running?
pub(super) fn runs(exe: &str) -> bool {
    processes().iter().any(|p| p.exe.eq_ignore_ascii_case(exe))
}

/// Which processes to end for these owners of windows. None for the ones that are part of Windows
/// itself: without them there is no desktop.
fn to_end(owners: &[u32], all: &[Proc]) -> Vec<u32> {
    const WINDOWS: [&str; 9] = ["explorer.exe", "applicationframehost.exe", "dwm.exe", "csrss.exe", "winlogon.exe", "sihost.exe", "ctfmon.exe", "shellexperiencehost.exe", "ivy bar.exe"];
    let mut out: Vec<u32> = vec![];
    for o in owners {
        let Some(p) = all.iter().find(|p| p.id == *o && p.id > 4) else { continue };
        if WINDOWS.contains(&p.exe.as_str()) {
            continue;
        }
        // Steam's windows belong to a helper that it would only start again.
        let boss = (p.exe == "steamwebhelper.exe").then(|| all.iter().find(|q| q.id == p.by && q.exe == "steam.exe")).flatten();
        for id in boss.map(|b| b.id).into_iter().chain([p.id]) {
            if !out.contains(&id) {
                out.push(id);
            }
        }
    }
    out
}

/// Whose window it is. Apps from the Store sit in a frame that belongs to Windows.
fn owners(key: &str, h: isize) -> Vec<u32> {
    unsafe {
        let h = HWND(h as *mut _);
        let mut pid = 0u32;
        GetWindowThreadProcessId(h, Some(&mut pid));
        if class_of(h) != "ApplicationFrameWindow" {
            return vec![pid];
        }
        if let Ok(c) = FindWindowExW(Some(h), None, w!("Windows.UI.Core.CoreWindow"), PCWSTR::null()) {
            let mut inner = 0u32;
            GetWindowThreadProcessId(c, Some(&mut inner));
            if inner != 0 && inner != pid {
                return vec![inner];
            }
        }
        // While it is minimized, the app is not in its frame: then by the name Windows knows it under.
        processes().into_iter().filter(|p| name_of_process(p.id).is_some_and(|n| n == key)).map(|p| p.id).collect()
    }
}

/// "End task": ends the program at once, also one that does not answer any more. What is not saved in
/// it is lost. Windows of Explorer are only closed, as it is the desktop, too. False: Windows does not
/// allow it, as with programs that run as administrator.
pub fn end(key: &str, wins: &[isize]) -> bool {
    let (all, mut mine) = (processes(), vec![]);
    for h in wins {
        mine.extend(owners(key, *h));
    }
    let ids = to_end(&mine, &all);
    if ids.is_empty() {
        wins.iter().for_each(|h| close(*h));
        return true;
    }
    let mut ok = true;
    for id in ids {
        unsafe {
            match OpenProcess(PROCESS_TERMINATE, false, id) {
                Ok(p) => {
                    ok &= TerminateProcess(p, 1).is_ok();
                    let _ = CloseHandle(p);
                }
                // It may have gone with the one before.
                Err(e) => ok &= e.code() == E_INVALIDARG,
            }
        }
    }
    ok
}

/// What a click on a program does to its windows.
#[derive(Debug, PartialEq)]
pub enum Click {
    Open,
    Show(isize),
    Minimize(isize),
}

/// One window: to the front, or away when it is there already. Several: one after the other.
pub fn click(wins: &[(isize, bool)], front: isize, last: Option<isize>) -> Click {
    match wins {
        [] => Click::Open,
        [(h, small)] if *h == front && !small => Click::Minimize(*h),
        [(h, _)] => Click::Show(*h),
        _ => match wins.iter().position(|w| w.0 == front) {
            Some(k) => Click::Show(wins[(k + 1) % wins.len()].0),
            // Back to the one that was used last.
            None => Click::Show(last.filter(|l| wins.iter().any(|w| w.0 == *l)).unwrap_or(wins[0].0)),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn end_task_leaves_windows_itself_alone() {
        let p = |id, by, exe: &str| Proc { id, by, exe: exe.into() };
        let all = [p(4, 0, "system"), p(10, 4, "explorer.exe"), p(20, 10, "game.exe"), p(30, 10, "steam.exe"), p(31, 30, "steamwebhelper.exe"), p(32, 30, "portal2.exe"), p(40, 4, "applicationframehost.exe")];
        assert_eq!(to_end(&[20, 20], &all), [20]);
        // Steam goes as a whole, but a game started by it goes alone.
        assert_eq!(to_end(&[31], &all), [30, 31]);
        assert_eq!(to_end(&[32], &all), [32]);
        assert_eq!(to_end(&[10, 4, 40, 99], &all), [0u32; 0]);
    }

    /// Opens a window of its own that does not answer any more, and ends it.
    #[test]
    #[ignore]
    fn ends_a_frozen_window() {
        let code = "Add-Type -AssemblyName System.Windows.Forms; $f = New-Object Windows.Forms.Form; $f.Text = 'IVY frozen test'; $f.ShowInTaskbar = $true; $f.add_Shown({ [Threading.Thread]::Sleep(60000) }); [void]$f.ShowDialog()";
        let mut child = std::process::Command::new("powershell").args(["-NoProfile", "-Command", code]).spawn().unwrap();
        let mut win = None;
        for _ in 0..60 {
            std::thread::sleep(Duration::from_millis(200));
            win = every().into_iter().find(|h| unsafe { let mut p = 0; GetWindowThreadProcessId(*h, Some(&mut p)); p == child.id() && text(|b| GetWindowTextW(*h, b)) == "IVY frozen test" });
            if win.is_some() {
                break;
            }
        }
        let h = win.expect("the window").0 as isize;
        std::thread::sleep(Duration::from_millis(600));
        close(h);
        std::thread::sleep(Duration::from_millis(1500));
        assert!(child.try_wait().unwrap().is_none(), "closing is not enough, it is frozen");
        let t = Instant::now();
        assert!(end("test", &[h]));
        child.wait().unwrap();
        eprintln!("gone after {:?}", t.elapsed());
        // One that runs with more rights than we have: said, not pretended.
        let sys = processes().into_iter().find(|p| p.exe == "services.exe").unwrap().id;
        assert!(unsafe { OpenProcess(PROCESS_TERMINATE, false, sys) }.is_err());
    }

    #[test]
    fn a_click_does_what_one_expects() {
        assert_eq!(click(&[], 5, None), Click::Open);
        assert_eq!(click(&[(1, false)], 5, None), Click::Show(1));
        assert_eq!(click(&[(1, false)], 1, None), Click::Minimize(1));
        assert_eq!(click(&[(1, true)], 0, None), Click::Show(1));
        let three = [(1, false), (2, false), (3, true)];
        assert_eq!((click(&three, 1, None), click(&three, 3, None)), (Click::Show(2), Click::Show(1)));
        assert_eq!((click(&three, 9, Some(2)), click(&three, 9, Some(7))), (Click::Show(2), Click::Show(1)));
    }

    #[test]
    fn small_pictures_in_a_frame_are_found_out() {
        let (w, h) = (96, 96);
        let draw = |f: &dyn Fn(usize, usize) -> bool| (0..w * h).flat_map(|i| [9, 9, 9, if f(i % w, i / w) { 255 } else { 0 }]).collect::<Vec<u8>>();
        let edge = |x: usize, y: usize| x == 0 || y == 0 || x == w - 1 || y == h - 1;
        let middle = |x: usize, y: usize| (32..64).contains(&x) && (32..64).contains(&y);
        assert!(framed(&draw(&|x, y| edge(x, y) || middle(x, y)), w, h));
        assert!(!framed(&draw(&|_, _| true), w, h) && !framed(&draw(&middle), w, h));
    }

    #[test]
    fn pins_stay_in_front_and_nothing_jumps() {
        let win = |h: isize, k: &str| Win { h, title: "t".into(), key: k.into(), exe: String::new() };
        let pins = [Pin { key: "b".into(), open: "b".into(), name: "B".into() }];
        let mut k = Known::default();
        let keys = |v: Vec<App>| v.into_iter().map(|a| a.key).collect::<Vec<_>>();
        assert_eq!(keys(k.apps(&[win(1, "a")], &pins, 1)), ["b", "a"]);
        // A new one in front goes to the end, and the order of the windows does not matter.
        assert_eq!(keys(k.apps(&[win(3, "c"), win(1, "a")], &pins, 3)), ["b", "a", "c"]);
        let v = k.apps(&[win(1, "a"), win(2, "b"), win(3, "c")], &pins, 2);
        assert!(v[0].active && v[0].pinned && v[0].wins.len() == 1 && !v[1].active);
        assert_eq!(keys(v), ["b", "a", "c"]);
        assert_eq!(keys(k.apps(&[win(3, "c")], &pins, 3)), ["b", "c"]);
    }

    #[test]
    fn what_only_flashes_up_gets_no_icon() {
        let (mut s, t) = (Steady::default(), Instant::now());
        let at = |ms| t + Duration::from_millis(ms);
        // At the start everything is there at once.
        assert_eq!(s.pass(at(0), vec![(1, "a")]), (vec!["a"], false));
        // A new one has to stay for a moment; one that is gone before is never seen.
        assert_eq!(s.pass(at(100), vec![(2, "b"), (1, "a")]), (vec!["a"], true));
        assert_eq!(s.pass(at(200), vec![(1, "a")]), (vec!["a"], false));
        assert_eq!(s.pass(at(300), vec![(3, "c"), (1, "a")]), (vec!["a"], true));
        assert_eq!(s.pass(at(600), vec![(3, "c"), (1, "a")]), (vec!["c", "a"], false));
        // One that went stays a little longer, in case the next one is on its way.
        assert_eq!(s.pass(at(700), vec![(3, "c")]), (vec!["c", "a"], true));
        assert_eq!(s.pass(at(1100), vec![(3, "c")]), (vec!["c"], false));
    }

    /// Only looks: `cargo test --lib -- --ignored --nocapture real_apps`
    #[test]
    #[ignore]
    fn real_apps() {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        }
        let mut k = Known::default();
        let (w, p) = (k.windows(), windows_pins());
        println!("{} windows, {} pins", w.len(), p.len());
        for a in k.apps(&w, &p, 0) {
            let i = k.icon(&a.key, &p, &w, 96);
            println!("{:<28} pinned {:<5} windows {} picture {} KB", a.name, a.pinned, a.wins.len(), i.len() / 1024);
            assert!(!a.name.is_empty());
        }
    }
}
