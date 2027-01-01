//! Colours as the eye sees them (0..1 per channel, screen-like). The strip's own
//! curve is applied once, at the very end, in `engine`.
use std::ops::{Add, AddAssign, Mul};

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct C(pub f32, pub f32, pub f32);

pub const BLACK: C = C(0.0, 0.0, 0.0);
pub const WHITE: C = C(1.0, 1.0, 1.0);

impl Add for C {
    type Output = C;
    fn add(self, o: C) -> C {
        C(self.0 + o.0, self.1 + o.1, self.2 + o.2)
    }
}
impl AddAssign for C {
    fn add_assign(&mut self, o: C) {
        *self = *self + o;
    }
}
impl Mul<f32> for C {
    type Output = C;
    fn mul(self, k: f32) -> C {
        C(self.0 * k, self.1 * k, self.2 * k)
    }
}

impl C {
    pub fn max(self, o: C) -> C {
        C(self.0.max(o.0), self.1.max(o.1), self.2.max(o.2))
    }
    pub fn clamp(self) -> C {
        C(self.0.clamp(0.0, 1.0), self.1.clamp(0.0, 1.0), self.2.clamp(0.0, 1.0))
    }
    pub fn luma(self) -> f32 {
        self.0 * 0.299 + self.1 * 0.587 + self.2 * 0.114
    }
    pub fn peak(self) -> f32 {
        self.0.max(self.1).max(self.2)
    }
    /// Pushes a colour away from grey. 0 = unchanged.
    pub fn vivid(self, k: f32) -> C {
        let l = self.luma();
        let s = 1.0 + k;
        C(l + (self.0 - l) * s, l + (self.1 - l) * s, l + (self.2 - l) * s).clamp()
    }
    pub fn bytes(self) -> [u8; 3] {
        let c = self.clamp();
        [(c.0 * 255.0).round() as u8, (c.1 * 255.0).round() as u8, (c.2 * 255.0).round() as u8]
    }
    pub fn hex(self) -> String {
        let b = self.bytes();
        format!("#{:02x}{:02x}{:02x}", b[0], b[1], b[2])
    }
}

pub fn from_hex(s: &str) -> Option<C> {
    let s = s.trim_start_matches('#');
    if s.len() != 6 {
        return None;
    }
    let v = u32::from_str_radix(s, 16).ok()?;
    Some(C(((v >> 16) & 255) as f32 / 255.0, ((v >> 8) & 255) as f32 / 255.0, (v & 255) as f32 / 255.0))
}

/// Blend in light, not in numbers, so the middle of a blend does not go muddy.
pub fn mix(a: C, b: C, t: f32) -> C {
    let t = t.clamp(0.0, 1.0);
    let f = |x: f32, y: f32| (x * x + (y * y - x * x) * t).max(0.0).sqrt();
    C(f(a.0, b.0), f(a.1, b.1), f(a.2, b.2))
}

/// What the music lights up where the screen shows `c`: its color at full strength, since the
/// music says how bright. Dark and grey places, most of a player's window, borrow `main`, the
/// main color of the screen. Only a black screen stays black.
pub fn dye(c: C, main: C) -> C {
    let full = |c: C| c * (1.0 / c.peak().max(0.12));
    let hue = c.peak() - c.0.min(c.1).min(c.2);
    let own = ease((hue * 4.0 - 0.2).max((c.peak() - 0.35) * 2.5));
    mix(full(main), full(c), own)
}

pub fn hsv(h: f32, s: f32, v: f32) -> C {
    let h = h.rem_euclid(1.0) * 6.0;
    let f = |n: f32| {
        let k = (n + h) % 6.0;
        v - v * s * k.min(4.0 - k).clamp(0.0, 1.0)
    };
    C(f(5.0), f(3.0), f(1.0))
}

pub fn hue_sat_val(c: C) -> (f32, f32, f32) {
    let mx = c.peak();
    let mn = c.0.min(c.1).min(c.2);
    let d = mx - mn;
    if d < 1e-5 {
        return (0.0, 0.0, mx);
    }
    let h = if mx == c.0 {
        ((c.1 - c.2) / d).rem_euclid(6.0)
    } else if mx == c.1 {
        (c.2 - c.0) / d + 2.0
    } else {
        (c.0 - c.1) / d + 4.0
    };
    (h / 6.0, d / mx, mx)
}

/// Colour of a white lamp at this temperature.
pub fn kelvin(k: f32) -> C {
    let t = k.clamp(1500.0, 9000.0) / 100.0;
    let r = if t <= 66.0 { 255.0 } else { 329.7 * (t - 60.0).powf(-0.1332) };
    let g = if t <= 66.0 { 99.47 * t.ln() - 161.12 } else { 288.12 * (t - 60.0).powf(-0.0755) };
    let b = if t >= 66.0 { 255.0 } else if t <= 19.0 { 0.0 } else { 138.52 * (t - 10.0).ln() - 305.04 };
    C(r / 255.0, g / 255.0, b / 255.0).clamp()
}

/// Palette as a closed ring, t in turns.
pub fn ring(p: &[C], t: f32) -> C {
    if p.is_empty() {
        return hsv(t, 1.0, 1.0);
    }
    let x = t.rem_euclid(1.0) * p.len() as f32;
    let i = x as usize % p.len();
    mix(p[i], p[(i + 1) % p.len()], ease(x.fract()))
}

/// Palette from first to last colour, t in 0..1.
pub fn ramp(p: &[C], t: f32) -> C {
    match p.len() {
        0 => hsv(t, 1.0, 1.0),
        1 => p[0],
        n => {
            let x = t.clamp(0.0, 1.0) * (n - 1) as f32;
            let i = (x as usize).min(n - 2);
            mix(p[i], p[i + 1], x - i as f32)
        }
    }
}

pub fn ease(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Smooth bump: 1 at 0, falling to 0 around `w`.
pub fn bump(d: f32, w: f32) -> f32 {
    let x = d / w.max(1e-4);
    (-x * x * 2.5).exp()
}

/// How far to move towards a target in `dt` seconds with time constant `tau`.
pub fn follow(dt: f32, tau: f32) -> f32 {
    if tau <= 0.0005 {
        1.0
    } else {
        1.0 - (-dt / tau).exp()
    }
}

fn hash(x: i64, y: i64) -> f32 {
    let mut h = (x as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ (y as u64).wrapping_mul(0xC2B2_AE3D_27D4_EB4F);
    h ^= h >> 29;
    h = h.wrapping_mul(0xBF58_476D_1CE4_E5B9);
    h ^= h >> 32;
    (h & 0xFF_FFFF) as f32 / 0xFF_FFFF as f32
}

/// Smooth value noise, 0..1.
pub fn noise(x: f64, y: f64) -> f32 {
    let (xi, yi) = (x.floor(), y.floor());
    let (fx, fy) = (ease((x - xi) as f32), ease((y - yi) as f32));
    let (xi, yi) = (xi as i64, yi as i64);
    let a = hash(xi, yi) + (hash(xi + 1, yi) - hash(xi, yi)) * fx;
    let b = hash(xi, yi + 1) + (hash(xi + 1, yi + 1) - hash(xi, yi + 1)) * fx;
    a + (b - a) * fy
}

/// Two octaves of noise, stretched to use the full 0..1 range.
pub fn cloud(x: f64, y: f64) -> f32 {
    let v = noise(x, y) * 0.65 + noise(x * 2.1 + 17.0, y * 2.1 + 5.0) * 0.35;
    ((v - 0.5) * 1.5 + 0.5).clamp(0.0, 1.0)
}

#[derive(Clone)]
pub struct Rng(u64);
impl Rng {
    pub fn new(seed: u64) -> Rng {
        Rng(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1)
    }
    pub fn f(&mut self) -> f32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        ((self.0 >> 20) & 0xFF_FFFF) as f32 / 0x100_0000 as f32
    }
    pub fn range(&mut self, a: f32, b: f32) -> f32 {
        a + (b - a) * self.f()
    }
    pub fn below(&mut self, n: usize) -> usize {
        ((self.f() * n as f32) as usize).min(n.saturating_sub(1))
    }
    /// True on average `rate` times a second.
    pub fn chance(&mut self, rate: f32, dt: f32) -> bool {
        self.f() < rate * dt
    }
    pub fn pick(&mut self, p: &[C]) -> C {
        if p.is_empty() {
            hsv(self.f(), 1.0, 1.0)
        } else {
            p[self.below(p.len())]
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn hsv_primaries() {
        assert_eq!(hsv(0.0, 1.0, 1.0).bytes(), [255, 0, 0]);
        assert_eq!(hsv(1.0 / 3.0, 1.0, 1.0).bytes(), [0, 255, 0]);
        assert_eq!(hsv(2.0 / 3.0, 1.0, 1.0).bytes(), [0, 0, 255]);
        let (h, s, v) = hue_sat_val(hsv(0.6, 0.5, 0.8));
        assert!((h - 0.6).abs() < 0.01 && (s - 0.5).abs() < 0.01 && (v - 0.8).abs() < 0.01);
    }
    #[test]
    fn hex_round_trip() {
        assert_eq!(from_hex("#ff8800").unwrap().hex(), "#ff8800");
        assert!(from_hex("nope").is_none());
    }
    #[test]
    fn noise_in_range() {
        for i in 0..5000 {
            let v = cloud(i as f64 * 0.37 - 900.0, i as f64 * 0.11);
            assert!((0.0..=1.0).contains(&v));
        }
    }
}

/// Finds the color that stands for many: the hue with the most light in it, not the average,
/// which would turn colorful light grey.
#[derive(Clone, Default)]
pub struct Hues([(f32, C, f32); 13]);
impl Hues {
    pub fn add(&mut self, c: C) {
        let c = c.clamp();
        let (h, s, v) = hue_sat_val(c);
        let at = if s < 0.2 { 12 } else { (h * 12.0 + 0.5) as usize % 12 };
        let w = v * v * (0.2 + s);
        self.0[at].0 += w;
        self.0[at].1 += c * w;
        self.0[at].2 = self.0[at].2.max(v);
    }
    /// The color, as bright as it ever got, and how much of the light it makes up. `None` in the dark.
    pub fn main(&self) -> Option<(C, f32)> {
        let all: f32 = self.0.iter().map(|b| b.0).sum();
        // Hues next to each other count together, but the color comes from the strongest of
        // them: the middle between yellow and green may be on no lamp at all.
        let near = |k: usize| if k == 12 { vec![12] } else { vec![k, (k + 1) % 12, (k + 11) % 12] };
        let share = |k: usize| near(k).iter().map(|&i| self.0[i].0).sum::<f32>();
        let best = (0..13).max_by(|&a, &b| share(a).total_cmp(&share(b)))?;
        let (_, sum, top) = near(best).into_iter().map(|i| self.0[i]).max_by(|a, b| a.0.total_cmp(&b.0))?;
        (all > 1e-4 && sum.peak() > 0.0).then(|| (sum * (top / sum.peak()), share(best) / all))
    }
}
