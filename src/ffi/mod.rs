//! Every call into C, C++ and Objective-C code lives here, behind small safe Rust types. The rest
//! of the program is plain safe Rust: lib.rs denies `unsafe` everywhere else, so a new unsafe line
//! anywhere outside this folder does not compile.
//!
//! What is still native, and why (none of it can reach the network):
//! - LAME, the MP3 encoder (vendor/lame);
//! - CTranslate2 (on the Mac: dictation, and an older translator a reader may add) through native/ct2_shim.cpp, llama.cpp's core (the Hy-MT3 translator) through
//!   native/llm_shim.cpp, and ONNX Runtime (the voice, OCR);
//! - Apple system frameworks on macOS (Vision, CoreText, WebKit content rules, MediaPlayer, XPC, IOKit) are called directly from Rust (`objc2`, `block2`, `dispatch2`, and C ABI `extern "C"` bindings) — zero C or Objective-C shims.
//!   (PDFs are read by pdf.js in the window's sandboxed frame, not here.)
//! - On Android: the Kotlin shell's calls into the app (jni.rs, byte arrays in and out only); there
//!   Apple's frameworks are not used (platform.rs says what the shell does instead).
//!
//! Rules kept in this folder: each `unsafe` block has a SAFETY note; every pointer a library hands
//! back is checked for null, copied into Rust memory and freed with that library's own free; every
//! handle is owned by one Rust value that frees it exactly once (Drop). `wipe` overwrites a book's text and pictures before their
//! memory is given back.

#[cfg(target_os = "macos")]
pub mod ct2;
#[cfg(not(target_os = "macos"))]
#[path = "ct2_stub.rs"]
pub mod ct2;
#[cfg(target_os = "android")]
pub mod jni;
#[cfg(not(windows))]
pub mod lame;
#[cfg(windows)]
#[path = "lame_stub.rs"]
pub mod lame;
pub mod llm;
#[cfg(target_os = "macos")]
pub mod network_guard;
#[cfg(target_os = "macos")]
pub mod nowplaying;
#[cfg(target_os = "macos")]
pub mod ocr_xpc;
pub mod onnx;
#[cfg(target_os = "macos")]
pub mod power;
#[cfg(windows)]
#[path = "power_win.rs"]
pub mod power;
pub mod typeset;
#[cfg(target_os = "macos")]
pub mod vision;
#[cfg(not(windows))]
pub mod vosk;
#[cfg(windows)]
pub mod winclip;
#[cfg(windows)]
pub mod winmenu;
pub mod wipe;

/// Text from a fixed C buffer the native side filled in (stops at the first NUL, or the buffer's
/// end if there is none), read without trusting the native side to terminate it.
fn buffer_text(buf: &[std::ffi::c_char]) -> String {
    let bytes: Vec<u8> = buf.iter().take_while(|c| **c != 0).map(|c| *c as u8).collect();
    String::from_utf8_lossy(&bytes).into_owned()
}

/// Lowers the whole app's scheduling priority (as `nice 10`), so speech, OCR and translation never
/// make the window or sound playback stutter.
#[cfg(not(windows))]
pub fn lower_priority() {
    // SAFETY: setpriority only reads its three integer arguments.
    unsafe {
        libc::setpriority(libc::PRIO_PROCESS, 0, 10);
    }
}

/// (Windows: the threads that make speech keep their normal priority.)
#[cfg(windows)]
pub fn lower_priority() {}

/// Restricts Windows dynamic library loading to the app's own folder and System32, preventing CWD/PATH DLL hijacking.
#[cfg(windows)]
pub fn harden_dll_search() {
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn SetDefaultDllDirectories(flags: u32) -> i32;
    }
    // LOAD_LIBRARY_SEARCH_APPLICATION_DIR (0x200) | LOAD_LIBRARY_SEARCH_SYSTEM32 (0x800)
    const APP_AND_SYSTEM32: u32 = 0x0200 | 0x0800;
    // SAFETY: SetDefaultDllDirectories takes a plain bitmask constant and has no pointer arguments.
    unsafe {
        SetDefaultDllDirectories(APP_AND_SYSTEM32);
    }
}

#[cfg(not(windows))]
pub fn harden_dll_search() {}

/// Prompts the Android bionic allocator (Scudo `M_PURGE_ALL`, falling back to `M_PURGE` for
/// GrapheneOS `hardened_malloc`, which returns 0 for `M_PURGE_ALL`) to return freed pages to the OS
/// immediately after locking, closing a book, or receiving `onTrimMemory`.
#[cfg(target_os = "android")]
pub fn purge_allocator() {
    const M_PURGE: libc::c_int = -101;
    const M_PURGE_ALL: libc::c_int = -104;
    unsafe extern "C" {
        fn mallopt(param: libc::c_int, value: libc::c_int) -> libc::c_int;
    }
    // SAFETY: `mallopt(M_PURGE_ALL | M_PURGE, 0)` are process-wide allocator hints in Android bionic
    // with no pointer arguments.
    unsafe {
        if mallopt(M_PURGE_ALL, 0) == 0 {
            let _ = mallopt(M_PURGE, 0);
        }
    }
}

#[cfg(not(target_os = "android"))]
pub fn purge_allocator() {}
