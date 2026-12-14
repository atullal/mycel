#if os(iOS)
import AVFoundation
import AVKit
import UIKit

/// Picture in Picture for a video call (SCREENS.md §7.4, gap audit H6). When you leave
/// Mycel during a video call, their video keeps playing in a floating window over other
/// apps. The call screen's picture of the other person is the source view; the floating
/// window has its own display layer, fed the same frames only while it's showing.
@MainActor
final class CallPictureInPicture: NSObject, AVPictureInPictureControllerDelegate {
    static let shared = CallPictureInPicture()
    private var controller: AVPictureInPictureController?
    private weak var source: UIView?
    private let content = FloatingCallView()
    private var layer: AVSampleBufferDisplayLayer { content.video }
    private var showing = false

    override private init() {
        super.init()
        content.preferredContentSize = CGSize(width: 9, height: 16)
    }

    /// The view showing the other person's video on the call screen. Leaving the app while
    /// it's on screen starts Picture in Picture.
    func attach(_ view: UIView) {
        guard AVPictureInPictureController.isPictureInPictureSupported(), source !== view else { return }
        source = view
        let next = AVPictureInPictureController(contentSource: .init(activeVideoCallSourceView: view, contentViewController: content))
        next.canStartPictureInPictureAutomaticallyFromInline = true
        next.delegate = self
        controller = next
    }

    /// The source view left the screen: the call ended or the call screen closed.
    func detach(_ view: UIView) {
        guard source === view else { return }
        if showing { return }
        controller = nil
        source = nil
    }

    /// A frame of the other person's video, decoded again by the floating window while it
    /// shows. Its size shapes the window.
    func mirror(_ sample: CMSampleBuffer) {
        if let format = CMSampleBufferGetFormatDescription(sample) {
            let size = CMVideoFormatDescriptionGetPresentationDimensions(format, usePixelAspectRatio: true, useCleanAperture: true)
            if size.width > 0, size.height > 0, content.preferredContentSize != size { content.preferredContentSize = size }
        }
        guard showing else { return }
        let renderer = layer.sampleBufferRenderer
        if renderer.status == .failed { renderer.flush() }
        if renderer.isReadyForMoreMediaData { renderer.enqueue(sample) }
    }

    nonisolated func pictureInPictureControllerWillStartPictureInPicture(_ controller: AVPictureInPictureController) {
        Task { @MainActor in
            self.layer.sampleBufferRenderer.flush()
            self.showing = true
            // The floating window starts mid-stream: ask for a key frame so it has a picture at once.
            let model = ChatsModel.shared
            if let call = model.calls.first(where: { $0.state == "active" }) {
                try? await model.engine.action("video_keyframe", ["call": call.id, "source": "remote"])
            }
        }
    }

    nonisolated func pictureInPictureControllerDidStopPictureInPicture(_ controller: AVPictureInPictureController) {
        Task { @MainActor in
            self.showing = false
            self.layer.sampleBufferRenderer.flush()
            if self.source?.window == nil { self.controller = nil; self.source = nil }
        }
    }

    nonisolated func pictureInPictureController(_ controller: AVPictureInPictureController,
                                                restoreUserInterfaceForPictureInPictureStopWithCompletionHandler completionHandler: @escaping (Bool) -> Void) {
        Task { @MainActor in
            if let call = ChatsModel.shared.calls.first(where: { $0.state == "active" }) { CallStage.shared.expand(call.id) }
            completionHandler(true)
        }
    }

    nonisolated func pictureInPictureController(_ controller: AVPictureInPictureController,
                                                failedToStartPictureInPictureWithError error: Error) {
        Task { @MainActor in self.showing = false }
    }
}

/// The floating window's contents: the other person's video, filling it.
private final class FloatingCallView: AVPictureInPictureVideoCallViewController {
    let video = AVSampleBufferDisplayLayer()

    override func viewDidLoad() {
        super.viewDidLoad()
        view.backgroundColor = .black
        video.videoGravity = .resizeAspectFill
        view.layer.addSublayer(video)
    }

    override func viewDidLayoutSubviews() {
        super.viewDidLayoutSubviews()
        video.frame = view.bounds
    }
}
#endif
