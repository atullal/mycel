import Foundation

// Keep WatchConnectivity messages small even with long Unicode names or bodies.
struct WatchChat: Codable, Identifiable, Equatable {
    let id: String
    let title: String
    let preview: String
    let canReply: Bool
    let portraitKey: String?
    /// Unread messages, shown as a badge and a bold time on the Watch.
    var unread = 0
    /// When the last message was sent, in milliseconds since 1970.
    var lastSentAt: Double?
    /// A group chat: the Watch names the sender of each message.
    var group = false

    init(_ chat: Chat) {
        id = chat.id
        title = String(decoding: chat.title.utf8.prefix(180), as: UTF8.self)
        preview = String(decoding: (chat.lastMessage.map(WatchText.preview) ?? "").utf8.prefix(240), as: UTF8.self)
        canReply = chat.canReply
        portraitKey = chat.portraitKey
        unread = chat.active && !chat.request ? chat.unread : 0
        lastSentAt = chat.lastMessage?.sentAt
        group = !chat.direct
    }

    // Rows saved or sent by an older build have no unread, time or group fields.
    init(from decoder: Decoder) throws {
        let values = try decoder.container(keyedBy: CodingKeys.self)
        id = try values.decode(String.self, forKey: .id)
        title = try values.decode(String.self, forKey: .title)
        preview = try values.decode(String.self, forKey: .preview)
        canReply = try values.decode(Bool.self, forKey: .canReply)
        portraitKey = try values.decodeIfPresent(String.self, forKey: .portraitKey)
        unread = try values.decodeIfPresent(Int.self, forKey: .unread) ?? 0
        lastSentAt = try values.decodeIfPresent(Double.self, forKey: .lastSentAt)
        group = try values.decodeIfPresent(Bool.self, forKey: .group) ?? false
    }

    var lastDate: Date? { lastSentAt.map { Date(timeIntervalSince1970: $0 / 1000) } }
}

struct WatchLine: Codable, Identifiable {
    let id: String
    let body: String
    let mine: Bool
    /// The sender's id and name, for group chats.
    var author: String?
    var authorName: String?
    var sentAt: Double?
    /// local, sent, delivered or read, for your own messages.
    var delivery: String?

    init(_ message: ChatMessage, author: String? = nil, showsDelivery: Bool = true) {
        id = message.id
        let text = WatchText.body(message)
        let bytes = text.utf8
        body = bytes.count <= 900 ? text : String(decoding: bytes.prefix(900), as: UTF8.self) + "…"
        mine = message.isMine
        self.author = author
        authorName = String(decoding: message.authorName.utf8.prefix(120), as: UTF8.self)
        sentAt = message.sentAt
        delivery = message.isMine && showsDelivery ? message.delivery : nil
    }

    init(from decoder: Decoder) throws {
        let values = try decoder.container(keyedBy: CodingKeys.self)
        id = try values.decode(String.self, forKey: .id)
        body = try values.decode(String.self, forKey: .body)
        mine = try values.decode(Bool.self, forKey: .mine)
        author = try values.decodeIfPresent(String.self, forKey: .author)
        authorName = try values.decodeIfPresent(String.self, forKey: .authorName)
        sentAt = try values.decodeIfPresent(Double.self, forKey: .sentAt)
        delivery = try values.decodeIfPresent(String.self, forKey: .delivery)
    }

    var date: Date? { sentAt.map { Date(timeIntervalSince1970: $0 / 1000) } }
}

/// A message as `list_messages` returns it, with the sender's id, which `ChatMessage`
/// leaves out: the Watch colours group senders by it.
struct AuthoredMessage: Decodable {
    let message: ChatMessage
    let author: String?
    private enum Keys: String, CodingKey { case author }
    init(from decoder: Decoder) throws {
        message = try ChatMessage(from: decoder)
        author = try decoder.container(keyedBy: Keys.self).decodeIfPresent(String.self, forKey: .author)
    }
}

/// What the Watch shows for a message: its text, or what was attached, in the words the
/// phone uses ("Voice message", "Photo").
enum WatchText {
    static func body(_ message: ChatMessage) -> String {
        if message.deleted { return String(localized: "Message deleted") }
        if message.isSharingCode { return String(localized: "Private chat sharing") }
        let text = (message.displayBody ?? message.body).trimmingCharacters(in: .whitespacesAndNewlines)
        let files = attachments(message)
        return [text, files].filter { !$0.isEmpty }.joined(separator: "\n")
    }

    static func preview(_ message: ChatMessage) -> String {
        if message.deleted || message.isSharingCode { return body(message) }
        let text = (message.displayBody ?? message.body).trimmingCharacters(in: .whitespacesAndNewlines)
        if let first = text.split(whereSeparator: \.isNewline).first { return String(first) }
        return attachments(message)
    }

    private static func attachments(_ message: ChatMessage) -> String {
        guard let file = message.attachments.first else { return "" }
        let count = message.attachments.count
        if file.mime.hasPrefix("image/") { return count > 1 ? String(localized: "\(count) photos") : String(localized: "Photo") }
        if file.mime.hasPrefix("video/") { return count > 1 ? String(localized: "\(count) videos") : String(localized: "Video") }
        if file.mime.hasPrefix("audio/") {
            return file.name.lowercased().hasPrefix("voice note") ? String(localized: "Voice message") : file.name
        }
        return count > 1 ? String(localized: "\(count) files") : file.name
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
            throw MycelError(String(localized: "This reply is too long."))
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
