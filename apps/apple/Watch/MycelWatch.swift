import SwiftUI
import WatchConnectivity
import Darwin

@MainActor
private final class WatchInbox: NSObject, ObservableObject, WCSessionDelegate {
    @Published private(set) var state = WatchCache()
    @Published var reachable = false
    @Published var error: String?
    private var cacheURL: URL?
    private var activeRequests = Set<String>()
    private var attempted: [String: Date] = [:]

    override init() {
        super.init()
        do {
            var dir = try FileManager.default.url(for: .applicationSupportDirectory, in: .userDomainMask, appropriateFor: nil, create: true)
            dir.appendPathComponent("WatchInbox", isDirectory: true)
            try FileManager.default.createDirectory(at: dir, withIntermediateDirectories: true)
            var attributes = URLResourceValues()
            attributes.isExcludedFromBackup = true
            try dir.setResourceValues(attributes)
            let url = dir.appendingPathComponent("inbox-v1.json")
            if FileManager.default.fileExists(atPath: url.path) {
                state = try JSONDecoder().decode(WatchCache.self, from: Data(contentsOf: url))
            }
            cacheURL = url
        } catch { self.error = error.localizedDescription }
        guard WCSession.isSupported() else { return }
        WCSession.default.delegate = self
        WCSession.default.activate()
    }

    private func save(_ change: (inout WatchCache) throws -> Void) throws {
        guard let cacheURL else { throw MycelError("Watch reply storage is unavailable.") }
        var next = state
        try change(&next)
        let bytes = try JSONEncoder().encode(next)
        try bytes.write(to: cacheURL, options: [.atomic, .completeFileProtectionUntilFirstUserAuthentication])
        let file = try FileHandle(forWritingTo: cacheURL)
        try file.synchronize()
        try file.close()
        let directory = Darwin.open(cacheURL.deletingLastPathComponent().path, O_RDONLY)
        guard directory >= 0 else { throw POSIXError(.EIO) }
        defer { Darwin.close(directory) }
        guard Darwin.fsync(directory) == 0 else { throw POSIXError(.EIO) }
        state = next
    }

    nonisolated func session(_ session: WCSession, activationDidCompleteWith state: WCSessionActivationState, error: Error?) {
        Task { @MainActor in
            apply(session.receivedApplicationContext)
            reachable = session.isReachable
            flush()
            await refresh()
        }
    }
    nonisolated func sessionReachabilityDidChange(_ session: WCSession) {
        Task { @MainActor in
            reachable = session.isReachable
            flush()
            await refresh()
        }
    }
    nonisolated func session(_ session: WCSession, didReceiveApplicationContext context: [String: Any]) {
        Task { @MainActor in apply(context); flush() }
    }
    nonisolated func session(_ session: WCSession, didReceiveUserInfo userInfo: [String: Any] = [:]) {
        Task { @MainActor in ack(userInfo) }
    }

    private func apply(_ context: [String: Any]) {
        guard let account = context["profile"] as? String, account.utf8.count == 64,
              let data = (context["chats"] ?? context["rows"]) as? Data,
              let rows = try? JSONDecoder().decode([WatchChat].self, from: data),
              account != state.profile || rows != state.chats else { return }
        do {
            try save { $0.switchTo(account, chats: rows) }
            // A paired phone can change account while the Watch was asleep.
            for transfer in WCSession.default.outstandingUserInfoTransfers
                where transfer.userInfo["expectedProfile"] as? String != account { transfer.cancel() }
        } catch { self.error = error.localizedDescription }
    }

    func enqueue(_ body: String, for chat: String) throws {
        try save { _ = try $0.enqueue(chat: chat, body: body) }
        flush()
    }

    func retry(_ id: String) {
        do {
            try save { cache in
                guard let i = cache.replies.firstIndex(where: { $0.id == id && $0.profile == cache.profile && $0.state == .failed }) else { return }
                cache.replies[i].state = .waiting
                cache.replies[i].detail = nil
            }
            attempted[id] = nil
            flush()
        } catch { self.error = error.localizedDescription }
    }

    func dismissFailure(_ id: String) {
        do { try save { $0.replies.removeAll { $0.id == id && $0.state == .failed } } }
        catch { self.error = error.localizedDescription }
    }

    private func ack(_ result: [String: Any]) {
        guard result["action"] as? String == "ack", let token = result["requestId"] as? String,
              state.replies.contains(where: { $0.id == token && $0.state != .accepted }),
              result["waiting"] as? Bool != true else { return }
        do {
            try save { $0.acknowledge(result) }
            attempted[token] = nil
            if state.replies.contains(where: { $0.id == token && $0.state == .accepted }) {
                for transfer in WCSession.default.outstandingUserInfoTransfers
                    where transfer.userInfo["requestId"] as? String == token { transfer.cancel() }
            }
        } catch { self.error = error.localizedDescription }
    }

    func flush() {
        let session = WCSession.default
        guard session.activationState == .activated else { return }
        let pending = Set(session.outstandingUserInfoTransfers.compactMap { $0.userInfo["requestId"] as? String })
        for row in state.replies where row.state == .waiting && row.profile == state.profile {
            let canRetry = attempted[row.id].map { Date().timeIntervalSince($0) >= 30 } ?? true
            guard canRetry else { continue }
            attempted[row.id] = Date()
            if !pending.contains(row.id) { session.transferUserInfo(row.request) }
            if session.isReachable, activeRequests.insert(row.id).inserted {
                session.sendMessage(row.request) { reply in
                    Task { @MainActor in self.activeRequests.remove(row.id); self.ack(reply) }
                } errorHandler: { _ in Task { @MainActor in self.activeRequests.remove(row.id) } }
            }
        }
    }

    func request(_ message: [String: Any]) async throws -> [String: Any] {
        guard WCSession.default.activationState == .activated, WCSession.default.isReachable else {
            throw MycelError("Connect to your iPhone to refresh this chat.")
        }
        return try await withCheckedThrowingContinuation { continuation in
            WCSession.default.sendMessage(message) { reply in
                if let error = reply["error"] as? String { continuation.resume(throwing: MycelError(error)) }
                else { continuation.resume(returning: reply) }
            } errorHandler: { continuation.resume(throwing: $0) }
        }
    }

    func refresh() async {
        flush()
        guard reachable else { return }
        do { apply(try await request(["action": "recent"])) }
        catch { self.error = error.localizedDescription }
    }
}

@main
struct MycelWatchApp: App {
    @StateObject private var inbox = WatchInbox()
    var body: some Scene {
        WindowGroup {
            NavigationStack {
                List {
                    if inbox.state.chats.isEmpty {
                        Text(inbox.error ?? (inbox.reachable ? "No chats yet" : "Open Mycel on your iPhone."))
                    }
                    if inbox.state.replies.contains(where: { $0.profile != inbox.state.profile && $0.state == .failed }) {
                        NavigationLink("Replies from a previous profile") {
                            List(inbox.state.replies.filter { $0.profile != inbox.state.profile && $0.state == .failed }) { row in
                                Text("Failed · iPhone profile changed")
                                Button("Dismiss") { inbox.dismissFailure(row.id) }
                            }
                        }
                    }
                    ForEach(inbox.state.chats) { chat in
                        NavigationLink {
                            WatchConversation(chat: chat, inbox: inbox)
                        } label: {
                            HStack(spacing: 7) {
                                Portrait(key: chat.portraitKey ?? chat.id, size: 30)
                                VStack(alignment: .leading) {
                                Text(chat.title).font(.headline)
                                if !chat.preview.isEmpty { Text(chat.preview).font(.caption).foregroundStyle(.secondary).lineLimit(1) }
                                }
                            }
                        }
                    }
                }.navigationTitle("Chats").refreshable { await inbox.refresh() }
            }.tint(.primary)
        }
    }
}

private struct WatchConversation: View {
    let chat: WatchChat
    @ObservedObject var inbox: WatchInbox
    @State private var messages: [WatchLine] = []
    @State private var draft = ""
    @State private var status: String?
    @Environment(\.scenePhase) private var phase

    var body: some View {
        List {
            ForEach(messages) { line in
                VStack(alignment: .leading) {
                    if line.mine { Text("You").font(.caption2).foregroundStyle(.secondary) }
                    Text(line.body)
                }
            }
            ForEach(inbox.state.replies.filter { row in
                row.profile == inbox.state.profile && row.chat == chat.id && !messages.contains(where: { $0.id == row.messageID })
            }) { row in
                VStack(alignment: .leading, spacing: 4) {
                    Text(row.body)
                    switch row.state {
                    case .waiting: Text("Waiting for iPhone").font(.caption2).foregroundStyle(.secondary)
                    case .accepted: Text("On iPhone").font(.caption2).foregroundStyle(.secondary)
                    case .failed:
                        Text("Failed").font(.caption2)
                        if let issue = row.detail { Text(issue).font(.caption2).foregroundStyle(.secondary) }
                        Button("Retry") { inbox.retry(row.id) }
                        Button("Dismiss") { inbox.dismissFailure(row.id) }
                    }
                }
            }
            if let status { Text(status).font(.footnote) }
            if chat.canReply && inbox.state.chats.contains(where: { $0.id == chat.id && $0.canReply }) {
                TextField("Reply", text: $draft)
                if !draft.isEmpty {
                    Button("Send") {
                        do {
                            try inbox.enqueue(draft, for: chat.id)
                            draft = ""
                            status = nil
                        } catch { status = error.localizedDescription }
                    }.disabled(draft.utf8.count > 4096 || draft.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty)
                }
            }
        }.navigationTitle(chat.title)
        .onChange(of: inbox.state.profile) { _, _ in messages = []; draft = ""; status = nil }
        .task(id: "\(inbox.reachable)/\(phase == .active)") {
            guard phase == .active else { return }
            while !Task.isCancelled {
                await load()
                do { try await Task.sleep(nanoseconds: 6_000_000_000) } catch { return }
            }
        }
    }
    private func load() async {
        inbox.flush()
        guard inbox.reachable, let account = inbox.state.profile else { return }
        do {
            let result = try await inbox.request(["action": "messages", "id": chat.id, "expectedProfile": account])
            guard result["profile"] as? String == inbox.state.profile else { messages = []; return }
            if let data = result["rows"] as? Data { messages = try JSONDecoder().decode([WatchLine].self, from: data) }
            status = nil
        } catch { status = error.localizedDescription }
    }
}
