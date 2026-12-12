import SwiftUI

/// One device found nearby (`list_nearby`, crates/mycel-node/src/api.rs NearbyPeer).
private struct NearbyPerson: Decodable, Identifiable, Equatable {
    let id: String
    let name: String
    let isContact: Bool
}

/// People nearby (Paper: Nearby discovery). Lists Mycel devices within reach, grouped by
/// how they were found, with an Add button for people who aren't contacts yet.
/// `onUseCode` opens the add-with-a-code flow; without it the row pushes FriendInviteView.
struct NearbyRoot: View {
    var onUseCode: (() -> Void)? = nil
    @EnvironmentObject private var model: ChatsModel
    @State private var people: [NearbyPerson] = []
    @State private var network: MycelNetwork?
    @State private var loaded = false
    @State private var adding: Set<String> = []
    @State private var status: String?
    @State private var failed = false

    private enum Reach: String, CaseIterable {
        case wifi = "On the same Wi-Fi", bluetooth = "Nearby on Bluetooth", other = "Nearby"
    }

    private func group(of person: NearbyPerson) -> Reach {
        let paths = network?.peers.first { $0.id == person.id }?.available ?? []
        if paths.contains("network") || paths.contains("ethernet") { return .wifi }
        if paths.contains("bluetooth") && paths.allSatisfy({ $0 == "bluetooth" || $0 == "mesh" }) { return .bluetooth }
        return .other
    }

    @Environment(\.pageGround) private var ground
    @State private var query = ""

    private var shown: [NearbyPerson] {
        let text = query.trimmingCharacters(in: .whitespacesAndNewlines)
        let list = text.isEmpty ? people : people.filter { $0.name.localizedCaseInsensitiveContains(text) }
        return list.sorted { ($0.isContact ? 1 : 0, $0.name) < ($1.isContact ? 1 : 0, $1.name) }
    }

    /// The host's NearbyPanel: the looking rings, one sentence, search, then people
    /// grouped by how they were found, with Add for anyone not yet a contact.
    var body: some View {
        Page {
            VStack(alignment: .leading, spacing: Theme.Space.m) {
                ScanRings().frame(maxWidth: .infinity).frame(height: 64)
                PanelHelp(network?.mode == "local"
                          ? "This device is in local-only mode, so it isn’t looking for anyone on the network."
                          : "Find people using Mycel nearby, on the same network or over a direct radio link where this device has one. No internet needed.")
                if !people.isEmpty {
                    HStack(spacing: Theme.Space.s) {
                        Image(systemName: "magnifyingglass").font(.system(size: 15)).foregroundStyle(Theme.ink3)
                        TextField("Search names", text: $query).textFieldStyle(.plain).font(.system(size: 15))
                            .accessibilityLabel("Search nearby people")
                    }
                    .padding(.horizontal, Theme.Space.m).frame(minHeight: 44)
                    .background(Theme.field, in: RoundedRectangle(cornerRadius: Theme.Radius.row, style: .continuous))
                    .overlay(RoundedRectangle(cornerRadius: Theme.Radius.row, style: .continuous).strokeBorder(Theme.line))
                }
            }
            if !loaded {
                PageLoader(label: "Looking for people nearby")
            } else if people.isEmpty {
                if network?.mode != "local" {
                    Text("Nobody nearby right now. Keep Mycel open on both devices to find each other.")
                        .font(.system(size: 13.5)).foregroundStyle(Theme.ink2).fixedSize(horizontal: false, vertical: true)
                }
            } else if shown.isEmpty {
                Text("No nearby people match “\(query.trimmingCharacters(in: .whitespaces))”.")
                    .font(.system(size: 13.5)).foregroundStyle(Theme.ink2)
            } else {
                ForEach(Reach.allCases, id: \.self) { group in
                    let members = shown.filter { self.group(of: $0) == group }
                    if !members.isEmpty {
                        VStack(alignment: .leading, spacing: 0) {
                            Text(group.rawValue).font(.system(size: 13, weight: .semibold)).foregroundStyle(Theme.ink3)
                                .padding(.bottom, 6).accessibilityAddTraits(.isHeader)
                            ForEach(members) { person in
                                HStack(spacing: Theme.Space.m) {
                                    Avatar(key: person.id, name: person.name, size: 36, presence: .nearby, ring: ground)
                                    VStack(alignment: .leading, spacing: 1) {
                                        Text(person.name).font(.system(size: 14.5, weight: .medium)).foregroundStyle(Theme.ink)
                                            .lineLimit(1)
                                        Text(person.isContact ? "In your contacts" : "Not in your contacts")
                                            .font(.system(size: 12.5)).foregroundStyle(Theme.ink3)
                                    }
                                    Spacer(minLength: Theme.Space.s)
                                    action(for: person)
                                }
                                .padding(.horizontal, 10).padding(.vertical, Theme.Space.s).frame(minHeight: 52)
                                .modifier(SidebarRowBackground(selected: false))
                            }
                        }
                        .padding(.horizontal, -10)
                    }
                }
            }
            Group {
                if let onUseCode {
                    Button(action: onUseCode) { Text("Use a code instead") }
                } else if let profile = model.profile {
                    NavigationLink { FriendInviteView(profile: profile, startOn: .enter) } label: {
                        Text("Use a code instead")
                    }
                }
            }
            .buttonStyle(.plain).font(.system(size: 13, weight: .semibold)).foregroundStyle(Theme.accent)
            if let hint = radioHint { StatusLine(text: hint) }
            if let status { StatusLine(text: status, isError: failed) }
        }
        .settingsTitle("People nearby")
        .task { await poll() }
    }

    /// Why a nearby radio isn't working, when the core says ("Bluetooth is off").
    private var radioHint: String? {
        guard let network else { return nil }
        if network.mode == "local" { return "Nearby discovery is off on this device." }
        let reasons = network.links.filter { !$0.active }.compactMap(\.detail)
        return reasons.isEmpty ? nil : reasons.joined(separator: " ")
    }

    @ViewBuilder private func action(for person: NearbyPerson) -> some View {
        if adding.contains(person.id) {
            MycelLoader(scale: .small)
        } else if person.isContact {
            Button("Message") { message(person) }.buttonStyle(HostButtonStyle(quiet: true, small: true))
        } else {
            Button("Add") { add(person) }.buttonStyle(HostButtonStyle(small: true))
                .accessibilityLabel("Add \(person.name)")
        }
    }

    private func poll() async {
        while !Task.isCancelled {
            do {
                let found: [NearbyPerson] = try await model.engine.call("list_nearby")
                let latest: MycelNetwork? = try? await model.engine.call("network_status")
                if found != people { withAnimation(.easeOut(duration: 0.2)) { people = found } }
                if latest != network { network = latest }
            } catch {
                failed = true
                status = error.localizedDescription
            }
            loaded = true
            try? await Task.sleep(nanoseconds: 2_000_000_000)
        }
    }

    private func add(_ person: NearbyPerson) {
        adding.insert(person.id)
        status = nil
        Task {
            defer { adding.remove(person.id) }
            do {
                let friend: Friend = try await model.engine.call("add_nearby_contact", ["id": person.id])
                try await model.refresh()
                people = people.map { $0.id == person.id ? NearbyPerson(id: $0.id, name: friend.name, isContact: true) : $0 }
                failed = false
                status = "Added \(friend.name). You can message them now."
            } catch {
                failed = true
                status = error.localizedDescription
            }
        }
    }

    private func message(_ person: NearbyPerson) {
        guard let friend = model.friends.first(where: { $0.id == person.id }) else { return }
        Task {
            do { try await model.openChat(friend) } catch {
                failed = true
                status = error.localizedDescription
            }
        }
    }
}

/// The looking rings at the top of Nearby (host `.p-scan`): ochre circles widening from a
/// dot, the one place the app moves on its own. Still under Reduce Motion.
private struct ScanRings: View {
    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    var body: some View {
        TimelineView(.animation(minimumInterval: 1 / 30, paused: reduceMotion)) { time in
            let t = time.date.timeIntervalSinceReferenceDate
            ZStack {
                if !reduceMotion {
                    ForEach(0..<3) { index in
                        let progress = ((t + Double(index) * 1.2) / 3.6).truncatingRemainder(dividingBy: 1)
                        // cubic-bezier(0.2, 0.6, 0.3, 1), roughly: fast out, slow settle.
                        let eased = 1 - pow(1 - progress, 2.4)
                        Circle().strokeBorder(Theme.nearby, lineWidth: 1.5)
                            .frame(width: 14, height: 14)
                            .scaleEffect(1 + 6 * eased)
                            .opacity(0.9 * (1 - progress))
                    }
                }
                Circle().fill(Theme.nearby).frame(width: 12, height: 12)
            }
        }
        .accessibilityHidden(true)
    }
}
