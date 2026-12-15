import CryptoKit
import Foundation
#if canImport(UIKit)
import UIKit
#else
import AppKit
#endif

struct ChatPreferences: Codable, Equatable {
    var pinned = false
    var archived = false
    var muted = false
    var draft = ""
    /// Absent in older profiles and after "Use default". Unknown IDs survive
    /// round trips through an older client without changing any other settings.
    var messageColor: String?
}

// These device-local values follow the actual runtime profile, including isolated test profiles.
@MainActor
final class ChatPreferencesStore: ObservableObject {
    @Published private var values: [String: ChatPreferences] = [:]
    private var directory: URL?
    private var loaded: Set<String> = []
    /// Chats whose in-memory value is newer than the file on disk (draft edits wait here).
    private var pending: Set<String> = []
    private var flushTask: Task<Void, Never>?
    private var observers: [NSObjectProtocol] = []
    /// Drafts change on every keystroke; write them at most this often.
    private static let draftDelay: UInt64 = 500_000_000

    init() {
        // Write any waiting draft before the app quits or leaves the screen.
        #if canImport(UIKit)
        let names = [UIApplication.willResignActiveNotification, UIApplication.didEnterBackgroundNotification,
                     UIApplication.willTerminateNotification]
        #else
        let names = [NSApplication.willTerminateNotification, NSApplication.willResignActiveNotification]
        #endif
        observers = names.map { name in
            NotificationCenter.default.addObserver(forName: name, object: nil, queue: .main) { [weak self] _ in
                MainActor.assumeIsolated { self?.flush() }
            }
        }
    }

    func load(_ chats: [Chat], profile: URL) throws {
        if directory == nil {
            let folder = profile.appendingPathComponent("chat-preferences", isDirectory: true)
            try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true,
                                                     attributes: [.posixPermissions: 0o700])
            directory = folder
        }
        for chat in chats where !loaded.contains(chat.stableID) {
            let url = file(chat.stableID)
            if FileManager.default.fileExists(atPath: url.path) {
                values[chat.stableID] = try JSONDecoder().decode(ChatPreferences.self, from: Data(contentsOf: url))
            }
            loaded.insert(chat.stableID)
        }
    }

    func get(_ chat: Chat) -> ChatPreferences { values[chat.stableID] ?? ChatPreferences() }

    func update(_ chat: Chat, _ mutate: (inout ChatPreferences) -> Void) throws {
        guard directory != nil else { throw MycelError("Open your chats again to save this change.") }
        let id = chat.stableID
        let previous = get(chat)
        var next = previous
        mutate(&next)
        guard previous != next else { return }
        var onlyDraft = previous
        onlyDraft.draft = next.draft
        if next == ChatPreferences() { values.removeValue(forKey: id) } else { values[id] = next }
        if onlyDraft == next {
            // A draft edit: keep it in memory now and write it once typing pauses.
            pending.insert(id)
            scheduleFlush()
        } else {
            do {
                try write(id)
                pending.remove(id)
            } catch {
                // Keep the prior alert policy if the new preference could not be saved.
                values[id] = previous
                pending.insert(id)
                scheduleFlush()
                throw error
            }
        }
    }

    /// Writes every waiting change now. Called on a timer, and before quit or backgrounding.
    func flush() {
        flushTask?.cancel()
        flushTask = nil
        for id in pending {
            // A failed write stays pending and is tried again on the next flush.
            if (try? write(id)) != nil { pending.remove(id) }
        }
    }

    private func scheduleFlush() {
        flushTask?.cancel()
        flushTask = Task { [weak self] in
            try? await Task.sleep(nanoseconds: Self.draftDelay)
            guard !Task.isCancelled else { return }
            self?.flush()
        }
    }

    private func write(_ id: String) throws {
        let url = file(id)
        guard let value = values[id] else {
            if FileManager.default.fileExists(atPath: url.path) { try FileManager.default.removeItem(at: url) }
            return
        }
        let bytes = try JSONEncoder().encode(value)
        #if os(iOS)
        try bytes.write(to: url, options: [.atomic, .completeFileProtectionUntilFirstUserAuthentication])
        #else
        try bytes.write(to: url, options: .atomic)
        #endif
        try FileManager.default.setAttributes([.posixPermissions: 0o600], ofItemAtPath: url.path)
    }

    private func file(_ key: String) -> URL {
        let name = SHA256.hash(data: Data(key.utf8)).map { String(format: "%02x", $0) }.joined()
        return directory!.appendingPathComponent(name)
    }
}
