
use khana::app::App;
use muda::accelerator::{Accelerator, Code, Modifiers};
use muda::{MenuEvent, MenuItem};
use std::sync::Arc;
use tao::event::{Event, WindowEvent};
use tao::event_loop::{ControlFlow, EventLoopBuilder};
use tao::window::WindowBuilder;
use wry::http::{header, Request, Response};
use tao::platform::windows::WindowExtWindows;
use wry::{WebContext, WebViewBuilder, WebViewBuilderExtWindows};

const START_URL: &str = "http://khana.localhost/";

const MENU_COMMANDS: &[&str] = &["speed-down", "speed-up", "speed-reset", "settings", "mp3", "pdf", "font-up", "font-down"];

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
}

/// Screenshots and recording of the window are blocked unless the reader allowed them, and always while the app is locked.
fn allow_shots(app: &App) -> bool {
    !app.locked() && khana::app::load_settings().get("allowScreenshots").and_then(|v| v.as_bool()).unwrap_or(false)
}

pub fn run() {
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
    khana::ffi::winmenu::attach(&m, window.hwnd() as isize);
    window.set_content_protection(!allow_shots(&app));
    let shots = event_loop.create_proxy();

    let a = app.clone();
    let handler = move |_id: wry::WebViewId, req: Request<Vec<u8>>, responder: wry::RequestAsyncResponder| {
        let a = a.clone();
        let web = web.clone();
        let shots = shots.clone();
        std::thread::spawn(move || {
            let method = req.method().as_str().to_string();
            let path = req.uri().path().to_string();
            let qs = req.uri().query().unwrap_or("").to_string();
            let token = req.headers().get("X-Khana-Token").and_then(|v| v.to_str().ok()).map(|s| s.to_string());
            let r = a.handle(&method, &path, &qs, token.as_deref(), req.body(), &web);
            if r.status == 423 || (method == "POST" && r.status == 200 && matches!(path.as_str(), "/api/settings" | "/api/unlock" | "/api/lock_now" | "/api/forget")) {
                let _ = shots.send_event(UserEvent::Shots(allow_shots(&a)));
            }
            if path == "/api/init" && std::env::var("KHANA_SMOKE").is_ok() {
                eprintln!("SMOKE page loaded {}", r.status);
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
    let wv_tmp = khana::private_fs::TempDir::new().ok();
    let wv_dir = wv_tmp.as_ref().map(|d| d.join("webview-offline"));
    let mut web_context = WebContext::new(wv_dir);
    let webview = WebViewBuilder::new_with_web_context(&mut web_context)
        .with_initialization_script(
            "for (const k of ['RTCPeerConnection','webkitRTCPeerConnection','RTCDataChannel','RTCSessionDescription','RTCIceCandidate']) { try { Object.defineProperty(window, k, { value: undefined, configurable: false, writable: false }); } catch (_) {} }\n",
        )
        .with_additional_browser_args(concat!(
            "--disable-features=msWebOOUI,msPdfOOUI,msSmartScreenProtection,AutofillServerCommunication,OptimizationHints,MediaRouter ",
            "--host-resolver-rules=\"MAP * ~NOTFOUND, EXCLUDE khana.localhost\" ",
            "--proxy-server=\"http://0.0.0.0:1\" --proxy-bypass-list=\"<-loopback>\" ",
            "--force-webrtc-ip-handling-policy=disable_non_proxied_udp ",
            "--disable-background-networking --disable-component-update --disable-domain-reliability ",
            // (a sound file of a scan is made page by page: with the window minimized its timers would come once a minute)
            "--disable-background-timer-throttling ",
            "--disable-crash-reporter --disable-breakpad --disable-sync --disable-spell-checking --metrics-recording-only --no-pings"
        ))
        .with_asynchronous_custom_protocol("khana".into(), handler)
        .with_url(START_URL)
        .with_incognito(true)
        .with_navigation_handler(|url| url == "http://khana.localhost" || url.starts_with(START_URL))
        .with_new_window_req_handler(|_url, _features| wry::NewWindowResponse::Deny)
        .with_download_started_handler(|_url, _path| false)
        .with_drag_drop_handler(|_e| false)
        .with_permission_handler(|kind| match kind {
            wry::PermissionKind::Microphone => wry::PermissionResponse::Allow,
            _ => wry::PermissionResponse::Deny,
        })
        .with_devtools(cfg!(debug_assertions))
        .build(&window)
        .expect("webview");

    let mut wv_tmp = wv_tmp;
    event_loop.run(move |event, _, control_flow| {
        *control_flow = ControlFlow::Wait;
        match event {
            Event::UserEvent(UserEvent::Shots(allow)) => window.set_content_protection(!allow),
            Event::UserEvent(UserEvent::Menu(e)) => {
                let id = e.id.0.as_str();
                if MENU_COMMANDS.contains(&id) {
                    let _ = webview.evaluate_script(&format!("window.khanaMenu && window.khanaMenu({id:?})"));
                }
            }
            Event::WindowEvent { event: WindowEvent::CloseRequested, .. } => {
                app.shutdown();
                let _ = wv_tmp.take();
                *control_flow = ControlFlow::Exit;
            }
            _ => {}
        }
    });
}
