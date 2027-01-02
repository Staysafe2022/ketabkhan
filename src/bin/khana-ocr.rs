#![forbid(unsafe_code)]

//! Zero-entitlement sandboxed macOS XPC service executable (`Contents/XPCServices/local.khana.reader.rust.ocr.xpc`).

#[cfg(target_os = "macos")]
fn main() {
    khana::vocab::lock_env_overrides();
    if let Some(contents) = khana::ffi::ocr_xpc::parent_app_contents() {
        khana::vocab::set_models_dir(contents.join("Resources/models"));
    }
    khana::ffi::ocr_xpc::serve();
}

#[cfg(not(target_os = "macos"))]
fn main() {}
