import AppKit
import WebKit

#if !INKPLANE_TEST
@main
#endif
@MainActor
final class Desktop: NSObject, NSApplicationDelegate, NSWindowDelegate, WKScriptMessageHandlerWithReply {
    var window: NSWindow!
    var editor: WKWebView!
    var page: URL!
    let tickets = Tickets()
    let helpers = Helpers()
    private(set) lazy var updates = Updates()
    let recent = NSMenu(title: "최근 문서 열기")
    var next: URL?
    private(set) var queue: [URL] = []
    private var ready = false
    private var requesting = false

    static func main() {
        // A program that works in the document starts this one to reach its tools.
        let arguments = CommandLine.arguments
        if arguments.count == 3 && arguments[1] == "--relay" { exit(ink_relay(arguments[2]) ? 0 : 1) }
        let app = NSApplication.shared
        let delegate = Desktop()
        app.setActivationPolicy(.regular)
        app.delegate = delegate
        withExtendedLifetime(delegate) { app.run() }
    }

    func applicationDidFinishLaunching(_ notification: Notification) {
        guard let resource = Bundle.main.url(forResource: "Inkplane", withExtension: "html") else {
            alert("앱에서 편집기를 찾지 못했습니다. 앱을 다시 빌드해 주세요.")
            NSApp.terminate(nil)
            return
        }
        page = resource
        tickets.remember = { url in NSDocumentController.shared.noteNewRecentDocumentURL(url) }
        let config = WKWebViewConfiguration()
        config.userContentController.addScriptMessageHandler(self, contentWorld: .page, name: "inkplane")
        editor = WKWebView(frame: .zero, configuration: config)
        editor.uiDelegate = self
        editor.navigationDelegate = self
        window = NSWindow(contentRect: NSRect(x: 0, y: 0, width: 1220, height: 800),
                          styleMask: [.titled, .closable, .miniaturizable, .resizable], backing: .buffered, defer: false)
        window.contentMinSize = NSSize(width: 720, height: 480)
        window.title = "Inkplane"
        window.contentView = editor
        window.delegate = self
        window.center()
        NSApp.mainMenu = menus()
        window.makeKeyAndOrderFront(nil)
        NSApp.activate(ignoringOtherApps: true)
        editor.loadFileURL(resource, allowingReadAccessTo: resource)
    }

    func application(_ application: NSApplication, open urls: [URL]) {
        enqueue(urls.filter { ["inkplane", "fig"].contains($0.pathExtension.lowercased()) })
    }

    func enqueue(_ urls: [URL]) {
        queue += urls.filter(\.isFileURL)
        nextFile()
    }

    func nextFile() {
        guard ready && !requesting && !queue.isEmpty else { return }
        next = queue.removeFirst()
        performCommand("open")
    }

    func performCommand(_ name: String) {
        guard ready && !requesting else { return }
        requesting = true
        editor.callAsyncJavaScript("return await window.inkplaneCommand(action)", arguments: ["action": name],
                                   in: nil, in: .page) { [weak self] result in
            guard let self else { return }
            self.next = nil
            self.requesting = false
            if case .failure = result { self.alert("명령을 실행하지 못했습니다. 편집기 상태를 확인하세요.") }
            self.nextFile()
        }
    }

    func windowShouldClose(_ sender: NSWindow) -> Bool {
        NSApp.terminate(nil)
        return false
    }

    func applicationShouldTerminate(_ sender: NSApplication) -> NSApplication.TerminateReply {
        guard ready else { return .terminateNow }
        if requesting { return .terminateCancel }
        editor.callAsyncJavaScript("return await window.inkplaneCommand('quit')", arguments: [:],
                                   in: nil, in: .page) { [weak self] result in
            let state = (try? result.get()) as? String
            if state == "busy" { self?.alert("파일을 저장하고 있습니다. 저장이 끝나면 다시 시도하세요.") }
            let approved = state == "clean" || (state != "busy" && self?.confirm("저장하지 않은 변경 사항을 잃을 수 있습니다. 종료할까요?", accept: "종료") == true)
            sender.reply(toApplicationShouldTerminate: approved)
        }
        return .terminateLater
    }

    func applicationWillTerminate(_ notification: Notification) { helpers.stop() }

    func userContentController(_ controller: WKUserContentController, didReceive message: WKScriptMessage,
                               replyHandler reply: @escaping (Any?, String?) -> Void) {
        guard message.webView === editor, message.frameInfo.isMainFrame, editor.url?.standardizedFileURL == page.standardizedFileURL,
              let data = message.body as? [String: Any], let op = data["op"] as? String else {
            reply(nil, "허용되지 않은 요청입니다.")
            return
        }
        if op.hasPrefix("helper") {
            helpers.request(op, data, reply: reply)
            return
        }
        if op == "ready" {
            // The page that asked before is gone.
            helpers.stop()
            ready = true
            reply(true, nil)
            nextFile()
            return
        }
        if op == "save" {
            let picker = NSSavePanel()
            picker.nameFieldStringValue = Self.leaf(data["name"] as? String ?? "Untitled.inkplane")
            picker.beginSheetModal(for: window) { [weak self] answer in
                guard answer == .OK, let url = picker.url else { reply(nil, nil); return }
                guard let target = self?.tickets.destination(url) else {
                    reply(nil, "일반 파일을 선택하고 이름 끝에 .inkplane을 붙여 주세요.")
                    return
                }
                reply(target, nil)
            }
            return
        }
        guard let result = tickets.request(data) else {
            reply(nil, "파일이 바뀌었거나 접근할 수 없습니다. 다른 이름으로 저장해 주세요.")
            return
        }
        reply(result, nil)
    }

    static func leaf(_ name: String) -> String {
        let last = (name as NSString).lastPathComponent
        return ["", ".", "..", "/"].contains(last) ? "Untitled.inkplane" : last
    }
}
