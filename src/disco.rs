//! Disco on the cooler's screen: fog with laser beams behind it, in time with the music.
//!
//! A screen is not a lamp. When all of it changes its brightness at once, it looks broken, so
//! the fog only swells, and what flickers are the beams, which are thin.
use crate::color::*;
use crate::cooler::SIDE;
use crate::frost::GRID;
use crate::modes::Audio;
use crate::video::Img;

/// What the picture needs to know of the music, each 0..1.
#[derive(Clone, Copy, Default, Debug)]
pub struct Levels {
    /// the kick, for the wide beams
    pub hit: f32,
    /// the same, swelling softly, for the fog
    pub bass: f32,
    pub mid: f32,
    /// four ranges of treble, each with thin beams of its own
    pub high: [f32; 4],
}

/// Listens for it. Runs with the lights, sixty times a second, so that no short hat is missed.
#[derive(Default)]
pub struct Ears {
    hi: [f32; 5],
    lo: [f32; 5],
    swell: Swell,
    now: Levels,
}

/// Follows a value without ever jumping: two steps after each other, so it also starts softly.
#[derive(Clone, Copy, Default)]
pub struct Swell(f32, f32);
impl Swell {
    pub fn step(&mut self, to: f32, rise: f32, fall: f32, dt: f32) -> f32 {
        self.0 += (to - self.0) * follow(dt, if to > self.0 { rise } else { fall });
        self.1 += (self.0 - self.1) * follow(dt, if self.0 > self.1 { rise } else { fall });
        self.1
    }
}

impl Ears {
    /// `wild` 0..1: how strongly the beams answer. `gentle`: hard flashes are to be softened.
    pub fn step(&mut self, a: &Audio, wild: f32, gentle: bool, dt: f32) -> Levels {
        const RANGES: [(usize, usize); 5] = [(7, 14), (14, 17), (17, 19), (19, 21), (21, 24)];
        let mut out = [0.0f32; 5];
        for (k, (from, to)) in RANGES.into_iter().enumerate() {
            let b = a.bands[from..to].iter().cloned().fold(0.0, f32::max);
            // Against its own last seconds, as the lights do it: loud music is loud all the time.
            self.hi[k] = (self.hi[k] + (b - self.hi[k]) * follow(dt, 3.0)).max(b);
            self.lo[k] += (b - self.lo[k]) * follow(dt, if b < self.lo[k] { 0.08 } else { 2.0 });
            let level = ((b - self.lo[k]) / (self.hi[k] - self.lo[k]).max(0.2)).clamp(0.0, 1.0);
            out[k] = level.powf(1.4) * ease((self.hi[k] - 0.15) / 0.3);
        }
        let slow = if gentle { 3.0 } else { 1.0 };
        let glide = |now: &mut f32, to: f32, rise: f32, fall: f32| *now += (to - *now) * follow(dt, if to > *now { rise * slow } else { fall * slow });
        let hit = a.punch.powf(2.0).max(a.beat * ease(a.punch * 1.6));
        glide(&mut self.now.hit, hit, 0.025, 0.20);
        glide(&mut self.now.mid, out[0], 0.10, 0.30);
        for (now, to) in self.now.high.iter_mut().zip(&out[1..]) {
            glide(now, to * (0.45 + 0.55 * wild), 0.014, 0.11);
        }
        self.now.bass = self.swell.step(hit, 0.03 * slow, 0.12 * slow, dt);
        self.now
    }
}

struct Beam {
    /// where it comes from, its direction (0 = straight up, in turns to the right), how far it swings
    from: (f32, f32),
    angle: f32,
    swing: f32,
    /// swings a second when it is quiet
    speed: f32,
    width: f32,
    /// None: the bass; else one of the ranges of treble
    high: Option<usize>,
    /// where on the small picture of colors it takes its own
    color: (f32, f32),
}

const fn beam(from: (f32, f32), angle: f32, swing: f32, speed: f32, width: f32, high: Option<usize>, color: (f32, f32)) -> Beam {
    Beam { from, angle, swing, speed, width, high, color }
}

/// Two fans from below and two beams from above.
const BEAMS: [Beam; 8] = [
    beam((0.10, 1.10), 0.090, 0.035, 0.11, 0.0105, None, (0.1, 0.8)),
    beam((0.90, 1.10), -0.090, 0.035, 0.11, 0.0105, None, (0.9, 0.8)),
    beam((0.10, 1.10), 0.030, 0.030, 0.17, 0.0050, Some(0), (0.2, 0.4)),
    beam((0.90, 1.10), -0.030, 0.030, 0.17, 0.0050, Some(0), (0.8, 0.4)),
    beam((0.10, 1.10), 0.155, 0.030, 0.14, 0.0050, Some(1), (0.3, 0.6)),
    beam((0.90, 1.10), -0.155, 0.030, 0.14, 0.0050, Some(2), (0.7, 0.6)),
    beam((0.36, -0.12), 0.470, 0.075, 0.09, 0.0045, Some(3), (0.4, 0.1)),
    beam((0.64, -0.12), 0.530, 0.075, 0.13, 0.0045, Some(2), (0.6, 0.1)),
];

/// Cells of the fog each way. It is soft, so few are enough.
const FOG: usize = 72;

/// Curling fog, 0 (clear) to 1 (thick). Every layer is turned, or the squares the noise is made
/// of would show, and it is bent only gently, or soft clouds are squeezed into hard edges.
fn wisps(x: f64, y: f64, t: f64, seed: f64) -> f32 {
    // Two patterns across each other have no straight lines left.
    let round = |x: f64, y: f64| (noise(x * 0.88 - y * 0.48, x * 0.48 + y * 0.88) + noise(x * 0.60 + y * 0.80 + 51.0, y * 0.60 - x * 0.80 - 23.0)) * 0.5;
    let (bx, by) = (round(x * 0.7 + seed - t * 0.06, y * 0.7 + t * 0.05) as f64 - 0.5, round(x * 0.7 + t * 0.04, y * 0.7 + seed + 40.0) as f64 - 0.5);
    let (mut u, mut v) = (x + bx * 1.5 + t * 0.14, y + by * 1.5 - t * 0.09);
    let (mut sum, mut share) = (0.0f32, 0.5f32);
    for k in 0..4 {
        sum += round(u + seed, v - seed) * share;
        share *= 0.55;
        (u, v) = (u * 1.5 - v * 1.3 + 7.3, u * 1.3 + v * 1.5 - t * 0.05 * k as f64);
    }
    ease((sum / 1.01 - 0.33) / 0.36)
}

/// The picture and where everything in it is at the moment.
#[derive(Default)]
pub struct Disco {
    drift: f64,
    turn: [f32; BEAMS.len()],
    /// for every cell, how thick the fog is around the beams and how much drifts in front
    fog: Vec<(f32, f32)>,
    odd: bool,
}

fn light(c: C) -> C {
    C(c.0 * c.0, c.1 * c.1, c.2 * c.2)
}

/// A row of `n` cells read at `at` (0..1): the two cells and the share of the second.
fn cell(at: f32, n: usize) -> (usize, usize, f32) {
    let p = (at * n as f32 - 0.5).clamp(0.0, n as f32 - 1.0);
    (p as usize, (p as usize + 1).min(n - 1), p.fract())
}

impl Disco {
    /// The next picture. `colors`: `frost::GRID` colors each way, at full strength.
    pub fn draw(&mut self, colors: &[C], l: &Levels, dt: f32) -> Img {
        let n = SIDE;
        let look = |x: f32, y: f32| {
            if colors.len() != GRID * GRID {
                return C(0.35, 0.05, 0.9);
            }
            let ((a, b, s), (c, d, t)) = (cell(x, GRID), cell(y, GRID));
            let row = |r: usize| colors[r * GRID + a] * (1.0 - s) + colors[r * GRID + b] * s;
            row(c) * (1.0 - t) + row(d) * t
        };
        // Music stirs the fog and moves the beams; without it both only drift.
        let stir = 0.5 + 0.9 * l.mid + 0.6 * l.bass;
        self.drift += (dt * stir) as f64;
        for (at, b) in self.turn.iter_mut().zip(&BEAMS) {
            *at = (*at + dt * b.speed * stir).fract();
        }

        // ---- the fog: how thick it is, and the light in it
        let t = self.drift;
        let place = |k: usize| (((k % FOG) as f32 + 0.5) / FOG as f32, ((k / FOG) as f32 + 0.5) / FOG as f32);
        // It drifts so slowly that a new shape for every other picture is enough. That is half
        // the work of all this.
        self.odd = !self.odd;
        if self.odd || self.fog.is_empty() {
            self.fog = (0..FOG * FOG)
                .map(|k| {
                    let (x, y) = place(k);
                    (wisps(x as f64 * 2.9, y as f64 * 2.9, t, 3.0) * (0.6 + 0.4 * y), wisps(x as f64 * 2.2 + 20.0, y as f64 * 2.2, t * 1.5, 11.0))
                })
                .collect();
        }
        let mut fog = vec![(0.0f32, 0.0f32, BLACK); FOG * FOG];
        for (k, cell) in fog.iter_mut().enumerate() {
            let ((x, y), (thick, front)) = (place(k), self.fog[k]);
            // A glow behind it swells with the bass.
            let far = (x - 0.5).powi(2) + (y - 0.72).powi(2);
            let glow = 0.02 + 0.07 * l.mid + l.bass * l.bass * (0.22 + 1.5 * (-far * 6.0).exp());
            *cell = (thick, front, light(look(x, y)) * (glow * (0.08 + 0.92 * thick) * (1.0 - 0.35 * front) + 0.03 * front));
        }

        // ---- the beams as they stand now
        struct Ray { n: (f32, f32), at: f32, along: f32, thin: f32, wide: f32, core: C, haze: C }
        let rays: Vec<Ray> = BEAMS
            .iter()
            .zip(&self.turn)
            .map(|(b, turn)| {
                let a = (b.angle + b.swing * (turn * std::f32::consts::TAU).sin()) * std::f32::consts::TAU;
                let dir = (a.sin(), -a.cos());
                let normal = (-dir.1, dir.0);
                let power = match b.high {
                    None => 0.07 + 1.5 * l.hit,
                    Some(k) => 0.05 + 1.5 * l.high[k],
                };
                // Purer than the screen's own color, as a laser is. Only its heart is whitish.
                let col = light(look(b.color.0, b.color.1).vivid(0.35));
                let core = (col * 0.9 + WHITE * (0.10 * col.peak())) * (power * 1.9);
                Ray { n: normal, at: normal.0 * b.from.0 + normal.1 * b.from.1, along: dir.0 * b.from.0 + dir.1 * b.from.1, thin: 1.0 / b.width, wide: 1.0 / (0.022 + b.width * 5.0), core, haze: col * (power * 0.75) }
            })
            .collect();
        let dirs: Vec<(f32, f32)> = rays.iter().map(|r| (r.n.1, -r.n.0)).collect();

        let across: Vec<_> = (0..n).map(|x| cell((x as f32 + 0.5) / n as f32, FOG)).collect();
        let mut px = vec![0u8; n * n * 3];
        for y in 0..n {
            let fy = (y as f32 + 0.5) / n as f32;
            let (r0, r1, s) = cell(fy, FOG);
            for (x, (c0, c1, u)) in across.iter().enumerate() {
                let fx = (x as f32 + 0.5) / n as f32;
                let f = [fog[r0 * FOG + c0], fog[r0 * FOG + c1], fog[r1 * FOG + c0], fog[r1 * FOG + c1]];
                let k = [(1.0 - u) * (1.0 - s), u * (1.0 - s), (1.0 - u) * s, u * s];
                let thick = f[0].0 * k[0] + f[1].0 * k[1] + f[2].0 * k[2] + f[3].0 * k[3];
                let front = f[0].1 * k[0] + f[1].1 * k[1] + f[2].1 * k[2] + f[3].1 * k[3];
                let mut c = f[0].2 * k[0] + f[1].2 * k[1] + f[2].2 * k[2] + f[3].2 * k[3];
                // Fog in front swallows the beam itself and glows around it instead.
                let clear = (1.0 - front).powi(2) * 0.92 + 0.08;
                let around = 0.15 + 0.85 * thick + 0.5 * front;
                for (r, d) in rays.iter().zip(&dirs) {
                    let off = r.n.0 * fx + r.n.1 * fy - r.at;
                    let (thin, wide) = (off * r.thin, off * r.wide);
                    // Too far away to be seen.
                    if wide * wide > 32.0 {
                        continue;
                    }
                    let haze = 1.0 / (1.0 + wide * wide);
                    let way = (d.0 * fx + d.1 * fy - r.along).max(0.0);
                    let weaker = 1.0 / (1.0 + 0.7 * way);
                    let heart = 1.0 / (1.0 + thin * thin);
                    c += r.core * (heart * heart * clear * weaker) + r.haze * (haze * haze * around * weaker);
                }
                // Bright light runs into white softly instead of being cut off.
                let tone = |v: f32| (v * 1.7 / (1.0 + v * 0.95)).min(1.0).sqrt();
                px[(y * n + x) * 3..][..3].copy_from_slice(&C(tone(c.0), tone(c.1), tone(c.2)).bytes());
            }
        }
        Img { w: n, h: n, px }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::audio::{tests::techno, Analyser};

    fn mean(i: &Img) -> f32 {
        i.px.iter().map(|v| *v as f32).sum::<f32>() / i.px.len() as f32 / 255.0
    }

    /// With loud techno: beams flicker, the fog swells, and the picture as a whole never jumps,
    /// which is what made the first versions look broken.
    #[test]
    fn beams_flicker_and_the_screen_does_not() {
        let (mut an, mut ears, mut disco, mut i) = (Analyser::new(48000.0), Ears::default(), Disco::default(), 0usize);
        let colors = vec![C(0.3, 0.1, 1.0); GRID * GRID];
        let (mut all, mut top): (Vec<f32>, Vec<f32>) = (vec![], vec![]);
        let mut levels = Levels::default();
        for f in 0..600 {
            for _ in 0..800 {
                let v = techno(i as f32 / 48000.0);
                an.push(v, v);
                i += 1;
            }
            an.analyse(1.0 / 60.0);
            levels = ears.step(&an.out, 0.7, false, 1.0 / 60.0);
            // Every other one is drawn: a harder test than the forty a second of the real thing.
            if f > 300 && f % 2 == 0 {
                let img = disco.draw(&colors, &levels, 1.0 / 30.0);
                all.push(mean(&img));
                top.push(levels.high.iter().sum::<f32>());
            }
        }
        let jump = all.windows(2).map(|w| (w[0] - w[1]).abs()).fold(0.0, f32::max);
        let span = |v: &[f32]| v.iter().cloned().fold(0.0, f32::max) - v.iter().cloned().fold(9.0, f32::min);
        assert!(jump < 0.06 && span(&all) > 0.1, "jump {jump}, swell {}", span(&all));
        assert!(span(&top) > 0.6, "treble {}", span(&top));
        // Silence: still a picture, only calm and darker.
        let loud = all.iter().cloned().fold(0.0, f32::max);
        for _ in 0..300 {
            levels = ears.step(&Audio::default(), 0.7, false, 1.0 / 60.0);
        }
        let quiet = mean(&disco.draw(&colors, &levels, 0.025));
        assert!(quiet > 0.02 && quiet < loud * 0.7, "quiet {quiet}, loud {loud}");
        // Without colors yet there is a picture, too.
        assert_eq!(disco.draw(&[], &levels, 0.025).px.len(), SIDE * SIDE * 3);
    }

    /// The fog drifts, it does not hop, and the beams take the colors they are given.
    #[test]
    fn fog_drifts_in_the_colors_of_the_screen() {
        let colors: Vec<C> = (0..GRID * GRID).map(|k| if k % GRID < GRID / 2 { C(1.0, 0.1, 0.1) } else { C(0.1, 0.2, 1.0) }).collect();
        let (mut d, l) = (Disco::default(), Levels { hit: 0.6, bass: 0.6, mid: 0.5, high: [0.5; 4] });
        let (a, b) = (d.draw(&colors, &l, 0.025), d.draw(&colors, &l, 0.025));
        let apart = a.px.iter().zip(&b.px).map(|(a, b)| a.abs_diff(*b) as u64).sum::<u64>() as f32 / a.px.len() as f32;
        assert!(apart > 0.01 && apart < 6.0, "{apart}");
        // Nor has it any hard edge: without beams, places side by side are about alike.
        let calm = d.draw(&vec![C(0.5, 0.3, 1.0); GRID * GRID], &Levels { bass: 1.0, ..l }, 0.025);
        let edge = (0..SIDE * (SIDE - 1)).filter(|i| i % SIDE < 12).map(|i| calm.px[i * 3 + 2].abs_diff(calm.px[(i + SIDE) * 3 + 2])).max().unwrap();
        assert!(edge < 30, "{edge}");
        let side = |from: usize| (0..SIDE * SIDE).filter(|i| (from..from + 60).contains(&(i % SIDE))).fold((0u64, 0u64), |s, i| (s.0 + a.px[i * 3] as u64, s.1 + a.px[i * 3 + 2] as u64));
        let (l, r) = (side(0), side(SIDE - 60));
        assert!(l.0 > l.1 * 3 / 2 && r.1 > r.0 * 3 / 2, "left {l:?}, right {r:?}");
    }
}
