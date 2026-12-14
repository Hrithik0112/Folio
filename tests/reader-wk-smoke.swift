import AppKit
import WebKit

// Run the built frontend in its own WKWebView with a deterministic native IPC fixture.
final class ReaderSmoke: NSObject, WKURLSchemeHandler, WKScriptMessageHandler, WKNavigationDelegate {
    let dist: URL
    let suite: String
    var webview: WKWebView!
    var window: NSWindow!

    init(dist: URL, suite: String) {
        self.dist = dist
        self.suite = suite
    }

    func run() {
        let config = WKWebViewConfiguration()
        if #available(macOS 14.0, *) {
            config.preferences.inactiveSchedulingPolicy = .none
        }
        config.setURLSchemeHandler(self, forURLScheme: "folio-smoke")
        config.websiteDataStore = .nonPersistent()
        config.userContentController.add(self, name: "readerSmoke")
        webview = WKWebView(frame: NSRect(x: 0, y: 0, width: 1280, height: 800), configuration: config)
        webview.navigationDelegate = self
        // A window keeps WebKit's layout and observer callbacks active without
        // making the smoke fixture an interactive application window.
        window = NSWindow(contentRect: webview.frame, styleMask: .borderless, backing: .buffered, defer: false)
        window.contentView = webview
        window.setFrameOrigin(NSPoint(x: -2000, y: -2000))
        window.orderBack(nil)
        webview.load(URLRequest(url: URL(string: "folio-smoke://localhost/index.html")!))
        DispatchQueue.main.asyncAfter(deadline: .now() + 45) {
            fputs("WKWebView reader smoke timed out.\n", stderr)
            exit(1)
        }
    }

    func webView(_ webView: WKWebView, start task: WKURLSchemeTask) {
        guard let url = task.request.url, url.host == "localhost" else {
            task.didFailWithError(URLError(.unsupportedURL))
            return
        }
        let path = url.path.split(separator: "/").map(String.init)
        guard !path.isEmpty, !path.contains(".."), !path.contains(".") else {
            task.didFailWithError(URLError(.fileDoesNotExist))
            return
        }
        let file = path.reduce(dist) { $0.appendingPathComponent($1) }
        let mime: String
        switch file.pathExtension {
        case "html": mime = "text/html"
        case "js": mime = "text/javascript"
        case "css": mime = "text/css"
        default: task.didFailWithError(URLError(.unsupportedURL)); return
        }
        do {
            var data = try Data(contentsOf: file)
            if mime == "text/html", var html = String(data: data, encoding: .utf8) {
                guard let head = html.range(of: "<head>") else {
                    task.didFailWithError(URLError(.cannotDecodeContentData)); return
                }
                let policy = "default-src 'self'; img-src 'self' data: blob:; style-src 'self' 'unsafe-inline'; font-src 'self'; object-src 'none'; base-uri 'none'; form-action 'none'"
                html.insert(contentsOf: "<meta http-equiv=\"Content-Security-Policy\" content=\"\(policy)\"><script src=\"/fixture.js\"></script>", at: head.upperBound)
                data = Data(html.utf8)
            }
            task.didReceive(URLResponse(url: url, mimeType: mime, expectedContentLength: data.count, textEncodingName: "utf-8"))
            task.didReceive(data)
            task.didFinish()
        } catch {
            if url.path == "/fixture.js" {
                let data = Data(suite.utf8)
                task.didReceive(URLResponse(url: url, mimeType: "text/javascript", expectedContentLength: data.count, textEncodingName: "utf-8"))
                task.didReceive(data)
                task.didFinish()
            } else {
                task.didFailWithError(error)
            }
        }
    }

    func webView(_ webView: WKWebView, stop task: WKURLSchemeTask) {}

    func webView(_ webView: WKWebView, didFailProvisionalNavigation navigation: WKNavigation!, withError error: Error) {
        fputs("WKWebView load failed: \(error)\n", stderr)
        exit(1)
    }

    func userContentController(_ controller: WKUserContentController, didReceive message: WKScriptMessage) {
        guard let result = message.body as? [String: Any],
              let detail = result["detail"] as? String else { return }
        print(detail)
        if let passed = result["passed"] as? Bool {
            exit(passed ? 0 : 1)
        }
    }
}

guard CommandLine.arguments.count == 3 else {
    fputs("Usage: reader-wk-smoke <vite dist folder> <fixture script>\n", stderr)
    exit(2)
}
let app = NSApplication.shared
app.setActivationPolicy(.prohibited)
let test = ReaderSmoke(
    dist: URL(fileURLWithPath: CommandLine.arguments[1], isDirectory: true),
    suite: try String(contentsOfFile: CommandLine.arguments[2], encoding: .utf8)
)
test.run()
app.run()
