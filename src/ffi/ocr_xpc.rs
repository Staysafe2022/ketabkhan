//! Pure-Rust sandboxed macOS XPC OCR client and server bridge.
//!
//! When running inside `Ketab Khan.app`, OCR runs inside `Contents/XPCServices/local.khana.reader.rust.ocr.xpc`
//! under a zero-entitlement macOS App Sandbox (no network, no files, no microphone). If a hostile image
//! crashes the OCR worker, the main app stays alive and launchd spawns a clean worker on the next page.

use crate::ocr::{Line, Trace};
use block2::RcBlock;
use std::ffi::{c_char, c_void, CStr, CString};
use std::path::PathBuf;
use std::ptr::{self, NonNull};
use std::sync::{Mutex, OnceLock};

const SERVICE_NAME: &CStr = c"local.khana.reader.rust.ocr";
const KEY_GRAY: &CStr = c"gray";
const KEY_W: &CStr = c"w";
const KEY_H: &CStr = c"h";
const KEY_JSON: &CStr = c"json";
const MAX_DIM: u64 = 20_000;
const MAX_PIXELS: usize = 16 * 1024 * 1024;

type XpcObject = *mut c_void;
type XpcType = *const c_void;

unsafe extern "C" {
    static _xpc_type_dictionary: c_void;
    static _xpc_type_error: c_void;
    static _xpc_error_connection_invalid: c_void;

    fn xpc_connection_create(name: *const c_char, targetq: *mut c_void) -> XpcObject;
    fn xpc_connection_set_event_handler(conn: XpcObject, handler: &block2::DynBlock<dyn Fn(XpcObject)>);
    fn xpc_connection_resume(conn: XpcObject);
    fn xpc_connection_cancel(conn: XpcObject);
    fn xpc_connection_send_message(conn: XpcObject, message: XpcObject);
    fn xpc_connection_send_message_with_reply_sync(conn: XpcObject, message: XpcObject) -> XpcObject;

    fn xpc_dictionary_create(keys: *const *const c_char, values: *const XpcObject, count: usize) -> XpcObject;
    fn xpc_dictionary_create_reply(original: XpcObject) -> XpcObject;
    fn xpc_dictionary_set_data(xdict: XpcObject, key: *const c_char, bytes: *const u8, length: usize);
    fn xpc_dictionary_get_data(xdict: XpcObject, key: *const c_char, length: *mut usize) -> *const u8;
    fn xpc_dictionary_set_uint64(xdict: XpcObject, key: *const c_char, value: u64);
    fn xpc_dictionary_get_uint64(xdict: XpcObject, key: *const c_char) -> u64;
    fn xpc_dictionary_set_string(xdict: XpcObject, key: *const c_char, value: *const c_char);
    fn xpc_dictionary_get_string(xdict: XpcObject, key: *const c_char) -> *const c_char;

    fn xpc_get_type(object: XpcObject) -> XpcType;
    fn xpc_release(object: XpcObject);
    fn xpc_main(handler: extern "C" fn(XpcObject)) -> !;
}

/// Owned `xpc_object_t` released once via `xpc_release`.
struct XpcObj(NonNull<c_void>);

// SAFETY: XPC connections and dictionaries are thread-safe to transfer when synchronized via `XPC_CONN`.
unsafe impl Send for XpcObj {}

impl XpcObj {
    fn new(p: XpcObject) -> Option<Self> {
        NonNull::new(p).map(Self)
    }
    fn as_ptr(&self) -> XpcObject {
        self.0.as_ptr()
    }
}

impl Drop for XpcObj {
    fn drop(&mut self) {
        // SAFETY: `self.0` was returned by a Create/Copy XPC function.
        unsafe { xpc_release(self.0.as_ptr()) };
    }
}

static XPC_CONN: Mutex<Option<XpcObj>> = Mutex::new(None);

fn conn_locked(slot: &mut Option<XpcObj>) -> Option<XpcObject> {
    if let Some(c) = slot.as_ref() {
        return Some(c.as_ptr());
    }
    // SAFETY: `SERVICE_NAME` is a valid static NUL-terminated C string.
    let c = XpcObj::new(unsafe { xpc_connection_create(SERVICE_NAME.as_ptr(), ptr::null_mut()) })?;
    let raw_addr = c.as_ptr() as usize;
    let handler = RcBlock::new(move |event: XpcObject| {
        // SAFETY: `event` is a valid XPC object delivered by libxpc; `_xpc_type_error` and
        // `_xpc_error_connection_invalid` are libxpc global sentinel addresses.
        let is_invalid = unsafe {
            !event.is_null()
                && xpc_get_type(event) == ptr::addr_of!(_xpc_type_error)
                && event.cast_const() == ptr::addr_of!(_xpc_error_connection_invalid)
        };
        if is_invalid {
            let mut g = XPC_CONN.lock().unwrap_or_else(|e| e.into_inner());
            if g.as_ref().is_some_and(|cur| cur.as_ptr() as usize == raw_addr) {
                g.take();
            }
        }
    });
    // SAFETY: `c` is a live XPC connection; libxpc copies `handler`.
    unsafe {
        xpc_connection_set_event_handler(c.as_ptr(), &handler);
        xpc_connection_resume(c.as_ptr());
    }
    let ptr = c.as_ptr();
    *slot = Some(c);
    Some(ptr)
}

fn reset_conn_locked(slot: &mut Option<XpcObj>) {
    if let Some(c) = slot.take() {
        // SAFETY: cancelling an active XPC connection before `c` drops and calls `xpc_release`.
        unsafe { xpc_connection_cancel(c.as_ptr()) };
    }
}

/// Returns true when the isolated OCR XPC service bundle is present beside this app binary.
pub fn available() -> bool {
    static AVAIL: OnceLock<bool> = OnceLock::new();
    *AVAIL.get_or_init(|| {
        #[cfg(debug_assertions)]
        if std::env::var("KHANA_OCR_INPROC").is_ok() {
            return false;
        }
        let exe = std::env::current_exe().unwrap_or_default();
        exe.parent()
            .and_then(|p| p.parent())
            .map(|c| c.join("XPCServices/local.khana.reader.rust.ocr.xpc"))
            .is_some_and(|p| p.is_dir())
    })
}

/// Finds the parent `Ketab Khan.app/Contents` directory when running as the XPC service executable.
pub fn parent_app_contents() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    // .../Ketab Khan.app/Contents/XPCServices/local.khana.reader.rust.ocr.xpc/Contents/MacOS/khana-ocr
    let contents = exe.parent()?.parent()?.parent()?.parent()?.parent()?;
    contents.join("Resources/models").is_dir().then(|| contents.to_path_buf())
}

#[derive(serde::Serialize, serde::Deserialize)]
struct WireLine {
    t: String,
    x0: f64,
    x1: f64,
    top: f64,
    bot: f64,
}

#[derive(serde::Serialize, serde::Deserialize)]
struct WireResult {
    paragraphs: Vec<String>,
    positions: Vec<WireLine>,
    whole: Vec<String>,
    whole_positions: Vec<WireLine>,
}

impl From<&Line> for WireLine {
    fn from(l: &Line) -> Self {
        Self { t: l.t.clone(), x0: l.x0, x1: l.x1, top: l.top, bot: l.bot }
    }
}

impl From<WireLine> for Line {
    fn from(l: WireLine) -> Self {
        Self { t: l.t, x0: l.x0, x1: l.x1, top: l.top, bot: l.bot }
    }
}

/// Serializes an OCR run for transfer over XPC (used by the XPC service process).
pub fn run_and_serialize(gray: &[u8], w: usize, h: usize) -> String {
    let mut tr = Trace::default();
    let paragraphs = crate::ocr::ocr_gray_traced(gray, w, h, &mut tr);
    let wire = WireResult {
        paragraphs,
        positions: tr.positions.iter().map(WireLine::from).collect(),
        whole: tr.whole,
        whole_positions: tr.whole_positions.iter().map(WireLine::from).collect(),
    };
    serde_json::to_string(&wire).unwrap_or_default()
}

/// Calls the sandboxed XPC OCR service and populates `tr`. Returns empty `Vec` if the worker fails or crashes.
pub fn recognize_traced(gray: &[u8], w: usize, h: usize, tr: &mut Trace) -> Vec<String> {
    if w == 0
        || h == 0
        || (w as u64) > MAX_DIM
        || (h as u64) > MAX_DIM
        || w.checked_mul(h) != Some(gray.len())
        || gray.len() > MAX_PIXELS
    {
        return Vec::new();
    }

    let mut json = {
        let mut slot = XPC_CONN.lock().unwrap_or_else(|e| e.into_inner());
        let Some(conn) = conn_locked(&mut slot) else {
            return Vec::new();
        };
        // SAFETY: creates an XPC dictionary, copies `gray` into it, and performs a sync XPC round-trip.
        let Some(req) = XpcObj::new(unsafe { xpc_dictionary_create(ptr::null(), ptr::null(), 0) }) else {
            return Vec::new();
        };
        unsafe {
            xpc_dictionary_set_data(req.as_ptr(), KEY_GRAY.as_ptr(), gray.as_ptr(), gray.len());
            xpc_dictionary_set_uint64(req.as_ptr(), KEY_W.as_ptr(), w as u64);
            xpc_dictionary_set_uint64(req.as_ptr(), KEY_H.as_ptr(), h as u64);
        }
        let reply = XpcObj::new(unsafe { xpc_connection_send_message_with_reply_sync(conn, req.as_ptr()) });
        let Some(reply) = reply else {
            reset_conn_locked(&mut slot);
            return Vec::new();
        };
        // SAFETY: `reply` is a valid non-null XPC object; compare its type against `_xpc_type_error`.
        if unsafe { xpc_get_type(reply.as_ptr()) == ptr::addr_of!(_xpc_type_error) } {
            reset_conn_locked(&mut slot);
            return Vec::new();
        }
        // SAFETY: `json_ptr` is owned by `reply` and remains valid until `reply` drops at end of block.
        let json_ptr = unsafe { xpc_dictionary_get_string(reply.as_ptr(), KEY_JSON.as_ptr()) };
        if json_ptr.is_null() {
            return Vec::new();
        }
        unsafe { CStr::from_ptr(json_ptr) }.to_string_lossy().into_owned()
    };

    let parsed = serde_json::from_str::<WireResult>(&json);
    crate::ffi::wipe::string(&mut json);
    let Ok(wire) = parsed else {
        return Vec::new();
    };
    tr.positions = wire.positions.into_iter().map(Line::from).collect();
    tr.whole = wire.whole;
    tr.whole_positions = wire.whole_positions.into_iter().map(Line::from).collect();
    wire.paragraphs
}

extern "C" fn peer_event(peer: XpcObject) {
    if peer.is_null() {
        return;
    }
    let peer_addr = peer as usize;
    let handler = RcBlock::new(move |event: XpcObject| {
        if event.is_null() {
            return;
        }
        // SAFETY: `event` is delivered by libxpc; `_xpc_type_dictionary` is a libxpc sentinel.
        if unsafe { xpc_get_type(event) != ptr::addr_of!(_xpc_type_dictionary) } {
            return;
        }
        let mut len: usize = 0;
        // SAFETY: reads validated fields from the XPC request dictionary.
        let (gray_ptr, w, h) = unsafe {
            (
                xpc_dictionary_get_data(event, KEY_GRAY.as_ptr(), &mut len),
                xpc_dictionary_get_uint64(event, KEY_W.as_ptr()),
                xpc_dictionary_get_uint64(event, KEY_H.as_ptr()),
            )
        };
        let Some(reply) = XpcObj::new(unsafe { xpc_dictionary_create_reply(event) }) else {
            return;
        };
        if !gray_ptr.is_null() && w > 0 && h > 0 && w <= MAX_DIM && h <= MAX_DIM && len <= MAX_PIXELS {
            let (wu, hu) = (w as usize, h as usize);
            if wu.checked_mul(hu) == Some(len) {
                // SAFETY: `gray_ptr` points to `len == wu * hu <= MAX_PIXELS` readable bytes inside `event`.
                let slice = unsafe { std::slice::from_raw_parts(gray_ptr, len) };
                let mut res = std::panic::catch_unwind(|| run_and_serialize(slice, wu, hu)).unwrap_or_default();
                if let Ok(c) = CString::new(res.as_bytes()) {
                    // SAFETY: `reply` and `c` are valid; `xpc_dictionary_set_string` copies the string.
                    unsafe { xpc_dictionary_set_string(reply.as_ptr(), KEY_JSON.as_ptr(), c.as_ptr()) };
                    let mut cbytes = c.into_bytes_with_nul();
                    crate::ffi::wipe::bytes(&mut cbytes);
                }
                crate::ffi::wipe::string(&mut res);
            }
        }
        // SAFETY: `peer_addr` is the live peer connection owned by the XPC event loop.
        unsafe { xpc_connection_send_message(peer_addr as XpcObject, reply.as_ptr()) };
    });
    // SAFETY: registers `handler` (copied by libxpc) and resumes `peer`.
    unsafe {
        xpc_connection_set_event_handler(peer, &handler);
        xpc_connection_resume(peer);
    }
}

/// Starts the macOS XPC OCR event loop (never returns).
pub fn serve() -> ! {
    // SAFETY: `peer_event` is an `extern "C"` XPC connection handler matching `xpc_main`.
    unsafe { xpc_main(peer_event) }
}
