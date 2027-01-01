//! Asks the home network itself which devices offer a service (multicast DNS).
//!
//! adb and Windows can search too, but both listen on port 5353, which other programs hold and
//! firewalls close, and both answer from memory. This asks from a port of its own: whoever is
//! there replies straight to it, right now. So a phone that is found is really there.
use std::net::{Ipv4Addr, SocketAddr, SocketAddrV4, UdpSocket};
use std::os::windows::io::AsRawSocket;
use std::time::{Duration, Instant};
use windows::Win32::Foundation::HANDLE;
use windows::Win32::NetworkManagement::IpHelper::*;
use windows::Win32::Networking::WinSock::{setsockopt, AF_INET, IPPROTO_IP, IP_MULTICAST_IF, SOCKADDR_IN, SOCKET};

const GROUP: SocketAddrV4 = SocketAddrV4::new(Ipv4Addr::new(224, 0, 0, 251), 5353);
const PTR: u16 = 12;
const SRV: u16 = 33;

#[derive(Clone, Debug, PartialEq)]
pub struct Found {
    /// "_adb-tls-connect._tcp"
    pub service: String,
    /// what the device calls itself there
    pub name: String,
    pub at: SocketAddrV4,
}

fn question(name: &[&str], kind: u16) -> Vec<u8> {
    let mut b = vec![0, 0, 0, 0, 0, 1, 0, 0, 0, 0, 0, 0];
    for part in name {
        let p = &part.as_bytes()[..part.len().min(63)];
        b.push(p.len() as u8);
        b.extend_from_slice(p);
    }
    b.push(0);
    b.extend_from_slice(&kind.to_be_bytes());
    // The top bit asks for an answer to us alone.
    b.extend_from_slice(&0x8001u16.to_be_bytes());
    b
}

/// A name out of a message, in its parts, and where it ends. Names may point back to earlier ones.
fn name(b: &[u8], mut at: usize) -> Option<(Vec<String>, usize)> {
    let (mut parts, mut end) = (vec![], None);
    for _ in 0..64 {
        let n = *b.get(at)? as usize;
        match n {
            0 => return Some((parts, end.unwrap_or(at + 1))),
            1..=63 => {
                parts.push(String::from_utf8_lossy(b.get(at + 1..at + 1 + n)?).to_string());
                at += 1 + n;
            }
            192.. => {
                end.get_or_insert(at + 2);
                at = (n & 63) << 8 | *b.get(at + 1)? as usize;
            }
            _ => return None,
        }
    }
    None
}

enum Record {
    /// this service is offered under this name
    Offer(String, String),
    /// the name listens on this port
    Port(String, String, u16),
}

fn service_of(parts: &[String]) -> Option<String> {
    let [a, b, local] = parts else { return None };
    (local.eq_ignore_ascii_case("local")).then(|| format!("{a}.{b}"))
}

/// Everything useful in an answer. Nonsense gives nothing.
fn records(b: &[u8]) -> Vec<Record> {
    let mut out = vec![];
    let mut read = || -> Option<()> {
        let n = |i: usize| Some(u16::from_be_bytes([*b.get(i)?, *b.get(i + 1)?]));
        if n(2)? & 0x8000 == 0 {
            return None;
        }
        let mut at = 12;
        for _ in 0..n(4)? {
            at = name(b, at)?.1 + 4;
        }
        for _ in 0..n(6)? as u32 + n(8)? as u32 + n(10)? as u32 {
            let (who, i) = name(b, at)?;
            let (kind, ttl, len) = (n(i)?, u32::from(n(i + 4)?) << 16 | u32::from(n(i + 6)?), n(i + 8)? as usize);
            let data = i + 10;
            b.get(data..data + len)?;
            // Zero seconds left means it is saying goodbye.
            if ttl > 0 && kind == PTR {
                if let (Some(s), Some((mut p, _))) = (service_of(&who), name(b, data)) {
                    if p.len() > 3 {
                        p.truncate(p.len() - 3);
                        out.push(Record::Offer(s, p.join(".")));
                    }
                }
            } else if ttl > 0 && kind == SRV && len > 6 && who.len() > 3 {
                let k = who.len() - 3;
                if let Some(s) = service_of(&who[k..]) {
                    out.push(Record::Port(s, who[..k].join("."), n(data + 4)?));
                }
            }
            at = data + len;
        }
        Some(())
    };
    let _ = read();
    out
}

/// The PC's own addresses, one for each network it is in.
pub fn addresses() -> Vec<Ipv4Addr> {
    let mut v = vec![];
    unsafe {
        let mut len = 16_384u32;
        for _ in 0..3 {
            // As numbers of 8 bytes, so the entries sit where Windows expects them.
            let mut b = vec![0u64; len as usize / 8 + 1];
            let first = b.as_mut_ptr() as *mut IP_ADAPTER_ADDRESSES_LH;
            let r = GetAdaptersAddresses(AF_INET.0 as u32, GAA_FLAG_SKIP_ANYCAST | GAA_FLAG_SKIP_MULTICAST | GAA_FLAG_SKIP_DNS_SERVER, None, Some(first), &mut len);
            if r == 111 {
                continue;
            }
            let mut a = if r == 0 { first } else { std::ptr::null_mut() };
            while !a.is_null() {
                let up = (*a).OperStatus.0 == 1 && (*a).IfType != 24;
                let mut u = (*a).FirstUnicastAddress;
                while up && !u.is_null() {
                    let s = (*u).Address.lpSockaddr as *const SOCKADDR_IN;
                    if !s.is_null() && (*s).sin_family == AF_INET {
                        v.push(Ipv4Addr::from((*s).sin_addr.S_un.S_addr.to_ne_bytes()));
                    }
                    u = (*u).Next;
                }
                a = (*a).Next;
            }
            break;
        }
    }
    v.truncate(8);
    v
}

/// Asks for these services until `enough` or the time is up. Costs a few small packets and, while it waits, nothing.
/// `near` is where the phone was last: with its screen off it ignores what is said to everybody, but not what is said to it.
pub fn ask(services: &[&str], near: Option<Ipv4Addr>, wait: Duration, enough: impl Fn(&[Found]) -> bool) -> Vec<Found> {
    let sockets: Vec<UdpSocket> = addresses()
        .into_iter()
        .filter_map(|ip| {
            let s = UdpSocket::bind((ip, 0)).ok()?;
            unsafe { setsockopt(SOCKET(s.as_raw_socket() as usize), IPPROTO_IP.0, IP_MULTICAST_IF, Some(&ip.octets())) };
            s.set_nonblocking(true).ok()?;
            Some(s)
        })
        .collect();
    let mut found: Vec<Found> = vec![];
    // Names that are there, but not on which port.
    let mut open: Vec<(String, String)> = vec![];
    let start = Instant::now();
    let mut b = [0u8; 9000];
    let mut asked = 0;
    while start.elapsed() < wait && !sockets.is_empty() {
        // Packets get lost, and a phone with its screen off listens now and then only.
        if start.elapsed() >= Duration::from_millis([0, 150, 500, 1200][asked.min(3)] + 1000 * asked.saturating_sub(3) as u64) {
            asked += 1;
            for s in &sockets {
                for q in services {
                    let p: Vec<&str> = q.split('.').chain(["local"]).collect();
                    for to in [Some(GROUP), near.map(|ip| SocketAddrV4::new(ip, 5353))].into_iter().flatten() {
                        let _ = s.send_to(&question(&p, PTR), to);
                    }
                }
                for (q, n) in &open {
                    let p: Vec<&str> = [n.as_str()].into_iter().chain(q.split('.')).chain(["local"]).collect();
                    for to in [Some(GROUP), near.map(|ip| SocketAddrV4::new(ip, 5353))].into_iter().flatten() {
                        let _ = s.send_to(&question(&p, SRV), to);
                    }
                }
            }
        }
        let mut quiet = true;
        for s in &sockets {
            while let Ok((n, SocketAddr::V4(from))) = s.recv_from(&mut b) {
                quiet = false;
                let all = records(&b[..n]);
                for r in &all {
                    match r {
                        Record::Port(s, name, port) if services.contains(&s.as_str()) => {
                            let f = Found { service: s.clone(), name: name.clone(), at: SocketAddrV4::new(*from.ip(), *port) };
                            open.retain(|o| o.1 != *name);
                            // The newest answer counts: the port changes when it is switched off and on.
                            match found.iter_mut().find(|x| x.name == f.name && x.service == f.service) {
                                Some(x) => *x = f,
                                None => found.push(f),
                            }
                        }
                        Record::Offer(s, name) if services.contains(&s.as_str()) && !found.iter().any(|f| f.name == *name && f.service == *s) && !open.iter().any(|o| o.1 == *name) => {
                            open.push((s.clone(), name.clone()));
                            // Ask for its port right away, not only at the next round.
                            if !all.iter().any(|r| matches!(r, Record::Port(_, n, _) if n == name)) {
                                asked = asked.min(2);
                            }
                        }
                        _ => {}
                    }
                }
            }
        }
        if enough(&found) {
            break;
        }
        if quiet {
            std::thread::sleep(Duration::from_millis(8));
        }
    }
    found
}

/// Does this door open? Knocking also wakes a phone that dozes.
pub fn open(at: SocketAddrV4, wait: Duration) -> bool {
    std::net::TcpStream::connect_timeout(&at.into(), wait).is_ok()
}

/// Is somebody at this address at all?
pub fn there(ip: Ipv4Addr) -> bool {
    unsafe {
        let Ok(h) = IcmpCreateFile() else { return false };
        let h = Closer(h);
        let mut b = [0u64; 16];
        (0..3).any(|_| IcmpSendEcho(h.0, u32::from_ne_bytes(ip.octets()), b"ivy".as_ptr() as *const _, 3, None, b.as_mut_ptr() as *mut _, 128, 700) > 0 && (*(b.as_ptr() as *const ICMP_ECHO_REPLY)).Status == 0)
    }
}

struct Closer(HANDLE);
impl Drop for Closer {
    fn drop(&mut self) {
        unsafe {
            let _ = IcmpCloseHandle(self.0);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An answer as a phone gives it, with a name that points back.
    fn answer(port: u16, ttl: u32) -> Vec<u8> {
        let mut b = question(&["_adb-tls-connect", "_tcp", "local"], PTR);
        (b[2], b[7], b[11]) = (0x84, 1, 1);
        let at = b.len();
        b.extend_from_slice(&[0xc0, 12, 0, 12, 0, 1]);
        b.extend_from_slice(&ttl.to_be_bytes());
        b.extend_from_slice(&[0, 10, 7]);
        b.extend_from_slice(b"adb-ABC");
        b.extend_from_slice(&[0xc0, 12]);
        let name = at + 12;
        b.extend_from_slice(&[0xc0, name as u8, 0, 33, 0x80, 1]);
        b.extend_from_slice(&ttl.to_be_bytes());
        b.extend_from_slice(&[0, 8, 0, 0, 0, 0]);
        b.extend_from_slice(&port.to_be_bytes());
        b.extend_from_slice(&[0xc0, 12]);
        b
    }

    #[test]
    fn reads_an_answer() {
        let r = records(&answer(37123, 120));
        assert!(matches!(&r[0], Record::Offer(s, n) if s == "_adb-tls-connect._tcp" && n == "adb-ABC"));
        assert!(matches!(&r[1], Record::Port(s, n, 37123) if s == "_adb-tls-connect._tcp" && n == "adb-ABC"));
    }

    #[test]
    fn a_goodbye_is_no_offer() {
        assert!(records(&answer(37123, 0)).is_empty());
    }

    #[test]
    fn nonsense_does_no_harm() {
        let good = answer(1, 9);
        // Our own question is no answer.
        assert!(records(&question(&["a", "b", "local"], PTR)).is_empty());
        for cut in 0..good.len() {
            records(&good[..cut]);
        }
        // A name that points at itself must come to an end.
        assert!(name(&[0xc0, 0], 0).is_none());
        let mut seed = 7u32;
        for _ in 0..20_000 {
            let mut b = good.clone();
            for _ in 0..4 {
                seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                let i = seed as usize >> 8;
                let n = b.len();
                b[i % n] = seed as u8;
            }
            records(&b);
        }
    }

    /// `cargo test --lib -- --ignored --nocapture network`: who is there right now.
    #[test]
    #[ignore]
    fn network() {
        println!("asking from {} networks", addresses().len());
        let f = ask(&["_adb-tls-connect._tcp", "_adb-tls-pairing._tcp"], None, Duration::from_secs(4), |_| false);
        println!("phones with wireless debugging: {}", f.len());
        assert!(there(Ipv4Addr::LOCALHOST) && !there(Ipv4Addr::new(192, 0, 2, 1)));
    }
}
