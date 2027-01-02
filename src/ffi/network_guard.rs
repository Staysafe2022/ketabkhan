//! Pure-Rust macOS WebKit network guard, privacy directory protection, window capture guard,
//! and transient/concealed pasteboard helpers.

use block2::RcBlock;
use dispatch2::{DispatchQueue, DispatchTime};
use objc2::rc::{autoreleasepool, Retained};
use objc2::runtime::AnyObject;
use objc2::MainThreadMarker;
use objc2_app_kit::{NSApplication, NSPasteboard, NSPasteboardItem, NSPasteboardTypeString, NSWindowSharingType};
use objc2_foundation::{NSArray, NSData, NSDate, NSDefaultRunLoopMode, NSError, NSNumber, NSProcessInfo, NSRunLoop, NSString, NSURL, NSURLIsExcludedFromBackupKey};
use objc2_web_kit::{WKContentRuleList, WKContentRuleListStore, WKUserContentController};
use std::fs::OpenOptions;
use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
use std::path::Path;
use std::sync::atomic::{AtomicI64, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};
use wry::WebViewExtMacOS;

/// Reader WebView rule list: default-deny all URLs except `khana:`, `blob:`, `data:`.
const READER_RULE_ID: &str = "org.khana.reader.offline-network-v4";
const READER_RULES: &str = concat!(
    "[",
    r#"{"trigger":{"url-filter":".*"},"action":{"type":"block"}},"#,
    r#"{"trigger":{"url-filter":"^khana:","url-filter-is-case-sensitive":false},"action":{"type":"ignore-previous-rules"}},"#,
    r#"{"trigger":{"url-filter":"^blob:","url-filter-is-case-sensitive":false},"action":{"type":"ignore-previous-rules"}},"#,
    r#"{"trigger":{"url-filter":"^data:","url-filter-is-case-sensitive":false},"action":{"type":"ignore-previous-rules"}}"#,
    "]"
);

/// Isolated PDF WebView rule list: default-deny everything except `khanapdf:` and `blob:` (no `khana:`, no `data:`).
const PDF_RULE_ID: &str = "org.khana.reader.offline-pdf-v4";
const PDF_RULES: &str = concat!(
    "[",
    r#"{"trigger":{"url-filter":".*"},"action":{"type":"block"}},"#,
    r#"{"trigger":{"url-filter":"^khanapdf:","url-filter-is-case-sensitive":false},"action":{"type":"ignore-previous-rules"}},"#,
    r#"{"trigger":{"url-filter":"^blob:","url-filter-is-case-sensitive":false},"action":{"type":"ignore-previous-rules"}}"#,
    "]"
);

static LAST_PB_CHANGE: AtomicI64 = AtomicI64::new(-1);

/// Returns the real macOS major version via NSProcessInfo (immune to SYSTEM_VERSION_COMPAT).
pub fn macos_major_version() -> i32 {
    NSProcessInfo::processInfo().operatingSystemVersion().majorVersion as i32
}

/// Excludes Khana's private data directory from Time Machine backups & Spotlight indexing (0700).
pub fn protect_data_dir(dir: &Path) {
    let _ = std::fs::create_dir_all(dir);
    let _ = std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o700));
    autoreleasepool(|_| {
        let ns = NSString::from_str(&dir.to_string_lossy());
        let url = NSURL::fileURLWithPath_isDirectory(&ns, true);
        let yes = NSNumber::new_bool(true);
        let obj: &AnyObject = &yes;
        // SAFETY: `NSURLIsExcludedFromBackupKey` expects an `NSNumber` boolean value.
        let _ = unsafe { url.setResourceValue_forKey_error(Some(obj), NSURLIsExcludedFromBackupKey) };
    });
    let no_index = dir.join(".metadata_never_index");
    let _ = OpenOptions::new().write(true).create_new(true).mode(0o600).open(no_index);
}

fn apply_window_sharing_main(mtm: MainThreadMarker, allow: bool) {
    autoreleasepool(|_| {
        let mode = if allow { NSWindowSharingType::ReadOnly } else { NSWindowSharingType::None };
        let app = NSApplication::sharedApplication(mtm);
        let windows = app.windows();
        for i in 0..windows.count() {
            windows.objectAtIndex(i).setSharingType(mode);
        }
    });
}

/// Controls macOS window screen-capture protection (`allow == false` -> `NSWindowSharingNone`).
/// Runs synchronously when already on the main thread so startup/lock protection has zero gap.
pub fn set_window_sharing(allow: bool) {
    if let Some(mtm) = MainThreadMarker::new() {
        apply_window_sharing_main(mtm, allow);
    } else {
        DispatchQueue::main().exec_async(move || {
            if let Some(mtm) = MainThreadMarker::new() {
                apply_window_sharing_main(mtm, allow);
            }
        });
    }
}

/// Writes text to the macOS pasteboard marked Transient + Concealed (blocks iCloud Universal
/// Clipboard and clipboard history managers) and auto-clears after `clear_secs` if unchanged.
pub fn copy_transient(text: &str, clear_secs: i32) {
    let mut owned = text.to_string();
    DispatchQueue::main().exec_async(move || {
        autoreleasepool(|_| {
            let pb = NSPasteboard::generalPasteboard();
            pb.clearContents();
            let item = NSPasteboardItem::new();
            let ns_text = NSString::from_str(&owned);
            crate::ffi::wipe::string(&mut owned);
            // SAFETY: `NSPasteboardTypeString` is an AppKit string constant.
            let str_type = unsafe { NSPasteboardTypeString };
            let _ = item.setString_forType(&ns_text, str_type);
            let empty = NSData::new();
            for marker in [
                "org.nspasteboard.TransientType",
                "org.nspasteboard.ConcealedType",
                "org.nspasteboard.AutoGeneratedType",
            ] {
                let _ = item.setData_forType(&empty, &NSString::from_str(marker));
            }
            let objects = NSArray::from_retained_slice(&[objc2::runtime::ProtocolObject::from_retained(item)]);
            let _ = pb.writeObjects(&objects);
            let count = pb.changeCount() as i64;
            LAST_PB_CHANGE.store(count, Ordering::SeqCst);
            if clear_secs > 0
                && let Ok(when) = DispatchTime::try_from(Duration::from_secs(clear_secs as u64))
            {
                let _ = DispatchQueue::main().after(when, move || {
                    autoreleasepool(|_| {
                        let pb2 = NSPasteboard::generalPasteboard();
                        if LAST_PB_CHANGE.load(Ordering::SeqCst) == count && pb2.changeCount() as i64 == count {
                            pb2.clearContents();
                            LAST_PB_CHANGE.store(-1, Ordering::SeqCst);
                        }
                    });
                });
            }
        });
    });
}

fn clear_transient_main() {
    autoreleasepool(|_| {
        let last = LAST_PB_CHANGE.load(Ordering::SeqCst);
        if last >= 0 {
            let pb = NSPasteboard::generalPasteboard();
            if pb.changeCount() as i64 == last {
                pb.clearContents();
                LAST_PB_CHANGE.store(-1, Ordering::SeqCst);
            }
        }
    });
}

/// Immediately clears the macOS pasteboard if it still holds Khana's last copied text.
/// Runs synchronously when called on the main thread (e.g. during window close / ⌘Q shutdown)
/// so pasteboard clearing never races process exit.
pub fn clear_transient() {
    if MainThreadMarker::new().is_some() {
        clear_transient_main();
    } else {
        DispatchQueue::main().exec_async(clear_transient_main);
    }
}

/// Raw `WKContentRuleList` pointer wrapper sent from WebKit's completion block to the calling main thread.
struct RawRuleList(*mut WKContentRuleList);
// SAFETY: `WKContentRuleList` is retained via `Retained::into_raw` on creation and reclaimed once on the main thread.
unsafe impl Send for RawRuleList {}

fn install_rules(webview: &wry::WebView, rule_id: &str, rules: &str) {
    let mtm = MainThreadMarker::new().expect("network_guard::install must run on the main thread");
    let wk_controller: objc2::rc::Retained<WKUserContentController> = webview.manager();
    // SAFETY: `defaultStore` is called on the main thread (`mtm`).
    let store = unsafe { WKContentRuleListStore::defaultStore(mtm) }.expect("WKContentRuleListStore::defaultStore unavailable");

    let state = Arc::new((Mutex::new((false, None::<RawRuleList>)), Condvar::new()));
    let st_cb = state.clone();
    let handler = RcBlock::new(move |result: *mut WKContentRuleList, err: *mut NSError| {
        let mut g = st_cb.0.lock().unwrap_or_else(|e| e.into_inner());
        if err.is_null() && !result.is_null() {
            // SAFETY: retain `result` inside the completion callback before returning so it outlives the callback.
            let retained: Option<Retained<WKContentRuleList>> = unsafe { Retained::retain(result) };
            g.1 = retained.map(|r| RawRuleList(Retained::into_raw(r)));
        }
        g.0 = true;
        st_cb.1.notify_all();
    });

    let ns_id = NSString::from_str(rule_id);
    let ns_rules = NSString::from_str(rules);
    // SAFETY: `ns_id`, `ns_rules`, and `handler` are valid non-null Obj-C objects.
    unsafe {
        store.compileContentRuleListForIdentifier_encodedContentRuleList_completionHandler(
            Some(&ns_id),
            Some(&ns_rules),
            Some(&handler),
        );
    }

    let deadline = Instant::now() + Duration::from_secs(20);
    let run_loop = NSRunLoop::currentRunLoop();
    loop {
        if state.0.lock().unwrap_or_else(|e| e.into_inner()).0 || Instant::now() >= deadline {
            break;
        }
        let step = NSDate::dateWithTimeIntervalSinceNow(0.05);
        // SAFETY: `NSDefaultRunLoopMode` is a Foundation constant.
        let mode = unsafe { NSDefaultRunLoopMode };
        run_loop.runMode_beforeDate(mode, &step);
    }

    let compiled = {
        let mut g = state.0.lock().unwrap_or_else(|e| e.into_inner());
        if g.0 { g.1.take() } else { None }
    };
    let raw = compiled.expect("could not compile offline WebKit content rule list");
    // SAFETY: `raw.0` was created via `Retained::into_raw` above and is owned uniquely here.
    let list = unsafe { Retained::from_raw(raw.0) }.expect("null WKContentRuleList");
    // SAFETY: `wk_controller` and `list` are valid on the main thread.
    unsafe { wk_controller.addContentRuleList(&list) };
}

/// Installs the reader WebView's default-deny offline network blocker (`khana:`, `blob:`, `data:` only).
pub fn install_reader(webview: &wry::WebView) {
    install_rules(webview, READER_RULE_ID, READER_RULES);
}

/// Installs the isolated PDF WebView's stricter default-deny blocker (`khanapdf:` and `blob:` only).
pub fn install_pdf(webview: &wry::WebView) {
    install_rules(webview, PDF_RULE_ID, PDF_RULES);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn macos_version_and_rules_valid() {
        assert!(macos_major_version() >= 12);
        let r: serde_json::Value = serde_json::from_str(READER_RULES).expect("valid reader rules json");
        let p: serde_json::Value = serde_json::from_str(PDF_RULES).expect("valid pdf rules json");
        assert!(r.is_array() && p.is_array());
        assert!(!PDF_RULES.contains("khana:"));
        assert!(!PDF_RULES.contains("data:"));
        assert!(!READER_RULES.contains("khanapdf:"));
    }
}
