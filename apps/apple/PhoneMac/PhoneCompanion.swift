#if os(iOS)
import Foundation
import WatchConnectivity

final class PhoneCompanion: NSObject, WCSessionDelegate {
    static let shared = PhoneCompanion()
    private var engine: Engine?
    private var snapshot: Data?
    private var profile: String?

    @MainActor func start(engine: Engine) {
        guard WCSession.isSupported() else { return }
        self.engine = engine
        profile = nil
        snapshot = nil
        WCSession.default.delegate = self
        WCSession.default.activate()
        Task { @MainActor in
            guard let active: Profile = try? await engine.call("get_profile") else { return }
            self.profile = active.id
            self.sendSnapshot()
        }
    }

    @MainActor func publish(_ chats: [Chat]) {
        let rows = chats.filter { !$0.request }.prefix(18).map(WatchChat.init)
        guard let data = try? JSONEncoder().encode(rows) else { return }
        snapshot = data
        sendSnapshot()
    }

    @MainActor private func sendSnapshot() {
        let session = WCSession.default
        guard let snapshot, let profile, session.activationState == .activated, session.isWatchAppInstalled,
              session.applicationContext["profile"] as? String != profile || session.applicationContext["chats"] as? Data != snapshot else { return }
        try? session.updateApplicationContext(["chats": snapshot, "profile": profile])
    }

    func session(_ session: WCSession, activationDidCompleteWith state: WCSessionActivationState, error: Error?) {
        Task { @MainActor in self.sendSnapshot() }
    }
    func sessionWatchStateDidChange(_ session: WCSession) { Task { @MainActor in self.sendSnapshot() } }
    func sessionDidBecomeInactive(_ session: WCSession) {}
    func sessionDidDeactivate(_ session: WCSession) { session.activate() }

    @MainActor private func process(_ message: [String: Any]) async -> [String: Any] {
        let action = message["action"] as? String
        var answer: [String: Any] = [:]
        if action == "send" {
            guard let token = message["requestId"] as? String, UUID(uuidString: token) != nil,
                  let account = message["expectedProfile"] as? String else {
                return ["error": "Open the updated Mycel app on your Watch."]
            }
            answer = ["action": "ack", "requestId": token, "expectedProfile": account]
        }
        do {
            guard let engine else { return answer.merging(["waiting": true]) { value, _ in value } }
            if action == "recent" {
                let account: Profile = try await engine.call("get_profile")
                let chats: [Chat] = try await engine.call("list_conversations")
                let rows = chats.filter { !$0.request }.prefix(18).map(WatchChat.init)
                return ["rows": try JSONEncoder().encode(rows), "profile": account.id]
            }
            guard let id = message["id"] as? String, id.utf8.count == 64 else { throw MycelError("Unknown chat.") }
            switch action {
            case "messages":
                let account: Profile = try await engine.call("get_profile")
                guard message["expectedProfile"] as? String == account.id else { throw MycelError("Your iPhone profile changed.") }
                let chat: Chat = try await engine.call("get_conversation", ["id": id])
                guard !chat.request else { throw MycelError("Review this chat on your iPhone.") }
                let rows: [AuthoredMessage] = try await engine.call("list_messages", ["id": id, "limit": 10])
                if chat.unread > 0 { try? await engine.markRead(id) }
                let lines = rows.map { WatchLine($0.message, author: $0.author, showsDelivery: !chat.isSelfChat && $0.message.linkedCopy != true) }
                return ["rows": try JSONEncoder().encode(lines), "profile": account.id]
            case "send":
                struct Receipt: Decodable { let messageId: String }
                guard let body = message["body"] as? String, let token = message["requestId"] as? String,
                      let account = message["expectedProfile"] as? String else { throw MycelError("Invalid reply.") }
                let receipt: Receipt = try await engine.call("send_text_once", ["id": id, "body": body,
                                                          "requestId": token, "expectedProfile": account])
                answer["messageId"] = receipt.messageId
            default: throw MycelError("Unknown action.")
            }
        } catch { answer["error"] = error.localizedDescription }
        return answer
    }

    func session(_ session: WCSession, didReceiveMessage message: [String: Any],
                 replyHandler: @escaping ([String: Any]) -> Void) {
        Task { @MainActor in replyHandler(await process(message)) }
    }

    func session(_ session: WCSession, didReceiveUserInfo userInfo: [String: Any] = [:]) {
        // Reply or Mark as Read on an alert the Watch mirrored. The alert id resolves
        // through this profile's alert routes, so an alert from another profile does nothing.
        if userInfo["action"] as? String == "alert", let alert = userInfo["alert"] as? String,
           let kind = userInfo["kind"] as? String, kind == AlertCategory.reply || kind == AlertCategory.markRead {
            let text = userInfo["body"] as? String
            Task { @MainActor in try? await ChatsModel.shared.alerts.perform(kind, on: alert, text: text) }
            return
        }
        guard userInfo["action"] as? String == "send" else { return }
        Task { @MainActor in
            let result = await process(userInfo)
            if result["action"] as? String == "ack" { session.transferUserInfo(result) }
        }
    }
}
#endif
