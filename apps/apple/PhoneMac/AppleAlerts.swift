import Foundation
import Intents
import SwiftUI
import UserNotifications
#if os(macOS)
import AppKit
#endif

// Alerts are built on this device from the profile's own data (SCREENS.md §10): what they
// say follows Show in alerts. Requests carry random identifiers; a tap or an action
// resolves through this profile's route table and the live runtime.
@MainActor
final class AppleAlerts: NSObject, ObservableObject, UNUserNotificationCenterDelegate {
    private struct Route: Codable {
        let id: String
        let thread: String
        let key: String
        let target: String
    }
    /// The system's answer for Mycel's alerts. The Chats pre-alert banner shows while this
    /// is `.notDetermined` or `.provisional` (alerts arrive quietly in Notification Center).
    @Published private(set) var status: UNAuthorizationStatus?
    private var routes: [Route] = []
    private var location: URL?
    private var tapped: [String] = []
    private var badge: Int?
    private var detail = AlertDetail.current
    private let center = UNUserNotificationCenter.current()

    override init() {
        super.init()
        center.delegate = self
        center.setNotificationCategories(AlertCategory.all)
        NotificationCenter.default.addObserver(forName: UserDefaults.didChangeNotification, object: nil, queue: .main) { [weak self] _ in
            Task { @MainActor in self?.detailChanged() }
        }
        Task { await refreshStatus() }
    }

    func prepare(in profile: URL) throws {
        guard location == nil else { return }
        let url = profile.appendingPathComponent("native-alert-routes.json")
        if FileManager.default.fileExists(atPath: url.path) {
            routes = try JSONDecoder().decode([Route].self, from: Data(contentsOf: url))
        }
        location = url
    }

    func clearCurrentProfile() {
        clear(routes.map(\.id))
        try? save([])
        updateBadge(0)
        CommunicationIntents.forgetAll()
    }

    /// Mycel's own Message alerts setting (Settings › Notifications), on unless turned off.
    static var enabled: Bool { UserDefaults.standard.object(forKey: "messageAlerts") as? Bool ?? true }

    // MARK: Permission

    /// Asks the system for alerts, sounds and badges. Call it from a one-button pre-alert
    /// (onboarding, the Chats banner) or the Settings toggle, never at launch.
    @discardableResult
    func requestAuthorization() async -> Bool {
        let granted = (try? await center.requestAuthorization(options: [.alert, .sound, .badge])) ?? false
        #if os(macOS)
        if granted { await SystemFocus.requestAccess() }
        #endif
        await refreshStatus()
        return granted
    }

    /// The Settings toggle's request; errors reach its status line.
    func enable() async throws -> Bool {
        let granted = try await center.requestAuthorization(options: [.alert, .sound, .badge])
        #if os(macOS)
        if granted { await SystemFocus.requestAccess() }
        #endif
        await refreshStatus()
        return granted
    }

    /// Re-reads the system setting, e.g. when Mycel comes back to the front.
    func refreshStatus() async {
        let current = await center.notificationSettings().authorizationStatus
        if current != status { status = current }
    }

    // MARK: Showing and withdrawing

    func show(_ alert: DeviceAlert, model: ChatsModel) async throws {
        guard Self.enabled else { return }
        var permission = await center.notificationSettings().authorizationStatus
        if permission == .notDetermined {
            // Until the person answers the pre-alert, deliver quietly to Notification
            // Center rather than drop the alert. This shows no prompt.
            _ = try? await center.requestAuthorization(options: [.alert, .sound, .badge, .provisional])
            permission = await center.notificationSettings().authorizationStatus
            status = permission
        }
        guard permission == .authorized || permission == .provisional else { return }
        let content = await AlertComposer(model: model).content(for: alert)
        let old = routes.filter { $0.key == alert.key }
        let route = Route(id: UUID().uuidString, thread: alert.thread, key: alert.key, target: alert.target)
        var next = routes.filter { $0.key != alert.key }
        let trimmed = Array(next.prefix(max(0, next.count - 127)))
        next.removeFirst(trimmed.count)
        next.append(route)
        try save(next)
        clear((old + trimmed).map(\.id))
        try await center.add(UNNotificationRequest(identifier: route.id, content: content, trigger: nil))
    }

    func withdraw(thread: String, key: String? = nil) throws {
        let found = routes.filter { $0.thread == thread && (key == nil || $0.key == key) }
        guard !found.isEmpty else { return }
        let removing = Set(found.map(\.id))
        try save(routes.filter { !removing.contains($0.id) })
        clear(Array(removing))
    }

    func takeTap() -> String? {
        while !tapped.isEmpty {
            let id = tapped.removeFirst()
            if let route = routes.first(where: { $0.id == id }) { return route.target }
        }
        return nil
    }

    /// The unread total on the app icon (iPhone and iPad); the Mac shows it in the Dock.
    func updateBadge(_ count: Int) {
        #if os(iOS)
        guard count != badge else { return }
        badge = count
        center.setBadgeCount(count)
        #endif
    }

    private func detailChanged() {
        let next = AlertDetail.current
        guard next != detail else { return }
        detail = next
        // Nothing keeps names out of the system: forget what was donated for Siri and Focus.
        if next == .nothing { CommunicationIntents.forgetAll() }
    }

    private func clear(_ ids: [String]) {
        center.removePendingNotificationRequests(withIdentifiers: ids)
        center.removeDeliveredNotifications(withIdentifiers: ids)
    }

    private func save(_ next: [Route]) throws {
        guard let location else { return }
        let data = try JSONEncoder().encode(next)
        try data.write(to: location, options: .atomic)
        routes = next
    }

    // MARK: Actions

    private func respond(to identifier: String, action: String, text: String?) async {
        if action == UNNotificationDefaultActionIdentifier {
            tapped.append(identifier)
            return
        }
        do { try await perform(action, on: identifier, text: text) } catch {
            if ChatsModel.shared.appActive { ChatsModel.shared.error = error.localizedDescription }
        }
    }

    /// Runs an alert action: from the alert itself, or from the Watch for an alert it mirrored.
    func perform(_ action: String, on identifier: String, text: String?) async throws {
        guard [AlertCategory.reply, AlertCategory.markRead, AlertCategory.accept,
               AlertCategory.decline, AlertCategory.callBack].contains(action) else { return }
        let work = BackgroundWork.begin("Mycel alert action")
        defer { work.end() }
        let model = ChatsModel.shared
        try prepare(in: await model.engine.profileLocation())
        guard let route = routes.first(where: { $0.id == identifier }) else { return }
        guard let conversation: String = try? await model.engine.call("alert_route", ["target": route.target]) else {
            throw MycelError("This chat isn’t available any more.")
        }
        switch action {
        case AlertCategory.reply:
            let body = (text ?? "").trimmingCharacters(in: .whitespacesAndNewlines)
            guard !body.isEmpty else { return }
            struct Sent: Decodable { let id: String }
            let _: Sent = try await model.engine.call("send_message", ["id": conversation, "body": body])
            try await model.engine.markRead(conversation)
            try withdraw(thread: route.thread)
        case AlertCategory.markRead:
            try await model.engine.markRead(conversation)
            try withdraw(thread: route.thread)
        case AlertCategory.callBack:
            try withdraw(thread: route.thread, key: route.key)
            if !model.chats.contains(where: { $0.matches(conversation) }) { try await model.refresh() }
            guard let chat = model.chats.first(where: { $0.matches(conversation) }) else { return }
            model.startCall(chat, video: false)
        default:
            #if os(macOS)
            guard let call = model.calls.first(where: { $0.incoming && model.chat(for: $0)?.matches(conversation) == true }) else { return }
            if action == AlertCategory.accept {
                NSApp.activate(ignoringOtherApps: true)
                model.answer(call, video: false)
            } else {
                model.control("decline_call", id: call.id)
            }
            #endif
        }
    }

    nonisolated func userNotificationCenter(_ center: UNUserNotificationCenter, didReceive response: UNNotificationResponse,
                                            withCompletionHandler completionHandler: @escaping () -> Void) {
        let identifier = response.notification.request.identifier
        let action = response.actionIdentifier
        let text = (response as? UNTextInputNotificationResponse)?.userText
        Task { @MainActor in
            await respond(to: identifier, action: action, text: text)
            completionHandler()
        }
    }

    nonisolated func userNotificationCenter(_ center: UNUserNotificationCenter, willPresent notification: UNNotification,
                                            withCompletionHandler completionHandler: @escaping (UNNotificationPresentationOptions) -> Void) {
        completionHandler([.banner, .list, .sound])
    }
}

// MARK: - What an alert says

/// The conversation an alert is about, with the photos the shared `Chat` model leaves out.
struct AlertConversation: Decodable {
    struct Photo: Decodable { let blob: String; let localPath: String? }
    struct Member: Decodable {
        let id: String
        let name: String
        let isMe: Bool
        let photo: Photo?
    }
    struct Message: Decodable {
        struct File: Decodable { let name: String; let mime: String }
        let author: String
        let authorName: String
        let body: String
        let displayBody: String?
        let deleted: Bool
        let isMine: Bool
        let attachments: [File]
    }
    let id: String
    let threadKey: String?
    let title: String
    let direct: Bool
    let request: Bool
    let unread: Int
    let members: [Member]
    let lastMessage: Message?
    let invitedBy: String?

    var stableID: String { threadKey.flatMap { $0.isEmpty ? nil : $0 } ?? id }
    var other: Member? { members.first { !$0.isMe } }
    func member(_ id: String?) -> Member? { members.first { $0.id == id } }
}

/// Builds one alert's content from the alert kind, the conversation and Show in alerts
/// (SCREENS.md §10 table). Name modes use communication notifications for the sender's
/// name and photo; Nothing uses none.
@MainActor
struct AlertComposer {
    let model: ChatsModel
    let detail = AlertDetail.current

    func content(for alert: DeviceAlert) async -> UNNotificationContent {
        let content = UNMutableNotificationContent()
        content.sound = .default
        content.threadIdentifier = alert.thread
        let chat = await conversation(alert.target)
        switch alert.kind {
        case "incomingCall", "missedCall":
            return await call(alert, chat: chat, content)
        case "messageRequest", "groupInvitation":
            content.categoryIdentifier = AlertCategory.request
            content.interruptionLevel = .passive
            let inviter = chat.flatMap { $0.member($0.invitedBy) ?? ($0.direct ? $0.other : nil) }?.name
            if detail.showsNames, let chat, let inviter, !inviter.isEmpty {
                content.body = alert.kind == "messageRequest" ? "\(inviter) wants to message you"
                    : "\(inviter) invited you to \(chat.title)"
            } else {
                content.body = alert.kind == "messageRequest" ? "New message request" : "Group invitation"
            }
            return content
        default:
            return await message(chat: chat, content)
        }
    }

    private func conversation(_ target: String) async -> AlertConversation? {
        guard let id: String = try? await model.engine.call("alert_route", ["target": target]) else { return nil }
        return try? await model.engine.call("get_conversation", ["id": id])
    }

    private func message(chat: AlertConversation?, _ content: UNMutableNotificationContent) async -> UNNotificationContent {
        content.interruptionLevel = .active
        guard let chat, detail.showsNames else {
            content.categoryIdentifier = AlertCategory.quietMessage
            content.body = (chat?.unread ?? 0) > 1 ? "\(chat?.unread ?? 0) new messages" : "New message"
            return content
        }
        content.categoryIdentifier = AlertCategory.message
        let latest = chat.lastMessage
        let sender = chat.direct ? chat.other : chat.member(latest?.author)
        let senderName = sender?.name ?? latest?.authorName ?? chat.title
        content.title = chat.direct ? senderName : "\(senderName) in \(chat.title)"
        if chat.unread > 1 {
            content.body = "\(chat.unread) new messages"
        } else if detail == .nameAndMessage, let latest {
            content.body = Self.preview(latest)
        } else {
            content.body = "New message"
        }
        let person = CommunicationIntents.person(id: sender?.id ?? latest?.author ?? chat.id, name: senderName,
                                                 image: await CommunicationIntents.image(sender?.photo, engine: model.engine))
        let intent = CommunicationIntents.incomingMessage(from: person, in: chat,
                                                          body: detail == .nameAndMessage ? content.body : nil)
        await CommunicationIntents.donate(intent, incoming: true)
        return (try? content.updating(from: intent)) ?? content
    }

    private func call(_ alert: DeviceAlert, chat: AlertConversation?, _ content: UNMutableNotificationContent) async -> UNNotificationContent {
        let incoming = alert.kind == "incomingCall"
        let call = model.calls.last { phone in
            chat.map { $0.id == phone.conversation || model.chat(for: phone)?.matches($0.id) == true } ?? false
        }
        content.categoryIdentifier = incoming ? AlertCategory.call : AlertCategory.missedCall
        content.interruptionLevel = incoming ? .timeSensitive : .active
        // While Mycel rings the call itself, the alert stays silent so the two don't clash.
        if incoming && CallEffects.shared.ringing { content.sound = nil }
        let name = call?.name ?? chat.map { $0.direct ? ($0.other?.name ?? $0.title) : $0.title }
        guard detail.showsNames, let name, !name.isEmpty else {
            content.body = incoming ? "Incoming call" : "Missed call"
            return content
        }
        content.title = name
        content.body = incoming ? ((call?.isVideo ?? false) ? "Video call" : "Audio call") : "Missed call"
        let photo = chat.flatMap { $0.direct ? $0.other?.photo : nil }
        let person = CommunicationIntents.person(id: chat.flatMap { $0.direct ? $0.other?.id : $0.id } ?? name, name: name,
                                                 image: await CommunicationIntents.image(photo, engine: model.engine))
        let intent = INStartCallIntent(callRecordFilter: nil, callRecordToCallBack: nil, audioRoute: .unknown,
                                       destinationType: .normal, contacts: [person],
                                       callCapability: (call?.isVideo ?? false) ? .videoCall : .audioCall)
        await CommunicationIntents.donate(intent, incoming: true)
        return (try? content.updating(from: intent)) ?? content
    }

    /// The message line under Name and message: the text, or what was sent.
    static func preview(_ message: AlertConversation.Message) -> String {
        if message.deleted { return "Message deleted" }
        if message.body.hasPrefix("MD1-") && !message.body.contains(" ") { return String(localized: "Private chat sharing") }
        let text = (message.displayBody ?? message.body).trimmingCharacters(in: .whitespacesAndNewlines)
        if !text.isEmpty { return text }
        guard let file = message.attachments.first else { return "New message" }
        if file.mime.hasPrefix("image/") { return "Photo" }
        if file.mime.hasPrefix("audio/") { return "Voice message" }
        return "File: \(file.name)"
    }
}
