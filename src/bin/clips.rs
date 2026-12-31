//! Checks a folder of videos: size, length, pictures, and how visible the jump at the loop is.
use ivy::video::Reader;
fn main() {
    let mut files: Vec<_> = std::fs::read_dir(std::env::args().nth(1).unwrap()).unwrap().flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|e| e == "mp4")).collect();
    files.sort();
    let all = std::sync::Mutex::new(files.clone().into_iter());
    let out = std::sync::Mutex::new(vec![]);
    std::thread::scope(|s| {
        for _ in 0..6 {
            s.spawn(|| loop {
                let Some(p) = ({ let mut a = all.lock().unwrap(); a.next() }) else { break };
                let name = p.file_stem().unwrap().to_string_lossy().to_string();
                let line = (|| -> windows::core::Result<(usize, f64, (usize, usize), f64, f64)> {
                    let mut r = Reader::open(&p)?;
                    let (mut n, mut end, mut first, mut last, mut usual) = (0, 0.0, None, None::<ivy::video::Img>, 0.0);
                    let diff = |a: &ivy::video::Img, b: &ivy::video::Img| a.px.iter().zip(&b.px).step_by(7).map(|(x, y)| (*x as f64 - *y as f64).abs()).sum::<f64>() / (a.px.len() / 7) as f64;
                    while let Some(f) = r.next()? {
                        n += 1;
                        end = f.at + f.stay;
                        if let Some(l) = &last { usual += diff(l, &f.img); }
                        first.get_or_insert_with(|| f.img.clone());
                        last = Some(f.img);
                    }
                    let seam = first.as_ref().zip(last.as_ref()).map(|(a, b)| diff(a, b)).unwrap_or(0.0);
                    Ok((n, end, r.size(), seam, usual / (n.max(2) - 1) as f64))
                })();
                out.lock().unwrap().push((name, line));
            });
        }
    });
    let mut out = out.into_inner().unwrap();
    out.sort_by(|a, b| a.0.cmp(&b.0));
    let ok: Vec<_> = out.iter().filter_map(|(n, r)| r.as_ref().ok().map(|r| (n, r))).collect();
    println!("{} readable, {} not", ok.len(), out.len() - ok.len());
    for (n, e) in out.iter().filter_map(|(n, r)| r.as_ref().err().map(|e| (n, e))) { println!("  {n}: {e}"); }
    let mut sizes = std::collections::BTreeMap::new();
    for (_, r) in &ok { *sizes.entry(r.2).or_insert(0) += 1; }
    println!("sizes {sizes:?}");
    let len: Vec<f64> = ok.iter().map(|r| r.1 .1).collect();
    println!("length {:.1} to {:.1} s, on average {:.1} s", len.iter().cloned().fold(1e9, f64::min), len.iter().cloned().fold(0.0, f64::max), len.iter().sum::<f64>() / len.len() as f64);
    let hard: Vec<_> = ok.iter().filter(|(_, r)| r.3 > 6.0 && r.3 > r.4 * 3.0).map(|(n, _)| n.as_str()).collect();
    println!("{} jump visibly where the loop starts over: {}", hard.len(), hard.join(" "));
}
