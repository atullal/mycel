// Compiled in the same file as Engine by check-restart.sh so only this test
// can hold the last reference on a worker, as an in-flight call would.
private final class Owner: @unchecked Sendable {
    var handle: NodeHandle?
    init(_ handle: NodeHandle) { self.handle = handle }
}
extension Engine {
    fileprivate func hold() throws -> Owner { Owner(try open()) }
}

private let closing = DispatchSemaphore(value: 0)
private let finishClose = DispatchSemaphore(value: 0)
private var opens = 0

func mycel_native_open(_ path: String, _ node: inout OpaquePointer?) -> UnsafeMutablePointer<CChar>? {
    opens += 1
    node = OpaquePointer(bitPattern: opens)
    return strdup(#"{"value":true}"#)
}
private var closed = Set<Int>()
private var wakeCommands: [String] = []
private var erasedPaths: [String] = []
private var closedBeforeErase = false

func mycel_native_close(_ p: OpaquePointer) {
    if Int(bitPattern: p) == 1 {
        closing.signal()
        finishClose.wait()
    }
    closed.insert(Int(bitPattern: p))
}
func mycel_native_erase_device(_ path: String) -> UnsafeMutablePointer<CChar>? {
    closedBeforeErase = closed.count == opens
    erasedPaths.append(path)
    return strdup(#"{"value":true}"#)
}
func mycel_native_revision(_ p: OpaquePointer) -> UInt64 { UInt64(UInt(bitPattern: p)) }
func mycel_native_free(_ p: UnsafeMutablePointer<CChar>) { free(p) }

@main struct EngineRestartTest {
    static func main() async throws {
        alarm(20) // Bound deadlocks independently of the order of thread scheduling.
        let engine = Engine()
        let owner = try await engine.hold()
        let restart = Task.detached { try await engine.restart() }
        while (try? await engine.revision()) != nil { await Task.yield() }
        DispatchQueue.global().async { owner.handle = nil }
        await withCheckedContinuation { ready in
            DispatchQueue.global().async { closing.wait(); ready.resume() }
        }
        // Cancellation ends the restart wait. New work must still be
        // refused until the previous handle's native close returns.
        restart.cancel()
        var cancelled = false
        do { try await restart.value }
        catch is CancellationError { cancelled = true }
        if (try? await engine.revision()) != nil { fail("Reopened during native shutdown") }
        guard cancelled else { fail("Restart ignored cancellation") }
        finishClose.signal()
        try await engine.restart()
        let revision = try await engine.revision()
        guard revision == 2 else { fail("Expected exactly one reopen") }
        print("Engine waited for native shutdown and reopened once")

        // Erase withdraws wake-ups while open, closes the node before touching
        // the profile, and never lets this process open a profile again.
        try await engine.eraseDevice()
        guard wakeCommands == ["wake_voip_disable", "wake_disable"] else { fail("Wake not withdrawn: \(wakeCommands)") }
        guard erasedPaths.count == 1, erasedPaths[0] == (try Engine.profileDirectory()).path else { fail("Erase not called once") }
        guard closedBeforeErase else { fail("Erased while the node was open") }
        if (try? await engine.revision()) != nil { fail("Reopened after erase") }
        print("Engine closed the node, erased once and refuses to reopen")
    }
    static func fail(_ message: String) -> Never { print(message); exit(1) }
}

// Stand-ins for app services and unused native entry points.
enum ConnectionMode: String { case local }
struct MycelError: Error { init(_ text: String) {} }
struct BackgroundWork {
    static func begin(_ name: String) async -> BackgroundWork { fatalError() }
    func end() async {}
}
enum CommunicationIntents { static func didSend(to: String) async {} }
func mycel_native_call(_ p: OpaquePointer, _ command: String, _ args: String) -> UnsafeMutablePointer<CChar>? {
    guard command.hasPrefix("wake_") else { fatalError() }
    wakeCommands.append(command)
    return strdup("{}")
}
func mycel_native_open_with_mode(_ path: String, _ mode: String, _ p: inout OpaquePointer?) -> UnsafeMutablePointer<CChar>? { fatalError() }
func mycel_native_enable_mac_keychain() { fatalError() }
func mycel_native_video_next(_ p: OpaquePointer, _ call: String, _ size: inout Int) -> UnsafeMutablePointer<UInt8>? { fatalError() }
func mycel_native_video_free(_ p: UnsafeMutablePointer<UInt8>, _ size: Int) { fatalError() }
