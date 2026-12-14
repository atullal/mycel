import AVFoundation
import MediaPlayer
import SwiftUI

/// The one voice-message player (gap audit H5). One message plays at a time, playback
/// survives the bubble scrolling away, and when a message ends the next unplayed one in
/// the chat starts. It pauses when headphones are unplugged or a call or another app
/// interrupts, hands the audio back to other apps when it stops, and shows in Now
/// Playing, so the Lock Screen, Control Center and AirPods can pause it.
///
/// A voice bubble reads `isCurrent(id)`, `playing`, `progress`, `position` and `duration`,
/// and calls `play(id:url:)`, `pause()`, `seek(to:)` and `rate`. A chat sets `nextNote`
/// so playback can move on to the following message.
@MainActor
final class VoiceNotePlayer: NSObject, ObservableObject, AVAudioPlayerDelegate {
    static let shared = VoiceNotePlayer()

    /// One voice message: its id (the message or attachment id), the local file, and who sent it.
    struct Note: Equatable {
        let id: String
        let url: URL
        var sender: String = ""
    }

    /// The message loaded in the player, playing or paused.
    @Published private(set) var current: Note?
    @Published private(set) var playing = false
    /// Seconds into the current message.
    @Published private(set) var position: TimeInterval = 0
    /// Length of the current message in seconds.
    @Published private(set) var duration: TimeInterval = 0
    /// Playback speed: 1, 1.5 or 2.
    @Published var rate: Float = 1 {
        didSet {
            player?.rate = rate
            publishNowPlaying()
        }
    }
    /// The message to play after `id` ends, or nil to stop. Already played messages are skipped.
    var nextNote: ((String) -> Note?)?

    /// 0…1 through the current message.
    var progress: Double { duration > 0 ? min(1, position / duration) : 0 }

    private var player: AVAudioPlayer?
    private var ticker: Task<Void, Never>?
    private var played = Set<String>()
    private var lengths: [URL: TimeInterval] = [:]
    private var remoteReady = false

    override private init() {
        super.init()
        #if os(iOS)
        let center = NotificationCenter.default
        center.addObserver(forName: AVAudioSession.interruptionNotification, object: nil, queue: .main) { note in
            let began = (note.userInfo?[AVAudioSessionInterruptionTypeKey] as? UInt) == AVAudioSession.InterruptionType.began.rawValue
            Task { @MainActor in if began { VoiceNotePlayer.shared.pause() } }
        }
        center.addObserver(forName: AVAudioSession.routeChangeNotification, object: nil, queue: .main) { note in
            let reason = (note.userInfo?[AVAudioSessionRouteChangeReasonKey] as? UInt) == AVAudioSession.RouteChangeReason.oldDeviceUnavailable.rawValue
            // Headphones came out: stop before the message plays aloud.
            Task { @MainActor in if reason { VoiceNotePlayer.shared.pause() } }
        }
        #endif
    }

    func isCurrent(_ id: String) -> Bool { current?.id == id }
    func isPlaying(_ id: String) -> Bool { playing && current?.id == id }

    /// The length of a message that isn't playing, read once per file.
    func length(of url: URL) -> TimeInterval {
        if let known = lengths[url] { return known }
        let measured = (try? AVAudioPlayer(contentsOf: url))?.duration ?? 0
        lengths[url] = measured
        return measured
    }

    /// Plays `id`, resuming where it was paused if it's already loaded.
    func play(id: String, url: URL, sender: String = "") {
        play(Note(id: id, url: url, sender: sender))
    }

    func play(_ note: Note) {
        do {
            if current?.id != note.id || player?.url != note.url {
                stopPlayer()
                let next = try AVAudioPlayer(contentsOf: note.url)
                next.delegate = self
                next.enableRate = true
                next.rate = rate
                next.prepareToPlay()
                player = next
                current = note
                duration = next.duration
                position = 0
                lengths[note.url] = next.duration
            }
            try activateSession()
            player?.play()
            playing = true
            startTicker()
            setUpRemoteCommands()
            publishNowPlaying()
        } catch {
            playing = false
            ChatsModel.shared.error = "This voice message couldn’t be played."
        }
    }

    /// Plays or pauses `id`.
    func toggle(id: String, url: URL, sender: String = "") {
        if isPlaying(id) { pause() } else { play(id: id, url: url, sender: sender) }
    }

    func pause() {
        guard playing else { return }
        player?.pause()
        playing = false
        ticker?.cancel()
        position = player?.currentTime ?? position
        publishNowPlaying()
        deactivateSession()
    }

    /// Moves the current message to `fraction` (0…1) of its length.
    func seek(to fraction: Double) {
        guard let player else { return }
        player.currentTime = max(0, min(1, fraction)) * player.duration
        position = player.currentTime
        publishNowPlaying()
    }

    /// Unloads the player, e.g. when the chat closes or the message is deleted.
    func stop() {
        stopPlayer()
        current = nil
        position = 0
        duration = 0
        MPNowPlayingInfoCenter.default().nowPlayingInfo = nil
        #if os(macOS)
        MPNowPlayingInfoCenter.default().playbackState = .stopped
        #endif
        deactivateSession()
    }

    private func stopPlayer() {
        player?.stop()
        player = nil
        playing = false
        ticker?.cancel()
    }

    private func startTicker() {
        ticker?.cancel()
        ticker = Task { [weak self] in
            while !Task.isCancelled {
                guard let self, let player = self.player else { return }
                self.position = player.currentTime
                try? await Task.sleep(nanoseconds: 100_000_000)
            }
        }
    }

    nonisolated func audioPlayerDidFinishPlaying(_ player: AVAudioPlayer, successfully flag: Bool) {
        Task { @MainActor in self.finished() }
    }

    private func finished() {
        guard let done = current else { return }
        played.insert(done.id)
        var candidate = nextNote?(done.id)
        while let note = candidate, played.contains(note.id) { candidate = nextNote?(note.id) }
        if let next = candidate {
            play(next)
        } else {
            stop()
        }
    }

    // MARK: Audio session

    private var inCall: Bool { ChatsModel.shared.calls.contains { $0.state != "ended" && $0.state != "joinable" } }

    private func activateSession() throws {
        #if os(iOS)
        // During a call the call owns the session; play within it.
        guard !inCall else { return }
        let session = AVAudioSession.sharedInstance()
        try session.setCategory(.playback, mode: .spokenAudio)
        try session.setActive(true)
        #endif
    }

    private func deactivateSession() {
        #if os(iOS)
        guard !inCall else { return }
        // Let Music or a podcast carry on where it was.
        try? AVAudioSession.sharedInstance().setActive(false, options: .notifyOthersOnDeactivation)
        #endif
    }

    // MARK: Now Playing

    private func publishNowPlaying() {
        guard let current else { return }
        var info: [String: Any] = [
            MPMediaItemPropertyTitle: "Voice message",
            MPMediaItemPropertyPlaybackDuration: duration,
            MPNowPlayingInfoPropertyElapsedPlaybackTime: player?.currentTime ?? position,
            MPNowPlayingInfoPropertyPlaybackRate: playing ? Double(rate) : 0,
            MPNowPlayingInfoPropertyDefaultPlaybackRate: 1.0,
            MPNowPlayingInfoPropertyMediaType: MPNowPlayingInfoMediaType.audio.rawValue,
        ]
        if !current.sender.isEmpty { info[MPMediaItemPropertyArtist] = current.sender }
        MPNowPlayingInfoCenter.default().nowPlayingInfo = info
        #if os(macOS)
        MPNowPlayingInfoCenter.default().playbackState = playing ? .playing : .paused
        #endif
    }

    private func setUpRemoteCommands() {
        guard !remoteReady else { return }
        remoteReady = true
        let commands = MPRemoteCommandCenter.shared()
        commands.playCommand.addTarget { _ in
            Task { @MainActor in
                let player = VoiceNotePlayer.shared
                if let note = player.current { player.play(note) }
            }
            return .success
        }
        commands.pauseCommand.addTarget { _ in
            Task { @MainActor in VoiceNotePlayer.shared.pause() }
            return .success
        }
        commands.togglePlayPauseCommand.addTarget { _ in
            Task { @MainActor in
                let player = VoiceNotePlayer.shared
                if player.playing { player.pause() } else if let note = player.current { player.play(note) }
            }
            return .success
        }
        commands.changePlaybackPositionCommand.addTarget { event in
            guard let event = event as? MPChangePlaybackPositionCommandEvent else { return .commandFailed }
            let time = event.positionTime
            Task { @MainActor in
                let player = VoiceNotePlayer.shared
                if player.duration > 0 { player.seek(to: time / player.duration) }
            }
            return .success
        }
    }
}
