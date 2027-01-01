//! Pictures of one's own for the themes of the window: `data/pictures/<theme>.png` or `.gif`.
//! They stay on this PC: the folder is never uploaded.
use std::path::{Path, PathBuf};

const MOST: u32 = 720;
const GIF_MOST: u64 = 16_000_000;

fn dir() -> PathBuf {
    crate::config::dir().join("pictures")
}

fn plain(id: &str) -> bool {
    !id.is_empty() && id.len() <= 24 && id.bytes().all(|b| b.is_ascii_alphanumeric())
}

fn file_in(dir: &Path, id: &str) -> Option<PathBuf> {
    plain(id).then(|| ["png", "gif"].map(|e| dir.join(format!("{id}.{e}"))).into_iter().find(|p| p.is_file())).flatten()
}

/// The picture of a theme, if it has one.
pub fn file(id: &str) -> Option<PathBuf> {
    file_in(&dir(), id)
}

/// Which themes have one, and when it was put there: the page asks anew when that changes.
pub fn list() -> serde_json::Value {
    let mut v = serde_json::Map::new();
    for p in std::fs::read_dir(dir()).into_iter().flatten().flatten().map(|f| f.path()) {
        let Some(id) = p.file_stem().and_then(|s| s.to_str()).filter(|s| plain(s)) else { continue };
        if file(id).as_deref() == Some(&p) {
            let at = p.metadata().and_then(|m| m.modified()).ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map_or(0, |d| d.as_millis() as u64);
            v.insert(id.into(), at.into());
        }
    }
    v.into()
}

/// Takes a copy, made smaller if it is big. Transparent parts stay transparent, GIFs keep moving.
pub fn set(id: &str, from: &Path) -> Result<(), String> {
    set_in(&dir(), id, from)
}

fn set_in(dir: &Path, id: &str, from: &Path) -> Result<(), String> {
    if !plain(id) {
        return Err("no such theme".into());
    }
    let text = |e: std::io::Error| e.to_string();
    let read = image::ImageReader::open(from).map_err(text)?.with_guessed_format().map_err(text)?;
    let gif = read.format() == Some(image::ImageFormat::Gif) && from.metadata().map_or(false, |m| m.len() <= GIF_MOST);
    let pic = read.decode().map_err(|e| e.to_string())?;
    std::fs::create_dir_all(dir).map_err(text)?;
    // Made beside the old one first, so a full disk does not cost the picture that was there.
    let part = dir.join(format!("{id}.part"));
    if gif {
        std::fs::copy(from, &part).map_err(text)?;
    } else {
        let pic = if pic.width().max(pic.height()) > MOST { pic.resize(MOST, MOST, image::imageops::FilterType::Lanczos3) } else { pic };
        pic.to_rgba8().save_with_format(&part, image::ImageFormat::Png).map_err(|e| e.to_string())?;
    }
    while let Some(old) = file_in(dir, id) {
        std::fs::remove_file(old).map_err(text)?;
    }
    std::fs::rename(&part, dir.join(format!("{id}.{}", if gif { "gif" } else { "png" }))).map_err(text)
}

pub fn remove(id: &str) {
    while let Some(p) = file(id) {
        if std::fs::remove_file(p).is_err() {
            break;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_picture_is_kept_small_and_see_through() {
        let d = std::env::temp_dir().join(format!("ivy-pictures-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let from = d.join("big one.png");
        image::RgbaImage::from_fn(1500, 600, |x, _| image::Rgba([200, 20, 90, if x < 700 { 0 } else { 255 }])).save(&from).unwrap();
        set_in(&d, "trixie", &from).unwrap();
        let p = image::open(file_in(&d, "trixie").unwrap()).unwrap().to_rgba8();
        assert_eq!(p.dimensions(), (720, 288));
        assert_eq!((p.get_pixel(5, 5)[3], p.get_pixel(700, 5)[3]), (0, 255));
        // A GIF takes its place and stays a GIF.
        let gif = d.join("a.gif");
        image::RgbaImage::from_pixel(8, 8, image::Rgba([1, 2, 3, 255])).save(&gif).unwrap();
        set_in(&d, "trixie", &gif).unwrap();
        assert_eq!(file_in(&d, "trixie").unwrap(), d.join("trixie.gif"));
        assert!(!d.join("trixie.png").exists());
        // Nonsense leaves what is there alone.
        std::fs::write(d.join("x.png"), b"no picture").unwrap();
        assert!(set_in(&d, "trixie", &d.join("x.png")).is_err());
        assert!(set_in(&d, "../trixie", &from).is_err() && file_in(&d, "../a").is_none());
        assert!(file_in(&d, "trixie").is_some());
        let _ = std::fs::remove_dir_all(d);
    }
}
