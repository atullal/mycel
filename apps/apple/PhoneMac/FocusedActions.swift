import SwiftUI

// What the Chat and Message menus act on (hig-audit, Mac › Menu bar). The open chat
// publishes `ChatActions` for its scene; the focused bubble publishes `MessageActions`.
// The menus live in MycelApp's commands, on the Mac and on iPad with a keyboard.

/// The open chat's menu actions. `nil` closures disable their items.
struct ChatActions {
    var find: () -> Void
    var findNext: (() -> Void)? = nil
    var findPrevious: (() -> Void)? = nil
    /// Whether chat info is showing, and the toggle for Show/Hide Chat Info.
    var infoShown: Bool
    var toggleInfo: () -> Void
    var voiceCall: (() -> Void)? = nil
    var videoCall: (() -> Void)? = nil
}

/// The focused message's menu actions. `nil` closures disable their items.
struct MessageActions {
    var reply: (() -> Void)? = nil
    var react: (() -> Void)? = nil
    var edit: (() -> Void)? = nil
    var forward: (() -> Void)? = nil
    var copy: (() -> Void)? = nil
    var info: (() -> Void)? = nil
    var delete: (() -> Void)? = nil
}

private struct ChatActionsKey: FocusedValueKey { typealias Value = ChatActions }
private struct MessageActionsKey: FocusedValueKey { typealias Value = MessageActions }

extension FocusedValues {
    var chatActions: ChatActions? {
        get { self[ChatActionsKey.self] }
        set { self[ChatActionsKey.self] = newValue }
    }
    var messageActions: MessageActions? {
        get { self[MessageActionsKey.self] }
        set { self[MessageActionsKey.self] = newValue }
    }
}
