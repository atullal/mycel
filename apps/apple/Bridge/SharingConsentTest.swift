import Foundation

@main
struct SharingConsentTest {
    static func main() throws {
        let name = "Shared\n\u{202E}Laptop\u{2069}"
        let linked = (1...7).map { SharingDevice(id: String($0), name: name, role: "companion", state: "linked") }
        var picker = SharingConsent()
        picker.load(linked + [
            SharingDevice(id: "8", name: name, role: "owner", state: "linked"),
            SharingDevice(id: "9", name: name, role: "companion", state: "granting"),
            SharingDevice(id: "10", name: name, role: "companion", state: "revoking")
        ])
        precondition(picker.available.map(\.id) == linked.map(\.id))
        precondition(picker.available[0].displayName == "Shared Laptop")
        precondition(picker.selected.isEmpty && picker.confirmationIDs == nil)

        let decoder = JSONDecoder()
        let empty = try decoder.decode(SharingPreview.self, from: Data(#"{"step":"accept","name":"Ana","devices":[]}"#.utf8))
        picker.toggle("1")
        picker.begin(empty, code: "first")
        precondition(picker.requiresDevice && picker.confirmationIDs == nil)
        picker.toggle("8")
        precondition(picker.confirmationIDs == nil)
        for device in linked { picker.toggle(device.id) }
        precondition(picker.atLimit && picker.confirmationIDs == ["1", "2", "3", "4", "5", "6"])
        picker.toggle("3")
        picker.toggle("7")
        precondition(picker.confirmationIDs == ["1", "2", "4", "5", "6", "7"])
        picker.clear()
        precondition(picker.selected.isEmpty && picker.review == nil && picker.code.isEmpty)

        let other = try decoder.decode(SharingPreview.self, from: Data(#"{"step":"accept","name":"Ana","devices":[{"id":"A","name":"Laptop"}]}"#.utf8))
        picker.begin(other, code: "second")
        precondition(!picker.requiresDevice && picker.confirmationIDs == [])
        for step in [SharingPreview.Step.authorize, .finish] {
            picker.begin(empty, code: "new")
            picker.toggle("1")
            picker.begin(SharingPreview(step: step, name: "Ana", devices: other.devices, ownDevices: [linked[0]]), code: "signed")
            picker.toggle("2")
            precondition(picker.selected.isEmpty && picker.confirmationIDs == [])
            picker.begin(SharingPreview(step: step, name: "Ana", devices: other.devices, ownDevices: nil), code: "missing-list")
            precondition(picker.confirmationIDs == nil)
        }
        let unknown = Data(#"{"step":"unknown","name":"Ana","devices":[]}"#.utf8)
        precondition((try? decoder.decode(SharingPreview.self, from: unknown)) == nil)
        print("Private chat consent checks passed")
    }
}
