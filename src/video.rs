//! Reads and writes videos with what Windows already has (Media Foundation).
use std::path::Path;
use std::sync::Once;
use windows::core::{Result, HSTRING};
use windows::Win32::Media::MediaFoundation::*;

fn start() {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| unsafe {
        let _ = MFStartup(MF_VERSION, MFSTARTUP_LITE);
    });
}

/// RGB, three bytes a pixel, from the top.
#[derive(Clone, Default)]
pub struct Img {
    pub w: usize,
    pub h: usize,
    pub px: Vec<u8>,
}

pub struct Frame {
    pub img: Img,
    /// seconds from the first picture
    pub at: f64,
    /// how long it stays
    pub stay: f64,
}

const FIRST: u32 = MF_SOURCE_READER_FIRST_VIDEO_STREAM.0 as u32;
const ALL: u32 = MF_SOURCE_READER_ALL_STREAMS.0 as u32;

pub struct Reader {
    r: IMFSourceReader,
    w: usize,
    h: usize,
    /// visible part: x, y, width, height
    see: (usize, usize, usize, usize),
    stride: isize,
    /// length in seconds, as the file claims
    pub length: f64,
    /// time one picture usually stays
    pub step: f64,
    /// Encoders may start later than zero; loops must not wait for that.
    zero: Option<f64>,
}
unsafe impl Send for Reader {}

impl Reader {
    pub fn open(path: &Path) -> Result<Reader> {
        start();
        unsafe {
            let mut a = None;
            MFCreateAttributes(&mut a, 2)?;
            let a = a.unwrap();
            a.SetUINT32(&MF_SOURCE_READER_ENABLE_ADVANCED_VIDEO_PROCESSING, 1)?;
            let r = MFCreateSourceReaderFromURL(&HSTRING::from(path), &a)?;
            r.SetStreamSelection(ALL, false)?;
            r.SetStreamSelection(FIRST, true)?;
            let step = r.GetNativeMediaType(FIRST, 0).and_then(|t| t.GetUINT64(&MF_MT_FRAME_RATE)).map(|v| (v & 0xFFFF_FFFF) as f64 / (v >> 32).max(1) as f64).unwrap_or(1.0 / 30.0);
            let t = MFCreateMediaType()?;
            t.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)?;
            t.SetGUID(&MF_MT_SUBTYPE, &MFVideoFormat_RGB32)?;
            r.SetCurrentMediaType(FIRST, None, &t)?;
            let length = r.GetPresentationAttribute(MF_SOURCE_READER_MEDIASOURCE.0 as u32, &MF_PD_DURATION).ok().and_then(|v| u64::try_from(&v).ok()).unwrap_or(0) as f64 / 1e7;
            let mut me = Reader { r, w: 0, h: 0, see: (0, 0, 0, 0), stride: 0, length, step: step.clamp(1.0 / 240.0, 1.0), zero: None };
            me.shape()?;
            Ok(me)
        }
    }

    fn shape(&mut self) -> Result<()> {
        unsafe {
            let t = self.r.GetCurrentMediaType(FIRST)?;
            let s = t.GetUINT64(&MF_MT_FRAME_SIZE)?;
            (self.w, self.h) = ((s >> 32) as usize, (s & 0xFFFF_FFFF) as usize);
            self.stride = t.GetUINT32(&MF_MT_DEFAULT_STRIDE).map(|v| v as i32 as isize).unwrap_or(self.w as isize * 4);
            self.see = (0, 0, self.w, self.h);
            // Full HD is stored 8 lines too high; this says which part is meant to be seen.
            let mut area = MFVideoArea::default();
            let raw = std::slice::from_raw_parts_mut(&mut area as *mut _ as *mut u8, std::mem::size_of::<MFVideoArea>());
            if t.GetBlob(&MF_MT_MINIMUM_DISPLAY_APERTURE, raw, None).is_ok() {
                let (x, y, w, h) = (area.OffsetX.value.max(0) as usize, area.OffsetY.value.max(0) as usize, area.Area.cx as usize, area.Area.cy as usize);
                if w > 0 && h > 0 && x + w <= self.w && y + h <= self.h {
                    self.see = (x, y, w, h);
                }
            }
            Ok(())
        }
    }

    pub fn size(&self) -> (usize, usize) {
        (self.see.2, self.see.3)
    }

    /// The next picture, or nothing at the end.
    pub fn next(&mut self) -> Result<Option<Frame>> {
        unsafe {
            loop {
                let (mut flags, mut ts, mut sample) = (0u32, 0i64, None);
                self.r.ReadSample(FIRST, 0, None, Some(&mut flags), Some(&mut ts), Some(&mut sample))?;
                if flags & MF_SOURCE_READERF_CURRENTMEDIATYPECHANGED.0 as u32 != 0 {
                    self.shape()?;
                }
                let Some(s) = sample else {
                    if flags & MF_SOURCE_READERF_ENDOFSTREAM.0 as u32 != 0 {
                        return Ok(None);
                    }
                    continue;
                };
                let b = s.ConvertToContiguousBuffer()?;
                let (mut p, mut len) = (std::ptr::null_mut(), 0u32);
                b.Lock(&mut p, None, Some(&mut len))?;
                let raw = std::slice::from_raw_parts(p, len as usize);
                let (x0, y0, w, h) = self.see;
                let row = self.stride.unsigned_abs();
                let mut px = Vec::with_capacity(w * h * 3);
                for y in y0..y0 + h {
                    let line = if self.stride < 0 { self.h - 1 - y } else { y };
                    let from = line * row + x0 * 4;
                    match raw.get(from..from + w * 4) {
                        Some(l) => px.extend(l.chunks_exact(4).flat_map(|c| [c[2], c[1], c[0]])),
                        None => px.resize(px.len() + w * 3, 0),
                    }
                }
                b.Unlock()?;
                let at = ts as f64 / 1e7;
                let zero = *self.zero.get_or_insert(at);
                let stay = s.GetSampleDuration().map(|d| d as f64 / 1e7).ok().filter(|d| (0.001..5.0).contains(d)).unwrap_or(self.step);
                return Ok(Some(Frame { img: Img { w, h, px }, at: (at - zero).max(0.0), stay }));
            }
        }
    }

    pub fn rewind(&mut self) -> Result<()> {
        unsafe { self.r.SetCurrentPosition(&windows::core::GUID::zeroed(), &windows::Win32::System::Com::StructuredStorage::PROPVARIANT::from(0i64)) }
    }
}

/// Writes an H.264 MP4. Pictures must all have the same, even size.
pub struct Writer {
    w: IMFSinkWriter,
    stream: u32,
    width: usize,
    height: usize,
    at: i64,
}

impl Writer {
    pub fn create(path: &Path, width: usize, height: usize, fps: f64, bits: u32) -> Result<Writer> {
        start();
        unsafe {
            let w = MFCreateSinkWriterFromURL(&HSTRING::from(path), None, None)?;
            let pair = |a: u32, b: u32| (a as u64) << 32 | b as u64;
            let kind = |sub| -> Result<IMFMediaType> {
                let t = MFCreateMediaType()?;
                t.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)?;
                t.SetGUID(&MF_MT_SUBTYPE, sub)?;
                t.SetUINT32(&MF_MT_INTERLACE_MODE, MFVideoInterlace_Progressive.0 as u32)?;
                t.SetUINT64(&MF_MT_FRAME_SIZE, pair(width as u32, height as u32))?;
                t.SetUINT64(&MF_MT_FRAME_RATE, pair((fps * 1000.0).round() as u32, 1000))?;
                t.SetUINT64(&MF_MT_PIXEL_ASPECT_RATIO, pair(1, 1))?;
                Ok(t)
            };
            let out = kind(&MFVideoFormat_H264)?;
            out.SetUINT32(&MF_MT_AVG_BITRATE, bits)?;
            out.SetUINT32(&MF_MT_MPEG2_PROFILE, eAVEncH264VProfile_High.0 as u32)?;
            let stream = w.AddStream(&out)?;
            let inp = kind(&MFVideoFormat_RGB32)?;
            inp.SetUINT32(&MF_MT_DEFAULT_STRIDE, width as u32 * 4)?;
            w.SetInputMediaType(stream, &inp, None)?;
            w.BeginWriting()?;
            Ok(Writer { w, stream, width, height, at: 0 })
        }
    }

    /// `secs`: how long this picture stays.
    pub fn add(&mut self, rgb: &[u8], secs: f64) -> Result<()> {
        unsafe {
            let n = self.width * self.height * 4;
            let b = MFCreateMemoryBuffer(n as u32)?;
            let mut p = std::ptr::null_mut();
            b.Lock(&mut p, None, None)?;
            let to = std::slice::from_raw_parts_mut(p, n);
            for (t, f) in to.chunks_exact_mut(4).zip(rgb.chunks_exact(3)) {
                t.copy_from_slice(&[f[2], f[1], f[0], 255]);
            }
            b.Unlock()?;
            b.SetCurrentLength(n as u32)?;
            let s = MFCreateSample()?;
            s.AddBuffer(&b)?;
            let d = (secs * 1e7).round() as i64;
            s.SetSampleTime(self.at)?;
            s.SetSampleDuration(d)?;
            self.at += d;
            self.w.WriteSample(self.stream, &s)
        }
    }

    pub fn finish(self) -> Result<()> {
        unsafe { self.w.Finalize() }
    }
}

