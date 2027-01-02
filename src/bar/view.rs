//! The window of a bar: at the very back the acrylic of Windows, then the glass (`glass.rs`), and
//! on top the page with the icons. All three hang on one hook (`root`), so they slide and fade as
//! one piece, moved by Windows itself and in step with the monitor.
//!
//! The page has no window of its own here. The mouse is handed on to it, and the keyboard never
//! goes to the bar: a click leaves the program one works with in front. Where there is no glass,
//! clicks go through to what is behind.
use super::glass::{Pane, Piece, MOST};
use super::BarCfg;
use serde_json::Value;
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::atomic::Ordering::Relaxed;
use std::sync::mpsc;
use webview2_com::Microsoft::Web::WebView2::Win32::*;
use webview2_com::*;
use windows::core::{w, Interface, Result, HSTRING, PCWSTR, PWSTR};
use windows::Foundation::TimeSpan;
use windows::System::DispatcherQueueController;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Dwm::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::WinRT::Composition::*;
use windows::Win32::System::WinRT::{CreateDispatcherQueueController, DispatcherQueueOptions, DQTAT_COM_NONE, DQTYPE_THREAD_CURRENT};
use windows::Win32::UI::Controls::WM_MOUSELEAVE;
use windows::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
use windows::Win32::UI::Input::KeyboardAndMouse::{ReleaseCapture, SetCapture, TrackMouseEvent, TME_LEAVE, TRACKMOUSEEVENT};
use windows::Win32::UI::Shell::SHCreateMemStream;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::UI::Composition::Desktop::DesktopWindowTarget;
use windows::UI::Composition::*;
use windows_numerics::Vector2;

const CLASS: PCWSTR = w!("IvyBar");
const HOME: &str = "https://ivy.bar/";
/// Room above the bar for menus and the gallery, before scaling
pub const ROOM: f32 = 780.0;

const FRAME: &str = include_str!("../../ui/bar/bar.html");
const STYLE: &str = concat!(include_str!("../../ui/bar/bar.css"), include_str!("../../ui/bar/start.css"), include_str!("../../ui/bar/panels.css"));
const SCRIPT: &str = concat!(include_str!("../../ui/bar/bar.js"), include_str!("../../ui/bar/start.js"), include_str!("../../ui/bar/panels.js"));
/// The pictures of the looks, shared with the page in IVY Toolbox
pub const LOOKS: &str = include_str!("../../ui/bar/looks.js");
pub const LOOKS_STYLE: &str = include_str!("../../ui/bar/looks.css");

/// The page in one piece. Development builds read it from the project, so a change shows at once.
pub fn html() -> String {
    #[cfg(debug_assertions)]
    {
        let read = |n: &str| std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/ui/bar/").to_string() + n);
        if let (Ok(f), Ok(s), Ok(j)) = (read("bar.html"), read("looks.css").and_then(|a| Ok(a + &read("bar.css")? + &read("start.css")? + &read("panels.css")?)), read("looks.js").and_then(|a| Ok(a + &read("bar.js")? + &read("start.js")? + &read("panels.js")?))) {
            return f.replacen("/*STYLE*/", &s, 1).replacen("/*SCRIPT*/", &format!("\"use strict\";\n{j}"), 1);
        }
    }
    FRAME.replacen("/*STYLE*/", &format!("{LOOKS_STYLE}{STYLE}"), 1).replacen("/*SCRIPT*/", &format!("\"use strict\";\n{LOOKS}{SCRIPT}"), 1)
}

thread_local! {
    static VIEWS: RefCell<Vec<Rc<View>>> = const { RefCell::new(vec![]) };
    /// what the pages said, with the window they belong to
    static SAID: RefCell<Vec<(isize, Value)>> = const { RefCell::new(vec![]) };
}

/// What came in since the last time.
pub fn said() -> Vec<(isize, Value)> {
    SAID.take()
}
pub fn say(from: isize, v: Value) {
    SAID.with_borrow_mut(|s| s.push((from, v)));
}

/// What all bars share.
pub struct Stage {
    _queue: DispatcherQueueController,
    compositor: Compositor,
    env: ICoreWebView2Environment,
}

impl Stage {
    /// The browser part ended, or was just ending when the bar started: a new one.
    pub fn renew(&mut self) -> Result<()> {
        self.env = Stage::browser()?;
        Ok(())
    }

    fn browser() -> Result<ICoreWebView2Environment> {
        unsafe {
            let o = CoreWebView2EnvironmentOptions::default();
            // All bars share one page process: measured with eight windows, 120 MB instead of 180.
            o.set_additional_browser_arguments("--process-per-site --disable-features=msWebOOUI,msPdfOOUI,msSmartScreenProtection".into());
            let dir = HSTRING::from(super::dir().join("web").as_os_str());
            let (tx, rx) = mpsc::channel();
            CreateCoreWebView2EnvironmentWithOptions(PCWSTR::null(), &dir, &ICoreWebView2EnvironmentOptions::from(o), &CreateCoreWebView2EnvironmentCompletedHandler::create(Box::new(move |e, env| {
                let _ = tx.send(e.and_then(|_| env.ok_or_else(|| E_POINTER.into())));
                Ok(())
            })))?;
            wait_with_pump(rx).map_err(|_| windows::core::Error::from(E_FAIL))?
        }
    }

    pub fn new() -> Result<Stage> {
        unsafe {
            let _queue = CreateDispatcherQueueController(DispatcherQueueOptions { dwSize: std::mem::size_of::<DispatcherQueueOptions>() as u32, threadType: DQTYPE_THREAD_CURRENT, apartmentType: DQTAT_COM_NONE })?;
            let compositor = Compositor::new()?;
            let env = Stage::browser()?;
            let wc = WNDCLASSW { lpfnWndProc: Some(proc), hInstance: GetModuleHandleW(None)?.into(), lpszClassName: CLASS, hCursor: LoadCursorW(None, IDC_ARROW)?, ..Default::default() };
            RegisterClassW(&wc);
            Ok(Stage { _queue, compositor, env })
        }
    }
}

/// A monitor.
#[derive(Clone, Debug, PartialEq)]
pub struct Place {
    pub name: String,
    pub rect: RECT,
    pub scale: f32,
    pub main: bool,
}

unsafe extern "system" fn collect(m: HMONITOR, _: HDC, _: *mut RECT, to: LPARAM) -> windows::core::BOOL {
    let mut i = MONITORINFOEXW { monitorInfo: MONITORINFO { cbSize: std::mem::size_of::<MONITORINFOEXW>() as u32, ..Default::default() }, ..Default::default() };
    if GetMonitorInfoW(m, &mut i as *mut _ as *mut MONITORINFO).as_bool() {
        let (mut x, mut y) = (96, 96);
        let _ = GetDpiForMonitor(m, MDT_EFFECTIVE_DPI, &mut x, &mut y);
        let n = &i.szDevice;
        (*(to.0 as *mut Vec<Place>)).push(Place { name: String::from_utf16_lossy(&n[..n.iter().position(|c| *c == 0).unwrap_or(n.len())]), rect: i.monitorInfo.rcMonitor, scale: x as f32 / 96.0, main: i.monitorInfo.dwFlags & 1 != 0 });
    }
    true.into()
}

pub fn places() -> Vec<Place> {
    let mut all: Vec<Place> = vec![];
    unsafe {
        let _ = EnumDisplayMonitors(None, None, Some(collect), LPARAM(&mut all as *mut _ as isize));
    }
    all
}

pub struct View {
    pub win: HWND,
    pub place: Place,
    pub area: RECT,
    compositor: Compositor,
    _target: DesktopWindowTarget,
    root: ContainerVisual,
    /// Windows' acrylic, cut out for each piece of glass
    backs: Vec<(SpriteVisual, CompositionRoundedRectangleGeometry)>,
    control: ICoreWebView2Controller,
    hand: ICoreWebView2CompositionController,
    web: ICoreWebView2,
    pane: Pane,
    /// where the mouse is caught
    solid: RefCell<Vec<Piece>>,
    thumbs: RefCell<Vec<(isize, isize)>>,
    through: Cell<bool>,
    inside: Cell<bool>,
    held: Cell<bool>,
    up: Cell<bool>,
}

fn time(ms: i64) -> TimeSpan {
    TimeSpan { Duration: ms * 10_000 }
}

impl View {
    /// `seen`: for tests, the bar can be photographed and the glass looks behind itself only once.
    pub fn open(stage: &Stage, place: &Place, cfg: &BarCfg, seen: bool) -> Result<Rc<View>> {
        unsafe {
            let r = place.rect;
            let tall = ((ROOM * place.scale) as i32).min(r.bottom - r.top);
            let area = RECT { top: r.bottom - tall, ..r };
            let (ww, wh) = (area.right - area.left, area.bottom - area.top);
            let win = CreateWindowExW(WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_NOREDIRECTIONBITMAP | WS_EX_LAYERED | WS_EX_TRANSPARENT, CLASS, w!("IVY Bar"), WS_POPUP, area.left, area.top, ww, wh, None, None, Some(GetModuleHandleW(None)?.into()), None)?;
            let _ = SetLayeredWindowAttributes(win, COLORREF(0), 255, LWA_ALPHA);
            let on = windows::core::BOOL(1);
            let _ = DwmSetWindowAttribute(win, DWMWA_USE_HOSTBACKDROPBRUSH, &on as *const _ as *const _, 4);
            let _ = DwmSetWindowAttribute(win, DWMWA_EXCLUDED_FROM_PEEK, &on as *const _ as *const _, 4);

            let c = stage.compositor.clone();
            let target = c.cast::<ICompositorDesktopInterop>()?.CreateDesktopWindowTarget(win, false)?;
            let root = c.CreateContainerVisual()?;
            let size = Vector2 { X: ww as f32, Y: wh as f32 };
            root.SetSize(size)?;
            root.SetOpacity(0.0)?;
            target.SetRoot(&root)?;
            let mut backs = vec![];
            for _ in 0..MOST {
                let v = c.CreateSpriteVisual()?;
                v.SetBrush(&c.CreateHostBackdropBrush()?)?;
                v.SetSize(size)?;
                let g = c.CreateRoundedRectangleGeometry()?;
                v.SetClip(&c.CreateGeometricClipWithGeometry(&g)?)?;
                v.SetIsVisible(false)?;
                root.Children()?.InsertAtTop(&v)?;
                backs.push((v, g));
            }
            let pane = Pane::new(&place.name, area, r, seen)?;
            let glass = c.CreateSpriteVisual()?;
            glass.SetSize(size)?;
            let surface = c.cast::<ICompositorInterop>()?.CreateCompositionSurfaceForSwapChain(&pane.chain)?;
            glass.SetBrush(&c.CreateSurfaceBrushWithSurface(&surface)?)?;
            root.Children()?.InsertAtTop(&glass)?;
            let page = c.CreateContainerVisual()?;
            page.SetSize(size)?;
            root.Children()?.InsertAtTop(&page)?;

            let (tx, rx) = mpsc::channel();
            stage.env.cast::<ICoreWebView2Environment3>()?.CreateCoreWebView2CompositionController(win, &CreateCoreWebView2CompositionControllerCompletedHandler::create(Box::new(move |e, c| {
                let _ = tx.send(e.and_then(|_| c.ok_or_else(|| E_POINTER.into())));
                Ok(())
            })))?;
            let hand = wait_with_pump(rx).map_err(|_| windows::core::Error::from(E_FAIL))??;
            let control: ICoreWebView2Controller = hand.cast()?;
            hand.SetRootVisualTarget(&page)?;
            control.cast::<ICoreWebView2Controller2>()?.SetDefaultBackgroundColor(COREWEBVIEW2_COLOR { A: 0, R: 0, G: 0, B: 0 })?;
            let c3: ICoreWebView2Controller3 = control.cast()?;
            c3.SetBoundsMode(COREWEBVIEW2_BOUNDS_MODE_USE_RAW_PIXELS)?;
            c3.SetShouldDetectMonitorScaleChanges(false)?;
            c3.SetRasterizationScale(place.scale as f64)?;
            control.SetBounds(RECT { left: 0, top: 0, right: ww, bottom: wh })?;
            control.SetIsVisible(true)?;
            let web = control.CoreWebView2()?;
            let s = web.Settings()?;
            s.SetAreDefaultContextMenusEnabled(false)?;
            s.SetAreDevToolsEnabled(false)?;
            s.SetIsZoomControlEnabled(false)?;
            s.SetIsStatusBarEnabled(false)?;
            s.SetAreHostObjectsAllowed(false)?;
            if let Ok(s) = s.cast::<ICoreWebView2Settings3>() {
                s.SetAreBrowserAcceleratorKeysEnabled(false)?;
            }
            let id = win.0 as isize;
            let mut token = 0i64;
            // The page comes out of the program; nothing is fetched from anywhere.
            web.AddWebResourceRequestedFilter(&HSTRING::from(format!("{HOME}*")), COREWEBVIEW2_WEB_RESOURCE_CONTEXT_ALL)?;
            let env = stage.env.clone();
            web.add_WebResourceRequested(&WebResourceRequestedEventHandler::create(Box::new(move |_, a| {
                if let Some(a) = a {
                    let body = SHCreateMemStream(Some(html().as_bytes()));
                    a.SetResponse(&env.CreateWebResourceResponse(body.as_ref(), 200, w!("OK"), w!("Content-Type: text/html; charset=utf-8"))?)?;
                }
                Ok(())
            })), &mut token)?;
            web.add_WebMessageReceived(&WebMessageReceivedEventHandler::create(Box::new(move |_, a| {
                if let Some(a) = a {
                    let mut p = PWSTR::null();
                    a.TryGetWebMessageAsString(&mut p)?;
                    if let Ok(v) = serde_json::from_str(&take_pwstr(p)) {
                        say(id, v);
                    }
                }
                Ok(())
            })), &mut token)?;
            web.add_ProcessFailed(&ProcessFailedEventHandler::create(Box::new(move |_, _| {
                say(id, serde_json::json!({ "cmd": "broken" }));
                Ok(())
            })), &mut token)?;
            #[cfg(debug_assertions)]
            web.add_NavigationCompleted(&NavigationCompletedEventHandler::create(Box::new(move |_, a| {
                if let Some(a) = a {
                    let (mut ok, mut why) = (windows::core::BOOL(0), COREWEBVIEW2_WEB_ERROR_STATUS(0));
                    let _ = (a.IsSuccess(&mut ok), a.WebErrorStatus(&mut why));
                    eprintln!("page loaded: {} {}", ok.as_bool(), why.0);
                }
                Ok(())
            })), &mut token)?;
            web.Navigate(&HSTRING::from(HOME))?;

            let v = Rc::new(View { win, place: place.clone(), area, compositor: c, _target: target, root, backs, control, hand, web, pane, solid: Default::default(), thumbs: Default::default(), through: Cell::new(true), inside: Cell::new(false), held: Cell::new(false), up: Cell::new(false) });
            VIEWS.with_borrow_mut(|a| a.push(v.clone()));
            v.wear(cfg, seen);
            Ok(v)
        }
    }

    /// Ends it. Afterwards nothing of it is left on the monitor.
    pub fn close(&self) {
        self.thumbs(&[]);
        VIEWS.with_borrow_mut(|a| a.retain(|v| v.win != self.win));
        unsafe {
            let _ = self.control.Close();
            let _ = DestroyWindow(self.win);
        }
    }

    pub fn broken(&self) -> bool {
        self.pane.broken()
    }

    /// The glass as it is in the settings.
    pub fn wear(&self, cfg: &BarCfg, seen: bool) {
        let mut g = cfg.glass.clone();
        g.live &= !cfg.shots;
        // Real glass leaves itself out of its picture of the monitor, and so out of every screenshot.
        let _ = unsafe { SetWindowDisplayAffinity(self.win, if g.live && !seen { WDA_EXCLUDEFROMCAPTURE } else { WDA_NONE }) };
        self.pane.change(|w| {
            w.glass = g;
            w.scale = self.place.scale;
        });
        self.backs_follow();
    }

    /// The page moved its pieces of glass. `solid`: where else the mouse is caught.
    pub fn pieces(&self, pieces: Vec<Piece>, more: Vec<Piece>) {
        let s = self.place.scale;
        let real = |p: Piece| Piece { x: p.x * s, y: p.y * s, w: p.w * s, h: p.h * s, r: p.r * s, ..p };
        let pieces: Vec<Piece> = pieces.into_iter().take(MOST).map(real).filter(|p| p.w > 0.0 && p.h > 0.0 && p.a > 0.0).collect();
        *self.solid.borrow_mut() = pieces.iter().copied().filter(|p| p.a > 0.3).chain(more.into_iter().map(real)).collect();
        self.pane.change(|w| w.pieces = pieces);
        self.backs_follow();
    }

    /// Windows' acrylic stands in where the real glass cannot look at the monitor.
    pub fn backs_follow(&self) {
        let (mut pieces, mut live) = (vec![], false);
        self.pane.change(|w| (pieces, live) = (w.pieces.clone(), w.glass.live));
        let want = !live || self.pane.told.blind.load(Relaxed);
        for (k, (v, g)) in self.backs.iter().enumerate() {
            let p = pieces.get(k).copied().unwrap_or_default();
            let _ = v.SetIsVisible(want && p.a > 0.5);
            if want {
                let _ = g.SetOffset(Vector2 { X: p.x, Y: p.y });
                let _ = g.SetSize(Vector2 { X: p.w, Y: p.h });
                let r = p.r.min(p.w / 2.0).min(p.h / 2.0);
                let _ = g.SetCornerRadius(Vector2 { X: r, Y: r });
            }
        }
    }

    /// Dark writing stands on it now.
    pub fn day(&self, on: bool) {
        self.pane.change(|w| w.day = on);
    }

    /// 0 dark to 1 bright, where the writing stands: left, middle, right.
    pub fn bright(&self) -> [f32; 3] {
        std::array::from_fn(|i| self.pane.told.bright[i].load(Relaxed) as f32 / 1000.0)
    }
    /// How often the glass was drawn, and how often because of what is behind it.
    pub fn drawn(&self) -> (u32, u32) {
        (self.pane.told.drawn.load(Relaxed), self.pane.told.fresh.load(Relaxed))
    }
    pub fn is_up(&self) -> bool {
        self.up.get()
    }

    /// Up it comes with a small bounce, down it goes softly. Turning round on the way is fine.
    /// `slow` is 1 for the usual speed, 2 takes twice as long.
    pub fn rise(&self, up: bool, slow: f32) {
        if self.up.replace(up) == up {
            return;
        }
        let _ = (|| -> Result<()> {
            if up {
                let _ = unsafe { ShowWindow(self.win, SW_SHOWNOACTIVATE) };
                let _ = unsafe { SetWindowPos(self.win, Some(HWND_TOPMOST), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE) };
                unsafe { self.control.SetIsVisible(true)? };
                self.pane.change(|w| w.shown = true);
            }
            let move_ = self.compositor.CreateSpringScalarAnimation()?;
            move_.SetDampingRatio(if up { 0.68 } else { 1.0 })?;
            move_.SetPeriod(time(((if up { 62.0 } else { 48.0 }) * slow) as i64))?;
            move_.SetFinalValue(&number(if up { 0.0 } else { 46.0 * self.place.scale })?)?;
            self.root.StartAnimation(&HSTRING::from("Offset.Y"), &move_)?;
            let fade = self.compositor.CreateScalarKeyFrameAnimation()?;
            fade.InsertKeyFrame(1.0, if up { 1.0 } else { 0.0 })?;
            fade.SetDuration(time(((if up { 130.0 } else { 190.0 }) * slow) as i64))?;
            self.root.StartAnimation(&HSTRING::from("Opacity"), &fade)
        })();
    }

    /// It has faded: away with it, and the monitor is no longer looked at.
    pub fn sunk(&self) {
        if !self.up.get() {
            self.pane.change(|w| w.shown = false);
            self.thumbs(&[]);
            unsafe {
                let _ = self.control.SetIsVisible(false);
                let _ = ShowWindow(self.win, SW_HIDE);
            }
        }
    }

    /// The keyboard goes to the page, for typing into the Start menu. Only when it was opened by hand.
    pub fn take_keys(&self) {
        unsafe {
            let _ = SetForegroundWindow(self.win);
            let _ = self.control.MoveFocus(COREWEBVIEW2_MOVE_FOCUS_REASON_PROGRAMMATIC);
        }
    }

    pub fn tell(&self, v: &Value) {
        let _ = unsafe { self.web.PostWebMessageAsJson(&HSTRING::from(v.to_string())) };
    }

    /// Lets clicks through where there is nothing of the bar. True while the pointer is on it.
    pub fn look(&self, x: i32, y: i32) -> bool {
        let (px, py) = ((x - self.area.left) as f32, (y - self.area.top) as f32);
        let on = self.up.get() && self.solid.borrow().iter().any(|p| px >= p.x && px < p.x + p.w && py >= p.y && py < p.y + p.h);
        let on = on || self.held.get();
        if on == self.through.get() {
            self.through.set(!on);
            unsafe {
                let s = GetWindowLongPtrW(self.win, GWL_EXSTYLE);
                let t = WS_EX_TRANSPARENT.0 as isize;
                SetWindowLongPtrW(self.win, GWL_EXSTYLE, if on { s & !t } else { s | t });
            }
            if !on {
                self.leave();
            }
        }
        on
    }

    fn leave(&self) {
        if self.inside.replace(false) {
            let _ = unsafe { self.hand.SendMouseInput(COREWEBVIEW2_MOUSE_EVENT_KIND_LEAVE, COREWEBVIEW2_MOUSE_EVENT_VIRTUAL_KEYS(0), 0, POINT::default()) };
        }
    }

    /// Live pictures of windows, painted by Windows itself. Places in pixels of the page.
    pub fn thumbs(&self, want: &[(isize, Piece)]) {
        let mut have = self.thumbs.borrow_mut();
        have.retain(|(h, t)| {
            let stay = want.iter().any(|w| w.0 == *h);
            if !stay {
                let _ = unsafe { DwmUnregisterThumbnail(*t) };
            }
            stay
        });
        let s = self.place.scale;
        for (h, p) in want {
            let t = match have.iter().find(|x| x.0 == *h) {
                Some(x) => x.1,
                None => match unsafe { DwmRegisterThumbnail(self.win, HWND(*h as *mut _)) } {
                    Ok(t) => {
                        have.push((*h, t));
                        t
                    }
                    Err(_) => continue,
                },
            };
            unsafe {
                // As big as it fits, in the middle.
                let n = DwmQueryThumbnailSourceSize(t).unwrap_or_default();
                let (bw, bh) = (p.w * s, p.h * s);
                let k = (bw / n.cx.max(1) as f32).min(bh / n.cy.max(1) as f32);
                let (tw, th) = (n.cx as f32 * k, n.cy as f32 * k);
                let (x, y) = (p.x * s + (bw - tw) / 2.0, p.y * s + (bh - th) / 2.0);
                let to = DWM_THUMBNAIL_PROPERTIES { dwFlags: DWM_TNP_RECTDESTINATION | DWM_TNP_VISIBLE | DWM_TNP_OPACITY, rcDestination: RECT { left: x as i32, top: y as i32, right: (x + tw) as i32, bottom: (y + th) as i32 }, opacity: (p.a * 255.0) as u8, fVisible: true.into(), ..Default::default() };
                let _ = DwmUpdateThumbnailProperties(t, &to);
            }
        }
    }
}

/// A number the way animations want it.
fn number(v: f32) -> Result<windows::Foundation::IReference<f32>> {
    windows::Foundation::PropertyValue::CreateSingle(v)?.cast()
}

unsafe extern "system" fn proc(h: HWND, m: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    // Not borrowed while the page works: it may come back here.
    let view = VIEWS.with_borrow(|a| a.iter().find(|v| v.win == h).cloned());
    let Some(v) = view else { return DefWindowProcW(h, m, wp, lp) };
    let kind = match m {
        WM_MOUSEACTIVATE => return LRESULT(MA_NOACTIVATE as isize),
        // Another window is used now: the Start menu closes.
        WM_ACTIVATE => {
            if wp.0 & 0xFFFF == 0 {
                say(h.0 as isize, serde_json::json!({ "cmd": "away" }));
            }
            return DefWindowProcW(h, m, wp, lp);
        }
        WM_MOUSEMOVE => COREWEBVIEW2_MOUSE_EVENT_KIND_MOVE,
        WM_LBUTTONDOWN => COREWEBVIEW2_MOUSE_EVENT_KIND_LEFT_BUTTON_DOWN,
        WM_LBUTTONUP => COREWEBVIEW2_MOUSE_EVENT_KIND_LEFT_BUTTON_UP,
        WM_RBUTTONDOWN => COREWEBVIEW2_MOUSE_EVENT_KIND_RIGHT_BUTTON_DOWN,
        WM_RBUTTONUP => COREWEBVIEW2_MOUSE_EVENT_KIND_RIGHT_BUTTON_UP,
        WM_MBUTTONDOWN => COREWEBVIEW2_MOUSE_EVENT_KIND_MIDDLE_BUTTON_DOWN,
        WM_MBUTTONUP => COREWEBVIEW2_MOUSE_EVENT_KIND_MIDDLE_BUTTON_UP,
        WM_MOUSEWHEEL => COREWEBVIEW2_MOUSE_EVENT_KIND_WHEEL,
        WM_MOUSELEAVE => {
            v.leave();
            return LRESULT(0);
        }
        WM_SETCURSOR => {
            let mut c = HCURSOR::default();
            if v.hand.Cursor(&mut c).is_ok() && !c.is_invalid() {
                SetCursor(Some(c));
                return LRESULT(1);
            }
            return DefWindowProcW(h, m, wp, lp);
        }
        // Only the program itself ends it.
        WM_CLOSE => return LRESULT(0),
        _ => return DefWindowProcW(h, m, wp, lp),
    };
    let mut at = POINT { x: (lp.0 & 0xFFFF) as i16 as i32, y: (lp.0 >> 16 & 0xFFFF) as i16 as i32 };
    let mut data = 0;
    if m == WM_MOUSEWHEEL {
        let _ = ScreenToClient(h, &mut at);
        data = (wp.0 >> 16 & 0xFFFF) as i16 as i32 as u32;
    }
    if !v.inside.replace(true) {
        let _ = TrackMouseEvent(&mut TRACKMOUSEEVENT { cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: h, dwHoverTime: 0 });
    }
    // While a button is down the mouse stays with the bar, so an icon can be dragged.
    if m == WM_LBUTTONDOWN {
        v.held.set(true);
        SetCapture(h);
    }
    if m == WM_LBUTTONUP {
        v.held.set(false);
        let _ = ReleaseCapture();
    }
    let _ = v.hand.SendMouseInput(kind, COREWEBVIEW2_MOUSE_EVENT_VIRTUAL_KEYS((wp.0 & 0xFFFF) as i32), data, at);
    LRESULT(0)
}
