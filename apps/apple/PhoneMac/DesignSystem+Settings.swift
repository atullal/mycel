import SwiftUI

// Components shared by the settings, connection and nearby screens.

/// A one-of-several choice inside a Card (Paper: Connection settings).
struct ChoiceRow: View {
    let title: Text
    var detail: Text? = nil
    let selected: Bool
    var showsDivider = true
    let action: () -> Void

    init(title: LocalizedStringKey, detail: LocalizedStringKey? = nil, selected: Bool, showsDivider: Bool = true,
         action: @escaping () -> Void) {
        self.title = Text(title)
        self.detail = detail.map { Text($0) }
        self.selected = selected
        self.showsDivider = showsDivider
        self.action = action
    }
    init(verbatim title: String, detail: String? = nil, selected: Bool, showsDivider: Bool = true,
         action: @escaping () -> Void) {
        self.title = Text(verbatim: title)
        self.detail = detail.map { Text(verbatim: $0) }
        self.selected = selected
        self.showsDivider = showsDivider
        self.action = action
    }

    var body: some View {
        Button(action: action) {
            VStack(spacing: 0) {
                HStack(spacing: Theme.Space.m) {
                    VStack(alignment: .leading, spacing: 2) {
                        title.mycelType(Theme.Typo.name).foregroundStyle(Theme.ink)
                        if let detail {
                            detail.mycelType(Theme.Typo.meta).foregroundStyle(Theme.ink2)
                                .fixedSize(horizontal: false, vertical: true)
                        }
                    }
                    Spacer(minLength: Theme.Space.s)
                    ChoiceMark(selected: selected)
                }
                .padding(.horizontal, Theme.Space.m).padding(.vertical, 11)
                .frame(minHeight: Theme.Size.hitTarget)
                .contentShape(Rectangle())
                if showsDivider {
                    Rectangle().fill(Theme.lineSoft).frame(height: 1).padding(.leading, Theme.Space.m)
                }
            }
        }
        .buttonStyle(GroupRowButtonStyle())
        .accessibilityElement(children: .combine)
        .accessibilityAddTraits(selected ? [.isButton, .isSelected] : .isButton)
    }
}

/// The filled check or empty circle at the end of a ChoiceRow.
struct ChoiceMark: View {
    let selected: Bool
    @ScaledMetric(relativeTo: .body) private var side: CGFloat = 20
    var body: some View {
        ZStack {
            Circle().fill(selected ? Theme.accent : Theme.field)
            Circle().strokeBorder(selected ? Theme.accent : Theme.line, lineWidth: 1)
            if selected {
                Image(systemName: "checkmark").font(.system(size: side * 0.5, weight: .bold)).foregroundStyle(Theme.onAccent)
            }
        }
        .frame(width: side, height: side)
        .accessibilityHidden(true)
    }
}

/// A row in a Card that opens another screen when used as a NavigationLink or Button label.
struct LinkRow: View {
    var icon: String? = nil
    let title: Text
    var detail: Text? = nil
    var value: String? = nil
    var showsDivider = true

    init(icon: String? = nil, title: LocalizedStringKey, detail: LocalizedStringKey? = nil, value: String? = nil,
         showsDivider: Bool = true) {
        self.icon = icon
        self.title = Text(title)
        self.detail = detail.map { Text($0) }
        self.value = value
        self.showsDivider = showsDivider
    }
    init(icon: String? = nil, verbatim title: String, detail: String? = nil, value: String? = nil, showsDivider: Bool = true) {
        self.icon = icon
        self.title = Text(verbatim: title)
        self.detail = detail.map { Text(verbatim: $0) }
        self.value = value
        self.showsDivider = showsDivider
    }

    var body: some View {
        CardRow(icon: icon, titleText: title, detailText: detail, showsDivider: showsDivider) {
            HStack(spacing: Theme.Space.s) {
                if let value { Text(value).mycelType(Theme.Typo.meta).foregroundStyle(Theme.ink2) }
                Disclosure()
            }
        }
        .contentShape(Rectangle())
    }
}

/// An action row (DESIGN.md §7.11): a glyph, label in accent, optional detail line, no
/// chevron and no trailing control. It does something in place ("Restart Mycel").
struct ActionRow: View {
    let icon: String
    let title: Text
    var detail: Text? = nil
    var showsDivider = true
    /// Label in `danger`, for an action that destroys data (Erase this profile).
    var destructive = false
    let action: () -> Void

    init(icon: String, title: LocalizedStringKey, detail: LocalizedStringKey? = nil, showsDivider: Bool = true,
         destructive: Bool = false, action: @escaping () -> Void) {
        self.icon = icon
        self.title = Text(title)
        self.detail = detail.map { Text($0) }
        self.showsDivider = showsDivider
        self.destructive = destructive
        self.action = action
    }

    var body: some View {
        Button(action: action) {
            HStack(spacing: Theme.Space.m) {
                SettingsIcon(symbol: icon)
                VStack(alignment: .leading, spacing: 2) {
                    title.mycelType(Theme.Typo.body).foregroundStyle(destructive ? Theme.danger : Theme.accent)
                    if let detail {
                        detail.mycelType(Theme.Typo.meta).foregroundStyle(Theme.ink2)
                            .fixedSize(horizontal: false, vertical: true)
                    }
                }
                Spacer(minLength: 0)
            }
            .padding(.horizontal, Theme.Space.l)
            .padding(.vertical, detail == nil ? Theme.Space.xs : 10)
            .frame(minHeight: Theme.Size.settingsRow)
            .contentShape(Rectangle())
            .overlay(alignment: .bottom) {
                if showsDivider {
                    Rectangle().fill(Theme.lineSoft).frame(height: 1)
                        .padding(.leading, Theme.Space.l + SettingsIcon.size + Theme.Space.m)
                }
            }
        }
        .buttonStyle(GroupRowButtonStyle())
        .accessibilityElement(children: .combine)
        .accessibilityAddTraits(.isButton)
    }
}

/// A label and a plain value in a Card (Paper: Network details, Available paths).
struct ValueRow: View {
    var icon: String? = nil
    let title: Text
    let value: String
    var detail: String? = nil
    var valueTint: Color = Theme.ink2
    var showsDivider = true

    init(icon: String? = nil, title: LocalizedStringKey, value: String, detail: String? = nil,
         valueTint: Color = Theme.ink2, showsDivider: Bool = true) {
        self.icon = icon
        self.title = Text(title)
        self.value = value
        self.detail = detail
        self.valueTint = valueTint
        self.showsDivider = showsDivider
    }
    init(icon: String? = nil, verbatim title: String, value: String, detail: String? = nil,
         valueTint: Color = Theme.ink2, showsDivider: Bool = true) {
        self.icon = icon
        self.title = Text(verbatim: title)
        self.value = value
        self.detail = detail
        self.valueTint = valueTint
        self.showsDivider = showsDivider
    }

    var body: some View {
        CardRow(icon: icon, titleText: title, detailText: detail.map { Text(verbatim: $0) }, showsDivider: showsDivider) {
            Text(value).mycelType(Theme.Typo.meta).foregroundStyle(valueTint).multilineTextAlignment(.trailing)
        }
        .accessibilityElement(children: .combine)
    }
}

/// The status heading at the top of a screen: an icon, a strong line and one sentence
/// (Paper: "Notifications are allowed", "Using local connections").
struct SettingsHeading: View {
    let icon: String
    let title: Text
    var message: Text? = nil
    var tint: Color = Theme.accent
    @ScaledMetric(relativeTo: .title3) private var glyph: CGFloat = 16

    init(icon: String, title: LocalizedStringKey, message: LocalizedStringKey? = nil, tint: Color = Theme.accent) {
        self.icon = icon
        self.title = Text(title)
        self.message = message.map { Text($0) }
        self.tint = tint
    }
    init(icon: String, titleText: Text, messageText: Text? = nil, tint: Color = Theme.accent) {
        self.icon = icon
        self.title = titleText
        self.message = messageText
        self.tint = tint
    }

    var body: some View {
        VStack(alignment: .leading, spacing: Theme.Space.s) {
            HStack(spacing: Theme.Space.m) {
                Image(systemName: icon).font(.system(size: glyph, weight: .semibold)).foregroundStyle(tint)
                    .frame(minWidth: 22)
                title.mycelType(Theme.Typo.emptyTitle).foregroundStyle(Theme.ink)
            }
            if let message {
                message.mycelType(Theme.Typo.body).foregroundStyle(Theme.ink2)
                    .fixedSize(horizontal: false, vertical: true)
            }
        }
        .accessibilityElement(children: .combine)
    }
}

/// One sentence under a screen title explaining what the screen shows.
struct PageIntro: View {
    let text: Text
    init(_ text: LocalizedStringKey) { self.text = Text(text) }
    init(text: Text) { self.text = text }
    var body: some View {
        text.mycelType(Theme.Typo.body).foregroundStyle(Theme.ink2).fixedSize(horizontal: false, vertical: true)
            .padding(.horizontal, Theme.Space.xs)
    }
}

/// A centred loader for a screen that is still reading from Mycel.
struct PageLoader: View {
    var label: String = String(localized: "Loading")
    var body: some View {
        HStack { Spacer(); MycelLoader(label: label); Spacer() }.padding(.top, Theme.Space.xxl)
    }
}

extension View {
    /// Navigation title for a settings screen: inline everywhere in a stack, so titles
    /// never jump between large and inline. The system bar keeps its material and its
    /// soft scroll edge (hig-audit, iPhone › Settings).
    func settingsTitle(_ title: LocalizedStringKey) -> some View {
        #if os(iOS)
        return navigationTitle(title).navigationBarTitleDisplayMode(.inline)
        #else
        return navigationTitle(title)
        #endif
    }
    func settingsTitle(verbatim title: String) -> some View {
        #if os(iOS)
        return navigationTitle(Text(verbatim: title)).navigationBarTitleDisplayMode(.inline)
        #else
        return navigationTitle(Text(verbatim: title))
        #endif
    }
}
