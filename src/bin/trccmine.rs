//! Brings over the user's own TRCC animations: `trccmine C:\TRCCCAP\Data\USBLCD\Theme320320 <library folder>`
//! Only reads from TRCC. Things already in the library are left alone.
use ivy::{media, overlay};
use std::path::Path;
fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let to = Path::new(&a[1]);
    std::fs::create_dir_all(to).unwrap();
    let mut dirs: Vec<_> = std::fs::read_dir(&a[0]).unwrap().flatten().map(|d| d.path()).filter(|d| d.join("Theme.zt").exists()).collect();
    dirs.sort();
    let mut plain = None;
    std::thread::scope(|s| {
        for part in dirs.chunks(dirs.len().div_ceil(4).max(1)) {
            s.spawn(move || for d in part {
                let name = d.file_name().unwrap().to_string_lossy().to_string();
                let out = to.join(&name);
                if out.with_extension("mp4").exists() { println!("{name}: already there"); continue }
                match media::import(&d.join("Theme.zt"), &out, &|_| {}) {
                    Ok(_) => { let mut r = ivy::video::Reader::open(&out.with_extension("mp4")).unwrap(); let (mut n, mut end) = (0, 0.0); while let Ok(Some(f)) = r.next() { n += 1; end = f.at + f.stay } println!("{name}: {n} pictures, {end:.1} s, {:?}", r.size()) }
                    Err(e) => println!("{name}: {e}"),
                }
            });
        }
    });
    for d in &dirs {
        let items = std::fs::read(d.join("config1.dc")).ok().and_then(|b| overlay::from_trcc(&b)).unwrap_or_default();
        let text = items.iter().map(|i| format!("{} {:.0},{:.0} {:.0}px {}", if i.what == "text" { &i.text } else { &i.what }, i.x, i.y, i.size, i.color)).collect::<Vec<_>>().join(" | ");
        if plain.as_ref() != Some(&text) { println!("numbers from {} on: {}", d.file_name().unwrap().to_string_lossy(), if text.is_empty() { "none" } else { &text }); plain = Some(text) }
    }
}
