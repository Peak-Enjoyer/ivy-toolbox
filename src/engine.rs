//! Sixty times a second: ask the current mode for colours and hand them to the strip.
use crate::audio::Listener;
use crate::capture::{self, Capture};
use crate::color::*;
use crate::config::Config;
use crate::layout::Layout;
use crate::{frost, glow, halo, presets, ram, side};
use crate::modes::*;
use crate::output::{self, Look};
use crate::player::*;
use crate::strip::{Job, Strip};
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, AtomicU8, Ordering::Relaxed};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

#[derive(Default)]
pub struct Shared {
    pub cfg: Mutex<Config>,
    /// goes up with every change to `cfg`
    pub rev: AtomicU64,
    /// how loud the microphone is to the lights, in thousandths
    pub mic_level: AtomicU32,
    /// goes up when only the look of the window changed
    pub look_rev: AtomicU64,
    /// locked, asleep: lights out until it is over
    pub away: AtomicBool,
    /// SyncLight is running and would fight over the strip
    pub other_app: AtomicBool,
    pub window_open: AtomicBool,
    /// what the strip shows, path order, as it looks (not as it is sent)
    pub preview: Mutex<Vec<u8>>,
    pub thumbs_want: Mutex<Vec<String>>,
    pub thumbs: Mutex<HashMap<String, Vec<u8>>>,
    /// start the current mode from the beginning (the timer)
    pub again: AtomicBool,
    /// show red left, green top, blue right for a few seconds
    pub test_until: Mutex<Option<Instant>>,
    pub cpu_mem: Mutex<(f32, f32)>,
    pub heat_want: AtomicBool,
    /// IVY Frost: needs of its overlay, state and preview
    pub stats: Mutex<crate::overlay::Stats>,
    pub frost_heat: AtomicBool,
    pub frost_gpu: AtomicBool,
    pub frost_on: AtomicBool,
    pub frost_view: AtomicBool,
    pub frost_changed: AtomicBool,
    pub frost_fps: AtomicU64,
    pub frost_preview: Mutex<Vec<u8>>,
    pub frost_error: Mutex<Option<String>>,
    pub frost_note: Mutex<Option<String>>,
    /// TRCC is running and holds the cooler
    pub trcc: AtomicBool,
    pub gpu_want: AtomicBool,
    pub gpu: Mutex<Option<Card>>,
    pub temp: Mutex<Option<f32>>,
    pub quit: AtomicBool,
    /// who changes the looks along with the presets, to be woken by every change
    pub dresser: std::sync::OnceLock<std::thread::Thread>,
    /// goes up when a monitor is plugged in, turned or resized
    pub screens: AtomicU64,
    /// the side monitors need the picture of the main one
    pub side_want: AtomicBool,
    /// what each lamp shows right now, for monitors that follow the strip
    pub lamps: Mutex<Vec<C>>,
    /// while music plays in the colors of the screen: the light it gives each lamp, and the
    /// main color of the screen
    pub beat: Mutex<(Vec<f32>, C)>,
    pub side_showing: AtomicBool,
    /// cleared by a double-click or the shortcut, until the game ends or the setting changes
    pub side_dismissed: AtomicBool,
    /// called up by the shortcut, until it is pressed again or the setting changes
    pub side_called: AtomicBool,
    /// the page about the side monitors is open
    pub side_view: AtomicBool,
    /// the glow lies over the main monitor too
    pub main_glow: AtomicBool,
    /// SignalRGB is running and would fight over the PC's lights
    pub signalrgb: AtomicBool,
    /// the page of IVY Glow is open
    pub glow_view: AtomicBool,
    /// what every part of the PC shows: three bytes per LED, parts in the order of the settings
    pub glow_preview: Mutex<Vec<u8>>,
    /// blink this part so it can be told apart, until then
    pub find: Mutex<Option<(String, Instant)>>,
    /// the RAM lights are on, so their helper should run
    pub ram_want: AtomicBool,
    pub ram: Mutex<Option<crate::ram::Report>>,
    /// looked up once a second: the RAM helper is set up, and its driver is there
    /// the cooler screen is showing the main monitor or the load gauges, and these are
    /// their colors
    pub frost_live: AtomicBool,
    pub frost_gauges: AtomicBool,
    /// the cooler shows the color of the reading its own lights show
    pub frost_level: AtomicBool,
    /// the cooler shows the turning light of "Spin"
    pub frost_spin: AtomicBool,
    /// the cooler shows what the lights in the PC show
    pub frost_glow: AtomicBool,
    /// as fog with laser beams: then `frost_screen` holds only the colors, and this the music
    pub frost_disco: AtomicBool,
    pub frost_music: Mutex<crate::disco::Levels>,
    pub frost_screen: Mutex<Vec<C>>,
    /// light a sync preset throws on the cooler screen, 0xRRGGBB
    pub frost_wash: AtomicU32,
    pub ram_helper: AtomicBool,
    pub pawnio: AtomicBool,
    /// IVY Halo: what the look on the room's strip needs, and what it gets
    pub halo_needs: AtomicU8,
    pub halo_live: Mutex<crate::halo::Live>,
    /// its page is open
    pub halo_view: AtomicBool,
    /// the page of IVY Gear is open
    pub gear_view: AtomicBool,
    /// the mouse takes over what really shines: 1 = the strip, 2 = the PC, 3 = the keyboard, 0 = nothing. And its
    /// color at the moment, as bright as it goes.
    pub gear_ask: AtomicU8,
    /// The number is the state of the settings it was seen with.
    pub gear_live: Mutex<Option<(u64, C)>>,
    /// start its look from the beginning (the sleep timer)
    pub halo_again: AtomicBool,
    /// the color of the room's strip, and those of the mouse
    pub halo_now: Mutex<C>,
    pub mouse_now: Mutex<Vec<C>>,
    /// IVY Keyboard: colors for the keys are wanted, its page is open, and the way there
    pub board_want: AtomicBool,
    pub board_view: AtomicBool,
    /// the keyboard is on its cable
    pub board_found: AtomicBool,
    pub board: crate::keyboard::Frames,
    /// color the keys again after somebody changed the light by hand
    pub board_again: AtomicBool,
    /// three bytes for every key, as it looks
    pub board_preview: Mutex<Vec<u8>>,
    /// the way out was taken: everything that changes keys is off
    pub board_out: AtomicBool,
    /// a plain color for the test of a damaged strip, until then
    pub halo_test: Mutex<Option<(C, Instant)>>,
}

impl Shared {
    /// Changes how the window looks. It is saved, but no light, preset or device takes notice.
    pub fn look(&self, f: impl FnOnce(&mut crate::config::UiCfg)) {
        let mut c = self.cfg.lock().unwrap();
        let was = c.ui.clone();
        f(&mut c.ui);
        c.ui.tidy();
        if c.ui != was {
            self.look_rev.fetch_add(1, Relaxed);
        }
    }

    /// The same for settings that have nothing to do with lights, like those of IVY Touch.
    pub fn aside(&self, f: impl FnOnce(&mut Config)) {
        f(&mut self.cfg.lock().unwrap());
        self.look_rev.fetch_add(1, Relaxed);
    }

    pub fn change(&self, f: impl FnOnce(&mut Config)) {
        {
            let mut c = self.cfg.lock().unwrap();
            f(&mut c);
            // A personal preset in use takes every change with it.
            crate::mine::keep(&mut c);
        }
        self.rev.fetch_add(1, Relaxed);
        if let Some(t) = self.dresser.get() {
            t.unpark();
        }
    }
}

pub fn layout(c: &Config) -> (Layout, Option<capture::Display>) {
    let d = capture::pick(&c.display);
    let aspect = d.as_ref().map(|d| (d.rect.right - d.rect.left) as f32 / (d.rect.bottom - d.rect.top).max(1) as f32).unwrap_or(1.78);
    (Layout::new(c.left, c.top, c.right, c.bottom, c.reverse, aspect), d)
}

fn player(c: &Config, id: &str, seed: u64) -> Player {
    let def = def(id).unwrap_or(&MODES[0]);
    let mut p = Player::new(def, Default::default(), &[], seed);
    p.tune(c.modes.get(id).cloned().unwrap_or_default(), c.modes.get("sync"));
    p
}

pub fn run(sh: Arc<Shared>, strip: Strip, pc: glow::Output, cap: Capture, ears: Listener, mic: Listener) {
    let (mut rev, mut screens) = (u64::MAX, 0u64);
    let mut cfg = sh.cfg.lock().unwrap().clone();
    let (mut lay, mut disp) = layout(&cfg);
    let mut order = lay.physical();
    let mut look = make_look(&cfg);
    let mut cur = player(&cfg, &cfg.mode, 1);
    let mut old: Option<Player> = None;
    let mut fade = 1.0f32;
    let mut master = 0.0f32;
    let mut soft: Vec<C> = vec![];
    let mut mouse_eye = MouseEye::default();
    let mut inp = Inputs::default();
    let mut paint: Vec<C> = vec![];
    let mut thumbs: HashMap<String, Player> = HashMap::new();
    let mut thumb_at = Instant::now();
    let mut buttons = [false; 2];
    let (start, mut last) = (Instant::now(), Instant::now());
    let mut seed = 2u64;
    const TICK: Duration = Duration::from_micros(16_667);
    // Nothing is lit and nobody looks: ten times a second is enough to notice that this changed.
    const DOZE: Duration = Duration::from_millis(100);
    let mut tick = TICK;
    let mut next = Instant::now();
    let mut glow = glow::Glow::default();
    glow.tune(&cfg);
    // A test must not reach the real sticks.
    let mut ram = if cfg!(test) { None } else { ram::Link::open() };
    let mut keys = crate::keyboard::Show::default();
    keys.tune(&cfg);
    // how bright the lights have been lately, to tell a sudden flash from that
    let mut usual: Option<C> = None;
    let mut cooler = side::Ambient::default();
    let mut cooler_look = (String::new(), 0.0f32);
    // the cooler's loop is colored by the screen
    let mut cooler_dyed = false;
    // what the cooler takes over from the lights in the PC is made of the screen
    let mut glow_looks = false;
    // the lights listen to the microphone instead of the PC
    let mut hears_mic = false;
    let mut disco = crate::disco::Ears::default();
    // the main color of the screen, and the light of music that is mixed with the screen
    let mut main: Option<C> = None;
    let mut beat: Vec<f32> = vec![];
    // its own PC Load & Heat, for the cooler while the strip does something else
    let mut gauge: Option<Player> = None;
    let mut level: Option<f32> = None;

    while !sh.quit.load(Relaxed) {
        next += tick;
        let now = Instant::now();
        if next > now {
            std::thread::sleep(next - now);
        } else {
            next = now;
        }
        let dt = last.elapsed().as_secs_f32().min(0.25);
        last = Instant::now();

        // ---- changed settings
        let r = sh.rev.load(Relaxed);
        let s = sh.screens.load(Relaxed);
        if r != rev || s != screens {
            rev = r;
            let new = sh.cfg.lock().unwrap().clone();
            gauge = None;
            if (new.left, new.top, new.right, new.bottom, new.reverse, &new.display) != (cfg.left, cfg.top, cfg.right, cfg.bottom, cfg.reverse, &cfg.display) || disp.is_none() || s != screens {
                screens = s;
                (lay, disp) = layout(&new);
                order = lay.physical();
            }
            look = make_look(&new);
            paint = new.paint.iter().map(|s| from_hex(s).unwrap_or(BLACK)).collect();
            if new.mode != cur.def.id {
                seed += 1;
                let p = player(&new, &new.mode, seed);
                old = Some(std::mem::replace(&mut cur, p));
                fade = 0.0;
            } else {
                cur.tune(new.modes.get(&new.mode).cloned().unwrap_or_default(), new.modes.get("sync"));
            }
            for (id, p) in thumbs.iter_mut() {
                p.tune(new.modes.get(id).cloned().unwrap_or_default(), new.modes.get("sync"));
            }
            cooler_dyed = presets::dyes_cooler(&new);
            glow_looks = glow::cooler_looks(&new);
            hears_mic = presets::hears_mic(&new);
            if let Some(m) = &mic.mic {
                m.lock().unwrap().clone_from(&new.sound);
            }
            *cap.display.lock().unwrap() = new.display.clone();
            cfg = new;
            glow.tune(&cfg);
            keys.tune(&cfg);
        }
        if sh.again.swap(false, Relaxed) {
            cur.restart();
        }

        // ---- what the mode may look at
        let away = sh.away.load(Relaxed);
        let other = sh.other_app.load(Relaxed);
        let lit = cfg.on && !away;
        // The PC's lights, unless SignalRGB is driving them.
        let pc_lit = cfg.glow.on && !away && !sh.signalrgb.load(Relaxed);
        let find = sh.find.lock().unwrap().as_ref().filter(|f| f.1 > Instant::now()).map(|f| f.0.clone());
        let pc_awake = glow.busy(pc_lit) || find.is_some();
        let awake = lit || master > 0.0 || pc_awake && glow::follows_strip(&cfg);
        let mut needs = if awake { needs(cur.def, &cur.vals) | old.as_ref().map(|o| needs(o.def, &o.vals)).unwrap_or(0) } else { 0 };
        if pc_awake {
            needs |= glow.needs(&cfg);
        }
        let board = sh.board_want.load(Relaxed);
        if board {
            needs |= keys.needs(&cfg);
        }
        let cooler_live = sh.frost_live.load(Relaxed);
        let cooler_level = sh.frost_level.load(Relaxed);
        if cooler_level {
            needs |= glow::reading_needs(glow::cooler_reading(&cfg));
        }
        let cooler_gauges = sh.frost_gauges.load(Relaxed);
        if cooler_gauges {
            needs |= def("load").map(|d| crate::modes::needs(d, &cfg.modes.get("load").cloned().unwrap_or_default().vals)).unwrap_or(0);
        }
        let cooler_glow = sh.frost_glow.load(Relaxed);
        let cooler_disco = cooler_glow && sh.frost_disco.load(Relaxed);
        if cooler_disco {
            needs |= AUDIO;
        }
        let cooler_looks = cooler_live || cooler_glow && glow_looks;
        if cooler_looks {
            needs |= SCREEN | if cooler_dyed || cooler_glow { MIX } else { 0 };
        }
        // The strip in the room listens and looks along.
        let room = sh.halo_needs.load(Relaxed);
        let music = needs & AUDIO != 0;
        needs |= room & SCREEN;
        cap.want.store(needs & SCREEN != 0 || sh.side_want.load(Relaxed), Relaxed);
        // The room's strip keeps to the PC's sound, whatever the lights listen to.
        ears.want.store(room & AUDIO != 0 || music && !hears_mic, Relaxed);
        mic.want.store(music && hears_mic, Relaxed);
        if music {
            inp.audio = if hears_mic { &mic } else { &ears }.latest.lock().unwrap().clone();
        }
        let played = if room & AUDIO != 0 { ears.latest.lock().unwrap().clone() } else { Default::default() };
        if music && hears_mic {
            let loud = inp.audio.bands.iter().cloned().fold(0.0, f32::max);
            sh.mic_level.store((loud * 1000.0) as u32, Relaxed);
        }
        if needs & SCREEN != 0 {
            inp.screen = cap.latest.lock().unwrap().clone();
        }
        // Another song, another cover: its color glides in.
        if needs & MIX != 0 && inp.screen.ok() {
            let now = main_color(&inp.screen);
            let at = main.get_or_insert(now);
            *at = mix(*at, now, follow(dt, 0.35));
            inp.main = *at;
        } else {
            (main, inp.main) = (None, BLACK);
        }
        // The screen's colors for the cooler, taken the same way as for the PC. Its own look, or IVY Glow's.
        if cooler_looks {
            let a = &cfg.glow.ambience;
            let look = if cfg.frost.screen_look.is_empty() { a.look.as_str() } else { cfg.frost.screen_look.as_str() };
            let spread = a.spread.unwrap_or(cfg.side.spread) / 100.0;
            if cooler_look.0 != look || cooler_look.1 != spread {
                cooler_look = (look.to_string(), spread);
                cooler.forget();
            }
            cooler.step(&inp.screen, lay.aspect, || frost::screen_places(look, spread, lay.aspect), a.vivid.unwrap_or(cfg.side.vivid), a.smooth.unwrap_or(cfg.side.smooth), dt);
            if cooler_live {
                let mut grid = sh.frost_screen.lock().unwrap();
                grid.clone_from(&cooler.soft);
                if cooler_dyed {
                    grid.iter_mut().for_each(|c| *c = dye(*c, inp.main));
                }
            }
        }
        inp.clicks.clear();
        inp.mouse = None;
        if needs & MOUSE != 0 {
            if let Some(d) = &disp {
                let (x, y) = crate::sys::pointer();
                let u = (x - d.rect.left) as f32 / (d.rect.right - d.rect.left).max(1) as f32;
                let v = (y - d.rect.top) as f32 / (d.rect.bottom - d.rect.top).max(1) as f32;
                let p = (u.clamp(-0.3, 1.3), v.clamp(-0.3, 1.3));
                inp.mouse = Some(p);
                for (was, down) in buttons.iter_mut().zip(crate::sys::mouse_buttons()) {
                    if down && !*was && (0.0..=1.0).contains(&u) && (0.0..=1.0).contains(&v) {
                        inp.clicks.push(p);
                    }
                    *was = down;
                }
            }
        }
        sh.heat_want.store(needs & HEAT != 0, Relaxed);
        inp.temp = *sh.temp.lock().unwrap();
        sh.gpu_want.store(needs & GPU != 0, Relaxed);
        inp.gpu = *sh.gpu.lock().unwrap();
        inp.hour = crate::sys::hour();
        inp.calm = cfg.calm / 100.0 * 0.25;
        (inp.cpu, inp.mem) = *sh.cpu_mem.lock().unwrap();
        if inp.paint != paint {
            inp.paint = paint.clone();
        }

        // ---- colours
        let mut out = vec![BLACK; lay.n];
        if awake {
            cur.step(&lay, &inp, dt);
            out.copy_from_slice(&cur.out);
            if fade < 1.0 {
                fade += dt / 0.5;
                if let Some(o) = &mut old {
                    o.step(&lay, &inp, dt);
                    for (a, b) in out.iter_mut().zip(&o.out) {
                        *a = mix(*b, *a, ease(fade));
                    }
                }
                if fade >= 1.0 {
                    old = None;
                }
            }
        }
        // One color for the cooler, green to red like the lights inside the PC.
        if cooler_level {
            let color = match glow::reading_level(&cfg, glow::cooler_reading(&cfg), &inp) {
                Some(now) => {
                    let at = level.get_or_insert(now);
                    *at += (now - *at) * follow(dt, 0.5);
                    ramp(&glow::gauge_scale(&cfg), *at)
                }
                // No reading: a dim blue, never a color that means something.
                None => C(0.05, 0.07, 0.14),
            };
            *sh.frost_screen.lock().unwrap() = vec![color];
        } else {
            level = None;
        }

        glow.spin(&cfg, dt);
        if sh.frost_spin.load(Relaxed) {
            *sh.frost_screen.lock().unwrap() = glow.spin_ring(&cfg, frost::SPIN_PLACES);
        }

        // The load gauges for the cooler: the strip's own while it shows them.
        if cooler_gauges {
            let from = if awake && cur.def.id == "load" {
                gauge = None;
                &cur.out
            } else {
                let own = gauge.get_or_insert_with(|| player(&cfg, "load", 7));
                own.step(&lay, &inp, dt);
                &own.out
            };
            *sh.frost_screen.lock().unwrap() = frost::gauge_bars(&lay, from);
        }
        if cfg.gentle && soft.len() == out.len() {
            let k = follow(dt, 0.16);
            for (a, s) in out.iter_mut().zip(soft.iter()) {
                *a = *s * (1.0 - k) + *a * k;
            }
        }
        soft.clone_from(&out);
        if !awake {
            beat.clear();
        } else if cfg.gentle && beat.len() == cur.beat.len() {
            let k = follow(dt, 0.16);
            beat.iter_mut().zip(&cur.beat).for_each(|(a, b)| *a += (b - *a) * k);
        } else {
            beat.clone_from(&cur.beat);
        }
        glow.beat.clone_from(&beat);
        // The same light and the same colors as in the PC, all over the cooler's screen.
        if cooler_glow {
            let picture = glow.on_cooler(&cfg, &lay, dt, pc_awake, &out, &cooler.soft, inp.main);
            if cooler_disco {
                let wild = cfg.modes.get("eq").map_or(0.6, |m| wild(&m.vals));
                *sh.frost_music.lock().unwrap() = disco.step(&inp.audio, wild, cfg.gentle, dt);
                sh.frost_screen.lock().unwrap().clone_from(&glow.cooler);
            } else {
                *sh.frost_screen.lock().unwrap() = picture;
            }
        }
        let goal = if lit { 1.0 } else { 0.0 };
        master = if master < goal { (master + dt / 0.5).min(goal) } else { (master - dt / 0.5).max(goal) };

        let testing = sh.test_until.lock().unwrap().is_some_and(|t| t > Instant::now());
        if testing {
            for (a, p) in out.iter_mut().zip(&lay.pts) {
                *a = match p.side {
                    crate::layout::Side::Left => C(1.0, 0.0, 0.0),
                    crate::layout::Side::Top => C(0.0, 1.0, 0.0),
                    crate::layout::Side::Right => C(0.0, 0.0, 1.0),
                    crate::layout::Side::Bottom => C(1.0, 1.0, 1.0),
                };
            }
        }
        let m = if testing { 1.0 } else { ease(master) };

        let anything = awake || pc_awake || board || cooler_live || cooler_glow || cooler_level || cooler_gauges || room != 0 || testing || sh.window_open.load(Relaxed) || sh.side_want.load(Relaxed) || sh.frost_spin.load(Relaxed) || sh.gear_ask.load(Relaxed) != 0;
        tick = if anything { TICK } else { DOZE };

        // ---- to the strip
        let chip = on_chip(cur.def.id) && lit && !testing;
        if other {
            strip.put(Job::Nothing);
        } else if chip {
            let v = |k: &str| cur.vals.get(k).copied().or_else(|| cur.def.params.iter().find(|p| p.key == k).map(|p| p.def)).unwrap_or(1.0);
            let sound = cur.def.id == "chipmic";
            strip.put(Job::Chip(if sound { 3 } else { 2 }, (v("which") as u8).clamp(1, 7) - 1, v(if sound { "sense" } else { "speed" }) as u8));
        } else {
            let lamps = order.iter().map(|i| output::lamp(out[*i] * m, &look)).collect();
            strip.put(Job::Frame(lamps, cfg.max_segs));
        }

        if sh.side_want.load(Relaxed) {
            let k = m * look.brightness;
            let mut l = sh.lamps.lock().unwrap();
            l.clear();
            l.extend(out.iter().map(|c| c.clamp() * k));
            let mut b = sh.beat.lock().unwrap();
            b.0.clone_from(&beat);
            b.1 = inp.main;
        }

        if room != 0 {
            *sh.halo_live.lock().unwrap() = halo::Live { audio: played, screen: inp.screen.clone() };
        }

        // ---- to the cooler: lightning and bursts of a sync preset light up its screen too
        let mut wash = 0;
        if lit && presets::active(&cfg).is_some_and(|p| p.flash) && !out.is_empty() {
            let now = out.iter().fold(BLACK, |a, c| a + c.clamp()) * (1.0 / out.len() as f32);
            let was = usual.get_or_insert(now);
            let rise = |now: f32, was: f32| (((now - was) * 2.2).clamp(0.0, 0.85) * 255.0) as u32;
            wash = rise(now.0, was.0) << 16 | rise(now.1, was.1) << 8 | rise(now.2, was.2);
            let k = follow(dt, 0.7);
            *was = *was * (1.0 - k) + now * k;
        } else {
            usual = None;
        }
        sh.frost_wash.store(wash, Relaxed);

        // ---- to the PC
        let shown = sh.window_open.load(Relaxed) && sh.glow_view.load(Relaxed);
        if pc_awake || shown {
            glow.step(&cfg, &lay, &out, &inp, dt, pc_lit, find.as_deref());
        }
        if pc_awake {
            let wire = glow.wire(&cfg, look.gamma);
            if let Some(r) = &mut ram {
                r.put(&wire.ram);
            }
            pc.put(Some(wire));
        } else {
            pc.put(None);
        }
        // The RAM helper runs only while one of the sticks can actually light up.
        sh.ram_want.store(pc_lit && cfg.glow.parts.iter().any(|p| p.on && p.channel.starts_with("ram")), Relaxed);
        if shown {
            *sh.glow_preview.lock().unwrap() = glow.parts.iter().flatten().flat_map(|c| c.bytes()).collect();
        }

        // ---- to the keyboard
        if board {
            let strip: Vec<C> = out.iter().map(|c| *c * m).collect();
            let (room, mouse) = (*sh.halo_now.lock().unwrap(), sh.mouse_now.lock().unwrap().clone());
            keys.step(&cfg, &lay, &strip, glow.picture(&strip), room, &mouse, &inp, dt, !away);
            sh.board.put(keys.wire(&cfg));
            if sh.window_open.load(Relaxed) && sh.board_view.load(Relaxed) {
                *sh.board_preview.lock().unwrap() = keys.preview(&cfg);
            }
        }

        // ---- to the mouse: the color that stands for what shines now
        let ask = sh.gear_ask.load(Relaxed);
        if ask == 0 {
            mouse_eye = Default::default();
        } else if mouse_eye.at.elapsed() > Duration::from_millis(100) {
            if mouse_eye.of != (ask, rev) {
                (mouse_eye.of, mouse_eye.soft) = ((ask, rev), None);
            }
            let dt = mouse_eye.at.elapsed().as_secs_f32().min(0.5);
            mouse_eye.at = Instant::now();
            // Not during a test. The strip's new effect can be seen before the old one has melted
            // away; the PC's only after.
            if (ask != 2 || fade >= 1.0) && !testing && find.is_none() && match ask { 1 => lit, 2 => pc_lit, _ => board && !away } {
                let mut hues = Hues::default();
                match ask {
                    1 => cur.out.iter().for_each(|c| hues.add(*c)),
                    2 => glow.parts.iter().flatten().for_each(|c| hues.add(*c)),
                    _ => keys.out.iter().for_each(|c| hues.add(*c)),
                }
                // In the dark it stays at the last one.
                if let Some((c, _)) = hues.main().filter(|(c, _)| c.peak() > 0.03) {
                    let c = c * (1.0 / c.peak());
                    let soft = mouse_eye.soft.get_or_insert(c);
                    *soft = mix(*soft, c, follow(dt, 1.5));
                    *sh.gear_live.lock().unwrap() = Some((rev, *soft * (1.0 / soft.peak().max(0.01))));
                }
            }
        }

        // ---- pictures for the window
        if sh.window_open.load(Relaxed) {
            let b = look.brightness;
            let show: Vec<u8> = out.iter().flat_map(|c| (*c * m * b).bytes()).collect();
            *sh.preview.lock().unwrap() = show;
            if thumb_at.elapsed() > Duration::from_millis(66) {
                let dt = thumb_at.elapsed().as_secs_f32().min(0.2);
                thumb_at = Instant::now();
                let want = sh.thumbs_want.lock().unwrap().clone();
                thumbs.retain(|k, _| want.contains(k));
                let demo = demo_inputs(start.elapsed().as_secs_f64(), &paint);
                let mut res = HashMap::new();
                for id in want.iter().filter(|w| def(w).is_some() && !on_chip(w)) {
                    let p = thumbs.entry(id.clone()).or_insert_with(|| player(&cfg, id, 5));
                    p.step(&lay, &demo, dt);
                    let px: Vec<u8> = (0..36).flat_map(|k| p.out[k * (lay.n - 1) / 35].bytes()).collect();
                    res.insert(id.clone(), px);
                }
                *sh.thumbs.lock().unwrap() = res;
            }
        } else if !thumbs.is_empty() {
            thumbs.clear();
        }
    }
    // The RAM helper outlives us by a few seconds; leave it dark.
    if let Some(r) = &mut ram {
        r.put(&Default::default());
    }
    cap.want.store(false, Relaxed);
    ears.want.store(false, Relaxed);
    mic.want.store(false, Relaxed);
}

/// Looks for the mouse which color shines.
struct MouseEye {
    at: Instant,
    of: (u8, u64),
    soft: Option<C>,
}
impl Default for MouseEye {
    fn default() -> Self {
        MouseEye { at: Instant::now(), of: (0, 0), soft: None }
    }
}

fn make_look(c: &Config) -> Look {
    Look { brightness: c.brightness / 100.0, gamma: 1.0 + c.depth / 100.0 * 2.0, cal: c.cal, limit: c.limit, wire: output::wire(&c.wire) }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What one sees on a mouse that got these messages. When the effect changes it brings back
    /// the color it last had in that effect, whatever the message says.
    fn seen(log: &[(Instant, crate::mouse::Block)]) -> Option<(Instant, u8, Vec<u8>)> {
        let mut own: HashMap<u8, Vec<u8>> = (0..10).map(|m| (m, vec![1, 2, 3])).collect();
        let (mut mode, mut at) = (None, None);
        for (t, b) in log.iter().filter(|(_, b)| b.id == "light") {
            let (m, col) = (b.parts[0][2], b.parts[0][if b.parts[0][2] == 2 { 5 } else { 4 }.min(b.parts[0].len())..].to_vec());
            if mode == Some(m) {
                own.insert(m, col);
            }
            (mode, at) = (Some(m), Some(*t));
        }
        Some((at?, mode?, own[&mode?].clone()))
    }

    /// The user's own order (purple, off, orange), then every ready-made preset and every effect,
    /// one right after the other: the mouse always ends on the color of the last one, and soon.
    #[test]
    fn the_mouse_goes_along_with_every_change() {
        use crate::{gear::Gear, mine, mouse};
        *mouse::STAND_IN.lock().unwrap() = Some(vec![]);
        let sh = Arc::new(Shared::default());
        sh.change(|c| {
            c.mine.tidy();
            c.gear.mouse = true;
            c.gear.mouse_tone = "full".into();
            (c.gear.mouse_light.follow, c.gear.mouse_light.effect) = ("light".into(), "off".into());
        });
        for (i, on, color) in [(0, true, "#9742ff"), (1, false, "#9742ff"), (2, true, "#ff7b00")] {
            mine::load(&sh, i);
            sh.change(|c| {
                (c.on, c.mode) = (on, "solid".into());
                c.modes.entry("solid".into()).or_default().colors = vec![color.into()];
            });
        }
        mine::done(&sh);
        *sh.temp.lock().unwrap() = Some(40.0);
        let (cap, ears) = (Capture { want: Default::default(), display: Default::default(), latest: Default::default(), error: Default::default() }, Listener::default());
        *cap.latest.lock().unwrap() = demo_inputs(3.0, &[]).screen;
        let engine = { let sh = sh.clone(); std::thread::spawn(move || run(sh, Strip::none(), glow::Output::none(), cap, ears, Listener::default())) };
        let sender = Gear::sender(sh.clone());
        std::thread::sleep(Duration::from_millis(1500));

        let mut late: Vec<(u128, String)> = vec![];
        let mut check = |what: String, change: &dyn Fn(), right: &dyn Fn(u8, &[u8]) -> bool| {
            let start = Instant::now();
            change();
            loop {
                let now = seen(mouse::STAND_IN.lock().unwrap().as_ref().unwrap());
                if let Some((at, _, _)) = now.as_ref().filter(|(_, m, c)| right(*m, c)) {
                    late.push((at.saturating_duration_since(start).as_millis(), what));
                    // It stays that way: nothing late from before comes after it.
                    std::thread::sleep(Duration::from_millis(150));
                    let now = seen(mouse::STAND_IN.lock().unwrap().as_ref().unwrap()).unwrap();
                    assert!(right(now.1, &now.2), "{} did not stay: {now:?}", late.last().unwrap().1);
                    return;
                }
                assert!(start.elapsed() < Duration::from_secs(3), "{what}: {now:?}");
                std::thread::sleep(Duration::from_millis(10));
            }
        };
        let purple = |_: u8, c: &[u8]| c.len() >= 3 && c[2] > 200 && (100..190).contains(&c[0]) && c[1] < 100;
        let orange = |_: u8, c: &[u8]| c.len() >= 3 && c[0] > 200 && (80..160).contains(&c[1]) && c[2] < 40;
        for round in 0..2 {
            check(format!("purple {round}"), &|| mine::load(&sh, 0), &purple);
            check(format!("off {round}"), &|| mine::load(&sh, 1), &|m, _| m == 0);
            check(format!("orange {round}"), &|| mine::load(&sh, 2), &orange);
        }
        // Three in a row, faster than anyone can look.
        check("quickly".into(), &|| (0..3).for_each(|i| { mine::load(&sh, i); std::thread::sleep(Duration::from_millis(60)); }), &orange);
        // The effects, in the color of the preset. Every color is a shade of it.
        for (id, m) in [("breathe", 2), ("flicker", 7), ("bands", 6), ("steady", 3)] {
            check(format!("purple to orange as {id}"), &|| { mine::load(&sh, 0); mine::load(&sh, 2); sh.change(|c| c.gear.mouse_light.effect = id.into()) }, &|mode, c| {
                let all: Vec<&[u8]> = c.chunks(3).collect();
                let shades = all.iter().collect::<std::collections::HashSet<_>>().len();
                mode == m && orange(m, c) && all.iter().all(|c| c[0] > c[1] && c[1] >= c[2]) && match id { "breathe" => all.len() == 7 && shades == 1, "flicker" => shades == 2, "bands" => shades > 4, _ => all.len() == 1 }
            });
        }
        mine::done(&sh);
        // The twin for the microphone has the colors of the one before it: nothing new to send.
        for p in presets::PRESETS.iter().filter(|p| p.id != "mic") {
            let before = mouse::STAND_IN.lock().unwrap().as_ref().unwrap().len();
            check(p.id.into(), &|| presets::apply(&sh, p.id), &|m, _| m != 0 && {
                mouse::STAND_IN.lock().unwrap().as_ref().unwrap().len() > before
            });
        }
        sh.quit.store(true, Relaxed);
        (sender.join().unwrap(), engine.join().unwrap());
        late.sort();
        let mid = late[late.len() / 2].0;
        println!("times: middle {mid} ms, slowest {:?}", &late[late.len() - 6..]);
        assert!(mid < 400 && late.last().unwrap().0 < 1500, "{late:?}");
    }

    /// The whole way with the real engine and no hardware: heat goes up, and the color for the
    /// mouse goes from green to red, taken from the strip and from the PC. Then the screen.
    #[test]
    fn the_mouse_gets_the_color_that_shines() {
        let one = |ask: u8| {
            let sh = Arc::new(Shared::default());
            presets::apply(&sh, "load");
            sh.change(|c| {
                c.sync.tweaks.clear();
                for side in ["left", "right"] {
                    c.modes.entry("load".into()).or_default().vals.insert(side.into(), 1.0);
                }
                c.glow.load.all = "cpu_temp".into();
            });
            let (cap, ears) = (Capture { want: Default::default(), display: Default::default(), latest: Default::default(), error: Default::default() }, Listener::default());
            *cap.latest.lock().unwrap() = demo_inputs(3.0, &[]).screen;
            *sh.temp.lock().unwrap() = Some(40.0);
            sh.gear_ask.store(ask, Relaxed);
            let t = { let sh = sh.clone(); std::thread::spawn(move || run(sh, Strip::none(), glow::Output::none(), cap, ears, Listener::default())) };
            let until = |what: &str, ok: &dyn Fn(C) -> bool| {
                let start = Instant::now();
                while !sh.gear_live.lock().unwrap().is_some_and(|l| ok(l.1)) {
                    assert!(start.elapsed() < Duration::from_secs(15), "{ask} {what}: {:?}", *sh.gear_live.lock().unwrap());
                    std::thread::sleep(Duration::from_millis(50));
                }
            };
            until("cool is green", &|c| c.1 > 0.95 && c.0 < 0.3);
            *sh.temp.lock().unwrap() = Some(99.0);
            until("hot is red", &|c| c.0 > 0.95 && c.1 < 0.3);
            *sh.temp.lock().unwrap() = Some(40.0);
            until("and green again", &|c| c.1 > 0.95 && c.0 < 0.3);
            presets::apply(&sh, "screen");
            *sh.gear_live.lock().unwrap() = None;
            until("the screen has a color", &|_| true);
            sh.quit.store(true, Relaxed);
            t.join().unwrap();
        };
        std::thread::scope(|s| { s.spawn(|| one(1)); s.spawn(|| one(2)); });
    }
}
