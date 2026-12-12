import SwiftUI

private struct SharingDevice: Decodable, Identifiable { let id, name: String; let role, state: String? }
private struct SharingStatus: Decodable { let step: String; let code, conversation, title: String? }
private struct SharingPreview: Decodable { let step, name: String; let devices: [SharingDevice]; let ownDevices: [SharingDevice]? }

/// Share a private chat with both people's other devices, as a guided set of steps.
/// The steps travel as messages in the chat itself, so no one copies or pastes anything;
/// a paste box is kept behind "Other ways to share" for when a message can't get through.
struct SharedPrivateChat: View {
    let chat: Chat
    let initialCode: String?
    /// True when shown inside another screen (chat details); false when presented as a sheet.
    var embedded = false
    @EnvironmentObject private var model: ChatsModel
    @Environment(\.dismiss) private var dismiss
    @State private var selected: Set<String> = []
    @State private var available: [SharingDevice] = []
    @State private var state: SharingStatus?
    @State private var review: SharingPreview?
    @State private var reviewCode = ""
    @State private var pasted = ""
    @State private var sent: Set<String> = []
    @State private var busy = false
    @State private var status: String?

    private var other: String { chat.title.split(separator: " ").first.map(String.init) ?? chat.title }

    var body: some View {
        if embedded {
            content
        } else {
            NavigationStack {
                content
                    .navigationTitle("Share with my devices")
                    .toolbar { ToolbarItem(placement: .cancellationAction) { Button("Close") { dismiss() } } }
            }
            #if os(macOS)
            .frame(width: 460, height: 600)
            #endif
        }
    }

    private var content: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: Theme.Space.xl) {
                if let review { reviewSteps(review) }
                else if let state { stateSteps(state) }
                else if status == nil { PageLoader(label: "Checking this chat") }
                if let status { StatusLine(text: status, isError: true) }
                Text("This makes a new chat for you, \(other) and the devices you both approve. This chat and its history stay as they are. Each device sends as itself, and you both manage the new chat.")
                    .font(Theme.meta).foregroundStyle(Theme.ink3).fixedSize(horizontal: false, vertical: true)
                if review == nil { otherWays }
            }
            .padding(Theme.Space.l)
            .frame(maxWidth: 520, alignment: .leading).frame(maxWidth: .infinity)
        }
        .background(Theme.surface)
        .disabled(busy)
        .task {
            do {
                try await refresh()
                let all: [SharingDevice] = try await model.engine.call("link_devices")
                available = all.filter { $0.role == "companion" && $0.state == "linked" }
                if let initialCode { try await preview(initialCode) } else { await findReply() }
            } catch { status = error.localizedDescription }
        }
    }

    // MARK: Steps for where this chat's sharing stands

    @ViewBuilder private func stateSteps(_ state: SharingStatus) -> some View {
        if let room = state.conversation {
            heading(icon: "checkmark.circle", title: "Your shared chat is ready",
                    message: "\(state.title ?? "The shared chat") includes the devices you both approved.")
            Button("Open shared chat") {
                model.selection = room
                dismiss()
            }.buttonStyle(PrimaryButtonStyle(fullWidth: true))
        } else {
            switch state.step {
            case "none":
                StepIndicator(current: 1, total: 3)
                heading(icon: "laptopcomputer.and.iphone", title: "Choose your devices",
                        message: "Pick which of your other devices should be in a new shared chat with \(other). \(other) approves it and can add their own devices.")
                devicePicker
                Button { start() } label: { busyLabel("Ask \(other)") }
                    .buttonStyle(PrimaryButtonStyle(fullWidth: true))
                    .disabled(selected.isEmpty && available.isEmpty)
            case "offer":
                StepIndicator(current: 2, total: 3)
                heading(icon: "paperplane", title: "Waiting for \(other)",
                        message: "Mycel sent \(other) your request in this chat. When they approve it, their reply arrives here too. Come back to this screen to finish. The request lasts 10 minutes.")
                Button { Task { await findReply(reportMissing: true) } } label: { busyLabel("Check for a reply") }
                    .buttonStyle(PrimaryButtonStyle(fullWidth: true))
                cancelButton
            case "response":
                StepIndicator(current: 2, total: 3)
                heading(icon: "paperplane", title: "Waiting for \(other) to finish",
                        message: "You approved. Mycel sent your answer to \(other) in this chat. The shared chat appears once they create it.")
                Button { Task { await findReply(reportMissing: true) } } label: { busyLabel("Check for a reply") }
                    .buttonStyle(PrimaryButtonStyle(fullWidth: true))
                cancelButton
            case "pending":
                StepIndicator(current: 3, total: 3)
                heading(icon: "hourglass", title: "Setting up the shared chat",
                        message: "Mycel is adding everyone’s devices. This can take a moment while they come online.")
                Button { perform { self.state = try await model.engine.call("direct_share_retry", ["id": chat.id]) } } label: {
                    busyLabel("Try again")
                }.buttonStyle(SecondaryButtonStyle(fullWidth: true))
            default:
                EmptyView()
            }
        }
    }

    // MARK: Steps for a request or reply from the other person

    @ViewBuilder private func reviewSteps(_ review: SharingPreview) -> some View {
        switch review.step {
        case "accept":
            StepIndicator(current: 1, total: 3)
            heading(icon: "person.2", title: "\(review.name) wants to share this chat",
                    message: "\(review.name) is starting a new shared chat that includes their devices below. Add any of your own devices, then approve.")
            devices(review.devices, title: "\(review.name)’s devices")
            devicePicker
            Button { confirm() } label: { busyLabel("Approve") }.buttonStyle(PrimaryButtonStyle(fullWidth: true))
            Button("Not now") { self.review = nil }.buttonStyle(SecondaryButtonStyle(fullWidth: true))
        case "authorize":
            StepIndicator(current: 3, total: 3)
            heading(icon: "checkmark.circle", title: "\(review.name) approved",
                    message: "Create the shared chat to bring in these devices.")
            devices(review.devices, title: "\(review.name)’s devices")
            devices(review.ownDevices ?? [], title: "Your devices")
            Button { confirm() } label: { busyLabel("Create the shared chat") }.buttonStyle(PrimaryButtonStyle(fullWidth: true))
            Button("Not now") { self.review = nil }.buttonStyle(SecondaryButtonStyle(fullWidth: true))
        default:
            StepIndicator(current: 3, total: 3)
            heading(icon: "checkmark.circle", title: "Finish setting up",
                    message: "\(review.name) created the shared chat. Join it to add your approved devices.")
            devices(review.devices, title: "\(review.name)’s devices")
            devices(review.ownDevices ?? [], title: "Your devices")
            Button { confirm() } label: { busyLabel("Join the shared chat") }.buttonStyle(PrimaryButtonStyle(fullWidth: true))
            Button("Not now") { self.review = nil }.buttonStyle(SecondaryButtonStyle(fullWidth: true))
        }
    }

    // MARK: Pieces

    private func heading(icon: String, title: String, message: String) -> some View {
        VStack(alignment: .leading, spacing: Theme.Space.s) {
            HStack(spacing: Theme.Space.s) {
                Image(systemName: icon).font(.system(size: 16, weight: .semibold)).foregroundStyle(Theme.accent)
                Text(title).font(Theme.display(20)).foregroundStyle(Theme.ink)
            }
            Text(message).font(Theme.body).foregroundStyle(Theme.ink2).fixedSize(horizontal: false, vertical: true)
        }
        .accessibilityElement(children: .combine)
    }

    @ViewBuilder private func devices(_ list: [SharingDevice], title: String) -> some View {
        Card(title: title) {
            if list.isEmpty { CardRow(icon: "minus.circle", iconTint: Theme.ink3, title: "No devices", showsDivider: false) }
            ForEach(list) { device in
                CardRow(icon: "laptopcomputer", title: device.name, showsDivider: device.id != list.last?.id)
            }
        }
    }

    private var devicePicker: some View {
        Card(title: "Your other devices",
             footer: available.isEmpty ? "You haven’t linked another device yet. Link one in Settings, under Devices." : "Choose up to six.") {
            ForEach(available) { device in
                ChoiceRow(title: device.name, selected: selected.contains(device.id), showsDivider: device.id != available.last?.id) {
                    if !selected.insert(device.id).inserted { selected.remove(device.id) }
                    else if selected.count > 6 { selected.remove(device.id) }
                }
            }
            if available.isEmpty { CardRow(icon: "laptopcomputer", iconTint: Theme.ink3, title: "No linked devices", showsDivider: false) }
        }
    }

    private var cancelButton: some View {
        Button("Cancel request") {
            perform {
                try await model.engine.action("direct_share_clear", ["id": chat.id])
                try await refresh()
            }
        }.buttonStyle(SecondaryButtonStyle(fullWidth: true, destructive: true))
    }

    @ViewBuilder private func busyLabel(_ text: String) -> some View {
        if busy { MycelLoader(scale: .small) } else { Text(text) }
    }

    /// Fallbacks for when the chat can't carry the steps: send again, share elsewhere, or paste.
    private var otherWays: some View {
        Card {
            DetailsDisclosure(title: "Other ways to share") {
                if let code = state?.code, state?.conversation == nil || state?.step == "receipt" {
                    Text("If \(other) didn’t get the last step, send it again or share it another way.")
                        .font(Theme.meta).foregroundStyle(Theme.ink2).fixedSize(horizontal: false, vertical: true)
                    HStack(spacing: Theme.Space.s) {
                        Button(sent.contains(code) ? "Sent" : "Send again") { perform { try await send(code) } }
                            .buttonStyle(SecondaryButtonStyle()).disabled(sent.contains(code))
                        ShareLink(item: code) { Label("Share…", systemImage: "square.and.arrow.up") }
                            .buttonStyle(SecondaryButtonStyle())
                    }
                }
                Text("Got the step from \(other) some other way? Paste it here.")
                    .font(Theme.meta).foregroundStyle(Theme.ink2).fixedSize(horizontal: false, vertical: true)
                TextField("Paste from \(other)", text: $pasted).mycelField().autocorrectionDisabled()
                Button("Continue") { perform { try await preview(pasted.trimmingCharacters(in: .whitespacesAndNewlines)) } }
                    .buttonStyle(SecondaryButtonStyle())
                    .disabled(pasted.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty)
            }
        }
    }

    // MARK: Actions

    private func start() {
        perform {
            let next: SharingStatus = try await model.engine.call("direct_share_offer", ["id": chat.id, "devices": selected.sorted()])
            state = next
            if let code = next.code { try await send(code) }
        }
    }

    private func confirm() {
        perform {
            let next: SharingStatus = try await model.engine.call("direct_share_confirm",
                ["id": chat.id, "code": reviewCode, "devices": selected.sorted()])
            state = next
            review = nil
            reviewCode = ""
            pasted = ""
            if let code = next.code, next.step == "response" || next.step == "receipt" { try await send(code) }
            try await model.refresh()
        }
    }

    /// Steps travel as ordinary messages in this chat; the conversation shows them as "Private chat sharing".
    private func send(_ code: String) async throws {
        let _: ChatMessage = try await model.engine.call("send_message", ["id": chat.id, "body": code])
        sent.insert(code)
    }

    private func preview(_ code: String) async throws {
        review = try await model.engine.call("direct_share_preview", ["id": chat.id, "code": code])
        reviewCode = code
    }

    /// Looks for the newest step the other person sent in this chat and opens it if it still applies.
    private func findReply(reportMissing: Bool = false) async {
        do {
            let messages: [ChatMessage] = try await model.engine.call("list_messages", ["id": chat.id, "limit": 60])
            let expected = ["none": "accept", "offer": "authorize", "response": "finish"][state?.step ?? ""]
            if let expected, state?.conversation == nil,
               let latest = messages.last(where: { !$0.isMine && !$0.deleted && $0.isSharingCode }) {
                let found: SharingPreview = try await model.engine.call("direct_share_preview", ["id": chat.id, "code": latest.body])
                if found.step == expected {
                    review = found
                    reviewCode = latest.body
                    status = nil
                    return
                }
            }
        } catch {}
        if reportMissing { status = "No reply from \(other) yet." }
    }

    private func refresh() async throws { state = try await model.engine.call("direct_share_state", ["id": chat.id]) }

    private func perform(_ work: @escaping @MainActor () async throws -> Void) {
        guard !busy else { return }
        busy = true
        status = nil
        Task {
            defer { busy = false }
            do { try await work() } catch { status = error.localizedDescription; try? await refresh() }
        }
    }
}
