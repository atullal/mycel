import Foundation

struct PhoneCall: Decodable, Identifiable {
    let id: String
    let conversation: String
    let peer: String
    let peerName: String
    let title: String?
    let group: Bool
    let direction: String
    let state: String
    let endReason: String?
    let error: String?
    struct Video: Decodable { let camera: String; let remoteCamera: Bool; let paused: Bool; let error: String? }
    struct Participant: Decodable {
        struct Camera: Decodable { let remoteCamera: Bool }
        let id: String
        let name: String
        let video: Camera
    }
    let video: Video
    let participants: [Participant]
    let muted: Bool
    let durationMs: Int
    var incoming: Bool { state == "ringing" && direction == "incoming" }
    var name: String { group ? (title ?? "Group call") : peerName }
}

struct DeviceAlert: Decodable {
    let kind: String
    let thread: String
    let key: String
    let target: String
    let foreground: Bool
}

struct DeviceEventBatch: Decodable {
    let cursor: UInt64
    let reset: Bool
    let events: [Entry]
    struct Entry: Decodable {
        let type: String
        let conversation: String?
        let peer: String?
        let call: PhoneCall?
        let alert: DeviceAlert?
        let thread: String?
        let key: String?
        let id: String?
        let done: UInt64?
        let total: UInt64?
    }
}
