//! Hy-MT3 (a translation model) through llama.cpp's core: a library of its own (native/llm_shim.cpp, tools/build_llm.sh), opened
//! when a book is first translated. A build without the library or the model simply has no such translator.

use std::path::{Path, PathBuf};

#[cfg(not(windows))]
mod lib {
    use super::super::buffer_text;
    use std::ffi::{c_char, c_int, c_void, CStr, CString};
    use std::path::Path;
    use std::ptr::NonNull;
    use std::sync::OnceLock;

    type New = unsafe extern "C" fn(*const c_char, i64, i64, c_int, c_int, *mut c_char, c_int) -> *mut c_void;

    struct Api {
        new: New,
        free: unsafe extern "C" fn(*mut c_void),
        ask: unsafe extern "C" fn(*mut c_void, *const c_char, c_int) -> *mut c_char,
        free_str: unsafe extern "C" fn(*mut c_char),
    }

    /// Android: by its name, out of the app itself. A processor from about 2018 on has the dot-product instructions, on which the
    /// faster library depends; it would stop the app on an older one.
    #[cfg(target_os = "android")]
    fn names() -> Vec<String> {
        const FP16: libc::c_ulong = 1 << 10;
        const DOT: libc::c_ulong = 1 << 20;
        // SAFETY: getauxval only reads what the system gave the process at its start.
        let has = unsafe { libc::getauxval(libc::AT_HWCAP) };
        let mut v = vec!["libkhana_llm_base.so".to_string()];
        if has & FP16 != 0 && has & DOT != 0 {
            v.insert(0, "libkhana_llm_dot.so".to_string());
        }
        v
    }

    #[cfg(not(target_os = "android"))]
    fn names() -> Vec<String> {
        let mut v = Vec::new();
        if let Some(c) = std::env::current_exe().unwrap_or_default().parent().and_then(|p| p.parent()) {
            v.push(c.join("Frameworks/libkhana_llm.dylib"));
        }
        v.push(crate::vocab::dev_root().join("vendor/lib/libkhana_llm.dylib"));
        v.into_iter().filter(|p| p.is_file()).map(|p| p.to_string_lossy().into_owned()).collect()
    }

    fn api() -> Option<&'static Api> {
        static A: OnceLock<Option<Api>> = OnceLock::new();
        A.get_or_init(|| names().iter().find_map(|n| open(n))).as_ref()
    }

    fn open(name: &str) -> Option<Api> {
        let name = CString::new(name).ok()?;
        // SAFETY: the library is the app's own; it is never closed, so its functions stay valid. Each symbol is checked for null and
        // has the type native/llm_shim.cpp gives it.
        unsafe {
            let h = libc::dlopen(name.as_ptr(), libc::RTLD_NOW | libc::RTLD_LOCAL);
            if h.is_null() {
                return None;
            }
            let sym = |n: &CStr| Some(libc::dlsym(h, n.as_ptr())).filter(|p| !p.is_null());
            Some(Api {
                new: std::mem::transmute::<*mut c_void, New>(sym(c"khana_llm_new")?),
                free: std::mem::transmute::<*mut c_void, unsafe extern "C" fn(*mut c_void)>(sym(c"khana_llm_free")?),
                ask: std::mem::transmute::<*mut c_void, unsafe extern "C" fn(*mut c_void, *const c_char, c_int) -> *mut c_char>(sym(c"khana_llm_ask")?),
                free_str: std::mem::transmute::<*mut c_void, unsafe extern "C" fn(*mut c_char)>(sym(c"khana_llm_free_str")?),
            })
        }
    }

    pub fn available() -> bool {
        api().is_some()
    }

    /// A loaded model; one request at a time.
    pub struct Llm(NonNull<c_void>, &'static Api);

    // SAFETY: the model is used by one thread at a time (&mut self).
    unsafe impl Send for Llm {}

    impl Llm {
        pub fn load(dir: &Path, threads: usize, lean: bool) -> Result<Llm, String> {
            let (file, from, len) = super::place(dir).ok_or("the model is not here")?;
            let api = api().ok_or("the translation engine is not in this build")?;
            let path = CString::new(file.to_string_lossy().as_bytes()).map_err(|_| "model file name".to_string())?;
            let mut err = [0 as c_char; 512];
            // SAFETY: `path` lives through the call; `err` is 512 bytes, the length passed.
            let h = unsafe { (api.new)(path.as_ptr(), from as i64, len as i64, threads.clamp(1, 16) as c_int, lean as c_int, err.as_mut_ptr(), 512) };
            NonNull::new(h).map(|h| Llm(h, api)).ok_or_else(|| buffer_text(&err))
        }

        /// The model's answer, of at most `max_new` pieces of words.
        pub fn ask(&mut self, text: &str, max_new: usize) -> Option<String> {
            let text = CString::new(text).ok()?;
            // SAFETY: self.0 is a loaded model; the text lives through the call.
            let r = NonNull::new(unsafe { (self.1.ask)(self.0.as_ptr(), text.as_ptr(), max_new.clamp(1, 1500) as c_int) })?;
            // SAFETY: the shim returns a NUL-terminated malloc'd string; it is copied, then freed once.
            let out = unsafe { CStr::from_ptr(r.as_ptr()) }.to_string_lossy().into_owned();
            unsafe { (self.1.free_str)(r.as_ptr()) };
            Some(out)
        }
    }

    impl Drop for Llm {
        fn drop(&mut self) {
            // SAFETY: owned only by this value, freed exactly once.
            unsafe { (self.1.free)(self.0.as_ptr()) }
        }
    }
}

#[cfg(windows)]
mod lib {
    use std::path::Path;
    pub struct Llm;
    pub fn available() -> bool {
        false
    }
    impl Llm {
        pub fn load(_: &Path, _: usize, _: bool) -> Result<Llm, String> {
            Err("not on Windows yet".into())
        }
        pub fn ask(&mut self, _: &str, _: usize) -> Option<String> {
            None
        }
    }
}

pub use lib::Llm;

/// Whether `dir` holds this kind of model and the app can run it
pub fn usable(dir: &Path) -> bool {
    place(dir).is_some() && lib::available()
}

/// Where the model of `dir` is: the file, and the part of it (0, 0: all of it). On Android the shell leaves it inside the installed
/// app and writes the app's file, the beginning and the length in `model.gguf.at` (Assets.kt).
fn place(dir: &Path) -> Option<(PathBuf, u64, u64)> {
    let whole = dir.join("model.gguf");
    if whole.is_file() {
        return Some((whole, 0, 0));
    }
    let at = std::fs::read_to_string(dir.join("model.gguf.at")).ok()?;
    let mut l = at.lines();
    let (file, from, len) = (PathBuf::from(l.next()?), l.next()?.parse::<u64>().ok()?, l.next()?.parse::<u64>().ok()?);
    let size = std::fs::metadata(&file).ok()?.len();
    (len > 0 && from.checked_add(len).is_some_and(|end| end <= size)).then_some((file, from, len))
}
