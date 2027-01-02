import AppKit
import WebKit

extension Desktop: WKUIDelegate, WKNavigationDelegate, WKDownloadDelegate {
    func webView(_ webView: WKWebView, runOpenPanelWith parameters: WKOpenPanelParameters,
                 initiatedByFrame frame: WKFrameInfo, completionHandler done: @escaping ([URL]?) -> Void) {
        guard frame.isMainFrame, webView.url?.standardizedFileURL == page.standardizedFileURL else { done(nil); return }
        if let selected = next {
            next = nil
            guard FileManager.default.isReadableFile(atPath: selected.path) else {
                alert("파일을 열 수 없습니다. 원본이 이동했거나 읽기 권한이 없습니다.")
                done(nil)
                return
            }
            tickets.picked(selected)
            done([selected])
            return
        }
        let panel = NSOpenPanel()
        panel.allowsMultipleSelection = parameters.allowsMultipleSelection
        panel.canChooseDirectories = false
        panel.resolvesAliases = false
        panel.beginSheetModal(for: window) { [weak self] answer in
            let urls = answer == .OK ? panel.urls : []
            self?.tickets.picked(urls.count == 1 ? urls.first : nil)
            done(urls.isEmpty ? nil : urls)
        }
    }

    func alert(_ message: String) {
        let box = NSAlert()
        box.messageText = message
        box.addButton(withTitle: "확인")
        box.runModal()
    }

    func confirm(_ message: String, accept: String = "확인") -> Bool {
        let box = NSAlert()
        box.messageText = message
        box.addButton(withTitle: accept)
        box.addButton(withTitle: "취소").keyEquivalent = "\u{1b}"
        return box.runModal() == .alertFirstButtonReturn
    }

    func webView(_ webView: WKWebView, runJavaScriptAlertPanelWithMessage message: String,
                 initiatedByFrame frame: WKFrameInfo, completionHandler done: @escaping () -> Void) {
        alert(message)
        done()
    }

    func webView(_ webView: WKWebView, runJavaScriptConfirmPanelWithMessage message: String,
                 initiatedByFrame frame: WKFrameInfo, completionHandler done: @escaping (Bool) -> Void) {
        done(confirm(message))
    }

    func webView(_ webView: WKWebView, runJavaScriptTextInputPanelWithPrompt prompt: String, defaultText: String?,
                 initiatedByFrame frame: WKFrameInfo, completionHandler done: @escaping (String?) -> Void) {
        let box = NSAlert()
        let input = NSTextField(frame: NSRect(x: 0, y: 0, width: 300, height: 24))
        input.stringValue = defaultText ?? ""
        box.messageText = prompt
        box.accessoryView = input
        box.window.initialFirstResponder = input
        box.addButton(withTitle: "확인")
        box.addButton(withTitle: "취소").keyEquivalent = "\u{1b}"
        done(box.runModal() == .alertFirstButtonReturn ? input.stringValue : nil)
    }

    func webView(_ webView: WKWebView, decidePolicyFor action: WKNavigationAction,
                 decisionHandler decide: @escaping (WKNavigationActionPolicy) -> Void) {
        let url = action.request.url
        if action.shouldPerformDownload && action.sourceFrame.isMainFrame && url?.scheme == "blob" {
            decide(.download)
        } else if action.targetFrame?.isMainFrame == true && url?.standardizedFileURL == page.standardizedFileURL {
            decide(.allow)
        } else {
            decide(.cancel)
        }
    }

    func webView(_ webView: WKWebView, navigationAction: WKNavigationAction, didBecome download: WKDownload) {
        download.delegate = self
    }

    func download(_ download: WKDownload, decideDestinationUsing response: URLResponse, suggestedFilename: String,
                  completionHandler done: @escaping (URL?) -> Void) {
        let picker = NSSavePanel()
        picker.nameFieldStringValue = Self.leaf(suggestedFilename)
        picker.beginSheetModal(for: window) { [weak self] answer in
            guard answer == .OK, let url = picker.url else { done(nil); return }
            if FileManager.default.fileExists(atPath: url.path) {
                self?.alert("내보낼 파일은 비어 있는 새 이름을 선택하세요.")
                done(nil)
            } else { done(url) }
        }
    }

    func download(_ download: WKDownload, didFailWithError error: Error, resumeData: Data?) {
        if (error as? URLError)?.code != .cancelled { alert("내보낸 파일을 저장하지 못했습니다.") }
    }

    func webViewWebContentProcessDidTerminate(_ webView: WKWebView) {
        if confirm("편집기가 중지됐습니다. 마지막 로컬 복사본을 열어 볼까요?", accept: "다시 열기") {
            webView.loadFileURL(page, allowingReadAccessTo: page)
        }
    }
}
