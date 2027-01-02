//! Windows privacy clipboard helper: copies text without entering Windows Clipboard History
//! (`Win+V`) or Cloud Clipboard sync, and automatically clears it after a short timeout if the
//! user has not copied something else in the meantime.

use std::ffi::c_void;
use std::sync::atomic::{AtomicIsize, AtomicU32, Ordering};
use std::sync::{Condvar, Mutex, OnceLock};
use std::time::{Duration, Instant};

const CF_UNICODETEXT: u32 = 13;
const GMEM_MOVEABLE: u32 = 0x0002;

#[link(name = "user32")]
unsafe extern "system" {
    fn OpenClipboard(hwnd: *mut c_void) -> i32;
    fn CloseClipboard() -> i32;
    fn EmptyClipboard() -> i32;
    fn SetClipboardData(format: u32, mem: *mut c_void) -> *mut c_void;
    fn RegisterClipboardFormatW(name: *const u16) -> u32;
    fn GetClipboardSequenceNumber() -> u32;
}

#[link(name = "kernel32")]
unsafe extern "system" {
    fn GlobalAlloc(flags: u32, bytes: usize) -> *mut c_void;
    fn GlobalLock(mem: *mut c_void) -> *mut c_void;
    fn GlobalUnlock(mem: *mut c_void) -> i32;
    fn GlobalFree(mem: *mut c_void) -> *mut c_void;
}

static OWNER_HWND: AtomicIsize = AtomicIsize::new(0);
static LAST_SEQ: AtomicU32 = AtomicU32::new(0);

/// Registers the app window's HWND as clipboard owner so `EmptyClipboard` + `SetClipboardData`
/// succeed per Win32 specification.
pub fn set_owner(hwnd: isize) {
    OWNER_HWND.store(hwnd, Ordering::SeqCst);
}

fn owner_hwnd() -> *mut c_void {
    OWNER_HWND.load(Ordering::SeqCst) as *mut c_void
}

fn timer() -> &'static (Mutex<(u32, Option<Instant>)>, Condvar) {
    static TIMER: OnceLock<(Mutex<(u32, Option<Instant>)>, Condvar)> = OnceLock::new();
    TIMER.get_or_init(|| {
        let pair = (Mutex::new((0u32, None::<Instant>)), Condvar::new());
        // Spawn a single reusable timer thread instead of one detached thread per copy.
        let _ = std::thread::Builder::new().name("khana-clip-timer".into()).spawn(|| {
            let (mu, cv) = timer();
            let mut g = mu.lock().unwrap_or_else(|e| e.into_inner());
            loop {
                match g.1 {
                    None => {
                        g = cv.wait(g).unwrap_or_else(|e| e.into_inner());
                    }
                    Some(deadline) => {
                        let now = Instant::now();
                        if now >= deadline {
                            let expected_seq = g.0;
                            g.1 = None;
                            drop(g);
                            clear_if_seq(Some(expected_seq));
                            g = mu.lock().unwrap_or_else(|e| e.into_inner());
                        } else {
                            let wait = deadline.saturating_duration_since(now);
                            g = cv.wait_timeout(g, wait).unwrap_or_else(|e| e.into_inner()).0;
                        }
                    }
                }
            }
        });
        pair
    })
}

fn set_bytes(format: u32, data: &[u8]) -> bool {
    if format == 0 {
        return false;
    }
    // SAFETY: allocates a movable Win32 global block of `data.len()` bytes, copies `data` into
    // it while locked, unlocks, and transfers ownership to the clipboard on success (or frees on error).
    unsafe {
        let hmem = GlobalAlloc(GMEM_MOVEABLE, data.len());
        if hmem.is_null() {
            return false;
        }
        let ptr = GlobalLock(hmem) as *mut u8;
        if ptr.is_null() {
            let _ = GlobalFree(hmem);
            return false;
        }
        std::ptr::copy_nonoverlapping(data.as_ptr(), ptr, data.len());
        let _ = GlobalUnlock(hmem);
        if SetClipboardData(format, hmem).is_null() {
            let _ = GlobalFree(hmem);
            return false;
        }
        true
    }
}

fn register_format(name: &str) -> u32 {
    let wide: Vec<u16> = name.encode_utf16().chain(std::iter::once(0)).collect();
    // SAFETY: `wide` is a valid NUL-terminated UTF-16 string alive for the duration of the call.
    unsafe { RegisterClipboardFormatW(wide.as_ptr()) }
}

fn open_clipboard_retry() -> bool {
    for i in 0..8 {
        // SAFETY: acquires the clipboard with the app's HWND; callers pair success with CloseClipboard.
        if unsafe { OpenClipboard(owner_hwnd()) != 0 } {
            return true;
        }
        if i + 1 < 8 {
            std::thread::sleep(Duration::from_millis(10));
        }
    }
    false
}

/// Copies `text` to the Windows clipboard, excluded from Clipboard History and Cloud Clipboard,
/// and clears it automatically after `clear_secs` if still unchanged. Returns `true` on success.
pub fn copy_transient(text: &str, clear_secs: u64) -> bool {
    let mut utf16: Vec<u16> = text.encode_utf16().chain(std::iter::once(0)).collect();
    let mut bytes = Vec::with_capacity(utf16.len() * 2);
    for &u in &utf16 {
        bytes.extend_from_slice(&u.to_le_bytes());
    }
    // Wipe temporary UTF-16 slice right after converting to LE bytes.
    for u in &mut utf16 {
        // SAFETY: valid mutable reference to owned Vec element.
        unsafe { std::ptr::write_volatile(u, 0) };
    }
    drop(utf16);

    let fmt_exclude = register_format("ExcludeClipboardContentFromMonitorProcessing");
    let fmt_history = register_format("CanIncludeInClipboardHistory");
    let fmt_cloud = register_format("CanUploadToCloudClipboard");
    let zero = 0u32.to_le_bytes();

    if !open_clipboard_retry() {
        crate::ffi::wipe::vec_u8(&mut bytes);
        return false;
    }
    let emptied = unsafe { EmptyClipboard() != 0 };
    let ok = emptied && set_bytes(CF_UNICODETEXT, &bytes);
    if ok {
        let _ = set_bytes(fmt_exclude, &zero);
        let _ = set_bytes(fmt_history, &zero);
        let _ = set_bytes(fmt_cloud, &zero);
    }
    crate::ffi::wipe::vec_u8(&mut bytes);
    // Read the sequence number before releasing the clipboard so a concurrent clipboard writer
    // cannot advance it between CloseClipboard and GetClipboardSequenceNumber.
    let seq = unsafe {
        let s = GetClipboardSequenceNumber();
        let _ = CloseClipboard();
        s
    };
    if ok && seq != 0 {
        LAST_SEQ.store(seq, Ordering::SeqCst);
        if clear_secs > 0 {
            let (mu, cv) = timer();
            let mut g = mu.lock().unwrap_or_else(|e| e.into_inner());
            g.0 = seq;
            g.1 = Some(Instant::now() + Duration::from_secs(clear_secs));
            cv.notify_all();
        }
    }
    ok
}

fn clear_if_seq(expected: Option<u32>) {
    let want = LAST_SEQ.load(Ordering::SeqCst);
    if want == 0 || expected.is_some_and(|e| e != want) {
        return;
    }
    // SAFETY: Pure query of the current clipboard sequence number.
    let cur = unsafe { GetClipboardSequenceNumber() };
    if cur != want {
        let _ = LAST_SEQ.compare_exchange(want, 0, Ordering::SeqCst, Ordering::SeqCst);
        return;
    }
    let opened = if open_clipboard_retry() {
        // SAFETY: clipboard is open via `open_clipboard_retry`; CloseClipboard always pairs it.
        unsafe {
            if GetClipboardSequenceNumber() == want {
                let _ = EmptyClipboard();
            }
            let _ = CloseClipboard();
        }
        true
    } else {
        false
    };
    if opened {
        let _ = LAST_SEQ.compare_exchange(want, 0, Ordering::SeqCst, Ordering::SeqCst);
    }
}

/// Clears the Windows clipboard immediately if it still holds Ketab Khan's last transient copy.
pub fn clear_transient() {
    clear_if_seq(None);
}
