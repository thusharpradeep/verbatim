//! Two laptops on one network: one does the work, the other is used. Everything between them is
//! encrypted (Noise, NNpsk0 with X25519, ChaCha20-Poly1305 and BLAKE2s). The shared key is made
//! once with a six digit code, through SPAKE2, so listening in on the pairing does not reveal it.
//! The laptop that is used shows the same interface and passes its requests on.
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::io::{Read, Write};
use std::net::{IpAddr, Ipv4Addr, SocketAddr, TcpListener, TcpStream, UdpSocket};
use std::time::{Duration, Instant};

pub const PORT: u16 = 47_801;
const PATTERN: &str = "Noise_NNpsk0_25519_ChaChaPoly_BLAKE2s";
const ASK: &[u8] = b"VERBATIM?1";
const HERE: &[u8] = b"VERBATIM!1";
/// The most one encrypted piece may hold.
const PIECE: usize = 65_535 - 16;
type R<T> = Result<T, String>;
fn e(x: impl std::fmt::Display) -> String {
    x.to_string()
}

pub fn random<const N: usize>() -> [u8; N] {
    let mut b = [0; N];
    getrandom::fill(&mut b).expect("random numbers");
    b
}
pub fn hex(b: &[u8]) -> String {
    b.iter().map(|b| format!("{b:02x}")).collect()
}
pub fn unhex(s: &str) -> Option<Vec<u8>> {
    (s.len() % 2 == 0 && s.is_ascii()).then(|| (0..s.len() / 2).map(|i| u8::from_str_radix(&s[i * 2..i * 2 + 2], 16).ok()).collect())?
}

/// The other laptop, as remembered by either side.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
pub struct Peer {
    pub id: String,
    pub name: String,
    pub key: String,
    #[serde(default)]
    pub addr: String,
}

/// An encrypted connection.
pub struct Pipe {
    s: TcpStream,
    n: snow::TransportState,
    got: Vec<u8>,
    at: usize,
    raw: Vec<u8>,
}
impl Pipe {
    fn shake(mut s: TcpStream, key: &[u8; 32], first: bool) -> R<Self> {
        let b = snow::Builder::new(PATTERN.parse().map_err(e)?).psk(0, key).map_err(e)?;
        let mut h = if first { b.build_initiator() } else { b.build_responder() }.map_err(e)?;
        let (mut a, mut c) = ([0u8; 128], [0u8; 128]);
        for turn in 0..2 {
            if (turn == 0) == first {
                let n = h.write_message(&[], &mut a).map_err(e)?;
                s.write_all(&[n as u8]).and_then(|_| s.write_all(&a[..n])).map_err(e)?;
            } else {
                let mut n = [0];
                s.read_exact(&mut n).map_err(e)?;
                let n = n[0] as usize;
                if n > 128 {
                    return Err("bad greeting".into());
                }
                s.read_exact(&mut a[..n]).map_err(e)?;
                h.read_message(&a[..n], &mut c).map_err(|_| "the key does not fit")?;
            }
        }
        Ok(Pipe { s, n: h.into_transport_mode().map_err(e)?, got: vec![], at: 0, raw: vec![] })
    }
    /// How long a write may hang before the connection counts as broken.
    pub fn patience(&self, t: Duration) {
        let _ = self.s.set_write_timeout(Some(t));
    }
    pub fn send(&mut self, data: &[u8]) -> R<()> {
        let mut out = Vec::with_capacity(data.len() + data.len() / PIECE * 18 + 64);
        for p in data.chunks(PIECE) {
            let at = out.len();
            out.resize(at + 2 + p.len() + 16, 0);
            let n = self.n.write_message(p, &mut out[at + 2..]).map_err(e)?;
            out[at..at + 2].copy_from_slice(&(n as u16).to_be_bytes());
        }
        self.s.write_all(&out).map_err(e)
    }
    fn more(&mut self) -> R<()> {
        let mut n = [0; 2];
        self.s.read_exact(&mut n).map_err(e)?;
        self.raw.resize(u16::from_be_bytes(n) as usize, 0);
        self.s.read_exact(&mut self.raw).map_err(e)?;
        self.got.resize(self.raw.len(), 0);
        let n = self.n.read_message(&self.raw, &mut self.got).map_err(|_| "a damaged message arrived")?;
        self.got.truncate(n);
        self.at = 0;
        Ok(())
    }
    /// Some of the next bytes, at most `max`.
    fn some(&mut self, max: usize) -> R<&[u8]> {
        while self.at == self.got.len() {
            self.more()?;
        }
        let n = (self.got.len() - self.at).min(max);
        self.at += n;
        Ok(&self.got[self.at - n..self.at])
    }
    pub fn take(&mut self, n: usize) -> R<Vec<u8>> {
        let mut v = Vec::with_capacity(n.min(8 << 20));
        while v.len() < n {
            let left = n - v.len();
            v.extend_from_slice(self.some(left)?);
        }
        Ok(v)
    }
    /// Pass `n` bytes on as they come.
    pub fn pour(&mut self, mut n: u64, mut to: impl FnMut(&[u8]) -> R<()>) -> R<()> {
        while n > 0 {
            let p = self.some(n.min(1 << 20) as usize)?;
            n -= p.len() as u64;
            to(p)?;
        }
        Ok(())
    }
    pub fn tell(&mut self, v: &impl Serialize) -> R<()> {
        let b = serde_json::to_vec(v).map_err(e)?;
        self.send(&[&(b.len() as u32).to_be_bytes()[..], &b].concat())
    }
    pub fn hear<T: serde::de::DeserializeOwned>(&mut self) -> R<T> {
        let n = u32::from_be_bytes(self.take(4)?.try_into().unwrap()) as usize;
        if n > 1 << 20 {
            return Err("too long".into());
        }
        serde_json::from_slice(&self.take(n)?).map_err(e)
    }
}

#[derive(Serialize, Deserialize, Default, Debug)]
pub struct Ask {
    pub m: String,
    pub p: String,
    #[serde(default)]
    pub range: Option<String>,
    /// A broken off file may go on where it stopped.
    #[serde(default)]
    pub resume: bool,
    /// Bytes that follow.
    pub n: u64,
}
#[derive(Serialize, Deserialize, Default, Debug)]
pub struct Answer {
    pub status: u16,
    pub kind: String,
    pub head: Vec<(String, String)>,
    pub n: u64,
}

fn dial(to: SocketAddr) -> R<TcpStream> {
    let s = TcpStream::connect_timeout(&to, Duration::from_millis(1500)).map_err(e)?;
    let _ = s.set_nodelay(true);
    // The working laptop says every few seconds that it is still there.
    let _ = s.set_read_timeout(Some(Duration::from_secs(9)));
    let _ = s.set_write_timeout(Some(Duration::from_secs(9)));
    Ok(s)
}
pub fn open(peer: &Peer, to: SocketAddr) -> R<Pipe> {
    let (id, key) = (unhex(&peer.id).ok_or("bad id")?, unhex(&peer.key).and_then(|k| <[u8; 32]>::try_from(k).ok()).ok_or("bad key")?);
    let mut s = dial(to)?;
    s.write_all(&[b"VBS1", &id[..]].concat()).map_err(e)?;
    Pipe::shake(s, &key, true)
}

fn secret(code: &str, other: &mut TcpStream) -> R<[u8; 32]> {
    use spake2::{Ed25519Group, Identity, Password, Spake2};
    let (st, mine) = Spake2::<Ed25519Group>::start_symmetric(&Password::new(code.as_bytes()), &Identity::new(b"Verbatim pairing 1"));
    other.write_all(&[mine.len() as u8]).and_then(|_| other.write_all(&mine)).map_err(e)?;
    let mut n = [0];
    other.read_exact(&mut n).map_err(e)?;
    let mut theirs = vec![0; n[0] as usize];
    other.read_exact(&mut theirs).map_err(e)?;
    let k = st.finish(&theirs).map_err(|_| "pairing failed")?;
    Ok(Sha256::digest(k).into())
}
/// Ask the working laptop for a key, with the code it shows.
pub fn pair(to: SocketAddr, code: &str, my_name: &str) -> R<Peer> {
    let mut s = dial(to)?;
    s.write_all(b"VBP1").map_err(e)?;
    let _ = s.set_read_timeout(Some(Duration::from_secs(10)));
    let k = secret(code, &mut s)?;
    let mut p = Pipe::shake(s, &k, true).map_err(|_| "That code is not right, or it has expired.")?;
    p.tell(&my_name)?;
    let mut peer: Peer = p.hear().map_err(|_| "That code is not right, or it has expired.".to_string())?;
    peer.addr = to.to_string();
    Ok(peer)
}

pub enum Came {
    /// A paired laptop, ready to ask things.
    Known(Pipe),
    /// A new one that knew the code. Remember it.
    New(Peer),
}
/// Greet whoever connects. `find` gives the key of a paired laptop, `code` the pairing code shown now.
pub fn greet(mut s: TcpStream, my_name: &str, find: impl Fn(&str) -> Option<Peer>, code: impl FnOnce() -> Option<String>) -> R<Came> {
    let _ = s.set_nodelay(true);
    let _ = s.set_read_timeout(Some(Duration::from_secs(10)));
    let _ = s.set_write_timeout(Some(Duration::from_secs(30)));
    let mut m = [0; 4];
    s.read_exact(&mut m).map_err(e)?;
    match &m {
        b"VBS1" => {
            let mut id = [0; 16];
            s.read_exact(&mut id).map_err(e)?;
            let peer = find(&hex(&id)).ok_or("unknown laptop")?;
            let key = unhex(&peer.key).and_then(|k| <[u8; 32]>::try_from(k).ok()).ok_or("bad key")?;
            let _ = s.set_read_timeout(Some(Duration::from_secs(60)));
            Ok(Came::Known(Pipe::shake(s, &key, false)?))
        }
        b"VBP1" => {
            let code = code().ok_or("no pairing now")?;
            let k = secret(&code, &mut s)?;
            let mut p = Pipe::shake(s, &k, false)?;
            let name: String = p.hear()?;
            let (id, key) = (hex(&random::<16>()), hex(&random::<32>()));
            p.tell(&Peer { id: id.clone(), name: my_name.into(), key: key.clone(), addr: String::new() })?;
            Ok(Came::New(Peer { id, name: name.chars().take(60).collect(), key, addr: String::new() }))
        }
        _ => Err("not Verbatim".into()),
    }
}

/// Every own IPv4 address with the address that reaches its whole network. A direct cable without
/// a router gives both laptops a 169.254 address, which works the same way.
fn nets() -> Vec<(Ipv4Addr, Ipv4Addr)> {
    if_addrs::get_if_addrs().unwrap_or_default().into_iter().filter(|i| !i.is_loopback() || cfg!(any(test, feature = "dev"))).filter_map(|i| match i.addr {
        if_addrs::IfAddr::V4(a) => {
            let (ip, mask) = (u32::from(a.ip), u32::from(a.netmask));
            Some((a.ip, Ipv4Addr::from(ip | !mask)))
        }
        _ => None,
    }).collect()
}

pub fn mine() -> Vec<String> {
    let mut v: Vec<String> = nets().into_iter().map(|n| n.0.to_string()).collect();
    v.dedup();
    v
}

/// Answer laptops that look for this one.
pub fn answer(u: &UdpSocket, name: &str) {
    let mut b = [0; 64];
    if let Ok((n, from)) = u.recv_from(&mut b) {
        if &b[..n] == ASK {
            let _ = u.send_to(&[HERE, name.as_bytes()].concat(), from);
        }
    }
}
/// Names and addresses of the laptops that share now.
pub fn find(wait: Duration) -> Vec<(String, IpAddr)> {
    let mut all = nets();
    if all.is_empty() {
        all.push((Ipv4Addr::UNSPECIFIED, Ipv4Addr::BROADCAST));
    }
    let socks: Vec<UdpSocket> = all.into_iter().filter_map(|(ip, all)| {
        let u = UdpSocket::bind((ip, 0)).ok()?;
        u.set_broadcast(true).ok()?;
        u.set_nonblocking(true).ok()?;
        let _ = u.send_to(ASK, (all, PORT));
        let _ = u.send_to(ASK, (Ipv4Addr::BROADCAST, PORT));
        Some(u)
    }).collect();
    let mut v: Vec<(String, IpAddr)> = vec![];
    let t = Instant::now();
    while t.elapsed() < wait {
        for u in &socks {
            let mut b = [0; 300];
            while let Ok((n, from)) = u.recv_from(&mut b) {
                if let Some(name) = b[..n].strip_prefix(HERE) {
                    let x = (String::from_utf8_lossy(name).chars().take(60).collect(), from.ip());
                    if !v.contains(&x) {
                        v.push(x);
                    }
                }
            }
        }
        std::thread::sleep(Duration::from_millis(15));
    }
    // A laptop on both a cable and Wi-Fi answers twice. The quicker way comes first, which is the cable.
    let mut v: Vec<(Duration, (String, IpAddr))> = v.into_iter().map(|x| (delay(x.1), x)).collect();
    v.sort_by_key(|x| x.0);
    v.into_iter().map(|x| x.1).collect()
}
/// The shortest of a few round trips.
fn delay(to: IpAddr) -> Duration {
    let far = Duration::from_secs(9);
    let Ok(u) = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0)) else { return far };
    let _ = u.set_read_timeout(Some(Duration::from_millis(120)));
    let mut b = [0; 300];
    (0..6).filter_map(|_| {
        let t = Instant::now();
        u.send_to(ASK, (to, PORT)).ok()?;
        u.recv_from(&mut b).ok()?;
        Some(t.elapsed())
    }).min().unwrap_or(far)
}

pub fn host() -> R<(TcpListener, UdpSocket)> {
    let busy = |_| "Another program uses the connection Verbatim needs. Restart the laptop and try again.".to_string();
    let t = TcpListener::bind((Ipv4Addr::UNSPECIFIED, PORT)).map_err(busy)?;
    let u = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, PORT)).map_err(busy)?;
    let _ = t.set_nonblocking(true);
    let _ = u.set_read_timeout(Some(Duration::from_millis(500)));
    Ok((t, u))
}

#[cfg(test)]
mod tests {
    use super::*;
    fn meet(code: &'static str, typed: &str) -> (R<Peer>, R<Came>) {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let to = l.local_addr().unwrap();
        let h = std::thread::spawn(move || greet(l.accept().unwrap().0, "OLD", |_| None, || Some(code.into())));
        let p = pair(to, typed, "MUM");
        (p, h.join().unwrap())
    }
    #[test]
    fn pairs_with_the_right_code_only() {
        let (a, b) = meet("482913", "482913");
        let (a, Ok(Came::New(b))) = (a.unwrap(), b) else { panic!() };
        assert_eq!((a.id, a.key, a.name.as_str(), b.name.as_str()), (b.id, b.key, "OLD", "MUM"));
        let (a, b) = meet("482913", "482914");
        assert!(a.is_err() && b.is_err());
    }
    #[test]
    fn sends_large_data_and_refuses_strangers() {
        let peer = Peer { id: hex(&[7; 16]), key: hex(&random::<32>()), ..Default::default() };
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let to = l.local_addr().unwrap();
        let know = peer.clone();
        let h = std::thread::spawn(move || {
            let find = |id: &str| (id == know.id).then(|| know.clone());
            let Ok(Came::Known(mut p)) = greet(l.accept().unwrap().0, "OLD", find, || None) else { panic!() };
            let a: Ask = p.hear().unwrap();
            let mut sum = 0u64;
            p.pour(a.n, |b| {
                sum += b.iter().map(|b| *b as u64).sum::<u64>();
                Ok(())
            }).unwrap();
            p.tell(&Answer { status: 200, n: sum, ..Default::default() }).unwrap();
            // A wrong key, then an unknown laptop, then no pairing offered
            (0..3).all(|_| greet(l.accept().unwrap().0, "OLD", find, || None).is_err())
        });
        let data: Vec<u8> = (0..5_000_001u32).map(|i| (i % 251) as u8).collect();
        let mut p = open(&peer, to).unwrap();
        p.tell(&Ask { m: "PUT".into(), n: data.len() as u64, ..Default::default() }).unwrap();
        p.send(&data).unwrap();
        assert_eq!(p.hear::<Answer>().unwrap().n, data.iter().map(|b| *b as u64).sum::<u64>());
        assert!(open(&Peer { key: hex(&[1; 32]), ..peer.clone() }, to).is_err());
        assert!(open(&Peer { id: hex(&[1; 16]), ..peer }, to).is_err());
        assert!(pair(to, "123456", "X").is_err());
        assert!(h.join().unwrap());
    }
}
