import Foundation

struct SharingDevice: Decodable, Identifiable {
    let id, name: String
    let role, state: String?

    // Device names are supplied by their owners. Keep them on one logical
    // line so they cannot add a second line resembling the device ID.
    static func displayName(_ name: String) -> String {
        let text = String(name.unicodeScalars.filter { !$0.properties.isBidiControl })
        let clean = text.split(whereSeparator: \.isWhitespace).joined(separator: " ")
        return clean.isEmpty ? String(localized: "Unnamed device") : clean
    }
    var displayName: String { Self.displayName(name) }
}

struct SharingPreview: Decodable {
    enum Step: String, Decodable { case accept, authorize, finish }
    let step: Step
    let name: String
    let devices: [SharingDevice]
    let ownDevices: [SharingDevice]?
    var displayName: String { SharingDevice.displayName(name) }
}

/// The recipient chooses local companions only while accepting an offer.
/// Later steps display both signed lists and cannot replace either selection.
struct SharingConsent {
    private(set) var available: [SharingDevice] = []
    private(set) var selected: Set<String> = []
    private(set) var review: SharingPreview?
    private(set) var code = ""

    mutating func load(_ devices: [SharingDevice]) {
        clear()
        available = devices.filter { $0.role == "companion" && $0.state == "linked" }
    }

    mutating func clear() {
        selected.removeAll()
        review = nil
        code = ""
    }

    mutating func begin(_ preview: SharingPreview, code: String) {
        clear()
        review = preview
        self.code = code
    }

    var requiresDevice: Bool { review?.step == .accept && review?.devices.isEmpty == true }
    var atLimit: Bool { selected.count >= 6 }

    mutating func toggle(_ id: String) {
        guard review == nil || review?.step == .accept, available.contains(where: { $0.id == id }) else { return }
        if selected.remove(id) == nil && !atLimit { selected.insert(id) }
    }

    /// nil means the current step cannot be submitted. An empty offer is
    /// allowed because the recipient can add their own device instead.
    var confirmationIDs: [String]? {
        guard let review, !code.isEmpty else { return nil }
        switch review.step {
        case .accept:
            return requiresDevice && selected.isEmpty ? nil : selected.sorted()
        case .authorize, .finish:
            guard let own = review.ownDevices, !own.isEmpty || !review.devices.isEmpty else { return nil }
            return []
        }
    }
}
