//! Apple Vision text recognition (offline, part of macOS) directly from Rust via `objc2` + CoreGraphics.

use objc2::rc::{autoreleasepool, Allocated, Retained};
use objc2::runtime::{AnyClass, AnyObject, Bool};
use objc2::msg_send;
use objc2_foundation::{NSArray, NSDictionary, NSRect, NSString};
use std::ffi::c_void;
use std::ptr::{self, NonNull};

type CFIndex = isize;
type CFTypeRef = *const c_void;
type CFDataRef = *const c_void;
type CGColorSpaceRef = *const c_void;
type CGDataProviderRef = *const c_void;
type CGImageRef = *const c_void;

const K_CG_IMAGE_ALPHA_NONE: u32 = 0;
const K_CG_RENDERING_INTENT_DEFAULT: u32 = 0;

#[link(name = "Vision", kind = "framework")]
unsafe extern "C" {
    // Forces ld64 to keep Vision.framework linked so VNRecognizeTextRequest / VNImageRequestHandler are registered.
    static VNErrorDomain: *const AnyObject;
}

unsafe extern "C" {
    fn CFRelease(cf: CFTypeRef);
    fn CFDataCreate(allocator: CFTypeRef, bytes: *const u8, length: CFIndex) -> CFDataRef;
    fn CGColorSpaceCreateDeviceGray() -> CGColorSpaceRef;
    fn CGDataProviderCreateWithCFData(data: CFDataRef) -> CGDataProviderRef;
    fn CGImageCreate(
        width: usize,
        height: usize,
        bits_per_component: usize,
        bits_per_pixel: usize,
        bytes_per_row: usize,
        space: CGColorSpaceRef,
        bitmap_info: u32,
        provider: CGDataProviderRef,
        decode: *const f64,
        should_interpolate: bool,
        intent: u32,
    ) -> CGImageRef;
}

struct Cf(NonNull<c_void>);
impl Cf {
    fn new(p: *const c_void) -> Option<Self> {
        NonNull::new(p as *mut c_void).map(Self)
    }
    fn as_ptr(&self) -> *const c_void {
        self.0.as_ptr()
    }
}
impl Drop for Cf {
    fn drop(&mut self) {
        // SAFETY: `self.0` is an owned CF/CG object.
        unsafe { CFRelease(self.0.as_ptr()) };
    }
}

/// Grey page picture (w*h bytes) -> one line per recognized line, "x\ty\tw\th\ttext" with Vision's
/// normalized box (origin bottom left). None if the picture is not w*h or Vision failed.
pub fn recognize(gray: &[u8], w: usize, h: usize) -> Option<String> {
    if w == 0 || h == 0 || w.checked_mul(h)? != gray.len() {
        return None;
    }
    let byte_len = CFIndex::try_from(gray.len()).ok()?;
    autoreleasepool(|_| {
        // SAFETY: `gray` has exact length `byte_len == w * h`; all CF/CG handles are released via `Cf::drop`.
        let cs = Cf::new(unsafe { CGColorSpaceCreateDeviceGray() })?;
        let data = Cf::new(unsafe { CFDataCreate(ptr::null(), gray.as_ptr(), byte_len) })?;
        let prov = Cf::new(unsafe { CGDataProviderCreateWithCFData(data.as_ptr()) })?;
        let img = Cf::new(unsafe {
            CGImageCreate(
                w,
                h,
                8,
                8,
                w,
                cs.as_ptr(),
                K_CG_IMAGE_ALPHA_NONE,
                prov.as_ptr(),
                ptr::null(),
                false,
                K_CG_RENDERING_INTENT_DEFAULT,
            )
        })?;
        drop(prov);
        drop(data);
        drop(cs);

        // Keep Vision.framework linked; both classes are guaranteed present on macOS 10.15+.
        let _ = std::hint::black_box(ptr::addr_of!(VNErrorDomain));
        let req_cls = AnyClass::get(c"VNRecognizeTextRequest")?;
        let handler_cls = AnyClass::get(c"VNImageRequestHandler")?;
        let langs = NSArray::from_retained_slice(&[
            NSString::from_str("ar-SA"),
            NSString::from_str("en-US"),
            NSString::from_str("nl-NL"),
        ]);
        let opts = NSDictionary::<NSString, AnyObject>::new();

        // SAFETY: standard Apple Vision request/handler Objective-C protocol on macOS 10.15+.
        unsafe {
            let req: Retained<AnyObject> = msg_send![req_cls, new];
            // VNRequestTextRecognitionLevelAccurate = 0
            let () = msg_send![&*req, setRecognitionLevel: 0isize];
            let () = msg_send![&*req, setRecognitionLanguages: &*langs];
            let () = msg_send![&*req, setUsesLanguageCorrection: Bool::YES];

            let alloc: Allocated<AnyObject> = msg_send![handler_cls, alloc];
            let handler: Option<Retained<AnyObject>> = msg_send![alloc, initWithCGImage: img.as_ptr(), options: &*opts];
            let handler = handler?;
            let reqs = NSArray::from_retained_slice(std::slice::from_ref(&req));
            let mut err: *mut AnyObject = ptr::null_mut();
            let ok: Bool = msg_send![&*handler, performRequests: &*reqs, error: &mut err];
            drop(img);
            if !ok.as_bool() {
                return None;
            }
            let results: Option<Retained<NSArray<AnyObject>>> = msg_send![&*req, results];
            let mut out = String::new();
            if let Some(list) = results {
                let n = list.count();
                for i in 0..n {
                    let obs = list.objectAtIndex(i);
                    let top: Retained<NSArray<AnyObject>> = msg_send![&*obs, topCandidates: 1usize];
                    if top.count() == 0 {
                        continue;
                    }
                    let cand = top.objectAtIndex(0);
                    let ns: Retained<NSString> = msg_send![&*cand, string];
                    let text = ns.to_string().replace(['\n', '\t'], " ");
                    let b: NSRect = msg_send![&*obs, boundingBox];
                    out.push_str(&format!(
                        "{}\t{}\t{}\t{}\t{}\n",
                        b.origin.x, b.origin.y, b.size.width, b.size.height, text
                    ));
                }
            }
            Some(out)
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn vision_rejects_bad_dims_and_links_framework() {
        assert!(recognize(&[], 0, 0).is_none());
        assert!(recognize(&[255; 10], 4, 4).is_none());
        let _ = std::hint::black_box(ptr::addr_of!(VNErrorDomain));
        assert!(AnyClass::get(c"VNRecognizeTextRequest").is_some());
        assert!(AnyClass::get(c"VNImageRequestHandler").is_some());
    }

    #[test]
    #[ignore]
    fn vision_recognizes_real_rendered_page() {
        let raw = std::fs::read("/tmp/p1.gray").expect("render /tmp/p1.gray first");
        let w = u32::from_le_bytes(raw[0..4].try_into().unwrap()) as usize;
        let h = u32::from_le_bytes(raw[4..8].try_into().unwrap()) as usize;
        let out = recognize(&raw[8..], w, h).expect("Vision OCR should succeed");
        eprintln!("VISION LINES ({} bytes):\n{}", out.len(), &out[..out.len().min(400)]);
        assert!(!out.trim().is_empty(), "expected non-empty OCR text");
    }
}
