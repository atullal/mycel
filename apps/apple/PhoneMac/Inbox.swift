import SwiftUI

/// Chats (Paper "Mycel · Moodboard", 09 · Elements 01 and 06; DESIGN.md §7.1, §7.7):
/// the header with the title, new chat and you, the search field, a Nearby row when
/// anyone is in range, then the chats. Pinned chats lead; message requests sit in the
/// list with a "Request" pill; archived chats open from the you menu (SCREENS.md §2.1).
struct Inbox: View {
    @EnvironmentObject private var model: ChatsModel
    @EnvironmentObject private var shell: ShellState
    #if os(iOS)
    @Environment(\.chatSidebar) private var sidebar
    #endif
    @ObservedObject private var presence = PresenceStore.shared
    #if DEBUG
    @State private var query = DebugHooks.search
    #else
    @State private var query = ""
    #endif
    @State private var underHeader = false
    let retry: () -> Void

    private var visible: [Chat] {
        let chats = model.chats.filter { !model.preferences.get($0).archived || $0.request }
        return chats.filter { model.preferences.get($0).pinned } + chats.filter { !model.preferences.get($0).pinned }
    }
    private var archived: [Chat] { model.chats.filter { !$0.request && model.preferences.get($0).archived } }
    private var trimmedQuery: String { query.trimmingCharacters(in: .whitespacesAndNewlines) }

    var body: some View {
        VStack(alignment: .leading, spacing: 0) {
            ChatsHeader(query: $query)
                .headerEdge(underHeader)
            if model.profile == nil {
                loading
            } else if trimmedQuery.isEmpty {
                list
            } else {
                SearchResults(query: trimmedQuery, clear: { query = "" })
            }
            #if os(macOS)
            Hairline()
            HStack(spacing: Theme.Space.s) {
                YouButton()
                Text(model.profile?.name ?? "").mycelType(Theme.Typo.name)
                    .foregroundStyle(Theme.ink).lineLimit(1)
                Spacer()
                SettingsLink { Label("Settings", systemImage: "gearshape") }
                    .buttonStyle(QuietIconButtonStyle())
                    .help("Settings")
            }
            .padding(.horizontal, Theme.Space.m).padding(.vertical, Theme.Space.s)
            #endif
        }
        .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .top)
        .background(Theme.surface)
        #if os(iOS)
        .toolbar(.hidden, for: .navigationBar)
        #endif
    }

    private var loading: some View {
        VStack(spacing: Theme.Space.m) {
            if let error = model.loadingError {
                Text("Couldn’t open your chats").mycelType(Theme.Typo.title).foregroundStyle(Theme.ink)
                Text(error).font(Theme.meta).foregroundStyle(Theme.ink2).multilineTextAlignment(.center)
                Button("Try again", action: retry).buttonStyle(SecondaryButtonStyle())
            } else {
                MycelLoader(label: "Opening your chats")
            }
        }
        .padding(Theme.Space.l).frame(maxWidth: .infinity, maxHeight: .infinity)
    }

    private var list: some View {
        ScrollView {
            LazyVStack(alignment: .leading, spacing: 0) {
                InboxNotices()
                if !presence.nearby.isEmpty { NearbyStrip(people: presence.nearby) }
                ForEach(Array(visible.enumerated()), id: \.element.id) { index, chat in
                    let next = index + 1 < visible.count ? visible[index + 1] : nil
                    row(chat, hairline: next != nil && !isSelected(chat) && !(next.map(isSelected) ?? false))
                }
                if visible.isEmpty { emptyList }
            }
            .padding(.bottom, Theme.Space.m)
        }
        .modifier(NoTopScrollEdge())
        .scrolledUnder($underHeader)
        .frame(maxHeight: .infinity)
    }

    private func isSelected(_ chat: Chat) -> Bool {
        splitShowsEmptyState && shell.folder == nil && chat.matches(model.selection)
    }

    private func row(_ chat: Chat, hairline: Bool) -> some View {
        Button {
            shell.folder = nil
            model.selection = chat.id
        } label: {
            ChatRow(chat: chat, presence: chat.request ? nil : presence.presence(for: chat), selected: isSelected(chat))
        }
        .buttonStyle(ChatRowButtonStyle(selected: isSelected(chat), hairline: hairline))
        .debugPressable(chat.title)
        .accessibilityIdentifier("chat-" + chat.id)
        .contextMenu { if !chat.request { ChatPreferenceActions(chat: chat) } }
    }

    private var splitShowsEmptyState: Bool {
        #if os(macOS)
        true
        #else
        sidebar != nil
        #endif
    }

    /// No chats in the main list (first run): the lockup, the title and one action. On a
    /// wide window the chat pane already shows it, so the list stays quiet.
    private var emptyList: some View {
        Group {
            if model.chats.isEmpty && splitShowsEmptyState {
                Color.clear.frame(height: 1)
            } else if model.chats.isEmpty {
                EmptyState(lockup: true, title: "No chats yet",
                           message: "Add someone by their code, or meet nearby and swap codes in person.") {
                    Button("Start a chat") { shell.compose(model: model) }.buttonStyle(PrimaryButtonStyle())
                }
            } else {
                EmptyState(symbol: "archivebox", title: "Every chat is archived",
                           message: "Archived chats are in the you menu, under Archived chats.")
            }
        }
        .frame(maxWidth: .infinity)
        .padding(.top, pd(Theme.Space.xxxl, Theme.Space.xl))
    }
}

// MARK: - Header (DESIGN.md §7.7, §7.8)

/// On Mac the system toolbar carries the actions. Only search sits above the list.
private struct ChatsHeader: View {
    #if os(iOS)
    @Environment(\.chatSidebar) private var sidebar
    #endif
    @Binding var query: String
    @EnvironmentObject private var model: ChatsModel
    @EnvironmentObject private var shell: ShellState

    var body: some View {
        VStack(alignment: .leading, spacing: 0) {
            #if os(iOS)
            if sidebar != nil {
                HStack(spacing: Theme.Space.s) {
                    ChatSidebarButton().disabled(model.selection == nil)
                    Spacer(minLength: Theme.Space.s)
                    buttons
                }
                .frame(minHeight: 48)
                .padding(.horizontal, Theme.Space.l)
                title.padding(.horizontal, 20).padding(.top, 4)
            } else {
                HStack(spacing: Theme.Space.s) {
                    title
                    Spacer(minLength: Theme.Space.s)
                    buttons
                }
                .frame(minHeight: 44)
                .padding(.leading, Theme.Space.l).padding(.trailing, Theme.Space.m)
                .padding(.top, Theme.Space.s)
            }
            #endif
            SearchField(text: $query, prompt: "Search")
                .accessibilityIdentifier("chatSearch")
                .padding(.horizontal, pd(Theme.Space.l, Theme.Space.m))
                .padding(.top, pd(Theme.Space.m, 4)).padding(.bottom, pd(Theme.Space.m, 8))
                .disabled(model.profile == nil)
        }
    }

    #if os(iOS)
    private var title: some View {
        Text("Chats").mycelType(Theme.Typo.display).foregroundStyle(Theme.ink)
            .accessibilityAddTraits(.isHeader)
    }

    private var buttons: some View {
        HStack(spacing: pd(Theme.Space.s, Theme.Space.xs)) {
            Button { shell.compose(model: model) } label: { Label("New chat", systemImage: "square.and.pencil") }
                .buttonStyle(RingButtonStyle(size: sidebar == nil ? Theme.Size.ringButton : 44))
                .help("New chat")
                .accessibilityIdentifier("newConversation")
                .disabled(model.profile == nil)
            YouButton()
        }
    }
    #endif
}

/// The one search field (DESIGN.md §7.8, a11y M7): height 40 (desktop 32) at the least,
/// radius full, surface-3, padding 0 × 14, glyph ink-3, gap 8, the prompt in ink-2.
/// Focused: raised with the 2 focus ring outside, glyph ink-2, and a clear button. Its
/// name for VoiceOver and Voice Control is the visible prompt.
struct SearchField: View {
    @Binding var text: String
    var prompt: LocalizedStringKey = "Search"
    /// Takes focus when it appears (in-chat search).
    var focusOnAppear = false
    var onSubmit: () -> Void = {}
    /// Escape or Cancel: the caller closes the search.
    var onCancel: (() -> Void)? = nil
    @FocusState private var focused: Bool
    @ScaledMetric(relativeTo: .body) private var glyph: CGFloat = pd(16, 13)
    @Environment(\.accessibilityReduceMotion) private var reduceMotion

    #if os(macOS)
    private var shape: RoundedRectangle { RoundedRectangle(cornerRadius: 10, style: .continuous) }
    #else
    private var shape: Capsule { Capsule() }
    #endif

    var body: some View {
        HStack(spacing: pd(Theme.Space.s, 6)) {
            Image(systemName: "magnifyingglass").font(.system(size: glyph, weight: .medium))
                .foregroundStyle(focused ? Theme.ink2 : Theme.ink3)
                .accessibilityHidden(true)
            TextField(text: $text, prompt: Text(prompt).foregroundStyle(Theme.ink2)) { Text(prompt) }
                .textFieldStyle(.plain)
                #if os(macOS)
                .mycelType(Theme.Typo.preview)
                #else
                .mycelType(Theme.Typo.body)
                #endif
                .foregroundStyle(Theme.ink)
                .focused($focused)
                .submitLabel(.search)
                .autocorrectionDisabled()
                .onSubmit(onSubmit)
                #if os(macOS)
                .onExitCommand {
                    if let onCancel { onCancel() } else { text = "" }
                    focused = false
                }
                #endif
            if !text.isEmpty {
                Button { text = ""; focused = true } label: {
                    Image(systemName: "xmark.circle.fill").font(.system(size: glyph + 1))
                        .foregroundStyle(Theme.ink3)
                        .frame(minWidth: Theme.Size.hitTarget, minHeight: Theme.Size.hitTarget)
                        .contentShape(Rectangle())
                }
                .buttonStyle(.plain)
                .accessibilityLabel("Clear search")
            }
        }
        .padding(.leading, pd(14, 10)).padding(.trailing, text.isEmpty ? pd(14, 10) : 0)
        .frame(minHeight: Theme.Size.searchField)
        .background(focused ? Theme.raised : Theme.surface3, in: shape)
        .overlay(shape.strokeBorder(Theme.focusRing, lineWidth: 2).padding(-2).opacity(focused ? 1 : 0))
        .contentShape(shape)
        .onTapGesture { focused = true }
        .animation(reduceMotion ? nil : .timingCurve(0.2, 0, 0, 1, duration: 0.2), value: focused)
        .onAppear { if focusOnAppear { focused = true } }
    }
}

/// Your avatar 28 inside a ring button: settings, linked devices, contacts, message
/// requests and the rest of what used to live in the rail.
private struct YouButton: View {
    @EnvironmentObject private var model: ChatsModel
    @EnvironmentObject private var shell: ShellState
    @State private var open = false

    private var requests: Int { model.chats.filter(\.request).count }

    var body: some View {
        Button { open.toggle() } label: {
            Group {
                if let profile = model.profile {
                    Avatar(key: profile.id, name: profile.name, size: 28)
                } else {
                    Circle().fill(Theme.surface3).frame(width: 28, height: 28)
                }
            }
            .frame(width: Theme.Size.ringButton, height: Theme.Size.ringButton)
            .overlay(Circle().strokeBorder(Theme.line, lineWidth: 1))
            .overlay(alignment: .topTrailing) {
                if requests > 0 {
                    Circle().fill(Theme.accent).frame(width: 8, height: 8)
                        .padding(2).background(Circle().fill(Theme.surface))
                        .offset(x: 2, y: -2)
                }
            }
            .frame(minWidth: pd(44, 32), minHeight: pd(44, 32))
            .contentShape(Circle())
        }
        .buttonStyle(.plain)
        .help("You: settings, devices and requests")
        .accessibilityLabel("You: settings, devices and requests")
        .accessibilityValue(requests > 0 ? "\(requests) message requests" : "")
        .accessibilityIdentifier("youMenu")
        .disabled(model.profile == nil)
        #if DEBUG
        .task(id: model.profile?.id) {
            if DebugHooks.openYouMenu, model.profile != nil {
                try? await Task.sleep(nanoseconds: 1_500_000_000)
                open = true
            }
        }
        #endif
        #if os(macOS)
        .popover(isPresented: $open, arrowEdge: .top) {
            YouMenu { open = false }.frame(width: 300)
        }
        #else
        .sheet(isPresented: $open) {
            YouMenu { open = false }
                .presentationDetents([.height(460)])
                .presentationDragIndicator(.visible)
                .presentationCornerRadius(Theme.Radius.sheet)
                .presentationBackground(Theme.raised)
        }
        #endif
    }
}

/// The you menu (SCREENS.md §2.1): your avatar, your name and "This device", then
/// Message requests, Archived chats, Linked devices, Your code, a divider and Settings.
struct YouMenu: View {
    var close: () -> Void
    @EnvironmentObject private var model: ChatsModel
    @EnvironmentObject private var shell: ShellState
    #if os(macOS)
    @Environment(\.openSettings) private var openSettings
    #endif

    private var requests: Int { model.chats.filter(\.request).count }
    private var archived: Int { model.chats.filter { !$0.request && model.preferences.get($0).archived }.count }

    var body: some View {
        VStack(alignment: .leading, spacing: 0) {
            HStack(spacing: Theme.Space.m) {
                if let profile = model.profile { Avatar(key: profile.id, name: profile.name, size: Theme.Size.avatarRow) }
                VStack(alignment: .leading, spacing: 2) {
                    Text(model.profile?.name ?? "").mycelType(Theme.Typo.name).foregroundStyle(Theme.ink).lineLimit(1)
                    Text("This device").mycelType(Theme.Typo.meta).foregroundStyle(Theme.ink2)
                }
                Spacer(minLength: 0)
            }
            .padding(.horizontal, Theme.Space.l).padding(.vertical, Theme.Space.m)
            .accessibilityElement(children: .combine)
            Hairline()
            item("Message requests", icon: "tray", value: requests == 0 ? "None" : "\(requests)") {
                model.selection = nil
                shell.folder = .requests
            }
            item("Archived chats", icon: "archivebox", value: archived == 0 ? "None" : "\(archived)") {
                model.selection = nil
                shell.folder = .archived
            }
            item("Linked devices", icon: "laptopcomputer.and.iphone") { settings(.devices) }
            item("Your code", icon: "qrcode") { shell.invite(.mine) }
            Hairline().padding(.vertical, Theme.Space.xs)
            item("Settings", icon: "gearshape") { settings(nil) }
        }
        .padding(.bottom, Theme.Space.s)
        .background(Theme.raised)
        #if os(iOS)
        .padding(.top, Theme.Space.m)
        .frame(maxHeight: .infinity, alignment: .top)
        #endif
    }

    private func item(_ title: String, icon: String, value: String? = nil, action: @escaping () -> Void) -> some View {
        Button {
            close()
            #if os(iOS)
            // Let the menu sheet finish closing before the next sheet or screen opens.
            Task {
                try? await Task.sleep(nanoseconds: 450_000_000)
                action()
            }
            #else
            action()
            #endif
        } label: {
            HStack(spacing: Theme.Space.m) {
                Image(systemName: icon).font(.system(size: 15, weight: .medium)).foregroundStyle(Theme.accent)
                    .frame(width: 22)
                Text(title).mycelType(Theme.Typo.body).foregroundStyle(Theme.ink)
                Spacer(minLength: Theme.Space.s)
                if let value { Text(value).mycelType(Theme.Typo.preview).foregroundStyle(Theme.ink3).monospacedDigit() }
            }
            .padding(.horizontal, Theme.Space.l)
            .frame(minHeight: Theme.Size.settingsRow)
            .contentShape(Rectangle())
        }
        .buttonStyle(ChatRowButtonStyle(hairline: false))
        .accessibilityLabel(value.map { "\(title), \($0)" } ?? title)
    }

    private func settings(_ pane: SettingsPane?) {
        #if os(macOS)
        openSettings()
        #else
        shell.showSettings = true
        #endif
        guard let pane else { return }
        Task {
            try? await Task.sleep(nanoseconds: 500_000_000)
            NotificationCenter.default.post(name: .mycelOpenSettingsPane, object: pane)
        }
    }
}

// MARK: - Nearby row (DESIGN.md §7.2)

/// At the top of Chats while anyone is in range: items 76 wide, 12 apart, avatar 64
/// inside a 2 nearby ring with a 2 gap, the first name below in meta.
private struct NearbyStrip: View {
    let people: [PresenceStore.NearbyPerson]
    @EnvironmentObject private var model: ChatsModel
    @EnvironmentObject private var shell: ShellState

    var body: some View {
        VStack(alignment: .leading, spacing: Theme.Space.s) {
            Text("Nearby").mycelType(Theme.Typo.sectionLabel).foregroundStyle(Theme.ink3)
                .padding(.horizontal, Theme.Space.l)
                .accessibilityAddTraits(.isHeader)
            ScrollView(.horizontal, showsIndicators: false) {
                HStack(alignment: .top, spacing: Theme.Space.m) {
                    ForEach(people) { person in
                        Button { open(person) } label: {
                            VStack(spacing: 6) {
                                ToneAvatar(key: person.id, name: person.name, size: pd(64, 48))
                                    .padding(2)
                                    .overlay(Circle().strokeBorder(Theme.nearby, lineWidth: 2).padding(-2))
                                    .padding(2)
                                Text(person.name.split(separator: " ").first.map(String.init) ?? person.name)
                                    .mycelType(Theme.Typo.meta).foregroundStyle(Theme.ink).lineLimit(1)
                            }
                            .frame(width: pd(76, 60))
                            .contentShape(Rectangle())
                        }
                        .buttonStyle(.plain)
                        .accessibilityLabel(person.name + ", nearby" + (person.isContact ? "" : ", not in your contacts"))
                    }
                }
                .padding(.horizontal, Theme.Space.l)
            }
        }
        .padding(.top, Theme.Space.xs).padding(.bottom, Theme.Space.m)
    }

    private func open(_ person: PresenceStore.NearbyPerson) {
        if person.isContact, let friend = model.friends.first(where: { $0.id == person.id }) {
            Task {
                do { shell.folder = nil; try await model.openChat(friend) }
                catch { model.error = error.localizedDescription }
            }
        } else {
            shell.open(.nearby)
        }
    }
}

/// Storage warnings and connection notices at the top of the chat list.
private struct InboxNotices: View {
    #if os(macOS)
    @Environment(\.openSettings) private var openSettings
    #else
    @EnvironmentObject private var shell: ShellState
    #endif
    var body: some View {
        NoticesBar(onChooseConnection: chooseConnection)
            .padding(.horizontal, Theme.Space.s).padding(.bottom, Theme.Space.xs)
    }

    private func chooseConnection() {
        #if os(macOS)
        openSettings()
        #else
        shell.showSettings = true
        #endif
    }
}

/// Opens Settings: the Settings window on the Mac, a sheet on iPhone.
struct OpenSettingsButton<Label: View>: View {
    @ViewBuilder var label: Label
    #if os(iOS)
    @EnvironmentObject private var shell: ShellState
    #endif
    var body: some View {
        #if os(macOS)
        SettingsLink { label }
        #else
        Button { shell.showSettings = true } label: { label }
        #endif
    }
}

// MARK: - Row backgrounds

/// A chat row in the list (DESIGN.md §7.1): flat on surface; pressed surface-2; on the
/// desktop the selected row is accent-soft, radius 10, inset 8 from the sidebar edges.
/// The hairline runs from the text start to the right edge, and hides around a selected
/// row and under the last one.
struct ChatRowButtonStyle: ButtonStyle {
    var selected = false
    var hairline = true
    func makeBody(configuration: Configuration) -> some View {
        RowBody(configuration: configuration, selected: selected, hairline: hairline)
    }
    private struct RowBody: View {
        let configuration: Configuration
        let selected: Bool
        let hairline: Bool
        @State private var hovering = false
        #if os(iOS)
        @Environment(\.chatSidebar) private var sidebar
        private var inset: CGFloat { sidebar == nil ? 0 : Theme.Space.s }
        private var radius: CGFloat { sidebar == nil ? 0 : 12 }
        #else
        private let inset = Theme.Space.s
        private let radius = Theme.Radius.row
        #endif
        var body: some View {
            configuration.label
                .background(fill, in: RoundedRectangle(cornerRadius: radius, style: .continuous))
                .overlay(alignment: .bottom) {
                    if hairline {
                        Rectangle().fill(Theme.lineSoft).frame(height: 1)
                            .padding(.leading, ChatRow.inset + ChatRow.avatar + ChatRow.gap)
                            .padding(.trailing, pd(0, -Theme.Space.s))
                    }
                }
                .padding(.horizontal, inset)
                .contentShape(Rectangle())
                .onHover { hovering = $0 }
        }
        @Environment(\.onFill) private var onFill
        @Environment(\.debugPressed) private var debugPressed
        private var fill: Color {
            if selected { return Theme.accentSoft }
            if configuration.isPressed || debugPressed { return Theme.pressed(onFill: onFill) }
            return hovering ? Theme.pressed(onFill: onFill) : Color.clear
        }
    }
}

/// Hover and selection for other list rows (contacts, compose, settings sidebar).
struct SidebarRowBackground: ViewModifier {
    let selected: Bool
    var radius: CGFloat = Theme.Radius.row
    @State private var hovering = false
    func body(content: Content) -> some View {
        content
            .background(selected ? Theme.accentSoft : (hovering ? Theme.surface2 : Color.clear),
                        in: RoundedRectangle(cornerRadius: radius, style: .continuous))
            .onHover { hovering = $0 }
    }
}

// MARK: - Search results

/// Matching chats and contacts while searching.
private struct SearchResults: View {
    let query: String
    let clear: () -> Void
    @EnvironmentObject private var model: ChatsModel
    @EnvironmentObject private var shell: ShellState
    @ObservedObject private var presence = PresenceStore.shared
    @State private var opening = false

    private var chats: [Chat] {
        model.chats.filter {
            $0.title.localizedCaseInsensitiveContains(query) ||
            $0.members.contains { !$0.isMe && $0.name.localizedCaseInsensitiveContains(query) } ||
            ($0.lastMessage?.previewLine.localizedCaseInsensitiveContains(query) ?? false)
        }
    }
    private var contacts: [Friend] { model.friends.filter { $0.name.localizedCaseInsensitiveContains(query) } }

    var body: some View {
        if chats.isEmpty && contacts.isEmpty {
            EmptyState(symbol: "magnifyingglass", title: "Nothing found",
                       message: "No chat or contact matches “\(query)”.")
                .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .top)
        } else {
            ScrollView {
                LazyVStack(alignment: .leading, spacing: 0) {
                    if !chats.isEmpty {
                        SectionLabel("Chats")
                        ForEach(chats) { chat in
                            Button {
                                shell.folder = nil
                                model.selection = chat.id
                            } label: { ChatRow(chat: chat, presence: presence.presence(for: chat)) }
                                .buttonStyle(ChatRowButtonStyle(selected: false, hairline: chat.id != chats.last?.id))
                                .accessibilityIdentifier("chat-" + chat.id)
                                .contextMenu { if !chat.request { ChatPreferenceActions(chat: chat) } }
                        }
                    }
                    if !contacts.isEmpty {
                        SectionLabel("Contacts")
                        ForEach(contacts) { friend in
                            Button { open(friend) } label: { ContactRow(friend: friend, detail: detail(for: friend)) }
                                .buttonStyle(ChatRowButtonStyle(selected: false, hairline: friend.id != contacts.last?.id))
                                .disabled(opening || friend.awaitingKeys)
                        }
                    }
                }
                .padding(.bottom, Theme.Space.s)
            }
            .frame(maxHeight: .infinity)
        }
    }

    private func detail(for friend: Friend) -> String? {
        if friend.awaitingKeys { return "Waiting for first connection" }
        let groups = model.chats.filter { !$0.direct && $0.members.contains { $0.id == friend.id } }.map(\.title)
        return groups.isEmpty ? nil : groups.joined(separator: " · ")
    }

    private func open(_ friend: Friend) {
        opening = true
        Task {
            defer { opening = false }
            do {
                shell.folder = nil
                try await model.openChat(friend)
                clear()
            } catch { model.error = error.localizedDescription }
        }
    }
}

/// A list section label: sectionLabel ink-3, sentence case, 16 in, 8 above the rows.
struct SectionLabel: View {
    let text: String
    init(_ text: String) { self.text = text }
    var body: some View {
        Text(text).mycelType(Theme.Typo.sectionLabel).foregroundStyle(Theme.ink3)
            .padding(.horizontal, Theme.Space.l).padding(.top, Theme.Space.l).padding(.bottom, Theme.Space.s)
            .accessibilityAddTraits(.isHeader)
    }
}

/// One person: avatar with presence, name, and a line under it — the given detail, else
/// "Nearby" or "Online".
struct ContactRow<Trailing: View>: View {
    let friend: Friend
    var detail: String? = nil
    @ViewBuilder var trailing: Trailing
    @ObservedObject private var presence = PresenceStore.shared
    var body: some View {
        let reach = presence.presence(of: friend.id)
        HStack(spacing: ChatRow.gap) {
            Avatar(key: friend.id, name: friend.name, size: ChatRow.avatar, presence: reach)
            VStack(alignment: .leading, spacing: 2) {
                Text(friend.name).mycelType(Theme.Typo.name).foregroundStyle(Theme.ink).lineLimit(1)
                if let detail {
                    Text(detail).mycelType(Theme.Typo.preview).foregroundStyle(Theme.ink2).lineLimit(1)
                } else if let reach {
                    Text(reach.label).mycelType(Theme.Typo.preview).foregroundStyle(Theme.ink2).lineLimit(1)
                }
            }
            Spacer(minLength: Theme.Space.s)
            trailing
        }
        .padding(.horizontal, ChatRow.inset)
        .frame(minHeight: pd(64, 52))
        .contentShape(Rectangle())
        .opacity(friend.awaitingKeys ? 0.6 : 1)
    }
}
extension ContactRow where Trailing == EmptyView {
    init(friend: Friend, detail: String? = nil) { self.init(friend: friend, detail: detail) { EmptyView() } }
}

// MARK: - Chat row (DESIGN.md §7.1)

/// A chat in the list. Phone 76 high: padding 14 × 16, avatar 48, gap 12. Desktop 60:
/// padding 10 × 12, avatar 40, gap 10. Line 1: name and inline glyph, the time in the
/// trailing slot. Line 2: the preview and the slot for a badge, pin or pill. The slot is
/// 72 wide (desktop 60) on both lines, so every preview truncates at the same x.
struct ChatRow: View {
    let chat: Chat
    var presence: PeerPresence? = nil
    var ring: Color = Theme.surface
    /// Selected on desktop (accent-soft): ink-3 text and glyphs step up to ink-2 (DESIGN.md §2, §7.1).
    var selected = false
    @EnvironmentObject private var model: ChatsModel

    /// ink-3, or ink-2 on the selected row's accent-soft.
    private var quiet: Color { selected ? Theme.ink2 : Theme.ink3 }

    static let inset: CGFloat = pd(16, 12)
    static let avatar: CGFloat = pd(48, 40)
    static let gap: CGFloat = pd(12, 10)

    var body: some View {
        let prefs = model.preferences.get(chat)
        let unread = chat.active && !chat.request ? chat.unread : 0
        let loud = unread > 0 && !prefs.muted
        HStack(spacing: Self.gap) {
            GroupAvatar(chat: chat, size: Self.avatar, presence: presence, ring: ring)
            VStack(alignment: .leading, spacing: pd(2, 0)) {
                HStack(alignment: .firstTextBaseline, spacing: 0) {
                    Text(chat.title).mycelType(Theme.Typo.name).foregroundStyle(Theme.ink).lineLimit(1)
                    if prefs.muted {
                        Image(systemName: "bell.slash").font(.system(size: pd(12, 11), weight: .medium))
                            .foregroundStyle(quiet).padding(.leading, 6)
                            .accessibilityLabel("Muted")
                    }
                    Spacer(minLength: Theme.Space.s)
                    Group {
                        if let message = chat.lastMessage {
                            Text(Self.timestamp(message.date)).font(.system(size: Theme.Typo.meta.size, weight: loud ? .semibold : .regular))
                                .monospacedDigit()
                                .foregroundStyle(loud ? Theme.accent : quiet)
                                .lineLimit(1)
                        }
                    }
                    .frame(width: Theme.Size.rowTrailing, alignment: .trailing)
                }
                HStack(alignment: .center, spacing: 0) {
                    previewLine(prefs: prefs, loud: loud).lineLimit(1)
                    Spacer(minLength: Theme.Space.s)
                    Group {
                        if chat.request {
                            RequestTag()
                        } else if unread > 0 {
                            CountBadge(count: unread, muted: prefs.muted)
                        } else if prefs.pinned {
                            Image(systemName: "pin").font(.system(size: pd(13, 12)))
                                .foregroundStyle(quiet).rotationEffect(.degrees(45))
                                .accessibilityLabel("Pinned")
                        }
                    }
                    .frame(width: Theme.Size.rowTrailing, alignment: .trailing)
                }
            }
        }
        .padding(.horizontal, Self.inset).padding(.vertical, pd(14, 10))
        .frame(minHeight: Theme.Size.chatRow)
        .contentShape(Rectangle())
        .opacity(chat.active ? 1 : 0.62)
    }

    private var typing: Bool { model.typing.keys.contains { chat.matches($0) } }

    /// Line 2: typing, a draft, or the last message (with your delivery glyph, or the
    /// sender's first name in a group chat).
    @ViewBuilder private func previewLine(prefs: ChatPreferences, loud: Bool) -> some View {
        let draft = prefs.draft.trimmingCharacters(in: .whitespacesAndNewlines)
        let style = Theme.Typo.preview
        if typing && chat.active && !chat.request {
            Text("Typing…").mycelType(style).foregroundStyle(Theme.accent)
        } else if chat.active && !chat.request && !draft.isEmpty && !chat.matches(model.selection) {
            let line = draft.split(whereSeparator: \.isNewline).first.map(String.init) ?? draft
            (Text("Draft ").font(.system(size: style.size, weight: .medium)).foregroundColor(Theme.accent)
                + Text(line).font(style.font).foregroundColor(Theme.ink2))
        } else if let message = chat.lastMessage, chat.active {
            HStack(spacing: 4) {
                if !chat.isSelfChat && message.isMine && !message.deleted && !message.isSharingCode && message.linkedCopy != true {
                    DeliveryTick(delivery: message.delivery, tint: quiet, onMine: false, size: 16)
                }
                previewText(message, loud: loud)
            }
        } else {
            Text(chat.active ? "No messages yet" : "You’re no longer in this group")
                .mycelType(style).foregroundStyle(quiet)
        }
    }

    private func previewText(_ message: ChatMessage, loud: Bool) -> Text {
        let style = Theme.Typo.preview
        let body = Text(message.previewLine).font(style.font)
            .foregroundColor(message.deleted ? quiet : (loud ? Theme.ink : Theme.ink2))
        if !chat.direct, !message.isMine, !message.deleted,
           let first = message.authorName.split(separator: " ").first {
            return Text("\(first): ").font(.system(size: style.size, weight: .medium)).foregroundColor(Theme.ink) + body
        }
        return body
    }

    /// Time today, "Yesterday", the weekday this week, otherwise a short date.
    static func timestamp(_ date: Date) -> String {
        let calendar = Calendar.current
        if calendar.isDateInToday(date) { return date.formatted(date: .omitted, time: .shortened) }
        if calendar.isDateInYesterday(date) { return String(localized: "Yesterday") }
        if let days = calendar.dateComponents([.day], from: date, to: .now).day, days < 7 {
            return date.formatted(.dateTime.weekday(.abbreviated))
        }
        return date.formatted(.dateTime.day().month(.abbreviated))
    }
}

/// The "Request" pill (DESIGN.md §7.1): height 20, padding 0 × 8, accent-soft, accent
/// badge text.
struct RequestTag: View {
    var body: some View {
        Text("Request").font(Theme.badge).foregroundStyle(Theme.accent)
            .padding(.horizontal, Theme.Space.s).frame(height: 20)
            .background(Theme.accentSoft, in: Capsule())
            .fixedSize()
    }
}

extension ChatMessage {
    /// One clean line for chat lists: the first line of the text, or what was attached.
    var previewLine: String {
        if deleted { return "Message deleted" }
        if isSharingCode { return String(localized: "Private chat sharing") }
        let text = (displayBody ?? body).trimmingCharacters(in: .whitespacesAndNewlines)
        if let first = text.split(whereSeparator: \.isNewline).first {
            return String(first).trimmingCharacters(in: .whitespaces)
        }
        guard let file = attachments.first else { return "" }
        let count = attachments.count
        if file.mime.hasPrefix("image/") { return count > 1 ? "\(count) photos" : "Photo" }
        if file.mime.hasPrefix("video/") { return count > 1 ? "\(count) videos" : "Video" }
        if file.mime.hasPrefix("audio/") {
            return file.name.lowercased().hasPrefix("voice note") ? "Voice message" : "Audio: \(file.name)"
        }
        return count > 1 ? "\(count) files" : "File: \(file.name)"
    }
}

/// Pin, mute and archive for a chat (list and chat menus).
struct ChatPreferenceActions: View {
    let chat: Chat
    @EnvironmentObject private var model: ChatsModel
    var body: some View {
        let prefs = model.preferences.get(chat)
        Button { model.update(chat) { $0.pinned.toggle() } } label: {
            Label(prefs.pinned ? "Unpin" : "Pin", systemImage: prefs.pinned ? "pin.slash" : "pin")
        }
        if !chat.isSelfChat {
            Button { model.update(chat) { $0.muted.toggle() } } label: {
                Label(prefs.muted ? "Unmute" : "Mute", systemImage: prefs.muted ? "bell" : "bell.slash")
            }
        }
        Button { model.update(chat) { $0.archived.toggle() } } label: {
            Label(prefs.archived ? "Move back to Chats" : "Archive", systemImage: prefs.archived ? "tray.and.arrow.up" : "archivebox")
        }
    }
}
