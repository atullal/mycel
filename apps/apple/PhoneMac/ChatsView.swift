import SwiftUI

/// The main window (DESIGN.md §8). iPhone: a system navigation stack, Chats then a chat.
/// iPad at regular width and the Mac show Chats as a hideable
/// sidebar beside the open chat; chat info opens in the chat's inspector. First run,
/// header sheets and alerts hang off it.
struct ChatsView: View {
    @EnvironmentObject private var model: ChatsModel
    @EnvironmentObject private var shell: ShellState
    @Environment(\.scenePhase) private var phase
    #if os(iOS)
    @Environment(\.horizontalSizeClass) private var sizeClass
    @State private var columns = NavigationSplitViewVisibility.all
    #endif
    @State private var retry = 0
    /// Profiles (by id) whose owner has finished first run on this device.
    @AppStorage("mycel.shell.namedProfiles") private var namedProfiles = ""

    private var needsOnboarding: Bool {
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
            if needsOnboarding, let profile = model.profile {
                Onboarding(profile: profile) {
                    if TestProfileNames.active {
                        TestProfileNames.mark(profile.id)
                        shell.namedThisLaunch.insert(profile.id)
                    }
                    else { namedProfiles += (namedProfiles.isEmpty ? "" : "\n") + profile.id }
                    model.presentPendingInvitation()
                }
            } else {
                shellLayout.onAppear {
                    if model.profile != nil { model.presentPendingInvitation() }
                }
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
                else { MycelLoader(label: String(localized: "Opening Mycel")).padding(Theme.Space.xxl) }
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
        #else
        .sheet(isPresented: $shell.showSettings) {
            SettingsRoot().environmentObject(model).environmentObject(shell).presentationDragIndicator(.visible)
        }
        .onChange(of: shell.showSettings) { _, visible in model.profileVisible = visible }
        #endif
        .alert("Add This Contact?", isPresented: Binding(
            get: { model.invitation != nil }, set: { if !$0 { model.invitation = nil } }
        ), presenting: model.invitation) { invite in
            Button("Add Contact") { Task { await model.confirm(invite) } }
            Button("Cancel", role: .cancel) {}
        } message: { invite in
            Text("Add \(invite.displayName) to your contacts. You can compare safety codes once you’re connected.")
        }
        .alert("Couldn’t Complete That", isPresented: Binding(get: { model.error != nil }, set: { if !$0 { model.error = nil } })) {
            Button("OK") {}
        } message: { Text(model.error ?? "") }
    }

    @ViewBuilder private var shellLayout: some View {
        #if os(macOS)
        split
        #else
        if sizeClass == .regular { split } else { stack }
        #endif
    }

    /// Mac uses a fixed-width sidebar and a native resizable inspector. The unified
    /// title bar keeps the system window controls and window title. Each column
    /// draws its own controls in the same 52-point row, including in full screen.
    private var split: some View {
        #if os(macOS)
        HStack(spacing: 0) {
            if !shell.sidebarHidden {
                Inbox(retry: { retry += 1 })
                    .padding(.top, Theme.chatHeaderHeight)
                    .background(Theme.surface)
                    .frame(width: 280)
                    .overlay(alignment: .topTrailing) {
                        sidebarTools.padding(.trailing, Theme.Space.m).frame(height: Theme.chatHeaderHeight)
                    }
                    .overlay(alignment: .trailing) { Hairline(vertical: true) }
            }
            detail.frame(maxWidth: .infinity, maxHeight: .infinity)
        }
        .toolbar {
            if #available(macOS 26.0, *) {
                ToolbarSpacer(.flexible, placement: .principal)
            } else {
                ToolbarItem(placement: .principal) { Spacer() }
            }
        }
        .toolbarBackground(.hidden, for: .windowToolbar)
        .overlay(alignment: .topLeading) {
            if shell.sidebarHidden {
                sidebarTools.padding(.leading, 92).frame(height: Theme.chatHeaderHeight)
            }
        }
        .environment(\.macSidebarHidden, shell.sidebarHidden)
        .onAppear { shell.sidebarHidden = false }
        .ignoresSafeArea(.container, edges: .top)
        .onChange(of: model.selection) { _, id in if id != nil { shell.folder = nil } }
        #else
        NavigationSplitView(columnVisibility: $columns) {
            Inbox(retry: { retry += 1 })
                .navigationSplitViewColumnWidth(min: Theme.Size.sidebarMin, ideal: 375,
                                                max: Theme.Size.sidebarMax)
        } detail: {
            NavigationStack {
                detail.frame(maxWidth: .infinity, maxHeight: .infinity)
            }
            .safeAreaInset(edge: .top, spacing: 0) {
                if let call = model.currentCall { CallControls(call: call) }
            }
        }
        .navigationSplitViewStyle(.balanced)
        .environment(\.chatSidebar, $columns)
        .onChange(of: model.selection) { _, id in
            if id == nil { columns = .all }
        }
        .onChange(of: model.selection) { _, id in if id != nil { shell.folder = nil } }
        #endif
    }

    #if os(macOS)
    private var sidebarTools: some View {
        let hidden = shell.sidebarHidden
        return MacToolbarGroup {
            Button { shell.toggleSidebar() } label: {
                Label(hidden ? "Show sidebar" : "Hide sidebar", systemImage: "sidebar.leading")
            }
            .accessibilityIdentifier(hidden ? "showSidebar" : "hideSidebar")
            .help(hidden ? "Show sidebar" : "Hide sidebar")
            Button { shell.compose(model: model) } label: {
                Label("New chat", systemImage: "pencil")
            }
            .help("New chat")
            .accessibilityIdentifier("newConversation")
            .disabled(model.profile == nil)
        }
    }
    #endif

    #if os(iOS)
    /// iPhone: Chats, then a chat or a folder pushed over it, under system bars.
    private var stack: some View {
        NavigationStack {
            Inbox(retry: { retry += 1 })
                .navigationDestination(item: $shell.folder) { folder in FolderView(folder: folder) }
                .navigationDestination(item: $model.selection) { _ in detail }
        }
        .safeAreaInset(edge: .top, spacing: 0) {
            if let call = model.currentCall { CallControls(call: call) }
        }
    }
    #endif

    @ViewBuilder private var detail: some View {
        if let chat = model.chats.first(where: { $0.matches(model.selection) }) {
            ConversationView(chat: chat).id(chat.stableID)
        } else {
            #if os(macOS)
            VStack(spacing: 0) {
                if let call = model.currentCall { CallControls(call: call) }
                if let folder = shell.folder {
                    FolderView(folder: folder)
                } else {
                    ShellEmptyState()
                }
            }
            .padding(.top, Theme.chatHeaderHeight)
            #else
            if let folder = shell.folder {
                FolderView(folder: folder)
            } else {
                ShellEmptyState()
            }
            #endif
        }
    }
}

// MARK: - Folders: message requests and archived chats

extension InboxFolder {
    /// Whether a chat currently belongs in this folder.
    @MainActor func holds(_ chat: Chat, _ preferences: ChatPreferencesStore) -> Bool {
        self == .requests ? chat.request : !chat.request && preferences.get(chat).archived
    }
}

/// Message requests or archived chats: pushed on iPhone, in the detail column on iPad
/// and the Mac, under a system bar titled with the folder.
struct FolderView: View {
    let folder: InboxFolder
    @EnvironmentObject private var model: ChatsModel
    @EnvironmentObject private var shell: ShellState
    #if os(iOS)
    @Environment(\.horizontalSizeClass) private var sizeClass
    #endif

    private var chats: [Chat] { model.chats.filter { folder.holds($0, model.preferences) } }

    /// In a split view there is no back button: the folder closes from its toolbar.
    private var inSplit: Bool {
        #if os(macOS)
        true
        #else
        sizeClass == .regular
        #endif
    }

    var body: some View {
        Group {
            if chats.isEmpty {
                EmptyState(symbol: folder == .requests ? "tray" : "archivebox", title: emptyTitle, message: emptyMessage)
                    .frame(maxWidth: .infinity, maxHeight: .infinity)
            } else {
                List {
                    Section {
                        ForEach(chats) { chat in
                            Button { model.selection = chat.id } label: {
                                ChatRow(chat: chat, ring: Theme.ground)
                            }
                            .buttonStyle(ChatRowButtonStyle(hairline: chat.id != chats.last?.id))
                            .listRowInsets(EdgeInsets())
                            .listRowSeparator(.hidden)
                            .listRowBackground(Theme.ground)
                            .contextMenu { if !chat.request { ChatPreferenceActions(chat: chat) } }
                        }
                    } footer: {
                        Text(footer).mycelType(Theme.Typo.footnote).foregroundStyle(Theme.ink3)
                            .padding(.horizontal, Theme.Space.l).padding(.top, Theme.Space.s)
                    }
                }
                .listStyle(.plain)
                .scrollContentBackground(.hidden)
            }
        }
        .background(Theme.ground)
        .navigationTitle(folder.title)
        #if os(macOS)
        .safeAreaInset(edge: .top, spacing: 0) {
            HStack {
                Text(folder.title).mycelType(Theme.Typo.title).accessibilityAddTraits(.isHeader)
                Spacer()
                Button { shell.folder = nil } label: { Label("Close", systemImage: "xmark") }
                    .buttonStyle(QuietIconButtonStyle())
                    .keyboardShortcut(.cancelAction)
            }
            .padding(.horizontal, Theme.Space.l)
        }
        #else
        .navigationBarTitleDisplayMode(.inline)
        .toolbar {
            if inSplit {
                ToolbarItem(placement: .cancellationAction) {
                    Button { shell.folder = nil } label: { Label("Close", systemImage: "xmark") }
                        .keyboardShortcut(.cancelAction)
                }
            }
        }
        #endif
    }

    private var emptyTitle: LocalizedStringKey {
        folder == .requests ? "No message requests" : "Nothing archived"
    }

    private var emptyMessage: LocalizedStringKey {
        folder == .requests ? "Messages from people who aren’t in your contacts wait here."
            : "Archived chats are kept here, out of your main list."
    }

    private var footer: LocalizedStringKey {
        if folder == .requests { return "Open a request to choose whether to reply." }
        #if os(macOS)
        return "Control-click a chat to move it back to Chats."
        #else
        return "Touch and hold a chat to move it back to Chats."
        #endif
    }
}

// MARK: - First run (SCREENS.md §1.2)

/// Onboarding on black: your name, an optional photo, finding people near you, then
/// alerts. Black screens use the light theme's accent in both themes, and error text the
/// dark theme's danger, which is the one that reads on black.
private struct Onboarding: View {
    enum Step: Int { case name, photo, nearby, alerts }
    let profile: Profile
    let done: () -> Void
    @EnvironmentObject private var model: ChatsModel
    @State private var step = Step.name
    @State private var name = ""
    @State private var busy = false
    @State private var error: String?
    @State private var restoring = false
    @State private var photoSource: ProfilePhotoSource?
    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    @AccessibilityFocusState private var headlineFocused: Bool

    private static let errorInk = Color(fixed: MycelTokens.danger.dark)
    private var trimmed: String { name.trimmingCharacters(in: .whitespacesAndNewlines) }

    var body: some View {
        GeometryReader { proxy in
            ScrollView {
                VStack(spacing: 0) {
                    Spacer(minLength: Theme.Space.xl)
                    content.frame(maxWidth: 400)
                    Spacer(minLength: Theme.Space.xl)
                    actions.frame(maxWidth: 400)
                }
                .padding(.horizontal, Theme.Space.xl).padding(.vertical, Theme.Space.xl)
                .frame(maxWidth: .infinity, minHeight: proxy.size.height)
            }
            .scrollBounceBehavior(.basedOnSize)
        }
        .background(Theme.brandGround.ignoresSafeArea())
        .environment(\.colorScheme, .dark)
        .tint(Theme.OnBlack.accent)
        .animation(.mycelEnter(reduceMotion: reduceMotion), value: step)
        .profilePhotoFlow($photoSource)
        .sheet(isPresented: $restoring) {
            NavigationStack {
                RecoveryView()
                    .toolbar {
                        ToolbarItem(placement: .cancellationAction) { Button("Cancel", role: .cancel) { restoring = false } }
                    }
            }
            .environmentObject(model)
        }
        .onChange(of: step) { _, _ in headlineFocused = true }
    }

    // MARK: Steps

    @ViewBuilder private var content: some View {
        switch step {
        case .name:
            VStack(spacing: 0) {
                MycelLockup(height: 96, onBlack: true)
                headline("Messages that go from device to device",
                         body: "No accounts. Your chats live on your devices and travel nearby or over the internet.")
                    .padding(.top, Theme.Space.xl)
                VStack(alignment: .leading, spacing: Theme.Space.s) {
                    TextField(text: $name, prompt: Text("Your name").foregroundStyle(Theme.onBlack2)) { Text("Your name") }
                        .mycelField(invalid: error != nil)
                        .textContentType(.name)
                        #if os(iOS)
                        .textInputAutocapitalization(.words)
                        #endif
                        .submitLabel(.continue)
                        .onSubmit(saveName).disabled(busy)
                        .onChange(of: name) { _, value in
                            error = nil
                            if value.count > ProfileName.maxLength { name = ProfileName.clamp(value) }
                        }
                        .accessibilityIdentifier("nameField")
                    HStack(alignment: .firstTextBaseline) {
                        Text(error.map { LocalizedStringKey($0) } ?? "Only people you add see this name. You can change it later.")
                            .mycelType(Theme.Typo.meta).foregroundStyle(error == nil ? Theme.onBlack2 : Self.errorInk)
                            .fixedSize(horizontal: false, vertical: true)
                        Spacer(minLength: Theme.Space.s)
                        if name.count >= ProfileName.counterFrom {
                            Text("\(name.count)/\(ProfileName.maxLength)").mycelType(Theme.Typo.meta).monospacedDigit()
                                .foregroundStyle(Theme.onBlack2)
                                .accessibilityLabel(Text("\(ProfileName.maxLength - name.count) characters left"))
                        }
                    }
                    .padding(.horizontal, Theme.Space.xs)
                }
                .padding(.top, Theme.Space.xl)
            }
        case .photo:
            VStack(spacing: 0) {
                ToneAvatar(key: profile.id, name: model.profile?.name ?? profile.name, photo: model.profile?.photo,
                           size: Theme.Size.avatarLarge)
                    .profilePhotoDropTarget(model: model)
                headline("Add a photo", body: "Your photo is shared with your chats, encrypted. People nearby never see it.")
                    .padding(.top, Theme.Space.xl)
            }
        case .nearby:
            VStack(spacing: 0) {
                NearbyRings().frame(width: 200, height: 200)
                headline("Find people near you",
                         body: "Keep Mycel open to find contacts on Wi‑Fi and Bluetooth. Nearby discovery can pause when you lock your device. Sharing your name nearby is off by default.")
                    .padding(.top, Theme.Space.xl)
            }
        case .alerts:
            VStack(spacing: 0) {
                Image(systemName: "bell.badge").font(.system(size: 44, weight: .regular)).foregroundStyle(Color.white)
                    .accessibilityHidden(true)
                headline("Know when a message arrives",
                         body: "Alerts show who messaged you, not what they said. You can change this in Settings.")
                    .padding(.top, Theme.Space.xl)
            }
        }
    }

    private func headline(_ title: LocalizedStringKey, body: LocalizedStringKey) -> some View {
        VStack(spacing: Theme.Space.m) {
            Text(title).mycelType(Theme.Typo.display).foregroundStyle(Color.white)
                .accessibilityAddTraits(.isHeader)
                .accessibilityFocused($headlineFocused)
            Text(body).mycelType(Theme.Typo.body).foregroundStyle(Theme.onBlack2)
        }
        .multilineTextAlignment(.center)
        .fixedSize(horizontal: false, vertical: true)
    }

    @ViewBuilder private var actions: some View {
        VStack(spacing: Theme.Space.m) {
            switch step {
            case .name:
                Button(action: saveName) {
                    if busy { MycelLoader(scale: .small) } else { Text("Continue") }
                }
                .buttonStyle(PrimaryButtonStyle(fullWidth: true, onBlack: true))
                .keyboardShortcut(.defaultAction)
                .allowsHitTesting(!busy)
                Button("Restore from a backup") { restoring = true }
                    .buttonStyle(MycelButtonStyle(kind: .quiet)).foregroundStyle(Color.white)
                    .tint(Color.white)
            case .photo:
                if model.profile?.photo != nil {
                    Button("Continue") { step = .nearby }
                        .buttonStyle(PrimaryButtonStyle(fullWidth: true, onBlack: true))
                        .keyboardShortcut(.defaultAction)
                } else {
                    #if os(macOS)
                    Button("Choose File") { photoSource = .file }
                        .buttonStyle(PrimaryButtonStyle(fullWidth: true, onBlack: true))
                    #else
                    Button("Choose Photo") { photoSource = .library }
                        .buttonStyle(PrimaryButtonStyle(fullWidth: true, onBlack: true))
                    if ProfilePhotoSource.canTakePhoto {
                        Button("Take Photo") { photoSource = .camera }
                            .buttonStyle(OnBlackSecondaryStyle())
                    }
                    #endif
                    Button("Skip") { step = .nearby }
                        .buttonStyle(OnBlackQuietStyle())
                }
            case .nearby:
                Button("Continue") {
                    NearbyPermissions.shared.request()
                    step = .alerts
                }
                .buttonStyle(PrimaryButtonStyle(fullWidth: true, onBlack: true))
                .keyboardShortcut(.defaultAction)
            case .alerts:
                Button("Continue") {
                    Task {
                        await model.alerts.requestAuthorization()
                        done()
                    }
                }
                .buttonStyle(PrimaryButtonStyle(fullWidth: true, onBlack: true))
                .keyboardShortcut(.defaultAction)
            }
        }
    }

    private func saveName() {
        guard !busy else { return }
        guard !trimmed.isEmpty else {
            error = String(localized: "Enter your name")
            announce(String(localized: "Enter your name"))
            return
        }
        busy = true
        Task {
            defer { busy = false }
            do {
                if trimmed != model.profile?.name {
                    let _: Profile = try await model.engine.call("set_name", ["name": trimmed])
                    try await model.refresh()
                }
                step = .photo
            } catch {
                self.error = error.localizedDescription
                announce(error.localizedDescription)
            }
        }
    }

    private func announce(_ text: String) {
        var message = AttributedString(text)
        message.accessibilitySpeechAnnouncementPriority = .high
        AccessibilityNotification.Announcement(message).post()
    }
}

/// The secondary button on black: a white 12 % capsule with a white label.
private struct OnBlackSecondaryStyle: ButtonStyle {
    func makeBody(configuration: Configuration) -> some View {
        configuration.label
            .mycelType(Theme.Typo.button).foregroundStyle(Color.white)
            .padding(.horizontal, pd(20, 14)).padding(.vertical, Theme.Space.xs)
            .frame(maxWidth: .infinity, minHeight: Theme.Size.button)
            .background(Theme.onBlackFill.opacity(configuration.isPressed ? 2 : 1), in: Capsule())
            .contentShape(Capsule())
    }
}

/// A quiet text button on black, with a white label.
private struct OnBlackQuietStyle: ButtonStyle {
    func makeBody(configuration: Configuration) -> some View {
        configuration.label
            .mycelType(Theme.Typo.button).foregroundStyle(Color.white.opacity(configuration.isPressed ? 0.6 : 1))
            .padding(.horizontal, Theme.Space.m)
            .frame(minHeight: Theme.Size.button)
            .contentShape(Rectangle())
    }
}

/// The looking rings behind the mark on "Find people near you": three on-black circles.
private struct NearbyRings: View {
    var body: some View {
        ZStack {
            ForEach(0..<3) { ring in
                Circle().strokeBorder(Theme.onBlackFill, lineWidth: 1)
                    .padding(CGFloat(ring) * 30)
            }
            MycelMark(size: 56)
        }
        .accessibilityHidden(true)
    }
}

// MARK: - New chat (SCREENS.md §3)

/// New chat: find a person, start a group, add someone by code or nearby.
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
                #if os(macOS)
                Text("New chat").mycelType(Theme.Typo.title).foregroundStyle(Theme.ink)
                    .accessibilityAddTraits(.isHeader)
                    .frame(maxWidth: .infinity).padding(.top, Theme.Space.l).padding(.bottom, Theme.Space.s)
                #endif
                SearchField(text: $query, prompt: "Find a person")
                    .padding(.horizontal, Theme.Space.l).padding(.vertical, Theme.Space.s)
                ScrollView {
                    VStack(alignment: .leading, spacing: 0) {
                        if query.isEmpty {
                            NavigationLink(value: ComposeRoute.group) {
                                ComposeActionRow(icon: "person.2", title: "New group chat")
                            }
                            .buttonStyle(.plain).disabled(model.friends.isEmpty)
                            NavigationLink(value: ComposeRoute.groupCode) {
                                ComposeActionRow(icon: "qrcode", title: "Join a group by code")
                            }
                            .buttonStyle(.plain).disabled(model.profile == nil)
                            Button { addingCode = true } label: {
                                ComposeActionRow(icon: "link", title: "Add someone by code")
                            }
                            .buttonStyle(.plain).disabled(model.profile == nil)
                            Button { openSelfChat() } label: {
                                ComposeActionRow(icon: "bookmark", title: "Message yourself")
                            }
                            .buttonStyle(.plain).disabled(busy || model.profile == nil)
                            .accessibilityIdentifier("messageYourself")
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
                                           detail: friend.awaitingKeys ? String(localized: "Waiting to connect") : nil) {
                                    if !friend.awaitingKeys { Disclosure() }
                                }
                            }
                            .buttonStyle(ChatRowButtonStyle(hairline: friend.id != contacts.last?.id))
                            .disabled(busy || friend.awaitingKeys)
                            .accessibilityHint(friend.awaitingKeys ? Text("Waiting to connect") : Text("Opens a chat"))
                        }
                        if let error {
                            Text(error).mycelType(Theme.Typo.meta).foregroundStyle(Theme.danger)
                                .padding(.horizontal, Theme.Space.l).padding(.top, Theme.Space.s)
                        }
                    }
                    .padding(.bottom, Theme.Space.l)
                }
                .modifier(SoftTopScrollEdge())
                if busy { MycelLoader(scale: .small).frame(maxWidth: .infinity).padding(.bottom, Theme.Space.m) }
            }
            .background(Theme.raised)
            .navigationTitle("New chat")
            #if os(iOS)
            .navigationBarTitleDisplayMode(.inline)
            #endif
            .toolbar {
                ToolbarItem(placement: .cancellationAction) { Button("Cancel", role: .cancel) { dismiss() } }
            }
            .navigationDestination(for: ComposeRoute.self) { route in
                switch route {
                case .group: NewGroupView()
                case .groupCode: GroupCodeView(group: nil)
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
        #endif
    }

    private func openSelfChat() {
        guard !busy else { return }
        busy = true
        error = nil
        Task {
            defer { busy = false }
            do {
                let chat: Chat = try await model.engine.call("self_chat")
                try await model.refresh()
                shell.folder = nil
                model.showCompose = false
                model.selection = chat.id
            } catch { self.error = error.localizedDescription }
        }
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

/// An action in New chat: a round accent-soft tile, title, optional detail, chevron.
private struct ComposeActionRow: View {
    let icon: String
    let title: LocalizedStringKey
    var detail: LocalizedStringKey? = nil
    @Environment(\.isEnabled) private var enabled
    @ScaledMetric(relativeTo: .body) private var glyph: CGFloat = pd(18, 15)
    var body: some View {
        HStack(spacing: ChatRow.gap) {
            Image(systemName: icon).font(.system(size: glyph, weight: .medium)).foregroundStyle(Theme.accent)
                .frame(width: ChatRow.avatar, height: ChatRow.avatar)
                .background(Theme.accentSoft, in: Circle())
                .accessibilityHidden(true)
            VStack(alignment: .leading, spacing: 2) {
                Text(title).mycelType(Theme.Typo.name).foregroundStyle(Theme.ink)
                if let detail { Text(detail).mycelType(Theme.Typo.preview).foregroundStyle(Theme.ink2) }
            }
            Spacer()
            Disclosure()
        }
        .padding(.horizontal, ChatRow.inset).padding(.vertical, Theme.Space.s).frame(minHeight: pd(64, 52))
        .contentShape(Rectangle())
        .opacity(enabled ? 1 : 0.4)
        .modifier(SidebarRowBackground(selected: false, radius: 0))
        .accessibilityElement(children: .combine)
        .accessibilityAddTraits(.isButton)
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

#if os(macOS)
extension EnvironmentValues {
    @Entry var macSidebarHidden = false
}

struct MacToolbarGroup<Content: View>: View {
    @ViewBuilder var content: () -> Content

    var body: some View {
        let controls = HStack(spacing: 0, content: content)
            .buttonStyle(MacToolbarButtonStyle())
            .padding(2)
        if #available(macOS 26.0, *) {
            controls.glassEffect(.regular, in: Capsule())
        } else {
            controls.background(.regularMaterial, in: Capsule())
                .overlay(Capsule().strokeBorder(Theme.line))
        }
    }
}

struct MacToolbarButtonStyle: ButtonStyle {
    var selected = false
    func makeBody(configuration: Configuration) -> some View {
        BodyContent(configuration: configuration, selected: selected)
    }

    private struct BodyContent: View {
        let configuration: Configuration
        let selected: Bool
        @Environment(\.isEnabled) private var enabled
        @State private var hovering = false
        var body: some View {
            configuration.label
                .labelStyle(.iconOnly)
                .font(.system(size: 15))
                .foregroundStyle(selected ? Theme.accent : Theme.ink2)
                .frame(width: 36, height: 28)
                .background(selected ? Theme.accentSoft : hovering || configuration.isPressed ? Theme.surface2 : .clear,
                            in: Capsule())
                .contentShape(Rectangle())
                .onHover { hovering = $0 }
                .opacity(enabled ? 1 : 0.5)
        }
    }
}
#endif
