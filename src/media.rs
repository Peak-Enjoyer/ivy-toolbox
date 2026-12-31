//! Whatever the user throws at it becomes either a still picture (PNG) or a loop (MP4).
use crate::video::{Img, Reader, Writer};
use image::AnimationDecoder;
use std::path::{Path, PathBuf};

pub const PICTURES: &[&str] = &["png", "jpg", "jpeg", "jfif", "webp", "bmp", "tif", "tiff", "ico", "gif", "apng"];
/// TRCC's own animations ("Theme.zt")
pub const TRCC: &str = "zt";
pub const VIDEOS: &[&str] = &["mp4", "m4v", "mov", "avi", "wmv", "mkv", "webm", "mpg", "mpeg", "ts", "3gp"];

pub enum Kind {
    Still,
    Loop,
}

fn low(p: &Path) -> String {
    p.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default()
}

pub fn known(p: &Path) -> bool {
    let e = low(p);
    PICTURES.contains(&e.as_str()) || VIDEOS.contains(&e.as_str()) || e == TRCC
}

/// Reads TRCC's format: a mark, the number of pictures, when each one ends (in ms), then the pictures.
fn trcc_pictures(b: &[u8]) -> Option<Vec<(Img, f64)>> {
    let num = |i: usize| Some(i32::from_le_bytes(b.get(i..i + 4)?.try_into().ok()?));
    if *b.first()? != 0xDC {
        return None;
    }
    let n = num(1)?.clamp(0, 20_000) as usize;
    let ends: Vec<i32> = (0..n).map(|k| num(5 + k * 4)).collect::<Option<_>>()?;
    let (mut at, mut before, mut out) = (5 + n * 4, 0, vec![]);
    for end in ends {
        // The last one is sometimes cut short.
        let Some(raw) = num(at).filter(|l| *l > 0).and_then(|l| b.get(at + 4..at + 4 + l as usize)) else { break };
        at += 4 + raw.len();
        let Ok(i) = image::load_from_memory(raw) else { break };
        let ms = (end - before).clamp(5, 5000);
        before = end.max(before);
        out.push((flat(&i.to_rgba8()), ms as f64 / 1000.0));
    }
    (!out.is_empty()).then_some(out)
}

pub fn load_still(p: &Path) -> Result<Img, String> {
    let i = image::ImageReader::open(p).map_err(|e| e.to_string())?.with_guessed_format().map_err(|e| e.to_string())?.decode().map_err(|e| e.to_string())?;
    Ok(flat(&i.to_rgba8()))
}

/// Transparent parts become black: that is off on the cooler's screen.
fn flat(i: &image::RgbaImage) -> Img {
    let px = i.pixels().flat_map(|p| [0, 1, 2].map(|k| (p[k] as u16 * p[3] as u16 / 255) as u8)).collect();
    Img { w: i.width() as usize, h: i.height() as usize, px }
}

/// Smaller or larger, averaging over all pixels that fall into one.
pub fn resize(s: &Img, w: usize, h: usize) -> Img {
    if (s.w, s.h) == (w, h) {
        return s.clone();
    }
    let buf = image::RgbImage::from_raw(s.w as u32, s.h as u32, s.px.clone()).unwrap();
    // Small pixel art stays crisp, everything else is smoothed.
    let how = if w >= s.w * 2 && s.w <= 200 { image::imageops::FilterType::Nearest } else { image::imageops::FilterType::Triangle };
    Img { w, h, px: image::imageops::resize(&buf, w as u32, h as u32, how).into_raw() }
}

/// The size a loop is kept in: short side 480 at most and 320 at least, both even.
fn target(w: usize, h: usize) -> (usize, usize) {
    let short = w.min(h).max(1);
    let want = short.clamp(320, 480) as f64;
    let k = if short < 320 { (320.0 / short as f64).ceil() } else { want / short as f64 };
    let even = |v: usize| (((v as f64 * k) / 2.0).round() as usize * 2).clamp(2, 1920);
    (even(w), even(h))
}

fn say(e: windows::core::Error) -> String {
    match e.code().0 as u32 {
        0xC00D36C4 | 0xC00D5212 | 0xC00D36B4 => "Windows cannot play this kind of video".into(),
        _ => e.message(),
    }
}

/// Turns `from` into `<to>.png` or `<to>.mp4` plus `<to>.jpg` as a small preview.
pub fn import(from: &Path, to: &Path, progress: &dyn Fn(f32)) -> Result<Kind, String> {
    let (mp4, png, thumb) = (to.with_extension("mp4"), to.with_extension("png"), to.with_extension("jpg"));
    let part = to.with_extension("part.mp4");
    let ext = low(from);
    if ext == TRCC {
        let f = std::fs::read(from).ok().and_then(|b| trcc_pictures(&b)).ok_or("this is not one of TRCC's animations")?;
        small(&f[f.len() / 3].0, &thumb)?;
        if f.len() == 1 {
            return keep(&f[0].0, &png);
        }
        let (w, h) = target(f[0].0.w, f[0].0.h);
        let fps = f.len() as f64 / f.iter().map(|x| x.1).sum::<f64>();
        let mut wr = Writer::create(&part, w, h, fps.clamp(5.0, 60.0), 10_000_000).map_err(say)?;
        for (k, (i, secs)) in f.iter().enumerate() {
            wr.add(&resize(i, w, h).px, *secs).map_err(say)?;
            progress(k as f32 / f.len() as f32);
        }
        wr.finish().map_err(say)?;
        std::fs::rename(&part, &mp4).map_err(|e| e.to_string())?;
        return Ok(Kind::Loop);
    }
    if PICTURES.contains(&ext.as_str()) {
        let open = || std::fs::File::open(from).map(std::io::BufReader::new).map_err(|e| e.to_string());
        let kind = image::ImageReader::open(from).map_err(|e| e.to_string())?.with_guessed_format().map_err(|e| e.to_string())?.format();
        let frames = match kind {
            Some(image::ImageFormat::Gif) => Some(image::codecs::gif::GifDecoder::new(open()?).map_err(|e| e.to_string())?.into_frames()),
            Some(image::ImageFormat::WebP) => {
                let d = image::codecs::webp::WebPDecoder::new(open()?).map_err(|e| e.to_string())?;
                if d.has_animation() { Some(d.into_frames()) } else { None }
            }
            Some(image::ImageFormat::Png) => {
                let d = image::codecs::png::PngDecoder::new(open()?).map_err(|e| e.to_string())?;
                if d.is_apng().unwrap_or(false) { Some(d.apng().map_err(|e| e.to_string())?.into_frames()) } else { None }
            }
            _ => None,
        };
        if let Some(frames) = frames {
            let mut out: Option<(Writer, usize, usize)> = None;
            let mut first: Option<(Img, f64)> = None;
            let mut n = 0usize;
            for f in frames {
                let f = match f {
                    Ok(f) => f,
                    Err(e) if n == 0 => return Err(e.to_string()),
                    Err(_) => break, // a GIF that is cut off still plays up to there
                };
                let (a, b) = f.delay().numer_denom_ms();
                // Browsers treat "no delay" as a tenth of a second, so everybody expects that.
                let secs = if a as f64 / b as f64 <= 10.0 { 0.1 } else { a as f64 / b as f64 / 1000.0 };
                let img = flat(f.buffer());
                n += 1;
                if n == 1 {
                    first = Some((img, secs));
                    continue;
                }
                if out.is_none() {
                    let (i, s) = first.as_ref().unwrap();
                    let (w, h) = target(i.w, i.h);
                    let mut wr = Writer::create(&part, w, h, (1.0 / secs).clamp(5.0, 60.0), 9_000_000).map_err(say)?;
                    wr.add(&resize(i, w, h).px, *s).map_err(say)?;
                    out = Some((wr, w, h));
                }
                let (wr, w, h) = out.as_mut().unwrap();
                wr.add(&resize(&img, *w, *h).px, secs).map_err(say)?;
                progress(1.0 - 1.0 / (1.0 + n as f32 / 40.0));
            }
            let (img, _) = first.ok_or("this file has no picture in it")?;
            small(&img, &thumb)?;
            if let Some((wr, ..)) = out {
                wr.finish().map_err(say)?;
                std::fs::rename(&part, &mp4).map_err(|e| e.to_string())?;
                return Ok(Kind::Loop);
            }
            return keep(&img, &png);
        }
        let img = load_still(from)?;
        small(&img, &thumb)?;
        return keep(&img, &png);
    }
    if !VIDEOS.contains(&ext.as_str()) {
        return Err("this kind of file is not supported".into());
    }
    let mut r = Reader::open(from).map_err(say)?;
    let (w0, h0) = r.size();
    let mut n = 0usize;
    let mut wr: Option<Writer> = None;
    // Already small enough: take it as it is.
    let copy = ext == "mp4" && w0.min(h0) <= 480 && w0.min(h0) >= 240;
    let (w, h) = target(w0, h0);
    let mut last: Option<(Img, f64)> = None;
    let mut mid = None;
    let mut stay = r.step;
    while let Some(f) = r.next().map_err(say)? {
        n += 1;
        if n == 1 || (f.at >= r.length * 0.3 && mid.is_none()) {
            if n > 1 {
                mid = Some(());
            }
            small(&f.img, &thumb)?;
            if copy && (mid.is_some() || r.length < 0.2) {
                break;
            }
        }
        if copy {
            continue;
        }
        if wr.is_none() {
            wr = Some(Writer::create(&part, w, h, (1.0 / r.step).clamp(5.0, 60.0), 8_000_000).map_err(say)?);
        }
        if let Some((img, at)) = last.take() {
            wr.as_mut().unwrap().add(&img.px, (f.at - at).clamp(0.001, 5.0)).map_err(say)?;
        }
        last = Some((resize(&f.img, w, h), f.at));
        stay = f.stay;
        if n % 10 == 0 {
            progress((f.at / r.length.max(0.1)).min(1.0) as f32);
        }
        if f.at > 1200.0 {
            break; // twenty minutes are plenty for a loop
        }
    }
    if n == 0 {
        return Err("this video has no pictures in it".into());
    }
    if copy {
        std::fs::copy(from, &mp4).map_err(|e| e.to_string())?;
        return Ok(Kind::Loop);
    }
    let mut wr = wr.unwrap();
    if let Some((img, _)) = last {
        wr.add(&img.px, stay).map_err(say)?;
    }
    wr.finish().map_err(say)?;
    std::fs::rename(&part, &mp4).map_err(|e| e.to_string())?;
    Ok(Kind::Loop)
}

fn keep(img: &Img, to: &Path) -> Result<Kind, String> {
    let k = (1280.0 / img.w.max(img.h) as f64).min(1.0);
    let i = resize(img, ((img.w as f64 * k) as usize).max(1), ((img.h as f64 * k) as usize).max(1));
    image::RgbImage::from_raw(i.w as u32, i.h as u32, i.px).unwrap().save(to).map_err(|e| e.to_string())?;
    Ok(Kind::Still)
}

/// A square preview, 160 pixels.
pub fn small(img: &Img, to: &Path) -> Result<(), String> {
    let s = img.w.min(img.h);
    let (x0, y0) = ((img.w - s) / 2, (img.h - s) / 2);
    let mut px = Vec::with_capacity(s * s * 3);
    for y in 0..s {
        let a = ((y0 + y) * img.w + x0) * 3;
        px.extend_from_slice(&img.px[a..a + s * 3]);
    }
    let i = resize(&Img { w: s, h: s, px }, 160, 160);
    std::fs::write(to, jpeg(&i, 85)).map_err(|e| e.to_string())
}

pub fn jpeg(i: &Img, quality: u8) -> Vec<u8> {
    let mut v = Vec::with_capacity(20_000);
    let mut e = jpeg_encoder::Encoder::new(&mut v, quality);
    if quality >= 90 {
        e.set_sampling_factor(jpeg_encoder::SamplingFactor::F_1_1);
    }
    let _ = e.encode(&i.px, i.w as u16, i.h as u16, jpeg_encoder::ColorType::Rgb);
    v
}

pub fn unjpeg(b: &[u8]) -> Option<Img> {
    let i = image::load_from_memory_with_format(b, image::ImageFormat::Jpeg).ok()?.to_rgb8();
    Some(Img { w: i.width() as usize, h: i.height() as usize, px: i.into_raw() })
}

/// A file name that is not taken yet, without its ending.
pub fn free_name(dir: &Path, from: &Path) -> PathBuf {
    let stem: String = from.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
    let clean: String = stem.chars().map(|c| if c.is_alphanumeric() || " -_()".contains(c) { c } else { '_' }).take(60).collect();
    let clean = if clean.trim().is_empty() { "picture".to_string() } else { clean.trim().to_string() };
    (1..).map(|n| dir.join(if n == 1 { clean.clone() } else { format!("{clean} {n}") })).find(|p| !["mp4", "png", "jpg"].iter().any(|e| p.with_extension(e).exists() || PathBuf::from(format!("{}.{e}", p.display())).exists())).unwrap()
}

#[cfg(test)]
mod tests {
    use super::*;
    fn dir(n: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("ivy-test-{n}-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        d
    }
    #[test]
    fn a_gif_becomes_a_loop_with_the_same_colors_and_length() {
        let d = dir("gif");
        let gif = d.join("three colors.gif");
        {
            let mut e = image::codecs::gif::GifEncoder::new(std::fs::File::create(&gif).unwrap());
            for c in [[220u8, 30, 30, 255], [30, 200, 40, 255], [30, 40, 220, 255]] {
                e.encode_frame(image::Frame::from_parts(image::RgbaImage::from_pixel(64, 48, image::Rgba(c)), 0, 0, image::Delay::from_numer_denom_ms(200, 1))).unwrap();
            }
        }
        let to = free_name(&d, &gif);
        assert!(matches!(import(&gif, &to, &|_| {}).unwrap(), Kind::Loop));
        let mut r = Reader::open(&to.with_extension("mp4")).unwrap();
        assert_eq!(r.size(), (448, 336));
        for round in 0..2 {
            let mut seen = vec![];
            while let Some(f) = r.next().unwrap() {
                let i = (f.img.w * f.img.h / 2 + f.img.w / 2) * 3;
                assert!((f.stay - 0.2).abs() < 0.01, "stays {}", f.stay);
                seen.push((f.at, [f.img.px[i], f.img.px[i + 1], f.img.px[i + 2]]));
            }
            assert_eq!(seen.len(), 3, "round {round}: {seen:?}");
            for ((at, c), (t, want)) in seen.iter().zip([(0.0, [220i32, 30, 30]), (0.2, [30, 200, 40]), (0.4, [30, 40, 220])]) {
                assert!((at - t).abs() < 0.02, "{seen:?}");
                assert!(c.iter().zip(want).all(|(a, b)| (*a as i32 - b).abs() < 22), "{c:?} should be {want:?}");
            }
            r.rewind().unwrap();
        }
        assert!(to.with_extension("jpg").exists());
        std::fs::remove_dir_all(d).unwrap();
    }
    #[test]
    fn trcc_animations() {
        let d = dir("zt");
        let mut b = vec![0xDCu8];
        b.extend(3i32.to_le_bytes());
        for end in [100i32, 250, 300] {
            b.extend(end.to_le_bytes());
        }
        for v in [10u8, 120, 240] {
            let j = jpeg(&Img { w: 320, h: 320, px: vec![v; 320 * 320 * 3] }, 95);
            b.extend((j.len() as i32).to_le_bytes());
            b.extend(j);
        }
        let f = trcc_pictures(&b).unwrap();
        assert_eq!(f.iter().map(|x| ((x.1 * 1000.0).round() as i32, x.0.w, (x.0.px[0] / 10) as i32)).collect::<Vec<_>>(), [(100, 320, 1), (150, 320, 12), (50, 320, 24)]);
        // Cut off in the middle: what is there still counts. Rubbish does not.
        assert_eq!(trcc_pictures(&b[..b.len() - 40]).unwrap().len(), 2);
        assert!(trcc_pictures(&[0xDC, 1, 0, 0]).is_none() && trcc_pictures(b"hello").is_none());
        let p = d.join("MINE.zt");
        std::fs::write(&p, &b).unwrap();
        assert!(matches!(import(&p, &free_name(&d, &p), &|_| {}).unwrap(), Kind::Loop));
        assert!(d.join("MINE.mp4").exists() && d.join("MINE.jpg").exists());
        std::fs::remove_dir_all(d).unwrap();
    }
    #[test]
    fn stills_and_nonsense() {
        let d = dir("still");
        let p = d.join("a.png");
        image::RgbaImage::from_pixel(50, 80, image::Rgba([200, 100, 50, 128])).save(&p).unwrap();
        let to = d.join("out");
        assert!(matches!(import(&p, &to, &|_| {}).unwrap(), Kind::Still));
        let i = load_still(&to.with_extension("png")).unwrap();
        assert_eq!((i.w, i.h, i.px[0]), (50, 80, 100));
        std::fs::write(d.join("bad.gif"), b"not a gif").unwrap();
        std::fs::write(d.join("bad.mp4"), b"not a video").unwrap();
        assert!(import(&d.join("bad.gif"), &to, &|_| {}).is_err());
        assert!(import(&d.join("bad.mp4"), &to, &|_| {}).is_err());
        assert!(import(&d.join("a.txt"), &to, &|_| {}).is_err());
        assert_ne!(free_name(&d, &p), d.join("a"));
        std::fs::remove_dir_all(d).unwrap();
    }
    #[test]
    fn sizes() {
        assert_eq!(target(1920, 1080), (854, 480));
        assert_eq!(target(1080, 1920), (480, 854));
        assert_eq!(target(320, 320), (320, 320));
        assert_eq!(target(64, 48), (448, 336));
    }
}
