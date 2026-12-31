//! Load and temperature of the graphics card, from the AMD driver. Needs no special rights.
use crate::modes::Card;
use std::ffi::c_void;
use windows::core::{s, w};
use windows::Win32::Graphics::Dxgi::{CreateDXGIFactory1, IDXGIFactory1};
use windows::Win32::System::Performance::*;
use windows::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryExA, LOAD_LIBRARY_SEARCH_SYSTEM32};

type Alloc = unsafe extern "system" fn(i32) -> *mut c_void;
type Create = unsafe extern "system" fn(Alloc, i32, *mut *mut c_void) -> i32;
type Destroy = unsafe extern "system" fn(*mut c_void) -> i32;
type Count = unsafe extern "system" fn(*mut c_void, *mut i32) -> i32;
type Query = unsafe extern "system" fn(*mut c_void, i32, *mut Log) -> i32;


#[repr(C)]
struct Log {
    size: i32,
    /// (is there such a sensor, value)
    sensors: [[i32; 2]; 256],
}

// Numbers of the sensors in AMD's list.
const EDGE: usize = 8;
const MEMORY_HEAT: usize = 9;
const BUSY: usize = 19;
const CLOCK: usize = 1;

unsafe extern "system" fn alloc(n: i32) -> *mut c_void {
    std::alloc::alloc_zeroed(std::alloc::Layout::from_size_align(n.max(1) as usize, 16).unwrap()) as *mut c_void
}

pub struct Gpu {
    ctx: *mut c_void,
    destroy: Destroy,
    query: Query,
    vram: Option<Vram>,
    card: i32,
}

/// Memory of the largest card, from the counter that Task Manager shows too.
/// (AMD's own call gives numbers here that make no sense.)
struct Vram {
    query: PDH_HQUERY,
    counter: PDH_HCOUNTER,
    /// how Windows names each card in its counters, and how many bytes it has
    cards: Vec<(String, f64)>,
}

impl Vram {
    fn open() -> Option<Vram> {
        unsafe {
            let f: IDXGIFactory1 = CreateDXGIFactory1().ok()?;
            let all = (0..).map_while(|i| f.EnumAdapters1(i).ok()).filter_map(|a| a.GetDesc1().ok());
            let cards = all.filter(|d| d.DedicatedVideoMemory > 0).map(|d| (format!("luid_0x{:08x}_0x{:08x}", d.AdapterLuid.HighPart, d.AdapterLuid.LowPart), d.DedicatedVideoMemory as f64)).collect();
            let mut v = Vram { query: Default::default(), counter: Default::default(), cards };
            if PdhOpenQueryW(None, 0, &mut v.query) != 0 || PdhAddEnglishCounterW(v.query, w!("\\GPU Adapter Memory(*)\\Dedicated Usage"), 0, &mut v.counter) != 0 {
                return None;
            }
            Some(v)
        }
    }

    /// Bytes in use and bytes on the card. Virtual displays (Parsec) show up as a second card
    /// of the same size, but have no reading; so the largest card that has one is the real one.
    fn used(&self) -> Option<(f64, f64)> {
        unsafe {
            if PdhCollectQueryData(self.query) != 0 {
                return None;
            }
            let (mut len, mut n) = (0u32, 0u32);
            PdhGetFormattedCounterArrayW(self.counter, PDH_FMT_DOUBLE, &mut len, &mut n, None);
            let mut buf = vec![0u64; len as usize / 8 + 1];
            let list = buf.as_mut_ptr() as *mut PDH_FMT_COUNTERVALUE_ITEM_W;
            if PdhGetFormattedCounterArrayW(self.counter, PDH_FMT_DOUBLE, &mut len, &mut n, Some(list)) != 0 {
                return None;
            }
            let all = std::slice::from_raw_parts(list, n as usize);
            let read: Vec<(String, f64)> = all.iter().filter(|i| i.FmtValue.CStatus == 0).map(|i| (i.szName.to_string().unwrap_or_default().to_lowercase(), i.FmtValue.Anonymous.doubleValue)).collect();
            real_card(&self.cards, &read)
        }
    }
}

fn real_card(cards: &[(String, f64)], read: &[(String, f64)]) -> Option<(f64, f64)> {
    cards
        .iter()
        .filter_map(|(name, size)| {
            let mine: Vec<f64> = read.iter().filter(|r| r.0.starts_with(name.as_str())).map(|r| r.1).collect();
            (!mine.is_empty()).then(|| (mine.iter().sum(), *size))
        })
        .max_by(|a: &(f64, f64), b| a.1.total_cmp(&b.1))
}

#[cfg(test)]
mod tests {
    use super::real_card;
    #[test]
    fn a_virtual_display_is_not_the_card() {
        let s = |n: &str, v: f64| (n.to_string(), v);
        // As found on the user's PC: the card, the processor's graphics, Parsec's copy of the card.
        let cards = [s("luid_0x00000000_0x0001586c", 16191.0), s("luid_0x00000000_0x00018b1e", 485.0), s("luid_0x00000000_0x000e3d44", 16191.0)];
        let read = [s("luid_0x00000000_0x00018b1e_phys_0", 0.3), s("luid_0x00000000_0x0001586c_phys_0", 2454.0)];
        assert_eq!(real_card(&cards, &read), Some((2454.0, 16191.0)));
        assert_eq!(real_card(&cards, &[]), None);
    }
}

impl Drop for Vram {
    fn drop(&mut self) {
        unsafe {
            PdhCloseQuery(self.query);
        }
    }
}

impl Gpu {
    /// Finds the real graphics card: the graphics inside a processor have no edge sensor.
    pub fn open() -> Option<Gpu> {
        unsafe {
            let dll = LoadLibraryExA(s!("atiadlxx.dll"), None, LOAD_LIBRARY_SEARCH_SYSTEM32).ok()?;
            let create: Create = std::mem::transmute(GetProcAddress(dll, s!("ADL2_Main_Control_Create"))?);
            let destroy: Destroy = std::mem::transmute(GetProcAddress(dll, s!("ADL2_Main_Control_Destroy"))?);
            let number: Count = std::mem::transmute(GetProcAddress(dll, s!("ADL2_Adapter_NumberOfAdapters_Get"))?);
            let query: Query = std::mem::transmute(GetProcAddress(dll, s!("ADL2_New_QueryPMLogData_Get"))?);
            let (mut ctx, mut n) = (std::ptr::null_mut(), 0);
            if create(alloc, 1, &mut ctx) != 0 {
                return None;
            }
            let mut g = Gpu { ctx, destroy, query, vram: Vram::open(), card: -1 };
            if number(ctx, &mut n) != 0 {
                return None;
            }
            g.card = (0..n.min(64)).find(|a| g.sensors(*a).is_some_and(|l| l.sensors[EDGE][0] != 0 && l.sensors[BUSY][0] != 0))?;
            Some(g)
        }
    }

    fn sensors(&self, card: i32) -> Option<Box<Log>> {
        let mut l = Box::new(Log { size: std::mem::size_of::<Log>() as i32, sensors: [[0; 2]; 256] });
        (unsafe { (self.query)(self.ctx, card, &mut *l) } == 0).then_some(l)
    }

    pub fn read(&self) -> Option<Card> {
        let l = self.sensors(self.card)?;
        let temp = l.sensors[EDGE][1] as f32;
        let memory = l.sensors[MEMORY_HEAT][1] as f32;
        let memory = (l.sensors[MEMORY_HEAT][0] != 0 && (1.0..150.0).contains(&memory)).then_some(memory);
        let vram = self.vram.as_ref().and_then(|v| v.used());
        (l.sensors[EDGE][0] != 0 && (1.0..130.0).contains(&temp)).then_some(Card {
            busy: (l.sensors[BUSY][1] as f32 / 100.0).clamp(0.0, 1.0),
            temp,
            vram_temp: memory,
            mhz: l.sensors[CLOCK][1] as f32,
            vram: vram.map(|(used, size)| (used / size).clamp(0.0, 1.0) as f32),
            gb: vram.map(|(used, _)| (used / 1073741824.0) as f32),
        })
    }
}

impl Drop for Gpu {
    fn drop(&mut self) {
        unsafe {
            (self.destroy)(self.ctx);
        }
    }
}
