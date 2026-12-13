import SwiftUI

private struct SafetyCode: Decodable { let fingerprint: String; let verified: Bool }
private struct BlockedPerson: Decodable, Identifiable { let id, name: String }

/// The safety code shared by you and one contact, split into short groups so
/// two people can read it to each other. Same order as the Linux and Android apps.
struct SafetyCodeGrid: View {
    let code: String
    private var groups: [String] {
        let characters = Array(code.uppercased())
        return stride(from: 0, to: characters.count, by: 4).map { String(characters[$0..<min($0 + 4, characters.count)]) }
    }
    var body: some View {
        LazyVGrid(columns: Array(repeating: GridItem(.flexible(), spacing: Theme.Space.s), count: 4),
                  spacing: Theme.Space.m) {
            ForEach(Array(groups.enumerated()), id: \.offset) { _, group in
                Text(group).font(.system(size: 17, weight: .medium, design: .monospaced))
                    .foregroundStyle(Theme.ink).textSelection(.enabled)
            }
        }
        .padding(Theme.Space.l)
        .frame(maxWidth: .infinity)
        .background(Theme.fill, in: RoundedRectangle(cornerRadius: Theme.Radius.card, style: .continuous))
        .overlay(RoundedRectangle(cornerRadius: Theme.Radius.card, style: .continuous).strokeBorder(Theme.lineSoft))
        .accessibilityElement(children: .ignore)
        .accessibilityLabel("Safety code: " + groups.joined(separator: ", "))
    }
}

/// Compare and confirm the safety code with one contact. Embeddable: it lays out
/// as a plain stack, so it fits in a Page, a details pane or a Form section.
struct VerifyContact: View {
    let id: String
    let name: String
    /// Offers Block below the code. Contact details has its own Block row and turns this off.
    var includesBlock = true
    @EnvironmentObject private var model: ChatsModel
    @Environment(\.dismiss) private var dismiss
    @State private var value: SafetyCode?
    @State private var loading = true
    @State private var status: String?
    @State private var marking = false

    init(person: Chat.Member, includesBlock: Bool = true) {
        self.init(id: person.id, name: person.name, includesBlock: includesBlock)
    }

    init(id: String, name: String, includesBlock: Bool = true) {
        self.id = id
        self.name = name
        self.includesBlock = includesBlock
    }

    private var who: String { name.isEmpty ? "this contact" : name }

    var body: some View {
        VStack(alignment: .leading, spacing: Theme.Space.l) {
            Text("Compare this safety code with \(who), ideally in person. If it matches on both devices, no one is listening in between.")
                .font(Theme.body).foregroundStyle(Theme.ink2).fixedSize(horizontal: false, vertical: true)
            if loading {
                HStack { Spacer(); MycelLoader(scale: .small); Spacer() }.padding(.vertical, Theme.Space.l)
            } else if let value {
                SafetyCodeGrid(code: value.fingerprint)
                if value.verified {
                    HStack(spacing: Theme.Space.s) {
                        Image(systemName: "checkmark.shield.fill").foregroundStyle(Theme.accent)
                        VStack(alignment: .leading, spacing: 2) {
                            Text("Verified").font(Theme.bodyStrong).foregroundStyle(Theme.ink)
                            Text("You checked this code with \(who). Mycel will tell you if it changes.")
                                .font(Theme.meta).foregroundStyle(Theme.ink2)
                                .fixedSize(horizontal: false, vertical: true)
                        }
                    }
                    .accessibilityElement(children: .combine)
                } else {
                    Button { markVerified(value) } label: {
                        HStack(spacing: Theme.Space.s) {
                            if marking { MycelLoader(scale: .small) }
                            Text("Mark as verified")
                        }
                    }
                    .buttonStyle(PrimaryButtonStyle())
                    .disabled(marking)
                    Text("Only mark it verified once you've compared every group.")
                        .font(Theme.meta).foregroundStyle(Theme.ink3)
                }
            }
            if let status { StatusLine(text: status, isError: true) }
            if includesBlock {
                BlockContactButton(id: id, name: name) {
                    model.selection = nil
                    dismiss()
                }
            }
        }
        .task(id: id) { await load() }
    }

    private func load() async {
        loading = true
        defer { loading = false }
        do { value = try await model.engine.call("contact_verification", ["id": id]); status = nil }
        catch { status = error.localizedDescription }
    }

    private func markVerified(_ current: SafetyCode) {
        marking = true
        Task {
            defer { marking = false }
            do {
                value = try await model.engine.call("verify_contact", ["id": id, "fingerprint": current.fingerprint])
                status = nil
            } catch { status = error.localizedDescription }
        }
    }
}

/// Block or unblock one person, with a confirmation before blocking.
struct BlockContactButton: View {
    let id: String
    let name: String
    var blocked = false
    var onChange: () -> Void = {}
    @EnvironmentObject private var model: ChatsModel
    @State private var confirming = false
    @State private var status: String?

    private var who: String { name.isEmpty ? "this contact" : name }

    var body: some View {
        VStack(alignment: .leading, spacing: Theme.Space.s) {
            Button(blocked ? "Unblock \(who)" : "Block \(who)") {
                if blocked { set(false) } else { confirming = true }
            }
            .buttonStyle(SecondaryButtonStyle(destructive: !blocked))
            if let status { StatusLine(text: status, isError: true) }
        }
        .modifier(BlockConfirmation(name: name, isPresented: $confirming) { set(true) })
    }

    private func set(_ block: Bool) {
        Task {
            do {
                try await model.setBlocked(id, block)
                onChange()
            } catch { status = error.localizedDescription }
        }
    }
}

/// The "Block Maya?" confirmation, shared by contact details and VerifyContact.
struct BlockConfirmation: ViewModifier {
    let name: String
    @Binding var isPresented: Bool
    let block: () -> Void
    private var first: String { name.split(separator: " ").first.map(String.init) ?? "this contact" }
    func body(content: Content) -> some View {
        content.alert("Block \(name.isEmpty ? "this contact" : first)?", isPresented: $isPresented) {
            Button("Block", role: .destructive, action: block)
            Button("Cancel", role: .cancel) {}
        } message: {
            Text("Their private chat will be hidden, and their messages, contact requests and calls will be blocked. You can still see each other in shared groups.")
        }
    }
}

extension ChatsModel {
    // contacts: block or unblock someone, then reload so chats and contacts update.
    func setBlocked(_ id: String, _ block: Bool) async throws {
        try await engine.action("set_peer_blocked", ["id": id, "block": block])
        try await refresh()
    }
}

/// People you've blocked, each with Unblock. Linked from Privacy settings.
struct BlockedContacts: View {
    @EnvironmentObject private var model: ChatsModel
    @State private var people: [BlockedPerson] = []
    @State private var loaded = false
    @State private var working: String?
    @State private var status: String?

    var body: some View {
        Page {
            if !loaded {
                HStack { Spacer(); MycelLoader(label: "Loading"); Spacer() }.padding(.top, Theme.Space.xxl)
            } else if people.isEmpty {
                EmptyState(symbol: "hand.raised", title: "No one is blocked",
                           message: "When you block someone, they can't message or call you. They'll appear here.")
                    .frame(maxWidth: .infinity)
            } else {
                Card(footer: "Blocked people can't message you, call you or send you contact requests. They aren't told.") {
                    ForEach(Array(people.enumerated()), id: \.element.id) { index, person in
                        HStack(spacing: Theme.Space.m) {
                            Avatar(key: person.id, size: Theme.Size.avatarHeader)
                            Text(person.name.isEmpty ? "Unknown person" : person.name)
                                .font(Theme.body).foregroundStyle(Theme.ink).lineLimit(1)
                            Spacer(minLength: Theme.Space.s)
                            Button { unblock(person) } label: {
                                if working == person.id { MycelLoader(scale: .small) } else { Text("Unblock") }
                            }
                            .buttonStyle(SecondaryButtonStyle())
                            .disabled(working != nil)
                            .accessibilityLabel("Unblock " + (person.name.isEmpty ? "this person" : person.name))
                        }
                        .padding(.horizontal, Theme.Space.m).padding(.vertical, Theme.Space.s)
                        if index < people.count - 1 {
                            Rectangle().fill(Theme.lineSoft).frame(height: 1)
                                .padding(.leading, Theme.Space.m + Theme.Size.avatarHeader + Theme.Space.m)
                        }
                    }
                }
            }
            if let status { StatusLine(text: status, isError: true) }
        }
        .navigationTitle("Blocked people")
        .task(id: model.revision) { await load() }
    }

    private func load() async {
        do { people = try await model.engine.call("blocked_contacts"); status = nil }
        catch { status = error.localizedDescription }
        loaded = true
    }

    private func unblock(_ person: BlockedPerson) {
        working = person.id
        Task {
            defer { working = nil }
            do {
                try await model.setBlocked(person.id, false)
                await load()
            } catch { status = error.localizedDescription }
        }
    }
}
