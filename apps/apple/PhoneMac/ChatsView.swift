import SwiftUI

/// The main window (DESIGN.md §8): on the Mac and a wide iPad, Chats as a sidebar
/// beside the open chat; on iPhone a stack, Chats then a chat. No tabs, no rail. First
/// run, header sheets and alerts hang off it.
struct ChatsView: View {
    @EnvironmentObject private var model: ChatsModel
    @EnvironmentObject private var shell: ShellState
    @Environment(\.scenePhase) private var phase
    #if os(iOS)
    @Environment(\.horizontalSizeClass) private var sizeClass
    #endif
    @State private var retry = 0
    /// Profiles (by id) whose owner has confirmed a display name on this device.
    @AppStorage("mycel.shell.namedProfiles") private var namedProfiles = ""
    @AppStorage("mycel.shell.sidebarWidth") private var sidebarWidth: Double = Theme.Size.sidebarIdeal

    private var needsName: Bool {
        guard let profile = model.profile else { return false }
        #if DEBUG
        if ProcessInfo.processInfo.environment["MYCEL_DEBUG_NAMED"] == "1" { return false }
        #endif
        if shell.namedThisLaunch.contains(profile.id) || TestProfileNames.isNamed(profile.id) { return false }
        return model.chats.isEmpty && model.friends.isEmpty
            && !namedProfiles.split(separator: "\n").contains(Substring(profile.id))
    }

    var body: some View {
        Group {
            if needsName, let profile = model.profile {
                ChooseNameView(profile: profile) {
                    if TestProfileNames.active {
                        TestProfileNames.mark(profile.id)
                        shell.namedThisLaunch.insert(profile.id)
                    }
                    else { namedProfiles += (namedProfiles.isEmpty ? "" : "\n") + profile.id }
                }
            } else {
                shellLayout
            }
        }
        .toggleStyle(MycelToggleStyle())
        .task(id: retry) { model.startObserving() }
        .task { await PresenceStore.shared.watch(model) }
        #if DEBUG
        .task { DebugHooks.run(model: model, shell: shell) }
        #endif
        .onChange(of: phase, initial: true) { _, value in
            model.appActive = value == .active
            if value != .active { model.preferences.flush() }
        }
        .callStage()
        .sheet(isPresented: $model.showCompose, onDismiss: { shell.composePath = [] }) {
            ComposeView().environmentObject(model).environmentObject(shell)
        }
        .sheet(isPresented: $shell.showInvite) {
            Group {
                if let profile = model.profile { FriendInviteView(profile: profile, startOn: shell.inviteTab) }
                else { MycelLoader(label: "Opening Mycel").padding(Theme.Space.xxl) }
            }.environmentObject(model).environmentObject(shell)
        }
        .sheet(item: $shell.panel) { panel in
            ShellPanelSheet(panel: panel).environmentObject(model).environmentObject(shell)
        }
        #if os(macOS)
        .onChange(of: model.showMyQR) { _, show in
            // Older entry points still raise this flag; route it to the contact-code sheet.
            if show { shell.invite(.mine); model.showMyQR = false }
        }
        .onChange(of: unreadTotal, initial: true) { _, total in
            NSApp.dockTile.badgeLabel = total > 0 ? (total > 99 ? "99+" : "\(total)") : nil
        }
        #else
        .sheet(isPresented: $shell.showSettings) {
            SettingsRoot().environmentObject(model).environmentObject(shell).presentationDragIndicator(.visible)
        }
        .onChange(of: shell.showSettings) { _, visible in model.profileVisible = visible }
        #endif
        .alert(model.invitation?.title ?? "Add this contact?", isPresented: Binding(
            get: { model.invitation != nil }, set: { if !$0 { model.invitation = nil } }
        ), presenting: model.invitation) { invite in
            Button("Start chat") { Task { await model.confirm(invite) } }
            Button("Cancel", role: .cancel) {}
        } message: { _ in Text("Add this person to your contacts on Mycel.") }
        .alert("Mycel", isPresented: Binding(get: { model.error != nil }, set: { if !$0 { model.error = nil } })) {
            Button("OK") {}
        } message: { Text(model.error ?? "") }
    }

    /// Unread messages across chats that aren't muted, for the Dock badge.
    private var unreadTotal: Int {
        model.chats.filter { !$0.request && !model.preferences.get($0).muted }.reduce(0) { $0 + $1.unread }
    }

    @ViewBuilder private var shellLayout: some View {
        #if os(macOS)
        split.ignoresSafeArea(.container, edges: .top)
        #else
        if sizeClass == .regular { split } else { stack }
        #endif
    }

    /// Sidebar (Chats on surface), a hairline you can drag, then the open chat.
    private var split: some View {
        HStack(spacing: 0) {
            Inbox(retry: { retry += 1 })
                .frame(width: sidebarWidth)
            Hairline(vertical: true)
                .overlay {
                    Color.clear.frame(width: 8).contentShape(Rectangle())
                        .gesture(DragGesture(minimumDistance: 1).onChanged { value in
                            sidebarWidth = min(Theme.Size.sidebarMax,
                                               max(Theme.Size.sidebarMin, sidebarWidth + value.translation.width))
                        })
                        #if os(macOS)
                        .onHover { inside in if inside { NSCursor.resizeLeftRight.push() } else { NSCursor.pop() } }
                        #endif
                }
            VStack(spacing: 0) {
                if let call = model.currentCall { CallControls(call: call) }
                detail.frame(maxWidth: .infinity, maxHeight: .infinity)
            }
        }
        .background(Theme.ground)
    }

    #if os(iOS)
    /// iPhone: Chats, then a chat pushed over it. No tab bar and no bottom bar.
    private var stack: some View {
        NavigationStack {
            Inbox(retry: { retry += 1 })
                .navigationDestination(item: $shell.folder) { folder in
                    FolderView(folder: folder).toolbar(.hidden, for: .navigationBar)
                }
                .navigationDestination(item: $model.selection) { _ in
                    detail.toolbar(.hidden, for: .navigationBar)
                }
        }
        .safeAreaInset(edge: .top, spacing: 0) {
            if let call = model.currentCall { CallControls(call: call) }
        }
    }
    #endif

    @ViewBuilder private var detail: some View {
        if let chat = model.chats.first(where: { $0.matches(model.selection) }) {
            ConversationView(chat: chat).id(chat.stableID)
        } else if let folder = shell.folder {
            FolderView(folder: folder)
        } else {
            ShellEmptyState()
        }
    }
}

#if os(iOS)
/// The custom headers hide the navigation bar; keep the edge swipe back working.
extension UINavigationController: @retroactive UIGestureRecognizerDelegate {
    override open func viewDidLoad() {
        super.viewDidLoad()
        interactivePopGestureRecognizer?.delegate = self
    }
    public func gestureRecognizerShouldBegin(_ gestureRecognizer: UIGestureRecognizer) -> Bool {
        viewControllers.count > 1
    }
}
#endif

// MARK: - Folders: message requests and archived chats

extension InboxFolder {
    /// Whether a chat currently belongs in this folder.
    @MainActor func holds(_ chat: Chat, _ preferences: ChatPreferencesStore) -> Bool {
        self == .requests ? chat.request : !chat.request && preferences.get(chat).archived
    }
}

/// Message requests or archived chats, in the detail pane (desktop) or pushed (iPhone).
struct FolderView: View {
    let folder: InboxFolder
    @EnvironmentObject private var model: ChatsModel
    @EnvironmentObject private var shell: ShellState

    private var chats: [Chat] { model.chats.filter { folder.holds($0, model.preferences) } }

    var body: some View {
        VStack(alignment: .leading, spacing: 0) {
            HStack(spacing: Theme.Space.s) {
                Button { shell.folder = nil } label: { Label("Back to Chats", systemImage: "chevron.left") }
                    .font(.system(size: 20, weight: .medium))
                    .buttonStyle(QuietIconButtonStyle(tint: Theme.ink))
                    .keyboardShortcut(.cancelAction)
                Text(folder.rawValue).mycelType(Theme.Typo.title).foregroundStyle(Theme.ink)
                    .accessibilityAddTraits(.isHeader)
                Spacer()
            }
            .padding(.horizontal, Theme.Space.s)
            .frame(height: Theme.Size.chatHeader)
            if chats.isEmpty {
                EmptyState(symbol: folder == .requests ? "tray" : "archivebox",
                           title: folder == .requests ? "No message requests" : "Nothing archived",
                           message: folder == .requests ? "Messages from people who aren’t in your contacts wait here."
                                : "Archived chats are kept here, out of your main list.")
                    .frame(maxWidth: .infinity, maxHeight: .infinity)
            } else {
                ScrollView {
                    VStack(alignment: .leading, spacing: 0) {
                        VStack(spacing: 0) {
                            ForEach(chats) { chat in
                                Button { model.selection = chat.id } label: { ChatRow(chat: chat, ring: Theme.fill) }
                                    .buttonStyle(ChatRowButtonStyle(hairline: chat.id != chats.last?.id))
                                    .contextMenu { if !chat.request { ChatPreferenceActions(chat: chat) } }
                            }
                        }
                        .environment(\.onFill, true)
                        .background(Theme.fill, in: RoundedRectangle(cornerRadius: Theme.Radius.card, style: .continuous))
                        Text(footer).font(.system(size: pd(13, 12))).foregroundStyle(Theme.ink3)
                            .padding(.horizontal, Theme.Space.l).padding(.top, Theme.Space.s)
                    }
                    .frame(maxWidth: 560).padding(Theme.Space.l).frame(maxWidth: .infinity)
                }
            }
        }
        .background(Theme.ground)
    }

    private var footer: String {
        if folder == .requests { return "Open a request to choose whether to reply." }
        #if os(macOS)
        return "Control-click a chat to move it back to Chats."
        #else
        return "Touch and hold a chat to move it back to Chats."
        #endif
    }
}

// MARK: - First run

/// Paper "Choose your name": confirm the name friends will see.
private struct ChooseNameView: View {
    let profile: Profile
    let done: () -> Void
    @EnvironmentObject private var model: ChatsModel
    @State private var name: String
    @State private var busy = false
    @State private var error: String?
    @FocusState private var focused: Bool

    init(profile: Profile, done: @escaping () -> Void) {
        self.profile = profile
        self.done = done
        // SCREENS.md §1: the field starts empty, never a device or placeholder name.
        _name = State(initialValue: "")
    }

    private var trimmed: String { name.trimmingCharacters(in: .whitespacesAndNewlines) }

    /// Onboarding (SCREENS.md §1): true black, the lockup at 96, a headline, one line of
    /// body, the name field with a helper, and Continue.
    var body: some View {
        VStack(spacing: 0) {
            Spacer(minLength: Theme.Space.xl)
            MycelLockup(height: 96, onBlack: true)
            VStack(spacing: Theme.Space.m) {
                Text("Messages that go from device to device")
                    .mycelType(Theme.Typo.display).foregroundStyle(Color.white)
                Text("No accounts and no servers. Your chats live on your devices and travel nearby or over the internet.")
                    .mycelType(Theme.Typo.body).foregroundStyle(Theme.onBlack2)
            }
            .multilineTextAlignment(.center).frame(maxWidth: 400)
            .fixedSize(horizontal: false, vertical: true)
            .padding(.top, Theme.Space.xl)
            Spacer(minLength: Theme.Space.xl)
            VStack(alignment: .leading, spacing: Theme.Space.s) {
                TextField("Your name", text: $name).mycelField().focused($focused)
                    .onSubmit(save).disabled(busy)
                    .onChange(of: name) { _, _ in error = nil }
                    .accessibilityLabel("Your name")
                    .accessibilityIdentifier("nameField")
                Text(error ?? "Only people you add see this name. You can change it later.")
                    .mycelType(Theme.Typo.meta).foregroundStyle(error == nil ? Theme.onBlack2 : Theme.danger)
                    .padding(.horizontal, Theme.Space.xs)
                Button(action: save) {
                    if busy { MycelLoader(scale: .small) } else { Text("Continue") }
                }
                .buttonStyle(PrimaryButtonStyle(fullWidth: true, onBlack: true))
                .keyboardShortcut(.defaultAction)
                .allowsHitTesting(!busy)
                .padding(.top, Theme.Space.m)
            }
            .frame(maxWidth: 400)
        }
        .padding(.horizontal, Theme.Space.xl).padding(.vertical, Theme.Space.xxl)
        .frame(maxWidth: .infinity, maxHeight: .infinity)
        .environment(\.colorScheme, .dark)
        .background(Theme.brandGround)
        #if os(macOS)
        // Phones wait for a tap before showing the keyboard (SCREENS.md §1).
        .onAppear { focused = true }
        #endif
    }

    private func save() {
        guard !busy else { return }
        guard !trimmed.isEmpty else { error = "Enter your name"; return }
        busy = true
        Task {
            defer { busy = false }
            do {
                if trimmed != model.profile?.name {
                    let _: Profile = try await model.engine.call("set_name", ["name": trimmed])
                    try await model.refresh()
                }
                done()
            } catch { self.error = error.localizedDescription }
        }
    }
}

// MARK: - New message

/// Paper "New message": find a person, start a group, add someone nearby or with a contact code.
struct ComposeView: View {
    @EnvironmentObject private var model: ChatsModel
    @EnvironmentObject private var shell: ShellState
    @Environment(\.dismiss) private var dismiss
    @State private var query = ""
    @State private var busy = false
    @State private var error: String?
    @State private var addingCode = false

    private var contacts: [Friend] {
        let q = query.trimmingCharacters(in: .whitespacesAndNewlines)
        return q.isEmpty ? model.friends : model.friends.filter { $0.name.localizedCaseInsensitiveContains(q) }
    }

    var body: some View {
        NavigationStack(path: $shell.composePath) {
            VStack(alignment: .leading, spacing: 0) {
                SheetHeaderRow(title: "New chat", cancel: { dismiss() })
                SearchField(text: $query, prompt: "Find a person")
                    .padding(.horizontal, Theme.Space.l).padding(.bottom, Theme.Space.s)
                ScrollView {
                    VStack(alignment: .leading, spacing: 0) {
                        if query.isEmpty {
                            NavigationLink(value: ComposeRoute.group) {
                                ComposeActionRow(icon: "person.2", title: "New group chat")
                            }
                            .buttonStyle(.plain).disabled(model.friends.isEmpty)
                            Button { addingCode = true } label: {
                                ComposeActionRow(icon: "link", title: "Add someone by code")
                            }
                            .buttonStyle(.plain).disabled(model.profile == nil)
                            NavigationLink(value: ComposeRoute.nearby) {
                                ComposeActionRow(icon: "dot.radiowaves.left.and.right", title: "Find people nearby",
                                                 detail: "On the same Wi‑Fi or close by")
                            }
                            .buttonStyle(.plain)
                        }
                        SectionLabel("Contacts")
                        if contacts.isEmpty {
                            Text(model.friends.isEmpty
                                 ? "Add someone with their code, or find them nearby, to start a chat."
                                 : "No matches")
                                .mycelType(Theme.Typo.preview).foregroundStyle(Theme.ink2)
                                .padding(.horizontal, Theme.Space.l).padding(.vertical, Theme.Space.s)
                                .fixedSize(horizontal: false, vertical: true)
                        }
                        ForEach(contacts) { friend in
                            Button { open(friend) } label: {
                                ContactRow(friend: friend,
                                           detail: friend.awaitingKeys ? "Waiting to connect" : nil) {
                                    if !friend.awaitingKeys { Disclosure() }
                                }
                            }
                            .buttonStyle(ChatRowButtonStyle(hairline: friend.id != contacts.last?.id))
                            .disabled(busy || friend.awaitingKeys)
                            .accessibilityHint(friend.awaitingKeys ? "Waiting to connect" : "Opens a chat")
                        }
                        if let error {
                            Text(error).font(Theme.meta).foregroundStyle(Theme.danger)
                                .padding(.horizontal, Theme.Space.l).padding(.top, Theme.Space.s)
                        }
                    }
                    .padding(.bottom, Theme.Space.l)
                }
                if busy { MycelLoader(scale: .small).frame(maxWidth: .infinity).padding(.bottom, Theme.Space.m) }
            }
            .background(Theme.raised)
            #if os(iOS)
            .toolbar(.hidden, for: .navigationBar)
            #endif
            .navigationDestination(for: ComposeRoute.self) { route in
                switch route {
                case .group: NewGroupView()
                case .nearby: NearbyRoot(onUseCode: { addingCode = true })
                }
            }
        }
        .sheet(isPresented: $addingCode) {
            if let profile = model.profile {
                FriendInviteView(profile: profile, startOn: .enter).environmentObject(model).environmentObject(shell)
            }
        }
        #if os(macOS)
        .frame(minWidth: 440, idealWidth: 480, minHeight: 520, idealHeight: 560)
        #else
        .presentationDragIndicator(.visible)
        .presentationCornerRadius(Theme.Radius.sheet)
        .presentationBackground(Theme.raised)
        #endif
    }

    private func open(_ friend: Friend) {
        busy = true
        error = nil
        Task {
            defer { busy = false }
            do {
                shell.folder = nil
                try await model.openChat(friend)
            } catch { self.error = error.localizedDescription }
        }
    }
}

/// An action in New chat: icon tile, title, optional detail, chevron.
private struct ComposeActionRow: View {
    let icon: String
    let title: String
    var detail: String? = nil
    @Environment(\.isEnabled) private var enabled
    var body: some View {
        HStack(spacing: ChatRow.gap) {
            Image(systemName: icon).font(.system(size: pd(18, 15), weight: .medium)).foregroundStyle(Theme.accent)
                .frame(width: ChatRow.avatar, height: ChatRow.avatar)
                .background(Theme.accentSoft, in: Circle())
            VStack(alignment: .leading, spacing: 2) {
                Text(title).mycelType(Theme.Typo.name).foregroundStyle(Theme.ink)
                if let detail { Text(detail).mycelType(Theme.Typo.preview).foregroundStyle(Theme.ink2) }
            }
            Spacer()
            Disclosure()
        }
        .padding(.horizontal, ChatRow.inset).frame(minHeight: pd(64, 52))
        .contentShape(Rectangle())
        .opacity(enabled ? 1 : 0.4)
        .modifier(SidebarRowBackground(selected: false, radius: 0))
    }
}

/// A sheet's header row without the scaffold: the title centred, "Cancel" leading and an
/// optional trailing action, both in 88 slots (DESIGN.md §7.12).
struct SheetHeaderRow: View {
    let title: String
    var cancel: (() -> Void)? = nil
    var actionTitle = "Done"
    var action: (() -> Void)? = nil
    var body: some View {
        ZStack {
            Text(title).mycelType(Theme.Typo.title).foregroundStyle(Theme.ink).lineLimit(2)
                .multilineTextAlignment(.center).fixedSize(horizontal: false, vertical: true)
                .accessibilityAddTraits(.isHeader).padding(.horizontal, 88)
            HStack(spacing: 0) {
                Group {
                    if let cancel {
                        Button("Cancel", action: cancel).font(Theme.Typo.body.font).foregroundStyle(Theme.accent)
                            .keyboardShortcut(.cancelAction).accessibilityLabel("Close")
                    }
                }.frame(width: 88, alignment: .leading)
                Spacer(minLength: 0)
                Group {
                    if let action {
                        Button(actionTitle, action: action).font(Theme.Typo.title.font).foregroundStyle(Theme.accent)
                    }
                }.frame(width: 88, alignment: .trailing)
            }
            .buttonStyle(.plain)
        }
        .padding(.horizontal, Theme.Space.l)
        .padding(.top, pd(Theme.Space.m, 0))
        .frame(minHeight: 56)
    }
}

/// Throwaway test profiles (MYCEL_TEST_PROFILE) record "name confirmed" in a marker file
/// in the temporary directory, which survives the relaunches UI tests make, instead of in
/// `mycel.shell.namedProfiles`, so test runs leave nothing in the app's defaults.
enum TestProfileNames {
    static var active: Bool { ProcessInfo.processInfo.environment["MYCEL_TEST_PROFILE"] != nil }
    private static func marker(_ id: String) -> URL {
        FileManager.default.temporaryDirectory.appendingPathComponent("mycel-named-" + id)
    }
    static func isNamed(_ id: String) -> Bool {
        active && FileManager.default.fileExists(atPath: marker(id).path)
    }
    static func mark(_ id: String) {
        FileManager.default.createFile(atPath: marker(id).path, contents: Data())
    }
}
