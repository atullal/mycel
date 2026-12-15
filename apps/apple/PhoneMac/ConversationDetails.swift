import SwiftUI

// MARK: - New group (Paper: Create a group)

struct NewGroupView: View {
    @EnvironmentObject private var model: ChatsModel
    @State private var name = ""
    @State private var selected: Set<String> = []
    @State private var busy = false
    @State private var error: String?
    private var title: String { name.trimmingCharacters(in: .whitespacesAndNewlines) }
    private var ready: Bool { !title.isEmpty && !selected.isEmpty && !busy }

    var body: some View {
        VStack(spacing: 0) {
            ScrollView {
                VStack(alignment: .leading, spacing: Theme.Space.s) {
                    DetailsFieldLabel("Group name")
                    TextField("Name the group", text: $name).mycelField().onSubmit(create)
                    DetailsFieldLabel("Choose members").padding(.top, Theme.Space.m)
                    FriendPicker(friends: model.friends, selected: $selected)
                    if let error { StatusLine(text: error, isError: true) }
                }
                .padding(Theme.Space.xl)
                .frame(maxWidth: 520, alignment: .leading).frame(maxWidth: .infinity)
            }
            Button(action: create) {
                if busy { MycelLoader(scale: .small) } else { Text(selected.count > 1 ? "Create group of \(selected.count + 1)" : "Create group") }
            }
            .buttonStyle(PrimaryButtonStyle(fullWidth: true))
            .disabled(!ready)
            .keyboardShortcut(.defaultAction)
            .padding(.horizontal, Theme.Space.xl).padding(.vertical, Theme.Space.l)
            .frame(maxWidth: 520 + 2 * Theme.Space.xl)
        }
        .background(Theme.surface)
        .navigationTitle("New group")
    }

    private func create() {
        guard ready else { return }
        busy = true
        error = nil
        Task {
            defer { busy = false }
            do {
                let chat: Chat = try await model.engine.call("create_conversation", [
                    "title": title, "members": selected.sorted()
                ])
                try await model.refresh()
                model.showCompose = false
                model.selection = chat.id
            } catch { self.error = error.localizedDescription }
        }
    }
}

/// Saved contacts with a check for each chosen one (Paper: Create a group, Add people).
private struct FriendPicker: View {
    let friends: [Friend]
    @Binding var selected: Set<String>
    var single = false
    @State private var query = ""
    private var shown: [Friend] {
        let text = query.trimmingCharacters(in: .whitespaces)
        return text.isEmpty ? friends : friends.filter { $0.name.localizedCaseInsensitiveContains(text) }
    }

    var body: some View {
        VStack(alignment: .leading, spacing: Theme.Space.s) {
            if friends.count > 6 {
                HStack(spacing: Theme.Space.s) {
                    Image(systemName: "magnifyingglass").foregroundStyle(Theme.ink3).accessibilityHidden(true)
                    TextField("Find a contact", text: $query)
                }.mycelField()
            }
            if friends.isEmpty {
                Text("No one to add yet. Add someone by code first.")
                    .font(Theme.meta).foregroundStyle(Theme.ink2).padding(.vertical, Theme.Space.s)
            } else if shown.isEmpty {
                Text("No matches").font(Theme.meta).foregroundStyle(Theme.ink2)
                    .padding(.vertical, Theme.Space.s)
            }
            VStack(spacing: 0) {
                ForEach(shown) { friend in
                    Button { toggle(friend) } label: {
                        MemberRow(key: friend.id, name: friend.name,
                                  detail: friend.awaitingKeys ? "Waiting for a first connection" : nil,
                                  showsDivider: friend.id != shown.last?.id) {
                            ChoiceMark(selected: selected.contains(friend.id))
                        }
                        .opacity(friend.awaitingKeys ? 0.55 : 1)
                    }
                    .buttonStyle(.plain)
                    .disabled(friend.awaitingKeys)
                    .accessibilityAddTraits(selected.contains(friend.id) ? .isSelected : [])
                }
            }
        }
    }

    private func toggle(_ friend: Friend) {
        if single { selected = selected.contains(friend.id) ? [] : [friend.id]; return }
        if !selected.insert(friend.id).inserted { selected.remove(friend.id) }
    }
}

// MARK: - Conversation details (Paper: Conversation details, Group details)

private enum DetailsPage: Hashable { case members, media, delivery, safety, sharing, appearance }

private enum DetailsSheet: String, Identifiable {
    case rename, addPeople, addDevice, inviteGroup
    var id: String { rawValue }
}

private enum DetailsConfirm: Identifiable {
    case remove(Chat.Member), leave, removeDevice(Chat.Member), forget(Chat.Member)
    var id: String {
        switch self {
        case .remove(let m): "remove" + m.id
        case .leave: "leave"
        case .removeDevice(let m): "device" + m.id
        case .forget(let m): "forget" + m.id
        }
    }
}

private struct SafetyState: Decodable { let fingerprint: String; let verified: Bool }

private func firstName(_ name: String) -> String {
    name.split(separator: " ").first.map(String.init) ?? name
}

/// The conversation's details. On Mac, a column beside the conversation with its own close
/// button (Escape goes back a page, or closes it from the first page); on iPhone, a sheet.
struct ConversationDetails: View {
    let original: Chat
    /// Opens search in the conversation. The quick action is hidden when nil.
    var onSearch: (() -> Void)? = nil
    /// Closes the panel. Needed on Mac, where the column isn't presented and ignores `dismiss`.
    var onClose: (() -> Void)? = nil
    var presentedAsSheet = false
    @EnvironmentObject private var model: ChatsModel
    @Environment(\.dismiss) private var dismiss
    @State private var pages: [DetailsPage] = []
    @State private var sheet: DetailsSheet?
    @State private var confirm: DetailsConfirm?
    @State private var safety: SafetyState?
    @State private var blocking = false
    @State private var busy = false
    @State private var status: String?
    @ObservedObject private var presenceStore = PresenceStore.shared

    private var chat: Chat { model.chats.first { $0.matches(original.id) } ?? original }
    private var people: [Chat.Member] { chat.members.filter { $0.role != "keeper" } }
    private var devices: [Chat.Member] { chat.members.filter { $0.role == "keeper" } }
    private var peer: Chat.Member? { chat.direct ? chat.members.first { !$0.isMe && $0.role != "keeper" } : nil }
    private var isAdmin: Bool { chat.active && !chat.request && chat.myRole == "admin" }
    private var canManage: Bool { !chat.direct && isAdmin }
    private var candidates: [Friend] { model.friends.filter { friend in !chat.members.contains { $0.id == friend.id } } }
    private var inCall: Bool { model.calls.contains { $0.state != "ended" } }
    private var prefs: ChatPreferences { model.preferences.get(chat) }

    var body: some View {
        VStack(spacing: 0) {
            #if os(macOS)
            HStack(spacing: Theme.Space.s) {
                Text(pageTitle).mycelType(Theme.Typo.title).foregroundStyle(Theme.ink)
                    .accessibilityIdentifier("chatInfoTitle")
                    .lineLimit(1).accessibilityAddTraits(.isHeader)
                Spacer(minLength: Theme.Space.xs)
                if presentedAsSheet {
                    Button("Done", action: close).keyboardShortcut(.defaultAction)
                }
            }
            .padding(.horizontal, 20)
            .frame(height: Theme.chatHeaderHeight)
            // A unified inspector title bar intercepts pointer events even
            // when Accessibility can activate the button. Keep the entire
            // return control in the content area below it.
            if !pages.isEmpty {
                Button(action: pop) {
                    Label("Chat info", systemImage: "chevron.left")
                        .font(Theme.name)
                        .padding(.horizontal, 12)
                        .frame(minHeight: 32)
                        .contentShape(Rectangle())
                }
                .buttonStyle(.plain)
                .foregroundStyle(Theme.accentHover)
                .background(Theme.accentSoft, in: Capsule())
                .accessibilityLabel("Back to chat info")
                .accessibilityIdentifier("chatInfoBack")
                .keyboardShortcut("[", modifiers: .command)
                .frame(maxWidth: .infinity, alignment: .leading)
                .padding(.horizontal, Theme.Space.l)
                .padding(.bottom, Theme.Space.xs)
            }
            #else
            DetailsPageHeader(title: pageTitle, back: pages.isEmpty ? nil : { pop() }, done: doneAction, close: closeAction)
            #endif
            Group {
                switch pages.last {
                case nil: overview
                case .members: membersPage
                case .media: SharedMediaPage(chat: chat)
                case .delivery: deliveryPage
                case .appearance:
                    ChatAppearance(chat: chat)
                        .modifier(ChatColorModifier(choice: prefs.messageColor))
                case .safety:
                    if let peer {
                        ScrollView {
                            VerifyContact(id: peer.id, name: peer.name, includesBlock: false)
                                .padding(Theme.Space.l).frame(maxWidth: 520).frame(maxWidth: .infinity)
                        }
                    }
                case .sharing: SharedPrivateChat(chat: chat, initialCode: nil, embedded: true)
                }
            }
            .frame(maxWidth: .infinity, maxHeight: .infinity)
        }
        .background(Theme.surface)
        #if os(macOS)
        .ignoresSafeArea(.container, edges: .top)
        .onExitCommand { if pages.isEmpty { close() } else { pop() } }
        #endif
        .task(id: "\(peer?.id ?? "")-\(pages.count)") {
            guard let peer, !chat.request, chat.linkedCopy != true else { return }
            safety = try? await model.engine.call("contact_verification", ["id": peer.id])
        }
        .sheet(item: $sheet) { which in
            Group {
                switch which {
                case .inviteGroup:
                    NavigationStack {
                        GroupCodeView(group: chat)
                            .toolbar {
                                ToolbarItem(placement: .confirmationAction) { Button("Done") { sheet = nil } }
                            }
                    }
                    #if os(macOS)
                    .frame(minWidth: 430, idealWidth: 480, minHeight: 530, idealHeight: 690)
                    #endif
                case .rename: RenameGroupSheet(chat: chat)
                case .addPeople: AddPeopleSheet(chat: chat, candidates: candidates)
                case .addDevice: AddDeviceSheet(chat: chat, candidates: candidates.filter { !$0.awaitingKeys })
                }
            }.environmentObject(model)
        }
        .modifier(BlockConfirmation(name: peer?.name ?? "", isPresented: $blocking) { block() })
        .alert(confirmTitle, isPresented: Binding(get: { confirm != nil }, set: { if !$0 { confirm = nil } }),
               presenting: confirm) { item in
            Button(confirmButton(item), role: .destructive) { perform(item) }
            Button(item.isLeave ? "Stay" : "Cancel", role: .cancel) {}
        } message: { item in Text(confirmMessage(item)) }
    }

    private var pageTitle: String {
        switch pages.last {
        case nil: String(localized: "Chat info")
        case .members: peopleCount
        case .media: "Shared media and files"
        case .delivery: "Delivery device"
        case .appearance: String(localized: "Chat color")
        case .safety: "Safety code"
        case .sharing: String(localized: "Share with my other devices")
        }
    }

    private func close() { if let onClose { onClose() } else { dismiss() } }

    private var doneAction: (() -> Void)? {
        #if os(iOS)
        return { close() }
        #else
        return nil
        #endif
    }

    /// The close button in the column's header on Mac (host .mx-panel-head).
    private var closeAction: (() -> Void)? {
        #if os(macOS)
        return onClose.map { action in { action() } }
        #else
        return nil
        #endif
    }

    private func push(_ page: DetailsPage) { withAnimation(.mycelMove) { pages.append(page) } }
    private func pop() { withAnimation(.mycelMove) { _ = pages.popLast() } }

    // MARK: Overview (SCREENS.md §5)

    private var peopleCount: String { people.count == 1 ? String(localized: "1 person") : String(localized: "\(people.count) people") }

    private var overview: some View {
        ScrollView {
            VStack(spacing: Theme.Space.xl) {
                VStack(spacing: Theme.Space.s) {
                    ConversationAvatar(chat: chat, size: MycelTokens.Sizes.avatarProfile, presence: nil)
                    Text(chat.title).mycelType(Theme.Typo.emptyTitle).foregroundStyle(Theme.ink)
                        .multilineTextAlignment(.center).textSelection(.enabled)
                    if let subtitle {
                        Text(subtitle).mycelType(Theme.Typo.preview).foregroundStyle(Theme.ink2)
                    }
                }
                .padding(.top, Theme.Space.s)
                quickActions
                if chat.linkedCopy == true {
                    Card(title: "This chat") { colorRow }
                    if chat.canSendText {
                        Text("Your linked device sends the text when it connects. Use the original device for calls and files.")
                            .font(Theme.body).foregroundStyle(Theme.ink2).fixedSize(horizontal: false, vertical: true)
                    }
                } else {
                    if !chat.direct && !chat.request { peopleCard }
                    if !chat.request { thisChatCard }
                    if chat.direct && !chat.request && peer != nil { securityCard }
                    endCard
                }
                if let status { StatusLine(text: status, isError: true).frame(maxWidth: .infinity, alignment: .leading) }
            }
            .padding(Theme.Space.l)
            .frame(maxWidth: 520).frame(maxWidth: .infinity)
        }
        .disabled(busy)
    }

    private var subtitle: String? {
        if chat.linkedCopy == true {
            return chat.canSendText ? String(localized: "Text via your linked device") : String(localized: "Read-only linked history")
        }
        if chat.request { return String(localized: "Message request") }
        if chat.isSelfChat { return String(localized: "Private notes") }
        if !chat.direct { return peopleCount }
        if !chat.active { return String(localized: "You’re no longer a member") }
        return presenceStore.presence(for: chat)?.label ?? String(localized: "No live connection")
    }

    private var quickActions: some View {
        HStack(alignment: .top, spacing: 0) {
            if chat.canCall {
                DetailsQuickAction(icon: "phone", title: String(localized: "Audio")) { call(video: false) }
                    .disabled(inCall).frame(maxWidth: .infinity)
                DetailsQuickAction(icon: "video", title: String(localized: "Video")) { call(video: true) }
                    .disabled(inCall).frame(maxWidth: .infinity)
            }
            DetailsQuickAction(icon: "magnifyingglass", title: String(localized: "Search")) { onSearch?() }
                .disabled(onSearch == nil)
                .accessibilityLabel("Search messages").frame(maxWidth: .infinity)
        }
    }

    private func call(video: Bool) {
        model.startCall(chat, video: video)
        #if os(iOS)
        close()
        #endif
    }

    /// "{n} people": Add people (admins), up to five members, See all people.
    private var peopleCard: some View {
        let shown = Array(people.prefix(5))
        let more = people.count > shown.count
        return Card(verbatimTitle: peopleCount) {
            if canManage && !chat.isSelfChat && chat.canInviteByCode == true {
                Button { sheet = .inviteGroup } label: { LinkRow(icon: "qrcode", title: "Invite by code") }
                    .buttonStyle(.plain)
            }
            if canManage && chat.canInviteByCode == true && !candidates.isEmpty {
                Button { sheet = .addPeople } label: { LinkRow(icon: "plus", title: "Add people") }.buttonStyle(.plain)
            }
            ForEach(shown) { member in
                memberRow(member, last: member.id == shown.last?.id && !more)
            }
            if more {
                Button { push(.members) } label: {
                    LinkRow(title: "See all people", showsDivider: false)
                }.buttonStyle(.plain)
            }
        }
    }

    private func memberRow(_ member: Chat.Member, last: Bool) -> some View {
        let removable = canManage && !member.isMe
        return MemberRow(key: member.id, name: member.isMe ? "You" : member.name, showsDivider: !last,
                         avatarName: member.isMe ? model.profile?.name : nil) {
            HStack(spacing: Theme.Space.s) {
                if member.role == "admin" {
                    Text("Admin").mycelType(Theme.Typo.meta).foregroundStyle(Theme.ink3)
                }
                if removable {
                    Menu {
                        Button("Remove from group chat", role: .destructive) { confirm = .remove(member) }
                    } label: {
                        Image(systemName: "ellipsis").font(.system(size: 13, weight: .semibold)).foregroundStyle(Theme.ink2)
                            .frame(width: 26, height: 26).contentShape(Rectangle())
                    }
                    .menuStyle(.button).buttonStyle(.plain).menuIndicator(.hidden).fixedSize()
                    .accessibilityLabel("Options for " + member.name)
                }
            }
        }
        .contextMenu {
            if removable { Button("Remove from group chat", role: .destructive) { confirm = .remove(member) } }
        }
    }

    private func preference(_ key: WritableKeyPath<ChatPreferences, Bool>) -> Binding<Bool> {
        Binding(get: { model.preferences.get(chat)[keyPath: key] },
                set: { value in model.update(chat) { $0[keyPath: key] = value } })
    }

    private var colorRow: some View {
        Button { push(.appearance) } label: {
            LinkRow(icon: "paintpalette", title: "Chat color", value: ChatAppearance.title(prefs.messageColor))
        }.buttonStyle(.plain).accessibilityIdentifier("chatColor")
    }

    private var thisChatCard: some View {
        let admin = canManage && chat.active
        return Card(title: "This chat") {
            CardRow(icon: "pin", title: "Pin to top") { RowToggle(label: "Pin to top", isOn: preference(\.pinned)) }
            if !chat.isSelfChat {
                CardRow(icon: "bell.slash", title: "Mute notifications") {
                    RowToggle(label: "Mute notifications", isOn: preference(\.muted))
                }
            }
            colorRow
            Button { push(.media) } label: {
                LinkRow(icon: "folder", title: "Shared media and files")
            }.buttonStyle(.plain).accessibilityIdentifier("chatMedia")
            Button { model.update(chat) { $0.archived.toggle() } } label: {
                CardRow(icon: prefs.archived ? "tray.and.arrow.up" : "archivebox",
                        title: prefs.archived ? "Unarchive" : "Archive", showsDivider: admin)
            }.buttonStyle(.plain)
            if admin {
                Button { sheet = .rename } label: { LinkRow(icon: "pencil", title: "Rename group chat") }.buttonStyle(.plain)
                Button { push(.delivery) } label: {
                    LinkRow(icon: "externaldrive", title: "Delivery device",
                            value: devices.isEmpty ? "None" : devices.count == 1 ? devices[0].name : "\(devices.count) devices",
                            showsDivider: false)
                }.buttonStyle(.plain)
            }
        }
    }

    /// "Security": Safety code and Share with my other devices (one-to-one chats).
    private var securityCard: some View {
        Card(title: "Security") {
            Button { push(.safety) } label: {
                LinkRow(icon: "checkmark.shield", title: "Safety code",
                        value: safety.map { $0.verified ? "Checked" : "Not checked" }, showsDivider: chat.canReply)
            }.buttonStyle(.plain)
            if chat.canReply {
                Button { push(.sharing) } label: {
                    LinkRow(icon: "laptopcomputer.and.iphone", title: "Share with my other devices", showsDivider: false)
                }.buttonStyle(.plain).accessibilityIdentifier("shareWithDevices")
            }
        }
    }

    @ViewBuilder private var endCard: some View {
        if let peer {
            let saved = model.friends.contains { $0.id == peer.id }
            Card {
                DetailsActionRow(icon: "hand.raised", title: "Block " + firstName(peer.name), destructive: true,
                                 showsDivider: saved) { blocking = true }
                if saved {
                    DetailsActionRow(icon: "person.badge.minus", title: "Remove from contacts", destructive: true,
                                     showsDivider: false) { confirm = .forget(peer) }
                }
            }
        } else if !chat.direct && chat.active && !chat.request {
            Card {
                DetailsActionRow(icon: "rectangle.portrait.and.arrow.right", title: "Leave group chat", destructive: true,
                                 showsDivider: false) { confirm = .leave }
            }
        }
    }

    // MARK: Members (Paper: Manage members)

    private var membersPage: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: Theme.Space.l) {
                Card(footer: canManage ? nil : "Only admins can add or remove people.") {
                    if canManage && chat.canInviteByCode == true && !candidates.isEmpty {
                        Button { sheet = .addPeople } label: { LinkRow(icon: "plus", title: "Add people") }.buttonStyle(.plain)
                    }
                    ForEach(people) { member in memberRow(member, last: member.id == people.last?.id) }
                }
                if let status { StatusLine(text: status, isError: true) }
            }
            .padding(Theme.Space.l)
            .frame(maxWidth: 520).frame(maxWidth: .infinity)
        }
        .disabled(busy)
    }

    // MARK: Delivery (Paper: Chat delivery settings)

    private var deliveryPage: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: Theme.Space.l) {
                Text("Add an always-on device to hold encrypted copies of this chat. People in it can collect them after you go offline.")
                    .font(Theme.body).foregroundStyle(Theme.ink2).fixedSize(horizontal: false, vertical: true)
                Card(title: "Devices for this chat",
                     footer: isAdmin ? "A delivery device stores messages for the chat but can’t read them."
                                     : "Only admins of this chat can change its delivery devices.") {
                    if devices.isEmpty {
                        CardRow(icon: "moon.zzz", title: "No delivery device",
                                detail: "Messages wait until the person they’re for is online.", showsDivider: isAdmin)
                    }
                    ForEach(devices) { device in
                        CardRow(icon: "desktopcomputer", titleText: Text(verbatim: device.name), detailText: Text("Keeps new messages while people are offline"),
                                showsDivider: isAdmin || device.id != devices.last?.id) {
                            if isAdmin {
                                Button("Remove") { confirm = .removeDevice(device) }
                                    .buttonStyle(.plain).font(Theme.meta.weight(.semibold)).foregroundStyle(Theme.danger)
                            }
                        }
                        .contextMenu { if isAdmin { Button("Remove device", role: .destructive) { confirm = .removeDevice(device) } } }
                    }
                    if isAdmin {
                        Button { sheet = .addDevice } label: { LinkRow(icon: "plus", title: "Add a device", showsDivider: false) }
                            .buttonStyle(.plain)
                    }
                }
                if let status { StatusLine(text: status, isError: true) }
            }
            .padding(Theme.Space.l)
            .frame(maxWidth: 520).frame(maxWidth: .infinity)
        }
        .disabled(busy)
    }

    // MARK: Confirmations (Paper: Remove member, Leave group, Remove a delivery device)

    private var confirmTitle: String {
        guard let confirm else { return "" }
        switch confirm {
        case .remove(let m): return "Remove \(firstName(m.name))?"
        case .leave: return "Leave \(chat.title)?"
        case .removeDevice(let m): return "Remove \(m.name)?"
        case .forget(let m): return "Remove \(firstName(m.name))?"
        }
    }

    private func confirmMessage(_ item: DetailsConfirm) -> String {
        switch item {
        case .remove(let m): "\(firstName(m.name)) will stop receiving new messages from \(chat.title)."
        case .leave: "Your history stays on this device. You’ll stop receiving new messages from this group chat."
        case .removeDevice: "This device will stop keeping new messages for the chat."
        case .forget(let m): "\(firstName(m.name)) will be removed from your saved contacts. This chat stays."
        }
    }

    private func confirmButton(_ item: DetailsConfirm) -> String {
        switch item {
        case .remove: "Remove from group chat"
        case .leave: "Leave group chat"
        case .removeDevice: "Remove device"
        case .forget: "Remove contact"
        }
    }

    private func perform(_ item: DetailsConfirm) {
        let id = chat.id
        switch item {
        case .remove(let m), .removeDevice(let m):
            run { try await model.engine.action("remove_member", ["id": id, "member": m.id]) }
        case .leave:
            guard let me = chat.members.first(where: \.isMe) else { return }
            run { try await model.engine.action("remove_member", ["id": id, "member": me.id]) }
        case .forget(let m):
            run { try await model.engine.action("remove_contact", ["id": m.id]) }
        }
    }

    private func block() {
        guard let peer else { return }
        run {
            try await model.setBlocked(peer.id, true)
            model.selection = nil
            close()
        }
    }

    private func run(_ work: @escaping @MainActor () async throws -> Void) {
        guard !busy else { return }
        busy = true
        status = nil
        Task {
            defer { busy = false }
            do {
                try await work()
                try await model.refresh()
            } catch { status = error.localizedDescription }
        }
    }
}

private extension DetailsConfirm {
    var isLeave: Bool { if case .leave = self { true } else { false } }
}

// MARK: - Sheets (Paper: Rename group, Add members, Choose a delivery device)

private struct RenameGroupSheet: View {
    let chat: Chat
    @EnvironmentObject private var model: ChatsModel
    @Environment(\.dismiss) private var dismiss
    @State private var name = ""
    @State private var busy = false
    @State private var error: String?
    private var title: String { name.trimmingCharacters(in: .whitespacesAndNewlines) }

    var body: some View {
        DetailsDialog(title: "Rename group chat") {
            VStack(alignment: .leading, spacing: Theme.Space.s) {
                DetailsFieldLabel("Group name")
                TextField("Group name", text: $name).mycelField().onSubmit(save)
                if let error { StatusLine(text: error, isError: true) }
            }
            Button(action: save) { if busy { MycelLoader(scale: .small) } else { Text("Save") } }
                .buttonStyle(PrimaryButtonStyle(fullWidth: true))
                .disabled(title.isEmpty || title == chat.title || busy)
                .keyboardShortcut(.defaultAction)
        }
        .onAppear { name = chat.title }
    }

    private func save() {
        guard !title.isEmpty, title != chat.title, !busy else { return }
        busy = true
        Task {
            defer { busy = false }
            do {
                try await model.engine.action("rename_conversation", ["id": chat.id, "title": title])
                try await model.refresh()
                dismiss()
            } catch { self.error = error.localizedDescription }
        }
    }
}

private struct AddPeopleSheet: View {
    let chat: Chat
    let candidates: [Friend]
    @EnvironmentObject private var model: ChatsModel
    @Environment(\.dismiss) private var dismiss
    @State private var selected: Set<String> = []
    @State private var busy = false
    @State private var error: String?

    private var buttonTitle: String {
        let names = candidates.filter { selected.contains($0.id) }.map { firstName($0.name) }
        switch names.count {
        case 0: return "Add people"
        case 1: return "Add " + names[0]
        case 2: return "Add \(names[0]) and \(names[1])"
        default: return "Add \(names.count) people"
        }
    }

    var body: some View {
        DetailsDialog(title: "Add people") {
            ScrollView { FriendPicker(friends: candidates, selected: $selected) }
                .frame(maxHeight: 320).fixedSize(horizontal: false, vertical: true)
            if let error { StatusLine(text: error, isError: true) }
            Button {
                busy = true
                Task {
                    defer { busy = false }
                    do {
                        try await model.engine.action("add_members", ["id": chat.id, "members": selected.sorted()])
                        try await model.refresh()
                        dismiss()
                    } catch { self.error = error.localizedDescription }
                }
            } label: { if busy { MycelLoader(scale: .small) } else { Text(buttonTitle) } }
            .buttonStyle(PrimaryButtonStyle(fullWidth: true))
            .disabled(selected.isEmpty || busy)
            .keyboardShortcut(.defaultAction)
        }
    }
}

private struct AddDeviceSheet: View {
    let chat: Chat
    let candidates: [Friend]
    @EnvironmentObject private var model: ChatsModel
    @Environment(\.dismiss) private var dismiss
    @State private var choice: String?
    @State private var busy = false
    @State private var error: String?

    var body: some View {
        DetailsDialog(title: "Add a device",
                      message: "Choose a contact that will usually be online. It can store messages without reading them.") {
            if candidates.isEmpty {
                Text("Add the always-on device by its code first. Then choose it here.")
                    .font(Theme.meta).foregroundStyle(Theme.ink2).fixedSize(horizontal: false, vertical: true)
            } else {
                ScrollView {
                    VStack(spacing: 0) {
                        ForEach(candidates) { friend in
                            ChoiceRow(verbatim: friend.name, selected: choice == friend.id,
                                      showsDivider: friend.id != candidates.last?.id) { choice = friend.id }
                        }
                    }
                }
                .frame(maxHeight: 280).fixedSize(horizontal: false, vertical: true)
            }
            if let error { StatusLine(text: error, isError: true) }
            Button {
                guard let choice else { return }
                busy = true
                Task {
                    defer { busy = false }
                    do {
                        try await model.engine.action("add_keeper", ["id": chat.id, "keeper": choice])
                        try await model.refresh()
                        dismiss()
                    } catch { self.error = error.localizedDescription }
                }
            } label: { if busy { MycelLoader(scale: .small) } else { Text("Add device") } }
            .buttonStyle(PrimaryButtonStyle(fullWidth: true))
            .disabled(choice == nil || busy)
            .keyboardShortcut(.defaultAction)
        }
    }
}
