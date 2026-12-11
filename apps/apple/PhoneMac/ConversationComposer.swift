import SwiftUI
#if os(macOS)
import AppKit
#else
import UIKit
#endif

/// What the attach button can add (Paper 1PB-0, "Add to message").
enum ComposerAddition {
    case photo, file, voice, camera, mention
}

/// The composer, after the host's Composer: the reply or edit bar, then one rounded box
/// with the attach button, the field, and the mic (empty) or a round send button. On Mac
/// a hint line sits under it. Return sends, Shift+Return adds a line, Escape cancels,
/// Up edits your last message.
struct ComposerBar: View {
    let chat: Chat
    @Binding var draft: String
    @Binding var reply: ChatMessage?
    let editing: ChatMessage?
    let canSend: Bool
    let busy: Bool
    let inCall: Bool
    let send: () -> Void
    let cancelEdit: () -> Void
    let add: (ComposerAddition) -> Void
    /// Up arrow in an empty composer: edit your last message. Returns false when there's none.
    var editLast: (() -> Bool)? = nil
    /// Escape with nothing to cancel here: close search or details. Returns whether it did.
    var escape: (() -> Bool)? = nil
    @EnvironmentObject private var model: ChatsModel
    @FocusState private var focused: Bool
    @State private var adding = false
    @State private var mentionError: String?

    private var empty: Bool { draft.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty }

    private var placeholder: String { "Message" }

    /// DESIGN.md §7.6: on the chat ground, padding 8 × 12; no bar fill, no hairline. A
    /// leading button, the field and a trailing button, 8 apart, aligned to the bottom.
    var body: some View {
        VStack(alignment: .leading, spacing: 6) {
            if !mentionCandidates.isEmpty { mentionStrip }
            if let mentionError {
                Text(mentionError).font(Theme.chatSubtitle).foregroundStyle(Theme.danger).padding(.leading, Theme.Space.s)
            }
            box
        }
        .padding(.horizontal, Theme.Space.m).padding(.vertical, Theme.Space.s)
        #if os(macOS)
        .frame(maxWidth: Theme.threadWidth)
        .frame(maxWidth: .infinity)
        #endif
        .onChange(of: editing?.id) { _, id in if id != nil { focused = true } }
        .onChange(of: reply?.id) { _, id in if id != nil { focused = true } }
        #if os(macOS)
        // Type straight away on the Mac; on iPhone the keyboard waits for a tap.
        .onAppear { focused = true }
        #endif
    }

    // MARK: The row

    private var box: some View {
        HStack(alignment: .bottom, spacing: Theme.Space.s) {
            attachButton.opacity(editing == nil ? 1 : 0.4).disabled(editing != nil)
            VStack(alignment: .leading, spacing: 0) {
                if let editing {
                    ComposerContext(editing: true, title: "Editing message", text: editing.text) { cancelEdit() }
                } else if let reply {
                    ComposerContext(editing: false,
                                    title: "Replying to " + (reply.isMine ? "yourself" : firstName(reply.authorName)),
                                    text: reply.text) { self.reply = nil }
                }
                field
            }
            .background(Theme.fill, in: RoundedRectangle(cornerRadius: Theme.Radius.composer, style: .continuous))
            trailingButton
        }
    }

    private var attachButton: some View {
        Button { adding = true } label: { Label("Add to message", systemImage: "plus") }
        .buttonStyle(ComposerIconStyle())
        .help("Attach a photo, file or voice message")
        .disabled(busy)
        .popover(isPresented: $adding, arrowEdge: .top) { addPanel }
    }

    /// Field: raised, radius 20, min height 40 (desktop 36), padding 9 × 16, body text,
    /// placeholder "Message"; grows to 6 lines, then scrolls.
    private var field: some View {
        TextField(placeholder, text: $draft, axis: .vertical)
            .accessibilityIdentifier("messageComposer")
            .textFieldStyle(.plain)
            .font(Theme.bubbleText)
            .foregroundStyle(Theme.ink)
            .lineLimit(1...6)
            .focused($focused)
            .padding(.horizontal, pd(16, 14))
            .padding(.vertical, (Theme.Size.composerField - Theme.Typo.body.line) / 2)
            .frame(minHeight: Theme.Size.composerField)
            #if os(macOS)
            .onKeyPress(keys: [.return, KeyEquivalent("\u{3}")], phases: [.down, .repeat]) { press in
                guard let editor = NSApp.keyWindow?.firstResponder as? NSTextView,
                      !editor.hasMarkedText() else { return .ignored }
                let modifiers = press.modifiers.intersection([.shift, .command, .control, .option])
                if modifiers == .shift {
                    editor.insertText("\n", replacementRange: editor.selectedRange())
                } else if modifiers.isEmpty {
                    if press.phase == .down {
                        if let first = mentionCandidates.first { insertMention(first) } else { send() }
                    }
                } else {
                    return .ignored
                }
                return .handled
            }
            .onKeyPress(.upArrow) {
                guard editing == nil, draft.isEmpty, let editLast else { return .ignored }
                return editLast() ? .handled : .ignored
            }
            #endif
            .onKeyPress(.escape) {
                if editing != nil { cancelEdit(); return .handled }
                if reply != nil { reply = nil; return .handled }
                return escape?() == true ? .handled : .ignored
            }
    }

    @ViewBuilder private var trailingButton: some View {
        if empty && editing == nil && chat.canReply && !busy {
            Button { add(.voice) } label: { Label("Record a voice message", systemImage: "mic") }
                .buttonStyle(ComposerIconStyle())
                .help(inCall ? "You can record after the call" : "Record a voice message")
                .disabled(inCall)
        } else {
            Button(action: send) {
                Group {
                    if busy { MycelLoader(scale: .small) }
                    else { Image(systemName: editing == nil ? "arrow.up" : "checkmark") }
                }
            }
            .buttonStyle(SendButtonStyle())
            .keyboardShortcut(.return, modifiers: .command)
            .help(editing == nil ? "Send (Return)" : "Save (Return)")
            .accessibilityLabel(editing == nil ? "Send message" : "Save edit")
            .disabled(!canSend)
        }
    }

    /// "Return to send, Shift+Return for a new line, ↑ to edit your last message." (host .mx-hint)
    private var hint: some View {
        HStack(spacing: 3) {
            Key("Return"); Text("to send,")
            Key("Shift"); Text("+"); Key("Return"); Text("for a new line,")
            Key("↑"); Text("to edit your last message. Drop files to attach.")
        }
        .font(.system(size: 11.5)).foregroundStyle(Theme.ink3)
        .lineLimit(1).minimumScaleFactor(0.8)
        .frame(maxWidth: .infinity)
        .accessibilityElement(children: .combine)
    }

    private struct Key: View {
        let name: String
        init(_ name: String) { self.name = name }
        var body: some View {
            Text(name).font(.system(size: 11))
                .padding(.horizontal, 4)
                .background(Theme.field, in: RoundedRectangle(cornerRadius: 4, style: .continuous))
                .overlay(RoundedRectangle(cornerRadius: 4, style: .continuous).strokeBorder(Theme.line))
        }
    }

    // MARK: Add to message

    private var addPanel: some View {
        PanelSheet(title: "Add to message", width: 320, close: { adding = false }) {
            VStack(spacing: 0) {
                PanelRow(icon: "photo.on.rectangle", title: "Photo or video") { choose(.photo) }
                PanelRow(icon: "paperclip", title: "File") { choose(.file) }
                #if os(iOS)
                if UIImagePickerController.isSourceTypeAvailable(.camera) {
                    PanelRow(icon: "camera", title: "Take a photo") { choose(.camera) }
                }
                #endif
                PanelRow(icon: "mic", title: "Voice message", detail: inCall ? "After the call" : nil,
                         showsDivider: !chat.direct) { if !inCall { choose(.voice) } }
                if !chat.direct {
                    PanelRow(icon: "at", title: "Mention someone", showsDivider: false) {
                        adding = false
                        if draft.last.map({ !$0.isWhitespace }) == true { draft.append(" ") }
                        draft.append("@")
                        focused = true
                    }
                }
            }
        }
        .presentationCompactAdaptation(.popover)
    }

    private func choose(_ what: ComposerAddition) {
        adding = false
        Task { @MainActor in
            try? await Task.sleep(nanoseconds: 150_000_000)
            add(what)
        }
    }

    // MARK: Mentions

    /// The "@partial" being typed at the end of the draft, if any.
    private var mentionQuery: String? {
        guard !chat.direct, let at = draft.lastIndex(of: "@") else { return nil }
        if at > draft.startIndex, !draft[draft.index(before: at)].isWhitespace { return nil }
        let partial = draft[draft.index(after: at)...]
        guard partial.count <= 24, !partial.contains("\n"), partial.filter({ $0 == " " }).count <= 1 else { return nil }
        return String(partial)
    }

    private var mentionCandidates: [Chat.Member] {
        guard let query = mentionQuery else { return [] }
        let people = chat.members.filter { !$0.isMe && $0.role != "keeper" }
        if query.isEmpty { return Array(people.prefix(6)) }
        return Array(people.filter { $0.name.localizedCaseInsensitiveContains(query) }.prefix(6))
    }

    private var mentionStrip: some View {
        ScrollView(.horizontal, showsIndicators: false) {
            HStack(spacing: 6) {
                ForEach(mentionCandidates) { member in
                    Button { insertMention(member) } label: {
                        HStack(spacing: 6) {
                            PersonAvatar(id: member.id, name: member.name, size: 22)
                            Text(member.name).font(.system(size: 13)).foregroundStyle(Theme.ink)
                        }
                        .padding(.leading, 4).padding(.trailing, 10).frame(height: 30)
                        .background(Theme.accentSoft, in: Capsule())
                    }
                    .buttonStyle(.plain)
                    .accessibilityLabel("Mention " + member.name)
                }
            }
        }
    }

    private func insertMention(_ member: Chat.Member) {
        guard let at = draft.lastIndex(of: "@") else { return }
        let prefix = String(draft[..<at])
        Task {
            do {
                let token: String = try await model.engine.call("mention_text", ["id": chat.id, "member": member.id])
                draft = prefix + token + " "
                mentionError = nil
                focused = true
            } catch { mentionError = error.localizedDescription }
        }
    }

    private func firstName(_ name: String) -> String {
        name.split(separator: " ").first.map(String.init) ?? name
    }
}

/// Replying or editing (DESIGN.md §7.6): a quote at the top of the field, inset 4, radius
/// 16, ink 6 %, padding 8 × 8 × 8 × 10, a 2 accent bar (a pencil for editing), the title in
/// meta 600 accent, one line 14/18 ink-2 and a close glyph 18 ink-3.
struct ComposerContext: View {
    let editing: Bool
    let title: String
    let text: String
    let cancel: () -> Void
    var body: some View {
        HStack(spacing: Theme.Space.s) {
            if editing {
                Image(systemName: "pencil").font(.system(size: 14, weight: .medium)).foregroundStyle(Theme.accent)
            } else {
                RoundedRectangle(cornerRadius: 1).fill(Theme.accent).frame(width: 2)
            }
            VStack(alignment: .leading, spacing: 0) {
                Text(title).font(Theme.author).foregroundStyle(Theme.accent).lineLimit(1)
                if !editing {
                    Text(text.replacingOccurrences(of: "\n", with: " ")).font(.system(size: pd(14, 13)))
                        .foregroundStyle(Theme.ink2).lineLimit(1)
                }
            }
            Spacer(minLength: Theme.Space.s)
            Button(action: cancel) {
                Label(editing ? "Cancel editing" : "Cancel reply", systemImage: "xmark")
                    .labelStyle(.iconOnly).font(.system(size: 14, weight: .medium)).foregroundStyle(Theme.ink3)
                    .frame(width: 28, height: 28).contentShape(Rectangle())
            }
            .buttonStyle(.plain)
            .help("Cancel (Esc)")
        }
        .fixedSize(horizontal: false, vertical: true)
        .padding(.leading, 10).padding(.trailing, Theme.Space.xs).padding(.vertical, Theme.Space.s)
        .background(Theme.quoteFill, in: RoundedRectangle(cornerRadius: Theme.Radius.card, style: .continuous))
        .padding(Theme.Space.xs)
        .accessibilityElement(children: .contain)
    }
}

/// The composer's leading and trailing buttons: 40 circles (44 hit area), glyph 22
/// ink-2, no fill.
struct ComposerIconStyle: ButtonStyle {
    func makeBody(configuration: Configuration) -> some View {
        IconBody(configuration: configuration)
    }
    private struct IconBody: View {
        let configuration: Configuration
        @State private var hovering = false
        @Environment(\.isEnabled) private var enabled
        var body: some View {
            configuration.label
                .labelStyle(.iconOnly)
                .font(.system(size: pd(20, 18), weight: .regular))
                .foregroundStyle(hovering ? Theme.ink : Theme.ink2)
                .frame(width: Theme.Size.composerField, height: Theme.Size.composerField)
                .background(hovering || configuration.isPressed ? Theme.surface2 : Color.clear, in: Circle())
                .opacity(enabled ? 1 : 0.4)
                .contentShape(Circle())
                .onHover { hovering = $0 }
        }
    }
}

/// Send: arrow up, white, on a 40 accent circle; the one accent fill on the chat screen.
struct SendButtonStyle: ButtonStyle {
    @Environment(\.isEnabled) private var enabled
    func makeBody(configuration: Configuration) -> some View {
        configuration.label
            .font(.system(size: pd(18, 15), weight: .semibold))
            .foregroundStyle(Theme.onAccent)
            .frame(width: Theme.Size.composerField, height: Theme.Size.composerField)
            .background(configuration.isPressed ? Theme.accentPressed : Theme.accent, in: Circle())
            .opacity(enabled ? 1 : 0.4)
            .contentShape(Circle())
    }
}
