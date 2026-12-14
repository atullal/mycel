import SwiftUI
#if os(iOS)
import UIKit
#else
import AppKit
#endif

/// Opens Mycel's page in the system settings for a permission it was denied (SCREENS.md
/// §11). iPhone and iPad have one page for every permission; the Mac opens the matching
/// Privacy & Security pane.
enum SystemSettingsLink {
    enum Permission { case camera, microphone, localNetwork, bluetooth, photos, notifications }

    /// The settings app's name, for copy such as "Allow it in Settings".
    static var settingsName: String {
        #if os(macOS)
        "System Settings"
        #else
        "Settings"
        #endif
    }

    static func url(for permission: Permission) -> URL? {
        #if os(iOS)
        if permission == .notifications { return URL(string: UIApplication.openNotificationSettingsURLString) }
        return URL(string: UIApplication.openSettingsURLString)
        #else
        let anchor: String
        switch permission {
        case .camera: anchor = "Privacy_Camera"
        case .microphone: anchor = "Privacy_Microphone"
        case .localNetwork: anchor = "Privacy_LocalNetwork"
        case .bluetooth: anchor = "Privacy_Bluetooth"
        case .photos: anchor = "Privacy_Photos"
        case .notifications:
            let id = Bundle.main.bundleIdentifier ?? ""
            return URL(string: "x-apple.systempreferences:com.apple.Notifications-Settings.extension?id=\(id)")
        }
        return URL(string: "x-apple.systempreferences:com.apple.preference.security?\(anchor)")
        #endif
    }

    @MainActor
    static func open(_ permission: Permission) {
        guard let url = url(for: permission) else { return }
        #if os(iOS)
        UIApplication.shared.open(url)
        #else
        NSWorkspace.shared.open(url)
        #endif
    }
}

/// The **Open Settings** button for a denied permission. Styled by the caller.
struct OpenSystemSettingsButton: View {
    let permission: SystemSettingsLink.Permission

    var body: some View {
        Button("Open Settings") { SystemSettingsLink.open(permission) }
            .accessibilityHint("Opens Mycel’s page in \(SystemSettingsLink.settingsName)")
    }
}
