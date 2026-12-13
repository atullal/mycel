import Foundation

// Keep WatchConnectivity messages small even with long Unicode names or bodies.
struct WatchChat: Codable, Identifiable, Equatable {
    let id: String
    let title: String
    let preview: String
    let canReply: Bool
    let portraitKey: String?

    init(_ chat: Chat) {
        id = chat.id
        title = String(decoding: chat.title.utf8.prefix(180), as: UTF8.self)
        preview = String(decoding: (chat.lastMessage?.text ?? "").utf8.prefix(240), as: UTF8.self)
        canReply = chat.canReply
        portraitKey = chat.portraitKey
    }
}

struct WatchLine: Codable, Identifiable {
    let id: String
    let body: String
    let mine: Bool
    init(_ message: ChatMessage) {
        id = message.id
        let bytes = message.text.utf8
        body = bytes.count <= 900 ? message.text : String(decoding: bytes.prefix(900), as: UTF8.self) + "…"
        mine = message.isMine
    }
}

struct WatchReply: Codable, Identifiable, Equatable {
    enum State: String, Codable { case waiting, failed, accepted }
    let id: String
    let profile: String
    let chat: String
    let body: String
    var state: State = .waiting
    var detail: String?
    var messageID: String?

    var request: [String: Any] {
        ["action": "send", "requestId": id, "expectedProfile": profile, "id": chat, "body": body]
    }
}

// Store data and its owner together. A restored/re-paired iPhone cannot claim an older outbox.
struct WatchCache: Codable {
    var profile: String?
    var chats: [WatchChat] = []
    var replies: [WatchReply] = []

    mutating func switchTo(_ id: String, chats newChats: [WatchChat]) {
        if profile != id {
            for index in replies.indices where replies[index].profile != id && replies[index].state == .waiting {
                replies[index].state = .failed
                replies[index].detail = "Your iPhone profile changed."
            }
        }
        profile = id
        chats = newChats
    }

    mutating func enqueue(chat: String, body: String) throws -> WatchReply {
        guard let profile, chats.contains(where: { $0.id == chat && $0.canReply }) else {
            throw MycelError("Open this chat on your iPhone first.")
        }
        guard !body.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty, body.utf8.count <= 4096 else {
            throw MycelError("Enter a reply of up to 4096 bytes.")
        }
        guard replies.filter({ $0.state != .accepted }).count < 64 else {
            throw MycelError("Review your waiting replies before adding more.")
        }
        let reply = WatchReply(id: UUID().uuidString.lowercased(), profile: profile, chat: chat, body: body)
        replies.append(reply)
        return reply
    }

    mutating func acknowledge(_ data: [String: Any]) {
        guard let id = data["requestId"] as? String, let account = data["expectedProfile"] as? String,
              let index = replies.firstIndex(where: { $0.id == id && $0.profile == account }),
              replies[index].state != .accepted else { return }
        if let message = data["messageId"] as? String, message.utf8.count == 64 {
            replies[index].state = .accepted
            replies[index].messageID = message
            replies[index].detail = nil
            let saved = replies.filter { $0.state == .accepted }
            if saved.count > 64 {
                let obsolete = Set(saved.prefix(saved.count - 64).map(\.id))
                replies.removeAll { obsolete.contains($0.id) }
            }
        } else if let issue = data["error"] as? String {
            replies[index].state = .failed
            replies[index].detail = String(issue.prefix(200))
        }
    }
}
