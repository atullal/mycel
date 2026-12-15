import Foundation

struct Profile: Decodable {
    let id: String
    let name: String
    let compactCode: String
    let contactCodeFull: String
    /// Your profile photo (`set_photo`); its `localPath` is always set.
    var photo: ChatMessage.Attachment? = nil
    var inviteURL: URL? { InviteLink.shareURL(code: contactCodeFull) }
}

struct Friend: Decodable, Identifiable {
    let id: String
    let name: String
    let awaitingKeys: Bool
    /// Their profile photo, if they shared one.
    var photo: ChatMessage.Attachment? = nil
}

struct Chat: Decodable, Identifiable {
    let id: String
    struct Member: Decodable, Identifiable {
        let id: String
        let name: String
        let role: String
        let isMe: Bool
        /// Their profile photo: none for keepers, your own when `isMe`.
        var photo: ChatMessage.Attachment? = nil
    }
    let members: [Member]
    let threadKey: String?
    let aliases: [String]?
    var stableID: String { threadKey.flatMap { $0.isEmpty ? nil : $0 } ?? id }
    func matches(_ selection: String?) -> Bool {
        guard let selection else { return false }
        return selection == id || selection == stableID || aliases?.contains(selection) == true
    }
    private enum CodingKeys: String, CodingKey {
        case id, members, threadKey, aliases, linkedCopy, unread, direct, selfChat, canInviteByCode, request, active, myRole, lastMessage
        case storedTitle = "title"
    }
    private let storedTitle: String
    /// Only the self-chat has an app-provided title. Never translate a contact
    /// or group just because its chosen name matches a localized string key.
    var title: String { isSelfChat ? String(localized: "Message yourself") : storedTitle }
    var portraitKey: String { direct ? members.first(where: { !$0.isMe })?.id ?? id : id }
    let unread: Int
    let direct: Bool
    /// Missing on summaries produced before the private self-chat was introduced.
    let selfChat: Bool?
    let canInviteByCode: Bool?
    var isSelfChat: Bool { selfChat == true }
    let request: Bool
    let active: Bool
    let myRole: String?
    let lastMessage: ChatMessage?
    let linkedCopy: Bool?
    var canSendText: Bool { active && !request && (myRole == "admin" || myRole == "member") }
    /// Replies, media and calls require a local chat membership.
    var canReply: Bool { linkedCopy != true && canSendText }
    var canCall: Bool { canReply && !isSelfChat && members.contains { !$0.isMe && $0.role != "keeper" } }
}

struct ChatMessage: Decodable, Identifiable {
    struct Attachment: Decodable {
        let blob: String
        let name: String
        let mime: String
        let localPath: String?
    }
    let id: String
    let conversation: String
    struct Reaction: Decodable { let emoji: String; let by: [String] }
    let replyTo: String?
    let edited: Bool
    let reactions: [Reaction]
    let authorName: String
    let body: String
    let displayBody: String?
    let mentions: [String]?
    let deleted: Bool
    let isMine: Bool
    let sentAt: Double
    let linkedCopy: Bool?
    let delivery: String
    let attachments: [Attachment]

    var date: Date { Date(timeIntervalSince1970: sentAt / 1000) }
    var isSharingCode: Bool { linkedCopy != true && body.hasPrefix("MD1-") && body.utf8.count <= 32768 && !body.contains(" ") }
    var text: String {
        if deleted { return "Message deleted" }
        if linkedCopy == true { return body }
        if isSharingCode { return String(localized: "Private chat sharing") }
        return ([displayBody ?? body] + attachments.map(\.name)).filter { !$0.isEmpty }.joined(separator: "\n")
    }
    var deliveryLabel: String {
        switch delivery {
        case "local": return "Waiting to send"
        case "sent": return "Sent"
        case "delivered": return "Delivered"
        case "read": return "Read"
        default: return ""
        }
    }
}

struct MycelError: LocalizedError {
    let message: String
    init(_ message: String) { self.message = message }
    var errorDescription: String? { message }
}

enum InviteLink {
    // Keep the signed card in the fragment so the website never receives it.
    static func shareURL(code: String) -> URL? {
        var parts = URLComponents()
        parts.scheme = "https"
        parts.host = "mycel-chat.com"
        parts.path = "/invite/"
        parts.fragment = code
        return parts.url
    }

    static func code(from input: String) throws -> String {
        let value = input.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !value.isEmpty, value.utf8.count <= 24577 else { throw MycelError("Enter a valid Mycel code.") }
        if value.lowercased().hasPrefix("mc1-") || (value.hasPrefix("mycel:") && !value.hasPrefix("mycel://")) {
            return value
        }
        guard let url = URL(string: value) else { throw MycelError("Enter a valid Mycel code.") }
        return try code(from: url)
    }

    static func code(from url: URL) throws -> String {
        guard let parts = URLComponents(url: url, resolvingAgainstBaseURL: false),
              parts.user == nil, parts.password == nil, parts.port == nil, parts.query == nil,
              (parts.scheme == "https" && parts.host == "mycel-chat.com" && (parts.path == "/invite/" || parts.path == "/invite")) ||
              // Links shared before the site moved to its own domain.
              (parts.scheme == "https" && parts.host == "atullal.xyz" && (parts.path == "/mycel/invite/" || parts.path == "/mycel/invite")) ||
              ((parts.scheme == "mycel" || parts.scheme == "mycel-native") && parts.host == "invite" && parts.path.isEmpty),
              let code = parts.fragment, code.hasPrefix("mycel:"), code.utf8.count <= 8192
        else { throw MycelError("This invite link is invalid. Ask them to share it again.") }
        return code
    }
}
