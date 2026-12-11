import Foundation
import SwiftUI
import UserNotifications

struct PhoneCall: Decodable, Identifiable {
    let id: String
    let conversation: String
    let peer: String
    let peerName: String
    let title: String?
    let group: Bool
    let direction: String
    let state: String
    let endReason: String?
    let error: String?
    struct Video: Decodable { let camera: String; let remoteCamera: Bool; let paused: Bool; let error: String? }
    struct Participant: Decodable {
        struct Camera: Decodable { let remoteCamera: Bool }
        let id: String
        let name: String
        let video: Camera
    }
    let video: Video
    let participants: [Participant]
    let muted: Bool
    let durationMs: Int
    var incoming: Bool { state == "ringing" && direction == "incoming" }
    var name: String { group ? (title ?? "Group call") : peerName }
}

struct DeviceAlert: Decodable {
    let kind: String
    let thread: String
    let key: String
    let target: String
    let foreground: Bool
    var text: String {
        switch kind {
        case "messageRequest": "You have a new message request."
        case "groupInvitation": "You have a group invitation."
        case "incomingCall": "Incoming Mycel call."
        case "missedCall": "You missed a Mycel call."
        default: "You have a new message."
        }
    }
}

struct DeviceEventBatch: Decodable {
    let cursor: UInt64
    let reset: Bool
    let events: [Entry]
    struct Entry: Decodable {
        let type: String
        let conversation: String?
        let peer: String?
        let call: PhoneCall?
        let alert: DeviceAlert?
        let thread: String?
        let key: String?
        let id: String?
        let done: UInt64?
        let total: UInt64?
    }
}

// The notification center only receives random identifiers and generic text.
// Cold-start taps must resolve through this profile's table and the live runtime.
@MainActor
final class AppleAlerts: NSObject, UNUserNotificationCenterDelegate {
    private struct Route: Codable {
        let id: String
        let thread: String
        let key: String
        let target: String
    }
    private var routes: [Route] = []
    private var location: URL?
    private var tapped: [String] = []
    private let center = UNUserNotificationCenter.current()

    override init() {
        super.init()
        center.delegate = self
    }

    func prepare(in profile: URL) throws {
        guard location == nil else { return }
        let url = profile.appendingPathComponent("native-alert-routes.json")
        if FileManager.default.fileExists(atPath: url.path) {
            routes = try JSONDecoder().decode([Route].self, from: Data(contentsOf: url))
        }
        location = url
    }

    func clearCurrentProfile() { clear(routes.map(\.id)); try? save([]) }

    func enable() async throws -> Bool { try await center.requestAuthorization(options: [.alert, .sound]) }

    /// Mycel's own Message alerts setting (Settings > Notifications), on unless turned off.
    static var enabled: Bool { UserDefaults.standard.object(forKey: "messageAlerts") as? Bool ?? true }

    func show(_ alert: DeviceAlert) async throws {
        guard Self.enabled else { return }
        let permission = await center.notificationSettings().authorizationStatus
        guard permission == .authorized || permission == .provisional else { return }
        let old = routes.filter { $0.key == alert.key }
        let route = Route(id: UUID().uuidString, thread: alert.thread, key: alert.key, target: alert.target)
        var next = routes.filter { $0.key != alert.key }
        let trimmed = Array(next.prefix(max(0, next.count - 127)))
        next.removeFirst(trimmed.count)
        next.append(route)
        try save(next)
        clear((old + trimmed).map(\.id))
        let content = UNMutableNotificationContent()
        content.title = "Mycel"
        content.body = alert.text
        content.sound = .default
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

    nonisolated func userNotificationCenter(_ center: UNUserNotificationCenter, didReceive response: UNNotificationResponse,
                                            withCompletionHandler completionHandler: @escaping () -> Void) {
        let identifier = response.notification.request.identifier
        let opened = response.actionIdentifier == UNNotificationDefaultActionIdentifier
        Task { @MainActor in
            if opened { tapped.append(identifier) }
            completionHandler()
        }
    }

    nonisolated func userNotificationCenter(_ center: UNUserNotificationCenter, willPresent notification: UNNotification,
                                            withCompletionHandler completionHandler: @escaping (UNNotificationPresentationOptions) -> Void) {
        completionHandler([.banner, .sound])
    }
}


