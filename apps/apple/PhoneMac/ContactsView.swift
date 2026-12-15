import SwiftUI

/// One saved contact as the core lists it (list_contacts).
struct ContactEntry: Decodable, Identifiable, Hashable {
    let id: String
    let name: String
    let awaitingKeys: Bool
    var online: Bool? = nil
    var nearby: Bool? = nil

    init(_ friend: Friend) { id = friend.id; name = friend.name; awaitingKeys = friend.awaitingKeys }

    var displayName: String { name.isEmpty ? "New contact" : name }
    var firstName: String { name.split(separator: " ").first.map(String.init) ?? "this contact" }
}

extension ChatsModel {
    // contacts: the direct chat with one person, created if it doesn't exist yet.
    func directChat(with id: String) async throws -> Chat {
        if let chat = chats.first(where: { $0.direct && !$0.request && $0.members.contains { !$0.isMe && $0.id == id } }) {
            return chat
        }
        let chat: Chat = try await engine.call("create_conversation", ["members": [id]])
        try await refresh()
        return chats.first { $0.matches(chat.id) } ?? chat
    }

    // contacts: on Mac, bring the main chats window forward after opening a chat
    // or call from another window (Contacts). No-op on iPhone.
    func focusChatsWindow() {
        #if os(macOS)
        if let window = NSApp.windows.first(where: { $0.identifier?.rawValue.hasPrefix("chats") == true && $0.isVisible })
            ?? NSApp.windows.first(where: { $0.identifier?.rawValue.hasPrefix("chats") == true }) {
            window.makeKeyAndOrderFront(nil)
            NSApp.activate(ignoringOtherApps: true)
        }
        #endif
    }
}

/// Contacts (Paper: "Manage contacts", "Contact details", "Remove a contact").
/// Navigates within itself, so it works as its own Mac window, an iPhone sheet,
/// or pushed from Settings, without nesting navigation stacks.
struct ContactsRoot: View {
    @EnvironmentObject private var model: ChatsModel
    @EnvironmentObject private var shell: ShellState
    @ObservedObject private var presence = PresenceStore.shared
    @Environment(\.dismiss) private var dismiss
    @Environment(\.inShellPanel) private var inPanel
    @Environment(\.pageGround) private var ground
    @State private var route: Route = .list
    @State private var contacts: [ContactEntry]?
    @State private var blocked: Set<String> = []
    @State private var query = ""
    @State private var adding = false
    @State private var status: String?

    enum Route: Hashable { case list, contact(String), safetyCode(String) }

    private var all: [ContactEntry] { contacts ?? model.friends.map(ContactEntry.init) }

    var body: some View {
        VStack(spacing: 0) {
            switch route {
            case .list:
                // In a rail panel the sheet already says "Contacts".
                if !inPanel {
                    ContactsHeader(title: "Contacts", back: nil) {
                        #if os(iOS)
                        Button("Done") { dismiss() }.font(Theme.name).foregroundStyle(Theme.accent)
                        #endif
                    }
                }
                list
            case .contact(let id):
                if let person = all.first(where: { $0.id == id }) {
                    ContactsHeader(title: person.displayName, back: { route = .list }) { EmptyView() }
                    ContactDetails(person: person, blocked: blocked.contains(id),
                                   verify: { route = .safetyCode(id) },
                                   leave: leave, changed: { Task { await load() } }, removed: {
                        route = .list
                        Task { await load() }
                    })
                } else {
                    ContactsHeader(title: "Contacts", back: { route = .list }) { EmptyView() }
                    EmptyState(symbol: "person.crop.circle.badge.questionmark", title: "Contact not found",
                               message: "This contact may have been removed.")
                        .frame(maxWidth: .infinity, maxHeight: .infinity)
                }
            case .safetyCode(let id):
                let name = all.first { $0.id == id }?.name ?? ""
                ContactsHeader(title: "Safety code", back: { route = .contact(id) }) { EmptyView() }
                Page { VerifyContact(id: id, name: name, includesBlock: false) }
            }
        }
        .background(ground)
        #if os(macOS)
        .frame(minWidth: inPanel ? nil : 420, minHeight: inPanel ? nil : 460)
        .onExitCommand { if route != .list { goBack() } }
        #endif
        .task(id: model.revision) { await load() }
        .sheet(isPresented: $adding) {
            if let profile = model.profile { FriendInviteView(profile: profile, startOn: .enter) }
            else { MycelLoader(label: "Opening Mycel").padding(Theme.Space.xxl) }
        }
    }

    private var filtered: [ContactEntry] {
        let text = query.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !text.isEmpty else { return all }
        return all.filter { $0.name.localizedCaseInsensitiveContains(text) }
    }

    /// People nearby who aren't contacts yet (host ContactsPanel's ochre hint).
    @State private var strangers: [String] = []

    /// The host's ContactsPanel: add, the nearby hint, a count, search, then people.
    private var list: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 0) {
                Button { adding = true } label: {
                    HStack(spacing: Theme.Space.m) {
                        Image(systemName: "plus").font(.system(size: 15, weight: .semibold))
                            .foregroundStyle(Theme.onAccent).frame(width: 36, height: 36)
                            .background(Theme.accent, in: Circle())
                        VStack(alignment: .leading, spacing: 1) {
                            Text("Add a contact").font(.system(size: 14.5, weight: .semibold)).foregroundStyle(Theme.ink)
                            Text("Paste or scan their contact code").font(.system(size: 12.5)).foregroundStyle(Theme.ink3)
                        }
                        Spacer()
                    }
                    .padding(.horizontal, 10).padding(.vertical, Theme.Space.s).contentShape(Rectangle())
                }
                .buttonStyle(.plain)
                .modifier(SidebarRowBackground(selected: false))
                .padding(.horizontal, -10)
                .accessibilityIdentifier("addContact")

                if !strangers.isEmpty {
                    Button { shell.open(.nearby) } label: {
                        HStack(spacing: 10) {
                            Circle().fill(Theme.nearby).frame(width: 8, height: 8)
                            Text(strangers.count == 1 ? "\(strangers[0]) is nearby. Add them?"
                                 : "\(strangers.count) people nearby aren’t in your contacts.")
                                .font(.system(size: 13.5)).foregroundStyle(Theme.ink)
                                .multilineTextAlignment(.leading)
                            Spacer(minLength: 0)
                        }
                        .padding(.horizontal, 14).padding(.vertical, Theme.Space.m)
                        .background(Theme.nearbySoft, in: RoundedRectangle(cornerRadius: Theme.Radius.row, style: .continuous))
                        .contentShape(Rectangle())
                    }
                    .buttonStyle(.plain)
                    .padding(.top, Theme.Space.l)
                }

                Text(all.isEmpty ? "Contacts" : "\(all.count) \(all.count == 1 ? "contact" : "contacts")")
                    .font(.system(size: 13, weight: .semibold)).foregroundStyle(Theme.ink3)
                    .padding(.top, 22).padding(.bottom, 6)
                    .accessibilityAddTraits(.isHeader)

                SearchField(text: $query, prompt: "Search names")
                    .accessibilityIdentifier("contactSearch")
                .padding(.bottom, Theme.Space.s)

                if contacts == nil && model.friends.isEmpty {
                    MycelLoader(label: "Loading contacts").frame(maxWidth: .infinity).padding(.vertical, Theme.Space.xl)
                } else if all.isEmpty {
                    Text("No contacts yet. Ask someone for their code, or add someone nearby.")
                        .font(.system(size: 13.5)).foregroundStyle(Theme.ink2).padding(.vertical, Theme.Space.xs)
                        .fixedSize(horizontal: false, vertical: true)
                } else if filtered.isEmpty {
                    Text("No contacts match “\(query.trimmingCharacters(in: .whitespaces))”.")
                        .font(.system(size: 13.5)).foregroundStyle(Theme.ink2).padding(.vertical, Theme.Space.xs)
                } else {
                    VStack(spacing: 0) {
                        ForEach(filtered.sorted { $0.displayName.localizedCaseInsensitiveCompare($1.displayName) == .orderedAscending }) { person in
                            row(person)
                        }
                    }
                    .padding(.horizontal, -10)
                }
                if let status { StatusLine(text: status, isError: true).padding(.top, Theme.Space.m) }
            }
            .padding(.horizontal, Theme.Space.xl).padding(.top, inPanel ? Theme.Space.s : Theme.Space.l)
            .padding(.bottom, 28)
            .frame(maxWidth: 560).frame(maxWidth: .infinity)
        }
        .background(inPanel ? ground : Theme.surface)
    }

    private func row(_ person: ContactEntry) -> some View {
        let reach = blocked.contains(person.id) || person.awaitingKeys ? nil : presence.presence(of: person.id)
        return ContactRowButton(action: { route = .contact(person.id) }) {
            HStack(spacing: Theme.Space.m) {
                Avatar(key: person.id, name: person.displayName, size: 36, presence: reach,
                       ring: inPanel ? ground : Theme.surface)
                VStack(alignment: .leading, spacing: 1) {
                    Text(person.displayName).font(.system(size: 14.5, weight: .medium)).foregroundStyle(Theme.ink)
                        .lineLimit(1)
                    if let detail = statusText(person) {
                        Text(detail).font(.system(size: 12.5)).foregroundStyle(statusColor(person, reach)).lineLimit(2)
                    }
                }
                Spacer(minLength: Theme.Space.s)
                Disclosure()
            }
        }
        .accessibilityIdentifier("contact-" + person.id)
        .contextMenu {
            Button("Message") { message(person) }.disabled(person.awaitingKeys || blocked.contains(person.id))
            Button("Safety code") { route = .safetyCode(person.id) }.disabled(person.awaitingKeys)
            Button("Show details") { route = .contact(person.id) }
        }
    }

    private func statusColor(_ person: ContactEntry, _ reach: PeerPresence?) -> Color {
        if blocked.contains(person.id) { return Theme.danger }
        return reach?.color ?? Theme.ink3
    }

    private func statusText(_ person: ContactEntry) -> String? {
        if blocked.contains(person.id) { return "Blocked" }
        if person.awaitingKeys { return "Waiting to connect once before you can start a chat" }
        return presence.presence(of: person.id)?.label ?? "No live connection"
    }

    private func goBack() {
        switch route {
        case .safetyCode(let id): route = .contact(id)
        default: route = .list
        }
    }

    private func load() async {
        do {
            let list: [ContactEntry] = try await model.engine.call("list_contacts")
            struct Blocked: Decodable { let id: String }
            let people: [Blocked] = try await model.engine.call("blocked_contacts")
            contacts = list
            blocked = Set(people.map(\.id))
            struct Near: Decodable { let name: String; let isContact: Bool }
            if let near: [Near] = try? await model.engine.call("list_nearby") {
                strangers = near.filter { !$0.isContact }.map(\.name)
            }
            status = nil
        } catch { status = error.localizedDescription }
    }

    private func message(_ person: ContactEntry) {
        Task {
            do {
                let chat = try await model.directChat(with: person.id)
                model.showCompose = false
                model.selection = chat.id
                leave()
            } catch { status = error.localizedDescription }
        }
    }

    /// After opening a chat or call: bring the chats window forward on Mac, close the sheet on iPhone.
    private func leave() {
        shell.panel = nil
        #if os(macOS)
        model.focusChatsWindow()
        #else
        if !inPanel { dismiss() }
        #endif
    }
}

/// Header with an optional back chevron and a serif title, as in the Paper narrow window.
private struct ContactsHeader<Trailing: View>: View {
    let title: String
    let back: (() -> Void)?
    @ViewBuilder var trailing: Trailing
    @Environment(\.pageGround) private var ground
    var body: some View {
        VStack(spacing: 0) {
            HStack(spacing: Theme.Space.s) {
                if let back {
                    Button(action: back) { Image(systemName: "chevron.left") }
                        .buttonStyle(QuietIconButtonStyle())
                        .accessibilityLabel("Back")
                        .keyboardShortcut("[", modifiers: .command)
                }
                Text(title).mycelType(Theme.Typo.emptyTitle).foregroundStyle(Theme.ink).lineLimit(1)
                Spacer()
                trailing
            }
            .padding(.horizontal, Theme.Space.l).frame(height: 50)
            Rectangle().fill(Theme.lineSoft).frame(height: 1)
        }
        .background(ground)
    }
}

/// A person row (host `.p-person`): rounded hover highlight, no hairlines.
private struct ContactRowButton<Label: View>: View {
    let action: () -> Void
    @ViewBuilder var label: Label
    var body: some View {
        Button(action: action) {
            label.padding(.vertical, Theme.Space.s).padding(.horizontal, 10)
                .frame(minHeight: 52)
                .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .modifier(SidebarRowBackground(selected: false))
    }
}

/// Contact details (Paper: "Contact details", "Remove a contact").
private struct ContactDetails: View {
    let person: ContactEntry
    let blocked: Bool
    let verify: () -> Void
    let leave: () -> Void
    let changed: () -> Void
    let removed: () -> Void
    @EnvironmentObject private var model: ChatsModel
    @State private var confirmRemove = false
    @State private var confirmBlock = false
    @State private var working = false
    @State private var status: String?

    private var reachable: Bool { !person.awaitingKeys && !blocked }

    var body: some View {
        Page {
            VStack(spacing: Theme.Space.m) {
                Avatar(key: person.id, size: Theme.Size.avatarLarge)
                Text(person.displayName).mycelType(Theme.Typo.emptyTitle).foregroundStyle(Theme.ink)
                    .multilineTextAlignment(.center)
                if blocked {
                    Text("Blocked").font(Theme.meta).foregroundStyle(Theme.danger)
                } else if person.awaitingKeys {
                    Text("Waiting for first connection").font(Theme.meta).foregroundStyle(Theme.ink2)
                } else if person.nearby == true {
                    Text("Nearby").font(Theme.meta).foregroundStyle(Theme.ink2)
                }
            }
            .frame(maxWidth: .infinity)

            HStack(spacing: 0) {
                action("Message", icon: "envelope") { message() }
                action("Audio", icon: "phone") { call(video: false) }
                action("Video", icon: "video") { call(video: true) }
            }
            .disabled(!reachable || working)

            if person.awaitingKeys {
                Text("Mycel will finish adding \(person.firstName) when your devices can reach each other. A full contact code also works while \(person.firstName) is offline.")
                    .font(Theme.body).foregroundStyle(Theme.ink2).fixedSize(horizontal: false, vertical: true)
            }

            Card {
                if !person.awaitingKeys {
                    Button(action: verify) {
                        CardRow(icon: "checkmark.shield", title: "Safety code",
                                detail: "Check that no one is between you and \(person.firstName).") { Disclosure() }
                    }.buttonStyle(.plain)
                }
                Button {
                    if blocked { setBlocked(false) } else { confirmBlock = true }
                } label: {
                    CardRow(icon: "hand.raised", destructive: true,
                            title: blocked ? "Unblock \(person.firstName)" : "Block \(person.firstName)")
                }.buttonStyle(.plain)
                Button { confirmRemove = true } label: {
                    CardRow(icon: "xmark", destructive: true, title: "Remove contact", showsDivider: false) {
                        Disclosure()
                    }
                }.buttonStyle(.plain)
            }
            if let status { StatusLine(text: status, isError: true) }
        }
        .alert("Remove \(person.firstName)?", isPresented: $confirmRemove) {
            Button("Remove contact", role: .destructive) { remove() }
            Button("Cancel", role: .cancel) {}
        } message: {
            Text("\(person.firstName) will be removed from your saved contacts.")
        }
        .modifier(BlockConfirmation(name: person.name, isPresented: $confirmBlock) { setBlocked(true) })
    }

    private func action(_ title: String, icon: String, run: @escaping () -> Void) -> some View {
        Button(action: run) {
            VStack(spacing: Theme.Space.s) {
                Image(systemName: icon).font(.system(size: 16, weight: .medium)).foregroundStyle(Theme.accent)
                    .frame(width: 44, height: 44).background(Theme.accentSoft, in: Circle())
                Text(title).mycelType(Theme.Typo.bubbleMeta.weight(.medium)).foregroundStyle(Theme.ink)
            }
            .frame(maxWidth: .infinity).contentShape(Rectangle())
        }
        .buttonStyle(DimmedWhenDisabled())
        .accessibilityLabel(title == "Message" ? "Message \(person.displayName)" : "\(title) call \(person.displayName)")
    }

    private func message() {
        run {
            let chat = try await model.directChat(with: person.id)
            model.showCompose = false
            model.selection = chat.id
            leave()
        }
    }

    private func call(video: Bool) {
        run {
            let chat = try await model.directChat(with: person.id)
            model.selection = chat.id
            model.startCall(chat, video: video)
            leave()
        }
    }

    private func remove() {
        run {
            try await model.engine.action("remove_contact", ["id": person.id])
            try await model.refresh()
            removed()
        }
    }

    private func setBlocked(_ block: Bool) {
        run {
            try await model.setBlocked(person.id, block)
            changed()
        }
    }

    private func run(_ work: @escaping () async throws -> Void) {
        working = true
        Task {
            defer { working = false }
            do { try await work(); status = nil } catch { status = error.localizedDescription }
        }
    }
}

/// Plain button that fades when disabled.
private struct DimmedWhenDisabled: ButtonStyle {
    @Environment(\.isEnabled) private var enabled
    func makeBody(configuration: Configuration) -> some View {
        configuration.label.opacity(enabled ? (configuration.isPressed ? 0.7 : 1) : 0.45)
    }
}
