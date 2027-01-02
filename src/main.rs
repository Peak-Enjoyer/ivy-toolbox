#![windows_subsystem = "windows"]
//! IVY Toolbox: the window, the tray icon and the glue between them and the parts
//! (IVY Light, Side Monitors, IVY Frost, IVY Glow).
use ivy::config::{self, Config};
use ivy::engine::{self, Shared};
use ivy::modes::{self, MODES};
use ivy::{adb, bar, bright, claude, dock, gear, glow, gpu, halo, heat, keyboard, presets, ram, remap, scroll, side, taskbar, touch, wear};
use ivy::strip::Strip;
use ivy::sys::{self, News};
use ivy::{audio, capture, frost, icon, media, mine, outfit, overlay, page, pictures};
use serde_json::{json, Value};
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tao::dpi::LogicalSize;
use tao::event::{Event, StartCause, WindowEvent};
use tao::event_loop::{ControlFlow, EventLoopBuilder, EventLoopProxy, EventLoopWindowTarget};
use tao::window::{Icon, Theme, Window, WindowBuilder};
#[cfg(windows)]
use tao::platform::windows::{WindowBuilderExtWindows, WindowExtWindows};
use tray_icon::menu::{CheckMenuItem, Menu, MenuEvent, MenuItem, PredefinedMenuItem, Submenu};
use tray_icon::{MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent};
use wry::{MemoryUsageLevel, WebContext, WebView, WebViewBuilder, WebViewBuilderExtWindows, WebViewExtWindows};

enum Ev {
    Page(String),
    News(News),
    /// files dropped on the window or chosen
    Files(Vec<std::path::PathBuf>),
    Library(Vec<String>, Vec<String>),
    /// another sync preset: the looks changed along with it
    Dress,
    /// A theme has a new picture, or what went wrong
    ThemePic(String, Option<String>),
    Menu(String),
    TrayClick,
    /// the brightness of the monitors changed
    Bright(u32),
    /// a mouse button asks for something only the program can do
    Act(gear::Action),
    /// a file was chosen for the page
    Picked(String, String),
    /// a profile or macros out of a file
    GearFile(Option<gear::Export>),
    /// something about the phone changed
    Touch,
    /// something about the Claude app changed
    Claude(claude::News),
}

struct App {
    sh: Arc<Shared>,
    strip: Strip,
    pc: glow::Output,
    halo: halo::Halo,
    gear: gear::Gear,
    gear_said: Value,
    board: Arc<Mutex<keyboard::State>>,
    board_news: Arc<AtomicBool>,
    board_said: Value,
    keys_said: String,
    keys_at: Instant,
    touch: touch::Touch,
    touch_said: Value,
    claude: claude::State,
    /// this window stays in front, because the phone in it is pinned
    front: bool,
    cap_error: Arc<Mutex<Option<String>>>,
    mic_state: Arc<Mutex<audio::MicState>>,
    mic_said: Value,
    mic_at: Instant,
    grids: side::Grids,
    side_at: Instant,
    pc_at: Instant,
    dots_at: Instant,
    /// the colors of the PC the page got last
    pc_said: String,
    view: String,
    /// what is being brought into the library, how far, and what went wrong
    busy: Arc<Mutex<Option<(String, f32)>>>,
    wrong: Vec<String>,
    cool_said: String,
    room_said: Value,
    /// what the page was told about the floating taskbar, and when it was looked at
    bar_said: Value,
    bar_at: Instant,
    cool_seen: usize,
    /// what was sent last, so nothing is sent twice
    frame_said: String,
    side_said: Value,
    /// orders for the page that go out together
    bundle: std::cell::RefCell<Option<String>>,
    /// other windows cover this one completely
    covered: bool,
    resting: bool,
    covered_at: Instant,
    proxy: EventLoopProxy<Ev>,
    web: WebContext,
    // The page has to go before its window does.
    page_view: Option<WebView>,
    win: Option<Window>,
    tray: Option<TrayIcon>,
    power: Option<CheckMenuItem>,
    /// the brightness steps in the icon's menu
    ticks: Vec<(u32, CheckMenuItem)>,
    ready: bool,
    said: String,
    started: Instant,
}

fn main() {
    sys::real_pixels();
    if !sys::first_copy() {
        return;
    }
    let hidden = std::env::args().any(|a| a == "--hidden");
    let mut cfg = Config::load();
    cfg.halo.begin();
    let keys = cfg.hotkeys;
    sys::side_key(&cfg.side.key);
    sys::glow_key(&cfg.glow.key);
    sys::main_key(&cfg.main_key);
    sys::halo_key(&cfg.halo.key);
    sys::touch_key(&cfg.touch.key);
    let sh = Arc::new(Shared { cfg: Mutex::new(cfg), ..Default::default() });
    // Before the window opens, so it opens in the theme of the preset that runs.
    outfit::at_start(&sh);
    sh.other_app.store(!sys::find_processes("SyncLight.exe").is_empty(), Relaxed);
    // The ambience shortcut or a preset was on when the program closed: the side monitors are
    // part of those, unless they were switched off for that preset.
    let along = { let c = sh.cfg.lock().unwrap(); if c.glow.before.is_some() { Some(presets::screen_side(&c)) } else { presets::side_along(&c) } };
    if let Some(on) = along {
        presets::side(&sh, on);
    }

    let strip = Strip::start();
    let pc = glow::Output::start();
    let cap = capture::Capture::start();
    let cap_error = cap.error.clone();
    let grids = side::Grids::default();
    {
        let (sh, latest, grids) = (sh.clone(), cap.latest.clone(), grids.clone());
        std::thread::Builder::new().name("side".into()).spawn(move || side::run(sh, latest, grids)).unwrap();
    }
    let ears = audio::Listener::start();
    let mic = audio::Listener::microphone();
    let mic_state = mic.state.clone();
    {
        let (sh, strip, pc) = (sh.clone(), strip.clone(), pc.clone());
        std::thread::Builder::new().name("engine".into()).spawn(move || engine::run(sh, strip, pc, cap, ears, mic)).unwrap();
    }
    {
        let sh = sh.clone();
        std::thread::Builder::new().name("frost".into()).spawn(move || frost::run(sh)).unwrap();
    }
    let room = halo::Halo::start(sh.clone());
    // The program had another name and place before: starting with Windows moves along.
    if sys::run_entry(sys::MINE_BEFORE).is_some() {
        sys::set_run_entry(sys::MINE, Some(&start_command()));
        sys::set_run_entry(sys::MINE_BEFORE, None);
    }
    watch(sh.clone());

    let ev = EventLoopBuilder::<Ev>::with_user_event().build();
    let proxy = ev.create_proxy();
    {
        let (sh, p) = (sh.clone(), proxy.clone());
        std::thread::Builder::new().name("looks".into()).spawn(move || outfit::run(sh, move || { let _ = p.send_event(Ev::Dress); })).unwrap();
    }
    let gear = {
        let p = Mutex::new(proxy.clone());
        gear::Gear::start(sh.clone(), move |a| {
            let _ = p.lock().unwrap().send_event(Ev::Act(a));
        })
    };
    let touch = {
        let p = Mutex::new(proxy.clone());
        touch::Touch::start(sh.clone(), move || {
            let _ = p.lock().unwrap().send_event(Ev::Touch);
        })
    };
    wear::begin(sh.cfg.lock().unwrap().ai.dress);
    {
        let p = Mutex::new(proxy.clone());
        claude::start(&sh.cfg.lock().unwrap().ai, move |n| {
            let _ = p.lock().unwrap().send_event(Ev::Claude(n));
        });
    }
    let (board, board_news): (Arc<Mutex<keyboard::State>>, Arc<AtomicBool>) = Default::default();
    {
        let g = gear.clone();
        remap::doer(move |a, down| g.for_key(&a, down));
        let (a, b, c, d, e) = (sh.clone(), board.clone(), board_news.clone(), sh.clone(), board_news.clone());
        std::thread::Builder::new().name("keyboard".into()).spawn(move || keyboard::tend(a, b, c)).unwrap();
        std::thread::Builder::new().name("key plans".into()).spawn(move || remap::tend(d, e)).unwrap();
    }
    {
        let (p, sh, strip, pc, room, gear, touch) = (proxy.clone(), sh.clone(), strip.clone(), pc.clone(), room.clone(), gear.clone(), touch.clone());
        sys::listen(Box::new(move |n| {
            match n {
                // Straight on, not through the window: a click should not wait.
                News::Mouse(k) => return gear.pressed(k),
                News::Away => {
                    // Keys let go behind the lock screen are never heard of.
                    remap::release();
                    let off = sh.cfg.lock().unwrap().lock_off;
                    sh.away.store(off, Relaxed);
                    // Before the PC sleeps and Bluetooth is gone.
                    if off {
                        room.settle();
                    }
                }
                News::Back => {
                    pc.reopen();
                    touch.send(touch::Cmd::Wake);
                    sh.away.store(false, Relaxed);
                    room.poke.store(true, Relaxed);
                }
                // Windows does not wait for long, so this happens right here.
                News::Ending => {
                    let _ = sh.cfg.lock().unwrap().save();
                    sh.quit.store(true, Relaxed);
                    taskbar::stop();
                    // The keyboard first: it is quick, and stays behind with its light.
                    sh.board.stop();
                    room.settle();
                    strip.stop();
                    pc.stop();
                    touch.stop();
                }
                _ => {}
            }
            let _ = p.send_event(Ev::News(n));
        }));
    }
    let p = proxy.clone();
    MenuEvent::set_event_handler(Some(Arc::new(move |e: MenuEvent| {
        let _ = p.send_event(Ev::Menu(e.id.0));
    })));
    let p = proxy.clone();
    TrayIconEvent::set_event_handler(Some(move |e: TrayIconEvent| match e {
        TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } => {
            let _ = p.send_event(Ev::TrayClick);
        }
        // Where the icon is, so the wheel knows when it is turned over it.
        TrayIconEvent::Enter { rect, .. } | TrayIconEvent::Move { rect, .. } => {
            let (x, y) = (rect.position.x as i32, rect.position.y as i32);
            scroll::over_icon(Some(windows::Win32::Foundation::RECT { left: x, top: y, right: x + rect.size.width as i32, bottom: y + rect.size.height as i32 }));
        }
        TrayIconEvent::Leave { .. } => scroll::over_icon(None),
        _ => {}
    }));

    let mut app = App { sh, strip, pc, halo: room, gear, gear_said: Value::Null, board, board_news, board_said: Value::Null, keys_said: String::new(), keys_at: Instant::now(), touch, touch_said: Value::Null, claude: Default::default(), front: false, cap_error, mic_state, mic_said: Value::Null, mic_at: Instant::now(), grids, side_at: Instant::now(), pc_at: Instant::now(), dots_at: Instant::now(), pc_said: String::new(), view: "home".into(), busy: Default::default(), wrong: vec![], cool_said: String::new(), room_said: Value::Null, bar_said: Value::Null, bar_at: Instant::now(), cool_seen: 0, frame_said: String::new(), side_said: Value::Null, bundle: Default::default(), covered: false, resting: false, covered_at: Instant::now(), proxy, web: WebContext::new(Some(config::dir().join("web"))), page_view: None, win: None, tray: None, power: None, ticks: vec![], ready: false, said: String::new(), started: Instant::now() };
    ev.run(move |e, target, flow| {
        match e {
            Event::NewEvents(StartCause::Init) => {
                app.make_tray();
                let c = app.sh.cfg.lock().unwrap().clone();
                scroll::apply(&c.volume);
                let p = app.proxy.clone();
                bright::set_own(&c.screen.own);
                bright::start(c.screen.level, move |v| {
                    let _ = p.send_event(Ev::Bright(v));
                });
                scroll::start(bright::step);
                taskbar::apply(&c.taskbar);
                taskbar::start();
                // A program of its own: it goes on if this one fails, and the reverse.
                if bar::BarCfg::load().on {
                    let _ = bar::start();
                }
                if keys {
                    std::thread::spawn(|| {
                        std::thread::sleep(Duration::from_millis(500));
                        sys::hotkeys(true);
                    });
                }
                if !hidden {
                    app.open(target);
                }
            }
            Event::WindowEvent { event: WindowEvent::CloseRequested, .. } => app.close(),
            Event::WindowEvent { event: WindowEvent::Resized(_), .. } => app.sized(),
            Event::UserEvent(Ev::Bright(v)) => app.lit(v),
            Event::UserEvent(Ev::Page(s)) => app.page(&s),
            Event::UserEvent(Ev::Act(a)) => app.act(&a),
            Event::UserEvent(Ev::Picked(what, path)) => app.js("picked", &json!([what, path])),
            Event::UserEvent(Ev::GearFile(f)) => app.gear_file(f),
            Event::UserEvent(Ev::Touch) => {
                app.touched();
                if app.touch.help.swap(false, Relaxed) {
                    app.view = "touch".into();
                    app.open(target);
                    app.js("go", &json!("touch"));
                }
            }
            Event::UserEvent(Ev::Claude(n)) => match n {
                claude::News::State(s) => {
                    app.claude = s;
                    app.js("claude", &app.claude_state());
                }
                claude::News::Left => app.claude_in(false),
                claude::News::Came => app.claude_in(true),
                claude::News::Called => {
                    app.view = "ai".into();
                    app.open(target);
                    app.js("go", &json!("ai"));
                }
            },
            Event::UserEvent(Ev::Dress) => app.dressed(),
            Event::UserEvent(Ev::Files(f)) => app.bring(f),
            Event::UserEvent(Ev::Library(good, bad)) => app.brought(good, bad),
            Event::UserEvent(Ev::ThemePic(id, wrong)) => app.js("pics", &json!([pictures::list(), id, wrong])),
            Event::UserEvent(Ev::TrayClick) | Event::UserEvent(Ev::News(News::Show)) => app.open(target),
            Event::UserEvent(Ev::Menu(id)) => match id.as_str() {
                "open" => app.open(target),
                "quit" => {
                    let _ = app.sh.cfg.lock().unwrap().save();
                    app.sh.quit.store(true, Relaxed);
                    app.tray = None;
                    taskbar::stop();
                    bar::stop();
                    app.touch.stop();
                    app.close();
                    app.halo.settle();
                    app.strip.stop();
                    app.pc.stop();
                    app.sh.board.stop();
                    // Nothing may stay pressed when the listener goes.
                    remap::set(Default::default());
                    std::thread::sleep(Duration::from_millis(60));
                    *flow = ControlFlow::Exit;
                    return;
                }
                "power" => {
                    app.sh.change(|c| c.on = !c.on);
                    app.push();
                }
                "side:off" | "side:auto" | "side:on" => app.side_when(&id[5..]),

                "touch" => app.touch.send(touch::Cmd::Toggle),
                "screens_off" => bright::turn_off(),
                "volume" => {
                    app.sh.change(|c| c.volume.on = !c.volume.on);
                    scroll::apply(&app.sh.cfg.lock().unwrap().volume);
                    app.make_tray();
                    app.push();
                }
                id if id.starts_with("bright:") => {
                    if let Ok(v) = id[7..].parse() {
                        bright::set(v);
                    }
                }
                "halo" => {
                    app.sh.change(|c| c.halo.on = !c.halo.on);
                    app.make_tray();
                    app.push();
                }
                "frost" => {
                    app.sh.change(|c| c.frost.on = !c.frost.on);
                    app.make_tray();
                    app.push();
                }
                id => {
                    app.sh.change(|c| {
                        c.mode = id.into();
                        c.on = true;
                    });
                    app.push();
                }
            },
            Event::UserEvent(Ev::News(n)) => app.news(n),
            _ => {}
        }
        app.frame();
        // Nothing to draw while the window is closed: sleep until something happens.
        *flow = match &app.win {
            Some(w) => ControlFlow::WaitUntil(Instant::now() + Duration::from_millis(if w.is_minimized() { 250 } else { 33 })),
            None => ControlFlow::Wait,
        };
    });
}

fn start_command() -> String {
    std::env::current_exe().map(|p| format!("\"{}\" --hidden", p.display())).unwrap_or_default()
}

fn base64(b: &[u8]) -> String {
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

/// Green turning to red: the card of the second PC Load & Heat.
const HEAT_CARD: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" width="320" height="320" viewBox="0 0 320 320">
<defs><linearGradient id="g" x1="0" y1="1" x2="1" y2="0"><stop offset="0" stop-color="#00e05a"/><stop offset=".5" stop-color="#ffc800"/><stop offset="1" stop-color="#ff1a2e"/></linearGradient></defs>
<rect width="320" height="320" fill="url(#g)"/></svg>"##;

/// A ring with a light running round it: the card of the cooler's Spin.
const SPIN_CARD: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" width="320" height="320" viewBox="0 0 320 320"><rect width="320" height="320" fill="#050608"/>
<g fill="none" stroke="#1c5cff" stroke-width="30" stroke-linecap="round"><circle cx="160" cy="160" r="112" stroke-opacity=".12"/><path d="M160 272A112 112 0 0 1 63 104" stroke-opacity=".3"/><path d="M63 216A112 112 0 0 1 104 63" stroke-opacity=".55"/><path d="M63 104A112 112 0 0 1 216 63"/></g><circle cx="216" cy="63" r="15" fill="#cfe0ff"/></svg>"##;

/// The two gauges and numbers: the card of the cooler's PC Load & Heat.
const LOAD_CARD: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" width="320" height="320" viewBox="0 0 320 320">
<defs><linearGradient id="g" x1="0" y1="1" x2="0" y2="0"><stop offset="0" stop-color="#00e0a0"/><stop offset=".55" stop-color="#ffc400"/><stop offset="1" stop-color="#ff1f3d"/></linearGradient></defs>
<rect width="320" height="320" fill="#101014"/><rect x="12" y="24" width="28" height="272" rx="14" fill="#23232a"/><rect x="280" y="24" width="28" height="272" rx="14" fill="#23232a"/>
<rect x="12" y="110" width="28" height="186" rx="14" fill="url(#g)"/><rect x="280" y="66" width="28" height="230" rx="14" fill="url(#g)"/>
<g fill="#fff" font-family="Segoe UI, sans-serif" font-weight="700" text-anchor="middle"><text x="102" y="112" font-size="28" fill="#2f9bff">CPU</text><text x="218" y="112" font-size="28" fill="#ff7a1f">GPU</text><text x="102" y="174" font-size="50">38%</text><text x="218" y="174" font-size="50">64%</text><text x="102" y="222" font-size="30">52°</text><text x="218" y="222" font-size="30">61°</text></g></svg>"##;

/// A note on a wash of color, bright below and darker above: the card of what the PC shows.
const GLOW_CARD: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" width="320" height="320" viewBox="0 0 320 320">
<defs><radialGradient id="a" cx="10%" cy="100%" r="75%"><stop offset="0" stop-color="#ff2d9b"/><stop offset="1" stop-color="#ff2d9b" stop-opacity="0"/></radialGradient>
<radialGradient id="b" cx="95%" cy="95%" r="75%"><stop offset="0" stop-color="#ffb000"/><stop offset="1" stop-color="#ffb000" stop-opacity="0"/></radialGradient>
<radialGradient id="c" cx="50%" cy="0%" r="55%"><stop offset="0" stop-color="#00d0ff" stop-opacity=".7"/><stop offset="1" stop-color="#00d0ff" stop-opacity="0"/></radialGradient></defs>
<rect width="320" height="320" fill="#140f33"/><rect width="320" height="320" fill="url(#a)"/><rect width="320" height="320" fill="url(#b)"/><rect width="320" height="320" fill="url(#c)"/>
<g fill="#fff"><ellipse cx="124" cy="206" rx="24" ry="18"/><ellipse cx="204" cy="190" rx="24" ry="18"/></g><path d="M143 206V118l80-16v88" fill="none" stroke="#fff" stroke-width="10" stroke-linecap="round" stroke-linejoin="round"/></svg>"##;

/// Laser beams in fog: the card of Disco.
const DISCO_CARD: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" width="320" height="320" viewBox="0 0 320 320">
<defs><radialGradient id="a" cx="35%" cy="85%" r="65%"><stop offset="0" stop-color="#ff2d9b" stop-opacity=".85"/><stop offset="1" stop-color="#ff2d9b" stop-opacity="0"/></radialGradient>
<radialGradient id="b" cx="75%" cy="80%" r="60%"><stop offset="0" stop-color="#3a8bff" stop-opacity=".8"/><stop offset="1" stop-color="#3a8bff" stop-opacity="0"/></radialGradient></defs>
<rect width="320" height="320" fill="#120a24"/><rect width="320" height="320" fill="url(#a)"/><rect width="320" height="320" fill="url(#b)"/>
<g stroke-linecap="round"><g stroke="#ff4fb0"><path d="M50 330L265 -10" stroke-width="30" stroke-opacity=".28"/><path d="M50 330L265 -10" stroke-width="6"/><path d="M45 330L170 -10M60 330L330 105" stroke-width="2.5"/></g><g stroke="#6fb4ff"><path d="M270 330L70 -10" stroke-width="30" stroke-opacity=".28"/><path d="M270 330L70 -10" stroke-width="6"/><path d="M285 330L215 -10M290 330L286 -10" stroke-width="2.5"/></g></g></svg>"##;

/// A monitor on a wash of color: the card of the cooler's live screen picture.
const SCREEN_CARD: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" width="320" height="320" viewBox="0 0 320 320">
<defs><radialGradient id="a" cx="15%" cy="20%" r="70%"><stop offset="0" stop-color="#ff2d9b"/><stop offset="1" stop-color="#ff2d9b" stop-opacity="0"/></radialGradient>
<radialGradient id="b" cx="90%" cy="30%" r="70%"><stop offset="0" stop-color="#00d0ff"/><stop offset="1" stop-color="#00d0ff" stop-opacity="0"/></radialGradient>
<radialGradient id="c" cx="55%" cy="100%" r="70%"><stop offset="0" stop-color="#ffb000"/><stop offset="1" stop-color="#ffb000" stop-opacity="0"/></radialGradient></defs>
<rect width="320" height="320" fill="#231a5c"/><rect width="320" height="320" fill="url(#a)"/><rect width="320" height="320" fill="url(#b)"/><rect width="320" height="320" fill="url(#c)"/>
<g fill="none" stroke="#fff" stroke-width="9" stroke-linecap="round" stroke-linejoin="round"><rect x="76" y="98" width="168" height="104" rx="10"/><path d="M160 204v24M126 230h68"/></g></svg>"##;

/// A logo of one's own for the page, if there is one, and which themes have a picture of one's own.
fn logo() -> String {
    let p = |n: u32| std::fs::read(config::dir().join(format!("logo/logo-{n}.png"))).ok().map(|b| format!("data:image/png;base64,{}", base64(&b)));
    format!("window.LOGO={};window.PICS={}", json!([p(96).unwrap_or_default(), p(256).unwrap_or_default()]), pictures::list())
}

/// Pictures and videos of the library for the page: ivy://thumb/<id> and ivy://play/<id>.
fn serve(r: wry::http::Request<Vec<u8>>) -> wry::http::Response<std::borrow::Cow<'static, [u8]>> {
    let none = || wry::http::Response::builder().status(404).body(std::borrow::Cow::from(vec![])).unwrap();
    let raw = r.uri().path().trim_start_matches('/').to_string();
    let mut name = vec![];
    let b = raw.as_bytes();
    let mut i = 0;
    while i < b.len() {
        match (b[i], raw.get(i + 1..i + 3).and_then(|h| u8::from_str_radix(h, 16).ok())) {
            (b'%', Some(v)) => {
                name.push(v);
                i += 3;
            }
            (c, _) => {
                name.push(c);
                i += 1;
            }
        }
    }
    let name = String::from_utf8_lossy(&name).to_string();
    let Some((what, id)) = name.split_once('/') else { return none() };
    // The live screen has no file, so its card in the library is drawn here.
    if what == "thumb" && [frost::SCREEN_ITEM, frost::LOAD_ITEM, frost::HEAT_ITEM, frost::SPIN_ITEM, frost::GLOW_ITEM, frost::DISCO_ITEM].contains(&id) {
        let card = match id {
            frost::LOAD_ITEM => LOAD_CARD,
            frost::HEAT_ITEM => HEAT_CARD,
            frost::SPIN_ITEM => SPIN_CARD,
            frost::GLOW_ITEM => GLOW_CARD,
            frost::DISCO_ITEM => DISCO_CARD,
            _ => SCREEN_CARD,
        };
        return wry::http::Response::builder().header("Content-Type", "image/svg+xml").header("Access-Control-Allow-Origin", "*").body(std::borrow::Cow::from(card.as_bytes())).unwrap();
    }
    let Some(file) = (match what { "play" => frost::path(id), "theme" => pictures::file(id), _ => frost::thumb(id) }) else { return none() };
    let Ok(data) = std::fs::read(&file) else { return none() };
    let kind = match file.extension().and_then(|e| e.to_str()) {
        Some("mp4") => "video/mp4",
        Some("png") => "image/png",
        Some("gif") => "image/gif",
        _ => "image/jpeg",
    };
    let out = wry::http::Response::builder().header("Content-Type", kind).header("Accept-Ranges", "bytes").header("Access-Control-Allow-Origin", "*").header("Cache-Control", if id.starts_with("mine") { "no-cache" } else { "max-age=3600" });
    // Videos are asked for in pieces.
    let range = r.headers().get("Range").and_then(|v| v.to_str().ok()).and_then(|v| v.strip_prefix("bytes=")).and_then(|v| v.split_once('-')).map(|(a, z)| (a.parse::<usize>().unwrap_or(0), z.parse::<usize>().unwrap_or(usize::MAX)));
    if let Some((a, z)) = range.filter(|r| r.0 < data.len()) {
        let z = z.min(data.len() - 1).max(a);
        return out.status(206).header("Content-Range", format!("bytes {a}-{z}/{}", data.len())).body(data[a..=z].to_vec().into()).unwrap_or_else(|_| none());
    }
    out.body(data.into()).unwrap_or_else(|_| none())
}

/// Slow chores: is SyncLight open, how busy is the PC, are there settings to save.
fn watch(sh: Arc<Shared>) {
    std::thread::Builder::new()
        .name("watch".into())
        .spawn(move || {
            let mut load = sys::Load::default();
            let mut heat = heat::Client::default();
            let mut card: Option<Option<gpu::Gpu>> = None;
            let clock = sys::Clock::open();
            let mut sticks = ram::Client::default();
            let revs = |sh: &Shared| (sh.rev.load(Relaxed), sh.look_rev.load(Relaxed));
            let (mut saved, mut seen) = (revs(&sh), (0, 0));
            let mut turn = 0u32;
            loop {
                // Who else is there: every other second is soon enough.
                turn = turn.wrapping_add(1);
                if turn % 2 == 1 {
                    let [strip, pc, cooler, cooler_too] = sys::running(["SyncLight.exe", "SignalRgb.exe", "TRCC.exe", "USBLCDNEW.exe"]);
                    sh.other_app.store(strip, Relaxed);
                    sh.signalrgb.store(pc, Relaxed);
                    sh.trcc.store(cooler || cooler_too, Relaxed);
                }
                *sh.ram.lock().unwrap() = sticks.tend(sh.ram_want.load(Relaxed));
                sh.ram_helper.store(ram::installed(), Relaxed);
                sh.pawnio.store(ram::pawnio_dll().exists(), Relaxed);
                let (cpu, mem) = load.read();
                *sh.cpu_mem.lock().unwrap() = (cpu, mem);
                let g = if sh.gpu_want.load(Relaxed) || sh.frost_gpu.load(Relaxed) {
                    // Looked for once; asking a driver that is not there every second helps nobody.
                    card.get_or_insert_with(gpu::Gpu::open).as_ref().and_then(|g| g.read())
                } else {
                    None
                };
                *sh.gpu.lock().unwrap() = g;
                let t = heat.tend(sh.heat_want.load(Relaxed) || sh.frost_heat.load(Relaxed));
                *sh.temp.lock().unwrap() = t;
                *sh.stats.lock().unwrap() = overlay::Stats {
                    cpu: Some(cpu * 100.0),
                    cpu_temp: t,
                    cpu_mhz: clock.as_ref().and_then(|c| c.mhz()),
                    gpu: g.map(|g| g.busy * 100.0),
                    gpu_temp: g.map(|g| g.temp),
                    vram_temp: g.and_then(|g| g.vram_temp),
                    gpu_mhz: g.map(|g| g.mhz).filter(|m| *m > 0.0),
                    vram: g.and_then(|g| g.vram).map(|v| v * 100.0),
                    vram_gb: g.and_then(|g| g.gb),
                    mem: Some(mem * 100.0),
                    mem_gb: Some(sys::memory_gb()),
                };
                let rev = revs(&sh);
                // Saved once the sliders have been still for a second.
                if rev != saved && rev == seen {
                    let c = sh.cfg.lock().unwrap().clone();
                    if c.save().is_ok() {
                        saved = rev;
                    }
                }
                seen = rev;
                std::thread::sleep(Duration::from_millis(1000));
            }
        })
        .unwrap();
}

fn picture(size: usize, lit: bool) -> Vec<u8> {
    icon::own(size as u32).unwrap_or_else(|| icon::rgba(size, lit))
}

/// As big as Windows shows it, so nothing is blurred: small for title bars and the tray, big for the taskbar.
fn icon_size(big: bool) -> u32 {
    use windows::Win32::UI::WindowsAndMessaging::{GetSystemMetrics, SM_CXICON, SM_CXSMICON};
    unsafe { GetSystemMetrics(if big { SM_CXICON } else { SM_CXSMICON }) }.clamp(16, 256) as u32
}

/// The name with the version, as the title bar, the taskbar and the tray icon show it.
const NAME: &str = concat!("IVY Toolbox ", env!("CARGO_PKG_VERSION"));

fn tray_words(level: u32) -> String {
    format!("{NAME}, brightness {level}% (scroll to change)")
}

impl App {
    /// The icon next to the clock. Its menu is the brightness steps and "Quit"; all the
    /// rest waits under "More settings".
    fn make_tray(&mut self) {
        let c = self.sh.cfg.lock().unwrap().clone();
        let level = c.screen.level;
        let more = Submenu::new("More settings", true);
        let power = CheckMenuItem::with_id("power", "Lights on", true, c.on, None);
        let _ = more.append_items(&[&MenuItem::with_id("open", "Open IVY Toolbox", true, None), &power, &PredefinedMenuItem::separator()]);
        // A single "&" would be read as "underline the next letter".
        let item = |m: &modes::ModeDef| MenuItem::with_id(m.id, m.name.replace('&', "&&"), true, None);
        for f in c.favs.iter().filter_map(|f| modes::def(f)) {
            let _ = more.append(&item(f));
        }
        if !c.favs.is_empty() {
            let _ = more.append(&PredefinedMenuItem::separator());
        }
        let mut groups: Vec<&str> = vec![];
        for m in MODES {
            if !groups.contains(&m.group) {
                groups.push(m.group);
            }
        }
        for g in groups {
            let sub = Submenu::new(g, true);
            for m in MODES.iter().filter(|m| m.group == g) {
                let _ = sub.append(&item(m));
            }
            let _ = more.append(&sub);
        }
        let sides = Submenu::new("Side monitors", true);
        for (k, text) in [("off", "Off"), ("auto", "While a game is full screen"), ("on", "Always on")] {
            let _ = sides.append(&CheckMenuItem::with_id(format!("side:{k}"), text, true, c.side.when == k, None));
        }

        let cool = CheckMenuItem::with_id("frost", "Water cooling screen", true, c.frost.on, None);
        let room = CheckMenuItem::with_id("halo", "Room lights (IVY Halo)", true, c.halo.on, None);
        let volume = CheckMenuItem::with_id("volume", "Scroll on taskbar for volume", true, c.volume.on, None);
        let phone = MenuItem::with_id("touch", "Phone (IVY Touch)", true, None);
        let _ = more.append_items(&[&PredefinedMenuItem::separator(), &sides, &cool, &room, &volume, &phone, &PredefinedMenuItem::separator(), &MenuItem::with_id("screens_off", "Turn off screens", true, None)]);

        let menu = Menu::new();
        self.ticks = bright::STEPS.iter().map(|&v| (v, CheckMenuItem::with_id(format!("bright:{v}"), format!("{v}%"), true, v == level, None))).collect();
        for (_, tick) in &self.ticks {
            let _ = menu.append(tick);
        }
        let _ = menu.append_items(&[&PredefinedMenuItem::separator(), &more, &MenuItem::with_id("quit", "Quit", true, None)]);
        self.power = Some(power);
        if let Some(t) = &self.tray {
            t.set_menu(Some(Box::new(menu)));
            return;
        }
        let n = icon_size(false);
        let ic = tray_icon::Icon::from_rgba(picture(n as usize, true), n, n).unwrap();
        self.tray = TrayIconBuilder::new().with_menu(Box::new(menu)).with_menu_on_left_click(false).with_tooltip(tray_words(level)).with_icon(ic).build().ok();
    }


    /// The brightness changed, from the menu, the wheel or the slider.
    fn lit(&mut self, v: u32) {
        // A tick clicked a second time unticks itself, so they are set every time.
        for (step, tick) in &self.ticks {
            tick.set_checked(*step == v);
        }
        if let Some(t) = &self.tray {
            let _ = t.set_tooltip(Some(tray_words(v)));
        }
        if self.sh.cfg.lock().unwrap().screen.level != v {
            self.sh.change(|c| c.screen.level = v);
        }
        self.js("screen", &json!({ "level": v, "screens": bright::monitors() }));
    }

    /// A preset may bring a brightness for the monitors, and give the old one back.
    fn level(&self) {
        let v = self.sh.cfg.lock().unwrap().screen.level;
        if v != bright::level() {
            bright::set(v);
        }
    }

    fn side_when(&mut self, when: &str) {
        self.sh.side_dismissed.store(false, Relaxed);
        self.sh.side_called.store(false, Relaxed);
        self.sh.change(|c| c.side.when = when.into());
        self.make_tray();
        self.push();
    }

    fn open(&mut self, target: &EventLoopWindowTarget<Ev>) {
        if let Some(w) = &self.win {
            w.set_minimized(false);
            w.set_visible(true);
            w.set_focus();
            return;
        }
        let ui = self.sh.cfg.lock().unwrap().ui.clone();
        // In the colors of the theme from the first moment on.
        let [r, g, b] = config::rgb(&ui.back).unwrap_or([20, 21, 23]);
        let win = WindowBuilder::new()
            .with_title(NAME)
            .with_inner_size(LogicalSize::new(ui.w, ui.h))
            .with_min_inner_size(LogicalSize::new(560.0, 440.0))
            .with_maximized(ui.max)
            .with_theme(Some(if ui.day { Theme::Light } else { Theme::Dark }))
            .with_background_color((r, g, b, 255))
            .with_window_icon({ let n = icon_size(false); Icon::from_rgba(picture(n as usize, true), n, n).ok() })
            .with_taskbar_icon({ let n = icon_size(true); Icon::from_rgba(picture(n as usize, true), n, n).ok() })
            .build(target);
        let Ok(win) = win else { return };
        let (p, p2) = (self.proxy.clone(), self.proxy.clone());
        let view = WebViewBuilder::new_with_web_context(&mut self.web)
            // Files are read away from the window's own thread, so scrolling stays smooth.
            .with_asynchronous_custom_protocol("ivy".into(), |_, r, out| {
                std::thread::spawn(move || out.respond(serve(r)));
            })
            .with_drag_drop_handler(move |e| {
                if let wry::DragDropEvent::Drop { paths, .. } = e {
                    let _ = p2.send_event(Ev::Files(paths));
                }
                true
            })
            .with_background_color((r, g, b, 255))
            // F5 would empty the page, and Ctrl and plus belongs to our own zoom.
            .with_browser_accelerator_keys(false)
            .with_initialization_script(page::look(&ui, env!("CARGO_PKG_VERSION")))
            .with_initialization_script(logo())
            .with_html(page::html())
            .with_ipc_handler(move |r| {
                let _ = p.send_event(Ev::Page(r.into_body()));
            })
            .build(&win);
        self.ready = false;
        self.said.clear();
        self.page_view = view.ok();
        if let Some(v) = self.page_view.as_ref().filter(|_| (ui.zoom - 1.0).abs() > 0.001) {
            let _ = v.zoom(ui.zoom as f64);
        }
        sys::frame_color(win.hwnd() as isize, &ui.bar, ui.day);
        claude::mind(win.hwnd() as isize);
        self.win = Some(win);
        self.front = false;
        self.pinned();
        self.sh.window_open.store(true, Relaxed);
    }

    /// While nobody can see the window, the page gives back what memory it can, also on the graphics card.
    fn thrift(&self, v: bool) {
        if let Some(p) = &self.page_view {
            let _ = p.set_memory_usage_level(if v { MemoryUsageLevel::Low } else { MemoryUsageLevel::Normal });
        }
    }

    /// The window opens again as big as it was.
    fn sized(&mut self) {
        let Some(w) = self.win.as_ref().filter(|w| !w.is_minimized()) else { return };
        let (max, size) = (w.is_maximized(), w.inner_size().to_logical::<f64>(w.scale_factor()));
        if size.width < 100.0 {
            return;
        }
        self.sh.look(|u| {
            u.max = max;
            if !max {
                (u.w, u.h) = (size.width.round(), size.height.round());
            }
        });
    }

    /// Closing the window frees the browser part; the lights go on from the tray.
    fn close(&mut self) {
        // Claude goes back to where it was before it came here.
        claude::let_go();
        // Before the window goes: Windows would take the phone's along without a word.
        dock::let_go();
        self.touch.send(touch::Cmd::HomeGone);
        self.sh.window_open.store(false, Relaxed);
        self.sh.side_view.store(false, Relaxed);
        self.sh.frost_view.store(false, Relaxed);
        self.sh.glow_view.store(false, Relaxed);
        self.sh.halo_view.store(false, Relaxed);
        self.sh.gear_view.store(false, Relaxed);
        self.sh.board_view.store(false, Relaxed);
        self.touch.send(touch::Cmd::View(false));
        remap::capture(false);
        *self.sh.halo_test.lock().unwrap() = None;
        self.page_view = None;
        self.win = None;
        self.ready = false;
    }

    fn js(&self, f: &str, v: &Value) {
        if let (Some(w), true) = (&self.page_view, self.ready) {
            let order = format!("ivy.{f}({v})");
            match &mut *self.bundle.borrow_mut() {
                // Each keeps to itself: when one fails, the others still arrive.
                Some(all) => all.extend(["try{", &order, "}catch(e){console.error(e)}"]),
                None => drop(w.evaluate_script(&order)),
            }
        }
    }

    /// Another page, or a new window: it needs every picture again, also those that did not change.
    fn seen_nothing(&mut self) {
        self.cool_seen = 0;
        self.covered = false;
        self.resting = false;
        self.side_said = Value::Null;
        for s in [&mut self.frame_said, &mut self.pc_said, &mut self.keys_said] {
            s.clear();
        }
    }

    /// One trip to the page for all there is to say.
    fn frame(&mut self) {
        self.bundle.replace(Some(String::new()));
        self.look_around();
        if let (Some(all), Some(w)) = (self.bundle.take().filter(|a| !a.is_empty()), &self.page_view) {
            let _ = w.evaluate_script(&all);
        }
    }

    fn strip_state(&self) -> Value {
        let s = self.strip.state.lock().unwrap().clone();
        json!({ "connected": s.connected, "lamps": s.lamps, "button": s.button, "firmware": s.firmware, "fps": s.fps.round(),
            "other": self.sh.other_app.load(Relaxed), "error": *self.cap_error.lock().unwrap(),
            "side": self.sh.side_showing.load(Relaxed), "away": self.sh.side_dismissed.load(Relaxed), "key_ok": sys::SIDE_KEY_OK.load(Relaxed), "main_key_ok": sys::MAIN_KEY_OK.load(Relaxed),
            "heat": heat::installed(), "temp": *self.sh.temp.lock().unwrap(),
            "gpu": *self.sh.gpu.lock().unwrap(), "load": if self.sh.cfg.lock().unwrap().mode == "load" { let (c, m) = *self.sh.cpu_mem.lock().unwrap(); json!([(c * 100.0).round(), (m * 100.0).round()]) } else { json!(null) },
            "pc": self.pc_state(),
            "waited": self.started.elapsed() > Duration::from_secs(4) })
    }

    fn room_state(&self) -> Value {
        let mut v = serde_json::to_value(&*self.halo.state.lock().unwrap()).unwrap_or_default();
        v["key_ok"] = json!(sys::HALO_KEY_OK.load(Relaxed));
        v
    }

    fn pc_state(&self) -> Value {
        json!({ "board": self.pc.state.lock().unwrap().board, "signalrgb": self.sh.signalrgb.load(Relaxed),
            "ram": *self.sh.ram.lock().unwrap(), "ram_helper": self.sh.ram_helper.load(Relaxed), "pawnio": self.sh.pawnio.load(Relaxed),
            "key_ok": sys::GLOW_KEY_OK.load(Relaxed), "ambience": self.sh.cfg.lock().unwrap().glow.before.is_some() })
    }

    /// Everything the page needs, after a change that did not come from the page.
    /// Another look is on, or something about it was decided.
    fn dressed(&mut self) {
        let c = self.sh.cfg.lock().unwrap().clone();
        if let Some(w) = &self.win {
            sys::frame_color(w.hwnd() as isize, &c.ui.bar, c.ui.day);
        }
        self.touch.send(touch::Cmd::Changed);
        self.js("dress", &outfit::state(&c));
    }

    fn push(&mut self) {
        let c = self.sh.cfg.lock().unwrap().clone();
        if let Some(p) = &self.power {
            p.set_checked(c.on);
        }
        if !self.ready {
            return;
        }
        let (lay, _) = engine::layout(&c);
        let shows: Vec<Value> = capture::displays()
            .iter()
            .enumerate()
            .map(|(i, d)| {
                let (w, h) = (d.rect.right - d.rect.left, d.rect.bottom - d.rect.top);
                json!({ "name": d.name, "primary": d.primary, "x": d.rect.left, "y": d.rect.top, "w": w, "h": h, "label": format!("{}: {w} × {h}{}", i + 1, if d.primary { ", main" } else { "" }) })
            })
            .collect();
        let mine = mine::summary(&c);
        // Before the personal places are taken out below: what they wear stands in them.
        let dress = outfit::state(&c);
        // The window needs the names and little pictures, not all that each place keeps.
        let c = Config { mine: Default::default(), ..c };
        let v = json!({ "presets_sync": presets::PRESETS, "halo": halo::about(), "room": self.room_state(), "gear": gear::about(), "macros": self.gear.macros.lock().unwrap().list(), "mouse": *self.gear.state.lock().unwrap(), "keyboard": keyboard::about(), "board": self.board_state(), "screens": bright::monitors(), "taskbar": taskbar::about(), "bar": bar::about(), "dress": dress, "outfits": outfit::about(), "touch": self.touch_state(), "claude": self.claude, "claude_mod": wear::installed(), "touch_about": touch::about(), "mine": mine, "cfg": c, "modes": modes::about(), "displays": shows, "aspect": lay.aspect, "auto": sys::run_entry(sys::MINE).is_some(),
            "theirs": sys::run_entry(sys::THEIRS).is_some(), "strip": self.strip_state(), "view": self.view, "library": frost::library(), "frames": frost::frames(),
            "presets": overlay::PRESETS.iter().map(|p| json!({ "id": p.0, "name": p.1, "items": overlay::preset(p.0) })).collect::<Vec<_>>(),
            "fonts": overlay::FONTS.iter().map(|f| json!([f.0, f.1])).collect::<Vec<_>>(), "cool": self.cool_state(),
            "spots": c.glow.parts.iter().map(glow::spots).collect::<Vec<_>>(), "rings": c.glow.parts.iter().map(glow::circle).collect::<Vec<_>>(), "rgb_auto": sys::run_entry(sys::SIGNALRGB).is_some(),
            "gauge": { "vals": (["cgreen", "cred", "ggreen", "gred", "mgreen", "mred"].iter().map(|k| (k.to_string(), glow::gauge_point(&c, k))).collect::<std::collections::HashMap<_, _>>()),
                "colors": glow::gauge_scale(&c).iter().map(|c| c.hex()).collect::<Vec<_>>() } });
        self.js("state", &v);
    }

    fn touch_state(&self) -> Value {
        let mut v = json!(*self.touch.state.lock().unwrap());
        v["key_ok"] = json!(sys::TOUCH_KEY_OK.load(Relaxed));
        v
    }

    fn claude_state(&self) -> Value {
        json!({ "state": self.claude, "cfg": self.sh.cfg.lock().unwrap().ai, "mod": wear::installed() })
    }

    /// Claude belongs into this window, or floats.
    fn claude_in(&self, v: bool) {
        self.sh.aside(|c| c.ai.inside = v);
        claude::inside(v);
        self.js("claude", &self.claude_state());
    }

    /// Keeps this window in front of others while a pinned phone sits in it.
    fn pinned(&mut self) {
        let want = { let s = self.touch.state.lock().unwrap(); s.front && s.inside && s.step == "open" };
        if let Some(w) = self.win.as_ref().filter(|_| want != self.front) {
            w.set_always_on_top(want);
            self.front = want;
        }
    }

    /// Tells the page how the phone is doing, if that is news.
    fn touched(&mut self) {
        self.pinned();
        if self.ready {
            let t = self.touch_state();
            if t != self.touch_said {
                self.js("touch", &t);
                self.touch_said = t;
            }
        }
    }

    fn board_state(&self) -> Value {
        let mut s = self.board.lock().unwrap().clone();
        s.keys = remap::STATE.lock().unwrap().clone();
        s.keys.out = self.sh.board_out.load(Relaxed);
        json!(s)
    }

    fn cool_state(&self) -> Value {
        let sh = &self.sh;
        json!({ "on": sh.frost_on.load(Relaxed), "error": *sh.frost_error.lock().unwrap(), "note": *sh.frost_note.lock().unwrap(), "trcc": sh.trcc.load(Relaxed),
            "busy": *self.busy.lock().unwrap(), "wrong": self.wrong, "heat": heat::installed(), "fps": sh.frost_fps.load(Relaxed) })
    }

    /// Brings files into the library, one after the other, without holding up the window.
    fn bring(&mut self, files: Vec<std::path::PathBuf>) {
        let files: Vec<_> = files.into_iter().filter(|f| f.is_file()).collect();
        // On the page of the themes, a picture is meant for the theme in use.
        if let ("themes", Some(f)) = (self.view.as_str(), files.first().cloned()) {
            let id = self.sh.cfg.lock().unwrap().ui.theme.clone();
            return self.theme_pic(id, move || Some(f));
        }
        if files.is_empty() || self.busy.lock().unwrap().is_some() {
            return;
        }
        self.wrong.clear();
        *self.busy.lock().unwrap() = Some((String::new(), 0.0));
        let (busy, p) = (self.busy.clone(), self.proxy.clone());
        std::thread::spawn(move || {
            let (good, bad) = frost::add(files, &|name, k| *busy.lock().unwrap() = Some((name, k)));
            *busy.lock().unwrap() = None;
            let _ = p.send_event(Ev::Library(good, bad));
        });
    }

    /// Gives a theme a picture of one's own. Reading it takes a moment, so not on the window's thread.
    fn theme_pic(&self, id: String, which: impl FnOnce() -> Option<std::path::PathBuf> + Send + 'static) {
        let p = self.proxy.clone();
        std::thread::spawn(move || {
            if let Some(f) = which() {
                let wrong = pictures::set(&id, &f).err();
                let _ = p.send_event(Ev::ThemePic(id, wrong));
            }
        });
    }

    fn brought(&mut self, good: Vec<String>, bad: Vec<String>) {
        self.wrong = bad;
        if let Some(id) = good.first().cloned() {
            self.sh.change(|c| {
                c.frost.item = id;
                c.frost.on = true;
            });
        }
        self.push();
    }

    fn look_around(&mut self) {
        if self.gear.news.swap(false, Relaxed) | self.board_news.swap(false, Relaxed) {
            self.push();
        }
        if self.halo.news.swap(false, Relaxed) {
            self.make_tray();
            self.push();
        }
        let rest = self.covered || self.win.as_ref().is_some_and(|w| w.is_minimized());
        if rest != self.resting {
            self.resting = rest;
            self.thrift(rest);
        }
        if !self.ready || self.win.as_ref().is_none_or(|w| w.is_minimized()) {
            return;
        }
        // What nobody can see does not have to move.
        if self.covered_at.elapsed() > Duration::from_millis(500) {
            self.covered_at = Instant::now();
            let c = self.win.as_ref().is_some_and(|w| !w.is_focused() && sys::covered(w.hwnd() as isize));
            if c != self.covered {
                self.covered = c;
                self.js("covered", &json!(c));
            }
        }
        // Thirty times a second, so without the text formatting machinery.
        let hex = |b: &[u8]| {
            const DIGIT: &[u8; 16] = b"0123456789abcdef";
            b.iter().flat_map(|x| [DIGIT[(x >> 4) as usize] as char, DIGIT[(x & 15) as usize] as char]).collect::<String>()
        };
        let f = hex(&self.sh.preview.lock().unwrap());
        if !f.is_empty() && f != self.frame_said {
            self.js("frame", &json!(f));
            self.frame_said = f;
        }
        // The floating taskbar has a gallery of its own, so its settings can change over there.
        if (self.view == "bar" || self.view == "home") && self.bar_at.elapsed() > Duration::from_secs(1) {
            self.bar_at = Instant::now();
            let b = bar::about();
            if b != self.bar_said {
                self.js("bar", &b);
                self.bar_said = b;
            }
        }
        // The picture of the PC: twenty times a second is plenty, and only if it changed.
        if self.sh.glow_view.load(Relaxed) && self.pc_at.elapsed() > Duration::from_millis(45) {
            self.pc_at = Instant::now();
            let p = hex(&self.sh.glow_preview.lock().unwrap());
            if !p.is_empty() && p != self.pc_said {
                self.js("pc", &json!(p));
                self.pc_said = p;
            }
        }
        // The keyboard shows nine pictures a second, so its likeness needs no more.
        if self.sh.board_view.load(Relaxed) && self.keys_at.elapsed() > Duration::from_millis(50) {
            self.keys_at = Instant::now();
            let p = hex(&self.sh.board_preview.lock().unwrap());
            if !p.is_empty() && p != self.keys_said {
                self.js("keys", &json!(p));
                self.keys_said = p;
            }
        }
        let t = std::mem::take(&mut *self.sh.thumbs.lock().unwrap());
        if !t.is_empty() {
            self.js("thumbs", &json!(t.iter().map(|(k, v)| (k.clone(), hex(v))).collect::<std::collections::HashMap<_, _>>()));
        }
        if self.sh.side_view.load(Relaxed) && self.side_at.elapsed() > Duration::from_millis(60) {
            self.side_at = Instant::now();
            let g = self.grids.lock().unwrap().clone();
            let v: serde_json::Map<String, Value> = g.iter().map(|(k, g)| (k.clone(), json!([g.w, g.h, hex(&g.px.iter().flat_map(|c| c.bytes()).collect::<Vec<u8>>())]))).collect();
            let v = json!(v);
            if v != self.side_said {
                self.js("side", &v);
                self.side_said = v;
            }
        }
        if self.sh.frost_view.load(Relaxed) {
            let p = self.sh.frost_preview.lock().unwrap().clone();
            // The whole picture counts: plain colors differ in a few bytes only.
            let mark = p.iter().fold(0xcbf2_9ce4_8422_2325usize, |a, x| (a ^ *x as usize).wrapping_mul(0x100_0000_01b3));
            if !p.is_empty() && mark != self.cool_seen {
                self.cool_seen = mark;
                self.js("cool", &json!(base64(&p)));
            }
            if self.sh.frost_changed.swap(false, Relaxed) {
                let id = self.sh.cfg.lock().unwrap().frost.item.clone();
                self.js("coolItem", &json!(id));
            }
        }
        // How loud the microphone is, while its preset is being looked at.
        if self.view == "sync" && self.mic_at.elapsed() > Duration::from_millis(60) {
            self.mic_at = Instant::now();
            if presets::hears_mic(&self.sh.cfg.lock().unwrap()) {
                let mut v = json!(*self.mic_state.lock().unwrap());
                v["level"] = json!(self.sh.mic_level.load(Relaxed) / 10);
                if v != self.mic_said {
                    self.js("mic", &v);
                    self.mic_said = v;
                }
            }
        }
        let c = self.cool_state();
        if c.to_string() != self.cool_said {
            self.cool_said = c.to_string();
            self.js("coolState", &c);
        }
        // Other pages only show a dot for these two, so now and then is enough.
        let now_and_then = self.dots_at.elapsed() > Duration::from_secs(2);
        if now_and_then {
            self.dots_at = Instant::now();
        }
        if self.view == "halo" || self.view == "home" || now_and_then {
            let r = self.room_state();
            if r != self.room_said {
                self.js("room", &r);
                self.room_said = r;
            }
        }
        if self.view == "mouse" || self.view == "home" || now_and_then {
            let g = json!(*self.gear.state.lock().unwrap());
            if g != self.gear_said {
                self.js("mouse", &g);
                self.gear_said = g;
            }
        }
        if self.view == "keyboard" || self.view == "home" || now_and_then {
            let b = self.board_state();
            if b != self.board_said {
                self.js("board", &b);
                self.board_said = b;
            }
        }
        let s = self.strip_state();
        let text = s.to_string();
        if text != self.said {
            self.said = text;
            self.js("strip", &s);
        }
    }

    fn news(&mut self, n: News) {
        match n {
            News::Bar => {
                // A personal place takes every change in the bar.
                outfit::take_in(&self.sh);
                // Decided in the bar that it is for the preset: only here is that kept.
                if bar::BarCfg::load().worn.is_some_and(|w| w.keep) {
                    outfit::keep(&self.sh, "preset");
                }
                return self.dressed();
            }
            News::Key(1) => self.sh.change(|c| c.on = !c.on),
            News::Key(2) => self.sh.change(|c| {
                let list: Vec<String> = if c.favs.is_empty() { MODES.iter().map(|m| m.id.to_string()).collect() } else { c.favs.clone() };
                let at = list.iter().position(|m| *m == c.mode).map(|i| i + 1).unwrap_or(0);
                c.mode = list[at % list.len()].clone();
                c.on = true;
            }),
            News::Key(5) => {
                side::toggle(&self.sh);
                // The window shows the switch, and the menu when it is on.
                self.make_tray();
            }
            News::Key(6) => {
                glow::toggle_ambience(&self.sh);
                self.strip.take_back();
                self.level();
                // The tick at "Water cooling screen" may have changed.
                self.make_tray();
            }
            News::Key(8) => {
                self.sh.change(|c| c.halo.on = !c.halo.on);
                self.make_tray();
            }
            News::Key(9) => return self.touch.send(touch::Cmd::Toggle),
            News::Key(7) => {
                self.sh.main_glow.fetch_xor(true, Relaxed);
                return;
            }
            News::Key(k) => self.sh.change(|c| c.brightness = (c.brightness + if k == 3 { 10.0 } else { -10.0 }).clamp(5.0, 100.0)),
            News::ScreensChanged => {
                self.sh.screens.fetch_add(1, Relaxed);
                bright::rescan();
            }
            News::Back => bright::rescan(),
            _ => return,
        }
        self.push();
    }

    /// What a mouse button asked for.
    fn act(&mut self, a: &gear::Action) {
        let sh = self.sh.clone();
        let step = |up: bool| {
            let now = bright::level();
            let next = if up { bright::STEPS.iter().copied().filter(|v| *v > now).min() } else { bright::STEPS.iter().copied().filter(|v| *v < now).max() };
            bright::set(next.unwrap_or(now));
        };
        match a.id.as_str() {
            "bright_up" => return step(true),
            "bright_down" => return step(false),
            "bright" => return bright::set(a.arg.parse::<u32>().unwrap_or(100).min(100)),
            "screens_off" => return bright::turn_off(),
            "lights" => return self.news(News::Key(1)),
            "sides" => return self.news(News::Key(5)),
            "halo" => return self.news(News::Key(8)),
            "preset" => {
                let on = presets::active(&sh.cfg.lock().unwrap()).is_some_and(|p| p.id == a.arg);
                return self.page(&json!({ "cmd": if on { "preset_off" } else { "preset" }, "id": a.arg }).to_string());
            }
            "mine" => return self.page(&json!({ "cmd": "mine", "do": "load", "i": a.arg.parse::<u64>().unwrap_or(0) }).to_string()),
            "mine_next" => return self.page(r#"{"cmd":"mine","do":"next"}"#),
            "profile_next" => sh.change(|c| c.gear.profile = (c.gear.profile + 1) % c.gear.profiles.len().max(1)),
            "profile" => sh.change(|c| {
                let i = a.arg.parse::<usize>().unwrap_or(0);
                if i < c.gear.profiles.len() {
                    c.gear.profile = i;
                }
            }),
            "gear_pause" => sh.change(|c| c.gear.paused = !c.gear.paused),
            "game" | "board_light" | "board_next" if !sh.cfg.lock().unwrap().keyboard.active => return,
            "game" => sh.change(|c| c.keyboard.game.on = !c.keyboard.game.on),
            "board_light" => sh.change(|c| c.keyboard.light.on = !c.keyboard.light.on),
            "board_next" => sh.change(|c| c.keyboard.profile = (c.keyboard.profile + 1) % c.keyboard.profiles.len().max(1)),
            _ => return,
        }
        self.push();
    }

    /// A profile or macros came out of a file.
    fn gear_file(&mut self, f: Option<gear::Export>) {
        let Some(f) = f else { return self.js("picked", &json!(["wrong", ""])) };
        let (mut p, mut keys) = (f.profile, f.keys);
        {
            // Macros get new numbers, so they never take the place of others.
            let mut m = self.gear.macros.lock().unwrap();
            let mut all = m.list().to_vec();
            for (k, mut x) in f.macros.into_iter().enumerate() {
                if all.contains(&x) {
                    continue;
                }
                let id = format!("m{:x}{k}", std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis()));
                for b in p.iter_mut().flat_map(|p| &mut p.buttons).chain(keys.iter_mut().flat_map(|k| &mut k.layers).flat_map(|l| l.keys.values_mut())) {
                    for a in [&mut b.press, &mut b.double, &mut b.hold] {
                        if a.id == "macro" && a.arg == x.id {
                            a.arg = id.clone();
                        }
                    }
                }
                x.id = id;
                all.push(x);
            }
            m.set(all);
        }
        self.sh.change(|c| {
            if let Some(p) = p.filter(|_| c.gear.profiles.len() < gear::MOST_PROFILES) {
                c.gear.profiles.push(p);
                c.gear.tidy();
            }
            if let Some(k) = keys.filter(|_| c.keyboard.profiles.len() < remap::MOST_PROFILES) {
                c.keyboard.profiles.push(k);
                c.keyboard.tidy();
            }
        });
        self.push();
    }

    /// Something was clicked in the page.
    fn page(&mut self, s: &str) {
        let Ok(m) = serde_json::from_str::<Value>(s) else { return };
        let text = |k: &str| m[k].as_str().unwrap_or("").to_string();
        let list = |k: &str| m[k].as_array().map(|a| a.iter().filter_map(|x| x.as_str().map(String::from)).collect::<Vec<_>>()).unwrap_or_default();
        let sh = self.sh.clone();
        match m["cmd"].as_str().unwrap_or("") {
            "ready" => {
                self.ready = true;
                self.seen_nothing();
                self.push();
            }
            "mode" => {
                let id = text("id");
                if modes::def(&id).is_none() {
                    return;
                }
                // Picking the running mode again starts it over; that is how the timer is rewound.
                if sh.cfg.lock().unwrap().mode == id {
                    sh.again.store(true, Relaxed);
                }
                sh.change(|c| {
                    c.mode = id;
                    c.on = true;
                });
                self.strip.take_back();
                if let Some(p) = &self.power {
                    p.set_checked(true);
                }
            }
            "on" => {
                let v = m["v"].as_bool().unwrap_or(true);
                sh.change(|c| c.on = v);
                if let Some(p) = &self.power {
                    p.set_checked(v);
                }
            }
            "bright" => sh.change(|c| c.brightness = (m["v"].as_f64().unwrap_or(100.0) as f32).clamp(1.0, 100.0)),
            "val" => {
                if let Some(v) = m["v"].as_f64() {
                    sh.change(|c| {
                        c.modes.entry(text("id")).or_default().vals.insert(text("key"), v as f32);
                    });
                }
            }
            "colors" => sh.change(|c| c.modes.entry(text("id")).or_default().colors = list("list")),
            "reset" => sh.change(|c| {
                c.modes.remove(&text("id"));
            }),
            "favs" => {
                sh.change(|c| c.favs = list("list"));
                self.make_tray();
            }
            "paint" => sh.change(|c| {
                let n = c.lamps();
                c.paint.resize(n, "#000000".into());
                for p in m["list"].as_array().into_iter().flatten() {
                    if let (Some(i), Some(h)) = (p[0].as_u64(), p[1].as_str()) {
                        if (i as usize) < n {
                            c.paint[i as usize] = h.into();
                        }
                    }
                }
            }),
            "set" => {
                let v = &m["v"];
                sh.change(|c| {
                    let mut j = serde_json::to_value(&*c).unwrap();
                    let key = text("key");
                    if j.get(&key).is_some() {
                        j[&key] = v.clone();
                        if let Ok(n) = serde_json::from_value::<Config>(j) {
                            *c = n.tidy();
                        }
                    }
                });
                if text("key") == "hotkeys" {
                    sys::hotkeys(v.as_bool().unwrap_or(false));
                }
                if text("key") == "display" {
                    self.push();
                }
            }
            "side_key" => {
                // An empty one only pauses the old shortcut while a new one is being pressed.
                let v = text("v");
                if sys::parse_key(&v).is_some() {
                    sh.change(|c| c.side.key = v.clone());
                }
                sys::side_key(&v);
            }
            "glow" => {
                if let Ok(mut g) = serde_json::from_value::<glow::GlowCfg>(m["v"].clone()) {
                    sh.change(|c| {
                        // These two are the program's own notes, not the page's to change.
                        g.before = c.glow.before.take();
                        g.their_start = c.glow.their_start.take();
                        g.tidy();
                        c.glow = g;
                    });
                    if m["push"].as_bool() == Some(true) {
                        self.push();
                    }
                }
            }
            "mine_set" => {
                mine::edit(&sh, m["i"].as_u64().unwrap_or(u64::MAX) as usize, &text("key"), &m["value"]);
                self.level();
            }
            "preset_set" => {
                let more = presets::edit(&sh, &text("id"), &text("key"), m["value"].clone());
                self.level();
                // The page has to hear about what changed along with it.
                if more {
                    self.push();
                }
            }
            "preset" | "preset_off" | "preset_reset" => {
                // A preset takes over from the ambience shortcut, which first puts things back.
                if sh.cfg.lock().unwrap().glow.before.is_some() {
                    glow::toggle_ambience(&sh);
                }
                match m["cmd"].as_str() {
                    Some("preset") => {
                        presets::apply(&sh, &text("id"));
                        self.strip.take_back();
                    }
                    Some("preset_reset") => presets::reset(&sh, &text("id")),
                    _ => presets::stop(&sh),
                }
                self.level();
                self.make_tray();
                self.push();
            }
            "mine" => {
                let i = m["i"].as_u64().unwrap_or(u64::MAX) as usize;
                match m["do"].as_str().unwrap_or("") {
                    "load" => mine::load(&sh, i),
                    "next" => mine::next(&sh),
                    "save" => {
                        outfit::store(&sh, i);
                        mine::save(&sh, i);
                    }
                    "delete" => mine::delete(&sh, i),
                    "rename" => mine::rename(&sh, i, &text("name")),
                    "done" => {
                        outfit::done(&sh);
                        mine::done(&sh);
                    }
                    "back" => mine::back(&sh),
                    "level" => sh.change(|c| c.mine.level = m["v"].as_bool().unwrap_or(false)),
                    _ => return,
                }
                self.level();
                self.strip.take_back();
                self.make_tray();
                self.push();
            }
            "bar_key" => bar::change(|c| c.stay_key = text("v")),
            "glow_key" => {
                let v = text("v");
                if sys::parse_key(&v).is_some() {
                    sh.change(|c| c.glow.key = v.clone());
                }
                sys::glow_key(&v);
            }
            "glow_ambience" => {
                glow::toggle_ambience(&sh);
                self.level();
                self.strip.take_back();
                self.make_tray();
                self.push();
            }
            "halo" => {
                if let Ok(mut h) = serde_json::from_value::<halo::HaloCfg>(m["v"].clone()) {
                    let was = sh.cfg.lock().unwrap().halo.on;
                    let on = h.on;
                    sh.change(|c| {
                        // Which strip it is, is the program's own note.
                        (h.address, h.name) = (std::mem::take(&mut c.halo.address), std::mem::take(&mut c.halo.name));
                        h.tidy();
                        c.halo = h;
                    });
                    if m["again"].as_bool() == Some(true) {
                        sh.halo_again.store(true, Relaxed);
                    }
                    if was != on {
                        self.make_tray();
                    }
                }
            }
            // IVY AI: only where Claude's window is. What is in it stays between Claude and its user.
            "claude" => match text("do").as_str() {
                "slot" => {
                    let n: Vec<i32> = m["v"].as_array().map(|a| a.iter().filter_map(|x| x.as_i64().map(|x| x as i32)).collect()).unwrap_or_default();
                    claude::slot(self.win.as_ref().map_or(0, |w| w.hwnd() as isize), <[i32; 4]>::try_from(n).ok().filter(|s| s[2] > 40 && s[3] > 40), m["calm"].as_bool().unwrap_or(false));
                }
                "in" => {
                    self.claude_in(true);
                    claude::open();
                }
                "out" => self.claude_in(false),
                "open" => claude::open(),
                "start" => sh.aside(|c| c.ai.start = m["v"].as_bool().unwrap_or(true)),
                // Its colors and glass, for while it is in here.
                "look" => wear::look(&m["v"]),
                "dress" => {
                    let v = m["v"].as_bool().unwrap_or(false);
                    let done = wear::switch(v).is_ok();
                    sh.aside(|c| c.ai.dress = v && done);
                    self.js("claude", &self.claude_state());
                }
                "undress" => {
                    let _ = wear::remove();
                    sh.aside(|c| c.ai.dress = false);
                    self.js("claude", &self.claude_state());
                }
                "get" => {
                    let _ = std::process::Command::new("explorer.exe").arg("https://claude.com/download").spawn();
                }
                _ => {}
            },
            // IVY Touch. Nothing here is written into presets, and no light has to know.
            "touch" => match text("do").as_str() {
                "set" => {
                    if let Ok(mut t) = serde_json::from_value::<touch::TouchCfg>(m["v"].clone()) {
                        sh.aside(|c| {
                            // Where its window is, the page does not know.
                            (t.x, t.y, t.h, t.inside, t.side) = (c.touch.x, c.touch.y, c.touch.h, c.touch.inside, c.touch.side.clone());
                            // These have a button on the bar, too.
                            (t.top, t.front, t.dark, t.bright) = (c.touch.top, c.touch.front, c.touch.dark, c.touch.bright);
                            t.tidy();
                            c.touch = t;
                        });
                        self.touch.send(touch::Cmd::Changed);
                    }
                }
                "folder" => {
                    let f = touch::folder(if text("v") == "Videos" { "Videos" } else { "Pictures" });
                    let _ = std::fs::create_dir_all(&f);
                    let _ = std::process::Command::new("explorer.exe").arg(f).spawn();
                }
                "licence" => {
                    let _ = std::process::Command::new("explorer.exe").arg(std::path::Path::new(&adb::place()).join("LICENSE.txt")).spawn();
                }
                // The place for the phone in this window, in real pixels. Nothing while another page is open.
                "slot" => {
                    let numbers = |k: &str| m[k].as_array().map(|a| a.iter().filter_map(|x| x.as_i64().map(|x| x as i32)).collect::<Vec<_>>()).unwrap_or_default();
                    let n = numbers("v");
                    let home = self.win.as_ref().map_or(0, |w| w.hwnd() as isize);
                    let (slot, zones) = (<[i32; 4]>::try_from(n).ok().filter(|s| s[2] > 40 && s[3] > 40), <[i32; 2]>::try_from(numbers("zones")).unwrap_or_default());
                    dock::slot(home, slot, zones);
                    self.touch.send(touch::Cmd::Slot(home, slot, zones));
                }
                what => self.touch.page(what, &text("v"), &text("at")),
            },
            "touch_key" => {
                let v = text("v");
                if sys::parse_key(&v).is_some() {
                    sh.aside(|c| c.touch.key = v.clone());
                }
                sys::touch_key(&v);
            }
            "halo_key" => {
                let v = text("v");
                if sys::parse_key(&v).is_some() {
                    sh.change(|c| c.halo.key = v.clone());
                }
                sys::halo_key(&v);
            }
            "gear" => {
                if let Ok(mut g) = serde_json::from_value::<gear::GearCfg>(m["v"].clone()) {
                    g.tidy();
                    sh.change(|c| c.gear = g);
                    if m["push"].as_bool() == Some(true) {
                        self.push();
                    }
                }
            }
            // The user hands the mouse over to IVY Toolbox, with the original program's settings.
            "gear_start" => {
                let from = m["import"].as_bool().unwrap_or(false).then(gear::from_original).flatten();
                sh.change(|c| {
                    if let Some((list, at, light)) = from {
                        (c.gear.profiles, c.gear.profile, c.gear.mouse_light) = (list, at, light);
                    }
                    c.gear.mouse = true;
                    c.gear.tidy();
                });
                self.gear.again.store(true, Relaxed);
                self.push();
            }
            "gear_macros" => {
                if let Ok(l) = serde_json::from_value::<Vec<gear::MacroDef>>(m["v"].clone()) {
                    self.gear.macros.lock().unwrap().set(l);
                    // The mouse may keep some of them.
                    sh.rev.fetch_add(1, Relaxed);
                }
            }
            "keyboard" => {
                if let Ok(mut k) = serde_json::from_value::<keyboard::KeyboardCfg>(m["v"].clone()) {
                    k.tidy();
                    let other = sh.cfg.lock().unwrap().keyboard.active != k.active;
                    sh.board_out.store(false, Relaxed);
                    sh.change(|c| c.keyboard = k);
                    if other {
                        sh.board.wake();
                    }
                    if m["push"].as_bool() == Some(true) {
                        self.push();
                    }
                }
            }
            // The light goes on from here after somebody used the Fn keys.
            "board_again" => sh.board_again.store(true, Relaxed),
            // A key is chosen or recorded: in this window it counts by its place for that long.
            "capture" => remap::capture(m["v"].as_bool().unwrap_or(false)),
            "gear_again" => self.gear.again.store(true, Relaxed),
            "gear_look" => self.gear.look.store(true, Relaxed),
            "gear_stop" => self.gear.stop_macros(),
            "gear_reset" => {
                sh.change(|c| {
                    let i = c.gear.profile;
                    let p = &mut c.gear.profiles[i];
                    *p = gear::Profile { name: std::mem::take(&mut p.name), app: std::mem::take(&mut p.app), ..Default::default() };
                    c.gear.mouse_light = gear::Light::default();
                });
                self.gear.reset.store(true, Relaxed);
                self.push();
            }
            "gear_close_other" => {
                sys::end_processes("Inphic IN9 GM.exe");
            }
            "gear_pick" => {
                let (p, what) = (self.proxy.clone(), text("v"));
                std::thread::spawn(move || {
                    let f = if what == "app" { sys::pick_file("Choose the program", "Programs", &["exe"]) } else { sys::pick_file("Choose what to open", "All files", &["*"]) };
                    if let Some(f) = f {
                        let _ = p.send_event(Ev::Picked(what, f.display().to_string()));
                    }
                });
            }
            "gear_import" => {
                let p = self.proxy.clone();
                std::thread::spawn(move || {
                    if let Some(f) = sys::pick_file("Import a profile or macros", "Profiles and macros", &["json", "psf"]) {
                        let _ = p.send_event(Ev::GearFile(gear::read_file(&f)));
                    }
                });
            }
            "gear_export" => {
                let macros = self.gear.macros.lock().unwrap();
                let e = if text("what") == "keys" {
                    let c = sh.cfg.lock().unwrap();
                    gear::export_keys(&c.keyboard.profiles[c.keyboard.profile], &macros)
                } else if text("what") == "macros" {
                    let only = text("id");
                    gear::Export { kind: "IVY macros".into(), macros: macros.list().iter().filter(|x| only.is_empty() || x.id == only).cloned().collect(), ..Default::default() }
                } else {
                    let c = sh.cfg.lock().unwrap();
                    gear::export_profile(&c.gear.profiles[c.gear.profile], &macros)
                };
                let name = e.profile.as_ref().map(|p| p.name.clone()).or_else(|| e.keys.as_ref().map(|k| k.name.clone())).or_else(|| (e.macros.len() == 1).then(|| e.macros[0].name.clone())).unwrap_or("IVY macros".into());
                std::thread::spawn(move || {
                    if let Some(f) = sys::save_file("Export", &format!("{name}.json"), "json") {
                        gear::save_export(&f, &e);
                    }
                });
            }
            "halo_find" => self.halo.poke.store(true, Relaxed),
            // One of the test colors, for as long as it takes to look at the whole strip.
            "halo_test" => *sh.halo_test.lock().unwrap() = ivy::color::from_hex(&text("v")).map(|c| (c, Instant::now() + Duration::from_secs(120))),
            "glow_find" => *sh.find.lock().unwrap() = Some((text("id"), Instant::now() + Duration::from_secs(4))),
            "glow_defaults" => {
                sh.change(|c| c.glow.parts = glow::default_parts());
                self.push();
            }
            "ram" => {
                let what = if m["v"].as_bool().unwrap_or(false) { "install" } else { "remove" };
                std::thread::spawn(move || ram::ask(what));
            }
            "close_signalrgb" => {
                for n in ["SignalRgbLauncher.exe", "SignalRgb.exe"] {
                    sys::end_processes(n);
                }
                sh.signalrgb.store(false, Relaxed);
            }
            "rgb_start" => {
                if m["v"].as_bool().unwrap_or(false) {
                    if let Some(cmd) = sh.cfg.lock().unwrap().glow.their_start.clone() {
                        sys::set_run_entry(sys::SIGNALRGB, Some(&cmd));
                    }
                } else if let Some(cmd) = sys::run_entry(sys::SIGNALRGB) {
                    sh.change(|c| c.glow.their_start = Some(cmd));
                    sys::set_run_entry(sys::SIGNALRGB, None);
                }
                self.push();
            }
            "view" => {
                self.view = text("v");
                self.pc_said.clear();
                self.room_said = Value::Null;
                sh.glow_view.store(self.view == "glow" || self.view == "home", Relaxed);
                sh.halo_view.store(self.view == "halo", Relaxed);
                self.gear_said = Value::Null;
                sh.gear_view.store(self.view == "mouse", Relaxed);
                self.board_said = Value::Null;
                self.keys_said.clear();
                self.touch_said = Value::Null;
                self.touch.send(touch::Cmd::View(self.view == "touch"));
                claude::look(self.view == "ai", { let c = sh.cfg.lock().unwrap(); c.ai.inside && c.ai.start });
                remap::capture(false);
                sh.board_view.store({ let k = &sh.cfg.lock().unwrap().keyboard; k.active && (self.view == "keyboard" || self.view == "home" && k.on) }, Relaxed);
                if self.view != "halo" {
                    *sh.halo_test.lock().unwrap() = None;
                }
                sh.side_view.store(self.view == "side" || self.view == "home", Relaxed);
                sh.frost_view.store(self.view == "frost" || self.view == "home", Relaxed);
                self.seen_nothing();
            }
            // The look of the window. No light has to know.
            "ui" => {
                let v = &m["v"];
                sh.look(|u| u.take(v));
                let u = sh.cfg.lock().unwrap().ui.clone();
                if let Some(w) = &self.win {
                    w.set_theme(Some(if u.day { Theme::Light } else { Theme::Dark }));
                    sys::frame_color(w.hwnd() as isize, &u.bar, u.day);
                }
                self.touch.send(touch::Cmd::Changed);
            }
            "theme_pick" => self.theme_pic(text("id"), || sys::pick_file("Picture for this theme", "Pictures", media::PICTURES)),
            "theme_unpick" => {
                pictures::remove(&text("id"));
                self.js("pics", &json!([pictures::list(), text("id"), null]));
            }
            "zoom" => {
                let z = (m["v"].as_f64().unwrap_or(1.0) as f32).clamp(config::ZOOM.0, config::ZOOM.1);
                sh.look(|u| u.zoom = z);
                if let Some(v) = &self.page_view {
                    let _ = v.zoom(z as f64);
                }
            }
            "frost" => {
                if let Ok(mut f) = serde_json::from_value::<frost::FrostCfg>(m["v"].clone()) {
                    f.tidy();
                    let was = sh.cfg.lock().unwrap().frost.on;
                    let on = f.on;
                    sh.change(|c| c.frost = f);
                    if was != on {
                        self.make_tray();
                    }
                }
            }
            "frost_add" => {
                let p = self.proxy.clone();
                std::thread::spawn(move || {
                    let all: Vec<&str> = media::PICTURES.iter().chain(media::VIDEOS).copied().chain([media::TRCC]).collect();
                    let _ = p.send_event(Ev::Files(sys::pick_files("Add to IVY Frost", &all)));
                });
            }
            "frost_remove" => {
                let id = text("id");
                frost::remove(&id);
                sh.change(|c| {
                    c.frost.favs.retain(|f| *f != id);
                    c.frost.looks.remove(&id);
                    if c.frost.item == id {
                        c.frost.item = "ivy:ivy".into();
                    }
                    mine::forget_item(c, &id, "ivy:ivy");
                });
                self.push();
            }
            "frost_frame" => {
                // One of TRCC's frames: its picture and its own numbers.
                let id = text("id");
                if frost::frames().contains(&id) {
                    if let Some(items) = std::fs::read(frost::media_dir().join(format!("trcc/frames/{id}.json"))).ok().and_then(|b| serde_json::from_slice(&b).ok()) {
                        sh.change(|c| {
                            c.frost.overlay.frame = id;
                            c.frost.overlay.items = items;
                            c.frost.overlay.preset = String::new();
                            c.frost.overlay.on = true;
                            c.frost.overlay.font = "segoe".into();
                        });
                        self.push();
                    }
                }
            }
            "close_trcc" => {
                for n in ["TRCC.exe", "USBLCDNEW.exe", "USBLCD.exe"] {
                    sys::end_processes(n);
                }
            }
            // How bright the side monitors glow, whatever runs.
            "side_level" => {
                if let Some(v) = m["v"].as_f64() {
                    sh.change(|c| c.side.brightness = (v as f32).clamp(0.0, 100.0));
                }
            }
            // The switch on the page of a preset: for now, like the shortcut.
            "side_now" => presets::side(&sh, m["v"].as_bool().unwrap_or(false)),
            "side_when" => {
                let v = text("v");
                if ["off", "auto", "on"].contains(&v.as_str()) {
                    self.side_when(&v);
                }
            }
            "thumbs" => *sh.thumbs_want.lock().unwrap() = list("ids"),
            "heat" => {
                // Windows shows its question; waiting for the answer must not freeze the window.
                let what = if m["v"].as_bool().unwrap_or(false) { "install" } else { "remove" };
                std::thread::spawn(move || heat::ask(what));
            }
            "screen_level" => bright::set(m["v"].as_f64().unwrap_or(100.0).clamp(0.0, 100.0) as u32),
            // One monitor alone: kept as what it differs from all of them.
            "screen_one" => {
                let (id, v) = (text("id"), m["v"].as_f64().unwrap_or(100.0).clamp(0.0, 100.0) as i32);
                let more = v - bright::level() as i32;
                self.sh.change(|c| {
                    c.screen.own.retain(|k, _| *k != id);
                    if more != 0 && !id.is_empty() {
                        c.screen.own.insert(id.clone(), more);
                    }
                });
                bright::set_own(&self.sh.cfg.lock().unwrap().screen.own.clone());
            }
            "screen_same" => {
                self.sh.change(|c| c.screen.own.clear());
                bright::set_own(&Default::default());
            }
            "screen_off" => bright::turn_off(),
            "volume" => {
                if let Ok(v) = serde_json::from_value::<scroll::VolumeCfg>(m["v"].clone()) {
                    let was = sh.cfg.lock().unwrap().volume.on;
                    scroll::apply(&v);
                    let on = v.on;
                    sh.change(|c| c.volume = v);
                    if was != on {
                        self.make_tray();
                    }
                }
            }
            "taskbar" => {
                if let Ok(mut v) = serde_json::from_value::<taskbar::TaskbarCfg>(m["v"].clone()) {
                    v.tidy();
                    taskbar::apply(&v);
                    sh.change(|c| c.taskbar = v);
                }
            }
            "dress" => {
                let (id, v) = (text("id"), text("v"));
                match text("do").as_str() {
                    "off" => sh.change(|c| c.sync.own_look = m["v"].as_bool().unwrap_or(false)),
                    "choose" => outfit::choose(&sh, &id, &text("what"), &v),
                    "reset" => outfit::reset(&sh, &id),
                    // The page knows what it pulled; the rest follows by itself.
                    "tune" => return outfit::tune(&sh, &id, &text("at"), &m["v"]),
                    "keep" => outfit::keep(&sh, &v),
                    "theme" => {
                        if !outfit::try_theme(&sh, &v) {
                            sh.look(|u| u.theme = v.clone());
                        }
                    }
                    _ => return,
                }
                self.dressed();
            }
            "bar" => {
                let _ = bar::turn(m["v"].as_bool().unwrap_or(false));
                self.bar_at = Instant::now();
            }
            "bar_look" => outfit::by_hand(&sh, |c| {
                c.wear(&text("id"));
            }),
            "bar_set" => outfit::by_hand(&sh, |c| {
                c.set(&text("at"), &m["v"]);
            }),
            "taskbar_all" => taskbar::set_everywhere(m["v"].as_bool().unwrap_or(true)),
            // Which microphone, and how quiet a sound still counts. Whether it is listened to at
            // all is up to the preset.
            "mic" => {
                sh.change(|c| {
                    if let Some(d) = m["device"].as_str() {
                        c.sound.device = d.into();
                    }
                    if let Some(b) = m["boost"].as_f64() {
                        c.sound.boost = b as f32;
                    }
                    c.sound.tidy();
                });
                self.mic_said = Value::Null;
            }
            "mics" => self.js("mics", &json!(audio::microphones())),
            "again" => sh.again.store(true, Relaxed),
            "test" => *sh.test_until.lock().unwrap() = Some(Instant::now() + Duration::from_secs(6)),
            "take_back" => self.strip.take_back(),
            "close_other" => {
                sys::end_processes("SyncLight.exe");
                sh.other_app.store(false, Relaxed);
            }
            "auto" => {
                sys::set_run_entry(sys::MINE, m["v"].as_bool().unwrap_or(false).then_some(start_command().as_str()));
            }
            "theirs" => {
                if m["v"].as_bool().unwrap_or(false) {
                    let old = sh.cfg.lock().unwrap().old_start.clone();
                    let cmd = old.unwrap_or_else(|| r"C:\Program Files\SyncLight\SyncLight.exe --startup 1 --hidden".into());
                    sys::set_run_entry(sys::THEIRS, Some(&cmd));
                } else if let Some(cmd) = sys::run_entry(sys::THEIRS) {
                    // Remembered, so the switch can put it back exactly as it was.
                    sh.change(|c| c.old_start = Some(cmd));
                    sys::set_run_entry(sys::THEIRS, None);
                }
            }
            _ => {}
        }
    }
}
