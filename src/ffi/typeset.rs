//! The translated PDF, laid out directly in Rust via Apple CoreText / CoreGraphics on macOS.
//! Only the app's own translated text is typeset here (never untrusted documents).

/// One block of the PDF.
pub enum Block<'a> {
    Title(&'a str),
    /// the line under the title
    Subtitle(&'a str),
    Heading(&'a str),
    Paragraph(&'a str),
}

/// The blocks as records: each a kind byte ('T', 'S', 'H', 'P') and its UTF-8 text, separated by
/// 0x1E (on Android the Kotlin shell lays these out in `FarsiPdf.kt`).
pub fn records(blocks: &[Block]) -> Vec<u8> {
    let mut recs = Vec::new();
    for b in blocks {
        let (k, t) = match b {
            Block::Title(t) => (b'T', t),
            Block::Subtitle(t) => (b'S', t),
            Block::Heading(t) => (b'H', t),
            Block::Paragraph(t) => (b'P', t),
        };
        recs.push(k);
        recs.extend(t.bytes().filter(|c| *c != 0x1E));
        recs.push(0x1E);
    }
    recs
}

#[cfg(target_os = "macos")]
mod mac {
    use super::Block;
    use std::ffi::c_void;
    use std::ptr::{self, NonNull};

    type CFIndex = isize;
    type CGFloat = f64;
    type CFTypeRef = *const c_void;
    type CFStringRef = *const c_void;
    type CFDataRef = *const c_void;
    type CFMutableDataRef = *mut c_void;
    type CFDictionaryRef = *const c_void;
    type CFAttributedStringRef = *const c_void;
    type CFMutableAttributedStringRef = *mut c_void;
    type CTFontDescriptorRef = *const c_void;
    type CTFontRef = *const c_void;
    type CTParagraphStyleRef = *const c_void;
    type CTFramesetterRef = *const c_void;
    type CTFrameRef = *const c_void;
    type CTLineRef = *const c_void;
    type CGColorRef = *const c_void;
    type CGDataConsumerRef = *const c_void;
    type CGContextRef = *mut c_void;
    type CGMutablePathRef = *mut c_void;

    #[repr(C)]
    #[derive(Copy, Clone)]
    struct CFRange {
        location: CFIndex,
        length: CFIndex,
    }

    #[repr(C)]
    #[derive(Copy, Clone)]
    struct CGPoint {
        x: CGFloat,
        y: CGFloat,
    }

    #[repr(C)]
    #[derive(Copy, Clone)]
    struct CGSize {
        width: CGFloat,
        height: CGFloat,
    }

    #[repr(C)]
    #[derive(Copy, Clone)]
    struct CGRect {
        origin: CGPoint,
        size: CGSize,
    }

    #[repr(C)]
    struct CTParagraphStyleSetting {
        spec: u32,
        value_size: usize,
        value: *const c_void,
    }

    const K_CF_STRING_ENCODING_UTF8: u32 = 0x0800_0100;
    const K_CT_FONT_UI_FONT_SYSTEM: u32 = 2;
    const K_CT_TEXT_ALIGNMENT_CENTER: u8 = 2;
    const K_CT_TEXT_ALIGNMENT_JUSTIFIED: u8 = 3;
    const K_CT_TEXT_ALIGNMENT_NATURAL: u8 = 4;
    const K_CT_WRITING_DIRECTION_RTL: i8 = 1;
    const K_CT_SPEC_ALIGNMENT: u32 = 0;
    const K_CT_SPEC_LINE_HEIGHT_MULTIPLE: u32 = 7;
    const K_CT_SPEC_PARAGRAPH_SPACING: u32 = 11;
    const K_CT_SPEC_PARAGRAPH_SPACING_BEFORE: u32 = 12;
    const K_CT_SPEC_BASE_WRITING_DIRECTION: u32 = 13;

    unsafe extern "C" {
        static kCFTypeDictionaryKeyCallBacks: c_void;
        static kCFTypeDictionaryValueCallBacks: c_void;
        static kCTFontAttributeName: CFStringRef;
        static kCTParagraphStyleAttributeName: CFStringRef;
        static kCTForegroundColorAttributeName: CFStringRef;
        static kCGPDFContextCreator: CFStringRef;

        fn CFRelease(cf: CFTypeRef);
        fn CFDataCreate(allocator: CFTypeRef, bytes: *const u8, length: CFIndex) -> CFDataRef;
        fn CFDataCreateMutable(allocator: CFTypeRef, capacity: CFIndex) -> CFMutableDataRef;
        fn CFDataGetLength(data: CFDataRef) -> CFIndex;
        fn CFDataGetBytePtr(data: CFDataRef) -> *const u8;
        fn CFDataGetMutableBytePtr(data: CFMutableDataRef) -> *mut u8;
        fn CFStringCreateWithBytes(
            allocator: CFTypeRef,
            bytes: *const u8,
            num_bytes: CFIndex,
            encoding: u32,
            is_external: u8,
        ) -> CFStringRef;
        fn CFStringCreateWithCharacters(allocator: CFTypeRef, chars: *const u16, num_chars: CFIndex) -> CFStringRef;
        fn CFDictionaryCreate(
            allocator: CFTypeRef,
            keys: *const *const c_void,
            values: *const *const c_void,
            num_values: CFIndex,
            key_cb: *const c_void,
            val_cb: *const c_void,
        ) -> CFDictionaryRef;
        fn CFAttributedStringCreate(allocator: CFTypeRef, str: CFStringRef, attrs: CFDictionaryRef) -> CFAttributedStringRef;
        fn CFAttributedStringCreateMutable(allocator: CFTypeRef, max_length: CFIndex) -> CFMutableAttributedStringRef;
        fn CFAttributedStringReplaceString(astr: CFMutableAttributedStringRef, range: CFRange, replacement: CFStringRef);
        fn CFAttributedStringGetLength(astr: CFAttributedStringRef) -> CFIndex;
        fn CFAttributedStringSetAttribute(astr: CFMutableAttributedStringRef, range: CFRange, attr: CFStringRef, value: CFTypeRef);

        fn CTFontManagerCreateFontDescriptorFromData(data: CFDataRef) -> CTFontDescriptorRef;
        fn CTFontCreateWithFontDescriptor(desc: CTFontDescriptorRef, size: CGFloat, matrix: *const c_void) -> CTFontRef;
        fn CTFontCreateUIFontForLanguage(ui_type: u32, size: CGFloat, language: CFStringRef) -> CTFontRef;
        fn CTParagraphStyleCreate(settings: *const CTParagraphStyleSetting, count: usize) -> CTParagraphStyleRef;
        fn CTFramesetterCreateWithAttributedString(astr: CFAttributedStringRef) -> CTFramesetterRef;
        fn CTFramesetterCreateFrame(fs: CTFramesetterRef, range: CFRange, path: CGMutablePathRef, attrs: CFDictionaryRef) -> CTFrameRef;
        fn CTFramesetterSuggestFrameSizeWithConstraints(
            fs: CTFramesetterRef,
            range: CFRange,
            attrs: CFDictionaryRef,
            constraints: CGSize,
            fit_range: *mut CFRange,
        ) -> CGSize;
        fn CTFrameGetVisibleStringRange(frame: CTFrameRef) -> CFRange;
        fn CTFrameDraw(frame: CTFrameRef, ctx: CGContextRef);
        fn CTLineCreateWithAttributedString(astr: CFAttributedStringRef) -> CTLineRef;
        fn CTLineGetTypographicBounds(line: CTLineRef, ascent: *mut CGFloat, descent: *mut CGFloat, leading: *mut CGFloat) -> f64;
        fn CTLineDraw(line: CTLineRef, ctx: CGContextRef);

        fn CGColorCreateGenericGray(gray: CGFloat, alpha: CGFloat) -> CGColorRef;
        fn CGDataConsumerCreateWithCFData(data: CFMutableDataRef) -> CGDataConsumerRef;
        fn CGPDFContextCreate(consumer: CGDataConsumerRef, media_box: *const CGRect, aux: CFDictionaryRef) -> CGContextRef;
        fn CGPDFContextBeginPage(ctx: CGContextRef, page_info: CFDictionaryRef);
        fn CGPDFContextEndPage(ctx: CGContextRef);
        fn CGPDFContextClose(ctx: CGContextRef);
        fn CGContextSetTextPosition(ctx: CGContextRef, x: CGFloat, y: CGFloat);
        fn CGPathCreateMutable() -> CGMutablePathRef;
        fn CGPathAddRect(path: CGMutablePathRef, transform: *const c_void, rect: CGRect);
    }

    /// RAII wrapper for any CoreFoundation/CoreGraphics/CoreText object released via `CFRelease`.
    struct Cf(NonNull<c_void>);

    impl Cf {
        fn new(p: *const c_void) -> Option<Self> {
            NonNull::new(p as *mut c_void).map(Self)
        }
        fn as_ptr(&self) -> *const c_void {
            self.0.as_ptr()
        }
        fn as_mut(&self) -> *mut c_void {
            self.0.as_ptr()
        }
    }

    impl Drop for Cf {
        fn drop(&mut self) {
            // SAFETY: `self.0` is an owned CF/CG/CT object created by a Create/Copy rule function.
            unsafe { CFRelease(self.0.as_ptr()) };
        }
    }

    fn cf_str(s: &str) -> Option<Cf> {
        let len = CFIndex::try_from(s.len()).ok()?;
        // SAFETY: `s.as_bytes()` is valid UTF-8 for `len` bytes.
        Cf::new(unsafe { CFStringCreateWithBytes(ptr::null(), s.as_ptr(), len, K_CF_STRING_ENCODING_UTF8, 0) })
    }

    fn font_of(desc: Option<&Cf>, size: CGFloat) -> Option<Cf> {
        if let Some(d) = desc {
            // SAFETY: `d` is a valid `CTFontDescriptorRef`.
            if let Some(f) = Cf::new(unsafe { CTFontCreateWithFontDescriptor(d.as_ptr(), size, ptr::null()) }) {
                return Some(f);
            }
        }
        let fa = cf_str("fa")?;
        // SAFETY: `fa` is a valid `CFStringRef`.
        Cf::new(unsafe { CTFontCreateUIFontForLanguage(K_CT_FONT_UI_FONT_SYSTEM, size, fa.as_ptr()) })
    }

    fn style_of(align: u8, before: CGFloat, after: CGFloat) -> Option<Cf> {
        let dir = K_CT_WRITING_DIRECTION_RTL;
        let mult: CGFloat = 1.4;
        let settings = [
            CTParagraphStyleSetting { spec: K_CT_SPEC_ALIGNMENT, value_size: size_of_val(&align), value: ptr::from_ref(&align).cast() },
            CTParagraphStyleSetting { spec: K_CT_SPEC_BASE_WRITING_DIRECTION, value_size: size_of_val(&dir), value: ptr::from_ref(&dir).cast() },
            CTParagraphStyleSetting { spec: K_CT_SPEC_PARAGRAPH_SPACING_BEFORE, value_size: size_of_val(&before), value: ptr::from_ref(&before).cast() },
            CTParagraphStyleSetting { spec: K_CT_SPEC_PARAGRAPH_SPACING, value_size: size_of_val(&after), value: ptr::from_ref(&after).cast() },
            CTParagraphStyleSetting { spec: K_CT_SPEC_LINE_HEIGHT_MULTIPLE, value_size: size_of_val(&mult), value: ptr::from_ref(&mult).cast() },
        ];
        // SAFETY: all setting value pointers live for the duration of `CTParagraphStyleCreate`.
        Cf::new(unsafe { CTParagraphStyleCreate(settings.as_ptr(), settings.len()) })
    }

    fn draw_number(ctx: CGContextRef, page: i32, font: &Cf, color: &Cf) {
        let mut rev = [0u16; 12];
        let mut num = [0u16; 12];
        let mut n = 0usize;
        let mut v = page.max(0);
        loop {
            rev[n] = (0x06F0 + (v % 10)) as u16;
            n += 1;
            v /= 10;
            if v == 0 || n >= 11 {
                break;
            }
        }
        for k in 0..n {
            num[k] = rev[n - 1 - k];
        }
        // SAFETY: `num` has `n` valid UTF-16 code units.
        let Some(ns) = Cf::new(unsafe { CFStringCreateWithCharacters(ptr::null(), num.as_ptr(), n as CFIndex) }) else {
            return;
        };
        // SAFETY: extern CF/CT statics and owned `Cf` refs are valid for the call.
        let attrs = unsafe {
            let keys = [kCTFontAttributeName, kCTForegroundColorAttributeName];
            let vals = [font.as_ptr(), color.as_ptr()];
            Cf::new(CFDictionaryCreate(
                ptr::null(),
                keys.as_ptr(),
                vals.as_ptr(),
                2,
                ptr::addr_of!(kCFTypeDictionaryKeyCallBacks),
                ptr::addr_of!(kCFTypeDictionaryValueCallBacks),
            ))
        };
        let Some(attrs) = attrs else { return };
        // SAFETY: `ns` and `attrs` are valid CF objects.
        let Some(nas) = Cf::new(unsafe { CFAttributedStringCreate(ptr::null(), ns.as_ptr(), attrs.as_ptr()) }) else {
            return;
        };
        // SAFETY: `nas` is a valid `CFAttributedStringRef`.
        let Some(line) = Cf::new(unsafe { CTLineCreateWithAttributedString(nas.as_ptr()) }) else {
            return;
        };
        // SAFETY: `line` and `ctx` are valid CoreText/CoreGraphics objects.
        unsafe {
            let w = CTLineGetTypographicBounds(line.as_ptr(), ptr::null_mut(), ptr::null_mut(), ptr::null_mut());
            CGContextSetTextPosition(ctx, (595.0 - w) / 2.0, 40.0);
            CTLineDraw(line.as_ptr(), ctx);
        }
    }

    pub fn farsi_pdf(blocks: &[Block], font: &[u8]) -> Result<Vec<u8>, String> {
        let desc = if !font.is_empty() {
            let flen = CFIndex::try_from(font.len()).map_err(|_| "font too large")?;
            // SAFETY: `font` lives through `CFDataCreate`.
            Cf::new(unsafe { CFDataCreate(ptr::null(), font.as_ptr(), flen) }).and_then(|fd| {
                // SAFETY: `fd` is a valid `CFDataRef`.
                Cf::new(unsafe { CTFontManagerCreateFontDescriptorFromData(fd.as_ptr()) })
            })
        } else {
            None
        };

        let f_title = font_of(desc.as_ref(), 18.0).ok_or("could not load title font")?;
        let f_small = font_of(desc.as_ref(), 9.0).ok_or("could not load small font")?;
        let f_text = font_of(desc.as_ref(), 12.0).ok_or("could not load body font")?;
        // SAFETY: pure CoreGraphics color constructors.
        let ink = Cf::new(unsafe { CGColorCreateGenericGray(0.0, 1.0) }).ok_or("color init failed")?;
        let grey = Cf::new(unsafe { CGColorCreateGenericGray(0.45, 1.0) }).ok_or("color init failed")?;
        let s_title = style_of(K_CT_TEXT_ALIGNMENT_CENTER, 0.0, 0.0).ok_or("style init failed")?;
        let s_sub = style_of(K_CT_TEXT_ALIGNMENT_CENTER, 0.0, 0.0).ok_or("style init failed")?;
        let s_head = style_of(K_CT_TEXT_ALIGNMENT_NATURAL, 0.0, 0.0).ok_or("style init failed")?;
        let s_text = style_of(K_CT_TEXT_ALIGNMENT_JUSTIFIED, 0.0, 0.0).ok_or("style init failed")?;

        // SAFETY: creates an empty mutable CFData buffer.
        let out = Cf::new(unsafe { CFDataCreateMutable(ptr::null(), 0) }).ok_or("buffer init failed")?;
        // SAFETY: `out` stays alive longer than `cons` and `ctx` (dropped in reverse order).
        let cons = Cf::new(unsafe { CGDataConsumerCreateWithCFData(out.as_mut()) }).ok_or("consumer init failed")?;
        let creator = cf_str("Ketab Khan").ok_or("creator string failed")?;
        // SAFETY: `kCGPDFContextCreator` and `creator` are valid CFStringRefs.
        let aux = unsafe {
            let keys = [kCGPDFContextCreator];
            let vals = [creator.as_ptr()];
            Cf::new(CFDictionaryCreate(
                ptr::null(),
                keys.as_ptr(),
                vals.as_ptr(),
                1,
                ptr::addr_of!(kCFTypeDictionaryKeyCallBacks),
                ptr::addr_of!(kCFTypeDictionaryValueCallBacks),
            ))
        };
        let media = CGRect { origin: CGPoint { x: 0.0, y: 0.0 }, size: CGSize { width: 595.0, height: 842.0 } };

        {
            // SAFETY: `cons` and `media` are valid; `ctx` is closed and dropped before reading `out`.
            let ctx = Cf::new(unsafe {
                CGPDFContextCreate(cons.as_ptr(), ptr::from_ref(&media), aux.as_ref().map_or(ptr::null(), Cf::as_ptr))
            })
            .ok_or("the PDF was not made")?;

            let (left, width, top, bottom): (CGFloat, CGFloat, CGFloat, CGFloat) = (56.0, 483.0, 786.0, 70.0);
            let mut y = top;
            let mut page = 0i32;
            let mut open = false;

            for block in blocks {
                if page >= 20_000 {
                    break;
                }
                let (kind, text) = match block {
                    Block::Title(t) => ('T', *t),
                    Block::Subtitle(t) => ('S', *t),
                    Block::Heading(t) => ('H', *t),
                    Block::Paragraph(t) => ('P', *t),
                };
                if text.is_empty() {
                    continue;
                }
                let Some(body) = cf_str(text) else { continue };
                // SAFETY: creates a mutable attributed string and populates it with `body`.
                let Some(as_ref) = Cf::new(unsafe { CFAttributedStringCreateMutable(ptr::null(), 0) }) else {
                    continue;
                };
                let (f, st, col, before, after) = match kind {
                    'T' => (&f_title, &s_title, &ink, 0.0, 4.0),
                    'S' => (&f_small, &s_sub, &grey, 0.0, 18.0),
                    'H' => (&f_small, &s_head, &grey, 14.0, 4.0),
                    _ => (&f_text, &s_text, &ink, 0.0, 8.0),
                };
                let total = unsafe {
                    CFAttributedStringReplaceString(as_ref.as_mut(), CFRange { location: 0, length: 0 }, body.as_ptr());
                    let total = CFAttributedStringGetLength(as_ref.as_ptr());
                    let full = CFRange { location: 0, length: total };
                    CFAttributedStringSetAttribute(as_ref.as_mut(), full, kCTFontAttributeName, f.as_ptr());
                    CFAttributedStringSetAttribute(as_ref.as_mut(), full, kCTParagraphStyleAttributeName, st.as_ptr());
                    CFAttributedStringSetAttribute(as_ref.as_mut(), full, kCTForegroundColorAttributeName, col.as_ptr());
                    total
                };
                // SAFETY: `as_ref` is a valid `CFAttributedStringRef`.
                let Some(fs) = Cf::new(unsafe { CTFramesetterCreateWithAttributedString(as_ref.as_ptr()) }) else {
                    continue;
                };
                let mut pos: CFIndex = 0;
                if open && y < top {
                    y -= before;
                }
                while pos < total && page < 20_000 {
                    if !open || y - bottom < 20.0 {
                        if open {
                            draw_number(ctx.as_mut(), page, &f_small, &grey);
                            // SAFETY: ends the currently open PDF page.
                            unsafe { CGPDFContextEndPage(ctx.as_mut()) };
                        }
                        // SAFETY: starts a new PDF page in `ctx`.
                        unsafe { CGPDFContextBeginPage(ctx.as_mut(), ptr::null()) };
                        page += 1;
                        open = true;
                        y = top;
                    }
                    // SAFETY: creates a path for the remaining page rect.
                    let Some(path) = Cf::new(unsafe { CGPathCreateMutable() }) else { break };
                    unsafe {
                        CGPathAddRect(
                            path.as_mut(),
                            ptr::null(),
                            CGRect { origin: CGPoint { x: left, y: bottom }, size: CGSize { width, height: y - bottom } },
                        );
                    }
                    // SAFETY: `fs` and `path` are valid; `pos < total`.
                    let Some(fr) = Cf::new(unsafe {
                        CTFramesetterCreateFrame(fs.as_ptr(), CFRange { location: pos, length: 0 }, path.as_mut(), ptr::null())
                    }) else {
                        break;
                    };
                    // SAFETY: `fr` is a valid `CTFrameRef`.
                    let vis = unsafe { CTFrameGetVisibleStringRange(fr.as_ptr()) };
                    if vis.length <= 0 {
                        if y == top {
                            break;
                        }
                        y = bottom;
                        continue;
                    }
                    // SAFETY: draws `fr` into open PDF page and measures laid-out height.
                    let used = unsafe {
                        CTFrameDraw(fr.as_ptr(), ctx.as_mut());
                        CTFramesetterSuggestFrameSizeWithConstraints(
                            fs.as_ptr(),
                            vis,
                            ptr::null(),
                            CGSize { width, height: CGFloat::MAX },
                            ptr::null_mut(),
                        )
                    };
                    pos += vis.length;
                    y -= used.height;
                    if pos < total {
                        y = bottom;
                    }
                }
                y -= after;
            }

            if open {
                draw_number(ctx.as_mut(), page, &f_small, &grey);
                // SAFETY: closes the final PDF page.
                unsafe { CGPDFContextEndPage(ctx.as_mut()) };
            }
            // SAFETY: flushes the PDF stream into `cons`/`out` before `ctx` drops.
            unsafe { CGPDFContextClose(ctx.as_mut()) };
        }

        // SAFETY: `ctx` is closed and dropped; `out` contains the finalized PDF bytes.
        let n = unsafe { CFDataGetLength(out.as_ptr()) };
        if n <= 0 {
            return Err("the PDF was not made".into());
        }
        let len = n as usize;
        // SAFETY: `CFDataGetBytePtr` returns `len` valid readable bytes; we wipe `CFMutableData` right after copy.
        let pdf = unsafe { std::slice::from_raw_parts(CFDataGetBytePtr(out.as_ptr()), len) }.to_vec();
        // SAFETY: `out` is a mutable CFData with `len` bytes.
        unsafe {
            let mp = CFDataGetMutableBytePtr(out.as_mut());
            if !mp.is_null() {
                crate::ffi::wipe::bytes(std::slice::from_raw_parts_mut(mp, len));
            }
        }
        Ok(pdf)
    }
}

/// A PDF of the blocks, right to left, in the given font (a font file's bytes; empty: the system's).
#[cfg(target_os = "macos")]
pub fn farsi_pdf(blocks: &[Block], font: &[u8]) -> Result<Vec<u8>, String> {
    mac::farsi_pdf(blocks, font)
}

#[cfg(all(test, target_os = "macos"))]
mod tests {
    use super::*;

    #[test]
    fn coretext_farsi_pdf_generates_valid_pdf() {
        let font = std::fs::read("web/Vazirmatn.woff2").unwrap_or_default();
        let blocks = [
            Block::Title("کتاب\u{200c}خوان"),
            Block::Subtitle("آزمایش تولید پی\u{200c}دی\u{200c}اف فارسی"),
            Block::Heading("صفحه ۱"),
            Block::Paragraph("ماهی سیاه کوچولو راه افتاد و در جویبار روشن شنا کرد."),
        ];
        let pdf = farsi_pdf(&blocks, &font).expect("farsi_pdf should succeed");
        assert!(pdf.starts_with(b"%PDF-"), "output must start with %PDF-");
        assert!(pdf.len() > 500, "PDF too small: {}", pdf.len());
    }
}
