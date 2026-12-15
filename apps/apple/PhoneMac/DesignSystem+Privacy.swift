import SwiftUI
import UniformTypeIdentifiers

/// Copies text to the system pasteboard; on iPhone it stays on this device and expires.
func mycelCopy(_ text: String, expiresAfter seconds: TimeInterval = 300) {
    #if os(iOS)
    UIPasteboard.general.setItems([[UTType.plainText.identifier: text]], options: [
        .localOnly: true, .expirationDate: Date().addingTimeInterval(seconds)
    ])
    #else
    NSPasteboard.general.clearContents()
    NSPasteboard.general.setString(text, forType: .string)
    #endif
}

/// "Step 2 of 3" with a row of segments.
struct StepIndicator: View {
    let current: Int
    let total: Int
    var body: some View {
        VStack(alignment: .leading, spacing: Theme.Space.s) {
            HStack(spacing: Theme.Space.xs) {
                ForEach(1...total, id: \.self) { index in
                    Capsule().fill(index <= current ? Theme.accent : Theme.selected).frame(height: 4)
                }
            }
            Text("Step \(current) of \(total)").mycelType(Theme.Typo.meta).foregroundStyle(Theme.ink3)
        }
        .accessibilityElement(children: .ignore)
        .accessibilityLabel(Text("Step \(current) of \(total)"))
    }
}

/// A short message under a screen's content: neutral or an error.
struct StatusLine: View {
    let text: String
    var isError = false
    var body: some View {
        Text(text).mycelType(Theme.Typo.meta).foregroundStyle(isError ? Theme.danger : Theme.ink2)
            .fixedSize(horizontal: false, vertical: true).padding(.horizontal, Theme.Space.xs)
    }
}

/// A trailing "Details" disclosure inside a card, for raw values.
struct DetailsDisclosure<Content: View>: View {
    var title: LocalizedStringKey = "Details"
    @State private var open = false
    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    @ViewBuilder var content: Content
    var body: some View {
        VStack(alignment: .leading, spacing: 0) {
            Button { withAnimation(reduceMotion ? nil : .easeOut(duration: 0.15)) { open.toggle() } } label: {
                HStack {
                    Text(title).mycelType(Theme.Typo.body).foregroundStyle(Theme.ink2)
                    Spacer()
                    Disclosure().rotationEffect(.degrees(open ? 90 : 0))
                }
                .padding(.horizontal, Theme.Space.m).padding(.vertical, 10)
                .frame(minHeight: Theme.Size.hitTarget).contentShape(Rectangle())
            }
            .buttonStyle(.plain)
            .accessibilityValue(open ? Text("Expanded") : Text("Collapsed"))
            if open {
                VStack(alignment: .leading, spacing: Theme.Space.s) { content }
                    .padding(.horizontal, Theme.Space.m).padding(.bottom, Theme.Space.m)
            }
        }
    }
}

/// A toggle for a CardRow trailing slot, where the row has more than a label. Prefer
/// `ToggleRow`, where the whole row is the toggle. `label` names it for VoiceOver and
/// Voice Control and is required.
struct RowToggle: View {
    let label: Text
    @Binding var isOn: Bool
    init(label: LocalizedStringKey, isOn: Binding<Bool>) { self.label = Text(label); _isOn = isOn }
    init(verbatim label: String, isOn: Binding<Bool>) { self.label = Text(verbatim: label); _isOn = isOn }
    var body: some View {
        Toggle(isOn: $isOn) { EmptyView() }
            .toggleStyle(MycelToggleStyle()).fixedSize()
            .accessibilityLabel(label)
    }
}
