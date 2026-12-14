import Foundation

/// The hand-off between Mycel and its Share extension, in the App Group container.
///
/// The extension never opens the profile: the messaging core, its keys and its network
/// links stay in the app. The app writes a list of its chats here; the extension shows
/// it, copies what is shared into an outbox entry, and asks the app to send. The app
/// sends each entry through the core like any message, then deletes it.
///
///     <group>/Share/chats.json            the chat list, newest first
///     <group>/Share/avatars/<blob>.jpg    their photos
///     <group>/Share/outbox/<id>/entry.json and the shared files beside it
enum ShareInbox {
    /// Posted (Darwin notification) when the extension adds to the outbox.
    static let outboxChanged = "com.atullal.mycel.native.share.outbox"
    /// Opens the app to send what's waiting (the Mac extension launches it in the background).
    static let sendURL = URL(string: "mycel://share")!

    struct Chat: Codable, Identifiable, Equatable {
        let id: String
        /// The conversation's thread key: share-sheet suggestions name chats by it.
        let thread: String
        let title: String
        /// Picks the avatar tone, as in the app.
        let toneKey: String
        /// A file name under `avatars`, when the chat has a photo on this device.
        let photo: String?
    }

    struct Snapshot: Codable {
        let profile: String
        let chats: [Chat]
    }

    struct Entry: Codable, Identifiable {
        struct File: Codable {
            /// The file's name inside the entry's folder.
            let name: String
            let isPhoto: Bool
        }
        let id: String
        let profile: String
        let chat: String
        let body: String
        let files: [File]
        let created: Date
        var attempts: Int = 0
    }

    /// The App Group container, or nil when this build isn't signed with the App Group.
    static var root: URL? {
        guard let group = Bundle.main.object(forInfoDictionaryKey: "MycelAppGroup") as? String, !group.isEmpty,
              let container = FileManager.default.containerURL(forSecurityApplicationGroupIdentifier: group) else { return nil }
        return container.appendingPathComponent("Share", isDirectory: true)
    }

    static var avatars: URL? { root?.appendingPathComponent("avatars", isDirectory: true) }
    static var outbox: URL? { root?.appendingPathComponent("outbox", isDirectory: true) }

    // MARK: Chats

    static func readSnapshot() -> Snapshot? {
        guard let url = root?.appendingPathComponent("chats.json"), let data = try? Data(contentsOf: url) else { return nil }
        return try? JSONDecoder().decode(Snapshot.self, from: data)
    }

    static func write(_ snapshot: Snapshot) throws {
        guard let root else { return }
        try FileManager.default.createDirectory(at: root, withIntermediateDirectories: true)
        let url = root.appendingPathComponent("chats.json")
        let data = try JSONEncoder().encode(snapshot)
        if (try? Data(contentsOf: url)) == data { return }
        try data.write(to: url, options: [.atomic, .completeFileProtectionUntilFirstUserAuthentication])
    }

    /// Removes the chat list, its photos and anything waiting (the profile changed or was erased).
    static func clear() {
        guard let root else { return }
        try? FileManager.default.removeItem(at: root)
    }

    // MARK: Outbox

    /// A new, empty entry folder for the extension to copy shared files into.
    static func newEntryFolder() throws -> (id: String, folder: URL) {
        guard let outbox else { throw ShareError.unavailable }
        let id = UUID().uuidString
        let folder = outbox.appendingPathComponent(id, isDirectory: true)
        try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
        return (id, folder)
    }

    /// Writes the entry last, so the app never sees a half-copied one.
    static func commit(_ entry: Entry) throws {
        guard let outbox else { throw ShareError.unavailable }
        let data = try JSONEncoder().encode(entry)
        try data.write(to: outbox.appendingPathComponent(entry.id).appendingPathComponent("entry.json"),
                       options: [.atomic, .completeFileProtectionUntilFirstUserAuthentication])
        CFNotificationCenterPostNotification(CFNotificationCenterGetDarwinNotifyCenter(),
                                             CFNotificationName(outboxChanged as CFString), nil, nil, true)
    }

    static func pending() -> [(entry: Entry, folder: URL)] {
        guard let outbox, let folders = try? FileManager.default.contentsOfDirectory(at: outbox, includingPropertiesForKeys: nil) else { return [] }
        return folders.compactMap { folder in
            guard let data = try? Data(contentsOf: folder.appendingPathComponent("entry.json")),
                  let entry = try? JSONDecoder().decode(Entry.self, from: data) else { return nil }
            return (entry, folder)
        }.sorted { $0.entry.created < $1.entry.created }
    }

    static func update(_ entry: Entry, in folder: URL) {
        guard let data = try? JSONEncoder().encode(entry) else { return }
        try? data.write(to: folder.appendingPathComponent("entry.json"), options: .atomic)
    }

    static func remove(_ folder: URL) { try? FileManager.default.removeItem(at: folder) }

    /// Entry folders the extension started but never committed (it was closed mid-copy).
    static func pruneAbandoned(olderThan age: TimeInterval = 3600) {
        guard let outbox, let folders = try? FileManager.default.contentsOfDirectory(
            at: outbox, includingPropertiesForKeys: [.creationDateKey]) else { return }
        for folder in folders where !FileManager.default.fileExists(atPath: folder.appendingPathComponent("entry.json").path) {
            let created = (try? folder.resourceValues(forKeys: [.creationDateKey]).creationDate) ?? .distantPast
            if Date().timeIntervalSince(created) > age { remove(folder) }
        }
    }

    enum ShareError: LocalizedError {
        case unavailable
        var errorDescription: String? { "Open Mycel once, then try sharing again." }
    }
}
