import SwiftUI
import UserNotifications

struct Invitation: Identifiable {
    let id = UUID()
    let code: String
    let name: String
    var title: String { name.isEmpty ? "Add this person?" : "Chat with \(name)?" }
    /// A compact or Device code from someone who hasn't added you carries no name.
    var displayName: String { name.isEmpty ? String(localized: "Mycel contact") : name }
}

@MainActor
final class ChatsModel: ObservableObject {
    static let shared = ChatsModel()
    let backgroundDelivery = BackgroundDelivery()
    let engine: Engine
    @Published private(set) var choosingNetwork: Bool
    private var pendingInvitationURL: URL?
    let preferences = ChatPreferencesStore()
    @Published var chats: [Chat] = []
    @Published var friends: [Friend] = []
    @Published var profile: Profile?
    @Published var selection: String?
    @Published var invitation: Invitation?
    @Published var error: String?
    @Published var loadingError: String?
    @Published private(set) var restartRequired = false
    /// Erase this profile finished. Nothing opens a profile again until Mycel restarts.
    @Published private(set) var erased = false
    @Published var revision: UInt64 = 0
    @Published var busy = false
    @Published var showCompose = false
    #if os(macOS)
    @Published var showMyQR = false
    #endif
    private var latestInvite = UUID()
    let alerts = AppleAlerts()
    @Published var calls: [PhoneCall] = [] {
        didSet { CallEffects.shared.update(calls) }
    }
    @Published private(set) var typing: [String: Date] = [:]
    @Published private(set) var transfers: [String: Double] = [:]
    private var lastTyped = [String: Date]()
    @Published var profileVisible = false
    var appActive = true {
        didSet {
            guard appActive, !oldValue else { return }
            Task {
                await alerts.refreshStatus()
                await ShareOutbox.shared.drain(self)
            }
        }
    }
    var visibleChat: String?
    private var observer: Task<Void, Never>?
    private var eventCursor: UInt64?
    #if os(iOS)
    lazy var systemCalls = SystemCalls(model: self)
    func serviceWake() async -> UIBackgroundFetchResult {
        if UIApplication.shared.applicationState != .active { appActive = false }
        do {
            let initial = try await engine.revision()
            startObserving()
            let until = ContinuousClock.now + .seconds(12)
            while ContinuousClock.now < until {
                try await Task.sleep(nanoseconds: 500_000_000)
                // Wait for the observer to consume the revision and the authenticated alert event.
                if revision != 0 && revision != initial {
                    try await Task.sleep(nanoseconds: 700_000_000)
                    return .newData
                }
            }
            return .noData
        } catch { return .failed }
    }
    #endif

    func preparedProfileSwitch() {
        restartRequired = true
        observer?.cancel()
        error = nil
        alerts.clearCurrentProfile()
        ShareOutbox.shared.reset()
    }

    /// Erase this profile (SCREENS.md §13.4): every profile on this device and its
    /// Keychain identity, then what the app keeps outside the profile folder: alerts,
    /// donated conversations, the share extension's files, preferences and Mycel's
    /// temporary files. A paired Watch replaces its copies when a new profile starts.
    func eraseDevice() async throws {
        observer?.cancel()
        try await engine.eraseDevice()
        erased = true
        error = nil
        alerts.clearCurrentProfile()
        let center = UNUserNotificationCenter.current()
        center.removeAllDeliveredNotifications()
        center.removeAllPendingNotificationRequests()
        ShareOutbox.shared.reset()
        if let shared = ShareInbox.root { try? FileManager.default.removeItem(at: shared) }
        if let id = Bundle.main.bundleIdentifier { UserDefaults.standard.removePersistentDomain(forName: id) }
        let temporary = FileManager.default.temporaryDirectory
        for name in (try? FileManager.default.contentsOfDirectory(atPath: temporary.path)) ?? []
        where name.hasPrefix("mycel-") {
            try? FileManager.default.removeItem(at: temporary.appendingPathComponent(name))
        }
    }

    func startObserving() {
        guard !restartRequired, !erased, observer == nil else { return }
        observer = Task { [weak self] in
            guard let self else { return }
            await self.observe()
            self.observer = nil
        }
    }

    func startCall(_ chat: Chat, video: Bool = false) {
        guard chat.canCall else { return }
        #if os(iOS)
        systemCalls.start(chat, video: video)
        #else
        Task {
            do {
                let call: PhoneCall = try await engine.call("start_call", ["conversation": chat.id, "video": video])
                upsert(call)
            } catch { self.error = error.localizedDescription }
        }
        #endif
    }

    func control(_ command: String, id: String, muted: Bool? = nil, camera: Bool? = nil) {
        #if os(iOS)
        if systemCalls.send(command, id: id, muted: muted) { return }
        #endif
        Task {
            do { try await applyControl(command,id: id,muted: muted,camera: camera) }
            catch { self.error = error.localizedDescription }
        }
    }

    func applyControl(_ command: String, id: String, muted: Bool? = nil, camera: Bool? = nil) async throws {
        var args: [String: Any] = ["call": id]
        if let muted { args["muted"] = muted }
        if let camera { args["on"] = camera }
        if command == "end_call" || command == "decline_call" { try await engine.action(command, args) }
        else {
            let call: PhoneCall = try await engine.call(command, args)
            upsert(call)
        }
    }

    func upsert(_ call: PhoneCall) {
        #if os(iOS)
        systemCalls.observe(call)
        #endif
        if let existing = calls.firstIndex(where: { $0.id == call.id }) { calls[existing] = call }
        else {
            if call.state == "ended" { return }
            calls.removeAll { $0.state == "ended" }
            calls.append(call)
        }
    }

    func announceTyping(_ chat: Chat) {
        guard !chat.isSelfChat, chat.canReply, Date().timeIntervalSince(lastTyped[chat.stableID] ?? .distantPast) > 2 else { return }
        lastTyped[chat.stableID] = Date()
        Task { try? await engine.action("set_typing", ["id": chat.id]) }
    }

    private func pollEvents() async throws {
        let args: [String: Any] = eventCursor.map { ["after": $0] } ?? [:]
        let batch: DeviceEventBatch = try await engine.call("native_events", args)
        if eventCursor == nil || batch.reset {
            let active: [PhoneCall] = try await engine.call("call_status")
            calls = active.filter { $0.state != "ended" }
            #if os(iOS)
            for call in calls { systemCalls.observe(call) }
            #endif
            if batch.reset { transfers.removeAll(); typing.removeAll() }
        }
        eventCursor = batch.cursor
        if let target = alerts.takeTap(), let id: String = try? await engine.call("alert_route", ["target": target]),
           chats.contains(where: { $0.matches(id) }) { selection = id }
        let now = Date()
        let expired = typing.filter { $0.value <= now }.map(\.key)
        for id in expired { typing.removeValue(forKey: id) }
        var updatedCalls = [String: PhoneCall]()
        for event in batch.events {
            switch event.type {
            case "callIncoming", "callUpdated":
                if let call = event.call { updatedCalls[call.id] = call }
            case "typing":
                if let id = event.conversation { typing[id] = now.addingTimeInterval(4) }
            case "transferProgress":
                if let id = event.id, let done = event.done, let total = event.total, total > 0 {
                    if done >= total { transfers.removeValue(forKey: id) }
                    else { transfers[id] = Double(done) / Double(total) }
                }
            case "alert":
                guard let alert = event.alert else { continue }
                #if os(iOS)
                if alert.kind == "incomingCall" { continue }
                #endif
                let chat = chats.first { $0.stableID == alert.thread }
                if chat.map({ preferences.get($0).muted }) == true { continue }
                if appActive && (visibleChat == alert.thread || !alert.foreground) { continue }
                try? await alerts.show(alert, model: self)
            case "alertWithdrawn":
                if let thread = event.thread { try? alerts.withdraw(thread: thread, key: event.key) }
            default: break
            }
        }
        for call in updatedCalls.values { upsert(call) }
    }

    init() {
        let engine = Engine()
        self.engine = engine
        self.choosingNetwork = engine.needsInitialChoice
        ComposerFiles.prune()
        #if os(iOS)
        if !choosingNetwork { PhoneCompanion.shared.start(engine: engine) }
        #endif
    }

    func begin(_ mode: ConnectionMode) async throws {
        try await engine.begin(mode)
        choosingNetwork = false
        #if os(iOS)
        PhoneCompanion.shared.start(engine: engine)
        #endif
    }

    func presentPendingInvitation() {
        guard let url = pendingInvitationURL else { return }
        pendingInvitationURL = nil
        Task { await receive(url) }
    }

    func observe() async {
        loadingError = nil
        do {
            while !Task.isCancelled {
                let current = try await engine.revision()
                if profile == nil || current != revision {
                    try await refresh()
                    revision = current
                }
                let directory = try await engine.profileLocation()
                try alerts.prepare(in: directory)
                try await backgroundDelivery.prepare(self)
                try await pollEvents()
                try await Task.sleep(nanoseconds: 650_000_000)
            }
        } catch is CancellationError {
        } catch {
            guard !restartRequired else { return }
            if profile == nil { loadingError = error.localizedDescription }
            else { self.error = error.localizedDescription }
        }
    }

    /// Restart Mycel inside the app, so a new network mode takes effect (iPhone).
    func restartEngine() async throws {
        try await engine.restart()
        let network: MycelNetwork = try await engine.call("network_status")
        backgroundDelivery.networkChanged(network, model: self)
        try await refresh()
    }

    func refresh() async throws {
        let newChats: [Chat] = try await engine.call("list_conversations")
        let newFriends: [Friend] = try await engine.call("list_contacts")
        let newProfile: Profile = try await engine.call("get_profile")
        try Task.checkCancellation()
        do { try await preferences.load(newChats, profile: engine.profileLocation()) } catch { self.error = error.localizedDescription }
        let firstLoad = profile == nil
        chats = newChats
        friends = newFriends
        profile = newProfile
        #if os(iOS)
        PhoneCompanion.shared.publish(newChats)
        #endif
        alerts.updateBadge(newChats.filter { !$0.request && !preferences.get($0).muted }.reduce(0) { $0 + $1.unread })
        ShareOutbox.shared.publish(newChats, profile: newProfile)
        if firstLoad { Task { await ShareOutbox.shared.drain(self) } }
    }

    func preview(_ input: String) async throws -> Invitation {
        let code = try InviteLink.code(from: input)
        struct Preview: Decodable { let name: String; let code: String }
        let sender: Preview = try await engine.call("preview_invite", ["code": code])
        return Invitation(code: sender.code, name: sender.name)
    }

    func receive(_ url: URL) async {
        if choosingNetwork {
            pendingInvitationURL = url
            return
        }
        let token = UUID()
        latestInvite = token
        do {
            let sender = try await preview(url.absoluteString)
            guard token == latestInvite else { return }
            showCompose = false
            invitation = sender
        } catch {
            guard token == latestInvite else { return }
            invitation = nil
            self.error = error.localizedDescription
        }
    }

    func confirm(_ invite: Invitation) async {
        guard !busy else { return }
        busy = true
        defer { busy = false }
        do {
            let person: Friend = try await engine.call("add_contact", ["code": invite.code])
            if person.awaitingKeys {
                try await refresh()
                showCompose = true
            } else {
                try await openChat(person)
            }
            invitation = nil
        } catch { self.error = error.localizedDescription }
    }

    var mutedChats: [Chat] {
        chats.filter { !$0.isSelfChat && !$0.request && preferences.get($0).muted }
    }

    func update(_ chat: Chat, _ change: (inout ChatPreferences) -> Void) {
        do {
            let muted = preferences.get(chat).muted
            try preferences.update(chat, change)
            if preferences.get(chat).muted != muted {
                alerts.updateBadge(chats.filter { !$0.request && !preferences.get($0).muted }.reduce(0) { $0 + $1.unread })
            }
            objectWillChange.send()
        } catch { self.error = error.localizedDescription }
    }

    func openChat(_ person: Friend) async throws {
        let chat: Chat = try await engine.call("create_conversation", ["members": [person.id]])
        try await refresh()
        showCompose = false
        selection = chat.id
    }
}
