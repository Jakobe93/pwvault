//! Vault format, crypto and helpers. The file format matches the NXT Vault web apps
//! byte for byte, so a backup from either side opens in the other:
//! PBKDF2-HMAC-SHA256 (600k) -> AES-256-GCM over the vault JSON, fields base64.

use aes_gcm::aead::{Aead, KeyInit};
use aes_gcm::{Aes256Gcm, Nonce};
use aes_gcm::aead::consts::U12;
use base64::engine::general_purpose::STANDARD as B64;
use base64::Engine;
use hmac::{Hmac, KeyInit as _, Mac};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::collections::BTreeMap;
use std::time::{SystemTime, UNIX_EPOCH};
use zeroize::Zeroizing;

pub const ITER: u32 = 600_000;
pub const PIN_ITER: u32 = 1_000_000;
pub const PIN_TRIES: u32 = 5;

pub type Key = Zeroizing<[u8; 32]>;

/* ------------------------------------------------------------------ format */

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Kdf {
    pub name: String,
    pub iter: u32,
    pub salt: String,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Blob {
    pub app: String,
    pub v: u32,
    pub kdf: Kdf,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cipher: Option<String>,
    pub iv: String,
    pub ct: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub saved: Option<String>,
}

impl Blob {
    pub fn valid(&self) -> bool {
        self.app == "nxt-vault" && !self.kdf.salt.is_empty() && self.kdf.iter > 0 && !self.iv.is_empty() && !self.ct.is_empty()
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Preset { pub name: String, pub opts: GenOpts }

fn d15() -> u32 { 15 }
fn d30() -> u32 { 30 }

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Settings {
    #[serde(default = "d15")]
    pub autolock: u32,
    #[serde(default = "d30")]
    pub clip: u32,
    #[serde(default, rename = "lockHidden")]
    pub lock_hidden: bool,
    #[serde(default, rename = "genPresets", skip_serializing_if = "Vec::is_empty")]
    pub presets: Vec<Preset>,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}
impl Default for Settings {
    fn default() -> Self {
        Settings { autolock: 15, clip: 30, lock_hidden: false, presets: vec![], extra: Map::new() }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
pub struct Item {
    pub id: String,
    #[serde(rename = "type")]
    pub kind: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub fav: bool,
    #[serde(default)]
    pub notes: String,
    #[serde(default)]
    pub created: f64,
    #[serde(default)]
    pub updated: f64,
    #[serde(default, rename = "pwAt")]
    pub pw_at: f64,
    #[serde(default, deserialize_with = "string_map")]
    pub f: BTreeMap<String, String>,
    /// Earlier passwords, newest first (kept up to 10).
    #[serde(default, rename = "pwHistory", skip_serializing_if = "Vec::is_empty")]
    pub history: Vec<PwOld>,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

fn string_map<'de, D: serde::Deserializer<'de>>(d: D) -> Result<BTreeMap<String, String>, D::Error> {
    let m: BTreeMap<String, Value> = BTreeMap::deserialize(d)?;
    Ok(m.into_iter()
        .filter_map(|(k, v)| match v {
            Value::String(s) => Some((k, s)),
            Value::Null => None,
            other => Some((k, other.to_string())),
        })
        .collect())
}

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
pub struct PwOld {
    pub v: String,
    /// when it stopped being the password (ms)
    pub t: f64,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
pub struct Vault {
    #[serde(default)]
    pub v: u32,
    #[serde(default)]
    pub created: f64,
    #[serde(default)]
    pub settings: Settings,
    #[serde(default)]
    pub items: Vec<Item>,
    /// id -> deleted-at (ms). Lets two copies of the vault merge without deleted items coming back.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub deleted: BTreeMap<String, f64>,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

impl Vault {
    pub fn new() -> Self {
        Vault { v: 1, created: now_ms(), ..Default::default() }
    }
    /// Merge another copy into this one: newest `updated` wins per item, deletions stick.
    pub fn merge(&mut self, other: &Vault) {
        for (id, t) in &other.deleted {
            let e = self.deleted.entry(id.clone()).or_insert(*t);
            if *t > *e { *e = *t; }
        }
        for it in &other.items {
            match self.items.iter_mut().find(|x| x.id == it.id) {
                Some(mine) => { if it.updated > mine.updated { *mine = it.clone(); } }
                None => self.items.push(it.clone()),
            }
        }
        let del = self.deleted.clone();
        self.items.retain(|it| match del.get(&it.id) { Some(t) => it.updated > *t, None => true });
    }
}

/* ------------------------------------------------------------------ crypto */

pub fn rand_bytes<const N: usize>() -> [u8; N] {
    let mut b = [0u8; N];
    getrandom::fill(&mut b).expect("system random source");
    b
}
pub fn b64(b: &[u8]) -> String { B64.encode(b) }
pub fn unb64(s: &str) -> Option<Vec<u8>> { B64.decode(s.trim()).ok() }

pub fn derive(pw: &[u8], salt: &[u8], iter: u32) -> Key {
    let mut k = Zeroizing::new([0u8; 32]);
    pbkdf2::pbkdf2_hmac::<sha2::Sha256>(pw, salt, iter, &mut k[..]);
    k
}

pub fn aes_encrypt(key: &[u8; 32], plain: &[u8]) -> (Vec<u8>, Vec<u8>) {
    let iv = rand_bytes::<12>();
    let c = Aes256Gcm::new_from_slice(key).expect("key length");
    let ct = c.encrypt(&nonce(&iv), plain).expect("encrypt");
    (iv.to_vec(), ct)
}
pub fn aes_decrypt(key: &[u8; 32], iv: &[u8], ct: &[u8]) -> Option<Vec<u8>> {
    if iv.len() != 12 { return None; }
    let c = Aes256Gcm::new_from_slice(key).ok()?;
    c.decrypt(&nonce(iv), ct).ok()
}
fn nonce(iv: &[u8]) -> Nonce<U12> {
    let mut n = Nonce::<U12>::default();
    n.copy_from_slice(iv);
    n
}

pub fn seal(key: &[u8; 32], salt: &[u8], iter: u32, vault: &Vault) -> Blob {
    let json = Zeroizing::new(serde_json::to_vec(vault).expect("serialize"));
    let (iv, ct) = aes_encrypt(key, &json);
    Blob {
        app: "nxt-vault".into(), v: 1,
        kdf: Kdf { name: "PBKDF2-SHA256".into(), iter, salt: b64(salt) },
        cipher: Some("AES-256-GCM".into()), iv: b64(&iv), ct: b64(&ct), saved: Some(iso_now()),
    }
}
pub fn open_with_key(key: &[u8; 32], blob: &Blob) -> Option<Vault> {
    let pt = Zeroizing::new(aes_decrypt(key, &unb64(&blob.iv)?, &unb64(&blob.ct)?)?);
    let mut v: Vault = serde_json::from_slice(&pt).ok()?;
    if v.v == 0 { v.v = 1; }
    Some(v)
}
pub fn open_with_password(pw: &str, blob: &Blob) -> Option<(Key, Vec<u8>, Vault)> {
    let salt = unb64(&blob.kdf.salt)?;
    let key = derive(pw.as_bytes(), &salt, blob.kdf.iter);
    let v = open_with_key(&key, blob)?;
    Some((key, salt, v))
}

/* --------------------------------------------------------------------- PIN */

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct PinWrap {
    pub v: u32,
    pub vsalt: String,
    pub iter: u32,
    pub salt: String,
    pub iv: String,
    pub ct: String,
    #[serde(default)]
    pub tries: u32,
    pub len: usize,
}
pub fn wrap_pin(key: &[u8; 32], vault_salt: &[u8], pin: &str) -> PinWrap {
    let ps = rand_bytes::<16>();
    let pk = derive(pin.as_bytes(), &ps, PIN_ITER);
    let (iv, ct) = aes_encrypt(&pk, &key[..]);
    PinWrap { v: 1, vsalt: b64(vault_salt), iter: PIN_ITER, salt: b64(&ps), iv: b64(&iv), ct: b64(&ct), tries: 0, len: pin.len() }
}
pub fn unwrap_pin(w: &PinWrap, pin: &str) -> Option<Key> {
    let pk = derive(pin.as_bytes(), &unb64(&w.salt)?, w.iter);
    let raw = Zeroizing::new(aes_decrypt(&pk, &unb64(&w.iv)?, &unb64(&w.ct)?)?);
    if raw.len() != 32 { return None; }
    let mut k = Zeroizing::new([0u8; 32]);
    k.copy_from_slice(&raw);
    Some(k)
}
pub fn weak_pin(p: &str) -> bool {
    let b = p.as_bytes();
    b.iter().all(|c| *c == b[0]) || "01234567890".contains(p) || "09876543210".contains(p)
}

/* ------------------------------------------------------------------- time */

pub fn now_ms() -> f64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis() as f64).unwrap_or(0.0)
}
/// `2026-11-28T03:30:54.123Z`, the same shape as JavaScript's toISOString().
pub fn iso_now() -> String {
    let ms = now_ms() as i64;
    let (secs, milli) = (ms.div_euclid(1000), ms.rem_euclid(1000));
    let days = secs.div_euclid(86400);
    let sod = secs.rem_euclid(86400);
    let (y, m, d) = civil_from_days(days);
    format!("{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}.{milli:03}Z", sod / 3600, sod % 3600 / 60, sod % 60)
}
fn civil_from_days(z: i64) -> (i64, u32, u32) {
    let z = z + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (if m <= 2 { y + 1 } else { y }, m, d)
}
pub fn ago(ts: f64) -> String {
    if ts <= 0.0 { return "—".into(); }
    let s = (now_ms() - ts) / 1000.0;
    if s < 60.0 { return "JUST NOW".into(); }
    if s < 3600.0 { return format!("{} MIN AGO", (s / 60.0) as u64); }
    if s < 86400.0 { return format!("{} H AGO", (s / 3600.0) as u64); }
    let d = (s / 86400.0) as u64;
    if d < 30 { return format!("{d} {} AGO", if d == 1 { "DAY" } else { "DAYS" }); }
    if d < 365 { return format!("{} MO AGO", d / 30); }
    format!("{} YR AGO", d / 365)
}
pub fn new_id() -> String {
    let b = rand_bytes::<16>();
    let h: String = b.iter().map(|x| format!("{x:02x}")).collect();
    format!("{}-{}-4{}-{}-{}", &h[0..8], &h[8..12], &h[13..16], &h[16..20], &h[20..32])
}

/* ------------------------------------------------------------------- random */

pub fn rand_below(n: u32) -> u32 {
    let lim = (u32::MAX / n) * n;
    loop {
        let v = u32::from_le_bytes(rand_bytes::<4>());
        if v < lim { return v % n; }
    }
}

/* ----------------------------------------------------------- breach check */

/// SHA-1 of a password as upper-case hex, split into the 5-character prefix that is sent
/// and the 35-character suffix that stays here (k-anonymity, as Have I Been Pwned expects).
pub fn pwned_parts(pw: &str) -> (String, String) {
    use sha1::Digest;
    let h: String = sha1::Sha1::digest(pw.as_bytes()).iter().map(|b| format!("{b:02X}")).collect();
    (h[..5].to_string(), h[5..].to_string())
}
/// Finds our suffix in a `/range/` response (`SUFFIX:COUNT` lines). Padding lines have count 0.
pub fn pwned_count(range_body: &str, suffix: &str) -> u64 {
    range_body.lines().filter_map(|l| l.trim().split_once(':')).find(|(s, _)| s.eq_ignore_ascii_case(suffix))
        .and_then(|(_, c)| c.trim().parse().ok()).unwrap_or(0)
}

/* ---------------------------------------------------------- Windows Hello */

/// Vault key wrapped with a key derived from a Windows Hello signature (TPM-held key).
#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct HelloWrap { pub v: u32, pub vsalt: String, pub challenge: String, pub iv: String, pub ct: String }
fn hello_key(sig: &[u8]) -> Key {
    use sha2::Digest;
    let d = sha2::Sha256::digest([b"nxt-vault-hello-v1".as_slice(), sig].concat());
    let mut k = Zeroizing::new([0u8; 32]);
    k.copy_from_slice(&d);
    k
}
pub fn hello_wrap(key: &[u8; 32], vault_salt: &[u8], challenge: &[u8], sig: &[u8]) -> HelloWrap {
    let (iv, ct) = aes_encrypt(&hello_key(sig), &key[..]);
    HelloWrap { v: 1, vsalt: b64(vault_salt), challenge: b64(challenge), iv: b64(&iv), ct: b64(&ct) }
}
pub fn hello_unwrap(w: &HelloWrap, sig: &[u8]) -> Option<Key> {
    let raw = Zeroizing::new(aes_decrypt(&hello_key(sig), &unb64(&w.iv)?, &unb64(&w.ct)?)?);
    if raw.len() != 32 { return None; }
    let mut k = Zeroizing::new([0u8; 32]);
    k.copy_from_slice(&raw);
    Some(k)
}

/* --------------------------------------------------------------- generator */

pub static WORDS_RAW: &str = include_str!("../assets/eff-words.txt");
pub fn words() -> Vec<&'static str> { WORDS_RAW.split_whitespace().collect() }

#[derive(Clone, Serialize, Deserialize, PartialEq, Debug)]
pub struct GenOpts { pub phrase: bool, pub len: u32, pub up: bool, pub lo: bool, pub dg: bool, pub sy: bool, pub amb: bool, pub words: u32, pub sep: char, pub cap: bool, pub num: bool }
impl Default for GenOpts {
    fn default() -> Self { GenOpts { phrase: false, len: 20, up: true, lo: true, dg: true, sy: true, amb: false, words: 5, sep: '-', cap: true, num: true } }
}
fn sets(o: &GenOpts) -> Vec<Vec<char>> {
    let mut v = vec![];
    let f = |s: &str| -> Vec<char> { s.chars().filter(|c| !o.amb || !"Il1O0o".contains(*c)).collect() };
    if o.up { v.push(f("ABCDEFGHIJKLMNOPQRSTUVWXYZ")); }
    if o.lo { v.push(f("abcdefghijklmnopqrstuvwxyz")); }
    if o.dg { v.push(f("0123456789")); }
    if o.sy { v.push(f("!@#$%^&*-_=+?.:;~")); }
    if v.is_empty() { v.push(f("abcdefghijklmnopqrstuvwxyz")); }
    v
}
pub fn generate(o: &GenOpts, words: &[&str]) -> String {
    if o.phrase {
        let mut w: Vec<String> = (0..o.words).map(|_| {
            let x = words[rand_below(words.len() as u32) as usize];
            if o.cap { let mut c = x.chars(); match c.next() { Some(f) => f.to_uppercase().collect::<String>() + c.as_str(), None => String::new() } } else { x.to_string() }
        }).collect();
        if o.num { let i = rand_below(w.len() as u32) as usize; w[i].push_str(&rand_below(10).to_string()); }
        return w.join(&o.sep.to_string());
    }
    let ss = sets(o);
    let all: Vec<char> = ss.concat();
    let len = (o.len as usize).max(ss.len());
    loop {
        let s: String = (0..len).map(|_| all[rand_below(all.len() as u32) as usize]).collect();
        if ss.iter().all(|set| s.chars().any(|c| set.contains(&c))) { return s; }
    }
}
pub fn gen_bits(o: &GenOpts, nwords: usize) -> u32 {
    if o.phrase {
        let mut b = o.words as f64 * (nwords as f64).log2();
        if o.num { b += (10.0 * o.words as f64).log2(); }
        return b.round() as u32;
    }
    (o.len as f64 * (sets(o).concat().len() as f64).log2()).round() as u32
}
pub fn bits_score(b: u32) -> usize { if b < 28 { 0 } else if b < 36 { 1 } else if b < 60 { 2 } else if b < 80 { 3 } else { 4 } }
pub const SLBL: [&str; 5] = ["VERY WEAK", "WEAK", "FAIR", "STRONG", "EXCELLENT"];
pub fn crack_time(b: u32) -> String {
    let s = 2f64.powf(b as f64 - 1.0) / 1e10;
    if s < 1.0 { return "INSTANTLY".into(); }
    if s < 3600.0 { return format!("{} MIN", (s / 60.0).round().max(1.0)); }
    if s < 86400.0 { return format!("{} HOURS", (s / 3600.0).round()); }
    let y = s / 31_557_600.0;
    if y < 1.0 { return format!("{} DAYS", (s / 86400.0).round()); }
    if y < 1e3 { return format!("{} YEARS", y.round()); }
    if y < 1e6 { return format!("{}K YEARS", (y / 1e3).round()); }
    if y < 1e9 { return format!("{}M YEARS", (y / 1e6).round()); }
    "CENTURIES+".into()
}

/* ---------------------------------------------------------------- strength */

const COMMON: &str = "password 123456 123456789 12345678 12345 1234567 1234567890 qwerty abc123 password1 111111 123123 iloveyou admin welcome monkey dragon letmein football baseball sunshine princess qwerty123 1q2w3e4r 000000 654321 superman trustno1 master shadow michael jordan hello freedom whatever qazwsx passw0rd starwars login solo charlie donald 666666 121212 flower hottie loveme zaq1zaq1 batman 888888 asdfgh asdfghjkl zxcvbnm aa123456 lovely mustang access ninja azerty internet computer killer pokemon summer winter spring autumn secret changeme default";

pub fn strength(p: &str) -> usize {
    if p.is_empty() { return 0; }
    let low = p.to_lowercase();
    let common: Vec<&str> = COMMON.split(' ').collect();
    let stripped = low.trim_end_matches(|c: char| c.is_ascii_digit() || "!@#$.".contains(c));
    if common.contains(&low.as_str()) || (p.chars().count() < 12 && common.contains(&stripped)) { return 0; }
    let mut pool = 0.0;
    if p.chars().any(|c| c.is_ascii_lowercase()) { pool += 26.0; }
    if p.chars().any(|c| c.is_ascii_uppercase()) { pool += 26.0; }
    if p.chars().any(|c| c.is_ascii_digit()) { pool += 10.0; }
    if p.chars().any(|c| !c.is_ascii_alphanumeric()) { pool += 33.0; }
    let n = p.chars().count() as f64;
    let lp = f64::log2(pool);
    let mut bits = n * lp;
    let uniq = { let mut v: Vec<char> = p.chars().collect(); v.sort(); v.dedup(); v.len() as f64 };
    bits = bits.min(uniq * lp * 1.6);
    let cs: Vec<char> = p.chars().collect();
    if cs.windows(3).any(|w| w[0] == w[1] && w[1] == w[2]) { bits -= 10.0; }
    for seq in ["abc","bcd","cde","def","xyz","123","234","345","456","567","678","789","890","qwe","wer","ert","asd","sdf","zxc"] {
        if low.contains(seq) { bits -= 8.0; break; }
    }
    let letters_then_digits = {
        let t = p.trim_end_matches(|c: char| !c.is_ascii_alphanumeric());
        let extra = p.len() - t.len();
        let a = t.trim_end_matches(|c: char| c.is_ascii_digit());
        extra <= 1 && t.len() - a.len() <= 4 && !a.is_empty() && a.chars().all(|c| c.is_ascii_alphabetic())
    };
    if letters_then_digits && n < 14.0 { bits = bits.min(34.0); }
    if p.chars().all(|c| c.is_ascii_digit()) { bits = bits.min(n * 3.32); }
    if n < 12.0 && (low.contains("19") || low.contains("20")) && cs.windows(4).any(|w| w.iter().all(|c| c.is_ascii_digit()) && (w[0] == '1' && w[1] == '9' || w[0] == '2' && w[1] == '0')) { bits -= 6.0; }
    bits_score(bits.max(0.0).round() as u32)
}

/* -------------------------------------------------------------------- TOTP */

pub struct Totp { key: Vec<u8>, pub period: u64, pub digits: u32, algo: u8 }
fn b32(s: &str) -> Option<Vec<u8>> {
    const A: &str = "ABCDEFGHIJKLMNOPQRSTUVWXYZ234567";
    let (mut bits, mut val, mut out) = (0u32, 0u32, vec![]);
    for c in s.to_uppercase().chars().filter(|c| !" =-\t".contains(*c)) {
        let i = A.find(c)? as u32;
        val = (val << 5) | i; bits += 5;
        if bits >= 8 { out.push(((val >> (bits - 8)) & 255) as u8); bits -= 8; val &= (1 << bits) - 1; }
    }
    if out.is_empty() { None } else { Some(out) }
}
pub fn totp_spec(raw: &str) -> Option<Totp> {
    let raw = raw.trim();
    if raw.is_empty() { return None; }
    let (mut secret, mut period, mut digits, mut algo) = (raw.to_string(), 30u64, 6u32, 1u8);
    if raw.to_lowercase().starts_with("otpauth:") {
        let q = raw.split_once('?')?.1;
        secret.clear();
        for kv in q.split('&') {
            let (k, v) = kv.split_once('=').unwrap_or((kv, ""));
            let v = v.replace("%3D", "=").replace("%20", "");
            match k.to_lowercase().as_str() {
                "secret" => secret = v,
                "period" => period = v.parse().unwrap_or(30),
                "digits" => digits = v.parse().unwrap_or(6),
                "algorithm" => algo = match v.to_uppercase().as_str() { "SHA256" => 2, "SHA512" => 3, _ => 1 },
                _ => {}
            }
        }
    }
    Some(Totp { key: b32(&secret)?, period: period.max(1), digits: digits.clamp(6, 8), algo })
}
impl Totp {
    pub fn code_at(&self, unix_secs: u64) -> String {
        let ctr = (unix_secs / self.period).to_be_bytes();
        let h: Vec<u8> = match self.algo {
            2 => { let mut m = <Hmac<sha2::Sha256>>::new_from_slice(&self.key).unwrap(); m.update(&ctr); m.finalize().into_bytes().to_vec() }
            3 => { let mut m = <Hmac<sha2::Sha512>>::new_from_slice(&self.key).unwrap(); m.update(&ctr); m.finalize().into_bytes().to_vec() }
            _ => { let mut m = <Hmac<sha1::Sha1>>::new_from_slice(&self.key).unwrap(); m.update(&ctr); m.finalize().into_bytes().to_vec() }
        };
        let o = (h[h.len() - 1] & 15) as usize;
        let n = (((h[o] & 127) as u32) << 24) | ((h[o + 1] as u32) << 16) | ((h[o + 2] as u32) << 8) | h[o + 3] as u32;
        format!("{:0w$}", n % 10u32.pow(self.digits), w = self.digits as usize)
    }
    pub fn now(&self) -> (String, u64) {
        let s = (now_ms() / 1000.0) as u64;
        (self.code_at(s), self.period - s % self.period)
    }
}

/* --------------------------------------------------------------- item info */

pub struct TypeInfo { pub key: &'static str, pub name: &'static str, pub plural: &'static str }
pub const TYPES: [TypeInfo; 4] = [
    TypeInfo { key: "login", name: "Login", plural: "Logins" },
    TypeInfo { key: "card", name: "Card", plural: "Cards" },
    TypeInfo { key: "wifi", name: "Wi-Fi", plural: "Wi-Fi" },
    TypeInfo { key: "note", name: "Secure note", plural: "Notes" },
];
pub fn type_name(k: &str) -> &'static str { TYPES.iter().find(|t| t.key == k).map(|t| t.name).unwrap_or("Item") }

#[derive(Clone, Copy, PartialEq)]
pub enum FieldKind { Plain, Secret, Url, Totp, Mono, Choice }
pub fn fields(kind: &str) -> &'static [(&'static str, &'static str, FieldKind)] {
    use FieldKind::*;
    match kind {
        "login" => &[("username", "Username", Plain), ("password", "Password", Secret), ("url", "Website", Url), ("totp", "One-time code (2FA secret)", Totp)],
        "card" => &[("holder", "Cardholder", Plain), ("number", "Card number", Secret), ("expiry", "Expiry", Mono), ("cvv", "Security code", Secret), ("pin", "PIN", Secret)],
        "wifi" => &[("ssid", "Network name", Plain), ("password", "Password", Secret), ("security", "Security", Choice)],
        _ => &[],
    }
}
pub fn pw_field(kind: &str) -> Option<&'static str> { match kind { "login" | "wifi" => Some("password"), "card" => Some("number"), _ => None } }
pub fn user_field(kind: &str) -> Option<&'static str> { match kind { "login" => Some("username"), "wifi" => Some("ssid"), "card" => Some("holder"), _ => None } }

pub fn host_of(u: &str) -> String {
    let s = u.trim();
    let s = s.split("://").nth(if s.contains("://") { 1 } else { 0 }).unwrap_or(s);
    let h = s.split(['/', '?', '#']).next().unwrap_or(s);
    h.trim_start_matches("www.").to_string()
}
pub fn digits(s: &str) -> String { s.chars().filter(|c| c.is_ascii_digit()).collect() }
pub fn card_brand(n: &str) -> &'static str {
    let d = digits(n);
    if d.starts_with('4') { "VISA" }
    else if d.starts_with("51") || d.starts_with("52") || d.starts_with("53") || d.starts_with("54") || d.starts_with("55") || (d.len() >= 2 && ("22".."28").contains(&&d[..2])) { "MASTERCARD" }
    else if d.starts_with("34") || d.starts_with("37") { "AMEX" }
    else if d.starts_with("6011") || d.starts_with("65") { "DISCOVER" }
    else if d.is_empty() { "" } else { "CARD" }
}
pub fn sub_of(it: &Item) -> String {
    let g = |k: &str| it.f.get(k).cloned().unwrap_or_default();
    match it.kind.as_str() {
        "login" => { let u = g("username"); if !u.is_empty() { u } else { let h = host_of(&g("url")); if h.is_empty() { "No username".into() } else { h } } }
        "wifi" => { let s = g("ssid"); if s.is_empty() { "Wi-Fi network".into() } else { s } }
        "card" => { let n = digits(&g("number")); let b = card_brand(&n); format!("{}{}", if b.is_empty() { "Card" } else { b }, if n.len() >= 4 { format!(" •••• {}", &n[n.len() - 4..]) } else { String::new() }) }
        _ => it.notes.lines().next().unwrap_or("Empty note").to_string(),
    }
}

/* ------------------------------------------------------------------ health */

pub struct Health { pub total: usize, pub flags: BTreeMap<String, Vec<&'static str>>, pub weak: usize, pub reused: usize, pub old: usize, pub score: u32 }
pub fn health(items: &[Item]) -> Health {
    let with: Vec<&Item> = items.iter().filter(|i| (i.kind == "login" || i.kind == "wifi") && i.f.get("password").map(|p| !p.is_empty()).unwrap_or(false)).collect();
    let mut counts: BTreeMap<&str, usize> = BTreeMap::new();
    for it in &with { *counts.entry(it.f["password"].as_str()).or_default() += 1; }
    let year = 365.0 * 864e5;
    let now = now_ms();
    let mut flags = BTreeMap::new();
    for it in &with {
        let p = it.f["password"].as_str();
        let mut fl = vec![];
        if strength(p) <= 1 { fl.push("weak"); }
        if counts[p] > 1 { fl.push("reused"); }
        let t = if it.pw_at > 0.0 { it.pw_at } else if it.updated > 0.0 { it.updated } else { now };
        if now - t > year { fl.push("old"); }
        if !fl.is_empty() { flags.insert(it.id.clone(), fl); }
    }
    let n = |k: &str| flags.values().filter(|f: &&Vec<&str>| f.contains(&k)).count();
    let (weak, reused, old) = (n("weak"), n("reused"), n("old"));
    let score = if with.is_empty() { 100 } else { (100.0 * (with.len() - flags.len()) as f64 / with.len() as f64).round() as u32 };
    Health { total: with.len(), flags, weak, reused, old, score }
}

/* --------------------------------------------------------------------- CSV */

pub fn parse_csv(t: &str) -> Vec<Vec<String>> {
    let t = t.trim_start_matches('\u{feff}');
    let (mut rows, mut row, mut f, mut q) = (vec![], vec![], String::new(), false);
    let cs: Vec<char> = t.chars().collect();
    let mut i = 0;
    while i < cs.len() {
        let c = cs[i];
        if q {
            if c == '"' { if cs.get(i + 1) == Some(&'"') { f.push('"'); i += 1; } else { q = false; } } else { f.push(c); }
        } else if c == '"' { q = true; }
        else if c == ',' { row.push(std::mem::take(&mut f)); }
        else if c == '\n' || c == '\r' {
            if c == '\r' && cs.get(i + 1) == Some(&'\n') { i += 1; }
            row.push(std::mem::take(&mut f)); rows.push(std::mem::take(&mut row));
        } else { f.push(c); }
        i += 1;
    }
    if !f.is_empty() || !row.is_empty() { row.push(f); rows.push(row); }
    rows.into_iter().filter(|r: &Vec<String>| r.iter().any(|x| !x.trim().is_empty())).collect()
}
pub fn import_csv(text: &str) -> Result<Vec<Item>, &'static str> {
    let rows = parse_csv(text);
    if rows.len() < 2 { return Err("NO ROWS FOUND IN THAT FILE"); }
    let hd: Vec<String> = rows[0].iter().map(|h| h.trim().to_lowercase()).collect();
    let col = |names: &[&str]| names.iter().find_map(|n| hd.iter().position(|h| h == n));
    let c_type = col(&["type"]);
    let c_pw = col(&["password", "login_password"]);
    if c_pw.is_none() && c_type.is_none() { return Err("NO PASSWORD COLUMN IN THAT FILE"); }
    let c = |n: &[&str]| col(n);
    let (c_name, c_url, c_user, c_notes, c_totp) = (c(&["name", "title", "account"]), c(&["url", "login_uri", "website", "uri", "web site", "login url"]), c(&["username", "login_username", "user", "email", "login", "user name"]), c(&["notes", "note", "extra", "comments", "comment"]), c(&["totp", "login_totp", "otpauth", "one-time password", "otp"]));
    let (c_ssid, c_sec, c_holder, c_num, c_exp, c_cvv, c_pin) = (c(&["ssid"]), c(&["security"]), c(&["holder"]), c(&["number"]), c(&["expiry"]), c(&["cvv"]), c(&["pin"]));
    let now = now_ms();
    let mut out = vec![];
    for r in rows.iter().skip(1) {
        let g = |i: Option<usize>| i.and_then(|i| r.get(i)).map(|s| s.trim().to_string()).unwrap_or_default();
        let mut kind = g(c_type).to_lowercase();
        if !["login", "card", "wifi", "note"].contains(&kind.as_str()) { kind = "login".into(); }
        let mut it = Item { id: new_id(), kind: kind.clone(), name: g(c_name), notes: g(c_notes), created: now, updated: now, pw_at: now, ..Default::default() };
        if it.name.is_empty() { it.name = host_of(&g(c_url)); }
        if it.name.is_empty() { it.name = "Imported".into(); }
        let mut put = |k: &str, v: String| { if !v.is_empty() { it.f.insert(k.into(), v); } };
        match kind.as_str() {
            "login" => { put("username", g(c_user)); put("password", g(c_pw)); put("url", g(c_url)); put("totp", g(c_totp)); }
            "wifi" => { put("ssid", g(c_ssid)); put("password", g(c_pw)); let s = g(c_sec); put("security", if s.is_empty() { "WPA2".into() } else { s }); }
            "card" => { put("holder", g(c_holder)); put("number", g(c_num)); put("expiry", g(c_exp)); put("cvv", g(c_cvv)); put("pin", g(c_pin)); }
            _ => {}
        }
        if kind == "login" && !it.f.contains_key("password") && !it.f.contains_key("username") { continue; }
        out.push(it);
    }
    Ok(out)
}
pub fn export_csv(items: &[Item]) -> String {
    let cols = ["type", "name", "url", "username", "password", "totp", "notes", "ssid", "security", "holder", "number", "expiry", "cvv", "pin"];
    let q = |v: &str| if v.contains([',', '"', '\n', '\r']) { format!("\"{}\"", v.replace('"', "\"\"")) } else { v.to_string() };
    let mut s = cols.join(",");
    for it in items {
        s.push_str("\r\n");
        let row: Vec<String> = cols.iter().map(|c| q(match *c { "type" => &it.kind, "name" => &it.name, "notes" => &it.notes, k => it.f.get(k).map(|x| x.as_str()).unwrap_or("") })).collect();
        s.push_str(&row.join(","));
    }
    s
}

/* ------------------------------------------------------------ text lists */

/// One parsed line or block from a plain-text list, before it becomes an item.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Parsed { pub name: String, pub user: String, pub pass: String, pub url: String, pub notes: String }

fn label_of(k: &str) -> Option<&'static str> {
    let low = k.trim().to_lowercase();
    match low.trim_end_matches('.') {
        "user" | "username" | "user name" | "login" | "email" | "e-mail" | "mail" | "id" | "user id" | "userid" | "account" | "acct" => Some("user"),
        "pass" | "password" | "pw" | "pwd" | "passwd" | "pass word" | "passcode" | "pin" | "key" => Some("pass"),
        "site" | "url" | "website" | "web site" | "link" | "web" | "address" | "domain" => Some("url"),
        "name" | "title" | "service" | "app" | "for" => Some("name"),
        "note" | "notes" | "comment" | "comments" | "memo" => Some("notes"),
        _ => None,
    }
}
/// Splits `Label: value` (also `Label = value`, `Label - value`); returns None if the label isn't known.
fn split_labeled(line: &str) -> Option<(&'static str, String)> {
    for sep in [":", "=", " - ", "-"] {
        if let Some((k, v)) = line.split_once(sep) {
            if k.trim().split_whitespace().count() <= 2 {
                if let Some(l) = label_of(k) { return Some((l, v.trim().to_string())); }
            }
        }
    }
    None
}
fn looks_url(s: &str) -> bool {
    let t = s.trim().to_lowercase();
    if t.contains(' ') || t.contains('@') && !t.starts_with("http") { return false; }
    if t.starts_with("http://") || t.starts_with("https://") || t.starts_with("www.") { return true; }
    let host = t.split('/').next().unwrap_or("");
    let parts: Vec<&str> = host.split('.').collect();
    parts.len() >= 2 && parts.iter().all(|p| !p.is_empty() && p.chars().all(|c| c.is_ascii_alphanumeric() || c == '-'))
        && parts.last().map(|tld| tld.len() >= 2 && tld.chars().all(|c| c.is_ascii_alphabetic())).unwrap_or(false)
}
fn looks_email(s: &str) -> bool { let t = s.trim(); !t.contains(' ') && t.contains('@') && t.rsplit('@').next().map(|d| d.contains('.')).unwrap_or(false) }

fn split_line(line: &str) -> Vec<String> {
    for sep in ["\t", " | ", "|", " - ", " – ", " — ", " / ", ";", ","] {
        let parts: Vec<String> = line.split(sep).map(|p| p.trim().to_string()).filter(|p| !p.is_empty()).collect();
        if parts.len() >= 2 && parts.len() <= 5 { return parts; }
    }
    if let Some((a, b)) = line.split_once(':') {
        let (a, b) = (a.trim(), b.trim());
        if !a.is_empty() && !b.is_empty() && !b.starts_with("//") {
            let mut v = vec![a.to_string()];
            v.extend(split_line(b).into_iter().filter(|_| true));
            if v.len() == 1 { v.push(b.to_string()); }
            return v;
        }
    }
    let ws: Vec<String> = line.split("  ").map(|p| p.trim().to_string()).filter(|p| !p.is_empty()).collect();
    if ws.len() >= 2 && ws.len() <= 5 { return ws; }
    // plain spaces are risky (headings, sentences): only when the last word looks like a password
    let sp: Vec<String> = line.split_whitespace().map(|p| p.to_string()).collect();
    let pwish = |w: &str| !w.chars().all(|c| c.is_ascii_digit()) && w.chars().any(|c| c.is_ascii_digit() || !c.is_alphanumeric()) || (w.chars().any(|c| c.is_lowercase()) && w.chars().any(|c| c.is_uppercase()));
    if sp.len() >= 2 && sp.len() <= 4 && sp.last().map(|w| pwish(w)).unwrap_or(false) { return sp; }
    vec![line.trim().to_string()]
}
fn from_parts(parts: Vec<String>) -> Option<Parsed> {
    if parts.len() < 2 { return None; }
    let mut p = Parsed::default();
    let mut rest: Vec<String> = vec![];
    for x in parts {
        // `pw=Hello#123`, `user: jak` inside a line
        if let Some((field, v)) = split_labeled(&x) {
            if !v.is_empty() {
                match field { "pass" if p.pass.is_empty() => { p.pass = v; continue } "user" if p.user.is_empty() => { p.user = v; continue }
                    "url" if p.url.is_empty() => { p.url = v; continue } "name" if p.name.is_empty() => { p.name = v; continue } _ => {} }
            }
        }
        if p.url.is_empty() && looks_url(&x) { p.url = x; }
        else if p.user.is_empty() && looks_email(&x) { p.user = x; }
        else { rest.push(x); }
    }
    // password is the last of what's left; the name is the first; anything between is the username
    if !p.pass.is_empty() {
        if p.name.is_empty() && !rest.is_empty() { p.name = rest.remove(0); }
        if p.user.is_empty() && !rest.is_empty() { p.user = rest.remove(0); }
        if !rest.is_empty() { p.notes = rest.join(" "); }
        rest.clear();
    }
    match rest.len() {
        0 if !p.pass.is_empty() => {}
        0 => return None,
        1 => { p.pass = rest.pop().unwrap(); }
        2 if !p.url.is_empty() && p.user.is_empty() => {
            // `site | user | pass`
            p.pass = rest.pop().unwrap();
            p.user = rest.pop().unwrap();
        }
        _ => {
            p.pass = rest.pop().unwrap();
            p.name = rest.remove(0);
            if !rest.is_empty() {
                if p.user.is_empty() { p.user = rest.remove(0); }
                if !rest.is_empty() { p.notes = rest.join(" "); }
            }
        }
    }
    if p.name.is_empty() { p.name = if !p.url.is_empty() { host_of(&p.url) } else { p.user.split('@').nth(1).unwrap_or("").to_string() }; }
    if p.name.is_empty() || p.pass.is_empty() { return None; }
    Some(p)
}

/// Reads a hand-written list. Handles one entry per line (`Amazon - me@x.com - hunter2`,
/// `github.com | Jakobe93 | pass`, `Netflix: pass`), and blocks of labelled lines:
///   Amazon
///   user: me@x.com
///   pass: hunter2
/// Returns the entries found and the lines that could not be read.
pub fn parse_text_list(text: &str) -> (Vec<Parsed>, Vec<String>) {
    let text = text.trim_start_matches('\u{feff}');
    let lines: Vec<&str> = text.lines().map(|l| l.trim()).collect();
    let nonempty: Vec<&&str> = lines.iter().filter(|l| !l.is_empty()).collect();
    if nonempty.is_empty() { return (vec![], vec![]); }
    let labeled = nonempty.iter().filter(|l| split_labeled(l).is_some()).count();
    let (mut out, mut skipped) = (vec![], vec![]);
    if labeled * 3 >= nonempty.len() {
        // block mode
        let mut cur = Parsed::default();
        let mut cur_lines: Vec<String> = vec![];
        let flush = |cur: &mut Parsed, cur_lines: &mut Vec<String>, out: &mut Vec<Parsed>, skipped: &mut Vec<String>| {
            if cur.name.is_empty() { cur.name = if !cur.url.is_empty() { host_of(&cur.url) } else { String::new() }; }
            if !cur.pass.is_empty() && !cur.name.is_empty() { out.push(std::mem::take(cur)); }
            else if !cur_lines.is_empty() { skipped.extend(cur_lines.drain(..)); }
            *cur = Parsed::default(); cur_lines.clear();
        };
        for l in lines {
            if l.is_empty() { flush(&mut cur, &mut cur_lines, &mut out, &mut skipped); continue; }
            match split_labeled(l) {
                Some((field, v)) => {
                    let slot = match field { "user" => &mut cur.user, "pass" => &mut cur.pass, "url" => &mut cur.url, "name" => &mut cur.name, _ => &mut cur.notes };
                    if !slot.is_empty() && field != "notes" { flush(&mut cur, &mut cur_lines, &mut out, &mut skipped); }
                    let slot = match field { "user" => &mut cur.user, "pass" => &mut cur.pass, "url" => &mut cur.url, "name" => &mut cur.name, _ => &mut cur.notes };
                    if field == "notes" && !slot.is_empty() { slot.push('\n'); }
                    slot.push_str(&v);
                    cur_lines.push(l.to_string());
                }
                None => {
                    if !cur.pass.is_empty() || !cur.user.is_empty() { flush(&mut cur, &mut cur_lines, &mut out, &mut skipped); }
                    if cur.name.is_empty() { if looks_url(l) { cur.url = l.to_string(); } else { cur.name = l.trim_end_matches(':').to_string(); } }
                    else { if !cur.notes.is_empty() { cur.notes.push('\n'); } cur.notes.push_str(l); }
                    cur_lines.push(l.to_string());
                }
            }
        }
        flush(&mut cur, &mut cur_lines, &mut out, &mut skipped);
    } else {
        for l in lines.into_iter().filter(|l| !l.is_empty()) {
            match from_parts(split_line(l)) { Some(p) => out.push(p), None => skipped.push(l.to_string()) }
        }
    }
    (out, skipped)
}
pub fn parsed_to_item(p: &Parsed) -> Item {
    let now = now_ms();
    let mut it = Item { id: new_id(), kind: "login".into(), name: p.name.clone(), notes: p.notes.clone(), created: now, updated: now, pw_at: now, ..Default::default() };
    if !p.user.is_empty() { it.f.insert("username".into(), p.user.clone()); }
    if !p.pass.is_empty() { it.f.insert("password".into(), p.pass.clone()); }
    if !p.url.is_empty() { it.f.insert("url".into(), p.url.clone()); }
    it
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn text_lines() {
        let (v, sk) = parse_text_list("Amazon - jak@example.com - Kv7#pQ2\ngithub.com | Jakobe93 | R8$wq\nNetflix: summer2024\nSteam jakobe_rp hunter22\njust a heading\n");
        assert_eq!(v.len(), 4, "{v:?} {sk:?}");
        assert_eq!(v[0], Parsed { name: "Amazon".into(), user: "jak@example.com".into(), pass: "Kv7#pQ2".into(), ..Default::default() });
        assert_eq!((v[1].name.as_str(), v[1].user.as_str(), v[1].pass.as_str(), v[1].url.as_str()), ("github.com", "Jakobe93", "R8$wq", "github.com"));
        assert_eq!((v[2].name.as_str(), v[2].pass.as_str()), ("Netflix", "summer2024"));
        assert_eq!((v[3].name.as_str(), v[3].user.as_str(), v[3].pass.as_str()), ("Steam", "jakobe_rp", "hunter22"));
        assert_eq!(sk, vec!["just a heading".to_string()]);
        let (w, _) = parse_text_list("Old forum stuff, pw=Hello#123\nmy list from 2023\n");
        assert_eq!(w.len(), 1);
        assert_eq!((w[0].name.as_str(), w[0].pass.as_str()), ("Old forum stuff", "Hello#123"));
    }
    #[test]
    fn text_blocks() {
        let (v, sk) = parse_text_list("Amazon\nEmail: jak@example.com\nPassword: Kv7#pQ2\n\nGitHub\nuser: Jakobe93\npass: R8$wq\nsite: github.com\n\nWifi\nPassword: maple-lantern\n");
        assert_eq!(v.len(), 3, "{v:?} {sk:?}");
        assert_eq!((v[0].name.as_str(), v[0].user.as_str(), v[0].pass.as_str()), ("Amazon", "jak@example.com", "Kv7#pQ2"));
        assert_eq!(v[1].url, "github.com");
        assert_eq!((v[2].name.as_str(), v[2].pass.as_str()), ("Wifi", "maple-lantern"));
        let (v2, _) = parse_text_list("Amazon\nuser: a\npass: b\nNetflix\nuser: c\npass: d\n");
        assert_eq!(v2.len(), 2);
        assert_eq!(v2[1].name, "Netflix");
    }
    #[test]
    fn pwned_kanon() {
        let (p, s) = pwned_parts("password");
        assert_eq!(p, "5BAA6");
        assert_eq!(s, "1E4C9B93F3F0682250B6CF8331B7EE68FD8");
        assert_eq!(pwned_count("0018A45C4D1DEF81644B54AB7F969B88D65:1\r\n1E4C9B93F3F0682250B6CF8331B7EE68FD8:9545824\r\n", &s), 9545824);
        assert_eq!(pwned_count("ABC:0", &s), 0);
    }
    #[test]
    fn hello_roundtrip() {
        let key = Zeroizing::new([7u8; 32]);
        let w = hello_wrap(&key, b"salt", b"chal", b"signature-bytes");
        assert!(hello_unwrap(&w, b"other").is_none());
        assert_eq!(&hello_unwrap(&w, b"signature-bytes").unwrap()[..], &key[..]);
    }
    #[test]
    fn history_roundtrip() {
        let mut it = Item { id: "1".into(), kind: "login".into(), ..Default::default() };
        it.history.push(PwOld { v: "old".into(), t: 1.0 });
        let j = serde_json::to_string(&it).unwrap();
        assert!(j.contains("pwHistory"));
        let back: Item = serde_json::from_str(&j).unwrap();
        assert_eq!(back.history[0].v, "old");
        let plain: Item = serde_json::from_str(r#"{"id":"2","type":"note"}"#).unwrap();
        assert!(plain.history.is_empty());
    }
    #[test]
    fn totp_rfc6238() {
        let mut t = totp_spec("GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQ").unwrap();
        t.digits = 8;
        assert_eq!(t.code_at(59), "94287082");
        assert_eq!(t.code_at(1111111109), "07081804");
    }
    #[test]
    fn roundtrip_and_pin() {
        let salt = rand_bytes::<16>();
        let key = derive(b"correct horse", &salt, 1000);
        let mut v = Vault::new();
        v.items.push(Item { id: new_id(), kind: "login".into(), name: "A".into(), ..Default::default() });
        let blob = seal(&key, &salt, 1000, &v);
        assert!(open_with_password("wrong", &blob).is_none());
        let (_, _, back) = open_with_password("correct horse", &blob).unwrap();
        assert_eq!(back.items[0].name, "A");
        let w = wrap_pin(&key, &salt, "482916");
        assert!(unwrap_pin(&w, "111111").is_none());
        assert_eq!(&unwrap_pin(&w, "482916").unwrap()[..], &key[..]);
    }
    #[test]
    fn iso_format() {
        let s = iso_now();
        assert_eq!(s.len(), 24);
        assert!(s.ends_with('Z') && &s[4..5] == "-" && &s[10..11] == "T");
    }
    #[test]
    fn csv_quotes() {
        let items = import_csv("name,url,username,password,note\n\"Test, Inc\",test.com,bob,\"pa\"\"ss\",hi\n").unwrap();
        assert_eq!(items[0].name, "Test, Inc");
        assert_eq!(items[0].f["password"], "pa\"ss");
    }
    #[test]
    fn strength_basics() {
        assert!(strength("password1") == 0);
        assert!(strength("summer2024") <= 1);
        assert!(strength("Kv7#pQ2!xLm9&Rt4") >= 3);
    }
    #[test]
    fn merge_rules() {
        let mut a = Vault::new();
        let mut b = Vault::new();
        a.items.push(Item { id: "1".into(), kind: "note".into(), name: "old".into(), updated: 1.0, ..Default::default() });
        b.items.push(Item { id: "1".into(), kind: "note".into(), name: "new".into(), updated: 2.0, ..Default::default() });
        b.items.push(Item { id: "2".into(), kind: "note".into(), name: "gone".into(), updated: 1.0, ..Default::default() });
        a.deleted.insert("2".into(), 5.0);
        a.merge(&b);
        assert_eq!(a.items.len(), 1);
        assert_eq!(a.items[0].name, "new");
    }
}
