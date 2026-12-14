import SwiftUI
#if canImport(UIKit)
import UIKit
#else
import AppKit
#endif

// Mycel design system for the native app.
//
// Colours come from MycelTokens (design/tokens.json). Type, spacing, radii, sizes
// and element anatomy come from design/DESIGN.md and the Paper file "Mycel ·
// Moodboard" (boards 08 · Decisions and 09 · Elements). Phone sizes apply on
// iPhone and iPad, desktop sizes on the Mac. Every view styles itself through
// these names: no raw colours, opacities or corner radii elsewhere in the app.

extension Color {
    /// One fixed value, whatever the appearance.
    init(fixed hex: UInt32) {
        self.init(.sRGB, red: Double((hex >> 16) & 0xFF) / 255, green: Double((hex >> 8) & 0xFF) / 255,
                  blue: Double(hex & 0xFF) / 255, opacity: 1)
    }

    /// A colour that switches with the system appearance and with Increase Contrast
    /// (`colorSchemeContrast == .increased`), which picks the `…HC` values.
    init(light: UInt32, dark: UInt32, lightHC: UInt32? = nil, darkHC: UInt32? = nil,
         lightAlpha: Double = 1, darkAlpha: Double = 1, lightAlphaHC: Double? = nil, darkAlphaHC: Double? = nil) {
        let values = ContrastValues(light: (light, lightAlpha), dark: (dark, darkAlpha),
                                    lightHC: (lightHC ?? light, lightAlphaHC ?? lightAlpha),
                                    darkHC: (darkHC ?? dark, darkAlphaHC ?? darkAlpha))
        #if canImport(UIKit)
        self.init(uiColor: UIColor { traits in
            let (hex, alpha) = values.pick(dark: traits.userInterfaceStyle == .dark,
                                           increased: traits.accessibilityContrast == .high)
            return UIColor(hex: hex).withAlphaComponent(alpha)
        })
        #else
        self.init(nsColor: NSColor(name: nil) { appearance in
            let match = appearance.bestMatch(from: [.aqua, .darkAqua, .accessibilityHighContrastAqua,
                                                    .accessibilityHighContrastDarkAqua])
            let (hex, alpha) = values.pick(dark: match == .darkAqua || match == .accessibilityHighContrastDarkAqua,
                                           increased: match == .accessibilityHighContrastAqua
                                               || match == .accessibilityHighContrastDarkAqua)
            return NSColor(hex: hex).withAlphaComponent(alpha)
        })
        #endif
    }
}

/// The four values of a token colour: light, dark and their Increase Contrast forms.
private struct ContrastValues: Sendable {
    let light: (UInt32, Double), dark: (UInt32, Double), lightHC: (UInt32, Double), darkHC: (UInt32, Double)
    func pick(dark isDark: Bool, increased: Bool) -> (UInt32, Double) {
        switch (isDark, increased) {
        case (false, false): light
        case (true, false): dark
        case (false, true): lightHC
        case (true, true): darkHC
        }
    }
}

#if canImport(UIKit)
private extension UIColor {
    convenience init(hex: UInt32) {
        self.init(red: CGFloat((hex >> 16) & 0xFF) / 255, green: CGFloat((hex >> 8) & 0xFF) / 255,
                  blue: CGFloat(hex & 0xFF) / 255, alpha: 1)
    }
}
#else
private extension NSColor {
    convenience init(hex: UInt32) {
        self.init(srgbRed: CGFloat((hex >> 16) & 0xFF) / 255, green: CGFloat((hex >> 8) & 0xFF) / 255,
                  blue: CGFloat(hex & 0xFF) / 255, alpha: 1)
    }
}
#endif

extension Color {
    /// A token colour from MycelTokens (design/tokens.json): light, dark and Increase Contrast.
    init(_ pair: MycelTokens.Pair) {
        self.init(light: pair.light, dark: pair.dark, lightHC: pair.lightHC, darkHC: pair.darkHC)
    }
    /// A derived alpha token (DESIGN.md §10.8): an existing colour at a named opacity, with
    /// its Increase Contrast form.
    init(_ pair: MycelTokens.AlphaPair) {
        self.init(light: pair.light, dark: pair.dark, lightHC: pair.lightHC, darkHC: pair.darkHC,
                  lightAlpha: pair.lightAlpha, darkAlpha: pair.darkAlpha,
                  lightAlphaHC: pair.lightAlphaHC, darkAlphaHC: pair.darkAlphaHC)
    }
}

/// Picks the phone or the desktop value of a spec size (DESIGN.md §3–4: "phone (desktop)").
@inline(__always) func pd<T>(_ phone: T, _ desktop: T) -> T {
    #if os(macOS)
    desktop
    #else
    phone
    #endif
}

enum Theme {
    // Every colour reads from MycelTokens. The names here are the app's roles; the
    // comment gives the token behind each.

    // MARK: Surfaces
    /// Every ground: chat, settings, chat info (bg). White in the light theme (DESIGN.md §2,
    /// "Light grounds").
    static let ground = Color(MycelTokens.bg)
    /// Chat list rows, the desktop sidebar (surface). White in the light theme.
    static let surface = Color(MycelTokens.surface)
    /// Pressed rows and buttons on white, the second layer in dark (surface-2).
    static let field = Color(MycelTokens.surface2)
    static let surface2 = Color(MycelTokens.surface2)
    /// Search fields, muted badges, toggle and segmented tracks (surface-3).
    static let selected = Color(MycelTokens.surface3)
    static let surface3 = Color(MycelTokens.surface3)
    /// Sheets, menus, popovers and white controls (raised). White in the light theme.
    static let raised = Color(MycelTokens.raised)
    /// Things that sit on the ground: settings groups, the composer field, the request
    /// banner, others' reaction chips (fill; grey 1 in light, raised in dark).
    static let fill = Color(MycelTokens.fill)
    /// Pressed on a fill (fill-pressed; grey 2 in light, surface-2 in dark).
    static let fillPressed = Color(MycelTokens.fillPressed)
    /// Pressed is one step darker than what it sits on (DESIGN.md §2).
    static func pressed(onFill: Bool) -> Color { onFill ? fillPressed : surface2 }
    /// Groups inside a sheet: fill in light; in dark, surface-2, because fill equals the
    /// raised sheet there (Paper 13, dark refinements).
    static let sheetGroup = Color(light: MycelTokens.fill.light, dark: MycelTokens.surface2.dark)

    // MARK: Ink
    static let ink = Color(MycelTokens.ink)
    static let ink2 = Color(MycelTokens.ink2)
    static let ink3 = Color(MycelTokens.ink3)
    static let line = Color(MycelTokens.line)
    static let lineSoft = Color(MycelTokens.lineSoft)

    // MARK: Accent (periwinkle)
    static let accent = Color(MycelTokens.accent)
    static let accentPressed = Color(MycelTokens.accentHover)
    /// Reply-quote names on theirs and on tints (accent-hover: 5.4–8.7:1).
    static let accentHover = Color(MycelTokens.accentHover)
    static let onAccent = Color(MycelTokens.accentInk)
    static let accentSoft = Color(MycelTokens.accentSoft)

    // MARK: Toast (DESIGN.md §7.15): the ink pill, its text the ground, its action the
    // other theme's accent (8.3:1 light, 4.9:1 dark).
    static let toastGround = Color(light: MycelTokens.ink.light, dark: MycelTokens.ink.dark)
    static let toastInk = Color(light: MycelTokens.bg.light, dark: MycelTokens.bg.dark)
    static let toastAction = Color(light: MycelTokens.accent.dark, dark: MycelTokens.accent.light)

    // MARK: Bubbles
    /// Your bubble's flat fallback where the gradient can't be drawn.
    static let mine = Color(MycelTokens.mine)
    /// The two ends of your bubbles' gradient, which spans the chat column.
    static let mineTop = Color(MycelTokens.mineTop)
    static let mineBottom = Color(MycelTokens.mineBottom)
    static let mineInk = Color(MycelTokens.mineInk)
    static let mineMeta = Color(MycelTokens.mineMeta)
    static let mineDelivered = Color(MycelTokens.mineDelivered)
    static let mineRead = Color(MycelTokens.mineRead)
    static let mineQuoteFill = Color(MycelTokens.mineQuoteFill)
    static let mineWaveRest = Color(MycelTokens.mineWaveRest)
    static let mineSelection = Color(MycelTokens.mineSelection)
    static let mineSearchHit = Color(MycelTokens.mineSearchHit)
    /// The file tile inside your bubble: white 18 %.
    static let mineTile = Color.white.opacity(0.18)
    static let theirs = Color(MycelTokens.theirs)
    static let theirsInk = Color(MycelTokens.theirsInk)
    static let searchHit = Color(MycelTokens.searchHit)

    // MARK: Status (used only for meaning)
    static let nearby = Color(MycelTokens.nearby)
    static let nearbySoft = Color(MycelTokens.nearbySoft)
    static let online = Color(MycelTokens.online)
    /// The answer button on an incoming call.
    static let callAccept = Color(MycelTokens.callAccept)
    static let danger = Color(MycelTokens.danger)
    /// Black brand screens (onboarding, calls) never take dark-theme values (SCREENS.md §1,
    /// §7): the light theme's accent, and the on-black call colours, in both themes.
    enum OnBlack {
        static let accent = Color(fixed: MycelTokens.accent.light)
        static let accentPressed = Color(fixed: MycelTokens.accentHover.light)
        static let onAccent = Color(fixed: MycelTokens.accentInk.light)
        static let callAccept = Color(fixed: MycelTokens.onBlackAccept.light)
        static let danger = Color(fixed: MycelTokens.onBlackDanger.light)
    }
    static let dangerSoft = Color(MycelTokens.dangerSoft)
    static let read = Color(MycelTokens.read)

    // MARK: Toggles
    /// The 1.5 ring on an off toggle, on its track and its thumb (3.2:1).
    static let toggleOffRing = Color(MycelTokens.toggleOffRing)
    /// The thumb: white, and accent-ink on the dark theme's light accent track when on.
    static let toggleThumbOn = Color(light: 0xFFFFFF, dark: MycelTokens.accentInk.dark)

    // MARK: Derived alphas (DESIGN.md §10.8: no new hues, named alpha values)
    /// Reply quotes in bubbles and in the composer (ink 6 %).
    static let quoteFill = Color(MycelTokens.quoteFill)
    /// Rings over mixed grounds, the deleted-message ring (ink 12 %).
    static let ringTranslucent = Color(MycelTokens.ringTranslucent)
    /// Behind sheets and dialogs (ink 30 %).
    static let scrim = Color(MycelTokens.scrim)
    /// Keyboard focus: accent at full strength, 2 wide (6.0:1).
    static let focusRing = Color(MycelTokens.focusRing)
    /// The time pill on a photo (black 55 %, 4.8:1 over a white photo).
    static let photoMetaGround = Color(MycelTokens.photoMetaBg)
    /// Secondary text on black (white 60 %) and labels under call buttons (white 70 %).
    static let onBlack2 = Color(MycelTokens.onBlack2)
    static let onBlack3 = Color(MycelTokens.onBlack3)
    /// The quiet round button on black (white 12 %).
    static let onBlackFill = Color(MycelTokens.onBlackFill)
    /// The unplayed part of a voice message's waveform (ink 30 %, 50 % with more contrast).
    static let waveRest = Color(MycelTokens.waveformRest)
    /// Behind QR codes: always white, so codes stay scannable in dark mode.
    static let qrGround = Color.white
    static let qrInk = Color.black
    /// Brand moments: onboarding and calls. Black in both themes.
    static let brandGround = Color(MycelTokens.brandBlack)
    /// The wordmark: black on light grounds, white on the dark theme's grounds (DESIGN.md §9).
    static let wordmark = Color(light: 0x000000, dark: 0xFFFFFF)
    /// Floating layers' shadow: ink in light; in dark a black shadow, never a light halo.
    static let shadow = Color(light: MycelTokens.ink.light, dark: 0x000000)

    // MARK: Avatars
    /// The pale circle of each tone (tint-*), in token order (mint, slate, olive, plum,
    /// clay, tide). Group-chat bubbles use the same tints.
    static let tints: [Color] = MycelTokens.tints.map { Color($0) }
    /// Initials on each tint (avatar-ink-*): 4.6:1 at every size, light and dark.
    static let avatarInks: [Color] = [MycelTokens.avatarInkMint, MycelTokens.avatarInkSlate, MycelTokens.avatarInkOlive,
                                      MycelTokens.avatarInkPlum, MycelTokens.avatarInkClay, MycelTokens.avatarInkTide]
        .map { Color($0) }
    /// The pale tint for a person or group id. Same choice as every other Mycel app.
    static func tint(for id: String) -> Color { tints[MycelTokens.toneIndex(for: id)] }
    /// The initials colour that goes with `tint(for:)`; also group sender labels.
    static func avatarInk(for id: String) -> Color { avatarInks[MycelTokens.toneIndex(for: id)] }
    /// The 1 px inner edge on every avatar, so a white photo or a pale tint keeps its shape.
    static let avatarEdge = Color(MycelTokens.avatarEdge)

    // MARK: Radii (DESIGN.md §4)
    enum Radius {
        static let small: CGFloat = MycelTokens.rSm      // joined corners in a bubble run
        static let icon: CGFloat = MycelTokens.rIcon                    // file tile
        static let field: CGFloat = MycelTokens.rMd      // hover and pressed fills, small fields
        static let row: CGFloat = MycelTokens.rMd        // selected row on desktop
        static let quote: CGFloat = MycelTokens.rQuote                  // reply quote inside a bubble
        static let card: CGFloat = MycelTokens.rLg       // list section groups
        static let panel: CGFloat = MycelTokens.rLg
        static let bubble: CGFloat = MycelTokens.rBubble // bubbles, photos
        static let composer: CGFloat = MycelTokens.rField               // composer field, request banner
        static let sheet: CGFloat = MycelTokens.rSheet                  // top corners of sheets
    }

    // MARK: Spacing (4-point grid)
    enum Space {
        static let xxs: CGFloat = MycelTokens.spaceXxs
        static let xs: CGFloat = MycelTokens.spaceXs
        static let s: CGFloat = MycelTokens.spaceS
        static let m: CGFloat = MycelTokens.spaceM
        static let l: CGFloat = MycelTokens.spaceL
        static let l2: CGFloat = MycelTokens.spaceL2
        static let xl: CGFloat = MycelTokens.spaceXl
        static let xxl: CGFloat = MycelTokens.spaceXxl
        static let xxxl: CGFloat = MycelTokens.spaceXxxl
    }

    // MARK: Type (DESIGN.md §3, hig-audit §1: Inter, scaled with Dynamic Type)

    /// One text role: the bundled Inter face, its size and line height at the default text
    /// size, tracking in em, and the system text style it scales with.
    struct TypeStyle {
        enum Face: Int, Comparable {
            case regular, medium, semibold, bold
            static func < (a: Face, b: Face) -> Bool { a.rawValue < b.rawValue }
        }
        let size: CGFloat
        let line: CGFloat
        var face: Face
        /// Tracking in em.
        var tracking: CGFloat
        /// Inter Display (display, callName) instead of Inter.
        var display: Bool
        var textStyle: Font.TextStyle
        /// Tabular figures (codes, times).
        var tabular: Bool
        /// A slashed zero too (codes people compare).
        var slashedZero: Bool

        /// The current platform's size of a token role.
        init(_ role: MycelTokens.TypeRole, slashedZero: Bool = false) {
            let t = role.current
            size = t.size
            line = t.line
            tracking = t.tracking
            display = t.family == .display
            tabular = t.numeric
            self.slashedZero = slashedZero && t.numeric
            switch t.weight {
            case .regular: face = .regular
            case .medium: face = .medium
            case .semibold: face = .semibold
            }
            switch t.relativeTo {
            case .largeTitle: textStyle = .largeTitle
            case .title: textStyle = .title
            case .title2: textStyle = .title2
            case .title3: textStyle = .title3
            case .headline: textStyle = .headline
            case .body: textStyle = .body
            case .callout: textStyle = .callout
            case .subheadline: textStyle = .subheadline
            case .footnote: textStyle = .footnote
            case .caption: textStyle = .caption
            case .caption2: textStyle = .caption2
            }
        }

        /// The PostScript name of the bundled face. Inter Display ships SemiBold and Bold.
        var fontName: String {
            if display { return face >= .bold ? "InterDisplay-Bold" : "InterDisplay-SemiBold" }
            switch face {
            case .regular: return "Inter-Regular"
            case .medium: return "Inter-Medium"
            case .semibold: return "Inter-SemiBold"
            case .bold: return "Inter-Bold"
            }
        }

        /// The font at the default size, scaling with Dynamic Type. Prefer `.mycelType(_:)`,
        /// which also scales line spacing and tracking and follows Bold Text.
        var font: Font {
            let base = Font.custom(fontName, size: size, relativeTo: textStyle)
            return tabular ? base.monospacedDigit() : base
        }

        /// The same role in another weight, e.g. quote names at 600.
        func weight(_ weight: Font.Weight) -> TypeStyle {
            var copy = self
            switch weight {
            case .bold, .heavy, .black: copy.face = .bold
            case .semibold: copy.face = .semibold
            case .medium: copy.face = .medium
            default: copy.face = .regular
            }
            return copy
        }

        /// Bold Text: custom fonts don't follow it on their own, so each role steps up.
        var bolder: TypeStyle {
            var copy = self
            copy.face = face == .regular ? .semibold : .bold
            return copy
        }

        /// How much Dynamic Type scales this role at a given size (1 on the Mac).
        func scale(at size: DynamicTypeSize) -> CGFloat {
            #if canImport(UIKit)
            let traits = UITraitCollection(preferredContentSizeCategory: UIContentSizeCategory(size))
            return UIFontMetrics(forTextStyle: textStyle.uiTextStyle).scaledValue(for: 1, compatibleWith: traits)
            #else
            return 1
            #endif
        }

        /// The extra space between lines that makes Inter's natural line (1.21 em) the
        /// role's line height.
        var extraLeading: CGFloat { max(0, line - size * 1.21) }

        /// A face with OpenType features (tabular figures, slashed zero) at a fixed point
        /// size: Dynamic Type is applied by the caller.
        func featured(at points: CGFloat) -> Font {
            var features: [[CFString: Any]] = [[kCTFontOpenTypeFeatureTag: "tnum", kCTFontOpenTypeFeatureValue: 1]]
            if slashedZero { features.append([kCTFontOpenTypeFeatureTag: "zero", kCTFontOpenTypeFeatureValue: 1]) }
            let descriptor = CTFontDescriptorCreateWithAttributes([
                kCTFontNameAttribute: fontName,
                kCTFontFeatureSettingsAttribute: features,
            ] as CFDictionary)
            return Font(CTFontCreateWithFontDescriptor(descriptor, points, nil))
        }
    }

    enum Typo {
        static let display = TypeStyle(MycelTokens.Typography.display)
        static let emptyTitle = TypeStyle(MycelTokens.Typography.emptyTitle)
        static let callName = TypeStyle(MycelTokens.Typography.callName)
        static let title = TypeStyle(MycelTokens.Typography.title)
        static let name = TypeStyle(MycelTokens.Typography.name)
        static let body = TypeStyle(MycelTokens.Typography.body)
        static let preview = TypeStyle(MycelTokens.Typography.preview)
        static let quote = TypeStyle(MycelTokens.Typography.quote)
        static let toast = TypeStyle(MycelTokens.Typography.toast)
        static let timer = TypeStyle(MycelTokens.Typography.timer)
        static let meta = TypeStyle(MycelTokens.Typography.meta)
        static let footnote = TypeStyle(MycelTokens.Typography.footnote)
        static let bubbleMeta = TypeStyle(MycelTokens.Typography.bubbleMeta)
        static let badge = TypeStyle(MycelTokens.Typography.badge)
        static let sectionLabel = TypeStyle(MycelTokens.Typography.sectionLabel)
        static let code = TypeStyle(MycelTokens.Typography.code, slashedZero: true)
        static let button = TypeStyle(MycelTokens.Typography.button)
    }

    static let title = Typo.title.font
    static let name = Typo.name.font
    static let body = Typo.body.font
    /// One-line previews under a name (chat list, contact rows).
    static let preview = Typo.preview.font
    static let meta = Typo.meta.font
    static let sectionLabel = Typo.sectionLabel.font
    static let badge = Typo.badge.font
    /// Codes, keys and raw values people compare or copy.
    static let code = Typo.code.font

    // MARK: Sizes (DESIGN.md §4)
    enum Size {
        static let chatRow: CGFloat = MycelTokens.Sizes.chatRow.current
        static let settingsRow: CGFloat = MycelTokens.Sizes.settingsRow.current
        static let chatHeader: CGFloat = MycelTokens.Sizes.chatHeader.current
        static let button: CGFloat = MycelTokens.Sizes.button.current
        static let ringButton: CGFloat = MycelTokens.Sizes.ringButton.current
        static let composerField: CGFloat = MycelTokens.Sizes.composerMin.current
        static let searchField: CGFloat = MycelTokens.Sizes.searchField.current
        static let segmented: CGFloat = MycelTokens.Sizes.segmented.current
        /// The smallest hit area: 44 on iPhone and iPad, 28 on the Mac (hig-audit §6).
        static let hitTarget: CGFloat = pd(MycelTokens.Sizes.hitTarget, 28)
        static let avatarRow: CGFloat = MycelTokens.Sizes.avatarList.current
        static let avatarHeader: CGFloat = MycelTokens.Sizes.avatarHeader.current
        static let avatarLarge: CGFloat = MycelTokens.Sizes.avatarProfile
        static let avatarSender: CGFloat = MycelTokens.Sizes.avatarSender
        static let iconButton: CGFloat = MycelTokens.Sizes.ringButton.current
        /// The fixed trailing slot on both lines of a chat row.
        static let rowTrailing: CGFloat = MycelTokens.Sizes.rowTrailing.current
        static let sidebarMin: CGFloat = 280
        static let sidebarIdeal: CGFloat = 320
        static let sidebarMax: CGFloat = 440
    }
}

#if canImport(UIKit)
extension Font.TextStyle {
    var uiTextStyle: UIFont.TextStyle {
        switch self {
        case .largeTitle: .largeTitle
        case .title: .title1
        case .title2: .title2
        case .title3: .title3
        case .headline: .headline
        case .subheadline: .subheadline
        case .callout: .callout
        case .footnote: .footnote
        case .caption: .caption1
        case .caption2: .caption2
        default: .body
        }
    }
}
#endif

/// Applies a type role: the Inter face, scaled with Dynamic Type; line spacing and
/// tracking scaled with it; one weight up under Bold Text; tabular figures for codes
/// and times.
struct MycelTypeModifier: ViewModifier {
    let style: Theme.TypeStyle
    @Environment(\.legibilityWeight) private var legibility
    @Environment(\.dynamicTypeSize) private var dynamicType

    func body(content: Content) -> some View {
        let role = legibility == .bold ? style.bolder : style
        let scale = role.scale(at: dynamicType)
        content
            .font(role.tabular ? role.featured(at: role.size * scale) : role.font)
            .tracking(role.tracking * role.size * scale)
            .lineSpacing(role.extraLeading * scale)
    }
}

extension View {
    /// Applies a type role: font, tracking and line height, all following Dynamic Type
    /// and Bold Text.
    func mycelType(_ style: Theme.TypeStyle) -> some View { modifier(MycelTypeModifier(style: style)) }
}

/// Inter ships inside the app (hig-audit §1). iOS and watchOS register it through
/// `UIAppFonts`; the Mac registers the bundled files at launch.
enum MycelFonts {
    static let files = ["Inter-Regular", "Inter-Medium", "Inter-SemiBold", "Inter-Bold",
                        "InterDisplay-SemiBold", "InterDisplay-Bold"]

    static func register() {
        #if os(macOS)
        let urls = files.compactMap { Bundle.main.url(forResource: $0, withExtension: "ttf") }
        CTFontManagerRegisterFontURLs(urls as CFArray, .process, true, nil)
        #endif
        #if DEBUG
        assert(CTFontCreateWithName("Inter-SemiBold" as CFString, 12, nil).postScriptName == "Inter-SemiBold",
               "Inter-SemiBold isn't bundled or registered: check UIAppFonts and the font resources.")
        #endif
    }
}

private extension CTFont {
    var postScriptName: String { CTFontCopyPostScriptName(self) as String }
}

// MARK: - Brand mark, lockup and loader

/// The pearl mycelium mark, bare, on any ground: no tile, ring, shadow or bevel
/// (DESIGN.md §7.17). Where the word fits, use MycelLockup instead.
struct MycelMark: View {
    var size: CGFloat = 28
    var body: some View {
        Image("MycelMark").resizable().interpolation(.high).scaledToFit()
            .frame(width: size, height: size).accessibilityHidden(true)
    }
}

/// The logo lockup (DESIGN.md §9): the bare mark with the outlined wordmark beside it,
/// 0.28 H apart. The wordmark is black on light grounds and white on black and on the
/// dark theme's grounds. The wordmark asset is drawn in a frame the height of the mark,
/// so it lines up without further maths.
struct MycelLockup: View {
    var height: CGFloat = 32
    var onBlack = false
    var body: some View {
        HStack(spacing: height * MycelTokens.lockupGapRatio) {
            MycelMark(size: height)
            Image("Wordmark").resizable().renderingMode(.template).interpolation(.high)
                .frame(width: height * MycelTokens.wordmarkWidthRatio, height: height)
                .foregroundStyle(onBlack ? Color.white : Theme.wordmark)
        }
        .accessibilityElement(children: .ignore)
        .accessibilityLabel("Mycel")
    }
}

/// The rendered tumble from `design/brand/mark-3d/loader`, the same frames every platform
/// plays: 192 frames at 60 fps (3.2 s), a 16 × 12 sheet, row-major, frame 0 the front
/// view. The sheets ship as WebP data sets in Loader.xcassets (48, 96 and 192 px cells).
@MainActor enum LoaderSprite {
    static let count = 192
    static let columns = 16
    static let fps = 60.0
    private static var cache: [Int: [CGImage]] = [:]

    /// The smallest render at or above the box's pixel size (DESIGN.md §7.16). The frames
    /// fill the box: the margin is already in the render.
    static func cell(for side: CGFloat, scale: CGFloat) -> Int {
        let pixels = side * scale
        return pixels <= 48 ? 48 : pixels <= 96 ? 96 : 192
    }

    static func frames(_ cell: Int) -> [CGImage] {
        if let hit = cache[cell] { return hit }
        guard let data = NSDataAsset(name: "MarkLoader\(cell)")?.data,
              let source = CGImageSourceCreateWithData(data as CFData, nil),
              let sheet = CGImageSourceCreateImageAtIndex(source, 0, nil) else { return [] }
        let frames = (0..<count).compactMap { index in
            sheet.cropping(to: CGRect(x: (index % columns) * cell, y: (index / columns) * cell, width: cell, height: cell))
        }
        cache[cell] = frames
        return frames
    }
}

/// The one loading indicator in Mycel (DESIGN.md §7.16): the rendered 3D mark tumbling on
/// every ground, played frame by frame from the shared sprite so it matches the other
/// platforms exactly. 24 inline, 40 for a panel, 96 on black screens. Shown only after
/// 400 ms of waiting. With Reduce Motion on: the still front frame, opacity 0.6 ↔ 1 over
/// 1.6 s. Use in place of ProgressView.
struct MycelLoader: View {
    enum Scale { case small, regular, large
        var points: CGFloat {
            switch self { case .small: MycelTokens.Sizes.loaderInline; case .regular, .large: MycelTokens.Sizes.loaderPanel }
        }
    }
    var scale: Scale = .regular
    var label: String? = nil
    /// On black screens: a 96 box.
    var onBlack = false
    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    @Environment(\.displayScale) private var displayScale
    @State private var shown = false

    private static let breath = MycelTokens.loaderReducedDuration

    var body: some View {
        let side = onBlack ? MycelTokens.Sizes.loaderOnBlack : scale.points
        let frames = LoaderSprite.frames(LoaderSprite.cell(for: side, scale: displayScale))
        VStack(spacing: Theme.Space.m) {
            TimelineView(.animation(paused: !shown)) { time in
                let elapsed = time.date.timeIntervalSinceReferenceDate
                Group {
                    if frames.isEmpty {
                        MycelMark(size: side * MycelTokens.markScale)
                    } else if reduceMotion {
                        let phase = elapsed.truncatingRemainder(dividingBy: Self.breath) / Self.breath
                        let low = MycelTokens.loaderReducedOpacityMin, high = MycelTokens.loaderReducedOpacityMax
                        Image(decorative: frames[0], scale: 1).resizable().interpolation(.high)
                            .opacity(low + (high - low) * (0.5 + 0.5 * cos(2 * .pi * phase)))
                    } else {
                        let index = Int(elapsed * LoaderSprite.fps) % LoaderSprite.count
                        Image(decorative: frames[index], scale: 1).resizable().interpolation(.high)
                    }
                }
                .frame(width: side, height: side)
            }
            if let label {
                Text(label).mycelType(Theme.Typo.meta).foregroundStyle(onBlack ? Theme.onBlack2 : Theme.ink2)
            }
        }
        .opacity(shown ? 1 : 0)
        .task {
            #if DEBUG
            if DebugHooks.loaderFrame != nil { shown = true; return }
            #endif
            try? await Task.sleep(nanoseconds: UInt64(MycelTokens.loaderShowAfter * 1_000_000_000))
            shown = true
        }
        .accessibilityElement(children: .ignore)
        .accessibilityLabel(label ?? "Loading")
    }
}

// MARK: - Avatar (DESIGN.md §7.2, hig-audit §3, §9)

/// How reachable a person is right now: "Nearby" (ochre) on the local network or
/// Bluetooth, "Online" (sea-glass) over the internet. No live connection is `nil`: no dot.
/// The two differ by shape too: online is a solid dot, nearby a dot with a white centre.
enum PeerPresence: Equatable {
    case nearby, online
    var label: String { self == .nearby ? String(localized: "Nearby") : String(localized: "Online") }
    var color: Color { self == .nearby ? Theme.nearby : Theme.online }
}

/// Avatar initials (hig-audit §10): up to two grapheme clusters, so emoji and CJK names
/// keep whole characters. One word gives its first two ("王小" for 王小明); several give
/// the first of the first and last word, ignoring words in brackets and non-letters.
enum Initials {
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

/// A person or group picture: their photo, or initials on a pale tint, with an optional
/// presence dot. `name` and the photo are looked up from contacts, chats and your profile
/// when not given. A key that is a group chat's id draws the group's two-circle construction.
struct Avatar: View {
    let key: String
    var name: String? = nil
    var size: CGFloat = Theme.Size.avatarRow
    var presence: PeerPresence? = nil
    /// The ground the avatar sits on: rings around the presence dot and group circles use it.
    var ring: Color = Theme.surface

    var body: some View {
        if name == nil, let group = Self.group(for: key) {
            GroupAvatar(chat: group, size: size, ring: ring)
        } else {
            ToneAvatar(key: key, name: name ?? Self.name(for: key), photo: Self.photo(for: key), size: size,
                       presence: presence, ring: ring)
        }
    }

    /// The name behind an id: you, a contact, a chat member or a chat title.
    @MainActor static func name(for key: String) -> String? {
        let model = ChatsModel.shared
        if let profile = model.profile, profile.id == key { return profile.name }
        if let friend = model.friends.first(where: { $0.id == key }) { return friend.name }
        for chat in model.chats {
            if let member = chat.members.first(where: { $0.id == key }) { return member.name }
        }
        return model.chats.first { $0.matches(key) }?.title
    }

    /// The photo behind an id: yours, a contact's or a chat member's.
    @MainActor static func photo(for key: String) -> ChatMessage.Attachment? {
        let model = ChatsModel.shared
        if let profile = model.profile, profile.id == key { return profile.photo }
        if let photo = model.friends.first(where: { $0.id == key })?.photo { return photo }
        for chat in model.chats {
            if let photo = chat.members.first(where: { $0.id == key })?.photo { return photo }
        }
        return nil
    }

    @MainActor private static func group(for key: String) -> Chat? {
        ChatsModel.shared.chats.first { !$0.direct && $0.matches(key) }
    }
}

/// One circle: the person's photo filling it, else 600 initials in avatar-ink on the
/// pale tint. Either way a 1 px avatar-edge ring sits inside. Initials don't scale with
/// Dynamic Type and are never below 11: 24 → 11, 32 → 13, 40 → 16, 48 → 18, 64 → 24,
/// 96 → 36.
struct ToneAvatar: View {
    let key: String
    let name: String?
    var photo: ChatMessage.Attachment? = nil
    var size: CGFloat = Theme.Size.avatarRow
    var presence: PeerPresence? = nil
    var ring: Color = Theme.surface
    var showsInitials = true

    static func initialsSize(_ size: CGFloat) -> CGFloat {
        switch size {
        case ..<30: return 11
        case ..<36: return 13
        case ..<44: return 16
        case ..<56: return 18
        default: return (size * 0.375).rounded()
        }
    }

    var body: some View {
        let letters = name.map { Initials.of($0) } ?? ""
        ZStack {
            Circle().fill(Theme.tint(for: key))
            if showsInitials, !letters.isEmpty {
                Text(letters)
                    .font(.custom(Theme.Typo.name.weight(.semibold).fontName, fixedSize: Self.initialsSize(size)))
                    .foregroundStyle(Theme.avatarInk(for: key)).lineLimit(1).minimumScaleFactor(0.6)
                    .padding(.horizontal, size * 0.08)
            } else if showsInitials {
                Image(systemName: "person.fill").font(.system(size: size * 0.42))
                    .foregroundStyle(Theme.avatarInk(for: key))
            }
            if let photo { AvatarPhoto(photo: photo, side: size) }
        }
        .frame(width: size, height: size)
        .overlay(Circle().strokeBorder(Theme.avatarEdge, lineWidth: 1))
        .clipShape(Circle())
        .overlay(alignment: .bottomTrailing) {
            // 0.25 × the avatar with a 2 ring in the ground colour; the ring's box touches
            // the avatar's bottom-right corner. No dot on 24 or 96 avatars.
            if let presence, size > 24, size < 96 {
                AvatarPresenceDot(presence: presence, diameter: (size * MycelTokens.presenceRatio).rounded(), ring: ring)
            }
        }
        .accessibilityHidden(true)
    }
}

/// Someone nearby who hides their name: a pale fill circle with an ink-2 person glyph.
struct AnonymousAvatar: View {
    var size: CGFloat = Theme.Size.avatarRow
    var body: some View {
        Image(systemName: "person.fill").font(.system(size: size * 0.42)).foregroundStyle(Theme.ink2)
            .frame(width: size, height: size)
            .background(Theme.fill, in: Circle())
            .overlay(Circle().strokeBorder(Theme.avatarEdge, lineWidth: 1))
            .accessibilityHidden(true)
    }
}

/// A profile photo filling its circle. Decoded once per blob and kept for the session;
/// fetched first when it isn't on this device yet. Smart Invert leaves it alone.
struct AvatarPhoto: View {
    let photo: ChatMessage.Attachment
    let side: CGFloat
    @State private var image: CGImage?
    @Environment(\.displayScale) private var displayScale

    var body: some View {
        Group {
            if let image {
                Image(decorative: image, scale: displayScale).resizable().scaledToFill()
                    .accessibilityIgnoresInvertColors()
            } else {
                Color.clear
            }
        }
        .frame(width: side, height: side)
        .task(id: photo.blob) { image = await AvatarPhotoCache.shared.image(photo, pixels: side * displayScale) }
    }
}

/// Decoded avatar photos by blob, at the largest size asked for so far.
@MainActor final class AvatarPhotoCache {
    static let shared = AvatarPhotoCache()
    private var images: [String: CGImage] = [:]

    func image(_ photo: ChatMessage.Attachment, pixels: CGFloat) async -> CGImage? {
        if let hit = images[photo.blob], CGFloat(max(hit.width, hit.height)) >= pixels { return hit }
        var path = photo.localPath
        if path == nil { path = try? await ChatsModel.shared.engine.call("fetch_attachment", ["blob": photo.blob]) }
        guard let path else { return nil }
        let decoded = await Task.detached(priority: .utility) { Self.decode(path, pixels: pixels) }.value
        if let decoded { images[photo.blob] = decoded }
        return decoded
    }

    /// Forgets a photo that was replaced, so the next draw decodes the new file.
    func forget(_ blob: String) { images[blob] = nil }

    nonisolated private static func decode(_ path: String, pixels: CGFloat) -> CGImage? {
        guard let source = CGImageSourceCreateWithURL(URL(fileURLWithPath: path) as CFURL, nil) else { return nil }
        let options: [CFString: Any] = [kCGImageSourceCreateThumbnailFromImageAlways: true,
                                        kCGImageSourceCreateThumbnailWithTransform: true,
                                        kCGImageSourceThumbnailMaxPixelSize: max(64, pixels)]
        return CGImageSourceCreateThumbnailAtIndex(source, 0, options as CFDictionary)
    }
}

/// The presence dot on an avatar, ringed in the colour behind it. Online is solid;
/// nearby has a white centre, 0.33 × the dot, so the two differ by shape as well.
struct AvatarPresenceDot: View {
    let presence: PeerPresence
    var diameter: CGFloat = 12
    var ring: Color = Theme.surface
    var body: some View {
        Circle().fill(presence.color)
            .overlay { if presence == .nearby { Circle().fill(Color.white).frame(width: diameter * 0.33) } }
            .frame(width: diameter, height: diameter)
            .padding(2)
            .background(Circle().fill(ring))
            .accessibilityHidden(true)
    }
}

/// A chat's picture: the other person in a one-to-one chat; for a group chat two circles
/// of 0.625 × the slot, the back one top-right, the front one bottom-left with a 2 ring in
/// the ground colour. Below 48 the back circle drops its initials.
struct GroupAvatar: View {
    let chat: Chat
    var size: CGFloat = Theme.Size.avatarRow
    var presence: PeerPresence? = nil
    var ring: Color = Theme.surface

    var body: some View {
        let others = chat.members.filter { !$0.isMe && $0.role != "keeper" }
        if chat.isSelfChat {
            Image(systemName: "bookmark.fill")
                .font(.system(size: size * 0.43, weight: .medium))
                .foregroundStyle(Theme.accent)
                .frame(width: size, height: size)
                .background(Theme.accentSoft, in: Circle())
                .accessibilityHidden(true)
        } else if chat.direct, let other = others.first {
            ToneAvatar(key: other.id, name: other.name, photo: other.photo, size: size, presence: presence, ring: ring)
        } else if others.count < 2 {
            ToneAvatar(key: chat.id, name: chat.title, size: size, ring: ring)
        } else {
            let small = (size * MycelTokens.groupAvatarRatio).rounded()
            ZStack {
                ToneAvatar(key: others[1].id, name: others[1].name, photo: others[1].photo, size: small,
                           showsInitials: size >= 48)
                    .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topTrailing)
                ToneAvatar(key: others[0].id, name: others[0].name, photo: others[0].photo, size: small)
                    .padding(2).background(Circle().fill(ring))
                    .padding(-2)
                    .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .bottomLeading)
            }
            .frame(width: size, height: size)
            .accessibilityHidden(true)
        }
    }
}

// MARK: - Buttons (DESIGN.md §7.9)

/// Height 44 (desktop 32) at the least, radius full, padding 0 × 20 (desktop 0 × 14),
/// label in the button role. One primary per view. Disabled: 40 % opacity.
struct MycelButtonStyle: ButtonStyle {
    enum Kind { case primary, secondary, quiet, quietDanger, destructive }
    var kind: Kind = .primary
    var fullWidth = false
    /// On a black brand screen: the light theme's accent whatever the appearance.
    var onBlack = false
    func makeBody(configuration: Configuration) -> some View {
        StyledBody(configuration: configuration, kind: kind, fullWidth: fullWidth, onBlack: onBlack)
    }
    private struct StyledBody: View {
        let configuration: Configuration
        let kind: Kind
        let fullWidth: Bool
        let onBlack: Bool
        @Environment(\.onFill) private var onFill
        @Environment(\.isEnabled) private var enabled
        var body: some View {
            let pressed = configuration.isPressed && enabled
            configuration.label
                .mycelType(Theme.Typo.button)
                .multilineTextAlignment(.center)
                .foregroundStyle(foreground)
                .padding(.horizontal, kind == .quiet || kind == .quietDanger ? Theme.Space.m : pd(20, 14))
                .padding(.vertical, Theme.Space.xs)
                .frame(minHeight: Theme.Size.button)
                .frame(maxWidth: fullWidth ? .infinity : nil)
                .background(background(pressed), in: Capsule())
                .overlay {
                    if kind == .secondary { Capsule().strokeBorder(Theme.line, lineWidth: 1) }
                    if kind == .destructive && pressed { Capsule().fill(Theme.quoteFill) }
                }
                .opacity(enabled ? 1 : 0.4)
                .contentShape(Capsule())
                .mycelHover()
        }
        private var foreground: Color {
            switch kind {
            case .primary: onBlack ? Theme.OnBlack.onAccent : Theme.onAccent
            case .secondary: Theme.ink
            case .quiet: Theme.accent
            case .quietDanger, .destructive: Theme.danger
            }
        }
        private func background(_ pressed: Bool) -> Color {
            switch kind {
            case .primary:
                onBlack ? (pressed ? Theme.OnBlack.accentPressed : Theme.OnBlack.accent)
                        : (pressed ? Theme.accentPressed : Theme.accent)
            case .secondary: pressed ? Theme.pressed(onFill: onFill) : Theme.raised
            case .quiet, .quietDanger: pressed ? Theme.pressed(onFill: onFill) : Color.clear
            case .destructive: Theme.dangerSoft
            }
        }
    }
}

/// The one main action on a screen.
struct PrimaryButtonStyle: ButtonStyle {
    var fullWidth = false
    var onBlack = false
    func makeBody(configuration: Configuration) -> some View {
        MycelButtonStyle(kind: .primary, fullWidth: fullWidth, onBlack: onBlack).makeBody(configuration: configuration)
    }
}

/// Secondary (raised with a line ring), or destructive (danger on danger-soft).
struct SecondaryButtonStyle: ButtonStyle {
    var fullWidth = false
    var destructive = false
    func makeBody(configuration: Configuration) -> some View {
        MycelButtonStyle(kind: destructive ? .destructive : .secondary, fullWidth: fullWidth)
            .makeBody(configuration: configuration)
    }
}

/// The ring button (DESIGN.md §7.7): 40 circle (desktop 32), a 1 `line` ring inside,
/// glyph 20 in ink, scaling with Dynamic Type. The hit area is 44 on touch screens.
struct RingButtonStyle: ButtonStyle {
    var size: CGFloat = Theme.Size.ringButton
    var isOn = false
    func makeBody(configuration: Configuration) -> some View {
        StyledBody(configuration: configuration, size: size, isOn: isOn)
    }
    private struct StyledBody: View {
        let configuration: Configuration
        let size: CGFloat
        let isOn: Bool
        @Environment(\.isEnabled) private var enabled
        @ScaledMetric(relativeTo: .body) private var glyphScale: CGFloat = 1
        @State private var hovering = false
        var body: some View {
            configuration.label
                .labelStyle(.iconOnly)
                .font(.system(size: size * 0.45 * min(glyphScale, 1.6), weight: .regular))
                .foregroundStyle(isOn ? Theme.accent : Theme.ink)
                .frame(width: size, height: size)
                .background(isOn ? Theme.accentSoft : (configuration.isPressed || hovering) && enabled ? Theme.surface2 : Color.clear,
                            in: Circle())
                .overlay(Circle().strokeBorder(isOn ? Color.clear : Theme.line, lineWidth: 1))
                .opacity(enabled ? 1 : 0.4)
                .frame(minWidth: Theme.Size.hitTarget, minHeight: Theme.Size.hitTarget)
                .contentShape(Circle().inset(by: -2))
                .onHover { hovering = $0 }
                .mycelHover()
        }
    }
}

/// Bare icon button (no ring): back, close, composer buttons. Glyph in ink-2 by default.
/// The drawing stays `side`; the hit area grows to 44 on touch screens.
struct QuietIconButtonStyle: ButtonStyle {
    var side: CGFloat = Theme.Size.iconButton
    var tint: Color = Theme.ink2
    func makeBody(configuration: Configuration) -> some View {
        StyledBody(configuration: configuration, side: side, tint: tint)
    }
    private struct StyledBody: View {
        let configuration: Configuration
        let side: CGFloat
        let tint: Color
        @Environment(\.isEnabled) private var enabled
        @State private var hovering = false
        var body: some View {
            configuration.label
                .labelStyle(.iconOnly)
                .foregroundStyle(hovering && enabled ? Theme.ink : tint)
                .frame(width: side, height: side)
                .background(configuration.isPressed ? Theme.surface3 : (hovering && enabled ? Theme.surface2 : Color.clear), in: Circle())
                .frame(minWidth: Theme.Size.hitTarget, minHeight: Theme.Size.hitTarget)
                .contentShape(Rectangle())
                .opacity(enabled ? 1 : 0.4)
                .onHover { hovering = $0 }
                .mycelHover()
        }
    }
}

extension View {
    /// The iPad pointer highlight on custom buttons; nothing elsewhere.
    @ViewBuilder func mycelHover() -> some View {
        #if os(iOS)
        hoverEffect(.highlight)
        #else
        self
        #endif
    }
}

/// Paper toggle (DESIGN.md §7.10, hig-audit §5): track 44 × 26 (desktop 32 × 18), inset 2.
/// On: accent, the thumb white (accent-ink in dark). Off: surface-3 with a 1.5
/// toggle-off-ring on the track and on the thumb. The whole row is the control: tapping
/// the label toggles too, it reads as one toggle with its label as the name, and at
/// accessibility text sizes the switch drops below the label.
struct MycelToggleStyle: ToggleStyle {
    func makeBody(configuration: Configuration) -> some View {
        StyledBody(configuration: configuration)
    }
    private struct StyledBody: View {
        let configuration: Configuration
        @Environment(\.isEnabled) private var enabled
        @Environment(\.dynamicTypeSize) private var typeSize
        @Environment(\.accessibilityReduceMotion) private var reduceMotion
        var body: some View {
            Button { configuration.isOn.toggle() } label: {
                let layout = typeSize.isAccessibilitySize
                    ? AnyLayout(VStackLayout(alignment: .leading, spacing: Theme.Space.s))
                    : AnyLayout(HStackLayout(spacing: Theme.Space.m))
                layout {
                    configuration.label
                    if !typeSize.isAccessibilitySize { Spacer(minLength: 0) }
                    MycelSwitch(isOn: configuration.isOn, reduceMotion: reduceMotion)
                        .opacity(enabled ? 1 : 0.4)
                }
                .contentShape(Rectangle())
            }
            .buttonStyle(.plain)
            .sensoryFeedback(.selection, trigger: configuration.isOn)
            .accessibilityElement(children: .combine)
            .accessibilityRemoveTraits(.isButton)
            .accessibilityAddTraits(.isToggle)
            .accessibilityValue(configuration.isOn ? Text("On") : Text("Off"))
        }
    }
}

/// The drawn switch, without a label or hit area of its own.
private struct MycelSwitch: View {
    let isOn: Bool
    let reduceMotion: Bool
    var body: some View {
        let width = MycelTokens.Sizes.toggleWidth.current, height = MycelTokens.Sizes.toggleHeight.current
        Capsule().fill(isOn ? Theme.accent : Theme.surface3)
            .overlay { if !isOn { Capsule().strokeBorder(Theme.toggleOffRing, lineWidth: 1.5) } }
            .overlay(alignment: isOn ? .trailing : .leading) {
                Circle().fill(isOn ? Theme.toggleThumbOn : Color.white)
                    .overlay { if !isOn { Circle().strokeBorder(Theme.toggleOffRing, lineWidth: 1.5) } }
                    .frame(width: height - 4, height: height - 4)
                    .shadow(color: Theme.shadow.opacity(0.2), radius: 1, y: 1)
                    .padding(2)
            }
            .frame(width: width, height: height)
            .frame(minHeight: pd(Theme.Size.hitTarget, 22))
            .animation(reduceMotion ? nil : .timingCurve(MycelTokens.easeMove.x1, MycelTokens.easeMove.y1, MycelTokens.easeMove.x2,
                                                          MycelTokens.easeMove.y2, duration: MycelTokens.durToggle), value: isOn)
    }
}

// MARK: - List section (DESIGN.md §7.11)

/// A labelled group of rows: label sectionLabel ink-3, sentence case, 16 in and 8 above;
/// the group `fill`, radius 16, no ring; footnote 13/18 ink-3, 8 below, 16 in.
struct Card<Content: View>: View {
    var title: Text? = nil
    var footer: Text? = nil
    @ViewBuilder var content: Content
    @Environment(\.pageGround) private var ground

    init(title: LocalizedStringKey? = nil, footer: LocalizedStringKey? = nil, @ViewBuilder content: () -> Content) {
        self.title = title.map { Text($0) }
        self.footer = footer.map { Text($0) }
        self.content = content()
    }
    init(verbatimTitle title: String?, footer: String? = nil, @ViewBuilder content: () -> Content) {
        self.title = title.map { Text(verbatim: $0) }
        self.footer = footer.map { Text(verbatim: $0) }
        self.content = content()
    }
    init(title: LocalizedStringKey? = nil, footerText: Text?, @ViewBuilder content: () -> Content) {
        self.title = title.map { Text($0) }
        self.footer = footerText
        self.content = content()
    }

    var body: some View {
        VStack(alignment: .leading, spacing: Theme.Space.s) {
            if let title {
                title.mycelType(Theme.Typo.sectionLabel).foregroundStyle(Theme.ink3)
                    .padding(.horizontal, Theme.Space.l)
                    .accessibilityAddTraits(.isHeader)
            }
            VStack(spacing: 0) { content }
                .environment(\.onFill, true)
                .background(ground == Theme.raised ? Theme.sheetGroup : Theme.fill,
                            in: RoundedRectangle(cornerRadius: Theme.Radius.card, style: .continuous))
                .clipShape(RoundedRectangle(cornerRadius: Theme.Radius.card, style: .continuous))
            if let footer {
                footer.mycelType(Theme.Typo.footnote).foregroundStyle(Theme.ink3)
                    .padding(.horizontal, Theme.Space.l).fixedSize(horizontal: false, vertical: true)
            }
        }
    }
}

/// One row in a list section: height 52 (desktop 40) at the least, padding 0 × 16, gap 12;
/// an optional bare ink-2 glyph (no tile); label body ink; hairline line-soft from the
/// label start.
struct CardRow<Trailing: View>: View {
    var icon: String? = nil
    var destructive = false
    let title: Text
    var detail: Text? = nil
    var showsDivider = true
    @ViewBuilder var trailing: Trailing

    init(icon: String? = nil, destructive: Bool = false, title: LocalizedStringKey, detail: LocalizedStringKey? = nil,
         showsDivider: Bool = true, @ViewBuilder trailing: () -> Trailing) {
        self.icon = icon
        self.destructive = destructive
        self.title = Text(title)
        self.detail = detail.map { Text($0) }
        self.showsDivider = showsDivider
        self.trailing = trailing()
    }
    init(icon: String? = nil, destructive: Bool = false, verbatim title: String, detail: String? = nil,
         showsDivider: Bool = true, @ViewBuilder trailing: () -> Trailing) {
        self.icon = icon
        self.destructive = destructive
        self.title = Text(verbatim: title)
        self.detail = detail.map { Text(verbatim: $0) }
        self.showsDivider = showsDivider
        self.trailing = trailing()
    }
    init(icon: String? = nil, destructive: Bool = false, titleText: Text, detailText: Text? = nil,
         showsDivider: Bool = true, @ViewBuilder trailing: () -> Trailing) {
        self.icon = icon
        self.destructive = destructive
        self.title = titleText
        self.detail = detailText
        self.showsDivider = showsDivider
        self.trailing = trailing()
    }

    var body: some View {
        HStack(spacing: Theme.Space.m) {
            if let icon { SettingsIcon(symbol: icon, destructive: destructive) }
            VStack(alignment: .leading, spacing: 2) {
                title.mycelType(Theme.Typo.body).foregroundStyle(destructive ? Theme.danger : Theme.ink)
                    .fixedSize(horizontal: false, vertical: true)
                if let detail {
                    detail.mycelType(Theme.Typo.meta).foregroundStyle(Theme.ink2)
                        .fixedSize(horizontal: false, vertical: true)
                }
            }
            Spacer(minLength: Theme.Space.s)
            trailing
        }
        .padding(.horizontal, Theme.Space.l)
        .padding(.vertical, detail == nil ? Theme.Space.xs : 10)
        .frame(minHeight: Theme.Size.settingsRow)
        .contentShape(Rectangle())
        .overlay(alignment: .bottom) {
            if showsDivider {
                Rectangle().fill(Theme.lineSoft).frame(height: 1)
                    .padding(.leading, icon == nil ? Theme.Space.l : Theme.Space.l + SettingsIcon.size + Theme.Space.m)
            }
        }
    }
}

extension CardRow where Trailing == EmptyView {
    init(icon: String? = nil, destructive: Bool = false, title: LocalizedStringKey, detail: LocalizedStringKey? = nil,
         showsDivider: Bool = true) {
        self.init(icon: icon, destructive: destructive, title: title, detail: detail, showsDivider: showsDivider) { EmptyView() }
    }
    init(icon: String? = nil, destructive: Bool = false, verbatim title: String, detail: String? = nil,
         showsDivider: Bool = true) {
        self.init(icon: icon, destructive: destructive, verbatim: title, detail: detail, showsDivider: showsDivider) { EmptyView() }
    }
}

/// A settings row that is a toggle from edge to edge (hig-audit §5): the label names it
/// for VoiceOver and Voice Control, and tapping anywhere on the row flips it.
struct ToggleRow: View {
    var icon: String? = nil
    let title: Text
    var detail: Text? = nil
    @Binding var isOn: Bool
    var showsDivider = true

    init(icon: String? = nil, _ title: LocalizedStringKey, detail: LocalizedStringKey? = nil, isOn: Binding<Bool>,
         showsDivider: Bool = true) {
        self.icon = icon
        self.title = Text(title)
        self.detail = detail.map { Text($0) }
        _isOn = isOn
        self.showsDivider = showsDivider
    }
    init(icon: String? = nil, verbatim title: String, detail: String? = nil, isOn: Binding<Bool>, showsDivider: Bool = true) {
        self.icon = icon
        self.title = Text(verbatim: title)
        self.detail = detail.map { Text(verbatim: $0) }
        _isOn = isOn
        self.showsDivider = showsDivider
    }

    var body: some View {
        Toggle(isOn: $isOn) {
            HStack(spacing: Theme.Space.m) {
                if let icon { SettingsIcon(symbol: icon) }
                VStack(alignment: .leading, spacing: 2) {
                    title.mycelType(Theme.Typo.body).foregroundStyle(Theme.ink)
                        .fixedSize(horizontal: false, vertical: true)
                    if let detail {
                        detail.mycelType(Theme.Typo.meta).foregroundStyle(Theme.ink2)
                            .fixedSize(horizontal: false, vertical: true)
                    }
                }
            }
        }
        .toggleStyle(MycelToggleStyle())
        .padding(.horizontal, Theme.Space.l)
        .padding(.vertical, detail == nil ? Theme.Space.xs : 10)
        .frame(minHeight: Theme.Size.settingsRow)
        .overlay(alignment: .bottom) {
            if showsDivider {
                Rectangle().fill(Theme.lineSoft).frame(height: 1)
                    .padding(.leading, icon == nil ? Theme.Space.l : Theme.Space.l + SettingsIcon.size + Theme.Space.m)
            }
        }
    }
}

/// The glyph at the start of a settings row: bare, ink-2, no tile (Paper 13, dark
/// refinements); danger on destructive rows. It scales with Dynamic Type.
struct SettingsIcon: View {
    static var size: CGFloat { pd(28, 22) }
    let symbol: String
    var destructive = false
    @ScaledMetric(relativeTo: .body) private var glyph: CGFloat = pd(17, 14)
    var body: some View {
        Image(systemName: symbol).font(.system(size: glyph, weight: .regular))
            .foregroundStyle(destructive ? Theme.danger : Theme.ink2)
            .frame(minWidth: Self.size, minHeight: Self.size)
            .accessibilityHidden(true)
    }
}

/// Chevron 16 ink-3 for rows that open another screen. It points forward, so it flips
/// in right-to-left languages.
struct Disclosure: View {
    @ScaledMetric(relativeTo: .body) private var glyph: CGFloat = pd(13, 11)
    var body: some View {
        Image(systemName: "chevron.forward").font(.system(size: glyph, weight: .semibold)).foregroundStyle(Theme.ink3)
            .frame(minWidth: 16).accessibilityHidden(true)
    }
}

/// True inside a grey `fill` group, so pressed states step to fill-pressed.
private struct OnFillKey: EnvironmentKey { static let defaultValue = false }
extension EnvironmentValues {
    var onFill: Bool {
        get { self[OnFillKey.self] }
        set { self[OnFillKey.self] = newValue }
    }
}

/// Draws a row as pressed for review screenshots (DEBUG `MYCEL_DEBUG_PRESSED`).
private struct DebugPressedKey: EnvironmentKey { static let defaultValue = false }
extension EnvironmentValues {
    var debugPressed: Bool {
        get { self[DebugPressedKey.self] }
        set { self[DebugPressedKey.self] = newValue }
    }
}
extension View {
    /// Marks the row named `title`, so `MYCEL_DEBUG_PRESSED=<title>` draws it pressed.
    func debugPressable(_ title: String) -> some View {
        #if DEBUG
        environment(\.debugPressed, DebugHooks.pressed == title)
        #else
        self
        #endif
    }
}

/// A row inside a fill group (settings links): fill-pressed while pressed.
struct GroupRowButtonStyle: ButtonStyle {
    func makeBody(configuration: Configuration) -> some View { RowBody(configuration: configuration) }
    private struct RowBody: View {
        let configuration: Configuration
        @Environment(\.debugPressed) private var debugPressed
        var body: some View {
            configuration.label
                .background(configuration.isPressed || debugPressed ? Theme.fillPressed : Color.clear)
                .contentShape(Rectangle())
                .mycelHover()
        }
    }
}

/// The ground a `Page` draws on.
private struct PageGroundKey: EnvironmentKey { static let defaultValue = Theme.ground }
extension EnvironmentValues {
    var pageGround: Color {
        get { self[PageGroundKey.self] }
        set { self[PageGroundKey.self] = newValue }
    }
}

/// A full-height scrolling page for settings-style screens, sections 24 apart. It sits
/// under a system bar, so the bar's soft scroll edge stays on.
struct Page<Content: View>: View {
    var maxWidth: CGFloat = 560
    @ViewBuilder var content: Content
    @Environment(\.pageGround) private var ground
    @Environment(\.inShellPanel) private var inPanel
    var body: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: Theme.Space.xl) { content }
                .padding(.horizontal, pd(Theme.Space.l, Theme.Space.xl))
                .padding(.top, inPanel ? Theme.Space.s : Theme.Space.l).padding(.bottom, Theme.Space.xxl)
                .frame(maxWidth: maxWidth, alignment: .leading)
                .frame(maxWidth: .infinity)
        }
        .background(ground)
        .modifier(SoftTopScrollEdge())
    }
}

/// Under a system bar: content fades and blurs where it meets the bar (Liquid Glass).
struct SoftTopScrollEdge: ViewModifier {
    func body(content: Content) -> some View {
        if #available(macOS 26.0, iOS 26.0, *) {
            content.scrollEdgeEffectStyle(.soft, for: .top)
        } else {
            content
        }
    }
}

/// Keeps the system's soft scroll-edge blur off the top of a pane that draws its own
/// header on a flat surface (the Mac sidebar).
struct NoTopScrollEdge: ViewModifier {
    func body(content: Content) -> some View {
        if #available(macOS 26.0, iOS 26.0, *) {
            content.scrollEdgeEffectHidden(true, for: .top)
        } else {
            content
        }
    }
}

/// Count badge (DESIGN.md §7.1): height 20 at the least, min width 20, radius full,
/// padding 0 × 6, badge type, tabular. Unread: accent / accent-ink. Muted: surface-3 /
/// ink-2. 99+.
struct CountBadge: View {
    let count: Int
    var muted = false
    var body: some View {
        Text(count > 99 ? "99+" : "\(count)").mycelType(Theme.Typo.badge).monospacedDigit()
            .foregroundStyle(muted ? Theme.ink2 : Theme.onAccent)
            .padding(.horizontal, 6).frame(minWidth: MycelTokens.Sizes.badge, minHeight: MycelTokens.Sizes.badge)
            .background(muted ? Theme.surface3 : Theme.accent, in: Capsule())
            .accessibilityLabel(Text("\(count) unread"))
    }
}

/// Coloured dot for connection state.
struct StatusDot: View {
    let color: Color
    var body: some View { Circle().fill(color).frame(width: 8, height: 8).accessibilityHidden(true) }
}

/// A text field on raised with a 1 line ring, for forms (names, codes). A focused field
/// takes the 2 focus ring; a field with an error takes a danger ring.
struct FieldStyle: ViewModifier {
    var invalid = false
    var style: Theme.TypeStyle = Theme.Typo.body
    @FocusState private var focused: Bool
    func body(content: Content) -> some View {
        content.textFieldStyle(.plain).mycelType(style).foregroundStyle(Theme.ink)
            .focused($focused)
            .padding(.horizontal, Theme.Space.l).padding(.vertical, pd(10, 7))
            .frame(minHeight: Theme.Size.searchField)
            .background(Theme.raised, in: RoundedRectangle(cornerRadius: Theme.Radius.field + 2, style: .continuous))
            .overlay(RoundedRectangle(cornerRadius: Theme.Radius.field + 2, style: .continuous)
                .strokeBorder(invalid ? Theme.danger : focused ? Theme.focusRing : Theme.line, lineWidth: invalid || focused ? 2 : 1))
    }
}
extension View {
    func mycelField(invalid: Bool = false, style: Theme.TypeStyle = Theme.Typo.body) -> some View {
        modifier(FieldStyle(invalid: invalid, style: style))
    }
}

/// Empty state (DESIGN.md §7.13): centred; a 28 glyph in ink-3 (or the lockup on first
/// run), title emptyTitle 16 below a glyph (24 below the lockup), body preview ink-2 max
/// 280 and 6 below, one primary button 20 below.
struct EmptyState<Actions: View>: View {
    var symbol: String? = nil
    var lockup = false
    let title: Text
    var message: Text? = nil
    @ViewBuilder var actions: Actions
    @ScaledMetric(relativeTo: .title3) private var glyph: CGFloat = 24

    init(symbol: String? = nil, lockup: Bool = false, title: LocalizedStringKey, message: LocalizedStringKey? = nil,
         @ViewBuilder actions: () -> Actions) {
        self.symbol = symbol
        self.lockup = lockup
        self.title = Text(title)
        self.message = message.map { Text($0) }
        self.actions = actions()
    }
    init(symbol: String? = nil, lockup: Bool = false, titleText: Text, messageText: Text? = nil,
         @ViewBuilder actions: () -> Actions) {
        self.symbol = symbol
        self.lockup = lockup
        self.title = titleText
        self.message = messageText
        self.actions = actions()
    }

    var body: some View {
        VStack(spacing: 0) {
            if let symbol {
                Image(systemName: symbol).font(.system(size: glyph, weight: .regular)).foregroundStyle(Theme.ink3)
                    .frame(minWidth: 28, minHeight: 28).padding(.bottom, Theme.Space.l)
                    .accessibilityHidden(true)
            } else if lockup {
                MycelLockup(height: 32).padding(.bottom, Theme.Space.xl)
            }
            title.mycelType(Theme.Typo.emptyTitle).foregroundStyle(Theme.ink)
                .multilineTextAlignment(.center).accessibilityAddTraits(.isHeader)
            if let message {
                message.mycelType(Theme.Typo.preview).foregroundStyle(Theme.ink2).multilineTextAlignment(.center)
                    .frame(maxWidth: 280).fixedSize(horizontal: false, vertical: true)
                    .padding(.top, 6)
            }
            actions.padding(.top, Theme.Space.l2)
        }
        .padding(Theme.Space.xl)
    }
}
extension EmptyState where Actions == EmptyView {
    init(symbol: String? = nil, lockup: Bool = false, title: LocalizedStringKey, message: LocalizedStringKey? = nil) {
        self.init(symbol: symbol, lockup: lockup, title: title, message: message) { EmptyView() }
    }
    init(symbol: String? = nil, lockup: Bool = false, titleText: Text, messageText: Text? = nil) {
        self.init(symbol: symbol, lockup: lockup, titleText: titleText, messageText: messageText) { EmptyView() }
    }
}

/// Keyboard focus on the Mac and iPad (hig-audit §10): a 2 focus-ring, 2 outside the
/// element, with a ground-coloured gap, following the element's shape.
struct FocusRing<S: InsettableShape>: ViewModifier {
    let shape: S
    var focused: Bool
    var ground: Color = Theme.ground
    func body(content: Content) -> some View {
        content.overlay {
            if focused {
                shape.inset(by: -2).strokeBorder(ground, lineWidth: 2)
                    .overlay(shape.inset(by: -4).strokeBorder(Theme.focusRing, lineWidth: 2))
                    .allowsHitTesting(false)
            }
        }
    }
}
extension View {
    func mycelFocusRing<S: InsettableShape>(_ shape: S, focused: Bool, ground: Color = Theme.ground) -> some View {
        modifier(FocusRing(shape: shape, focused: focused, ground: ground))
    }
}

/// Reduce Motion (hig-audit §7): every slide becomes a fade.
extension Animation {
    /// Enter timing from the tokens, or a short fade under Reduce Motion.
    static func mycelEnter(reduceMotion: Bool) -> Animation {
        reduceMotion ? .linear(duration: 0.15)
            : .timingCurve(MycelTokens.easeEnter.x1, MycelTokens.easeEnter.y1, MycelTokens.easeEnter.x2,
                           MycelTokens.easeEnter.y2, duration: MycelTokens.durEnter)
    }
}
