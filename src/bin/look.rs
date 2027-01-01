//! Opens the page of the window on its own, in the same browser part as the program, to look at it and to measure it.
//! `cargo run --release --bin look -- page.html [seconds] [script.js]`. What the script posts is printed.
use tao::dpi::LogicalSize;
use tao::event::{Event, WindowEvent};
use tao::event_loop::{ControlFlow, EventLoopBuilder};
use tao::platform::windows::WindowExtWindows;
use tao::window::WindowBuilder;
use wry::WebViewBuilder;

fn main() {
    let arg = |n: usize| std::env::args().nth(n);
    let page = std::fs::read_to_string(arg(1).expect("a page")).unwrap();
    let secs: f32 = arg(2).and_then(|s| s.parse().ok()).unwrap_or(0.0);
    let script = arg(3).and_then(|f| std::fs::read_to_string(f).ok()).unwrap_or_default();
    let events = EventLoopBuilder::<String>::with_user_event().build();
    let say = events.create_proxy();
    let win = WindowBuilder::new().with_title("IVY Toolbox, a look").with_inner_size(LogicalSize::new(1500.0, 975.0)).with_always_on_top(secs > 0.0).with_focused(false).build(&events).unwrap();
    ivy::sys::frame_color(win.hwnd() as isize, "#2b2450", false);
    let view = WebViewBuilder::new().with_background_color((25, 18, 55, 255)).with_html(page).with_ipc_handler(move |r| drop(say.send_event(r.into_body()))).build(&win).unwrap();
    let start = std::time::Instant::now();
    let mut told = false;
    events.run(move |e, _, flow| {
        *flow = ControlFlow::WaitUntil(std::time::Instant::now() + std::time::Duration::from_millis(50));
        if !told && !script.is_empty() && start.elapsed().as_secs_f32() > 1.5 {
            told = true;
            let _ = view.evaluate_script(&script);
        }
        match e {
            Event::UserEvent(s) if !s.starts_with("{\"cmd\"") => println!("{s}"),
            Event::WindowEvent { event: WindowEvent::CloseRequested, .. } => *flow = ControlFlow::Exit,
            _ if secs > 0.0 && start.elapsed().as_secs_f32() > secs => *flow = ControlFlow::Exit,
            _ => {}
        }
    });
}
