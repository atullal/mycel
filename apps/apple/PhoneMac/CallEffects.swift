import AVFoundation
import SwiftUI
#if os(macOS)
import AppKit
import Intents
#else
import UIKit
#endif

/// What a call does outside the call screen (SCREENS.md §7.2): the Mac rings an incoming
/// call, bounces the Dock icon and tells VoiceOver; every platform plays a soft ringback
/// while their device rings; iPhone keeps the screen awake for video and uses the
/// proximity sensor for audio. `ChatsModel.calls` drives it.
@MainActor
final class CallEffects {
    static let shared = CallEffects()
    /// Mycel is ringing an incoming call itself, so its alert stays silent.
    private(set) var ringing = false
    private var calls: [PhoneCall] = []
    private var ringtone: AVAudioPlayer?
    private var ringback: AVAudioPlayer?
    private var announced = Set<String>()
    #if os(macOS)
    private var attention: Int?
    #endif
    /// iPhone: CallKit has handed the call its audio session, so tones can play.
    var callAudioActive = false {
        didSet { if callAudioActive != oldValue { apply() } }
    }

    private init() {
        #if os(macOS)
        for name in [NSApplication.didBecomeActiveNotification, NSApplication.didResignActiveNotification] {
            NotificationCenter.default.addObserver(forName: name, object: nil, queue: .main) { _ in
                Task { @MainActor in CallEffects.shared.apply() }
            }
        }
        #endif
    }

    func update(_ calls: [PhoneCall]) {
        self.calls = calls
        apply()
    }

    private func apply() {
        let incoming = calls.first { $0.incoming }
        let outgoingRinging = calls.contains { $0.direction == "outgoing" && $0.state == "ringing" }
        #if os(macOS)
        // Ring in front, and in the background unless the person turned that off; stay
        // quiet while a Focus is on.
        let allowed = (NSApp.isActive || AlertDetail.ringsInBackground) && !SystemFocus.isFocused
        setRinging(incoming != nil && allowed)
        if let incoming {
            if announced.insert(incoming.id).inserted {
                if attention == nil, !NSApp.isActive { attention = NSApp.requestUserAttention(.criticalRequest) }
                AccessibilityNotification.Announcement("Incoming call from \(incoming.name)").post()
            }
        } else if let request = attention {
            NSApp.cancelUserAttentionRequest(request)
            attention = nil
        }
        setRingback(outgoingRinging)
        #else
        setRingback(outgoingRinging && callAudioActive)
        let video = calls.contains { $0.state == "active" && $0.isVideo }
        let live = calls.contains { $0.state == "active" || ($0.direction == "outgoing" && $0.state != "ended" && $0.state != "joinable") }
        UIApplication.shared.isIdleTimerDisabled = video
        CallAudioRoute.shared.callChanged(live: live, video: video)
        #endif
        announced.formIntersection(calls.filter(\.incoming).map(\.id))
    }

    private func setRinging(_ on: Bool) {
        guard on != ringing else { return }
        ringing = on
        if on {
            ringtone = Self.player(Tones.ringtone, volume: 0.8)
            ringtone?.play()
        } else {
            ringtone?.stop()
            ringtone = nil
        }
    }

    private func setRingback(_ on: Bool) {
        guard on != (ringback != nil) else { return }
        if on {
            ringback = Self.player(Tones.ringback, volume: 0.5)
            ringback?.play()
        } else {
            ringback?.stop()
            ringback = nil
        }
    }

    private static func player(_ data: Data, volume: Float) -> AVAudioPlayer? {
        guard let player = try? AVAudioPlayer(data: data, fileTypeHint: AVFileType.wav.rawValue) else { return nil }
        player.numberOfLoops = -1
        player.volume = volume
        player.prepareToPlay()
        return player
    }
}

/// Mycel's call sounds, made on the device so no audio files ship: a soft two-note pulse
/// for an incoming call, and a gentle tone with long gaps while their device rings.
enum Tones {
    static let ringtone: Data = wav(seconds: 2.6) { t in
        // Two chimes, G5 then C6, played twice, then a rest.
        var sample = 0.0
        for (start, frequency) in [(0.0, 783.99), (0.16, 1046.5), (0.7, 783.99), (0.86, 1046.5)] where t >= start {
            let local = t - start
            let envelope = min(1, local / 0.008) * exp(-local * 5.5)
            sample += envelope * (sin(2 * .pi * frequency * local) + 0.18 * sin(4 * .pi * frequency * local))
        }
        return sample * 0.32
    }

    static let ringback: Data = wav(seconds: 4) { t in
        guard t < 1.2 else { return 0 }
        let fade = min(1, t / 0.06, (1.2 - t) / 0.06)
        return fade * 0.22 * (sin(2 * .pi * 440 * t) + 0.35 * sin(2 * .pi * 659.25 * t))
    }

    /// 16-bit mono PCM WAV.
    static func wav(seconds: Double, rate: Int = 44_100, _ sample: (Double) -> Double) -> Data {
        let count = Int(seconds * Double(rate))
        var pcm = Data(capacity: count * 2)
        for index in 0..<count {
            let value = max(-1, min(1, sample(Double(index) / Double(rate))))
            withUnsafeBytes(of: Int16(value * Double(Int16.max)).littleEndian) { pcm.append(contentsOf: $0) }
        }
        var header = Data()
        func append<T: FixedWidthInteger>(_ value: T) { withUnsafeBytes(of: value.littleEndian) { header.append(contentsOf: $0) } }
        header.append(contentsOf: Array("RIFF".utf8)); append(UInt32(36 + pcm.count))
        header.append(contentsOf: Array("WAVEfmt ".utf8)); append(UInt32(16)); append(UInt16(1)); append(UInt16(1))
        append(UInt32(rate)); append(UInt32(rate * 2)); append(UInt16(2)); append(UInt16(16))
        header.append(contentsOf: Array("data".utf8)); append(UInt32(pcm.count))
        return header + pcm
    }
}

#if os(macOS)
/// Whether a Focus is on, when the person lets Mycel know (asked with the alerts prompt).
enum SystemFocus {
    static var isFocused: Bool {
        INFocusStatusCenter.default.authorizationStatus == .authorized
            && INFocusStatusCenter.default.focusStatus.isFocused == true
    }

    static func requestAccess() async {
        guard INFocusStatusCenter.default.authorizationStatus == .notDetermined else { return }
        _ = await withCheckedContinuation { (done: CheckedContinuation<INFocusStatusAuthorizationStatus, Never>) in
            INFocusStatusCenter.default.requestAuthorization { done.resume(returning: $0) }
        }
    }
}
#endif
