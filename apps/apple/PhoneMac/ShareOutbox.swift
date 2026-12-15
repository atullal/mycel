import Foundation

/// The app's side of the Share extension (SCREENS.md §16, see `ShareInbox`): it keeps the
/// extension's chat list current and sends what was shared. Sending happens as soon as
/// the extension asks (a Darwin notification while Mycel runs, `mycel://share` on the
/// Mac), and otherwise the next time Mycel opens its profile.
@MainActor
final class ShareOutbox {
    static let shared = ShareOutbox()
    private var draining = false
    private var listening = false
    private var avatarsWritten = Set<String>()

    /// Publishes the chats someone can send to, newest first, with their photos.
    func publish(_ chats: [Chat], profile: Profile) {
        guard ShareInbox.root != nil else { return }
        listen()
        let avatars = ShareInbox.avatars
        if let avatars { try? FileManager.default.createDirectory(at: avatars, withIntermediateDirectories: true) }
        var rows: [ShareInbox.Chat] = []
        for chat in chats where chat.canReply {
            var photo: String?
            if chat.direct, let file = chat.members.first(where: { !$0.isMe })?.photo,
               let local = file.localPath, let avatars {
                let name = file.blob + ".jpg"
                let target = avatars.appendingPathComponent(name)
                if avatarsWritten.contains(name) || FileManager.default.fileExists(atPath: target.path) {
                    photo = name
                } else if (try? FileManager.default.copyItem(at: URL(fileURLWithPath: local), to: target)) != nil {
                    photo = name
                }
                if photo != nil { avatarsWritten.insert(name) }
            }
            rows.append(ShareInbox.Chat(id: chat.id, thread: chat.stableID, title: chat.title, toneKey: chat.portraitKey, photo: photo))
            if rows.count == 60 { break }
        }
        try? ShareInbox.write(ShareInbox.Snapshot(profile: profile.id, chats: rows))
    }

    /// The profile changed or was erased: nothing shared under the old one may be sent.
    func reset() {
        avatarsWritten.removeAll()
        ShareInbox.clear()
    }

    /// Sends everything waiting in the outbox through the core, oldest first.
    func drain(_ model: ChatsModel) async {
        guard !draining, let profile = model.profile, ShareInbox.root != nil else { return }
        draining = true
        defer { draining = false }
        ShareInbox.pruneAbandoned()
        for (entry, folder) in ShareInbox.pending() {
            guard entry.profile == profile.id else { ShareInbox.remove(folder); continue }
            guard let chat = model.chats.first(where: { $0.matches(entry.chat) }), chat.canReply else {
                ShareInbox.remove(folder)
                model.error = "What you shared couldn’t be sent, because that chat isn’t available any more."
                continue
            }
            let files = entry.files.map { folder.appendingPathComponent($0.name).path }
            do {
                struct Sent: Decodable { let id: String }
                let _: Sent = try await model.engine.call("send_message", ["id": chat.id, "body": entry.body, "attachments": files])
                ShareInbox.remove(folder)
            } catch {
                var next = entry
                next.attempts += 1
                if next.attempts >= 3 {
                    ShareInbox.remove(folder)
                    model.error = "What you shared with \(chat.title) couldn’t be sent. \(error.localizedDescription)"
                } else {
                    ShareInbox.update(next, in: folder)
                }
            }
        }
    }

    private func listen() {
        guard !listening else { return }
        listening = true
        CFNotificationCenterAddObserver(CFNotificationCenterGetDarwinNotifyCenter(), nil, { _, _, _, _, _ in
            Task { @MainActor in await ShareOutbox.shared.drain(ChatsModel.shared) }
        }, ShareInbox.outboxChanged as CFString, nil, .deliverImmediately)
    }
}
