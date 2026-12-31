//! Draws the built-in animations. `mkloops sheet out.png [ids]` or `mkloops write folder [ids]`
use ivy::{loops::*, media, video::{Img, Writer}};
use std::path::Path;
fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let list: Vec<&Loop> = LOOPS.iter().filter(|l| a.len() < 3 || a[2..].iter().any(|i| i == l.id)).collect();
    if a[0] == "sheet" {
        // Each row: one animation at five moments.
        let (n, cols) = (150usize, if list.len() > 8 { 2 } else { 1 });
        let rows = list.len().div_ceil(cols);
        let (w, h) = (cols * (n * 5 + 12), rows * (n + 4));
        let tiles: Vec<Vec<Vec<u8>>> = std::thread::scope(|s| { let j: Vec<_> = list.iter().map(|l| s.spawn(move || (0..5).map(|k| picture(l.id, n, k as f32 / 5.0)).collect())).collect(); j.into_iter().map(|j| j.join().unwrap()).collect() });
        let mut out = image::RgbImage::from_pixel(w as u32, h as u32, image::Rgb([60, 60, 64]));
        for (i, t) in tiles.iter().enumerate() {
            for (k, px) in t.iter().enumerate() {
                let img = image::RgbImage::from_raw(n as u32, n as u32, px.clone()).unwrap();
                image::imageops::overlay(&mut out, &img, (i % cols * (n * 5 + 12) + k * n) as i64, (i / cols * (n + 4)) as i64);
            }
        }
        out.save(&a[1]).unwrap();
        return;
    }
    let dir = Path::new(&a[1]);
    std::fs::create_dir_all(dir).unwrap();
    for l in list {
        let n = (l.secs * 30.0) as usize;
        let next = std::sync::atomic::AtomicUsize::new(0);
        let slots: Vec<std::sync::OnceLock<Vec<u8>>> = (0..n).map(|_| Default::default()).collect();
        std::thread::scope(|s| for _ in 0..10 { s.spawn(|| loop { let i = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed); if i >= n { break } let _ = slots[i].set(picture(l.id, 320, i as f32 / n as f32)); }); });
        let mut w = Writer::create(&dir.join(format!("{}.mp4", l.id)), 320, 320, 30.0, 6_000_000).unwrap();
        for f in &slots { w.add(f.get().unwrap(), 1.0 / 30.0).unwrap(); }
        w.finish().unwrap();
        media::small(&Img { w: 320, h: 320, px: slots[n / 3].get().unwrap().clone() }, &dir.join(format!("{}.jpg", l.id))).unwrap();
    }
}
