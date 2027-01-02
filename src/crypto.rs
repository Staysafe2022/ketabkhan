//! Zero-dependency, `#![deny(unsafe_code)]` modern cryptography primitives for Ketab Khan:
//! - BLAKE2b (RFC 7693)
//! - Argon2id v1.3 (RFC 9106) — memory-hard password KDF resistant to GPU/ASIC offline cracking
//! - ChaCha20, Poly1305, HChaCha20, and XChaCha20-Poly1305 AEAD (RFC 8439 + draft-irtf-cfrg-xchacha)
//!
//! Every intermediate state and key buffer is zeroized via `crate::ffi::wipe` before release.

use crate::ffi::wipe;

// ============================================================================
// BLAKE2b (RFC 7693)
// ============================================================================

const BLAKE2B_IV: [u64; 8] = [
    0x6a09e667f3bcc908, 0xbb67ae8584caa73b, 0x3c6ef372fe94f82b, 0xa54ff53a5f1d36f1,
    0x510e527fade682d1, 0x9b05688c2b3e6c1f, 0x1f83d9abfb41bd6b, 0x5be0cd19137e2179,
];

const BLAKE2B_SIGMA: [[usize; 16]; 10] = [
    [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15],
    [14, 10, 4, 8, 9, 15, 13, 6, 1, 12, 0, 2, 11, 7, 5, 3],
    [11, 8, 12, 0, 5, 2, 15, 13, 10, 14, 3, 6, 7, 1, 9, 4],
    [7, 9, 3, 1, 13, 12, 11, 14, 2, 6, 5, 10, 4, 0, 15, 8],
    [9, 0, 5, 7, 2, 4, 10, 15, 14, 1, 11, 12, 6, 8, 3, 13],
    [2, 12, 6, 10, 0, 11, 8, 3, 4, 13, 7, 5, 15, 14, 1, 9],
    [12, 5, 1, 15, 14, 13, 4, 10, 0, 7, 6, 3, 9, 2, 8, 11],
    [13, 11, 7, 14, 12, 1, 3, 9, 5, 0, 15, 4, 8, 6, 2, 10],
    [6, 15, 14, 9, 11, 3, 0, 8, 12, 2, 13, 7, 1, 4, 10, 5],
    [10, 2, 8, 4, 7, 6, 1, 5, 15, 11, 9, 14, 3, 12, 13, 0],
];

struct Blake2b {
    h: [u64; 8],
    t: u128,
    buf: [u8; 128],
    buflen: usize,
    outlen: usize,
}

impl Drop for Blake2b {
    fn drop(&mut self) {
        wipe::u64s(&mut self.h);
        wipe::bytes(&mut self.buf);
        self.t = 0;
        self.buflen = 0;
    }
}

#[inline(always)]
fn b2g(v: &mut [u64; 16], a: usize, b: usize, c: usize, d: usize, x: u64, y: u64) {
    v[a] = v[a].wrapping_add(v[b]).wrapping_add(x);
    v[d] = (v[d] ^ v[a]).rotate_right(32);
    v[c] = v[c].wrapping_add(v[d]);
    v[b] = (v[b] ^ v[c]).rotate_right(24);
    v[a] = v[a].wrapping_add(v[b]).wrapping_add(y);
    v[d] = (v[d] ^ v[a]).rotate_right(16);
    v[c] = v[c].wrapping_add(v[d]);
    v[b] = (v[b] ^ v[c]).rotate_right(63);
}

impl Blake2b {
    fn new(outlen: usize) -> Self {
        assert!((1..=64).contains(&outlen), "blake2b outlen must be 1..=64");
        let mut h = BLAKE2B_IV;
        h[0] ^= 0x0101_0000 ^ (outlen as u64);
        Self { h, t: 0, buf: [0u8; 128], buflen: 0, outlen }
    }

    fn compress(&mut self, block: &[u8; 128], last: bool) {
        let mut m = [0u64; 16];
        for (i, chunk) in block.as_chunks::<8>().0.iter().enumerate() {
            m[i] = u64::from_le_bytes(*chunk);
        }
        let mut v = [0u64; 16];
        v[..8].copy_from_slice(&self.h);
        v[8..].copy_from_slice(&BLAKE2B_IV);
        v[12] ^= self.t as u64;
        v[13] ^= (self.t >> 64) as u64;
        if last {
            v[14] = !v[14];
        }
        for r in 0..12 {
            let s = &BLAKE2B_SIGMA[r % 10];
            b2g(&mut v, 0, 4, 8, 12, m[s[0]], m[s[1]]);
            b2g(&mut v, 1, 5, 9, 13, m[s[2]], m[s[3]]);
            b2g(&mut v, 2, 6, 10, 14, m[s[4]], m[s[5]]);
            b2g(&mut v, 3, 7, 11, 15, m[s[6]], m[s[7]]);
            b2g(&mut v, 0, 5, 10, 15, m[s[8]], m[s[9]]);
            b2g(&mut v, 1, 6, 11, 12, m[s[10]], m[s[11]]);
            b2g(&mut v, 2, 7, 8, 13, m[s[12]], m[s[13]]);
            b2g(&mut v, 3, 4, 9, 14, m[s[14]], m[s[15]]);
        }
        for i in 0..8 {
            self.h[i] ^= v[i] ^ v[i + 8];
        }
        wipe::u64s(&mut m);
        wipe::u64s(&mut v);
    }

    fn update(&mut self, mut data: &[u8]) {
        while !data.is_empty() {
            if self.buflen == 128 {
                self.t += 128;
                let block = self.buf;
                self.compress(&block, false);
                self.buflen = 0;
            }
            let take = (128 - self.buflen).min(data.len());
            self.buf[self.buflen..self.buflen + take].copy_from_slice(&data[..take]);
            self.buflen += take;
            data = &data[take..];
        }
    }

    fn finish(mut self, out: &mut [u8]) {
        assert_eq!(out.len(), self.outlen);
        self.t += self.buflen as u128;
        self.buf[self.buflen..].fill(0);
        let block = self.buf;
        self.compress(&block, true);
        let mut raw = [0u8; 64];
        for (i, w) in self.h.iter().enumerate() {
            raw[i * 8..i * 8 + 8].copy_from_slice(&w.to_le_bytes());
        }
        out.copy_from_slice(&raw[..self.outlen]);
        wipe::bytes(&mut raw);
    }
}

pub fn blake2b(data: &[u8], out: &mut [u8]) {
    let mut h = Blake2b::new(out.len());
    h.update(data);
    h.finish(out);
}

// ============================================================================
// Argon2id v1.3 (RFC 9106)
// ============================================================================

/// Default Argon2id parameters for new locks and backups (OWASP recommended: 64 MiB, 3 passes, 1 lane).
pub const ARGON2_M_KIB: u32 = 65_536;
pub const ARGON2_T_COST: u32 = 3;
pub const ARGON2_P_LANES: u32 = 1;

const ARGON2_VERSION: u32 = 0x13;
const ARGON2_TYPE_ID: u32 = 2;
const SYNC_POINTS: usize = 4;

#[derive(Clone)]
struct Block([u64; 128]);

impl Block {
    fn zero() -> Self {
        Self([0u64; 128])
    }

    fn from_bytes(b: &[u8; 1024]) -> Self {
        let mut out = [0u64; 128];
        for (i, chunk) in b.as_chunks::<8>().0.iter().enumerate() {
            out[i] = u64::from_le_bytes(*chunk);
        }
        Self(out)
    }

    fn to_bytes(&self) -> [u8; 1024] {
        let mut out = [0u8; 1024];
        for (i, w) in self.0.iter().enumerate() {
            out[i * 8..i * 8 + 8].copy_from_slice(&w.to_le_bytes());
        }
        out
    }

    fn xor_assign(&mut self, other: &Block) {
        for (a, b) in self.0.iter_mut().zip(other.0.iter()) {
            *a ^= *b;
        }
    }
}

impl Drop for Block {
    fn drop(&mut self) {
        wipe::u64s(&mut self.0);
    }
}

#[inline(always)]
fn fblamka(x: u64, y: u64) -> u64 {
    let xl = x & 0xffff_ffff;
    let yl = y & 0xffff_ffff;
    x.wrapping_add(y).wrapping_add(2u64.wrapping_mul(xl.wrapping_mul(yl)))
}

#[inline(always)]
fn gb(a: &mut u64, b: &mut u64, c: &mut u64, d: &mut u64) {
    *a = fblamka(*a, *b);
    *d = (*d ^ *a).rotate_right(32);
    *c = fblamka(*c, *d);
    *b = (*b ^ *c).rotate_right(24);
    *a = fblamka(*a, *b);
    *d = (*d ^ *a).rotate_right(16);
    *c = fblamka(*c, *d);
    *b = (*b ^ *c).rotate_right(63);
}

#[inline(always)]
fn permute16(v: &mut [u64; 16]) {
    macro_rules! round {
        ($a:expr, $b:expr, $c:expr, $d:expr) => {{
            let (mut a, mut b, mut c, mut d) = (v[$a], v[$b], v[$c], v[$d]);
            gb(&mut a, &mut b, &mut c, &mut d);
            v[$a] = a;
            v[$b] = b;
            v[$c] = c;
            v[$d] = d;
        }};
    }
    round!(0, 4, 8, 12);
    round!(1, 5, 9, 13);
    round!(2, 6, 10, 14);
    round!(3, 7, 11, 15);
    round!(0, 5, 10, 15);
    round!(1, 6, 11, 12);
    round!(2, 7, 8, 13);
    round!(3, 4, 9, 14);
}

fn compress_block(x: &Block, y: &Block) -> Block {
    let mut r = Block::zero();
    for i in 0..128 {
        r.0[i] = x.0[i] ^ y.0[i];
    }
    let mut z = r.clone();
    // Apply P row-wise (8 rows of 16 u64s)
    for row in 0..8 {
        let base = row * 16;
        let mut tmp = [0u64; 16];
        tmp.copy_from_slice(&z.0[base..base + 16]);
        permute16(&mut tmp);
        z.0[base..base + 16].copy_from_slice(&tmp);
    }
    // Apply P column-wise (8 columns of 8 pairs of u64s)
    for col in 0..8 {
        let mut tmp = [0u64; 16];
        for row in 0..8 {
            tmp[row * 2] = z.0[row * 16 + col * 2];
            tmp[row * 2 + 1] = z.0[row * 16 + col * 2 + 1];
        }
        permute16(&mut tmp);
        for row in 0..8 {
            z.0[row * 16 + col * 2] = tmp[row * 2];
            z.0[row * 16 + col * 2 + 1] = tmp[row * 2 + 1];
        }
    }
    z.xor_assign(&r);
    z
}

/// Variable-length hash H' (RFC 9106 Section 3.3).
fn h_prime(parts: &[&[u8]], out: &mut [u8]) {
    let tau = out.len() as u32;
    if out.len() <= 64 {
        let mut h = Blake2b::new(out.len());
        h.update(&tau.to_le_bytes());
        for p in parts {
            h.update(p);
        }
        h.finish(out);
        return;
    }
    let mut v = [0u8; 64];
    {
        let mut h = Blake2b::new(64);
        h.update(&tau.to_le_bytes());
        for p in parts {
            h.update(p);
        }
        h.finish(&mut v);
    }
    out[..32].copy_from_slice(&v[..32]);
    let mut pos = 32;
    while out.len() - pos > 64 {
        let prev = v;
        blake2b(&prev, &mut v);
        out[pos..pos + 32].copy_from_slice(&v[..32]);
        pos += 32;
    }
    let rem = out.len() - pos;
    blake2b(&v, &mut out[pos..pos + rem]);
    wipe::bytes(&mut v);
}

fn index_alpha(
    pass: usize,
    slice: usize,
    index: usize,
    lane_len: usize,
    seg_len: usize,
    same_lane: bool,
    j1: u32,
) -> usize {
    let ref_area_size = if pass == 0 {
        if slice == 0 {
            index - 1
        } else if same_lane {
            slice * seg_len + index - 1
        } else {
            slice * seg_len - usize::from(index == 0)
        }
    } else if same_lane {
        lane_len - seg_len + index - 1
    } else {
        lane_len - seg_len - usize::from(index == 0)
    };
    let mut rel = j1 as u64;
    rel = (rel * rel) >> 32;
    rel = ref_area_size as u64 - 1 - ((ref_area_size as u64 * rel) >> 32);
    let start_pos = if pass != 0 && slice != SYNC_POINTS - 1 {
        (slice + 1) * seg_len
    } else {
        0
    };
    (start_pos + rel as usize) % lane_len
}

/// Full RFC 9106 Argon2id v1.3 derivation (supports optional secret key `key` and associated data `ad`).
#[allow(clippy::too_many_arguments)]
pub fn argon2id_full(
    password: &[u8],
    salt: &[u8],
    key: &[u8],
    ad: &[u8],
    m_kib: u32,
    t_cost: u32,
    p_lanes: u32,
    out: &mut [u8],
) {
    assert!(p_lanes >= 1 && t_cost >= 1 && m_kib >= 8 * p_lanes && out.len() >= 4);
    let p = p_lanes as usize;
    let t = t_cost as usize;
    let m_prime = ((m_kib as usize) / (4 * p)) * (4 * p);
    let lane_len = m_prime / p;
    let seg_len = lane_len / SYNC_POINTS;

    // H_0 = BLAKE2b-512(p || T || m || t || v || y || |P| || P || |S| || S || |K| || K || |X| || X)
    let mut h0 = [0u8; 64];
    {
        let mut h = Blake2b::new(64);
        h.update(&p_lanes.to_le_bytes());
        h.update(&(out.len() as u32).to_le_bytes());
        h.update(&m_kib.to_le_bytes());
        h.update(&t_cost.to_le_bytes());
        h.update(&ARGON2_VERSION.to_le_bytes());
        h.update(&ARGON2_TYPE_ID.to_le_bytes());
        h.update(&(password.len() as u32).to_le_bytes());
        h.update(password);
        h.update(&(salt.len() as u32).to_le_bytes());
        h.update(salt);
        h.update(&(key.len() as u32).to_le_bytes());
        h.update(key);
        h.update(&(ad.len() as u32).to_le_bytes());
        h.update(ad);
        h.finish(&mut h0);
    }

    let mut mem: Vec<Block> = (0..m_prime).map(|_| Block::zero()).collect();
    let mut init_buf = [0u8; 1024];
    for lane in 0..p {
        for idx in 0..2u32 {
            h_prime(&[&h0, &idx.to_le_bytes(), &(lane as u32).to_le_bytes()], &mut init_buf);
            mem[lane * lane_len + idx as usize] = Block::from_bytes(&init_buf);
        }
    }
    wipe::bytes(&mut init_buf);
    wipe::bytes(&mut h0);

    let zero_block = Block::zero();
    for pass in 0..t {
        for slice in 0..SYNC_POINTS {
            let data_independent = pass == 0 && slice < 2;
            for lane in 0..p {
                let mut addr_block = Block::zero();
                let mut input_block = Block::zero();
                if data_independent {
                    input_block.0[0] = pass as u64;
                    input_block.0[1] = lane as u64;
                    input_block.0[2] = slice as u64;
                    input_block.0[3] = m_prime as u64;
                    input_block.0[4] = t as u64;
                    input_block.0[5] = ARGON2_TYPE_ID as u64;
                }
                let start_idx = if pass == 0 && slice == 0 { 2 } else { 0 };
                for idx in start_idx..seg_len {
                    let (j1, j2) = if data_independent {
                        let slot = idx % 128;
                        if slot == 0 || (pass == 0 && slice == 0 && idx == 2) {
                            input_block.0[6] += 1;
                            let tmp = compress_block(&zero_block, &input_block);
                            addr_block = compress_block(&zero_block, &tmp);
                        }
                        let w = addr_block.0[slot];
                        (w as u32, (w >> 32) as u32)
                    } else {
                        let cur_off = slice * seg_len + idx;
                        let prev_off = if cur_off == 0 { lane_len - 1 } else { cur_off - 1 };
                        let w = mem[lane * lane_len + prev_off].0[0];
                        (w as u32, (w >> 32) as u32)
                    };
                    let ref_lane = if pass == 0 && slice == 0 { lane } else { (j2 as usize) % p };
                    let ref_idx = index_alpha(pass, slice, idx, lane_len, seg_len, ref_lane == lane, j1);
                    let cur_off = slice * seg_len + idx;
                    let prev_off = if cur_off == 0 { lane_len - 1 } else { cur_off - 1 };
                    let next = compress_block(&mem[lane * lane_len + prev_off], &mem[ref_lane * lane_len + ref_idx]);
                    if pass == 0 {
                        mem[lane * lane_len + cur_off] = next;
                    } else {
                        mem[lane * lane_len + cur_off].xor_assign(&next);
                    }
                }
            }
        }
    }

    let mut final_block = mem[lane_len - 1].clone();
    for lane in 1..p {
        final_block.xor_assign(&mem[lane * lane_len + lane_len - 1]);
    }
    let mut final_bytes = final_block.to_bytes();
    h_prime(&[&final_bytes], out);
    wipe::bytes(&mut final_bytes);
    // Drop of `mem` and `final_block` wipes every block automatically.
}

/// Standard Argon2id derivation without secret key or associated data.
pub fn argon2id(password: &[u8], salt: &[u8], m_kib: u32, t_cost: u32, p_lanes: u32, out: &mut [u8]) {
    argon2id_full(password, salt, &[], &[], m_kib, t_cost, p_lanes, out);
}

// ============================================================================
// ChaCha20, HChaCha20, Poly1305 & XChaCha20-Poly1305 (RFC 8439 + draft-xchacha)
// ============================================================================

const CHACHA_CONST: [u32; 4] = [0x6170_7865, 0x3320_646e, 0x7962_2d32, 0x6b20_6574];

#[inline(always)]
fn qr(s: &mut [u32; 16], a: usize, b: usize, c: usize, d: usize) {
    s[a] = s[a].wrapping_add(s[b]);
    s[d] = (s[d] ^ s[a]).rotate_left(16);
    s[c] = s[c].wrapping_add(s[d]);
    s[b] = (s[b] ^ s[c]).rotate_left(12);
    s[a] = s[a].wrapping_add(s[b]);
    s[d] = (s[d] ^ s[a]).rotate_left(8);
    s[c] = s[c].wrapping_add(s[d]);
    s[b] = (s[b] ^ s[c]).rotate_left(7);
}

fn chacha20_rounds(state: &mut [u32; 16]) {
    for _ in 0..10 {
        qr(state, 0, 4, 8, 12);
        qr(state, 1, 5, 9, 13);
        qr(state, 2, 6, 10, 14);
        qr(state, 3, 7, 11, 15);
        qr(state, 0, 5, 10, 15);
        qr(state, 1, 6, 11, 12);
        qr(state, 2, 7, 8, 13);
        qr(state, 3, 4, 9, 14);
    }
}

fn chacha20_block(key: &[u8; 32], counter: u32, nonce: &[u8; 12]) -> [u8; 64] {
    let mut init = [0u32; 16];
    init[..4].copy_from_slice(&CHACHA_CONST);
    for i in 0..8 {
        init[4 + i] = u32::from_le_bytes(key[i * 4..i * 4 + 4].try_into().unwrap());
    }
    init[12] = counter;
    for i in 0..3 {
        init[13 + i] = u32::from_le_bytes(nonce[i * 4..i * 4 + 4].try_into().unwrap());
    }
    let mut work = init;
    chacha20_rounds(&mut work);
    let mut out = [0u8; 64];
    for i in 0..16 {
        let w = work[i].wrapping_add(init[i]);
        out[i * 4..i * 4 + 4].copy_from_slice(&w.to_le_bytes());
    }
    wipe::u32s(&mut init);
    wipe::u32s(&mut work);
    out
}

fn chacha20_xor(key: &[u8; 32], counter: u32, nonce: &[u8; 12], data: &mut [u8]) {
    let mut ctr = counter;
    for chunk in data.chunks_mut(64) {
        let mut ks = chacha20_block(key, ctr, nonce);
        for (d, k) in chunk.iter_mut().zip(ks.iter()) {
            *d ^= *k;
        }
        wipe::bytes(&mut ks);
        ctr = ctr.wrapping_add(1);
    }
}

pub fn hchacha20(key: &[u8; 32], nonce16: &[u8; 16]) -> [u8; 32] {
    let mut state = [0u32; 16];
    state[..4].copy_from_slice(&CHACHA_CONST);
    for i in 0..8 {
        state[4 + i] = u32::from_le_bytes(key[i * 4..i * 4 + 4].try_into().unwrap());
    }
    for i in 0..4 {
        state[12 + i] = u32::from_le_bytes(nonce16[i * 4..i * 4 + 4].try_into().unwrap());
    }
    chacha20_rounds(&mut state);
    let mut out = [0u8; 32];
    for i in 0..4 {
        out[i * 4..i * 4 + 4].copy_from_slice(&state[i].to_le_bytes());
        out[16 + i * 4..16 + i * 4 + 4].copy_from_slice(&state[12 + i].to_le_bytes());
    }
    wipe::u32s(&mut state);
    out
}

/// Constant-time Poly1305 (RFC 8439 Section 2.5) using 5x26-bit limbs (Donna-style).
struct Poly1305 {
    r: [u32; 5],
    h: [u32; 5],
    pad: [u32; 4],
    buf: [u8; 16],
    leftover: usize,
}

impl Drop for Poly1305 {
    fn drop(&mut self) {
        wipe::u32s(&mut self.r);
        wipe::u32s(&mut self.h);
        wipe::u32s(&mut self.pad);
        wipe::bytes(&mut self.buf);
        self.leftover = 0;
    }
}

impl Poly1305 {
    fn new(key: &[u8; 32]) -> Self {
        let t0 = u32::from_le_bytes(key[0..4].try_into().unwrap());
        let t1 = u32::from_le_bytes(key[4..8].try_into().unwrap());
        let t2 = u32::from_le_bytes(key[8..12].try_into().unwrap());
        let t3 = u32::from_le_bytes(key[12..16].try_into().unwrap());
        let r = [
            t0 & 0x03ff_ffff,
            ((t0 >> 26) | (t1 << 6)) & 0x03ff_ff03,
            ((t1 >> 20) | (t2 << 12)) & 0x03ff_c0ff,
            ((t2 >> 14) | (t3 << 18)) & 0x03f0_3fff,
            (t3 >> 8) & 0x000f_ffff,
        ];
        let pad = [
            u32::from_le_bytes(key[16..20].try_into().unwrap()),
            u32::from_le_bytes(key[20..24].try_into().unwrap()),
            u32::from_le_bytes(key[24..28].try_into().unwrap()),
            u32::from_le_bytes(key[28..32].try_into().unwrap()),
        ];
        Self { r, h: [0; 5], pad, buf: [0; 16], leftover: 0 }
    }

    fn block(&mut self, msg: &[u8; 16], hibit: u32) {
        let (r0, r1, r2, r3, r4) = (self.r[0] as u64, self.r[1] as u64, self.r[2] as u64, self.r[3] as u64, self.r[4] as u64);
        let (s1, s2, s3, s4) = (r1 * 5, r2 * 5, r3 * 5, r4 * 5);

        let t0 = u32::from_le_bytes(msg[0..4].try_into().unwrap());
        let t1 = u32::from_le_bytes(msg[4..8].try_into().unwrap());
        let t2 = u32::from_le_bytes(msg[8..12].try_into().unwrap());
        let t3 = u32::from_le_bytes(msg[12..16].try_into().unwrap());

        let mut h0 = self.h[0] as u64 + (t0 & 0x03ff_ffff) as u64;
        let mut h1 = self.h[1] as u64 + (((t0 >> 26) | (t1 << 6)) & 0x03ff_ffff) as u64;
        let mut h2 = self.h[2] as u64 + (((t1 >> 20) | (t2 << 12)) & 0x03ff_ffff) as u64;
        let mut h3 = self.h[3] as u64 + (((t2 >> 14) | (t3 << 18)) & 0x03ff_ffff) as u64;
        let mut h4 = self.h[4] as u64 + ((t3 >> 8) | hibit) as u64;

        let d0 = h0 * r0 + h1 * s4 + h2 * s3 + h3 * s2 + h4 * s1;
        let mut d1 = h0 * r1 + h1 * r0 + h2 * s4 + h3 * s3 + h4 * s2;
        let mut d2 = h0 * r2 + h1 * r1 + h2 * r0 + h3 * s4 + h4 * s3;
        let mut d3 = h0 * r3 + h1 * r2 + h2 * r1 + h3 * r0 + h4 * s4;
        let mut d4 = h0 * r4 + h1 * r3 + h2 * r2 + h3 * r1 + h4 * r0;

        let mut c = d0 >> 26;
        h0 = d0 & 0x03ff_ffff;
        d1 += c;
        c = d1 >> 26;
        h1 = d1 & 0x03ff_ffff;
        d2 += c;
        c = d2 >> 26;
        h2 = d2 & 0x03ff_ffff;
        d3 += c;
        c = d3 >> 26;
        h3 = d3 & 0x03ff_ffff;
        d4 += c;
        c = d4 >> 26;
        h4 = d4 & 0x03ff_ffff;
        h0 += c * 5;
        c = h0 >> 26;
        h0 &= 0x03ff_ffff;
        h1 += c;

        self.h = [h0 as u32, h1 as u32, h2 as u32, h3 as u32, h4 as u32];
    }

    fn update(&mut self, mut data: &[u8]) {
        if self.leftover > 0 {
            let take = (16 - self.leftover).min(data.len());
            self.buf[self.leftover..self.leftover + take].copy_from_slice(&data[..take]);
            self.leftover += take;
            data = &data[take..];
            if self.leftover == 16 {
                let blk = self.buf;
                self.block(&blk, 1 << 24);
                self.leftover = 0;
            }
        }
        while data.len() >= 16 {
            let blk: [u8; 16] = data[..16].try_into().unwrap();
            self.block(&blk, 1 << 24);
            data = &data[16..];
        }
        if !data.is_empty() {
            self.buf[..data.len()].copy_from_slice(data);
            self.leftover = data.len();
        }
    }

    fn finish(mut self) -> [u8; 16] {
        if self.leftover > 0 {
            self.buf[self.leftover] = 1;
            self.buf[self.leftover + 1..].fill(0);
            let blk = self.buf;
            self.block(&blk, 0);
        }
        // Full carry chain
        let mut h0 = self.h[0];
        let mut h1 = self.h[1];
        let mut h2 = self.h[2];
        let mut h3 = self.h[3];
        let mut h4 = self.h[4];

        let mut c = h1 >> 26;
        h1 &= 0x03ff_ffff;
        h2 += c;
        c = h2 >> 26;
        h2 &= 0x03ff_ffff;
        h3 += c;
        c = h3 >> 26;
        h3 &= 0x03ff_ffff;
        h4 += c;
        c = h4 >> 26;
        h4 &= 0x03ff_ffff;
        h0 += c * 5;
        c = h0 >> 26;
        h0 &= 0x03ff_ffff;
        h1 += c;

        // Compute h - p = h + 5 - 2^130
        let mut g0 = h0.wrapping_add(5);
        c = g0 >> 26;
        g0 &= 0x03ff_ffff;
        let mut g1 = h1.wrapping_add(c);
        c = g1 >> 26;
        g1 &= 0x03ff_ffff;
        let mut g2 = h2.wrapping_add(c);
        c = g2 >> 26;
        g2 &= 0x03ff_ffff;
        let mut g3 = h3.wrapping_add(c);
        c = g3 >> 26;
        g3 &= 0x03ff_ffff;
        let g4 = h4.wrapping_add(c).wrapping_sub(1 << 26);

        // Select h if h < p, else g (constant-time mask)
        let mask = (g4 >> 31).wrapping_sub(1);
        let nmask = !mask;
        h0 = (h0 & nmask) | (g0 & mask);
        h1 = (h1 & nmask) | (g1 & mask);
        h2 = (h2 & nmask) | (g2 & mask);
        h3 = (h3 & nmask) | (g3 & mask);
        h4 = (h4 & nmask) | (g4 & mask);

        // Reassemble 4x32-bit words and add pad mod 2^128
        let f0 = h0 | (h1 << 26);
        let f1 = (h1 >> 6) | (h2 << 20);
        let f2 = (h2 >> 12) | (h3 << 14);
        let f3 = (h3 >> 18) | (h4 << 8);

        let mut acc = f0 as u64 + self.pad[0] as u64;
        let w0 = acc as u32;
        acc = (acc >> 32) + f1 as u64 + self.pad[1] as u64;
        let w1 = acc as u32;
        acc = (acc >> 32) + f2 as u64 + self.pad[2] as u64;
        let w2 = acc as u32;
        acc = (acc >> 32) + f3 as u64 + self.pad[3] as u64;
        let w3 = acc as u32;

        let mut tag = [0u8; 16];
        tag[0..4].copy_from_slice(&w0.to_le_bytes());
        tag[4..8].copy_from_slice(&w1.to_le_bytes());
        tag[8..12].copy_from_slice(&w2.to_le_bytes());
        tag[12..16].copy_from_slice(&w3.to_le_bytes());
        tag
    }
}

fn aead_poly1305_tag(otk: &[u8; 32], aad: &[u8], ct: &[u8]) -> [u8; 16] {
    const ZEROS: [u8; 16] = [0u8; 16];
    let mut mac = Poly1305::new(otk);
    mac.update(aad);
    let aad_pad = (16 - (aad.len() % 16)) % 16;
    if aad_pad > 0 {
        mac.update(&ZEROS[..aad_pad]);
    }
    mac.update(ct);
    let ct_pad = (16 - (ct.len() % 16)) % 16;
    if ct_pad > 0 {
        mac.update(&ZEROS[..ct_pad]);
    }
    mac.update(&(aad.len() as u64).to_le_bytes());
    mac.update(&(ct.len() as u64).to_le_bytes());
    mac.finish()
}

pub fn chacha20_poly1305_encrypt(key: &[u8; 32], nonce: &[u8; 12], aad: &[u8], plaintext: &[u8]) -> (Vec<u8>, [u8; 16]) {
    let mut block0 = chacha20_block(key, 0, nonce);
    let mut otk = [0u8; 32];
    otk.copy_from_slice(&block0[..32]);
    wipe::bytes(&mut block0);

    let mut ct = plaintext.to_vec();
    chacha20_xor(key, 1, nonce, &mut ct);
    let tag = aead_poly1305_tag(&otk, aad, &ct);
    wipe::bytes(&mut otk);
    (ct, tag)
}

pub fn chacha20_poly1305_decrypt(
    key: &[u8; 32],
    nonce: &[u8; 12],
    aad: &[u8],
    ciphertext: &[u8],
    tag: &[u8; 16],
) -> Option<Vec<u8>> {
    let mut block0 = chacha20_block(key, 0, nonce);
    let mut otk = [0u8; 32];
    otk.copy_from_slice(&block0[..32]);
    wipe::bytes(&mut block0);

    let mut expected = aead_poly1305_tag(&otk, aad, ciphertext);
    wipe::bytes(&mut otk);
    let ok = crate::lock::same_bytes(&expected, tag);
    wipe::bytes(&mut expected);
    if !ok {
        return None;
    }
    let mut pt = ciphertext.to_vec();
    chacha20_xor(key, 1, nonce, &mut pt);
    Some(pt)
}

pub fn xchacha20_poly1305_encrypt(key: &[u8; 32], nonce: &[u8; 24], aad: &[u8], plaintext: &[u8]) -> (Vec<u8>, [u8; 16]) {
    let n16: [u8; 16] = nonce[..16].try_into().unwrap();
    let mut subkey = hchacha20(key, &n16);
    let mut n12 = [0u8; 12];
    n12[4..12].copy_from_slice(&nonce[16..24]);
    let res = chacha20_poly1305_encrypt(&subkey, &n12, aad, plaintext);
    wipe::bytes(&mut subkey);
    res
}

pub fn xchacha20_poly1305_decrypt(
    key: &[u8; 32],
    nonce: &[u8; 24],
    aad: &[u8],
    ciphertext: &[u8],
    tag: &[u8; 16],
) -> Option<Vec<u8>> {
    let n16: [u8; 16] = nonce[..16].try_into().unwrap();
    let mut subkey = hchacha20(key, &n16);
    let mut n12 = [0u8; 12];
    n12[4..12].copy_from_slice(&nonce[16..24]);
    let res = chacha20_poly1305_decrypt(&subkey, &n12, aad, ciphertext, tag);
    wipe::bytes(&mut subkey);
    res
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hex(b: &[u8]) -> String {
        b.iter().map(|x| format!("{x:02x}")).collect()
    }

    fn unhex(s: &str) -> Vec<u8> {
        let s: String = s.chars().filter(|c| !c.is_whitespace()).collect();
        (0..s.len()).step_by(2).map(|i| u8::from_str_radix(&s[i..i + 2], 16).unwrap()).collect()
    }

    #[test]
    fn blake2b_rfc7693_vectors() {
        let mut out = [0u8; 64];
        blake2b(b"", &mut out);
        assert_eq!(
            hex(&out),
            "786a02f742015903c6c6fd852552d272912f4740e15847618a86e217f71f5419d25e1031afee585313896444934eb04b903a685b1448b755d56f701afe9be2ce"
        );
        blake2b(b"abc", &mut out);
        assert_eq!(
            hex(&out),
            "ba80a53f981c4d0d6a2797b69f12f6e94c212f14685ac4b74b12bb6fdbffa2d17d87c5392aab792dc252d5de4533cc9518d38aa8dbf1925ab92386edd4009923"
        );
        let mut out32 = [0u8; 32];
        blake2b(&[b'x'; 257], &mut out32);
        assert_ne!(out32, [0u8; 32]);
    }

    #[test]
    fn argon2id_rfc9106_official_vector() {
        // RFC 9106 Section 5.3: Argon2id, p=4, T=32, m=32 KiB, t=3, v=0x13
        let pw = [0x01u8; 32];
        let salt = [0x02u8; 16];
        let key = [0x03u8; 8];
        let ad = [0x04u8; 12];
        let mut out = [0u8; 32];
        argon2id_full(&pw, &salt, &key, &ad, 32, 3, 4, &mut out);
        assert_eq!(hex(&out), "0d640df58d78766c08c037a34a8b53c9d01ef0452d75b65eb52520e96b01e659");
    }

    #[test]
    fn chacha20_poly1305_rfc8439_vectors() {
        // RFC 8439 Section 2.5.2 (Poly1305)
        let key: [u8; 32] = unhex("85d6be7857556d337f4452fe42d506a80103808afb0db2fd4abff6af4149f51b").try_into().unwrap();
        let mut mac = Poly1305::new(&key);
        mac.update(b"Cryptographic Forum Research Group");
        assert_eq!(hex(&mac.finish()), "a8061dc1305136c6c22b8baf0c0127a9");

        // RFC 8439 Section 2.8.2 (AEAD_CHACHA20_POLY1305)
        let key: [u8; 32] = unhex("808182838485868788898a8b8c8d8e8f909192939495969798999a9b9c9d9e9f").try_into().unwrap();
        let nonce: [u8; 12] = unhex("070000004041424344454647").try_into().unwrap();
        let aad = unhex("50515253c0c1c2c3c4c5c6c7");
        let pt = b"Ladies and Gentlemen of the class of '99: If I could offer you only one tip for the future, sunscreen would be it.";
        let (ct, tag) = chacha20_poly1305_encrypt(&key, &nonce, &aad, pt);
        assert_eq!(
            hex(&ct),
            "d31a8d34648e60db7b86afbc53ef7ec2a4aded51296e08fea9e2b5a736ee62d63dbea45e8ca9671282fafb69da92728b1a71de0a9e060b2905d6a5b67ecd3b3692ddbd7f2d778b8c9803aee328091b58fab324e4fad675945585808b4831d7bc3ff4def08e4b7a9de576d26586cec64b6116"
        );
        assert_eq!(hex(&tag), "1ae10b594f09e26a7e902ecbd0600691");
        assert_eq!(chacha20_poly1305_decrypt(&key, &nonce, &aad, &ct, &tag).unwrap(), pt);
    }

    #[test]
    fn xchacha20_poly1305_draft_vectors() {
        // draft-irtf-cfrg-xchacha Section 2.2.1 (HChaCha20)
        let key: [u8; 32] = unhex("000102030405060708090a0b0c0d0e0f101112131415161718191a1b1c1d1e1f").try_into().unwrap();
        let n16: [u8; 16] = unhex("000000090000004a0000000031415927").try_into().unwrap();
        assert_eq!(hex(&hchacha20(&key, &n16)), "82413b4227b27bfed30e42508a877d73a0f9e4d58a74a853c12ec41326d3ecdc");

        // draft-irtf-cfrg-xchacha Section A.3.1 (AEAD_XCHACHA20_POLY1305)
        let key: [u8; 32] = unhex("808182838485868788898a8b8c8d8e8f909192939495969798999a9b9c9d9e9f").try_into().unwrap();
        let nonce: [u8; 24] = unhex("404142434445464748494a4b4c4d4e4f5051525354555657").try_into().unwrap();
        let aad = unhex("50515253c0c1c2c3c4c5c6c7");
        let pt = b"Ladies and Gentlemen of the class of '99: If I could offer you only one tip for the future, sunscreen would be it.";
        let (ct, tag) = xchacha20_poly1305_encrypt(&key, &nonce, &aad, pt);
        assert_eq!(
            hex(&ct),
            "bd6d179d3e83d43b9576579493c0e939572a1700252bfaccbed2902c21396cbb731c7f1b0b4aa6440bf3a82f4eda7e39ae64c6708c54c216cb96b72e1213b4522f8c9ba40db5d945b11b69b982c1bb9e3f3fac2bc369488f76b2383565d3fff921f9664c97637da9768812f615c68b13b52e"
        );
        assert_eq!(hex(&tag), "c0875924c1c7987947deafd8780acf49");
        assert_eq!(xchacha20_poly1305_decrypt(&key, &nonce, &aad, &ct, &tag).unwrap(), pt);

        // Tamper in AAD or ciphertext must reject
        let mut bad_aad = aad.clone();
        bad_aad[0] ^= 1;
        assert!(xchacha20_poly1305_decrypt(&key, &nonce, &bad_aad, &ct, &tag).is_none());
    }
}
