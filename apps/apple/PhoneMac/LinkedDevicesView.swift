import SwiftUI
import UniformTypeIdentifiers

private struct SharedGroup: Decodable, Identifiable { let id, title: String }
private struct DevicePreview: Decodable { let step, name, id: String; let groups: [SharedGroup]; let expiresAt: Double }
private struct LinkStep: Decodable { let step, code, state: String?; let remaining: [SharedGroup]? }
private struct LinkedDevice: Decodable, Identifiable { let id, name, role, state: String; let groups: [SharedGroup] }

struct LinkedDevicesView: View {
    @EnvironmentObject private var model: ChatsModel
    @State private var devices: [LinkedDevice] = []
    @State private var groups: Set<String> = []
    @State private var input = ""
    @State private var preview: DevicePreview?
    @State private var output: LinkStep?
    @State private var scanning = false
    @State private var busy = false
    @State private var removing: LinkedDevice?
    @State private var status: String?
    @State private var copied = false

    private var available: [Chat] { model.chats.filter { !$0.direct && !$0.isSelfChat && $0.active && !$0.request && $0.myRole == "admin" } }
    private let labels: [String: LocalizedStringKey] = ["accept": "Accept invitation", "authorize": "Authorize device", "finish": "Finish linking"]

    var body: some View {
        Page {
            Card(title: "Your devices",
                 footer: "Both devices keep their profiles, private messages and personal notes. To share future private messages, ask the other person for approval in Chat info.") {
                if devices.isEmpty {
                    CardRow(icon: "laptopcomputer", title: "This device only", showsDivider: false)
                }
                ForEach(Array(devices.enumerated()), id: \.element.id) { index, device in
                    deviceRow(device, last: index == devices.count - 1)
                }
            }
            flow
            if let status { StatusLine(text: status, isError: false) }
        }
        .navigationTitle("Linked devices").disabled(busy)
        .task {
            do {
                try await refresh()
                let saved: LinkStep = try await model.engine.call("link_pending")
                if saved.code != nil { output = saved }
            } catch { status = error.localizedDescription }
        }
        .confirmationDialog("Unlink this device?", isPresented: Binding(get: { removing != nil }, set: { if !$0 { removing = nil } }),
                            titleVisibility: .visible, presenting: removing) { device in
            Button("Remove group access", role: .destructive) { update(device, "link_revoke") }
        } message: { _ in Text("Mycel removes the shared group memberships as devices reconnect. Messages already received stay on the device.") }
    }

    private func deviceRow(_ device: LinkedDevice, last: Bool) -> some View {
        VStack(spacing: 0) {
            CardRow(icon: device.role == "companion" ? "iphone" : "laptopcomputer", verbatim: device.name,
                    detail: (device.state == "linked" ? "Linked" : "Waiting to finish")
                        + (device.groups.isEmpty ? "" : " · " + device.groups.map(\.title).joined(separator: ", ")),
                    showsDivider: false) {
                Button("Unlink") { removing = device }.buttonStyle(SecondaryButtonStyle(destructive: true))
            }
            if device.state != "linked" || device.role == "companion" {
                HStack {
                    Button(device.state == "linked" ? "Show the final code again" : "Retry pending changes") { update(device, "link_retry") }
                        .buttonStyle(SecondaryButtonStyle())
                    Spacer()
                }.padding(.horizontal, Theme.Space.m).padding(.bottom, Theme.Space.s)
            }
            DetailsDisclosure {
                Text(device.id).font(.system(size: 12, design: .monospaced)).foregroundStyle(Theme.ink2).textSelection(.enabled)
            }
            if !last { Rectangle().fill(Theme.lineSoft).frame(height: 1) }
        }
    }

    // MARK: Link flow

    @ViewBuilder private var flow: some View {
        if preview == nil, let code = output?.code {
            // A fresh link_offer returns only the code. Restored offers include the step.
            let step = output?.step ?? "offer"
            let number = step == "response" ? 2 : step == "receipt" ? 3 : 1
            let instruction: LocalizedStringKey = step == "response"
                ? "On your first device, scan or paste this response and choose Authorize device. Then enter its final code below."
                : step == "receipt" ? "On the second device, scan or paste this final code and choose Finish linking."
                : "Open Linked devices on the second device. Scan or paste this code there and accept the invitation. Then enter its response below."
            VStack(alignment: .leading, spacing: Theme.Space.l) {
                StepIndicator(current: number, total: 3)
                Text(step == "response" ? "Enter this code on your first device"
                     : step == "receipt" ? "Finish on the second device" : "Enter this code on the second device")
                    .mycelType(Theme.Typo.emptyTitle).foregroundStyle(Theme.ink)
                Text(instruction).font(Theme.body).foregroundStyle(Theme.ink2)
                codeBlock(code)
                if step == "response" {
                    Text("If you already shared this code, it can still be approved. Remove any access you granted from the first device if you didn't mean to.")
                        .font(Theme.meta).foregroundStyle(Theme.ink2)
                }
                HStack {
                    Button(copied ? "Copied" : "Copy code") { mycelCopy(code, expiresAfter: 600); copied = true }
                        .buttonStyle(PrimaryButtonStyle())
                    ShareLink(item: code) { Label("Share", systemImage: "square.and.arrow.up") }
                        .buttonStyle(SecondaryButtonStyle())
                }
                Group {
                    if step == "receipt" { Button("Done") { output = nil }.buttonStyle(SecondaryButtonStyle()) }
                    else {
                        Button(step == "response" ? "Clear this code" : "Cancel", role: .destructive) { run {
                            try await model.engine.action("link_cancel", [:])
                            output = nil
                            input = ""
                            scanning = false
                        } }.buttonStyle(SecondaryButtonStyle(destructive: true))
                    }
                }
            }
            .padding(Theme.Space.l)
            .environment(\.onFill, true)
            .background(Theme.fill, in: RoundedRectangle(cornerRadius: Theme.Radius.card, style: .continuous))
            .overlay(RoundedRectangle(cornerRadius: Theme.Radius.card, style: .continuous).strokeBorder(Theme.lineSoft))
            if step != "receipt" {
                codeEntry(title: step == "offer" ? "Enter the response code" : "Enter the final code")
            }
        } else if let preview {
            let number = preview.step == "accept" ? 1 : preview.step == "authorize" ? 2 : 3
            VStack(alignment: .leading, spacing: Theme.Space.l) {
                StepIndicator(current: number, total: 3)
                Text(labels[preview.step] ?? "Review device").mycelType(Theme.Typo.emptyTitle).foregroundStyle(Theme.ink)
                Text(preview.step == "authorize" ? "Check that this is the device you just set up."
                     : "Check the name below, then continue.").font(Theme.body).foregroundStyle(Theme.ink2)
                Card {
                    CardRow(icon: "laptopcomputer", verbatim: preview.name,
                            detail: preview.groups.isEmpty ? nil
                                : String(localized: "Will join \(preview.groups.map(\.title).formatted(.list(type: .and)))"),
                            showsDivider: false)
                    DetailsDisclosure { Text(preview.id).font(.system(size: 12, design: .monospaced)).foregroundStyle(Theme.ink2).textSelection(.enabled) }
                }
                VStack(alignment: .leading, spacing: Theme.Space.s) {
                    Label(preview.groups.isEmpty ? "No group messages will be shared." : "All past messages in the listed groups will be shared.", systemImage: "person.2")
                    Label("Private chats and personal notes stay on their original devices.", systemImage: "lock")
                }
                .mycelType(Theme.Typo.preview).foregroundStyle(Theme.ink2)
                .fixedSize(horizontal: false, vertical: true)
                Text("Expires at \(Date(timeIntervalSince1970: preview.expiresAt / 1000), style: .time)")
                    .font(Theme.meta).foregroundStyle(Theme.ink3)
                HStack {
                    Button(labels[preview.step] ?? "Continue") { run {
                        let next: LinkStep = try await model.engine.call("link_confirm", ["code": input])
                        output = next.code == nil ? nil : next
                        self.preview = nil
                        input = ""
                        copied = false
                        status = next.step == "linked" ? "Device linked." : nil
                    } }.buttonStyle(PrimaryButtonStyle())
                    Button("Cancel") { self.preview = nil; input = "" }.buttonStyle(SecondaryButtonStyle())
                }
            }
        } else {
            Card(title: "Link a new device",
                 footer: "The second device can read the full history of each selected group. You can link without sharing groups. Codes expire in ten minutes.") {
                if available.isEmpty {
                    CardRow(icon: "person.2", title: "No groups to share", detail: "Only groups you manage can be shared with a new device.", showsDivider: false)
                }
                ForEach(Array(available.enumerated()), id: \.element.id) { index, chat in
                    ToggleRow(icon: "person.2", verbatim: chat.title, isOn: Binding(get: { groups.contains(chat.id) }, set: { chosen in
                        if chosen { groups.insert(chat.id) } else { groups.remove(chat.id) }
                    }), showsDivider: index < available.count - 1)
                    .disabled(!groups.contains(chat.id) && groups.count >= 12)
                }
            }
            Button("Link a new device") { run {
                output = try await model.engine.call("link_offer", ["groups": groups.sorted()])
                input = ""
                scanning = false
                copied = false
            } }.buttonStyle(PrimaryButtonStyle(fullWidth: true))
            codeEntry(title: "Enter a linking code",
                      footer: "On your first device, choose Link a new device. Then enter its code here.")
        }
    }

    private func codeEntry(title: LocalizedStringKey, footer: LocalizedStringKey? = nil) -> some View {
        Card(title: title, footer: footer) {
            VStack(alignment: .leading, spacing: Theme.Space.m) {
                if scanning { InviteCamera(onCode: check).frame(height: 200) }
                TextField("Paste the code", text: $input).autocorrectionDisabled().privacySensitive().mycelField()
                    .accessibilityIdentifier("linkCode")
                HStack {
                    Button("Continue") { check(input) }.buttonStyle(PrimaryButtonStyle())
                        .disabled(input.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty)
                    Button(scanning ? "Stop scanning" : "Scan QR code") { scanning.toggle() }
                        .buttonStyle(SecondaryButtonStyle())
                }
            }.padding(Theme.Space.m)
        }
    }

    private func codeBlock(_ code: String) -> some View {
        VStack(spacing: Theme.Space.m) {
            if let qr = FriendInviteView.qr(code) {
                Image(qr, scale: 1, label: Text("Device pairing QR code")).interpolation(.none).resizable()
                    .scaledToFit().frame(maxWidth: 220, maxHeight: 220).padding(Theme.Space.m)
                    .background(Theme.qrGround, in: RoundedRectangle(cornerRadius: Theme.Radius.field, style: .continuous))
                    .frame(maxWidth: .infinity)
            }
            Text(code).font(.system(size: 13, design: .monospaced)).foregroundStyle(Theme.ink)
                .textSelection(.enabled).lineLimit(4).truncationMode(.middle)
                .accessibilityIdentifier("pairingCode")
                .padding(Theme.Space.m).frame(maxWidth: .infinity, alignment: .leading)
                .background(Theme.field, in: RoundedRectangle(cornerRadius: Theme.Radius.field, style: .continuous))
        }
    }

    private func refresh() async throws {
        devices = try await model.engine.call("link_devices")
    }

    private func check(_ code: String) {
        guard !busy else { return }
        scanning = false
        input = code.trimmingCharacters(in: .whitespacesAndNewlines)
        run { preview = try await model.engine.call("link_preview", ["code": input]) }
    }

    private func update(_ device: LinkedDevice, _ command: String) {
        run {
            let result: LinkStep = try await model.engine.call(command, ["id": device.id])
            if let code = result.code {
                copied = false
                output = LinkStep(step: "receipt", code: code, state: nil, remaining: nil)
            }
            else { output = nil }
            if let remaining = result.remaining, !remaining.isEmpty {
                status = "Pending group changes: " + remaining.map(\.title).joined(separator: ", ")
            } else if command == "link_revoke" { status = "Group access removed on this device." }
        }
    }

    private func run(_ work: @escaping @MainActor () async throws -> Void) {
        guard !busy else { return }
        busy = true
        status = nil
        Task {
            defer { busy = false }
            do { try await work(); try await refresh() }
            catch { status = error.localizedDescription; try? await refresh() }
        }
    }
}
