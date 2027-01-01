//! Listens to what the PC is playing, or to a microphone, and turns it into numbers. Nothing of
//! it is kept or sent anywhere: the newest numbers take the place of the ones before.
use crate::modes::Audio;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use windows::core::Result;
use windows::Win32::Media::Audio::*;
use windows::Win32::System::Com::*;

/// Which microphone, and how quiet a sound still counts.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct SoundCfg {
    /// the lights listen to the microphone. Only the preset for it switches this on.
    pub mic: bool,
    /// Windows' own name for it; empty = the one Windows uses
    pub device: String,
    /// 0..100
    pub boost: f32,
}
impl Default for SoundCfg {
    fn default() -> Self {
        SoundCfg { mic: false, device: String::new(), boost: 50.0 }
    }
}
impl SoundCfg {
    pub fn tidy(&mut self) {
        self.boost = if self.boost.is_finite() { self.boost.clamp(0.0, 100.0) } else { 50.0 };
        if self.device.len() > 200 {
            self.device.clear();
        }
    }
}

/// How a microphone is doing, for the page.
#[derive(Clone, Default, PartialEq, serde::Serialize)]
pub struct MicState {
    /// "denied": Windows keeps it from programs; "none": there is none; else what Windows said
    pub error: Option<String>,
    /// the chosen one is not there, so Windows' own is used
    pub gone: bool,
}

#[derive(Clone, Default)]
pub struct Listener {
    pub want: Arc<AtomicBool>,
    pub latest: Arc<Mutex<Audio>>,
    /// set for a microphone; else what the PC plays
    pub mic: Option<Arc<Mutex<SoundCfg>>>,
    pub state: Arc<Mutex<MicState>>,
}

impl Listener {
    /// What the PC plays.
    pub fn start() -> Listener {
        Listener::begin(None)
    }

    /// A microphone. It is opened only while it is wanted.
    pub fn microphone() -> Listener {
        Listener::begin(Some(Default::default()))
    }

    fn begin(mic: Option<Arc<Mutex<SoundCfg>>>) -> Listener {
        let l = Listener { mic, ..Default::default() };
        let (want, latest, mic, state) = (l.want.clone(), l.latest.clone(), l.mic.clone(), l.state.clone());
        std::thread::Builder::new()
            .name(if mic.is_some() { "mic" } else { "audio" }.into())
            .spawn(move || {
                unsafe {
                    let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
                }
                loop {
                    if !want.load(Relaxed) {
                        std::thread::sleep(Duration::from_millis(60));
                        continue;
                    }
                    if let Err(e) = listen(&want, &latest, mic.as_deref(), &state) {
                        // Not found is "none"; access denied is a switch in Windows' settings.
                        let why = match e.code().0 as u32 {
                            0x8007_0005 => "denied".into(),
                            0x8007_0490 => "none".into(),
                            _ => e.message(),
                        };
                        state.lock().unwrap().error = Some(why);
                        std::thread::sleep(Duration::from_millis(500));
                    }
                    let id = latest.lock().unwrap().beat_id;
                    *latest.lock().unwrap() = Audio { beat_id: id, ..Default::default() };
                }
            })
            .unwrap();
        l
    }
}

fn id_of(d: &IMMDevice) -> Result<String> {
    unsafe {
        let id = d.GetId()?;
        let s = id.to_string().unwrap_or_default();
        CoTaskMemFree(Some(id.0 as *const _));
        Ok(s)
    }
}

/// What to listen to now, and whether the chosen microphone is missing.
fn source(en: &IMMDeviceEnumerator, mic: Option<&Mutex<SoundCfg>>) -> Result<(IMMDevice, bool)> {
    unsafe {
        let Some(mic) = mic else { return Ok((en.GetDefaultAudioEndpoint(eRender, eConsole)?, false)) };
        let chosen = mic.lock().unwrap().device.clone();
        if !chosen.is_empty() {
            let there = en.GetDevice(&windows::core::HSTRING::from(chosen)).ok().filter(|d| d.GetState().is_ok_and(|s| s == DEVICE_STATE_ACTIVE));
            if let Some(d) = there {
                return Ok((d, false));
            }
        }
        let gone = !mic.lock().unwrap().device.is_empty();
        Ok((en.GetDefaultAudioEndpoint(eCapture, eConsole)?, gone))
    }
}

#[derive(Clone, Debug, PartialEq, serde::Serialize)]
pub struct Mic {
    pub id: String,
    pub name: String,
    /// the one Windows uses
    pub usual: bool,
}

/// The microphones that are plugged in. Only their names are looked up; none is opened.
pub fn microphones() -> Vec<Mic> {
    use windows::Win32::Foundation::PROPERTYKEY;
    use windows::Win32::System::Com::StructuredStorage::PropVariantToStringAlloc;
    // PKEY_Device_FriendlyName
    const NAME: PROPERTYKEY = PROPERTYKEY { fmtid: windows::core::GUID::from_u128(0xa45c254e_df1c_4efd_8020_67d146a850e0), pid: 14 };
    let all = || -> Result<Vec<Mic>> {
        unsafe {
            let en: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
            let usual = en.GetDefaultAudioEndpoint(eCapture, eConsole).and_then(|d| id_of(&d)).unwrap_or_default();
            let list = en.EnumAudioEndpoints(eCapture, DEVICE_STATE_ACTIVE)?;
            let mut out = vec![];
            for i in 0..list.GetCount()? {
                let d = list.Item(i)?;
                let id = id_of(&d)?;
                let value = d.OpenPropertyStore(STGM_READ)?.GetValue(&NAME)?;
                let text = PropVariantToStringAlloc(&value)?;
                let name = text.to_string().unwrap_or_default();
                CoTaskMemFree(Some(text.0 as *const _));
                out.push(Mic { usual: id == usual, id, name });
            }
            Ok(out)
        }
    };
    all().unwrap_or_default()
}

/// Runs until nobody wants it, or until there is something else to listen to.
fn listen(want: &AtomicBool, latest: &Mutex<Audio>, mic: Option<&Mutex<SoundCfg>>, state: &Mutex<MicState>) -> Result<()> {
    unsafe {
        let en: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
        let (dev, gone) = source(&en, mic)?;
        let id = id_of(&dev)?;
        let client: IAudioClient = dev.Activate(CLSCTX_ALL, None)?;
        let fmt = client.GetMixFormat()?;
        let (ch, rate, bits) = ((*fmt).nChannels as usize, (*fmt).nSamplesPerSec, (*fmt).wBitsPerSample);
        let r = client.Initialize(AUDCLNT_SHAREMODE_SHARED, if mic.is_some() { 0 } else { AUDCLNT_STREAMFLAGS_LOOPBACK }, 1_000_000, 0, fmt, None);
        CoTaskMemFree(Some(fmt as *const _));
        r?;
        let cap: IAudioCaptureClient = client.GetService()?;
        client.Start()?;
        *state.lock().unwrap() = MicState { error: None, gone };
        let mut an = Analyser::new(rate as f32);
        an.out.beat_id = latest.lock().unwrap().beat_id;
        let (mut tick, mut check, mut heard) = (Instant::now(), Instant::now(), Instant::now());
        while want.load(Relaxed) {
            while cap.GetNextPacketSize()? > 0 {
                let (mut data, mut n, mut flags) = (std::ptr::null_mut(), 0u32, 0u32);
                cap.GetBuffer(&mut data, &mut n, &mut flags, None, None)?;
                heard = Instant::now();
                let silent = flags & AUDCLNT_BUFFERFLAGS_SILENT.0 as u32 != 0 || data.is_null();
                for i in 0..n as usize {
                    let get = |c: usize| -> f32 {
                        if silent {
                            0.0
                        } else if bits == 32 {
                            (data as *const f32).add(i * ch + c).read_unaligned()
                        } else {
                            (data as *const i16).add(i * ch + c).read_unaligned() as f32 / 32768.0
                        }
                    };
                    let l = get(0);
                    an.push(l, if ch > 1 { get(1) } else { l });
                }
                cap.ReleaseBuffer(n)?;
            }
            // Windows sends nothing at all while nothing plays.
            if heard.elapsed() > Duration::from_millis(60) {
                for _ in 0..rate / 100 {
                    an.push(0.0, 0.0);
                }
            }
            let dt = tick.elapsed().as_secs_f32();
            if dt >= 0.011 {
                tick = Instant::now();
                an.boost = mic.map(|m| m.lock().unwrap().boost);
                an.analyse(dt);
                *latest.lock().unwrap() = an.out.clone();
            }
            // Another output, or another microphone: picked by hand, so it should be quick.
            if check.elapsed() > Duration::from_millis(if mic.is_some() { 400 } else { 2000 }) {
                check = Instant::now();
                if id_of(&source(&en, mic)?.0)? != id {
                    break;
                }
            }
            std::thread::sleep(Duration::from_millis(6));
        }
        let _ = client.Stop();
        Ok(())
    }
}

const N: usize = 2048;
const LONG: usize = 8192;

pub struct Analyser {
    rate: f32,
    ring: Vec<f32>,
    side: Vec<(f32, f32)>,
    at: usize,
    win: Vec<f32>,
    long: Vec<f32>,
    prev: Vec<f32>,
    /// loudest thing heard lately; everything is measured against it
    top: f32,
    top_rms: f32,
    top_chroma: f32,
    /// loudest and quietest the kick drum's range has been lately
    low_hi: f32,
    low_lo: f32,
    flux: f32,
    since: f32,
    turn: u32,
    /// set for a microphone, 0..100: how quiet a sound still counts
    pub boost: Option<f32>,
    /// what a microphone hears all the time: fans, hum, hiss
    noise: Vec<f32>,
    pub out: Audio,
}

impl Analyser {
    pub fn new(rate: f32) -> Analyser {
        let hann = |n: usize| (0..n).map(|i| 0.5 - 0.5 * (std::f32::consts::TAU * i as f32 / n as f32).cos()).collect();
        Analyser { rate, ring: vec![0.0; LONG], side: vec![(0.0, 0.0); LONG], at: 0, win: hann(N), long: hann(LONG), prev: vec![0.0; N / 2], top: 0.0, top_rms: 0.0, top_chroma: 0.0, low_hi: 0.0, low_lo: 0.0, flux: 0.0, since: 1.0, turn: 0, boost: None, noise: vec![0.0; N / 2], out: Audio::default() }
    }

    pub fn push(&mut self, l: f32, r: f32) {
        self.ring[self.at] = (l + r) * 0.5;
        self.side[self.at] = (l, r);
        self.at = (self.at + 1) % LONG;
    }

    fn spectrum(&self, n: usize, win: &[f32]) -> Vec<f32> {
        let mut re: Vec<f32> = (0..n).map(|i| self.ring[(self.at + LONG - n + i) % LONG] * win[i]).collect();
        let mut im = vec![0.0; n];
        fft(&mut re, &mut im);
        (0..n / 2).map(|i| re[i].hypot(im[i]) * 4.0 / n as f32).collect()
    }

    pub fn analyse(&mut self, dt: f32) {
        let mut mag = self.spectrum(N, &self.win);
        let hz = self.rate / N as f32;
        // What the PC plays is silent when nothing plays, a room never is. So a microphone's sound
        // is not made as loud as it gets: below a level of its own it stays dark. That is this many
        // times as loud as for the PC: ten in the middle of the slider, one at its end.
        let least = self.boost.map_or(1.0, |b| 10f32.powf((100.0 - b) / 50.0));
        if self.boost.is_some() {
            for (m, n) in mag.iter_mut().zip(&mut self.noise) {
                // Learned within seconds, and no more than a room's noise can be, or loud music
                // would count as noise, too.
                *n += (m.min(0.0015 * least) - *n) * (dt / if *m < *n { 0.4 } else { 6.0 }).min(1.0);
                *m = (*m - *n * 1.6).max(0.0);
            }
        }
        let fade = |x: f32, now: f32, floor: f32| (x - x * (dt / 7.0)).max(now).max(floor);

        // Loudness left and right, over the last 25 ms.
        let m = (self.rate * 0.025) as usize;
        let (mut l, mut r) = (0.0f32, 0.0f32);
        for i in 1..=m {
            let s = self.side[(self.at + LONG - i) % LONG];
            l += s.0 * s.0;
            r += s.1 * s.1;
        }
        let (l, r) = ((l / m as f32).sqrt(), (r / m as f32).sqrt());
        self.top_rms = fade(self.top_rms, l.max(r), 0.004 * least);
        let o = &mut self.out;
        o.left = (l / self.top_rms).powf(0.8);
        o.right = (r / self.top_rms).powf(0.8);
        o.level = (o.left + o.right) * 0.5;

        // 24 bands from 40 Hz to 14 kHz. Highs are quieter in music, so they get a lift.
        let edge = |k: f32| 40.0 * (14000.0f32 / 40.0).powf(k / 24.0);
        let mut raw = [0.0f32; 24];
        for (k, b) in raw.iter_mut().enumerate() {
            let (a, z) = (edge(k as f32) / hz, edge(k as f32 + 1.0) / hz);
            let (ia, iz) = (a.floor() as usize, (z.ceil() as usize).max(a.floor() as usize + 1).min(N / 2));
            let peak = mag[ia.min(N / 2 - 1)..iz].iter().cloned().fold(0.0, f32::max);
            *b = peak * (edge(k as f32) / 100.0).powf(0.55).max(0.8);
        }
        let loud = raw.iter().cloned().fold(0.0, f32::max);
        self.top = fade(self.top, loud, 0.002 * least);
        for (b, v) in o.bands.iter_mut().zip(raw) {
            *b = (1.0 + 20.0 * (v / self.top).max(1e-5).log10() / 38.0).clamp(0.0, 1.0);
        }
        let quiet = loud < 0.0004 * least;
        if quiet {
            o.bands = [0.0; 24];
            o.left = 0.0;
            o.right = 0.0;
            o.level = 0.0;
        }
        let low = o.bands[..6].iter().cloned().fold(0.0, f32::max);
        o.bass = ((low - 0.35) / 0.65).clamp(0.0, 1.0);
        // How hard the bass hits. Techno is loud all the time, so what counts is not how loud the
        // kick drum's range is, but how far it stands out of its own last seconds.
        let low = (((35.0 / hz) as usize).max(1)..=(130.0 / hz) as usize).map(|i| mag[i] * mag[i]).sum::<f32>().sqrt();
        self.low_hi = (self.low_hi - self.low_hi * (dt / 5.0)).max(low);
        self.low_lo += (low - self.low_lo) * (dt / if low < self.low_lo { 0.05 } else { 2.5 }).min(1.0);
        let span = (self.low_hi - self.low_lo).max(self.low_hi * 0.35).max(1e-5);
        // Music with hardly any bass must not flash with the little there is.
        let there = (self.low_hi / (self.top * 0.25)).min(1.0);
        o.punch = if quiet { 0.0 } else { ((low - self.low_lo) / span).clamp(0.0, 1.0) * there };
        let (mut a, mut b) = (0.0, 1e-6);
        for (k, v) in o.bands.iter().enumerate() {
            a += k as f32 / 23.0 * v * v;
            b += v * v;
        }
        if !quiet {
            o.bright += ((a / b).clamp(0.0, 1.0) - o.bright) * (dt / 0.12).min(1.0);
        }

        // A beat is a sudden rise in the low end, clearly above the usual coming and going.
        let (from, to) = ((30.0 / hz) as usize, (170.0 / hz) as usize + 1);
        let rise: f32 = (from..=to).map(|i| (mag[i] - self.prev[i]).max(0.0)).sum::<f32>() / self.top.max(1e-4);
        self.prev.copy_from_slice(&mag);
        self.since += dt;
        o.beat *= (-dt / 0.13).exp();
        if rise > self.flux * 2.1 + 0.07 && self.since > 0.24 && o.bass > 0.3 {
            o.beat_id = o.beat_id.wrapping_add(1);
            o.beat = 1.0;
            self.since = 0.0;
        }
        self.flux += (rise - self.flux) * (dt / 0.9).min(1.0);

        // Notes need a longer listen; four times less often is plenty.
        self.turn += 1;
        if self.turn % 4 == 0 {
            let mag = self.spectrum(LONG, &self.long);
            let hz = self.rate / LONG as f32;
            let mut ch = [0.0f32; 12];
            for i in (110.0 / hz) as usize..(1800.0 / hz) as usize {
                // Only peaks count, not the slopes next to them.
                if mag[i] > mag[i - 1] && mag[i] >= mag[i + 1] {
                    let note = 12.0 * (i as f32 * hz / 440.0).log2() + 69.0;
                    let k = 1.0 - ((note - note.round()).abs() * 2.0).min(1.0) * 0.5;
                    ch[note.round().rem_euclid(12.0) as usize % 12] += mag[i] * k;
                }
            }
            let best = ch.iter().cloned().fold(0.0, f32::max);
            self.top_chroma = (self.top_chroma * 0.985).max(best).max(0.002);
            for (c, v) in self.out.chroma.iter_mut().zip(ch) {
                *c = if quiet { 0.0 } else { (v / self.top_chroma).min(1.0) };
            }
        }
    }
}

/// In-place radix-2 FFT.
fn fft(re: &mut [f32], im: &mut [f32]) {
    let n = re.len();
    let mut j = 0;
    for i in 1..n {
        let mut bit = n >> 1;
        while j & bit != 0 {
            j ^= bit;
            bit >>= 1;
        }
        j |= bit;
        if i < j {
            re.swap(i, j);
            im.swap(i, j);
        }
    }
    let mut len = 2;
    while len <= n {
        let ang = -std::f64::consts::TAU / len as f64;
        let tw: Vec<(f32, f32)> = (0..len / 2).map(|k| ((ang * k as f64).cos() as f32, (ang * k as f64).sin() as f32)).collect();
        for s in (0..n).step_by(len) {
            for (k, (c, d)) in tw.iter().enumerate() {
                let (a, b) = (s + k, s + k + len / 2);
                let (x, y) = (re[b] * c - im[b] * d, re[b] * d + im[b] * c);
                re[b] = re[a] - x;
                im[b] = im[a] - y;
                re[a] += x;
                im[a] += y;
            }
        }
        len <<= 1;
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    pub(crate) fn run(an: &mut Analyser, secs: f32, f: impl Fn(f32) -> f32) -> Vec<Audio> {
        let step = 576;
        let mut res = vec![];
        let mut i = 0usize;
        while (i as f32) < secs * 48000.0 {
            for _ in 0..step {
                let v = f(i as f32 / 48000.0);
                an.push(v, v);
                i += 1;
            }
            an.analyse(step as f32 / 48000.0);
            res.push(an.out.clone());
        }
        res
    }
    #[test]
    fn hears_a_tone_in_the_right_place() {
        let mut an = Analyser::new(48000.0);
        let o = run(&mut an, 1.0, |t| 0.3 * (t * 440.0 * std::f32::consts::TAU).sin()).pop().unwrap();
        let k = (0..24).max_by(|a, b| o.bands[*a].total_cmp(&o.bands[*b])).unwrap();
        let want = ((440.0f32 / 40.0).ln() / 350f32.ln() * 24.0) as usize;
        assert!(k.abs_diff(want) <= 1, "band {k}, expected {want}");
        assert!(o.chroma[9] > 0.9, "A should win: {:?}", o.chroma);
        assert!(o.chroma.iter().enumerate().all(|(i, v)| i == 9 || *v < 0.3), "{:?}", o.chroma);
    }
    #[test]
    fn counts_kicks_at_any_volume() {
        for vol in [0.8, 0.05] {
            let mut an = Analyser::new(48000.0);
            // 120 kicks a minute with a steady chord on top.
            let f = move |t: f32| {
                let p = t % 0.5;
                let chord = 0.12 * ((t * 330.0 * 6.283).sin() + (t * 392.0 * 6.283).sin());
                vol * ((p * 55.0 * 6.283).sin() * (-p * 14.0).exp() + chord)
            };
            let o = run(&mut an, 10.0, f);
            let n = o.last().unwrap().beat_id;
            assert!((18..=22).contains(&n), "heard {n} of 20 beats at volume {vol}");
        }
    }
    /// A techno track, pressed to full loudness: kicks, a rolling bass between them, and hats.
    pub(crate) fn techno(t: f32) -> f32 {
        let (beat, tau) = (60.0 / 132.0, std::f32::consts::TAU);
        let (p, q) = (t % beat, t % (beat / 4.0));
        let kick = (tau * (48.0 * p + 9.0 * (1.0 - (-p * 30.0).exp()))).sin() * (-p * 9.0).exp();
        let bass = (tau * 55.0 * t).sin() * (-q * 9.0).exp() * if p < beat / 4.0 { 0.0 } else { 0.5 };
        let hat = ((t * 91_733.0).sin() * 43_758.547).fract() * (-((t + beat / 2.0) % beat) * 28.0).exp() * 0.25;
        let pad = 0.16 * ((tau * 220.0 * t).sin() + (tau * 331.0 * t).sin() + (tau * 1320.0 * t).sin() * 0.6);
        ((kick * 1.5 + bass + hat + pad) * 1.6).tanh() * 0.9
    }
    #[test]
    fn a_kick_stands_out_of_loud_techno() {
        let mut an = Analyser::new(48000.0);
        run(&mut an, 4.0, techno);
        let beat = 60.0 / 132.0;
        let o = run(&mut an, beat * 16.0, techno);
        // `run` starts its clock anew, so the beats lie at whole multiples.
        let (mut on, mut off) = (vec![], vec![]);
        for (i, a) in o.iter().enumerate() {
            let p = (i as f32 * 0.012) % beat;
            if (0.05..0.12).contains(&p) { on.push(a.punch) } else if (0.3..0.42).contains(&p) { off.push(a.punch) }
        }
        let mean = |v: &[f32]| v.iter().sum::<f32>() / v.len() as f32;
        assert!(mean(&on) > mean(&off) * 2.0 && mean(&on) > 0.7, "kick {} between {}", mean(&on), mean(&off));
        // A tone that only hums along is no hit.
        let mut an = Analyser::new(48000.0);
        let hum = run(&mut an, 12.0, |t| 0.5 * (t * 60.0 * 6.283).sin()).pop().unwrap();
        assert!(hum.punch < 0.1 && hum.bass > 0.8, "{}", hum.punch);
    }
    /// A room is never silent: fans and hum stay dark with a microphone, clapping and music do
    /// not, and the slider decides how quiet a sound may be.
    #[test]
    fn a_microphone_ignores_the_room() {
        let hiss = |t: f32| ((t * 91_733.0).sin() * 43_758.547).fract() * 0.004 + 0.003 * (t * 100.0 * 6.283).sin();
        let most = |o: &[Audio]| o.iter().flat_map(|a| a.bands).fold(0.0, f32::max);
        let mic = |boost: f32| {
            let mut an = Analyser::new(48000.0);
            an.boost = Some(boost);
            an
        };
        let mut an = mic(50.0);
        let room = run(&mut an, 6.0, hiss);
        assert!(most(&room[250..]) < 0.15 && room[250..].iter().all(|a| a.punch < 0.1), "{}", most(&room[250..]));
        // The same noise as sound of the PC lights up everything.
        assert!(most(&run(&mut Analyser::new(48000.0), 6.0, hiss)[250..]) > 0.9);
        // Music out of a speaker, over that noise: the kicks are found.
        let o = run(&mut an, 13.0, |t| hiss(t) + 0.15 * techno(t));
        // Ten seconds of it, once it has got used to how loud the music is.
        let beats = o.last().unwrap().beat_id - o[250].beat_id;
        assert!(most(&o[250..]) > 0.9 && (20..=25).contains(&beats), "{beats} beats instead of 22");
        // A quiet voice counts more the further the slider is to the right.
        let voice = |boost: f32| most(&run(&mut mic(boost), 2.0, |t| hiss(t) + 0.012 * (t * 220.0 * 6.283).sin() * (0.5 + 0.5 * (t * 20.0).sin()))[60..]);
        let all = [voice(0.0), voice(50.0), voice(100.0)];
        assert!(all[0] < all[1] && all[1] < all[2] && all[2] > 0.9, "{all:?}");
    }

    /// `cargo test --lib -- --ignored --nocapture real_microphone` opens the usual one for three seconds
    /// and prints how loud it is, nothing else.
    #[test]
    #[ignore]
    fn real_microphone() {
        unsafe { let _ = CoInitializeEx(None, COINIT_MULTITHREADED); }
        for m in microphones() {
            println!("{}{}", m.name, if m.usual { "  (the one Windows uses)" } else { "" });
        }
        let l = Listener::microphone();
        // IVY_BOOST=100 for a very quiet one
        l.mic.as_ref().unwrap().lock().unwrap().boost = std::env::var("IVY_BOOST").ok().and_then(|b| b.parse().ok()).unwrap_or(50.0);
        l.want.store(true, Relaxed);
        for _ in 0..10 {
            std::thread::sleep(Duration::from_millis(300));
            let a = l.latest.lock().unwrap().clone();
            println!("level {:.2} punch {:.2} bands {}", a.level, a.punch, a.bands.iter().map(|b| char::from(b'0' + (b * 9.0) as u8)).collect::<String>());
        }
        println!("error {:?}", l.state.lock().unwrap().error);
        l.want.store(false, Relaxed);
        std::thread::sleep(Duration::from_millis(200));
    }
    #[test]
    fn silence_is_dark() {
        let mut an = Analyser::new(48000.0);
        run(&mut an, 1.0, |t| (t * 700.0).sin());
        let o = run(&mut an, 1.0, |_| 0.0).pop().unwrap();
        assert!(o.level == 0.0 && o.bass == 0.0 && o.bands.iter().all(|b| *b == 0.0));
    }
}
