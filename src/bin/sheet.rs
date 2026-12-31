//! Contact sheet of all modes: each tile is the strip (left to right) over time (downwards).
use ivy::{layout::Layout, modes::*, player::*};
use std::io::Write;
fn main() {
    let out = std::env::args().nth(1).unwrap();
    let only: Vec<String> = std::env::args().skip(2).collect();
    let lay = Layout::new(15, 41, 15, 0, true, 2.39);
    let list: Vec<_> = MODES.iter().filter(|m| !on_chip(m.id) && (only.is_empty() || only.iter().any(|o| o == m.id))).collect();
    let (sx, rows, sy, gap) = (3usize, 150usize, 2usize, 10usize);
    let (tw, th) = (lay.n * sx, rows * sy);
    let cols = 7.min(list.len());
    let lines = list.len().div_ceil(cols);
    let (w, h) = (cols * (tw + gap), lines * (th + gap));
    let mut img = vec![40u8; w * h * 3];
    let paint: Vec<_> = (0..71).map(|i| ivy::color::hsv(i as f32 / 71.0, 0.7, 1.0)).collect();
    for (k, m) in list.iter().enumerate() {
        let mut pl = Player::new(m, Default::default(), &[], 11);
        let (ox, oy) = (k % cols * (tw + gap), k / cols * (th + gap));
        for f in 0..rows * 4 {
            pl.step(&lay, &demo_inputs(f as f64 / 60.0, &paint), 1.0 / 60.0);
            if f % 4 == 0 {
                for x in 0..tw {
                    let b = pl.out[x / sx].bytes();
                    for y in 0..sy {
                        let i = ((oy + f / 4 * sy + y) * w + ox + x) * 3;
                        img[i..i + 3].copy_from_slice(&[b[2], b[1], b[0]]);
                    }
                }
            }
        }
        if k % cols == 0 { println!(); }
        print!("{:<11}", m.id);
    }
    println!();
    // 24-bit BMP, bottom up
    let row = (w * 3).div_ceil(4) * 4;
    let mut f = std::io::BufWriter::new(std::fs::File::create(out).unwrap());
    f.write_all(b"BM").unwrap();
    for v in [(54 + row * h) as u32, 0, 54, 40, w as u32, h as u32, 1 | 24 << 16, 0, (row * h) as u32, 2835, 2835, 0, 0] {
        f.write_all(&v.to_le_bytes()).unwrap();
    }
    for y in (0..h).rev() {
        let mut l = img[y * w * 3..(y + 1) * w * 3].to_vec();
        l.resize(row, 0);
        f.write_all(&l).unwrap();
    }
}
