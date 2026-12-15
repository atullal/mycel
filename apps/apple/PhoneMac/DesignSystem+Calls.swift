import SwiftUI

// Components for the call screen and the in-call bar.

/// A round call button. Large ones (64) carry a label underneath (Paper: Mute, Camera, End
/// call); compact ones sit in the in-call bar, a small circle inside a full hit area.
struct CallButton: View {
    enum Role { case neutral, on, danger, accept }
    enum Size {
        case large, compact
        var diameter: CGFloat { self == .large ? MycelTokens.Sizes.callButton : 28 }
    }
    let icon: String
    let title: LocalizedStringKey
    var role: Role = .neutral
    var size: Size = .large
    let action: () -> Void
    @Environment(\.isEnabled) private var enabled
    @Environment(\.dynamicTypeSize) private var typeSize
    @ScaledMetric(relativeTo: .title2) private var largeGlyph: CGFloat = 24
    @ScaledMetric(relativeTo: .caption) private var compactGlyph: CGFloat = 12

    init(icon: String, title: LocalizedStringKey, role: Role = .neutral, size: Size = .large, action: @escaping () -> Void) {
        self.icon = icon
        self.title = title
        self.role = role
        self.size = size
        self.action = action
    }

    var body: some View {
        Button(action: action) {
            VStack(spacing: Theme.Space.s) {
                Image(systemName: icon)
                    .font(.system(size: size == .large ? min(largeGlyph, 30) : min(compactGlyph, 16), weight: .semibold))
                    .foregroundStyle(ink)
                    .frame(width: size.diameter, height: size.diameter)
                    .background(fill, in: Circle())
                    .accessibilityHidden(true)
                if size == .large {
                    // At accessibility sizes the label wraps under a wider slot, so the
                    // centres of neighbouring buttons stay 180 apart (CallScreen).
                    Text(title).mycelType(Theme.Typo.meta).foregroundStyle(Theme.onBlack3)
                        .multilineTextAlignment(.center)
                        .lineLimit(typeSize.isAccessibilitySize ? 3 : 1)
                        .fixedSize(horizontal: false, vertical: true)
                }
            }
            .frame(minWidth: size == .large ? 64 : Theme.Size.hitTarget, minHeight: size == .large ? 64 : Theme.Size.hitTarget)
            .frame(width: size == .large && typeSize.isAccessibilitySize ? CallButton.accessibleSlot : nil)
            .opacity(enabled ? 1 : 0.4)
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .accessibilityLabel(Text(title))
        .help(Text(title))
        .mycelHover()
    }

    /// The slot each large button takes at accessibility text sizes (centres 180 apart with
    /// `accessibleGap` between).
    static let accessibleSlot: CGFloat = 164
    static let accessibleGap: CGFloat = 16

    private var fill: Color {
        switch role {
        case .neutral: size == .large ? Theme.onBlackFill : Theme.raised
        case .on: Color.white
        // Large buttons sit on the black call screen: on-black tokens (SCREENS.md §7).
        case .danger: size == .large ? Theme.OnBlack.danger : Theme.danger
        case .accept: size == .large ? Theme.OnBlack.callAccept : Theme.callAccept
        }
    }
    private var ink: Color {
        switch role {
        case .neutral: size == .large ? Color.white : Theme.accent
        case .on: Color.black
        case .danger, .accept: Color.white
        }
    }
}

/// Talking time that ticks every second between the core's updates.
struct CallClock: View {
    let call: PhoneCall
    var format: (String) -> Text = { Text(verbatim: $0) }
    @State private var anchor = (ms: 0, at: Date())

    var body: some View {
        TimelineView(.periodic(from: .now, by: 1)) { context in
            format(CallClock.text(ms: elapsed(at: context.date))).monospacedDigit()
        }
        .onChange(of: call.durationMs, initial: true) { _, value in anchor = (value, Date()) }
    }

    private func elapsed(at date: Date) -> Int {
        guard call.state == "active" else { return call.durationMs }
        return anchor.ms + max(0, Int(date.timeIntervalSince(anchor.at) * 1000))
    }

    static func text(ms: Int) -> String {
        let seconds = max(0, ms / 1000)
        let (h, m, s) = (seconds / 3600, seconds / 60 % 60, seconds % 60)
        return h > 0 ? String(format: "%d:%02d:%02d", h, m, s) : String(format: "%02d:%02d", m, s)
    }
}

/// A person's first name for short labels ("Sam is on another call"), from the system's
/// name parser so it follows the locale's name order; the whole name when it can't tell.
enum PersonName {
    static func first(_ name: String, fallback: String? = nil) -> String {
        let trimmed = name.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !trimmed.isEmpty else { return fallback ?? name }
        let formatter = PersonNameComponentsFormatter()
        if let parts = formatter.personNameComponents(from: trimmed), let given = parts.givenName, !given.isEmpty {
            return given
        }
        return trimmed
    }
}
