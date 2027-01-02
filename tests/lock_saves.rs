//! App Lock is switched on and off while the app saves: nothing may be left that nobody can read, or readable under the lock.
use khana::{lock::Lock, vault};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

const PW: &str = "test-only-123";

#[test]
fn a_save_at_the_moment_the_lock_is_switched_is_neither_lost_nor_left_open() {
    let home = std::env::temp_dir().join(format!("khana-lock-saves-{}", std::process::id()));
    std::fs::create_dir_all(home.join("edits")).unwrap();
    // (the lock wipes the copies of recent books: in this folder, not in the reader's own)
    unsafe { std::env::set_var("HOME", &home); std::env::set_var("KHANA_LIBRARY_DIR", &home); std::env::set_var("KHANA_DATA_DIR", &home); }
    assert!(khana::app::data_dir().starts_with(&home), "the test would touch the reader's own data: {:?}", khana::app::data_dir());
    let (file, lock) = (home.join("edits").join("misread.json"), Lock::new(home.join("lock.json"), 1));
    let (stop, saved) = (AtomicBool::new(false), AtomicU64::new(0));
    vault::write_bytes(&file, b"0").unwrap();
    std::thread::scope(|s| {
        s.spawn(|| {
            let mut n = 0u64;
            while !stop.load(Ordering::SeqCst) {
                assert!(vault::read_bytes(&file).is_ok(), "save {n} cannot be read");
                n += 1;
                vault::write_bytes(&file, n.to_string().as_bytes()).unwrap();
                saved.store(n, Ordering::SeqCst);
            }
        });
        let ran = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            for turn in 0..4 {
                lock.set_password(PW, None, 1).unwrap_or_else(|e| panic!("on, turn {turn}: {e:?}"));
                std::thread::sleep(std::time::Duration::from_millis(3));
                assert!(vault::is_encrypted(&std::fs::read(&file).unwrap()), "readable under the lock, turn {turn}");
                lock.disable(PW, 1).unwrap_or_else(|e| panic!("off, turn {turn}: {e:?}"));
                std::thread::sleep(std::time::Duration::from_millis(3));
                assert!(!vault::is_encrypted(&std::fs::read(&file).unwrap()), "locked for ever, turn {turn}");
            }
        }));
        stop.store(true, Ordering::SeqCst);
        if let Err(e) = ran { std::panic::resume_unwind(e); }
    });
    assert_eq!(vault::read_bytes(&file).unwrap(), saved.load(Ordering::SeqCst).to_string().as_bytes(), "the last save is lost");

    // a shut lock: what comes late is refused, not written open; the right password opens all of it again
    lock.set_password(PW, None, 1).unwrap();
    lock.lock_now();
    let before = std::fs::read(&file).unwrap();
    assert!(vault::write_bytes(&file, b"late").is_err() && vault::write_bytes(&home.join("edits").join("new.json"), b"late").is_err());
    assert!(std::fs::read(&file).unwrap() == before && !home.join("edits").join("new.json").exists());
    assert!(lock.unlock("wrong-password", 1).is_err() && vault::read_bytes(&file).is_err());
    lock.unlock(PW, 1000).unwrap();
    assert_eq!(vault::read_bytes(&file).unwrap(), saved.load(Ordering::SeqCst).to_string().as_bytes());

    // a file left behind by an older version, locked with a key that is gone: laid aside whole, and the lock works again
    std::fs::remove_file(home.join("lock.json")).unwrap();
    let left = std::fs::read(&file).unwrap();
    let lock = Lock::new(home.join("lock.json"), 1);
    vault::clear_key();
    assert!(!file.exists() && std::fs::read(home.join("edits").join("misread.json.unreadable")).unwrap() == left);
    vault::write_bytes(&file, b"new").unwrap();
    lock.set_password(PW, None, 1).unwrap();
    lock.disable(PW, 1).unwrap();
    assert_eq!(std::fs::read(&file).unwrap(), b"new");
    let _ = std::fs::remove_dir_all(&home);
}
