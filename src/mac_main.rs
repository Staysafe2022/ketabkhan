
use khana::app::App;
use muda::accelerator::{Accelerator, Code, Modifiers};
use muda::{MenuEvent, MenuItem};
use std::sync::Arc;
use tao::event::{Event, WindowEvent};
use tao::event_loop::{ControlFlow, EventLoopBuilder};
use tao::window::WindowBuilder;
use wry::http::{header, Request, Response};
use wry::{WebViewBuilder, WebViewBuilderExtDarwin};

const NO_WEBRTC_JS: &str = "for (const k of ['RTCPeerConnection','webkitRTCPeerConnection','RTCDataChannel','RTCSessionDescription','RTCIceCandidate']) { try { Object.defineProperty(window, k, { value: undefined, configurable: false, writable: false }); } catch (_) {} }\n";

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

    let bridge = Arc::new(khana::pdfview::Bridge::default());
    let (a, b, web2) = (app.clone(), bridge.clone(), web.clone());
    let pdf_handler = move |_id: wry::WebViewId, req: Request<Vec<u8>>, responder: wry::RequestAsyncResponder| {
        let (a, b, web) = (a.clone(), b.clone(), web2.clone());
        std::thread::spawn(move || {
            let (method, path) = (req.method().as_str().to_string(), req.uri().path().to_string());
            let q = khana::app::query(req.uri().query().unwrap_or(""));
            let (status, ctype, headers, body) = if path.starts_with("/view/") {
                b.view(&method, &path, &q, req.body())
            } else if method == "GET" && path.starts_with("/pdfjs/") {
                let r = a.handle("GET", &path, "", None, &[], &web);
                let headers = r.headers.into_iter().filter(|(k, _)| k != "Access-Control-Allow-Origin")
                    .map(|(k, v)| if k == "Content-Security-Policy" { (k, v.replace("khana:", "khanapdf:").replace("frame-ancestors khanapdf:", "frame-ancestors 'none'")) } else { (k, v) }).collect();
                (r.status, r.ctype, headers, r.body)
            } else {
                (404, "text/plain", Vec::new(), Vec::new())
            };
            let mut rb = Response::builder().status(status).header(header::CONTENT_TYPE, ctype).header(header::CACHE_CONTROL, "no-store")
                .header("X-Content-Type-Options", "nosniff").header("Referrer-Policy", "no-referrer");
            for (k, v) in &headers {
                rb = rb.header(k.as_str(), v.as_str());
            }
            responder.respond(rb.body(body).unwrap_or_else(|_| Response::builder().status(500).body(Vec::new()).unwrap_or_default()));
        });
    };
    let a = app.clone();
    let b = bridge.clone();
    let pdf_reset = event_loop.create_proxy();
    let handler = move |_id: wry::WebViewId, req: Request<Vec<u8>>, responder: wry::RequestAsyncResponder| {
        let a = a.clone();
        let b = b.clone();
        let web = web.clone();
        let pdf_reset = pdf_reset.clone();
        std::thread::spawn(move || {
            let method = req.method().as_str().to_string();
            let path = req.uri().path().to_string();
            let qs = req.uri().query().unwrap_or("").to_string();
            let token = req.headers().get("X-Khana-Token").and_then(|v| v.to_str().ok()).map(|s| s.to_string());
            let r = if method == "POST" && path == "/api/clip" && khana::app::token_ok(token.as_deref(), &a.token) {
                if a.locked() {
                    khana::app::Reply { status: 423, ctype: "application/json", body: br#"{"error":"locked","locked":true}"#.to_vec(), headers: Vec::new() }
                } else if req.body().len() > 512 * 1024 {
                    khana::app::Reply { status: 413, ctype: "application/json", body: br#"{"error":"too large"}"#.to_vec(), headers: Vec::new() }
                } else {
                    let text = String::from_utf8_lossy(req.body());
                    khana::ffi::network_guard::copy_transient(&text, 90);
                    khana::app::Reply { status: 200, ctype: "application/json", body: br#"{"ok":true}"#.to_vec(), headers: Vec::new() }
                }
            } else if method == "POST" && path == "/api/now_playing" && khana::app::token_ok(token.as_deref(), &a.token) {
                // (only whether something plays; the book's name is not given to the Mac's «Now Playing»)
                let state = serde_json::from_slice::<serde_json::Value>(req.body()).ok().and_then(|v| v.get("state").and_then(|s| s.as_str()).map(str::to_string)).unwrap_or_default();
                khana::ffi::nowplaying::set_state(if a.locked() { "stopped" } else { state.as_str() });
                khana::app::Reply { status: 200, ctype: "application/json", body: br#"{"ok":true}"#.to_vec(), headers: Vec::new() }
            } else if method == "POST" && path == "/api/pdfview" && khana::app::token_ok(token.as_deref(), &a.token) && a.locked() {
                khana::app::Reply { status: 423, ctype: "application/json", body: br#"{"error":"locked","locked":true}"#.to_vec(), headers: Vec::new() }
            } else if method == "POST" && path == "/api/pdfview" && khana::app::token_ok(token.as_deref(), &a.token) {
                let (status, ctype, headers, body) = b.call(&khana::app::query(&qs), req.body());
                khana::app::Reply { status, ctype, body, headers }
            } else {
                a.handle(&method, &path, &qs, token.as_deref(), req.body(), &web)
            };
            if method == "POST" && r.status == 200 && matches!(path.as_str(), "/api/close" | "/api/lock_now" | "/api/forget") {
                khana::ffi::network_guard::clear_transient();
            }
            if r.status == 423 || (method == "POST" && r.status == 200 && matches!(path.as_str(), "/api/settings" | "/api/unlock" | "/api/lock_now" | "/api/forget")) {
                let allow_shots = !a.locked() && khana::app::load_settings().get("allowScreenshots").and_then(|v| v.as_bool()).unwrap_or(false);
                khana::ffi::network_guard::set_window_sharing(allow_shots);
            }
            if method == "POST" && r.status == 200 && matches!(path.as_str(), "/api/close" | "/api/forget") {
                b.reset();
                let _ = pdf_reset.send_event(UserEvent::ResetPdf);
            }
            let mut b = Response::builder()
                .status(r.status)
                .header(header::CONTENT_TYPE, r.ctype)
                .header(header::CACHE_CONTROL, "no-store")
                .header("X-Content-Type-Options", "nosniff")
                .header("Referrer-Policy", "no-referrer");
            for (k, v) in &r.headers {
                b = b.header(k.as_str(), v.as_str());
            }
            let resp = b.body(r.body).unwrap_or_else(|_| Response::builder().status(500).body(Vec::new()).unwrap_or_default());
            responder.respond(resp);
        });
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
    let mut builder = WebViewBuilder::new()
        .with_initialization_script(format!("{NO_WEBRTC_JS}window.KHANA_PDF_VIEW = true;\n").as_str())
        .with_asynchronous_custom_protocol("khana".into(), handler)
        .with_incognito(true)
        .with_navigation_handler(|url| url == "khana://reader" || url.starts_with("khana://reader/"))
        .with_new_window_req_handler(|_url, _features| wry::NewWindowResponse::Deny)
        .with_download_started_handler(|_url, _path| false)
        .with_drag_drop_handler(|_e| false)
        .with_permission_handler(|kind| match kind {
            wry::PermissionKind::Microphone => wry::PermissionResponse::Allow,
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
    khana::ffi::network_guard::install(&webview);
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
        .with_navigation_handler(|url| url.starts_with("khanapdf://pdf/"))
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
    khana::ffi::network_guard::install(&pdfview);
    pdfview.load_url(PDF_URL).expect("load PDF frame");

    event_loop.run(move |event, _, control_flow| {
        *control_flow = ControlFlow::Wait;
        match event {
            Event::UserEvent(UserEvent::Menu(e)) => {
                let id = e.id.0.as_str();
                if MENU_COMMANDS.contains(&id) {
                    let _ = webview.evaluate_script(&format!("window.khanaMenu && window.khanaMenu({id:?})"));
                }
            }
            Event::UserEvent(UserEvent::Remote(cmd)) => {
                let _ = webview.evaluate_script(&format!("window.khanaMenu && window.khanaMenu({cmd:?})"));
            }
            Event::UserEvent(UserEvent::PageGone) => {
                eprintln!("the page's process ended; loading the page again");
                let _ = webview.load_url(START_URL);
            }
            Event::UserEvent(UserEvent::PdfGone) => {
                eprintln!("pdf.js's process ended; starting it again");
                bridge.reset();
                let _ = pdfview.load_url(PDF_URL);
            }
            Event::UserEvent(UserEvent::ResetPdf) => {
                bridge.renew();
                let _ = pdfview.load_url(PDF_URL);
            }
            // (Finder's «Open With», a file dropped on the Dock icon, `open -a`: only a file of this Mac, never a web address)
            Event::Opened { urls } => {
                app.opened.offer(urls.iter().filter(|u| u.scheme() == "file").filter_map(|u| u.to_file_path().ok()).collect());
                window.set_minimized(false);
                let _ = webview.evaluate_script("window.khanaOpened && window.khanaOpened()");
            }
            Event::WindowEvent { event: WindowEvent::CloseRequested, .. } => {
                khana::ffi::network_guard::clear_transient();
                bridge.reset();
                app.shutdown();
                *control_flow = ControlFlow::Exit;
            }
            _ => {}
        }
    });
}
