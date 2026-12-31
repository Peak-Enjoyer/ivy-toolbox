//! Turns finished colours into what the controller wants to hear.
use crate::color::C;

pub struct Look {
    pub brightness: f32,
    pub gamma: f32,
    pub cal: [f32; 3],
    pub limit: bool,
    pub wire: [usize; 3],
}

pub fn wire(s: &str) -> [usize; 3] {
    let at = |c: char| "RGB".find(c).unwrap_or(0);
    let v: Vec<usize> = s.chars().map(at).collect();
    if v.len() == 3 && v.iter().sum::<usize>() == 3 && v[0] != v[1] { [v[0], v[1], v[2]] } else { [0, 1, 2] }
}

/// One lamp: brightness, the strip's own curve, white balance, power limit, wire order.
pub fn lamp(c: C, l: &Look) -> [u8; 3] {
    let c = c.clamp();
    let f = |v: f32, cal: f32| (v * l.brightness).powf(l.gamma) * cal * 255.0;
    let mut v = [f(c.0, l.cal[0]), f(c.1, l.cal[1]), f(c.2, l.cal[2])];
    if l.limit {
        let sum: f32 = v.iter().sum();
        if sum > 255.0 {
            v = v.map(|x| x * 255.0 / sum);
        }
    }
    // A faint colour should stay faintly lit instead of dropping out.
    let b = v.map(|x| if x > 0.25 && x < 1.0 { 1 } else { x.round() as u8 });
    [b[l.wire[0]], b[l.wire[1]], b[l.wire[2]]]
}

/// Joins equal neighbours, then the most alike ones, until at most `max` segments are left.
pub fn segments(lamps: &[[u8; 3]], max: usize) -> Vec<[u8; 5]> {
    struct S {
        a: usize,
        b: usize,
        sum: [f32; 3],
    }
    let mut v: Vec<S> = vec![];
    for (i, c) in lamps.iter().enumerate() {
        let f = c.map(|x| x as f32);
        match v.last_mut() {
            Some(s) if lamps[s.b] == *c => {
                s.b = i;
                for k in 0..3 {
                    s.sum[k] += f[k];
                }
            }
            _ => v.push(S { a: i, b: i, sum: f }),
        }
    }
    let avg = |s: &S| s.sum.map(|x| x / (s.b - s.a + 1) as f32);
    while v.len() > max.max(1) {
        let cost = |x: &S, y: &S| {
            let (p, q) = (avg(x), avg(y));
            let (n, m) = ((x.b - x.a + 1) as f32, (y.b - y.a + 1) as f32);
            (0..3).map(|k| (p[k] - q[k]).powi(2)).sum::<f32>() * n * m / (n + m)
        };
        let i = (0..v.len() - 1).min_by(|a, b| cost(&v[*a], &v[*a + 1]).total_cmp(&cost(&v[*b], &v[*b + 1]))).unwrap();
        let y = v.remove(i + 1);
        v[i].b = y.b;
        for k in 0..3 {
            v[i].sum[k] += y.sum[k];
        }
    }
    v.iter()
        .map(|s| {
            let c = avg(s).map(|x| x.round() as u8);
            [s.a as u8 + 1, c[0], c[1], c[2], s.b as u8 + 1]
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    fn covers(s: &[[u8; 5]], n: usize) {
        assert_eq!(s[0][0], 1);
        assert_eq!(s.last().unwrap()[4] as usize, n);
        for w in s.windows(2) {
            assert_eq!(w[0][4] + 1, w[1][0]);
        }
    }
    #[test]
    fn one_colour_is_one_segment() {
        assert_eq!(segments(&[[9, 8, 7]; 71], 34), vec![[1, 9, 8, 7, 71]]);
    }
    #[test]
    fn never_too_many_and_no_gaps() {
        let l: Vec<[u8; 3]> = (0..71u32).map(|i| [(i * 37 % 256) as u8, (i * 91 % 256) as u8, (i * 13 % 256) as u8]).collect();
        for max in [1, 5, 34, 71, 200] {
            let s = segments(&l, max);
            assert!(s.len() <= max);
            covers(&s, 71);
        }
        assert_eq!(segments(&l, 71).len(), 71);
    }
    #[test]
    fn a_single_bright_lamp_survives_merging() {
        // Faint noise everywhere and one bright spot: the spot must keep its full strength.
        let mut l: Vec<[u8; 3]> = (0..71).map(|i| [(i % 5) as u8, 0, (i % 3) as u8]).collect();
        l[40] = [255, 255, 255];
        assert!(segments(&l, 12).contains(&[41, 255, 255, 255, 41]));
    }
    #[test]
    fn limit_and_wire_order() {
        let mut k = Look { brightness: 1.0, gamma: 2.0, cal: [1.0; 3], limit: true, wire: [0, 1, 2] };
        assert_eq!(lamp(C(1.0, 1.0, 1.0), &k), [85, 85, 85]);
        k.limit = false;
        k.wire = wire("GRB");
        assert_eq!(lamp(C(1.0, 0.0, 0.5), &k), [0, 255, 64]);
        assert_eq!(wire("XYZ"), [0, 1, 2]);
    }
}
