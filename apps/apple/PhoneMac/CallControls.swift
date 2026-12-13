import SwiftUI

// MARK: - Call state helpers

extension PhoneCall {
    /// Someone's camera is on, or the call was placed as a video call.
    var isVideo: Bool { video.camera == "on" || video.remoteCamera || participants.contains { $0.video.remoteCamera } }

    /// An ended call the person should see and act on, rather than one that simply finished.
    var needsAttention: Bool {
        state == "ended" && ["noAnswer", "remoteDeclined", "busy", "unavailable", "missed", "connectionLost",
                             "micDenied", "full", "failed"].contains(endReason ?? "")
    }

    /// The call ended because the other device could not be reached (Paper: Call could not connect).
    var unreachable: Bool { state == "ended" && ["unavailable", "connectionLost", "failed"].contains(endReason ?? "") }

    var firstName: String { name.split(separator: " ").first.map(String.init) ?? name }

    /// One line about where the call stands, without the timer (the caller adds it).
    var endedText: String {
        switch endReason {
        case "declined", "remoteDeclined": "Declined"
        case "busy": "\(firstName) is on another call"
        case "unavailable": "Can’t be reached right now"
        case "noAnswer": "No answer"
        case "missed": "Missed call"
        case "connectionLost": "The connection was lost"
        case "micDenied": "Microphone is off"
        case "full": "This call is full"
        case "failed": "Call couldn’t connect"
        default: "Call ended"
        }
    }

    /// "Audio call" or "Video call" (SCREENS.md §7).
    var kindText: String { isVideo ? "Video call" : "Audio call" }

    var waitingText: String {
        switch state {
        case "ringing": incoming ? kindText : "Ringing…"
        case "joinable": "Group call in progress"
        case "ended": endedText
        default: direction == "outgoing" ? "Ringing…" : "Connecting…"
        }
    }
}

extension ChatsModel {
    // calls: the call to show: the one in progress, else the last one that ended.
    var currentCall: PhoneCall? { calls.first { $0.state != "ended" } ?? calls.last }

    // calls: the chat a call belongs to.
    func chat(for call: PhoneCall) -> Chat? { chats.first { $0.matches(call.conversation) } }

    // calls: answer, with the camera on for a video answer.
    func answer(_ call: PhoneCall, video: Bool) {
        CallStage.shared.expand(call.id)
        #if os(macOS)
        Task {
            do {
                let updated: PhoneCall = try await engine.call("accept_call", ["call": call.id, "video": video])
                upsert(updated)
            } catch { self.error = error.localizedDescription }
        }
        #else
        control("accept_call", id: call.id)
        guard video else { return }
        Task {
            for _ in 0..<40 {
                try? await Task.sleep(nanoseconds: 250_000_000)
                guard let now = calls.first(where: { $0.id == call.id }), now.state != "ended" else { return }
                if now.state == "active" { control("set_camera", id: call.id, camera: true); return }
            }
        }
        #endif
    }

    // calls: place the same call again after it didn't connect.
    func callAgain(_ call: PhoneCall) {
        guard let chat = chat(for: call) else { return }
        calls.removeAll { $0.id == call.id }
        startCall(chat, video: false)
    }

    // calls: forget an ended call so its bar goes away.
    func dismissCall(_ call: PhoneCall) { calls.removeAll { $0.id == call.id && $0.state == "ended" } }
}

// MARK: - Where the call screen is

/// Which calls the person moved out of the way to get back to their chats.
@MainActor
final class CallStage: ObservableObject {
    static let shared = CallStage()
    @Published private(set) var minimized: Set<String> = []

    func minimize(_ id: String) { minimized.insert(id) }
    func expand(_ id: String) { minimized.remove(id) }

    /// The call screen covers the window for a call in progress, an incoming call, or an
    /// ended call that needs an answer. A group call you can rejoin only shows the bar.
    func isExpanded(_ call: PhoneCall) -> Bool {
        guard !minimized.contains(call.id), call.state != "joinable" else { return false }
        return call.state != "ended" || call.needsAttention
    }
}

private struct CallStageInstalledKey: EnvironmentKey { static let defaultValue = false }
extension EnvironmentValues {
    /// True below `.callStage()`: the full call screen is available, so the bar stays compact.
    var callStageInstalled: Bool {
        get { self[CallStageInstalledKey.self] }
        set { self[CallStageInstalledKey.self] = newValue }
    }
}

/// Puts the call screen over the window (Mac) or full screen (iPhone). Apply once, to the
/// root view that also shows `CallControls`.
struct CallStageModifier: ViewModifier {
    @EnvironmentObject private var model: ChatsModel
    @ObservedObject private var stage = CallStage.shared

    func body(content: Content) -> some View {
        let call = model.currentCall
        let shown = call.map(stage.isExpanded) ?? false
        #if os(macOS)
        content
            .environment(\.callStageInstalled, true)
            .overlay {
                if shown, let call {
                    CallScreen(call: call).ignoresSafeArea().transition(.opacity)
                }
            }
            .animation(.mycelEnter, value: shown)
        #else
        content
            .environment(\.callStageInstalled, true)
            .fullScreenCover(isPresented: Binding(get: { shown }, set: { if !$0, let call { stage.minimize(call.id) } })) {
                if let current = model.currentCall { CallScreen(call: current).environmentObject(model) }
            }
        #endif
    }
}

extension View {
    /// Shows the call screen during calls. See CallStageModifier.
    func callStage() -> some View { modifier(CallStageModifier()) }
}

// MARK: - The in-call bar (Paper: Return to chat during call, Rejoin group call)

/// A compact accent bar above the chats while a call goes on, or after one ends.
struct CallControls: View {
    let call: PhoneCall
    @EnvironmentObject private var model: ChatsModel
    @ObservedObject private var stage = CallStage.shared
    @Environment(\.callStageInstalled) private var installed

    var body: some View {
        VStack(spacing: 0) {
            if !(installed && stage.isExpanded(call)) { bar }
        }
        .task(id: call.id + call.state) {
            // A call that simply finished clears itself; one that needs an answer waits for the person.
            guard call.state == "ended", !call.needsAttention else { return }
            try? await Task.sleep(nanoseconds: 2_500_000_000)
            model.dismissCall(call)
        }
    }

    /// The in-call bar across the top (host .mx-callbar): a live dot, the name, the status,
    /// one link, then the call buttons, on an accent wash with a hairline below.
    private var bar: some View {
        VStack(alignment: .leading, spacing: Theme.Space.s) {
            HStack(spacing: Theme.Space.m) {
                Circle().fill(call.state == "active" ? Theme.online : Theme.ink3).frame(width: 8, height: 8)
                    .accessibilityHidden(true)
                HStack(alignment: .firstTextBaseline, spacing: Theme.Space.s) {
                    Text(call.name).font(.system(size: 14, weight: .semibold)).foregroundStyle(call.needsAttention ? Theme.danger : Theme.ink)
                        .lineLimit(1)
                    statusText
                        .font(.system(size: 13, weight: call.state == "active" ? .semibold : .regular))
                        .foregroundStyle(call.needsAttention ? Theme.danger : call.state == "active" ? Theme.accent : Theme.ink2)
                        .lineLimit(1)
                }
                .layoutPriority(1)
                if let link {
                    Button(link.title, action: link.action)
                        .buttonStyle(.plain).font(.system(size: 13, weight: .semibold)).foregroundStyle(Theme.accent)
                }
                Spacer(minLength: Theme.Space.s)
                trailing
            }
            if !installed {
                if let error = call.video.error { Text(error).font(Theme.meta).foregroundStyle(Theme.danger) }
                if call.video.paused { Text("Video paused while the connection is slow. Audio continues.").font(Theme.meta).foregroundStyle(Theme.ink2) }
                if call.state == "active" && call.isVideo { CallVideo(call: call, layout: .strip).id(call.id) }
            }
        }
        .padding(.leading, Theme.Space.l).padding(.trailing, Theme.Space.m).padding(.vertical, 6)
        .frame(minHeight: 48)
        .background(call.needsAttention ? Theme.dangerSoft : Theme.accentSoft)
        .overlay(alignment: .bottom) { Hairline() }
        .accessibilityElement(children: .contain)
        .accessibilityLabel("Call with " + call.name)
    }

    @ViewBuilder private var statusText: some View {
        switch call.state {
        case "active": CallClock(call: call)
        case "ringing" where call.incoming: Text(call.isVideo ? "Video call" : "Calling you")
        case "joinable": Text("Group call in progress")
        case "ended": Text(call.endedText)
        default: Text("Calling…")
        }
    }


    private struct Link { let title: String; let action: () -> Void }

    private var link: Link? {
        switch call.state {
        case "joinable": return Link(title: "Join call") { model.answer(call, video: false) }
        case "ended":
            guard call.needsAttention, call.endReason != "micDenied", model.chat(for: call) != nil else { return nil }
            return Link(title: call.endReason == "missed" ? "Call back" : "Call again") { model.callAgain(call) }
        case "ringing" where call.incoming: return nil
        default:
            guard installed else { return nil }
            return Link(title: "Return to call") { stage.expand(call.id) }
        }
    }

    @ViewBuilder private var trailing: some View {
        HStack(spacing: Theme.Space.s) {
            switch call.state {
            case "ended":
                CallButton(icon: "xmark", title: "Dismiss", size: .compact) { model.dismissCall(call) }
            case "joinable":
                EmptyView()
            case "ringing" where call.incoming:
                CallButton(icon: "phone.down.fill", title: "Decline", role: .danger, size: .compact) {
                    model.control("decline_call", id: call.id)
                }
                CallButton(icon: "phone.fill", title: "Answer", role: .accept, size: .compact) { model.answer(call, video: false) }
                if call.isVideo {
                    CallButton(icon: "video.fill", title: "Answer with video", role: .accept, size: .compact) {
                        model.answer(call, video: true)
                    }
                }
            case "active":
                CallButton(icon: call.muted ? "mic.slash.fill" : "mic.fill", title: call.muted ? "Unmute" : "Mute",
                           role: call.muted ? .on : .neutral, size: .compact) {
                    model.control("set_muted", id: call.id, muted: !call.muted)
                }
                CallButton(icon: call.video.camera == "on" ? "video.fill" : "video.slash.fill",
                           title: call.video.camera == "on" ? "Turn camera off" : "Turn camera on",
                           role: call.video.camera == "on" ? .on : .neutral, size: .compact) {
                    model.control("set_camera", id: call.id, camera: call.video.camera != "on")
                }
                endButton
            default:
                endButton
            }
        }
    }

    private var endButton: some View {
        CallButton(icon: "phone.down.fill", title: call.group && call.state == "active" ? "Leave call" : "End call",
                   role: .danger, size: .compact) {
            model.control("end_call", id: call.id)
        }
    }
}
