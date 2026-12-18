import Foundation
#if os(macOS)
import Security
#endif

private struct Response<Value: Decodable>: Decodable {
    let value: Value?
    let error: String?
}

// A slow transfer or a microphone prompt must not block event or call controls.
// Detached reads retain the owner until the thread-safe Rust call returns.
private final class NodeHandle: @unchecked Sendable {
    // A weak reference to this handle clears as deinit starts. The token
    // stays alive until mycel_native_close has finished shutting down.
    final class Lifetime: Sendable {}
    let lifetime = Lifetime()
    let pointer: OpaquePointer
    init(_ pointer: OpaquePointer) { self.pointer = pointer }
    func call(_ command: String, _ input: String) -> UnsafeMutablePointer<CChar>? {
        // Detached calls must keep the owner alive throughout the native call,
        // even when a concurrent restart drops the actor's reference.
        withExtendedLifetime(self) { mycel_native_call(pointer, command, input) }
    }
    deinit { withExtendedLifetime(lifetime) { mycel_native_close(pointer) } }
}
actor Engine {
    private var node: NodeHandle?
    private var restarting = false
    private weak var closing: NodeHandle.Lifetime?
    private var hasOpened = false
    private let wakeQueue = DispatchQueue(label: "mycel.wake-enrollment")
    private var activeDirectory: URL?
    /// Set once Erase this device starts. Nothing may open a profile again in this process.
    private var erased = false

    func profileLocation() async throws -> URL {
        if let activeDirectory { return activeDirectory }
        let path: String = try await call("native_profile_path")
        let location = URL(fileURLWithPath: path, isDirectory: true)
        activeDirectory = location
        return location
    }

    nonisolated static func profileDirectory() throws -> URL {
        let support = try FileManager.default.url(for: .applicationSupportDirectory, in: .userDomainMask,
                                                  appropriateFor: nil, create: true)
        var directory = support.appendingPathComponent("MycelNative", isDirectory: true)
        #if DEBUG
        if let path = ProcessInfo.processInfo.environment["MYCEL_DATA_DIR"] {
            directory = path.hasPrefix("/") ? URL(fileURLWithPath: path) : support.appendingPathComponent(path, isDirectory: true)
        }
        if let testID = ProcessInfo.processInfo.environment["MYCEL_TEST_PROFILE"], UUID(uuidString: testID) != nil {
            directory = FileManager.default.temporaryDirectory.appendingPathComponent(testID)
        }
        #endif
        return directory
    }

    /// Fresh installs must not start discovery via a shortcut, incoming link,
    /// Watch request or background callback before the network choice is made.
    /// Older profiles may have no saved network mode at all.
    nonisolated let needsInitialChoice: Bool = {
        #if DEBUG
        let env = ProcessInfo.processInfo.environment
        if env["MYCEL_NET"] == "local" { return false }
        // UI fixtures need the mesh transport to open without any IP sockets.
        // Leave first-run and network-choice tests on the normal path.
        if let id = env["MYCEL_TEST_PROFILE"], UUID(uuidString: id) != nil,
           env["MYCEL_NET"] == "lan", env["MYCEL_IP"] == "0", env["MYCEL_LINKS"] == "none" {
            return false
        }
        #endif
        guard let directory = try? Engine.profileDirectory() else { return true }
        return !["network-mode", "mycel.redb", "active-recovered-profile"].contains {
            FileManager.default.fileExists(atPath: directory.appendingPathComponent($0).path)
        }
    }()

    func begin(_ mode: ConnectionMode) throws {
        _ = try open(mode: mode)
    }

    private func open(mode: ConnectionMode? = nil) throws -> NodeHandle {
        if erased { throw MycelError(String(localized: "Mycel was erased on this device.")) }
        if let node { return node }
        guard !needsInitialChoice || mode != nil || hasOpened else {
            throw MycelError(String(localized: "Open Mycel and choose a network first."))
        }
        if restarting || closing != nil { throw MycelError("Mycel is restarting.") }
        #if os(macOS)
        if Bundle.main.object(forInfoDictionaryKey: "MycelMacKeychain") as? String == "YES" {
            guard let task = SecTaskCreateFromSelf(nil),
                  let groups = SecTaskCopyValueForEntitlement(task, "keychain-access-groups" as CFString, nil) as? [String],
                  let group = Bundle.main.object(forInfoDictionaryKey: "MycelKeychainGroup") as? String,
                  !group.isEmpty, groups.contains(group) else {
                throw MycelError("This build needs its signed Mycel Keychain access group to open your identity.")
            }
            mycel_native_enable_mac_keychain()
        }
        #endif
        var directory = try Self.profileDirectory()
        try FileManager.default.createDirectory(at: directory, withIntermediateDirectories: true)
        #if os(iOS)
        var attributes = URLResourceValues()
        attributes.isExcludedFromBackup = true
        try directory.setResourceValues(attributes)
        #endif
        var pointer: OpaquePointer?
        let response: UnsafeMutablePointer<CChar>?
        if let mode {
            response = mycel_native_open_with_mode(directory.path, mode.rawValue, &pointer)
        } else {
            response = mycel_native_open(directory.path, &pointer)
        }
        let _: Bool = try Self.decode(response, as: Bool.self)
        guard let pointer else { throw MycelError("Mycel couldn't open your chats.") }
        let handle = NodeHandle(pointer)
        node = handle
        hasOpened = true
        return handle
    }

    /// Erase this device (SCREENS.md §6): every profile, restored ones included, their
    /// device identities and Mycel's own files. Wake registrations are withdrawn first,
    /// while the node can still reach the broker. An unreachable broker never stops an
    /// offline erase: its registration lapses without renewals. Afterwards nothing can
    /// open a profile in this process, so a stray background task can't start a new one.
    func eraseDevice() async throws {
        if node != nil {
            try? await wakeAction("wake_voip_disable", [:])
            try? await wakeAction("wake_disable", [:])
        }
        erased = true
        if let node { closing = node.lifetime }
        node = nil
        activeDirectory = nil
        for _ in 0..<150 {
            if closing == nil { break }
            try await Task.sleep(nanoseconds: 100_000_000)
        }
        guard closing == nil else {
            throw MycelError(String(localized: "Mycel couldn’t stop to erase this device. Close Mycel and try again."))
        }
        let path = try Self.profileDirectory().path
        let _: Bool = try await Task.detached(priority: .userInitiated) {
            try Self.decode(mycel_native_erase_device(path), as: Bool.self)
        }.value
    }

    /// Stops Mycel's connections and starts them again from the saved settings, inside the
    /// running app (SCREENS.md §6, Restart Mycel on iPhone). Waits for the old node to shut
    /// down (calls in flight keep it alive until they return) before opening a new one.
    func restart() async throws {
        guard !restarting else { return }
        try Task.checkCancellation()
        restarting = true
        defer { restarting = false }
        if let node { closing = node.lifetime }
        node = nil
        for _ in 0..<150 {
            if closing == nil { break }
            try await Task.sleep(nanoseconds: 100_000_000)
        }
        try Task.checkCancellation()
        guard closing == nil else { throw MycelError("Mycel couldn’t restart. Close it and open it again.") }
        restarting = false
        _ = try open()
    }

    func revision() throws -> UInt64 { mycel_native_revision(try open().pointer) }

    func call<T: Decodable>(_ command: String, _ args: [String: Any] = [:], as: T.Type = T.self) async throws -> T {
        let handle = try open()
        let data = try JSONSerialization.data(withJSONObject: args)
        let input = String(decoding: data, as: UTF8.self)
        switch command {
        case "send_message", "send_text_once", "fetch_attachment", "direct_share_offer", "direct_share_confirm", "direct_share_retry":
            // Something the person started: let it finish if they leave the app.
            let work = await BackgroundWork.begin("Mycel " + command)
            let result = await Task.detached(priority: .userInitiated) {
                Result { try Self.decode(handle.call(command, input), as: T.self) }
            }.value
            await work.end()
            let value = try result.get()
            if command == "send_message" || command == "send_text_once", let id = args["id"] as? String {
                Task { @MainActor in await CommunicationIntents.didSend(to: id) }
            }
            return value
        case "start_call", "accept_call", "preview_invite", "set_camera", "set_photo", "export_backup", "restore_backup", "import_legacy_profile", "link_confirm", "link_revoke", "link_retry", "set_default_keeper":
            return try await Task.detached(priority: .userInitiated) {
                try Self.decode(handle.call(command, input), as: T.self)
            }.value
        default:
            return try Self.decode(handle.call(command, input), as: T.self)
        }
    }

    nonisolated private static func decode<T: Decodable>(_ pointer: UnsafeMutablePointer<CChar>?, as: T.Type) throws -> T {
        guard let pointer else { throw MycelError("Mycel couldn't complete that action.") }
        defer { mycel_native_free(pointer) }
        let data = Data(bytes: pointer, count: strlen(pointer))
        let result = try JSONDecoder().decode(Response<T>.self, from: data)
        if let error = result.error { throw MycelError(error) }
        guard let value = result.value else { throw MycelError("Mycel returned an empty result.") }
        return value
    }

    func videoFrames(for call: String) throws -> [Data] {
        let handle = try open()
        var frames: [Data] = []
        for _ in 0..<20 {
            var size = 0
            guard let pointer = mycel_native_video_next(handle.pointer, call, &size) else { break }
            frames.append(Data(bytes: pointer, count: size))
            mycel_native_video_free(pointer, size)
        }
        return frames
    }

    func markRead(_ id: String) throws { try action("mark_read", ["id": id]) }
    func discardRequest(_ id: String, block: Bool = false) throws { try action("decline_request", ["id": id, "block": block]) }

    func action(_ command: String, _ arguments: [String: Any]) throws {
        let handle = try open()
        let args = try JSONSerialization.data(withJSONObject: arguments)
        try Self.executeAction(handle, command, String(decoding: args, as: UTF8.self))
    }

    // HTTP enrollment is serialized, while local call authentication and the
    // UI remain free to use the runtime during a broker timeout.
    func wakeAction(_ command: String, _ arguments: [String: Any]) async throws {
        let handle = try open()
        let input = String(decoding: try JSONSerialization.data(withJSONObject: arguments), as: UTF8.self)
        try await withCheckedThrowingContinuation { continuation in
            wakeQueue.async { continuation.resume(with: Result { try Self.executeAction(handle, command, input) }) }
        }
    }
    nonisolated private static func executeAction(_ handle: NodeHandle, _ command: String, _ input: String) throws {
        guard let pointer = handle.call(command, input) else {
            throw MycelError("Mycel couldn't complete that action.")
        }
        defer { mycel_native_free(pointer) }
        struct CommandStatus: Decodable { let error: String? }
        let result = try JSONDecoder().decode(CommandStatus.self, from: Data(bytes: pointer, count: strlen(pointer)))
        if let error = result.error { throw MycelError(error) }
    }

}
