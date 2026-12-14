import Foundation
import Network
import SwiftUI
import dnssd
#if os(iOS)
import UIKit
#else
import AppKit
#endif

/// Whether Mycel may use the local network (gap audit M1, SCREENS.md §11). The system
/// never says so directly: browsing for Mycel's own Bonjour service either works or waits
/// with a PolicyDenied error. Browsing shows the Local Network prompt if it hasn't been
/// answered, so call `check()` only once onboarding has started Mycel's connections.
/// The state clears by itself when Mycel comes back to the front with access allowed.
@MainActor
final class LocalNetworkAccess: ObservableObject {
    enum State { case unknown, allowed, denied }

    static let shared = LocalNetworkAccess()
    @Published private(set) var state: State = .unknown
    private var browser: NWBrowser?
    private var started = false

    private init() {
        #if os(iOS)
        let foreground = UIApplication.didBecomeActiveNotification
        #else
        let foreground = NSApplication.didBecomeActiveNotification
        #endif
        NotificationCenter.default.addObserver(forName: foreground, object: nil, queue: .main) { _ in
            Task { @MainActor in
                let access = LocalNetworkAccess.shared
                if access.started && access.state != .allowed { access.check() }
            }
        }
    }

    /// Starts (or restarts) the check. Safe to call often.
    func check() {
        started = true
        browser?.cancel()
        let parameters = NWParameters()
        parameters.includePeerToPeer = true
        let next = NWBrowser(for: .bonjour(type: "_mycel._udp", domain: nil), using: parameters)
        next.stateUpdateHandler = { update in
            Task { @MainActor in LocalNetworkAccess.shared.handle(update, from: next) }
        }
        browser = next
        next.start(queue: .main)
    }

    private func handle(_ update: NWBrowser.State, from source: NWBrowser) {
        guard source === browser else { return }
        switch update {
        case .ready:
            // Ready can come before a denial; keep browsing so a later PolicyDenied lands.
            state = .allowed
        case .waiting(let error), .failed(let error):
            if case .dns(let code) = error, code == DNSServiceErrorType(kDNSServiceErr_PolicyDenied) {
                state = .denied
            }
        default:
            break
        }
    }
}
