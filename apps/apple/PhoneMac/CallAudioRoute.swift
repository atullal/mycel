#if os(iOS)
import AVFoundation
import AVKit
import SwiftUI
import UIKit

/// Where call audio plays on iPhone and iPad (SCREENS.md §7.2, §7.3). Audio calls start
/// on the earpiece with the proximity sensor on; video calls start on the speaker. The
/// Speaker control toggles the loudspeaker, and with headphones or Bluetooth connected it
/// shows `AudioRoutePicker` instead, the system's route menu.
@MainActor
final class CallAudioRoute: ObservableObject {
    static let shared = CallAudioRoute()
    /// The call is playing through the loudspeaker.
    @Published private(set) var speaker = false
    /// Headphones, a Bluetooth device, CarPlay or AirPlay are available: show the route menu.
    @Published private(set) var hasExternalRoutes = false
    /// What the call is playing through now, for the control's accessibility value.
    @Published private(set) var routeName = ""
    private var live = false
    private var video = false

    private init() {
        NotificationCenter.default.addObserver(forName: AVAudioSession.routeChangeNotification, object: nil, queue: .main) { _ in
            Task { @MainActor in CallAudioRoute.shared.read() }
        }
        read()
    }

    /// Turns the loudspeaker on or off for the current call.
    func setSpeaker(_ on: Bool) {
        do {
            try AVAudioSession.sharedInstance().overrideOutputAudioPort(on ? .speaker : .none)
            Haptics.selection()
        } catch { ChatsModel.shared.error = error.localizedDescription }
        read()
    }

    func toggleSpeaker() { setSpeaker(!speaker) }

    func callChanged(live: Bool, video: Bool) {
        guard live != self.live || video != self.video else { return }
        let becameVideo = video && !self.video
        self.live = live
        self.video = video
        // Turning the camera on moves the call to the speaker, as FaceTime does.
        if becameVideo && !hasExternalRoutes { try? AVAudioSession.sharedInstance().overrideOutputAudioPort(.speaker) }
        if !live { try? AVAudioSession.sharedInstance().overrideOutputAudioPort(.none) }
        read()
    }

    private func read() {
        let session = AVAudioSession.sharedInstance()
        let outputs = session.currentRoute.outputs
        speaker = outputs.contains { $0.portType == .builtInSpeaker }
        routeName = outputs.first?.portName ?? ""
        let external: Set<AVAudioSession.Port> = [.headphones, .bluetoothA2DP, .bluetoothHFP, .bluetoothLE, .carAudio, .airPlay, .usbAudio, .HDMI]
        hasExternalRoutes = outputs.contains { external.contains($0.portType) }
            || (session.availableInputs ?? []).contains { external.contains($0.portType) || $0.portType == .headsetMic }
        // The proximity sensor turns the screen off at your ear, so only for an audio call
        // on the earpiece.
        UIDevice.current.isProximityMonitoringEnabled = live && !video && outputs.contains { $0.portType == .builtInReceiver }
    }
}

/// The system's audio route menu (iPhone, Speaker, AirPods…), for the call screen's Speaker
/// control when more than one route is available. Its glyph follows `tint` and `activeTint`.
struct AudioRoutePicker: UIViewRepresentable {
    var tint: Color = .white
    var activeTint: Color = .white

    func makeUIView(context: Context) -> AVRoutePickerView {
        let picker = AVRoutePickerView()
        picker.prioritizesVideoDevices = false
        picker.backgroundColor = .clear
        update(picker)
        return picker
    }

    func updateUIView(_ picker: AVRoutePickerView, context: Context) { update(picker) }

    private func update(_ picker: AVRoutePickerView) {
        picker.tintColor = UIColor(tint)
        picker.activeTintColor = UIColor(activeTint)
    }
}
#endif
