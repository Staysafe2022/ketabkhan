use khana::app::App;
use muda::accelerator::{Accelerator, Code, Modifiers};
use muda::{MenuEvent, MenuItem};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tao::event::{Event, WindowEvent};
use tao::event_loop::{ControlFlow, EventLoopBuilder};
use tao::platform::windows::WindowExtWindows;
use tao::window::WindowBuilder;
use wry::http::{header, Request, Response};
use wry::{WebContext, WebViewBuilder, WebViewBuilderExtWindows};

const NO_WEBRTC_JS: &str = concat!(
    "for (const k of ['RTCPeerConnection','webkitRTCPeerConnection','RTCDataChannel','RTCSessionDescription','RTCIceCandidate','WebSocket','WebTransport','EventSource']) ",
    "{ try { Object.defineProperty(window, k, { value: undefined, configurable: false, writable: false }); } catch (_) {} }\n",
    "try { if (navigator.sendBeacon) Object.defineProperty(navigator, 'sendBeacon', { value: () => false, configurable: false, writable: false }); } catch (_) {}\n",
);

const START_URL: &str = "http://khana.localhost/";
const PDF_URL: &str = "http://khanapdf.localhost/pdfjs/frame.html";

const MENU_COMMANDS: &[&str] = &["speed-down", "speed-up", "speed-reset", "settings", "mp3", "font-up", "font-down"];

/// Fixed-size worker pool with bounded queue so a misbehaving WebView2 cannot exhaust OS threads.
struct WorkerPool {
    tx: std::sync::mpsc::SyncSender<Box<dyn FnOnce() + Send>>,
}

impl WorkerPool {
    fn new(name: &'static str, workers: usize, queue_cap: usize) -> Self {
        let (tx, rx) = std::sync::mpsc::sync_channel::<Box<dyn FnOnce() + Send>>(queue_cap);
        let rx = Arc::new(Mutex::new(rx));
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

fn item(id: &str, text: &str, mods: Modifiers, key: Code) -> MenuItem {
    MenuItem::with_id(id, text, true, Some(Accelerator::new(mods, key)))
}

fn menu() -> muda::Menu {
    use muda::{Menu, Submenu};
    let ctrl = Modifiers::CONTROL;
    let m = Menu::new();
    let file = Submenu::new("پرونده", true);
    let _ = file.append_items(&[
        &item("settings", "تنظیمات…", ctrl, Code::Comma),
        &item("mp3", "ذخیره‌ی صدا…", ctrl, Code::KeyS),
    ]);
    let speed = Submenu::new("سرعت", true);
    let _ = speed.append_items(&[
        &item("speed-down", "آهسته‌تر", ctrl, Code::BracketLeft),
        &item("speed-up", "تندتر", ctrl, Code::BracketRight),
        &item("speed-reset", "سرعت عادی", ctrl, Code::Digit0),
    ]);
    let view = Submenu::new("نما", true);
    let _ = view.append_items(&[
        &item("font-up", "متن بزرگ‌تر", ctrl, Code::Equal),
        &item("font-down", "متن کوچک‌تر", ctrl, Code::Minus),
    ]);
    let _ = m.append_items(&[&file, &speed, &view]);
    m
}

enum UserEvent {
    Menu(MenuEvent),
    Shots(bool),
    ResetPdf,
}

/// Screenshots and recording of the window are blocked unless the reader allowed them, and always while the app is locked.
fn allow_shots(app: &App) -> bool {
    !app.locked() && khana::app::load_settings().get("allowScreenshots").and_then(|v| v.as_bool()).unwrap_or(false)
}

/// Checks lock state (ticking idle timeout) and runs full host cleanup on any transition into locked state,
/// regardless of whether the transition occurred in an HTTP handler, menu event, or permission check.
fn sync_host_lock(
    app: &App,
    host_locked: &AtomicBool,
    bridge: &khana::pdfview::Bridge,
    shots: &tao::event_loop::EventLoopProxy<UserEvent>,
    pdf_reset: &tao::event_loop::EventLoopProxy<UserEvent>,
) -> bool {
    let locked = app.locked();
    let was = host_locked.swap(locked, Ordering::SeqCst);
    if locked && !was {
        khana::ffi::winclip::clear_transient();
        bridge.cancel_password();
        bridge.reset();
        let _ = pdf_reset.send_event(UserEvent::ResetPdf);
        let _ = shots.send_event(UserEvent::Shots(false));
    }
    locked
}

pub fn run() {
    khana::ffi::harden_dll_search();
    khana::ffi::lower_priority();
    let app = Arc::new(App::new(khana::engines::engines()));
    // (the page asks for the file when it has started: web/app.js, takeOpened)
    app.opened.offer_argument(std::env::args_os().nth(1));
    let web = khana::vocab::web_dir();

    let event_loop = EventLoopBuilder::<UserEvent>::with_user_event().build();
    let m = menu();
    let proxy = event_loop.create_proxy();
    MenuEvent::set_event_handler(Some(move |e: MenuEvent| {
        let _ = proxy.send_event(UserEvent::Menu(e));
    }));
    let window = WindowBuilder::new()
        .with_window_icon(tao::window::Icon::from_rgba(include_bytes!("../packaging/AppIcon64.rgba").to_vec(), 64, 64).ok())
        .with_title("Ketab Khan")
        .with_inner_size(tao::dpi::LogicalSize::new(1100.0, 820.0))
        .with_min_inner_size(tao::dpi::LogicalSize::new(420.0, 560.0))
        .build(&event_loop)
        .expect("window");
    let hwnd = window.hwnd() as isize;
    khana::ffi::winclip::set_owner(hwnd);
    khana::ffi::winmenu::attach(&m, hwnd);
    window.set_content_protection(!allow_shots(&app));

    // Separate site-isolated WebView2 for untrusted pdf.js (matching macOS `khanapdf://` isolation).
    let bridge = Arc::new(khana::pdfview::Bridge::default());
    let host_locked = Arc::new(AtomicBool::new(app.lock.is_locked()));
    let req_cap = Arc::new(WorkerPool::new("khana-req", 32, 128));
    let pdf_cap = Arc::new(WorkerPool::new("khana-pdf", 16, 64));

    let (a_pdf, b_pdf, web_pdf, cap_pdf) = (app.clone(), bridge.clone(), web.clone(), pdf_cap.clone());
    let pdf_handler = move |_id: wry::WebViewId, req: Request<Vec<u8>>, responder: wry::RequestAsyncResponder| {
        let (a, b, web) = (a_pdf.clone(), b_pdf.clone(), web_pdf.clone());
        let resp_box = Arc::new(Mutex::new(Some(responder)));
        let resp_run = resp_box.clone();
        if !cap_pdf.try_run(move || {
            let Some(responder) = resp_run.lock().unwrap_or_else(|e| e.into_inner()).take() else { return };
            let (method, path) = (req.method().as_str().to_string(), req.uri().path().to_string());
            let q = khana::app::query(req.uri().query().unwrap_or(""));
            let (status, ctype, headers, body) = if path.starts_with("/view/") {
                b.view(&method, &path, &q, req.body())
            } else if method == "GET" && path.starts_with("/pdfjs/") {
                let r = a.handle("GET", &path, "", None, &[], &web);
                let headers = r.headers.into_iter().filter(|(k, _)| k != "Access-Control-Allow-Origin").collect();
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

    let shots = event_loop.create_proxy();
    let pdf_reset = event_loop.create_proxy();
    let hl_req = host_locked.clone();
    let (a, b, cap_req) = (app.clone(), bridge.clone(), req_cap.clone());
    let handler = move |_id: wry::WebViewId, req: Request<Vec<u8>>, responder: wry::RequestAsyncResponder| {
        let a = a.clone();
        let b = b.clone();
        let hl = hl_req.clone();
        let web = web.clone();
        let shots = shots.clone();
        let pdf_reset = pdf_reset.clone();
        let resp_box = Arc::new(Mutex::new(Some(responder)));
        let resp_run = resp_box.clone();
        if !cap_req.try_run(move || {
            let Some(responder) = resp_run.lock().unwrap_or_else(|e| e.into_inner()).take() else { return };
            let method = req.method().as_str().to_string();
            let path = req.uri().path().to_string();
            let qs = req.uri().query().unwrap_or("").to_string();
            let mut token = req.headers().get("X-Khana-Token").and_then(|v| v.to_str().ok()).map(|s| s.to_string());
            let mut req_body = req.into_body();
            let r = if path.starts_with("/pdfjs/") {
                // Site isolation: khana.localhost never serves untrusted pdf.js assets.
                khana::app::Reply { status: 404, ctype: "text/plain", body: Vec::new(), headers: Vec::new() }
            } else if method == "POST" && path == "/api/clip" && khana::app::token_ok(token.as_deref(), &a.token) {
                if sync_host_lock(&a, &hl, &b, &shots, &pdf_reset) {
                    khana::app::Reply { status: 423, ctype: "application/json", body: br#"{"error":"locked","locked":true}"#.to_vec(), headers: Vec::new() }
                } else if req_body.len() > 512 * 1024 {
                    khana::app::Reply { status: 413, ctype: "application/json", body: br#"{"error":"too large"}"#.to_vec(), headers: Vec::new() }
                } else {
                    let text = String::from_utf8_lossy(&req_body);
                    if khana::ffi::winclip::copy_transient(&text, 90) {
                        khana::app::Reply { status: 200, ctype: "application/json", body: br#"{"ok":true}"#.to_vec(), headers: Vec::new() }
                    } else {
                        khana::app::Reply { status: 500, ctype: "application/json", body: br#"{"error":"clipboard unavailable"}"#.to_vec(), headers: Vec::new() }
                    }
                }
            } else if method == "POST" && path == "/api/pdfview" && khana::app::token_ok(token.as_deref(), &a.token) && sync_host_lock(&a, &hl, &b, &shots, &pdf_reset) {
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
            let now_locked = sync_host_lock(&a, &hl, &b, &shots, &pdf_reset);
            if r.status == 423 || (method == "POST" && r.status == 200 && matches!(path.as_str(), "/api/close" | "/api/lock_now" | "/api/forget")) {
                khana::ffi::winclip::clear_transient();
                if r.status == 423 || matches!(path.as_str(), "/api/lock_now" | "/api/forget") {
                    b.cancel_password();
                }
            }
            if now_locked || r.status == 423 || (method == "POST" && r.status == 200 && matches!(path.as_str(), "/api/settings" | "/api/unlock" | "/api/lock_upgrade" | "/api/lock_now" | "/api/forget")) {
                let _ = shots.send_event(UserEvent::Shots(allow_shots(&a)));
            }
            if r.status == 423 || (method == "POST" && r.status == 200 && matches!(path.as_str(), "/api/close" | "/api/lock_now" | "/api/forget")) {
                b.reset();
                let _ = pdf_reset.send_event(UserEvent::ResetPdf);
            }
            if path == "/api/init" && std::env::var("KHANA_SMOKE").is_ok() {
                eprintln!("SMOKE page loaded {}", r.status);
            }
            let mut rb = Response::builder()
                .status(r.status)
                .header(header::CONTENT_TYPE, r.ctype)
                .header(header::CACHE_CONTROL, "no-store")
                .header("X-Content-Type-Options", "nosniff")
                .header("Referrer-Policy", "no-referrer")
                .header("Origin-Agent-Cluster", "?1")
                .header("Cross-Origin-Opener-Policy", "same-origin")
                .header("Cross-Origin-Resource-Policy", "same-origin");
            if !r.headers.iter().any(|(k, _)| k.eq_ignore_ascii_case("Content-Security-Policy")) {
                rb = rb.header("Content-Security-Policy", khana::app::FALLBACK_CSP);
            }
            if !r.headers.iter().any(|(k, _)| k.eq_ignore_ascii_case("Permissions-Policy")) {
                rb = rb.header("Permissions-Policy", khana::app::LOCKED_POWERS);
            }
            for (k, v) in &r.headers {
                rb = rb.header(k.as_str(), v.as_str());
            }
            let resp = rb.body(r.body).unwrap_or_else(|_| Response::builder().status(500).body(Vec::new()).unwrap_or_default());
            responder.respond(resp);
        })
            && let Some(r) = resp_box.lock().unwrap_or_else(|e| e.into_inner()).take()
        {
            r.respond(Response::builder().status(503).header(header::CACHE_CONTROL, "no-store").body(Vec::new()).unwrap_or_default());
        }
    };

    // Fail closed if a private ephemeral WebView2 directory cannot be created (never fall back to a persistent profile).
    let wv_tmp = khana::private_fs::TempDir::new().expect("private ephemeral WebView2 directory unavailable");
    let browser_args = concat!(
        "--disable-features=msWebOOUI,msPdfOOUI,msSmartScreenProtection,AutofillServerCommunication,OptimizationHints,MediaRouter ",
        "--host-resolver-rules=\"MAP * ~NOTFOUND, EXCLUDE khana.localhost, EXCLUDE khanapdf.localhost\" ",
        "--proxy-server=\"http://0.0.0.0:1\" --proxy-bypass-list=\"<-loopback>\" ",
        "--force-webrtc-ip-handling-policy=disable_non_proxied_udp ",
        "--disable-background-networking --disable-component-update --disable-domain-reliability ",
        "--disable-background-timer-throttling ",
        "--disable-crash-reporter --disable-breakpad --disable-sync --disable-spell-checking --metrics-recording-only --no-pings"
    );
    let mut reader_ctx = WebContext::new(Some(wv_tmp.join("webview-reader")));
    let app_perm = app.clone();
    let hl_perm = host_locked.clone();
    let b_perm = bridge.clone();
    let shots_perm = event_loop.create_proxy();
    let reset_perm = event_loop.create_proxy();
    let webview = WebViewBuilder::new_with_web_context(&mut reader_ctx)
        .with_initialization_script(format!("{NO_WEBRTC_JS}window.KHANA_PDF_VIEW = true;\n").as_str())
        .with_additional_browser_args(browser_args)
        .with_browser_accelerator_keys(false)
        .with_default_context_menus(false)
        .with_browser_extensions_enabled(false)
        .with_asynchronous_custom_protocol("khana".into(), handler)
        .with_url(START_URL)
        .with_incognito(true)
        .with_navigation_handler(|url| url == "http://khana.localhost" || url == START_URL)
        .with_new_window_req_handler(|_url, _features| wry::NewWindowResponse::Deny)
        .with_download_started_handler(|_url, _path| false)
        .with_drag_drop_handler(|_e| false)
        .with_permission_handler(move |kind| match kind {
            wry::PermissionKind::Microphone if !sync_host_lock(&app_perm, &hl_perm, &b_perm, &shots_perm, &reset_perm) => wry::PermissionResponse::Allow,
            _ => wry::PermissionResponse::Deny,
        })
        .with_devtools(cfg!(debug_assertions))
        .build(&window)
        .expect("webview");

    // Isolated second WebView2 with its own WebContext/profile directory for untrusted pdf.js.
    let mut pdf_ctx = WebContext::new(Some(wv_tmp.join("webview-pdf")));
    let pdfview = WebViewBuilder::new_with_web_context(&mut pdf_ctx)
        .with_initialization_script(NO_WEBRTC_JS)
        .with_additional_browser_args(browser_args)
        .with_browser_accelerator_keys(false)
        .with_default_context_menus(false)
        .with_browser_extensions_enabled(false)
        .with_asynchronous_custom_protocol("khanapdf".into(), pdf_handler)
        .with_url(PDF_URL)
        .with_incognito(true)
        .with_navigation_handler(|url| url == PDF_URL)
        .with_new_window_req_handler(|_url, _features| wry::NewWindowResponse::Deny)
        .with_download_started_handler(|_url, _path| false)
        .with_drag_drop_handler(|_e| true)
        .with_permission_handler(|_kind| wry::PermissionResponse::Deny)
        .with_devtools(false)
        .with_focused(false)
        .with_bounds(wry::Rect { position: tao::dpi::LogicalPosition::new(-1.0, -1.0).into(), size: tao::dpi::LogicalSize::new(1.0, 1.0).into() })
        .build_as_child(&window)
        .expect("pdf view");

    let mut webview = Some(webview);
    let mut pdfview = Some(pdfview);
    let mut wv_tmp = Some(wv_tmp);
    let mut last_min_lock = Instant::now() - Duration::from_secs(60);
    let cleaned = std::sync::Once::new();
    let shots_loop = event_loop.create_proxy();
    let reset_loop = event_loop.create_proxy();
    event_loop.run(move |event, _, control_flow| {
        *control_flow = ControlFlow::Wait;
        match event {
            Event::UserEvent(UserEvent::Shots(allow)) => window.set_content_protection(!allow),
            Event::UserEvent(UserEvent::ResetPdf) => {
                bridge.renew();
                if let Some(pv) = pdfview.as_ref() {
                    let _ = pv.load_url(PDF_URL);
                }
            }
            Event::UserEvent(UserEvent::Menu(e)) => {
                if let Some(wv) = webview.as_ref() {
                    if sync_host_lock(&app, &host_locked, &bridge, &shots_loop, &reset_loop) {
                        let _ = wv.evaluate_script("window.khanaLockHit && window.khanaLockHit();");
                    } else {
                        let id = e.id.0.as_str();
                        if MENU_COMMANDS.contains(&id) {
                            let _ = wv.evaluate_script(&format!("window.khanaMenu && window.khanaMenu({id:?})"));
                        }
                    }
                }
            }
            Event::WindowEvent { event: WindowEvent::Focused(false), .. } => {
                // Enforce "immediate lock" (timeout == 0) when minimized on Windows.
                if window.is_minimized()
                    && app.lock.is_immediate_lock()
                    && last_min_lock.elapsed() > Duration::from_secs(1)
                {
                    last_min_lock = Instant::now();
                    host_locked.store(true, Ordering::SeqCst);
                    app.lock_now_and_purge();
                    bridge.cancel_password();
                    bridge.reset();
                    bridge.renew();
                    if let Some(pv) = pdfview.as_ref() {
                        let _ = pv.load_url(PDF_URL);
                    }
                    khana::ffi::winclip::clear_transient();
                    window.set_content_protection(true);
                    if let Some(wv) = webview.as_ref() {
                        let _ = wv.evaluate_script("window.khanaLockHit && window.khanaLockHit();");
                    }
                }
            }
            Event::WindowEvent { event: WindowEvent::CloseRequested, .. } => {
                cleaned.call_once(|| {
                    khana::ffi::winclip::clear_transient();
                    bridge.reset();
                    app.shutdown();
                    // Drop WebView2 instances before removing temp profile directories so Windows file locks release first.
                    let _ = pdfview.take();
                    let _ = webview.take();
                    let _ = wv_tmp.take();
                });
                *control_flow = ControlFlow::Exit;
            }
            Event::LoopDestroyed => {
                cleaned.call_once(|| {
                    khana::ffi::winclip::clear_transient();
                    bridge.reset();
                    app.shutdown();
                    let _ = pdfview.take();
                    let _ = webview.take();
                    let _ = wv_tmp.take();
                });
            }
            _ => {}
        }
    });
}
