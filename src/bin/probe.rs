//! Quick checks against the real PC. `probe info | screen | sound`
use ivy::*;
use std::sync::atomic::Ordering::Relaxed;
use std::time::{Duration, Instant};
fn main() {
    match std::env::args().nth(1).as_deref() {
        Some("screen") => {
            println!("{:?}", capture::displays());
            let c = capture::Capture::start();
            c.want.store(true, Relaxed);
            let (t, mut seen, mut n) = (Instant::now(), std::ptr::null(), 0);
            let mut l = sys::Load::default();
            l.read();
            while t.elapsed() < Duration::from_secs(4) {
                let s = c.latest.lock().unwrap().clone();
                if std::sync::Arc::as_ptr(&s) != seen {
                    seen = std::sync::Arc::as_ptr(&s);
                    n += 1;
                }
                std::thread::sleep(Duration::from_millis(3));
            }
            let s = c.latest.lock().unwrap().clone();
            println!("screen copy {}x{}, {} new pictures in 4 s, error {:?}", s.w, s.h, n, c.error.lock().unwrap());
            if s.ok() {
                for (n, y) in [("top", 2), ("middle", s.h / 2), ("bottom", s.h - 3)] {
                    println!("{n:>7}: {}", (0..8).map(|k| s.at(k * (s.w - 1) / 7, y).hex()).collect::<Vec<_>>().join(" "));
                }
            }
        }
        Some("sound") => {
            let l = audio::Listener::start();
            l.want.store(true, Relaxed);
            for _ in 0..8 {
                std::thread::sleep(Duration::from_millis(500));
                let a = l.latest.lock().unwrap().clone();
                println!("level {:.2} bass {:.2} beats {} bands {}", a.level, a.bass, a.beat_id, a.bands.iter().map(|b| char::from(b'0' + (b * 9.0) as u8)).collect::<String>());
            }
        }
        Some("cooler") => match cooler::Cooler::open() {
            Err(e) => println!("no answer: {e}  (found: {:?})", cooler::find()),
            Ok(c) => {
                println!("model {:?}, {} bytes", c.info.model, c.info.raw.len());
                for (i, l) in c.info.raw.chunks(16).enumerate().take(8) {
                    println!("{:3}: {}", i * 16, l.iter().map(|b| format!("{b:02x}")).collect::<Vec<_>>().join(" "));
                }
            }
        },
        Some("coolertest") => {
            // Colored corners, a white arrow pointing up, and how fast pictures go through.
            let c = cooler::Cooler::open().expect("cooler");
            let n = cooler::SIDE as i32;
            let mut rgb = vec![0u8; (n * n * 3) as usize];
            for y in 0..n {
                for x in 0..n {
                    let (u, v) = (x - n / 2, y - n / 2);
                    let mut p = [(x * 90 / n) as u8, 20, (y * 110 / n) as u8];
                    if x < 90 && y < 90 { p = [255, 0, 0] }
                    if x >= n - 90 && y < 90 { p = [0, 255, 0] }
                    if x < 90 && y >= n - 90 { p = [0, 0, 255] }
                    if x >= n - 90 && y >= n - 90 { p = [255, 255, 0] }
                    let arrow = (v > -90 && v < -20 && u.abs() < (v + 90)) || (v >= -20 && v < 80 && u.abs() < 22);
                    if arrow { p = [255, 255, 255] }
                    let i = ((y * n + x) * 3) as usize;
                    rgb[i..i + 3].copy_from_slice(&p);
                }
            }
            let mut o = vec![];
            cooler::pack(&rgb, &mut o);
            let (t, mut k) = (Instant::now(), 0);
            while t.elapsed() < Duration::from_secs(3) {
                c.show(&o).expect("picture");
                k += 1;
            }
            println!("{:.0} pictures per second", k as f32 / t.elapsed().as_secs_f32());
            // Keep it up for as long as asked, so there is time to look.
            let secs: u64 = std::env::args().nth(2).and_then(|s| s.parse().ok()).unwrap_or(0);
            let t = Instant::now();
            while t.elapsed() < Duration::from_secs(secs) {
                if c.show(&o).is_err() {
                    println!("stopped answering after {:?}", t.elapsed());
                    break;
                }
                std::thread::sleep(Duration::from_millis(25));
            }
        }
        Some("gpu") => match gpu::Gpu::open() {
            None => println!("no AMD graphics card found"),
            Some(g) => {
                for _ in 0..4 {
                    println!("{:?}", g.read());
                    std::thread::sleep(Duration::from_millis(600));
                }
            }
        },
        Some("headers") => match fusion::Fusion::open() {
            // Header 1 steady, header 2 blinking, both red. Mainboard lights blue.
            None => println!("no Gigabyte lighting controller found"),
            Some(f) => {
                println!("controller: {}", f.name);
                f.take_over().expect("take over");
                let red = [[0u8, 160, 0]; fusion::HEADER_LEDS]; // wire order G, R, B
                let dark = [[0u8; 3]; fusion::HEADER_LEDS];
                let fill = |h: usize, c: &[[u8; 3]]| {
                    for (k, part) in c.chunks(fusion::CHUNK).enumerate() {
                        f.header(h, k * fusion::CHUNK, part).expect("header");
                    }
                };
                for z in 0..fusion::ZONES {
                    // The 12 V headers (1 and 4) take R, G, B, the lights on the board B, G, R.
                    f.zone(z, if z == 1 || z == 4 { [0, 0, 160] } else { [160, 0, 0] }).expect("zone");
                }
                f.apply().expect("apply");
                let secs: u64 = std::env::args().nth(2).and_then(|s| s.parse().ok()).unwrap_or(10);
                let t = Instant::now();
                let mut n = 0u32;
                while t.elapsed() < Duration::from_secs(secs) {
                    fill(0, &red);
                    fill(1, if n % 2 == 0 { &red } else { &dark });
                    n += 1;
                    std::thread::sleep(Duration::from_millis(700));
                }
                fill(1, &red);
                let t = Instant::now();
                for _ in 0..100 {
                    fill(0, &red);
                }
                println!("one header takes {:.2} ms to fill", t.elapsed().as_secs_f32() * 10.0);
            }
        },
        Some("bands") => match fusion::Fusion::open() {
            // Eight LEDs of each color in turn, to count what hangs on the headers.
            None => println!("no Gigabyte lighting controller found"),
            Some(f) => {
                f.take_over().expect("take over");
                // red, green, blue, yellow, purple, turquoise, white; wire order G, R, B
                const BANDS: [[u8; 3]; 7] = [[0, 160, 0], [160, 0, 0], [0, 0, 160], [110, 160, 0], [0, 150, 150], [150, 0, 130], [110, 110, 110]];
                let leds: Vec<[u8; 3]> = (0..fusion::HEADER_LEDS).map(|i| BANDS.get(i / 8).copied().unwrap_or([0; 3])).collect();
                let secs: u64 = std::env::args().nth(2).and_then(|s| s.parse().ok()).unwrap_or(10);
                let t = Instant::now();
                while t.elapsed() < Duration::from_secs(secs) {
                    for h in 0..fusion::HEADERS {
                        for (k, part) in leds.chunks(fusion::CHUNK).enumerate() {
                            f.header(h, k * fusion::CHUNK, part).expect("header");
                        }
                    }
                    std::thread::sleep(Duration::from_millis(1000));
                }
            }
        },
        Some("chase") => match fusion::Fusion::open() {
            // Groups of red, green and blue that move on one LED at a time.
            None => println!("no Gigabyte lighting controller found"),
            Some(f) => {
                f.take_over().expect("take over");
                // wire order G, R, B
                const RGB: [[u8; 3]; 3] = [[0, 160, 0], [160, 0, 0], [0, 0, 160]];
                let secs: u64 = std::env::args().nth(2).and_then(|s| s.parse().ok()).unwrap_or(10);
                let t = Instant::now();
                while t.elapsed() < Duration::from_secs(secs) {
                    let step = (t.elapsed().as_secs_f32() * 3.0) as usize;
                    let leds: Vec<[u8; 3]> = (0..fusion::HEADER_LEDS).map(|i| RGB[(i + 3000 - step % 9) / 3 % 3]).collect();
                    for h in 0..fusion::HEADERS {
                        for (k, part) in leds.chunks(fusion::CHUNK).enumerate() {
                            f.header(h, k * fusion::CHUNK, part).expect("header");
                        }
                    }
                    std::thread::sleep(Duration::from_millis(100));
                }
            }
        },
        Some("heat") => {
            let mut c = heat::Client::default();
            println!("helper installed: {}", heat::installed());
            for _ in 0..7 {
                println!("processor: {:?} degrees", c.tend(true));
                std::thread::sleep(Duration::from_millis(1000));
            }
        }
        _ => println!("{:?}", hid::Device::connect().map(|d| d.info.clone())),
    }
}
