import AppIntents
import SwiftUI
#if os(iOS)
import UIKit
#endif

// App Shortcuts and Home Screen quick actions (gap audit L6): Show My Code and New Chat,
// Mycel's most common starts. Both open the app at the matching sheet.

struct ShowMyCodeIntent: AppIntent {
    static let title: LocalizedStringResource = "Show My Code"
    static let description = IntentDescription("Shows your Mycel code, so someone can add you.")
    static let openAppWhenRun = true

    @MainActor
    func perform() async throws -> some IntentResult {
        QuickAction.showMyCode.run()
        return .result()
    }
}

struct NewChatIntent: AppIntent {
    static let title: LocalizedStringResource = "New Chat"
    static let description = IntentDescription("Starts a new chat in Mycel.")
    static let openAppWhenRun = true

    @MainActor
    func perform() async throws -> some IntentResult {
        QuickAction.newChat.run()
        return .result()
    }
}

struct MycelShortcuts: AppShortcutsProvider {
    static var appShortcuts: [AppShortcut] {
        AppShortcut(intent: ShowMyCodeIntent(),
                    phrases: ["Show my \(.applicationName) code", "Show my code in \(.applicationName)"],
                    shortTitle: "Show My Code", systemImageName: "qrcode")
        AppShortcut(intent: NewChatIntent(),
                    phrases: ["New \(.applicationName) chat", "Start a chat in \(.applicationName)"],
                    shortTitle: "New Chat", systemImageName: "square.and.pencil")
    }
}

/// What a shortcut, a quick action or a `mycel://` link asks the app to open.
enum QuickAction: String {
    case showMyCode = "com.atullal.mycel.native.show-code"
    case newChat = "com.atullal.mycel.native.new-chat"

    @MainActor
    func run() {
        let shell = ShellState.shared
        switch self {
        case .showMyCode: shell.invite(.mine)
        case .newChat: shell.compose(model: ChatsModel.shared)
        }
    }

    #if os(iOS)
    /// The Home Screen quick actions, set each launch so their titles follow the app.
    @MainActor
    static func install() {
        UIApplication.shared.shortcutItems = [
            UIApplicationShortcutItem(type: Self.newChat.rawValue, localizedTitle: "New Chat", localizedSubtitle: nil,
                                      icon: UIApplicationShortcutIcon(systemImageName: "square.and.pencil")),
            UIApplicationShortcutItem(type: Self.showMyCode.rawValue, localizedTitle: "Show My Code", localizedSubtitle: nil,
                                      icon: UIApplicationShortcutIcon(systemImageName: "qrcode")),
        ]
    }
    #endif
}

#if os(iOS)
/// Receives Home Screen quick actions for the SwiftUI window scene. A cold launch hands the
/// action over in the connection options; a warm one through `performActionFor`.
final class QuickActionSceneDelegate: NSObject, UIWindowSceneDelegate {
    // Cover each window, including presented sheets, before UIKit captures
    // this scene. No screenshots of the underlying conversation are created.
    private var snapshotCovers: [UIView] = []

    func sceneDidEnterBackground(_ scene: UIScene) {
        guard let scene = scene as? UIWindowScene, snapshotCovers.isEmpty else { return }
        for window in scene.windows where !window.isHidden && window.windowLevel == .normal {
            let cover = UIView(frame: window.bounds)
            cover.backgroundColor = .black
            cover.autoresizingMask = [.flexibleWidth, .flexibleHeight]
            let title = UILabel()
            title.text = "Mycel"
            title.textColor = .white
            title.font = .preferredFont(forTextStyle: .largeTitle)
            title.textAlignment = .center
            title.frame = cover.bounds
            title.autoresizingMask = [.flexibleWidth, .flexibleHeight]
            cover.addSubview(title)
            window.addSubview(cover)
            snapshotCovers.append(cover)
        }
    }

    func sceneWillEnterForeground(_ scene: UIScene) {
        for cover in snapshotCovers { cover.removeFromSuperview() }
        snapshotCovers.removeAll()
    }

    func sceneDidDisconnect(_ scene: UIScene) { sceneWillEnterForeground(scene) }

    func scene(_ scene: UIScene, willConnectTo session: UISceneSession, options: UIScene.ConnectionOptions) {
        guard let item = options.shortcutItem else { return }
        Task { @MainActor in
            // Let the profile open before raising a sheet over it.
            for _ in 0..<50 where ChatsModel.shared.profile == nil { try? await Task.sleep(nanoseconds: 200_000_000) }
            guard ChatsModel.shared.profile != nil else { return }
            QuickAction(rawValue: item.type)?.run()
        }
    }

    func windowScene(_ windowScene: UIWindowScene, performActionFor shortcutItem: UIApplicationShortcutItem,
                     completionHandler: @escaping (Bool) -> Void) {
        let action = QuickAction(rawValue: shortcutItem.type)
        Task { @MainActor in
            action?.run()
            completionHandler(action != nil)
        }
    }
}
#endif
