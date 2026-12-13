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

    /// A colour that switches between a light and a dark value with the system appearance.
    init(light: UInt32, dark: UInt32) {
        #if canImport(UIKit)
        self.init(uiColor: UIColor { $0.userInterfaceStyle == .dark ? UIColor(hex: dark) : UIColor(hex: light) })
        #else
        self.init(nsColor: NSColor(name: nil) { appearance in
            appearance.bestMatch(from: [.darkAqua, .aqua]) == .darkAqua ? NSColor(hex: dark) : NSColor(hex: light)
        })
        #endif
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
    /// A token colour from MycelTokens (design/tokens.json), light and dark.
    init(_ pair: MycelTokens.Pair) { self.init(light: pair.light, dark: pair.dark) }
    /// A derived alpha token (DESIGN.md §10.8): an existing colour at a named opacity.
    init(_ pair: MycelTokens.AlphaPair) {
        #if canImport(UIKit)
        self.init(uiColor: UIColor { $0.userInterfaceStyle == .dark
            ? UIColor(hex: pair.dark).withAlphaComponent(pair.darkAlpha)
            : UIColor(hex: pair.light).withAlphaComponent(pair.lightAlpha) })
        #else
        self.init(nsColor: NSColor(name: nil) { appearance in
            appearance.bestMatch(from: [.darkAqua, .aqua]) == .darkAqua
                ? NSColor(hex: pair.dark).withAlphaComponent(pair.darkAlpha)
                : NSColor(hex: pair.light).withAlphaComponent(pair.lightAlpha)
        })
        #endif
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

    // MARK: Ink
    static let ink = Color(MycelTokens.ink)
    static let ink2 = Color(MycelTokens.ink2)
    static let ink3 = Color(MycelTokens.ink3)
    static let line = Color(MycelTokens.line)
    static let lineSoft = Color(MycelTokens.lineSoft)

    // MARK: Accent (periwinkle)
    static let accent = Color(MycelTokens.accent)
    static let accentPressed = Color(MycelTokens.accentHover)
    static let onAccent = Color(MycelTokens.accentInk)
    static let accentSoft = Color(MycelTokens.accentSoft)
    /// The toast's action: the dark-theme accent in both themes (DESIGN.md §7.15).
    static let toastAction = Color(light: MycelTokens.accent.dark, dark: MycelTokens.accent.dark)

    // MARK: Bubbles
    static let mine = Color(MycelTokens.mine)
    static let mineInk = Color(MycelTokens.mineInk)
    static let mineMeta = Color(MycelTokens.mineMeta)
    static let theirs = Color(MycelTokens.theirs)
    static let theirsInk = Color(MycelTokens.theirsInk)

    // MARK: Status (used only for meaning)
    static let nearby = Color(MycelTokens.nearby)
    static let nearbySoft = Color(MycelTokens.nearbySoft)
    static let online = Color(MycelTokens.online)
    /// The answer button on an incoming call.
    static let callAccept = Color(MycelTokens.callAccept)
    static let danger = Color(MycelTokens.danger)
    /// Black brand screens (onboarding, calls) use the light theme's accent, call-accept and
    /// danger whatever the appearance (SCREENS.md §1, §7).
    enum OnBlack {
        static let accent = Color(fixed: MycelTokens.accent.light)
        static let accentPressed = Color(fixed: MycelTokens.accentHover.light)
        static let onAccent = Color(fixed: MycelTokens.accentInk.light)
        static let callAccept = Color(fixed: MycelTokens.callAccept.light)
        static let danger = Color(fixed: MycelTokens.danger.light)
    }
    static let dangerSoft = Color(MycelTokens.dangerSoft)
    static let read = Color(MycelTokens.read)

    // MARK: Derived alphas (DESIGN.md §10.8: no new hues, named alpha values)
    /// Reply quotes in bubbles and in the composer (ink 6 %).
    static let quoteFill = Color(MycelTokens.quoteFill)
    /// Rings over mixed grounds, the deleted-message ring (ink 12 %).
    static let ringTranslucent = Color(MycelTokens.ringTranslucent)
    /// Behind sheets and dialogs (ink 30 %).
    static let scrim = Color(MycelTokens.scrim)
    /// Keyboard focus and the focused search field (accent 45 %).
    static let focusRing = Color(MycelTokens.focusRing)
    /// The time pill on a photo (black 40 %).
    static let photoMetaGround = Color(MycelTokens.photoMetaBg)
    /// Secondary text on black (white 60 %) and labels under call buttons (white 70 %).
    static let onBlack2 = Color(MycelTokens.onBlack2)
    static let onBlack3 = Color(MycelTokens.onBlack3)
    /// The quiet round button on black (white 12 %).
    static let onBlackFill = Color(MycelTokens.onBlackFill)
    /// The unplayed part of a voice note's waveform (ink 18 %, DESIGN.md §7.3).
    static let waveRest = Color(MycelTokens.waveformRest)
    /// Behind QR codes: always white, so codes stay scannable in dark mode.
    static let qrGround = Color.white
    static let qrInk = Color.black
    /// Brand moments: launch, onboarding and calls. Black in both themes.
    static let brandGround = Color(MycelTokens.brandBlack)
    /// The wordmark: black on light grounds, white on the dark theme's grounds (DESIGN.md §9).
    static let wordmark = Color(light: 0x000000, dark: 0xFFFFFF)

    // MARK: Avatars
    /// The six avatar tones (mint, slate, ochre, plum, clay, tide), in token order.
    static let tones: [Color] = MycelTokens.tones.map { Color($0) }
    /// The pale form of each tone, for group-chat bubbles (tint-*), in the same order.
    static let tints: [Color] = MycelTokens.tints.map { Color($0) }
    /// The tone for a person or group id. Same choice as every other Mycel app.
    static func tone(for id: String) -> Color { tones[MycelTokens.toneIndex(for: id)] }
    /// The pale tint that goes with `tone(for:)`.
    static func tint(for id: String) -> Color { tints[MycelTokens.toneIndex(for: id)] }
    /// Initials on a tone.
    static let onTone = Color.white

    // MARK: Radii (DESIGN.md §4)
    enum Radius {
        static let small: CGFloat = MycelTokens.rSm      // joined corners in a bubble run
        static let icon: CGFloat = MycelTokens.rIcon                    // settings icon tile, file tile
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

    // MARK: Type (DESIGN.md §3: phone / desktop, size/line height)
    struct TypeStyle {
        let size: CGFloat
        let line: CGFloat
        var weight: Font.Weight = .regular
        /// Tracking in em.
        var tracking: CGFloat = 0
        var monospaced = false
        var font: Font {
            monospaced ? .system(size: size, weight: weight, design: .monospaced) : .system(size: size, weight: weight)
        }
        /// The current platform's size of a token role.
        init(_ role: MycelTokens.TypeRole) {
            let t = role.current
            size = t.size
            line = t.line
            tracking = t.tracking
            monospaced = t.family == .mono
            switch t.weight {
            case .regular: weight = .regular
            case .medium: weight = .medium
            case .semibold: weight = .semibold
            }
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
        static let meta = TypeStyle(MycelTokens.Typography.meta)
        static let bubbleMeta = TypeStyle(MycelTokens.Typography.bubbleMeta)
        static let badge = TypeStyle(MycelTokens.Typography.badge)
        static let sectionLabel = TypeStyle(MycelTokens.Typography.sectionLabel)
        static let code = TypeStyle(MycelTokens.Typography.code)
        static let button = TypeStyle(MycelTokens.Typography.button)
    }

    /// Screen titles. Sans only: the size is kept for callers, the serif is gone.
    static func display(_ size: CGFloat = Typo.display.size) -> Font { .system(size: size, weight: .semibold) }
    static let title = Typo.title.font
    static let name = Typo.name.font
    static let body = Typo.body.font
    static let bodyStrong = Typo.name.font
    /// One-line previews under a name (chat list, contact rows).
    static let preview = Typo.preview.font
    static let meta = Typo.meta.font
    static let caption = Font.system(size: pd(12, 11), weight: .medium)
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
        static let hitTarget: CGFloat = MycelTokens.Sizes.hitTarget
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

extension View {
    /// Applies a type style: font, tracking and line height.
    func mycelType(_ style: Theme.TypeStyle) -> some View {
        font(style.font)
            .tracking(style.tracking * style.size)
            .lineSpacing(max(0, style.line - style.size * 1.2))
    }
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

// MARK: - Avatar (DESIGN.md §7.2)

/// How reachable a person is right now: "Nearby" (ochre) on the local network or
/// Bluetooth, "Online" (sea-glass) over the internet. Not reachable is `nil`: no dot.
enum PeerPresence: Equatable {
    case nearby, online
    var label: String { self == .nearby ? "Nearby" : "Online" }
    var color: Color { self == .nearby ? Theme.nearby : Theme.online }
}

/// A person or group picture: initials on one of six tones, with an optional presence dot.
/// `name` is looked up from contacts, chats and your profile when not given. A key that is
/// a group chat's id draws the group's two-circle construction.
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
            ToneAvatar(key: key, name: name ?? Self.name(for: key), size: size, presence: presence, ring: ring)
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

    @MainActor private static func group(for key: String) -> Chat? {
        ChatsModel.shared.chats.first { !$0.direct && $0.matches(key) }
    }
}

/// One circle of initials on a tone. Initials 600 white, sized by the avatar:
/// 24 → 10, 32 → 13, 40 → 16, 48 → 18, 64 → 24, 96 → 36.
struct ToneAvatar: View {
    let key: String
    let name: String?
    var size: CGFloat = Theme.Size.avatarRow
    var presence: PeerPresence? = nil
    var ring: Color = Theme.surface
    var showsInitials = true

    static func initialsSize(_ size: CGFloat) -> CGFloat {
        switch size {
        case ..<26: return 10
        case ..<30: return 11
        case ..<36: return 13
        case ..<44: return 16
        case ..<56: return 18
        default: return (size * 0.375).rounded()
        }
    }

    var body: some View {
        let letters = name.map { $0.trimmingCharacters(in: .whitespacesAndNewlines) }.flatMap { $0.isEmpty ? nil : $0 }
        Circle().fill(Theme.tone(for: key))
            .overlay {
                if showsInitials, let letters {
                    Text(MycelTokens.initials(letters))
                        .font(.system(size: Self.initialsSize(size), weight: .semibold))
                        .foregroundStyle(Theme.onTone).lineLimit(1).minimumScaleFactor(0.6)
                } else if showsInitials {
                    Image(systemName: "person.fill").font(.system(size: size * 0.42)).foregroundStyle(Theme.onTone)
                }
            }
            .frame(width: size, height: size)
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

/// The ochre or sea-glass dot on an avatar, ringed in the colour behind it.
struct AvatarPresenceDot: View {
    let presence: PeerPresence
    var diameter: CGFloat = 12
    var ring: Color = Theme.surface
    var body: some View {
        Circle().fill(presence.color)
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
        if chat.direct, let other = others.first {
            ToneAvatar(key: other.id, name: other.name, size: size, presence: presence, ring: ring)
        } else if others.count < 2 {
            ToneAvatar(key: chat.id, name: chat.title, size: size, ring: ring)
        } else {
            let small = (size * MycelTokens.groupAvatarRatio).rounded()
            ZStack {
                ToneAvatar(key: others[1].id, name: others[1].name, size: small, showsInitials: size >= 48)
                    .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topTrailing)
                ToneAvatar(key: others[0].id, name: others[0].name, size: small)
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

/// Height 44 (desktop 32), radius full, padding 0 × 20 (desktop 0 × 14), label 16/20
/// (desktop 13/16) semibold. One primary per view. Disabled: 40 % opacity.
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
                .font(Theme.Typo.button.font)
                .lineLimit(1)
                .foregroundStyle(foreground)
                .padding(.horizontal, kind == .quiet || kind == .quietDanger ? Theme.Space.m : pd(20, 14))
                .frame(height: Theme.Size.button)
                .frame(maxWidth: fullWidth ? .infinity : nil)
                .background(background(pressed), in: Capsule())
                .overlay {
                    if kind == .secondary { Capsule().strokeBorder(Theme.line, lineWidth: 1) }
                    if kind == .destructive && pressed { Capsule().fill(Theme.quoteFill) }
                }
                .opacity(enabled ? 1 : 0.4)
                .contentShape(Capsule())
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
/// glyph 20 at 1.75 stroke in ink. The standard icon button inside content.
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
        @State private var hovering = false
        var body: some View {
            configuration.label
                .labelStyle(.iconOnly)
                .font(.system(size: size * 0.45, weight: .regular))
                .foregroundStyle(isOn ? Theme.accent : Theme.ink)
                .frame(width: size, height: size)
                .background(isOn ? Theme.accentSoft : (configuration.isPressed || hovering) && enabled ? Theme.surface2 : Color.clear,
                            in: Circle())
                .overlay(Circle().strokeBorder(isOn ? Color.clear : Theme.line, lineWidth: 1))
                .opacity(enabled ? 1 : 0.4)
                .frame(minWidth: pd(Theme.Size.hitTarget, size), minHeight: pd(Theme.Size.hitTarget, size))
                .contentShape(Circle())
                .onHover { hovering = $0 }
        }
    }
}

/// Bare icon button (no ring): back, close, composer buttons. Glyph in ink-2 by default.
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
                .contentShape(Circle())
                .opacity(enabled ? 1 : 0.4)
                .onHover { hovering = $0 }
        }
    }
}

/// Alias kept for screens built before the Paper elements: maps to the Paper buttons.
struct HostButtonStyle: ButtonStyle {
    var quiet = false
    var small = false
    func makeBody(configuration: Configuration) -> some View {
        MycelButtonStyle(kind: quiet ? .secondary : .primary).makeBody(configuration: configuration)
    }
}

/// Paper toggle (DESIGN.md §7.10): track 44 × 26 (desktop 32 × 18), inset 2, white thumb
/// with a 0 1 2 ink 20 % shadow. On: accent. Off: surface-3 with an ink 6 % ring.
struct MycelToggleStyle: ToggleStyle {
    func makeBody(configuration: Configuration) -> some View {
        StyledBody(configuration: configuration)
    }
    private struct StyledBody: View {
        let configuration: Configuration
        @Environment(\.isEnabled) private var enabled
        var body: some View {
            let width = MycelTokens.Sizes.toggleWidth.current, height = MycelTokens.Sizes.toggleHeight.current
            HStack(spacing: Theme.Space.m) {
                configuration.label
                Spacer(minLength: 0)
                Capsule().fill(configuration.isOn ? Theme.accent : Theme.surface3)
                    .overlay { if !configuration.isOn { Capsule().strokeBorder(Theme.quoteFill, lineWidth: 1) } }
                    .overlay(alignment: configuration.isOn ? .trailing : .leading) {
                        Circle().fill(Color.white).frame(width: height - 4, height: height - 4)
                            .shadow(color: Theme.ink.opacity(0.2), radius: 1, y: 1)
                            .padding(2)
                    }
                    .frame(width: width, height: height)
                    .animation(.timingCurve(MycelTokens.easeMove.x1, MycelTokens.easeMove.y1, MycelTokens.easeMove.x2,
                                            MycelTokens.easeMove.y2, duration: MycelTokens.durToggle), value: configuration.isOn)
                    .onTapGesture { if enabled { configuration.isOn.toggle() } }
                    .opacity(enabled ? 1 : 0.4)
            }
            .contentShape(Rectangle())
            .accessibilityElement(children: .combine)
            .accessibilityAddTraits(.isButton)
            .accessibilityValue(configuration.isOn ? "On" : "Off")
            .accessibilityAction { configuration.isOn.toggle() }
        }
    }
}

// MARK: - List section (DESIGN.md §7.11)

/// A labelled group of rows: label sectionLabel ink-3, sentence case, 16 in and 8 above;
/// the group `raised`, radius 16, no ring; footnote 13/18 ink-3, 8 below, 16 in.
struct Card<Content: View>: View {
    var title: String? = nil
    var footer: String? = nil
    @ViewBuilder var content: Content
    var body: some View {
        VStack(alignment: .leading, spacing: Theme.Space.s) {
            if let title {
                Text(title).mycelType(Theme.Typo.sectionLabel).foregroundStyle(Theme.ink3)
                    .padding(.horizontal, Theme.Space.l)
                    .accessibilityAddTraits(.isHeader)
            }
            VStack(spacing: 0) { content }
                .environment(\.onFill, true)
                .background(Theme.fill, in: RoundedRectangle(cornerRadius: Theme.Radius.card, style: .continuous))
                .clipShape(RoundedRectangle(cornerRadius: Theme.Radius.card, style: .continuous))
            if let footer {
                Text(footer).font(.system(size: pd(13, 12))).lineSpacing(2).foregroundStyle(Theme.ink3)
                    .padding(.horizontal, Theme.Space.l).fixedSize(horizontal: false, vertical: true)
            }
        }
    }
}

/// One row in a list section: height 52 (desktop 40), padding 0 × 16, gap 12; optional
/// icon tile 28, radius 8, accent-soft with a 16 accent glyph; label body ink; hairline
/// line-soft from the label start.
struct CardRow<Trailing: View>: View {
    var icon: String? = nil
    var iconTint: Color = Theme.accent
    let title: String
    var detail: String? = nil
    var showsDivider = true
    @ViewBuilder var trailing: Trailing

    private static var tile: CGFloat { SettingsIconTile.size }

    var body: some View {
        HStack(spacing: Theme.Space.m) {
            if let icon { SettingsIconTile(symbol: icon, tint: iconTint) }
            VStack(alignment: .leading, spacing: 2) {
                Text(title).mycelType(Theme.Typo.body).foregroundStyle(iconTint == Theme.danger ? Theme.danger : Theme.ink)
                    .fixedSize(horizontal: false, vertical: true)
                if let detail {
                    Text(detail).font(Theme.meta).foregroundStyle(Theme.ink2)
                        .fixedSize(horizontal: false, vertical: true)
                }
            }
            Spacer(minLength: Theme.Space.s)
            trailing
        }
        .padding(.horizontal, Theme.Space.l)
        .padding(.vertical, detail == nil ? 0 : 10)
        .frame(minHeight: Theme.Size.settingsRow)
        .contentShape(Rectangle())
        .overlay(alignment: .bottom) {
            if showsDivider {
                Rectangle().fill(Theme.lineSoft).frame(height: 1)
                    .padding(.leading, icon == nil ? Theme.Space.l : Theme.Space.l + Self.tile + Theme.Space.m)
            }
        }
    }
}

extension CardRow where Trailing == EmptyView {
    init(icon: String? = nil, iconTint: Color = Theme.accent, title: String, detail: String? = nil,
         showsDivider: Bool = true) {
        self.init(icon: icon, iconTint: iconTint, title: title, detail: detail, showsDivider: showsDivider) { EmptyView() }
    }
}

/// The icon tile at the start of a list row (DESIGN.md §7.11): 28 (desktop 22), radius 8,
/// accent-soft with a 16 (desktop 13) accent glyph; danger-soft and danger for destructive rows.
struct SettingsIconTile: View {
    static var size: CGFloat { pd(28, 22) }
    let symbol: String
    var tint: Color = Theme.accent
    var body: some View {
        Image(systemName: symbol).font(.system(size: pd(16, 13), weight: .medium))
            .foregroundStyle(tint).frame(width: Self.size, height: Self.size)
            .background(tint == Theme.danger ? Theme.dangerSoft : Theme.accentSoft,
                        in: RoundedRectangle(cornerRadius: pd(Theme.Radius.icon, 6), style: .continuous))
            .accessibilityHidden(true)
    }
}

/// Chevron 16 ink-3 for rows that open another screen.
struct Disclosure: View {
    var body: some View {
        Image(systemName: "chevron.right").font(.system(size: pd(13, 11), weight: .semibold)).foregroundStyle(Theme.ink3)
            .frame(width: 16).accessibilityHidden(true)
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

/// A full-height scrolling page for settings-style screens on the pearl ground, sections
/// 24 apart.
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
        .modifier(NoTopScrollEdge())
    }
}

/// Keeps the system's soft scroll-edge blur off the top of Mycel's own scrolling panes:
/// the app draws its own headers on flat surfaces.
struct NoTopScrollEdge: ViewModifier {
    func body(content: Content) -> some View {
        if #available(macOS 26.0, iOS 26.0, *) {
            content.scrollEdgeEffectHidden(true, for: .top)
        } else {
            content
        }
    }
}

/// Count badge (DESIGN.md §7.1): height 20, min width 20, radius full, padding 0 × 6,
/// badge type, tabular. Unread: accent / accent-ink. Muted: surface-3 / ink-2. 99+.
struct CountBadge: View {
    let count: Int
    var muted = false
    var body: some View {
        Text(count > 99 ? "99+" : "\(count)").font(Theme.badge).monospacedDigit()
            .foregroundStyle(muted ? Theme.ink2 : Theme.onAccent)
            .padding(.horizontal, 6).frame(minWidth: 20, minHeight: 20)
            .background(muted ? Theme.surface3 : Theme.accent, in: Capsule())
            .accessibilityLabel("\(count) unread")
    }
}

/// Coloured dot for connection state.
struct StatusDot: View {
    let color: Color
    var body: some View { Circle().fill(color).frame(width: 8, height: 8).accessibilityHidden(true) }
}

/// A text field on raised with a 1 line ring, for forms (names, codes).
struct FieldStyle: ViewModifier {
    @FocusState private var focused: Bool
    func body(content: Content) -> some View {
        content.textFieldStyle(.plain).font(Theme.body).foregroundStyle(Theme.ink)
            .focused($focused)
            .padding(.horizontal, Theme.Space.l).padding(.vertical, pd(10, 7))
            .frame(minHeight: Theme.Size.searchField)
            .background(Theme.raised, in: RoundedRectangle(cornerRadius: Theme.Radius.field + 2, style: .continuous))
            .overlay(RoundedRectangle(cornerRadius: Theme.Radius.field + 2, style: .continuous)
                .strokeBorder(focused ? Theme.accent : Theme.line, lineWidth: 1))
    }
}
extension View { func mycelField() -> some View { modifier(FieldStyle()) } }

/// Empty state (DESIGN.md §7.13): centred; a 28 glyph in ink-3 (or the lockup on first
/// run), title emptyTitle 16 below a glyph (24 below the lockup), body preview ink-2 max
/// 280 and 6 below, one primary button 20 below.
struct EmptyState<Actions: View>: View {
    var symbol: String? = nil
    var lockup = false
    let title: String
    var message: String? = nil
    @ViewBuilder var actions: Actions
    var body: some View {
        VStack(spacing: 0) {
            if let symbol {
                Image(systemName: symbol).font(.system(size: 24, weight: .regular)).foregroundStyle(Theme.ink3)
                    .frame(width: 28, height: 28).padding(.bottom, Theme.Space.l)
            } else if lockup {
                MycelLockup(height: 32).padding(.bottom, Theme.Space.xl)
            }
            Text(title).mycelType(Theme.Typo.emptyTitle).foregroundStyle(Theme.ink)
                .multilineTextAlignment(.center).accessibilityAddTraits(.isHeader)
            if let message {
                Text(message).mycelType(Theme.Typo.preview).foregroundStyle(Theme.ink2).multilineTextAlignment(.center)
                    .frame(maxWidth: 280).fixedSize(horizontal: false, vertical: true)
                    .padding(.top, 6)
            }
            actions.padding(.top, Theme.Space.l2)
        }
        .padding(Theme.Space.xl)
    }
}
extension EmptyState where Actions == EmptyView {
    init(symbol: String? = nil, lockup: Bool = false, title: String, message: String? = nil) {
        self.init(symbol: symbol, lockup: lockup, title: title, message: message) { EmptyView() }
    }
}

/// Round icon button used in older panels: a bare glyph, or an accent circle when filled.
struct IconButtonStyle: ButtonStyle {
    var filled = false
    func makeBody(configuration: Configuration) -> some View {
        if filled {
            AnyView(configuration.label.labelStyle(.iconOnly).font(.system(size: 15, weight: .semibold))
                .foregroundStyle(Theme.onAccent).frame(width: Theme.Size.iconButton, height: Theme.Size.iconButton)
                .background(configuration.isPressed ? Theme.accentPressed : Theme.accent, in: Circle()))
        } else {
            AnyView(QuietIconButtonStyle().makeBody(configuration: configuration))
        }
    }
}
