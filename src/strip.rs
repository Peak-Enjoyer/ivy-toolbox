//! Owns the USB connection: connects, reconnects, sends the newest frame and nothing else.
use crate::hid::Device;
use crate::output::segments;
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

#[derive(Clone, PartialEq, Debug)]
pub enum Job {
    /// Leave the light alone (SyncLight is using it).
    Nothing,
    /// One colour per lamp in wired order, and the most segments per frame.
    Frame(Vec<[u8; 3]>, usize),
    /// An animation stored in the controller: kind (2 = moving, 3 = sound), number, speed or sensitivity.
    Chip(u8, u8, u8),
}

#[derive(Clone, Default, Debug)]
pub struct State {
    pub connected: bool,
    pub lamps: usize,
    pub inches: usize,
    pub firmware: String,
    /// The button on the light was pressed, so it does its own thing until we take over again.
    pub button: bool,
    pub fps: f32,
}

struct Slot {
    job: Job,
    seq: u64,
    stop: bool,
    take_back: bool,
}

#[derive(Clone)]
pub struct Strip {
    slot: Arc<(Mutex<Slot>, Condvar)>,
    pub state: Arc<Mutex<State>>,
    done: Arc<(Mutex<bool>, Condvar)>,
}

impl Strip {
    /// Takes everything and lights nothing.
    #[cfg(test)]
    pub fn none() -> Strip {
        Strip { slot: Arc::new((Mutex::new(Slot { job: Job::Nothing, seq: 0, stop: false, take_back: false }), Condvar::new())), state: Default::default(), done: Default::default() }
    }

    pub fn start() -> Strip {
        let s = Strip {
            slot: Arc::new((Mutex::new(Slot { job: Job::Nothing, seq: 0, stop: false, take_back: false }), Condvar::new())),
            state: Default::default(),
            done: Default::default(),
        };
        let me = s.clone();
        std::thread::Builder::new().name("strip".into()).spawn(move || me.run()).unwrap();
        s
    }

    pub fn put(&self, job: Job) {
        let mut s = self.slot.0.lock().unwrap();
        s.job = job;
        s.seq += 1;
        self.slot.1.notify_one();
    }

    pub fn take_back(&self) {
        self.slot.0.lock().unwrap().take_back = true;
    }

    /// Lights out, then done. Waits a moment so it also works while Windows shuts down.
    pub fn stop(&self) {
        {
            let mut s = self.slot.0.lock().unwrap();
            s.stop = true;
            self.slot.1.notify_one();
        }
        let g = self.done.0.lock().unwrap();
        let _ = self.done.1.wait_timeout_while(g, Duration::from_millis(900), |d| !*d);
    }

    fn run(&self) {
        let mut dev: Option<Device> = None;
        let mut retry = Instant::now();
        let mut seen = 0u64;
        let mut last: Option<(Vec<[u8; 5]>, Instant)> = None;
        let mut chip: Option<Job> = None;
        let (mut count, mut since) = (0u32, Instant::now());
        loop {
            let (job, stop, back) = {
                let g = self.slot.0.lock().unwrap();
                let (mut g, _) = self.slot.1.wait_timeout_while(g, Duration::from_millis(200), |s| s.seq == seen && !s.stop).unwrap();
                seen = g.seq;
                (g.job.clone(), g.stop, std::mem::take(&mut g.take_back))
            };
            if stop {
                if let (Some(d), false) = (&mut dev, job == Job::Nothing) {
                    let n = self.state.lock().unwrap().lamps.clamp(1, 254) as u8;
                    for _ in 0..4 {
                        d.send_frame(&[[1, 0, 0, 0, n]]);
                        std::thread::sleep(Duration::from_millis(20));
                    }
                }
                *self.done.0.lock().unwrap() = true;
                self.done.1.notify_all();
                return;
            }
            if job == Job::Nothing {
                if dev.take().is_some() {
                    self.state.lock().unwrap().connected = false;
                }
                last = None;
                chip = None;
                continue;
            }
            if dev.is_none() {
                if Instant::now() < retry {
                    continue;
                }
                retry = Instant::now() + Duration::from_millis(1500);
                if let Some(mut d) = Device::connect() {
                    // Stops the controller from typing its web address when no app talks to it,
                    // and lets our own brightness slider be the only one.
                    d.send(0x93, &[0]);
                    std::thread::sleep(Duration::from_millis(60));
                    d.send(0x87, &[255]);
                    std::thread::sleep(Duration::from_millis(60));
                    *self.state.lock().unwrap() = State { connected: true, lamps: d.info.lamps as usize, inches: d.info.inches as usize, firmware: d.info.firmware.clone(), button: false, fps: 0.0 };
                    dev = Some(d);
                    last = None;
                    chip = None;
                } else {
                    self.state.lock().unwrap().connected = false;
                    continue;
                }
            }
            let d = dev.as_mut().unwrap();
            while let Ok(r) = d.rx.try_recv() {
                if r.len() > 6 && (r.starts_with(b"RB") || r.starts_with(b"SC")) && r[4] == 0xF1 {
                    self.state.lock().unwrap().button = r[6] == 0;
                }
            }
            if back {
                self.state.lock().unwrap().button = false;
                last = None;
                chip = None;
            }
            if self.state.lock().unwrap().button {
                continue;
            }
            let ok = match &job {
                Job::Frame(lamps, max) => {
                    chip = None;
                    let segs = segments(lamps, *max);
                    // A still picture is repeated once a second, in case the light missed it.
                    if last.as_ref().is_some_and(|(s, t)| *s == segs && t.elapsed() < Duration::from_secs(1)) {
                        true
                    } else {
                        let ok = d.send_frame(&segs);
                        count += 1;
                        last = Some((segs, Instant::now()));
                        ok
                    }
                }
                Job::Chip(kind, no, x) => {
                    last = None;
                    if chip.as_ref() == Some(&job) {
                        true
                    } else {
                        let ok = d.send(0x85, &[*kind, *no]);
                        std::thread::sleep(Duration::from_millis(60));
                        // The controller counts speed backwards: 0 is fastest.
                        let ok = ok && if *kind == 3 { d.send(0x8B, &[*x]) } else { d.send(0x8A, &[100 - (*x).min(100)]) };
                        std::thread::sleep(Duration::from_millis(60));
                        chip = Some(job.clone());
                        ok
                    }
                }
                Job::Nothing => true,
            };
            if since.elapsed() > Duration::from_secs(1) {
                self.state.lock().unwrap().fps = count as f32 / since.elapsed().as_secs_f32();
                count = 0;
                since = Instant::now();
            }
            if !ok {
                // Unplugged.
                dev = None;
                retry = Instant::now() + Duration::from_millis(800);
                self.state.lock().unwrap().connected = false;
            }
        }
    }
}
