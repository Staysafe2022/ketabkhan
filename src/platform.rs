
use std::path::{Path, PathBuf};

pub use imp::*;

#[cfg(target_os = "macos")]
mod imp {
    use super::*;

    pub fn data_dir() -> PathBuf {
        let home = std::env::var("HOME").map(PathBuf::from).unwrap_or_else(|_| PathBuf::from("/tmp"));
        home.join("Library/Application Support").join(crate::app::APP_NAME)
    }

    pub fn save_dir() -> PathBuf {
        let home = std::env::var("HOME").map(PathBuf::from).unwrap_or_default();
        // (a missing Downloads folder made every export fail with «No such file or directory»)
        let d = home.join("Downloads");
        let _ = std::fs::create_dir_all(&d);
        d
    }

    pub fn awake(reason: &std::ffi::CStr) -> Option<crate::ffi::power::Awake> {
        crate::ffi::power::Awake::new(reason)
    }

    pub fn saved(_path: &Path, _kind: &str) {}

    pub fn reveal(p: &Path) {
        if std::env::var_os("KHANA_NO_REVEAL").is_some() { return; }
        crate::mac::reveal(p)
    }

    pub fn to_m4a(src: &Path, dst: &Path) -> bool {
        std::process::Command::new("/usr/bin/afconvert")
            .args(["-f", "m4af", "-d", "aac", "-b", "64000"])
            .arg(src)
            .arg(dst)
            .output()
            .map(|o| o.status.success())
            .unwrap_or(false)
    }

    pub fn to_wav24k(src: &Path, dst: &Path) -> bool {
        let ok = std::process::Command::new("/usr/bin/afconvert")
            .args(["-f", "WAVE", "-d", "LEI16@24000", "-c", "1"])
            .arg(src)
            .arg(dst)
            .output()
            .map(|o| o.status.success())
            .unwrap_or(false);
        if !ok {
            return false;
        }
        // Cap decoded output (~2.9 hours at 24 kHz 16-bit mono) to prevent small compressed files from OOMing read_wav.
        if std::fs::metadata(dst).map(|m| m.len()).unwrap_or(u64::MAX) > 512 * 1024 * 1024 {
            crate::private_fs::wipe_and_remove(dst);
            return false;
        }
        true
    }

    pub fn farsi_pdf(blocks: &[crate::ffi::typeset::Block], font: &[u8], file: &mut std::fs::File) -> Result<(), String> {
        use std::io::Write;
        let mut pdf = crate::ffi::typeset::farsi_pdf(blocks, font)?;
        let wr = file.write_all(&pdf).and_then(|()| file.sync_all());
        crate::ffi::wipe::vec_u8(&mut pdf);
        wr.map_err(|e| e.to_string())
    }
}

#[cfg(windows)]
mod imp {
    use std::path::{Path, PathBuf};

    pub fn data_dir() -> PathBuf {
        let base = std::env::var_os("LOCALAPPDATA")
            .or_else(|| std::env::var_os("APPDATA"))
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("."));
        base.join(crate::app::APP_NAME)
    }

    pub fn save_dir() -> PathBuf {
        let d = std::env::var_os("USERPROFILE")
            .map(|h| PathBuf::from(h).join("Downloads"))
            .unwrap_or_else(|| PathBuf::from("."));
        let _ = std::fs::create_dir_all(&d);
        d
    }

    pub fn awake(reason: &std::ffi::CStr) -> Option<crate::ffi::power::Awake> {
        crate::ffi::power::Awake::new(reason)
    }

    pub fn saved(_path: &Path, _kind: &str) {}

    pub fn reveal(p: &Path) {
        if std::env::var_os("KHANA_NO_REVEAL").is_some() { return; }
        let Ok(canon) = std::fs::canonicalize(p) else { return };
        if !canon.is_file() {
            return;
        }
        let s = canon.to_string_lossy();
        let display = s.strip_prefix(r"\\?\").unwrap_or(&s);
        if display.chars().any(|c| c.is_control() || matches!(c, ',' | ';' | '"')) {
            return;
        }
        let explorer = std::env::var_os("SystemRoot")
            .map(|r| PathBuf::from(r).join("explorer.exe"))
            .filter(|e| e.is_file())
            .unwrap_or_else(|| PathBuf::from(r"C:\Windows\explorer.exe"));
        let _ = std::process::Command::new(explorer).arg(format!("/select,{display}")).spawn();
    }

    pub fn to_wav24k(src: &Path, dst: &Path) -> bool {
        let Ok((mut a, rate)) = crate::audio::read_wav(src) else { return false };
        let rate = rate as usize;
        if !(4000..=192_000).contains(&rate) {
            crate::ffi::wipe::f32s(&mut a);
            return false;
        }
        let g = crate::audio::gcd(rate, 24000);
        let mut out_a = if rate == 24000 { a } else {
            let r = crate::audio::resample_poly(&a, 24000 / g, rate / g);
            crate::ffi::wipe::f32s(&mut a);
            r
        };
        let mut wav = crate::audio::wav_bytes(&out_a, 24000);
        crate::ffi::wipe::f32s(&mut out_a);
        let ok = std::fs::write(dst, &wav).is_ok();
        crate::ffi::wipe::bytes(&mut wav);
        ok
    }

    pub fn to_m4a(_src: &Path, _dst: &Path) -> bool {
        false
    }

    pub fn farsi_pdf(_blocks: &[crate::ffi::typeset::Block], _font: &[u8], _file: &mut std::fs::File) -> Result<(), String> {
        Err("ساختن PDF ترجمه در ویندوز هنوز ممکن نیست.".into())
    }
}

#[cfg(target_os = "android")]
mod imp {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::{Mutex, OnceLock};

    pub struct Dirs {
        pub data: PathBuf,
        pub save: PathBuf,
        pub web: PathBuf,
        pub models: PathBuf,
        pub ort: PathBuf,
    }

    static DIRS: OnceLock<Dirs> = OnceLock::new();

    pub fn set_dirs(d: Dirs) {
        crate::vocab::set_models_dir(d.models.clone());
        let _ = DIRS.set(d);
    }

    fn dirs() -> &'static Dirs {
        DIRS.get().expect("the app's folders are set at start")
    }

    pub fn data_dir() -> PathBuf {
        dirs().data.clone()
    }

    pub fn save_dir() -> PathBuf {
        let d = dirs().save.clone();
        let _ = std::fs::create_dir_all(&d);
        d
    }

    pub fn web_dir() -> PathBuf {
        dirs().web.clone()
    }

    pub fn ort_library() -> PathBuf {
        dirs().ort.clone()
    }


    static EVENTS: Mutex<Vec<String>> = Mutex::new(Vec::new());
    static RUNNING: AtomicUsize = AtomicUsize::new(0);

    fn event(kind: &str, path: &Path) {
        let p = path.to_string_lossy().replace(['\n', '\r', '\t'], " ");
        EVENTS.lock().unwrap_or_else(|e| e.into_inner()).push(format!("{kind}\t{p}"));
    }

    pub fn take_events() -> String {
        std::mem::take(&mut *EVENTS.lock().unwrap_or_else(|e| e.into_inner())).join("\n")
    }

    pub fn busy() -> bool {
        RUNNING.load(Ordering::SeqCst) > 0
    }

    pub struct Awake(());

    impl Drop for Awake {
        fn drop(&mut self) {
            RUNNING.fetch_sub(1, Ordering::SeqCst);
        }
    }

    pub fn awake(_reason: &std::ffi::CStr) -> Option<Awake> {
        RUNNING.fetch_add(1, Ordering::SeqCst);
        Some(Awake(()))
    }

    pub fn saved(path: &Path, kind: &str) {
        event(kind, path);
    }

    pub fn reveal(p: &Path) {
        event("reveal", p);
    }

    pub fn to_m4a(_src: &Path, _dst: &Path) -> bool {
        false
    }

    pub fn to_wav24k(src: &Path, dst: &Path) -> bool {
        let Ok((mut a, rate)) = crate::audio::read_wav(src) else { return false };
        let rate = rate as usize;
        if !(4000..=192_000).contains(&rate) {
            crate::ffi::wipe::f32s(&mut a);
            return false;
        }
        let g = crate::audio::gcd(rate, 24000);
        let mut out_a = if rate == 24000 { a } else {
            let r = crate::audio::resample_poly(&a, 24000 / g, rate / g);
            crate::ffi::wipe::f32s(&mut a);
            r
        };
        let mut wav = crate::audio::wav_bytes(&out_a, 24000);
        crate::ffi::wipe::f32s(&mut out_a);
        let ok = std::fs::write(dst, &wav).is_ok();
        crate::ffi::wipe::bytes(&mut wav);
        ok
    }

    pub fn farsi_pdf(blocks: &[crate::ffi::typeset::Block], _font: &[u8], file: &mut std::fs::File) -> Result<(), String> {
        use std::io::Write;
        let mut recs = crate::ffi::typeset::records(blocks);
        let wr = file.write_all(&recs).and_then(|()| file.sync_all());
        crate::ffi::wipe::vec_u8(&mut recs);
        wr.map_err(|e| e.to_string())
    }
}
