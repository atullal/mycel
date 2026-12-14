import SwiftUI
#if os(macOS)
import AppKit
#endif

// Connection settings and the network details behind them (Paper: Connection
// preferences, Apply network mode, Advanced networking, Available paths,
// Connected people, Relaying and addresses, Connection mode reset notice).

/// The result of `network_status` (crates/mycel-node/src/api.rs NetworkStatus).
struct MycelNetwork: Decodable, Equatable {
    struct Link: Decodable, Equatable, Hashable {
        let kind: String
        let label: String?
        let active: Bool
        let detail: String?
        let peers: Int
    }
    struct Mesh: Decodable, Equatable {
        let via: String
        let viaName: String
        let hops: Int
        let gateway: Bool
    }
    struct Person: Decodable, Equatable, Identifiable {
        let id: String
        let name: String
        let online: Bool
        let via: String?
        let available: [String]
        let mesh: Mesh?
    }
    struct Relay: Decodable, Equatable {
        let relaying: Bool
        let clients: Int
        let relays: [String]
        let metered: Bool
    }
    let mode: String
    let nextMode: String
    let onlinePeers: [String]
    let nearbyPeers: Int
    let addresses: [String]
    let links: [Link]
    let peers: [Person]
    let relay: Relay?
}

/// The two modes a person can choose. `local` (loopback) exists only for tests.
enum ConnectionMode: String, CaseIterable, Identifiable {
    case internet, lan
    var id: String { rawValue }
    var title: String { self == .internet ? String(localized: "Any network") : String(localized: "Local only") }
    var detail: String {
        self == .internet ? "Use the internet and nearby devices." : "Use nearby connections, including Wi-Fi and Bluetooth."
    }
    /// Wording used after the saved choice couldn't be read (Paper: Connection mode reset notice).
    var resetDetail: String { self == .internet ? "Include internet connections." : "Nearby devices can still connect." }
    var question: String { self == .internet ? "Use any available connection?" : "Use local connections only?" }
    static func title(for raw: String) -> String {
        switch raw {
        case "internet": "any available connection"
        case "lan": "local connections only"
        default: "this device only"
        }
    }
}

enum PathName {
    /// Plain words for a path kind (crates/mycel-net/src/link.rs PathKind).
    static func of(_ kind: String, label: String? = nil) -> String {
        switch kind {
        case "network": "Local Wi-Fi"
        case "peerWifi": "Peer-to-peer Wi-Fi"
        case "bluetooth": "Bluetooth"
        case "relay": "Internet relay"
        case "wifiDirect": "Wi-Fi Direct"
        case "uwb": "Ultra-wideband"
        case "ieee802154": "Low-power radio"
        case "ethernet": "Cable"
        case "mesh": "Mesh"
        default: label ?? "Other connection"
        }
    }

    /// How Mycel reaches this person right now, in a short phrase.
    static func route(_ person: MycelNetwork.Person) -> String {
        if let mesh = person.mesh, person.via == "mesh" || person.via == nil {
            if mesh.gateway { return "Through \(mesh.viaName) and the internet" }
            if mesh.hops > 2 { return "Through \(mesh.viaName), \(mesh.hops) hops" }
            return "Through \(mesh.viaName)"
        }
        switch person.via {
        case "network": return person.available.contains("network") ? "Local Wi-Fi" : "Direct internet connection"
        case "relay": return "Through an internet relay"
        case "peerWifi": return "Peer-to-peer Wi-Fi"
        case "bluetooth": return "Nearby on Bluetooth"
        case let kind?: return of(kind)
        case nil:
            if let first = person.available.first { return of(first) }
            return person.online ? "Connected" : "Not connected"
        }
    }
}

/// Keeps one `network_status` result fresh while any network screen is visible.
@MainActor
final class NetworkMonitor: ObservableObject {
    @Published private(set) var status: MycelNetwork?
    @Published var error: String?

    func load(_ model: ChatsModel) async {
        do {
            let latest: MycelNetwork = try await model.engine.call("network_status")
            if latest != status { status = latest }
            error = nil
        } catch { self.error = error.localizedDescription }
    }

    /// Polls every two seconds until the calling view's task is cancelled.
    func watch(_ model: ChatsModel, every seconds: Double = 2) async {
        while !Task.isCancelled {
            await load(model)
            try? await Task.sleep(nanoseconds: UInt64(seconds * 1_000_000_000))
        }
    }

    func setMode(_ mode: ConnectionMode, model: ChatsModel) async throws {
        let network: MycelNetwork = try await model.engine.call("set_network_mode", ["mode": mode.rawValue])
        status = network
        model.backgroundDelivery.networkChanged(network, model: model)
    }
}

enum AppRestart {
    #if os(macOS)
    /// Quits and opens Mycel again, so a new connection mode takes effect.
    static func relaunch() {
        let pid = ProcessInfo.processInfo.processIdentifier
        let task = Process()
        task.executableURL = URL(fileURLWithPath: "/bin/sh")
        task.arguments = ["-c", "while kill -0 \(pid) 2>/dev/null; do sleep 0.2; done; /usr/bin/open \"$0\"",
                          Bundle.main.bundlePath]
        try? task.run()
        NSApp.terminate(nil)
    }
    #endif
}

// MARK: - Network details

struct NetworkDetailsView: View {
    @EnvironmentObject private var model: ChatsModel
    @ObservedObject var monitor: NetworkMonitor

    var body: some View {
        Page {
            if let network = monitor.status {
                Card {
                    ValueRow(icon: "person.2", title: "Connected peers", value: "\(network.onlinePeers.count)")
                    ValueRow(icon: "dot.radiowaves.left.and.right", title: "Nearby devices", value: "\(network.nearbyPeers)", showsDivider: false)
                }
                Card {
                    NavigationLink { AvailablePathsView(monitor: monitor) } label: {
                        LinkRow(icon: "wifi", title: "Available paths")
                    }.buttonStyle(.plain)
                    NavigationLink { ConnectedPeopleView(monitor: monitor) } label: {
                        LinkRow(icon: "person.2", title: "Connected people")
                    }.buttonStyle(.plain)
                    NavigationLink { RelayingView(monitor: monitor) } label: {
                        LinkRow(icon: "arrow.left.arrow.right", title: "Relaying and addresses", showsDivider: false)
                    }.buttonStyle(.plain)
                }
            } else { PageLoader() }
        }
        .settingsTitle("Network details")
        .task { await monitor.watch(model) }
    }
}

struct AvailablePathsView: View {
    @EnvironmentObject private var model: ChatsModel
    @ObservedObject var monitor: NetworkMonitor

    private struct Row: Identifiable { let id: String; let title, value: String; let detail: String?; let good: Bool }

    private func rows(_ n: MycelNetwork) -> [Row] {
        var rows: [Row] = []
        let localOn = n.mode != "local"
        let onWifi = n.peers.filter { $0.available.contains("network") }.count
        rows.append(Row(id: "network", title: "Local Wi-Fi",
                        value: !localOn ? "Off" : onWifi > 0 ? "\(onWifi) connected" : "Available",
                        detail: nil, good: localOn))
        for link in n.links where link.kind != "network" {
            let value = link.active ? (link.peers > 0 ? "\(link.peers) connected" : "Available") : "Off"
            rows.append(Row(id: link.kind + (link.label ?? ""), title: PathName.of(link.kind, label: link.label),
                            value: value, detail: link.active ? nil : link.detail, good: link.active))
        }
        let relayed = n.peers.contains { $0.via == "relay" }
        let relayValue = n.mode != "internet" ? "Off" : relayed ? "Connected" : "Available"
        rows.append(Row(id: "relay", title: "Internet relay", value: relayValue,
                        detail: n.mode != "internet" ? "Turn on Any available connection to use the internet." : nil,
                        good: n.mode == "internet"))
        let meshed = n.peers.contains { $0.mesh != nil }
        rows.append(Row(id: "mesh", title: "Mesh", value: meshed ? "Connected" : "Available",
                        detail: "Other nearby Mycel devices pass encrypted messages along.", good: true))
        return rows
    }

    var body: some View {
        Page {
            if let network = monitor.status {
                let all = rows(network)
                Card(footer: "Mycel picks the fastest path that works and switches when one stops.") {
                    ForEach(all) { row in
                        ValueRow(icon: "point.3.connected.trianglepath.dotted", verbatim: row.title, value: row.value, detail: row.detail,
                                 valueTint: row.good ? Theme.ink2 : Theme.ink3, showsDivider: row.id != all.last?.id)
                    }
                }
            } else { PageLoader() }
        }
        .settingsTitle("Available paths")
        .task { await monitor.watch(model) }
    }
}

struct ConnectedPeopleView: View {
    @EnvironmentObject private var model: ChatsModel
    @ObservedObject var monitor: NetworkMonitor

    var body: some View {
        Page {
            if let network = monitor.status {
                let online = network.peers.filter(\.online)
                let recent = network.peers.filter { !$0.online }
                if network.peers.isEmpty {
                    EmptyState(symbol: "person.2", title: "No one connected",
                               message: "People appear here while Mycel can reach their devices.")
                        .frame(maxWidth: .infinity)
                }
                if !online.isEmpty { people(online, title: recent.isEmpty ? nil : "Connected") }
                if !recent.isEmpty { people(recent, title: "Recently connected") }
            } else { PageLoader() }
        }
        .settingsTitle("Connected people")
        .task { await monitor.watch(model) }
    }

    private func people(_ list: [MycelNetwork.Person], title: LocalizedStringKey?) -> some View {
        Card(title: title) {
            ForEach(list) { person in
                NavigationLink { PersonPathsView(monitor: monitor, id: person.id) } label: {
                    PersonRow(id: person.id, name: person.name, detail: PathName.route(person),
                              showsDivider: person.id != list.last?.id) { Disclosure() }
                }.buttonStyle(.plain)
            }
        }
    }
}

/// Avatar, name and one line of detail, like the Paper people lists.
struct PersonRow<Trailing: View>: View {
    let id: String
    let name: String
    var detail: String? = nil
    var showsDivider = true
    @ViewBuilder var trailing: Trailing
    var body: some View {
        VStack(spacing: 0) {
            HStack(spacing: Theme.Space.m) {
                Avatar(key: id, size: 36)
                VStack(alignment: .leading, spacing: 2) {
                    Text(name).font(Theme.name).foregroundStyle(Theme.ink).lineLimit(1)
                    if let detail { Text(detail).font(Theme.meta).foregroundStyle(Theme.ink2).lineLimit(2) }
                }
                Spacer(minLength: Theme.Space.s)
                trailing
            }
            .padding(.horizontal, Theme.Space.m).padding(.vertical, Theme.Space.s)
            .contentShape(Rectangle())
            if showsDivider {
                Rectangle().fill(Theme.lineSoft).frame(height: 1).padding(.leading, Theme.Space.m + 36 + Theme.Space.m)
            }
        }
    }
}

struct PersonPathsView: View {
    @EnvironmentObject private var model: ChatsModel
    @ObservedObject var monitor: NetworkMonitor
    let id: String

    var body: some View {
        let person = monitor.status?.peers.first { $0.id == id }
        Page {
            if let person {
                HStack(spacing: Theme.Space.m) {
                    Avatar(key: person.id, size: 48)
                    VStack(alignment: .leading, spacing: 2) {
                        Text(person.name).mycelType(Theme.Typo.emptyTitle).foregroundStyle(Theme.ink)
                        HStack(spacing: Theme.Space.xs) {
                            if person.online { StatusDot(color: Theme.online) }
                            Text(person.online ? "Connected" : "Not connected right now")
                                .font(Theme.meta).foregroundStyle(Theme.ink2)
                        }
                    }
                }
                Card {
                    ValueRow(icon: "arrow.triangle.branch", title: "In use", value: PathName.route(person), showsDivider: !person.available.isEmpty)
                    ForEach(person.available, id: \.self) { kind in
                        ValueRow(icon: "point.3.connected.trianglepath.dotted", verbatim: PathName.of(kind), value: "Available", showsDivider: kind != person.available.last)
                    }
                }
            } else if monitor.status != nil {
                EmptyState(symbol: "person.crop.circle.badge.questionmark", title: "Not connected",
                           message: "There’s no live connection to this device.").frame(maxWidth: .infinity)
            } else { PageLoader() }
        }
        .settingsTitle(verbatim: person?.name ?? String(localized: "Connection"))
        .task { await monitor.watch(model) }
    }
}

struct RelayingView: View {
    @EnvironmentObject private var model: ChatsModel
    @ObservedObject var monitor: NetworkMonitor

    var body: some View {
        Page {
            if let network = monitor.status {
                let relay = network.relay
                let gateway = network.peers.compactMap(\.mesh).first { $0.gateway }
                if let relay, relay.relaying, relay.clients > 0 {
                    PageIntro("This device forwards encrypted traffic for \(relay.clients) devices that can’t connect directly. It can’t read it.")
                } else {
                    PageIntro("This device can forward encrypted traffic for nearby devices. It can’t read it.")
                }
                Card {
                    ValueRow(icon: "globe", title: "Internet relay", value: relayValue(network),
                             detail: relay?.metered == true ? "This device is on mobile data, so it doesn't carry other people's traffic." : nil)
                    ValueRow(icon: "arrow.left.arrow.right", title: "Relayed through", value: relay.map { $0.relays.isEmpty ? "No one" : $0.relays.joined(separator: ", ") } ?? "No one")
                    ValueRow(icon: "network", title: "Local gateway", value: gateway.map { "Through \($0.viaName)" } ?? "Not in use",
                             showsDivider: false)
                }
                Card(title: "Listening on", footer: "Addresses on this device's networks. Other devices use them to connect directly.") {
                    if network.addresses.isEmpty {
                        CardRow(icon: "network", title: "No addresses yet", showsDivider: false)
                    }
                    ForEach(network.addresses, id: \.self) { address in
                        VStack(spacing: 0) {
                            HStack {
                                Text(address).font(Theme.body.monospaced()).foregroundStyle(Theme.ink)
                                    .textSelection(.enabled)
                                Spacer(minLength: Theme.Space.s)
                                Button { mycelCopy(address) } label: { Image(systemName: "doc.on.doc") }
                                    .buttonStyle(QuietIconButtonStyle()).help("Copy address").accessibilityLabel("Copy address")
                            }
                            .padding(.horizontal, Theme.Space.m).padding(.vertical, Theme.Space.xs)
                            if address != network.addresses.last {
                                Rectangle().fill(Theme.lineSoft).frame(height: 1).padding(.leading, Theme.Space.m)
                            }
                        }
                    }
                }
            } else { PageLoader() }
        }
        .settingsTitle("Relaying and addresses")
        .task { await monitor.watch(model) }
    }

    private func relayValue(_ network: MycelNetwork) -> String {
        guard network.mode == "internet" else { return "Off" }
        guard let relay = network.relay else { return "Unavailable" }
        if relay.relaying { return relay.clients > 0 ? "Relaying for \(relay.clients)" : "Ready" }
        return relay.metered ? "Off on mobile data" : "Unavailable"
    }
}

/// Shown before any request can start the Rust runtime on a new installation.
struct InitialNetworkChoice: View {
    @EnvironmentObject private var model: ChatsModel
    @Environment(\.dynamicTypeSize) private var typeSize
    @State private var selection: ConnectionMode = .internet
    @State private var opening = false
    @State private var failure: String?

    var body: some View {
        GeometryReader { bounds in
            ScrollView {
                VStack(spacing: Theme.Space.xl) {
                    Spacer(minLength: 0)
                    MycelLockup(height: 72, onBlack: true)
                    Text("How should Mycel connect?")
                        .mycelType(Theme.Typo.display).foregroundStyle(Color.white)
                        .multilineTextAlignment(.center).accessibilityAddTraits(.isHeader)
                    VStack(spacing: Theme.Space.m) {
                        option(.internet, symbol: "globe", title: "Any network",
                               detail: "Reach people over the internet and nearby, even through other devices.")
                        option(.lan, symbol: "dot.radiowaves.left.and.right", title: "Local only",
                               detail: "Connect over local Wi-Fi and Bluetooth. Mycel won’t use the internet for messaging or discovery.")
                    }
                    Text("You can change this later in Settings.")
                        .mycelType(Theme.Typo.meta).foregroundStyle(Theme.onBlack2)
                        .multilineTextAlignment(.center)
                    if let failure {
                        Text(verbatim: failure).mycelType(Theme.Typo.body)
                            .foregroundStyle(Color(fixed: MycelTokens.danger.dark))
                    }
                    Spacer(minLength: 0)
                    Button(action: begin) {
                        if opening { MycelLoader(scale: .small) } else { Text("Continue") }
                    }
                    .buttonStyle(PrimaryButtonStyle(fullWidth: true, onBlack: true))
                    .keyboardShortcut(.defaultAction)
                    .accessibilityIdentifier("networkContinue")
                }
                .disabled(opening)
                .frame(maxWidth: 420)
                .padding(Theme.Space.xl)
                .frame(maxWidth: .infinity, minHeight: bounds.size.height)
            }
            .scrollBounceBehavior(.basedOnSize)
        }
        .background(Theme.brandGround.ignoresSafeArea())
        .environment(\.colorScheme, .dark)
    }

    private func option(_ mode: ConnectionMode, symbol: String, title: LocalizedStringKey,
                        detail: LocalizedStringKey) -> some View {
        Button {
            selection = mode
            failure = nil
        } label: {
            HStack(alignment: .top, spacing: Theme.Space.m) {
                if !typeSize.isAccessibilitySize {
                    Image(systemName: symbol).font(.body.weight(.medium))
                        .foregroundStyle(Theme.OnBlack.accent).frame(width: 24).accessibilityHidden(true)
                }
                VStack(alignment: .leading, spacing: Theme.Space.xs) {
                    Text(title).mycelType(Theme.Typo.name).foregroundStyle(Color.white)
                    Text(detail).mycelType(Theme.Typo.preview).foregroundStyle(Theme.onBlack2)
                        .fixedSize(horizontal: false, vertical: true)
                }
                Spacer(minLength: 0)
                ChoiceMark(selected: selection == mode)
            }
            .multilineTextAlignment(.leading).padding(Theme.Space.l)
            .background(Theme.onBlackFill, in: RoundedRectangle(cornerRadius: Theme.Radius.card))
            .overlay(RoundedRectangle(cornerRadius: Theme.Radius.card)
                .strokeBorder(Theme.OnBlack.accent.opacity(selection == mode ? 0.8 : 0), lineWidth: 1.5))
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .accessibilityElement(children: .combine)
        .accessibilityAddTraits(selection == mode ? .isSelected : [])
        .accessibilityIdentifier("networkChoice." + mode.rawValue)
    }

    private func begin() {
        guard !opening else { return }
        opening = true
        Task {
            do { try await model.begin(selection) }
            catch { failure = error.localizedDescription; opening = false }
        }
    }
}
