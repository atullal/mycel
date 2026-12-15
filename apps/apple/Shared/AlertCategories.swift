import Foundation
import UserNotifications

/// What an alert may say (Settings › Notifications › Show in alerts, SCREENS.md §10).
/// Stored under `AlertDetail.key` in the app's defaults; the default is Name only.
enum AlertDetail: String, CaseIterable {
    case nameAndMessage, nameOnly, nothing

    static let key = "alertContent"
    /// Settings › Notifications › Ring for calls in the background (Mac). On unless turned off.
    static let ringInBackgroundKey = "ringInBackground"

    static var current: AlertDetail {
        UserDefaults.standard.string(forKey: key).flatMap(AlertDetail.init(rawValue:)) ?? .nameOnly
    }

    static var ringsInBackground: Bool {
        UserDefaults.standard.object(forKey: ringInBackgroundKey) as? Bool ?? true
    }

    /// Name and message, and Name only, may show who an alert is from.
    var showsNames: Bool { self != .nothing }
}

/// Notification categories and actions, shared by the apps and the Watch so a mirrored
/// alert offers the same actions on the wrist.
enum AlertCategory {
    static let message = "mycel.message"
    /// A message alert under Show in alerts: Nothing, which offers Mark as Read only.
    static let quietMessage = "mycel.message.quiet"
    static let request = "mycel.request"
    static let call = "mycel.call"
    static let missedCall = "mycel.call.missed"

    static let reply = "mycel.reply"
    static let markRead = "mycel.read"
    static let accept = "mycel.call.accept"
    static let decline = "mycel.call.decline"
    static let callBack = "mycel.call.back"

    static var all: Set<UNNotificationCategory> {
        let reply = UNTextInputNotificationAction(identifier: Self.reply, title: "Reply", options: [],
                                                  icon: UNNotificationActionIcon(systemImageName: "arrowshape.turn.up.left"),
                                                  textInputButtonTitle: "Send", textInputPlaceholder: "Message")
        let read = UNNotificationAction(identifier: markRead, title: "Mark as Read", options: [],
                                        icon: UNNotificationActionIcon(systemImageName: "checkmark"))
        var categories: Set<UNNotificationCategory> = [
            category(message, actions: [reply, read], intents: ["INSendMessageIntent"], placeholder: "New message"),
            category(quietMessage, actions: [read], intents: [], placeholder: "New message"),
            category(request, actions: [], intents: [], placeholder: "New message"),
        ]
        #if !os(watchOS)
        let callBack = UNNotificationAction(identifier: Self.callBack, title: "Call Back", options: [.foreground],
                                            icon: UNNotificationActionIcon(systemImageName: "phone.fill"))
        categories.insert(category(missedCall, actions: [callBack], intents: ["INStartCallIntent"], placeholder: "Missed call"))
        #endif
        #if os(macOS)
        // iPhone and iPad ring through CallKit; the Mac answers from its own alert.
        let accept = UNNotificationAction(identifier: Self.accept, title: "Accept", options: [.foreground],
                                          icon: UNNotificationActionIcon(systemImageName: "phone.fill"))
        let decline = UNNotificationAction(identifier: Self.decline, title: "Decline", options: [.destructive],
                                           icon: UNNotificationActionIcon(systemImageName: "phone.down.fill"))
        categories.insert(category(call, actions: [decline, accept], intents: ["INStartCallIntent"], placeholder: "Incoming call"))
        #endif
        return categories
    }

    /// A category whose body reads `placeholder` when the system hides previews. The Watch
    /// shows what the iPhone decided, so it has no placeholder of its own.
    private static func category(_ identifier: String, actions: [UNNotificationAction], intents: [String], placeholder: String) -> UNNotificationCategory {
        #if os(watchOS)
        UNNotificationCategory(identifier: identifier, actions: actions, intentIdentifiers: intents, options: [])
        #else
        UNNotificationCategory(identifier: identifier, actions: actions, intentIdentifiers: intents,
                               hiddenPreviewsBodyPlaceholder: placeholder, options: [])
        #endif
    }
}
