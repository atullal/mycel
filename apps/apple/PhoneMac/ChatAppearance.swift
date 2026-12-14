import SwiftUI

/// A conversation-local override for outgoing messages. System contrast and theme
/// changes are resolved by SwiftUI. Navigation, avatars and received messages keep
/// the app palette.
struct OutgoingPalette: Equatable {
    let choice: String
    let dark: Bool
    let increased: Bool

    private func color(_ role: String, _ fallback: Color) -> Color {
        MycelChatColors.color(choice, role, dark: dark, fallback: fallback)
    }

    var fill: Color { color("mine", Theme.mine) }
    var top: Color { color("mine-top", Theme.mineTop) }
    var bottom: Color { color("mine-bottom", Theme.mineBottom) }
    var ink: Color { color("mine-ink", Theme.mineInk) }
    var meta: Color { increased ? Theme.mineMeta : color("mine-meta", Theme.mineMeta) }
    var delivered: Color { increased ? Theme.mineDelivered : color("mine-delivered", Theme.mineDelivered) }
    var read: Color { increased ? Theme.mineRead : color("mine-read", Theme.mineRead) }
}

private enum OutgoingPaletteKey: EnvironmentKey {
    static let defaultValue = OutgoingPalette(choice: "", dark: false, increased: false)
}

extension EnvironmentValues {
    var outgoingPalette: OutgoingPalette {
        get { self[OutgoingPaletteKey.self] }
        set { self[OutgoingPaletteKey.self] = newValue }
    }
}

struct ChatColorModifier: ViewModifier {
    let choice: String?
    @Environment(\.colorScheme) private var scheme
    @Environment(\.colorSchemeContrast) private var contrast

    func body(content: Content) -> some View {
        content.environment(\.outgoingPalette, OutgoingPalette(choice: choice ?? "", dark: scheme == .dark,
                                                               increased: contrast == .increased))
    }
}

struct ChatAppearance: View {
    let chat: Chat
    @EnvironmentObject private var model: ChatsModel
    @Environment(\.colorScheme) private var scheme
    @Environment(\.outgoingPalette) private var palette

    static func title(_ choice: String?) -> String {
        switch choice {
        case "petrol": String(localized: "Petrol")
        case "cranberry": String(localized: "Cranberry")
        case "pine": String(localized: "Pine")
        case "periwinkle": String(localized: "Periwinkle")
        default: String(localized: "Use default")
        }
    }

    private var selection: String {
        guard let id = model.preferences.get(chat).messageColor, MycelChatColors.choices.contains(id) else { return "" }
        return id
    }

    var body: some View {
        ScrollView {
            VStack(spacing: Theme.Space.l) {
                preview
                Card(footer: "This color applies only to this chat on this device.") {
                    ForEach([""] + MycelChatColors.choices, id: \.self) { option($0) }
                }
            }
            .padding(Theme.Space.l)
            .frame(maxWidth: 520)
            .frame(maxWidth: .infinity)
        }
    }

    private var preview: some View {
        VStack(alignment: .trailing, spacing: Theme.Space.xs) {
            Text("Your messages look like this.")
                .mycelType(Theme.Typo.body).foregroundStyle(palette.ink)
                .fixedSize(horizontal: false, vertical: true)
            HStack(spacing: 4) {
                Text(Date.now, style: .time).mycelType(Theme.Typo.meta).foregroundStyle(palette.meta)
                if !chat.isSelfChat { DeliveryTick(delivery: "read", tint: palette.meta) }
            }
            .accessibilityHidden(true)
        }
        .padding(.horizontal, Theme.Space.m).padding(.vertical, Theme.Space.s)
        .background { MineFill(shape: RoundedRectangle(cornerRadius: Theme.Radius.bubble, style: .continuous)) }
        .frame(maxWidth: .infinity, alignment: .trailing)
        .coordinateSpace(name: ChatColumn.space)
        .accessibilityIdentifier("chatColorPreview")
    }

    private func option(_ id: String) -> some View {
        let selected = selection == id
        return Button {
            model.update(chat) { $0.messageColor = id.isEmpty ? nil : id }
        } label: {
            CardRow(verbatim: Self.title(id), showsDivider: id != MycelChatColors.choices.last) {
                if selected { Image(systemName: "checkmark").foregroundStyle(Theme.accentHover) }
                if id.isEmpty {
                    Image(systemName: "arrow.counterclockwise").frame(width: 24, height: 24).foregroundStyle(Theme.ink2)
                } else {
                    Circle().fill(MycelChatColors.color(id, "mine", dark: scheme == .dark, fallback: Theme.mine))
                        .frame(width: 24, height: 24).overlay { Circle().strokeBorder(Theme.ink3.opacity(0.45)) }
                }
            }
        }
        .buttonStyle(.plain)
        .accessibilityLabel(Text(verbatim: Self.title(id)))
        .accessibilityIdentifier("chatColor." + (id.isEmpty ? "default" : id))
        .accessibilityAddTraits(selected ? .isSelected : [])
    }
}
