//! Animations for the cooler's screen, worked out pixel by pixel. Everything that moves does so
//! in whole turns per loop, so the last picture runs into the first without a seam.
use crate::color::{hsv, C};
use std::f32::consts::{PI, TAU};

pub struct Loop {
    pub id: &'static str,
    pub name: &'static str,
    pub secs: f32,
}

macro_rules! loops { ($($id:literal, $name:literal, $s:literal;)*) => { &[$(Loop { id: $id, name: $name, secs: $s }),*] } }
pub static LOOPS: &[Loop] = loops![
    "ivy", "Ivy & Butterflies", 8.0;
    "frost", "Ice Crystal", 8.0;
    "coolant", "Coolant", 8.0;
    "reactor", "Reactor", 6.0;
    "blackhole", "Black Hole", 6.0;
    "galaxy", "Galaxy", 10.0;
    "aurora", "Northern Lights", 10.0;
    "synth", "Neon Drive", 4.0;
    "tunnel", "Neon Tunnel", 4.0;
    "warp", "Hyperspace", 4.0;
    "liquid", "Liquid Silk", 10.0;
    "fire", "Fire", 5.0;
    "water", "Pool Light", 8.0;
    "ripples", "Ripples", 6.0;
    "lava", "Lava Lamp", 10.0;
    "code", "Code Rain", 8.0;
    "hex", "Hive", 6.0;
    "orbits", "Orbits", 8.0;
    "ridges", "Sound Mountains", 8.0;
    "kaleido", "Kaleidoscope", 10.0;
    "snow", "Snowfall", 8.0;
    "pulse", "Heartbeat", 4.0;
    "claude-spark", "Claude Thinking", 12.0;
    "claude-diver", "Claude the Diver", 8.0;
    "claude-coder", "Claude at Work", 8.0;
    "claude-surf", "Claude Surfs the Grid", 4.0;
    "claude-ivy", "Claude in the Ivy", 8.0;
];

type V = (f32, f32);

fn h1(n: f32) -> f32 {
    let mut x = (n.to_bits() as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15);
    x ^= x >> 31;
    x = x.wrapping_mul(0xBF58_476D_1CE4_E5B9);
    ((x >> 40) & 0xFF_FFFF) as f32 / 0x100_0000 as f32
}
fn h3(x: i32, y: i32, z: i32) -> f32 {
    let mut h = (x as u32).wrapping_mul(0x8DA6_B343) ^ (y as u32).wrapping_mul(0xD816_3841) ^ (z as u32).wrapping_mul(0xCB1A_B31F);
    h ^= h >> 13;
    h = h.wrapping_mul(0x5BD1_E995);
    h ^= h >> 15;
    (h & 0xFF_FFFF) as f32 / 0xFF_FFFF as f32
}
fn st(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}
fn step(a: f32, b: f32, x: f32) -> f32 {
    st((x - a) / (b - a))
}
fn fr(x: f32) -> f32 {
    x.rem_euclid(1.0)
}
/// Smooth noise 0..1 whose third direction repeats after `p` steps.
fn noise(x: f32, y: f32, z: f32, p: i32) -> f32 {
    let (xi, yi, zi) = (x.floor(), y.floor(), z.floor());
    let (a, b, c) = (st(x - xi), st(y - yi), st(z - zi));
    let (xi, yi, z0, z1) = (xi as i32, yi as i32, (zi as i32).rem_euclid(p), (zi as i32 + 1).rem_euclid(p));
    let l = |u: f32, v: f32, k: f32| u + (v - u) * k;
    let f = |z| l(l(h3(xi, yi, z), h3(xi + 1, yi, z), a), l(h3(xi, yi + 1, z), h3(xi + 1, yi + 1, z), a), b);
    l(f(z0), f(z1), c)
}
/// Several sizes of noise on top of each other. `t` runs 0..1 per loop.
fn fbm(x: f32, y: f32, t: f32, p: i32) -> f32 {
    let (mut v, mut k, mut s) = (0.0, 0.5, 1.0);
    for i in 0..4 {
        v += k * noise(x * s + i as f32 * 17.3, y * s - i as f32 * 9.1, t * p as f32 + i as f32 * 0.37, p);
        k *= 0.5;
        s *= 2.03;
    }
    v / 0.9375
}
fn rot((x, y): V, a: f32) -> V {
    let (s, c) = a.sin_cos();
    (x * c - y * s, x * s + y * c)
}
fn seg((x, y): V, a: V, b: V) -> f32 {
    let (px, py, bx, by) = (x - a.0, y - a.1, b.0 - a.0, b.1 - a.1);
    let k = ((px * bx + py * by) / (bx * bx + by * by).max(1e-6)).clamp(0.0, 1.0);
    (px - bx * k).hypot(py - by * k)
}
fn glow(d: f32, w: f32) -> f32 {
    w / (d.abs() + w * 0.35)
}
fn soft(d: f32, w: f32) -> f32 {
    (-(d / w) * (d / w)).exp()
}
fn c(r: f32, g: f32, b: f32) -> C {
    C(r, g, b)
}
fn blend(a: C, b: C, k: f32) -> C {
    a * (1.0 - k) + b * k
}
/// Colors in light: through several stops.
fn stops(s: &[C], t: f32) -> C {
    let x = t.clamp(0.0, 1.0) * (s.len() - 1) as f32;
    let i = (x as usize).min(s.len() - 2);
    blend(s[i], s[i + 1], x - i as f32)
}

/// Ivy leaf seen from its stem: below zero is inside.
fn leaf((x, y): V, size: f32) -> (f32, f32) {
    let (x, y) = (x / size, y / size - 0.42);
    let a = x.atan2(y); // 0 = tip
    let r = x.hypot(y);
    let lobes = (a * 2.5).cos().abs().powf(0.55);
    let edge = (0.27 + 0.33 * lobes) * (1.0 - 0.32 * (a.abs() / PI).powi(2)) * if a.abs() > 2.75 { 0.45 } else { 1.0 };
    let veins = [0.0f32, 1.25, -1.25, 2.4, -2.4].iter().map(|v| { let d = a - v; if d.cos() > 0.0 { (r * d.sin()).abs() } else { 9.0 } }).fold(9.0, f32::min);
    ((r - edge) * size, veins)
}

fn butterfly(p: V, at: V, turn: f32, flap: f32, size: f32, col: C) -> C {
    let (x, y) = rot((p.0 - at.0, p.1 - at.1), -turn);
    let open = 0.25 + 0.75 * flap;
    let (x, y) = (x / size, y / size);
    if x.hypot(y) > 2.2 {
        return c(0.0, 0.0, 0.0);
    }
    let ax = x.abs() / open;
    let e = |cx: f32, cy: f32, rx: f32, ry: f32, a: f32| { let (u, v) = rot((ax - cx, y - cy), a); (u / rx).hypot(v / ry) - 1.0 };
    let up = e(0.55, -0.34, 0.58, 0.34, 0.65);
    let down = e(0.42, 0.36, 0.40, 0.27, -0.75);
    let d = up.min(down);
    let body = (x / 0.07).hypot(y / 0.42) - 1.0;
    let wing = step(0.05, -0.08, d);
    let rim = step(-0.32, -0.05, d) * wing;
    let pattern = 0.75 + 0.25 * (ax * 14.0 + y * 5.0).sin();
    let lit = 0.55 + 0.45 * open;
    let mut o = blend(col, col * 0.18, rim * 0.85) * (wing * pattern * lit);
    o = blend(o, c(0.02, 0.03, 0.04), step(0.1, -0.1, body));
    o + col * (0.10 * (-d.max(0.0) * 3.2).exp())
}

const CLAY: C = C(0.78, 0.20, 0.09);

/// A small pixel fellow. Returns his color and whether he covers this spot.
/// `look`: where the eyes go (-1..1), `legs`: 0..1 walking, `arms`: how far each arm is raised (0..1).
fn buddy(p: V, at: V, size: f32, tilt: f32, blink: f32, look: V, legs: f32, arms: V) -> Option<C> {
    let (x, y) = rot((p.0 - at.0, p.1 - at.1), -tilt);
    // 14 wide, 11 high, the middle of the body at 0,0
    let (u, v) = (x / size * 7.0 + 7.0, y / size * 7.0 + 4.5);
    if !(-1.0..15.0).contains(&u) || !(-4.0..12.0).contains(&v) {
        return None;
    }
    let (i, j) = (u.floor(), v.floor());
    let shade = 1.10 - 0.055 * j;
    let body = (2.0..12.0).contains(&u) && (0.0..8.0).contains(&v);
    if body {
        for ex in [4.0f32, 9.0] {
            let (eu, ev) = (u - ex - look.0 * 0.6, v - 2.0 - look.1 * 0.5);
            let open = 2.0 * (1.0 - blink);
            if (0.0..1.0).contains(&eu) && (1.0 - open / 2.0 - 0.12..1.0 + open / 2.0).contains(&ev) {
                return Some(c(0.012, 0.008, 0.008));
            }
        }
        // Corners a little rounder.
        return Some(CLAY * shade);
    }
    for (side, up) in [(0.0f32, arms.0), (12.0, arms.1)] {
        let top = 4.0 - up * 4.5;
        if (side..side + 2.0).contains(&u) && (top..top + 2.0).contains(&v) {
            return Some(CLAY * (1.06 - 0.055 * (j + up * 4.0)));
        }
    }
    if (8.0..11.0).contains(&v) {
        for (k, lx) in [3.0f32, 5.0, 8.0, 10.0].into_iter().enumerate() {
            let lift = ((legs + k as f32 * 0.25) * TAU).sin().max(0.0) * 1.1;
            if (lx..lx + 1.0).contains(&u) && v < 10.0 - lift {
                return Some(CLAY * 0.62);
            }
        }
    }
    let _ = i;
    None
}

/// Opens and closes the eyes twice per loop.
fn blinks(t: f32) -> f32 {
    [0.18f32, 0.71, 0.74].iter().map(|b| soft((fr(t - b + 0.5) - 0.5) * 60.0, 0.7)).fold(0.0, f32::max)
}

/// A spark of uneven rays.
fn spark((x, y): V, size: f32, turn: f32, w: f32) -> f32 {
    let mut d = 9.0f32;
    for k in 0..12 {
        let k = k as f32;
        let an = turn + (k + 0.36 * (h1(k + 2.0) - 0.5)) * TAU / 12.0;
        // Each ray thinks in its turn.
        let beat = (0.5 + 0.5 * (w * 4.0 - k * TAU / 12.0).cos()).powi(3);
        let len = size * (0.70 + 0.20 * h1(k + 11.0) + 0.16 * beat);
        let (cs, sn) = (an.cos(), an.sin());
        let along = (x * cs + y * sn).clamp(0.0, len);
        let wide = size * (0.085 - 0.040 * along / len);
        d = d.min((x - cs * along).hypot(y - sn * along) - wide);
    }
    d
}

/// One pixel. x and y go from -1 to 1 (y down), t from 0 to 1. Colors are light, not screen values.
fn shade(id: &str, x: f32, y: f32, t: f32) -> C {
    let w = t * TAU;
    let r = x.hypot(y);
    let a = y.atan2(x);
    let p = (x, y);
    match id {
        "ivy" => {
            let mut o = blend(c(0.010, 0.035, 0.028), c(0.02, 0.085, 0.05), step(1.3, 0.0, r + 0.15 * noise(x * 2.0, y * 2.0, t * 4.0, 4)));
            for k in 0..9 {
                let k = k as f32;
                let (bx, by) = (h1(k + 0.3) * 1.8 - 0.9 + 0.06 * (w + k).sin(), h1(k + 7.7) * 1.8 - 0.9 + 0.06 * (w + k * 2.0).cos());
                o += c(0.35, 0.8, 0.45) * (0.05 * soft((x - bx).hypot(y - by), 0.10 + 0.08 * h1(k)) * (0.6 + 0.4 * (w + k * 1.7).sin()));
            }
            // Vines up both sides and over the top, with leaves left and right of the stem.
            for (s, off) in [(1.0f32, 0.0f32), (-1.0, 0.5)] {
                let q = (x * s, y);
                let path = |u: f32| -> V {
                    let sway = 0.018 * (w + u * 5.0 + off * 6.0).sin();
                    if u < 0.62 {
                        let v = u / 0.62;
                        (-0.84 + 0.07 * (v * 7.0 + off * 4.0).sin() + sway, 1.08 - v * 1.86)
                    } else {
                        let v = (u - 0.62) / 0.38;
                        (-0.84 + 0.07 * (7.0 + off * 4.0).sin() + v * (0.95 - off * 0.35) + sway, -0.78 - 0.10 * (v * PI).sin() + 0.06 * v)
                    }
                };
                let mut d = 9.0f32;
                for i in 0..24 {
                    d = d.min(seg(q, path(i as f32 / 24.0), path((i + 1) as f32 / 24.0)));
                }
                o = blend(o, c(0.10, 0.11, 0.04), step(0.017, 0.008, d));
                for i in 0..17 {
                    let u = (i as f32 + 0.5) / 17.0;
                    let (b, n) = (path(u), path((u + 0.02).min(1.0)));
                    let dir = (n.1 - b.1).atan2(n.0 - b.0);
                    let side = if i % 2 == 0 { 1.0 } else { -1.0 };
                    let k = i as f32 + off * 40.0;
                    let ang = dir + side * (1.15 + 0.35 * h1(k)) + 0.10 * (w + k * 1.9).sin();
                    let size = 0.25 + 0.11 * h1(k + 3.0);
                    let l = rot((q.0 - b.0, q.1 - b.1), PI / 2.0 - ang);
                    if l.0.hypot(l.1) > size * 1.2 {
                        continue;
                    }
                    let (d, vein) = leaf(l, size);
                    o = o * (1.0 - 0.45 * step(0.06, -0.01, d));
                    let m = step(0.008, -0.006, d);
                    if m > 0.0 {
                        let shine = 0.55 + 0.45 * (w + k * 2.3).sin() * 0.35 + 0.5 * (l.0 / size + 0.3);
                        let base = blend(c(0.015, 0.16, 0.035), c(0.10, 0.42, 0.07), h1(k + 9.0)) * shine.max(0.25);
                        let col = blend(base, c(0.32, 0.62, 0.24), step(0.035, 0.008, vein) * 0.75);
                        o = blend(o, col * (1.0 - 0.35 * step(-0.035, 0.0, d)), m);
                    }
                }
            }
            for (k, col, sz) in [(0.0f32, c(0.45, 0.85, 1.0), 0.23f32), (1.0, c(1.0, 0.55, 0.85), 0.17)] {
                let q = w + k * 2.6;
                let at = (0.46 * q.sin() + 0.12 * (3.0 * q).cos(), 0.18 + 0.36 * (2.0 * q + k).sin() * 0.8);
                let turn = 0.5 * (q.cos());
                let flap = ((w * 14.0 + k * 2.0).sin() * 0.5 + 0.5).powf(0.8);
                let b = butterfly(p, at, turn, flap, sz, col);
                let cover = (b.0 + b.1 + b.2).min(1.0);
                o = o * (1.0 - cover * 0.8) + b;
            }
            o
        }
        "frost" => {
            let q = rot(p, w / 6.0);
            let sx = PI / 3.0;
            let an = (q.1.atan2(q.0)).rem_euclid(sx) - sx / 2.0;
            let f = (r * an.cos(), (r * an.sin()).abs());
            let mut d = seg(f, (0.0, 0.0), (0.80, 0.0));
            for (at, len) in [(0.22f32, 0.16f32), (0.38, 0.25), (0.54, 0.20), (0.68, 0.11)] {
                let l = len * (1.0 + 0.10 * (w + at * 9.0).sin());
                d = d.min(seg(f, (at, 0.0), (at + l * 0.55, l * 0.84)));
            }
            d = d.min((f.0 - 0.13).abs().max(f.1 - 0.075));
            let wave = 0.55 + 0.45 * (w * 2.0 - r * 7.0).sin();
            let ice = stops(&[c(0.05, 0.25, 0.75), c(0.25, 0.75, 1.0), c(0.95, 1.0, 1.0)], step(0.03, 0.0, d) * (0.45 + 0.55 * wave));
            let mut o = c(0.004, 0.014, 0.045) * (1.6 - r) + ice * (glow(d, 0.007) * 0.42 * step(1.1, 0.4, r));
            for k in 0..46 {
                let k = k as f32;
                let (sx, sy) = (h1(k) * 2.2 - 1.1 + 0.05 * (w + k).sin(), fr(h1(k + 50.0) + t * (1.0 + (k % 2.0))) * 2.3 - 1.15);
                o += c(0.6, 0.85, 1.0) * (soft((x - sx).hypot(y - sy), 0.008 + 0.014 * h1(k + 9.0)) * 0.6);
            }
            o
        }
        "coolant" => {
            // Bright liquid with light in it, bubbles on their way up.
            let n = fbm(x * 1.6 + 0.25 * w.sin(), y * 1.6 + 0.25 * w.cos(), t, 4);
            let m = fbm(x * 2.4 + n * 2.2, y * 2.4 - n * 1.6, t, 4);
            let mut o = stops(&[c(0.0, 0.02, 0.07), c(0.0, 0.16, 0.38), c(0.0, 0.55, 0.75), c(0.45, 1.0, 0.95)], (m * 1.7 - 0.42) * (0.75 + 0.35 * -y));
            for k in 0..26 {
                let k = k as f32;
                let s = 0.022 + 0.055 * h1(k + 2.0).powi(2);
                let turns = if s > 0.045 { 1.0 } else { 2.0 };
                let by = 1.2 - fr(h1(k + 30.0) + t * turns) * 2.4;
                let bx = h1(k) * 2.0 - 1.0 + 0.05 * (w * 2.0 + k * 3.0 + by * 3.0).sin();
                let d = (x - bx).hypot(y - by) / s;
                if d < 1.6 {
                    let rim = soft(d - 0.88, 0.14);
                    let spot = soft(((x - bx) / s + 0.35).hypot((y - by) / s + 0.38), 0.2);
                    o = o * (1.0 - 0.18 * step(1.0, 0.8, d)) + c(0.55, 1.0, 1.0) * (rim * 0.55 + spot);
                }
            }
            o
        }
        "reactor" => {
            let mut o = c(0.0, 0.008, 0.02);
            let blue = c(0.12, 0.62, 1.0);
            let breath = 0.75 + 0.25 * (w * 2.0).sin();
            o += c(0.55, 0.9, 1.0) * (soft(r, 0.13) * 1.6 * breath) + blue * (soft(r, 0.34) * 0.5 * breath);
            let arc = |rad: f32, wd: f32, n: f32, fill: f32, turn: f32| {
                let q = fr((a + turn) / TAU * n);
                let gap = ((q - 0.5).abs() - fill / 2.0) * TAU / n * rad;
                let d = ((r - rad).abs() - wd).max(gap);
                step(0.006, -0.006, d) + 0.30 * (-d.max(0.0) * 26.0).exp()
            };
            o += blue * (arc(0.30, 0.018, 3.0, 0.72, w) * 0.9);
            o += c(0.7, 0.95, 1.0) * (arc(0.41, 0.030, 24.0, 0.45, -w * 2.0 / 24.0 * 4.0) * 0.55);
            o += blue * (arc(0.55, 0.045, 10.0, 0.80, w * 3.0 / 10.0) * (0.35 + 0.65 * step(0.3, 1.0, ((a * 1.0 - w).cos() + 1.0) / 2.0)));
            o += c(1.0, 0.42, 0.10) * (arc(0.68, 0.010, 2.0, 0.55, -w) * 0.9);
            o += blue * (arc(0.80, 0.022, 60.0, 0.4, w * 6.0 / 60.0) * (0.22 + 0.78 * step(0.6, 1.0, ((a + w).cos() + 1.0) / 2.0)));
            o += blue * (arc(0.92, 0.006, 1.0, 1.0, 0.0) * 0.5);
            o
        }
        "blackhole" => {
            let q = rot(p, -0.32);
            // The disk seen from slightly above, and its far side bent up over the hole.
            let mut o = c(0.0, 0.0, 0.004);
            for k in 0..90 {
                let k = k as f32;
                let s = (h1(k) * 2.0 - 1.0, h1(k + 99.0) * 2.0 - 1.0);
                o += c(0.8, 0.85, 1.0) * (soft((x - s.0).hypot(y - s.1), 0.006) * h1(k + 5.0) * (0.6 + 0.4 * (w + k).sin()));
            }
            let disk = |u: f32, v: f32, lean: f32| {
                let e = u.hypot(v / lean);
                let an = (v / lean).atan2(u);
                let inn = step(0.36, 0.44, e) * step(1.02, 0.55, e);
                let sw = an + 3.2 / e.max(0.2);
                let n = 0.45 + 0.55 * noise(sw.cos() * 2.4 + 5.0, sw.sin() * 2.4 + 9.0 + e * 7.0, 0.0, 1);
                let turn = ((an * 2.0 + w * 2.0 + 6.0 / e.max(0.2)).sin() * 0.5 + 0.5) * 0.45 + 0.55;
                let side = 1.0 - 0.62 * (u / e.max(0.05));
                stops(&[c(0.35, 0.05, 0.01), c(1.0, 0.35, 0.05), c(1.0, 0.75, 0.35), c(1.0, 0.97, 0.9)], (1.05 - e) * 1.55) * (inn * n * turn * side * 1.9)
            };
            let ring = (q.0).hypot(q.1);
            o += disk(q.0 * 1.02, q.1 - 0.02, 0.98) * (step(0.62, 0.30, ring) * 0.55);
            o += c(1.0, 0.72, 0.42) * (glow(ring - 0.335, 0.006) * 0.28);
            o = o * step(0.300, 0.325, ring);
            if q.1 > -0.02 || ring > 0.33 {
                o += disk(q.0, q.1, 0.20);
            }
            o
        }
        "galaxy" => {
            let q = (x, y * 1.35 + x * 0.25);
            let e = q.0.hypot(q.1);
            // Two arms: half a turn already looks like the start again.
            let an = q.1.atan2(q.0) - w / 2.0;
            let arm = ((an * 2.0 + 5.6 * (e + 0.05).ln()).cos() * 0.5 + 0.5).powf(1.8);
            let tw = (an.cos() * e, an.sin() * e);
            let dust = noise(tw.0 * 7.0 + 40.0, tw.1 * 7.0 + 40.0, 0.0, 1) * 0.5 + noise(-tw.0 * 7.0 + 40.0, -tw.1 * 7.0 + 40.0, 0.0, 1) * 0.5;
            let fall = (-e * 2.5).exp();
            let mut o = stops(&[c(0.10, 0.10, 0.45), c(0.45, 0.25, 0.95), c(1.0, 0.55, 0.65), c(1.0, 0.92, 0.75)], (fall * 1.7).min(1.0)) * (fall * (0.25 + 1.7 * arm) * (0.55 + 0.9 * dust) * 1.3);
            o += c(1.0, 0.88, 0.68) * (soft(e, 0.13) * 1.3);
            for k in 0..150 {
                let k = k as f32;
                // Every star has a twin on the other side, so half a turn closes the loop.
                let (sr, sa) = (0.08 + 0.95 * h1(k).sqrt(), h1(k + 200.0) * TAU + w / 2.0);
                let on = 0.35 + 0.65 * h1(k + 31.0);
                for f in [0.0, PI] {
                    let s = (sr * (sa + f).cos(), sr * (sa + f).sin());
                    o += blend(c(0.65, 0.8, 1.0), c(1.0, 0.75, 0.6), h1(k + 77.0)) * (soft((q.0 - s.0).hypot(q.1 - s.1), 0.008) * on);
                }
            }
            o
        }
        "aurora" => {
            let up = (0.62 - y) / 1.6;
            let mut o = blend(c(0.004, 0.010, 0.035), c(0.0, 0.03, 0.06), 1.0 - up);
            for k in 0..70 {
                let k = k as f32;
                o += c(0.8, 0.9, 1.0) * (soft((x - (h1(k) * 2.0 - 1.0)).hypot(y - (h1(k + 9.0) * 1.7 - 1.0)), 0.006) * (0.35 + 0.35 * (w * 2.0 + k).sin()));
            }
            for k in 0..3 {
                let k = k as f32;
                let line = 0.28 - 0.26 * k + 0.17 * (x * 2.1 + w + k * 2.0).sin() + 0.10 * (noise(x * 2.0 + k * 9.0, k, t * 6.0, 6) - 0.5);
                let d = line - y; // how far above the lower edge
                let rays = 0.45 + 0.75 * noise(x * 13.0 + 1.6 * (w + k).sin(), k * 5.0, t * 6.0, 6);
                let v = step(-0.03, 0.03, d) * (-d.max(0.0) * (2.5 + k)).exp() * rays;
                o += stops(&[c(0.05, 1.0, 0.45), c(0.05, 0.75, 0.75), c(0.55, 0.15, 0.95)], d * 1.3) * (v * (0.9 - 0.22 * k));
            }
            // Hills in front.
            let hill = 0.70 + 0.10 * (x * 3.0 + 1.0).sin() + 0.04 * (x * 9.0).sin();
            blend(o, c(0.002, 0.006, 0.010), step(-0.01, 0.01, y - hill))
        }
        "synth" => {
            let hor = 0.12;
            if y < hor {
                let mut o = stops(&[c(0.45, 0.06, 0.36), c(0.13, 0.02, 0.24), c(0.02, 0.005, 0.07)], (hor - y) * 1.15);
                for k in 0..45 {
                    let k = k as f32;
                    o += c(1.0, 0.9, 1.0) * (soft((x - (h1(k) * 2.0 - 1.0)).hypot(y - (h1(k + 9.0) * 0.9 - 1.0)), 0.006) * (0.4 + 0.3 * (w + k).sin()));
                }
                let (sx, sy) = (x, y + 0.22);
                let d = sx.hypot(sy);
                let cut = fr((sy + 0.02) * 9.0 - t * 1.0);
                let bars = if sy > -0.05 { step(0.0, 0.05, cut - (sy + 0.05) * 1.25) } else { 1.0 };
                let sun = stops(&[c(1.0, 0.85, 0.20), c(1.0, 0.32, 0.25), c(1.0, 0.05, 0.50)], sy * 1.1 + 0.5);
                o = blend(o, sun, step(0.475, 0.465, d) * bars) + c(1.0, 0.18, 0.45) * (0.26 * (-(d - 0.47).max(0.0) * 4.5).exp());
                // Mountains
                let m = hor - 0.02 - 0.23 * step(0.42, 1.0, x.abs()) * (0.45 + 0.9 * noise(x * 6.0 + 3.0, 2.0, 0.0, 1));
                if y > m {
                    o = c(0.022, 0.004, 0.055) + c(0.0, 0.8, 1.0) * (0.5 * soft(y - m, 0.012));
                }
                o
            } else {
                let z = 0.30 / (y - hor + 0.012);
                let gx = (x * z * 2.1 + 0.5).rem_euclid(1.0) - 0.5;
                let gz = fr(z * 1.1 + t * 4.0) - 0.5;
                let (wx, wz) = (0.018 * z + 0.012, 0.030 * z + 0.012);
                let l = soft(gx, wx).max(soft(gz.abs() - 0.5, wz));
                let far = (-z * 0.13).exp();
                c(0.03, 0.004, 0.07) + c(1.0, 0.10, 0.85) * (l * far * 1.1) + c(1.0, 0.25, 0.5) * (0.35 * (-(y - hor) * 9.0).exp())
            }
        }
        "tunnel" => {
            let six = |a: f32| { let s = PI / 3.0; let q = a.rem_euclid(s) - s / 2.0; q.cos() };
            let bend = (x - 0.16 * w.cos(), y - 0.16 * w.sin());
            let (rr, aa) = (bend.0.hypot(bend.1), bend.1.atan2(bend.0));
            let d = rr * six(aa + w / 6.0);
            let z = 0.45 / d.max(0.012);
            let k = z * 1.5 + t * 6.0;
            let ring = soft((fr(k) - 0.5).abs() - 0.5, 0.10 + 0.02 * z);
            let id = k.floor().rem_euclid(6.0);
            let fog = (-z * 0.20).exp();
            let col = hsv(0.50 + 0.42 * (id / 6.0), 0.95, 1.0);
            let edge = { let s = PI / 3.0; let q = (aa + w / 6.0).rem_euclid(s); soft(q.min(s - q) * rr, 0.012) };
            col * (ring * fog * 1.2) + c(0.25, 0.35, 1.0) * (edge * fog * 0.35) + c(0.55, 0.8, 1.0) * (soft(rr, 0.09) * 0.5)
        }
        "warp" => {
            let mut o = c(0.0, 0.002, 0.012) + c(0.10, 0.25, 0.8) * (soft(r, 0.30) * 0.35);
            for k in 0..130 {
                let k = k as f32;
                let (an, lane) = (h1(k) * TAU, 0.05 + 0.5 * h1(k + 40.0));
                let turns = 1.0 + (k % 3.0);
                let z = 1.02 - fr(h1(k + 80.0) + t * turns);
                let (n, f) = (lane / z, lane / (z + 0.10));
                let (cs, sn) = (an.cos(), an.sin());
                let d = seg(p, (cs * f, sn * f), (cs * n, sn * n));
                let v = soft(d, 0.004 + 0.007 * n) * step(1.0, 0.6, z);
                o += blend(c(0.45, 0.65, 1.0), c(1.0, 0.95, 0.95), h1(k + 3.0)) * v;
            }
            o
        }
        "liquid" => {
            let (mut u, mut v) = (x * 1.35, y * 1.35);
            for i in 1..6 {
                let k = i as f32;
                let (nu, nv) = (u + 0.62 / k * (k * v * 1.4 + w + k * 1.3).sin(), v + 0.62 / k * (k * u * 1.4 - w + k * 2.1).cos());
                (u, v) = (nu, nv);
            }
            let s = 0.5 + 0.5 * (u * 1.3 + v).sin();
            let shine = (0.5 + 0.5 * (u * 2.6 - v * 2.0).sin()).powi(6);
            stops(&[c(0.02, 0.0, 0.10), c(0.22, 0.0, 0.55), c(0.95, 0.05, 0.45), c(1.0, 0.45, 0.12), c(0.02, 0.0, 0.10)], s) + c(1.0, 0.8, 0.95) * (shine * 0.35)
        }
        "fire" => {
            // Twice up per loop through noise that repeats, so it closes.
            let up = 1.0 - (y + 1.0) / 2.0;
            let lean = 0.10 * (y * 3.0 + w * 2.0).sin() * up;
            let n = |s: f32, q: f32, rise: f32| { let yy = y * s * 0.62 + t * rise; let f = |o: f32| noise((x + lean) * s + q, yy + o, t * 4.0, 4); let k = st(t); (f(0.0) * (1.0 - k) + f(-rise) * k - 0.5) / ((1.0 - k).powi(2) + k * k).sqrt() + 0.5 };
            let v = n(3.4, 3.0, 5.0) * 0.44 + n(7.3, 11.0, 9.0) * 0.28 + n(14.7, 23.0, 14.0) * 0.17 + n(29.0, 41.0, 22.0) * 0.11;
            let shape = 1.10 - up * 1.45 - 0.60 * x * x * (0.5 + up);
            let q = (v * 2.1 - 0.98 + shape).clamp(0.0, 1.35);
            stops(&[c(0.0, 0.0, 0.0), c(0.28, 0.012, 0.0), c(0.95, 0.10, 0.0), c(1.0, 0.45, 0.03), c(1.0, 0.9, 0.45)], q / 1.35)
        }
        "water" => {
            // Light through moving water gathers in thin bright lines.
            let (px, py) = (x * 3.0 - 250.0, y * 3.0 - 250.0);
            let (mut u, mut v) = (px, py);
            let nz = |v: f32| if v.abs() < 1e-4 { 1e-4 } else { v };
            let mut k = 1.0f32;
            for (turns, off) in [(-1.0f32, 0.4f32), (1.0, 2.1), (-1.0, 3.7), (2.0, 5.2), (1.0, 1.3)] {
                let q = w * turns + off;
                (u, v) = (px + (q - u).cos() + (q + v).sin(), py + (q - v).sin() + (q + u).cos());
                let (a0, b0) = (px * 0.005 / nz((u + q).sin()), py * 0.005 / nz((v + q).cos()));
                k += 1.0 / a0.hypot(b0);
            }
            let k = (1.17 - (k / 5.0).powf(1.4)).abs().powi(8).min(2.5);
            c(0.0, 0.085, 0.20) * (1.15 - 0.35 * y) + c(0.30, 0.90, 1.0) * k
        }
        "ripples" => {
            let mut hgt = 0.0f32;
            for k in 0..7 {
                let kf = k as f32;
                let at = (h1(kf) * 1.5 - 0.75, h1(kf + 5.0) * 1.5 - 0.75);
                let age = fr(t + kf / 7.0);
                let d = (x - at.0).hypot(y - at.1);
                let f = age * 1.7;
                hgt += ((d - f) * 34.0).sin() * soft(d - f, 0.14) * (1.0 - age).powi(2) * step(0.0, 0.04, age);
            }
            let n = fbm(x * 1.2, y * 1.2, t, 3);
            let base = blend(c(0.0, 0.015, 0.05), c(0.02, 0.12, 0.22), n);
            base + c(0.35, 0.8, 1.0) * (hgt.max(0.0) * 0.9) + c(0.05, 0.2, 0.5) * (-hgt).max(0.0) * 0.5
        }
        "lava" => {
            let mut f = 0.0f32;
            for k in 0..9 {
                let k = k as f32;
                let (bx, by) = (0.62 * (h1(k) * 2.0 - 1.0) + 0.14 * (w + k * 2.0).sin(), 0.95 * (w * if h1(k + 4.0) > 0.35 { 1.0 } else { 2.0 } + k * 1.7).sin());
                let s = 0.085 + 0.12 * h1(k + 8.0);
                f += s * s / ((x - bx).powi(2) + (y - by).powi(2) * 0.8 + 0.002);
            }
            f += 0.050 / (1.10 - y).max(0.03) + 0.022 / (1.10 + y).max(0.03);
            let m = step(0.92, 1.12, f);
            let col = stops(&[c(1.0, 0.65, 0.08), c(1.0, 0.18, 0.05), c(0.85, 0.02, 0.28)], (1.0 - y) / 2.0);
            let bg = stops(&[c(0.16, 0.01, 0.16), c(0.05, 0.0, 0.12)], (1.0 - y) / 2.0) + col * (0.10 * f.min(1.5));
            blend(bg, col * (0.55 + 0.45 * step(1.0, 2.6, f)), m) + c(1.0, 0.8, 0.5) * (0.20 * soft(f - 1.15, 0.10))
        }
        "code" => {
            let n = 20.0;
            let (cx, cy) = (((x + 1.0) / 2.0 * n).floor(), ((y + 1.0) / 2.0 * n).floor());
            let (u, v) = (fr((x + 1.0) / 2.0 * n), fr((y + 1.0) / 2.0 * n));
            let mut o = c(0.0, 0.010, 0.004);
            let turns = 1.0 + (h1(cx + 3.0) * 3.0).floor();
            let head = fr(h1(cx) + t * turns) * 30.0;
            let back = (head - cy).rem_euclid(30.0);
            let tail = 8.0 + 11.0 * h1(cx + 9.0);
            if back < tail {
                // A sign is a random 5 x 6 pattern, mirrored so it looks like writing. It changes now and then.
                let when = (t * 16.0 + h1(cx * 31.0 + cy) * 16.0).floor() % 16.0;
                let g = if h1(cx * 7.0 + cy * 13.0) > 0.7 { when } else { 0.0 };
                let (gx, gy) = (((u - 0.12) / 0.76 * 5.0).floor(), ((v - 0.08) / 0.84 * 6.0).floor());
                if (0.0..5.0).contains(&gx) && (0.0..6.0).contains(&gy) {
                    let mx = if gx > 2.0 { 4.0 - gx } else { gx };
                    if h1(cx * 91.0 + cy * 17.0 + g * 5.0 + mx * 3.3 + gy * 7.7) > 0.46 {
                        let k = (1.0 - back / tail).powf(1.3);
                        o += if back < 1.0 { c(0.75, 1.0, 0.85) } else { c(0.03, 0.95, 0.25) * k };
                    }
                }
                o += c(0.0, 0.10, 0.03) * (1.0 - back / tail);
            }
            o
        }
        "hex" => {
            let s = 5.2;
            let (qx, qy) = (x * s, y * s);
            let (rx, ry) = (1.0f32, 3f32.sqrt());
            let a1 = (qx.rem_euclid(rx) - rx / 2.0, qy.rem_euclid(ry) - ry / 2.0);
            let a2 = ((qx - rx / 2.0).rem_euclid(rx) - rx / 2.0, (qy - ry / 2.0).rem_euclid(ry) - ry / 2.0);
            let g = if a1.0.hypot(a1.1) < a2.0.hypot(a2.1) { a1 } else { a2 };
            let id = ((qx - g.0) / s, (qy - g.1) / s);
            let d = 0.5 - g.0.abs().max(g.0.abs() * 0.5 + g.1.abs() * ry / 2.0);
            let far = id.0.hypot(id.1);
            let k = h1((id.0 * 50.0).round() + (id.1 * 50.0).round() * 91.0);
            let wave = (0.5 + 0.5 * (w * 2.0 - far * 5.0).sin()).powi(3);
            let own = (0.5 + 0.5 * (w * (1.0 + (k * 3.0).floor()) + k * TAU).sin()).powi(4);
            let col = stops(&[c(0.0, 0.55, 0.9), c(0.35, 0.15, 1.0), c(1.0, 0.1, 0.65)], far * 0.8);
            c(0.004, 0.006, 0.018) + col * (step(0.03, 0.10, d) * (0.05 + 0.75 * wave + 0.35 * own)) + col * (soft(d, 0.035) * (0.18 + 0.9 * wave))
        }
        "orbits" => {
            let mut o = c(0.006, 0.004, 0.02) + c(0.10, 0.04, 0.25) * soft(r, 0.6);
            o += c(1.0, 0.85, 0.6) * (soft(r, 0.07) * 1.5) + c(1.0, 0.45, 0.2) * (soft(r, 0.17) * 0.6);
            for k in 0..6 {
                let kf = k as f32;
                let q = rot(p, kf * PI / 6.0 + 0.2);
                let (rx, ry) = (0.88 - 0.05 * (kf % 3.0), 0.30 + 0.03 * kf);
                let col = hsv(0.52 + kf * 0.085, 0.85, 1.0);
                let e = ((q.0 / rx).hypot(q.1 / ry) - 1.0) * rx.min(ry);
                o += col * (soft(e, 0.008) * 0.10);
                let dir = if k % 2 == 0 { 1.0 } else { -1.0 };
                let turns = 1.0 + (k % 3) as f32;
                for s in 0..26 {
                    let sf = s as f32;
                    let an = dir * (w * turns - sf * 0.045) + kf * 1.3;
                    let d = (q.0 - rx * an.cos()).hypot(q.1 - ry * an.sin());
                    let v = (1.0 - sf / 26.0).powi(2);
                    o += col * (soft(d, 0.012 + 0.016 * v) * v * if s == 0 { 1.4 } else { 0.42 });
                }
            }
            o
        }
        "ridges" => {
            let mut o = c(0.003, 0.003, 0.010);
            // From the back to the front; each line hides what is behind it.
            for k in 0..17 {
                let kf = k as f32;
                let base = -0.62 + kf * 0.088;
                let env = (-(x * 1.75).powi(2) * 1.6).exp();
                let h = env * (0.05 + 0.52 * fbm(x * 4.6 + kf * 3.1, kf * 1.7, t, 5).powi(2) * (0.8 + 0.5 * (w + kf * 0.6).sin()));
                let d = y - (base - h);
                if d > 0.0 {
                    o = c(0.003, 0.003, 0.010);
                }
                let col = stops(&[c(0.30, 0.55, 1.0), c(0.85, 0.35, 1.0), c(1.0, 0.45, 0.45)], kf / 16.0);
                if x.abs() < 0.86 {
                    o += col * (soft(d, 0.0085) * (0.55 + 2.2 * h));
                }
            }
            o
        }
        "kaleido" => {
            let s = PI / 4.0;
            let an = ((a + w / 8.0).rem_euclid(s) - s / 2.0).abs();
            let (u, v) = (r * an.cos(), r * an.sin());
            let q = (u * 3.2 + 0.7 * w.cos(), v * 3.2 + 0.7 * w.sin());
            let n = fbm(q.0, q.1, t, 4);
            let m = (n * 9.0 + w).sin() * 0.5 + 0.5;
            let l = soft((u * 9.0 + n * 5.0 - w).sin(), 0.22);
            hsv(0.55 + 0.35 * n + 0.10 * (w + r * 3.0).sin(), 0.85, 1.0) * (0.10 + 0.75 * m * m) + c(1.0, 0.85, 0.6) * (l * 0.55 * step(1.3, 0.2, r))
        }
        "snow" => {
            let mut o = blend(c(0.010, 0.022, 0.065), c(0.06, 0.11, 0.20), (y + 1.0) / 2.0);
            for (k, (sc, turns, br)) in [(9.0f32, 1.0f32, 0.35f32), (6.0, 1.0, 0.6), (3.6, 1.0, 1.0)].into_iter().enumerate() {
                let kf = k as f32;
                // One cell further down per loop times the number of rows, so it lands on itself.
                let rows = (sc * 0.75).round();
                let yy = y * sc / 2.0 - t * rows * turns;
                let xx = x * sc / 2.0 + 0.12 * (w + y * 2.0 + kf * 2.0).sin();
                for dy in -1..=1 {
                    for dx in -1..=1 {
                        let (ix, iy) = (xx.floor() + dx as f32, yy.floor() + dy as f32);
                        let key = ix * 13.7 + iy.rem_euclid(rows) * 57.3 + kf * 101.0;
                        let f = (ix + 0.2 + 0.6 * h1(key), iy + 0.2 + 0.6 * h1(key + 1.5));
                        let d = (xx - f.0).hypot(yy - f.1);
                        o += c(0.85, 0.93, 1.0) * (soft(d, 0.05 + 0.06 * h1(key + 4.0)) * br);
                    }
                }
            }
            let hill = 0.80 + 0.06 * (x * 2.6 + 0.8).sin();
            blend(o, c(0.42, 0.55, 0.75) * (1.15 - 0.5 * (y - 0.8)), step(-0.012, 0.012, y - hill))
        }
        "pulse" => {
            // The beam crosses the screen once per loop and draws two beats.
            let u = (x + 1.0) / 2.0;
            let curve = |u: f32| {
                let q = fr(u * 2.0) - 0.5;
                -(0.07 * soft(q + 0.20, 0.045) - 0.11 * soft(q + 0.045, 0.014) + 0.72 * soft(q, 0.017) - 0.22 * soft(q - 0.045, 0.016) + 0.13 * soft(q - 0.22, 0.06))
            };
            let mut d = 9.0f32;
            for i in -9..9 {
                let (u0, u1) = (u + i as f32 * 0.004, u + (i + 1) as f32 * 0.004);
                d = d.min(seg(p, (u0 * 2.0 - 1.0, curve(u0)), (u1 * 2.0 - 1.0, curve(u1))));
            }
            let age = fr(t - u);
            let on = (-age * 2.6).exp() * step(1.0, 0.94, age);
            let beat = [0.25f32, 0.75].iter().map(|b| (-fr(t - b) * 7.0).exp()).fold(0.0, f32::max);
            let grid = soft((fr(x * 5.0) - 0.5).abs() - 0.5, 0.03).max(soft((fr(y * 5.0) - 0.5).abs() - 0.5, 0.03));
            let red = c(1.0, 0.06, 0.16);
            c(0.012, 0.002, 0.008) + red * (grid * 0.035) + red * (soft(r, 0.8) * 0.13 * beat) + red * (glow(d, 0.012) * 0.55 * on) + c(1.0, 0.75, 0.75) * (soft(d, 0.010) * on)
                + c(1.0, 0.8, 0.8) * (soft((x - (t * 2.0 - 1.0)).hypot(y - curve(t)), 0.03) * 1.2)
        }
        "claude-spark" => {
            let breath = 1.0 + 0.035 * (w * 4.0).sin();
            // No two rays are alike, so it takes a full turn to look the same again.
            let d = spark(p, 0.66 * breath, w, w);
            let mut o = blend(c(0.050, 0.022, 0.016), c(0.012, 0.006, 0.006), step(0.0, 1.3, r));
            // Thoughts circling around, some near, some far.
            for k in 0..42 {
                let k = k as f32;
                let (rad, turns) = (0.62 + 0.62 * h1(k), if h1(k + 5.0) > 0.6 { 2.0 } else { 1.0 });
                let an = h1(k + 21.0) * TAU + w * turns;
                let rad = rad + 0.05 * (w * 2.0 + k).sin();
                o += blend(c(1.0, 0.45, 0.20), c(1.0, 0.85, 0.65), h1(k + 40.0)) * (soft((x - rad * an.cos()).hypot(y - rad * an.sin()), 0.008 + 0.012 * h1(k + 9.0)) * (0.35 + 0.5 * (w * 3.0 + k).sin().max(0.0)));
            }
            o += CLAY * (0.42 * (-d.max(0.0) * 5.5).exp());
            let warm = blend(c(1.0, 0.34, 0.16), CLAY, step(0.0, 0.7, r));
            blend(o, warm, step(0.006, -0.006, d))
        }
        "claude-diver" => {
            let mut o = shade("coolant", x, y, t) * 0.75;
            // Light from above.
            let ray = (0.5 + 0.5 * ((x + y * 0.35) * 7.0 + (w).sin() * 1.2).sin()).powi(3) * step(0.9, -1.0, y);
            o += c(0.25, 0.75, 0.85) * (ray * 0.16);
            let at = (0.16 * w.sin(), 0.10 + 0.07 * (w * 2.0).sin());
            let tilt = 0.16 * (w + 0.8).sin();
            let paddle = ((w * 8.0).sin() * 0.5 + 0.5, (w * 8.0 + PI).sin() * 0.5 + 0.5);
            // Air rises from the snorkel.
            for k in 0..9 {
                let k = k as f32;
                let a = fr(t * 3.0 + k / 9.0);
                let b = (at.0 + 0.36 + 0.07 * (a * 9.0 + k).sin(), at.1 - 0.44 - a * 0.9);
                let s = 0.018 + 0.045 * a * (0.5 + 0.5 * h1(k));
                let d = (x - b.0).hypot(y - b.1) / s;
                o += c(0.7, 1.0, 1.0) * (soft(d - 0.85, 0.2) * 0.8 * (1.0 - a));
            }
            if let Some(b) = buddy(p, at, 0.46, tilt, blinks(t), (0.35 * w.sin(), 0.2 * (w * 2.0).cos()), t * 8.0, paddle) {
                o = b;
            }
            let q = rot((x - at.0, y - at.1), -tilt);
            // Goggles and snorkel.
            let frame = |cx: f32| ((q.0 - cx).abs() - 0.105).max((q.1 + 0.105).abs() - 0.095);
            let g = frame(-0.155).min(frame(0.165));
            if g < 0.0 {
                o = if g > -0.022 { c(0.02, 0.03, 0.05) } else { o * 0.72 + c(0.10, 0.45, 0.55) * 0.35 + c(1.0, 1.0, 1.0) * (0.35 * soft(q.0 * 0.8 - q.1 - 0.02 - 0.08 * w.sin(), 0.02)) };
            }
            if (q.0.abs() < 0.33 && (q.1 + 0.105).abs() < 0.018 && g > 0.0) || seg(q, (0.36, 0.02), (0.36, -0.44)) < 0.024 || seg(q, (0.36, 0.02), (0.24, 0.05)) < 0.022 {
                o = if q.1 < -0.36 { c(1.0, 0.75, 0.05) } else { c(0.03, 0.04, 0.07) };
            }
            o
        }
        "claude-coder" => {
            let mut o = blend(c(0.05, 0.020, 0.030), c(0.012, 0.008, 0.022), (y + 1.0) / 2.0) + CLAY * (0.10 * soft(r, 0.9));
            // A window with code that writes itself. Eight lines, then it starts over.
            let (wx, wy) = (0.86, 0.70);
            let cy = y + 0.20;
            let edge = { let (a, b) = (x.abs() - wx + 0.06, cy.abs() - wy + 0.06); a.max(0.0).hypot(b.max(0.0)) + a.max(b).min(0.0) - 0.06 };
            o = o * (1.0 - 0.5 * soft(edge.max(0.0), 0.06));
            if edge < 0.0 {
                o = c(0.010, 0.009, 0.013);
                if cy < -wy + 0.13 {
                    o = c(0.030, 0.024, 0.030);
                    for (k, col) in [c(1.0, 0.12, 0.10), c(1.0, 0.55, 0.06), c(0.10, 0.75, 0.18)].into_iter().enumerate() {
                        o = blend(o, col, step(0.030, 0.022, (x + wx - 0.10 - k as f32 * 0.085).hypot(cy + wy - 0.066)));
                    }
                } else {
                    let (gap, top) = (0.142f32, -wy + 0.22);
                    // The loop starts over in the middle of a line, not while the page moves.
                    let run = t * 8.0 + 0.4;
                    let line = run.floor();
                    let part = fr(run);
                    // The page moves up one line at the end of each.
                    let y0 = cy - top + (part - 0.86).max(0.0) / 0.14 * gap;
                    let row = (y0 / gap).floor();
                    let iy = y0 - row * gap;
                    let id = line - 7.0 + row;
                    if (0.0..9.0).contains(&row) {
                        let key = id.rem_euclid(8.0);
                        let typed = if id == line { (part / 0.80).min(1.0) } else if id < line { 1.0 } else { 0.0 };
                        let indent = [0.0f32, 1.0, 2.0, 2.0, 1.0, 1.0, 2.0, 0.0][key as usize];
                        let mut at = -wx + 0.10 + indent * 0.11;
                        let full = [3.0f32, 4.0, 5.0, 4.0, 3.0, 5.0, 3.0, 2.0][key as usize];
                        let all: f32 = (0..full as i32).map(|k| 0.08 + 0.21 * h1(key * 9.0 + k as f32) + 0.045).sum();
                        let end = at + all * typed;
                        for k in 0..full as i32 {
                            let len = 0.08 + 0.21 * h1(key * 9.0 + k as f32);
                            let col = [c(0.95, 0.28, 0.13), c(0.85, 0.80, 0.72), c(0.30, 0.62, 0.95), c(0.45, 0.80, 0.35), c(0.75, 0.42, 0.95)][(h1(key * 5.0 + k as f32 + 3.0) * 5.0) as usize % 5];
                            let d = seg((x, iy), (at + 0.02, gap * 0.45), (at + len - 0.02, gap * 0.45)) - 0.026;
                            if x < end {
                                o = blend(o, col * 0.85, step(0.006, -0.004, d));
                            }
                            at += len + 0.045;
                        }
                        if id == line && x > end && x < end + 0.035 && iy > 0.012 && iy < gap - 0.026 {
                            o = c(1.0, 0.45, 0.22) * (0.55 + 0.45 * (w * 16.0).cos().max(0.0));
                        }
                    }
                }
                if edge > -0.008 {
                    o = c(0.10, 0.055, 0.05);
                }
            }
            // He sits in front and types.
            let hop = 0.010 * (w * 16.0).sin().abs();
            let tap = ((w * 16.0).sin().max(0.0) * 0.35, (-(w * 16.0).sin()).max(0.0) * 0.35);
            if let Some(b) = buddy(p, (0.44, 0.60 - hop), 0.34, 0.0, blinks(t), (-0.7 + 0.5 * fr(t * 8.0), -0.7), 0.0, tap) {
                o = b;
            }
            o
        }
        "claude-surf" => {
            let mut o = shade("synth", x, y, t);
            let lean = 0.20 * w.sin();
            let at = (0.30 * w.sin(), 0.30 + 0.03 * (w * 2.0).cos());
            let q = rot((x - at.0, y - at.1), -lean);
            // Glow under the board, then the board, then him.
            let b = (q.0 / 0.60).hypot((q.1 - 0.37) / 0.075) - 1.0;
            o += c(0.0, 0.85, 1.0) * (0.55 * (-b.max(0.0) * 1.5).exp() * step(-0.2, 0.3, q.1 - 0.2));
            if b < 0.0 {
                o = if q.1 > 0.385 { c(0.0, 0.55, 0.85) } else if (q.0 * 9.0 + 0.5).rem_euclid(3.0) < 0.6 { c(1.0, 1.0, 1.0) } else { c(1.0, 0.12, 0.55) };
            }
            let arms = (0.75 + 0.25 * (w + 1.0).sin(), 0.75 - 0.25 * (w + 1.0).sin());
            if let Some(b) = buddy(p, (at.0 + 0.045 * lean, at.1), 0.40, lean, blinks(t), (0.6 * w.cos(), 0.0), 0.0, arms) {
                o = b;
            }
            // Sunglasses, of course.
            let g = |cx: f32| ((q.0 - cx).abs() - 0.085 + (q.1 + 0.09).max(0.0) * 0.35).max((q.1 + 0.095).abs() - 0.052);
            let d = g(-0.115).min(g(0.125)).min((q.0.abs() - 0.28).max((q.1 + 0.137).abs() - 0.014));
            if d < 0.0 {
                o = c(0.006, 0.005, 0.012) + c(1.0, 0.35, 0.75) * (0.75 * soft(q.0 + q.1 * 0.8 - 0.35 * (w).sin() * 0.8, 0.028));
            }
            o
        }
        "claude-ivy" => {
            let base = shade("ivy", x, y, t);
            let q = w;
            let fly = (0.46 * q.sin() + 0.12 * (3.0 * q).cos(), 0.18 + 0.36 * (2.0 * q).sin() * 0.8);
            let at = (0.0, 0.50 + 0.012 * (w * 2.0).sin());
            let look = ((fly.0 * 2.2).clamp(-1.0, 1.0), ((fly.1 - 0.35) * 2.0).clamp(-1.0, 0.8));
            // He waves whenever the big butterfly comes by on the right.
            let hi = step(0.15, 0.40, fly.0) * (0.75 + 0.25 * (w * 10.0).sin());
            let mut o = base * (1.0 - 0.55 * soft((x / 0.55).hypot((y - 0.80) / 0.16), 0.9));
            // Butterflies stay in front of him.
            let front = (base.2 - base.1 * 1.05).max(base.0 - base.1 * 1.1);
            if let Some(b) = buddy(p, at, 0.38, 0.0, blinks(t), look, 0.0, (0.0, hi)) {
                if front < 0.03 {
                    o = b;
                }
            }
            o
        }
        _ => c(0.0, 0.0, 0.0),
    }
}

/// One finished picture, `n` pixels square, as screen values.
pub fn picture(id: &str, n: usize, t: f32) -> Vec<u8> {
    let mut px = Vec::with_capacity(n * n * 3);
    // Four samples a pixel keep thin lines from crawling.
    for y in 0..n {
        for x in 0..n {
            let mut s = c(0.0, 0.0, 0.0);
            for (ox, oy) in [(0.375, 0.125), (0.875, 0.375), (0.125, 0.625), (0.625, 0.875)] {
                let f = |v: usize, o: f32| (v as f32 + o) / n as f32 * 2.0 - 1.0;
                s += shade(id, f(x, ox), f(y, oy), t);
            }
            for v in [s.0, s.1, s.2] {
                // A touch darker at the bottom: black has to be black on a screen that glows.
                let v = (v * 0.25 - 0.0035).max(0.0);
                // Bright parts roll off softly instead of clipping.
                let v = if v > 0.75 { 0.75 + 0.25 * (1.0 - (-(v - 0.75) * 3.0).exp()) } else { v };
                px.push((v.powf(1.0 / 2.2) * 255.0 + 0.5) as u8);
            }
        }
    }
    px
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn every_loop_closes_and_moves() {
        let n = 48;
        let diff = |a: &[u8], b: &[u8]| a.iter().zip(b).map(|(x, y)| (*x as f32 - *y as f32).abs()).sum::<f32>() / a.len() as f32;
        std::thread::scope(|s| {
            let jobs: Vec<_> = LOOPS.iter().map(|l| s.spawn(move || {
                let e = 1.0 / (l.secs * 30.0);
                let p = |t: f32| picture(l.id, n, t);
                let (first, second, last) = (p(0.0), p(e), p(1.0 - e));
                let usual = [0.2f32, 0.45, 0.7].iter().map(|t| diff(&p(*t), &p(*t + e))).fold(0.0, f32::max).max(diff(&first, &second));
                let seam = diff(&last, &first);
                assert!(seam <= usual * 1.7 + 0.35, "{} jumps at the end: {seam:.2} against {usual:.2}", l.id);
                assert!(diff(&first, &p(0.37)) > 0.6, "{} stands still", l.id);
                assert!(first.iter().map(|v| *v as f32).sum::<f32>() / first.len() as f32 > 4.0, "{} is black", l.id);
            })).collect();
            let bad: Vec<_> = jobs.into_iter().filter_map(|j| j.join().err()).map(|e| e.downcast_ref::<String>().cloned().unwrap_or_default()).collect();
            assert!(bad.is_empty(), "{bad:#?}");
        });
    }
}
