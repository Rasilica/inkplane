import AppKit

@main @MainActor
struct StorageTest {
    static func main() throws {
        let root = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString, isDirectory: true)
        try FileManager.default.createDirectory(at: root, withIntermediateDirectories: false)
        defer { try? FileManager.default.removeItem(at: root) }
        let original = root.appendingPathComponent("원본.fig")
        let bytes = Data([80, 75, 3, 4, 12, 13, 14, 15])
        try bytes.write(to: original)
        let app = NSApplication.shared
        app.setActivationPolicy(.prohibited)
        let desktop = Desktop()
        let file = desktop.menus().item(at: 1)?.submenu
        precondition(file?.items.first?.keyEquivalent == "n")
        desktop.application(app, open: [original, URL(string: "https://example.invalid/untrusted.fig")!])
        precondition(desktop.queue == [original])
        let imported = root.appendingPathComponent("두 번째.pix")
        let item = NSMenuItem()
        item.representedObject = imported
        desktop.openAgain(item)
        guard desktop.queue == [original, imported] else {
            print("A local import from Open Recent was lost before the editor was ready")
            exit(1)
        }
        let tickets = Tickets()
        var recent = [URL]()
        tickets.remember = { recent.append($0) }
        func ask(_ op: String, _ key: String, _ extra: [String: Any] = [:]) -> Any? {
            tickets.request(["op": op, "key": key].merging(extra) { current, _ in current })
        }
        precondition(ask("info", "guessed") == nil)
        tickets.picked(original)
        precondition(ask("picked", "", ["name": "other", "size": 8]) == nil)
        tickets.picked(original)
        let source = ask("picked", "", ["name": "원본.fig", "size": 8]) as! [String: String]
        precondition(recent.isEmpty && source["name"] == "원본.fig")
        let first = source["key"]!
        precondition(ask("recent", first) is Bool && recent == [original])
        precondition(ask("begin", first, ["length": 8]) == nil)
        precondition(tickets.destination(original) == nil)
        let output = root.appendingPathComponent("시안.inkplane")
        let destination = tickets.destination(output)!
        let key = destination["key"]!
        precondition(key != first && !destination.values.contains(output.path))
        precondition(ask("same", first, ["other": key]) as? Bool == false)
        precondition(ask("begin", key, ["length": 8]) is Bool)
        precondition(ask("part", key, ["data": bytes.base64EncodedString()]) is Bool)
        precondition(!FileManager.default.fileExists(atPath: output.path))
        precondition(ask("finish", key) is Bool)
        let result = try Data(contentsOf: output)
        precondition(result == bytes)
        precondition(ask("info", key) is [String: Any])
        precondition(ask("begin", key, ["length": 8]) is Bool)
        precondition(ask("part", key, ["data": "!!"]) == nil)
        precondition(ask("abort", key) is Bool)
        precondition(ask("begin", key, ["length": 8]) is Bool)
        precondition(ask("part", key, ["data": bytes.base64EncodedString()]) is Bool)
        try Data("another writer".utf8).write(to: output, options: .atomic)
        precondition(ask("finish", key) == nil)
        precondition(ask("release", key) is Bool && ask("info", key) == nil)
        let untouched = try Data(contentsOf: output)
        precondition(untouched == Data("another writer".utf8))
        let originals = try Data(contentsOf: original)
        precondition(originals == bytes)
        print("Native tickets: open, recent, save, abort, stale, release passed")
        try programs(desktop.helpers, root)
        print("Native programs: state, start, pictures, lines, stop passed")
    }

    /// A shell made here leads to a program made here, so nothing that is installed is started.
    static func programs(_ helpers: Helpers, _ root: URL) throws {
        func script(_ name: String, _ body: String) throws {
            let file = root.appendingPathComponent(name)
            try Data("#!/bin/sh\n\(body)\n".utf8).write(to: file)
            try FileManager.default.setAttributes([.posixPermissions: 0o755], ofItemAtPath: file.path)
        }
        try script("shell", "printf '\\001%s\\001' '\(root.path)'")
        try script("claude", "case $1 in --version) echo 2.1.358;; auth) exit 1;; *) pwd; ls ..; exec cat;; esac")
        try script("codex", "echo codex-cli 0.1.0")
        setenv("SHELL", root.appendingPathComponent("shell").path, 1)
        func ask(_ op: String, _ message: [String: Any] = [:]) -> Any? {
            var answer: (Any?, String?)?
            helpers.request(op, message) { answer = ($0, $1) }
            let end = Date(timeIntervalSinceNow: 20)
            while answer == nil && Date() < end { RunLoop.main.run(mode: .default, before: Date(timeIntervalSinceNow: 0.02)) }
            return answer?.1 == nil ? answer?.0 : nil
        }
        precondition(ask("helpers") as? String == "claude signedOut 2.1.358\ncodex old 0.1.0")
        precondition(ask("helper-guide", ["kind": "other"]) as? Bool == false)
        let message = ["kind": "claude", "input": "안녕", "images": [Data([0x89, 80]).base64EncodedString()]] as [String: Any]
        precondition(ask("helper-start", message.merging(["model": "--version"]) { $1 }) == nil)
        precondition(ask("helper-start", message.merging(["kind": "other"]) { $1 }) == nil)
        let key = ask("helper-start", message) as! String
        precondition(ask("helper-next", ["key": "guessed"]) == nil)
        var said = ""
        while !said.contains("x0") { said += (ask("helper-next", ["key": key]) as! String) + "\n" }
        let folder = said.split(separator: "\n").first!.dropFirst().replacingOccurrences(of: "/work", with: "")
        precondition(said.contains("\no0.png\no" + "s\n") && said.contains("\no안녕\n"))
        let mode = try FileManager.default.attributesOfItem(atPath: folder)[.posixPermissions] as? Int
        precondition(mode == 0o700)
        precondition(ask("helper-tell", ["key": key, "caller": 3, "line": "{}"]) as? Bool == false)
        precondition(ask("helper-stop", ["key": key]) as? Bool == true)
        precondition(!FileManager.default.fileExists(atPath: folder) && ask("helper-next", ["key": key]) == nil)
    }
}
