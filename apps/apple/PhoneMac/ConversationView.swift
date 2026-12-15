import SwiftUI
import UniformTypeIdentifiers
import PhotosUI
import AVFoundation

/// The conversation pane, after the host's ChatView: its own header (avatar, name, presence
/// and flat icon buttons), inline search, the thread, the typing line, and the composer or
/// the message request bar. On Mac, details open as a column beside it; on iPhone, as a sheet.
struct ConversationView: View {
    let chat: Chat
    @EnvironmentObject private var model: ChatsModel
    @Environment(\.scenePhase) private var phase
    #if os(iOS)
    @Environment(\.horizontalSizeClass) private var sizeClass
    @Environment(\.chatSidebar) private var sidebar
    #endif

    // Timeline
    @State private var messages: [ChatMessage] = []
    @State private var extras: [String: AttachmentExtra] = [:]
    /// Author ids by message id (avatar tones, grouping).
    @State private var authors: [String: String] = [:]
    @State private var loadingOlder = false
    @State private var hasEarlier = false
    @State private var pageCount = 60
    @State private var measureFirstPage = false
    @State private var status: String?
    @State private var focusMessage: String?
    @State private var scrolledFocus: String?
    @State private var highlighted: String?
    @ObservedObject private var presenceStore = PresenceStore.shared
    @State private var dismissedCalls: Set<String> = []

    // Composer
    @State private var draft = ""
    @State private var readyDraft = false
    @State private var savedDraft = ""
    @State private var sending = false
    @State private var uploadPath: String?
    @State private var reply: ChatMessage?
    @State private var editing: ChatMessage?

    // Adding attachments
    @State private var choosingFile = false
    @State private var pickingMedia = false
    @State private var chosenMedia: PhotosPickerItem?
    @State private var importingMedia = false
    @State private var recording = false
    @State private var review: StagedFile?
    @State private var stagedURL: URL?
    #if os(iOS)
    @State private var camera = false
    #endif

    // Panels and sheets
    @State private var forwarding: ChatMessage?
    @State private var inspecting: InfoRequest?
    @State private var deleting: ChatMessage?
    @State private var undoDelete: String?
    @State private var searching = false
    @Environment(\.accessibilityReduceTransparency) private var reduceTransparency
    #if os(macOS)
    @Environment(\.macSidebarHidden) private var sidebarHidden
    @State private var columnWidth: CGFloat = 0
    @State private var inspectorLimit: CGFloat = 400
    @State private var infoSheet = false
    private var compactActions: Bool { columnWidth < 520 }
    #else
    private var compactActions: Bool { false }
    #endif
    #if DEBUG
    @State private var showDetails = DebugHooks.openDetails
    #else
    @State private var showDetails = false
    #endif
    @State private var sharing = false
    @State private var sharingCode: String?

    private struct HistoryWindow: Decodable {
        let messages: [LoadedMessage]
        let hasEarlier: Bool
        let hasLater: Bool
    }

    private struct InfoRequest: Identifiable {
        let message: ChatMessage
        let explain: Bool
        var id: String { message.id }
    }

    private struct StagedFile: Identifiable {
        let id = UUID()
        let url: URL
        let isPhoto: Bool
    }

    private var inCall: Bool { model.calls.contains { $0.state != "ended" } }

    private var canSend: Bool {
        let text = draft.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !sending, !importingMedia, !text.isEmpty else { return false }
        if let editing { return draft != editing.body }
        return true
    }

    private var readingThread: Bool {
        var reading = phase == .active && forwarding == nil && inspecting == nil && deleting == nil && review == nil
            && !model.showCompose && !model.profileVisible && !choosingFile && !pickingMedia
        #if os(iOS)
        reading = reading && !showDetails && !sharing
        #else
        reading = reading && !infoSheet
        #endif
        return reading
    }

    private var someoneTyping: Bool { model.typing.keys.contains { chat.matches($0) } }

    private func abilities(for message: ChatMessage) -> MessageAbilities {
        let copyOnly = chat.linkedCopy == true || message.linkedCopy == true
        return MessageAbilities(canReply: chat.canReply && !copyOnly, canForward: !chat.request && !copyOnly,
                                allowFiles: !chat.request && !copyOnly, showsDelivery: !chat.isSelfChat && !copyOnly,
                                myID: model.profile?.id, copyOnly: copyOnly)
    }

    private var peer: Chat.Member? { chat.members.first { !$0.isMe && $0.role != "keeper" } }

    /// "Online" or "Nearby" for the other person in a direct conversation, else nil. Read from
    /// the shell's PresenceStore, so the header agrees with the list.
    private var presence: String? {
        guard chat.direct, chat.active, !chat.request else { return nil }
        return presenceStore.presence(for: chat)?.label
    }

    // MARK: Body

    var body: some View {
        chatColumn
        #if os(macOS)
        .ignoresSafeArea(.container, edges: .top)
        .navigationTitle(chat.title)
        .background { searchShortcut }
        .onGeometryChange(for: CGFloat.self) { $0.size.width } action: { width in
            columnWidth = width
            // Leave at least 420 points for the chat plus 280 for the inspector.
            if !showDetails { inspectorLimit = min(400, max(280, width - 420)) }
            if width > 0, width < 420, showDetails {
                showDetails = false
                infoSheet = true
            }
        }
        .sheet(isPresented: $infoSheet) {
            ConversationDetails(original: chat, onSearch: openSearchFromDetails, onClose: { infoSheet = false },
                                presentedAsSheet: true)
                .frame(width: 360, height: 480)
        }
        .inspector(isPresented: $showDetails) {
            ConversationDetails(original: chat, onSearch: openSearchFromDetails, onClose: { showDetails = false })
                .inspectorColumnWidth(min: 280, ideal: min(320, inspectorLimit), max: inspectorLimit)
        }
        #endif
        .background(Theme.ground)
        .animation(.mycelEnter, value: showDetails)
        .animation(.mycelEnter, value: searching)
        .animation(.mycelEnter, value: undoDelete)
        .onAppear {
            draft = model.preferences.get(chat).draft
            readyDraft = true
        }
        .onChange(of: readingThread, initial: true) { _, reading in
            if reading {
                model.visibleChat = chat.stableID
                try? model.alerts.withdraw(thread: chat.stableID)
            } else if model.visibleChat == chat.stableID { model.visibleChat = nil }
        }
        .onDisappear { if model.visibleChat == chat.stableID { model.visibleChat = nil } }
        .onChange(of: draft) { _, new in
            guard readyDraft, editing == nil, new != model.preferences.get(chat).draft else { return }
            model.update(chat) { $0.draft = new }
            if !new.isEmpty { model.announceTyping(chat) }
        }
        .task(id: undoDelete) {
            guard undoDelete != nil else { return }
            #if DEBUG
            if DebugHooks.toast { return }
            #endif
            try? await Task.sleep(nanoseconds: 8_000_000_000)
            if !Task.isCancelled { undoDelete = nil }
        }
        .task(id: chat.stableID) {
            guard chat.linkedCopy != true, chat.direct, !chat.isSelfChat else { return }
            await presenceStore.watch(model)
        }
        .dropDestination(for: URL.self) { urls, _ in
            guard chat.canReply, editing == nil, let url = urls.first(where: \.isFileURL) else { return false }
            stage(StagedFile(url: url, isPhoto: false))
            return true
        }
        .modifier(ConversationSheets(view: self))
        .modifier(ChatColorModifier(choice: model.preferences.get(chat).messageColor))
        #if os(macOS)
        .onExitCommand { _ = escape() }
        #else
        .toolbar(.hidden, for: .navigationBar)
        .modifier(ConversationInfoPresentation(presented: $showDetails) {
            ConversationDetails(original: chat, onSearch: openSearchFromDetails, onClose: { showDetails = false })
                .environmentObject(model)
        })
        #endif
    }

    // Let messages scroll behind the header. Reserve its height inside the
    // scroll view so the first message, history button and scroll indicator
    // can still move completely clear of the controls.
    private var fadesUnderHeader: Bool {
        #if os(macOS)
        if model.currentCall != nil { return false }
        #endif
        return !searching && !reduceTransparency
    }

    private var chatColumn: some View {
        VStack(spacing: 0) {
            #if os(macOS)
            if let call = model.currentCall { CallControls(call: call) }
            #endif
            if searching {
                ConversationSearch(chat: chat, jump: { jump(to: $0) }, close: closeSearch)
                    .transition(.mycelSlide(.top))
            }
            timeline
            if !chat.request { typingLine }
            bottom
        }
        .padding(.top, fadesUnderHeader ? 0 : Theme.chatHeaderHeight)
        .frame(maxWidth: .infinity)
        #if os(iOS)
        // The scroll view can draw into the system's safe area. Keep the
        // underlap inside our header so status icons always stay legible.
        .clipped()
        #endif
        .overlay(alignment: .top) {
            header.background(alignment: .top) {
                if fadesUnderHeader {
                    // Mask the material alone. Text, controls and hit targets
                    // stay sharp, and the fade never intercepts a scroll.
                    Rectangle()
                        .fill(.regularMaterial)
                        .overlay(Theme.ground.opacity(0.48))
                        .frame(height: Theme.chatHeaderHeight + Theme.Space.m)
                        .mask(LinearGradient(stops: [
                            .init(color: .black, location: 0),
                            .init(color: .black, location: 0.55),
                            .init(color: .black.opacity(0.86), location: 0.68),
                            .init(color: .black.opacity(0.24), location: 0.88),
                            .init(color: .clear, location: 1)
                        ], startPoint: .top, endPoint: .bottom))
                        .allowsHitTesting(false)
                        .accessibilityHidden(true)
                } else {
                    Theme.ground
                }
            }
        }
    }

    // MARK: Header (DESIGN.md §7.7)

    private var identity: some View {
        HStack(spacing: pd(Theme.Space.m, 10)) {
            ConversationAvatar(chat: chat, size: Theme.Size.avatarHeader, presence: nil)
            VStack(alignment: .leading, spacing: 0) {
                Text(chat.title).mycelType(Theme.Typo.title).foregroundStyle(Theme.ink).lineLimit(1)
                if let subtitle {
                    HStack(spacing: 4) {
                        if let dot = subtitle.dot {
                            Circle().fill(dot).frame(width: 8, height: 8)
                                #if os(macOS)
                                .overlay { if dot == Theme.nearby { Circle().fill(Theme.ground).frame(width: 3, height: 3) } }
                                #endif
                        }
                        Text(subtitle.text).mycelType(Theme.Typo.meta).foregroundStyle(Theme.ink2).lineLimit(1)
                    }
                }
            }
            #if os(iOS)
            Spacer(minLength: 0)
            #endif
        }
        .contentShape(Rectangle())
        .accessibilityElement(children: .combine)
    }

    @ViewBuilder private var identityButton: some View {
        Button { toggleDetails() } label: { identity }
            .buttonStyle(.plain)
            .accessibilityHint("Shows chat info")
            #if os(iOS)
            .accessibilityIdentifier("chatActions")
            #endif
    }

    @ViewBuilder private var callButtons: some View {
        if chat.canCall {
            Button { model.startCall(chat) } label: {
                Label(chat.direct ? "Voice call \(chat.title)" : "Call everyone in \(chat.title)", systemImage: "phone")
            }
            #if os(iOS)
            .buttonStyle(TouchChatActionStyle(active: callingHere))
            #endif
            .accessibilityIdentifier("voiceCall")
            .disabled(inCall)
            .help(inCall ? (callingHere ? "In a call" : "You’re already in a call") : chat.direct ? "Voice call" : "Call the group")
            Button { model.startCall(chat, video: true) } label: {
                Label(chat.direct ? "Video call \(chat.title)" : "Video call everyone in \(chat.title)", systemImage: "video")
            }
            #if os(iOS)
            .buttonStyle(TouchChatActionStyle(active: callingHere))
            #endif
            .accessibilityIdentifier("videoCall")
            .disabled(inCall)
            .help(inCall ? (callingHere ? "In a call" : "You’re already in a call") : "Video call")
        }
    }

    #if os(macOS)
    private var header: some View {
        HStack(spacing: 10) {
            identityButton
            Spacer(minLength: 0)
            MacToolbarGroup {
                callButtons
                Button { toggleDetails() } label: {
                    Label("Chat info", systemImage: "sidebar.trailing")
                }
                .buttonStyle(MacToolbarButtonStyle(selected: showDetails))
                .keyboardShortcut("i", modifiers: [.command, .option])
                .help("Chat info")
                .accessibilityIdentifier("chatActions")
                .accessibilityAddTraits(showDetails ? .isSelected : [])
            }
        }
        .padding(.leading, sidebarHidden ? 184 : Theme.Space.l)
        .padding(.trailing, Theme.Space.m)
        .frame(height: Theme.chatHeaderHeight)
    }
    #else
    private var header: some View {
        HStack(spacing: Theme.Space.s) {
            if let sidebar {
                if sidebar.wrappedValue == .detailOnly {
                    ChatSidebarButton { showDetails = false }
                }
                identityButton
                HStack(spacing: 0) {
                    callButtons
                    Button { toggleDetails() } label: { Label("Chat info", systemImage: "sidebar.trailing") }
                        .buttonStyle(TouchChatActionStyle(active: showDetails))
                        .accessibilityIdentifier("chatInspector")
                        .accessibilityAddTraits(showDetails ? .isSelected : [])
                        .keyboardShortcut("i", modifiers: [.option, .command])
                }
                .padding(.horizontal, 4)
                .background(Theme.surface, in: Capsule())
                .overlay(Capsule().strokeBorder(Theme.line))
            } else {
                Button { model.selection = nil } label: {
                    Label("Back to chats", systemImage: "chevron.left").font(.system(size: 20, weight: .semibold))
                }
                .buttonStyle(QuietIconButtonStyle(side: 40, tint: Theme.ink))
                .accessibilityIdentifier("BackButton")
                identityButton
                HStack(spacing: Theme.Space.s) { callButtons }
            }
            searchShortcut
        }
        .padding(.leading, sidebar == nil ? Theme.Space.xs : 20)
        .padding(.trailing, sidebar == nil ? Theme.Space.m : Theme.Space.l)
        .frame(height: Theme.chatHeaderHeight)
    }
    #endif

    private var searchShortcut: some View {
        Button { searching ? closeSearch() : (searching = true) } label: { EmptyView() }
            .keyboardShortcut("f").frame(width: 0, height: 0).opacity(0).accessibilityHidden(true)
    }

    private var callingHere: Bool { model.calls.contains { $0.state != "ended" && chat.matches($0.conversation) } }

    private struct Subtitle { let text: LocalizedStringKey; var dot: Color? = nil }

    /// The status under the name: "Nearby" (ochre dot), "Online" (sea-glass dot), "4 people".
    private var subtitle: Subtitle? {
        let people = chat.members.filter { $0.role != "keeper" }.count
        if chat.linkedCopy == true {
            return .init(text: chat.canSendText ? "Text via your linked device" : "Read-only linked history")
        }
        if !chat.active { return .init(text: "You’re no longer a member") }
        if chat.request { return .init(text: "Message request") }
        if chat.isSelfChat { return .init(text: "Private notes") }
        if someoneTyping { return .init(text: "Typing…") }
        if chat.direct {
            guard let peer else { return nil }
            if !model.friends.contains(where: { $0.id == peer.id }) { return .init(text: "Not in your contacts") }
            switch presenceStore.presence(for: chat) {
            case .nearby: return .init(text: "Nearby", dot: Theme.nearby)
            case .online: return .init(text: "Online", dot: Theme.online)
            case nil: return presenceStore.loaded ? .init(text: "No live connection") : nil
            }
        }
        return .init(text: people == 1 ? "1 person" : "\(people) people")
    }

    /// The other person's first name when there is no live connection (SCREENS.md §4).
    private var unreachableName: String? {
        guard chat.linkedCopy != true, chat.direct, chat.active, presenceStore.loaded, let peer,
              model.friends.contains(where: { $0.id == peer.id }),
              presenceStore.presence(for: chat) == nil else { return nil }
        return peer.name.split(separator: " ").first.map(String.init) ?? peer.name
    }

    private func toggleDetails() {
        #if os(macOS)
        if !showDetails && columnWidth < 701 { infoSheet = true; return }
        #endif
        showDetails.toggle()
    }

    /// Escape with nothing else to cancel: close search, then the details column.
    private func escape() -> Bool {
        if searching { closeSearch(); return true }
        #if os(macOS)
        if showDetails { showDetails = false; return true }
        #endif
        return false
    }

    // MARK: Timeline (host MessageList)

    // Split views need a measured first page for short threads. On compact
    // screens the same page can overflow, so keep the lazy bottom anchor.
    @ViewBuilder
    private func timelineStack<Rows: View>(@ViewBuilder rows: () -> Rows) -> some View {
        if measureFirstPage {
            VStack(spacing: 0, content: rows)
        } else {
            LazyVStack(spacing: 0, content: rows)
        }
    }

    private var timeline: some View {
        ScrollViewReader { scroller in
            ScrollView {
                timelineStack {
                    if hasEarlier {
                        Button {
                            measureFirstPage = false
                            pageCount += 60
                        } label: {
                            if loadingOlder { MycelLoader(scale: .small) } else { Text("Show earlier messages") }
                        }
                        .buttonStyle(PillButtonStyle(kind: .quiet))
                        .disabled(loadingOlder)
                        .padding(.top, 4).padding(.bottom, Theme.Space.l)
                    } else if loadedOnce && chat.linkedCopy != true {
                        OriginNote(chat: chat)
                    }
                    ForEach(Array(messages.enumerated()), id: \.element.id) { index, message in
                        let previous = index > 0 ? messages[index - 1] : nil
                        let next = index + 1 < messages.count ? messages[index + 1] : nil
                        if previous.map({ !Calendar.current.isDate($0.date, inSameDayAs: message.date) }) ?? true {
                            DaySeparator(date: message.date)
                        }
                        MessageRow(message: message, chat: chat,
                                   authorID: authors[message.id],
                                   quoted: message.replyTo.flatMap { id in messages.first { $0.id == id } },
                                   extras: extras,
                                   joinsAbove: sameRun(previous, message),
                                   joinsBelow: sameRun(message, next),
                                   highlighted: highlighted == message.id,
                                   editingThis: editing?.id == message.id,
                                   abilities: abilities(for: message), handlers: handlers, compactActions: compactActions)
                            .id(message.id)
                    }
                    ForEach(missedCalls) { call in
                        MissedCallRow(call: call, callBack: chat.canCall && !inCall ? { model.startCall(chat) } : nil) {
                            dismissedCalls.insert(call.id)
                        }
                    }
                    Color.clear.frame(height: 1).id(Self.bottomID)
                }
                .padding(.horizontal, Self.threadInset).padding(.top, Self.threadTop).padding(.bottom, Theme.Space.s)
                .frame(maxWidth: Theme.threadWidth)
                .frame(maxWidth: .infinity)
            }
            .coordinateSpace(name: ChatColumn.space)
            .defaultScrollAnchor(.bottom)
            .contentMargins(.top, fadesUnderHeader ? Theme.chatHeaderHeight : 0)
            .modifier(NoTopScrollEdge())
            .background(Self.threadGround)
            .safeAreaInset(edge: .bottom, alignment: .trailing, spacing: 0) {
                if focusMessage != nil {
                    Button { returnToLatest() } label: {
                        Image(systemName: "chevron.down").font(.system(size: 16, weight: .medium)).foregroundStyle(Theme.ink)
                            .frame(width: 40, height: 40)
                            .background(Theme.raised, in: Circle())
                            .popShadow(Circle())
                    }
                    .buttonStyle(.plain)
                    .accessibilityLabel("Back to latest messages")
                    .help("Jump to latest message")
                    .padding(.trailing, Theme.Space.l).padding(.bottom, Theme.Space.m)
                }
            }
            .safeAreaInset(edge: .bottom, spacing: 0) {
                if let id = undoDelete {
                    UndoToast(message: "Message deleted") {
                        mutate("restore_message_local", id: id) { undoDelete = nil }
                    }
                    .padding(.horizontal, Theme.Space.m).padding(.bottom, Theme.Space.m)
                    .transition(.mycelSlide(.bottom))
                }
            }
            .overlay {
                if messages.isEmpty && loadedOnce && !chat.request {
                    // DESIGN.md §7.13: every empty state but first-run Chats uses a 28 glyph.
                    if chat.isSelfChat {
                        EmptyState(symbol: "bookmark", title: "Message yourself",
                                   message: "Save notes, links and files here.")
                    } else {
                        EmptyState(symbol: "bubble.left", title: chat.active ? "No messages yet" : "No messages",
                                   message: chat.active ? "Say hello. Your first message starts the chat." : nil)
                    }
                } else if messages.isEmpty && !loadedOnce {
                    MycelLoader(label: "Loading messages")
                }
            }
            .task(id: "\(model.revision)/\(pageCount)/\(focusMessage ?? "")/\(readingThread)") {
                await load(scroller)
            }
            .onChange(of: someoneTyping) { _, typing in
                if typing && focusMessage == nil { withAnimation { scroller.scrollTo(Self.bottomID, anchor: .bottom) } }
            }
        }
    }

    #if os(macOS)
    private static let threadInset: CGFloat = 20
    #else
    private static let threadInset: CGFloat = 12
    #endif
    private static let threadTop: CGFloat = 4
    /// The chat ground is bg on every platform (DESIGN.md §7.3).
    private static let threadGround = Theme.ground

    /// "Sam is typing" under the thread. Mac keeps the line's height so nothing jumps.
    @ViewBuilder private var typingLine: some View {
        let who: String? = someoneTyping ? (chat.direct ? (peer?.name.split(separator: " ").first.map(String.init) ?? "Someone") : "Someone") : nil
        #if os(macOS)
        TypingLine(who: who)
            .padding(.horizontal, 24)
            .frame(maxWidth: Theme.threadWidth)
            .frame(maxWidth: .infinity)
        #else
        if who != nil {
            TypingLine(who: who).padding(.horizontal, Theme.Space.l).background(Theme.ground)
        }
        #endif
    }

    private static let bottomID = "conversation-bottom"
    @State private var loadedOnce = false

    private var missedCalls: [PhoneCall] {
        model.calls.filter {
            chat.matches($0.conversation) && $0.state == "ended" && $0.endReason == "missed"
                && $0.direction == "incoming" && !dismissedCalls.contains($0.id)
        }
    }

    /// Same person, same day, within five minutes (DESIGN.md §7.3): the host's grouped run. Bubbles join
    /// and the name and avatar show once.
    private func sameRun(_ a: ChatMessage?, _ b: ChatMessage?) -> Bool {
        guard let a, let b else { return false }
        let sameAuthor: Bool
        if let first = authors[a.id], let second = authors[b.id] { sameAuthor = first == second }
        else { sameAuthor = a.isMine == b.isMine && a.authorName == b.authorName }
        return sameAuthor && abs(b.date.timeIntervalSince(a.date)) <= 5 * 60
            && Calendar.current.isDate(a.date, inSameDayAs: b.date)
    }

    private func load(_ scroller: ScrollViewProxy) async {
        guard phase == .active else { return }
        do {
            let oldLast = messages.last?.id
            let count = pageCount
            loadingOlder = true
            defer { loadingOlder = false }
            if let focusMessage {
                let window: HistoryWindow = try await model.engine.call("messages_around", [
                    "id": chat.id, "message": focusMessage, "before": count, "after": count
                ])
                try Task.checkCancellation()
                apply(window.messages)
                hasEarlier = window.hasEarlier
                if scrolledFocus != focusMessage {
                    scrolledFocus = focusMessage
                    await Task.yield()
                    withAnimation { scroller.scrollTo(focusMessage, anchor: .center) }
                }
                return
            }
            let page: [LoadedMessage] = try await model.engine.call("list_messages", ["id": chat.id, "limit": count + 1])
            try Task.checkCancellation()
            #if os(iOS)
            // ConversationView is keyed by chat. Choose once so an incoming message
            // never swaps the stack or resets existing rows as the thread grows.
            if !loadedOnce { measureFirstPage = sizeClass == .regular && page.count <= 12 }
            #endif
            hasEarlier = page.count > count
            apply(Array(page.suffix(count)))
            #if DEBUG
            if !loadedOnce && DebugHooks.replying { reply = messages.last { !$0.isMine && !$0.deleted && $0.linkedCopy != true } }
            if !loadedOnce && DebugHooks.toast { undoDelete = "debug" }
            #endif
            // On iPhone the bottom anchor handles the first page. An explicit
            // scroll while the keyboard and navigation insets are changing
            // can push a short thread below the composer on relaunch.
            #if os(iOS)
            let followLatest = loadedOnce || sizeClass == .regular
            #else
            let followLatest = true
            #endif
            loadedOnce = true
            if followLatest && oldLast != messages.last?.id {
                await Task.yield()
                scroller.scrollTo(Self.bottomID, anchor: .bottom)
            }
            if readingThread && chat.unread > 0 && !chat.request { try await model.engine.markRead(chat.id) }
        } catch is CancellationError {
        } catch { status = error.localizedDescription }
    }

    private func apply(_ loaded: [LoadedMessage]) {
        messages = loaded.map(\.message)
        for item in loaded {
            for extra in item.extras { extras[extra.blob] = extra }
            if let author = item.author { authors[item.message.id] = author }
        }
    }

    // MARK: Bottom: toast, composer or request

    @ViewBuilder private var bottom: some View {
        VStack(spacing: 0) {
            if let status {
                HStack(alignment: .top, spacing: Theme.Space.s) {
                    Image(systemName: "exclamationmark.circle").foregroundStyle(Theme.danger)
                    Text(status).font(Theme.chatSubtitle).foregroundStyle(Theme.danger)
                        .fixedSize(horizontal: false, vertical: true)
                    Spacer()
                    Button { self.status = nil } label: { Label("Dismiss", systemImage: "xmark") }
                        .buttonStyle(HeaderIconButtonStyle(size: 28))
                }
                .padding(.horizontal, 28).padding(.top, Theme.Space.xs)
                .frame(maxWidth: Theme.threadWidth)
                .frame(maxWidth: .infinity)
            }
            if chat.request {
                RequestPanel(chat: chat, busy: sending,
                             accept: { respond("accept_request") },
                             decline: { respond("decline_request") },
                             allowReplies: { respond("allow_replies") },
                             block: { respond("decline_request", block: true) })
            } else if chat.canSendText {
                if recording && chat.canReply {
                    VoiceNoteRecorder(recipient: chat.title, use: { sendVoiceNote($0) }, inline: true,
                                      close: { recording = false })
                        .onChange(of: inCall) { _, active in if active { recording = false } }
                        #if os(macOS)
                        .padding(.horizontal, 20).padding(.top, 2).padding(.bottom, 10)
                        .frame(maxWidth: Theme.threadWidth)
                        .frame(maxWidth: .infinity)
                        #else
                        .padding(.horizontal, Theme.Space.m).padding(.vertical, Theme.Space.s)
                        #endif
                        .transition(.mycelFade)
                } else {
                    if let unreachable = unreachableName {
                        Text("You can still send messages. Other Mycel devices can pass them along to \(unreachable).")
                            .mycelType(Theme.Typo.meta).foregroundStyle(Theme.ink2)
                            .multilineTextAlignment(.center)
                            #if os(iOS)
                            .fixedSize(horizontal: false, vertical: true)
                            #else
                            // The split view probes zero width on macOS. Let it measure
                            // the notice at the actual column width before wrapping it.
                            .layoutPriority(1)
                            #endif
                            .padding(.horizontal, Theme.Space.xl).padding(.top, Theme.Space.s)
                            .frame(maxWidth: Theme.threadWidth)
                            .frame(maxWidth: .infinity)
                            .accessibilityIdentifier("offlineNotice")
                    }
                    ComposerBar(chat: chat, draft: $draft, reply: $reply, editing: editing,
                                canSend: canSend, busy: sending || importingMedia, inCall: inCall,
                                send: send, cancelEdit: cancelEdit, add: add,
                                sendVoiceNote: sendVoiceNote, readingThread: readingThread,
                                editLast: editLast, escape: escape)
                }
            } else {
                Text(chat.linkedCopy == true ? "Read-only linked history" :
                     chat.active ? "You can read this chat, but only members can post."
                                 : "You were removed from this chat, so you can’t send messages here.")
                    .mycelType(Theme.Typo.meta).foregroundStyle(Theme.ink3).multilineTextAlignment(.center)
                    .padding(Theme.Space.m)
                    .frame(maxWidth: .infinity)
                    .padding(.horizontal, 20).padding(.top, 4).padding(.bottom, Theme.Space.l)
                    .frame(maxWidth: Theme.threadWidth)
                    .frame(maxWidth: .infinity)
            }
        }
    }

    /// Up arrow in an empty composer: edit the last message you can edit.
    private func editLast() -> Bool {
        guard let last = messages.last(where: { abilities(for: $0).canEdit($0) }) else { return false }
        beginEdit(last)
        return true
    }

    // MARK: Actions

    private var handlers: MessageHandlers {
        MessageHandlers(
            react: { message, emoji in mutate("toggle_reaction", id: message.id, extra: ["emoji": emoji]) },
            reply: { message in
                if editing != nil { cancelEdit() }
                reply = message
            },
            forward: { forwarding = $0 },
            info: { message, explain in inspecting = InfoRequest(message: message, explain: explain) },
            edit: { beginEdit($0) },
            delete: { deleting = $0 },
            openQuote: { jump(to: $0) },
            openSharing: { message in
                sharingCode = message.isMine ? nil : message.body
                sharing = true
            })
    }

    private func jump(to id: String) {
        scrolledFocus = nil
        focusMessage = id
        highlighted = id
        Task {
            try? await Task.sleep(nanoseconds: 2_500_000_000)
            if highlighted == id { highlighted = nil }
        }
    }

    private func returnToLatest() {
        focusMessage = nil
        scrolledFocus = nil
        highlighted = nil
        pageCount = 60
    }

    private func openSearchFromDetails() {
        #if os(iOS)
        showDetails = false
        #else
        infoSheet = false
        #endif
        searching = true
    }

    private func closeSearch() {
        searching = false
        if focusMessage != nil { returnToLatest() }
    }

    private func add(_ what: ComposerAddition) {
        guard chat.canReply else { return }
        switch what {
        case .photo: pickingMedia = true
        case .file: choosingFile = true
        case .voice: if !inCall { recording = true }
        case .camera:
            #if os(iOS)
            Task {
                if await AVCaptureDevice.requestAccess(for: .video) { camera = true }
                else { status = "Allow camera access in Settings, or choose an existing picture." }
            }
            #endif
        case .mention: break
        }
    }

    private func stage(_ file: StagedFile) {
        if let stagedURL, stagedURL != file.url { ComposerFiles.remove(stagedURL) }
        stagedURL = file.url
        review = file
    }

    fileprivate func discardStaged() {
        ComposerFiles.remove(stagedURL)
        stagedURL = nil
    }

    private func beginEdit(_ message: ChatMessage) {
        if editing == nil { savedDraft = draft }
        reply = nil
        editing = message
        draft = message.body
    }

    private func cancelEdit() {
        editing = nil
        draft = savedDraft
    }

    private func send() {
        guard canSend, chat.canSendText, chat.canReply || (reply == nil && editing == nil) else { return }
        if let editing { save(editing); return }
        let body = draft
        let replyID = reply?.id
        sending = true
        Task {
            defer { sending = false }
            do {
                var args: [String: Any] = ["id": chat.id, "body": body, "attachments": [String]()]
                if let replyID { args["replyTo"] = replyID }
                let sent: LoadedMessage = try await model.engine.call("send_message", args)
                if reply?.id == replyID { reply = nil }
                if draft == body { draft = "" }
                delivered(sent)
            } catch { status = error.localizedDescription }
        }
    }

    private func save(_ message: ChatMessage) {
        let value = draft
        sending = true
        Task {
            defer { sending = false }
            do {
                try await model.engine.action("edit_message", ["id": chat.id, "message": message.id, "body": value])
                if editing?.id == message.id { editing = nil; draft = savedDraft }
                status = nil
            } catch { status = error.localizedDescription }
        }
    }

    fileprivate func sendAttachment(_ file: URL, isPhoto: Bool, choice: AttachmentChoice) async throws {
        guard chat.canReply else { throw MycelError("Use the original device to send files.") }
        let scoped = file.startAccessingSecurityScopedResource()
        defer { if scoped { file.stopAccessingSecurityScopedResource() } }
        var prepared: URL?
        defer { ComposerFiles.remove(prepared) }
        if choice.stripPhotoDetails {
            prepared = try await Task.detached(priority: .userInitiated) { try ComposerFiles.renderStill(file) }.value
        }
        let upload = prepared ?? file
        uploadPath = upload.path
        defer { uploadPath = nil }
        var args: [String: Any] = ["id": chat.id, "body": choice.caption, "attachments": [upload.path]]
        if choice.isPublic { args["publicAttachments"] = [upload.path] }
        let replyID = reply?.id
        if let replyID { args["replyTo"] = replyID }
        let sent: LoadedMessage = try await model.engine.call("send_message", args)
        if reply?.id == replyID { reply = nil }
        if !choice.caption.isEmpty && draft == choice.caption { draft = "" }
        discardStaged()
        delivered(sent)
    }

    fileprivate func sendVoiceNote(_ file: URL) {
        guard readingThread, model.appActive, !model.restartRequired, chat.matches(model.selection),
              chat.canReply, !inCall, !sending, !importingMedia, editing == nil else {
            ComposerFiles.remove(file)
            status = "The voice message wasn’t sent. Try again when the chat is active."
            return
        }
        let replyID = reply?.id
        sending = true
        Task {
            defer { sending = false; ComposerFiles.remove(file) }
            do {
                var args: [String: Any] = ["id": chat.id, "body": "", "attachments": [file.path]]
                if let replyID { args["replyTo"] = replyID }
                let sent: LoadedMessage = try await model.engine.call("send_message", args)
                if reply?.id == replyID { reply = nil }
                delivered(sent)
            } catch { status = error.localizedDescription }
        }
    }

    private func delivered(_ sent: LoadedMessage) {
        focusMessage = nil
        scrolledFocus = nil
        status = nil
        for extra in sent.extras { extras[extra.blob] = extra }
        if !messages.contains(where: { $0.id == sent.message.id }) { messages.append(sent.message) }
        Task { try? await model.refresh() }
    }

    private func mutate(_ command: String, id: String, extra: [String: Any] = [:], done: @escaping () -> Void = {}) {
        Task {
            do {
                var args = extra
                args["id"] = chat.id
                args["message"] = id
                try await model.engine.action(command, args)
                done()
                status = nil
            } catch { status = error.localizedDescription }
        }
    }

    private func respond(_ command: String, block: Bool = false) {
        sending = true
        Task {
            defer { sending = false }
            do {
                if command != "decline_request" {
                    let _: Chat = try await model.engine.call(command, ["id": chat.id])
                } else {
                    try await model.engine.discardRequest(chat.id, block: block)
                    model.selection = nil
                }
                try await model.refresh()
            } catch { status = error.localizedDescription }
        }
    }

    // MARK: Sheets

    /// Sheets, pickers and panels, kept apart so the body stays readable.
    private struct ConversationSheets: ViewModifier {
        let view: ConversationView
        func body(content: Content) -> some View {
            content
                .sheet(item: view.$forwarding) { ForwardMessage(message: $0) }
                .sheet(item: view.$inspecting) { request in
                    MessageDeliveryInfo(message: request.message, chat: view.chat, explainFirst: request.explain)
                }
                .sheet(item: view.$deleting) { message in
                    DeleteMessagePanel(message: message,
                                       canDeleteForEveryone: !view.chat.isSelfChat && message.isMine && view.chat.canReply && !message.deleted,
                                       deleteForMe: { view.mutate("delete_message_local", id: message.id) { view.undoDelete = message.id } },
                                       deleteForEveryone: { view.mutate("delete_message", id: message.id) })
                }
                .sheet(isPresented: view.$sharing) { SharedPrivateChat(chat: view.chat, initialCode: view.sharingCode) }
                .sheet(item: view.$review, onDismiss: { view.discardStaged() }) { staged in
                    AttachmentReview(file: staged.url, isPhoto: staged.isPhoto, initialCaption: view.draft,
                                     progress: view.uploadPath.flatMap { view.model.transfers[$0] }) { choice in
                        try await view.sendAttachment(staged.url, isPhoto: staged.isPhoto, choice: choice)
                    }
                }
                #if os(iOS)
                .sheet(isPresented: view.$camera) {
                    TakePhoto { result in
                        view.camera = false
                        do { if let url = try result.get() { view.stage(StagedFile(url: url, isPhoto: true)) } }
                        catch { view.status = error.localizedDescription }
                    }
                }
                #endif
                .photosPicker(isPresented: view.$pickingMedia, selection: view.$chosenMedia, matching: .any(of: [.images, .videos]))
                .onChange(of: view.chosenMedia) { _, item in
                    guard let item else { return }
                    view.importingMedia = true
                    Task {
                        defer { view.importingMedia = false; view.chosenMedia = nil }
                        do {
                            guard let selected = try await item.loadTransferable(type: ChosenMedia.self) else {
                                throw MycelError("Couldn’t import this item.")
                            }
                            let still = item.supportedContentTypes.contains { $0.conforms(to: .image) }
                                && !item.supportedContentTypes.contains { $0.conforms(to: .movie) }
                            view.stage(StagedFile(url: selected.file, isPhoto: still))
                        } catch { view.status = error.localizedDescription }
                    }
                }
                .fileImporter(isPresented: view.$choosingFile, allowedContentTypes: [.item]) { result in
                    switch result {
                    case let .success(url): view.stage(StagedFile(url: url, isPhoto: false))
                    case let .failure(error): view.status = error.localizedDescription
                    }
                }
        }
    }
}
