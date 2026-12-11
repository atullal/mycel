import AVFoundation
import SwiftUI
import Vision

/// Live camera that reports the first QR code it sees. Used for contact codes
/// and device linking.
struct InviteCamera: View {
    let onCode: (String) -> Void
    @StateObject private var camera = QRReader()

    var body: some View {
        ZStack {
            Theme.field
            if let error = camera.error {
                VStack(spacing: Theme.Space.s) {
                    Image(systemName: "camera").font(.system(size: 26, weight: .light)).foregroundStyle(Theme.ink3)
                    Text(error).font(Theme.body).foregroundStyle(Theme.ink2).multilineTextAlignment(.center)
                }
                .padding(Theme.Space.xl)
            } else {
                MycelLoader(scale: .small)
                CameraSurface(session: camera.session)
                Viewfinder().padding(Theme.Space.xxl).allowsHitTesting(false)
            }
        }
        .accessibilityElement(children: .combine)
        .accessibilityLabel(camera.error ?? "Camera. Point it at a Mycel QR code.")
        .onAppear { camera.start(onCode) }
        .onDisappear { camera.stop() }
    }
}

/// Four corner marks that frame where the QR code should go.
private struct Viewfinder: View {
    var body: some View {
        GeometryReader { box in
            let side = min(box.size.width, box.size.height)
            let arm = side * 0.14
            Path { path in
                let rect = CGRect(x: (box.size.width - side) / 2, y: (box.size.height - side) / 2, width: side, height: side)
                for (corner, dx, dy) in [(CGPoint(x: rect.minX, y: rect.minY), 1.0, 1.0),
                                         (CGPoint(x: rect.maxX, y: rect.minY), -1.0, 1.0),
                                         (CGPoint(x: rect.minX, y: rect.maxY), 1.0, -1.0),
                                         (CGPoint(x: rect.maxX, y: rect.maxY), -1.0, -1.0)] {
                    path.move(to: CGPoint(x: corner.x + dx * arm, y: corner.y))
                    path.addLine(to: corner)
                    path.addLine(to: CGPoint(x: corner.x, y: corner.y + dy * arm))
                }
            }
            .stroke(Theme.qrGround, style: StrokeStyle(lineWidth: 3, lineCap: .round, lineJoin: .round))
        }
        .accessibilityHidden(true)
    }
}

private final class QRReader: NSObject, ObservableObject, AVCaptureVideoDataOutputSampleBufferDelegate {
    @Published var error: String?
    let session = AVCaptureSession()
    private let queue = DispatchQueue(label: "mycel.invite.camera")
    private var deliver: ((String) -> Void)?
    private var active = false
    private let request = VNDetectBarcodesRequest()

    func start(_ action: @escaping (String) -> Void) {
        queue.async { self.active = true; self.deliver = action }
        AVCaptureDevice.requestAccess(for: .video) { allowed in
            self.queue.async {
                guard self.active else { return }
                guard allowed else { self.fail("Mycel can't use the camera. Allow it in Settings, or choose a QR image instead."); return }
                if self.session.inputs.isEmpty {
                    guard let device = AVCaptureDevice.default(for: .video),
                          let input = try? AVCaptureDeviceInput(device: device), self.session.canAddInput(input)
                    else { self.fail("No camera is available. Choose a QR image instead."); return }
                    let output = AVCaptureVideoDataOutput()
                    output.alwaysDiscardsLateVideoFrames = true
                    self.session.beginConfiguration()
                    self.session.sessionPreset = .medium
                    self.session.addInput(input)
                    guard self.session.canAddOutput(output) else {
                        self.session.removeInput(input)
                        self.session.commitConfiguration()
                        self.fail("No camera is available. Choose a QR image instead.")
                        return
                    }
                    self.session.addOutput(output)
                    output.setSampleBufferDelegate(self, queue: self.queue)
                    self.session.commitConfiguration()
                    self.request.symbologies = [.qr]
                }
                self.session.startRunning()
            }
        }
    }

    func stop() {
        queue.async { self.active = false; self.deliver = nil; if self.session.isRunning { self.session.stopRunning() } }
    }

    private func fail(_ message: String) { DispatchQueue.main.async { self.error = message } }

    func captureOutput(_ output: AVCaptureOutput, didOutput sampleBuffer: CMSampleBuffer, from connection: AVCaptureConnection) {
        guard active, let send = deliver, let pixels = CMSampleBufferGetImageBuffer(sampleBuffer) else { return }
        do {
            try VNImageRequestHandler(cvPixelBuffer: pixels).perform([request])
            if let code = request.results?.first?.payloadStringValue {
                deliver = nil
                DispatchQueue.main.async { send(code) }
            }
        } catch { return }
    }
}

#if os(macOS)
private struct CameraSurface: NSViewRepresentable {
    let session: AVCaptureSession
    func makeNSView(context: Context) -> NSView {
        let view = NSView()
        view.wantsLayer = true
        let preview = AVCaptureVideoPreviewLayer(session: session)
        preview.videoGravity = .resizeAspectFill
        view.layer = preview
        return view
    }
    func updateNSView(_ view: NSView, context: Context) {}
}
#else
private struct CameraSurface: UIViewRepresentable {
    final class Surface: UIView { override class var layerClass: AnyClass { AVCaptureVideoPreviewLayer.self } }
    let session: AVCaptureSession
    func makeUIView(context: Context) -> Surface {
        let view = Surface()
        if let preview = view.layer as? AVCaptureVideoPreviewLayer {
            preview.session = session
            preview.videoGravity = .resizeAspectFill
        }
        return view
    }
    func updateUIView(_ view: Surface, context: Context) {}
}
#endif
