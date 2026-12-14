#if os(iOS)
import SwiftUI

/// A split view owns its sidebar visibility. Compact navigation stacks leave
/// this unset, including Slide Over on iPad.
private enum ChatSidebarKey: EnvironmentKey {
    static let defaultValue: Binding<NavigationSplitViewVisibility>? = nil
}

extension EnvironmentValues {
    var chatSidebar: Binding<NavigationSplitViewVisibility>? {
        get { self[ChatSidebarKey.self] }
        set { self[ChatSidebarKey.self] = newValue }
    }
}

struct ChatSidebarButton: View {
    @Environment(\.chatSidebar) private var sidebar
    var willShow: () -> Void = {}

    var body: some View {
        let hidden = sidebar?.wrappedValue == .detailOnly
        Button {
            if hidden { willShow() }
            withAnimation(.mycelMove) { sidebar?.wrappedValue = hidden ? .all : .detailOnly }
        } label: {
            Label(hidden ? "Show sidebar" : "Hide sidebar", systemImage: "sidebar.leading")
        }
        .buttonStyle(RingButtonStyle(size: 44))
        .accessibilityIdentifier(hidden ? "showSidebar" : "hideSidebar")
        .keyboardShortcut("s", modifiers: [.control, .command])
    }
}

struct ConversationInfoPresentation<Details: View>: ViewModifier {
    @Environment(\.chatSidebar) private var sidebar
    @Binding var presented: Bool
    @ViewBuilder let details: () -> Details
    @State private var availableWidth: CGFloat = 0
    @State private var restoreSidebar = false

    func body(content: Content) -> some View {
        if let sidebar {
            content
                .onGeometryChange(for: CGFloat.self) { $0.size.width } action: { width in
                    if !presented { availableWidth = width }
                }
                .onChange(of: presented) { _, open in
                    if open {
                        // Keep at least 420 points for the conversation. Preserve a
                        // manually hidden sidebar across opening and closing info.
                        if availableWidth < 420 + 340 && sidebar.wrappedValue != .detailOnly {
                            restoreSidebar = true
                            sidebar.wrappedValue = .detailOnly
                        }
                    } else if restoreSidebar {
                        restoreSidebar = false
                        sidebar.wrappedValue = .all
                    }
                }
                .inspector(isPresented: $presented) {
                    details().inspectorColumnWidth(340).toolbar(.hidden, for: .navigationBar)
                }
                .toolbar(.hidden, for: .navigationBar)
        } else {
            content.sheet(isPresented: $presented, content: details)
        }
    }
}

/// The three actions share one capsule at regular width. Each retains its own
/// 44-point target, state, label and pointer interaction.
struct TouchChatActionStyle: ButtonStyle {
    let active: Bool
    @Environment(\.chatSidebar) private var sidebar

    func makeBody(configuration: Configuration) -> some View {
        if sidebar == nil {
            RingButtonStyle(isOn: active).makeBody(configuration: configuration)
        } else {
            QuietIconButtonStyle(side: 44, tint: active ? Theme.accent : Theme.ink)
                .makeBody(configuration: configuration)
                .font(.system(size: 20))
                .background(active ? Theme.accentSoft : Color.clear, in: Circle())
        }
    }
}
#endif
