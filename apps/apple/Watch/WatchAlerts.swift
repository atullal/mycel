import Foundation
import UserNotifications
import WatchConnectivity
import WatchKit

/// Alerts mirrored from the iPhone (gap audit W1). The Watch registers the same categories,
/// so a message alert offers Reply (quick replies, dictation, Scribble) and Mark as Read.
/// The iPhone sends the reply: it owns the profile, and the alert's id resolves only
/// through its own alert routes.
@MainActor
final class WatchAlerts: NSObject, UNUserNotificationCenterDelegate {
    static let shared = WatchAlerts()

    func start() {
        let center = UNUserNotificationCenter.current()
        center.delegate = self
        center.setNotificationCategories(AlertCategory.all)
    }

    private func forward(_ kind: String, alert: String, text: String?) async {
        if kind == AlertCategory.reply, (text ?? "").trimmingCharacters(in: .whitespacesAndNewlines).isEmpty { return }
        let session = WCSession.default
        // A cold launch from the alert may land before WatchInbox finishes activating.
        for _ in 0..<30 where session.activationState != .activated {
            try? await Task.sleep(nanoseconds: 100_000_000)
        }
        guard session.activationState == .activated else { return }
        var info: [String: Any] = ["action": "alert", "alert": alert, "kind": kind]
        if let text { info["body"] = text }
        session.transferUserInfo(info)
        if kind == AlertCategory.reply { WKInterfaceDevice.current().play(.success) }
    }

    nonisolated func userNotificationCenter(_ center: UNUserNotificationCenter, didReceive response: UNNotificationResponse,
                                            withCompletionHandler completionHandler: @escaping () -> Void) {
        let alert = response.notification.request.identifier
        let kind = response.actionIdentifier
        let text = (response as? UNTextInputNotificationResponse)?.userText
        Task { @MainActor in
            if kind == AlertCategory.reply || kind == AlertCategory.markRead {
                await forward(kind, alert: alert, text: text)
            }
            completionHandler()
        }
    }
}
