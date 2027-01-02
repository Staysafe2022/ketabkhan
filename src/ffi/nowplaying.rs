//! The Mac's «Now Playing» directly in Rust via `objc2` + `MediaPlayer.framework`:
//! media keys, headphone/AirPods buttons, and Control Center reach the reader.
//! Only the app's name is shown there, never the book's title.

use block2::RcBlock;
use dispatch2::DispatchQueue;
use objc2::rc::{autoreleasepool, Retained};
use objc2::runtime::{AnyClass, AnyObject, Bool};
use objc2::msg_send;
use objc2_foundation::{NSArray, NSDictionary, NSNumber, NSString};
use std::sync::OnceLock;

type Remote = Box<dyn Fn(&'static str) + Send + Sync>;
static REMOTE: OnceLock<Remote> = OnceLock::new();

unsafe extern "C" {
    static MPMediaItemPropertyTitle: *const NSString;
    static MPNowPlayingInfoPropertyPlaybackRate: *const NSString;
}

const MP_REMOTE_HANDLER_SUCCESS: isize = 0;
const MP_STATE_PLAYING: usize = 1;
const MP_STATE_PAUSED: usize = 2;
const MP_STATE_STOPPED: usize = 3;

fn dispatch_cmd(code: i32) {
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
        // Nothing may unwind across an Objective-C block boundary.
        let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| f(cmd)));
    }
}

unsafe fn hook_command(cmd: *mut AnyObject, code: i32) {
    if cmd.is_null() {
        return;
    }
    let handler = RcBlock::new(move |_event: *mut AnyObject| -> isize {
        dispatch_cmd(code);
        MP_REMOTE_HANDLER_SUCCESS
    });
    // SAFETY: `cmd` is a valid `MPRemoteCommand*`; `addTargetWithHandler:` copies the block.
    unsafe {
        let () = msg_send![cmd, setEnabled: Bool::YES];
        let _: *mut AnyObject = msg_send![cmd, addTargetWithHandler: &*handler];
    }
}

/// Start answering the Mac's media keys; `remote` gets "playpause", "play", "pause", "skip-fwd", "skip-back", "stop".
pub fn install(remote: impl Fn(&'static str) + Send + Sync + 'static) {
    if REMOTE.set(Box::new(remote)).is_ok() {
        DispatchQueue::main().exec_async(|| {
            autoreleasepool(|_| {
                let Some(cls) = AnyClass::get(c"MPRemoteCommandCenter") else { return };
                // SAFETY: `MPRemoteCommandCenter` singleton & commands accessed on the main queue.
                unsafe {
                    let center: *mut AnyObject = msg_send![cls, sharedCommandCenter];
                    if center.is_null() {
                        return;
                    }
                    let toggle: *mut AnyObject = msg_send![center, togglePlayPauseCommand];
                    let play: *mut AnyObject = msg_send![center, playCommand];
                    let pause: *mut AnyObject = msg_send![center, pauseCommand];
                    let next: *mut AnyObject = msg_send![center, nextTrackCommand];
                    let prev: *mut AnyObject = msg_send![center, previousTrackCommand];
                    let skip_fwd: *mut AnyObject = msg_send![center, skipForwardCommand];
                    let skip_back: *mut AnyObject = msg_send![center, skipBackwardCommand];
                    let stop: *mut AnyObject = msg_send![center, stopCommand];

                    let intervals = NSArray::from_retained_slice(&[NSNumber::new_i32(15)]);
                    if !skip_fwd.is_null() {
                        let () = msg_send![skip_fwd, setPreferredIntervals: &*intervals];
                    }
                    if !skip_back.is_null() {
                        let () = msg_send![skip_back, setPreferredIntervals: &*intervals];
                    }

                    hook_command(toggle, 1);
                    hook_command(play, 2);
                    hook_command(pause, 3);
                    hook_command(next, 4);
                    hook_command(prev, 5);
                    hook_command(skip_fwd, 4);
                    hook_command(skip_back, 5);
                    hook_command(stop, 6);
                }
            });
        });
    }
}

/// What the reader is doing: "playing", "paused" (a book is open) or anything else (nothing to play).
pub fn set_state(state: &str) {
    let s = match state {
        "playing" => 1i32,
        "paused" => 2i32,
        _ => 0i32,
    };
    DispatchQueue::main().exec_async(move || {
        autoreleasepool(|_| {
            let Some(cls) = AnyClass::get(c"MPNowPlayingInfoCenter") else { return };
            // SAFETY: `MPNowPlayingInfoCenter` accessed on the main queue; MediaPlayer constants are non-null.
            unsafe {
                let ic: *mut AnyObject = msg_send![cls, defaultCenter];
                if ic.is_null() {
                    return;
                }
                if s == 0 {
                    let nil: *const AnyObject = std::ptr::null();
                    let () = msg_send![ic, setNowPlayingInfo: nil];
                    let () = msg_send![ic, setPlaybackState: MP_STATE_STOPPED];
                    return;
                }
                let (k_title, k_rate) = (MPMediaItemPropertyTitle, MPNowPlayingInfoPropertyPlaybackRate);
                if k_title.is_null() || k_rate.is_null() {
                    return;
                }
                let title: Retained<AnyObject> = NSString::from_str("کتاب\u{200c}خوان").into();
                let rate: Retained<AnyObject> = NSNumber::new_f64(if s == 1 { 1.0 } else { 0.0 }).into();
                let keys: [&NSString; 2] = [&*k_title, &*k_rate];
                let vals: [&AnyObject; 2] = [&*title, &*rate];
                let info = NSDictionary::from_slices(&keys, &vals);
                let () = msg_send![ic, setNowPlayingInfo: &*info];
                let () = msg_send![ic, setPlaybackState: if s == 1 { MP_STATE_PLAYING } else { MP_STATE_PAUSED }];
            }
        });
    });
}
