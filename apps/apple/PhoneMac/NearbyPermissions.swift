import CoreBluetooth
import Network

/// Onboarding step 3, "Find people near you" (SCREENS.md §1.2): its Continue brings up the
/// system's Local Network and Bluetooth prompts in context, by browsing for Mycel on the
/// network and asking Bluetooth for its state once. Both stop as soon as the system has
/// answered, or after a few seconds.
@MainActor
final class NearbyPermissions: NSObject, CBCentralManagerDelegate {
    static let shared = NearbyPermissions()
    private var browser: NWBrowser?
    private var bluetooth: CBCentralManager?

    func request() {
        if browser == nil {
            let browser = NWBrowser(for: .bonjour(type: "_mycel._udp", domain: nil), using: .udp)
            browser.start(queue: .main)
            self.browser = browser
        }
        if bluetooth == nil, CBCentralManager.authorization == .notDetermined {
            bluetooth = CBCentralManager(delegate: self, queue: .main, options: [CBCentralManagerOptionShowPowerAlertKey: false])
        }
        Task {
            try? await Task.sleep(nanoseconds: 8_000_000_000)
            browser?.cancel()
            browser = nil
        }
    }

    nonisolated func centralManagerDidUpdateState(_ central: CBCentralManager) {
        Task { @MainActor in self.bluetooth = nil }
    }
}
