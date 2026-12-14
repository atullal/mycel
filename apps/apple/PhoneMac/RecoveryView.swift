import SwiftUI
import UniformTypeIdentifiers

private struct BackupExport: Decodable { let key: String }
private struct BackupRestore: Decodable { let restartRequired: Bool }

struct RecoveryView: View {
    @EnvironmentObject private var model: ChatsModel
    @State private var creating = false
    @State private var saving = false
    @State private var saveFile: URL?
    @State private var copying = false
    @State private var picking = false
    @State private var output: URL?
    @State private var key = ""
    @State private var showKey = false
    @State private var copied = false
    @State private var input: URL?
    @State private var restoreKey = ""
    @State private var confirming = false
    @State private var restoring = false
    @State private var pickingFolder = false
    @State private var folder: URL?
    @State private var confirmingImport = false
    @State private var status: String?
    @State private var pendingRestart = false

    var body: some View {
        Page {
            if pendingRestart { restartCard } else {
                backupCard
                restoreCard
                Card(title: "Older Mycel profile",
                     footer: "Close the older app first. Choose its complete data folder, including its original identity key. Profiles protected by the Keychain need access to their original key.") {
                    Button { pickingFolder = true } label: {
                        CardRow(icon: "folder", title: "Choose an older profile folder", showsDivider: false) { Disclosure() }
                    }.buttonStyle(.plain).disabled(creating || restoring)
                }
            }
            if let status { StatusLine(text: status, isError: false) }
        }
        .navigationTitle("Backup and recovery")
        .fileImporter(isPresented: $picking, allowedContentTypes: [.data]) { result in
            if case let .success(file) = result { input = file; status = nil }
        }
        .fileImporter(isPresented: $pickingFolder, allowedContentTypes: [.folder]) { result in
            if case let .success(url) = result { folder = url; confirmingImport = true }
        }
        .confirmationDialog("Use this older profile after restarting?", isPresented: $confirmingImport, titleVisibility: .visible) {
            Button("Import profile", role: .destructive) { importFolder() }
            Button("Cancel", role: .cancel) { folder = nil }
        } message: { Text(folder?.lastPathComponent ?? "") }
        .fileMover(isPresented: $saving, file: saveFile) { result in
            ComposerFiles.remove(saveFile)
            saveFile = nil
            switch result {
            case .success: status = "Backup saved. Keep your recovery key in a separate place."
            case .failure(let error): status = error.localizedDescription
            }
        }
        .confirmationDialog("Restore this backup on this device?", isPresented: $confirming, titleVisibility: .visible) {
            Button("Restore and restart", role: .destructive) { restore() }
            Button("Cancel", role: .cancel) {}
        } message: { Text("Mycel will need to restart. Afterwards it uses the identity, contacts and history from this backup.") }
        .onDisappear { if !creating && !restoring { ComposerFiles.remove(output) } }
    }

    private var backupCard: some View {
        Card(title: "Back up",
             footer: "Your backup is an encrypted file. Keep it and its recovery key in different places: anyone with both can restore your account.") {
            if let profile = model.profile {
                CardRow(icon: "person.crop.circle", verbatim: profile.name, detail: String(localized: "Profile on this device"), showsDivider: false)
            }
            VStack(alignment: .leading, spacing: Theme.Space.m) {
                if output == nil {
                    Button { export() } label: {
                        if creating { MycelLoader(scale: .small) } else { Text("Create encrypted backup") }
                    }.buttonStyle(PrimaryButtonStyle(fullWidth: true)).disabled(creating || restoring)
                } else {
                    Text("Recovery key").font(Theme.sectionLabel).foregroundStyle(Theme.ink3)
                    if showKey {
                        LazyVGrid(columns: [GridItem(.adaptive(minimum: 76), spacing: Theme.Space.s)], alignment: .leading, spacing: Theme.Space.s) {
                            ForEach(Array(chunks(key).enumerated()), id: \.offset) { _, chunk in
                                Text(chunk).font(.system(size: 14, weight: .medium, design: .monospaced)).foregroundStyle(Theme.ink)
                                    .padding(.vertical, 6).frame(maxWidth: .infinity)
                                    .background(Theme.field, in: RoundedRectangle(cornerRadius: Theme.Radius.small, style: .continuous))
                            }
                        }.textSelection(.enabled).privacySensitive()
                    } else {
                        Button("Show recovery key") { showKey = true }.buttonStyle(SecondaryButtonStyle(fullWidth: true))
                    }
                    HStack {
                        Button(copied ? "Copied" : "Copy key") {
                            mycelCopy(key, expiresAfter: 90); copied = true
                        }.buttonStyle(PrimaryButtonStyle())
                        Button { if let output { prepareCopy(output) } } label: {
                            if copying { MycelLoader(scale: .small) } else { Text("Save backup file") }
                        }.buttonStyle(SecondaryButtonStyle()).disabled(copying)
                        if let output {
                            ShareLink(item: output) { Image(systemName: "square.and.arrow.up") }.buttonStyle(QuietIconButtonStyle())
                        }
                        Spacer()
                        if showKey { Button("Hide") { showKey = false }.buttonStyle(.plain).foregroundStyle(Theme.ink2).font(Theme.meta) }
                    }
                }
            }.padding(Theme.Space.m)
        }
    }

    private var restoreCard: some View {
        Card(title: "Restore", footer: "Restoring replaces this account with the one in the backup. Mycel will need to restart.") {
            VStack(alignment: .leading, spacing: Theme.Space.m) {
                Button { picking = true } label: {
                    HStack {
                        Image(systemName: "doc").foregroundStyle(Theme.accent)
                        Text(input?.lastPathComponent ?? "Choose backup file").foregroundStyle(input == nil ? Theme.ink2 : Theme.ink)
                        Spacer()
                        Disclosure()
                    }.font(Theme.body).padding(.horizontal, Theme.Space.m).padding(.vertical, 9)
                        .background(Theme.field, in: RoundedRectangle(cornerRadius: Theme.Radius.field, style: .continuous))
                }.buttonStyle(.plain)
                SecureField("Recovery key", text: $restoreKey).autocorrectionDisabled().privacySensitive().mycelField()
                Button { confirming = true } label: {
                    if restoring { MycelLoader(scale: .small) } else { Text("Restore on this device") }
                }.buttonStyle(PrimaryButtonStyle(fullWidth: true))
                .disabled(creating || restoring || input == nil || restoreKey.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty)
            }.padding(Theme.Space.m)
        }
    }

    private var restartCard: some View {
        EmptyState(symbol: "arrow.clockwise", title: "Restart Mycel",
                   message: "Your backup is ready. Quit and reopen Mycel to start using it, then check your name here.") {
            #if os(macOS)
            Button("Quit Mycel") { NSApplication.shared.terminate(nil) }.buttonStyle(PrimaryButtonStyle())
            #endif
        }.frame(maxWidth: .infinity)
    }

    /// Splits the key into short groups so it is easy to read and copy by eye.
    private func chunks(_ key: String) -> [String] {
        let parts = key.split(whereSeparator: { $0 == "-" || $0 == " " }).map(String.init)
        if parts.count > 1 { return parts }
        var out: [String] = []; var current = ""
        for ch in key { current.append(ch); if current.count == 4 { out.append(current); current = "" } }
        if !current.isEmpty { out.append(current) }
        return out
    }

    private func prepareCopy(_ source: URL) {
        copying = true
        Task {
            defer { copying = false }
            var copy: URL?
            do {
                let path = try ComposerFiles.new(source.lastPathComponent)
                copy = path
                try await Task.detached(priority: .userInitiated) { try FileManager.default.copyItem(at: source, to: path) }.value
                saveFile = path
                saving = true
            } catch {
                ComposerFiles.remove(copy)
                status = error.localizedDescription
            }
        }
    }

    private func export() {
        guard !creating else { return }
        creating = true
        status = nil
        Task {
            var path: URL?
            defer { creating = false }
            do {
                let file = try ComposerFiles.new("Mycel backup.mycelbackup")
                path = file
                let result: BackupExport = try await model.engine.call("export_backup", ["path": file.path])
                ComposerFiles.remove(output)
                output = file
                key = result.key
                showKey = false
                copied = false
            } catch {
                ComposerFiles.remove(path)
                status = error.localizedDescription
            }
        }
    }

    private func importFolder() {
        guard let folder, !restoring else { return }
        restoring = true
        status = nil
        Task {
            let scoped = folder.startAccessingSecurityScopedResource()
            defer { if scoped { folder.stopAccessingSecurityScopedResource() }; restoring = false; self.folder = nil }
            do {
                let result: BackupRestore = try await model.engine.call("import_legacy_profile", ["path": folder.path])
                guard result.restartRequired else { throw MycelError("Mycel couldn't schedule this import.") }
                pendingRestart = true
                model.preparedProfileSwitch()
            } catch { status = error.localizedDescription }
        }
    }

    private func restore() {
        guard let input, !restoring else { return }
        restoring = true
        status = nil
        let secret = restoreKey.trimmingCharacters(in: .whitespacesAndNewlines)
        Task {
            defer { restoring = false }
            do {
                let staged = try ComposerFiles.new("Restoring.mycelbackup")
                defer { ComposerFiles.remove(staged) }
                try await Task.detached(priority: .userInitiated) {
                    let scoped = input.startAccessingSecurityScopedResource()
                    defer { if scoped { input.stopAccessingSecurityScopedResource() } }
                    try FileManager.default.copyItem(at: input, to: staged)
                }.value
                let result: BackupRestore = try await model.engine.call("restore_backup", ["path": staged.path, "key": secret])
                guard result.restartRequired else { throw MycelError("Mycel couldn't schedule the restore.") }
                pendingRestart = true
                model.preparedProfileSwitch()
                restoreKey = ""
                self.input = nil
            } catch { status = error.localizedDescription }
        }
    }
}
