//! At-rest authenticated encryption (HMAC-SHA256-CTR + Encrypt-then-MAC) for Khana's private data.
//!
//! When App Lock is enabled, sensitive user files (`settings.json`, `my_voice.wav`, `edits/*.json`)
//! are transparently encrypted on disk using keys derived from the user's App Lock password with a
//! separate PBKDF2 domain salt. Keys live only in RAM while unlocked and are zeroized on lock.

use crate::ffi::wipe;
use crate::lock;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, RwLock, RwLockReadGuard, RwLockWriteGuard};

const MAGIC: &[u8; 12] = b"KHANA-ENC-V1";
const NONCE_LEN: usize = 16;
const TAG_LEN: usize = 32;
const HEADER_LEN: usize = MAGIC.len() + NONCE_LEN;
const MAX_VAULT_BYTES: usize = 256 * 1024 * 1024;
const BACKUP_MAGIC: &[u8; 12] = b"KHANA-BKP-V1";
const BACKUP_SALT_LEN: usize = 16;
const BACKUP_ITER: u32 = 600_000;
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

static ACTIVE_KEY: Mutex<Option<VaultKey>> = Mutex::new(None);
/// The lock is shut: there is a key, and it is not here. Nothing may be written then, or it would lie open under the lock.
static SHUT: Mutex<bool> = Mutex::new(false);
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

fn set_shut(shut: bool) {
    *SHUT.lock().unwrap_or_else(|e| e.into_inner()) = shut;
}

/// The lock shuts: the key goes, and nothing is written until it is back
pub fn shut() {
    set_shut(true);
    let _ = take_key();
}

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

pub fn install_key(key: VaultKey) {
    *ACTIVE_KEY.lock().unwrap_or_else(|e| e.into_inner()) = Some(key);
    set_shut(false);
}

pub fn take_key() -> Option<VaultKey> {
    let mut guard = ACTIVE_KEY.lock().unwrap_or_else(|e| e.into_inner());
    guard.take()
}

/// There is no lock any more
pub fn clear_key() {
    let _ = take_key();
    set_shut(false);
}

pub fn is_encrypted(data: &[u8]) -> bool {
    data.len() >= HEADER_LEN + TAG_LEN && &data[..MAGIC.len()] == MAGIC
}

fn ctr_xor(enc_key: &[u8; 32], nonce: &[u8; NONCE_LEN], data: &mut [u8]) {
    let mut counter: u32 = 1;
    let mut input = [0u8; NONCE_LEN + 4];
    input[..NONCE_LEN].copy_from_slice(nonce);
    for chunk in data.chunks_mut(32) {
        input[NONCE_LEN..].copy_from_slice(&counter.to_be_bytes());
        let mut ks = lock::hmac_sha256(enc_key, &input);
        for (b, k) in chunk.iter_mut().zip(ks.iter()) {
            *b ^= *k;
        }
        wipe::bytes(&mut ks);
        counter = counter.wrapping_add(1);
    }
    wipe::bytes(&mut input);
}

pub fn encrypt_with_key(key: &VaultKey, plaintext: &[u8]) -> io::Result<Vec<u8>> {
    if plaintext.len() > MAX_VAULT_BYTES {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, "vault payload too large"));
    }
    let nonce = crate::app::random_bytes::<NONCE_LEN>();
    let mut out = Vec::with_capacity(HEADER_LEN + plaintext.len() + TAG_LEN);
    out.extend_from_slice(MAGIC);
    out.extend_from_slice(&nonce);
    out.extend_from_slice(plaintext);
    ctr_xor(&key.enc, &nonce, &mut out[HEADER_LEN..]);
    let tag = lock::hmac_sha256(&key.mac, &out);
    out.extend_from_slice(&tag);
    Ok(out)
}

pub fn decrypt_with_key(key: &VaultKey, blob: &[u8]) -> Option<Vec<u8>> {
    if !is_encrypted(blob) || blob.len() > MAX_VAULT_BYTES + HEADER_LEN + TAG_LEN {
        return None;
    }
    let body_end = blob.len() - TAG_LEN;
    let want_tag = &blob[body_end..];
    let mut got_tag = lock::hmac_sha256(&key.mac, &blob[..body_end]);
    let ok = lock::same_bytes(&got_tag, want_tag);
    wipe::bytes(&mut got_tag);
    if !ok {
        return None;
    }
    let mut nonce = [0u8; NONCE_LEN];
    nonce.copy_from_slice(&blob[MAGIC.len()..HEADER_LEN]);
    let mut plain = blob[HEADER_LEN..body_end].to_vec();
    ctr_xor(&key.enc, &nonce, &mut plain);
    Some(plain)
}

/// Reads a file from disk, transparently decrypting it if it carries the vault header.
pub fn read_bytes(path: &Path) -> io::Result<Vec<u8>> {
    let _whole = one_file();
    let raw = std::fs::read(path)?;
    if !is_encrypted(&raw) {
        return Ok(raw);
    }
    let guard = ACTIVE_KEY.lock().unwrap_or_else(|e| e.into_inner());
    let Some(key) = guard.as_ref() else {
        return Err(io::Error::new(io::ErrorKind::PermissionDenied, "vault is locked"));
    };
    decrypt_with_key(key, &raw)
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "vault authentication failed"))
}

/// Writes a file atomically (`0o600`), encrypting it automatically when the vault key is active.
pub fn write_bytes(path: &Path, plaintext: &[u8]) -> io::Result<()> {
    let _whole = one_file();
    let shut = *SHUT.lock().unwrap_or_else(|e| e.into_inner());
    let maybe_key = ACTIVE_KEY.lock().unwrap_or_else(|e| e.into_inner()).clone();
    if shut && maybe_key.is_none() {
        return Err(io::Error::new(io::ErrorKind::PermissionDenied, "vault is locked"));
    }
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
    for name in ["settings.json", "my_voice.wav"] {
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
    for file in &files {
        if let Err(error) = crate::private_fs::atomic_write(&file.path, &file.replacement) {
            let rollback_error = rollback(&files, committed).err();
            return Err(rollback_error.unwrap_or(error));
        }
        committed += 1;
    }

    if let Err(error) = finish() {
        let rollback_error = rollback(&files, committed).err();
        return Err(rollback_error.unwrap_or(error));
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

/// Encrypts a portable offline backup blob with a user passphrase (PBKDF2-HMAC-SHA256 + Encrypt-then-MAC).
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
    let key = derive_key(password, &salt, BACKUP_ITER);
    let ct = encrypt_with_key(&key, plaintext).map_err(|e| e.to_string())?;
    let mut out = Vec::with_capacity(BACKUP_MAGIC.len() + BACKUP_SALT_LEN + 4 + ct.len());
    out.extend_from_slice(BACKUP_MAGIC);
    out.extend_from_slice(&salt);
    out.extend_from_slice(&BACKUP_ITER.to_be_bytes());
    out.extend_from_slice(&ct);
    Ok(out)
}

/// Decrypts and authenticates a portable offline backup blob.
pub fn decrypt_backup(password: &str, data: &[u8]) -> Result<Vec<u8>, String> {
    let hdr = BACKUP_MAGIC.len() + BACKUP_SALT_LEN + 4;
    if data.len() < hdr + HEADER_LEN + TAG_LEN
        || data.len() > MAX_BACKUP_BYTES + hdr + HEADER_LEN + TAG_LEN
        || &data[..BACKUP_MAGIC.len()] != BACKUP_MAGIC
    {
        return Err("فایل پشتیبان معتبر نیست یا آسیب دیده است.".into());
    }
    let salt = &data[BACKUP_MAGIC.len()..BACKUP_MAGIC.len() + BACKUP_SALT_LEN];
    let iter = u32::from_be_bytes(data[BACKUP_MAGIC.len() + BACKUP_SALT_LEN..hdr].try_into().unwrap());
    if !(10_000..=1_000_000).contains(&iter) {
        return Err("فایل پشتیبان معتبر نیست یا آسیب دیده است.".into());
    }
    let key = derive_key(password, salt, iter);
    decrypt_with_key(&key, &data[hdr..]).ok_or_else(|| "رمز اشتباه است یا فایل پشتیبان آسیب دیده است.".into())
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
        let key = derive_key("رمز-آزمایشی-۱۲۳۴", b"0123456789abcdef", 1000);
        let msg = b"Persian secret book paragraph \xd8\xb3\xd9\x84\xd8\xa7\xd9\x85";
        let mut ct = encrypt_with_key(&key, msg).unwrap();
        assert!(is_encrypted(&ct));
        assert_ne!(&ct[HEADER_LEN..ct.len() - TAG_LEN], msg);
        assert_eq!(decrypt_with_key(&key, &ct).unwrap(), msg);

        // Flip 1 bit in ciphertext -> must reject
        ct[HEADER_LEN] ^= 1;
        assert!(decrypt_with_key(&key, &ct).is_none());

        // Wrong key -> must reject
        ct[HEADER_LEN] ^= 1;
        let other = derive_key("wrong-password", b"0123456789abcdef", 1000);
        assert!(decrypt_with_key(&other, &ct).is_none());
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
        assert_eq!(decrypt_backup("strong-pass-1234", &blob).unwrap(), payload);
        assert!(decrypt_backup("wrong-pass-1234", &blob).is_err());
        let last = blob.len() - 1;
        blob[last] ^= 1;
        assert!(decrypt_backup("strong-pass-1234", &blob).is_err());
    }
}
