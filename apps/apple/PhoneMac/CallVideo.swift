import AVFoundation
import SwiftUI

private struct VideoPacket {
    let peer: String
    let local: Bool
    let sequence: UInt32
    let key: Bool
    let configuration: Data
    let payload: Data
    init?(_ bytes: Data) {
        guard bytes.count > 54, bytes[0] == 1, bytes[1] <= 1 else { return nil }
        let size = Int(bytes[52]) | Int(bytes[53]) << 8
        guard size < bytes.count - 54 else { return nil }
        local = bytes[1] == 1
        key = bytes[2] & 1 == 1
        peer = bytes[4..<36].map { String(format: "%02x", $0) }.joined()
        sequence = UInt32(bytes[36]) | UInt32(bytes[37]) << 8 | UInt32(bytes[38]) << 16 | UInt32(bytes[39]) << 24
        configuration = bytes.subdata(in: 54..<(54 + size))
        payload = bytes.subdata(in: (54 + size)..<bytes.count)
    }
}

@MainActor
private final class CameraTile: Identifiable, ObservableObject {
    let id: String
    let local: Bool
    let layer = AVSampleBufferDisplayLayer()
    @Published private(set) var pictureSize = CGSize(width: 16, height: 9)
    private var prior: UInt32?
    private var configuration: Data?
    private var format: CMVideoFormatDescription?

    init(_ packet: VideoPacket) {
        id = packet.peer
        local = packet.local
        layer.videoGravity = .resizeAspect
    }

    func enqueue(_ packet: VideoPacket) -> Bool {
        let renderer = layer.sampleBufferRenderer
        if renderer.status == .failed || (prior.map { $0 &+ 1 != packet.sequence } ?? false) {
            renderer.flush()
            prior = nil
        }
        guard prior != nil || packet.key else { return false }
        if packet.key && configuration != packet.configuration {
            guard let next = Self.format(packet.configuration) else { prior = nil; return false }
            format = next
            configuration = packet.configuration
            let size = CMVideoFormatDescriptionGetPresentationDimensions(next, usePixelAspectRatio: true,
                                                                         useCleanAperture: true)
            if size.width > 0, size.height > 0, pictureSize != size { pictureSize = size }
        }
        guard let format, renderer.isReadyForMoreMediaData else { prior = nil; return false }
        var buffer: CMBlockBuffer?
        let size = packet.payload.count
        guard CMBlockBufferCreateWithMemoryBlock(allocator: nil, memoryBlock: nil, blockLength: size,
            blockAllocator: kCFAllocatorDefault, customBlockSource: nil, offsetToData: 0, dataLength: size,
            flags: 0, blockBufferOut: &buffer) == kCMBlockBufferNoErr, let buffer else { return false }
        let copy = packet.payload.withUnsafeBytes { raw in
            CMBlockBufferReplaceDataBytes(with: raw.baseAddress!, blockBuffer: buffer, offsetIntoDestination: 0, dataLength: size)
        }
        guard copy == noErr else { return false }
        var sample: CMSampleBuffer?
        var sampleSize = size
        let time = CMClockGetTime(CMClockGetHostTimeClock())
        var timing = CMSampleTimingInfo(duration: .invalid, presentationTimeStamp: time, decodeTimeStamp: .invalid)
        guard CMSampleBufferCreateReady(allocator: nil, dataBuffer: buffer, formatDescription: format,
            sampleCount: 1, sampleTimingEntryCount: 1, sampleTimingArray: &timing, sampleSizeEntryCount: 1,
            sampleSizeArray: &sampleSize, sampleBufferOut: &sample) == noErr, let sample else { return false }
        if let attachments = CMSampleBufferGetSampleAttachmentsArray(sample, createIfNecessary: true),
           CFArrayGetCount(attachments) > 0 {
            let entry = unsafeBitCast(CFArrayGetValueAtIndex(attachments, 0), to: CFMutableDictionary.self)
            CFDictionarySetValue(entry, Unmanaged.passUnretained(kCMSampleAttachmentKey_DisplayImmediately).toOpaque(),
                                  Unmanaged.passUnretained(kCFBooleanTrue).toOpaque())
        }
        renderer.enqueue(sample)
        #if os(iOS)
        if !local { CallPictureInPicture.shared.mirror(sample) }
        #endif
        prior = packet.sequence
        return true
    }

    private static func format(_ config: Data) -> CMVideoFormatDescription? {
        // Mycel sends one SPS and one PPS in a baseline AVC decoder configuration record.
        guard config.count > 10, config[0] == 1, config[4] & 3 == 3, config[5] & 31 == 1 else { return nil }
        let spsSize = Int(config[6]) << 8 | Int(config[7])
        let ppsHeader = 8 + spsSize
        guard spsSize > 0, ppsHeader + 3 <= config.count, config[ppsHeader] == 1 else { return nil }
        let ppsSize = Int(config[ppsHeader + 1]) << 8 | Int(config[ppsHeader + 2])
        guard ppsSize > 0, ppsHeader + 3 + ppsSize <= config.count else { return nil }
        return config.withUnsafeBytes { raw -> CMVideoFormatDescription? in
            guard let base = raw.bindMemory(to: UInt8.self).baseAddress else { return nil }
            let pointers = [base.advanced(by: 8), base.advanced(by: ppsHeader + 3)]
            var output: CMFormatDescription?
            let result = CMVideoFormatDescriptionCreateFromH264ParameterSets(allocator: nil, parameterSetCount: 2,
                parameterSetPointers: pointers, parameterSetSizes: [spsSize, ppsSize], nalUnitHeaderLength: 4,
                formatDescriptionOut: &output)
            return result == noErr ? output : nil
        }
    }
}

#if os(macOS)
private struct CameraSurfaceView: NSViewRepresentable {
    let tile: CameraTile
    class Host: NSView {
        let video: AVSampleBufferDisplayLayer
        init(_ video: AVSampleBufferDisplayLayer) { self.video = video; super.init(frame: .zero); wantsLayer = true; layer?.addSublayer(video) }
        required init?(coder: NSCoder) { nil }
        override func layout() { super.layout(); video.frame = bounds }
    }
    func makeNSView(context: Context) -> Host { Host(tile.layer) }
    func updateNSView(_ nsView: Host, context: Context) {}
}
#else
private struct CameraSurfaceView: UIViewRepresentable {
    let tile: CameraTile
    class Host: UIView {
        let video: AVSampleBufferDisplayLayer
        let remote: Bool
        init(_ video: AVSampleBufferDisplayLayer, remote: Bool) {
            self.video = video
            self.remote = remote
            super.init(frame: .zero)
            // Smart Invert leaves camera pictures as they are (a11y H1).
            accessibilityIgnoresInvertColors = true
            layer.addSublayer(video)
        }
        required init?(coder: NSCoder) { nil }
        override func layoutSubviews() { super.layoutSubviews(); video.frame = bounds }
        // Their picture on screen is the Picture in Picture source.
        override func didMoveToWindow() {
            super.didMoveToWindow()
            guard remote else { return }
            if window != nil { CallPictureInPicture.shared.attach(self) } else { CallPictureInPicture.shared.detach(self) }
        }
    }
    func makeUIView(context: Context) -> Host { Host(tile.layer, remote: !tile.local) }
    func updateUIView(_ uiView: Host, context: Context) {}
}
#endif

/// Camera pictures for a call. `.stage` is the call screen: one large picture with yours in the
/// corner, or a grid for a group, falling back to pictures of people. `.strip` is a row of small
/// tiles for the in-call bar. Only one CallVideo per call should be on screen: it owns the feed.
struct CallVideo: View {
    enum Layout { case strip, stage }
    let call: PhoneCall
    var layout: Layout = .strip
    /// The picture shown in a one-to-one call while the other camera is off.
    var avatarKey: String? = nil
    @EnvironmentObject private var model: ChatsModel
    @State private var tiles: [CameraTile] = []
    @State private var error: String?
    private var showing: [CameraTile] {
        tiles.filter { tile in
            tile.local ? call.video.camera == "on" : call.participants.contains { $0.id == tile.id && $0.video.remoteCamera }
        }
    }

    var body: some View {
        Group {
            switch layout {
            case .strip: strip
            case .stage: call.group ? AnyView(grid) : AnyView(single)
            }
        }
        .task(id: call.id) {
            let id = call.id
            do {
                let _: Bool = try await model.engine.call("native_video_subscribe", ["call": id])
                var lastRequest: [String: Date] = [:]
                while !Task.isCancelled {
                    for bytes in try await model.engine.videoFrames(for: id) {
                        guard let packet = VideoPacket(bytes) else { continue }
                        let tile: CameraTile
                        if let existing = tiles.first(where: { $0.id == packet.peer }) { tile = existing }
                        else { tile = CameraTile(packet); tiles.append(tile) }
                        if !tile.enqueue(packet) && Date().timeIntervalSince(lastRequest[tile.id] ?? .distantPast) > 1 {
                            lastRequest[tile.id] = Date()
                            try? await model.engine.action("video_keyframe", ["call": id, "source": packet.local ? "local" : "remote"])
                        }
                    }
                    try await Task.sleep(nanoseconds: 25_000_000)
                }
            } catch is CancellationError {} catch { self.error = error.localizedDescription }
            let _: Bool? = try? await model.engine.call("native_video_unsubscribe", ["call": id])
            tiles = []
        }
    }

    private func label(_ tile: CameraTile) -> Text {
        if tile.local { return Text("Your camera") }
        if let name = call.participants.first(where: { $0.id == tile.id })?.name { return Text(verbatim: name) }
        return Text("Camera")
    }

    // MARK: In-call bar

    private var strip: some View {
        VStack(alignment: .leading, spacing: Theme.Space.xs) {
            if !showing.isEmpty {
                ScrollView(.horizontal) {
                    HStack(spacing: Theme.Space.xs) {
                        ForEach(showing) { tile in
                            CameraSurfaceView(tile: tile).accessibilityIgnoresInvertColors().frame(width: 160, height: 100)
                                .background(Theme.ink)
                                .clipShape(RoundedRectangle(cornerRadius: Theme.Radius.row, style: .continuous))
                                .accessibilityLabel(label(tile))
                        }
                    }
                }
            }
            if let error { Text(verbatim: error).mycelType(Theme.Typo.meta).foregroundStyle(Theme.OnBlack.danger) }
        }
    }

    // MARK: One-to-one call screen (Paper: Video call)

    /// A portrait camera can use the available height. SwiftUI proposes
    /// the space left by the caller's name, status and controls. Updating
    /// the aspect ratio does not replace the decoder when a phone rotates.
    private struct RemoteCamera: View {
        @ObservedObject var tile: CameraTile

        var body: some View {
            CameraSurfaceView(tile: tile).accessibilityIgnoresInvertColors()
                .aspectRatio(tile.pictureSize, contentMode: .fit)
                .frame(maxWidth: .infinity)
        }
    }

    private var single: some View {
        let remote = showing.first { !$0.local }
        let mine = showing.first { $0.local }
        return VStack(spacing: Theme.Space.s) {
            ZStack(alignment: .topTrailing) {
                if let remote {
                    RemoteCamera(tile: remote)
                        .background(Theme.ground)
                        .clipShape(RoundedRectangle(cornerRadius: Theme.Radius.card, style: .continuous))
                        .accessibilityLabel(label(remote))
                } else {
                    Avatar(key: avatarKey ?? call.peer, name: call.name, size: 128, ring: Theme.brandGround)
                        .frame(maxWidth: .infinity, minHeight: 140)
                }
                if let mine {
                    CameraSurfaceView(tile: mine).accessibilityIgnoresInvertColors()
                        .frame(width: 132, height: 84)
                        .background(Theme.ground)
                        .clipShape(RoundedRectangle(cornerRadius: Theme.Radius.field, style: .continuous))
                        .overlay(alignment: .bottomLeading) { youLabel.padding(Theme.Space.xs) }
                        .overlay(RoundedRectangle(cornerRadius: Theme.Radius.field, style: .continuous).strokeBorder(Theme.line))
                        .padding(Theme.Space.s)
                        .accessibilityLabel("Your camera")
                }
            }
            if let error { Text(verbatim: error).mycelType(Theme.Typo.meta).foregroundStyle(Theme.OnBlack.danger) }
        }
    }

    // MARK: Group call screen (Paper: Group call)

    private struct Person: Identifiable { let id: String; let name: String; let local: Bool }

    private var people: [Person] {
        call.participants.map { Person(id: $0.id, name: $0.name, local: false) }
            + [Person(id: model.profile?.id ?? "me", name: "You", local: true)]
    }

    private var grid: some View {
        let columns = people.count <= 4 ? 2 : 3
        return LazyVGrid(columns: Array(repeating: GridItem(.flexible(), spacing: Theme.Space.s), count: columns),
                         spacing: Theme.Space.s) {
            ForEach(people) { person in
                let tile = showing.first { person.local ? $0.local : (!$0.local && $0.id == person.id) }
                ZStack {
                    // Camera off: an on-black tile with the person's picture (Paper Pb3 page 10).
                    Rectangle().fill(Theme.onBlackFill)
                    if let tile {
                        CameraSurfaceView(tile: tile).accessibilityIgnoresInvertColors()
                    } else {
                        Avatar(key: person.id, name: person.local ? (model.profile?.name ?? person.name) : person.name, size: 64,
                               ring: Theme.brandGround)
                    }
                }
                .aspectRatio(16 / 10, contentMode: .fit)
                .clipShape(RoundedRectangle(cornerRadius: Theme.Radius.card, style: .continuous))
                .overlay(alignment: .bottomLeading) {
                    (person.local ? Text("You") : Text(verbatim: PersonName.first(person.name)))
                        .mycelType(Theme.Typo.bubbleMeta.weight(.medium)).foregroundStyle(Theme.ink).lineLimit(1)
                        .padding(.horizontal, Theme.Space.xs + 2).padding(.vertical, 2)
                        .background(Theme.raised, in: Capsule())
                        .padding(Theme.Space.s)
                }
                .accessibilityElement(children: .ignore)
                .accessibilityLabel(person.local ? Text("You") : Text(verbatim: person.name))
                .accessibilityValue(tile == nil ? Text("Camera off") : Text(""))
            }
        }
    }

    private var youLabel: some View {
        Text("You").mycelType(Theme.Typo.bubbleMeta.weight(.medium)).foregroundStyle(Theme.ink)
            .padding(.horizontal, Theme.Space.xs + 2).padding(.vertical, 2)
            .background(Theme.raised, in: Capsule())
    }
}
