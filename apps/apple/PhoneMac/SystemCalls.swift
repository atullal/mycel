#if os(iOS)
import AVFAudio
@preconcurrency import CallKit
import Foundation
import UIKit

@MainActor
final class SystemCalls: NSObject, @preconcurrency CXProviderDelegate {
    private let controller = CXCallController()
    private let provider: CXProvider
    private weak var model: ChatsModel?
    private var ids: [String: UUID] = [:]
    private var placing: [UUID: (Chat, Bool)] = [:]
    private var connected = Set<UUID>()
    private var reporting = Set<String>()
    private var audioActive = false
    @MainActor private final class PushAttempt {
        var reported = false
        var ended = false
        var declined = false
        var hint: VerifiedCallWake?
    }
    private var pushes: [UUID: PushAttempt] = [:]
    private var dismissed: [String: Date] = [:]

    init(model: ChatsModel) {
        self.model = model
        let configuration = CXProviderConfiguration()
        configuration.supportsVideo = true
        configuration.maximumCallGroups = 1
        configuration.maximumCallsPerCallGroup = 1
        configuration.includesCallsInRecents = false
        configuration.supportedHandleTypes = [.generic]
        configuration.iconTemplateImageData = Self.markTemplate()
        provider = CXProvider(configuration: configuration)
        super.init()
        provider.setDelegate(self, queue: .main)
    }

    func start(_ chat: Chat, video: Bool) {
        let uuid = UUID()
        placing[uuid] = (chat, video)
        let action = CXStartCallAction(call: uuid, handle: CXHandle(type: .generic, value: Self.callerName(chat.title, generic: "Mycel call")))
        action.isVideo = video
        Task {
            do { try await controller.request(CXTransaction(action: action)) }
            catch { placing.removeValue(forKey: uuid); model?.error = error.localizedDescription }
        }
    }

    func observe(_ call: PhoneCall) {
        dismissed = dismissed.filter { $0.value > Date() }
        if call.incoming, dismissed[call.id] != nil {
            Task { try? await model?.applyControl("decline_call", id: call.id) }
            return
        }
        if let uuid = ids[call.id], let attempt = pushes[uuid], let hint = attempt.hint {
            guard call.conversation == hint.conversation && call.peer == hint.peer && call.direction == "incoming" else {
                endPush(uuid, attempt)
                return
            }
            pushes.removeValue(forKey: uuid)
        }
        if call.state == "ended" || call.state == "joinable" {
            reporting.remove(call.id)
            if let uuid = ids.removeValue(forKey: call.id) {
                let reason: CXCallEndedReason
                switch call.endReason {
                case "missed", "noAnswer": reason = .unanswered
                case "failed", "connectionLost", "micDenied": reason = .failed
                default: reason = .remoteEnded
                }
                provider.reportCall(with: uuid, endedAt: Date(), reason: reason)
                connected.remove(uuid)
                if ids.isEmpty && placing.isEmpty { mycel_apple_system_audio(0) }
            }
            return
        }
        if let uuid = ids[call.id] {
            if call.direction == "outgoing", call.state == "active", connected.insert(uuid).inserted {
                provider.reportOutgoingCall(with: uuid, connectedAt: Date())
            }
            return
        }
        guard call.incoming, !pushes.values.contains(where: { !$0.ended && $0.hint == nil }),
              reporting.insert(call.id).inserted else { return }
        let uuid = UUID()
        ids[call.id] = uuid
        let update = incomingUpdate(video: call.video.remoteCamera, name: call.name)
        provider.reportNewIncomingCall(with: uuid, update: update) { [weak self] error in
            Task { @MainActor in
                guard let self else { return }
                if error != nil, self.ids[call.id] == uuid { self.ids.removeValue(forKey: call.id) }
            }
        }
    }

    /// The caller as CallKit shows it on the Lock Screen, Watch, CarPlay and AirPods: their
    /// name once the call is verified on this device, or "Incoming call" before that and
    /// whenever Show in alerts is Nothing (SCREENS.md §7.1).
    private func incomingUpdate(video: Bool, name: String? = nil) -> CXCallUpdate {
        let update = CXCallUpdate()
        let caller = Self.callerName(name, generic: "Incoming call")
        update.remoteHandle = CXHandle(type: .generic, value: caller)
        update.localizedCallerName = caller
        update.hasVideo = video
        update.supportsHolding = false
        update.supportsGrouping = false
        update.supportsUngrouping = false
        update.supportsDTMF = false
        return update
    }

    func receivePush(mustReport: Bool, completion: @escaping () -> Void,
                     verify: @escaping @MainActor () async throws -> VerifiedCallWake) {
        guard mustReport else {
            Task { _ = try? await verify(); completion() }
            return
        }
        let uuid = UUID()
        let attempt = PushAttempt()
        pushes[uuid] = attempt
        // Submit to CallKit directly in PushKit's callback. Cold-starting the
        // profile and checking sender/membership happen concurrently. No push
        // content supplies caller details or authorizes accepting media.
        provider.reportNewIncomingCall(with: uuid, update: incomingUpdate(video: false)) { [weak self] error in
            Task { @MainActor in
                defer { completion() }
                guard let self else { return }
                if error != nil {
                    attempt.ended = true
                    self.pushes.removeValue(forKey: uuid)
                    if let id = attempt.hint?.call, self.ids[id] == uuid { self.ids.removeValue(forKey: id) }
                } else {
                    attempt.reported = true
                    if attempt.ended { self.provider.reportCall(with: uuid, endedAt: Date(), reason: .failed) }
                }
            }
        }
        Task {
            do {
                let hint = try await verify()
                let until = Date(timeIntervalSince1970: hint.expiresAt / 1000)
                guard until > Date() else { throw MycelError("Expired call invitation.") }
                if attempt.declined { dismissed[hint.call] = until }
                guard !attempt.ended else { return }
                guard hint.duplicate != true, ids[hint.call] == nil else { endPush(uuid, attempt); return }
                attempt.hint = hint
                ids[hint.call] = uuid
                provider.reportCall(with: uuid, updated: incomingUpdate(video: hint.video, name: hint.title))
                if let call = model?.calls.first(where: { $0.id == hint.call }) { observe(call) }
                let seconds = min(45, max(0, until.timeIntervalSinceNow))
                try await Task.sleep(nanoseconds: UInt64(seconds * 1_000_000_000))
                if pushes[uuid] === attempt { endPush(uuid, attempt) }
            } catch { endPush(uuid, attempt) }
        }
        Task {
            try? await Task.sleep(nanoseconds: 5_000_000_000)
            if pushes[uuid] === attempt && attempt.hint == nil { endPush(uuid, attempt) }
        }
    }

    private func endPush(_ uuid: UUID, _ attempt: PushAttempt) {
        guard !attempt.ended else { return }
        attempt.ended = true
        pushes.removeValue(forKey: uuid)
        if let id = attempt.hint?.call, ids[id] == uuid { ids.removeValue(forKey: id) }
        if attempt.reported { provider.reportCall(with: uuid, endedAt: Date(), reason: .failed) }
        if let calls = model?.calls { for call in calls where call.incoming { observe(call) } }
    }

    func send(_ command: String, id: String, muted: Bool?) -> Bool {
        guard let uuid = ids[id] else { return false }
        let action: CXAction
        switch command {
        case "accept_call": action = CXAnswerCallAction(call: uuid)
        case "end_call", "decline_call": action = CXEndCallAction(call: uuid)
        case "set_muted": action = CXSetMutedCallAction(call: uuid, muted: muted ?? false)
        default: return false
        }
        Task {
            do { try await controller.request(CXTransaction(action: action)) }
            catch { model?.error = error.localizedDescription }
        }
        return true
    }

    func providerDidReset(_ provider: CXProvider) {
        let calls = Array(ids.keys)
        ids.removeAll(); connected.removeAll(); placing.removeAll(); reporting.removeAll()
        for attempt in pushes.values { attempt.ended = true }
        pushes.removeAll()
        audioActive = false
        mycel_apple_system_audio(0)
        CallEffects.shared.callAudioActive = false
        Task {
            for call in calls { try? await model?.applyControl("end_call", id: call) }
        }
    }

    func provider(_ provider: CXProvider, perform action: CXStartCallAction) {
        guard let (chat, video) = placing.removeValue(forKey: action.callUUID), let model else { action.fail(); return }
        Task {
            do {
                try configureAudio(video: video)
                let call: PhoneCall = try await model.engine.call("start_call", ["conversation": chat.id, "video": video])
                ids[call.id] = action.callUUID
                provider.reportOutgoingCall(with: action.callUUID, startedConnectingAt: Date())
                let named = CXCallUpdate()
                named.localizedCallerName = Self.callerName(chat.title, generic: "Mycel call")
                named.hasVideo = video
                provider.reportCall(with: action.callUUID, updated: named)
                model.upsert(call)
                action.fulfill()
            } catch {
                if ids.isEmpty && placing.isEmpty { mycel_apple_system_audio(0) }
                model.error = error.localizedDescription
                action.fail()
            }
        }
    }
    func provider(_ provider: CXProvider, perform action: CXAnswerCallAction) {
        if let attempt = pushes[action.callUUID] {
            Task {
                let deadline = min(action.timeoutDate.addingTimeInterval(-0.3), Date().addingTimeInterval(6))
                while pushes[action.callUUID] === attempt && !attempt.ended && Date() < deadline {
                    try? await Task.sleep(nanoseconds: 100_000_000)
                }
                guard !attempt.ended, pushes[action.callUUID] == nil, ids.values.contains(action.callUUID) else {
                    endPush(action.callUUID, attempt); action.fail(); return
                }
                answer(action)
            }
        } else { answer(action) }
    }
    private func answer(_ action: CXAnswerCallAction) {
        let id = ids.first { $0.value == action.callUUID }?.key
        let video = model?.calls.first { $0.id == id }?.video.remoteCamera ?? false
        do { try configureAudio(video: video) } catch { action.fail(); model?.error = error.localizedDescription; return }
        perform(action, command: "accept_call")
    }
    func provider(_ provider: CXProvider, perform action: CXEndCallAction) {
        if let attempt = pushes[action.callUUID] {
            attempt.declined = true
            if let hint = attempt.hint { dismissed[hint.call] = Date(timeIntervalSince1970: hint.expiresAt / 1000) }
            endPush(action.callUUID, attempt); action.fulfill(); return
        }
        let id = ids.first { $0.value == action.callUUID }?.key
        let ringing = model?.calls.first { $0.id == id }?.incoming == true
        perform(action, command: ringing ? "decline_call" : "end_call")
    }
    func provider(_ provider: CXProvider, perform action: CXSetMutedCallAction) { perform(action, command: "set_muted", muted: action.isMuted) }

    func provider(_ provider: CXProvider, didActivate audioSession: AVAudioSession) {
        audioActive = true
        mycel_apple_system_audio(2)
        CallEffects.shared.callAudioActive = true
    }
    func provider(_ provider: CXProvider, didDeactivate audioSession: AVAudioSession) {
        audioActive = false
        mycel_apple_system_audio(ids.isEmpty && placing.isEmpty ? 0 : 1)
        CallEffects.shared.callAudioActive = false
    }

    /// Audio calls start on the earpiece, video calls on the speaker (SCREENS.md §7.2).
    private func configureAudio(video: Bool) throws {
        try AVAudioSession.sharedInstance().setCategory(.playAndRecord, mode: video ? .videoChat : .voiceChat,
                                                        options: video ? [.allowBluetoothHFP, .defaultToSpeaker] : [.allowBluetoothHFP])
        mycel_apple_system_audio(audioActive ? 2 : 1)
    }

    private static func callerName(_ name: String?, generic: String) -> String {
        guard AlertDetail.current.showsNames, let name, !name.isEmpty else { return generic }
        return name
    }

    /// CallKit's in-call button for Mycel: the mark as a template, so the system tints it.
    private static func markTemplate() -> Data? {
        guard let mark = UIImage(named: "MycelMark") else { return nil }
        let size = CGSize(width: 40, height: 40)
        let format = UIGraphicsImageRendererFormat()
        format.scale = 3
        let image = UIGraphicsImageRenderer(size: size, format: format).image { context in
            mark.draw(in: CGRect(origin: .zero, size: size))
            UIColor.white.setFill()
            context.fill(CGRect(origin: .zero, size: size), blendMode: .sourceIn)
        }
        return image.pngData()
    }
    private func perform(_ action: CXCallAction, command: String, muted: Bool? = nil) {
        guard let id = ids.first(where: { $0.value == action.callUUID })?.key, let model else { action.fail(); return }
        Task {
            do { try await model.applyControl(command, id: id, muted: muted); action.fulfill() }
            catch { model.error = error.localizedDescription; action.fail() }
        }
    }
}
#endif
