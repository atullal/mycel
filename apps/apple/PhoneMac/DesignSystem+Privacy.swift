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
            Text("Step \(current) of \(total)").font(Theme.caption).foregroundStyle(Theme.ink3)
        }
        .accessibilityElement(children: .ignore)
        .accessibilityLabel("Step \(current) of \(total)")
    }
}

/// A short message under a screen's content: neutral or an error.
struct StatusLine: View {
    let text: String
    var isError = false
    var body: some View {
        Text(text).font(Theme.meta).foregroundStyle(isError ? Theme.danger : Theme.ink2)
            .fixedSize(horizontal: false, vertical: true).padding(.horizontal, Theme.Space.xs)
    }
}

/// A trailing "Details" disclosure inside a card, for raw values.
struct DetailsDisclosure<Content: View>: View {
    var title = "Details"
    @State private var open = false
    @ViewBuilder var content: Content
    var body: some View {
        VStack(alignment: .leading, spacing: 0) {
            Button { withAnimation(.easeOut(duration: 0.15)) { open.toggle() } } label: {
                HStack {
                    Text(title).font(Theme.body).foregroundStyle(Theme.ink2)
                    Spacer()
                    Image(systemName: "chevron.right").font(.system(size: 11, weight: .semibold))
                        .foregroundStyle(Theme.ink3).rotationEffect(.degrees(open ? 90 : 0))
                }
                .padding(.horizontal, Theme.Space.m).padding(.vertical, 10).contentShape(Rectangle())
            }.buttonStyle(.plain)
            if open {
                VStack(alignment: .leading, spacing: Theme.Space.s) { content }
                    .padding(.horizontal, Theme.Space.m).padding(.bottom, Theme.Space.m)
            }
        }
    }
}

/// Toggle styled for a CardRow trailing slot.
struct RowToggle: View {
    var label = ""
    @Binding var isOn: Bool
    var body: some View {
        Toggle(isOn: $isOn) { EmptyView() }.toggleStyle(MycelToggleStyle()).fixedSize()
            .accessibilityLabel(label)
    }
}
