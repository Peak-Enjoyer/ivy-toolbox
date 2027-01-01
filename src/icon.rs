//! The program's icon, drawn in code: a dark monitor with light around it.
use crate::color::*;

pub fn rgba(size: usize, lit: bool) -> Vec<u8> {
    let mut v = Vec::with_capacity(size * size * 4);
    let n = 3;
    for y in 0..size {
        for x in 0..size {
            let (mut c, mut a) = (BLACK, 0.0f32);
            for k in 0..n * n {
                let u = (x as f32 + (k % n) as f32 / n as f32 + 0.17) / size as f32;
                let w = (y as f32 + (k / n) as f32 / n as f32 + 0.17) / size as f32;
                // distance to a rounded box
                let (dx, dy) = ((u - 0.5).abs() - 0.27, (w - 0.53).abs() - 0.17);
                let d = dx.max(0.0).hypot(dy.max(0.0)) + dx.max(dy).min(0.0) - 0.05;
                let (p, q) = if d < 0.0 {
                    (C(0.05, 0.055, 0.065), 1.0)
                } else {
                    let g = (1.0 - d / 0.19).clamp(0.0, 1.0).powf(1.1) * if w > 0.72 { (1.0 - (w - 0.72) * 5.0).max(0.0) } else { 1.0 };
                    let col = ramp(&[C(1.0, 0.17, 0.62), C(0.52, 0.3, 1.0), C(0.0, 0.8, 1.0)], u);
                    (if lit { col } else { C(0.5, 0.5, 0.53) }, g)
                };
                c += p * q;
                a += q;
            }
            let c = c * (1.0 / a.max(1e-4));
            let b = c.bytes();
            v.extend_from_slice(&[b[0], b[1], b[2], (a / (n * n) as f32 * 255.0) as u8]);
        }
    }
    v
}

/// A logo of one's own: `data/logo/logo-<size>.png`. The one that fits, or the next bigger one made smaller.
pub fn own(size: u32) -> Option<Vec<u8>> {
    let dir = crate::config::dir().join("logo");
    let mut there: Vec<u32> = std::fs::read_dir(&dir).ok()?.flatten().filter_map(|f| f.file_name().to_str()?.strip_prefix("logo-")?.strip_suffix(".png")?.parse().ok()).collect();
    there.sort();
    let best = there.iter().find(|s| **s >= size).or(there.last())?;
    let p = image::open(dir.join(format!("logo-{best}.png"))).ok()?.to_rgba8();
    let p = if p.dimensions() == (size, size) { p } else { image::imageops::resize(&p, size, size, image::imageops::FilterType::Lanczos3) };
    Some(p.into_raw())
}

/// The same icon as a Windows .ico file.
pub fn ico() -> Vec<u8> {
    let sizes = [16usize, 24, 32, 48, 64, 128];
    let mut head = vec![0u8, 0, 1, 0, sizes.len() as u8, 0];
    let mut body: Vec<u8> = vec![];
    for s in sizes {
        let px = rgba(s, true);
        let mask = s.div_ceil(32) * 4 * s;
        let len = 40 + s * s * 4 + mask;
        head.extend_from_slice(&[s as u8, s as u8, 0, 0, 1, 0, 32, 0]);
        head.extend_from_slice(&(len as u32).to_le_bytes());
        head.extend_from_slice(&((6 + 16 * sizes.len() + body.len()) as u32).to_le_bytes());
        for v in [40u32, s as u32, 2 * s as u32, 1 | 32 << 16, 0, 0, 0, 0, 0, 0] {
            body.extend_from_slice(&v.to_le_bytes());
        }
        for y in (0..s).rev() {
            for x in 0..s {
                let p = &px[(y * s + x) * 4..];
                body.extend_from_slice(&[p[2], p[1], p[0], p[3]]);
            }
        }
        body.resize(body.len() + mask, 0);
    }
    head.extend(body);
    head
}
