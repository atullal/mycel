import CoreText
import SwiftUI

// The Watch's slice of the design system. The Watch target compiles only Shared and
// Watch, so it reads MycelTokens directly. Platters, bubbles and text use the dark
// theme's values on the black ground (paper-notes, Page 10); avatars keep their pale
// light-theme tint, as on the black call screen.

extension Color {
    init(watchHex hex: UInt32, opacity: Double = 1) {
        self.init(.sRGB, red: Double((hex >> 16) & 0xFF) / 255, green: Double((hex >> 8) & 0xFF) / 255,
                  blue: Double(hex & 0xFF) / 255, opacity: opacity)
    }
}

enum WatchTheme {
    /// Row platters (raised, dark).
    static let platter = Color(watchHex: MycelTokens.raised.dark)
    static let theirs = Color(watchHex: MycelTokens.theirs.dark)
    static let theirsInk = Color(watchHex: MycelTokens.theirsInk.dark)
    static let ink = Color.white
    /// Secondary text on black (white 60 %), and unread previews (white 70 %).
    static let ink2 = Color(watchHex: MycelTokens.onBlack2.dark, opacity: MycelTokens.onBlack2.darkAlpha)
    static let ink2Strong = Color(watchHex: MycelTokens.onBlack3.dark, opacity: MycelTokens.onBlack3.darkAlpha)
    static let danger = Color(watchHex: MycelTokens.danger.dark)
    /// Unread badges: the light accent on black, with its ink.
    static let badge = Color(watchHex: MycelTokens.accent.light)
    static let badgeInk = Color(watchHex: MycelTokens.accentInk.light)
    /// Your bubbles and the Reply button: the mine gradient, white on it.
    static let mine = Color(watchHex: MycelTokens.mine.dark)
    static let mineInk = Color(watchHex: MycelTokens.mineInk.dark)
    static var mineGradient: AnyShapeStyle {
        let stops = Gradient(colors: [Color(watchHex: MycelTokens.mineTop.dark), Color(watchHex: MycelTokens.mineBottom.dark)])
        if #available(watchOS 11.0, *) {
            return AnyShapeStyle(.linearGradient(stops.colorSpace(.perceptual), startPoint: .top, endPoint: .bottom))
        }
        return AnyShapeStyle(LinearGradient(gradient: stops, startPoint: .top, endPoint: .bottom))
    }

    private static let avatarInksLight: [UInt32] = [
        MycelTokens.avatarInkMint.light, MycelTokens.avatarInkSlate.light, MycelTokens.avatarInkOlive.light,
        MycelTokens.avatarInkPlum.light, MycelTokens.avatarInkClay.light, MycelTokens.avatarInkTide.light,
    ]
    private static let avatarInksDark: [UInt32] = [
        MycelTokens.avatarInkMint.dark, MycelTokens.avatarInkSlate.dark, MycelTokens.avatarInkOlive.dark,
        MycelTokens.avatarInkPlum.dark, MycelTokens.avatarInkClay.dark, MycelTokens.avatarInkTide.dark,
    ]
    static func tint(for key: String) -> Color { Color(watchHex: MycelTokens.tints[MycelTokens.toneIndex(for: key)].light) }
    /// Initials on the pale tint (4.6:1).
    static func avatarInk(for key: String) -> Color { Color(watchHex: avatarInksLight[MycelTokens.toneIndex(for: key)]) }
    /// A group sender's name on black: the dark theme's avatar ink.
    static func senderInk(for key: String) -> Color { Color(watchHex: avatarInksDark[MycelTokens.toneIndex(for: key)]) }
    static let avatarEdge = Color(watchHex: MycelTokens.avatarEdge.light, opacity: MycelTokens.avatarEdge.lightAlpha)
}

/// Inter at the Watch's sizes (Paper 10, row 15), each scaling with Dynamic Type from
/// its text style and stepping one weight up under Bold Text.
struct WatchType {
    let size: CGFloat
    let semibold: Bool
    let style: Font.TextStyle
    var tabular = false

    /// Chat names in rows, the Reply button.
    static let name = WatchType(size: 15, semibold: true, style: .headline)
    /// Message text.
    static let body = WatchType(size: 15, semibold: false, style: .body)
    /// Row previews.
    static let preview = WatchType(size: 13, semibold: false, style: .footnote)
    /// Times and statuses.
    static let meta = WatchType(size: 12, semibold: false, style: .footnote, tabular: true)
    /// Group sender names over their bubbles.
    static let sender = WatchType(size: 12, semibold: true, style: .footnote)
    /// Unread counts.
    static let badge = WatchType(size: 11, semibold: true, style: .caption2, tabular: true)

    func font(bold: Bool) -> Font {
        // Inter Bold isn't on the Watch: Bold Text takes regular roles to semibold.
        let face = semibold || bold ? "Inter-SemiBold" : "Inter-Regular"
        #if DEBUG
        // SwiftUI silently substitutes a system face when a Watch font is missing.
        assert(CTFontCopyPostScriptName(CTFontCreateWithName(face as CFString, size, nil)) as String == face,
               "Check UIAppFonts and the Watch resources for \(face).")
        #endif
        let font = Font.custom(face, size: size, relativeTo: style)
        return tabular ? font.monospacedDigit() : font
    }
}

private struct WatchTypeModifier: ViewModifier {
    let type: WatchType
    @Environment(\.legibilityWeight) private var legibility
    func body(content: Content) -> some View { content.font(type.font(bold: legibility == .bold)) }
}

extension View {
    func watchType(_ type: WatchType) -> some View { modifier(WatchTypeModifier(type: type)) }
}

/// Avatar initials: two grapheme clusters, so emoji and CJK names keep whole characters.
/// One word gives its first two ("王小" for 王小明); several give the first of the first
/// and last word.
enum WatchInitials {
    static func of(_ name: String) -> String {
        let cleaned = name.replacingOccurrences(of: "\\([^)]*\\)", with: " ", options: .regularExpression)
        let words = cleaned.split(whereSeparator: { $0.isWhitespace })
        let lettered = words.filter { $0.first?.isLetter == true }
        let parts = lettered.isEmpty ? name.split(whereSeparator: { $0.isWhitespace }) : lettered
        guard let first = parts.first, let last = parts.last else { return "" }
        if parts.count == 1 { return String(first.prefix(2)).localizedUppercase }
        return (String(first.prefix(1)) + String(last.prefix(1))).localizedUppercase
    }
}

/// A person or chat: 600 initials in avatar-ink on the pale tint, with a 1 px edge.
/// Initials keep a fixed size (never below 11) whatever the text size.
struct ToneAvatar: View {
    let key: String
    let name: String
    var size: CGFloat = 28

    var body: some View {
        let letters = WatchInitials.of(name)
        ZStack {
            Circle().fill(WatchTheme.tint(for: key))
            if letters.isEmpty {
                Image(systemName: "person.fill").font(.system(size: size * 0.42)).foregroundStyle(WatchTheme.avatarInk(for: key))
            } else {
                Text(letters)
                    .font(.custom("Inter-SemiBold", fixedSize: max(11, (size * 0.39).rounded())))
                    .foregroundStyle(WatchTheme.avatarInk(for: key))
                    .lineLimit(1).minimumScaleFactor(0.7)
            }
        }
        .frame(width: size, height: size)
        .overlay(Circle().strokeBorder(WatchTheme.avatarEdge, lineWidth: 1))
        .accessibilityHidden(true)
    }
}
