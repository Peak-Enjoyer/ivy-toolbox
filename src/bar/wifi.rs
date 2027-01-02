//! Wi-Fi for the glass panel: what is connected, which networks are near, joining and leaving.
//! A password goes straight to Windows, which keeps it. It is never written down here.
use serde::Serialize;
use windows::core::{GUID, HSTRING, PCWSTR};
use windows::Win32::Foundation::HANDLE;
use windows::Win32::NetworkManagement::WiFi::*;

/// A network as the panel shows it.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct Net {
    pub name: String,
    /// 0 to 4
    pub bars: u8,
    /// connected now
    pub on: bool,
    /// Windows knows it already
    pub known: bool,
    /// "open", "password" or "other" (a company's sign-in, which only the settings of Windows can)
    pub lock: &'static str,
    #[serde(skip)]
    pub profile: String,
    #[serde(skip)]
    pub auth: i32,
    #[serde(skip)]
    ssid: Vec<u8>,
}

pub struct Wifi {
    h: HANDLE,
    card: GUID,
}

fn of_wide(w: &[u16]) -> String {
    String::from_utf16_lossy(&w[..w.iter().position(|c| *c == 0).unwrap_or(w.len())])
}

fn bytes(s: &DOT11_SSID) -> Vec<u8> {
    s.ucSSID[..(s.uSSIDLength as usize).min(32)].to_vec()
}

fn bars(quality: u32) -> u8 {
    match quality {
        0..=12 => 0,
        13..=37 => 1,
        38..=61 => 2,
        62..=80 => 3,
        _ => 4,
    }
}

fn lock(secured: bool, auth: i32) -> &'static str {
    match DOT11_AUTH_ALGORITHM(auth) {
        DOT11_AUTH_ALGO_80211_OPEN | DOT11_AUTH_ALGO_OWE if !secured || auth == DOT11_AUTH_ALGO_OWE.0 => "open",
        DOT11_AUTH_ALGO_WPA_PSK | DOT11_AUTH_ALGO_RSNA_PSK | DOT11_AUTH_ALGO_WPA3_SAE => "password",
        _ => "other",
    }
}

fn safe(s: &str) -> String {
    s.chars().filter(|c| *c >= ' ').map(|c| match c { '&' => "&amp;".into(), '<' => "&lt;".into(), '>' => "&gt;".into(), '"' => "&quot;".into(), '\'' => "&apos;".into(), c => c.to_string() }).collect()
}

/// What Windows wants to know about a new network.
fn about(name: &str, ssid: &[u8], auth: i32, pass: Option<&str>) -> Option<String> {
    let (kind, code) = match DOT11_AUTH_ALGORITHM(auth) {
        DOT11_AUTH_ALGO_WPA_PSK => ("WPAPSK", "TKIP"),
        DOT11_AUTH_ALGO_RSNA_PSK => ("WPA2PSK", "AES"),
        DOT11_AUTH_ALGO_WPA3_SAE => ("WPA3SAE", "AES"),
        DOT11_AUTH_ALGO_OWE => ("OWE", "AES"),
        DOT11_AUTH_ALGO_80211_OPEN => ("open", "none"),
        _ => return None,
    };
    let key = match pass {
        Some(p) => {
            let hex = p.len() == 64 && p.bytes().all(|b| b.is_ascii_hexdigit());
            if !hex && !(8..=63).contains(&p.len()) {
                return None;
            }
            format!("<sharedKey><keyType>{}</keyType><protected>false</protected><keyMaterial>{}</keyMaterial></sharedKey>", if hex { "networkKey" } else { "passPhrase" }, safe(p))
        }
        None if kind == "open" || kind == "OWE" => String::new(),
        None => return None,
    };
    let hex: String = ssid.iter().map(|b| format!("{b:02X}")).collect();
    // An open one is not joined by itself the next time: anybody can give a network that name.
    let mode = if pass.is_some() { "auto" } else { "manual" };
    Some(format!("<?xml version=\"1.0\"?><WLANProfile xmlns=\"http://www.microsoft.com/networking/WLAN/profile/v1\"><name>{n}</name><SSIDConfig><SSID><hex>{hex}</hex><name>{n}</name></SSID></SSIDConfig><connectionType>ESS</connectionType><connectionMode>{mode}</connectionMode><MSM><security><authEncryption><authentication>{kind}</authentication><encryption>{code}</encryption><useOneX>false</useOneX></authEncryption>{key}</security></MSM></WLANProfile>", n = safe(name)))
}

impl Wifi {
    /// None if this PC has no Wi-Fi.
    pub fn open() -> Option<Wifi> {
        unsafe {
            let (mut h, mut v) = (HANDLE::default(), 0);
            if WlanOpenHandle(2, None, &mut v, &mut h) != 0 {
                return None;
            }
            let mut list = std::ptr::null_mut();
            let mut card = None;
            if WlanEnumInterfaces(h, None, &mut list) == 0 && !list.is_null() {
                let all = std::slice::from_raw_parts((*list).InterfaceInfo.as_ptr(), (*list).dwNumberOfItems as usize);
                card = all.iter().find(|i| i.isState == wlan_interface_state_connected).or(all.first()).map(|i| i.InterfaceGuid);
                WlanFreeMemory(list as *const _);
            }
            match card {
                Some(card) => Some(Wifi { h, card }),
                None => {
                    WlanCloseHandle(h, None);
                    None
                }
            }
        }
    }

    /// The network in use: its name and how strong it is.
    pub fn now(&self) -> Option<(String, u8)> {
        unsafe {
            let (mut size, mut p) = (0, std::ptr::null_mut());
            if WlanQueryInterface(self.h, &self.card, wlan_intf_opcode_current_connection, None, &mut size, &mut p, None) != 0 || p.is_null() {
                return None;
            }
            let c = *(p as *const WLAN_CONNECTION_ATTRIBUTES);
            WlanFreeMemory(p);
            (c.isState == wlan_interface_state_connected).then(|| (String::from_utf8_lossy(&bytes(&c.wlanAssociationAttributes.dot11Ssid)).into_owned(), bars(c.wlanAssociationAttributes.wlanSignalQuality)))
        }
    }

    /// Asks the card to look around; the list is fuller a few seconds later.
    pub fn scan(&self) {
        unsafe { WlanScan(self.h, &self.card, None, None, None) };
    }

    /// The networks near by, the one in use first. The error is the number Windows gives; 5 means
    /// that it only shows the list to programs that may know the location.
    pub fn list(&self) -> Result<Vec<Net>, u32> {
        unsafe {
            let mut list = std::ptr::null_mut();
            let r = WlanGetAvailableNetworkList(self.h, &self.card, 0, None, &mut list);
            if r != 0 || list.is_null() {
                return Err(r);
            }
            let all = std::slice::from_raw_parts((*list).Network.as_ptr(), (*list).dwNumberOfItems as usize);
            let found = all.iter().filter(|n| n.dot11BssType == dot11_BSS_type_infrastructure).map(|n| {
                let (ssid, profile, auth) = (bytes(&n.dot11Ssid), of_wide(&n.strProfileName), n.dot11DefaultAuthAlgorithm.0);
                Net { name: String::from_utf8_lossy(&ssid).into_owned(), bars: bars(n.wlanSignalQuality), on: n.dwFlags & 1 != 0, known: !profile.is_empty(), lock: lock(n.bSecurityEnabled.as_bool(), auth), profile, auth, ssid }
            });
            let nets = tidy(found.collect());
            WlanFreeMemory(list as *const _);
            Ok(nets)
        }
    }

    /// Starts to join a network. True if a profile was made for it, which has to go again if it
    /// does not work out.
    pub fn join(&self, net: &Net, pass: Option<&str>) -> Result<bool, &'static str> {
        let fresh = pass.is_some() || net.profile.is_empty();
        let profile = if fresh { net.name.clone() } else { net.profile.clone() };
        if fresh {
            let xml = about(&net.name, &net.ssid, net.auth, pass).ok_or("This password is too short or too long.")?;
            self.learn(&xml).map_err(|_| "Windows did not take the password.")?;
        }
        let name = HSTRING::from(&profile);
        let p = WLAN_CONNECTION_PARAMETERS { wlanConnectionMode: wlan_connection_mode_profile, strProfile: PCWSTR(name.as_ptr()), dot11BssType: dot11_BSS_type_infrastructure, ..Default::default() };
        match unsafe { WlanConnect(self.h, &self.card, &p, None) } {
            0 => Ok(fresh && net.profile.is_empty()),
            _ => {
                if fresh && net.profile.is_empty() {
                    self.forget(&profile);
                }
                Err("Windows could not start to connect.")
            }
        }
    }

    fn learn(&self, xml: &str) -> Result<(), u32> {
        let (x, mut why) = (HSTRING::from(xml), 0);
        // For everybody on this PC, as Windows does it; if that is not allowed, for this user.
        let mut r = unsafe { WlanSetProfile(self.h, &self.card, 0, &x, PCWSTR::null(), true, None, &mut why) };
        if r == 5 {
            r = unsafe { WlanSetProfile(self.h, &self.card, WLAN_PROFILE_USER, &x, PCWSTR::null(), true, None, &mut why) };
        }
        if r == 0 { Ok(()) } else { Err(if why != 0 { why } else { r }) }
    }

    pub fn forget(&self, profile: &str) -> bool {
        unsafe { WlanDeleteProfile(self.h, &self.card, &HSTRING::from(profile), None) == 0 }
    }

    pub fn leave(&self) {
        unsafe { WlanDisconnect(self.h, &self.card, None) };
    }
}

impl Drop for Wifi {
    fn drop(&mut self) {
        unsafe { WlanCloseHandle(self.h, None) };
    }
}

/// The same network comes several times: with its profile, without, and from several boxes.
fn tidy(all: Vec<Net>) -> Vec<Net> {
    let mut nets: Vec<Net> = vec![];
    for n in all {
        // Hidden ones have no name.
        if n.name.trim_matches(['\0', ' ']).is_empty() {
            continue;
        }
        match nets.iter_mut().find(|o| o.ssid == n.ssid && o.lock == n.lock) {
            Some(o) => {
                let (on, strong) = (o.on || n.on, o.bars.max(n.bars));
                if !o.known && n.known {
                    *o = n;
                }
                (o.on, o.bars) = (on, strong);
            }
            None => nets.push(n),
        }
    }
    nets.sort_by(|a, b| (b.on, b.known, b.bars).cmp(&(a.on, a.known, a.bars)).then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase())));
    nets
}

#[cfg(test)]
mod tests {
    use super::*;

    fn net(name: &str, bars: u8, known: bool, on: bool) -> Net {
        Net { name: name.into(), bars, known, on, lock: "password", ssid: name.as_bytes().to_vec(), ..Default::default() }
    }

    #[test]
    fn the_same_network_stands_there_once_and_the_one_in_use_first() {
        let l = tidy(vec![net("b", 4, false, false), net("home", 1, false, false), net("a", 2, true, false), net("home", 3, true, true), net("", 4, false, false), net("\0\0", 4, false, false)]);
        assert_eq!(l.iter().map(|n| n.name.as_str()).collect::<Vec<_>>(), ["home", "a", "b"]);
        assert!(l[0].on && l[0].known && l[0].bars == 3);
    }

    #[test]
    fn names_and_passwords_cannot_break_out_of_the_description() {
        let x = about("a<b>&\"", b"a<b>&\"", DOT11_AUTH_ALGO_RSNA_PSK.0, Some("x</keyMaterial>&")).unwrap();
        assert!(x.contains("<name>a&lt;b&gt;&amp;&quot;</name>") && x.contains("<keyMaterial>x&lt;/keyMaterial&gt;&amp;</keyMaterial>"));
        assert!(x.contains("<hex>613C623E2622</hex>"));
        assert!(about("a", b"a", DOT11_AUTH_ALGO_RSNA_PSK.0, Some("short")).is_none() && about("a", b"a", DOT11_AUTH_ALGO_RSNA_PSK.0, None).is_none());
        assert!(about("a", b"a", DOT11_AUTH_ALGO_80211_OPEN.0, None).unwrap().contains("manual"));
        assert!(about("a", b"a", DOT11_AUTH_ALGO_RSNA.0, Some("12345678")).is_none());
    }

    #[test]
    fn what_is_needed_to_join() {
        assert_eq!([lock(false, DOT11_AUTH_ALGO_80211_OPEN.0), lock(true, DOT11_AUTH_ALGO_RSNA_PSK.0), lock(true, DOT11_AUTH_ALGO_WPA3_SAE.0), lock(true, DOT11_AUTH_ALGO_RSNA.0), lock(true, DOT11_AUTH_ALGO_80211_OPEN.0)], ["open", "password", "password", "other", "other"]);
    }

    /// Windows has to take the descriptions: a network that does not exist is made known and
    /// forgotten again. The connection is not touched.
    #[test]
    #[ignore]
    fn real_profiles() {
        let w = Wifi::open().expect("no Wi-Fi");
        println!("connected {}, bars {:?}, list {:?}", w.now().is_some(), w.now().map(|n| n.1), w.list().map(|l| (l.len(), l.iter().filter(|n| n.known).count(), l.iter().map(|n| n.lock).collect::<Vec<_>>())));
        let name = "IvyTest & <none>";
        for (auth, pass) in [(DOT11_AUTH_ALGO_RSNA_PSK, Some("not&a<real>one")), (DOT11_AUTH_ALGO_WPA3_SAE, Some("not a real one")), (DOT11_AUTH_ALGO_80211_OPEN, None), (DOT11_AUTH_ALGO_OWE, None)] {
            let r = w.learn(&about(name, name.as_bytes(), auth.0, pass).unwrap());
            println!("{}: {r:?}, forgotten {}", auth.0, w.forget(name));
        }
    }
}
