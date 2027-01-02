// Runs tests/screens/screens.js in the reader page, in the Mac's own web engine (the one the app uses).
//   swiftc -O tests/screens/run.swift -o run && ./run http://127.0.0.1:8765/ tests/screens/screens.js [width height] [only]
// The page comes from `khana-cli serve`, but under the app's own address, khana://reader/, so the page's rules for scripts and frames are
// the ones the reader has. Exit code 0: every test passed.
import AppKit
import WebKit

let args = CommandLine.arguments
guard args.count >= 3, let given = URL(string: args[1]), let text = try? String(contentsOfFile: args[2], encoding: .utf8) else {
    print("usage: run URL screens.js [width height] [only]"); exit(2)
}
let url: URL = given, script: String = text
let width = args.count > 4 ? Double(args[3]) ?? 1100 : 1100, height = args.count > 4 ? Double(args[4]) ?? 800 : 800
let only = args.count > 5 ? args[5] : ""
// KHANA_TEST_LETTERS=2: letters twice their size and nothing else, as Android's own setting makes them
let letters = Double(ProcessInfo.processInfo.environment["KHANA_TEST_LETTERS"] ?? "") ?? 1
// The Mac app draws PDFs in a web view of their own (src/mac_main.rs); on the other systems it is a frame of the page.
// KHANA_TEST_PDF_VIEW=1: the Mac's way
let ownView = ProcessInfo.processInfo.environment["KHANA_TEST_PDF_VIEW"] == "1", pdfPage = URLRequest(url: URL(string: "khanapdf://pdf/pdfjs/frame.html")!)

// khana://reader/PATH and khanapdf://pdf/PATH, answered by the core at URL
final class Core: NSObject, WKURLSchemeHandler {
    var running = Set<ObjectIdentifier>(), closed = {}
    let session = URLSession(configuration: { let c = URLSessionConfiguration.ephemeral; c.timeoutIntervalForRequest = 600; c.httpMaximumConnectionsPerHost = 32; return c }())
    func webView(_ w: WKWebView, start t: any WKURLSchemeTask) {
        let id = ObjectIdentifier(t)
        running.insert(id)
        var part = URLComponents(url: t.request.url!, resolvingAgainstBaseURL: false)!
        part.scheme = url.scheme; part.host = url.host; part.port = url.port
        var q = t.request
        q.url = part.url
        session.dataTask(with: q) { data, answer, error in
            DispatchQueue.main.async {
                guard self.running.remove(id) != nil else { return }
                guard let h = answer as? HTTPURLResponse else { t.didFailWithError(error ?? URLError(.badServerResponse)); return }
                var fields: [String: String] = [:]
                for (k, v) in h.allHeaderFields { if let k = k as? String, let v = v as? String { fields[k] = v } }
                if t.request.url!.scheme == "khanapdf" {
                    fields["Content-Security-Policy"] = fields["Content-Security-Policy"]?
                        .replacingOccurrences(of: "khana:", with: "khanapdf:")
                        .replacingOccurrences(of: "frame-ancestors khanapdf:", with: "frame-ancestors 'none'")
                } else if t.request.httpMethod == "POST", h.statusCode == 200, ["/api/close", "/api/forget"].contains(t.request.url!.path) { self.closed() }
                t.didReceive(HTTPURLResponse(url: t.request.url!, statusCode: h.statusCode, httpVersion: "HTTP/1.1", headerFields: fields)!)
                t.didReceive(data ?? Data())
                t.didFinish()
            }
        }.resume()
    }
    func webView(_ w: WKWebView, stop t: any WKURLSchemeTask) { running.remove(ObjectIdentifier(t)) }
}

final class Runner: NSObject, WKNavigationDelegate, WKScriptMessageHandlerWithReply {
    let core = Core()
    var web: WKWebView!, pdf: WKWebView!, window: NSWindow!, started = false, failed = 0, passed = 0

    func start() {
        let c = WKWebViewConfiguration()
        c.websiteDataStore = .nonPersistent()
        c.setURLSchemeHandler(core, forURLScheme: "khana")
        c.mediaTypesRequiringUserActionForPlayback = []
        c.preferences.inactiveSchedulingPolicy = .none // (as in the app: not put to sleep behind other windows)
        c.userContentController.addScriptMessageHandler(self, contentWorld: .page, name: "told")
        c.userContentController.addUserScript(WKUserScript(source: """
        window.__errors = []; window.__late = 0;
        // (a size measured one frame later: the browser says so as an error, and it is none, unless it goes on and on: screens.js)
        addEventListener("error", e => String(e.message).startsWith("ResizeObserver loop") ? __late++ : __errors.push(String(e.message) + " (" + String(e.filename).split("/").pop() + ":" + e.lineno + ")"));
        addEventListener("unhandledrejection", e => __errors.push("unhandled: " + String(e.reason && e.reason.message || e.reason)));
        console.error = (...a) => __errors.push("kept from the reader: " + a.map(x => String(x && x.message || x)).join(" "));
        """, injectionTime: .atDocumentStart, forMainFrameOnly: true))
        let frame = NSRect(x: 0, y: 0, width: width, height: height)
        web = WKWebView(frame: frame, configuration: c)
        web.navigationDelegate = self
        // (a covered window's page is put to sleep by the system: the tests' window lies behind the others)
        let sel = NSSelectorFromString("_setWindowOcclusionDetectionEnabled:")
        if web.responds(to: sel), let m = web.method(for: sel) {
            typealias F = @convention(c) (AnyObject, Selector, Bool) -> Void
            unsafeBitCast(m, to: F.self)(web, sel, false)
        }
        if letters != 1 {
            let zoom = NSSelectorFromString("_setTextZoomFactor:")
            guard web.responds(to: zoom), let m = web.method(for: zoom) else { print("this system's web view cannot enlarge the letters alone"); exit(2) }
            typealias F = @convention(c) (AnyObject, Selector, Double) -> Void
            unsafeBitCast(m, to: F.self)(web, zoom, letters)
        }
        window = NSWindow(contentRect: frame, styleMask: [.borderless], backing: .buffered, defer: false)
        window.contentView = web
        if ownView {
            c.userContentController.addUserScript(WKUserScript(source: "window.KHANA_PDF_VIEW = true;", injectionTime: .atDocumentStart, forMainFrameOnly: true))
            let p = WKWebViewConfiguration()
            p.websiteDataStore = .nonPersistent()
            p.preferences.inactiveSchedulingPolicy = .none
            p.setURLSchemeHandler(core, forURLScheme: "khanapdf")
            pdf = WKWebView(frame: NSRect(x: -1, y: -1, width: 1, height: 1), configuration: p)
            web.addSubview(pdf)
            core.closed = { [unowned self] in pdf.load(pdfPage) }
            pdf.load(pdfPage)
        }
        window.orderBack(nil)
        web.load(URLRequest(url: URL(string: "khana://reader/")!))
    }

    // (a failed test's screen is kept as a picture in KHANA_TEST_SHOTS, before the next test clears it)
    func userContentController(_ u: WKUserContentController, didReceive m: WKScriptMessage, replyHandler done: @escaping (Any?, String?) -> Void) {
        guard let d = m.body as? [String: Any], let name = d["name"] as? String, let ok = d["ok"] as? Bool else { return done(0, nil) }
        if ok { passed += 1 } else { failed += 1 }
        let detail = d["detail"] as? String ?? "", ms = d["ms"] as? Int ?? 0
        print("\(ok ? "ok  " : "FAIL") \(name) (\(ms) ms)\(detail.isEmpty ? "" : ": " + detail)")
        fflush(stdout)
        guard !ok, let dir = ProcessInfo.processInfo.environment["KHANA_TEST_SHOTS"] else { return done(0, nil) }
        web.takeSnapshot(with: nil) { picture, _ in
            if let t = picture?.tiffRepresentation, let png = NSBitmapImageRep(data: t)?.representation(using: .png, properties: [:]) {
                try? png.write(to: URL(fileURLWithPath: "\(dir)/\(Int(width))\(letters == 1 ? "" : "-large")-\(self.passed + self.failed).png"))
            }
            done(0, nil)
        }
    }

    func webView(_ w: WKWebView, didFinish n: WKNavigation!) {
        if started { return }
        started = true
        w.evaluateJavaScript(script + "\n;0") { _, e in
            if let e { print("the tests do not load: \(e)"); exit(2) }
            w.callAsyncJavaScript("""
            // (the page has started, and knows whether another app has handed it a file: until then it opens no other)
            for (let k = 0; k < 2400 && !(document.getElementById("aboutVersion").textContent && opened.started && !opened.busy); k++) await new Promise(r => setTimeout(r, 50));
            await runScreenTests({ only, log: r => webkit.messageHandlers.told.postMessage(r) });
            return 1;
            """, arguments: ["only": only], in: nil, in: .page) { r in
                if case .failure(let e) = r { print("stopped: \(e)"); exit(2) }
                DispatchQueue.main.asyncAfter(deadline: .now() + 0.3) {
                    print("\(Int(width))×\(Int(height)): \(self.passed) passed, \(self.failed) failed")
                    exit(self.failed == 0 && self.passed > 0 ? 0 : 1)
                }
            }
        }
    }
    func webView(_ w: WKWebView, didFailProvisionalNavigation n: WKNavigation!, withError e: Error) { print("the page does not open: \(e.localizedDescription)"); exit(2) }
    func webViewWebContentProcessDidTerminate(_ w: WKWebView) { print("the page's process ended"); exit(2) }
}

let app = NSApplication.shared
app.setActivationPolicy(.accessory)
let runner = Runner()
runner.start()
DispatchQueue.main.asyncAfter(deadline: .now() + 900) { print("not finished in 15 minutes"); exit(2) }
app.run()
