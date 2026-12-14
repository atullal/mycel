import SwiftUI

// Components for the chat details panel, groups and delivery devices.

/// A round quick action with a label under it (Paper: Chat details "Audio", "Video", "Search").
struct DetailsQuickAction: View {
    let icon: String
    let title: String
    var on = false
    let action: () -> Void
    @Environment(\.isEnabled) private var enabled

    var body: some View {
        Button(action: action) {
            VStack(spacing: Theme.Space.s) {
                Image(systemName: icon).font(.system(size: 16, weight: .medium))
                    .foregroundStyle(on ? Theme.onAccent : Theme.accent)
                    .frame(width: 42, height: 42)
                    .background(on ? Theme.accent : Theme.accentSoft, in: Circle())
                Text(title).mycelType(Theme.Typo.bubbleMeta.weight(.medium)).foregroundStyle(Theme.ink).lineLimit(1)
            }
            .frame(minWidth: 56)
            .opacity(enabled ? 1 : 0.45)
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .accessibilityLabel(title)
    }
}

/// The small caption above a field or list (Paper: "Group name", "Choose members").
struct DetailsFieldLabel: View {
    let text: String
    init(_ text: String) { self.text = text }
    var body: some View {
        Text(text).font(Theme.meta.weight(.semibold)).foregroundStyle(Theme.ink2)
    }
}

/// A person in a list: picture, name, a short detail and a trailing slot.
struct MemberRow<Trailing: View>: View {
    let key: String
    let name: String
    var detail: String? = nil
    var size: CGFloat = 34
    var showsDivider = true
    /// The name the avatar's initials come from, when the row shows another label ("You").
    var avatarName: String? = nil
    @ViewBuilder var trailing: Trailing

    var body: some View {
        VStack(spacing: 0) {
            HStack(spacing: Theme.Space.m) {
                PersonAvatar(id: key, name: avatarName ?? name, size: size)
                VStack(alignment: .leading, spacing: 2) {
                    Text(name).font(Theme.name).foregroundStyle(Theme.ink).lineLimit(1)
                    if let detail { Text(detail).font(Theme.meta).foregroundStyle(Theme.ink2).lineLimit(1) }
                }
                Spacer(minLength: Theme.Space.s)
                trailing
            }
            .padding(.horizontal, Theme.Space.m).padding(.vertical, Theme.Space.s)
            .contentShape(Rectangle())
            if showsDivider {
                Rectangle().fill(Theme.lineSoft).frame(height: 1)
                    .padding(.leading, Theme.Space.m + size + Theme.Space.m)
            }
        }
    }
}

extension MemberRow where Trailing == EmptyView {
    init(key: String, name: String, detail: String? = nil, size: CGFloat = 34, showsDivider: Bool = true) {
        self.init(key: key, name: name, detail: detail, size: size, showsDivider: showsDivider) { EmptyView() }
    }
}

/// A row in a Card that does something destructive or final (Leave group, Block).
struct DetailsActionRow: View {
    let icon: String
    let title: String
    var destructive = false
    var showsDivider = true
    let action: () -> Void
    var body: some View {
        Button(action: action) {
            VStack(spacing: 0) {
                HStack(spacing: Theme.Space.m) {
                    Image(systemName: icon).font(.system(size: 13, weight: .semibold))
                        .foregroundStyle(destructive ? Theme.danger : Theme.accent).frame(width: 26, height: 26)
                    Text(title).font(Theme.body).foregroundStyle(destructive ? Theme.danger : Theme.ink)
                    Spacer()
                }
                .padding(.horizontal, Theme.Space.m).padding(.vertical, 10)
                .contentShape(Rectangle())
                if showsDivider {
                    Rectangle().fill(Theme.lineSoft).frame(height: 1)
                        .padding(.leading, Theme.Space.m + 26 + Theme.Space.m)
                }
            }
        }
        .buttonStyle(.plain)
    }
}

/// A short task in a small sheet: serif title, close button, content, one main button
/// (Paper: Rename group, Add people, Add a device).
struct DetailsDialog<Content: View>: View {
    let title: String
    var message: String? = nil
    @ViewBuilder var content: Content
    @Environment(\.dismiss) private var dismiss

    var body: some View {
        VStack(alignment: .leading, spacing: Theme.Space.l) {
            HStack(alignment: .firstTextBaseline) {
                Text(title).mycelType(Theme.Typo.emptyTitle).foregroundStyle(Theme.ink)
                Spacer()
                Button { dismiss() } label: { Image(systemName: "xmark") }
                    .buttonStyle(QuietIconButtonStyle())
                    .keyboardShortcut(.cancelAction)
                    .accessibilityLabel("Close")
            }
            if let message {
                Text(message).font(Theme.body).foregroundStyle(Theme.ink2).fixedSize(horizontal: false, vertical: true)
            }
            content
        }
        .padding(Theme.Space.xl)
        #if os(macOS)
        .frame(width: 400)
        #else
        .frame(maxHeight: .infinity, alignment: .top)
        .presentationDetents([.medium, .large])
        #endif
        .background(Theme.surface)
    }
}

/// The header row of a pushed details page: back chevron and title (Paper: "‹ Members").
struct DetailsPageHeader: View {
    let title: String
    var back: (() -> Void)? = nil
    var done: (() -> Void)? = nil
    var close: (() -> Void)? = nil

    /// The details column's header (host .mx-panel-head): serif heading, close button, the same
    /// height as the conversation header so both hairlines line up.
    var body: some View {
        VStack(spacing: 0) {
            HStack(spacing: Theme.Space.xs) {
                if let back {
                    Button(action: back) { Label("Back", systemImage: "chevron.left") }
                        .buttonStyle(HeaderIconButtonStyle())
                        .padding(.leading, -Theme.Space.s)
                }
                Text(title).mycelType(Theme.Typo.emptyTitle).foregroundStyle(Theme.ink).lineLimit(1)
                    .accessibilityAddTraits(.isHeader)
                Spacer(minLength: Theme.Space.s)
                if let done {
                    Button("Done", action: done).font(Theme.name).foregroundStyle(Theme.accent).buttonStyle(.plain)
                }
                if let close {
                    Button(action: close) { Label("Close details", systemImage: "xmark") }
                        .buttonStyle(HeaderIconButtonStyle())
                        .help("Close (Esc)")
                }
            }
            .padding(.leading, 20).padding(.trailing, 10)
            .frame(minHeight: Theme.chatHeaderHeight)
            Hairline()
        }
    }
}
