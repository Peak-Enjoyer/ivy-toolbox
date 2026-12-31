//! Where each lamp sits. Modes think in "path order": up the left side, across the
//! top, down the right side (then back along the bottom if there is one).
//! `physical` turns that into the order the lamps are wired in.

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Side {
    Left,
    Top,
    Right,
    Bottom,
}

#[derive(Clone, Debug)]
pub struct Pt {
    /// 0..1 along the whole path
    pub t: f32,
    /// position on the screen, 0..1, y grows downwards
    pub x: f32,
    pub y: f32,
    /// 0 at the bottom of the screen, 1 at the top
    pub h: f32,
    /// 0 at the middle of the top edge, 1 at the far ends
    pub m: f32,
    pub side: Side,
}

#[derive(Clone, Debug)]
pub struct Layout {
    pub n: usize,
    pub pts: Vec<Pt>,
    pub aspect: f32,
    pub left: usize,
    pub top: usize,
    pub right: usize,
    pub bottom: usize,
    /// first lamp is at the bottom right instead of the bottom left
    pub reverse: bool,
}

impl Layout {
    pub fn new(left: usize, top: usize, right: usize, bottom: usize, reverse: bool, aspect: f32) -> Layout {
        let n = (left + top + right + bottom).max(1);
        let mut pts = Vec::with_capacity(n);
        let mid = |i: usize, k: usize| (i as f32 + 0.5) / k as f32;
        for i in 0..left {
            pts.push((0.0, 1.0 - mid(i, left), Side::Left));
        }
        for i in 0..top {
            pts.push((mid(i, top), 0.0, Side::Top));
        }
        for i in 0..right {
            pts.push((1.0, mid(i, right), Side::Right));
        }
        for i in 0..bottom {
            pts.push((1.0 - mid(i, bottom), 1.0, Side::Bottom));
        }
        if pts.is_empty() {
            pts.push((0.5, 0.0, Side::Top));
        }
        let centre = left as f32 + (top as f32 - 1.0) / 2.0;
        let far = centre.max(n as f32 - 1.0 - centre).max(1.0);
        let pts = pts
            .into_iter()
            .enumerate()
            .map(|(i, (x, y, side))| Pt {
                t: if n > 1 { i as f32 / (n - 1) as f32 } else { 0.0 },
                x,
                y,
                h: 1.0 - y,
                m: ((i as f32 - centre).abs() / far).min(1.0),
                side,
            })
            .collect();
        Layout { n, pts, aspect, left, top, right, bottom, reverse }
    }

    /// Distance between a lamp and a screen point, in screen heights.
    pub fn dist(&self, i: usize, x: f32, y: f32) -> f32 {
        let p = &self.pts[i];
        ((p.x - x) * self.aspect).hypot(p.y - y)
    }

    /// Wired position (0-based) -> path position.
    pub fn physical(&self) -> Vec<usize> {
        if !self.reverse {
            return (0..self.n).collect();
        }
        let three = self.n - self.bottom.min(self.n);
        let mut v: Vec<usize> = (0..three).rev().collect();
        v.extend((three..self.n).rev());
        v
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn users_strip() {
        let l = Layout::new(15, 41, 15, 0, true, 3440.0 / 1440.0);
        assert_eq!(l.n, 71);
        let ph = l.physical();
        // The first wired lamp is the lowest one on the right, the last the lowest on the left.
        let a = &l.pts[ph[0]];
        assert!(a.side == Side::Right && a.h < 0.1);
        let b = &l.pts[ph[70]];
        assert!(b.side == Side::Left && b.h < 0.1);
        assert!(l.pts[35].m < 0.02 && l.pts[0].m > 0.99 && l.pts[70].m > 0.99);
    }
    #[test]
    fn physical_is_a_permutation() {
        for rev in [false, true] {
            let l = Layout::new(9, 16, 9, 16, rev, 1.78);
            let mut p = l.physical();
            p.sort();
            assert_eq!(p, (0..50).collect::<Vec<_>>());
        }
    }
}
