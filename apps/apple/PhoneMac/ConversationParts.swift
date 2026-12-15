import SwiftUI
#if os(macOS)
import AppKit
#else
import UIKit
#endif

// The pieces of the conversation timeline, after the host's MessageList: message rows
// with grouped bubbles, the time and delivery tick inside the bubble, reactions, hover
// actions (Mac) and long press (iPhone), day separators, the typing line, missed calls
// and the message request bar.

/// A message as the core sends it, plus fields `ChatMessage` doesn't decode yet.
struct LoadedMessage: Decodable {
    let message: ChatMessage
    let extras: [AttachmentExtra]
    /// The author's id: picks their avatar tone and groups their run of bubbles.
    let author: String?

    private struct Extras: Decodable {
        let attachments: [AttachmentExtra]?
        let author: String?
    }

    init(from decoder: Decoder) throws {
        message = try ChatMessage(from: decoder)
        let more = try? Extras(from: decoder)
        extras = more?.attachments ?? []
        author = more?.author
    }
}

/// The quick reactions offered on every message, in the same order as the other Mycel apps.
let quickReactions = ["👍", "❤️", "😂", "😮", "😢", "🙏"]

enum Clipboard {
    static func copy(_ text: String) {
        #if os(macOS)
        NSPasteboard.general.clearContents()
        NSPasteboard.general.setString(text, forType: .string)
        #else
        UIPasteboard.general.string = text
        #endif
    }
}

/// Everything a message row can ask the conversation to do.
struct MessageHandlers {
    var react: (ChatMessage, String) -> Void
    var reply: (ChatMessage) -> Void
    var forward: (ChatMessage) -> Void
    /// Second argument: open straight on the "why is this waiting" explanation.
    var info: (ChatMessage, Bool) -> Void
    var edit: (ChatMessage) -> Void
    var delete: (ChatMessage) -> Void
    var openQuote: (String) -> Void
    var openSharing: (ChatMessage) -> Void
}

/// What a row may offer, from the chat's state.
struct MessageAbilities {
    var canReply: Bool
    var canForward: Bool
    var allowFiles: Bool
    var showsDelivery: Bool
    var myID: String?
    var copyOnly = false

    func canEdit(_ message: ChatMessage) -> Bool {
        !copyOnly && canReply && message.isMine && !message.deleted && !message.body.isEmpty && !message.isSharingCode
    }
}

/// Dates as the host writes them in the thread.
enum ThreadTime {
    /// "8:03 PM"
    static func clock(_ date: Date) -> String { date.formatted(date: .omitted, time: .shortened) }

    /// The day separator: "Today", "Yesterday", "Monday" within the week, then
    /// "Wednesday 3 December" (with the year when it isn't this year).
    static func day(_ date: Date, now: Date = Date()) -> String {
        let calendar = Calendar.current
        if calendar.isDateInToday(date) { return String(localized: "Today") }
        if calendar.isDateInYesterday(date) { return String(localized: "Yesterday") }
        if let days = calendar.dateComponents([.day], from: calendar.startOfDay(for: date),
                                              to: calendar.startOfDay(for: now)).day, days >= 0, days <= 6 {
            return date.formatted(.dateTime.weekday(.wide))
        }
        if calendar.isDate(date, equalTo: now, toGranularity: .year) {
            return date.formatted(.dateTime.weekday(.wide).day().month(.wide))
        }
        return date.formatted(.dateTime.weekday(.wide).day().month(.wide).year())
    }
}

// MARK: - Message row

struct MessageRow: View {
    @Environment(\.outgoingPalette) private var palette
    let message: ChatMessage
    let chat: Chat
    /// The author's id, for the avatar tone. Nil for older cores; the name stands in.
    let authorID: String?
    let quoted: ChatMessage?
    let extras: [String: AttachmentExtra]
    /// The bubble above is from the same person, the same day, within a few minutes.
    let joinsAbove: Bool
    /// The bubble below continues this run.
    let joinsBelow: Bool
    let highlighted: Bool
    let editingThis: Bool
    let abilities: MessageAbilities
    let handlers: MessageHandlers
    @EnvironmentObject private var model: ChatsModel
    var compactActions = false
    #if os(macOS)
    @State private var bubbleBounds = CGRect.zero
    @Namespace private var rowSpace
    #endif
    @State private var hovering = false
    @State private var showingActions = false
    @State private var picking = false
    /// Tapping a bubble in the middle of a run shows its own time.
    @State private var showsOwnMeta = false

    private var mine: Bool { message.isMine }
    private var group: Bool { !chat.direct }
    private var canAct: Bool { abilities.canReply && !message.deleted }
    private var toneKey: String { authorID ?? message.authorName }
    /// Group chats: each sender's bubbles take the pale form of their avatar tone.
    private var tinted: Bool { group && !mine }
    /// The bubble's colour for glyphs: accent on mine and theirs, the sender's tone on a tint.
    private var bubbleTone: Color { tinted ? Theme.avatarInk(for: toneKey) : Theme.accent }
    private var showsMeta: Bool { !joinsBelow || showsOwnMeta }

    var body: some View {
        HStack(alignment: .bottom, spacing: Theme.Space.s) {
            if mine { Spacer(minLength: Self.sideRoom) }
            if group && !mine {
                Group {
                    if !joinsBelow { PersonAvatar(id: toneKey, name: message.authorName, size: 28) }
                    else { Color.clear }
                }
                .frame(width: 28, height: 28)
                // Sit level with the bubble, not with the reactions under it.
                .padding(.bottom, message.reactions.isEmpty || message.deleted ? 0 : 28)
            }
            VStack(alignment: mine ? .trailing : .leading, spacing: 0) {
                if group && !mine && !joinsAbove {
                    Text(message.authorName).mycelType(Theme.Typo.meta.weight(.semibold))
                        .foregroundStyle(Theme.ink2)
                        .lineLimit(1).padding(.leading, Self.padX).padding(.bottom, Theme.Space.xs)
                }
                line
                if !abilities.copyOnly && !message.deleted && !message.reactions.isEmpty {
                    ReactionChips(reactions: message.reactions, myID: abilities.myID, enabled: abilities.canReply) {
                        handlers.react(message, $0)
                    }
                    .padding(.horizontal, Theme.Space.s)
                    .padding(.top, Theme.Space.xs)
                }
            }
            .frame(maxWidth: Self.maxBubble + toolsWidth, alignment: mine ? .trailing : .leading)
            if !mine { Spacer(minLength: Self.sideRoom) }
        }
        .padding(.top, joinsAbove ? Theme.Space.xxs : Theme.Space.m)
        .accessibilityElement(children: .contain)
        .accessibilityAction(named: "Message actions") { showingActions = true }
    }

    private static let maxBubble: CGFloat = 520
    #if os(macOS)
    private static let sideRoom: CGFloat = 0
    private static let padX: CGFloat = 12
    private static let padY: CGFloat = 8
    #else
    /// 78 % of the message column on a phone.
    private static let sideRoom: CGFloat = 72
    private static let padX: CGFloat = 14
    private static let padY: CGFloat = 10
    #endif

    // MARK: Bubble and its tools

    // Keep the actions in the row layout. Both sides reserve the same space
    // before and during hover, even when an inspector narrows the thread.
    private var toolsWidth: CGFloat {
        #if os(macOS)
        if message.deleted { return 0 }
        let count = compactActions || !canAct ? 1 : (abilities.canEdit(message) ? 4 : 3)
        return CGFloat(count) * 29 + 9 // 28 pt controls, 1 pt gaps, 4 pt insets, 6 pt bridge
        #else
        return 0
        #endif
    }

    @ViewBuilder private var line: some View {
        #if os(macOS)
        HStack(spacing: 0) {
            if mine { actionSlot }
            interactiveBubble
                .onGeometryChange(for: CGRect.self) { $0.frame(in: .named(rowSpace)) } action: { bubbleBounds = $0 }
            if !mine { actionSlot }
        }
        .coordinateSpace(name: rowSpace)
        .contentShape(Rectangle())
        // One tracking area avoids racing enter/exit events between siblings.
        // Only the bubble can reveal the strip. Keep the path to its buttons
        // active without turning empty space beside tall messages into a target.
        .onContinuousHover { phase in
            #if DEBUG
            if DebugHooks.snapshotting { return }
            #endif
            guard !message.deleted, case .active(let point) = phase else {
                hovering = false
                return
            }
            hovering = bubbleBounds.contains(point) || (hovering && abs(point.y - bubbleBounds.midY) <= 16)
        }
        #else
        interactiveBubble
        #endif
    }

    #if os(macOS)
    @ViewBuilder private var actionSlot: some View {
        if !message.deleted {
            if hovering || picking || showingActions {
                hoverTools
                    .fixedSize()
                    .padding(mine ? .trailing : .leading, 6)
            } else {
                Color.clear.frame(width: toolsWidth, height: 32).allowsHitTesting(false)
            }
        }
    }
    #endif

    private var interactiveBubble: some View {
        content
            #if os(macOS)
            .contextMenu { MessageMenu(message: message, abilities: abilities, handlers: handlers) }
            #else
            .onLongPressGesture(minimumDuration: 0.45) { showingActions = true }
            #endif
            .onTapGesture { if joinsBelow { withAnimation(.mycelMove) { showsOwnMeta.toggle() } } }
            .popover(isPresented: $showingActions, arrowEdge: mine ? .leading : .trailing) {
                MessageActionsPanel(message: message, abilities: abilities, handlers: handlers) { showingActions = false }
                    .presentationDetents([.medium, .large])
            }
    }

    @ViewBuilder private var content: some View {
        if !abilities.copyOnly && chat.direct && !chat.isSelfChat && !message.deleted && message.isSharingCode {
            Button { handlers.openSharing(message) } label: {
                Label(mine ? String(localized: "Sharing details") : String(localized: "Review devices"),
                      systemImage: "laptopcomputer.and.iphone")
                    .font(Theme.name).foregroundStyle(Theme.accent)
                    .padding(.horizontal, Self.padX).padding(.vertical, Self.padY)
                    .background(Theme.accentSoft, in: shape)
            }
            .buttonStyle(.plain)
        } else if message.deleted {
            deletedBubble
        } else {
            bubble
        }
    }

    private var emojiOnly: Bool {
        guard message.attachments.isEmpty, message.replyTo == nil, !message.deleted else { return false }
        let body = message.body.filter { !$0.isWhitespace }
        return (1...3).contains(body.count) && body.allSatisfy { $0.unicodeScalars.first?.properties.isEmojiPresentation == true
            || ($0.unicodeScalars.count > 1 && $0.unicodeScalars.first?.properties.isEmoji == true) }
    }

    /// Photos and videos alone: edge to edge, the time on a pill.
    private var mediaOnly: Bool {
        !message.deleted && message.body.isEmpty && message.replyTo == nil && !message.attachments.isEmpty
            && message.attachments.allSatisfy { [.image, .video].contains(AttachmentKind(mime: $0.mime)) }
    }

    /// A voice note or file on its own: the bubble keeps its colour, padding follows the part.
    private var voiceOnly: Bool {
        !message.deleted && message.body.isEmpty && message.attachments.count == 1
            && AttachmentKind(mime: message.attachments[0].mime) == .audio
    }

    private var shape: BubbleShape { BubbleShape(mine: mine, joinsAbove: joinsAbove, joinsBelow: joinsBelow) }

    private var ink: Color { mine ? palette.ink : (tinted ? Theme.ink : Theme.theirsInk) }
    private var metaTint: Color { mine ? palette.meta : (tinted ? Theme.ink2 : Theme.ink3) }

    @ViewBuilder private var bubble: some View {
        if !abilities.copyOnly && mediaOnly {
            VStack(alignment: .trailing, spacing: Theme.Space.xxs) {
                ForEach(Array((abilities.copyOnly ? [] : message.attachments).enumerated()), id: \.offset) { _, file in
                    AttachmentView(file: file, engine: model.engine, allowed: abilities.allowFiles,
                                   size: extras[file.blob]?.size, isMine: mine, tone: bubbleTone, corner: 0)
                }
            }
            .clipShape(shape)
            .overlay(alignment: .bottomTrailing) {
                if showsMeta {
                    meta(onPhoto: true)
                        .padding(.horizontal, Theme.Space.s).frame(height: 20)
                        .background(Theme.photoMetaGround, in: Capsule())
                        .padding(Theme.Space.s)
                }
            }
            .overlay { if highlighted || editingThis { shape.stroke(Theme.accent, lineWidth: 2) } }
        } else if emojiOnly {
            VStack(alignment: .trailing, spacing: Theme.Space.xxs) {
                Text(message.body).font(.system(size: 34))
                if showsMeta { meta(onGround: true) }
            }
        } else {
            // Measure the quote, content and timestamp together. Even a one-word
            // reply keeps its time at the trailing edge of the whole bubble.
            BubbleStack(trailingLast: showsMeta) {
                if !abilities.copyOnly, let replyID = message.replyTo {
                    Button { handlers.openQuote(replyID) } label: {
                        BubbleQuote(author: quoted.map { $0.isMine ? "You" : $0.authorName } ?? "Reply",
                                    text: quoted.map(\.text) ?? "Earlier message", mine: mine)
                    }
                    .buttonStyle(.plain)
                    .help("Go to message")
                    .accessibilityLabel("Go to the message this replies to")
                    .padding(Theme.Space.xs)
                }
                VStack(alignment: .leading, spacing: 0) {
                    ForEach(Array((abilities.copyOnly ? [] : message.attachments).enumerated()), id: \.offset) { _, file in
                        AttachmentView(file: file, engine: model.engine, allowed: abilities.allowFiles,
                                       size: extras[file.blob]?.size, isMine: mine, tone: bubbleTone)
                            .padding(.bottom, message.body.isEmpty ? 0 : Theme.Space.xs)
                    }
                    if !message.body.isEmpty {
                        selectable(Text(MessageText.styled(message, members: chat.members, mine: mine))
                            .font(Theme.Typo.body.font)
                            .foregroundColor(ink))
                            .lineSpacing(max(0, Theme.Typo.body.line - Theme.Typo.body.size * 1.2))
                            .fixedSize(horizontal: false, vertical: true)
                    }
                }
                .padding(.leading, voiceOnly ? Theme.Space.xs : Self.padX)
                .padding(.trailing, Self.padX)
                .padding(.top, message.replyTo == nil ? Self.padY : Theme.Space.xxs)
                .padding(.bottom, showsMeta ? 0 : Self.padY)
                if showsMeta {
                    meta().padding(.horizontal, Self.padX)
                        .padding(.top, Theme.Space.xxs).padding(.bottom, Theme.Space.s)
                }
            }
            .background {
                if mine { MineFill(shape: shape) }
                else { shape.fill(tinted ? Theme.tint(for: toneKey) : Theme.theirs) }
            }
            .overlay { if highlighted || editingThis { shape.stroke(mine ? palette.ink : Theme.accent, lineWidth: 2) } }
            .animation(.mycelMove, value: highlighted)
            .accessibilityElement(children: .contain)
        }
    }

    /// Deleted (DESIGN.md §7.3): no fill, a 1 ring of ink at 12 %, glyph and 15/20 text in ink-3.
    private var deletedBubble: some View {
        HStack(spacing: 6) {
            Image(systemName: "nosign").font(.system(size: 13))
            Text(mine ? "You deleted this message" : "Message deleted").font(.system(size: 15))
        }
        .foregroundStyle(Theme.ink3)
        .padding(.horizontal, Self.padX).padding(.vertical, Self.padY)
        .overlay(shape.stroke(Theme.ringTranslucent, lineWidth: 1))
        .accessibilityElement(children: .combine)
    }

    @ViewBuilder private func selectable(_ text: Text) -> some View {
        #if os(macOS)
        text.textSelection(.enabled)
        #else
        text
        #endif
    }

    /// "edited", the time and, on your own messages, the delivery glyph: bubbleMeta,
    /// mine-meta on yours, ink-3 on theirs, ink-2 on a tint, white on a photo.
    private func meta(onPhoto: Bool = false, onGround: Bool = false) -> some View {
        let tint = onPhoto ? Color.white : (onGround ? Theme.ink3 : metaTint)
        return HStack(spacing: Theme.Space.xs) {
            if message.edited { Text("edited") }
            Text(ThreadTime.clock(message.date)).monospacedDigit()
                .accessibilityIdentifier("messageTimestamp")
                .help(message.date.formatted(date: .complete, time: .shortened))
            if mine && abilities.copyOnly && message.delivery == "local" {
                Image(systemName: "clock").accessibilityLabel("Waiting for linked device")
                    .help("Waiting for linked device")
            } else if mine && abilities.showsDelivery {
                Button { handlers.info(message, message.delivery == "local") } label: {
                    DeliveryTick(delivery: message.delivery, tint: tint, onMine: !onGround).contentShape(Rectangle())
                }
                .buttonStyle(.plain)
                .help(DeliveryTick.label(message.delivery))
                .accessibilityLabel("Message info, " + DeliveryTick.label(message.delivery))
                .accessibilityIdentifier("messageInfo")
            }
        }
        .mycelType(Theme.Typo.bubbleMeta)
        .foregroundStyle(tint)
        .lineLimit(1)
        .fixedSize()
    }

    /// The compact layout keeps every command available through More.
    @ViewBuilder private var hoverTools: some View {
        #if os(macOS)
        HStack(spacing: 1) {
            if canAct && !compactActions {
                tool("face.smiling", "React") { picking.toggle() }
                    .popover(isPresented: $picking, arrowEdge: .top) {
                        HStack(spacing: 2) {
                            ForEach(quickReactions, id: \.self) { emoji in
                                Button { picking = false; handlers.react(message, emoji) } label: {
                                    Text(emoji).font(.system(size: 20)).frame(width: 34, height: 34)
                                }
                                .buttonStyle(ReactionPickStyle())
                                .accessibilityLabel("React with " + emoji)
                            }
                        }
                        .padding(4)
                        .onExitCommand { picking = false }
                    }
                tool("arrowshape.turn.up.left", "Reply") { handlers.reply(message) }
                if abilities.canEdit(message) { tool("pencil", "Edit") { handlers.edit(message) } }
            }
            if abilities.copyOnly {
                tool("doc.on.doc", "Copy") { Clipboard.copy(message.body) }
            } else {
                tool("ellipsis", "More actions") { showingActions = true }
                    .help("Copy, forward, delete…")
            }
        }
        .padding(2)
        .background(Theme.raised, in: RoundedRectangle(cornerRadius: Theme.Radius.field, style: .continuous))
        .popShadow(RoundedRectangle(cornerRadius: Theme.Radius.field, style: .continuous))
        #endif
    }

    private func tool(_ icon: String, _ title: String, action: @escaping () -> Void) -> some View {
        Button(action: action) { Label(title, systemImage: icon) }
            .buttonStyle(HeaderIconButtonStyle(size: 28))
            .help(title)
    }
}

/// Stacks a bubble's parts: as wide as the widest part, each part leading, except the
/// last (the meta line) which sits at the trailing edge.
struct BubbleStack: Layout {
    var trailingLast = true
    func sizeThatFits(proposal: ProposedViewSize, subviews: Subviews, cache: inout ()) -> CGSize {
        // Stretchable quote and file backgrounds should follow their contents,
        // while long text and attachments still respect the available column.
        let sizes = subviews.map { part in
            let ideal = part.sizeThatFits(.unspecified)
            guard let width = proposal.width, ideal.width > width else { return ideal }
            return part.sizeThatFits(ProposedViewSize(width: width, height: nil))
        }
        return CGSize(width: sizes.map(\.width).max() ?? 0, height: sizes.map(\.height).reduce(0, +))
    }
    func placeSubviews(in bounds: CGRect, proposal: ProposedViewSize, subviews: Subviews, cache: inout ()) {
        var y = bounds.minY
        for (index, part) in subviews.enumerated() {
            let size = part.sizeThatFits(ProposedViewSize(width: bounds.width, height: nil))
            let last = trailingLast && index == subviews.count - 1 && subviews.count > 1
            part.place(at: CGPoint(x: last ? bounds.maxX - size.width : bounds.minX, y: y),
                       proposal: ProposedViewSize(width: size.width, height: size.height))
            y += size.height
        }
    }
}

/// A reply quote uses the bubble’s own ink on outgoing messages (DESIGN.md §7.3).
struct BubbleQuote: View {
    @Environment(\.outgoingPalette) private var palette
    let author: String
    let text: String
    let mine: Bool
    private var accent: Color { mine ? palette.ink : Theme.accent }
    private var fill: Color {
        if mine { return Theme.mineQuoteFill.opacity(hovering ? 0.6 : 1) }
        return hovering ? Theme.ringTranslucent : Theme.quoteFill
    }
    @State private var hovering = false
    var body: some View {
        HStack(spacing: 10) {
            RoundedRectangle(cornerRadius: 1).fill(accent).frame(width: 2)
            VStack(alignment: .leading, spacing: 0) {
                Text(author).mycelType(Theme.Typo.meta.weight(.semibold))
                    .foregroundStyle(mine ? palette.ink : Theme.accentHover).lineLimit(1)
                Text(text.replacingOccurrences(of: "\n", with: " ")).mycelType(Theme.Typo.quote)
                    .foregroundStyle(mine ? palette.meta : Theme.ink2).lineLimit(1).truncationMode(.tail)
            }
            Spacer(minLength: 0)
        }
        .padding(.horizontal, Theme.Space.m).padding(.vertical, Theme.Space.s)
        .frame(minWidth: 160, maxWidth: 420, alignment: .leading)
        .background(fill,
                    in: RoundedRectangle(cornerRadius: Theme.Radius.quote, style: .continuous))
        .contentShape(Rectangle())
        .onHover { hovering = $0 }
        .accessibilityElement(children: .combine)
    }
}

private struct ReactionPickStyle: ButtonStyle {
    func makeBody(configuration: Configuration) -> some View {
        configuration.label
            .background(configuration.isPressed ? Theme.field : Color.clear, in: Circle())
            .scaleEffect(configuration.isPressed ? 1.15 : 1)
    }
}

// MARK: - Body text with mentions and links

enum MessageText {
    static func styled(_ message: ChatMessage, members: [Chat.Member], mine: Bool) -> AttributedString {
        if message.linkedCopy == true { return AttributedString(message.body) }
        let raw = message.displayBody ?? message.body
        var text = AttributedString(raw)
        for member in members where !member.name.isEmpty {
            let token = "@" + member.name
            var searchStart = text.startIndex
            while searchStart < text.endIndex,
                  let range = text[searchStart...].range(of: token) {
                text[range].foregroundColor = Theme.accent
                text[range].font = Theme.bubbleText.weight(.semibold)
                searchStart = range.upperBound
            }
        }
        if let detector = try? NSDataDetector(types: NSTextCheckingResult.CheckingType.link.rawValue) {
            for match in detector.matches(in: raw, range: NSRange(raw.startIndex..., in: raw)) {
                guard let url = match.url, let found = Range(match.range, in: raw),
                      let lower = AttributedString.Index(found.lowerBound, within: text),
                      let upper = AttributedString.Index(found.upperBound, within: text) else { continue }
                text[lower..<upper].link = url
                text[lower..<upper].underlineStyle = .single
            }
        }
        return text
    }
}

// MARK: - Reactions (host .mx-reaction)

struct ReactionChips: View {
    let reactions: [ChatMessage.Reaction]
    let myID: String?
    var enabled = true
    let toggle: (String) -> Void
    var body: some View {
        HStack(spacing: Theme.Space.xs) {
            ForEach(reactions, id: \.emoji) { reaction in
                let picked = myID.map { reaction.by.contains($0) } ?? false
                let others = reaction.by.count - (picked ? 1 : 0)
                let label = picked
                    ? (others > 0 ? "You and \(others) other\(others > 1 ? "s" : "") reacted \(reaction.emoji)" : "You reacted \(reaction.emoji)")
                    : "\(reaction.by.count) reacted \(reaction.emoji)"
                Button { toggle(reaction.emoji) } label: {
                    HStack(spacing: 2) {
                        Text(reaction.emoji).font(.system(size: 14))
                        Text("\(reaction.by.count)").font(Theme.badge)
                            .foregroundStyle(picked ? Theme.accent : Theme.ink2).monospacedDigit()
                    }
                    .padding(.horizontal, Theme.Space.s).frame(height: 24)
                    .background(picked ? Theme.accentSoft : Theme.fill, in: Capsule())
                    .overlay(Capsule().strokeBorder(picked ? Color.clear : Theme.lineSoft))
                }
                .buttonStyle(.plain)
                .disabled(!enabled)
                .help(label)
                .accessibilityLabel(label)
                .accessibilityAddTraits(picked ? .isSelected : [])
            }
        }
    }
}

// MARK: - Actions: context menu and the actions panel

/// Right-click menu with the same items, in the same order, as the actions panel.
struct MessageMenu: View {
    let message: ChatMessage
    let abilities: MessageAbilities
    let handlers: MessageHandlers
    var body: some View {
        if !message.deleted && abilities.canReply {
            ControlGroup {
                ForEach(quickReactions, id: \.self) { emoji in
                    Button(emoji) { handlers.react(message, emoji) }
                }
            }
            .controlGroupStyle(.palette)
            Divider()
        }
        if !message.deleted {
            if abilities.canReply {
                Button { handlers.reply(message) } label: { Label("Reply", systemImage: "arrowshape.turn.up.left") }
            }
            if !message.text.isEmpty {
                Button { Clipboard.copy(abilities.copyOnly ? message.body : (message.displayBody ?? message.text)) } label: { Label("Copy", systemImage: "doc.on.doc") }
            }
            if abilities.canForward {
                Button { handlers.forward(message) } label: { Label("Forward…", systemImage: "arrowshape.turn.up.right") }
            }
        }
        if message.isMine && !message.deleted && abilities.showsDelivery {
            Button { handlers.info(message, false) } label: { Label("Message info", systemImage: "info.circle") }
        }
        if abilities.canEdit(message) {
            Button { handlers.edit(message) } label: { Label("Edit", systemImage: "pencil") }
        }
        if !abilities.copyOnly {
            Divider()
            Button(role: .destructive) { handlers.delete(message) } label: { Label("Delete…", systemImage: "trash") }
        }
    }
}

/// The actions panel (host MessageActions): the message, quick reactions, then a list.
struct MessageActionsPanel: View {
    let message: ChatMessage
    let abilities: MessageAbilities
    let handlers: MessageHandlers
    let close: () -> Void

    var body: some View {
        PanelSheet(title: "Message actions", width: 360, close: close) {
            #if os(iOS)
            ScrollView { actionList }
            #else
            actionList
            #endif
        }
    }

    private var actionList: some View {
        VStack(alignment: .leading, spacing: Theme.Space.m) {
            QuotePreview(author: message.isMine ? "You" : message.authorName, text: message.text, lines: 3)
            if !message.deleted && abilities.canReply {
                HStack(spacing: 0) {
                    ForEach(quickReactions, id: \.self) { emoji in
                        let picked = message.reactions.contains { $0.emoji == emoji && abilities.myID.map($0.by.contains) == true }
                        Button { run { handlers.react(message, emoji) } } label: {
                            Text(emoji).font(.system(size: 22))
                                .frame(width: 44, height: 44)
                                .background(picked ? Theme.accentSoft : Theme.field, in: Circle())
                                .overlay(Circle().strokeBorder(picked ? Theme.accent : Color.clear, lineWidth: 1.5))
                        }
                        .buttonStyle(.plain)
                        .frame(maxWidth: .infinity)
                        .accessibilityLabel("React with " + emoji)
                    }
                }
                .padding(.bottom, Theme.Space.xs)
                Hairline()
            }
            VStack(spacing: 0) {
                if !message.deleted {
                    if abilities.canReply {
                        PanelRow(icon: "arrowshape.turn.up.left", title: "Reply") { run { handlers.reply(message) } }
                    }
                    if !message.text.isEmpty {
                        PanelRow(icon: "doc.on.doc", title: "Copy") { run { Clipboard.copy(abilities.copyOnly ? message.body : (message.displayBody ?? message.text)) } }
                    }
                    if abilities.canForward {
                        PanelRow(icon: "arrowshape.turn.up.right", title: "Forward") { run { handlers.forward(message) } }
                    }
                }
                if message.isMine && !message.deleted && abilities.showsDelivery {
                    PanelRow(icon: "info.circle", title: "Message info") { run { handlers.info(message, false) } }
                }
                if abilities.canEdit(message) {
                    PanelRow(icon: "pencil", title: "Edit") { run { handlers.edit(message) } }
                }
                if !abilities.copyOnly {
                    PanelRow(icon: "trash", title: "Delete", destructive: true, showsDivider: false) { run { handlers.delete(message) } }
                }
            }
        }
    }

    /// Close the panel first, then act, so any sheet the action opens isn't fighting the popover.
    private func run(_ action: @escaping () -> Void) {
        close()
        Task { @MainActor in
            try? await Task.sleep(nanoseconds: 120_000_000)
            action()
        }
    }
}

// MARK: - Day separator, origin note, typing, missed call

/// Day separator (DESIGN.md §7.5): bubbleMeta 600 ink-3, centred, no line, no pill,
/// 16 above and below.
struct DaySeparator: View {
    let date: Date
    var body: some View {
        Text(ThreadTime.day(date)).mycelType(Theme.Typo.bubbleMeta.weight(.semibold))
            .foregroundStyle(Theme.ink3)
            .frame(maxWidth: .infinity)
            .padding(.top, Theme.Space.l).padding(.bottom, Theme.Space.xs)
            .accessibilityAddTraits(.isHeader)
    }
}

/// A notice inline in the chat (DESIGN.md §7.15): centred, max 280, 13/18 ink-3 with a
/// 14 glyph. For encryption, waiting and membership changes.
struct ChatNotice: View {
    let symbol: String
    let text: String
    var body: some View {
        (Text(Image(systemName: symbol)).font(.system(size: 11)) + Text("  " + text))
            .font(.system(size: pd(13, 12))).lineSpacing(3)
            .foregroundStyle(Theme.ink3).multilineTextAlignment(.center)
            .frame(maxWidth: 280)
            .frame(maxWidth: .infinity)
            .padding(.vertical, Theme.Space.s)
            .accessibilityElement(children: .combine)
    }
}

/// The note at the very start of a chat.
struct OriginNote: View {
    let chat: Chat
    var body: some View {
        if chat.isSelfChat {
            ChatNotice(symbol: "bookmark", text: String(localized: "Notes can sync with devices you approve."))
                .padding(.top, Theme.Space.s)
        } else {
            ChatNotice(symbol: "lock", text: chat.direct
                       ? "End-to-end encrypted. Messages go from device to device."
                       : "End-to-end encrypted. Messages go between the members’ devices.")
                .padding(.top, Theme.Space.s)
        }
    }
}

/// "Sam is typing" with three rising dots, under the thread (host .mx-typing).
struct TypingLine: View {
    let who: String?
    var body: some View {
        HStack(spacing: Theme.Space.s) {
            if let who {
                TypingDots()
                Text(who + " is typing").mycelType(Theme.Typo.meta).foregroundStyle(Theme.ink3)
            }
            Spacer(minLength: 0)
        }
        .frame(height: 22)
        .accessibilityElement(children: .combine)
    }
}

/// Paper 4VU-0, inside the chat: a missed call with a way to call back.
struct MissedCallRow: View {
    let call: PhoneCall
    let callBack: (() -> Void)?
    let dismiss: () -> Void
    var body: some View {
        HStack(spacing: Theme.Space.m) {
            Image(systemName: "phone.arrow.down.left")
                .font(.system(size: 14, weight: .semibold)).foregroundStyle(Theme.danger)
                .frame(width: 32, height: 32).background(Theme.dangerSoft, in: Circle())
            VStack(alignment: .leading, spacing: 1) {
                Text("Missed call").font(Theme.name).foregroundStyle(Theme.ink)
                Text("From " + call.name).font(Theme.meta).foregroundStyle(Theme.ink2)
            }
            Spacer(minLength: Theme.Space.s)
            if let callBack { Button("Call back", action: callBack).buttonStyle(PillButtonStyle(kind: .primary)) }
            Button(action: dismiss) { Label("Dismiss", systemImage: "xmark") }.buttonStyle(HeaderIconButtonStyle())
        }
        .padding(Theme.Space.m)
        .background(Theme.fill, in: RoundedRectangle(cornerRadius: Theme.Radius.bubble, style: .continuous))
        .overlay(RoundedRectangle(cornerRadius: Theme.Radius.bubble, style: .continuous).strokeBorder(Theme.lineSoft))
        .frame(maxWidth: 420)
        .frame(maxWidth: .infinity)
        .padding(.top, Theme.Space.m)
    }
}

// MARK: - Message request (host RequestBar)

/// The message-request banner (DESIGN.md §7.14): replaces the composer until answered.
/// Raised, radius 20, padding 16, 12 from the edges; avatar 40, the title in name type
/// and one line of body 14/20 ink-2; "Block" quiet danger on the left, "Delete"
/// secondary and "Accept" primary on the right. No tinted card, no ochre.
struct RequestPanel: View {
    let chat: Chat
    let busy: Bool
    let accept: () -> Void
    let decline: () -> Void
    let allowReplies: () -> Void
    let block: () -> Void
    @State private var confirmBlock = false

    private var first: String { chat.title.split(separator: " ").first.map(String.init) ?? chat.title }
    private var sender: Chat.Member? { chat.members.first { !$0.isMe && $0.role != "keeper" } }

    var body: some View {
        VStack(alignment: .leading, spacing: Theme.Space.l) {
            HStack(alignment: .top, spacing: Theme.Space.m) {
                GroupAvatar(chat: chat, size: 40, ring: Theme.fill)
                VStack(alignment: .leading, spacing: 2) {
                    Text(chat.direct ? "\(chat.title) wants to message you" : "You were added to \(chat.title)")
                        .mycelType(Theme.Typo.name).foregroundStyle(Theme.ink)
                    Text(confirmBlock
                         ? "Block \(first)? You won’t get requests from them again."
                         : chat.direct
                            ? "\(first) isn’t in your contacts. Accept to reply and add them."
                            : "Someone outside your contacts added you. Accept to reply.")
                        .font(.system(size: pd(14, 13))).lineSpacing(3).foregroundStyle(Theme.ink2)
                }
                .fixedSize(horizontal: false, vertical: true)
            }
            HStack(spacing: Theme.Space.s) {
                if confirmBlock {
                    Spacer(minLength: 0)
                    Button("Cancel") { confirmBlock = false }.buttonStyle(SecondaryButtonStyle())
                    Button("Block") { confirmBlock = false; block() }
                        .buttonStyle(SecondaryButtonStyle(destructive: true)).keyboardShortcut(.defaultAction)
                } else {
                    if chat.direct {
                        Button("Block") { confirmBlock = true }
                            .buttonStyle(MycelButtonStyle(kind: .quietDanger))
                    }
                    Spacer(minLength: Theme.Space.s)
                    Button("Delete", action: decline).buttonStyle(SecondaryButtonStyle())
                    Button("Accept", action: accept).buttonStyle(PrimaryButtonStyle())
                }
            }
        }
        .disabled(busy)
        .padding(Theme.Space.l)
        .environment(\.onFill, true)
        .background(Theme.fill, in: RoundedRectangle(cornerRadius: Theme.Radius.composer, style: .continuous))
        .frame(maxWidth: Theme.threadWidth - 24)
        .padding(.horizontal, Theme.Space.m).padding(.top, Theme.Space.xs).padding(.bottom, Theme.Space.m)
        .frame(maxWidth: .infinity)
        .contextMenu { Button("Reply without adding \(first)", action: allowReplies) }
        .accessibilityElement(children: .contain)
        .accessibilityLabel("Message request")
    }
}

struct BlockSenderPanel: View {
    let name: String
    let block: () -> Void
    @Environment(\.dismiss) private var dismiss
    var body: some View {
        PanelSheet(title: "Block \(name)?") {
            VStack(alignment: .leading, spacing: Theme.Space.xl) {
                Text("Future requests from this device will be refused. \(name) won’t be notified.")
                    .font(Theme.body).foregroundStyle(Theme.ink2).fixedSize(horizontal: false, vertical: true)
                HStack(spacing: Theme.Space.s) {
                    Button("Block \(name)") { dismiss(); block() }
                        .buttonStyle(DangerButtonStyle(fullWidth: true)).keyboardShortcut(.defaultAction)
                    Button("Cancel") { dismiss() }.buttonStyle(SecondaryButtonStyle(fullWidth: true))
                }
            }
        }
    }
}
