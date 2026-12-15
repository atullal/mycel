import CoreText
import ImageIO
import SwiftUI
#if os(iOS)
import UIKit
#else
import AppKit
#endif

/// Send with Mycel (Paper Pb3 "14 · Share extension", SCREENS.md §16): what is being
/// shared with a caption field, then the chats, most recent first. Choose one and Send.
struct ShareView: View {
    @ObservedObject var model: ShareModel
    @FocusState private var captionFocused: Bool

    var body: some View {
        VStack(spacing: 0) {
            header
            switch model.phase {
            case .loading:
                ProgressView().frame(maxWidth: .infinity, maxHeight: .infinity)
                    .accessibilityLabel("Getting ready")
            case .unavailable(let reason):
                Text(reason).font(ShareType.body).foregroundStyle(ShareColor.ink2)
                    .multilineTextAlignment(.center).padding(24)
                    .frame(maxWidth: .infinity, maxHeight: .infinity)
            case .ready:
                preview
                chooser
            }
        }
        .background(ShareColor.surface)
        .task { await model.load() }
        .alert("Mycel", isPresented: Binding(get: { model.error != nil }, set: { if !$0 { model.error = nil } })) {
            Button("OK") {}
        } message: { Text(model.error ?? "") }
    }

    private var header: some View {
        HStack {
            Button("Cancel") { model.cancel() }
                .buttonStyle(.plain).font(ShareType.body).foregroundStyle(ShareColor.accent)
                .frame(minWidth: 44, minHeight: 44, alignment: .leading)
                .keyboardShortcut(.cancelAction)
            Spacer(minLength: 8)
            Text("Send with Mycel").font(ShareType.title).foregroundStyle(ShareColor.ink)
                .lineLimit(1).accessibilityAddTraits(.isHeader)
            Spacer(minLength: 8)
            Button { model.send() } label: {
                Text("Send").font(ShareType.button).foregroundStyle(ShareColor.mineInk)
                    .padding(.horizontal, 14).frame(minHeight: 36)
                    .background(ShareColor.mine, in: Capsule())
                    .opacity(model.canSend ? 1 : 0.4)
                    .frame(minHeight: 44)
                    .contentShape(Rectangle())
            }
            .buttonStyle(.plain)
            .disabled(!model.canSend)
            .keyboardShortcut(.defaultAction)
        }
        .padding(.horizontal, 16)
        .frame(minHeight: 52)
    }

    private var preview: some View {
        HStack(alignment: .top, spacing: 12) {
            thumbnail
            VStack(alignment: .leading, spacing: 6) {
                TextField("Add a message", text: $model.caption, axis: .vertical)
                    .textFieldStyle(.plain)
                    .font(ShareType.body).foregroundStyle(ShareColor.ink)
                    .lineLimit(1...4)
                    .focused($captionFocused)
                    .padding(.horizontal, 14).padding(.vertical, 9)
                    .frame(minHeight: 40)
                    .background(ShareColor.fill, in: RoundedRectangle(cornerRadius: 20, style: .continuous))
                Text(model.summary).font(ShareType.meta).foregroundStyle(ShareColor.ink2)
                    .padding(.leading, 4)
            }
        }
        .padding(.horizontal, 16).padding(.top, 8).padding(.bottom, 16)
        .overlay(alignment: .bottom) { ShareColor.lineSoft.frame(height: 1) }
    }

    @ViewBuilder private var thumbnail: some View {
        Group {
            if let image = model.thumbnail {
                Image(decorative: image, scale: 1).resizable().scaledToFill()
            } else {
                Image(systemName: model.items.isEmpty ? "link" : "doc").font(.system(size: 24))
                    .foregroundStyle(ShareColor.ink2)
                    .frame(maxWidth: .infinity, maxHeight: .infinity).background(ShareColor.fill)
            }
        }
        .frame(width: 72, height: 72)
        .clipShape(RoundedRectangle(cornerRadius: 10, style: .continuous))
        .overlay(RoundedRectangle(cornerRadius: 10, style: .continuous).strokeBorder(ShareColor.avatarEdge))
        .accessibilityHidden(true)
    }

    private var chooser: some View {
        VStack(alignment: .leading, spacing: 0) {
            HStack(spacing: 8) {
                Image(systemName: "magnifyingglass").font(.system(size: 15, weight: .medium))
                    .foregroundStyle(ShareColor.ink2).accessibilityHidden(true)
                TextField("Find a chat", text: $model.query)
                    .textFieldStyle(.plain).font(ShareType.body).foregroundStyle(ShareColor.ink)
            }
            .padding(.horizontal, 12).frame(minHeight: 40)
            .background(ShareColor.fill, in: RoundedRectangle(cornerRadius: 20, style: .continuous))
            .padding(.horizontal, 16).padding(.top, 12)

            Text("Recent chats").font(ShareType.section).foregroundStyle(ShareColor.ink2)
                .padding(.horizontal, 20).padding(.top, 16).padding(.bottom, 4)
                .accessibilityAddTraits(.isHeader)

            ScrollView {
                LazyVStack(spacing: 0) {
                    ForEach(model.visibleChats) { chat in row(chat) }
                }
            }
            .scrollDismissesKeyboard(.interactively)
        }
    }

    private func row(_ chat: ShareInbox.Chat) -> some View {
        let chosen = model.selected == chat.id
        return Button {
            model.selected = chosen ? nil : chat.id
            captionFocused = false
        } label: {
            HStack(spacing: 12) {
                ShareAvatar(chat: chat)
                Text(chat.title).font(chosen ? ShareType.bodyStrong : ShareType.body).foregroundStyle(ShareColor.ink)
                    .lineLimit(1).frame(maxWidth: .infinity, alignment: .leading)
                ZStack {
                    if chosen {
                        Circle().fill(ShareColor.accent)
                        Image(systemName: "checkmark").font(.system(size: 11, weight: .bold)).foregroundStyle(ShareColor.accentInk)
                    } else {
                        Circle().strokeBorder(ShareColor.toggleOffRing, lineWidth: 1.5)
                    }
                }
                .frame(width: 24, height: 24)
                .accessibilityHidden(true)
            }
            .padding(.horizontal, 16)
            .frame(minHeight: 60)
            .background(chosen ? ShareColor.accentSoft.opacity(0.5) : Color.clear)
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .accessibilityAddTraits(chosen ? .isSelected : [])
    }
}

/// A chat's photo, or initials on its pale tint, as in the app.
private struct ShareAvatar: View {
    let chat: ShareInbox.Chat
    var size: CGFloat = 40

    var body: some View {
        let tone = MycelTokens.toneIndex(for: chat.toneKey)
        ZStack {
            if let image = photo {
                image.resizable().scaledToFill()
            } else {
                Circle().fill(Color(token: MycelTokens.tints[tone]))
                Text(Self.initials(chat.title)).font(.custom("Inter-SemiBold", size: 15, relativeTo: .body))
                    .foregroundStyle(Color(token: ShareColor.avatarInks[tone]))
            }
        }
        .frame(width: size, height: size)
        .clipShape(Circle())
        .overlay(Circle().strokeBorder(ShareColor.avatarEdge))
        .accessibilityHidden(true)
    }

    private var photo: Image? {
        guard let name = chat.photo, let url = ShareInbox.avatars?.appendingPathComponent(name),
              let source = CGImageSourceCreateWithURL(url as CFURL, nil),
              let image = CGImageSourceCreateThumbnailAtIndex(source, 0, [
                kCGImageSourceCreateThumbnailFromImageAlways: true,
                kCGImageSourceThumbnailMaxPixelSize: 120,
              ] as CFDictionary) else { return nil }
        return Image(decorative: image, scale: 1)
    }

    /// The app's rule: first and last word, or the first two characters of one word.
    static func initials(_ name: String) -> String {
        let cleaned = name.replacingOccurrences(of: "\\([^)]*\\)", with: " ", options: .regularExpression)
        let words = cleaned.split(whereSeparator: { $0.isWhitespace })
        let lettered = words.filter { $0.first?.isLetter == true }
        let parts = lettered.isEmpty ? name.split(whereSeparator: { $0.isWhitespace }) : lettered
        guard let first = parts.first, let last = parts.last else { return "" }
        if parts.count == 1 { return String(first.prefix(2)).localizedUppercase }
        return (String(first.prefix(1)) + String(last.prefix(1))).localizedUppercase
    }
}

/// Inter at the app's sizes, scaling with Dynamic Type.
enum ShareType {
    static let title = Font.custom("Inter-SemiBold", size: 17, relativeTo: .headline)
    static let body = Font.custom("Inter-Regular", size: 16, relativeTo: .body)
    static let bodyStrong = Font.custom("Inter-SemiBold", size: 16, relativeTo: .body)
    static let button = Font.custom("Inter-SemiBold", size: 16, relativeTo: .body)
    static let meta = Font.custom("Inter-Regular", size: 13, relativeTo: .footnote)
    static let section = Font.custom("Inter-SemiBold", size: 13, relativeTo: .footnote)

    static func register() {
        let urls = ["Inter-Regular", "Inter-Medium", "Inter-SemiBold"]
            .compactMap { Bundle.main.url(forResource: $0, withExtension: "ttf") }
        CTFontManagerRegisterFontURLs(urls as CFArray, .process, true, nil)
    }
}

/// Token colours (design/tokens.json), following the appearance and Increase Contrast.
enum ShareColor {
    static let surface = Color(token: MycelTokens.surface)
    static let fill = Color(token: MycelTokens.fill)
    static let ink = Color(token: MycelTokens.ink)
    static let ink2 = Color(token: MycelTokens.ink2)
    static let lineSoft = Color(token: MycelTokens.lineSoft)
    static let accent = Color(token: MycelTokens.accent)
    static let accentInk = Color(token: MycelTokens.accentInk)
    static let accentSoft = Color(token: MycelTokens.accentSoft)
    static let mine = Color(token: MycelTokens.mine)
    static let mineInk = Color(token: MycelTokens.mineInk)
    static let toggleOffRing = Color(token: MycelTokens.toggleOffRing)
    static let avatarEdge = Color(token: MycelTokens.avatarEdge)
    static let avatarInks = [MycelTokens.avatarInkMint, MycelTokens.avatarInkSlate, MycelTokens.avatarInkOlive,
                             MycelTokens.avatarInkPlum, MycelTokens.avatarInkClay, MycelTokens.avatarInkTide]
}

extension Color {
    init(token pair: MycelTokens.Pair) {
        self.init(hex: (pair.light, 1), dark: (pair.dark, 1), lightHC: (pair.lightHC, 1), darkHC: (pair.darkHC, 1))
    }

    init(token pair: MycelTokens.AlphaPair) {
        self.init(hex: (pair.light, pair.lightAlpha), dark: (pair.dark, pair.darkAlpha),
                  lightHC: (pair.lightHC, pair.lightAlphaHC), darkHC: (pair.darkHC, pair.darkAlphaHC))
    }

    private init(hex light: (UInt32, Double), dark: (UInt32, Double), lightHC: (UInt32, Double), darkHC: (UInt32, Double)) {
        func pick(dark isDark: Bool, increased: Bool) -> (UInt32, Double) {
            isDark ? (increased ? darkHC : dark) : (increased ? lightHC : light)
        }
        func components(_ value: (UInt32, Double)) -> (CGFloat, CGFloat, CGFloat, CGFloat) {
            (CGFloat((value.0 >> 16) & 0xFF) / 255, CGFloat((value.0 >> 8) & 0xFF) / 255, CGFloat(value.0 & 0xFF) / 255, value.1)
        }
        #if os(iOS)
        self.init(uiColor: UIColor { traits in
            let (r, g, b, a) = components(pick(dark: traits.userInterfaceStyle == .dark, increased: traits.accessibilityContrast == .high))
            return UIColor(red: r, green: g, blue: b, alpha: a)
        })
        #else
        self.init(nsColor: NSColor(name: nil) { appearance in
            let match = appearance.bestMatch(from: [.aqua, .darkAqua, .accessibilityHighContrastAqua, .accessibilityHighContrastDarkAqua])
            let isDark = match == .darkAqua || match == .accessibilityHighContrastDarkAqua
            let increased = match == .accessibilityHighContrastAqua || match == .accessibilityHighContrastDarkAqua
            let (r, g, b, a) = components(pick(dark: isDark, increased: increased))
            return NSColor(srgbRed: r, green: g, blue: b, alpha: a)
        })
        #endif
    }
}
