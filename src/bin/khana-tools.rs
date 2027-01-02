//! Pure-Rust build, font conversion, API-level verification, and APK integrity helpers.

use std::collections::{BTreeSet, HashMap, HashSet};
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::process::{Command, ExitCode};

/// API > 26 calls that are explicitly guarded behind `Build.VERSION.SDK_INT` checks in Kotlin.
const GUARDED_CALLS: &[&str] = &[
    "android/app/Activity.getMainExecutor",
    "android/content/Context.getMainExecutor",
    "android/content/ClipboardManager.clearPrimaryClip",
    "android/content/pm/PackageInfo.getLongVersionCode",
    "android/app/Service.startForeground",
    "android/media/AudioAttributes$Builder.setAllowedCapturePolicy",
    "android/os/PowerManager.addThermalStatusListener",
    "android/os/PowerManager.getCurrentThermalStatus",
    "android/view/Window.getInsetsController",
    "android/view/WindowInsets.getInsets",
    "android/view/WindowInsets$Type.displayCutout",
    "android/view/WindowInsets$Type.ime",
    "android/view/WindowInsets$Type.systemBars",
    "android/view/WindowInsetsController.hide",
    "android/view/WindowInsetsController.show",
    "android/view/WindowInsetsController.setSystemBarsAppearance",
    "android/view/WindowInsetsController.setSystemBarsBehavior",
    "android/webkit/WebView.setImportantForContentCapture",
    "android/widget/EditText.setImportantForContentCapture",
    "android/media/AudioTrack.setStartThresholdInFrames",
    "android/app/Activity.getOnBackInvokedDispatcher",
    "android/window/OnBackInvokedDispatcher.registerOnBackInvokedCallback",
    "android/content/Intent.getParcelableExtra",
    "android/webkit/WebSettings.setAlgorithmicDarkeningAllowed",
    "android/view/View.setAccessibilityDataSensitive",
    "android/widget/LinearLayout.setAccessibilityDataSensitive",
];

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().collect();
    if args.len() < 2 {
        usage();
        return ExitCode::FAILURE;
    }
    let res = match args[1].as_str() {
        "check-calls" => {
            if args.len() != 6 {
                Err("usage: khana-tools check-calls <dexdump> <api-versions.xml> <classes.dex> <min-api>".into())
            } else {
                let oldest: u32 = args[5].parse().unwrap_or(0);
                check_calls(&args[2], &args[3], &args[4], oldest)
            }
        }
        "verify-apk" => {
            if args.len() != 3 {
                Err("usage: khana-tools verify-apk <file.apk>".into())
            } else {
                verify_apk(&args[2])
            }
        }
        #[cfg(target_os = "macos")]
        "woff2-to-ttf" => {
            if args.len() != 4 {
                Err("usage: khana-tools woff2-to-ttf <in.woff2> <out.ttf>".into())
            } else {
                mac_tools::woff2_to_ttf(&args[2], &args[3])
            }
        }
        #[cfg(target_os = "macos")]
        "render-gray" => {
            if args.len() == 4 && args[3] == "scan" {
                mac_tools::render_gray_scan(&args[2])
            } else if args.len() == 5 {
                let page: usize = args[3].parse().unwrap_or(0);
                mac_tools::render_gray_page(&args[2], page, &args[4])
            } else {
                Err("usage: khana-tools render-gray <file.pdf> scan | <N> <out.gray>".into())
            }
        }
        other => Err(format!("unknown subcommand: {other}")),
    };
    match res {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("{e}");
            ExitCode::FAILURE
        }
    }
}

fn usage() {
    eprintln!("usage: khana-tools <check-calls|verify-apk|woff2-to-ttf|render-gray> ...");
}

struct ApiClass {
    since: u32,
    methods: HashMap<String, u32>,
    supers: Vec<String>,
}

fn parse_api_num(s: &str) -> u32 {
    s.split('.').next().and_then(|v| v.parse().ok()).unwrap_or(1)
}

fn since_of(known: &HashMap<String, ApiClass>, cls: &str, method: &str, depth: u32) -> Option<u32> {
    if depth > 32 {
        return None;
    }
    let c = known.get(cls)?;
    if let Some(&m_since) = c.methods.get(method) {
        return Some(c.since.max(m_since));
    }
    c.supers
        .iter()
        .filter_map(|sup| since_of(known, sup, method, depth + 1))
        .min()
        .map(|n| c.since.max(n))
}

fn check_calls(dexdump: &str, versions_xml: &str, dex: &str, oldest: u32) -> Result<(), String> {
    if oldest == 0 {
        return Err("invalid min API level".into());
    }
    let xml = std::fs::read_to_string(versions_xml).map_err(|e| format!("read {versions_xml}: {e}"))?;
    let doc = roxmltree::Document::parse(&xml).map_err(|e| format!("parse {versions_xml}: {e}"))?;
    let mut known: HashMap<String, ApiClass> = HashMap::new();
    for node in doc.root_element().children().filter(|n| n.has_tag_name("class")) {
        let Some(name) = node.attribute("name") else { continue };
        let first = node.attribute("since").map(parse_api_num).unwrap_or(1);
        let mut methods = HashMap::new();
        let mut supers = Vec::new();
        for child in node.children() {
            if child.has_tag_name("method") {
                if let Some(mname) = child.attribute("name") {
                    let ms = child.attribute("since").map(parse_api_num).unwrap_or(first);
                    methods.insert(mname.to_string(), ms);
                }
            } else if (child.has_tag_name("extends") || child.has_tag_name("implements"))
                && let Some(sname) = child.attribute("name")
            {
                supers.push(sname.to_string());
            }
        }
        known.insert(name.to_string(), ApiClass { since: first, methods, supers });
    }

    let out = Command::new(dexdump)
        .args(["-d", dex])
        .output()
        .map_err(|e| format!("run {dexdump}: {e}"))?;
    if !out.status.success() {
        return Err(format!("{dexdump} failed with status {}", out.status));
    }
    let dump = String::from_utf8_lossy(&out.stdout);
    let guarded: HashSet<&str> = GUARDED_CALLS.iter().copied().collect();
    let mut calls = 0usize;
    let mut bad = BTreeSet::new();

    for line in dump.lines() {
        let Some(inv) = line.find("invoke-") else { continue };
        let rest = &line[inv..];
        let Some(comma) = rest.find(", L") else { continue };
        let target = &rest[comma + 3..];
        let Some(semi) = target.find(";.") else { continue };
        let cls = &target[..semi];
        let after_cls = &target[semi + 2..];
        let Some(colon) = after_cls.find(":(") else { continue };
        let mname = &after_cls[..colon];
        let sig_rest = &after_cls[colon + 1..];
        let sig = sig_rest.split_whitespace().next().unwrap_or("");
        calls += 1;
        let full_m = format!("{mname}{sig}");
        if let Some(n) = since_of(&known, cls, &full_m, 0)
            && n > oldest
            && !guarded.contains(format!("{cls}.{mname}").as_str())
        {
            bad.insert(format!("Android API {n}: {}.{mname}{sig}", cls.replace('/', ".")));
        }
    }

    if calls == 0 {
        return Err("no calls found: is this a program?".into());
    }
    if !bad.is_empty() {
        let list: Vec<String> = bad.into_iter().collect();
        return Err(format!(
            "THESE CALLS DO NOT EXIST ON THE OLDEST ANDROID (API {oldest}):\n  {}",
            list.join("\n  ")
        ));
    }
    println!("{calls} calls, none missing on Android API {oldest}");
    Ok(())
}

fn verify_apk(apk_path: &str) -> Result<(), String> {
    let mut raw = File::open(apk_path).map_err(|e| format!("open {apk_path}: {e}"))?;
    let mut archive = zip::ZipArchive::new(File::open(apk_path).map_err(|e| format!("open {apk_path}: {e}"))?)
        .map_err(|e| format!("invalid zip {apk_path}: {e}"))?;

    let mut names = HashSet::new();
    for i in 0..archive.len() {
        let entry = archive.by_index_raw(i).map_err(|e| format!("zip entry {i}: {e}"))?;
        let name = entry.name().map_err(|e| format!("zip name {i}: {e}"))?.into_owned();
        if name.ends_with(".gguf.so") {
            if entry.compression() != zip::CompressionMethod::Stored {
                return Err(format!("THE MODEL IS COMPRESSED INSIDE THE APK: {name}"));
            }
            let data_offset = entry.data_start().ok_or_else(|| format!("missing data_start for {name}"))?;
            if data_offset % 16_384 != 0 {
                return Err(format!("THE MODEL IS NOT 16KB ALIGNED: {name} at {data_offset}"));
            }
            let mut magic = [0u8; 4];
            raw.seek(SeekFrom::Start(data_offset))
                .and_then(|_| raw.read_exact(&mut magic))
                .map_err(|e| format!("read {name}: {e}"))?;
            if &magic != b"GGUF" {
                return Err(format!("THE MODEL DOES NOT START WITH GGUF: {name} at {data_offset}"));
            }
        }
        names.insert(name);
    }

    for req in [
        "assets/app/web/pdfjs/polyfill.js",
        "assets/app/web/pdfjs/worker.mjs",
        "assets/app/web/pdfjs/frame.mjs",
        "assets/app/web/pdfjs/frame.html",
        "assets/fonts/Vazirmatn.ttf",
    ] {
        if !names.contains(req) {
            return Err(format!("MISSING ASSET IN APK: {req}"));
        }
    }
    for banned in [
        "assets/app/web/fish-slim.png",
        "assets/app/web/app.js",
        "assets/app/web/android.js",
        "assets/app/web/index.html",
    ] {
        if names.contains(banned) {
            return Err(format!("FORBIDDEN WEB-UI ASSET IN NATIVE ANDROID APK: {banned}"));
        }
    }
    println!("APK verified ({} entries): {apk_path}", names.len());
    Ok(())
}

#[cfg(target_os = "macos")]
mod mac_tools {
    use objc2::rc::{autoreleasepool, Allocated, Retained};
    use objc2::runtime::{AnyClass, AnyObject};
    use objc2::msg_send;
    use objc2_foundation::{NSRect, NSString, NSURL};
    use std::ffi::{c_void, CStr};
    use std::ptr::{self, NonNull};

    type CFIndex = isize;
    type CFTypeRef = *const c_void;
    type CFDataRef = *const c_void;
    type CFArrayRef = *const c_void;
    type CTFontDescriptorRef = *const c_void;
    type CTFontRef = *const c_void;
    type CGColorSpaceRef = *const c_void;
    type CGContextRef = *mut c_void;

    #[repr(C)]
    #[derive(Copy, Clone)]
    struct CGPoint {
        x: f64,
        y: f64,
    }
    #[repr(C)]
    #[derive(Copy, Clone)]
    struct CGSize {
        width: f64,
        height: f64,
    }
    #[repr(C)]
    #[derive(Copy, Clone)]
    struct CGRect {
        origin: CGPoint,
        size: CGSize,
    }

    #[link(name = "CoreFoundation", kind = "framework")]
    unsafe extern "C" {
        fn CFRelease(cf: CFTypeRef);
        fn CFDataCreate(allocator: CFTypeRef, bytes: *const u8, length: CFIndex) -> CFDataRef;
        fn CFDataGetLength(data: CFDataRef) -> CFIndex;
        fn CFDataGetBytePtr(data: CFDataRef) -> *const u8;
        fn CFArrayGetCount(arr: CFArrayRef) -> CFIndex;
        fn CFArrayGetValueAtIndex(arr: CFArrayRef, idx: CFIndex) -> *const c_void;
    }

    #[link(name = "CoreText", kind = "framework")]
    unsafe extern "C" {
        fn CTFontManagerCreateFontDescriptorFromData(data: CFDataRef) -> CTFontDescriptorRef;
        fn CTFontCreateWithFontDescriptor(desc: CTFontDescriptorRef, size: f64, matrix: *const c_void) -> CTFontRef;
        fn CTFontCopyAvailableTables(font: CTFontRef, options: u32) -> CFArrayRef;
        fn CTFontCopyTable(font: CTFontRef, tag: u32, options: u32) -> CFDataRef;
    }

    #[link(name = "CoreGraphics", kind = "framework")]
    unsafe extern "C" {
        fn CGColorSpaceCreateDeviceGray() -> CGColorSpaceRef;
        fn CGBitmapContextCreate(
            data: *mut c_void,
            width: usize,
            height: usize,
            bits_per_component: usize,
            bytes_per_row: usize,
            space: CGColorSpaceRef,
            bitmap_info: u32,
        ) -> CGContextRef;
        fn CGContextSetGrayFillColor(ctx: CGContextRef, gray: f64, alpha: f64);
        fn CGContextFillRect(ctx: CGContextRef, rect: CGRect);
        fn CGContextScaleCTM(ctx: CGContextRef, sx: f64, sy: f64);
    }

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
            // SAFETY: owned CF/CG/CT handle.
            unsafe { CFRelease(self.0.as_ptr()) };
        }
    }

    fn sfnt_checksum(d: &[u8]) -> u32 {
        let mut s = 0u32;
        for chunk in d.chunks(4) {
            let mut b = [0u8; 4];
            b[..chunk.len()].copy_from_slice(chunk);
            s = s.wrapping_add(u32::from_be_bytes(b));
        }
        s
    }

    pub fn woff2_to_ttf(in_path: &str, out_path: &str) -> Result<(), String> {
        let raw = std::fs::read(in_path).map_err(|e| format!("read {in_path}: {e}"))?;
        let cf_len = CFIndex::try_from(raw.len()).map_err(|_| "font too large")?;
        // SAFETY: `raw` is alive through `CFDataCreate`; all CF/CT handles drop via `Cf`.
        let data = Cf::new(unsafe { CFDataCreate(ptr::null(), raw.as_ptr(), cf_len) }).ok_or("CFDataCreate failed")?;
        let desc = Cf::new(unsafe { CTFontManagerCreateFontDescriptorFromData(data.as_ptr()) }).ok_or("not a valid font")?;
        let font = Cf::new(unsafe { CTFontCreateWithFontDescriptor(desc.as_ptr(), 12.0, ptr::null()) }).ok_or("font init failed")?;
        let arr = Cf::new(unsafe { CTFontCopyAvailableTables(font.as_ptr(), 0) }).ok_or("no font tables")?;

        let count = unsafe { CFArrayGetCount(arr.as_ptr()) };
        let mut tags: Vec<u32> = (0..count)
            .map(|i| unsafe { CFArrayGetValueAtIndex(arr.as_ptr(), i) as usize as u32 })
            .collect();
        tags.sort_unstable();

        let mut tables: Vec<(u32, Vec<u8>)> = Vec::with_capacity(tags.len());
        for t in tags {
            if let Some(td) = Cf::new(unsafe { CTFontCopyTable(font.as_ptr(), t, 0) }) {
                let n = unsafe { CFDataGetLength(td.as_ptr()) };
                if n > 0 {
                    let bytes = unsafe { std::slice::from_raw_parts(CFDataGetBytePtr(td.as_ptr()), n as usize) }.to_vec();
                    tables.push((t, bytes));
                }
            }
        }

        if tables.is_empty() {
            return Err("no font tables found in WOFF2".into());
        }
        let n = u16::try_from(tables.len()).map_err(|_| "too many tables")?;
        let (mut pow2, mut log2) = (1u16, 0u16);
        while pow2.saturating_mul(2) <= n {
            pow2 *= 2;
            log2 += 1;
        }
        let has_cff = tables.iter().any(|(t, _)| *t == 0x4346_4620);
        let mut head = Vec::with_capacity(12 + 16 * tables.len());
        head.extend_from_slice(&(if has_cff { 0x4F54_544Fu32 } else { 0x0001_0000u32 }).to_be_bytes());
        head.extend_from_slice(&n.to_be_bytes());
        head.extend_from_slice(&(pow2 * 16).to_be_bytes());
        head.extend_from_slice(&log2.to_be_bytes());
        head.extend_from_slice(&(n * 16 - pow2 * 16).to_be_bytes());

        let mut body = Vec::new();
        let mut head_at: Option<usize> = None;
        for (t, mut d) in tables {
            let offset = 12 + 16 * usize::from(n) + body.len();
            if t == 0x6865_6164 && d.len() >= 12 {
                head_at = Some(offset);
                d[8..12].copy_from_slice(&0u32.to_be_bytes());
            }
            head.extend_from_slice(&t.to_be_bytes());
            head.extend_from_slice(&sfnt_checksum(&d).to_be_bytes());
            head.extend_from_slice(&(offset as u32).to_be_bytes());
            head.extend_from_slice(&(d.len() as u32).to_be_bytes());
            body.extend_from_slice(&d);
            while body.len() % 4 != 0 {
                body.push(0);
            }
        }

        let mut out = head;
        out.extend_from_slice(&body);
        if let Some(at) = head_at
            && at + 12 <= out.len()
        {
            let adj = 0xB1B0_AFBAu32.wrapping_sub(sfnt_checksum(&out));
            out[at + 8..at + 12].copy_from_slice(&adj.to_be_bytes());
        }
        std::fs::write(out_path, &out).map_err(|e| format!("write {out_path}: {e}"))?;
        println!("{n} tables, {} bytes", out.len());
        Ok(())
    }

    fn load_pdfkit() -> Result<&'static AnyClass, String> {
        const PATH: &CStr = c"/System/Library/Frameworks/PDFKit.framework/PDFKit";
        // SAFETY: loads the system PDFKit framework once when `render-gray` is run.
        let handle = unsafe { libc::dlopen(PATH.as_ptr(), libc::RTLD_LAZY) };
        if handle.is_null() {
            return Err("could not load PDFKit.framework".into());
        }
        AnyClass::get(c"PDFDocument").ok_or_else(|| "PDFDocument class not found".into())
    }

    fn open_pdf_doc(pdf_path: &str) -> Result<Retained<AnyObject>, String> {
        let cls = load_pdfkit()?;
        let ns_path = NSString::from_str(pdf_path);
        let url = NSURL::fileURLWithPath(&ns_path);
        // SAFETY: standard `[[PDFDocument alloc] initWithURL:]`.
        unsafe {
            let alloc: Allocated<AnyObject> = msg_send![cls, alloc];
            let doc: Option<Retained<AnyObject>> = msg_send![alloc, initWithURL: &*url];
            doc.ok_or_else(|| format!("cannot open {pdf_path}"))
        }
    }

    pub fn render_gray_scan(pdf_path: &str) -> Result<(), String> {
        autoreleasepool(|_| {
            let doc = open_pdf_doc(pdf_path)?;
            // SAFETY: `pageCount`, `pageAtIndex:`, and `string` are standard PDFKit selectors.
            unsafe {
                let count: usize = msg_send![&*doc, pageCount];
                let mut empty = Vec::new();
                for i in 0..count.min(60) {
                    let page: Option<Retained<AnyObject>> = msg_send![&*doc, pageAtIndex: i];
                    let text = page
                        .and_then(|p| {
                            let s: Option<Retained<NSString>> = msg_send![&*p, string];
                            s.map(|ns| ns.to_string())
                        })
                        .unwrap_or_default();
                    if text.trim().is_empty() {
                        empty.push((i + 1).to_string());
                    }
                }
                println!("pages {count}; without text: {}", empty.join(" "));
            }
            Ok(())
        })
    }

    pub fn render_gray_page(pdf_path: &str, page_num: usize, out_path: &str) -> Result<(), String> {
        if page_num == 0 {
            return Err("page number must be >= 1".into());
        }
        autoreleasepool(|_| {
            let doc = open_pdf_doc(pdf_path)?;
            // SAFETY: standard PDFKit + CoreGraphics grayscale rendering.
            unsafe {
                let page: Option<Retained<AnyObject>> = msg_send![&*doc, pageAtIndex: page_num - 1];
                let page = page.ok_or_else(|| format!("page {page_num} out of range"))?;
                // kPDFDisplayBoxMediaBox = 0
                let bounds: NSRect = msg_send![&*page, boundsForBox: 0isize];
                let scale = 250.0 / 72.0;
                let w = (bounds.size.width * scale) as usize;
                let h = (bounds.size.height * scale) as usize;
                if w == 0 || h == 0 || w.checked_mul(h).is_none() {
                    return Err("invalid page dimensions".into());
                }
                let mut px = vec![255u8; w * h];
                let cs = Cf::new(CGColorSpaceCreateDeviceGray()).ok_or("colorspace failed")?;
                let ctx = Cf::new(CGBitmapContextCreate(px.as_mut_ptr().cast(), w, h, 8, w, cs.as_ptr(), 0))
                    .ok_or("bitmap context failed")?;
                CGContextSetGrayFillColor(ctx.as_mut(), 1.0, 1.0);
                CGContextFillRect(
                    ctx.as_mut(),
                    CGRect { origin: CGPoint { x: 0.0, y: 0.0 }, size: CGSize { width: w as f64, height: h as f64 } },
                );
                CGContextScaleCTM(ctx.as_mut(), scale, scale);
                let () = msg_send![&*page, drawWithBox: 0isize, toContext: ctx.as_mut()];
                drop(ctx);
                let mut out = Vec::with_capacity(8 + px.len());
                out.extend_from_slice(&(w as u32).to_le_bytes());
                out.extend_from_slice(&(h as u32).to_le_bytes());
                out.extend_from_slice(&px);
                std::fs::write(out_path, &out).map_err(|e| format!("write {out_path}: {e}"))?;
                println!("{w}x{h}");
            }
            Ok(())
        })
    }
}
