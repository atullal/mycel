import Foundation
import SwiftUI
#if os(iOS)
import UIKit
#endif

@MainActor
final class BackgroundDelivery: ObservableObject {
    private struct Consent: Codable { let endpoint: String; let enabled: Bool; let pendingDisable: Bool?; let callsEnabled: Bool?; let pendingCallsDisable: Bool? }
    @Published private(set) var enabled = false
    @Published private(set) var pausedForNetwork = true
    @Published private(set) var changing = false
    @Published private(set) var callsEnabled = false
    private var pendingCallsDisable = false
    #if os(iOS)
    private var enrolledVoIP: String?
    #endif
    @Published private(set) var pendingDisable = false
    @Published var status: String?
    private var loaded = false
    private var file: URL?
    private var token: String?
    private var registeredToken: String?
    private weak var model: ChatsModel?

    var endpoint: URL? {
        guard let raw = Bundle.main.object(forInfoDictionaryKey: "MycelWakeEndpoint") as? String,
              let parts = URLComponents(string: raw), parts.scheme == "https", parts.host?.isEmpty == false,
              parts.user == nil, parts.password == nil, parts.query == nil, parts.fragment == nil,
              parts.path.isEmpty || parts.path == "/", let url = parts.url else { return nil }
        #if os(iOS)
        guard let environment = Bundle.main.object(forInfoDictionaryKey: "MycelAPNSEnvironment") as? String,
              environment == "development" || environment == "production" else { return nil }
        #if DEBUG
        guard environment == "development" else { return nil }
        #endif
        #endif
        return url
    }

    func prepare(_ model: ChatsModel) async throws {
        self.model = model
        guard !loaded else { return }
        let location = try await model.engine.profileLocation().appendingPathComponent("native-wake-preference.json")
        let network: MycelNetwork = try await model.engine.call("network_status")
        guard !loaded else { return }
        file = location
        if FileManager.default.fileExists(atPath: location.path) {
            let consent = try JSONDecoder().decode(Consent.self, from: Data(contentsOf: location))
            enabled = consent.enabled && consent.endpoint == endpoint?.absoluteString
            callsEnabled = enabled && consent.callsEnabled == true
            pendingCallsDisable = consent.pendingCallsDisable == true
            #if os(iOS)
            if callsEnabled && !VoIPDelivery.configured { callsEnabled = false; pendingCallsDisable = true }
            #endif
            pendingDisable = consent.pendingDisable == true || (consent.enabled && !enabled)
        }
        loaded = true
        networkChanged(network, model: model)
    }

    /// Honor both the current and requested network mode, matching the core.
    /// Keep saved consent intact, including a pending removal while offline.
    func networkChanged(_ network: MycelNetwork, model: ChatsModel) {
        pausedForNetwork = network.mode != "internet" || network.nextMode != "internet"
        if pausedForNetwork {
            #if os(iOS)
            if enrolledVoIP != nil || callsEnabled { VoIPDelivery.shared.disable() }
            enrolledVoIP = nil
            #endif
            registeredToken = nil
            return
        }
        if pendingDisable { Task { await setEnabled(false, model: model) } }
        #if os(iOS)
        if enabled { UIApplication.shared.registerForRemoteNotifications() }
        if callsEnabled { VoIPDelivery.shared.enable() }
        if pendingCallsDisable && enabled { Task { await self.setCalls(false, model: model) } }
        #endif
    }

    func setEnabled(_ allow: Bool, model: ChatsModel) async {
        guard !changing else { return }
        changing = true
        defer { changing = false }
        do {
            try await prepare(model)
            if allow {
                guard let endpoint else { throw MycelError("This build has no background delivery service configured.") }
                let network: MycelNetwork = try await model.engine.call("network_status")
                guard network.mode == "internet" && network.nextMode == "internet" else {
                    throw MycelError("Choose Any network under Reach people over and restart Mycel, then turn this on.")
                }
                pausedForNetwork = false
                #if os(iOS)
                try save(true, endpoint: endpoint.absoluteString)
                enabled = true
                pendingDisable = false
                registeredToken = nil
                status = "Waiting for this iPhone to allow wake-ups."
                UIApplication.shared.registerForRemoteNotifications()
                if let token { await register(token) }
                #else
                try await model.engine.wakeAction("wake_sender", ["endpoint": endpoint.absoluteString])
                try save(true, endpoint: endpoint.absoluteString)
                enabled = true
                status = "This Mac can now wake contacts who turned on background delivery."
                #endif
            } else {
                callsEnabled = false
                pendingCallsDisable = false
                // Record the choice first so later device-token callbacks cannot re-enroll it.
                try save(false, endpoint: endpoint?.absoluteString ?? "", pendingDisable: true)
                pendingDisable = true
                enabled = false
                registeredToken = nil
                #if os(iOS)
                VoIPDelivery.shared.disable()
                enrolledVoIP = nil
                UIApplication.shared.unregisterForRemoteNotifications()
                #endif
                try await model.engine.wakeAction("wake_disable", [:])
                try save(false, endpoint: "")
                pendingDisable = false
                status = "Background delivery is off."
            }
        } catch { status = error.localizedDescription }
    }

    #if os(iOS)
    func register(_ value: String) async {
        token = value
        guard enabled, !pausedForNetwork, registeredToken != value, let model, let endpoint else { return }
        do {
            try await model.engine.wakeAction("wake_register", ["endpoint": endpoint.absoluteString, "platform": "apns", "token": value])
            guard enabled && token == value else { return }
            registeredToken = value
            if callsEnabled, let voip = VoIPDelivery.shared.token { await registerVoIP(voip) }
            status = "Signed up. Waiting for the service to confirm."
        } catch { status = error.localizedDescription }
    }

    var pendingVoIPRemoval: Bool { pendingCallsDisable }
    func setCalls(_ allow: Bool, model: ChatsModel) async {
        guard enabled, !allow || (VoIPDelivery.configured && !pausedForNetwork), let endpoint, !changing else { return }
        changing = true
        defer { changing = false }
        do {
            callsEnabled = allow
            pendingCallsDisable = !allow
            try save(true, endpoint: endpoint.absoluteString)
            if allow {
                VoIPDelivery.shared.enable()
                if let token = VoIPDelivery.shared.token { await registerVoIP(token) }
            } else {
                VoIPDelivery.shared.disable()
                enrolledVoIP = nil
                try await model.engine.wakeAction("wake_voip_disable", [:])
                pendingCallsDisable = false
                try save(true, endpoint: endpoint.absoluteString)
            }
        } catch { status = error.localizedDescription }
    }

    func registerVoIP(_ token: String) async {
        guard enabled, !pausedForNetwork, callsEnabled, registeredToken != nil, enrolledVoIP != token, let model else { return }
        do {
            try await model.engine.wakeAction("wake_voip_register", ["token": token])
            if enabled && callsEnabled && VoIPDelivery.shared.token == token { enrolledVoIP = token }
        } catch { status = error.localizedDescription }
    }

    func invalidateVoIP() async {
        enrolledVoIP = nil
        guard enabled, callsEnabled, let model else { return }
        do { try await model.engine.wakeAction("wake_voip_disable", [:]) } catch { status = error.localizedDescription }
    }

    func handle(_ payload: [AnyHashable: Any], model: ChatsModel) async -> UIBackgroundFetchResult {
        do {
            _ = try await model.engine.revision()
            try await prepare(model)
            guard enabled, !pausedForNetwork else { return .noData }
            if let challenge = payload["mycel_challenge"] as? String {
                guard !challenge.isEmpty && challenge.utf8.count <= 4096 else { return .failed }
                try await model.engine.wakeAction("wake_confirm", ["challenge": challenge])
                if callsEnabled, let voip = VoIPDelivery.shared.token { await registerVoIP(voip) }
                status = "Background delivery is on."
                return .newData
            }
            guard payload["mycel_wake"] as? String == "1" else { return .noData }
            return await model.serviceWake()
        } catch { return .failed }
    }
    #endif

    private func consentFile() throws -> URL {
        guard let file else { throw MycelError("Open the active profile first.") }
        return file
    }

    private func save(_ allow: Bool, endpoint: String, pendingDisable: Bool = false) throws {
        try JSONEncoder().encode(Consent(endpoint: endpoint, enabled: allow, pendingDisable: pendingDisable, callsEnabled: callsEnabled, pendingCallsDisable: pendingCallsDisable)).write(to: consentFile(), options: .atomic)
    }
}

#if os(iOS)
@MainActor
final class WakeAppDelegate: NSObject, UIApplicationDelegate {
    func application(_ application: UIApplication, didFinishLaunchingWithOptions options: [UIApplication.LaunchOptionsKey: Any]? = nil) -> Bool {
        // The alert delegate must be in place before launch ends, so an alert action that
        // launched Mycel in the background is delivered.
        _ = ChatsModel.shared.alerts
        QuickAction.install()
        VoIPDelivery.shared.prepare()
        if VoIPDelivery.configured && !ChatsModel.shared.choosingNetwork { Task { try? await ChatsModel.shared.backgroundDelivery.prepare(ChatsModel.shared) } }
        return true
    }
    func application(_ application: UIApplication, configurationForConnecting session: UISceneSession,
                     options: UIScene.ConnectionOptions) -> UISceneConfiguration {
        let configuration = UISceneConfiguration(name: nil, sessionRole: session.role)
        configuration.delegateClass = QuickActionSceneDelegate.self
        return configuration
    }
    func application(_ application: UIApplication, didRegisterForRemoteNotificationsWithDeviceToken deviceToken: Data) {
        let value = deviceToken.map { String(format: "%02x", $0) }.joined()
        Task { await ChatsModel.shared.backgroundDelivery.register(value) }
    }
    func application(_ application: UIApplication, didFailToRegisterForRemoteNotificationsWithError error: Error) {
        if ChatsModel.shared.backgroundDelivery.enabled { ChatsModel.shared.backgroundDelivery.status = error.localizedDescription }
    }
    func application(_ application: UIApplication, didReceiveRemoteNotification userInfo: [AnyHashable: Any],
                     fetchCompletionHandler completionHandler: @escaping (UIBackgroundFetchResult) -> Void) {
        let model = ChatsModel.shared
        Task { completionHandler(await model.backgroundDelivery.handle(userInfo, model: model)) }
    }
}
#endif
