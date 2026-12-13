import SwiftUI
#if os(macOS)
import AppKit
#endif

// The app shell (DESIGN.md §1.5, §8; Paper "Mycel · Moodboard", board 08): no tabs and
// no rail. Chats is the one screen. On iPhone it is a stack (Chats, then a chat); on the
// Mac and on a wide iPad, a sidebar with Chats beside the open chat, chat info as an
// inspector. The you menu (SCREENS.md §2.1) opens message requests, archived chats,
// linked devices, your code and Settings; New chat reaches contacts and Nearby. Nearby
// also shows as a row of avatars at the top of Chats when someone is in range.

/// The screens opened as sheets over Chats: Nearby (from the Nearby row) and Contacts
/// (from the Mac's View menu).
enum ShellPanel: String, Identifiable, CaseIterable {
    case nearby, contacts
    var id: Self { self }
    var title: String {
        switch self {
        case .nearby: "Nearby"
        case .contacts: "Contacts"
        }
    }
}

// MARK: - Presence

/// Who is reachable right now, for avatars, rows and the Nearby row. Reads `list_contacts`
/// (each contact's `nearby` and `online`), `list_nearby` and `network_status` every few
/// seconds while the chats window is open.
@MainActor
final class PresenceStore: ObservableObject {
    static let shared = PresenceStore()
    struct NearbyPerson: Decodable, Identifiable, Equatable {
        let id: String
        let name: String
        let isContact: Bool
    }
    @Published private(set) var people: [String: PeerPresence] = [:]
    /// Everyone in range right now, contacts first (the Nearby row).
    @Published private(set) var nearby: [NearbyPerson] = []
    /// People nearby who aren't contacts yet.
    var newNearby: Int { nearby.filter { !$0.isContact }.count }
    /// Devices connected right now.
    @Published private(set) var onlineCount = 0
    /// False until the first `list_contacts` answer, so "Not reachable" never flashes at launch.
    @Published private(set) var loaded = false
    private var watchers = 0

    func presence(of id: String) -> PeerPresence? { people[id] }

    /// The other person's presence in a one-to-one chat; group chats have none.
    func presence(for chat: Chat) -> PeerPresence? {
        guard chat.direct, let other = chat.members.first(where: { !$0.isMe && $0.role != "keeper" }) else { return nil }
        return people[other.id]
    }

    /// Polls until the calling view's task is cancelled. Several views may watch at once;
    /// only the first polls.
    func watch(_ model: ChatsModel, every seconds: Double = 3) async {
        watchers += 1
        defer { watchers -= 1 }
        guard watchers == 1 else {
            while !Task.isCancelled { try? await Task.sleep(nanoseconds: 1_000_000_000) }
            return
        }
        while !Task.isCancelled {
            await load(model)
            try? await Task.sleep(nanoseconds: UInt64(seconds * 1_000_000_000))
        }
    }

    func load(_ model: ChatsModel) async {
        struct Reach: Decodable { let id: String; let nearby: Bool?; let online: Bool? }
        struct Net: Decodable { let onlinePeers: [String] }
        if let contacts: [Reach] = try? await model.engine.call("list_contacts") {
            var next: [String: PeerPresence] = [:]
            for person in contacts {
                if person.nearby == true { next[person.id] = .nearby }
                else if person.online == true { next[person.id] = .online }
            }
            if next != people { people = next }
            if !loaded { loaded = true }
        }
        if var found: [NearbyPerson] = try? await model.engine.call("list_nearby") {
            #if DEBUG
            // Design snapshots show only the test profiles, not real devices on the network.
            if DebugHooks.reviewing { found.removeAll { !$0.isContact } }
            #endif
            let sorted = found.sorted { ($0.isContact ? 0 : 1, $0.name) < ($1.isContact ? 0 : 1, $1.name) }
            if sorted != nearby { nearby = sorted }
        }
        if let network: Net = try? await model.engine.call("network_status"),
           network.onlinePeers.count != onlineCount {
            onlineCount = network.onlinePeers.count
        }
    }
}

// MARK: - Sheets opened from the Chats header

/// Whether a view is showing inside a header sheet (so it can drop its own title).
private struct InShellPanelKey: EnvironmentKey { static let defaultValue = false }
extension EnvironmentValues {
    var inShellPanel: Bool {
        get { self[InShellPanelKey.self] }
        set { self[InShellPanelKey.self] = newValue }
    }
}

/// What each header sheet shows.
struct ShellPanelContent: View {
    let panel: ShellPanel
    @EnvironmentObject private var shell: ShellState
    var body: some View {
        switch panel {
        case .nearby: NearbyRoot(onUseCode: { shell.invite(.enter) })
        case .contacts: ContactsRoot()
        }
    }
}

/// A sheet (DESIGN.md §7.12): raised, a 56 header with the title centred and a quiet
/// "Done" in an 88 slot, then the content on the pearl ground.
struct ShellPanelSheet: View {
    let panel: ShellPanel
    @EnvironmentObject private var shell: ShellState

    var body: some View {
        SheetScaffold(title: panel.title, done: { shell.panel = nil }) {
            ShellPanelContent(panel: panel)
                .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .top)
        }
        .environment(\.inShellPanel, true)
    }
}

/// The sheet header and body shared by every sheet: grabber room on phones, the title
/// in title type centred between two 88 slots, the leading quiet "Cancel" (regular) and
/// the trailing quiet action (semibold).
struct SheetScaffold<Content: View>: View {
    let title: String
    var cancel: (() -> Void)? = nil
    var actionTitle = "Done"
    var actionEnabled = true
    var done: (() -> Void)? = nil
    @ViewBuilder var content: Content

    var body: some View {
        VStack(spacing: 0) {
            ZStack {
                Text(title).mycelType(Theme.Typo.title).foregroundStyle(Theme.ink).lineLimit(2)
                    .multilineTextAlignment(.center).fixedSize(horizontal: false, vertical: true)
                    .accessibilityAddTraits(.isHeader)
                    .padding(.horizontal, 88)
                HStack(spacing: 0) {
                    Group {
                        if let cancel {
                            Button("Cancel", action: cancel)
                                .font(Theme.Typo.body.font).foregroundStyle(Theme.accent)
                                .keyboardShortcut(.cancelAction)
                        }
                    }
                    .frame(width: 88, alignment: .leading)
                    Spacer(minLength: 0)
                    Group {
                        if let done {
                            Button(actionTitle, action: done)
                                .font(Theme.Typo.title.font).foregroundStyle(Theme.accent)
                                .disabled(!actionEnabled).opacity(actionEnabled ? 1 : 0.4)
                                .keyboardShortcut(cancel == nil ? .cancelAction : .defaultAction)
                        }
                    }
                    .frame(width: 88, alignment: .trailing)
                }
                .buttonStyle(.plain)
            }
            .padding(.horizontal, Theme.Space.l)
            .padding(.top, pd(Theme.Space.m, 0))
            .frame(minHeight: 56)
            content
        }
        .background(Theme.raised)
        .environment(\.pageGround, Theme.raised)
        #if os(macOS)
        .frame(minWidth: 440, idealWidth: 460, minHeight: 540, idealHeight: 620)
        #else
        .presentationDragIndicator(.visible)
        .presentationCornerRadius(Theme.Radius.sheet)
        .presentationBackground(Theme.raised)
        #endif
    }
}

// MARK: - Empty chat pane

/// The detail pane with no chat open, or first run (DESIGN.md §7.13): the lockup, "No
/// chats yet", one sentence and "Start a chat".
struct ShellEmptyState: View {
    @EnvironmentObject private var model: ChatsModel
    @EnvironmentObject private var shell: ShellState

    var body: some View {
        Group {
            if model.profile == nil {
                MycelLoader(scale: .large)
            } else if model.chats.isEmpty {
                EmptyState(lockup: true, title: "No chats yet",
                           message: "Add someone by their code, or meet nearby and swap codes in person.") {
                    Button("Start a chat") { shell.compose(model: model) }
                        .buttonStyle(PrimaryButtonStyle())
                        .keyboardShortcut(.defaultAction)
                }
            } else {
                EmptyState(symbol: "bubble.left.and.bubble.right", title: "No chat open",
                           message: "Choose a chat from the list, or start a new one.")
            }
        }
        .frame(maxWidth: .infinity, maxHeight: .infinity)
        .background(Theme.ground)
    }
}

// MARK: - Window dragging (Mac)

#if os(macOS)
/// With the title bar hidden, empty header space moves the window, and a double-click
/// zooms it, as the title bar did.
struct WindowDragArea: NSViewRepresentable {
    final class DragView: NSView {
        override var mouseDownCanMoveWindow: Bool { true }
        override func mouseDown(with event: NSEvent) {
            if event.clickCount == 2 { window?.performZoom(nil) } else { window?.performDrag(with: event) }
        }
    }
    func makeNSView(context: Context) -> NSView { DragView() }
    func updateNSView(_ nsView: NSView, context: Context) {}
}
#endif
