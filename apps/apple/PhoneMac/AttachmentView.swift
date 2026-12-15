import SwiftUI
import AVFoundation
import ImageIO
import QuickLook
#if os(macOS)
import AppKit
#endif

/// Extra attachment fields the core sends that `ChatMessage.Attachment` doesn't decode yet.
struct AttachmentExtra: Decodable {
    let blob: String
    let size: UInt64?
    let `public`: Bool?
}

/// One shared file inside a message: photo thumbnail, video still, inline audio bar or a file row.
/// Keeps download, pause and resume, Quick Look and Share.
struct AttachmentView: View {
    @Environment(\.outgoingPalette) private var palette
    let file: ChatMessage.Attachment
    let engine: Engine
    let allowed: Bool
    var size: UInt64? = nil
    var isMine = false
    /// Incoming voice notes use the sender’s tone in groups and the accent in direct chats.
    var tone: Color = Theme.accent
    /// Corner radius for photos; 0 when the bubble clips them edge to edge.
    var corner: CGFloat = Theme.Radius.quote
    @EnvironmentObject private var model: ChatsModel
    @State private var preview: URL?
    @State private var downloaded: URL?
    @State private var thumbnail: CGImage?
    @State private var loading = false
    @State private var paused = false
    @State private var outOfSpace = false
    @State private var error: String?
    @State private var localSize: UInt64?

    private var local: URL? { file.localPath.map { URL(fileURLWithPath: $0) } ?? downloaded }
    private var kind: AttachmentKind { AttachmentKind(mime: file.mime) }
    private var knownSize: UInt64? { size ?? localSize }

    var body: some View {
        content
            .quickLookPreview($preview)
            .contextMenu { menu }
            .task(id: local?.path) { await prepare() }
    }

    @ViewBuilder private var content: some View {
        if !allowed {
            FileCard(icon: "doc", title: file.name,
                     detail: [knownSize.map(ByteFormat.string), "opens after you accept"].compactMap { $0 }.joined(separator: ", "),
                     inert: true) { EmptyView() }
                .help("Accept the request to download attachments")
        } else if kind == .image, let local, let thumbnail {
            Button { preview = local } label: {
                Image(thumbnail, scale: 1, label: Text(file.name)).resizable().scaledToFit()
                    .frame(maxWidth: pd(240, 320), maxHeight: pd(320, 400))
                    .clipShape(RoundedRectangle(cornerRadius: corner, style: .continuous))
            }
            .buttonStyle(.plain).accessibilityLabel("Open " + file.name).help("Open " + file.name)
        } else if kind == .video, let local, let thumbnail {
            Button { preview = local } label: {
                Image(thumbnail, scale: 1, label: Text(file.name)).resizable().scaledToFit()
                    .frame(maxWidth: pd(240, 320), maxHeight: pd(320, 400))
                    .clipShape(RoundedRectangle(cornerRadius: corner, style: .continuous))
                    .overlay {
                        Image(systemName: "play.fill").font(.system(size: 18, weight: .bold)).foregroundStyle(Theme.accent)
                            .frame(width: 46, height: 46).background(Theme.raised, in: Circle())
                    }
            }
            .buttonStyle(.plain).accessibilityLabel("Play " + file.name)
        } else if kind == .audio {
            AudioPlayBar(file: file, local: local, showsName: !file.name.lowercased().hasPrefix("voice note"),
                         downloading: loading, progress: model.transfers[file.blob], tone: isMine ? palette.ink : tone,
                         isMine: isMine, transferTitle: fileActionTitle, transfer: fileAction)
            if outOfSpace { failureLine(Self.outOfSpaceText) }
            else if let error { failureLine(error) }
        } else {
            VStack(alignment: .leading, spacing: 6) {
                Button(action: fileAction) {
                    FileCard(icon: kind.icon, title: file.name, detail: detail,
                             progress: loading ? model.transfers[file.blob] : nil, isMine: isMine) { trailing }
                }
                .buttonStyle(.plain)
                .accessibilityLabel(fileActionTitle)
                .accessibilityValue(Text(detail))
                .help(fileActionTitle)
                if outOfSpace { failureLine(Self.outOfSpaceText) }
                else if let error { failureLine(error) }
            }
        }
    }

    private var detail: String {
        if outOfSpace { return "Download paused" }
        if loading, let progress = model.transfers[file.blob], let total = knownSize {
            return ByteFormat.string(UInt64(Double(total) * progress)) + " of " + ByteFormat.string(total)
        }
        if paused { return "Download paused" }
        return [knownSize.map(ByteFormat.string), kind.label].compactMap { $0 }.joined(separator: " · ")
    }

    private var fileActionTitle: String {
        if local != nil { return "Open " + file.name }
        if loading { return "Pause download of " + file.name }
        if outOfSpace { return "Retry download of " + file.name }
        if paused { return "Resume download of " + file.name }
        return "Download " + file.name
    }

    // The whole card is one button, including the glyph at its trailing edge.
    private func fileAction() {
        guard allowed else { return }
        if let local { preview = local }
        else if loading { pause() }
        else { fetch() }
    }

    private var trailing: some View {
        Group {
            if local == nil && loading {
                ProgressRing(value: model.transfers[file.blob], size: 26, glyph: "pause.fill")
            } else {
                Image(systemName: local != nil ? "arrow.up.forward.square" :
                      (paused || outOfSpace ? "arrow.clockwise" : "arrow.down.to.line"))
                    .font(.system(size: 16))
                    .foregroundStyle(isMine ? palette.ink : Theme.accent)
            }
        }
        .frame(width: 34, height: 34)
    }

    @ViewBuilder private func failureLine(_ text: String) -> some View {
        Text(text).font(Theme.meta).foregroundStyle(Theme.danger).fixedSize(horizontal: false, vertical: true)
            .frame(maxWidth: 300, alignment: .leading)
    }

    @ViewBuilder private var menu: some View {
        if allowed, let local {
            Button { preview = local } label: { Label("Quick Look", systemImage: "eye") }
            ShareLink(item: local) { Label("Share…", systemImage: "square.and.arrow.up") }
            #if os(macOS)
            Button { NSWorkspace.shared.activateFileViewerSelecting([local]) } label: {
                Label("Show in Finder", systemImage: "folder")
            }
            #endif
        } else if allowed {
            if loading { Button("Pause download") { pause() } }
            else { Button(paused ? "Resume download" : "Download") { fetch() } }
        }
    }

    // MARK: Work

    private func prepare() async {
        guard allowed, let local else { return }
        localSize = (try? FileManager.default.attributesOfItem(atPath: local.path)[.size] as? NSNumber)?.uint64Value
        switch kind {
        case .image: thumbnail = await Thumbnails.image(local)
        case .video: thumbnail = await Thumbnails.video(local)
        default: break
        }
    }

    private func pause() {
        Task {
            do { try await engine.action("pause_attachment", ["blob": file.blob]); paused = true }
            catch { self.error = error.localizedDescription }
        }
    }

    private func fetch() {
        guard !loading else { return }
        loading = true
        paused = false
        outOfSpace = false
        error = nil
        Task {
            defer { loading = false }
            do {
                let path: String = try await engine.call("fetch_attachment", ["blob": file.blob])
                downloaded = URL(fileURLWithPath: path)
            } catch {
                let text = error.localizedDescription
                if text.localizedCaseInsensitiveContains("paused") { paused = true }
                else if text.localizedCaseInsensitiveContains("disk space") || text.localizedCaseInsensitiveContains("free space") {
                    outOfSpace = true
                } else { self.error = text }
            }
        }
    }
}

extension AttachmentView {
    /// A file inside a bubble (host .mx-file): a faint wash, a raised icon tile, the name, the
    /// size or progress, and one action at the end.
    private struct FileCard<Trailing: View>: View {
        @Environment(\.outgoingPalette) private var palette
        let icon: String
        let title: String
        let detail: String
        var progress: Double? = nil
        var inert = false
        var isMine = false
        @ViewBuilder var trailing: Trailing
        /// DESIGN.md §7.3 file: tile 40, radius 8, white 18 % on yours (surface-2 on
        /// theirs), glyph 20 accent; name 15/20 medium, middle-truncated; size in meta.
        var body: some View {
            HStack(spacing: 10) {
                Image(systemName: icon).font(.system(size: 17, weight: .regular))
                    .foregroundStyle(inert ? Theme.ink3 : (isMine ? palette.ink : Theme.accent))
                    .frame(width: 40, height: 40)
                    .background(isMine ? AnyShapeStyle(Theme.mineTile) : AnyShapeStyle(Theme.surface2),
                                in: RoundedRectangle(cornerRadius: Theme.Radius.icon, style: .continuous))
                VStack(alignment: .leading, spacing: 0) {
                    Text(title).font(.system(size: 15, weight: .medium)).foregroundStyle(isMine ? palette.ink : Theme.ink)
                        .lineLimit(1).truncationMode(.middle)
                    Text(detail).mycelType(Theme.Typo.meta).foregroundStyle(isMine ? palette.meta : Theme.ink2).lineLimit(1)
                    if let progress { ProgressBar(value: progress).padding(.top, 4) }
                }
                .frame(minWidth: 0, maxWidth: .infinity, alignment: .leading)
                trailing
            }
            .frame(minWidth: 0, idealWidth: 236, maxWidth: 236, minHeight: pd(44, 40))
            .contentShape(Rectangle())
            .accessibilityElement(children: .combine)
        }
    }

}

/// Paper 1XZ-0: the core refused the download because the disk is nearly full.
extension AttachmentView {
    static let outOfSpaceText = "There isn’t enough free space on this device. Free some space, then try again."
}

enum AttachmentKind: Equatable {
    case image, video, audio, file
    init(mime: String) {
        if mime.hasPrefix("image/") { self = .image }
        else if mime.hasPrefix("video/") { self = .video }
        else if mime.hasPrefix("audio/") { self = .audio }
        else { self = .file }
    }
    var icon: String {
        switch self {
        case .image: "photo"
        case .video: "film"
        case .audio: "waveform"
        case .file: "doc"
        }
    }
    var label: String {
        switch self {
        case .image: "Photo"
        case .video: "Video"
        case .audio: "Audio"
        case .file: "File"
        }
    }
}

enum ByteFormat {
    static func string(_ bytes: UInt64) -> String {
        ByteCountFormatter.string(fromByteCount: Int64(clamping: bytes), countStyle: .file)
    }
}

enum Thumbnails {
    static func image(_ url: URL) async -> CGImage? {
        await Task.detached(priority: .utility) {
            guard let source = CGImageSourceCreateWithURL(url as CFURL, nil) else { return nil as CGImage? }
            return CGImageSourceCreateThumbnailAtIndex(source, 0, [
                kCGImageSourceCreateThumbnailFromImageAlways: true,
                kCGImageSourceCreateThumbnailWithTransform: true,
                kCGImageSourceThumbnailMaxPixelSize: 750
            ] as CFDictionary)
        }.value
    }

    static func video(_ url: URL) async -> CGImage? {
        let generator = AVAssetImageGenerator(asset: AVURLAsset(url: url))
        generator.appliesPreferredTrackTransform = true
        generator.maximumSize = CGSize(width: 750, height: 750)
        return try? await generator.image(at: .zero).image
    }
}

// MARK: - Inline audio (Paper 4QF-0)

/// Play bar for voice notes and shared audio: round play button, waveform, time.
struct AudioPlayBar: View {
    @Environment(\.outgoingPalette) private var palette
    let file: ChatMessage.Attachment
    let local: URL?
    var showsName = true
    var downloading = false
    var progress: Double? = nil
    var tone: Color = Theme.accent
    var isMine = false
    let transferTitle: String
    let transfer: () -> Void
    @StateObject private var player = AudioPlayback()

    /// DESIGN.md §7.3 voice note: a bare play glyph 14 in the bubble's colour with a 32
    /// hit area, dense bars filling the width, the duration 12/16 ink-2 tabular.
    var body: some View {
        VStack(alignment: .leading, spacing: Theme.Space.xs) {
            if showsName {
                Text(file.name).font(.system(size: 15, weight: .medium)).foregroundStyle(isMine ? palette.ink : Theme.ink)
                    .lineLimit(1).truncationMode(.middle).padding(.leading, 10)
            }
            HStack(spacing: 6) {
                Button {
                    if let local { player.toggle(local) } else { transfer() }
                } label: {
                    Group {
                        if downloading && local == nil { ProgressRing(value: progress, size: 24, glyph: "pause.fill") }
                        else {
                            Image(systemName: local == nil ? "arrow.down" : player.playing ? "pause.fill" : "play.fill")
                                .font(.system(size: 13, weight: .bold)).foregroundStyle(tone)
                        }
                    }
                    .frame(width: pd(44, 32), height: pd(44, 32)).contentShape(Rectangle())
                }
                .buttonStyle(.plain)
                .accessibilityLabel(local == nil ? transferTitle : player.playing ? "Pause" : "Play voice message")
                VoiceBars(seed: file.blob,
                          progress: player.duration > 0 ? player.position / player.duration : 0,
                          played: tone, rest: isMine ? Theme.mineWaveRest : Theme.waveRest)
                Text(Duration.seconds(player.playing || player.position > 0 ? player.position : player.duration)
                        .formatted(.time(pattern: .minuteSecond)))
                    .font(.system(size: 12)).foregroundStyle(isMine ? palette.meta : Theme.ink2).monospacedDigit()
            }
        }
        .frame(minWidth: 0, idealWidth: 232, maxWidth: 232)
        .task(id: local?.path) { if let local { player.measure(local) } }
        .onDisappear { player.stop() }
    }
}

/// Dense waveform bars: 2 wide, 2 apart, radius 1, 4–28 high, filling the width. The
/// played part in the bubble's colour, the rest ink at 18 %.
struct VoiceBars: View {
    let seed: String
    var progress: Double = 0
    var played: Color = Theme.accent
    var rest: Color = Theme.waveRest
    var body: some View {
        GeometryReader { geo in
            let count = max(1, Int((geo.size.width + 2) / 4))
            let levels = Waveform.placeholder(seed: seed, count: count)
            HStack(alignment: .center, spacing: 2) {
                ForEach(0..<count, id: \.self) { index in
                    RoundedRectangle(cornerRadius: 1)
                        .fill(Double(index) / Double(count) < progress ? played : rest)
                        .frame(width: 2, height: 4 + CGFloat(levels[index]) * 24)
                }
            }
            .frame(width: geo.size.width, height: geo.size.height, alignment: .leading)
        }
        .frame(height: 28)
        .accessibilityHidden(true)
    }
}

@MainActor
final class AudioPlayback: NSObject, ObservableObject, AVAudioPlayerDelegate {
    @Published private(set) var playing = false
    @Published private(set) var position: TimeInterval = 0
    @Published private(set) var duration: TimeInterval = 0
    private var player: AVAudioPlayer?
    private var ticker: Task<Void, Never>?

    func measure(_ url: URL) {
        guard duration == 0, let probe = try? AVAudioPlayer(contentsOf: url) else { return }
        duration = probe.duration
    }

    func toggle(_ url: URL) {
        if playing { pause(); return }
        do {
            if player?.url != url {
                #if os(iOS)
                try? AVAudioSession.sharedInstance().setCategory(.playback)
                try? AVAudioSession.sharedInstance().setActive(true)
                #endif
                player = try AVAudioPlayer(contentsOf: url)
                player?.delegate = self
                duration = player?.duration ?? 0
            }
            player?.play()
            playing = true
            ticker?.cancel()
            ticker = Task { [weak self] in
                while !Task.isCancelled {
                    guard let self else { return }
                    self.position = self.player?.currentTime ?? 0
                    try? await Task.sleep(nanoseconds: 100_000_000)
                }
            }
        } catch { playing = false }
    }

    func pause() {
        player?.pause()
        playing = false
        ticker?.cancel()
    }

    func stop() {
        player?.stop()
        playing = false
        ticker?.cancel()
    }

    nonisolated func audioPlayerDidFinishPlaying(_ player: AVAudioPlayer, successfully flag: Bool) {
        Task { @MainActor in
            self.playing = false
            self.position = 0
            self.ticker?.cancel()
        }
    }
}
