import SwiftUI

// Components for the call screen and the in-call bar.

/// A round call button. Large ones carry a label underneath (Paper: Mute, Camera, End call);
/// compact ones sit in the in-call bar.
struct CallButton: View {
    enum Role { case neutral, on, danger, accept }
    enum Size {
        case large, compact
        var diameter: CGFloat { self == .large ? MycelTokens.Sizes.callButton : 26 }
        var glyph: CGFloat { self == .large ? 24 : 11 }
    }
    let icon: String
    let title: String
    var role: Role = .neutral
    var size: Size = .large
    let action: () -> Void
    @Environment(\.isEnabled) private var enabled

    var body: some View {
        Button(action: action) {
            VStack(spacing: Theme.Space.s) {
                Image(systemName: icon).font(.system(size: size.glyph, weight: .semibold))
                    .foregroundStyle(ink)
                    .frame(width: size.diameter, height: size.diameter)
                    .background(fill, in: Circle())
                if size == .large {
                    Text(title).font(.system(size: 13)).foregroundStyle(Theme.onBlack3).lineLimit(1)
                }
            }
            .frame(minWidth: size == .large ? 64 : nil)
            .opacity(enabled ? 1 : 0.4)
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .accessibilityLabel(title)
        .help(title)
    }

    private var fill: Color {
        switch role {
        case .neutral: size == .large ? Theme.onBlackFill : Theme.raised
        case .on: Color.white
        // Large buttons sit on the black call screen: light-theme values (SCREENS.md §7).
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
    var format: (String) -> String = { $0 }
    @State private var anchor = (ms: 0, at: Date())

    var body: some View {
        TimelineView(.periodic(from: .now, by: 1)) { context in
            Text(format(CallClock.text(ms: elapsed(at: context.date)))).monospacedDigit()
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
