import SwiftUI

/// Something the core wants the user to know (`list_notices`). Dismissing one
/// sends the same value back to `dismiss_notice`.
enum CoreNotice: Decodable, Hashable, Identifiable {
    case identityReplaced(keptIn: String)
    case networkModeReset
    case recordsSetAside(count: UInt64)
    case storageFailing(error: String)
    case other(String)

    private enum Keys: String, CodingKey { case kind, keptIn, count, error }

    init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: Keys.self)
        let kind = try c.decode(String.self, forKey: .kind)
        switch kind {
        case "identityReplaced": self = .identityReplaced(keptIn: (try? c.decode(String.self, forKey: .keptIn)) ?? "")
        case "networkModeReset": self = .networkModeReset
        case "recordsSetAside": self = .recordsSetAside(count: (try? c.decode(UInt64.self, forKey: .count)) ?? 0)
        case "storageFailing": self = .storageFailing(error: (try? c.decode(String.self, forKey: .error)) ?? "")
        default: self = .other(kind)
        }
    }

    var id: String {
        switch self {
        case .identityReplaced: "identityReplaced"
        case .networkModeReset: "networkModeReset"
        case .recordsSetAside: "recordsSetAside"
        case .storageFailing: "storageFailing"
        case .other(let kind): kind
        }
    }

    /// The JSON the core expects back in `dismiss_notice`.
    var argument: [String: Any] {
        switch self {
        case .identityReplaced(let keptIn): ["kind": "identityReplaced", "keptIn": keptIn]
        case .networkModeReset: ["kind": "networkModeReset"]
        case .recordsSetAside(let count): ["kind": "recordsSetAside", "count": count]
        case .storageFailing(let error): ["kind": "storageFailing", "error": error]
        case .other(let kind): ["kind": kind]
        }
    }

    /// A failing disk can't be dismissed: it clears when saving works again.
    var dismissible: Bool { if case .storageFailing = self { false } else { true } }
    var isProblem: Bool { if case .storageFailing = self { true } else { false } }

    var icon: String {
        switch self {
        case .storageFailing: "externaldrive.badge.exclamationmark"
        case .networkModeReset: "wifi"
        case .identityReplaced: "person.crop.circle.badge.exclamationmark"
        case .recordsSetAside: "tray.full"
        case .other: "info.circle"
        }
    }

    var title: String {
        switch self {
        case .storageFailing: "Storage problem"
        case .networkModeReset: "Using local connections"
        case .identityReplaced: "New identity on this device"
        case .recordsSetAside: "Some history couldn't be read"
        case .other: "Mycel needs your attention"
        }
    }

    var message: String {
        switch self {
        case .storageFailing:
            "Mycel couldn't save your latest changes. Check the space available on this device. The warning clears when saving works again."
        case .networkModeReset:
            "Mycel couldn't read your saved connection mode. Choose how this device should connect."
        case .identityReplaced(let keptIn):
            "This profile came from another device, so Mycel started a new identity here. Share your new contact code with your contacts."
                + (keptIn.isEmpty ? "" : " Your old profile is kept in \(keptIn).")
        case .recordsSetAside(let count):
            "\(count) saved \(count == 1 ? "item" : "items") couldn't be read and \(count == 1 ? "was" : "were") set aside. Some chats may miss history until your contacts' devices send it again."
        case .other:
            "Open Settings for details."
        }
    }
}

extension ChatsModel {
    // settings: notices from the core, for banners anywhere in the app.
    func notices() async throws -> [CoreNotice] { try await engine.call("list_notices") }
    func dismiss(_ notice: CoreNotice) async throws {
        try await engine.action("dismiss_notice", ["notice": notice.argument])
    }
}

/// One notice as a banner: icon, title, one or two sentences, optional action and close button.
/// Reusable by the shell (top of the chat list) and by settings screens.
struct NoticeBanner: View {
    let notice: CoreNotice
    var actionTitle: String? = nil
    var action: (() -> Void)? = nil
    var onDismiss: (() -> Void)? = nil

    var body: some View {
        HStack(alignment: .top, spacing: Theme.Space.m) {
            Image(systemName: notice.icon).font(.system(size: 14, weight: .semibold))
                .foregroundStyle(notice.isProblem ? Theme.danger : Theme.accent)
                .frame(width: 22).padding(.top, 1)
            VStack(alignment: .leading, spacing: Theme.Space.xs) {
                Text(notice.title).font(Theme.bodyStrong)
                    .foregroundStyle(notice.isProblem ? Theme.danger : Theme.ink)
                Text(notice.message).font(Theme.meta).foregroundStyle(Theme.ink2)
                    .fixedSize(horizontal: false, vertical: true)
                if let actionTitle, let action {
                    Button(actionTitle, action: action).buttonStyle(SecondaryButtonStyle()).padding(.top, Theme.Space.xs)
                }
            }
            Spacer(minLength: 0)
            if notice.dismissible, let onDismiss {
                Button(action: onDismiss) { Image(systemName: "xmark") }
                    .buttonStyle(IconButtonStyle())
                    .help("Dismiss")
                    .accessibilityLabel("Dismiss")
            }
        }
        .padding(Theme.Space.m)
        .background(notice.isProblem ? Theme.dangerSoft : Theme.fill,
                    in: RoundedRectangle(cornerRadius: Theme.Radius.card, style: .continuous))
        .overlay(RoundedRectangle(cornerRadius: Theme.Radius.card, style: .continuous)
            .strokeBorder(notice.isProblem ? Theme.dangerSoft : Theme.lineSoft))
        .accessibilityElement(children: .contain)
    }
}

/// Loads the core's notices and shows each as a NoticeBanner, polling while visible.
/// Drop it at the top of any pane. `onChooseConnection` adds a "Choose" button to the
/// connection-mode notice (e.g. open Settings > Connection); without it the notice only dismisses.
struct NoticesBar: View {
    @EnvironmentObject private var model: ChatsModel
    var hiding: Set<String> = []
    var onChooseConnection: (() -> Void)? = nil
    @State private var notices: [CoreNotice] = []

    var body: some View {
        VStack(spacing: Theme.Space.s) {
            ForEach(notices.filter { !hiding.contains($0.id) }) { notice in
                NoticeBanner(notice: notice,
                             actionTitle: notice == .networkModeReset && onChooseConnection != nil ? "Choose connection" : nil,
                             action: notice == .networkModeReset ? onChooseConnection : nil,
                             onDismiss: { dismiss(notice) })
            }
        }
        .task(id: model.revision) {
            while !Task.isCancelled {
                if let latest = try? await model.notices(), latest != notices {
                    withAnimation(.easeOut(duration: 0.2)) { notices = latest }
                }
                try? await Task.sleep(nanoseconds: 3_000_000_000)
            }
        }
    }

    private func dismiss(_ notice: CoreNotice) {
        withAnimation(.easeOut(duration: 0.2)) { notices.removeAll { $0 == notice } }
        Task {
            do { try await model.dismiss(notice) } catch { model.error = error.localizedDescription }
        }
    }
}
