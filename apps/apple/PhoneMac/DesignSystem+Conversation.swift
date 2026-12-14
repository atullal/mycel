import SwiftUI

// Components used by the conversation pane: header buttons, bubbles, ticks, panels,
// quotes, progress and waveforms. They follow the web host's chat view
// (apps/messaging: ChatView, MessageList, Composer and messaging.css) so a
// conversation looks the same on every client. Everything here styles itself through
// Theme; nothing introduces new colours.

extension Theme {
    /// Message text inside bubbles: body (16/22 phone, 14/20 desktop).
    static let bubbleText = Typo.body.font
    /// Day separators: bubbleMeta 600.
    static let separator = Typo.bubbleMeta.font.weight(.semibold)
    /// The time, "edited" and the delivery glyph inside a bubble.
    static let bubbleMeta = Typo.bubbleMeta.font
    /// Sender names above a run in a group chat: meta 600.
    static let author = Typo.meta.font.weight(.semibold)
    /// The chat name in the header: title type.
    static let chatTitle = Typo.title.font
    /// The status under the name: meta.
    static let chatSubtitle = Typo.meta.font
    /// Rows inside action panels ("Reply", "Copy").
    static let panelRow = Typo.body.font
    /// The faint wash behind quotes and file cards inside a bubble (ink 6 %).
    static let inkWash = Theme.quoteFill
    /// The progress track behind a download bar (ink 12 %).
    static let inkTrack = Theme.ringTranslucent
    /// The chat header: 56 (desktop 52).
    static let chatHeaderHeight: CGFloat = Size.chatHeader
    /// Widest the thread and composer grow before centring.
    static let threadWidth: CGFloat = 780
    /// Width of the chat info inspector beside the chat: 280 to 400, 320 at rest.
    static let detailsWidth: CGFloat = 320
    static let detailsMinWidth: CGFloat = 280
    static let detailsMaxWidth: CGFloat = 400
    /// Below this chat column width on the Mac, the inspector closes itself.
    static let chatColumnMin: CGFloat = 420
}

// MARK: - Your bubbles' gradient (hig-audit §2)

/// The coordinate space of the visible chat column. Your bubbles' gradient spans it, so a
/// bubble near the top is lighter than one near the composer, and the colour holds still
/// while the thread scrolls under it.
enum ChatColumn {
    static let space = "mycel.chatColumn"
}

/// Fills `shape` with your bubbles' gradient, anchored to the chat column rather than to
/// the bubble. Outside the column (a context-menu preview, a sheet) it falls back to the
/// selected solid fill, so the bubble keeps its colour.
struct MineFill<S: Shape>: View {
    @Environment(\.outgoingPalette) private var palette
    let shape: S
    @Environment(\.colorSchemeContrast) private var contrast
    var body: some View {
        GeometryReader { proxy in
            if contrast == .increased {
                shape.fill(palette.fill)
            } else if let column = proxy.bounds(of: .named(ChatColumn.space)), proxy.size.height > 0, column.height > 0 {
                let start = UnitPoint(x: 0.5, y: column.minY / proxy.size.height)
                let end = UnitPoint(x: 0.5, y: column.maxY / proxy.size.height)
                if #available(iOS 18.0, macOS 15.0, *) {
                    shape.fill(.linearGradient(Gradient(colors: [palette.top, palette.bottom]).colorSpace(.perceptual),
                                               startPoint: start, endPoint: end))
                } else {
                    shape.fill(LinearGradient(colors: [palette.top, palette.bottom], startPoint: start, endPoint: end))
                }
            } else {
                shape.fill(palette.fill)
            }
        }
        .accessibilityHidden(true)
    }
}

/// Keyboard focus and "this is the one" on a bubble: a 2 focus ring outside the bubble with
/// a 2 gap of ground between, so it reads on the gradient, on a tint and on a photo.
struct BubbleRing<S: Shape>: View {
    let shape: S
    var body: some View {
        shape.stroke(Theme.focusRing, lineWidth: 2).padding(-3).accessibilityHidden(true)
    }
}

extension View {
    /// Grows the tappable area by `outset` on every side without changing the layout, for
    /// small controls such as reaction chips and the delivery glyph (hig-audit §6). Apply
    /// it inside a button's label, where the button's gesture sees it.
    func touchArea(_ outset: CGFloat) -> some View {
        padding(outset).contentShape(Rectangle()).padding(-outset)
    }
}

// MARK: - Motion (design tokens: no overshoot, no bounce)

extension Animation {
    private static func curve(_ b: MycelTokens.Bezier, _ duration: Double) -> Animation {
        .timingCurve(b.x1, b.y1, b.x2, b.y2, duration: duration)
    }
    /// Things arriving: panels, bars, toasts (0.45 s).
    static let mycelEnter = curve(MycelTokens.easeEnter, MycelTokens.durEnter)
    /// Things leaving (0.22 s).
    static let mycelExit = curve(MycelTokens.easeExit, MycelTokens.durExit)
    /// The enter curve over a longer span, for slow repeating cues (the ringing pulse).
    static func mycelEnter(duration: Double) -> Animation { curve(MycelTokens.easeEnter, duration) }
    /// Small state changes in place: hover, focus, highlight.
    static let mycelMove = curve(MycelTokens.easeMove, MycelTokens.durExit)
    /// A short cross-fade that stands in for movement under Reduce Motion.
    static let mycelFadeOnly = Animation.linear(duration: 0.15)
}

extension AnyTransition {
    /// Slides in with the enter curve and out with the exit curve.
    static func mycelSlide(_ edge: Edge) -> AnyTransition {
        .asymmetric(insertion: .move(edge: edge).combined(with: .opacity).animation(.mycelEnter),
                    removal: .move(edge: edge).combined(with: .opacity).animation(.mycelExit))
    }
    /// Slides, or only fades under Reduce Motion.
    static func mycelSlide(_ edge: Edge, reduceMotion: Bool) -> AnyTransition {
        reduceMotion ? mycelFade : mycelSlide(edge)
    }
    static var mycelFade: AnyTransition {
        .asymmetric(insertion: .opacity.animation(.mycelEnter), removal: .opacity.animation(.mycelExit))
    }
}

/// shadow-pop: under floating toolbars, pickers and the jump button. In the light theme it
/// starts with a 1 px ring of ink at 5 %, so a white layer has an edge on a white ground
/// (DESIGN.md §2, "Light grounds").
struct PopShadow<S: Shape>: ViewModifier {
    let shape: S
    @Environment(\.colorScheme) private var scheme
    func body(content: Content) -> some View {
        content
            .overlay { if scheme == .light { shape.stroke(Theme.ink.opacity(0.05), lineWidth: 1) } }
            // A black shadow in dark mode, never a light halo (gap audit M4).
            .shadow(color: Theme.shadow.opacity(scheme == .dark ? 0.4 : 0.08), radius: 2, y: 1)
            .shadow(color: Theme.shadow.opacity(scheme == .dark ? 0.5 : 0.14), radius: 16, y: 8)
    }
}
extension View {
    func popShadow<S: Shape>(_ shape: S) -> some View { modifier(PopShadow(shape: shape)) }
}

/// Headers are white and show their line-soft edge only once content scrolls under them
/// (DESIGN.md §2, "Light grounds"). `scrolledUnder` reports it from the scroll view.
struct ScrolledUnder: ViewModifier {
    @Binding var value: Bool
    func body(content: Content) -> some View {
        if #available(macOS 15.0, iOS 18.0, *) {
            content.onScrollGeometryChange(for: Bool.self) { geometry in
                geometry.contentOffset.y + geometry.contentInsets.top > 1
            } action: { _, under in
                if value != under { value = under }
            }
        } else {
            content
        }
    }
}
extension View {
    func scrolledUnder(_ value: Binding<Bool>) -> some View { modifier(ScrolledUnder(value: value)) }
    /// The header's bottom edge: a line-soft hairline while content is under it.
    func headerEdge(_ shown: Bool) -> some View {
        overlay(alignment: .bottom) {
            Rectangle().fill(Theme.lineSoft).frame(height: 1).opacity(shown ? 1 : 0).accessibilityHidden(true)
        }
    }
}

/// A one-point rule in the soft line colour.
struct Hairline: View {
    var vertical = false
    var body: some View {
        Rectangle().fill(Theme.lineSoft)
            .frame(width: vertical ? 1 : nil, height: vertical ? nil : 1)
            .accessibilityHidden(true)
    }
}

// MARK: - Avatars

/// A person's avatar: tone and initials, as the host draws it (DesignSystem's ToneAvatar).
/// `presence` is "Nearby" or "Online"; anything else shows no dot.
struct PersonAvatar: View {
    let id: String
    let name: String
    var size: CGFloat = 28
    var presence: String? = nil
    var body: some View {
        ToneAvatar(key: id, name: name, size: size, presence: PeerPresence(label: presence))
    }
}

/// A conversation's avatar: the other person in a direct conversation, two overlapping
/// members for a group, or the group's own tone when it has fewer than two (host
/// ConversationAvatar, DesignSystem's GroupAvatar).
struct ConversationAvatar: View {
    let chat: Chat
    var size: CGFloat = 38
    var presence: String? = nil
    var body: some View {
        GroupAvatar(chat: chat, size: size, presence: PeerPresence(label: presence))
    }
}

extension PeerPresence {
    /// From the conversation's presence words: "Nearby", "Online", or nothing.
    init?(label: String?) {
        switch label {
        case "Nearby": self = .nearby
        case "Online": self = .online
        default: return nil
        }
    }
}

// MARK: - Header buttons

/// Flat icon button for the chat header and the details column (host .mx-icon-btn):
/// 34 pt, rounded 10, ink-2, a field fill on hover, accent-soft while its panel is open.
struct HeaderIconButtonStyle: ButtonStyle {
    var isOn = false
    var size: CGFloat = 34
    /// A fixed glyph colour (the accent on file cards); ink-2 by default.
    var tint: Color? = nil
    func makeBody(configuration: Configuration) -> some View {
        HeaderIconBody(configuration: configuration, isOn: isOn, size: size, tint: tint)
    }
    private struct HeaderIconBody: View {
        let configuration: Configuration
        let isOn: Bool
        let size: CGFloat
        let tint: Color?
        @State private var hovering = false
        @Environment(\.isEnabled) private var enabled
        var body: some View {
            configuration.label
                .labelStyle(.iconOnly)
                .font(.system(size: 16, weight: .regular))
                .foregroundStyle(isOn ? Theme.accent : tint ?? (hovering && enabled ? Theme.ink : Theme.ink2))
                .frame(width: size, height: size)
                .background(isOn ? Theme.accentSoft : (hovering && enabled) || configuration.isPressed ? Theme.field : Color.clear,
                            in: Circle())
                .opacity(enabled ? 1 : 0.4)
                .contentShape(Circle())
                .onHover { hovering = $0 }
                .animation(.mycelMove, value: hovering)
        }
    }
}

struct TightLabelStyle: LabelStyle {
    func makeBody(configuration: Configuration) -> some View {
        HStack(spacing: 5) { configuration.icon.font(.system(size: 11, weight: .semibold)); configuration.title }
    }
}

// MARK: - Bubbles

/// A bubble with the host's grouped corners: 18 everywhere, 6 on the sender's side where it
/// joins the bubble above or below in the same run.
struct BubbleShape: Shape {
    let mine: Bool
    let joinsAbove: Bool
    let joinsBelow: Bool
    var radius: CGFloat = Theme.Radius.bubble
    var joined: CGFloat = 6

    func path(in rect: CGRect) -> Path {
        let top = joinsAbove ? joined : radius
        let bottom = joinsBelow ? joined : radius
        return UnevenRoundedRectangle(
            topLeadingRadius: mine ? radius : top,
            bottomLeadingRadius: mine ? radius : bottom,
            bottomTrailingRadius: mine ? bottom : radius,
            topTrailingRadius: mine ? top : radius,
            style: .continuous
        ).path(in: rect)
    }
}

/// The delivery mark beside the time in your own bubbles (hig-audit §4): a clock while it
/// waits on this device, one tick once sent, two when delivered, and a filled disc with the
/// two ticks cut out of it when read, so "read" never depends on colour alone. A failed
/// send shows the alert circle in danger.
struct DeliveryTick: View {
    @Environment(\.outgoingPalette) private var palette
    let delivery: String
    /// The meta colour around the mark.
    var tint: Color
    /// Inside your own bubble: delivered and read use the bubble's own delivered and read
    /// colours; elsewhere the read disc takes `Theme.read`.
    var onMine = true
    /// Glyph 14 in bubbles, 16 in the list (DESIGN.md §7.4).
    @ScaledMetric(relativeTo: .caption2) private var scaled: CGFloat = 14
    var size: CGFloat? = nil

    private var side: CGFloat { size ?? scaled }

    var body: some View {
        Group {
            switch delivery {
            case "local":
                ClockGlyph().stroke(style: stroke)
            case "failed":
                AlertGlyph().stroke(style: stroke)
            case "read":
                ReadDisc()
            default:
                TicksGlyph(double: delivery != "sent").stroke(style: stroke)
            }
        }
        .frame(width: side, height: side)
        .foregroundStyle(colour)
        .accessibilityHidden(true)
    }

    private var stroke: StrokeStyle {
        StrokeStyle(lineWidth: side / 24 * 2.2, lineCap: .round, lineJoin: .round)
    }

    private var colour: Color {
        switch delivery {
        case "failed": Theme.danger
        case "read": onMine ? palette.read : Theme.read
        case "delivered": onMine ? palette.delivered : tint
        default: tint
        }
    }

    /// What the mark means, for VoiceOver and the pointer help.
    static func label(_ delivery: String) -> String {
        switch delivery {
        case "local": String(localized: "Waiting")
        case "sent": String(localized: "Sent")
        case "delivered": String(localized: "Delivered")
        case "read": String(localized: "Read")
        case "failed": String(localized: "Not sent")
        default: ""
        }
    }

    /// Points on the 24 grid, scaled to the frame.
    private static func grid(_ rect: CGRect) -> (CGFloat, CGFloat) -> CGPoint {
        let s = rect.width / 24
        return { x, y in CGPoint(x: rect.minX + x * s, y: rect.minY + y * s) }
    }

    private struct TicksGlyph: Shape {
        let double: Bool
        func path(in rect: CGRect) -> Path {
            let p = DeliveryTick.grid(rect)
            var path = Path()
            if double {
                path.move(to: p(18, 6)); path.addLine(to: p(7, 17)); path.addLine(to: p(2, 12))
                path.move(to: p(22, 10)); path.addLine(to: p(14.5, 17.5)); path.addLine(to: p(13, 16))
            } else {
                path.move(to: p(20, 6)); path.addLine(to: p(9, 17)); path.addLine(to: p(4, 12))
            }
            return path
        }
    }

    /// The read mark: a disc of radius 11 with the two ticks (stroke 2.2, round) cut out.
    private struct ReadDisc: View {
        var body: some View {
            Canvas { context, size in
                let rect = CGRect(origin: .zero, size: size)
                let p = DeliveryTick.grid(rect)
                let s = size.width / 24
                context.fill(Path(ellipseIn: CGRect(x: s, y: s, width: 22 * s, height: 22 * s)), with: .foreground)
                var ticks = Path()
                ticks.move(to: p(15.5, 8.5)); ticks.addLine(to: p(9, 15)); ticks.addLine(to: p(6, 12))
                ticks.move(to: p(19, 10.5)); ticks.addLine(to: p(14.5, 15)); ticks.addLine(to: p(13.7, 14.2))
                context.blendMode = .destinationOut
                context.stroke(ticks, with: .color(.black),
                               style: StrokeStyle(lineWidth: 2.2 * s, lineCap: .round, lineJoin: .round))
            }
            .compositingGroup()
        }
    }

    private struct ClockGlyph: Shape {
        func path(in rect: CGRect) -> Path {
            let p = DeliveryTick.grid(rect)
            let s = rect.width / 24
            var path = Path(ellipseIn: CGRect(x: rect.minX + 2 * s, y: rect.minY + 2 * s, width: 20 * s, height: 20 * s))
            path.move(to: p(12, 6)); path.addLine(to: p(12, 12)); path.addLine(to: p(16, 14))
            return path
        }
    }

    private struct AlertGlyph: Shape {
        func path(in rect: CGRect) -> Path {
            let p = DeliveryTick.grid(rect)
            let s = rect.width / 24
            var path = Path(ellipseIn: CGRect(x: rect.minX + 2 * s, y: rect.minY + 2 * s, width: 20 * s, height: 20 * s))
            path.move(to: p(12, 8)); path.addLine(to: p(12, 12))
            path.move(to: p(12, 16)); path.addLine(to: p(12.01, 16))
            return path
        }
    }
}

/// Three accent dots that rise in turn (host .mx-typing-dots).
struct TypingDots: View {
    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    var body: some View {
        TimelineView(.animation(minimumInterval: 1 / 30, paused: reduceMotion)) { context in
            let t = context.date.timeIntervalSinceReferenceDate
            HStack(spacing: 3) {
                ForEach(0..<3) { index in
                    let phase = (t - Double(index) * 0.15).truncatingRemainder(dividingBy: 1.2) / 1.2
                    let lift = phase < 0.3 ? phase / 0.3 : phase < 0.6 ? (0.6 - phase) / 0.3 : 0
                    Circle().fill(Theme.accent).frame(width: 5, height: 5)
                        .offset(y: reduceMotion ? 0 : -3 * lift)
                        .opacity(reduceMotion ? 1 : 0.45 + 0.55 * lift)
                }
            }
        }
        .frame(height: 8)
        .accessibilityHidden(true)
    }
}

/// A destructive main action ("Delete for me", "Block Sam"): danger on danger-soft.
struct DangerButtonStyle: ButtonStyle {
    var fullWidth = false
    func makeBody(configuration: Configuration) -> some View {
        MycelButtonStyle(kind: .destructive, fullWidth: fullWidth).makeBody(configuration: configuration)
    }
}

/// Older pill buttons, mapped to the Paper button kinds (DESIGN.md §7.9).
struct PillButtonStyle: ButtonStyle {
    enum Kind { case primary, quiet, danger, textDanger }
    var kind: Kind = .quiet
    func makeBody(configuration: Configuration) -> some View {
        let mapped: MycelButtonStyle.Kind = switch kind {
        case .primary: .primary
        case .quiet: .secondary
        case .danger: .destructive
        case .textDanger: .quietDanger
        }
        return MycelButtonStyle(kind: mapped).makeBody(configuration: configuration)
    }
}

/// A short panel presented as a sheet or popover: title, close button, content.
/// Matches the Paper "Message actions", "Forward message" and "Delete message?" panels.
struct PanelSheet<Content: View>: View {
    let title: String
    var width: CGFloat = 420
    var back: (() -> Void)? = nil
    var close: (() -> Void)? = nil
    @ViewBuilder var content: Content
    @Environment(\.dismiss) private var dismiss

    var body: some View {
        VStack(alignment: .leading, spacing: Theme.Space.m) {
            ZStack {
                Text(title).mycelType(Theme.Typo.title).foregroundStyle(Theme.ink).lineLimit(2)
                    .fixedSize(horizontal: false, vertical: true)
                    .accessibilityAddTraits(.isHeader)
                    .padding(.horizontal, 44)
                HStack {
                    if let back {
                        Button(action: back) { Label("Back", systemImage: "chevron.left") }
                            .buttonStyle(HeaderIconButtonStyle())
                    }
                    Spacer(minLength: Theme.Space.s)
                    Button { (close ?? { dismiss() })() } label: { Label("Close", systemImage: "xmark") }
                        .buttonStyle(HeaderIconButtonStyle())
                        .keyboardShortcut(.cancelAction)
                }
            }
            .frame(minHeight: 40)
            content
        }
        .padding(.horizontal, Theme.Space.l).padding(.top, Theme.Space.m).padding(.bottom, Theme.Space.l)
        #if os(macOS)
        .frame(width: width)
        #endif
        .background(Theme.raised)
    }
}

/// The quoted message at the top of a panel or in a reply strip: accent bar, author, text.
struct QuotePreview: View {
    let author: String
    let text: String
    var lines = 2
    var ground: Color = Theme.field
    var body: some View {
        HStack(spacing: 10) {
            RoundedRectangle(cornerRadius: 1).fill(Theme.accent).frame(width: 2)
            VStack(alignment: .leading, spacing: 2) {
                Text(author).mycelType(Theme.Typo.meta.weight(.semibold)).foregroundStyle(Theme.accentHover).lineLimit(1)
                Text(text).mycelType(Theme.Typo.quote).foregroundStyle(Theme.ink2).lineLimit(lines)
            }
            Spacer(minLength: 0)
        }
        .padding(.vertical, Theme.Space.s).padding(.horizontal, Theme.Space.m)
        .fixedSize(horizontal: false, vertical: true)
        .background(Theme.quoteFill, in: RoundedRectangle(cornerRadius: Theme.Radius.quote, style: .continuous))
        .accessibilityElement(children: .combine)
    }
}

/// One tappable row in a panel: accent icon, label, chevron, hairline below.
struct PanelRow: View {
    let icon: String
    let title: String
    var detail: String? = nil
    var destructive = false
    var showsDivider = true
    var chevron = true
    let action: () -> Void
    @State private var hovering = false

    var body: some View {
        Button(action: action) {
            VStack(spacing: 0) {
                HStack(spacing: Theme.Space.m) {
                    Image(systemName: icon).font(.system(size: pd(16, 14)))
                        .foregroundStyle(destructive ? Theme.danger : Theme.ink2).frame(width: 22)
                    Text(title).font(Theme.panelRow).foregroundStyle(destructive ? Theme.danger : Theme.ink)
                    Spacer(minLength: Theme.Space.s)
                    if let detail { Text(detail).font(Theme.meta).foregroundStyle(Theme.ink2) }
                    if chevron { Disclosure() }
                }
                .frame(minHeight: Theme.Size.settingsRow).padding(.horizontal, Theme.Space.xs)
                .background(hovering ? Theme.field : Color.clear,
                            in: RoundedRectangle(cornerRadius: Theme.Radius.field, style: .continuous))
                if showsDivider { Hairline() }
            }
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .onHover { hovering = $0 }
    }
}

/// A plain label/value row with a hairline, as in Paper's "Message info" list.
struct InfoRow: View {
    let title: String
    var value: String? = nil
    var showsDivider = true
    var body: some View {
        VStack(spacing: 0) {
            HStack {
                Text(title).font(Theme.name).foregroundStyle(Theme.ink)
                Spacer(minLength: Theme.Space.s)
                if let value { Text(value).font(Theme.meta).foregroundStyle(Theme.ink2).multilineTextAlignment(.trailing) }
            }.padding(.vertical, 11)
            if showsDivider { Hairline() }
        }
        .accessibilityElement(children: .combine)
    }
}

/// Round selection mark used in pick lists (Paper: filled accent circle with a check).
struct SelectionMark: View {
    let selected: Bool
    var body: some View {
        ZStack {
            Circle().fill(selected ? Theme.accent : Theme.field)
            if selected {
                Image(systemName: "checkmark").font(.system(size: 9, weight: .bold)).foregroundStyle(Theme.onAccent)
            }
        }
        .frame(width: 20, height: 20)
        .overlay(Circle().strokeBorder(selected ? Color.clear : Theme.line))
        .accessibilityHidden(true)
    }
}

/// Linear determinate progress: a thin accent bar on a faint track (host .mx-progress).
struct ProgressBar: View {
    let value: Double
    var height: CGFloat = 3
    var body: some View {
        GeometryReader { geo in
            ZStack(alignment: .leading) {
                Capsule().fill(Theme.inkTrack)
                Capsule().fill(Theme.accent).frame(width: max(height, geo.size.width * min(max(value, 0), 1)))
                    .animation(.mycelMove, value: value)
            }
        }
        .frame(height: height)
        .accessibilityElement()
        .accessibilityLabel("Progress")
        .accessibilityValue(Text(value, format: .percent.precision(.fractionLength(0))))
    }
}

/// Circular determinate progress, with an optional glyph in the middle (pause, stop).
struct ProgressRing: View {
    let value: Double?
    var size: CGFloat = 28
    var glyph: String? = nil
    var body: some View {
        ZStack {
            Circle().stroke(Theme.lineSoft, lineWidth: 2.5)
            if let value {
                Circle().trim(from: 0, to: max(0.03, min(value, 1)))
                    .stroke(Theme.accent, style: StrokeStyle(lineWidth: 2.5, lineCap: .round))
                    .rotationEffect(.degrees(-90))
                    .animation(.mycelMove, value: value)
            }
            if let glyph {
                Image(systemName: glyph).font(.system(size: size * 0.32, weight: .bold)).foregroundStyle(Theme.accent)
            }
        }
        .frame(width: size, height: size)
    }
}

/// Bars that stand for a voice message or audio file. `levels` are 0…1, measured from
/// the audio (`VoiceLevels`). `progress` colours the played part in `played` and the rest
/// in `rest` (wave-rest, or mine-wave-rest inside your bubble).
struct Waveform: View {
    // Keep the existing fallback for received files without measured levels.
    static func placeholder(seed: String, count: Int = 36) -> [Float] {
        var state = seed.utf8.reduce(UInt32(2166136261)) { ($0 ^ UInt32($1)) &* 16777619 }
        return (0..<count).map { index in
            state = state &* 1664525 &+ 1013904223
            let noise = Float(state >> 8 & 0xFFFF) / Float(0xFFFF)
            let envelope = 0.55 + 0.45 * sin(Float(index) / Float(count) * .pi)
            return max(0.15, min(1, (0.25 + noise * 0.75) * envelope))
        }
    }

    let levels: [Float]
    var progress: Double = 1
    var height: CGFloat = 34
    var played: Color = Theme.accent
    var rest: Color = Theme.waveRest
    var body: some View {
        GeometryReader { geo in
            let count = max(levels.count, 1)
            let spacing: CGFloat = 2
            let bar = max(1.5, (geo.size.width - spacing * CGFloat(count - 1)) / CGFloat(count))
            HStack(alignment: .center, spacing: spacing) {
                ForEach(Array(levels.enumerated()), id: \.offset) { index, level in
                    Capsule()
                        .fill(Double(index) / Double(count) < progress ? played : rest)
                        .frame(width: bar, height: max(3, CGFloat(level) * geo.size.height))
                }
            }
            .frame(width: geo.size.width, height: geo.size.height)
        }
        .frame(height: height)
        .accessibilityHidden(true)
    }
}

/// Toast (DESIGN.md §7.15): an ink pill at least 44 high, the text in the ground colour
/// and the action in the other theme's accent. The text wraps to three lines; at
/// accessibility sizes the action moves under the text.
struct UndoToast: View {
    let message: LocalizedStringKey
    var action: LocalizedStringKey = "Undo"
    let undo: () -> Void
    @Environment(\.dynamicTypeSize) private var typeSize

    var body: some View {
        let layout = typeSize.isAccessibilitySize
            ? AnyLayout(VStackLayout(alignment: .leading, spacing: 0))
            : AnyLayout(HStackLayout(spacing: Theme.Space.s))
        layout {
            Text(message).mycelType(Theme.Typo.toast).foregroundStyle(Theme.toastInk)
                .lineLimit(3).fixedSize(horizontal: false, vertical: true)
                .padding(.vertical, Theme.Space.s)
            Button(action: undo) {
                Text(action).mycelType(Theme.Typo.toast).fontWeight(.semibold).foregroundStyle(Theme.toastAction)
                    .padding(.horizontal, Theme.Space.m).frame(minHeight: 44).contentShape(Rectangle())
            }
            .buttonStyle(.plain)
            .padding(.leading, typeSize.isAccessibilitySize ? -Theme.Space.m : 0)
        }
        .padding(.leading, 18).padding(.trailing, 6)
        .frame(minHeight: 44)
        .background(Theme.toastGround, in: RoundedRectangle(cornerRadius: 22, style: .continuous))
        .popShadow(RoundedRectangle(cornerRadius: 22, style: .continuous))
        .accessibilityElement(children: .combine)
        .accessibilityAction(named: Text(action), undo)
    }
}
