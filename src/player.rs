//! Runs one light mode: keeps its clock, its settings and its state.
use crate::color::*;
use crate::config::ModeCfg;
use crate::layout::Layout;
use crate::modes::*;
use std::collections::HashMap;

/// Everything from outside that a mode may look at.
#[derive(Clone, Default)]
pub struct Inputs {
    pub audio: Audio,
    pub screen: std::sync::Arc<Screen>,
    /// the main color of the screen, for effects that mix it with the music
    pub main: C,
    pub mouse: Option<(f32, f32)>,
    pub clicks: Vec<(f32, f32)>,
    pub hour: f32,
    pub cpu: f32,
    pub mem: f32,
    pub temp: Option<f32>,
    pub gpu: Option<Card>,
    pub paint: Vec<C>,
    /// how long light takes to follow a change, in seconds: takes the flicker out
    pub calm: f32,
}

pub struct Player {
    pub def: &'static ModeDef,
    pub vals: HashMap<String, f32>,
    pal: Vec<C>,
    fx: Box<dyn Fx>,
    pub t: f64,
    ph: f64,
    /// what the mode drew, before it was smoothed
    raw: Vec<C>,
    pub out: Vec<C>,
    /// Screen Sync, when the colors come from the screen and only the light from this mode
    under: Option<Box<Player>>,
    /// that light, 0..1 for every lamp; empty when the mode has colors of its own
    pub beat: Vec<f32>,
}

impl Player {
    pub fn new(def: &'static ModeDef, vals: HashMap<String, f32>, colors: &[String], seed: u64) -> Player {
        let mut p = Player { def, vals: HashMap::new(), pal: vec![], fx: make(def.id, seed), t: 0.0, ph: 0.0, raw: vec![], out: vec![], under: None, beat: vec![] };
        p.tune(ModeCfg { vals, colors: colors.to_vec() }, None);
        p
    }

    /// New settings. `screen`: those of Screen Sync, for a mode that takes its colors from there.
    pub fn tune(&mut self, m: ModeCfg, screen: Option<&ModeCfg>) {
        let mix = mixes(self.def.id, &m);
        self.vals = m.vals;
        self.set_colors(&m.colors);
        if !mix {
            (self.under, self.beat) = (None, vec![]);
            return;
        }
        // In white, what the mode draws is nothing but light.
        self.pal = vec![WHITE];
        let sync = screen.cloned().unwrap_or_default();
        match &mut self.under {
            Some(u) => u.tune(sync, None),
            None => self.under = def("sync").map(|d| Box::new(Player::new(d, sync.vals, &[], 0))),
        }
    }

    /// Falls back to the mode's own palette, so a mode that wants colours always has one.
    fn set_colors(&mut self, colors: &[String]) {
        self.pal = colors.iter().filter_map(|s| from_hex(s)).collect();
        if self.pal.is_empty() {
            self.pal = self.def.colors.iter().filter_map(|s| from_hex(s)).collect();
        }
    }

    pub fn restart(&mut self) {
        self.t = 0.0;
    }

    pub fn step(&mut self, lay: &Layout, inp: &Inputs, dt: f32) {
        if self.raw.len() != lay.n {
            self.raw = vec![BLACK; lay.n];
            self.out.clear();
        }
        let speed = self.vals.get("speed").copied().or_else(|| self.def.params.iter().find(|p| p.key == "speed").map(|p| p.def));
        let sdt = dt * speed.map(pace).unwrap_or(1.0);
        self.t += dt as f64;
        self.ph += sdt as f64;
        let c = Ctx {
            t: self.t,
            dt,
            ph: self.ph,
            sdt,
            lay,
            def: self.def,
            vals: &self.vals,
            pal: &self.pal,
            audio: &inp.audio,
            screen: &inp.screen,
            mouse: inp.mouse,
            clicks: &inp.clicks,
            hour: inp.hour,
            cpu: inp.cpu,
            mem: inp.mem,
            temp: inp.temp,
            gpu: inp.gpu,
            paint: &inp.paint,
        };
        self.fx.step(&c, &mut self.raw);
        let tau = inp.calm * calm_share(self.def) * if self.def.id == "eq" { feel(&self.vals).calm } else { 1.0 };
        if let Some(u) = &mut self.under {
            u.step(lay, inp, dt);
            let k = if tau > 0.001 && self.beat.len() == lay.n { follow(dt, tau) } else { 1.0 };
            self.beat.resize(lay.n, 0.0);
            self.out.clear();
            for ((b, now), c) in self.beat.iter_mut().zip(&self.raw).zip(&u.out) {
                *b += (now.peak() - *b) * k;
                self.out.push(dye(*c, inp.main) * *b);
            }
            return;
        }
        if tau > 0.001 && self.out.len() == self.raw.len() {
            let k = follow(dt, tau);
            for (a, b) in self.out.iter_mut().zip(&self.raw) {
                *a = *a * (1.0 - k) + *b * k;
            }
        } else {
            self.out.clone_from(&self.raw);
        }
    }
}

/// How much of the smoothing a mode takes: what follows the screen has its own, lightning
/// and beats must stay quick, and moving dots should keep their shape.
fn calm_share(def: &ModeDef) -> f32 {
    if def.needs & AUDIO != 0 || matches!(def.id, "storm" | "fireworks") {
        0.35
    } else if def.needs & SCREEN != 0 {
        0.0
    } else if def.group == "Motion" {
        0.5
    } else {
        1.0
    }
}

/// Input for the little moving pictures in the mode list.
pub fn demo_inputs(t: f64, paint: &[C]) -> Inputs {
    let click = (t % 1.9) < 0.034;
    let m = ((0.5 + 0.42 * (t * 0.9).sin()) as f32, (0.35 + 0.3 * (t * 1.37).cos()) as f32);
    let screen = demo_screen(t);
    Inputs {
        audio: demo_audio(t),
        main: main_color(&screen),
        screen: std::sync::Arc::new(screen),
        mouse: Some(m),
        clicks: if click { vec![m] } else { vec![] },
        hour: ((t * 2.0 + 8.0) % 24.0) as f32,
        cpu: noise(t * 0.5, 1.0),
        mem: 0.45 + 0.2 * noise(t * 0.3, 2.0),
        temp: Some(50.0 + 14.0 * (t * 0.7).sin() as f32),
        gpu: Some(Card { mhz: 2500.0, busy: noise(t * 0.45, 7.0), temp: 60.0 + 18.0 * (t * 0.5).sin() as f32, vram_temp: Some(70.0 + 15.0 * (t * 0.4).sin() as f32), vram: Some(0.4 + 0.3 * noise(t * 0.2, 5.0)), gb: Some(6.0) }),
        paint: paint.to_vec(),
        calm: 0.0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The Fireplace must not look like a fault: no white on any lamp, no sudden jumps.
    #[test]
    fn the_fireplace_is_calm_and_never_white() {
        let (lay, _) = crate::engine::layout(&crate::config::Config::default());
        let mut p = Player::new(def("fire").unwrap(), Default::default(), &[], 1);
        let inp = Inputs { calm: crate::config::Config::default().calm / 100.0 * 0.25, ..Default::default() };
        let (mut last, mut jump, mut blue): (Vec<C>, f32, f32) = (vec![], 0.0, 0.0);
        for n in 0..1800 {
            p.step(&lay, &inp, 1.0 / 60.0);
            for c in &p.out {
                blue = blue.max(c.2);
            }
            if n > 60 {
                for (a, b) in p.out.iter().zip(&last) {
                    jump = jump.max((a.peak() - b.peak()).abs());
                }
            }
            last = p.out.clone();
        }
        // Raw flames jumped by a fifth of full brightness and more.
        assert!(blue < 0.2 && jump < 0.075, "blue {blue}, jump {jump}");
    }
    /// Sound Mountains in the colors of the screen: the music says how bright, the screen which
    /// color, also where a player's window is nearly black.
    #[test]
    fn music_in_the_colors_of_the_screen() {
        let lay = Layout::new(15, 41, 15, 0, true, 2.39);
        // A dark window with a red cover in its middle, and a blue bar down its right edge.
        let (w, h) = (107, 45);
        let px = (0..w * h).map(|i| { let (x, y) = (i % w, i / w); if x > 100 { C(0.1, 0.2, 0.9) } else if (35..65).contains(&x) && (8..36).contains(&y) { C(0.8, 0.1, 0.1) } else { C(0.07, 0.07, 0.07) } }).collect();
        let screen = Screen { w, h, px };
        let main = main_color(&screen);
        assert!(main.0 > main.2 && main.0 > main.1 * 3.0, "the cover is what counts: {main:?}");
        let mut inp = Inputs { main, screen: std::sync::Arc::new(screen), calm: 0.125, ..Default::default() };
        let set = ModeCfg { vals: HashMap::from([("screen".to_string(), 1.0), ("feel".to_string(), 1.0)]), colors: vec!["#00ff00".into()] };
        assert_eq!(needs(def("eq").unwrap(), &set.vals), AUDIO | SCREEN | MIX);
        assert_eq!(needs(def("eq").unwrap(), &HashMap::new()), AUDIO);
        let mut p = Player::new(def("eq").unwrap(), set.vals.clone(), &set.colors, 1);
        let mut run = |p: &mut Player, loud: f32| {
            inp.audio.bands = [loud; 24];
            (0..180).for_each(|_| p.step(&lay, &inp, 1.0 / 60.0));
            p.out.clone()
        };
        let (quiet, loud) = (run(&mut p, 0.0), run(&mut p, 1.0));
        // The left side looks at the dark part and takes the cover's red; the right one is blue.
        assert!(loud[5].0 > 0.7 && loud[5].0 > loud[5].1 * 2.0 && loud[5].0 > loud[5].2 * 1.5, "{:?}", loud[5]);
        assert!(loud[66].2 > 0.7 && loud[66].2 > loud[66].0 * 2.0, "{:?}", loud[66]);
        assert!(quiet.iter().zip(&loud).all(|(q, l)| q.peak() < l.peak() * 0.15), "silence is dark");
        assert!(p.beat.len() == lay.n && p.beat.iter().all(|b| *b > 0.9));
        // Switched off, its own colors are back.
        p.tune(ModeCfg { vals: HashMap::from([("feel".to_string(), 1.0)]), colors: set.colors.clone() }, None);
        let own = run(&mut p, 1.0);
        assert!(p.beat.is_empty() && own.iter().all(|c| c.1 > 0.7 && c.1 > c.0 && c.1 > c.2));
        // A black screen stays black.
        assert_eq!(dye(BLACK, BLACK), BLACK);
    }

    /// The styles, with loud techno and at full sensitivity, where the user saw steady lights:
    /// every lamp has to swing with the kicks, and more so from style to style.
    #[test]
    fn loud_techno_moves_every_light() {
        use crate::audio::{tests::techno, Analyser};
        let lay = Layout::new(15, 41, 15, 0, true, 2.39);
        let (mut an, mut i, mut heard) = (Analyser::new(48000.0), 0usize, vec![]);
        for _ in 0..900 {
            for _ in 0..800 {
                let v = techno(i as f32 / 48000.0);
                an.push(v, v);
                i += 1;
            }
            an.analyse(1.0 / 60.0);
            heard.push(an.out.clone());
        }
        // The smallest swing of any lamp, from its dark moments to its bright ones.
        let swing = |feel: f32, heard: &[Audio]| {
            let vals = HashMap::from([("screen".to_string(), 1.0), ("sense".to_string(), 100.0), ("base".to_string(), 0.0), ("feel".to_string(), feel)]);
            let mut p = Player::new(def("eq").unwrap(), vals, &[], 1);
            let mut seen = vec![vec![]; lay.n];
            for (k, a) in heard.iter().enumerate() {
                p.step(&lay, &Inputs { audio: a.clone(), main: WHITE, calm: 0.125, ..Default::default() }, 1.0 / 60.0);
                if k > 400 {
                    seen.iter_mut().zip(&p.beat).for_each(|(s, b)| s.push(*b));
                }
            }
            seen.iter_mut().map(|s| { s.sort_by(f32::total_cmp); s[s.len() * 9 / 10] - s[s.len() / 10] }).fold(1.0, f32::min)
        };
        let all: Vec<f32> = (0..5).map(|f| swing(f as f32, &heard)).collect();
        assert!(all[1] < 0.2 && all[2] > 0.25 && all[3] > 0.45 && all[4] > 0.7, "{all:?}");
        assert!(all[1] < all[2] && all[2] < all[3] && all[3] < all[4], "{all:?}");
        // A song without a kick drum does not flash in any style.
        let (mut an, mut i, mut song) = (Analyser::new(48000.0), 0usize, vec![]);
        for _ in 0..900 {
            for _ in 0..800 {
                let t = i as f32 / 48000.0;
                let v = 0.2 * ((t * 330.0 * 6.283).sin() + (t * 494.0 * 6.283).sin()) * (0.7 + 0.3 * (t * 2.0).sin()) + 0.004 * (t * 60.0 * 6.283).sin() * (t * 9.0).sin();
                an.push(v, v);
                i += 1;
            }
            an.analyse(1.0 / 60.0);
            song.push(an.out.clone());
        }
        assert!(song[400..].iter().all(|a| a.punch < 0.25), "{:?}", song.iter().map(|a| a.punch).fold(0.0, f32::max));
    }

    /// Every mode, on odd strips, with every slider at both ends: no crash, no NaN, no nonsense values.
    fn survive(lay: Layout, part: usize) {
        for m in MODES.iter().skip(part).step_by(2) {
            for lay in [&lay] {
                for end in 0..3 {
                    let mut vals = HashMap::new();
                    for p in m.params {
                        let (lo, hi) = match p.kind {
                            Kind::Slider => (0.0, 100.0),
                            Kind::Toggle => (0.0, 1.0),
                            Kind::Range(a, b) => (a as f32, b as f32),
                            Kind::Choice(l) => (0.0, l.len() as f32 - 1.0),
                        };
                        vals.insert(p.key.to_string(), match end { 0 => lo, 1 => hi, _ => p.def });
                    }
                    let one = vec!["#ff0000".to_string()];
                    let mut pl = Player::new(m, vals, if end == 0 { &one } else { &[] }, 7);
                    for f in 0..900 {
                        let t = f as f64 / 60.0;
                        let mut inp = demo_inputs(t, &[]);
                        if f < 60 {
                            inp = Inputs::default(); // nothing captured yet
                        }
                        // A stutter now and then.
                        pl.step(lay, &inp, if f % 97 == 0 { 0.25 } else { 1.0 / 60.0 });
                        for c in &pl.out {
                            assert!(c.0.is_finite() && c.1.is_finite() && c.2.is_finite(), "{} gave {:?}", m.id, c);
                            assert!(c.0 >= -0.001 && c.1 >= -0.001 && c.2 >= -0.001, "{} negative {:?}", m.id, c);
                        }
                    }
                }
            }
        }
    }

    macro_rules! survive { ($($name:ident: $lay:expr, $part:expr;)*) => { $( #[test] fn $name() { survive($lay, $part) } )* } }
    survive! {
        extremes_users_strip_a: Layout::new(15, 41, 15, 0, true, 2.39), 0;
        extremes_users_strip_b: Layout::new(15, 41, 15, 0, true, 2.39), 1;
        extremes_four_sides_a: Layout::new(9, 16, 9, 16, false, 1.78), 0;
        extremes_four_sides_b: Layout::new(9, 16, 9, 16, false, 1.78), 1;
        extremes_three_lamps_a: Layout::new(0, 3, 0, 0, false, 1.0), 0;
        extremes_three_lamps_b: Layout::new(0, 3, 0, 0, false, 1.0), 1;
        extremes_one_lamp_a: Layout::new(1, 0, 0, 0, false, 1.0), 0;
        extremes_one_lamp_b: Layout::new(1, 0, 0, 0, false, 1.0), 1;
    }

    /// Each side shows what was chosen for it, and only that is asked for.
    #[test]
    fn gauges_on_both_sides() {
        let lay = Layout::new(15, 41, 15, 0, true, 2.39);
        let d = def("load").unwrap();
        let show = |left: f32, right: f32, fill: f32, temp: Option<f32>, gpu: Option<(f32, f32)>| {
            let vals = HashMap::from([("left".to_string(), left), ("right".to_string(), right), ("fill".to_string(), fill), ("base".to_string(), 0.0), ("heat".to_string(), 1.0 - fill)]);
            let mut p = Player::new(d, vals, &[], 1);
            for _ in 0..600 {
                let gpu = gpu.map(|(busy, temp)| Card { busy, temp, mhz: 0.0, vram: Some(0.75), gb: Some(12.0), vram_temp: None });
                p.step(&lay, &Inputs { cpu: 0.5, mem: 0.9, temp, gpu, ..Default::default() }, 1.0 / 60.0);
            }
            p.out
        };
        let lit = |o: &[C], r: std::ops::Range<usize>| o[r].iter().filter(|c| c.peak() > 0.3).count();
        // CPU half busy on the left, GPU almost idle on the right.
        let o = show(0.0, 3.0, 1.0, None, Some((0.1, 50.0)));
        assert!((16..=20).contains(&lit(&o, 0..35)) && lit(&o, 36..71) <= 5, "{} {}", lit(&o, 0..35), lit(&o, 36..71));
        // Whole sides: a hot GPU on the left is red, a cool CPU on the right green.
        let o = show(4.0, 1.0, 0.0, Some(40.0), Some((0.1, 85.0)));
        assert!(o[2].0 > 0.7 && o[2].1 < 0.2 && o[68].1 > 0.6 && o[68].0 < 0.2, "{:?} {:?}", o[2], o[68]);
        // Height from usage, color from heat.
        let o = show(5.0, 2.0, 1.0, Some(90.0), Some((1.0, 40.0)));
        assert!(lit(&o, 0..35) >= 34 && o[2].1 > 0.6 && o[2].0 < 0.2, "busy but cool: {:?}", o[2]);
        assert!((16..=20).contains(&lit(&o, 36..71)) && o[68].0 > 0.7 && o[68].1 < 0.2, "half busy but hot: {:?}", o[68]);
        // Video memory at three quarters, main memory nearly full.
        let o = show(7.0, 6.0, 1.0, None, Some((0.0, 40.0)));
        assert!((25..=28).contains(&lit(&o, 0..35)) && lit(&o, 36..71) >= 30, "{} {}", lit(&o, 0..35), lit(&o, 36..71));
        // Unknown is dim blue (and the gap at the top stays dark).
        let o = show(1.0, 4.0, 1.0, None, None);
        assert!(o.iter().all(|c| c.peak() == 0.0 || c.2 > c.1 && c.peak() < 0.3));
        let need = |l: f32, r: f32| needs(d, &HashMap::from([("left".to_string(), l), ("right".to_string(), r)]));
        assert_eq!(need(0.0, 6.0), LOAD);
        assert_eq!(need(1.0, 3.0), LOAD | HEAT | GPU);
        assert_eq!(needs(d, &HashMap::new()), LOAD | GPU);
    }

    /// What the user picked: blue and green. One solid color per side, whatever the values are.
    #[test]
    fn each_side_has_its_own_color() {
        let lay = Layout::new(15, 41, 15, 0, true, 2.39);
        let picked = ["#004cff".to_string(), "#2bff00".to_string()];
        for (cpu, vram, fill) in [(1.0, 1.0, 1.0), (0.2, 0.9, 1.0), (0.6, 0.1, 1.0), (0.5, 0.5, 0.0)] {
            let vals = HashMap::from([("right".to_string(), 7.0), ("fill".to_string(), fill)]);
            let mut p = Player::new(def("load").unwrap(), vals, &picked, 1);
            for _ in 0..600 {
                p.step(&lay, &Inputs { cpu, gpu: Some(Card { busy: 0.0, mhz: 0.0, temp: 50.0, vram: Some(vram), gb: Some(1.0), vram_temp: None }), ..Default::default() }, 1.0 / 60.0);
            }
            // Same hue everywhere on a side: only the brightness may differ.
            let hue = |c: &C| (hue_sat_val(*c).0 * 360.0).round();
            assert!(p.out[..34].iter().all(|c| (hue(c) - 222.0).abs() <= 1.0), "left {:?}", p.out[..34].iter().map(hue).collect::<Vec<_>>());
            assert!(p.out[37..].iter().all(|c| (hue(c) - 110.0).abs() <= 1.0), "right {:?}", p.out[37..].iter().map(hue).collect::<Vec<_>>());
            assert_eq!(p.out[35], BLACK);
        }
        // Older lists and the full one are understood too.
        let hex = |l: &[&str]| l.iter().map(|c| from_hex(c).unwrap()).collect::<Vec<_>>();
        assert_eq!(gauge_colors(&hex(&["#ff0000", "#00ff00", "#0000ff"])).2.len(), 3);
        let (a, b, s) = gauge_colors(&hex(&["#ff0000", "#00ff00", "#0000ff", "#ffffff", "#000000"]));
        assert_eq!((a.hex(), b.hex(), s.len()), ("#ff0000".into(), "#00ff00".into(), 3));
    }

    /// The user's own example: green at 40, red at 60.
    #[test]
    fn temperature_colors() {
        let lay = Layout::new(15, 41, 15, 0, true, 2.39);
        let show = |temp: Option<f32>, green: f32, red: f32| {
            let vals = HashMap::from([("green".to_string(), green), ("red".to_string(), red)]);
            let mut p = Player::new(def("temp").unwrap(), vals, &[], 1);
            for _ in 0..600 {
                p.step(&lay, &Inputs { temp, ..Default::default() }, 1.0 / 60.0);
            }
            p.out[35]
        };
        let (cool, mid, hot) = (show(Some(40.0), 40.0, 60.0), show(Some(50.0), 40.0, 60.0), show(Some(60.0), 40.0, 60.0));
        assert!(cool.1 > 0.8 && cool.0 < 0.1, "40 should be green: {cool:?}");
        assert!(mid.0 > 0.9 && mid.1 > 0.6, "50 should be yellow: {mid:?}");
        assert!(hot.0 > 0.9 && hot.1 < 0.2, "60 should be red: {hot:?}");
        assert_eq!(show(Some(25.0), 40.0, 60.0), cool);
        assert_eq!(show(Some(95.0), 40.0, 60.0), hot);
        // Other points move the colors with them, and nonsense points do no harm.
        assert!(show(Some(60.0), 60.0, 85.0).0 < 0.1);
        assert!(show(Some(60.0), 80.0, 50.0).0.is_finite());
        // Without a reading it is dim blue, never green.
        let none = show(None, 40.0, 60.0);
        assert!(none.2 > none.1 && none.peak() < 0.3);
    }

    #[test]
    fn ids_and_settings_are_sound() {
        for (i, m) in MODES.iter().enumerate() {
            assert!(MODES.iter().skip(i + 1).all(|o| o.id != m.id), "double id {}", m.id);
            for c in m.colors {
                assert!(from_hex(c).is_some());
            }
            for p in m.params {
                if let Kind::Range(a, b) = p.kind {
                    assert!(p.def >= a as f32 && p.def <= b as f32);
                }
            }
        }
    }

    /// Every mode has to light something and has to move (unless it is meant to stand still).
    #[test]
    fn modes_light_up_and_move() {
        let lay = Layout::new(15, 41, 15, 0, true, 2.39);
        let paint = vec![C(1.0, 0.5, 0.0); 71];
        for m in MODES.iter().filter(|m| !on_chip(m.id)) {
            let mut pl = Player::new(m, HashMap::new(), &[], 3);
            let (mut peak, mut moved, mut last) = (0.0f32, 0.0f32, vec![]);
            for f in 0..1200 {
                pl.step(&lay, &demo_inputs(f as f64 / 60.0, &paint), 1.0 / 60.0);
                peak = pl.out.iter().map(|c| c.peak()).fold(peak, f32::max);
                if f % 30 == 0 {
                    if !last.is_empty() {
                        moved += pl.out.iter().zip(&last).map(|(a, b): (&C, &C)| (a.luma() - b.luma()).abs() + (a.0 - b.0).abs()).sum::<f32>();
                    }
                    last = pl.out.clone();
                }
            }
            assert!(peak > 0.3, "{} stays dark ({peak})", m.id);
            if !["solid", "gradient", "paint"].contains(&m.id) {
                assert!(moved > 1.0, "{} does not move ({moved})", m.id);
            }
        }
    }
}
