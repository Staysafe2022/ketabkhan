
use khana::app::App;
use muda::accelerator::{Accelerator, Code, Modifiers};
use muda::{MenuEvent, MenuItem};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use tao::event::{Event, WindowEvent};
use tao::event_loop::{ControlFlow, EventLoopBuilder};
use tao::window::WindowBuilder;
use wry::http::{header, Request, Response};
use wry::{WebViewBuilder, WebViewBuilderExtDarwin};

const NO_WEBRTC_JS: &str = concat!(
    "for (const k of ['RTCPeerConnection','webkitRTCPeerConnection','RTCDataChannel','RTCSessionDescription','RTCIceCandidate','WebSocket','WebTransport','EventSource']) ",
    "{ try { Object.defineProperty(window, k, { value: undefined, configurable: false, writable: false }); } catch (_) {} }\n",
    "try { if (navigator.sendBeacon) Object.defineProperty(navigator, 'sendBeacon', { value: () => false, configurable: false, writable: false }); } catch (_) {}\n",
);

const START_URL: &str = "khana://reader/";

const PDF_URL: &str = "khanapdf://pdf/pdfjs/frame.html";

const MENU_COMMANDS: &[&str] = &[
    "speed-down", "speed-up", "speed-reset", "settings", "mp3", "pdf", "font-up", "font-down",
    "speak-ui", "where", "book-search", "mark-here", "marks", "contents", "go-page", "skip-back", "skip-fwd", "chapter-prev", "chapter-next", "playpause",
];

fn item(id: &str, text: &str, mods: Modifiers, key: Code) -> MenuItem {
    MenuItem::with_id(id, text, true, Some(Accelerator::new(mods, key)))
}

fn menu() -> muda::Menu {
    use muda::{Menu, PredefinedMenuItem, Submenu};
    let cmd = Modifiers::META;
    let m = Menu::new();
    let app = Submenu::new("Ketab Khan", true);
    let _ = app.append_items(&[
        &item("settings", "تنظیمات…", cmd, Code::Comma),
        &PredefinedMenuItem::separator(),
        &PredefinedMenuItem::hide(None),
        &PredefinedMenuItem::hide_others(None),
        &PredefinedMenuItem::separator(),
        &PredefinedMenuItem::quit(None),
    ]);
    let file = Submenu::new("پرونده", true);
    let _ = file.append_items(&[
        &item("mp3", "ذخیره‌ی صدا…", cmd, Code::KeyS),
        &item("pdf", "ذخیره‌ی ترجمه‌ی فارسی به صورت PDF…", cmd | Modifiers::SHIFT, Code::KeyS),
    ]);
    let edit = Submenu::new("ویرایش", true);
    let _ = edit.append_items(&[
        &PredefinedMenuItem::undo(None),
        &PredefinedMenuItem::redo(None),
        &PredefinedMenuItem::separator(),
        &PredefinedMenuItem::cut(None),
        &PredefinedMenuItem::copy(None),
        &PredefinedMenuItem::paste(None),
        &PredefinedMenuItem::select_all(None),
    ]);
    let speed = Submenu::new("سرعت", true);
    let _ = speed.append_items(&[
        &item("speed-down", "آهسته‌تر", cmd, Code::BracketLeft),
        &item("speed-up", "تندتر", cmd, Code::BracketRight),
        &PredefinedMenuItem::separator(),
        &item("speed-reset", "سرعت عادی", cmd, Code::Digit0),
    ]);
    let view = Submenu::new("نما", true);
    let _ = view.append_items(&[
        &item("font-up", "متن بزرگ‌تر", cmd, Code::Equal),
        &item("font-down", "متن کوچک‌تر", cmd, Code::Minus),
        &PredefinedMenuItem::separator(),
        &PredefinedMenuItem::fullscreen(None),
    ]);
    // for someone who cannot see the screen: the spoken buttons (⌘⇧V works on every Mac keyboard, unlike F2),
    // where am I, the whole book's search, and moving by the chosen step or by chapter (those keys are the page's:
    // Option and an arrow also move the cursor by a word in a text box, so the menu does not take them)
    let access = Submenu::new("دسترس‌پذیری", true);
    let _ = access.append_items(&[
        &item("speak-ui", "گفتن دکمه‌ها با صدای فارسی", cmd | Modifiers::SHIFT, Code::KeyV),
        &item("where", "کجا هستم؟", cmd, Code::KeyI),
        &item("book-search", "جست‌وجو در کل کتاب…", cmd | Modifiers::SHIFT, Code::KeyF),
        &item("contents", "فهرست فصل‌ها…", cmd, Code::KeyL),
        &item("go-page", "رفتن به صفحه…", cmd, Code::KeyG),
        &item("mark-here", "نشانه برای همین جا", cmd, Code::KeyD),
        &item("marks", "فهرست نشانه‌ها…", cmd | Modifiers::SHIFT, Code::KeyD),
        &PredefinedMenuItem::separator(),
        &MenuItem::with_id("playpause", "خواندن یا مکث", true, None),
        &MenuItem::with_id("skip-back", "برگشت به عقب (Option و فلش راست)", true, None),
        &MenuItem::with_id("skip-fwd", "رفتن به جلو (Option و فلش چپ)", true, None),
        &MenuItem::with_id("chapter-prev", "فصل قبل (Option و فلش بالا)", true, None),
        &MenuItem::with_id("chapter-next", "فصل بعد (Option و فلش پایین)", true, None),
    ]);
    let window = Submenu::new("پنجره", true);
    let _ = window.append_items(&[&PredefinedMenuItem::minimize(None), &PredefinedMenuItem::close_window(None)]);
    let _ = m.append_items(&[&app, &file, &edit, &speed, &view, &access, &window]);
    m
}

enum UserEvent {
    Menu(MenuEvent),
    // the Mac's media keys and headphone buttons
    Remote(&'static str),
    PageGone,
    PdfGone,
    ResetPdf,
}

fn dead_end_proxy() -> Option<wry::ProxyConfig> {
    let major = khana::ffi::network_guard::macos_major_version();
    (major >= 14).then(|| wry::ProxyConfig::Http(wry::ProxyEndpoint { host: "127.0.0.1".into(), port: "1".into() }))
}

/// Checks lock state (ticking idle timeout) and runs full host cleanup on any transition into locked state,
/// regardless of whether the transition occurred in an HTTP handler, menu/media event, or permission check.
fn sync_host_lock(
    app: &App,
    host_locked: &AtomicBool,
    bridge: &khana::pdfview::Bridge,
    pdf_reset: &tao::event_loop::EventLoopProxy<UserEvent>,
) -> bool {
    let locked = app.locked();
    let was = host_locked.swap(locked, Ordering::SeqCst);
    if locked && !was {
        khana::ffi::network_guard::clear_transient();
        khana::ffi::nowplaying::set_state("stopped");
        bridge.cancel_password();
        bridge.reset();
        let _ = pdf_reset.send_event(UserEvent::ResetPdf);
        khana::ffi::network_guard::set_window_sharing(false);
    }
    locked
}

pub fn run() {
    khana::ffi::lower_priority();
    std::thread::spawn(|| loop {
        khana::tts::set_heat(khana::mac::heat_level());
        if let Some((percent, charging)) = khana::mac::battery() {
            khana::tts::set_power(percent, charging);
        }
        std::thread::sleep(std::time::Duration::from_secs(15));
    });
    let app = Arc::new(App::new(khana::engines::engines()));
    khana::ffi::network_guard::protect_data_dir(&khana::app::data_dir());
    let web = khana::vocab::web_dir();

    let event_loop = EventLoopBuilder::<UserEvent>::with_user_event().build();
    let m = menu();
    m.init_for_nsapp();
    let proxy = event_loop.create_proxy();
    MenuEvent::set_event_handler(Some(move |e: MenuEvent| {
        let _ = proxy.send_event(UserEvent::Menu(e));
    }));
    let window = WindowBuilder::new()
        .with_title("Ketab Khan")
        .with_inner_size(tao::dpi::LogicalSize::new(1100.0, 820.0))
        .with_min_inner_size(tao::dpi::LogicalSize::new(420.0, 560.0))
        .build(&event_loop)
        .expect("window");
    // Enforce window screen-capture protection immediately before any WebView content loads.
    {
        let allow_shots = !app.locked() && khana::app::load_settings().get("allowScreenshots").and_then(|v| v.as_bool()).unwrap_or(false);
        khana::ffi::network_guard::set_window_sharing(allow_shots);
    }

    // Fixed-size worker pools with bounded queues so a misbehaving WebView can never exhaust OS threads.
    struct WorkerPool {
        tx: std::sync::mpsc::SyncSender<Box<dyn FnOnce() + Send>>,
    }
    impl WorkerPool {
        fn new(name: &'static str, workers: usize, queue_cap: usize) -> Self {
            let (tx, rx) = std::sync::mpsc::sync_channel::<Box<dyn FnOnce() + Send>>(queue_cap);
            let rx = Arc::new(std::sync::Mutex::new(rx));
            for i in 0..workers {
                let rx = rx.clone();
                let _ = std::thread::Builder::new().name(format!("{name}-{i}")).spawn(move || {
                    loop {
                        let job = {
                            let g = rx.lock().unwrap_or_else(|e| e.into_inner());
                            g.recv()
                        };
                        match job {
                            Ok(f) => f(),
                            Err(_) => break,
                        }
                    }
                });
            }
            Self { tx }
        }
        fn try_run(&self, f: impl FnOnce() + Send + 'static) -> bool {
            self.tx.try_send(Box::new(f)).is_ok()
        }
    }
    let pdf_pool = Arc::new(WorkerPool::new("khana-pdf", 16, 64));
    let req_pool = Arc::new(WorkerPool::new("khana-req", 32, 128));

    let bridge = Arc::new(khana::pdfview::Bridge::default());
    let host_locked = Arc::new(AtomicBool::new(app.lock.is_locked()));
    let (a, b, web2, pdf_cap) = (app.clone(), bridge.clone(), web.clone(), pdf_pool.clone());
    let pdf_handler = move |_id: wry::WebViewId, req: Request<Vec<u8>>, responder: wry::RequestAsyncResponder| {
        let (a, b, web) = (a.clone(), b.clone(), web2.clone());
        let resp_box = std::sync::Arc::new(std::sync::Mutex::new(Some(responder)));
        let resp_run = resp_box.clone();
        if !pdf_cap.try_run(move || {
            let Some(responder) = resp_run.lock().unwrap_or_else(|e| e.into_inner()).take() else { return };
            let (method, path) = (req.method().as_str().to_string(), req.uri().path().to_string());
            let q = khana::app::query(req.uri().query().unwrap_or(""));
            let (status, ctype, headers, body) = if path.starts_with("/view/") {
                b.view(&method, &path, &q, req.body())
            } else if method == "GET" && path.starts_with("/pdfjs/") {
                let r = a.handle("GET", &path, "", None, &[], &web);
                let headers = r.headers.into_iter().filter(|(k, _)| k != "Access-Control-Allow-Origin")
                    .map(|(k, v)| if k == "Content-Security-Policy" {
                        // Keep `blob:` in script-src/worker-src: because `khanapdf:` is a non-special URL scheme,
                        // WHATWG URL.parse(...).origin is "null", so pdf.js wraps worker.mjs in a blob: Worker URL.
                        (k, v.replace("khana:", "khanapdf:")
                            .replace("frame-ancestors khanapdf:", "frame-ancestors 'none'"))
                    } else { (k, v) }).collect();
                (r.status, r.ctype, headers, r.body)
            } else {
                (404, "text/plain", Vec::new(), Vec::new())
            };
            let mut rb = Response::builder()
                .status(status)
                .header(header::CONTENT_TYPE, ctype)
                .header(header::CACHE_CONTROL, "no-store")
                .header("X-Content-Type-Options", "nosniff")
                .header("Referrer-Policy", "no-referrer")
                .header("Origin-Agent-Cluster", "?1")
                .header("Cross-Origin-Opener-Policy", "same-origin")
                .header("Cross-Origin-Resource-Policy", "same-origin");
            if !headers.iter().any(|(k, _)| k.eq_ignore_ascii_case("Content-Security-Policy")) {
                rb = rb.header("Content-Security-Policy", khana::app::FALLBACK_CSP);
            }
            if !headers.iter().any(|(k, _)| k.eq_ignore_ascii_case("Permissions-Policy")) {
                rb = rb.header("Permissions-Policy", khana::app::LOCKED_POWERS);
            }
            for (k, v) in &headers {
                rb = rb.header(k.as_str(), v.as_str());
            }
            responder.respond(rb.body(body).unwrap_or_else(|_| Response::builder().status(500).body(Vec::new()).unwrap_or_default()));
        })
            && let Some(r) = resp_box.lock().unwrap_or_else(|e| e.into_inner()).take()
        {
            r.respond(Response::builder().status(503).header(header::CACHE_CONTROL, "no-store").body(Vec::new()).unwrap_or_default());
        }
    };
    let a = app.clone();
    let b = bridge.clone();
    let hl_req = host_locked.clone();
    let pdf_reset = event_loop.create_proxy();
    let req_cap = req_pool.clone();
    let handler = move |_id: wry::WebViewId, req: Request<Vec<u8>>, responder: wry::RequestAsyncResponder| {
        let a = a.clone();
        let b = b.clone();
        let hl = hl_req.clone();
        let web = web.clone();
        let pdf_reset = pdf_reset.clone();
        let resp_box = std::sync::Arc::new(std::sync::Mutex::new(Some(responder)));
        let resp_run = resp_box.clone();
        if !req_cap.try_run(move || {
            let Some(responder) = resp_run.lock().unwrap_or_else(|e| e.into_inner()).take() else { return };
            let method = req.method().as_str().to_string();
            let path = req.uri().path().to_string();
            let qs = req.uri().query().unwrap_or("").to_string();
            let mut token = req.headers().get("X-Khana-Token").and_then(|v| v.to_str().ok()).map(|s| s.to_string());
            let mut req_body = req.into_body();
            let r = if path.starts_with("/pdfjs/") {
                // Site isolation: khana:// never serves untrusted pdf.js assets (macOS uses khanapdf://).
                khana::app::Reply { status: 404, ctype: "text/plain", body: Vec::new(), headers: Vec::new() }
            } else if method == "POST" && path == "/api/clip" && khana::app::token_ok(token.as_deref(), &a.token) {
                if sync_host_lock(&a, &hl, &b, &pdf_reset) {
                    khana::app::Reply { status: 423, ctype: "application/json", body: br#"{"error":"locked","locked":true}"#.to_vec(), headers: Vec::new() }
                } else if req_body.len() > 512 * 1024 {
                    khana::app::Reply { status: 413, ctype: "application/json", body: br#"{"error":"too large"}"#.to_vec(), headers: Vec::new() }
                } else {
                    let text = String::from_utf8_lossy(&req_body);
                    khana::ffi::network_guard::copy_transient(&text, 90);
                    khana::app::Reply { status: 200, ctype: "application/json", body: br#"{"ok":true}"#.to_vec(), headers: Vec::new() }
                }
            } else if method == "POST" && path == "/api/now_playing" && khana::app::token_ok(token.as_deref(), &a.token) {
                // (only whether something plays; the book's name is not given to the Mac's «Now Playing»)
                let state = serde_json::from_slice::<serde_json::Value>(&req_body).ok().and_then(|v| v.get("state").and_then(|s| s.as_str()).map(str::to_string)).unwrap_or_default();
                khana::ffi::nowplaying::set_state(if sync_host_lock(&a, &hl, &b, &pdf_reset) { "stopped" } else { state.as_str() });
                khana::app::Reply { status: 200, ctype: "application/json", body: br#"{"ok":true}"#.to_vec(), headers: Vec::new() }
            } else if method == "POST" && path == "/api/pdfview" && khana::app::token_ok(token.as_deref(), &a.token) && sync_host_lock(&a, &hl, &b, &pdf_reset) {
                khana::app::Reply { status: 423, ctype: "application/json", body: br#"{"error":"locked","locked":true}"#.to_vec(), headers: Vec::new() }
            } else if method == "POST" && path == "/api/pdfview" && khana::app::token_ok(token.as_deref(), &a.token) {
                let (status, ctype, headers, body) = b.call(&khana::app::query(&qs), &req_body);
                khana::app::Reply { status, ctype, body, headers }
            } else {
                a.handle(&method, &path, &qs, token.as_deref(), &req_body, &web)
            };
            if let Some(t) = token.as_mut() {
                khana::ffi::wipe::string(t);
            }
            khana::ffi::wipe::vec_u8(&mut req_body);
            let now_locked = sync_host_lock(&a, &hl, &b, &pdf_reset);
            if r.status == 423 || (method == "POST" && r.status == 200 && matches!(path.as_str(), "/api/close" | "/api/lock_now" | "/api/forget")) {
                khana::ffi::network_guard::clear_transient();
                if r.status == 423 || matches!(path.as_str(), "/api/lock_now" | "/api/forget") {
                    khana::ffi::nowplaying::set_state("stopped");
                    b.cancel_password();
                }
            }
            if now_locked || r.status == 423 || (method == "POST" && r.status == 200 && matches!(path.as_str(), "/api/settings" | "/api/unlock" | "/api/lock_upgrade" | "/api/lock_now" | "/api/forget")) {
                let allow_shots = !now_locked && khana::app::load_settings().get("allowScreenshots").and_then(|v| v.as_bool()).unwrap_or(false);
                khana::ffi::network_guard::set_window_sharing(allow_shots);
            }
            if r.status == 423 || (method == "POST" && r.status == 200 && matches!(path.as_str(), "/api/close" | "/api/lock_now" | "/api/forget")) {
                b.reset();
                let _ = pdf_reset.send_event(UserEvent::ResetPdf);
            }
            let mut b = Response::builder()
                .status(r.status)
                .header(header::CONTENT_TYPE, r.ctype)
                .header(header::CACHE_CONTROL, "no-store")
                .header("X-Content-Type-Options", "nosniff")
                .header("Referrer-Policy", "no-referrer")
                .header("Origin-Agent-Cluster", "?1")
                .header("Cross-Origin-Opener-Policy", "same-origin")
                .header("Cross-Origin-Resource-Policy", "same-origin");
            if !r.headers.iter().any(|(k, _)| k.eq_ignore_ascii_case("Content-Security-Policy")) {
                b = b.header("Content-Security-Policy", khana::app::FALLBACK_CSP);
            }
            if !r.headers.iter().any(|(k, _)| k.eq_ignore_ascii_case("Permissions-Policy")) {
                b = b.header("Permissions-Policy", khana::app::LOCKED_POWERS);
            }
            for (k, v) in &r.headers {
                b = b.header(k.as_str(), v.as_str());
            }
            let resp = b.body(r.body).unwrap_or_else(|_| Response::builder().status(500).body(Vec::new()).unwrap_or_default());
            responder.respond(resp);
        })
            && let Some(r) = resp_box.lock().unwrap_or_else(|e| e.into_inner()).take()
        {
            r.respond(Response::builder().status(503).header(header::CACHE_CONTROL, "no-store").body(Vec::new()).unwrap_or_default());
        }
    };
    // the Mac's media keys and headphone buttons, sent on as the menu's commands
    {
        let remote = std::sync::Mutex::new(event_loop.create_proxy());
        khana::ffi::nowplaying::install(move |cmd| {
            if let Ok(p) = remote.lock() {
                let _ = p.send_event(UserEvent::Remote(cmd));
            }
        });
    }
    let gone = event_loop.create_proxy();
    let app_perm = app.clone();
    let hl_perm = host_locked.clone();
    let b_perm = bridge.clone();
    let reset_perm = event_loop.create_proxy();
    let mut builder = WebViewBuilder::new()
        .with_initialization_script(format!("{NO_WEBRTC_JS}window.KHANA_PDF_VIEW = true;\n").as_str())
        .with_asynchronous_custom_protocol("khana".into(), handler)
        .with_incognito(true)
        .with_navigation_handler(|url| url == "khana://reader" || url == START_URL)
        .with_new_window_req_handler(|_url, _features| wry::NewWindowResponse::Deny)
        .with_download_started_handler(|_url, _path| false)
        .with_drag_drop_handler(|_e| false)
        .with_permission_handler(move |kind| match kind {
            wry::PermissionKind::Microphone if !sync_host_lock(&app_perm, &hl_perm, &b_perm, &reset_perm) => wry::PermissionResponse::Allow,
            _ => wry::PermissionResponse::Deny,
        })
        .with_devtools(cfg!(debug_assertions))
        // (hidden, minimised or behind another window, a page is put to sleep by the system after some ten seconds: a long book that
        // was being opened, or a sound file being made, stood still until the window was seen again)
        .with_background_throttling(wry::BackgroundThrottlingPolicy::Disabled)
        .with_on_web_content_process_terminate_handler(move || {
            let _ = gone.send_event(UserEvent::PageGone);
        })
        ;
    if let Some(p) = dead_end_proxy() {
        builder = builder.with_proxy_config(p);
    }
    let webview = builder.build(&window).expect("webview");
    khana::ffi::network_guard::install_reader(&webview);
    {
        let allow_shots = !app.locked() && khana::app::load_settings().get("allowScreenshots").and_then(|v| v.as_bool()).unwrap_or(false);
        khana::ffi::network_guard::set_window_sharing(allow_shots);
    }
    webview.load_url(START_URL).expect("load reader page");

    let pdf_gone = event_loop.create_proxy();
    let mut pdf_builder = WebViewBuilder::new()
        .with_initialization_script(NO_WEBRTC_JS)
        .with_asynchronous_custom_protocol("khanapdf".into(), pdf_handler)
        .with_incognito(true)
        .with_navigation_handler(|url| url == PDF_URL)
        .with_new_window_req_handler(|_url, _features| wry::NewWindowResponse::Deny)
        .with_download_started_handler(|_url, _path| false)
        .with_drag_drop_handler(|_e| true)
        .with_permission_handler(|_kind| wry::PermissionResponse::Deny)
        .with_devtools(false)
        .with_background_throttling(wry::BackgroundThrottlingPolicy::Disabled) // (nor pdf.js: a scan's next page is drawn while its book is read aloud)
        .with_focused(false)
        .with_bounds(wry::Rect { position: tao::dpi::LogicalPosition::new(-1.0, -1.0).into(), size: tao::dpi::LogicalSize::new(1.0, 1.0).into() })
        .with_on_web_content_process_terminate_handler(move || {
            let _ = pdf_gone.send_event(UserEvent::PdfGone);
        })
        ;
    if let Some(p) = dead_end_proxy() {
        pdf_builder = pdf_builder.with_proxy_config(p);
    }
    let pdfview = pdf_builder.build_as_child(&window).expect("pdf view");
    khana::ffi::network_guard::install_pdf(&pdfview);
    pdfview.load_url(PDF_URL).expect("load PDF frame");

    let cleaned = std::sync::Once::new();
    let cleanup = move |bridge: &khana::pdfview::Bridge, app: &App| {
        cleaned.call_once(|| {
            khana::ffi::network_guard::clear_transient();
            khana::ffi::nowplaying::set_state("stopped");
            bridge.reset();
            app.shutdown();
        });
    };
    let mut page_crash_at = std::time::Instant::now() - std::time::Duration::from_secs(60);
    let mut page_crash_count = 0u32;
    let mut pdf_crash_at = std::time::Instant::now() - std::time::Duration::from_secs(60);
    let mut pdf_crash_count = 0u32;
    let reset_loop = event_loop.create_proxy();
    event_loop.run(move |event, _, control_flow| {
        *control_flow = ControlFlow::Wait;
        match event {
            Event::UserEvent(UserEvent::Menu(e)) => {
                if sync_host_lock(&app, &host_locked, &bridge, &reset_loop) {
                    let _ = webview.evaluate_script("window.khanaLockHit && window.khanaLockHit();");
                } else {
                    let id = e.id.0.as_str();
                    if MENU_COMMANDS.contains(&id) {
                        let _ = webview.evaluate_script(&format!("window.khanaMenu && window.khanaMenu({id:?})"));
                    }
                }
            }
            Event::UserEvent(UserEvent::Remote(cmd)) => {
                if sync_host_lock(&app, &host_locked, &bridge, &reset_loop) {
                    khana::ffi::nowplaying::set_state("stopped");
                    let _ = webview.evaluate_script("window.khanaLockHit && window.khanaLockHit();");
                } else {
                    let _ = webview.evaluate_script(&format!("window.khanaMenu && window.khanaMenu({cmd:?})"));
                }
            }
            Event::UserEvent(UserEvent::PageGone) => {
                if page_crash_at.elapsed() < std::time::Duration::from_secs(15) {
                    page_crash_count += 1;
                } else {
                    page_crash_count = 1;
                }
                page_crash_at = std::time::Instant::now();
                if page_crash_count <= 3 {
                    eprintln!("the page's process ended; loading the page again");
                    let _ = webview.load_url(START_URL);
                } else {
                    eprintln!("the page's process ended repeatedly; pausing reload");
                }
            }
            Event::UserEvent(UserEvent::PdfGone) => {
                bridge.reset();
                if pdf_crash_at.elapsed() < std::time::Duration::from_secs(15) {
                    pdf_crash_count += 1;
                } else {
                    pdf_crash_count = 1;
                }
                pdf_crash_at = std::time::Instant::now();
                if pdf_crash_count <= 3 {
                    eprintln!("pdf.js's process ended; starting it again");
                    let _ = pdfview.load_url(PDF_URL);
                }
            }
            Event::UserEvent(UserEvent::ResetPdf) => {
                bridge.renew();
                let _ = pdfview.load_url(PDF_URL);
            }
            // Enforce "immediate lock" (timeout == 0) when window is minimized or hidden on macOS.
            Event::WindowEvent { event: WindowEvent::Focused(false), .. } => {
                if (window.is_minimized() || !window.is_visible()) && app.lock.is_immediate_lock() {
                    host_locked.store(true, Ordering::SeqCst);
                    app.lock_now_and_purge();
                    bridge.cancel_password();
                    bridge.reset();
                    bridge.renew();
                    let _ = pdfview.load_url(PDF_URL);
                    khana::ffi::network_guard::clear_transient();
                    khana::ffi::nowplaying::set_state("stopped");
                    khana::ffi::network_guard::set_window_sharing(false);
                    let _ = webview.evaluate_script("window.khanaLockHit && window.khanaLockHit();");
                }
            }
            // (Finder's «Open With», a file dropped on the Dock icon, `open -a`: only a file of this Mac, never a web address)
            Event::Opened { urls } => {
                app.opened.offer(urls.iter().filter(|u| u.scheme() == "file").filter_map(|u| u.to_file_path().ok()).collect());
                window.set_minimized(false);
                let _ = webview.evaluate_script("window.khanaOpened && window.khanaOpened()");
            }
            Event::WindowEvent { event: WindowEvent::CloseRequested, .. } => {
                cleanup(&bridge, &app);
                *control_flow = ControlFlow::Exit;
            }
            Event::LoopDestroyed => {
                cleanup(&bridge, &app);
            }
            _ => {}
        }
    });
}
