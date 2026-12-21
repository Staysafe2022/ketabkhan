//! The Mac's «Now Playing» (native/nowplaying.m): the play/pause key, headphone and AirPods buttons and Control
//! Center are passed to the reader as the same commands its menu sends. Only the app's name is shown there.

use std::sync::OnceLock;

type Remote = Box<dyn Fn(&'static str) + Send + Sync>;
static REMOTE: OnceLock<Remote> = OnceLock::new();

unsafe extern "C" {
    fn khana_nowplaying_install(cb: extern "C" fn(i32));
    fn khana_nowplaying_set(state: i32);
}

extern "C" fn on_remote(code: i32) {
    let cmd = match code {
        1 => "playpause",
        2 => "play",
        3 => "pause",
        4 => "skip-fwd",
        5 => "skip-back",
        6 => "stop",
        _ => return,
    };
    if let Some(f) = REMOTE.get() {
        // (nothing may unwind into Objective-C)
        let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| f(cmd)));
    }
}

/// Start answering the Mac's media keys; `remote` gets "playpause", "play", "pause", "skip-fwd", "skip-back", "stop".
pub fn install(remote: impl Fn(&'static str) + Send + Sync + 'static) {
    if REMOTE.set(Box::new(remote)).is_ok() {
        // SAFETY: `on_remote` is a plain `extern "C"` function that lives for the whole program; the helper only
        // stores it and registers command handlers on the main queue.
        unsafe { khana_nowplaying_install(on_remote) };
    }
}

/// What the reader is doing: "playing", "paused" (a book is open) or anything else (nothing to play).
pub fn set_state(state: &str) {
    let s = match state {
        "playing" => 1,
        "paused" => 2,
        _ => 0,
    };
    // SAFETY: an integer flag; the helper does its work on the main queue.
    unsafe { khana_nowplaying_set(s) };
}
