
use crate::doc::Engines;

#[cfg(target_os = "macos")]
fn ocr_engine(gray: &[u8], w: usize, h: usize, tr: &mut crate::ocr::Trace) -> Vec<String> {
    if crate::ffi::ocr_xpc::available() {
        crate::ffi::ocr_xpc::recognize_traced(gray, w, h, tr)
    } else {
        crate::ocr::ocr_gray_traced(gray, w, h, tr)
    }
}

#[cfg(not(target_os = "macos"))]
fn ocr_engine(gray: &[u8], w: usize, h: usize, tr: &mut crate::ocr::Trace) -> Vec<String> {
    crate::ocr::ocr_gray_traced(gray, w, h, tr)
}

pub fn engines() -> Engines {
    Engines {
        ocr: Some(Box::new(ocr_engine)),
        translate: if crate::translate::ready() {
            Some(Box::new(|paras: &[String], lang: &str| crate::translate::translate_page(paras, lang)))
        } else {
            None
        },
    }
}
