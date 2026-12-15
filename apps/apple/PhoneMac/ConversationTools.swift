import SwiftUI

// MARK: - Search in conversation (Paper 1LL-0)

/// Inline search bar at the top of the conversation pane, with match navigation.
/// Choosing a match calls `jump`, which loads the history around it and scrolls there.
struct ConversationSearch: View {
    let chat: Chat
    let jump: (String) -> Void
    let close: () -> Void
    @EnvironmentObject private var model: ChatsModel
    @State private var query = ""
    @State private var hits: [ChatMessage] = []
    @State private var index: Int?
    @State private var pending = false
    @State private var failure: String?
    @State private var showList = true
    @FocusState private var focused: Bool

    private var term: String { query.trimmingCharacters(in: .whitespacesAndNewlines) }

    private var countLabel: String {
        if term.isEmpty { return "" }
        if pending { return "" }
        if hits.isEmpty { return "No matches" }
        if let index { return "\(index + 1) of \(hits.count)" }
        return hits.count == 1 ? "1 result" : "\(hits.count) results"
    }

    var body: some View {
        VStack(spacing: 0) {
            HStack(spacing: Theme.Space.s) {
                HStack(spacing: Theme.Space.s) {
                    Image(systemName: "magnifyingglass").font(.system(size: 13, weight: .medium)).foregroundStyle(Theme.ink3)
                    TextField("Search messages", text: $query)
                        .textFieldStyle(.plain).font(Theme.body).focused($focused)
                        .accessibilityIdentifier("historySearch")
                        .onSubmit { step(older: true) }
                        .onKeyPress(.escape) { close(); return .handled }
                        .onKeyPress(.downArrow) { showList = true; return .ignored }
                    if pending { MycelLoader(scale: .small) }
                    if !query.isEmpty {
                        Button { query = "" } label: { Image(systemName: "xmark.circle.fill").foregroundStyle(Theme.ink3) }
                            .buttonStyle(.plain).accessibilityLabel("Clear search")
                    }
                }
                .padding(.horizontal, Theme.Space.m).frame(height: 32)
                .background(Theme.field, in: RoundedRectangle(cornerRadius: Theme.Radius.field, style: .continuous))

                Text(countLabel).font(Theme.meta).foregroundStyle(Theme.ink2).monospacedDigit()
                    .lineLimit(1).fixedSize()
                Button { step(older: true) } label: { Image(systemName: "chevron.up") }
                    .buttonStyle(QuietIconButtonStyle()).accessibilityLabel("Earlier match")
                    .keyboardShortcut("g", modifiers: [.command, .shift])
                    .disabled(hits.isEmpty || index == 0)
                Button { step(older: false) } label: { Image(systemName: "chevron.down") }
                    .buttonStyle(QuietIconButtonStyle()).accessibilityLabel("Later match")
                    .keyboardShortcut("g", modifiers: .command)
                    .disabled(hits.isEmpty || index == nil || index == hits.count - 1)
                Button("Done", action: close).buttonStyle(.plain).font(Theme.name).foregroundStyle(Theme.accent)
            }
            .padding(.horizontal, Theme.Space.l).padding(.vertical, Theme.Space.s)

            if showList && !hits.isEmpty {
                ScrollView {
                    LazyVStack(alignment: .leading, spacing: 0) {
                        ForEach(Array(hits.enumerated().reversed()), id: \.element.id) { position, message in
                            Button { choose(position) } label: { SearchResultRow(message: message, term: term) }
                                .buttonStyle(.plain).accessibilityIdentifier("historyResult-" + message.id)
                        }
                    }.padding(.horizontal, Theme.Space.l)
                }
                .frame(maxHeight: 230)
            }
            if let failure {
                Text(failure).font(Theme.meta).foregroundStyle(Theme.danger)
                    .frame(maxWidth: .infinity, alignment: .leading)
                    .padding(.horizontal, Theme.Space.l).padding(.bottom, Theme.Space.s)
            }
            Rectangle().fill(Theme.lineSoft).frame(height: 1)
        }
        .background(Theme.surface)
        .onAppear { focused = true }
        .task(id: term) {
            hits = []
            index = nil
            failure = nil
            showList = true
            pending = !term.isEmpty
            guard !term.isEmpty else { return }
            do {
                try await Task.sleep(nanoseconds: 180_000_000)
                let results: [ChatMessage] = try await model.engine.call("search_messages", ["id": chat.id, "query": term])
                try Task.checkCancellation()
                hits = results.sorted { $0.sentAt < $1.sentAt }
                pending = false
            } catch is CancellationError {} catch {
                if !Task.isCancelled { failure = error.localizedDescription; pending = false }
            }
        }
    }

    private func choose(_ position: Int) {
        index = position
        showList = false
        jump(hits[position].id)
    }

    /// Older goes back in time (up); the first step lands on the newest match.
    private func step(older: Bool) {
        guard !hits.isEmpty else { return }
        let next: Int
        if let index { next = older ? max(0, index - 1) : min(hits.count - 1, index + 1) }
        else { next = hits.count - 1 }
        choose(next)
    }
}

private struct SearchResultRow: View {
    let message: ChatMessage
    let term: String
    var body: some View {
        VStack(alignment: .leading, spacing: 3) {
            Text((message.isMine ? "You" : message.authorName) + " · " + MessageTime.long(message.date))
                .font(Theme.meta.weight(.semibold)).foregroundStyle(Theme.ink2)
            Text(highlighted).font(Theme.body).foregroundStyle(Theme.ink).lineLimit(2)
        }
        .frame(maxWidth: .infinity, alignment: .leading)
        .padding(.vertical, Theme.Space.s + 2)
        .overlay(alignment: .bottom) { Rectangle().fill(Theme.lineSoft).frame(height: 1) }
        .contentShape(Rectangle())
    }

    private var highlighted: AttributedString {
        var text = AttributedString(message.text)
        if let range = text.range(of: term, options: [.caseInsensitive, .diacriticInsensitive]) {
            text[range].foregroundColor = Theme.accent
            text[range].font = Theme.body.weight(.semibold)
        }
        return text
    }
}

// MARK: - Message info (Paper 1MT-0, 1O5-0, 4GZ-0)

struct MessageDeliveryInfo: View {
    @Environment(\.outgoingPalette) private var palette
    let message: ChatMessage
    let chat: Chat
    var explainFirst = false
    @EnvironmentObject private var model: ChatsModel
    @Environment(\.dismiss) private var dismiss
    @State private var details: Details?
    @State private var error: String?
    @State private var explaining = false

    private struct Details: Decodable {
        struct Recipient: Decodable {
            let name, delivery: String
            var line: String {
                switch delivery {
                case "local": return "Waiting to send to " + name
                case "sent": return "Not delivered to \(name) yet"
                case "delivered": return "Delivered to " + name
                case "read": return "Read by " + name
                default: return "No receipt from \(name) yet"
                }
            }
        }
        let recipients: [Recipient]
    }

    private var backAction: (() -> Void)? {
        guard explaining && !explainFirst else { return nil }
        return { explaining = false }
    }

    var body: some View {
        PanelSheet(title: explaining ? "Connection details" : "Message info", back: backAction) {
            if explaining {
                ConnectionExplanation(chat: chat)
            } else {
                VStack(alignment: .leading, spacing: Theme.Space.l) {
                    HStack {
                        Spacer(minLength: Theme.Space.xxl)
                        Text(message.text).font(Theme.bubbleText).foregroundStyle(palette.ink).lineLimit(4)
                            .padding(.horizontal, 13).padding(.vertical, 8)
                            .background(palette.fill, in: RoundedRectangle(cornerRadius: Theme.Radius.bubble, style: .continuous))
                    }
                    if message.delivery == "local" {
                        VStack(alignment: .leading, spacing: Theme.Space.s) {
                            Label("Waiting to send", systemImage: "clock").font(Theme.title).foregroundStyle(Theme.ink)
                                .labelStyle(AccentIconLabel())
                            Text("Saved here. Mycel will try again when there’s a route, including through other devices.")
                                .font(Theme.body).foregroundStyle(Theme.ink2).fixedSize(horizontal: false, vertical: true)
                        }
                        PanelRow(icon: "info.circle", title: "Connection details") { explaining = true }
                    } else {
                        VStack(spacing: 0) {
                            InfoRow(title: "Sent", value: MessageTime.short(message.date))
                            if let details {
                                ForEach(Array(details.recipients.enumerated()), id: \.offset) { _, recipient in
                                    InfoRow(title: recipient.line)
                                        .accessibilityIdentifier("receiptRecipient")
                                }
                            } else if error == nil {
                                MycelLoader(scale: .small, label: "Checking delivery").padding(.vertical, Theme.Space.m)
                            }
                        }
                    }
                    if let error { Text(error).font(Theme.meta).foregroundStyle(Theme.danger) }
                }
            }
        }
        .onAppear { if explainFirst { explaining = true } }
        .task(id: model.revision) { await refresh() }
    }

    private func refresh() async {
        guard message.delivery != "local" else { return }
        do {
            let result: Details = try await model.engine.call("message_delivery_details", ["id": message.conversation, "message": message.id])
            try Task.checkCancellation()
            details = result
            error = nil
        } catch is CancellationError {} catch {
            if !Task.isCancelled { self.error = error.localizedDescription }
        }
    }
}

/// Paper 4GZ: why a message is still waiting, in plain words.
private struct ConnectionExplanation: View {
    let chat: Chat
    @EnvironmentObject private var model: ChatsModel
    @State private var network: ChatNetwork?

    private var name: String { chat.direct ? chat.title : "the group" }
    private var reachable: Bool { network?.reaches(chat) == true }

    var body: some View {
        VStack(alignment: .leading, spacing: Theme.Space.l) {
            VStack(alignment: .leading, spacing: Theme.Space.s) {
                Label(reachable ? "Reconnecting" : "No connection yet", systemImage: "clock")
                    .font(Theme.title).foregroundStyle(Theme.ink).labelStyle(AccentIconLabel())
                Text(reachable
                     ? "A route to \(name) is available again. Mycel will retry your message."
                     : "Other devices can carry your encrypted message to \(name), even if you leave. Keep Mycel open for nearby connections.")
                    .font(Theme.body).foregroundStyle(Theme.ink2).fixedSize(horizontal: false, vertical: true)
            }
            Text("Delivered means the recipient’s device confirmed it. That confirmation can take time to get back to you.")
                .mycelType(Theme.Typo.meta).foregroundStyle(Theme.ink2)
            if let network {
                VStack(spacing: 0) {
                    InfoRow(title: "Nearby devices",
                            value: network.nearbyPeers == 0 ? "None in range"
                                : network.nearbyPeers == 1 ? "1 in range" : "\(network.nearbyPeers) in range")
                    InfoRow(title: "Internet", value: network.internetLabel)
                    #if os(macOS)
                    SettingsLink {
                        HStack(spacing: Theme.Space.m) {
                            Image(systemName: "slider.horizontal.3").font(.system(size: 14, weight: .medium))
                                .foregroundStyle(Theme.accent).frame(width: 22)
                            Text("Connection settings").font(Theme.panelRow).foregroundStyle(Theme.ink)
                            Spacer()
                            Disclosure()
                        }.padding(.vertical, 11).padding(.horizontal, Theme.Space.xs).contentShape(Rectangle())
                    }.buttonStyle(.plain)
                    #endif
                }
            } else {
                MycelLoader(scale: .small).frame(maxWidth: .infinity)
            }
        }
        .task(id: model.revision) { network = try? await model.engine.call("network_status") }
    }
}

/// Icon in the accent, text in ink: Paper's "◷ Waiting to send" headings.
struct AccentIconLabel: LabelStyle {
    func makeBody(configuration: Configuration) -> some View {
        HStack(spacing: Theme.Space.s + 2) {
            configuration.icon.foregroundStyle(Theme.accent)
            configuration.title
        }
    }
}

/// The parts of `network_status` the conversation uses: who is reachable and how.
struct ChatNetwork: Decodable {
    struct Peer: Decodable {
        let id: String
        let online: Bool
        let available: [String]?
    }
    let mode: String
    let onlinePeers: [String]
    let nearbyPeers: Int
    let peers: [Peer]

    func reaches(_ chat: Chat) -> Bool {
        chat.members.contains { !$0.isMe && onlinePeers.contains($0.id) }
    }

    /// Plain status for the header: "Online", "Nearby", or nil when unknown or unreachable.
    func presence(of id: String) -> String? {
        if let peer = peers.first(where: { $0.id == id }) {
            if peer.online { return "Online" }
            if peer.available?.isEmpty == false { return "Nearby" }
        }
        return onlinePeers.contains(id) ? "Online" : nil
    }

    var internetLabel: String {
        switch mode {
        case "internet": return onlinePeers.isEmpty ? "Not connected" : "Connected"
        case "lan": return "Off · Nearby only"
        default: return "Unavailable"
        }
    }
}

// MARK: - Forward (Paper 1E7-0)

struct ForwardMessage: View {
    let message: ChatMessage
    @EnvironmentObject private var model: ChatsModel
    @Environment(\.dismiss) private var dismiss
    @State private var chosen: String?
    @State private var filter = ""
    @State private var busy = false
    @State private var error: String?

    private var targets: [Chat] {
        let term = filter.trimmingCharacters(in: .whitespacesAndNewlines)
        return model.chats.filter(\.canReply).filter { term.isEmpty || $0.title.localizedCaseInsensitiveContains(term) }
    }

    var body: some View {
        PanelSheet(title: "Forward message") {
            VStack(alignment: .leading, spacing: Theme.Space.m) {
                QuotePreview(author: message.isMine ? "You" : message.authorName, text: message.text)
                HStack(spacing: Theme.Space.s) {
                    Image(systemName: "magnifyingglass").foregroundStyle(Theme.ink3)
                    TextField("Find a chat", text: $filter).textFieldStyle(.plain)
                }.mycelField()
                ScrollView {
                    LazyVStack(spacing: 0) {
                        ForEach(targets) { chat in
                            Button { chosen = chat.id } label: {
                                HStack(spacing: Theme.Space.m) {
                                    Avatar(key: chat.portraitKey, size: 34)
                                    Text(chat.title).font(Theme.name).foregroundStyle(Theme.ink).lineLimit(1)
                                    Spacer()
                                    SelectionMark(selected: chosen == chat.id)
                                }
                                .padding(.vertical, Theme.Space.s - 2)
                                .overlay(alignment: .bottom) {
                                    Rectangle().fill(Theme.lineSoft).frame(height: 1).padding(.leading, 34 + Theme.Space.m)
                                }
                                .contentShape(Rectangle())
                            }
                            .buttonStyle(.plain)
                            .accessibilityAddTraits(chosen == chat.id ? .isSelected : [])
                        }
                        if targets.isEmpty {
                            Text("No chats match").font(Theme.meta).foregroundStyle(Theme.ink2).padding(.vertical, Theme.Space.l)
                        }
                    }
                }
                .frame(minHeight: 120, maxHeight: 260)
                if let error { Text(error).font(Theme.meta).foregroundStyle(Theme.danger) }
                Button { forward() } label: {
                    if busy { MycelLoader(scale: .small) } else { Text("Forward") }
                }
                .buttonStyle(PrimaryButtonStyle(fullWidth: true))
                .keyboardShortcut(.defaultAction)
                .disabled(chosen == nil || busy)
            }
        }
    }

    private func forward() {
        guard let chosen, model.chats.contains(where: { $0.matches(chosen) && $0.canReply }) else { return }
        busy = true
        Task {
            defer { busy = false }
            do {
                var paths: [String] = []
                for file in message.attachments {
                    if let path = file.localPath { paths.append(path) }
                    else { paths.append(try await model.engine.call("fetch_attachment", ["blob": file.blob])) }
                }
                let _: ChatMessage = try await model.engine.call("send_message", ["id": chosen, "body": message.body, "attachments": paths])
                dismiss()
            } catch { self.error = error.localizedDescription }
        }
    }
}

// MARK: - Delete (Paper 1HG-0)

struct DeleteMessagePanel: View {
    let message: ChatMessage
    let canDeleteForEveryone: Bool
    let deleteForMe: () -> Void
    let deleteForEveryone: () -> Void
    @Environment(\.dismiss) private var dismiss

    var body: some View {
        PanelSheet(title: "Delete message?") {
            VStack(alignment: .leading, spacing: Theme.Space.l) {
                QuotePreview(author: message.isMine ? "You" : message.authorName, text: message.text)
                Text(canDeleteForEveryone
                     ? "Deleting for everyone removes the message as their devices sync. Saved copies can remain."
                     : "This removes the message from this device. You can undo it for a moment afterwards.")
                    .font(Theme.body).foregroundStyle(Theme.ink2).fixedSize(horizontal: false, vertical: true)
                VStack(spacing: Theme.Space.s) {
                    Button("Delete for me") { dismiss(); deleteForMe() }
                        .buttonStyle(DangerButtonStyle(fullWidth: true)).keyboardShortcut(.defaultAction)
                    if canDeleteForEveryone {
                        Button("Delete for everyone") { dismiss(); deleteForEveryone() }
                            .buttonStyle(SecondaryButtonStyle(fullWidth: true, destructive: true))
                    }
                    Button("Cancel") { dismiss() }.buttonStyle(SecondaryButtonStyle(fullWidth: true))
                }.padding(.top, Theme.Space.s)
            }
        }
    }
}

// MARK: - Shared formatting

enum MessageTime {
    /// "9:41"
    static func short(_ date: Date) -> String { date.formatted(date: .omitted, time: .shortened) }

    /// "Today, 9:32", "Yesterday, 18:24", "Tuesday, 18:24", "12 Nov, 9:32"
    static func long(_ date: Date) -> String {
        let calendar = Calendar.current
        let time = short(date)
        if calendar.isDateInToday(date) { return String(localized: "Today") + ", " + time }
        if calendar.isDateInYesterday(date) { return String(localized: "Yesterday") + ", " + time }
        if let days = calendar.dateComponents([.day], from: calendar.startOfDay(for: date),
                                              to: calendar.startOfDay(for: Date())).day, days < 7 {
            return date.formatted(.dateTime.weekday(.wide)) + ", " + time
        }
        if calendar.isDate(date, equalTo: Date(), toGranularity: .year) {
            return date.formatted(.dateTime.day().month(.abbreviated)) + ", " + time
        }
        return date.formatted(.dateTime.day().month(.abbreviated).year()) + ", " + time
    }
}
