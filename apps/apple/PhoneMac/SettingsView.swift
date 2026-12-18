import SwiftUI
import UserNotifications
#if os(macOS)
import AppKit
#else
import UIKit
#endif

// Settings (SCREENS.md §6): one scrolling page of list sections, in this order: profile
// card, Your code, Privacy, Network, Delivery, Notifications, Appearance, Devices and
// backup, About. Rows open a sub-page only for Blocked people, Network details, Delivery
// device, resource usage, muted chats, linked devices, recovery and diagnostics.

/// The sub-pages Settings can push.
enum SettingsPane: String, Hashable, Identifiable {
    case blocked, networkDetails, deliveryDevice, devices, backup, diagnostics, resources, muted
    var id: Self { self }

    @MainActor @ViewBuilder func destination(monitor: NetworkMonitor) -> some View {
        switch self {
        case .blocked: BlockedContacts()
        case .networkDetails: NetworkDetailsView(monitor: monitor)
        case .deliveryDevice: DeliveryDeviceView()
        case .devices: LinkedDevicesView()
        case .backup: RecoveryView()
        case .diagnostics: LocalDiagnostics()
        case .resources: DeliveryResources()
        case .muted: MutedConversations()
        }
    }
}

extension Notification.Name {
    /// Post with a `SettingsPane` object to push that sub-page onto the open Settings.
    static let mycelOpenSettingsPane = Notification.Name("mycel.settings.openPane")
}

/// Settings in its own stack: the Settings window (⌘,) on the Mac, a sheet on iPhone.
struct SettingsRoot: View {
    @EnvironmentObject private var model: ChatsModel
    @StateObject private var monitor = NetworkMonitor()
    @State private var path: [SettingsPane] = []
    #if os(iOS)
    @Environment(\.dismiss) private var dismiss
    #endif

    #if os(iOS)
    /// A quiet "Done", without the system's glass capsule (flat content, DESIGN.md §1).
    @ToolbarContentBuilder private var doneItem: some ToolbarContent {
        if #available(iOS 26.0, *) {
            ToolbarItem(placement: .confirmationAction) {
                Button("Done") { dismiss() }.foregroundStyle(Theme.accent).fontWeight(.semibold)
            }
            .sharedBackgroundVisibility(.hidden)
        } else {
            ToolbarItem(placement: .confirmationAction) {
                Button("Done") { dismiss() }.foregroundStyle(Theme.accent).fontWeight(.semibold)
            }
        }
    }
    #endif

    var body: some View {
        NavigationStack(path: $path) {
            SettingsPage(monitor: monitor)
                .navigationDestination(for: SettingsPane.self) { $0.destination(monitor: monitor) }
                #if os(iOS)
                .toolbar { doneItem }
                #endif
        }
        #if os(macOS)
        .frame(minWidth: 520, idealWidth: 600, minHeight: 560, idealHeight: 720)
        #endif
        .tint(Theme.accent)
        .mycelAppearance()
        .onReceive(NotificationCenter.default.publisher(for: .mycelOpenSettingsPane)) { note in
            if let next = note.object as? SettingsPane { path = [next] }
        }
    }
}

private struct NearbyName: Decodable { let showNameNearby: Bool }
private struct ChatPrivacy: Decodable { let readReceipts, typing: Bool }
private struct CarrierStatus: Decodable {
    let available, enabled: Bool
    let capacityBytes, heldBytes, heldBundles, maxRetentionSeconds, evicted, expired: Int
}
private struct KeeperPreference: Decodable { let enabled: Bool; let keeperId, keeperName: String?; let managedConversations: Int }

/// The one Settings page.
struct SettingsPage: View {
    @ObservedObject var monitor: NetworkMonitor
    @EnvironmentObject private var model: ChatsModel
    @EnvironmentObject private var shell: ShellState
    @Environment(\.openURL) private var openURL
    @AppStorage("appearance") private var appearance = AppearanceChoice.system.rawValue
    @State private var nearbyName: NearbyName?
    @AppStorage(AlertDetail.key) private var alertDetail = AlertDetail.nameOnly.rawValue
    @State private var privacy: ChatPrivacy?
    @State private var carrier: CarrierStatus?
    @State private var keeper: KeeperPreference?
    @State private var permission: UNAuthorizationStatus?
    @AppStorage("messageAlerts") private var alertsSetting = true
    @State private var confirmingRestart = false
    @State private var confirmingErase = false
    @State private var eraseConfirmation = ""
    @State private var restarting = false
    @State private var editingName = false
    @State private var showingCode = false
    @State private var busy = false
    @State private var status: String?

    var body: some View {
        Page {
            NoticesBar(hiding: [CoreNotice.networkModeReset.id])
            profileCard
            Card {
                Button { showingCode = true } label: {
                    LinkRow(icon: "qrcode", title: "Your code", showsDivider: false)
                }
                .buttonStyle(GroupRowButtonStyle()).disabled(model.profile == nil)
            }
            privacySection
            networkSection
            deliverySection
            notificationsSection
            Card(title: "Appearance") {
                CardRow(icon: "circle.lefthalf.filled", title: "Theme", showsDivider: false) {
                    SegmentedChoice(options: AppearanceChoice.allCases.map { ($0.rawValue, $0.title) },
                                    selection: $appearance)
                        .frame(width: pd(204, 228))
                        .accessibilityLabel("Theme")
                }
            }
            Card(title: "Devices and backup") {
                NavigationLink(value: SettingsPane.devices) {
                    LinkRow(icon: "laptopcomputer.and.iphone", title: "Linked devices")
                }.buttonStyle(GroupRowButtonStyle())
                NavigationLink(value: SettingsPane.backup) {
                    LinkRow(icon: "key", title: "Backup and recovery")
                }.buttonStyle(GroupRowButtonStyle())
                ActionRow(icon: "trash", title: "Erase this profile", showsDivider: false, destructive: true) {
                    eraseConfirmation = ""
                    confirmingErase = true
                }
                .accessibilityIdentifier("eraseProfile")
                .disabled(model.profile == nil)
            }
            Card(title: "About") {
                Link(destination: URL(string: "https://mycel-chat.com/app-privacy/")!) {
                    LinkRow(icon: "hand.raised", title: "App privacy")
                }.buttonStyle(GroupRowButtonStyle())
                Link(destination: URL(string: "https://mycel-chat.com/terms/")!) {
                    LinkRow(icon: "doc.text", title: "Terms of use")
                }.buttonStyle(GroupRowButtonStyle())
                Link(destination: URL(string: "https://mycel-chat.com/support/")!) {
                    LinkRow(icon: "questionmark.circle", title: "Help and report abuse")
                }.buttonStyle(GroupRowButtonStyle())
                NavigationLink(value: SettingsPane.diagnostics) {
                    LinkRow(icon: "stethoscope", title: "Diagnostics", showsDivider: false)
                }.buttonStyle(GroupRowButtonStyle())
            }
            if let status { StatusLine(text: status, isError: true) }
            VStack(spacing: Theme.Space.s) {
                MycelLockup(height: 24)
                Text("Version " + Self.version).mycelType(Theme.Typo.meta).foregroundStyle(Theme.ink3)
            }
            .frame(maxWidth: .infinity)
            .padding(.top, Theme.Space.s)
            .accessibilityElement(children: .combine)
            .accessibilityLabel("Mycel, version " + Self.version)
        }
        .settingsTitle("Settings")
        #if DEBUG
        .defaultScrollAnchor(DebugHooks.scrollAnchor)
        #endif
        .disabled(busy)
        .sheet(isPresented: $editingName) {
            EditNameSheet(sharingNearby: nearbyName?.showNameNearby).environmentObject(model)
        }
        .sheet(isPresented: $showingCode) {
            if let profile = model.profile {
                FriendInviteView(profile: profile).environmentObject(model).environmentObject(shell)
            }
        }
        .task {
            do { nearbyName = try await model.engine.call("show_name_nearby") } catch { status = error.localizedDescription }
            do { privacy = try await model.engine.call("chat_privacy") } catch { status = error.localizedDescription }
            do { carrier = try await model.engine.call("carrier_status") } catch { status = error.localizedDescription }
            do { keeper = try await model.engine.call("keeper_preferences") } catch { status = error.localizedDescription }
        }
        .task { await monitor.watch(model, every: 3) }
        .task { await readPermission() }
        // Read the system's notification state again whenever Mycel comes back to the front.
        #if os(macOS)
        .onReceive(NotificationCenter.default.publisher(for: NSApplication.didBecomeActiveNotification)) { _ in
            Task { await readPermission() }
        }
        #else
        .onReceive(NotificationCenter.default.publisher(for: UIApplication.didBecomeActiveNotification)) { _ in
            Task { await readPermission() }
        }
        #endif
        .alert("Erase this profile?", isPresented: $confirmingErase) {
            TextField(String(localized: "ERASE"), text: $eraseConfirmation)
                .autocorrectionDisabled()
                #if os(iOS)
                .textInputAutocapitalization(.characters)
                #endif
                .accessibilityIdentifier("eraseConfirmation")
            Button("Cancel", role: .cancel) {}
            Button("Erase", role: .destructive) { erase() }
        } message: {
            Text("This removes your name, photo, contacts, chats and keys from this device, including profiles you restored before. Your contacts keep their copies of your chats, and your linked devices keep their own profiles. Back up first if you want to restore it later. Type ERASE to confirm.")
        }
        .alert("Restart Mycel?", isPresented: $confirmingRestart) {
            Button("Cancel", role: .cancel) {}
            Button("Restart", role: .destructive) { restart() }
        } message: {
            Text("This ends your call.")
        }
    }

    // MARK: Sections

    private var profileCard: some View {
        Card {
            HStack(spacing: Theme.Space.m) {
                ProfilePhotoMenu {
                    ToneAvatar(key: model.profile?.id ?? "me", name: model.profile?.name, photo: model.profile?.photo, size: 48)
                }
                .accessibilityLabel("Change your photo")
                .profilePhotoDropTarget(model: model)
                Button { editingName = true } label: {
                    HStack {
                        VStack(alignment: .leading, spacing: 2) {
                            Text(model.profile?.name ?? " ").mycelType(Theme.Typo.name).foregroundStyle(Theme.ink).lineLimit(1)
                            Text("Your name and photo, as your contacts see them")
                                .mycelType(Theme.Typo.meta).foregroundStyle(Theme.ink2)
                        }
                        Spacer(minLength: 0)
                        Disclosure()
                    }
                    .frame(minHeight: 44)
                    .contentShape(Rectangle())
                }
                .buttonStyle(GroupRowButtonStyle())
                .accessibilityLabel((model.profile?.name ?? "") + ", edit your name")
            }
            .padding(.horizontal, Theme.Space.l).padding(.vertical, Theme.Space.m)
            .disabled(model.profile == nil)
        }
    }

    private var privacySection: some View {
        Card(title: "Privacy", footer: nearbyName?.showNameNearby == true ? "People nearby see your name while Mycel is open." : nil) {
            CardRow(icon: "checkmark.circle", title: "Read receipts") {
                RowToggle(label: "Read receipts", isOn: setting(privacy?.readReceipts ?? false, "readReceipts"))
                    .disabled(privacy == nil)
            }
            CardRow(icon: "ellipsis.bubble", title: "Show when I’m typing") {
                RowToggle(label: "Show when I’m typing", isOn: setting(privacy?.typing ?? false, "typing"))
                    .disabled(privacy == nil)
            }
            CardRow(icon: "eye", title: "Show my name to people nearby") {
                RowToggle(label: "Show my name to people nearby", isOn: Binding(
                    get: { nearbyName?.showNameNearby ?? false },
                    set: { enabled in run {
                        nearbyName = try await model.engine.call("set_show_name_nearby", ["showNameNearby": enabled])
                    } }
                )).disabled(nearbyName == nil || busy)
            }
            NavigationLink(value: SettingsPane.blocked) {
                LinkRow(icon: "person.slash", title: "Blocked people", showsDivider: false)
            }.buttonStyle(GroupRowButtonStyle()).debugPressable("Blocked people")
        }
    }

    private var networkSection: some View {
        Card(title: "Network",
             footer: "Local only never uses the internet: the same network, peer‑to‑peer Wi‑Fi and Bluetooth. Changes apply the next time Mycel starts.") {
            VStack(alignment: .leading, spacing: Theme.Space.s) {
                HStack(spacing: Theme.Space.m) {
                    SettingsIcon(symbol: "globe")
                    Text("Reach people over").mycelType(Theme.Typo.body).foregroundStyle(Theme.ink)
                }
                SegmentedChoice(options: ConnectionMode.allCases.map { ($0.rawValue, $0.title) },
                                selection: Binding(get: { monitor.status?.nextMode ?? "" },
                                                   set: { setMode($0) }))
                    .disabled(monitor.status == nil)
                    .accessibilityLabel("Reach people over")
            }
            .padding(.horizontal, Theme.Space.l).padding(.vertical, Theme.Space.m)
            .overlay(alignment: .bottom) {
                Rectangle().fill(Theme.lineSoft).frame(height: 1)
                    .padding(.leading, Theme.Space.l + SettingsIcon.size + Theme.Space.m)
            }
            // SCREENS.md §6: only while the chosen mode differs from the running one.
            if let network = monitor.status, network.mode != network.nextMode,
               let chosen = ConnectionMode(rawValue: network.nextMode) {
                ActionRow(icon: "arrow.clockwise", title: "Restart Mycel", detail: "To switch to \(chosen.title)") {
                    if model.calls.contains(where: { $0.state != "ended" }) { confirmingRestart = true } else { restart() }
                }
                .disabled(restarting)
            }
            NavigationLink(value: SettingsPane.networkDetails) {
                LinkRow(icon: "info.circle", title: "Network details", showsDivider: false)
            }.buttonStyle(GroupRowButtonStyle())
        }
    }

    private var deliverySection: some View {
        Card(title: "Delivery", footerText: holdingFootnote.map { Text($0) }) {
            CardRow(icon: "arrow.left.arrow.right", title: "Help deliver messages for others") {
                RowToggle(label: "Help deliver messages for others", isOn: Binding(get: { carrier?.enabled ?? false }, set: { enabled in
                    run { carrier = try await model.engine.call("set_carrier", ["enabled": enabled]) }
                }))
                .disabled(carrier == nil || (carrier?.available == false && carrier?.enabled == false))
            }
            NavigationLink(value: SettingsPane.resources) {
                LinkRow(icon: "externaldrive", title: "Forwarding and storage",
                        detail: "Manage live traffic and encrypted files for others.")
            }.buttonStyle(GroupRowButtonStyle())
            NavigationLink(value: SettingsPane.deliveryDevice) {
                LinkRow(icon: "server.rack", title: "Delivery device",
                        value: keeper?.enabled == true ? (keeper?.keeperName ?? String(localized: "Always-on device")) : String(localized: "None"),
                        showsDivider: model.backgroundDelivery.endpoint != nil)
            }.buttonStyle(GroupRowButtonStyle())
            WakeDeliveryRows(delivery: model.backgroundDelivery)
        }
    }

    private var notificationsSection: some View {
        Card(title: "Notifications", footer: notificationFootnote) {
            // Mycel's own setting; on only when it is on and the system lets Mycel notify.
            CardRow(icon: "bell", title: "Message alerts",
                    detail: permission == .denied ? "Turned off in system settings" : nil,
                    showsDivider: true) {
                RowToggle(label: "Message alerts",
                          isOn: Binding(get: { alertsSetting && permission.map(Self.allowed) == true },
                                        set: setAlerts))
                    .disabled(permission == nil)
            }
            CardRow(icon: "text.bubble", title: "Show in alerts") {
                Picker("Show in alerts", selection: $alertDetail) {
                    Text("Name and message").tag(AlertDetail.nameAndMessage.rawValue)
                    Text("Name only").tag(AlertDetail.nameOnly.rawValue)
                    Text("Nothing").tag(AlertDetail.nothing.rawValue)
                }.labelsHidden().pickerStyle(.menu)
            }
            NavigationLink(value: SettingsPane.muted) {
                LinkRow(icon: "bell.slash", title: "Muted chats",
                        value: model.mutedChats.count.formatted(),
                        showsDivider: RingRow.shown(model.backgroundDelivery))
            }.buttonStyle(GroupRowButtonStyle())
            RingRow(delivery: model.backgroundDelivery)
        }
    }

    private var notificationFootnote: LocalizedStringKey {
        #if os(iOS)
        if model.backgroundDelivery.endpoint == nil {
            return "This build can’t wake Mycel for new messages. Open Mycel to check for updates."
        }
        return "Nearby discovery may pause when your device locks. Background wake-ups require an internet connection."
        #else
        return "Keep Mycel running to receive alerts on this Mac."
        #endif
    }

    private var holdingFootnote: String? {
        guard let carrier else { return nil }
        guard carrier.enabled else {
            return String(localized: "Delayed delivery is off. Live forwarding and file storage have separate settings.")
        }
        let duration = DateComponentsFormatter()
        duration.allowedUnits = [.day]
        duration.unitsStyle = .full
        let retention = duration.string(from: TimeInterval(carrier.maxRetentionSeconds)) ?? "—"
        return String(localized: "Messages held for others: \(carrier.heldBundles.formatted()). Maximum retention: \(retention).")
    }

    private static func allowed(_ status: UNAuthorizationStatus) -> Bool {
        #if os(iOS)
        if status == .ephemeral { return true }
        #endif
        return status == .authorized || status == .provisional
    }

    static var version: String {
        let value = Bundle.main.object(forInfoDictionaryKey: "CFBundleShortVersionString") as? String ?? ""
        guard !value.isEmpty, value.count <= 24, value.utf8.allSatisfy({ (48...57).contains($0) || $0 == 46 }) else { return "unknown" }
        return value
    }

    // MARK: Actions

    private func setting(_ value: Bool, _ key: String) -> Binding<Bool> {
        Binding(get: { value }, set: { enabled in run {
            privacy = try await model.engine.call("set_chat_privacy", [key: enabled])
        } })
    }

    private func setMode(_ raw: String) {
        guard let mode = ConnectionMode(rawValue: raw), monitor.status?.nextMode != raw else { return }
        run {
            try await monitor.setMode(mode, model: model)
            if (try? await model.notices())?.contains(.networkModeReset) == true {
                try? await model.dismiss(.networkModeReset)
            }
        }
    }

    private func readPermission() async {
        let current = await UNUserNotificationCenter.current().notificationSettings().authorizationStatus
        if current != permission { permission = current }
    }

    /// Turning on asks the system the first time, opens system settings when the system
    /// blocks Mycel, and otherwise just turns Mycel's own setting on.
    private func setAlerts(_ on: Bool) {
        alertsSetting = on
        guard on else { return }
        switch permission {
        case .notDetermined?:
            Task {
                do { _ = try await model.alerts.enable() } catch { status = error.localizedDescription }
                await readPermission()
            }
        case .denied?: openSystemSettings()
        default: break
        }
    }

    /// Only the exact confirmation word erases. Anything else leaves the profile alone.
    private func erase() {
        let word = String(localized: "ERASE")
        guard eraseConfirmation.trimmingCharacters(in: .whitespaces).uppercased() == word.uppercased() else {
            status = String(localized: "Nothing was erased. Type ERASE to confirm.")
            return
        }
        busy = true
        Task {
            defer { busy = false }
            do { try await model.eraseDevice() } catch { status = error.localizedDescription }
        }
    }

    /// Mac quits and opens again; iPhone restarts Mycel inside the running app.
    private func restart() {
        #if os(macOS)
        AppRestart.relaunch()
        #else
        restarting = true
        Task {
            defer { restarting = false }
            do {
                try await model.restartEngine()
                await monitor.load(model)
            } catch { status = error.localizedDescription }
        }
        #endif
    }

    private func openSystemSettings() {
        #if os(macOS)
        let id = Bundle.main.bundleIdentifier ?? ""
        let url = URL(string: "x-apple.systempreferences:com.apple.Notifications-Settings.extension?id=\(id)")
            ?? URL(string: "x-apple.systempreferences:com.apple.Notifications-Settings.extension")!
        openURL(url)
        #else
        if let url = URL(string: UIApplication.openNotificationSettingsURLString) { openURL(url) }
        #endif
    }

    private func run(_ work: @escaping @MainActor () async throws -> Void) {
        guard !busy else { return }
        busy = true
        status = nil
        Task {
            defer { busy = false }
            do { try await work() } catch { status = error.localizedDescription }
        }
    }
}

/// "Deliver while Mycel is closed", shown only when this build has a wake service. Turning
/// it on asks first (SCREENS.md §6); turning it off takes effect at once.
private struct WakeDeliveryRows: View {
    @ObservedObject var delivery: BackgroundDelivery
    @EnvironmentObject private var model: ChatsModel
    @State private var confirming = false

    var body: some View {
        if let endpoint = delivery.endpoint {
            let host = endpoint.host ?? endpoint.absoluteString
            CardRow(icon: "moon.zzz", title: "Background wake-ups",
                    detail: delivery.pausedForNetwork
                        ? "Paused in Local only. Wake-ups require an internet connection."
                        : "Uses \(host) to request a sync. The service can’t read messages or chat names.",
                    showsDivider: false) {
                if delivery.changing { MycelLoader(scale: .small) }
                RowToggle(label: "Background wake-ups", isOn: Binding(get: { delivery.enabled }, set: { value in
                    if value { confirming = true } else { Task { await delivery.setEnabled(false, model: model) } }
                })).disabled(delivery.changing || (delivery.pausedForNetwork && !delivery.enabled))
            }
            .alert("Allow background wake-ups?", isPresented: $confirming) {
                Button("Cancel", role: .cancel) {}
                Button("Turn on") { Task { await delivery.setEnabled(true, model: model) } }
            } message: {
                Text(Self.consent(host))
            }
        }
    }

    static func consent(_ host: String) -> String {
        #if os(iOS)
        "The wake service at \(host) can then wake this phone when a contact messages you, and wake your contacts’ phones when you message them. It sees this phone’s push token, device ID and IP address, which contacts may wake it, and when. Wakes reach this phone through Apple’s push service. Messages and chat names stay on your devices."
        #else
        "The wake service at \(host) can then wake your contacts’ phones when you message them. It sees this device’s ID and IP address, the contacts you wake, and when. Messages and chat names stay on your devices."
        #endif
    }
}

/// "Ring for calls in the background": iPhone with background delivery on and a call service.
private struct RingRow: View {
    @ObservedObject var delivery: BackgroundDelivery
    @EnvironmentObject private var model: ChatsModel

    static func shown(_ delivery: BackgroundDelivery) -> Bool {
        #if os(iOS)
        return delivery.endpoint != nil && delivery.enabled && !delivery.pausedForNetwork && VoIPDelivery.configured
        #else
        return false
        #endif
    }

    var body: some View {
        #if os(iOS)
        if Self.shown(delivery) {
            CardRow(icon: "phone", title: "Ring for calls in the background", showsDivider: false) {
                RowToggle(label: "Ring for calls in the background", isOn: Binding(get: { delivery.callsEnabled }, set: { allow in
                    Task { await delivery.setCalls(allow, model: model) }
                })).disabled(delivery.changing)
            }
        }
        #endif
    }
}

// MARK: - Your name (edit sheet)

/// Edit sheet titled "Your name" with Save (SCREENS.md §6.1).
struct EditNameSheet: View {
    let sharingNearby: Bool?
    @EnvironmentObject private var model: ChatsModel
    @Environment(\.dismiss) private var dismiss
    @State private var name = ""
    @State private var saving = false
    @State private var error: String?

    private var trimmed: String { name.trimmingCharacters(in: .whitespacesAndNewlines) }
    private var changed: Bool { !trimmed.isEmpty && trimmed != model.profile?.name }

    var body: some View {
        SheetScaffold(title: "Your name", cancel: { dismiss() }, actionTitle: "Save",
                      actionEnabled: changed && !saving, done: save) {
            VStack(alignment: .leading, spacing: Theme.Space.s) {
                TextField("Your name", text: $name).mycelField()
                    .onSubmit(save)
                    .accessibilityLabel("Your name")
                Text(error ?? (sharingNearby == true ? "People nearby can see this name." : sharingNearby == false ? "Only people you add see this name." : "You can change this name later."))
                    .mycelType(Theme.Typo.meta).foregroundStyle(error == nil ? Theme.ink2 : Theme.danger)
                    .padding(.horizontal, Theme.Space.xs)
                if saving { MycelLoader(scale: .small).frame(maxWidth: .infinity) }
                Spacer(minLength: 0)
            }
            .padding(Theme.Space.l)
        }
        #if os(macOS)
        .frame(width: 420, height: 220)
        #else
        .presentationDetents([.medium])
        .presentationDragIndicator(.visible)
        .presentationCornerRadius(Theme.Radius.sheet)
        .presentationBackground(Theme.raised)
        #endif
        .onAppear { name = model.profile?.name ?? "" }
    }

    private func save() {
        guard changed, !saving else { return }
        let value = String(trimmed.prefix(64))
        saving = true
        error = nil
        Task {
            defer { saving = false }
            do {
                let _: Profile = try await model.engine.call("set_name", ["name": value])
                try await model.refresh()
                dismiss()
            } catch { self.error = error.localizedDescription }
        }
    }
}

// MARK: - Delivery device (sub-page)

/// The always-on device that keeps new group chats while your devices are off.
struct DeliveryDeviceView: View {
    @EnvironmentObject private var model: ChatsModel
    @State private var keeper: KeeperPreference?
    @State private var code = ""
    @State private var busy = false
    @State private var status: String?

    var body: some View {
        Page {
            if let keeper {
                Card(footer: "An always-on device keeps your chat history safe while your other devices are off. Its owner can see when devices connect, who is in a group, and message sizes and timing, but not what you wrote.") {
                    if keeper.enabled {
                        CardRow(icon: "server.rack",
                                verbatim: keeper.keeperName ?? String(localized: "Always-on device"),
                                detail: String(localized: "Keeping \(keeper.managedConversations) chats"),
                                showsDivider: false) {
                            Button("Remove") { setKeeper(enabled: false) }.buttonStyle(SecondaryButtonStyle(destructive: true))
                        }
                    } else {
                        CardRow(icon: "server.rack", title: "None",
                                detail: "New group chats are kept only on your own devices.", showsDivider: false)
                    }
                }
                Card(title: keeper.enabled ? "Replace delivery device" : "Use a delivery device",
                     footer: "Paste the delivery code shown on the always-on device.") {
                    VStack(alignment: .leading, spacing: Theme.Space.m) {
                        TextField("Delivery code", text: $code, axis: .vertical)
                            .autocorrectionDisabled().lineLimit(2...4).mycelField()
                        Button(keeper.enabled ? "Replace delivery device" : "Use this device") { setKeeper(enabled: true) }
                            .buttonStyle(PrimaryButtonStyle())
                            .disabled(code.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty)
                    }
                    .padding(Theme.Space.l)
                }
            } else if status == nil {
                PageLoader()
            }
            if let status { StatusLine(text: status, isError: true) }
        }
        .settingsTitle("Delivery device")
        .disabled(busy)
        .task {
            do { keeper = try await model.engine.call("keeper_preferences") } catch { status = error.localizedDescription }
        }
    }

    private func setKeeper(enabled: Bool) {
        guard !busy else { return }
        busy = true
        status = nil
        Task {
            defer { busy = false }
            do {
                var args: [String: Any] = ["enabled": enabled]
                if enabled { args["code"] = code.trimmingCharacters(in: .whitespacesAndNewlines) }
                keeper = try await model.engine.call("set_default_keeper", args)
                code = ""
            } catch { status = error.localizedDescription }
        }
    }
}

// MARK: - Appearance

/// The Theme choice, stored under "appearance" in user defaults.
enum AppearanceChoice: String, CaseIterable, Identifiable {
    case system, light, dark
    var id: String { rawValue }
    var title: String {
        switch self { case .system: String(localized: "System"); case .light: String(localized: "Light"); case .dark: String(localized: "Dark") }
    }
    var scheme: ColorScheme? {
        switch self { case .system: nil; case .light: .light; case .dark: .dark }
    }
}

/// Applies the Theme setting. Put `.mycelAppearance()` once on each window's root view.
private struct AppearanceModifier: ViewModifier {
    @AppStorage("appearance") private var stored = AppearanceChoice.system.rawValue
    private var choice: AppearanceChoice { AppearanceChoice(rawValue: stored) ?? .system }

    func body(content: Content) -> some View {
        #if os(macOS)
        // NSApp.appearance reaches every window, including the Settings window, and returns
        // cleanly to the system appearance (preferredColorScheme(nil) doesn't on macOS).
        content
            .onAppear { apply(choice) }
            .onChange(of: stored) { _, _ in apply(choice) }
        #else
        content.preferredColorScheme(choice.scheme)
        #endif
    }

    #if os(macOS)
    private func apply(_ choice: AppearanceChoice) {
        switch choice {
        case .system: NSApp.appearance = nil
        case .light: NSApp.appearance = NSAppearance(named: .aqua)
        case .dark: NSApp.appearance = NSAppearance(named: .darkAqua)
        }
    }
    #endif
}

extension View {
    /// Applies the Settings > Appearance > Theme choice app-wide.
    func mycelAppearance() -> some View { modifier(AppearanceModifier()) }
}

/// A help sentence in a panel (Nearby).
struct PanelHelp: View {
    let text: String
    init(_ text: String) { self.text = text }
    var body: some View {
        Text(text).mycelType(Theme.Typo.preview).foregroundStyle(Theme.ink2)
            .fixedSize(horizontal: false, vertical: true)
    }
}

/// Segmented control (DESIGN.md §7.10): a surface-3 track, the choice on `raised` with a
/// hairline ring. Flat: no shadow.
struct SegmentedChoice: View {
    let options: [(id: String, title: String)]
    @Binding var selection: String
    var body: some View {
        HStack(spacing: 0) {
            ForEach(options, id: \.id) { option in
                let on = option.id == selection
                Button { selection = option.id } label: {
                    Text(option.title).mycelType(Theme.Typo.meta).fontWeight(.semibold)
                        .foregroundStyle(on ? Theme.ink : Theme.ink2)
                        .lineLimit(1).minimumScaleFactor(0.8)
                        .frame(maxWidth: .infinity).frame(height: pd(30, 24))
                        .background {
                            if on {
                                RoundedRectangle(cornerRadius: Theme.Radius.icon, style: .continuous).fill(Theme.raised)
                                    .overlay(RoundedRectangle(cornerRadius: Theme.Radius.icon, style: .continuous)
                                        .strokeBorder(Theme.line, lineWidth: 1))
                            }
                        }
                        .contentShape(Rectangle())
                }
                .buttonStyle(.plain)
                .accessibilityLabel(option.title)
                .accessibilityAddTraits(on ? [.isButton, .isSelected] : .isButton)
            }
        }
        .padding(2)
        .background(Theme.surface3, in: RoundedRectangle(cornerRadius: Theme.Radius.icon + 2, style: .continuous))
        .accessibilityElement(children: .contain)
    }
}

// MARK: - Delivery resources

private struct DeliveryResources: View {
    struct Resources: Decodable {
        let relay, relayAvailable, cacheAvailable: Bool
        let cacheMiB, usedBytes: Int
    }

    @EnvironmentObject private var model: ChatsModel
    @State private var resources: Resources?
    @State private var carrier: CarrierStatus?
    @State private var busy = false
    @State private var failure: String?
    @State private var stopping = false

    var body: some View {
        Page {
            if let failure {
                StatusLine(text: failure, isError: true)
                Button("Try again") { Task { await load() } }.buttonStyle(SecondaryButtonStyle())
            }
            if let resources, let carrier {
                Card(title: "Messages for others",
                     footer: "Other devices can see delivery details such as device IDs and timing. The messages stay encrypted.") {
                    ToggleRow(icon: "clock", "Help deliver messages for others",
                              detail: "Hold encrypted messages for up to seven days and pass them on later.",
                              isOn: Binding(get: { carrier.enabled }, set: { enabled in
                        apply { self.carrier = try await model.engine.call("set_carrier", ["enabled": enabled]) }
                    })).disabled(!carrier.available && !carrier.enabled)
                    ValueRow(icon: "tray", title: "Held for delivery",
                             value: usage(carrier.heldBytes, of: carrier.capacityBytes))
                    ToggleRow(icon: "arrow.triangle.swap", "Forward live traffic",
                              detail: resources.relayAvailable ? "Use this device as a hop while connected." : "Unavailable on this network.",
                              isOn: Binding(get: { resources.relay }, set: { value in
                        change(["relay": value])
                    }), showsDivider: false).disabled(!resources.relayAvailable && !resources.relay)
                }
                Card(title: "Encrypted files for others",
                     footer: "This limit applies only to files held for other people. Files from your own chats are separate.") {
                    CardRow(icon: "externaldrive", title: "Storage limit") {
                        Picker("Storage limit", selection: Binding(get: { resources.cacheMiB }, set: { limit in
                            change(["cacheMiB": limit])
                        })) {
                            Text("Off").tag(0)
                            ForEach(Set([64, 256, 1024, resources.cacheMiB]).sorted().filter { $0 > 0 }, id: \.self) { limit in
                                Text(verbatim: size(limit * 1_048_576)).tag(limit)
                            }
                        }
                        .labelsHidden().pickerStyle(.menu).disabled(!resources.cacheAvailable)
                        .accessibilityIdentifier("cacheLimit")
                    }
                    ValueRow(icon: "doc", title: "In use", value: size(resources.usedBytes), showsDivider: false)
                }
                if carrier.enabled || resources.relay || resources.cacheMiB > 0 {
                    Button("Turn off all three", role: .destructive) { stopping = true }
                        .buttonStyle(SecondaryButtonStyle(destructive: true))
                        .accessibilityIdentifier("stopHelping")
                } else {
                    Label("This device isn’t helping with delivery for others.", systemImage: "checkmark.circle")
                        .accessibilityIdentifier("helpingStopped")
                        .mycelType(Theme.Typo.preview).foregroundStyle(Theme.ink2)
                }
            } else if failure == nil { MycelLoader(scale: .small).frame(maxWidth: .infinity) }
        }
        .disabled(busy)
        .settingsTitle("Forwarding and storage")
        .task { await load() }
        .confirmationDialog("Stop helping with delivery?", isPresented: $stopping, titleVisibility: .visible) {
            Button("Stop helping", role: .destructive) {
                apply {
                    // Keep the response to each write, even if the second fails.
                    if carrier?.enabled == true || carrier?.available == true {
                        self.carrier = try await model.engine.call("set_carrier", ["enabled": false])
                    }
                    var args: [String: Any] = ["relay": false]
                    if resources?.cacheAvailable == true { args["cacheMiB"] = 0 }
                    self.resources = try await model.engine.call("set_resource_settings", args)
                }
            }
            Button("Cancel", role: .cancel) {}
        } message: {
            Text("Stop carrying messages, forwarding live traffic and storing encrypted files for others. You can still send and receive your own messages.")
        }
    }

    private func size(_ bytes: Int) -> String {
        let format = ByteCountFormatter()
        format.countStyle = .binary
        format.allowsNonnumericFormatting = false
        return format.string(fromByteCount: Int64(bytes))
    }

    private func usage(_ bytes: Int, of total: Int) -> String {
        String(localized: "\(size(bytes)) of \(size(total))")
    }

    private func load() async {
        failure = nil
        do {
            resources = try await model.engine.call("resource_settings")
            carrier = try await model.engine.call("carrier_status")
        } catch { failure = error.localizedDescription }
    }

    private func change(_ args: [String: Any]) {
        apply { resources = try await model.engine.call("set_resource_settings", args) }
    }

    private func apply(_ change: @escaping @MainActor () async throws -> Void) {
        guard !busy else { return }
        busy = true
        failure = nil
        Task {
            defer { busy = false }
            do { try await change() } catch { failure = error.localizedDescription }
        }
    }
}

private struct MutedConversations: View {
    @EnvironmentObject private var model: ChatsModel
    @State private var restored: Set<String> = []

    private var chats: [Chat] {
        model.chats.filter { !$0.isSelfChat && !$0.request && (model.preferences.get($0).muted || restored.contains($0.stableID)) }
    }

    var body: some View {
        Page {
            Card(title: "Muted chats",
                 footer: "Muting applies on this device. To mute a new chat, open its chat info.") {
                let visible = chats
                if visible.isEmpty {
                    CardRow(icon: "bell", title: "No muted chats", showsDivider: false)
                }
                ForEach(visible) { chat in
                    let muted = model.preferences.get(chat).muted
                    CardRow(icon: muted ? "bell.slash" : "bell", verbatim: chat.title,
                            detail: model.preferences.get(chat).archived ? String(localized: "Archived") : nil,
                            showsDivider: chat.id != visible.last?.id) {
                        Button(muted ? "Unmute" : "Mute") {
                            restored.insert(chat.stableID)
                            model.update(chat) { $0.muted = !muted }
                        }
                        .buttonStyle(SecondaryButtonStyle())
                        .accessibilityLabel(muted ? Text("Unmute \(chat.title)") : Text("Mute \(chat.title)"))
                    }
                }
            }
        }
        .settingsTitle("Muted chats")
    }
}
