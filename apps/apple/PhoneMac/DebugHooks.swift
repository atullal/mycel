import SwiftUI
#if os(macOS)
import AppKit
#endif

#if DEBUG
/// Debug-only launch hooks for design review and screenshots on machines where the UI
/// can't be driven by hand (a locked Mac, a headless simulator). Nothing here exists in
/// release builds. Every action goes through the real model and engine.
///
/// - `MYCEL_DEBUG_DUMP=<file>`: write the chats (id, title, members, last message) as text.
/// - `MYCEL_DEBUG_SET_NAME=<name>`: set this profile's name (for a stranger's profile).
/// - `MYCEL_DEBUG_ADD=<code>;;<code>`: add contacts by their contact codes.
/// - `MYCEL_DEBUG_OPEN_CONTACT=1`: open the first added contact without relying on their display name.
/// - `MYCEL_DEBUG_GROUP=<title>|<contact name>,<contact name>`: create a group chat with
///   those contacts unless one with that title exists.
/// - `MYCEL_DEBUG_SEND=<chat title>|<file path or text>`: send messages once per launch,
///   several separated by `;;` (a path that exists is sent as an attachment).
/// - `MYCEL_DEBUG_OPEN=<chat title>` | `requests` | `archived` | `compose` | `panel:<name>`
///   | `settings` | `you`: what to show once the chats have loaded. On the Mac, `settings`
///   opens Settings in a plain window (the Settings scene can't be opened from a locked
///   session) and `you` opens the you menu popover.
/// - `MYCEL_DEBUG_CALL=<chat title>`: start a voice call in that chat.
/// - `MYCEL_DEBUG_SAMPLE_CALL=<chat title>|incoming|incoming-video|active`: put a sample call (decoded
///   from JSON, not from the engine) on the call stage, to review the call screen where a
///   real call can't be placed. Marked as a sample wherever it is reported.
/// - `MYCEL_DEBUG_NEXT_MODE=internet|lan`: choose the mode for the next start (shows Restart Mycel).
/// - `MYCEL_DEBUG_RESTART=<file>`: restart Mycel in-process and write the mode before and after.
/// - `MYCEL_DEBUG_SCROLL=center|bottom`: start Settings scrolled there.
/// - `MYCEL_DEBUG_DETAILS=1`: open chat info for the opened chat.
/// - `MYCEL_DEBUG_REPLY=<chat>|<text>` / `MYCEL_DEBUG_REACT=<chat>|<emoji>`: reply or react
///   to the latest message from someone else.
/// - `MYCEL_DEBUG_SEARCH`, `MYCEL_DEBUG_PRESSED`, `MYCEL_DEBUG_REPLYING`, `MYCEL_DEBUG_TOAST`:
///   review states (search text, a pressed row, a replying composer, the undo toast).
/// - `MYCEL_DEBUG_DARK=1` / `MYCEL_DEBUG_LIGHT=1`: force the appearance (Mac).
/// - `MYCEL_DEBUG_SNAPSHOT=<file.png>` (Mac): render the main window's content to a PNG
///   after `MYCEL_DEBUG_DELAY` seconds (default 5), then quit if `MYCEL_DEBUG_EXIT=1`.
@MainActor
enum DebugHooks {
    private static let env = ProcessInfo.processInfo.environment
    static var openDetails: Bool { env["MYCEL_DEBUG_DETAILS"] == "1" }
    /// `MYCEL_DEBUG_LOADER=panel|black`: show only the loader (40 on the app ground, or 96
    /// on black as at launch), at once, for review.
    static var loaderFrame: String? { env["MYCEL_DEBUG_LOADER"] }
    /// `MYCEL_DEBUG_SEARCH=<text>`: start the Chats search with this text.
    static var search: String { env["MYCEL_DEBUG_SEARCH"] ?? "" }
    /// `MYCEL_DEBUG_PRESSED=<row title>`: draw that chat row or settings row pressed.
    static var pressed: String? { env["MYCEL_DEBUG_PRESSED"] }
    /// `MYCEL_DEBUG_REPLYING=1`: the opened chat's composer replies to their latest message.
    static var replying: Bool { env["MYCEL_DEBUG_REPLYING"] == "1" }
    /// `MYCEL_DEBUG_TOAST=1`: show the "Message deleted" toast in the opened chat, and keep it.
    static var toast: Bool { env["MYCEL_DEBUG_TOAST"] == "1" }
    static var openYouMenu: Bool { env["MYCEL_DEBUG_OPEN"] == "you" }
    /// `MYCEL_DEBUG_SCROLL=top|center|bottom`: where Settings starts scrolled, for screenshots.
    static var scrollAnchor: UnitPoint? {
        switch env["MYCEL_DEBUG_SCROLL"] {
        case "center": .center
        case "bottom": .bottom
        default: nil
        }
    }
    #if os(macOS)
    private static var settingsWindow: NSWindow?
    #endif
    /// A snapshot is coming: ignore the real pointer so hover tools don't show.
    nonisolated static var snapshotting: Bool { ProcessInfo.processInfo.environment["MYCEL_DEBUG_SNAPSHOT"] != nil }
    /// Design review (`MYCEL_DEBUG_REVIEW=1` or a snapshot): show only the test profiles.
    nonisolated static var reviewing: Bool {
        snapshotting || ProcessInfo.processInfo.environment["MYCEL_DEBUG_REVIEW"] == "1"
    }
    private static var ran = false

    static func run(model: ChatsModel, shell: ShellState) {
        guard !ran, env.keys.contains(where: { $0.hasPrefix("MYCEL_DEBUG_") }) else { return }
        if let mode = env["MYCEL_DEBUG_NEXT_MODE"] {
            // Choose a network mode for the next start, to show Restart Mycel in Settings.
            Task { let _: MycelNetwork? = try? await model.engine.call("set_network_mode", ["mode": mode]) }
        }
        ran = true
        #if os(macOS)
        if env["MYCEL_DEBUG_DARK"] == "1" { NSApp.appearance = NSAppearance(named: .darkAqua) }
        if env["MYCEL_DEBUG_LIGHT"] == "1" { NSApp.appearance = NSAppearance(named: .aqua) }
        #endif
        Task {
            for _ in 0..<60 where model.profile == nil || model.chats.isEmpty && model.friends.isEmpty {
                try? await Task.sleep(nanoseconds: 250_000_000)
            }
            if let path = env["MYCEL_DEBUG_DUMP"] { dump(model, to: path) }
            if let path = env["MYCEL_DEBUG_RESTART"] {
                // Restart Mycel in-process (the iPhone path) and record the mode before and after.
                struct Net: Decodable { let mode: String; let nextMode: String }
                var lines: [String] = []
                if let before: Net = try? await model.engine.call("network_status") { lines.append("before \(before.mode) next \(before.nextMode)") }
                do { try await model.restartEngine(); lines.append("restarted") } catch { lines.append("error \(error.localizedDescription)") }
                if let after: Net = try? await model.engine.call("network_status") { lines.append("after \(after.mode) next \(after.nextMode)") }
                lines.append("chats \(model.chats.count)")
                try? lines.joined(separator: "\n").write(toFile: path, atomically: true, encoding: .utf8)
            }
            if let name = env["MYCEL_DEBUG_SET_NAME"] {
                // A stranger's profile for review (a message request): give it a name first.
                let _: Profile? = try? await model.engine.call("set_name", ["name": name])
                try? await model.refresh()
            }
            if let add = env["MYCEL_DEBUG_ADD"] {
                for code in add.components(separatedBy: ";;") where !code.isEmpty {
                    do { let _: Friend = try await model.engine.call("add_contact", ["code": code]) }
                    catch { model.error = error.localizedDescription }
                }
                try? await model.refresh()
            }
            if let group = env["MYCEL_DEBUG_GROUP"] { await self.group(group, model: model) }
            if let send = env["MYCEL_DEBUG_SEND"] {
                for one in send.components(separatedBy: ";;") {
                    await self.send(one, model: model)
                    try? await Task.sleep(nanoseconds: 700_000_000)
                }
            }
            if let path = env["MYCEL_DEBUG_DUMP"] {
                try? await Task.sleep(nanoseconds: 3_000_000_000)
                dump(model, to: path + ".after")
            }
            for spec in (env["MYCEL_DEBUG_REPLY"] ?? "").components(separatedBy: ";;") where !spec.isEmpty {
                await toLatest(spec, model: model) { chat, latest, text in
                    let _: LoadedMessage = try await model.engine.call("send_message", ["id": chat.id, "body": text, "attachments": [String](), "replyTo": latest.id])
                }
            }
            for spec in (env["MYCEL_DEBUG_REACT"] ?? "").components(separatedBy: ";;") where !spec.isEmpty {
                await toLatest(spec, model: model) { chat, latest, emoji in
                    try await model.engine.action("toggle_reaction", ["id": chat.id, "message": latest.id, "emoji": emoji])
                }
            }
            if env["MYCEL_DEBUG_OPEN_CONTACT"] == "1", let person = model.friends.first {
                do { try await model.openChat(person) }
                catch { model.error = error.localizedDescription }
            }
            if let open = env["MYCEL_DEBUG_OPEN"] { self.open(open, model: model, shell: shell) }
            if let spec = env["MYCEL_DEBUG_SAMPLE_CALL"] { sampleCall(spec, model: model) }
            if let title = env["MYCEL_DEBUG_CALL"], let chat = chat(title, model) { model.startCall(chat) }
            #if os(macOS)
            if let out = env["MYCEL_DEBUG_SNAPSHOT"] {
                let delay = Double(env["MYCEL_DEBUG_DELAY"] ?? "") ?? 5
                try? await Task.sleep(nanoseconds: UInt64(delay * 1_000_000_000))
                snapshot(to: out)
                if env["MYCEL_DEBUG_EXIT"] == "1" { exit(0) }
            }
            #endif
        }
    }

    private static func chat(_ title: String, _ model: ChatsModel) -> Chat? {
        model.chats.first { $0.title == title } ?? model.chats.first { $0.title.localizedCaseInsensitiveContains(title) }
    }

    private static func dump(_ model: ChatsModel, to path: String) {
        var lines = ["profile: \(model.profile?.name ?? "-") \(model.profile?.id ?? "-")"]
        lines.append("code: \(model.profile?.compactCode ?? "-")")
        lines += model.friends.map { "friend: \($0.name) \($0.id)" }
        for chat in model.chats {
            lines.append("chat: \(chat.title) | \(chat.id) | direct=\(chat.direct) request=\(chat.request) unread=\(chat.unread) | "
                         + chat.members.map(\.name).joined(separator: ", ")
                         + " | last: \(chat.lastMessage?.previewLine ?? "-")")
        }
        try? lines.joined(separator: "\n").write(toFile: path, atomically: true, encoding: .utf8)
    }

    private static func send(_ spec: String, model: ChatsModel) async {
        let parts = spec.split(separator: "|", maxSplits: 1).map(String.init)
        guard parts.count == 2 else { return }
        if chat(parts[0], model) == nil, let person = model.friends.first(where: { $0.name == parts[0] }) {
            try? await model.openChat(person)
        }
        guard let chat = chat(parts[0], model) else { return }
        let isFile = FileManager.default.fileExists(atPath: parts[1])
        let args: [String: Any] = ["id": chat.id, "body": isFile ? "" : parts[1],
                                   "attachments": isFile ? [parts[1]] : [String]()]
        do {
            let _: LoadedMessage = try await model.engine.call("send_message", args)
            try await model.refresh()
        } catch { model.error = error.localizedDescription }
    }

    /// `MYCEL_DEBUG_REPLY=<chat>|<text>` and `MYCEL_DEBUG_REACT=<chat>|<emoji>`: act on the
    /// latest message from someone else in that chat.
    private static func toLatest(_ spec: String, model: ChatsModel,
                                 _ act: (Chat, ChatMessage, String) async throws -> Void) async {
        let parts = spec.split(separator: "|", maxSplits: 1).map(String.init)
        guard parts.count == 2, let chat = chat(parts[0], model) else { return }
        do {
            let page: [LoadedMessage] = try await model.engine.call("list_messages", ["id": chat.id, "limit": 40])
            guard let latest = page.map(\.message).last(where: { !$0.isMine && !$0.deleted }) else { return }
            try await act(chat, latest, parts[1])
            try await model.refresh()
        } catch { model.error = error.localizedDescription }
    }

    private static func group(_ spec: String, model: ChatsModel) async {
        let parts = spec.split(separator: "|", maxSplits: 1).map(String.init)
        guard parts.count == 2, !model.chats.contains(where: { $0.title == parts[0] }) else { return }
        let names = parts[1].split(separator: ",").map { $0.trimmingCharacters(in: .whitespaces) }
        let ids = model.friends.filter { names.contains($0.name) }.map(\.id)
        do {
            let _: Chat = try await model.engine.call("create_conversation", ["title": parts[0], "members": ids])
            try await model.refresh()
        } catch { model.error = error.localizedDescription }
    }

    private static func sampleCall(_ spec: String, model: ChatsModel) {
        let parts = spec.split(separator: "|").map(String.init)
        guard parts.count == 2, let chat = chat(parts[0], model) else { return }
        let peer = chat.members.first { !$0.isMe }
        let state = parts[1] == "active" ? "active" : "ringing"
        let video = parts[1] == "incoming-video"
        let json: [String: Any] = [
            "id": "sample-call", "conversation": chat.id, "peer": peer?.id ?? "", "peerName": peer?.name ?? chat.title,
            "title": chat.title, "group": !chat.direct, "direction": "incoming", "state": state,
            "video": ["camera": "off", "remoteCamera": video, "paused": false],
            "participants": [Any](), "muted": false, "durationMs": state == "active" ? 83_000 : 0,
        ]
        guard let data = try? JSONSerialization.data(withJSONObject: json),
              let call = try? JSONDecoder().decode(PhoneCall.self, from: data) else { return }
        model.calls = [call]
    }

    private static func open(_ what: String, model: ChatsModel, shell: ShellState) {
        switch what {
        case "requests": shell.folder = .requests
        case "archived": shell.folder = .archived
        case "compose": shell.compose(model: model)
        case "settings":
            #if os(iOS)
            shell.showSettings = true
            #else
            let host = NSHostingController(rootView: SettingsRoot().environmentObject(model).environmentObject(shell))
            let window = UnconstrainedWindow(contentViewController: host)
            window.setContentSize(NSSize(width: 600, height: 1500))
            window.title = "Settings"
            // Settings resets NSApp.appearance to the stored Theme, so pin this window's own.
            if env["MYCEL_DEBUG_DARK"] == "1" { window.appearance = NSAppearance(named: .darkAqua) }
            if env["MYCEL_DEBUG_LIGHT"] == "1" { window.appearance = NSAppearance(named: .aqua) }
            window.makeKeyAndOrderFront(nil)
            // Taller than the screen, so a snapshot shows the whole page.
            window.setFrame(NSRect(x: 0, y: 0, width: 600, height: Double(env["MYCEL_DEBUG_SETTINGS_HEIGHT"] ?? "") ?? 1250),
                            display: true)
            settingsWindow = window
            #endif
        case let title where title.hasPrefix("info:"):
            #if os(macOS)
            // Chat info alone in a tall window, so a snapshot shows every section.
            guard let chat = chat(String(title.dropFirst(5)), model) else { return }
            let host = NSHostingController(rootView: ConversationDetails(original: chat, onSearch: {})
                .environmentObject(model).environmentObject(shell).frame(width: 400, height: 1400))
            let window = UnconstrainedWindow(contentViewController: host)
            window.makeKeyAndOrderFront(nil)
            window.setFrame(NSRect(x: 0, y: 0, width: 400, height: 1400), display: true)
            settingsWindow = window
            #endif
        case let panel where panel.hasPrefix("panel:"):
            if let value = ShellPanel(rawValue: String(panel.dropFirst(6))) { shell.open(value) }
        default:
            if let chat = chat(what, model) { model.selection = chat.id }
        }
    }

    #if os(macOS)
    /// The main window to `path`; a sheet on it to `<path>-sheet.png`; any other window
    /// (Settings) to `<path>-<n>.png`.
    private static func snapshot(to path: String) {
        let base = (path as NSString).deletingPathExtension
        let windows = NSApp.windows.filter { $0.isVisible && $0.contentView != nil && $0.frame.width >= 280 && !$0.isSheet }
        for (index, window) in windows.enumerated() {
            write(window, to: index == 0 ? path : "\(base)-\(index).png")
            if let sheet = window.attachedSheet { write(sheet, to: "\(base)-sheet.png") }
        }
    }

    private static func write(_ window: NSWindow, to path: String) {
        guard let view = window.contentView?.superview ?? window.contentView,
              let rep = view.bitmapImageRepForCachingDisplay(in: view.bounds) else { return }
        view.cacheDisplay(in: view.bounds, to: rep)
        try? rep.representation(using: .png, properties: [:])?.write(to: URL(fileURLWithPath: path))
    }
    #endif
}
#endif

#if DEBUG && os(macOS)
/// A window the system doesn't fit to the screen, so a snapshot can hold a whole page.
private final class UnconstrainedWindow: NSWindow {
    override func constrainFrameRect(_ frameRect: NSRect, to screen: NSScreen?) -> NSRect { frameRect }
}
#endif
