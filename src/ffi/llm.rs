//! Hy-MT3 (a translation model) through llama.cpp's core: a library of its own (native/llm_shim.cpp, tools/build_llm.sh), opened
//! when a book is first translated. A build without the library or the model simply has no such translator.

use std::path::{Path, PathBuf};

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

    /// Windows: beside the program. The faster one needs a processor with AVX2 (since about 2013); it would stop the app on an older one.
    #[cfg(windows)]
    fn names() -> Vec<String> {
        #[cfg(target_arch = "x86_64")]
        let new = std::is_x86_feature_detected!("avx2")
            && std::is_x86_feature_detected!("fma")
            && std::is_x86_feature_detected!("f16c")
            && std::is_x86_feature_detected!("bmi1")
            && std::is_x86_feature_detected!("bmi2")
            && std::is_x86_feature_detected!("lzcnt");
        #[cfg(not(target_arch = "x86_64"))]
        let new = false;
        let exe = std::env::current_exe().unwrap_or_default();
        let mut dirs = vec![exe.parent().map(Path::to_path_buf).unwrap_or_default()];
        if exe.ancestors().any(|a| a.file_name().is_some_and(|n| n == "target")) {
            dirs.push(crate::vocab::dev_root().join("target/llm/windows"));
        }
        let kinds: &[&str] = if new { &["avx2", "base"] } else { &["base"] };
        let all = dirs.iter().flat_map(|d| kinds.iter().map(move |k| d.join(format!("khana_llm_{k}.dll"))));
        all.filter(|p| p.is_absolute() && p.is_file()).map(|p| p.to_string_lossy().into_owned()).collect()
    }

    #[cfg(not(any(target_os = "android", windows)))]
    fn names() -> Vec<String> {
        let exe = std::env::current_exe().unwrap_or_default();
        let mut v = Vec::new();
        if let Some(c) = exe.parent().and_then(|p| p.parent()) {
            v.push(c.join("Frameworks/libkhana_llm.dylib"));
        }
        if exe.ancestors().any(|a| a.file_name().is_some_and(|n| n == "target")) {
            v.push(crate::vocab::dev_root().join("vendor/lib/libkhana_llm.dylib"));
        }
        v.into_iter().filter(|p| p.is_file()).map(|p| p.to_string_lossy().into_owned()).collect()
    }

    fn api() -> Option<&'static Api> {
        static A: OnceLock<Option<Api>> = OnceLock::new();
        A.get_or_init(|| names().iter().find_map(|n| open(n))).as_ref()
    }

    /// The library, which is never closed again
    #[cfg(not(windows))]
    fn library(name: &str) -> Option<*mut c_void> {
        let name = CString::new(name).ok()?;
        // SAFETY: the library is the app's own; the name lives through the call.
        Some(unsafe { libc::dlopen(name.as_ptr(), libc::RTLD_NOW | libc::RTLD_LOCAL) }).filter(|h| !h.is_null())
    }
    #[cfg(not(windows))]
    fn symbol(h: *mut c_void, name: &CStr) -> Option<*mut c_void> {
        // SAFETY: `h` is an open library.
        Some(unsafe { libc::dlsym(h, name.as_ptr()) }).filter(|p| !p.is_null())
    }

    #[cfg(windows)]
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn LoadLibraryExW(name: *const u16, file: *mut c_void, flags: u32) -> *mut c_void;
        fn GetProcAddress(library: *mut c_void, name: *const c_char) -> *mut c_void;
        fn FreeLibrary(library: *mut c_void) -> i32;
    }
    #[cfg(windows)]
    fn close_library(h: *mut c_void) {
        // SAFETY: `h` is an open handle returned by `LoadLibraryExW`.
        unsafe { let _ = FreeLibrary(h); }
    }
    #[cfg(not(windows))]
    fn close_library(h: *mut c_void) {
        // SAFETY: `h` is an open handle returned by `dlopen`.
        unsafe { let _ = libc::dlclose(h); }
    }
    #[cfg(windows)]
    fn library(name: &str) -> Option<*mut c_void> {
        let wide: Vec<u16> = name.encode_utf16().chain([0]).collect();
        // (what it needs itself comes from its own folder or System32, never from the current directory or PATH)
        const OWN_FOLDER_AND_SYSTEM: u32 = 0x100 | 0x800;
        // SAFETY: a whole path to the app's own library, ending in 0, that lives through the call.
        Some(unsafe { LoadLibraryExW(wide.as_ptr(), std::ptr::null_mut(), OWN_FOLDER_AND_SYSTEM) }).filter(|h| !h.is_null())
    }
    #[cfg(windows)]
    fn symbol(h: *mut c_void, name: &CStr) -> Option<*mut c_void> {
        // SAFETY: `h` is an open library.
        Some(unsafe { GetProcAddress(h, name.as_ptr()) }).filter(|p| !p.is_null())
    }

    fn open(name: &str) -> Option<Api> {
        let h = library(name)?;
        let sym = |n: &CStr| symbol(h, n);
        let (Some(p_new), Some(p_free), Some(p_ask), Some(p_free_str)) = (
            sym(c"khana_llm_new"),
            sym(c"khana_llm_free"),
            sym(c"khana_llm_ask"),
            sym(c"khana_llm_free_str"),
        ) else {
            close_library(h);
            return None;
        };
        // SAFETY: the library is the app's own and stays open, so its functions stay valid. Each symbol is non-null and has the
        // type native/llm_shim.cpp gives it.
        unsafe {
            Some(Api {
                new: std::mem::transmute::<*mut c_void, New>(p_new),
                free: std::mem::transmute::<*mut c_void, unsafe extern "C" fn(*mut c_void)>(p_free),
                ask: std::mem::transmute::<*mut c_void, unsafe extern "C" fn(*mut c_void, *const c_char, c_int) -> *mut c_char>(p_ask),
                free_str: std::mem::transmute::<*mut c_void, unsafe extern "C" fn(*mut c_char)>(p_free_str),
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
            let from_i64 = i64::try_from(from).map_err(|_| "model offset out of range")?;
            let len_i64 = i64::try_from(len).map_err(|_| "model length out of range")?;
            // SAFETY: `path` lives through the call; `err` is 512 bytes, the length passed.
            let h = unsafe { (api.new)(path.as_ptr(), from_i64, len_i64, threads.clamp(1, 16) as c_int, lean as c_int, err.as_mut_ptr(), 512) };
            NonNull::new(h).map(|h| Llm(h, api)).ok_or_else(|| buffer_text(&err))
        }

        /// The model's answer, of at most `max_new` pieces of words.
        pub fn ask(&mut self, text: &str, max_new: usize) -> Option<String> {
            let text = CString::new(text).ok()?;
            // SAFETY: self.0 is a loaded model; the text lives through the call.
            let r = NonNull::new(unsafe { (self.1.ask)(self.0.as_ptr(), text.as_ptr(), max_new.clamp(1, 1500) as c_int) });
            let mut tb = text.into_bytes_with_nul();
            crate::ffi::wipe::bytes(&mut tb);
            let r = r?;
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
    #[cfg(any(target_os = "android", test))]
    {
        let at = std::fs::read_to_string(dir.join("model.gguf.at")).ok()?;
        let mut l = at.lines();
        let (file, from, len) = (PathBuf::from(l.next()?), l.next()?.parse::<u64>().ok()?, l.next()?.parse::<u64>().ok()?);
        let size = std::fs::metadata(&file).ok()?.len();
        (len > 0 && from.checked_add(len).is_some_and(|end| end <= size)).then_some((file, from, len))
    }
    #[cfg(not(any(target_os = "android", test)))]
    None
}
