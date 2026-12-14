import SwiftUI
import CoreImage.CIFilterBuiltins
import UniformTypeIdentifiers

/// Share your contact code, add someone with theirs, or scan a QR code
/// (Paper: "Share your contact code", "Add with a code", "Invalid contact code",
/// "Contact awaiting first connection").
///
/// UI tests rely on: the "My code" / "Enter code" / "Scan" segments, the
/// "Copy Mycel code" identifier (label turns to "Copied"), "Share invite link",
/// "inviteInput", "Continue", "Start chat" and "Close".
struct FriendInviteView: View {
    enum Tab: String, CaseIterable { case mine = "My code", enter = "Enter code", scan = "Scan" }

    let profile: Profile
    @EnvironmentObject private var model: ChatsModel
    @Environment(\.dismiss) private var dismiss
    @State private var tab: Tab
    @State private var input = ""
    @State private var error: String?
    @State private var pending: Invitation?
    @State private var waiting: Friend?
    @State private var checking = false
    @State private var adding = false
    @State private var copied: CopyKind?
    @State private var importing = false
    @FocusState private var fieldFocused: Bool
    private enum CopyKind { case short, full }

    init(profile: Profile) { self.init(profile: profile, startOn: .mine) }

    init(profile: Profile, startOn tab: Tab) {
        self.profile = profile
        _tab = State(initialValue: tab)
    }

    private var title: String {
        if let waiting { return waiting.name.isEmpty ? "Contact added" : waiting.name }
        if pending != nil { return "Add someone by code" }
        switch tab {
        case .mine: return "Your code"
        case .enter: return "Add someone by code"
        case .scan: return "Scan a code"
        }
    }

    var body: some View {
        VStack(spacing: 0) {
            header
            ScrollView {
                VStack(spacing: Theme.Space.xl) {
                    if let waiting { waitingView(waiting) }
                    else if let pending { confirmView(pending) }
                    else {
                        Picker("Contact code", selection: $tab) {
                            ForEach(Tab.allCases, id: \.self) { Text($0.rawValue).tag($0) }
                        }
                        .pickerStyle(.segmented).labelsHidden().disabled(checking)
                        switch tab {
                        case .mine: mine
                        case .enter: enter
                        case .scan: scan
                        }
                    }
                }
                .padding(.horizontal, Theme.Space.xl).padding(.vertical, Theme.Space.l)
                .frame(maxWidth: 480).frame(maxWidth: .infinity)
            }
        }
        .background(Theme.surface)
        #if os(macOS)
        .frame(minWidth: 400, idealWidth: 460, minHeight: 540, idealHeight: 620)
        #endif
        .onChange(of: tab) { _, _ in error = nil }
        .fileImporter(isPresented: $importing, allowedContentTypes: [.image]) { result in
            guard case .success(let url) = result else { return }
            do { check(try Self.readQR(at: url)) } catch { self.error = error.localizedDescription }
        }
    }

    // MARK: Header

    /// Sheet header (DESIGN.md §7.12): 56 high, the title centred in title type, Done on
    /// the right in accent.
    private var header: some View {
        ZStack {
            Text(title).mycelType(Theme.Typo.title).foregroundStyle(Theme.ink).lineLimit(1)
                .accessibilityAddTraits(.isHeader)
            HStack {
                Spacer()
                Button("Done") { dismiss() }
                    .buttonStyle(MycelButtonStyle(kind: .quiet))
                    .keyboardShortcut(.cancelAction)
            }
        }
        .padding(.horizontal, Theme.Space.s)
        .frame(height: MycelTokens.Sizes.sheetHeader)
    }

    // MARK: My contact code

    private var mine: some View {
        VStack(spacing: Theme.Space.l) {
            VStack(spacing: Theme.Space.s) {
                Avatar(key: profile.id, size: Theme.Size.avatarLarge)
                Text(profile.name).mycelType(Theme.Typo.emptyTitle).foregroundStyle(Theme.ink)
                Text("Show this code to someone nearby, or share it with someone you know.")
                    .font(Theme.body).foregroundStyle(Theme.ink2).multilineTextAlignment(.center)
            }
            QRCard(code: profile.compactCode)
            Card {
                Button { copy(profile.contactCodeFull, as: .full) } label: {
                    CardRow(icon: copied == .full ? "checkmark" : "doc.on.doc",
                            title: copied == .full ? "Full code copied" : "Copy full code",
                            detail: "Works even when you're offline.", showsDivider: false) { Disclosure() }
                }
                .buttonStyle(.plain)
            }
            HStack(spacing: Theme.Space.s) {
                if let url = profile.inviteURL {
                    ShareLink(item: url, message: Text("Add me on Mycel"),
                              preview: SharePreview("Chat with \(profile.name) on Mycel")) {
                        Text("Share code").frame(maxWidth: .infinity)
                    }
                    .buttonStyle(PrimaryButtonStyle(fullWidth: true))
                    .accessibilityIdentifier("Share invite link")
                }
                Button { copy(profile.compactCode, as: .short) } label: {
                    Label(copied == .short ? "Copied" : "Copy short code",
                          systemImage: copied == .short ? "checkmark" : "doc.on.doc")
                        .labelStyle(.titleOnly).frame(maxWidth: .infinity)
                }
                .buttonStyle(SecondaryButtonStyle(fullWidth: true))
                .accessibilityIdentifier("Copy Mycel code")
            }
        }
    }

    // MARK: Add with a code

    private var enter: some View {
        VStack(alignment: .leading, spacing: Theme.Space.l) {
            Text("Paste the code they shared with you.")
                .font(Theme.body).foregroundStyle(Theme.ink2)
            VStack(alignment: .leading, spacing: Theme.Space.s) {
                Text("Contact code").font(Theme.sectionLabel).foregroundStyle(Theme.ink2)
                TextField("Paste a code or link", text: $input, axis: .vertical)
                    .lineLimit(2...4).autocorrectionDisabled()
                    #if os(iOS)
                    .textInputAutocapitalization(.never)
                    #endif
                    .mycelField()
                    .overlay(RoundedRectangle(cornerRadius: Theme.Radius.field, style: .continuous)
                        .strokeBorder(error == nil ? Theme.lineSoft : Theme.danger))
                    .focused($fieldFocused)
                    .onSubmit { submit() }
                    .onChange(of: input) { _, _ in if !checking { error = nil } }
                    .accessibilityIdentifier("inviteInput")
                if let error {
                    Text(error).font(Theme.meta.weight(.semibold)).foregroundStyle(Theme.danger)
                        .fixedSize(horizontal: false, vertical: true)
                }
            }
            Card {
                Button { pasteAndCheck() } label: {
                    CardRow(icon: "doc.on.clipboard",
                            title: error == nil ? "Paste from clipboard" : "Paste a different code",
                            showsDivider: false) { Disclosure() }
                }
                .buttonStyle(.plain).disabled(checking)
            }
            Button { submit() } label: {
                HStack(spacing: Theme.Space.s) {
                    if checking { MycelLoader(scale: .small) }
                    Text(checking ? "Checking code" : "Continue")
                }
            }
            .buttonStyle(PrimaryButtonStyle(fullWidth: true))
            .keyboardShortcut(.defaultAction)
            .disabled(checking || input.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty)
            .accessibilityIdentifier("Continue")
        }
        .onAppear { fieldFocused = true }
    }

    // MARK: Scan

    private var scan: some View {
        VStack(spacing: Theme.Space.l) {
            if checking {
                MycelLoader(label: "Checking code").frame(height: 260)
            } else {
                InviteCamera(onCode: { check($0) })
                    .frame(height: 260)
                    .clipShape(RoundedRectangle(cornerRadius: Theme.Radius.card, style: .continuous))
            }
            Text("Point your camera at their Mycel QR code.")
                .font(Theme.body).foregroundStyle(Theme.ink2).multilineTextAlignment(.center)
            Button("Choose a QR image…") { importing = true }
                .buttonStyle(SecondaryButtonStyle()).disabled(checking)
            if let error { StatusLine(text: error, isError: true) }
        }
    }

    // MARK: Confirm

    private func confirmView(_ invite: Invitation) -> some View {
        VStack(spacing: Theme.Space.l) {
            Avatar(key: invite.code, size: Theme.Size.avatarLarge)
            Text(invite.name.isEmpty ? "Add this contact?" : "Chat with \(invite.name)?")
                .mycelType(Theme.Typo.emptyTitle).foregroundStyle(Theme.ink).multilineTextAlignment(.center)
            Text(invite.name.isEmpty
                 ? "Mycel will connect when their device is available."
                 : "\(invite.name) will be added to your contacts and a chat will open.")
                .font(Theme.body).foregroundStyle(Theme.ink2).multilineTextAlignment(.center)
            if let error { StatusLine(text: error, isError: true) }
            VStack(spacing: Theme.Space.s) {
                Button { add(invite) } label: {
                    HStack(spacing: Theme.Space.s) {
                        if adding { MycelLoader(scale: .small) }
                        Text("Start chat")
                    }
                }
                .buttonStyle(PrimaryButtonStyle(fullWidth: true))
                .keyboardShortcut(.defaultAction)
                .accessibilityIdentifier("Start chat")
                Button("Cancel") { pending = nil; error = nil; tab = .enter }
                    .buttonStyle(SecondaryButtonStyle(fullWidth: true))
            }
            .disabled(adding)
            .padding(.top, Theme.Space.s)
        }
        .padding(.top, Theme.Space.l)
    }

    // MARK: Waiting for first connection

    private func waitingView(_ person: Friend) -> some View {
        let first = person.name.split(separator: " ").first.map(String.init) ?? "your contact"
        return VStack(spacing: Theme.Space.l) {
            Avatar(key: person.id, size: Theme.Size.avatarLarge)
            Text("Waiting to connect").mycelType(Theme.Typo.emptyTitle).foregroundStyle(Theme.ink)
            Text("Mycel will finish adding \(first) when your devices can reach each other. A full contact code also works while \(first) is offline.")
                .font(Theme.body).foregroundStyle(Theme.ink2).multilineTextAlignment(.center)
                .fixedSize(horizontal: false, vertical: true)
            VStack(spacing: Theme.Space.s) {
                Button("Enter full code") { waiting = nil; input = ""; error = nil; tab = .enter }
                    .buttonStyle(PrimaryButtonStyle(fullWidth: true))
                    .keyboardShortcut(.defaultAction)
                Button("Done") { dismiss() }.buttonStyle(SecondaryButtonStyle(fullWidth: true))
            }
            .padding(.top, Theme.Space.s)
        }
        .padding(.top, Theme.Space.l)
    }

    // MARK: Actions

    private func submit() {
        let value = input.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !value.isEmpty else { return }
        check(value)
    }

    private func check(_ value: String) {
        guard !checking, pending == nil else { return }
        checking = true
        error = nil
        Task {
            defer { checking = false }
            do { pending = try await model.preview(value) }
            catch {
                self.error = error.localizedDescription
                if tab == .scan { tab = .enter; input = "" }
            }
        }
    }

    private func add(_ invite: Invitation) {
        guard !adding else { return }
        adding = true
        error = nil
        Task {
            defer { adding = false }
            do {
                let person: Friend = try await model.engine.call("add_contact", ["code": invite.code])
                pending = nil
                if person.awaitingKeys {
                    try await model.refresh()
                    waiting = person
                } else {
                    try await model.openChat(person)
                    model.focusChatsWindow()
                    dismiss()
                }
            } catch { self.error = error.localizedDescription }
        }
    }

    private func pasteAndCheck() {
        #if os(macOS)
        let text = NSPasteboard.general.string(forType: .string)
        #else
        let text = UIPasteboard.general.string
        #endif
        guard let text, !text.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty else {
            error = "There’s no code on the clipboard."
            return
        }
        input = text.trimmingCharacters(in: .whitespacesAndNewlines)
        check(input)
    }

    private func copy(_ text: String, as kind: CopyKind) {
        mycelCopy(text)
        copied = kind
        Task {
            try? await Task.sleep(nanoseconds: 2_000_000_000)
            if copied == kind { copied = nil }
        }
    }

    // MARK: QR

    /// A QR image for `code`. Pass "H" when something covers the middle of the code.
    static func qr(_ code: String, correction: String = "M") -> CGImage? {
        let generator = CIFilter.qrCodeGenerator()
        generator.message = Data(code.utf8)
        generator.correctionLevel = correction
        guard let image = generator.outputImage else { return nil }
        return CIContext().createCGImage(image, from: image.extent)
    }

    static func readQR(at url: URL) throws -> String {
        let scoped = url.startAccessingSecurityScopedResource()
        defer { if scoped { url.stopAccessingSecurityScopedResource() } }
        guard let image = CIImage(contentsOf: url, options: [.applyOrientationProperty: true]),
              let detector = CIDetector(ofType: CIDetectorTypeQRCode, context: nil,
                                        options: [CIDetectorAccuracy: CIDetectorAccuracyHigh]),
              let value = (detector.features(in: image).first as? CIQRCodeFeature)?.messageString
        else { throw MycelError("There's no QR code in this image. Try a clearer picture.") }
        return value
    }
}

/// The contact code as a QR code on a white tile with the Mycel mark in the
/// middle. High error correction keeps it scannable with the mark on top.
struct QRCard: View {
    let code: String
    var size: CGFloat = 220
    var body: some View {
        if let image = FriendInviteView.qr(code, correction: "H") {
            ZStack {
                Image(decorative: image, scale: 1).interpolation(.none).resizable()
                    .aspectRatio(1, contentMode: .fit)
                // The bare mark (no tile, DESIGN.md §7.17) on a patch of the code's white
                // ground, so modules never run into it.
                MycelMark(size: (size * 0.16).rounded())
                    .padding((size * 0.02).rounded())
                    .background(Theme.qrGround)
            }
            .frame(width: size, height: size)
            .padding(Theme.Space.l)
            .background(Theme.qrGround, in: RoundedRectangle(cornerRadius: Theme.Radius.card, style: .continuous))
            .overlay(RoundedRectangle(cornerRadius: Theme.Radius.card, style: .continuous).strokeBorder(Theme.lineSoft))
            .accessibilityElement(children: .ignore)
            .accessibilityLabel("Your code as a QR code")
        }
    }
}
