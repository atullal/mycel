import SwiftUI
import ImageIO
import QuickLook

/// Photos and files from a chat's messages (Paper: Shared media and files).
struct SharedMediaPage: View {
    let chat: Chat
    @EnvironmentObject private var model: ChatsModel
    @State private var items: [ChatMessage.Attachment]?
    @State private var preview: URL?
    @State private var error: String?

    private var photos: [ChatMessage.Attachment] { (items ?? []).filter { $0.mime.hasPrefix("image/") } }
    private var files: [ChatMessage.Attachment] { (items ?? []).filter { !$0.mime.hasPrefix("image/") } }

    var body: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: Theme.Space.l) {
                if items == nil && error == nil {
                    PageLoader(label: "Finding shared photos and files")
                } else if let items, items.isEmpty {
                    EmptyState(title: "Nothing shared yet",
                               message: "Photos and files sent in this chat appear here.")
                        .frame(maxWidth: .infinity)
                }
                if !photos.isEmpty {
                    LazyVGrid(columns: [GridItem(.adaptive(minimum: 96), spacing: Theme.Space.xs)], spacing: Theme.Space.xs) {
                        ForEach(photos, id: \.blob) { file in
                            MediaTile(file: file) { preview = $0 }
                        }
                    }
                }
                if !files.isEmpty {
                    VStack(alignment: .leading, spacing: Theme.Space.s) {
                        Text("Files").font(Theme.meta.weight(.semibold)).foregroundStyle(Theme.ink2)
                        VStack(spacing: 0) {
                            ForEach(files, id: \.blob) { file in
                                FileRow(file: file, showsDivider: file.blob != files.last?.blob) { preview = $0 }
                            }
                        }
                    }
                }
                if let error { StatusLine(text: error, isError: true) }
            }
            .padding(Theme.Space.l)
            .frame(maxWidth: 520).frame(maxWidth: .infinity)
        }
        .quickLookPreview($preview)
        .task(id: chat.id) {
            do {
                let messages: [ChatMessage] = try await model.engine.call("list_messages", ["id": chat.id, "limit": 2000])
                var seen = Set<String>()
                items = messages.reversed().filter { !$0.deleted }.flatMap(\.attachments).filter { seen.insert($0.blob).inserted }
            } catch { self.error = error.localizedDescription }
        }
    }
}

/// Opens an attachment: straight away when it is on this device, after downloading otherwise.
@MainActor
private final class AttachmentOpener: ObservableObject {
    @Published var local: URL?
    @Published var loading = false
    @Published var error: String?

    func start(_ file: ChatMessage.Attachment) { local = file.localPath.map { URL(fileURLWithPath: $0) } }

    func open(_ file: ChatMessage.Attachment, engine: Engine, then show: @escaping (URL) -> Void) {
        if let local { show(local); return }
        guard !loading else { return }
        loading = true
        error = nil
        Task {
            defer { loading = false }
            do {
                let path: String = try await engine.call("fetch_attachment", ["blob": file.blob])
                local = URL(fileURLWithPath: path)
                show(URL(fileURLWithPath: path))
            } catch { self.error = error.localizedDescription }
        }
    }
}

private struct MediaTile: View {
    let file: ChatMessage.Attachment
    let show: (URL) -> Void
    @EnvironmentObject private var model: ChatsModel
    @StateObject private var opener = AttachmentOpener()
    @State private var thumbnail: CGImage?

    var body: some View {
        Button { opener.open(file, engine: model.engine, then: show) } label: {
            Rectangle().fill(Theme.field)
                .aspectRatio(1, contentMode: .fit)
                .overlay {
                    if let thumbnail {
                        Image(thumbnail, scale: 1, label: Text(file.name)).resizable().scaledToFill()
                    } else if opener.loading {
                        MycelLoader(scale: .small)
                    } else {
                        Image(systemName: opener.local == nil ? "arrow.down.circle" : "photo")
                            .font(.system(size: 18, weight: .regular)).foregroundStyle(Theme.ink3)
                    }
                }
                .clipShape(RoundedRectangle(cornerRadius: Theme.Radius.small, style: .continuous))
                .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .accessibilityLabel((opener.local == nil ? "Download " : "Open ") + file.name)
        .help(file.name)
        .onAppear { opener.start(file) }
        .task(id: opener.local) {
            guard let path = opener.local?.path else { return }
            thumbnail = await Task.detached(priority: .utility) {
                guard let source = CGImageSourceCreateWithURL(URL(fileURLWithPath: path) as CFURL, nil) else { return nil as CGImage? }
                return CGImageSourceCreateThumbnailAtIndex(source, 0, [
                    kCGImageSourceCreateThumbnailFromImageAlways: true,
                    kCGImageSourceCreateThumbnailWithTransform: true,
                    kCGImageSourceThumbnailMaxPixelSize: 300
                ] as CFDictionary)
            }.value
        }
    }
}

private struct FileRow: View {
    let file: ChatMessage.Attachment
    var showsDivider = true
    let show: (URL) -> Void
    @EnvironmentObject private var model: ChatsModel
    @StateObject private var opener = AttachmentOpener()

    private var kind: (icon: String, name: String) {
        if file.mime.hasPrefix("audio/") { return ("waveform", "Audio") }
        if file.mime.hasPrefix("video/") { return ("film", "Video") }
        if file.mime == "application/pdf" || file.mime.hasPrefix("text/") { return ("doc.text", "Document") }
        return ("doc", "File")
    }

    private var detail: String {
        var parts: [String] = []
        if let path = opener.local?.path,
           let size = (try? FileManager.default.attributesOfItem(atPath: path))?[.size] as? Int64 {
            parts.append(ByteCountFormatter.string(fromByteCount: size, countStyle: .file))
        }
        parts.append(kind.name)
        if opener.local == nil { parts.append("Not downloaded") }
        return parts.joined(separator: " · ")
    }

    var body: some View {
        Button { opener.open(file, engine: model.engine, then: show) } label: {
            VStack(spacing: 0) {
                HStack(spacing: Theme.Space.m) {
                    Image(systemName: kind.icon).font(.system(size: 14, weight: .medium)).foregroundStyle(Theme.accent)
                        .frame(width: 34, height: 34)
                        .background(Theme.accentSoft, in: RoundedRectangle(cornerRadius: Theme.Radius.row, style: .continuous))
                    VStack(alignment: .leading, spacing: 2) {
                        Text(file.name).font(Theme.bodyStrong).foregroundStyle(Theme.ink).lineLimit(1).truncationMode(.middle)
                        Text(opener.error ?? detail).font(Theme.meta)
                            .foregroundStyle(opener.error == nil ? Theme.ink2 : Theme.danger).lineLimit(1)
                    }
                    Spacer(minLength: Theme.Space.s)
                    if opener.loading {
                        if let progress = model.transfers[file.blob] {
                            Text(progress, format: .percent.precision(.fractionLength(0))).font(Theme.meta)
                                .foregroundStyle(Theme.ink2).monospacedDigit()
                        }
                        MycelLoader(scale: .small)
                    } else if opener.local == nil {
                        Image(systemName: "arrow.down.circle").foregroundStyle(Theme.accent)
                    } else {
                        Disclosure()
                    }
                }
                .padding(.vertical, Theme.Space.s)
                .contentShape(Rectangle())
                if showsDivider { Rectangle().fill(Theme.lineSoft).frame(height: 1).padding(.leading, 34 + Theme.Space.m) }
            }
        }
        .buttonStyle(.plain)
        .accessibilityLabel((opener.local == nil ? "Download " : "Open ") + file.name)
        .onAppear { opener.start(file) }
        .contextMenu {
            if let local = opener.local {
                ShareLink(item: local) { Label("Share…", systemImage: "square.and.arrow.up") }
                #if os(macOS)
                Button("Show in Finder") { NSWorkspace.shared.activateFileViewerSelecting([local]) }
                #endif
            }
        }
    }
}
