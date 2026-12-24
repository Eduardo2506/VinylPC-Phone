use base64::Engine;
use rsa::pkcs8::{DecodePrivateKey, EncodePrivateKey};
use rsa::traits::PublicKeyParts;
use rsa::{BigUint, Pkcs1v15Sign, RsaPrivateKey};
use std::io::{ErrorKind, Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::path::Path;
use std::time::{Duration, Instant};

pub const PORT: u16 = 5555;
const CNXN: u32 = 0x4e58_4e43;
const AUTH: u32 = 0x4854_5541;
const STLS: u32 = 0x534c_5453;
const OPEN: u32 = 0x4e45_504f;
const OKAY: u32 = 0x5941_4b4f;
const WRTE: u32 = 0x4554_5257;
const CLSE: u32 = 0x4553_4c43;
const VERSION: u32 = 0x0100_0000;
const PIECE: usize = 256 * 1024;
const LARGEST: usize = 1024 * 1024;
const TOKEN: u32 = 1;
const SIGNATURE: u32 = 2;
const PUBLIC: u32 = 3;
const WORDS: usize = 64;
const REACH: Duration = Duration::from_secs(5);
const QUIET: Duration = Duration::from_secs(90);
const PATIENCE: Duration = Duration::from_secs(120);
const SHA1_PREFIX: [u8; 15] = [0x30, 0x21, 0x30, 0x09, 0x06, 0x05, 0x2b, 0x0e, 0x03, 0x02, 0x1a, 0x05, 0x00, 0x04, 0x14];

#[derive(Debug, PartialEq, Eq)]
pub enum Trouble {
    Away,
    NotAllowed,
    NeedsCode,
    Stopped,
    Broken(String),
}

impl From<std::io::Error> for Trouble {
    fn from(why: std::io::Error) -> Self {
        Trouble::Broken(why.to_string())
    }
}

pub struct Key(RsaPrivateKey);

impl Key {
    pub fn load(path: &Path) -> Result<Self, String> {
        if let Some(key) = std::fs::read(path).ok().and_then(|raw| RsaPrivateKey::from_pkcs8_der(&raw).ok()) {
            return Ok(Self(key));
        }
        let key = RsaPrivateKey::new(&mut rsa::rand_core::OsRng, WORDS * 32).map_err(|e| e.to_string())?;
        let raw = key.to_pkcs8_der().map_err(|e| e.to_string())?;
        crate::storage::atomic_write(path, raw.as_bytes()).map_err(|e| e.to_string())?;
        Ok(Self(key))
    }

    fn sign(&self, token: &[u8]) -> Result<Vec<u8>, Trouble> {
        let padding = Pkcs1v15Sign { hash_len: Some(token.len()), prefix: SHA1_PREFIX.into() };
        self.0.sign(padding, token).map_err(|e| Trouble::Broken(e.to_string()))
    }

    fn public(&self) -> Vec<u8> {
        let n = self.0.n();
        let word = BigUint::from(1u64 << 32);
        let low = (n % &word).to_bytes_le();
        let mut first = [0u8; 4];
        first[..low.len()].copy_from_slice(&low);
        let first = u32::from_le_bytes(first);
        let mut inverse = 1u32;
        for _ in 0..5 {
            inverse = inverse.wrapping_mul(2u32.wrapping_sub(first.wrapping_mul(inverse)));
        }
        let round = (BigUint::from(1u8) << (WORDS * 64)) % n;
        let filled = |value: &BigUint| {
            let mut bytes = value.to_bytes_le();
            bytes.resize(WORDS * 4, 0);
            bytes
        };
        let mut out = Vec::with_capacity(12 + WORDS * 8);
        out.extend((WORDS as u32).to_le_bytes());
        out.extend(inverse.wrapping_neg().to_le_bytes());
        out.extend(filled(n));
        out.extend(filled(&round));
        out.extend(65537u32.to_le_bytes());
        let mut text = base64::engine::general_purpose::STANDARD.encode(out).into_bytes();
        text.extend(b" Vinyl\0");
        text
    }
}

struct Packet {
    command: u32,
    first: u32,
    second: u32,
    data: Vec<u8>,
}

pub struct Tv<'a> {
    stream: TcpStream,
    largest: usize,
    next: u32,
    stopped: &'a dyn Fn() -> bool,
}

pub fn answers(host: &str, port: u16, wait: Duration) -> bool {
    host.parse().is_ok_and(|ip| TcpStream::connect_timeout(&SocketAddr::new(ip, port), wait).is_ok())
}

impl<'a> Tv<'a> {
    pub fn connect(host: &str, port: u16, key: &Key, stopped: &'a dyn Fn() -> bool, asked: impl Fn()) -> Result<Self, Trouble> {
        let ip = host.parse().map_err(|_| Trouble::Away)?;
        let stream = TcpStream::connect_timeout(&SocketAddr::new(ip, port), REACH).map_err(|_| Trouble::Away)?;
        stream.set_nodelay(true)?;
        stream.set_read_timeout(Some(Duration::from_millis(400)))?;
        stream.set_write_timeout(Some(Duration::from_secs(30)))?;
        let mut tv = Self { stream, largest: PIECE, next: 1, stopped };
        tv.send(CNXN, VERSION, LARGEST as u32, b"host::\0")?;
        let mut tried = 0;
        loop {
            let packet = tv.take(if tried > 1 { PATIENCE } else { QUIET })?;
            match packet.command {
                CNXN => {
                    tv.largest = (packet.second as usize).clamp(4096, PIECE);
                    return Ok(tv);
                }
                STLS => return Err(Trouble::NeedsCode),
                AUTH if packet.first == TOKEN && tried == 0 => {
                    let signed = key.sign(&packet.data)?;
                    tv.send(AUTH, SIGNATURE, 0, &signed)?;
                    tried = 1;
                }
                AUTH if packet.first == TOKEN && tried == 1 => {
                    asked();
                    tv.send(AUTH, PUBLIC, 0, &key.public())?;
                    tried = 2;
                }
                AUTH => return Err(Trouble::NotAllowed),
                _ => {}
            }
        }
    }

    fn send(&mut self, command: u32, first: u32, second: u32, data: &[u8]) -> Result<(), Trouble> {
        let sum = data.iter().fold(0u32, |sum, b| sum.wrapping_add(*b as u32));
        let mut head = Vec::with_capacity(24 + data.len());
        for word in [command, first, second, data.len() as u32, sum, command ^ u32::MAX] {
            head.extend(word.to_le_bytes());
        }
        head.extend(data);
        Ok(self.stream.write_all(&head)?)
    }

    fn fill(&mut self, into: &mut [u8], wait: Duration) -> Result<(), Trouble> {
        let until = Instant::now() + wait;
        let mut at = 0;
        while at < into.len() {
            match self.stream.read(&mut into[at..]) {
                Ok(0) => return Err(Trouble::NotAllowed),
                Ok(n) => at += n,
                Err(why) if matches!(why.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut | ErrorKind::Interrupted) => {
                    if (self.stopped)() {
                        return Err(Trouble::Stopped);
                    }
                    if Instant::now() > until {
                        return Err(Trouble::NotAllowed);
                    }
                }
                Err(why) if why.kind() == ErrorKind::ConnectionReset => return Err(Trouble::NotAllowed),
                Err(why) => return Err(why.into()),
            }
        }
        Ok(())
    }

    fn take(&mut self, wait: Duration) -> Result<Packet, Trouble> {
        let mut head = [0u8; 24];
        self.fill(&mut head, wait)?;
        let word = |k: usize| u32::from_le_bytes([head[k * 4], head[k * 4 + 1], head[k * 4 + 2], head[k * 4 + 3]]);
        let (command, size) = (word(0), word(3) as usize);
        if word(5) != command ^ u32::MAX || size > LARGEST {
            return Err(Trouble::Broken("unexpected answer".into()));
        }
        let mut data = vec![0u8; size];
        self.fill(&mut data, REACH * 4)?;
        Ok(Packet { command, first: word(1), second: word(2), data })
    }

    fn open(&mut self, service: &str) -> Result<(u32, u32), Trouble> {
        let mine = self.next;
        self.next += 1;
        self.send(OPEN, mine, 0, format!("{service}\0").as_bytes())?;
        loop {
            let packet = self.take(QUIET)?;
            match packet.command {
                OKAY if packet.second == mine => return Ok((mine, packet.first)),
                CLSE if packet.second == mine => return Err(Trouble::Broken(format!("the TV refused {}", service.split(':').next().unwrap_or_default()))),
                _ => {}
            }
        }
    }

    fn rest(&mut self, (mine, theirs): (u32, u32), said: &mut Vec<u8>) -> Result<String, Trouble> {
        loop {
            let packet = self.take(QUIET * 2)?;
            match packet.command {
                WRTE if packet.second == mine => {
                    said.extend(&packet.data);
                    self.send(OKAY, mine, theirs, &[])?;
                }
                CLSE if packet.second == mine => {
                    self.send(CLSE, mine, theirs, &[])?;
                    return Ok(String::from_utf8_lossy(said).trim().to_string());
                }
                _ => {}
            }
        }
    }

    pub fn run(&mut self, words: &str) -> Result<String, Trouble> {
        let line = self.open(&format!("shell:{words}"))?;
        self.rest(line, &mut Vec::new())
    }

    pub fn install(&mut self, app: &[u8], sent: impl Fn(f32)) -> Result<(), Trouble> {
        let line = self.open(&format!("exec:cmd package install -r -S {}", app.len()))?;
        let mut said = Vec::new();
        for (k, piece) in app.chunks(self.largest).enumerate() {
            self.send(WRTE, line.0, line.1, piece)?;
            loop {
                let packet = self.take(QUIET)?;
                match packet.command {
                    OKAY if packet.second == line.0 => break,
                    WRTE if packet.second == line.0 => {
                        said.extend(&packet.data);
                        self.send(OKAY, line.0, line.1, &[])?;
                    }
                    CLSE if packet.second == line.0 => return Err(Trouble::Broken(String::from_utf8_lossy(&said).trim().to_string())),
                    _ => {}
                }
            }
            sent(((k + 1) * self.largest).min(app.len()) as f32 / app.len() as f32);
        }
        let answer = self.rest(line, &mut said)?;
        if answer.contains("Success") { Ok(()) } else { Err(Trouble::Broken(answer)) }
    }
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;
    use std::net::TcpListener;

    fn read(stream: &mut TcpStream) -> Option<Packet> {
        let mut head = [0u8; 24];
        stream.read_exact(&mut head).ok()?;
        let word = |k: usize| u32::from_le_bytes(head[k * 4..k * 4 + 4].try_into().unwrap());
        let mut data = vec![0u8; word(3) as usize];
        stream.read_exact(&mut data).ok()?;
        assert_eq!(word(4), data.iter().map(|b| *b as u32).sum::<u32>());
        Some(Packet { command: word(0), first: word(1), second: word(2), data })
    }

    fn write(stream: &mut TcpStream, command: u32, first: u32, second: u32, data: &[u8]) {
        for word in [command, first, second, data.len() as u32, 0, command ^ u32::MAX] {
            stream.write_all(&word.to_le_bytes()).unwrap();
        }
        stream.write_all(data).unwrap();
    }

    fn key_from(text: &[u8]) -> rsa::RsaPublicKey {
        let text = std::str::from_utf8(text).unwrap().split(' ').next().unwrap().to_string();
        let raw = base64::engine::general_purpose::STANDARD.decode(text).unwrap();
        assert_eq!((raw.len(), u32::from_le_bytes(raw[..4].try_into().unwrap())), (524, 64));
        let n = BigUint::from_bytes_le(&raw[8..264]);
        let word = BigUint::from(1u64 << 32);
        let minus = BigUint::from(u32::from_le_bytes(raw[4..8].try_into().unwrap()));
        assert_eq!((&n * minus) % &word, &word - BigUint::from(1u8));
        assert_eq!(BigUint::from_bytes_le(&raw[264..520]), (BigUint::from(1u8) << 4096) % &n);
        rsa::RsaPublicKey::new(n, BigUint::from(65537u32)).unwrap()
    }

    pub(crate) fn pretend_tv(knows: bool, says_yes: bool, abis: &'static str, verdict: &'static str) -> (u16, std::sync::mpsc::Receiver<(Vec<u8>, String)>) {
        let door = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = door.local_addr().unwrap().port();
        let (got, app) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let mut knows = knows;
            for s in door.incoming() {
                let mut s = s.unwrap();
                let Some(hello) = read(&mut s) else { continue };
                assert_eq!(hello.command, CNXN);
                let token = [7u8; 20];
                write(&mut s, AUTH, TOKEN, 0, &token);
                let signed = read(&mut s).unwrap();
                assert_eq!((signed.command, signed.first, signed.data.len()), (AUTH, SIGNATURE, 256));
                if !knows {
                    write(&mut s, AUTH, TOKEN, 0, &[9u8; 20]);
                    let shown = read(&mut s).unwrap();
                    assert_eq!((shown.command, shown.first), (AUTH, PUBLIC));
                    let padding = Pkcs1v15Sign { hash_len: Some(20), prefix: SHA1_PREFIX.into() };
                    key_from(&shown.data).verify(padding, &token, &signed.data).unwrap();
                    std::thread::sleep(Duration::from_millis(600));
                    if !says_yes {
                        return;
                    }
                }
                write(&mut s, CNXN, VERSION, 4096, b"device::ro.product.name=tele\0");
                let mut commands = String::new();
                while let Some(ask) = read(&mut s) {
                    if ask.command != OPEN {
                        continue;
                    }
                    let words = String::from_utf8(ask.data).unwrap().trim_end_matches('\0').to_string();
                    commands.push_str(&words);
                    commands.push('\n');
                    let (mine, theirs) = (40 + ask.first, ask.first);
                    write(&mut s, OKAY, mine, theirs, &[]);
                    let answer = if let Some(size) = words.strip_prefix("exec:cmd package install -r -S ") {
                        let size: usize = size.parse().unwrap();
                        let mut app = Vec::new();
                        while app.len() < size {
                            let piece = read(&mut s).unwrap();
                            assert!(piece.command == WRTE && piece.data.len() <= 4096);
                            app.extend(piece.data);
                            write(&mut s, OKAY, mine, theirs, &[]);
                        }
                        got.send((app, commands.clone())).unwrap();
                        verdict
                    } else if words.contains("abilist") {
                        abis
                    } else {
                        "Starting"
                    };
                    write(&mut s, WRTE, mine, theirs, answer.as_bytes());
                    assert_eq!(read(&mut s).unwrap().command, OKAY);
                    write(&mut s, CLSE, mine, theirs, &[]);
                    assert_eq!(read(&mut s).unwrap().command, CLSE);
                }
                knows = true;
            }
        });
        (port, app)
    }

    fn key() -> Key {
        let folder = std::env::temp_dir().join(format!("vinyl-tv-key-{}", uuid::Uuid::new_v4()));
        let path = folder.join("Televisor.key");
        std::fs::create_dir_all(&folder).unwrap();
        let key = Key::load(&path).unwrap();
        assert_eq!(Key::load(&path).unwrap().public(), key.public());
        std::fs::remove_dir_all(&folder).unwrap();
        key
    }

    #[test]
    fn the_app_reaches_a_tv_that_says_yes() {
        let key = key();
        let app: Vec<u8> = (0..30_000u32).map(|i| (i * 7) as u8).collect();
        for knows in [true, false] {
            let (port, got) = pretend_tv(knows, true, "armeabi-v7a", "Success\n");
            let asked = std::cell::Cell::new(false);
            let mut tv = Tv::connect("127.0.0.1", port, &key, &|| false, || asked.set(true)).unwrap();
            assert_eq!(asked.get(), !knows);
            assert_eq!(tv.run("getprop ro.product.cpu.abilist").unwrap(), "armeabi-v7a");
            tv.install(&app, |_| {}).unwrap();
            assert_eq!(got.recv().unwrap().0, app);
        }
    }

    #[test]
    fn a_no_or_a_failed_install_is_told_apart() {
        let key = key();
        let (port, _got) = pretend_tv(false, false, "", "");
        assert_eq!(Tv::connect("127.0.0.1", port, &key, &|| false, || {}).err(), Some(Trouble::NotAllowed));
        let (port, _got) = pretend_tv(true, true, "", "Failure [INSTALL_FAILED_INSUFFICIENT_STORAGE]");
        let mut tv = Tv::connect("127.0.0.1", port, &key, &|| false, || {}).unwrap();
        assert_eq!(tv.install(&[1, 2, 3], |_| {}).err(), Some(Trouble::Broken("Failure [INSTALL_FAILED_INSUFFICIENT_STORAGE]".into())));
        assert_eq!(Tv::connect("127.0.0.1", 1, &key, &|| false, || {}).err(), Some(Trouble::Away));
    }
}
