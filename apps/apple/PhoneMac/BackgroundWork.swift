import Foundation
#if os(iOS)
import UIKit
#endif

/// Keeps Mycel running long enough to finish something the person started (a send, an
/// upload, a download, an alert action) after they leave the app. On the Mac it keeps
/// App Nap from slowing the transfer down.
@MainActor
final class BackgroundWork {
    #if os(iOS)
    private var task = UIBackgroundTaskIdentifier.invalid
    #else
    private var activity: NSObjectProtocol?
    #endif

    private init() {}

    static func begin(_ name: String) -> BackgroundWork {
        let work = BackgroundWork()
        #if os(iOS)
        work.task = UIApplication.shared.beginBackgroundTask(withName: name) { [weak work] in
            // The system's time is up: end before returning, or iOS terminates Mycel.
            MainActor.assumeIsolated { work?.end() }
        }
        #else
        work.activity = ProcessInfo.processInfo.beginActivity(options: [.userInitiated, .idleSystemSleepDisabled], reason: name)
        #endif
        return work
    }

    func end() {
        #if os(iOS)
        guard task != .invalid else { return }
        UIApplication.shared.endBackgroundTask(task)
        task = .invalid
        #else
        guard let activity else { return }
        ProcessInfo.processInfo.endActivity(activity)
        self.activity = nil
        #endif
    }
}
