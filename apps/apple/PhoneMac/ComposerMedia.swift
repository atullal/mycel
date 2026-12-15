import AVFoundation
import PhotosUI
import ImageIO
import SwiftUI
import UniformTypeIdentifiers

enum ComposerFiles {
    static let folder = FileManager.default.temporaryDirectory.appendingPathComponent("mycel-composer-media", isDirectory: true)

    static func new(_ name: String) throws -> URL {
        let staging = folder.appendingPathComponent(UUID().uuidString, isDirectory: true)
        try FileManager.default.createDirectory(at: staging, withIntermediateDirectories: true,
                                                attributes: [.posixPermissions: 0o700])
        return staging.appendingPathComponent(name)
    }

    // Rebuild a display-sized still from pixels. Nothing from the source's EXIF,
    // GPS, maker notes, XMP or filename is copied into the shared JPEG.
    static func renderStill(_ source: URL) throws -> URL {
        let output = try new("Photo.jpg")
        do {
            guard let original = CGImageSourceCreateWithURL(source as CFURL, nil),
                  let image = CGImageSourceCreateThumbnailAtIndex(original, 0, [
                    kCGImageSourceCreateThumbnailFromImageAlways: true,
                    kCGImageSourceCreateThumbnailWithTransform: true,
                    kCGImageSourceThumbnailMaxPixelSize: 4096
                  ] as CFDictionary),
                  let dest = CGImageDestinationCreateWithURL(output as CFURL, UTType.jpeg.identifier as CFString, 1, nil)
            else { throw MycelError("Couldn't prepare this photo. Choose a different picture or send the original.") }
            CGImageDestinationAddImage(dest, image, [kCGImageDestinationLossyCompressionQuality: 0.91] as CFDictionary)
            guard CGImageDestinationFinalize(dest) else { throw MycelError("Couldn't finish preparing the photo.") }
            return output
        } catch { remove(output); throw error }
    }

    static func remove(_ url: URL?) {
        guard let url else { return }
        let enclosing = url.deletingLastPathComponent()
        guard enclosing.deletingLastPathComponent().standardizedFileURL.path == folder.standardizedFileURL.path,
              UUID(uuidString: enclosing.lastPathComponent) != nil else { return }
        try? FileManager.default.removeItem(at: enclosing)
    }

    static func prune() {
        let key: Set<URLResourceKey> = [.contentModificationDateKey]
        guard let children = try? FileManager.default.contentsOfDirectory(at: folder, includingPropertiesForKeys: Array(key)) else { return }
        for dir in children {
            if UUID(uuidString: dir.lastPathComponent) != nil, let date = try? dir.resourceValues(forKeys: key).contentModificationDate,
               date < Date().addingTimeInterval(-86400) { try? FileManager.default.removeItem(at: dir) }
        }
    }
}

struct ChosenMedia: Transferable {
    let file: URL
    static var transferRepresentation: some TransferRepresentation {
        FileRepresentation(importedContentType: .data) { received in
            let url = try ComposerFiles.new(received.file.lastPathComponent)
            do { try FileManager.default.copyItem(at: received.file, to: url) }
            catch { ComposerFiles.remove(url); throw error }
            return ChosenMedia(file: url)
        }
    }
}

// MARK: - Voice message (Paper 22G-0 recording, 26G-0 review)

/// Both recording paths use the same temporary directory, codec and time limit.
@MainActor
private enum VoiceCapture {
    static let limit: TimeInterval = 300

    static func start() throws -> AVAudioRecorder {
        var file: URL?
        do {
            #if os(iOS)
            let session = AVAudioSession.sharedInstance()
            try session.setCategory(.playAndRecord, mode: .default, options: [.defaultToSpeaker])
            try session.setActive(true)
            #endif
            let url = try ComposerFiles.new("Voice note.m4a")
            file = url
            let device = try AVAudioRecorder(url: url, settings: [
                AVFormatIDKey: kAudioFormatMPEG4AAC, AVSampleRateKey: 44100, AVNumberOfChannelsKey: 1,
                AVEncoderBitRateKey: 64000
            ])
            device.isMeteringEnabled = true
            guard device.record(forDuration: limit) else { throw MycelError("The microphone couldn't start recording.") }
            return device
        } catch {
            releaseSession()
            ComposerFiles.remove(file)
            throw error
        }
    }

    static func releaseSession() {
        #if os(iOS)
        // Do not deactivate the call's session when a call takes over.
        guard !ChatsModel.shared.calls.contains(where: { $0.state != "ended" && $0.state != "joinable" }) else { return }
        try? AVAudioSession.sharedInstance().setActive(false, options: [.notifyOthersOnDeactivation])
        #endif
    }
}

/// A cancelled drag stays cancelled until lift, even if the finger returns.
struct VoicePress {
    enum Phase { case idle, waiting, recording, cancelled }
    enum Release { case review, send, discard }
    static let delay: TimeInterval = 0.35
    static let minimum: TimeInterval = 0.45
    private(set) var phase: Phase = .idle
    private var began = Date.distantPast

    mutating func begin(at time: Date) {
        began = time
        phase = .waiting
    }

    mutating func startRecording() {
        if phase == .waiting { phase = .recording }
    }

    mutating func cancel() { phase = .cancelled }

    func movedAway(_ distance: CGSize) -> Bool {
        distance.width <= -56 || hypot(distance.width, distance.height) >= 72
    }

    mutating func release(at time: Date, translation: CGSize) -> Release {
        defer { phase = .idle }
        guard !movedAway(translation) else { return .discard }
        switch phase {
        case .waiting where time.timeIntervalSince(began) < Self.delay && hypot(translation.width, translation.height) <= 16:
            return .review
        case .recording:
            return .send
        default:
            return .discard
        }
    }
}

/// The mic stays mounted while recording so mouse-up outside its bounds
/// can cancel safely. Only end() can transfer ownership of a finished file.
@MainActor
final class HeldVoice: ObservableObject {
    @Published private(set) var notice: String?
    @Published private(set) var press = VoicePress()
    private var device: AVAudioRecorder?
    private var timer: Task<Void, Never>?

    func move(_ value: DragGesture.Value, allowed: @escaping @MainActor () -> Bool) {
        if press.phase == .idle {
            guard allowed() else { return }
            press.begin(at: value.time)
            notice = nil
            timer = Task { [weak self] in
                do { try await Task.sleep(for: .seconds(VoicePress.delay)) } catch { return }
                guard let self, self.press.phase == .waiting else { return }
                guard allowed() else { self.cancel(); return }
                self.start()
            }
        }
        if press.phase != .cancelled, press.movedAway(value.translation) {
            cancel("Recording cancelled")
        }
    }

    private func start() {
        switch AVCaptureDevice.authorizationStatus(for: .audio) {
        case .notDetermined:
            // A system prompt interrupts tracking. Never start after it returns.
            cancel("Allow microphone access, then hold again.")
            AVCaptureDevice.requestAccess(for: .audio) { _ in }
            return
        case .authorized:
            break
        default:
            cancel("Allow microphone access in Settings to record a voice message.")
            return
        }
        do {
            device = try VoiceCapture.start()
            press.startRecording()
            Haptics.start()
            update()
        } catch { cancel(error.localizedDescription) }
    }

    private func update() {
        guard let device, device.isRecording else {
            cancel("Recording stopped. Hold again to retry.")
            return
        }
        let elapsed = Duration.seconds(device.currentTime).formatted(.time(pattern: .minuteSecond))
        notice = "\(elapsed) · Release to send · Slide left to cancel"
        timer = Task { [weak self] in
            do { try await Task.sleep(for: .milliseconds(150)) } catch { return }
            self?.update()
        }
    }

    func end(_ value: DragGesture.Value, allowed: Bool, review: () -> Void, send: (URL) -> Void) {
        timer?.cancel()
        timer = nil
        let action = press.release(at: value.time, translation: value.translation)
        guard allowed else { discard(); notice = nil; return }
        switch action {
        case .review:
            review()
        case .discard:
            if device != nil { notice = "Recording cancelled" }
            discard()
        case .send:
            guard let device, device.isRecording else {
                discard()
                notice = "Recording stopped. Hold again to retry."
                return
            }
            let url = device.url
            device.stop()
            self.device = nil
            VoiceCapture.releaseSession()
            Haptics.stop()
            // Check the finalized audio, not how long the press lasted.
            guard let audio = try? AVAudioPlayer(contentsOf: url), audio.duration >= VoicePress.minimum else {
                ComposerFiles.remove(url)
                notice = "Recording too short. Hold a little longer."
                return
            }
            notice = nil
            send(url)
        }
    }

    func cancel(_ reason: String? = nil) {
        guard press.phase != .idle else { return }
        press.cancel()
        notice = reason
        discard()
    }

    func clearNotice() {
        guard press.phase == .idle else { return }
        notice = nil
    }

    func reset() {
        if press.phase == .recording { notice = "Recording cancelled" }
        discard()
        press = VoicePress()
    }

    private func discard() {
        timer?.cancel()
        timer = nil
        guard let device else { return }
        device.stop()
        self.device = nil
        VoiceCapture.releaseSession()
        ComposerFiles.remove(device.url)
        Haptics.stop()
    }
}

struct VoiceNoteRecorder: View {
    /// Who the recording goes to, for the "Send to" row.
    let recipient: String
    /// Hands the finished file over; the recorder no longer owns it after this.
    let use: (URL) -> Void
    @Environment(\.dismiss) private var dismiss
    @State private var recorder: AVAudioRecorder?
    @State private var file: URL?
    @State private var recording = false
    @State private var preparing = false
    @State private var elapsed: TimeInterval = 0
    @State private var levels: [Float] = []
    @State private var error: String?
    @State private var active = true
    @StateObject private var player = AudioPlayback()

    @Environment(\.scenePhase) private var phase
    private static let bars = 40

    /// Shown in place of the composer box (host .mx-voice-recorder) rather than in a sheet.
    var inline = false
    /// Closes the recorder when it isn't presented as a sheet.
    var close: (() -> Void)? = nil

    private func finish() { if let close { close() } else { dismiss() } }

    var body: some View {
        Group {
            if inline {
                panel
                    .padding(10)
                    .background(Theme.field, in: RoundedRectangle(cornerRadius: 14, style: .continuous))
                    .overlay(RoundedRectangle(cornerRadius: 14, style: .continuous).strokeBorder(Theme.line))
                    .accessibilityElement(children: .contain)
                    .accessibilityLabel("Voice note recorder")
            } else {
                PanelSheet(title: "Voice message", close: { finish() }) { panel }
            }
        }
        .task { await start() }
        .task(id: recording) {
            while recording && !Task.isCancelled {
                if let recorder {
                    guard recorder.isRecording else { stop(); return }
                    recorder.updateMeters()
                    elapsed = recorder.currentTime
                    let power = recorder.averagePower(forChannel: 0)
                    levels.append(max(0.08, min(1, (power + 50) / 50)))
                    if elapsed >= VoiceCapture.limit { stop() }
                }
                do { try await Task.sleep(nanoseconds: 100_000_000) } catch { return }
            }
        }
        .onChange(of: phase) { _, newPhase in
            if newPhase != .active && recording { stop() }
        }
        .onDisappear {
            active = false
            if recording { stop() }
            player.stop()
            ComposerFiles.remove(file)
        }
    }

    private var panel: some View {
            VStack(alignment: .leading, spacing: inline ? Theme.Space.m : Theme.Space.l) {
                HStack(spacing: Theme.Space.m) {
                    Button {
                        if recording { stop() }
                        else if let file { player.toggle(file) }
                        else { Task { await start() } }
                    } label: {
                        Image(systemName: recording ? "stop.fill" : file != nil ? (player.playing ? "pause.fill" : "play.fill") : "mic.fill")
                            .font(.system(size: 15, weight: .bold)).foregroundStyle(Theme.accent)
                            .frame(width: 42, height: 42).background(Theme.accentSoft, in: Circle())
                    }
                    .buttonStyle(.plain)
                    .accessibilityLabel(recording ? "Stop recording" : file != nil ? (player.playing ? "Pause" : "Play recording") : "Start recording")
                    .disabled(preparing)
                    Waveform(levels: shownLevels, progress: playbackProgress, height: 38)
                    Text(Duration.seconds(file != nil && player.playing ? player.position : elapsed)
                            .formatted(.time(pattern: .minuteSecond)))
                        .font(Theme.meta.weight(.semibold)).foregroundStyle(Theme.ink2).monospacedDigit()
                }
                Text(caption).font(Theme.meta.weight(.semibold)).foregroundStyle(Theme.ink2)
                if inline, let error {
                    Text(error).font(Theme.chatSubtitle).foregroundStyle(Theme.danger).fixedSize(horizontal: false, vertical: true)
                } else if inline {
                    EmptyView()
                } else if let error {
                    Text(error).font(Theme.body).foregroundStyle(Theme.danger).fixedSize(horizontal: false, vertical: true)
                } else if file == nil || recording {
                    Text("Record up to five minutes. You can listen before sending.")
                        .font(Theme.body).foregroundStyle(Theme.ink2).fixedSize(horizontal: false, vertical: true)
                } else {
                    InfoRow(title: "Send to", value: recipient)
                }
                if recording || file == nil {
                    HStack(spacing: Theme.Space.s) {
                        if recording {
                            Button("Stop recording") { stop() }.buttonStyle(PrimaryButtonStyle(fullWidth: true))
                                .keyboardShortcut(.defaultAction)
                        } else {
                            Button("Start recording") { Task { await start() } }.buttonStyle(PrimaryButtonStyle(fullWidth: true))
                                .keyboardShortcut(.defaultAction).disabled(preparing)
                        }
                        Button(inline ? "Cancel recording" : "Cancel") { finish() }.buttonStyle(SecondaryButtonStyle(fullWidth: true))
                    }.padding(.top, Theme.Space.s)
                } else if let file {
                    let stack = inline ? AnyLayout(HStackLayout(spacing: Theme.Space.s)) : AnyLayout(VStackLayout(spacing: Theme.Space.s))
                    stack {
                        Button("Use recording") {
                            player.stop()
                            self.file = nil
                            use(file)
                            finish()
                        }
                        .buttonStyle(PrimaryButtonStyle(fullWidth: true)).keyboardShortcut(.defaultAction)
                        Button("Record again") { again() }.buttonStyle(SecondaryButtonStyle(fullWidth: true))
                        if inline { Button("Cancel recording") { finish() }.buttonStyle(SecondaryButtonStyle(fullWidth: true)) }
                    }.padding(.top, Theme.Space.s)
                }
            }
    }

    private var caption: String {
        if preparing { return "Getting the microphone ready" }
        if recording { return "Recording" }
        if file != nil { return player.playing ? "Playing" : "Play recording" }
        return error == nil ? "Ready" : "Not recording"
    }

    /// While recording, the most recent levels scroll in from the right; afterwards, the whole note.
    private var shownLevels: [Float] {
        if recording {
            let tail = Array(levels.suffix(Self.bars))
            return Array(repeating: Float(0.08), count: max(0, Self.bars - tail.count)) + tail
        }
        guard !levels.isEmpty else { return Array(repeating: 0.08, count: Self.bars) }
        let step = max(1, levels.count / Self.bars)
        return stride(from: 0, to: levels.count, by: step).map { start in
            let slice = levels[start..<min(levels.count, start + step)]
            return slice.max() ?? 0.08
        }
    }

    private var playbackProgress: Double {
        guard file != nil, !recording else { return 1 }
        guard player.playing || player.position > 0, player.duration > 0 else { return 1 }
        return player.position / player.duration
    }

    private func again() {
        player.stop()
        ComposerFiles.remove(file)
        file = nil
        elapsed = 0
        levels = []
        Task { await start() }
    }

    private func start() async {
        guard !recording, !preparing, file == nil else { return }
        preparing = true
        defer { preparing = false }
        guard await AVCaptureDevice.requestAccess(for: .audio) else {
            error = "Mycel can’t use the microphone. Allow it in System Settings to record a voice message."
            return
        }
        guard active, !Task.isCancelled, phase == .active,
              !ChatsModel.shared.calls.contains(where: { $0.state != "ended" }) else { return }
        do {
            let device = try VoiceCapture.start()
            file = device.url
            recorder = device
            recording = true
            error = nil
        } catch {
            self.error = error.localizedDescription
        }
    }

    private func stop() {
        if let recorder {
            if recorder.isRecording { elapsed = recorder.currentTime }
            recorder.stop()
            VoiceCapture.releaseSession()
        }
        recording = false
        recorder = nil
    }
}

// MARK: - Review an attachment (Paper 1RT-0) and file sharing (1UM-0)

/// What the person chose in the review panel.
struct AttachmentChoice {
    var caption: String
    /// Rebuild photos from pixels so no location or camera details travel with them.
    var stripPhotoDetails: Bool
    /// Paper "Sharing: Public": the same file is one file everywhere.
    var isPublic: Bool
}

struct AttachmentReview: View {
    let file: URL
    let isPhoto: Bool
    let initialCaption: String
    /// Upload progress for the file being sent, when the core reports it.
    let progress: Double?
    let send: (AttachmentChoice) async throws -> Void
    @Environment(\.dismiss) private var dismiss
    @State private var caption: String
    @State private var stripDetails = true
    @State private var isPublic = false
    @State private var choosingSharing = false
    @State private var thumbnail: CGImage?
    @State private var size: UInt64?
    @State private var busy = false
    @State private var error: String?

    init(file: URL, isPhoto: Bool, initialCaption: String, progress: Double?,
         send: @escaping (AttachmentChoice) async throws -> Void) {
        self.file = file
        self.isPhoto = isPhoto
        self.initialCaption = initialCaption
        self.progress = progress
        self.send = send
        _caption = State(initialValue: initialCaption)
    }

    private var kind: AttachmentKind {
        isPhoto ? .image : AttachmentKind(mime: UTType(filenameExtension: file.pathExtension)?.preferredMIMEType ?? "")
    }

    var body: some View {
        Group {
            if choosingSharing {
                PanelSheet(title: "File sharing", back: { choosingSharing = false }) { sharing }
            } else {
                PanelSheet(title: "Send attachment") { review }
            }
        }
        .disabled(busy)
        .task {
            size = (try? FileManager.default.attributesOfItem(atPath: file.path)[.size] as? NSNumber)?.uint64Value
            switch kind {
            case .image: thumbnail = await Thumbnails.image(file)
            case .video: thumbnail = await Thumbnails.video(file)
            default: break
            }
        }
    }

    private var review: some View {
        VStack(alignment: .leading, spacing: Theme.Space.m) {
            if let thumbnail {
                Image(thumbnail, scale: 1, label: Text(file.lastPathComponent)).resizable().scaledToFit()
                    .frame(maxWidth: .infinity, maxHeight: 220, alignment: .leading)
                    .clipShape(RoundedRectangle(cornerRadius: Theme.Radius.card, style: .continuous))
            }
            HStack(spacing: Theme.Space.m) {
                if thumbnail == nil {
                    Image(systemName: kind.icon).font(.system(size: 15, weight: .medium)).foregroundStyle(Theme.accent)
                        .frame(width: 36, height: 36)
                        .background(Theme.accentSoft, in: RoundedRectangle(cornerRadius: Theme.Radius.field, style: .continuous))
                }
                Text(file.lastPathComponent).font(Theme.name).foregroundStyle(Theme.ink)
                    .lineLimit(1).truncationMode(.middle)
                Spacer()
                if let size { Text(ByteFormat.string(size)).font(Theme.meta).foregroundStyle(Theme.ink2) }
            }
            .padding(.bottom, Theme.Space.xs)
            .overlay(alignment: .bottom) { Rectangle().fill(Theme.lineSoft).frame(height: 1).offset(y: Theme.Space.xs) }

            VStack(alignment: .leading, spacing: Theme.Space.xs + 2) {
                Text("Caption").font(Theme.meta.weight(.semibold)).foregroundStyle(Theme.ink2)
                TextField("Add a message", text: $caption, axis: .vertical).lineLimit(1...4).mycelField()
                    .onSubmit { submit() }
            }
            if isPhoto {
                Toggle(isOn: $stripDetails) {
                    VStack(alignment: .leading, spacing: 2) {
                        Text("Remove location and camera details").font(Theme.name).foregroundStyle(Theme.ink)
                        Text(stripDetails ? "Sends a clean copy of the picture." : "The original may include where it was taken.")
                            .font(Theme.meta).foregroundStyle(Theme.ink2)
                    }
                }
                .toggleStyle(.switch).tint(Theme.accent)
            }
            PanelRow(icon: "slider.horizontal.3", title: "Sharing: " + (isPublic ? "Public" : "Private")) {
                choosingSharing = true
            }
            if let error { Text(error).font(Theme.meta).foregroundStyle(Theme.danger).fixedSize(horizontal: false, vertical: true) }
            if busy, let progress { ProgressBar(value: progress) }
            Button(action: submit) {
                if busy { MycelLoader(scale: .small) } else { Text("Send") }
            }
            .buttonStyle(PrimaryButtonStyle(fullWidth: true))
            .keyboardShortcut(.defaultAction)
            .padding(.top, Theme.Space.s)
        }
    }

    private var sharing: some View {
        VStack(alignment: .leading, spacing: Theme.Space.l) {
            VStack(spacing: 0) {
                sharingOption(title: "Private", detail: "Only members of this chat can identify this copy.", selected: !isPublic) {
                    isPublic = false
                }
                sharingOption(title: "Public", detail: "Someone with the same file can tell it was shared.", selected: isPublic) {
                    isPublic = true
                }
            }
            Button("Done") { choosingSharing = false }
                .buttonStyle(PrimaryButtonStyle(fullWidth: true)).keyboardShortcut(.defaultAction)
        }
    }

    private func sharingOption(title: String, detail: String, selected: Bool, choose: @escaping () -> Void) -> some View {
        Button(action: choose) {
            HStack(alignment: .top) {
                VStack(alignment: .leading, spacing: 3) {
                    Text(title).font(Theme.name).foregroundStyle(Theme.ink)
                    Text(detail).font(Theme.meta).foregroundStyle(Theme.ink2)
                }
                Spacer()
                SelectionMark(selected: selected)
            }
            .padding(.vertical, Theme.Space.m)
            .overlay(alignment: .bottom) { Rectangle().fill(Theme.lineSoft).frame(height: 1) }
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .accessibilityAddTraits(selected ? .isSelected : [])
    }

    private func submit() {
        guard !busy else { return }
        busy = true
        error = nil
        Task {
            defer { busy = false }
            do {
                try await send(AttachmentChoice(caption: caption, stripPhotoDetails: isPhoto && stripDetails, isPublic: isPublic))
                dismiss()
            } catch { self.error = error.localizedDescription }
        }
    }
}

#if os(iOS)
struct TakePhoto: UIViewControllerRepresentable {
    let finish: (Result<URL?, Error>) -> Void
    func makeCoordinator() -> Coordinator { Coordinator(finish: finish) }
    func makeUIViewController(context: Context) -> UIImagePickerController {
        let picker = UIImagePickerController()
        picker.sourceType = .camera
        picker.mediaTypes = [UTType.image.identifier]
        picker.delegate = context.coordinator
        return picker
    }
    func updateUIViewController(_ controller: UIImagePickerController, context: Context) {}
    class Coordinator: NSObject, UIImagePickerControllerDelegate, UINavigationControllerDelegate {
        let finish: (Result<URL?, Error>) -> Void
        init(finish: @escaping (Result<URL?, Error>) -> Void) { self.finish = finish }
        func imagePickerControllerDidCancel(_ picker: UIImagePickerController) { finish(.success(nil)) }
        func imagePickerController(_ picker: UIImagePickerController, didFinishPickingMediaWithInfo info: [UIImagePickerController.InfoKey: Any]) {
            do {
                guard let image = info[.originalImage] as? UIImage, let data = image.jpegData(compressionQuality: 0.9)
                else { throw MycelError("The camera couldn't save this picture.") }
                let url = try ComposerFiles.new("Photo.jpg")
                try data.write(to: url, options: .atomic)
                finish(.success(url))
            } catch { finish(.failure(error)) }
        }
    }
}
#endif
