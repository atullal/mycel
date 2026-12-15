import SwiftUI

private struct SharingStatus: Decodable {
    let step: String
    let code, conversation: String?
    let devices: [SharingDevice]?
}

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
    @State private var consent = SharingConsent()
    @State private var state: SharingStatus?
    @State private var failedSend: String?
    @State private var pasted = ""
    @State private var sent: Set<String> = []
    @State private var busy = false
    @State private var status: String?

    private var other: String { SharingDevice.displayName(chat.title).split(separator: " ").first.map(String.init) ?? "" }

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
                if let status { StatusLine(text: status, isError: true) }
                if consent.review == nil, let failedSend, failedSend == state?.code {
                    Button("Send in chat") { perform { try await send(failedSend) } }
                        .buttonStyle(SecondaryButtonStyle(fullWidth: true))
                        .accessibilityIdentifier("sharingRetrySend")
                }
                if let review = consent.review { reviewSteps(review) }
                else if let state { stateSteps(state) }
                else if status == nil { PageLoader(label: String(localized: "Checking this chat")) }
                Text("Both people approve the devices in a new chat. Each device sends as itself. The history of this chat stays here.")
                    .font(Theme.meta).foregroundStyle(Theme.ink3).fixedSize(horizontal: false, vertical: true)
                if consent.review == nil, let state, ["none", "offer", "response", "receipt"].contains(state.step) {
                    otherWays
                }
            }
            .padding(Theme.Space.l)
            .frame(maxWidth: 520, alignment: .leading).frame(maxWidth: .infinity)
        }
        .background(Theme.surface)
        .disabled(busy)
        .task(id: chat.id) {
            busy = true
            defer { busy = false }
            consent = SharingConsent()
            state = nil
            status = nil
            pasted = ""
            failedSend = nil
            sent.removeAll()
            do {
                try await refresh()
                let all: [SharingDevice] = try await model.engine.call("link_devices")
                consent.load(all)
                if let initialCode { try await preview(initialCode) } else { await findReply() }
            } catch { status = error.localizedDescription }
        }
    }

    // MARK: Steps for where this chat's sharing stands

    @ViewBuilder private func stateSteps(_ state: SharingStatus) -> some View {
        if let room = state.conversation, state.step == "receipt" || state.step == "linked" {
            heading(icon: "checkmark.circle", title: "Your shared chat is ready",
                    message: "The shared chat includes the devices you both approved.")
            Button("Open shared chat") {
                model.selection = room
                dismiss()
            }.buttonStyle(PrimaryButtonStyle(fullWidth: true))
        } else {
            switch state.step {
            case "none":
                StepIndicator(current: 1, total: 3)
                heading(icon: "laptopcomputer.and.iphone", title: "Choose your devices",
                        message: "Choose which devices can read and send future messages. \(other) can also add devices.")
                devicePicker
                Button { start() } label: { busyLabel("Ask \(other)") }
                    .buttonStyle(PrimaryButtonStyle(fullWidth: true))
                    .accessibilityIdentifier("sharingStart")
            case "offer":
                StepIndicator(current: 2, total: 3)
                heading(icon: "paperplane", title: "Waiting for \(other)",
                        message: "The request lasts 10 minutes. Return here to review the devices after \(other) replies.")
                Button { perform { await findReply(reportMissing: true) } } label: { busyLabel("Check for a reply") }
                    .buttonStyle(PrimaryButtonStyle(fullWidth: true))
                cancelButton
                if let own = state.devices { devices(own, title: "Your devices") }
            case "response":
                StepIndicator(current: 2, total: 3)
                heading(icon: "paperplane", title: "Waiting for \(other) to finish",
                        message: "You approved the devices. Return here to join once \(other) creates the chat.")
                Button { perform { await findReply(reportMissing: true) } } label: { busyLabel("Check for a reply") }
                    .buttonStyle(PrimaryButtonStyle(fullWidth: true))
                cancelButton
                if let own = state.devices { devices(own, title: "Your devices") }
            case "pending":
                StepIndicator(current: 3, total: 3)
                heading(icon: "hourglass", title: "Setting up the shared chat",
                        message: "Mycel is adding everyone’s devices. This can take a moment while they come online.")
                Button { perform { self.state = try await model.engine.call("direct_share_retry", ["id": chat.id]) } } label: {
                    busyLabel("Try again")
                }.buttonStyle(SecondaryButtonStyle(fullWidth: true))
            default:
                StatusLine(text: String(localized: "This sharing step is unavailable. Update Mycel and try again."), isError: true)
            }
        }
    }

    // MARK: Steps for a request or reply from the other person

    @ViewBuilder private func reviewSteps(_ review: SharingPreview) -> some View {
        switch review.step {
        case .accept:
            StepIndicator(current: 1, total: 3)
            heading(icon: "person.2", title: "\(review.displayName) wants to share this chat",
                    message: "Review the devices below. Approving sends your choices to \(review.displayName).")
            devices(review.devices, title: "\(review.displayName)’s devices")
            devicePicker
            Button { confirm() } label: { busyLabel("Approve") }
                .buttonStyle(PrimaryButtonStyle(fullWidth: true))
                .disabled(consent.confirmationIDs == nil)
                .accessibilityIdentifier("sharingApprove")
        case .authorize, .finish:
            StepIndicator(current: 3, total: 3)
            if review.step == .authorize {
                heading(icon: "checkmark.circle", title: "\(review.displayName) approved",
                        message: "Create the shared chat to bring in these devices.")
            } else {
                heading(icon: "checkmark.circle", title: "Finish setting up",
                        message: "\(review.displayName) created the shared chat. Join it to add your approved devices.")
            }
            devices(review.devices, title: "\(review.displayName)’s devices")
            if let own = review.ownDevices { devices(own, title: "Your devices") }
            if consent.confirmationIDs == nil {
                StatusLine(text: String(localized: "Couldn’t verify the device lists. Ask for a new request."), isError: true)
            } else {
                Button { confirm() } label: {
                    busyLabel(review.step == .authorize ? "Create the shared chat" : "Join the shared chat")
                }.buttonStyle(PrimaryButtonStyle(fullWidth: true))
            }
        }
        Button("Not now") {
            consent.clear()
            pasted = ""
            status = nil
        }.buttonStyle(SecondaryButtonStyle(fullWidth: true))
    }

    // MARK: Pieces

    private func heading(icon: String, title: LocalizedStringKey, message: LocalizedStringKey) -> some View {
        VStack(alignment: .leading, spacing: Theme.Space.s) {
            HStack(spacing: Theme.Space.s) {
                Image(systemName: icon).font(.system(size: 16, weight: .semibold)).foregroundStyle(Theme.accent)
                Text(title).mycelType(Theme.Typo.emptyTitle).foregroundStyle(Theme.ink)
            }
            Text(message).font(Theme.body).foregroundStyle(Theme.ink2).fixedSize(horizontal: false, vertical: true)
        }
        .accessibilityElement(children: .combine)
    }

    @ViewBuilder private func devices(_ list: [SharingDevice], title: LocalizedStringKey) -> some View {
        Card(title: title) {
            if list.isEmpty { CardRow(icon: "minus.circle", title: "No devices", showsDivider: false) }
            ForEach(list) { device in
                CardRow(icon: "laptopcomputer", verbatim: device.displayName, detail: device.id,
                        showsDivider: device.id != list.last?.id)
            }
        }
    }

    private var deviceHint: LocalizedStringKey {
        if consent.available.isEmpty {
            if consent.requiresDevice { return "Link a device in Settings before approving this request." }
            if consent.review != nil { return "You can approve the other person’s devices without adding your own." }
            return "You can still send a request. The other person will need to choose a device."
        }
        if consent.atLimit { return "Six devices selected. Deselect one to choose another." }
        return consent.requiresDevice ? "Choose one to six devices." : "Choose up to six devices."
    }

    private var devicePicker: some View {
        Card(title: "Your other devices", footer: deviceHint) {
            ForEach(consent.available) { device in
                let selected = consent.selected.contains(device.id)
                ChoiceRow(verbatim: device.displayName, detail: device.id, selected: selected,
                          showsDivider: device.id != consent.available.last?.id) {
                    consent.toggle(device.id)
                }
                .disabled(!selected && consent.atLimit)
                .opacity(!selected && consent.atLimit ? 0.6 : 1)
            }
            if consent.available.isEmpty { CardRow(icon: "laptopcomputer", title: "No linked devices", showsDivider: false) }
        }
    }

    private var cancelButton: some View {
        Button("Cancel request") {
            perform {
                try await model.engine.action("direct_share_clear", ["id": chat.id])
                consent.clear()
                pasted = ""
                failedSend = nil
                try await refresh()
            }
        }.buttonStyle(SecondaryButtonStyle(fullWidth: true, destructive: true))
        .accessibilityIdentifier("sharingCancelRequest")
    }

    @ViewBuilder private func busyLabel(_ text: LocalizedStringKey) -> some View {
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
                        Button { perform { try await send(code) } } label: {
                            if sent.contains(code) { Text("Sent") } else { Text("Send again") }
                        }
                            .buttonStyle(SecondaryButtonStyle()).disabled(sent.contains(code))
                            .accessibilityIdentifier("sharingSendAgain")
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
            let next: SharingStatus = try await model.engine.call("direct_share_offer", ["id": chat.id, "devices": consent.selected.sorted()])
            consent.clear()
            state = next
            if let code = next.code, next.step == "offer" { try await send(code) }
        }
    }

    private func confirm() {
        guard let devices = consent.confirmationIDs else { return }
        let code = consent.code
        perform {
            let next: SharingStatus = try await model.engine.call("direct_share_confirm",
                ["id": chat.id, "code": code, "devices": devices])
            state = next
            consent.clear()
            pasted = ""
            if let code = next.code, next.step == "response" || next.step == "receipt" { try await send(code) }
            try await model.refresh()
        }
    }

    /// Steps travel as ordinary messages in this chat; the conversation shows them as "Private chat sharing".
    private func send(_ code: String) async throws {
        do {
            let _: ChatMessage = try await model.engine.call("send_message", ["id": chat.id, "body": code])
            sent.insert(code)
            failedSend = nil
        } catch {
            failedSend = code
            throw MycelError(String(localized: "Couldn’t send this step. Try again or share the code another way."))
        }
    }

    private func preview(_ code: String) async throws {
        let found: SharingPreview = try await model.engine.call("direct_share_preview", ["id": chat.id, "code": code])
        consent.begin(found, code: code)
    }

    /// Looks for the newest step the other person sent in this chat and opens it if it still applies.
    private func findReply(reportMissing: Bool = false) async {
        do {
            let messages: [ChatMessage] = try await model.engine.call("list_messages", ["id": chat.id, "limit": 60])
            let expected = ["none": "accept", "offer": "authorize", "response": "finish"][state?.step ?? ""]
            if let expected, state?.conversation == nil,
               let latest = messages.last(where: { !$0.isMine && !$0.deleted && $0.isSharingCode }) {
                let found: SharingPreview = try await model.engine.call("direct_share_preview", ["id": chat.id, "code": latest.body])
                if found.step.rawValue == expected {
                    consent.begin(found, code: latest.body)
                    status = nil
                    return
                }
            }
        } catch {}
        if reportMissing { status = String(localized: "No reply from \(other) yet.") }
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
