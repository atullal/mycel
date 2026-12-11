#if os(iOS)
import UIKit
@preconcurrency import PushKit

struct VerifiedCallWake: Decodable {
    let call, conversation, peer, title: String
    let expiresAt: Double
    let video: Bool
    let duplicate: Bool?
}

@MainActor
final class VoIPDelivery: NSObject, @preconcurrency PKPushRegistryDelegate {
    static let shared = VoIPDelivery()
    private var registry: PKPushRegistry?
    private(set) var token: String?
    static var configured: Bool {
        (Bundle.main.object(forInfoDictionaryKey: "UIBackgroundModes") as? [String])?.contains("voip") == true
    }

    // Attach the delegate at launch so a system cold start can immediately deliver
    // an outstanding call. Device token registration starts only after local consent.
    func prepare() {
        guard Self.configured, registry == nil else { return }
        let source = PKPushRegistry(queue: .main)
        source.delegate = self
        registry = source
    }
    func enable() { prepare(); registry?.desiredPushTypes = [.voIP] }
    func disable() { registry?.desiredPushTypes = []; token = nil }

    func pushRegistry(_ registry: PKPushRegistry, didUpdate credentials: PKPushCredentials, for type: PKPushType) {
        guard type == .voIP else { return }
        let value = credentials.token.map { String(format: "%02x", $0) }.joined()
        token = value
        Task { await ChatsModel.shared.backgroundDelivery.registerVoIP(value) }
    }
    func pushRegistry(_ registry: PKPushRegistry, didInvalidatePushTokenFor type: PKPushType) {
        guard type == .voIP else { return }
        token = nil
        Task { await ChatsModel.shared.backgroundDelivery.invalidateVoIP() }
    }
    func pushRegistry(_ registry: PKPushRegistry, didReceiveIncomingPushWith payload: PKPushPayload,
                      for type: PKPushType, completion: @escaping () -> Void) {
        guard type == .voIP else { completion(); return }
        handle(payload, mustReport: true, completion: completion)
    }
    @available(iOS 26.4, *)
    func pushRegistry(_ registry: PKPushRegistry, didReceiveIncomingVoIPPushWith payload: PKPushPayload,
                      metadata: PKVoIPPushMetadata, withCompletionHandler completion: @escaping () -> Void) {
        handle(payload, mustReport: metadata.mustReport, completion: completion)
    }
    private func handle(_ payload: PKPushPayload, mustReport: Bool, completion: @escaping () -> Void) {
        let model = ChatsModel.shared
        let box = payload.dictionaryPayload["mycel_call"] as? String
        model.systemCalls.receivePush(mustReport: mustReport, completion: completion) {
            guard let box, !box.isEmpty, box.utf8.count <= 4096 else { throw MycelError("Invalid call invitation.") }
            try await model.backgroundDelivery.prepare(model)
            guard model.backgroundDelivery.enabled && model.backgroundDelivery.callsEnabled else { throw MycelError("Incoming call delivery is off.") }
            let invitation: VerifiedCallWake = try await model.engine.call("wake_open_call", ["box": box])
            model.startObserving()
            return invitation
        }
    }
}
#endif
