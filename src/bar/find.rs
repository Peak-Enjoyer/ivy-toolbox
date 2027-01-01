//! What the Start menu finds: every app and game of this PC, and files by their name.
//!
//! The list Windows keeps for its own Start menu is only the beginning. Games of Epic, games that
//! were unpacked by hand and tools like the Device Manager are not in it, so the lists of Steam, of
//! the installed programs and the shortcuts on the desktop are read too. Files come from the index
//! of Windows Search. Nothing of all this is stored or sent anywhere.
use super::apps::{key_of_link, path_item, stem, taken};
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use windows::core::{w, Interface, GUID, HSTRING, PCWSTR, PWSTR};
use windows::Win32::Storage::EnhancedStorage::PKEY_Link_TargetParsingPath;
use windows::Win32::System::Com::*;
use windows::Win32::System::Registry::*;
use windows::Win32::System::Search::*;
use windows::Win32::UI::Shell::*;

/// Something that can be started.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Entry {
    pub key: String,
    pub name: String,
    /// other words it is found by
    pub words: String,
    pub open: String,
    /// its program, and the folder it lies in, where that is known
    pub file: String,
    pub place: String,
    /// where its picture is, if not in its own file
    pub pic: String,
    /// only found by typing, like a tool of Windows
    pub quiet: bool,
}

// ---- words

/// Small letters, without accents and signs.
pub fn plain(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.to_lowercase().chars() {
        out.push(match c {
            'à' | 'á' | 'â' | 'ã' | 'ä' | 'å' => 'a',
            'ç' => 'c',
            'è' | 'é' | 'ê' | 'ë' => 'e',
            'ì' | 'í' | 'î' | 'ï' => 'i',
            'ñ' => 'n',
            'ò' | 'ó' | 'ô' | 'õ' | 'ö' => 'o',
            'ù' | 'ú' | 'û' | 'ü' => 'u',
            c if c.is_alphanumeric() => c,
            _ => ' ',
        });
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// A name without version, bits and brackets, to see whether two lists mean the same program.
fn bare(name: &str) -> String {
    let cut = name.split(['(', '[']).next().unwrap_or(name);
    let p = plain(if cut.trim().is_empty() { name } else { cut });
    let mut w: Vec<&str> = p.split(' ').collect();
    while w.len() > 1 && (w.last().is_some_and(|x| x.chars().all(|c| c.is_ascii_digit()) || ["version", "x64", "x86", "64", "32", "bit", "v"].contains(x) || (x.starts_with('v') && x[1..].chars().all(|c| c.is_ascii_digit())))) {
        w.pop();
    }
    w.join(" ")
}

/// Windows' own apps are called differently in every language; these are found in English, too.
const ENGLISH: [(&str, &str); 22] = [
    ("WindowsCalculator", "calculator calc"),
    ("WindowsNotepad", "notepad text editor"),
    ("WindowsCamera", "camera webcam"),
    ("WindowsSoundRecorder", "sound recorder voice"),
    ("WindowsAlarms", "clock alarms timer stopwatch"),
    ("ZuneMusic", "media player music video"),
    ("ZuneVideo", "movies films tv video"),
    ("YourPhone", "phone link your phone"),
    ("GetHelp", "get help support"),
    ("ScreenSketch", "snipping tool screenshot capture"),
    ("SecHealthUI", "windows security defender antivirus firewall"),
    ("CommandPalette", "command palette"),
    ("WindowsTerminal", "terminal wt console"),
    ("GamingApp", "xbox games"),
    ("XboxGamingOverlay", "game bar xbox overlay"),
    ("Windows.Photos", "photos pictures images"),
    ("WindowsStore", "microsoft store apps"),
    ("WindowsFeedbackHub", "feedback hub"),
    ("MicrosoftStickyNotes", "sticky notes"),
    ("BingWeather", "weather"),
    ("Todos", "to do list tasks"),
    ("immersivecontrolpanel", "settings options"),
];

fn roman(w: &str) -> Option<u32> {
    let all = ["i", "ii", "iii", "iv", "v", "vi", "vii", "viii", "ix", "x"];
    all.iter().position(|r| *r == w).map(|i| i as u32 + 1)
}

/// What else somebody may type for it: the name of its file, its English name, its first letters.
fn words(key: &str, name: &str, file: &str) -> String {
    let mut out: Vec<String> = vec![];
    if let Some(s) = stem(file) {
        out.push(plain(&s));
    }
    if let Some((family, _)) = key.split_once('!') {
        out.extend(ENGLISH.iter().filter(|e| family.contains(e.0)).map(|e| e.1.to_string()));
        // "Microsoft.WindowsCalculator_8wek…": the words in it
        let id = family.split('_').next().unwrap_or("").rsplit('.').next().unwrap_or("");
        let mut s = String::new();
        for c in id.chars() {
            if c.is_uppercase() && !s.is_empty() && !s.ends_with(|p: char| p.is_uppercase()) {
                s.push(' ');
            }
            s.push(c);
        }
        out.push(plain(&s));
    }
    let n = plain(name);
    let w: Vec<&str> = n.split(' ').collect();
    if let (true, Some(r)) = (w.len() > 2, w.last().and_then(|l| roman(l).or_else(|| l.parse().ok()))) {
        // "Grand Theft Auto VI" is "gta 6" to everybody.
        let first: String = w[..w.len() - 1].iter().filter_map(|x| x.chars().next()).collect();
        out.push(format!("{first} {r} {first}{r}"));
    }
    out.retain(|x| !x.is_empty() && *x != n);
    out.join(" ")
}

// ---- the registry

fn value(root: HKEY, at: &str, name: &str) -> Option<String> {
    let (at, name) = (HSTRING::from(at), HSTRING::from(name));
    let mut len = 0u32;
    unsafe {
        RegGetValueW(root, &at, &name, RRF_RT_REG_SZ, None, None, Some(&mut len)).ok().ok()?;
        let mut b = vec![0u16; len as usize / 2 + 1];
        len = b.len() as u32 * 2;
        RegGetValueW(root, &at, &name, RRF_RT_REG_SZ, None, Some(b.as_mut_ptr() as *mut _), Some(&mut len)).ok().ok()?;
        Some(String::from_utf16_lossy(&b[..b.iter().position(|c| *c == 0).unwrap_or(b.len())]).trim().to_string()).filter(|s| !s.is_empty())
    }
}

fn number(root: HKEY, at: &str, name: &str) -> Option<u32> {
    let (mut v, mut len) = (0u32, 4u32);
    unsafe { RegGetValueW(root, &HSTRING::from(at), &HSTRING::from(name), RRF_RT_REG_DWORD, None, Some(&mut v as *mut _ as *mut _), Some(&mut len)).is_ok().then_some(v) }
}

fn below(root: HKEY, at: &str) -> Vec<String> {
    let mut all = vec![];
    unsafe {
        let mut k = HKEY::default();
        if RegOpenKeyExW(root, &HSTRING::from(at), None, KEY_READ, &mut k).is_err() {
            return all;
        }
        for i in 0.. {
            let mut b = [0u16; 256];
            let mut n = 256u32;
            if RegEnumKeyExW(k, i, Some(PWSTR(b.as_mut_ptr())), &mut n, None, None, None, None).is_err() {
                break;
            }
            all.push(String::from_utf16_lossy(&b[..n as usize]));
        }
        let _ = RegCloseKey(k);
    }
    all
}

/// A program in Windows' list of installed programs.
#[derive(Clone, Debug, Default)]
pub struct Installed {
    pub id: String,
    pub name: String,
    icon: String,
    place: String,
    pub command: String,
}

pub fn programs() -> Vec<Installed> {
    const AT: &str = "SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\Uninstall";
    const OLD: &str = "SOFTWARE\\WOW6432Node\\Microsoft\\Windows\\CurrentVersion\\Uninstall";
    let mut all = vec![];
    for (root, at) in [(HKEY_LOCAL_MACHINE, AT), (HKEY_LOCAL_MACHINE, OLD), (HKEY_CURRENT_USER, AT)] {
        for id in below(root, at) {
            let k = format!("{at}\\{id}");
            let Some(name) = value(root, &k, "DisplayName") else { continue };
            if number(root, &k, "SystemComponent") == Some(1) || value(root, &k, "ParentKeyName").is_some() {
                continue;
            }
            let Some(command) = value(root, &k, "UninstallString") else { continue };
            let icon = value(root, &k, "DisplayIcon").unwrap_or_default();
            let icon = icon.trim_matches('"');
            let icon = match icon.rsplit_once(',') {
                Some((a, n)) if n.trim().parse::<i32>().is_ok() => a.trim_matches('"'),
                _ => icon,
            };
            let place = value(root, &k, "InstallLocation").unwrap_or_default();
            all.push(Installed { id, name, icon: icon.into(), place: place.trim_matches('"').trim_end_matches(['\\', '/']).replace('/', "\\"), command });
        }
    }
    all
}

/// The file and the rest of a command as it stands in the registry: with quotes, or without them
/// although there are spaces in it.
pub fn split(command: &str) -> (String, String) {
    let c = command.trim();
    if let Some(r) = c.strip_prefix('"') {
        let (a, b) = r.split_once('"').unwrap_or((r, ""));
        return (a.into(), b.trim().into());
    }
    let low = c.to_ascii_lowercase();
    let mut from = 0;
    while let Some(i) = low[from..].find(".exe") {
        let end = from + i + 4;
        if c[end..].is_empty() || c[end..].starts_with(' ') {
            return (c[..end].into(), c[end..].trim().into());
        }
        from = end;
    }
    let (a, b) = c.split_once(' ').unwrap_or((c, ""));
    (a.into(), b.trim().into())
}

/// A folder that belongs to one program, not one in which many of them live.
fn own_folder(p: &str) -> bool {
    let p = p.trim_end_matches('\\').to_lowercase();
    let n = p.split('\\').count();
    n >= 3 && !p.contains("\\windows\\") && !p.ends_with("\\windows") && !["\\common files", "\\programs", "\\appdata\\local", "\\appdata\\roaming", "\\desktop", "\\downloads", "\\documents", "\\steamapps\\common", "\\package cache"].iter().any(|e| p.ends_with(e)) && !(n == 3 && p.contains("\\users\\"))
}

fn inside(file: &str, folder: &str) -> bool {
    let (f, d) = (file.to_lowercase(), folder.trim_end_matches('\\').to_lowercase());
    !d.is_empty() && f.len() > d.len() && f.starts_with(&d) && f.as_bytes()[d.len()] == b'\\'
}

fn epic(command: &str) -> Option<&str> {
    let a = command.find("com.epicgames.launcher://apps/")? + 30;
    command[a..].split(['?', '"']).next()
}

/// The entry with which this is uninstalled. Rather none than a wrong one.
pub fn remover<'a>(e: &Entry, all: &'a [Installed]) -> Option<&'a Installed> {
    if let Some(n) = e.key.strip_prefix("steam://rungameid/") {
        return all.iter().find(|p| p.id == format!("Steam App {n}"));
    }
    if let Some(a) = epic(&e.key) {
        return all.iter().find(|p| epic(&p.command) == Some(a));
    }
    if e.file.is_empty() || e.key.contains('!') {
        return None;
    }
    let mine = bare(&e.name);
    let mut fit: Vec<(u32, usize, &Installed)> = all
        .iter()
        .filter(|p| !p.id.starts_with("Steam App ") && epic(&p.command).is_none())
        .filter_map(|p| {
            let (un, _) = split(&p.command);
            let home = if p.place.is_empty() { Path::new(&un).parent().map(|d| d.to_string_lossy().to_string()).unwrap_or_default() } else { p.place.clone() };
            let there = own_folder(&home) && inside(&e.file, &home);
            if !there && !p.icon.eq_ignore_ascii_case(&e.file) {
                return None;
            }
            let other = bare(&p.name);
            let within = |a: &str, b: &str| format!(" {a} ").contains(&format!(" {b} "));
            // The name has to have something to do with it: a shortcut to a web page that opens in
            // Firefox must not offer to uninstall Firefox.
            let like = if other == mine { 3 } else if within(&other, &mine) || within(&mine, &other) { 2 } else { return None };
            Some((like, home.len(), p))
        })
        .collect();
    fit.sort_by(|a, b| (b.0, b.1).cmp(&(a.0, a.1)));
    match fit.as_slice() {
        [] => None,
        [one] => Some(one.2),
        // Two that fit equally well: do not guess.
        [a, b, ..] if (a.0, a.1) == (b.0, b.1) && a.2.command != b.2.command => None,
        [a, ..] => Some(a.2),
    }
}

// ---- every app

/// Is this something one opens, and not a manual or an uninstaller that lies in the same list?
fn is_app(key: &str, name: &str) -> bool {
    let (k, n) = (key.to_lowercase(), name.to_lowercase());
    !["uninstall", "désinstaller", "readme", "release notes"].iter().any(|w| n.starts_with(w)) && ![".url", ".txt", ".html", ".htm", ".chm", ".pdf", ".rtf", ".ini"].iter().any(|e| k.ends_with(e)) && !k.starts_with("http") && !k.contains("unins000")
}

/// The list Windows itself uses for its Start menu.
fn of_windows() -> Vec<Entry> {
    let mut all = vec![];
    unsafe {
        let Ok(folder) = SHGetKnownFolderItem::<IShellItem>(&FOLDERID_AppsFolder, KF_FLAG_DEFAULT, None) else { return all };
        let Ok(list) = folder.BindToHandler::<_, IEnumShellItems>(None, &BHID_EnumItems) else { return all };
        loop {
            let (mut one, mut got) = ([None], 0);
            if list.Next(&mut one, Some(&mut got)).is_err() || got == 0 {
                break;
            }
            let Some(i) = one[0].take() else { break };
            let text = |f| i.GetDisplayName(f).ok().and_then(|p| taken(p));
            if let (Some(key), Some(name)) = (text(SIGDN_PARENTRELATIVEPARSING), text(SIGDN_NORMALDISPLAY)) {
                if is_app(&key, &name) {
                    let file = if key.contains('!') || key.contains("://") { None } else { i.cast::<IShellItem2>().ok().and_then(|i| i.GetString(&PKEY_Link_TargetParsingPath).ok()).and_then(|p| taken(p)) };
                    let file = file.filter(|f| f.contains(":\\")).unwrap_or_default();
                    // Where Windows names it after its file, its windows in the bar and its pin do, too.
                    let own = if key.contains(":\\") { key.to_lowercase() } else if key.starts_with('{') && file.to_lowercase().ends_with(".exe") { file.to_lowercase() } else { key.clone() };
                    all.push(Entry { open: format!("shell:AppsFolder\\{key}"), key: own, name, file, ..Default::default() });
                }
            }
        }
    }
    all
}

/// The word after `"name"` in the files of Steam.
fn vdf<'a>(text: &'a str, name: &str) -> Vec<&'a str> {
    text.lines().filter_map(|l| { let mut p = l.trim().split('"').skip(1).step_by(2); (p.next()? == name).then(|| p.next()).flatten() }).collect()
}

fn of_steam() -> Vec<Entry> {
    let Some(home) = value(HKEY_CURRENT_USER, "Software\\Valve\\Steam", "SteamPath") else { return vec![] };
    let home = home.replace('/', "\\");
    let list = std::fs::read_to_string(format!("{home}\\steamapps\\libraryfolders.vdf")).unwrap_or_default();
    let mut places: Vec<String> = vdf(&list, "path").iter().map(|p| p.replace("\\\\", "\\")).collect();
    places.push(home);
    places.sort_by_key(|p| p.to_lowercase());
    places.dedup_by(|a, b| a.eq_ignore_ascii_case(b));
    let mut all = vec![];
    for p in places {
        for f in std::fs::read_dir(format!("{p}\\steamapps")).into_iter().flatten().flatten().map(|f| f.path()) {
            if f.extension().is_none_or(|x| x != "acf") {
                continue;
            }
            let t = std::fs::read_to_string(&f).unwrap_or_default();
            let one = |n| vdf(&t, n).first().copied().unwrap_or("").to_string();
            let (id, name, dir) = (one("appid"), one("name"), one("installdir"));
            let tool = ["Steamworks", "Steam Linux", "Proton ", "SteamVR Driver"].iter().any(|w| name.starts_with(w));
            if id.is_empty() || !id.chars().all(|c| c.is_ascii_digit()) || name.is_empty() || tool {
                continue;
            }
            let at = format!("SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\Steam App {id}");
            let key = format!("steam://rungameid/{id}");
            all.push(Entry { open: key.clone(), key, name, place: format!("{p}\\steamapps\\common\\{dir}"), pic: value(HKEY_LOCAL_MACHINE, &at, "DisplayIcon").unwrap_or_default(), ..Default::default() });
        }
    }
    all
}

/// Shortcuts on the desktop and in the folders of the Start menu. Windows leaves out the second
/// one to the same program.
fn of_links() -> Vec<Entry> {
    let mut files = vec![];
    for (id, deep) in [(&FOLDERID_Desktop, 1), (&FOLDERID_PublicDesktop, 1), (&FOLDERID_Programs, 4), (&FOLDERID_CommonPrograms, 4)] {
        if let Some(p) = unsafe { SHGetKnownFolderPath(id, KF_FLAG_DEFAULT, None).ok().and_then(|p| taken(p)) } {
            walk(Path::new(&p), deep, &mut 4000, &mut |f, dir| if !dir && !f.to_string_lossy().contains("\\Startup\\") { files.push(f.to_path_buf()) });
        }
    }
    files
        .into_iter()
        .filter_map(|f| {
            let open = f.to_string_lossy().to_string();
            let name = stem(&open)?;
            match f.extension()?.to_string_lossy().to_lowercase().as_str() {
                "lnk" => {
                    let file = target(&open)?;
                    let low = file.to_lowercase();
                    let runs = [".exe", ".bat", ".cmd", ".msc", ".ps1"].iter().any(|e| low.ends_with(e));
                    (runs && is_app(&low, &name)).then(|| Entry { key: key_of_link(&open).unwrap_or(low), name, pic: open.clone(), open, file, ..Default::default() })
                }
                "url" => {
                    let t = std::fs::read_to_string(&f).ok()?;
                    let to = t.lines().find_map(|l| l.strip_prefix("URL="))?.trim().to_string();
                    (to.contains("://") && !to.starts_with("http") && !to.starts_with("file")).then(|| Entry { key: to, name, pic: open.clone(), open, ..Default::default() })
                }
                "appref-ms" => Some(Entry { key: open.to_lowercase(), name, pic: open.clone(), open, ..Default::default() }),
                _ => None,
            }
        })
        .collect()
}

fn target(link: &str) -> Option<String> {
    unsafe {
        let l: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).ok()?;
        l.cast::<IPersistFile>().ok()?.Load(&HSTRING::from(link), STGM_READ).ok()?;
        let mut b = [0u16; 1024];
        l.GetPath(&mut b, std::ptr::null_mut(), 0).ok()?;
        Some(String::from_utf16_lossy(&b[..b.iter().position(|c| *c == 0).unwrap_or(0)])).filter(|p| !p.is_empty())
    }
}

/// Goes through a folder. `left` is how many more things may be looked at.
fn walk(at: &Path, deep: u32, left: &mut usize, each: &mut dyn FnMut(&Path, bool)) {
    let Ok(dir) = std::fs::read_dir(at) else { return };
    let mut more = vec![];
    for f in dir.flatten() {
        if *left == 0 {
            return;
        }
        *left -= 1;
        // Links to folders are not followed, or it would go round in circles.
        let Ok(t) = f.file_type() else { continue };
        let p = f.path();
        each(&p, t.is_dir());
        if t.is_dir() && deep > 1 && !SKIP.iter().any(|s| f.file_name().eq_ignore_ascii_case(s)) {
            more.push(p);
        }
    }
    for p in more {
        walk(&p, deep - 1, left, each);
    }
}

/// Folders full of files nobody looks for by name.
const SKIP: [&str; 9] = [".git", "node_modules", "target", ".claude", "__pycache__", ".gradle", ".venv", "$Recycle.Bin", "System Volume Information"];

/// A program with a window, not one for the command line: that stands in the head of its file.
fn windowed(exe: &Path) -> bool {
    use std::io::{Read, Seek, SeekFrom};
    let Ok(mut f) = std::fs::File::open(exe) else { return false };
    let mut b = [0u8; 64];
    if f.read_exact(&mut b).is_err() || &b[..2] != b"MZ" {
        return false;
    }
    let at = u32::from_le_bytes([b[60], b[61], b[62], b[63]]) as u64;
    let mut h = [0u8; 94];
    f.seek(SeekFrom::Start(at)).is_ok() && f.read_exact(&mut h).is_ok() && &h[..4] == b"PE\0\0" && u16::from_le_bytes([h[92], h[93]]) == 2
}

/// Not the program itself, but one of its helpers.
fn helper(stem: &str) -> bool {
    let s = stem.to_lowercase();
    ["unins", "setup", "install", "crash", "report", "helper", "redist", "vcredist", "dxsetup", "updat", "service", "handler", "elevat", "notif", "msiexec", "maintenance", "cleanup", "repair", "compatib"].iter().any(|w| s.contains(w))
}

/// The program in the folder of something installed.
fn program_in(place: &str, name: &str) -> Option<String> {
    if !own_folder(place) {
        return None;
    }
    let squeeze = |s: &str| s.replace(' ', "");
    let (want, short) = (squeeze(&bare(name)), words("", name, "").split(' ').last().unwrap_or("").to_string());
    let mut best: Option<(u64, String)> = None;
    walk(Path::new(place), 3, &mut 3000, &mut |f, dir| {
        if dir || f.extension().is_none_or(|x| !x.eq_ignore_ascii_case("exe")) {
            return;
        }
        let Some(s) = f.file_stem().map(|s| s.to_string_lossy().to_string()) else { return };
        if helper(&s) || !windowed(f) {
            return;
        }
        let me = squeeze(&plain(&s));
        let like = if me == want || (!short.is_empty() && me == short) { 3 } else if me.contains(&want) || (me.len() > 3 && want.contains(&me)) { 2 } else { 0 };
        let size = f.metadata().map(|m| m.len() >> 20).unwrap_or(0).min(99_999);
        let score = like * 100_000 + size;
        if best.as_ref().is_none_or(|b| b.0 < score) {
            best = Some((score, f.to_string_lossy().to_string()));
        }
    });
    best.map(|b| b.1)
}

/// Installed programs Windows has no place for in its Start menu: games of Epic, and everything
/// whose installer made no shortcut.
fn of_programs(known: &[Entry], list: &[Installed]) -> Vec<Entry> {
    let mut all = vec![];
    for p in list {
        let n = p.name.to_lowercase();
        if p.id.starts_with("Steam App ") || ["redistributable", "runtime", "driver", "sdk", "targeting pack", "update for", "hotfix", "service", "component", "add-on", "addon", "bundle", "database", "toolchain", "chipset", "build tools", "development kit", "fonts", "controller", "webview"].iter().any(|w| n.contains(w)) {
            continue;
        }
        if let Some(a) = epic(&p.command) {
            let key = format!("com.epicgames.launcher://apps/{a}?action=launch&silent=true");
            // What is no longer there stays in the list of Epic sometimes.
            if Path::new(&p.place).is_dir() {
                all.push(Entry { open: key.clone(), key, name: p.name.trim().into(), place: p.place.clone(), pic: p.icon.clone(), ..Default::default() });
            }
            continue;
        }
        let home = own_folder(&p.place);
        if known.iter().any(|e| format!("{} ", bare(&e.name)).starts_with(&format!("{} ", bare(&p.name))) || (!e.file.is_empty() && (e.file.eq_ignore_ascii_case(&p.icon) || home && inside(&e.file, &p.place)))) {
            continue;
        }
        let icon = Path::new(&p.icon);
        let own = p.icon.to_lowercase().ends_with(".exe") && !helper(&stem(&p.icon).unwrap_or_default()) && windowed(icon);
        if let Some(file) = if own { Some(p.icon.clone()) } else { program_in(&p.place, &p.name) } {
            let name = p.name.split(" version ").next().unwrap_or(&p.name).trim().to_string();
            all.push(Entry { key: file.to_lowercase(), name, open: file.clone(), file, ..Default::default() });
        }
    }
    all
}

/// Tools of Windows that are in no list, by the names people look for: name, other words, what opens.
const TOOLS: [(&str, &str, &str); 26] = [
    ("Device Manager", "devmgmt drivers hardware gestionnaire peripheriques", "devmgmt.msc"),
    ("Disk Management", "diskmgmt partition drive format gestion disques", "diskmgmt.msc"),
    ("Programs and Features", "appwiz uninstall remove programmes", "appwiz.cpl"),
    ("Turn Windows features on or off", "optionalfeatures hyper-v", "OptionalFeatures.exe"),
    ("Network Connections", "ncpa adapter ethernet ip reseau", "ncpa.cpl"),
    ("Sound devices", "mmsys playback recording microphone son", "mmsys.cpl"),
    ("Volume Mixer (classic)", "sndvol", "sndvol.exe"),
    ("Power Options", "powercfg plan sleep energy alimentation", "powercfg.cpl"),
    ("Mouse Properties", "main pointer cursor souris", "main.cpl"),
    ("Internet Properties", "inetcpl proxy", "inetcpl.cpl"),
    ("System Properties", "sysdm computer name remote restore", "SystemPropertiesComputerName.exe"),
    ("Advanced system settings", "environment variables path performance", "SystemPropertiesAdvanced.exe"),
    ("System Protection", "restore point", "SystemPropertiesProtection.exe"),
    ("System Restore", "rstrui restore point restauration", "rstrui.exe"),
    ("User Accounts", "netplwiz login password", "netplwiz.exe"),
    ("DirectX Diagnostic Tool", "dxdiag graphics", "dxdiag.exe"),
    ("Color Management", "colorcpl icc profile", "colorcpl.exe"),
    ("Windows version", "winver about build", "winver.exe"),
    ("Group Policy Editor", "gpedit", "gpedit.msc"),
    ("Certificates", "certmgr", "certmgr.msc"),
    ("This PC", "my computer drives ce pc ordinateur", "shell:MyComputerFolder"),
    ("Recycle Bin", "trash corbeille deleted", "shell:RecycleBinFolder"),
    ("Fonts", "polices", "shell:Fonts"),
    ("Startup folder", "autostart demarrage", "shell:Startup"),
    ("Desktop folder", "bureau", "shell:Desktop"),
    ("App data folder", "appdata roaming", "shell:AppData"),
];

fn of_tools() -> Vec<Entry> {
    let sys = std::env::var("SystemRoot").unwrap_or("C:\\Windows".into());
    TOOLS
        .iter()
        .filter_map(|(name, also, what)| {
            let open = if what.starts_with("shell:") { what.to_string() } else { Some(format!("{sys}\\System32\\{what}")).filter(|p| Path::new(p).is_file())? };
            Some(Entry { key: format!("tool {what}"), name: name.to_string(), words: also.to_string(), pic: open.clone(), file: if open.ends_with(".exe") { open.clone() } else { String::new() }, open, quiet: true, ..Default::default() })
        })
        .collect()
}

/// Every app of this PC, by name.
pub fn everything() -> Vec<Entry> {
    let mut all = of_windows();
    let steam = of_steam();
    for e in &mut all {
        if let Some(s) = steam.iter().find(|s| s.key == e.key) {
            e.place = s.place.clone();
        }
    }
    let mut names: HashSet<String> = HashSet::new();
    all.retain(|e| names.insert(e.name.to_lowercase()));
    // Two entries for one program, as with other words behind it: the second keeps the key of Windows.
    let mut keys: HashSet<String> = HashSet::new();
    for e in &mut all {
        if !keys.insert(e.key.clone()) {
            e.key = e.open.trim_start_matches("shell:AppsFolder\\").to_string();
        }
    }
    let mut add = |list: Vec<Entry>, all: &mut Vec<Entry>| {
        for e in list {
            let same = all.iter().any(|a| a.key == e.key || bare(&a.name) == bare(&e.name) || (!e.file.is_empty() && a.file.eq_ignore_ascii_case(&e.file)));
            if !same && names.insert(e.name.to_lowercase()) {
                all.push(e);
            }
        }
    };
    add(steam, &mut all);
    add(of_links(), &mut all);
    let more = of_programs(&all, &programs());
    add(more, &mut all);
    for e in &mut all {
        e.words = words(&e.key, &e.name, &e.file);
    }
    add(of_tools(), &mut all);
    all.sort_by_cached_key(|a| plain(&a.name));
    all
}

/// The app with this key, also with the one Windows has for it, which older versions kept.
pub fn named<'a>(all: &'a [Entry], key: &str) -> Option<&'a Entry> {
    all.iter().find(|e| e.key == key).or_else(|| all.iter().find(|e| e.open.strip_prefix("shell:AppsFolder\\").is_some_and(|k| k.eq_ignore_ascii_case(key)) || (key.contains(":\\") && (e.file.eq_ignore_ascii_case(key) || e.key.eq_ignore_ascii_case(key)))))
}

// ---- files

/// A file or folder that was found.
#[derive(Clone, Debug, PartialEq)]
pub struct Found {
    pub path: String,
    pub dir: bool,
}

/// How well a name fits what was typed; 0 is not at all.
fn fits(typed: &[String], whole: &str, name: &str) -> i32 {
    let n = name.to_lowercase();
    if !typed.iter().all(|t| n.contains(t.as_str())) {
        return 0;
    }
    let s = n.rsplit_once('.').map_or(n.as_str(), |x| x.0);
    let start = |t: &str| n.match_indices(t).any(|(i, _)| i == 0 || !n[..i].ends_with(|c: char| c.is_alphanumeric()));
    if n == whole || s == whole { 100 } else if n.starts_with(whole) { 80 } else if start(whole) { 66 } else if n.contains(whole) { 46 } else if typed.iter().all(|t| start(t)) { 40 } else { 24 }
}

/// Places where much lies that nobody put there, and how deep it lies.
fn depth_of(path: &str) -> i32 {
    let p = path.to_lowercase();
    let dull = ["\\program files", "\\programdata\\", "\\windows\\", "\\node_modules\\", "\\.git\\", "\\target\\", "\\steamapps\\", "\\site-packages\\", "\\appdata\\", "\\inetpub\\", "\\amd\\"].iter().any(|d| p.contains(d));
    let near = ["\\desktop\\", "\\downloads\\", "\\documents\\", "\\pictures\\", "\\videos\\", "\\music\\"].iter().any(|d| p.contains(d));
    p.matches('\\').count() as i32 * 2 + if dull { 34 } else { 0 } - if near { 8 } else { 0 }
}

fn order(typed: &str, mut list: Vec<Found>, n: usize) -> Vec<Found> {
    let whole = typed.trim().to_lowercase();
    let words: Vec<String> = whole.split_whitespace().map(String::from).collect();
    let mut seen = HashSet::new();
    list.retain(|f| !f.path.to_lowercase().contains("\\$recycle.bin\\") && !f.path.contains("\\WindowsApps\\") && seen.insert(f.path.to_lowercase()));
    let mut rated: Vec<(i32, Found)> = list
        .into_iter()
        .enumerate()
        .filter_map(|(i, f)| {
            let name = f.path.rsplit('\\').next().unwrap_or("").to_string();
            let s = fits(&words, &whole, &name);
            // The newest come first from the index, so a little of that is kept.
            let extra = if f.path.to_lowercase().ends_with(".exe") { 10 } else if f.dir { 4 } else { 0 };
            let rate = s + extra - depth_of(&f.path) - (i as i32 / 12).min(12) - name.len() as i32 / 8;
            (s > 0).then_some((rate, f))
        })
        .collect();
    rated.sort_by(|a, b| b.0.cmp(&a.0));
    rated.into_iter().take(n).map(|r| r.1).collect()
}

/// The text of a question to the index. Everything that means something in it is made harmless.
fn question(typed: &str, begins: bool) -> Option<String> {
    let words: Vec<String> = typed
        .split_whitespace()
        .take(6)
        .map(|w| w.chars().filter(|c| !c.is_control() && !"[]%\"*?<>|:/\\".contains(*c)).take(60).collect::<String>().replace('_', "[_]").replace('\'', "''"))
        .filter(|w| !w.is_empty())
        .collect();
    if words.is_empty() {
        return None;
    }
    let like = if begins { format!("System.FileName LIKE '{}%'", words.join(" ")) } else { words.iter().map(|w| format!("System.FileName LIKE '%{w}%'")).collect::<Vec<_>>().join(" AND ") };
    Some(format!("SELECT TOP 240 System.ItemUrl, System.ItemType FROM SystemIndex WHERE SCOPE='file:' AND {like} ORDER BY System.DateModified DESC"))
}

/// "In the usual language": what OLE DB calls its own SQL.
const SQL: GUID = GUID::from_u128(0xc8b521fb_5cf3_11ce_ade5_00aa0044773d);

/// The open line to the index of Windows Search.
pub struct Index(IDBCreateCommand);

#[repr(C)]
struct Row {
    ok: [u32; 2],
    url: [u16; 1024],
    kind: [u16; 64],
}

impl Index {
    pub fn open() -> Option<Index> {
        // "Search.CollatorDSO", the way in that Windows Search offers to other programs.
        const DOOR: GUID = GUID::from_u128(0x9e175b8b_f52a_11d8_b9a5_505054503030);
        unsafe {
            let d: IDBInitialize = CoCreateInstance(&DOOR, None, CLSCTX_INPROC_SERVER).ok()?;
            d.Initialize().ok()?;
            let s = d.cast::<IDBCreateSession>().ok()?.CreateSession(None, &IDBCreateCommand::IID).ok()?;
            Some(Index(s.cast().ok()?))
        }
    }

    fn ask(&self, sql: &str) -> windows::core::Result<Vec<Found>> {
        let mut all = vec![];
        unsafe {
            let c: ICommandText = self.0.CreateCommand(None, &ICommandText::IID)?.cast()?;
            c.SetCommandText(&SQL, &HSTRING::from(sql))?;
            let mut r = None;
            c.Execute(None, &IRowset::IID, None, None, Some(&mut r))?;
            let Some(r) = r else { return Ok(all) };
            let r: IRowset = r.cast()?;
            let access: IAccessor = r.cast()?;
            let bind = |n: usize, at: usize, len: usize| DBBINDING { iOrdinal: n, obValue: at, obStatus: (n - 1) * 4, dwPart: (DBPART_VALUE.0 | DBPART_STATUS.0) as u32, dwMemOwner: DBMEMOWNER_CLIENTOWNED.0 as u32, eParamIO: DBPARAMIO_NOTPARAM.0 as u32, cbMaxLen: len, wType: DBTYPE_WSTR.0 as u16, ..Default::default() };
            let b = [bind(1, std::mem::offset_of!(Row, url), 2048), bind(2, std::mem::offset_of!(Row, kind), 128)];
            let mut h = HACCESSOR::default();
            access.CreateAccessor(DBACCESSOR_ROWDATA.0 as u32, 2, b.as_ptr(), std::mem::size_of::<Row>(), &mut h, None)?;
            let text = |t: &[u16]| String::from_utf16_lossy(&t[..t.iter().position(|c| *c == 0).unwrap_or(t.len())]);
            loop {
                let mut rows = [0usize; 32];
                let (mut got, mut at) = (0usize, [rows.as_mut_ptr(); 1]);
                // At the end it gives back fewer, and a kind word instead of an error.
                if r.GetNextRows(0, 0, &mut got, &mut at).is_err() || got == 0 {
                    break;
                }
                for k in 0..got.min(32) {
                    let mut row = Row { ok: [9; 2], url: [0; 1024], kind: [0; 64] };
                    if r.GetData(at[0].add(k).read(), h, &mut row as *mut _ as *mut _).is_ok() && row.ok[0] == 0 {
                        if let Some(path) = text(&row.url).strip_prefix("file:") {
                            all.push(Found { path: path.trim_start_matches('/').replace('/', "\\"), dir: text(&row.kind) == "Directory" });
                        }
                    }
                }
                let _ = r.ReleaseRows(got, at[0], std::ptr::null(), std::ptr::null_mut(), std::ptr::null_mut());
            }
            let _ = access.ReleaseAccessor(h, None);
        }
        Ok(all)
    }
}

/// Looks for files: in the index of Windows, and itself where that is told not to look.
#[derive(Default)]
pub struct Finder {
    index: Option<Index>,
    /// the files in places the index leaves out, and when they were read
    own: Option<(std::time::Instant, Vec<Found>)>,
}

impl Finder {
    pub fn find(&mut self, typed: &str, n: usize) -> Vec<Found> {
        let (Some(begins), Some(has)) = (question(typed, true), question(typed, false)) else { return vec![] };
        let mut list = vec![];
        // A line that was idle for long may be dead: once more with a new one.
        for _ in 0..2 {
            if self.index.is_none() {
                self.index = Index::open();
            }
            let Some(i) = &self.index else { break };
            match i.ask(&begins).and_then(|mut a| { a.extend(i.ask(&has)?); Ok(a) }) {
                Ok(a) => {
                    list = a;
                    break;
                }
                Err(_) => self.index = None,
            }
        }
        if self.own.as_ref().is_none_or(|o| o.0.elapsed().as_secs() > 90) {
            self.own = Some((std::time::Instant::now(), left_out(self.index.is_some())));
        }
        let low: Vec<String> = typed.to_lowercase().split_whitespace().map(String::from).collect();
        list.extend(self.own.iter().flat_map(|o| &o.1).filter(|f| { let p = f.path.rsplit('\\').next().unwrap_or("").to_lowercase(); low.iter().all(|w| p.contains(w.as_str())) }).take(400).cloned());
        let mut out = order(typed, list, n + 6);
        // The index sometimes still knows what was deleted a moment ago.
        out.retain(|f| Path::new(&f.path).exists());
        out.truncate(n);
        out
    }

    /// Lets go of everything when nobody searches any more.
    pub fn rest(&mut self) {
        *self = Finder::default();
    }
}

/// Files in folders of the user that Windows Search skips, or in all the usual ones when it is off.
fn left_out(index: bool) -> Vec<Found> {
    let Some(home) = std::env::var_os("USERPROFILE").map(PathBuf::from) else { return vec![] };
    let mut dirs: Vec<PathBuf> = vec![];
    if index {
        let at = "SOFTWARE\\Microsoft\\Windows Search\\CrawlScopeManager\\Windows\\SystemIndex\\WorkingSetRules";
        for id in below(HKEY_LOCAL_MACHINE, at) {
            let k = format!("{at}\\{id}");
            if number(HKEY_LOCAL_MACHINE, &k, "Include") != Some(0) {
                continue;
            }
            // "file:///C:\[…]\Users\…\": without the name of the drive in the middle
            let Some(u) = value(HKEY_LOCAL_MACHINE, &k, "URL") else { continue };
            let Some((drive, rest)) = u.strip_prefix("file:///").and_then(|r| r.split_once("]\\")) else { continue };
            let p = PathBuf::from(format!("{}{}", &drive[..drive.find('[').unwrap_or(0)], rest.trim_end_matches('\\')));
            let Ok(r) = p.strip_prefix(&home) else { continue };
            let first = r.components().next().map(|c| c.as_os_str().to_string_lossy().to_lowercase()).unwrap_or_default();
            if !first.is_empty() && !first.starts_with('.') && first != "appdata" && !rest.contains('*') {
                dirs.push(p);
            }
        }
    } else {
        dirs.extend(["Desktop", "Documents", "Downloads", "Pictures", "Videos", "Music"].map(|d| home.join(d)));
        dirs.push(PathBuf::from("C:\\Users\\Public\\Desktop"));
    }
    let (mut left, mut all) = (60_000, vec![]);
    for d in dirs {
        walk(&d, 9, &mut left, &mut |f, dir| all.push(Found { path: f.to_string_lossy().to_string(), dir }));
    }
    all
}

/// Where it lies, short: "Desktop › mods".
pub fn lies_in(path: &str) -> String {
    let Some(dir) = Path::new(path).parent().map(|p| p.to_string_lossy().to_string()) else { return String::new() };
    let home = std::env::var("USERPROFILE").unwrap_or_default();
    let d = if !home.is_empty() && inside(&dir, &home) { dir[home.len() + 1..].to_string() } else { dir };
    let parts: Vec<&str> = d.split('\\').filter(|p| !p.is_empty()).collect();
    if parts.len() > 3 { format!("{} › … › {}", parts[0], parts[parts.len() - 1]) } else { parts.join(" › ") }
}

// ---- what can be done with it

/// The words Windows itself would offer for it, like "runas" or "Uninstall".
fn verbs(i: &IShellItem) -> Vec<String> {
    use windows::Win32::UI::WindowsAndMessaging::{CreatePopupMenu, DestroyMenu, GetMenuItemCount, GetMenuItemID};
    let mut all = vec![];
    unsafe {
        let Ok(m) = i.BindToHandler::<_, IContextMenu>(None, &BHID_SFUIObject) else { return all };
        let Ok(h) = CreatePopupMenu() else { return all };
        let _ = m.QueryContextMenu(h, 0, 1, 0x7fff, CMF_NORMAL);
        for n in 0..GetMenuItemCount(Some(h)) {
            let id = GetMenuItemID(h, n);
            if id == u32::MAX || id == 0 {
                continue;
            }
            let mut v = [0u16; 128];
            if m.GetCommandString((id - 1) as usize, GCS_VERBW, None, windows::core::PSTR(v.as_mut_ptr() as *mut u8), 128).is_ok() {
                all.push(String::from_utf16_lossy(&v[..v.iter().position(|c| *c == 0).unwrap_or(0)]).to_lowercase());
            }
        }
        let _ = DestroyMenu(h);
    }
    all
}

/// What the menu of an app offers.
#[derive(Clone, Debug, Default, PartialEq, serde::Serialize)]
pub struct Offers {
    pub key: String,
    pub admin: bool,
    pub window: bool,
    pub folder: bool,
    /// the page of the app in Windows' settings, and its page in the Store
    pub settings: bool,
    pub store: bool,
    /// under which name it is uninstalled; empty: it cannot be
    pub remove: String,
    /// Windows offers it, but which program it is cannot be said for sure: its own list opens
    pub list: bool,
    /// it goes without a program of its own
    pub clean: bool,
    /// opened with it lately: path and name
    pub recent: Vec<(String, String)>,
}

fn family(key: &str) -> Option<&str> {
    key.split_once('!').map(|k| k.0).filter(|f| f.contains('_'))
}

fn package(key: &str) -> Option<windows::ApplicationModel::Package> {
    let m = windows::Management::Deployment::PackageManager::new().ok()?;
    m.FindPackagesByUserSecurityIdPackageFamilyName(&HSTRING::new(), &HSTRING::from(family(key)?)).ok()?.First().ok()?.Current().ok()
}

pub fn offers(e: &Entry) -> Offers {
    let mut o = Offers { key: e.key.clone(), folder: Path::new(&e.file).is_file() || Path::new(&e.place).is_dir(), ..Default::default() };
    let of = if e.open.starts_with("shell:AppsFolder\\") { item_of(&e.open).map(|i| verbs(&i)).unwrap_or_default() } else { vec![] };
    let exe = e.open.to_lowercase().ends_with(".exe");
    o.admin = exe || of.iter().any(|v| v == "runas");
    o.window = of.iter().any(|v| v == "opennewwindow");
    if family(&e.key).is_some() {
        o.settings = true;
        if of.iter().any(|v| v == "uninstall") && package(&e.key).is_some() {
            (o.remove, o.clean) = (e.name.clone(), true);
        }
        o.store = package(&e.key).and_then(|p| p.SignatureKind().ok()).is_some_and(|s| s == windows::ApplicationModel::PackageSignatureKind::Store);
    } else if !e.quiet {
        o.remove = remover(e, &programs()).map(|p| p.name.trim().to_string()).unwrap_or_default();
        o.list = o.remove.is_empty() && of.iter().any(|v| v == "uninstall");
    }
    o.recent = recent(&e.key);
    o
}

fn recent(key: &str) -> Vec<(String, String)> {
    let mut all = vec![];
    unsafe {
        let Ok(l) = CoCreateInstance::<_, IApplicationDocumentLists>(&ApplicationDocumentLists, None, CLSCTX_INPROC_SERVER) else { return all };
        if l.SetAppID(&HSTRING::from(key)).is_err() {
            return all;
        }
        let Ok(a) = l.GetList::<Common::IObjectArray>(ADLT_RECENT, 8) else { return all };
        for i in 0..a.GetCount().unwrap_or(0) {
            let Ok(s) = a.GetAt::<IShellItem>(i) else { continue };
            let (Some(p), Some(n)) = (s.GetDisplayName(SIGDN_FILESYSPATH).ok().and_then(|p| taken(p)), s.GetDisplayName(SIGDN_NORMALDISPLAY).ok().and_then(|p| taken(p))) else { continue };
            if all.len() < 5 && Path::new(&p).exists() {
                all.push((p, n));
            }
        }
    }
    all
}

fn item_of(address: &str) -> Option<IShellItem> {
    unsafe { SHCreateItemFromParsingName(&HSTRING::from(address), None).ok() }
}

/// Opens something, or does what a word of Windows says: "runas", "openas", "properties".
pub fn launch(address: &str, verb: &str) -> bool {
    let verb = HSTRING::from(verb);
    let mut i = SHELLEXECUTEINFOW { cbSize: std::mem::size_of::<SHELLEXECUTEINFOW>() as u32, fMask: SEE_MASK_NOASYNC, nShow: 1, ..Default::default() };
    if !verb.is_empty() {
        i.lpVerb = PCWSTR(verb.as_ptr());
    }
    let to = HSTRING::from(address);
    unsafe {
        // What stands in the list of apps is opened as the thing in that list, also where its name
        // there is a path or an address.
        let id = address.starts_with("shell:AppsFolder\\").then(|| item_of(address)).flatten().and_then(|i| SHGetIDListFromObject(&i).ok());
        match id {
            Some(id) => {
                i.fMask |= SEE_MASK_INVOKEIDLIST;
                i.lpIDList = id as *mut _;
            }
            None => i.lpFile = PCWSTR(to.as_ptr()),
        }
        let ok = ShellExecuteExW(&mut i).is_ok();
        if let Some(id) = id {
            ILFree(Some(id));
        }
        ok
    }
}

/// Shows a file in its folder.
pub fn reveal(path: &str) -> bool {
    unsafe {
        let Some(id) = path_item(path).and_then(|i| SHGetIDListFromObject(&i).ok()) else { return false };
        let ok = SHOpenFolderAndSelectItems(id, None, 0).is_ok();
        ILFree(Some(id));
        ok
    }
}

/// Starts the uninstaller of a program, which then asks itself, or takes an app of the Store off.
/// Only ever called after the user said yes to the name of it.
pub fn remove(e: &Entry) -> Result<bool, String> {
    if family(&e.key).is_some() {
        let p = package(&e.key).ok_or("Windows does not know this app any more.")?;
        let name = p.Id().and_then(|i| i.FullName()).map_err(|e| e.message())?;
        let r = windows::Management::Deployment::PackageManager::new().and_then(|m| m.RemovePackageAsync(&name)).and_then(|a| a.join()).map_err(|e| e.message())?;
        return match r.ExtendedErrorCode() {
            Ok(c) if c.is_err() => Err(c.message()),
            _ => Ok(true),
        };
    }
    let all = programs();
    let p = remover(e, &all).ok_or("This program has no uninstaller.")?;
    let (file, rest) = command_of(p);
    let (f, r) = (HSTRING::from(&file), HSTRING::from(&rest));
    let mut i = SHELLEXECUTEINFOW { cbSize: std::mem::size_of::<SHELLEXECUTEINFOW>() as u32, fMask: SEE_MASK_NOASYNC, nShow: 1, lpFile: PCWSTR(f.as_ptr()), lpParameters: PCWSTR(r.as_ptr()), ..Default::default() };
    unsafe { ShellExecuteExW(&mut i) }.map(|_| false).map_err(|e| e.message())
}

fn command_of(p: &Installed) -> (String, String) {
    let (file, rest) = split(&p.command);
    // "/I" would offer to repair it, as the old list of Windows did.
    let rest = if file.to_lowercase().contains("msiexec") { rest.replace("/I{", "/X{").replace("/i{", "/X{") } else { rest };
    (file, rest)
}

pub fn store_page(key: &str, review: bool) -> Option<String> {
    family(key).map(|f| format!("ms-windows-store://{}/?PFN={f}", if review { "review" } else { "pdp" }))
}

pub fn settings_page(key: &str) -> Option<String> {
    family(key).map(|f| format!("ms-settings:appsfeatures-app?{f}"))
}

/// The window with what is known about a file. It lives in the thread that asked for it.
pub fn properties(path: &str) {
    use windows::Win32::UI::WindowsAndMessaging::{DispatchMessageW, GetMessageW, SetTimer, TranslateMessage, MSG};
    if !launch_props(path) {
        return;
    }
    unsafe {
        let (mut m, from) = (MSG::default(), std::time::Instant::now());
        SetTimer(None, 0, 1000, None);
        while from.elapsed().as_secs() < 900 && GetMessageW(&mut m, None, 0, 0).as_bool() {
            let _ = TranslateMessage(&m);
            DispatchMessageW(&m);
        }
    }
}

fn launch_props(path: &str) -> bool {
    unsafe { SHObjectProperties(None, SHOP_FILEPATH, &HSTRING::from(path), w!("")).as_bool() }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(key: &str, name: &str, file: &str) -> Entry {
        Entry { key: key.into(), name: name.into(), file: file.into(), ..Default::default() }
    }
    fn prog(id: &str, name: &str, icon: &str, place: &str, command: &str) -> Installed {
        Installed { id: id.into(), name: name.into(), icon: icon.into(), place: place.into(), command: command.into() }
    }

    #[test]
    fn manuals_are_no_apps() {
        assert!(is_app("Microsoft.WindowsCalculator_8wekyb3d8bbwe!App", "Calculator") && is_app("{6D809377}\\Git\\git-bash.exe", "Git Bash") && is_app("steam://rungameid/1", "Game"));
        assert!(!is_app("{6D809377}\\Git\\ReleaseNotes.html", "Git Release Notes") && !is_app("x", "Uninstall Something") && !is_app("https://a.b", "Website"));
    }

    #[test]
    fn other_names_are_found() {
        let w = words("Microsoft.WindowsCalculator_8wekyb3d8bbwe!App", "Calculatrice", "");
        assert!(w.contains("calculator") && w.contains("windows calculator"), "{w}");
        let w = words("x", "Grand Theft Auto VI", "C:\\Games\\AmericasLauncher.exe");
        assert!(w.split(' ').any(|x| x == "gta6") && w.contains("gta 6") && w.contains("americaslauncher"), "{w}");
        assert_eq!(words("x", "Steam", "C:\\Steam\\steam.exe"), "");
        assert_eq!(plain("Caméra — Système"), "camera systeme");
        assert_eq!((bare("WizTree v4.31"), bare("Mozilla Firefox (x64 en-US)"), bare("Blender 5.3")), ("wiztree".into(), "mozilla firefox".into(), "blender".into()));
    }

    #[test]
    fn commands_are_taken_apart() {
        for (c, f, r) in [
            ("\"C:\\A b\\unins000.exe\" /x", "C:\\A b\\unins000.exe", "/x"),
            ("C:\\Program Files\\HoYoPlay\\uninstall.exe", "C:\\Program Files\\HoYoPlay\\uninstall.exe", ""),
            ("C:\\Users\\A B\\Discord\\Update.exe --uninstall", "C:\\Users\\A B\\Discord\\Update.exe", "--uninstall"),
            ("MsiExec.exe /I{12-3}", "MsiExec.exe", "/I{12-3}"),
            ("rundll32 x.dll,y", "rundll32", "x.dll,y"),
        ] {
            assert_eq!(split(c), (f.to_string(), r.to_string()), "{c}");
        }
        assert_eq!(command_of(&prog("", "", "", "", "MsiExec.exe /I{12-3}")).1, "/X{12-3}");
    }

    #[test]
    fn the_right_program_is_uninstalled() {
        let all = [
            prog("Discord", "Discord", "", "C:\\Users\\A\\AppData\\Local\\Discord", "C:\\Users\\A\\AppData\\Local\\Discord\\Update.exe --uninstall"),
            prog("DiscordPTB", "Discord PTB", "", "C:\\Users\\A\\AppData\\Local\\DiscordPTB", "x"),
            prog("Git_is1", "Git", "C:\\Program Files\\Git\\mingw64\\share\\git\\git.ico", "C:\\Program Files\\Git", "\"C:\\Program Files\\Git\\unins000.exe\""),
            prog("Steam App 410900", "Forts", "", "C:\\Steam\\steamapps\\common\\Forts", "s 410900"),
            prog("Steam", "Steam", "C:\\Program Files (x86)\\Steam\\uninstall.exe", "", "C:\\Program Files (x86)\\Steam\\uninstall.exe"),
            prog("e", "Fortnite", "", "C:\\Epic\\Fortnite", "\"C:\\E.exe\" \"com.epicgames.launcher://apps/fn:4:Fortnite?action=uninstall\""),
            prog("t1", "Tool One", "", "C:\\Program Files\\Suite", "1"),
            prog("t2", "Tool Two", "", "C:\\Program Files\\Suite", "2"),
            prog("bad", "Everything", "", "C:\\Program Files", "3"),
        ];
        let id = |k: &str, n: &str, f: &str| remover(&entry(k, n, f), &all).map(|p| p.id.clone());
        assert_eq!(id("d", "Discord", "C:\\Users\\A\\AppData\\Local\\Discord\\Update.exe").as_deref(), Some("Discord"));
        assert_eq!(id("d", "Discord PTB", "C:\\Users\\A\\AppData\\Local\\DiscordPTB\\Update.exe").as_deref(), Some("DiscordPTB"));
        assert_eq!(id("g", "Git GUI", "C:\\Program Files\\Git\\cmd\\git-gui.exe").as_deref(), Some("Git_is1"));
        assert_eq!(id("steam://rungameid/410900", "Forts", "").as_deref(), Some("Steam App 410900"));
        assert_eq!(id("s", "Steam", "C:\\Program Files (x86)\\Steam\\Steam.exe").as_deref(), Some("Steam"));
        assert_eq!(id("com.epicgames.launcher://apps/fn:4:Fortnite?action=launch&silent=true", "Fortnite", "").as_deref(), Some("e"));
        assert_eq!(id("t", "Tool Two", "C:\\Program Files\\Suite\\b.exe").as_deref(), Some("t2"));
        // Two in one folder and a name that says nothing, a folder for everybody, a tool of Windows.
        assert_eq!(id("t", "Viewer", "C:\\Program Files\\Suite\\v.exe"), None);
        assert_eq!(id("o", "Other", "C:\\Program Files\\Other\\o.exe"), None);
        assert_eq!(id("c", "Command Prompt", "C:\\Windows\\System32\\cmd.exe"), None);
    }

    #[test]
    fn old_keys_still_lead_to_the_app() {
        let all = [Entry { key: "c:\\steam\\steam.exe".into(), open: "shell:AppsFolder\\{7C5A}\\Steam\\Steam.exe".into(), file: "C:\\Steam\\Steam.exe".into(), ..Default::default() }, entry("A.B!App", "B", "")];
        for k in ["c:\\steam\\steam.exe", "{7C5A}\\Steam\\Steam.exe", "C:\\Steam\\steam.exe"] {
            assert_eq!(named(&all, k), Some(&all[0]), "{k}");
        }
        assert_eq!((named(&all, "A.B!App"), named(&all, "other"), named(&all, "")), (Some(&all[1]), None, None));
    }

    #[test]
    fn questions_are_harmless() {
        let q = question("it's 50%_[x] \"a", false).unwrap();
        assert!(q.contains("LIKE '%it''s%'") && q.contains("LIKE '%50[_]x%'") && q.contains("LIKE '%a%'"), "{q}");
        assert_eq!(question(" % * ", false), None);
    }

    #[test]
    fn the_best_file_comes_first() {
        let f = |p: &str| Found { path: p.into(), dir: false };
        let o = order("gta", vec![f("C:\\Program Files\\x\\y\\z\\gta.txt"), f("C:\\Users\\A\\Desktop\\my gta notes.txt"), f("C:\\Users\\A\\Desktop\\gta.exe"), f("C:\\Users\\A\\Desktop\\other.txt"), f("c:\\users\\a\\desktop\\GTA.exe")], 9);
        assert_eq!(o.iter().map(|f| f.path.as_str()).collect::<Vec<_>>(), ["C:\\Users\\A\\Desktop\\gta.exe", "C:\\Users\\A\\Desktop\\my gta notes.txt", "C:\\Program Files\\x\\y\\z\\gta.txt"]);
    }

    /// Opens what stands in IVY_OPEN, shows it in its folder and its properties:
    /// `cargo test --lib -- --ignored --nocapture real_open`
    #[test]
    #[ignore]
    fn real_open() {
        let Ok(at) = std::env::var("IVY_OPEN") else { return };
        unsafe {
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        }
        let all = everything();
        let e = named(&all, &at).expect("in the list");
        println!("{e:?}");
        println!("opened: {}, shown: {}, properties: {}", launch(&e.open, ""), reveal(&e.file), launch_props(&e.file));
        std::thread::sleep(std::time::Duration::from_secs(3));
    }

    /// Takes off an app that was put there for this test, and only such a one.
    #[test]
    #[ignore]
    fn real_remove() {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        }
        let all = everything();
        let Some(e) = all.iter().find(|e| e.key.starts_with("IvyRemoveTest_")) else { return println!("the test app is not there") };
        println!("{:?}", offers(e));
        println!("{:?}", remove(e));
    }

    /// Only looks: `cargo test --lib -- --ignored --nocapture real_find`
    #[test]
    #[ignore]
    fn real_find() {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        }
        let t = std::time::Instant::now();
        let all = everything();
        println!("{} apps in {} ms", all.len(), t.elapsed().as_millis());
        for e in all.iter().filter(|e| !e.quiet && !e.open.starts_with("shell:AppsFolder")) {
            println!("  new: {} [{}] ({}) {}", e.name, e.key, e.words, e.file);
        }
        let p = programs();
        for e in all.iter().filter(|e| !e.quiet) {
            println!("  {} ~ {} -> {}", e.name, e.words, remover(e, &p).map(|p| p.name.as_str()).unwrap_or("-"));
        }
        for n in ["Calculatrice", "Spotify", "Forts", "Bloc-notes", "Discord", "Claude", "Firefox", "Settings"] {
            let t = std::time::Instant::now();
            if let Some(e) = all.iter().find(|e| e.name == n) {
                let o = offers(e);
                println!("{n} in {} ms: admin {} window {} folder {} settings {} store {} remove {:?} clean {} recent {}", t.elapsed().as_millis(), o.admin, o.window, o.folder, o.settings, o.store, o.remove, o.clean, o.recent.len());
            }
        }
        let mut f = Finder::default();
        for q in ["ivy", "gta", "ivy toolbox", "readme", "tequila", "IVY Bar.exe", "launcher", "zzqqxx"] {
            let t = std::time::Instant::now();
            let l = f.find(q, 8);
            println!("{q}: {} in {} ms, index {}", l.len(), t.elapsed().as_millis(), f.index.is_some());
            l.iter().for_each(|x| println!("     {} {} | {}", if x.dir { "D" } else { " " }, x.path, lies_in(&x.path)));
        }
    }
}
