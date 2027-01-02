//! Sound for the glass panel: where it comes out, and how loud each program is.
use serde::Serialize;
use std::collections::HashMap;
use windows::core::{interface, Interface, IUnknown, IUnknown_Vtbl, Result, GUID, HRESULT, HSTRING, PCWSTR};
use windows::Win32::Devices::FunctionDiscovery::PKEY_Device_FriendlyName;
use windows::Win32::Media::Audio::*;
use windows::Win32::System::Com::*;

/// Windows has no open way to change where the sound comes out. This is the one its own settings
/// use; only the one function at the end is called.
#[interface("f8679f50-850a-41cf-9c72-430f290290c8")]
unsafe trait IPolicyConfig: IUnknown {
    unsafe fn f0(&self) -> HRESULT;
    unsafe fn f1(&self) -> HRESULT;
    unsafe fn f2(&self) -> HRESULT;
    unsafe fn f3(&self) -> HRESULT;
    unsafe fn f4(&self) -> HRESULT;
    unsafe fn f5(&self) -> HRESULT;
    unsafe fn f6(&self) -> HRESULT;
    unsafe fn f7(&self) -> HRESULT;
    unsafe fn f8(&self) -> HRESULT;
    unsafe fn f9(&self) -> HRESULT;
    unsafe fn default_endpoint(&self, id: PCWSTR, role: i32) -> HRESULT;
}
const POLICY: GUID = GUID::from_u128(0x870af99c_171d_4f9e_af0d_e63df40c2bc9);

/// Something the sound can come out of.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Out {
    pub id: String,
    pub name: String,
    pub on: bool,
}

/// A program that plays something, or did.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Voice {
    /// its file, or "system"
    pub id: String,
    pub name: String,
    pub volume: f32,
    pub mute: bool,
}

fn devices() -> Result<IMMDeviceEnumerator> {
    unsafe { CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL) }
}

fn id_of(d: &IMMDevice) -> Result<String> {
    unsafe {
        let p = d.GetId()?;
        let s = p.to_string().unwrap_or_default();
        CoTaskMemFree(Some(p.0 as *const _));
        Ok(s)
    }
}

pub fn outs() -> Vec<Out> {
    let look = || -> Result<Vec<Out>> {
        unsafe {
            let e = devices()?;
            let now = e.GetDefaultAudioEndpoint(eRender, eMultimedia).and_then(|d| id_of(&d)).unwrap_or_default();
            let all = e.EnumAudioEndpoints(eRender, DEVICE_STATE_ACTIVE)?;
            let mut list = vec![];
            for i in 0..all.GetCount()? {
                let d = all.Item(i)?;
                let id = id_of(&d)?;
                let name = d.OpenPropertyStore(STGM_READ).and_then(|s| s.GetValue(&PKEY_Device_FriendlyName)).map(|v| v.to_string()).unwrap_or_default();
                list.push(Out { on: id == now, id, name });
            }
            Ok(list)
        }
    };
    look().unwrap_or_default()
}

/// Lets the sound come out there, for music and for calls.
pub fn choose(id: &str) -> bool {
    if !outs().iter().any(|o| o.id == id) {
        return false;
    }
    unsafe {
        let Ok(p) = CoCreateInstance::<_, IPolicyConfig>(&POLICY, None, CLSCTX_ALL) else { return false };
        let w = HSTRING::from(id);
        [eConsole, eMultimedia, eCommunications].iter().all(|r| p.default_endpoint(PCWSTR(w.as_ptr()), r.0).is_ok())
    }
}

/// Every session with its program. One program may have several.
fn sessions() -> Result<Vec<(String, IAudioSessionControl2)>> {
    unsafe {
        let d = devices()?.GetDefaultAudioEndpoint(eRender, eMultimedia)?;
        let all = d.Activate::<IAudioSessionManager2>(CLSCTX_ALL, None)?.GetSessionEnumerator()?;
        let mut list = vec![];
        for i in 0..all.GetCount()? {
            let Ok(s) = all.GetSession(i).and_then(|s| s.cast::<IAudioSessionControl2>()) else { continue };
            if s.GetState().is_ok_and(|s| s == AudioSessionStateExpired) {
                continue;
            }
            let file = if s.IsSystemSoundsSession().0 == 0 { "system".to_string() } else { super::apps::file_of(s.GetProcessId().unwrap_or(0)) };
            if !file.is_empty() {
                list.push((file, s));
            }
        }
        Ok(list)
    }
}

/// How loud each program is. `names` keeps the names, as Windows takes its time to read them.
pub fn voices(names: &mut HashMap<String, String>) -> Vec<Voice> {
    let mut list: Vec<Voice> = vec![];
    for (id, s) in sessions().unwrap_or_default() {
        let Ok(v) = s.cast::<ISimpleAudioVolume>() else { continue };
        let (volume, mute) = unsafe { ((v.GetMasterVolume().unwrap_or(1.0) * 100.0).round(), v.GetMute().is_ok_and(|m| m.as_bool())) };
        match list.iter_mut().find(|o| o.id == id) {
            Some(o) => (o.volume, o.mute) = (o.volume.max(volume), o.mute && mute),
            None => {
                let name = names.entry(id.clone()).or_insert_with(|| if id == "system" { "System sounds".into() } else { super::apps::described(&id).filter(|n| !n.trim().is_empty()).or_else(|| super::apps::stem(&id)).unwrap_or_default() }).clone();
                list.push(Voice { id, name, volume, mute });
            }
        }
    }
    // The ones of Windows at the end, so the programs do not jump about.
    list.sort_by(|a, b| (a.id == "system").cmp(&(b.id == "system")).then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase())));
    list
}

pub fn set(id: &str, volume: f32, mute: bool) {
    for (_, s) in sessions().unwrap_or_default().iter().filter(|s| s.0 == id) {
        if let Ok(v) = s.cast::<ISimpleAudioVolume>() {
            unsafe {
                let _ = v.SetMasterVolume((volume / 100.0).clamp(0.0, 1.0), std::ptr::null());
                let _ = v.SetMute(mute, std::ptr::null());
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Chooses the one that is chosen already, and sets every program to what it is: nothing changes.
    #[test]
    #[ignore]
    fn real_sound() {
        let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
        let (all, mut names) = (outs(), HashMap::new());
        println!("{} ways out, {} without a name", all.len(), all.iter().filter(|o| o.name.is_empty()).count());
        let now = all.iter().find(|o| o.on).expect("nothing chosen");
        assert!(choose(&now.id) && !choose("nonsense"));
        assert_eq!(outs(), all);
        let v = voices(&mut names);
        v.iter().for_each(|v| println!("{} {} {}", v.name, v.volume, v.mute));
        v.iter().for_each(|v| set(&v.id, v.volume, v.mute));
        assert_eq!(voices(&mut names), v);
    }
}
