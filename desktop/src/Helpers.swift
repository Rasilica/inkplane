import AppKit

// A program at work. The last reference ends it, which may be that of a thread that waits for it.
private final class Work: @unchecked Sendable {
    let key = UUID().uuidString
    let pointer: OpaquePointer

    init(_ pointer: OpaquePointer) { self.pointer = pointer }
    deinit { ink_dismiss(pointer) }
}

private func taken(_ text: UnsafeMutablePointer<CChar>?) -> String? {
    guard let text else { return nil }
    defer { ink_free(text) }
    return String(cString: text)
}

/// Claude Code and Codex, which somebody has installed and signed in to. The page says what is
/// asked. Which program runs, with which options, is decided on this side.
@MainActor
final class Helpers {
    typealias Reply = (Any?, String?) -> Void
    private static let guides = [
        "codex": URL(string: "https://learn.chatgpt.com/docs/codex/cli")!,
    ]
    private var work: Work?

    func stop() {
        if let work { ink_stop(work.pointer) }
        work = nil
    }

    private func later(_ reply: @escaping Reply, _ make: @escaping () -> Any?) {
        DispatchQueue.global(qos: .userInitiated).async {
            let value = make()
            DispatchQueue.main.async { value == nil ? reply(nil, "프로그램을 실행하지 못했습니다.") : reply(value, nil) }
        }
    }

    func request(_ op: String, _ message: [String: Any], reply: @escaping Reply) {
        let kind = message["kind"] as? String ?? ""
        switch op {
        case "helpers": later(reply) { taken(ink_helpers()) }
        case "helper-guide":
            reply(Self.guides[kind].map(NSWorkspace.shared.open) == true, nil)
        case "helper-login":
            later(reply) {
                guard let place = taken(ink_helper_place(kind)) else { return false }
                let terminal = URL(fileURLWithPath: "/System/Applications/Utilities/Terminal.app")
                NSWorkspace.shared.open([URL(fileURLWithPath: place)], withApplicationAt: terminal, configuration: NSWorkspace.OpenConfiguration())
                return true
            }
        case "helper-start": start(kind, message, reply)
        default:
            guard let work, message["key"] as? String == work.key else { reply(nil, "끝난 작업입니다."); return }
            switch op {
            case "helper-next": later(reply) { taken(ink_next(work.pointer)) }
            case "helper-tell":
                let (caller, line) = (message["caller"] as? Int ?? -1, message["line"] as? String ?? "")
                later(reply) { caller >= 0 && ink_tell(work.pointer, caller, line) }
            case "helper-stop":
                stop()
                reply(true, nil)
            default: reply(nil, "허용되지 않은 요청입니다.")
            }
        }
    }

    private func start(_ kind: String, _ message: [String: Any], _ reply: @escaping Reply) {
        stop()
        let text = { (name: String) in message[name] as? String ?? "" }
        let (model, system, input) = (text("model"), text("system"), text("input"))
        let images = (message["images"] as? [String] ?? []).compactMap { Data(base64Encoded: $0) }
        let relay = Bundle.main.executablePath ?? ""
        DispatchQueue.global(qos: .userInitiated).async {
            let work = Self.folder(images).flatMap { folder in
                let pointer = ink_ask(kind, model, system, input, folder, relay)
                if pointer == nil { try? FileManager.default.removeItem(atPath: folder) }
                return pointer.map(Work.init)
            }
            DispatchQueue.main.async {
                guard let work else { reply(nil, "프로그램을 실행하지 못했습니다. 설치와 업데이트 상태를 확인해 주세요."); return }
                self.stop()
                self.work = work
                reply(work.key, nil)
            }
        }
    }

    /// A folder that nobody else can open, with the pictures of a request. Its name is short
    /// because the name of a socket may have only 104 bytes.
    private nonisolated static func folder(_ images: [Data]) -> String? {
        var name = Array((NSTemporaryDirectory() + "ink.XXXXXX").utf8CString)
        guard mkdtemp(&name) != nil else { return nil }
        let folder = String(cString: name)
        do {
            for (i, image) in images.enumerated() { try image.write(to: URL(fileURLWithPath: "\(folder)/\(i).\(kindOf(image))")) }
            return folder
        } catch {
            try? FileManager.default.removeItem(atPath: folder)
            return nil
        }
    }

    private nonisolated static func kindOf(_ image: Data) -> String {
        switch image.first {
        case 0x89: "png"
        case 0x47: "gif"
        case 0x52: "webp"
        default: "jpg"
        }
    }
}
