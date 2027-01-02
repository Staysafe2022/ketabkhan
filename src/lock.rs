
use crate::ffi::wipe;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::sync::{Mutex, MutexGuard};


const K: [u32; 64] = [
    0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4, 0xab1c5ed5, 0xd807aa98, 0x12835b01, 0x243185be,
    0x550c7dc3, 0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174, 0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f, 0x4a7484aa,
    0x5cb0a9dc, 0x76f988da, 0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7, 0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967, 0x27b70a85,
    0x2e1b2138, 0x4d2c6dfc, 0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85, 0xa2bfe8a1, 0xa81a664b, 0xc24b8b70, 0xc76c51a3,
    0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070, 0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f,
    0x682e6ff3, 0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7, 0xc67178f2,
];

const H0: [u32; 8] = [0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab, 0x5be0cd19];

fn compress(state: &mut [u32; 8], block: &[u8; 64]) {
    let mut w = [0u32; 64];
    for i in 0..16 {
        w[i] = u32::from_be_bytes([block[4 * i], block[4 * i + 1], block[4 * i + 2], block[4 * i + 3]]);
    }
    for i in 16..64 {
        let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
        let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
        w[i] = w[i - 16].wrapping_add(s0).wrapping_add(w[i - 7]).wrapping_add(s1);
    }
    let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut h] = *state;
    for i in 0..64 {
        let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
        let ch = (e & f) ^ (!e & g);
        let t1 = h.wrapping_add(s1).wrapping_add(ch).wrapping_add(K[i]).wrapping_add(w[i]);
        let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
        let maj = (a & b) ^ (a & c) ^ (b & c);
        let t2 = s0.wrapping_add(maj);
        h = g;
        g = f;
        f = e;
        e = d.wrapping_add(t1);
        d = c;
        c = b;
        b = a;
        a = t1.wrapping_add(t2);
    }
    for (s, v) in state.iter_mut().zip([a, b, c, d, e, f, g, h]) {
        *s = s.wrapping_add(v);
    }
    wipe::u32s(&mut w);
}

#[derive(Clone)]
struct Sha256 {
    state: [u32; 8],
    buf: [u8; 64],
    fill: usize,
    total: u64,
}

impl Drop for Sha256 {
    fn drop(&mut self) {
        wipe::u32s(&mut self.state);
        wipe::bytes(&mut self.buf);
        self.fill = 0;
        self.total = 0;
    }
}

impl Sha256 {
    fn new() -> Sha256 {
        Sha256 { state: H0, buf: [0; 64], fill: 0, total: 0 }
    }

    fn update(&mut self, mut data: &[u8]) {
        self.total = self.total.wrapping_add(data.len() as u64);
        if self.fill > 0 {
            let take = (64 - self.fill).min(data.len());
            self.buf[self.fill..self.fill + take].copy_from_slice(&data[..take]);
            self.fill += take;
            data = &data[take..];
            if self.fill == 64 {
                let mut block = self.buf;
                compress(&mut self.state, &block);
                wipe::bytes(&mut block);
                self.fill = 0;
            }
        }
        while data.len() >= 64 {
            let mut block = [0u8; 64];
            block.copy_from_slice(&data[..64]);
            compress(&mut self.state, &block);
            wipe::bytes(&mut block);
            data = &data[64..];
        }
        if !data.is_empty() {
            self.buf[..data.len()].copy_from_slice(data);
            self.fill = data.len();
        }
    }

    fn finish(mut self) -> [u8; 32] {
        let bits = self.total.wrapping_mul(8);
        let mut pad = [0u8; 72];
        pad[0] = 0x80;
        let zeros = (119 - self.fill) % 64;
        let n = 1 + zeros;
        pad[n..n + 8].copy_from_slice(&bits.to_be_bytes());
        self.update(&pad[..n + 8]);
        let mut out = [0u8; 32];
        for (i, v) in self.state.iter().enumerate() {
            out[4 * i..4 * i + 4].copy_from_slice(&v.to_be_bytes());
        }
        wipe::bytes(&mut pad);
        out
    }
}

pub fn sha256(data: &[u8]) -> [u8; 32] {
    let mut h = Sha256::new();
    h.update(data);
    h.finish()
}

struct Hmac {
    inner: Sha256,
    outer: Sha256,
}

impl Hmac {
    fn new(key: &[u8]) -> Hmac {
        let mut block = [0u8; 64];
        if key.len() > 64 {
            block[..32].copy_from_slice(&sha256(key));
        } else {
            block[..key.len()].copy_from_slice(key);
        }
        let (mut ipad, mut opad) = ([0u8; 64], [0u8; 64]);
        for i in 0..64 {
            ipad[i] = block[i] ^ 0x36;
            opad[i] = block[i] ^ 0x5c;
        }
        let (mut inner, mut outer) = (Sha256::new(), Sha256::new());
        inner.update(&ipad);
        outer.update(&opad);
        wipe::bytes(&mut block);
        wipe::bytes(&mut ipad);
        wipe::bytes(&mut opad);
        Hmac { inner, outer }
    }

    fn mac(&self, parts: &[&[u8]]) -> [u8; 32] {
        let mut i = self.inner.clone();
        for p in parts {
            i.update(p);
        }
        let mut o = self.outer.clone();
        let mut inner_mac = i.finish();
        o.update(&inner_mac);
        wipe::bytes(&mut inner_mac);
        o.finish()
    }
}

pub fn hmac_sha256(key: &[u8], data: &[u8]) -> [u8; 32] {
    Hmac::new(key).mac(&[data])
}

pub fn pbkdf2_sha256(password: &[u8], salt: &[u8], iterations: u32, out: &mut [u8]) {
    let h = Hmac::new(password);
    for (index, chunk) in out.chunks_mut(32).enumerate() {
        let mut u = h.mac(&[salt, &(index as u32 + 1).to_be_bytes()]);
        let mut t = u;
        for _ in 1..iterations.max(1) {
            u = h.mac(&[&u]);
            for (a, b) in t.iter_mut().zip(u.iter()) {
                *a ^= b;
            }
        }
        chunk.copy_from_slice(&t[..chunk.len()]);
        wipe::bytes(&mut u);
        wipe::bytes(&mut t);
    }
}

pub(crate) fn same_bytes(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut diff = 0u8;
    for (&x, &y) in a.iter().zip(b.iter()) {
        diff |= std::hint::black_box(x ^ y);
    }
    std::hint::black_box(diff) == 0
}

fn to_hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

fn from_hex(s: &str) -> Option<Vec<u8>> {
    if !s.len().is_multiple_of(2) || !s.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    (0..s.len()).step_by(2).map(|i| u8::from_str_radix(&s[i..i + 2], 16).ok()).collect()
}


#[cfg(test)]
const ITERATIONS: u32 = 600_000; // (legacy PBKDF2-SHA256 count, kept for v1 compatibility tests)
pub const MIN_CHARS: usize = 8;
pub const MAX_CHARS: usize = 128;
const MAX_BYTES: usize = 2048;
pub const TIMEOUTS: [i64; 6] = [-1, 0, 60, 300, 1800, 3600];
const DEFAULT_TIMEOUT: i64 = 300;
const FREE_TRIES: u32 = 5;

fn delay(fails: u32) -> u64 {
    match fails {
        0..=4 => 0,
        5 => 30,
        6 => 60,
        7 => 120,
        8 => 300,
        9 => 900,
        _ => 3600,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // the hashes here are written by hand (no crate): checked against values from another implementation (Python's
    // hashlib and hmac), with lengths on both sides of the padding and block boundaries
    #[test]
    fn hashes_match_known_values() {
        for (data, want) in [
            (Vec::new(), "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"),
            (b"abc".to_vec(), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"),
            (vec![b'a'; 55], "9f4390f8d30c2dd92ec9f095b65e2b9ae9b0a925a5258e241c9f1e910f734318"),
            (vec![b'a'; 56], "b35439a4ac6f0948b6d6f9e3c6af0f5f590ce20f1bde7090ef7970686ec6738a"),
            (vec![b'a'; 64], "ffe054fe7ae0cb6dc65c3af9b61d5209f439851db43d0ba5997337df154668eb"),
            (vec![b'a'; 65], "635361c48bb9eab14198e76ea8ab7f1a41685d6ad62aa9146d301d4f17eb0ae0"),
            (vec![b'a'; 200], "c2a908d98f5df987ade41b5fce213067efbcc21ef2240212a41e54b5e7c28ae5"),
        ] {
            assert_eq!(to_hex(&sha256(&data)), want, "sha256 of {} bytes", data.len());
        }
        assert_eq!(to_hex(&hmac_sha256(b"key", b"The quick brown fox jumps over the lazy dog")), "f7bc83f430538424b13298e6aa6fb143ef4d59a14946175997479dbc2d1a3cd8");
        assert_eq!(to_hex(&hmac_sha256(&[b'k'; 100], b"message")), "1c28735416d320163f56f81bdbb83d651eed508d184e6b8b03662740a533293e");
        let mut out = [0u8; 32];
        pbkdf2_sha256(b"password", b"salt", 2, &mut out);
        assert_eq!(to_hex(&out), "ae4d0c95af6b46d32d0adff928f06dd02a303f8ef3c251dfd6e2d85a95474c43");
        let mut out = [0u8; 40];
        pbkdf2_sha256(b"passwordPASSWORDpassword", b"saltSALTsaltSALTsaltSALTsaltSALTsalt", 4096, &mut out);
        assert_eq!(to_hex(&out), "348c89dbcbd32b2f32d814b8116e84cf2b17347ebc1800181c4e2a1fb8dd53e1c635518c7dac47e9");
    }

    #[test]
    fn new_password_requires_eight_characters_and_accepts_eight() {
        let _guard = crate::vault::test_lock();
        let temp = crate::private_fs::TempDir::new().unwrap();
        let lock = Lock::new(temp.join("lock.json"), 1);

        assert_eq!(lock.set_password("1234567", None, 1), Err(LockError::Short));
        assert!(lock.set_password("12345678", None, 1).is_ok());
        lock.erase();

        let legacy_path = temp.join("legacy-lock.json");
        let salt = [7u8; 16];
        let mut hash = derive_v1("1234", &salt, ITERATIONS);
        let legacy = Stored {
            v: 1,
            salt: to_hex(&salt),
            iter: ITERATIONS,
            mem_kib: None,
            lanes: None,
            hash: to_hex(&hash),
            timeout: DEFAULT_TIMEOUT,
            fails: 0,
            until: 0,
        };
        wipe::bytes(&mut hash);
        crate::private_fs::atomic_write(&temp.join("settings.json"), b"private settings").unwrap();
        crate::private_fs::atomic_write(&legacy_path, &serde_json::to_vec(&legacy).unwrap()).unwrap();
        let old_lock = Lock::new(legacy_path, 2);
        assert_eq!(old_lock.unlock("1234", 2), Err(LockError::UpgradeRequired));
        assert!(old_lock.is_locked());
        assert!(old_lock.upgrade_password("1234", "a-new-long-password", 2).is_ok());
        assert!(!old_lock.is_locked());
        let saved = std::fs::read(temp.join("settings.json")).unwrap();
        assert!(crate::vault::is_encrypted(&saved));
        assert_eq!(crate::vault::read_bytes(&temp.join("settings.json")).unwrap(), b"private settings");
        assert_eq!(old_lock.upgrade_password("a-new-long-password", "another-new-password", 2), Err(LockError::NotLegacy));
        old_lock.lock_now();
        assert!(matches!(old_lock.unlock("1234", 3), Err(LockError::Wrong { .. })));
        assert!(old_lock.unlock("a-new-long-password", 4).is_ok());
        crate::vault::clear_key();
    }
}

#[derive(Clone, Serialize, Deserialize)]
struct Stored {
    v: u32,
    salt: String,
    iter: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    mem_kib: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    lanes: Option<u32>,
    hash: String,
    timeout: i64,
    fails: u32,
    until: u64,
}

impl Stored {
    fn valid(&self) -> bool {
        let base_ok = from_hex(&self.salt).is_some_and(|s| s.len() == 16)
            && from_hex(&self.hash).is_some_and(|h| h.len() == 32)
            && TIMEOUTS.contains(&self.timeout);
        if !base_ok {
            return false;
        }
        match self.v {
            1 => (1..=10_000_000).contains(&self.iter),
            2 => {
                let m = self.mem_kib.unwrap_or(0);
                let p = self.lanes.unwrap_or(0);
                (8_192..=131_072).contains(&m)
                    && (1..=16).contains(&self.iter)
                    && (1..=16).contains(&p)
                    && m >= 8 * p
            }
            _ => false,
        }
    }

    fn derive_hash(&self, pw: &str, salt: &[u8]) -> [u8; 32] {
        if self.v == 2 {
            derive_v2(
                pw,
                salt,
                self.mem_kib.unwrap_or(crate::crypto::ARGON2_M_KIB),
                self.iter,
                self.lanes.unwrap_or(crate::crypto::ARGON2_P_LANES),
            )
        } else {
            derive_v1(pw, salt, self.iter)
        }
    }

    fn derive_vault_key(&self, pw: &str, salt: &[u8]) -> crate::vault::VaultKey {
        if self.v == 2 {
            crate::vault::derive_key_argon2id(
                pw,
                salt,
                self.mem_kib.unwrap_or(crate::crypto::ARGON2_M_KIB),
                self.iter,
                self.lanes.unwrap_or(crate::crypto::ARGON2_P_LANES),
            )
        } else {
            crate::vault::derive_key(pw, salt, self.iter)
        }
    }
}

#[derive(Debug, PartialEq)]
pub enum LockError {
    Wrong { wait: u64, left: u32 },
    Wait(u64),
    Short,
    UpgradeRequired,
    NotLegacy,
    Long,
    NeedCurrent,
    NotEnabled,
    BadTimeout,
    Io(String),
}

fn fa(n: u64) -> String {
    n.to_string().chars().map(|c| char::from_u32('۰' as u32 + c as u32 - '0' as u32).unwrap_or(c)).collect()
}

fn waiting(secs: u64) -> String {
    if secs < 60 { format!("{} ثانیه", fa(secs.max(1))) } else { format!("{} دقیقه", fa(secs.div_ceil(60))) }
}

impl LockError {
    pub fn status(&self) -> u16 {
        match self {
            LockError::Wrong { .. } => 403,
            LockError::Wait(_) => 429,
            LockError::Io(_) => 500,
            _ => 400,
        }
    }

    pub fn wait(&self) -> u64 {
        match self {
            LockError::Wrong { wait, .. } => *wait,
            LockError::Wait(w) => *w,
            _ => 0,
        }
    }

    pub fn message(&self) -> String {
        match self {
            LockError::Wrong { wait, left } if *wait > 0 => format!("رمز درست نیست. چند بار اشتباه شد؛ {} صبر کنید.", waiting(*wait)),
            LockError::Wrong { left, .. } if *left > 0 && *left < FREE_TRIES => {
                format!("رمز درست نیست. {} بار دیگر می‌توانید امتحان کنید، بعد باید صبر کنید.", fa(*left as u64))
            }
            LockError::Wrong { .. } => "رمز درست نیست.".to_string(),
            LockError::Wait(w) => format!("چند بار رمز اشتباه وارد شد؛ {} صبر کنید.", waiting(*w)),
            LockError::Short => format!("رمز باید دست‌کم {} نویسه باشد.", fa(MIN_CHARS as u64)),
            LockError::UpgradeRequired => "برای امنیت بیشتر، رمز کوتاه قبلی را به رمزی با دست‌کم ۸ نویسه تغییر دهید.".to_string(),
            LockError::NotLegacy => "رمز فعلی به به‌روزرسانی اجباری نیاز ندارد.".to_string(),
            LockError::Long => format!("رمز بیشتر از {} نویسه نمی‌تواند باشد.", fa(MAX_CHARS as u64)),
            LockError::NeedCurrent => "رمز فعلی را وارد کنید.".to_string(),
            LockError::NotEnabled => "قفل روشن نیست.".to_string(),
            LockError::BadTimeout => "این زمان درست نیست.".to_string(),
            LockError::Io(_) => "قفل ذخیره نشد.".to_string(),
        }
    }
}

#[derive(Debug, PartialEq)]
pub struct Status {
    pub enabled: bool,
    pub locked: bool,
    pub wait: u64,
    pub timeout: i64,
}

struct State {
    rec: Option<Stored>,
    corrupt: bool,
    locked: bool,
    last: u64,
}

pub struct Lock {
    path: PathBuf,
    st: Mutex<State>,
    gate: Mutex<()>,
}

pub fn now() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

pub fn normalize(pw: &str) -> String {
    let mut decomposed = crate::pyre::nfkc(pw);
    let out: String = decomposed
        .chars()
        .map(|c| match c {
            '۰'..='۹' => char::from_u32('0' as u32 + c as u32 - '۰' as u32).unwrap_or(c),
            '٠'..='٩' => char::from_u32('0' as u32 + c as u32 - '٠' as u32).unwrap_or(c),
            _ => c,
        })
        .collect();
    wipe::string(&mut decomposed);
    out
}

fn derive_v1(pw: &str, salt: &[u8], iter: u32) -> [u8; 32] {
    let mut n = normalize(pw);
    let mut out = [0u8; 32];
    pbkdf2_sha256(n.as_bytes(), salt, iter, &mut out);
    wipe::string(&mut n);
    out
}

fn derive_v2(pw: &str, salt: &[u8], mem_kib: u32, t_cost: u32, lanes: u32) -> [u8; 32] {
    let mut n = normalize(pw);
    let mut out = [0u8; 32];
    crate::crypto::argon2id(n.as_bytes(), salt, mem_kib, t_cost, lanes, &mut out);
    wipe::string(&mut n);
    out
}

impl Lock {
    pub fn new(path: PathBuf, now: u64) -> Lock {
        let (rec, corrupt) = match std::fs::read(&path) {
            Ok(b) => match serde_json::from_slice::<Stored>(&b) {
                Ok(s) if s.valid() => (Some(s), false),
                _ => (None, true),
            },
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => (None, false),
            Err(_) => (None, true),
        };
        let locked = rec.is_some() || corrupt;
        if locked {
            crate::vault::shut();
        } else if let Some(dir) = path.parent() {
            crate::vault::lay_aside_keyless(dir);
        }
        Lock { path, st: Mutex::new(State { rec, corrupt, locked, last: now }), gate: Mutex::new(()) }
    }

    fn st(&self) -> MutexGuard<'_, State> {
        self.st.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn save(&self, rec: &Stored) -> Result<(), LockError> {
        let json = serde_json::to_vec(rec).map_err(|e| LockError::Io(e.to_string()))?;
        crate::private_fs::atomic_write(&self.path, &json).map_err(|e| LockError::Io(e.to_string()))
    }

    pub fn enabled(&self) -> bool {
        let s = self.st();
        s.rec.is_some() || s.corrupt
    }

    pub fn is_locked(&self) -> bool {
        self.st().locked
    }

    /// Checks idle timeout; returns `true` when this call transitioned the app into the locked state.
    pub fn tick(&self, now: u64) -> bool {
        let mut s = self.st();
        if s.locked {
            return false;
        }
        let last = s.last;
        if let Some(r) = &s.rec
            && r.timeout > 0 && (now < last || now - last >= r.timeout as u64) {
            s.locked = true;
            crate::vault::shut();
            return true;
        }
        false
    }

    pub fn touch(&self, now: u64) {
        let mut s = self.st();
        if !s.locked {
            s.last = now;
        }
    }

    pub fn status(&self, now: u64) -> Status {
        let s = self.st();
        Status {
            enabled: s.rec.is_some() || s.corrupt,
            locked: s.locked,
            wait: s.rec.as_ref().map_or(0, |r| r.until.saturating_sub(now).min(3600)),
            timeout: s.rec.as_ref().map_or(-1, |r| r.timeout),
        }
    }

    pub fn lock_now(&self) {
        let mut s = self.st();
        if s.rec.is_some() || s.corrupt {
            s.locked = true;
            crate::vault::shut();
        }
    }

    /// True when App Lock is enabled, currently unlocked, and configured for immediate lock (`timeout == 0`).
    pub fn is_immediate_lock(&self) -> bool {
        let s = self.st();
        !s.locked && s.rec.as_ref().is_some_and(|r| r.timeout == 0)
    }

    fn attempt_locked(&self, pw: &str, now: u64) -> Result<(), LockError> {
        let rec = {
            let s = self.st();
            match &s.rec {
                Some(r) => {
                    let wait = r.until.saturating_sub(now).min(3600);
                    if wait > 0 {
                        return Err(LockError::Wait(wait));
                    }
                    r.clone()
                }
                None => return Err(LockError::Wrong { wait: 0, left: 0 }),
            }
        };
        let salt = from_hex(&rec.salt).unwrap_or_default();
        let want = from_hex(&rec.hash).unwrap_or_default();
        let mut got = if pw.len() <= MAX_BYTES { rec.derive_hash(pw, &salt) } else { [0u8; 32] };
        let ok = same_bytes(&got, &want);
        wipe::bytes(&mut got);
        let ok = ok && pw.len() <= MAX_BYTES;
        let mut s = self.st();
        let Some(cur) = s.rec.as_mut() else { return Err(LockError::NotEnabled) };
        if ok {
            if cur.fails != 0 || cur.until != 0 {
                cur.fails = 0;
                cur.until = 0;
                let snapshot = cur.clone();
                let _ = self.save(&snapshot);
            }
            Ok(())
        } else {
            cur.fails = cur.fails.saturating_add(1);
            let wait = delay(cur.fails);
            cur.until = now + wait;
            let (fails, snapshot) = (cur.fails, cur.clone());
            let _ = self.save(&snapshot);
            Err(LockError::Wrong { wait, left: FREE_TRIES.saturating_sub(fails) })
        }
    }

    pub fn unlock(&self, pw: &str, now: u64) -> Result<(), LockError> {
        let _gate = self.gate.lock().unwrap_or_else(|e| e.into_inner());
        self.attempt_locked(pw, now)?;
        let mut normalized = normalize(pw);
        let legacy_short = normalized.chars().count() < MIN_CHARS;
        wipe::string(&mut normalized);
        if legacy_short {
            return Err(LockError::UpgradeRequired);
        }
        let rec = {
            let s = self.st();
            s.rec.clone().ok_or(LockError::NotEnabled)?
        };
        let salt = from_hex(&rec.salt).unwrap_or_default();
        let key = rec.derive_vault_key(pw, &salt);
        let mut s = self.st();
        if !s.rec.as_ref().is_some_and(|r| r.salt == rec.salt && r.hash == rec.hash) {
            return Err(LockError::NotEnabled);
        }
        crate::vault::install_key(key);
        s.locked = false;
        s.last = now;
        Ok(())
    }

    pub fn set_password(&self, pw: &str, current: Option<&str>, now: u64) -> Result<(), LockError> {
        self.change_password(pw, current, now, false)
    }

    pub fn upgrade_password(&self, current: &str, pw: &str, now: u64) -> Result<(), LockError> {
        self.change_password(pw, Some(current), now, true)
    }

    fn change_password(&self, pw: &str, current: Option<&str>, now: u64, legacy_only: bool) -> Result<(), LockError> {
        let _gate = self.gate.lock().unwrap_or_else(|e| e.into_inner());
        if pw.len() > MAX_BYTES {
            return Err(LockError::Long);
        }
        let mut n = normalize(pw);
        let chars = n.chars().count();
        wipe::string(&mut n);
        if chars < MIN_CHARS {
            return Err(LockError::Short);
        }
        if chars > MAX_CHARS {
            return Err(LockError::Long);
        }
        let had = self.enabled();
        let old_key = if had {
            let cur_pw = current.ok_or(LockError::NeedCurrent)?;
            self.attempt_locked(cur_pw, now)?;
            if legacy_only {
                let mut normalized = normalize(cur_pw);
                let legacy_short = normalized.chars().count() < MIN_CHARS;
                wipe::string(&mut normalized);
                if !legacy_short {
                    return Err(LockError::NotLegacy);
                }
            }
            let s = self.st().rec.clone();
            s.map(|r| r.derive_vault_key(cur_pw, &from_hex(&r.salt).unwrap_or_default()))
        } else {
            None
        };
        let salt = crate::app::random_bytes::<16>();
        let (m, t, p) = (crate::crypto::ARGON2_M_KIB, crate::crypto::ARGON2_T_COST, crate::crypto::ARGON2_P_LANES);
        let mut hash = derive_v2(pw, &salt, m, t, p);
        let new_key = crate::vault::derive_key_argon2id(pw, &salt, m, t, p);
        let timeout = self.st().rec.as_ref().map_or(DEFAULT_TIMEOUT, |r| r.timeout);
        let rec = Stored {
            v: 2,
            salt: to_hex(&salt),
            iter: t,
            mem_kib: Some(m),
            lanes: Some(p),
            hash: to_hex(&hash),
            timeout,
            fails: 0,
            until: 0,
        };
        wipe::bytes(&mut hash);
        let switching = crate::vault::switching();
        let save_record = || self.save(&rec).map_err(|e| std::io::Error::other(e.message()));
        let migration = if let Some(dir) = self.path.parent() {
            crate::vault::migrate_to_key(dir, old_key.as_ref(), &new_key, save_record)
        } else {
            save_record()
        };
        if let Err(error) = migration {
            return Err(LockError::Io(error.to_string()));
        }
        drop(old_key);
        crate::vault::install_key(new_key);
        drop(switching);
        // (the copies of recent books and of the listening list were written with the old key, or none: they are not carried over)
        crate::app::wipe_book_copies();
        crate::app::wipe_transient_exports();
        let mut s = self.st();
        s.rec = Some(rec);
        s.corrupt = false;
        s.locked = false;
        s.last = now;
        Ok(())
    }

    pub fn disable(&self, pw: &str, now: u64) -> Result<(), LockError> {
        let _gate = self.gate.lock().unwrap_or_else(|e| e.into_inner());
        if !self.enabled() {
            return Err(LockError::NotEnabled);
        }
        self.attempt_locked(pw, now)?;
        let switching = crate::vault::switching();
        let old_key = crate::vault::take_key().or_else(|| {
            let s = self.st();
            s.rec.as_ref().map(|r| r.derive_vault_key(pw, &from_hex(&r.salt).unwrap_or_default()))
        });
        let remove_record = || match std::fs::remove_file(&self.path) {
            Ok(()) => Ok(()),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(e) => Err(e),
        };
        let migration = if let (Some(dir), Some(key)) = (self.path.parent(), old_key.as_ref()) {
            crate::vault::migrate_to_plain(dir, key, remove_record)
        } else if self.path.parent().is_some() {
            Err(std::io::Error::new(std::io::ErrorKind::InvalidData, "missing vault key"))
        } else {
            remove_record()
        };
        if let Err(error) = migration {
            if let Some(key) = old_key.as_ref() { crate::vault::install_key(key.clone()); }
            return Err(LockError::Io(error.to_string()));
        }
        drop(old_key);
        crate::vault::clear_key();
        drop(switching);
        crate::app::wipe_book_copies();
        crate::app::wipe_transient_exports();
        let mut s = self.st();
        s.rec = None;
        s.corrupt = false;
        s.locked = false;
        Ok(())
    }

    pub fn set_timeout(&self, secs: i64, now: u64) -> Result<(), LockError> {
        if !TIMEOUTS.contains(&secs) {
            return Err(LockError::BadTimeout);
        }
        let mut s = self.st();
        let Some(r) = s.rec.as_mut() else { return Err(LockError::NotEnabled) };
        r.timeout = secs;
        let snapshot = r.clone();
        self.save(&snapshot)?;
        s.last = now;
        Ok(())
    }

    pub fn erase(&self) {
        let _gate = self.gate.lock().unwrap_or_else(|e| e.into_inner());
        crate::vault::clear_key();
        crate::private_fs::wipe_and_remove(&self.path);
        crate::private_fs::wipe_and_remove(&self.path.with_extension("tmp"));
        let mut s = self.st();
        s.rec = None;
        s.corrupt = false;
        s.locked = false;
    }
}

