import SwiftUI

struct LocalDiagnostics: View {
    @EnvironmentObject private var model: ChatsModel
    @State private var summary: [(String, String)] = []
    @State private var report = ""
    @State private var copied = false
    @State private var loading = false

    // Read only presence from this collection. Its members are peer IDs and
    // have no place in a copyable report.
    private struct PeerPresence: Decodable {
        let any: Bool
        init(from decoder: Decoder) throws { any = try !decoder.unkeyedContainer().isAtEnd }
    }
    private struct Network: Decodable { let mode: String; let nearbyPeers: UInt32; let onlinePeers: PeerPresence }
    private struct Carrier: Decodable { let available, enabled: Bool; let heldBundles: UInt64 }

    var body: some View {
        Page {
            HStack(spacing: Theme.Space.m) {
                MycelMark(size: 40)
                VStack(alignment: .leading, spacing: 2) {
                    Text("Mycel").mycelType(Theme.Typo.emptyTitle).foregroundStyle(Theme.ink)
                    Text("Version \(version("CFBundleShortVersionString")) (\(version("CFBundleVersion")))")
                        .font(Theme.meta).foregroundStyle(Theme.ink2)
                }
            }
            Card(title: "Status", footer: "Everything here is generated on this device. Nothing is sent anywhere.") {
                if loading && summary.isEmpty {
                    HStack { Spacer(); MycelLoader(scale: .small); Spacer() }.padding(Theme.Space.l)
                }
                ForEach(Array(summary.enumerated()), id: \.offset) { index, row in
                    CardRow(icon: row.0 == "System" ? "desktopcomputer" : row.0 == "Network" ? "globe" : "info.circle",
                            verbatim: row.0, showsDivider: index < summary.count - 1) {
                        Text(row.1).font(Theme.body).foregroundStyle(Theme.ink2)
                    }
                }
            }
            Card(title: "Diagnostics") {
                DetailsDisclosure(title: "Details to copy") {
                    Text(report).font(.system(size: 12, design: .monospaced)).foregroundStyle(Theme.ink2).textSelection(.enabled)
                }
                HStack {
                    Button(copied ? "Copied" : "Copy diagnostics") {
                        mycelCopy(report); copied = true
                    }.buttonStyle(PrimaryButtonStyle()).disabled(report.isEmpty || loading)
                    Button("Refresh") { Task { await load() } }.buttonStyle(SecondaryButtonStyle()).disabled(loading)
                    Spacer()
                }.padding(Theme.Space.m)
            }
        }
        .navigationTitle("Diagnostics").task { await load() }
    }

    private func version(_ key: String) -> String {
        let value = Bundle.main.object(forInfoDictionaryKey: key) as? String ?? ""
        guard !value.isEmpty, value.count <= 24, value.utf8.allSatisfy({ (48...57).contains($0) || $0 == 46 }) else { return "unknown" }
        return value
    }

    private func load() async {
        guard !loading else { return }
        loading = true
        defer { loading = false }
        let os = ProcessInfo.processInfo.operatingSystemVersion
        #if os(macOS)
        let platform = "macOS"
        #else
        let platform = UIDevice.current.userInterfaceIdiom == .pad ? "iPadOS" : "iOS"
        #endif
        let system = platform + " \(os.majorVersion).\(os.minorVersion).\(os.patchVersion)"
        var rows = ["Mycel " + version("CFBundleShortVersionString") + " (" + version("CFBundleVersion") + ")", system]
        var shown = [("System", system)]
        if let network: Network = try? await model.engine.call("network_status") {
            let mode = ["local": "loopback only", "lan": "local network only", "internet": "local and internet"][network.mode] ?? "unknown"
            let friendly = ["local": "This device only", "lan": "Nearby only", "internet": "Nearby and internet"][network.mode] ?? "Unknown"
            rows.append("Network: " + mode)
            rows.append("Connected peers: " + (network.onlinePeers.any ? "present" : "none"))
            rows.append("Nearby peers: " + (network.nearbyPeers > 0 ? "present" : "none"))
            shown.append(("Connection", friendly))
            shown.append(("People online", network.onlinePeers.any ? "Some" : "None"))
            shown.append(("People nearby", network.nearbyPeers > 0 ? "Some" : "None"))
        } else { rows.append("Network: unavailable"); shown.append(("Connection", "Unavailable")) }
        if let carrier: Carrier = try? await model.engine.call("carrier_status") {
            let queue = !carrier.available ? "unavailable" : !carrier.enabled ? "off" : carrier.heldBundles > 0 ? "waiting items" : "empty"
            rows.append("Delivery queue: " + queue)
            shown.append(("Helping deliver messages", !carrier.available ? "Unavailable" : carrier.enabled ? "On" : "Off"))
        } else { rows.append("Delivery queue: unavailable") }
        report = rows.joined(separator: "\n")
        summary = shown
        copied = false
    }
}
