import SwiftUI
import WatchConnectivity
import WatchKit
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
                WKInterfaceDevice.current().play(.success)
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
    // Mirrored alerts get Reply and Mark as Read on the wrist.
    init() { WatchAlerts.shared.start() }
    var body: some Scene {
        WindowGroup {
            NavigationStack {
                List {
                    if inbox.state.chats.isEmpty {
                        Text(inbox.error ?? (inbox.reachable ? String(localized: "No chats yet") : String(localized: "Open Mycel on your iPhone.")))
                            .watchType(.preview).foregroundStyle(WatchTheme.ink2)
                    }
                    if inbox.state.replies.contains(where: { $0.profile != inbox.state.profile && $0.state == .failed }) {
                        NavigationLink {
                            List(inbox.state.replies.filter { $0.profile != inbox.state.profile && $0.state == .failed }) { row in
                                VStack(alignment: .leading, spacing: 2) {
                                    Text(row.body).watchType(.body).lineLimit(2)
                                    Text("Not sent · Your iPhone profile changed").watchType(.meta).foregroundStyle(WatchTheme.ink2)
                                }
                                Button("Dismiss") { inbox.dismissFailure(row.id) }
                            }
                        } label: {
                            Text("Replies from a previous profile").watchType(.preview)
                        }
                    }
                    ForEach(inbox.state.chats) { chat in
                        NavigationLink {
                            WatchConversation(chat: chat, inbox: inbox)
                        } label: {
                            WatchChatRow(chat: chat)
                        }
                        .listRowBackground(RoundedRectangle(cornerRadius: 14, style: .continuous).fill(WatchTheme.platter))
                    }
                }
                .navigationTitle("Chats")
                .refreshable { await inbox.refresh() }
            }
        }
    }
}

/// Keep the timestamp next to the name only when both fit at the selected
/// text size. Give the name and preview their full width on smaller watches.
private struct WatchChatRow: View {
    let chat: WatchChat

    var body: some View {
        HStack(spacing: 8) {
            ToneAvatar(key: chat.portraitKey ?? chat.id, name: chat.title, size: 28)
            ViewThatFits(in: .horizontal) {
                VStack(alignment: .leading, spacing: 0) {
                    HStack(alignment: .firstTextBaseline, spacing: 4) {
                        title.lineLimit(1).fixedSize()
                        Spacer(minLength: 2)
                        timestamp
                    }
                    HStack(spacing: 4) {
                        preview.frame(minWidth: 0, idealWidth: 0, maxWidth: .infinity, alignment: .leading)
                        badge
                    }
                }
                VStack(alignment: .leading, spacing: 2) {
                    title.lineLimit(2).fixedSize(horizontal: false, vertical: true)
                    preview
                    ViewThatFits(in: .horizontal) {
                        HStack(spacing: 4) {
                            timestamp
                            Spacer(minLength: 0)
                            badge
                        }
                        VStack(alignment: .leading, spacing: 2) {
                            timestamp
                            badge
                        }
                    }
                }
            }
        }
        .padding(.vertical, 4)
        .accessibilityElement(children: .ignore)
        .accessibilityLabel(Text(chat.title))
        .accessibilityValue(Text(accessibilityValue))
    }

    private var title: some View {
        Text(chat.title).watchType(.name).foregroundStyle(WatchTheme.ink)
    }

    @ViewBuilder private var timestamp: some View {
        if let date = chat.lastDate {
            Text(Self.timestamp(date))
                .watchType(chat.unread > 0 ? .sender : .meta).monospacedDigit()
                .foregroundStyle(chat.unread > 0 ? WatchTheme.ink : WatchTheme.ink2)
                .lineLimit(1)
        }
    }

    @ViewBuilder private var preview: some View {
        if !chat.preview.isEmpty {
            Text(chat.preview).watchType(.preview)
                .foregroundStyle(chat.unread > 0 ? WatchTheme.ink2Strong : WatchTheme.ink2).lineLimit(1)
        }
    }

    @ViewBuilder private var badge: some View {
        if chat.unread > 0 {
            Text(chat.unread > 99 ? "99+" : "\(chat.unread)").watchType(.badge)
                .foregroundStyle(WatchTheme.badgeInk)
                .padding(.horizontal, 5).frame(minWidth: 18, minHeight: 18)
                .background(WatchTheme.badge, in: Capsule())
        }
    }

    private var accessibilityValue: String {
        var parts: [String] = []
        if chat.unread > 0 { parts.append(String(localized: "\(chat.unread) unread")) }
        if !chat.preview.isEmpty { parts.append(chat.preview) }
        if let date = chat.lastDate { parts.append(Self.timestamp(date)) }
        return parts.joined(separator: ", ")
    }

    /// Time today, "Yesterday", the weekday this week, otherwise a short date.
    static func timestamp(_ date: Date) -> String {
        let calendar = Calendar.current
        if calendar.isDateInToday(date) { return date.formatted(date: .omitted, time: .shortened) }
        if calendar.isDateInYesterday(date) { return String(localized: "Yesterday") }
        if let days = calendar.dateComponents([.day], from: date, to: .now).day, days < 7 {
            return date.formatted(.dateTime.weekday(.abbreviated))
        }
        return date.formatted(.dateTime.day().month(.abbreviated))
    }
}

private struct WatchConversation: View {
    let chat: WatchChat
    @ObservedObject var inbox: WatchInbox
    @State private var messages: [WatchLine] = []
    @State private var status: String?
    @State private var replying = false
    @Environment(\.scenePhase) private var phase

    private var canReply: Bool { chat.canReply && inbox.state.chats.contains(where: { $0.id == chat.id && $0.canReply }) }
    private var pending: [WatchReply] {
        inbox.state.replies.filter { row in
            row.profile == inbox.state.profile && row.chat == chat.id && !messages.contains(where: { $0.id == row.messageID })
        }
    }
    /// The list row for this chat, which the iPhone refreshes when a message arrives.
    private var latest: String {
        let row = inbox.state.chats.first { $0.id == chat.id }
        return "\(row?.lastSentAt ?? 0)/\(row?.unread ?? 0)"
    }

    var body: some View {
        ScrollView {
            LazyVStack(alignment: .leading, spacing: 2) {
                ForEach(Array(messages.enumerated()), id: \.element.id) { index, line in
                    let previous = index > 0 ? messages[index - 1] : nil
                    if chat.group, !line.mine, previous?.author != line.author || previous?.mine == true,
                       let name = line.authorName, !name.isEmpty {
                        Text(name).watchType(.sender).foregroundStyle(WatchTheme.senderInk(for: line.author ?? name))
                            .lineLimit(1).padding(.leading, 11).padding(.top, 6)
                    }
                    WatchBubble(text: line.body, mine: line.mine)
                        .padding(.top, previous.map { $0.mine != line.mine ? 8 : 0 } ?? 0)
                        .accessibilityElement(children: .ignore)
                        .accessibilityLabel(Text(line.mine ? String(localized: "You") : (line.authorName ?? chat.title)))
                        .accessibilityValue(Text(line.body))
                    if line.mine, line.id == messages.last(where: \.mine)?.id, pending.isEmpty, let state = Self.status(line) {
                        Text(state).watchType(.meta).foregroundStyle(WatchTheme.ink2)
                            .frame(maxWidth: .infinity, alignment: .trailing).padding(.horizontal, 4)
                    }
                }
                ForEach(pending) { row in
                    WatchBubble(text: row.body, mine: true).padding(.top, 8)
                    switch row.state {
                    case .waiting:
                        Label("Waiting", systemImage: "clock").watchType(.meta).foregroundStyle(WatchTheme.ink2)
                            .frame(maxWidth: .infinity, alignment: .trailing)
                    case .accepted:
                        Text("Sent").watchType(.meta).foregroundStyle(WatchTheme.ink2)
                            .frame(maxWidth: .infinity, alignment: .trailing)
                    case .failed:
                        VStack(alignment: .trailing, spacing: 4) {
                            Label("Not sent", systemImage: "exclamationmark.circle").watchType(.meta)
                                .foregroundStyle(WatchTheme.danger)
                            if let issue = row.detail { Text(issue).watchType(.meta).foregroundStyle(WatchTheme.ink2) }
                            Button("Retry") { inbox.retry(row.id) }
                            Button("Dismiss") { inbox.dismissFailure(row.id) }
                        }
                        .frame(maxWidth: .infinity, alignment: .trailing)
                    }
                }
                if let status {
                    Text(status).watchType(.meta).foregroundStyle(WatchTheme.ink2).padding(.top, 6)
                }
            }
            .padding(.horizontal, 2)
            // The native bar reserves less height than the 40 pt Reply capsule.
            // Keep delivery status and retry controls above its top edge.
            .padding(.bottom, canReply ? 10 : 0)
        }
        .defaultScrollAnchor(.bottom)
        .navigationTitle(chat.title)
        .toolbar {
            if canReply {
                ToolbarItem(placement: .bottomBar) {
                    Button { replying = true } label: {
                        Label("Reply", systemImage: "arrowshape.turn.up.backward")
                            .watchType(.name).foregroundStyle(WatchTheme.mineInk)
                            .padding(.horizontal, 16).frame(minHeight: 40)
                            .background(WatchTheme.mineGradient, in: Capsule())
                    }
                    .buttonStyle(.plain)
                    .frame(maxWidth: .infinity, alignment: .trailing)
                }
            }
        }
        .sheet(isPresented: $replying) {
            WatchReplySheet(chat: chat) { text in
                do {
                    try inbox.enqueue(text, for: chat.id)
                    status = nil
                    replying = false
                } catch { status = error.localizedDescription; replying = false }
            }
        }
        .onChange(of: inbox.state.profile) { _, _ in messages = []; status = nil }
        // Load when the chat opens, whenever the iPhone pushes a newer list (a new message
        // or a read), and otherwise every 30 s while the Watch shows it.
        .task(id: "\(inbox.reachable)/\(phase == .active)/\(latest)") {
            guard phase == .active else { return }
            while !Task.isCancelled {
                await load()
                do { try await Task.sleep(nanoseconds: 30_000_000_000) } catch { return }
            }
        }
    }

    /// Under your last message: "Read 09:41", "Delivered", "Sent" or "Waiting".
    private static func status(_ line: WatchLine) -> String? {
        let time = line.date?.formatted(date: .omitted, time: .shortened)
        switch line.delivery {
        case "read": return time.map { String(localized: "Read \($0)") } ?? String(localized: "Read")
        case "delivered": return String(localized: "Delivered")
        case "sent": return String(localized: "Sent")
        case "local": return String(localized: "Waiting")
        default: return nil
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

/// One bubble: yours on the mine gradient with white text, trailing; theirs on the dark
/// `theirs` with its ink, leading.
private struct WatchBubble: View {
    let text: String
    let mine: Bool
    var body: some View {
        Text(text).watchType(.body)
            .foregroundStyle(mine ? WatchTheme.mineInk : WatchTheme.theirsInk)
            .padding(.horizontal, 11).padding(.vertical, 7)
            .background {
                let shape = RoundedRectangle(cornerRadius: 16, style: .continuous)
                if mine { shape.fill(WatchTheme.mineGradient) } else { shape.fill(WatchTheme.theirs) }
            }
            .frame(maxWidth: .infinity, alignment: mine ? .trailing : .leading)
            .padding(mine ? .leading : .trailing, 24)
    }
}

/// Reply: dictation, Scribble or the keyboard through the system text input, and preset
/// replies that send in one tap.
private struct WatchReplySheet: View {
    let chat: WatchChat
    let send: (String) -> Void
    @State private var draft = ""

    private static let presets: [String] = [
        String(localized: "OK"), String(localized: "On my way"), String(localized: "Can’t talk now"), "👍",
    ]

    var body: some View {
        List {
            TextFieldLink(prompt: Text("Reply")) {
                Label("Write a reply", systemImage: "mic")
                    .watchType(.body).foregroundStyle(WatchTheme.ink)
            } onSubmit: { text in
                let trimmed = text.trimmingCharacters(in: .whitespacesAndNewlines)
                if !trimmed.isEmpty { send(trimmed) }
            }
            ForEach(Self.presets, id: \.self) { preset in
                Button { send(preset) } label: {
                    Text(preset).watchType(.body).foregroundStyle(WatchTheme.ink)
                }
                .listRowBackground(RoundedRectangle(cornerRadius: 14, style: .continuous).fill(WatchTheme.platter))
            }
        }
        .navigationTitle(Text("To \(chat.title)"))
    }
}
