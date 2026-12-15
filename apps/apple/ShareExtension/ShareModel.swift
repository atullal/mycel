import Foundation
import ImageIO
import Intents
import SwiftUI
import UniformTypeIdentifiers
#if os(macOS)
import AppKit
#endif

/// What the Share extension is sending, and to which chat (SCREENS.md §16).
@MainActor
final class ShareModel: ObservableObject {
    enum Phase: Equatable { case loading, ready, unavailable(String) }

    struct Item: Identifiable {
        enum Kind { case photo, video, file }
        let id = UUID()
        let kind: Kind
        /// Path inside the entry folder, e.g. "0/Photo.jpg".
        let name: String
        let size: Int64
    }

    @Published private(set) var phase: Phase = .loading
    @Published private(set) var chats: [ShareInbox.Chat] = []
    @Published private(set) var items: [Item] = []
    /// Links and text that were shared; they become the message, under any caption.
    @Published private(set) var texts: [String] = []
    @Published private(set) var thumbnail: CGImage?
    @Published var selected: String?
    @Published var caption = ""
    @Published var query = ""
    @Published private(set) var sending = false
    @Published var error: String?

    private var entry: (id: String, folder: URL)?
    private var profile = ""
    private let context: NSExtensionContext?

    init(context: NSExtensionContext?) {
        self.context = context
    }

    var visibleChats: [ShareInbox.Chat] {
        let term = query.trimmingCharacters(in: .whitespaces)
        return term.isEmpty ? chats : chats.filter { $0.title.localizedStandardContains(term) }
    }

    var canSend: Bool {
        phase == .ready && selected != nil && !sending
            && (!items.isEmpty || !texts.isEmpty || !caption.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty)
    }

    /// "1 photo · 2.4 MB", "2 photos and a file · 9 MB", "Link".
    var summary: String {
        var parts: [String] = []
        let photos = items.filter { $0.kind == .photo }.count
        let videos = items.filter { $0.kind == .video }.count
        let files = items.filter { $0.kind == .file }.count
        if photos > 0 { parts.append(photos == 1 ? "1 photo" : "\(photos) photos") }
        if videos > 0 { parts.append(videos == 1 ? "1 video" : "\(videos) videos") }
        if files > 0 { parts.append(files == 1 ? "1 file" : "\(files) files") }
        if parts.isEmpty { return texts.contains { URL(string: $0)?.scheme?.hasPrefix("http") == true } ? "Link" : "Text" }
        let total = items.reduce(Int64(0)) { $0 + $1.size }
        let list = ListFormatter.localizedString(byJoining: parts)
        return total > 0 ? list + " · " + ByteCountFormatter.string(fromByteCount: total, countStyle: .file) : list
    }

    func load() async {
        guard let snapshot = ShareInbox.readSnapshot() else {
            phase = .unavailable("Open Mycel once, then try sharing again.")
            return
        }
        guard !snapshot.chats.isEmpty else {
            phase = .unavailable("Start a chat in Mycel first, then share to it from here.")
            return
        }
        profile = snapshot.profile
        chats = snapshot.chats
        #if os(iOS)
        // A person suggested in the share sheet's top row arrives as the intent.
        if let intent = context?.intent as? INSendMessageIntent, let thread = intent.conversationIdentifier {
            selected = chats.first { $0.thread == thread }?.id
        }
        #endif
        do {
            let entry = try ShareInbox.newEntryFolder()
            self.entry = entry
            try await collect(into: entry.folder)
            phase = .ready
        } catch {
            phase = .unavailable(error.localizedDescription)
        }
    }

    func send() {
        guard canSend, let chat = selected, let entry else { return }
        sending = true
        let body = ([caption.trimmingCharacters(in: .whitespacesAndNewlines)] + texts)
            .filter { !$0.isEmpty }.joined(separator: "\n")
        let record = ShareInbox.Entry(id: entry.id, profile: profile, chat: chat, body: body,
                                      files: items.map { .init(name: $0.name, isPhoto: $0.kind == .photo) }, created: Date())
        do {
            try ShareInbox.commit(record)
            #if os(macOS)
            // Start Mycel in the background, if it isn't running, so it sends now.
            let configuration = NSWorkspace.OpenConfiguration()
            configuration.activates = false
            NSWorkspace.shared.open(ShareInbox.sendURL, configuration: configuration)
            #endif
            context?.completeRequest(returningItems: nil)
        } catch {
            sending = false
            self.error = "Mycel couldn’t take this. \(error.localizedDescription)"
        }
    }

    func cancel() {
        if let entry { ShareInbox.remove(entry.folder) }
        context?.cancelRequest(withError: NSError(domain: NSCocoaErrorDomain, code: NSUserCancelledError))
    }

    // MARK: Reading what was shared

    private func collect(into folder: URL) async throws {
        let providers = (context?.inputItems as? [NSExtensionItem] ?? []).flatMap { $0.attachments ?? [] }
        for provider in providers {
            let index = items.count
            if provider.hasItemConformingToTypeIdentifier(UTType.image.identifier) {
                let source = try await file(provider, type: .image)
                let target = try slot(folder, index, "Photo.jpg")
                try Self.renderStill(source, to: target)
                if thumbnail == nil { thumbnail = Self.thumbnail(target) }
                items.append(Item(kind: .photo, name: "\(index)/Photo.jpg", size: Self.size(target)))
            } else if provider.hasItemConformingToTypeIdentifier(UTType.movie.identifier) {
                let source = try await file(provider, type: .movie)
                let target = try slot(folder, index, source.lastPathComponent)
                try FileManager.default.copyItem(at: source, to: target)
                items.append(Item(kind: .video, name: "\(index)/\(target.lastPathComponent)", size: Self.size(target)))
            } else if provider.hasItemConformingToTypeIdentifier(UTType.fileURL.identifier)
                        || (provider.hasItemConformingToTypeIdentifier(UTType.data.identifier)
                            && !provider.hasItemConformingToTypeIdentifier(UTType.url.identifier)
                            && !provider.hasItemConformingToTypeIdentifier(UTType.plainText.identifier)) {
                let source = try await file(provider, type: .data)
                let name = provider.suggestedName.map { $0 + (source.pathExtension.isEmpty ? "" : "." + source.pathExtension) }
                    ?? source.lastPathComponent
                let target = try slot(folder, index, name)
                try FileManager.default.copyItem(at: source, to: target)
                items.append(Item(kind: .file, name: "\(index)/\(target.lastPathComponent)", size: Self.size(target)))
            } else if provider.hasItemConformingToTypeIdentifier(UTType.url.identifier),
                      let url = try? await provider.loadItem(forTypeIdentifier: UTType.url.identifier) as? URL {
                texts.append(url.absoluteString)
            } else if provider.hasItemConformingToTypeIdentifier(UTType.plainText.identifier),
                      let text = try? await provider.loadItem(forTypeIdentifier: UTType.plainText.identifier) as? String {
                texts.append(text)
            }
        }
        if items.isEmpty && texts.isEmpty { throw MycelShareError("There’s nothing here Mycel can send.") }
    }

    /// Copies the provider's file out before its temporary copy disappears.
    private func file(_ provider: NSItemProvider, type: UTType) async throws -> URL {
        let staging = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString, isDirectory: true)
        try FileManager.default.createDirectory(at: staging, withIntermediateDirectories: true)
        return try await withCheckedThrowingContinuation { done in
            _ = provider.loadFileRepresentation(forTypeIdentifier: type.identifier) { url, error in
                guard let url else {
                    done.resume(throwing: error ?? MycelShareError("Mycel couldn’t read what you shared."))
                    return
                }
                let copy = staging.appendingPathComponent(url.lastPathComponent)
                do {
                    try FileManager.default.copyItem(at: url, to: copy)
                    done.resume(returning: copy)
                } catch { done.resume(throwing: error) }
            }
        }
    }

    private func slot(_ folder: URL, _ index: Int, _ name: String) throws -> URL {
        let directory = folder.appendingPathComponent(String(index), isDirectory: true)
        try FileManager.default.createDirectory(at: directory, withIntermediateDirectories: true)
        return directory.appendingPathComponent(name)
    }

    // Photos are rebuilt from pixels, as in the composer: no location, camera details or
    // file name travel with them.
    private static func renderStill(_ source: URL, to output: URL) throws {
        guard let original = CGImageSourceCreateWithURL(source as CFURL, nil),
              let image = CGImageSourceCreateThumbnailAtIndex(original, 0, [
                kCGImageSourceCreateThumbnailFromImageAlways: true,
                kCGImageSourceCreateThumbnailWithTransform: true,
                kCGImageSourceThumbnailMaxPixelSize: 4096,
              ] as CFDictionary),
              let destination = CGImageDestinationCreateWithURL(output as CFURL, UTType.jpeg.identifier as CFString, 1, nil)
        else { throw MycelShareError("Mycel couldn’t prepare this photo.") }
        CGImageDestinationAddImage(destination, image, [kCGImageDestinationLossyCompressionQuality: 0.91] as CFDictionary)
        guard CGImageDestinationFinalize(destination) else { throw MycelShareError("Mycel couldn’t prepare this photo.") }
    }

    private static func thumbnail(_ url: URL) -> CGImage? {
        guard let source = CGImageSourceCreateWithURL(url as CFURL, nil) else { return nil }
        return CGImageSourceCreateThumbnailAtIndex(source, 0, [
            kCGImageSourceCreateThumbnailFromImageAlways: true,
            kCGImageSourceCreateThumbnailWithTransform: true,
            kCGImageSourceThumbnailMaxPixelSize: 216,
        ] as CFDictionary)
    }

    private static func size(_ url: URL) -> Int64 {
        (try? url.resourceValues(forKeys: [.fileSizeKey]).fileSize).map(Int64.init) ?? 0
    }
}

struct MycelShareError: LocalizedError {
    let message: String
    init(_ message: String) { self.message = message }
    var errorDescription: String? { message }
}
