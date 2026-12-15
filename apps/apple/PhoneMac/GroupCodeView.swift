import SwiftUI
import UniformTypeIdentifiers

/// Group admissions require two people to confirm. A scanned or pasted
/// code only opens the review step. No contact is added until confirmation.
struct GroupCodeView: View {
    let group: Chat?
    @EnvironmentObject private var model: ChatsModel
    @Environment(\.dynamicTypeSize) private var typeSize
    @State private var input = ""
    @State private var review: Review?
    @State private var issued: Code?
    @State private var scanning = false
    @State private var choosingFile = false
    @State private var busy = false
    @State private var copied = false
    @State private var feedback: String?
    @State private var failure: String?
    @AccessibilityFocusState private var focus: Bool

    private struct Code: Decodable {
        let code, title, reference: String
        let expiresAt: Double
    }

    private struct Review: Decodable {
        let step, title, name, id, groupId, reference: String
        let expiresAt: Double
    }

    var body: some View {
        Page {
            if let review {
                confirmation(review)
            } else {
                if let failure { StatusLine(text: failure, isError: true).accessibilityIdentifier("groupFailure") }
                if let feedback { StatusLine(text: feedback, isError: false) }
                if let issued { output(issued) }
                else if let group { create(group) }
                if group != nil || issued == nil { entry }
            }
            if review != nil, let failure { StatusLine(text: failure, isError: true) }
            if busy { MycelLoader(scale: .small).frame(maxWidth: .infinity) }
        }
        .disabled(busy)
        .navigationTitle(group == nil ? "Join a group" : "Invite by code")
        #if os(iOS)
        .navigationBarTitleDisplayMode(.inline)
        #endif
        .fileImporter(isPresented: $choosingFile, allowedContentTypes: [.image]) { result in
            do { preview(try FriendInviteView.readQR(at: result.get())) }
            catch { failure = error.localizedDescription }
        }
    }

    private func create(_ group: Chat) -> some View {
        Card(title: "Invite people", footer: "A new code replaces the previous one. It closes after 10 minutes, 12 approvals or a restart. You approve each person.") {
            CardRow(icon: "person.2", verbatim: group.title,
                    detail: String(localized: "Your name, contact details and group title are included in the invitation."))
            ActionRow(icon: "qrcode", title: "Create invitation") {
                run {
                    issued = try await model.engine.call("group_invite_create", ["id": group.id])
                    copied = false
                    scanning = false
                    input = ""
                }
            }
            ActionRow(icon: "xmark.circle", title: "Revoke current invitation", showsDivider: false) {
                revoke(group)
            }
        }
    }

    private var entry: some View {
        Card(title: group == nil ? "Group invitation" : "Approve a response",
             footer: group == nil ? "Ask the group admin for an invitation. You’ll see who sent it before adding anyone."
                                  : "Scan the response shown on the other person’s device. You’ll review it before they join.") {
            VStack(alignment: .leading, spacing: Theme.Space.m) {
                if scanning { InviteCamera(onCode: preview).frame(height: 196) }
                TextField(group == nil ? "Paste invitation" : "Paste response", text: $input)
                    .autocorrectionDisabled().privacySensitive().mycelField()
                    #if os(iOS)
                    .textInputAutocapitalization(.never)
                    #endif
                    .submitLabel(.continue).onSubmit { preview(input) }
                    .accessibilityIdentifier("groupCodeInput")
                Button("Review code") { preview(input) }
                    .buttonStyle(PrimaryButtonStyle(fullWidth: true))
                    .disabled(input.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty)
                ViewThatFits(in: .horizontal) {
                    if !typeSize.isAccessibilitySize { HStack { scanButtons } }
                    VStack(alignment: .leading) { scanButtons }
                }
            }.padding(Theme.Space.m)
        }
    }

    @ViewBuilder private var scanButtons: some View {
        Button(scanning ? "Stop scanning" : "Scan QR code") { scanning.toggle() }
            .buttonStyle(SecondaryButtonStyle()).fixedSize(horizontal: !typeSize.isAccessibilitySize, vertical: true)
        Button("Choose image") { scanning = false; choosingFile = true }
            .buttonStyle(SecondaryButtonStyle()).fixedSize(horizontal: !typeSize.isAccessibilitySize, vertical: true)
    }

    private func confirmation(_ item: Review) -> some View {
        let approving = item.step == "approve"
        let peer = item.name.isEmpty ? String(localized: "Unnamed device") : item.name
        return VStack(alignment: .leading, spacing: Theme.Space.l) {
            Text(approving ? "Approve a new member?" : "Request to join?")
                .mycelType(Theme.Typo.emptyTitle).foregroundStyle(Theme.ink)
                .accessibilityAddTraits(.isHeader).accessibilityFocused($focus)
                .onAppear { focus = true }
            Card {
                CardRow(icon: "person.2", verbatim: item.title)
                CardRow(icon: "person", verbatim: peer,
                        detail: approving ? String(localized: "New member") : String(localized: "Group admin"),
                        showsDivider: false)
                DetailsDisclosure(title: "Device ID") {
                    Text(verbatim: item.id).font(.system(.footnote, design: .monospaced)).textSelection(.enabled)
                }
            }
            reference(item.reference)
            Text(approving
                 ? "This adds the person to your contacts. They’ll be able to read earlier messages in this group."
                 : "Your reply includes your name, public keys and, if available, a network address. The admin is added to your contacts. Share the reply only with them.")
                .mycelType(Theme.Typo.body).foregroundStyle(Theme.ink2)
                .fixedSize(horizontal: false, vertical: true)
            validUntil(item.expiresAt) {
                Button(approving ? "Approve member" : "Create response") { confirm(item) }
                    .buttonStyle(PrimaryButtonStyle(fullWidth: true))
            }
            Button("Cancel", role: .cancel) { review = nil; input = ""; failure = nil }
                .buttonStyle(SecondaryButtonStyle())
        }
    }

    private func output(_ item: Code) -> some View {
        VStack(alignment: .leading, spacing: Theme.Space.m) {
            Text(verbatim: item.title).mycelType(Theme.Typo.emptyTitle).foregroundStyle(Theme.ink)
                .accessibilityAddTraits(.isHeader)
            Text(group == nil
                 ? "Show this response to the admin. Once approved, the group will appear when your devices connect."
                 : "Ask each person to open New chat, choose Join a group by code, then scan this invitation.")
                .mycelType(Theme.Typo.body).foregroundStyle(Theme.ink2)
                .fixedSize(horizontal: false, vertical: true)
            validUntil(item.expiresAt) {
                if let image = FriendInviteView.qr(item.code) {
                    Image(image, scale: 1, label: Text("Group QR code")).interpolation(.none).resizable()
                        .scaledToFit().frame(maxWidth: 250, maxHeight: 250).padding(Theme.Space.m)
                        .background(Theme.qrGround, in: RoundedRectangle(cornerRadius: Theme.Radius.field))
                        .frame(maxWidth: .infinity)
                }
                reference(item.reference)
                ViewThatFits(in: .horizontal) {
                    if !typeSize.isAccessibilitySize { HStack { sharing(item) } }
                    VStack(alignment: .leading) { sharing(item) }
                }
            }
            if let group {
                Button("Revoke invitation", role: .destructive) { revoke(group) }
                    .buttonStyle(SecondaryButtonStyle(destructive: true))
            } else {
                Button("Done") { model.showCompose = false }.buttonStyle(PrimaryButtonStyle(fullWidth: true))
            }
        }
    }

    @ViewBuilder private func sharing(_ item: Code) -> some View {
        Button(copied ? "Copied" : "Copy code") {
            mycelCopy(item.code, expiresAfter: max(1, item.expiresAt / 1000 - Date.now.timeIntervalSince1970))
            copied = true
        }.buttonStyle(SecondaryButtonStyle()).fixedSize(horizontal: !typeSize.isAccessibilitySize, vertical: true)
        ShareLink(item: item.code) { Label("Share", systemImage: "square.and.arrow.up") }
            .buttonStyle(SecondaryButtonStyle()).fixedSize(horizontal: !typeSize.isAccessibilitySize, vertical: true)
    }

    private func reference(_ value: String) -> some View {
        VStack(alignment: .leading, spacing: Theme.Space.xs) {
            Text(verbatim: value).font(.system(.title2, design: .monospaced).weight(.semibold))
                .foregroundStyle(Theme.ink).accessibilityLabel(Text(value.map(String.init).joined(separator: " ")))
                .accessibilityIdentifier("groupReference")
            Text("Check that this matches the other device.")
                .mycelType(Theme.Typo.meta).foregroundStyle(Theme.ink2)
        }
    }

    private func validUntil<Actions: View>(_ timestamp: Double, @ViewBuilder actions: @escaping () -> Actions) -> some View {
        let end = Date(timeIntervalSince1970: timestamp / 1000)
        return TimelineView(.explicit([Date.now, end].sorted())) { time in
            VStack(alignment: .leading, spacing: Theme.Space.m) {
                if time.date < end {
                    Text("Expires at \(end, style: .time)").mycelType(Theme.Typo.meta).foregroundStyle(Theme.ink2)
                    actions()
                } else {
                    Text("This code has expired. Ask the admin for a new invitation.")
                        .mycelType(Theme.Typo.body).foregroundStyle(Theme.ink)
                    Button("Start over") { issued = nil; review = nil; input = ""; failure = nil }
                        .buttonStyle(SecondaryButtonStyle())
                }
            }
        }
    }

    private func preview(_ code: String) {
        guard !busy, review == nil else { return }
        scanning = false
        let value = code.trimmingCharacters(in: .whitespacesAndNewlines)
        run {
            let item: Review = try await model.engine.call("group_invite_preview", ["code": value])
            if let group {
                guard item.step == "approve", item.groupId == group.id else {
                    throw MycelError(String(localized: "Use a response for this group."))
                }
            } else if item.step != "respond" {
                throw MycelError(String(localized: "Use an invitation from the group admin."))
            }
            input = value
            review = item
        }
    }

    private func confirm(_ item: Review) {
        let code = input
        run {
            if item.step == "respond" {
                issued = try await model.engine.call("group_invite_respond", ["code": code])
                copied = false
            } else if item.step == "approve", group?.id == item.groupId {
                try await model.engine.action("group_invite_approve", ["code": code])
                feedback = String(localized: "Member added. You can review another response.")
            }
            review = nil
            input = ""
            try await model.refresh()
        }
    }

    private func revoke(_ group: Chat) {
        run {
            try await model.engine.action("group_invite_revoke", ["id": group.id])
            issued = nil
            input = ""
            scanning = false
            feedback = String(localized: "Invitation revoked. Existing members keep their access.")
        }
    }

    private func run(_ task: @escaping @MainActor () async throws -> Void) {
        guard !busy else { return }
        busy = true
        failure = nil
        feedback = nil
        Task {
            defer { busy = false }
            do { try await task() }
            catch { failure = error.localizedDescription }
        }
    }
}
