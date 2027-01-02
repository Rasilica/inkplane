import Foundation

// Only the native open/save panels can mint a ticket. Paths never cross the page boundary.
private final class Ticket {
    let url: URL
    let target: OpaquePointer

    init?(_ url: URL) {
        guard url.isFileURL, let file = url.withUnsafeFileSystemRepresentation({ $0.flatMap { ink_select($0) } }) else { return nil }
        self.url = url
        target = file
    }

    deinit { ink_release(target) }

    func info() -> [String: Any]? {
        var size: UInt64 = 0
        var time: Int64 = 0
        guard ink_info(target, &size, &time) else { return nil }
        return ["size": size, "lastModified": time]
    }
}

final class Tickets {
    var remember: ((URL) -> Void)?
    private var lastPick: Ticket?
    private var held: [String: Ticket] = [:]

    func picked(_ url: URL?) { lastPick = url.flatMap(Ticket.init) }

    private func offer(_ ticket: Ticket) -> [String: String] {
        let key = UUID().uuidString
        held[key] = ticket
        return ["key": key, "name": ticket.url.lastPathComponent]
    }

    func destination(_ url: URL) -> [String: String]? {
        guard url.pathExtension.lowercased() == "inkplane", let ticket = Ticket(url) else { return nil }
        return offer(ticket)
    }

    func request(_ message: [String: Any]) -> Any? {
        guard let op = message["op"] as? String else { return nil }
        if op == "picked" {
            defer { lastPick = nil }
            guard let ticket = lastPick, let info = ticket.info(),
                  let name = message["name"] as? String, name == ticket.url.lastPathComponent,
                  let size = message["size"] as? NSNumber, size.uint64Value == info["size"] as? UInt64 else { return nil }
            return offer(ticket)
        }
        guard let key = message["key"] as? String, let ticket = held[key] else { return nil }
        switch op {
        case "info": return ticket.info()
        case "recent": remember?(ticket.url)
        case "release": held.removeValue(forKey: key)
        case "same":
            guard let other = message["other"] as? String, let source = held[other] else { return nil }
            return ink_same(ticket.target, source.target)
        case "begin":
            guard let length = message["length"] as? NSNumber, length.int64Value > 0,
                  ink_begin(ticket.target, length.uint64Value) else { return nil }
        case "part":
            guard let encoded = message["data"] as? String, encoded.utf8.count <= 349528,
                  let data = Data(base64Encoded: encoded), !data.isEmpty,
                  data.withUnsafeBytes({ ink_push(ticket.target, $0.bindMemory(to: UInt8.self).baseAddress, $0.count) })
            else { ink_abort(ticket.target); return nil }
        case "finish": guard ink_finish(ticket.target) else { return nil }
        case "abort": ink_abort(ticket.target)
        default: return nil
        }
        return true
    }
}
