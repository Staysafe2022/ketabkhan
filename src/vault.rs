//! At-rest authenticated encryption for Khana's private data.
//!
//! When App Lock is enabled, sensitive user files (`settings.json`, `my_voice.wav`, `edits/*.json`)
//! are transparently encrypted on disk using XChaCha20-Poly1305 AEAD (`KHANA-ENC-V2`) with keys
//! derived from the user's App Lock password via Argon2id (`v: 2`) or legacy PBKDF2 (`v: 1`).
//! Legacy `KHANA-ENC-V1` (HMAC-SHA256-CTR) and `KHANA-BKP-V1` blobs remain readable for seamless
//! upgrades. Keys live only in RAM while unlocked and are zeroized on lock.

use crate::crypto;
use crate::ffi::wipe;
use crate::lock;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, RwLock, RwLockReadGuard, RwLockWriteGuard};

const MAGIC_V1: &[u8; 12] = b"KHANA-ENC-V1";
const NONCE_V1_LEN: usize = 16;
const TAG_V1_LEN: usize = 32;
const HEADER_V1_LEN: usize = MAGIC_V1.len() + NONCE_V1_LEN;

const MAGIC_V2: &[u8; 12] = b"KHANA-ENC-V2";
const NONCE_V2_LEN: usize = 24;
const TAG_V2_LEN: usize = 16;
const HEADER_V2_LEN: usize = MAGIC_V2.len() + NONCE_V2_LEN;

const MAX_VAULT_BYTES: usize = 256 * 1024 * 1024;
const BACKUP_MAGIC_V1: &[u8; 12] = b"KHANA-BKP-V1";
const BACKUP_MAGIC_V2: &[u8; 12] = b"KHANA-BKP-V2";
const BACKUP_SALT_LEN: usize = 16;
const MAX_BACKUP_BYTES: usize = 64 * 1024 * 1024;

#[derive(Clone)]
pub struct VaultKey {
    enc: [u8; 32],
    mac: [u8; 32],
}

impl Drop for VaultKey {
    fn drop(&mut self) {
        wipe::bytes(&mut self.enc);
        wipe::bytes(&mut self.mac);
    }
}

enum VaultState {
    Plain,
    Unlocked(VaultKey),
    /// The lock is shut: there is a key, and it is not here. Nothing may be written then, or it would lie open under the lock.
    Locked,
}

static STATE: Mutex<VaultState> = Mutex::new(VaultState::Plain);
/// Reading and writing one private file, against switching the lock on or off, which writes all of them anew: a save in the middle
/// of that lay open under the lock, or was locked with a key that no longer existed.
static SWITCHING: RwLock<()> = RwLock::new(());

fn one_file() -> RwLockReadGuard<'static, ()> {
    SWITCHING.read().unwrap_or_else(|e| e.into_inner())
}

/// Held from before the old key is taken until the new one (or none) is in its place
pub fn switching() -> RwLockWriteGuard<'static, ()> {
    SWITCHING.write().unwrap_or_else(|e| e.into_inner())
}

/// The lock shuts: the key goes, and nothing is written until it is back
pub fn shut() {
    *STATE.lock().unwrap_or_else(|e| e.into_inner()) = VaultState::Locked;
}

/// True while App Lock is active and locked (vault key has been cleared).
pub fn is_locked() -> bool {
    matches!(*STATE.lock().unwrap_or_else(|e| e.into_inner()), VaultState::Locked)
}

#[cfg(test)]
pub(crate) fn test_lock() -> std::sync::MutexGuard<'static, ()> {
    static TEST_LOCK: Mutex<()> = Mutex::new(());
    TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner())
}

/// Legacy PBKDF2-HMAC-SHA256 key derivation (for existing `v: 1` locks and `KHANA-BKP-V1` backups).
pub fn derive_key(pw: &str, lock_salt: &[u8], iter: u32) -> VaultKey {
    let mut norm = lock::normalize(pw);
    let mut domain_salt = Vec::with_capacity(lock_salt.len() + 14);
    domain_salt.extend_from_slice(lock_salt);
    domain_salt.extend_from_slice(b"khana-vault-v1");
    let mut km = [0u8; 64];
    lock::pbkdf2_sha256(norm.as_bytes(), &domain_salt, iter, &mut km);
    wipe::string(&mut norm);
    wipe::bytes(&mut domain_salt);
    let mut enc = [0u8; 32];
    let mut mac = [0u8; 32];
    enc.copy_from_slice(&km[..32]);
    mac.copy_from_slice(&km[32..]);
    wipe::bytes(&mut km);
    VaultKey { enc, mac }
}

/// Modern Argon2id key derivation (for `v: 2` locks and `KHANA-BKP-V2` backups) with domain separation via RFC 9106 AD.
pub fn derive_key_argon2id(pw: &str, lock_salt: &[u8], mem_kib: u32, t_cost: u32, lanes: u32) -> VaultKey {
    let mut norm = lock::normalize(pw);
    let mut km = [0u8; 64];
    crypto::argon2id_full(norm.as_bytes(), lock_salt, &[], b"khana-vault-v2", mem_kib, t_cost, lanes, &mut km);
    wipe::string(&mut norm);
    let mut enc = [0u8; 32];
    let mut mac = [0u8; 32];
    enc.copy_from_slice(&km[..32]);
    mac.copy_from_slice(&km[32..]);
    wipe::bytes(&mut km);
    VaultKey { enc, mac }
}

pub fn install_key(key: VaultKey) {
    *STATE.lock().unwrap_or_else(|e| e.into_inner()) = VaultState::Unlocked(key);
}

pub fn take_key() -> Option<VaultKey> {
    let mut guard = STATE.lock().unwrap_or_else(|e| e.into_inner());
    match std::mem::replace(&mut *guard, VaultState::Plain) {
        VaultState::Unlocked(key) => Some(key),
        other => {
            *guard = other;
            None
        }
    }
}

/// There is no lock any more
pub fn clear_key() {
    *STATE.lock().unwrap_or_else(|e| e.into_inner()) = VaultState::Plain;
}

pub fn is_encrypted(data: &[u8]) -> bool {
    (data.len() >= HEADER_V2_LEN + TAG_V2_LEN && &data[..MAGIC_V2.len()] == MAGIC_V2)
        || (data.len() >= HEADER_V1_LEN + TAG_V1_LEN && &data[..MAGIC_V1.len()] == MAGIC_V1)
}

fn ctr_xor_v1(enc_key: &[u8; 32], nonce: &[u8; NONCE_V1_LEN], data: &mut [u8]) {
    let mut counter: u32 = 1;
    let mut input = [0u8; NONCE_V1_LEN + 4];
    input[..NONCE_V1_LEN].copy_from_slice(nonce);
    for chunk in data.chunks_mut(32) {
        input[NONCE_V1_LEN..].copy_from_slice(&counter.to_be_bytes());
        let mut ks = lock::hmac_sha256(enc_key, &input);
        for (b, k) in chunk.iter_mut().zip(ks.iter()) {
            *b ^= *k;
        }
        wipe::bytes(&mut ks);
        counter = counter.wrapping_add(1);
    }
    wipe::bytes(&mut input);
}

#[cfg(test)]
fn encrypt_v1_with_key(key: &VaultKey, plaintext: &[u8]) -> io::Result<Vec<u8>> {
    if plaintext.len() > MAX_VAULT_BYTES {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, "vault payload too large"));
    }
    let nonce = crate::app::random_bytes::<NONCE_V1_LEN>();
    let mut out = Vec::with_capacity(HEADER_V1_LEN + plaintext.len() + TAG_V1_LEN);
    out.extend_from_slice(MAGIC_V1);
    out.extend_from_slice(&nonce);
    out.extend_from_slice(plaintext);
    ctr_xor_v1(&key.enc, &nonce, &mut out[HEADER_V1_LEN..]);
    let tag = lock::hmac_sha256(&key.mac, &out);
    out.extend_from_slice(&tag);
    Ok(out)
}

pub fn encrypt_with_key(key: &VaultKey, plaintext: &[u8]) -> io::Result<Vec<u8>> {
    encrypt_with_key_aad(key, &[], plaintext)
}

fn encrypt_with_key_aad(key: &VaultKey, extra_aad: &[u8], plaintext: &[u8]) -> io::Result<Vec<u8>> {
    if plaintext.len() > MAX_VAULT_BYTES {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, "vault payload too large"));
    }
    let nonce = crate::app::random_bytes::<NONCE_V2_LEN>();
    let mut aad = Vec::with_capacity(extra_aad.len() + HEADER_V2_LEN);
    aad.extend_from_slice(extra_aad);
    aad.extend_from_slice(MAGIC_V2);
    aad.extend_from_slice(&nonce);
    let (ct, tag) = crypto::xchacha20_poly1305_encrypt(&key.enc, &nonce, &aad, plaintext);
    let mut out = Vec::with_capacity(HEADER_V2_LEN + ct.len() + TAG_V2_LEN);
    out.extend_from_slice(MAGIC_V2);
    out.extend_from_slice(&nonce);
    out.extend_from_slice(&ct);
    out.extend_from_slice(&tag);
    Ok(out)
}

pub fn decrypt_with_key(key: &VaultKey, blob: &[u8]) -> Option<Vec<u8>> {
    decrypt_with_key_aad(key, &[], blob)
}

fn decrypt_with_key_aad(key: &VaultKey, extra_aad: &[u8], blob: &[u8]) -> Option<Vec<u8>> {
    if blob.len() >= HEADER_V2_LEN + TAG_V2_LEN && &blob[..MAGIC_V2.len()] == MAGIC_V2 {
        if blob.len() > MAX_VAULT_BYTES + HEADER_V2_LEN + TAG_V2_LEN {
            return None;
        }
        let body_end = blob.len() - TAG_V2_LEN;
        let nonce: [u8; NONCE_V2_LEN] = blob[MAGIC_V2.len()..HEADER_V2_LEN].try_into().ok()?;
        let tag: [u8; TAG_V2_LEN] = blob[body_end..].try_into().ok()?;
        let mut aad = Vec::with_capacity(extra_aad.len() + HEADER_V2_LEN);
        aad.extend_from_slice(extra_aad);
        aad.extend_from_slice(&blob[..HEADER_V2_LEN]);
        return crypto::xchacha20_poly1305_decrypt(&key.enc, &nonce, &aad, &blob[HEADER_V2_LEN..body_end], &tag);
    }
    if extra_aad.is_empty() && blob.len() >= HEADER_V1_LEN + TAG_V1_LEN && &blob[..MAGIC_V1.len()] == MAGIC_V1 {
        if blob.len() > MAX_VAULT_BYTES + HEADER_V1_LEN + TAG_V1_LEN {
            return None;
        }
        let body_end = blob.len() - TAG_V1_LEN;
        let want_tag = &blob[body_end..];
        let mut got_tag = lock::hmac_sha256(&key.mac, &blob[..body_end]);
        let ok = lock::same_bytes(&got_tag, want_tag);
        wipe::bytes(&mut got_tag);
        if !ok {
            return None;
        }
        let mut nonce = [0u8; NONCE_V1_LEN];
        nonce.copy_from_slice(&blob[MAGIC_V1.len()..HEADER_V1_LEN]);
        let mut plain = blob[HEADER_V1_LEN..body_end].to_vec();
        ctr_xor_v1(&key.enc, &nonce, &mut plain);
        return Some(plain);
    }
    None
}

/// Reads a file from disk, transparently decrypting it if it carries the vault header.
pub fn read_bytes(path: &Path) -> io::Result<Vec<u8>> {
    let _whole = one_file();
    let meta = std::fs::symlink_metadata(path)?;
    if !meta.file_type().is_file() {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "vault path is not a regular file"));
    }
    if meta.len() > (MAX_VAULT_BYTES + HEADER_V2_LEN + TAG_V2_LEN) as u64 {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "vault file too large"));
    }
    let raw = std::fs::read(path)?;
    if !is_encrypted(&raw) {
        return Ok(raw);
    }
    let guard = STATE.lock().unwrap_or_else(|e| e.into_inner());
    let VaultState::Unlocked(key) = &*guard else {
        return Err(io::Error::new(io::ErrorKind::PermissionDenied, "vault is locked"));
    };
    decrypt_with_key(key, &raw)
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "vault authentication failed"))
}

/// Writes a file atomically (`0o600`), encrypting it automatically when the vault key is active.
pub fn write_bytes(path: &Path, plaintext: &[u8]) -> io::Result<()> {
    let _whole = one_file();
    let maybe_key = {
        let guard = STATE.lock().unwrap_or_else(|e| e.into_inner());
        match &*guard {
            VaultState::Locked => return Err(io::Error::new(io::ErrorKind::PermissionDenied, "vault is locked")),
            VaultState::Unlocked(key) => Some(key.clone()),
            VaultState::Plain => None,
        }
    };
    if let Some(key) = maybe_key {
        let mut enc = encrypt_with_key(&key, plaintext)?;
        let res = crate::private_fs::atomic_write(path, &enc);
        wipe::bytes(&mut enc);
        res
    } else {
        crate::private_fs::atomic_write(path, plaintext)
    }
}

/// Wipes a private file, not while the lock is being switched (which would write it again)
pub fn remove(path: &Path) {
    let _whole = one_file();
    crate::private_fs::wipe_and_remove(path);
}

/// Without a lock no private file can be a locked one. Versions up to 2.03 could leave one behind, whose key is gone: nobody can read
/// it, and the lock could not be switched on again because of it. It is laid aside, not deleted; «پاک کردن همه» removes it.
pub fn lay_aside_keyless(data_dir: &Path) {
    for path in vault_targets(data_dir).unwrap_or_default() {
        if std::fs::read(&path).is_ok_and(|b| is_encrypted(&b)) {
            let name = path.file_name().unwrap_or_default().to_string_lossy().into_owned();
            let _ = std::fs::create_dir_all(data_dir.join("edits"));
            let _ = std::fs::rename(&path, data_dir.join("edits").join(name + ".unreadable"));
        }
    }
}

fn vault_targets(data_dir: &Path) -> io::Result<Vec<PathBuf>> {
    let mut files = Vec::new();
    for name in ["settings.json", "my_voice.wav", "voice_stats.json"] {
        let p = data_dir.join(name);
        match std::fs::symlink_metadata(&p) {
            Ok(meta) if meta.file_type().is_file() => files.push(p),
            Ok(_) => return Err(io::Error::new(io::ErrorKind::InvalidData, "private data path is not a regular file")),
            Err(error) if error.kind() == io::ErrorKind::NotFound => {},
            Err(error) => return Err(error),
        }
    }
    match std::fs::read_dir(data_dir.join("edits")) {
        Ok(rd) => {
            for entry in rd {
                let entry = entry?;
                let p = entry.path();
                if p.extension().is_some_and(|x| x == "json") {
                    if !entry.file_type()?.is_file() {
                        return Err(io::Error::new(io::ErrorKind::InvalidData, "private edit path is not a regular file"));
                    }
                    files.push(p);
                }
            }
        }
        Err(error) if error.kind() == io::ErrorKind::NotFound => {},
        Err(error) => return Err(error),
    }
    Ok(files)
}

struct MigrationFile {
    path: PathBuf,
    original: Vec<u8>,
    replacement: Vec<u8>,
}

impl Drop for MigrationFile {
    fn drop(&mut self) {
        wipe::bytes(&mut self.original);
        wipe::bytes(&mut self.replacement);
    }
}

fn rollback(files: &[MigrationFile], committed: usize) -> io::Result<()> {
    let mut first_error = None;
    for file in files[..committed].iter().rev() {
        if let Err(error) = crate::private_fs::atomic_write(&file.path, &file.original)
            && first_error.is_none() { first_error = Some(error); }
    }
    match first_error {
        Some(error) => Err(io::Error::new(error.kind(), format!("migration failed and rollback failed: {error}"))),
        None => Ok(()),
    }
}

fn apply_migration<F>(data_dir: &Path, mut convert: F, finish: impl FnOnce() -> io::Result<()>) -> io::Result<()>
where
    F: FnMut(&[u8]) -> io::Result<Option<Vec<u8>>>,
{
    let mut files = Vec::new();
    for path in vault_targets(data_dir)? {
        let mut original = std::fs::read(&path)?;
        let replacement = match convert(&original) {
            Ok(Some(bytes)) => bytes,
            Ok(None) => { wipe::bytes(&mut original); continue; }
            Err(error) => { wipe::bytes(&mut original); return Err(error); }
        };
        files.push(MigrationFile { path, original, replacement });
    }

    let mut committed = 0;
    let mut old_plain_backups: Vec<PathBuf> = Vec::new();
    for file in &files {
        // When encrypting an existing plaintext file, move its old inode aside first so we can securely
        // overwrite its disk blocks after commit without losing atomic rollback safety.
        let stash = if !is_encrypted(&file.original) && is_encrypted(&file.replacement) {
            let mut s = file.path.as_os_str().to_os_string();
            s.push(".plain-wipe");
            let stash_path = PathBuf::from(s);
            crate::private_fs::wipe_and_remove(&stash_path);
            std::fs::rename(&file.path, &stash_path).ok().map(|()| stash_path)
        } else {
            None
        };
        if let Err(error) = crate::private_fs::atomic_write(&file.path, &file.replacement) {
            if let Some(st) = stash {
                let _ = std::fs::rename(&st, &file.path);
            }
            for st in &old_plain_backups {
                crate::private_fs::wipe_and_remove(st);
            }
            let rollback_error = rollback(&files, committed).err();
            return Err(rollback_error.unwrap_or(error));
        }
        if let Some(st) = stash {
            old_plain_backups.push(st);
        }
        committed += 1;
    }

    if let Err(error) = finish() {
        for st in &old_plain_backups {
            crate::private_fs::wipe_and_remove(st);
        }
        let rollback_error = rollback(&files, committed).err();
        return Err(rollback_error.unwrap_or(error));
    }
    for st in &old_plain_backups {
        crate::private_fs::wipe_and_remove(st);
    }
    Ok(())
}

/// Encrypts private files and commits the lock record as one rollback-capable operation.
pub fn migrate_to_key(
    data_dir: &Path,
    old_key: Option<&VaultKey>,
    new_key: &VaultKey,
    finish: impl FnOnce() -> io::Result<()>,
) -> io::Result<()> {
    apply_migration(data_dir, |raw| {
        let mut plain = if is_encrypted(raw) {
            old_key.and_then(|key| decrypt_with_key(key, raw))
                .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "private file authentication failed"))?
        } else {
            raw.to_vec()
        };
        let encrypted = encrypt_with_key(new_key, &plain);
        wipe::bytes(&mut plain);
        encrypted.map(Some)
    }, finish)
}

/// Decrypts private files and commits lock removal as one rollback-capable operation.
pub fn migrate_to_plain(
    data_dir: &Path,
    old_key: &VaultKey,
    finish: impl FnOnce() -> io::Result<()>,
) -> io::Result<()> {
    apply_migration(data_dir, |raw| {
        if !is_encrypted(raw) { return Ok(None); }
        decrypt_with_key(old_key, raw).map(Some)
            .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "private file authentication failed"))
    }, finish)
}

/// Encrypts a portable offline backup blob with a user passphrase (Argon2id + XChaCha20-Poly1305, `KHANA-BKP-V2`).
pub fn encrypt_backup(password: &str, plaintext: &[u8]) -> Result<Vec<u8>, String> {
    let mut norm = lock::normalize(password);
    let len = norm.chars().count();
    wipe::string(&mut norm);
    if len < 8 {
        return Err("رمز پشتیبان باید دست‌کم ۸ نویسه باشد.".into());
    }
    if plaintext.len() > MAX_BACKUP_BYTES {
        return Err("حجم پشتیبان خیلی بزرگ است.".into());
    }
    let salt = crate::app::random_bytes::<BACKUP_SALT_LEN>();
    let (m, t, p) = (crypto::ARGON2_M_KIB, crypto::ARGON2_T_COST, crypto::ARGON2_P_LANES);
    let mut hdr = Vec::with_capacity(BACKUP_MAGIC_V2.len() + BACKUP_SALT_LEN + 12);
    hdr.extend_from_slice(BACKUP_MAGIC_V2);
    hdr.extend_from_slice(&salt);
    hdr.extend_from_slice(&m.to_be_bytes());
    hdr.extend_from_slice(&t.to_be_bytes());
    hdr.extend_from_slice(&p.to_be_bytes());
    let key = derive_key_argon2id(password, &salt, m, t, p);
    let ct = encrypt_with_key_aad(&key, &hdr, plaintext).map_err(|e| e.to_string())?;
    let mut out = Vec::with_capacity(hdr.len() + ct.len());
    out.extend_from_slice(&hdr);
    out.extend_from_slice(&ct);
    Ok(out)
}

/// Decrypts and authenticates a portable offline backup blob (`KHANA-BKP-V2` Argon2id+XChaCha20-Poly1305 or legacy `KHANA-BKP-V1`).
pub fn decrypt_backup(password: &str, data: &[u8]) -> Result<Vec<u8>, String> {
    let hdr_v2 = BACKUP_MAGIC_V2.len() + BACKUP_SALT_LEN + 12;
    if data.len() >= hdr_v2 + HEADER_V2_LEN + TAG_V2_LEN && &data[..BACKUP_MAGIC_V2.len()] == BACKUP_MAGIC_V2 {
        if data.len() > MAX_BACKUP_BYTES + hdr_v2 + HEADER_V2_LEN + TAG_V2_LEN {
            return Err("فایل پشتیبان معتبر نیست یا آسیب دیده است.".into());
        }
        let s0 = BACKUP_MAGIC_V2.len();
        let salt = &data[s0..s0 + BACKUP_SALT_LEN];
        let m = u32::from_be_bytes(data[s0 + BACKUP_SALT_LEN..s0 + BACKUP_SALT_LEN + 4].try_into().unwrap());
        let t = u32::from_be_bytes(data[s0 + BACKUP_SALT_LEN + 4..s0 + BACKUP_SALT_LEN + 8].try_into().unwrap());
        let p = u32::from_be_bytes(data[s0 + BACKUP_SALT_LEN + 8..hdr_v2].try_into().unwrap());
        if !(8_192..=131_072).contains(&m) || !(1..=16).contains(&t) || !(1..=16).contains(&p) || m < 8 * p {
            return Err("فایل پشتیبان معتبر نیست یا آسیب دیده است.".into());
        }
        let key = derive_key_argon2id(password, salt, m, t, p);
        return decrypt_with_key_aad(&key, &data[..hdr_v2], &data[hdr_v2..])
            .ok_or_else(|| "رمز اشتباه است یا فایل پشتیبان آسیب دیده است.".into());
    }
    let hdr_v1 = BACKUP_MAGIC_V1.len() + BACKUP_SALT_LEN + 4;
    if data.len() < hdr_v1 + HEADER_V1_LEN + TAG_V1_LEN
        || data.len() > MAX_BACKUP_BYTES + hdr_v1 + HEADER_V1_LEN + TAG_V1_LEN
        || &data[..BACKUP_MAGIC_V1.len()] != BACKUP_MAGIC_V1
    {
        return Err("فایل پشتیبان معتبر نیست یا آسیب دیده است.".into());
    }
    let salt = &data[BACKUP_MAGIC_V1.len()..BACKUP_MAGIC_V1.len() + BACKUP_SALT_LEN];
    let iter = u32::from_be_bytes(data[BACKUP_MAGIC_V1.len() + BACKUP_SALT_LEN..hdr_v1].try_into().unwrap());
    if !(10_000..=1_000_000).contains(&iter) {
        return Err("فایل پشتیبان معتبر نیست یا آسیب دیده است.".into());
    }
    let key = derive_key(password, salt, iter);
    decrypt_with_key(&key, &data[hdr_v1..]).ok_or_else(|| "رمز اشتباه است یا فایل پشتیبان آسیب دیده است.".into())
}

/*
 * Migration uses per-file atomic writes and restores completed writes when an I/O error or
 * lock-record commit error occurs. A sudden power loss between file renames is not a filesystem-
 * wide transaction; the next unlock still reports authentication errors rather than silently
 * accepting or overwriting unauthenticated data.
 */

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrip_and_tamper_detection() {
        let key = derive_key_argon2id("رمز-آزمایشی-۱۲۳۴", b"0123456789abcdef", 1024, 1, 1);
        let msg = b"Persian secret book paragraph \xd8\xb3\xd9\x84\xd8\xa7\xd9\x85";
        let mut ct = encrypt_with_key(&key, msg).unwrap();
        assert!(is_encrypted(&ct));
        assert_eq!(&ct[..MAGIC_V2.len()], MAGIC_V2);
        assert_ne!(&ct[HEADER_V2_LEN..ct.len() - TAG_V2_LEN], msg);
        assert_eq!(decrypt_with_key(&key, &ct).unwrap(), msg);

        // Flip 1 bit in ciphertext -> must reject
        ct[HEADER_V2_LEN] ^= 1;
        assert!(decrypt_with_key(&key, &ct).is_none());

        // Flip 1 bit in nonce (authenticated as AAD) -> must reject
        ct[HEADER_V2_LEN] ^= 1;
        ct[MAGIC_V2.len()] ^= 1;
        assert!(decrypt_with_key(&key, &ct).is_none());
        ct[MAGIC_V2.len()] ^= 1;

        // Wrong key -> must reject
        let other = derive_key_argon2id("wrong-password", b"0123456789abcdef", 1024, 1, 1);
        assert!(decrypt_with_key(&other, &ct).is_none());

        // Legacy KHANA-ENC-V1 blob remains readable
        let v1_key = derive_key("رمز-آزمایشی-۱۲۳۴", b"0123456789abcdef", 1000);
        let v1_ct = encrypt_v1_with_key(&v1_key, msg).unwrap();
        assert!(is_encrypted(&v1_ct));
        assert_eq!(&v1_ct[..MAGIC_V1.len()], MAGIC_V1);
        assert_eq!(decrypt_with_key(&v1_key, &v1_ct).unwrap(), msg);
    }

    #[test]
    fn failed_lock_record_commit_rolls_back_encryption() {
        let dir = crate::private_fs::TempDir::new().unwrap();
        let path = dir.join("settings.json");
        std::fs::write(&path, b"private settings").unwrap();
        let key = derive_key("long-test-password", b"0123456789abcdef", 1000);

        let err = migrate_to_key(path.parent().unwrap(), None, &key, || Err(io::Error::other("commit failed")));
        assert!(err.is_err());
        assert_eq!(std::fs::read(path).unwrap(), b"private settings");
    }

    #[test]
    fn failed_unlock_commit_rolls_back_decryption() {
        let dir = crate::private_fs::TempDir::new().unwrap();
        let path = dir.join("settings.json");
        let key = derive_key("long-test-password", b"0123456789abcdef", 1000);
        std::fs::write(&path, encrypt_with_key(&key, b"private settings").unwrap()).unwrap();

        let err = migrate_to_plain(path.parent().unwrap(), &key, || Err(io::Error::other("commit failed")));
        assert!(err.is_err());
        let blob = std::fs::read(path).unwrap();
        assert!(is_encrypted(&blob));
        assert_eq!(decrypt_with_key(&key, &blob).unwrap(), b"private settings");
    }

    #[test]
    fn backup_roundtrip_and_wrong_password() {
        assert!(encrypt_backup("short", b"{}").is_err());
        let payload = br#"{"v":1,"settings":{"voice":"seda14"},"edits":{}}"#;
        let mut blob = encrypt_backup("strong-pass-1234", payload).unwrap();
        assert_eq!(&blob[..BACKUP_MAGIC_V2.len()], BACKUP_MAGIC_V2);
        assert_eq!(decrypt_backup("strong-pass-1234", &blob).unwrap(), payload);
        assert!(decrypt_backup("wrong-pass-1234", &blob).is_err());
        // Tamper in backup header (AAD) -> must reject
        blob[BACKUP_MAGIC_V2.len()] ^= 1;
        assert!(decrypt_backup("strong-pass-1234", &blob).is_err());
        blob[BACKUP_MAGIC_V2.len()] ^= 1;
        let last = blob.len() - 1;
        blob[last] ^= 1;
        assert!(decrypt_backup("strong-pass-1234", &blob).is_err());

        // Legacy KHANA-BKP-V1 backup remains decryptable
        let salt = [9u8; BACKUP_SALT_LEN];
        let v1_iter: u32 = 10_000;
        let v1_key = derive_key("legacy-backup-pw", &salt, v1_iter);
        let v1_ct = encrypt_v1_with_key(&v1_key, payload).unwrap();
        let mut v1_blob = Vec::new();
        v1_blob.extend_from_slice(BACKUP_MAGIC_V1);
        v1_blob.extend_from_slice(&salt);
        v1_blob.extend_from_slice(&v1_iter.to_be_bytes());
        v1_blob.extend_from_slice(&v1_ct);
        assert_eq!(decrypt_backup("legacy-backup-pw", &v1_blob).unwrap(), payload);
    }
}
