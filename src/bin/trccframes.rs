//! Brings over TRCC's frames: `trccframes <zt320320 folder> <to folder> <sheet.png>`
use ivy::overlay::*;
use std::path::Path;
fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let (from, to) = (Path::new(&a[0]), Path::new(&a[1]));
    std::fs::create_dir_all(to).unwrap();
    let mut dirs: Vec<_> = std::fs::read_dir(from).unwrap().flatten().map(|d| d.path()).collect();
    dirs.sort();
    let s = Stats { cpu: Some(3.0), cpu_temp: Some(49.0), cpu_mhz: Some(4591.0), gpu: Some(11.0), gpu_temp: Some(52.0), gpu_mhz: Some(1636.0), mem: Some(35.0), ..Default::default() };
    let n = Now { year: 2025, month: 5, day: 17, week: 6, hour: 21, minute: 19 };
    let mut sheet = image::RgbImage::from_pixel(160 * 12, 164 * 4, image::Rgb([60, 60, 64]));
    let (mut done, mut items, mut p) = (0, 0, Painter::default());
    for (k, d) in dirs.iter().enumerate() {
        let id = d.file_name().unwrap().to_string_lossy().to_string();
        let (Ok(png), Ok(dc)) = (image::open(d.join("01.png")), std::fs::read(d.join("config1.dc"))) else { println!("{id}: no picture"); continue };
        let Some(list) = from_trcc(&dc) else { println!("{id}: not understood"); continue };
        if list.is_empty() { println!("{id}: no numbers") }
        items += list.len();
        done += 1;
        png.to_rgba8().save(to.join(format!("{id}.png"))).unwrap();
        std::fs::write(to.join(format!("{id}.json")), serde_json::to_string(&list).unwrap()).unwrap();
        // The preview is drawn by us, so it shows what one really gets.
        let o = OverlayCfg { items: list, font: "segoe".into(), shadow: false, heat: false, ..Default::default() };
        p.draw(&o, &s, &Default::default(), &n, Some(&png.to_rgba8()));
        let mine = image::RgbImage::from_fn(320, 320, |x, y| { let c = p.layer[(y * 320 + x) as usize]; let g = if (x / 20 + y / 20) % 2 == 0 { 0.10 } else { 0.14 }; image::Rgb([0, 1, 2].map(|k| ((c[k] + g * (1.0 - c[3])).clamp(0.0, 1.0) * 255.0) as u8)) });
        image::imageops::resize(&mine, 160, 160, image::imageops::FilterType::Triangle).save(to.join(format!("{id}.jpg"))).unwrap();
        if k % 5 == 0 && k / 5 < 24 {
            let i = (k / 5) as i64;
            let theirs = image::open(d.join("Theme.png")).unwrap().to_rgb8();
            for (o, im) in [(0, &theirs), (1, &mine)] {
                image::imageops::overlay(&mut sheet, &image::imageops::resize(im, 158, 158, image::imageops::FilterType::Triangle), i % 12 * 160, (i / 12 * 2 + o) * 164);
            }
        }
    }
    sheet.save(&a[2]).unwrap();
    println!("{done} frames, {items} texts and numbers");
}
