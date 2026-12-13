import SwiftUI

// Components shared by the settings, connection and nearby screens.

/// A one-of-several choice inside a Card (Paper: Appearance, Connection settings).
struct ChoiceRow: View {
    let title: String
    var detail: String? = nil
    let selected: Bool
    var showsDivider = true
    let action: () -> Void

    var body: some View {
        Button(action: action) {
            VStack(spacing: 0) {
                HStack(spacing: Theme.Space.m) {
                    VStack(alignment: .leading, spacing: 2) {
                        Text(title).font(Theme.bodyStrong).foregroundStyle(Theme.ink)
                        if let detail {
                            Text(detail).font(Theme.meta).foregroundStyle(Theme.ink2)
                                .fixedSize(horizontal: false, vertical: true)
                        }
                    }
                    Spacer(minLength: Theme.Space.s)
                    ChoiceMark(selected: selected)
                }
                .padding(.horizontal, Theme.Space.m).padding(.vertical, 11)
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
    var body: some View {
        ZStack {
            Circle().fill(selected ? Theme.accent : Theme.field)
            Circle().strokeBorder(selected ? Theme.accent : Theme.line, lineWidth: 1)
            if selected {
                Image(systemName: "checkmark").font(.system(size: 10, weight: .bold)).foregroundStyle(Theme.onAccent)
            }
        }
        .frame(width: 20, height: 20)
        .accessibilityHidden(true)
    }
}

/// A row in a Card that opens another screen when used as a NavigationLink or Button label.
struct LinkRow: View {
    var icon: String? = nil
    let title: String
    var detail: String? = nil
    var value: String? = nil
    var showsDivider = true
    var body: some View {
        CardRow(icon: icon, title: title, detail: detail, showsDivider: showsDivider) {
            HStack(spacing: Theme.Space.s) {
                if let value { Text(value).font(Theme.meta).foregroundStyle(Theme.ink2) }
                Disclosure()
            }
        }
        .contentShape(Rectangle())
    }
}

/// An action row (DESIGN.md §7.11): icon tile, label in accent, optional detail line, no
/// chevron and no trailing control. It does something in place ("Restart Mycel").
struct ActionRow: View {
    let icon: String
    let title: String
    var detail: String? = nil
    var showsDivider = true
    let action: () -> Void
    var body: some View {
        Button(action: action) {
            HStack(spacing: Theme.Space.m) {
                SettingsIconTile(symbol: icon)
                VStack(alignment: .leading, spacing: 2) {
                    Text(title).mycelType(Theme.Typo.body).foregroundStyle(Theme.accent)
                    if let detail {
                        Text(detail).mycelType(Theme.Typo.meta).foregroundStyle(Theme.ink2)
                            .fixedSize(horizontal: false, vertical: true)
                    }
                }
                Spacer(minLength: 0)
            }
            .padding(.horizontal, Theme.Space.l)
            .padding(.vertical, detail == nil ? 0 : 10)
            .frame(minHeight: Theme.Size.settingsRow)
            .contentShape(Rectangle())
            .overlay(alignment: .bottom) {
                if showsDivider {
                    Rectangle().fill(Theme.lineSoft).frame(height: 1)
                        .padding(.leading, Theme.Space.l + SettingsIconTile.size + Theme.Space.m)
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
    let title: String
    let value: String
    var detail: String? = nil
    var valueTint: Color = Theme.ink2
    var showsDivider = true
    var body: some View {
        CardRow(icon: icon, title: title, detail: detail, showsDivider: showsDivider) {
            Text(value).font(Theme.meta).foregroundStyle(valueTint).multilineTextAlignment(.trailing)
        }
        .accessibilityElement(children: .combine)
    }
}

/// The status heading at the top of a screen: an icon, a strong line and one sentence
/// (Paper: "Notifications are allowed", "Using local connections").
struct SettingsHeading: View {
    let icon: String
    let title: String
    var message: String? = nil
    var tint: Color = Theme.accent
    var body: some View {
        VStack(alignment: .leading, spacing: Theme.Space.s) {
            HStack(spacing: Theme.Space.m) {
                Image(systemName: icon).font(.system(size: 16, weight: .semibold)).foregroundStyle(tint)
                    .frame(width: 22)
                Text(title).font(Theme.display(22)).foregroundStyle(Theme.ink)
            }
            if let message {
                Text(message).font(Theme.body).foregroundStyle(Theme.ink2)
                    .fixedSize(horizontal: false, vertical: true)
            }
        }
        .accessibilityElement(children: .combine)
    }
}

/// One sentence under a screen title explaining what the screen shows.
struct PageIntro: View {
    let text: String
    var body: some View {
        Text(text).font(Theme.body).foregroundStyle(Theme.ink2).fixedSize(horizontal: false, vertical: true)
            .padding(.horizontal, Theme.Space.xs)
    }
}

/// A centred loader for a screen that is still reading from Mycel.
struct PageLoader: View {
    var label = "Loading"
    var body: some View {
        HStack { Spacer(); MycelLoader(label: label); Spacer() }.padding(.top, Theme.Space.xxl)
    }
}

extension View {
    /// Navigation title for a settings screen: inline on iPhone so the content leads.
    func settingsTitle(_ title: String) -> some View {
        #if os(iOS)
        // A solid bar, so scrolled rows never run under the title (no glass on our content).
        return navigationTitle(title).navigationBarTitleDisplayMode(.inline)
            .toolbarBackground(Theme.ground, for: .navigationBar)
            .toolbarBackground(.visible, for: .navigationBar)
        #else
        return navigationTitle(title)
        #endif
    }
}
