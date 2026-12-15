import ImageIO
import PhotosUI
import SwiftUI
import UniformTypeIdentifiers
#if os(iOS)
import UIKit
#else
import AppKit
#endif

// Your profile photo (SCREENS.md, Profile; Paper Pb3 "Onboarding · Add a photo" and
// "Move and scale"): pick from Photos, the camera or a file, crop to a circle on black,
// then encode a small JPEG without metadata and hand it to `set_photo`.

/// Limits shared by every place that edits your name.
enum ProfileName {
    /// The longest name Mycel saves, in characters. Every name field uses this.
    static let maxLength = 64
    /// The counter shows once a name gets this close to the limit.
    static let counterFrom = 54

    static func clamp(_ name: String) -> String { String(name.prefix(maxLength)) }
}

/// Where a new profile photo comes from.
enum ProfilePhotoSource: String, Identifiable {
    case library, camera, file
    var id: String { rawValue }

    /// The camera is there to take a photo (iPhone and iPad with a camera only).
    static var canTakePhoto: Bool {
        #if os(iOS)
        UIImagePickerController.isSourceTypeAvailable(.camera)
        #else
        false
        #endif
    }
}

enum ProfilePhoto {
    /// The saved photo is this many pixels square.
    static let side = 512
    /// `set_photo` refuses larger files (crates/mycel-node, seal_photo).
    static let maxBytes = 262_144
    /// Pictures are decoded at most this large before cropping.
    static let workingSide: CGFloat = 2048

    /// Scales the centre square of `image` to 512 × 512 and writes it as a JPEG with no
    /// EXIF, GPS or other metadata, lowering quality until it fits. Returns a temporary file.
    static func encode(_ image: CGImage) throws -> URL {
        let square = min(image.width, image.height)
        let origin = CGPoint(x: (image.width - square) / 2, y: (image.height - square) / 2)
        let cropped = image.cropping(to: CGRect(origin: origin, size: CGSize(width: square, height: square))) ?? image
        guard let space = CGColorSpace(name: CGColorSpace.sRGB),
              let context = CGContext(data: nil, width: side, height: side, bitsPerComponent: 8, bytesPerRow: 0,
                                      space: space, bitmapInfo: CGImageAlphaInfo.noneSkipLast.rawValue) else {
            throw MycelError(String(localized: "Mycel couldn’t prepare this photo."))
        }
        context.interpolationQuality = .high
        context.setFillColor(CGColor(gray: 0, alpha: 1))
        context.fill(CGRect(x: 0, y: 0, width: side, height: side))
        context.draw(cropped, in: CGRect(x: 0, y: 0, width: side, height: side))
        guard let scaled = context.makeImage() else {
            throw MycelError(String(localized: "Mycel couldn’t prepare this photo."))
        }
        var quality = 0.8
        while true {
            let data = NSMutableData()
            guard let destination = CGImageDestinationCreateWithData(data, UTType.jpeg.identifier as CFString, 1, nil) else {
                throw MycelError(String(localized: "Mycel couldn’t prepare this photo."))
            }
            // A freshly drawn image carries no metadata; only the quality is written.
            CGImageDestinationAddImage(destination, scaled, [kCGImageDestinationLossyCompressionQuality: quality] as CFDictionary)
            guard CGImageDestinationFinalize(destination) else {
                throw MycelError(String(localized: "Mycel couldn’t prepare this photo."))
            }
            if data.length < maxBytes || quality <= 0.31 {
                guard data.length < maxBytes else { throw MycelError(String(localized: "This photo is too detailed to use.")) }
                let url = FileManager.default.temporaryDirectory
                    .appendingPathComponent("mycel-photo-\(UUID().uuidString).jpg")
                try (data as Data).write(to: url, options: .atomic)
                return url
            }
            quality -= 0.1
        }
    }

    /// Sets your photo to the JPEG at `url`, or removes it when `url` is nil. Refreshes
    /// the profile and forgets the old picture so every avatar updates. Deletes `url`.
    @MainActor
    static func set(_ url: URL?, model: ChatsModel) async throws {
        defer { if let url { try? FileManager.default.removeItem(at: url) } }
        let old = model.profile?.photo?.blob
        let path: Any = url?.path ?? NSNull()
        let _: Profile = try await model.engine.call("set_photo", ["path": path])
        try await model.refresh()
        if let old, old != model.profile?.photo?.blob { AvatarPhotoCache.shared.forget(old) }
    }

    /// Decodes image bytes upright (EXIF orientation applied), no larger than `workingSide`.
    static func decode(_ data: Data) -> CGImage? {
        guard let source = CGImageSourceCreateWithData(data as CFData, nil) else { return nil }
        let options: [CFString: Any] = [
            kCGImageSourceCreateThumbnailFromImageAlways: true,
            kCGImageSourceCreateThumbnailWithTransform: true,
            kCGImageSourceThumbnailMaxPixelSize: workingSide,
            kCGImageSourceShouldCacheImmediately: true,
        ]
        return CGImageSourceCreateThumbnailAtIndex(source, 0, options as CFDictionary)
    }

    /// Reads and decodes a picked or dropped file, with security-scoped access.
    static func decode(file url: URL) async -> CGImage? {
        await Task.detached(priority: .userInitiated) {
            let scoped = url.startAccessingSecurityScopedResource()
            defer { if scoped { url.stopAccessingSecurityScopedResource() } }
            guard let data = try? Data(contentsOf: url) else { return nil }
            return decode(data)
        }.value
    }
}

/// A picture waiting in the crop screen.
struct PendingPhoto: Identifiable {
    let id = UUID()
    let image: CGImage
}

// MARK: - Flow

extension View {
    /// Drives one way of choosing a photo: set `source` to start its picker, then the crop
    /// screen, then save. `source` goes back to nil when it's done or cancelled; `onSaved`
    /// runs after a photo is saved.
    func profilePhotoFlow(_ source: Binding<ProfilePhotoSource?>, onSaved: @escaping () -> Void = {}) -> some View {
        modifier(ProfilePhotoFlow(source: source, onSaved: onSaved))
    }
}

private struct ProfilePhotoFlow: ViewModifier {
    @Binding var source: ProfilePhotoSource?
    let onSaved: () -> Void
    @EnvironmentObject private var model: ChatsModel
    @State private var showLibrary = false
    @State private var showFile = false
    @State private var showCamera = false
    @State private var item: PhotosPickerItem?
    @State private var loading = false
    @State private var crop: PendingPhoto?
    /// A camera picture, cropped once the camera cover has gone.
    @State private var captured: CGImage?

    func body(content: Content) -> some View {
        content
            .onChange(of: source) { _, next in start(next) }
            .onAppear { start(source) }
            .photosPicker(isPresented: $showLibrary, selection: $item, matching: .images, preferredItemEncoding: .current)
            .onChange(of: item) { _, picked in
                guard let picked else { return }
                loading = true
                item = nil
                Task {
                    defer { loading = false }
                    let data = try? await picked.loadTransferable(type: Data.self)
                    if let data, let image = await Task.detached(priority: .userInitiated, operation: { ProfilePhoto.decode(data) }).value {
                        crop = PendingPhoto(image: image)
                    } else {
                        model.error = String(localized: "Mycel couldn’t open this photo.")
                        source = nil
                    }
                }
            }
            .onChange(of: showLibrary) { _, open in
                guard !open else { return }
                // Closing the picker without a choice ends the flow.
                DispatchQueue.main.async { if item == nil && !loading && crop == nil { source = nil } }
            }
            .fileImporter(isPresented: $showFile, allowedContentTypes: [.image]) { result in
                guard case let .success(url) = result else { source = nil; return }
                loading = true
                Task {
                    defer { loading = false }
                    if let image = await ProfilePhoto.decode(file: url) { crop = PendingPhoto(image: image) }
                    else { model.error = String(localized: "Mycel couldn’t open this file as a photo."); source = nil }
                }
            }
            #if os(iOS)
            .fullScreenCover(isPresented: $showCamera, onDismiss: {
                if let captured { crop = PendingPhoto(image: captured); self.captured = nil } else { source = nil }
            }) {
                CameraPicker { image in captured = image; showCamera = false }
                    .ignoresSafeArea()
            }
            .fullScreenCover(item: $crop, onDismiss: { source = nil }) { pending in cropView(pending) }
            #else
            .sheet(item: $crop, onDismiss: { source = nil }) { pending in cropView(pending) }
            #endif
    }

    private func cropView(_ pending: PendingPhoto) -> some View {
        PhotoCropView(image: pending.image, onCancel: { crop = nil }) { square in
            let file = try await Task.detached(priority: .userInitiated) { try ProfilePhoto.encode(square) }.value
            try await ProfilePhoto.set(file, model: model)
            crop = nil
            onSaved()
        }
        .environmentObject(model)
    }

    private func start(_ next: ProfilePhotoSource?) {
        switch next {
        case .library: showLibrary = true
        case .file: showFile = true
        case .camera:
            if ProfilePhotoSource.canTakePhoto { showCamera = true } else { source = nil }
        case nil: break
        }
    }
}

#if os(iOS)
/// The system camera, for Take Photo. Returns the picture upright and at most 2048 px.
private struct CameraPicker: UIViewControllerRepresentable {
    let done: (CGImage?) -> Void

    func makeUIViewController(context: Context) -> UIImagePickerController {
        let picker = UIImagePickerController()
        picker.sourceType = .camera
        picker.cameraDevice = .front
        picker.allowsEditing = false
        picker.delegate = context.coordinator
        return picker
    }
    func updateUIViewController(_ controller: UIImagePickerController, context: Context) {}
    func makeCoordinator() -> Coordinator { Coordinator(done: done) }

    final class Coordinator: NSObject, UIImagePickerControllerDelegate, UINavigationControllerDelegate {
        let done: (CGImage?) -> Void
        init(done: @escaping (CGImage?) -> Void) { self.done = done }

        func imagePickerController(_ picker: UIImagePickerController,
                                   didFinishPickingMediaWithInfo info: [UIImagePickerController.InfoKey: Any]) {
            guard let photo = info[.originalImage] as? UIImage else { done(nil); return }
            let longest = max(photo.size.width, photo.size.height)
            let scale = min(1, ProfilePhoto.workingSide / max(longest, 1))
            let size = CGSize(width: photo.size.width * scale, height: photo.size.height * scale)
            let format = UIGraphicsImageRendererFormat()
            format.scale = 1
            // Drawing applies the photo's orientation, so the result is upright.
            let upright = UIGraphicsImageRenderer(size: size, format: format).image { _ in
                photo.draw(in: CGRect(origin: .zero, size: size))
            }
            done(upright.cgImage)
        }
        func imagePickerControllerDidCancel(_ picker: UIImagePickerController) { done(nil) }
    }
}
#endif

// MARK: - Menu

/// The photo menu behind your avatar (Settings profile card, You menu, onboarding):
/// Choose Photo, Take Photo, Choose File… on the Mac, and Remove Photo once you have one.
struct ProfilePhotoMenu<Label: View>: View {
    @EnvironmentObject private var model: ChatsModel
    @State private var source: ProfilePhotoSource?
    @State private var removing = false
    private let label: Label

    init(@ViewBuilder label: () -> Label) { self.label = label() }

    var body: some View {
        Menu {
            Button { source = .library } label: { SwiftUI.Label("Choose Photo", systemImage: "photo.on.rectangle") }
            if ProfilePhotoSource.canTakePhoto {
                Button { source = .camera } label: { SwiftUI.Label("Take Photo", systemImage: "camera") }
            }
            #if os(macOS)
            Button { source = .file } label: { SwiftUI.Label("Choose File…", systemImage: "folder") }
            #endif
            if model.profile?.photo != nil {
                Divider()
                Button(role: .destructive) { remove() } label: { SwiftUI.Label("Remove Photo", systemImage: "trash") }
                    .disabled(removing)
            }
        } label: {
            label
        }
        .menuIndicator(.hidden)
        #if os(macOS)
        .menuStyle(.button)
        .buttonStyle(.plain)
        #endif
        .fixedSize()
        .accessibilityHint(Text("Choose or remove your photo"))
        .profilePhotoFlow($source)
    }

    private func remove() {
        removing = true
        Task {
            defer { removing = false }
            do { try await ProfilePhoto.set(nil, model: model) }
            catch { model.error = error.localizedDescription }
        }
    }
}

// MARK: - Drop

extension View {
    /// Lets someone drop a picture here to use as their photo (Mac and iPad). While a
    /// picture hovers, the view shows a focus ring, an accent-soft wash and a hint.
    func profilePhotoDropTarget(model: ChatsModel) -> some View {
        modifier(ProfilePhotoDrop(model: model))
    }
}

private struct ProfilePhotoDrop: ViewModifier {
    @ObservedObject var model: ChatsModel
    @State private var targeted = false
    @State private var crop: PendingPhoto?

    func body(content: Content) -> some View {
        let shape = RoundedRectangle(cornerRadius: Theme.Radius.card, style: .continuous)
        content
            .overlay {
                if targeted {
                    shape.fill(Theme.accentSoft)
                        .overlay {
                            Text("Drop to use as your photo").mycelType(Theme.Typo.name).foregroundStyle(Theme.ink)
                                .multilineTextAlignment(.center).padding(Theme.Space.m)
                        }
                        .allowsHitTesting(false)
                }
            }
            .mycelFocusRing(shape, focused: targeted)
            .onDrop(of: [.image, .fileURL], isTargeted: $targeted) { providers in
                guard let provider = providers.first else { return false }
                load(provider)
                return true
            }
            #if os(iOS)
            .fullScreenCover(item: $crop) { pending in cropView(pending) }
            #else
            .sheet(item: $crop) { pending in cropView(pending) }
            #endif
    }

    private func cropView(_ pending: PendingPhoto) -> some View {
        PhotoCropView(image: pending.image, onCancel: { crop = nil }) { square in
            let file = try await Task.detached(priority: .userInitiated) { try ProfilePhoto.encode(square) }.value
            try await ProfilePhoto.set(file, model: model)
            crop = nil
        }
        .environmentObject(model)
    }

    private func load(_ provider: NSItemProvider) {
        let failed = String(localized: "Mycel couldn’t open this file as a photo.")
        if provider.hasItemConformingToTypeIdentifier(UTType.image.identifier) {
            _ = provider.loadDataRepresentation(for: .image) { data, _ in
                let image = data.flatMap(ProfilePhoto.decode)
                Task { @MainActor in
                    if let image { crop = PendingPhoto(image: image) } else { model.error = failed }
                }
            }
        } else {
            _ = provider.loadObject(ofClass: URL.self) { url, _ in
                Task { @MainActor in
                    if let url, let image = await ProfilePhoto.decode(file: url) { crop = PendingPhoto(image: image) }
                    else { model.error = failed }
                }
            }
        }
    }
}

// MARK: - Crop

/// Move and scale (Paper Pb3): the picture on black under a circle; outside the circle
/// is dimmed. Pinch to zoom and drag to move; with VoiceOver, swipe up or down to zoom.
/// Choose works without any gesture: the picture starts centred and filling the circle.
struct PhotoCropView: View {
    let image: CGImage
    let onCancel: () -> Void
    /// Saves the cropped square. A thrown error shows under the picture.
    let onChoose: (CGImage) async throws -> Void

    @State private var zoom: CGFloat = 1
    @State private var settledZoom: CGFloat = 1
    @State private var offset: CGSize = .zero
    @State private var settledOffset: CGSize = .zero
    @State private var saving = false
    @State private var failure: String?
    @State private var circle: CGFloat = 0
    private let maxZoom: CGFloat = 4

    init(image: CGImage, onCancel: @escaping () -> Void, onChoose: @escaping (CGImage) async throws -> Void) {
        self.image = image
        self.onCancel = onCancel
        self.onChoose = onChoose
    }

    var body: some View {
        VStack(spacing: 0) {
            header
            GeometryReader { geometry in
                let diameter = max(1, min(geometry.size.width, geometry.size.height) - Theme.Space.xl * 2)
                stage(diameter: diameter, in: geometry.size)
                    .onAppear { circle = diameter }
                    .onChange(of: diameter) { _, next in circle = next; clamp() }
            }
            VStack(spacing: Theme.Space.m) {
                #if os(macOS)
                HStack(spacing: Theme.Space.s) {
                    Image(systemName: "minus.magnifyingglass").foregroundStyle(Theme.onBlack2).accessibilityHidden(true)
                    Slider(value: Binding(get: { zoom }, set: { zoom = $0; settledZoom = $0; clamp() }), in: 1...maxZoom)
                        .accessibilityLabel(Text("Zoom"))
                        .frame(maxWidth: 240)
                    Image(systemName: "plus.magnifyingglass").foregroundStyle(Theme.onBlack2).accessibilityHidden(true)
                }
                #endif
                if let failure {
                    Text(failure).mycelType(Theme.Typo.meta).foregroundStyle(Theme.OnBlack.danger)
                        .multilineTextAlignment(.center)
                }
                Text("Your photo is shared with your chats, encrypted. People nearby see only your name.")
                    .mycelType(Theme.Typo.footnote).foregroundStyle(Theme.onBlack2)
                    .multilineTextAlignment(.center).fixedSize(horizontal: false, vertical: true)
            }
            .padding(.horizontal, Theme.Space.xl).padding(.bottom, Theme.Space.l)
        }
        .background(Theme.brandGround.ignoresSafeArea())
        .environment(\.colorScheme, .dark)
        .disabled(saving)
        #if os(macOS)
        .frame(width: 520, height: 640)
        #endif
    }

    private var header: some View {
        HStack {
            Button("Cancel", role: .cancel, action: onCancel)
                .keyboardShortcut(.cancelAction)
                .foregroundStyle(Color.white)
            Spacer(minLength: Theme.Space.s)
            Text("Move and scale").mycelType(Theme.Typo.name).foregroundStyle(Color.white)
                .accessibilityAddTraits(.isHeader)
            Spacer(minLength: Theme.Space.s)
            Button { choose() } label: {
                if saving { MycelLoader(scale: .small, onBlack: true) } else { Text("Choose").bold() }
            }
            .keyboardShortcut(.defaultAction)
            .foregroundStyle(Theme.OnBlack.accent)
        }
        .buttonStyle(.plain)
        .mycelType(Theme.Typo.body)
        .padding(.horizontal, Theme.Space.l)
        .frame(minHeight: Theme.Size.hitTarget)
        .padding(.top, Theme.Space.s)
    }

    private func stage(diameter: CGFloat, in size: CGSize) -> some View {
        let shown = displaySize(diameter)
        return ZStack {
            Image(decorative: image, scale: 1)
                .resizable()
                .interpolation(.high)
                .frame(width: shown.width, height: shown.height)
                .offset(offset)
            // Outside the circle: black at 55 % (Theme.photoMetaGround).
            Path { path in
                path.addRect(CGRect(origin: .zero, size: size))
                path.addEllipse(in: CGRect(x: (size.width - diameter) / 2, y: (size.height - diameter) / 2,
                                           width: diameter, height: diameter))
            }
            .fill(Theme.photoMetaGround, style: FillStyle(eoFill: true))
            .allowsHitTesting(false)
            Circle().strokeBorder(Theme.onBlack2, lineWidth: 1)
                .frame(width: diameter, height: diameter)
                .allowsHitTesting(false)
        }
        .frame(width: size.width, height: size.height)
        .clipped()
        .contentShape(Rectangle())
        .gesture(
            SimultaneousGesture(
                MagnifyGesture()
                    .onChanged { value in zoom = min(maxZoom, max(1, settledZoom * value.magnification)); clamp() }
                    .onEnded { _ in settledZoom = zoom; settledOffset = offset },
                DragGesture()
                    .onChanged { value in
                        offset = CGSize(width: settledOffset.width + value.translation.width,
                                        height: settledOffset.height + value.translation.height)
                        clamp()
                    }
                    .onEnded { _ in settledOffset = offset }
            )
        )
        .accessibilityElement()
        .accessibilityLabel(Text("Your photo"))
        .accessibilityValue(Text("Zoom \(Int((zoom * 100).rounded())) percent"))
        .accessibilityHint(Text("Swipe up or down to zoom."))
        .accessibilityAdjustableAction { direction in
            switch direction {
            case .increment: zoom = min(maxZoom, zoom + 0.25)
            case .decrement: zoom = max(1, zoom - 0.25)
            @unknown default: break
            }
            settledZoom = zoom
            clamp()
        }
    }

    /// The picture's size on screen: it fills the circle at zoom 1.
    private func displaySize(_ diameter: CGFloat) -> CGSize {
        let fill = diameter / CGFloat(min(image.width, image.height))
        return CGSize(width: CGFloat(image.width) * fill * zoom, height: CGFloat(image.height) * fill * zoom)
    }

    /// Keeps the circle covered by the picture.
    private func clamp() {
        guard circle > 0 else { return }
        let shown = displaySize(circle)
        let limitX = max(0, (shown.width - circle) / 2)
        let limitY = max(0, (shown.height - circle) / 2)
        offset = CGSize(width: min(limitX, max(-limitX, offset.width)), height: min(limitY, max(-limitY, offset.height)))
        settledOffset = CGSize(width: min(limitX, max(-limitX, settledOffset.width)),
                               height: min(limitY, max(-limitY, settledOffset.height)))
    }

    /// The square of the original picture under the circle.
    private func croppedSquare() -> CGImage {
        guard circle > 0 else { return image }
        let pointsPerPixel = circle / CGFloat(min(image.width, image.height)) * zoom
        let side = circle / pointsPerPixel
        let x = CGFloat(image.width) / 2 - offset.width / pointsPerPixel - side / 2
        let y = CGFloat(image.height) / 2 - offset.height / pointsPerPixel - side / 2
        let rect = CGRect(x: x, y: y, width: side, height: side).integral
            .intersection(CGRect(x: 0, y: 0, width: image.width, height: image.height))
        return image.cropping(to: rect) ?? image
    }

    private func choose() {
        guard !saving else { return }
        saving = true
        failure = nil
        let square = croppedSquare()
        Task {
            defer { saving = false }
            do { try await onChoose(square) } catch { failure = error.localizedDescription }
        }
    }
}
