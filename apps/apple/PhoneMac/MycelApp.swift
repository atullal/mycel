import SwiftUI

/// Where the New message sheet starts.
enum ComposeRoute: Hashable { case group, nearby, groupCode }

/// A list that opens in the conversation pane from the chat list.
enum InboxFolder: String, Identifiable {
    case requests = "Message requests", archived = "Archived chats"
    var id: Self { self }
    var symbol: String { self == .requests ? "envelope" : "archivebox" }
    var title: LocalizedStringKey { self == .requests ? "Message requests" : "Archived chats" }
}

/// Window-level UI state shared by the shell, its menus, the rail and the chat list.
@MainActor
final class ShellState: ObservableObject {
    static let shared = ShellState()
    @Published var folder: InboxFolder?
    /// The sheet open over Chats (Nearby or Contacts), if any.
    @Published var panel: ShellPanel?
    @Published var composePath: [ComposeRoute] = []
    /// The contact-code sheet: show my code, scan or enter someone else's.
    @Published var showInvite = false
    /// Throwaway test profiles (MYCEL_TEST_PROFILE) named this launch. They are never
    /// written to `mycel.shell.namedProfiles`, so test runs leave no ids behind.
    @Published var namedThisLaunch: Set<String> = []
    /// Which tab the contact-code sheet opens on.
    @Published var inviteTab: FriendInviteView.Tab = .mine
    #if os(iOS)
    @Published var showSettings = false
    #else
    // The View menu must also work when the composer owns keyboard focus.
    @Published var sidebarHidden = false
    func toggleSidebar() {
        withAnimation(.mycelEnter) { sidebarHidden.toggle() }
    }
    #endif
    /// A Settings page to open next (You menu › Linked devices, a notice's button).
    /// Settings pushes it, or selects its pane on the Mac, and then clears it.
    @Published var settingsPane: SettingsPane?

    /// Opens a rail panel, or closes it if it is already open (host App.tsx toggle).
    func toggle(_ next: ShellPanel) {
        withAnimation(.easeOut(duration: 0.2)) { panel = panel == next ? nil : next }
    }

    /// Opens a rail panel (closing any other), from a menu or another screen.
    func open(_ next: ShellPanel) {
        withAnimation(.easeOut(duration: 0.2)) { panel = next }
    }

    func invite(_ tab: FriendInviteView.Tab) {
        inviteTab = tab
        showInvite = true
    }

    func compose(_ route: ComposeRoute? = nil, model: ChatsModel) {
        composePath = route.map { [$0] } ?? []
        model.showCompose = true
    }
}

@main
struct MycelApp: App {
    #if os(iOS)
    @UIApplicationDelegateAdaptor(WakeAppDelegate.self) private var wakeDelegate
    #endif
    @StateObject private var model = ChatsModel.shared
    @StateObject private var shell = ShellState.shared

    init() { MycelFonts.register() }

    private var chats: some View {
        Group {
            if model.erased {
                EmptyState(title: "This profile was erased",
                           message: "Mycel has removed your profiles, chats and keys from this device. Quit and reopen Mycel to set it up again.") {
                    #if os(macOS)
                    Button("Reopen Mycel") { AppRestart.relaunch() }.buttonStyle(PrimaryButtonStyle())
                    #endif
                }
                .frame(maxWidth: .infinity, maxHeight: .infinity).background(Theme.surface)
            } else if model.choosingNetwork {
                InitialNetworkChoice()
            } else if model.restartRequired {
                EmptyState(title: "Your profile is ready",
                           message: "Quit and reopen Mycel to use the restored profile. You can check its name in Settings after it opens.") {
                    #if os(macOS)
                    Button("Quit Mycel") { NSApp.terminate(nil) }.buttonStyle(PrimaryButtonStyle())
                    #endif
                }
                .frame(maxWidth: .infinity, maxHeight: .infinity).background(Theme.surface)
            } else {
                #if DEBUG
                if let loader = DebugHooks.loaderFrame {
                    // Review: the loader alone, on the app ground or on black (launch).
                    // ChatsView stays underneath so the debug hooks (snapshot, exit) still run.
                    ChatsView().overlay {
                        ZStack {
                            if loader == "black" { Color.black } else { Theme.ground }
                            if loader == "black" { MycelLoader(onBlack: true) }
                            else { MycelLoader(label: "Opening Mycel") }
                        }
                        .ignoresSafeArea()
                    }
                } else { ChatsView() }
                #else
                ChatsView()
                #endif
            }
        }
            .environmentObject(model)
            .environmentObject(shell)
            .tint(Theme.accent)
            .mycelAppearance()
            .onContinueUserActivity(NSUserActivityTypeBrowsingWeb) { activity in
                if let url = activity.webpageURL { Task { await model.receive(url) } }
            }
            .onOpenURL { url in
                if url.absoluteString == "mycel://profile/qr" {
                    shell.invite(.mine)
                    return
                }
                if url == ShareInbox.sendURL {
                    Task { await ShareOutbox.shared.drain(model) }
                    return
                }
                Task { await model.receive(url) }
            }
    }

    var body: some Scene {
        #if os(macOS)
        WindowGroup("Mycel", id: "chats") {
            chats.frame(minWidth: 760, minHeight: 520)
                .handlesExternalEvents(preferring: ["*"], allowing: ["*"])
        }
        .windowStyle(.hiddenTitleBar)
        .defaultSize(width: 1100, height: 720)
        .commands { ShellCommands(model: model, shell: shell) }

        Settings {
            if model.erased {
                Text("This profile was erased.").padding(Theme.Space.xl)
            } else if model.choosingNetwork {
                Text("Choose your network in the main Mycel window first.").padding(Theme.Space.xl)
            } else {
                SettingsRoot().environmentObject(model).environmentObject(shell).tint(Theme.accent)
            }
        }
        #else
        WindowGroup { chats }
        #endif
    }
}

#if os(macOS)
/// Menu bar commands for the Mac app.
struct ShellCommands: Commands {
    @ObservedObject var model: ChatsModel
    @ObservedObject var shell: ShellState

    var body: some Commands {
        CommandGroup(replacing: .newItem) {
            Button("New Chat") { shell.compose(model: model) }
                .keyboardShortcut("n")
                .disabled(model.profile == nil)
            Button("New Group Chat") { shell.compose(.group, model: model) }
                .keyboardShortcut("n", modifiers: [.command, .shift])
                .disabled(model.friends.isEmpty)
            Divider()
            Button("Add Someone by Code…") { shell.invite(.enter) }
                .disabled(model.profile == nil)
            Button("Show Your Code") { shell.invite(.mine) }
                .keyboardShortcut("i", modifiers: [.command, .shift])
                .disabled(model.profile == nil)
        }
        CommandGroup(after: .sidebar) {
            Button(shell.sidebarHidden ? "Show sidebar" : "Hide sidebar") { shell.toggleSidebar() }
                .keyboardShortcut("s", modifiers: [.control, .command])
            Divider()
            Button("Chats") {
                shell.panel = nil
                shell.sidebarHidden = false
                ShellState.focusChats()
            }
                .keyboardShortcut("0")
            ShowPanelButton(panel: .nearby, title: "Nearby", shell: shell)
            ShowPanelButton(panel: .contacts, title: "Contacts", shell: shell)
                .keyboardShortcut("c", modifiers: [.command, .shift])
            Divider()
        }
    }
}

/// Opens a rail panel in the chats window from the View menu.
private struct ShowPanelButton: View {
    let panel: ShellPanel
    let title: String
    @ObservedObject var shell: ShellState
    var body: some View {
        Button(title) {
            ShellState.focusChats()
            shell.open(panel)
        }
    }
}

extension ShellState {
    /// Brings the chats window forward (menus can run while Settings is in front).
    static func focusChats() {
        if let window = NSApp.windows.first(where: { $0.identifier?.rawValue.hasPrefix("chats") == true && $0.isVisible }) {
            window.makeKeyAndOrderFront(nil)
        }
    }
}
#endif
